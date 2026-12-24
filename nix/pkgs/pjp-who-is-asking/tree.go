package main

import (
	"cmp"
	"fmt"
	"regexp"
	"slices"
	"strings"
	"unicode"
)

// agentNames は、1Password の agent (named pipe) か署名に届きうる .exe の名前。pjp-exe-exec-trace の AGENT と同じ (テストが比べる)
const agentNames = `ssh|ssh-add|scp|sftp|op-ssh-sign|op-ssh-sign-wsl`

var agentExe = regexp.MustCompile(`(?i)^(` + agentNames + `)\.exe$`)

// Windows 側は代理より 0.1〜0.6 秒遅れて起動するが、WSL と Windows の時計は 0.5 秒ほどずれていることがある (Windows 側が先に見えることも
// ある)。引数の一致を優先し、起動時刻の差 (Windows - Linux) はこの幅まで許す。
const (
	pairWindowLowMs  = -3000
	pairWindowHighMs = 5000
)

// winProc は Windows のプロセス。
type winProc struct {
	pid, ppid int
	name, cmd string
	start     int64 // 起動時刻 (epoch ms)
}

// stub は、interop で起動した .exe の Linux 側の代理プロセス。
type stub struct {
	pid   int
	name  string // exe 名 (小文字)
	args  string
	start int64 // 起動時刻 (epoch ms)。読めなければ 0
}

// sortStubs・sortProcs は起動の古い順に並べる (同じ時刻なら PID の順)。
func sortStubs(stubs []stub) {
	slices.SortFunc(stubs, func(a, b stub) int { return cmp.Or(cmp.Compare(a.start, b.start), cmp.Compare(a.pid, b.pid)) })
}

func sortProcs(procs []winProc) {
	slices.SortFunc(procs, func(a, b winProc) int { return cmp.Or(cmp.Compare(a.start, b.start), cmp.Compare(a.pid, b.pid)) })
}

// node は木の 1 つの節。
type node struct {
	windows bool
	pid     int
	label   string
	note    []string
}

// winLabel は Windows のプロセスの表示名。先頭の実行ファイルのパスを exe 名に縮める。
func winLabel(p winProc) string {
	cmd := []rune(strings.TrimFunc(p.cmd, isSpace))
	name := []rune(p.name)
	i := indexFold(cmd, name)
	if i < 0 {
		if len(cmd) == 0 {
			return p.name
		}
		return string(cmd)
	}
	rest := strings.TrimPrefix(string(cmd[i+len(name):]), `"`)
	return strings.TrimRightFunc(p.name+rest, isSpace)
}

// indexFold は、大文字小文字を区別せずに part が最初に出る位置 (無ければ -1)。
func indexFold(s, part []rune) int {
	for i := 0; i+len(part) <= len(s); i++ {
		if slices.EqualFunc(s[i:i+len(part)], part, func(a, b rune) bool { return unicode.ToLower(a) == unicode.ToLower(b) }) {
			return i
		}
	}
	return -1
}

// normArgs は引数の比べ方をそろえる。WSL は空白を含む引数を "…" で囲んで Windows へ渡す。
func normArgs(s string) string {
	return strings.Join(strings.FieldsFunc(s, func(r rune) bool { return r == '"' || isSpace(r) }), " ")
}

// procTable は Windows のプロセスの表。
type procTable map[int]winProc

// isHost は、WSL のセッションを持ち、interop で起動した .exe の親になるプロセスか。
func (t procTable) isHost(p winProc) bool {
	if strings.EqualFold(p.name, "wslhost.exe") {
		return true // タブの wsl.exe が先に終わると、残ったセッションはこちらが持つとみられる (未確認)
	}
	// wsl.exe は起動すると同じ引数で自分をもう 1 つ起動し、内側がセッションを持つ
	q, ok := t[p.ppid]
	return ok && strings.EqualFold(p.name, "wsl.exe") && strings.EqualFold(q.name, "wsl.exe") && q.cmd == p.cmd
}

// pairUp は、interop の子 (Windows) と代理プロセス (Linux) を 1 対 1 で対にする。Windows の PID から Linux の PID を引く。
func pairUp(procs procTable, stubs []stub) map[int]int {
	type candidate struct {
		rank int // 引数が合えば 0
		gap  int64
		win  int
		stub int
	}
	var cands []candidate
	for _, w := range procs {
		if q, ok := procs[w.ppid]; !ok || !procs.isHost(q) {
			continue
		}
		args := normArgs(strings.TrimPrefix(winLabel(w), w.name))
		for _, s := range stubs {
			if s.name != strings.ToLower(w.name) {
				continue
			}
			dt := w.start - s.start
			c := candidate{rank: 1, gap: max(dt, -dt), win: w.pid, stub: s.pid}
			if normArgs(s.args) == args {
				c.rank = 0
			} else if dt < pairWindowLowMs || dt > pairWindowHighMs {
				continue
			}
			cands = append(cands, c)
		}
	}
	slices.SortFunc(cands, func(a, b candidate) int {
		return cmp.Or(cmp.Compare(a.rank, b.rank), cmp.Compare(a.gap, b.gap), cmp.Compare(a.win, b.win), cmp.Compare(a.stub, b.stub))
	})
	pair := map[int]int{}
	used := map[int]bool{}
	for _, c := range cands {
		if _, done := pair[c.win]; !done && !used[c.stub] {
			pair[c.win] = c.stub
			used[c.stub] = true
		}
	}
	return pair
}

// treeNodes は、Windows の対象から親へたどった節を、根から順に返す。linuxNodes は、代理の PID から、その代理の Linux 側の祖先を根から順に
// 返す関数。
func treeNodes(w winProc, procs procTable, pair map[int]int, linuxNodes func(stub int) []node) []node {
	var out []node // 対象から根へ
	seen := map[int]bool{}
	for p := w; !seen[p.pid]; {
		seen[p.pid] = true
		out = append(out, node{windows: true, pid: p.pid, label: winLabel(p)})
		if s, ok := pair[p.pid]; ok {
			// 対になった代理プロセスの Linux 側の祖先を、この Windows プロセスの上に差し込む
			up := slices.Clone(linuxNodes(s))
			slices.Reverse(up)
			out = append(out, up...)
		}
		if strings.EqualFold(p.name, "explorer.exe") {
			break
		}
		q, ok := procs[p.ppid]
		if !ok || q.start > p.start {
			// 親が先に終了している (PID が再利用されていることもある)
			if p.ppid != 0 {
				out = append(out, node{windows: true, pid: p.ppid, label: "(親は終了済み)"})
			}
			break
		}
		p = q
	}
	slices.Reverse(out)
	return out
}

// render は木を行にする。OS が切り替わる行には <== WSL interop を付ける。
//
// ラベル (コマンドライン) は切らない。長い行は端末の折り返しに任せる (Claude の Bash ツールの zsh -c は、実際のコマンドが長い前置きの後ろに
// あるため)。
func render(nodes []node) []string {
	var out []string
	for depth, n := range nodes {
		tag := "[Linux  ]"
		if n.windows {
			tag = "[Windows]"
		}
		branch, cross := "", ""
		if depth > 0 {
			branch = strings.Repeat("  ", depth-1) + "└─ "
			if nodes[depth-1].windows != n.windows {
				cross = "  <== WSL interop"
			}
		}
		out = append(out, fmt.Sprintf("%s %s%s%s", tag, branch, safe(fmt.Sprintf("%d %s", n.pid, n.label)), cross))
		for _, line := range n.note {
			out = append(out, fmt.Sprintf("%s %s   %s", tag, strings.Repeat("  ", depth), safe(line)))
		}
	}
	return out
}
