//! ntn-auth-nudge (PreToolUse・PostToolUse・PostToolUseFailure・matcher Bash と PowerShell): Notion の CLI の ntn を素で打とうとしたとき
//! (`pjp notion-profile ntn …`・`pjp notion-profile exec -- …` で包んでいない) と、tool の出力に ntn の認証の失敗 (`Failed to create keychain
//! entry`・`No auth token (found) for the current workspace`) が出たときに、skill pjp-notion-profile の節「ntn login を頼む前に」を読むよう 1 文で
//! Claude の文脈へ差し込む。止めない。Linux の `nix/files/claude/hooks/ntn-auth-nudge.sh` の写し。文・知らせる場面・黙る場面・コマンドの読み方
//! (lang-nudge と同じ近似に、`command -v`・`-V` を当たりにしないことを足したもの)・同じ会話で 1 回だけの印
//! (`${XDG_STATE_HOME:-~/.local/state}/pjp-ntn-auth-nudge/<pre|post>-<session_id>`) は bash の版と同じ。
//!
//! Windows だけの足し (bash の版に無い。突き合わせの例には入れない): PowerShell の tool のコマンドを PowerShell の書き方 (`guard::pslex`) で読み、
//! コマンドの名前は `\` も区切りにし、大文字小文字をそろえ、`.exe`・`.cmd` を外す (`ntn.exe` も素の ntn)。PowerShell の tool の出力も読む。

use super::guard::{self, Lang, World};
use super::lang_nudge::{after, drop_flags, is_assignment, name_of, strip_heredocs};
use super::pr_assignee_nudge::strip_quotes;
use super::{answer, config_dir, field, home};
use crate::process::Sys;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// 名指しする skill
const SKILL: &str = "pjp-notion-profile";
/// 印を置く dir の名前 (`${XDG_STATE_HOME:-~/.local/state}` の下)
const MARKS: &str = "pjp-ntn-auth-nudge";
/// これより古い印は、印を置くときに消す (bash の版の `find -mtime +7`)
const MARK_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// 知らせるもの
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// 素の ntn を打とうとしている (PreToolUse)
    Pre,
    /// 出力に ntn の認証の失敗がある (PostToolUse・PostToolUseFailure)
    Post,
}

impl Kind {
    fn mark(self) -> &'static str {
        match self {
            Kind::Pre => "pre",
            Kind::Post => "post",
        }
    }
}

/// Claude Code の hook
pub fn run(raw: &str, input: &Value, sys: &dyn Sys) -> Option<String> {
    let config = config_dir(sys)?;
    let state = match sys.env("XDG_STATE_HOME").filter(|s| !s.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => home(sys)?.join(".local").join("state"),
    };
    run_in(raw, input, &config, &state, sys)
}

