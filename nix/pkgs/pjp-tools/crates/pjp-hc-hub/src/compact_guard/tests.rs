//! `compact_guard` の単体テスト。
//!
//! ## 確かめること
//!
//! - 反復崩壊検知 (強化 A): 10 文字以上の同一行 3 連続 (空行挟み含む) に加え、英数字・かな漢字を含み異なる非空白文字
//!   3 種以上・6 文字以上の同一フレーズ 4 連続・計 40 文字以上の行内反復 (行末途中切れ含む) を高速に検知し、
//!   コードフェンス内・Markdown テーブル区切り線・記号/装飾行・通常文・URL・パス・連番は誤検知しない
//! - `transcript.jsonl` 逆走査: 大容量ファイルや複数 `CHECKPOINT` を跨いで最新 `CHECKPOINT` 以降の直近最大 16 件の
//!   `PLANNER_RESPONSE` から `input_tokens + cache_read_tokens`・`content`・`tool_calls` を取得し、compaction 直後は
//!   `latest_planner() == None` になる
//! - ターン間ループ検知と 2 段階介入 (強化 B): 揮発キー (`toolSummary` 等) を除外した同一ツール 5 ステップ連続・
//!   2 ステップ周期 4 周期 (8 ステップ)・類似応答 (文字 3-gram Jaccard >= 0.75) 4 ステップ連続を検知し、
//!   Stage 1 で `injectSteps` (`systemMessage` + `user_markdown`) を注入、脱出時はリセット、さらに 3 ステップ継続で
//!   Stage 2 強制停止する。復旧コマンドと同一ステップ再復旧は通過させ、優先順位は強化 A > 強化 B > 早期警告
//! - 残量 % キャッシュ連携: 新鮮なキャッシュを最優先し、5 分超の古いキャッシュ・`CHECKPOINT` より古いキャッシュ・欠損時は
//!   `transcript.jsonl` のトークン数へフォールバックする
//! - `PreInvocation`: 残量 <=25% (未取得時 >=300k) で `invocationNum==0` のみ段階 debounce 警告を出し、`metadata.user_markdown` を
//!   付与する。compaction 後・残量回復後はリセット。反復検知時は全 `invocationNum`・subagent でも `terminationBehavior:"terminate"` で
//!   停止し、同一ステップでの無限再ブロックを防ぎ、`/compact`・`/clear`・`/new` は常に通す
//! - `Stop`: 常に `{"decision":"allow"}` を返す。ハブ (`~/o`・`~/h` 等) かつ端末環境変数ありのときのみ自動 `/compact` を起動。
//!   非ハブかつ `HC_TERMINAL_ID` あり (強化 C 案 C-2) で強化 A 反復崩壊または強化 B Stage 2 停止時は、重複抑止通過で
//!   `notify-parent` 裏プロセスを起動する
//! - `auto-compact` / `notify-parent` 裏プロセス: Orca/herdr 自動 `/compact` と、hc 子の異常停止時に親ハブの `state == "live"` と
//!   エージェント稼働を安全確認したうえで `hc send` で 1 回通知する挙動 (親なし・親終了・シェル前面・Windows 古い報告時の抑止含む)

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pjp_core::process::{Cmd, Output};
use serde_json::{Value, json};

use super::dispatch::{self, Backend, DispatchOutcome, Executor, NotifyOptions, NotifyOutcome};
use super::loop_detect::{self, LoopKind};
use super::repetition::RepetitionKind;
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
    assert_eq!(rep.kind, RepetitionKind::Line);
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
    let p = s.latest_planner().unwrap();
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
    assert!(s2.latest_planner().is_none());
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

// =========================================================================
// 強化 A: 行内 (インライン) 反復検知
// =========================================================================

