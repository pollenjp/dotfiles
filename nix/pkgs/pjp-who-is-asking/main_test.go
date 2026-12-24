// /proc の読み方・引数・全体の出し方のテスト。流し方は tree_test.go と同じ。
//
// ## 確かめること
//
//   - /proc/<pid>/stat の起動時刻: comm に ")" や空白があっても読み、壊れていれば無しにする
//   - 代理プロセス (/init と .exe) だけを起動の古い順に並べ、親を /init までたどる。末端に起動時刻・cwd・手掛かりの環境変数 (書かれた順) を付け、
//     親がセッションの /init なら知らせる。読めない所は ? か (終了済み) にする
//   - 引数: 既定は 180 秒。長い名前は縮めてよい。負の数・整数でないもの・値の無い --recent・知らない引数は誤り
//   - 記録の節をいま動いている木より先に出し、--recent 0 なら記録を読まない。見出しを付け、該当が無ければその旨を出す
//   - Windows の木: 対の取れた代理を木に差し込み、対の取れない agent の代理は後ろに出す。Windows 側を取れなければわけを出して続ける
package main

import (
	"bytes"
	"context"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"
)

func TestStartTicks(t *testing.T) {
	got, ok := startTicks("123 (a) b) c) S 1 123 123 0 -1 4194304 1 0 0 0 0 0 0 0 20 0 1 0 98765 0 0")
	if !ok || got != 98765 {
		t.Errorf("%d %t", got, ok)
	}
	for _, broken := range []string{"", "1 (a) S 1", strings.Repeat("1 ", 40)} {
		if _, ok := startTicks(broken); ok {
			t.Errorf("%q を読んだ", broken)
		}
	}
}

// fakeProc は、作り物の /proc。起動時刻 (boot) は 1,000,000 秒。
type fakeProc struct {
	t    *testing.T
	root string
}

