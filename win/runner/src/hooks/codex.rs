//! Windows の Codex CLI の PreToolUse フック用アダプタ (`dotfiles-codex.exe codex-hook <名前>`)。
//!
//! Linux の `nix/files/codex/hooks/codex-pretool-adapter.sh` に当たる。
//! Codex CLI が stdin に渡す snake_case の PreToolUse JSON を正規化して既存の Rust guard (`crate::hooks::run`) へ渡し、
//! `permissionDecision == "deny"` のときだけ `hookSpecificOutput` 1 行 JSON (改行付き) を返す。
//! それ以外 (許可・沈黙・対象外ツール・不正 JSON・未知の guard 名) は `None` (無出力 exit 0) を返す。

use crate::hooks::{self, field};
use crate::process::Sys;
use serde_json::{Value, json};
use std::path::PathBuf;

/// Windows の Codex CLI に登録する guard 名 (4 件)
pub const NAMES: [&str; 4] = [
    "docs-guard",
    "gist-guard",
    "install-iac-guard",
    "xref-guard",
];

/// Codex CLI の PreToolUse フックを実行し、拒否時のみ stdout へ出す JSON 1 行 (改行付き) を返す。
pub fn run(name: &str, raw: &str, sys: &dyn Sys) -> Option<String> {
    if !NAMES.contains(&name) {
        return None;
    }
    let input = serde_json::from_str::<Value>(raw).ok()?;
    let claude_input = to_claude_input(&input)?;
    let claude_raw = serde_json::to_string(&claude_input).ok()?;
    let answer = hooks::run(name, &claude_raw, sys)?;
    let parsed = serde_json::from_str::<Value>(answer.trim()).ok()?;
    if field(&parsed, &["hookSpecificOutput", "permissionDecision"]) == "deny" {
        let reason = field(&parsed, &["hookSpecificOutput", "permissionDecisionReason"]);
        return Some(format!(
            "{}\n",
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": reason
                }
            })
        ));
    }
    None
}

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

fn norm_mcp(name: &str) -> String {
    if name.starts_with("mcp__") {
        name.to_string()
    } else if let Some(rest) = name.strip_prefix("mcp_") {
        format!("mcp__{rest}")
    } else {
        format!("mcp__{name}")
    }
}