#[test]
fn repetition_detects_inline_phrases_and_truncated_tail() {
    // 改行なし同一フレーズ 4 連続 (10 文字 × 4 = 40 文字)
    let inline = "確認中です。もう少々確認中です。もう少々確認中です。もう少々確認中です。もう少々";
    let rep = repetition::detect(inline).expect("行内反復を検知するはず");
    assert_eq!(rep.kind, RepetitionKind::Inline);
    assert_eq!(rep.count, 4);
    assert_eq!(rep.line, "確認中です。もう少々");

    // 英語の改行なし連打 (文中に埋め込み)
    let embedded = "Preface text: Waiting for update. Waiting for update. Waiting for update. Waiting for update. Done.";
    let rep = repetition::detect(embedded).expect("行中埋め込み反復を検知するはず");
    assert_eq!(rep.kind, RepetitionKind::Inline);
    assert!(rep.count >= 4);

    // 最大出力トークン到達による行末途中切れ: 9 文字 × 4 = 36 文字 + 先頭断片 5 文字 = 41 文字 >= 40
    let truncated =
        "処理を確認します。処理を確認します。処理を確認します。処理を確認します。処理を確認";
    let rep = repetition::detect(truncated).expect("行末途中切れを検知するはず");
    assert_eq!(rep.kind, RepetitionKind::Inline);
    assert_eq!(rep.count, 4);
    assert_eq!(rep.line, "処理を確認します。");

    // 10 文字 × 4 = 40 文字 + 途中切れ断片でも count は完全反復回数 4
    let truncated2 = "Waiting now. Waiting now. Waiting now. Waiting now. Wait";
    let rep = repetition::detect(truncated2).expect("英語途中切れを検知するはず");
    assert_eq!(rep.kind, RepetitionKind::Inline);
    assert_eq!(rep.count, 4);

    // 9 文字 × 4 = 36 文字のあとに途中切れでなく別テキストが続く場合 (合計 36 < 40) は検知しない
    let not_truncated =
        "処理を確認します。処理を確認します。処理を確認します。処理を確認します。別の文章です。";
    assert!(repetition::detect(not_truncated).is_none());

    // 3 回連続のみ (合計 45 文字でも 4 回未満) は検知しない
    let only_three =
        "長い文章のテスト確認です。長い文章のテスト確認です。長い文章のテスト確認です。";
    assert!(repetition::detect(only_three).is_none());
}

#[test]
fn repetition_inline_avoids_false_positives_and_handles_large_input_fast() {
    // 通常の日本語・英語文章
    let prose = "Antigravity CLI の compact-guard では行内反復とターン間ループを安全に検知し、通常の技術説明やコードレビューでは誤検知しません。";
    assert!(repetition::detect(prose).is_none());

    // URL・パス・連番
    let url = "https://example.com/api/v1/workspaces/project-alpha/pipelines/build-status/summary";
    assert!(repetition::detect(url).is_none());
    let path = "/home/user/workspace/project/src/modules/handler/validation/rules/default.rs";
    assert!(repetition::detect(path).is_none());
    let seq = "item_1, item_2, item_3, item_4, item_5, item_6, item_7, item_8, item_9, item_10";
    assert!(repetition::detect(seq).is_none());

    // 異なる非空白文字が 2 種以下・記号のみは除外
    assert!(repetition::detect(&"a".repeat(200)).is_none());
    assert!(repetition::detect(&"ab ".repeat(80)).is_none());
    assert!(repetition::detect(&"-=+= ".repeat(40)).is_none());
    assert!(repetition::detect("| --- | --- | --- | --- | --- | --- | --- | --- |").is_none());

    // コードフェンス内は除外
    let fenced = "```text\n確認中です。もう少々確認中です。もう少々確認中です。もう少々確認中です。もう少々\n```\n";
    assert!(repetition::detect(fenced).is_none());

    // 200 KB の長大行 (非反復・不適ラン・末尾反復) を高速に処理できること
    let mut big_normal = String::with_capacity(200_000);
    for i in 0..8_000 {
        big_normal.push_str(&format!("entry-{i:05}: value-ok; "));
    }
    let start = std::time::Instant::now();
    assert!(repetition::detect(&big_normal).is_none());
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "200KB normal line took {:?}",
        start.elapsed()
    );

    // 200 KB の単一文字連続 (最悪ケース回避)
    let big_aaa = "a".repeat(200_000);
    let start = std::time::Instant::now();
    assert!(repetition::detect(&big_aaa).is_none());
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "200KB repeated 'a' took {:?}",
        start.elapsed()
    );

    // 180 KB 通常テキストの末尾に行内反復が発生したケースも確実に検知
    let mut big_tail = big_normal;
    big_tail.push_str(&"確認中です。もう少々".repeat(5));
    let rep = repetition::detect(&big_tail).expect("長大行の末尾反復を検知するはず");
    assert_eq!(rep.kind, RepetitionKind::Inline);
    assert_eq!(rep.count, 5);
}

#[test]
fn pre_invocation_brake_message_distinguishes_line_and_inline_repetition() {
    let t = TempDir::new("cg-brake-inline");
    let brain = t.path().join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let tr = t.write(
        "transcript.jsonl",
        &format!(
            "{}\n",
            json!({
                "step_index": 12,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 5_000,
                "cache_read_tokens": 5_000,
                "content": "確認中です。もう少々確認中です。もう少々確認中です。もう少々確認中です。もう少々"
            })
        ),
    );
    let ctx = base_ctx(&t, 1_000);
    let input = json!({
        "hookEventName": "PreInvocation",
        "invocationNum": 2,
        "conversationId": "conv-inline",
        "rootConversationId": "conv-inline",
        "artifactDirectoryPath": brain.to_string_lossy(),
        "transcriptPath": tr.to_string_lossy(),
        "lastUserInput": "続けて"
    })
    .to_string();
    let out = pre_invocation(input.as_bytes(), &ctx);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["terminationBehavior"], "terminate");
    let msg = v["injectSteps"][0]["errorMessage"]["userMessage"]
        .as_str()
        .unwrap();
    assert!(msg.contains("同一フレーズの行内連続反復"), "{msg}");
}

