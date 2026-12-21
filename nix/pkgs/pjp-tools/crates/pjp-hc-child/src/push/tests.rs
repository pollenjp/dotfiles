//! 正本を出す道具 (`pjp mark panel`・`pjp mark hook stop` の hc の形) のテスト。hc・gh・cc-pages を偽物にし、herdr-app の home は砂場の
//! 中 (mod の main.js を置くと panel を使えるハブになる)。Orca の形は `orca/panel/tests.rs`。

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use pjp_core::exit::{FAILURE, OK};
use pjp_core::process::Output;
use serde_json::{Map, Value, json};

use super::tree::{Child, Material, PrRef, ci_of, graft};
use crate::ledger::{Ledger, Row};
use crate::testutil::{Fake, fail, ok};

const URL: &str = "http://127.0.0.1:7000/s/sess-1/";
const PR5: &str = "https://github.com/example/demo/pull/5";

/// 偽の hc・gh・cc-pages。hc の label はセルから読む (`pjp mark panel` が付けた label を、続く hook が読む)。
fn respond(labels: &Rc<RefCell<Value>>, argv: &[String]) -> Output {
    let a: Vec<&str> = argv.iter().map(String::as_str).collect();
    let program = a[0].rsplit('/').next().unwrap_or_default();
    match (program, &a[1..]) {
        ("hc", ["get", addr, ..]) => {
            if *addr == "host-a/t13" {
                return ok(
                    &json!({"address": addr, "name": "child-term", "state": "live",
                    "labels": {"pjp.role": "child", "pjp.ticket": "ABC-2"}})
                    .to_string(),
                );
            }
            ok(&json!({"address": addr, "name": "hub", "state": "live",
                "labels": labels.borrow().clone()})
            .to_string())
        }
        ("hc", ["label", _, pair, ..]) => {
            if let Some((k, v)) = pair.split_once('=') {
                labels.borrow_mut()[k] = json!(v);
            }
            ok("{}")
        }
        ("gh", ["pr", "view", ..]) => ok(&json!({
            "state": "OPEN", "isDraft": false, "title": "子の PR",
            "statusCheckRollup": [{"status": "COMPLETED", "conclusion": "SUCCESS"}]
        })
        .to_string()),
        ("cc-pages", ["panel", ..]) => ok(&format!("{URL}\n")),
        _ => fail(127, &format!("偽物が知らないコマンド: {}", a.join(" "))),
    }
}

struct T {
    f: Fake,
    labels: Rc<RefCell<Value>>,
    source: PathBuf,
}

impl T {
    /// hc の端末 t8 のハブ (チケット ABC-1)。`mod_main` なら herdr-app の home に mod を置く (panel を使えるハブ)。
    fn new(mod_main: bool) -> T {
        let labels = Rc::new(RefCell::new(
            json!({"pjp.role": "hub", "pjp.ticket": "ABC-1"}),
        ));
        let l = labels.clone();
        let f = Fake::new(move |a| respond(&l, a))
            .env("HC_TERMINAL_ID", "t8")
            .env("CLAUDE_CODE_SESSION_ID", "sess-1");
        if mod_main {
            let main = pjp_core::herdr::panel_mod_main(&f.base().join("herdr-app"));
            std::fs::create_dir_all(main.parent().unwrap()).unwrap();
            std::fs::write(&main, "// pjp-hub-panel\n").unwrap();
        }
        let source = f
            .base()
            .join("scratch")
            .join("hub-panel")
            .join("panel.json");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        T { f, labels, source }
    }

