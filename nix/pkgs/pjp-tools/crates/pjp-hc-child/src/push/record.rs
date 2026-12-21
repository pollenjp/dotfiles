//! 正本ごとの控え (`<pjp の state>/hub-panel/<正本の鍵>.json`): 出し先ごとに最後に出した中身の指紋 (hook が、変わっていない出し先に
//! 出し直さない)・`panel` の無い cc-pages や `panel-qa` の無い pjp-skills の印・Q&A の最後に同期成功した指紋・正本の木に出た子と PR の
//! 鍵 (`seen`。外した行を道具が足し直さない) を持つ。
//!
//! 形: `{"file": "<正本>", "herdr": {"fingerprint", "at"}, "ccPages": {"fingerprint", "at", "session"}, "ccPagesMissing": "<印>",
//! "qaTicket": {"fingerprint", "at", "ticket"}, "qaSyncMissing": "<印>", "seen": ["child:A", "pr:owner/repo#12", …]}`。
//! 読めない・無い控えは空とみる (出し直しが 1 回増えるだけ)。

use std::collections::BTreeSet;
use std::path::PathBuf;

use pjp_core::text::{decode_text, write_atomic};
use pjp_core::{Error, Result};
use serde_json::{Map, Value, json};

use crate::hc::Runner;

/// 控え 1 つ。
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Record {
    v: Map<String, Value>,
}

impl Record {
    pub fn path(r: &dyn Runner, key: &str) -> Result<PathBuf> {
        Ok(r.state_dir()?.join("hub-panel").join(format!("{key}.json")))
    }

    pub fn load(r: &dyn Runner, key: &str) -> Self {
        let v = Self::path(r, key)
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_str::<Value>(&decode_text(&b)).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        Self { v }
    }

    pub fn save(&self, r: &dyn Runner, key: &str) -> Result<()> {
        let p = Self::path(r, key)?;
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| Error::io(format!("{} を作れません", dir.display()), &e))?;
        }
        write_atomic(&p, &format!("{:#}\n", Value::Object(self.v.clone())))
    }

    pub fn set_file(&mut self, file: &str) {
        self.v.insert("file".to_owned(), json!(file));
    }

    /// 出し先 `target` (`herdr`・`ccPages`) に最後に出した中身の指紋 (cc-pages は session も)。
    pub fn fingerprint(&self, target: &str) -> Option<(&str, Option<&str>)> {
        let t = self.v.get(target)?;
        Some((t["fingerprint"].as_str()?, t["session"].as_str()))
    }

    pub fn set_sent(&mut self, target: &str, fingerprint: &str, at: &str, session: Option<&str>) {
        let mut t = json!({"fingerprint": fingerprint, "at": at});
        if let Some(s) = session {
            t["session"] = json!(s);
        }
        self.v.insert(target.to_owned(), t);
    }

    pub fn cc_pages_missing(&self) -> Option<&str> {
        self.v.get("ccPagesMissing").and_then(Value::as_str)
    }

    pub fn set_cc_pages_missing(&mut self, stamp: Option<&str>) {
        match stamp {
            Some(s) => {
                self.v.insert("ccPagesMissing".to_owned(), json!(s));
            }
            None => {
                self.v.remove("ccPagesMissing");
            }
        }
    }

    /// 最後に Q&A 同期に成功した指紋とチケット ID。
    pub fn qa_ticket(&self) -> Option<(&str, &str)> {
        let t = self.v.get("qaTicket")?;
        Some((t["fingerprint"].as_str()?, t["ticket"].as_str()?))
    }

    pub fn set_qa_ticket(&mut self, fingerprint: &str, at: &str, ticket: &str) {
        self.v.insert(
            "qaTicket".to_owned(),
            json!({"fingerprint": fingerprint, "at": at, "ticket": ticket}),
        );
    }

    pub fn qa_sync_missing(&self) -> Option<&str> {
        self.v.get("qaSyncMissing").and_then(Value::as_str)
    }

    pub fn set_qa_sync_missing(&mut self, stamp: Option<&str>) {
        match stamp {
            Some(s) => {
                self.v.insert("qaSyncMissing".to_owned(), json!(s));
            }
            None => {
                self.v.remove("qaSyncMissing");
            }
        }
    }

    pub fn seen(&self) -> BTreeSet<String> {
        self.v
            .get("seen")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    }

    pub fn set_seen(&mut self, seen: &BTreeSet<String>) {
        self.v.insert(
            "seen".to_owned(),
            Value::Array(seen.iter().map(|s| json!(s)).collect()),
        );
    }
}
