//! Orca のハブの panel (`pjp mark panel`・`pjp mark hook stop`) のテスト。orca・gh・cc-pages を偽物にする。

use std::path::PathBuf;

use pjp_core::exit::{CONFIG, FAILURE, OK};
use pjp_core::process::Output;
use serde_json::{Value, json};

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

/// ハブが木を書かない panel.json (今の Orca のハブの会話の形)。
const PANEL_NO_TREE: &str = r#"{
  "title": "ハブ: 例",
  "sections": [
    {"type": "markdown", "id": "now", "title": "いま", "text": "- **いま**\n  - 例"},
    {"type": "qa", "id": "qa", "title": "Q&A", "items": []}
  ]
}"#;

#[test]
fn without_a_tree_the_tool_tree_comes_after_qa() {
    let f = fake(published());
    let file = write_panel(&f, PANEL_NO_TREE);
    let (code, out, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, OK, "{err}");
    let panel = &sent(&f)[0];
    let types: Vec<&str> = panel["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["markdown", "qa", "work"]);
    let work = &panel["sections"][2];
    assert_eq!(work["id"], "work");
    assert_eq!(work["title"], "チケット・進み具合・PR");
    assert_eq!(work["rows"][0]["id"], "TKT-9");
    assert_eq!(work["rows"][0]["title"], "ハブの主題");
    assert_eq!(work["rows"][0]["children"].as_array().unwrap().len(), 2);
    // 足した行は出力に 1 行ずつ
    assert!(
        out.contains("木に足した: 子 (TKT-20) · 子の作業\n"),
        "{out}"
    );
    assert!(
        out.contains("木に足した: demo#12 (子 (TKT-20) の下)\n"),
        "{out}"
    );
    assert!(out.contains("木に足した: 子 · 済んだ子\n"), "{out}");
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
    // ハブの書いた work の節は外さず、その中に道具の木を足す (rows が空なら道具の根の行を置く)
    assert_eq!(types, ["markdown", "qa", "work"]);
    assert_eq!(panel["updated"], "11/16 10:05");
    assert_eq!(panel["version"], 1);
    let work = &panel["sections"][2];
    assert_eq!(work["id"], "work");
    assert_eq!(work["title"], "古い木");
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
    let (code, out, _) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, FAILURE);
    assert!(out.contains("誤り (全体): JSON として読めない"), "{out}");
    assert!(out.contains("出さない: "), "{out}");
    assert!(f.calls().is_empty(), "orca も gh も cc-pages も打たない");
    // 欄の誤り (要る欄が無い) も出さない
    let file = write_panel(&f, r#"{"sections": [{"type": "markdown", "id": "now"}]}"#);
    let (code, out, _) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, FAILURE);
    assert!(
        out.contains("誤り sections[now].text: 要る欄が無い"),
        "{out}"
    );
    assert!(f.calls().is_empty());
}

