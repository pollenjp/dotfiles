//go:build windows

package winos

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"regexp"
	"strconv"
	"strings"

	"golang.org/x/sys/windows"
	"golang.org/x/sys/windows/registry"
)

var guidPattern = regexp.MustCompile(`\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}`)

// CurrentUserSID returns the current Windows user SID string (e.g. S-1-5-21-...).
func CurrentUserSID() (string, error) {
	tu, err := windows.GetCurrentProcessToken().GetTokenUser()
	if err != nil {
		return "", fmt.Errorf("resolve current Windows user SID: %w", err)
	}
	if tu == nil || tu.User.Sid == nil {
		return "", errors.New("resolve current Windows user SID: empty token user")
	}
	return tu.User.Sid.String(), nil
}

// GetHKCUValue reads a registry value under HKEY_CURRENT_USER without expanding %VAR%.
func GetHKCUValue(keyPath, valueName string) (RegValue, error) {
	k, err := registry.OpenKey(registry.CURRENT_USER, keyPath, registry.QUERY_VALUE)
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return RegValue{Exists: false}, nil
		}
		return RegValue{}, fmt.Errorf("open HKCU\\%s: %w", keyPath, err)
	}
	defer func() { _ = k.Close() }()

	_, valType, err := k.GetValue(valueName, nil)
	if err != nil && !errors.Is(err, registry.ErrShortBuffer) {
		if errors.Is(err, registry.ErrNotExist) {
			return RegValue{Exists: false}, nil
		}
		return RegValue{}, fmt.Errorf("stat HKCU\\%s\\%s: %w", keyPath, valueName, err)
	}

	switch valType {
	case registry.SZ:
		v, _, err := k.GetStringValue(valueName)
		if err != nil {
			return RegValue{}, fmt.Errorf("read REG_SZ HKCU\\%s\\%s: %w", keyPath, valueName, err)
		}
		return RegValue{Exists: true, Type: RegTypeSZ, Value: v}, nil
	case registry.EXPAND_SZ:
		v, _, err := k.GetStringValue(valueName)
		if err != nil {
			return RegValue{}, fmt.Errorf("read REG_EXPAND_SZ HKCU\\%s\\%s: %w", keyPath, valueName, err)
		}
		return RegValue{Exists: true, Type: RegTypeExpandSZ, Value: v}, nil
	case registry.DWORD:
		v, _, err := k.GetIntegerValue(valueName)
		if err != nil {
			return RegValue{}, fmt.Errorf("read REG_DWORD HKCU\\%s\\%s: %w", keyPath, valueName, err)
		}
		return RegValue{Exists: true, Type: RegTypeDWord, Value: strconv.FormatUint(v, 10)}, nil
	case registry.QWORD:
		v, _, err := k.GetIntegerValue(valueName)
		if err != nil {
			return RegValue{}, fmt.Errorf("read REG_QWORD HKCU\\%s\\%s: %w", keyPath, valueName, err)
		}
		return RegValue{Exists: true, Type: RegTypeQWord, Value: strconv.FormatUint(v, 10)}, nil
	default:
		return RegValue{}, fmt.Errorf("unsupported registry value type (%d) at HKCU\\%s\\%s", valType, keyPath, valueName)
	}
}

// SetHKCUValue writes a registry value under HKEY_CURRENT_USER.
func SetHKCUValue(keyPath, valueName string, val RegValue) error {
	k, _, err := registry.CreateKey(registry.CURRENT_USER, keyPath, registry.SET_VALUE)
	if err != nil {
		return fmt.Errorf("create/open HKCU\\%s: %w", keyPath, err)
	}
	defer func() { _ = k.Close() }()

	switch val.Type {
	case RegTypeSZ:
		return k.SetStringValue(valueName, val.Value)
	case RegTypeExpandSZ:
		return k.SetExpandStringValue(valueName, val.Value)
	case RegTypeDWord:
		n, err := strconv.ParseUint(val.Value, 10, 32)
		if err != nil {
			return fmt.Errorf("parse REG_DWORD %q: %w", val.Value, err)
		}
		return k.SetDWordValue(valueName, uint32(n))
	case RegTypeQWord:
		n, err := strconv.ParseUint(val.Value, 10, 64)
		if err != nil {
			return fmt.Errorf("parse REG_QWORD %q: %w", val.Value, err)
		}
		return k.SetQWordValue(valueName, n)
	default:
		return fmt.Errorf("unsupported registry value type %q", val.Type)
	}
}

