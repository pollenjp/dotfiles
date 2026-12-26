//! 正本を出す道具 (`pjp mark panel`・`pjp mark hook stop` の hc の形) のテスト。hc・gh・cc-pages を偽物にし、herdr-app の home は砂場の
//! 中 (mod の main.js を置くと panel を使えるハブになる)。Orca の形は `orca/panel/tests.rs`。

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use pjp_core::exit::{FAILURE, OK};
use pjp_core::process::Output;
use serde_json::{Map, Value, json};

use super::tree::{Child, Material, PrRef, ci_of, graft};
use crate::hc::Runner;
use crate::ledger::{Ledger, Row};
use crate::testutil::{Fake, fail, ok};

const URL: &str = "http://127.0.0.1:7000/s/sess-1/";
const PR5: &str = "https://github.com/example/demo/pull/5";

/// 偽の hc・gh・cc-pages。hc の label はセルから読む (`pjp mark panel` が付けた label を、続く hook が読む)。
fn respond(labels: &Rc<RefCell<Value>>, argv: &[String]) -> Output {
    let a: Vec<&str> = argv.iter().map(String::as_str).collect();
    let program = a[0].rsplit(['/', '\\']).next().unwrap_or_default();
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
        ("pjp-skills", ["ticket", "panel-qa", ticket, _source]) => {
            ok(&format!("{ticket}: Q&A 1 件を追記した\n"))
        }
        _ => fail(127, &format!("偽物が知らないコマンド: {}", a.join(" "))),
    }
}

/// ハブの会話 (チケット ABC-1) の端末の label。
fn hub_labels() -> Value {
    json!({"pjp.role": "hub", "pjp.ticket": "ABC-1"})
}

struct T {
    f: Fake,
    labels: Rc<RefCell<Value>>,
    source: PathBuf,
}

impl T {
    /// hc の端末 t8 のハブ (チケット ABC-1)。`mod_main` なら herdr-app の home に mod を置く (panel を使えるハブ)。
    fn new(mod_main: bool) -> T {
        T::with(mod_main, hub_labels(), |_| None)
    }