    fn write(&self, rel: &str, body: &str) -> PathBuf {
        let p = rel
            .split('/')
            .fold(self.source.parent().unwrap().to_path_buf(), |p, c| {
                p.join(c)
            });
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, body).unwrap();
        p
    }

    fn write_panel(&self, v: &Value) {
        std::fs::write(&self.source, v.to_string()).unwrap();
    }

    fn mark(&self, extra: &[&str]) -> (u8, String, String) {
        let mut args = vec![
            "panel".to_owned(),
            self.source.to_string_lossy().into_owned(),
        ];
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = crate::mark::main(&self.f, &args, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    fn copy(&self) -> PathBuf {
        pjp_core::herdr::panel_copy_of(&self.source)
    }

    fn copy_json(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.copy()).unwrap()).unwrap()
    }

    fn media(&self) -> PathBuf {
        self.f.base().join("herdr-app").join("pjp-hub-panel-media")
    }

    fn sent(&self) -> Vec<Value> {
        self.f
            .calls()
            .iter()
            .filter(|c| c[0].ends_with("cc-pages") && c.contains(&"--stdin".to_owned()))
            .map(|c| serde_json::from_str(c.last().unwrap()).unwrap())
            .collect()
    }

    fn add_child(&self, letter_state: &str, terminal: &str, space_name: &str) {
        let dir = self.f.base().join("state").join("pjp").join("children");
        Ledger::open(&dir, "ABC-1")
            .unwrap()
            .reserve(|_| Row {
                state: letter_state.to_owned(),
                terminal: terminal.to_owned(),
                name: "child-term".to_owned(),
                space_name: space_name.to_owned(),
                ..Row::default()
            })
            .unwrap();
    }

    fn log_pr(&self, url: &str, letter: &str) {
        let p = self.f.base().join("state/pjp/children/ABC-1.panel.json");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(
            &p,
            json!({"prs": [{"url": url, "from": "host-a/t13", "letter": letter}]}).to_string(),
        )
        .unwrap();
    }

    fn hook_stop(&self) -> (u8, String, String) {
        let input =
            json!({"session_id": "sess-1", "hook_event_name": "Stop", "stop_hook_active": false});
        let f = &self.f;
        // Fake の stdin は作るときに決めるので、hook は stdin を読む関数を直に打たず、hook の本体を打つ
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut note = |m: &str| {
            err.extend_from_slice(m.as_bytes());
            err.push(b'\n');
        };
        let term = json!({"labels": self.labels.borrow().clone()});
        super::hook_hc(f, "t8", &term, input["session_id"].as_str(), &mut note);
        let _ = &mut out;
        (
            OK,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }
}

fn panel_with(sections: Value) -> Value {
    json!({"version": 1, "title": "ABC-1 ハブの主題", "sections": sections})
}

#[test]
fn copy_rewrites_new_figures_and_keeps_old_ones() {
    let t = T::new(true);
    t.write("fig/x.svg", "<svg>1</svg>");
    let old = t.media().join("ABC-1").join("old.svg");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, "<svg>old</svg>").unwrap();
    t.write_panel(&panel_with(json!([
        {"type": "image", "id": "fig", "src": "fig/x.svg", "width": 10, "height": 10},
        {"type": "markdown", "id": "now", "text": "- a\n  ![m](fig/x.svg)\n  ![o](ABC-1/old.svg)"}
    ])));
    let (code, out, err) = t.mark(&[]);
    assert_eq!(code, OK, "{out}\n{err}");
    // label は正本
    assert_eq!(
        t.labels.borrow()["pjp.panel"],
        t.source.to_string_lossy().as_ref()
    );
    // 写し: 正本の形の図は push/<鍵>/<指紋>-x.svg に写して指し直す。前の形の図はそのまま
    let copy = t.copy_json();
    let src = copy["sections"][0]["src"].as_str().unwrap().to_owned();
    assert!(src.starts_with("push/") && src.ends_with("-x.svg"), "{src}");
    let parts: Vec<&str> = src.split('/').collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(
        std::fs::read_to_string(t.media().join("push").join(parts[1]).join(parts[2])).unwrap(),
        "<svg>1</svg>"
    );
    let text = copy["sections"][1]["text"].as_str().unwrap();
    assert!(text.contains(&format!("![m]({src})")), "{text}");
    assert!(text.contains("![o](ABC-1/old.svg)"), "{text}");
    assert_eq!(copy["updated"], "11/16 10:05");
    // cc-pages: 正本の形はそのまま (base-dir から読む)、前の形は home の中の絶対パス
    let cc = &t.sent()[0];
    assert_eq!(cc["sections"][0]["src"], "fig/x.svg");
    let cc_text = cc["sections"][1]["text"].as_str().unwrap();
    assert!(
        cc_text.contains(&format!("![o]({})", old.display())),
        "{cc_text}"
    );
    let call =
        t.f.calls()
            .into_iter()
            .find(|c| c[0].ends_with("cc-pages"))
            .unwrap();
    assert_eq!(
        &call[1..7],
        [
            "panel",
            "--session",
            "sess-1",
            "--stdin",
            "--base-dir",
            t.source.parent().unwrap().to_str().unwrap()
        ]
    );
    assert_eq!(out.lines().last(), Some(URL), "{out}");
    assert!(out.contains("herdr-app: "), "{out}");
    // 正本は書き換えない
    let back: Value = serde_json::from_str(&std::fs::read_to_string(&t.source).unwrap()).unwrap();
    assert_eq!(back["sections"][0]["src"], "fig/x.svg");
}

