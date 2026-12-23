package main

import (
	"bytes"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
)

// userHz は /proc/<pid>/stat の時刻の 1 秒あたりの刻み (sysconf の SC_CLK_TCK)。カーネルの CONFIG_HZ によらず、x86_64 と aarch64 では 100
const userHz = 100

// maxChain は、親をたどる段の上限
const maxChain = 64

// envKeys は、要求元の手掛かりになる環境変数 (親が先に終了して祖先が途切れても、子へ引き継がれる)。pjp-exe-exec-trace の ENV_KEYS と同じ
// (テストが比べる)
var envKeys = []string{"WSL_INTEROP", "WT_SESSION", "HERDR_PANE_ID", "TMUX", "SSH_CONNECTION", "CLAUDE_CODE_SESSION_ID"}

// procFS は /proc を読む。root はその場所。
type procFS struct {
	root string
	boot float64 // カーネルの起動時刻 (epoch 秒)
}

// openProc は、今の時刻 now (epoch 秒) と uptime から起動時刻を決める (/proc/stat の btime は秒単位で、最大 1 秒ずれる)。
func openProc(root string, now float64) (*procFS, error) {
	raw, err := os.ReadFile(filepath.Join(root, "uptime"))
	if err != nil {
		return nil, err
	}
	up, _, _ := strings.Cut(string(raw), " ")
	seconds, err := strconv.ParseFloat(up, 64)
	if err != nil {
		return nil, fmt.Errorf("%s/uptime を読めない: %w", root, err)
	}
	return &procFS{root: root, boot: now - seconds}, nil
}

// read は /proc/<pid>/<name> の中身。読めなければ空。
func (p *procFS) read(pid int, name string) []byte {
	raw, err := os.ReadFile(filepath.Join(p.root, strconv.Itoa(pid), name))
	if err != nil {
		return nil
	}
	return raw
}

// argv は pid の argv。終わっている・カーネルのスレッドなら nil。
func (p *procFS) argv(pid int) []string {
	raw := p.read(pid, "cmdline")
	if len(raw) == 0 {
		return nil
	}
	return strings.Split(decode(bytes.TrimRight(raw, "\x00")), "\x00")
}

// parent は親の PID。読めなければ 0。
func (p *procFS) parent(pid int) int {
	for line := range bytes.Lines(p.read(pid, "status")) {
		if value, ok := bytes.CutPrefix(line, []byte("PPid:")); ok {
			n, err := strconv.Atoi(string(bytes.TrimSpace(value)))
			if err != nil {
				return 0
			}
			return n
		}
	}
	return 0
}

// startTicks は /proc/<pid>/stat の 22 番目 (カーネルの起動からの tick 数)。comm は ")" や空白を含みうるので、最後の ")" の後ろから数える
// (そこから 20 番目)。
func startTicks(stat string) (int64, bool) {
	fields := strings.Fields(stat[strings.LastIndex(stat, ")")+1:])
	if !strings.Contains(stat, ")") || len(fields) < 20 {
		return 0, false
	}
	n, err := strconv.ParseInt(fields[19], 10, 64)
	return n, err == nil
}

// start は起動時刻 (epoch ms)。読めなければ 0。
func (p *procFS) start(pid int) int64 {
	ticks, ok := startTicks(string(p.read(pid, "stat")))
	if !ok {
		return 0
	}
	return int64((p.boot + float64(ticks)/userHz) * 1000)
}

// env は、envKeys にある環境変数を空白でつないだもの。
func (p *procFS) env(pid int) string {
	var out []string
	for item := range strings.SplitSeq(decode(p.read(pid, "environ")), "\x00") {
		if name, _, _ := strings.Cut(item, "="); slices.Contains(envKeys, name) {
			out = append(out, item)
		}
	}
	return strings.Join(out, " ")
}

func (p *procFS) cwd(pid int) string {
	dir, err := os.Readlink(filepath.Join(p.root, strconv.Itoa(pid), "cwd"))
	if err != nil {
		return "?"
	}
	return dir
}

// isStubArgv は、interop の代理プロセスの argv か (argv[0] が /init、argv[1] が .exe のパス)。
func isStubArgv(argv []string) bool {
	return len(argv) >= 2 && argv[0] == "/init" && strings.HasSuffix(strings.ToLower(argv[1]), ".exe")
}

// stubs は、いま動いている代理プロセスを、起動の古い順に並べる。
func (p *procFS) stubs() ([]stub, error) {
	entries, err := os.ReadDir(p.root)
	if err != nil {
		return nil, err
	}
	var out []stub
	for _, e := range entries {
		pid, err := strconv.Atoi(e.Name())
		if err != nil {
			continue
		}
		if argv := p.argv(pid); isStubArgv(argv) {
			// argv は "/init <exe のパス> <argv0> <引数…>"
			out = append(out, stub{pid: pid, name: strings.ToLower(baseName(argv[1])), args: strings.Join(argv[min(3, len(argv)):], " "), start: p.start(pid)})
		}
	}
	sortStubs(out)
	return out, nil
}

// chain は、代理プロセスから親へ、セッションの /init までの PID の列 (代理が先頭)。
func (p *procFS) chain(pid int) []int {
	var out []int
	for x := pid; x > 1 && len(out) < maxChain; x = p.parent(x) {
		out = append(out, x)
		if slices.Equal(p.argv(x), []string{"/init"}) {
			break
		}
	}
	return out
}

func (p *procFS) label(pid int) string {
	argv := p.argv(pid)
	switch {
	case argv == nil:
		argv = []string{"(終了済み)"}
	case isStubArgv(argv):
		// "/init <exe のパス> <argv0> <引数…>" を "<exe 名> <引数…>" にする
		argv = append([]string{baseName(argv[1])}, argv[min(3, len(argv)):]...)
	case slices.Equal(argv, []string{"/init"}):
		sock := fmt.Sprintf("/run/WSL/%d_interop", pid)
		if _, err := os.Stat(sock); err == nil {
			return fmt.Sprintf("/init  (WSL のセッション: %s)", sock)
		}
		return sessionLabel
	}
	return joinArgv(argv)
}

// linuxNodes は、代理プロセスの Linux 側の祖先と代理自身を、根から順に並べる。代理には起動時刻・cwd・環境変数の注記を付ける。
func (a *app) linuxNodes(stub int) []node {
	chain := a.proc.chain(stub)
	var out []node
	for i, pid := range chain {
		n := node{pid: pid, label: a.proc.label(pid)}
		if i == 0 {
			t := a.proc.start(pid)
			n.note = append(n.note, fmt.Sprintf("起動 %s (%s)  cwd %s", clock(t), a.ago(t), a.proc.cwd(pid)))
			if env := a.proc.env(pid); env != "" {
				n.note = append(n.note, "env "+env)
			}
			if len(chain) == 2 {
				n.note = append(n.note, "親は /init: 親が先に終了したか、wsl.exe -e で直接起動された")
			}
		}
		out = append(out, n)
	}
	slices.Reverse(out)
	return out
}
