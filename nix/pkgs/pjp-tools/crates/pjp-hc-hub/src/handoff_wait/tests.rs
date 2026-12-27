//! `pjp hub handoff-wait` の待ち方・承認・答え。
//!
//! ## 確かめること
//!
//! - 3 つの CLI で、信頼の確認を 1 回だけ承認し、動き出したのを見て `ready` を返す。肯定が 2 番目なら `down` を押し、カーソルが移ったのを
//!   画面で見てから Enter を押す
//! - 承認の直後の、状態の報告が無い一瞬を `ready` とみない
//! - 知らない確認・ログイン・カーソルの位置が決まらない画面には、キーを 1 つも送らずに `other_prompt` と画面を返す
//! - 信頼の確認が出なければ、キーを送らずに `ready` を返す
//! - 端末が現れない・動き出さないなら `timeout`、端末やエージェントが終わったら `exited`
//! - 端末は、フォルダの合うもののうち、このマシンのもの・頼んだエージェントのものを選ぶ (Windows の書き方の違いは同じとみる)
//! - `hc` が無い・落ちたときは終了コード 1

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::Duration;

use pjp_core::exit::FAILURE;
use pjp_core::hub_config::HubCli::{self, Agy, Claude, Codex};
use pjp_core::process::{Cmd, Output};
use serde_json::{Value, json};

use super::{Env, Options, Report, Status, screens as s, wait};

const DIR: &str = "/home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b";

/// ある時点の端末 1 つ。
#[derive(Clone)]
struct Term {
    address: String,
    cwd: String,
    /// `hc ls` の `agent` (状態を報告していなければ、前面のプログラムの名前)。
    program: String,
    live: bool,
    reported: bool,
    status: Value,
    records: Value,
    /// 前面のプログラムの名前 (`hc get` の `foreground.name`。読めなければ None)。
    front: Option<&'static str>,
    screen: String,
}

impl Term {
    /// まだ何も報告していない端末。
    fn new(program: &str, screen: &str) -> Self {
        Self {
            address: "t12".to_owned(),
            cwd: DIR.to_owned(),
            program: program.to_owned(),
            live: true,
            reported: false,
            status: Value::Null,
            records: Value::Null,
            front: None,
            screen: screen.to_owned(),
        }
    }

    /// エージェント `app` が状態 `state` を報告している端末。
    fn agent(app: &str, state: &str, screen: &str) -> Self {
        let mut t = Self::new(app, screen);
        t.reported = true;
        t.status = json!({"app": app, "state": state});
        t
    }

    /// 確認の画面で止まっている端末 (`kind` は permission・question・auth)。
    fn blocked(app: &str, kind: &str, screen: &str) -> Self {
        let mut t = Self::agent(app, "blocked", screen);
        t.status["kind"] = json!(kind);
        t
    }

    /// Codex の起動の確認。`status` でなく `records` の 1 つ (`startup/trust` など) が blocked になる。
    fn codex_record(id: &str, screen: &str) -> Self {
        let mut t = Self::silent("codex", screen);
        t.records = json!({id: {"app": "codex", "kind": "permission", "state": "blocked"}});
        t
    }

    /// 前に報告したが、今は何も報せていない端末 (画面を切り替える間)。
    fn silent(program: &str, screen: &str) -> Self {
        let mut t = Self::new(program, screen);
        t.reported = true;
        t
    }

    fn front(mut self, name: &'static str) -> Self {
        self.front = Some(name);
        self
    }

    fn at(mut self, address: &str) -> Self {
        self.address = address.to_owned();
        self
    }

    fn cwd(mut self, cwd: &str) -> Self {
        self.cwd = cwd.to_owned();
        self
    }

    fn finished(mut self) -> Self {
        self.live = false;
        self.status = Value::Null;
        self.records = Value::Null;
        self
    }

    fn state(&self) -> &'static str {
        if self.live { "live" } else { "finished" }
    }
}

/// 偽の `hc` に見せる今 (起こしてからの時間と、端末が受けたキー)。
struct Moment {
    ms: u64,
    keys: Vec<(u64, String)>,
}

impl Moment {
    /// `key` を最後に受けてからの ms。受けていなければ None。
    fn since(&self, key: &str) -> Option<u64> {
        let at = self.keys.iter().rev().find(|(_, k)| k == key)?.0;
        Some(self.ms - at)
    }
}

type Script = Box<dyn Fn(&Moment) -> Vec<Term>>;

/// 偽の `hc`。端末の見え方は、時間と受けたキーだけで決まる。
struct FakeHc {
    script: Script,
    now: Cell<Duration>,
    keys: RefCell<Vec<(u64, String)>>,
    /// `hc keys` 1 回ごとの宛先とキー。
    sent: RefCell<Vec<(String, Vec<String>)>>,
    installed: bool,
    /// このサブコマンドは落ちる。
    broken: Option<&'static str>,
    /// このキーは、端末が終わったと言って断る。
    refused: Option<&'static str>,
}

