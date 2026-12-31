//! `pjp child rm-worktree`: 今の Orca の worktree を、確かめてから消す。Orca の Quick Commands (`tab.openQuickCommandsMenu` を
//! dotfiles の `win/orca/keybindings.json` が Ctrl+Q にする) から打つ前提で、Quick Commands が作る新しい terminal のタブで動く。
//!
//! なぜこの形か (Orca 1.4.288 で確かめた):
//!
//! - `orca worktree rm` は、消す worktree の端末から打つと CLI が `caller_terminal_in_target_workspace` で断る (消す前に worktree の
//!   端末と agent を全部止めるので、打った端末が答えを出す前に止まる)。そこで同じ repo の main の worktree に `orca terminal create`
//!   で端末を作り、そこで `orca worktree rm` を打たせる。消すとこのタブも Orca が止める。落ちたら、その端末に答えが残る
//!   (`--focus` で見せ、成功したときだけ閉じる。Windows の `pwsh.exe` では `&&` の右辺に言語キーワード `exit` を直接置くと
//!   コマンド未認識エラーになるため `; if ($?) { exit }` を使い、non-Windows は `&& exit` を使う)
//! - Orca の Delete の小窓と違って中身を並べる画面が無いので、消すと失われるもの (未 commit の変更・git に無いファイル) があれば
//!   消さずに止める (Orca の画面の Delete で確かめて消す)。対象と止める端末を確認してから空 Enter で進み、1 文字以上の入力や
//!   EOF (stdin が閉じたとき) では消さずに止める
//! - `--delete-branch` は Orca の Delete と同じく、merge 済みと確かめられた branch だけを消す (ほかは残す)。どの remote にも無い
//!   commit は branch に残るので、知らせるだけ
//! - main の worktree・folder の workspace・このマシンの外 (SSH・WSL の host) の worktree は扱わない (Orca の画面で消す)

use std::io::Write;

use pjp_core::process::Cmd;
use pjp_core::{Error, Result, exit};
use serde_json::Value;

use super::{Orca, text};
use crate::args::{self, Spec};
use crate::hc::Runner;

pub const USAGE: &str = "\
pjp child rm-worktree [--dry-run] — 今の Orca の worktree を確かめてから消す (Orca の端末の中で。Quick Commands から打つ)

今のフォルダの Orca の worktree の表示名・path・branch と、止める端末を出し、何も打たずに Enter (空 Enter) のときだけ消す (1 文字以上打って Enter・EOF・Ctrl+C は止める)。消すのは同じ repo の
main の worktree に作る端末 (orca worktree rm --delete-branch。merge 済みと確かめられた branch だけを消す)。消すとこの端末も止まる。
未 commit の変更・git に無いファイルがあれば消さない (Orca の画面の Delete で確かめて消す)。main の worktree・folder の workspace・
このマシンの外の host の worktree も扱わない。
--dry-run は確かめと打つコマンドを出し、聞かずに終える。
";

/// git の答えを並べる行の上限 (多ければ数だけ足す)。
const SHOW_FILES: usize = 10;