#[test]
fn redrawn_figure_gets_a_new_name_and_the_old_copy_goes() {
    let t = T::new(true);
    t.write("fig/x.svg", "<svg>1</svg>");
    t.write_panel(&panel_with(json!([
        {"type": "image", "id": "fig", "src": "fig/x.svg"}
    ])));
    assert_eq!(t.mark(&[]).0, OK);
    let first = t.copy_json()["sections"][0]["src"]
        .as_str()
        .unwrap()
        .to_owned();
    t.write("fig/x.svg", "<svg>2</svg>");
    assert_eq!(t.mark(&[]).0, OK);
    let second = t.copy_json()["sections"][0]["src"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(first, second);
    let dir = t.media().join(Path::new(&second).parent().unwrap());
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(second.ends_with(&names[0]));
}

#[test]
fn a_copy_form_ref_in_the_source_keeps_its_figure() {
    // 正本に写しの形の参照 (push/<鍵>/<名前>) を書いても、その図を消さない
    let t = T::new(true);
    t.write("fig/x.svg", "<svg>1</svg>");
    t.write_panel(&panel_with(
        json!([{"type": "image", "id": "fig", "src": "fig/x.svg"}]),
    ));
    assert_eq!(t.mark(&[]).0, OK);
    let src = t.copy_json()["sections"][0]["src"]
        .as_str()
        .unwrap()
        .to_owned();
    t.write_panel(&panel_with(
        json!([{"type": "image", "id": "fig", "src": src}]),
    ));
    let (code, out, _) = t.mark(&[]);
    assert_eq!(code, OK, "{out}");
    let p = src.split('/').fold(t.media(), |p, c| p.join(c));
    assert!(p.is_file(), "{}", p.display());
    assert_eq!(t.copy_json()["sections"][0]["src"], src.as_str());
}

#[test]
fn errors_publish_nothing_and_warnings_go_on() {
    let t = T::new(true);
    // 要る欄の無い節 (誤り): 写しも cc-pages も触らない
    t.write_panel(&panel_with(json!([{"type": "markdown", "id": "now"}])));
    let (code, out, _) = t.mark(&[]);
    assert_eq!(code, FAILURE);
    assert!(
        out.contains("誤り sections[now].text: 要る欄が無い"),
        "{out}"
    );
    assert!(out.contains("出さない: "), "{out}");
    assert!(!t.copy().exists());
    assert!(t.sent().is_empty());
    // 知らない欄 (警告) と、無い図は出して進む
    t.write_panel(&panel_with(json!([
        {"type": "markdown", "id": "now", "text": "- a", "extra": 1},
        {"type": "image", "id": "fig", "src": "fig/nope.svg"}
    ])));
    let (code, out, _) = t.mark(&[]);
    assert_eq!(code, OK, "{out}");
    assert!(
        out.contains("警告 sections[now].extra: 知らない欄"),
        "{out}"
    );
    assert!(out.contains("図: fig/nope.svg が無い"), "{out}");
    assert!(t.copy().is_file());
    assert_eq!(t.copy_json()["sections"][1]["src"], "fig/nope.svg");
}

#[test]
fn without_the_mod_only_cc_pages_is_written() {
    let t = T::new(false);
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "text": "- a"}]),
    ));
    let (code, out, _) = t.mark(&[]);
    assert_eq!(code, OK, "{out}");
    assert!(
        out.contains("herdr-app: 出さない (mod pjp-hub-panel の無いハブ"),
        "{out}"
    );
    assert!(!t.copy().exists());
    assert_eq!(t.sent().len(), 1);
}