impl FakeHc {
    fn new(script: impl Fn(&Moment) -> Vec<Term> + 'static) -> Self {
        Self {
            script: Box::new(script),
            now: Cell::new(Duration::ZERO),
            keys: RefCell::new(Vec::new()),
            sent: RefCell::new(Vec::new()),
            installed: true,
            broken: None,
            refused: None,
        }
    }

    fn broken(mut self, sub: &'static str) -> Self {
        self.broken = Some(sub);
        self
    }

    /// `key` を初めて受けた時刻。
    fn first(&self, key: &str) -> Option<u64> {
        let keys = self.keys.borrow();
        keys.iter().find(|(_, k)| k == key).map(|(at, _)| *at)
    }

    fn ms(&self) -> u64 {
        u64::try_from(self.now.get().as_millis()).unwrap()
    }

    /// 送ったキーを、`hc keys` 1 回ごとに。
    fn sent(&self) -> Vec<Vec<String>> {
        self.sent.borrow().iter().map(|(_, k)| k.clone()).collect()
    }

    fn answer(&self, args: &[String]) -> Output {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        if self.broken == args.first().copied() {
            return failed(1, "internal", "core is restarting");
        }
        let moment = Moment {
            ms: self.ms(),
            keys: self.keys.borrow().clone(),
        };
        let terms = (self.script)(&moment);
        let find = |addr: &str| terms.iter().find(|t| t.address == addr);
        let missing = |addr: &str| failed(3, "not_found", &format!("no terminal \"{addr}\""));
        match args.as_slice() {
            ["ls", "--json"] => ok(&json!({
                "terminals": terms.iter().filter(|t| t.live).map(ls_row).collect::<Vec<_>>(),
            })),
            ["ls", "--all", "--json"] => ok(&json!({
                "terminals": terms.iter().map(ls_row).collect::<Vec<_>>(),
            })),
            ["get", addr, "--json"] => find(addr).map_or_else(
                || missing(addr),
                |t| {
                    ok(&json!({
                        "address": t.address,
                        "cwd": t.cwd,
                        "state": t.state(),
                        "reported": t.reported,
                        "status": t.status,
                        "records": t.records,
                        "foreground": t.front.map(|name| json!({"name": name, "pid": 1})),
                    }))
                },
            ),
            ["read", addr, "--lines", "0", "--json"] => find(addr).map_or_else(
                || missing(addr),
                |t| ok(&json!({"complete": true, "how": "screen", "text": t.screen})),
            ),
            ["keys", "--json", addr, keys @ ..] => match find(addr) {
                None => missing(addr),
                Some(t) if !t.live || self.refused.is_some_and(|k| keys.contains(&k)) => {
                    failed(11, "finished", &format!("{addr} has finished"))
                }
                Some(_) => {
                    let keys: Vec<String> = keys.iter().map(|k| (*k).to_owned()).collect();
                    self.sent
                        .borrow_mut()
                        .push(((*addr).to_owned(), keys.clone()));
                    let at = self.ms();
                    self.keys
                        .borrow_mut()
                        .extend(keys.into_iter().map(|k| (at, k)));
                    ok(&json!({"status": null, "turn": 0}))
                }
            },
            other => panic!("知らない hc の呼び出し: {other:?}"),
        }
    }
}

/// `hc ls --json` の 1 行 (`status` は字だけ。`hc get` の形とは違う)。
fn ls_row(t: &Term) -> Value {
    json!({
        "address": t.address,
        "agent": t.status["app"].as_str().unwrap_or(&t.program),
        "cwd": t.cwd,
        "state": t.state(),
        "status": t.status["state"],
    })
}

fn ok(v: &Value) -> Output {
    Output {
        code: Some(0),
        stdout: format!("{v}\n"),
        stderr: String::new(),
        timed_out: false,
    }
}

fn failed(code: i32, kind: &str, message: &str) -> Output {
    Output {
        code: Some(code),
        stdout: String::new(),
        stderr: json!({"error": {"kind": kind, "message": message, "hint": ""}}).to_string(),
        timed_out: false,
    }
}

impl Env for FakeHc {
    fn which(&self, name: &str) -> Option<PathBuf> {
        (self.installed && name == "hc").then(|| PathBuf::from("/bin/hc"))
    }

    fn run(&self, cmd: &Cmd) -> pjp_core::Result<Output> {
        assert_eq!(cmd.program(), "hc");
        assert!(cmd.get_timeout().is_some(), "hc を待つ長さを決めていない");
        // 1 回ごとに少し時間がかかる
        self.now.set(self.now.get() + Duration::from_millis(5));
        assert!(self.ms() < 600_000, "終わらない");
        let args: Vec<String> = cmd
            .get_args()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        Ok(self.answer(&args))
    }

    fn now(&self) -> Duration {
        self.now.get()
    }

    fn sleep(&self, d: Duration) {
        self.now.set(self.now.get() + d);
    }
}

fn options(cli: HubCli) -> Options {
    Options {
        dir: DIR.to_owned(),
        cli,
        timeout: Duration::from_secs(30),
        json: true,
    }
}

fn run(cli: HubCli, hc: &FakeHc) -> Report {
    wait(&options(cli), hc).unwrap()
}

