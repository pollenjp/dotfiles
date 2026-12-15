//! `pjp hub hello` (spec §7.3 の会話の始め・§8.1。T3 Code の形は `2026-11-22-t3-code-hub-design.md` の §4.3)。ハブの会話の
//! 始めに、次を 1 行ずつ出す。
//!
//! - ハブ: cwd がハブ (remote が無く `pjp.devtracker.repo` を持つ repo) の worktree か
//! - 雛形: ハブの main の checkout と、この worktree の決まりのファイルが今の雛形どおりか
//!
//! 続きは会話の形 ([`Form`]) で変わる。herdr-app と hc の中 (env に `HC_TERMINAL_ID` がある。T3 Code の env も無いときも
//! この形) では:
//!
//! - この端末: hc の端末か・OSC 7501 で状態を報告しているか (spec §13 の #1) と、付いている label (`pjp.*`)
//! - panel: mod `pjp-hub-panel` のあるハブ ([`pjp_core::herdr::panel_blocker`]) で、まとめを開いているか (label `pjp.panel`)。
//!   開いていなければ、開くコマンド (`pjp hub panel open`) を出す
//! - 見回り役: `pjp-hubd` (label `pjp.role=hubd`) が動いているか。private な足し分 (claude-skills の `pjp-skills`。
//!   [`pjp_core::extras`]) があるときだけ見る。見回り役を立てるのは足し分の側 (公開の道具は立てない)
//! - hc の machine: 子を立てるマシンにつながるか。手元の WSL の machine (`--via` のコマンドが wsl.exe。名前は見ない) には印を
//!   添え、Windows のハブに WSL の machine が無ければ足し方を出す
//! - hc の core: Windows のハブだけ。core (`herdr-core serve`) の今のフォルダが worktree の中 (`~/.herdr/worktrees/`・`~/.t3/worktrees/`・
//!   `~/orca/workspaces/` の下か、git の linked worktree) なら !! ([`core_lines`])
//!
//! Orca の中 (`HC_TERMINAL_ID` が無く `ORCA_WORKTREE_ID` がある。T3 Code の env より先に見る) では、Orca の CLI (PATH の `orca`。
//! Orca が端末の PATH の頭に置く) に聞いて ([`orca_lines`]):
//!
//! - Orca の worktree: この会話の worktree (`orca worktree current --json`) の名前・branch・親 worktree と、この端末の handle
//!   (`ORCA_TERMINAL_HANDLE`。子に報告を送らせる宛先)
//! - Orca: Orca の runtime が動いているか (`orca status --json`)
//! - Orca の repo の登録: Orca のハブ (cwd がそのハブの中ならその main の checkout、ほかは `~/o`) を Orca に登録しているか
//!   (`orca repo list --json`)
//! - 見回り役: 立てない (Orca の会話には Notion のコメントを届けない)
//! - hc の行 (この端末・panel・hc の machine) は出さない (Orca のハブの子は Orca の子 worktree で立てる)
//!
//! T3 Code の中 (`HC_TERMINAL_ID` が無く `T3CODE_THREAD_ID` がある。T3 Code のハブ `~/t3-hub`) では:
//!
//! - T3 のスレッド: スレッドの id (「この端末」と label の行の代わり)
//! - T3 のリンク: 子のスレッドを立てる先 (T3 につないだ別のマシン。spec §4.5) を、T3 の CLI (env `T3CODE_CLI_PATH`) の
//!   `environment list --json` で 1 つ 1 行に出す。届くか・期限が近くないか (T3 の画面と同じく 5 日)・access が full-access か
//! - T3 の設定: T3 だけの設定のファイル (`~/.claude/t3/` の `settings.json`・`CLAUDE.t3.md`。dotfiles の Windows の runner の
//!   手順 claude-t3 が置く) があるか・T3 の Launch arguments がその 2 つを渡しているか (T3 Code を dotfiles で入れた PC では
//!   手順 t3-code-settings が書き、入れていない PC ではユーザーが T3 の画面で書く)
//! - 見回り役: 立てない (T3 のスレッドには Notion のコメントを届けない)
//! - hc の machine: herdr-app の形と同じ (T3 のハブも、長い子の見張りと、Windows に無い `pjp ticket` の command を手元の
//!   WSL で流すのに hc を使う)
//!
//! ハブの種類 (`pjp.hub.skill`。[`Flavor`]) と会話の形が合わない (herdr-app と hc のハブを Orca や T3 Code で開いた・Orca のハブを
//! herdr-app で開いた) ときは、ハブの行を !! にして、その形の会話を立てるハブを示す (T3 Code の会話には、T3 Code のハブを
//! プロジェクトに足す手と、無いときの作り方も添える)。
//!
//! 足し分の案内 (Notion のコメント・`pjp ticket`・チケットの ID の名前) は、足し分があるときだけ出す。
//!
//! 行の頭は ok (問題ない)・NG (直すもの)・!! (気にかけるもの)・-- (ここでは見ない)。NG が 1 つでもあれば終了コード 1。

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use pjp_core::process::{Cmd, Output};
use pjp_core::time::{self, Timestamp};
use pjp_core::{Result, herdr, paths};
use serde_json::{Value, json};

use crate::flavor::Flavor;
use crate::git::Git;
use crate::init::{self, ROW_KEY, SKILL_KEY};
use crate::pathx;
use crate::templates::{self, Context};

/// hc に聞くのを待つ長さ (machine につながらないと待たされる)。
const HC_TIMEOUT: Duration = Duration::from_secs(15);
/// 見回り役 (private な足し分の道具) の名前と label。
pub const HUBD_NAME: &str = "pjp-hubd";
pub const HUBD_LABEL: &str = "pjp.role=hubd";
/// T3 の CLI のパスの env (T3 が会話に渡す。Windows は `~/.t3/bin/t3.cmd`)。
const T3_CLI_ENV: &str = "T3CODE_CLI_PATH";
/// T3 の CLI に聞くのを待つ長さ。
const T3_TIMEOUT: Duration = Duration::from_secs(15);
/// リンクの期限までの日数 (日に切り上げる) がこれ以下なら知らせる。T3 v0.1.11 の画面が「Expires in N days. Link it again to
/// renew.」を出す日数と同じ。
const LINK_WARN_DAYS: i64 = 5;
/// 子のスレッドを立てるリンクの access。T3 はリンク先での操作に、リンクの access を上限としてかける (`full-access` だけが
/// `source-control:write` を持つ)。子のスレッドの手順 (spec §4.5) は full-access のリンクで確かめた。
const LINK_ACCESS: &str = "full-access";
/// リンクをつなぎ直す所。
const RELINK: &str = "T3 の Settings → Connections の Linked environments で、full-access の新しい pairing code でつなぎ直す。pairing code は会話に貼らない";
/// T3 だけの設定のファイル (Launch arguments の flag, `~/.claude/t3/` の中の名前)。dotfiles の Windows の runner の手順
/// claude-t3 が置き、T3 の Launch arguments で渡す。Launch arguments は、T3 Code を dotfiles で入れた PC では手順
/// t3-code-settings が書き、入れていない PC ではユーザーが T3 の Settings → Providers → Claude → Launch arguments に書く
/// (T3 Code の spec §4.1)。
const T3_FILES: [(&str, &str); 2] = [
    ("--settings", "settings.json"),
    ("--append-system-prompt-file", "CLAUDE.t3.md"),
];
/// T3 の Launch arguments で、次が `--` で始まっても値に取る flag (T3 v0.1.11 の `claudeLaunchArgParseOptions.valueFlags`)。
const LAUNCH_VALUE_FLAGS: [&str; 1] = ["append-system-prompt"];
/// Orca の CLI に聞くのを待つ長さ (Orca の runtime が答えないと待たされる)。
const ORCA_TIMEOUT: Duration = Duration::from_secs(15);
/// Orca の端末の、その端末の handle の env (Orca の mail の宛先。無い端末もある)。
const ORCA_HANDLE_ENV: &str = "ORCA_TERMINAL_HANDLE";

/// 会話の形 (T3 Code の spec §4.3)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// herdr-app と hc の端末の中 (`HC_TERMINAL_ID` がある)。どの env も無いときもこの形にし、「この端末」を NG にする。
    Hc,
    /// Orca の端末の中 (`HC_TERMINAL_ID` が無く `ORCA_WORKTREE_ID` がある)。
    Orca {
        /// その端末の workspace の id (`ORCA_WORKTREE_ID`。`<repoId>::<path>` などの形で、ここでは中を読まない)。
        worktree: String,
    },
    /// T3 Code の中 (`HC_TERMINAL_ID` も `ORCA_WORKTREE_ID` も無く `T3CODE_THREAD_ID` がある)。
    T3 {
        /// スレッドの id (`T3CODE_THREAD_ID`)。
        thread: String,
    },
}

impl Form {
    /// env から決める。hc の端末の env が一番先 (hc の端末の中の会話)、次が Orca、次が T3 Code。
    pub fn detect(r: &dyn Runner) -> Form {
        if r.env("HC_TERMINAL_ID").is_some() {
            return Form::Hc;
        }
        if let Some(worktree) = r.env("ORCA_WORKTREE_ID") {
            return Form::Orca { worktree };
        }
        match r.env("T3CODE_THREAD_ID") {
            Some(thread) => Form::T3 { thread },
            None => Form::Hc,
        }
    }

    /// この形の会話を受けるハブの種類。
    pub fn flavor(&self) -> Flavor {
        match self {
            Form::Hc => Flavor::Hc,
            Form::Orca { .. } => Flavor::Orca,
            Form::T3 { .. } => Flavor::T3,
        }
    }

    /// 人に見せる呼び名。
    fn label(&self) -> &'static str {
        match self {
            Form::Hc => "herdr-app と hc",
            Form::Orca { .. } => "Orca",
            Form::T3 { .. } => "T3 Code",
        }
    }

    /// この形の会話が読むハブの skill (会話を受けるハブの種類の skill)。
    fn skill(&self) -> &'static str {
        self.flavor().skill()
    }
}

/// 行の印。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Ok,
    Ng,
    Warn,
    Skip,
}

/// 点検の 1 行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub mark: Mark,
    pub label: String,
    pub detail: String,
}

impl Line {
    pub fn new(mark: Mark, label: impl Into<String>, detail: impl Into<String>) -> Line {
        Line {
            mark,
            label: label.into(),
            detail: detail.into(),
        }
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mark = match self.mark {
            Mark::Ok => "ok",
            Mark::Ng => "NG",
            Mark::Warn => "!!",
            Mark::Skip => "--",
        };
        write!(f, "{mark}  {}: {}", self.label, self.detail)
    }
}

/// hc とのやりとり (テストは偽物に差し替える)。
pub trait Runner {
    fn which(&self, name: &str) -> Option<PathBuf>;
    fn run(&self, cmd: &Cmd) -> Result<Output>;
    fn env(&self, key: &str) -> Option<String>;
    /// このマシンが Windows か (Windows のハブだけが、手元の WSL を hc の machine に足す)。
    fn windows(&self) -> bool;
    /// private な足し分 (claude-skills の `pjp-skills`) があるか。あれば見回り役を見て、足し分の案内も出す。
    fn extras(&self) -> bool;
    /// herdr-app の home ([`pjp_core::herdr::app_home`]。panel の mod があるかを見る)。偽の Runner は決めた場所を返す。
    fn herdr_app_home(&self) -> Option<PathBuf> {
        pjp_core::herdr::app_home().ok()
    }
}

/// 本物の Runner。
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn which(&self, name: &str) -> Option<PathBuf> {
        pjp_core::process::find_in_path(name)
    }

    fn run(&self, cmd: &Cmd) -> Result<Output> {
        cmd.output()
    }

    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.is_empty())
    }

    fn windows(&self) -> bool {
        cfg!(windows)
    }

    fn extras(&self) -> bool {
        pjp_core::extras::shim().is_some()
    }
}

/// cwd のハブ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hub {
    /// ハブの main の checkout (共通の `.git` の親)。
    pub root: PathBuf,
    /// 今の work tree の頭。
    pub top: PathBuf,
    /// linked worktree か (main の checkout でない)。
    pub worktree: bool,
    /// `pjp.hub.skill` の値。旧 herdr のハブ (hub-init.sh が作ったもの) は None。
    pub skill: Option<String>,
}

impl Hub {
    /// ハブの種類 (旧 herdr のハブ・この道具の知らない skill のハブは None)。
    pub fn flavor(&self) -> Option<Flavor> {
        self.skill.as_deref().and_then(Flavor::from_skill)
    }

    /// herdr-app と hc のハブでないとき、hc の行 (panel・見回り役) を見ないわけ。
    fn not_hc(&self) -> Option<&'static str> {
        match self.flavor() {
            Some(Flavor::Hc) => None,
            Some(Flavor::Orca) => Some("Orca のハブなので見ない"),
            Some(Flavor::T3) => Some("T3 Code のハブなので見ない"),
            None => Some("旧 herdr のハブなので見ない"),
        }
    }
}

/// 点検して出す。終了コード (NG があれば 1)。
pub fn run() -> u8 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let git = Git::find();
    let form = Form::detect(&SystemRunner);
    let mut lines = Vec::new();
    let (hub_lines, hub) = hub_lines(git.as_ref(), &cwd, &form);
    lines.extend(hub_lines);
    if let (Some(git), Some(hub)) = (&git, &hub) {
        lines.extend(template_lines(git, hub));
    }
    match &form {
        Form::Hc => {
            lines.extend(hc_lines(&SystemRunner, hub.as_ref()));
            let home = paths::home_dir().unwrap_or_else(|_| PathBuf::from("/"));
            lines.extend(core_lines(&SystemRunner, git.as_ref(), &home));
        }
        Form::Orca { worktree } => {
            let home = paths::home_dir().unwrap_or_else(|_| PathBuf::from("/"));
            lines.extend(orca_lines(&SystemRunner, worktree, &home, hub.as_ref()));
        }
        Form::T3 { thread } => {
            let home = paths::home_dir().unwrap_or_else(|_| PathBuf::from("/"));
            // リンクの期限と比べる今 (env PJP_NOW があればその時刻。試験用)
            let now =
                time::now().unwrap_or_else(|_| Timestamp::from_system_time(SystemTime::now()));
            lines.extend(t3_lines(&SystemRunner, thread, &home, &cwd, now));
        }
    }
    println!("pjp hub hello (ハブの会話の始めの点検)");
    for line in &lines {
        println!("  {line}");
    }
    let ng = lines.iter().filter(|l| l.mark == Mark::Ng).count();
    println!();
    if ng == 0 {
        println!("NG はありません。");
        0
    } else {
        println!("NG が {ng} 件あります。");
        1
    }
}

fn short(p: &Path) -> String {
    paths::contract_home_here(p)
}

