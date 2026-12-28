//go:build windows

package backend

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"testing"
	"time"
)

func TestBuildTaskEnvReplacesCaseInsensitiveDuplicates(t *testing.T) {
	base := []string{
		"PATH=C:\\Windows",
		"dotfiles_task_req_json=stale-json",
		"DOTFILES_TASK_REQ_FILE=C:\\stale.json",
		"USERNAME=alice",
	}
	got := buildTaskEnv(base, taskReqJSONEnv, `{"task_name":"demo"}`)
	jsonCount := 0
	fileCount := 0
	for _, kv := range got {
		k, v, _ := strings.Cut(kv, "=")
		if strings.EqualFold(k, taskReqJSONEnv) {
			jsonCount++
			if v != `{"task_name":"demo"}` {
				t.Fatalf("unexpected %s value: %q", k, v)
			}
		}
		if strings.EqualFold(k, taskReqFileEnv) {
			fileCount++
		}
	}
	if jsonCount != 1 || fileCount != 0 {
		t.Fatalf("expected 1 json env and 0 file env, got json=%d file=%d (%v)", jsonCount, fileCount, got)
	}
}

func TestScheduledTaskScriptsAvoidStdinReadToEnd(t *testing.T) {
	for name, script := range map[string]string{
		"get":    psGetScheduledTaskScript,
		"upsert": psUpsertScheduledTaskScript,
		"delete": psDeleteScheduledTaskScript,
	} {
		if strings.Contains(script, "[Console]::In") {
			t.Fatalf("%s script must not read [Console]::In (hangs under Windows PowerShell 5.1)", name)
		}
		if !strings.Contains(script, "DOTFILES_TASK_REQ_JSON") || !strings.Contains(script, "DOTFILES_TASK_REQ_FILE") {
			t.Fatalf("%s script must read DOTFILES_TASK_REQ_JSON / DOTFILES_TASK_REQ_FILE", name)
		}
	}

	// Verify Get script inspects all triggers and reads resident task settings.
	for _, needle := range []string{
		"@($task.Triggers)",
		"logon_and_interval",
		"multiple_instances",
		"execution_time_limit",
		"hidden",
		"priority",
		"disallow_start_on_batteries",
		"stop_if_going_on_batteries",
	} {
		if !strings.Contains(psGetScheduledTaskScript, needle) {
			t.Fatalf("get script missing %q", needle)
		}
	}

	// Verify Upsert script supports logon_and_interval and resident settings.
	for _, needle := range []string{
		"logon_and_interval",
		"WindowsIdentity",
		"MultipleInstances",
		"XmlConvert",
		"Priority",
		"Hidden",
		"AllowStartIfOnBatteries",
		"DontStopIfGoingOnBatteries",
	} {
		if !strings.Contains(psUpsertScheduledTaskScript, needle) {
			t.Fatalf("upsert script missing %q", needle)
		}
	}
}

func TestDefaultPowerShellRunnerNoHangAndInjectionSafe(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()

	// Payload contains PowerShell metacharacters, subexpressions, quotes, and Unicode text.
	// Passing via environment variable + ConvertFrom-Json must preserve them verbatim without execution.
	want := map[string]string{
		"task_name":   `Test; $(throw 'pwned') 'single' "double" ` + "`n",
		"description": "日本語と$env:USERNAMEと|&;<>の説明",
	}
	payload, err := json.Marshal(want)
	if err != nil {
		t.Fatal(err)
	}

	echoScript := `
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
if ($env:DOTFILES_TASK_REQ_FILE) {
  $raw = [System.IO.File]::ReadAllText($env:DOTFILES_TASK_REQ_FILE, [System.Text.UTF8Encoding]::new($false))
} else {
  $raw = $env:DOTFILES_TASK_REQ_JSON
}
$req = $raw | ConvertFrom-Json
@{ task_name = [string]$req.task_name; description = [string]$req.description } | ConvertTo-Json -Compress
`
	stdout, stderr, err := defaultPowerShellRunner(ctx, echoScript, payload)
	if err != nil {
		t.Fatalf("defaultPowerShellRunner inline failed (possible hang or PS error): err=%v stderr=%q", err, stderr)
	}
	var got map[string]string
	if err := json.Unmarshal([]byte(strings.TrimPrefix(strings.TrimSpace(stdout), "\ufeff")), &got); err != nil {
		t.Fatalf("unmarshal echo stdout failed: %v (stdout=%q)", err, stdout)
	}
	if got["task_name"] != want["task_name"] || got["description"] != want["description"] {
		t.Fatalf("round-trip mismatch:\ngot:  %#v\nwant: %#v", got, want)
	}

	// Large payload (> maxInlineTaskReqBytes) exercises the DOTFILES_TASK_REQ_FILE temp-file fallback.
	largeDesc := strings.Repeat("a", maxInlineTaskReqBytes+2048)
	largePayload, err := json.Marshal(map[string]string{
		"task_name":   "LargePayloadTask",
		"description": largeDesc,
	})
	if err != nil {
		t.Fatal(err)
	}
	stdout, stderr, err = defaultPowerShellRunner(ctx, echoScript, largePayload)
	if err != nil {
		t.Fatalf("defaultPowerShellRunner large payload failed: err=%v stderr=%q", err, stderr)
	}
	got = nil
	if err := json.Unmarshal([]byte(strings.TrimPrefix(strings.TrimSpace(stdout), "\ufeff")), &got); err != nil {
		t.Fatalf("unmarshal large echo stdout failed: %v", err)
	}
	if got["task_name"] != "LargePayloadTask" || len(got["description"]) != len(largeDesc) {
		t.Fatalf("large payload mismatch: task_name=%q desc_len=%d want=%d", got["task_name"], len(got["description"]), len(largeDesc))
	}
}

func TestWindowsTaskSchedulerClientLiveGetMissingDoesNotHang(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()

	client := newPlatformTaskSchedulerClient()
	taskName := fmt.Sprintf("NonExistentDotfilesProviderTest-%d", time.Now().UnixNano())
	_, found, err := client.Get(ctx, `\dotfiles\`, taskName)
	if err != nil {
		t.Fatalf("live Get on nonexistent task failed: %v", err)
	}
	if found {
		t.Fatalf("expected task %q not found", taskName)
	}
}
