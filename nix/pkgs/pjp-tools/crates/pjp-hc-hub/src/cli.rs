//! `pjp hub` の引数と、command への振り分け。

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;
use std::time::Duration;

use pjp_core::exit;

use crate::child_watch;
use crate::compact_guard::{self, dispatch};
use crate::flavor::Flavor;
use crate::guard::{self, Decision};
use crate::{
    bake, handoff, handoff_wait, hello, init, panel, panel_check, panel_edit, panel_marks,
    panel_push,
};

const USAGE: &str = "\
pjp hub — herdr-app と hc のハブ (pjp-hc-hub)・Orca のハブ (pjp-orca-hub)・T3 Code のハブ (pjp-t3-hub) の道具

使い方:
  pjp hub init [--dir DIR] [--flavor hc|orca|t3] [--check]
                                       DIR をハブにする。打ち直すと雛形との差だけを直す。--flavor はハブの種類で、hc (既定) は
                                       herdr-app と hc のハブ (DIR の既定は ~/h)、orca は Orca のハブ (DIR の既定は ~/o)、t3 は
                                       T3 Code のハブ (DIR の既定は ~/t3-hub)
  pjp hub check [--dir DIR] [--flavor hc|orca|t3]
                                       書かずに雛形との差を出す (差があれば終了コード 1)。init --check と同じ
  pjp hub guard                        Claude Code / Antigravity / Codex CLI の PreToolUse の hook (stdin の JSON を読む。ハブの .claude/settings.json・.agents/hooks.json・.codex/hooks.json が登録する)
  pjp hub hello                        ハブの会話の始めの点検 (ハブの中か・雛形・この端末・hc の machine。
                                       Orca の会話では Orca の worktree・Orca・Orca の repo の登録。T3 Code の会話では T3 のスレッド・
                                       T3 のリンク・T3 の設定)
  pjp hub handoff-argv [--selector | --yes] [--cli claude|agy|codex]
                       [--account default|<名前>] [--permission <値>]
                       [--effort <値>] [--model <値>] [--prompt <TEXT>]
                                       ハブから新しい集約会話へ話題を切り離す (handoff) ときの agent-selector 起動引数を、
                                       明示引数 > ~/.config/pjp/hub.toml の [handoff.<cli>] > [handoff] > 親ハブ環境の順で解決し、
                                       1 行の JSON ({\"mode\":\"auto\"|\"selector\",\"cli\":...,\"argv\":[...]}) で出す
  pjp hub handoff-wait --dir WORKTREE --cli claude|agy|codex [--timeout SECONDS] [--json]
                                       切り離した会話の端末 (cwd が WORKTREE。handoff のために切った worktree の絶対パス) が現れて
                                       動き出すのを、SECONDS 秒 (既定 30) まで待つ。エージェントが最初に出すフォルダの信頼の確認だけは
                                       1 回だけ自動で承認し、ほかの確認の画面には答えない。--json は 1 行の JSON
                                       ({\"status\":\"ready\"|\"other_prompt\"|\"timeout\"|\"exited\",\"address\":...,\"cli\":...,
                                       \"trust_approved\":...,\"agent\":...,\"agent_state\":...,\"screen\":...}) で出す。status の 4 つは
                                       どれも終了コード 0、hc が無い・落ちたら 1、引数の誤りは 2
  pjp hub bake PANEL ID... --out DIR [--home HOME]
                                       panel.json (PANEL) の image の節 ID の図に marks の動きを焼いた写しを DIR に書き、
                                       図のキャプションを出す (panel の外にも図を上げる・見せるため)。ID にミニ絵の
                                       図のパス (fig/mini-x.svg) を渡すと、焼かずに写す
  pjp hub panel open --scratchpad DIR [--dry-run]
                                       panel を開く: DIR (この会話の scratchpad の絶対パス) の hub-panel/panel.json (正本) に
                                       初めの中身を書き (無いときだけ)、正本を出す (下の push)。herdr-app のハブでは、写し
                                       (hub-panel/herdr-app/panel.json) を読むまとめのペインを、この端末のペインを割って左に
                                       開き、控え (DIR/hub-panel-panes.json) と label pjp.panel (正本) を書く。もう開いていれば
                                       開かない (欠けた控えと label だけを埋める)。正本を直に読む前の形のまとめは、閉じて写しで
                                       開き直す。Orca の会話では、cc-pages の会話のトップを Orca のタブで右に開いて控える
                                       (DIR/hub-panel-tab.json。控えがあれば開かない)
  pjp hub panel push --scratchpad DIR  正本 (DIR/hub-panel/panel.json) を確かめ (誤りがあれば、どこにも出さずに終了コード 1)、
                                       押したが送っていない段を知らせ、ユーザーが × を付けた節と項目を正本からも外し、進み具合の木に
                                       足りない子と PR の行を足し、herdr-app の panel の写しと cc-pages の会話のトップに出す (同じ
                                       ディレクトリの pjp-mark で pjp mark panel '<正本>' を打つ)。足し分と pjp.ticket があれば Q&A の
                                       差分もチケットへ追記する。最後の行が会話のトップの URL
  pjp hub panel qa --scratchpad DIR --q '<問いの要旨>' (--a-file FILE | --checking '<何を調べているか>')
  pjp hub panel qa --scratchpad DIR --id ID (--a-file FILE | --checking …)
  pjp hub panel qa --scratchpad DIR --append ID --q '<追いの問いの要旨>' (--a-file FILE | --checking …)
                                       正本の Q&A の節に項目を足して出す (上から: 新しい問い・その項目の答えの書き換え・追いの問い)。
                                       FILE は答えの markdown (- は標準入力)。新しい項目は節の頭に開いて足し、ほかを畳む。節が
                                       無ければ一番上に作る。--checking は「調べている」にし、答えは --id (新しい問い) か、同じ --q の
                                       --append (追いの問い) で替わる
  pjp hub panel memo --scratchpad DIR --label '<何の情報か>' [--value '<値>'] [--detail-file FILE] [--parent ID]
                                       正本のメモの節 (進み具合の木のすぐ下) に項目を足して出す。--parent を省くと節の頭に足し、
                                       --parent ID を渡すと一致する親メモの children 末尾に足す
  pjp hub panel marks --scratchpad DIR mod のペインが書いた印 (消す印 panel.dismiss.json・段を押した印 panel.steps.json) を、
                                       ペインが読むファイル (写し。前の形のペインなら正本) の隣から読み、1 行の JSON で出す。欄は
                                       files・dismissed・pressed (印のまま) と pending (送っていない押した印のうち、正本に今もある段の
                                       answer。答えの無い merge の段は、下の open の PR から作って比べる)
  pjp hub panel questions --scratchpad DIR [--open | --close] [--dry-run]
                                       この端末の問いのペイン (role questions) を hc の doc herdr-app から引いて出し、控えの
                                       questions を合わせる。--open は無ければ端末のペインを割って右に開き (panel.json の
                                       questions が空なら開かない)、--close は問いのペインを全部閉じて控えを null にする
  pjp hub panel refocus --scratchpad DIR [--minutes N]
                                       ユーザーがこの会話の tab に来るまで待ち (既定 60 分)、キーボードが panel のペインに
                                       あれば端末のペインへ戻す (見ていない tab で開いたときに、裏で流す)
  pjp hub panel check PANEL            panel.json (PANEL) を欄の決まり (mod pjp-hub-panel が読む欄の名前・型・要る欄) に照らし、
                                       誤り (要る欄が無い・型が違う・知らない type の節) と警告 (決まりに無い欄。mod は読まずに
                                       捨てる) を 1 行ずつ、節と項目の id と欄の名前つきで出す。誤りがあれば終了コード 1
                                       (JSON として読めないときも)、警告だけなら 0、ファイルを読めなければ 2
  pjp hub compact-guard pre-invocation|stop
                                       Antigravity CLI (agy) の長大コンテキスト早期警告・反復ブレーキ (行/行内)・
                                       ターン間ループ 2 段階介入 (PreInvocation) と、ハブ向け自動 /compact・hc 子停止時の
                                       親ハブ異常通知トリガ (Stop)。stdin の JSON を読み、常に終了コード 0 で返す
  pjp hub compact-guard auto-compact --backend orca|hc --target ID
                                       compact-guard stop が切り離し起動する裏プロセス (ハブ端末の idle 確認後に /compact を送信)
  pjp hub compact-guard notify-parent --terminal ID --reason REASON
                                       compact-guard stop が切り離し起動する裏プロセス (hc 子の異常停止を親ハブへ 1 回通知)
  pjp hub child-watch stop [--agent agy|claude|codex]
                                       Stop hook (既定 --agent agy)。常に終了コード 0 (fail-open。agy は {\"decision\":\"allow\"}、claude/codex は空出力) で、
                                       ~/h ハブに未片付けの live な子がいるときだけ切り離し裏監視 (child-watch watch) を起動する
  pjp hub child-watch watch --hub ID --children-file PATH [--state-dir DIR] [--interval-ms N] [--timeout-ms N]
                                       child-watch stop が切り離し起動する裏プロセス (ハブホスト側から子の状態遷移を定期監視し、
                                       ハブが idle になってからローカル hc send で起こす)

hello は、T3 Code の会話 (env に HC_TERMINAL_ID が無く T3CODE_THREAD_ID がある) では、この端末の代わりに T3 のスレッド・
T3 のリンク (子のスレッドを立てる先。T3CODE_CLI_PATH の t3 environment list)・T3 の設定 (~/.claude/t3/ のファイルと
T3 の Launch arguments) を見る。Orca の会話 (env に HC_TERMINAL_ID が無く ORCA_WORKTREE_ID がある。T3 Code の env より先に
見る) では、この端末と hc の machine の代わりに Orca の worktree (orca worktree current)・Orca (orca status)・Orca の repo の
登録 (orca repo list に Orca のハブがあるか) を見る。

init は git init・決まりのファイル 6 つ (AGENTS.md・CLAUDE.md・.claude/settings.json・.agents/hooks.json・.codex/hooks.json・.gitignore。
中身はハブの種類ごと。hook は、Orca のハブでは guard・発言時の pjp mq の未読・ターンの終わりの cc-pages の panel、T3 Code のハブでは guard だけ)・git config pjp.devtracker.repo (DIR の頭のホームを ~ にしたもの) と
pjp.hub.skill (pjp-hc-hub・pjp-orca-hub・pjp-t3-hub)・署名しない commit をする。別の repo の中・remote を持つ repo・
ハブの worktree・ほかの skill のハブ (ほかの種類のハブなら、その --flavor を添える)・まだハブでないのに雛形の外のものがある
場所では、何も書かずに止まる (終了コード 1)。

bake は節の src の図を、PANEL のフォルダ (正本の形 fig/x.svg) から読み、無ければ前の形として HOME (既定は HERDR_APP_HOME →
XDG_CONFIG_HOME/herdr-app → ~/.config/herdr-app) の pjp-hub-panel-media から読み、flow・pulse・dot を CSS の動きに、label を字にして、
図と同じ名前で DIR に書く (panel の図は書き換えない)。写しの根の width・height は表に出る大きさ (節の width・height・ミニ絵の 200x80) に
戻す。DIR は scratchpad の、panel.json のフォルダ (とその中) と HOME の外にする (中なら終了コード 2)。写せないものがあれば終了コード 1。!! の行は panel の図のずれと
読みにくさ (粗い図 (根が表に出る大きさの 4 倍より小さい)・10 px より小さい字・形の多いミニ絵・図の箱と線からずれた marks・100 ms より短いか 24 時間より長い period
(秒で書いた 1.6 など。mod と同じく 100・86400000 で焼く) も。直す)、note: の行は知らせ。

panel open は、panel を使えるハブ (hc の端末の中・ハブの中・herdr-app の home に mod pjp-hub-panel の main.js・PATH に herdr-app と、
Windows では pwsh 7.3 以降) でだけ開く。使えなければ「panel は使わない: <わけ>」と出して何もしない (終了コード 0。T3 Code の会話・mod の
無いハブ・pwsh 5.1 しか無い Windows のハブ)。開いているかは hc の doc herdr-app (herdr-app がこのマシンの tab のペインを書く) の、この端末へ
向いたまとめで見る。別の panel.json で開いていれば開かずに終了コード 1 (開き直す手は skill の references/panel-open.md)。開けなかった・
控えか label を書けなかったら終了コード 1、引数の誤りは 2。--dry-run は読むだけで、書かず・割らずに、することを出す。

panel questions は、問いのペインを控えでなく doc で見る (問いのペインはまとめのペインの「開く」のボタンからも開くので、控えに
無いことがある)。doc を読めないときだけ控えを当てにする。開けなかった・閉じられなかった・控えを書けなかった・--open で questions が
空なら終了コード 1。
";

/// `pjp hub <args>…` を打ち、終了コードを返す。
pub fn main(args: Vec<OsString>) -> ExitCode {
    let mut args = args.into_iter();
    let Some(sub) = args.next() else {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    };
    let rest: Vec<OsString> = args.collect();
    match sub.to_str() {
        Some("-h" | "--help" | "help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("init") => init_command("pjp hub init", &rest, false),
        Some("check") => init_command("pjp hub check", &rest, true),
        Some("guard") => guard_command(&rest),
        Some("hello") => hello_command(&rest),
        Some("handoff-argv") => handoff_argv_command(&rest),
        Some("handoff-wait") => handoff_wait_command(&rest),
        Some("bake") => bake_command(&rest),
        Some("panel") => panel_command(&rest),
        Some("compact-guard") => compact_guard_command(&rest),
        Some("child-watch") => child_watch_command(&rest),
        _ => usage_error(
            "pjp hub",
            &format!("知らない command: {}", sub.to_string_lossy()),
        ),
    }
}

fn usage_error(prog: &str, message: &str) -> ExitCode {
    eprintln!("{prog}: {message}");
    eprint!("{USAGE}");
    ExitCode::from(exit::CONFIG)
}

/// `init` / `check` の引数。None は --help を出したとき。
fn parse_init(args: &[OsString], check: bool) -> Result<Option<init::Options>, String> {
    let mut opts = init::Options {
        dir: None,
        flavor: Flavor::default(),
        check,
    };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.to_str() {
            Some("--dir") => {
                let v = args.get(i + 1).ok_or("--dir に DIR を渡す")?;
                opts.dir = Some(v.clone());
                i += 2;
                continue;
            }
            Some(s) if s.starts_with("--dir=") => {
                opts.dir = Some(OsString::from(&s["--dir=".len()..]));
            }
            Some("--flavor") => {
                let v = args.get(i + 1).and_then(|v| v.to_str()).unwrap_or("");
                opts.flavor = flavor_of(v)?;
                i += 2;
                continue;
            }
            Some(s) if s.starts_with("--flavor=") => {
                opts.flavor = flavor_of(&s["--flavor=".len()..])?;
            }
            Some("--check") => opts.check = true,
            Some("-h" | "--help") => return Ok(None),
            _ => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        }
        i += 1;
    }
    if opts.dir.as_ref().is_some_and(|d| d.is_empty()) {
        return Err("--dir に DIR を渡す".to_owned());
    }
    Ok(Some(opts))
}

/// `--flavor` の値。知らない値を断る文は、Windows の runner が前の版の道具 (新しい種類を知らない) の印として読む。
fn flavor_of(name: &str) -> Result<Flavor, String> {
    Flavor::from_name(name).ok_or_else(|| {
        let names: Vec<&str> = Flavor::ALL.iter().map(|f| f.name()).collect();
        // dotfiles-ref.LINT.IfChange(flavor-refusal)
        format!(
            "--flavor に {} のどれかを渡す (渡したのは {name:?})",
            names.join("・")
        )
        // dotfiles-ref.LINT.ThenChange(win/runner/src/steps/hc_hub.rs:flavor-refusal)
    })
}

fn init_command(prog: &str, args: &[OsString], check: bool) -> ExitCode {
    match parse_init(args, check) {
        Ok(Some(opts)) => exit::finish(prog, init::run(&opts)),
        Ok(None) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => usage_error(prog, &message),
    }
}

/// hook。何があっても終了コード 0 (2 で終わると Claude Code は書き込みを全部止める)。
fn guard_command(args: &[OsString]) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if let Some(a) = args.first() {
        eprintln!(
            "pjp hub guard: 引数は取りません ({} は見ずに、hook として動きます)",
            a.to_string_lossy()
        );
    }
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        eprintln!(
            "pjp hub guard: Claude Code の hook から打つ (stdin に hook の JSON を渡す)。端末からは読まずに通す"
        );
        return ExitCode::SUCCESS;
    }
    let mut input = Vec::new();
    if let Err(e) = stdin.read_to_end(&mut input) {
        eprintln!("pjp hub guard: stdin を読めないので通す ({e})");
        return ExitCode::SUCCESS;
    }
    let (fmt, decision) = guard::evaluate(&input, &guard::Context::from_env());
    if let Decision::Note(note) = &decision {
        eprintln!("pjp hub guard: {note}");
    }
    if let Some(line) = guard::stdout_json(fmt, &decision) {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    ExitCode::SUCCESS
}

/// `bake` の引数。None は --help を出したとき。
fn parse_bake(args: &[OsString]) -> Result<Option<bake::Options>, String> {
    let mut positional: Vec<OsString> = Vec::new();
    let mut out: Option<OsString> = None;
    let mut home: Option<OsString> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.to_str() {
            Some(flag @ ("--out" | "--home")) => {
                let v = args
                    .get(i + 1)
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| format!("{flag} に DIR を渡す"))?;
                if flag == "--out" {
                    out = Some(v.clone());
                } else {
                    home = Some(v.clone());
                }
                i += 2;
                continue;
            }
            Some(s) if s.starts_with("--out=") => out = Some(OsString::from(&s["--out=".len()..])),
            Some(s) if s.starts_with("--home=") => {
                home = Some(OsString::from(&s["--home=".len()..]));
            }
            Some("-h" | "--help") => return Ok(None),
            Some(s) if s.starts_with('-') => return Err(format!("知らない引数: {s}")),
            _ => positional.push(a.clone()),
        }
        i += 1;
    }
    let mut positional = positional.into_iter();
    let panel = positional
        .next()
        .ok_or("panel.json のパスと、焼く image の節の id を渡す")?;
    let ids: Vec<String> = positional
        .map(|id| id.to_string_lossy().into_owned())
        .collect();
    if ids.is_empty() {
        return Err("焼く image の節の id を 1 つ以上渡す".to_owned());
    }
    let out = out
        .filter(|o| !o.is_empty())
        .ok_or("--out に写しを書くディレクトリ (scratchpad) を渡す")?;
    if home.as_ref().is_some_and(|h| h.is_empty()) {
        return Err("--home に herdr-app の home を渡す".to_owned());
    }
    Ok(Some(bake::Options {
        panel: panel.into(),
        ids,
        out: out.into(),
        home: home.map(Into::into),
    }))
}

fn bake_command(args: &[OsString]) -> ExitCode {
    match parse_bake(args) {
        Ok(Some(opts)) => exit::finish("pjp hub bake", bake::run(&opts)),
        Ok(None) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => usage_error("pjp hub bake", &message),
    }
}

/// `panel open`・`push`・`qa`・`memo`・`marks`・`questions`・`refocus`・`check` の引数。None は --help を出したとき。
#[derive(Debug, Clone, PartialEq, Eq)]
enum PanelArgs {
    Open(panel::OpenOptions),
    Push(panel_push::PushOptions),
    Marks(panel_marks::MarksOptions),
    Qa(panel_edit::QaOptions),
    Memo(panel_edit::MemoOptions),
    Questions(panel::QuestionsOptions),
    Refocus(panel::RefocusOptions),
    Check(std::path::PathBuf),
}

/// `panel check PANEL` の引数を読む。
fn parse_panel_check(rest: &[OsString]) -> Result<Option<PanelArgs>, String> {
    let mut panel: Option<&OsString> = None;
    for a in rest {
        match a.to_str() {
            Some("-h" | "--help") => return Ok(None),
            Some(s) if s.starts_with('-') && s != "-" => {
                return Err(format!("知らない引数: {s}"));
            }
            _ if panel.is_some() => return Err("panel.json のパスは 1 つだけ渡す".to_owned()),
            _ => panel = Some(a),
        }
    }
    let panel = panel
        .filter(|p| !p.is_empty())
        .ok_or("panel check の後に panel.json のパスを渡す")?;
    Ok(Some(PanelArgs::Check(panel.into())))
}

/// `panel qa`・`panel memo` の引数を読む (`memo` は memo か)。None は --help を出したとき。
fn parse_panel_edit(memo: bool, rest: &[OsString]) -> Result<Option<PanelArgs>, String> {
    let mut given: Vec<(String, String)> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i]
            .to_str()
            .ok_or_else(|| format!("知らない引数: {}", rest[i].to_string_lossy()))?;
        if matches!(a, "-h" | "--help") {
            return Ok(None);
        }
        let (flag, value) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_owned(), v.to_owned()),
            _ => {
                i += 1;
                let v = rest
                    .get(i)
                    .ok_or_else(|| format!("{a} に値を渡す"))?
                    .to_str()
                    .ok_or_else(|| format!("{a} の値を字として読めない"))?;
                (a.to_owned(), v.to_owned())
            }
        };
        let known: &[&str] = if memo {
            &[
                "--scratchpad",
                "--label",
                "--value",
                "--detail-file",
                "--parent",
            ]
        } else {
            &[
                "--scratchpad",
                "--q",
                "--a-file",
                "--checking",
                "--id",
                "--append",
            ]
        };
        if !known.contains(&flag.as_str()) {
            return Err(format!("知らない引数: {flag}"));
        }
        if given.iter().any(|(f, _)| *f == flag) {
            return Err(format!("{flag} は 1 回だけ渡す"));
        }
        if value.is_empty() && flag != "--value" {
            return Err(format!("{flag} の値が空"));
        }
        given.push((flag, value));
        i += 1;
    }
    let mut take = |flag: &str| {
        given
            .iter()
            .position(|(f, _)| f == flag)
            .map(|i| given.remove(i).1)
            .filter(|v| !v.is_empty())
    };
    let text = |v: String| {
        if v == "-" {
            panel_edit::Text::Stdin
        } else {
            panel_edit::Text::File(v.into())
        }
    };
    let scratchpad: std::path::PathBuf = take("--scratchpad")
        .ok_or("--scratchpad にこの会話の scratchpad の絶対パスを渡す")?
        .into();
    if memo {
        return Ok(Some(PanelArgs::Memo(panel_edit::MemoOptions {
            scratchpad,
            label: take("--label").ok_or("--label に何の情報かを渡す")?,
            value: take("--value"),
            detail: take("--detail-file").map(text),
            parent: take("--parent"),
        })));
    }
    let q = take("--q");
    let (id, append) = (take("--id"), take("--append"));
    let a = match (take("--a-file"), take("--checking")) {
        (Some(f), None) => text(f),
        (None, Some(what)) => panel_edit::Text::Checking(what),
        _ => {
            return Err("--a-file (答えの markdown のファイル。- は標準入力) か --checking (何を調べているか) のどちらか 1 つを渡す".to_owned());
        }
    };
    let edit = match (id, append, q) {
        (None, None, Some(q)) => panel_edit::QaEdit::Add { q, a },
        (Some(id), None, None) => panel_edit::QaEdit::Update { id, a },
        (None, Some(id), Some(q)) => panel_edit::QaEdit::Append { id, q, a },
        _ => {
            return Err(
                "新しい項目は --q、答えの書き換えは --id、追いの問いは --append と --q を渡す"
                    .to_owned(),
            );
        }
    };
    Ok(Some(PanelArgs::Qa(panel_edit::QaOptions {
        scratchpad,
        edit,
    })))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelSub {
    Open,
    Push,
    Marks,
    Questions,
    Refocus,
}