// =========================================================================
// 強化 B: transcript 複数件収集・ターン間ループ検知・2 段階介入
// =========================================================================

#[test]
fn transcript_scan_collects_up_to_16_recent_planners_with_tool_calls() {
    let t = TempDir::new("cg-tr-16");
    let mut lines = Vec::new();
    // CHECKPOINT 前のステップは含まれない
    lines.push(
        json!({
            "step_index": 1,
            "type": "PLANNER_RESPONSE",
            "content": "before checkpoint",
            "tool_calls": [{"name": "run_command", "args": {"CommandLine": "\"old\""}}]
        })
        .to_string(),
    );
    lines.push(
        json!({
            "step_index": 2,
            "type": "CHECKPOINT",
            "created_at": "2026-12-26T00:00:00Z"
        })
        .to_string(),
    );
    // CHECKPOINT 後に 20 件の PLANNER_RESPONSE -> 直近 16 件 (step 7..=22) が昇順で残る
    for i in 0..20u64 {
        lines.push(
            json!({
                "step_index": 3 + i,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 1000,
                "cache_read_tokens": 2000,
                "content": format!("step {}", 3 + i),
                "tool_calls": [{
                    "name": "run_command",
                    "args": {
                        "CommandLine": format!("\"echo {}\"", 3 + i),
                        "toolSummary": format!("\"Summary {}\"", 3 + i)
                    }
                }]
            })
            .to_string(),
        );
    }
    let path = t.write("transcript.jsonl", &(lines.join("\n") + "\n"));
    let summary = transcript::scan(&path);
    assert_eq!(summary.checkpoint_step, 2);
    assert_eq!(
        summary.recent_planners.len(),
        transcript::MAX_RECENT_PLANNERS
    );
    assert_eq!(summary.recent_planners.first().unwrap().step_index, 7);
    assert_eq!(summary.recent_planners.last().unwrap().step_index, 22);
    assert_eq!(summary.latest_planner().unwrap().step_index, 22);
    assert_eq!(
        summary.latest_planner().unwrap().tool_calls[0].name,
        "run_command"
    );
}

fn planner_tool(step: u64, name: &str, args: Value) -> transcript::PlannerStep {
    transcript::PlannerStep {
        step_index: step,
        context_tokens: Some(10_000),
        text: String::new(),
        tool_calls: vec![transcript::ToolCall {
            name: name.to_owned(),
            args,
        }],
    }
}

fn planner_text(step: u64, text: &str) -> transcript::PlannerStep {
    transcript::PlannerStep {
        step_index: step,
        context_tokens: Some(10_000),
        text: text.to_owned(),
        tool_calls: Vec::new(),
    }
}

#[test]
fn loop_detect_catches_tool_repeat_ignores_volatile_args_and_avoids_paging_fp() {
    // toolSummary や空白差が変わっても CommandLine が同じなら 5 連続で検知
    let steps: Vec<_> = (1..=5)
        .map(|i| {
            planner_tool(
                i,
                "run_command",
                json!({
                    "CommandLine": if i % 2 == 0 { "\"gh  pr  checks\"" } else { "\"gh pr checks\"" },
                    "WaitMsBeforeAsync": format!("{}", 5000 + i * 100),
                    "toolSummary": format!("\"Poll CI attempt {i}\"")
                }),
            )
        })
        .collect();
    let hit = loop_detect::detect(&steps).expect("5 連続同一ツールを検知するはず");
    assert_eq!(hit.kind, LoopKind::ToolRepeat);
    assert_eq!(hit.count, 5);
    assert_eq!(hit.continuous_from_step, 1);

    // 4 連続では検知しない
    assert!(loop_detect::detect(&steps[..4]).is_none());

    // read_file のページング (StartLine/EndLine が異なる) は誤検知しない
    let paging: Vec<_> = (1..=6)
        .map(|i| {
            planner_tool(
                i,
                "read_file",
                json!({
                    "Path": "\"/repo/src/main.rs\"",
                    "StartLine": (i - 1) * 200 + 1,
                    "EndLine": i * 200
                }),
            )
        })
        .collect();
    assert!(loop_detect::detect(&paging).is_none());

    // 別ファイル編集は誤検知しない
    let edits: Vec<_> = (1..=6)
        .map(|i| {
            planner_tool(
                i,
                "edit_file",
                json!({
                    "Path": format!("\"/repo/src/file_{i}.rs\""),
                    "Target": "\"old\"",
                    "Replacement": "\"new\""
                }),
            )
        })
        .collect();
    assert!(loop_detect::detect(&edits).is_none());
}

