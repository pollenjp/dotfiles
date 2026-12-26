//! `child_watch` の単体テスト。
//!
//! ## 確かめること
//!
//! - `ledger`: `pjp_hc_child::ledger::Ledger` で書き出した TSV と `sanitize_key`・`terminal_key` が
//!   `child_watch::ledger` と完全に一致する
//! - `stop`: 非ハブ・Orca ハブ・subagent・`USER_CANCELED`・`/exit`・`HC_TERMINAL_ID` 無し・`pjp.role=child`・
//!   控え空/不在・ロック保持中では裏プロセスを起動せず、常に `{"decision":"allow"}` を返す
//! - `stop`: `~/h` ハブに未片付けの `live` 子がありロックが空いていれば `child-watch watch` を切り離し起動する
//! - `watch`: `working` → `done`/`idle`/`blocked`/`error`/`ended`、監視開始時既存の `done`/`blocked`/`ended`、
//!   開始時既存 `idle` の非誤通知、同一 `turn` の `done → idle` 非重複、`working` 復帰後の再通知、
//!   `turn` 進行検知、一時的 `hc get` エラーの非誤認、ハブ `working`/入力途中での待機、複数子集約通知、
//!   送信後プロンプト残存時の Enter 追撃、`HC_TERMINAL_ID` 除去、ロック重複排除、`adopt` 追従、
//!   ハブ消滅終了・タイムアウト終了・全子完了後自動終了

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use pjp_core::lock;
use pjp_core::process::{Cmd, Output};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};

struct TempDir(PathBuf);

static TMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

