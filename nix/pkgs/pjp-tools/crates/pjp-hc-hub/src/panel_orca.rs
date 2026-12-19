//! `pjp hub panel open` の Orca の形 (Orca の会話。`HC_TERMINAL_ID` が無く `ORCA_WORKTREE_ID` がある): 正本を出し (無ければ初めの中身を
//! 書く)、cc-pages の会話のトップ (`/s/<session id>/`) を Orca の内部ブラウザのタブで端末の右に開いて控える。前は skill の手
//! (Write → `pjp mark panel` → `orca tab create`) でしていたこと。
//!
//! - 初めの正本: title は Orca の worktree の名前 (`orca worktree current`)、節は無し (進み具合の木は、正本を出す道具が Orca の worktree から
//!   引いて足す)
//! - タブ: 控え `<scratchpad>/hub-panel-tab.json` (`{"page": "<browserPageId>", "url": "<URL>"}`) が無ければ
//!   `orca tab create --url <URL> --split right --json` で開いて控える。控えがあれば開かない (ユーザーが閉じたタブを開き直さない。
//!   `orca tab list` にあれば「開いている」、無ければ「閉じた」と出す)
//! - cc-pages へ出せない (cc-pages が無い・session id が無い) なら、タブを開かずに「panel は使わない」と出す (終了コード 0)

use std::io::Write;
use std::path::{Path, PathBuf};

use pjp_core::text::decode_text;
use pjp_core::{Result, exit};
use serde_json::{Value, json};

use crate::panel::{Files, Runner};
use crate::panel_push;

/// scratchpad の下の、Orca のタブの控え (panel のフォルダの外)。
pub const TAB_FILE: &str = "hub-panel-tab.json";

/// Orca の CLI の実行ファイル (Windows は `orca.exe` を先に探す。`orca.cmd` は一部のコマンドを断る)。
fn orca_bin(r: &dyn Runner) -> Option<PathBuf> {
    if r.windows() {
        r.which("orca.exe").or_else(|| r.which("orca"))
    } else {
        r.which("orca")
    }
}

/// `orca <args> --json` の `result`。
fn orca(r: &dyn Runner, bin: &Path, args: &[&str]) -> std::result::Result<Value, String> {
    let mut all: Vec<&str> = args.to_vec();
    all.push("--json");
    crate::hello::orca_json(r, bin, &all)
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_str(&decode_text(&bytes)).ok()
}

/// 初めの正本 (無いときだけ書く)。書いたら true。
fn ensure_source(r: &dyn Runner, files: &Files, bin: Option<&Path>, dry_run: bool) -> Result<bool> {
    if files.panel.exists() {
        return Ok(false);
    }
    if dry_run {
        return Ok(true);
    }
    let title = bin
        .and_then(|b| orca(r, b, &["worktree", "current"]).ok())
        .and_then(|v| {
            v["worktree"]["displayName"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "ハブ".to_owned());
    let t = r.now()?.to_jst();
    let v = json!({
        "version": 1,
        "title": title,
        "updated": format!("{:02}/{:02} {:02}:{:02}", t.month, t.day, t.hour, t.minute),
        "sections": [],
    });
    let mut text = serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string());
    text.push('\n');
    pjp_core::text::write_atomic(&files.panel, &text)?;
    Ok(true)
}

/// 開く。終了コード。
pub fn open(r: &dyn Runner, files: &Files, dry_run: bool, out: &mut dyn Write) -> Result<u8> {
    let bin = orca_bin(r);
    let tab_file = files.scratchpad.join(TAB_FILE);
    let dry = if dry_run { "(--dry-run) " } else { "" };
    if ensure_source(r, files, bin.as_deref(), dry_run)? {
        let _ = writeln!(
            out,
            "{dry}正本 {} に初めの中身を書いた (title は Orca の worktree の名前。進み具合の木は出す道具が足す)",
            files.panel.display()
        );
    }
    if dry_run {
        let _ = writeln!(
            out,
            "(--dry-run) 正本を出す: {} panel '{}' (cc-pages)",
            r.sibling("mark").display(),
            files.panel.display()
        );
        let what = if tab_file.is_file() {
            "控えがあるので開かない"
        } else {
            "orca tab create --url <URL> --split right --json で開いて控える"
        };
        let _ = writeln!(out, "(--dry-run) タブ: {what}");
        return Ok(exit::OK);
    }
    let pushed = panel_push::push(r, &files.panel);
    panel_push::report(&pushed, out);
    let Some(url) = pushed.url.clone() else {
        if pushed.ok() {
            let _ = writeln!(
                out,
                "panel は使わない: cc-pages に出せない (上の note の行)。返答の文だけで進める"
            );
            return Ok(exit::OK);
        }
        let _ = writeln!(
            out,
            "!!  正本を出せない (上の行)。直して pjp hub panel open --scratchpad '{}' を打ち直す",
            files.scratchpad.display()
        );
        return Ok(exit::FAILURE);
    };
    match read_json(&tab_file).and_then(|v| v["page"].as_str().map(str::to_owned)) {
        Some(page) => {
            let live = bin
                .as_deref()
                .map(|b| orca(r, b, &["tab", "list"]).map(|v| v.to_string().contains(&page)));
            let line = match live {
                Some(Ok(true)) => format!("タブはもう開いている (page {page})。開かない"),
                Some(Ok(false)) => format!(
                    "前に開いたタブ (page {page}) はもう無い (ユーザーが閉じた)。開き直さない。返答で URL を渡す"
                ),
                Some(Err(e)) => format!("タブを確かめられない ({e})。開かない"),
                None => "orca が PATH に無いので、タブを確かめられない。開かない".to_owned(),
            };
            let _ = writeln!(out, "{line}");
        }
        None => match bin.as_deref() {
            None => {
                let _ = writeln!(
                    out,
                    "!!  orca が PATH に無いので、タブを開けない。返答に URL を書いてユーザーに開いてもらう"
                );
            }
            Some(b) => match orca(r, b, &["tab", "create", "--url", &url, "--split", "right"]) {
                Ok(v) => {
                    let page = v["browserPageId"].as_str().unwrap_or_default().to_owned();
                    let rec = json!({"page": page, "url": url});
                    pjp_core::text::write_atomic(&tab_file, &format!("{rec:#}\n"))?;
                    let _ = writeln!(
                        out,
                        "タブを開いた (page {page}。控え {})",
                        tab_file.display()
                    );
                }
                Err(e) => {
                    let _ = writeln!(
                        out,
                        "!!  タブを開けない ({e})。返答に URL を書いてユーザーに開いてもらう"
                    );
                }
            },
        },
    }
    let _ = writeln!(out, "返答の 1 行目に書く: panel: {url}");
    Ok(if pushed.ok() { exit::OK } else { exit::FAILURE })
}
