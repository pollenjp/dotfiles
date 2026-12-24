// exe-exec-trace の記録の読み方と出し方のテスト。流し方は tree_test.go と同じ。
//
// ## 確かめること
//
//   - 記録の選び方: agent に届く .exe の記録と、引数で agent の exe をコマンドとして呼ぶ踏み台の記録 (cmd.exe /c ssh.exe … など。sshd の
//     ような語や argv[0] には当たらない) だけを、窓の中 (ちょうど端は含む) から古い順に選ぶ。記録でない行・形の欠けた記録・時刻の読めない
//     記録は黙って飛ばす
//   - 記録の木: カーネルの祖先をセッションの /init (コマンドラインが /init、無ければ comm が Relay(<pid>)) までたどり、ラベルは /proc の
//     コマンドライン、無ければ comm。末端に cwd と env (書かれた順)、親がセッションの /init なら踏み台の案内を付ける。/init が無ければ
//     祖先を全部出す。ほかのディストロの記録は comm だけ
//   - 動いているか: 記録の PID に居るのが同じ exe の代理プロセスで、起動時刻が記録から 3 秒以内のときだけ。ほかのディストロの記録は見ない
//   - 記録の節: 記録ごとに状態つきの見出しと木を出し、踏み台には印を付ける。0 件ならその旨、2 件以上なら一番新しいものを指す。記録の中の
//     制御文字は無害にする。遡る長さは 60 で割り切れれば分で書く
//   - journal の行の割り方: 記録の中に U+2028 や U+0085 があっても、\n だけで割って 1 件のまま読む
//   - 記録を読めないとき: unit が無ければ読まずに 1 行、止まっていれば読んだうえで最後に 1 行、読めなければ 1 行 (権限の Hint・journalctl の
//     失敗・無い・返らない)。systemctl の状態が分からなければ見ずに読む。窓に 5 秒足して遡らせる
//   - 読む unit の名前が、home-manager が生成する unit と同じ
package main

import (
	"context"
	"encoding/json"
	"errors"
	"maps"
	"os/exec"
	"slices"
	"strings"
	"testing"
	"time"
)

const (
	probeMs = 1_792_200_937_246 // 2026-10-17T10:35:37.246+09:00
	window  = 180_000
)

type fields map[string]any

// probe は、実機の Claude Code の GitHub SSH の確かめの記録を縮めたものに、over を重ねたもの。
func probe(over fields) fields {
	rec := fields{
		"time":   "2026-10-17T10:35:37.246+09:00",
		"exe":    "/mnt/c/Program Files/OpenSSH/ssh.exe",
		"agent":  true,
		"pid":    1037709,
		"uid":    1000,
		"distro": "this",
		"kernel_ancestry": []fields{
			{"pid": 980424, "comm": "claude"},
			{"pid": 2305724, "comm": "fish"},
			{"pid": 1256, "comm": "herdr"},
			{"pid": 660, "comm": "Relay(661)"},
			{"pid": 659, "comm": "SessionLeader"},
			{"pid": 1, "comm": "systemd"},
		},
		"argv": []string{"ssh.exe", "-T", "-o", "BatchMode=yes", "git@github.com"},
		"cwd":  "/home/user",
		"env":  fields{"HERDR_PANE_ID": "w1T:pE"},
		"ancestry": []fields{
			{"pid": 980424, "cmdline": "claude --remote-control"},
			{"pid": 2305724, "cmdline": "fish"},
			{"pid": 1256, "cmdline": "herdr server"},
			{"pid": 660, "cmdline": "/init"},
			{"pid": 659, "cmdline": "/init"},
		},
	}
	maps.Copy(rec, over)
	return rec
}

// otherDistro は、ほかのディストロの記録 (/proc が見えないので argv・cwd・env・ancestry が無い)。
func otherDistro() fields {
	return fields{
		"time":            "2026-10-17T10:35:00.000+09:00",
		"exe":             "/mnt/c/Program Files/OpenSSH/ssh.exe",
		"agent":           true,
		"pid":             31,
		"uid":             1000,
		"distro":          "other(pidns=4026532000)",
		"kernel_ancestry": []fields{{"pid": 30, "comm": "bash"}, {"pid": 28, "comm": "Relay(29)"}, {"pid": 1, "comm": "init"}},
	}
}

