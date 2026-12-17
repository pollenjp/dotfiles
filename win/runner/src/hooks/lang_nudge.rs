//! lang-nudge (PreToolUse・matcher Bash と PowerShell): project を作り始めるコマンド (`cargo new`・`uv init`・`go mod init`・`npm init` など) と
//! 依存を足すコマンド (`cargo add`・`uv add`・引数のある `npm install` など) を打つときに、読む skill を 1 文で Claude の文脈へ差し込む。止めない。
//! Linux の `nix/files/claude/hooks/lang-nudge.sh` の写し。文とコマンドの読み方 (heredoc の本文と引用符を外し、`; & |` 改行 `( )` で単純コマンドに
//! 分け、頭の代入と包み (env・sudo・timeout・nix develop … -c・mise exec … -- など) を外した語の並びで決める) は bash の版の jq の式と同じ。
//!
//! 黙る場面も同じ: 名指しする skill が無い・skillOverrides で off か user-invocable-only (その skill の文だけを出さない)・当たるコマンドが無い・
//! 32 KB を超える入力。環境変数 `PJP_HOOK_AGENT` が codex・agy なら、文から Claude Code 固有の言い方を外す (bash の版と同じ)。
//!
//! Windows だけの足し (bash の版に無い。突き合わせの例には入れない): PowerShell の tool のコマンドを PowerShell の書き方 (`guard::pslex`。
//! here-string・`'…'`・`#` のコメント・`$env:NAME = 値`) で読み、コマンドの名前は `\` も区切りにし、大文字小文字をそろえ、`.exe`・`.cmd` を外す。

use super::guard::{self, Lang, World};
use super::pr_assignee_nudge::strip_quotes;
use super::{answer, config_dir, field};
use crate::process::Sys;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// 名指しする skill
const SKILLS: [&str; 6] = [
    "pjp-rust",
    "pjp-go",
    "pjp-node",
    "pjp-python",
    "pjp-ansible",
    "pjp-dep-release-age",
];

/// Claude Code の hook (`PJP_HOOK_AGENT` は bash の版と同じく環境変数から読む)
pub fn run(raw: &str, input: &Value, sys: &dyn Sys) -> Option<String> {
    let config = config_dir(sys)?;
    let agent = sys.env("PJP_HOOK_AGENT").filter(|s| !s.is_empty());
    run_in(raw, input, &config, agent.as_deref(), sys)
}

