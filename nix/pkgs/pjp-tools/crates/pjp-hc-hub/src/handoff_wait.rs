//! `pjp hub handoff-wait`: ハブから切り離した会話 (handoff) の端末が現れるのを待ち、エージェントが新しい worktree で最初に出す
//! 「フォルダの信頼の確認」だけを自動で承認して、動き出したのを確かめる。
//!
//! 設定ファイル (agy の `trustedWorkspaces` など) は書き換えず、人と同じく画面に答える。端末と状態と画面を [`POLL`] ごとに読み
//! ([`Watch::look`])、同じ見え方が続いたら動く ([`Watch::judge`])。
//!
//! - 答えるのは 1 回だけで、押し直さない。肯定の選択肢がカーソルの下にあれば `down` で移し、移ったのを画面で見てから Enter を押す
//!   (Claude Code は No を選んだ形で始まる。`down` が落ちたまま Enter を押すと、エージェントが終わる)
//! - 信頼の確認と読み切れない確認の画面 ([`dialog`]) には、答えずに画面を返す ([`Status::OtherPrompt`])
//! - 止まっているかは、`hc get` の `status` と `records` の両方と、画面で見る (Codex は起動のときの確認を `records` の 1 つに報せて
//!   `status` は null のまま。Claude Code の bypass permissions の注意書きは、どちらにも報せない)
//! - 画面には、答え終わった確認の字が残りうる。答えるのは、エージェントが人を待っていると報せている間だけにし、Enter の直前にも
//!   見直す (人が先に答えた・エージェントが終わって shell に戻った端末に、Enter を入れないように)
//! - 起動の途中には、何も報せない一瞬や、一瞬だけの idle・working がある。1 回見えただけでは決めない

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pjp_core::hub_config::HubCli;
use pjp_core::process::{Cmd, Output};
use pjp_core::text::json_ascii;
use pjp_core::{Error, Result, exit, herdr, paths};
use serde_json::{Value, json};

use dialog::Dialog;

pub mod dialog;

/// 待つ長さの既定。
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// 端末を見る間隔。
const POLL: Duration = Duration::from_millis(500);
/// `hc` 1 回を待つ長さ。
const HC_TIMEOUT: Duration = Duration::from_secs(10);
/// 確認の画面が続けてこの回数同じに読めたら、信頼の確認なら答え、ほかなら止まっているとみる。描きかけの画面で決めないためと、
/// 起動の直後のキーは捨てられることがあるため (答えるのは 1 回だけなので、捨てられたら人が答えるしかない)。
const DIALOG_POLLS: u32 = 3;
/// working が続けてこの回数見えたら、動き出したとみる (ログインの切れは、一瞬だけ working になってから止まる)。
const WORKING_POLLS: u32 = 2;
/// working にならなくても、続けてこの回数 idle・done なら、動き出したとみる (起動の途中にも一瞬見えるので長めに取る)。
const IDLE_POLLS: u32 = 4;
/// 端末かエージェントが続けてこの回数見えなければ、終わったとみる。
const GONE_POLLS: u32 = 2;
/// `down` を送った後、カーソルが移ったかを見る間隔と回数。
const CURSOR_POLL: Duration = Duration::from_millis(100);
const CURSOR_POLLS: u32 = 20;
/// 答えに載せる画面の末尾の、行と字の上限。
const SCREEN_ROWS: usize = 30;
const SCREEN_CHARS: usize = 2_000;

/// `pjp hub handoff-wait` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// handoff のために切った worktree の絶対パス (端末の cwd と比べる)。
    pub dir: String,
    pub cli: HubCli,
    pub timeout: Duration,
    /// 1 行の JSON で出す。
    pub json: bool,
}

/// 待った結果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// エージェントが動き出した。
    Ready,
    /// 信頼の確認と読み切れない確認の画面で止まっている。その画面には答えていない。
    OtherPrompt,
    /// 時間内に、端末が現れないか、動き出さなかった。
    Timeout,
    /// 端末かエージェントが終わった。
    Exited,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::OtherPrompt => "other_prompt",
            Self::Timeout => "timeout",
            Self::Exited => "exited",
        }
    }
}