// DeleteHKCUValue deletes a registry value under HKEY_CURRENT_USER if present.
func DeleteHKCUValue(keyPath, valueName string) error {
	k, err := registry.OpenKey(registry.CURRENT_USER, keyPath, registry.SET_VALUE)
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return nil
		}
		return fmt.Errorf("open HKCU\\%s: %w", keyPath, err)
	}
	defer func() { _ = k.Close() }()

	if err := k.DeleteValue(valueName); err != nil && !errors.Is(err, registry.ErrNotExist) {
		return fmt.Errorf("delete HKCU\\%s\\%s: %w", keyPath, valueName, err)
	}
	return nil
}

// SnapshotHKCU records the current state of each HKCU value in specs.
func SnapshotHKCU(specs []RegKeySpec) ([]RegSnapshotEntry, error) {
	out := make([]RegSnapshotEntry, 0, len(specs))
	for _, spec := range specs {
		st, err := GetHKCUValue(spec.KeyPath, spec.ValueName)
		if err != nil {
			return nil, err
		}
		out = append(out, RegSnapshotEntry{Spec: spec, State: st})
	}
	return out, nil
}

// RestoreHKCU restores all values captured in snap.
func RestoreHKCU(snap []RegSnapshotEntry) error {
	var errs []string
	for _, e := range snap {
		var err error
		if e.State.Exists {
			err = SetHKCUValue(e.Spec.KeyPath, e.Spec.ValueName, e.State)
		} else {
			err = DeleteHKCUValue(e.Spec.KeyPath, e.Spec.ValueName)
		}
		if err != nil {
			errs = append(errs, err.Error())
		}
	}
	if len(errs) > 0 {
		return errors.New(strings.Join(errs, "; "))
	}
	return nil
}

type msiUninstallRoot struct {
	hive     registry.Key
	hiveName string
	path     string
}

func isSkippableRegistryErr(err error) bool {
	return errors.Is(err, registry.ErrNotExist) ||
		errors.Is(err, os.ErrPermission) ||
		errors.Is(err, windows.ERROR_ACCESS_DENIED)
}

