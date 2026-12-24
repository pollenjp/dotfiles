// Windows と Linux の対の取り方と木の組み立て・表示のテスト。flake の checks (pjp-who-is-asking-unittest) と CI の go が流す。
//
// データは実機で見たプロセス表を縮めたもの。/proc・powershell.exe・journalctl・systemctl には触らない。
//
// ## 確かめること
//
//   - Windows のプロセスの見出し: コマンドラインのパスは exe の名前にし、引数は残す (パスが引用されていても、引用の無いパスに空白が
//     あっても)。コマンドラインが無ければ名前
//   - セッションの持ち主は内側の wsl.exe (と wslhost.exe) で、外側の wsl.exe ではない
//   - 対の取り方: セッションの持ち主の子だけを、Linux 側の代理プロセスと対にする。起動時刻が同じなら引数で分け、時計のずれで Windows 側が
//     先に見えても対にし、時刻が離れていれば引数が合うときだけ対にする。exe の名前が違えば対にしない
//   - 木: 直接の呼び出しは Windows と Linux を 1 本の道につなぎ、wsl.exe -e の踏み台は元のセッションの呼び出し元まで戻る。親の PID が
//     使い回されていたら (親の方が後から起動している) そこで止める
//   - 表示: Windows と Linux をまたぐ所に印を付け、長い見出しも切らない。Linux 側の引数は空白があれば引用する。見出しの制御文字
//     (C0・C1・U+2028・U+2029) は無害にする
//   - 壊れた UTF-8 は、途中で切れた 1 文字を 1 つ、ほかは 1 バイトを 1 つの U+FFFD にする
//   - PowerShell の出力: BOM 付きの JSON を読み、自分 (powershell.exe) を外す。JSON でなければ空にし、欄の欠けた項目は飛ばす。script は
//     UTF-16LE の base64 で渡す
//   - agent に届く .exe の名前と、要求元の手掛かりの環境変数の名前が、記録する側 (pjp-exe-exec-trace) と同じ
package main

import (
	"maps"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"
)

func TestMain(m *testing.M) {
	// 時刻は、流すマシンの時刻帯で書く。どこで流しても同じ字になるように日本時間にする
	time.Local = time.FixedZone("JST", 9*60*60)
	os.Exit(m.Run())
}

const (
	base   = 1_790_748_000_000 // 基準の時刻 (epoch ms)
	tabWSL = `"C:\Windows\system32\wsl.exe" -d Ubuntu-24.04`
	inner  = 23720 // tab のセッションの持ち主
)

func table(procs ...winProc) procTable {
	t := procTable{}
	for _, p := range procs {
		t[p.pid] = p
	}
	return t
}

// tab は、Windows Terminal のタブで wsl.exe を開いたところまで (どの場面にも共通) に、procs を足したもの。
func tab(procs ...winProc) procTable {
	t := table(
		winProc{56244, 16128, "explorer.exe", `C:\WINDOWS\Explorer.EXE`, base - 900_000},
		winProc{48512, 56244, "WindowsTerminal.exe", `"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.24.11911.0_x64__8wekyb3d8bbwe\WindowsTerminal.exe" `, base - 800_000},
		winProc{17080, 48512, "pwsh.exe", `"C:\Program Files\PowerShell\7\pwsh.exe"`, base - 700_000},
		winProc{33416, 17080, "wsl.exe", tabWSL, base - 600_000},
		winProc{inner, 33416, "wsl.exe", tabWSL, base - 600_000},
	)
	maps.Copy(t, table(procs...))
	return t
}

func TestWinLabel(t *testing.T) {
	for _, c := range []struct{ name, cmd, want string }{
		{"pwsh.exe", `"C:\Program Files\PowerShell\7\pwsh.exe"`, "pwsh.exe"},
		{"explorer.exe", `C:\WINDOWS\Explorer.EXE`, "explorer.exe"},
		{"foo.exe", `C:\Program Files\X\foo.exe -a b`, "foo.exe -a b"},
		{"foo.exe", `"C:\Program Files\X\FOO.EXE" -a "b c" `, `foo.exe -a "b c"`},
		{"System", "", "System"},
		{"foo.exe", "something else", "something else"},
	} {
		if got := winLabel(winProc{name: c.name, cmd: c.cmd}); got != c.want {
			t.Errorf("%q: %q (ほしいのは %q)", c.cmd, got, c.want)
		}
	}
}