#[test]
fn tree_gets_live_children_and_their_prs() {
    let t = T::new(true);
    t.add_child("live", "host-a/t13", "A 子の作業");
    t.add_child("cleaned", "host-a/t15", "B 片付けた子");
    t.log_pr(PR5, "A");
    t.write_panel(&panel_with(json!([
        {"type": "work", "id": "work", "title": "チケット・進み具合・PR", "rows": [
            {"id": "ABC-1", "title": "ハブの主題", "who": "ハブ", "children": []}
        ]}
    ])));
    let (code, out, err) = t.mark(&[]);
    assert_eq!(code, OK, "{out}\n{err}");
    assert!(
        out.contains("木に足した: 子 A (ABC-2) · 子の作業\n"),
        "{out}"
    );
    assert!(
        out.contains("木に足した: demo#5 (子 A (ABC-2) の下)\n"),
        "{out}"
    );
    let kids = t.copy_json()["sections"][0]["rows"][0]["children"].clone();
    assert_eq!(
        kids.as_array().unwrap().len(),
        1,
        "片付けた子は足さない: {kids}"
    );
    assert_eq!(kids[0]["id"], "ABC-2");
    assert_eq!(kids[0]["who"], "子 A · host-a/t13");
    assert_eq!(kids[0]["status"], "In Progress");
    let pr = &kids[0]["children"][0];
    assert_eq!(pr["kind"], "pr");
    assert_eq!(pr["id"], "demo#5");
    assert_eq!(pr["state"], "open");
    assert_eq!(pr["ci"], "pass");
    // 正本は書き換えない
    let back: Value = serde_json::from_str(&std::fs::read_to_string(&t.source).unwrap()).unwrap();
    assert_eq!(back["sections"][0]["rows"][0]["children"], json!([]));
}

#[test]
fn rows_the_hub_wrote_get_only_the_missing_prs_and_removed_rows_stay_out() {
    let t = T::new(true);
    t.add_child("live", "host-a/t13", "A 子の作業");
    t.log_pr(PR5, "A");
    // ハブが子の行を書いた (PR はまだ)。段と状態はハブのまま
    let hub_rows = json!([{"id": "ABC-1", "title": "ハブ", "who": "ハブ", "children": [
        {"id": "ABC-2", "title": "ハブの書いた題", "who": "子 A · host-a/t13", "status": "In Review",
         "steps": [{"label": "PR", "state": "active"}]}
    ]}]);
    t.write_panel(&panel_with(
        json!([{"type": "work", "id": "work", "title": "木", "rows": hub_rows}]),
    ));
    let (code, out, _) = t.mark(&[]);
    assert_eq!(code, OK, "{out}");
    let child = t.copy_json()["sections"][0]["rows"][0]["children"][0].clone();
    assert_eq!(child["title"], "ハブの書いた題");
    assert_eq!(child["status"], "In Review");
    assert_eq!(child["steps"][0]["state"], "active");
    assert_eq!(child["children"][0]["id"], "demo#5");
    assert!(!out.contains("木に足した: 子 A"), "{out}");
    // ハブが PR を書いたら gh を引かない・足さない
    let gh_before = t.f.calls().iter().filter(|c| c[0].ends_with("gh")).count();
    let mut with_pr = hub_rows.clone();
    with_pr[0]["children"][0]["children"] =
        json!([{"kind": "pr", "id": "demo#5", "state": "merged"}]);
    t.write_panel(&panel_with(
        json!([{"type": "work", "id": "work", "title": "木", "rows": with_pr}]),
    ));
    let (_, out, _) = t.mark(&[]);
    assert!(!out.contains("木に足した"), "{out}");
    assert_eq!(
        t.f.calls().iter().filter(|c| c[0].ends_with("gh")).count(),
        gh_before
    );
    assert_eq!(
        t.copy_json()["sections"][0]["rows"][0]["children"][0]["children"][0]["state"],
        "merged"
    );
    // ハブが子の行を外した (× の後など): 正本に出たことのある子と PR は足し直さない
    t.write_panel(&panel_with(
        json!([{"type": "work", "id": "work-2", "title": "木", "rows": []}]),
    ));
    let (_, out, _) = t.mark(&[]);
    assert!(!out.contains("木に足した"), "{out}");
    assert_eq!(t.copy_json()["sections"][0]["rows"], json!([]));
}

