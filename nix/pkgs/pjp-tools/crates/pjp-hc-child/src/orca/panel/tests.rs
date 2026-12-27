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

/// Orca の会話 (会話の id の env は無い)。
fn orca_fake(cc_pages: Output) -> Fake {
    Fake::new(move |a| respond(a, &cc_pages)).env("ORCA_WORKTREE_ID", "r0::/w/hub")
}

/// Orca の Claude Code の会話。
fn fake(cc_pages: Output) -> Fake {
    orca_fake(cc_pages).env("CLAUDE_CODE_SESSION_ID", SESSION)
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

/// `pjp mark hook <event>` の (終了コード, stdout, stderr)。
fn hook(f: &Fake, event: &str) -> (u8, String, String) {
    mark(f, &["hook", event])
}

/// Claude Code の会話の stop (stdout は空)。
fn hook_stop(f: &Fake) -> (u8, String) {
    let (code, out, err) = hook(f, "stop");
    assert_eq!(out, "", "Claude Code の hook は stdout に何も出さない");
    (code, err)
}

fn write_panel(f: &Fake, body: &str) -> PathBuf {
    write_panel_in(f, "scratch", body)
}

/// scratchpad `scratch` (砂場の中の `/` 区切り) に正本を書く。
fn write_panel_in(f: &Fake, scratch: &str, body: &str) -> PathBuf {
    let p = scratch
        .split('/')
        .fold(f.base().to_path_buf(), |p, c| p.join(c))
        .join("hub-panel")
        .join("panel.json");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, body).unwrap();
    p
}

/// cc-pages panel に渡した `--session` の値 (打った順)。
fn sessions(f: &Fake) -> Vec<String> {
    f.calls()
        .iter()
        .filter(|c| c[0].ends_with("cc-pages"))
        .map(|c| c[3].clone())
        .collect()
}