#[test]
fn mark_panel_needs_an_absolute_path_and_skips_without_session() {
    // session id が無い (Claude Code の会話でない): Orca の出し先は cc-pages だけなので、何も打たずに note で 0
    let f = Fake::new(|a| respond(a, &published())).env("ORCA_WORKTREE_ID", "r0::/w/hub");
    let file = write_panel(&f, PANEL);
    let (code, _, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, OK);
    assert!(err.contains("session id が無い"), "{err}");
    assert!(f.calls().is_empty());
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
fn hook_stop_republishes_only_remembered_sessions_that_changed() {
    let f = fake(published()).stdin(br#"{"session_id": "sess-1", "hook_event_name": "Stop"}"#);
    // 控えが無い会話では何も打たない
    assert_eq!(hook_stop(&f).0, OK);
    assert!(f.calls().is_empty(), "{:?}", f.lines());
    let file = write_panel(&f, PANEL);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    assert_eq!(sent(&f).len(), 1);
    // 木を引き直しても変わっていなければ出さない
    assert_eq!(hook_stop(&f).0, OK);
    assert_eq!(sent(&f).len(), 1, "{:?}", f.lines());
    // 正本が変われば出す
    write_panel(&f, &PANEL.replace("ハブ: 例", "ハブ: 例 2"));
    assert_eq!(hook_stop(&f).0, OK);
    assert_eq!(sent(&f).len(), 2);
    assert_eq!(sent(&f)[1]["title"], "ハブ: 例 2");
    assert_eq!(sent(&f)[1]["sections"][2]["type"], "work");
    // 誤りのある正本は出さない (0 で終える)
    write_panel(&f, r#"{"sections": [{"type": "markdown", "id": "now"}]}"#);
    let (code, err) = hook_stop(&f);
    assert_eq!(code, OK);
    assert!(err.contains("誤りがあるので出し直さない"), "{err}");
    assert_eq!(sent(&f).len(), 2);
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
    // 打って、panel が無いと控える
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    let before = f.calls().len();
    // hook は cc-pages が入れ替わるまで何も打たない (orca も gh も)
    assert_eq!(hook_stop(&f).0, OK);
    assert_eq!(f.calls().len(), before, "{:?}", f.lines());
    // pjp mark panel を打ち直すと、また打つ
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    assert!(
        f.calls().len() > before && f.calls().last().unwrap()[0].ends_with("cc-pages"),
        "{:?}",
        f.lines()
    );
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
fn a_child_without_letter_or_ticket_is_seen_by_its_who() {
    // Orca の画面で足した子 (英字もチケットも無い): ハブが道具の行を正本に写したら二重にしない。外しても足し直さない
    let f = fake(published());
    let with_row = r#"{
  "sections": [
    {"type": "work", "id": "work", "title": "木", "rows": [
      {"id": "TKT-9", "title": "ハブ", "who": "ハブ", "children": [
        {"id": "TKT-20", "title": "子の作業", "who": "子 · child-a"},
        {"title": "済んだ子", "who": "子 · child-b", "status": "Done"}
      ]}
    ]}
  ]
}"#;
    let file = write_panel(&f, with_row);
    let (code, out, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, OK, "{err}");
    assert!(!out.contains("木に足した: 子 · 済んだ子"), "{out}");
    let kids = sent(&f)[0]["sections"][0]["rows"][0]["children"].clone();
    let titles: Vec<&str> = kids
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["title"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        titles.iter().filter(|t| **t == "済んだ子").count(),
        1,
        "{kids}"
    );
    // 正本から外した: 道具も足し直さない
    write_panel(
        &f,
        r#"{"sections": [{"type": "work", "id": "work", "title": "木", "rows": [{"id": "TKT-9", "title": "ハブ", "who": "ハブ"}]}]}"#,
    );
    let (_, out, _) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert!(!out.contains("済んだ子"), "{out}");
}

#[test]
fn orca_panel_injects_mq_auto_markdown_and_republishes_on_change_without_touching_comment() {
    use crate::hc::Runner;

    let f = fake(published())
        .env("ORCA_TERMINAL_HANDLE", "term_hub")
        .stdin(br#"{"session_id": "sess-1", "hook_event_name": "Stop"}"#);
    let now = f.now().unwrap();
    let future = pjp_core::time::Timestamp {
        secs: now.secs + 600,
        nanos: 0,
    };
    let view_path = f
        .state_dir()
        .unwrap()
        .join("mq/repos/github.com/example/other/view.json");
    std::fs::create_dir_all(view_path.parent().unwrap()).unwrap();
    let write_view = |waiting: &str, paused: bool| {
        std::fs::write(
            &view_path,
            json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/other",
                "paused": paused,
                "lease": {
                    "schema": 1,
                    "owner": "orca:host-a/term_hub",
                    "purpose": "release",
                    "acquired_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(future),
                    "reason": "release",
                    "intent_ids": ["r1"]
                },
                "pending_merges": [{
                    "pr": 42,
                    "url": "https://github.com/example/other/pull/42",
                    "head": "a".repeat(40),
                    "state": "CI 待ち",
                    "approved_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(future),
                    "intent_ids": ["m1"],
                    "callers": ["TKT-9 (term_hub)"]
                }],
                "pending_releases": [],
                "waiting_reason": waiting,
                "next_eval_at": null
            })
            .to_string(),
        )
        .unwrap();
    };
    write_view("CI 待ち", false);

    let file = write_panel(&f, PANEL_NO_TREE);
    let (code, _, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, OK, "{err}");

    let first = &sent(&f)[0];
    assert!(pjp_panel_schema::check(first).is_empty(), "{first:#}");
    let secs = first["sections"].as_array().unwrap();
    let ids: Vec<&str> = secs
        .iter()
        .map(|s| s["id"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(ids, ["now", "qa", "work", "mq-auto"]);
    assert_eq!(secs[3]["type"], "markdown");
    let text = secs[3]["text"].as_str().unwrap();
    assert!(text.contains("example/other"), "{text}");
    assert!(text.contains("`#42`: CI 待ち"), "{text}");
    assert!(text.contains("release: release"), "{text}");
    // Orca の worktree.comment は一切書き換えない (worktree set を打たない)
    assert!(
        f.calls().iter().all(|c| !(c[0].ends_with("orca")
            && c.get(1..3) == Some(&["worktree".to_owned(), "set".to_owned()]))),
        "worktree.comment を触らない: {:?}",
        f.lines()
    );
    // 正本 panel.json は書き換えない
    assert_eq!(std::fs::read_to_string(&file).unwrap(), PANEL_NO_TREE);

    // 変化が無ければ hook stop は再送しない
    assert_eq!(hook_stop(&f).0, OK);
    assert_eq!(sent(&f).len(), 1);

    // view.json が変化すれば hook stop が指紋差分を検知して再送する
    write_view("止めてある", true);
    assert_eq!(hook_stop(&f).0, OK);
    let sent_after = sent(&f);
    assert_eq!(sent_after.len(), 2);
    let second_text = sent_after[1]["sections"][3]["text"].as_str().unwrap();
    assert!(second_text.contains("[paused]"), "{second_text}");
    assert!(second_text.contains("止めてある"), "{second_text}");

    // 正本に既に id: "mq-auto" がある場合は正本を優先し、二重注入しない
    let custom = r#"{
  "title": "ハブ: 例",
  "sections": [
    {"type": "markdown", "id": "mq-auto", "title": "独自キュー", "text": "- 自前"}
  ]
}"#;
    write_panel(&f, custom);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    let last = sent(&f).pop().unwrap();
    let mq_secs: Vec<&Value> = last["sections"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["id"] == "mq-auto")
        .collect();
    assert_eq!(mq_secs.len(), 1, "{last:#}");
    assert_eq!(mq_secs[0]["text"], "- 自前");
}