/// ハブの中か。ハブなら、その様子も返す。`form` は、会話の形に合うハブの場所 (ハブの外の文) と、main の checkout での会話の
/// worktree の作り方を言うのに使い、ハブの種類 (`pjp.hub.skill`) が形に合わなければ !! にする。
pub fn hub_lines(git: Option<&Git>, cwd: &Path, form: &Form) -> (Vec<Line>, Option<Hub>) {
    const LABEL: &str = "ハブ";
    let Some(git) = git else {
        return (vec![Line::new(Mark::Ng, "git", "PATH にありません")], None);
    };
    let want = form.flavor().tilde_dir();
    let outside = |why: String| (vec![Line::new(Mark::Ng, LABEL, why)], None);
    let Some(top) = git.toplevel(cwd) else {
        return outside(format!(
            "ハブの外 ({} は git の work tree でない)。ハブの会話は {want} の worktree で立てる",
            short(cwd)
        ));
    };
    if !git.remotes(cwd).is_empty() {
        return outside(format!(
            "ハブの外 ({} は remote を持つ repo。ハブの会話は {want} の worktree で立てる)",
            short(&top)
        ));
    }
    let Some(row) = git.config(cwd, ROW_KEY) else {
        return outside(format!(
            "ハブの外 ({} に git config {ROW_KEY} が無い。ハブは pjp hub init が作る)",
            short(&top)
        ));
    };
    let common = git.common_dir(cwd);
    let worktree = match (git.git_dir(cwd), &common) {
        (Some(g), Some(c)) => !paths::same_path_here(&g, c),
        _ => false,
    };
    let root = common
        .as_deref()
        .and_then(Path::parent)
        .map_or_else(|| top.clone(), Path::to_path_buf);
    let skill = git.config(cwd, SKILL_KEY);
    let flavor = skill.as_deref().and_then(Flavor::from_skill);
    let branch = git
        .text(cwd, &["branch", "--show-current"])
        .filter(|b| !b.is_empty());
    let r = short(&root);
    let line = match (flavor, skill.as_deref()) {
        (None, None) => {
            // 旧 herdr のハブは pjp hub init も書き換えずに止まる (init.rs)。移すなら設定を付けてから、main の checkout で打つ。
            // 移す先は会話の形のハブの種類 (Orca の会話なら Orca のハブ。init の --flavor の案内と同じ)
            let to = form.flavor();
            let (name, flag) = match to {
                Flavor::Hc => ("hc 版のハブ", String::new()),
                other => (other.label(), format!(" --flavor {}", other.name())),
            };
            let skill = to.skill();
            Line::new(
                Mark::Warn,
                LABEL,
                format!(
                    "{r} は旧 herdr のハブ (hub-init.sh が作ったもの。git config {SKILL_KEY} が無い)。旧 herdr はやめた。{name}にするなら git -C {r} config {SKILL_KEY} {skill} を付けて pjp hub init{flag} --dir {r} を打つ"
                ),
            )
        }
        (None, Some(other)) => Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "{r} は {other} のハブ (git config {SKILL_KEY} = {other})。pjp hub hello はこのハブの雛形と手順を知らない"
            ),
        ),
        (Some(f), _) if f != form.flavor() => {
            let to = form.flavor();
            Line::new(
                Mark::Warn,
                LABEL,
                format!(
                    "{} は {} ({r}。{}) の中。{} の会話は {} {} の worktree で立てる (skill {}){}",
                    short(&top),
                    f.label(),
                    f.skill(),
                    form.label(),
                    to.label(),
                    to.tilde_dir(),
                    form.skill(),
                    move_hint(form)
                ),
            )
        }
        (Some(_), _) if worktree => Line::new(
            Mark::Ok,
            LABEL,
            format!(
                "{} (ハブ {r} の worktree・branch {}・Repositories の行 {row})",
                short(&top),
                branch.as_deref().unwrap_or("(detached)")
            ),
        ),
        (Some(_), _) => {
            let start = match form {
                Form::Hc => "会話は herdr-app の New worktree で切った worktree で始める",
                Form::Orca { .. } => "会話は Orca でこのハブの worktree を作って始める",
                Form::T3 { .. } => "会話は T3 Code で worktree のスレッドを作って始める",
            };
            Line::new(
                Mark::Warn,
                LABEL,
                format!(
                    "{} (ハブの main の checkout。{start}。main の checkout ではほかの会話と重なる。足し分があれば、チケットの Branch も入らない)",
                    short(&top)
                ),
            )
        }
    };
    let hub = Hub {
        root,
        top,
        worktree,
        skill,
    };
    (vec![line], Some(hub))
}

/// 会話の形 `form` のハブへ移る手 (ハブの種類が会話の形に合わないときに、ハブの行に添える)。T3 Code の会話だけ: T3 Code のハブを
/// T3 の画面でプロジェクトに足す (runner も T3 の設定も足さない) 手と、ハブが無いときの作り方 (Windows は runner の手順 t3-hub)。
fn move_hint(form: &Form) -> String {
    match form {
        Form::T3 { .. } => {
            let to = form.flavor();
            // dotfiles-ref.LINT.IfChange(t3-step)
            format!(
                "。T3 Code の画面で {} をプロジェクトに足し、そこで worktree のスレッドを作る。{} が無ければ、Windows は dotfiles apply --steps t3-hub、ほかの OS は pjp hub init --flavor {} で作る",
                to.tilde_dir(),
                to.tilde_dir(),
                to.name()
            )
            // dotfiles-ref.LINT.ThenChange(win/runner/src/steps/t3_hub.rs:t3-step)
        }
        Form::Hc | Form::Orca { .. } => String::new(),
    }
}

/// ハブの main の checkout とこの worktree が、今の雛形 (ハブの種類のもの) どおりか。
pub fn template_lines(git: &Git, hub: &Hub) -> Vec<Line> {
    const LABEL: &str = "雛形";
    let Some(flavor) = hub.flavor() else {
        let why = match &hub.skill {
            None => "旧 herdr のハブなので見ない".to_owned(),
            Some(other) => format!("{other} のハブなので見ない"),
        };
        return vec![Line::new(Mark::Skip, LABEL, why)];
    };
    let home = paths::home_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let files = match Context::for_hub(
        flavor,
        &hub.root,
        &home,
        cfg!(windows),
        std::env::var_os(pjp_core::extras::SKILLS_ENV).as_deref(),
    ) {
        Ok(ctx) => templates::files(&ctx),
        // 雛形の重ねのファイル (private な足し分) が壊れている
        Err(e) => return vec![Line::new(Mark::Ng, LABEL, e.to_string())],
    };
    let mut lines = Vec::new();
    // 既定の種類 (hc) でなければ check・init に種類を、既定の場所でなければ場所を渡す
    let mut flag = match flavor {
        Flavor::Hc => String::new(),
        other => format!(" --flavor {}", other.name()),
    };
    if templates::hub_text(flavor, &hub.root, &home) != home.join(flavor.dir_name()) {
        flag.push_str(&format!(" --dir {}", short(&hub.root)));
    }
    match init::check_hub(git, &hub.root, &home, flavor, files.clone()) {
        Ok(d) if d.is_empty() => {}
        Ok(d) => lines.push(Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "{} に雛形との差が {} 件 (pjp hub check{flag} で見る。直すのは pjp hub init{flag}。dotfiles の Windows の runner が打つ)",
                short(&hub.root),
                d.len()
            ),
        )),
        Err(e) => lines.push(Line::new(
            Mark::Warn,
            LABEL,
            format!("{} を見られません: {e}", short(&hub.root)),
        )),
    }
    if hub.worktree {
        let old: Vec<&str> = files
            .iter()
            .filter(|t| t.rel != ".gitignore")
            .filter(|t| !std::fs::read(t.path_in(&hub.top)).is_ok_and(|b| t.same_as(&b)))
            .map(|t| t.rel)
            .collect();
        if !old.is_empty() {
            lines.push(Line::new(
                Mark::Warn,
                LABEL,
                format!(
                    "この worktree の {} は今の雛形と違う (前の雛形から切った worktree。hook と skillOverrides は、この会話では切った時の中身で効く)",
                    old.join("・")
                ),
            ));
        }
    }
    if lines.is_empty() {
        let what = if hub.worktree {
            format!("{} もこの worktree も雛形どおり", short(&hub.root))
        } else {
            format!("{} は雛形どおり", short(&hub.root))
        };
        lines.push(Line::new(Mark::Ok, LABEL, what));
    }
    lines
}

/// hc の行: この端末・label・panel・見回り役 (足し分があるときだけ)・hc の machine。
pub fn hc_lines(r: &dyn Runner, hub: Option<&Hub>) -> Vec<Line> {
    let Some(hc) = r.which("hc") else {
        return vec![Line::new(
            Mark::Ng,
            "hc",
            "PATH にありません (dotfiles が入れる)。この端末・見回り役・hc の machine は見ない",
        )];
    };
    let (mut lines, term) = terminal_lines(r, &hc);
    lines.push(panel_line(r, hub, term.as_ref()));
    if r.extras() {
        lines.push(hubd_line(r, &hc, hub));
    }
    lines.extend(machine_lines(r, &hc));
    lines
}

/// hc を打つ Cmd (ホームを今のフォルダにして起こす。[`pjp_core::herdr::command`])。
fn hc_cmd(hc: &Path, args: &[&str]) -> Cmd {
    herdr::command(hc).args(args).timeout(HC_TIMEOUT)
}

fn first_line(s: &str) -> &str {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

/// hc を打って JSON を読む。落ちたら、利用者に見せる 1 行。
fn hc_json(r: &dyn Runner, hc: &Path, args: &[&str]) -> std::result::Result<Value, String> {
    let shown = format!("hc {}", args.join(" "));
    let out = r
        .run(&hc_cmd(hc, args))
        .map_err(|e| format!("{shown} を打てません: {e}"))?;
    if out.timed_out {
        return Err(format!(
            "{shown} が {} 秒で返りません",
            HC_TIMEOUT.as_secs()
        ));
    }
    if !out.success() {
        return Err(format!("{shown} が落ちました: {}", first_line(&out.stderr)));
    }
    serde_json::from_str(&out.stdout).map_err(|_| format!("{shown} の出力を JSON として読めません"))
}

/// この端末 (OSC 7501 の報告) と label。読めた端末 (`hc get` の答え) も返す (panel の行が label を見る)。
fn terminal_lines(r: &dyn Runner, hc: &Path) -> (Vec<Line>, Option<Value>) {
    const LABEL: &str = "この端末";
    let Some(term) = r.env("HC_TERMINAL_ID") else {
        return (
            vec![Line::new(
                Mark::Ng,
                LABEL,
                "hc の端末の外 (HC_TERMINAL_ID が無い)。ハブの会話は herdr-app の端末で立てる",
            )],
            None,
        );
    };
    let v = match hc_json(r, hc, &["get", term.as_str(), "--json"]) {
        Ok(v) => v,
        Err(e) => return (vec![Line::new(Mark::Warn, LABEL, e)], None),
    };
    let state = if v["reported"].as_bool() == Some(true) {
        Line::new(
            Mark::Ok,
            LABEL,
            format!(
                "{term} は状態を報告している ({}: {})",
                v["status"]["app"].as_str().unwrap_or("?"),
                v["status"]["state"].as_str().unwrap_or("?")
            ),
        )
    } else {
        let why = if r.extras() {
            "。見回り役は、状態を報告しない会話に Notion のコメントを届けない (spec §13 の #1)"
        } else {
            ""
        };
        Line::new(
            Mark::Warn,
            LABEL,
            format!("{term} は状態を報告していない (OSC 7501){why}"),
        )
    };
    let mut labels: Vec<String> = v["labels"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| k.starts_with("pjp."))
        .map(|(k, val)| format!("{k}={}", val.as_str().unwrap_or("?")))
        .collect();
    labels.sort();
    let label = if labels.is_empty() {
        let how = if r.extras() {
            "チケットを決めたら pjp mark name 'TKT-n <主題>' で付く"
        } else {
            "pjp mark name '<主題>' で付く"
        };
        Line::new(Mark::Skip, "label", format!("pjp.* はまだ無い ({how})"))
    } else {
        Line::new(Mark::Ok, "label", labels.join("・"))
    };
    (vec![state, label], Some(v))
}

/// panel (herdr-app の mod pjp-hub-panel) のまとめを開いているか。mod のあるハブで開いていなければ、開くコマンドを出す
/// (`pjp hub panel open`。会話は出たコマンドで開く。ユーザーに直してもらうものではないので NG にしない)。見るのは label
/// `pjp.panel` (まとめを開いたときに付く) だけ (ペインが生きているかは `pjp hub panel open` が hc の doc で確かめる)。
fn panel_line(r: &dyn Runner, hub: Option<&Hub>, term: Option<&Value>) -> Line {
    const LABEL: &str = "panel";
    let Some(h) = hub else {
        return Line::new(Mark::Skip, LABEL, "ハブの外なので見ない");
    };
    if let Some(why) = h.not_hc() {
        return Line::new(Mark::Skip, LABEL, why);
    }
    let home = r.herdr_app_home();
    if let Some(why) =
        pjp_core::herdr::panel_blocker(home.as_deref(), &|name| r.which(name).is_some())
    {
        return Line::new(
            Mark::Skip,
            LABEL,
            format!("使わない ({why})。返答の文だけで進める"),
        );
    }
    let Some(term) = term else {
        return Line::new(Mark::Skip, LABEL, "この端末を読めないので見ない");
    };
    match term["labels"]["pjp.panel"].as_str().map(str::trim) {
        Some(path) if !path.is_empty() && Path::new(path).is_file() => Line::new(
            Mark::Ok,
            LABEL,
            format!("まとめを開いている (panel.json {path})"),
        ),
        Some(path) if !path.is_empty() => Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "label pjp.panel の panel.json ({path}) が無い。開き直す (pjp-hc-hub の references/panel.md の「開き直す・置き場所を移す」)"
            ),
        ),
        _ => Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "まとめを開いていない。返答の前に開く: {}",
                pjp_core::herdr::OPEN_COMMAND
            ),
        ),
    }
}

/// `hc ls --json` の答えのうち、このマシンで動いている端末の address。hc ls はつながっている別のマシンの端末
/// (`machine/t7`) も出すので、`/` を含む address は数えない。
fn local_live(v: &Value) -> Vec<String> {
    v["terminals"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["state"].as_str().is_none_or(|s| s == "live"))
        .filter_map(|t| t["address"].as_str().map(str::to_owned))
        .filter(|address| !address.contains('/'))
        .collect()
}

/// 動いている見回り役の端末 (label `pjp.role=hubd`)。見回り役はハブのマシンごとに要る (自分のマシンのハブの worktree の
/// チケットだけを見る。spec §7.10) ので、このマシンの端末だけを数える。
fn hubd_terminals(r: &dyn Runner, hc: &Path) -> std::result::Result<Vec<String>, String> {
    let v = hc_json(r, hc, &["ls", "--json", "--label", HUBD_LABEL])?;
    Ok(local_live(&v))
}

/// 見回り役が動いているか (足し分があるときだけ見る。立てるのは足し分の側)。
fn hubd_line(r: &dyn Runner, hc: &Path, hub: Option<&Hub>) -> Line {
    const LABEL: &str = "見回り役";
    match hubd_terminals(r, hc) {
        Err(e) => return Line::new(Mark::Warn, LABEL, e),
        Ok(t) if !t.is_empty() => {
            return Line::new(
                Mark::Ok,
                LABEL,
                format!("{HUBD_NAME} が動いている ({})", t.join("・")),
            );
        }
        Ok(_) => {}
    }
    let why = match hub {
        None => "ハブの外なので見ない".to_owned(),
        Some(h) => h.not_hc().map_or_else(
            || {
                format!(
                    "{HUBD_NAME} は動いていない (private な足し分が立てる。まだ無ければ、Notion のコメントはこの会話に届かない)"
                )
            },
            str::to_owned,
        ),
    };
    Line::new(Mark::Skip, LABEL, why)
}

/// 手元の WSL を hc の machine に足すコマンド (Windows のハブで打つ。名前は自由)。pjp-hc-child の `pjp child new --on wsl` が
/// WSL の machine の無いときに出すものと同じ形。
const WSL_ADD: &str =
    "hc machine add --via 'wsl.exe -d <ディストリビューション> --cd ~ -e bash -lc' --name <名前>";

/// `pjp child new` の `--on` (と hub.toml の `default_machine`) が machine の名前より先に読む語と、その意味。名前がこれと同じ
/// machine は `--on` で名指しできない (名前が wsl の手元の WSL の machine は、一時の machine でなければ語と同じ machine を指すので
/// 構わない)。
const ON_WORDS: [(&str, &str); 3] = [
    ("local", "このマシン"),
    ("wsl", "手元の WSL"),
    ("auto", "自動で選ぶ"),
];

