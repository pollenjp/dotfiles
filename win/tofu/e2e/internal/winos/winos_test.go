package winos

import "testing"

func TestPathHelpers(t *testing.T) {
	raw := `C:\Windows\System32;D:\Tools\bin\`
	if !PathContains(raw, `d:/tools/bin`) {
		t.Fatal("expected case/slash-insensitive PathContains match")
	}
	if idx := PathIndex(raw, `C:\Windows\System32`); idx != 0 {
		t.Fatalf("expected index 0, got %d", idx)
	}

	prepended := PathWithEntry(raw, `D:\Sandbox\mise\shims`, "prepend")
	if PathIndex(prepended, `D:\Sandbox\mise\shims`) != 0 {
		t.Fatalf("expected prepended entry at index 0, got %q", prepended)
	}
	appended := PathWithEntry(raw, `D:\Sandbox\orca\bin`, "append")
	if PathIndex(appended, `D:\Sandbox\orca\bin`) != 2 {
		t.Fatalf("expected appended entry at index 2, got %q", appended)
	}
}

func TestParseScheduledTaskJSON(t *testing.T) {
	raw := "\uFEFF" + `{"found":true,"task_name":"cc-pages-serve-S-1-5-21-1","task_path":"\\","execute":"C:\\Windows\\System32\\conhost.exe","arguments":"--headless","working_dir":"C:\\Users\\example","description":"desc","enabled":true,"hidden":true,"priority":4,"trigger_count":2}`
	info, found, err := ParseScheduledTaskJSON(raw)
	if err != nil {
		t.Fatalf("ParseScheduledTaskJSON: %v", err)
	}
	if !found || info.TaskName != "cc-pages-serve-S-1-5-21-1" || info.WorkingDir != `C:\Users\example` || !info.Hidden || info.Priority != 4 || info.TriggerCnt != 2 {
		t.Fatalf("unexpected parsed task: %+v", info)
	}
}