#[test]
fn loop_detect_catches_tool_cycle2_and_similar_responses() {
    // 2 ステップ周期 (A, B) × 4 周期 = 8 ステップ
    let mut cycle = Vec::new();
    for i in 1..=8u64 {
        if i % 2 == 1 {
            cycle.push(planner_tool(
                i,
                "run_command",
                json!({"CommandLine": "\"hc get t1 --json\"", "toolSummary": format!("\"get {i}\"")}),
            ));
        } else {
            cycle.push(planner_tool(
                i,
                "run_command",
                json!({"CommandLine": "\"hc read t1 --lines 20\"", "toolSummary": format!("\"read {i}\"")}),
            ));
        }
    }
    assert!(loop_detect::detect(&cycle[..7]).is_none());
    let hit = loop_detect::detect(&cycle).expect("4 周期 (8 ステップ) を検知するはず");
    assert_eq!(hit.kind, LoopKind::ToolCycle2);
    assert_eq!(hit.count, 8);
    assert_eq!(hit.continuous_from_step, 1);

    // 9 ステップ目 (奇数位相) でも continuous_from_step == 1 のまま継続検知
    cycle.push(planner_tool(
        9,
        "run_command",
        json!({"CommandLine": "\"hc get t1 --json\""}),
    ));
    let hit9 = loop_detect::detect(&cycle).expect("9 ステップ目も継続検知するはず");
    assert_eq!(hit9.kind, LoopKind::ToolCycle2);
    assert_eq!(hit9.count, 9);
    assert_eq!(hit9.continuous_from_step, 1);

    // 類似応答 4 ステップ連続 (文字 3-gram Jaccard >= 0.75)
    let sim_steps = vec![
        planner_text(
            1,
            "まだビルドが完了していないため、少し待ってから状態を再確認します。(1回目)",
        ),
        planner_text(
            2,
            "まだビルドが完了していないため、少し待ってから状態を再確認します。(2回目)",
        ),
        planner_text(
            3,
            "まだビルドが完了していないため、少し待ってから状態を再確認します。(3回目)",
        ),
        planner_text(
            4,
            "まだビルドが完了していないため、少し待ってから状態を再確認します。(4回目)",
        ),
    ];
    assert!(loop_detect::detect(&sim_steps[..3]).is_none());
    let hit = loop_detect::detect(&sim_steps).expect("類似応答 4 連続を検知するはず");
    assert_eq!(hit.kind, LoopKind::SimilarResponse);
    assert_eq!(hit.count, 4);
    assert_eq!(hit.continuous_from_step, 1);

    // 明確に異なる応答 (Jaccard < 0.75) は誤検知しない
    let diff_steps = vec![
        planner_text(1, "src/foo.rs を読み込んで構成を把握しました。"),
        planner_text(2, "tests/bar.rs にユニットテストを追加しています。"),
        planner_text(3, "clippy の警告を修正して再度フォーマットを確認します。"),
        planner_text(4, "全テストが通過したので PR の本文を準備します。"),
    ];
    assert!(loop_detect::detect(&diff_steps).is_none());

    // 異なる応答・短すぎる応答 (15 文字未満)・コードフェンスのみは検知しない
    let short_steps = vec![
        planner_text(1, "了解しました。"),
        planner_text(2, "了解しました。"),
        planner_text(3, "了解しました。"),
        planner_text(4, "了解しました。"),
    ];
    assert!(loop_detect::detect(&short_steps).is_none());

    let fenced_only = vec![
        planner_text(1, "```sh\necho identical long command text here\n```"),
        planner_text(2, "```sh\necho identical long command text here\n```"),
        planner_text(3, "```sh\necho identical long command text here\n```"),
        planner_text(4, "```sh\necho identical long command text here\n```"),
    ];
    assert!(loop_detect::detect(&fenced_only).is_none());
}