func TestIsHost(t *testing.T) {
	procs := tab(winProc{9, 1, "wslhost.exe", "wslhost.exe --distro-id {x}", 0})
	for pid, want := range map[int]bool{inner: true, 33416: false, 9: true, 17080: false} {
		if got := procs.isHost(procs[pid]); got != want {
			t.Errorf("%d: %t", pid, got)
		}
	}
}

func TestPairUp(t *testing.T) {
	for _, c := range []struct {
		name  string
		procs []winProc
		stubs []stub
		want  map[int]int
	}{
		{
			"直接の呼び出し",
			[]winProc{{61704, inner, "ssh.exe", `ssh.exe -o SendEnv=GIT_PROTOCOL fake@192.0.2.1 "git-upload-pack '/o/example.git'"`, base + 500}},
			[]stub{{113719, "ssh.exe", "-o SendEnv=GIT_PROTOCOL fake@192.0.2.1 git-upload-pack '/o/example.git'", base}},
			map[int]int{61704: 113719},
		},
		{
			// ssh.exe の親は cmd.exe (セッションの持ち主ではない) なので、対になるのは cmd.exe
			"cmd.exe 経由",
			[]winProc{
				{20272, inner, "cmd.exe", `cmd.exe /c "ssh.exe -o BatchMode=yes tramp@192.0.2.1"`, base + 600},
				{23488, 20272, "ssh.exe", "ssh.exe  -o BatchMode=yes tramp@192.0.2.1", base + 700},
			},
			[]stub{{93564, "cmd.exe", "/c ssh.exe -o BatchMode=yes tramp@192.0.2.1", base}},
			map[int]int{20272: 93564},
		},
		{
			// 同時に 2 つ走らせると、起動時刻がミリ秒まで同じになった
			"起動時刻が同じ",
			[]winProc{
				{28624, inner, "ssh.exe", `ssh.exe b@192.0.2.1 "git-upload-pack '/repo-B.git'"`, base + 193},
				{44868, inner, "ssh.exe", `ssh.exe a@192.0.2.1 "git-upload-pack '/repo-A.git'"`, base + 193},
			},
			[]stub{
				{114336, "ssh.exe", "b@192.0.2.1 git-upload-pack '/repo-B.git'", base},
				{114337, "ssh.exe", "a@192.0.2.1 git-upload-pack '/repo-A.git'", base},
			},
			map[int]int{28624: 114336, 44868: 114337},
		},
		{
			// WSL の時計が進んでいて、Windows 側が先に起動したように見えた。引数が違っても時刻の幅に入れば対にする
			"時計のずれ",
			[]winProc{{61704, inner, "ssh.exe", "ssh.exe -T x@192.0.2.1", base - 485}},
			[]stub{{1, "ssh.exe", "-T y@192.0.2.1", base}},
			map[int]int{61704: 1},
		},
		{
			"時刻が離れていて引数が違う",
			[]winProc{{61704, inner, "ssh.exe", "ssh.exe -T x@192.0.2.1", base + 60_000}},
			[]stub{{1, "ssh.exe", "-T y@192.0.2.1", base}},
			map[int]int{},
		},
		{
			"時刻が離れていて引数が同じ",
			[]winProc{{61704, inner, "ssh.exe", "ssh.exe -T x@192.0.2.1", base + 60_000}},
			[]stub{{1, "ssh.exe", "-T x@192.0.2.1", base}},
			map[int]int{61704: 1},
		},
		{
			"exe の名前が違う",
			[]winProc{{61704, inner, "ssh.exe", "ssh.exe -V", base + 100}},
			[]stub{{1, "ssh-add.exe", "-V", base}},
			map[int]int{},
		},
	} {
		if got := pairUp(tab(c.procs...), c.stubs); !maps.Equal(got, c.want) {
			t.Errorf("%s: %v (ほしいのは %v)", c.name, got, c.want)
		}
	}
}

