// pjp-worktree-remove: 今の space の端末を全部止め、終わるのを待ってから space を閉じて worktree を消す小窓。prefix の小窓 (pjp-prefix) の d が、
// 開く前の space を props の space に入れて開く。keys.json の global の Ctrl+Q (mod.open:pjp-worktree-remove) や palette から開くと、focus のある
// space (形は mod.json の overlay。window・560×440 で、d と同じ)。
//
// なぜ: herdr-app 0.1.16 の同梱の mod worktree の Remove worktree は、space.close を打ってすぐ git worktree remove を打つ。space.close (run) は端末が
// 終わるのを待たないので、Windows では shell や agent がまだ worktree のフォルダを今のフォルダにしている間に git が消しに行き、
// 「failed to delete '…': Permission denied」で落ちる (git は中身と登録を消してから落ちるので、空のフォルダだけが残る)。ここでは端末が終わった
// (hc の state が finished) のを確かめてから消す。
//
// 流れ (1〜4 は小窓の進み具合の行):
//   確かめ  space の名前・消す worktree (space の最初の端末の今のフォルダの git の top。同梱の mod と同じ引き方)・branch・止める端末の一覧・
//           止める Claude Code の裏セッションの一覧・警告を出す。
//           警告は、未 commit の変更と、どこにも push していない submodule の commit (同梱の mod と同じ判定)・作業中か答え待ちのエージェント
//           (端末・Claude Code の裏セッション)・ほかの space の端末も止めること。linked worktree でない (main の checkout・git の外)・
//           git worktree lock がある・端末の住所の machine が space と合わないときは、わけを出して進めない。Enter (か「止めて消す」) で進む。
//           開いてから未 commit の変更・submodule・Claude Code の裏セッションが増えていたら、もう一度 Enter を求める (同梱の mod と同じ)。Enter の守りは 2 つ (どちらもボタンには効かない):
//           - 開いてからキー (typedKey。字と、Ctrl・Alt・Win を足したキー) が 1 つでも届いた小窓では、Enter で進めない (やり直しも)。prefix の小窓の d や
//             Ctrl+Q の後に、端末へ打つつもりのキーを打ち続けて Enter まで押しても消さないため。進めるのはボタン (マウスで押す) か、Esc で閉じて
//             開き直した小窓の Enter
//           - 開いてから QUIET_MS の間の Enter は受けず、受けなかった Enter からも QUIET_MS を数え直す。Ctrl+Q を押し違えた直後の Enter と、続けて
//             押す Enter で消さないため。小窓を見てから間を置いて押せば進む
//           受けなかったわけは notice に出す。わざと消す Ctrl+K → d → Enter と Ctrl+Q → Enter は、確かめの小窓に Enter しか届かないので、開いて
//           QUIET_MS が過ぎていれば進む
//   1. 端末・裏セッションを止める  (a) space の全タブのペインの端末と、label herdr.space がその space の生きた端末 (ペインの無いもの)。(b) 同じ machine の生きた
//           端末のうち、フォルダが worktree の中のもの (ほかの space のペインは今のフォルダ、ペインの無い端末 (hc run の手伝いなど) は起こしたフォルダか
//           今のフォルダで見る。Windows では消すのを止めるので止める。一覧では分け、ほかの space のものは警告にも出す)。(c) 同じ machine の $HOME/.claude*
//           のうち daemon/roster.json に worktree 配下の cwd を持つ生きた worker があるアカウントの Claude Code 裏セッション (background。休止中の daemon を
//           起こさないよう、roster.json に該当の cwd と生きたプロセスがあるときだけ claude agents --json を呼ぶ)。端末には hc kill、裏セッションには
//           CLAUDE_CONFIG_DIR を指定して claude stop <id> を並べて打ち (会話履歴は残り再開できる。他 worktree や daemon 本体は止めない)、全部が終わる
//           (hc get が finished/not_found、裏セッションは PID 終了かつ roster.json / claude agents から消える) まで待つ。STOP_LIMIT_MS を超えたら、
//           space と worktree に触らずに止まり、残った端末・裏セッションを出す
//   2. space を閉じる  space.close (confirmed)。端末が全部終わると herdr-app が space を閉じていることがあるので、残っているときだけ打つ
//   3. worktree を消す  git worktree remove (--force は同梱の mod と同じく、未 commit の変更か submodule があるときだけ)。git の登録が残ったまま落ちる
//           うちは、REMOVE_WAITS の間を置いてやり直す (git の文は locale で訳されるので、やり直しても変わらないと分かる英語の文のときだけ止める)
//   4. 残ったフォルダを消す  git は消せなくても登録を消すので、フォルダだけが残ったら、中身が空のフォルダだけを消す (空のサブフォルダは下から消す)。
//           ファイルか symlink・junction が残っている・フォルダそのものがリンクなら消さずに知らせる。消せないうちは RMDIR_WAITS の間を置いてやり直す。
//           Windows の powershell.exe は先頭で BOM 無し UTF-8 ([Console]::OutputEncoding と $OutputEncoding) に揃える。Windows では初めの失敗と最後の
//           試行の後に、自ユーザーのプロセスの CWD を調べて worktree 配下を握るプロセスを見る (親の PID と、herdr-core・hc のコマンドラインも読む)。
//           hc の core の一族 (coreFamily: herdr-core の serve・hold・connect と、core が起こした machine のつなぎ) が握っていれば、待っても
//           止まらない (core は自動で起きるとき起こした hc の今のフォルダを受け継ぎ、hold は core を起こし直しても残る。win/README.md の
//           「hc の core の今のフォルダ」) ので、やり直さずに打ち切り、✗ でなく「空のフォルダが残った」の警告にして、フォルダを控える
//           (LEFTOVERS_FILE)。ほかのプロセスだけなら最後まで待ち、名前 (PID) をエラー文に添える。git worktree prune は打たない
//           (登録はもう消えている。prune は repo の全部の worktree に効き、外付けの drive などで見えない別の worktree の登録まで消す)
//   済んだ・止まったは notify で出す。branch は消さない (同梱の Remove と同じ)
//
// 控えた空のフォルダ: 小窓を開くたびに裏で見て (sweepLeftovers)、控えの repo の worktree の登録に無く、フォルダそのものがリンクでなく、中身が
// 空のフォルダだけなら消して控えから外す。消せない (まだ握られている・machine に届かない) ものは控えたまま。登録に戻った・リンクや中身が
// できたものは、触らずに控えから外す (もう小窓が残したフォルダでない)。空なら .git も無く、どの repo の worktree としても使えない
//
// 小窓は window (kind: "window") で開く。仕事 (hc・exec・sleep) はこの小窓の copy の task で流れ、copy を閉じると owner: null の task も一緒に
// 打ち切られる (gpui-kit の scheduler は task を copy の寿命 (application generation) に結び、閉じると全部を止める)。dialog は Esc を herdr-app が
// 先に取って閉じるが、window は Esc が mod に届き、外を押しても閉じないので、流している間は Esc を受けずに最後まで流す。それでも閉じたら (layout の
// 切り替え・mod.open の 2 回目・herdr-app を閉じる)、close() が「途中で止まった」を通知する。済めば小窓は自分で閉じる。小窓に focus がある間の
// Ctrl+Q は、keys.json の section mod:pjp-worktree-remove が pjp-worktree-remove.again (nextCommand の "again") にし、Esc と同じに扱う (流して
// いる間は閉じない)。section が無いと、global の Ctrl+Q (mod.open の 2 回目) が小窓を閉じ、流している仕事を打ち切る。focus が小窓の外 (端末を
// 押した後など) にあると、Ctrl+Q は global のまま小窓を閉じる。
// 同じ space の仕事は 1 つだけ (JOBS)。開き直した小窓は流れている仕事の進み具合を出し (Esc で閉じても仕事は止まらない)、止まった仕事は小窓の
// Enter でやり直せる。machine の space (WSL・SSH の先) でも同じに動く: git とフォルダの片付けはその machine で (exec の on)、端末は machine/t7 の
// 住所で止める。
//
// 配る: dotfiles の runner の herdr-app-mods。win/README.md の「herdr-app のキー」。経緯は dotfiles-private の ADR 100
// (docs/adr/100_win_herdr_app_prefix_worktree_remove_*)・ADR 149 (PowerShell UTF-8・Claude Code 裏セッション停止・CWD 保持プロセス案内)・
// ADR 156 (hc の core の一族が握る空のフォルダの警告と控え)。

