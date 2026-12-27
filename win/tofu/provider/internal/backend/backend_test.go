package backend

import (
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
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

type fakeWingetExitError struct {
	code int
}

func (e *fakeWingetExitError) Error() string {
	return fmt.Sprintf("exit status 0x%x", uint32(e.code))
}

func (e *fakeWingetExitError) ExitCode() int {
	return e.code
}

func TestWingetSerializesConcurrentInvocations(t *testing.T) {
	t.Setenv(WingetCacheFileEnv, "")

	var inFlight atomic.Int32
	var maxInFlight atomic.Int32
	var totalCalls atomic.Int32

	runner := func(_ context.Context, args ...string) (string, error) {
		cur := inFlight.Add(1)
		for {
			prev := maxInFlight.Load()
			if cur <= prev || maxInFlight.CompareAndSwap(prev, cur) {
				break
			}
		}
		defer inFlight.Add(-1)

		totalCalls.Add(1)
		time.Sleep(5 * time.Millisecond)

		if len(args) > 0 && args[0] == "list" {
			var pkgID string
			for i := 1; i < len(args); i++ {
				if args[i] == "--id" && i+1 < len(args) {
					pkgID = args[i+1]
					break
				}
			}
			return fmt.Sprintf("Name Id Version\n-------------------------\nApp %s 1.0.0\n", pkgID), nil
		}
		return "ok", nil
	}

	client := NewExecWingetClient(runner)
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()

	const listCount = 12
	var wg sync.WaitGroup
	errCh := make(chan error, listCount+2)

	for i := 0; i < listCount; i++ {
		pkgID := fmt.Sprintf("Example.Pkg%d", i)
		wg.Add(1)
		go func(id string) {
			defer wg.Done()
			entry, ok, err := client.FindInstalled(ctx, id, "winget")
			if err != nil {
				errCh <- fmt.Errorf("FindInstalled(%s): %w", id, err)
				return
			}
			if !ok || entry.Version != "1.0.0" {
				errCh <- fmt.Errorf("FindInstalled(%s): unexpected entry=%+v ok=%v", id, entry, ok)
			}
		}(pkgID)
	}

	wg.Add(2)
	go func() {
		defer wg.Done()
		if err := client.Install(ctx, "Example.InstallTarget", "2.0.0", "winget", "user"); err != nil {
			errCh <- fmt.Errorf("Install: %w", err)
		}
	}()
	go func() {
		defer wg.Done()
		if err := client.Uninstall(ctx, "Example.UninstallTarget"); err != nil {
			errCh <- fmt.Errorf("Uninstall: %w", err)
		}
	}()

	wg.Wait()
	close(errCh)

	for err := range errCh {
		t.Error(err)
	}
	if got := maxInFlight.Load(); got != 1 {
		t.Fatalf("expected max concurrent winget invocations to be 1, got %d", got)
	}
	if got := totalCalls.Load(); got != listCount+2 {
		t.Fatalf("expected %d total winget calls, got %d", listCount+2, got)
	}
}

func TestWingetListRetriesTransientErrorsAndSucceeds(t *testing.T) {
	t.Setenv(WingetCacheFileEnv, "")

	cases := []struct {
		name        string
		failCodes   []int
		failOutputs []string
		wantSleeps  []time.Duration
	}{
		{
			name:        "unsigned_0x8A150001_empty_then_non_empty_stderr",
			failCodes:   []int{0x8A150001, 0x8A150001},
			failOutputs: []string{"", "An unexpected error occurred while executing the command:\n0x8a150001 : Internal Error\n"},
			wantSleeps:  []time.Duration{250 * time.Millisecond, 750 * time.Millisecond},
		},
		{
			name:        "signed_internal_error_minus_1978335231",
			failCodes:   []int{-1978335231},
			failOutputs: []string{""},
			wantSleeps:  []time.Duration{250 * time.Millisecond},
		},
		{
			name:        "unsigned_sqlite_terminated_0x8A15007E",
			failCodes:   []int{0x8A15007E},
			failOutputs: []string{"SQLite connection terminated\n"},
			wantSleeps:  []time.Duration{250 * time.Millisecond},
		},
		{
			name:        "signed_sqlite_terminated_minus_1978335106",
			failCodes:   []int{-1978335106},
			failOutputs: []string{""},
			wantSleeps:  []time.Duration{250 * time.Millisecond},
		},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			var calls int
			var sleeps []time.Duration

			runner := func(_ context.Context, _ ...string) (string, error) {
				idx := calls
				calls++
				if idx < len(tc.failCodes) {
					return tc.failOutputs[idx], &fakeWingetExitError{code: tc.failCodes[idx]}
				}
				return "Name Id Version\n-------------------------\nDemo Example.Tool 1.2.3\n", nil
			}

			client := NewExecWingetClient(runner).WithSleep(func(ctx context.Context, d time.Duration) error {
				sleeps = append(sleeps, d)
				return ctx.Err()
			})

			ctx := context.Background()
			entry, found, err := client.FindInstalled(ctx, "Example.Tool", "winget")
			if err != nil {
				t.Fatalf("expected retry to succeed, got err=%v", err)
			}
			if !found || entry.Version != "1.2.3" || entry.Source != "winget" {
				t.Fatalf("unexpected entry=%+v found=%v", entry, found)
			}
			wantCalls := len(tc.failCodes) + 1
			if calls != wantCalls {
				t.Fatalf("expected %d runner calls, got %d", wantCalls, calls)
			}
			if !reflect.DeepEqual(sleeps, tc.wantSleeps) {
				t.Fatalf("sleep schedule mismatch:\ngot:  %v\nwant: %v", sleeps, tc.wantSleeps)
			}

			// Subsequent lookup must reuse the cached successful result without invoking winget again.
			entry2, found2, err2 := client.FindInstalled(ctx, "Example.Tool", "winget")
			if err2 != nil || !found2 || entry2.Version != "1.2.3" {
				t.Fatalf("cached lookup mismatch: entry=%+v found=%v err=%v", entry2, found2, err2)
			}
			if calls != wantCalls {
				t.Fatalf("expected cached lookup not to call runner again, calls=%d", calls)
			}
		})
	}
}

