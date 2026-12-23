// pjp-who-is-asking は、1Password の SSH 鍵の承認ダイアログが出ている間に実行し、要求元のプロセスを Windows と Linux をまたいだ 1 本の木で
// たどる。
//
// WSL の ssh は Windows の ssh.exe を interop で起動する。承認を待つ間 ssh.exe は agent の応答を待って止まっているので、Linux 側には
// comm=ssh.exe の代理プロセス (実体は /init) が、Windows 側には ssh.exe 本体が残っている。
//
// 木のつなぎ方:
//
//   - Windows で親が「セッションを持つ wsl.exe」のプロセス (interop の子) は、Linux 側の代理プロセスと対になる。exe 名が同じもののうち、
//     引数が一致し起動時刻が近いものを選ぶ
//   - 代理プロセスの Linux 側の祖先は、そのセッションの /init で終わる。その /init を持つのが、対になった Windows プロセスの親の wsl.exe
//   - wsl.exe は起動すると同じ引数で自分をもう 1 つ起動し、内側がセッションを持つ
//
// wsl.exe や cmd.exe を踏み台にした要求も、対を繰り返したどると元の呼び出し元まで届く。親が先に終了した要求は、Linux 側の祖先がセッションの
// /init で途切れる (env を手掛かりに出す)。経緯は dotfiles-private の docs/adr/012_wsl_exe_exec_trace_service_20260930T153253JST/README.md。
//
// ただし、ダイアログに気付いた時点で要求元が既に終わっていることがある (Claude Code の GitHub SSH の確かめは 3 秒で kill されるが、
// ダイアログは約 60 秒残る)。そのため、exe-exec-trace が journald に残した直近の記録からも木を出し、いま動いている木より先に出す。経緯は
// dotfiles-private の docs/adr/020_who_is_asking_recent_journal_20261017T110906JST/README.md。
package main

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"slices"
	"strconv"
	"strings"
	"time"
)

const (
	program = "pjp-who-is-asking"
	usage   = "usage: pjp-who-is-asking [-h] [--no-windows] [--recent SEC]\n"
	help    = usage + `
1Password の承認ダイアログが出たときに、直近の要求 (exe-exec-trace の記録) と、いま動いている要求元を Windows と
Linux をまたいだ木で出す

options:
  -h, --help    show this help message and exit
  --no-windows  Windows 側 (powershell.exe で 1〜2 秒かかる) を省き、Linux 側の木だけ出す
  --recent SEC  exe-exec-trace の記録を何秒遡って出すか (既定 180。0 なら記録を読まない)
`

	recentDefault = 180 // 遡る秒数の既定。1Password のダイアログは約 60 秒で時間切れになる
	sinceSlack    = 5   // journald の時刻と記録の時刻は数 ms ずれるので、journalctl には多めに遡らせる
)

// result は外のコマンドの結果。起こせない・時間切れなら err。
type result struct {
	code           int
	stdout, stderr string
	err            error
}

// runner は外のコマンドを dir で起こして待つ。stdin は渡さない。
type runner func(timeout time.Duration, dir, name string, args ...string) result

func runCommand(timeout time.Duration, dir, name string, args ...string) result {
	ctx, cancel := context.WithTimeout(context.Background(), timeout)
	defer cancel()
	cmd := exec.CommandContext(ctx, name, args...)
	cmd.Dir = dir
	cmd.WaitDelay = time.Second
	var stdout, stderr bytes.Buffer
	cmd.Stdout, cmd.Stderr = &stdout, &stderr
	err := cmd.Run()
	if ctx.Err() != nil {
		return result{err: context.DeadlineExceeded}
	}
	res := result{stdout: decode(stdout.Bytes()), stderr: decode(stderr.Bytes())}
	var exit *exec.ExitError
	if errors.As(err, &exit) {
		res.code = exit.ExitCode()
	} else {
		res.err = err
	}
	return res
}

type app struct {
	now  float64 // 起こした時刻 (epoch 秒)
	proc *procFS
	run  runner
	out  io.Writer
}

func (a *app) print(lines ...string) error {
	_, err := fmt.Fprintln(a.out, strings.Join(lines, "\n"))
	return err
}

// clock は、時刻 (epoch ms) をこのマシンの時刻帯で書く。分からなければ ?。
func clock(ms int64) string {
	if ms == 0 {
		return "?"
	}
	return time.UnixMilli(ms).Format("15:04:05.000")
}

func (a *app) ago(ms int64) string {
	if ms == 0 {
		return "?"
	}
	return fmt.Sprintf("%.0f 秒前", max(a.now-float64(ms)/1000, 0))
}