    /// 端末の label が `labels` の会話。`first` が答えたコマンドは、その答えにする (None なら [`respond`])。
    fn with(
        mod_main: bool,
        labels: Value,
        first: impl Fn(&[String]) -> Option<Output> + 'static,
    ) -> T {
        let labels = Rc::new(RefCell::new(labels));
        let l = labels.clone();
        let f = Fake::new(move |a| first(a).unwrap_or_else(|| respond(&l, a)))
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

    fn qa_calls(&self) -> Vec<Vec<String>> {
        self.f
            .calls()
            .into_iter()
            .filter(|c| c[0].ends_with("pjp-skills"))
            .collect()
    }

    fn record_json(&self) -> Value {
        let key = super::figures::source_key(&self.source, false);
        let p = self
            .f
            .base()
            .join("state/pjp/hub-panel")
            .join(format!("{key}.json"));
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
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

/// 明示に出すときは、ユーザーが × を付けた節と Q&A・メモの項目を正本からも外してから出す (写しの隣の消す印)。
#[test]
fn a_push_takes_dismissed_sections_and_items_out_of_the_source() {
    let t = T::new(true);
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-2", "b", "y", true), qa_item("qa-1", "a", "x", false)]},
        {"type": "markdown", "id": "now", "title": "いま", "text": "前の話"},
        {"type": "markdown", "id": "r1", "title": "R1", "text": "今の話"}
    ])));
    let dismiss = t.copy().with_file_name("panel.dismiss.json");
    std::fs::create_dir_all(dismiss.parent().unwrap()).unwrap();
    std::fs::write(
        &dismiss,
        json!({"file": "panel.json", "dismissed": [{"id": "now"}, {"id": "qa-1", "section": "qa"}]}).to_string(),
    )
    .unwrap();
    let (code, out, err) = t.mark(&[]);
    assert_eq!((code, err.as_str()), (OK, ""), "{out}");
    assert!(out.contains("× で外した: now・qa/qa-1"), "{out}");
    let source: Value = serde_json::from_str(&std::fs::read_to_string(&t.source).unwrap()).unwrap();
    let ids = |v: &Value| -> Vec<String> {
        v["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(ids(&source), ["qa", "r1"]);
    assert_eq!(
        source["sections"][0]["items"],
        json!([qa_item("qa-2", "b", "y", true)])
    );
    assert_eq!(ids(&t.copy_json())[..2], ["qa", "r1"][..]);

    // 印が無ければ、正本の字を変えない
    std::fs::remove_file(&dismiss).unwrap();
    let before = std::fs::read(&t.source).unwrap();
    let (_, out, _) = t.mark(&[]);
    assert!(!out.contains("× で外した"), "{out}");
    assert_eq!(std::fs::read(&t.source).unwrap(), before);
}

/// 押しただけで送っていない段の answer は、木に × が付いて外れる往復でも知らせる (写しから木が消えると、mod が印を片付けて、もう引けない)。
#[test]
fn a_push_tells_unsent_pressed_steps_before_the_tree_goes() {
    let t = T::new(true);
    t.write_panel(&panel_with(
        json!([{"type": "work", "id": "work", "rows": [{
            "id": "E", "title": "x",
            "steps": [{"label": "確かめ", "state": "active", "answer": "子 E panel -> 確かめた"}]
        }]}]),
    ));
    let pressed = |sent: bool| {
        json!({"pressed": [{"section": "work", "label": "確かめ", "answer": "子 E panel -> 確かめた", "sent": sent}]})
            .to_string()
    };
    let line = "押したが送っていない段: 子 E panel -> 確かめた\n";
    // 送った印は知らせない
    t.write("herdr-app/panel.steps.json", &pressed(true));
    let (code, out, err) = t.mark(&[]);
    assert_eq!((code, err.as_str()), (OK, ""), "{out}");
    assert!(!out.contains("押したが送っていない段"), "{out}");
    // 木が残る往復
    t.write("herdr-app/panel.steps.json", &pressed(false));
    let (_, out, _) = t.mark(&[]);
    assert_eq!(out.matches(line).count(), 1, "{out}");
    // 木に × が付いて外れる往復: 外す前に知らせる
    t.write(
        "herdr-app/panel.dismiss.json",
        r#"{"dismissed": [{"id": "work"}]}"#,
    );
    let (_, out, _) = t.mark(&[]);
    let told = out.find(line).expect(&out);
    assert!(told < out.find("× で外した: work").expect(&out), "{out}");
}

/// 木の材料を引く間に正本が書き換わったら、新しい中身から × を外して出す (先に確かめた中身で上書きしない)。
#[test]
fn a_push_takes_marks_out_of_the_latest_source() {
    let later: Rc<RefCell<Option<(PathBuf, String)>>> = Rc::default();
    let write_later = later.clone();
    // 子の端末を hc に聞いている間に、並べて打った道具がメモを足す
    let t = T::with(true, hub_labels(), move |a| {
        if a[1] == "get"
            && a[2] == "host-a/t13"
            && let Some((path, body)) = write_later.borrow().as_ref()
        {
            std::fs::write(path, body).unwrap();
        }
        None
    });
    let now = json!({"type": "markdown", "id": "now", "title": "いま", "text": "x"});
    t.write_panel(&panel_with(json!([now])));
    t.write(
        "herdr-app/panel.dismiss.json",
        r#"{"dismissed": [{"id": "now"}]}"#,
    );
    let body = panel_with(json!([
        {"type": "memo", "id": "memo", "title": "メモ", "items": [{"id": "memo-1", "label": "保存先"}]},
        now
    ]));
    *later.borrow_mut() = Some((t.source.clone(), body.to_string()));
    t.add_child("live", "host-a/t13", "A 子の作業");
    let (code, out, err) = t.mark(&[]);
    assert_eq!((code, err.as_str()), (OK, ""), "{out}");
    assert!(out.contains("× で外した: now"), "{out}");
    let source: Value = serde_json::from_str(&std::fs::read_to_string(&t.source).unwrap()).unwrap();
    for v in [&source, &t.copy_json()] {
        let text = v["sections"].to_string();
        assert!(text.contains("memo-1") && !text.contains("いま"), "{v}");
    }
}

/// 正本に書き戻せないときは、写しからも外さない (写しから id が消えると mod が × の印を片付け、次に出したときに、外した節が戻る)。
#[cfg(unix)]
#[test]
fn a_push_leaves_dismissed_sections_when_the_source_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;
    let t = T::new(true);
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "title": "いま", "text": "x"}]),
    ));
    t.write(
        "herdr-app/panel.dismiss.json",
        r#"{"dismissed": [{"id": "now"}]}"#,
    );
    let before = std::fs::read(&t.source).unwrap();
    let dir = t.source.parent().unwrap().to_path_buf();
    let mode = |m: u32| {
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
    };
    mode(0o555);
    if std::fs::write(dir.join("probe"), "").is_ok() {
        // root で流すと、書けないフォルダを作れない
        mode(0o755);
        return;
    }
    let (code, out, err) = t.mark(&[]);
    mode(0o755);
    assert_eq!(code, OK, "{out}{err}");
    assert!(err.contains("× の付いた now を正本から外せない"), "{err}");
    assert!(!out.contains("× で外した"), "{out}");
    assert_eq!(std::fs::read(&t.source).unwrap(), before);
    assert_eq!(t.copy_json()["sections"][0]["id"], "now");
}

