//! `pjp mark` の Orca の形: hc の label の代わりに `orca worktree set` を打つ。
//!
//! | サブコマンド | `orca worktree set` |
//! | --- | --- |
//! | `name '<名前>'` | `--display-name '<名前>'` |
//! | `asking '<要旨>'` | `--comment '答え待ち: <要旨>'` |
//! | `answered` | `--comment ''` |
//! | `finished` | `--workspace-status completed --comment ''` |
//! | `unfinished` | `--workspace-status in-progress` |
//!
//! `panel '<panel.json>'`・`panel --clear` は `orca worktree set` を打たず、cc-pages の会話のトップに panel を出す・消す
//! ([`crate::push`]。進み具合の木の材料は [`super::panel`])。
//!
//! 対象は、既定ではこの会話の worktree (`active`)。`--checkout <worktree の top>` なら `orca worktree list` の path が同じ
//! worktree (`pjp ticket` が端末の外から打つ形)。repo の本体の checkout (main の worktree) には済んだ印を付けない。

use std::io::Write;

use pjp_core::{Error, Result, exit};

use super::{Orca, text};
use crate::args::{self, Spec};
use crate::hc::Runner;

/// 答え待ちのコメントの頭。
pub const ASKING_PREFIX: &str = "答え待ち: ";

/// `pjp mark <sub> <rest…>` の Orca の形。hc の端末の外で `ORCA_WORKTREE_ID` がある会話から呼ぶ。
pub fn run(
    r: &dyn Runner,
    sub: &str,
    rest: &[String],
    usage: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    let spec = match sub {
        "name" | "show" | "asking" | "answered" => Spec::default(),
        "panel" => Spec {
            // --no-label は hc の形のもの (Orca には label が無いので見ない)
            flags: &["--clear", crate::push::NO_LABEL],
            values: &["--session"],
        },
        "finished" | "unfinished" => Spec {
            flags: &[],
            values: &["--checkout"],
        },
        _ => {
            return Err(Error::config(format!(
                "知らないサブコマンドです: {sub} (name・asking・answered・finished・unfinished・panel・show・video・hook)"
            )));
        }
    };
    let p = args::parse(rest, &spec)?;
    if p.help() {
        let _ = write!(out, "{usage}");
        return Ok(exit::OK);
    }
    if sub == "panel" {
        // 正本を cc-pages の会話のトップに出す (push.rs。木の材料は orca/panel.rs)
        return crate::push::mark_orca(
            r,
            &p.positionals,
            p.flag("--clear"),
            p.value("--session")?,
            out,
            err,
        );
    }
    let orca = Orca::new(r)?;
    match sub {
        "name" => {
            let [name] = p.positionals.as_slice() else {
                return Err(Error::config(
                    "名前を 1 つ渡す (pjp mark name '<主題>'。チケットがあれば 'TKT-n <主題>')",
                ));
            };
            crate::mark::check_name(name)?;
            orca.set("active", None, &["--display-name", name])?;
            let _ = writeln!(out, "Orca の worktree の名前を {name} にした");
        }
        "asking" => {
            let [summary] = p.positionals.as_slice() else {
                return Err(Error::config(
                    "問いの要旨を 1 つ渡す (pjp mark asking '<問いの要旨>')",
                ));
            };
            let summary = crate::mark::check_summary(summary)?;
            let comment = format!("{ASKING_PREFIX}{summary}");
            orca.set("active", None, &["--comment", &comment])?;
            let _ = writeln!(out, "Orca の worktree に答え待ちを出した ({comment})");
        }
        "answered" => {
            no_positionals(&p.positionals)?;
            orca.set("active", None, &["--comment", ""])?;
            let _ = writeln!(out, "Orca の worktree の答え待ちを消した");
        }
        "finished" | "unfinished" => {
            no_positionals(&p.positionals)?;
            let finished = sub == "finished";
            let selector = match p.value("--checkout")? {
                Some(dir) => {
                    let Some(w) = orca.worktree_at(dir)? else {
                        // 当たる worktree が無いのは、閉じた後なら当たり前 (何もしない)
                        let _ = writeln!(out, "{dir}: Orca の worktree が無い (何もしない)");
                        return Ok(exit::OK);
                    };
                    if finished && w["isMainWorktree"] == true {
                        let _ = writeln!(
                            out,
                            "{dir}: repo の本体の checkout なので、済んだ印は付けない (ほかの会話も使う)"
                        );
                        return Ok(exit::OK);
                    }
                    let Some(id) = text(&w, "id") else {
                        return Err(Error::failure(format!(
                            "{dir}: worktree の id が読めません"
                        )));
                    };
                    format!("id:{id}")
                }
                None => "active".to_owned(),
            };
            if finished {
                orca.set(
                    &selector,
                    None,
                    &["--workspace-status", "completed", "--comment", ""],
                )?;
                let _ = writeln!(out, "{selector}: 済んだと Orca に出した (completed)");
            } else {
                orca.set(&selector, None, &["--workspace-status", "in-progress"])?;
                let _ = writeln!(out, "{selector}: 済んだの印を戻した (in-progress)");
            }
        }
        _ => {
            // show
            no_positionals(&p.positionals)?;
            let w = orca.current()?;
            let show = |k: &str| text(&w, k).unwrap_or("-").to_owned();
            let _ = writeln!(out, "Orca の worktree (名前 {})", show("displayName"));
            let _ = writeln!(out, "  状態: {}", show("workspaceStatus"));
            let _ = writeln!(out, "  コメント: {}", show("comment"));
            let _ = writeln!(out, "  branch: {}", show("branch"));
            let _ = writeln!(out, "  親: {}", show("parentWorktreeId"));
            let _ = writeln!(out, "  path: {}", show("path"));
        }
    }
    Ok(exit::OK)
}

fn no_positionals(positionals: &[String]) -> Result<()> {
    if positionals.is_empty() {
        Ok(())
    } else {
        Err(Error::config(format!(
            "余分な引数です: {}",
            positionals.join(" ")
        )))
    }
}
