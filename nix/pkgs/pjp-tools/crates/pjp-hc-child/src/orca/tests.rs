//! Orca の形の `pjp mark`・`pjp child` のテスト。`orca` を偽物にする (答えは本物の `--json` の形)。

use pjp_core::exit::{CONFIG, OK};
use pjp_core::process::Output;
use serde_json::{Value, json};

use crate::testutil::{Fake, ok};

fn wrap(result: &Value) -> Output {
    ok(&json!({"ok": true, "result": result}).to_string())
}

/// 偽の orca: 打たれた argv の `orca` の後ろの 2 語 (`worktree set` など) で答える。
fn orca_answer(a: &[String]) -> Output {
    let sub = a.get(1..3).map(|s| s.join(" ")).unwrap_or_default();
    match sub.as_str() {
        "worktree current" => wrap(&json!({"worktree": {
            "id": "r0::/w/hub", "displayName": "TKT-9 ハブ", "path": "/w/hub",
            "identity": {"key": "wt2:local:abc"}, "workspaceStatus": "in-progress", "comment": "",
            "branch": "refs/heads/feat/x"
        }})),
        "worktree list" => wrap(&json!({"worktrees": [
            {"id": "r1::C:/w/main", "path": "C:/w/main", "isMainWorktree": true},
            {"id": "r1::C:/w/child", "path": "C:/w/child", "isMainWorktree": false,
             "workspaceStatus": "in-progress", "comment": "答え待ち: x"}
        ]})),
        "repo list" => wrap(&json!({"repos": [
            {"id": "repo-1", "displayName": "dotfiles",
             "gitRemoteIdentity": {"canonicalKey": "github.com/pollenjp/dotfiles"}}
        ]})),
        "worktree create" => wrap(&json!({
            "worktree": {"id": "repo-1::/w/c1", "path": "/w/c1", "branch": "refs/heads/child-a"},
            "launch": {"outcome": {"handle": "term_child"}, "prompt": {"outcome": "journaled"}}
        })),
        "terminal create" => wrap(&json!({"terminal": {"handle": "term_chrome"}})),
        "orchestration send" => wrap(&json!({"messageId": "msg_1"})),
        "terminal read" => wrap(&json!({"terminal": {"tail": ["l1", "l2"]}})),
        _ => wrap(&json!({})),
    }
}

fn orca_fake() -> Fake {
    Fake::new(orca_answer).env("ORCA_WORKTREE_ID", "r0::/w/hub")
}