/// agy: 初めから Yes を選んでいる信頼の確認 → Enter → 動き出す。
fn agy_world(m: &Moment) -> Vec<Term> {
    vec![match m.since("enter") {
        _ if m.ms < 600 => Term::new("agent-selector", ""),
        None => Term::blocked("antigravity", "permission", s::AGY_TRUST),
        Some(0..300) => Term::silent("agy", ""),
        Some(_) => Term::agent("antigravity", "working", s::AGY_WORKING),
    }]
}

/// Claude Code: No を選んでいる信頼の確認。`down` で Yes に移る。No のまま Enter を受けたら、本物と同じく終わる。
fn claude_world(m: &Moment) -> Vec<Term> {
    let on_yes = |ms_ago: u64| m.since("down").is_some_and(|d| d >= ms_ago + 150);
    vec![match m.since("enter") {
        _ if m.ms < 300 => Term::new("claude", ""),
        None if on_yes(0) => {
            Term::blocked("claude-code", "permission", s::CLAUDE_REPOSITORY_ON_YES)
        }
        None => Term::blocked("claude-code", "permission", s::CLAUDE_REPOSITORY),
        Some(ms) if !on_yes(ms) => Term::silent("claude", "").finished(),
        Some(0..300) => Term::silent("claude", ""),
        Some(300..600) => Term::agent("claude-code", "idle", s::CLAUDE_WORKING),
        Some(_) => Term::agent("claude-code", "working", s::CLAUDE_WORKING),
    }]
}

/// Codex: 信頼の確認は `records` に出る。Enter の後、何も報せない表紙を挟んで動き出す。
fn codex_world(m: &Moment) -> Vec<Term> {
    vec![match m.since("enter") {
        _ if m.ms < 300 => Term::new("codex", ""),
        None => Term::codex_record("startup/trust", s::CODEX_FOLDER),
        Some(0..700) => Term::silent("codex", s::CODEX_SPLASH),
        Some(_) => Term::agent("codex", "working", s::CODEX_WORKING),
    }]
}

#[test]
fn approves_the_trust_prompt_once_and_waits_until_the_agent_works() {
    for (cli, agent, world, sent) in [
        (
            Agy,
            "antigravity",
            agy_world as fn(&Moment) -> Vec<Term>,
            vec![vec!["enter"]],
        ),
        (
            Claude,
            "claude-code",
            claude_world,
            vec![vec!["down"], vec!["enter"]],
        ),
        (Codex, "codex", codex_world, vec![vec!["enter"]]),
    ] {
        let hc = FakeHc::new(world);
        let r = run(cli, &hc);
        assert_eq!(
            r,
            Report {
                status: Status::Ready,
                address: Some("t12".to_owned()),
                cli,
                trust_approved: true,
                agent: Some(agent.to_owned()),
                agent_state: Some("working".to_owned()),
                screen: String::new(),
            },
            "{}",
            cli.name()
        );
        assert_eq!(hc.sent(), sent, "{}", cli.name());
        assert!(hc.ms() < 6_000, "{}: {} ms", cli.name(), hc.ms());
    }
}

/// 信頼の確認が見えてから 1 秒は、同じに読めるかを見る。その間に消えたら、何も送らない。
#[test]
fn looks_at_the_prompt_for_a_second_before_answering() {
    let hc = FakeHc::new(agy_world);
    run(Agy, &hc);
    // agy_world の信頼の確認は 600 ms から
    assert!(
        hc.first("enter").unwrap() >= 1_600,
        "{:?}",
        hc.first("enter")
    );

    let hc = FakeHc::new(|m| {
        vec![if m.ms < 900 {
            Term::blocked("antigravity", "permission", s::AGY_TRUST)
        } else {
            Term::agent("antigravity", "working", s::AGY_WORKING)
        }]
    });
    let r = run(Agy, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::Ready, false));
    assert!(hc.sent().is_empty());
}

/// 人が先に答えたら Enter を送らない。答えた後の画面には、描き替わるまで確認の字が残りうる。いつ答えても、行き違うのは `hc` 1 回分の
/// 間 (最後に見てから Enter が届くまで) だけ。
#[test]
fn never_answers_a_prompt_that_was_already_answered() {
    let mut crossed = Vec::new();
    for answered_at in (5..3_000).step_by(5) {
        let hc = FakeHc::new(move |m| {
            vec![if m.ms < answered_at {
                Term::blocked("antigravity", "permission", s::AGY_TRUST)
            } else if m.ms < answered_at + 1_500 {
                // 何も報せず、字だけが残っている
                Term::silent("agy", s::AGY_TRUST)
            } else {
                Term::agent("antigravity", "working", s::AGY_WORKING)
            }]
        });
        let r = run(Agy, &hc);
        assert_eq!(r.status, Status::Ready, "{answered_at} ms に答えた");
        if hc.first("enter").is_some_and(|at| at >= answered_at) {
            crossed.push(answered_at);
        }
    }
    assert!(crossed.len() <= 1, "{crossed:?}");
}

