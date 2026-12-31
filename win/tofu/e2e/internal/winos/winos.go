package winos

import (
	"encoding/json"
	"fmt"
	"strings"
)

const (
	RegTypeSZ       = "REG_SZ"
	RegTypeExpandSZ = "REG_EXPAND_SZ"
	RegTypeDWord    = "REG_DWORD"
	RegTypeQWord    = "REG_QWORD"
)

// RegKeySpec identifies a single value under HKEY_CURRENT_USER.
type RegKeySpec struct {
	KeyPath   string
	ValueName string
}

// RegValue represents an HKCU registry value and whether it exists.
type RegValue struct {
	Exists bool
	Type   string
	Value  string
}

// RegSnapshotEntry captures the pre-test state of a single HKCU value for restoration.
type RegSnapshotEntry struct {
	Spec  RegKeySpec
	State RegValue
}

// MsiProduct represents an installed MSI discovered in Windows Uninstall / UserData keys.
type MsiProduct struct {
	ProductCode string
	DisplayName string
	Version     string
}

// ScheduledTaskInfo holds the fields inspected for Task Scheduler assertions.
type ScheduledTaskInfo struct {
	Found       bool   `json:"found"`
	TaskName    string `json:"task_name"`
	TaskPath    string `json:"task_path"`
	Execute     string `json:"execute"`
	Arguments   string `json:"arguments"`
	WorkingDir  string `json:"working_dir"`
	Description string `json:"description"`
	Enabled     bool   `json:"enabled"`
	Hidden      bool   `json:"hidden"`
	Priority    int    `json:"priority"`
	TriggerCnt  int    `json:"trigger_count"`
}

// ParseScheduledTaskJSON parses the JSON emitted by GetScheduledTask PowerShell inspection.
func ParseScheduledTaskJSON(raw string) (ScheduledTaskInfo, bool, error) {
	trimmed := strings.TrimSpace(strings.TrimPrefix(raw, "\uFEFF"))
	if trimmed == "" {
		return ScheduledTaskInfo{}, false, fmt.Errorf("empty scheduled task inspection output")
	}
	// If PowerShell emitted progress or warning lines before the JSON line, scan from the end.
	var info ScheduledTaskInfo
	if err := json.Unmarshal([]byte(trimmed), &info); err != nil {
		lines := strings.Split(strings.ReplaceAll(trimmed, "\r\n", "\n"), "\n")
		parsed := false
		for i := len(lines) - 1; i >= 0; i-- {
			line := strings.TrimSpace(lines[i])
			if strings.HasPrefix(line, "{") && strings.HasSuffix(line, "}") {
				if err2 := json.Unmarshal([]byte(line), &info); err2 == nil {
					parsed = true
					break
				}
			}
		}
		if !parsed {
			return ScheduledTaskInfo{}, false, fmt.Errorf("parse scheduled task JSON: %w (raw: %s)", err, trimmed)
		}
	}
	return info, info.Found, nil
}

// NormalizePathEntry normalizes a Windows PATH entry for case-insensitive comparison.
func NormalizePathEntry(entry string) string {
	s := strings.TrimSpace(entry)
	s = strings.Trim(s, `"`)
	s = strings.ReplaceAll(s, "/", `\`)
	s = strings.TrimRight(s, `\`)
	return strings.ToLower(s)
}

// SplitPathEntries splits a semicolon-delimited Windows PATH into non-empty trimmed entries.
func SplitPathEntries(raw string) []string {
	var out []string
	for _, part := range strings.Split(raw, ";") {
		if t := strings.TrimSpace(part); t != "" {
			out = append(out, t)
		}
	}
	return out
}

// PathIndex returns the 0-based index of entry in raw Windows PATH, or -1 if absent.
func PathIndex(raw, entry string) int {
	want := NormalizePathEntry(entry)
	if want == "" {
		return -1
	}
	for i, part := range SplitPathEntries(raw) {
		if NormalizePathEntry(part) == want {
			return i
		}
	}
	return -1
}

// PathContains reports whether raw Windows PATH contains entry.
func PathContains(raw, entry string) bool {
	return PathIndex(raw, entry) >= 0
}

// PathWithEntry adds entry to raw Windows PATH at "prepend" or "append" if not already present.
func PathWithEntry(raw, entry, position string) string {
	if PathContains(raw, entry) {
		return raw
	}
	trimmed := strings.Trim(raw, ";")
	if trimmed == "" {
		return entry
	}
	if strings.EqualFold(position, "prepend") {
		return entry + ";" + trimmed
	}
	return trimmed + ";" + entry
}

// FindMsiByPrefix searches products for a DisplayName prefix (case-insensitive).
func FindMsiByPrefix(products []MsiProduct, prefix string) (MsiProduct, bool) {
	want := strings.ToLower(strings.TrimSpace(prefix))
	if want == "" {
		return MsiProduct{}, false
	}
	for _, p := range products {
		if strings.HasPrefix(strings.ToLower(strings.TrimSpace(p.DisplayName)), want) {
			return p, true
		}
	}
	return MsiProduct{}, false
}

// FindMsiByProductCode searches products for a ProductCode GUID (case-insensitive).
func FindMsiByProductCode(products []MsiProduct, code string) (MsiProduct, bool) {
	want := strings.ToUpper(strings.TrimSpace(code))
	if want == "" {
		return MsiProduct{}, false
	}
	for _, p := range products {
		if strings.ToUpper(strings.TrimSpace(p.ProductCode)) == want {
			return p, true
		}
	}
	return MsiProduct{}, false
}
