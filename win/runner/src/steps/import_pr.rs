//! 取り込み (`dotfiles import <id> [<名前>…] [--into <dir>]`) の書き先と、取り込みを PR にする手順の案内。fancyzones・terminal・international・
//! google-ime が同じ形で使う。
//!
//! - 書き先は `--into` の dotfiles の checkout (worktree)。無ければ runner の clone (`ctx.repo`)。`--into` の先に手順の目印のファイル
//!   (`PrPlan::marker`) が無ければ、何も書かずに止まる (git の checkout かは、各手順の commit していない変更の確かめが見る)
//! - runner の clone (main の checkout) に書くと commit していない変更が残り、self-update の pull などの邪魔になる。案内は、worktree を切って
//!   `--into` で取り込み、commit・push・PR にし、merge の後に worktree を片付ける手順 (PowerShell でそのまま打てる形)
//! - 手順ごとの worktree の置き場・branch・commit の message は win/README.md の各手順の取り込みの節にも書く (試験
//!   `readme_pr_steps_match_the_runner` が突き合わせる)

use crate::context::{Ctx, join_segments};
use std::path::{Path, PathBuf};

/// 手順ごとの、取り込みを PR にするときの値。
pub struct PrPlan {
    /// `dotfiles import` の id
    pub id: &'static str,
    /// 切る worktree (`%USERPROFILE%` からの相対。herdr-app と hc の worktree と同じ置き場)
    pub worktree_rel: &'static str,
    /// その worktree の branch
    pub branch: &'static str,
    /// 取り込んだ commit の message
    pub commit_message: &'static str,
    /// 取り込みが書きうるもの (checkout からの相対。ファイルかディレクトリ)。取り込む前の案内の `git add -A` に渡す
    pub paths: &'static [&'static str],
    /// `--into` の先にあるはずのファイル (checkout からの相対。dotfiles の checkout かの目印)
    pub marker: &'static str,
}

/// PowerShell の一重引用符で囲んだ字
pub fn ps_lit(s: &str) -> String {
    format!("'{}'", super::ps1::ps_quote(s))
}

/// 取り込みのコマンド (名前と書き先は PowerShell の一重引用符で囲む)。`into` は `--into` の書き先
pub fn import_command(plan: &PrPlan, names: &[String], into: Option<&Path>) -> String {
    let mut c = format!("dotfiles import {}", plan.id);
    for n in names {
        c.push(' ');
        c.push_str(&ps_lit(n));
    }
    if let Some(dir) = into {
        c.push_str(&format!(" --into {}", ps_lit(&dir.display().to_string())));
    }
    c
}

/// 案内で切る worktree の場所
pub fn worktree(ctx: &Ctx, plan: &PrPlan) -> PathBuf {
    join_segments(&ctx.roots.user_profile, plan.worktree_rel)
}

/// 書き先の checkout を決める。`into` が無ければ runner の clone。`into` の先に目印のファイルが無ければ、出す行 (1 行目が !! の行の本文) を返す
pub fn resolve(ctx: &Ctx, plan: &PrPlan, into: Option<&Path>) -> Result<PathBuf, Vec<String>> {
    let Some(dir) = into else {
        return Ok(ctx.repo.clone());
    };
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    if join_segments(&dir, plan.marker).is_file() {
        return Ok(dir);
    }
    Err(vec![
        format!(
            "--into の {} は dotfiles の checkout ではないか、{} がありません。何も書いていません。",
            dir.display(),
            plan.marker
        ),
        "--into には dotfiles の checkout か worktree の一番上のフォルダを渡してください。"
            .to_string(),
    ])
}

/// 取り込みを PR にする手順のうち、worktree `wt` へ取り込んだ後 (違いを見て commit・push・PR、merge の後に worktree を片付ける)。各行は 2 字下げの
/// コマンド。`paths` は `wt` からの相対。`wt` が runner の clone そのもの (`ctx.repo`) なら、片付ける行は出さない
pub fn after_import(ctx: &Ctx, plan: &PrPlan, wt: &Path, paths: &[String]) -> Vec<String> {
    let w = ps_lit(&wt.display().to_string());
    let p = paths.join(" ");
    let mut v = vec![
        format!("  git -C {w} diff -- {p}"),
        format!("  git -C {w} add -A -- {p}"),
        format!("  git -C {w} commit -m '{}'", plan.commit_message),
        format!("  git -C {w} push -u origin HEAD"),
        format!("  Push-Location {w}; gh pr create --fill; Pop-Location"),
    ];
    if wt != ctx.repo {
        v.push(format!(
            "  git -C {} worktree remove {w}   # merge の後に片付ける",
            ps_lit(&ctx.repo.display().to_string())
        ));
    }
    v
}

