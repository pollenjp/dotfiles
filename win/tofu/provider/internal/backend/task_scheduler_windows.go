//go:build windows

package backend

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"strings"
)

const (
	taskReqJSONEnv        = "DOTFILES_TASK_REQ_JSON"
	taskReqFileEnv        = "DOTFILES_TASK_REQ_FILE"
	maxInlineTaskReqBytes = 16 * 1024
)

// PowerShellRunner invokes PowerShell with fixed script text and a UTF-8 JSON payload.
// All dynamic values are passed exclusively as JSON via environment variable (or temp file
// when large) and parsed via ConvertFrom-Json to guarantee immunity against command injection
// while avoiding Windows PowerShell 5.1 stdin pipe deadlocks.
type PowerShellRunner func(ctx context.Context, script string, payloadJSON []byte) (stdout, stderr string, err error)

type windowsTaskSchedulerClient struct {
	run PowerShellRunner
}

func newPlatformTaskSchedulerClient() TaskSchedulerClient {
	return &windowsTaskSchedulerClient{run: defaultPowerShellRunner}
}

func buildTaskEnv(baseEnv []string, key, value string) []string {
	env := make([]string, 0, len(baseEnv)+1)
	for _, entry := range baseEnv {
		k, _, ok := strings.Cut(entry, "=")
		if ok && (strings.EqualFold(k, taskReqJSONEnv) || strings.EqualFold(k, taskReqFileEnv)) {
			continue
		}
		env = append(env, entry)
	}
	return append(env, key+"="+value)
}

func defaultPowerShellRunner(ctx context.Context, script string, payloadJSON []byte) (string, string, error) {
	var envKey, envVal string
	if len(payloadJSON) <= maxInlineTaskReqBytes {
		envKey = taskReqJSONEnv
		envVal = string(payloadJSON)
	} else {
		f, err := os.CreateTemp("", "windotfiles-task-req-*.json")
		if err != nil {
			return "", "", fmt.Errorf("create temp task payload file: %w", err)
		}
		tmpPath := f.Name()
		defer func() { _ = os.Remove(tmpPath) }()
		if _, err := f.Write(payloadJSON); err != nil {
			_ = f.Close()
			return "", "", fmt.Errorf("write temp task payload file: %w", err)
		}
		if err := f.Close(); err != nil {
			return "", "", fmt.Errorf("close temp task payload file: %w", err)
		}
		envKey = taskReqFileEnv
		envVal = tmpPath
	}

	cmd := exec.CommandContext(
		ctx,
		"powershell.exe",
		"-NoProfile",
		"-NonInteractive",
		"-InputFormat", "None",
		"-ExecutionPolicy", "Bypass",
		"-Command", script,
	)
	cmd.Env = buildTaskEnv(os.Environ(), envKey, envVal)
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr
	err := cmd.Run()
	return stdout.String(), stderr.String(), err
}

