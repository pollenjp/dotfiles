//! `pjp hub panel open|refocus`: ハブの panel (herdr-app の mod `pjp-hub-panel`) のまとめのペインを、道具の 1 手で開く
//! (pjp-hc-hub の `references/panel.md` の「開く (まとめのペイン)」)。
//!
//! open は次を 1 回で打つ:
//!
//! 1. 使えるハブかを見る: hc の端末の中・ハブ (`pjp hub init` が作ったもの) の中・mod の `main.js`・PATH の herdr-app と、Windows では
//!    pwsh (PowerShell 7.3 以降)。使えなければ、わけを出して何もしない (終了コード 0。T3 Code の会話・mod の無いハブ・pwsh 5.1 しか
//!    無い Windows のハブ。[`pjp_core::herdr::panel_blocker`])
//! 2. もう開いているかを見る: herdr-app はこのマシンの space の tab の木を hc の core の doc `herdr-app` に書き、mod のペインも
//!    `{"type": "block", "id": "p…", "content": {"mod": …, "props": …}}` で入る (herdr-app 0.1.18 の `mirror.rs`)。この端末へ
//!    向いたまとめ (mod pjp-hub-panel・props の terminal がこの端末・role summary) があれば開かない。この会話の写しを読むまとめなら
//!    控えと label の欠けだけを埋めて正本を出し直し、正本を直に読むまとめ (前の形) なら閉じて写しで開き直し ([`migrate`])、別の
//!    panel.json なら開き直す手を出して止まる。doc を読めない・doc にこの端末のペインが無い (doc を当てにできない) ときは、控え
//!    (panes.json) か label があれば開かない (まとめを 2 つにしない)
//! 3. 初めの正本 (`<scratchpad>/hub-panel/panel.json`) を書く (無いときだけ。title は space の名前、進み具合の木の根にこの会話の行。
//!    Q&A は無し。進み具合の木を知らない古い mod なら、一覧の節)
//! 4. 正本を出す (同じディレクトリの `pjp-mark` で `pjp mark panel '<正本>'`。[`crate::panel_push`])。mod のペインは正本でなく、出す道具が
//!    書く写し (`<scratchpad>/hub-panel/herdr-app/panel.json`) を読む。写しが無ければ (正本に誤りがある) 開かない
//! 5. この会話の端末のペイン (`herdr-app ls` の terminals の pane) を right に割って role summary で開き (props の file は写し)、
//!    `pane.swap` で端末の左へ移す。割ってキーボードが新しいペインへ動いたら (ユーザーが見ている tab)、前のペインへ戻す
//! 6. 控え (panes.json。`file` は写し、`source` は正本) を書き、この端末に label `pjp.panel` (正本の絶対パス。hook が木の漏れを比べ、
//!    出し忘れた正本を出し直し、panel を開いた会話と見分ける先) を付ける
//!
//! Orca の会話の open は [`crate::panel_orca`] (cc-pages の会話のトップを Orca のタブで開く)。
//!
//! questions は問いのペイン (role questions) を doc から引き、控えの `questions` を doc に合わせる (`--open` は無ければ開き、
//! `--close` は閉じる)。問いのペインはハブのほか、mod のまとめのペインの「開く」のボタンからも開く (mod の `main.js` の頭のコメントの
//! 「問いを開くボタン」) ので、控えだけを当てにしない。doc を読めないときだけ控えを当てにする:
//!
//! - 引くのは、mod pjp-hub-panel のペインのうち、props の terminal がこの端末で role が questions のもの。props の file がこの
//!   panel.json のものを「今の問いのペイン」、ほかの file のものを「古い問いのペイン」(開き直す前の置き場所のもの) とする
//! - `--open`: panel.json の questions が空なら開かない。今の問いのペインがあれば開かない (控えだけ合わせる)。無ければ端末の
//!   ペインを right に割って role questions で開き (入れ替えない。[まとめ | 端末 | 問い])、キーボードの先は open と同じ決まりで戻す
//! - `--close`: 今のと古い問いのペインを全部閉じる (端末のペイン・role の違うペインは閉じない)。もう無いペイン (`no pane`) は閉じた
//!   ものとみる。どれも閉じられたら控えの `questions` を null にする
//!
//! ユーザーが見ていない tab で割ると、割った tab の中のキーボードは panel へ移り、戻ったときに panel にある (2026-11-18)。open は
//! その行を出し、会話は refocus を裏で流す: ユーザーがその tab に来たら、キーボードが panel のペイン (控えの summary・questions)
//! にあれば端末のペインへ戻して終わる。
//!
//! 正本と控えは、会話の scratchpad (`--scratchpad`。道具は Claude の scratchpad を知らない) の下の `hub-panel/panel.json` と
//! `hub-panel-panes.json` に置く (`references/panel.md` の「置き場所」)。問いのペインも写しを読む。herdr-app の `ls`・`status`・`do` は、窓に socket で聞いた
//! 答えの JSON を出す (`{"error": …}` なら終了コード 1。窓が無いなどは stderr と終了コード 2)。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pjp_core::herdr::{self, PANEL_MOD};
use pjp_core::process::Cmd;
use pjp_core::text::{decode_text, write_atomic};
use pjp_core::time::Timestamp;
use pjp_core::{Error, Result, exit, paths};
use serde_json::{Map, Value, json};

use crate::flavor::Flavor;
use crate::git::Git;
use crate::hello::Runner as _;
use crate::hello::{self, Form, Hub};
use crate::pathx;

/// hc と herdr-app に聞くのを待つ長さ (herdr-app の窓は 5 秒で答えなければ「答えない」を返す)。
const WAIT: Duration = Duration::from_secs(15);
/// panel.json の置き場所の label (hook の木の漏れの比べる先。pjp-hc-child の `pjp mark panel` と同じ名前)。
pub const LABEL_PANEL: &str = "pjp.panel";
/// この会話のチケットの label (`pjp mark name 'TKT-n …'` が付ける)。
const LABEL_TICKET: &str = "pjp.ticket";
/// scratchpad の下の、panel だけのフォルダ (panel はこのフォルダを見張る。ほかのファイルを置かない)。
pub const PANEL_DIR: &str = "hub-panel";
/// scratchpad の下の、ペインの控え (panel のフォルダの隣。フォルダの中に置くと、書くたびに panel が読み直す)。
pub const PANES_FILE: &str = "hub-panel-panes.json";
/// refocus がユーザーの画面を見る間。
const POLL: Duration = Duration::from_millis(500);
/// 控えはあるのに doc にまとめが無いとき、herdr-app が doc を書き遅れているのを待って読み直すまでの長さ。
const DOC_LAG: Duration = Duration::from_millis(1500);
/// panel の手が要る PowerShell の版 (7.3 から、外のコマンドに渡す引数の `"` を落とさない)。
const PWSH_MIN: (u32, u32) = (7, 3);

/// 外とのやりとり ([`hello::Runner`] に、今のディレクトリ・時刻・待ちを足したもの)。テストは偽物に差し替える。
pub trait Runner: hello::Runner {
    fn cwd(&self) -> Result<PathBuf>;
    fn now(&self) -> Result<Timestamp>;
    fn sleep(&self, d: Duration);
    /// この exe と同じディレクトリの `pjp-<tool>` (正本を出す `pjp-mark`)。テストの偽物は決めた名前を返す。
    fn sibling(&self, tool: &str) -> PathBuf {
        crate::panel_push::sibling(tool)
    }
}

impl Runner for hello::SystemRunner {
    fn cwd(&self) -> Result<PathBuf> {
        std::env::current_dir().map_err(|e| Error::io("今のディレクトリが分かりません", &e))
    }

    fn now(&self) -> Result<Timestamp> {
        pjp_core::time::now()
    }

    fn sleep(&self, d: Duration) {
        pjp_core::sleep::sleep(d);
    }
}

/// `pjp hub panel open` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOptions {
    /// 会話の scratchpad (絶対パス)。
    pub scratchpad: PathBuf,
    /// 読むだけで、書かず・割らずに、することを出す。
    pub dry_run: bool,
}

/// `pjp hub panel questions` ですること。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionsAction {
    /// 引いて出し、控えを合わせるだけ。
    Show,
    /// 無ければ開く。
    Open,
    /// 閉じる。
    Close,
}

/// `pjp hub panel questions` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionsOptions {
    pub scratchpad: PathBuf,
    pub action: QuestionsAction,
    /// 読むだけで、書かず・割らず・閉じずに、することを出す。
    pub dry_run: bool,
}

/// `pjp hub panel refocus` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefocusOptions {
    pub scratchpad: PathBuf,
    /// ユーザーが来るのを待つ分。
    pub minutes: u64,
}