func TestWingetListRetryExhaustedReturnsErrorAndDoesNotPoisonCache(t *testing.T) {
	t.Setenv(WingetCacheFileEnv, "")

	for _, tc := range []struct {
		name    string
		failOut string
	}{
		{name: "empty_output", failOut: ""},
		{name: "non_empty_error_output", failOut: "An unexpected error occurred: 0x8a150001\n"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			var calls int
			var shouldSucceed bool
			var sleeps []time.Duration

			runner := func(_ context.Context, _ ...string) (string, error) {
				calls++
				if !shouldSucceed {
					return tc.failOut, &fakeWingetExitError{code: 0x8A150001}
				}
				return "Name Id Version\n-------------------------\nDemo Example.Flaky 3.4.5\n", nil
			}

			client := NewExecWingetClient(runner).WithSleep(func(ctx context.Context, d time.Duration) error {
				sleeps = append(sleeps, d)
				return ctx.Err()
			})

			ctx := context.Background()
			_, found, err := client.FindInstalled(ctx, "Example.Flaky", "winget")
			if err == nil {
				t.Fatalf("expected error after exhausting retries, got found=%v err=nil", found)
			}
			var exitErr *fakeWingetExitError
			if !errors.As(err, &exitErr) || uint32(exitErr.ExitCode()) != 0x8A150001 {
				t.Fatalf("expected wrapped 0x8A150001 error, got %v", err)
			}
			if tc.failOut != "" && !strings.Contains(err.Error(), strings.TrimSpace(tc.failOut)) {
				t.Fatalf("expected error to include stderr output %q, got %q", tc.failOut, err.Error())
			}
			wantAttempts := len(defaultWingetRetryBackoffs) + 1
			if calls != wantAttempts {
				t.Fatalf("expected %d attempts (1 initial + %d retries), got %d", wantAttempts, len(defaultWingetRetryBackoffs), calls)
			}
			if !reflect.DeepEqual(sleeps, defaultWingetRetryBackoffs) {
				t.Fatalf("sleep schedule mismatch:\ngot:  %v\nwant: %v", sleeps, defaultWingetRetryBackoffs)
			}

			// Next call after recovery must not be poisoned by the previous failure.
			shouldSucceed = true
			entry, found, err := client.FindInstalled(ctx, "Example.Flaky", "winget")
			if err != nil || !found || entry.Version != "3.4.5" {
				t.Fatalf("expected recovery lookup to succeed: entry=%+v found=%v err=%v", entry, found, err)
			}
			if calls != wantAttempts+1 {
				t.Fatalf("expected 1 fresh runner call after recovery, total calls=%d", calls)
			}
		})
	}
}