/// 取り込みを PR にする手順の全部 (runner の clone から worktree を切り、`--into` で取り込み、commit・push・PR)。各行は 2 字下げのコマンド
pub fn steps(ctx: &Ctx, plan: &PrPlan, names: &[String]) -> Vec<String> {
    let clone = ps_lit(&ctx.repo.display().to_string());
    let wt = worktree(ctx, plan);
    let w = ps_lit(&wt.display().to_string());
    let mut v = vec![
        format!("  git -C {clone} fetch origin"),
        format!(
            "  git -C {clone} worktree add {w} -b {} origin/main",
            plan.branch
        ),
        format!("  {}", import_command(plan, names, Some(&wt))),
    ];
    let paths: Vec<String> = plan.paths.iter().map(|p| p.to_string()).collect();
    v.extend(after_import(ctx, plan, &wt, &paths));
    v
}

/// 衝突などの ⚠ に添える、取り込みを PR にする案内の行 (1 行目は見出し、後ろは `steps` を `indent` で下げたもの)
pub fn steps_lines(ctx: &Ctx, plan: &PrPlan, names: &[String], indent: &str) -> Vec<String> {
    let mut v = vec![format!(
        "{indent}Windows 側の値を repo へ取り込むなら、worktree を切って --into で取り込み、PR にします (runner の clone に書くと commit していない変更が残り、self-update の pull などの邪魔になります):"
    )];
    v.extend(
        steps(ctx, plan, names)
            .into_iter()
            .map(|l| format!("{indent}{l}")),
    );
    v
}

/// 締めの表の注に書く、取り込みの案内の 1 行 (コマンドの書き先は `<worktree>`)
pub fn steps_note(plan: &PrPlan, names: &[String]) -> String {
    format!(
        "worktree を切って {} で取り込み、PR にする (手順は上の出力)",
        import_command(plan, names, Some(Path::new("<worktree>")))
    )
}

/// 取り込んで書いたものの、checkout からの相対。`added` は取り込みで新しくできたもの (runner の clone に書いたときに消す側)
pub struct Written {
    pub paths: Vec<String>,
    pub added: Vec<String>,
}

impl Written {
    /// 前からある 1 つのファイルだけを書く手順 (fancyzones・terminal・international)
    pub fn one(rel: &str) -> Written {
        Written {
            paths: vec![rel.to_string()],
            added: Vec::new(),
        }
    }
}