/// panel.json と控えの置き場所。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub scratchpad: PathBuf,
    /// panel のフォルダ (`<scratchpad>/hub-panel`)。正本と、その図 (`fig/`)・写しのフォルダ (`herdr-app/`) を置く。
    pub dir: PathBuf,
    /// 正本 (ハブの会話が書く panel.json。label `pjp.panel` の先)。
    pub panel: PathBuf,
    /// herdr-app の panel の写し (`<dir>/herdr-app/panel.json`。正本を出す道具が書き、mod のペインが読む)。
    pub app: PathBuf,
    pub panes: PathBuf,
}

impl Files {
    pub fn at(scratchpad: &Path) -> Files {
        let dir = scratchpad.join(PANEL_DIR);
        let panel = dir.join("panel.json");
        Files {
            scratchpad: scratchpad.to_path_buf(),
            app: pjp_core::herdr::panel_copy_of(&panel),
            panel,
            dir,
            panes: scratchpad.join(PANES_FILE),
        }
    }

    fn panel_str(&self) -> String {
        self.panel.to_string_lossy().into_owned()
    }

    fn app_str(&self) -> String {
        self.app.to_string_lossy().into_owned()
    }
}

/// 使えるハブで開くときの前提。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ctx {
    /// この会話の端末 (`HC_TERMINAL_ID`)。
    pub terminal: String,
    /// herdr-app の home。
    pub app_home: PathBuf,
}

/// [`prepare`] の結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prep {
    /// panel を使わない (わけ)。
    Skip(String),
    Ready(Ctx),
}

/// panel を使えるハブか (hc の端末・ハブ・mod・herdr-app・Windows では pwsh 7.3 以降。Linux・macOS のハブは panel の手を Bash で打つ)。
pub fn prepare(r: &dyn Runner, hub: Option<&Hub>) -> Prep {
    let Some(terminal) = r.env("HC_TERMINAL_ID") else {
        let why = if r.env("ORCA_WORKTREE_ID").is_some() {
            "Orca の会話 (pjp-orca-hub。herdr-app の panel のペインは使わない。cc-pages の panel は pjp hub panel open・push で出す)"
        } else if r.env("T3CODE_THREAD_ID").is_some() {
            "T3 Code の会話 (pjp-t3-hub。panel は herdr-app の会話だけで使う)"
        } else {
            "hc の端末の外 (HC_TERMINAL_ID が無い)"
        };
        return Prep::Skip(why.to_owned());
    };
    let Some(h) = hub else {
        return Prep::Skip("ハブの外 (panel はハブの会話だけで使う)".to_owned());
    };
    match h.flavor() {
        Some(Flavor::Hc) => {}
        Some(Flavor::Orca) => {
            return Prep::Skip(
                "Orca のハブ (pjp-orca-hub。herdr-app の panel のペインは使わない。cc-pages の panel は pjp hub panel open・push で出す)"
                    .to_owned(),
            );
        }
        Some(Flavor::T3) => {
            return Prep::Skip(
                "T3 Code のハブ (pjp-t3-hub。panel は herdr-app と hc のハブの会話だけで使う)"
                    .to_owned(),
            );
        }
        None => return Prep::Skip("旧 herdr のハブ".to_owned()),
    }
    let home = r.herdr_app_home();
    if let Some(why) = herdr::panel_blocker(
        home.as_deref(),
        &|name| r.which(name).is_some(),
        r.windows(),
    ) {
        return Prep::Skip(why);
    }
    if r.which("hc").is_none() {
        return Prep::Skip("hc が PATH に無い".to_owned());
    }
    if r.windows()
        && let Some(why) = pwsh_too_old(r)
    {
        return Prep::Skip(why);
    }
    match home {
        Some(app_home) => Prep::Ready(Ctx { terminal, app_home }),
        None => Prep::Skip("herdr-app の home が分からない".to_owned()),
    }
}