/// hc の machine (`hc machine ls --json`) につながっているか。手元の WSL の machine には印を添え、Windows のハブに WSL の
/// machine (一時の machine を除く) が無ければ足し方を出す。
fn machine_lines(r: &dyn Runner, hc: &Path) -> Vec<Line> {
    const LABEL: &str = "hc の machine";
    let v = match hc_json(r, hc, &["machine", "ls", "--json"]) {
        Ok(v) => v,
        Err(e) => return vec![Line::new(Mark::Warn, LABEL, e)],
    };
    let machines = v["machines"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut lines = if machines.is_empty() {
        vec![Line::new(
            Mark::Warn,
            LABEL,
            "足していない (子を立てるマシンを hc machine add で足す)",
        )]
    } else {
        machines.iter().map(|m| machine_line(LABEL, m)).collect()
    };
    let has_wsl = machines
        .iter()
        .any(|m| is_wsl(m) && m["temporary"].as_bool() != Some(true));
    if r.windows() && !has_wsl {
        let ticket = if r.extras() {
            "と、WSL で流す pjp ticket の command "
        } else {
            ""
        };
        lines.push(Line::new(
            Mark::Warn,
            format!("{LABEL} (WSL)"),
            format!(
                "手元の WSL の machine が無い (WSL でしか動かない子 (pjp child new --on wsl・--chrome) {ticket}に要る)。\
                 足すなら: {WSL_ADD} (ディストリビューションの名前は wsl.exe -l -v で見る。名前は自由で、pjp child new \
                 --on wsl は名前によらず WSL の machine を選ぶ)"
            ),
        ));
    }
    lines
}

/// hc の machine の 1 行 (`hc の machine <名前>`)。
fn machine_line(label: &str, m: &Value) -> Line {
    let name = m["name"].as_str().unwrap_or("?");
    let state = m["state"].as_str().unwrap_or("?");
    let wsl = is_wsl(m);
    let temporary = m["temporary"].as_bool() == Some(true);
    let mut notes: Vec<&str> = Vec::new();
    if wsl {
        notes.push("手元の WSL");
    }
    if temporary {
        notes.push("一時の machine");
    }
    let label = format!("{label} {name}");
    let mut line = if state == "connected" {
        let tag = if notes.is_empty() {
            String::new()
        } else {
            format!(" ({})", notes.join("・"))
        };
        Line::new(Mark::Ok, label, format!("connected{tag}"))
    } else {
        let why = m["why"]
            .as_str()
            .map(|w| format!("。{w}"))
            .unwrap_or_default();
        let mut paren = notes.join("・");
        if !paren.is_empty() {
            paren.push('。');
        }
        Line::new(
            Mark::Warn,
            label,
            format!("{state}{why} ({paren}このマシンには子を立てられない)"),
        )
    };
    // 名前が wsl の手元の WSL の machine は語と同じ machine を指すので構わない (一時の machine は --on wsl が選ばないので除く)
    if let Some((word, means)) = ON_WORDS.iter().find(|(w, _)| *w == name)
        && !(name == "wsl" && wsl && !temporary)
    {
        line.mark = Mark::Warn;
        line.detail.push_str(&format!(
            "。名前が pjp child new の --on の語 ({word} は{means}) と同じなので、--on {word} ではこの machine を名指しできない \
             (名指しするなら hc machine rename {word} <新しい名前> で替える。替えると、この machine の端末の住所も替わる)"
        ));
    }
    line
}

/// core の今のフォルダの行の名前。
const CORE_LABEL: &str = "hc の core";
/// core の今のフォルダを出させるコマンド (`cmd /u` は内部コマンドの出力を UTF-16LE で書く。日本語のユーザー名でも化けない)。
const CORE_CWD_ARGV: [&str; 5] = ["cmd.exe", "/d", "/u", "/c", "cd"];
/// core の今のフォルダがここの下なら worktree の中とみる (ホームからの相対。herdr-app・T3 Code・Orca が worktree を切る所)。
const WORKTREE_ROOTS: [&str; 3] = [".herdr/worktrees", ".t3/worktrees", "orca/workspaces"];
/// core の一族がフォルダを握るわけと手を書いた所 (行に添える)。
const CORE_CWD_README: &str = "win/README.md の「hc の core の今のフォルダ」";

/// hc の core (`herdr-core serve`) の今のフォルダの行 (Windows のハブだけ。ほかのマシン・hc が無いときは何も出さない。hc が無いことは
/// hc の行が NG で出す)。`home` は worktree の置き場 ([`WORKTREE_ROOTS`]) を引く所、`git` は linked worktree かを見るのに使う。
///
/// core は自動で起きるとき、起こした hc の今のフォルダを受け継ぐ (upstream の herdr-core の Windows の `spawn_detached` は
/// `CreateProcessW` に `lpCurrentDirectory` を渡さない。`hc update` も、打った hc が新しい core を起こす)。core と、core が起こす hold・
/// machine のつなぎがそのフォルダを握るので、そこが worktree なら worktree を消しても空のフォルダが残る。今のフォルダは、`hc connect` で
/// cwd を渡さずに API の `machine.exec` を頼んで読む (machine.exec は cwd を省くと core の今のフォルダで動く。PEB を読む FFI を足さない)。
/// hold の今のフォルダは見えないので、行の文で hold が残ることを添える。
pub fn core_lines(r: &dyn Runner, git: Option<&Git>, home: &Path) -> Vec<Line> {
    if !r.windows() {
        return Vec::new();
    }
    let Some(hc) = r.which("hc") else {
        return Vec::new();
    };
    let cwd = match core_cwd(r, &hc) {
        Ok(cwd) => cwd,
        Err(e) => {
            return vec![Line::new(
                Mark::Warn,
                CORE_LABEL,
                format!("今のフォルダを読めません: {e}"),
            )];
        }
    };
    let windows = r.windows();
    let shown = short(Path::new(&cwd));
    let under_roots = WORKTREE_ROOTS.iter().any(|rel| {
        let root = rel.split('/').fold(home.to_path_buf(), |p, c| p.join(c));
        within(&cwd, &root.to_string_lossy(), windows)
    });
    let why = if under_roots {
        Some("worktree の置き場の下")
    } else if git.is_some_and(|g| linked_worktree(g, Path::new(&cwd))) {
        Some("git の linked worktree")
    } else {
        None
    };
    let line = match why {
        None => Line::new(
            Mark::Ok,
            CORE_LABEL,
            format!("今のフォルダは {shown} (worktree の外)"),
        ),
        Some(why) => Line::new(
            Mark::Warn,
            CORE_LABEL,
            format!(
                "今のフォルダが worktree の中 ({shown}。{why})。core を自動で起こした hc か、herdr-core の update (dotfiles apply の手順 herdr-app) を\
                 そこで打ったため。core と、core が起こした hold・machine のつなぎがこのフォルダを握るので、この worktree を消すと空のフォルダが残る \
                 (小窓 pjp-worktree-remove が控え、握り手がいなくなった後に消す)。hc server restart では core とつなぎは移るが hold が残るので、\
                 フォルダは消えない ({CORE_CWD_README})"
            ),
        ),
    };
    vec![line]
}

/// `hc connect` で cwd を渡さずに machine.exec ([`CORE_CWD_ARGV`]) を頼み、core の今のフォルダを読む。読めなければ見せる 1 行。
fn core_cwd(r: &dyn Runner, hc: &Path) -> std::result::Result<String, String> {
    let request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "machine.exec",
        "params": {"argv": CORE_CWD_ARGV, "timeout": 10},
    });
    let cmd = herdr::command(hc)
        .arg("connect")
        .stdin_bytes(format!("{request}\n"))
        .timeout(HC_TIMEOUT);
    let out = r
        .run(&cmd)
        .map_err(|e| format!("hc connect を打てません: {e}"))?;
    if out.timed_out {
        return Err(format!(
            "hc connect が {} 秒で返りません",
            HC_TIMEOUT.as_secs()
        ));
    }
    if !out.success() {
        return Err(format!(
            "hc connect が落ちました: {}",
            first_line(&out.stderr)
        ));
    }
    let reply = out
        .stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .find(|v| v["id"] == json!(1))
        .ok_or("hc connect (machine.exec) の返りを読めません")?;
    if let Some(e) = reply.get("error") {
        return Err(format!(
            "machine.exec が断った: {}",
            e["message"].as_str().unwrap_or("?")
        ));
    }
    let result = &reply["result"];
    let text = |k: &str| {
        pjp_core::text::base64_decode(result[k].as_str().unwrap_or_default())
            .map(|b| decode_cmd_output(&b))
            .unwrap_or_default()
    };
    if result["timed_out"].as_bool() == Some(true) || result["code"].as_i64() != Some(0) {
        let why = first_line(&text("stderr")).to_owned();
        return Err(format!(
            "{} が落ちました (終了コード {}){}",
            CORE_CWD_ARGV.join(" "),
            result["code"]
                .as_i64()
                .map_or("?".to_owned(), |c| c.to_string()),
            if why.is_empty() {
                String::new()
            } else {
                format!(": {why}")
            }
        ));
    }
    let cwd = first_line(&text("stdout")).to_owned();
    if cwd.is_empty() {
        return Err(format!("{} が何も書かない", CORE_CWD_ARGV.join(" ")));
    }
    Ok(cwd)
}

/// `cmd /u` の出力を読む: UTF-16LE (ASCII の字の 2 バイト目が 0) なら UTF-16LE、ほかは UTF-8 として読む (壊れたバイトは置き換える)。
fn decode_cmd_output(bytes: &[u8]) -> String {
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !pairs.is_empty() && rest.is_empty() && pairs[0][1] == 0 {
        let units: Vec<u16> = pairs.iter().map(|&c| u16::from_le_bytes(c)).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// `path` が `dir` か、その下か (`/` と `\`、`windows` なら大文字小文字を見ない)。
fn within(path: &str, dir: &str, windows: bool) -> bool {
    let p = paths::normalize_for_compare(path, windows);
    let d = paths::normalize_for_compare(dir, windows);
    !d.is_empty() && (p == d || p.starts_with(&format!("{}/", d.trim_end_matches('/'))))
}

/// `dir` が git の linked worktree の中か (git-dir と共通の git-dir が違う)。git の外・読めなければ false。
fn linked_worktree(git: &Git, dir: &Path) -> bool {
    match (git.git_dir(dir), git.common_dir(dir)) {
        (Some(g), Some(c)) => !paths::same_path_here(&g, &c),
        _ => false,
    }
}

/// hc machine ls の 1 台が手元の WSL か: `--via` の machine で、そのコマンドの最初の語 (引用符で囲んでいれば囲みの中) のパスの
/// 名前が wsl.exe か wsl。名前は見ない。pjp-hc-child の `hc::is_wsl_machine` (`pjp child new --on wsl` が WSL の machine を
/// 選ぶ見分け) の写しで、テストが突き合わせる (pjp hub の exe を pjp-hc-child に結ばない。hook の guard と同じ exe なので、
/// pjp-hc-child を直すたびに作り直さない)。
fn is_wsl(m: &Value) -> bool {
    if m["via"].as_bool() != Some(true) {
        return false;
    }
    let t = m["target"].as_str().unwrap_or_default().trim_start();
    let first = match t.chars().next() {
        Some(q @ ('"' | '\'')) => t[1..].split(q).next().unwrap_or_default(),
        _ => t.split_whitespace().next().unwrap_or_default(),
    };
    let base = first.rsplit(['/', '\\']).next().unwrap_or(first);
    base.eq_ignore_ascii_case("wsl.exe") || base.eq_ignore_ascii_case("wsl")
}

/// Orca の行: Orca の worktree・Orca・Orca の repo の登録・見回り役。`worktree` は env の `ORCA_WORKTREE_ID` (CLI が答えないときに
/// 出す)、`home` は Orca のハブの既定の場所 (`~/o`) を引く所、`hub` は cwd のハブ (Orca のハブなら、その main の checkout の登録を見る)。
/// hc の行は出さない (Orca のハブの子は Orca の子 worktree で立て、hc を使わない)。
///
/// Orca の CLI は PATH の `orca` (Orca が端末の PATH の頭に置く。Windows は `orca.exe`)。`--json` の答えは `{ok, result}` の
/// 包みで、断ったときも stdout に `{ok: false, error: {code, message}}` を出して終了コード 1 になる。Orca が動いていないと
/// `status` は `app.running: false` を答え、ほかは `runtime_unavailable` で断る。
pub fn orca_lines(r: &dyn Runner, worktree: &str, home: &Path, hub: Option<&Hub>) -> Vec<Line> {
    let hubd = Line::new(
        Mark::Skip,
        "見回り役",
        "Orca の会話には立てない (Notion のコメントは Orca の会話に届かない。チケットに書いた指示は、ユーザーに会話の中で伝えてもらう)",
    );
    let Some(orca) = r.which("orca") else {
        return vec![
            Line::new(
                Mark::Ng,
                "orca",
                format!(
                    "PATH にありません (Orca の端末なら、Orca が PATH の頭に Orca の CLI を置く)。Orca の worktree ({worktree})・Orca・Orca の repo の登録は見ない。子の worktree を立てられない"
                ),
            ),
            hubd,
        ];
    };
    vec![
        orca_worktree_line(r, &orca, worktree),
        orca_status_line(r, &orca),
        orca_repo_line(r, &orca, home, hub),
        hubd,
    ]
}

/// Orca の CLI を `args` で打ち、`--json` の答えの `result` を読む。断った・落ちたら、利用者に見せる 1 行。
fn orca_json(r: &dyn Runner, orca: &Path, args: &[&str]) -> std::result::Result<Value, String> {
    let shown = format!("orca {}", args.join(" "));
    let out = r
        .run(&Cmd::new(orca).args(args).timeout(ORCA_TIMEOUT))
        .map_err(|e| format!("{shown} を打てません: {e}"))?;
    if out.timed_out {
        return Err(format!(
            "{shown} が {} 秒で返りません",
            ORCA_TIMEOUT.as_secs()
        ));
    }
    match json_in(&out.stdout) {
        Some(v) if v["ok"] == json!(true) && out.success() => Ok(v["result"].clone()),
        Some(v) if v["ok"] == json!(false) => Err(format!(
            "{shown} が断った ({}: {})",
            v["error"]["code"].as_str().unwrap_or("?"),
            first_line(v["error"]["message"].as_str().unwrap_or_default())
        )),
        _ if !out.success() => Err(format!("{shown} が落ちました: {}", first_line(&out.stderr))),
        _ => Err(format!("{shown} の出力を JSON として読めません")),
    }
}

/// Orca が登録したパス `registered` が `dir` と同じ場所か: 字で同じ (`windows` なら大文字小文字と `/`・`\` を見ない) か、どちらも
/// symlink・junction を解いて同じ (Orca は link のままの字で登録しうる。cwd がハブの中なら `dir` は git が解いた字)。
fn same_dir(registered: &str, dir: &Path, windows: bool) -> bool {
    let norm = |s: &str| {
        paths::normalize_for_compare(s, windows)
            .trim_end_matches('/')
            .to_owned()
    };
    if norm(registered) == norm(&dir.to_string_lossy()) {
        return true;
    }
    matches!(
        (paths::real_path(Path::new(registered)), paths::real_path(dir)),
        (Ok(a), Ok(b)) if norm(&a.to_string_lossy()) == norm(&b.to_string_lossy())
    )
}

/// stdout の JSON (頭と末尾にほかの行があっても、最初の `{` から最後の `}` までを読む)。
fn json_in(stdout: &str) -> Option<Value> {
    let text = stdout.trim();
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        return Some(v);
    }
    let (start, end) = (text.find('{')?, text.rfind('}')?);
    serde_json::from_str(text.get(start..=end)?).ok()
}

/// この会話の worktree (`orca worktree current`) の名前・branch・親 worktree と、この端末の handle (子に報告を送らせる宛先)。
fn orca_worktree_line(r: &dyn Runner, orca: &Path, worktree: &str) -> Line {
    const LABEL: &str = "Orca の worktree";
    let handle = r
        .env(ORCA_HANDLE_ENV)
        .map(|h| format!("この端末 {h}"))
        .unwrap_or_else(|| {
            format!("{ORCA_HANDLE_ENV} が無い (この端末の handle は orca terminal list で引く)")
        });
    let w = match orca_json(r, orca, &["worktree", "current", "--json"]) {
        Ok(v) => v["worktree"].clone(),
        Err(e) => return Line::new(Mark::Warn, LABEL, format!("{worktree} ({e}・{handle})")),
    };
    let text = |k: &str| w[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let name = text("displayName").unwrap_or("?");
    let branch = text("branch").map_or("(detached)", |b| b.trim_start_matches("refs/heads/"));
    let parent =
        text("parentWorktreeId").map_or_else(|| "親なし".to_owned(), |p| format!("親 {p}"));
    Line::new(
        Mark::Ok,
        LABEL,
        format!("{name} (branch {branch}・{parent}・{handle})"),
    )
}

/// Orca の runtime が動いているか (`orca status`。Orca が動いていなくても答える)。
fn orca_status_line(r: &dyn Runner, orca: &Path) -> Line {
    const LABEL: &str = "Orca";
    let v = match orca_json(r, orca, &["status", "--json"]) {
        Ok(v) => v,
        Err(e) => return Line::new(Mark::Warn, LABEL, e),
    };
    let running = v["app"]["running"].as_bool() == Some(true);
    let reachable = v["runtime"]["reachable"].as_bool() == Some(true);
    let state = v["runtime"]["state"].as_str().unwrap_or("?");
    if running && reachable && state == "ready" {
        let version = v["runtime"]["appVersion"]
            .as_str()
            .map(|a| format!("・版 {a}"))
            .unwrap_or_default();
        Line::new(
            Mark::Ok,
            LABEL,
            format!("動いている (runtime ready{version})"),
        )
    } else {
        Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "runtime を使えない (app.running {running}・runtime {state}・reachable {reachable})。Orca の画面を見る。子の worktree は、orca status --json が ready になってから立てる"
            ),
        )
    }
}

