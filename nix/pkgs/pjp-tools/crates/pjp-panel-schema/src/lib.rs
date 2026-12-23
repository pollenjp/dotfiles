//! ハブの panel (herdr-app の mod `pjp-hub-panel`) が読む panel.json の欄の決まり (`panel.schema.json`) と、それに照らす検査。
//!
//! 欄の決まりの正はこの crate の `panel.schema.json` (形はファイルの頭の `$comment`)。`pjp hub panel check` (pjp-hc-hub) と
//! `pjp mark hook stop` (pjp-hc-child) がこの crate を読み、mod は写し (`win/herdr-app/mods/pjp-hub-panel/panel-schema.js`) を読む。
//! mod の検査 (`panel-check.js`) と同じ行を同じ順に出す (両方の試験が `tests/cases.json` を読んで確かめる)。
//!
//! - 誤り: 要る欄が無い・型が違う・知らない type の節 (知らない kind の mark も)。mod がその節や項目を出せない・中身が空になる
//! - 警告: 決まりに無い欄 (mod が読まずに捨てる欄)。mod が後で欄を足したとき、古い道具で止まらないように誤りにしない
//! - null の欄は無いとみる (要る欄なら「要る欄が無い」)
//! - path は欄の場所: 欄は `.` でつなぎ、配列の要素は `[<id>]` (id が空でない字のオブジェクト) か `[<何番目 (0 から)>]`。全体は `(全体)`
//!
//! 図の参照 (image の節の src とミニ絵の行) を引く・書き換えるのは [`figures`] (mod が図を読む所と同じ所を、同じ決まりで見る)。mod のペインが
//! 書いた印 (消す印・段を押した印) を正本に当てるのは [`marks`]。

use std::sync::OnceLock;

use serde_json::{Map, Value};

/// 欄の決まり (`panel.schema.json` の中身)。
pub const SCHEMA: &str = include_str!("../panel.schema.json");

/// 誤りか警告か。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// 誤り (`pjp hub panel check` は終了コード 1)。
    Error,
    /// 警告 (終了コードは 0 のまま)。
    Warning,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "誤り",
            Self::Warning => "警告",
        }
    }
}

/// 見つけたもの 1 つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub level: Level,
    /// 欄の場所 (全体は空の字)。
    pub path: String,
    pub msg: String,
}

impl std::fmt::Display for Problem {
    /// 1 行の字 (`誤り sections[memo].items[m1].label: 要る欄が無い`)。mod の `problemLine` と同じ形。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = if self.path.is_empty() {
            "(全体)"
        } else {
            &self.path
        };
        write!(f, "{} {path}: {}", self.level.as_str(), self.msg)
    }
}

fn schema() -> &'static Value {
    static S: OnceLock<Value> = OnceLock::new();
    S.get_or_init(|| {
        serde_json::from_str(SCHEMA).expect("panel.schema.json は JSON (試験で確かめる)")
    })
}

/// panel.json の中身 (字) を確かめる。JSON として読めなければ、そのわけを誤り 1 つにして返す。
pub fn check_text(text: &str) -> Vec<Problem> {
    match serde_json::from_str::<Value>(text) {
        Ok(v) => check(&v),
        Err(e) => vec![Problem {
            level: Level::Error,
            path: String::new(),
            msg: format!("JSON として読めない: {e}"),
        }],
    }
}

/// 読んだ panel.json を確かめ、見つけた順に返す。
pub fn check(panel: &Value) -> Vec<Problem> {
    check_with(schema(), panel)
}