/// `pjp child rm-worktree <args…>`。
pub fn run(r: &dyn Runner, args: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = args::parse(
        args,
        &Spec {
            flags: &["--dry-run"],
            values: &[],
        },
    )?;
    if p.help() {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    }
    if let Some(extra) = p.positionals.first() {
        return Err(Error::config(format!(
            "位置引数は取りません: {extra} (消すのは今のフォルダの worktree。pjp child rm-worktree --help)"
        )));
    }
    if !super::active(r) {
        return Err(Error::config(
            "pjp child rm-worktree は Orca の端末の中で打つ (ORCA_WORKTREE_ID が無い。herdr-app では Ctrl+Q の小窓で消す)",
        ));
    }
    let orca = Orca::new(r)?;
    let wt = orca.current()?;
    let target = Target::from(&wt)?;

    let _ = writeln!(out, "消す worktree: {}", target.name);
    let _ = writeln!(out, "  path   {}", target.path);
    let _ = writeln!(out, "  branch {}", target.branch.as_deref().unwrap_or("-"));

    let dirty = git_lines(r, &target.path, &["status", "--porcelain"])?;
    if !dirty.is_empty() {
        let _ = writeln!(
            out,
            "未 commit の変更・git に無いファイルが {} 件あり、消すと失われるので消さない:",
            dirty.len()
        );
        for l in dirty.iter().take(SHOW_FILES) {
            let _ = writeln!(out, "  {l}");
        }
        if dirty.len() > SHOW_FILES {
            let _ = writeln!(out, "  … ほか {} 件", dirty.len() - SHOW_FILES);
        }
        let _ = writeln!(
            out,
            "commit か stash してから打ち直すか、Orca の画面の Delete (中身を並べて確かめる小窓) で消す"
        );
        return Ok(exit::FAILURE);
    }
    let unpushed = git_lines(
        r,
        &target.path,
        &["rev-list", "--count", "HEAD", "--not", "--remotes"],
    )?
    .first()
    .and_then(|s| s.parse::<u64>().ok())
    .unwrap_or(0);
    if unpushed > 0 {
        let _ = writeln!(
            out,
            "どの remote にも無い commit が {unpushed} 個ある (branch は残るので失われない。merge 済みと確かめられない branch を Orca は消さない)"
        );
    }

    let own = super::terminal_handle(r);
    let terminals = orca.json(&["terminal", "list", "--worktree", &target.selector()])?;
    let others: Vec<String> = terminals["terminals"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["handle"].as_str() != own.as_deref())
        .map(terminal_label)
        .collect();
    if others.is_empty() {
        let _ = writeln!(out, "止める端末: なし");
    } else {
        let _ = writeln!(
            out,
            "止める端末 ({} 個。作業中の agent も止まる):",
            others.len()
        );
        for t in &others {
            let _ = writeln!(out, "  {t}");
        }
    }

    let main = main_worktree(&orca, &target)?;
    let create = create_args(r, &target, &main);
    if p.flag("--dry-run") {
        let _ = writeln!(
            out,
            "(--dry-run) 消すなら、main の worktree ({main}) に端末を作って打つ: orca {}",
            create.join(" ")
        );
        return Ok(exit::OK);
    }

    let _ = write!(
        out,
        "消すなら Enter (ほかを打って Enter か Ctrl+C で止める): "
    );
    let _ = out.flush();
    let confirmed = r
        .read_line()?
        .is_some_and(|answer| answer.trim().is_empty());
    if !confirmed {
        let _ = writeln!(out, "止めた (消していない)");
        return Ok(exit::OK);
    }
    let args: Vec<&str> = create.iter().map(String::as_str).collect();
    orca.json(&args)?;
    let _ = writeln!(
        out,
        "main の worktree ({main}) の端末で orca worktree rm を打った。消すとこの端末も止まる (落ちたら、その端末に答えが残る)"
    );
    Ok(exit::OK)
}

/// 消す worktree。
struct Target {
    id: String,
    path: String,
    name: String,
    branch: Option<String>,
    repo_id: String,
}