import { View, div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import {
  run,
  props,
  closeOverlay,
  notify,
  theme,
  spaces,
  panes,
  terminals,
  focused,
  exec,
  hc,
  home,
  appHome,
  readTextFile,
  writeTextFile,
  checking,
  nextCommand,
} from "herdr";

// 端末が終わるのを待つ上限 (hc kill を打ってから)。hc kill は hangup から始めて段を上げる (hc 0.1.21 の Linux の試しでは、hangup も TERM も無視する
// program も約 1 秒で SIGKILL まで上げて終わらせ、kill は終わるまで返らなかった)。Claude Code の後始末と machine の遅れのぶんを見込む
const STOP_LIMIT_MS = 60_000;
// 端末が終わったか・仕事の進み具合を見る間
const POLL_MS = 500;
// 開いてから Enter を受けない長さ。受けなかった Enter からも、この長さを数え直す (Ctrl+Q を押し違えた直後の Enter と、続けて押す Enter で消さない)
const QUIET_MS = 1000;
// hc の 1 回の呼び出しを待つ上限 (hc() には時間切れの引数が無い。超えたら答えを待たずに次へ進む)
const HC_LIMIT_MS = 10_000;
// space を閉じてから git を打つまでの間 (herdr-app が space のペインの mod と、フォルダの見張りを放すのを待つ)
const SETTLE_MS = 1000;
// git worktree remove が git の登録を残したまま落ちたときに、やり直す前に待つ長さ。この数 + 1 回まで打つ
const REMOVE_WAITS = [1000, 2000, 3000, 5000];
// git の登録が消えて残ったフォルダを消すのを、やり直す前に待つ長さ。この数 + 1 回まで打つ
const RMDIR_WAITS = [1000, 2000, 3000];
// やり直しても変わらない git の失敗 (英語の文のときだけ分かる。訳された文はやり直す)
const LASTING = /locked working tree|contains modified or untracked files|is a main working tree|is not a working tree|validation failed/i;
// Claude Code の裏セッション ID として安全に CLI へ渡せる字 (先頭ハイフン・空白・引用符などを弾く)
const SAFE_BG_ID = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;
// Claude Code の裏セッション・CWD 調査の 1 回の exec の時間切れ
const BG_EXEC_LIMIT_MS = 15_000;
const CWD_HOLDERS_LIMIT_MS = 10_000;
// 控えた空のフォルダの置き場 (herdr-app の home の直下。mod のフォルダに書くと herdr-app が mod を読み直し、流れている仕事が消える)と、控えの数の上限
// (古いものから捨てる)。形は { "leftovers": [{ "path", "main" (git の登録を確かめる repo), "machine" (null はこのマシン), "at" }] }
export const LEFTOVERS_FILE = "pjp-worktree-remove.leftovers.json";
const LEFTOVERS_MAX = 50;
// 控えたフォルダの登録を確かめる git の時間切れ
const LEFTOVER_GIT_LIMIT_MS = 30_000;
// core の一族がフォルダを握るわけと手を書いた所 (文に出す)
const README_CWD = "win/README.md の「hc の core の今のフォルダ」";
// Windows PowerShell 5.1 (powershell.exe) は GUI アプリからコンソール無しで起動すると [Console]::OutputEncoding が CP932 に、
// $OutputEncoding が ASCII になり、herdr-app の exec() (UTF-8) で読むと日本語エラーや JSON が文字化けする。先頭で BOM 無し UTF-8 に揃える
export const PS_UTF8 = "$utf8 = [System.Text.UTF8Encoding]::new($false); try { [Console]::OutputEncoding = $utf8 } catch {}; $OutputEncoding = $utf8";
// 任意の文字列を PowerShell の code point の並びで組み立てる式 (引用符・$・改行・非 ASCII の影響を受けない)
export const psStr = (s) => `-join (@(${Array.from(String(s)).map((c) => c.codePointAt(0)).join(",")}) | ForEach-Object { [char]::ConvertFromUtf32($_) })`;
// Windows で自ユーザーのプロセスの CWD・コマンドライン・親の PID を PEB と PROCESS_BASIC_INFORMATION から読む C# 5 定義 (PowerShell 5.1 の Add-Type は
// C# 5 まで)。フォルダを消せなかったときだけ呼ぶ。Get は CWD (RTL_USER_PROCESS_PARAMETERS の CurrentDirectory.DosPath: 64 bit は +0x38、WOW64 の 32 bit
// は +0x24)、Cmd はコマンドライン (CommandLine: +0x70・+0x40)、Parent は InheritedFromUniqueProcessId (読めなければ -1)。64-bit / WOW64 (32-bit)
// 両対応、管理者権限不要。1 行につないで単引用符の中に入れるので、単引用符と // のコメントを含めない
const WIN_CWD_CS = [
  "using System;",
  "using System.Runtime.InteropServices;",
  "using System.Text;",
  "public static class PjpWinCwd {",
  "  [StructLayout(LayoutKind.Sequential)] private struct PBI { public IntPtr R1, Peb, R2, R3, Pid, Inherited; }",
  '  [DllImport("kernel32.dll", SetLastError = true)] private static extern IntPtr OpenProcess(uint access, bool inherit, int pid);',
  '  [DllImport("kernel32.dll", SetLastError = true)] private static extern bool ReadProcessMemory(IntPtr h, IntPtr addr, byte[] buf, int size, out IntPtr read);',
  '  [DllImport("kernel32.dll", SetLastError = true)] private static extern bool CloseHandle(IntPtr h);',
  '  [DllImport("ntdll.dll")] private static extern int NtQueryInformationProcess(IntPtr h, int cls, ref PBI info, int len, out int ret);',
  '  [DllImport("ntdll.dll")] private static extern int NtQueryInformationProcess(IntPtr h, int cls, out IntPtr info, int len, out int ret);',
  "  private static bool Read(IntPtr h, long addr, byte[] buf) {",
  "    if (addr <= 0) return false;",
  "    IntPtr r;",
  "    return ReadProcessMemory(h, new IntPtr(addr), buf, buf.Length, out r) && r.ToInt64() == buf.Length;",
  "  }",
  "  public static string Get(int pid) { return Str(pid, 0x38, 0x24); }",
  "  public static string Cmd(int pid) { return Str(pid, 0x70, 0x40); }",
  "  public static int Parent(int pid) {",
  "    IntPtr h = OpenProcess(0x1000u, false, pid);",
  "    if (h == IntPtr.Zero) return -1;",
  "    try {",
  "      int ret;",
  "      PBI pbi = new PBI();",
  "      if (NtQueryInformationProcess(h, 0, ref pbi, Marshal.SizeOf(typeof(PBI)), out ret) != 0) return -1;",
  "      long p = pbi.Inherited.ToInt64();",
  "      return p > 0 && p <= int.MaxValue ? (int)p : -1;",
  "    } finally { CloseHandle(h); }",
  "  }",
  "  private static string Str(int pid, int off64, int off32) {",
  "    if (IntPtr.Size != 8) return null;",
  "    IntPtr h = OpenProcess(0x1010u, false, pid);",
  "    if (h == IntPtr.Zero) return null;",
  "    try {",
  "      int ret;",
  "      IntPtr peb32;",
  "      if (NtQueryInformationProcess(h, 26, out peb32, 8, out ret) == 0 && peb32 != IntPtr.Zero) {",
  "        byte[] b4 = new byte[4];",
  "        if (!Read(h, peb32.ToInt64() + 0x10, b4)) return null;",
  "        long pp = (long)BitConverter.ToUInt32(b4, 0);",
  "        byte[] u = new byte[8];",
  "        if (!Read(h, pp + off32, u)) return null;",
  "        int len = BitConverter.ToUInt16(u, 0);",
  "        long buf = (long)BitConverter.ToUInt32(u, 4);",
  "        if (len <= 0 || len > 65534 || (len & 1) != 0 || buf == 0) return null;",
  "        byte[] s = new byte[len];",
  "        if (!Read(h, buf, s)) return null;",
  "        return Encoding.Unicode.GetString(s);",
  "      }",
  "      PBI pbi = new PBI();",
  "      if (NtQueryInformationProcess(h, 0, ref pbi, Marshal.SizeOf(typeof(PBI)), out ret) != 0 || pbi.Peb == IntPtr.Zero) return null;",
  "      byte[] b8 = new byte[8];",
  "      if (!Read(h, pbi.Peb.ToInt64() + 0x20, b8)) return null;",
  "      long pp64 = BitConverter.ToInt64(b8, 0);",
  "      byte[] u64 = new byte[16];",
  "      if (!Read(h, pp64 + off64, u64)) return null;",
  "      int len64 = BitConverter.ToUInt16(u64, 0);",
  "      long buf64 = BitConverter.ToInt64(u64, 8);",
  "      if (len64 <= 0 || len64 > 65534 || (len64 & 1) != 0 || buf64 == 0) return null;",
  "      byte[] s64 = new byte[len64];",
  "      if (!Read(h, buf64, s64)) return null;",
  "      return Encoding.Unicode.GetString(s64);",
  "    } finally { CloseHandle(h); }",
  "  }",
  "}",
].join(" ");
const SPINNER = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
// 進み具合の行の順 (job.phase)
const PHASES = ["stop", "close", "remove", "cleanup", "done"];
const PHASE_NAMES = { stop: "端末を止める", close: "space を閉じる", remove: "worktree を消す", cleanup: "残ったフォルダを消す", done: "済んだ" };

// 流れている仕事 (space の id → 仕事)。module の値は、同じ版のこの mod の写しのあいだで共有される (同じ space を 2 回流さず、開き直した小窓が
// 進み具合を出す)。herdr-app を上げ直す・mod を読み直すと、仕事ごと消える (通知も出ない)
const JOBS = new Map();

// パスを比べる形: Windows の拡張パス接頭辞 (\\?\) を外し、\ を / に、末尾の / を外す。ドライブ文字のある Windows のパスは大文字小文字を見ない
// (git は C:/Users/x、herdr-app は C:\Users\x と書く)
export const norm = (p) => String(p ?? "").replace(/^\\\\\?\\/, "").replace(/^\/\/\?\//, "").replace(/\\/g, "/").replace(/\/+$/, "");
export const isWin = (p) => /^[A-Za-z]:(\/|$)/.test(norm(p));
export const pathKey = (p) => (isWin(p) ? norm(p).toLowerCase() : norm(p));
// p が dir か、その中か。dir が根 (/・C:/) なら、根そのものだけ (何でも中に入れない)
export const inside = (p, dir) => {
  if (!p || !dir) return false;
  const [a, d] = [pathKey(p), pathKey(dir)];
  if (d === "" || /^[a-z]:$/.test(d)) return a === d;
  return a === d || a.startsWith(`${d}/`);
};
// home を ~ に (出すだけ)
const tilde = (p, h) => {
  const n = norm(p);
  if (!h || !n) return n;
  return inside(n, h) ? `~${n.slice(norm(h).length)}` : n;
};
// 端末の住所の machine (machine/t7 → machine、t7 → null)
const machineOf = (addr) => {
  const s = String(addr ?? "");
  return s.includes("/") ? s.slice(0, s.indexOf("/")) : null;
};
// machine の中での id (machine/sp… → sp…)。label herdr.space はこの形 (herdr-app の AGENTS.md)
const localId = (id) => String(id).slice(String(id).indexOf("/") + 1);
// 出力の末尾の n 行を 1 行に (git は最後の行に fatal を書く)
const lines = (s, n = 2) =>
  String(s ?? "")
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean)
    .slice(-n)
    .join(" / ");
const errText = (e) => String(e?.message ?? e);
const json = (text) => {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
};
const stateOf = (stdout) => json(stdout)?.state ?? null;
// hc の失敗の文 (hc は {error: {kind, message, hint}} を stderr に書く)
const hcError = (r) => json(r.stderr)?.error?.message ?? (lines(r.stderr || r.stdout, 1) || `終了コード ${r.code}`);

async function git(cwd, args, on, timeout) {
  const r = await exec("git", args, { cwd, on, ...(timeout === undefined ? {} : { timeout }) });
  return { ok: r.code === 0, out: (r.stdout ?? "").trim(), err: (r.stderr || r.stdout || "").trim() };
}

// git worktree list --porcelain の塊 ({ path, branch, locked })。先頭が main の checkout
function parseWorktrees(out) {
  return out
    .split(/\r?\n\r?\n+/)
    .map((block) => {
      const ls = block.split(/\r?\n/);
      const path = ls.find((l) => l.startsWith("worktree "))?.slice(9);
      if (!path) return null;
      const branch = ls.find((l) => l.startsWith("branch "))?.slice(7).replace(/^refs\/heads\//, "") ?? null;
      return { path, branch, locked: ls.some((l) => l === "locked" || l.startsWith("locked ")) };
    })
    .filter(Boolean);
}

// checkout の submodule の repo (入れ子も、取り出していないものも): { name, dir, pinned }。同梱の mod worktree の modules と同じ判定
async function modules(gitDir, config, on, out = [], parent = "") {
  const keys = await git(gitDir, ["--git-dir", gitDir, "config", ...config, "-z", "--get-regexp", "^submodule\\..*\\.path$"], on);
  if (!keys.ok) return out; // .gitmodules が無いか、submodule が無い
  for (const record of keys.out.split("\0").filter(Boolean)) {
    const at = record.indexOf("\n");
    const name = record.slice("submodule.".length, at - ".path".length);
    const dir = `${gitDir}/modules/${name}`;
    if (!(await git(gitDir, ["--git-dir", dir, "rev-parse", "--git-dir"], on)).ok) continue; // 取り出したことが無い
    const pinned = await git(gitDir, ["--git-dir", gitDir, "rev-parse", `HEAD:${record.slice(at + 1)}`], on);
    out.push({ name: parent + name, dir, pinned: pinned.ok ? pinned.out : "" });
    if ((await git(gitDir, ["--git-dir", dir, "cat-file", "-e", "HEAD:.gitmodules"], on)).ok) await modules(dir, ["--blob", "HEAD:.gitmodules"], on, out, `${parent + name}/`);
  }
  return out;
}

// worktree の submodule と、そのうちどこにも無い commit (remote にも、親が指す commit にも無い) を持つものの名前。同梱の mod worktree と同じ判定
async function submodules(top, on) {
  const gitDir = await git(top, ["rev-parse", "--absolute-git-dir"], on);
  if (!gitDir.ok) throw new Error(gitDir.err || "git rev-parse が落ちた");
  const mods = await modules(gitDir.out, ["--file", `${top}/.gitmodules`], on);
  const unpushed = [];
  for (const m of mods) {
    const local = await git(gitDir.out, ["--git-dir", m.dir, "rev-list", "-n1", "--all", "--not", "--remotes", ...(m.pinned ? [m.pinned] : [])], on);
    if (!local.ok) throw new Error(local.err || `submodule ${m.name} を確かめられない`);
    if (local.out) unpushed.push(m.name);
  }
  return { mods, unpushed };
}

// 未 commit の変更があるか (fsmonitor の daemon を起こさない。同梱の mod と同じ)
async function dirtyOf(top, on) {
  const st = await git(top, ["--no-optional-locks", "-c", "core.fsmonitor=false", "status", "--porcelain"], on);
  if (!st.ok) throw new Error(st.err || "git status が落ちた");
  return st.out !== "";
}

// 開いてから増えた危うさ (未 commit の変更・push していない submodule の commit・Claude Code の裏セッション) を見て info に足す。
// 増えていれば notice 用の理由文を返し、増えていなければ "" を返す (もう一度 Enter を求める)。retry のときは git の確認失敗を無視する
async function recheck(info, on, retry = false) {
  let gitChanged = false;
  const gitCheck = (async () => {
    try {
      const dirty = await dirtyOf(info.top, on);
      const subs = await submodules(info.top, on);
      gitChanged = (dirty && !info.dirty) || subs.unpushed.some((n) => !info.unpushed.includes(n));
      info.dirty ||= dirty;
      info.unpushed = [...new Set([...info.unpushed, ...subs.unpushed])];
      info.mods = Math.max(info.mods, subs.mods.length);
    } catch (e) {
      if (!retry) throw e;
    }
  })();
  const prevBg = new Map((info.bgSessions ?? []).map((b) => [bgKey(b), b]));
  const [freshBg] = await Promise.all([findClaudeBg(info.top, on), gitCheck]);
  let bgAdded = false;
  let bgBecameBusy = false;
  for (const b of freshBg) {
    const old = prevBg.get(bgKey(b));
    if (!old) bgAdded = true;
    else if (bgActivity(b) && !bgActivity(old)) bgBecameBusy = true;
  }
  info.bgSessions = freshBg;
  if (retry) return "";
  if (gitChanged || bgBecameBusy) return "開いてから変わった (上の警告)。もう一度 Enter で止めて消す";
  if (bgAdded) return "開いてから Claude Code の裏セッションが増えた。もう一度 Enter で止めて消す";
  return "";
}

// machine の home (出すだけ。分からなければ null)。同梱の mod と同じく sh、だめなら PowerShell (UTF-8) で引く
export async function remoteHome(on) {
  for (const [cmd, args] of [
    ["sh", ["-c", 'printf %s "$HOME"']],
    ["powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", `${PS_UTF8}; [Console]::Write($HOME)`]],
  ]) {
    try {
      const r = await exec(cmd, args, { on });
      if (r.code === 0 && r.stdout.trim()) return norm(r.stdout.trim());
    } catch {}
  }
  return null;
}

// ---- Claude Code の裏セッション (bg worker) の検出・停止と、Windows の CWD 保持プロセス調査 ----

export function accountName(configDir) {
  const base = norm(configDir).split("/").pop() ?? "";
  if (base === ".claude") return "default";
  if (base.startsWith(".claude-")) return base.slice(".claude-".length) || base;
  return base || String(configDir ?? "");
}

export function bgActivity(b) {
  const vals = [b?.status, b?.state].map((v) => String(v ?? "").toLowerCase());
  if (vals.some((v) => /^(working|running|in_progress|busy|active|thinking)$/.test(v))) return "working";
  if (vals.some((v) => /^(blocked|waiting|needs_input|permission)$/.test(v))) return "blocked";
  return null;
}

const isBgEndedStatus = (b) =>
  [b?.status, b?.state].some((v) => /^(stopped|completed|exited|finished|dead)$/i.test(String(v ?? "")));

const bgKey = (b) => `${pathKey(b.configDir)}:${b.id}`;

// daemon/roster.json を解釈する ({ supervisorPid, workers: [{ id, pid, sessionId, cwd, name }] })
export function parseRoster(raw) {
  const obj = typeof raw === "string" ? json(raw) : raw;
  if (!obj || typeof obj !== "object") return { supervisorPid: null, workers: [] };
  const supervisorPid = Number.isInteger(obj.supervisorPid) && obj.supervisorPid > 0 ? obj.supervisorPid : null;
  const src = obj.workers;
  let workers = [];
  if (Array.isArray(src)) {
    workers = src
      .filter((w) => w && typeof w === "object")
      .map((w) => ({
        id: String(w.id ?? w.shortId ?? w.sessionId ?? ""),
        pid: Number.isInteger(w.pid) && w.pid > 0 ? w.pid : null,
        sessionId: String(w.sessionId ?? ""),
        cwd: String(w.cwd ?? ""),
        name: String(w.dispatch?.seed?.name ?? w.name ?? ""),
      }));
  } else if (src && typeof src === "object") {
    workers = Object.entries(src)
      .filter(([, w]) => w && typeof w === "object")
      .map(([k, w]) => ({
        id: String(w.id ?? k),
        pid: Number.isInteger(w.pid) && w.pid > 0 ? w.pid : null,
        sessionId: String(w.sessionId ?? ""),
        cwd: String(w.cwd ?? ""),
        name: String(w.dispatch?.seed?.name ?? w.name ?? ""),
      }));
  }
  return { supervisorPid, workers };
}

// 対象 machine の $HOME/.claude*/daemon/roster.json を読み、中に出る PID の生存と合わせて返す (claude は一切起動しない)
async function scanClaudeRosters(win, on) {
  try {
    if (win) {
      const ps = [
        PS_UTF8,
        "$res = @()",
        "foreach ($d in @(Get-ChildItem -LiteralPath $HOME -Directory -Force -Filter '.claude*' -ErrorAction SilentlyContinue)) { $rf = Join-Path $d.FullName 'daemon\\roster.json'; if (-not (Test-Path -LiteralPath $rf -PathType Leaf)) { continue }; try { $raw = [System.IO.File]::ReadAllText($rf, $utf8) } catch { continue }; $pids = [System.Collections.Generic.HashSet[int]]::new(); foreach ($m in [regex]::Matches($raw, '\"(?:supervisorPid|pid)\"\\s*:\\s*(\\d+)')) { $n = 0; if ([int]::TryParse($m.Groups[1].Value, [ref]$n) -and $n -gt 0) { [void]$pids.Add($n) } }; $alive = @(); foreach ($p in $pids) { try { $proc = [System.Diagnostics.Process]::GetProcessById($p); if (-not $proc.HasExited) { $alive += $p }; $proc.Dispose() } catch [System.ComponentModel.Win32Exception] { $alive += $p } catch {} }; $res += [pscustomobject]@{ configDir = $d.FullName; raw = $raw; alive = @($alive) } }",
        "ConvertTo-Json -InputObject @($res) -Compress -Depth 4",
      ].join("; ");
      const r = await exec("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", ps], { on, timeout: BG_EXEC_LIMIT_MS });
      if (r.code !== 0) return [];
      const parsed = json((r.stdout ?? "").trim());
      const arr = Array.isArray(parsed) ? parsed : parsed ? [parsed] : [];
      return arr
        .filter((e) => e && typeof e.configDir === "string" && typeof e.raw === "string")
        .map((e) => ({
          configDir: e.configDir,
          raw: e.raw,
          alive: new Set(
            (Array.isArray(e.alive) ? e.alive : typeof e.alive === "number" ? [e.alive] : []).filter((n) => Number.isInteger(n) && n > 0),
          ),
        }));
    }
    const sh = [
      'for d in "$HOME"/.claude*; do',
      '  [ -d "$d" ] || continue',
      '  rf="$d/daemon/roster.json"',
      '  [ -f "$rf" ] && [ -r "$rf" ] || continue',
      '  alive=""',
      '  for p in $(grep -oE \'"(supervisorPid|pid)"[[:space:]]*:[[:space:]]*[0-9]+\' "$rf" 2>/dev/null | grep -oE \'[0-9]+$\' | sort -u); do',
      '    if kill -0 "$p" 2>/dev/null || [ -d "/proc/$p" ]; then alive="$alive $p"; fi',
      "  done",
      "  printf '\\036%s\\037%s\\037' \"$d\" \"$alive\"",
      '  cat "$rf" 2>/dev/null',
      "done",
    ].join("\n");
    const r = await exec("sh", ["-c", sh], { on, timeout: BG_EXEC_LIMIT_MS });
    if (r.code !== 0) return [];
    return (r.stdout ?? "")
      .split("\x1e")
      .filter(Boolean)
      .map((rec) => {
        const i1 = rec.indexOf("\x1f");
        if (i1 < 0) return null;
        const i2 = rec.indexOf("\x1f", i1 + 1);
        if (i2 < 0) return null;
        const configDir = rec.slice(0, i1);
        const alive = new Set(
          rec
            .slice(i1 + 1, i2)
            .trim()
            .split(/\s+/)
            .map((s) => Number.parseInt(s, 10))
            .filter((n) => Number.isInteger(n) && n > 0),
        );
        const raw = rec.slice(i2 + 1);
        return { configDir, raw, alive };
      })
      .filter(Boolean);
  } catch {
    return [];
  }
}