#[test]
fn hook_republishes_only_what_changed_and_never_a_broken_source() {
    let t = T::new(true);
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "text": "- a"}]),
    ));
    assert_eq!(t.mark(&[]).0, OK);
    assert_eq!(t.sent().len(), 1);
    let copy_time = std::fs::metadata(t.copy()).unwrap().modified().unwrap();
    // 変わっていなければ出さない
    let (_, _, err) = t.hook_stop();
    assert_eq!(t.sent().len(), 1, "{err}");
    assert_eq!(
        std::fs::metadata(t.copy()).unwrap().modified().unwrap(),
        copy_time
    );
    // 正本が変われば、写しも cc-pages も出し直す
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "text": "- b"}]),
    ));
    let (_, _, err) = t.hook_stop();
    assert_eq!(t.sent().len(), 2, "{err}");
    assert_eq!(t.copy_json()["sections"][0]["text"], "- b");
    // 誤りのある正本は出さない (写しは前の版のまま)
    t.write_panel(&panel_with(json!([{"type": "markdown", "id": "now"}])));
    let (_, _, err) = t.hook_stop();
    assert_eq!(t.sent().len(), 2, "{err}");
    assert_eq!(t.copy_json()["sections"][0]["text"], "- b");
    // 図だけを描き直しても出し直す (図の中身も指紋に入る)
    t.write("fig/x.svg", "<svg>1</svg>");
    t.write_panel(&panel_with(
        json!([{"type": "image", "id": "f", "src": "fig/x.svg"}]),
    ));
    t.hook_stop();
    assert_eq!(t.sent().len(), 3);
    t.write("fig/x.svg", "<svg>2</svg>");
    t.hook_stop();
    assert_eq!(t.sent().len(), 4);
}

#[test]
fn no_label_publishes_without_touching_the_label() {
    let t = T::new(true);
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "text": "- a"}]),
    ));
    let (code, out, err) = t.mark(&[super::NO_LABEL]);
    assert_eq!(code, OK, "{out}\n{err}");
    assert!(
        t.labels.borrow().get("pjp.panel").is_none(),
        "{:?}",
        t.labels.borrow()
    );
    assert!(
        t.f.calls()
            .iter()
            .all(|c| !(c[0] == "hc" && c[1] == "label"))
    );
    assert!(t.copy().is_file());
    assert_eq!(out.lines().last(), Some(URL), "{out}");
}

#[test]
fn clear_takes_the_label_off_and_clears_cc_pages() {
    let t = T::new(true);
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "text": "- a"}]),
    ));
    assert_eq!(t.mark(&[]).0, OK);
    let args = vec!["panel".to_owned(), "--clear".to_owned()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(crate::mark::main(&t.f, &args, &mut out, &mut err), OK);
    let out = String::from_utf8_lossy(&out);
    assert!(out.contains("label pjp.panel を外した"), "{out}");
    assert!(out.contains("cc-pages の panel を消した"), "{out}");
    assert_eq!(t.labels.borrow()["pjp.panel"], "");
    assert!(
        t.f.lines()
            .last()
            .unwrap()
            .ends_with("cc-pages panel --session sess-1 --clear")
    );
}

// ---- 木を足す (graft) ----

fn child(letter: &str, ticket: Option<&str>, prs: &[&str]) -> Child {
    let mut row = Map::new();
    row.insert("id".to_owned(), json!(ticket.unwrap_or(letter)));
    row.insert("title".to_owned(), json!(format!("{letter} の題")));
    row.insert("who".to_owned(), json!(format!("子 {letter} · host-a/t1")));
    Child {
        letter: letter.to_owned(),
        ticket: ticket.map(str::to_owned),
        seen_key: format!("child:{letter}"),
        row,
        prs: prs.iter().map(|u| PrRef::from_url(u)).collect(),
        mark: None,
    }
}