impl Target {
    fn from(wt: &Value) -> Result<Self> {
        let id = text(wt, "id")
            .ok_or_else(|| Error::failure("orca worktree current の答えに id がありません"))?;
        let path = text(wt, "path")
            .ok_or_else(|| Error::failure("orca worktree current の答えに path がありません"))?;
        if wt["isMainWorktree"] == Value::Bool(true) {
            return Err(Error::config(format!(
                "{path} は repo の main の worktree なので消さない"
            )));
        }
        let repo_id = text(wt, "repoId").ok_or_else(|| {
            Error::config(format!(
                "{path} は repo の worktree でない (folder の workspace) ので扱わない (Orca の画面で消す)"
            ))
        })?;
        let host = text(wt, "hostId").unwrap_or("local");
        if host != "local" {
            return Err(Error::config(format!(
                "{path} はこのマシンの外の host ({host}) の worktree なので扱わない (Orca の画面で消す)"
            )));
        }
        // 消す端末の shell に打つ文で 'id:…' と囲むので、' を含む id は扱わない
        if id.contains('\'') {
            return Err(Error::config(format!(
                "worktree の id に ' があるので扱わない (Orca の画面で消す): {id}"
            )));
        }
        Ok(Self {
            id: id.to_owned(),
            path: path.to_owned(),
            name: text(wt, "displayName").unwrap_or(path).to_owned(),
            branch: text(wt, "branch").map(|b| b.trim_start_matches("refs/heads/").to_owned()),
            repo_id: repo_id.to_owned(),
        })
    }

    fn selector(&self) -> String {
        format!("id:{}", self.id)
    }
}

/// 同じ repo の main の worktree の id。
fn main_worktree(orca: &Orca<'_>, target: &Target) -> Result<String> {
    let list = orca.json(&["worktree", "list"])?;
    list["worktrees"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|w| {
            w["isMainWorktree"] == Value::Bool(true)
                && text(w, "repoId") == Some(target.repo_id.as_str())
                && text(w, "hostId").unwrap_or("local") == "local"
        })
        .and_then(|w| text(w, "id").map(str::to_owned))
        .ok_or_else(|| {
            Error::config(format!(
                "repo ({}) の main の worktree が Orca の一覧に無いので、orca worktree rm を打つ端末を作れない (Orca の画面で消す)",
                target.repo_id
            ))
        })
}

/// main の worktree に `orca worktree rm` を打つ端末を作る `orca` の引数 (`--json` は [`Orca::json`] が足す)。Windows の手元は
/// pwsh で打つ (既定の shell が Windows PowerShell 5.1 や cmd でも同じに動かすため)。PowerShell 7 では `&&` の右辺に言語
/// キーワード `exit` を直接置くとコマンド未認識エラーになるため、Windows は `; if ($?) { exit }`、non-Windows は `&& exit` で
/// 成功時のみ端末を閉じる。
fn create_args(r: &dyn Runner, target: &Target, main: &str) -> Vec<String> {
    let rm = if r.windows() {
        format!(
            "orca worktree rm --worktree '{}' --delete-branch; if ($?) {{ exit }}",
            target.selector()
        )
    } else {
        format!(
            "orca worktree rm --worktree '{}' --delete-branch && exit",
            target.selector()
        )
    };
    let mut a: Vec<String> = [
        "terminal",
        "create",
        "--worktree",
        &format!("id:{main}"),
        "--title",
        &format!("rm {}", target.name),
        "--command",
        &rm,
        "--focus",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    if r.windows() {
        a.extend(["--shell".to_owned(), "pwsh.exe".to_owned()]);
    }
    a
}

/// `git -C <path> <args…>` の stdout の空でない行。落ちたら Err。
fn git_lines(r: &dyn Runner, path: &str, args: &[&str]) -> Result<Vec<String>> {
    let out = r
        .run(&Cmd::new("git").arg("-C").arg(path).args(args))
        .map_err(|e| Error::failure(format!("git {} を打てません: {e}", args.join(" "))))?;
    if !out.success() {
        return Err(Error::failure(format!(
            "git {} が落ちました: {}",
            args.join(" "),
            out.stderr.lines().next().unwrap_or_default().trim()
        )));
    }
    Ok(out
        .stdout
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

/// 止める端末の 1 行 (agent が分かれば添える)。
fn terminal_label(t: &Value) -> String {
    let title = text(t, "title").unwrap_or("(題なし)");
    match text(t, "agentIdentity") {
        Some(a) => format!("{title} ({a})"),
        None => title.to_owned(),
    }
}