// 稼働中の daemon を持つ configDir に対してだけ claude agents --json を呼ぶ
async function claudeAgents(configDir, win, on) {
  try {
    let r;
    if (win) {
      const ps = [PS_UTF8, `$env:CLAUDE_CONFIG_DIR = ${psStr(configDir)}`, "& claude agents --json; exit $LASTEXITCODE"].join("; ");
      r = await exec("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", ps], { on, timeout: BG_EXEC_LIMIT_MS });
    } else {
      r = await exec("sh", ["-c", 'CLAUDE_CONFIG_DIR="$1" exec claude agents --json', "sh", configDir], { on, timeout: BG_EXEC_LIMIT_MS });
    }
    if (r.code !== 0) return null;
    const parsed = json((r.stdout ?? "").trim());
    return Array.isArray(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

// worktree (top) 配下の cwd を持つ稼働中の Claude Code 裏セッション (background) を返す。
// 休止中の daemon を起こさないよう、roster.json に該当 cwd かつ生きた supervisor/worker がある configDir だけを claude agents --json で確かめる
export async function findClaudeBg(top, on) {
  if (!top) return [];
  const win = isWin(top);
  const rosters = await scanClaudeRosters(win, on);
  if (!rosters.length) return [];
  const candidates = [];
  for (const entry of rosters) {
    const parsed = parseRoster(entry.raw);
    const matched = parsed.workers.filter((w) => inside(w.cwd, top));
    if (!matched.length) continue;
    const supAlive = parsed.supervisorPid !== null && entry.alive.has(parsed.supervisorPid);
    const liveWorkers = matched.filter((w) => w.pid !== null && entry.alive.has(w.pid));
    if (!supAlive && !liveWorkers.length) continue;
    candidates.push({ configDir: entry.configDir, matched, liveWorkers, supAlive });
  }
  if (!candidates.length) return [];
  const perDir = await Promise.all(
    candidates.map(async (c) => {
      const account = accountName(c.configDir);
      const byId = new Map(c.matched.map((w) => [w.id, w]));
      const bySid = new Map(c.matched.filter((w) => w.sessionId).map((w) => [w.sessionId, w]));
      const agents = c.supAlive ? await claudeAgents(c.configDir, win, on) : null;
      if (Array.isArray(agents)) {
        return agents
          .filter((a) => a && typeof a === "object" && a.kind === "background" && inside(a.cwd, top) && !isBgEndedStatus(a))
          .map((a) => {
            const id = String(a.id ?? a.sessionId ?? "");
            const rw = byId.get(id) ?? (a.sessionId ? bySid.get(String(a.sessionId)) : null);
            return {
              id,
              sessionId: String(a.sessionId ?? rw?.sessionId ?? ""),
              name: String(a.name ?? rw?.name ?? ""),
              cwd: String(a.cwd ?? rw?.cwd ?? ""),
              pid: Number.isInteger(a.pid) && a.pid > 0 ? a.pid : (rw?.pid ?? null),
              status: a.status ?? a.state ?? null,
              state: a.state ?? null,
              configDir: c.configDir,
              account,
            };
          })
          .filter((b) => b.id);
      }
      // claude agents が使えない・落ちたときは、実際に生きている roster の worker にフォールバックする
      return c.liveWorkers
        .filter((w) => w.id)
        .map((w) => ({
          id: w.id,
          sessionId: w.sessionId,
          name: w.name,
          cwd: w.cwd,
          pid: w.pid,
          status: null,
          state: null,
          configDir: c.configDir,
          account,
        }));
    }),
  );
  const dedup = new Map();
  for (const b of perDir.flat()) {
    const k = bgKey(b);
    if (!dedup.has(k)) dedup.set(k, b);
  }
  return [...dedup.values()];
}

async function claudeStop(configDir, id, win, on) {
  if (win) {
    const ps = [PS_UTF8, `$env:CLAUDE_CONFIG_DIR = ${psStr(configDir)}`, `$id = ${psStr(id)}`, "& claude stop $id; exit $LASTEXITCODE"].join("; ");
    return exec("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", ps], { on, timeout: BG_EXEC_LIMIT_MS });
  }
  return exec("sh", ["-c", 'CLAUDE_CONFIG_DIR="$1" exec claude stop "$2"', "sh", configDir, id], { on, timeout: BG_EXEC_LIMIT_MS });
}

// 停止待ち中の bg セッションの PID 生存と roster.json を 1 回の exec で確認する
async function probeBgState(configDirs, pids, win, on) {
  const uniqDirs = [...new Map(configDirs.map((d) => [pathKey(d), d])).values()];
  const uniqPids = [...new Set(pids.filter((n) => Number.isInteger(n) && n > 0))];
  try {
    if (win) {
      const dirExprs = uniqDirs.map((d) => `(${psStr(d)})`).join(",");
      const ps = [
        PS_UTF8,
        `$dirs = @(${dirExprs})`,
        "$pids = [System.Collections.Generic.HashSet[int]]::new()",
        `foreach ($p in @(${uniqPids.join(",")})) { if ($p -gt 0) { [void]$pids.Add([int]$p) } }`,
        "$rosters = @()",
        "foreach ($d in $dirs) { $rf = Join-Path $d 'daemon\\roster.json'; $raw = ''; if (Test-Path -LiteralPath $rf -PathType Leaf) { try { $raw = [System.IO.File]::ReadAllText($rf, $utf8) } catch {} }; foreach ($m in [regex]::Matches($raw, '\"(?:supervisorPid|pid)\"\\s*:\\s*(\\d+)')) { $n = 0; if ([int]::TryParse($m.Groups[1].Value, [ref]$n) -and $n -gt 0) { [void]$pids.Add($n) } }; $rosters += [pscustomobject]@{ configDir = $d; raw = $raw } }",
        "$alive = @()",
        "foreach ($p in $pids) { try { $proc = [System.Diagnostics.Process]::GetProcessById($p); if (-not $proc.HasExited) { $alive += $p }; $proc.Dispose() } catch [System.ComponentModel.Win32Exception] { $alive += $p } catch {} }",
        "ConvertTo-Json -InputObject ([pscustomobject]@{ alive = @($alive); rosters = @($rosters) }) -Compress -Depth 4",
      ].join("; ");
      const r = await exec("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", ps], { on, timeout: BG_EXEC_LIMIT_MS });
      if (r.code !== 0) return null;
      const parsed = json((r.stdout ?? "").trim());
      if (!parsed || typeof parsed !== "object") return null;
      const alive = new Set(
        (Array.isArray(parsed.alive) ? parsed.alive : typeof parsed.alive === "number" ? [parsed.alive] : []).filter((n) => Number.isInteger(n) && n > 0),
      );
      const rosterArr = Array.isArray(parsed.rosters) ? parsed.rosters : parsed.rosters ? [parsed.rosters] : [];
      const rosters = new Map();
      for (const e of rosterArr) if (e && typeof e.configDir === "string") rosters.set(pathKey(e.configDir), parseRoster(e.raw ?? ""));
      return { alive, rosters };
    }
    const sh = [
      'pids="$1"; shift',
      'alive=""',
      'check_pid() { if kill -0 "$1" 2>/dev/null || [ -d "/proc/$1" ]; then alive="$alive $1"; fi; }',
      'for p in $pids; do check_pid "$p"; done',
      'for d in "$@"; do',
      '  rf="$d/daemon/roster.json"',
      '  if [ -f "$rf" ] && [ -r "$rf" ]; then',
      '    for p in $(grep -oE \'"(supervisorPid|pid)"[[:space:]]*:[[:space:]]*[0-9]+\' "$rf" 2>/dev/null | grep -oE \'[0-9]+$\' | sort -u); do check_pid "$p"; done',
      "  fi",
      "done",
      'printf \'%s\' "$alive"',
      'for d in "$@"; do',
      '  rf="$d/daemon/roster.json"',
      "  printf '\\036%s\\037' \"$d\"",
      '  if [ -f "$rf" ] && [ -r "$rf" ]; then cat "$rf" 2>/dev/null; fi',
      "done",
    ].join("\n");
    const r = await exec("sh", ["-c", sh, "sh", uniqPids.join(" "), ...uniqDirs], { on, timeout: BG_EXEC_LIMIT_MS });
    if (r.code !== 0) return null;
    const parts = (r.stdout ?? "").split("\x1e");
    const alive = new Set(
      (parts[0] ?? "")
        .trim()
        .split(/\s+/)
        .map((s) => Number.parseInt(s, 10))
        .filter((n) => Number.isInteger(n) && n > 0),
    );
    const rosters = new Map();
    for (const rec of parts.slice(1)) {
      const i1 = rec.indexOf("\x1f");
      if (i1 < 0) continue;
      rosters.set(pathKey(rec.slice(0, i1)), parseRoster(rec.slice(i1 + 1)));
    }
    return { alive, rosters };
  } catch {
    return null;
  }
}

