package backend

import (
	"context"
	"errors"
	"reflect"
	"strings"
	"testing"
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