impl TempDir {
    fn new(name: &str) -> Self {
        let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pjp-hc-hub-cw-{}-{n}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

use super::ledger::{self, ChildRow};
use super::watch::{self, Options, WatchEnv, WatchOutcome};
use super::{
    ALLOW_JSON, Agent, Context, WATCH_STATE_SUBDIR, is_hc_hub_path, lock_path, state_path, stop,
    stop_for_agent,
};
use crate::compact_guard::Spawner;
use crate::compact_guard::dispatch::{prompt_holds_text, screen_is_idle_candidate};

struct RecordingSpawner {
    cmds: Mutex<Vec<Cmd>>,
}

impl RecordingSpawner {
    fn new() -> Self {
        Self {
            cmds: Mutex::new(Vec::new()),
        }
    }

    fn take(&self) -> Vec<Cmd> {
        std::mem::take(&mut *self.cmds.lock().unwrap())
    }
}

impl Spawner for RecordingSpawner {
    fn spawn(&self, cmd: &Cmd) -> bool {
        self.cmds.lock().unwrap().push(cmd.clone());
        true
    }
}

type RunHandler = Box<dyn Fn(&Cmd) -> Option<Output> + Send + Sync>;

struct FakeWatchEnv {
    has_hc: bool,
    now_ms: Mutex<u64>,
    sleeps: Mutex<Vec<Duration>>,
    calls: Mutex<Vec<Cmd>>,
    handler: RunHandler,
}

impl FakeWatchEnv {
    fn new(handler: impl Fn(&Cmd) -> Option<Output> + Send + Sync + 'static) -> Self {
        Self {
            has_hc: true,
            now_ms: Mutex::new(0),
            sleeps: Mutex::new(Vec::new()),
            calls: Mutex::new(Vec::new()),
            handler: Box::new(handler),
        }
    }

    fn without_hc() -> Self {
        Self {
            has_hc: false,
            ..Self::new(|_| None)
        }
    }

    fn calls(&self) -> Vec<Cmd> {
        self.calls.lock().unwrap().clone()
    }
}

impl WatchEnv for FakeWatchEnv {
    fn which(&self, name: &str) -> Option<PathBuf> {
        (self.has_hc && name == "hc").then(|| PathBuf::from("/fake/hc"))
    }

    fn run(&self, cmd: &Cmd) -> Option<Output> {
        self.calls.lock().unwrap().push(cmd.clone());
        (self.handler)(cmd)
    }

    fn sleep(&self, d: Duration) {
        self.sleeps.lock().unwrap().push(d);
        let mut now = self.now_ms.lock().unwrap();
        *now = now.saturating_add(u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    }

    fn now_ms(&self) -> u64 {
        *self.now_ms.lock().unwrap()
    }
}

fn ok_out(stdout: &str) -> Output {
    Output {
        code: Some(0),
        stdout: stdout.to_owned(),
        stderr: String::new(),
        timed_out: false,
    }
}

fn err_out(code: i32, stderr: &str) -> Output {
    Output {
        code: Some(code),
        stdout: String::new(),
        stderr: stderr.to_owned(),
        timed_out: false,
    }
}

fn hub_json(state: &str, status_state: Option<&str>, ticket: Option<&str>) -> String {
    let mut labels = serde_json::Map::new();
    labels.insert("pjp.role".to_owned(), json!("hub"));
    if let Some(t) = ticket {
        labels.insert("pjp.ticket".to_owned(), json!(t));
    }
    let status = status_state.map_or(Value::Null, |s| json!({"app": "antigravity", "state": s}));
    json!({
        "address": "t8",
        "state": state,
        "status": status,
        "labels": Value::Object(labels),
        "turn": 0
    })
    .to_string()
}

fn child_json(
    addr: &str,
    name: &str,
    letter: &str,
    state: &str,
    status_state: Option<&str>,
    turn: u64,
    ticket: Option<&str>,
) -> String {
    let mut labels = serde_json::Map::new();
    labels.insert("pjp.role".to_owned(), json!("child"));
    labels.insert("pjp.letter".to_owned(), json!(letter));
    if let Some(t) = ticket {
        labels.insert("pjp.ticket".to_owned(), json!(t));
    }
    let status = status_state.map_or(Value::Null, |s| json!({"app": "antigravity", "state": s}));
    json!({
        "address": addr,
        "name": name,
        "state": state,
        "status": status,
        "reported": status_state.is_some(),
        "labels": Value::Object(labels),
        "turn": turn
    })
    .to_string()
}

const IDLE_SCREEN: &str = "────────────────────\n> \n────────────────────\n● Auto · 80% left\n";
const TYPING_SCREEN: &str = "────────────────────\n> 書きかけのメッセージ\n────────────────────\n";

fn write_tsv(path: &Path, rows: &[(&str, &str, &str, &str)]) {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    let mut text = String::from(
        "# letter\tstate\tterminal\tname\tmachine\trepo\tcheckout\tworktree\tbranch\tbase\tspace\ttab\tcreated\tupdated\teffort\tpacks\tchrome\taccount\tspace_name\tcli\tmail\tmodel\n",
    );
    for (letter, state, terminal, name) in rows {
        text.push_str(&format!(
            "{letter}\t{state}\t{terminal}\t{name}\thost-a\torg/repo\t\t\t\t\t\t\t\t\t\t\t\t\t\tagy\t\t\n"
        ));
    }
    std::fs::write(path, text).unwrap();
}

fn cmd_args(cmd: &Cmd) -> Vec<String> {
    cmd.get_args()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn send_messages(calls: &[Cmd]) -> Vec<String> {
    calls
        .iter()
        .filter_map(|c| {
            let a = cmd_args(c);
            if a.first().map(String::as_str) == Some("send") {
                a.last().cloned()
            } else {
                None
            }
        })
        .collect()
}

fn base_ctx(tmp: &TempDir) -> Context {
    Context {
        home: Some(tmp.path().join("home")),
        state_dir: Some(tmp.path().join("state")),
        git: None,
        hc_terminal_id: Some("t8".to_owned()),
        windows: false,
        self_exe: Some(PathBuf::from("/bin/pjp-hub")),
        cwd: None,
    }
}

fn stop_payload(cwd: &Path) -> Vec<u8> {
    json!({
        "hookEventName": "Stop",
        "conversationId": "conv-1",
        "rootConversationId": "conv-1",
        "cwd": cwd.to_string_lossy(),
        "lastUserInput": "続けて",
        "terminationReason": "END_TURN"
    })
    .to_string()
    .into_bytes()
}

#[test]
fn ledger_matches_pjp_hc_child_format_and_keys() {
    let t = TempDir::new("cw-ledger-parity");
    let child_ledger = pjp_hc_child::ledger::Ledger::open(t.path(), "ABC-42").unwrap();
    let a = child_ledger
        .reserve(|_| pjp_hc_child::ledger::Row {
            state: pjp_hc_child::ledger::state::LIVE.into(),
            terminal: "host-a/t11".into(),
            name: "work-a".into(),
            repo: "example/app".into(),
            cli: "agy".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(a.letter, "A");
    child_ledger
        .reserve(|_| pjp_hc_child::ledger::Row {
            state: pjp_hc_child::ledger::state::CLEANED.into(),
            terminal: "host-a/t12".into(),
            name: "work-b".into(),
            ..Default::default()
        })
        .unwrap();

    let rows = ledger::read_rows(child_ledger.path());
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0],
        ChildRow {
            letter: "A".into(),
            state: "live".into(),
            terminal: "host-a/t11".into(),
            name: "work-a".into(),
            repo: "example/app".into(),
            cli: "agy".into(),
        }
    );
    assert!(rows[0].is_live());
    assert!(!rows[1].is_live());

    for sample in ["ABC-1", "t-host-a/t8", "a:b/c d", "x.y_z"] {
        assert_eq!(
            ledger::sanitize_key(sample),
            pjp_hc_child::ledger::sanitize_key(sample)
        );
    }
    assert_eq!(
        ledger::terminal_key("t8"),
        pjp_hc_child::ledger::terminal_key("t8")
    );
}

#[test]
fn is_hc_hub_path_accepts_only_hc_hub_and_rejects_orca() {
    let home = Path::new("/home/alice");
    assert!(is_hc_hub_path("/home/alice/h", Some(home), false));
    assert!(is_hc_hub_path(
        "/home/alice/.herdr/worktrees/h/topic-1",
        Some(home),
        false
    ));
    assert!(!is_hc_hub_path("/home/alice/o", Some(home), false));
    assert!(!is_hc_hub_path(
        "/home/alice/orca/workspaces/o/topic-1",
        Some(home),
        false
    ));
    assert!(!is_hc_hub_path("/home/alice/src/repo", Some(home), false));

    let win_home = Path::new(r"C:\Users\alice");
    assert!(is_hc_hub_path(r"C:\Users\alice\h", Some(win_home), true));
    assert!(is_hc_hub_path(
        r"C:\Users\alice\.herdr\worktrees\h\work-1",
        Some(win_home),
        true
    ));
    assert!(!is_hc_hub_path(r"C:\Users\alice\o", Some(win_home), true));
}

#[test]
fn stop_spawns_watch_when_hub_has_live_child() {
    let t = TempDir::new("cw-stop-spawn");
    let ctx = base_ctx(&t);
    let hub_cwd = t.path().join("home").join(".herdr/worktrees/h/topic");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);

    let env = FakeWatchEnv::new(|cmd| {
        let a = cmd_args(cmd);
        if a.starts_with(&["get".into(), "t8".into()]) {
            return Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))));
        }
        None
    });
    let spawner = RecordingSpawner::new();

    let out = stop(&stop_payload(&hub_cwd), &ctx, &env, &spawner);
    assert_eq!(out, ALLOW_JSON);
    let spawned = spawner.take();
    assert_eq!(spawned.len(), 1);
    let args = cmd_args(&spawned[0]);
    assert_eq!(args[0], "child-watch");
    assert_eq!(args[1], "watch");
    assert_eq!(args[2], "--hub");
    assert_eq!(args[3], "t8");
    assert_eq!(args[4], "--children-file");
    assert_eq!(PathBuf::from(&args[5]), tsv);
    assert_eq!(args[6], "--state-dir");
    assert_eq!(
        PathBuf::from(&args[7]),
        t.path().join("state").join(WATCH_STATE_SUBDIR)
    );
}