// Windows でフォルダを消せなかったときに、自ユーザーのプロセスの CWD を調べて worktree 配下を握るプロセスを返す ({ name, pid, cwd, cmd, chain })。
// chain は親から順に 6 代まで ({ name, pid, cmd })。親の起きた時刻が子より後なら、死んだ親の PID を使い回した別のプロセスなので、そこで止める。
// cmd (コマンドライン) は herdr-core・hc のものだけ読む (core の一族を見分けるのに要るのは、その役 (serve・hold・connect) だけ)。失敗しても空配列を返す
export async function findWinCwdHolders(top, on) {
  if (!isWin(top)) return [];
  try {
    const ps = [
      PS_UTF8,
      `$t = (${psStr(pathKey(top))})`,
      `if (-not ('PjpWinCwd' -as [type])) { Add-Type -TypeDefinition '${WIN_CWD_CS}' -ErrorAction Stop }`,
      "$all = [System.Diagnostics.Process]::GetProcesses()",
      "$meta = @{}",
      "foreach ($p in $all) { $st = $null; try { $st = $p.StartTime.ToUniversalTime().Ticks } catch {}; $meta[$p.Id] = @{ name = $p.ProcessName; start = $st } }",
      "$res = @()",
      "foreach ($p in $all) { try { if ($p.Id -eq $PID) { continue }; $c = [PjpWinCwd]::Get($p.Id); if (-not $c) { continue }; $n = ($c -replace '^\\\\\\\\\\?\\\\', '').Replace('\\', '/').TrimEnd('/').ToLowerInvariant(); if ($n -eq $t -or ($t -notmatch '^[a-z]:$' -and $n.StartsWith($t + '/'))) { $chain = @(); $cur = $p.Id; for ($i = 0; $i -lt 6; $i++) { $pp = [PjpWinCwd]::Parent($cur); if ($pp -le 0 -or $pp -eq $cur -or -not $meta.ContainsKey($pp)) { break }; $cs = $meta[$cur].start; $ps0 = $meta[$pp].start; if ($cs -ne $null -and $ps0 -ne $null -and $ps0 -gt $cs) { break }; $pc = $null; if ($meta[$pp].name -match '^(herdr-core|hc)$') { $pc = [PjpWinCwd]::Cmd($pp) }; $chain += [pscustomobject]@{ name = $meta[$pp].name; pid = $pp; cmd = $pc }; $cur = $pp }; $own = $null; if ($p.ProcessName -match '^(herdr-core|hc)$') { $own = [PjpWinCwd]::Cmd($p.Id) }; $res += [pscustomobject]@{ name = $p.ProcessName; pid = $p.Id; cwd = $c; cmd = $own; chain = @($chain) } } } catch {} finally { $p.Dispose() } }",
      "ConvertTo-Json -InputObject @($res) -Compress -Depth 5",
    ].join("; ");
    const r = await exec("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", ps], { on, timeout: CWD_HOLDERS_LIMIT_MS });
    if (r.code !== 0) return [];
    const parsed = json((r.stdout ?? "").trim());
    const arr = Array.isArray(parsed) ? parsed : parsed ? [parsed] : [];
    const text = (v) => (typeof v === "string" && v ? v : null);
    const chainOf = (c) =>
      (Array.isArray(c) ? c : c ? [c] : [])
        .filter((a) => a && typeof a.name === "string" && Number.isInteger(a.pid) && a.pid > 0)
        .map((a) => ({ name: a.name, pid: a.pid, cmd: text(a.cmd) }));
    const byPid = new Map();
    for (const h of arr) {
      if (!h || typeof h.name !== "string" || !Number.isInteger(h.pid) || h.pid <= 0) continue;
      if (h.cwd && !inside(h.cwd, top)) continue;
      if (!byPid.has(h.pid)) byPid.set(h.pid, { name: h.name, pid: h.pid, cwd: h.cwd ?? "", cmd: text(h.cmd), chain: chainOf(h.chain) });
    }
    return [...byPid.values()].sort((a, b) => a.pid - b.pid);
  } catch {
    return [];
  }
}

// herdr-core・hc のコマンドラインの、exe の次の語 (serve・hold・connect など。小文字)。空・引用符が閉じない・option が先なら null
export function coreRole(cmd) {
  const s = String(cmd ?? "").trim();
  if (!s) return null;
  let rest;
  if (s.startsWith('"')) {
    const end = s.indexOf('"', 1);
    if (end < 0) return null;
    rest = s.slice(end + 1);
  } else {
    const gap = s.search(/\s/);
    if (gap < 0) return null;
    rest = s.slice(gap);
  }
  const word = rest.trim().split(/\s+/)[0] ?? "";
  return /^[a-z][a-z-]*$/i.test(word) ? word.toLowerCase() : null;
}

const CORE_NAME = /^(herdr-core|hc)$/i;
const CORE_ROLES = new Set(["serve", "hold", "connect"]);

// hc の core の一族か (待っても止まらないもの): 名前が herdr-core のプロセス (serve・hold・connect。コマンドラインを読めなくても)・名前が hc で役が
// serve・hold・connect のもの (Windows の core は起こした exe の名前で動く)・親をたどって最初に当たる herdr-core・hc が serve のもの (core が起こした
// machine のつなぎ: wsl・wslhost・ssh)。最初に当たるのが hold なら端末の program とその console で、端末を止めれば消えるので数えない。役が
// 読めない親も数えない (今までどおり待ってやり直す)
export function coreFamily(h) {
  const name = String(h?.name ?? "");
  if (/^herdr-core$/i.test(name)) return true;
  if (/^hc$/i.test(name) && CORE_ROLES.has(coreRole(h.cmd))) return true;
  for (const a of Array.isArray(h?.chain) ? h.chain : []) {
    if (!CORE_NAME.test(String(a?.name ?? ""))) continue;
    return coreRole(a.cmd) === "serve";
  }
  return false;
}

export function fmtHolders(holders) {
  if (!holders?.length) return "";
  const shown = holders.slice(0, 8).map((h) => `${h.name} (${h.pid})`).join("・");
  return holders.length > 8 ? `${shown} ほか ${holders.length - 8} 件` : shown;
}

// 開いたときの space の控え (space を閉じた後も、どの space のどのタブだったかを引けるように)
function snapshot(id) {
  const s = spaces().find((x) => x.id === id);
  if (!s) return null;
  const tabs = (s.tabs ?? []).map((c) => ({ id: c.id, index: c.index, name: c.name, named: c.named }));
  return { id: s.id, name: s.name, machine: s.machine ?? null, folder: s.folder ?? "", tabs };
}

// space の今の場所: 最初の端末の今のフォルダ (同梱の mod worktree の place と同じ)
function place(snap) {
  const tabs = new Set(snap.tabs.map((c) => c.id));
  return panes().find((p) => tabs.has(p.tab) && p.cwd)?.cwd || null;
}

