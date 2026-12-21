//! `pjp hub panel push --scratchpad DIR`: panel の正本 (`DIR/hub-panel/panel.json`) を、herdr-app の panel の写しと cc-pages に出す。
//!
//! 出す道具の本体は crate `pjp-hc-child` の `push` (`pjp mark panel '<正本>'`)。木の材料 (子の控え・届いた PR の控え・Orca の CLI) が
//! そちらにあり、`pjp-hub` の exe (hook の guard と同じ) に `pjp-hc-child` への依存を足さないため、同じディレクトリの `pjp-mark` を打つ
//! (入口 `pjp` が `pjp-<道具>` を起こすのと同じ置き方。Linux は home-manager の package、Windows は runner の手順 pjp-tools が同じ
//! ディレクトリに置く)。`pjp-mark` が無い・古い (`--no-label` を知らない) と、出せずに終了コード 1 (出力にわけ)。

use std::path::{Path, PathBuf};
use std::time::Duration;

use pjp_core::process::{self, Cmd};
use pjp_core::{Error, exit};

use crate::git::Git;
use crate::panel::{Files, Runner, check_scratchpad};

/// `pjp mark panel` を待つ長さ (子の PR の状態を gh で引くことがある)。
const WAIT: Duration = Duration::from_secs(180);

/// `pjp hub panel push` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushOptions {
    pub scratchpad: PathBuf,
}

/// この exe と同じディレクトリの `pjp-<tool>` (拡張子は OS の形)。env `PJP_<TOOL>_EXE` (空でない) があれば、そのパス (結合の試験が偽の
/// 道具を渡す。`PJP_NOW` と同じく試験のための口)。
pub fn sibling(tool: &str) -> PathBuf {
    if let Some(p) =
        std::env::var_os(format!("PJP_{}_EXE", tool.to_ascii_uppercase())).filter(|v| !v.is_empty())
    {
        return PathBuf::from(p);
    }
    let here = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("pjp-hub"));
    here.with_file_name(format!("pjp-{tool}{}", std::env::consts::EXE_SUFFIX))
}

/// 正本を出すコマンド (`pjp-mark panel '<正本>'`)。`label` が false なら `--no-label` を足す (open が打つ形。label は open がまとめの
/// ペインを開けた後に付ける)。
pub fn push_cmd(exe: &Path, source: &Path, label: bool) -> Cmd {
    let cmd = Cmd::new(exe).arg("panel").arg(source);
    if label { cmd } else { cmd.arg("--no-label") }
}

/// `pjp hub panel push` を打つ (`pjp-mark` に置き換わる。戻るのは起こせなかった・引数の誤りのときだけ)。終了コード。
pub fn run_push(opts: &PushOptions) -> u8 {
    let result = (|| {
        let scratchpad = check_scratchpad(Git::find().as_ref(), &opts.scratchpad)?;
        let files = Files::at(&scratchpad);
        if !files.panel.is_file() {
            return Err(Error::config(format!(
                "panel の正本 {} が無い (先に pjp hub panel open --scratchpad '{}' で開くか、正本を書く)",
                files.panel.display(),
                scratchpad.display()
            )));
        }
        let exe = sibling("mark");
        if !exe.is_file() {
            return Err(Error::config(format!(
                "{} が無い (pjp-hub と同じディレクトリに pjp-mark を置く。Linux は home-manager の pjp-tools、Windows は dotfiles の runner の手順 pjp-tools が置く)",
                exe.display()
            )));
        }
        match process::exec_replace(&push_cmd(&exe, &files.panel, true)) {
            Ok(never) => match never {},
            Err(e) => Err(e),
        }
    })();
    exit::report("pjp hub panel push", result, &mut std::io::stderr())
}

/// open が正本を出した結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pushed {
    /// `pjp mark panel` の終了コード (起こせなかったら None)。
    pub code: Option<i32>,
    /// 出力の行 (標準出力と標準エラー。出す道具の行のまま)。
    pub lines: Vec<String>,
    /// cc-pages の会話のトップの URL (標準出力の最後の行が http で始まるとき)。
    pub url: Option<String>,
}

/// open が正本を出す (`pjp-mark panel '<正本>' --no-label` を打って待つ。label は open が付ける)。
pub fn push(r: &dyn Runner, source: &Path) -> Pushed {
    let cmd = push_cmd(&r.sibling("mark"), source, false).timeout(WAIT);
    match r.run(&cmd) {
        Ok(o) => {
            let url = o
                .stdout
                .lines()
                .map(str::trim)
                .rfind(|l| !l.is_empty())
                .filter(|l| l.starts_with("http://") || l.starts_with("https://"))
                .map(str::to_owned);
            let lines = o
                .stdout
                .lines()
                .chain(o.stderr.lines())
                .map(str::trim_end)
                .filter(|l| !l.trim().is_empty() && Some(l.trim()) != url.as_deref())
                .map(str::to_owned)
                .collect();
            Pushed {
                code: if o.timed_out { None } else { o.code },
                lines,
                url,
            }
        }
        Err(e) => Pushed {
            code: None,
            lines: vec![format!("pjp mark panel を打てない: {e}")],
            url: None,
        },
    }
}

impl Pushed {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

/// 出した結果を出力に書く (道具の行は 2 つ下げる)。
pub fn report(p: &Pushed, out: &mut dyn std::io::Write) {
    let head = if p.ok() {
        "正本を出した (pjp mark panel)"
    } else {
        "!!  正本を出せなかった所がある (pjp mark panel)"
    };
    let _ = writeln!(out, "{head}:");
    for l in &p.lines {
        let _ = writeln!(out, "    {l}");
    }
    if let Some(u) = &p.url {
        let _ = writeln!(out, "  会話のトップ (cc-pages): {u}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_runs_pjp_mark_panel_with_the_source() {
        let args = |label| -> Vec<String> {
            let c = push_cmd(
                Path::new("/bin/pjp-mark"),
                Path::new("/s/hub-panel/panel.json"),
                label,
            );
            assert_eq!(c.program(), "/bin/pjp-mark");
            c.get_args()
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(args(true), ["panel", "/s/hub-panel/panel.json"]);
        assert_eq!(
            args(false),
            ["panel", "/s/hub-panel/panel.json", "--no-label"]
        );
        // 打つ先 (pjp-mark) が受ける flag と同じ字
        assert_eq!(args(false)[2], pjp_hc_child::push::NO_LABEL);
        assert!(
            sibling("mark")
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("pjp-mark")
        );
    }

    #[test]
    fn the_copy_sits_next_to_the_source() {
        let files = Files::at(Path::new("/s"));
        assert_eq!(files.app, pjp_core::herdr::panel_copy_of(&files.panel));
    }
}
