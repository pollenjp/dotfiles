//! Windows の Codex CLI の hook の口 (`dotfiles-codex.exe codex-hook <名前>…`)。
//!
//! Linux の `nix/files/codex/hooks/codex-hooks.sh` (入口 `bash-hooks.sh` が読む) に当たる。名前が 2 つ以上なら、1 回の起動で並べて流し、答えを
//! 1 つにする (`run_all`)。
//!
//! Codex CLI が stdin に渡す snake_case の PreToolUse JSON を正規化して既存の Rust guard (`crate::hooks::run`) へ渡し、
//! `permissionDecision == "deny"` のときだけ `hookSpecificOutput` 1 行 JSON (改行付き) を返す。
//! それ以外 (許可・沈黙・対象外ツール・不正 JSON・未知の guard 名) は `None` (無出力 exit 0) を返す。
//! Windows の Codex はシェルのコマンドを PowerShell で流すので、シェルのコマンドは `tool_name` を `hooks::AGENT_SHELL_TOOL` (Windows では
//! `PowerShell`) にして渡し、guard に PowerShell の書き方で読ませる (Linux のアダプタは Bash)。ファイル編集の道具 `apply_patch` は、patch が
//! 触るファイルごとに Write (作る) か Edit (直す・消す) にして編集の guard に渡し、1 つでも止めれば止める。
//!
//! 念押しの hook (nudge) も流す。Codex の PostToolUse は Claude Code と同じく `hookSpecificOutput.additionalContext` で文脈に文を足せるので、入力の
//! シェルのコマンドと出力 (`tool_response`) を Claude Code の形へ直して nudge (`crate::hooks::pr_assignee_nudge`) を流し、答えをそのまま返す。
//! skill の有る無しは Codex の skill の置き場 (`%CODEX_HOME%`、無ければ `%USERPROFILE%\.codex` の `skills`) で見る。video-offer-nudge も
//! PostToolUse (シェルのコマンドと、apply_patch の `*** Add File:` で作ったファイル) に、lang-nudge は Claude Code と同じく PreToolUse (シェルの
//! コマンド) に置く。
//!
//! run-through-nudge (`codex-hook run-through-nudge` を PostToolUse のシェルに登録する) は、Codex に Skill tool が無く、skill は一覧のパスの
//! SKILL.md をシェルで開いて読むので、コマンドの中の `<Codex の skill の置き場>\skills\<名前>\SKILL.md` (置き場は `.codex`・`CODEX_HOME`・
//! `CODEX_HOME}` の字か、展開した置き場のパス。区切りは `\` も `/` も) ごとに Skill を作って流し、文を改行でつなぐ
//! (`crate::hooks::run_through_nudge::run_for` に `codex` を渡す)。bash の版と同じ。

use crate::hooks::{self, field};
use crate::process::Sys;
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::Arc;

/// Windows の Codex CLI の PreToolUse に登録する guard 名 (7 件。ref-review-gate は repo の ref-review の skill の PR の関門の写しで、cwd から
/// 上の repo の `.claude/skills/*/scripts/pr_gate.py` を見る)
pub const NAMES: [&str; 7] = [
    "docs-guard",
    "gist-guard",
    "install-iac-guard",
    crate::hooks::guard::op::NAME,
    "public-vocab-guard",
    "ref-review-gate",
    "xref-guard",
];

/// Windows の Codex CLI に登録する念押しの hook の名前 (Windows の Claude Code に写したもののうち、Codex に場面のあるもの)。Claude Code と
/// 同じ event に置く: lang-nudge は PreToolUse、ほかは PostToolUse。run-through-nudge は、runner の手順 codex-superpowers が配る superpowers の
/// skill を読んだとき
pub const NUDGES: [&str; 4] = [
    "lang-nudge",
    "pr-assignee-nudge",
    "run-through-nudge",
    "video-offer-nudge",
];

/// Codex CLI の hook を実行し、stdout へ出す JSON 1 行 (改行付き) を返す。guard の名前は PreToolUse で拒否時のみ、念押しの名前は
/// 足す文があるときだけ返す。apply_patch は、patch が触るファイルごとに guard を流し、1 つでも止めれば止める。
pub fn run(name: &str, raw: &str, sys: &dyn Sys) -> Option<String> {
    if NUDGES.contains(&name) {
        return nudge(name, raw, sys);
    }
    if !NAMES.contains(&name) {
        return None;
    }
    let input = serde_json::from_str::<Value>(raw).ok()?;
    for claude_input in to_claude_inputs(&input) {
        let Ok(claude_raw) = serde_json::to_string(&claude_input) else {
            continue;
        };
        let Some(answer) = hooks::run(name, &claude_raw, sys) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<Value>(answer.trim()) else {
            continue;
        };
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
    }
    None
}

