package main

import (
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"strings"
	"unicode/utf16"
)

// listProcs は、Windows のプロセスの表を JSON で出す PowerShell の script。
const listProcs = `
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$out = foreach ($p in Get-CimInstance Win32_Process) {
  [pscustomobject]@{
    pid = [int]$p.ProcessId; ppid = [int]$p.ParentProcessId; name = [string]$p.Name; cmd = [string]$p.CommandLine
    t = $(if ($p.CreationDate) { ([DateTimeOffset]$p.CreationDate).ToUnixTimeMilliseconds() } else { 0 })
  }
}
@{ self = $PID; procs = @($out) } | ConvertTo-Json -Depth 3 -Compress
`

// encodedCommand は、powershell.exe の -EncodedCommand に渡す形 (UTF-16LE の base64)。
func encodedCommand(script string) string {
	var raw []byte
	for _, unit := range utf16.Encode([]rune(script)) {
		raw = binary.LittleEndian.AppendUint16(raw, unit)
	}
	return base64.StdEncoding.EncodeToString(raw)
}

// parseWindows は listProcs の出力をプロセスの表にする。PowerShell 自身と、欄の欠けた行は落とす。読めなければ空。
func parseWindows(text string) procTable {
	var raw struct {
		Self  int `json:"self"`
		Procs []struct {
			PID    *int    `json:"pid"`
			Parent *int    `json:"ppid"`
			Name   *string `json:"name"`
			Cmd    string  `json:"cmd"`
			Start  *int64  `json:"t"`
		} `json:"procs"`
	}
	if err := json.Unmarshal([]byte(strings.TrimLeft(text, "\ufeff")), &raw); err != nil {
		return nil
	}
	procs := procTable{}
	for _, p := range raw.Procs {
		if p.PID == nil || p.Parent == nil || p.Name == nil || p.Start == nil || *p.PID == raw.Self {
			continue
		}
		procs[*p.PID] = winProc{pid: *p.PID, ppid: *p.Parent, name: *p.Name, cmd: p.Cmd, start: *p.Start}
	}
	return procs
}