const psGetScheduledTaskScript = `
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
if ($env:DOTFILES_TASK_REQ_FILE) {
  $raw = [System.IO.File]::ReadAllText($env:DOTFILES_TASK_REQ_FILE, [System.Text.UTF8Encoding]::new($false))
} else {
  $raw = $env:DOTFILES_TASK_REQ_JSON
}
if ([string]::IsNullOrWhiteSpace($raw)) {
  throw 'DOTFILES_TASK_REQ_JSON/DOTFILES_TASK_REQ_FILE is empty'
}
$req = $raw | ConvertFrom-Json
$task = Get-ScheduledTask -TaskPath $req.task_path -TaskName $req.task_name -ErrorAction SilentlyContinue
if ($null -eq $task) {
  @{ found = $false } | ConvertTo-Json -Compress
  exit 0
}
$exec = ''
$args = ''
$wdir = ''
if ($task.Actions -and $task.Actions.Count -gt 0) {
  $act = @($task.Actions)[0]
  if ($act.Execute) { $exec = [string]$act.Execute }
  if ($act.Arguments) { $args = [string]$act.Arguments }
  if ($act.WorkingDirectory) { $wdir = [string]$act.WorkingDirectory }
}
$logonCount = 0
$dailyCount = 0
$intervalCount = 0
$unknownCount = 0
$dtime = ''
$imins = [int64]0
foreach ($tr in @($task.Triggers)) {
  if ($null -eq $tr) { continue }
  $cls = [string]$tr.CimClass.CimClassName
  $repInterval = ''
  $repDuration = ''
  if ($null -ne $tr.Repetition) {
    if ($null -ne $tr.Repetition.Interval) { $repInterval = [string]$tr.Repetition.Interval }
    if ($null -ne $tr.Repetition.Duration) { $repDuration = [string]$tr.Repetition.Duration }
  }
  if ($cls -eq 'MSFT_TaskLogonTrigger') {
    $logonCount++
    if ($repInterval -ne '') {
      if ($repDuration -ne '') {
        $unknownCount++
      } elseif ($repInterval -match '^P(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$') {
        $d = if ($Matches[1]) { [int64]$Matches[1] } else { [int64]0 }
        $h = if ($Matches[2]) { [int64]$Matches[2] } else { [int64]0 }
        $m = if ($Matches[3]) { [int64]$Matches[3] } else { [int64]0 }
        $mins = ($d * 1440) + ($h * 60) + $m
        if ($mins -gt 0) {
          $intervalCount++
          $imins = $mins
        } else {
          $unknownCount++
        }
      } else {
        $unknownCount++
      }
    }
  } elseif ($cls -eq 'MSFT_TaskDailyTrigger') {
    $dailyCount++
    if ($tr.StartBoundary) {
      try {
        $dt = [datetime]::Parse([string]$tr.StartBoundary)
        $dtime = $dt.ToString('HH:mm')
      } catch {}
    }
    if ($repInterval -ne '') {
      $unknownCount++
    }
  } elseif ($repInterval -ne '') {
    if ($repDuration -ne '') {
      $unknownCount++
    } elseif ($repInterval -match '^P(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$') {
      $d = if ($Matches[1]) { [int64]$Matches[1] } else { [int64]0 }
      $h = if ($Matches[2]) { [int64]$Matches[2] } else { [int64]0 }
      $m = if ($Matches[3]) { [int64]$Matches[3] } else { [int64]0 }
      $mins = ($d * 1440) + ($h * 60) + $m
      if ($mins -gt 0) {
        $intervalCount++
        $imins = $mins
      } else {
        $unknownCount++
      }
    } else {
      $unknownCount++
    }
  } else {
    $unknownCount++
  }
}
$ttype = ''
if ($unknownCount -gt 0 -or $logonCount -gt 1 -or $dailyCount -gt 1 -or $intervalCount -gt 1) {
  $ttype = 'custom'
} elseif ($logonCount -eq 1 -and $intervalCount -eq 1 -and $dailyCount -eq 0) {
  $ttype = 'logon_and_interval'
} elseif ($logonCount -eq 1 -and $intervalCount -eq 0 -and $dailyCount -eq 0) {
  $ttype = 'logon'
} elseif ($dailyCount -eq 1 -and $logonCount -eq 0 -and $intervalCount -eq 0) {
  $ttype = 'daily'
} elseif ($intervalCount -eq 1 -and $logonCount -eq 0 -and $dailyCount -eq 0) {
  $ttype = 'interval'
} elseif ($logonCount -gt 0 -or $dailyCount -gt 0 -or $intervalCount -gt 0) {
  $ttype = 'custom'
}
$desc = ''
if ($task.Description) { $desc = [string]$task.Description }
$enabled = $true
$multipleInstances = 'IgnoreNew'
$execTimeLimit = 'PT72H'
$hidden = $false
$priority = [int64]7
$disallowOnBatteries = $false
$stopOnBatteries = $false
if ($task.Settings) {
  if ($null -ne $task.Settings.Enabled) { $enabled = [bool]$task.Settings.Enabled }
  if ($null -ne $task.Settings.MultipleInstances -and [string]$task.Settings.MultipleInstances -ne '') {
    $multipleInstances = [string]$task.Settings.MultipleInstances
  }
  if ($null -ne $task.Settings.ExecutionTimeLimit -and [string]$task.Settings.ExecutionTimeLimit -ne '') {
    $execTimeLimit = [string]$task.Settings.ExecutionTimeLimit
  }
  if ($null -ne $task.Settings.Hidden) { $hidden = [bool]$task.Settings.Hidden }
  if ($null -ne $task.Settings.Priority) { $priority = [int64]$task.Settings.Priority }
  if ($null -ne $task.Settings.DisallowStartIfOnBatteries) { $disallowOnBatteries = [bool]$task.Settings.DisallowStartIfOnBatteries }
  if ($null -ne $task.Settings.StopIfGoingOnBatteries) { $stopOnBatteries = [bool]$task.Settings.StopIfGoingOnBatteries }
}
@{
  found                       = $true
  task_name                   = [string]$task.TaskName
  task_path                   = [string]$task.TaskPath
  execute                     = $exec
  arguments                   = $args
  working_dir                 = $wdir
  trigger_type                = $ttype
  daily_time                  = $dtime
  interval_minutes            = [int64]$imins
  description                 = $desc
  enabled                     = $enabled
  multiple_instances          = $multipleInstances
  execution_time_limit        = $execTimeLimit
  hidden                      = $hidden
  priority                    = [int64]$priority
  disallow_start_on_batteries = $disallowOnBatteries
  stop_if_going_on_batteries  = $stopOnBatteries
} | ConvertTo-Json -Compress
`

