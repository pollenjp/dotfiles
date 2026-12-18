//! Windows の Codex CLI の PreToolUse フック用アダプタ (`dotfiles-codex.exe codex-hook <名前>`)。
//!
//! Linux の `nix/files/codex/hooks/codex-pretool-adapter.sh` に当たる。
//! Codex CLI が stdin に渡す snake_case の PreToolUse JSON を正規化して既存の Rust guard (`crate::hooks::run`) へ渡し、
//! `permissionDecision == "deny"` のときだけ `hookSpecificOutput` 1 行 JSON (改行付き) を返す。
//! それ以外 (許可・沈黙・対象外ツール・不正 JSON・未知の guard 名) は `None` (無出力 exit 0) を返す。
//!
//! 念押しの hook (nudge。`codex-hook pr-assignee-nudge` を PostToolUse に登録する) は、Linux の `nix/files/codex/hooks/codex-nudge-adapter.sh`
//! に当たる。Codex の PostToolUse は Claude Code と同じく `hookSpecificOutput.additionalContext` で文脈に文を足せるので、入力のシェルの
//! コマンドと出力 (`tool_response`) を Claude Code の形へ直して nudge (`crate::hooks::pr_assignee_nudge`) を流し、答えをそのまま返す。
//! skill の有る無しは Codex の skill の置き場 (`%CODEX_HOME%`、無ければ `%USERPROFILE%\.codex` の `skills`) で見る。
//!
//! run-through-nudge (`codex-hook run-through-nudge` を PostToolUse のシェルに登録する) は、Codex に Skill tool が無く、skill は一覧のパスの
//! SKILL.md をシェルで開いて読むので、コマンドの中の `<Codex の skill の置き場>\skills\<名前>\SKILL.md` (置き場は `.codex`・`CODEX_HOME`・
//! `CODEX_HOME}` の字か、展開した置き場のパス。区切りは `\` も `/` も) ごとに Skill を作って流し、文を改行でつなぐ
//! (`crate::hooks::run_through_nudge::run_for` に `codex` を渡す)。bash の版と同じ。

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

/// Windows の Codex CLI の PostToolUse に登録する念押しの hook の名前 (Windows の Claude Code に写したもののうち、Codex に場面のあるもの。
/// run-through-nudge は、runner の手順 codex-superpowers が配る superpowers の skill を読んだとき)
pub const NUDGES: [&str; 2] = ["pr-assignee-nudge", "run-through-nudge"];

