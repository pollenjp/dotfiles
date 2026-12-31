package runner

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/config"
)

func TestParseTFState(t *testing.T) {
	raw := []byte(`{
  "version": 4,
  "resources": [
    {
      "mode": "data",
      "type": "ignored",
      "name": "d",
      "instances": [{"attributes": {"origin": "installed"}}]
    },
    {
      "mode": "managed",
      "module": "module.base",
      "type": "windotfiles_winget_package",
      "name": "packages",
      "instances": [
        {"index_key": "fzf", "attributes": {"origin": "adopted"}},
        {"index_key": "thorium", "attributes": {"origin": "installed"}}
      ]
    },
    {
      "mode": "managed",
      "module": "module.base",
      "type": "windotfiles_registry_value",
      "name": "alt_tab",
      "instances": [
        {"index_key": 0, "attributes": {"origin": "installed"}}
      ]
    }
  ]
}`)
	insts, err := ParseTFState(raw)
	if err != nil {
		t.Fatalf("ParseTFState: %v", err)
	}
	if len(insts) != 3 {
		t.Fatalf("expected 3 instances, got %d: %+v", len(insts), insts)
	}
	if insts[0].Address != `module.base.windotfiles_winget_package.packages["fzf"]` || insts[0].Origin != "adopted" {
		t.Fatalf("unexpected inst[0]: %+v", insts[0])
	}
	if insts[2].Address != `module.base.windotfiles_registry_value.alt_tab[0]` || insts[2].Origin != "installed" {
		t.Fatalf("unexpected inst[2]: %+v", insts[2])
	}
}

func TestFilterOutPwshFromPath(t *testing.T) {
	pwshDir := `C:\Program Files\PowerShell\7`
	sysDir := `C:\Windows\System32`
	ps51Dir := `C:\Windows\System32\WindowsPowerShell\v1.0`
	in := pwshDir + ";" + sysDir + ";" + ps51Dir

	exists := func(p string) bool {
		switch p {
		case filepath.Join(pwshDir, "pwsh.exe"),
			filepath.Join(sysDir, "cmd.exe"),
			filepath.Join(ps51Dir, "powershell.exe"):
			return true
		default:
			return false
		}
	}

	got := FilterOutPwshFromPath(in, exists)
	if strings.Contains(got, pwshDir) {
		t.Fatalf("expected pwsh dir removed, got %q", got)
	}
	if !strings.Contains(got, sysDir) || !strings.Contains(got, ps51Dir) {
		t.Fatalf("expected System32 and PS5.1 dirs kept, got %q", got)
	}
}

func TestBuildIsolatedEnvAndOverlayCopy(t *testing.T) {
	env := BuildIsolatedEnv(
		[]string{
			"PATH=C:\\Windows\\System32",
			"DOTFILES_FORCE=1",
			"USERPROFILE=C:\\Users\\real",
		},
		map[string]string{
			"USERPROFILE": `D:\sandbox\home`,
		},
		[]string{`D:\sandbox\stubs`},
		config.ShellPwsh,
	)

	envMap := map[string]string{}
	for _, kv := range env {
		k, v, _ := strings.Cut(kv, "=")
		envMap[strings.ToUpper(k)] = v
	}
	if envMap["USERPROFILE"] != `D:\sandbox\home` {
		t.Fatalf("USERPROFILE not overridden: %q", envMap["USERPROFILE"])
	}
	if _, hasForce := envMap["DOTFILES_FORCE"]; hasForce {
		t.Fatal("DOTFILES_FORCE should be stripped by default")
	}
	if !strings.HasPrefix(envMap["PATH"], `D:\sandbox\stubs`) {
		t.Fatalf("stub dir not prepended to PATH: %q", envMap["PATH"])
	}

	dir := t.TempDir()
	src := filepath.Join(dir, "orig.bin")
	dst := filepath.Join(dir, "bump.bin")
	if err := os.WriteFile(src, []byte("MZ-stub-payload"), 0o755); err != nil {
		t.Fatal(err)
	}
	h1, err := sha256File(src)
	if err != nil {
		t.Fatal(err)
	}
	h2, err := CopyWithOverlayTrailer(src, dst, []byte("\n# trailer\n"))
	if err != nil {
		t.Fatal(err)
	}
	if h1 == h2 {
		t.Fatalf("expected different SHA-256 after overlay append, both %s", h1)
	}
}

func TestExtractBaseModuleSourceIgnoresRequiredProviders(t *testing.T) {
	tf := `terraform {
  required_providers {
    windotfiles = {
      source  = "registry.opentofu.org/pollenjp/windotfiles"
      version = "0.1.0"
    }
  }
}

module "base" {
  source         = "../../../../dotfiles/dotfiles/win/tofu/modules/base"
  repo_root      = "D:/a/dotfiles/dotfiles"
}
`
	got, ok := extractBaseModuleSource(tf)
	if !ok || got != "../../../../dotfiles/dotfiles/win/tofu/modules/base" {
		t.Fatalf("extractBaseModuleSource = (%q, %v), want relative base module path", got, ok)
	}
}

func TestLocalFileURLAndWriteLocalTestZip(t *testing.T) {
	if got := localFileURL(`D:\a\_temp\T4\mupdf.zip`); got != "file:///D:/a/_temp/T4/mupdf.zip" {
		t.Fatalf("localFileURL(windows) = %q", got)
	}
	if got := localFileURL("/tmp/e2e/mupdf.zip"); got != "file:///tmp/e2e/mupdf.zip" {
		t.Fatalf("localFileURL(posix) = %q", got)
	}

	zipPath := filepath.Join(t.TempDir(), "fixtures", "demo.zip")
	sha, fileURL, err := writeLocalTestZip(zipPath, []testZipEntry{
		{name: "pkg/", isDir: true},
		{name: "pkg/hello.txt", body: "hi"},
		{name: "pkg/link", body: "hello.txt", isSymlink: true},
	})
	if err != nil {
		t.Fatalf("writeLocalTestZip: %v", err)
	}
	if len(sha) != 64 || !strings.HasPrefix(fileURL, "file:///") {
		t.Fatalf("unexpected zip output: sha=%q url=%q", sha, fileURL)
	}
	if _, err := os.Stat(zipPath); err != nil {
		t.Fatalf("expected zip file written at %s: %v", zipPath, err)
	}
}
