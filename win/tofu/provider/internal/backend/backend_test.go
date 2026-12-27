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

func TestWingetTargetedCacheDeduplicatesAndInvalidatesPerPackage(t *testing.T) {
	t.Setenv(WingetCacheFileEnv, "")

	var listCalls atomic.Int32
	var ghqListCalls atomic.Int32
	var fzfListCalls atomic.Int32
	var installedFzf atomic.Bool
	var recordedArgsMu sync.Mutex
	var recordedListArgs [][]string

	runner := func(_ context.Context, args ...string) (string, error) {
		switch args[0] {
		case "list":
			listCalls.Add(1)
			recordedArgsMu.Lock()
			recordedListArgs = append(recordedListArgs, append([]string(nil), args...))
			recordedArgsMu.Unlock()

			var wantID, wantSrc string
			for i := 1; i < len(args); i++ {
				if args[i] == "--id" && i+1 < len(args) {
					wantID = args[i+1]
					i++
				} else if args[i] == "--source" && i+1 < len(args) {
					wantSrc = args[i+1]
					i++
				}
			}
			if wantSrc != "winget" {
				t.Errorf("expected --source winget in list args, got %v", args)
			}
			switch strings.ToLower(wantID) {
			case "x-motemen.ghq":
				ghqListCalls.Add(1)
				return "   \r- \r\\ \rName              Id                Version\n" +
					"-------------------------------------------\n" +
					"ghq               x-motemen.ghq     1.12.0\n", nil
			case "junegunn.fzf":
				fzfListCalls.Add(1)
				if !installedFzf.Load() {
					return "No installed package found matching input criteria.\n", nil
				}
				return "名前 ID           バージョン 利用可能\n" +
					"-------------------------------------\n" +
					"fzf  junegunn.fzf 0.67.0     0.76.0\n", nil
			default:
				return "No installed package found matching input criteria.\n", nil
			}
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
			entry, ok, err := client.FindInstalled(ctx, "x-motemen.ghq", "winget")
			if err != nil || !ok || entry.Version != "1.12.0" || entry.Source != "winget" {
				t.Errorf("unexpected FindInstalled result: entry=%+v ok=%v err=%v", entry, ok, err)
			}
		}()
	}
	wg.Wait()

	if got := ghqListCalls.Load(); got != 1 {
		t.Fatalf("expected winget list for ghq to run once across 8 parallel reads, got %d", got)
	}

	if _, ok, err := client.FindInstalled(ctx, "junegunn.fzf", "winget"); err != nil || ok {
		t.Fatalf("expected fzf absent before install: ok=%v err=%v", ok, err)
	}
	if err := client.Install(ctx, "junegunn.fzf", "0.67.0", "winget", "user"); err != nil {
		t.Fatal(err)
	}
	entry, ok, err := client.FindInstalled(ctx, "junegunn.fzf", "winget")
	if err != nil || !ok || entry.Version != "0.67.0" || entry.Source != "winget" {
		t.Fatalf("expected fzf present after install & per-package invalidation: entry=%+v ok=%v err=%v", entry, ok, err)
	}
	if got := fzfListCalls.Load(); got != 2 {
		t.Fatalf("expected winget list for fzf to run twice (before + after install), got %d", got)
	}

	// Installing fzf must NOT invalidate unrelated cached package ghq.
	if entry, ok, err := client.FindInstalled(ctx, "x-motemen.ghq", "winget"); err != nil || !ok || entry.Version != "1.12.0" {
		t.Fatalf("expected ghq still cached: entry=%+v ok=%v err=%v", entry, ok, err)
	}
	if got := ghqListCalls.Load(); got != 1 {
		t.Fatalf("expected ghq list calls to stay 1 after fzf install, got %d", got)
	}

	// Uninstall fzf -> invalidates fzf -> next lookup reports absent.
	if err := client.Uninstall(ctx, "junegunn.fzf"); err != nil {
		t.Fatal(err)
	}
	if _, ok, err := client.FindInstalled(ctx, "junegunn.fzf", "winget"); err != nil || ok {
		t.Fatalf("expected fzf absent after uninstall: ok=%v err=%v", ok, err)
	}
	if got := fzfListCalls.Load(); got != 3 {
		t.Fatalf("expected fzf list calls to be 3 after uninstall re-check, got %d", got)
	}

	// Verify every list call passed --id and --exact.
	recordedArgsMu.Lock()
	defer recordedArgsMu.Unlock()
	for _, a := range recordedListArgs {
		joined := strings.Join(a, " ")
		if !strings.Contains(joined, "--id ") || !strings.Contains(joined, "--exact") || !strings.Contains(joined, "--source winget") {
			t.Fatalf("expected targeted --id/--exact/--source args, got %v", a)
		}
	}
}