/// 待った結果と、最後に見た端末。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub status: Status,
    /// 見つけた端末 (`t12`・`<machine>/t12`)。
    pub address: Option<String>,
    pub cli: HubCli,
    /// 信頼の確認に Enter を送った。
    pub trust_approved: bool,
    /// 端末のエージェントの名前 (`hc ls` の `agent`。まだ何も報告していなければ、前面のプログラムの名前)。
    pub agent: Option<String>,
    /// エージェントが報せている状態 (`working`・`blocked` など)。
    pub agent_state: Option<String>,
    /// 画面の末尾 ([`Status::Ready`] のときは空)。
    pub screen: String,
}

impl Report {
    /// 標準出力へ出す 1 行の JSON。読む側の shell の文字コードが違っても壊れないように、ASCII だけで書く。
    pub fn to_json_line(&self) -> String {
        let v = json!({
            "status": self.status.name(),
            "address": self.address,
            "cli": self.cli.name(),
            "trust_approved": self.trust_approved,
            "agent": self.agent,
            "agent_state": self.agent_state,
            "screen": self.screen,
        });
        json_ascii(&v.to_string())
    }

    /// 人が読む形 (末尾に改行は付けない)。
    pub fn to_text(&self) -> String {
        let what = match (self.status, &self.address) {
            (Status::Ready, _) => "動き出した",
            (Status::OtherPrompt, _) => "確認の画面で止まっている",
            (Status::Timeout, Some(_)) => "時間内に動き出さなかった",
            (Status::Timeout, None) => "端末が見つからないまま時間切れになった",
            (Status::Exited, _) => "端末かエージェントが終わっている",
        };
        let mut rows = vec![match &self.address {
            Some(address) => format!("{what}: {address}"),
            None => what.to_owned(),
        }];
        if let Some(agent) = &self.agent {
            let state = self.agent_state.as_deref().unwrap_or("状態の報告なし");
            rows.push(format!("  エージェント: {agent} ({state})"));
        }
        rows.push(format!(
            "  信頼の確認: {}",
            if self.trust_approved {
                "自動で承認した"
            } else {
                "自動では答えていない"
            }
        ));
        if self.status == Status::OtherPrompt {
            rows.push(
                "  この画面には答えていない (フォルダの信頼の確認と読み切れない)。端末を開いて答える"
                    .to_owned(),
            );
        }
        if !self.screen.is_empty() {
            rows.push("  画面:".to_owned());
            rows.extend(self.screen.lines().map(|l| format!("     | {l}")));
        }
        rows.join("\n")
    }
}

/// 外とのやりとり (テストは偽物に差し替える)。
pub trait Env {
    fn which(&self, name: &str) -> Option<PathBuf>;
    fn run(&self, cmd: &Cmd) -> Result<Output>;
    /// 決まった時点からの時間 (戻らない)。
    fn now(&self) -> Duration;
    fn sleep(&self, d: Duration);
}

/// 本物の環境。
struct SystemEnv {
    start: Instant,
}

impl Env for SystemEnv {
    fn which(&self, name: &str) -> Option<PathBuf> {
        pjp_core::process::find_in_path(name)
    }

    fn run(&self, cmd: &Cmd) -> Result<Output> {
        cmd.output()
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&self, d: Duration) {
        pjp_core::sleep::sleep(d);
    }
}

/// 待って、結果を標準出力に出す。端末を見た結果は、どれも終了コード 0 (呼ぶ側が `status` で分ける)。
pub fn run(opts: &Options) -> Result<u8> {
    let env = SystemEnv {
        start: Instant::now(),
    };
    let report = wait(opts, &env)?;
    println!(
        "{}",
        if opts.json {
            report.to_json_line()
        } else {
            report.to_text()
        }
    );
    Ok(exit::OK)
}