/// Codex CLI の hook を実行し、stdout へ出す JSON 1 行 (改行付き) を返す。guard の名前は PreToolUse で拒否時のみ、念押しの名前は
/// PostToolUse で足す文があるときだけ返す。
pub fn run(name: &str, raw: &str, sys: &dyn Sys) -> Option<String> {
    if NUDGES.contains(&name) {
        return nudge(name, raw, sys);
    }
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

/// 念押しの hook を流す (PostToolUse のシェルのコマンドだけ)。
fn nudge(name: &str, raw: &str, sys: &dyn Sys) -> Option<String> {
    let input = serde_json::from_str::<Value>(raw).ok()?;
    let claude_input = to_claude_post_input(&input)?;
    let config = match sys.env("CODEX_HOME").filter(|s| !s.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => hooks::home(sys)?.join(".codex"),
    };
    match name {
        "pr-assignee-nudge" => hooks::pr_assignee_nudge::run_in(&claude_input, &config, sys),
        "run-through-nudge" => {
            let home = config.to_string_lossy();
            let messages: Vec<String> = skill_inputs(&input, home.trim_end_matches(['/', '\\']))
                .iter()
                .filter_map(|v| hooks::run_through_nudge::run_for(v, Some("codex")))
                .filter_map(|a| {
                    let v = serde_json::from_str::<Value>(a.trim()).ok()?;
                    let m = field(&v, &["hookSpecificOutput", "additionalContext"]);
                    (!m.is_empty()).then_some(m)
                })
                .collect();
            if messages.is_empty() {
                return None;
            }
            Some(hooks::answer(
                "PostToolUse",
                &[("additionalContext", &messages.join("\n"))],
            ))
        }
        _ => None,
    }
}

/// PostToolUse のシェルのコマンドが読む Codex の skill の SKILL.md ごとの Skill の入力 (名前の順。重なりは 1 つ)。`home` は展開した
/// Codex の置き場 (末尾の区切りなし)。`tool_response.exit_code` が 0 でない数なら success を false にする (Linux の codex-nudge-adapter.sh と同じ)。
pub fn skill_inputs(input: &Value, home: &str) -> Vec<Value> {
    let Some(base) = to_claude_post_input(input) else {
        return Vec::new();
    };
    let cmd = field(&base, &["tool_input", "command"]);
    let ok = match input.get("tool_response") {
        Some(Value::Object(m)) => match m.get("exit_code") {
            Some(Value::Number(n)) => n.as_f64() == Some(0.0),
            _ => true,
        },
        _ => true,
    };
    skill_reads(&cmd, home)
        .into_iter()
        .map(|name| {
            json!({
                "hook_event_name": "PostToolUse",
                "cwd": field(input, &["cwd"]),
                "session_id": field(input, &["session_id"]),
                "tool_name": "Skill",
                "tool_input": { "skill": name },
                "tool_response": { "success": ok }
            })
        })
        .collect()
}

/// コマンドの中の「<置き場>[/\\]skills[/\\]<名前>[/\\]SKILL.md」の <名前> (名前の順。重なりは 1 つ)。<置き場> は直前の字が `.codex`・
/// `CODEX_HOME`・`CODEX_HOME}` か `home` で終わるもの (bash の版の jq の正規表現と同じ見方)。
pub fn skill_reads(cmd: &str, home: &str) -> Vec<String> {
    let is_sep = |c: char| c == '/' || c == '\\';
    let mut names: Vec<String> = Vec::new();
    let mut from = 0;
    while let Some(i) = cmd[from..].find("SKILL.md") {
        let at = from + i;
        from = at + "SKILL.md".len();
        // <区切り>SKILL.md の前の <名前>
        let Some(sep1) = cmd[..at].chars().next_back().filter(|c| is_sep(*c)) else {
            continue;
        };
        let name_end = at - sep1.len_utf8();
        let name_start = cmd[..name_end]
            .char_indices()
            .rev()
            .take_while(|(_, c)| hooks::is_skill_name_char(*c))
            .last()
            .map_or(name_end, |(j, _)| j);
        if name_start == name_end {
            continue;
        }
        // <区切り>skills<区切り>
        let Some(head) = cmd[..name_start].strip_suffix(|c: char| is_sep(c)) else {
            continue;
        };
        let Some(head) = head.strip_suffix("skills") else {
            continue;
        };
        let Some(before) = head.strip_suffix(|c: char| is_sep(c)) else {
            continue;
        };
        let place_ok = before.ends_with(".codex")
            || before.ends_with("CODEX_HOME")
            || before.ends_with("CODEX_HOME}")
            || (!home.is_empty() && before.ends_with(home));
        if place_ok {
            names.push(cmd[name_start..name_end].to_string());
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Codex の `tool_response` を 1 つの文にする (文字列ならそのまま、object なら stdout・stderr・output・aggregated_output・
/// formatted_output の文字列を改行でつなぐ。Linux の codex-nudge-adapter.sh と同じ)。
fn response_text(r: Option<&Value>) -> String {
    match r {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(m)) => [
            "stdout",
            "stderr",
            "output",
            "aggregated_output",
            "formatted_output",
        ]
        .iter()
        .filter_map(|k| m.get(*k).and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n"),
        _ => String::new(),
    }
}

/// Codex CLI の PostToolUse 入力を、念押しの hook が読む Claude Code の入力へ直す (シェルのコマンドだけ)。
pub fn to_claude_post_input(input: &Value) -> Option<Value> {
    if field(input, &["hook_event_name"]) != "PostToolUse" {
        return None;
    }
    let ti = input.get("tool_input")?;
    if !ti.is_object() {
        return None;
    }
    match field(input, &["tool_name"]).as_str() {
        "Bash" | "PowerShell" | "shell" | "exec_command" | "shell_command" => Some(json!({
            "hook_event_name": "PostToolUse",
            "cwd": field(input, &["cwd"]),
            "session_id": field(input, &["session_id"]),
            "tool_name": "Bash",
            "tool_input": { "command": extract_cmd(ti) },
            "tool_response": { "stdout": response_text(input.get("tool_response")) }
        })),
        _ => None,
    }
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
    //! - 念押し: PostToolUse のシェルのコマンド (tool_response は文字列・object) を Bash に直し、assignee の指定の無い gh pr create に
    //!   PostToolUse の additionalContext を返す。skill は `%CODEX_HOME%` か `~/.codex` の skills で見て、無ければ黙る。PreToolUse・
    //!   対象外のツール・壊れた JSON では None
    //! - 念押し: Linux の codex-nudge-adapter.sh + pr-assignee-nudge.sh と同じ答えを返す (DOTFILES_WIN_BASH_PARITY=1)
    //! - Linux の codex-pretool-adapter.sh + gist-guard.sh と同じ判定を返す (DOTFILES_WIN_BASH_PARITY=1)
    //! - run-through-nudge: PostToolUse のシェルのコマンドが Codex の skill の置き場の <名前>/SKILL.md (`.codex`・`CODEX_HOME`・`CODEX_HOME}`・
    //!   展開した置き場。区切りは `/` も `\` も) を読めば Skill にして流し、superpowers の 4 つの skill なら `~/.codex/AGENTS.md` を指す文を返す。
    //!   ほかの置き場・失敗 (exit_code が 0 でない) では黙る。Linux の codex-nudge-adapter.sh + run-through-nudge.sh と同じ文
    //!   (DOTFILES_WIN_BASH_PARITY=1)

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

    fn home_env() -> &'static str {
        if cfg!(windows) { "USERPROFILE" } else { "HOME" }
    }

    fn codex_home() -> crate::testutil::TempDir {
        let t = crate::testutil::TempDir::new("codex-nudge");
        t.write("home/.codex/skills/pjp-gh-pr-create/SKILL.md", "x\n");
        t
    }

    #[test]
    fn nudge_pr_assignee_on_post_tool_use() {
        let t = codex_home();
        let sys = FakeSys::new(|_| unreachable!())
            .with_env(home_env(), &t.path().join("home").to_string_lossy());
        let input = r#"{"hook_event_name":"PostToolUse","session_id":"s","cwd":"C:\\repo","tool_name":"shell","tool_input":{"command":["pwsh","-Command","gh pr create -t x -b y"]},"tool_response":{"stdout":"https://github.com/o/r/pull/5\n","exit_code":0}}"#;
        let out = run("pr-assignee-nudge", input, &sys).expect("知らせる");
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        let msg = v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(
            msg.starts_with("[assignee]") && msg.contains("https://github.com/o/r/pull/5"),
            "{msg}"
        );

        // 文字列の tool_response も読む・assignee を付けたら黙る・PreToolUse と対象外のツールは流さない
        let s = r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"gh pr create -t x"},"tool_response":"https://github.com/o/r/pull/6\n"}"#;
        assert!(run("pr-assignee-nudge", s, &sys).is_some());
        let with_a = r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"gh pr create -a @me"},"tool_response":"https://github.com/o/r/pull/6\n"}"#;
        assert_eq!(run("pr-assignee-nudge", with_a, &sys), None);
        let pre = r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"gh pr create -t x"}}"#;
        assert_eq!(run("pr-assignee-nudge", pre, &sys), None);
        let other = r#"{"hook_event_name":"PostToolUse","tool_name":"apply_patch","tool_input":{"command":"x"},"tool_response":"https://github.com/o/r/pull/6"}"#;
        assert_eq!(run("pr-assignee-nudge", other, &sys), None);
        assert_eq!(run("pr-assignee-nudge", "not json", &sys), None);

        // skill が無ければ黙る。CODEX_HOME があればそちらを見る
        let bare = crate::testutil::TempDir::new("codex-nudge-bare");
        let sys2 =
            FakeSys::new(|_| unreachable!()).with_env(home_env(), &bare.path().to_string_lossy());
        assert_eq!(run("pr-assignee-nudge", s, &sys2), None);
        let sys3 = FakeSys::new(|_| unreachable!())
            .with_env(home_env(), &bare.path().to_string_lossy())
            .with_env(
                "CODEX_HOME",
                &t.path().join("home").join(".codex").to_string_lossy(),
            );
        assert!(run("pr-assignee-nudge", s, &sys3).is_some());
    }

    /// Linux の codex-nudge-adapter.sh + pr-assignee-nudge.sh と答えが一致する
    #[test]
    fn reads_codex_skill_md_in_commands() {
        assert_eq!(
            skill_reads(
                r#"sed -n 1,200p ~/.codex/skills/writing-plans/SKILL.md && cat "$CODEX_HOME/skills/brainstorming/SKILL.md" ~/.codex/skills/brainstorming/SKILL.md; cat /repo/.agents/skills/other/SKILL.md"#,
                "/h/.codex"
            ),
            vec!["brainstorming", "writing-plans"]
        );
        assert_eq!(
            skill_reads(
                r"Get-Content -Raw $env:CODEX_HOME\skills\using-git-worktrees\SKILL.md; Get-Content C:\Users\a\.codex\skills\brainstorming\SKILL.md",
                r"C:\Users\a\.codex"
            ),
            vec!["brainstorming", "using-git-worktrees"]
        );
        assert_eq!(
            skill_reads(
                "cat /opt/ch/skills/finishing-a-development-branch/SKILL.md",
                "/opt/ch"
            ),
            vec!["finishing-a-development-branch"]
        );
        assert!(skill_reads("cat /opt/ch/skills/x/SKILL.md", "/h/.codex").is_empty());
        assert!(skill_reads("cat ~/.codex/skills//SKILL.md SKILL.md", "/h/.codex").is_empty());
    }

    #[test]
    fn nudge_run_through_on_skill_md_reads() {
        let t = codex_home();
        let home = t.path().join("home").to_string_lossy().into_owned();
        let sys = FakeSys::new(|_| unreachable!()).with_env(home_env(), &home);
        let out = run(
            "run-through-nudge",
            r#"{"hook_event_name":"PostToolUse","tool_name":"PowerShell","tool_input":{"command":"Get-Content ~/.codex/skills/brainstorming/SKILL.md"},"tool_response":"x"}"#,
            &sys,
        )
        .unwrap();
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        let msg = v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(
            msg.starts_with("[走り切り] superpowers:brainstorming を読んだ。"),
            "{msg}"
        );
        assert!(msg.contains("(~/.codex/AGENTS.md「"), "{msg}");
        for input in [
            r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"cat ~/.codex/skills/brainstorming/SKILL.md"},"tool_response":{"exit_code":1}}"#,
            r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"cat ~/.codex/skills/test-driven-development/SKILL.md"},"tool_response":"x"}"#,
            r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"cat /repo/.agents/skills/brainstorming/SKILL.md"},"tool_response":"x"}"#,
            r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"cat ~/.codex/skills/brainstorming/SKILL.md"}}"#,
        ] {
            assert_eq!(run("run-through-nudge", input, &sys), None, "{input}");
        }
    }

    #[test]
    fn nudge_run_through_parity_with_linux_adapter() {
        if !hooks::parity::available() {
            return;
        }
        let adapter = hooks::parity::repo_file("nix/files/codex/hooks/codex-nudge-adapter.sh");
        let nudge_sh = hooks::parity::repo_file("nix/files/claude/hooks/run-through-nudge.sh");
        let nudge_arg = nudge_sh.to_string_lossy().into_owned();
        let t = codex_home();
        let home = t.path().join("home").to_string_lossy().into_owned();
        let sys = FakeSys::new(|_| unreachable!()).with_env(home_env(), &home);
        let cmds = [
            format!("sed -n '1,250p' {home}/.codex/skills/brainstorming/SKILL.md"),
            "cat ~/.codex/skills/writing-plans/SKILL.md ~/.codex/skills/finishing-a-development-branch/SKILL.md".to_string(),
            "cat \"${CODEX_HOME}/skills/using-git-worktrees/SKILL.md\"".to_string(),
            "cat ~/.codex/skills/systematic-debugging/SKILL.md".to_string(),
            "cat /x/skills/brainstorming/SKILL.md".to_string(),
        ];
        for cmd in &cmds {
            for resp in [
                json!("ok"),
                json!({"exit_code": 0}),
                json!({"exit_code": 2}),
            ] {
                let input = json!({
                    "hook_event_name": "PostToolUse", "session_id": "s", "cwd": "/repo",
                    "tool_name": "Bash", "tool_input": { "command": cmd }, "tool_response": resp
                })
                .to_string();
                let linux = hooks::parity::run_bash_args(
                    &adapter,
                    &[&nudge_arg],
                    &input,
                    &[("HOME", Some(home.as_str())), ("CODEX_HOME", None)],
                );
                let ours = run("run-through-nudge", &input, &sys).unwrap_or_default();
                assert_eq!(
                    hooks::parity::parsed(&ours),
                    hooks::parity::parsed(&linux),
                    "{input}"
                );
            }
        }
    }

    #[test]
    fn nudge_parity_with_linux_adapter() {
        if !hooks::parity::available() {
            return;
        }
        let adapter = hooks::parity::repo_file("nix/files/codex/hooks/codex-nudge-adapter.sh");
        let nudge_sh = hooks::parity::repo_file("nix/files/claude/hooks/pr-assignee-nudge.sh");
        let nudge_arg = nudge_sh.to_string_lossy().into_owned();
        let t = codex_home();
        let home = t.path().join("home").to_string_lossy().into_owned();
        let sys = FakeSys::new(|_| unreachable!()).with_env(home_env(), &home);
        for input in [
            r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"gh pr create -t x -b y"},"tool_response":"https://github.com/o/r/pull/3\n"}"#,
            r#"{"hook_event_name":"PostToolUse","tool_name":"exec_command","tool_input":{"cmd":["gh","pr","create"]},"tool_response":{"stdout":"https://github.com/o/r/pull/3","stderr":"pull request update failed"}}"#,
            r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"gh pr create -a @me"},"tool_response":"https://github.com/o/r/pull/3\n"}"#,
            r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"git status"},"tool_response":"ok"}"#,
        ] {
            let linux = hooks::parity::run_bash_args(
                &adapter,
                &[&nudge_arg],
                input,
                &[("HOME", Some(home.as_str())), ("CODEX_HOME", None)],
            );
            let ours = run("pr-assignee-nudge", input, &sys).unwrap_or_default();
            assert_eq!(
                hooks::parity::parsed(&ours),
                hooks::parity::parsed(&linux),
                "{input}"
            );
        }
    }
}
