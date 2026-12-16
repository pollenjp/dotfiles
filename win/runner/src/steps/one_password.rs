//! one-password (order 50): 廃止した控え `%USERPROFILE%\.local\state\dotfiles\one-password.json` が残っていれば、apply で消す。
//!
//! 前の版のこの手順は、このホストで 1Password を使うか (`[tools] onePassword`) をこのファイルに書き、skill `pjp-secrets` が実行時に読んで
//! 文の読み方を変えていた。今は skill と共通指示を配るときに `<!-- @host: onePassword -->` で出し分ける (agent_render)。読むものが無いので、
//! 残ったファイルは消す (Linux は home-manager が home.file から外れたファイルを消す)。中身はシークレットを持たない `{"enable":<bool>}`。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::report::Kind;

/// 廃止した控えの場所 (ホームからの相対)
pub const LEGACY_REL: &str = ".local/state/dotfiles/one-password.json";

pub struct OnePassword;

impl Step for OnePassword {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "one-password",
            order: 50,
            title: "廃止した控え one-password.json が残っていれば消す (1Password の有無は skill と共通指示を配るときに出し分ける)",
            // 前の版は道具によらず全ホストに書いた
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let path = join_segments(&ctx.roots.user_profile, LEGACY_REL);
        if !(path.exists() || path.is_symlink()) {
            return vec![Outcome::new(
                Kind::Ok,
                "廃止した one-password.json は残っていない",
            )];
        }
        let shown = path.display().to_string();
        let fix = "廃止した one-password.json が残っている → apply で消す";
        match mode {
            Mode::Check => vec![Outcome::new(Kind::Fix, fix)],
            Mode::DryRun { .. } => {
                ctx.say(format!("[dry-run] 廃止した {shown} を消す"));
                vec![Outcome::new(Kind::Fix, fix)]
            }
            Mode::Apply { .. } => match std::fs::remove_file(&path) {
                Ok(()) => {
                    ctx.say(format!("廃止した {shown} を消しました"));
                    vec![Outcome::new(
                        Kind::Ok,
                        "廃止した one-password.json を消した",
                    )]
                }
                Err(e) => {
                    ctx.say(format!("!! 廃止した {shown} を消せません ({e})"));
                    vec![Outcome::new(
                        Kind::Failed,
                        format!("廃止した one-password.json を消せない ({e})"),
                    )]
                }
            },
        }
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 廃止した %USERPROFILE%\.local\state\dotfiles\one-password.json が残っていれば、check と dry-run は Fix を出して消さず、apply で消す。
    //!   無ければ Ok で何もしない
    //! - 手順はいつも on

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn run_with(t: &TempDir, mode: Mode) -> Vec<Outcome> {
        let roots = Roots::from_home(&t.path().join("home"));
        let sys = FakeSys::new(|c| panic!("外のコマンドは打たない: {:?}", c.args_lossy()));
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            state_dir: t.path().join("state"),
            roots,
            host: parse("", Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
            sys: &sys,
            out: &mut out,
        };
        OnePassword.run(&mut ctx, mode)
    }

    #[test]
    fn removes_the_retired_file_on_apply() {
        let t = TempDir::new("one-password");
        let rows = run_with(&t, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        let path = t.write(
            "home/.local/state/dotfiles/one-password.json",
            "{\"enable\":false}\n",
        );
        let rows = run_with(&t, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Fix, "{rows:?}");
        let rows = run_with(&t, Mode::DryRun { force: false });
        assert_eq!(rows[0].kind, Kind::Fix, "{rows:?}");
        assert!(path.exists());
        let rows = run_with(&t, Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert!(!path.exists());
        let rows = run_with(&t, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
    }

    #[test]
    fn always_on() {
        assert_eq!(OnePassword.info().gate, Gate::Always);
        assert!(OnePassword.info().ported);
    }
}