/// 端末が現れて動き出すか、待っても無駄と分かるか、時間が切れるまで待つ。Err は `hc` が無い・落ちたとき (いつも終了コード 1。
/// 引数の誤りの 2 と混ざらない)。
pub fn wait(opts: &Options, env: &dyn Env) -> Result<Report> {
    if env.which("hc").is_none() {
        return Err(Error::failure(
            "hc が見つかりません (herdr-core の hc を PATH に入れる)",
        ));
    }
    let deadline = env.now().saturating_add(opts.timeout);
    let mut watch = Watch::new(opts, env);
    let status = loop {
        let sight = watch.look()?;
        if let Some(status) = watch.judge(sight)? {
            break status;
        }
        let left = deadline.saturating_sub(env.now());
        if left.is_zero() {
            break watch.give_up()?;
        }
        env.sleep(POLL.min(left));
    };
    Ok(watch.report(status))
}

/// 端末を 1 回見て分かったこと。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sight {
    /// 起動の途中 (端末がまだ無い・何も報せていない・エラーから戻るのを待っている)。
    Starting,
    /// 信頼の確認。肯定の選択肢は、カーソルのこの個数だけ下。
    Trust(usize),
    /// 答えてはいけない確認の画面。
    Prompt,
    Working,
    /// idle か done。
    Idle,
    /// 端末かエージェントが終わった。
    Gone,
}

/// 待っている間に分かったこと。
struct Watch<'a> {
    hc: Hc<'a>,
    cli: HubCli,
    dir: WorkDir,
    address: Option<String>,
    agent: Option<String>,
    agent_state: Option<String>,
    screen: String,
    /// `address` の端末で、頼んだエージェントが状態を報告した (もうほかの端末には替えない)。
    reported: bool,
    /// 信頼の確認に答えようとした (2 度は答えない)。
    tried: bool,
    trust_approved: bool,
    /// 最後に見た端末と見え方と、それが続いた回数。
    last: Option<(Option<String>, Sight)>,
    times: u32,
}

impl<'a> Watch<'a> {
    fn new(opts: &Options, env: &'a dyn Env) -> Self {
        Self {
            hc: Hc { env },
            cli: opts.cli,
            dir: WorkDir::new(&opts.dir),
            address: None,
            agent: None,
            agent_state: None,
            screen: String::new(),
            reported: false,
            tried: false,
            trust_approved: false,
            last: None,
            times: 0,
        }
    }

    /// 端末を 1 回見る。
    fn look(&mut self) -> Result<Sight> {
        let Some(address) = self.find()? else {
            return Ok(Sight::Starting);
        };
        let term = self.hc.get(&address)?;
        // 終わった端末も、消えるまでは最後の画面を読める
        if let Some(screen) = self.hc.screen(&address)? {
            self.screen = screen;
        }
        let now = term.as_ref().map(Now::of).filter(|now| now.live);
        let Some(now) = now else {
            self.agent_state = None;
            return Ok(Sight::Gone);
        };
        self.agent_state = now.state.map(str::to_owned);
        if self.reported && now.is_back_in_shell() {
            return Ok(Sight::Gone);
        }
        if let Some(app) = now.app {
            self.agent = Some(app.to_owned());
        }
        let ours = now.app == Some(self.cli.app());
        self.reported |= ours;
        let dialog = dialog::read(self.cli, &self.screen);
        Ok(match (now.state, dialog) {
            (Some("working"), _) if ours => Sight::Working,
            // idle と報せていても、確認が出ている間は動き出していない
            (Some("idle" | "done"), None) if ours => Sight::Idle,
            (Some("working" | "idle" | "done" | "error"), None) => Sight::Starting,
            (_, Some(Dialog::Trust { down })) if now.waits_for_answer(self.cli) => {
                Sight::Trust(down)
            }
            // 答え終わった確認の字が、描き替わるまで残っている
            (None, Some(Dialog::Trust { .. })) if now.reported || now.shell => Sight::Starting,
            (_, Some(_)) => Sight::Prompt,
            // 選択肢の読めない確認。画面が空なら、まだ描いていない
            (Some(_), None) if !self.screen.trim().is_empty() => Sight::Prompt,
            (_, None) => Sight::Starting,
        })
    }

