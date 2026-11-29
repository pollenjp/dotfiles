//! Windows の Antigravity (`agy`) の PreToolUse フック用アダプタ (`dotfiles-agy.exe agy-hook <名前>`)。
//!
//! Linux の `nix/files/agy/hooks/agy-pretool-adapter.sh` に当たる。Antigravity が stdin に渡す camelCase の
//! PreToolUse JSON を Claude Code 形式 (snake_case) へ変換して既存の Rust guard (`crate::hooks::run`) へ渡し、
//! `permissionDecision == "deny"` のときだけ `{"decision":"deny","reason":"..."}\n` を返す。
//! それ以外 (許可・沈黙・対象外ツール・不正 JSON・未知の guard 名) は常に `{"decision":"allow"}\n` を返す。

use crate::hooks::{self, field};
use crate::process::Sys;
use serde_json::{Value, json};
use std::path::PathBuf;

/// Windows の Antigravity に登録する guard 名 (4 件)
pub const NAMES: [&str; 4] = [
    "docs-guard",
    "gist-guard",
    "install-iac-guard",
    "xref-guard",
];

/// allow の JSON 1 行
pub const ALLOW_JSON: &str = "{\"decision\":\"allow\"}\n";

/// Antigravity の PreToolUse フックを実行し、stdout へ出す JSON 1 行 (改行付き) を返す。
pub fn run(name: &str, raw: &str, sys: &dyn Sys) -> String {
    if !NAMES.contains(&name) {
        return ALLOW_JSON.to_string();
    }
    let Ok(input) = serde_json::from_str::<Value>(raw) else {
        return ALLOW_JSON.to_string();
    };
    let Some(claude_input) = to_claude_input(&input) else {
        return ALLOW_JSON.to_string();
    };
    let Ok(claude_raw) = serde_json::to_string(&claude_input) else {
        return ALLOW_JSON.to_string();
    };
    let Some(answer) = hooks::run(name, &claude_raw, sys) else {
        return ALLOW_JSON.to_string();
    };
    let Ok(parsed) = serde_json::from_str::<Value>(answer.trim()) else {
        return ALLOW_JSON.to_string();
    };
    if field(&parsed, &["hookSpecificOutput", "permissionDecision"]) == "deny" {
        let reason = field(&parsed, &["hookSpecificOutput", "permissionDecisionReason"]);
        return format!("{}\n", json!({ "decision": "deny", "reason": reason }));
    }
    ALLOW_JSON.to_string()
}