/// `panel …` の引数を読む。
fn parse_panel(args: &[OsString]) -> Result<Option<PanelArgs>, String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err(
            "panel の後に open・push・qa・memo・marks・questions・refocus・check のどれかを渡す"
                .to_owned(),
        );
    };
    let which = match sub.to_str() {
        Some("open") => PanelSub::Open,
        Some("push") => PanelSub::Push,
        Some("marks") => PanelSub::Marks,
        Some("questions") => PanelSub::Questions,
        Some("refocus") => PanelSub::Refocus,
        Some("check") => return parse_panel_check(rest),
        Some("qa") => return parse_panel_edit(false, rest),
        Some("memo") => return parse_panel_edit(true, rest),
        Some("-h" | "--help") => return Ok(None),
        _ => {
            return Err(format!(
                "知らない panel の command: {} (open・push・qa・memo・marks・questions・refocus・check)",
                sub.to_string_lossy()
            ));
        }
    };
    let mut scratchpad: Option<OsString> = None;
    let mut dry_run = false;
    let mut minutes: u64 = 60;
    let mut action = panel::QuestionsAction::Show;
    let mut i = 0;
    while i < rest.len() {
        let a = &rest[i];
        let (flag, inline) = match a.to_str() {
            Some(s) if s.starts_with("--") && s.contains('=') => {
                let (f, v) = s.split_once('=').unwrap_or((s, ""));
                (f.to_owned(), Some(OsString::from(v)))
            }
            Some(s) => (s.to_owned(), None),
            None => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        };
        let mut value = || -> Result<OsString, String> {
            if let Some(v) = &inline {
                return Ok(v.clone());
            }
            i += 1;
            rest.get(i)
                .cloned()
                .ok_or_else(|| format!("{flag} に値を渡す"))
        };
        match flag.as_str() {
            "--scratchpad" => scratchpad = Some(value()?),
            "--minutes" if which == PanelSub::Refocus => {
                let v = value()?;
                minutes = v
                    .to_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|m| (1..=600).contains(m))
                    .ok_or_else(|| {
                        format!("--minutes は 1 から 600 の整数: {}", v.to_string_lossy())
                    })?;
            }
            "--dry-run"
                if matches!(which, PanelSub::Open | PanelSub::Questions) && inline.is_none() =>
            {
                dry_run = true;
            }
            "--open" | "--close" if which == PanelSub::Questions && inline.is_none() => {
                if action != panel::QuestionsAction::Show {
                    return Err("--open と --close はどちらか 1 つ".to_owned());
                }
                action = if flag == "--open" {
                    panel::QuestionsAction::Open
                } else {
                    panel::QuestionsAction::Close
                };
            }
            "-h" | "--help" => return Ok(None),
            _ => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        }
        i += 1;
    }
    let scratchpad = scratchpad
        .filter(|s| !s.is_empty())
        .ok_or("--scratchpad にこの会話の scratchpad の絶対パスを渡す")?;
    Ok(Some(match which {
        PanelSub::Open => PanelArgs::Open(panel::OpenOptions {
            scratchpad: scratchpad.into(),
            dry_run,
        }),
        PanelSub::Push => PanelArgs::Push(panel_push::PushOptions {
            scratchpad: scratchpad.into(),
        }),
        PanelSub::Marks => PanelArgs::Marks(panel_marks::MarksOptions {
            scratchpad: scratchpad.into(),
        }),
        PanelSub::Questions => PanelArgs::Questions(panel::QuestionsOptions {
            scratchpad: scratchpad.into(),
            action,
            dry_run,
        }),
        PanelSub::Refocus => PanelArgs::Refocus(panel::RefocusOptions {
            scratchpad: scratchpad.into(),
            minutes,
        }),
    }))
}