#[test]
fn pre_invocation_loop_two_stage_intervention_reset_terminate_and_recovery() {
    let t = TempDir::new("cg-loop-2stage");
    let brain = t.path().join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let tr = t.path().join("transcript.jsonl");
    let ctx = base_ctx(&t, 2_000);
    // 残量低下も同時に発生させ、優先順位 (強化 B > 残量警告) も確認する
    write_cache(ctx.state_dir.as_ref().unwrap(), "conv-loop", 10.0, 1_990);

    let write_poll_steps = |steps: &[u64], extra: Option<(u64, &str)>| {
        let mut lines = Vec::new();
        for &s in steps {
            lines.push(
                json!({
                    "step_index": s,
                    "type": "PLANNER_RESPONSE",
                    "input_tokens": 1000,
                    "cache_read_tokens": 1000,
                    "content": "",
                    "tool_calls": [{"name": "run_command", "args": {"CommandLine": "\"gh pr checks\"", "toolSummary": format!("\"poll {s}\"")}}]
                })
                .to_string(),
            );
        }
        if let Some((s, cmd)) = extra {
            lines.push(
                json!({
                    "step_index": s,
                    "type": "PLANNER_RESPONSE",
                    "input_tokens": 1000,
                    "cache_read_tokens": 1000,
                    "content": "",
                    "tool_calls": [{"name": "run_command", "args": {"CommandLine": format!("\"{cmd}\"")}}]
                })
                .to_string(),
            );
        }
        std::fs::write(&tr, lines.join("\n") + "\n").unwrap();
    };

    let req = |inv: u64, user: &str, root: &str| {
        json!({
            "hookEventName": "PreInvocation",
            "invocationNum": inv,
            "conversationId": "conv-loop",
            "rootConversationId": root,
            "artifactDirectoryPath": brain.to_string_lossy(),
            "transcriptPath": tr.to_string_lossy(),
            "lastUserInput": user
        })
        .to_string()
    };

    // 5 ステップ連続 -> Stage 1 強制注入 (terminationBehavior なし、user_markdown あり、残量警告より優先)
    write_poll_steps(&[1, 2, 3, 4, 5], None);
    let out_s1 = pre_invocation(req(0, "続けて", "conv-loop").as_bytes(), &ctx);
    let v1: Value = serde_json::from_str(&out_s1).unwrap();
    assert!(v1.get("terminationBehavior").is_none());
    let sm = &v1["injectSteps"][0]["systemMessage"];
    assert!(
        sm["systemMessage"]
            .as_str()
            .unwrap()
            .contains("ポーリングを止め")
    );
    assert!(
        sm["metadata"]["user_markdown"]
            .as_str()
            .unwrap()
            .contains("Stage 1")
    );

    // 6 ステップ目で別操作へ脱出 -> Stage 1 状態がリセットされる
    write_poll_steps(&[1, 2, 3, 4, 5], Some((6, "git log -n 5")));
    let out_break = pre_invocation(req(1, "続けて", "conv-loop").as_bytes(), &ctx);
    assert_eq!(out_break, EMPTY_JSON);

    // 新たに 5 ステップ連続 (7..=11) -> リセット済みなので再び Stage 1 から始まる (subagent でも動作)
    write_poll_steps(&[7, 8, 9, 10, 11], None);
    let out_s1_again = pre_invocation(req(3, "続けて", "parent-conv").as_bytes(), &ctx);
    let v1b: Value = serde_json::from_str(&out_s1_again).unwrap();
    assert!(v1b.get("terminationBehavior").is_none());
    assert!(
        v1b["injectSteps"][0]["systemMessage"]["metadata"]["user_markdown"]
            .as_str()
            .unwrap()
            .contains("Stage 1")
    );

    // Stage 1 後に 1・2 ステップ継続 (12, 13) -> まだ Stage 2 停止しない
    write_poll_steps(&[7, 8, 9, 10, 11, 12], None);
    assert_eq!(
        pre_invocation(req(4, "続けて", "parent-conv").as_bytes(), &ctx),
        EMPTY_JSON
    );
    write_poll_steps(&[7, 8, 9, 10, 11, 12, 13], None);
    assert_eq!(
        pre_invocation(req(5, "続けて", "parent-conv").as_bytes(), &ctx),
        EMPTY_JSON
    );

    // 3 ステップ目継続 (14) -> Stage 2 強制停止!
    write_poll_steps(&[7, 8, 9, 10, 11, 12, 13, 14], None);
    let out_s2 = pre_invocation(req(6, "続けて", "parent-conv").as_bytes(), &ctx);
    let v2: Value = serde_json::from_str(&out_s2).unwrap();
    assert_eq!(v2["terminationBehavior"], "terminate");
    assert!(
        v2["injectSteps"][0]["errorMessage"]["userMessage"]
            .as_str()
            .unwrap()
            .contains("継続したため停止しました")
    );

    // 同一ステップ (14) でユーザーが復旧プロンプトを送ったときは永久ブロックせず 1 回通す
    assert_eq!(
        pre_invocation(req(0, "別手段で調査して", "parent-conv").as_bytes(), &ctx),
        EMPTY_JSON
    );

    // /compact・/clear・/new・/exit は常にバイパス
    write_poll_steps(&[7, 8, 9, 10, 11, 12, 13, 14, 15], None);
    for cmd in ["/compact", "/clear", "/new", "/exit"] {
        assert_eq!(
            pre_invocation(req(0, cmd, "conv-loop").as_bytes(), &ctx),
            EMPTY_JSON,
            "{cmd}"
        );
    }
}

