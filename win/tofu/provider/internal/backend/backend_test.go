package backend

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

func TestPathLogicPreservesVarsAndRemovesOnlyTarget(t *testing.T) {
	env := map[string]string{
		"LOCALAPPDATA": `C:\Users\alice\AppData\Local`,
		"USERPROFILE":  `C:\Users\alice`,
	}
	lookup := func(k string) (string, bool) {
		v, ok := env[k]
		return v, ok
	}

	raw := `%USERPROFILE%\bin;C:\Windows\System32;%LOCALAPPDATA%\Programs\tool`
	target := `C:\Users\alice\AppData\Local\Programs\tool`

	if !PathContains(raw, target, lookup) {
		t.Fatalf("expected PathContains to match expanded %%LOCALAPPDATA%% entry")
	}

	added := PathWithEntry(`%USERPROFILE%\bin;C:\Tools;`, `C:\Users\alice\AppData\Local\Programs\opentofu`, "append", lookup)
	wantAdded := `%USERPROFILE%\bin;C:\Tools;C:\Users\alice\AppData\Local\Programs\opentofu`
	if added != wantAdded {
		t.Fatalf("append mismatch:\ngot:  %q\nwant: %q", added, wantAdded)
	}

	prepended := PathWithEntry(`%USERPROFILE%\bin;C:\Tools`, `C:\First`, "prepend", lookup)
	if prepended != `C:\First;%USERPROFILE%\bin;C:\Tools` {
		t.Fatalf("prepend mismatch: got %q", prepended)
	}

	removed := PathWithoutEntry(added, `c:/users/alice/appdata/local/programs/opentofu/`, lookup)
	if removed != `%USERPROFILE%\bin;C:\Tools` {
		t.Fatalf("remove mismatch: got %q", removed)
	}
}

func TestConflictHelpersAndBackup(t *testing.T) {
	if HasUpdateConflict("base", "base", "desired") {
		t.Fatal("actual == base should not be conflict")
	}
	if HasUpdateConflict("base", "desired", "desired") {
		t.Fatal("actual == desired should not be conflict")
	}
	if !HasUpdateConflict("base", "manual", "desired") {
		t.Fatal("actual != base && actual != desired must be conflict")
	}
	if !HasDestroyConflict("base", "manual") {
		t.Fatal("destroy with actual != base must be conflict")
	}
	if HasDestroyConflict("base", "base") {
		t.Fatal("destroy with actual == base should not be conflict")
	}

	diff := SimpleLineDiff("actual", "a\nb\n", "desired", "a\nc\n")
	if !strings.Contains(diff, "-b") || !strings.Contains(diff, "+c") {
		t.Fatalf("unexpected diff:\n%s", diff)
	}

	dir := t.TempDir()
	src := filepath.Join(dir, "config.yaml")
	if err := os.WriteFile(src, []byte("manual edit\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	now := time.Date(2026, 12, 25, 17, 30, 0, 0, time.UTC)
	bak, err := BackupFile(src, now)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.HasSuffix(bak, "config.yaml.dotfiles-bak-20261225173000") {
		t.Fatalf("unexpected backup name: %s", bak)
	}
	got, err := os.ReadFile(bak)
	if err != nil {
		t.Fatal(err)
	}
	if string(got) != "manual edit\n" {
		t.Fatalf("unexpected backup content: %q", string(got))
	}
}

func TestWingetSharedCacheCallsListOnceConcurrentlyAndInvalidates(t *testing.T) {
	var listCalls atomic.Int32
	var installedFzf atomic.Bool

	runner := func(_ context.Context, args ...string) (string, error) {
		switch args[0] {
		case "list":
			listCalls.Add(1)
			var b strings.Builder
			b.WriteString("   \r- \r\\ \rName              Id                Version  Source\n")
			b.WriteString("----------------------------------------------------\n")
			b.WriteString("ghq               x-motemen.ghq     1.12.0   winget\n")
			if installedFzf.Load() {
				b.WriteString("fzf               junegunn.fzf      0.67.0   winget\n")
			}
			return b.String(), nil
		case "install":
			installedFzf.Store(true)
			return "Successfully installed", nil
		case "uninstall":
			installedFzf.Store(false)
			return "Successfully uninstalled", nil
		default:
			return "", nil
		}
	}

	client := NewExecWingetClient(runner)
	ctx := context.Background()

	var wg sync.WaitGroup
	for i := 0; i < 8; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			entry, ok, err := client.FindInstalled(ctx, "x-motemen.ghq")
			if err != nil || !ok || entry.Version != "1.12.0" {
				t.Errorf("unexpected FindInstalled result: entry=%+v ok=%v err=%v", entry, ok, err)
			}
		}()
	}
	wg.Wait()

	if got := listCalls.Load(); got != 1 {
		t.Fatalf("expected winget list to run once across 8 parallel reads, got %d", got)
	}

	if _, ok, err := client.FindInstalled(ctx, "junegunn.fzf"); err != nil || ok {
		t.Fatalf("expected fzf absent before install: ok=%v err=%v", ok, err)
	}
	if err := client.Install(ctx, "junegunn.fzf", "0.67.0", "winget", "user"); err != nil {
		t.Fatal(err)
	}
	entry, ok, err := client.FindInstalled(ctx, "junegunn.fzf")
	if err != nil || !ok || entry.Version != "0.67.0" {
		t.Fatalf("expected fzf present after install & invalidation: entry=%+v ok=%v err=%v", entry, ok, err)
	}
	if got := listCalls.Load(); got != 2 {
		t.Fatalf("expected winget list to run twice (initial + after install), got %d", got)
	}
}