fn panel_command(args: &[OsString]) -> ExitCode {
    match parse_panel(args) {
        Ok(Some(PanelArgs::Open(opts))) => ExitCode::from(panel::run_open(&opts)),
        Ok(Some(PanelArgs::Push(opts))) => ExitCode::from(panel_push::run_push(&opts)),
        Ok(Some(PanelArgs::Marks(opts))) => ExitCode::from(panel_marks::run_marks(&opts)),
        Ok(Some(PanelArgs::Qa(opts))) => ExitCode::from(panel_edit::run_qa(&opts)),
        Ok(Some(PanelArgs::Memo(opts))) => ExitCode::from(panel_edit::run_memo(&opts)),
        Ok(Some(PanelArgs::Questions(opts))) => ExitCode::from(panel::run_questions(&opts)),
        Ok(Some(PanelArgs::Refocus(opts))) => ExitCode::from(panel::run_refocus(&opts)),
        Ok(Some(PanelArgs::Check(path))) => ExitCode::from(panel_check::run_check(&path)),
        Ok(None) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => usage_error("pjp hub panel", &message),
    }
}

fn hello_command(args: &[OsString]) -> ExitCode {
    match args.first().and_then(|a| a.to_str()) {
        None => ExitCode::from(hello::run()),
        Some("-h" | "--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(_) => usage_error("pjp hub hello", "引数は取りません"),
    }
}

/// `handoff-argv` の引数を読む。`None` は `-h` / `--help` を出したとき。
fn parse_handoff_argv(args: &[OsString]) -> Result<Option<handoff::Options>, String> {
    use pjp_core::hub_config::{
        HandoffMode, HubCli, parse_account_spec, validate_handoff_effort, validate_handoff_model,
        validate_permission,
    };

    let mut opts = handoff::Options::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let Some(raw) = a.to_str() else {
            return Err(format!(
                "有効な UTF-8 でない引数です: {}",
                a.to_string_lossy()
            ));
        };
        if matches!(raw, "-h" | "--help") {
            return Ok(None);
        }
        if raw == "--selector" {
            if opts.mode.is_some() {
                return Err("--selector と --yes は同時に指定できません".to_owned());
            }
            opts.mode = Some(HandoffMode::Selector);
            i += 1;
            continue;
        }
        if matches!(raw, "--yes" | "-y") {
            if opts.mode.is_some() {
                return Err("--selector と --yes は同時に指定できません".to_owned());
            }
            opts.mode = Some(HandoffMode::Auto);
            i += 1;
            continue;
        }
        if raw == "--skip-permissions" {
            if opts.permission.replace("skip".to_owned()).is_some() {
                return Err("権限オプションが複数指定されています".to_owned());
            }
            i += 1;
            continue;
        }
        if raw == "--no-skip-permissions" {
            if opts.permission.replace("default".to_owned()).is_some() {
                return Err("権限オプションが複数指定されています".to_owned());
            }
            i += 1;
            continue;
        }

        let (flag, inline) = match raw.strip_prefix("--").and_then(|rest| rest.split_once('=')) {
            Some((name, val)) => (format!("--{name}"), Some(val.to_owned())),
            None => (raw.to_owned(), None),
        };
        let mut take_val = |missing: &str| -> Result<String, String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            i += 1;
            let next = args.get(i).ok_or_else(|| missing.to_owned())?;
            next.to_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{flag} の値が有効な UTF-8 ではありません"))
        };

        match flag.as_str() {
            "--cli" => {
                let v = take_val("--cli に claude・agy・codex のどれかを渡す")?;
                let cli = HubCli::parse(&v).ok_or_else(|| {
                    format!("--cli は claude・agy・codex のどれかにする ({v} は受けない)")
                })?;
                if opts.cli.replace(cli).is_some() {
                    return Err("--cli が 2 つあります".to_owned());
                }
            }
            "--account" => {
                let v = take_val("--account に default かアカウント名を渡す")?;
                let acc = parse_account_spec(&v, false, "--account").map_err(|e| e.to_string())?;
                if opts.account.replace(acc).is_some() {
                    return Err("--account が 2 つあります".to_owned());
                }
            }
            "--permission" => {
                let v = take_val("--permission に権限値を渡す")?;
                validate_permission(&v, "--permission").map_err(|e| e.to_string())?;
                if opts.permission.replace(v).is_some() {
                    return Err("権限オプションが複数指定されています".to_owned());
                }
            }
            "--effort" => {
                let v = take_val("--effort に値を渡す")?;
                validate_handoff_effort(&v, "--effort").map_err(|e| e.to_string())?;
                if opts.effort.replace(v).is_some() {
                    return Err("--effort が 2 つあります".to_owned());
                }
            }
            "--model" => {
                let v = take_val("--model に none かモデル名を渡す")?;
                validate_handoff_model(&v, "--model").map_err(|e| e.to_string())?;
                if opts.model.replace(v).is_some() {
                    return Err("--model が 2 つあります".to_owned());
                }
            }
            "--prompt" => {
                let v = take_val("--prompt に初期プロンプトを渡す")?;
                if v.is_empty() {
                    return Err("--prompt は空にできません".to_owned());
                }
                if opts.prompt.replace(v).is_some() {
                    return Err("--prompt が 2 つあります".to_owned());
                }
            }
            _ => return Err(format!("知らない引数: {raw}")),
        }
        i += 1;
    }
    Ok(Some(opts))
}

