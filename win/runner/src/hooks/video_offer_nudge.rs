//! video-offer-nudge (PostToolUse・matcher Bash と PowerShell の `gh pr create`・matcher Write): 設計を書き出した・PR を作った瞬間に、「解説動画を
//! 作るか聞く場面か判断せよ」と Claude の文脈へ 1 文を差し込む。Linux の `nix/files/claude/hooks/video-offer-nudge.sh` (dotfiles-private の
//! ADR 023) の写し。文は bash の版と同じ。作るかどうかは skill (pjp-video-explainer-offer) が決め、ここは瞬間を見つけて知らせるだけ。
//!
//! 知らせる場面: `gh pr create` の出力に PR の URL がある (既存の PR を返しただけの「a pull request for branch … already exists」は除く)・
//! Write でタグ「設計」を含む cc-page の `index.html` を新しく作った・Write で `docs/superpowers/specs/*.md` か ADR そのもの
//! (`docs/adr/<名前>.md`・`docs/adr/<名前>/README.md`) を新しく作った。
//!
//! 黙る場面も同じ: skill が無い・skillOverrides で off か user-invocable-only・subagent の中 (`agent_id`)・指揮役から依頼を受けた子の会話
//! ([`in_child_conversation`])・`gh pr create` を流していない (字があるだけのもの)・「このセッションでは作らない」の印
//! (`${XDG_STATE_HOME:-~/.local/state}/pjp-video-offer/off-<session_id>`)・新しく作ったのではない書き込み・ADR の dir の中の textbook や図と一覧。
//!
//! 聞くか作り始めるかは `~/.local/state/dotfiles/video-offer.json` (無ければ旧名 `claude-video-offer.json`) の `autoStart` が真偽値の true か
//! で決める。Windows ではこのファイルを置く手順が無いので、いつも聞く側になる (skill も同じファイルを読む)。
//!
//! Windows だけの足し (bash の版に無い。突き合わせの例には入れない): PowerShell の tool で打った `gh pr create` も読む (登録は matcher
//! PowerShell・if `PowerShell(gh pr create *)`)。Write のパスの `\` を `/` と読む (Windows の Claude Code は `C:\…` の形で渡す)。

use super::pr_assignee_nudge::{created, pr_urls};
use super::{answer, config_dir, contains_in_order, field, home};
use crate::process::{CommandSpec, Sys};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 流す場所 (bash の版の環境変数から決まるもの)
struct Env {
    /// `${CLAUDE_CONFIG_DIR:-~/.claude}`
    config: PathBuf,
    /// `${HOME}` (Windows は `USERPROFILE`)
    home: PathBuf,
    /// `${XDG_STATE_HOME:-${HOME}/.local/state}`
    state: PathBuf,
    /// パスを Windows の形 (`\` も区切り) で読む
    win: bool,
}

/// Claude Code の hook
pub fn run(input: &Value, sys: &dyn Sys) -> Option<String> {
    run_in(input, &config_dir(sys)?, sys)
}

/// `config` を設定の dir として流す。skill の有る無しは `<config>/skills`、skillOverrides は `<config>/settings.json` で見る (bash の版の
/// `CLAUDE_CONFIG_DIR` に当たる。エージェントごとの skill の置き場の親を渡せる)
pub fn run_in(input: &Value, config: &Path, sys: &dyn Sys) -> Option<String> {
    let nudge = nudge_in(input, &env_for(config.to_path_buf(), sys)?)?;
    (!in_child_conversation(sys)).then_some(nudge)
}

/// 指揮役から依頼を受けた子の会話か (hc の端末の label `pjp.role` が `child`。`pjp child new` が付ける)。聞くのは指揮役の 1 か所。hc の端末の
/// 外・hc が無い・2 秒で答えないときは、子と分からないので false
fn in_child_conversation(sys: &dyn Sys) -> bool {
    let Some(terminal) = sys.env("HC_TERMINAL_ID").filter(|t| !t.is_empty()) else {
        return false;
    };
    let Some(hc) = sys.which("hc") else {
        return false;
    };
    let spec = CommandSpec::new(hc)
        .arg("get")
        .arg(terminal)
        .arg("--json")
        .stdout_only()
        .timeout(Duration::from_secs(2));
    let r = sys.run(&spec, &mut |_| {});
    r.code() == Some(0)
        && serde_json::from_str::<Value>(&r.output.join("\n"))
            .is_ok_and(|v| field(&v, &["labels", "pjp.role"]) == "child")
}

