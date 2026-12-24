//! Windows の Antigravity (`agy`) の hook の口 (`dotfiles-agy.exe agy-hook <名前>…`)。
//!
//! Linux の `nix/files/agy/hooks/agy-hooks.sh` (入口 `bash-hooks.sh` が読む) に当たる。名前が 2 つ以上なら、1 回の起動で並べて流し、答えを 1 つに
//! する (`run_all`。agy は合う hook を 1 本ずつ順に起こすので、1 本ずつ登録すると、待ちが hook の数だけ延びる)。
//!
//! Antigravity が stdin に渡す camelCase の PreToolUse JSON を Claude Code 形式 (snake_case) へ変換して既存の Rust guard (`crate::hooks::run`) へ渡し、
//! `permissionDecision == "deny"` のときだけ `{"decision":"deny","reason":"..."}\n` を返す。
//! それ以外 (許可・沈黙・対象外ツール・不正 JSON・未知の guard 名) は常に `{"decision":"allow"}\n` を返す。
//! Windows の agy は run_command を PowerShell で流すので、シェルのコマンドは `tool_name` を `hooks::AGENT_SHELL_TOOL` (Windows では
//! `PowerShell`) にして渡し、guard に PowerShell の書き方で読ませる (Linux のアダプタは Bash)。
//!
//! 念押しの hook (nudge) は PostToolUse に、`agy-hook nudge-inject` は PreInvocation に登録する。agy の PostToolUse には文脈に文を差し込む口が
//! 無い (出力は overwriteResult だけ) ので、PostToolUse では入力を Claude Code の形へ直して nudge (`crate::hooks::pr_assignee_nudge`) を流し、出た文を会話ごとの控え
//! (`<artifactDirectoryPath>\scratch\dotfiles-nudge.jsonl`) に 1 行足すだけにする (stdout は `{}`)。video-offer-nudge も PostToolUse
//! (run_command と、新しく作る write_file・write_to_file) に、lang-nudge も PostToolUse (run_command) に置き、lang-nudge は PreToolUse の入力として流す
//! (agy の PreToolUse にも差し込む口が無い)。PreInvocation (モデルを呼ぶ直前。道具の結果を返したあとにも毎回走る) が控えを取り出して消し、同じ文を 1 回にまとめて injectSteps の systemMessage で差し込む
//! (控えが無ければ `{}`)。控えの形・取り出し方は bash の版と同じ。
//!
//! run-through-nudge (`agy-hook run-through-nudge` を PostToolUse の read_file・view_file に登録する) は、agy に Skill tool が無いので、
//! `~/.gemini/config/skills/<名前>/SKILL.md` を頭から読んだ read_file・view_file を Skill (`tool_input.skill` は <名前>) に直して流す
//! (`crate::hooks::run_through_nudge::run_for` に `agy` を渡し、素の名前を superpowers:<名前> と読ませる)。bash の版と同じ。