/// session の控えに残る正本。
fn remembered(f: &Fake, session: &str) -> Option<String> {
    let p = f
        .base()
        .join(format!("state/pjp/orca-panel/{session}.json"));
    let v: Value = serde_json::from_slice(&std::fs::read(p).ok()?).unwrap();
    v["file"].as_str().map(str::to_owned)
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
fn mark_panel_needs_an_absolute_path_and_a_usable_session() {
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

/// 会話の id (Antigravity・Codex CLI)。
const CONV: &str = "0a1b2c3d-1111-2222-3333-444455556666";

/// Antigravity の Stop の入力 (agy 1.6.4 で書き出した欄のうち、読むもの)。
fn agy_stop(conversation: &str, root: &str, reason: &str) -> Vec<u8> {
    json!({
        "hookEventName": "Stop", "conversationId": conversation, "rootConversationId": root,
        "continuationActive": false, "terminationReason": reason, "fullyIdle": true,
    })
    .to_string()
    .into_bytes()
}

/// Codex CLI の Stop の入力。
fn codex_stop(session: &str) -> Vec<u8> {
    json!({
        "hook_event_name": "Stop", "session_id": session, "turn_id": "turn-1", "model": "m1",
        "permission_mode": "default", "stop_hook_active": false,
    })
    .to_string()
    .into_bytes()
}

const ALLOW: &str = "{\"decision\":\"allow\"}\n";

/// 正本のタイトルを変えて hook を打ち、出し直した先の session を返す (出し直さなければ None)。
fn stop_after_edit(f: &Fake, scratch: &str, want_out: &str) -> Option<String> {
    let before = sessions(f).len();
    write_panel_in(f, scratch, &PANEL.replace("ハブ: 例", "ハブ: 例 2"));
    let (code, out, err) = hook(f, "stop");
    assert_eq!((code, out.as_str()), (OK, want_out), "{err}");
    let all = sessions(f);
    assert!(all.len() <= before + 1, "{all:?}");
    all.get(before).cloned()
}

#[test]
fn agy_conversation_publishes_to_its_conversation_id() {
    // Antigravity の scratchpad は会話の dir の中なので、env が無くても正本のパスから会話の id が決まる
    let scratch = format!(".gemini/antigravity-cli/brain/{CONV}/scratch");
    let f = orca_fake(published())
        .env("ORCA_TERMINAL_HANDLE", "term_a1")
        .stdin(&agy_stop(CONV, CONV, "NO_TOOL_CALL"));
    let file = write_panel_in(&f, &scratch, PANEL);
    let (code, out, err) = mark(&f, &["panel", file.to_str().unwrap()]);
    assert_eq!(code, OK, "{err}");
    assert_eq!(out.lines().last(), Some(URL), "{out}");
    assert_eq!(sessions(&f), [CONV]);
    assert_eq!(remembered(&f, CONV).as_deref(), file.to_str());
    // ターンの終わりは、入力の conversationId で控えを引いて出し直す
    assert_eq!(stop_after_edit(&f, &scratch, ALLOW).as_deref(), Some(CONV));
}

#[test]
fn agy_subagents_and_stopped_turns_do_not_republish() {
    // 控えが会話の id のものでも、端末の鍵のもの (subagent も同じ端末の env を持つ) でも同じ
    for (scratch, session) in [
        (format!("brain/{CONV}/scratch"), CONV),
        ("scratch".to_owned(), "orca-term-a1"),
    ] {
        for input in [
            agy_stop("sub-1", CONV, "NO_TOOL_CALL"),
            agy_stop(CONV, CONV, "USER_CANCELED"),
            agy_stop(CONV, CONV, "ERROR"),
        ] {
            let f = orca_fake(published())
                .env("ORCA_TERMINAL_HANDLE", "term_a1")
                .stdin(&input);
            let file = write_panel_in(&f, &scratch, PANEL);
            assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
            assert_eq!(sessions(&f), [session]);
            let calls = f.calls().len();
            assert_eq!(stop_after_edit(&f, &scratch, ALLOW), None);
            assert_eq!(f.calls().len(), calls, "{:?}", f.lines());
        }
    }
}

#[test]
fn codex_conversation_publishes_to_its_thread_id() {
    let f = orca_fake(published())
        .env("CODEX_THREAD_ID", CONV)
        .stdin(&codex_stop(CONV));
    let file = write_panel(&f, PANEL);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    assert_eq!(sessions(&f), [CONV]);
    assert_eq!(
        stop_after_edit(&f, "scratch", "{}\n").as_deref(),
        Some(CONV)
    );
}

#[test]
fn without_a_conversation_id_the_terminal_or_worktree_names_the_page() {
    // worktree の id (r0::/w/hub) の SHA-256 の頭 16 桁
    let worktree = "orca-wt-e2de53377c96804e";
    for (handle, want) in [
        // cc-pages は `_` を断るので `-` にする
        (Some("term_a1-b2"), "orca-term-a1-b2"),
        (None, worktree),
    ] {
        // hook の入力には会話の id があるが、その控えは無い: 出した時の鍵で引き、同じ会話のトップに出し直す
        for (input, out) in [
            (agy_stop(CONV, CONV, "NO_TOOL_CALL"), ALLOW),
            (codex_stop(CONV), "{}\n"),
            (br#"{"hook_event_name": "Stop"}"#.to_vec(), ""),
        ] {
            let f = orca_fake(published()).stdin(&input);
            let f = match handle {
                Some(h) => f.env("ORCA_TERMINAL_HANDLE", h),
                None => f,
            };
            let file = write_panel(&f, PANEL);
            let (code, _, err) = mark(&f, &["panel", file.to_str().unwrap()]);
            assert_eq!((code, err.as_str()), (OK, ""));
            assert_eq!(sessions(&f), [want]);
            assert_eq!(stop_after_edit(&f, "scratch", out).as_deref(), Some(want));
        }
    }
}

#[test]
fn hook_prefers_the_record_of_its_own_conversation() {
    // 同じ端末で、前の会話が端末の鍵で出した控えがあっても、自分の会話の控えを先に見る
    let f = orca_fake(published())
        .env("ORCA_TERMINAL_HANDLE", "term_a1")
        .stdin(&agy_stop(CONV, CONV, "NO_TOOL_CALL"));
    let old = write_panel_in(&f, "old", PANEL);
    assert_eq!(mark(&f, &["panel", old.to_str().unwrap()]).0, OK);
    let scratch = format!("brain/{CONV}/scratch");
    let file = write_panel_in(&f, &scratch, PANEL);
    assert_eq!(mark(&f, &["panel", file.to_str().unwrap()]).0, OK);
    assert_eq!(sessions(&f), ["orca-term-a1", CONV]);
    assert_eq!(stop_after_edit(&f, &scratch, ALLOW).as_deref(), Some(CONV));
}

#[test]
fn stop_answers_in_the_form_of_each_agent_without_a_panel() {
    for (input, want) in [
        (br#"{"session_id": "sess-1"}"#.to_vec(), ""),
        (agy_stop(CONV, CONV, "NO_TOOL_CALL"), ALLOW),
        (codex_stop(CONV), "{}\n"),
    ] {
        let f = fake(published()).stdin(&input);
        assert_eq!(hook(&f, "stop"), (OK, want.to_owned(), String::new()));
        assert!(f.calls().is_empty(), "{:?}", f.lines());
    }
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