fn mark(f: &Fake, args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::mark::main(f, &args, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

fn child(f: &Fake, args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::child::main(f, &args, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn active_only_without_hc_terminal() {
    assert!(super::active(&orca_fake()));
    assert!(!super::active(&orca_fake().env("HC_TERMINAL_ID", "t1")));
    assert!(!super::active(&Fake::new(orca_answer)));
}

#[test]
fn mark_name_asking_answered() {
    let f = orca_fake();
    assert_eq!(mark(&f, &["name", "TKT-1 設計"]).0, OK);
    assert_eq!(mark(&f, &["asking", "A か B か"]).0, OK);
    assert_eq!(mark(&f, &["answered"]).0, OK);
    let lines = f.lines();
    assert_eq!(
        lines[0],
        "/fake/bin/orca worktree set --worktree active --display-name TKT-1 設計 --json"
    );
    assert_eq!(
        lines[1],
        "/fake/bin/orca worktree set --worktree active --comment 答え待ち: A か B か --json"
    );
    assert_eq!(
        lines[2],
        "/fake/bin/orca worktree set --worktree active --comment  --json"
    );
}

#[test]
fn mark_finished_unfinished_active() {
    let f = orca_fake();
    assert_eq!(mark(&f, &["finished"]).0, OK);
    assert_eq!(mark(&f, &["unfinished"]).0, OK);
    let lines = f.lines();
    assert_eq!(
        lines[0],
        "/fake/bin/orca worktree set --worktree active --workspace-status completed --comment  --json"
    );
    assert_eq!(
        lines[1],
        "/fake/bin/orca worktree set --worktree active --workspace-status in-progress --json"
    );
}

#[test]
fn mark_checkout_matches_windows_path_forms() {
    // Orca は C:/… で持ち、pjp ticket は C:\… で渡す
    let f = orca_fake().windows(true);
    let (code, _, _) = mark(&f, &["finished", "--checkout", "c:\\W\\Child\\"]);
    assert_eq!(code, OK);
    let lines = f.lines();
    assert!(lines[0].contains("orca.exe worktree list"), "{lines:?}");
    assert!(
        lines[1].contains("worktree set --worktree id:r1::C:/w/child --workspace-status completed"),
        "{lines:?}"
    );
}

#[test]
fn mark_checkout_skips_main_worktree_and_unknown() {
    let f = orca_fake();
    let (code, out, _) = mark(&f, &["finished", "--checkout", "C:/w/main"]);
    assert_eq!(code, OK);
    assert!(out.contains("本体の checkout"), "{out}");
    let (code, out, _) = mark(&f, &["finished", "--checkout", "/nowhere"]);
    assert_eq!(code, OK);
    assert!(out.contains("Orca の worktree が無い"), "{out}");
    assert!(f.lines().iter().all(|l| !l.contains("worktree set")));
}

#[test]
fn mark_show_reads_orca_and_rejects_terminal() {
    let f = orca_fake();
    let (code, out, _) = mark(&f, &["show"]);
    assert_eq!(code, OK);
    assert!(
        out.contains("TKT-9 ハブ") && out.contains("in-progress"),
        "{out}"
    );
    let (code, _, _) = mark(&f, &["asking", "x", "--terminal", "t1"]);
    assert_eq!(code, CONFIG);
}

#[test]
fn mark_without_orca_binary_is_config_error() {
    let f = orca_fake().without("orca");
    assert_eq!(mark(&f, &["answered"]).0, CONFIG);
}

#[test]
fn mark_does_not_use_orca_inside_hc() {
    // hc の端末の中は今までどおり (hc を打つ。orca は打たない)
    let f = orca_fake().env("HC_TERMINAL_ID", "t1");
    let _ = mark(&f, &["answered"]);
    assert!(
        f.lines().iter().all(|l| !l.contains("orca")),
        "{:?}",
        f.lines()
    );
}

fn brief(f: &Fake, body: &str) -> String {
    f.base()
        .join("brief.md")
        .tap(|p| std::fs::write(p, body).unwrap())
        .to_string_lossy()
        .into_owned()
}

trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl Tap for std::path::PathBuf {}

#[test]
fn child_new_local() {
    let f = orca_fake();
    let b = brief(&f, "やること");
    let (code, out, err) = child(
        &f,
        &[
            "new",
            "--label",
            "dotfiles: 直す",
            "--brief",
            &b,
            "--repo",
            "pollenjp/dotfiles",
            "--model",
            "m1",
            "--effort",
            "high",
        ],
    );
    assert_eq!(code, OK, "{err}");
    let lines = f.lines();
    let create = lines
        .iter()
        .find(|l| l.contains("worktree create"))
        .unwrap();
    assert!(
        create.contains(
            "--name child-a --repo id:repo-1 --parent-worktree active --agent claude --prompt"
        ),
        "{create}"
    );
    assert!(
        create.contains(&format!("{b} を読んで、そのとおりに進める")),
        "{create}"
    );
    assert!(create.contains("--model m1 --effort high"), "{create}");
    assert!(!create.contains("--environment"), "{create}");
    let send = lines
        .iter()
        .find(|l| l.contains("orchestration send"))
        .unwrap();
    assert!(
        send.contains("--to term_child --type dispatch --subject A: 報告の宛先 --body-file"),
        "{send}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("--display-name A: dotfiles: 直す")),
        "{lines:?}"
    );
    assert!(
        out.contains("worktree: repo-1::/w/c1")
            && out.contains("handle: term_child")
            && out.contains("mail: msg_1"),
        "{out}"
    );
    // 控え
    let (code, out, _) = child(&f, &["ls", "--ticket", "TKT-9"]);
    assert_eq!(code, OK);
    assert!(
        out.contains("A  A: dotfiles: 直す  handle term_child  mail msg_1  worktree repo-1::/w/c1"),
        "{out}"
    );
}

#[test]
fn child_new_environment_passes_brief_text_and_identity() {
    let f = orca_fake();
    let b = brief(&f, "中身を渡す");
    let (code, _, err) = child(
        &f,
        &[
            "new",
            "--label",
            "x: y",
            "--brief",
            &b,
            "--repo",
            "id:r9",
            "--environment",
            "srv",
        ],
    );
    assert_eq!(code, OK, "{err}");
    let lines = f.lines();
    let create = lines
        .iter()
        .find(|l| l.contains("worktree create"))
        .unwrap();
    assert!(create.contains("--environment srv --repo id:r9 --parent-worktree identity:wt2:local:abc --parent-environment local"), "{create}");
    assert!(create.contains("--prompt 中身を渡す"), "{create}");
    let send = lines
        .iter()
        .find(|l| l.contains("orchestration send"))
        .unwrap();
    assert!(send.contains("--on srv"), "{send}");
}

#[test]
fn child_new_chrome_creates_worktree_then_terminal() {
    let f = orca_fake();
    let b = brief(&f, "ブラウザで");
    let (code, _, err) = child(
        &f,
        &["new", "--label", "web: 見る", "--brief", &b, "--chrome"],
    );
    assert_eq!(code, OK, "{err}");
    let lines = f.lines();
    let create = lines
        .iter()
        .find(|l| l.contains("worktree create"))
        .unwrap();
    assert!(
        !create.contains("--agent") && !create.contains("--prompt") && !create.contains("--repo"),
        "{create}"
    );
    let term = lines
        .iter()
        .find(|l| l.contains("terminal create"))
        .unwrap();
    assert!(
        term.contains("--worktree id:repo-1::/w/c1")
            && term.contains("claude '--dangerously-skip-permissions'"),
        "{term}"
    );
    assert!(term.contains("--chrome '"), "{term}");
    let send = lines
        .iter()
        .find(|l| l.contains("orchestration send"))
        .unwrap();
    assert!(send.contains("--to term_chrome"), "{send}");
}

#[test]
fn child_new_rejects_bad_combinations() {
    let f = orca_fake();
    let b = brief(&f, "x");
    let base = ["new", "--label", "a: b", "--brief", &b];
    let with = |extra: &[&str]| {
        let mut v: Vec<&str> = base.to_vec();
        v.extend(extra);
        child(&f, &v).0
    };
    assert_eq!(with(&[]), CONFIG, "--repo が無い");
    assert_eq!(
        with(&["--repo", "id:r", "--effort", "high"]),
        CONFIG,
        "--effort だけ"
    );
    assert_eq!(with(&["--chrome", "--environment", "srv"]), CONFIG);
    assert_eq!(with(&["--repo", "id:r", "--cli", "codex"]), CONFIG);
    assert_eq!(child(&f, &["cleanup", "A"]).0, CONFIG);
    assert!(f.lines().iter().all(|l| !l.contains("worktree create")));
}

#[test]
fn child_send_and_read() {
    let f = orca_fake();
    let b = brief(&f, "x");
    child(
        &f,
        &["new", "--label", "a: b", "--brief", &b, "--repo", "id:r"],
    );
    let (code, _, err) = child(&f, &["send", "a", "追加の頼み", "--ticket", "TKT-9"]);
    assert_eq!(code, OK, "{err}");
    assert!(
        f.lines()
            .iter()
            .any(|l| l.contains("--to term_child --type dispatch --subject A: 頼み足し")),
        "{:?}",
        f.lines()
    );
    let (code, out, _) = child(&f, &["read", "A"]);
    assert_eq!(code, OK);
    assert_eq!(out, "l1\nl2\n");
}
