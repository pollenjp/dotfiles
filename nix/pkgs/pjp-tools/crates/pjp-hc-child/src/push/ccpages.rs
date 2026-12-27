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

/// session id は控えのファイルの名前と cc-pages の引数になるので、英数字と `-` だけを受ける (cc-pages の `--session` は `_` も断る)。
pub fn valid_session(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// 会話の session id (cc-pages の会話のトップ `/s/<id>/` を決める)。上から順に、初めにあるものを使う:
///
/// 1. `given` (`--session`)
/// 2. `CLAUDE_CODE_SESSION_ID` (Claude Code)
/// 3. `CODEX_THREAD_ID` (Codex CLI。会話の id で、subagent の外では hook の入力の `session_id` と同じ値)
/// 4. 正本 `source` のパスの `brain/<会話の id>/scratch/` ([`brain_conversation`]。Antigravity)
/// 5. `ANTIGRAVITY_CONVERSATION_ID` (Antigravity。subagent の中では subagent の id なので、正本の持ち主が分かる 4. を先に見る)
/// 6. Orca の会話だけ、端末か worktree から作る鍵 ([`crate::orca::fallback_sessions`])
///
/// 2.〜5. は、その会話の hook の入力の id と同じ値になる (`pjp mark hook stop` が、同じ id で控えを引き、同じ会話のトップに出し直す)。
/// どれも無ければ None。`--session` と env の値に使えない字があれば Err。
pub fn session_id(
    r: &dyn Runner,
    given: Option<&str>,
    source: Option<&Path>,
) -> Result<Option<String>> {
    let found = given
        .map(str::to_owned)
        .or_else(|| r.env("CLAUDE_CODE_SESSION_ID"))
        .or_else(|| r.env("CODEX_THREAD_ID"))
        .or_else(|| source.and_then(brain_conversation))
        .or_else(|| r.env("ANTIGRAVITY_CONVERSATION_ID"))
        .or_else(|| crate::orca::fallback_sessions(r).into_iter().next());
    match found {
        Some(id) if !valid_session(&id) => Err(Error::config(format!(
            "session id に使えない字がある (英数字と - だけ): {id}"
        ))),
        other => Ok(other),
    }
}

/// Antigravity が会話ごとに作る dir の中のパス (`…/brain/<会話の id>/scratch/…`) なら、その会話の id。`brain` より上は見ない (CLI と
/// アプリで置き場が違う)。Windows のパスも、どの OS でも同じに読む。
fn brain_conversation(source: &Path) -> Option<String> {
    let text = source.to_string_lossy();
    let parts: Vec<&str> = text.split(['/', '\\']).collect();
    parts
        .windows(3)
        .rfind(|w| w[0] == "brain" && w[2] == "scratch" && valid_session(w[1]))
        .map(|w| w[1].to_owned())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Fake, ok};

    const UUID: &str = "0a1b2c3d-1111-2222-3333-444455556666";

    fn fake(env: &[(&str, &str)]) -> Fake {
        env.iter()
            .fold(Fake::new(|_| ok("")), |f, (k, v)| f.env(k, v))
    }

    fn id(f: &Fake, given: Option<&str>, source: Option<&str>) -> Option<String> {
        session_id(f, given, source.map(Path::new)).unwrap()
    }

    #[test]
    fn session_id_takes_the_first_source_that_has_one() {
        let brain =
            format!("/home/u/.gemini/antigravity-cli/brain/{UUID}/scratch/hub-panel/panel.json");
        let brain = Some(brain.as_str());
        // 全部ある会話から、先のものを 1 つずつ外していく
        let env = [
            ("CLAUDE_CODE_SESSION_ID", "claude-1"),
            ("CODEX_THREAD_ID", "codex-1"),
            ("ANTIGRAVITY_CONVERSATION_ID", "agy-1"),
            ("ORCA_WORKTREE_ID", "r0::/w/hub"),
            ("ORCA_TERMINAL_HANDLE", "term_a1"),
        ];
        assert_eq!(
            id(&fake(&env), Some("given-1"), brain).as_deref(),
            Some("given-1")
        );
        assert_eq!(id(&fake(&env), None, brain).as_deref(), Some("claude-1"));
        assert_eq!(
            id(&fake(&env[1..]), None, brain).as_deref(),
            Some("codex-1")
        );
        assert_eq!(id(&fake(&env[2..]), None, brain).as_deref(), Some(UUID));
        assert_eq!(
            id(&fake(&env[2..]), None, Some("/s/panel.json")).as_deref(),
            Some("agy-1")
        );
        assert_eq!(
            id(&fake(&env[3..]), None, None).as_deref(),
            Some("orca-term-a1")
        );
        assert_eq!(id(&fake(&[]), None, Some("/s/panel.json")), None);
    }

    /// Orca の端末から立てた hc の端末には Orca の env が残るが、Orca の会話ではない (Orca の端末の鍵で出すと、その端末の会話の panel を
    /// 書き換える)
    #[test]
    fn orca_keys_are_only_for_orca_conversations() {
        let orca = [
            ("ORCA_WORKTREE_ID", "r0::/w/hub"),
            ("ORCA_TERMINAL_HANDLE", "term_a1"),
        ];
        assert_eq!(
            id(&fake(&orca), None, None).as_deref(),
            Some("orca-term-a1")
        );
        assert_eq!(
            id(&fake(&orca).env("HC_TERMINAL_ID", "t1"), None, None),
            None
        );
    }

    #[test]
    fn brain_conversation_reads_unix_and_windows_paths() {
        for (path, want) in [
            (
                format!(
                    "/home/u/.gemini/antigravity-cli/brain/{UUID}/scratch/hub-panel/panel.json"
                ),
                Some(UUID),
            ),
            (
                format!(
                    r"C:\Users\u\.gemini\antigravity-cli\brain\{UUID}\scratch\hub-panel\panel.json"
                ),
                Some(UUID),
            ),
            (
                format!("C:/Users/u/.gemini/antigravity/brain/{UUID}/scratch/panel.json"),
                Some(UUID),
            ),
            // 会話の dir の外・scratch の外・id に使えない字
            (format!("/home/u/brain/{UUID}/panel.json"), None),
            ("/home/u/brain/scratch/panel.json".to_owned(), None),
            ("/home/u/brain/my notes/scratch/panel.json".to_owned(), None),
            ("/tmp/scratch/hub-panel/panel.json".to_owned(), None),
        ] {
            assert_eq!(
                brain_conversation(Path::new(&path)).as_deref(),
                want,
                "{path}"
            );
        }
    }

    #[test]
    fn session_ids_are_what_cc_pages_accepts() {
        for good in ["sess-1", UUID] {
            assert!(valid_session(good), "{good}");
        }
        // cc-pages は英数字と - だけを受ける (`_` も断る)
        for bad in ["", "a_b", "../x", "a b", "日本"] {
            assert!(!valid_session(bad), "{bad:?}");
            if !bad.is_empty() {
                assert!(session_id(&fake(&[]), Some(bad), None).is_err(), "{bad:?}");
            }
        }
    }
}
