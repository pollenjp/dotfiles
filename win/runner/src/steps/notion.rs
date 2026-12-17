//! notion (order 50): Notion へ書く skill の宛先を、ホストの値の `[notion]` (旧 `[claude.notion]` も受理) から
//! `~/.local/state/dotfiles/notion.json` に書く (Linux の home/modules/agents.nix が `dotfiles.notion` から書くのと同じ中身)。
//! 読むのは agent-skills-private の pjp-notion-profile (Python の notion_profile.py と Rust の `pjp notion-profile`)。
//! どちらもホームからの固定の場所で読み、`XDG_STATE_HOME` を見ない。
//!
//! 旧ファイル `~/.local/state/dotfiles/claude-notion.json` が残っていれば、apply で削除する。
//!
//! dotfiles が持つ生成物なので、違えば書き直す (`generated::sync`。dotfiles-private の docs/adr/064_win_w02_claude_skills_hub_*)。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, generated, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::report::Kind;

/// 置き先 (ホームからの相対)
pub const REL: &str = ".local/state/dotfiles/notion.json";
/// 改名前の旧ファイル (apply で削除)
pub const LEGACY_REL: &str = ".local/state/dotfiles/claude-notion.json";

pub struct Notion;

impl Step for Notion {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "notion",
            order: 50,
            title: "Notion へ書く skill の宛先 (~/.local/state/dotfiles/notion.json) をホストの値の [notion] から書く",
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
        let desired = ctx.host.notion.json();
        let mut o = generated::sync(ctx, mode, &path, desired.as_bytes(), "notion.json");
        if ctx.host.notion.profile.is_none() {
            o = o.note("このマシンの既定のプロファイルが無い (ホストの値の [notion] profile)。宛先の規則に当たらない repo と repo の外 (ハブ ~/h など) では、Notion へ書く skill が止まる");
        }
        let mut rows = vec![o];
        let legacy = join_segments(&ctx.roots.user_profile, LEGACY_REL);
        if legacy.exists() || legacy.is_symlink() {
            match mode {
                Mode::Check => {
                    rows.push(Outcome::new(
                        Kind::Fix,
                        "旧 claude-notion.json が残っている → apply で削除する",
                    ));
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!("[dry-run] 旧 {} を削除する", legacy.display()));
                    rows.push(Outcome::new(
                        Kind::Fix,
                        "旧 claude-notion.json が残っている → apply で削除する",
                    ));
                }
                Mode::Apply { .. } => match std::fs::remove_file(&legacy) {
                    Ok(()) => {
                        ctx.say(format!("旧 {} を削除しました", legacy.display()));
                        rows.push(Outcome::new(Kind::Ok, "旧 claude-notion.json を削除した"));
                    }
                    Err(e) => {
                        ctx.say(format!("!! 旧 {} を削除できません ({e})", legacy.display()));
                        rows.push(Outcome::new(
                            Kind::Failed,
                            format!("旧 claude-notion.json を削除できない ({e})"),
                        ));
                    }
                },
            }
        }
        rows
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
    //! - ホストの値の `[notion]` (および後方互換の `[claude.notion]`) の profile が入った JSON を `notion.json` に書き、同じなら揃っている
    //! - profile が無ければ、Notion へ書く skill が止まりうることを添える
    //! - 旧 `claude-notion.json` が残っていれば check/dry-run は Fix を出し、apply で削除する

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::report::Kind;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn run_all(t: &TempDir, host: &str, mode: Mode) -> Vec<Outcome> {
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
            sys: &sys,
            out: &mut out,
        };
        Notion.run(&mut ctx, mode)
    }

    fn run(t: &TempDir, host: &str, mode: Mode) -> Outcome {
        run_all(t, host, mode).remove(0)
    }

    #[test]
    fn writes_the_host_values() {
        let t = TempDir::new("notion");
        let host = "[notion]\nprofile = \"personal\"\n";
        let p = t
            .path()
            .join("home")
            .join(".local")
            .join("state")
            .join("dotfiles")
            .join("notion.json");
        assert_eq!(run(&t, host, Mode::Check).kind, Kind::Missing);
        assert!(!p.exists());
        let o = run(&t, host, Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(o.notes.is_empty());
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "{\"override\":{},\"profile\":\"personal\",\"routes\":{}}\n"
        );
        assert_eq!(run(&t, host, Mode::Check).kind, Kind::Ok);
        assert_eq!(
            Notion.info().gate,
            Gate::AnyTool(&[
                "windowsClaudeCode",
                "windowsAgy",
                "windowsCodex",
                "privateSkills",
            ])
        );
        assert!(Notion.info().ported);
    }

    #[test]
    fn notes_when_no_profile() {
        let t = TempDir::new("notion-null");
        let o = run(&t, "", Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Ok);
        assert!(o.notes[0].contains("[notion] profile"), "{o:?}");
    }

    #[test]
    fn removes_legacy_claude_notion_json_on_apply() {
        let t = TempDir::new("notion-legacy");
        let host = "[notion]\nprofile = \"personal\"\n";
        let state = t
            .path()
            .join("home")
            .join(".local")
            .join("state")
            .join("dotfiles");
        std::fs::create_dir_all(&state).unwrap();
        let legacy = state.join("claude-notion.json");
        std::fs::write(&legacy, "{\"profile\":\"personal\"}\n").unwrap();

        let rows = run_all(&t, host, Mode::Check);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].kind, Kind::Missing);
        assert_eq!(rows[1].kind, Kind::Fix);
        assert!(legacy.exists());

        let rows = run_all(&t, host, Mode::DryRun { force: false });
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[1].kind, Kind::Fix);
        assert!(legacy.exists());

        let rows = run_all(&t, host, Mode::Apply { force: false });
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].kind, Kind::Ok);
        assert_eq!(rows[1].kind, Kind::Ok);
        assert!(!legacy.exists());
        assert!(state.join("notion.json").is_file());

        let rows = run_all(&t, host, Mode::Check);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].kind, Kind::Ok);
    }
}
