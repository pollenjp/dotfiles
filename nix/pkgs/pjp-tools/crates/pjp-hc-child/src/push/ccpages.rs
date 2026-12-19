//! cc-pages の会話のトップ (`/s/<session_id>/`) に panel を出す・消す (`cc-pages panel --session <id> --stdin --base-dir <dir>`・
//! `--clear`)。cc-pages が無い・`panel` のサブコマンドが無い (古い cc-pages) ときは、出さずに [`Published::Missing`] を返す。

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use pjp_core::process::Cmd;
use pjp_core::{Error, Result};
use serde_json::Value;

use crate::hc::Runner;

/// cc-pages を待つ長さ (Stop の hook の中でも打つので短め)。
pub const TIMEOUT: Duration = Duration::from_secs(20);

/// `cc-pages panel` を打った結果。
#[derive(Debug, PartialEq, Eq)]
pub enum Published {
    /// 出した (消した)。会話のトップの URL (cc-pages の標準出力の最後の行。空なら None)。
    Url(Option<String>),
    /// cc-pages が無い・`panel` のサブコマンドが無い。わけの文。
    Missing(String),
}

/// cc-pages の実行ファイル (Windows は `cc-pages.exe` を先に探す)。
pub fn bin(r: &dyn Runner) -> Option<PathBuf> {
    if r.windows() {
        r.which("cc-pages.exe").or_else(|| r.which("cc-pages"))
    } else {
        r.which("cc-pages")
    }
}

/// cc-pages の実行ファイルの印 (パスと更新の時刻)。入れ替わったら別の値になる (`panel` の無い cc-pages を控えて、入れ替わるまで打たない)。
pub fn binary_stamp(bin: &Path) -> String {
    let secs = std::fs::metadata(bin)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    format!("{}@{secs}", bin.display())
}

/// session id は控えのファイルの名前と cc-pages の引数になるので、英数字・`-`・`_` だけを受ける。
pub fn valid_session(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// 会話の session id: `--session` → `CLAUDE_CODE_SESSION_ID`。どちらも無ければ None。使えない字があれば Err。
pub fn session_id(r: &dyn Runner, given: Option<&str>) -> Result<Option<String>> {
    let Some(id) = given
        .map(str::to_owned)
        .or_else(|| r.env("CLAUDE_CODE_SESSION_ID"))
    else {
        return Ok(None);
    };
    if valid_session(&id) {
        Ok(Some(id))
    } else {
        Err(Error::config(format!(
            "session id に使えない字がある: {id}"
        )))
    }
}

/// `cc-pages panel` の失敗のうち、サブコマンドが無い (古い cc-pages) ものか。
fn lacks_panel(stderr: &str) -> bool {
    stderr.contains("不明なサブコマンド") || stderr.contains("unknown subcommand")
}

fn run(r: &dyn Runner, args: &[&str], stdin: Option<Vec<u8>>) -> Result<Published> {
    let Some(bin) = bin(r) else {
        return Ok(Published::Missing("cc-pages が PATH に無い".to_owned()));
    };
    let mut cmd = Cmd::new(&bin).args(args).timeout(TIMEOUT);
    if let Some(data) = stdin {
        cmd = cmd.stdin_bytes(data);
    }
    let shown = format!("cc-pages {}", args.join(" "));
    let o = r
        .run(&cmd)
        .map_err(|e| Error::failure(format!("{shown} を打てません: {e}")))?;
    if o.timed_out {
        return Err(Error::failure(format!(
            "{shown} が {} 秒で返りません",
            TIMEOUT.as_secs()
        )));
    }
    if o.success() {
        let url = o
            .stdout
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .map(str::to_owned);
        return Ok(Published::Url(url));
    }
    if lacks_panel(&o.stderr) {
        return Ok(Published::Missing(
            "cc-pages に panel のサブコマンドが無い (古い cc-pages)".to_owned(),
        ));
    }
    let why = o
        .stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("理由の出力なし")
        .to_owned();
    Err(Error::failure(format!("{shown} が落ちた: {why}")))
}

/// panel を出す (全部を置き換える)。図の相対パスは `base` から cc-pages が読む。
pub fn publish(r: &dyn Runner, session: &str, panel: &Value, base: &Path) -> Result<Published> {
    let base = base.to_string_lossy();
    run(
        r,
        &[
            "panel",
            "--session",
            session,
            "--stdin",
            "--base-dir",
            &base,
        ],
        Some(format!("{panel:#}\n").into_bytes()),
    )
}

/// panel を消す。
pub fn clear(r: &dyn Runner, session: &str) -> Result<Published> {
    run(r, &["panel", "--session", session, "--clear"], None)
}
