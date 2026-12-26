//! `pjp hub compact-guard` の結合テスト (実バイナリ `pjp-hub`)。
//!
//! ## 確かめること
//!
//! - `pre-invocation` は stdin に不正 JSON を渡しても終了コード 0 で `{}` を返す (fail-open)
//! - `pre-invocation` は残量キャッシュ <= 25% で `injectSteps` (systemMessage + metadata.user_markdown) を返し、
//!   直近応答の反復崩壊で `terminationBehavior: "terminate"` を返す
//! - `stop` は常に終了コード 0 で `{"decision":"allow"}` を返す

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn run_hub_stdin(home: &std::path::Path, args: &[&str], stdin_body: &str) -> (i32, String) {
    let mut child = Command::new(common::HUB)
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env_remove("HC_TERMINAL_ID")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin_body.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn compact_guard_cli_pre_invocation_and_stop() {
    let sb = common::Sandbox::new("compact-guard-cli");
    let home = &sb.home;

    // 不正 JSON でも fail-open (exit 0)
    let (code, stdout) = run_hub_stdin(home, &["compact-guard", "pre-invocation"], "not json");
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "{}");

    let (code, stdout) = run_hub_stdin(home, &["compact-guard", "stop"], "not json");
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), r#"{"decision":"allow"}"#);

    // 残量キャッシュ 20% で早期警告が出る
    let brain = home.join("brain");
    std::fs::create_dir_all(&brain).unwrap();
    let cache_dir = home.join(".local/state/pjp/agy-context");
    std::fs::create_dir_all(&cache_dir).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    std::fs::write(
        cache_dir.join("sess-cli-1.json"),
        json!({
            "session_id": "sess-cli-1",
            "remaining_percentage": 20.0,
            "updated_at": now
        })
        .to_string(),
    )
    .unwrap();

    let tr = brain.join("transcript.jsonl");
    std::fs::write(
        &tr,
        format!(
            "{}\n",
            json!({"step_index": 5, "type": "PLANNER_RESPONSE", "input_tokens": 1000, "cache_read_tokens": 1000, "content": "ok"})
        ),
    )
    .unwrap();

    let payload = json!({
        "hookEventName": "PreInvocation",
        "invocationNum": 0,
        "conversationId": "sess-cli-1",
        "rootConversationId": "sess-cli-1",
        "artifactDirectoryPath": brain.to_string_lossy(),
        "transcriptPath": tr.to_string_lossy(),
        "lastUserInput": "続けて"
    })
    .to_string();
    let (code, stdout) = run_hub_stdin(home, &["compact-guard", "pre-invocation"], &payload);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert!(
        v["injectSteps"][0]["systemMessage"]["metadata"]["user_markdown"]
            .as_str()
            .unwrap()
            .contains("残量 20%")
    );

    // 反復崩壊時は terminationBehavior: "terminate"
    std::fs::write(
        &tr,
        format!(
            "{}\n",
            json!({
                "step_index": 6,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 1000,
                "cache_read_tokens": 1000,
                "content": "同じ定型文を繰り返します。\n同じ定型文を繰り返します。\n同じ定型文を繰り返します。"
            })
        ),
    )
    .unwrap();
    let (code, stdout) = run_hub_stdin(home, &["compact-guard", "pre-invocation"], &payload);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(v["terminationBehavior"], "terminate");

    // 強化 A (行内反復) でも terminationBehavior: "terminate"
    std::fs::write(
        &tr,
        format!(
            "{}\n",
            json!({
                "step_index": 7,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 1000,
                "cache_read_tokens": 1000,
                "content": "確認中です。もう少々確認中です。もう少々確認中です。もう少々確認中です。もう少々"
            })
        ),
    )
    .unwrap();
    let (code, stdout) = run_hub_stdin(home, &["compact-guard", "pre-invocation"], &payload);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(v["terminationBehavior"], "terminate");
    assert!(
        v["injectSteps"][0]["errorMessage"]["userMessage"]
            .as_str()
            .unwrap()
            .contains("行内連続反復")
    );

    // 強化 B (同一ツール 5 連続) -> Stage 1 注入、3 ステップ継続 -> Stage 2 強制停止
    let mut loop_lines: Vec<String> = (10..=14u64)
        .map(|s| {
            json!({
                "step_index": s,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 1000,
                "cache_read_tokens": 1000,
                "content": "",
                "tool_calls": [{"name": "run_command", "args": {"CommandLine": "\"gh pr checks\""}}]
            })
            .to_string()
        })
        .collect();
    std::fs::write(&tr, loop_lines.join("\n") + "\n").unwrap();
    let (code, stdout) = run_hub_stdin(home, &["compact-guard", "pre-invocation"], &payload);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert!(v.get("terminationBehavior").is_none());
    assert!(
        v["injectSteps"][0]["systemMessage"]["metadata"]["user_markdown"]
            .as_str()
            .unwrap()
            .contains("Stage 1")
    );

    for s in 15..=17u64 {
        loop_lines.push(
            json!({
                "step_index": s,
                "type": "PLANNER_RESPONSE",
                "input_tokens": 1000,
                "cache_read_tokens": 1000,
                "content": "",
                "tool_calls": [{"name": "run_command", "args": {"CommandLine": "\"gh pr checks\""}}]
            })
            .to_string(),
        );
    }
    std::fs::write(&tr, loop_lines.join("\n") + "\n").unwrap();
    let (code, stdout) = run_hub_stdin(home, &["compact-guard", "pre-invocation"], &payload);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(v["terminationBehavior"], "terminate");
}
