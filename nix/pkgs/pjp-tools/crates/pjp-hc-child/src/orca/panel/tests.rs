//! Orca のハブの panel (`pjp mark panel`・`pjp mark hook stop`) のテスト。orca・gh・cc-pages を偽物にする。

use std::path::PathBuf;

use pjp_core::exit::{CONFIG, FAILURE, OK};
use pjp_core::process::Output;
use serde_json::{Value, json};

use super::{ci_of, merge};
use crate::testutil::{Fake, fail, ok};

const SESSION: &str = "sess-1";
const URL: &str = "http://127.0.0.1:7000/s/sess-1/";
const PR: &str = "https://github.com/example/demo/pull/12";

fn wrap(result: &Value) -> Output {
    ok(&json!({"ok": true, "result": result}).to_string())
}

/// 偽の orca・gh・cc-pages。`cc_pages` は cc-pages panel の答え。
fn respond(a: &[String], cc_pages: &Output) -> Output {
    let program = a[0].rsplit('/').next().unwrap_or_default();
    match program {
        "orca" => match a
            .get(1..3)
            .map(|s| s.join(" "))
            .unwrap_or_default()
            .as_str()
        {
            "worktree current" => wrap(&json!({"worktree": {
                "id": "r0::/w/hub", "displayName": "TKT-9 ハブの主題", "path": "/w/hub"
            }})),
            "worktree list" => wrap(&json!({"worktrees": [
                {"id": "r0::/w/hub", "path": "/w/hub"},
                {"id": "r1::C:/w/child-a", "path": "C:/w/child-a", "parentWorktreeId": "r0::/w/hub",
                 "displayName": "TKT-20 子の作業", "workspaceStatus": "in-progress", "comment": "答え待ち: x"},
                {"id": "r1::C:/w/child-b", "path": "C:/w/child-b", "parentWorktreeId": "r0::/w/hub",
                 "displayName": "済んだ子", "workspaceStatus": "completed"},
                {"id": "r1::C:/w/other", "path": "C:/w/other", "parentWorktreeId": "r9::/w/else"}
            ]})),
            "reference list" if a.iter().any(|x| x == "id:r1::C:/w/child-a") => {
                wrap(&json!({"references": [
                    {"provider": "github", "type": "pr", "number": 12, "url": PR},
                    {"provider": "github", "type": "issue", "number": 3, "url": "https://github.com/example/demo/issues/3"}
                ]}))
            }
            "reference list" => wrap(&json!({"references": []})),
            _ => wrap(&json!({})),
        },
        "gh" => ok(&json!({
            "state": "OPEN", "isDraft": false, "title": "子の作業を直す",
            "statusCheckRollup": [{"status": "COMPLETED", "conclusion": "SUCCESS"}]
        })
        .to_string()),
        "cc-pages" => cc_pages.clone(),
        _ => fail(127, "知らない program"),
    }
}

fn fake(cc_pages: Output) -> Fake {
    Fake::new(move |a| respond(a, &cc_pages))
        .env("ORCA_WORKTREE_ID", "r0::/w/hub")
        .env("CLAUDE_CODE_SESSION_ID", SESSION)
}

fn published() -> Output {
    ok(&format!("panel を書いた\n{URL}\n"))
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

fn hook_stop(f: &Fake) -> (u8, String) {
    let args = vec!["hook".to_owned(), "stop".to_owned()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::mark::main(f, &args, &mut out, &mut err);
    assert!(out.is_empty(), "hook は stdout に何も出さない");
    (code, String::from_utf8_lossy(&err).into_owned())
}

fn write_panel(f: &Fake, body: &str) -> PathBuf {
    let p = f
        .base()
        .join("scratch")
        .join("hub-panel")
        .join("panel.json");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, body).unwrap();
    p
}

const PANEL: &str = r#"{
  "title": "ハブ: 例",
  "sections": [
    {"type": "markdown", "id": "now", "title": "いま", "text": "- **いま**\n  - 例"},
    {"type": "qa", "id": "qa", "title": "Q&A", "items": []},
    {"type": "work", "id": "work", "title": "古い木", "rows": []}
  ]
}"#;

/// cc-pages panel に流した JSON。
fn sent(f: &Fake) -> Vec<Value> {
    f.calls()
        .iter()
        .filter(|c| {
            c[0].ends_with("cc-pages") && c[1] == "panel" && c.contains(&"--stdin".to_owned())
        })
        .map(|c| serde_json::from_str(c.last().unwrap()).expect("流した JSON"))
        .collect()
}