/// 流す場所 (ホームと state は環境変数から)
fn env_for(config: PathBuf, sys: &dyn Sys) -> Option<Env> {
    let home = home(sys)?;
    let state = match sys.env("XDG_STATE_HOME").filter(|s| !s.is_empty()) {
        Some(s) => PathBuf::from(s),
        None => home.join(".local").join("state"),
    };
    Some(Env {
        config,
        home,
        state,
        win: cfg!(windows),
    })
}

/// `env` の場所で、入力から念押しの答えを作る
fn nudge_in(input: &Value, env: &Env) -> Option<String> {
    let skill_md = env
        .config
        .join("skills")
        .join("pjp-video-explainer-offer")
        .join("SKILL.md");
    if !skill_md.is_file() {
        return None;
    }
    // skill を Claude が呼べない値なら黙る (読めない・壊れている・知らない値なら知らせる)
    let overridden = std::fs::read_to_string(env.config.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|s| field(&s, &["skillOverrides", "pjp-video-explainer-offer"]))
        .unwrap_or_default();
    if overridden == "off" || overridden == "user-invocable-only" {
        return None;
    }
    if !field(input, &["agent_id"]).is_empty() {
        return None;
    }
    // 「このセッションでは作らない」の印。session_id はパスに使うので形を確かめる
    let session = field(input, &["session_id"]);
    if !session.is_empty()
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && env
            .state
            .join("pjp-video-offer")
            .join(format!("off-{session}"))
            .exists()
    {
        return None;
    }

    let (kind, target) = match field(input, &["tool_name"]).as_str() {
        // PowerShell は Windows だけの足し
        "Bash" | "PowerShell" => {
            if created(&field(input, &["tool_input", "command"])).is_empty() {
                return None;
            }
            let stdout = field(input, &["tool_response", "stdout"]);
            if contains_in_order(&stdout, &["a pull request for branch", "already exists"]) {
                return None;
            }
            (Kind::Pr, pr_urls(&stdout).pop()?)
        }
        "Write" => {
            if field(input, &["tool_response", "type"]) != "create" {
                return None;
            }
            design_write(&field(input, &["tool_input", "file_path"]), env.win)?
        }
        _ => return None,
    };

    let act = if auto_start(&env.home) {
        "解説動画の短尺を裏で作り始めること"
    } else {
        "解説動画を作るかを聞くこと"
    };
    let msg = match kind {
        Kind::Pr => format!(
            "[解説動画] PR を作った ({target})。pjp-video-explainer-offer skill を読み、作る条件に合えば、PR の URL を返すときに{act}。合わなければ何もしない。"
        ),
        Kind::DesignPage => format!(
            "[解説動画] タグ「設計」の cc-page を作った ({target})。pjp-video-explainer-offer skill を読み、作る条件に合えば、承認を聞く前に{act}。合わなければ何もしない。"
        ),
        Kind::DesignDoc => format!(
            "[解説動画] 設計の文書を作った ({target})。pjp-video-explainer-offer skill を読み、作る条件に合えば、レビューや承認を頼む前に{act}。合わなければ何もしない。"
        ),
    };
    Some(answer("PostToolUse", &[("additionalContext", &msg)]))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Pr,
    DesignPage,
    DesignDoc,
}

/// Write で新しく作ったファイル `path` が設計の書き出しなら、その種類と文に入れるもの (cc-page は dir、文書はファイルのパス)。bash の版の
/// `case ${path} in` と同じ順に当てる。
fn design_write(path: &str, win: bool) -> Option<(Kind, String)> {
    let norm = if win {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };
    if glob("*/cc-pages/sessions/*/*/index.html", &norm) {
        let dir = dirname(path, win);
        return has_design_tag(&Path::new(&dir).join("page.json"))
            .then_some((Kind::DesignPage, dir));
    }
    if glob("*/docs/superpowers/specs/*.md", &norm) {
        return Some((Kind::DesignDoc, path.to_string()));
    }
    if glob("*/docs/adr/*", &norm) {
        // ADR そのものだけ (`${path#*/docs/adr/}` が `<名前>/README.md` か、README.md でない `<名前>.md`)
        let i = norm.find("/docs/adr/")?;
        let rest = &norm[i + "/docs/adr/".len()..];
        let adr = match rest.split_once('/') {
            Some((name, "README.md")) => !name.is_empty(),
            Some(_) => false,
            None => rest.len() > ".md".len() && rest.ends_with(".md") && rest != "README.md",
        };
        return adr.then(|| (Kind::DesignDoc, path.to_string()));
    }
    None
}

