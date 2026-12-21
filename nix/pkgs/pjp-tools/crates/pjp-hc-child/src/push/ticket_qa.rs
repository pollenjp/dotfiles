//! panel の Q&A 節 (`type == "qa"`) の差分を、private な足し分 (`pjp-skills ticket panel-qa <TICKET_ID> <panel.json>`) へ
//! 自動追記する出し先 (dotfiles-private の spec `2026-12-21-panel-qa-push-sync-design.md`)。
//!
//! - 追記専用: panel 上で × により項目が消えて空になっても、削除の呼び出しは一切行わない
//! - 疎結合・後方互換: `pjp-skills` が無いときは何もせず、古い `pjp-skills` が `panel-qa` を知らないときは [`Synced::Missing`] を返して
//!   バイナリの印を控え、入れ替わるまで hook からは打ち直さない (`ccpages` と同じ形)
//! - 失敗しても herdr-app の写しや push 全体の終了コードを失敗にしない (`Record` の `qaTicket` を更新せず、次回の push・hook で再送する)

use std::path::Path;
use std::time::Duration;

use pjp_core::process::Cmd;
use pjp_core::{Error, Result};
use serde_json::{Value, json};

use super::figures;
use crate::hc::Runner;

/// 明示 push (`pjp hub panel push`・`pjp mark panel`) の待ち。
pub const PUSH_TIMEOUT: Duration = Duration::from_secs(45);
/// Stop の hook (`pjp mark hook stop`) の待ち (hook を過度に待たせない)。
pub const HOOK_TIMEOUT: Duration = Duration::from_secs(20);

/// `pjp-skills ticket panel-qa` を打った結果。
#[derive(Debug, PartialEq, Eq)]
pub enum Synced {
    /// 同期に成功した (標準出力の要約行。空なら既定の文)。
    Ok(String),
    /// 古い `pjp-skills` が `ticket panel-qa` に未対応。わけの文。
    Missing(String),
}

/// 正本に `type == "qa"` の節があり、`items` が 1 件以上あるか。
pub fn has_items(panel: &Value) -> bool {
    panel
        .get("sections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s["type"].as_str() == Some("qa"))
        .any(|s| s["items"].as_array().is_some_and(|items| !items.is_empty()))
}

/// Q&A 節だけの指紋 (全 `type == "qa"` 節の項目から `open` を除いた JSON と、Q&A 回答内のミニ絵図ファイルの指紋)。
pub fn fingerprint(panel: &Value, figs: &[figures::Figure]) -> String {
    let qa_sections: Vec<Value> = panel
        .get("sections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s["type"].as_str() == Some("qa"))
        .cloned()
        .collect();
    let qa_refs = pjp_panel_schema::figures::refs(&json!({ "sections": qa_sections }));
    let qa_figs: Vec<figures::Figure> = qa_refs
        .iter()
        .filter_map(|r| figs.iter().find(|f| &f.reference == r).cloned())
        .collect();
    let items: Vec<Value> = qa_sections
        .into_iter()
        .filter_map(|s| s.get("items").and_then(Value::as_array).cloned())
        .flatten()
        .map(|mut item| {
            if let Some(m) = item.as_object_mut() {
                m.remove("open");
            }
            item
        })
        .collect();
    let text = format!("{}\n{}", Value::Array(items), figures::digest(&qa_figs));
    figures::hex(figures::fnv64(text.as_bytes()))
}

/// `pjp-skills ticket panel-qa` の失敗のうち、サブコマンドが無い (古い `pjp-skills`) ものか。
fn lacks_panel_qa(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("invalid choice")
        || lower.contains("unknown subcommand")
        || lower.contains("unrecognized subcommand")
        || stderr.contains("不明なサブコマンド")
        || stderr.contains("知らないサブコマンド")
        || stderr.contains("知らないコマンド")
        || (stderr.contains("panel-qa")
            && (stderr.contains("未対応") || lower.contains("unsupported")))
}

/// `pjp-skills ticket panel-qa <ticket> <source>` を打つ。
pub fn sync(
    r: &dyn Runner,
    shim: &Path,
    ticket: &str,
    source: &Path,
    timeout: Duration,
) -> Result<Synced> {
    let source_str = source.to_string_lossy();
    let cmd = Cmd::new(shim)
        .args(["ticket", "panel-qa", ticket, source_str.as_ref()])
        .timeout(timeout);
    let o = r
        .run(&cmd)
        .map_err(|e| Error::failure(format!("pjp-skills を打てません: {e}")))?;
    if o.timed_out {
        return Err(Error::failure(format!(
            "{} 秒で返りません",
            timeout.as_secs()
        )));
    }
    if o.success() {
        let summary = o
            .stdout
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("同期した")
            .to_owned();
        return Ok(Synced::Ok(summary));
    }
    if lacks_panel_qa(&o.stderr) {
        return Ok(Synced::Missing(
            "pjp-skills が ticket panel-qa に未対応 (古い pjp-skills)".to_owned(),
        ));
    }
    let why = o
        .stderr
        .lines()
        .chain(o.stdout.lines())
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            format!(
                "終了コード {}",
                o.code.map_or("?".to_owned(), |c| c.to_string())
            )
        });
    Err(Error::failure(why))
}