// chains は、代理プロセスの PID から、根から順の Linux 側の PID の列を返す関数を作る。
func chains(byStub map[int][]int) func(int) []node {
	return func(stub int) []node {
		var out []node
		for _, pid := range byStub[stub] {
			out = append(out, node{pid: pid, label: "x"})
		}
		return out
	}
}

// pids は、節の PID の列。Windows の節は負の数にする。
func pids(nodes []node) []int {
	var out []int
	for _, n := range nodes {
		if n.windows {
			out = append(out, -n.pid)
		} else {
			out = append(out, n.pid)
		}
	}
	return out
}

func TestTreeNodes(t *testing.T) {
	t.Run("直接の呼び出しは 1 本の道になる", func(t *testing.T) {
		ssh := winProc{61704, inner, "ssh.exe", "ssh.exe -T git@github.com", base + 500}
		got := treeNodes(ssh, tab(ssh), map[int]int{61704: 113719}, chains(map[int][]int{113719: {644, 15259, 113717, 113719}}))
		want := []int{-56244, -48512, -17080, -33416, -inner, 644, 15259, 113717, 113719, -61704}
		if !slices.Equal(pids(got), want) {
			t.Errorf("%v (ほしいのは %v)", pids(got), want)
		}
	})
	t.Run("wsl.exe -e の踏み台は元のセッションまで戻る", func(t *testing.T) {
		cmd := `wsl.exe -d Ubuntu-24.04 -e "/mnt/c/Program Files/OpenSSH/ssh.exe" -T git@github.com`
		ssh := winProc{29764, 39164, "ssh.exe", "ssh.exe -T git@github.com", base + 900}
		procs := tab(winProc{3896, inner, "wsl.exe", cmd, base + 300}, winProc{39164, 3896, "wsl.exe", cmd, base + 310}, ssh)
		linux := chains(map[int][]int{56399: {644, 15259, 56399}, 56405: {56404, 56405}})
		got := treeNodes(ssh, procs, map[int]int{3896: 56399, 29764: 56405}, linux)
		want := []int{-56244, -48512, -17080, -33416, -inner, 644, 15259, 56399, -3896, -39164, 56404, 56405, -29764}
		if !slices.Equal(pids(got), want) {
			t.Errorf("%v (ほしいのは %v)", pids(got), want)
		}
	})
	t.Run("使い回された親の PID で止まる", func(t *testing.T) {
		// 親が先に終わって PID が再利用されると、「親」の方が後から起動していることになる
		ssh := winProc{800, 700, "ssh.exe", "ssh.exe -V", base}
		got := treeNodes(ssh, tab(winProc{700, inner, "notepad.exe", "notepad.exe", base + 10_000}, ssh), nil, chains(nil))
		if !slices.Equal(pids(got), []int{-700, -800}) || got[0].label != "(親は終了済み)" {
			t.Errorf("%v", got)
		}
	})
}

func TestRender(t *testing.T) {
	got := render([]node{
		{windows: true, pid: 1, label: "wsl.exe"},
		{pid: 2, label: "/init"},
		{pid: 3, label: "ssh.exe -V", note: []string{"cwd /tmp"}},
		{windows: true, pid: 4, label: "ssh.exe -V"},
	})
	want := []string{
		"[Windows] 1 wsl.exe",
		"[Linux  ] └─ 2 /init  <== WSL interop",
		"[Linux  ]   └─ 3 ssh.exe -V",
		"[Linux  ]        cwd /tmp",
		"[Windows]     └─ 4 ssh.exe -V  <== WSL interop",
	}
	if !slices.Equal(got, want) {
		t.Errorf("%s", strings.Join(got, "\n"))
	}
	long := strings.Repeat("x", 500)
	if got := render([]node{{windows: true, pid: 1, label: long}}); got[0] != "[Windows] 1 "+long {
		t.Errorf("長い見出しを切った: %q", got)
	}
}