#[test]
fn stop_skips_when_locked_without_calling_hc() {
    let t = TempDir::new("cw-stop-locked");
    let ctx = base_ctx(&t);
    let hub_cwd = t.path().join("home/h");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);

    let watch_dir = t.path().join("state").join(WATCH_STATE_SUBDIR);
    let _held = lock::lock_exclusive(&lock_path(&watch_dir, "t8")).unwrap();

    let env = FakeWatchEnv::new(|_| Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100")))));
    let spawner = RecordingSpawner::new();

    let out = stop(&stop_payload(&hub_cwd), &ctx, &env, &spawner);
    assert_eq!(out, ALLOW_JSON);
    assert!(spawner.take().is_empty());
    assert!(
        env.calls().is_empty(),
        "ロック保持中は hc get を呼ばずに即戻るべき"
    );
}

#[test]
fn stop_skips_for_guards_and_non_hub_cases() {
    let t = TempDir::new("cw-stop-skips");
    let hub_cwd = t.path().join("home/h");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);

    let env = FakeWatchEnv::new(|_| Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100")))));

    // 1. 不正 JSON
    let sp = RecordingSpawner::new();
    assert_eq!(stop(b"bad json", &base_ctx(&t), &env, &sp), ALLOW_JSON);
    assert!(sp.take().is_empty());

    // 2. USER_CANCELED
    let sp = RecordingSpawner::new();
    let payload = json!({
        "conversationId": "c1",
        "rootConversationId": "c1",
        "cwd": hub_cwd.to_string_lossy(),
        "terminationReason": "USER_CANCELED"
    })
    .to_string();
    assert_eq!(
        stop(payload.as_bytes(), &base_ctx(&t), &env, &sp),
        ALLOW_JSON
    );
    assert!(sp.take().is_empty());

    // 3. /exit
    let sp = RecordingSpawner::new();
    let payload = json!({
        "conversationId": "c1",
        "rootConversationId": "c1",
        "cwd": hub_cwd.to_string_lossy(),
        "lastUserInput": "  /exit "
    })
    .to_string();
    assert_eq!(
        stop(payload.as_bytes(), &base_ctx(&t), &env, &sp),
        ALLOW_JSON
    );
    assert!(sp.take().is_empty());

    // 4. subagent
    let sp = RecordingSpawner::new();
    let payload = json!({
        "conversationId": "sub-1",
        "rootConversationId": "root-1",
        "cwd": hub_cwd.to_string_lossy()
    })
    .to_string();
    assert_eq!(
        stop(payload.as_bytes(), &base_ctx(&t), &env, &sp),
        ALLOW_JSON
    );
    assert!(sp.take().is_empty());

    // 5. Orca ハブ (~/o)
    let sp = RecordingSpawner::new();
    let orca_cwd = t.path().join("home/o");
    assert_eq!(
        stop(&stop_payload(&orca_cwd), &base_ctx(&t), &env, &sp),
        ALLOW_JSON
    );
    assert!(sp.take().is_empty());

    // 6. HC_TERMINAL_ID 無し
    let sp = RecordingSpawner::new();
    let mut ctx = base_ctx(&t);
    ctx.hc_terminal_id = None;
    assert_eq!(stop(&stop_payload(&hub_cwd), &ctx, &env, &sp), ALLOW_JSON);
    assert!(sp.take().is_empty());

    // 7. pjp.role == child
    let sp = RecordingSpawner::new();
    let child_env = FakeWatchEnv::new(|_| {
        Some(ok_out(
            &json!({"state":"live","labels":{"pjp.role":"child","pjp.ticket":"ABC-100"}})
                .to_string(),
        ))
    });
    assert_eq!(
        stop(&stop_payload(&hub_cwd), &base_ctx(&t), &child_env, &sp),
        ALLOW_JSON
    );
    assert!(sp.take().is_empty());

    // 8. 控えに cleaned しか無い
    let sp = RecordingSpawner::new();
    write_tsv(&tsv, &[("A", "cleaned", "host-a/t11", "work-a")]);
    assert_eq!(
        stop(&stop_payload(&hub_cwd), &base_ctx(&t), &env, &sp),
        ALLOW_JSON
    );
    assert!(sp.take().is_empty());
}