/// `config` を設定の dir、`agent` をエージェントの名前 (None は Claude Code) として流す
pub fn run_in(
    raw: &str,
    input: &Value,
    config: &Path,
    agent: Option<&str>,
    sys: &dyn Sys,
) -> Option<String> {
    // bash の `$(cat)` は末尾の改行を落とす
    let raw = raw.trim_end_matches('\n');
    // 当たる語を含まない入力は読まない (Bash のたびに走る)。bash の版は入力の JSON の文字で見る。PowerShell の tool (Windows だけの足し) は、
    // コマンドの名前の大文字小文字と `.exe`・`.cmd` を区別しないので、コマンドを小文字にして `.exe `・`.cmd ` を外した文字で見る
    let words = [
        "cargo ",
        "npm ",
        "yarn add",
        "bun add",
        "ansible-galaxy",
        "uv init",
        "uv add",
        "go mod",
        "go get",
    ];
    let tool = input.get("tool_name").and_then(Value::as_str);
    let command = match input.get("tool_input").and_then(|t| t.get("command")) {
        Some(Value::String(c)) => Some(c.as_str()),
        _ => None,
    };
    let screen = match (tool, command) {
        (Some("PowerShell"), Some(c)) => {
            c.to_lowercase().replace(".exe ", " ").replace(".cmd ", " ")
        }
        _ => raw.to_string(),
    };
    if !words.iter().any(|w| screen.contains(w)) || raw.chars().count() > 32768 {
        return None;
    }
    let skill_md = |s: &str| config.join("skills").join(s).join("SKILL.md");
    if !SKILLS.iter().any(|s| skill_md(s).is_file()) {
        return None;
    }
    if field(input, &["hook_event_name"]) != "PreToolUse" {
        return None;
    }
    let command = command?;
    let found: BTreeSet<&str> = match tool {
        Some("Bash") => bash_hits(command),
        // Windows だけの足し
        Some("PowerShell") => {
            let world = World::with_style(sys, &field(input, &["cwd"]), true);
            guard::split(Lang::PowerShell, command, false, &world)
                .iter()
                .filter_map(|c| {
                    let w: Vec<&str> = c.words.iter().map(String::as_str).collect();
                    let w = lead(&w, true);
                    (!w.is_empty()).then(|| hits(w, true)).flatten()
                })
                .collect()
        }
        _ => return None,
    };
    if found.is_empty() {
        return None;
    }

    // Claude がその skill を呼べるか (SKILL.md があり、skillOverrides で off・user-invocable-only でない)
    let off: Vec<String> = std::fs::read_to_string(config.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|s| match s.get("skillOverrides") {
            Some(Value::Object(m)) => Some(
                m.iter()
                    .filter(|(_, v)| {
                        v.as_str()
                            .is_some_and(|v| v == "off" || v == "user-invocable-only")
                    })
                    .map(|(k, _)| k.clone())
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    let usable = |s: &str| skill_md(s).is_file() && !off.iter().any(|o| o == s);

    let mut msgs = Vec::new();
    for hit in found {
        if let Some(lang) = hit.strip_prefix("start:") {
            let label = match lang {
                "rust" => "Rust",
                "python" => "Python",
                "go" => "Go",
                "node" => "Node.js",
                "ansible" => "Ansible",
                _ => continue,
            };
            if !usable(&format!("pjp-{lang}")) {
                continue;
            }
            msgs.push(match agent {
                Some("codex" | "agy") => format!(
                    "[言語の skill] {label} の作業は、`pjp-{lang}` skill を読んでから進める (repo に道具・設定の決まり (lockfile・AGENTS.md・rules) があれば、そちらが先)。"
                ),
                _ => format!(
                    "[言語の skill] {label} の作業は、Skill tool で `pjp-{lang}` を名前を指して呼んでから進める (一覧では名前だけ。repo に道具・設定の決まり (lockfile・CLAUDE.md・.claude/rules) があれば、そちらが先)。"
                ),
            });
        } else if hit == "dep" && usable("pjp-dep-release-age") {
            msgs.push("[依存を足す] 依存を足す前に `pjp-dep-release-age` を読む (公開から日の浅い版を入れない決まりと、パッケージマネージャごとの設定)。".to_string());
        }
    }
    if msgs.is_empty() {
        return None;
    }
    Some(answer(
        "PreToolUse",
        &[("additionalContext", &msgs.join("\n"))],
    ))
}

/// bash の書き方のコマンドから、当たったもの (`start:<言語>`・`dep`) を並べる (bash の版の jq の式)
fn bash_hits(command: &str) -> BTreeSet<&'static str> {
    let text = strip_quotes(&strip_heredocs(command)).replace("\\\n", " ");
    text.split([';', '&', '|', '\n', '(', ')'])
        .filter_map(|simple| {
            let w: Vec<&str> = simple
                .split([' ', '\t'])
                .filter(|s| !s.is_empty())
                .collect();
            let w = lead(&w, false);
            (!w.is_empty()).then(|| hits(w, false)).flatten()
        })
        .collect()
}

/// heredoc の本文 (<<EOF・<<'EOF'・<<"EOF"・<<-EOF の次の行から、終わりの印の行まで) を外す。<<< は heredoc と読まない
pub(super) fn strip_heredocs(command: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut end: Option<(String, bool)> = None;
    for line in command.split('\n') {
        if let Some((mark, tabs)) = &end {
            let l = if *tabs {
                line.trim_start_matches('\t')
            } else {
                line
            };
            if l == mark {
                end = None;
            }
            continue;
        }
        out.push(line);
        end = heredoc_start(line);
    }
    out.join("\n")
}

/// 行の中の最初の heredoc の始まり (`(?:^|[^<])<<(-?)[ \t]*(['"]?)([^ \t;&|<>()'"]+)\2`) の、終わりの印と `-` の有無。正規表現の後戻りも
/// 写す (`<<-'EOF` のように引用符が閉じなければ、`-` を印の頭の字として読み直す)
fn heredoc_start(line: &str) -> Option<(String, bool)> {
    let b = line.as_bytes();
    let is_name = |c: u8| {
        !matches!(
            c,
            b' ' | b'\t' | b';' | b'&' | b'|' | b'<' | b'>' | b'(' | b')' | b'\'' | b'"'
        )
    };
    let name_end = |from: usize| {
        let mut e = from;
        while e < b.len() && is_name(b[e]) {
            e += 1;
        }
        e
    };
    for i in 0..b.len().saturating_sub(1) {
        if !(b[i] == b'<' && b[i + 1] == b'<' && (i == 0 || b[i - 1] != b'<')) {
            continue;
        }
        let dashes: &[bool] = if b.get(i + 2) == Some(&b'-') {
            &[true, false]
        } else {
            &[false]
        };
        for &dash in dashes {
            let mut j = i + 2 + usize::from(dash);
            while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            match b.get(j) {
                Some(&q) if q == b'\'' || q == b'"' => {
                    // 印の字に引用符は無いので、閉じは印のすぐ後ろだけ。閉じなければ引用符なしの読み (印が引用符で始まる) も当たらない
                    let e = name_end(j + 1);
                    if e > j + 1 && b.get(e) == Some(&q) {
                        return Some((line[j + 1..e].to_string(), dash));
                    }
                }
                _ => {
                    let e = name_end(j);
                    if e > j {
                        return Some((line[j..e].to_string(), dash));
                    }
                }
            }
        }
    }
    None
}

/// コマンドの名前の比べる形。Windows の形なら `\` も区切りにし、小文字にそろえ、`.exe`・`.cmd` を外す
pub(super) fn name_of(word: &str, win: bool) -> String {
    let b = guard::base_name(word, win);
    if win {
        b.strip_suffix(".cmd").map(str::to_string).unwrap_or(b)
    } else {
        b
    }
}

/// 頭の代入と包み (env・sudo など、timeout <時間>、nix develop … -c、mise exec … --) を外す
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

/// `^[A-Za-z_][A-Za-z0-9_]*=`
pub(super) fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let mut cs = name.chars();
    cs.next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(super) fn drop_flags<'a, 'b>(w: &'b [&'a str]) -> &'b [&'a str] {
    let n = w.iter().take_while(|s| s.starts_with('-')).count();
    &w[n..]
}

