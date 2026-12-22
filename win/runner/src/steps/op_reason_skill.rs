//! op-reason-skill・agy-op-reason-skill・codex-op-reason-skill (order 98): op-reason の手引き (AI エージェント向けの skill。`op-reason --skill`
//! と同じ中身) を、Windows の Claude Code・Antigravity (agy)・Codex CLI の skill の置き場の `op-reason\SKILL.md` に置く。
//!
//! 写す元は、手順 op-reason (Install-OpReason.ps1) が入れた置き場所の `SKILL.md` (`%LOCALAPPDATA%\Programs\op-reason\SKILL.md`。MSI と zip の
//! どちらの中身にもあり、Install-OpReason.ps1 が中身の値 (`Tree`) で確かめる)。`op-reason.exe --skill` を起こさないので、Smart App Control に
//! exe が止められるホストでも置ける。op-reason の版を上げると置き場所の SKILL.md が替わり、check が違いを出して apply が写し直す。
//! op-reason 自身の設定 (`skill.windows`・`skill.folder.<folder>`) は使わない (同じ置き先を 2 か所から書かない。win/README.md の
//! 「op-reason の手引き (skill)」)。
//!
//! 置いた SKILL.md は dotfiles が持つ生成物 (`super::generated`) で、違えば書き直す (手で直した写しも)。claude-<名前> のアカウントの
//! `~/.claude-<名前>\skills\` へは、手順 claude-accounts (99) が `~/.claude\skills\op-reason` を写す ([`DIR`] で見分ける)。
//! 1Password を使うホスト (ホストの値の `[tools] onePassword`) だけで流れる。off にしても置いた SKILL.md は消さない。

use super::{
    ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, generated, op_reason_hook,
    skip_if_no_action,
};
use crate::context::{Ctx, join_segments};
use crate::link::is_link;
use crate::report::Kind;
use std::path::PathBuf;

/// skill の置き場の下のディレクトリの名前 (手引きの frontmatter の name と同じ)
pub const DIR: &str = "op-reason";

/// 置き先の 1 行。
#[derive(Clone, Copy, Debug)]
pub struct OpReasonSkillSpec {
    pub id: &'static str,
    /// 置き先の skill の置き場 (`%USERPROFILE%` からの相対。`/` 区切り)
    pub skills_root: &'static str,
    pub gate: Gate,
    pub title: &'static str,
}

pub const SPECS: &[OpReasonSkillSpec] = &[
    OpReasonSkillSpec {
        id: "op-reason-skill",
        skills_root: ".claude/skills",
        gate: Gate::AllTools(&["onePassword", "windowsClaudeCode"]),
        title: "op-reason の手引き (~/.claude/skills/op-reason/SKILL.md) を、入れた op-reason の SKILL.md から置く",
    },
    OpReasonSkillSpec {
        id: "agy-op-reason-skill",
        skills_root: ".gemini/config/skills",
        gate: Gate::AllTools(&["onePassword", "windowsAgy"]),
        title: "Antigravity (agy) 向けの op-reason の手引き (~/.gemini/config/skills/op-reason/SKILL.md) を、入れた op-reason の SKILL.md から置く",
    },
    OpReasonSkillSpec {
        id: "codex-op-reason-skill",
        skills_root: ".codex/skills",
        gate: Gate::AllTools(&["onePassword", "windowsCodex"]),
        title: "Codex CLI 向けの op-reason の手引き (~/.codex/skills/op-reason/SKILL.md) を、入れた op-reason の SKILL.md から置く",
    },
];

/// 写す元: 手順 op-reason が入れた置き場所 (op-reason.exe の隣) の SKILL.md
pub fn source(ctx: &Ctx) -> PathBuf {
    op_reason_hook::exe(ctx).with_file_name("SKILL.md")
}