fn extract_cmd(ti: &Value) -> String {
    let raw = ti.get("command").or_else(|| ti.get("cmd"));
    match raw {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(arr)) => arr
            .iter()
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

fn first_str(ti: &Value, keys: &[&str]) -> String {
    for k in keys {
        let v = field(ti, &[k]);
        if !v.is_empty() {
            return v;
        }
    }
    String::new()
}

/// Codex CLI の PreToolUse 入力 (snake_case) を Claude Code の PreToolUse 入力へ正規化する。
pub fn to_claude_input(input: &Value) -> Option<Value> {
    if !input.is_object() {
        return None;
    }
    let cwd = field(input, &["cwd"]);
    let name = field(input, &["tool_name"]);
    let ti = input
        .get("tool_input")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if !ti.is_object() {
        return None;
    }
    match name.as_str() {
        "Bash" | "PowerShell" | "shell" | "exec_command" | "shell_command" => Some(json!({
            "hook_event_name": "PreToolUse",
            "tool_name": "Bash",
            "cwd": cwd,
            "tool_input": { "command": extract_cmd(&ti) }
        })),
        "Write" | "write_file" | "write_to_file" => {
            let p = first_str(&ti, &["file_path", "path", "Path", "TargetFile"]);
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": "Write",
                "cwd": cwd,
                "tool_input": { "file_path": resolve_path(&p, &cwd) }
            }))
        }
        "Edit"
        | "MultiEdit"
        | "NotebookEdit"
        | "edit_file"
        | "replace_file_content"
        | "multi_replace_file_content" => {
            let p = first_str(
                &ti,
                &["file_path", "notebook_path", "path", "Path", "TargetFile"],
            );
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": "Edit",
                "cwd": cwd,
                "tool_input": { "file_path": resolve_path(&p, &cwd) }
            }))
        }
        other
            if other.starts_with("mcp__")
                || other.starts_with("mcp_")
                || other.to_ascii_lowercase().contains("gist") =>
        {
            Some(json!({
                "hook_event_name": "PreToolUse",
                "tool_name": norm_mcp(other),
                "cwd": cwd,
                "tool_input": ti
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - Bash / PowerShell / shell / exec_command / shell_command (文字列・配列) が Bash へ正規化され、gist-guard で gh gist create が deny になる
    //! - Write / Edit の相対パスが cwd 基準で解決される
    //! - MCP の gist ツールが mcp__ へ正規化されて deny になる
    //! - 許可・対象外・壊れた JSON・未知の guard 名は None (無出力) を返す
    //! - Linux の codex-pretool-adapter.sh + gist-guard.sh と同じ判定を返す (DOTFILES_WIN_BASH_PARITY=1)

    use super::*;
    use crate::testutil::FakeSys;

    #[test]
    fn converts_and_denies_gist() {
        let sys = FakeSys::new(|_| unreachable!());

        let w = to_claude_input(&json!({
            "cwd": "C:\\repo\\dotfiles",
            "tool_name": "Write",
            "tool_input": { "file_path": "docs/a.md" }
        }))
        .unwrap();
        assert_eq!(w["tool_name"], "Write");
        assert_eq!(
            w["tool_input"]["file_path"],
            "C:\\repo\\dotfiles\\docs\\a.md"
        );

        let out = run(
            "gist-guard",
            r#"{"cwd":"/w","tool_name":"exec_command","tool_input":{"cmd":"gh gist create a.txt"}}"#,
            &sys,
        )
        .unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");

        let out = run(
            "gist-guard",
            r#"{"cwd":"/w","tool_name":"PowerShell","tool_input":{"command":"gh gist create a.txt"}}"#,
            &sys,
        )
        .unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");

        let out = run(
            "gist-guard",
            r#"{"cwd":"/w","tool_name":"mcp_github_create_gist","tool_input":{}}"#,
            &sys,
        )
        .unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");

        assert!(
            run(
                "gist-guard",
                r#"{"cwd":"/w","tool_name":"Bash","tool_input":{"command":"git status"}}"#,
                &sys,
            )
            .is_none()
        );
        assert!(run("gist-guard", "not json", &sys).is_none());
        assert!(run("unknown", "{}", &sys).is_none());
    }

    #[test]
    fn parity_with_linux_adapter() {
        if !hooks::parity::available() {
            return;
        }
        let adapter = hooks::parity::repo_file("nix/files/codex/hooks/codex-pretool-adapter.sh");
        let gist = hooks::parity::repo_file("nix/files/claude/hooks/gist-guard.sh");
        let sys = FakeSys::new(|_| unreachable!());

        for input in [
            r#"{"cwd":"/w","tool_name":"Bash","tool_input":{"command":"gh gist create a.txt"}}"#,
            r#"{"cwd":"/w","tool_name":"shell","tool_input":{"cmd":["gh","gist","create","a.txt"]}}"#,
            r#"{"cwd":"/w","tool_name":"mcp_github_create_gist","tool_input":{}}"#,
            r#"{"cwd":"/w","tool_name":"Bash","tool_input":{"command":"git status"}}"#,
            r#"{"cwd":"/w","tool_name":"Read","tool_input":{"file_path":"a.txt"}}"#,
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
            let linux_str = std::str::from_utf8(&out.stdout).unwrap().trim();
            let ours = run("gist-guard", input, &sys);
            match (linux_str.is_empty(), ours) {
                (true, None) => {}
                (false, Some(o)) => {
                    let lv: Value = serde_json::from_str(linux_str).unwrap();
                    let ov: Value = serde_json::from_str(o.trim()).unwrap();
                    assert_eq!(
                        ov["hookSpecificOutput"]["permissionDecision"],
                        lv["hookSpecificOutput"]["permissionDecision"],
                        "{input}"
                    );
                }
                (l_empty, o) => panic!("mismatch for {input}: linux_empty={l_empty}, ours={o:?}"),
            }
        }
    }
}