use crate::hooks::{self, field};
use crate::process::Sys;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Windows の Antigravity の PreToolUse に登録する guard 名 (7 件。ref-review-gate は repo の ref-review の skill の PR の関門の写しで、cwd から
/// 上の repo の `.claude/skills/*/scripts/` の pr_gate を見る)
pub const NAMES: [&str; 7] = [
    "docs-guard",
    "gist-guard",
    "install-iac-guard",
    crate::hooks::guard::op::NAME,
    "public-vocab-guard",
    "ref-review-gate",
    "xref-guard",
];

/// Windows の Antigravity の PostToolUse に登録する念押しの hook の名前 (Windows の Claude Code に写したもののうち、agy に場面のあるもの。
/// run-through-nudge は、runner の手順 agy-superpowers が配る superpowers の skill を読んだとき。lang-nudge は Claude Code では PreToolUse だが、
/// agy の PreToolUse には文を差し込む口が無いので PostToolUse に置き、PreToolUse の入力として流す (コマンドを打った後の知らせになる))
pub const NUDGES: [&str; 4] = [
    "lang-nudge",
    "pr-assignee-nudge",
    "run-through-nudge",
    "video-offer-nudge",
];

/// PreInvocation に登録する、控えを差し込む口の名前
pub const INJECT: &str = "nudge-inject";

/// allow の JSON 1 行
pub const ALLOW_JSON: &str = "{\"decision\":\"allow\"}\n";

/// PostToolUse・PreInvocation で何もしないときの JSON 1 行
pub const EMPTY_JSON: &str = "{}\n";

/// 念押しの控えのファイルの名前 (`<artifactDirectoryPath>\scratch\` の下。Linux の agy-hooks.sh と同じ)
pub const PENDING_NAME: &str = "dotfiles-nudge.jsonl";

/// Antigravity の hook を実行し、stdout へ出す JSON 1 行 (改行付き) を返す。guard の名前は PreToolUse、念押しの名前は PostToolUse、
/// `nudge-inject` は PreInvocation の口。
pub fn run(name: &str, raw: &str, sys: &dyn Sys) -> String {
    if name == INJECT {
        return inject(raw);
    }
    if NUDGES.contains(&name) {
        nudge(name, raw, sys);
        return EMPTY_JSON.to_string();
    }
    if !NAMES.contains(&name) {
        return ALLOW_JSON.to_string();
    }
    let Ok(input) = serde_json::from_str::<Value>(raw) else {
        return ALLOW_JSON.to_string();
    };
    match deny_reason(name, &input, sys) {
        Some(reason) => deny_json(&reason),
        None => ALLOW_JSON.to_string(),
    }
}

/// `names` の hook を 1 回で流し、stdout へ出す JSON 1 行を返す (`agy-hook <名前> <名前>…`)。guard (PreToolUse) は `names` の順で最初の「止める」の
/// わけだけを返す (agy は止めた hook の後ろを流さないので、1 本ずつ登録したときと同じ)。念押し (PostToolUse) は出た文を `names` の順で控えに足す。
/// 答えずに終わった hook の名前は、止めるときはわけの後ろに、ほかは控えに書く (どちらの出力にも画面に出す口が無い)
pub fn run_all(names: &[String], raw: &str, sys: &'static dyn Sys) -> String {
    if let [name] = names {
        return run(name, raw, sys);
    }
    let nudges = names.iter().all(|n| NUDGES.contains(&n.as_str()));
    let Ok(input) = serde_json::from_str::<Value>(raw).map(Arc::new) else {
        return if nudges { EMPTY_JSON } else { ALLOW_JSON }.to_string();
    };
    let checks = names.iter().map(|name| {
        let (n, input) = (name.clone(), Arc::clone(&input));
        let check: hooks::entry::Check = (
            name.clone(),
            Arc::new(move || {
                if nudges {
                    nudge_message(&n, &input, sys)
                } else if NAMES.contains(&n.as_str()) {
                    deny_reason(&n, &input, sys)
                } else {
                    None
                }
            }),
        );
        check
    });
    let got = hooks::entry::gather(checks.collect(), hooks::entry::CHECK_LIMIT, !nudges);
    finish(nudges, &input, got)
}

/// 集めた答え (guard は止めるわけ、念押しは文) から stdout へ出す JSON を作り、控えに書くものを書く
fn finish(nudges: bool, input: &Value, got: hooks::entry::Gathered) -> String {
    let notice = (!got.failed.is_empty()).then(|| hooks::entry::failed_notice(&got.failed));
    if !nudges && let Some((_, reason)) = got.answers.first() {
        return deny_json(&match notice {
            Some(notice) => format!("{reason}\n\n{notice}"),
            None => reason.clone(),
        });
    }
    let mut messages = got.answers;
    messages.extend(notice.map(|notice| ("agy-hook".to_string(), notice)));
    if let Some(dir) = artifact_dir(input) {
        keep(&dir, input, &messages);
    }
    if nudges { EMPTY_JSON } else { ALLOW_JSON }.to_string()
}

fn deny_json(reason: &str) -> String {
    format!("{}\n", json!({ "decision": "deny", "reason": reason }))
}

/// guard を流し、止めるならそのわけを返す
fn deny_reason(name: &str, input: &Value, sys: &dyn Sys) -> Option<String> {
    let claude_raw = to_claude_input(input)?.to_string();
    let answer = hooks::run(name, &claude_raw, sys)?;
    let parsed = serde_json::from_str::<Value>(answer.trim()).ok()?;
    (field(&parsed, &["hookSpecificOutput", "permissionDecision"]) == "deny")
        .then(|| field(&parsed, &["hookSpecificOutput", "permissionDecisionReason"]))
}

/// 入力の artifactDirectoryPath (agy が会話ごとに作る dir)。絶対パスの dir でなければ None
fn artifact_dir(input: &Value) -> Option<PathBuf> {
    let dir = PathBuf::from(field(input, &["artifactDirectoryPath"]));
    (dir.is_absolute() && dir.is_dir()).then_some(dir)
}

/// PostToolUse: nudge を流し、出た文を控えに足す (失敗はどれも黙って捨てる)。
fn nudge(name: &str, raw: &str, sys: &dyn Sys) {
    let Ok(input) = serde_json::from_str::<Value>(raw) else {
        return;
    };
    if let Some(dir) = artifact_dir(&input)
        && let Some(message) = nudge_message(name, &input, sys)
    {
        keep(&dir, &input, &[(name.to_string(), message)]);
    }
}

/// 念押しの hook を流し、文脈に差し込む文を返す
fn nudge_message(name: &str, input: &Value, sys: &dyn Sys) -> Option<String> {
    let config = hooks::home(sys)?.join(".gemini").join("config");
    let event = if name == "lang-nudge" {
        "PreToolUse"
    } else {
        "PostToolUse"
    };
    let claude_input = to_claude_post_input(input, event, &config.join("skills"))?;
    let answer = match name {
        "lang-nudge" => {
            let raw = claude_input.to_string();
            hooks::lang_nudge::run_in(&raw, &claude_input, &config, Some("agy"), sys)
        }
        "pr-assignee-nudge" => hooks::pr_assignee_nudge::run_in(&claude_input, &config, sys),
        "run-through-nudge" => hooks::run_through_nudge::run_for(&claude_input, Some("agy")),
        "video-offer-nudge" => hooks::video_offer_nudge::run_in(&claude_input, &config, sys),
        _ => None,
    }?;
    let parsed = serde_json::from_str::<Value>(answer.trim()).ok()?;
    let message = field(&parsed, &["hookSpecificOutput", "additionalContext"]);
    (!message.is_empty()).then_some(message)
}

/// 文 (hook の名前と文) を、渡した順で会話の控えに足す (失敗はどれも黙って捨てる)
fn keep(dir: &Path, input: &Value, messages: &[(String, String)]) {
    let scratch = dir.join("scratch");
    if messages.is_empty() || std::fs::create_dir_all(&scratch).is_err() {
        return;
    }
    let lines: String = messages
        .iter()
        .map(|(name, message)| {
            let line = json!({
                "nudge": name,
                "toolCallId": field(input, &["toolCall", "id"]),
                "message": message,
            });
            format!("{line}\n")
        })
        .collect();
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(scratch.join(PENDING_NAME))
    {
        let _ = f.write_all(lines.as_bytes());
    }
}

/// PreInvocation: 控えがあれば取り出して消し、injectSteps の systemMessage にした JSON 1 行を返す (同じ文は 1 回)。無ければ `{}`。
fn inject(raw: &str) -> String {
    let Ok(input) = serde_json::from_str::<Value>(raw) else {
        return EMPTY_JSON.to_string();
    };
    let Some(dir) = artifact_dir(&input) else {
        return EMPTY_JSON.to_string();
    };
    let pending = dir.join("scratch").join(PENDING_NAME);
    if !pending.is_file() {
        return EMPTY_JSON.to_string();
    }
    // 名前を替えてから読む (読んでいる間に足された行は次の控えに入り、次の呼び出しで届く)
    let taking = dir
        .join("scratch")
        .join(format!("{PENDING_NAME}.taking.{}", std::process::id()));
    if std::fs::rename(&pending, &taking).is_err() {
        return EMPTY_JSON.to_string();
    }
    let text = std::fs::read_to_string(&taking).unwrap_or_default();
    let _ = std::fs::remove_file(&taking);
    let mut messages: Vec<String> = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(Value::String(m)) = v.get("message")
            && !m.is_empty()
            && !messages.contains(m)
        {
            messages.push(m.clone());
        }
    }
    if messages.is_empty() {
        return EMPTY_JSON.to_string();
    }
    format!(
        "{}\n",
        json!({ "injectSteps": [{ "systemMessage": { "systemMessage": messages.join("\n") } }] })
    )
}