// space の worktree を調べる。git の外なら top が null。linked は main の checkout でなく git worktree list にある checkout (submodule の checkout
// なども、main と top が違うだけでは linked にしない)
async function inspect(snap, on) {
  const userHome = on ? await remoteHome(on) : norm(home());
  const folder = place(snap) || snap.folder || userHome;
  const out = { folder, home: userHome, top: null, main: null, branch: null, linked: false, locked: false, dirty: false, mods: 0, unpushed: [], bgSessions: [] };
  if (!folder) return out;
  const top = await git(folder, ["rev-parse", "--show-toplevel"], on);
  const common = await git(folder, ["rev-parse", "--path-format=absolute", "--git-common-dir"], on);
  if (!top.ok || !common.ok) return out;
  out.top = top.out;
  out.main = common.out.endsWith("/.git") ? common.out.slice(0, -5) : common.out;
  const list = await git(out.main, ["worktree", "list", "--porcelain"], on);
  const me = (list.ok ? parseWorktrees(list.out) : []).slice(1).find((w) => pathKey(w.path) === pathKey(out.top));
  if (!me) return out;
  out.linked = true;
  out.branch = me.branch;
  out.locked = me.locked;
  const [dirty, subs, bgSessions] = await Promise.all([dirtyOf(out.top, on), submodules(out.top, on), findClaudeBg(out.top, on)]);
  out.dirty = dirty;
  out.mods = subs.mods.length;
  out.unpushed = subs.unpushed;
  out.bgSessions = bgSessions;
  return out;
}

// 止める端末: space の端末 (why "space") と、フォルダが worktree の中にある同じ machine の生きた端末 (why "folder")。space の順 (タブ・ペイン) の後に
// ほかを並べる。mismatch: space のペインの端末なのに住所の machine が space と違う (この端末は止めない。小窓が進めない)。kids: 止める端末を親に持つ
// 生きた端末のうち、止める端末に入らないものの数 (hc は --outlive-parent で起こしたものでなければ親と一緒に止める)
function targets(snap, top) {
  const all = terminals();
  const byAddr = new Map(all.map((t) => [t.address, t]));
  const paneList = panes();
  const paneOf = new Map(paneList.filter((p) => p.terminal).map((p) => [p.terminal, p]));
  const tabOf = new Map(snap.tabs.map((c) => [c.id, c]));
  const spaceOfTab = new Map(spaces().flatMap((s) => (s.tabs ?? []).map((c) => [c.id, s])));
  const sameMachine = (addr) => machineOf(addr) === snap.machine;
  const out = new Map();
  const add = (addr, why) => {
    if (!addr || out.has(addr)) return;
    const t = byAddr.get(addr);
    if (t && t.state !== "live") return; // もう終わっている
    const p = paneOf.get(addr);
    out.set(addr, {
      address: addr,
      why,
      mismatch: why === "space" && !sameMachine(addr),
      program: p?.program?.name || t?.program?.name || "",
      title: p?.title || t?.title || t?.name || "",
      status: p?.status ?? t?.status ?? null,
      cwd: p?.cwd || t?.foreground?.cwd || t?.cwd || null,
      tab: p ? (tabOf.get(p.tab) ?? null) : null,
      space: p ? (spaceOfTab.get(p.tab)?.name ?? null) : null,
    });
  };
  for (const p of paneList) if (p.terminal && tabOf.has(p.tab)) add(p.terminal, "space");
  const sid = localId(snap.id);
  for (const t of all) if (t.state === "live" && sameMachine(t.address) && t.labels?.["herdr.space"] === sid) add(t.address, "space");
  if (top) {
    for (const p of paneList) if (p.terminal && sameMachine(p.terminal) && inside(p.cwd, top)) add(p.terminal, "folder");
    for (const t of all) {
      if (t.state !== "live" || !sameMachine(t.address) || paneOf.has(t.address)) continue;
      if (inside(t.cwd, top) || inside(t.foreground?.cwd, top)) add(t.address, "folder");
    }
  }
  const list = [...out.values()];
  const kids = all.filter((t) => t.state === "live" && out.has(t.parent) && !out.has(t.address)).length;
  return { list, kids };
}

// ---- 仕事 (この小窓の copy の task で流す) ----

// 待つ上限つきの hc。時間切れ・投げたら null
async function hcWithin(args, cx) {
  return Promise.race([hc(args).catch(() => null), cx.sleep(HC_LIMIT_MS).then(() => null)]);
}

// 端末が終わったか (finished か、もう無い)。分からなければ false
async function ended(addr, cx) {
  const r = await hcWithin(["get", addr, "--json"], cx);
  if (!r) return false;
  if (r.code === 3) return true; // not_found: もう消えた
  const state = r.code === 0 ? stateOf(r.stdout) : null;
  return state !== null && state !== "live";
}

// 1. 全部に hc kill と claude stop を並べて打ち、全部が終わるか上限まで待つ。kill は終わるまで返らないことがあるので、待たずに並べて打ち、
// hc get と PID・roster.json で見る
async function stopAll(job, cx) {
  job.started = Date.now();
  const win = isWin(job.info.top);
  const stopped = (x) => {
    x.state = "stopped";
    x.error = "";
  };
  for (const x of job.terms) {
    x.killing = true;
    hc(["kill", x.address, "--json"]).then(
      (r) => {
        x.killing = false;
        if (r.code === 3 || (r.code === 0 && ![null, "live"].includes(stateOf(r.stdout)))) stopped(x);
        else if (r.code !== 0) x.error = hcError(r);
      },
      (e) => {
        x.killing = false;
        x.error = errText(e);
      },
    );
  }
  for (const b of job.bgSessions) {
    if (!SAFE_BG_ID.test(b.id)) {
      b.stopping = false;
      b.error = "不正なセッション ID";
      continue;
    }
    b.stopping = true;
    claudeStop(b.configDir, b.id, win, job.on).then(
      (r) => {
        b.stopping = false;
        if (r.code !== 0) b.error = lines(r.stderr || r.stdout, 1) || `終了コード ${r.code}`;
      },
      (e) => {
        b.stopping = false;
        b.error = errText(e);
      },
    );
  }
  for (;;) {
    if (job.terms.every((x) => x.state === "stopped") && job.bgSessions.every((b) => b.state === "stopped")) return;
    if (Date.now() - job.started >= STOP_LIMIT_MS) return;
    await cx.sleep(POLL_MS);
    const state = new Map(terminals().map((t) => [t.address, t.state]));
    const termChecks = job.terms
      .filter((x) => x.state !== "stopped")
      // kill が返る前で、herdr-app の一覧でもまだ生きているなら hc get は打たない
      .filter((x) => !(x.killing && state.get(x.address) === "live"))
      .map(async (x) => {
        if (await ended(x.address, cx)) stopped(x);
      });
    const pendingBg = job.bgSessions.filter((b) => b.state !== "stopped" && !b.stopping && SAFE_BG_ID.test(b.id));
    const bgCheck = (async () => {
      if (!pendingBg.length) return;
      const probe = await probeBgState(
        pendingBg.map((b) => b.configDir),
        pendingBg.map((b) => b.pid).filter(Boolean),
        win,
        job.on,
      );
      if (!probe) return;
      const verifyDirs = new Map();
      for (const b of pendingBg) {
        if (b.pid && probe.alive.has(b.pid)) continue;
        const r = probe.rosters.get(pathKey(b.configDir));
        const supAlive = Boolean(r?.supervisorPid && probe.alive.has(r.supervisorPid));
        const inRoster = Boolean(r?.workers?.some((w) => w.id === b.id || (b.sessionId && w.sessionId === b.sessionId)));
        if (!inRoster || !supAlive) {
          stopped(b);
        } else {
          const dk = pathKey(b.configDir);
          if (!verifyDirs.has(dk)) verifyDirs.set(dk, { configDir: b.configDir, items: [] });
          verifyDirs.get(dk).items.push(b);
        }
      }
      await Promise.all(
        [...verifyDirs.values()].map(async ({ configDir, items }) => {
          const agents = await claudeAgents(configDir, win, job.on);
          if (!Array.isArray(agents)) return;
          for (const b of items) {
            const stillActive = agents.some(
              (a) =>
                a &&
                a.kind === "background" &&
                !isBgEndedStatus(a) &&
                (String(a.id ?? "") === b.id || (b.sessionId && String(a.sessionId ?? "") === b.sessionId)),
            );
            if (!stillActive) stopped(b);
          }
        }),
      );
    })();
    await Promise.all([...termChecks, bgCheck]);
  }
}

// 2. space を閉じる (端末が全部終わって、herdr-app がもう閉じていれば打たない)
function closeSpace(job) {
  const id = job.snap.id;
  if (!spaces().some((s) => s.id === id)) {
    job.closed = "gone";
    return;
  }
  try {
    run("space.close", { id, confirmed: true });
    job.closed = "closed";
  } catch (e) {
    job.closed = `閉じられない (${errText(e)})`;
  }
}

// git の登録に worktree が残っているか (分からなければ null)
async function registered(info, on) {
  let r;
  try {
    r = await git(info.main, ["worktree", "list", "--porcelain"], on);
  } catch {
    return null;
  }
  if (!r.ok) return null;
  return parseWorktrees(r.out).some((w) => pathKey(w.path) === pathKey(info.top));
}

// 3. git worktree remove。git の登録が残ったまま落ちるうちはやり直す (やり直しても変わらないと分かる失敗を除く)。登録が消えたら gone (4. へ)
async function removeWorktree(job, cx) {
  const { info, on, force } = job;
  for (let n = 0; ; n++) {
    job.attempt = n + 1;
    const r = await git(info.main, ["worktree", "remove", ...(force ? ["--force"] : []), info.top], on, 600_000);
    if (r.ok) return { ok: true };
    const err = lines(r.err) || "git worktree remove が落ちた";
    const reg = await registered(info, on);
    if (reg === false) return { ok: false, gone: true, err };
    const lasting = LASTING.test(r.err);
    if (lasting || n >= REMOVE_WAITS.length) return { ok: false, err, lasting };
    await cx.sleep(REMOVE_WAITS[n]);
  }
}

// フォルダを消す。消すのは中身が空のフォルダだけ (空のサブフォルダは下から消す)。フォルダそのものがリンク (symlink・junction) なら link、ファイルか
// symlink・junction (reparse point) が 1 つでもあれば notempty で、どちらも消さない (リンクの先に触らない。Windows PowerShell 5.1 の -Recurse は
// junction の先へも入るが、リンク自身が先に出るのでそこで止まる)。パスにファイルがあるときも notempty。返すのは
// { result: "gone" (もう無い) | "removed" | "notempty" | "link" | "error", err }。Windows のパスは PowerShell (先頭で UTF-8 出力にし、パスは code point の
// 並びで渡して引用の外に置く。属性はリンクをたどらない GetAttributes で読む)、ほかは sh で、そのパスの machine で打つ
export async function removeDir(path, on) {
  let r;
  if (isWin(path)) {
    const ps = [
      PS_UTF8,
      `$p = ${psStr(norm(path))}`,
      "$a = $null; try { $a = [System.IO.File]::GetAttributes($p) } catch [System.IO.FileNotFoundException], [System.IO.DirectoryNotFoundException] { 'gone'; exit 0 } catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }",
      "if ($a -band [System.IO.FileAttributes]::ReparsePoint) { 'link'; exit 0 }",
      "if (-not ($a -band [System.IO.FileAttributes]::Directory)) { 'notempty'; exit 0 }",
      "if (Get-ChildItem -LiteralPath $p -Recurse -Force -ErrorAction Stop | Where-Object { -not $_.PSIsContainer -or ($_.Attributes -band [System.IO.FileAttributes]::ReparsePoint) } | Select-Object -First 1) { 'notempty'; exit 0 }",
      "try { Get-ChildItem -LiteralPath $p -Recurse -Force -Directory -ErrorAction Stop | Sort-Object { $_.FullName.Length } -Descending | ForEach-Object { [System.IO.Directory]::Delete($_.FullName) }; [System.IO.Directory]::Delete($p); 'removed' } catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }",
    ].join("; ");
    r = await exec("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", ps], { on, timeout: 30_000 });
  } else {
    const sh = [
      'if [ -L "$1" ]; then echo link; exit 0; fi',
      'if [ ! -e "$1" ]; then echo gone; exit 0; fi',
      'if [ ! -d "$1" ]; then echo notempty; exit 0; fi',
      'if [ -n "$(find "$1" ! -type d 2>/dev/null | head -n 1)" ]; then echo notempty; exit 0; fi',
      'find "$1" -depth -type d -exec rmdir -- {} + && echo removed',
    ].join("\n");
    r = await exec("sh", ["-c", sh, "sh", path], { on, timeout: 30_000 });
  }
  const last = (r.stdout ?? "").trim().split(/\r?\n/).pop();
  return { result: ["gone", "removed", "notempty", "link"].includes(last) ? last : "error", err: lines(r.stderr || r.stdout) };
}