/// Enter が断られたら (押す前に端末が終わった)、承認したことにしない。
#[test]
fn a_refused_enter_is_not_an_approval() {
    let mut hc = FakeHc::new(|_| vec![Term::blocked("antigravity", "permission", s::AGY_TRUST)]);
    hc.refused = Some("enter");
    let r = run(Agy, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::OtherPrompt, false));
    assert!(hc.sent().is_empty());
}

/// `down` が画面に効かなければ、No を選んだままの Enter を押さない。
#[test]
fn never_presses_enter_before_the_cursor_is_seen_on_yes() {
    let hc = FakeHc::new(|_| {
        vec![Term::blocked(
            "claude-code",
            "permission",
            s::CLAUDE_REPOSITORY,
        )]
    });
    let r = run(Claude, &hc);
    assert_eq!(r.status, Status::OtherPrompt);
    assert!(!r.trust_approved);
    assert!(r.screen.contains("Yes, I trust this repository"), "{r:?}");
    assert_eq!(hc.sent(), [["down"]]);
}

/// `down` を押した後に人が答えて画面が替わったら、Enter を押さずに見守る。
#[test]
fn leaves_the_prompt_alone_when_someone_else_answers_it() {
    let hc = FakeHc::new(|m| {
        vec![match m.since("down") {
            None => Term::blocked("claude-code", "permission", s::CLAUDE_REPOSITORY),
            Some(_) => Term::agent("claude-code", "working", s::CLAUDE_WORKING),
        }]
    });
    let r = run(Claude, &hc);
    assert_eq!(r.status, Status::Ready);
    assert!(!r.trust_approved);
    assert_eq!(hc.sent(), [["down"]]);
}

/// 承認しても信頼の確認が消えなければ、押し直さずに時間切れまで待つ。
#[test]
fn does_not_press_again_when_the_prompt_stays() {
    let hc = FakeHc::new(|_| vec![Term::blocked("antigravity", "permission", s::AGY_TRUST)]);
    let r = run(Agy, &hc);
    assert_eq!(r.status, Status::Timeout);
    assert!(r.trust_approved);
    assert_eq!(r.agent_state.as_deref(), Some("blocked"));
    assert!(r.screen.contains("Do you trust the contents"), "{r:?}");
    assert_eq!(hc.sent(), [["enter"]]);
}

/// 信頼の確認でない確認の画面・位置の決まらない信頼の確認には、キーを送らず、すぐに画面を返す。
#[test]
fn never_sends_keys_to_other_prompts() {
    let unclear = s::AGY_TRUST.replace("> Yes, I trust", "  Yes, I trust");
    for (what, cli, term, on_screen) in [
        (
            "agy のログイン",
            Agy,
            Term::blocked("antigravity", "auth", s::AGY_SIGN_IN),
            "Continue with Google",
        ),
        (
            "claude の bypass permissions だけの注意書き",
            Claude,
            Term::blocked("claude-code", "permission", s::CLAUDE_BYPASS_ONLY),
            "Yes, I accept",
        ),
        (
            "claude の道具の許可",
            Claude,
            Term::blocked("claude-code", "permission", s::CLAUDE_PERMISSION),
            "Do you want to proceed?",
        ),
        (
            "claude の未ログイン",
            Claude,
            Term::blocked("claude-code", "auth", s::CLAUDE_NOT_LOGGED_IN),
            "Please run /login",
        ),
        (
            "codex の hook の見直し",
            Codex,
            Term::codex_record("startup/hooks", s::CODEX_HOOKS),
            "Trust all and continue",
        ),
        (
            "codex の制限つき",
            Codex,
            Term::codex_record("startup/trust", s::CODEX_RESTRICTED),
            "Open restricted",
        ),
        (
            "カーソルの見えない信頼の確認",
            Agy,
            Term::blocked("antigravity", "permission", &unclear),
            "Yes, I trust this folder",
        ),
        (
            "状態を報告しない版の、カーソルの見えない信頼の確認",
            Agy,
            Term::new("agy", &unclear),
            "Yes, I trust this folder",
        ),
        (
            "認証を求めていると報告している画面",
            Agy,
            Term::blocked("antigravity", "auth", s::AGY_TRUST),
            "Yes, I trust this folder",
        ),
        (
            "頼んだのと別のエージェントの信頼の確認",
            Agy,
            Term::blocked("claude-code", "permission", s::CLAUDE_FOLDER),
            "Yes, I trust this folder",
        ),
    ] {
        let hc = FakeHc::new(move |_| vec![term.clone()]);
        let r = run(cli, &hc);
        assert_eq!(r.status, Status::OtherPrompt, "{what}");
        assert_eq!(hc.sent(), Vec::<Vec<String>>::new(), "{what}");
        assert!(!r.trust_approved, "{what}");
        assert!(r.screen.contains(on_screen), "{what}: {}", r.screen);
        assert!(hc.ms() < 3_000, "{what}: {} ms", hc.ms());
    }
}