func TestText(t *testing.T) {
	for _, c := range []struct {
		name, got, want string
	}{
		{"空白のある引数は引用する", joinArgv([]string{"zsh", "-c", "echo a b", "it's", ""}), `zsh -c 'echo a b' 'it'"'"'s' ''`},
		{"ふつうの引数はそのまま", joinArgv([]string{"git", "ls-remote", "ssh://x@192.0.2.1/r.git"}), "git ls-remote ssh://x@192.0.2.1/r.git"},
		{"偽の行と端末の操作", safe("ssh.exe x\n[Windows] 999 fake\x1b[1A"), `ssh.exe x\x0a[Windows] 999 fake\x1b[1A`},
		{"C1 と行の区切り", safe("a\u0085b\u009bc\u2028d\u2029e日本"), `a\x85b\x9bc\u2028d\u2029e日本`},
		{"途中で切れた字", decode([]byte("a\xe3\x81b\xe3\x81\x82")), "a\ufffdbあ"},
		{"字の頭にならないバイト", decode([]byte("\xff\xfe\x80")), "\ufffd\ufffd\ufffd"},
		{"サロゲートと短く書ける字", decode([]byte("\xed\xa0\x80\xf0\x80\x80\x80")), strings.Repeat("\ufffd", 7)},
		{"正しい U+FFFD", decode([]byte("\ufffd")), "\ufffd"},
	} {
		if c.got != c.want {
			t.Errorf("%s: %q (ほしいのは %q)", c.name, c.got, c.want)
		}
	}
}

func TestParseWindows(t *testing.T) {
	got := parseWindows("\ufeff" + `{"self": 5, "procs": [{"pid": 5, "ppid": 1, "name": "powershell.exe", "cmd": "", "t": 1},
		{"pid": 6, "ppid": 1, "name": "ssh.exe", "cmd": "ssh.exe -V", "t": 2}, {"pid": 7}, {"pid": 8, "ppid": 1, "name": "ssh.exe", "cmd": null, "t": 2}]}`)
	want := table(winProc{6, 1, "ssh.exe", "ssh.exe -V", 2}, winProc{8, 1, "ssh.exe", "", 2})
	if !maps.Equal(got, want) {
		t.Errorf("%v", got)
	}
	if got := parseWindows("#< CLIXML\n<Objs>"); len(got) != 0 {
		t.Errorf("JSON でないものを読んだ: %v", got)
	}
	if got := encodedCommand("aあ"); got != "YQBCMA==" {
		t.Errorf("encodedCommand: %q", got)
	}
}

// nixFile は、repo の checkout の nix/ の中のファイル。Nix の build の sandbox にはこの package しか無いので飛ばす。
func nixFile(t *testing.T, rel string) string {
	t.Helper()
	nix := filepath.Join("..", "..")
	if _, err := os.Stat(filepath.Join(nix, "flake.nix")); err != nil {
		t.Skip("repo の checkout の中でだけ比べる")
	}
	raw, err := os.ReadFile(filepath.Join(nix, filepath.FromSlash(rel)))
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

func TestSameNamesAsTheTracer(t *testing.T) {
	tracer := nixFile(t, "pkgs/pjp-exe-exec-trace/exe_exec_trace.py")
	if want := `AGENT = re.compile(r"^(` + agentNames + `)\.exe$", re.I)`; !strings.Contains(tracer, want) {
		t.Errorf("トレーサに %s が無い", want)
	}
	line := regexp.MustCompile(`(?m)^ENV_KEYS = \((.*)\)$`).FindStringSubmatch(tracer)
	if line == nil {
		t.Fatal("トレーサに ENV_KEYS が無い")
	}
	if want := `"` + strings.Join(envKeys, `", "`) + `"`; line[1] != want {
		t.Errorf("ENV_KEYS が違う: %s (ここは %s)", line[1], want)
	}
}