/// ターンの終わりの出し直しは、× の印だけで正本を書き換えない (外すのは、ハブが次に書いて出すとき)。
#[test]
fn the_stop_hook_never_edits_the_source() {
    let t = T::new(true);
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "title": "いま", "text": "x"}]),
    ));
    assert_eq!(t.mark(&[]).0, OK);
    std::fs::write(
        t.copy().with_file_name("panel.dismiss.json"),
        r#"{"dismissed": [{"id": "now"}]}"#,
    )
    .unwrap();
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "title": "いま", "text": "y"}]),
    ));
    let before = std::fs::read(&t.source).unwrap();
    let (code, _, _) = t.hook_stop();
    assert_eq!(code, OK);
    assert_eq!(std::fs::read(&t.source).unwrap(), before);
    // 出し直しはしている
    assert_eq!(t.copy_json()["sections"][0]["text"], "y");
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

/// Claude Code でない会話も、自分の会話の id のトップに出し、ターンの終わりに同じ先へ出し直す。
#[test]
fn agy_and_codex_conversations_publish_to_their_own_page() {
    const CONV: &str = "0a1b2c3d-1111-2222-3333-444455556666";
    for (env, scratch, input, want_out) in [
        (
            ("CODEX_THREAD_ID", CONV),
            "codex".to_owned(),
            json!({"hook_event_name": "Stop", "session_id": CONV, "turn_id": "turn-1", "stop_hook_active": false}),
            "{}\n",
        ),
        // Antigravity は、env が無くても正本のパスから会話の id が決まる
        (
            ("ANTIGRAVITY_CONVERSATION_ID", ""),
            format!("brain/{CONV}/scratch"),
            json!({"hookEventName": "Stop", "conversationId": CONV, "rootConversationId": CONV}),
            "{\"decision\":\"allow\"}\n",
        ),
    ] {
        let mut t = T::new(false);
        t.f =
            t.f.env("CLAUDE_CODE_SESSION_ID", "")
                .env(env.0, env.1)
                .stdin(input.to_string().as_bytes());
        t.source = scratch
            .split('/')
            .fold(t.f.base().to_path_buf(), |p, c| p.join(c))
            .join("hub-panel")
            .join("panel.json");
        std::fs::create_dir_all(t.source.parent().unwrap()).unwrap();
        let panel =
            |text: &str| panel_with(json!([{"type": "markdown", "id": "now", "text": text}]));
        t.write_panel(&panel("- 1 回目"));
        let (code, out, err) = t.mark(&[]);
        assert_eq!(code, OK, "{out}\n{err}");
        t.write_panel(&panel("- 2 回目"));
        let args = ["hook".to_owned(), "stop".to_owned()];
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(crate::mark::main(&t.f, &args, &mut out, &mut err), OK);
        assert_eq!(
            String::from_utf8_lossy(&out),
            want_out,
            "{}",
            String::from_utf8_lossy(&err)
        );
        let sent: Vec<(String, String)> =
            t.f.calls()
                .iter()
                .filter(|c| c[0].ends_with("cc-pages"))
                .map(|c| {
                    let v: Value = serde_json::from_str(c.last().unwrap()).unwrap();
                    let text = v["sections"][0]["text"].as_str().unwrap().to_owned();
                    (c[3].clone(), text)
                })
                .collect();
        assert_eq!(
            sent,
            [
                (CONV.to_owned(), "- 1 回目".to_owned()),
                (CONV.to_owned(), "- 2 回目".to_owned())
            ]
        );
    }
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

// ---- Q&A 自動同期 (ticket_qa) ----

fn qa_item(id: &str, q: &str, a: &str, open: bool) -> Value {
    json!({"id": id, "q": q, "at": "12/21 10:00", "a": a, "open": open})
}

fn with_qa_responder(
    mod_main: bool,
    labels: Value,
    qa_reply: impl Fn(&[String]) -> Output + 'static,
) -> T {
    let mut t = T::with(mod_main, labels, move |a| {
        let program = a[0].rsplit(['/', '\\']).next().unwrap_or_default();
        (program == "pjp-skills").then(|| qa_reply(a))
    });
    t.f = t.f.with_extras();
    t
}

#[test]
fn ticket_qa_skips_when_no_qa_section_or_empty_items() {
    let mut t = T::new(true);
    t.f = t.f.with_extras();
    t.write_panel(&panel_with(
        json!([{"type": "markdown", "id": "now", "text": "- a"}]),
    ));
    assert_eq!(t.mark(&[]).0, OK);
    assert!(t.qa_calls().is_empty());

    t.write_panel(&panel_with(
        json!([{"type": "qa", "id": "qa", "title": "Q&A", "items": []}]),
    ));
    assert_eq!(t.mark(&[]).0, OK);
    assert!(t.qa_calls().is_empty());
}

#[test]
fn ticket_qa_skips_without_ticket_or_without_extras_shim() {
    // pjp.ticket が無い
    let t = with_qa_responder(true, json!({"pjp.role": "hub"}), |_| ok("ok\n"));
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", true)]}
    ])));
    assert_eq!(t.mark(&[]).0, OK);
    assert!(t.qa_calls().is_empty());

    // pjp-skills が無い (Fake の既定は extras=false)
    let t = T::new(true);
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", true)]}
    ])));
    assert_eq!(t.mark(&[]).0, OK);
    assert!(t.qa_calls().is_empty());
}