fn handoff_argv_command(args: &[OsString]) -> ExitCode {
    match parse_handoff_argv(args) {
        Ok(Some(opts)) => exit::finish("pjp hub handoff-argv", handoff::run(&opts)),
        Ok(None) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => usage_error("pjp hub handoff-argv", &message),
    }
}

/// `handoff-wait` の引数を読む。`None` は `-h` / `--help` を出したとき。
fn parse_handoff_wait(args: &[OsString]) -> Result<Option<handoff_wait::Options>, String> {
    use pjp_core::hub_config::HubCli;

    let mut dir: Option<String> = None;
    let mut cli: Option<HubCli> = None;
    let mut timeout: Option<u64> = None;
    let mut json = false;
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let raw = a
            .to_str()
            .ok_or_else(|| format!("有効な UTF-8 でない引数です: {}", a.to_string_lossy()))?;
        let (flag, inline) = match raw.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v)),
            _ => (raw, None),
        };
        let mut value = |what: &str| -> Result<String, String> {
            match inline {
                Some(v) => Some(v),
                None => args.next().and_then(|v| v.to_str()),
            }
            .map(str::to_owned)
            .ok_or_else(|| format!("{flag} に{what}を渡す"))
        };
        let twice = match flag {
            "-h" | "--help" => return Ok(None),
            "--dir" => {
                let v = value(" handoff の worktree の絶対パス")?;
                if !handoff_wait::is_absolute(&v) {
                    return Err(format!(
                        "--dir に handoff の worktree の絶対パスを渡す (渡したのは {v:?})"
                    ));
                }
                dir.replace(v).is_some()
            }
            "--cli" => {
                let v = value(" claude・agy・codex のどれか")?;
                let parsed = HubCli::parse(&v).ok_or_else(|| {
                    format!("--cli は claude・agy・codex のどれかにする ({v:?} は受けない)")
                })?;
                cli.replace(parsed).is_some()
            }
            "--timeout" => {
                let v = value("待つ秒数")?;
                let secs = v.parse().ok().filter(|s| *s >= 1).ok_or_else(|| {
                    format!("--timeout は 1 以上の整数 (秒) にする ({v:?} は受けない)")
                })?;
                timeout.replace(secs).is_some()
            }
            "--json" if inline.is_none() => {
                json = true;
                false
            }
            _ => return Err(format!("知らない引数: {raw}")),
        };
        if twice {
            return Err(format!("{flag} が 2 つあります"));
        }
    }
    Ok(Some(handoff_wait::Options {
        dir: dir.ok_or("--dir に handoff の worktree の絶対パスを渡す")?,
        cli: cli.ok_or("--cli に claude・agy・codex のどれかを渡す")?,
        timeout: timeout.map_or(handoff_wait::DEFAULT_TIMEOUT, Duration::from_secs),
        json,
    }))
}