/// Orca のハブ (cwd が Orca のハブの中ならその main の checkout、ほかは `home` の下の `o`) を Orca に登録しているか
/// (`orca repo list` の、このマシンの repo の path)。登録するのは、Windows は dotfiles の runner の手順 orca-hub (`orca repo add`)、
/// ほかの OS はユーザー (Orca の画面の Add Project か `orca repo add`)。
fn orca_repo_line(r: &dyn Runner, orca: &Path, home: &Path, hub: Option<&Hub>) -> Line {
    const LABEL: &str = "Orca の repo の登録";
    let dir = match hub {
        Some(h) if h.flavor() == Some(Flavor::Orca) => h.root.clone(),
        _ => home.join(Flavor::Orca.dir_name()),
    };
    let shown = short(&dir);
    if !dir.is_dir() {
        return Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "{shown} が無い (Windows は dotfiles の runner の手順 orca-hub が作って Orca に登録する: dotfiles apply --steps orca-hub。ほかの OS は pjp hub init --flavor orca)"
            ),
        );
    }
    let v = match orca_json(r, orca, &["repo", "list", "--json"]) {
        Ok(v) => v,
        Err(e) => return Line::new(Mark::Warn, LABEL, e),
    };
    let windows = r.windows();
    let found = v["repos"].as_array().into_iter().flatten().find(|repo| {
        // SSH 先の repo (connectionId がある) は別のマシンのパスなので数えない
        repo["connectionId"].as_str().is_none_or(str::is_empty)
            && repo["path"]
                .as_str()
                .is_some_and(|p| same_dir(p, &dir, windows))
    });
    match found {
        Some(repo) => Line::new(
            Mark::Ok,
            LABEL,
            format!(
                "{shown} を登録している ({})",
                repo["displayName"].as_str().unwrap_or("?")
            ),
        ),
        None => Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "{shown} を Orca に登録していない (Orca のハブの会話は、Orca がこの repo に切った worktree で立てる。Windows は dotfiles apply --steps orca-hub が登録する。ほかの OS は、ユーザーに Orca の画面の Add Project で {} を開くか、Orca の端末で orca repo add --path '{}' --json を打ってもらう)",
                dir.display(),
                dir.display()
            ),
        ),
    }
}

/// T3 の行: T3 のスレッド・T3 のリンク・T3 の設定 (2 行)・見回り役・hc の machine (T3 Code の spec §4.3)。`home` はホーム
/// (T3 だけの設定のファイルと T3 の設定を読む)、`cwd` は Launch arguments の相対パスを解く所 (T3 はスレッドの cwd から読み、
/// hello はその会話の cwd で打たれる)、`now` はリンクの期限と比べる今。
pub fn t3_lines(
    r: &dyn Runner,
    thread: &str,
    home: &Path,
    cwd: &Path,
    now: Timestamp,
) -> Vec<Line> {
    let mut lines = vec![Line::new(Mark::Ok, "T3 のスレッド", thread)];
    lines.extend(link_lines(r, now));
    lines.extend(t3_settings_lines(r, home, cwd));
    lines.push(Line::new(
        Mark::Skip,
        "見回り役",
        "T3 Code の会話には立てない (T3 のスレッドには Notion のコメントを届けない)",
    ));
    match r.which("hc") {
        Some(hc) => lines.extend(machine_lines(r, &hc)),
        None => lines.push(Line::new(
            Mark::Ng,
            "hc",
            "PATH にありません (dotfiles が入れる)。長い子の見張り (hc exec --on <machine> -- t3 thread show) と、Windows に無い pjp ticket の command (手元の WSL で流す) に使う。hc の machine は見ない",
        )),
    }
    lines
}

/// T3 のリンク (子のスレッドを立てる先。T3 につないだ別のマシン) を、T3 の CLI の `environment list --json` で 1 つ 1 行に出す。
/// 答えのつなぐ先 (urls) は出さない。CLI が無い・落ちたときは 1 行。
fn link_lines(r: &dyn Runner, now: Timestamp) -> Vec<Line> {
    const LABEL: &str = "T3 のリンク";
    const SHOWN: &str = "t3 environment list --json";
    let Some(cli) = r.env(T3_CLI_ENV) else {
        return vec![Line::new(
            Mark::Skip,
            LABEL,
            format!(
                "env に {T3_CLI_ENV} が無いので見ない (子のスレッドを立てる前に t3_environment_links で見る)"
            ),
        )];
    };
    let warn = |why: String| {
        vec![Line::new(
            Mark::Warn,
            LABEL,
            format!("{why} (子のスレッドを立てる前に t3_environment_links で見る)"),
        )]
    };
    let cmd = Cmd::new(&cli)
        .args(["environment", "list", "--json"])
        .timeout(T3_TIMEOUT);
    let out = match r.run(&cmd) {
        Ok(out) => out,
        Err(e) => return warn(format!("{SHOWN} を打てません: {e}")),
    };
    if out.timed_out {
        return warn(format!(
            "{SHOWN} が {} 秒で返りません",
            T3_TIMEOUT.as_secs()
        ));
    }
    if !out.success() {
        return warn(format!("{SHOWN} が落ちました: {}", first_line(&out.stderr)));
    }
    let Ok(Value::Array(links)) = serde_json::from_str::<Value>(&out.stdout) else {
        return warn(format!("{SHOWN} の出力をリンクの並びとして読めません"));
    };
    if links.is_empty() {
        return vec![Line::new(
            Mark::Warn,
            LABEL,
            "リンク先が無い (子のスレッドを立てる先が無い。T3 の Settings → Connections の Linked environments で、子を立てるマシンを full-access でつなぐ)",
        )];
    }
    links.iter().map(|link| link_line(link, now)).collect()
}

/// リンク 1 つの行。T3 の画面 (Settings → Connections の Linked environments) と同じ順に見る: 期限切れ (status か期限) →
/// 届かない → エラーがある → 期限まで [`LINK_WARN_DAYS`] 日以下。続けて access が [`LINK_ACCESS`] かも見る。
fn link_line(link: &Value, now: Timestamp) -> Line {
    let name = ["label", "environmentId"]
        .iter()
        .find_map(|k| link[*k].as_str().map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("?");
    let label = format!("T3 のリンク {name}");
    let status = link["status"].as_str().unwrap_or("?");
    let expires = link["expiresAt"]
        .as_str()
        .and_then(|s| time::parse_time(s).ok());
    let error = link["lastError"]
        .as_str()
        .map(first_line)
        .filter(|e| !e.is_empty());
    if status == "expired" || expires.is_some_and(|e| e <= now) {
        return Line::new(Mark::Warn, label, format!("期限切れ ({RELINK})"));
    }
    if status == "unreachable" {
        let why = error.map(|e| format!("。{e}")).unwrap_or_default();
        return Line::new(
            Mark::Warn,
            label,
            format!(
                "unreachable{why} (相手のマシンで T3 が動いているか・つながるかを見る。届くまで、そこには子のスレッドを立てない)"
            ),
        );
    }
    if let Some(e) = error {
        return Line::new(
            Mark::Warn,
            label,
            format!("{status} だが、エラーが出ている: {e} (続くなら、相手のマシンの T3 を見る)"),
        );
    }
    if status != "reachable" {
        return Line::new(
            Mark::Warn,
            label,
            format!(
                "{status} (reachable でない。子のスレッドを立てる前に t3_environment_links で見る)"
            ),
        );
    }
    let access = link["access"].as_str().unwrap_or("?");
    let left = expires.map(|e| {
        let days = days_until(now, e);
        (days, format!("期限 {} まであと {days} 日", jst_date(e)))
    });
    let mut concerns = Vec::new();
    if let Some((days, text)) = &left
        && *days <= LINK_WARN_DAYS
    {
        concerns.push(text.clone());
    }
    if access != LINK_ACCESS {
        concerns.push(format!("access が {access}"));
    }
    if concerns.is_empty() {
        let left = left
            .map(|(_, text)| format!("・{text}"))
            .unwrap_or_default();
        Line::new(
            Mark::Ok,
            label,
            format!("reachable (access {access}{left})"),
        )
    } else {
        Line::new(
            Mark::Warn,
            label,
            format!(
                "reachable だが、{} (子のスレッドは full-access のリンクに立てる。{RELINK})",
                concerns.join("・")
            ),
        )
    }
}

/// `now` から `until` (`now` より後) までの日数を、T3 の画面と同じくミリ秒から日に切り上げる。
fn days_until(now: Timestamp, until: Timestamp) -> i64 {
    const DAY_MS: i64 = 86_400_000;
    let ms = (until.secs - now.secs) * 1000
        + (i64::from(until.nanos) - i64::from(now.nanos)) / 1_000_000;
    (ms + DAY_MS - 1).div_euclid(DAY_MS)
}

/// 日本時間の日付 (`2026-12-22`)。
fn jst_date(t: Timestamp) -> String {
    let d = t.to_jst();
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

/// T3 だけの設定のファイルを置くディレクトリ (`~/.claude/t3`。T3 の `CLAUDE_CONFIG_DIR` によらず `~/.claude` の下)。
fn t3_files_dir(home: &Path) -> PathBuf {
    home.join(".claude").join("t3")
}

/// T3 の設定のファイル (`$T3CODE_HOME` か `~/.t3` の下の `userdata/settings.json`。T3 と同じく、`T3CODE_HOME` の頭の `~` は
/// ホームに展開する)。
fn t3_app_settings(r: &dyn Runner, home: &Path) -> PathBuf {
    let base = match r.env("T3CODE_HOME").as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() => paths::expand_tilde_here(OsStr::new(raw), home),
        _ => home.join(".t3"),
    };
    base.join("userdata").join("settings.json")
}

/// T3 の設定の 2 行: T3 だけの設定のファイルがあるか・T3 の Launch arguments がそれを渡しているか。
fn t3_settings_lines(r: &dyn Runner, home: &Path, cwd: &Path) -> Vec<Line> {
    const LABEL: &str = "T3 の設定";
    let dir = t3_files_dir(home);
    let missing: Vec<&str> = T3_FILES
        .iter()
        .map(|(_, name)| *name)
        .filter(|name| !dir.join(name).is_file())
        .collect();
    let files = if missing.is_empty() {
        Line::new(
            Mark::Ok,
            LABEL,
            format!(
                "{} に {} がある",
                short(&dir),
                T3_FILES.map(|(_, name)| name).join("・")
            ),
        )
    } else {
        Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "{} に {} が無い (dotfiles の Windows の runner が置く: dotfiles apply --steps claude-t3)",
                short(&dir),
                missing.join("・")
            ),
        )
    };
    vec![files, launch_args_line(r, home, cwd, &dir)]
}

/// T3 の Launch arguments (`providerInstances.claudeAgent.config.launchArgs`) が、T3 だけの設定のファイルを 2 つとも渡して
/// いるか。T3 の設定のファイルから読むのはこの値だけで、ほかの値 (env の秘密を含みうる) は出さない。
///
/// 書くのは、T3 Code を dotfiles で入れた PC (switch `windowsT3Code`) なら `dotfiles apply` の手順 `t3-code-settings`
/// (手順 claude-t3 が 2 つのファイルを置いた後。そろっていなければ書かない)、入れていない PC ならユーザー (T3 の画面)。
/// `!!` の直し方には両方を書く (T3 Code の spec §4.1・D9)。apply が書いたら T3 Code を開き直し、画面で書いたら会話を開き直す。
/// 開き直して効くのは `--settings` (claude の起動の flag) だけ。`--append-system-prompt-file` は T3 がターンごとに読み直すが、
/// Claude Code が会話の system prompt を最初の要求で記録して compaction まで同じものを送る (`systemPromptSnapshot`) ので、
/// 今ある会話には開き直しても入らず、新しい会話から入る。
fn launch_args_line(r: &dyn Runner, home: &Path, cwd: &Path, dir: &Path) -> Line {
    const LABEL: &str = "T3 の設定";
    let file = t3_app_settings(r, home);
    let skip = |why: &str| {
        Line::new(
            Mark::Skip,
            LABEL,
            format!(
                "{} {why}ので、T3 の Launch arguments は見ない",
                short(&file)
            ),
        )
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        return skip("を読めない");
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return skip("を JSON として読めない");
    };
    let Some(config) = v
        .pointer("/providerInstances/claudeAgent/config")
        .and_then(Value::as_object)
    else {
        return skip("に providerInstances.claudeAgent.config が無い");
    };
    // T3 で一度も書いていなければ launchArgs が無い (空と同じ)
    let args = match config.get("launchArgs") {
        None | Some(Value::Null) => "",
        Some(Value::String(s)) => s.as_str(),
        Some(_) => return skip("の launchArgs が文字列でない"),
    };
    let flags = launch_arg_flags(args);
    let missing: Vec<String> = T3_FILES
        .iter()
        .filter(|&&(flag, name)| {
            !flags
                .get(flag.trim_start_matches('-'))
                .and_then(Option::as_deref)
                .is_some_and(|value| names_file(value, &dir.join(name), home, cwd))
        })
        .map(|&(flag, name)| format!("{flag} {}", arg_text(&dir.join(name))))
        .collect();
    if missing.is_empty() {
        Line::new(
            Mark::Ok,
            LABEL,
            "T3 の Launch arguments が 2 つのファイルを渡している (settings.json を変えたら、会話を開き直すと効く。CLAUDE.t3.md を変えたら、新しい会話から効き、今ある会話には次の compaction まで入らない)",
        )
    } else {
        Line::new(
            Mark::Warn,
            LABEL,
            format!(
                "T3 の Launch arguments に {} が無い (T3 Code を dotfiles で入れた PC は、dotfiles apply --steps claude-t3,t3-code-settings で書き、T3 Code を開き直す。入れていない PC は、ファイルを置いてから T3 の Settings → Providers → Claude → Launch arguments に書き、会話を開き直す。CLAUDE.t3.md は新しい会話から効き、今ある会話には次の compaction まで入らない)",
                missing.join(" ")
            ),
        )
    }
}

/// Launch arguments に書く形のパス (空白を含めば `"` で囲む)。
fn arg_text(p: &Path) -> String {
    let s = p.display().to_string();
    if s.chars().any(char::is_whitespace) {
        format!("\"{s}\"")
    } else {
        s
    }
}

/// Launch arguments のファイルの値 `value` が `want` を指すか。T3 と同じく頭の `~` (`~`・`~/`。Windows は `~\` も) をホームに
/// 展開し、相対ならスレッドの cwd から字面で解く。比べ方はこのマシンの決まり (Windows は大文字小文字と `/`・`\` を見ない)。
fn names_file(value: &str, want: &Path, home: &Path, cwd: &Path) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return false;
    }
    let expanded = paths::expand_tilde_here(OsStr::new(value), home);
    paths::same_path_here(
        &pathx::absolute_lexical(&expanded, cwd),
        &pathx::absolute_lexical(want, cwd),
    )
}

/// T3 の Launch arguments を flag ごとに分ける (T3 v0.1.11 の `parseCliArgs`)。key は頭の `--` を除いた名前。`--x v` と
/// `--x=v` を読み、値の無い flag (次が `--` で始まる・最後) は None。同じ flag は後の値が勝ち、`--` から後ろは見ない。
fn launch_arg_flags(args: &str) -> HashMap<String, Option<String>> {
    let tokens = launch_arg_tokens(args);
    let mut flags = HashMap::new();
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        if token == "--" {
            break;
        }
        if let Some(rest) = token.strip_prefix("--") {
            if let Some((key, value)) = rest.split_once('=') {
                flags.insert(key.to_owned(), Some(value.to_owned()));
            } else {
                match tokens.get(i + 1) {
                    Some(next) if LAUNCH_VALUE_FLAGS.contains(&rest) || !next.starts_with("--") => {
                        flags.insert(rest.to_owned(), Some(next.clone()));
                        i += 1;
                    }
                    _ => {
                        flags.insert(rest.to_owned(), None);
                    }
                }
            }
        }
        i += 1;
    }
    flags
}

