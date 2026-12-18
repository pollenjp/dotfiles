//! `compact_guard` の単体テスト。
//!
//! ## 確かめること
//!
//! - 反復崩壊検知: 10 文字以上の同一行 3 連続 (空行挟み含む) を検知し、コードフェンス内・Markdown テーブル区切り線・
//!   記号/装飾行・10 文字未満の行・非連続反復は誤検知しない
//! - `transcript.jsonl` 逆走査: 大容量ファイルや複数 `CHECKPOINT` を跨いで最新 `CHECKPOINT` 以降の最新 `PLANNER_RESPONSE` の
//!   `input_tokens + cache_read_tokens` と `content` を取得し、compaction 直後は `latest_planner = None` になる
//! - 残量 % キャッシュ連携: 新鮮なキャッシュを最優先し、5 分超の古いキャッシュ・`CHECKPOINT` より古いキャッシュ・欠損時は
//!   `transcript.jsonl` のトークン数へフォールバックする
//! - `PreInvocation` (案 B): 残量 <=25% (未取得時 >=300k) で `invocationNum==0` のみ段階 debounce 警告を出し、`metadata.user_markdown` を
//!   付与する。compaction 後・残量回復後はリセット。反復検知時は全 `invocationNum`・subagent でも `terminationBehavior:"terminate"` で
//!   停止し、同一ステップでの無限再ブロックを防ぎ、`/compact`・`/clear`・`/new` は常に通す
//! - `Stop` (案 A): 常に `{"decision":"allow"}` を返す。ハブ (`~/o`・`~/orca/workspaces/o/…`・`~/h`・`~/.herdr/worktrees/h/…` または
//!   `git config pjp.hub.skill`) かつ `ORCA_TERMINAL_HANDLE` / `HC_TERMINAL_ID` ありのときのみ裏プロセスを起動。通常会話・subagent・
//!   `USER_CANCELED`・`/compact` 直後・クールダウン内・同境界未進行では起動しない
//! - `auto-compact` 裏プロセス: Orca は `terminal read --screen --json` の画面ポーリング (連続 2 回 idle 確認) →
//!   `send "/compact" --enter`、herdr は `hc get` 待機 → `hc keys / c o m p a c t` → `hc keys enter` を実行し、
//!   送信後にプロンプト入力欄へ `/compact` が残ったときだけ 1 回追撃 Enter を送る

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pjp_core::process::{Cmd, Output};
use serde_json::{Value, json};

use super::dispatch::{self, Backend, DispatchOutcome, Executor};
use super::{
    ALLOW_JSON, Context, EMPTY_JSON, Spawner, detect_hub_target, is_hub_path, is_recovery_command,
    pre_invocation, repetition, stop, transcript,
};