/// Antigravity の PostToolUse 入力を、念押しの hook が読む Claude Code の入力へ変換する (Linux の agy-hooks.sh と同じ)。
/// run_command と、新しく作る write_file・write_to_file と、skill の置き場 `skills` (`~/.gemini/config/skills`) の `<名前>/SKILL.md` を頭から読む
/// read_file・view_file だけ。run_command はシェルのコマンド (`tool_name` は `hooks::AGENT_SHELL_TOOL`) にし、`result` (agy が渡す道具の
/// 出力の文) を `tool_response.stdout`、`error` を `error` へ。write_file (`Path`)・write_to_file (`TargetFile`) は Overwrite も Append も true でなく
/// error が空なら、新しく作ったとみて Write (`tool_response.type` は create。agy は、Overwrite が無ければ既にあるファイルに書けない)。
/// read_file・view_file は Skill (`tool_input.skill` は <名前>、`tool_response.success` は error が空か)。session_id に conversationId、
/// subagent の中 (rootConversationId が違う) なら agent_id も渡す。`event` は hook_event_name (lang-nudge は PreToolUse)。
pub fn to_claude_post_input(input: &Value, event: &str, skills: &Path) -> Option<Value> {
    let tc = input.get("toolCall")?.as_object()?;
    let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
    let args = tc.get("args").cloned().unwrap_or_else(|| json!({}));
    let conv = field(input, &["conversationId"]);
    let root = field(input, &["rootConversationId"]);
    let err = field(input, &["error"]);
    let mut v = json!({
        "hook_event_name": event,
        "cwd": field(input, &["cwd"]),
        "session_id": conv,
    });
    match name {
        "run_command" => {
            v["tool_name"] = json!(hooks::AGENT_SHELL_TOOL);
            v["tool_input"] = json!({ "command": field(&args, &["CommandLine"]) });
            v["tool_response"] =
                json!({ "stdout": input.get("result").and_then(Value::as_str).unwrap_or("") });
            if !err.is_empty() {
                v["error"] = Value::String(err);
            }
        }
        "write_file" | "write_to_file"
            if err.is_empty()
                && args.get("Overwrite") != Some(&Value::Bool(true))
                && args.get("Append") != Some(&Value::Bool(true)) =>
        {
            let key = if name == "write_file" {
                "Path"
            } else {
                "TargetFile"
            };
            v["tool_name"] = json!("Write");
            v["tool_input"] = json!({
                "file_path": resolve_path(&field(&args, &[key]), &field(input, &["cwd"]))
            });
            v["tool_response"] = json!({ "type": "create" });
        }
        "read_file" | "view_file" if reads_from_top(&args) => {
            let path = ["Path", "AbsolutePath"]
                .iter()
                .find_map(|k| {
                    args.get(*k)
                        .filter(|p| !matches!(p, Value::Null | Value::Bool(false)))
                })?
                .as_str()?;
            let skill = hooks::skill_md_name_under(path, skills)?;
            v["tool_name"] = json!("Skill");
            v["tool_input"] = json!({ "skill": skill });
            v["tool_response"] = json!({ "success": err.is_empty() });
        }
        _ => return None,
    }
    if !root.is_empty() && !conv.is_empty() && root != conv {
        v["agent_id"] = Value::String(conv);
    }
    Some(v)
}