func TestWingetExternalCacheFileFastNegativeAndFallback(t *testing.T) {
	dir := t.TempDir()
	cacheFile := filepath.Join(dir, "winget-cache.json")
	cacheJSON := `{
  "version": 1,
  "list": {
    "winget": {
      "tokens": ["x-motemen.ghq"],
      "truncated": false
    },
    "msstore": {
      "tokens": [],
      "truncated": true
    }
  }
}`
	if err := os.WriteFile(cacheFile, []byte(cacheJSON), 0o600); err != nil {
		t.Fatal(err)
	}
	t.Setenv(WingetCacheFileEnv, cacheFile)

	var calls []string
	var installedFzf bool
	runner := func(_ context.Context, args ...string) (string, error) {
		calls = append(calls, strings.Join(args, " "))
		if args[0] == "install" {
			installedFzf = true
			return "ok", nil
		}
		joined := strings.Join(args, " ")
		if strings.Contains(joined, "x-motemen.ghq") {
			return "Name Id Version\n-------------------------\nghq  x-motemen.ghq 1.12.0\n", nil
		}
		if strings.Contains(joined, "junegunn.fzf") && installedFzf {
			return "Name Id Version\n-------------------------\nfzf  junegunn.fzf 0.75.0\n", nil
		}
		if strings.Contains(joined, "XPFCC4CD725961") {
			return "Name Id Version\n-----------------------------\nLINE XPFCC4CD725961 9.0.0\n", nil
		}
		return "No installed package found matching input criteria.\n", nil
	}

	client := NewExecWingetClient(runner)
	ctx := context.Background()

	// 1. Package absent from non-truncated winget cache -> 0 winget CLI calls!
	if _, ok, err := client.FindInstalled(ctx, "junegunn.fzf", "winget"); err != nil || ok {
		t.Fatalf("expected fast-negative miss for fzf: ok=%v err=%v", ok, err)
	}
	if len(calls) != 0 {
		t.Fatalf("expected 0 winget calls on external cache negative hit, got %v", calls)
	}

	// 2. Package present in cache tokens -> targeted query fetches installed version.
	entry, ok, err := client.FindInstalled(ctx, "x-motemen.ghq", "winget")
	if err != nil || !ok || entry.Version != "1.12.0" {
		t.Fatalf("expected ghq version 1.12.0: entry=%+v ok=%v err=%v", entry, ok, err)
	}
	if len(calls) != 1 || !strings.Contains(calls[0], "--id x-motemen.ghq --exact") {
		t.Fatalf("unexpected calls after ghq lookup: %v", calls)
	}

	// 3. Truncated msstore cache -> must fall back to targeted --source msstore query.
	entry, ok, err = client.FindInstalled(ctx, "XPFCC4CD725961", "msstore")
	if err != nil || !ok || entry.Version != "9.0.0" || entry.Source != "msstore" {
		t.Fatalf("expected msstore fallback to find LINE: entry=%+v ok=%v err=%v", entry, ok, err)
	}
	if len(calls) != 2 || !strings.Contains(calls[1], "--source msstore") {
		t.Fatalf("expected targeted --source msstore call, got %v", calls)
	}

	// 4. After Install of previously absent fzf, external cache is bypassed for fzf so post-install verification succeeds.
	if err := client.Install(ctx, "junegunn.fzf", "0.75.0", "winget", "user"); err != nil {
		t.Fatal(err)
	}
	entry, ok, err = client.FindInstalled(ctx, "junegunn.fzf", "winget")
	if err != nil || !ok || entry.Version != "0.75.0" {
		t.Fatalf("expected fzf found after install bypassing stale external cache: entry=%+v ok=%v err=%v", entry, ok, err)
	}
}

func TestParseWingetListSingleSpaceAndComparatorVersions(t *testing.T) {
	raw := strings.Join([]string{
		"名前 ID           バージョン 利用可能",
		"-------------------------------------",
		"fzf  junegunn.fzf 0.75.0     0.76.0",
		"Discord Discord.Discord 1.0.9275",
		"1Password  AgileBits.1Password  > 8.12.50.20",
		"AWS Command Line Interface v2 (User)  Amazon.AWSCLI  2.44.1.0  2.44.8  winget",
	}, "\r\n")

	if e, ok := ParseWingetListForPackage(raw, "junegunn.fzf"); !ok || e.Version != "0.75.0" {
		t.Fatalf("ParseWingetListForPackage(fzf) mismatch: ok=%v entry=%+v", ok, e)
	}
	if e, ok := ParseWingetListForPackage(raw, "Discord.Discord"); !ok || e.Version != "1.0.9275" {
		t.Fatalf("ParseWingetListForPackage(Discord) mismatch: ok=%v entry=%+v", ok, e)
	}
	if e, ok := ParseWingetListForPackage(raw, "AgileBits.1Password"); !ok || e.Version != "8.12.50.20" {
		t.Fatalf("ParseWingetListForPackage(1Password) mismatch: ok=%v entry=%+v", ok, e)
	}
	if e, ok := ParseWingetListForPackage(raw, "Amazon.AWSCLI"); !ok || e.Version != "2.44.1.0" || e.Source != "winget" {
		t.Fatalf("ParseWingetListForPackage(AWSCLI) mismatch: ok=%v entry=%+v", ok, e)
	}

	all := ParseWingetListOutput(raw)
	if all["junegunn.fzf"].Version != "0.75.0" {
		t.Fatalf("ParseWingetListOutput(fzf) mismatch: %+v", all["junegunn.fzf"])
	}
	if all["discord.discord"].Version != "1.0.9275" {
		t.Fatalf("ParseWingetListOutput(Discord) mismatch: %+v", all["discord.discord"])
	}
	if all["agilebits.1password"].Version != "8.12.50.20" {
		t.Fatalf("ParseWingetListOutput(1Password) mismatch: %+v", all["agilebits.1password"])
	}
	if all["amazon.awscli"].Version != "2.44.1.0" || all["amazon.awscli"].Source != "winget" {
		t.Fatalf("ParseWingetListOutput(AWSCLI) mismatch: %+v", all["amazon.awscli"])
	}
}