    /// 見る端末を選ぶ。フォルダの合う端末のうち、このマシンのもの → 頼んだエージェントのもの → 新しいものの順。無くなっていれば、
    /// 前に見た端末を返す (終わったかは [`Watch::look`] が見る)。
    fn find(&mut self) -> Result<Option<String>> {
        if self.reported {
            return Ok(self.address.clone());
        }
        let rows = self.hc.list(&[])?;
        let best = rows
            .iter()
            .filter(|r| r["state"] == "live" && self.dir.is_cwd_of(r))
            .filter_map(|r| Some((r["address"].as_str()?, r["agent"].as_str())))
            // 同じ順位なら後ろ (新しい端末) を採る
            .max_by_key(|(address, agent)| {
                (!address.contains('/'), *agent == Some(self.cli.app()))
            });
        if let Some((address, agent)) = best {
            self.address = Some(address.to_owned());
            self.agent = agent.map(str::to_owned);
        }
        Ok(self.address.clone())
    }

    /// 見え方が十分に続いたら動く。待ち続けるなら None。
    fn judge(&mut self, sight: Sight) -> Result<Option<Status>> {
        let times = self.count(sight);
        Ok(match sight {
            Sight::Trust(down) if !self.tried => {
                if times >= DIALOG_POLLS {
                    self.approve(down)?;
                }
                None
            }
            // 答えた後に残っている間は、消えるのを待つ。答えられなかったものは、知らない確認と同じ
            Sight::Trust(_) if self.trust_approved => None,
            Sight::Trust(_) | Sight::Prompt => {
                (times >= DIALOG_POLLS).then_some(Status::OtherPrompt)
            }
            Sight::Working => (times >= WORKING_POLLS).then_some(Status::Ready),
            Sight::Idle => (times >= IDLE_POLLS).then_some(Status::Ready),
            Sight::Gone => (times >= GONE_POLLS).then_some(Status::Exited),
            Sight::Starting => None,
        })
    }

    /// `sight` が続いた回数 (端末が替われば数え直す)。
    fn count(&mut self, sight: Sight) -> u32 {
        let seen = Some((self.address.clone(), sight));
        self.times = if self.last == seen { self.times + 1 } else { 1 };
        self.last = seen;
        self.times
    }

    /// 信頼の確認に答える。どうなったか (通った・残っている・端末が終わった) は、次に見たときに分かる。
    fn approve(&mut self, down: usize) -> Result<()> {
        self.tried = true;
        let Some(address) = self.address.clone() else {
            return Ok(());
        };
        if down > 0 {
            let sent = self.hc.keys(&address, &vec!["down"; down])?;
            if !sent || !self.wait_for_cursor(&address)? {
                return Ok(());
            }
        }
        // 見てからここまでの間に人が答えていたら、Enter は次の画面に入る
        let term = self.hc.get(&address)?;
        if (term.as_ref()).is_some_and(|t| Now::of(t).waits_for_answer(self.cli)) {
            self.trust_approved = self.hc.keys(&address, &["enter"])?;
        }
        Ok(())
    }