/// 決まりを渡して確かめる (試験で、決まりの形そのものを試すため)。
pub fn check_with(schema: &Value, panel: &Value) -> Vec<Problem> {
    let mut c = Checker {
        objects: schema["objects"].as_object().cloned().unwrap_or_default(),
        out: Vec::new(),
    };
    let root = schema["root"].as_str().unwrap_or("panel").to_owned();
    c.walk(&root, panel, "");
    c.out
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn elem_label(el: &Value, i: usize) -> String {
    match el.get("id").and_then(Value::as_str).map(str::trim) {
        Some(id) if el.is_object() && !id.is_empty() => id.to_owned(),
        _ => i.to_string(),
    }
}

/// `"string|number"` を `["string", "number"]` に。
fn types_of(s: &str) -> Vec<&str> {
    s.split('|').collect()
}

struct Checker {
    objects: Map<String, Value>,
    out: Vec<Problem>,
}

impl Checker {
    fn push(&mut self, level: Level, path: String, msg: String) {
        self.out.push(Problem { level, path, msg });
    }

    fn walk(&mut self, name: &str, v: &Value, path: &str) {
        let spec = self.objects.get(name).cloned().unwrap_or(Value::Null);
        let Value::Object(obj) = v else {
            self.push(
                Level::Error,
                path.to_owned(),
                format!("型が違う (object のはず。今は {})", type_name(v)),
            );
            return;
        };
        let mut fields = spec["fields"].as_object().cloned().unwrap_or_default();
        if let Some(tag) = spec["tag"].as_str() {
            let tp = join(path, tag);
            let tv = match obj.get(tag) {
                None | Some(Value::Null) => {
                    self.push(Level::Error, tp, "要る欄が無い".to_owned());
                    return;
                }
                Some(Value::String(s)) => s,
                Some(other) => {
                    self.push(
                        Level::Error,
                        tp,
                        format!("型が違う (string のはず。今は {})", type_name(other)),
                    );
                    return;
                }
            };
            let variants = spec["variants"].as_object().cloned().unwrap_or_default();
            let Some(extra) = variants.get(tv.as_str()).and_then(Value::as_object) else {
                let names = variants.keys().map(String::as_str).collect::<Vec<_>>();
                self.push(
                    Level::Error,
                    tp,
                    format!(
                        "知らない {tag} {} ({tag} は {})",
                        Value::String(tv.clone()),
                        names.join("・")
                    ),
                );
                return;
            };
            for (k, f) in extra {
                fields.insert(k.clone(), f.clone());
            }
        }
        for (k, f) in &fields {
            if f["required"].as_bool() == Some(true) && obj.get(k).is_none_or(Value::is_null) {
                self.push(Level::Error, join(path, k), "要る欄が無い".to_owned());
            }
        }
        let label = spec["name"].as_str().unwrap_or(name).to_owned();
        for (k, x) in obj {
            match fields.get(k) {
                None => {
                    let names = fields.keys().map(String::as_str).collect::<Vec<_>>();
                    self.push(
                        Level::Warning,
                        join(path, k),
                        format!("知らない欄 ({label}の欄は {})", names.join("・")),
                    );
                }
                Some(_) if x.is_null() => {}
                Some(f) => self.value(f, x, &join(path, k)),
            }
        }
    }

    fn value(&mut self, spec: &Value, v: &Value, path: &str) {
        let types = types_of(spec["type"].as_str().unwrap_or_default());
        let got = type_name(v);
        if !types.contains(&got) {
            self.push(
                Level::Error,
                path.to_owned(),
                format!("型が違う ({} のはず。今は {got})", types.join(" か ")),
            );
            return;
        }
        let (Value::Array(items), Some(of)) = (v, spec["of"].as_str()) else {
            return;
        };
        for (i, el) in items.iter().enumerate() {
            let p = format!("{path}[{}]", elem_label(el, i));
            if self.objects.contains_key(of) {
                self.walk(of, el, &p);
            } else {
                let want = types_of(of);
                if !want.contains(&type_name(el)) {
                    self.push(
                        Level::Error,
                        p,
                        format!(
                            "型が違う ({} のはず。今は {})",
                            want.join(" か "),
                            type_name(el)
                        ),
                    );
                }
            }
        }
    }
}

pub mod figures;
pub mod marks;

#[cfg(test)]
mod tests;
