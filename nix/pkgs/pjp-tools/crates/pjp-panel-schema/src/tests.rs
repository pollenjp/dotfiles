//! 欄の検査の試験。見本 (`tests/cases.json`) は mod の試験 (`win/herdr-app/pjp-hub-panel.test.mjs`) も読み、同じ行を出すかを見る。
//! skill の雛形 (`nix/files/claude/skills/pjp-hc-hub/assets/panel/sections.json`) が誤りも警告も出さないことも見る (雛形を写した
//! panel.json で、hook がハブを止めないように)。

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::*;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{} を読めない: {e}", path.display()))
}

fn lines(problems: &[Problem]) -> Vec<String> {
    problems.iter().map(ToString::to_string).collect()
}

#[test]
fn schema_is_json_with_known_refs() {
    let s: Value = serde_json::from_str(SCHEMA).unwrap();
    let objects = s["objects"].as_object().unwrap();
    assert!(objects.contains_key(s["root"].as_str().unwrap()));
    // of が指す名前は、形の名前か型の名前
    let prims = ["string", "number", "boolean"];
    let mut fields: Vec<(&String, &Value)> = Vec::new();
    for o in objects.values() {
        fields.extend(o["fields"].as_object().unwrap());
        if let Some(vs) = o["variants"].as_object() {
            for v in vs.values() {
                fields.extend(v.as_object().unwrap());
            }
        }
    }
    for (k, f) in fields {
        for t in f["type"].as_str().unwrap().split('|') {
            assert!(
                ["string", "number", "boolean", "array", "object"].contains(&t),
                "{k}: 知らない型 {t}"
            );
        }
        if let Some(of) = f["of"].as_str() {
            assert!(
                objects.contains_key(of) || of.split('|').all(|t| prims.contains(&t)),
                "{k}: of {of} が無い"
            );
        }
    }
}

#[test]
fn cases_match() {
    let v: Value = serde_json::from_str(&read(&crate_dir().join("tests/cases.json"))).unwrap();
    for case in v["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let want: Vec<String> = case["want"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(lines(&check(&case["panel"])), want, "{name}");
    }
}

#[test]
fn template_sections_are_clean() {
    let path =
        crate_dir().join("../../../../files/claude/skills/pjp-hc-hub/assets/panel/sections.json");
    let got = check_text(&read(&path));
    assert!(got.is_empty(), "雛形に: {:#?}", lines(&got));
}

#[test]
fn unreadable_json_is_one_error() {
    let got = check_text("{\"sections\": [\n");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].level, Level::Error);
    assert!(
        got[0]
            .to_string()
            .starts_with("誤り (全体): JSON として読めない: "),
        "{}",
        got[0]
    );
}