// unitState は exe-exec-trace の unit の LoadState と ActiveState。systemctl が無い・失敗したら空。
func (a *app) unitState() (load, active string) {
	r := a.run(10*time.Second, "", "systemctl", "show", "--property=LoadState,ActiveState", traceUnit)
	if r.err != nil || r.code != 0 {
		return "", ""
	}
	return parseUnitState(r.stdout)
}

// readJournal は、exe-exec-trace の記録のうち since (epoch 秒) 以降の行と、読めなかったときに出す 1 行 (読めたら空)。
//
// journalctl は system のもの (PATH) を使う。記録の形式が system の journald と揃っている方が確実なため。-q は付けない (system の記録を
// 読めないときの Hint を stderr で見る)。
func (a *app) readJournal(since int64) (lines []string, message string) {
	const timeout = 20 * time.Second
	r := a.run(timeout, "", "journalctl", "-u", traceUnit, "--since", fmt.Sprintf("@%d", since), "-o", "cat", "--no-pager")
	switch {
	case errors.Is(r.err, exec.ErrNotFound):
		return nil, noJournalctl
	case errors.Is(r.err, context.DeadlineExceeded):
		return nil, fmt.Sprintf("(記録を読めなかった: %.0f 秒で返らなかった)", timeout.Seconds())
	case r.err != nil:
		return nil, fmt.Sprintf("(記録を読めなかった: %v)", r.err)
	}
	if message := journalctlMessage(r.code, r.stderr); message != "" {
		return nil, message
	}
	// 記録は 1 行 1 件で、argv やコマンドラインの U+2028・U+0085 は生のまま入る。\n だけで割る
	return strings.Split(r.stdout, "\n"), ""
}

// journalLines は記録の節の行 (見出しから、最後の空行まで)。unit の状態を見て、journal を読み、記録ごとに木を出す。
func (a *app) journalLines(recent int) []string {
	out := []string{fmt.Sprintf("## 直近 %sに起動された要求 (exe-exec-trace の記録、古い順)", formatWindow(recent))}
	load, active := a.unitState()
	if load == "not-found" {
		return append(out, notInstalled, "")
	}
	lines, message := a.readJournal(int64(a.now - float64(recent+sinceSlack)))
	if message != "" {
		return append(out, safe(message), "")
	}
	alive := func(r record) bool { return r.thisDistro() && r.isStub(a.proc.argv(r.pid), a.proc.start(r.pid)) }
	out = append(out, a.journalBody(parseRecords(lines, int64(a.now*1000)-int64(recent)*1000), alive, recent)...)
	if active != "" && active != "active" {
		out = append(out, safe(fmt.Sprintf("(exe-exec-trace が動いていない (ActiveState=%s)。止まっている間の要求は記録に無い)", active)))
	}
	if out[len(out)-1] != "" {
		out = append(out, "")
	}
	return out
}

// windowsProcs は Windows のプロセスの表と、取れなかったときに出す文 (取れたら空)。
func (a *app) windowsProcs() (procTable, string) {
	// /mnt/c から起動しないと、cwd の UNC 変換の警告が出ることがある
	r := a.run(60*time.Second, "/mnt/c", "powershell.exe", "-NoProfile", "-NonInteractive", "-EncodedCommand", encodedCommand(listProcs))
	if errors.Is(r.err, context.DeadlineExceeded) {
		return nil, "(Windows 側を取れなかった: powershell.exe が 60 秒で返らなかった)\n"
	}
	if r.err != nil {
		return nil, fmt.Sprintf("(Windows 側を取れなかった: %v)\n", r.err)
	}
	procs := parseWindows(r.stdout)
	if len(procs) == 0 {
		return nil, "(Windows 側を取れなかった: powershell.exe の出力を読めない)\n"
	}
	return procs, ""
}

// linuxReport は、いま動いている .exe の木 (Linux 側だけ)。
func (a *app) linuxReport(stubs []stub) error {
	lines := []string{"## いま動いている .exe (Linux 側だけ)"}
	if len(stubs) == 0 {
		lines = append(lines, "(none: 動いている .exe は無い)")
	}
	for _, s := range stubs {
		mark := ""
		if !agentExe.MatchString(s.name) {
			mark = trampolineTag
		}
		lines = append(lines, fmt.Sprintf("== %s  Linux pid %d%s", s.name, s.pid, mark))
		lines = append(lines, render(a.linuxNodes(s.pid))...)
		lines = append(lines, "")
	}
	return a.print(lines...)
}