/// `pwsh --version` の答え (`PowerShell 7.4.6`) の版 (major・minor)。読めなければ None。
pub fn pwsh_version(text: &str) -> Option<(u32, u32)> {
    let rest = text.trim().strip_prefix("PowerShell ")?;
    let mut parts = rest.split(['.', '-', ' ']);
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// pwsh が 7.3 より前ならわけ (起こせない・版を読めないときは見ない)。
fn pwsh_too_old(r: &dyn Runner) -> Option<String> {
    let out = r
        .run(&Cmd::new("pwsh").arg("--version").timeout(WAIT))
        .ok()?;
    let (major, minor) = pwsh_version(&out.stdout)?;
    ((major, minor) < PWSH_MIN).then(|| {
        format!(
            "pwsh が {major}.{minor} (7.3 より前は、外のコマンドに渡す引数の \" の扱いが panel の手と違う)"
        )
    })
}

/// `--scratchpad` を確かめる: 絶対パス (Windows では Git Bash の `/c/…` も受ける) で、ハブ (`pjp.devtracker.repo` を持つ repo) と
/// remote を持つ repo の外 (`pjp hub guard` が書かせない所。panel のファイルをハブと repo の中に書かない)。
pub fn check_scratchpad(git: Option<&Git>, raw: &Path) -> Result<PathBuf> {
    let text = raw.to_string_lossy();
    let path = if cfg!(windows) {
        paths::from_msys(&text).map_or_else(|| raw.to_path_buf(), PathBuf::from)
    } else {
        raw.to_path_buf()
    };
    if !path.is_absolute() {
        return Err(Error::config(format!(
            "--scratchpad は絶対パスで渡す (この会話の scratchpad): {text}"
        )));
    }
    let path = pathx::native(&path);
    if let (Some(git), Some(near)) = (git, pathx::nearest_dir(&path))
        && let Some(top) = git.toplevel(&near)
    {
        let what = if git.config(&top, crate::init::ROW_KEY).is_some() {
            Some("ハブ")
        } else if !git.remotes(&top).is_empty() {
            Some("remote を持つ repo")
        } else {
            None
        };
        if let Some(what) = what {
            return Err(Error::config(format!(
                "--scratchpad ({}) が{what} ({}) の中。ハブと repo の中には panel のファイルを書かない (この会話の scratchpad を渡す)",
                path.display(),
                top.display()
            )));
        }
    }
    Ok(path)
}

/// `pjp hub panel open` を打つ。終了コード。
pub fn run_open(opts: &OpenOptions) -> u8 {
    let r = hello::SystemRunner;
    let result = (|| {
        let git = Git::find();
        let cwd = r.cwd()?;
        let mut out = std::io::stdout();
        // Orca の会話 (HC_TERMINAL_ID が無く ORCA_WORKTREE_ID がある): 正本を出し、cc-pages の会話のトップを Orca のタブで開く
        if r.env("HC_TERMINAL_ID").is_none()
            && let Some(worktree) = r.env("ORCA_WORKTREE_ID")
        {
            let (_, hub) = hello::hub_lines(git.as_ref(), &cwd, &Form::Orca { worktree });
            if hub.as_ref().and_then(Hub::flavor) != Some(Flavor::Orca) {
                let _ = writeln!(
                    out,
                    "panel は使わない: Orca のハブの外 (panel はハブの会話だけで使う)。返答の文だけで進める"
                );
                return Ok(exit::OK);
            }
            let scratchpad = check_scratchpad(git.as_ref(), &opts.scratchpad)?;
            return crate::panel_orca::open(&r, &Files::at(&scratchpad), opts.dry_run, &mut out);
        }
        let (_, hub) = hello::hub_lines(git.as_ref(), &cwd, &Form::Hc);
        // 使えないハブ・会話では、引数によらず「使わない」だけを出す
        let ctx = match prepare(&r, hub.as_ref()) {
            Prep::Skip(why) => {
                let _ = writeln!(out, "panel は使わない: {why}。返答の文だけで進める");
                return Ok(exit::OK);
            }
            Prep::Ready(ctx) => ctx,
        };
        let scratchpad = check_scratchpad(git.as_ref(), &opts.scratchpad)?;
        open(&r, &ctx, &Files::at(&scratchpad), opts.dry_run, &mut out)
    })();
    exit::report("pjp hub panel open", result, &mut std::io::stderr())
}

/// `pjp hub panel questions` を打つ。終了コード。
pub fn run_questions(opts: &QuestionsOptions) -> u8 {
    let r = hello::SystemRunner;
    let result = (|| {
        let git = Git::find();
        let cwd = r.cwd()?;
        let (_, hub) = hello::hub_lines(git.as_ref(), &cwd, &Form::Hc);
        let mut out = std::io::stdout();
        let ctx = match prepare(&r, hub.as_ref()) {
            Prep::Skip(why) => {
                let _ = writeln!(out, "panel は使わない: {why}。返答の文だけで進める");
                return Ok(exit::OK);
            }
            Prep::Ready(ctx) => ctx,
        };
        let scratchpad = check_scratchpad(git.as_ref(), &opts.scratchpad)?;
        questions(
            &r,
            &ctx,
            &Files::at(&scratchpad),
            opts.action,
            opts.dry_run,
            &mut out,
        )
    })();
    exit::report("pjp hub panel questions", result, &mut std::io::stderr())
}

/// `pjp hub panel refocus` を打つ。終了コード。
pub fn run_refocus(opts: &RefocusOptions) -> u8 {
    let r = hello::SystemRunner;
    let result = (|| {
        let scratchpad = check_scratchpad(Git::find().as_ref(), &opts.scratchpad)?;
        let terminal = r
            .env("HC_TERMINAL_ID")
            .ok_or_else(|| Error::config("hc の端末の外です (HC_TERMINAL_ID が無い)"))?;
        refocus(
            &r,
            &terminal,
            &Files::at(&scratchpad),
            opts.minutes,
            &mut std::io::stdout(),
        )
    })();
    exit::report("pjp hub panel refocus", result, &mut std::io::stderr())
}

// ---- hc と herdr-app -------------------------------------------------------------------------------------------------

fn first_line(s: &str) -> &str {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

/// hc を打って JSON を読む。落ちたら、見せる 1 行。
fn hc_json(r: &dyn Runner, args: &[&str]) -> std::result::Result<Value, String> {
    let shown = format!("hc {}", args.first().copied().unwrap_or_default());
    let out = r
        .run(&herdr::command("hc").args(args).timeout(WAIT))
        .map_err(|e| format!("{shown} を打てません: {e}"))?;
    if out.timed_out {
        return Err(format!("{shown} が {} 秒で返りません", WAIT.as_secs()));
    }
    if !out.success() {
        return Err(format!("{shown} が落ちました: {}", first_line(&out.stderr)));
    }
    serde_json::from_str(&out.stdout).map_err(|_| format!("{shown} の出力を JSON として読めません"))
}

/// hc の core の doc `herdr-app` (このマシンの space の tab の木) を読む (`hc connect` の stdin に JSON-RPC の要求を 1 行)。
fn hc_doc(r: &dyn Runner) -> std::result::Result<Value, String> {
    let request =
        json!({"jsonrpc": "2.0", "id": 1, "method": "doc.get", "params": {"name": "herdr-app"}});
    let cmd = herdr::command("hc")
        .arg("connect")
        .stdin_bytes(format!("{request}\n"))
        .timeout(WAIT);
    let out = r
        .run(&cmd)
        .map_err(|e| format!("hc connect を打てません: {e}"))?;
    if out.timed_out || !out.success() {
        return Err(format!(
            "hc connect が落ちました: {}",
            if out.timed_out {
                "時間切れ"
            } else {
                first_line(&out.stderr)
            }
        ));
    }
    let reply = out
        .stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .find(|v| v["id"] == json!(1))
        .ok_or("hc connect (doc.get) の返りを読めません")?;
    if let Some(e) = reply.get("error") {
        return Err(format!(
            "doc.get が断った: {}",
            e["message"].as_str().unwrap_or("?")
        ));
    }
    match &reply["result"]["value"] {
        Value::Null => Err("doc herdr-app がまだ無い".to_owned()),
        v => Ok(v.clone()),
    }
}

/// herdr-app を打って JSON を読む。`{"error": …}` を返した・落ちたら、見せる 1 行。
fn app(r: &dyn Runner, args: &[&str]) -> std::result::Result<Value, String> {
    let shown = format!("herdr-app {}", args[..args.len().min(2)].join(" "));
    let out = r
        .run(&herdr::command("herdr-app").args(args).timeout(WAIT))
        .map_err(|e| format!("{shown} を打てません: {e}"))?;
    let v: Value = serde_json::from_str(out.stdout.trim()).unwrap_or(Value::Null);
    if let Some(e) = v.get("error") {
        return Err(format!(
            "{shown}: {}",
            e.as_str().map_or_else(|| e.to_string(), str::to_owned)
        ));
    }
    if out.timed_out {
        return Err(format!("{shown} が {} 秒で返りません", WAIT.as_secs()));
    }
    if !out.success() {
        let line = first_line(&out.stderr);
        return Err(if line.is_empty() {
            format!(
                "{shown} が落ちました (終了コード {})",
                out.code.map_or("?".to_owned(), |c| c.to_string())
            )
        } else {
            format!("{shown} が落ちました: {line}")
        });
    }
    if v.is_null() {
        return Err(format!("{shown} の出力を JSON として読めません"));
    }
    Ok(v)
}

fn app_do(r: &dyn Runner, command: &str, args: &Value) -> std::result::Result<Value, String> {
    app(r, &["do", command, &args.to_string()])
}

fn str_of(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// `herdr-app status` の、ユーザーが今見ている space・tab と、キーボードのあるペイン。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Screen {
    pub space: Option<String>,
    pub tab: Option<String>,
    pub focused: Option<String>,
}

fn screen(r: &dyn Runner) -> std::result::Result<Screen, String> {
    let v = app(r, &["status"])?;
    Ok(Screen {
        space: str_of(&v["space"]),
        tab: str_of(&v["tab"]),
        focused: str_of(&v["focused_pane"]),
    })
}

/// この会話の端末のペインと、それが入っている space・tab (`herdr-app ls` の形)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub pane: String,
    pub space: String,
    pub tab: String,
    pub space_name: String,
}

impl Place {
    fn shown_by(&self, s: &Screen) -> bool {
        s.space.as_deref() == Some(self.space.as_str())
            && s.tab.as_deref() == Some(self.tab.as_str())
    }
}

/// `herdr-app ls` の答え (`{"spaces": [{"id", "name", "tabs": [{"id", "terminals": [{"terminal", "pane", …}]}]}]}`) から、
/// 端末 `terminal` のペインを引く。
pub fn locate(ls: &Value, terminal: &str) -> Option<Place> {
    for space in ls["spaces"].as_array()? {
        for tab in space["tabs"].as_array().into_iter().flatten() {
            for t in tab["terminals"].as_array().into_iter().flatten() {
                if t["terminal"].as_str() != Some(terminal) {
                    continue;
                }
                if let Some(pane) = str_of(&t["pane"]) {
                    return Some(Place {
                        pane,
                        space: str_of(&space["id"]).unwrap_or_default(),
                        tab: str_of(&tab["id"]).unwrap_or_default(),
                        space_name: str_of(&space["name"]).unwrap_or_default(),
                    });
                }
            }
        }
    }
    None
}

/// doc の、この端末へ向いた panel のペイン 1 つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelPane {
    pub id: String,
    /// props の role (`summary`・`questions`。無ければ空)。
    pub role: String,
    /// props の file。
    pub file: String,
}

/// doc から読んだもの。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocView {
    /// mod pjp-hub-panel のペインのうち、props の terminal がこの端末のもの (doc の順)。
    pub panes: Vec<PanelPane>,
    /// doc に、この端末のペイン (`herdr-app ls` の pane) があるか。無ければ doc を当てにしない (書き遅れ・別の形)。
    pub has_terminal: bool,
}