/// `config` を設定の dir、`state` を `${XDG_STATE_HOME:-~/.local/state}` として流す
pub fn run_in(
    raw: &str,
    input: &Value,
    config: &Path,
    state: &Path,
    sys: &dyn Sys,
) -> Option<String> {
    // bash の `$(cat)` は末尾の改行を落とす
    let raw = raw.trim_end_matches('\n');
    let tool = input.get("tool_name").and_then(Value::as_str);
    let command = match input.get("tool_input").and_then(|t| t.get("command")) {
        Some(Value::String(c)) => Some(c.as_str()),
        _ => None,
    };
    // 当たる語を含まない入力は読まない (Bash のたびに走る)。PowerShell の tool (Windows だけの足し) は、コマンドの名前の大文字小文字を区別しない
    // ので、小文字にしたコマンドも見る
    let mut screen = raw.to_string();
    if let (Some("PowerShell"), Some(c)) = (tool, command) {
        screen.push('\n');
        screen.push_str(&c.to_lowercase());
    }
    if !["ntn", "keychain entry", "No auth token"]
        .iter()
        .any(|w| screen.contains(w))
        || raw.chars().count() > 32768
    {
        return None;
    }
    if !config.join("skills").join(SKILL).join("SKILL.md").is_file() {
        return None;
    }

    let event = field(input, &["hook_event_name"]);
    let kind = match (tool, event.as_str()) {
        (Some("Bash" | "PowerShell"), "PreToolUse") => {
            let command = command?;
            let bare = if tool == Some("Bash") {
                bash_bare_ntn(command)
            } else {
                // Windows だけの足し
                let world = World::with_style(sys, &field(input, &["cwd"]), true);
                guard::split(Lang::PowerShell, command, false, &world)
                    .iter()
                    .any(|c| {
                        let w: Vec<&str> = c.words.iter().map(String::as_str).collect();
                        let w = lead(&w, true);
                        !w.is_empty() && bare_ntn(w, true)
                    })
            };
            bare.then_some(Kind::Pre)?
        }
        (Some("Bash" | "PowerShell"), "PostToolUse" | "PostToolUseFailure") => {
            auth_failure(input).then_some(Kind::Post)?
        }
        _ => return None,
    };

    // Claude がその skill を呼べるか (skillOverrides で off・user-invocable-only でない)
    let off = std::fs::read_to_string(config.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|s| {
            s.get("skillOverrides")?
                .as_object()?
                .get(SKILL)?
                .as_str()
                .map(|v| v == "off" || v == "user-invocable-only")
        })
        .unwrap_or(false);
    if off {
        return None;
    }

    // 同じ会話で出し済みなら黙る。session_id はパスに使うので形を確かめる
    let marks = state.join(MARKS);
    let mark = input
        .get("session_id")
        .and_then(Value::as_str)
        .filter(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .map(|s| marks.join(format!("{}-{s}", kind.mark())));
    if mark.as_ref().is_some_and(|m| m.exists()) {
        return None;
    }

    let section = "「ntn login を頼む前に」";
    let (event, msg) = match kind {
        Kind::Pre => (
            "PreToolUse",
            format!(
                "[Notion の認証] 素の `ntn` を打とうとしている。Skill tool で `{SKILL}` を名前を指して呼び、節{section}を読んでから、`pjp notion-profile ntn …` か `pjp notion-profile exec -- …` で打つ (このマシンに Notion の API キー (`PJP_NOTION_TOKEN_<名前>`) があれば、ntn login は要らない)。"
            ),
        ),
        Kind::Post => (
            event.as_str(),
            format!(
                "[Notion の認証] 出力に ntn の認証の失敗 (ntn login が使えない) がある (中で ntn を呼ぶ道具が落ちたときも)。ユーザーに ntn login を頼む前に、Skill tool で `{SKILL}` を名前を指して呼び、節{section}を読む (このマシンに Notion の API キーがあれば、`pjp notion-profile ntn …`・`pjp notion-profile exec -- <道具>` で通る)。"
            ),
        ),
    };
    let out = answer(event, &[("additionalContext", &msg)]);

    // 出した印を置く (置けなくても知らせは出す)。古い印は置くときに消す
    if let Some(mark) = mark
        && std::fs::create_dir_all(&marks).is_ok()
    {
        let _ = std::fs::write(&mark, "");
        prune(&marks);
    }
    Some(out)
}

/// bash の書き方のコマンドに素の ntn があるか (bash の版の jq の式)
fn bash_bare_ntn(command: &str) -> bool {
    let text = strip_quotes(&strip_heredocs(command)).replace("\\\n", " ");
    text.split([';', '&', '|', '\n', '(', ')']).any(|simple| {
        let w: Vec<&str> = simple
            .split([' ', '\t'])
            .filter(|s| !s.is_empty())
            .collect();
        let w = lead(&w, false);
        !w.is_empty() && bare_ntn(w, false)
    })
}

/// 頭の代入と包み (env・sudo など、timeout <時間>、nix develop … -c、mise exec … --) を外す。`command -v`・`-V` (ある所を引くだけ) は空にする。
/// lang-nudge の `lead` に `command -v` の行を足したもの
fn lead<'a, 'b>(w: &'b [&'a str], win: bool) -> &'b [&'a str] {
    let Some(first) = w.first() else {
        return w;
    };
    if is_assignment(first) {
        return lead(&w[1..], win);
    }
    let head = if win {
        name_of(first, true)
    } else {
        (*first).to_string()
    };
    match head.as_str() {
        "command" if w.get(1).is_some_and(|a| is_lookup_flag(a)) => &[],
        "env" | "sudo" | "doas" | "time" | "nohup" | "command" | "exec" | "nice" => {
            lead(drop_flags(&w[1..]), win)
        }
        "timeout" => {
            let rest = drop_flags(&w[1..]);
            lead(rest.get(1..).unwrap_or(&[]), win)
        }
        "nix" if w.get(1).is_some_and(|s| *s == "develop" || *s == "shell") => {
            lead(after(w, &["-c", "--command"]), win)
        }
        "mise" if w.get(1).is_some_and(|s| *s == "exec" || *s == "x") => {
            lead(after(w, &["--"]), win)
        }
        _ => w,
    }
}

/// `command` の引数が `^-[A-Za-z]*[vV]` (`-v`・`-V`・`-pv` など)
fn is_lookup_flag(arg: &str) -> bool {
    let Some(rest) = arg.strip_prefix('-') else {
        return false;
    };
    let letters: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
    letters.contains(['v', 'V'])
}