func newFakeProc(t *testing.T) fakeProc {
	t.Helper()
	root := t.TempDir()
	if err := os.WriteFile(filepath.Join(root, "uptime"), []byte("500.50 1.00\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	return fakeProc{t: t, root: root}
}

const fakeNow = 1_000_500.5

func (f fakeProc) add(pid, ppid int, ticks int, environ string, argv ...string) {
	f.t.Helper()
	dir := filepath.Join(f.root, strconv.Itoa(pid))
	if err := os.Mkdir(dir, 0o755); err != nil {
		f.t.Fatal(err)
	}
	for name, text := range map[string]string{
		"cmdline": strings.Join(argv, "\x00") + "\x00",
		"status":  "Name:\tx\nPPid:\t" + strconv.Itoa(ppid) + "\n",
		"stat":    strconv.Itoa(pid) + " (x y) S " + strings.Repeat("0 ", 18) + strconv.Itoa(ticks) + " 0\n",
		"environ": environ,
	} {
		if err := os.WriteFile(filepath.Join(dir, name), []byte(text), 0o600); err != nil {
			f.t.Fatal(err)
		}
	}
	if err := os.Symlink("/work", filepath.Join(dir, "cwd")); err != nil {
		f.t.Fatal(err)
	}
}

// app は、作り物の /proc と、run の無い app。
func (f fakeProc) app() (*app, *bytes.Buffer) {
	f.t.Helper()
	proc, err := openProc(f.root, fakeNow)
	if err != nil {
		f.t.Fatal(err)
	}
	var out bytes.Buffer
	fail := func(_ time.Duration, _, name string, _ ...string) result {
		f.t.Errorf("%s を起こした", name)
		return result{err: errors.New("起こさない")}
	}
	return &app{now: fakeNow, proc: proc, run: fail, out: &out}, &out
}

const sshPath = "/mnt/c/Program Files/OpenSSH/ssh.exe"

func TestLinuxReport(t *testing.T) {
	f := newFakeProc(t)
	f.add(10, 1, 0, "", "/init")
	f.add(20, 10, 100, "", "zsh", "-c", "a b")
	f.add(30, 20, 40_000, "A=1\x00TMUX=/tmp/x\x00WT_SESSION=abc\x00", "/init", sshPath, "ssh.exe", "-T", "x y")
	f.add(40, 10, 30_000, "", "/init", "/mnt/c/WINDOWS/system32/cmd.exe", "cmd.exe")
	f.add(50, 99, 45_000, "", "/init", "/mnt/c/x/scp.exe")
	if err := os.Remove(filepath.Join(f.root, "50", "cwd")); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(f.root, "50", "stat"), []byte("broken"), 0o600); err != nil {
		t.Fatal(err)
	}
	a, out := f.app()
	if err := a.report(options{noWindows: true}); err != nil {
		t.Fatal(err)
	}
	want := `## いま動いている .exe (Linux 側だけ)
== scp.exe  Linux pid 50
[Linux  ] 99 '(終了済み)'
[Linux  ] └─ 50 scp.exe
[Linux  ]      起動 ? (?)  cwd ?

== cmd.exe  Linux pid 40  (踏み台かもしれない .exe)
[Linux  ] 10 /init  (WSL のセッション)
[Linux  ] └─ 40 cmd.exe
[Linux  ]      起動 22:51:40.000 (200 秒前)  cwd /work
[Linux  ]      親は /init: 親が先に終了したか、wsl.exe -e で直接起動された

== ssh.exe  Linux pid 30
[Linux  ] 10 /init  (WSL のセッション)
[Linux  ] └─ 20 zsh -c 'a b'
[Linux  ]   └─ 30 ssh.exe -T 'x y'
[Linux  ]        起動 22:53:20.000 (100 秒前)  cwd /work
[Linux  ]        env TMUX=/tmp/x WT_SESSION=abc

`
	// 親をたどれない代理 (50) の鎖は 2 つなので、終わった親も /init と同じく知らせる
	want = strings.Replace(want, "(?)  cwd ?\n", "(?)  cwd ?\n[Linux  ]      親は /init: 親が先に終了したか、wsl.exe -e で直接起動された\n", 1)
	if out.String() != want {
		t.Errorf("%s\nほしいのは:\n%s", out, want)
	}
}

func TestEmptyReport(t *testing.T) {
	a, out := newFakeProc(t).app()
	if err := a.report(options{noWindows: true}); err != nil {
		t.Fatal(err)
	}
	if want := "## いま動いている .exe (Linux 側だけ)\n(none: 動いている .exe は無い)\n"; out.String() != want {
		t.Errorf("%q", out)
	}
}

func TestWindowsReport(t *testing.T) {
	f := newFakeProc(t)
	f.add(10, 1, 0, "", "/init")
	f.add(30, 10, 40_000, "", "/init", sshPath, "ssh.exe", "-T")
	f.add(31, 10, 45_000, "", "/init", "/mnt/c/x/scp.exe", "scp.exe")
	windows := `{"self": 1, "procs": [
		{"pid": 100, "ppid": 0, "name": "explorer.exe", "cmd": "explorer.exe", "t": 1000000000},
		{"pid": 200, "ppid": 100, "name": "wsl.exe", "cmd": "wsl.exe", "t": 1000000100},
		{"pid": 300, "ppid": 200, "name": "wsl.exe", "cmd": "wsl.exe", "t": 1000000200},
		{"pid": 400, "ppid": 300, "name": "ssh.exe", "cmd": "ssh.exe -T", "t": 1000400300},
		{"pid": 500, "ppid": 100, "name": "ssh-add.exe", "cmd": "ssh-add.exe -l", "t": 1000300000}]}`
	tree := `## いま動いている ssh.exe など (Windows と Linux の木)
== ssh-add.exe  Windows pid 500  起動 22:51:40.000 (200 秒前)
[Windows] 100 explorer.exe
[Windows] └─ 500 ssh-add.exe -l

== ssh.exe  Windows pid 400  起動 22:53:20.300 (100 秒前)
[Windows] 100 explorer.exe
[Windows] └─ 200 wsl.exe
[Windows]   └─ 300 wsl.exe
[Linux  ]     └─ 10 /init  (WSL のセッション)  <== WSL interop
[Linux  ]       └─ 30 ssh.exe -T
[Linux  ]            起動 22:53:20.000 (100 秒前)  cwd /work
[Linux  ]            親は /init: 親が先に終了したか、wsl.exe -e で直接起動された
[Windows]         └─ 400 ssh.exe -T  <== WSL interop

`
	scp := `== scp.exe  Linux pid 31  (Windows 側の対が見つからない)
[Linux  ] 10 /init  (WSL のセッション)
[Linux  ] └─ 31 scp.exe
[Linux  ]      起動 22:54:10.000 (50 秒前)  cwd /work
[Linux  ]      親は /init: 親が先に終了したか、wsl.exe -e で直接起動された

`
	for _, c := range []struct {
		name string
		res  result
		want string
	}{
		{"取れた", result{stdout: windows}, tree + scp + "承認待ちの要求は、たいてい起動が一番新しいもの (長く続いている ssh.exe は接続中のセッションのことがある)\n"},
		{"起こせない", result{err: errors.New("no interop")}, "(Windows 側を取れなかった: no interop)\n"},
		{"返らない", result{err: context.DeadlineExceeded}, "(Windows 側を取れなかった: powershell.exe が 60 秒で返らなかった)\n"},
		{"読めない", result{stdout: "#< CLIXML"}, "(Windows 側を取れなかった: powershell.exe の出力を読めない)\n"},
	} {
		a, out := f.app()
		var call []string
		a.run = func(_ time.Duration, dir, name string, args ...string) result {
			call = append([]string{dir, name}, args[:len(args)-1]...)
			return c.res
		}
		if err := a.report(options{}); err != nil {
			t.Fatal(err)
		}
		if want := []string{"/mnt/c", "powershell.exe", "-NoProfile", "-NonInteractive", "-EncodedCommand"}; !slices.Equal(call, want) {
			t.Errorf("%s: %q", c.name, call)
		}
		if c.name == "取れた" {
			if out.String() != c.want {
				t.Errorf("%s\nほしいのは:\n%s", out, c.want)
			}
			continue
		}
		want := "## いま動いている ssh.exe など (Windows と Linux の木)\n" + c.want + "\n(none: いま動いている ssh.exe などは無い)\n\n== ssh.exe  Linux pid 30  (Windows 側の対が見つからない)\n"
		if !strings.HasPrefix(out.String(), want) || !strings.HasSuffix(out.String(), scp) {
			t.Errorf("%s:\n%s", c.name, out)
		}
	}
}

func TestJournalComesFirst(t *testing.T) {
	a, out := newFakeProc(t).app()
	a.run = (&fakeCommands{unit: result{stdout: "LoadState=not-found\n"}}).run
	if err := a.report(options{noWindows: true, recent: 60}); err != nil {
		t.Fatal(err)
	}
	if !strings.HasPrefix(out.String(), "## 直近 1 分に起動された要求") || !strings.Contains(out.String(), "\n\n## いま動いている .exe") {
		t.Errorf("%s", out)
	}
}

func TestParseArgs(t *testing.T) {
	for _, c := range []struct {
		args []string
		want options
	}{
		{nil, options{recent: 180}},
		{[]string{"--no-windows", "--recent", "0"}, options{noWindows: true}},
		{[]string{"--recent=60"}, options{recent: 60}},
		{[]string{"--rec", "5", "--no-w"}, options{noWindows: true, recent: 5}},
		{[]string{"-h", "--nope"}, options{help: true, recent: 180}},
	} {
		if got, err := parseArgs(c.args); err != nil || got != c.want {
			t.Errorf("%q: %+v %v", c.args, got, err)
		}
	}
	for want, args := range map[string][]string{
		"argument --recent: 0 以上の整数で渡す: '-1'":      {"--recent", "-1"},
		"argument --recent: 0 以上の整数で渡す: '1.5'":     {"--recent=1.5"},
		"argument --recent: expected one argument": {"--no-windows", "--recent"},
		"unrecognized arguments: --nope x":         {"--nope", "--recent", "5", "x"},
	} {
		if _, err := parseArgs(args); err == nil || err.Error() != want {
			t.Errorf("%q: %v", args, err)
		}
	}
}