    /// カーソルが肯定の選択肢に移るのを待つ。移ったら true。
    fn wait_for_cursor(&mut self, address: &str) -> Result<bool> {
        for _ in 0..CURSOR_POLLS {
            self.hc.env.sleep(CURSOR_POLL);
            let Some(screen) = self.hc.screen(address)? else {
                return Ok(false);
            };
            self.screen = screen;
            if dialog::read(self.cli, &self.screen) == Some(Dialog::Trust { down: 0 }) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 時間切れ。端末を一度も見ていなければ、見る前に終わった端末 (起動のコマンドがすぐ落ちたなど) も探す。
    fn give_up(&mut self) -> Result<Status> {
        if self.address.is_some() {
            return Ok(Status::Timeout);
        }
        let rows = self.hc.list(&["--all"])?;
        let ended = rows
            .iter()
            .rfind(|r| r["state"] != "live" && self.dir.is_cwd_of(r));
        let Some((row, address)) = ended.and_then(|r| Some((r, r["address"].as_str()?))) else {
            return Ok(Status::Timeout);
        };
        self.address = Some(address.to_owned());
        self.agent = row["agent"].as_str().map(str::to_owned);
        self.screen = self.hc.screen(address)?.unwrap_or_default();
        Ok(Status::Exited)
    }

    fn report(self, status: Status) -> Report {
        Report {
            status,
            address: self.address,
            cli: self.cli,
            trust_approved: self.trust_approved,
            agent: self.agent,
            agent_state: self.agent_state,
            screen: if status == Status::Ready {
                String::new()
            } else {
                tail(&self.screen)
            },
        }
    }
}

/// `hc get` の答えから分かる、端末の今。
struct Now<'a> {
    live: bool,
    /// 端末のプログラムが、一度でも状態を報せた (終わっても残る)。
    reported: bool,
    /// 前面が shell (エージェントは、起きる前か、終わった後)。Windows では、根の shell の名前がいつも出るので見ない。
    shell: bool,
    app: Option<&'a str>,
    state: Option<&'a str>,
    /// 止まっているときの種類 (`permission`・`question`・`auth`)。
    kind: Option<&'a str>,
}

impl<'a> Now<'a> {
    fn of(term: &'a Value) -> Self {
        let root = &term["status"];
        let records = term["records"].as_object().into_iter();
        // 止まっている報せが 1 つでもあれば、それを採る
        let said = std::iter::once(root)
            .chain(records.flat_map(|r| r.values()))
            .find(|v| v["state"] == "blocked")
            .unwrap_or(root);
        Self {
            live: term["state"] == "live",
            reported: term["reported"] == true,
            shell: term["foreground"]["name"].as_str().is_some_and(is_shell),
            app: said["app"].as_str(),
            state: said["state"].as_str(),
            kind: said["kind"].as_str(),
        }
    }

    /// `cli` のエージェントが、人の答えを待っているか (ログインは除く)。状態を一度も報せない版は、画面だけで決めるしかないので通す。
    fn waits_for_answer(&self, cli: HubCli) -> bool {
        let waiting = match self.state {
            Some(state) => {
                state == "blocked" && self.kind != Some("auth") && self.app == Some(cli.app())
            }
            None => !self.reported,
        };
        self.live && !self.shell && waiting
    }

    /// 前に状態を報せたエージェントが終わって、端末が shell に戻ったか。根の shell に戻ると前面が替わり、落ちた端末を hc が shell に
    /// 替えると報告の控えも消える。
    fn is_back_in_shell(&self) -> bool {
        self.state.is_none() && (self.shell || !self.reported)
    }
}

/// Unix の shell の名前か (Windows の名前には `.exe` が付く)。
fn is_shell(name: &str) -> bool {
    const SHELLS: [&str; 9] = [
        "sh", "bash", "zsh", "fish", "dash", "ksh", "nu", "pwsh", "elvish",
    ];
    SHELLS.contains(&name)
}

/// `--dir` のフォルダ (端末の cwd と比べる形)。
struct WorkDir {
    forms: Vec<String>,
    windows: bool,
}

impl WorkDir {
    fn new(dir: &str) -> Self {
        let windows = cfg!(windows) || is_windows_path(dir);
        let mut forms = vec![paths::normalize_for_compare(dir, windows)];
        // symlink・junction を通した形で渡されても、解いた形の cwd と合うようにする
        if let Ok(real) = paths::real_path(Path::new(dir)) {
            forms.push(paths::normalize_for_compare(
                &real.to_string_lossy(),
                windows,
            ));
        }
        Self { forms, windows }
    }