/// `names` の hook を 1 回で流し、答えを 1 つにする (`codex-hook <名前> <名前>…`。何も無ければ None)。Codex が別々の hook の答えを合わせるのと同じく、
/// 止めるわけは `names` の順で最初の 1 つ、additionalContext は (止めるときも) 全部。答えずに終わった hook の名前は `systemMessage` で画面に出す
pub fn run_all(names: &[String], raw: &str, sys: &'static dyn Sys) -> Option<String> {
    if let [name] = names {
        return run(name, raw, sys);
    }
    let raw: Arc<str> = raw.into();
    let checks = names.iter().map(|name| {
        let (n, raw) = (name.clone(), Arc::clone(&raw));
        let check: hooks::entry::Check = (name.clone(), Arc::new(move || run(&n, &raw, sys)));
        check
    });
    merged(&hooks::entry::gather(
        checks.collect(),
        hooks::entry::CHECK_LIMIT,
        false,
    ))
}

/// 集めた答えを 1 つに合わせる
fn merged(got: &hooks::entry::Gathered) -> Option<String> {
    let answers: Vec<Value> = got
        .answers
        .iter()
        .filter_map(|(_, a)| serde_json::from_str(a.trim()).ok())
        .collect();
    let texts = |key: &str| -> Vec<String> {
        answers
            .iter()
            .map(|a| field(a, &["hookSpecificOutput", key]))
            .filter(|text| !text.is_empty())
            .collect()
    };
    let mut inner = Map::new();
    if let Some(event) = texts("hookEventName").first() {
        inner.insert("hookEventName".to_string(), json!(event));
    }
    if let Some(a) = answers
        .iter()
        .find(|a| field(a, &["hookSpecificOutput", "permissionDecision"]) == "deny")
    {
        let reason = field(a, &["hookSpecificOutput", "permissionDecisionReason"]);
        inner.insert("permissionDecision".to_string(), json!("deny"));
        inner.insert("permissionDecisionReason".to_string(), json!(reason));
    }
    let contexts = texts("additionalContext");
    if !contexts.is_empty() {
        inner.insert("additionalContext".to_string(), json!(contexts.join("\n")));
    }
    let mut top = Map::new();
    if !got.failed.is_empty() {
        let notice = hooks::entry::failed_notice(&got.failed);
        top.insert("systemMessage".to_string(), json!(notice));
    }
    if !inner.is_empty() {
        top.insert("hookSpecificOutput".to_string(), Value::Object(inner));
    }
    (!top.is_empty()).then(|| format!("{}\n", Value::Object(top)))
}

/// 念押しの答えの文 (additionalContext) を集めて 1 つの答えにする (無ければ None。Linux の codex-hooks.sh と同じく改行でつなぐ)
fn joined(event: &str, answers: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let messages: Vec<String> = answers
        .into_iter()
        .flatten()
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
        event,
        &[("additionalContext", &messages.join("\n"))],
    ))
}