// windowsReport は、いま動いている ssh.exe などの木 (Windows と Linux)。
func (a *app) windowsReport(stubs []stub) error {
	// 見出しは powershell.exe を待つ前に出す (取れなかったときの知らせが見出しの下に来るように)
	if err := a.print("## いま動いている ssh.exe など (Windows と Linux の木)"); err != nil {
		return err
	}
	procs, message := a.windowsProcs()
	if message != "" {
		if err := a.print(message); err != nil {
			return err
		}
	}
	pair := pairUp(procs, stubs)
	var targets []winProc
	for _, p := range procs {
		if agentExe.MatchString(p.name) {
			targets = append(targets, p)
		}
	}
	sortProcs(targets)

	var lines []string
	if len(targets) == 0 {
		lines = append(lines, "(none: いま動いている ssh.exe などは無い)", "")
	}
	shown := map[int]bool{}
	for _, t := range targets {
		nodes := treeNodes(t, procs, pair, a.linuxNodes)
		for _, n := range nodes {
			if !n.windows {
				shown[n.pid] = true
			}
		}
		lines = append(lines, fmt.Sprintf("== %s  Windows pid %d  起動 %s (%s)", t.name, t.pid, clock(t.start), a.ago(t.start)))
		lines = append(lines, render(nodes)...)
		lines = append(lines, "")
	}
	// Windows 側の起動がまだ・対が取れなかった agent 系の代理プロセス
	for _, s := range stubs {
		if !shown[s.pid] && agentExe.MatchString(s.name) {
			lines = append(lines, fmt.Sprintf("== %s  Linux pid %d  (Windows 側の対が見つからない)", s.name, s.pid))
			lines = append(lines, render(a.linuxNodes(s.pid))...)
			lines = append(lines, "")
		}
	}
	if len(targets) > 1 {
		lines = append(lines, "承認待ちの要求は、たいてい起動が一番新しいもの (長く続いている ssh.exe は接続中のセッションのことがある)")
	}
	return a.print(lines...)
}

type options struct {
	help      bool
	noWindows bool
	recent    int
}

// parseArgs は引数を読む。長い名前は、ほかと紛れない所まで縮めてよい。
func parseArgs(args []string) (options, error) {
	opts := options{recent: recentDefault}
	var unknown []string
	for i := 0; i < len(args); i++ {
		name, value, hasValue := strings.Cut(args[i], "=")
		full := slices.IndexFunc([]string{"--help", "--no-windows", "--recent"}, func(o string) bool {
			return len(name) > len("--") && strings.HasPrefix(o, name)
		})
		switch {
		case args[i] == "-h" || full == 0 && !hasValue:
			opts.help = true
			return opts, nil
		case full == 1 && !hasValue:
			opts.noWindows = true
		case full == 2:
			if !hasValue {
				if i++; i == len(args) {
					return opts, errors.New("argument --recent: expected one argument")
				}
				value = args[i]
			}
			n, err := strconv.Atoi(value)
			if err != nil || n < 0 {
				return opts, fmt.Errorf("argument --recent: 0 以上の整数で渡す: '%s'", value)
			}
			opts.recent = n
		default:
			unknown = append(unknown, args[i])
		}
	}
	if len(unknown) > 0 {
		return opts, fmt.Errorf("unrecognized arguments: %s", strings.Join(unknown, " "))
	}
	return opts, nil
}

func (a *app) report(opts options) error {
	if opts.recent > 0 {
		// 記録の節は Windows 側 (powershell.exe で 1〜2 秒) を待たずに出せるので、先に出す
		if err := a.print(a.journalLines(opts.recent)...); err != nil {
			return err
		}
	}
	stubs, err := a.proc.stubs()
	if err != nil {
		return err
	}
	if opts.noWindows {
		return a.linuxReport(stubs)
	}
	return a.windowsReport(stubs)
}

func main() {
	opts, err := parseArgs(os.Args[1:])
	if err != nil {
		fmt.Fprintf(os.Stderr, "%s%s: error: %v\n", usage, program, err)
		os.Exit(2)
	}
	if opts.help {
		fmt.Print(help)
		return
	}
	now := float64(time.Now().UnixMicro()) / 1e6
	proc, err := openProc("/proc", now)
	if err == nil {
		a := &app{now: now, proc: proc, run: runCommand, out: os.Stdout}
		err = a.report(opts)
	}
	if err != nil {
		fmt.Fprintf(os.Stderr, "%s: %v\n", program, err)
		os.Exit(1)
	}
}