static TMP_ID: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let n = TMP_ID.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("pjp-hc-hub-cg-{}-{n}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let p = self.0.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, content).unwrap();
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct RecordingSpawner {
    spawned: RefCell<Vec<Cmd>>,
}

impl RecordingSpawner {
    fn new() -> Self {
        Self {
            spawned: RefCell::new(Vec::new()),
        }
    }

    fn take(&self) -> Vec<Cmd> {
        std::mem::take(&mut *self.spawned.borrow_mut())
    }
}

impl Spawner for RecordingSpawner {
    fn spawn(&self, cmd: &Cmd) -> bool {
        self.spawned.borrow_mut().push(cmd.clone());
        true
    }
}

fn write_cache(state_dir: &Path, conv_id: &str, pct: f64, updated_at: i64) {
    let dir = state_dir.join("agy-context");
    std::fs::create_dir_all(&dir).unwrap();
    let body = json!({
        "session_id": conv_id,
        "remaining_percentage": pct,
        "updated_at": updated_at
    });
    std::fs::write(dir.join(format!("{conv_id}.json")), body.to_string()).unwrap();
}

fn base_ctx(t: &TempDir, now_secs: i64) -> Context {
    Context {
        home: Some(t.path().join("home")),
        state_dir: Some(t.path().join("state")),
        git: None,
        orca_terminal_handle: None,
        hc_terminal_id: None,
        now_secs,
        windows: false,
        self_exe: Some(PathBuf::from("/usr/local/bin/pjp-hub")),
    }
}

#[test]
fn repetition_detects_consecutive_long_lines_and_ignores_false_positives() {
    // 3 連続の定型文 (日本語 23 文字)
    let deg = "確認しました。\nユーザーからの返信や次の通知を待っています。\nユーザーからの返信や次の通知を待っています。\nユーザーからの返信や次の通知を待っています。\n";
    let rep = repetition::detect(deg).expect("3 連続反復を検知するはず");
    assert_eq!(rep.line, "ユーザーからの返信や次の通知を待っています。");
    assert_eq!(rep.count, 3);

    // 空行を挟んだ段落反復も検知する
    let blank_sep =
        "Waiting for user response.\n\nWaiting for user response.\n\nWaiting for user response.\n";
    assert!(repetition::detect(blank_sep).is_some());

    // 2 回だけでは検知しない
    let twice = "Waiting for user response.\nWaiting for user response.\n";
    assert!(repetition::detect(twice).is_none());

    // 別行を挟む非連続反復は検知しない
    let interleaved = "Waiting for user response.\nOther line here.\nWaiting for user response.\nWaiting for user response.\n";
    assert!(repetition::detect(interleaved).is_none());

    // 10 文字未満は除外
    let short = "123456789\n123456789\n123456789\n";
    assert!(repetition::detect(short).is_none());

    // コードフェンス内 (``` と ~~~) は除外
    let fenced = "\
```text
ユーザーからの返信や次の通知を待っています。
ユーザーからの返信や次の通知を待っています。
ユーザーからの返信や次の通知を待っています。
```
~~~
Repeated code line inside tilde fence
Repeated code line inside tilde fence
Repeated code line inside tilde fence
~~~
";
    assert!(repetition::detect(fenced).is_none());

    // Markdown テーブル区切り線と記号/装飾行は除外
    let deco = "\
| :--- | :---: | ---: |
| :--- | :---: | ---: |
| :--- | :---: | ---: |
────────────────────────────
────────────────────────────
────────────────────────────
============ ============
============ ============
============ ============
";
    assert!(repetition::detect(deco).is_none());
}

#[test]
fn transcript_scan_respects_checkpoint_boundary_and_chunked_reading() {
    let t = TempDir::new("cg-transcript");
    let mut lines = Vec::new();
    lines.push(
        json!({
            "step_index": 50,
            "type": "PLANNER_RESPONSE",
            "input_tokens": 200_000,
            "cache_read_tokens": 250_000,
            "content": "古い応答の行です。\n古い応答の行です。\n古い応答の行です。"
        })
        .to_string(),
    );
    lines.push(
        json!({
            "step_index": 100,
            "type": "CHECKPOINT",
            "created_at": "2026-12-18T00:00:00Z",
            "input_tokens": 450_000,
            "cache_read_tokens": 0
        })
        .to_string(),
    );
    // チャンク境界 (64 KiB) を跨ぐように大きな GENERIC ステップを挟む
    let pad = "x".repeat(80_000);
    lines.push(
        json!({
            "step_index": 101,
            "type": "GENERIC",
            "content": pad
        })
        .to_string(),
    );
    lines.push(
        json!({
            "step_index": 102,
            "type": "PLANNER_RESPONSE",
            "input_tokens": 12_000,
            "cache_read_tokens": 310_000,
            "content": "通常の応答です。"
        })
        .to_string(),
    );
    let path = t.write("transcript.jsonl", &(lines.join("\n") + "\n"));
    let s = transcript::scan(&path);
    assert_eq!(s.checkpoint_step, 100);
    assert_eq!(s.checkpoint_created_at, Some(1_797_552_000));
    let p = s.latest_planner.unwrap();
    assert_eq!(p.step_index, 102);
    assert_eq!(p.context_tokens, Some(322_000));
    assert_eq!(p.text, "通常の応答です。");

    // CHECKPOINT が末尾なら compaction 直後なので latest_planner は None
    let after_cp = t.write(
        "after-cp.jsonl",
        &format!(
            "{}\n{}\n",
            json!({"step_index": 10, "type": "PLANNER_RESPONSE", "input_tokens": 400_000, "content": "x"}),
            json!({"step_index": 11, "type": "CHECKPOINT", "created_at": "2026-12-18T00:10:00Z"})
        ),
    );
    let s2 = transcript::scan(&after_cp);
    assert_eq!(s2.checkpoint_step, 11);
    assert!(s2.latest_planner.is_none());
}

#[test]
fn pre_invocation_warns_by_tier_debounces_and_resets_after_checkpoint() {
    let t = TempDir::new("cg-pre-warn");
    let brain = t.path().join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let tr = t.write(
        "transcript.jsonl",
        &format!(
            "{}\n",
            json!({"step_index": 10, "type": "PLANNER_RESPONSE", "input_tokens": 50_000, "cache_read_tokens": 50_000, "content": "ok"})
        ),
    );
    let mut ctx = base_ctx(&t, 1_797_552_500);
    let conv = "conv-1";
    write_cache(ctx.state_dir.as_ref().unwrap(), conv, 24.0, 1_797_552_490);

    let make_input = |inv: u64, user: &str| {
        json!({
            "hookEventName": "PreInvocation",
            "invocationNum": inv,
            "conversationId": conv,
            "rootConversationId": conv,
            "artifactDirectoryPath": brain.to_string_lossy(),
            "transcriptPath": tr.to_string_lossy(),
            "lastUserInput": user,
            "cwd": "/tmp/work"
        })
        .to_string()
    };

    // invocationNum > 0 では早期警告を出さない
    assert_eq!(
        pre_invocation(make_input(1, "続けて").as_bytes(), &ctx),
        EMPTY_JSON
    );

    // invocationNum == 0 で 24% -> Tier 1 警告が出る (user_markdown 付き・ASCII JSON)
    let out1 = pre_invocation(make_input(0, "続けて").as_bytes(), &ctx);
    assert!(out1.is_ascii(), "{out1}");
    let v1: Value = serde_json::from_str(&out1).unwrap();
    let sm = &v1["injectSteps"][0]["systemMessage"];
    assert!(sm["systemMessage"].as_str().unwrap().contains("残量 24%"));
    assert!(
        sm["metadata"]["user_markdown"]
            .as_str()
            .unwrap()
            .contains("/compact")
    );
    assert!(v1.get("terminationBehavior").is_none());

    // 同じ Tier 1 (20%) で再度呼んでも debounce されて出ない
    write_cache(ctx.state_dir.as_ref().unwrap(), conv, 20.0, 1_797_552_495);
    assert_eq!(
        pre_invocation(make_input(0, "次").as_bytes(), &ctx),
        EMPTY_JSON
    );

    // Tier 2 (14%) へ低下したら再警告が 1 回だけ出る
    write_cache(ctx.state_dir.as_ref().unwrap(), conv, 14.0, 1_797_552_498);
    let out2 = pre_invocation(make_input(0, "さらに次").as_bytes(), &ctx);
    let v2: Value = serde_json::from_str(&out2).unwrap();
    assert!(
        v2["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap()
            .contains("残量 14%")
    );
    assert_eq!(
        pre_invocation(make_input(0, "また次").as_bytes(), &ctx),
        EMPTY_JSON
    );

    // CHECKPOINT が追加され、キャッシュが CHECKPOINT より古い場合は旧キャッシュを無視してフォールバック (compaction 直後は警告なし)
    let cp_ts = 1_797_552_600;
    ctx.now_secs = cp_ts + 10;
    std::fs::write(
        &tr,
        format!(
            "{}\n",
            json!({"step_index": 20, "type": "CHECKPOINT", "created_at": "2026-12-18T00:10:00Z"})
        ),
    )
    .unwrap();
    assert_eq!(
        pre_invocation(make_input(0, "圧縮後").as_bytes(), &ctx),
        EMPTY_JSON
    );
}

#[test]
fn pre_invocation_falls_back_to_tokens_when_cache_missing_or_stale() {
    let t = TempDir::new("cg-pre-fallback");
    let brain = t.path().join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let tr = t.write(
        "transcript.jsonl",
        &format!(
            "{}\n",
            json!({"step_index": 30, "type": "PLANNER_RESPONSE", "input_tokens": 10_000, "cache_read_tokens": 300_000, "content": "ok"})
        ),
    );
    let ctx = base_ctx(&t, 1_797_553_000);
    // 10 分前の古いキャッシュ (残量 90% のまま) -> 無視されて 310k tokens で警告される
    write_cache(
        ctx.state_dir.as_ref().unwrap(),
        "conv-2",
        90.0,
        1_797_552_000,
    );

    let input = json!({
        "hookEventName": "PreInvocation",
        "invocationNum": 0,
        "conversationId": "conv-2",
        "rootConversationId": "conv-2",
        "artifactDirectoryPath": brain.to_string_lossy(),
        "transcriptPath": tr.to_string_lossy(),
        "lastUserInput": "進めて"
    })
    .to_string();
    let out = pre_invocation(input.as_bytes(), &ctx);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(
        v["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap()
            .contains("310k tokens")
    );
}

#[test]
fn pre_invocation_brakes_repetition_allows_recovery_and_tracks_step() {
    let t = TempDir::new("cg-pre-brake");
    let brain = t.path().join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let tr = t.write(
        "transcript.jsonl",
        &format!(
            "{}\n",
            json!({
                "step_index": 42,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 1000,
                "cache_read_tokens": 1000,
                "content": "ユーザーからの返信や次の通知を待っています。\nユーザーからの返信や次の通知を待っています。\nユーザーからの返信や次の通知を待っています。"
            })
        ),
    );
    let ctx = base_ctx(&t, 1_797_553_000);
    let req = |inv: u64, user: &str, root: &str| {
        json!({
            "hookEventName": "PreInvocation",
            "invocationNum": inv,
            "conversationId": "conv-brake",
            "rootConversationId": root,
            "artifactDirectoryPath": brain.to_string_lossy(),
            "transcriptPath": tr.to_string_lossy(),
            "lastUserInput": user
        })
        .to_string()
    };

    // /compact・/clear・/new は反復直後でも必ず通す
    for cmd in ["/compact", "  /compact 要約して", "/clear", "/new"] {
        assert!(is_recovery_command(cmd), "{cmd}");
        assert_eq!(
            pre_invocation(req(0, cmd, "conv-brake").as_bytes(), &ctx),
            EMPTY_JSON
        );
    }
    assert!(!is_recovery_command("/compacting"));

    // subagent・invocationNum > 0 でも反復崩壊を検知して terminate する
    let out = pre_invocation(req(2, "続けて", "parent-conv").as_bytes(), &ctx);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["terminationBehavior"], "terminate");
    assert!(
        v["injectSteps"][0]["errorMessage"]["userMessage"]
            .as_str()
            .unwrap()
            .contains("/compact")
    );

    // 同じ step_index=42 のままユーザーが復旧プロンプトを送ったときは永久ブロックしない
    assert_eq!(
        pre_invocation(req(0, "状況だけ教えて", "conv-brake").as_bytes(), &ctx),
        EMPTY_JSON
    );

    // 新しいステップ (step_index=44) で再び反復したら再度 terminate する
    std::fs::write(
        &tr,
        format!(
            "{}\n",
            json!({
                "step_index": 44,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 1000,
                "cache_read_tokens": 1000,
                "content": "もう一度同じ文章が繰り返されました。\nもう一度同じ文章が繰り返されました。\nもう一度同じ文章が繰り返されました。"
            })
        ),
    )
    .unwrap();
    let out2 = pre_invocation(req(0, "続けて", "conv-brake").as_bytes(), &ctx);
    let v2: Value = serde_json::from_str(&out2).unwrap();
    assert_eq!(v2["terminationBehavior"], "terminate");
}

#[test]
fn hub_detection_matches_default_paths_and_git_skill() {
    let home_unix = Path::new("/home/alice");
    for yes in [
        "/home/alice/o",
        "/home/alice/o/sub",
        "/home/alice/orca/workspaces/o/task-1",
        "/home/alice/h",
        "/home/alice/.herdr/worktrees/h/branch-1",
    ] {
        assert!(is_hub_path(yes, Some(home_unix), false), "{yes}");
    }
    for no in [
        "/home/alice/other",
        "/home/alice/ghq/github.com/pollenjp/dotfiles",
        "/home/alice/orca/workspaces/dotfiles/feat",
        "/home/alice/.herdr/worktrees/dotfiles/feat",
        "/home/alice/t3-hub",
    ] {
        assert!(!is_hub_path(no, Some(home_unix), false), "{no}");
    }

    let home_win = Path::new(r"C:\Users\Alice");
    assert!(is_hub_path(
        r"c:\users\alice\orca\workspaces\o\x",
        Some(home_win),
        true
    ));
    assert!(is_hub_path(r"C:\Users\Alice\h", Some(home_win), true));
    assert!(!is_hub_path(r"C:\Users\Alice\repo", Some(home_win), true));

    // ORCA_TERMINAL_HANDLE が HC_TERMINAL_ID より優先される
    let t = TempDir::new("cg-hub-env");
    let mut ctx = base_ctx(&t, 1000);
    ctx.orca_terminal_handle = Some("term_orca".to_owned());
    ctx.hc_terminal_id = Some("t1".to_owned());
    let hub_cwd = t.path().join("home/o").to_string_lossy().into_owned();
    let got = detect_hub_target(&json!({"cwd": hub_cwd}), &ctx);
    assert_eq!(got, Some((Backend::Orca, "term_orca".to_owned())));
}

#[test]
fn stop_triggers_detached_worker_only_for_hub_and_enforces_cooldown() {
    let t = TempDir::new("cg-stop");
    let brain = t.path().join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let tr = t.write(
        "transcript.jsonl",
        &format!(
            "{}\n",
            json!({"step_index": 50, "type": "PLANNER_RESPONSE", "input_tokens": 50_000, "cache_read_tokens": 260_000, "content": "normal"})
        ),
    );
    let hub_cwd = t.path().join("home/o").to_string_lossy().into_owned();
    let repo_cwd = t
        .path()
        .join("home/ghq/repo")
        .to_string_lossy()
        .into_owned();
    let mut ctx = base_ctx(&t, 2000);
    ctx.orca_terminal_handle = Some("term_1".to_owned());
    let spawner = RecordingSpawner::new();

    let stop_req = |cwd: &str, reason: &str, root: &str, last_user: &str| {
        json!({
            "hookEventName": "Stop",
            "terminationReason": reason,
            "fullyIdle": true,
            "conversationId": "conv-h",
            "rootConversationId": root,
            "artifactDirectoryPath": brain.to_string_lossy(),
            "transcriptPath": tr.to_string_lossy(),
            "lastUserInput": last_user,
            "cwd": cwd
        })
        .to_string()
    };

    // 通常 repo は自動 /compact しない
    assert_eq!(
        stop(
            stop_req(&repo_cwd, "NO_TOOL_CALL", "conv-h", "hi").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // USER_CANCELED は発火しない
    assert_eq!(
        stop(
            stop_req(&hub_cwd, "USER_CANCELED", "conv-h", "hi").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // subagent は発火しない
    assert_eq!(
        stop(
            stop_req(&hub_cwd, "NO_TOOL_CALL", "parent-conv", "hi").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // /compact 直後は発火しない
    assert_eq!(
        stop(
            stop_req(&hub_cwd, "NO_TOOL_CALL", "conv-h", "/compact").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // ハブ + 310k tokens -> 切り離し裏プロセスを起動する
    assert_eq!(
        stop(
            stop_req(&hub_cwd, "NO_TOOL_CALL", "conv-h", "hi").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    let spawned = spawner.take();
    assert_eq!(spawned.len(), 1);
    assert_eq!(
        spawned[0].get_args(),
        [
            "compact-guard",
            "auto-compact",
            "--backend",
            "orca",
            "--target",
            "term_1"
        ]
    );

    // クールダウン (180 秒以内) は再送しない
    ctx.now_secs = 2100;
    assert_eq!(
        stop(
            stop_req(&hub_cwd, "NO_TOOL_CALL", "conv-h", "hi").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // 180 秒経過しても同一 compaction 境界でステップが進んでいなければ再送しない
    ctx.now_secs = 2300;
    assert_eq!(
        stop(
            stop_req(&hub_cwd, "NO_TOOL_CALL", "conv-h", "hi").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // ステップが 4 以上進めば再送する
    std::fs::write(
        &tr,
        format!(
            "{}\n",
            json!({"step_index": 54, "type": "PLANNER_RESPONSE", "input_tokens": 50_000, "cache_read_tokens": 270_000, "content": "normal"})
        ),
    )
    .unwrap();
    assert_eq!(
        stop(
            stop_req(&hub_cwd, "NO_TOOL_CALL", "conv-h", "hi").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert_eq!(spawner.take().len(), 1);
}

#[test]
fn fail_open_on_invalid_json() {
    let t = TempDir::new("cg-bad-json");
    let ctx = base_ctx(&t, 1000);
    let spawner = RecordingSpawner::new();
    assert_eq!(pre_invocation(b"not json", &ctx), EMPTY_JSON);
    assert_eq!(pre_invocation(b"", &ctx), EMPTY_JSON);
    assert_eq!(stop(b"not json", &ctx, &spawner), ALLOW_JSON);
    assert!(spawner.take().is_empty());
}

type Responder = Box<dyn Fn(&[String]) -> Output>;

struct FakeExec {
    bins: Vec<String>,
    calls: RefCell<Vec<Vec<String>>>,
    responder: Responder,
}

impl FakeExec {
    fn new(bins: &[&str], responder: impl Fn(&[String]) -> Output + 'static) -> Self {
        Self {
            bins: bins.iter().map(|s| (*s).to_owned()).collect(),
            calls: RefCell::new(Vec::new()),
            responder: Box::new(responder),
        }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.borrow().clone()
    }
}

impl Executor for FakeExec {
    fn which(&self, name: &str) -> Option<PathBuf> {
        self.bins
            .iter()
            .any(|b| b == name)
            .then(|| PathBuf::from(format!("/bin/{name}")))
    }

    fn run(&self, cmd: &Cmd) -> Option<Output> {
        let mut argv = vec![cmd.program().to_string_lossy().into_owned()];
        argv.extend(
            cmd.get_args()
                .iter()
                .map(|a| a.to_string_lossy().into_owned()),
        );
        self.calls.borrow_mut().push(argv.clone());
        Some((self.responder)(&argv))
    }

    fn sleep(&self, _d: Duration) {}

    fn windows(&self) -> bool {
        false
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

fn orca_read_tail_json(status: &str, lines: &[&str]) -> String {
    json!({
        "id": "req-1",
        "ok": true,
        "result": {
            "terminal": {
                "handle": "term_00000000-0000-0000-0000-000000000000",
                "status": status,
                "tail": lines,
                "source": "screen"
            }
        }
    })
    .to_string()
}

fn sample_idle_tail() -> Vec<&'static str> {
    vec![
        "  最後の応答テキストです。次の確認を待ちます。",
        "────────────────────────────────────────────────────────────",
        ">",
        "────────────────────────────────────────────────────────────",
        "  ● [14:52:55] 12m timer running",
        "────────────────────────────────────────────────────────────",
        "📄top · Gemini 4 Neon (High) · sample-wt · owner/sample-repo · 48% left",
    ]
}

fn sample_compacting_tail() -> Vec<&'static str> {
    vec![
        "> /compact",
        "⣷  Compacting conversation… (28s · esc to cancel)",
        "────────────────────────────────────────────────────────────",
        ">",
        "────────────────────────────────────────────────────────────",
        "📄top · Gemini 4 Neon (High) · feat/compact-fix · owner/sample-repo · 48% left",
    ]
}

#[test]
fn orca_screen_text_parses_terminal_tail_and_legacy_fallbacks() {
    let tail_out = ok_out(&orca_read_tail_json("running", &["line 1", "line 2"]));
    assert_eq!(
        dispatch::orca_screen_text(&tail_out).as_deref(),
        Some("line 1\nline 2")
    );

    for (body, expected) in [
        (r#"{"ok":true,"result":{"screen":"s1"}}"#, "s1"),
        (r#"{"ok":true,"result":{"text":"s2"}}"#, "s2"),
        (r#"{"ok":true,"result":{"output":"s3"}}"#, "s3"),
        (r#"{"ok":true,"result":{"content":"s4"}}"#, "s4"),
        (r#"{"ok":true,"result":"s5"}"#, "s5"),
    ] {
        assert_eq!(
            dispatch::orca_screen_text(&ok_out(body)).as_deref(),
            Some(expected),
            "{body}"
        );
    }

    assert!(dispatch::orca_screen_text(&ok_out(r#"{"ok":false,"error":{}}"#)).is_none());
    let failed = Output {
        code: Some(1),
        stdout: orca_read_tail_json("running", &[">"]),
        stderr: String::new(),
        timed_out: false,
    };
    assert!(dispatch::orca_screen_text(&failed).is_none());
}

#[test]
fn screen_idle_and_prompt_holds_compact_edge_cases() {
    let idle = sample_idle_tail().join("\n");
    assert!(dispatch::screen_is_idle_candidate(&idle));
    assert!(!dispatch::prompt_holds_compact(&idle));

    // 履歴の > /compact + 圧縮中 + 空プロンプト + ステータスバーに /compact 含むブランチ名
    let compacting = sample_compacting_tail().join("\n");
    assert!(!dispatch::screen_is_idle_candidate(&compacting));
    assert!(!dispatch::prompt_holds_compact(&compacting));

    // 複数行入力で 2 行目にテキストがある場合 -> アイドルではない
    let multiline_input = [
        "  前の応答です。",
        "────────────────────────────────────────────────────────────",
        ">",
        "  2行目の入力テキスト",
        "────────────────────────────────────────────────────────────",
        "📄top · Gemini 4 Neon (High) · sample-wt · owner/sample-repo · 48% left",
    ]
    .join("\n");
    assert!(!dispatch::screen_is_idle_candidate(&multiline_input));

    // Loading... / Thinking... (スピナー無し・大小文字混在) -> アイドルではない
    for indicator in ["Loading...", "THINKING...", "Press ESC to cancel"] {
        let busy = format!("{indicator}\n────────────\n>\n────────────\n");
        assert!(!dispatch::screen_is_idle_candidate(&busy), "{indicator}");
    }

    // モード切替時の空入力欄プレースホルダ (単一行・折り返し複数行・大小文字混在) -> アイドル扱い
    let auto_mode_idle = [
        "  最後の応答テキストです。",
        "────────────────────────────────────────────────────────────",
        "> Auto mode: edits & safe commands auto-approved (shift+tab to cycle)",
        "────────────────────────────────────────────────────────────",
        "📄top · Gemini 4 Neon (High) · sample-wt · owner/sample-repo · 48% left",
    ]
    .join("\n");
    assert!(dispatch::screen_is_idle_candidate(&auto_mode_idle));
    assert!(!dispatch::prompt_holds_compact(&auto_mode_idle));

    let wrapped_mode_idle = [
        "  最後の応答テキストです。",
        "────────────────────────────────────────────────────────────",
        "> Plan mode: read-only exploration",
        "  (Shift+Tab to cycle)",
        "────────────────────────────────────────────────────────────",
        "📄top · Gemini 4 Neon (High) · sample-wt · owner/sample-repo · 48% left",
    ]
    .join("\n");
    assert!(dispatch::screen_is_idle_candidate(&wrapped_mode_idle));

    // プレースホルダに似たユーザー入力は誤ってアイドル扱いにしない
    for typing in [
        "> draft message",
        "> How does (shift+tab to cycle)",
        "> Auto mode: edits (shift+tab to cycle) extra",
    ] {
        let screen = format!("  前の応答です。\n────────────\n{typing}\n────────────\n");
        assert!(!dispatch::screen_is_idle_candidate(&screen), "{typing}");
    }

    // 入力欄が空で区切り線の下のヒントに /compact がある場合 -> 追撃 Enter しない
    let footer_hint = [
        "────────────────────────────────────────────────────────────",
        ">",
        "────────────────────────────────────────────────────────────",
        "  Tip: run /compact to reduce context",
    ]
    .join("\n");
    assert!(!dispatch::prompt_holds_compact(&footer_hint));
}

#[test]
fn dispatch_orca_polls_screen_idle_sends_and_skips_retry_when_compacting() {
    let reads = RefCell::new(0usize);
    let exec = FakeExec::new(&["orca"], move |argv| {
        if argv.iter().any(|a| a == "read") {
            let mut n = reads.borrow_mut();
            *n += 1;
            if *n <= 2 {
                // 送信前: 連続 2 回アイドル (下にバックグラウンドタイマーあり)
                ok_out(&orca_read_tail_json("running", &sample_idle_tail()))
            } else {
                // 送信後: 履歴 > /compact + Compacting conversation… + 下に空 >
                ok_out(&orca_read_tail_json("running", &sample_compacting_tail()))
            }
        } else {
            ok_out(r#"{"ok":true,"result":{}}"#)
        }
    });
    let r = dispatch::run(
        &dispatch::Options {
            backend: Backend::Orca,
            target: "term_9".to_owned(),
        },
        &exec,
    );
    assert_eq!(r, DispatchOutcome::Sent);
    let calls = exec.calls();
    // read (1), read (2), send "/compact", read (verify)
    assert_eq!(calls.len(), 4);
    assert!(!calls.iter().any(|c| c.iter().any(|a| a == "wait")));
    assert!(calls[2].contains(&"/compact".to_owned()));
}

#[test]
fn dispatch_orca_retries_enter_once_when_compact_remains_in_tail() {
    let reads = RefCell::new(0usize);
    let exec = FakeExec::new(&["orca"], move |argv| {
        if argv.iter().any(|a| a == "read") {
            let mut n = reads.borrow_mut();
            *n += 1;
            if *n <= 2 {
                ok_out(&orca_read_tail_json("running", &sample_idle_tail()))
            } else {
                ok_out(&orca_read_tail_json(
                    "running",
                    &[
                        "────────────────────────────────────────────────────────────",
                        "> /compact",
                        "────────────────────────────────────────────────────────────",
                        "  /compact   Compact conversation history",
                        "📄top · Gemini 4 Neon (High) · sample-wt · owner/sample-repo · 48% left",
                    ],
                ))
            }
        } else {
            ok_out(r#"{"ok":true,"result":{}}"#)
        }
    });
    let r = dispatch::run(
        &dispatch::Options {
            backend: Backend::Orca,
            target: "term_9".to_owned(),
        },
        &exec,
    );
    assert_eq!(r, DispatchOutcome::SentWithRetryEnter);
    let calls = exec.calls();
    // read (1), read (2), send "/compact", read (verify), send "" --enter
    assert_eq!(calls.len(), 5);
    assert!(calls[4].contains(&"--enter".to_owned()));
}

#[test]
fn dispatch_orca_waits_for_two_consecutive_idle_reads_after_busy() {
    let reads = RefCell::new(0usize);
    let exec = FakeExec::new(&["orca"], move |argv| {
        if argv.iter().any(|a| a == "read") {
            let mut n = reads.borrow_mut();
            *n += 1;
            match *n {
                // 1 回目: 実行中
                1 => ok_out(&orca_read_tail_json(
                    "running",
                    &[
                        "⣾  Generating...",
                        "────────────────────────────────────────────────────────────",
                        ">",
                        "────────────────────────────────────────────────────────────",
                    ],
                )),
                // 2 回目: 一瞬アイドル、3 回目: 再び実行中 (連続カウントがリセットされる)
                2 => ok_out(&orca_read_tail_json("running", &sample_idle_tail())),
                3 => ok_out(&orca_read_tail_json(
                    "running",
                    &[
                        "⢿  Running command... 1s",
                        "└ Tip: Press esc to interrupt generation.",
                        "────────────────────────────────────────────────────────────",
                        ">",
                        "────────────────────────────────────────────────────────────",
                    ],
                )),
                // 4・5 回目: 連続 2 回アイドルで確定
                4 | 5 => ok_out(&orca_read_tail_json("running", &sample_idle_tail())),
                // 6 回目: 送信後確認
                _ => ok_out(&orca_read_tail_json("running", &sample_compacting_tail())),
            }
        } else {
            ok_out(r#"{"ok":true,"result":{}}"#)
        }
    });
    let r = dispatch::run(
        &dispatch::Options {
            backend: Backend::Orca,
            target: "term_9".to_owned(),
        },
        &exec,
    );
    assert_eq!(r, DispatchOutcome::Sent);
    let calls = exec.calls();
    // 5 reads + 1 send + 1 verify read = 7
    assert_eq!(calls.len(), 7);
    assert!(calls[5].contains(&"/compact".to_owned()));
}

#[test]
fn dispatch_orca_aborts_when_busy_or_user_typing() {
    let busy_screens: Vec<(&str, Vec<&str>)> = vec![
        (
            "running_command",
            vec![
                "⢿  Running command... 1s",
                "└ Tip: Press esc to interrupt generation.",
                "────────────────────────────────────────────────────────────",
                ">",
                "────────────────────────────────────────────────────────────",
                "📄top · Gemini 4 Neon (High) · sample-wt · owner/sample-repo · 91% left",
            ],
        ),
        (
            "generating",
            vec![
                "⣾  Generating...",
                "────────────────────────────────────────────────────────────",
                ">",
                "────────────────────────────────────────────────────────────",
            ],
        ),
        ("compacting", sample_compacting_tail()),
        (
            "user_typing",
            vec![
                "  前の応答です。",
                "────────────────────────────────────────────────────────────",
                "> draft message",
                "────────────────────────────────────────────────────────────",
                "📄top · Gemini 4 Neon (High) · sample-wt · owner/sample-repo · 48% left",
            ],
        ),
    ];

    for (label, screen) in busy_screens {
        let body = orca_read_tail_json("running", &screen);
        let exec = FakeExec::new(&["orca"], move |_| ok_out(&body));
        let r = dispatch::run(
            &dispatch::Options {
                backend: Backend::Orca,
                target: "term_9".to_owned(),
            },
            &exec,
        );
        assert_eq!(r, DispatchOutcome::NotIdle, "{label}");
        assert!(
            !exec.calls().iter().any(|c| c.iter().any(|a| a == "send")),
            "{label}: send should not be called"
        );
    }
}

#[test]
fn dispatch_orca_sends_when_idle_with_mode_placeholder() {
    let reads = RefCell::new(0usize);
    let exec = FakeExec::new(&["orca"], move |argv| {
        if argv.iter().any(|a| a == "read") {
            let mut n = reads.borrow_mut();
            *n += 1;
            if *n <= 2 {
                ok_out(&orca_read_tail_json(
                    "running",
                    &[
                        "  最後の応答テキストです。次の確認を待ちます。",
                        "────────────────────────────────────────────────────────────",
                        "> Auto mode: edits & safe commands auto-approved (shift+tab to cycle)",
                        "────────────────────────────────────────────────────────────",
                        "📄top · Gemini 4 Neon (High) · sample-wt · owner/sample-repo · 48% left",
                    ],
                ))
            } else {
                ok_out(&orca_read_tail_json("running", &sample_compacting_tail()))
            }
        } else {
            ok_out(r#"{"ok":true,"result":{}}"#)
        }
    });
    let r = dispatch::run(
        &dispatch::Options {
            backend: Backend::Orca,
            target: "term_9".to_owned(),
        },
        &exec,
    );
    assert_eq!(r, DispatchOutcome::Sent);
    let calls = exec.calls();
    assert_eq!(calls.len(), 4);
    assert!(calls[2].contains(&"/compact".to_owned()));
}

#[test]
fn dispatch_orca_aborts_immediately_when_terminal_exited() {
    let body = orca_read_tail_json("exited", &sample_idle_tail());
    let exec = FakeExec::new(&["orca"], move |_| ok_out(&body));
    let r = dispatch::run(
        &dispatch::Options {
            backend: Backend::Orca,
            target: "term_9".to_owned(),
        },
        &exec,
    );
    assert_eq!(r, DispatchOutcome::NotIdle);
    assert_eq!(exec.calls().len(), 1);
}

#[test]
fn dispatch_hc_polls_idle_and_uses_hc_keys() {
    let polls = RefCell::new(0usize);
    let exec = FakeExec::new(&["hc"], move |argv| {
        if argv.get(1).map(String::as_str) == Some("get") {
            let mut n = polls.borrow_mut();
            *n += 1;
            if *n == 1 {
                ok_out(r#"{"state":"live","status":{"state":"working"}}"#)
            } else {
                ok_out(r#"{"state":"live","status":{"state":"idle"}}"#)
            }
        } else if argv.get(1).map(String::as_str) == Some("read") {
            ok_out(r#"{"text":"> \n"}"#)
        } else {
            ok_out(r#"{"ok":true}"#)
        }
    });
    let r = dispatch::run(
        &dispatch::Options {
            backend: Backend::Hc,
            target: "t7".to_owned(),
        },
        &exec,
    );
    assert_eq!(r, DispatchOutcome::Sent);
    let calls = exec.calls();
    assert_eq!(
        calls[2],
        [
            "hc", "keys", "--json", "t7", "/", "c", "o", "m", "p", "a", "c", "t"
        ]
    );
    assert_eq!(calls[3], ["hc", "keys", "--json", "t7", "enter"]);
}

#[test]
fn dispatch_hc_aborts_when_blocked() {
    let exec = FakeExec::new(&["hc"], |_| {
        ok_out(r#"{"state":"live","status":{"state":"blocked"}}"#)
    });
    let r = dispatch::run(
        &dispatch::Options {
            backend: Backend::Hc,
            target: "t7".to_owned(),
        },
        &exec,
    );
    assert_eq!(r, DispatchOutcome::NotIdle);
    assert_eq!(exec.calls().len(), 1);
}