// =========================================================================
// 強化 C 案 C-2: hc 子エージェント停止時の親ハブ即座異常通知
// =========================================================================

#[test]
fn stop_spawns_notify_parent_for_hc_child_on_repetition_or_stage2_with_dedup() {
    let t = TempDir::new("cg-stop-child-notify");
    let brain = t.path().join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let tr = t.path().join("transcript.jsonl");
    let child_cwd = t.path().join("worktree/project");
    std::fs::create_dir_all(&child_cwd).unwrap();

    let mut ctx = base_ctx(&t, 3_000);
    ctx.hc_terminal_id = Some("t5s".to_owned());
    let spawner = RecordingSpawner::new();

    let stop_req = |conv: &str, root: &str, reason: &str, user: &str| {
        json!({
            "hookEventName": "Stop",
            "terminationReason": reason,
            "conversationId": conv,
            "rootConversationId": root,
            "artifactDirectoryPath": brain.to_string_lossy(),
            "transcriptPath": tr.to_string_lossy(),
            "lastUserInput": user,
            "cwd": child_cwd.to_string_lossy()
        })
        .to_string()
    };

    // 通常応答 (異常なし) かつ低残量でも、子は自動 /compact も親通知も出さない
    std::fs::write(
        &tr,
        format!(
            "{}\n",
            json!({
                "step_index": 5,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 50_000,
                "cache_read_tokens": 350_000,
                "content": "通常の応答です。"
            })
        ),
    )
    .unwrap();
    assert_eq!(
        stop(
            stop_req("conv-c", "conv-c", "NO_TOOL_CALL", "続けて").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // 強化 A (行内反復) で停止 -> notify-parent を起動 (auto-compact は絶対に起動しない)
    std::fs::write(
        &tr,
        format!(
            "{}\n",
            json!({
                "step_index": 6,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 10_000,
                "cache_read_tokens": 10_000,
                "content": "確認中です。もう少々確認中です。もう少々確認中です。もう少々確認中です。もう少々"
            })
        ),
    )
    .unwrap();
    assert_eq!(
        stop(
            stop_req("conv-c", "conv-c", "HOOK_TERMINATED", "続けて").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    let spawned = spawner.take();
    assert_eq!(spawned.len(), 1);
    let args: Vec<String> = spawned[0]
        .get_args()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args[0], "compact-guard");
    assert_eq!(args[1], "notify-parent");
    assert_eq!(args[2], "--terminal");
    assert_eq!(args[3], "t5s");
    assert_eq!(args[4], "--reason");
    assert!(args[5].contains("行内連続反復"), "{}", args[5]);

    // クールダウン内 (180 秒未満) は再通知しない
    ctx.now_secs = 3_100;
    assert_eq!(
        stop(
            stop_req("conv-c", "conv-c", "HOOK_TERMINATED", "続けて").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // クールダウン経過後も同一 (checkpoint, step) では二重通知しない
    ctx.now_secs = 3_500;
    assert_eq!(
        stop(
            stop_req("conv-c", "conv-c", "HOOK_TERMINATED", "続けて").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // 強化 B Stage 2 で停止した新ステップ (step 14) -> 親通知が起動する
    let mut loop_lines = Vec::new();
    for s in 7..=11u64 {
        loop_lines.push(
            json!({
                "step_index": s,
                "type": "PLANNER_RESPONSE",
                "content": "",
                "tool_calls": [{"name": "run_command", "args": {"CommandLine": "\"gh pr checks\""}}]
            })
            .to_string(),
        );
    }
    std::fs::write(&tr, loop_lines.join("\n") + "\n").unwrap();
    // Stage 1 発火
    let pre_req = json!({
        "hookEventName": "PreInvocation",
        "invocationNum": 1,
        "conversationId": "conv-c",
        "rootConversationId": "conv-c",
        "artifactDirectoryPath": brain.to_string_lossy(),
        "transcriptPath": tr.to_string_lossy(),
        "lastUserInput": "続けて"
    })
    .to_string();
    let _ = pre_invocation(pre_req.as_bytes(), &ctx);
    // 3 ステップ継続 -> Stage 2 発火
    for s in 12..=14u64 {
        loop_lines.push(
            json!({
                "step_index": s,
                "type": "PLANNER_RESPONSE",
                "content": "",
                "tool_calls": [{"name": "run_command", "args": {"CommandLine": "\"gh pr checks\""}}]
            })
            .to_string(),
        );
    }
    std::fs::write(&tr, loop_lines.join("\n") + "\n").unwrap();
    let s2_out = pre_invocation(pre_req.as_bytes(), &ctx);
    let s2_v: Value = serde_json::from_str(&s2_out).unwrap();
    assert_eq!(s2_v["terminationBehavior"], "terminate");

    // subagent・USER_CANCELED・/compact は親通知しない
    assert_eq!(
        stop(
            stop_req("sub-c", "conv-c", "HOOK_TERMINATED", "続けて").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());
    assert_eq!(
        stop(
            stop_req("conv-c", "conv-c", "USER_CANCELED", "続けて").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());
    assert_eq!(
        stop(
            stop_req("conv-c", "conv-c", "HOOK_TERMINATED", "/compact").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    assert!(spawner.take().is_empty());

    // 通常停止で Stage 2 停止を検知 -> notify-parent が起動
    assert_eq!(
        stop(
            stop_req("conv-c", "conv-c", "HOOK_TERMINATED", "続けて").as_bytes(),
            &ctx,
            &spawner
        ),
        ALLOW_JSON
    );
    let spawned2 = spawner.take();
    assert_eq!(spawned2.len(), 1);
    let args2: Vec<String> = spawned2[0]
        .get_args()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args2[1], "notify-parent");
    assert!(args2[5].contains("同一ツール呼び出し"), "{}", args2[5]);
}

#[test]
fn stop_hub_keeps_auto_compact_and_does_not_notify_parent() {
    let t = TempDir::new("cg-stop-hub-keeps-ac");
    let brain = t.path().join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let hub_cwd = t.path().join("home/h");
    std::fs::create_dir_all(&hub_cwd).unwrap();
    let tr = t.write(
        "transcript.jsonl",
        &format!(
            "{}\n",
            json!({
                "step_index": 20,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 10_000,
                "cache_read_tokens": 10_000,
                "content": "確認中です。もう少々確認中です。もう少々確認中です。もう少々確認中です。もう少々"
            })
        ),
    );
    let mut ctx = base_ctx(&t, 4_000);
    ctx.hc_terminal_id = Some("t1".to_owned());
    let spawner = RecordingSpawner::new();
    let payload = json!({
        "hookEventName": "Stop",
        "terminationReason": "HOOK_TERMINATED",
        "conversationId": "conv-hub",
        "rootConversationId": "conv-hub",
        "artifactDirectoryPath": brain.to_string_lossy(),
        "transcriptPath": tr.to_string_lossy(),
        "lastUserInput": "続けて",
        "cwd": hub_cwd.to_string_lossy()
    })
    .to_string();
    assert_eq!(stop(payload.as_bytes(), &ctx, &spawner), ALLOW_JSON);
    let spawned = spawner.take();
    assert_eq!(spawned.len(), 1);
    assert_eq!(
        spawned[0].get_args(),
        [
            "compact-guard",
            "auto-compact",
            "--backend",
            "hc",
            "--target",
            "t1"
        ]
    );
}

struct FakeWinExec {
    inner: FakeExec,
    descendants: Vec<String>,
}

impl Executor for FakeWinExec {
    fn which(&self, name: &str) -> Option<PathBuf> {
        self.inner.which(name)
    }

    fn run(&self, cmd: &Cmd) -> Option<Output> {
        self.inner.run(cmd)
    }

    fn sleep(&self, d: Duration) {
        self.inner.sleep(d);
    }

    fn windows(&self) -> bool {
        true
    }

    fn descendant_names(&self, _pid: u32) -> std::io::Result<Vec<String>> {
        Ok(self.descendants.clone())
    }
}

#[test]
fn dispatch_notify_parent_sends_when_parent_agent_live_and_suppresses_unsafe_cases() {
    let opts = NotifyOptions {
        terminal: "t5s".to_owned(),
        reason: "同一ツール呼び出しの連続反復 (8 ステップ連続: run_command)".to_owned(),
    };

    // 1. 正常系: 親あり・親 live かつエージェント稼働中 -> hc send で 1 回通知
    let exec_ok = FakeExec::new(&["hc"], |argv| match argv.get(1).map(String::as_str) {
        Some("get") if argv.get(2).map(String::as_str) == Some("t5s") => ok_out(
            &json!({
                "address": "t5s",
                "parent": "win/t10",
                "state": "live",
                "labels": {"pjp.letter": "A", "pjp.ticket": "ABC-999"}
            })
            .to_string(),
        ),
        Some("get") if argv.get(2).map(String::as_str) == Some("win/t10") => ok_out(
            &json!({
                "address": "win/t10",
                "state": "live",
                "foreground": {"name": "pwsh.exe", "argv": ["pwsh.exe"], "pid": 100},
                "status": {"app": "antigravity", "state": "idle"}
            })
            .to_string(),
        ),
        Some("send") => ok_out(r#"{"started":true,"status":"idle"}"#),
        _ => ok_out("{}"),
    });
    assert_eq!(
        dispatch::notify_parent(&opts, &exec_ok),
        NotifyOutcome::Sent
    );
    let calls = exec_ok.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[2][0], "hc");
    assert_eq!(calls[2][1], "send");
    assert_eq!(calls[2][2], "--json");
    assert_eq!(calls[2][3], "win/t10");
    assert_eq!(calls[2][4], "--");
    assert!(
        calls[2][5].contains("子 A (ABC-999 / t5s)"),
        "{}",
        calls[2][5]
    );
    assert!(calls[2][5].contains("pjp child read A"), "{}", calls[2][5]);
    assert!(calls[2][5].contains("/compact"), "{}", calls[2][5]);

    // 2. 親なし (通常会話: parent == null) -> 何もしない
    let exec_no_parent = FakeExec::new(&["hc"], |_| {
        ok_out(r#"{"address":"t5s","parent":null,"state":"live"}"#)
    });
    assert_eq!(
        dispatch::notify_parent(&opts, &exec_no_parent),
        NotifyOutcome::NoParent
    );
    assert_eq!(exec_no_parent.calls().len(), 1);

    // 3. 親が終了済み -> 送信しない
    let exec_parent_finished = FakeExec::new(&["hc"], |argv| {
        if argv.get(2).map(String::as_str) == Some("t5s") {
            ok_out(r#"{"address":"t5s","parent":"t1","state":"live"}"#)
        } else {
            ok_out(r#"{"address":"t1","state":"finished","exit_code":0,"status":null}"#)
        }
    });
    assert_eq!(
        dispatch::notify_parent(&opts, &exec_parent_finished),
        NotifyOutcome::ParentNotRunning
    );
    assert_eq!(exec_parent_finished.calls().len(), 2);

    // 4. 親がシェル前面かつ OSC 7501 報告なし -> 送信しない
    let exec_parent_shell = FakeExec::new(&["hc"], |argv| {
        if argv.get(2).map(String::as_str) == Some("t5s") {
            ok_out(r#"{"address":"t5s","parent":"t1","state":"live"}"#)
        } else {
            ok_out(
                r#"{"address":"t1","state":"live","foreground":{"name":"bash","argv":["/bin/bash"],"pid":42},"status":null}"#,
            )
        }
    });
    assert_eq!(
        dispatch::notify_parent(&opts, &exec_parent_shell),
        NotifyOutcome::ParentNotRunning
    );
    assert_eq!(exec_parent_shell.calls().len(), 2);

    // 5. Windows 手元の親端末で古い status 報告が残った pwsh (子孫にエージェントなし) -> 送信抑止
    let exec_win_stale = FakeWinExec {
        inner: FakeExec::new(&["hc"], |argv| {
            if argv.get(2).map(String::as_str) == Some("t5s") {
                ok_out(r#"{"address":"t5s","parent":"t10","state":"live"}"#)
            } else {
                ok_out(
                    r#"{"address":"t10","state":"live","foreground":{"name":"pwsh.exe","argv":["pwsh.exe"],"pid":999},"status":{"app":"antigravity","state":"idle"}}"#,
                )
            }
        }),
        descendants: vec!["conhost.exe".to_owned()],
    };
    assert_eq!(
        dispatch::notify_parent(&opts, &exec_win_stale),
        NotifyOutcome::ParentNotRunning
    );

    // 6. Windows 手元の親端末で子孫に agy.exe がいる -> 送信成功
    let exec_win_live = FakeWinExec {
        inner: FakeExec::new(&["hc"], |argv| match argv.get(1).map(String::as_str) {
            Some("get") if argv.get(2).map(String::as_str) == Some("t5s") => {
                ok_out(r#"{"address":"t5s","parent":"t10","state":"live"}"#)
            }
            Some("get") => ok_out(
                r#"{"address":"t10","state":"live","foreground":{"name":"pwsh.exe","argv":["pwsh.exe"],"pid":999},"status":null}"#,
            ),
            Some("send") => ok_out(r#"{"started":true}"#),
            _ => ok_out("{}"),
        }),
        descendants: vec!["agy.exe".to_owned()],
    };
    assert_eq!(
        dispatch::notify_parent(&opts, &exec_win_live),
        NotifyOutcome::Sent
    );
}