#[test]
fn ticket_qa_syncs_on_first_qa_and_skips_unchanged_or_open_only_changes() {
    let mut t = T::new(true);
    t.f = t.f.with_extras();
    t.write("fig/other.svg", "<svg>1</svg>");
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", true)]},
        {"type": "markdown", "id": "now", "text": "- a"},
        {"type": "image", "id": "img", "src": "fig/other.svg"}
    ])));
    let (code, out, err) = t.mark(&[]);
    assert_eq!(code, OK, "{out}\n{err}");
    assert_eq!(t.qa_calls().len(), 1);
    assert_eq!(
        &t.qa_calls()[0][1..],
        ["ticket", "panel-qa", "ABC-1", t.source.to_str().unwrap()]
    );
    // 明示 push の timeout は 45 秒
    let idx =
        t.f.calls()
            .iter()
            .position(|c| c[0].ends_with("pjp-skills"))
            .unwrap();
    assert_eq!(t.f.timeouts()[idx], Some(super::ticket_qa::PUSH_TIMEOUT));
    assert!(
        out.contains("ticket-qa: ABC-1: Q&A 1 件を追記した"),
        "{out}"
    );
    assert_eq!(out.lines().last(), Some(URL), "URL は最終行のまま: {out}");

    // Record に指紋が保存される
    let rec = t.record_json();
    assert_eq!(rec["qaTicket"]["ticket"], "ABC-1");
    assert_eq!(rec["qaTicket"]["at"], "2026-11-16T10:05+09:00");
    assert_eq!(rec["qaTicket"]["fingerprint"].as_str().unwrap().len(), 16);

    // 2 回目の push: open だけの変更・他セクションの変更・他図の描き直しでは呼ばれない
    t.write("fig/other.svg", "<svg>2</svg>");
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", false)]},
        {"type": "markdown", "id": "now", "text": "- b"},
        {"type": "image", "id": "img", "src": "fig/other.svg"}
    ])));
    let (code, out, err) = t.mark(&[]);
    assert_eq!(code, OK, "{out}\n{err}");
    assert_eq!(t.qa_calls().len(), 1, "QA 差分が無いので呼ばない");
    assert!(!out.contains("ticket-qa:"), "{out}");
}