func TestWingetListNoAppFoundAndNonTransientErrorsDoNotRetry(t *testing.T) {
	t.Setenv(WingetCacheFileEnv, "")

	t.Run("no_app_found_unsigned_and_signed", func(t *testing.T) {
		for _, tc := range []struct {
			name string
			err  error
		}{
			{name: "unsigned_0x8A150014", err: &fakeWingetExitError{code: 0x8A150014}},
			{name: "signed_minus_1978335212", err: &fakeWingetExitError{code: -1978335212}},
			{name: "wrapped_0x8A150014", err: fmt.Errorf("wrapped: %w", &fakeWingetExitError{code: 0x8A150014})},
		} {
			t.Run(tc.name, func(t *testing.T) {
				var calls int
				var sleepCalls int
				runner := func(_ context.Context, _ ...string) (string, error) {
					calls++
					return "No installed package found matching input criteria.\n", tc.err
				}
				client := NewExecWingetClient(runner).WithSleep(func(_ context.Context, _ time.Duration) error {
					sleepCalls++
					return nil
				})

				entry, found, err := client.FindInstalled(context.Background(), "Example.Absent", "winget")
				if err != nil || found || entry != (WingetEntry{}) {
					t.Fatalf("expected absent without error, got entry=%+v found=%v err=%v", entry, found, err)
				}
				if calls != 1 || sleepCalls != 0 {
					t.Fatalf("expected 1 call and 0 sleeps for NO_APPLICATIONS_FOUND, got calls=%d sleeps=%d", calls, sleepCalls)
				}

				// Cached absent result should not call runner again.
				if _, found2, err2 := client.FindInstalled(context.Background(), "Example.Absent", "winget"); err2 != nil || found2 {
					t.Fatalf("expected cached absent result, got found=%v err=%v", found2, err2)
				}
				if calls != 1 {
					t.Fatalf("expected cached absent lookup not to invoke runner again, calls=%d", calls)
				}
			})
		}
	})

	t.Run("non_transient_errors_fail_immediately", func(t *testing.T) {
		for _, tc := range []struct {
			name string
			code int
			out  string
		}{
			{name: "source_data_missing_0x8A15000F", code: 0x8A15000F, out: "Failed when opening source(s); try the 'source reset' command\n"},
			{name: "generic_exit_1", code: 1, out: "unexpected failure\n"},
			{name: "signal_minus_1", code: -1, out: ""},
		} {
			t.Run(tc.name, func(t *testing.T) {
				var calls int
				var sleepCalls int
				runner := func(_ context.Context, _ ...string) (string, error) {
					calls++
					return tc.out, &fakeWingetExitError{code: tc.code}
				}
				client := NewExecWingetClient(runner).WithSleep(func(_ context.Context, _ time.Duration) error {
					sleepCalls++
					return nil
				})

				_, found, err := client.FindInstalled(context.Background(), "Example.Error", "winget")
				if err == nil || found {
					t.Fatalf("expected immediate error, got found=%v err=%v", found, err)
				}
				if calls != 1 || sleepCalls != 0 {
					t.Fatalf("expected 1 call and 0 sleeps for non-transient error, got calls=%d sleeps=%d", calls, sleepCalls)
				}
				if tc.out != "" && !strings.Contains(err.Error(), strings.TrimSpace(tc.out)) {
					t.Fatalf("expected error message to retain output %q, got %q", tc.out, err.Error())
				}
			})
		}
	})
}