/// 状態を一度も報告しない版でも、信頼の確認と読み切れれば承認する。ただし、前面が shell なら、エージェントはもう居ない。
#[test]
fn approves_for_versions_that_never_report_their_state() {
    let hc = FakeHc::new(|_| vec![Term::new("fish", s::AGY_TRUST).front("fish")]);
    let r = run(Agy, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::Timeout, false));
    assert!(hc.sent().is_empty());

    let hc = FakeHc::new(|m| {
        vec![match m.since("enter") {
            None => Term::new("codex", s::CODEX_DIRECTORY),
            Some(_) => Term::agent("codex", "working", s::CODEX_WORKING),
        }]
    });
    let r = run(Codex, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::Ready, true));
    assert_eq!(hc.sent(), [["enter"]]);
}

/// 信頼を通った後に別の確認が出たら (codex の hook の見直し)、間の空白を ready とみず、そこには答えない。
#[test]
fn stops_at_a_prompt_that_follows_the_trust_prompt() {
    let hc = FakeHc::new(|m| {
        vec![match m.since("enter") {
            None => Term::codex_record("startup/trust", s::CODEX_FOLDER),
            Some(0..1_200) => Term::silent("codex", s::CODEX_SPLASH),
            Some(_) => Term::codex_record("startup/hooks", s::CODEX_HOOKS),
        }]
    });
    let r = run(Codex, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::OtherPrompt, true));
    assert_eq!(r.agent.as_deref(), Some("codex"));
    assert_eq!(r.agent_state.as_deref(), Some("blocked"));
    assert!(r.screen.contains("Hooks need review"), "{r:?}");
    assert_eq!(hc.sent(), [["enter"]]);
}

/// 答えを待っているのに `blocked` を報せない確認 (信頼を通った後の、claude の bypass permissions の注意書き) も、時間切れを待たずに
/// 返す。初めに選んでいるのは No なので、Enter を押せば終わってしまう。
#[test]
fn stops_at_a_dialog_the_agent_does_not_report() {
    let hc = FakeHc::new(|m| {
        vec![match m.since("enter") {
            Some(0..300) => Term::silent("claude", ""),
            Some(_) => Term::silent("claude", s::CLAUDE_BYPASS_ONLY),
            None => return claude_world(m),
        }]
    });
    let r = run(Claude, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::OtherPrompt, true));
    assert_eq!(r.agent.as_deref(), Some("claude-code"));
    assert_eq!(r.agent_state, None);
    assert!(r.screen.contains("Yes, I accept"), "{r:?}");
    assert_eq!(hc.sent(), [["down"], ["enter"]]);
    assert!(hc.ms() < 6_000, "{} ms", hc.ms());

    // idle と報せていても、確認が出ている間は動き出したとみない
    let hc = FakeHc::new(|_| vec![Term::agent("claude-code", "idle", s::CLAUDE_BYPASS_ONLY)]);
    assert_eq!(run(Claude, &hc).status, Status::OtherPrompt);
    assert!(hc.sent().is_empty());
}

/// 一瞬だけの working (直後にログインの確認で止まる) を ready とみない。
#[test]
fn a_flash_of_working_is_not_ready() {
    let hc = FakeHc::new(|m| {
        vec![if m.ms < 400 {
            Term::agent("claude-code", "working", s::CLAUDE_WORKING)
        } else {
            Term::blocked("claude-code", "auth", s::CLAUDE_NOT_LOGGED_IN)
        }]
    });
    let r = run(Claude, &hc);
    assert_eq!(r.status, Status::OtherPrompt);
    assert!(hc.sent().is_empty());

    // 前に idle が見えていても、working の 1 回は 1 回
    for (idle, working) in [(400, 800), (900, 1_300), (900, 1_500)] {
        let hc = FakeHc::new(move |m| {
            vec![if m.ms < idle {
                Term::agent("claude-code", "idle", s::CLAUDE_WORKING)
            } else if m.ms < working {
                Term::agent("claude-code", "working", s::CLAUDE_WORKING)
            } else {
                Term::blocked("claude-code", "auth", s::CLAUDE_NOT_LOGGED_IN)
            }]
        });
        assert_eq!(run(Claude, &hc).status, Status::OtherPrompt, "{working}");
    }
}

/// 確認の画面を描き終える前の一瞬 (blocked なのに画面が空・途中) で、知らない確認と決めない。
#[test]
fn waits_for_the_prompt_to_be_drawn() {
    let hc = FakeHc::new(|m| {
        vec![match m.since("enter") {
            None if m.ms < 1_500 => Term::blocked("antigravity", "permission", "\n\n"),
            None if m.ms < 1_900 => {
                Term::blocked("antigravity", "permission", "Accessing workspace:\n")
            }
            None => Term::blocked("antigravity", "permission", s::AGY_TRUST),
            Some(_) => Term::agent("antigravity", "working", s::AGY_WORKING),
        }]
    });
    let r = run(Agy, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::Ready, true));
    assert_eq!(hc.sent(), [["enter"]]);
}

