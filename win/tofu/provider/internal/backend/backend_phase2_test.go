package backend

import (
	"context"
	"errors"
	"fmt"
	"reflect"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

func TestRegistryValidationAndMemoryStore(t *testing.T) {
	if got, err := NormalizeRegistryKeyPath(`/Software/Example/App/`); err != nil || got != `Software\Example\App` {
		t.Fatalf("NormalizeRegistryKeyPath mismatch: got=%q err=%v", got, err)
	}
	for _, bad := range []string{"", `HKCU\Software\App`, `HKEY_LOCAL_MACHINE\Software\App`, `HKLM\System`} {
		if _, err := NormalizeRegistryKeyPath(bad); err == nil {
			t.Fatalf("expected error for key_path %q", bad)
		}
	}

	if v, err := ValidateRegistryValue("reg_dword", "42"); err != nil || v.Type != RegTypeDWord || v.Value != "42" {
		t.Fatalf("REG_DWORD failed: %+v err=%v", v, err)
	}
	if v, err := ValidateRegistryValue("REG_QWORD", "18446744073709551615"); err != nil || v.Type != RegTypeQWord || v.Value != "18446744073709551615" {
		t.Fatalf("REG_QWORD failed: %+v err=%v", v, err)
	}
	if v, err := ValidateRegistryValue("REG_EXPAND_SZ", `%USERPROFILE%\bin`); err != nil || v.Value != `%USERPROFILE%\bin` {
		t.Fatalf("REG_EXPAND_SZ failed: %+v err=%v", v, err)
	}
	for _, tc := range [][2]string{
		{"REG_DWORD", "-1"},
		{"REG_DWORD", "4294967296"},
		{"REG_QWORD", "not-a-number"},
		{"REG_BINARY", "deadbeef"},
	} {
		if _, err := ValidateRegistryValue(tc[0], tc[1]); err == nil {
			t.Fatalf("expected error for %s=%q", tc[0], tc[1])
		}
	}

	ctx := context.Background()
	store := NewMemoryRegistryStore(map[string]RegistryValue{
		`Software\Demo\Opt`: {Type: RegTypeSZ, Value: "hello"},
	})
	got, ok, err := store.Get(ctx, `software/demo`, "opt")
	if err != nil || !ok || got.Value != "hello" || got.Type != RegTypeSZ {
		t.Fatalf("case-insensitive Get failed: got=%+v ok=%v err=%v", got, ok, err)
	}
	if err := store.Set(ctx, `Software\Demo`, "Count", RegistryValue{Type: RegTypeDWord, Value: "7"}); err != nil {
		t.Fatal(err)
	}
	if err := store.Delete(ctx, `Software\Demo`, "Opt"); err != nil {
		t.Fatal(err)
	}
	if _, ok, _ := store.Get(ctx, `Software\Demo`, "Opt"); ok {
		t.Fatal("expected Opt deleted")
	}
}

func TestExecMsiClientArgsAndExitCodes(t *testing.T) {
	var recorded [][]string
	exitCode := 0
	var runErr error

	runner := func(_ context.Context, args ...string) (string, int, error) {
		cp := append([]string(nil), args...)
		recorded = append(recorded, cp)
		return "ok", exitCode, runErr
	}
	lookup := func(_ context.Context) ([]MsiProduct, error) {
		return []MsiProduct{
			{
				ProductCode: "{11111111-2222-3333-4444-555555555555}",
				DisplayName: "Example Tool 2.0",
				Version:     "2.0.0",
			},
		}, nil
	}

	client := NewExecMsiClient(runner, lookup)
	ctx := context.Background()

	prod, found, err := client.FindInstalled(ctx, MsiQuery{DisplayNamePrefix: "example tool"})
	if err != nil || !found || prod.Version != "2.0.0" {
		t.Fatalf("FindInstalled prefix mismatch: prod=%+v found=%v err=%v", prod, found, err)
	}
	prod, found, err = client.FindInstalled(ctx, MsiQuery{ProductCode: "11111111-2222-3333-4444-555555555555"})
	if err != nil || !found || prod.ProductCode != "{11111111-2222-3333-4444-555555555555}" {
		t.Fatalf("FindInstalled normalized GUID mismatch: prod=%+v found=%v err=%v", prod, found, err)
	}

	// Exit 3010 (reboot required) treated as success for Install
	exitCode = 3010
	runErr = errors.New("exit status 3010")
	if err := client.Install(ctx, `C:\tmp\app.msi`, []string{"ALLUSERS=0", "MSIINSTALLPERUSER=1"}); err != nil {
		t.Fatalf("expected exit 3010 to succeed on Install, got %v", err)
	}
	wantInstall := []string{"/i", `C:\tmp\app.msi`, "/qn", "/norestart", "ALLUSERS=0", "MSIINSTALLPERUSER=1"}
	if !reflect.DeepEqual(recorded[0], wantInstall) {
		t.Fatalf("install args mismatch:\ngot:  %v\nwant: %v", recorded[0], wantInstall)
	}

	// Exit 1605 (already absent) treated as success for Uninstall
	exitCode = 1605
	runErr = errors.New("exit status 1605")
	if err := client.Uninstall(ctx, "11111111-2222-3333-4444-555555555555"); err != nil {
		t.Fatalf("expected exit 1605 to succeed on Uninstall, got %v", err)
	}
	wantUninstall := []string{"/x", "{11111111-2222-3333-4444-555555555555}", "/qn", "/norestart"}
	if !reflect.DeepEqual(recorded[1], wantUninstall) {
		t.Fatalf("uninstall args mismatch:\ngot:  %v\nwant: %v", recorded[1], wantUninstall)
	}

	// Non-zero fatal exit code fails
	exitCode = 1603
	runErr = errors.New("exit status 1603")
	if err := client.Install(ctx, `C:\tmp\app.msi`, nil); err == nil {
		t.Fatal("expected exit 1603 to fail")
	}
}

func TestExecMsiClientSerializesConcurrentOperations(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
	defer cancel()

	var active atomic.Int32
	var maxActive atomic.Int32
	runner := func(_ context.Context, _ ...string) (string, int, error) {
		cur := active.Add(1)
		for {
			prev := maxActive.Load()
			if cur <= prev || maxActive.CompareAndSwap(prev, cur) {
				break
			}
		}
		time.Sleep(10 * time.Millisecond)
		active.Add(-1)
		return "ok", 0, nil
	}

	client := NewExecMsiClient(runner, func(_ context.Context) ([]MsiProduct, error) { return nil, nil })

	const workers = 6
	errs := make([]error, workers)
	var wg sync.WaitGroup
	for i := 0; i < workers; i++ {
		wg.Add(1)
		go func(idx int) {
			defer wg.Done()
			if idx%2 == 0 {
				errs[idx] = client.Install(ctx, fmt.Sprintf(`C:\tmp\app-%d.msi`, idx), nil)
			} else {
				errs[idx] = client.Uninstall(ctx, fmt.Sprintf("{00000000-0000-0000-0000-%012d}", idx))
			}
		}(i)
	}
	wg.Wait()

	for i, err := range errs {
		if err != nil {
			t.Fatalf("worker %d failed: %v", i, err)
		}
	}
	if got := maxActive.Load(); got != 1 {
		t.Fatalf("expected max concurrent msiexec calls == 1, got %d", got)
	}
}

func TestExecMsiClientCancelWhileWaitingForLock(t *testing.T) {
	started := make(chan struct{})
	release := make(chan struct{})
	var calls atomic.Int32

	runner := func(_ context.Context, _ ...string) (string, int, error) {
		if calls.Add(1) == 1 {
			close(started)
			<-release
		}
		return "ok", 0, nil
	}

	client := NewExecMsiClient(runner, func(_ context.Context) ([]MsiProduct, error) { return nil, nil })

	firstDone := make(chan error, 1)
	go func() {
		firstDone <- client.Install(context.Background(), `C:\tmp\first.msi`, nil)
	}()

	select {
	case <-started:
	case <-time.After(5 * time.Second):
		close(release)
		t.Fatal("timed out waiting for first Install to enter runner")
	}

	waitCtx, cancel := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancel()
	err := client.Uninstall(waitCtx, "{11111111-2222-3333-4444-555555555555}")
	if !errors.Is(err, context.DeadlineExceeded) {
		close(release)
		t.Fatalf("expected DeadlineExceeded while waiting for msi lock, got %v", err)
	}

	close(release)
	select {
	case err := <-firstDone:
		if err != nil {
			t.Fatalf("first Install failed: %v", err)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("timed out waiting for first Install to finish")
	}
	if got := calls.Load(); got != 1 {
		t.Fatalf("canceled Uninstall must not invoke runner, got %d calls", got)
	}
}

func TestScheduledTaskNormalizationHashAndParse(t *testing.T) {
	if got := NormalizeTaskPath(""); got != `\dotfiles\` {
		t.Fatalf("empty task_path should default to \\dotfiles\\, got %q", got)
	}
	if got := NormalizeTaskPath("custom/sub"); got != `\custom\sub\` {
		t.Fatalf("unexpected normalized task_path: %q", got)
	}

	spec, err := NormalizeScheduledTaskSpec(ScheduledTaskSpec{
		TaskName:    "SyncJob",
		TaskPath:    "dotfiles",
		Execute:     `C:\Tools\sync.exe`,
		Arguments:   `--quiet`,
		TriggerType: "daily",
		DailyTime:   "09:30",
		Enabled:     true,
	})
	if err != nil {
		t.Fatalf("NormalizeScheduledTaskSpec failed: %v", err)
	}
	h1 := SpecSHA256(spec)
	spec2 := spec
	spec2.IntervalMinutes = 99 // ignored for daily trigger
	if h2 := SpecSHA256(spec2); h1 != h2 {
		t.Fatalf("expected deterministic hash ignoring irrelevant trigger fields: %s vs %s", h1, h2)
	}

	// Invalid specs
	for _, bad := range []ScheduledTaskSpec{
		{TaskName: "", Execute: "a.exe", TriggerType: "logon"},
		{TaskName: `bad\name`, Execute: "a.exe", TriggerType: "logon"},
		{TaskName: "ok", Execute: "a.exe", TriggerType: "daily", DailyTime: "25:00"},
		{TaskName: "ok", Execute: "a.exe", TriggerType: "interval", IntervalMinutes: 0},
		{TaskName: "ok", Execute: "a.exe", TriggerType: "weekly"},
	} {
		if _, err := NormalizeScheduledTaskSpec(bad); err == nil {
			t.Fatalf("expected validation error for %+v", bad)
		}
	}

	// ParseTaskGetResponse with UTF-8 BOM
	rawFound := "\ufeff" + `{"found":true,"task_name":"SyncJob","task_path":"\\dotfiles\\","execute":"C:\\Tools\\sync.exe","arguments":"--quiet","working_dir":"","trigger_type":"daily","daily_time":"09:30","interval_minutes":0,"description":"","enabled":true}`
	parsed, found, err := ParseTaskGetResponse(rawFound)
	if err != nil || !found {
		t.Fatalf("ParseTaskGetResponse failed: found=%v err=%v", found, err)
	}
	if SpecSHA256(parsed) != h1 {
		t.Fatalf("parsed task hash mismatch:\ngot:  %s\nwant: %s\nsummary:\n%s", SpecSHA256(parsed), h1, FormatTaskSpecSummary(parsed))
	}

	_, found, err = ParseTaskGetResponse(`{"found":false}`)
	if err != nil || found {
		t.Fatalf("expected found=false, got found=%v err=%v", found, err)
	}

	summary := FormatTaskSpecSummary(parsed)
	if !strings.Contains(summary, "daily_time=09:30") || !strings.Contains(summary, "enabled=true") {
		t.Fatalf("unexpected summary:\n%s", summary)
	}
}

func TestScheduledTaskRootPathSIDCompositeTriggerAndResidentSettings(t *testing.T) {
	if got := NormalizeTaskPath(`\`); got != `\` {
		t.Fatalf("root task_path '\\' must stay '\\', got %q", got)
	}
	if got := NormalizeTaskPath("/"); got != `\` {
		t.Fatalf("root task_path '/' must normalize to '\\', got %q", got)
	}

	// ResolveTaskName with and without SID (avoid double hyphen)
	if got, err := ResolveTaskName("cc-pages-serve", false, "S-1-5-21-1"); err != nil || got != "cc-pages-serve" {
		t.Fatalf("ResolveTaskName(false) mismatch: got=%q err=%v", got, err)
	}
	if got, err := ResolveTaskName("cc-pages-serve", true, "S-1-5-21-1000-1001"); err != nil || got != "cc-pages-serve-S-1-5-21-1000-1001" {
		t.Fatalf("ResolveTaskName(true) mismatch: got=%q err=%v", got, err)
	}
	if got, err := ResolveTaskName("cc-pages-serve-", true, "S-1-5-21-1000-1001"); err != nil || got != "cc-pages-serve-S-1-5-21-1000-1001" {
		t.Fatalf("ResolveTaskName(trailing hyphen) mismatch: got=%q err=%v", got, err)
	}
	if _, err := ResolveTaskName("cc-pages-serve", true, ""); err == nil {
		t.Fatal("expected error when append_user_sid=true and SID is empty")
	}
	if _, err := ResolveTaskName("-", true, "S-1-5-21-1"); err == nil {
		t.Fatal("expected error when prefix is empty after stripping hyphen")
	}

	// NormalizeExecutionTimeLimit & NormalizeMultipleInstances
	if got, err := NormalizeExecutionTimeLimit("P0D"); err != nil || got != "PT0S" {
		t.Fatalf("expected P0D -> PT0S, got %q err=%v", got, err)
	}
	if got, err := NormalizeExecutionTimeLimit("P3D"); err != nil || got != "PT72H" {
		t.Fatalf("expected P3D -> PT72H, got %q err=%v", got, err)
	}
	if got, err := NormalizeExecutionTimeLimit("pt1h30m"); err != nil || got != "PT1H30M" {
		t.Fatalf("expected pt1h30m -> PT1H30M, got %q err=%v", got, err)
	}
	if _, err := NormalizeExecutionTimeLimit("PT"); err == nil {
		t.Fatal("expected invalid duration PT to fail")
	}
	if got, err := NormalizeMultipleInstances("2"); err != nil || got != "IgnoreNew" {
		t.Fatalf("expected numeric MultipleInstances 2 -> IgnoreNew, got %q err=%v", got, err)
	}
	if _, err := NormalizeMultipleInstances("InvalidPolicy"); err == nil {
		t.Fatal("expected invalid MultipleInstances to fail")
	}

	// Full cc-pages resident spec at root path "\"
	spec, err := NormalizeScheduledTaskSpec(ScheduledTaskSpec{
		TaskName:                 "cc-pages-serve-S-1-5-21-1000-1001",
		TaskPath:                 `\`,
		Execute:                  `C:\Windows\System32\conhost.exe`,
		Arguments:                `--headless "C:\Users\example\AppData\Local\dotfiles\bin\cc-pages.exe" serve`,
		TriggerType:              TriggerLogonAndInterval,
		IntervalMinutes:          1,
		Description:              "cc-pages serve",
		Enabled:                  true,
		MultipleInstances:        "IgnoreNew",
		ExecutionTimeLimit:       "PT0S",
		Hidden:                   true,
		Priority:                 5,
		DisallowStartOnBatteries: false,
		StopIfGoingOnBatteries:   false,
	})
	if err != nil {
		t.Fatalf("NormalizeScheduledTaskSpec(cc-pages) failed: %v", err)
	}

	// ParseTaskGetResponse with uppercase C:\WINDOWS execute path should produce identical SpecSHA256
	rawWin := `{"found":true,"task_name":"cc-pages-serve-S-1-5-21-1000-1001","task_path":"\\","execute":"C:\\WINDOWS\\System32\\conhost.exe","arguments":"--headless \"C:\\Users\\example\\AppData\\Local\\dotfiles\\bin\\cc-pages.exe\" serve","working_dir":"","trigger_type":"logon_and_interval","daily_time":"","interval_minutes":1,"description":"cc-pages serve","enabled":true,"multiple_instances":"IgnoreNew","execution_time_limit":"PT0S","hidden":true,"priority":5,"disallow_start_on_batteries":false,"stop_if_going_on_batteries":false}`
	parsed, found, err := ParseTaskGetResponse(rawWin)
	if err != nil || !found {
		t.Fatalf("ParseTaskGetResponse(cc-pages) failed: found=%v err=%v", found, err)
	}
	if SpecSHA256(parsed) != SpecSHA256(spec) {
		t.Fatalf("expected case-insensitive Execute match for cc-pages:\nparsed:\n%s\nwant:\n%s", FormatTaskSpecSummary(parsed), FormatTaskSpecSummary(spec))
	}

	// Changing any resident setting changes SpecSHA256 (detects GUI drift)
	drifted := parsed
	drifted.Priority = 7
	if SpecSHA256(drifted) == SpecSHA256(spec) {
		t.Fatal("expected priority drift to change SpecSHA256")
	}
	drifted = parsed
	drifted.ExecutionTimeLimit = "PT72H"
	if SpecSHA256(drifted) == SpecSHA256(spec) {
		t.Fatal("expected execution_time_limit drift to change SpecSHA256")
	}
	drifted = parsed
	drifted.Hidden = false
	if SpecSHA256(drifted) == SpecSHA256(spec) {
		t.Fatal("expected hidden drift to change SpecSHA256")
	}
	drifted = parsed
	drifted.DisallowStartOnBatteries = true
	if SpecSHA256(drifted) == SpecSHA256(spec) {
		t.Fatal("expected battery setting drift to change SpecSHA256")
	}

	// Validation errors for logon_and_interval without interval_minutes and bad priority
	for _, bad := range []ScheduledTaskSpec{
		{TaskName: "ok", Execute: "a.exe", TriggerType: TriggerLogonAndInterval, IntervalMinutes: 0},
		{TaskName: "ok", Execute: "a.exe", TriggerType: TriggerLogon, Priority: 11},
		{TaskName: "ok", Execute: "a.exe", TriggerType: TriggerLogon, Priority: -1},
		{TaskName: "ok", Execute: "a.exe", TriggerType: TriggerLogon, ExecutionTimeLimit: "not-a-duration"},
		{TaskName: "ok", Execute: "a.exe", TriggerType: TriggerLogon, MultipleInstances: "Bogus"},
	} {
		if _, err := NormalizeScheduledTaskSpec(bad); err == nil {
			t.Fatalf("expected validation error for %+v", bad)
		}
	}
}