/// 取り込んだ後の案内を出し、締めの表の注に書く 1 行を返す。`repo` は書いた checkout、`into` は `--into` で選んだか、`names` は取り込みに渡した名前。
///
/// `--into` で選んだなら、その checkout で commit・push・PR にする手順。runner の clone に書いたなら、clone の変更を戻す行と、worktree を切って
/// 取り込み直す手順の全部。
pub fn closing(
    ctx: &mut Ctx,
    plan: &PrPlan,
    repo: &Path,
    into: bool,
    names: &[String],
    written: &Written,
) -> String {
    if into {
        ctx.say("違いを見て commit し、push して PR にしてください:");
        for l in after_import(ctx, plan, repo, &written.paths) {
            ctx.say(l);
        }
        return format!(
            "git -C {} diff -- {} で見て commit・push し、PR にする",
            repo.display(),
            written.paths.join(" ")
        );
    }
    ctx.say(
        "runner の clone に書きました。commit していない変更を clone に残すと、self-update の pull などの邪魔になります。",
    );
    ctx.say(
        "PR にするなら、clone の変更を戻し、worktree を切って --into で取り込み直してください:",
    );
    let clone = ps_lit(&repo.display().to_string());
    let restore: Vec<&String> = written
        .paths
        .iter()
        .filter(|p| !written.added.contains(p))
        .collect();
    if !restore.is_empty() {
        let r: Vec<&str> = restore.iter().map(|s| s.as_str()).collect();
        ctx.say(format!("  git -C {clone} restore -- {}", r.join(" ")));
    }
    if !written.added.is_empty() {
        ctx.say(format!(
            "  git -C {clone} clean -f -- {}",
            written.added.join(" ")
        ));
    }
    for l in steps(ctx, plan, names) {
        ctx.say(l);
    }
    "runner の clone に書いた。PR にするなら clone の変更を戻し、worktree を切って --into で取り込み直す (手順は上の出力)"
        .to_string()
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //! - 書き先: `--into` が無ければ runner の clone、目印のファイルがあればその checkout、無ければ止まる行
    //! - 案内: worktree を切って `--into` で取り込み、commit・push・PR にし、merge の後に片付ける行 (runner の clone に書いたときは戻す行も。
    //!   新しくできたファイルは clean で消す)。名前と書き先は PowerShell の一重引用符で囲む
    //! - 手順ごとの値は worktree と branch が重ならず、目印のファイルが repo にある
    //! - win/README.md の各手順の取り込みの PR の手順が、runner の出す手順と同じ置き場・branch・commit の message・書くものを書く

    use super::*;
    use crate::hooks::parity;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::testutil::FakeSys;

    /// `f` に Ctx (runner の clone は `/clone`、ホームは `/home`) を渡し、出した行を返す
    fn with_ctx<T>(f: impl FnOnce(&mut Ctx) -> T) -> (T, String) {
        let sys = FakeSys::new(|_| unreachable!("外のコマンドは打たない"));
        let mut out = Vec::new();
        let r = {
            let mut ctx = Ctx {
                repo: PathBuf::from("/clone"),
                roots: Roots::from_home(Path::new("/home")),
                state_dir: PathBuf::from("/state"),
                host: parse("", Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
                sys: &sys,
                out: &mut out,
            };
            f(&mut ctx)
        };
        (r, String::from_utf8(out).unwrap())
    }

    const PLAN: PrPlan = PrPlan {
        id: "example",
        worktree_rel: ".herdr/worktrees/dotfiles/example-import",
        branch: "chore/example-import",
        commit_message: "chore: example を取り込む",
        paths: &["win/example"],
        marker: "win/example/a.txt",
    };

    /// `--into` なし: 書き先は runner の clone。目印の無い `--into` は止まる行
    #[test]
    fn resolve_defaults_to_the_clone_and_refuses_non_checkouts() {
        let (r, _) = with_ctx(|ctx| resolve(ctx, &PLAN, None));
        assert_eq!(r.unwrap(), PathBuf::from("/clone"));
        let t = crate::testutil::TempDir::new("import-pr");
        let (r, _) = with_ctx(|ctx| resolve(ctx, &PLAN, Some(t.path())));
        let lines = r.unwrap_err();
        assert!(
            lines[0].contains("win/example/a.txt がありません"),
            "{lines:?}"
        );
        let marker = join_segments(t.path(), PLAN.marker);
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        std::fs::write(&marker, "").unwrap();
        let (r, _) = with_ctx(|ctx| resolve(ctx, &PLAN, Some(t.path())));
        assert_eq!(r.unwrap(), std::path::absolute(t.path()).unwrap());
    }

    /// runner の clone に書いたとき: 前からあるものは restore、新しくできたものは clean で戻し、worktree へ取り込み直す手順を出す。
    /// `--into` で選んだとき: その checkout で commit・push・PR にし、片付ける行を出す
    #[test]
    fn closing_points_to_the_worktree_and_pr() {
        let written = Written {
            paths: vec!["win/example/a.txt".into(), "win/example/b.txt".into()],
            added: vec!["win/example/b.txt".into()],
        };
        let (note, out) =
            with_ctx(|ctx| closing(ctx, &PLAN, Path::new("/clone"), false, &[], &written));
        let wt = join_segments(Path::new("/home"), PLAN.worktree_rel);
        let w = wt.display();
        for want in [
            "runner の clone に書きました",
            "  git -C '/clone' restore -- win/example/a.txt\n",
            "  git -C '/clone' clean -f -- win/example/b.txt\n",
            "  git -C '/clone' fetch origin\n",
        ] {
            assert!(out.contains(want), "{want}\n{out}");
        }
        for want in [
            format!("  git -C '/clone' worktree add '{w}' -b chore/example-import origin/main\n"),
            format!("  dotfiles import example --into '{w}'\n"),
            format!("  git -C '{w}' add -A -- win/example\n"),
            format!("  git -C '{w}' commit -m 'chore: example を取り込む'\n"),
            format!("  git -C '/clone' worktree remove '{w}'   # merge の後に片付ける\n"),
        ] {
            assert!(out.contains(&want), "{want}\n{out}");
        }
        assert!(
            note.contains("worktree を切って --into で取り込み直す"),
            "{note}"
        );

        let (note, out) =
            with_ctx(|ctx| closing(ctx, &PLAN, Path::new("/wt"), true, &[], &written));
        for want in [
            "  git -C '/wt' diff -- win/example/a.txt win/example/b.txt\n",
            "  git -C '/wt' add -A -- win/example/a.txt win/example/b.txt\n",
            "  git -C '/wt' push -u origin HEAD\n",
            "  Push-Location '/wt'; gh pr create --fill; Pop-Location\n",
            "  git -C '/clone' worktree remove '/wt'",
        ] {
            assert!(out.contains(want), "{want}\n{out}");
        }
        assert!(
            !out.contains("restore") && !out.contains("clean -f"),
            "{out}"
        );
        assert!(note.contains("で見て commit・push し、PR にする"), "{note}");
    }

    /// 名前と書き先は PowerShell の一重引用符で囲む
    #[test]
    fn import_command_quotes_names_and_into() {
        let names = vec!["it's".to_string()];
        assert_eq!(
            import_command(&PLAN, &names, Some(Path::new("C:/a b"))),
            "dotfiles import example 'it''s' --into 'C:/a b'"
        );
        assert_eq!(import_command(&PLAN, &[], None), "dotfiles import example");
    }

    /// 取り込める手順の全部の値
    fn plans() -> [&'static PrPlan; 5] {
        [
            &super::super::fancyzones::PR,
            &super::super::terminal::PR,
            &super::super::international::PR,
            &super::super::google_ime::PR,
            &super::super::tofu::PR,
        ]
    }

    #[test]
    fn plans_are_distinct_and_importable() {
        let all = plans();
        for (i, a) in all.iter().enumerate() {
            assert!(
                crate::cli::IMPORTABLE.contains(&a.id),
                "{} は IMPORTABLE に無い",
                a.id
            );
            assert!(a.branch.starts_with("chore/"), "{}", a.branch);
            assert!(!a.paths.is_empty(), "{}", a.id);
            for b in &all[i + 1..] {
                assert_ne!(a.worktree_rel, b.worktree_rel);
                assert_ne!(a.branch, b.branch);
            }
            // 目印のファイルは repo にある
            assert!(parity::repo_file(a.marker).is_file(), "{}", a.marker);
        }
        assert_eq!(all.len(), crate::cli::IMPORTABLE.len());
    }

    /// win/README.md の取り込みの PR の手順は、runner が出す手順と同じ worktree の置き場・branch・commit の message・書くものを書く
    #[test]
    fn readme_pr_steps_match_the_runner() {
        let readme = std::fs::read_to_string(parity::repo_file("win/README.md")).unwrap();
        for plan in plans() {
            let wt = format!("$HOME\\{}", plan.worktree_rel.replace('/', "\\"));
            for want in [
                format!("$wt = \"{wt}\""),
                format!(
                    "git -C $clone worktree add $wt -b {} origin/main",
                    plan.branch
                ),
                format!("git -C $wt add -A -- {}", plan.paths.join(" ")),
                format!("git -C $wt commit -m '{}'", plan.commit_message),
            ] {
                assert!(
                    readme.contains(&want),
                    "win/README.md に無い ({}): {want}",
                    plan.id
                );
            }
            let head = format!("dotfiles import {} ", plan.id);
            assert!(
                readme.lines().any(|l| {
                    let l = l.trim_start();
                    l.starts_with(&head) && l.contains(" --into $wt")
                }),
                "win/README.md に `{head}… --into $wt` の行が無い"
            );
        }
        for want in [
            "git -C $wt push -u origin HEAD",
            "Push-Location $wt; gh pr create --fill; Pop-Location",
            "git -C $clone worktree remove $wt",
        ] {
            assert!(readme.contains(want), "win/README.md に無い: {want}");
        }
    }
}