/// 単純コマンドの語の並び (頭の代入と包みを外したもの) が素の ntn か。whoami・版・help・引数なしは数えない
fn bare_ntn(w: &[&str], win: bool) -> bool {
    name_of(w[0], win) == "ntn"
        && !matches!(
            w.get(1).copied().unwrap_or(""),
            "" | "whoami" | "--version" | "-V" | "version" | "--help" | "-h" | "help"
        )
}

/// tool の出力 (tool_response の stdout・stderr か文字列、PostToolUseFailure の error) に ntn の認証の失敗があるか
fn auth_failure(input: &Value) -> bool {
    let mut texts: Vec<&str> = Vec::new();
    match input.get("tool_response") {
        Some(Value::Object(m)) => texts.extend(
            ["stdout", "stderr"]
                .iter()
                .filter_map(|k| m.get(*k)?.as_str()),
        ),
        Some(Value::String(s)) => texts.push(s),
        _ => {}
    }
    texts.extend(input.get("error").and_then(Value::as_str));
    texts.iter().any(|t| {
        t.contains("Failed to create keychain entry")
            || t.contains("No auth token for the current workspace")
            || t.contains("No auth token found for the current workspace")
    })
}

/// `MARK_TTL` より古い印を消す
fn prune(marks: &Path) {
    let Ok(entries) = std::fs::read_dir(marks) else {
        return;
    };
    let now = SystemTime::now();
    for e in entries.flatten() {
        let old = e
            .metadata()
            .ok()
            .filter(std::fs::Metadata::is_file)
            .and_then(|m| m.modified().ok())
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > MARK_TTL);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 素の ntn で打つ前の文を、ntn の認証の失敗の出力で打った後の文を返す。包んだ ntn・whoami・`command -v ntn`・commit の message では黙る。
    //!   同じ会話ではそれぞれ 1 回だけ (Linux の bash の版の試験 `nix/tests/ntn-auth-nudge.test.sh` は `tests/nudge_suites.rs` が Rust の口に流す)
    //! - `command` の引数の読み方が bash の版の正規表現 `^-[A-Za-z]*[vV]` と同じ
    //! - Windows だけの足し: PowerShell の tool のコマンド (`ntn.exe`・パスの付いた `NTN.EXE`・here-string・`$env:` の代入) と出力
    //! - bash の版と同じ入力で同じ答え (bash と jq がある Linux)

    use super::*;
    use crate::hooks::parity;
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::json;

    fn config(t: &TempDir) -> PathBuf {
        t.write(
            &format!("claude/skills/{SKILL}/SKILL.md"),
            "---\nname: x\n---\n",
        );
        t.path().join("claude")
    }

    fn pre(tool: &str, sid: &str, cmd: &str) -> Value {
        json!({"session_id": sid, "hook_event_name": "PreToolUse", "tool_name": tool,
            "tool_input": {"command": cmd}, "cwd": "/tmp"})
    }

    fn says(t: &TempDir, i: &Value) -> String {
        let sys = FakeSys::new(|_| unreachable!());
        run_in(&i.to_string(), i, &config(t), &t.path().join("state"), &sys)
            .map(|a| {
                let v: Value = serde_json::from_str(&a).unwrap();
                v["hookSpecificOutput"]["additionalContext"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .unwrap_or_default()
    }

    #[test]
    fn lookup_flag_like_regex() {
        for a in ["-v", "-V", "-pv", "-vp", "-pV"] {
            assert!(is_lookup_flag(a), "{a}");
        }
        for a in ["-p", "--", "v", "-", "-1v", "--verbose"] {
            assert!(!is_lookup_flag(a), "{a}");
        }
    }

    #[test]
    fn nudges_before_and_after() {
        let t = TempDir::new("ntn-auth-nudge");
        let c = says(&t, &pre("Bash", "a", "cd x && ntn api v1/users/me"));
        assert!(
            c.contains("素の `ntn`") && c.contains("`pjp-notion-profile`"),
            "{c}"
        );
        // 同じ会話では 1 回だけ
        assert_eq!(says(&t, &pre("Bash", "a", "ntn pages get x")), "");
        for cmd in [
            "pjp notion-profile ntn api v1/users/me",
            "pjp notion-profile exec -- ntn api x",
            "ntn whoami",
            "command -v ntn",
            "git commit -m 'ntn api'",
        ] {
            assert_eq!(says(&t, &pre("Bash", "b", cmd)), "", "{cmd}");
        }
        let post = json!({"session_id": "a", "hook_event_name": "PostToolUseFailure", "tool_name": "Bash",
            "tool_input": {"command": "./check.sh"}, "error": "Failed to create keychain entry"});
        assert!(says(&t, &post).contains("ユーザーに ntn login を頼む前に"));
        assert_eq!(says(&t, &post), "");
    }

    /// Windows だけの足し: PowerShell の tool のコマンドと出力
    #[test]
    fn reads_powershell_tool() {
        let t = TempDir::new("ntn-auth-nudge-ps");
        let cases = [
            ("p1", "Set-Location C:\\src; ntn api v1/users/me", true),
            ("p2", "$env:NOTION_X='1'; ntn.exe pages get x", true),
            ("p3", "C:\\tools\\NTN.EXE api v1/users/me", true),
            ("p4", "pjp notion-profile ntn api v1/users/me", false),
            ("p5", "git commit -m @'\nntn api x\n'@", false),
            ("p6", "Write-Output 'ntn api' # ntn api", false),
        ];
        for (sid, cmd, want) in cases {
            let c = says(&t, &pre("PowerShell", sid, cmd));
            assert_eq!(!c.is_empty(), want, "{cmd}: {c}");
        }
        let post = json!({"session_id": "p7", "hook_event_name": "PostToolUse", "tool_name": "PowerShell",
            "tool_input": {"command": ".\\check.ps1"},
            "tool_response": {"stdout": "", "stderr": "No auth token found for the current workspace"}});
        assert!(says(&t, &post).contains("ntn の認証の失敗"));
    }

    #[test]
    fn matches_bash() {
        if !parity::available() {
            return;
        }
        let script = parity::repo_file("nix/files/claude/hooks/ntn-auth-nudge.sh");
        let t = TempDir::new("ntn-auth-nudge-parity");
        let cfg = config(&t);
        let sys = FakeSys::new(|_| unreachable!());
        let cmds = [
            "ntn api v1/users/me",
            "ntn login",
            "/opt/bin/ntn pages get x",
            "A=1 B=2 ntn api x",
            "sudo -E nice -n 5 ntn api x",
            "timeout -s KILL 60 ntn api y",
            "nix develop .#x --command ntn api z",
            "nix develop .#x ntn api z",
            "mise x node -- ntn api z",
            "(cd x && ntn api z)",
            "jq -n '{}' | ntn api v1/pages -d @-",
            "command -v ntn",
            "command -pv ntn",
            "command -p ntn api x",
            "env command -V ntn",
            "pjp notion-profile ntn api x",
            "pjp notion-profile exec -- ntn api x",
            "ntn whoami",
            "ntn --version",
            "ntn -V",
            "ntn",
            "ntnx api",
            "echo \"ntn api $(x)\" 'ntn api'",
            "cat <<-EOF\n\tntn api x\n\tEOF\nls",
            "cat <<'E' >x\nntn api y\nE",
            "ntn \\\napi x",
            "git commit -m 'ntn api'",
        ];
        let mut inputs: Vec<Value> = Vec::new();
        for (i, cmd) in cmds.iter().enumerate() {
            inputs.push(pre("Bash", &format!("b{i}"), cmd));
        }
        for (i, (ev, resp, err)) in [
            (
                "PostToolUse",
                json!({"stdout": "ok", "stderr": "Failed to create keychain entry: x"}),
                Value::Null,
            ),
            (
                "PostToolUse",
                json!("No auth token for the current workspace"),
                Value::Null,
            ),
            ("PostToolUse", json!({"stdout": "all good"}), Value::Null),
            (
                "PostToolUseFailure",
                Value::Null,
                json!("Exit code 1\nNo auth token found for the current workspace"),
            ),
            (
                "PostToolUseFailure",
                Value::Null,
                json!("Exit code 1\ngh auth login"),
            ),
            (
                "Stop",
                Value::Null,
                json!("Failed to create keychain entry"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            inputs.push(
                json!({"session_id": format!("q{i}"), "hook_event_name": ev, "tool_name": "Bash",
                "tool_input": {"command": "./check.sh"}, "tool_response": resp, "error": err}),
            );
        }
        // 印: 2 回目は黙る (bash と Rust で印の dir を分け、同じ順に流す)
        inputs.push(pre("Bash", "same", "ntn api x"));
        inputs.push(pre("Bash", "same", "ntn api x"));
        inputs.push(json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": "ntn api x"}}));
        inputs.push(pre("Write", "w", "ntn api x"));
        for i in inputs {
            let text = i.to_string();
            let bash = parity::run_bash(
                &script,
                &text,
                &[
                    ("CLAUDE_CONFIG_DIR", Some(&cfg.to_string_lossy())),
                    (
                        "XDG_STATE_HOME",
                        Some(&t.path().join("state-bash").to_string_lossy()),
                    ),
                ],
                None,
            );
            let ours =
                run_in(&text, &i, &cfg, &t.path().join("state-rust"), &sys).unwrap_or_default();
            assert_eq!(parity::parsed(&ours), parity::parsed(&bash), "入力: {text}");
        }
    }
}