const psUpsertScheduledTaskScript = `
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
if ($env:DOTFILES_TASK_REQ_FILE) {
  $raw = [System.IO.File]::ReadAllText($env:DOTFILES_TASK_REQ_FILE, [System.Text.UTF8Encoding]::new($false))
} else {
  $raw = $env:DOTFILES_TASK_REQ_JSON
}
if ([string]::IsNullOrWhiteSpace($raw)) {
  throw 'DOTFILES_TASK_REQ_JSON/DOTFILES_TASK_REQ_FILE is empty'
}
$req = $raw | ConvertFrom-Json

$actionParams = @{ Execute = [string]$req.execute }
if ($req.arguments -and [string]$req.arguments -ne '') {
  $actionParams['Argument'] = [string]$req.arguments
}
if ($req.working_dir -and [string]$req.working_dir -ne '') {
  $actionParams['WorkingDirectory'] = [string]$req.working_dir
}
$action = New-ScheduledTaskAction @actionParams

$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
if ($req.trigger_type -eq 'logon') {
  $trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
} elseif ($req.trigger_type -eq 'daily') {
  $trigger = New-ScheduledTaskTrigger -Daily -At ([string]$req.daily_time)
} elseif ($req.trigger_type -eq 'interval') {
  $span = New-TimeSpan -Minutes ([int]$req.interval_minutes)
  $trigger = New-ScheduledTaskTrigger -Once -At (Get-Date).Date -RepetitionInterval $span
} elseif ($req.trigger_type -eq 'logon_and_interval') {
  $span = New-TimeSpan -Minutes ([int]$req.interval_minutes)
  $trigger = @(
    (New-ScheduledTaskTrigger -AtLogOn -User $user)
    (New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval $span)
  )
} else {
  throw "Unsupported trigger_type: $($req.trigger_type)"
}

$settingsParams = @{
  MultipleInstances  = [string]$req.multiple_instances
  ExecutionTimeLimit = [System.Xml.XmlConvert]::ToTimeSpan([string]$req.execution_time_limit)
  Priority           = [int]$req.priority
}
if (-not [bool]$req.disallow_start_on_batteries) {
  $settingsParams['AllowStartIfOnBatteries'] = $true
}
if (-not [bool]$req.stop_if_going_on_batteries) {
  $settingsParams['DontStopIfGoingOnBatteries'] = $true
}
if ([bool]$req.hidden) {
  $settingsParams['Hidden'] = $true
}
$settings = New-ScheduledTaskSettingsSet @settingsParams
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited

Register-ScheduledTask -TaskPath ([string]$req.task_path) -TaskName ([string]$req.task_name) -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Description ([string]$req.description) -Force | Out-Null

if (-not [bool]$req.enabled) {
  Disable-ScheduledTask -TaskPath ([string]$req.task_path) -TaskName ([string]$req.task_name) | Out-Null
}
`