// 握り手を、hc の core の一族 (待っても止まらない) とほかに分ける
function splitHolders(holders) {
  const family = holders.filter((h) => coreFamily(h));
  const others = holders.filter((h) => !coreFamily(h));
  return { family, others };
}

// エラー文に添える握り手 (Windows だけ)。core の一族は、待っても止まらないことと、わけと手の書いてある所も添える
async function holderSuffix(top, on) {
  if (!isWin(top)) return "";
  const { family, others } = splitHolders(await findWinCwdHolders(top, on));
  const parts = [];
  if (family.length) parts.push(`hc の core の一族がこのフォルダを今のフォルダにしている: ${fmtHolders(family)}。待っても止まらない。${README_CWD}`);
  if (others.length) parts.push(`${family.length ? "ほかに" : ""}フォルダを使用中のプロセス: ${fmtHolders(others)}`);
  return parts.length ? ` (${parts.join("。")})` : "";
}

// 4. git の登録が消えて残ったフォルダを片付ける (中身が空のフォルダだけを消す)。Windows では初めの失敗と最後の試行の後に握り手を調べ、hc の core の
// 一族が握っていれば、やり直さずに { warn: true, family, others } を返す (空のフォルダが残ったの警告にして控える)。ほかのプロセスだけなら最後まで
// 待ち、最後の失敗の文に添える
async function cleanup(job, cx) {
  const { info, on } = job;
  const win = isWin(info.top);
  for (let n = 0; ; n++) {
    job.attempt = n + 1;
    let d;
    try {
      d = await removeDir(info.top, on);
    } catch (e) {
      d = { result: "error", err: errText(e) };
    }
    if (d.result === "gone" || d.result === "removed") return { ok: true };
    if (d.result === "notempty" || d.result === "link") {
      const suffix = await holderSuffix(info.top, on);
      const what =
        d.result === "link"
          ? "フォルダがリンク (symlink・junction) になっている。リンクの先には触っていない。確かめてから手で消す"
          : "フォルダにファイルかリンクが残った。使っているプログラムを閉じてから手で消す";
      return { ok: false, err: `git の登録は消えたが、${what}${suffix}` };
    }
    const last = n >= RMDIR_WAITS.length;
    const failed = `git の登録は消えたが、残ったフォルダを消せない: ${d.err || "わけが出ていない"}`;
    if (win && (n === 0 || last)) {
      const { family, others } = splitHolders(await findWinCwdHolders(info.top, on));
      if (family.length) return { ok: false, warn: true, family, others, err: d.err };
      if (last) return { ok: false, err: `${failed}${others.length ? ` (フォルダを使用中のプロセス: ${fmtHolders(others)})` : ""}` };
    } else if (last) {
      return { ok: false, err: failed };
    }
    await cx.sleep(RMDIR_WAITS[n]);
  }
}

// ---- 控えた空のフォルダ ----

// 控えのファイルのパス。herdr-app の home が分からなければ null
export function leftoversPath() {
  let base;
  try {
    base = appHome();
  } catch {
    return null;
  }
  return typeof base === "string" && base ? `${base.replace(/[\\/]+$/, "")}/${LEFTOVERS_FILE}` : null;
}

// 控えのファイルの中身を読む。読めない中身・path の無い控えは捨てる。頭の BOM は外す (人が Windows PowerShell 5.1 の Set-Content -Encoding UTF8 で
// 書くと付く)
export function parseLeftovers(text) {
  const v = typeof text === "string" ? json(text.replace(/^\uFEFF/, "")) : null;
  const list = Array.isArray(v?.leftovers) ? v.leftovers : [];
  const str = (x) => (typeof x === "string" && x ? x : null);
  return list
    .filter((e) => e && typeof e === "object" && str(e.path))
    .map((e) => ({ path: e.path, main: str(e.main), machine: str(e.machine), at: str(e.at) ?? "" }));
}

const leftoverKey = (e) => `${e.machine ?? ""}\u0000${pathKey(e.path)}`;

// 控えを読み、op (今の控え → 新しい控え。変えないなら null) で書き換える。読んでから書くまでにほかの写しが書いていたら (writeTextFile の expected が
// 合わずに断られたら) 読み直してやり直す。書けなければ投げる
async function editLeftovers(op) {
  const path = leftoversPath();
  if (!path) throw new Error("herdr-app の home が分からない");
  let err = null;
  for (let i = 0; i < 4; i++) {
    const text = await readTextFile(path);
    const cur = parseLeftovers(text);
    const next = op(cur);
    if (next == null) return cur;
    try {
      await writeTextFile(path, `${JSON.stringify({ leftovers: next }, null, 2)}\n`, text ?? null);
      return next;
    } catch (e) {
      err = e;
    }
  }
  throw err ?? new Error("控えを書けない");
}

// 空のフォルダを控える。控えたら true、書けなければわけの文
async function recordLeftover(info, on) {
  const entry = { path: info.top, main: info.main ?? null, machine: on ?? null, at: new Date().toISOString() };
  try {
    await editLeftovers((list) => [...list.filter((e) => leftoverKey(e) !== leftoverKey(entry)), entry].slice(-LEFTOVERS_MAX));
    return true;
  } catch (e) {
    return errText(e);
  }
}

// 控え 1 つを見る: "removed" (消した) | "keep" (消せない。控えたまま) | "registered" (repo の worktree の登録に戻った) | "gone" | "notempty" | "link"
// (どれも触らずに控えから外す)。登録は控えの repo で確かめ、git が答えなければ確かめずに進む (空なら .git も無く、worktree としては使えない)
async function sweepOne(e) {
  const on = e.machine ?? null;
  if (e.main) {
    let r = null;
    try {
      r = await git(e.main, ["worktree", "list", "--porcelain"], on, LEFTOVER_GIT_LIMIT_MS);
    } catch {
      r = null;
    }
    if (r?.ok && parseWorktrees(r.out).some((w) => pathKey(w.path) === pathKey(e.path))) return "registered";
  }
  let d;
  try {
    d = await removeDir(e.path, on);
  } catch (err) {
    d = { result: "error", err: errText(err) };
  }
  if (d.result === "error") return "keep";
  return d.result;
}

// 控えた空のフォルダを見て、消せるものを消す (控えごとの扱いは sweepOne)。返すのは { removed, kept, dropped } (控えの並び)。消したら知らせる
export async function sweepLeftovers() {
  const out = { removed: [], kept: [], dropped: [] };
  const path = leftoversPath();
  if (!path) return out;
  let list;
  try {
    list = parseLeftovers(await readTextFile(path));
  } catch {
    return out;
  }
  const verdict = new Map();
  for (const e of list) {
    const v = await sweepOne(e);
    verdict.set(leftoverKey(e), v);
    (v === "removed" ? out.removed : v === "keep" ? out.kept : out.dropped).push(e);
  }
  if (out.removed.length || out.dropped.length) {
    try {
      // 見ている間に足された控え (verdict に無いもの) は残す
      await editLeftovers((cur) => {
        const next = cur.filter((e) => [undefined, "keep"].includes(verdict.get(leftoverKey(e))));
        return next.length === cur.length ? null : next;
      });
    } catch {}
  }
  if (out.removed.length) {
    const h = norm(home());
    try {
      notify({
        title: "前に残った空のフォルダを消した",
        body: out.removed.map((e) => (e.machine ? `${e.machine}:${e.path}` : tilde(e.path, h))).join("・"),
        level: "success",
      });
    } catch {}
  }
  return out;
}

// core の一族が握る空のフォルダが残ったときの文 (小窓に出す)
function leftoverMessage(at, r, recorded) {
  const others = r.others.length ? `。ほかに ${fmtHolders(r.others)} も使っている (閉じれば、次に小窓を開いたときに消せる)` : "";
  const after =
    recorded === true ? "控えたので、握り手がいなくなった後にこの小窓を開くと消す" : `控えを書けなかった (${recorded})。空のフォルダは手で消す`;
  return `${at} は空のフォルダが残った (git の登録・space・端末は片付いた。中身は無く、害は無い)。hc の core (herdr-core) がこのフォルダを今のフォルダにして起きていて、core の一族 (${fmtHolders(r.family)}) が握っているので、待っても消せない${others}。${after}。core を起こし直しても、そのとき動いている hold は残る (わけと手は ${README_CWD})`;
}

// 仕事を終える。warn ({ body }) なら ✗ の失敗でなく警告 (空のフォルダが残った) にし、小窓は閉じずに文を出す
function finish(job, ok, message, warn = null) {
  if (job.done) return;
  job.done = true;
  job.ok = ok;
  job.warned = Boolean(warn);
  job.message = message;
  if (ok) job.phase = "done";
  if (JOBS.get(job.key) === job) JOBS.delete(job.key);
  try {
    if (warn) notify({ title: "worktree を消した (空のフォルダが残った)", body: warn.body, level: "warning" });
    else notify({ title: ok ? "worktree を消した" : "worktree を消せなかった", body: message, level: ok ? "success" : "error" });
  } catch {}
}

async function work(job, cx) {
  try {
    await stopAll(job, cx);
    const leftTerms = job.terms.filter((x) => x.state !== "stopped");
    const leftBg = job.bgSessions.filter((b) => b.state !== "stopped");
    if (leftTerms.length || leftBg.length) {
      if (leftTerms.length && leftBg.length) {
        const tn = leftTerms.map((x) => x.address).join("・");
        const bn = leftBg.map((b) => b.id).join("・");
        return finish(job, false, `${STOP_LIMIT_MS / 1000} 秒待っても止まらないものがある (端末: ${tn} / Claude Code 裏セッション: ${bn})。space と worktree には触っていない`);
      }
      if (leftBg.length) {
        const bn = leftBg.map((b) => b.id).join("・");
        return finish(job, false, `${STOP_LIMIT_MS / 1000} 秒待っても止まらない Claude Code の裏セッションがある (${bn})。space と worktree には触っていない`);
      }
      const names = leftTerms.map((x) => x.address).join("・");
      return finish(job, false, `${STOP_LIMIT_MS / 1000} 秒待っても止まらない端末がある (${names})。space と worktree には触っていない`);
    }
    job.phase = "close";
    closeSpace(job);
    await cx.sleep(SETTLE_MS);
    job.phase = "remove";
    let r = await removeWorktree(job, cx);
    if (!r.ok && r.gone) {
      job.phase = "cleanup";
      job.cleanup = true;
      r = await cleanup(job, cx);
    } else if (!r.ok && !r.lasting) {
      const suffix = await holderSuffix(job.info.top, job.on);
      if (suffix) r = { ...r, err: `${r.err}${suffix}` };
    }
    const at = tilde(job.info.top, job.info.home);
    if (!r.ok && r.warn) {
      job.leftover = await recordLeftover(job.info, job.on);
      const body = `${at} に空のフォルダが残った (hc の core が握っている。${job.leftover === true ? "控えたので、後でこの小窓を開くと消す" : "控えを書けなかったので手で消す"})`;
      return finish(job, false, leftoverMessage(at, r, job.leftover), { body });
    }
    if (!r.ok) return finish(job, false, `${at} を消せない: ${r.err}`);
    finish(job, true, `${at} を消した${job.info.branch ? ` (branch ${job.info.branch} は残した)` : ""}`);
  } catch (e) {
    finish(job, false, `止まった: ${errText(e)}`);
  }
}

// ---- 小窓 ----

// 押しても数えないもの (修飾キーだけ)
const MODIFIERS = new Set(["shift", "control", "ctrl", "alt", "platform", "cmd", "super", "function", "fn", "capslock"]);