func (f fields) line(t *testing.T) string {
	t.Helper()
	raw, err := json.Marshal(f)
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

func (f fields) record(t *testing.T) record {
	t.Helper()
	r, ok := parseRecord(f.line(t))
	if !ok {
		t.Fatalf("読めない: %s", f.line(t))
	}
	return r
}

func recordPIDs(recs []record) []int {
	var out []int
	for _, r := range recs {
		out = append(out, r.pid)
	}
	return out
}

func TestParseRecords(t *testing.T) {
	tramp := func(pid int, exe string, argv ...string) fields {
		return probe(fields{"pid": pid, "exe": "/mnt/c/WINDOWS/system32/" + exe, "agent": false, "argv": argv})
	}
	noTime := probe(nil)
	delete(noTime, "time")
	noAncestry := probe(nil)
	delete(noAncestry, "kernel_ancestry")
	for _, c := range []struct {
		name string
		recs []fields
		want []int
	}{
		{"窓の中を古い順に", []fields{
			probe(fields{"pid": 2, "time": "2026-10-17T10:35:00.000+09:00"}),
			probe(fields{"pid": 1, "time": "2026-10-17T10:34:00.000+09:00"}),
		}, []int{1, 2}},
		{"窓の端は含み、1 ms 古いものと agent でないものは外す", []fields{
			probe(fields{"pid": 3, "time": "2026-10-17T10:32:37.246+09:00"}),
			probe(fields{"pid": 4, "time": "2026-10-17T10:32:37.245+09:00"}),
			tramp(5, "reg.exe", "reg.exe", "query", `HKCU\Software`),
		}, []int{3}},
		{"形の欠けた記録", []fields{
			noTime,
			noAncestry,
			probe(fields{"time": "x"}),
			probe(fields{"time": 12345}),
			probe(fields{"pid": "1037709"}),
			probe(fields{"exe": nil}),
			probe(fields{"kernel_ancestry": "claude"}),
		}, nil},
		// cmd.exe /c ssh.exe では Linux 側に ssh.exe が現れず、記録は cmd.exe (agent ではない) だけになる
		{"踏み台", []fields{
			tramp(11, "cmd.exe", "cmd.exe", "/c", "ssh.exe -o BatchMode=yes tramp@192.0.2.1"),
			tramp(12, "wsl.exe", "wsl.exe", "-d", "Ubuntu-24.04", "-e", "/mnt/c/Program Files/OpenSSH/ssh.exe", "-T", "git@github.com"),
			tramp(13, "wsl.exe", "wsl.exe", "-e", "ssh", "-T", "git@github.com"),
			tramp(14, "powershell.exe", "powershell.exe", "-Command", "Write-Output sshd"),
			tramp(15, "cmd.exe", "cmd.exe", "/c", "type ssh-config.txt openssh.txt"),
			tramp(16, "cmd.exe", "ssh.exe"), // argv[0] は踏み台自身なので見ない
		}, []int{11, 12, 13}},
	} {
		lines := []string{"Started dotfiles-exe-exec-trace.service - WSL から起動された Windows の .exe を記録する", "[1, 2]", ""}
		for _, f := range c.recs {
			lines = append(lines, f.line(t))
		}
		if got := recordPIDs(parseRecords(lines, probeMs-window)); !slices.Equal(got, c.want) {
			t.Errorf("%s: %v (ほしいのは %v)", c.name, got, c.want)
		}
	}
	if got := probe(nil).record(t).at; got != probeMs {
		t.Errorf("時刻: %d", got)
	}
}

func TestRecordNodes(t *testing.T) {
	type labeled struct {
		pid   int
		label string
	}
	for _, c := range []struct {
		name string
		rec  fields
		want []labeled
		note []string
	}{
		{"セッションの /init で止め、コマンドラインを出す", probe(nil), []labeled{
			{660, "/init  (WSL のセッション)"},
			{1256, "herdr server"},
			{2305724, "fish"},
			{980424, "claude --remote-control"},
			{1037709, "ssh.exe -T -o BatchMode=yes git@github.com"},
		}, []string{"cwd /home/user", "env HERDR_PANE_ID=w1T:pE"}},
		// 親が先に終わると、/proc で読んだ祖先は付け替え後のもの (セッションの /init だけ) になる
		{"親が終わっていれば comm を出す", probe(fields{"ancestry": []fields{{"pid": 660, "cmdline": "/init"}}, "cwd": nil, "env": fields{}, "argv": nil}), []labeled{
			{660, "/init  (WSL のセッション)"}, {1256, "herdr"}, {2305724, "fish"}, {980424, "claude"}, {1037709, "ssh.exe"},
		}, nil},
		{"ほかのディストロ", otherDistro(), []labeled{{28, "/init  (WSL のセッション)"}, {30, "bash"}, {31, "ssh.exe"}}, nil},
		{"親がセッションの /init", probe(fields{"kernel_ancestry": []fields{{"pid": 4, "comm": "Relay(5)"}, {"pid": 1, "comm": "init"}}, "ancestry": nil}), []labeled{
			{4, "/init  (WSL のセッション)"}, {1037709, "ssh.exe -T -o BatchMode=yes git@github.com"},
		}, []string{"cwd /home/user", "env HERDR_PANE_ID=w1T:pE", "親は /init: 親が先に終了したか、wsl.exe -e を踏み台にした要求 (踏み台の wsl.exe の記録が近くに並ぶ)"}},
		{"/init が無ければ全部", probe(fields{"kernel_ancestry": []fields{{"pid": 9, "comm": "a"}, {"pid": 8, "comm": ""}, {"pid": 7, "comm": "c"}}, "ancestry": nil, "argv": []string{}}), []labeled{
			{7, "c"}, {8, "?"}, {9, "a"}, {1037709, "ssh.exe"},
		}, []string{"cwd /home/user", "env HERDR_PANE_ID=w1T:pE"}},
	} {
		var got []labeled
		nodes := c.rec.record(t).nodes()
		for _, n := range nodes {
			got = append(got, labeled{n.pid, n.label})
			if n.windows {
				t.Errorf("%s: Windows の節がある: %v", c.name, n)
			}
		}
		if !slices.Equal(got, c.want) {
			t.Errorf("%s: %v (ほしいのは %v)", c.name, got, c.want)
		}
		if note := nodes[len(nodes)-1].note; !slices.Equal(note, c.note) {
			t.Errorf("%s: 注記 %q (ほしいのは %q)", c.name, note, c.note)
		}
	}
	// 環境変数は書かれた順のまま
	r, ok := parseRecord(strings.Replace(probe(nil).line(t), `{"HERDR_PANE_ID":"w1T:pE"}`, `{"WT_SESSION":"b","TMUX":"a","HERDR_PANE_ID":"c"}`, 1))
	if want := []string{"WT_SESSION=b", "TMUX=a", "HERDR_PANE_ID=c"}; !ok || !slices.Equal(r.env, want) {
		t.Errorf("env: %q", r.env)
	}
}

func TestIsStub(t *testing.T) {
	same := []string{"/init", "/mnt/c/Program Files/OpenSSH/ssh.exe", "ssh.exe", "-T"}
	for _, c := range []struct {
		name  string
		over  fields
		argv  []string
		start int64
		want  bool
	}{
		{"起動時刻が近い", nil, same, probeMs + 2000, true},
		{"PID が使い回されて、同じ exe の別の代理が居る", nil, same, probeMs + 4000, false},
		{"別のプロセス", nil, []string{"bash"}, probeMs, false},
		{"別の exe の代理", nil, []string{"/init", "/mnt/c/Program Files/OpenSSH/ssh-add.exe", "ssh-add.exe"}, probeMs, false},
		{"終わっている", nil, nil, probeMs, false},
		{"起動時刻が読めない", nil, same, 0, false},
		{"ほかのディストロ", fields{"distro": "other(pidns=1)"}, same, probeMs, false},
	} {
		if got := probe(c.over).record(t).isStub(c.argv, c.start); got != c.want {
			t.Errorf("%s: %t", c.name, got)
		}
	}
}

func TestFormats(t *testing.T) {
	for sec, want := range map[int]string{180: "3 分", 60: "1 分", 90: "90 秒"} {
		if got := formatWindow(sec); got != want {
			t.Errorf("%d: %q", sec, got)
		}
	}
	for text, want := range map[string][2]string{
		"LoadState=loaded\nActiveState=active\n":      {"loaded", "active"},
		"LoadState=not-found\nActiveState=inactive\n": {"not-found", "inactive"},
		"": {},
	} {
		if load, active := parseUnitState(text); [2]string{load, active} != want {
			t.Errorf("%q: %q %q", text, load, active)
		}
	}
	const denied = "(他のユーザーの記録が見えない。adm か systemd-journal のグループに入ると読める)"
	for _, c := range []struct {
		code         int
		stderr, want string
	}{
		{0, "", ""},
		{0, "Hint: You are currently not seeing messages from other users and the system.\n      Users in groups 'adm', 'systemd-journal' can see all messages.\n", denied},
		{1, "No journal files were opened due to insufficient permissions.\n", denied},
		{1, "\n  Failed to open journal\nmore", "(記録を読めなかった: Failed to open journal)"},
		{1, "", "(記録を読めなかった: 終了コード 1)"},
	} {
		if got := journalctlMessage(c.code, c.stderr); got != c.want {
			t.Errorf("%d %q: %q", c.code, c.stderr, got)
		}
	}
}

var probeTree = []string{
	"[Linux  ] 660 /init  (WSL のセッション)",
	"[Linux  ] └─ 1256 herdr server",
	"[Linux  ]   └─ 2305724 fish",
	"[Linux  ]     └─ 980424 claude --remote-control",
	"[Linux  ]       └─ 1037709 ssh.exe -T -o BatchMode=yes git@github.com",
	"[Linux  ]            cwd /home/user",
	"[Linux  ]            env HERDR_PANE_ID=w1T:pE",
}

func TestJournalBody(t *testing.T) {
	never := func(record) bool { return false }
	body := func(after float64, alive func(record) bool, recs ...fields) []string {
		var parsed []record
		for _, f := range recs {
			parsed = append(parsed, f.record(t))
		}
		a := &app{now: float64(probeMs)/1000 + after}
		return a.journalBody(parsed, alive, 180)
	}
	head := "== ssh.exe  Linux pid 1037709  起動 10:35:37.246 (35 秒前)  "
	if got, want := body(35, never, probe(nil)), slices.Concat([]string{head + "終了済み"}, probeTree, []string{""}); !slices.Equal(got, want) {
		t.Errorf("終わった要求: %q", got)
	}
	if got := body(35, func(record) bool { return true }, probe(nil))[0]; got != head+"動いている (下の木にも出る)" {
		t.Errorf("動いている要求: %q", got)
	}
	proc := func(record) bool { t.Error("ほかのディストロの記録で /proc を見た"); return true }
	if got := body(-32.246, proc, otherDistro())[0]; got != "== ssh.exe  other(pidns=4026532000) pid 31  起動 10:35:00.000 (5 秒前)  他のディストロ: 祖先は comm だけ" {
		t.Errorf("ほかのディストロ: %q", got)
	}
	if got := body(0, never); !slices.Equal(got, []string{"(none: 直近 3 分に記録された要求は無い)", ""}) {
		t.Errorf("0 件: %q", got)
	}
	tramp := probe(fields{"exe": "/mnt/c/WINDOWS/system32/cmd.exe", "agent": false, "argv": []string{"cmd.exe", "/c", "ssh.exe tramp@192.0.2.1"}})
	if got := body(1, never, tramp)[0]; got != "== cmd.exe  Linux pid 1037709  起動 10:35:37.246 (1 秒前)  終了済み  (踏み台かもしれない .exe)" {
		t.Errorf("踏み台: %q", got)
	}
	two := body(1, never, probe(fields{"pid": 1}), probe(fields{"pid": 2}))
	if last := two[len(two)-1]; last != "ダイアログの要求は、たいてい一番新しいもの (一番下)" {
		t.Errorf("2 件: %q", last)
	}
	for _, line := range body(1, never, probe(fields{
		"exe": "/mnt/c/x\x1b[2J.exe", "argv": []string{"x.exe", "a\nb"}, "cwd": "/tmp/\x1b]0;x\x07", "env": fields{"WT_SESSION": "\x1b[1A"},
	})) {
		if strings.ContainsAny(line, "\x1b\n\x07") {
			t.Errorf("制御文字が残った: %q", line)
		}
	}
}

// fakeCommands は、systemctl と journalctl の代わり。起こしたコマンドを calls に残す。
type fakeCommands struct {
	unit, journal result
	calls         [][]string
}

func (f *fakeCommands) run(_ time.Duration, _, name string, args ...string) result {
	f.calls = append(f.calls, append([]string{name}, args...))
	if name == "systemctl" {
		return f.unit
	}
	return f.journal
}

func TestJournalLines(t *testing.T) {
	const head = "## 直近 3 分に起動された要求 (exe-exec-trace の記録、古い順)"
	const probeHead = "== ssh.exe  Linux pid 1037709  起動 10:35:37.246 (10 秒前)  終了済み"
	active := result{stdout: "LoadState=loaded\nActiveState=active\n"}
	probeOut := result{stdout: "Started dotfiles-exe-exec-trace.service\n" + probe(nil).line(t) + "\n"}
	found := slices.Concat([]string{head, probeHead}, probeTree, []string{""})
	for _, c := range []struct {
		name          string
		unit, journal result
		want          []string
	}{
		{"入っていない", result{stdout: "LoadState=not-found\nActiveState=inactive\n"}, probeOut,
			[]string{head, "(exe-exec-trace が入っていないので記録は読まない。入れるには dotfiles.wsl.exeExecTrace.enable を true にして setup --update)", ""}},
		{"動いている", active, probeOut, found},
		{"止まっていても読む", result{stdout: "LoadState=loaded\nActiveState=failed\n"}, probeOut,
			append(slices.Clone(found), "(exe-exec-trace が動いていない (ActiveState=failed)。止まっている間の要求は記録に無い)", "")},
		{"systemctl が無ければ状態を見ずに読む", result{err: exec.ErrNotFound}, probeOut, found},
		{"systemctl が落ちても読む", result{code: 1, stdout: "LoadState=not-found\n"}, probeOut, found},
		{"journalctl が無い", active, result{err: exec.ErrNotFound}, []string{head, "(journalctl が無いので記録は読まない)", ""}},
		{"journalctl が返らない", active, result{err: context.DeadlineExceeded}, []string{head, "(記録を読めなかった: 20 秒で返らなかった)", ""}},
		{"journalctl を起こせない", active, result{err: errors.New("permission denied")}, []string{head, "(記録を読めなかった: permission denied)", ""}},
		{"journalctl が落ちた", active, result{code: 1, stderr: "Failed\x1b[2J\n"}, []string{head, `(記録を読めなかった: Failed\x1b[2J)`, ""}},
	} {
		fake := &fakeCommands{unit: c.unit, journal: c.journal}
		a := &app{now: float64(probeMs)/1000 + 10, proc: &procFS{root: t.TempDir()}, run: fake.run}
		if got := a.journalLines(180); !slices.Equal(got, c.want) {
			t.Errorf("%s:\n%s\nほしいのは:\n%s", c.name, strings.Join(got, "\n"), strings.Join(c.want, "\n"))
		}
		for _, call := range fake.calls {
			// 10:35:47.246 から 180 + 5 秒遡った epoch 秒 (10:32:42)
			if call[0] == "journalctl" && !slices.Equal(call[1:5], []string{"-u", "dotfiles-exe-exec-trace", "--since", "@1792200762"}) {
				t.Errorf("%s: %q", c.name, call)
			}
		}
		if last := fake.calls[len(fake.calls)-1][0]; (last == "journalctl") != (c.name != "入っていない") {
			t.Errorf("%s: 最後に起こしたのは %s", c.name, last)
		}
	}
}

func TestRecordsWithUnicodeLineSeparatorsStayWhole(t *testing.T) {
	out := "Started dotfiles-exe-exec-trace.service\n"
	for _, line := range []string{
		probe(fields{"pid": 1, "argv": []string{"ssh.exe", "a\u2028b", "git@github.com"}}).line(t),
		probe(fields{"pid": 2, "ancestry": []fields{{"pid": 980424, "cmdline": "zsh -c 'x\u0085y'"}}}).line(t),
	} {
		// トレーサは、U+2028 なども \u で書かずに生のまま出す
		out += strings.ReplaceAll(line, `\u2028`, "\u2028") + "\n"
	}
	a := &app{run: (&fakeCommands{journal: result{stdout: out}}).run}
	lines, message := a.readJournal(0)
	if got := recordPIDs(parseRecords(lines, 0)); message != "" || !slices.Equal(got, []int{1, 2}) {
		t.Errorf("%v %q", got, message)
	}
}

func TestReadsTheGeneratedUnit(t *testing.T) {
	module := nixFile(t, "home/modules/exe-exec-trace.nix")
	if want := `unit = pkgs.writeText "` + traceUnit + `.service"`; !strings.Contains(module, want) {
		t.Errorf("home/modules/exe-exec-trace.nix に %s が無い", want)
	}
}