#[test]
fn mark_panel_publishes_with_work_tree() {
    let f = fake(published());
    let file = write_panel(&f, PANEL);
    let (code, out, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, OK, "{err}");
    assert_eq!(out.lines().last(), Some(URL), "{out}");
    let cc = f
        .calls()
        .into_iter()
        .find(|c| c[0].ends_with("cc-pages"))
        .unwrap();
    assert_eq!(
        &cc[1..7],
        [
            "panel",
            "--session",
            SESSION,
            "--stdin",
            "--base-dir",
            file.parent().unwrap().to_str().unwrap()
        ]
    );
    let panel = &sent(&f)[0];
    let types: Vec<&str> = panel["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["type"].as_str().unwrap())
        .collect();
    // 古い work の節は外し、qa の後ろに木を置く
    assert_eq!(types, ["markdown", "qa", "work"]);
    assert_eq!(panel["updated"], "11/16 10:05");
    assert_eq!(panel["version"], 1);
    let work = &panel["sections"][2];
    assert_eq!(work["id"], "work");
    assert_eq!(work["title"], "チケット・進み具合・PR");
    let hub = &work["rows"][0];
    assert_eq!(hub["id"], "TKT-9");
    assert_eq!(hub["title"], "ハブの主題");
    assert_eq!(hub["who"], "ハブ");
    let kids = hub["children"].as_array().unwrap();
    assert_eq!(kids.len(), 2, "{kids:?}");
    // 動いている子が先、済んだ子が後
    assert_eq!(kids[0]["id"], "TKT-20");
    assert_eq!(kids[0]["title"], "子の作業");
    assert_eq!(kids[0]["who"], "子 · child-a");
    assert_eq!(kids[0]["status"], "In Progress");
    assert_eq!(kids[0]["note"], "答え待ち: x");
    let pr = &kids[0]["children"][0];
    assert_eq!(pr["kind"], "pr");
    assert_eq!(pr["id"], "demo#12");
    assert_eq!(pr["url"], PR);
    assert_eq!(pr["state"], "open");
    assert_eq!(pr["ci"], "pass");
    assert_eq!(
        kids[0]["children"].as_array().unwrap().len(),
        1,
        "issue は載せない"
    );
    assert_eq!(kids[1]["title"], "済んだ子");
    assert_eq!(kids[1]["status"], "Done");
    assert!(kids[1].get("id").is_none());
    // 控えにパスが残る
    let rec: Value = serde_json::from_slice(
        &std::fs::read(f.base().join("state/pjp/orca-panel/sess-1.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(rec["file"], file.to_str().unwrap());
    // panel.json そのものは書き換えない
    assert_eq!(std::fs::read_to_string(&file).unwrap(), PANEL);
}

#[test]
fn mark_panel_without_panel_subcommand_is_note() {
    let f = fake(fail(1, "cc-pages: 不明なサブコマンド: panel"));
    let file = write_panel(&f, PANEL);
    let (code, out, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, OK);
    assert!(err.contains("panel のサブコマンドが無い"), "{err}");
    assert!(!out.contains("http"), "{out}");
}

#[test]
fn mark_panel_without_cc_pages_is_note() {
    let f = fake(published()).without("cc-pages");
    let file = write_panel(&f, PANEL);
    let (code, _, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, OK);
    assert!(err.contains("cc-pages が PATH に無い"), "{err}");
}

#[test]
fn mark_panel_other_failure_is_error() {
    let f = fake(fail(1, "cc-pages: JSON を読めない"));
    let file = write_panel(&f, PANEL);
    let (code, _, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, FAILURE);
    assert!(err.contains("JSON を読めない"), "{err}");
}

#[test]
fn mark_panel_rejects_broken_json_before_publishing() {
    let f = fake(published());
    let file = write_panel(&f, "{\"sections\": [\"a\nb\"]}");
    let (code, _, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, FAILURE);
    assert!(err.contains("JSON として読めません"), "{err}");
    assert!(f.calls().is_empty());
}

#[test]
fn mark_panel_needs_session_and_absolute_path() {
    let f = Fake::new(|a| respond(a, &published())).env("ORCA_WORKTREE_ID", "r0::/w/hub");
    let file = write_panel(&f, PANEL);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, CONFIG);
    let f = fake(published());
    assert_eq!(mark(&f, &["panel", "panel.json"]).0, CONFIG);
    assert_eq!(mark(&f, &["panel", "/a", "--session", "../x"]).0, CONFIG);
    assert!(f.calls().is_empty());
}

#[test]
fn mark_panel_clear_forgets_and_clears() {
    let f = fake(published());
    let file = write_panel(&f, PANEL);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    let (code, out, _) = mark(&f, &["panel", "--clear"]);
    assert_eq!(code, OK);
    assert!(out.contains("消した"), "{out}");
    assert!(!f.base().join("state/pjp/orca-panel/sess-1.json").exists());
    assert!(
        f.lines()
            .last()
            .unwrap()
            .ends_with("cc-pages panel --session sess-1 --clear")
    );
}

#[test]
fn hook_stop_republishes_only_remembered_sessions() {
    let f = fake(published()).stdin(br#"{"session_id": "sess-1", "hook_event_name": "Stop"}"#);
    // 控えが無い会話では何も打たない
    assert_eq!(hook_stop(&f).0, OK);
    assert!(f.calls().is_empty(), "{:?}", f.lines());
    let file = write_panel(&f, PANEL);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    assert_eq!(sent(&f).len(), 1);
    assert_eq!(hook_stop(&f).0, OK);
    assert_eq!(sent(&f).len(), 2);
    assert_eq!(sent(&f)[1]["sections"][2]["type"], "work");
}

#[test]
fn hook_stop_is_silent_on_failures() {
    let f = fake(fail(1, "cc-pages: serve していない")).stdin(br#"{"session_id": "sess-1"}"#);
    let file = write_panel(&f, PANEL);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, FAILURE);
    let (code, err) = hook_stop(&f);
    assert_eq!(code, OK);
    assert!(err.contains("serve していない"), "{err}");
    // 壊れた panel.json でも 0
    std::fs::write(&file, "{").unwrap();
    assert_eq!(hook_stop(&f).0, OK);
}

#[test]
fn hook_stop_skips_cc_pages_known_to_lack_panel() {
    let f =
        fake(fail(1, "cc-pages: 不明なサブコマンド: panel")).stdin(br#"{"session_id": "sess-1"}"#);
    let file = write_panel(&f, PANEL);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    let before = f.calls().len();
    // 1 回目は打って、無いと控える。2 回目からは cc-pages が入れ替わるまで何も打たない
    assert_eq!(hook_stop(&f).0, OK);
    let after_first = f.calls().len();
    assert!(after_first > before);
    assert_eq!(hook_stop(&f).0, OK);
    assert_eq!(f.calls().len(), after_first, "{:?}", f.lines());
    // pjp mark panel を打ち直すと、また打つ
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    let after_mark = f.calls().len();
    assert_eq!(hook_stop(&f).0, OK);
    assert!(f.calls().len() > after_mark);
}

#[test]
fn hook_prompt_does_nothing_in_orca() {
    let f = fake(published()).stdin(br#"{"session_id": "sess-1", "prompt": "hi"}"#);
    let args = vec!["hook".to_owned(), "prompt".to_owned()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(crate::mark::main(&f, &args, &mut out, &mut err), OK);
    assert!(out.is_empty());
    assert!(f.calls().is_empty());
}

#[test]
fn merge_puts_work_first_without_qa() {
    let panel = json!({"version": 3, "sections": [
        {"type": "work", "id": "w"}, {"type": "markdown", "id": "now"}, {"type": "work", "id": "w2"}
    ]});
    let m = merge(panel, json!({"type": "work", "id": "work"}), "01/02 03:04");
    let ids: Vec<&str> = m["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["work", "now"]);
    assert_eq!(m["version"], 3);
    assert_eq!(m["updated"], "01/02 03:04");
}

#[test]
fn ci_from_rollup() {
    assert_eq!(ci_of(&json!(null)), "");
    assert_eq!(ci_of(&json!([])), "");
    assert_eq!(
        ci_of(&json!([{"status": "COMPLETED", "conclusion": "SUCCESS"}, {"state": "SUCCESS"}])),
        "pass"
    );
    assert_eq!(
        ci_of(
            &json!([{"status": "COMPLETED", "conclusion": "SUCCESS"}, {"status": "IN_PROGRESS", "conclusion": ""}])
        ),
        "pending"
    );
    assert_eq!(ci_of(&json!([{"state": "PENDING"}])), "pending");
    assert_eq!(
        ci_of(
            &json!([{"status": "IN_PROGRESS"}, {"status": "COMPLETED", "conclusion": "FAILURE"}])
        ),
        "fail"
    );
    assert_eq!(
        ci_of(&json!([{"status": "COMPLETED", "conclusion": "SKIPPED"}])),
        ""
    );
}
