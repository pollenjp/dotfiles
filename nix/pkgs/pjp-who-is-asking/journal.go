package main

import (
	"bytes"
	"cmp"
	"encoding/json"
	"fmt"
	"regexp"
	"slices"
	"strings"
	"time"
)

// 要求元はダイアログに気付く前に終わっていることが多い (Claude Code の GitHub SSH の確かめは 3 秒で kill される) ので、exe-exec-trace が
// journald に残した直近の記録からも木を出す (dotfiles-private の ADR 020)。

const (
	// traceUnit は記録を残す unit の名前。nix/home/modules/exe-exec-trace.nix が生成する unit と同じ (テストが比べる)
	traceUnit = "dotfiles-exe-exec-trace"

	aliveSkewMs   = 3000 // 代理プロセスの起動時刻と記録の時刻の差がこの幅なら、記録の要求元がまだ動いている
	sessionLabel  = "/init  (WSL のセッション)"
	parentIsInit  = "親は /init: 親が先に終了したか、wsl.exe -e を踏み台にした要求 (踏み台の wsl.exe の記録が近くに並ぶ)"
	notInstalled  = "(exe-exec-trace が入っていないので記録は読まない。入れるには dotfiles.wsl.exeExecTrace.enable を true にして setup --update)"
	noJournalctl  = "(journalctl が無いので記録は読まない)"
	noPermission  = "(他のユーザーの記録が見えない。adm か systemd-journal のグループに入ると読める)"
	newestIsLast  = "ダイアログの要求は、たいてい一番新しいもの (一番下)"
	trampolineTag = "  (踏み台かもしれない .exe)"
)

var (
	// sessionComm は WSL のセッションの /init の comm
	sessionComm = regexp.MustCompile(`^Relay\([0-9]+\)$`)
	// trampolineArg は、踏み台かもしれない .exe の引数に、agent に届く exe がコマンドとして出てくるか (cmd.exe /c ssh.exe … や
	// wsl.exe -e …/ssh.exe …)。cmd.exe を踏み台にすると Linux 側に ssh.exe が現れず、記録は cmd.exe だけになる
	trampolineArg = regexp.MustCompile(`(?i)(?:^|[\\/\s"'])(?:` + agentNames + `)(?:\.exe)?(?:$|[\s"'])`)
	// permissionHints は、journalctl が「system の記録を読めていない」と知らせる文 (stderr)
	permissionHints = []string{"not seeing messages from other users", "insufficient permissions"}
)

// ancestor は、カーネルが exec の時点で集めた祖先 (親が後で終わっても変わらない)。
type ancestor struct {
	pid  int
	comm string
}

// record は exe-exec-trace の記録 1 件。
type record struct {
	at       int64 // 時刻 (epoch ms)
	exe      string
	agent    bool
	pid      int
	distro   string
	kernel   []ancestor
	cmdlines map[int]string // /proc で取れた祖先のコマンドライン
	argv     []string
	cwd      string
	env      []string // "名前=値"
}

// thisDistro は、記録したプロセスがこのディストロのものか。ほかのディストロの PID は、ここの /proc と名前空間が違う。
func (r record) thisDistro() bool { return r.distro == "this" }

// trampoline は、agent に届かない .exe の記録のうち、引数で agent に届く exe を呼んでいるものか。
func (r record) trampoline() bool {
	return !r.agent && len(r.argv) > 1 && slices.ContainsFunc(r.argv[1:], trampolineArg.MatchString)
}

// parseRecord は journal の 1 行を読む。記録でない行 (起動のメッセージなど)・形の欠けた記録・時刻の読めない記録は false。
func parseRecord(line string) (record, bool) {
	var raw struct {
		Time   string  `json:"time"`
		Exe    *string `json:"exe"`
		Agent  bool    `json:"agent"`
		PID    *int    `json:"pid"`
		Distro string  `json:"distro"`
		Kernel []struct {
			PID  int    `json:"pid"`
			Comm string `json:"comm"`
		} `json:"kernel_ancestry"`
		Ancestry []struct {
			PID     int     `json:"pid"`
			Cmdline *string `json:"cmdline"`
		} `json:"ancestry"`
		Argv []string        `json:"argv"`
		Cwd  string          `json:"cwd"`
		Env  json.RawMessage `json:"env"`
	}
	if err := json.Unmarshal([]byte(line), &raw); err != nil || raw.Exe == nil || raw.PID == nil || raw.Kernel == nil {
		return record{}, false
	}
	at, err := time.Parse(time.RFC3339Nano, raw.Time)
	if err != nil {
		return record{}, false
	}
	r := record{
		at:       at.UnixMilli(),
		exe:      *raw.Exe,
		agent:    raw.Agent,
		pid:      *raw.PID,
		distro:   raw.Distro,
		cmdlines: map[int]string{},
		argv:     raw.Argv,
		cwd:      raw.Cwd,
		env:      envPairs(raw.Env),
	}
	for _, a := range raw.Kernel {
		r.kernel = append(r.kernel, ancestor{pid: a.PID, comm: cmp.Or(a.Comm, "?")})
	}
	for _, a := range raw.Ancestry {
		if a.Cmdline != nil {
			r.cmdlines[a.PID] = *a.Cmdline
		}
	}
	return r, true
}

