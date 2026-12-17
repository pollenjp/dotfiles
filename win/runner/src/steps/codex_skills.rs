//! codex-skills (order 50): `agent-skills-private` (旧 `claude-skills`) の `skills/` を `codex` 向けに展開して
//! `%USERPROFILE%\.codex\skills\` へ実体出力する (Codex CLI は `rules/` を持たないため rules は配らない)。
//! Linux の `nix/scripts/bootstrap-codex-skills.sh` に当たる。

use super::agy_files::disabled_skills;
use super::claude_skills::{clone_dir, read_prev_clone, sync_clone_state_file};
use super::linker::{Linker, Source};
use super::skill_deploy;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::agent_render::{Agent, Visibility};
use crate::context::Ctx;
use crate::record::Records;
use crate::report::Kind;

/// `Linker` に任せる種類 (`skills` は `skill_deploy` で実体展開)
pub const KINDS: [&str; 0] = [];
/// コピーの記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "codex-skills.deployed.json";

pub struct CodexSkills;

impl Step for CodexSkills {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "codex-skills",
            order: 50,
            title: "agent-skills-private (旧 claude-skills) の skill を codex 向けに展開して ~/.codex/skills/ へ配置する",
            gate: Gate::AllTools(&["windowsCodex", "privateSkills"]),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let clone = clone_dir(ctx);
        if !clone.is_dir() {
            ctx.say(format!(
                "!! agent-skills-private / claude-skills の clone がありません: {}",
                clone.display()
            ));
            return vec![Outcome::new(
                Kind::Manual,
                format!(
                    "agent-skills-private (旧 claude-skills) の clone が無い ({}) → -Private の bootstrap (Install-Bootstrap.ps1 -Private) が clone する",
                    clone.display()
                ),
            )];
        }
        ctx.say(format!("clone: {}", clone.display()));
        let skip_skills = match disabled_skills(ctx) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {why}"));
                return vec![Outcome::new(Kind::Failed, why)];
            }
        };
        let home = ctx.roots.user_profile.clone();
        let prev = read_prev_clone(&home, &clone);
        let record_path = ctx.state_dir.join(RECORD_FILE);
        let records = match Records::load(&record_path) {
            Ok(r) => r,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![
                    Outcome::new(Kind::Failed, "codex-skills のコピーの記録が壊れている").note(e),
                ];
            }
        };
        let codex = home.join(".codex");
        let src = Source {
            root: clone.clone(),
            prev,
            foreign_suffix: None,
            kinds: &KINDS,
            skip_skills,
            select: None,
            origin: "clone",
            absorb: "agent-skills-private",
            step: "codex-skills",
        };
        let mut w = Linker::new(src, codex.clone(), mode, records);
        skill_deploy::sync_skills(
            ctx,
            &mut w,
            Agent::Codex,
            Visibility::Private,
            &clone,
            &codex.join("skills"),
        );
        w.run(ctx);
        let state = sync_clone_state_file(ctx, &mut w, &home);
        w.finish(ctx, &record_path, state)
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        skip_if_all_ok_with_record(force, check_outcomes, &ctx.state_dir.join(RECORD_FILE))
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["codex-files"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - private skill が ~/.codex/skills/ へ実体展開され、pjp-targets 対象外・pjp-t3-hub・!devTracker 時の pjp-dev-tracker は入らない
    //! - rules/ は ~/.codex/ へ配置されない
    //! - 上流から消えた管理対象は掃除され、ユーザー手動の外部 skill は残る

    use super::*;
    use crate::host::{Groups, parse};
    use crate::link::is_link;
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir, fake_mklink};
    use std::path::Path;

    #[test]
    fn deploys_codex_private_skills_without_rules() {
        let t = TempDir::new("codex-skills");
        t.write("g/dotfiles/win/claude-code/skip-skills.txt", "# skip\n");
        t.write(
            "g/agent-skills-private/skills/pjp-sample/SKILL.md",
            "---\nname: pjp-sample\ndescription: s\n---\n\n<!-- @agent: codex -->\nCODEX\n<!-- @end -->\n@SKILL_DIR@/scripts/a.sh\n",
        );
        t.write(
            "g/agent-skills-private/skills/pjp-claude-only/SKILL.md",
            "---\nname: pjp-claude-only\ndescription: c\nmetadata:\n  pjp-targets: claude\n---\n",
        );
        t.write("g/agent-skills-private/rules/pjp-rust.md", "# rust\n");
        t.write("home/.codex/skills/user-custom/SKILL.md", "keep\n");

        let run = |mode: Mode| {
            let sys = FakeSys::new(|c| fake_mklink(c).expect("mklink のみ"));
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: t.path().join("g/dotfiles"),
                    roots: Roots::from_home(&t.path().join("home")),
                    state_dir: t.path().join("state"),
                    host: parse(
                        "[tools]\nwindowsCodex = true\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n",
                        Path::new("h.toml"),
                        Groups::embedded().unwrap(),
                    )
                    .unwrap(),
                    sys: &sys,
                    out: &mut out,
                };
                CodexSkills.run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        };

        let (o, out) = run(Mode::Apply { force: false });
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        let codex = t.path().join("home/.codex");
        assert!(!is_link(&codex.join("skills/pjp-sample")));
        let md = std::fs::read_to_string(codex.join("skills/pjp-sample/SKILL.md")).unwrap();
        assert!(md.contains("CODEX") && !md.contains("@SKILL_DIR@"));
        assert!(!codex.join("skills/pjp-claude-only").exists());
        assert!(!codex.join("rules").exists());

        std::fs::remove_dir_all(t.path().join("g/agent-skills-private/skills/pjp-sample")).unwrap();
        let (o, out) = run(Mode::Apply { force: false });
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(!codex.join("skills/pjp-sample").exists());
        assert!(codex.join("skills/user-custom/SKILL.md").is_file());
    }
}