/// パス文字列が絶対パスか (Unix の `/` 始まり・Windows のドライブレターや UNC `\\` 始まり)。
fn is_abs_str(p: &str) -> bool {
    if p.starts_with('/') || p.starts_with('\\') {
        return true;
    }
    let bytes = p.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// 相対パスを `cwd` 基準で解決する。絶対パスまたは `cwd` 空ならそのまま返す。
fn resolve_path(p: &str, cwd: &str) -> String {
    if p.is_empty() || is_abs_str(p) || cwd.is_empty() {
        return p.to_string();
    }
    if cwd.contains('\\') {
        let base = cwd.trim_end_matches(['\\', '/']);
        let rel = p.replace('/', "\\");
        format!("{base}\\{rel}")
    } else if cwd.starts_with('/') {
        let base = cwd.trim_end_matches('/');
        format!("{base}/{p}")
    } else {
        PathBuf::from(cwd).join(p).to_string_lossy().into_owned()
    }
}

/// MCP ツール名を `gist-guard` が認識する `mcp__<...>` の形へ正規化する。
fn norm_mcp(name: &str) -> String {
    if name.starts_with("mcp__") {
        name.to_string()
    } else if let Some(rest) = name.strip_prefix("mcp_") {
        format!("mcp__{rest}")
    } else {
        format!("mcp__{name}")
    }
}

/// Antigravity の PreToolUse 入力 (camelCase) を Claude Code の PreToolUse 入力 (snake_case) へ変換する。
pub fn to_claude_input(input: &Value) -> Option<Value> {
    let tc = input.get("toolCall")?.as_object()?;
    let cwd = field(input, &["cwd"]);
    let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
    let args = tc.get("args").cloned().unwrap_or_else(|| json!({}));

    match name {
        "write_file" => {
            let p = field(&args, &["Path"]);
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": "Write",
                "cwd": cwd,
                "tool_input": { "file_path": resolve_path(&p, &cwd) }
            }))
        }
        "edit_file" => {
            let p = field(&args, &["Path"]);
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": "Edit",
                "cwd": cwd,
                "tool_input": { "file_path": resolve_path(&p, &cwd) }
            }))
        }
        "write_to_file" => {
            let p = field(&args, &["TargetFile"]);
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": "Write",
                "cwd": cwd,
                "tool_input": { "file_path": resolve_path(&p, &cwd) }
            }))
        }
        "replace_file_content" | "multi_replace_file_content" => {
            let p = field(&args, &["TargetFile"]);
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": "Edit",
                "cwd": cwd,
                "tool_input": { "file_path": resolve_path(&p, &cwd) }
            }))
        }
        "run_command" => {
            let cmd = field(&args, &["CommandLine"]);
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": "Bash",
                "cwd": cwd,
                "tool_input": { "command": cmd }
            }))
        }
        other if other.starts_with("mcp_") || other.to_ascii_lowercase().contains("gist") => {
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": norm_mcp(other),
                "cwd": cwd,
                "tool_input": args
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - write_file / edit_file (Path)・write_to_file / replace_file_content / multi_replace_file_content (TargetFile) が
    //!   Write / Edit に変換され、相対パスは cwd 基準で解決される
    //! - run_command が Bash に変換され、gist-guard で gh gist create が deny になる
    //! - MCP の gist ツール名 (mcp_github_create_gist 等) が mcp__ に正規化されて gist-guard で deny になる
    //! - 対象外ツール・壊れた JSON・未知の guard 名は {"decision":"allow"} を返す
    //! - Linux の agy-pretool-adapter.sh + gist-guard.sh と同じ判定を返す (DOTFILES_WIN_BASH_PARITY=1)

    use super::*;
    use crate::testutil::FakeSys;

    #[test]
    fn converts_file_and_command_tools() {
        let w = to_claude_input(&json!({
            "cwd": "C:\\repo\\dotfiles",
            "toolCall": { "name": "write_file", "args": { "Path": "docs/a.md" } }
        }))
        .unwrap();
        assert_eq!(w["tool_name"], "Write");
        assert_eq!(
            w["tool_input"]["file_path"],
            "C:\\repo\\dotfiles\\docs\\a.md"
        );

        let e = to_claude_input(&json!({
            "cwd": "/repo/app",
            "toolCall": { "name": "replace_file_content", "args": { "TargetFile": "sub/x.rs" } }
        }))
        .unwrap();
        assert_eq!(e["tool_name"], "Edit");
        assert_eq!(e["tool_input"]["file_path"], "/repo/app/sub/x.rs");

        let abs = to_claude_input(&json!({
            "cwd": "C:\\repo",
            "toolCall": { "name": "edit_file", "args": { "Path": "D:\\abs\\f.txt" } }
        }))
        .unwrap();
        assert_eq!(abs["tool_input"]["file_path"], "D:\\abs\\f.txt");

        let cmd = to_claude_input(&json!({
            "cwd": "/w",
            "toolCall": { "name": "run_command", "args": { "CommandLine": "git status" } }
        }))
        .unwrap();
        assert_eq!(cmd["tool_name"], "Bash");
        assert_eq!(cmd["tool_input"]["command"], "git status");

        assert!(
            to_claude_input(&json!({
                "cwd": "/w",
                "toolCall": { "name": "read_file", "args": { "Path": "a.txt" } }
            }))
            .is_none()
        );
    }

    #[test]
    fn denies_gist_via_command_and_mcp() {
        let sys = FakeSys::new(|_| unreachable!());

        let out = run(
            "gist-guard",
            r#"{"cwd":"/w","toolCall":{"name":"run_command","args":{"CommandLine":"gh gist create a.txt"}}}"#,
            &sys,
        );
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["decision"], "deny", "{out}");

        let out = run(
            "gist-guard",
            r#"{"cwd":"/w","toolCall":{"name":"mcp_github_create_gist","args":{"description":"x"}}}"#,
            &sys,
        );
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["decision"], "deny", "{out}");

        let out = run(
            "gist-guard",
            r#"{"cwd":"/w","toolCall":{"name":"run_command","args":{"CommandLine":"git status"}}}"#,
            &sys,
        );
        assert_eq!(out, ALLOW_JSON);
    }

    #[test]
    fn allows_invalid_or_unknown() {
        let sys = FakeSys::new(|_| unreachable!());
        assert_eq!(run("gist-guard", "not json", &sys), ALLOW_JSON);
        assert_eq!(run("unknown-guard", "{}", &sys), ALLOW_JSON);
        assert_eq!(
            run(
                "docs-guard",
                r#"{"cwd":"/w","toolCall":{"name":"read_file","args":{"Path":"docs/a.md"}}}"#,
                &sys,
            ),
            ALLOW_JSON
        );
    }

    /// Linux の agy-pretool-adapter.sh + gist-guard.sh と判定 (decision) が一致する
    #[test]
    fn parity_with_linux_adapter() {
        if !hooks::parity::available() {
            return;
        }
        let adapter = hooks::parity::repo_file("nix/files/agy/hooks/agy-pretool-adapter.sh");
        let gist = hooks::parity::repo_file("nix/files/claude/hooks/gist-guard.sh");
        let sys = FakeSys::new(|_| unreachable!());

        for input in [
            r#"{"cwd":"/w","toolCall":{"name":"run_command","args":{"CommandLine":"gh gist create a.txt"}}}"#,
            r#"{"cwd":"/w","toolCall":{"name":"mcp_github_create_gist","args":{}}}"#,
            r#"{"cwd":"/w","toolCall":{"name":"run_command","args":{"CommandLine":"git status"}}}"#,
            r#"{"cwd":"/w","toolCall":{"name":"read_file","args":{"Path":"a.txt"}}}"#,
        ] {
            let mut c = std::process::Command::new("bash");
            c.arg(&adapter)
                .arg(&gist)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null());
            let mut child = c.spawn().unwrap();
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
            let out = child.wait_with_output().unwrap();
            assert_eq!(out.status.code(), Some(0));
            let linux: Value =
                serde_json::from_str(std::str::from_utf8(&out.stdout).unwrap().trim()).unwrap();
            let ours: Value = serde_json::from_str(run("gist-guard", input, &sys).trim()).unwrap();
            assert_eq!(ours["decision"], linux["decision"], "{input}");
        }
    }
}