/// T3 の Launch arguments の区切り (T3 v0.1.11 の `tokenizeCliArgs`)。空白で区切り、`'…'`・`"…"` で囲めば空白も入る。`"…"` の
/// 中の `\` は `"`・`\`・`$`・`` ` `` の前でだけ次の字を写す。囲みの外の `\` は空白と引用符の前でだけ次の字を写し、ほかの `\` は
/// そのまま残す (Windows のパスは囲まずに書ける)。
fn launch_arg_tokens(input: &str) -> Vec<String> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut quoted = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if let Some(n) =
                next.filter(|n| c == '\\' && q == '"' && matches!(*n, '"' | '\\' | '$' | '`'))
            {
                current.push(n);
                i += 1;
            } else {
                current.push(c);
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
            quoted = true;
        } else if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{0b}' | '\u{0c}') {
            if !current.is_empty() || quoted {
                tokens.push(std::mem::take(&mut current));
                quoted = false;
            }
        } else if let Some(n) =
            next.filter(|n| c == '\\' && (n.is_whitespace() || *n == '\'' || *n == '"'))
        {
            current.push(n);
            i += 1;
        } else {
            current.push(c);
        }
        i += 1;
    }
    if !current.is_empty() || quoted {
        tokens.push(current);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 偽の hc (と T3 の CLI)。打った program と引数の列を覚え、決めた答えを返す。
    #[derive(Default)]
    struct Fake {
        hc: bool,
        /// Windows のハブか (既定は Linux)。
        windows: bool,
        /// private な足し分 (pjp-skills) があるか (既定は無い)。
        extras: bool,
        env: HashMap<String, String>,
        /// 引数 (空白でつないだもの) の頭 → 答え。
        answers: Vec<(String, Output)>,
        seen: RefCell<Vec<String>>,
        /// 打った program (打った順)。
        programs: RefCell<Vec<String>>,
        /// 打ったコマンドの今のフォルダ (打った順。None は道具の今のフォルダを受け継ぐ)。
        cwds: RefCell<Vec<Option<PathBuf>>>,
        /// stdin に流した中身 (stdin を渡したコマンドだけ。打った順)。
        inputs: RefCell<Vec<String>>,
        /// hc のほかに PATH にある道具 (herdr-app・pwsh)。
        tools: Vec<&'static str>,
        /// herdr-app の home (既定は分からない)。
        app_home: Option<PathBuf>,
    }

    fn ok(stdout: &str) -> Output {
        Output {
            code: Some(0),
            stdout: stdout.to_owned(),
            stderr: String::new(),
            timed_out: false,
        }
    }

    fn failed(stderr: &str) -> Output {
        Output {
            code: Some(1),
            stdout: String::new(),
            stderr: stderr.to_owned(),
            timed_out: false,
        }
    }

    impl Fake {
        fn with(mut self, prefix: &str, out: Output) -> Fake {
            self.answers.push((prefix.to_owned(), out));
            self
        }

        fn ran(&self, prefix: &str) -> bool {
            self.seen.borrow().iter().any(|s| s.starts_with(prefix))
        }
    }

    impl Runner for Fake {
        fn which(&self, name: &str) -> Option<PathBuf> {
            ((name == "hc" && self.hc) || self.tools.contains(&name)).then(|| PathBuf::from(name))
        }

        fn run(&self, cmd: &Cmd) -> Result<Output> {
            let args: Vec<String> = cmd
                .get_args()
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let line = args.join(" ");
            self.seen.borrow_mut().push(line.clone());
            self.programs
                .borrow_mut()
                .push(cmd.program().to_string_lossy().into_owned());
            self.cwds
                .borrow_mut()
                .push(cmd.get_cwd().map(Path::to_path_buf));
            if let Some(input) = cmd.get_stdin() {
                self.inputs
                    .borrow_mut()
                    .push(String::from_utf8_lossy(input).into_owned());
            }
            Ok(self
                .answers
                .iter()
                .find(|(p, _)| line.starts_with(p.as_str()))
                .map_or_else(|| failed("no answer"), |(_, o)| o.clone()))
        }

        fn env(&self, key: &str) -> Option<String> {
            self.env.get(key).cloned()
        }

        fn windows(&self) -> bool {
            self.windows
        }

        fn extras(&self) -> bool {
            self.extras
        }

        fn herdr_app_home(&self) -> Option<PathBuf> {
            self.app_home.clone()
        }
    }

    /// 偽のハブ (hc なら herdr-app と hc のハブ、ほかは旧 herdr のハブ)。
    fn hub(hc: bool) -> Hub {
        hub_of(hc.then_some("pjp-hc-hub"))
    }

    /// `pjp.hub.skill` が `skill` の偽のハブ。
    fn hub_of(skill: Option<&str>) -> Hub {
        Hub {
            root: PathBuf::from("hub-root"),
            top: PathBuf::from("hub-root"),
            worktree: true,
            skill: skill.map(str::to_owned),
        }
    }

    /// hc の端末の中で、状態を報告している会話 (machine の答えはまだ無い)。
    fn in_terminal() -> Fake {
        Fake {
            hc: true,
            env: HashMap::from([("HC_TERMINAL_ID".to_owned(), "t9".to_owned())]),
            ..Fake::default()
        }
        .with(
            "get t9",
            ok(r#"{"reported":true,"status":{"app":"claude-code","state":"working"},"labels":{"herdr.space":"sp1","pjp.role":"hub","pjp.ticket":"ABC-1"}}"#),
        )
    }

    fn base() -> Fake {
        in_terminal().with(
            "machine ls",
            ok(r#"{"machines":[{"name":"wsl1","state":"connected"}]}"#),
        )
    }

    fn by_label<'a>(lines: &'a [Line], label: &str) -> &'a Line {
        lines
            .iter()
            .find(|l| l.label == label)
            .unwrap_or_else(|| panic!("{label} が無い: {lines:?}"))
    }

    /// base64 (標準の字と = の埋め。試験の答えを作るだけ)。
    fn b64(bytes: &[u8]) -> String {
        const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
            for i in 0..4 {
                out.push(if i <= chunk.len() {
                    char::from(ABC[((n >> (18 - 6 * i)) & 63) as usize])
                } else {
                    '='
                });
            }
        }
        out
    }

    /// `hc connect` に頼んだ machine.exec の返り。stdout は `cmd /u` の出力 (UTF-16LE) を base64 にしたもの
    fn exec_reply(stdout: &[u8], code: i32) -> Output {
        ok(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {"stdout": b64(stdout), "stderr": b64(b"access denied\r\n"), "code": code, "timed_out": false}
        })
        .to_string())
    }

    /// core の今のフォルダが `path` だと答える (`cmd /d /u /c cd` の出力)
    fn core_cwd(path: &str) -> Output {
        let utf16: Vec<u8> = format!("{path}\r\n")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        exec_reply(&utf16, 0)
    }

    fn windows_hub() -> Fake {
        Fake {
            windows: true,
            ..in_terminal()
        }
    }

    const WIN_HOME: &str = r"C:\Users\u";

    #[test]
    fn core_line_is_only_for_windows_hubs() {
        let f = in_terminal().with("connect", core_cwd("/home/u/.herdr/worktrees/h/x"));
        assert!(core_lines(&f, None, Path::new("/home/u")).is_empty());
        assert!(!f.ran("connect"), "Linux のハブでは core に聞かない");
        // hc が無ければ (hc の行が NG を出す) 何も出さない
        let f = Fake {
            hc: false,
            ..windows_hub()
        };
        assert!(core_lines(&f, None, Path::new(WIN_HOME)).is_empty());
    }

    #[test]
    fn core_in_a_worktree_is_a_warning_with_the_way_out() {
        for cwd in [
            r"C:\Users\u\.herdr\worktrees\h\hc-deep-cedar-2abc",
            r"c:\users\U\.T3\worktrees\dotfiles\x\sub",
            r"C:\Users\u\orca\workspaces\o\calm-lake",
        ] {
            let f = windows_hub().with("connect", core_cwd(cwd));
            let lines = core_lines(&f, None, Path::new(WIN_HOME));
            assert_eq!(lines.len(), 1, "{lines:?}");
            let line = &lines[0];
            assert_eq!(line.label, "hc の core");
            assert_eq!(line.mark, Mark::Warn, "{line}");
            for want in [
                cwd,
                "worktree の中",
                "hold",
                "空のフォルダが残る",
                "pjp-worktree-remove",
                "hc server restart",
                "win/README.md の「hc の core の今のフォルダ」",
            ] {
                assert!(line.detail.contains(want), "{want}\n{line}");
            }
        }
    }

    /// core に頼むのは cwd を渡さない machine.exec (API の machine.exec は cwd を省くと core の今のフォルダで動く)
    #[test]
    fn core_cwd_is_asked_without_a_cwd() {
        let f = windows_hub().with("connect", core_cwd(WIN_HOME));
        let _ = core_lines(&f, None, Path::new(WIN_HOME));
        let inputs = f.inputs.borrow();
        assert_eq!(inputs.len(), 1, "{inputs:?}");
        let v: Value = serde_json::from_str(inputs[0].trim()).unwrap();
        assert_eq!(v["method"], "machine.exec");
        assert_eq!(
            v["params"]["argv"],
            serde_json::json!(["cmd.exe", "/d", "/u", "/c", "cd"])
        );
        assert!(v["params"].get("cwd").is_none(), "{v}");
        assert!(v["params"].get("on").is_none(), "{v}");
    }

    #[test]
    fn core_outside_worktrees_is_ok() {
        for cwd in [
            WIN_HOME,
            r"C:\Users\u\h",
            r"C:\Users\u\.herdr\worktrees-old\x",
            r"C:\Users\u\.herdr",
        ] {
            let f = windows_hub().with("connect", core_cwd(cwd));
            let lines = core_lines(&f, None, Path::new(WIN_HOME));
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert_eq!(lines[0].mark, Mark::Ok, "{}", lines[0]);
            assert!(lines[0].detail.contains("worktree の外"), "{}", lines[0]);
        }
        // cmd が /u を効かせずに UTF-8 で書いても読む
        let f = windows_hub().with("connect", exec_reply(b"C:\\Users\\u\r\n", 0));
        assert_eq!(core_lines(&f, None, Path::new(WIN_HOME))[0].mark, Mark::Ok);
    }

    #[test]
    fn core_cwd_failures_are_warnings() {
        let cases = [
            failed("hc: the core is not running"),
            ok(r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"refused"}}"#),
            exec_reply(b"", 1),
            ok("not json"),
        ];
        for out in cases {
            let f = windows_hub().with("connect", out);
            let lines = core_lines(&f, None, Path::new(WIN_HOME));
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert_eq!(lines[0].mark, Mark::Warn, "{}", lines[0]);
            assert!(
                lines[0].detail.contains("今のフォルダを読めません"),
                "{}",
                lines[0]
            );
        }
    }

    /// worktree の置き場の外でも、git の linked worktree なら知らせる (本物の git で作った worktree で見る)
    #[test]
    fn core_in_a_linked_worktree_is_a_warning() {
        let Some(git) = Git::find() else {
            panic!("git が PATH に無い");
        };
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let n = RUNS.fetch_add(1, Ordering::SeqCst);
        let base =
            std::env::temp_dir().join(format!("pjp-hc-hub-core-wt-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let repo = base.join("repo");
        let wt = base.join("wt");
        let run = |dir: &Path, args: &[&str]| {
            let out = git.output(dir, args).unwrap();
            assert!(out.success(), "git {args:?}: {}", out.stderr);
        };
        std::fs::create_dir_all(&repo).unwrap();
        run(&repo, &["init", "-q"]);
        run(
            &repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ],
        );
        run(
            &repo,
            &["worktree", "add", "-q", "--detach", &wt.to_string_lossy()],
        );
        let wt_text = wt.to_string_lossy().into_owned();
        let f = windows_hub().with("connect", core_cwd(&wt_text));
        let lines = core_lines(&f, Some(&git), Path::new(WIN_HOME));
        assert_eq!(lines[0].mark, Mark::Warn, "{}", lines[0]);
        assert!(lines[0].detail.contains("linked worktree"), "{}", lines[0]);
        // main の checkout は worktree でない
        let f = windows_hub().with("connect", core_cwd(&repo.to_string_lossy()));
        assert_eq!(
            core_lines(&f, Some(&git), Path::new(WIN_HOME))[0].mark,
            Mark::Ok
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// hc は、どの行もホームを今のフォルダにして打つ (自動で起きる core に、ハブの worktree を受け継がせない)
    #[test]
    fn hc_commands_start_in_home() {
        let f = Fake {
            windows: true,
            extras: true,
            ..base()
        }
        .with("ls ", ok(r#"{"terminals":[]}"#))
        .with("connect", core_cwd(WIN_HOME));
        let _ = hc_lines(&f, Some(&hub(true)));
        let _ = core_lines(&f, None, Path::new(WIN_HOME));
        let home = paths::home_dir().ok().filter(|h| h.is_dir());
        let cwds = f.cwds.borrow();
        assert!(cwds.len() >= 4, "{cwds:?}");
        assert!(
            cwds.iter().all(|c| c.as_deref() == home.as_deref()),
            "{cwds:?}"
        );
    }

    #[test]
    fn without_hc_is_one_ng_line() {
        let lines = hc_lines(&Fake::default(), Some(&hub(true)));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].mark, Mark::Ng);
        assert_eq!(lines[0].label, "hc");
    }

    #[test]
    fn terminal_reports_state_and_labels() {
        let f = Fake {
            extras: true,
            ..base()
        }
        .with(
            "ls ",
            ok(r#"{"terminals":[{"address":"t5","state":"live"}]}"#),
        );
        let lines = hc_lines(&f, Some(&hub(true)));
        let term = by_label(&lines, "この端末");
        assert_eq!(term.mark, Mark::Ok);
        assert!(term.detail.contains("claude-code: working"), "{term}");
        let label = by_label(&lines, "label");
        assert_eq!(label.detail, "pjp.role=hub・pjp.ticket=ABC-1");
        let hubd = by_label(&lines, "見回り役");
        assert_eq!(hubd.mark, Mark::Ok);
        assert!(hubd.detail.contains("t5"), "{hubd}");
        assert!(!f.ran("run "), "動いているのに立てた");
        assert_eq!(by_label(&lines, "hc の machine wsl1").mark, Mark::Ok);
    }

    /// mod pjp-hub-panel のある herdr-app の home を一時ディレクトリに作る (Drop で消す)。
    struct AppHome(PathBuf);

    impl AppHome {
        fn new(name: &str, with_mod: bool) -> AppHome {
            static N: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "pjp-hc-hub-hello-{}-{}-{name}",
                std::process::id(),
                N.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            if with_mod {
                let main = pjp_core::herdr::panel_mod_main(&dir);
                std::fs::create_dir_all(main.parent().unwrap()).unwrap();
                std::fs::write(&main, "// pjp-hub-panel\n").unwrap();
            } else {
                std::fs::create_dir_all(&dir).unwrap();
            }
            AppHome(dir)
        }
    }

    impl Drop for AppHome {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// panel を使えるハブ (mod・herdr-app・pwsh がある) の、この端末 (label を `labels` にしたもの)。
    fn panel_hub(home: &AppHome, labels: &str) -> Fake {
        Fake {
            hc: true,
            env: HashMap::from([("HC_TERMINAL_ID".to_owned(), "t9".to_owned())]),
            tools: vec!["herdr-app", "pwsh"],
            app_home: Some(home.0.clone()),
            ..Fake::default()
        }
        .with(
            "get t9",
            ok(&format!(
                r#"{{"reported":true,"status":{{"app":"claude-code","state":"working"}},"labels":{labels}}}"#
            )),
        )
        .with("machine ls", ok(r#"{"machines":[]}"#))
    }

    #[test]
    fn panel_not_open_shows_the_open_command() {
        let home = AppHome::new("panel-not-open", true);
        let lines = hc_lines(&panel_hub(&home, r#"{"pjp.role":"hub"}"#), Some(&hub(true)));
        let panel = by_label(&lines, "panel");
        assert_eq!(panel.mark, Mark::Warn, "{panel}");
        assert_eq!(
            panel.detail,
            format!(
                "まとめを開いていない。返答の前に開く: {}",
                pjp_core::herdr::OPEN_COMMAND
            )
        );
        // NG にはしない (会話が出たコマンドで開く)
        assert!(lines.iter().all(|l| l.mark != Mark::Ng), "{lines:?}");
    }

    #[test]
    fn panel_open_is_ok_and_a_missing_file_is_flagged() {
        let home = AppHome::new("panel-open", true);
        let file = home.0.join("panel.json");
        std::fs::write(&file, "{}").unwrap();
        let labels = json_labels(&file);
        let lines = hc_lines(&panel_hub(&home, &labels), Some(&hub(true)));
        let panel = by_label(&lines, "panel");
        assert_eq!(panel.mark, Mark::Ok, "{panel}");
        assert!(panel.detail.contains("まとめを開いている"), "{panel}");

        std::fs::remove_file(&file).unwrap();
        let lines = hc_lines(&panel_hub(&home, &labels), Some(&hub(true)));
        let panel = by_label(&lines, "panel");
        assert_eq!(panel.mark, Mark::Warn, "{panel}");
        assert!(panel.detail.contains("が無い。開き直す"), "{panel}");
    }

    /// label pjp.panel に `file` を付けた label の JSON。
    fn json_labels(file: &Path) -> String {
        serde_json::json!({"pjp.role": "hub", "pjp.panel": file.to_string_lossy()}).to_string()
    }

    #[test]
    fn panel_is_skipped_where_it_is_not_used() {
        // mod の無いハブ (Linux のハブなど)
        let bare = AppHome::new("panel-no-mod", false);
        let lines = hc_lines(&panel_hub(&bare, "{}"), Some(&hub(true)));
        let panel = by_label(&lines, "panel");
        assert_eq!(panel.mark, Mark::Skip, "{panel}");
        assert!(
            panel.detail.contains("mod pjp-hub-panel の無いハブ"),
            "{panel}"
        );
        // pwsh (PowerShell 7) が無い
        let home = AppHome::new("panel-no-pwsh", true);
        let f = Fake {
            tools: vec!["herdr-app"],
            ..panel_hub(&home, "{}")
        };
        let panel = by_label(&hc_lines(&f, Some(&hub(true))), "panel").clone();
        assert_eq!(panel.mark, Mark::Skip, "{panel}");
        assert!(panel.detail.contains("pwsh"), "{panel}");
        // ハブの外・旧 herdr のハブ
        let lines = hc_lines(&panel_hub(&home, "{}"), None);
        assert_eq!(by_label(&lines, "panel").mark, Mark::Skip);
        let lines = hc_lines(&panel_hub(&home, "{}"), Some(&hub(false)));
        assert!(by_label(&lines, "panel").detail.contains("旧 herdr"));
    }

    #[test]
    fn terminal_not_reporting_is_a_warning() {
        let f = Fake {
            hc: true,
            env: HashMap::from([("HC_TERMINAL_ID".to_owned(), "t9".to_owned())]),
            ..Fake::default()
        }
        .with("get t9", ok(r#"{"reported":false,"labels":{}}"#))
        .with("ls ", ok(r#"{"terminals":[]}"#))
        .with("machine ls", ok(r#"{"machines":[]}"#));
        let lines = hc_lines(&f, Some(&hub(true)));
        let term = by_label(&lines, "この端末");
        assert_eq!(term.mark, Mark::Warn);
        assert!(term.detail.contains("OSC 7501"), "{term}");
        // 足し分が無ければ、Notion のコメントとチケットの ID を案内しない
        assert!(!term.detail.contains("Notion"), "{term}");
        let label = by_label(&lines, "label");
        assert_eq!(label.mark, Mark::Skip);
        assert!(label.detail.contains("pjp mark name '<主題>'"), "{label}");
        assert!(!label.detail.contains("TKT-n"), "{label}");
        assert_eq!(by_label(&lines, "hc の machine").mark, Mark::Warn);
        let with_extras = Fake { extras: true, ..f };
        let lines = hc_lines(&with_extras, Some(&hub(true)));
        assert!(by_label(&lines, "この端末").detail.contains("#1"));
        assert!(by_label(&lines, "label").detail.contains("TKT-n"));
    }

    #[test]
    fn outside_an_hc_terminal_is_ng() {
        let f = Fake {
            hc: true,
            extras: true,
            ..Fake::default()
        }
        .with("ls ", ok(r#"{"terminals":[]}"#))
        .with("machine ls", ok(r#"{"machines":[]}"#));
        let lines = hc_lines(&f, None);
        assert_eq!(by_label(&lines, "この端末").mark, Mark::Ng);
        assert_eq!(by_label(&lines, "見回り役").mark, Mark::Skip);
    }

    /// 見回り役の行は private な足し分があるときだけ。公開の道具は見回り役を立てない (動いているかだけを見る)
    #[test]
    fn hubd_line_is_shown_only_with_extras_and_never_starts_it() {
        let f = base().with(
            "ls ",
            ok(r#"{"terminals":[{"address":"t5","state":"live"}]}"#),
        );
        let lines = hc_lines(&f, Some(&hub(true)));
        assert!(lines.iter().all(|l| l.label != "見回り役"), "{lines:?}");
        assert!(
            !f.ran(&format!("ls --json --label {HUBD_LABEL}")),
            "見回り役を探した"
        );
        for (h, want) in [
            (Some(hub(true)), "動いていない"),
            (Some(hub(false)), "旧 herdr"),
            (None, "ハブの外"),
        ] {
            let f = Fake {
                extras: true,
                ..base()
            }
            .with("ls ", ok(r#"{"terminals":[]}"#));
            let lines = hc_lines(&f, h.as_ref());
            let hubd = by_label(&lines, "見回り役");
            assert_eq!(hubd.mark, Mark::Skip, "{hubd}");
            assert!(hubd.detail.contains(want), "{hubd}");
            assert!(!f.ran("run "), "立てた: {want}");
        }
    }

    #[test]
    fn hubd_of_another_machine_does_not_count() {
        // hc ls は別のマシンの端末 (wsl1/t5) も出す。このマシンの見回り役ではない
        let f = Fake {
            extras: true,
            ..base()
        }
        .with(
            "ls ",
            ok(r#"{"terminals":[{"address":"wsl1/t5","state":"live"}]}"#),
        );
        let lines = hc_lines(&f, Some(&hub(true)));
        let hubd = by_label(&lines, "見回り役");
        assert_eq!(hubd.mark, Mark::Skip, "{hubd}");
        assert!(hubd.detail.contains("動いていない"), "{hubd}");
    }

    #[test]
    fn hc_failures_are_warnings() {
        let f = Fake {
            hc: true,
            extras: true,
            env: HashMap::from([("HC_TERMINAL_ID".to_owned(), "t9".to_owned())]),
            ..Fake::default()
        };
        let lines = hc_lines(&f, Some(&hub(true)));
        for label in ["この端末", "見回り役", "hc の machine"] {
            assert_eq!(by_label(&lines, label).mark, Mark::Warn, "{label}");
        }
    }

    #[test]
    fn disconnected_machine_is_a_warning() {
        let f = in_terminal().with("ls ", ok(r#"{"terminals":[]}"#)).with(
            "machine ls",
            ok(r#"{"machines":[{"name":"host-a","state":"needs_login","why":"ssh"}]}"#),
        );
        let lines = hc_lines(&f, Some(&hub(true)));
        let m = by_label(&lines, "hc の machine host-a");
        assert_eq!(m.mark, Mark::Warn);
        assert!(m.detail.contains("needs_login。ssh"), "{m}");
    }

    // ---- 手元の WSL の machine ----

    /// WSL を Ubuntu-24.04 のまま足した machine の target (名前は PC ごとに違う)。
    const WSL_TARGET: &str = "wsl.exe -d Ubuntu-24.04 --cd ~ -e bash -lc";

    /// hc machine ls の 1 台 (target が wsl.exe で始まれば --via の machine)。
    fn machine(name: &str, target: &str) -> Value {
        serde_json::json!({
            "name": name,
            "target": target,
            "via": target.starts_with("wsl.exe"),
            "state": "connected",
        })
    }

    /// Windows か Linux のハブで、hc machine ls が `machines` を答える。
    fn hub_with_machines(windows: bool, machines: &[Value]) -> Vec<Line> {
        let list = serde_json::json!({ "machines": machines }).to_string();
        let f = Fake {
            windows,
            ..in_terminal()
        }
        .with("ls ", ok(r#"{"terminals":[]}"#))
        .with("machine ls", ok(&list));
        hc_lines(&f, Some(&hub(true)))
    }

    fn wsl_line(lines: &[Line]) -> Option<&Line> {
        lines.iter().find(|l| l.label == "hc の machine (WSL)")
    }

    /// WSL の machine の足し方の行が pjp ticket (足し分の道具) に触れるのは、足し分があるときだけ
    #[test]
    fn wsl_line_names_pjp_ticket_only_with_extras() {
        for extras in [false, true] {
            let f = Fake {
                windows: true,
                extras,
                ..in_terminal()
            }
            .with("ls ", ok(r#"{"terminals":[]}"#))
            .with("machine ls", ok(r#"{"machines":[]}"#));
            let lines = hc_lines(&f, Some(&hub(true)));
            let wsl = wsl_line(&lines).expect("WSL の行が無い");
            assert_eq!(wsl.detail.contains("pjp ticket"), extras, "{wsl}");
            assert!(wsl.detail.contains("--chrome) "), "{wsl}");
        }
    }

    #[test]
    fn windows_hub_without_a_wsl_machine_says_how_to_add_one() {
        let lines = hub_with_machines(true, &[machine("host-a", "host-a.local")]);
        assert_eq!(by_label(&lines, "hc の machine host-a").mark, Mark::Ok);
        let wsl = wsl_line(&lines).expect("WSL の行が無い");
        assert_eq!(wsl.mark, Mark::Warn);
        for want in [
            "手元の WSL の machine が無い",
            "hc machine add --via 'wsl.exe -d <ディストリビューション> --cd ~ -e bash -lc' --name <名前>",
            "wsl.exe -l -v",
            "名前は自由",
        ] {
            assert!(wsl.detail.contains(want), "{want}\n{wsl}");
        }
        // machine が 1 台も無いときも出す
        let lines = hub_with_machines(true, &[]);
        assert_eq!(by_label(&lines, "hc の machine").mark, Mark::Warn);
        assert!(wsl_line(&lines).is_some(), "{lines:?}");
        // 一時の machine の WSL は数えない
        let mut temp = machine("try", WSL_TARGET);
        temp["temporary"] = serde_json::json!(true);
        let lines = hub_with_machines(true, &[temp]);
        assert_eq!(
            by_label(&lines, "hc の machine try").detail,
            "connected (手元の WSL・一時の machine)"
        );
        assert!(wsl_line(&lines).is_some(), "{lines:?}");
    }

    #[test]
    fn wsl_machine_is_marked_whatever_its_name() {
        for name in ["ubuntu", "wsl", "wsl1"] {
            let lines = hub_with_machines(
                true,
                &[machine("host-a", "host-a.local"), machine(name, WSL_TARGET)],
            );
            let m = by_label(&lines, &format!("hc の machine {name}"));
            assert_eq!(
                (m.mark, m.detail.as_str()),
                (Mark::Ok, "connected (手元の WSL)"),
                "{name}"
            );
            assert_eq!(by_label(&lines, "hc の machine host-a").detail, "connected");
            assert!(wsl_line(&lines).is_none(), "{name}: {lines:?}");
        }
        // つながっていない WSL の machine
        let mut off = machine("ubuntu", WSL_TARGET);
        off["state"] = serde_json::json!("unreachable");
        off["why"] = serde_json::json!("wsl.exe exited");
        let lines = hub_with_machines(true, &[off]);
        let m = by_label(&lines, "hc の machine ubuntu");
        assert_eq!(m.mark, Mark::Warn);
        assert_eq!(
            m.detail,
            "unreachable。wsl.exe exited (手元の WSL。このマシンには子を立てられない)"
        );
    }

    #[test]
    fn linux_hub_does_not_ask_for_a_wsl_machine() {
        // Linux のハブ (SSH 先・WSL の中) は手元の WSL を足さない
        let lines = hub_with_machines(false, &[machine("host-a", "host-a.local")]);
        assert!(wsl_line(&lines).is_none(), "{lines:?}");
        let lines = hub_with_machines(false, &[]);
        assert!(wsl_line(&lines).is_none(), "{lines:?}");
    }

    #[test]
    fn machine_named_like_an_on_word_cannot_be_named_by_on() {
        // 名前が wsl の SSH 先・名前が local の machine は、pjp child new --on では名指しできない (語が先)
        let lines = hub_with_machines(
            true,
            &[
                machine("wsl", "box.local"),
                machine("local", "pc2.local"),
                machine("ubuntu", WSL_TARGET),
            ],
        );
        for (name, word) in [("wsl", "wsl は手元の WSL"), ("local", "local はこのマシン")]
        {
            let m = by_label(&lines, &format!("hc の machine {name}"));
            assert_eq!(m.mark, Mark::Warn, "{m}");
            for want in [
                "connected。名前が pjp child new の --on の語 (",
                word,
                &format!("--on {name} ではこの machine を名指しできない"),
                &format!("hc machine rename {name} <新しい名前>"),
            ] {
                assert!(m.detail.contains(want), "{want}\n{m}");
            }
        }
        // 名前が wsl の手元の WSL の machine は、語と同じ machine を指すので構わない
        let lines = hub_with_machines(true, &[machine("wsl", WSL_TARGET)]);
        let m = by_label(&lines, "hc の machine wsl");
        assert_eq!(
            (m.mark, m.detail.as_str()),
            (Mark::Ok, "connected (手元の WSL)")
        );
        // ただし一時の machine は --on wsl が選ばないので、名前が wsl なら名指しできないと出す
        let mut temp = machine("wsl", WSL_TARGET);
        temp["temporary"] = serde_json::json!(true);
        let lines = hub_with_machines(true, &[temp]);
        let m = by_label(&lines, "hc の machine wsl");
        assert_eq!(m.mark, Mark::Warn, "{m}");
        assert!(
            m.detail.starts_with(
                "connected (手元の WSL・一時の machine)。名前が pjp child new の --on の語 (wsl は手元の WSL) と同じ"
            ),
            "{m}"
        );
    }

    #[test]
    fn wsl_check_matches_pjp_child() {
        // pjp child new --on wsl (pjp-hc-child の hc::is_wsl_machine) と同じ見分け。片方だけ直すとここで落ちる
        for (target, via) in [
            (WSL_TARGET, true),
            ("WSL.EXE -d wsl1 -e sh -c", true),
            ("wsl -d Ubuntu -e sh -c", true),
            (r"C:\Windows\System32\wsl.exe -d wsl1 -e sh -c", true),
            (r#""C:\Program Files\WSL\wsl.exe" -d wsl1 -e sh -c"#, true),
            ("'/mnt/c/Windows/System32/wsl.exe' -d wsl1", true),
            ("  wsl.exe -d wsl1", true),
            ("wsl.exe -d wsl1", false),
            ("wsl", false),
            ("ssh -p 2222 host-a.local", true),
            ("wsl.example.com", true),
            ("my-wsl.exe-host", true),
            (r#""C:\Program Files\OpenSSH\ssh.exe" box"#, true),
            ("", true),
        ] {
            let m = serde_json::json!({"name": "m", "target": target, "via": via});
            assert_eq!(
                is_wsl(&m),
                pjp_hc_child::hc::is_wsl_machine(&m),
                "{target} (via {via})"
            );
        }
        // target・via の無い答え
        let bare = serde_json::json!({"name": "m"});
        assert_eq!(is_wsl(&bare), pjp_hc_child::hc::is_wsl_machine(&bare));
        // 足し方の文も同じ形
        assert_eq!(WSL_ADD, pjp_hc_child::child::WSL_ADD);
    }

    // ---- T3 Code の形 (T3 Code の spec §4.3) ----

    /// スレッドの id。T3 の MCP で立てたスレッドの id は `mcp:launch:<hex>` の形 (`:` を含む)。
    const THREAD: &str = "mcp:launch:27a4e44d";
    /// T3 の設定の env と、リンクのつなぐ先 (urls) に置く秘密の値。hello の出力に出さないことを見る。
    const SECRET: &str = "s3cr3t-value";
    /// T3 の CLI (env `T3CODE_CLI_PATH`) の偽のパス。
    const CLI: &str = "C:/Users/u/.t3/bin/t3.cmd";

    /// 試験の今 (2026-11-23T00:00:00Z)。
    fn now() -> Timestamp {
        time::parse_time("2026-11-23T00:00:00Z").unwrap()
    }

    /// `t3 environment list --json` の 1 件 (T3 v0.1.11 の形)。
    fn link(label: &str, status: &str, expires: &str, access: &str, error: Option<&str>) -> Value {
        serde_json::json!({
            "environmentId": format!("env-{label}"),
            "label": label,
            "urls": [format!("https://{label}.example:3773/?token={SECRET}")],
            "access": access,
            "linkedAt": "2026-11-22T06:06:54.611Z",
            "expiresAt": expires,
            "lastReachedAt": "2026-11-23T00:27:40.235Z",
            "lastError": error,
            "status": status
        })
    }

    /// 届く host-a (full-access。期限は今から 29 日と 6 時間ほど先)。
    fn host_a() -> Value {
        link(
            "host-a",
            "reachable",
            "2026-12-22T06:06:54.611Z",
            "full-access",
            None,
        )
    }

    fn links(items: &[Value]) -> Output {
        ok(&Value::Array(items.to_vec()).to_string())
    }

    /// T3 Code の会話 (HC_TERMINAL_ID が無く T3CODE_THREAD_ID と T3CODE_CLI_PATH がある)。T3 の CLI は `list` を答える。
    /// hc の machine の答えも置く。
    fn in_t3_with(list: Output) -> Fake {
        Fake {
            hc: true,
            env: HashMap::from([
                ("T3CODE_THREAD_ID".to_owned(), THREAD.to_owned()),
                ("T3CODE_CLI_PATH".to_owned(), CLI.to_owned()),
            ]),
            ..Fake::default()
        }
        .with("environment list --json", list)
        .with(
            "machine ls",
            ok(r#"{"machines":[{"name":"wsl1","state":"connected"}]}"#),
        )
    }

    /// T3 Code の会話で、リンク先は届く host-a だけ。
    fn in_t3() -> Fake {
        in_t3_with(links(&[host_a()]))
    }

    /// テストごとの偽のホーム (T3 だけの設定のファイルと、T3 の設定を置く)。Drop で消す。
    struct TempHome(PathBuf);

    impl TempHome {
        fn new(name: &str) -> TempHome {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir().join(format!(
                "pjp-hc-hub-hello-{}-{n}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempHome(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        /// `rel` (`/` 区切り) に書く (親のディレクトリも作る)。
        fn write(&self, rel: &str, contents: &str) {
            let p = rel.split('/').fold(self.0.clone(), |p, c| p.join(c));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, contents).unwrap();
        }

        /// T3 だけの設定のファイルを 2 つとも置く。
        fn t3_files(&self) {
            self.write(".claude/t3/settings.json", "{}\n");
            self.write(".claude/t3/CLAUDE.t3.md", "# T3\n");
        }

        /// T3 の設定に Launch arguments を書く。秘密の値の入った env も並べる (出さないことを見る)。
        fn launch_args(&self, args: &str) {
            let v = serde_json::json!({
                "providerInstances": {
                    "claudeAgent": {
                        "driver": "claudeAgent",
                        "environment": {"PJP_TEST_TOKEN": SECRET},
                        "config": {"homePath": "~/.claude-t3", "launchArgs": args}
                    }
                }
            });
            self.write(".t3/userdata/settings.json", &v.to_string());
        }
    }

    impl Drop for TempHome {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// T3 の行を、偽のホーム `home` で出す (Launch arguments の相対パスを解く cwd もそこ。今は [`now`])。どの行にも秘密の値を
    /// 出していないことを見る。
    fn t3(f: &Fake, home: &TempHome) -> Vec<Line> {
        let lines = t3_lines(f, THREAD, home.path(), home.path(), now());
        for l in &lines {
            assert!(!l.detail.contains(SECRET), "秘密の値を出した: {l}");
        }
        lines
    }

    /// T3 の設定の 2 行目 (Launch arguments)。
    fn args_line(f: &Fake, home: &TempHome) -> Line {
        let mut settings = t3(f, home).into_iter().filter(|l| l.label == "T3 の設定");
        settings.nth(1).expect("T3 の設定の 2 行目が無い")
    }

    #[test]
    fn form_follows_the_env() {
        let env = |pairs: &[(&str, &str)]| Fake {
            env: pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            ..Fake::default()
        };
        assert_eq!(
            Form::detect(&env(&[("T3CODE_THREAD_ID", "th1")])),
            Form::T3 {
                thread: "th1".to_owned()
            }
        );
        // 両方あれば hc の形 (hc の端末の中の会話)。どちらも無ければ hc の形で、この端末が NG になる
        assert_eq!(
            Form::detect(&env(&[
                ("T3CODE_THREAD_ID", "th1"),
                ("HC_TERMINAL_ID", "t9")
            ])),
            Form::Hc
        );
        assert_eq!(Form::detect(&env(&[("HC_TERMINAL_ID", "t9")])), Form::Hc);
        assert_eq!(Form::detect(&env(&[])), Form::Hc);
        // Orca の端末 (ORCA_WORKTREE_ID) は T3 Code の env より先、hc の端末の env より後
        let orca = Form::Orca {
            worktree: "r1::/w".to_owned(),
        };
        assert_eq!(Form::detect(&env(&[("ORCA_WORKTREE_ID", "r1::/w")])), orca);
        assert_eq!(
            Form::detect(&env(&[
                ("ORCA_WORKTREE_ID", "r1::/w"),
                ("T3CODE_THREAD_ID", "th1")
            ])),
            orca
        );
        assert_eq!(
            Form::detect(&env(&[
                ("ORCA_WORKTREE_ID", "r1::/w"),
                ("HC_TERMINAL_ID", "t9")
            ])),
            Form::Hc
        );
        assert_eq!(orca.flavor(), Flavor::Orca);
        assert_eq!(Form::Hc.flavor(), Flavor::Hc);
        assert_eq!(
            (Form::Hc.skill(), orca.skill()),
            ("pjp-hc-hub", "pjp-orca-hub")
        );
        assert_eq!(
            Form::T3 {
                thread: "th1".to_owned()
            }
            .skill(),
            "pjp-t3-hub"
        );
        assert_eq!(
            Form::T3 {
                thread: "th1".to_owned()
            }
            .flavor(),
            Flavor::T3
        );
    }

    #[test]
    fn t3_thread_replaces_the_terminal_lines() {
        let home = TempHome::new("thread");
        let f = in_t3();
        let lines = t3(&f, &home);
        let thread = by_label(&lines, "T3 のスレッド");
        assert_eq!(thread.mark, Mark::Ok);
        assert_eq!(thread.detail, THREAD);
        assert!(!f.ran("get "), "この端末を見た: {:?}", f.seen.borrow());
        let order: Vec<&str> = lines.iter().map(|l| l.label.as_str()).collect();
        assert_eq!(
            order,
            [
                "T3 のスレッド",
                "T3 のリンク host-a",
                "T3 の設定",
                "T3 の設定",
                "見回り役",
                "hc の machine wsl1"
            ]
        );
        assert_eq!(by_label(&lines, "hc の machine wsl1").mark, Mark::Ok);
    }

    #[test]
    fn hubd_is_not_started_in_t3() {
        let home = TempHome::new("hubd");
        let f = in_t3().with("run ", ok(r#"{"address":"t7"}"#));
        let lines = t3(&f, &home);
        let hubd = by_label(&lines, "見回り役");
        assert_eq!(hubd.mark, Mark::Skip, "{hubd}");
        assert!(hubd.detail.contains("Notion のコメント"), "{hubd}");
        assert!(!f.ran("run "), "立てた");
        assert!(
            !f.ran(&format!("ls --json --label {HUBD_LABEL}")),
            "見回り役を探した"
        );
    }

    #[test]
    fn links_come_from_the_t3_cli() {
        let home = TempHome::new("links");
        let wsl1 = link(
            "wsl1",
            "reachable",
            "2027-01-10T00:00:00Z",
            "full-access",
            None,
        );
        let f = in_t3_with(links(&[host_a(), wsl1]));
        let lines = t3(&f, &home);
        let l = by_label(&lines, "T3 のリンク host-a");
        assert_eq!(l.mark, Mark::Ok, "{l}");
        // 期限は日本時間の日付。残りは日に切り上げる (T3 の画面と同じ)
        assert_eq!(
            l.detail,
            "reachable (access full-access・期限 2026-12-22 まであと 30 日)"
        );
        assert_eq!(by_label(&lines, "T3 のリンク wsl1").mark, Mark::Ok);
        // env T3CODE_CLI_PATH の CLI を、引数 environment list --json で打つ
        assert_eq!(f.programs.borrow().first().map(String::as_str), Some(CLI));
        assert!(f.ran("environment list --json"), "{:?}", f.seen.borrow());
    }

    #[test]
    fn link_problems_are_warnings() {
        let later = "2026-12-22T06:06:54.611Z";
        for (l, want, relink) in [
            (
                link(
                    "host-a",
                    "unreachable",
                    later,
                    "full-access",
                    Some("connect ECONNREFUSED"),
                ),
                "unreachable。connect ECONNREFUSED",
                false,
            ),
            (
                link("host-a", "expired", later, "full-access", None),
                "期限切れ",
                true,
            ),
            // 期限を過ぎていれば、status が reachable でも期限切れ (T3 の画面と同じ)
            (
                link(
                    "host-a",
                    "reachable",
                    "2026-11-22T23:59:59Z",
                    "full-access",
                    None,
                ),
                "期限切れ",
                true,
            ),
            (
                link(
                    "host-a",
                    "reachable",
                    later,
                    "full-access",
                    Some("401 Unauthorized"),
                ),
                "エラーが出ている: 401 Unauthorized",
                false,
            ),
            // 残りが 5 日以下 (T3 の画面が「Expires in N days」を出す日数)
            (
                link(
                    "host-a",
                    "reachable",
                    "2026-11-28T00:00:00Z",
                    "full-access",
                    None,
                ),
                "期限 2026-11-28 まであと 5 日",
                true,
            ),
            // 子のスレッドは full-access のリンクに立てる
            (
                link("host-a", "reachable", later, "approval-required", None),
                "access が approval-required",
                true,
            ),
            (
                link("host-a", "checking", later, "full-access", None),
                "checking",
                false,
            ),
        ] {
            let home = TempHome::new("link-warn");
            let lines = t3(&in_t3_with(links(&[l])), &home);
            let line = by_label(&lines, "T3 のリンク host-a");
            assert_eq!(line.mark, Mark::Warn, "{line}");
            assert!(line.detail.contains(want), "{want}: {line}");
            assert_eq!(
                line.detail.contains("full-access の新しい pairing code"),
                relink,
                "{line}"
            );
        }
        // 5 日を 1 秒でも越えれば、6 日に切り上がって ok
        let home = TempHome::new("link-6days");
        let six = link(
            "host-a",
            "reachable",
            "2026-11-28T00:00:01Z",
            "full-access",
            None,
        );
        let lines = t3(&in_t3_with(links(&[six])), &home);
        let line = by_label(&lines, "T3 のリンク host-a");
        assert_eq!(line.mark, Mark::Ok, "{line}");
        assert!(line.detail.contains("あと 6 日"), "{line}");
    }

    #[test]
    fn links_missing_or_unreadable() {
        let home = TempHome::new("links-none");
        let lines = t3(&in_t3_with(links(&[])), &home);
        let line = by_label(&lines, "T3 のリンク");
        assert_eq!(line.mark, Mark::Warn, "{line}");
        assert!(line.detail.contains("リンク先が無い"), "{line}");
        // CLI が落ちた・読めない・返らない
        let timed_out = Output {
            code: None,
            stdout: String::new(),
            stderr: String::new(),
            timed_out: true,
        };
        for (out, want) in [
            (failed("server not running"), "server not running"),
            (ok(r#"{"environments":[]}"#), "読めません"),
            (ok("not json"), "読めません"),
            (timed_out, "返りません"),
        ] {
            let lines = t3(&in_t3_with(out), &home);
            let line = by_label(&lines, "T3 のリンク");
            assert_eq!(line.mark, Mark::Warn, "{line}");
            assert!(line.detail.contains(want), "{want}: {line}");
            assert!(line.detail.contains("t3_environment_links"), "{line}");
        }
        // env に T3CODE_CLI_PATH が無ければ見ない (CLI を打たない)
        let mut f = in_t3();
        f.env.remove("T3CODE_CLI_PATH");
        let lines = t3(&f, &home);
        let line = by_label(&lines, "T3 のリンク");
        assert_eq!(line.mark, Mark::Skip, "{line}");
        assert!(line.detail.contains("T3CODE_CLI_PATH"), "{line}");
        assert!(!f.ran("environment "), "{:?}", f.seen.borrow());
        assert!(lines.iter().all(|l| l.mark != Mark::Ng), "{lines:?}");
    }

    #[test]
    fn t3_without_hc_is_one_ng_line() {
        let home = TempHome::new("no-hc");
        let mut f = in_t3();
        f.hc = false;
        let lines = t3(&f, &home);
        assert_eq!(by_label(&lines, "T3 のスレッド").mark, Mark::Ok);
        // T3 のリンクは T3 の CLI で見るので、hc が無くても見る
        assert_eq!(by_label(&lines, "T3 のリンク host-a").mark, Mark::Ok);
        assert_eq!(by_label(&lines, "見回り役").mark, Mark::Skip);
        let hc = by_label(&lines, "hc");
        assert_eq!(hc.mark, Mark::Ng);
        assert!(hc.detail.contains("見張り"), "{hc}");
        assert!(hc.detail.contains("pjp ticket"), "{hc}");
        assert_eq!(
            lines.iter().filter(|l| l.mark == Mark::Ng).count(),
            1,
            "{lines:?}"
        );
        assert!(
            lines.iter().all(|l| !l.label.starts_with("hc の machine")),
            "{lines:?}"
        );
    }

    #[test]
    fn t3_hc_failures_are_warnings() {
        let home = TempHome::new("hc-fail");
        let f = Fake {
            hc: true,
            env: HashMap::from([("T3CODE_THREAD_ID".to_owned(), THREAD.to_owned())]),
            ..Fake::default()
        };
        let lines = t3(&f, &home);
        assert_eq!(by_label(&lines, "hc の machine").mark, Mark::Warn);
        assert!(lines.iter().all(|l| l.mark != Mark::Ng), "{lines:?}");
    }

    #[test]
    fn t3_files_missing_is_a_warning() {
        let home = TempHome::new("files");
        home.write(".claude/t3/settings.json", "{}\n");
        let f = in_t3();
        let lines = t3(&f, &home);
        let files = by_label(&lines, "T3 の設定");
        assert_eq!(files.mark, Mark::Warn, "{files}");
        assert!(files.detail.contains("CLAUDE.t3.md が無い"), "{files}");
        assert!(!files.detail.contains("settings.json"), "{files}");
        assert!(
            files.detail.contains("dotfiles apply --steps claude-t3"),
            "{files}"
        );
        home.t3_files();
        let lines = t3(&f, &home);
        assert_eq!(by_label(&lines, "T3 の設定").mark, Mark::Ok);
    }

    #[test]
    fn launch_args_must_name_both_files() {
        let home = TempHome::new("args");
        home.t3_files();
        let f = in_t3();
        let dir = home.path().join(".claude").join("t3");
        let settings = dir.join("settings.json").display().to_string();
        let prompt = dir.join("CLAUDE.t3.md").display().to_string();
        for (args, want) in [
            // ~ はホーム、= の形、引用符、ほかの引数があってもよい
            (
                "--settings ~/.claude/t3/settings.json --append-system-prompt-file ~/.claude/t3/CLAUDE.t3.md".to_owned(),
                Mark::Ok,
            ),
            (
                format!("--model opus --settings={settings} --append-system-prompt-file \"{prompt}\""),
                Mark::Ok,
            ),
            // 相対はスレッドの cwd から
            (
                "--settings .claude/t3/settings.json --append-system-prompt-file ./.claude/t3/x/../CLAUDE.t3.md".to_owned(),
                Mark::Ok,
            ),
            // 書いていない・片方だけ・別のファイル
            (String::new(), Mark::Warn),
            (format!("--settings {settings}"), Mark::Warn),
            (
                format!("--settings {settings} --append-system-prompt-file ~/other.md"),
                Mark::Warn,
            ),
        ] {
            home.launch_args(&args);
            let line = args_line(&f, &home);
            assert_eq!(line.mark, want, "{args}: {line}");
            if want == Mark::Ok {
                // 開き直して効くのは settings.json だけ。CLAUDE.t3.md は新しい会話から
                for part in ["会話を開き直すと効く", "新しい会話から効き", "次の compaction まで入らない"] {
                    assert!(line.detail.contains(part), "{part}: {line}");
                }
            }
            if want == Mark::Warn {
                // T3 Code を dotfiles で入れた PC は apply が書き (手順 t3-code-settings)、T3 Code を開き直す
                for part in [
                    "dotfiles apply --steps claude-t3,t3-code-settings",
                    "T3 Code を開き直す",
                ] {
                    assert!(line.detail.contains(part), "{part}: {line}");
                }
                // 入れていない PC は、今までどおり T3 の画面で書き、会話を開き直す
                for part in [
                    "Settings → Providers → Claude → Launch arguments",
                    "会話を開き直す",
                ] {
                    assert!(line.detail.contains(part), "{part}: {line}");
                }
                // CLAUDE.t3.md は開き直しても今ある会話には入らない (system prompt の記録)
                assert!(line.detail.contains("次の compaction まで入らない"), "{line}");
            }
        }
        // 片方だけなら、無い方だけを書く
        home.launch_args(&format!("--settings {settings}"));
        let line = args_line(&f, &home);
        assert!(
            line.detail.contains("--append-system-prompt-file"),
            "{line}"
        );
        assert!(!line.detail.contains("--settings"), "{line}");
        // config に launchArgs が無い (T3 で一度も書いていない) のも !!
        home.write(
            ".t3/userdata/settings.json",
            r#"{"providerInstances":{"claudeAgent":{"config":{"homePath":"x"}}}}"#,
        );
        assert_eq!(args_line(&f, &home).mark, Mark::Warn);
    }

    #[test]
    fn unreadable_t3_settings_are_skipped() {
        let home = TempHome::new("unreadable");
        home.t3_files();
        let f = in_t3();
        // ファイルが無い
        assert_eq!(args_line(&f, &home).mark, Mark::Skip);
        for text in [
            "not json",
            r#"{"providerInstances":{"codex":{}}}"#,
            r#"{"providerInstances":{"claudeAgent":{"config":{"launchArgs":3}}}}"#,
        ] {
            home.write(".t3/userdata/settings.json", text);
            let line = args_line(&f, &home);
            assert_eq!(line.mark, Mark::Skip, "{text}: {line}");
        }
    }

    #[test]
    fn launch_args_are_split_like_t3() {
        let some = |s: &str| Some(s.to_owned());
        let f = launch_arg_flags(
            r#"--model opus --settings "C:\Users\a b\s.json" --append-system-prompt-file=~/p.md"#,
        );
        assert_eq!(f.get("settings"), Some(&some(r"C:\Users\a b\s.json")));
        assert_eq!(f.get("append-system-prompt-file"), Some(&some("~/p.md")));
        assert_eq!(f.get("model"), Some(&some("opus")));
        // 引用符の外の \ は、空白と引用符の前でだけ次の字を写す (Windows のパスはそのまま)
        let f = launch_arg_flags(r"--settings C:\Users\a\ b\s.json");
        assert_eq!(f.get("settings"), Some(&some(r"C:\Users\a b\s.json")));
        // --append-system-prompt は、次が -- で始まっても値に取る (T3 の valueFlags)
        let f = launch_arg_flags("--append-system-prompt --settings x");
        assert_eq!(f.get("append-system-prompt"), Some(&some("--settings")));
        assert!(!f.contains_key("settings"), "{f:?}");
        // 値の無い flag・後の値が勝つ・-- から後ろは見ない
        let f = launch_arg_flags(
            "--verbose --settings a --settings b -- --append-system-prompt-file c",
        );
        assert_eq!(f.get("verbose"), Some(&None));
        assert_eq!(f.get("settings"), Some(&some("b")));
        assert!(!f.contains_key("append-system-prompt-file"), "{f:?}");
        // 一重引用符の中の \ と "、空の値
        let f = launch_arg_flags(r#"--settings 'C:\x\"y' --append-system-prompt-file """#);
        assert_eq!(f.get("settings"), Some(&some(r#"C:\x\"y"#)));
        assert_eq!(f.get("append-system-prompt-file"), Some(&some("")));
    }

    // ---- Orca の形 ----

    /// Orca の端末の workspace の id (`<repoId>::<path>`)。
    const ORCA_WT: &str = "repo-o::C:/Users/u/orca/workspaces/o/calm-lake";

    /// Orca の CLI の `--json` の答え (ok の包み)。
    fn orca_ok(result: Value) -> Output {
        ok(
            &json!({"id": "x", "ok": true, "result": result, "_meta": {"runtimeId": "rt1"}})
                .to_string(),
        )
    }

    /// Orca の CLI が断った答え (stdout に ok: false の包み、終了コード 1)。
    fn orca_err(code: &str, message: &str) -> Output {
        Output {
            code: Some(1),
            stdout: serde_json::to_string_pretty(
                &json!({"id": "x", "ok": false, "error": {"code": code, "message": message}}),
            )
            .unwrap(),
            stderr: String::new(),
            timed_out: false,
        }
    }

    /// `orca repo list` の答え (path と、SSH 先の repo なら connectionId)。
    fn orca_repos(items: &[(&Path, Option<&str>)]) -> Output {
        let repos: Vec<Value> = items
            .iter()
            .enumerate()
            .map(|(i, (path, conn))| {
                json!({"id": format!("repo-{i}"), "path": path.to_string_lossy(), "displayName": format!("r{i}"),
                       "connectionId": conn})
            })
            .collect();
        orca_ok(json!({ "repos": repos }))
    }

    /// Orca の端末の会話 (HC_TERMINAL_ID が無く ORCA_WORKTREE_ID がある)。Orca は動いていて、この会話の worktree を答える。
    fn in_orca() -> Fake {
        Fake {
            tools: vec!["orca"],
            env: HashMap::from([
                ("ORCA_WORKTREE_ID".to_owned(), ORCA_WT.to_owned()),
                ("ORCA_TERMINAL_HANDLE".to_owned(), "term_abc".to_owned()),
            ]),
            ..Fake::default()
        }
        .with(
            "status --json",
            orca_ok(json!({
                "target": {"kind": "local"},
                "app": {"running": true, "pid": 42},
                "runtime": {"state": "ready", "reachable": true, "runtimeId": "rt1", "appVersion": "1.4.304"},
                "graph": {"state": "ready"}
            })),
        )
        .with(
            "worktree current --json",
            orca_ok(json!({"worktree": {
                "id": ORCA_WT, "displayName": "calm-lake", "branch": "refs/heads/calm-lake",
                "parentWorktreeId": null, "childWorktreeIds": []
            }})),
        )
    }

    /// 偽のホームに Orca のハブ (`o`) を置き、Orca の行を出す。
    fn orca(f: &Fake, home: &TempHome) -> Vec<Line> {
        orca_lines(f, ORCA_WT, home.path(), None)
    }

    fn orca_home(name: &str) -> TempHome {
        let home = TempHome::new(name);
        std::fs::create_dir_all(home.path().join("o")).unwrap();
        home
    }

    #[test]
    fn orca_lines_replace_the_hc_lines() {
        let home = orca_home("orca-ok");
        let f = in_orca().with(
            "repo list --json",
            orca_repos(&[(&home.path().join("o"), None)]),
        );
        let lines = orca(&f, &home);
        let order: Vec<(&str, Mark)> = lines.iter().map(|l| (l.label.as_str(), l.mark)).collect();
        assert_eq!(
            order,
            [
                ("Orca の worktree", Mark::Ok),
                ("Orca", Mark::Ok),
                ("Orca の repo の登録", Mark::Ok),
                ("見回り役", Mark::Skip)
            ],
            "{lines:?}"
        );
        let wt = by_label(&lines, "Orca の worktree");
        for want in [
            "calm-lake",
            "branch calm-lake",
            "親なし",
            "この端末 term_abc",
        ] {
            assert!(wt.detail.contains(want), "{want}: {wt}");
        }
        assert!(!wt.detail.contains("refs/heads"), "{wt}");
        assert!(by_label(&lines, "Orca").detail.contains("1.4.304"));
        assert!(
            by_label(&lines, "見回り役")
                .detail
                .contains("Notion のコメント")
        );
        // hc には聞かない (Orca のハブの子は Orca で立てる)。Orca の CLI は PATH の orca
        assert!(
            f.programs.borrow().iter().all(|p| p == "orca"),
            "{:?}",
            f.programs.borrow()
        );
        for not in ["get ", "machine ls", "ls --json", "connect"] {
            assert!(!f.ran(not), "{not}: {:?}", f.seen.borrow());
        }
        assert!(f.ran("worktree current --json"));
    }

    #[test]
    fn without_orca_is_one_ng_line() {
        let home = orca_home("orca-missing");
        let f = Fake {
            env: HashMap::from([("ORCA_WORKTREE_ID".to_owned(), ORCA_WT.to_owned())]),
            ..Fake::default()
        };
        let lines = orca(&f, &home);
        let ng = by_label(&lines, "orca");
        assert_eq!(ng.mark, Mark::Ng, "{ng}");
        assert!(
            ng.detail.contains("PATH にありません") && ng.detail.contains(ORCA_WT),
            "{ng}"
        );
        assert_eq!(by_label(&lines, "見回り役").mark, Mark::Skip);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(f.seen.borrow().is_empty());
    }

    #[test]
    fn orca_problems_are_warnings() {
        let home = orca_home("orca-problems");
        // Orca が動いていない (status はオフラインでも答える。ほかは runtime_unavailable で断る)
        let f = Fake {
            tools: vec!["orca"],
            env: HashMap::from([("ORCA_WORKTREE_ID".to_owned(), ORCA_WT.to_owned())]),
            ..Fake::default()
        }
        .with(
            "status --json",
            orca_ok(json!({
                "app": {"running": false, "pid": null},
                "runtime": {"state": "not_running", "reachable": false, "runtimeId": null},
                "graph": {"state": "not_running"}
            })),
        )
        .with(
            "worktree current --json",
            orca_err(
                "runtime_unavailable",
                "Orca isn't running right now.\nCheck 'orca status --json'",
            ),
        )
        .with(
            "repo list --json",
            orca_err("runtime_unavailable", "Orca isn't running right now."),
        );
        let lines = orca(&f, &home);
        let wt = by_label(&lines, "Orca の worktree");
        assert_eq!(wt.mark, Mark::Warn, "{wt}");
        for want in [
            ORCA_WT,
            "runtime_unavailable",
            "Orca isn't running right now.",
            "ORCA_TERMINAL_HANDLE が無い",
        ] {
            assert!(wt.detail.contains(want), "{want}: {wt}");
        }
        assert!(
            !wt.detail.contains("Check 'orca status"),
            "1 行目だけ: {wt}"
        );
        let status = by_label(&lines, "Orca");
        assert_eq!(status.mark, Mark::Warn, "{status}");
        assert!(status.detail.contains("not_running"), "{status}");
        let repo = by_label(&lines, "Orca の repo の登録");
        assert_eq!(repo.mark, Mark::Warn, "{repo}");
        assert!(
            repo.detail.contains("orca repo list --json が断った"),
            "{repo}"
        );
        // 落ちた (JSON でない)・時間切れ・JSON でない ok
        for (out, want) in [
            (
                failed("boom\nmore"),
                "orca status --json が落ちました: boom",
            ),
            (
                Output {
                    timed_out: true,
                    ..ok("")
                },
                "15 秒で返りません",
            ),
            (ok("not json"), "JSON として読めません"),
        ] {
            let f = Fake {
                tools: vec!["orca"],
                ..Fake::default()
            }
            .with("status --json", out);
            let line = orca_status_line(&f, Path::new("orca"));
            assert_eq!(line.mark, Mark::Warn, "{line}");
            assert!(line.detail.contains(want), "{want}: {line}");
        }
    }

    #[test]
    fn orca_repo_line_looks_for_the_orca_hub_of_this_machine() {
        let home = orca_home("orca-repo");
        let o = home.path().join("o");
        let other = home.path().join("x");
        // 登録していない・SSH 先の同じパスだけ (別のマシン) は !!
        for list in [
            orca_repos(&[(&other, None)]),
            orca_repos(&[(&o, Some("ssh-target-1"))]),
            orca_repos(&[]),
        ] {
            let f = in_orca().with("repo list --json", list);
            let line = by_label(&orca(&f, &home), "Orca の repo の登録").clone();
            assert_eq!(line.mark, Mark::Warn, "{line}");
            for want in [
                "dotfiles apply --steps orca-hub",
                "Add Project",
                "orca repo add --path",
                &o.display().to_string(),
            ] {
                assert!(line.detail.contains(want), "{want}: {line}");
            }
        }
        // Windows はパスの大文字小文字と区切りを見ない
        let upper = PathBuf::from(o.to_string_lossy().to_uppercase().replace('/', "\\"));
        let f = Fake {
            windows: true,
            ..in_orca()
        }
        .with("repo list --json", orca_repos(&[(&upper, None)]));
        assert_eq!(
            by_label(&orca(&f, &home), "Orca の repo の登録").mark,
            Mark::Ok
        );
        // cwd が Orca のハブの中なら、そのハブ (main の checkout) を見る
        std::fs::create_dir_all(&other).unwrap();
        let hub = Hub {
            root: other.clone(),
            top: other.clone(),
            worktree: true,
            skill: Some("pjp-orca-hub".to_owned()),
        };
        let f = in_orca().with("repo list --json", orca_repos(&[(&other, None)]));
        let lines = orca_lines(&f, ORCA_WT, home.path(), Some(&hub));
        assert_eq!(by_label(&lines, "Orca の repo の登録").mark, Mark::Ok);
        // herdr-app と hc のハブの中 (Orca が ~/h を登録していた) なら、Orca のハブ ~/o を見る
        let f = in_orca().with("repo list --json", orca_repos(&[(&other, None)]));
        let lines = orca_lines(&f, ORCA_WT, home.path(), Some(&hub_of(Some("pjp-hc-hub"))));
        assert_eq!(by_label(&lines, "Orca の repo の登録").mark, Mark::Warn);
        // Orca が link のままの字で登録し、ハブの中の cwd からは git が解いた字で見る (どちらで比べても登録している)
        #[cfg(unix)]
        {
            let real = home.path().join("real-o");
            std::fs::create_dir_all(&real).unwrap();
            let link = home.path().join("link-o");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            let hub = Hub {
                root: real.clone(),
                top: real.clone(),
                worktree: true,
                skill: Some("pjp-orca-hub".to_owned()),
            };
            let f = in_orca().with("repo list --json", orca_repos(&[(&link, None)]));
            let lines = orca_lines(&f, ORCA_WT, home.path(), Some(&hub));
            assert_eq!(by_label(&lines, "Orca の repo の登録").mark, Mark::Ok);
            assert!(same_dir(&real.to_string_lossy(), &link, false));
        }
        assert!(!same_dir("/no/such/a", Path::new("/no/such/b"), false));
        // Orca のハブが無ければ、repo list を打たずに作り方を出す
        std::fs::remove_dir_all(&o).unwrap();
        let f = in_orca();
        let line = by_label(&orca(&f, &home), "Orca の repo の登録").clone();
        assert_eq!(line.mark, Mark::Warn, "{line}");
        assert!(
            line.detail.contains("dotfiles apply --steps orca-hub"),
            "{line}"
        );
        assert!(line.detail.contains("Orca に登録する"), "{line}");
        assert!(line.detail.contains("pjp hub init --flavor orca"), "{line}");
        assert!(!f.ran("repo list"));
    }

    #[test]
    fn orca_json_reads_the_envelope_among_other_lines() {
        assert_eq!(
            json_in("note: update available\n{\"ok\": true, \"result\": {\"a\": 1}}\n"),
            Some(json!({"ok": true, "result": {"a": 1}}))
        );
        assert_eq!(json_in("no json"), None);
        let f = Fake {
            tools: vec!["orca"],
            ..Fake::default()
        }
        .with("x", orca_ok(json!({"b": 2})));
        assert_eq!(
            orca_json(&f, Path::new("orca"), &["x"]),
            Ok(json!({"b": 2}))
        );
    }

    #[test]
    fn hub_kinds_skip_the_hc_lines() {
        assert_eq!(hub_of(Some("pjp-hc-hub")).not_hc(), None);
        assert_eq!(
            hub_of(Some("pjp-orca-hub")).not_hc(),
            Some("Orca のハブなので見ない")
        );
        assert_eq!(hub_of(None).not_hc(), Some("旧 herdr のハブなので見ない"));
        assert_eq!(hub_of(Some("pjp-orca-hub")).flavor(), Some(Flavor::Orca));
        assert_eq!(hub_of(Some("pjp-x-hub")).flavor(), None);
        let f = in_terminal();
        let panel = panel_line(&f, Some(&hub_of(Some("pjp-orca-hub"))), None);
        assert_eq!(
            (panel.mark, panel.detail.as_str()),
            (Mark::Skip, "Orca のハブなので見ない")
        );
    }

    #[test]
    fn line_format() {
        assert_eq!(
            Line::new(Mark::Warn, "雛形", "差がある").to_string(),
            "!!  雛形: 差がある"
        );
    }
}