/// 最初の `marks` の語の後ろ (無ければ空)
pub(super) fn after<'a, 'b>(w: &'b [&'a str], marks: &[&str]) -> &'b [&'a str] {
    match w.iter().position(|s| marks.contains(s)) {
        Some(i) => &w[i + 1..],
        None => &[],
    }
}

/// 単純コマンドの語の並び (頭の代入と包みを外したもの) が当たるもの
fn hits(w: &[&str], win: bool) -> Option<&'static str> {
    let c = name_of(w[0], win);
    let a: Vec<&str> = w[1..]
        .iter()
        .copied()
        .filter(|s| !(s.starts_with('-') || s.starts_with('+')))
        .collect();
    let s = a.first().copied().unwrap_or("");
    let a1 = a.get(1).copied();
    match c.as_str() {
        "cargo" => match s {
            "new" | "init" => Some("start:rust"),
            "add" => Some("dep"),
            _ => None,
        },
        "uv" => match s {
            "init" => Some("start:python"),
            "add" => Some("dep"),
            _ => None,
        },
        "go" => match s {
            "mod" if a1 == Some("init") => Some("start:go"),
            "get" => Some("dep"),
            _ => None,
        },
        "npm" => match s {
            "init" | "create" => Some("start:node"),
            "install" | "i" | "add" | "in" | "ins" | "inst" | "insta" | "instal" | "isnt"
            | "isnta" | "isntal" | "isntall"
                if a.len() > 1 =>
            {
                Some("dep")
            }
            _ => None,
        },
        "pnpm" => match s {
            "init" | "create" => Some("start:node"),
            "add" => Some("dep"),
            _ => None,
        },
        "yarn" | "bun" => (s == "add").then_some("dep"),
        "ansible-galaxy" => (s == "init"
            || ((s == "role" || s == "collection") && a1 == Some("init")))
        .then_some("start:ansible"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 作り始め・依存を足すコマンドで文を返し、両方あれば 1 つに並べる。commit の message・heredoc の本文・echo の引数では黙る
    //!   (Linux の bash の版の試験 `nix/tests/lang-nudge.test.sh` は `tests/nudge_suites.rs` が Rust の口に流す)
    //! - heredoc の始まりの読み方が bash の版の正規表現と同じ (後戻りも)
    //! - Windows だけの足し: PowerShell の tool のコマンド (here-string・`$env:` の代入・`cargo.exe`・`npm.cmd`・`#` のコメント)
    //! - bash の版と同じ入力で同じ答え (bash と jq がある Linux)

    use super::*;
    use crate::hooks::parity;
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::json;

    fn config(t: &TempDir) -> std::path::PathBuf {
        for s in SKILLS {
            t.write(
                &format!("claude/skills/{s}/SKILL.md"),
                "---\nname: x\n---\n",
            );
        }
        t.path().join("claude")
    }

    fn pre(tool: &str, cmd: &str) -> Value {
        json!({"session_id": "s", "hook_event_name": "PreToolUse", "tool_name": tool,
            "tool_input": {"command": cmd}, "cwd": "/tmp"})
    }

    fn says(cfg: &Path, tool: &str, cmd: &str) -> String {
        let sys = FakeSys::new(|_| unreachable!());
        let i = pre(tool, cmd);
        run_in(&i.to_string(), &i, cfg, None, &sys)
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
    fn heredoc_start_like_regex() {
        assert_eq!(heredoc_start("cat <<EOF"), Some(("EOF".into(), false)));
        assert_eq!(
            heredoc_start("cat <<'END-DOC' >x"),
            Some(("END-DOC".into(), false))
        );
        assert_eq!(heredoc_start("cat <<-\"E\""), Some(("E".into(), true)));
        assert_eq!(heredoc_start("cat << EOF"), Some(("EOF".into(), false)));
        assert_eq!(heredoc_start("cat <<< x"), None);
        assert_eq!(heredoc_start("cat <<-'EOF"), Some(("-".into(), false)));
        assert_eq!(heredoc_start("cat <<'EOF"), None);
    }

    #[test]
    fn nudges_on_start_and_dep() {
        let t = TempDir::new("lang-nudge");
        let cfg = config(&t);
        let c = says(&cfg, "Bash", "cargo new foo && cd foo && cargo add serde");
        assert!(
            c.contains("`pjp-rust`") && c.contains("`pjp-dep-release-age`"),
            "{c}"
        );
        // dep の文が先 (bash の版の unique の並び)
        assert!(c.starts_with("[依存を足す]"), "{c}");
        assert!(
            says(&cfg, "Bash", "env FOO=1 timeout 60 cargo +nightly new x")
                .contains("Rust の作業は")
        );
        assert!(says(&cfg, "Bash", "ansible-galaxy role init r").contains("`pjp-ansible`"));
        assert_eq!(says(&cfg, "Bash", "git commit -m 'cargo add serde'"), "");
        assert_eq!(says(&cfg, "Bash", "npm install"), "");
        assert_eq!(
            says(&cfg, "Bash", "cat <<'EOF' >x\ncargo add serde\nEOF"),
            ""
        );
        assert_eq!(says(&cfg, "Write", "cargo new foo"), "");
    }

    /// Windows だけの足し: PowerShell の tool のコマンドを PowerShell の書き方で読む
    #[test]
    fn reads_powershell_tool() {
        let t = TempDir::new("lang-nudge-ps");
        let cfg = config(&t);
        assert!(
            says(&cfg, "PowerShell", "Set-Location C:\\src; cargo new foo").contains("`pjp-rust`")
        );
        assert!(
            says(
                &cfg,
                "PowerShell",
                "$env:RUSTFLAGS='-Dwarnings'; cargo add serde"
            )
            .contains("`pjp-dep-release-age`")
        );
        assert!(
            says(
                &cfg,
                "PowerShell",
                "C:\\tools\\Cargo.exe new foo; npm.cmd i -D ts"
            )
            .contains("`pjp-rust`")
        );
        assert!(says(&cfg, "PowerShell", "npm.cmd install left-pad").contains("依存を足す前に"));
        assert_eq!(
            says(
                &cfg,
                "PowerShell",
                "git commit -m @'\ncargo add serde\nuv init\n'@"
            ),
            ""
        );
        assert_eq!(
            says(
                &cfg,
                "PowerShell",
                "Write-Output 'cargo new foo' # cargo add x"
            ),
            ""
        );
    }

    #[test]
    fn matches_bash() {
        if !parity::available() {
            return;
        }
        let script = parity::repo_file("nix/files/claude/hooks/lang-nudge.sh");
        let t = TempDir::new("lang-nudge-parity");
        let cfg = config(&t);
        let sys = FakeSys::new(|_| unreachable!());
        let cmds = [
            "cargo new foo",
            "cargo init",
            "uv init --package app && uv add requests",
            "go mod init example.com/x; go get x@v1",
            "npm init -y | npm create vite x",
            "npm install",
            "npm isntall x",
            "pnpm create vite & pnpm add react",
            "yarn add x && bun add y",
            "ansible-galaxy collection init a.b",
            "ansible-galaxy role list",
            "sudo -E nice -n 5 cargo add x",
            "timeout -s KILL 60 cargo add y",
            "nix develop .#x --command cargo init",
            "nix develop .#x cargo init",
            "mise x rust -- cargo new y",
            "A=1 B=2 /usr/bin/cargo new y",
            "(cd x && cargo add z)",
            "echo \"cargo add $(x)\" 'cargo new'",
            "cat <<-EOF\n\tcargo add x\n\tEOF\ncargo new y",
            "cat <<'E' >x\nuv add y\nE",
            "cat <<-'EOF\ncargo add x",
            "cargo \\\nadd x",
            "go mod tidy",
            "cargo build",
        ];
        for agent in [None, Some("codex")] {
            for cmd in cmds {
                let i = pre("Bash", cmd);
                let text = i.to_string();
                let bash = parity::run_bash(
                    &script,
                    &text,
                    &[
                        ("CLAUDE_CONFIG_DIR", Some(&cfg.to_string_lossy())),
                        ("PJP_HOOK_AGENT", agent),
                    ],
                    None,
                );
                let ours = run_in(&text, &i, &cfg, agent, &sys).unwrap_or_default();
                assert_eq!(parity::parsed(&ours), parity::parsed(&bash), "入力: {text}");
            }
        }
    }
}