fn fast_opts(t: &TempDir, children_file: PathBuf) -> Options {
    Options {
        hub: "t8".to_owned(),
        children_file,
        state_dir: t.path().join("state").join(WATCH_STATE_SUBDIR),
        interval: Duration::from_secs(20),
        timeout: Duration::from_secs(600),
        initial_delay: Some(Duration::ZERO),
        verify_delay: Some(Duration::ZERO),
    }
}

#[test]
fn watch_notifies_on_working_to_idle_and_does_not_repeat() {
    let t = TempDir::new("cw-work-idle");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("B", "live", "host-a/t15", "work-b")]);

    let child_states = Mutex::new(VecDeque::from([
        child_json(
            "host-a/t15",
            "work-b",
            "B",
            "live",
            Some("working"),
            0,
            Some("ABC-200"),
        ),
        child_json(
            "host-a/t15",
            "work-b",
            "B",
            "live",
            Some("idle"),
            0,
            Some("ABC-200"),
        ),
    ]));

    let env = FakeWatchEnv::new(move |cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") if a.get(1).map(String::as_str) == Some("host-a/t15") => {
                let next = child_states.lock().unwrap().pop_front().unwrap_or_else(|| {
                    child_json(
                        "host-a/t15",
                        "work-b",
                        "B",
                        "live",
                        Some("idle"),
                        0,
                        Some("ABC-200"),
                    )
                });
                Some(ok_out(&next))
            }
            Some("read") => Some(ok_out(&json!({"text": IDLE_SCREEN}).to_string())),
            Some("send") => {
                // HC_TERMINAL_ID が除去されていることを検証
                assert!(
                    cmd.get_envs()
                        .any(|(k, v)| k == "HC_TERMINAL_ID" && v.is_none())
                );
                Some(ok_out(r#"{"started":true,"status":"working","turn":1}"#))
            }
            _ => None,
        }
    });

    let opts = fast_opts(&t, tsv.clone());
    assert_eq!(watch::run(&opts, &env), WatchOutcome::AllSettled);

    let msgs = send_messages(&env.calls());
    assert_eq!(msgs.len(), 1);
    assert!(msgs[0].contains("[child-watch]"));
    assert!(msgs[0].contains("子 B (host-a/t15・ABC-200)"));
    assert!(msgs[0].contains("idle"));
    assert!(msgs[0].contains("pjp child read B"));

    // 状態ファイルが残っているため、再起動しても同じ idle(turn=0) は再通知せず即 AllSettled
    let env2 = FakeWatchEnv::new(|cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") if a.get(1).map(String::as_str) == Some("host-a/t15") => {
                Some(ok_out(&child_json(
                    "host-a/t15",
                    "work-b",
                    "B",
                    "live",
                    Some("idle"),
                    0,
                    Some("ABC-200"),
                )))
            }
            _ => None,
        }
    });
    assert_eq!(watch::run(&opts, &env2), WatchOutcome::AllSettled);
    assert!(send_messages(&env2.calls()).is_empty());
}