/// doc (`{"spaces": [{"tabs": [{"root": <木>}]}]}`) の木をたどって読む。木の形 (row・column・stack・floating) によらず、
/// `type` が block の node の `content` を見る。
pub fn read_doc(doc: &Value, terminal: &str, terminal_pane: &str) -> DocView {
    fn walk(v: &Value, terminal: &str, terminal_pane: &str, view: &mut DocView) {
        match v {
            Value::Object(o) => {
                if o.get("type").and_then(Value::as_str) == Some("block")
                    && let Some(content) = o.get("content")
                {
                    let id = o.get("id").and_then(Value::as_str).unwrap_or_default();
                    if content["mod"].as_str() == Some(PANEL_MOD)
                        && content["props"]["terminal"].as_str() == Some(terminal)
                        && !id.is_empty()
                    {
                        view.panes.push(PanelPane {
                            id: id.to_owned(),
                            role: content["props"]["role"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned(),
                            file: content["props"]["file"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned(),
                        });
                    }
                    if id == terminal_pane && content["terminal"].as_str() == Some(terminal) {
                        view.has_terminal = true;
                    }
                }
                for child in o.values() {
                    walk(child, terminal, terminal_pane, view);
                }
            }
            Value::Array(a) => a
                .iter()
                .for_each(|c| walk(c, terminal, terminal_pane, view)),
            _ => {}
        }
    }
    let mut view = DocView::default();
    walk(doc, terminal, terminal_pane, &mut view);
    view
}

// ---- panel.json ------------------------------------------------------------------------------------------------------

/// 配った mod が進み具合の木の節 (`type: "work"`) を知っているか (`main.js` の頭のコメント、最初の `import ` の行より前に
/// その字があるか。`references/panel.md` の「当てる順と、古い mod のとき」の 1 行と同じ見分け)。
pub fn mod_knows_work(main_js: &str) -> bool {
    main_js
        .lines()
        .take_while(|l| !l.starts_with("import "))
        .any(|l| l.contains("type: \"work\""))
}

/// 初めの panel.json。title は space の名前 (無ければチケット)、進み具合の木の根にこの会話の行 (チケットがあれば id に)。Q&A の
/// 節は置かない (ユーザーの問いに初めて答えるときに会話が足す)。進み具合の木を知らない mod なら、前の一覧の節 (PR と、
/// チケットがあればチケット) にする。
pub fn initial_panel(space_name: &str, ticket: Option<&str>, work: bool, updated: &str) -> Value {
    let name = space_name.trim();
    let title = if !name.is_empty() {
        name
    } else {
        ticket.unwrap_or("ハブ")
    };
    // 行の題は、名前の頭のチケットの ID を除いたもの (ID は行の id で出る)
    let topic = ticket
        .and_then(|t| name.strip_prefix(t))
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map_or(name, str::trim);
    let topic = if topic.is_empty() {
        "この会話"
    } else {
        topic
    };
    let sections = if work {
        let mut row = Map::new();
        if let Some(t) = ticket {
            row.insert("id".to_owned(), json!(t));
        }
        row.insert("title".to_owned(), json!(topic));
        row.insert("who".to_owned(), json!("ハブ"));
        json!([{"type": "work", "id": "work", "title": "チケット・進み具合・PR", "rows": [row]}])
    } else {
        let mut list = vec![json!({"type": "prs", "id": "prs", "title": "PR", "rows": []})];
        if let Some(t) = ticket {
            list.push(
                json!({"type": "tickets", "id": "tickets", "title": "チケット",
                             "rows": [{"id": t, "title": topic, "note": "ハブ"}]}),
            );
        }
        Value::Array(list)
    };
    json!({"version": 1, "title": title, "updated": updated, "sections": sections})
}

/// JSON の文字 (末尾に改行)。
fn pretty(v: &Value) -> String {
    let mut s = serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string());
    s.push('\n');
    s
}

/// ファイルを JSON として読む (無い・読めない・JSON でなければ None)。
fn read_json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_str(&decode_text(&bytes)).ok()
}

/// JSON を書き、読み直して JSON として読めるかを確かめる (panel は JSON の文字列の中の生の改行などを読めない。serde_json も
/// それを断る)。
fn write_json(path: &Path, v: &Value) -> Result<()> {
    write_atomic(path, &pretty(v))?;
    let back = std::fs::read(path)
        .map_err(|e| Error::io(format!("{} を読めません", path.display()), &e))?;
    serde_json::from_str::<Value>(&decode_text(&back)).map_err(|e| {
        Error::failure(format!(
            "{} を書いたが JSON として読めない: {e}",
            path.display()
        ))
    })?;
    Ok(())
}

/// 今の panel.json。
#[derive(Debug, Clone, PartialEq, Eq)]
enum PanelJson {
    /// 無かったので初めの中身を書いた (dry-run では、書くはずだった)。
    Wrote,
    /// あった (書き換えない)。
    Kept,
    /// あるが JSON として読めない (わけ。書き換えない。会話が直す)。
    Broken(String),
}

/// panel.json が無ければ初めの中身を書く。
fn ensure_panel_json(
    r: &dyn Runner,
    ctx: &Ctx,
    files: &Files,
    place: &Place,
    ticket: Option<&str>,
    dry_run: bool,
) -> Result<PanelJson> {
    if files.panel.exists() {
        let bytes = std::fs::read(&files.panel)
            .map_err(|e| Error::io(format!("{} を読めません", files.panel.display()), &e))?;
        return Ok(match serde_json::from_str::<Value>(&decode_text(&bytes)) {
            Ok(_) => PanelJson::Kept,
            Err(e) => PanelJson::Broken(e.to_string()),
        });
    }
    if dry_run {
        return Ok(PanelJson::Wrote);
    }
    let main = std::fs::read(herdr::panel_mod_main(&ctx.app_home))
        .map(|b| decode_text(&b))
        .unwrap_or_default();
    let t = r.now()?.to_jst();
    let updated = format!("{:02}/{:02} {:02}:{:02}", t.month, t.day, t.hour, t.minute);
    let v = initial_panel(&place.space_name, ticket, mod_knows_work(&main), &updated);
    write_json(&files.panel, &v)?;
    Ok(PanelJson::Wrote)
}

/// 控え (panes.json) を書く。あれば読んで、ほかの欄 (開き直しの途中の `closing` など) は残す。
fn write_panes(
    files: &Files,
    terminal: &str,
    terminal_pane: &str,
    summary: &str,
    questions: Option<&str>,
) -> Result<()> {
    let mut rec = read_json(&files.panes)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    rec.insert("file".to_owned(), json!(files.app_str()));
    rec.insert("source".to_owned(), json!(files.panel_str()));
    rec.insert("terminal".to_owned(), json!(terminal));
    rec.insert("terminalPane".to_owned(), json!(terminal_pane));
    rec.insert("summary".to_owned(), json!(summary));
    rec.insert(
        "questions".to_owned(),
        questions.map_or(Value::Null, |q| json!(q)),
    );
    write_json(&files.panes, &Value::Object(rec))
}

fn same_file(a: &str, b: &str) -> bool {
    !a.is_empty() && paths::same_path(a, b, cfg!(windows))
}

// ---- open ------------------------------------------------------------------------------------------------------------

/// doc で見たまとめ。
#[derive(Debug, Clone, PartialEq, Eq)]
enum Summary {
    /// この会話の写しを読むまとめが生きている。
    Same(PanelPane),
    /// この会話の正本を直に読むまとめ (前の形) が生きている。
    Old(PanelPane),
    /// 別の panel.json のまとめが生きている。
    Other(PanelPane),
    /// 生きているまとめは無い。
    None,
    /// 確かめられない (わけ)。
    Unknown(String),
}

/// doc を読み、この端末のまとめを見る。読めた doc の中身も返す (問いのペインを控えに写すため)。
fn find_summary(
    r: &dyn Runner,
    terminal: &str,
    place: &Place,
    files: &Files,
) -> (Summary, Option<DocView>) {
    let view = match hc_doc(r) {
        Ok(doc) => read_doc(&doc, terminal, &place.pane),
        Err(e) => return (Summary::Unknown(e), None),
    };
    if !view.has_terminal {
        return (
            Summary::Unknown(format!(
                "hc の doc herdr-app に、この端末のペイン ({}) が無い",
                place.pane
            )),
            None,
        );
    }
    let (app, source) = (files.app_str(), files.panel_str());
    let summaries: Vec<&PanelPane> = view.panes.iter().filter(|p| p.role == "summary").collect();
    let found = if let Some(p) = summaries.iter().find(|p| same_file(&p.file, &app)) {
        Summary::Same((*p).clone())
    } else if let Some(p) = summaries.iter().find(|p| same_file(&p.file, &source)) {
        Summary::Old((*p).clone())
    } else {
        summaries
            .first()
            .map_or(Summary::None, |p| Summary::Other((*p).clone()))
    };
    (found, Some(view))
}

/// doc にある、この端末の問いのペイン (この会話の写しを読むもの)。
fn questions_in(view: Option<&DocView>, files: &Files) -> Option<String> {
    let app = files.app_str();
    view?
        .panes
        .iter()
        .find(|p| p.role == "questions" && same_file(&p.file, &app))
        .map(|p| p.id.clone())
}