// 端末へ打つつもりだったとみるキーか: Ctrl・Alt・Win を足したキー (Ctrl+C・Ctrl+R など)。ほかは、打った文字 (key_char) に制御文字 (U+0000〜U+001F・
// U+007F〜U+009F) でない字があるキー (空白も数える。Tab の \t などは数えない)。key_char の無いイベントは、key が 1 字か space のとき。修飾キーだけ・
// 押しっぱなしの繰り返し・Enter・Esc は数えない。キーの割り当てが受けるキー (Ctrl+K・Ctrl+Q・space とタブの移動) は、小窓の on_key_down に届かない
function typedKey(e) {
  if (e.is_held) return false;
  const k = e.key ?? "";
  if (MODIFIERS.has(k) || k === "enter" || k === "escape") return false;
  const m = e.modifiers ?? {};
  if (k !== "" && (m.control || m.alt || m.platform)) return true;
  const ch = e.key_char;
  if (typeof ch === "string" && ch !== "") {
    return [...ch].some((c) => {
      const n = c.codePointAt(0);
      return n > 0x1f && (n < 0x7f || n > 0x9f);
    });
  }
  return [...k].length === 1 || k === "space";
}

// Enter を受けなかったときに出す: 開いてからキーが届いた小窓 (typedKey) と、開いてすぐ・受けなかった Enter から間を置かない Enter (QUIET_MS)
const TYPED_NOTICE = "開いてからキー (字・Ctrl 付きのキー) が届いたので、この小窓では Enter で進めない (端末へ打つつもりのキーの後の Enter で消さないため)。進めるならボタンを押すか、Esc で閉じて開き直す (prefix の後の d か Ctrl+Q)";
const EARLY_NOTICE = `開いてすぐの Enter は受けない (押し違えて開いた直後の Enter で消さないため)。小窓を見てから、${QUIET_MS / 1000} 秒あけて Enter を押す`;

export default class WorktreeRemove extends View {
  init(_props, cx) {
    this.overlay = props()?.overlay ?? null;
    const id = props()?.space ?? focused()?.space ?? null;
    this.snap = id ? snapshot(id) : null;
    this.on = this.snap?.machine ?? null;
    this.info = undefined; // 調べている間は undefined、調べ終えたら inspect の結果、調べられなければ null
    this.error = "";
    this.notice = ""; // Enter をもう一度求めるわけなど
    this.busy = false; // Enter の後に確かめ直している間
    this.typed = false; // 開いてからキー (typedKey) が届いたか (届いたら、この小窓では Enter で進めない)
    this.opened = Date.now(); // 開いた時刻と、受けなかった Enter の時刻 (どちらかから QUIET_MS の間の Enter は受けない)
    this.earlyAt = 0;
    this.closed = false;
    this.ticker = null;
    this.drawn = false;
    this.job = this.snap ? (JOBS.get(this.snap.id) ?? null) : null;
    this.handle = cx.focus_handle();
    this.handle.focus();
    // window は開いてもキーボードを取らないので、自分で取る。開いた直後に focus が端末へ戻ることがあるので、少し後にもう一度取る
    cx.timer.after(50, () => {
      if (!this.closed) this.handle.focus();
    });
    // 小窓に focus がある間の Ctrl+Q (keys.json の section mod:pjp-worktree-remove の pjp-worktree-remove.again)。Esc と同じに扱う
    cx.spawn(async (cx) => {
      for (;;) {
        const c = await nextCommand();
        if (c === "again" && !this.closed) this.escape(cx);
      }
    });
    if (this.job) this.tick(cx);
    // 前に残した空のフォルダを裏で片付ける (頭のコメントの「控えた空のフォルダ」。小窓の仕事とは別に流し、閉じれば打ち切られる。次に開けば続きから)
    if (!checking()) {
      cx.spawn(async () => {
        try {
          await sweepLeftovers();
        } catch {}
      });
    }
    if (!this.snap || this.job || checking()) return;
    cx.spawn(async (cx) => {
      try {
        this.info = await inspect(this.snap, this.on);
      } catch (e) {
        this.info = null;
        this.error = `調べられない: ${errText(e)}`;
      }
      if (this.closed) return;
      cx.notify();
      this.handle.focus();
    });
  }

  dismiss() {
    if (this.closed) return;
    this.closed = true;
    if (this.overlay) closeOverlay(this.overlay);
  }

  // 小窓が閉じたとき (自分で閉じた・layout の切り替え・mod.open の 2 回目・herdr-app を閉じる)。この小窓が流している仕事は、copy と一緒に
  // 打ち切られるので、止まったことを通知する (ほかの小窓が出している仕事は止まらない)
  async close() {
    this.closed = true;
    const j = this.job;
    if (j && !j.done && j.runner === this) {
      finish(j, false, `小窓が閉じたので「${PHASE_NAMES[j.phase] ?? j.phase}」の途中で止まった。残っていれば prefix の後の d か Ctrl+Q でやり直す`);
    }
  }

  // 流している仕事か (この小窓が起こし、まだ済んでいない)
  running() {
    return Boolean(this.job && !this.job.done && this.job.runner === this);
  }

  list() {
    return this.snap && this.info?.top ? targets(this.snap, this.info.top) : { list: [], kids: 0 };
  }

  // 進めない理由 (無ければ "")
  blocker() {
    if (!this.snap) return "space が見つからない (閉じたか、開く前に focus のあった space が無い)";
    const i = this.info;
    if (i === undefined) return "調べています…";
    if (i === null) return this.error || "調べられない";
    if (!i.top) return `${tilde(i.folder, i.home) || "このフォルダ"} は git の repo の中でない`;
    if (!i.linked) return `${tilde(i.top, i.home)} は worktree でない (repo の main の checkout)`;
    if (i.locked) return "この worktree には git worktree lock がかかっている (git が消すのを断る)。git worktree unlock してから";
    const odd = this.list().list.filter((x) => x.mismatch);
    if (odd.length) return `端末の住所の machine が space と合わない (${odd.map((x) => x.address).join("・")})。止めずに閉じる`;
    return "";
  }

  // Enter (enter が true)・「止めて消す」・「やり直す」
  go(cx, enter = false) {
    if (this.closed || this.busy || !this.snap) return;
    const j = this.job;
    if (j && !j.done) return;
    if (j && j.ok) return this.dismiss();
    // ほかの小窓がこの space の仕事を始めていたら、その進み具合を出す (済んだ仕事は JOBS に残らない)
    if (this.attach(cx)) return;
    if (!j && this.blocker()) return;
    // 開いてからキーが届いた小窓の Enter では、止めることも、やり直すことも始めない (ボタンは押せる)
    if (enter && this.typed) return this.refuse(cx, TYPED_NOTICE);
    const i = j ? j.info : this.info;
    this.busy = true;
    this.notice = "";
    cx.notify();
    cx.spawn(async (cx) => {
      try {
        // 開いてから増えた危うさがあれば、もう一度 Enter を求める (同梱の mod と同じ)。やり直しで worktree がもう git の外 (登録が消えて残った
        // フォルダの片付けだけが残った) なら、git の確認失敗は無視して裏セッションだけ調べ直す
        const changedNotice = await recheck(i, this.on, Boolean(j));
        if (changedNotice) this.notice = changedNotice;
        else if (!this.closed && !this.attach(cx)) this.launch(cx, i);
      } catch (e) {
        this.notice = `確かめ直せない: ${errText(e)}`;
      } finally {
        this.busy = false;
        if (!this.closed) cx.notify();
      }
    });
  }

  // この space の仕事がほかの小窓で流れていれば、それを出す (2 つ目を起こさない)。出したら true
  attach(cx) {
    const running = JOBS.get(this.snap.id);
    if (!running || running === this.job) return false;
    this.job = running;
    this.drawn = false;
    this.tick(cx);
    cx.notify();
    return true;
  }

  // 仕事を起こす (この小窓の copy の task。閉じると打ち切られるので、流している間は Esc で閉じない)
  launch(cx, info) {
    this.snap = snapshot(this.snap.id) ?? this.snap; // 開いてから足されたタブも拾う
    const job = {
      key: this.snap.id,
      runner: this,
      snap: this.snap,
      on: this.on,
      info,
      force: info.dirty || info.mods > 0,
      terms: targets(this.snap, info.top).list.map((x) => ({ ...x, state: "stopping", killing: false, error: "" })),
      bgSessions: (info.bgSessions ?? []).map((b) => ({ ...b, state: "stopping", stopping: false, error: "" })),
      phase: "stop",
      started: Date.now(),
      attempt: 0,
      closed: "",
      cleanup: false,
      done: false,
      ok: false,
      message: "",
    };
    JOBS.set(job.key, job);
    this.job = job;
    this.drawn = false;
    cx.spawn(async (cx) => work(job, cx));
    this.tick(cx);
    cx.notify();
  }

  // 仕事の進み具合を描き直す (ほかの小窓が流している仕事も出すので、仕事の側からは描き直さない)。済んだら小窓を閉じる (結果は notify で出ている)
  tick(cx) {
    if (this.ticker) return;
    this.ticker = cx.timer.every(POLL_MS, (cx) => {
      const j = this.job;
      if (!j || this.closed) return;
      if (j.done && j.ok) return this.dismiss();
      if (j.done && this.drawn) return; // 止まった仕事は 1 回描けば足りる
      this.drawn = j.done;
      cx.notify();
    });
  }

  key(e, cx) {
    const k = e.key ?? "";
    if (k !== "enter" && k !== "escape") {
      // 端末へ打つつもりのキーは読み捨てるが、届いたことは覚える (この小窓では、この後の Enter で進めない。footer の一言も替える)
      if (!this.typed && typedKey(e)) {
        this.typed = true;
        cx.notify();
      }
      return;
    }
    cx.stop_propagation();
    if (e.is_held) return;
    if (k === "escape") return this.escape(cx);
    // 開いてすぐ・受けなかった Enter から QUIET_MS の間の Enter は受けず、数え直す (キーが届いた小窓なら、go がそのわけを出す)
    const now = Date.now();
    if (!this.typed && now - Math.max(this.opened, this.earlyAt) < QUIET_MS) {
      this.earlyAt = now;
      return this.refuse(cx, EARLY_NOTICE);
    }
    this.go(cx, true);
  }

  // Enter を受けなかったわけを出す。Enter で進める形のときだけ (流している・済んだ・進めない・調べている間は、前と同じく何も出さない)
  refuse(cx, text) {
    if (this.closed || this.busy || !this.snap) return;
    const j = this.job;
    if (j && (!j.done || j.ok)) return;
    if (!j && (JOBS.has(this.snap.id) || this.blocker())) return;
    this.notice = text;
    cx.notify();
  }

  // Esc と、小窓に focus がある間の Ctrl+Q: 閉じる。流している間は閉じない (閉じると仕事が打ち切られる)
  escape(cx) {
    if (this.running()) {
      this.notice = "止めている間は閉じない。済めば自分で閉じる";
      return cx.notify();
    }
    this.dismiss();
  }