#[test]
fn watch_notifies_initial_done_and_ignores_same_turn_idle_then_renotifies_after_working() {
    let t = TempDir::new("cw-done-renotify");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);
    let opts = fast_opts(&t, tsv);

    // 1. 開始時点で既に done -> 1 回通知
    let env1 = FakeWatchEnv::new(|cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") => Some(ok_out(&child_json(
                "host-a/t11",
                "work-a",
                "A",
                "live",
                Some("done"),
                0,
                None,
            ))),
            Some("read") => Some(ok_out(&json!({"text": IDLE_SCREEN}).to_string())),
            Some("send") => Some(ok_out(r#"{"started":true}"#)),
            _ => None,
        }
    });
    assert_eq!(watch::run(&opts, &env1), WatchOutcome::AllSettled);
    assert_eq!(send_messages(&env1.calls()).len(), 1);
    assert!(send_messages(&env1.calls())[0].contains("done"));

    // 2. 同じ turn=0 のまま done -> idle へ自然遷移しても二重通知しない
    let env2 = FakeWatchEnv::new(|cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") => Some(ok_out(&child_json(
                "host-a/t11",
                "work-a",
                "A",
                "live",
                Some("idle"),
                0,
                None,
            ))),
            _ => None,
        }
    });
    assert_eq!(watch::run(&opts, &env2), WatchOutcome::AllSettled);
    assert!(send_messages(&env2.calls()).is_empty());

    // 3. 再び working になってから blocked に遷移 -> 新しく通知する
    let seq = Mutex::new(VecDeque::from([
        child_json(
            "host-a/t11",
            "work-a",
            "A",
            "live",
            Some("working"),
            0,
            None,
        ),
        child_json(
            "host-a/t11",
            "work-a",
            "A",
            "live",
            Some("blocked"),
            0,
            None,
        ),
    ]));
    let env3 = FakeWatchEnv::new(move |cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") => Some(ok_out(&seq.lock().unwrap().pop_front().unwrap())),
            Some("read") => Some(ok_out(&json!({"text": IDLE_SCREEN}).to_string())),
            Some("send") => Some(ok_out(r#"{"started":true}"#)),
            _ => None,
        }
    });
    assert_eq!(watch::run(&opts, &env3), WatchOutcome::AllSettled);
    let msgs3 = send_messages(&env3.calls());
    assert_eq!(msgs3.len(), 1);
    assert!(msgs3[0].contains("blocked"));
}

#[test]
fn watch_does_not_false_alert_on_initial_idle_until_turn_advances() {
    let t = TempDir::new("cw-initial-idle");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);
    let opts = fast_opts(&t, tsv);

    // 開始時点で既に idle (PR マージ待ちの既存子) -> 通知せずベースライン保存して終了
    let env1 = FakeWatchEnv::new(|cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") => Some(ok_out(&child_json(
                "host-a/t11",
                "work-a",
                "A",
                "live",
                Some("idle"),
                2,
                None,
            ))),
            _ => None,
        }
    });
    assert_eq!(watch::run(&opts, &env1), WatchOutcome::AllSettled);
    assert!(send_messages(&env1.calls()).is_empty());

    // ポーリング間隔内に完走して turn=3 になった idle は検知して通知する
    let env2 = FakeWatchEnv::new(|cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") => Some(ok_out(&child_json(
                "host-a/t11",
                "work-a",
                "A",
                "live",
                Some("idle"),
                3,
                None,
            ))),
            Some("read") => Some(ok_out(&json!({"text": IDLE_SCREEN}).to_string())),
            Some("send") => Some(ok_out(r#"{"started":true}"#)),
            _ => None,
        }
    });
    assert_eq!(watch::run(&opts, &env2), WatchOutcome::AllSettled);
    assert_eq!(send_messages(&env2.calls()).len(), 1);
}

#[test]
fn watch_waits_while_hub_working_or_typing_and_preserves_pending_working_to_idle() {
    let t = TempDir::new("cw-hub-busy");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);
    let opts = fast_opts(&t, tsv);

    // 1 回目: 子 working (hub idle)
    // 2 回目: 子 idle 遷移、ただし hub が working -> 待機
    // 3 回目: 子 idle のまま、hub idle だがユーザーが入力途中 -> 待機
    // 4 回目: hub idle + 空プロンプト -> ここで 1 回だけ通知！
    let hub_seq = Mutex::new(VecDeque::from([
        hub_json("live", Some("idle"), Some("ABC-100")),
        hub_json("live", Some("working"), Some("ABC-100")),
        hub_json("live", Some("idle"), Some("ABC-100")),
        hub_json("live", Some("idle"), Some("ABC-100")),
        hub_json("live", Some("idle"), Some("ABC-100")), // 送信後検証用
    ]));
    let screen_seq = Mutex::new(VecDeque::from([
        TYPING_SCREEN.to_owned(),
        IDLE_SCREEN.to_owned(),
        IDLE_SCREEN.to_owned(), // 送信後検証用 (空になった)
    ]));
    let child_seq = Mutex::new(VecDeque::from([
        child_json(
            "host-a/t11",
            "work-a",
            "A",
            "live",
            Some("working"),
            0,
            None,
        ),
        child_json("host-a/t11", "work-a", "A", "live", Some("idle"), 0, None),
        child_json("host-a/t11", "work-a", "A", "live", Some("idle"), 0, None),
        child_json("host-a/t11", "work-a", "A", "live", Some("idle"), 0, None),
    ]));

    let env = FakeWatchEnv::new(move |cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                let s = hub_seq
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or_else(|| hub_json("live", Some("idle"), Some("ABC-100")));
                Some(ok_out(&s))
            }
            Some("get") => {
                let s = child_seq.lock().unwrap().pop_front().unwrap_or_else(|| {
                    child_json("host-a/t11", "work-a", "A", "live", Some("idle"), 0, None)
                });
                Some(ok_out(&s))
            }
            Some("read") => {
                let s = screen_seq
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or_else(|| IDLE_SCREEN.to_owned());
                Some(ok_out(&json!({"text": s}).to_string()))
            }
            Some("send") => Some(ok_out(r#"{"started":true}"#)),
            _ => None,
        }
    });

    assert_eq!(watch::run(&opts, &env), WatchOutcome::AllSettled);
    let msgs = send_messages(&env.calls());
    assert_eq!(msgs.len(), 1);
    assert!(msgs[0].contains("子 A (host-a/t11) が idle になりました"));
}

