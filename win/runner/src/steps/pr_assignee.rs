//! pr-assignee (order 50): ホストの値の PR 作成時の既定 Assignee (`[agents] prAssignee`) を
//! `%USERPROFILE%\.local\state\dotfiles\pr-assignee.json` に書く。
//!
//! Linux の home/modules/agents.nix が `dotfiles.agents.prAssignee` から書く中身と同じ (`nix/lib/pr-assignee.nix` の `stateText`、
//! `host::pr_assignee_json`)。dotfiles が持つ生成物なので、違えば書き直す (`generated::sync`)。
//! 読むのは `pr-assignee-nudge` hook・`agy-git.exe`・`codex-git.exe`・`pjp-gh-pr-create` skill。
//! 未設定でも `{"assignee":null}` を書く。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, generated, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::host::pr_assignee_json;

/// 置き先 (ホームからの相対)
pub const REL: &str = ".local/state/dotfiles/pr-assignee.json";

pub struct PrAssignee;

impl Step for PrAssignee {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "pr-assignee",
            order: 50,
            title: "PR 作成時の既定 Assignee ([agents] prAssignee) を pr-assignee.json に書く",
            // Linux の home/modules/agents.nix と同じ 4 条件 (3 agent または privateSkills)
            gate: Gate::AnyTool(&[
                "windowsClaudeCode",
                "windowsAgy",
                "windowsCodex",
                "privateSkills",
            ]),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let path = join_segments(&ctx.roots.user_profile, REL);
        let desired = pr_assignee_json(ctx.host.pr_assignee.as_deref());
        vec![generated::sync(
            ctx,
            mode,
            &path,
            desired.as_bytes(),
            "pr-assignee.json",
        )]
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
    //! - ホストの値の [agents] prAssignee から %USERPROFILE%\.local\state\dotfiles\pr-assignee.json を書く
    //!   (check と dry-run は書かない。apply で作る。同じなら揃っている。違えば書き直す)。未設定でも {"assignee":null} を書く
    //! - 手順の gate は notion と同じ 4 条件 (3 agent または privateSkills)

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::report::Kind;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn run_with(t: &TempDir, host_text: &str, mode: Mode) -> Vec<Outcome> {
        let roots = Roots::from_home(&t.path().join("home"));
        let host = parse(host_text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let sys = FakeSys::new(|c| panic!("外のコマンドは打たない: {:?}", c.args_lossy()));
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            state_dir: t.path().join("state"),
            roots,
            host,
            sys: &sys,
            out: &mut out,
        };
        PrAssignee.run(&mut ctx, mode)
    }

    #[test]
    fn writes_pr_assignee_json() {
        let t = TempDir::new("pr-assignee");
        let path = t
            .path()
            .join("home")
            .join(".local")
            .join("state")
            .join("dotfiles")
            .join("pr-assignee.json");
        let decl = "[agents]\nprAssignee = \"alice\"\n";
        let rows = run_with(&t, decl, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        let rows = run_with(&t, decl, Mode::DryRun { force: false });
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        assert!(!path.exists());
        let rows = run_with(&t, decl, Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"assignee\":\"alice\"}\n"
        );
        let rows = run_with(&t, decl, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        // 未設定に戻すと {"assignee":null} に書き直す
        let rows = run_with(&t, "", Mode::Check);
        assert_eq!(rows[0].kind, Kind::Fix, "{rows:?}");
        let rows = run_with(&t, "", Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"assignee\":null}\n"
        );
    }

    #[test]
    fn gate_matches_notion() {
        let ours = PrAssignee.info();
        let notion = crate::steps::notion::Notion.info();
        assert_eq!(ours.gate, notion.gate);
        assert_eq!(ours.order, 50);
        assert!(ours.ported);
    }
}