#[test]
fn ticket_qa_resyncs_on_followup_or_qa_mini_figure_change() {
    let mut t = T::new(true);
    t.f = t.f.with_extras();
    t.write("fig/mini-qa.svg", "<svg>v1</svg>");
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [
            qa_item("qa-1", "問い", "- 答え\n  ![ミニ絵](fig/mini-qa.svg)", true)
        ]}
    ])));
    assert_eq!(t.mark(&[]).0, OK);
    assert_eq!(t.qa_calls().len(), 1);

    // 追いの問いを追記すると指紋が変わり再度呼ばれる
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [
            qa_item("qa-1", "問い", "- 答え\n  ![ミニ絵](fig/mini-qa.svg)\n- **追いの問い (12/21 10:10): 続き**\n  - 追記", true)
        ]}
    ])));
    assert_eq!(t.mark(&[]).0, OK);
    assert_eq!(t.qa_calls().len(), 2);

    // ミニ絵を描き直すと指紋が変わり、hook からも再度呼ばれる (timeout は 20 秒)
    t.write("fig/mini-qa.svg", "<svg>v2</svg>");
    let (_, _, err) = t.hook_stop();
    assert!(err.is_empty(), "{err}");
    assert_eq!(t.qa_calls().len(), 3);
    let idx =
        t.f.calls()
            .iter()
            .rposition(|c| c[0].ends_with("pjp-skills"))
            .unwrap();
    assert_eq!(t.f.timeouts()[idx], Some(super::ticket_qa::HOOK_TIMEOUT));
}

#[test]
fn ticket_qa_records_missing_subcommand_and_skips_in_hook() {
    let ok_later = Rc::new(Cell::new(false));
    let flag = ok_later.clone();
    let t = with_qa_responder(
        true,
        json!({"pjp.role": "hub", "pjp.ticket": "ABC-1"}),
        move |_| {
            if flag.get() {
                ok("ABC-1: Q&A 1 件を追記した\n")
            } else {
                fail(
                    2,
                    "pjp ticket: error: argument cmd: invalid choice: 'panel-qa' (choose from 'repo', 'note')",
                )
            }
        },
    );
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", true)]}
    ])));
    // 未対応エラーでも終了コード 0・note を出す・qaSyncMissing を記録
    let (code, out, err) = t.mark(&[]);
    assert_eq!(code, OK, "{out}\n{err}");
    assert!(
        err.contains("note: pjp-skills が ticket panel-qa に未対応"),
        "{err}"
    );
    assert!(t.copy().is_file());
    let rec = t.record_json();
    assert!(rec["qaSyncMissing"].as_str().is_some(), "{rec}");
    assert!(rec.get("qaTicket").is_none(), "{rec}");
    assert_eq!(t.qa_calls().len(), 1);

    // 続く hook_stop では同じバイナリのままなので呼ばない
    let (_, _, err) = t.hook_stop();
    assert!(err.is_empty(), "{err}");
    assert_eq!(t.qa_calls().len(), 1);

    // 明示 push では再試行し、対応版になって成功すれば qaSyncMissing が消えて qaTicket が入る
    ok_later.set(true);
    let (code, out, err) = t.mark(&[]);
    assert_eq!(code, OK, "{out}\n{err}");
    assert_eq!(t.qa_calls().len(), 2);
    let rec = t.record_json();
    assert!(rec.get("qaSyncMissing").is_none(), "{rec}");
    assert_eq!(rec["qaTicket"]["ticket"], "ABC-1");

    // 別のバイナリパス (入れ替え後) に差し替わるとスタンプが変わり、hook からも再試行される
    let ok_v2 = Rc::new(Cell::new(false));
    let flag2 = ok_v2.clone();
    let mut t2 = with_qa_responder(
        true,
        json!({"pjp.role": "hub", "pjp.ticket": "ABC-1"}),
        move |_| {
            if flag2.get() {
                ok("ABC-1: Q&A 1 件を追記した\n")
            } else {
                fail(2, "pjp ticket: unknown subcommand 'panel-qa'")
            }
        },
    );
    let shim_v1 = t2.f.base().join("bin-v1").join("pjp-skills");
    let shim_v2 = t2.f.base().join("bin-v2").join("pjp-skills");
    std::fs::create_dir_all(shim_v1.parent().unwrap()).unwrap();
    std::fs::create_dir_all(shim_v2.parent().unwrap()).unwrap();
    std::fs::write(&shim_v1, "v1").unwrap();
    std::fs::write(&shim_v2, "v2").unwrap();
    t2.f = t2.f.with_extras_shim(shim_v1);
    t2.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", true)]}
    ])));
    assert_eq!(t2.mark(&[]).0, OK);
    assert_eq!(t2.qa_calls().len(), 1);
    // 同じバイナリのままでは hook は打たない
    t2.hook_stop();
    assert_eq!(t2.qa_calls().len(), 1);
    // バイナリが差し替わるとスタンプが変わり hook でも再試行して成功する
    ok_v2.set(true);
    t2.f = t2.f.with_extras_shim(shim_v2);
    t2.hook_stop();
    assert_eq!(t2.qa_calls().len(), 2);
    assert!(t2.record_json().get("qaSyncMissing").is_none());
    assert_eq!(t2.record_json()["qaTicket"]["ticket"], "ABC-1");
}