#[test]
fn is_ready_without_keys_when_no_trust_prompt_appears() {
    for (cli, app, screen) in [
        // 答え終わった信頼の確認が上に残っていても、動いている端末には押さない
        (Agy, "antigravity", s::AGY_WORKING),
        (Claude, "claude-code", s::CLAUDE_WORKING),
        (Codex, "codex", s::CODEX_WORKING),
    ] {
        let hc = FakeHc::new(move |_| vec![Term::agent(app, "working", screen)]);
        let r = run(cli, &hc);
        assert_eq!((r.status, r.trust_approved), (Status::Ready, false));
        assert_eq!(r.agent.as_deref(), Some(app));
        assert_eq!(r.agent_state.as_deref(), Some("working"));
        assert!(hc.sent().is_empty());
        assert!(hc.ms() < 1_500, "{} ms", hc.ms());
    }
}

/// idle・done は、起動の途中で一瞬だけ見えることがあるので、working より長く続いてから ready とみる。
#[test]
fn a_settled_idle_agent_is_ready_too() {
    for state in ["idle", "done"] {
        let hc = FakeHc::new(move |_| vec![Term::agent("antigravity", state, "> \n")]);
        let r = run(Agy, &hc);
        assert_eq!(r.status, Status::Ready, "{state}");
        assert_eq!(r.agent_state.as_deref(), Some(state));
        assert!((1_500..4_000).contains(&hc.ms()), "{} ms", hc.ms());
    }
    // 途中の idle の後に確認が出たら、そちらを採る
    let hc = FakeHc::new(|m| {
        vec![if m.ms < 900 {
            Term::agent("codex", "idle", s::CODEX_SPLASH)
        } else {
            Term::codex_record("startup/hooks", s::CODEX_HOOKS)
        }]
    });
    assert_eq!(run(Codex, &hc).status, Status::OtherPrompt);
}

/// エラーで止まったエージェント・頼んだのと別のエージェントは、動き出したとみない。
#[test]
fn an_agent_in_error_or_another_agent_is_not_ready() {
    let hc = FakeHc::new(|_| vec![Term::agent("claude-code", "error", "API Error\n")]);
    let r = run(Claude, &hc);
    assert_eq!(r.status, Status::Timeout);
    assert_eq!(r.agent_state.as_deref(), Some("error"));
    assert_eq!(r.screen, "API Error");

    let hc = FakeHc::new(|_| vec![Term::agent("claude-code", "working", s::CLAUDE_WORKING)]);
    let r = run(Agy, &hc);
    assert_eq!(r.status, Status::Timeout);
    assert_eq!(r.agent.as_deref(), Some("claude-code"));
}

#[test]
fn times_out_when_nothing_appears_or_the_agent_never_starts() {
    let hc = FakeHc::new(|_| vec![Term::new("fish", "").cwd("/home/u/other").at("t3")]);
    let r = wait(
        &Options {
            timeout: Duration::from_secs(3),
            ..options(Agy)
        },
        &hc,
    )
    .unwrap();
    assert_eq!(
        r,
        Report {
            status: Status::Timeout,
            address: None,
            cli: Agy,
            trust_approved: false,
            agent: None,
            agent_state: None,
            screen: String::new(),
        }
    );
    assert!((3_000..3_600).contains(&hc.ms()), "{} ms", hc.ms());

    let hc = FakeHc::new(|_| vec![Term::new("agent-selector", s::MISE_TRUST)]);
    let r = run(Agy, &hc);
    assert_eq!(r.status, Status::Timeout);
    assert_eq!(r.address.as_deref(), Some("t12"));
    assert_eq!(r.agent.as_deref(), Some("agent-selector"));
    assert_eq!(r.agent_state, None);
    assert!(r.screen.starts_with("mise config files"), "{r:?}");
    assert!(hc.sent().is_empty());
}

/// 後から現れた端末も、残りの時間の中で待つ。
#[test]
fn waits_for_the_terminal_to_appear() {
    let hc = FakeHc::new(|m| {
        if m.ms < 5_000 {
            return Vec::new();
        }
        agy_world(m)
    });
    let r = run(Agy, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::Ready, true));
}

#[test]
fn reports_exited_when_the_terminal_or_the_agent_ends() {
    // 端末が終わって一覧から消えた
    let hc = FakeHc::new(|m| {
        let t = Term::agent("antigravity", "idle", "ログインの期限が切れています\n");
        vec![if m.ms < 700 { t } else { t.finished() }]
    });
    let r = run(Agy, &hc);
    assert_eq!(r.status, Status::Exited);
    assert_eq!(r.address.as_deref(), Some("t12"));
    assert_eq!(r.agent.as_deref(), Some("antigravity"));
    assert_eq!(r.agent_state, None);
    assert_eq!(r.screen, "ログインの期限が切れています");
    assert!(hc.ms() < 3_000, "{} ms", hc.ms());

    // 終わった端末が hc から消えた (hc run --rm の形)
    let hc = FakeHc::new(|m| {
        if m.ms < 700 {
            vec![Term::agent("antigravity", "idle", "x\n")]
        } else {
            Vec::new()
        }
    });
    assert_eq!(run(Agy, &hc).status, Status::Exited);

    // エージェントだけが終わり、端末には shell が残った。根の shell に戻ったときは reported が true のままで、hc が落ちた端末を
    // shell に替えたときは false に戻る。画面には、終わる前の確認の字が残りうる
    for shell in [
        Term::silent("fish", "~/h> \n").front("fish"),
        Term::new("fish", "~/h> \n"),
        Term::silent("fish", &format!("{}~/h> \n", s::AGY_TRUST)).front("fish"),
    ] {
        let hc = FakeHc::new(move |m| {
            vec![if m.ms < 700 {
                Term::blocked("antigravity", "permission", s::AGY_TRUST).front("agy")
            } else {
                shell.clone()
            }]
        });
        let r = run(Agy, &hc);
        assert_eq!((r.status, r.trust_approved), (Status::Exited, false));
        assert!(r.screen.ends_with("~/h>"), "{r:?}");
        assert!(hc.sent().is_empty());
        assert!(hc.ms() < 3_000, "{} ms", hc.ms());
    }

    // 承認の Enter を押す前に終わった
    let hc = FakeHc::new(|m| {
        let t = Term::blocked("claude-code", "permission", s::CLAUDE_REPOSITORY);
        vec![if m.since("down").is_none() {
            t
        } else {
            t.finished()
        }]
    });
    let r = run(Claude, &hc);
    assert_eq!((r.status, r.trust_approved), (Status::Exited, false));
    assert_eq!(hc.sent(), [["down"]]);
}