/// read_file・view_file を頭から読んだか (`StartLine` が無いか 1 以下。bash の `(($args.StartLine // 1) | tonumber?) // 1) <= 1`)
fn reads_from_top(args: &Value) -> bool {
    let start = match args.get("StartLine") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(1.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(1.0),
        _ => 1.0,
    };
    start <= 1.0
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

/// Antigravity の PreToolUse 入力 (camelCase) を Claude Code の PreToolUse 入力 (snake_case) へ変換する。run_command はシェルのコマンド
/// (`tool_name` は `hooks::AGENT_SHELL_TOOL`、cwd は `Cwd` が在る dir ならそれ (`hooks::shell_cwd`))
pub fn to_claude_input(input: &Value) -> Option<Value> {
    to_claude_input_as(input, hooks::AGENT_SHELL_TOOL)
}

/// `to_claude_input` の、run_command の `tool_name` を `shell` にしたもの (試験で PowerShell の読み方を Linux でも確かめるため)
pub fn to_claude_input_as(input: &Value, shell: &str) -> Option<Value> {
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
                "tool_name": shell,
                "cwd": hooks::shell_cwd(&cwd, args.get("Cwd").and_then(Value::as_str).unwrap_or("")),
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
    //! - 名前を 2 つ以上渡す: guard は渡した順で最初に止めるものの答え、念押しは 1 本ずつ流したときと同じ控えになる。壊れた入力でも allow・`{}`
    //! - 答えのまとめ方 (最初の「止める」のわけ・答えずに終わった hook の名前の書き場所・控えの順) が、同じ答えを出す偽の hook を並べた Linux の
    //!   入口と同じ (DOTFILES_WIN_BASH_PARITY=1)
    //! - 念押し: PostToolUse の run_command を Bash (result → tool_response.stdout・error・session_id・subagent の agent_id) に直し、
    //!   pr-assignee-nudge の文を `<artifactDirectoryPath>/scratch/dotfiles-nudge.jsonl` に足して `{}` を返す。skill は
    //!   `~/.gemini/config/skills` で見る。nudge-inject は控えを injectSteps の systemMessage にして消し (同じ文は 1 回)、2 回目は `{}`
    //! - 念押し: artifactDirectoryPath が無い・相対・壊れた JSON・対象外のツールでは `{}` で、控えを書かない
    //! - 念押し: Linux の agy-nudge-adapter.sh + pr-assignee-nudge.sh と同じ文が差し込まれる (DOTFILES_WIN_BASH_PARITY=1)
    //! - run-through-nudge: `~/.gemini/config/skills/<名前>/SKILL.md` を頭から (StartLine が無いか 1 以下) 読む read_file・view_file
    //!   (Path・AbsolutePath) を Skill (success は error が空か) に直し、superpowers の 4 つの skill なら `~/.gemini/AGENTS.md` を指す文を控えに
    //!   足す。置き場の外・途中から読む・subagent の中では足さない。Linux の agy-nudge-adapter.sh + run-through-nudge.sh と同じ文が差し込まれる
    //!   (DOTFILES_WIN_BASH_PARITY=1)
    //! - run_command は Windows では PowerShell として guard に渡り、PowerShell の lexer だけが読む形 (Start-Process の後ろの op.exe) も止める
    //! - op-guard・public-vocab-guard・ref-review-gate を guard として流す (素の op.exe を止め、承認の要らない op と op-reason は通す)
    //! - run_command の `Cwd` (絶対パスか、cwd からの相対パス) が在る dir なら guard の cwd にし、無い・ファイル・文字列でない・cwd の無い
    //!   相対パスなら入力の cwd のまま
    //! - lang-nudge: PostToolUse の run_command を PreToolUse の入力として流し、agy の言い方 (Skill tool と書かない) の文を控えに書く
    //! - video-offer-nudge: 新しく作る write_file・write_to_file (Overwrite・Append が無い) の設計の文書で文を控えに書き、上書きでは書かない

    use super::*;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn home_env() -> &'static str {
        if cfg!(windows) { "USERPROFILE" } else { "HOME" }
    }

    /// home に agy の pjp-gh-pr-create skill を置いた TempDir と、会話の dir
    fn nudge_home() -> (TempDir, PathBuf) {
        let t = TempDir::new("agy-nudge");
        t.write(
            "home/.gemini/config/skills/pjp-gh-pr-create/SKILL.md",
            "x\n",
        );
        let brain = t.path().join("brain").join("conv-1");
        std::fs::create_dir_all(&brain).unwrap();
        (t, brain)
    }

    fn post_input(brain: &Path, command: &str, result: &str) -> String {
        json!({
            "hookEventName": "PostToolUse",
            "conversationId": "conv-1",
            "rootConversationId": "conv-1",
            "artifactDirectoryPath": brain.to_string_lossy(),
            "cwd": "C:\\repo",
            "toolCall": { "id": "call_1", "name": "run_command", "args": { "CommandLine": command } },
            "result": result,
            "error": ""
        })
        .to_string()
    }

    #[test]
    fn converts_post_tool_use_run_command() {
        let v = to_claude_post_input(
            &json!({
                "conversationId": "child", "rootConversationId": "root", "cwd": "/w",
                "toolCall": { "name": "run_command", "args": { "CommandLine": "gh pr create" } },
                "result": "out\n", "error": "exit status 1"
            }),
            "PostToolUse",
            Path::new("/h/.gemini/config/skills"),
        )
        .unwrap();
        assert_eq!(
            v,
            json!({
                "hook_event_name": "PostToolUse", "cwd": "/w", "session_id": "child", "agent_id": "child",
                "tool_name": hooks::AGENT_SHELL_TOOL, "tool_input": { "command": "gh pr create" },
                "tool_response": { "stdout": "out\n" }, "error": "exit status 1"
            })
        );
        assert!(
            to_claude_post_input(
                &json!({ "toolCall": { "name": "write_to_file", "args": { "TargetFile": "a", "Overwrite": true } } }),
                "PostToolUse",
                Path::new("/h/.gemini/config/skills")
            )
            .is_none()
        );
    }

    #[test]
    fn nudge_records_then_inject_delivers_once() {
        let (t, brain) = nudge_home();
        let sys = FakeSys::new(|_| unreachable!())
            .with_env(home_env(), &t.path().join("home").to_string_lossy());
        let out = run(
            "pr-assignee-nudge",
            &post_input(
                &brain,
                "gh pr create -t x -b y",
                "Command exited with code 0.\n\nhttps://github.com/o/r/pull/7\n",
            ),
            &sys,
        );
        assert_eq!(out, EMPTY_JSON);
        // 同じ文がもう 1 行あっても 1 回だけ差し込む
        let _ = run(
            "pr-assignee-nudge",
            &post_input(
                &brain,
                "gh pr create -t x -b y",
                "https://github.com/o/r/pull/7\n",
            ),
            &sys,
        );
        let pending = brain.join("scratch").join(PENDING_NAME);
        assert_eq!(
            std::fs::read_to_string(&pending).unwrap().lines().count(),
            2
        );

        let inject_input = json!({ "hookEventName": "PreInvocation", "artifactDirectoryPath": brain.to_string_lossy() }).to_string();
        let out = run(INJECT, &inject_input, &sys);
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        let text = v["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap();
        assert!(
            text.starts_with("[assignee]") && text.contains("https://github.com/o/r/pull/7"),
            "{text}"
        );
        assert!(!text.contains('\n'), "同じ文は 1 回: {text}");
        assert_eq!(v.as_object().unwrap().len(), 1);
        assert!(!pending.exists());
        assert_eq!(run(INJECT, &inject_input, &sys), EMPTY_JSON);
        let left: Vec<_> = std::fs::read_dir(brain.join("scratch")).unwrap().collect();
        assert!(left.is_empty(), "取り出しの一時ファイルを残さない");
    }

    #[test]
    fn nudge_is_quiet_on_bad_input() {
        let (t, brain) = nudge_home();
        let sys = FakeSys::new(|_| unreachable!())
            .with_env(home_env(), &t.path().join("home").to_string_lossy());
        let pending = brain.join("scratch").join(PENDING_NAME);
        for input in [
            "not json".to_string(),
            r#"{"artifactDirectoryPath":"rel\\dir","toolCall":{"name":"run_command","args":{"CommandLine":"gh pr create"}},"result":"https://github.com/o/r/pull/1"}"#.to_string(),
            json!({ "artifactDirectoryPath": brain.to_string_lossy(), "toolCall": { "name": "view_file", "args": {} } }).to_string(),
            post_input(&brain, "gh pr create -a @me", "https://github.com/o/r/pull/1\n"),
            // 調べただけのコマンドの出力に、gh の文と前の PR の URL がある
            post_input(&brain, "git grep -n 'gh pr create'", "x.sh:1: pull request update failed\nhttps://github.com/o/r/pull/1\n"),
        ] {
            assert_eq!(run("pr-assignee-nudge", &input, &sys), EMPTY_JSON, "{input}");
            assert!(!pending.exists(), "{input}");
        }
        assert_eq!(run(INJECT, "not json", &sys), EMPTY_JSON);
        assert_eq!(
            run(
                INJECT,
                r#"{"artifactDirectoryPath":"/nonexistent/x"}"#,
                &sys
            ),
            EMPTY_JSON
        );
        // skill が無ければ黙る
        let bare = TempDir::new("agy-nudge-bare");
        let sys =
            FakeSys::new(|_| unreachable!()).with_env(home_env(), &bare.path().to_string_lossy());
        let _ = run(
            "pr-assignee-nudge",
            &post_input(&brain, "gh pr create", "https://github.com/o/r/pull/1\n"),
            &sys,
        );
        assert!(!pending.exists());
    }

    /// Linux の agy-nudge-adapter.sh + pr-assignee-nudge.sh と同じ文が差し込まれる
    fn read_input(brain: &Path, tool: &str, args: Value, extra: Value) -> String {
        let mut v = json!({
            "hookEventName": "PostToolUse",
            "conversationId": "conv-1",
            "rootConversationId": "conv-1",
            "artifactDirectoryPath": brain.to_string_lossy(),
            "cwd": "/repo",
            "toolCall": { "id": "call_2", "name": tool, "args": args },
            "result": "Showing lines 1-10",
            "error": ""
        });
        if let (Value::Object(m), Value::Object(e)) = (&mut v, extra) {
            m.extend(e);
        }
        v.to_string()
    }

    #[test]
    fn converts_skill_md_reads() {
        let skills = Path::new("/h/.gemini/config/skills");
        let conv = |tool: &str, args: Value, extra: Value| {
            let mut v = json!({ "conversationId": "c", "rootConversationId": "c", "cwd": "/w", "error": "",
                "toolCall": { "name": tool, "args": args } });
            if let (Value::Object(m), Value::Object(e)) = (&mut v, extra) {
                m.extend(e);
            }
            to_claude_post_input(&v, "PostToolUse", skills)
        };
        assert_eq!(
            conv(
                "read_file",
                json!({ "Path": "/h/.gemini/config/skills/brainstorming/SKILL.md", "StartLine": 1, "EndLine": 100 }),
                json!({})
            ),
            Some(json!({
                "hook_event_name": "PostToolUse", "cwd": "/w", "session_id": "c",
                "tool_name": "Skill", "tool_input": { "skill": "brainstorming" }, "tool_response": { "success": true }
            }))
        );
        let v = conv(
            "view_file",
            json!({ "AbsolutePath": "/h/.gemini/config/skills/writing-plans/SKILL.md" }),
            json!({ "error": "no such file" }),
        )
        .unwrap();
        assert_eq!(v["tool_response"]["success"], false);
        for args in [
            json!({ "Path": "/h/.gemini/config/skills/brainstorming/SKILL.md", "StartLine": 101 }),
            json!({ "Path": "/h/.gemini/config/skills/brainstorming/references/x.md" }),
            json!({ "Path": "/repo/.agents/skills/brainstorming/SKILL.md" }),
            json!({ "Path": 3 }),
        ] {
            assert!(
                conv("read_file", args.clone(), json!({})).is_none(),
                "{args}"
            );
        }
        if cfg!(windows) {
            let v = to_claude_post_input(
                &json!({ "toolCall": { "name": "read_file", "args": { "Path": r"c:\users\a\.gemini\config\skills\brainstorming\SKILL.md" } } }),
                "PostToolUse",
                Path::new(r"C:\Users\a\.gemini\config\skills"),
            )
            .unwrap();
            assert_eq!(v["tool_input"]["skill"], "brainstorming");
        }
    }

    #[test]
    fn run_through_records_skill_md_reads() {
        let (t, brain) = nudge_home();
        let home = t.path().join("home");
        let sys = FakeSys::new(|_| unreachable!()).with_env(home_env(), &home.to_string_lossy());
        let skills = home.join(".gemini").join("config").join("skills");
        let md = |n: &str| {
            skills
                .join(n)
                .join("SKILL.md")
                .to_string_lossy()
                .into_owned()
        };
        let pending = brain.join("scratch").join(PENDING_NAME);
        // subagent の中・4 つ以外の skill では足さない
        for input in [
            read_input(
                &brain,
                "read_file",
                json!({ "Path": md("brainstorming") }),
                json!({ "rootConversationId": "conv-0" }),
            ),
            read_input(
                &brain,
                "read_file",
                json!({ "Path": md("test-driven-development") }),
                json!({}),
            ),
        ] {
            assert_eq!(run("run-through-nudge", &input, &sys), EMPTY_JSON);
            assert!(!pending.exists(), "{input}");
        }
        let out = run(
            "run-through-nudge",
            &read_input(
                &brain,
                "read_file",
                json!({ "Path": md("brainstorming"), "StartLine": 1 }),
                json!({}),
            ),
            &sys,
        );
        assert_eq!(out, EMPTY_JSON);
        let inject_input = json!({ "artifactDirectoryPath": brain.to_string_lossy() }).to_string();
        let v: Value = serde_json::from_str(run(INJECT, &inject_input, &sys).trim()).unwrap();
        let text = v["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap();
        assert!(
            text.starts_with("[走り切り] superpowers:brainstorming を読んだ。"),
            "{text}"
        );
        assert!(text.contains("(~/.gemini/AGENTS.md「"), "{text}");
    }

    #[test]
    fn run_through_parity_with_linux_adapter() {
        if !hooks::parity::available() {
            return;
        }
        let linux_hooks = hooks::parity::deployed();
        let adapter = linux_hooks.path().join("agy-nudge-adapter.sh");
        let nudge_sh = linux_hooks.path().join("run-through-nudge.sh");
        let nudge_arg = nudge_sh.to_string_lossy().into_owned();
        let cases: [(&str, &str, Value, Value); 6] = [
            (
                "read_file",
                "brainstorming",
                json!({ "StartLine": 1, "EndLine": 100 }),
                json!({}),
            ),
            ("view_file", "writing-plans", json!({}), json!({})),
            (
                "read_file",
                "using-git-worktrees",
                json!({ "StartLine": "1" }),
                json!({}),
            ),
            (
                "read_file",
                "finishing-a-development-branch",
                json!({}),
                json!({ "error": "denied" }),
            ),
            (
                "read_file",
                "brainstorming",
                json!({ "StartLine": 40 }),
                json!({}),
            ),
            ("read_file", "systematic-debugging", json!({}), json!({})),
        ];
        for (tool, skill, more, extra) in cases {
            let input_for = |home: &Path, brain: &Path| {
                let path = home
                    .join(".gemini/config/skills")
                    .join(skill)
                    .join("SKILL.md")
                    .to_string_lossy()
                    .into_owned();
                let key = if tool == "view_file" {
                    "AbsolutePath"
                } else {
                    "Path"
                };
                let mut args = json!({ key: path });
                if let (Value::Object(m), Value::Object(e)) = (&mut args, more.clone()) {
                    m.extend(e);
                }
                read_input(brain, tool, args, extra.clone())
            };
            let (t, brain) = nudge_home();
            let home = t.path().join("home");
            let home_s = home.to_string_lossy().into_owned();
            let envs = [("HOME", Some(home_s.as_str()))];
            let out = hooks::parity::run_bash_args(
                &adapter,
                &[&nudge_arg],
                &input_for(&home, &brain),
                &envs,
            );
            assert_eq!(out.trim(), "{}");
            let inject_input =
                json!({ "artifactDirectoryPath": brain.to_string_lossy() }).to_string();
            let linux = hooks::parity::run_bash_args(&adapter, &["--inject"], &inject_input, &envs);
            let (t2, brain2) = nudge_home();
            let home2 = t2.path().join("home");
            let sys =
                FakeSys::new(|_| unreachable!()).with_env(home_env(), &home2.to_string_lossy());
            assert_eq!(
                run("run-through-nudge", &input_for(&home2, &brain2), &sys),
                EMPTY_JSON
            );
            let inject_input2 =
                json!({ "artifactDirectoryPath": brain2.to_string_lossy() }).to_string();
            let ours = run(INJECT, &inject_input2, &sys);
            assert_eq!(
                hooks::parity::parsed(&ours),
                hooks::parity::parsed(&linux),
                "{tool} {skill} {more} {extra}"
            );
        }
    }

    #[test]
    fn nudge_parity_with_linux_adapter() {
        if !hooks::parity::available() {
            return;
        }
        let linux_hooks = hooks::parity::deployed();
        let adapter = linux_hooks.path().join("agy-nudge-adapter.sh");
        let nudge_sh = linux_hooks.path().join("pr-assignee-nudge.sh");
        let nudge_arg = nudge_sh.to_string_lossy().into_owned();
        for (cmd, result) in [
            ("gh pr create -t x -b y", "https://github.com/o/r/pull/3\n"),
            (
                "gh pr create -t x -a @me",
                "https://github.com/o/r/pull/3\n",
            ),
            (
                "gh pr create -t x",
                "https://github.com/o/r/pull/3\npull request update failed\n",
            ),
            ("git status", "On branch main\n"),
        ] {
            let input_for = |brain: &Path| post_input(brain, cmd, result);
            // Linux の版
            let (t, brain) = nudge_home();
            let home = t.path().join("home").to_string_lossy().into_owned();
            let envs = [("HOME", Some(home.as_str())), ("PJP_PR_ASSIGNEE", None)];
            let out =
                hooks::parity::run_bash_args(&adapter, &[&nudge_arg], &input_for(&brain), &envs);
            assert_eq!(out.trim(), "{}");
            let inject_input =
                json!({ "artifactDirectoryPath": brain.to_string_lossy() }).to_string();
            let linux = hooks::parity::run_bash_args(&adapter, &["--inject"], &inject_input, &envs);
            // Rust の版 (別の会話の dir で)
            let (t2, brain2) = nudge_home();
            let sys = FakeSys::new(|_| unreachable!())
                .with_env(home_env(), &t2.path().join("home").to_string_lossy());
            assert_eq!(
                run("pr-assignee-nudge", &input_for(&brain2), &sys),
                EMPTY_JSON
            );
            let inject_input2 =
                json!({ "artifactDirectoryPath": brain2.to_string_lossy() }).to_string();
            let ours = run(INJECT, &inject_input2, &sys);
            assert_eq!(
                hooks::parity::parsed(&ours),
                hooks::parity::parsed(&linux),
                "{cmd}"
            );
        }
    }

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
        assert_eq!(cmd["tool_name"], hooks::AGENT_SHELL_TOOL);
        assert_eq!(cmd["tool_input"]["command"], "git status");

        assert!(
            to_claude_input(&json!({
                "cwd": "/w",
                "toolCall": { "name": "read_file", "args": { "Path": "a.txt" } }
            }))
            .is_none()
        );
    }

    /// run_command の Cwd が在る dir なら、それを guard の cwd にする
    #[test]
    fn command_cwd_becomes_the_guard_cwd() {
        let t = TempDir::new("agy-cwd");
        t.write("base/sub/a.txt", "x\n");
        t.write("other/b.txt", "x\n");
        let path = |rel: &str| t.path().join(rel).to_string_lossy().into_owned();
        let cwd_of = |cwd: &str, dir: Value| {
            let v = to_claude_input(&json!({ "cwd": cwd, "toolCall": { "name": "run_command",
                "args": { "CommandLine": "git push", "Cwd": dir } } }))
            .unwrap();
            assert_eq!(v["tool_input"], json!({ "command": "git push" }));
            v["cwd"].as_str().unwrap().to_string()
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

    /// Windows では run_command を PowerShell の書き方で guard に渡す (PowerShell の lexer だけが読む Start-Process の後ろの op.exe も止める)
    #[test]
    fn shell_commands_are_read_as_powershell_on_windows() {
        let sys = FakeSys::new(|_| unreachable!());
        let raw = json!({ "cwd": "/w", "toolCall": { "name": "run_command",
            "args": { "CommandLine": "Start-Process op.exe -ArgumentList 'item list' -Wait" } } });
        let ps = to_claude_input_as(&raw, "PowerShell").unwrap();
        assert_eq!(ps["tool_name"], "PowerShell");
        let answer = hooks::run(hooks::guard::op::NAME, &ps.to_string(), &sys).unwrap();
        assert!(answer.contains("\"deny\""), "{answer}");
        assert_eq!(hooks::AGENT_SHELL_TOOL == "PowerShell", cfg!(windows));
        let out = run(hooks::guard::op::NAME, &raw.to_string(), &sys);
        if cfg!(windows) {
            let v: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(v["decision"], "deny", "{out}");
            assert!(v["reason"].as_str().unwrap().contains("op-reason --reason"));
        }
    }

    /// op-guard・public-vocab-guard・ref-review-gate も PreToolUse の guard として流す (素の op.exe を止め、承認の要らないものは通す)
    #[test]
    fn op_guard_denies_direct_op() {
        let sys = FakeSys::new(|_| unreachable!());
        let input = |cmd: &str| {
            json!({ "cwd": "/w", "toolCall": { "name": "run_command", "args": { "CommandLine": cmd } } })
                .to_string()
        };
        for name in [
            hooks::guard::op::NAME,
            "public-vocab-guard",
            "ref-review-gate",
        ] {
            assert!(NAMES.contains(&name), "{name}");
        }
        let v: Value =
            serde_json::from_str(&run("op-guard", &input("op.exe item get example"), &sys))
                .unwrap();
        assert_eq!(v["decision"], "deny");
        assert_eq!(run("op-guard", &input("op whoami"), &sys), ALLOW_JSON);
        assert_eq!(
            run("op-guard", &input("op-reason --reason x item list"), &sys),
            ALLOW_JSON
        );
        // ref-review-gate は repo の skill が無い所では黙る
        assert_eq!(
            run("ref-review-gate", &input("gh pr create -t x"), &sys),
            ALLOW_JSON
        );
    }

    /// lang-nudge は PostToolUse の run_command を PreToolUse の入力として流し、agy の言い方の文を控えに書く
    #[test]
    fn lang_nudge_records_for_agy() {
        let (t, brain) = nudge_home();
        t.write("home/.gemini/config/skills/pjp-rust/SKILL.md", "x\n");
        let sys = FakeSys::new(|_| unreachable!())
            .with_env(home_env(), &t.path().join("home").to_string_lossy());
        assert_eq!(
            run(
                "lang-nudge",
                &post_input(&brain, "cargo new demo", "Created"),
                &sys
            ),
            EMPTY_JSON
        );
        let inject_input = json!({ "artifactDirectoryPath": brain.to_string_lossy() }).to_string();
        let v: Value = serde_json::from_str(run(INJECT, &inject_input, &sys).trim()).unwrap();
        let text = v["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap();
        assert!(
            text.starts_with("[言語の skill] Rust の作業は、`pjp-rust` skill を読んでから進める"),
            "{text}"
        );
        assert!(!text.contains("Skill tool"), "{text}");
        // 当たらないコマンドは書かない
        let _ = run("lang-nudge", &post_input(&brain, "git status", "ok"), &sys);
        assert!(!brain.join("scratch").join(PENDING_NAME).exists());
    }

    /// video-offer-nudge は新しく作る write_file・write_to_file (Overwrite・Append が無い) を Write の create として流す
    #[test]
    fn video_offer_records_new_design_docs() {
        let (t, brain) = nudge_home();
        t.write(
            "home/.gemini/config/skills/pjp-video-explainer-offer/SKILL.md",
            "x\n",
        );
        let home = t.path().join("home");
        let sys = FakeSys::new(|_| unreachable!()).with_env(home_env(), &home.to_string_lossy());
        let pending = brain.join("scratch").join(PENDING_NAME);
        for (session, tool, key) in [
            ("conv-1", "write_file", "Path"),
            ("conv-2", "write_to_file", "TargetFile"),
        ] {
            let write = |more: Value| {
                let mut args = more;
                args[key] = json!("docs/superpowers/specs/2026-01-01-x-design.md");
                json!({
                    "conversationId": session, "rootConversationId": session,
                    "artifactDirectoryPath": brain.to_string_lossy(), "cwd": "/repo",
                    "toolCall": { "id": "c", "name": tool, "args": args }, "error": ""
                })
                .to_string()
            };
            let _ = run(
                "video-offer-nudge",
                &write(json!({"Overwrite": true})),
                &sys,
            );
            assert!(!pending.exists(), "上書きは新しく作ったのではない: {tool}");
            assert_eq!(
                run("video-offer-nudge", &write(json!({})), &sys),
                EMPTY_JSON
            );
            let inject_input =
                json!({ "artifactDirectoryPath": brain.to_string_lossy() }).to_string();
            let v: Value = serde_json::from_str(run(INJECT, &inject_input, &sys).trim()).unwrap();
            let text = v["injectSteps"][0]["systemMessage"]["systemMessage"]
                .as_str()
                .unwrap_or_else(|| panic!("{tool}: {v}"));
            assert!(text.starts_with("[解説動画] 設計の文書を作った"), "{text}");
            assert!(
                text.contains("/repo/docs/superpowers/specs/2026-01-01-x-design.md"),
                "{text}"
            );
        }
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

    /// 控えの行 (hook の名前と文)
    fn pending(brain: &Path) -> Vec<(String, String)> {
        std::fs::read_to_string(brain.join("scratch").join(PENDING_NAME))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .map(|v| (field(&v, &["nudge"]), field(&v, &["message"])))
            .collect()
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| (*n).to_string()).collect()
    }

    #[test]
    fn many_names_answer_like_one_by_one() {
        let (t, brain) = nudge_home();
        t.write(
            "home/.gemini/config/skills/pjp-dep-release-age/SKILL.md",
            "x",
        );
        let sys: &'static FakeSys = Box::leak(Box::new(
            FakeSys::new(|_| crate::process::RunResult {
                exit: crate::process::Exit::Code(0),
                output: Vec::new(),
            })
            .with_env(home_env(), &t.path().join("home").to_string_lossy()),
        ));
        let mut denied = 0;
        for command in [
            "ls -la",
            "gh gist create a.txt",
            "pip install foo",
            "op read op://a/b/c",
            "op read x; gh gist create a.txt; pip install foo",
        ] {
            let input = json!({"cwd": brain.to_string_lossy(), "toolCall": {"name": "run_command", "args": {"CommandLine": command}}}).to_string();
            let want = NAMES
                .iter()
                .map(|n| run(n, &input, sys))
                .find(|a| a != ALLOW_JSON);
            denied += usize::from(want.is_some());
            assert_eq!(
                run_all(&names(&NAMES), &input, sys),
                want.unwrap_or_else(|| ALLOW_JSON.to_string()),
                "{command}"
            );
        }
        assert_eq!(denied, 4);

        let input = post_input(
            &brain,
            "npm install x; gh pr create -t x",
            "https://github.com/o/r/pull/3",
        );
        for name in NUDGES {
            assert_eq!(run(name, &input, sys), EMPTY_JSON);
        }
        let want = pending(&brain);
        assert!(want.len() >= 2, "{want:?}");
        std::fs::remove_dir_all(brain.join("scratch")).unwrap();
        assert_eq!(run_all(&names(&NUDGES), &input, sys), EMPTY_JSON);
        assert_eq!(pending(&brain), want);

        for broken in ["", "{broken", "[]", "{}"] {
            assert_eq!(run_all(&names(&NAMES), broken, sys), ALLOW_JSON, "{broken}");
            assert_eq!(
                run_all(&names(&NUDGES), broken, sys),
                EMPTY_JSON,
                "{broken}"
            );
        }
    }

    #[test]
    fn gathers_answers_like_the_linux_entry() {
        if !hooks::parity::available() {
            return;
        }
        let got = |answers: &[(&str, &str)], failed: &[&str]| hooks::entry::Gathered {
            answers: answers
                .iter()
                .map(|(n, a)| ((*n).to_string(), (*a).to_string()))
                .collect(),
            failed: names(failed),
        };
        let deny = |reason: &str| {
            hooks::parity::says(
                &json!({"hookSpecificOutput": {"permissionDecision": "deny", "permissionDecisionReason": reason}}),
            )
        };
        let say = |text: &str| {
            hooks::parity::says(&json!({"hookSpecificOutput": {"additionalContext": text}}))
        };
        let (_t, brain) = nudge_home();
        let scratch = brain.join("scratch");
        let input = post_input(&brain, "ls", "x");
        let v: Value = serde_json::from_str(&input).unwrap();
        let linux = |event: &str, bodies: &[(&str, &str)]| {
            let _ = std::fs::remove_dir_all(&scratch);
            let t = hooks::parity::deployed_with(bodies);
            let entry = t.path().join("bash-hooks.sh");
            let out = hooks::parity::run_bash_args(&entry, &[event, "agy"], &input, &[]);
            let kept: Vec<String> = pending(&brain).into_iter().map(|(_, m)| m).collect();
            let _ = std::fs::remove_dir_all(&scratch);
            (hooks::parity::parsed(&out), kept)
        };
        let ours = |nudges: bool, g: hooks::entry::Gathered| {
            let out = finish(nudges, &v, g);
            let kept: Vec<String> = pending(&brain).into_iter().map(|(_, m)| m).collect();
            (hooks::parity::parsed(&out), kept)
        };
        // 止めるとき: 最初のわけの後ろに、答えずに終わった hook の名前
        assert_eq!(
            ours(
                false,
                got(&[("install-iac-guard", "1 つ目")], &["gist-guard"])
            ),
            linux(
                "PreToolUse",
                &[
                    ("gist-guard", "exit 3\n"),
                    ("install-iac-guard", &deny("1 つ目")),
                    ("xref-guard", &deny("2 つ目")),
                ]
            )
        );
        // 止めないとき: 名前は控えに
        assert_eq!(
            ours(false, got(&[], &["gist-guard", "xref-guard"])),
            linux(
                "PreToolUse",
                &[("gist-guard", "exit 3\n"), ("xref-guard", "exit 3\n")]
            )
        );
        let _ = std::fs::remove_dir_all(&scratch);
        assert_eq!(
            ours(
                true,
                got(
                    &[("lang-nudge", "l"), ("pr-assignee-nudge", "p")],
                    &["video-offer-nudge"]
                )
            ),
            linux(
                "PostToolUse",
                &[
                    ("lang-nudge", &say("l")),
                    ("pr-assignee-nudge", &say("p")),
                    ("video-offer-nudge", "exit 3\n"),
                ]
            )
        );
    }

    /// Linux の agy-pretool-adapter.sh + gist-guard.sh と判定 (decision) が一致する
    #[test]
    fn parity_with_linux_adapter() {
        if !hooks::parity::available() {
            return;
        }
        let linux_hooks = hooks::parity::deployed();
        let adapter = linux_hooks.path().join("agy-pretool-adapter.sh");
        let gist = linux_hooks.path().join("gist-guard.sh");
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