#[test]
fn ticket_qa_general_error_and_timeout_keep_push_ok_and_retry_next_time() {
    let mode = Rc::new(Cell::new(0u8));
    let m = mode.clone();
    let t = with_qa_responder(
        true,
        json!({"pjp.role": "hub", "pjp.ticket": "ABC-1"}),
        move |_| match m.get() {
            0 => fail(1, "Notion API 502 Bad Gateway"),
            1 => Output {
                code: None,
                stdout: String::new(),
                stderr: String::new(),
                timed_out: true,
            },
            _ => ok("ABC-1: Q&A 1 件を追記した\n"),
        },
    );
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", true)]}
    ])));
    let (code, out, err) = t.mark(&[]);
    assert_eq!(
        code, OK,
        "ticket-qa の失敗で push を落とさない: {out}\n{err}"
    );
    assert!(t.copy().is_file(), "herdr-app の写しは成功している");
    assert!(
        err.contains("!! ticket-qa: Notion API 502 Bad Gateway (次回 push で再送)"),
        "{err}"
    );
    // qaTicket を更新しないので次回 hook / push で自動リトライされる
    let rec = t.record_json();
    assert!(rec.get("qaTicket").is_none(), "{rec}");
    assert!(rec.get("qaSyncMissing").is_none(), "{rec}");
    assert_eq!(t.qa_calls().len(), 1);

    // hook でのタイムアウトも 0 で終わり、stderr に再送メッセージが出る
    mode.set(1);
    let (_, _, err) = t.hook_stop();
    assert!(
        err.contains("!! ticket-qa: 20 秒で返りません (次回 push で再送)"),
        "{err}"
    );
    assert_eq!(t.qa_calls().len(), 2);
    assert!(t.record_json().get("qaTicket").is_none());

    // 回復後の hook_stop で自動リトライ成功
    mode.set(2);
    let (_, _, err) = t.hook_stop();
    assert!(err.is_empty(), "{err}");
    assert_eq!(t.qa_calls().len(), 3);
    assert_eq!(t.record_json()["qaTicket"]["ticket"], "ABC-1");
}

#[test]
fn ticket_qa_never_deletes_when_items_are_dismissed_to_empty() {
    let mut t = T::new(true);
    t.f = t.f.with_extras();
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", true)]}
    ])));
    assert_eq!(t.mark(&[]).0, OK);
    assert_eq!(t.qa_calls().len(), 1);

    // × で消えて items が空になっても pjp-skills は呼ばない
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": []}
    ])));
    assert_eq!(t.mark(&[]).0, OK);
    assert_eq!(t.qa_calls().len(), 1);

    // qa 節ごと消えても pjp-skills は呼ばない
    t.write_panel(&panel_with(json!([
        {"type": "markdown", "id": "now", "text": "- a"}
    ])));
    assert_eq!(t.mark(&[]).0, OK);
    assert_eq!(t.qa_calls().len(), 1);
}