#[test]
fn watch_batches_multiple_children_and_retries_enter_when_stuck() {
    let t = TempDir::new("cw-batch-retry");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(
        &tsv,
        &[
            ("A", "live", "host-a/t11", "work-a"),
            ("B", "live", "host-b/t22", "work-b"),
        ],
    );
    let opts = fast_opts(&t, tsv);

    let sent_text = Mutex::new(String::new());
    let read_count = Mutex::new(0usize);
    let env = FakeWatchEnv::new(move |cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") if a.get(1).map(String::as_str) == Some("host-a/t11") => Some(ok_out(
                &child_json("host-a/t11", "work-a", "A", "live", Some("done"), 0, None),
            )),
            Some("get") if a.get(1).map(String::as_str) == Some("host-b/t22") => Some(err_out(
                3,
                r#"{"error":{"kind":"not_found","message":"gone"}}"#,
            )),
            Some("send") => {
                *sent_text.lock().unwrap() = a.last().cloned().unwrap_or_default();
                Some(ok_out(r#"{"started":false}"#))
            }
            Some("read") => {
                let mut n = read_count.lock().unwrap();
                *n += 1;
                if *n == 2 {
                    // 送信直後の 1 回目の検証では入力欄に文が残っている
                    let msg = sent_text.lock().unwrap().clone();
                    let stuck = format!("────\n> {msg}\n────\n");
                    Some(ok_out(&json!({"text": stuck}).to_string()))
                } else {
                    Some(ok_out(&json!({"text": IDLE_SCREEN}).to_string()))
                }
            }
            Some("keys") => Some(ok_out(r#"{"ok":true}"#)),
            _ => None,
        }
    });

    assert_eq!(watch::run(&opts, &env), WatchOutcome::AllSettled);
    let calls = env.calls();
    let msgs = send_messages(&calls);
    assert_eq!(msgs.len(), 1);
    assert!(msgs[0].contains("複数の子が停止しました"));
    assert!(msgs[0].contains("子 A (host-a/t11)=done"));
    assert!(msgs[0].contains("子 B (host-b/t22)=ended"));

    let key_calls: Vec<_> = calls
        .iter()
        .filter(|c| cmd_args(c).first().map(String::as_str) == Some("keys"))
        .collect();
    assert_eq!(key_calls.len(), 1, "残存検知で Enter を 1 回追撃すべき");
    assert_eq!(
        cmd_args(key_calls[0]),
        vec!["keys", "--json", "t8", "enter"]
    );
}

#[test]
fn watch_treats_transient_error_as_active_not_ended_and_handles_timeout() {
    let t = TempDir::new("cw-transient");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);
    let mut opts = fast_opts(&t, tsv);
    opts.interval = Duration::from_secs(20);
    opts.timeout = Duration::from_secs(45);

    let env = FakeWatchEnv::new(|cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
            }
            Some("get") => Some(err_out(
                1,
                r#"{"error":{"kind":"disconnected","message":"try again"}}"#,
            )),
            _ => None,
        }
    });

    assert_eq!(watch::run(&opts, &env), WatchOutcome::TimedOut);
    assert!(
        send_messages(&env.calls()).is_empty(),
        "一時エラーで ended を誤通知しない"
    );
}

