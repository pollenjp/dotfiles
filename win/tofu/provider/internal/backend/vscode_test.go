package backend

import (
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"runtime"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

func TestParseVSCodeExtensionsOutput(t *testing.T) {
	raw := "\uFEFF" + strings.Join([]string{
		"Extensions installed on local:",
		"",
		"Golang.Go@0.46.1",
		"  hashicorp.terraform@2.34.3  ",
		"example.pre-ext@1.2.3-rc.1+build.4",
		"not-an-extension-line",
		"bad id@1.0.0",
		"example.emptyver@",
		"ms-vscode.Demo-Ext_1@2026.4.0",
	}, "\r\n")

	got := ParseVSCodeExtensionsOutput(raw)
	want := map[string]string{
		"golang.go":            "0.46.1",
		"hashicorp.terraform":  "2.34.3",
		"example.pre-ext":      "1.2.3-rc.1+build.4",
		"ms-vscode.demo-ext_1": "2026.4.0",
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("ParseVSCodeExtensionsOutput mismatch:\ngot:  %#v\nwant: %#v", got, want)
	}
}

func TestValidateVSCodeExtensionIDAndVersion(t *testing.T) {
	for _, validID := range []string{"golang.go", "Rust-Lang.rust-analyzer", "example.ext_1.sub"} {
		if err := ValidateVSCodeExtensionID(validID); err != nil {
			t.Fatalf("expected valid ID %q, got error: %v", validID, err)
		}
	}
	for _, invalidID := range []string{"", "   ", "nopublisher", ".leadingdot", "bad.id&calc", "bad.id@1.0.0", "bad id.ext", "*"} {
		if err := ValidateVSCodeExtensionID(invalidID); err == nil {
			t.Fatalf("expected invalid ID %q to fail validation", invalidID)
		}
	}

	for _, validVer := range []string{"0.46.1", "2026.4.0", "1.2.3-pre.1+meta"} {
		if err := ValidateVSCodeExtensionVersion(validVer); err != nil {
			t.Fatalf("expected valid version %q, got error: %v", validVer, err)
		}
	}
	for _, invalidVer := range []string{"", "   ", "1.0.0&whoami", "1.0.0 2.0.0", "1.0.0@extra"} {
		if err := ValidateVSCodeExtensionVersion(invalidVer); err == nil {
			t.Fatalf("expected invalid version %q to fail validation", invalidVer)
		}
	}
}

func TestResolveVSCodeCommandOrder(t *testing.T) {
	tmp := t.TempDir()
	localAppData := filepath.Join(tmp, "LocalAppData")
	programFiles := filepath.Join(tmp, "ProgramFiles")
	localCodeCmd := filepath.Join(localAppData, "Programs", "Microsoft VS Code", "bin", "code.cmd")
	progCodeCmd := filepath.Join(programFiles, "Microsoft VS Code", "bin", "code.cmd")
	customCmd := filepath.Join(tmp, "custom", "code.cmd")

	makeEnv := func(pathMap map[string]string, files map[string]bool, envVars map[string]string, goos string) vsCodeLookupEnv {
		return vsCodeLookupEnv{
			lookPath: func(name string) (string, error) {
				if p, ok := pathMap[name]; ok {
					return p, nil
				}
				return "", errors.New("not in PATH")
			},
			isFile: func(p string) bool {
				return files[p]
			},
			getenv: func(k string) string {
				return envVars[k]
			},
			goos: goos,
		}
	}

	// 1. Explicit file path exists -> returned directly
	got, err := resolveVSCodeCommandWithEnv(customCmd, makeEnv(nil, map[string]bool{customCmd: true}, nil, "windows"))
	if err != nil || got != customCmd {
		t.Fatalf("expected explicit path %q, got %q err=%v", customCmd, got, err)
	}

	// 2. Explicit missing file path -> ErrVSCodeNotFound
	_, err = resolveVSCodeCommandWithEnv(customCmd, makeEnv(nil, nil, nil, "windows"))
	if !errors.Is(err, ErrVSCodeNotFound) {
		t.Fatalf("expected ErrVSCodeNotFound for missing explicit path, got %v", err)
	}

	// 3. Explicit bare name on Windows prefers <name>.cmd
	got, err = resolveVSCodeCommandWithEnv("code-insiders", makeEnv(
		map[string]string{
			"code-insiders.cmd": `C:\VSCode\bin\code-insiders.cmd`,
			"code-insiders":     `C:\VSCode\bin\code-insiders`,
		}, nil, nil, "windows"))
	if err != nil || got != `C:\VSCode\bin\code-insiders.cmd` {
		t.Fatalf("expected code-insiders.cmd, got %q err=%v", got, err)
	}

	// 4. Auto-discovery prefers PATH code.cmd over PATH code
	got, err = resolveVSCodeCommandWithEnv("", makeEnv(
		map[string]string{
			"code.cmd": `C:\VSCode\bin\code.cmd`,
			"code":     `C:\VSCode\bin\code`,
		},
		map[string]bool{localCodeCmd: true, progCodeCmd: true},
		map[string]string{"LOCALAPPDATA": localAppData, "ProgramFiles": programFiles},
		"windows",
	))
	if err != nil || got != `C:\VSCode\bin\code.cmd` {
		t.Fatalf("expected PATH code.cmd first, got %q err=%v", got, err)
	}

	// 5. Auto-discovery falls back to PATH code when code.cmd absent
	got, err = resolveVSCodeCommandWithEnv("", makeEnv(
		map[string]string{"code": "/usr/bin/code"},
		map[string]bool{localCodeCmd: true},
		map[string]string{"LOCALAPPDATA": localAppData},
		"linux",
	))
	if err != nil || got != "/usr/bin/code" {
		t.Fatalf("expected PATH code second, got %q err=%v", got, err)
	}

	// 6. Auto-discovery falls back to %LOCALAPPDATA%\Programs\Microsoft VS Code\bin\code.cmd
	got, err = resolveVSCodeCommandWithEnv("", makeEnv(
		nil,
		map[string]bool{localCodeCmd: true, progCodeCmd: true},
		map[string]string{"LOCALAPPDATA": localAppData, "ProgramFiles": programFiles},
		"windows",
	))
	if err != nil || got != localCodeCmd {
		t.Fatalf("expected LOCALAPPDATA code.cmd third, got %q err=%v", got, err)
	}

	// 7. Auto-discovery falls back to %ProgramFiles%\Microsoft VS Code\bin\code.cmd
	got, err = resolveVSCodeCommandWithEnv("", makeEnv(
		nil,
		map[string]bool{progCodeCmd: true},
		map[string]string{"LOCALAPPDATA": localAppData, "ProgramFiles": programFiles},
		"windows",
	))
	if err != nil || got != progCodeCmd {
		t.Fatalf("expected ProgramFiles code.cmd fourth, got %q err=%v", got, err)
	}

	// 8. Not found anywhere -> ErrVSCodeNotFound
	_, err = resolveVSCodeCommandWithEnv("", makeEnv(nil, nil, map[string]string{"LOCALAPPDATA": localAppData, "ProgramFiles": programFiles}, "windows"))
	if !errors.Is(err, ErrVSCodeNotFound) {
		t.Fatalf("expected ErrVSCodeNotFound when absent everywhere, got %v", err)
	}
}

func TestExecVSCodeClientActionsValidationAndSerialization(t *testing.T) {
	var mu sync.Mutex
	var calls [][]string
	var inFlight atomic.Int32
	var maxInFlight atomic.Int32

	runner := func(_ context.Context, exe string, args ...string) (string, string, error) {
		cur := inFlight.Add(1)
		for {
			prev := maxInFlight.Load()
			if cur <= prev || maxInFlight.CompareAndSwap(prev, cur) {
				break
			}
		}
		defer inFlight.Add(-1)

		time.Sleep(5 * time.Millisecond)

		mu.Lock()
		calls = append(calls, append([]string{exe}, args...))
		mu.Unlock()

		if len(args) > 0 && args[0] == "--list-extensions" {
			return "Golang.Go@0.46.1\nexample.ext@1.0.0\n", "stderr warning ignored\n", nil
		}
		if len(args) > 1 && args[0] == "--uninstall-extension" && args[1] == "example.blocked" {
			return "", "Cannot uninstall 'example.blocked'. 'example.parent' depends on this.\n", errors.New("exit status 1")
		}
		return "ok\n", "", nil
	}

	client := NewExecVSCodeClient(runner)
	client.env = vsCodeLookupEnv{
		lookPath: func(name string) (string, error) {
			if name == "code.cmd" {
				return `C:\VSCode\bin\code.cmd`, nil
			}
			return "", errors.New("not found")
		},
		isFile: func(string) bool { return false },
		getenv: func(string) string { return "" },
		goos:   "windows",
	}

	ctx := context.Background()
	listed, err := client.ListInstalled(ctx, "")
	if err != nil {
		t.Fatalf("ListInstalled failed: %v", err)
	}
	wantListed := map[string]string{"golang.go": "0.46.1", "example.ext": "1.0.0"}
	if !reflect.DeepEqual(listed, wantListed) {
		t.Fatalf("ListInstalled mismatch: got %#v want %#v", listed, wantListed)
	}

	if err := client.Install(ctx, "", "Golang.Go", "0.46.2"); err != nil {
		t.Fatalf("Install failed: %v", err)
	}
	if err := client.Uninstall(ctx, "", "Example.Ext"); err != nil {
		t.Fatalf("Uninstall failed: %v", err)
	}
	if err := client.Uninstall(ctx, "", "example.blocked"); err == nil || !strings.Contains(err.Error(), "depends on this") {
		t.Fatalf("expected dependency error from Uninstall, got %v", err)
	}

	// Reject malformed IDs/versions before invoking runner.
	if err := client.Install(ctx, "", "bad.ext&calc", "1.0.0"); err == nil {
		t.Fatal("expected Install to reject malformed extension ID")
	}
	if err := client.Install(ctx, "", "golang.go", "1.0.0&calc"); err == nil {
		t.Fatal("expected Install to reject malformed version")
	}
	if err := client.Uninstall(ctx, "", "bad.ext|cmd"); err == nil {
		t.Fatal("expected Uninstall to reject malformed extension ID")
	}

	wantFirstCalls := [][]string{
		{`C:\VSCode\bin\code.cmd`, "--list-extensions", "--show-versions"},
		{`C:\VSCode\bin\code.cmd`, "--install-extension", "golang.go@0.46.2", "--force"},
		{`C:\VSCode\bin\code.cmd`, "--uninstall-extension", "example.ext"},
		{`C:\VSCode\bin\code.cmd`, "--uninstall-extension", "example.blocked"},
	}
	if !reflect.DeepEqual(calls, wantFirstCalls) {
		t.Fatalf("recorded CLI calls mismatch:\ngot:  %#v\nwant: %#v", calls, wantFirstCalls)
	}

	// Verify concurrent invocations are serialized (maxInFlight == 1).
	var wg sync.WaitGroup
	errCh := make(chan error, 6)
	for i := 0; i < 6; i++ {
		wg.Add(1)
		go func(idx int) {
			defer wg.Done()
			if err := client.Install(ctx, "", fmt.Sprintf("example.ext%d", idx), "1.0.0"); err != nil {
				errCh <- err
			}
		}(i)
	}
	wg.Wait()
	close(errCh)
	for e := range errCh {
		t.Fatalf("concurrent Install failed: %v", e)
	}
	if got := maxInFlight.Load(); got != 1 {
		t.Fatalf("expected serialized VS Code CLI calls (maxInFlight=1), got %d", got)
	}
}

func TestDefaultVSCodeRunnerWithSpacePath(t *testing.T) {
	binDir := filepath.Join(t.TempDir(), "Microsoft VS Code", "bin")
	if err := os.MkdirAll(binDir, 0o755); err != nil {
		t.Fatal(err)
	}

	var stubPath string
	if runtime.GOOS == "windows" {
		stubPath = filepath.Join(binDir, "code.cmd")
		script := "@echo off\r\nif \"%1\"==\"--list-extensions\" (\r\n  echo Golang.Go@0.46.1\r\n  echo example.demo@1.2.3\r\n  exit /b 0\r\n)\r\nexit /b 1\r\n"
		if err := os.WriteFile(stubPath, []byte(script), 0o755); err != nil {
			t.Fatal(err)
		}
	} else {
		stubPath = filepath.Join(binDir, "code")
		script := "#!/bin/sh\nif [ \"$1\" = \"--list-extensions\" ]; then\n  printf 'Golang.Go@0.46.1\\nexample.demo@1.2.3\\n'\n  exit 0\nfi\nexit 1\n"
		if err := os.WriteFile(stubPath, []byte(script), 0o755); err != nil {
			t.Fatal(err)
		}
	}

	client := NewExecVSCodeClient(nil)
	got, err := client.ListInstalled(context.Background(), stubPath)
	if err != nil {
		t.Fatalf("ListInstalled via real runner failed: %v", err)
	}
	want := map[string]string{
		"golang.go":    "0.46.1",
		"example.demo": "1.2.3",
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("ListInstalled via real runner mismatch:\ngot:  %#v\nwant: %#v", got, want)
	}
}