fn handoff_wait_command(args: &[OsString]) -> ExitCode {
    match parse_handoff_wait(args) {
        Ok(Some(opts)) => exit::finish("pjp hub handoff-wait", handoff_wait::run(&opts)),
        Ok(None) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => usage_error("pjp hub handoff-wait", &message),
    }
}

/// `pjp hub compact-guard pre-invocation|stop|auto-compact|notify-parent …`。
/// `pre-invocation` と `stop` は agy の hook から呼ばれるため常に fail-open (終了コード 0 + 妥当な JSON)。
fn compact_guard_command(args: &[OsString]) -> ExitCode {
    let Some((sub, rest)) = args.split_first() else {
        return usage_error(
            "pjp hub compact-guard",
            "pre-invocation・stop・auto-compact・notify-parent のどれかを渡す",
        );
    };
    match sub.to_str() {
        Some("-h" | "--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("pre-invocation") => {
            if rest.iter().any(|a| a == "-h" || a == "--help") {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            let line = read_hook_stdin().map_or_else(
                || compact_guard::EMPTY_JSON.to_owned(),
                |bytes| compact_guard::pre_invocation(&bytes, &compact_guard::Context::from_env()),
            );
            let mut out = std::io::stdout();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
            ExitCode::SUCCESS
        }
        Some("stop") => {
            if rest.iter().any(|a| a == "-h" || a == "--help") {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            let line = read_hook_stdin().map_or_else(
                || compact_guard::ALLOW_JSON.to_owned(),
                |bytes| {
                    compact_guard::stop(
                        &bytes,
                        &compact_guard::Context::from_env(),
                        &compact_guard::DetachedSpawner,
                    )
                },
            );
            let mut out = std::io::stdout();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
            ExitCode::SUCCESS
        }
        Some("auto-compact") => match parse_auto_compact(rest) {
            Ok(Some(opts)) => {
                let _ = dispatch::run(&opts, &dispatch::SystemExecutor);
                ExitCode::SUCCESS
            }
            Ok(None) => {
                print!("{USAGE}");
                ExitCode::SUCCESS
            }
            Err(message) => usage_error("pjp hub compact-guard auto-compact", &message),
        },
        Some("notify-parent") => match parse_notify_parent(rest) {
            Ok(Some(opts)) => {
                let _ = dispatch::notify_parent(&opts, &dispatch::SystemExecutor);
                ExitCode::SUCCESS
            }
            Ok(None) => {
                print!("{USAGE}");
                ExitCode::SUCCESS
            }
            Err(message) => usage_error("pjp hub compact-guard notify-parent", &message),
        },
        _ => usage_error(
            "pjp hub compact-guard",
            &format!(
                "知らない command: {} (pre-invocation・stop・auto-compact・notify-parent)",
                sub.to_string_lossy()
            ),
        ),
    }
}

fn read_hook_stdin() -> Option<Vec<u8>> {
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return None;
    }
    let mut buf = Vec::new();
    stdin.read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// 早期終了時に書き手 (hook ランナー) 側で BrokenPipe (EPIPE) が起きないよう、パイプの stdin を読み捨てる。
fn drain_hook_stdin() {
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return;
    }
    let _ = std::io::copy(&mut stdin, &mut std::io::sink());
}

fn parse_auto_compact(args: &[OsString]) -> Result<Option<dispatch::Options>, String> {
    let mut backend: Option<dispatch::Backend> = None;
    let mut target: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let (flag, inline) = match a.to_str() {
            Some(s) if s.starts_with("--") && s.contains('=') => {
                let (f, v) = s.split_once('=').unwrap_or((s, ""));
                (f.to_owned(), Some(v.to_owned()))
            }
            Some(s) => (s.to_owned(), None),
            None => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        };
        let mut value = || -> Result<String, String> {
            if let Some(v) = &inline {
                return Ok(v.clone());
            }
            i += 1;
            args.get(i)
                .and_then(|v| v.to_str())
                .map(str::to_owned)
                .ok_or_else(|| format!("{flag} に値を渡す"))
        };
        match flag.as_str() {
            "--backend" => {
                let v = value()?;
                backend =
                    Some(dispatch::Backend::from_str_name(&v).ok_or_else(|| {
                        format!("--backend は orca か hc を渡す (渡したのは {v:?})")
                    })?);
            }
            "--target" => {
                let v = value()?;
                if v.trim().is_empty() {
                    return Err("--target に端末識別子を渡す".to_owned());
                }
                target = Some(v);
            }
            "-h" | "--help" => return Ok(None),
            _ => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        }
        i += 1;
    }
    let backend = backend.ok_or("--backend に orca か hc を渡す")?;
    let target = target.ok_or("--target に端末識別子を渡す")?;
    Ok(Some(dispatch::Options { backend, target }))
}

fn parse_notify_parent(args: &[OsString]) -> Result<Option<dispatch::NotifyOptions>, String> {
    let mut terminal: Option<String> = None;
    let mut reason: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let (flag, inline) = match a.to_str() {
            Some(s) if s.starts_with("--") && s.contains('=') => {
                let (f, v) = s.split_once('=').unwrap_or((s, ""));
                (f.to_owned(), Some(v.to_owned()))
            }
            Some(s) => (s.to_owned(), None),
            None => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        };
        let mut value = || -> Result<String, String> {
            if let Some(v) = &inline {
                return Ok(v.clone());
            }
            i += 1;
            args.get(i)
                .and_then(|v| v.to_str())
                .map(str::to_owned)
                .ok_or_else(|| format!("{flag} に値を渡す"))
        };
        match flag.as_str() {
            "--terminal" => {
                let v = value()?;
                if v.trim().is_empty() {
                    return Err("--terminal に端末 ID を渡す".to_owned());
                }
                terminal = Some(v);
            }
            "--reason" => {
                let v = value()?;
                if v.trim().is_empty() {
                    return Err("--reason に停止理由を渡す".to_owned());
                }
                reason = Some(v);
            }
            "-h" | "--help" => return Ok(None),
            _ => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        }
        i += 1;
    }
    let terminal = terminal.ok_or("--terminal に端末 ID を渡す")?;
    let reason = reason.ok_or("--reason に停止理由を渡す")?;
    Ok(Some(dispatch::NotifyOptions { terminal, reason }))
}

/// `pjp hub child-watch stop|watch …`。
/// `stop` は各エージェントの Stop hook から呼ばれるため常に fail-open (終了コード 0。`agy` は `{"decision":"allow"}`、`claude`/`codex` は空 stdout)。
fn child_watch_command(args: &[OsString]) -> ExitCode {
    let Some((sub, rest)) = args.split_first() else {
        return usage_error("pjp hub child-watch", "stop・watch のどれかを渡す");
    };
    match sub.to_str() {
        Some("-h" | "--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("stop") => match parse_child_watch_stop(rest) {
            Ok(Some(agent)) => {
                let ctx = child_watch::Context::from_env();
                let bytes = if ctx.hc_terminal_id.is_some() {
                    read_hook_stdin().unwrap_or_default()
                } else {
                    drain_hook_stdin();
                    Vec::new()
                };
                if let Some(line) = child_watch::stop_for_agent(
                    &bytes,
                    agent,
                    &ctx,
                    &child_watch::watch::SystemWatchEnv::new(),
                    &compact_guard::DetachedSpawner,
                ) {
                    let mut out = std::io::stdout();
                    let _ = writeln!(out, "{line}");
                    let _ = out.flush();
                }
                ExitCode::SUCCESS
            }
            Ok(None) => {
                print!("{USAGE}");
                ExitCode::SUCCESS
            }
            Err(message) => usage_error("pjp hub child-watch stop", &message),
        },
        Some("watch") => match parse_child_watch(rest) {
            Ok(Some(opts)) => {
                let _ = child_watch::watch::run(&opts, &child_watch::watch::SystemWatchEnv::new());
                ExitCode::SUCCESS
            }
            Ok(None) => {
                print!("{USAGE}");
                ExitCode::SUCCESS
            }
            Err(message) => usage_error("pjp hub child-watch watch", &message),
        },
        _ => usage_error(
            "pjp hub child-watch",
            &format!("知らない command: {} (stop・watch)", sub.to_string_lossy()),
        ),
    }
}

fn parse_child_watch_stop(args: &[OsString]) -> Result<Option<child_watch::Agent>, String> {
    let mut agent = child_watch::Agent::Agy;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let (flag, inline) = match a.to_str() {
            Some(s) if s.starts_with("--") && s.contains('=') => {
                let (f, v) = s.split_once('=').unwrap_or((s, ""));
                (f.to_owned(), Some(v.to_owned()))
            }
            Some(s) => (s.to_owned(), None),
            None => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        };
        match flag.as_str() {
            "--agent" => {
                let raw = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .and_then(|v| v.to_str())
                            .map(str::to_owned)
                            .ok_or("--agent に agy・claude・codex のどれかを渡す")?
                    }
                };
                agent = child_watch::Agent::parse(&raw).ok_or_else(|| {
                    format!("--agent は agy・claude・codex のどれかにする ({raw})")
                })?;
            }
            "-h" | "--help" => return Ok(None),
            _ => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        }
        i += 1;
    }
    Ok(Some(agent))
}