  render(cx) {
    const t = theme();
    const j = this.job;
    const i = j ? j.info : this.info;
    const s = this.snap;
    const name = s ? (spaces().find((x) => x.id === s.id)?.name ?? s.name) : "";
    const loading = !j && Boolean(s) && this.info === undefined;
    const block = j || loading ? "" : this.blocker();
    // 進めないときは一覧を出さない (わけだけを出す)
    const found = j ? { list: j.terms, kids: 0 } : block || loading ? { list: [], kids: 0 } : this.list();
    const list = found.list;
    const ours = list.filter((x) => x.why === "space");
    const others = list.filter((x) => x.why === "folder");
    const bgList = j ? j.bgSessions : block || loading ? [] : (i?.bgSessions ?? []);
    const ink = (c, fallback) => c ?? fallback ?? t.foreground;
    const stop = (_e, cx) => cx.stop_propagation(); // window は押して引くと動くので、ボタンの押下は止める

    const field = (label, value, color) =>
      h_flex()
        .gap(8)
        .items_center()
        .min_w(0)
        .child(div().w(64).flex_none().text_size(12).text_color(t.dim).child(label))
        .child(div().flex_1().min_w(0).truncate().text_color(color ?? t.foreground).child(value));
    const heading = (text) => div().pt(2).text_size(12).text_color(t.dim).child(text);
    const mark = (x) => {
      if (!j) return div().size(8).mx(1).rounded(4).flex_none().bg(x.status === "working" ? ink(t.working) : x.status === "blocked" ? ink(t.blocked) : t.dim);
      if (x.state === "stopped") return div().w(10).flex_none().text_color(ink(t.done, t.accent)).child("✓");
      if (j.done) return div().w(10).flex_none().text_color(ink(t.blocked)).child("✗");
      return div().w(10).flex_none().text_color(ink(t.working, t.accent)).frames(SPINNER, 90);
    };
    const where = (x) =>
      x.why === "space" ? (x.tab ? `タブ ${x.tab.index}` : "ペインなし") : x.space ? `space ${x.space}` : "ペインなし";
    const termRow = (x, k) =>
      h_flex()
        .id(`pwr-t-${k}`)
        .h(22)
        .gap(8)
        .items_center()
        .min_w(0)
        .tooltip(x.cwd ? tilde(x.cwd, i?.home) : x.address)
        .child(mark(x))
        .child(div().w(84).flex_none().truncate().text_color(t.foreground).child(x.address))
        .child(
          div()
            .flex_1()
            .min_w(0)
            .truncate()
            .text_color(x.error ? ink(t.blocked) : t.muted)
            .child([x.program, x.title].filter(Boolean).join(" · ") + (x.error ? ` (${x.error})` : "") || "端末"),
        )
        .child(div().flex_none().text_size(11.5).text_color(t.dim).child(where(x)));

    const bgMark = (b) => {
      if (!j) {
        const act = bgActivity(b);
        return div().size(8).mx(1).rounded(4).flex_none().bg(act === "working" ? ink(t.working) : act === "blocked" ? ink(t.blocked) : t.dim);
      }
      if (b.state === "stopped") return div().w(10).flex_none().text_color(ink(t.done, t.accent)).child("✓");
      if (j.done) return div().w(10).flex_none().text_color(ink(t.blocked)).child("✗");
      return div().w(10).flex_none().text_color(ink(t.working, t.accent)).frames(SPINNER, 90);
    };
    const bgRow = (b, k) =>
      h_flex()
        .id(`pwr-bg-${k}`)
        .h(22)
        .gap(8)
        .items_center()
        .min_w(0)
        .tooltip(`${b.account} · PID ${b.pid ?? "-"} · ${b.cwd ? tilde(b.cwd, i?.home) : b.id}`)
        .child(bgMark(b))
        .child(div().w(84).flex_none().truncate().text_color(t.foreground).child(b.id))
        .child(
          div()
            .flex_1()
            .min_w(0)
            .truncate()
            .text_color(b.error ? ink(t.blocked) : t.muted)
            .child((b.name || "裏セッション") + (b.error ? ` (${b.error})` : "")),
        )
        .child(div().flex_none().text_size(11.5).text_color(t.dim).child(`claude · ${b.account}`));

    // 進み具合の行 (仕事を始めた後)
    const stepRow = ([key, label]) => {
      const at = PHASES.indexOf(j.phase);
      const k = PHASES.indexOf(key);
      const warned = key === "close" && j.closed && j.closed !== "closed" && j.closed !== "gone";
      // 警告で終えた仕事 (空のフォルダが残った) は、止まった行も ✗ でなく ! にする
      const state = j.ok || k < at ? (warned ? "warned" : "done") : k === at ? (j.done ? (j.warned ? "warned" : "failed") : "now") : "todo";
      const icon =
        state === "done"
          ? div().w(12).flex_none().text_color(ink(t.done, t.accent)).child("✓")
          : state === "warned"
            ? div().w(12).flex_none().text_color(ink(t.working, t.accent)).child("!")
            : state === "failed"
              ? div().w(12).flex_none().text_color(ink(t.blocked)).child("✗")
              : state === "now"
                ? div().w(12).flex_none().text_color(ink(t.working, t.accent)).frames(SPINNER, 90)
                : div().w(12).flex_none().text_color(t.dim).child("·");
      return h_flex()
        .gap(8)
        .items_center()
        .child(icon)
        .child(div().flex_1().min_w(0).truncate().text_color(state === "todo" ? t.dim : t.foreground).child(label));
    };
    const steps = () => {
      const stoppedTerms = j.terms.filter((x) => x.state === "stopped").length;
      const stoppedBg = j.bgSessions.filter((b) => b.state === "stopped").length;
      const sec = Math.min(STOP_LIMIT_MS, Date.now() - j.started) / 1000;
      const waiting = j.phase === "stop" && !j.done ? ` · ${Math.floor(sec)} 秒 (上限 ${STOP_LIMIT_MS / 1000} 秒)` : "";
      const again = (phase) => (j.phase === phase && j.attempt > 1 ? ` (${j.attempt} 回目)` : "");
      const closed = j.closed === "gone" ? " (端末が終わって herdr-app が閉じた)" : j.closed && j.closed !== "closed" ? ` (${j.closed})` : "";
      const stopLabel = j.bgSessions.length
        ? `端末・裏セッションを止める (${stoppedTerms + stoppedBg}/${j.terms.length + j.bgSessions.length})${waiting}`
        : `${PHASE_NAMES.stop} (${stoppedTerms}/${j.terms.length})${waiting}`;
      return [
        ["stop", stopLabel],
        ["close", `${PHASE_NAMES.close}${closed}`],
        ["remove", `${PHASE_NAMES.remove}${again("remove")}`],
        ...(j.cleanup
          ? [["cleanup", `git の登録が消えて${PHASE_NAMES.cleanup}${again("cleanup")}${j.warned ? (j.leftover === true ? " (空のフォルダを控えた)" : " (空のフォルダが残った)") : ""}`]]
          : []),
      ];
    };

    const warns = [];
    if (i?.dirty) warns.push("未 commit の変更がある。消すと無くなる");
    if (i?.unpushed?.length) warns.push(`submodule ${i.unpushed.join(", ")} に、どこにも push していない commit がある。消すと無くなる`);
    if (!j) {
      const busyAgents = list.filter((x) => x.status === "working" || x.status === "blocked").length;
      if (busyAgents) warns.push(`作業中か答え待ちのエージェントが ${busyAgents} つある。止めると、その作業も止まる`);
      const busyBg = bgList.filter((b) => bgActivity(b) !== null).length;
      if (busyBg) warns.push(`作業中か答え待ちの Claude Code 裏セッションが ${busyBg} つある。claude stop で止める (会話履歴は残り再開できる)`);
      const elsewhere = others.filter((x) => x.space);
      if (elsewhere.length) {
        const names = [...new Set(elsewhere.map((x) => x.space))].join("・");
        warns.push(`ほかの space (${names}) の端末も ${elsewhere.length} つ止める (フォルダがこの worktree の中にある)`);
      }
      if (i?.top && s?.folder && !inside(s.folder, i.top)) {
        warns.push(`space を作ったフォルダ (${tilde(s.folder, i.home)}) はこの worktree の外。最初の端末の今のフォルダの worktree を消す`);
      }
    }

    const button = (id, label, primary, onClick) =>
      h_flex()
        .id(id)
        .h(30)
        .px(12)
        .items_center()
        .rounded(7)
        .border_1()
        .border_color(primary ? t.solid : t.input)
        .bg(primary ? t.solid : t.raised)
        .text_color(primary ? t.solid_foreground : t.foreground)
        .cursor_pointer()
        .hover((st) => st.opacity(0.88))
        .on_mouse_down("left", stop)
        .on_click((_e, cx) => onClick(cx))
        .child(label);
    const spin = (text) =>
      h_flex().gap(6).items_center().text_size(11.5).text_color(t.dim).child(div().frames(SPINNER, 90)).child(text);
    const footer = () => {
      if (j && !j.done) return spin(this.running() ? "止めている間は閉じない。済めば自分で閉じて知らせる" : "別の小窓が流している。esc で閉じても止まらない");
      if (j && !j.ok) {
        return h_flex()
          .gap(8)
          .items_center()
          .child(div().flex_1().text_size(11.5).text_color(t.dim).child(this.typed ? "キーを打ったので ↵ では進めない · esc 閉じる" : "↵ やり直す · esc 閉じる"))
          .child(button("pwr-close", "閉じる", false, () => this.dismiss()))
          .child(button("pwr-retry", "やり直す", true, (cx) => this.go(cx)));
      }
      if (this.busy) return spin("確かめ直しています…");
      if (block || loading) return div().text_size(11.5).text_color(t.dim).child("esc 閉じる");
      return h_flex()
        .gap(8)
        .items_center()
        .child(div().flex_1().text_size(11.5).text_color(t.dim).child(this.typed ? "キーを打ったので ↵ では進めない · esc 取り消す" : "↵ 止めて消す · esc 取り消す"))
        .child(button("pwr-cancel", "取り消す", false, () => this.dismiss()))
        .child(button("pwr-go", "止めて消す", true, (cx) => this.go(cx)));
    };

    const body = v_flex()
      .id("pwr-list")
      .flex_1()
      .min_h(0)
      .gap(2)
      .overflow_y_scrollbar()
      .when(Boolean(j), (el) => el.children(steps().map(stepRow)).child(heading(`止める端末 (${list.length})`)))
      .when(!j && !loading && !block, (el) => el.child(heading(ours.length ? `止める端末 (${ours.length})` : "止める space の端末は無い")))
      .children((j ? list : ours).map((x, k) => termRow(x, k)))
      .when(!j && others.length > 0, (el) =>
        el.child(heading(`worktree の中にいるほかの端末も止める (${others.length})`)).children(others.map((x, k) => termRow(x, ours.length + k))),
      )
      .when(bgList.length > 0, (el) =>
        el
          .child(heading(j ? `止める Claude Code の裏セッション (${bgList.length})` : `Claude Code の裏セッションも止める (${bgList.length})`))
          .children(bgList.map((b, k) => bgRow(b, k))),
      )
      .when(!j && found.kids > 0, (el) =>
        el.child(div().pt(2).text_size(11.5).text_color(t.dim).child(`ほかに、止める端末が hc run で起こした端末が ${found.kids} つある (--outlive-parent でなければ一緒に終わる)`)),
      );

    return v_flex()
      .id("pjp-worktree-remove")
      .track_focus(this.handle)
      .on_key_down((e, cx) => this.key(e, cx))
      .size_full()
      .min_h(0)
      .p(18)
      .gap(10)
      .rounded(8)
      .bg(t.popover)
      .text_size(13)
      .child(
        h_flex()
          .items_center()
          .child(div().flex_1().text_size(15).font_semibold().text_color(t.foreground).child("space の端末を閉じて worktree を消す"))
          .child(div().text_size(11).text_color(t.dim).child(this.running() ? "" : "Esc")),
      )
      .child(
        v_flex()
          .gap(3)
          .child(field("space", s ? `${name}${this.on ? ` (machine ${this.on})` : ""}` : "-"))
          .child(field("worktree", i?.top ? tilde(i.top, i.home) : i === undefined && s ? "…" : "-"))
          .child(field("branch", i?.linked ? `${i.branch ?? "(detached HEAD)"} (消さずに残す)` : "-", t.muted)),
      )
      .when(loading, (el) => el.child(spin("調べています…")))
      .when(Boolean(block), (el) => el.child(div().text_color(ink(t.blocked)).child(block)))
      .child(body)
      .children(warns.map((w) => div().text_size(12).text_color(ink(t.blocked)).child(w)))
      .when(Boolean(j?.done && !j.ok), (el) => el.child(div().text_color(j.warned ? ink(t.working, t.accent) : ink(t.blocked)).child(j.message)))
      .when(Boolean(this.notice), (el) => el.child(div().text_color(ink(t.working, t.accent)).child(this.notice)))
      .child(footer());
  }
}