/// 見る前に終わっていた端末 (起動のコマンドがすぐ落ちた) は、時間切れのときに一覧の全部から探して、その画面を返す。
#[test]
fn finds_a_terminal_that_ended_before_it_was_seen() {
    let hc = FakeHc::new(|_| {
        vec![
            Term::new("sh", "古い端末\n").at("t9").finished(),
            Term::new("agent-selector", "agent-selector: agy が見つかりません\n").finished(),
        ]
    });
    let r = run(Agy, &hc);
    assert_eq!(r.status, Status::Exited);
    assert_eq!(r.address.as_deref(), Some("t12"));
    assert_eq!(r.screen, "agent-selector: agy が見つかりません");
}

#[test]
fn picks_the_local_terminal_of_the_requested_agent() {
    let working = || Term::agent("antigravity", "working", s::AGY_WORKING);
    // このマシンの端末が先。別のマシンの端末は、それしか無いときに使う
    let hc = FakeHc::new(move |_| {
        vec![
            working().at("t5").cwd("/home/u/other"),
            working().at("t12"),
            working().at("pc-2/t7"),
        ]
    });
    assert_eq!(run(Agy, &hc).address.as_deref(), Some("t12"));
    let hc = FakeHc::new(move |_| vec![working().at("pc-2/t7")]);
    assert_eq!(run(Agy, &hc).address.as_deref(), Some("pc-2/t7"));

    // 同じフォルダに shell だけの端末があっても、頼んだエージェントの端末を選ぶ
    for shell_first in [true, false] {
        let hc = FakeHc::new(move |m| {
            let shell = Term::new("fish", "~/h> \n").at("t20");
            let agent = agy_world(m);
            if shell_first {
                [vec![shell], agent].concat()
            } else {
                [agent, vec![shell]].concat()
            }
        });
        let r = run(Agy, &hc);
        assert_eq!((r.status, r.trust_approved), (Status::Ready, true));
        assert_eq!(r.address.as_deref(), Some("t12"));
        assert_eq!(hc.sent.borrow()[0].0, "t12");
    }
}

/// 先に見つけた shell の端末が閉じても、後から現れるエージェントの端末を待つ。
#[test]
fn a_closed_shell_terminal_does_not_end_the_wait() {
    let hc = FakeHc::new(|m| match m.ms {
        0..600 => vec![Term::new("fish", "~/h> \n").at("t11")],
        600..1_300 => Vec::new(),
        _ => vec![Term::agent("antigravity", "working", s::AGY_WORKING)],
    });
    let r = run(Agy, &hc);
    assert_eq!(r.status, Status::Ready);
    assert_eq!(r.address.as_deref(), Some("t12"));
}

/// Windows のパスは、`\` と `/`・大文字小文字・末尾の区切りの違いを同じとみる。
#[test]
fn matches_windows_paths() {
    let cwd = r"C:\Users\U\.herdr\worktrees\h\hc-calm-cedar-0a1b";
    for dir in [
        cwd,
        "C:/Users/U/.herdr/worktrees/h/hc-calm-cedar-0a1b",
        r"c:\users\u\.herdr\worktrees\h\hc-calm-cedar-0a1b\",
        "C:/Users/u/.herdr/worktrees/h/hc-calm-cedar-0a1b//",
        r"\\?\C:\Users\U\.herdr\worktrees\h\hc-calm-cedar-0a1b",
    ] {
        let hc = FakeHc::new(move |_| {
            vec![
                Term::agent("antigravity", "working", "x\n")
                    .at("t1")
                    .cwd(r"C:\Users\U\.herdr\worktrees\h\hc-calm-cedar-0a1b-2"),
                Term::agent("antigravity", "working", "x\n").cwd(cwd),
            ]
        });
        let opts = Options {
            dir: dir.to_owned(),
            ..options(Agy)
        };
        let r = wait(&opts, &hc).unwrap();
        assert_eq!(r.address.as_deref(), Some("t12"), "{dir}");
    }
    // Linux のパスは大文字小文字を区別する (末尾の区切りだけ見ない)
    let hc = FakeHc::new(|_| vec![Term::agent("antigravity", "working", "x\n")]);
    let at = |dir: String| Options {
        dir,
        timeout: Duration::from_secs(2),
        ..options(Agy)
    };
    assert_eq!(
        wait(&at(format!("{DIR}/")), &hc).unwrap().status,
        Status::Ready
    );
    if !cfg!(windows) {
        assert_eq!(
            wait(&at(DIR.to_uppercase()), &hc).unwrap().status,
            Status::Timeout
        );
    }
}