func TestWingetListRespectsContextCancellation(t *testing.T) {
	t.Setenv(WingetCacheFileEnv, "")

	t.Run("cancel_during_default_backoff_sleep", func(t *testing.T) {
		// Verify defaultWingetSleep wakes up promptly on ctx cancellation even for a long duration.
		sleepCtx, sleepCancel := context.WithCancel(context.Background())
		go func() {
			time.Sleep(10 * time.Millisecond)
			sleepCancel()
		}()
		start := time.Now()
		if err := defaultWingetSleep(sleepCtx, 10*time.Second); !errors.Is(err, context.Canceled) {
			t.Fatalf("expected defaultWingetSleep to return context.Canceled, got %v", err)
		}
		if elapsed := time.Since(start); elapsed >= 5*time.Second {
			t.Fatalf("expected defaultWingetSleep to abort 10s timer promptly, took %v", elapsed)
		}

		// Verify FindInstalled surfaces retry-backoff cancellation without issuing a second attempt.
		var calls atomic.Int32
		ctx, cancel := context.WithCancel(context.Background())
		defer cancel()

		runner := func(_ context.Context, _ ...string) (string, error) {
			calls.Add(1)
			return "", &fakeWingetExitError{code: 0x8A150001}
		}

		client := NewExecWingetClient(runner).WithSleep(func(sleepCtx context.Context, d time.Duration) error {
			if d != defaultWingetRetryBackoffs[0] {
				t.Errorf("unexpected first backoff delay: %v", d)
			}
			cancel()
			return defaultWingetSleep(sleepCtx, 10*time.Second)
		})
		_, _, err := client.FindInstalled(ctx, "Example.CancelSleep", "winget")

		if !errors.Is(err, context.Canceled) {
			t.Fatalf("expected context.Canceled, got %v", err)
		}
		if !strings.Contains(err.Error(), "retry backoff") {
			t.Fatalf("expected retry backoff cancellation message, got %q", err.Error())
		}
		if calls.Load() != 1 {
			t.Fatalf("expected only 1 attempt before cancellation, got %d", calls.Load())
		}
	})

	t.Run("cancel_during_runner_skips_backoff_sleep", func(t *testing.T) {
		ctx, cancel := context.WithCancel(context.Background())
		var calls int
		var sleepCalls int

		runner := func(_ context.Context, _ ...string) (string, error) {
			calls++
			cancel()
			return "", &fakeWingetExitError{code: 0x8A150001}
		}

		client := NewExecWingetClient(runner).WithSleep(func(_ context.Context, _ time.Duration) error {
			sleepCalls++
			return nil
		})

		_, _, err := client.FindInstalled(ctx, "Example.CancelRunner", "winget")
		if !errors.Is(err, context.Canceled) {
			t.Fatalf("expected context.Canceled, got %v", err)
		}
		if calls != 1 || sleepCalls != 0 {
			t.Fatalf("expected 1 call and 0 sleeps when ctx canceled during runner, got calls=%d sleeps=%d", calls, sleepCalls)
		}
	})

	t.Run("cancel_while_waiting_for_semaphore", func(t *testing.T) {
		entered := make(chan struct{})
		release := make(chan struct{})

		runner := func(_ context.Context, args ...string) (string, error) {
			if strings.Contains(strings.Join(args, " "), "Example.Holder") {
				close(entered)
				<-release
				return "Name Id Version\n-------------------------\nHolder Example.Holder 1.0.0\n", nil
			}
			return "Name Id Version\n-------------------------\nWaiter Example.Waiter 1.0.0\n", nil
		}

		client := NewExecWingetClient(runner)
		holderDone := make(chan error, 1)
		go func() {
			_, _, err := client.FindInstalled(context.Background(), "Example.Holder", "winget")
			holderDone <- err
		}()

		<-entered
		waitCtx, cancel := context.WithTimeout(context.Background(), 30*time.Millisecond)
		defer cancel()

		_, _, err := client.FindInstalled(waitCtx, "Example.Waiter", "winget")
		if !errors.Is(err, context.DeadlineExceeded) {
			close(release)
			t.Fatalf("expected context.DeadlineExceeded while waiting on semaphore, got %v", err)
		}

		close(release)
		if holderErr := <-holderDone; holderErr != nil {
			t.Fatalf("holder lookup failed: %v", holderErr)
		}
	})
}
