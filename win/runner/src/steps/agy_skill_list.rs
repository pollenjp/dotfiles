//! agy-skill-list (order 99): Antigravity (`agy`) の skill の一覧の大きさを見て、上限に近ければ ⚠ で知らせる (超えると、大きい skill から
//! 説明が落ちて選ばれなくなる)。何も書かない。
//!
//! skill を配る手順は 50 (agy-files) から 98 (入れた道具の手引き。agy-hc-skill など) まであるので、その後に数える。`apply` では配った後の
//! 値が要り、配る手順がどれも飛んだ回も上限に近い間は知らせるので、Phase 1 の `Check` を省いて毎回流す。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo};
use crate::agent_render::agy;
use crate::context::Ctx;
use crate::report::Kind;

pub struct AgySkillList;

impl Step for AgySkillList {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-skill-list",
            order: 99,
            title: "agy の skill の一覧の大きさが上限に近くないかを見る",
            gate: Gate::Tool("windowsAgy"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
        let dir = ctx.roots.user_profile.join(".gemini/config/skills");
        if !dir.is_dir() {
            ctx.say(format!("skill の置き場がまだ無い: {}", dir.display()));
            return vec![Outcome::new(
                Kind::Info,
                "agy の skill をまだ配っていない (apply で配った後に数える)",
            )];
        }
        let size = match agy::list_size(&dir) {
            Ok(size) => size,
            Err(why) => {
                ctx.say(format!("!! {why}"));
                return vec![
                    Outcome::new(Kind::Manual, "agy の skill の一覧の大きさを数えられない")
                        .note(why),
                ];
            }
        };
        ctx.say(size.summary());
        vec![match size.warning() {
            Some(note) => Outcome::new(Kind::Manual, size.summary()).note(note),
            None => Outcome::new(Kind::Ok, size.summary()),
        }]
    }

    fn always_runs_in_apply(&self) -> bool {
        true
    }

    fn apply_decision(&self, _ctx: &Ctx, _force: bool, _checked: &[Outcome]) -> ApplyDecision {
        ApplyDecision::Run
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 置き場の、一覧に出る skill を数えて出す (check・dry-run・apply とも同じ)。上限の 8 割からは ⚠ と ※ で知らせる
    //! - 置き場がまだ無ければ知らせるだけ、読めない skill があれば ⚠ にする
    //! - agy のほかの手順 (skill を配るものを含む) のどれよりも後に流れる

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn run(t: &TempDir, mode: Mode) -> (Outcome, String) {
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let mut outcomes = AgySkillList.run(
            &mut Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            },
            mode,
        );
        assert_eq!(outcomes.len(), 1, "{outcomes:?}");
        (outcomes.remove(0), String::from_utf8(out).unwrap())
    }

    fn skill(t: &TempDir, name: &str, description: &str, extra: &str) {
        t.write(
            &format!("home/.gemini/config/skills/{name}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: {description}\n{extra}---\n"),
        );
    }

    #[test]
    fn reports_the_size_and_warns_near_the_limit() {
        let t = TempDir::new("agy-skill-list");
        let (o, _) = run(&t, Mode::Check);
        assert_eq!(o.kind, Kind::Info, "{o:?}");

        skill(&t, "pjp-a", "a", "");
        skill(
            &t,
            "pjp-hidden",
            &"字".repeat(16_000),
            "disable-model-invocation: true\n",
        );
        for mode in [
            Mode::Check,
            Mode::DryRun { force: false },
            Mode::Apply { force: false },
        ] {
            let (o, out) = run(&t, mode);
            assert_eq!(o.kind, Kind::Ok, "{o:?}");
            assert!(o.notes.is_empty(), "{o:?}");
            assert!(out.contains("agy の skill の一覧: 1 本"), "{out}");
        }

        skill(&t, "brainstorming", &"字".repeat(16_000), "");
        let (o, _) = run(&t, Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(
            o.notes.iter().any(|n| n.contains("上限 20000 に近い")
                && n.contains("brainstorming")
                && !n.contains("pjp-hidden")),
            "{o:?}"
        );

        std::fs::write(
            t.path().join("home/.gemini/config/skills/pjp-a/SKILL.md"),
            b"---\nname: \xff\n---\n",
        )
        .unwrap();
        let (o, _) = run(&t, Mode::Check);
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("pjp-a")), "{o:?}");
    }

    #[test]
    fn runs_after_every_other_agy_step() {
        let ids: Vec<&str> = super::super::all().iter().map(|s| s.info().id).collect();
        let last = ids.iter().rposition(|id| id.starts_with("agy-")).unwrap();
        assert_eq!(ids[last], "agy-skill-list");
        assert!(ids[..last].contains(&"agy-op-reason-skill"), "{ids:?}");
    }
}