    /// `hc ls` の行 `row` の端末が、このフォルダで起こされたか。
    fn is_cwd_of(&self, row: &Value) -> bool {
        row["cwd"].as_str().is_some_and(|cwd| {
            let cwd = paths::normalize_for_compare(cwd, self.windows);
            self.forms.contains(&cwd)
        })
    }
}

/// `C:\…`・`C:/…`・`\\…` の形か。
fn is_windows_path(p: &str) -> bool {
    let drive = p.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
    p.starts_with(r"\\") || (drive && matches!(p.get(1..3), Some(":\\" | ":/")))
}

/// 絶対パスか (どの OS の形でも)。
pub fn is_absolute(p: &str) -> bool {
    p.starts_with('/') || is_windows_path(p)
}

/// 画面の末尾 ([`SCREEN_ROWS`] 行・[`SCREEN_CHARS`] 字まで)。続く空行は 1 つに詰める。
fn tail(screen: &str) -> String {
    let mut rows: Vec<&str> = Vec::new();
    for row in screen.lines().map(str::trim_end) {
        if !row.is_empty() || rows.last().is_some_and(|r| !r.is_empty()) {
            rows.push(row);
        }
    }
    let text = rows[rows.len().saturating_sub(SCREEN_ROWS)..].join("\n");
    let text = text.trim_matches('\n');
    match text.chars().count().checked_sub(SCREEN_CHARS) {
        Some(over) if over > 0 => {
            format!("…{}", text.chars().skip(over).collect::<String>())
        }
        _ => text.to_owned(),
    }
}

/// `hc` の呼び口。
struct Hc<'a> {
    env: &'a dyn Env,
}

impl Hc<'_> {
    /// `hc` を打って、答えの JSON を読む。宛先の端末が無い・もう終わっているなら None。
    fn ask(&self, args: &[&str]) -> Result<Option<Value>> {
        let fail = |why: &str| {
            let what = args.first().copied().unwrap_or_default();
            Error::failure(format!("hc {what} が落ちました: {why}"))
        };
        let cmd = herdr::command("hc").args(args).timeout(HC_TIMEOUT);
        let out = self.env.run(&cmd).map_err(|e| fail(e.message()))?;
        if out.timed_out {
            return Err(fail("時間切れ"));
        }
        if !out.success() {
            let stderr = out.stderr.trim();
            let v: Value = serde_json::from_str(stderr).unwrap_or(Value::Null);
            if matches!(v["error"]["kind"].as_str(), Some("not_found" | "finished")) {
                return Ok(None);
            }
            return Err(fail(v["error"]["message"].as_str().unwrap_or(stderr)));
        }
        serde_json::from_str(out.stdout.trim())
            .map(Some)
            .map_err(|e| fail(&format!("答えを JSON として読めません ({e})")))
    }

    /// `hc ls` の端末 (label は載らない)。`more` に `--all` を渡すと、終わった端末も。
    fn list(&self, more: &[&str]) -> Result<Vec<Value>> {
        let args = [&["ls"], more, &["--json"]].concat();
        let v = self.ask(&args)?.unwrap_or(Value::Null);
        Ok(v["terminals"].as_array().cloned().unwrap_or_default())
    }

    fn get(&self, address: &str) -> Result<Option<Value>> {
        self.ask(&["get", address, "--json"])
    }

    /// 見えている画面の文 (`--lines 0`。履歴を読むと、全画面のアプリをスクロールさせる)。
    fn screen(&self, address: &str) -> Result<Option<String>> {
        let v = self.ask(&["read", address, "--lines", "0", "--json"])?;
        Ok(v.map(|v| v["text"].as_str().unwrap_or_default().to_owned()))
    }

    /// キーを押す。端末が終わっていて送れなければ false。
    fn keys(&self, address: &str, keys: &[&str]) -> Result<bool> {
        let args = [&["keys", "--json", address], keys].concat();
        Ok(self.ask(&args)?.is_some())
    }
}

#[cfg(test)]
mod screens;
#[cfg(test)]
mod tests;