fn mat(children: Vec<Child>) -> Material {
    let mut hub = Map::new();
    hub.insert("title".to_owned(), json!("ハブ"));
    hub.insert("who".to_owned(), json!("ハブ"));
    Material {
        hub,
        children,
        hub_prs: vec![PrRef::from_url("https://github.com/example/hub/pull/1")],
    }
}

fn row_of(p: &PrRef) -> Value {
    json!({"kind": "pr", "id": p.short()})
}

#[test]
fn graft_places_the_section_after_qa_and_not_over_old_sections() {
    let m = mat(vec![child("A", None, &[PR5])]);
    let mut seen = BTreeSet::new();
    let panel = json!({"sections": [{"type": "markdown", "id": "now"}, {"type": "qa", "id": "qa", "items": []}]});
    let (p, added) = graft(panel, &m, &mut seen, &mut row_of);
    let ids: Vec<&str> = p["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["now", "qa", "work"]);
    assert_eq!(p["sections"][2]["rows"][0]["children"][0]["id"], "A");
    assert_eq!(p["sections"][2]["rows"][0]["children"][1]["id"], "hub#1");
    assert_eq!(
        added,
        ["子 A · A の題", "demo#5 (子 A の下)", "hub#1 (ハブの下)"]
    );
    // 前の形の行の節 (work を知らない mod) には置かない
    let old = json!({"sections": [{"type": "prs", "id": "prs", "rows": []}]});
    let (p, added) = graft(old.clone(), &m, &mut seen, &mut row_of);
    assert_eq!(p, old);
    assert!(added.is_empty());
}

#[test]
fn graft_puts_rows_after_a_non_hub_root_and_orphans_under_the_root() {
    // 根がハブの行でない (× の後に置き直した木): rows の末尾に足す
    let m = mat(vec![
        child("A", None, &[]),
        child("B", Some("ABC-3"), &[PR5]),
    ]);
    let mut seen = BTreeSet::new();
    let panel = json!({"sections": [{"type": "work", "id": "work-2", "rows": [{"kind": "pr", "id": "x#1"}]},
        {"type": "markdown", "id": "m", "text": "ABC-3 の話"}]});
    let (p, added) = graft(panel, &m, &mut seen, &mut row_of);
    let rows = p["sections"][0]["rows"].as_array().unwrap();
    assert_eq!(rows[1]["id"], "A");
    // B は markdown の節に書いただけ (木の行でない) なので足す
    assert_eq!(rows[2]["id"], "ABC-3");
    assert_eq!(added[0], "子 A · A の題");
    // B がチケットだけ木にある (行の id でない): PR は根の下に、note に子を書いて置く
    let mut seen = BTreeSet::new();
    let panel = json!({"sections": [{"type": "work", "id": "work", "rows": [
        {"title": "h", "who": "ハブ", "children": [{"title": "B の題 (ABC-3)"}]}
    ]}]});
    let m = mat(vec![child("B", Some("ABC-3"), &[PR5])]);
    let (p, added) = graft(panel, &m, &mut seen, &mut row_of);
    let kids = p["sections"][0]["rows"][0]["children"].as_array().unwrap();
    assert_eq!(kids[1]["id"], "demo#5");
    assert_eq!(kids[1]["note"], "子 B (ABC-3)");
    assert!(
        added[0].starts_with("demo#5 (子 B (ABC-3) の行が木に見つからないので根の下)"),
        "{added:?}"
    );
    assert!(seen.contains("child:B"));
}

#[test]
fn graft_skips_what_was_seen() {
    let m = mat(vec![child("A", None, &[PR5])]);
    let mut seen: BTreeSet<String> = ["child:A".to_owned(), "pr:example/hub#1".to_owned()].into();
    let panel = json!({"sections": []});
    let (p, added) = graft(panel.clone(), &m, &mut seen, &mut row_of);
    assert_eq!(p, panel);
    assert!(added.is_empty(), "{added:?}");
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