#[test]
fn watch_exits_cleanly_on_lock_conflict_hub_gone_missing_hc_and_no_children() {
    let t = TempDir::new("cw-exits");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);
    let opts = fast_opts(&t, tsv.clone());

    // 1. hc 不在
    assert_eq!(
        watch::run(&opts, &FakeWatchEnv::without_hc()),
        WatchOutcome::MissingCli
    );

    // 2. ロック競合
    let _held = lock::lock_exclusive(&lock_path(&opts.state_dir, "t8")).unwrap();
    let noop = FakeWatchEnv::new(|_| None);
    assert_eq!(watch::run(&opts, &noop), WatchOutcome::AlreadyLocked);
    drop(_held);

    // 3. ハブ消滅
    let gone = FakeWatchEnv::new(|_| Some(err_out(3, r#"{"error":{"kind":"not_found"}}"#)));
    assert_eq!(watch::run(&opts, &gone), WatchOutcome::HubGone);

    // 4. live な子が 0 件
    write_tsv(&tsv, &[("A", "cleaned", "host-a/t11", "work-a")]);
    let empty =
        FakeWatchEnv::new(|_| Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100")))));
    assert_eq!(watch::run(&opts, &empty), WatchOutcome::NoChildren);
}

#[test]
fn watch_follows_adopted_ledger_and_cleans_up_state_for_cleaned_child() {
    let t = TempDir::new("cw-adopt");
    let old_tsv = t.path().join("state/children/t-t8.tsv");
    let adopted_tsv = t.path().join("state/children/ABC-555.tsv");
    write_tsv(
        &adopted_tsv,
        &[
            ("A", "cleaned", "host-a/t11", "work-a"),
            ("B", "live", "host-a/t12", "work-b"),
        ],
    );
    let opts = fast_opts(&t, old_tsv);
    // 事前に掃除済みの子 A の履歴を置いておく
    std::fs::create_dir_all(&opts.state_dir).unwrap();
    std::fs::write(
        state_path(&opts.state_dir, "t8"),
        json!({
            "version": 1,
            "hub": "t8",
            "children": {
                "host-a/t11": {"letter": "A", "last_seen": "done", "notified": {"kind": "done", "fingerprint": "done:0", "turn": 0}}
            }
        })
        .to_string(),
    )
    .unwrap();

    let env = FakeWatchEnv::new(|cmd| {
        let a = cmd_args(cmd);
        match a.first().map(String::as_str) {
            Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-555"))))
            }
            Some("get") if a.get(1).map(String::as_str) == Some("host-a/t12") => Some(ok_out(
                &child_json("host-a/t12", "work-b", "B", "finished", None, 0, None),
            )),
            Some("read") => Some(ok_out(&json!({"text": IDLE_SCREEN}).to_string())),
            Some("send") => Some(ok_out(r#"{"started":true}"#)),
            _ => None,
        }
    });

    assert_eq!(watch::run(&opts, &env), WatchOutcome::AllSettled);
    let msgs = send_messages(&env.calls());
    assert_eq!(msgs.len(), 1);
    assert!(msgs[0].contains("子 B (host-a/t12) が ended"));

    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(state_path(&opts.state_dir, "t8")).unwrap())
            .unwrap();
    assert!(
        saved["children"].get("host-a/t11").is_none(),
        "cleaned になった子 A の履歴は状態ファイルから掃除される"
    );
    assert!(saved["children"].get("host-a/t12").is_some());
}

#[test]
fn prompt_holds_text_detects_tail_and_ignores_clear_prompt() {
    let msg = "[child-watch] 子 A (host-a/t11) が done になりました。未確認なら pjp child read A で確認してください";
    let stuck = format!("────\n> {msg}\n────\n");
    assert!(prompt_holds_text(&stuck, msg));
    assert!(!prompt_holds_text(IDLE_SCREEN, msg));

    // Claude Code (❯)
    let claude_idle = "● OK\n\n────────────────────────────────────────\n❯\u{00a0}\n────────────────────────────────────────\n  ⏵⏵ bypass permissions on (shift+tab to cycle)\n";
    let claude_stuck = format!(
        "────────────────────────────────────────\n❯\u{00a0}{msg}\n────────────────────────────────────────\n"
    );
    assert!(screen_is_idle_candidate(claude_idle));
    assert!(!prompt_holds_text(claude_idle, msg));
    assert!(prompt_holds_text(&claude_stuck, msg));

    // Codex CLI (› + Ask Codex to do anything + 空行後フッター)
    let codex_idle = "› 前の依頼\n\n● 完了しました\n\n› Ask Codex to do anything\n\n  model-x default · ~/work/demo\n  ← for agents · ? for shortcuts\n";
    let codex_busy = "› 前の依頼\n\n• Working (2s • esc to interrupt)\n\n› Ask Codex to do anything\n\n  model-x default · ~/work/demo\n";
    let codex_typing = "› 書きかけのメッセージ\n\n  model-x default · ~/work/demo\n";
    let codex_stuck = format!("› {msg}\n\n  model-x default · ~/work/demo\n");
    assert!(screen_is_idle_candidate(codex_idle));
    assert!(!screen_is_idle_candidate(codex_busy));
    assert!(!screen_is_idle_candidate(codex_typing));
    assert!(!prompt_holds_text(codex_idle, msg));
    assert!(prompt_holds_text(&codex_stuck, msg));
}

#[test]
fn stop_for_claude_and_codex_outputs_empty_and_supports_cwd_fallback() {
    let t = TempDir::new("cw-stop-agents");
    let hub_cwd = t.path().join("home").join(".herdr/worktrees/h/topic");
    let tsv = t.path().join("state/children/ABC-100.tsv");
    write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);

    let make_env = || {
        FakeWatchEnv::new(|cmd| {
            let a = cmd_args(cmd);
            if a.starts_with(&["get".into(), "t8".into()]) {
                return Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))));
            }
            None
        })
    };

    for agent in [Agent::Claude, Agent::Codex] {
        // 1. cwd 入り JSON → 空 stdout で watch 起動
        let ctx = base_ctx(&t);
        let payload = json!({
            "hook_event_name": "Stop",
            "session_id": "s-1",
            "cwd": hub_cwd.to_string_lossy(),
            "stop_hook_active": false
        })
        .to_string()
        .into_bytes();
        let env = make_env();
        let spawner = RecordingSpawner::new();
        assert_eq!(stop_for_agent(&payload, agent, &ctx, &env, &spawner), None);
        assert_eq!(spawner.take().len(), 1, "{agent:?}: cwd 入り JSON で起動");

        // 2. 空 stdin でも ctx.cwd が ~/h ならフォールバックして起動
        let mut ctx_cwd = base_ctx(&t);
        ctx_cwd.cwd = Some(hub_cwd.clone());
        let env = make_env();
        let spawner = RecordingSpawner::new();
        assert_eq!(stop_for_agent(b"", agent, &ctx_cwd, &env, &spawner), None);
        assert_eq!(
            spawner.take().len(),
            1,
            "{agent:?}: 空 stdin + ctx.cwd で起動"
        );

        // 3. HC_TERMINAL_ID 無し (非 herdr) → hc を一度も呼ばず即 return
        let mut ctx_no_hc = base_ctx(&t);
        ctx_no_hc.hc_terminal_id = None;
        ctx_no_hc.cwd = Some(hub_cwd.clone());
        let env = make_env();
        let spawner = RecordingSpawner::new();
        assert_eq!(
            stop_for_agent(&payload, agent, &ctx_no_hc, &env, &spawner),
            None
        );
        assert!(spawner.take().is_empty());
        assert!(
            env.calls().is_empty(),
            "{agent:?}: HC_TERMINAL_ID 未設定では hc を呼ばない"
        );

        // 4. subagent 印・不正 JSON → 起動しない
        for bad in [
            br#"not json"#.to_vec(),
            json!({"cwd": hub_cwd.to_string_lossy(), "is_subagent": true})
                .to_string()
                .into_bytes(),
            json!({"cwd": hub_cwd.to_string_lossy(), "parent_session_id": "root-1"})
                .to_string()
                .into_bytes(),
        ] {
            let env = make_env();
            let spawner = RecordingSpawner::new();
            assert_eq!(stop_for_agent(&bad, agent, &ctx, &env, &spawner), None);
            assert!(spawner.take().is_empty());
        }
    }
}