/// 念押しの hook を流す (lang-nudge は PreToolUse のシェルのコマンド、video-offer-nudge は PostToolUse のシェルのコマンドと apply_patch で
/// 作ったファイル、ほかは PostToolUse のシェルのコマンド)。
fn nudge(name: &str, raw: &str, sys: &dyn Sys) -> Option<String> {
    let input = serde_json::from_str::<Value>(raw).ok()?;
    let config = match sys.env("CODEX_HOME").filter(|s| !s.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => hooks::home(sys)?.join(".codex"),
    };
    match name {
        "lang-nudge" => {
            let claude_input = to_claude_shell_input(&input, "PreToolUse")?;
            let raw = claude_input.to_string();
            hooks::lang_nudge::run_in(&raw, &claude_input, &config, Some("codex"), sys)
        }
        "pr-assignee-nudge" => {
            hooks::pr_assignee_nudge::run_in(&to_claude_post_input(&input)?, &config, sys)
        }
        "video-offer-nudge" => {
            let inputs: Vec<Value> = match to_claude_post_input(&input) {
                Some(v) => vec![v],
                None => created_files(&input),
            };
            joined(
                "PostToolUse",
                inputs
                    .iter()
                    .map(|v| hooks::video_offer_nudge::run_in(v, &config, sys)),
            )
        }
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
/// Codex の置き場 (末尾の区切りなし)。`tool_response.exit_code` が 0 でない数なら success を false にする (Linux の codex-hooks.sh と同じ)。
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
/// formatted_output の文字列を改行でつなぐ。Linux の codex-hooks.sh と同じ)。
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
    to_claude_shell_input(input, "PostToolUse")
}

/// Codex CLI の `event` (PreToolUse・PostToolUse) の入力のシェルのコマンドを、念押しの hook が読む Claude Code の入力へ直す (`tool_name` は
/// `hooks::AGENT_SHELL_TOOL`。PostToolUse なら出力を `tool_response.stdout` へ)。入力の event が違う・シェルでなければ None
pub fn to_claude_shell_input(input: &Value, event: &str) -> Option<Value> {
    if field(input, &["hook_event_name"]) != event {
        return None;
    }
    let ti = input.get("tool_input")?;
    if !ti.is_object() {
        return None;
    }
    match field(input, &["tool_name"]).as_str() {
        "Bash" | "PowerShell" | "shell" | "exec_command" | "shell_command" => {
            let mut v = json!({
                "hook_event_name": event,
                "cwd": field(input, &["cwd"]),
                "session_id": field(input, &["session_id"]),
                "tool_name": hooks::AGENT_SHELL_TOOL,
                "tool_input": { "command": extract_cmd(ti) },
            });
            if event == "PostToolUse" {
                v["tool_response"] = json!({ "stdout": response_text(input.get("tool_response")) });
            }
            Some(v)
        }
        _ => None,
    }
}

/// apply_patch の patch の本文 (`tool_input` が文字列ならそれ、object なら command・input・patch・raw_input のうち、空でない初めの文字列)
fn patch_text(input: &Value) -> Option<String> {
    match input.get("tool_input")? {
        Value::String(s) => Some(s.clone()),
        Value::Object(m) => ["command", "input", "patch", "raw_input"]
            .iter()
            .filter_map(|k| m.get(*k).and_then(Value::as_str))
            .find(|s| !s.is_empty())
            .map(str::to_string),
        _ => None,
    }
}

/// patch が触るファイル (`*** Add File:`・`*** Move to:` は作るもの (true)、`*** Update File:`・`*** Delete File:` は直すもの (false))。
/// Codex の patch の形でファイルを名指す見出しはこの 4 つ。行の頭の空白は許す (止める側は広く読む)
pub fn patch_files(patch: &str) -> Vec<(bool, String)> {
    const HEADS: [(&str, bool); 4] = [
        ("*** Add File:", true),
        ("*** Move to:", true),
        ("*** Update File:", false),
        ("*** Delete File:", false),
    ];
    let mut out = Vec::new();
    for line in patch.lines() {
        let line = line.trim_start();
        if let Some((rest, create)) = HEADS
            .iter()
            .find_map(|(h, c)| line.strip_prefix(h).map(|r| (r, *c)))
        {
            let p = rest.trim();
            if !p.is_empty() {
                out.push((create, p.to_string()));
            }
        }
    }
    out
}

/// PostToolUse の apply_patch・Write・Edit の patch で新しく作ったファイル (`*** Add File: <パス>` の行) ごとの、Write の Claude Code の入力
/// (`tool_response.type` は create。相対パスは cwd から)。Linux の codex-hooks.sh と同じ見方 (行の頭の `*** Add File: ` だけ)
pub fn created_files(input: &Value) -> Vec<Value> {
    if field(input, &["hook_event_name"]) != "PostToolUse"
        || !matches!(
            field(input, &["tool_name"]).as_str(),
            "apply_patch" | "Write" | "Edit"
        )
        || !input.get("tool_input").is_some_and(Value::is_object)
    {
        return Vec::new();
    }
    let cwd = field(input, &["cwd"]);
    let patch = patch_text(input).unwrap_or_default();
    patch
        .split('\n')
        .filter_map(|l| l.strip_prefix("*** Add File: "))
        .map(|p| p.trim_end())
        .filter(|p| !p.is_empty())
        .map(|p| {
            json!({
                "hook_event_name": "PostToolUse",
                "cwd": cwd,
                "session_id": field(input, &["session_id"]),
                "tool_name": "Write",
                "tool_input": { "file_path": resolve_path(p, &cwd) },
                "tool_response": { "type": "create" }
            })
        })
        .collect()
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

/// Codex CLI の PreToolUse 入力を、guard に渡す Claude Code の PreToolUse 入力の並びにする。apply_patch は patch が触るファイルごとに
/// Write (作る) か Edit (直す・消す) を 1 つずつ (相対パスは cwd から)、ほかは `to_claude_input` の 1 つ (直せなければ空)。Codex の文書では
/// apply_patch の patch は `tool_input.command` に来て、PreToolUse の matcher は apply_patch を Edit・Write の名でも当てる。そのため
/// Edit・Write の名でも、`file_path` などが無く patch の見出しのある文が来たら apply_patch として読む
pub fn to_claude_inputs(input: &Value) -> Vec<Value> {
    let name = field(input, &["tool_name"]);
    if !matches!(name.as_str(), "apply_patch" | "Write" | "Edit") {
        return to_claude_input(input).into_iter().collect();
    }
    let files = patch_files(&patch_text(input).unwrap_or_default());
    let has_path = input
        .get("tool_input")
        .and_then(Value::as_object)
        .is_some_and(|m| {
            ["file_path", "path", "Path", "TargetFile", "notebook_path"]
                .iter()
                .any(|k| {
                    m.get(*k)
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.is_empty())
                })
        });
    if name != "apply_patch" && (has_path || files.is_empty()) {
        return to_claude_input(input).into_iter().collect();
    }
    let cwd = field(input, &["cwd"]);
    files
        .into_iter()
        .map(|(create, p)| {
            json!({
                "hook_event_name": "PreToolUse",
                "tool_name": if create { "Write" } else { "Edit" },
                "cwd": cwd,
                "tool_input": { "file_path": resolve_path(&p, &cwd) }
            })
        })
        .collect()
}

/// Codex CLI の PreToolUse 入力 (snake_case) を Claude Code の PreToolUse 入力へ正規化する。シェルのコマンドの `tool_name` は
/// `hooks::AGENT_SHELL_TOOL`、cwd は `workdir` が在る dir ならそれ (`hooks::shell_cwd`)
pub fn to_claude_input(input: &Value) -> Option<Value> {
    to_claude_input_as(input, hooks::AGENT_SHELL_TOOL)
}

/// `to_claude_input` の、シェルのコマンドの `tool_name` を `shell` にしたもの (試験で PowerShell の読み方を Linux でも確かめるため)
pub fn to_claude_input_as(input: &Value, shell: &str) -> Option<Value> {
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
            "tool_name": shell,
            "cwd": hooks::shell_cwd(&cwd, ti.get("workdir").and_then(Value::as_str).unwrap_or("")),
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
    //! - 名前を 2 つ以上渡す: 1 本ずつ流した答えのうち、最初の「止める」のわけと、全部の文脈が 1 つの答えに入る。何も無ければ None
    //! - 答えのまとめ方 (最初の「止める」のわけ・全部の文脈・答えずに終わった hook の名前) が、同じ答えを出す偽の hook を並べた Linux の入口と
    //!   同じ (DOTFILES_WIN_BASH_PARITY=1)
    //! - run-through-nudge: PostToolUse のシェルのコマンドが Codex の skill の置き場の <名前>/SKILL.md (`.codex`・`CODEX_HOME`・`CODEX_HOME}`・
    //!   展開した置き場。区切りは `/` も `\` も) を読めば Skill にして流し、superpowers の 4 つの skill なら `~/.codex/AGENTS.md` を指す文を返す。
    //!   ほかの置き場・失敗 (exit_code が 0 でない) では黙る。Linux の codex-nudge-adapter.sh + run-through-nudge.sh と同じ文
    //!   (DOTFILES_WIN_BASH_PARITY=1)
    //! - シェルのコマンドは Windows では PowerShell として guard に渡り、PowerShell の lexer だけが読む形 (Start-Process の後ろの op.exe) も止める
    //! - op-guard・public-vocab-guard・ref-review-gate を guard として流す
    //! - apply_patch は patch の Add・Update・Delete・Move ごとに Write・Edit になり (tool_input は文字列でも object でも)、public な repo の
    //!   docs/ に作る patch を docs-guard が止める
    //! - シェルの `workdir` (絶対パスか、cwd からの相対パス) が在る dir なら guard の cwd にし、無い・ファイル・文字列でない・cwd の無い
    //!   相対パスなら入力の cwd のまま
    //! - patch の候補の空の文字列は飛ばし、後ろの候補 (command → input → patch → raw_input) を読む
    //! - lang-nudge は PreToolUse のシェルのコマンドで Codex の言い方の文を返し、PostToolUse では黙る
    //! - video-offer-nudge は gh pr create の出力と、apply_patch で新しく作った設計の文書で文を返す (直しただけのファイルでは返さない)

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
        let linux_hooks = hooks::parity::deployed();
        let adapter = linux_hooks.path().join("codex-pretool-adapter.sh");
        let gist = linux_hooks.path().join("gist-guard.sh");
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

    /// Windows ではシェルのコマンドを PowerShell の書き方で guard に渡す (PowerShell の lexer だけが読む Start-Process の後ろの op.exe も止める)
    #[test]
    fn shell_commands_are_read_as_powershell_on_windows() {
        let sys = FakeSys::new(|_| unreachable!());
        let raw = json!({ "cwd": "/w", "tool_name": "Bash",
            "tool_input": { "command": "Start-Process op.exe -ArgumentList 'item list' -Wait" } });
        let ps = to_claude_input_as(&raw, "PowerShell").unwrap();
        assert_eq!(ps["tool_name"], "PowerShell");
        let answer = hooks::run(hooks::guard::op::NAME, &ps.to_string(), &sys).unwrap();
        assert!(answer.contains("\"deny\""), "{answer}");
        assert_eq!(hooks::AGENT_SHELL_TOOL == "PowerShell", cfg!(windows));
        let out = run(hooks::guard::op::NAME, &raw.to_string(), &sys);
        assert_eq!(out.is_some(), cfg!(windows), "{out:?}");
    }

    /// op-guard・public-vocab-guard・ref-review-gate も PreToolUse の guard として流す
    #[test]
    fn op_guard_denies_direct_op() {
        let sys = FakeSys::new(|_| unreachable!());
        for name in [
            hooks::guard::op::NAME,
            "public-vocab-guard",
            "ref-review-gate",
        ] {
            assert!(NAMES.contains(&name), "{name}");
        }
        let input = |cmd: &str| {
            json!({ "cwd": "/w", "tool_name": "Bash", "tool_input": { "command": cmd } })
                .to_string()
        };
        let out = run("op-guard", &input("op item get example"), &sys).unwrap();
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
        assert_eq!(run("op-guard", &input("op --version"), &sys), None);
        assert_eq!(run("ref-review-gate", &input("gh pr create"), &sys), None);
    }

    /// シェルの workdir が在る dir なら、それを guard の cwd にする
    #[test]
    fn workdir_becomes_the_guard_cwd() {
        let t = crate::testutil::TempDir::new("codex-workdir");
        t.write("base/sub/a.txt", "x\n");
        t.write("other/b.txt", "x\n");
        let path = |rel: &str| t.path().join(rel).to_string_lossy().into_owned();
        let cwd_of = |cwd: &str, workdir: Value| {
            let v = to_claude_inputs(&json!({ "cwd": cwd, "tool_name": "Bash",
                "tool_input": { "command": "git push", "workdir": workdir } }));
            assert_eq!(v.len(), 1);
            assert_eq!(v[0]["tool_input"], json!({ "command": "git push" }));
            v[0]["cwd"].as_str().unwrap().to_string()
        };
        let base = path("base");
        let same = |got: &str, want: &str| {
            assert_eq!(
                std::fs::canonicalize(got).unwrap(),
                std::fs::canonicalize(want).unwrap(),
                "{got}"
            );
        };
        same(&cwd_of(&base, json!(path("other"))), &path("other"));
        same(&cwd_of("", json!(path("other"))), &path("other"));
        same(&cwd_of(&base, json!("sub")), &path("base/sub"));
        same(&cwd_of(&base, json!("../other")), &path("other"));
        for bad in [
            json!(""),
            json!("no-such-dir"),
            json!(path("no-such-dir")),
            json!("sub/a.txt"),
            json!(3),
            json!(null),
        ] {
            assert_eq!(cwd_of(&base, bad.clone()), base, "{bad}");
        }
        assert_eq!(cwd_of("", json!("src")), "");
    }

    /// patch の候補が空の文字列なら、後ろの候補を読む
    #[test]
    fn empty_patch_candidates_are_skipped() {
        let patch = "*** Begin Patch\n*** Add File: docs/x.md\n+x\n*** End Patch";
        for ti in [
            json!({ "command": "", "input": patch }),
            json!({ "command": "", "input": "", "patch": patch }),
            json!({ "command": 3, "input": "", "patch": null, "raw_input": patch }),
        ] {
            for name in ["apply_patch", "Write", "Edit"] {
                let v = to_claude_inputs(
                    &json!({ "cwd": "/repo", "tool_name": name, "tool_input": ti }),
                );
                assert_eq!(v.len(), 1, "{name}: {ti}");
                assert_eq!(v[0]["tool_name"], "Write", "{name}: {ti}");
                assert_eq!(v[0]["tool_input"]["file_path"], "/repo/docs/x.md");
            }
        }
    }

    /// apply_patch は patch が触るファイルごとに Write (作る・移す先) か Edit (直す・消す) にする。tool_input は文字列でも object でも
    #[test]
    fn apply_patch_becomes_writes_and_edits() {
        let patch = "*** Begin Patch\n*** Add File: docs/new.md\n+x\n*** Update File: src/a.rs\n*** Move to: src/b.rs\n@@\n-a\n+b\n*** Delete File: /abs/old.md\n*** End Patch\n";
        for ti in [
            json!(patch),
            json!({ "command": patch }),
            json!({ "input": patch }),
        ] {
            let v = to_claude_inputs(
                &json!({ "cwd": "/repo", "tool_name": "apply_patch", "tool_input": ti }),
            );
            let got: Vec<(String, String)> = v
                .iter()
                .map(|x| {
                    (
                        x["tool_name"].as_str().unwrap().to_string(),
                        x["tool_input"]["file_path"].as_str().unwrap().to_string(),
                    )
                })
                .collect();
            assert_eq!(
                got,
                [
                    ("Write", "/repo/docs/new.md"),
                    ("Edit", "/repo/src/a.rs"),
                    ("Write", "/repo/src/b.rs"),
                    ("Edit", "/abs/old.md"),
                ]
                .map(|(a, b)| (a.to_string(), b.to_string())),
                "{ti}"
            );
        }
        assert!(
            to_claude_inputs(&json!({ "tool_name": "apply_patch", "tool_input": 3 })).is_empty()
        );
        // matcher の Edit・Write の名で patch が tool_input.command に来ても、patch として読む (command → input → patch の順)
        for name in ["Edit", "Write"] {
            let v = to_claude_inputs(&json!({ "cwd": "/repo", "tool_name": name,
                "tool_input": { "command": "*** Begin Patch\n*** Add File: docs/x.md\n+x\n*** End Patch", "input": "*** Update File: other.md" } }));
            assert_eq!(v.len(), 1, "{name}: {v:?}");
            assert_eq!(v[0]["tool_name"], "Write");
            assert_eq!(v[0]["tool_input"]["file_path"], "/repo/docs/x.md");
        }
        // file_path のある Write・Edit は今までどおり 1 つ
        let v = to_claude_inputs(
            &json!({ "cwd": "/repo", "tool_name": "Edit", "tool_input": { "file_path": "a.md" } }),
        );
        assert_eq!(v.len(), 1);
        assert_eq!(v[0]["tool_name"], "Edit");
        assert_eq!(v[0]["tool_input"]["file_path"], "/repo/a.md");
    }

    /// apply_patch で public な repo の docs/ に書くと docs-guard が止める
    #[test]
    fn apply_patch_into_docs_is_denied() {
        use std::process::Command;
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let t = crate::testutil::TempDir::new("codex-patch-docs");
        let d = t.path().join("dotfiles");
        std::fs::create_dir_all(&d).unwrap();
        for args in [
            &["init", "-q"][..],
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/pollenjp/dotfiles.git",
            ][..],
        ] {
            let ok = Command::new("git")
                .arg("-C")
                .arg(&d)
                .args(args)
                .env(
                    "GIT_CONFIG_GLOBAL",
                    if cfg!(windows) { "NUL" } else { "/dev/null" },
                )
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        }
        let sys = crate::process::RealSys;
        let input = |patch: &str| {
            json!({ "cwd": d.to_string_lossy(), "tool_name": "apply_patch", "tool_input": { "command": patch } })
                .to_string()
        };
        let out = run(
            "docs-guard",
            &input("*** Begin Patch\n*** Update File: src/a.rs\n*** Add File: docs/superpowers/specs/x.md\n+x\n*** End Patch"),
            &sys,
        )
        .expect("止める");
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
        assert_eq!(
            run(
                "docs-guard",
                &input("*** Begin Patch\n*** Update File: src/a.rs\n*** End Patch"),
                &sys
            ),
            None
        );
    }

    /// lang-nudge は PreToolUse のシェルのコマンドで Codex の言い方の文を返す
    #[test]
    fn lang_nudge_on_pre_tool_use() {
        let t = codex_home();
        t.write("home/.codex/skills/pjp-rust/SKILL.md", "x\n");
        let sys = FakeSys::new(|_| unreachable!())
            .with_env(home_env(), &t.path().join("home").to_string_lossy());
        let pre = r#"{"hook_event_name":"PreToolUse","session_id":"s","cwd":"/w","tool_name":"Bash","tool_input":{"command":"cargo new demo"}}"#;
        let out = run("lang-nudge", pre, &sys).expect("知らせる");
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        let msg = v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(msg.contains("`pjp-rust` skill を読んでから進める"), "{msg}");
        let post = r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"cargo new demo"},"tool_response":"ok"}"#;
        assert_eq!(run("lang-nudge", post, &sys), None);
    }

    /// video-offer-nudge は PostToolUse の gh pr create の出力と、apply_patch で新しく作った設計の文書で文を返す
    #[test]
    fn video_offer_on_pr_and_new_design_docs() {
        let t = codex_home();
        t.write(
            "home/.codex/skills/pjp-video-explainer-offer/SKILL.md",
            "x\n",
        );
        let sys = FakeSys::new(|_| unreachable!())
            .with_env(home_env(), &t.path().join("home").to_string_lossy());
        let pr = r#"{"hook_event_name":"PostToolUse","session_id":"s","tool_name":"shell","tool_input":{"command":"gh pr create -t x"},"tool_response":{"stdout":"https://github.com/o/r/pull/9\n","exit_code":0}}"#;
        let out = run("video-offer-nudge", pr, &sys).expect("知らせる");
        assert!(
            out.contains("[解説動画] PR を作った (https://github.com/o/r/pull/9)"),
            "{out}"
        );
        let patch = json!({
            "hook_event_name": "PostToolUse", "session_id": "s", "cwd": "/repo", "tool_name": "apply_patch",
            "tool_input": { "command": "*** Begin Patch\n*** Add File: docs/superpowers/specs/2026-01-01-x-design.md\n+x\n*** Update File: docs/adr/a.md\n*** End Patch" }
        })
        .to_string();
        let out = run("video-offer-nudge", &patch, &sys).expect("知らせる");
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        let msg = v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(msg.starts_with("[解説動画] 設計の文書を作った (/repo/docs/superpowers/specs/2026-01-01-x-design.md)"), "{msg}");
        assert!(
            !msg.contains('\n'),
            "直しただけのファイルでは知らせない: {msg}"
        );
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
        // 調べただけのコマンドの出力に、gh の文と前の PR の URL がある
        let grep = r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"git grep -n 'gh pr create'"},"tool_response":"x.sh:1: pull request update failed\nhttps://github.com/o/r/pull/1\n"}"#;
        assert_eq!(run("pr-assignee-nudge", grep, &sys), None);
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
        let linux_hooks = hooks::parity::deployed();
        let adapter = linux_hooks.path().join("codex-nudge-adapter.sh");
        let nudge_sh = linux_hooks.path().join("run-through-nudge.sh");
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
    fn many_names_answer_like_one_by_one() {
        let t = codex_home();
        for skill in ["pjp-dep-release-age", "pjp-rust"] {
            t.write(&format!("home/.codex/skills/{skill}/SKILL.md"), "x");
        }
        let sys: &'static FakeSys = Box::leak(Box::new(
            FakeSys::new(|_| crate::process::RunResult {
                exit: crate::process::Exit::Code(0),
                output: Vec::new(),
            })
            .with_env(home_env(), &t.path().join("home").to_string_lossy()),
        ));
        let pre: Vec<String> = NAMES
            .iter()
            .chain(&["lang-nudge"])
            .map(|n| (*n).to_string())
            .collect();
        let post: Vec<String> = NUDGES[1..].iter().map(|n| (*n).to_string()).collect();
        for (event, names, command, answers) in [
            ("PreToolUse", &pre, "ls -la", 0),
            ("PreToolUse", &pre, "gh gist create a.txt", 1),
            ("PreToolUse", &pre, "cargo add serde", 1),
            (
                "PreToolUse",
                &pre,
                "op read x; gh gist create a.txt; cargo add serde",
                3,
            ),
            ("PostToolUse", &post, "ls -la", 0),
            (
                "PostToolUse",
                &post,
                "gh pr create -t x; cat ~/.codex/skills/brainstorming/SKILL.md",
                2,
            ),
        ] {
            let input = json!({"hook_event_name": event, "session_id": "s", "cwd": t.path(), "tool_name": "Bash", "tool_input": {"command": command}, "tool_response": "https://github.com/o/r/pull/3"}).to_string();
            let singles: Vec<Value> = names
                .iter()
                .filter_map(|n| run(n, &input, sys))
                .map(|a| serde_json::from_str(a.trim()).unwrap())
                .collect();
            assert!(singles.len() >= answers, "{command}: {singles:?}");
            let all = run_all(names, &input, sys);
            if answers == 0 {
                assert_eq!((singles.len(), all), (0, None), "{command}");
                continue;
            }
            let texts = |key: &str| -> Vec<String> {
                singles
                    .iter()
                    .map(|s| field(s, &["hookSpecificOutput", key]))
                    .filter(|m| !m.is_empty())
                    .collect()
            };
            let all: Value = serde_json::from_str(all.unwrap().trim()).unwrap();
            let got = |key: &str| field(&all, &["hookSpecificOutput", key]);
            assert_eq!(got("hookEventName"), event);
            assert_eq!(
                got("permissionDecisionReason"),
                texts("permissionDecisionReason")
                    .first()
                    .cloned()
                    .unwrap_or_default(),
                "{command}"
            );
            assert_eq!(
                got("additionalContext"),
                texts("additionalContext").join("\n"),
                "{command}"
            );
        }
        for broken in ["", "{broken", "[]", "{}"] {
            assert_eq!(run_all(&pre, broken, sys), None, "{broken}");
        }
    }

    #[test]
    fn gathers_answers_like_the_linux_entry() {
        if !hooks::parity::available() {
            return;
        }
        let deny = |reason: &str| json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}});
        let say = |event: &str, text: &str| json!({"hookSpecificOutput": {"hookEventName": event, "additionalContext": text}});
        // event・答えを出す hook とその答え・落ちる hook
        type Case = (
            &'static str,
            Vec<(&'static str, Value)>,
            &'static [&'static str],
        );
        let cases: [Case; 4] = [
            (
                "PreToolUse",
                vec![
                    ("gist-guard", deny("1 つ目")),
                    ("public-vocab-guard", deny("2 つ目")),
                    ("lang-nudge", say("PreToolUse", "l")),
                    ("ntn-auth-nudge", say("PreToolUse", "n")),
                ],
                &["xref-guard", "install-iac-guard"],
            ),
            (
                "PreToolUse",
                vec![("lang-nudge", say("PreToolUse", "l"))],
                &[],
            ),
            ("PreToolUse", vec![], &["xref-guard"]),
            (
                "PostToolUse",
                vec![
                    ("pr-assignee-nudge", say("PostToolUse", "p")),
                    ("ntn-auth-nudge", say("PostToolUse", "n")),
                ],
                &[],
            ),
        ];
        for (event, answers, failed) in cases {
            let bodies: Vec<(&str, String)> = answers
                .iter()
                .map(|(n, a)| (*n, hooks::parity::says(a)))
                .chain(failed.iter().map(|n| (*n, "exit 3\n".to_string())))
                .collect();
            let bodies: Vec<(&str, &str)> = bodies.iter().map(|(n, b)| (*n, b.as_str())).collect();
            let t = hooks::parity::deployed_with(&bodies);
            let input = json!({"hook_event_name": event, "session_id": "s", "cwd": "/", "tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_response": "x"}).to_string();
            let entry = t.path().join("bash-hooks.sh");
            let linux = hooks::parity::run_bash_args(&entry, &[event, "codex"], &input, &[]);
            let ours = merged(&hooks::entry::Gathered {
                answers: answers
                    .iter()
                    .map(|(n, a)| ((*n).to_string(), format!("{a}\n")))
                    .collect(),
                failed: failed.iter().map(|n| (*n).to_string()).collect(),
            });
            assert_eq!(
                hooks::parity::parsed(&ours.unwrap_or_default()),
                hooks::parity::parsed(&linux),
                "{event} {answers:?} {failed:?}"
            );
        }
    }

    #[test]
    fn nudge_parity_with_linux_adapter() {
        if !hooks::parity::available() {
            return;
        }
        let linux_hooks = hooks::parity::deployed();
        let adapter = linux_hooks.path().join("codex-nudge-adapter.sh");
        let nudge_sh = linux_hooks.path().join("pr-assignee-nudge.sh");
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
                &[
                    ("HOME", Some(home.as_str())),
                    ("CODEX_HOME", None),
                    ("PJP_PR_ASSIGNEE", None),
                ],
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