// envPairs は {"名前": "値", …} を、書かれた順の "名前=値" にする (map に読むと順が消える)。
func envPairs(raw json.RawMessage) []string {
	dec := json.NewDecoder(bytes.NewReader(raw))
	if t, err := dec.Token(); err != nil || t != json.Delim('{') {
		return nil
	}
	var out []string
	for dec.More() {
		name, err := dec.Token()
		if err != nil {
			return out
		}
		var value string
		if err := dec.Decode(&value); err != nil {
			return out
		}
		out = append(out, fmt.Sprintf("%s=%s", name, value))
	}
	return out
}

// parseRecords は、journalctl -o cat の行から、agent に届く .exe とそれを呼ぶ踏み台の記録のうち、since (epoch ms) 以降のものを古い順に返す。
func parseRecords(lines []string, since int64) []record {
	var out []record
	for _, line := range lines {
		if r, ok := parseRecord(line); ok && (r.agent || r.trampoline()) && r.at >= since {
			out = append(out, r)
		}
	}
	slices.SortStableFunc(out, func(a, b record) int { return cmp.Compare(a.at, b.at) })
	return out
}

// nodes は、記録の Linux 側の節を根から順に並べる。末端が記録の .exe。
//
// 木は、カーネルが集めた祖先でたどる。ラベルは /proc で取れたコマンドラインを PID で引き、無ければ comm にする。セッションの /init
// (コマンドラインが /init、無ければ comm が Relay(<pid>)) で止める。
func (r record) nodes() []node {
	var out []node // 親から根へ
	atSession := false
	for _, a := range r.kernel {
		cmd, known := r.cmdlines[a.pid]
		if cmd == "/init" || (!known && sessionComm.MatchString(a.comm)) {
			out = append(out, node{pid: a.pid, label: sessionLabel})
			atSession = true
			break
		}
		out = append(out, node{pid: a.pid, label: cmp.Or(cmd, a.comm)})
	}
	leaf := node{pid: r.pid, label: baseName(r.exe)}
	if len(r.argv) > 0 {
		leaf.label = joinArgv(append([]string{baseName(r.exe)}, r.argv[1:]...))
	}
	if r.cwd != "" {
		leaf.note = append(leaf.note, "cwd "+r.cwd)
	}
	if len(r.env) > 0 {
		leaf.note = append(leaf.note, "env "+strings.Join(r.env, " "))
	}
	if atSession && len(out) == 1 {
		leaf.note = append(leaf.note, parentIsInit)
	}
	slices.Reverse(out)
	return append(out, leaf)
}

// isStub は、記録の PID に今いるプロセス (argv と、epoch ms の起動時刻 start。読めなければ 0) が、記録の代理プロセスそのものか。PID は
// 使い回されるので、exe の名前と起動時刻で見分ける。
func (r record) isStub(argv []string, start int64) bool {
	if !r.thisDistro() || !isStubArgv(argv) || start == 0 {
		return false
	}
	gap := start - r.at
	return strings.EqualFold(baseName(argv[1]), baseName(r.exe)) && max(gap, -gap) <= aliveSkewMs
}

// formatWindow は、遡る長さの見出し用の書き方。60 で割り切れれば分、でなければ秒。
func formatWindow(sec int) string {
	if sec%60 == 0 {
		return fmt.Sprintf("%d 分", sec/60)
	}
	return fmt.Sprintf("%d 秒", sec)
}

// parseUnitState は、systemctl show --property=LoadState,ActiveState の出力から 2 つの値を取る (無ければ空)。
func parseUnitState(text string) (load, active string) {
	for line := range strings.Lines(text) {
		switch key, value, _ := strings.Cut(strings.TrimRight(line, "\r\n"), "="); key {
		case "LoadState":
			load = value
		case "ActiveState":
			active = value
		}
	}
	return load, active
}

// journalctlMessage は、journalctl の結果から、記録を読めなかったときに出す 1 行。読めたら空。
func journalctlMessage(code int, stderr string) string {
	if slices.ContainsFunc(permissionHints, func(h string) bool { return strings.Contains(stderr, h) }) {
		return noPermission
	}
	if code == 0 {
		return ""
	}
	first := fmt.Sprintf("終了コード %d", code)
	for line := range strings.Lines(stderr) {
		if s := strings.TrimFunc(line, isSpace); s != "" {
			first = s
			break
		}
	}
	return fmt.Sprintf("(記録を読めなかった: %s)", first)
}

// journalBody は記録の節の中身 (節の見出しは除く)。記録ごとに見出しと木を出す。alive は要求元がまだ動いているか。
func (a *app) journalBody(recs []record, alive func(record) bool, recent int) []string {
	if len(recs) == 0 {
		return []string{fmt.Sprintf("(none: 直近 %sに記録された要求は無い)", formatWindow(recent)), ""}
	}
	var out []string
	for _, r := range recs {
		where, state := "Linux", "終了済み"
		if !r.thisDistro() {
			where, state = r.distro, "他のディストロ: 祖先は comm だけ"
		} else if alive(r) {
			state = "動いている (下の木にも出る)"
		}
		mark := ""
		if r.trampoline() {
			mark = trampolineTag
		}
		head := fmt.Sprintf("== %s  %s pid %d  起動 %s (%s)  %s%s", baseName(r.exe), where, r.pid, clock(r.at), a.ago(r.at), state, mark)
		out = append(out, safe(head))
		out = append(out, render(r.nodes())...)
		out = append(out, "")
	}
	if len(recs) > 1 {
		out = append(out, newestIsLast)
	}
	return out
}