const psDeleteScheduledTaskScript = `
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
if ($env:DOTFILES_TASK_REQ_FILE) {
  $raw = [System.IO.File]::ReadAllText($env:DOTFILES_TASK_REQ_FILE, [System.Text.UTF8Encoding]::new($false))
} else {
  $raw = $env:DOTFILES_TASK_REQ_JSON
}
if ([string]::IsNullOrWhiteSpace($raw)) {
  throw 'DOTFILES_TASK_REQ_JSON/DOTFILES_TASK_REQ_FILE is empty'
}
$req = $raw | ConvertFrom-Json
$task = Get-ScheduledTask -TaskPath $req.task_path -TaskName $req.task_name -ErrorAction SilentlyContinue
if ($null -ne $task) {
  Unregister-ScheduledTask -TaskPath $req.task_path -TaskName $req.task_name -Confirm:$false
}
`

type taskLookupPayload struct {
	TaskPath string `json:"task_path"`
	TaskName string `json:"task_name"`
}

func (c *windowsTaskSchedulerClient) Get(ctx context.Context, taskPath, taskName string) (ScheduledTaskSpec, bool, error) {
	payload, err := json.Marshal(taskLookupPayload{
		TaskPath: NormalizeTaskPath(taskPath),
		TaskName: strings.TrimSpace(taskName),
	})
	if err != nil {
		return ScheduledTaskSpec{}, false, err
	}
	stdout, stderr, err := c.run(ctx, psGetScheduledTaskScript, payload)
	if err != nil {
		return ScheduledTaskSpec{}, false, fmt.Errorf("get scheduled task %s%s failed: %w\n%s", NormalizeTaskPath(taskPath), taskName, err, strings.TrimSpace(stderr))
	}
	return ParseTaskGetResponse(stdout)
}

func (c *windowsTaskSchedulerClient) Upsert(ctx context.Context, spec ScheduledTaskSpec) error {
	norm, err := NormalizeScheduledTaskSpec(spec)
	if err != nil {
		return err
	}
	payload, err := json.Marshal(norm)
	if err != nil {
		return err
	}
	_, stderr, err := c.run(ctx, psUpsertScheduledTaskScript, payload)
	if err != nil {
		return fmt.Errorf("upsert scheduled task %s%s failed: %w\n%s", norm.TaskPath, norm.TaskName, err, strings.TrimSpace(stderr))
	}
	return nil
}

func (c *windowsTaskSchedulerClient) Delete(ctx context.Context, taskPath, taskName string) error {
	payload, err := json.Marshal(taskLookupPayload{
		TaskPath: NormalizeTaskPath(taskPath),
		TaskName: strings.TrimSpace(taskName),
	})
	if err != nil {
		return err
	}
	_, stderr, err := c.run(ctx, psDeleteScheduledTaskScript, payload)
	if err != nil {
		return fmt.Errorf("delete scheduled task %s%s failed: %w\n%s", NormalizeTaskPath(taskPath), taskName, err, strings.TrimSpace(stderr))
	}
	return nil
}