#[test]
fn fails_when_hc_is_missing_or_breaks() {
    let mut hc = FakeHc::new(|_| Vec::new());
    hc.installed = false;
    let e = wait(&options(Agy), &hc).unwrap_err();
    assert_eq!(e.code(), FAILURE);
    assert!(e.message().contains("hc が見つかりません"), "{e}");

    for sub in ["ls", "get", "read", "keys"] {
        let hc = FakeHc::new(agy_world).broken(sub);
        let e = wait(&options(Agy), &hc).unwrap_err();
        assert_eq!(e.code(), FAILURE, "{sub}");
        assert!(
            e.message().contains(&format!("hc {sub}"))
                && e.message().contains("core is restarting"),
            "{e}"
        );
    }
}

fn report() -> Report {
    Report {
        status: Status::OtherPrompt,
        address: Some("t12".to_owned()),
        cli: Codex,
        trust_approved: true,
        agent: Some("codex".to_owned()),
        agent_state: Some("blocked".to_owned()),
        screen: "› 1. Review hooks\n\"引用\"".to_owned(),
    }
}

/// 1 行の JSON。ASCII だけにし、shell の文字コードが違っても壊れないようにする。
#[test]
fn json_is_one_ascii_line_in_the_agreed_shape() {
    let line = report().to_json_line();
    assert_eq!(
        line,
        concat!(
            r#"{"status":"other_prompt","address":"t12","cli":"codex","trust_approved":true,"#,
            r#""agent":"codex","agent_state":"blocked","#,
            r#""screen":"\u203a 1. Review hooks\n\"\u5f15\u7528\""}"#
        )
    );
    assert!(line.is_ascii() && !line.contains('\n'));
    let back: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(back["screen"], "› 1. Review hooks\n\"引用\"");

    for (status, name) in [
        (Status::Ready, "ready"),
        (Status::OtherPrompt, "other_prompt"),
        (Status::Timeout, "timeout"),
        (Status::Exited, "exited"),
    ] {
        let line = Report {
            status,
            address: None,
            agent: None,
            agent_state: None,
            screen: String::new(),
            ..report()
        }
        .to_json_line();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["status"], name);
        for key in ["address", "agent", "agent_state"] {
            assert!(v.as_object().unwrap().contains_key(key) && v[key].is_null());
        }
        assert_eq!(v["screen"], "");
    }
}

/// 人が読む形。止まったときは、わけと画面を出す。
#[test]
fn text_tells_what_happened_and_what_to_do() {
    let text = report().to_text();
    for part in [
        "t12",
        "codex",
        "blocked",
        "信頼の確認: 自動で承認した",
        "この画面には答えていない",
        "     | › 1. Review hooks",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let ready = Report {
        status: Status::Ready,
        trust_approved: false,
        agent_state: Some("working".to_owned()),
        screen: String::new(),
        ..report()
    }
    .to_text();
    assert!(ready.starts_with("動き出した: t12"), "{ready}");
    assert!(
        ready.contains("信頼の確認: 自動では答えていない"),
        "{ready}"
    );
    assert!(!ready.contains("画面:"), "{ready}");
    let lost = Report {
        status: Status::Timeout,
        address: None,
        trust_approved: false,
        agent: None,
        agent_state: None,
        screen: String::new(),
        ..report()
    }
    .to_text();
    assert!(lost.contains("端末が見つからない"), "{lost}");
}

/// 画面の抜粋は末尾だけにし、空の行と行末の空白を詰める。
#[test]
fn the_screen_snippet_is_the_tail_without_blank_runs() {
    let long: String = (1..=80).map(|i| format!("{i} 行目   \n\n\n")).collect();
    let hc = FakeHc::new(move |_| vec![Term::new("agy", &long)]);
    let r = run(Agy, &hc);
    let rows: Vec<&str> = r.screen.lines().collect();
    assert_eq!(rows.last(), Some(&"80 行目"));
    assert!(rows.len() <= 30, "{}", rows.len());
    assert!(!r.screen.contains("\n\n\n"), "{}", r.screen);

    let wide = format!("{}\n終わり\n", "あ".repeat(20_000));
    let hc = FakeHc::new(move |_| vec![Term::new("agy", &wide)]);
    let r = run(Agy, &hc);
    assert!(r.screen.chars().count() <= 2_001, "{}", r.screen.len());
    assert!(r.screen.ends_with("終わり"));
}