#[test]
fn watch_notifies_claude_and_codex_hub_screens_with_enter_retry() {
    let claude_idle = "● OK\n\n────────────────────────────────────────\n❯\u{00a0}\n────────────────────────────────────────\n  ⏵⏵ bypass permissions on (shift+tab to cycle)\n";
    let codex_idle = "› 前の依頼\n\n● 完了\n\n› Ask Codex to do anything\n\n  model-x default · ~/work/demo\n  ← for agents · ? for shortcuts\n";

    for (label, idle_screen, stuck_prefix) in [
        ("claude", claude_idle, "────\n❯\u{00a0}"),
        ("codex", codex_idle, "› "),
    ] {
        let t = TempDir::new(&format!("cw-tui-{label}"));
        let tsv = t.path().join("state/children/ABC-100.tsv");
        write_tsv(&tsv, &[("A", "live", "host-a/t11", "work-a")]);
        let opts = fast_opts(&t, tsv);

        let reads = Mutex::new(VecDeque::from([
            idle_screen.to_owned(),
            format!(
                "{stuck_prefix}[child-watch] 子 A (host-a/t11・ABC-101) が done になりました。未確認なら pjp child read A で確認してください\n\n  model-x default · ~/work/demo\n"
            ),
            idle_screen.to_owned(),
        ]));
        let env = FakeWatchEnv::new(move |cmd| {
            let a = cmd_args(cmd);
            match a.first().map(String::as_str) {
                Some("get") if a.get(1).map(String::as_str) == Some("t8") => {
                    Some(ok_out(&hub_json("live", Some("idle"), Some("ABC-100"))))
                }
                Some("get") if a.get(1).map(String::as_str) == Some("host-a/t11") => {
                    Some(ok_out(&child_json(
                        "host-a/t11",
                        "work-a",
                        "A",
                        "live",
                        Some("done"),
                        0,
                        Some("ABC-101"),
                    )))
                }
                Some("read") => {
                    let screen = reads
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or_else(|| idle_screen.to_owned());
                    Some(ok_out(&json!({"text": screen}).to_string()))
                }
                Some("send") => Some(ok_out(r#"{"started":true}"#)),
                Some("keys") => Some(ok_out(r#"{"ok":true}"#)),
                _ => None,
            }
        });

        assert_eq!(watch::run(&opts, &env), WatchOutcome::AllSettled, "{label}");
        assert_eq!(send_messages(&env.calls()).len(), 1, "{label}");
        let enter_calls = env
            .calls()
            .into_iter()
            .filter(|c| cmd_args(c).first().map(String::as_str) == Some("keys"))
            .count();
        assert_eq!(
            enter_calls, 1,
            "{label}: 残存プロンプトへ Enter を 1 回追撃"
        );
    }
}