/// 開く (と、開いていれば控えと label を合わせる)。
pub fn open(
    r: &dyn Runner,
    ctx: &Ctx,
    files: &Files,
    dry_run: bool,
    out: &mut dyn Write,
) -> Result<u8> {
    let term = hc_json(r, &["get", &ctx.terminal, "--json"]).map_err(Error::failure)?;
    let label = |key: &str| str_of(&term["labels"][key]);
    let panel_label = label(LABEL_PANEL);
    let ticket = label(LABEL_TICKET);
    let ls = app(r, &["ls"]).map_err(Error::failure)?;
    let place = locate(&ls, &ctx.terminal).ok_or_else(|| {
        Error::failure(format!(
            "herdr-app ls にこの端末 ({}) が無い。herdr-app の窓に出ている端末の会話でだけ開ける",
            ctx.terminal
        ))
    })?;
    let panel = files.panel_str();
    let app_file = files.app_str();
    let record = read_json(&files.panes);
    let record_summary = record.as_ref().and_then(|v| str_of(&v["summary"]));
    let has_record = record_summary.is_some() || panel_label.is_some();

    let (mut found, mut view) = find_summary(r, &ctx.terminal, &place, files);
    if found == Summary::None && has_record {
        // 控えはあるのに doc に無い: herdr-app が doc を書き遅れているかもしれないので、少し待って読み直す
        r.sleep(DOC_LAG);
        (found, view) = find_summary(r, &ctx.terminal, &place, files);
    }
    let dry = if dry_run { "(--dry-run) " } else { "" };

    match found {
        Summary::Same(p) => {
            let _ = writeln!(
                out,
                "{dry}panel のまとめはもう開いている (ペイン {}・写し {app_file}・正本 {panel})。開かない",
                p.id
            );
            let mut code = exit::OK;
            // 欠けた控え・label・panel.json だけを埋める
            if !files.panel.exists() {
                match ensure_panel_json(r, ctx, files, &place, ticket.as_deref(), dry_run) {
                    Ok(_) => {
                        let _ =
                            writeln!(out, "  {dry}panel.json が無かったので、初めの中身を書いた");
                    }
                    Err(e) => {
                        let _ = writeln!(out, "!!  panel.json を書けない: {e}");
                        code = exit::FAILURE;
                    }
                }
            }
            let rec_ok = record.as_ref().is_some_and(|v| {
                str_of(&v["summary"]).as_deref() == Some(p.id.as_str())
                    && str_of(&v["file"]).is_some_and(|f| same_file(&f, &app_file))
            });
            if !rec_ok {
                let questions = questions_in(view.as_ref(), files);
                if dry_run {
                    let _ = writeln!(out, "  {dry}控え {} を書く", files.panes.display());
                } else if let Err(e) = write_panes(
                    files,
                    &ctx.terminal,
                    &place.pane,
                    &p.id,
                    questions.as_deref(),
                ) {
                    let _ = writeln!(out, "!!  控えを書けない: {e}");
                    code = exit::FAILURE;
                } else {
                    let _ = writeln!(out, "  控え {} を書いた", files.panes.display());
                }
            }
            if !panel_label.as_deref().is_some_and(|l| same_file(l, &panel)) {
                code = code.max(put_label(r, ctx, &panel, dry_run, out));
            }
            // 写しと cc-pages を今の正本にそろえる (会話のトップの URL も出る)
            if !dry_run && files.panel.is_file() {
                let pushed = crate::panel_push::push(r, &files.panel);
                crate::panel_push::report(&pushed, out);
                if !pushed.ok() {
                    code = exit::FAILURE;
                }
            }
            Ok(code)
        }
        Summary::Old(p) => {
            let questions: Vec<String> = view
                .as_ref()
                .map(|v| {
                    v.panes
                        .iter()
                        .filter(|q| q.role == "questions" && same_file(&q.file, &panel))
                        .map(|q| q.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            migrate(
                r,
                ctx,
                files,
                &place,
                &p,
                &questions,
                &ls_panes(&ls),
                ticket.as_deref(),
                dry_run,
                out,
            )
        }
        Summary::Other(p) => {
            let _ = writeln!(
                out,
                "!!  この端末のまとめは、別の panel.json ({}) で開いている (ペイン {})。開かない。今の scratchpad で \
                 開き直すなら、pjp-hc-hub の references/panel.md の「開き直す・置き場所を移す」(古いペインは ID で閉じる)",
                p.file, p.id
            );
            Ok(exit::FAILURE)
        }
        Summary::Unknown(why) if has_record => {
            let what = match (&record_summary, &panel_label) {
                (Some(s), _) => format!("控え {} の summary {s}", files.panes.display()),
                (None, Some(l)) => format!("label {LABEL_PANEL}={l}"),
                (None, None) => String::new(),
            };
            let _ = writeln!(
                out,
                "{dry}panel のまとめを開いた控え ({what}) がある。生きているかは確かめられない ({why}) ので、開かない。panel が \
                 見えないなら、pjp-hc-hub の references/panel.md の「開き直す・置き場所を移す」"
            );
            // 控えがこの会話の写しか正本 (前の形) を指していれば、label の欠けだけを埋める (hook が開いていない会話と読まないように)
            let record_file = record.as_ref().and_then(|v| str_of(&v["file"]));
            if panel_label.is_none()
                && record_file.is_some_and(|f| same_file(&f, &app_file) || same_file(&f, &panel))
            {
                return Ok(put_label(r, ctx, &panel, dry_run, out));
            }
            Ok(exit::OK)
        }
        Summary::Unknown(why) => {
            let _ = writeln!(
                out,
                "note: まとめが開いているかを doc で確かめられない ({why})。控えも label も無いので開く"
            );
            split_open(r, ctx, files, &place, ticket.as_deref(), None, dry_run, out)
        }
        Summary::None => {
            if let Some(s) = &record_summary {
                let _ = writeln!(out, "note: 控えのまとめ ({s}) はもう無い。開き直す");
            }
            let questions = questions_in(view.as_ref(), files);
            split_open(
                r,
                ctx,
                files,
                &place,
                ticket.as_deref(),
                questions.as_deref(),
                dry_run,
                out,
            )
        }
    }
}

/// この端末に label `pjp.panel` を付ける。終了コード。
fn put_label(r: &dyn Runner, ctx: &Ctx, panel: &str, dry_run: bool, out: &mut dyn Write) -> u8 {
    if dry_run {
        let _ = writeln!(out, "  (--dry-run) label {LABEL_PANEL}={panel} を付ける");
        return exit::OK;
    }
    match hc_json(
        r,
        &[
            "label",
            &ctx.terminal,
            &format!("{LABEL_PANEL}={panel}"),
            "--json",
        ],
    ) {
        Ok(_) => {
            let _ = writeln!(out, "  label {LABEL_PANEL}={panel} を付けた");
            exit::OK
        }
        Err(e) => {
            let _ = writeln!(
                out,
                "!!  label {LABEL_PANEL} を付けられない ({e})。pjp mark panel '{panel}' で付け直す (付かないと、hook が panel を \
                 開いていない会話と読む)"
            );
            exit::FAILURE
        }
    }
}

/// 端末のペインを割って開き、端末の左へ移し、控えと label を書く。
#[allow(clippy::too_many_arguments)]
fn split_open(
    r: &dyn Runner,
    ctx: &Ctx,
    files: &Files,
    place: &Place,
    ticket: Option<&str>,
    questions: Option<&str>,
    dry_run: bool,
    out: &mut dyn Write,
) -> Result<u8> {
    split_open_with(r, ctx, files, place, ticket, questions, None, dry_run, out)
}

/// [`split_open`] の本体。`pushed` は先に正本を出した結果 (前の形の開き直しが、閉じる前に出して確かめたもの。None なら、ここで出す)。
#[allow(clippy::too_many_arguments)]
fn split_open_with(
    r: &dyn Runner,
    ctx: &Ctx,
    files: &Files,
    place: &Place,
    ticket: Option<&str>,
    questions: Option<&str>,
    pushed: Option<crate::panel_push::Pushed>,
    dry_run: bool,
    out: &mut dyn Write,
) -> Result<u8> {
    let panel = files.panel_str();
    let app_file = files.app_str();
    let props = json!({"file": app_file, "terminal": ctx.terminal, "role": "summary"});
    let split = json!({"direction": "right", "pane": place.pane, "mod": PANEL_MOD, "props": props});
    if dry_run {
        let what = match ensure_panel_json(r, ctx, files, place, ticket, true)? {
            PanelJson::Wrote => "初めの中身を書く",
            PanelJson::Kept => "あるので書き換えない",
            PanelJson::Broken(_) => "あるが JSON として読めない (書き換えない。直す)",
        };
        let _ = writeln!(out, "(--dry-run) 開くなら:");
        let _ = writeln!(out, "  正本 {panel}: {what}");
        let _ = writeln!(
            out,
            "  正本を出す: {} panel '{panel}' (写し {app_file} と cc-pages)",
            r.sibling("mark").display()
        );
        let _ = writeln!(out, "  herdr-app do pane.split {split}");
        let _ = writeln!(
            out,
            "  herdr-app do pane.swap (新しいペインと {} を入れ替えて、端末の左へ)",
            place.pane
        );
        let _ = writeln!(out, "  控え {} を書く", files.panes.display());
        let _ = writeln!(out, "  label {LABEL_PANEL}={panel} を付ける");
        return Ok(exit::OK);
    }

    match ensure_panel_json(r, ctx, files, place, ticket, false)? {
        PanelJson::Wrote => {
            let _ = writeln!(out, "正本 {panel} に初めの中身を書いた");
        }
        PanelJson::Kept => {}
        PanelJson::Broken(e) => {
            let _ = writeln!(
                out,
                "!!  正本 {panel} を JSON として読めない ({e})。pjp-hc-hub の references/panel.md の「panel.json を壊さない」で直す"
            );
        }
    }
    // mod のペインは写しを読む。写しを書いてから割る (写しのフォルダが無いと、mod が見張れない)
    let pushed = match pushed {
        Some(p) => p,
        None => {
            let p = crate::panel_push::push(r, &files.panel);
            crate::panel_push::report(&p, out);
            p
        }
    };
    if !files.app.is_file() {
        let _ = writeln!(
            out,
            "!!  写し {app_file} が無いので、まとめのペインを開かない。正本を直して pjp hub panel push --scratchpad '{}' を打ち、開き直す",
            files.scratchpad.display()
        );
        return Ok(exit::FAILURE);
    }

    let before = screen(r);
    let new = app_do(r, "pane.split", &split).and_then(|v| {
        str_of(&v["pane"])
            .ok_or_else(|| format!("herdr-app do pane.split の答えに pane が無い: {v}"))
    });
    let new = match new {
        Ok(id) => id,
        Err(e) => {
            let _ = writeln!(
                out,
                "!!  まとめのペインを開けない ({e})。控えと label は書かない。返答の文だけで進める"
            );
            return Ok(exit::FAILURE);
        }
    };
    let after = screen(r);
    let mut code = exit::OK;

    // ユーザーが見ている tab で割ると、キーボードが新しいペインへ動く。同じ space・tab のままなら前のペインへ戻す
    match (&before, &after) {
        (Ok(b), Ok(a)) => {
            if let Some(prev) = b.focused.as_deref()
                && prev != new
                && a.focused.as_deref() == Some(new.as_str())
                && a.space == b.space
                && a.tab == b.tab
            {
                focus_back(r, ctx, place, prev, out);
            }
        }
        _ => {
            let _ = writeln!(
                out,
                "!!  herdr-app status が読めない (キーボードの先を確かめられない)"
            );
        }
    }

    // まとめは端末の左に置く (herdr-app の split は右か下にしか置かない)
    let swap = json!({"pane": new, "target": place.pane});
    let swapped = app_do(r, "pane.swap", &swap).or_else(|_| app_do(r, "pane.swap", &swap));
    if let Err(e) = swapped {
        let _ = writeln!(
            out,
            "!!  まとめを端末の左へ移せない ({e})。まとめは端末の右にある (panel は使える)。ユーザーは、ペインの上端の真ん中の \
             つまみをドラッグして入れ替えられる"
        );
    }

    match write_panes(files, &ctx.terminal, &place.pane, &new, questions) {
        Ok(()) => {}
        Err(e) => {
            let _ = writeln!(out, "!!  控えを書けない: {e}");
            code = exit::FAILURE;
        }
    }
    let _ = writeln!(
        out,
        "panel のまとめを開いた: ペイン {new} (端末のペイン {} の左)",
        place.pane
    );
    let _ = writeln!(out, "  控え: {}", files.panes.display());
    code = code.max(put_label(r, ctx, &panel, false, out));

    if let (Ok(b), Ok(s)) = (&before, screen(r))
        && (s.space != b.space || s.tab != b.tab || s.focused != b.focused)
    {
        let _ = writeln!(
            out,
            "!!  画面かキーボードの先が、開く前と違う (space={} tab={} focused={})。同じ space・tab でキーボードだけが動いていれば \
             herdr-app do pane.focus で前のペインへ戻す。space か tab が替わっていれば何も打たず、返答に 1 行書く",
            s.space.as_deref().unwrap_or("-"),
            s.tab.as_deref().unwrap_or("-"),
            s.focused.as_deref().unwrap_or("-")
        );
    }
    if let Ok(b) = &before
        && !place.shown_by(b)
    {
        let _ = writeln!(
            out,
            "見ていない tab で割った ({new})。ユーザーが来たとき、キーボードは panel のペインに残る。裏で流す (run_in_background): \
             pjp hub panel refocus --scratchpad '{}'",
            files.scratchpad.display()
        );
    }
    let _ = writeln!(
        out,
        "返答にも 1 行で書く: まとめ {new} · file {app_file} · 正本 {panel} · terminal {} · 端末のペイン {}",
        ctx.terminal, place.pane
    );
    if !pushed.ok() {
        code = exit::FAILURE;
    }
    Ok(code)
}

/// 控えを書き替える (ほかの欄は残す。`file` は写し、`source` は正本)。
fn update_record(files: &Files, f: impl FnOnce(&mut Map<String, Value>)) -> Result<()> {
    let mut rec = read_json(&files.panes)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    rec.insert("file".to_owned(), json!(files.app_str()));
    rec.insert("source".to_owned(), json!(files.panel_str()));
    f(&mut rec);
    write_json(&files.panes, &Value::Object(rec))
}

/// 前の形 (正本を直に読むペイン) で開いたまとめを、写しを読むまとめに開き直す: この端末の、正本を読む問いのペインとまとめを閉じてから
/// (閉じる間は控えの `closing` に残す。pjp-hc-hub の references/panel.md の「開き直す・置き場所を移す」の手を道具がする)、写しで開く。
/// 問いのペインは開き直さない (問いがあれば `pjp hub panel questions --open`)。
#[allow(clippy::too_many_arguments)]
fn migrate(
    r: &dyn Runner,
    ctx: &Ctx,
    files: &Files,
    place: &Place,
    old: &PanelPane,
    questions: &[String],
    terminal_panes: &[String],
    ticket: Option<&str>,
    dry_run: bool,
    out: &mut dyn Write,
) -> Result<u8> {
    let dry = if dry_run { "(--dry-run) " } else { "" };
    let mut closing: Vec<String> = questions.to_vec();
    closing.push(old.id.clone());
    let _ = writeln!(
        out,
        "{dry}panel のまとめ (ペイン {}) は前の形 (正本 {} を直に読む)。閉じて、写し {} を読むまとめに開き直す",
        old.id,
        files.panel_str(),
        files.app_str()
    );
    if let Some(id) = closing.iter().find(|id| terminal_panes.contains(id)) {
        let _ = writeln!(
            out,
            "!!  {id} は herdr-app ls に出る (端末のペイン)。閉じないので開き直さない"
        );
        return Ok(exit::FAILURE);
    }
    if dry_run {
        let _ = writeln!(out, "  {dry}閉じる: {}", closing.join(", "));
        return split_open(r, ctx, files, place, ticket, None, true, out);
    }
    // 閉じる前に正本を出し、写しができるかを確かめる (写しが無いまま閉じると、前の形のペインも消えて panel が無くなる)
    let pushed = crate::panel_push::push(r, &files.panel);
    crate::panel_push::report(&pushed, out);
    if !files.app.is_file() {
        let _ = writeln!(
            out,
            "!!  写し {} が無いので、前の形のペインを閉じない (開き直さない)。正本を直して pjp hub panel push --scratchpad '{}' を打ち、開き直す",
            files.app_str(),
            files.scratchpad.display()
        );
        return Ok(exit::FAILURE);
    }
    let order = closing.clone();
    update_record(files, |rec| {
        rec.insert("summary".to_owned(), Value::Null);
        rec.insert("questions".to_owned(), Value::Null);
        rec.insert("closing".to_owned(), json!(closing));
    })?;
    for id in &order {
        match app(r, &["do", "pane.close", "--pane", id]) {
            Ok(_) => {
                let _ = writeln!(out, "  前の形のペイン {id} を閉じた");
            }
            Err(e) if e.contains("no pane") => {
                let _ = writeln!(out, "  前の形のペイン {id} はもう無い");
            }
            Err(e) => {
                let _ = writeln!(
                    out,
                    "!!  前の形のペイン {id} を閉じられない ({e})。開き直さない (控えの closing に残した。pjp-hc-hub の references/panel.md の「開き直す・置き場所を移す」の 4. から続ける)"
                );
                return Ok(exit::FAILURE);
            }
        }
        update_record(files, |rec| {
            let left: Vec<Value> = rec
                .get("closing")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|v| v.as_str() != Some(id.as_str()))
                .cloned()
                .collect();
            rec.insert("closing".to_owned(), Value::Array(left));
        })?;
    }
    update_record(files, |rec| {
        rec.remove("closing");
    })?;
    if !questions.is_empty() {
        let _ = writeln!(
            out,
            "  問いのペインも閉じた。答えていない問いがあれば pjp hub panel questions --scratchpad '{}' --open で開く",
            files.scratchpad.display()
        );
    }
    split_open_with(r, ctx, files, place, ticket, None, Some(pushed), false, out)
}

/// split で新しいペインへ動いたキーボードを、前のペインへ戻す (前のペインがこの端末なら、端末を名指しして 1 度だけ打ち直す)。
fn focus_back(r: &dyn Runner, ctx: &Ctx, place: &Place, prev: &str, out: &mut dyn Write) {
    match app_do(r, "pane.focus", &json!({"pane": prev})) {
        Ok(_) => {
            let _ = writeln!(out, "  キーボードを {prev} へ戻した");
        }
        Err(e) if prev == place.pane => {
            match app_do(r, "pane.focus", &json!({"terminal": ctx.terminal})) {
                Ok(_) => {
                    let _ = writeln!(out, "  キーボードを端末 {} へ戻した", ctx.terminal);
                }
                Err(e2) => {
                    let _ = writeln!(
                        out,
                        "!!  キーボードを {prev} へ戻せない ({e} / {e2})。pane.close では代わりにしない"
                    );
                }
            }
        }
        Err(e) => {
            let _ = writeln!(
                out,
                "!!  キーボードを {prev} へ戻せない ({e})。pane.close では代わりにしない"
            );
        }
    }
}

// ---- questions -------------------------------------------------------------------------------------------------------

/// この会話の panel のペインが読むファイル: 控えの `file` が正本なら正本 (前の形で開いた会話。開き直すまで前の形のまま)、ほかは写し。
fn pane_file(files: &Files, record: Option<&Value>) -> String {
    match record.and_then(|v| str_of(&v["file"])) {
        Some(f) if same_file(&f, &files.panel_str()) => files.panel_str(),
        _ => files.app_str(),
    }
}

/// 控えの `questions` を書き換える (ほかの欄は残す。`terminal`・`terminalPane` は今のものにする。`file` は無ければ `pane`、`summary` が
/// 無ければ null)。
fn set_record_questions(
    files: &Files,
    pane: &str,
    terminal: &str,
    terminal_pane: &str,
    questions: Option<&str>,
) -> Result<()> {
    let mut rec = read_json(&files.panes)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    rec.entry("file".to_owned()).or_insert(json!(pane));
    if pane != files.panel_str() {
        rec.entry("source".to_owned())
            .or_insert(json!(files.panel_str()));
    }
    rec.insert("terminal".to_owned(), json!(terminal));
    rec.insert("terminalPane".to_owned(), json!(terminal_pane));
    rec.entry("summary".to_owned()).or_insert(Value::Null);
    rec.insert(
        "questions".to_owned(),
        questions.map_or(Value::Null, |q| json!(q)),
    );
    write_json(&files.panes, &Value::Object(rec))
}

/// panel.json の問いの件数 (無い・読めない・questions が配列でなければ 0)。
fn question_count(files: &Files) -> usize {
    read_json(&files.panel)
        .and_then(|v| v["questions"].as_array().map(Vec::len))
        .unwrap_or(0)
}

/// doc で見た、この端末の問いのペイン。
#[derive(Debug, Clone, PartialEq, Eq)]
enum QuestionsSeen {
    /// doc を読めた。今の (この panel.json の) 問いのペインと、古い (ほかの panel.json の) 問いのペイン。まとめがあるか。
    Known {
        current: Vec<String>,
        old: Vec<String>,
        summary: bool,
    },
    /// 確かめられない (わけ)。
    Unknown(String),
}

fn see_questions(r: &dyn Runner, terminal: &str, place: &Place, pane: &str) -> QuestionsSeen {
    let view = match hc_doc(r) {
        Ok(doc) => read_doc(&doc, terminal, &place.pane),
        Err(e) => return QuestionsSeen::Unknown(e),
    };
    if !view.has_terminal {
        return QuestionsSeen::Unknown(format!(
            "hc の doc herdr-app に、この端末のペイン ({}) が無い",
            place.pane
        ));
    }
    let (mut current, mut old) = (Vec::new(), Vec::new());
    for p in view.panes.iter().filter(|p| p.role == "questions") {
        if same_file(&p.file, pane) {
            current.push(p.id.clone());
        } else {
            old.push(p.id.clone());
        }
    }
    let summary = view
        .panes
        .iter()
        .any(|p| p.role == "summary" && same_file(&p.file, pane));
    QuestionsSeen::Known {
        current,
        old,
        summary,
    }
}

/// 問いのペインを引いて控えを合わせ、`action` で開く・閉じる。
pub fn questions(
    r: &dyn Runner,
    ctx: &Ctx,
    files: &Files,
    action: QuestionsAction,
    dry_run: bool,
    out: &mut dyn Write,
) -> Result<u8> {
    let ls = app(r, &["ls"]).map_err(Error::failure)?;
    let place = locate(&ls, &ctx.terminal).ok_or_else(|| {
        Error::failure(format!(
            "herdr-app ls にこの端末 ({}) が無い。herdr-app の窓に出ている端末の会話でだけ使える",
            ctx.terminal
        ))
    })?;
    let record = read_json(&files.panes);
    let record_q = record.as_ref().and_then(|v| str_of(&v["questions"]));
    let record_summary = record.as_ref().and_then(|v| str_of(&v["summary"]));
    let dry = if dry_run { "(--dry-run) " } else { "" };
    // 問いのペインは、まとめと同じファイルを読む (前の形の会話は正本、ほかは写し)
    let pane = pane_file(files, record.as_ref());

    let mut seen = see_questions(r, &ctx.terminal, &place, &pane);
    if let (QuestionsSeen::Known { current, .. }, Some(_)) = (&seen, &record_q)
        && current.is_empty()
    {
        // 控えにはあるのに doc に無い: 開いたばかりで herdr-app が doc を書き遅れているかもしれないので、少し待って読み直す
        r.sleep(DOC_LAG);
        seen = see_questions(r, &ctx.terminal, &place, &pane);
    }

    // 控えを doc に合わせる (doc を読めたときだけ)
    let sync = |want: Option<&str>, out: &mut dyn Write| -> u8 {
        if record_q.as_deref() == want && record.is_some() {
            return exit::OK;
        }
        let shown = want.unwrap_or("null");
        if dry_run {
            let _ = writeln!(out, "  {dry}控えの questions を {shown} にする");
            return exit::OK;
        }
        match set_record_questions(files, &pane, &ctx.terminal, &place.pane, want) {
            Ok(()) => {
                let _ = writeln!(
                    out,
                    "  控えの questions を {shown} にした (前は {})",
                    record_q.as_deref().unwrap_or("null")
                );
                exit::OK
            }
            Err(e) => {
                let _ = writeln!(out, "!!  控えを書けない: {e}");
                exit::FAILURE
            }
        }
    };

    match action {
        QuestionsAction::Show => match &seen {
            QuestionsSeen::Known { current, old, .. } => {
                if current.is_empty() {
                    let _ = writeln!(out, "問いのペイン: なし");
                } else {
                    let _ = writeln!(out, "問いのペイン: {}", current.join(", "));
                }
                if current.len() > 1 {
                    let _ = writeln!(
                        out,
                        "!!  この panel.json の問いのペインが {} 個ある。--close で閉じてから --open で開き直す",
                        current.len()
                    );
                }
                if !old.is_empty() {
                    let _ = writeln!(
                        out,
                        "note: 古い panel.json の問いのペインがある ({})。--close で閉じる",
                        old.join(", ")
                    );
                }
                Ok(sync(current.first().map(String::as_str), out))
            }
            QuestionsSeen::Unknown(why) => {
                let _ = writeln!(
                    out,
                    "問いのペインを doc で確かめられない ({why})。控えの questions: {}",
                    record_q.as_deref().unwrap_or("null")
                );
                Ok(exit::OK)
            }
        },
        QuestionsAction::Open => {
            let n = question_count(files);
            if n == 0 {
                let _ = writeln!(
                    out,
                    "!!  panel.json ({}) の questions が空 (か読めない)。問いのペインは開かない。先に問いを書く",
                    files.panel.display()
                );
                return Ok(exit::FAILURE);
            }
            match &seen {
                QuestionsSeen::Known {
                    current, summary, ..
                } => {
                    if let Some(id) = current.first() {
                        let _ = writeln!(out, "{dry}問いのペインはもう開いている ({id})。開かない");
                        return Ok(sync(Some(id), out));
                    }
                    if !summary {
                        let _ = writeln!(
                            out,
                            "note: この panel.json のまとめのペインが無い (先に pjp hub panel open で開くと [まとめ | 端末 | 問い] になる)"
                        );
                    }
                }
                QuestionsSeen::Unknown(why) => {
                    if let Some(q) = &record_q {
                        let _ = writeln!(
                            out,
                            "{dry}問いのペインを開いた控え ({q}) がある。生きているかは確かめられない ({why}) ので、開かない"
                        );
                        return Ok(exit::OK);
                    }
                    let _ = writeln!(
                        out,
                        "note: 問いのペインがあるかを doc で確かめられない ({why})。控えにも無いので開く"
                    );
                }
            }
            // 写しを読む会話: 写しが無い・正本より古ければ、出してから開く (問いを書いて出し忘れても、問いのペインに出る)
            if pane == files.app_str() && !dry_run && copy_is_stale(files) {
                let pushed = crate::panel_push::push(r, &files.panel);
                crate::panel_push::report(&pushed, out);
                if !files.app.is_file() {
                    let _ = writeln!(
                        out,
                        "!!  写し {} が無いので、問いのペインを開かない。正本を直して pjp hub panel push --scratchpad '{}' を打つ",
                        files.app_str(),
                        files.scratchpad.display()
                    );
                    return Ok(exit::FAILURE);
                }
            }
            open_questions(r, ctx, files, &pane, &place, dry_run, out)
        }
        QuestionsAction::Close => {
            let targets: Vec<String> = match &seen {
                QuestionsSeen::Known { current, old, .. } => {
                    current.iter().chain(old.iter()).cloned().collect()
                }
                QuestionsSeen::Unknown(why) => {
                    let _ = writeln!(
                        out,
                        "note: 問いのペインを doc で確かめられない ({why})。控えの questions を閉じる"
                    );
                    record_q.iter().cloned().collect()
                }
            };
            if targets.is_empty() {
                let _ = writeln!(out, "{dry}閉じる問いのペインは無い");
                return Ok(if matches!(seen, QuestionsSeen::Known { .. }) {
                    sync(None, out)
                } else {
                    exit::OK
                });
            }
            let terminal_panes = ls_panes(&ls);
            let mut code = exit::OK;
            for id in &targets {
                if record_summary.as_deref() == Some(id.as_str()) {
                    let _ = writeln!(out, "!!  {id} は控えの summary (今のまとめ)。閉じない");
                    code = exit::FAILURE;
                    continue;
                }
                if terminal_panes.iter().any(|p| p == id) {
                    let _ = writeln!(
                        out,
                        "!!  {id} は herdr-app ls に出る (端末のペイン)。閉じない"
                    );
                    code = exit::FAILURE;
                    continue;
                }
                if dry_run {
                    let _ = writeln!(out, "{dry}問いのペイン {id} を閉じる");
                    continue;
                }
                // `--pane <ID>` の形で打つ (references/panel.md の「panel のペインを閉じる」。この形で効いたことを確かめてある)
                match app(r, &["do", "pane.close", "--pane", id]) {
                    Ok(_) => {
                        let _ = writeln!(out, "問いのペイン {id} を閉じた");
                    }
                    Err(e) if e.contains("no pane") => {
                        let _ = writeln!(out, "問いのペイン {id} はもう無い");
                    }
                    Err(e) => {
                        let _ = writeln!(out, "!!  問いのペイン {id} を閉じられない ({e})");
                        code = exit::FAILURE;
                    }
                }
            }
            if code == exit::OK {
                code = sync(None, out);
            } else {
                let _ = writeln!(out, "  閉じられないペインがあるので、控えは書き換えない");
            }
            Ok(code)
        }
    }
}

/// `herdr-app ls` に出るペイン (端末のペイン。panel などの mod のペインは出ない)。
fn ls_panes(ls: &Value) -> Vec<String> {
    let mut v = Vec::new();
    for space in ls["spaces"].as_array().into_iter().flatten() {
        for tab in space["tabs"].as_array().into_iter().flatten() {
            for t in tab["terminals"].as_array().into_iter().flatten() {
                if let Some(p) = str_of(&t["pane"]) {
                    v.push(p);
                }
            }
        }
    }
    v
}

/// 写しが無いか、正本より古いか (更新の時刻で比べる)。
fn copy_is_stale(files: &Files) -> bool {
    let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    match (mtime(&files.app), mtime(&files.panel)) {
        (Some(copy), Some(source)) => copy < source,
        (None, _) => true,
        (Some(_), None) => false,
    }
}

/// 端末のペインを割って問いのペインを開き (入れ替えない。props の file は `pane`)、控えの `questions` に書く。
fn open_questions(
    r: &dyn Runner,
    ctx: &Ctx,
    files: &Files,
    pane: &str,
    place: &Place,
    dry_run: bool,
    out: &mut dyn Write,
) -> Result<u8> {
    let props = json!({"file": pane, "terminal": ctx.terminal, "role": "questions"});
    let split = json!({"direction": "right", "pane": place.pane, "mod": PANEL_MOD, "props": props});
    if dry_run {
        let _ = writeln!(out, "(--dry-run) 開くなら:");
        let _ = writeln!(out, "  herdr-app do pane.split {split}");
        let _ = writeln!(
            out,
            "  控え {} の questions に新しいペインを書く",
            files.panes.display()
        );
        return Ok(exit::OK);
    }
    let before = screen(r);
    let new = app_do(r, "pane.split", &split).and_then(|v| {
        str_of(&v["pane"])
            .ok_or_else(|| format!("herdr-app do pane.split の答えに pane が無い: {v}"))
    });
    let new = match new {
        Ok(id) => id,
        Err(e) => {
            let _ = writeln!(
                out,
                "!!  問いのペインを開けない ({e})。控えは書き換えない。返答の文の問いで進める"
            );
            return Ok(exit::FAILURE);
        }
    };
    let after = screen(r);
    let mut code = exit::OK;
    match (&before, &after) {
        (Ok(b), Ok(a)) => {
            if let Some(prev) = b.focused.as_deref()
                && prev != new
                && a.focused.as_deref() == Some(new.as_str())
                && a.space == b.space
                && a.tab == b.tab
            {
                focus_back(r, ctx, place, prev, out);
            }
        }
        _ => {
            let _ = writeln!(
                out,
                "!!  herdr-app status が読めない (キーボードの先を確かめられない)"
            );
        }
    }
    if let Err(e) = set_record_questions(files, pane, &ctx.terminal, &place.pane, Some(&new)) {
        let _ = writeln!(out, "!!  控えを書けない: {e}");
        code = exit::FAILURE;
    }
    let _ = writeln!(
        out,
        "問いのペインを開いた: ペイン {new} (端末のペイン {} の右)",
        place.pane
    );
    if let Ok(b) = &before
        && !place.shown_by(b)
    {
        let _ = writeln!(
            out,
            "見ていない tab で割った ({new})。ユーザーが来たとき、キーボードは panel のペインに残る。裏で流す (run_in_background): \
             pjp hub panel refocus --scratchpad '{}'",
            files.scratchpad.display()
        );
    }
    Ok(code)
}

// ---- refocus ---------------------------------------------------------------------------------------------------------

/// ユーザーがこの会話の tab に来るまで待ち、来たときにキーボードが panel のペイン (控えの summary・questions) にあれば、
/// 端末のペイン (控えの terminalPane) へ戻す。来た最初の 1 回だけ見て終わる。`minutes` 分のうちに来なければ終わる。
pub fn refocus(
    r: &dyn Runner,
    terminal: &str,
    files: &Files,
    minutes: u64,
    out: &mut dyn Write,
) -> Result<u8> {
    let ls = app(r, &["ls"]).map_err(Error::failure)?;
    let place = locate(&ls, terminal)
        .ok_or_else(|| Error::failure(format!("herdr-app ls にこの端末 ({terminal}) が無い")))?;
    let secs = i64::try_from(minutes.saturating_mul(60)).unwrap_or(i64::MAX);
    let deadline = r.now()?.secs.saturating_add(secs);
    loop {
        if let Ok(s) = screen(r)
            && place.shown_by(&s)
        {
            let rec = read_json(&files.panes).unwrap_or(Value::Null);
            let panel_panes = [str_of(&rec["summary"]), str_of(&rec["questions"])];
            let back = str_of(&rec["terminalPane"]).unwrap_or_else(|| place.pane.clone());
            match s.focused {
                Some(f) if panel_panes.iter().flatten().any(|p| *p == f) => {
                    match app_do(r, "pane.focus", &json!({"pane": back})) {
                        Ok(_) => {
                            let _ = writeln!(
                                out,
                                "ユーザーが来た。キーボードを {f} から {back} へ戻した"
                            );
                            return Ok(exit::OK);
                        }
                        Err(e) => {
                            let _ = writeln!(
                                out,
                                "ユーザーが来た。キーボードを {f} から {back} へ戻せない ({e})"
                            );
                            return Ok(exit::FAILURE);
                        }
                    }
                }
                f => {
                    let _ = writeln!(
                        out,
                        "ユーザーが来た。キーボードは {} にあった (戻さない)",
                        f.as_deref().unwrap_or("-")
                    );
                    return Ok(exit::OK);
                }
            }
        }
        if r.now()?.secs >= deadline {
            let _ = writeln!(
                out,
                "{minutes} 分のうちに、ユーザーがこの会話の tab に来なかった (戻していない)"
            );
            return Ok(exit::OK);
        }
        r.sleep(POLL);
    }
}

#[cfg(test)]
mod tests;