fn parse_child_watch(args: &[OsString]) -> Result<Option<child_watch::watch::Options>, String> {
    let mut hub: Option<String> = None;
    let mut children_file: Option<std::path::PathBuf> = None;
    let mut state_dir: Option<std::path::PathBuf> = None;
    let mut interval_ms: Option<u64> = None;
    let mut timeout_ms: Option<u64> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let (flag, inline) = match a.to_str() {
            Some(s) if s.starts_with("--") && s.contains('=') => {
                let (f, v) = s.split_once('=').unwrap_or((s, ""));
                (f.to_owned(), Some(v.to_owned()))
            }
            Some(s) => (s.to_owned(), None),
            None => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        };
        let mut value = || -> Result<String, String> {
            if let Some(v) = &inline {
                return Ok(v.clone());
            }
            i += 1;
            args.get(i)
                .and_then(|v| v.to_str())
                .map(str::to_owned)
                .ok_or_else(|| format!("{flag} に値を渡す"))
        };
        match flag.as_str() {
            "--hub" => {
                let v = value()?;
                if v.trim().is_empty() {
                    return Err("--hub にハブ端末 ID を渡す".to_owned());
                }
                hub = Some(v);
            }
            "--children-file" => {
                let v = value()?;
                if v.trim().is_empty() {
                    return Err("--children-file に控え TSV のパスを渡す".to_owned());
                }
                children_file = Some(v.into());
            }
            "--state-dir" => {
                let v = value()?;
                if v.trim().is_empty() {
                    return Err("--state-dir に状態ディレクトリを渡す".to_owned());
                }
                state_dir = Some(v.into());
            }
            "--interval-ms" => {
                let v = value()?;
                let n = v
                    .parse::<u64>()
                    .map_err(|_| format!("--interval-ms は非負整数にする ({v})"))?;
                interval_ms = Some(n);
            }
            "--timeout-ms" => {
                let v = value()?;
                let n = v
                    .parse::<u64>()
                    .map_err(|_| format!("--timeout-ms は非負整数にする ({v})"))?;
                timeout_ms = Some(n);
            }
            "-h" | "--help" => return Ok(None),
            _ => return Err(format!("知らない引数: {}", a.to_string_lossy())),
        }
        i += 1;
    }
    let hub = hub.ok_or("--hub にハブ端末 ID を渡す")?;
    let children_file = children_file.ok_or("--children-file に控え TSV のパスを渡す")?;
    let state_dir = state_dir
        .or_else(child_watch::default_watch_state_dir)
        .ok_or("--state-dir を省略したときの状態ディレクトリが解決できません")?;
    let (interval, timeout) =
        child_watch::watch::Options::resolve_durations(interval_ms, timeout_ms);
    Ok(Some(child_watch::watch::Options {
        hub,
        children_file,
        state_dir,
        interval,
        timeout,
        initial_delay: None,
        verify_delay: None,
    }))
}
#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parse_init_args() {
        let opts = |dir: Option<&str>, flavor: Flavor, check: bool| {
            Some(init::Options {
                dir: dir.map(Into::into),
                flavor,
                check,
            })
        };
        assert_eq!(
            parse_init(&argv(&[]), false).unwrap(),
            opts(None, Flavor::Hc, false)
        );
        assert_eq!(
            parse_init(&argv(&["--dir", "x", "--check"]), false).unwrap(),
            opts(Some("x"), Flavor::Hc, true)
        );
        assert_eq!(
            parse_init(&argv(&["--dir=~/h"]), true).unwrap(),
            opts(Some("~/h"), Flavor::Hc, true)
        );
        assert_eq!(
            parse_init(&argv(&["--flavor", "orca"]), false).unwrap(),
            opts(None, Flavor::Orca, false)
        );
        assert_eq!(
            parse_init(&argv(&["--dir", "~/o", "--flavor=orca"]), true).unwrap(),
            opts(Some("~/o"), Flavor::Orca, true)
        );
        assert_eq!(
            parse_init(&argv(&["--flavor", "hc"]), false).unwrap(),
            opts(None, Flavor::Hc, false)
        );
        assert_eq!(
            parse_init(&argv(&["--flavor=t3", "--dir", "~/t3-hub"]), true).unwrap(),
            opts(Some("~/t3-hub"), Flavor::T3, true)
        );
        assert_eq!(parse_init(&argv(&["-h"]), false).unwrap(), None);
        for bad in [
            &["--dir"][..],
            &["--dir="],
            &["--dir", ""],
            &["--bogus"],
            &["x"],
            &["--flavor"],
            &["--flavor", "x3"],
            &["--flavor="],
            &["--flavor", "Orca"],
        ] {
            assert!(parse_init(&argv(bad), false).is_err(), "{bad:?}");
        }
        let e = parse_init(&argv(&["--flavor", "x3"]), false).unwrap_err();
        assert!(e.contains("hc・orca・t3") && e.contains("\"x3\""), "{e}");
    }

    /// `--help` に `pjp hub panel check` の字があることは契約 (この command の無い古い道具と、`--help` の字で見分けて前の手に戻る
    /// 手順がある)。
    #[test]
    fn usage_names_panel_check() {
        assert!(USAGE.contains("pjp hub panel check PANEL"));
    }

    #[test]
    fn parse_panel_check_args() {
        assert_eq!(
            parse_panel(&argv(&["check", "/tmp/s/hub-panel/panel.json"])).unwrap(),
            Some(PanelArgs::Check("/tmp/s/hub-panel/panel.json".into()))
        );
        assert_eq!(parse_panel(&argv(&["check", "--help"])).unwrap(), None);
        assert!(parse_panel(&argv(&["check"])).is_err());
        assert!(parse_panel(&argv(&["check", "a.json", "b.json"])).is_err());
        assert!(parse_panel(&argv(&["check", "--json", "a.json"])).is_err());
    }

    #[test]
    fn parse_panel_args() {
        assert_eq!(
            parse_panel(&argv(&["open", "--scratchpad", "/tmp/s"])).unwrap(),
            Some(PanelArgs::Open(panel::OpenOptions {
                scratchpad: "/tmp/s".into(),
                dry_run: false,
            }))
        );
        assert_eq!(
            parse_panel(&argv(&["open", "--dry-run", "--scratchpad=/tmp/s"])).unwrap(),
            Some(PanelArgs::Open(panel::OpenOptions {
                scratchpad: "/tmp/s".into(),
                dry_run: true,
            }))
        );
        assert_eq!(
            parse_panel(&argv(&["refocus", "--scratchpad", "/tmp/s"])).unwrap(),
            Some(PanelArgs::Refocus(panel::RefocusOptions {
                scratchpad: "/tmp/s".into(),
                minutes: 60,
            }))
        );
        assert_eq!(
            parse_panel(&argv(&["refocus", "--minutes=5", "--scratchpad", "/tmp/s"])).unwrap(),
            Some(PanelArgs::Refocus(panel::RefocusOptions {
                scratchpad: "/tmp/s".into(),
                minutes: 5,
            }))
        );
        assert_eq!(
            parse_panel(&argv(&["questions", "--scratchpad", "/tmp/s"])).unwrap(),
            Some(PanelArgs::Questions(panel::QuestionsOptions {
                scratchpad: "/tmp/s".into(),
                action: panel::QuestionsAction::Show,
                dry_run: false,
            }))
        );
        assert_eq!(
            parse_panel(&argv(&[
                "questions",
                "--open",
                "--dry-run",
                "--scratchpad=/tmp/s"
            ]))
            .unwrap(),
            Some(PanelArgs::Questions(panel::QuestionsOptions {
                scratchpad: "/tmp/s".into(),
                action: panel::QuestionsAction::Open,
                dry_run: true,
            }))
        );
        assert_eq!(
            parse_panel(&argv(&["questions", "--scratchpad", "/tmp/s", "--close"])).unwrap(),
            Some(PanelArgs::Questions(panel::QuestionsOptions {
                scratchpad: "/tmp/s".into(),
                action: panel::QuestionsAction::Close,
                dry_run: false,
            }))
        );
        assert_eq!(parse_panel(&argv(&["--help"])).unwrap(), None);
        assert_eq!(parse_panel(&argv(&["open", "-h"])).unwrap(), None);
        for bad in [
            &[][..],
            &["close"],
            &["open"],
            &["open", "--scratchpad"],
            &["open", "--scratchpad", ""],
            &["open", "--scratchpad=", "--dry-run"],
            &["open", "--scratchpad", "/s", "--minutes", "5"],
            &["open", "--scratchpad", "/s", "--dry-run=yes"],
            &["refocus", "--scratchpad", "/s", "--dry-run"],
            &["refocus", "--scratchpad", "/s", "--minutes", "0"],
            &["refocus", "--scratchpad", "/s", "--minutes", "x"],
            &["open", "--scratchpad", "/s", "extra"],
            &["open", "--scratchpad", "/s", "--open"],
            &["refocus", "--scratchpad", "/s", "--close"],
            &["questions", "--scratchpad", "/s", "--open", "--close"],
            &["questions", "--scratchpad", "/s", "--minutes", "5"],
            &["questions", "--open"],
        ] {
            assert!(parse_panel(&argv(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn parse_panel_qa_and_memo_args() {
        use crate::panel_edit::{MemoOptions, QaEdit, QaOptions, Text};
        let qa = |edit| {
            Some(PanelArgs::Qa(QaOptions {
                scratchpad: "/s".into(),
                edit,
            }))
        };
        assert_eq!(
            parse_panel(&argv(&[
                "qa",
                "--scratchpad",
                "/s",
                "--q",
                "問い",
                "--a-file",
                "a.md"
            ]))
            .unwrap(),
            qa(QaEdit::Add {
                q: "問い".to_owned(),
                a: Text::File("a.md".into())
            })
        );
        assert_eq!(
            parse_panel(&argv(&[
                "qa",
                "--scratchpad=/s",
                "--q=問い",
                "--checking",
                "ログを読む"
            ]))
            .unwrap(),
            qa(QaEdit::Add {
                q: "問い".to_owned(),
                a: Text::Checking("ログを読む".to_owned())
            })
        );
        assert_eq!(
            parse_panel(&argv(&[
                "qa",
                "--scratchpad",
                "/s",
                "--id",
                "qa-1",
                "--a-file",
                "-"
            ]))
            .unwrap(),
            qa(QaEdit::Update {
                id: "qa-1".to_owned(),
                a: Text::Stdin
            })
        );
        assert_eq!(
            parse_panel(&argv(&[
                "qa",
                "--scratchpad",
                "/s",
                "--append",
                "qa-1",
                "--q",
                "追い",
                "--a-file",
                "a.md"
            ]))
            .unwrap(),
            qa(QaEdit::Append {
                id: "qa-1".to_owned(),
                q: "追い".to_owned(),
                a: Text::File("a.md".into())
            })
        );
        assert_eq!(
            parse_panel(&argv(&[
                "memo",
                "--scratchpad",
                "/s",
                "--label",
                "保存先",
                "--value",
                "/x/y.png",
                "--detail-file",
                "d.md"
            ]))
            .unwrap(),
            Some(PanelArgs::Memo(MemoOptions {
                scratchpad: "/s".into(),
                label: "保存先".to_owned(),
                value: Some("/x/y.png".to_owned()),
                detail: Some(Text::File("d.md".into())),
                parent: None,
            }))
        );
        assert_eq!(
            parse_panel(&argv(&[
                "memo",
                "--scratchpad",
                "/s",
                "--parent",
                "memo-1223-0905",
                "--label",
                "1. 確認",
                "--value",
                "git status"
            ]))
            .unwrap(),
            Some(PanelArgs::Memo(MemoOptions {
                scratchpad: "/s".into(),
                label: "1. 確認".to_owned(),
                value: Some("git status".to_owned()),
                detail: None,
                parent: Some("memo-1223-0905".to_owned()),
            }))
        );
        assert_eq!(
            parse_panel(&argv(&[
                "memo",
                "--scratchpad=/s",
                "--parent=memo-1223-0905",
                "--label=1. 確認"
            ]))
            .unwrap(),
            Some(PanelArgs::Memo(MemoOptions {
                scratchpad: "/s".into(),
                label: "1. 確認".to_owned(),
                value: None,
                detail: None,
                parent: Some("memo-1223-0905".to_owned()),
            }))
        );
        assert_eq!(parse_panel(&argv(&["qa", "--help"])).unwrap(), None);
        for bad in [
            &["qa", "--scratchpad", "/s"][..],
            &["qa", "--q", "問い", "--a-file", "a.md"],
            &["qa", "--scratchpad", "/s", "--q", "問い"],
            &["qa", "--scratchpad", "/s", "--a-file", "a.md"],
            &[
                "qa",
                "--scratchpad",
                "/s",
                "--q",
                "問い",
                "--a-file",
                "a.md",
                "--checking",
                "x",
            ],
            &[
                "qa",
                "--scratchpad",
                "/s",
                "--id",
                "qa-1",
                "--q",
                "問い",
                "--a-file",
                "a.md",
            ],
            &[
                "qa",
                "--scratchpad",
                "/s",
                "--id",
                "qa-1",
                "--append",
                "qa-2",
                "--a-file",
                "a.md",
            ],
            &[
                "qa",
                "--scratchpad",
                "/s",
                "--append",
                "qa-1",
                "--a-file",
                "a.md",
            ],
            &["qa", "--scratchpad", "/s", "--label", "x"],
            &["memo", "--scratchpad", "/s"],
            &["memo", "--scratchpad", "/s", "--label", "x", "--q", "y"],
            &["memo", "--scratchpad", "/s", "--label", "x", "extra"],
            // 空の値は、欄が無いのと同じにせず断る (変数が空だったときに、別の形で書かないように)
            &[
                "qa",
                "--scratchpad",
                "/s",
                "--q",
                "問い",
                "--id",
                "",
                "--a-file",
                "a.md",
            ],
            &[
                "qa",
                "--scratchpad",
                "/s",
                "--q",
                "",
                "--id",
                "qa-1",
                "--a-file",
                "a.md",
            ],
            &[
                "memo",
                "--scratchpad",
                "/s",
                "--label",
                "x",
                "--detail-file=",
            ],
            &["memo", "--scratchpad", "/s", "--label", "x", "--parent", ""],
            &["memo", "--scratchpad", "/s", "--label", "x", "--parent="],
            &[
                "memo",
                "--scratchpad",
                "/s",
                "--label",
                "x",
                "--parent",
                "m1",
                "--parent",
                "m2",
            ],
            &[
                "qa",
                "--scratchpad",
                "/s",
                "--q",
                "問い",
                "--checking",
                "x",
                "--parent",
                "m1",
            ],
        ] {
            assert!(parse_panel(&argv(bad)).is_err(), "{bad:?}");
        }
        // 値の無いメモは `--value ''` でもよい
        assert_eq!(
            parse_panel(&argv(&[
                "memo",
                "--scratchpad",
                "/s",
                "--label",
                "x",
                "--value",
                ""
            ]))
            .unwrap(),
            Some(PanelArgs::Memo(MemoOptions {
                scratchpad: "/s".into(),
                label: "x".to_owned(),
                value: None,
                detail: None,
                parent: None,
            }))
        );
        for word in [
            "pjp hub panel qa --scratchpad DIR",
            "pjp hub panel memo --scratchpad DIR",
        ] {
            assert!(USAGE.contains(word), "{word}");
        }
    }

    #[test]
    fn parse_bake_args() {
        assert_eq!(
            parse_bake(&argv(&["p.json", "r1", "r2", "--out", "o"])).unwrap(),
            Some(bake::Options {
                panel: "p.json".into(),
                ids: vec!["r1".to_owned(), "r2".to_owned()],
                out: "o".into(),
                home: None,
            })
        );
        assert_eq!(
            parse_bake(&argv(&["--out=o", "--home=h", "p.json", "r1"])).unwrap(),
            Some(bake::Options {
                panel: "p.json".into(),
                ids: vec!["r1".to_owned()],
                out: "o".into(),
                home: Some("h".into()),
            })
        );
        assert_eq!(parse_bake(&argv(&["--help"])).unwrap(), None);
        for bad in [
            &["p.json", "r1"][..],
            &["p.json", "--out", "o"],
            &["--out", "o"],
            &["p.json", "r1", "--out"],
            &["p.json", "r1", "--out="],
            &["p.json", "r1", "--out", "o", "--home", ""],
            &["p.json", "r1", "--out", "o", "--bogus"],
        ] {
            assert!(parse_bake(&argv(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn parse_handoff_argv_options_and_errors() {
        use pjp_core::hub_config::{HandoffAccount, HandoffMode, HubCli};

        assert_eq!(
            parse_handoff_argv(&argv(&[])).unwrap(),
            Some(handoff::Options::default())
        );
        assert_eq!(parse_handoff_argv(&argv(&["--help"])).unwrap(), None);
        assert_eq!(
            parse_handoff_argv(&argv(&[
                "--selector",
                "--cli",
                "claude",
                "--account",
                "work",
                "--permission",
                "plan",
                "--effort",
                "max",
                "--model",
                "opus",
                "--prompt",
                "- 引き継ぎ",
            ]))
            .unwrap(),
            Some(handoff::Options {
                mode: Some(HandoffMode::Selector),
                cli: Some(HubCli::Claude),
                account: Some(HandoffAccount::Named("work".to_owned())),
                permission: Some("plan".to_owned()),
                effort: Some("max".to_owned()),
                model: Some("opus".to_owned()),
                prompt: Some("- 引き継ぎ".to_owned()),
            })
        );
        assert_eq!(
            parse_handoff_argv(&argv(&[
                "--yes",
                "--cli=codex",
                "--no-skip-permissions",
                "--effort=ultra",
                "--model=none",
                "--prompt=hello",
            ]))
            .unwrap(),
            Some(handoff::Options {
                mode: Some(HandoffMode::Auto),
                cli: Some(HubCli::Codex),
                account: None,
                permission: Some("default".to_owned()),
                effort: Some("ultra".to_owned()),
                model: Some("none".to_owned()),
                prompt: Some("hello".to_owned()),
            })
        );

        for bad in [
            &["--selector", "--yes"][..],
            &["--yes", "--selector"],
            &["--cli"],
            &["--cli", "cursor"],
            &["--account", "inherit"],
            &["--account", "claude-work"],
            &["--account", "selector"],
            &["--permission", "bogus"],
            &["--skip-permissions", "--permission", "auto"],
            &["--effort", "bogus"],
            &["--model", ""],
            &["--model", "-bad"],
            &["--prompt", ""],
            &["--prompt"],
            &["extra"],
            &["--unknown"],
        ] {
            assert!(parse_handoff_argv(&argv(bad)).is_err(), "{bad:?}");
        }
    }
    #[test]
    fn parse_notify_parent_args() {
        assert_eq!(
            parse_notify_parent(&argv(&["--terminal", "t5s", "--reason", "ループ停止"])).unwrap(),
            Some(dispatch::NotifyOptions {
                terminal: "t5s".to_owned(),
                reason: "ループ停止".to_owned(),
            })
        );
        assert_eq!(
            parse_notify_parent(&argv(&["--terminal=t5s", "--reason=反復停止"])).unwrap(),
            Some(dispatch::NotifyOptions {
                terminal: "t5s".to_owned(),
                reason: "反復停止".to_owned(),
            })
        );
        assert_eq!(parse_notify_parent(&argv(&["--help"])).unwrap(), None);
        for bad in [
            &[][..],
            &["--terminal", "t5s"],
            &["--reason", "loop"],
            &["--terminal", "", "--reason", "loop"],
            &["--terminal", "t5s", "--reason", "   "],
            &["--terminal", "t5s", "--reason", "loop", "--bogus"],
        ] {
            assert!(parse_notify_parent(&argv(bad)).is_err(), "{bad:?}");
        }
        assert!(
            USAGE.contains("pjp hub compact-guard notify-parent --terminal ID --reason REASON")
        );
    }

    #[test]
    fn parse_child_watch_args() {
        let parsed = parse_child_watch(&argv(&[
            "--hub",
            "t8",
            "--children-file",
            "/tmp/children/ABC-1.tsv",
            "--state-dir",
            "/tmp/watch",
            "--interval-ms=250",
            "--timeout-ms",
            "5000",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(parsed.hub, "t8");
        assert_eq!(
            parsed.children_file,
            std::path::PathBuf::from("/tmp/children/ABC-1.tsv")
        );
        assert_eq!(parsed.state_dir, std::path::PathBuf::from("/tmp/watch"));
        assert_eq!(parsed.interval, std::time::Duration::from_millis(250));
        assert_eq!(parsed.timeout, std::time::Duration::from_millis(5000));

        assert_eq!(parse_child_watch(&argv(&["--help"])).unwrap(), None);
        for bad in [
            &[][..],
            &["--hub", "t8"],
            &["--children-file", "/tmp/a.tsv"],
            &["--hub", "", "--children-file", "/tmp/a.tsv"],
            &[
                "--hub",
                "t8",
                "--children-file",
                "/tmp/a.tsv",
                "--interval-ms",
                "abc",
            ],
            &[
                "--hub",
                "t8",
                "--children-file",
                "/tmp/a.tsv",
                "--timeout-ms",
                "-1",
            ],
            &["--hub", "t8", "--children-file", "/tmp/a.tsv", "--unknown"],
        ] {
            assert!(parse_child_watch(&argv(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn parse_child_watch_stop_args() {
        assert_eq!(
            parse_child_watch_stop(&argv(&[])).unwrap(),
            Some(child_watch::Agent::Agy)
        );
        assert_eq!(
            parse_child_watch_stop(&argv(&["--agent", "agy"])).unwrap(),
            Some(child_watch::Agent::Agy)
        );
        assert_eq!(
            parse_child_watch_stop(&argv(&["--agent", "claude"])).unwrap(),
            Some(child_watch::Agent::Claude)
        );
        assert_eq!(
            parse_child_watch_stop(&argv(&["--agent=codex"])).unwrap(),
            Some(child_watch::Agent::Codex)
        );
        assert_eq!(parse_child_watch_stop(&argv(&["--help"])).unwrap(), None);
        for bad in [
            &["--agent"][..],
            &["--agent", "unknown"],
            &["--agent=other"],
            &["--unknown"],
        ] {
            assert!(parse_child_watch_stop(&argv(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn parse_handoff_wait_options_and_errors() {
        use pjp_core::hub_config::HubCli;

        let opts = |dir: &str, cli, secs, json| {
            Some(handoff_wait::Options {
                dir: dir.to_owned(),
                cli,
                timeout: Duration::from_secs(secs),
                json,
            })
        };
        // 省けるのは --timeout (30 秒) と --json だけ
        assert_eq!(
            parse_handoff_wait(&argv(&["--dir", "/w/hc-x", "--cli", "agy"])).unwrap(),
            opts("/w/hc-x", HubCli::Agy, 30, false)
        );
        assert_eq!(
            parse_handoff_wait(&argv(&[
                "--json",
                "--timeout=90",
                "--cli=claude",
                r"--dir=C:\w\hc-x",
            ]))
            .unwrap(),
            opts(r"C:\w\hc-x", HubCli::Claude, 90, true)
        );
        assert_eq!(
            parse_handoff_wait(&argv(&[
                "--dir",
                "C:/w/hc-x",
                "--cli",
                "codex",
                "--timeout",
                "1"
            ]))
            .unwrap(),
            opts("C:/w/hc-x", HubCli::Codex, 1, false)
        );
        for help in [&["--help"][..], &["--dir", "/w", "-h"]] {
            assert_eq!(parse_handoff_wait(&argv(help)).unwrap(), None, "{help:?}");
        }

        for (bad, why) in [
            (&[][..], "--dir"),
            (&["--cli", "agy"], "--dir"),
            (&["--dir", "/w"], "--cli"),
            (&["--dir"], "--dir"),
            (&["--dir", "", "--cli", "agy"], "--dir"),
            (&["--dir=", "--cli", "agy"], "--dir"),
            // 端末の cwd は絶対パスなので、相対のパスや開かれなかった ~ は、待っても合わない
            (&["--dir", "hc-x", "--cli", "agy"], "絶対パス"),
            (&["--dir", "~/hc-x", "--cli", "agy"], "絶対パス"),
            (&["--dir", "C:hc-x", "--cli", "agy"], "絶対パス"),
            (&["--dir", "/a", "--dir", "/b", "--cli", "agy"], "2 つ"),
            (&["--dir", "/w", "--cli"], "--cli"),
            (&["--dir", "/w", "--cli", "cursor"], "claude・agy・codex"),
            (&["--dir", "/w", "--cli", ""], "claude・agy・codex"),
            (&["--dir", "/w", "--cli", "agy", "--cli", "agy"], "2 つ"),
            (&["--dir", "/w", "--cli", "agy", "--timeout"], "--timeout"),
            (&["--dir", "/w", "--cli", "agy", "--timeout", "0"], "1 以上"),
            (
                &["--dir", "/w", "--cli", "agy", "--timeout", "-1"],
                "1 以上",
            ),
            (
                &["--dir", "/w", "--cli", "agy", "--timeout", "1.5"],
                "1 以上",
            ),
            (
                &["--dir", "/w", "--cli", "agy", "--timeout", "30s"],
                "1 以上",
            ),
            (&["--dir", "/w", "--cli", "agy", "--timeout="], "1 以上"),
            (
                &[
                    "--dir",
                    "/w",
                    "--cli",
                    "agy",
                    "--timeout",
                    "1",
                    "--timeout",
                    "2",
                ],
                "2 つ",
            ),
            (&["--dir", "/w", "--cli", "agy", "--json=yes"], "--json"),
            (&["--dir", "/w", "--cli", "agy", "extra"], "extra"),
            (&["--dir", "/w", "--cli", "agy", "--force"], "--force"),
        ] {
            let e = parse_handoff_wait(&argv(bad)).unwrap_err();
            assert!(e.contains(why), "{bad:?}: {e}");
        }
        assert!(USAGE.contains("pjp hub handoff-wait --dir WORKTREE --cli claude|agy|codex"));
    }
}