pub struct OpReasonSkill(pub &'static OpReasonSkillSpec);

impl Step for OpReasonSkill {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: self.0.id,
            // op-reason を入れる手順 (90) の後、claude-accounts (99) の前
            order: 98,
            title: self.0.title,
            gate: self.0.gate,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let s = self.0;
        let src = source(ctx);
        let body = match std::fs::read(&src) {
            Ok(b) if !b.is_empty() => b,
            Ok(_) => {
                return vec![Outcome::new(
                    Kind::Failed,
                    format!("op-reason の手引きが空 ({})", src.display()),
                )];
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return vec![Outcome::new(
                    Kind::Manual,
                    format!(
                        "op-reason の手引き {} が無い → 手順 op-reason が入れる (dotfiles apply)",
                        src.display()
                    ),
                )];
            }
            Err(e) => {
                return vec![Outcome::new(
                    Kind::Failed,
                    format!("op-reason の手引きが読めない ({}: {e})", src.display()),
                )];
            }
        };
        let dir = join_segments(&ctx.roots.user_profile, s.skills_root).join(DIR);
        if is_link(&dir) {
            return vec![Outcome::new(
                Kind::Manual,
                format!(
                    "{} はリンク (配った skill と同じ名前?)。触らない",
                    dir.display()
                ),
            )];
        }
        vec![generated::sync(
            ctx,
            mode,
            &dir.join("SKILL.md"),
            &body,
            &format!("~/{}/{DIR}/SKILL.md", s.skills_root),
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

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["op-reason"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 中身は置き場所の SKILL.md のバイト列そのまま (改行も変えない)
    //! - 無い → missing (check は書かない)・apply で作る → ok・同じ → ok・手で直した写し (違う) → fix で apply が書き直す
    //! - 写す元が無い → manual (何も書かない)・空 → failed。置き先のディレクトリがリンク → manual
    //! - 3 つの置き先 (Claude Code・agy・Codex) は、それぞれの skill の置き場の op-reason\SKILL.md で、どれも onePassword が要る

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    const BODY: &str = "---\nname: op-reason\ndescription: >-\n  Use when running op.\n---\n\n# op-reason\r\n\nbody\n";

    struct World {
        t: TempDir,
    }

    impl World {
        fn new(name: &str) -> Self {
            World {
                t: TempDir::new(name),
            }
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn source(&self) -> PathBuf {
            self.home()
                .join("AppData/Local/Programs/op-reason/SKILL.md")
        }

        fn put_source(&self, body: &str) {
            self.t
                .write("home/AppData/Local/Programs/op-reason/SKILL.md", body);
        }

        fn run(&self, spec: &'static OpReasonSkillSpec, mode: Mode) -> Outcome {
            // 外のコマンドは打たない
            let sys = FakeSys::new(|c: &crate::process::CommandSpec| {
                panic!("思わぬコマンド: {:?}", c.args_lossy())
            });
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: self.t.path().join("dotfiles"),
                roots: Roots::from_home(&self.home()),
                state_dir: self.t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            assert_eq!(source(&ctx), self.source());
            OpReasonSkill(spec).run(&mut ctx, mode).remove(0)
        }
    }

    #[test]
    fn copies_the_installed_skill() {
        let w = World::new("op-reason-skill");
        w.put_source(BODY);
        let dest = w.home().join(".claude/skills/op-reason/SKILL.md");
        let o = w.run(&SPECS[0], Mode::Check);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(!dest.exists());
        let o = w.run(&SPECS[0], Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(std::fs::read(&dest).unwrap(), BODY.as_bytes());
        assert_eq!(w.run(&SPECS[0], Mode::Check).kind, Kind::Ok);

        // 手で直した写しは書き直す
        std::fs::write(&dest, "edited\n").unwrap();
        assert_eq!(w.run(&SPECS[0], Mode::Check).kind, Kind::Fix);
        assert_eq!(std::fs::read(&dest).unwrap(), b"edited\n");
        assert_eq!(
            w.run(&SPECS[0], Mode::Apply { force: false }).kind,
            Kind::Ok
        );
        assert_eq!(std::fs::read(&dest).unwrap(), BODY.as_bytes());

        // op-reason を上げて元が替わると、写し直す
        w.put_source("---\nname: op-reason\n---\n\nnew\n");
        assert_eq!(w.run(&SPECS[0], Mode::Check).kind, Kind::Fix);
        assert_eq!(
            w.run(&SPECS[0], Mode::Apply { force: false }).kind,
            Kind::Ok
        );
        assert_eq!(
            std::fs::read_to_string(&dest).unwrap(),
            "---\nname: op-reason\n---\n\nnew\n"
        );
    }

    #[test]
    fn missing_or_empty_source_and_links() {
        let w = World::new("op-reason-skill-missing");
        let o = w.run(&SPECS[0], Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(o.text.contains("手順 op-reason"), "{o:?}");
        assert!(!w.home().join(".claude/skills/op-reason").exists());

        w.put_source("");
        let o = w.run(&SPECS[0], Mode::Check);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");

        // 置き先のディレクトリがリンクなら触らない
        let w = World::new("op-reason-skill-link");
        w.put_source(BODY);
        let elsewhere = w.t.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        // mklink は `/` 区切りのパスを読めないので、1 段ずつ join する
        let skills = w.home().join(".claude").join("skills");
        std::fs::create_dir_all(&skills).unwrap();
        let mk = FakeSys::new(|c| crate::testutil::fake_mklink(c).unwrap());
        crate::link::create_junction(&mk, &skills.join("op-reason"), &elsewhere).unwrap();
        let o = w.run(&SPECS[0], Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(!elsewhere.join("SKILL.md").exists());
    }

    #[test]
    fn places_for_each_agent() {
        let w = World::new("op-reason-skill-agents");
        w.put_source(BODY);
        for (spec, rel) in SPECS.iter().zip([
            ".claude/skills/op-reason/SKILL.md",
            ".gemini/config/skills/op-reason/SKILL.md",
            ".codex/skills/op-reason/SKILL.md",
        ]) {
            let o = w.run(spec, Mode::Apply { force: false });
            assert_eq!(o.kind, Kind::Ok, "{o:?}");
            assert_eq!(std::fs::read(w.home().join(rel)).unwrap(), BODY.as_bytes());
            let Gate::AllTools(keys) = spec.gate else {
                panic!("{}: gate は AllTools", spec.id)
            };
            assert_eq!(keys[0], "onePassword", "{}", spec.id);
        }
        let ids: Vec<&str> = SPECS.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                "op-reason-skill",
                "agy-op-reason-skill",
                "codex-op-reason-skill"
            ]
        );
    }
}
