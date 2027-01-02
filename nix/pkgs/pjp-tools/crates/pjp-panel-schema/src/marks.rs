//! mod のペインが書いた印 (消す印 `panel.dismiss.json`・段を押した印 `panel.steps.json`) を、正本 (ハブの会話が書く panel.json) に当てる。
//!
//! - 消す印 ([`remove_dismissed`]): 印の id の節と、Q&A・メモの節の印の id の項目を外す (メモの節は `children` も再帰的にたどり、親が当たれば子ごと外す)。id は大文字小文字を区別し、id の無い節と項目は残す
//! - 段を押した印 ([`pending`]): 送っていない (`sent` が true でない) 印のうち、正本の、印の `section` と同じ id の木 (type `work`) に
//!   `label` と answer の同じ段があるものの answer。answer の無い merge の段は、mod と同じ決まりで作って比べる ([`step_answer`]。mod の
//!   `merge-step.js` の `mergeAnswer`。両方の試験が `tests/merge-answer.json` を読む)。選択肢の段の印 (`choices` を持ち、送れるまで
//!   `answer` が空) は当たらない

use serde_json::Value;

/// 消す印の id の並び (`{"dismissed": [{"id": …}]}`)。
pub fn dismissed_ids(marks: &Value) -> Vec<String> {
    marks["dismissed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `panel` から消す印の id の節と項目を外し、外したもの (節は `<id>`、項目は `<節の id>/<項目の id>`) を返す。
/// メモの節 (`memo`) は `children` も再帰的にたどり、親メモの id が当たれば配下の `children` ごと外し、子の id が当たればその子だけを外す。
pub fn remove_dismissed(panel: &mut Value, ids: &[String]) -> Vec<String> {
    let mut removed = Vec::new();
    let Some(sections) = panel["sections"].as_array_mut() else {
        return removed;
    };
    sections.retain(|s| match hit_id(s, ids) {
        Some(id) => {
            removed.push(id);
            false
        }
        None => true,
    });
    for s in sections {
        let Some(kind) = s["type"].as_str().filter(|t| matches!(*t, "qa" | "memo")) else {
            continue;
        };
        let name = s["id"].as_str().unwrap_or_default().to_owned();
        let recursive = kind == "memo";
        let Some(items) = s["items"].as_array_mut() else {
            continue;
        };
        remove_dismissed_items(items, &name, ids, recursive, &mut removed);
    }
    removed
}

fn hit_id(v: &Value, ids: &[String]) -> Option<String> {
    v["id"]
        .as_str()
        .filter(|id| ids.iter().any(|d| d == id))
        .map(str::to_owned)
}

fn remove_dismissed_items(
    items: &mut Vec<Value>,
    section_name: &str,
    ids: &[String],
    recursive: bool,
    removed: &mut Vec<String>,
) {
    items.retain_mut(|it| {
        if let Some(id) = hit_id(it, ids) {
            removed.push(format!("{section_name}/{id}"));
            return false;
        }
        if recursive
            && let Some(children) = it
                .as_object_mut()
                .and_then(|o| o.get_mut("children"))
                .and_then(Value::as_array_mut)
        {
            remove_dismissed_items(children, section_name, ids, true, removed);
        }
        true
    });
}

/// 字にした値 (null は空の字、数は数の字。mod の `strOf`)。
fn str_of(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// answer に入れない制御文字 (改行・NEL・行と段の区切り)。
fn is_break(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{1f}' | '\u{7f}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// PR の id に入れない字 (制御文字と、ハブが PowerShell の字に写すときに困る引用符・`` ` ``・`$`)。
fn is_bad_id_char(c: char) -> bool {
    is_break(c) || matches!(c, '\'' | '"' | '`' | '$' | '\u{2018}'..='\u{201e}')
}

/// 行そのものと、その下 (深さを問わず) の open の PR の id (木の順・重なりなし)。
fn open_pr_ids(row: &Value, ids: &mut Vec<String>) {
    let word = |key: &str| str_of(&row[key]).trim().to_lowercase();
    if word("kind") == "pr" && word("state") == "open" {
        let id = str_of(&row["id"]).trim().to_owned();
        if !id.is_empty() && !id.contains(is_bad_id_char) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    for child in row["children"].as_array().into_iter().flatten() {
        open_pr_ids(child, ids);
    }
}

/// 押して送れる 1 行の字 (空白だけでなく、改行と制御文字を含まない。mod の `answerOf`)。
fn sendable(v: &Value) -> Option<&str> {
    v.as_str()
        .filter(|s| !s.trim().is_empty() && !s.contains(is_break))
}

/// 段を押して送れる answer (無ければ None)。押せる選択肢 (`choices`) のある段は、mod と同じく answer を見ず、作りもしない。
pub fn step_answer(row: &Value, step: &Value) -> Option<String> {
    let choice = |c: &Value| sendable(&c["label"]).is_some() && sendable(&c["answer"]).is_some();
    if step["choices"].as_array().into_iter().flatten().any(choice) {
        return None;
    }
    if let Some(a) = sendable(&step["answer"]) {
        return Some(a.to_owned());
    }
    if str_of(&step["label"]).trim().to_lowercase() != "merge" || step["state"] != "active" {
        return None;
    }
    let mut ids = Vec::new();
    open_pr_ids(row, &mut ids);
    (!ids.is_empty()).then(|| format!("{} -> merge して", ids.join("・")))
}

/// 送っていない押した印のうち、`panel` (正本) に今もある段の answer (印の順・重なりなし)。
///
/// 段の answer は `panel` の木から作って比べ、当たらなければ `shown` (ペインに出ている写し) の木からも作って比べる。道具は写しにだけ PR の行を
/// 足すことがあり、mod は写しの PR から merge の answer を作るため。写しで当たった印は、`panel` の同じ id の行に、同じ answer になる段 (押せるままの
/// 同じ label の段) があるときだけ数える。
pub fn pending(panel: &Value, shown: Option<&Value>, marks: &Value) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for mark in marks["pressed"].as_array().into_iter().flatten() {
        let (Some(section), Some(answer)) = (mark["section"].as_str(), mark["answer"].as_str())
        else {
            continue;
        };
        if mark["sent"] == true || found.iter().any(|a| a == answer) {
            continue;
        }
        let label = str_of(&mark["label"]);
        // 段の並び `steps` に、行 `row` の下の PR で作った answer が印と同じになる段があるか
        let hit = |row: &Value, steps: &Value| {
            steps.as_array().into_iter().flatten().any(|st| {
                str_of(&st["label"]) == label && step_answer(row, st).as_deref() == Some(answer)
            })
        };
        let in_source = any_work_row(panel, section, &|r| hit(r, &r["steps"]));
        let on_the_panel = || {
            shown.is_some_and(|s| {
                any_work_row(s, section, &|r| {
                    let id = str_of(&r["id"]);
                    hit(r, &r["steps"])
                        && !id.is_empty()
                        && any_work_row(panel, section, &|src| {
                            str_of(&src["id"]) == id && hit(r, &src["steps"])
                        })
                })
            })
        };
        if in_source || on_the_panel() {
            found.push(answer.to_owned());
        }
    }
    found
}

/// id が `section` の木 (type `work`。id の無い節は空の字とみる) の行のどれかが `f` に当たるか。
fn any_work_row(panel: &Value, section: &str, f: &dyn Fn(&Value) -> bool) -> bool {
    panel["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["type"] == "work" && s["id"].as_str().unwrap_or_default() == section)
        .any(|s| any_row(&s["rows"], f))
}

/// 行の並び `rows` と、その下 (深さを問わず) の行のどれかが `f` に当たるか。
fn any_row(rows: &Value, f: &dyn Fn(&Value) -> bool) -> bool {
    rows.as_array()
        .into_iter()
        .flatten()
        .any(|r| f(r) || any_row(&r["children"], f))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn merge_answers_match_the_mod() {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/merge-answer.json"),
        )
        .unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let cases = v["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for c in cases {
            assert_eq!(
                step_answer(&c["row"], &c["step"]).as_deref(),
                c["want"].as_str(),
                "{}",
                c["name"]
            );
        }
    }

    #[test]
    fn a_written_answer_wins_and_must_be_one_line() {
        let row = json!({"children": [{"kind": "pr", "id": "dotfiles#1", "state": "open"}]});
        let ans = |a: Value| {
            step_answer(
                &row,
                &json!({"label": "merge", "state": "active", "answer": a}),
            )
        };
        assert_eq!(
            ans(json!("E だけ -> merge して")).as_deref(),
            Some("E だけ -> merge して")
        );
        // 改行のある answer は mod が押せる札にしないので、merge の段は PR から作る
        assert_eq!(
            ans(json!("a\nb")).as_deref(),
            Some("dotfiles#1 -> merge して")
        );
        assert_eq!(
            step_answer(
                &json!({}),
                &json!({"label": "確かめ", "state": "todo", "answer": "E x -> 確かめた"})
            )
            .as_deref(),
            Some("E x -> 確かめた")
        );
    }

    /// 選択肢のある段は、mod が answer を見ず、merge の answer も作らない (選んで送れた answer は端末に届く)。
    #[test]
    fn a_step_with_choices_has_no_answer() {
        let row = json!({"children": [{"kind": "pr", "id": "dotfiles#1", "state": "open"}]});
        let ans = |label: &str, choices: Value| {
            step_answer(
                &row,
                &json!({"label": label, "state": "active", "answer": "E x -> 確かめた", "choices": choices}),
            )
        };
        let choices = json!([{"label": "a", "answer": "x -> a"}]);
        assert_eq!(ans("確かめ", choices.clone()), None);
        assert_eq!(ans("merge", choices), None);
        // 押せる選択肢が 1 つも無い choices は、無いものとみる
        for c in [
            json!([]),
            json!("a"),
            json!([null, {"label": " ", "answer": "x"}, {"label": "a", "answer": "x\ny"}]),
        ] {
            assert_eq!(ans("確かめ", c).as_deref(), Some("E x -> 確かめた"));
        }
    }

    #[test]
    fn dismissed_sections_and_items_go() {
        let ids = dismissed_ids(
            &json!({"dismissed": [{"id": "now"}, {"id": "qa-1", "section": "qa"}, {"title": "x"}, {"id": 3}]}),
        );
        assert_eq!(ids, ["now", "qa-1"]);
        let mut panel = json!({"title": "t", "sections": [
            {"type": "qa", "id": "qa", "items": [{"id": "qa-1", "q": "a"}, {"id": "QA-1", "q": "b"}, {"q": "id なし"}]},
            {"type": "markdown", "id": "now", "text": "x"},
            {"type": "markdown", "title": "id なし", "text": "y"},
            {"type": "memo", "id": "memo", "items": null},
            {"type": "work", "id": "work", "rows": [{"id": "qa-1"}]}
        ]});
        assert_eq!(remove_dismissed(&mut panel, &ids), ["now", "qa/qa-1"]);
        assert_eq!(
            panel,
            json!({"title": "t", "sections": [
                {"type": "qa", "id": "qa", "items": [{"id": "QA-1", "q": "b"}, {"q": "id なし"}]},
                {"type": "markdown", "title": "id なし", "text": "y"},
                {"type": "memo", "id": "memo", "items": null},
                {"type": "work", "id": "work", "rows": [{"id": "qa-1"}]}
            ]})
        );
        assert!(remove_dismissed(&mut panel, &ids).is_empty());
    }

    #[test]
    fn dismissed_nested_memo_items_remove_subtree_or_single_child() {
        let mut panel = json!({"title": "t", "sections": [
            {"type": "memo", "id": "memo", "items": [
                {
                    "id": "m-parent",
                    "label": "手順 A",
                    "children": [
                        {"id": "m-c1", "label": "1", "value": "cmd1"},
                        {"id": "m-c2", "label": "2", "value": "cmd2"}
                    ]
                },
                {
                    "id": "m-keep",
                    "label": "手順 B",
                    "children": [
                        {"id": "m-drop", "label": "消す子", "value": "cmd3"},
                        {
                            "id": "m-sub",
                            "label": "小グループ",
                            "children": [
                                {"id": "m-grand-drop", "label": "消す孫", "value": "cmd4"},
                                {"id": "m-grand-keep", "label": "残す孫", "value": "cmd5"}
                            ]
                        }
                    ]
                }
            ]}
        ]});
        let ids = vec![
            "m-parent".to_owned(),
            "m-c1".to_owned(),
            "m-drop".to_owned(),
            "m-grand-drop".to_owned(),
        ];
        assert_eq!(
            remove_dismissed(&mut panel, &ids),
            ["memo/m-parent", "memo/m-drop", "memo/m-grand-drop"]
        );
        assert_eq!(
            panel,
            json!({"title": "t", "sections": [
                {"type": "memo", "id": "memo", "items": [
                    {
                        "id": "m-keep",
                        "label": "手順 B",
                        "children": [
                            {
                                "id": "m-sub",
                                "label": "小グループ",
                                "children": [
                                    {"id": "m-grand-keep", "label": "残す孫", "value": "cmd5"}
                                ]
                            }
                        ]
                    }
                ]}
            ]})
        );
        assert!(remove_dismissed(&mut panel, &ids).is_empty());
    }

    #[test]
    fn pending_marks_match_the_current_tree() {
        let panel = json!({"sections": [{"type": "work", "id": "work", "rows": [{"title": "h", "children": [
            {"id": "E", "steps": [{"label": "確かめ", "state": "active", "answer": "E x -> 確かめた"}, {"label": "merge", "state": "active"}],
             "children": [{"kind": "pr", "id": "dotfiles#1", "state": "open"}]},
            {"id": "F", "steps": [{"label": "当てる", "state": "active", "choices": [{"label": "all", "answer": "/pjp-all"}]}]}
        ]}]}]});
        let mark = |section: &str, label: &str, answer: &str, sent: Value| json!({"section": section, "label": label, "answer": answer, "sent": sent});
        let marks = json!({"pressed": [
            mark("work", "確かめ", "E x -> 確かめた", json!(true)),
            mark("work", "確かめ", "E x -> 確かめた", json!(false)),
            mark("work", "確かめ", "E x -> 確かめた", Value::Null),
            mark("work", "確かめ", "E 前の -> 確かめた", json!(false)),
            mark("Work", "確かめ", "E x -> 確かめた", json!(false)),
            mark("work", "merge", "dotfiles#1 -> merge して", json!(false)),
            mark("work", "当てる", "", json!(false)),
            mark("work", "当てる", "/pjp-all", json!(false))
        ]});
        assert_eq!(
            pending(&panel, None, &marks),
            ["E x -> 確かめた", "dotfiles#1 -> merge して"]
        );
        assert!(pending(&panel, None, &json!({})).is_empty());
    }

    /// 道具が写しにだけ足した PR も、mod は merge の answer に入れる。写しの木で当たれば、正本の同じ行の段が押せるままのときだけ拾う。
    #[test]
    fn pending_marks_match_the_tree_shown_on_the_panel() {
        let tree = |steps: Value, prs: &[&str]| {
            let prs: Vec<Value> = prs
                .iter()
                .map(|id| json!({"kind": "pr", "id": id, "state": "open"}))
                .collect();
            json!({"sections": [{"type": "work", "id": "work", "rows": [{"title": "h", "children": [
                {"id": "E", "steps": steps, "children": prs}
            ]}]}]})
        };
        let wait = json!([{"label": "merge", "state": "active"}]);
        let shown = tree(wait.clone(), &["demo#12", "demo#13"]);
        let marks = json!({"pressed": [
            {"section": "work", "row": "E", "label": "merge", "answer": "demo#12・demo#13 -> merge して", "sent": false}
        ]});
        let found = |source: &Value| pending(source, Some(&shown), &marks);
        assert_eq!(
            found(&tree(wait, &["demo#12"])),
            ["demo#12・demo#13 -> merge して"]
        );
        for steps in [
            json!([{"label": "merge", "state": "done"}]),
            json!([{"label": "merge", "state": "active", "answer": "E だけ -> merge して"}]),
            json!([{"label": "PR", "state": "active"}]),
        ] {
            assert!(found(&tree(steps, &["demo#12"])).is_empty());
        }
    }

    /// id の無い木で押した印は、section が空の字になる (mod の書き方)。
    #[test]
    fn pending_marks_of_a_tree_without_an_id_are_found() {
        let panel = json!({"sections": [{"type": "work", "rows": [
            {"id": "E", "steps": [{"label": "確かめ", "state": "active", "answer": "E x -> 確かめた"}]}
        ]}]});
        let marks = json!({"pressed": [{"section": "", "row": "E", "label": "確かめ", "answer": "E x -> 確かめた", "sent": false}]});
        assert_eq!(pending(&panel, None, &marks), ["E x -> 確かめた"]);
    }
}