// ListInstalledMSIs enumerates installed MSI products across HKCU/HKLM Uninstall
// and HKLM\...\Installer\UserData\<SID>\Products.
func ListInstalledMSIs() ([]MsiProduct, error) {
	roots := []msiUninstallRoot{
		{hive: registry.CURRENT_USER, hiveName: "HKCU", path: `Software\Microsoft\Windows\CurrentVersion\Uninstall`},
		{hive: registry.CURRENT_USER, hiveName: "HKCU", path: `Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall`},
		{hive: registry.LOCAL_MACHINE, hiveName: "HKLM", path: `Software\Microsoft\Windows\CurrentVersion\Uninstall`},
		{hive: registry.LOCAL_MACHINE, hiveName: "HKLM", path: `Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall`},
	}

	seen := make(map[string]struct{})
	var products []MsiProduct
	for _, r := range roots {
		if err := scanMsiRoot(r, "", seen, &products); err != nil {
			return nil, err
		}
	}
	if sid, err := CurrentUserSID(); err == nil && sid != "" {
		userData := msiUninstallRoot{
			hive:     registry.LOCAL_MACHINE,
			hiveName: "HKLM",
			path:     `Software\Microsoft\Windows\CurrentVersion\Installer\UserData\` + sid + `\Products`,
		}
		if err := scanMsiRoot(userData, "InstallProperties", seen, &products); err != nil {
			return nil, err
		}
	}
	return products, nil
}

func scanMsiRoot(root msiUninstallRoot, childSuffix string, seen map[string]struct{}, products *[]MsiProduct) error {
	parent, err := registry.OpenKey(root.hive, root.path, registry.ENUMERATE_SUB_KEYS)
	if err != nil {
		if isSkippableRegistryErr(err) {
			return nil
		}
		return fmt.Errorf("open %s\\%s: %w", root.hiveName, root.path, err)
	}
	names, readErr := parent.ReadSubKeyNames(-1)
	_ = parent.Close()
	if readErr != nil {
		if isSkippableRegistryErr(readErr) {
			return nil
		}
		return fmt.Errorf("enumerate %s\\%s: %w", root.hiveName, root.path, readErr)
	}

	for _, subName := range names {
		subPath := root.path + `\` + subName
		if childSuffix != "" {
			subPath += `\` + childSuffix
		}
		sub, err := registry.OpenKey(root.hive, subPath, registry.QUERY_VALUE)
		if err != nil {
			continue
		}
		displayName, _, _ := sub.GetStringValue("DisplayName")
		displayVersion, _, _ := sub.GetStringValue("DisplayVersion")
		uninstallString, _, _ := sub.GetStringValue("UninstallString")
		_ = sub.Close()

		code := ""
		if m := guidPattern.FindString(subName); m != "" {
			code = strings.ToUpper(m)
		} else if m := guidPattern.FindString(uninstallString); m != "" {
			code = strings.ToUpper(m)
		}
		if code == "" && strings.TrimSpace(displayName) == "" {
			continue
		}
		dedup := strings.ToLower(code + "|" + displayName)
		if _, ok := seen[dedup]; ok {
			continue
		}
		seen[dedup] = struct{}{}
		*products = append(*products, MsiProduct{
			ProductCode: code,
			DisplayName: displayName,
			Version:     displayVersion,
		})
	}
	return nil
}

// UninstallMSI runs msiexec.exe /x <productCode> /qn /norestart for cleanup.
func UninstallMSI(ctx context.Context, productCode string) error {
	cmd := exec.CommandContext(ctx, "msiexec.exe", "/x", productCode, "/qn", "/norestart")
	var buf bytes.Buffer
	cmd.Stdout = &buf
	cmd.Stderr = &buf
	err := cmd.Run()
	if err == nil {
		return nil
	}
	var exitErr *exec.ExitError
	if errors.As(err, &exitErr) {
		code := exitErr.ExitCode()
		if code == 0 || code == 3010 || code == 1605 {
			return nil
		}
	}
	return fmt.Errorf("msiexec /x %s failed: %w\n%s", productCode, err, strings.TrimSpace(buf.String()))
}

const psInspectTaskScript = `
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$task = Get-ScheduledTask -TaskPath $env:DOTFILES_E2E_TASK_PATH -TaskName $env:DOTFILES_E2E_TASK_NAME -ErrorAction SilentlyContinue
if ($null -eq $task) {
  @{ found = $false } | ConvertTo-Json -Compress
  exit 0
}
$exec = ''
$args = ''
$wdir = ''
if ($task.Actions -and $task.Actions.Count -gt 0) {
  $a = @($task.Actions)[0]
  if ($a.Execute) { $exec = [string]$a.Execute }
  if ($a.Arguments) { $args = [string]$a.Arguments }
  if ($a.WorkingDirectory) { $wdir = [string]$a.WorkingDirectory }
}
$enabled = $true
$hidden = $false
$priority = 7
if ($task.Settings) {
  if ($null -ne $task.Settings.Enabled) { $enabled = [bool]$task.Settings.Enabled }
  if ($null -ne $task.Settings.Hidden) { $hidden = [bool]$task.Settings.Hidden }
  if ($null -ne $task.Settings.Priority) { $priority = [int]$task.Settings.Priority }
}
@{
  found         = $true
  task_name     = [string]$task.TaskName
  task_path     = [string]$task.TaskPath
  execute       = $exec
  arguments     = $args
  working_dir   = $wdir
  description   = [string]$task.Description
  enabled       = $enabled
  hidden        = $hidden
  priority      = $priority
  trigger_count = @($task.Triggers).Count
} | ConvertTo-Json -Compress
`

const psDeleteTaskScript = `
$ErrorActionPreference = 'Stop'
$task = Get-ScheduledTask -TaskPath $env:DOTFILES_E2E_TASK_PATH -TaskName $env:DOTFILES_E2E_TASK_NAME -ErrorAction SilentlyContinue
if ($null -ne $task) {
  try { Stop-ScheduledTask -TaskPath $env:DOTFILES_E2E_TASK_PATH -TaskName $env:DOTFILES_E2E_TASK_NAME -ErrorAction SilentlyContinue } catch {}
  Unregister-ScheduledTask -TaskPath $env:DOTFILES_E2E_TASK_PATH -TaskName $env:DOTFILES_E2E_TASK_NAME -Confirm:$false
}
`

const psStopProcsUnderDirScript = `
$ErrorActionPreference = 'SilentlyContinue'
$prefix = [string]$env:DOTFILES_E2E_STOP_DIR_PREFIX
if ([string]::IsNullOrWhiteSpace($prefix)) { exit 0 }
$procs = @(Get-CimInstance -ClassName Win32_Process | Where-Object {
  $p = [string]$_.ExecutablePath
  ($p -ne '') -and $p.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)
})
foreach ($proc in $procs) {
  Stop-Process -Id $proc.ProcessId -Force -ErrorAction SilentlyContinue
}
exit 0
`

func runPS(ctx context.Context, shellExe, script string, extraEnv map[string]string) (string, string, error) {
	if strings.TrimSpace(shellExe) == "" {
		shellExe = "powershell.exe"
	}
	cmd := exec.CommandContext(
		ctx,
		shellExe,
		"-NoProfile",
		"-NonInteractive",
		"-InputFormat", "None",
		"-ExecutionPolicy", "Bypass",
		"-Command", script,
	)
	env := os.Environ()
	for k, v := range extraEnv {
		env = append(env, k+"="+v)
	}
	cmd.Env = env
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr
	err := cmd.Run()
	return stdout.String(), stderr.String(), err
}

// GetScheduledTask inspects a Windows Scheduled Task by path and name.
func GetScheduledTask(ctx context.Context, shellExe, taskPath, taskName string) (ScheduledTaskInfo, bool, error) {
	stdout, stderr, err := runPS(ctx, shellExe, psInspectTaskScript, map[string]string{
		"DOTFILES_E2E_TASK_PATH": taskPath,
		"DOTFILES_E2E_TASK_NAME": taskName,
	})
	if err != nil {
		return ScheduledTaskInfo{}, false, fmt.Errorf("inspect task %s%s: %w\n%s", taskPath, taskName, err, strings.TrimSpace(stderr))
	}
	return ParseScheduledTaskJSON(stdout)
}

// DeleteScheduledTask stops and unregisters a Windows Scheduled Task if present.
func DeleteScheduledTask(ctx context.Context, shellExe, taskPath, taskName string) error {
	_, stderr, err := runPS(ctx, shellExe, psDeleteTaskScript, map[string]string{
		"DOTFILES_E2E_TASK_PATH": taskPath,
		"DOTFILES_E2E_TASK_NAME": taskName,
	})
	if err != nil {
		return fmt.Errorf("delete task %s%s: %w\n%s", taskPath, taskName, err, strings.TrimSpace(stderr))
	}
	return nil
}

// StopProcessesUnderDir terminates any running Windows processes whose ExecutablePath
// starts with dirPrefix so sandbox cleanup does not hit locked binaries.
func StopProcessesUnderDir(ctx context.Context, shellExe, dirPrefix string) error {
	_, stderr, err := runPS(ctx, shellExe, psStopProcsUnderDirScript, map[string]string{
		"DOTFILES_E2E_STOP_DIR_PREFIX": dirPrefix,
	})
	if err != nil {
		return fmt.Errorf("stop processes under %s: %w\n%s", dirPrefix, err, strings.TrimSpace(stderr))
	}
	return nil
}
