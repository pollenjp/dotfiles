//! Orca の会話 (`ORCA_WORKTREE_ID` があり `HC_TERMINAL_ID` が無い。Orca の端末の中) の `pjp mark`・`pjp child`。
//! hc の label・端末の代わりに、Orca の CLI (`orca`) で worktree の名前・コメント・状態と、子の worktree・mail を扱う。
//!
//! Orca の CLI の約束 (`--json` の答えは `{ok, result}` の包み。断ったときも stdout に `{ok: false, error: {code, message}}` を出して
//! 終了コード 1): Windows では `orca.exe` を打つ (`orca.cmd` は `orchestration send`・`reply` を断る)。

use std::path::{Path, PathBuf};
use std::time::Duration;

use pjp_core::process::Cmd;
use pjp_core::text::sha256_hex;
use pjp_core::{Error, Result, paths};
use serde_json::Value;

use crate::hc::Runner;

pub mod child;
pub mod mark;
pub mod panel;
pub mod rm;

#[cfg(test)]
mod tests;

/// Orca の CLI を待つ長さ (worktree を作る・agent を起こすので長め)。
const ORCA_TIMEOUT: Duration = Duration::from_secs(120);

/// Orca の端末の中か。`HC_TERMINAL_ID` があれば hc の会話 (herdr-app) なので false。
pub fn active(r: &dyn Runner) -> bool {
    r.env("HC_TERMINAL_ID").is_none() && r.env("ORCA_WORKTREE_ID").is_some()
}

/// Orca の端末の handle の env (`term_<UUID>` など。無い端末もある)。
pub(crate) const HANDLE_ENV: &str = "ORCA_TERMINAL_HANDLE";

/// 会話の id を渡さない agent の会話で、session id の代わりに使う鍵 (使う順)。Orca の会話でなければ空。
///
/// 1. 端末の handle から `orca-<handle>` (session id に使えない字は `-` にする。handle の `_` もそう)
/// 2. worktree の id (`<repoId>::<path>`) から `orca-wt-<SHA-256 の頭 16 桁>`
///
/// 同じ端末の hook も同じ env を持つので、同じ鍵になる。
pub(crate) fn fallback_sessions(r: &dyn Runner) -> Vec<String> {
    if !active(r) {
        return Vec::new();
    }
    let handle = r.env(HANDLE_ENV).map(|h| {
        let id: String = h
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        format!("orca-{id}")
    });
    let worktree = r
        .env("ORCA_WORKTREE_ID")
        .map(|w| format!("orca-wt-{}", &sha256_hex(w.as_bytes())[..16]));
    handle
        .into_iter()
        .chain(worktree)
        .filter(|id| crate::push::ccpages::valid_session(id))
        .collect()
}

/// Orca の CLI。
pub struct Orca<'a> {
    r: &'a dyn Runner,
    bin: PathBuf,
}

impl<'a> Orca<'a> {
    pub fn new(r: &'a dyn Runner) -> Result<Self> {
        // Windows は orca.exe を先に探す (PATH の探しは orca.cmd に当たりうる)
        let found = if r.windows() {
            r.which("orca.exe").or_else(|| r.which("orca"))
        } else {
            r.which("orca")
        };
        let bin = found.ok_or_else(|| {
            Error::config(
                "orca が PATH にありません (Orca の端末の中で打つ。Orca が PATH の頭に置く)",
            )
        })?;
        Ok(Self { r, bin })
    }

    /// `orca <args> --json` を打ち、答えの `result` を返す。断られた・落ちたら Err。
    pub fn json(&self, args: &[&str]) -> Result<Value> {
        let shown = format!("orca {}", args.join(" "));
        let out = self
            .r
            .run(
                &Cmd::new(&self.bin)
                    .args(args)
                    .arg("--json")
                    .timeout(ORCA_TIMEOUT),
            )
            .map_err(|e| Error::failure(format!("{shown} を打てません: {e}")))?;
        if out.timed_out {
            return Err(Error::failure(format!(
                "{shown} が {} 秒で返りません",
                ORCA_TIMEOUT.as_secs()
            )));
        }
        match json_in(&out.stdout) {
            Some(v) if v["ok"] == Value::Bool(true) && out.success() => Ok(v["result"].clone()),
            Some(v) if v["ok"] == Value::Bool(false) => Err(Error::failure(format!(
                "{shown} が断った ({}: {})",
                v["error"]["code"].as_str().unwrap_or("?"),
                first_line(v["error"]["message"].as_str().unwrap_or_default())
            ))),
            _ if !out.success() => Err(Error::failure(format!(
                "{shown} が落ちました: {}",
                first_line(&out.stderr)
            ))),
            _ => Err(Error::failure(format!(
                "{shown} の出力を JSON として読めません"
            ))),
        }
    }

    /// この会話の worktree (`orca worktree current`)。
    pub fn current(&self) -> Result<Value> {
        Ok(self.json(&["worktree", "current"])?["worktree"].clone())
    }

    /// 登録した worktree のうち、path が `dir` と同じもの (Windows の `C:/…` と `C:\…`・大文字小文字の違いを見ない)。
    pub fn worktree_at(&self, dir: &str) -> Result<Option<Value>> {
        let win = self.r.windows();
        let want = paths::normalize_for_compare(dir, win);
        let want = want.trim_end_matches('/');
        let list = self.json(&["worktree", "list"])?;
        Ok(list["worktrees"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|w| {
                w["path"].as_str().is_some_and(|p| {
                    paths::normalize_for_compare(p, win).trim_end_matches('/') == want
                })
            })
            .cloned())
    }

    /// `orca worktree set --worktree <selector> <extra…>`。
    pub fn set(&self, selector: &str, environment: Option<&str>, extra: &[&str]) -> Result<Value> {
        let mut args = vec!["worktree", "set", "--worktree", selector];
        if let Some(e) = environment {
            args.extend(["--environment", e]);
        }
        args.extend(extra);
        self.json(&args)
    }
}

/// stdout の JSON (頭と末尾にほかの行があっても、最初の `{` から最後の `}` までを読む)。
fn json_in(stdout: &str) -> Option<Value> {
    let text = stdout.trim();
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        return Some(v);
    }
    let (start, end) = (text.find('{')?, text.rfind('}')?);
    serde_json::from_str(text.get(start..=end)?).ok()
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or_default().trim()
}

/// 文字列の欄 (空は無いとみる)。
pub(crate) fn text<'v>(v: &'v Value, key: &str) -> Option<&'v str> {
    v[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

/// 絶対パスにする (相対なら cwd から)。
fn absolute(r: &dyn Runner, path: &str) -> Result<PathBuf> {
    let p = Path::new(path);
    Ok(if p.is_absolute() {
        p.to_path_buf()
    } else {
        r.cwd()?.join(p)
    })
}