/// bash の glob (`*` だけ。`*` は `/` もまたぐ) で `text` 全体が `pattern` に当たるか
fn glob(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// `dirname -- path` (最後の区切りより前。末尾の区切りは落とす)。Windows の形なら `\` も区切り
fn dirname(path: &str, win: bool) -> String {
    let is_sep = |c: char| c == '/' || (win && c == '\\');
    match path.rfind(is_sep) {
        Some(i) => {
            let d = path[..i].trim_end_matches(is_sep);
            if d.is_empty() {
                path[..1].to_string()
            } else {
                d.to_string()
            }
        }
        None => ".".to_string(),
    }
}

/// page.json の tags (配列) に「設計」を含む文字列があるか (`jq -e '(.tags | type) == "array" and (.tags | any(type == "string" and
/// contains("設計")))'`。読めない・壊れている・形が違えば false)
fn has_design_tag(page_json: &Path) -> bool {
    std::fs::read_to_string(page_json)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("tags").cloned())
        .and_then(|tags| match tags {
            Value::Array(a) => Some(
                a.iter()
                    .any(|x| x.as_str().is_some_and(|s| s.contains("設計"))),
            ),
            _ => None,
        })
        .unwrap_or(false)
}

/// `~/.local/state/dotfiles/video-offer.json` (無ければ旧名 `claude-video-offer.json`) の autoStart が真偽値の true か (`jq -e '.autoStart ==
/// true'`。false・読めない・壊れている・別の型は false)
fn auto_start(home: &Path) -> bool {
    let dir = home.join(".local").join("state").join("dotfiles");
    let mut file = dir.join("video-offer.json");
    if !file.is_file() {
        file = dir.join("claude-video-offer.json");
    }
    std::fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v.get("autoStart") == Some(&Value::Bool(true)))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - PR の作成・タグ「設計」の cc-page・spec と ADR の新規作成で知らせ、上書き・タグの無いページ・ADR の textbook や一覧では黙る
    //!   (Linux の bash の版の試験 `nix/tests/video-offer-nudge.test.sh` は `tests/nudge_suites.rs` が Rust の口に流す)
    //! - `gh pr create` の字があるだけのコマンドでは黙る (pr-assignee-nudge と同じ見本)
    //! - hc の端末の label `pjp.role` が `child` の会話では黙り、hub・label なし・hc が無い・hc が落ちたときは知らせる
    //! - Windows だけの足し: PowerShell の tool の `gh pr create`・`\` で区切った Write のパス (cc-page の dir も `\` のまま文に入れる)
    //! - glob と dirname が bash と同じ
    //! - bash の版と同じ入力で同じ答え (bash と jq がある Linux)

    use super::*;
    use crate::hooks::parity;
    use crate::hooks::pr_assignee_nudge::CREATE_LINES;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::json;

    fn env(t: &TempDir) -> Env {
        t.write(
            "claude/skills/pjp-video-explainer-offer/SKILL.md",
            "---\nname: x\n---\n",
        );
        Env {
            config: t.path().join("claude"),
            home: t.path().join("home"),
            state: t.path().join("state"),
            win: cfg!(windows),
        }
    }

    fn pr(tool: &str, cmd: &str, stdout: &str) -> Value {
        json!({"session_id": "s", "hook_event_name": "PostToolUse", "tool_name": tool,
            "tool_input": {"command": cmd}, "tool_response": {"stdout": stdout, "stderr": ""}})
    }

    fn write(path: &str, kind: &str) -> Value {
        json!({"session_id": "s", "hook_event_name": "PostToolUse", "tool_name": "Write",
            "tool_input": {"file_path": path, "content": "x"}, "tool_response": {"filePath": path, "type": kind}})
    }

    fn context(a: Option<String>) -> String {
        let a = a.expect("知らせない");
        let v: Value = serde_json::from_str(&a).unwrap();
        v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn glob_and_dirname_like_bash() {
        assert!(glob("*/docs/adr/*", "/r/docs/adr/x.md"));
        assert!(glob(
            "*/cc-pages/sessions/*/*/index.html",
            "/h/cc-pages/sessions/a/b/index.html"
        ));
        assert!(glob(
            "*/cc-pages/sessions/*/*/index.html",
            "/h/cc-pages/sessions/a/b/c/index.html"
        ));
        assert!(!glob(
            "*/cc-pages/sessions/*/*/index.html",
            "/h/cc-pages/sessions/a/index.html"
        ));
        assert!(!glob(
            "*/docs/superpowers/specs/*.md",
            "docs/superpowers/specs/a.md"
        ));
        assert!(glob(
            "*/docs/superpowers/specs/*.md",
            "/r/docs/superpowers/specs/sub/a.md"
        ));
        assert_eq!(dirname("/a/b/index.html", false), "/a/b");
        assert_eq!(dirname("/index.html", false), "/");
        assert_eq!(dirname(r"C:\a\b\index.html", true), r"C:\a\b");
    }

    #[test]
    fn nudges_on_pr_and_design_writes() {
        let t = TempDir::new("video-offer");
        let e = env(&t);
        let c = context(nudge_in(
            &pr(
                "Bash",
                "gh pr create -t x",
                "https://github.com/o/r/pull/3\n",
            ),
            &e,
        ));
        assert!(
            c.starts_with("[解説動画] PR を作った (https://github.com/o/r/pull/3)。"),
            "{c}"
        );
        assert!(c.contains("解説動画を作るかを聞くこと"), "{c}");
        assert_eq!(
            nudge_in(
                &pr(
                    "Bash",
                    "gh pr create -t x",
                    "a pull request for branch \"b\" into branch \"main\" already exists:\nhttps://github.com/o/r/pull/3\n"
                ),
                &e
            ),
            None
        );
        assert!(
            nudge_in(
                &write("/r/docs/superpowers/specs/2026-01-01-x-design.md", "create"),
                &e
            )
            .is_some()
        );
        assert_eq!(
            nudge_in(
                &write("/r/docs/superpowers/specs/2026-01-01-x-design.md", "update"),
                &e
            ),
            None
        );
        assert!(nudge_in(&write("/r/docs/adr/001_x/README.md", "create"), &e).is_some());
        assert!(nudge_in(&write("/r/docs/adr/001_x.md", "create"), &e).is_some());
        assert_eq!(
            nudge_in(&write("/r/docs/adr/README.md", "create"), &e),
            None
        );
        assert_eq!(
            nudge_in(&write("/r/docs/adr/001_x/textbook.md", "create"), &e),
            None
        );
        // 設計のタグのある cc-page だけ
        let page = t.path().join("p/cc-pages/sessions/s1/page-a");
        t.write(
            "p/cc-pages/sessions/s1/page-a/page.json",
            "{\"tags\": [\"調査\", \"設計メモ\"]}",
        );
        t.write(
            "p/cc-pages/sessions/s1/page-b/page.json",
            "{\"tags\": \"設計\"}",
        );
        let index = page.join("index.html").to_string_lossy().into_owned();
        let c = context(nudge_in(&write(&index, "create"), &e));
        assert!(c.contains(&page.to_string_lossy().into_owned()), "{c}");
        let other = t.path().join("p/cc-pages/sessions/s1/page-b/index.html");
        assert_eq!(
            nudge_in(&write(&other.to_string_lossy(), "create"), &e),
            None
        );
        // subagent・このセッションでは作らない印
        let mut sub = pr("Bash", "gh pr create", "https://github.com/o/r/pull/3");
        sub["agent_id"] = json!("a1");
        assert_eq!(nudge_in(&sub, &e), None);
        t.write("state/pjp-video-offer/off-s", "");
        assert_eq!(
            nudge_in(
                &pr("Bash", "gh pr create", "https://github.com/o/r/pull/3"),
                &e
            ),
            None
        );
    }

    #[test]
    fn nudges_only_when_the_pr_is_really_created() {
        let t = TempDir::new("video-offer-lines");
        let e = env(&t);
        for (runs, cmd) in CREATE_LINES {
            let i = pr("Bash", cmd, "https://github.com/o/r/pull/3");
            assert_eq!(nudge_in(&i, &e).is_some(), *runs, "{cmd}");
        }
    }

    #[test]
    fn silent_in_child_conversations() {
        let t = TempDir::new("video-offer-child");
        let config = env(&t).config;
        let i = pr("Bash", "gh pr create", "https://github.com/o/r/pull/3");
        let says = |hc: Option<(i32, &str)>, terminal: &str| {
            let answer = hc.map(|(code, text)| (code, text.to_string()));
            let sys = FakeSys::new(move |c| {
                assert_eq!(c.args, ["get", "t9", "--json"]);
                let (code, text) = answer.clone().expect("hc は無い");
                RunResult {
                    exit: Exit::Code(code),
                    output: vec![text],
                }
            })
            .with_env("HOME", &t.path().join("home").to_string_lossy())
            .with_env("USERPROFILE", &t.path().join("home").to_string_lossy())
            .with_env("HC_TERMINAL_ID", terminal);
            let sys = if hc.is_some() {
                sys.with_program("hc", "/bin/hc")
            } else {
                sys
            };
            run_in(&i, &config, &sys).is_some()
        };
        assert!(!says(Some((0, r#"{"labels":{"pjp.role":"child"}}"#)), "t9"));
        for answer in [
            r#"{"labels":{"pjp.role":"hub"}}"#,
            r#"{"parent":"t1","labels":{}}"#,
            "{broken",
        ] {
            assert!(says(Some((0, answer)), "t9"), "{answer}");
        }
        assert!(says(Some((1, r#"{"labels":{"pjp.role":"child"}}"#)), "t9"));
        assert!(says(None, "t9"));
        // hc の端末の外では hc を起こさない
        assert!(says(Some((9, "起こさない")), ""));
    }

    #[test]
    fn auto_start_only_when_true() {
        let t = TempDir::new("video-offer-auto");
        let e = env(&t);
        let i = pr("Bash", "gh pr create", "https://github.com/o/r/pull/3");
        t.write(
            "home/.local/state/dotfiles/claude-video-offer.json",
            "{\"autoStart\": true}",
        );
        assert!(context(nudge_in(&i, &e)).contains("短尺を裏で作り始めること"));
        // 新しい名前が先
        t.write(
            "home/.local/state/dotfiles/video-offer.json",
            "{\"autoStart\": \"true\"}",
        );
        assert!(context(nudge_in(&i, &e)).contains("作るかを聞くこと"));
        t.write(
            "home/.local/state/dotfiles/video-offer.json",
            "{\"autoStart\": true} x",
        );
        assert!(context(nudge_in(&i, &e)).contains("作るかを聞くこと"));
    }

    #[test]
    fn silent_when_skill_is_missing_or_off() {
        let i = pr("Bash", "gh pr create", "https://github.com/o/r/pull/3");
        let t = TempDir::new("video-offer-off");
        let e = env(&t);
        for v in ["off", "user-invocable-only"] {
            t.write(
                "claude/settings.json",
                &format!("{{\"skillOverrides\": {{\"pjp-video-explainer-offer\": \"{v}\"}}}}"),
            );
            assert_eq!(nudge_in(&i, &e), None, "{v}");
        }
        t.write("claude/settings.json", "{broken");
        assert!(nudge_in(&i, &e).is_some());
        let t = TempDir::new("video-offer-noskill");
        let e = Env {
            config: t.path().join("claude"),
            home: t.path().join("home"),
            state: t.path().join("state"),
            win: false,
        };
        assert_eq!(nudge_in(&i, &e), None);
    }

    /// Windows だけの足し: PowerShell の tool の gh pr create と、`\` で区切った Write のパス
    #[test]
    fn reads_windows_forms() {
        let t = TempDir::new("video-offer-win");
        let mut e = env(&t);
        e.win = true;
        let c = context(nudge_in(
            &pr(
                "PowerShell",
                "gh pr create -t x -b y",
                "https://github.com/o/r/pull/7\r\n",
            ),
            &e,
        ));
        assert!(c.contains("(https://github.com/o/r/pull/7)"), "{c}");
        let spec = r"C:\Users\u\ghq\r\docs\superpowers\specs\2026-01-01-x-design.md";
        assert!(context(nudge_in(&write(spec, "create"), &e)).contains(spec));
        assert!(nudge_in(&write(r"C:\r\docs\adr\001_x\README.md", "create"), &e).is_some());
        assert_eq!(
            nudge_in(&write(r"C:\r\docs\adr\001_x\fig.svg", "create"), &e),
            None
        );
        // cc-page: dir は `\` のまま文に入れる
        let dir = t
            .path()
            .join("p")
            .join("cc-pages")
            .join("sessions")
            .join("s1")
            .join("page-a");
        t.write(
            "p/cc-pages/sessions/s1/page-a/page.json",
            "{\"tags\": [\"設計\"]}",
        );
        let win_dir = dir.to_string_lossy().replace('/', "\\");
        let index = format!("{win_dir}\\index.html");
        if cfg!(windows) {
            assert!(context(nudge_in(&write(&index, "create"), &e)).contains(&win_dir));
        }
        // bash の版と同じく、`\` の形は Linux の形では読まない
        e.win = false;
        assert_eq!(nudge_in(&write(spec, "create"), &e), None);
    }

    #[test]
    fn matches_bash() {
        if !parity::available() {
            return;
        }
        let script = parity::repo_file("nix/files/claude/hooks/video-offer-nudge.sh");
        let t = TempDir::new("video-offer-parity");
        let e = env(&t);
        let page = t.path().join("p/cc-pages/sessions/s1/page-a");
        t.write(
            "p/cc-pages/sessions/s1/page-a/page.json",
            "{\"tags\": [\"設計\"]}",
        );
        let index = page.join("index.html").to_string_lossy().into_owned();
        let mut cases = vec![
            pr(
                "Bash",
                "gh pr create -t x",
                "https://github.com/o/r/pull/3\n",
            ),
            pr(
                "Bash",
                "cd r && gh pr create",
                "x https://a/b/c/pull/1 https://github.com/o/r/pull/9",
            ),
            pr("Bash", "gh pr create", "no url"),
            pr("Bash", "gh  pr create", "https://github.com/o/r/pull/3"),
            pr(
                "Bash",
                "gh pr create",
                "a pull request for branch \"b\" already exists:\nhttps://github.com/o/r/pull/3",
            ),
            pr("Write", "gh pr create", "https://github.com/o/r/pull/3"),
            write(&index, "create"),
            write(&index, "update"),
            write("/r/docs/superpowers/specs/a.md", "create"),
            write("/r/docs/adr/001_x/README.md", "create"),
            write("/r/docs/adr/001_x.md", "create"),
            write("/r/docs/adr/README.md", "create"),
            write("/r/docs/adr/.md", "create"),
            write("/r/docs/adr/001_x/fig/README.md", "create"),
            write("/r/docs/adr//README.md", "create"),
            write("/r/notes.md", "create"),
            json!({"session_id": "s", "tool_name": "Bash", "tool_input": {"command": "gh pr create"}, "tool_response": "https://github.com/o/r/pull/3"}),
        ];
        let mut sub = pr("Bash", "gh pr create", "https://github.com/o/r/pull/3");
        sub["agent_id"] = json!("a");
        cases.push(sub);
        cases.extend(
            CREATE_LINES
                .iter()
                .map(|(_, cmd)| pr("Bash", cmd, "https://github.com/o/r/pull/3")),
        );
        let envs = |dir: &Path| {
            vec![
                (
                    "CLAUDE_CONFIG_DIR",
                    Some(dir.join("claude").to_string_lossy().into_owned()),
                ),
                (
                    "HOME",
                    Some(dir.join("home").to_string_lossy().into_owned()),
                ),
                (
                    "XDG_STATE_HOME",
                    Some(dir.join("state").to_string_lossy().into_owned()),
                ),
            ]
        };
        for state in [None, Some("{\"autoStart\": true}")] {
            if let Some(s) = state {
                t.write("home/.local/state/dotfiles/video-offer.json", s);
            }
            for case in &cases {
                let text = case.to_string();
                let owned = envs(t.path());
                // 試験を流す会話が子でも、子の会話と読ませない
                let mut pairs: Vec<(&str, Option<&str>)> =
                    owned.iter().map(|(k, v)| (*k, v.as_deref())).collect();
                pairs.push(("HC_TERMINAL_ID", None));
                let bash = parity::run_bash(&script, &text, &pairs, None);
                let ours = nudge_in(case, &e).unwrap_or_default();
                assert_eq!(parity::parsed(&ours), parity::parsed(&bash), "入力: {text}");
            }
        }
    }
}