#[test]
fn ticket_qa_still_runs_when_herdr_and_cc_pages_are_both_off() {
    let mut t = with_qa_responder(
        false,
        json!({"pjp.role": "hub", "pjp.ticket": "ABC-1"}),
        |_| ok("ABC-1: Q&A 1 件を追記した\n"),
    );
    t.f = t.f.without("cc-pages");
    t.write_panel(&panel_with(json!([
        {"type": "qa", "id": "qa", "title": "Q&A", "items": [qa_item("qa-1", "問い", "- 答え", true)]}
    ])));
    let (code, out, err) = t.mark(&[]);
    assert_eq!(code, OK, "{out}\n{err}");
    assert_eq!(t.qa_calls().len(), 1);
    assert!(
        out.contains("ticket-qa: ABC-1: Q&A 1 件を追記した"),
        "{out}"
    );
    assert_eq!(t.record_json()["qaTicket"]["ticket"], "ABC-1");
}

#[test]
fn push_injects_mq_auto_into_herdr_copy_without_touching_source() {
    let t = T::new(true);
    let now = t.f.now().unwrap();
    let future = pjp_core::time::Timestamp {
        secs: now.secs + 300,
        nanos: 0,
    };
    let mq_dir =
        t.f.state_dir()
            .unwrap()
            .join("mq")
            .join("repos")
            .join("github.com")
            .join("example")
            .join("demo");
    std::fs::create_dir_all(&mq_dir).unwrap();
    std::fs::write(
        mq_dir.join("view.json"),
        json!({
            "schema": 1,
            "updated_at": crate::mqbox::iso(now),
            "repo": "github.com/example/demo",
            "paused": false,
            "lease": null,
            "pending_merges": [{
                "pr": 5,
                "url": PR5,
                "head": "a".repeat(40),
                "state": "CI 待ち",
                "approved_at": crate::mqbox::iso(now),
                "expires_at": crate::mqbox::iso(future),
                "intent_ids": ["m1"],
                "callers": ["ABC-1 (t8)"]
            }],
            "pending_releases": [],
            "waiting_reason": "CI 待ち",
            "next_eval_at": null
        })
        .to_string(),
    )
    .unwrap();

    let src_panel = json!({
        "version": 1,
        "title": "ABC-1 テスト",
        "sections": [
            {
                "type": "work",
                "id": "work",
                "title": "チケット・進み具合・PR",
                "rows": [
                    {
                        "id": "ABC-1",
                        "who": "ハブ",
                        "children": [
                            {"kind": "pr", "id": "demo#5", "url": PR5, "state": "open"}
                        ]
                    }
                ]
            }
        ]
    });
    t.write_panel(&src_panel);
    let (code, out, err) = t.mark(&[]);
    assert_eq!(code, OK, "{out}\n{err}");

    // herdr-app の写しには type: "mq" の mq-auto が自動注入されている
    let copy = t.copy_json();
    let mq = copy["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["type"] == "mq")
        .expect("mq-auto が写しに差し込まれている");
    assert_eq!(mq["id"], "mq-auto");
    assert_eq!(mq["repos"][0]["repo"], "example/demo");
    assert!(pjp_panel_schema::check(&copy).is_empty());

    // cc-pages には cc-pages 互換の type: "markdown" (id: "mq-auto") が競合なく自動注入されている
    let cc = &t.sent()[0];
    let cc_mq = cc["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "mq-auto")
        .expect("cc-pages にも mq-auto が差し込まれている");
    assert_eq!(cc_mq["type"], "markdown");
    assert!(cc_mq["text"].as_str().unwrap().contains("example/demo"));
    assert!(pjp_panel_schema::check(cc).is_empty());

    // 正本 panel.json は書き換わっていない
    let source_after: Value =
        serde_json::from_str(&std::fs::read_to_string(&t.source).unwrap()).unwrap();
    assert!(
        !source_after["sections"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["type"] == "mq" || s["id"] == "mq-auto")
    );
}
