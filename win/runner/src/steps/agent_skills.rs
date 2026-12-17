//! claude-agent-skills・agy-agent-skills・codex-agent-skills (order 51): 公開の skill 置き場 `agent-skills` (pollenjp/agent-skills) の
//! clone の `skills/` を、Claude Code・Antigravity (agy)・Codex CLI 向けにビルド展開して、それぞれの skill 置き場
//! (`~/.claude/skills`・`~/.gemini/config/skills`・`~/.codex/skills`) へ実体出力する。Linux の `nix/scripts/bootstrap-agent-skills.sh` に当たる。
//!
//! - clone は bootstrap (`Install-Bootstrap.ps1`) が作り、`dotfiles --self-update` が進める (無ければ資格情報なしで clone する。runner は clone を
//!   取得しない)。clone に `skills/` が無い (agent-skills の main がまだ skill を持たない) ときは配らず、前に配ったものも片付けない。場所は
//!   `AGENT_SKILLS_DIR` → dotfiles の clone の隣の `agent-skills` → 控え (`.local/state/dotfiles/agent-skills-dir`) の順に探し、控えに
//!   今の場所を書く (agent-skills-private の skill も、この控えから clone を探す)
//! - 道具の switch は各エージェントの switch (`windowsClaudeCode`・`windowsAgy`・`windowsCodex`)。agent-skills は public なので
//!   `privateSkills` によらない
//! - order 51: dotfiles の skill を配る `claude-files`・`agy-files`・`codex-files` と private の `*-skills` (50) の後。dotfiles か private から
//!   agent-skills へ移った skill を、それらが片付けた後に同じ apply で置く。skill を読む `claude-skill-overrides` (60) の前。
//!   `local-env` (50) より後なので、agent-skills の skill の `pjp-env.txt` が欄に載るのは次の apply から
//! - 配らない (⚠ で知らせる): dotfiles の `nix/files/claude/skills/` か agent-skills-private の `skills/` (`privateSkills` が on のホスト) に
//!   同じ名前がある skill (agent-skills の方が譲る。移した後に古い写しが残る事故を、黙って片方にせずに知らせる。ただし agent-skills-private の
//!   `SKILL.md` の metadata に `pjp-public-export: true` があれば、agent-skills の skill は private の正本から `pjp render export-public` で作った
//!   写し (意図した両持ち) なので、⚠ を出さずに 1 行知らせて配らない)・
//!   `.claude-plugin/plugin.json` を持つ skill (mod を兼ねる skill は dotfiles か agent-skills-private に置く)。agy と codex は、private の
//!   手順と同じ無効 skill (`agy_files::disabled_skills`) も配らない
//! - 実体展開・旧リンクの安全な移行・記録 (`%LOCALAPPDATA%\dotfiles\state\<id>.deployed.json`) による片付けは `skill_deploy`

use super::agy_files::disabled_skills;
use super::claude_skills::{clone_dir, read_state_line, sync_state_file};
use super::linker::{Linker, Source};
use super::skill_deploy;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::agent_render::{Agent, Visibility};
use crate::context::{Ctx, join_segments};
use crate::link::same_path;
use crate::record::Records;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// `Linker` に任せる種類 (`skills` は `skill_deploy` で実体展開する。agent-skills からは skills だけを配る)
pub const KINDS: [&str; 0] = [];
/// clone の場所の控え (ホームからの相対。Linux の bootstrap-agent-skills.sh と agent-skills-private の skill が読む)
pub const STATE_FILE_REL: &str = ".local/state/dotfiles/agent-skills-dir";
/// clone の置き場の名前 (dotfiles の clone の隣)
pub const CLONE_NAME: &str = "agent-skills";

/// agent-skills の clone (`AGENT_SKILLS_DIR` → dotfiles の clone の隣 → 控え → 隣の既定の場所)。
pub fn agent_skills_dir(ctx: &Ctx) -> PathBuf {
    if let Some(v) = ctx.sys.env("AGENT_SKILLS_DIR") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let sibling = ctx.sibling(CLONE_NAME);
    if sibling.is_dir() {
        return sibling;
    }
    if let Some(p) = read_state_line(&join_segments(&ctx.roots.user_profile, STATE_FILE_REL))
        && p.is_dir()
    {
        return p;
    }
    sibling
}

/// agent-skills の skill を 1 つのエージェントへ配る手順。
pub struct AgentSkills(pub Agent);

impl AgentSkills {
    fn id(&self) -> &'static str {
        match self.0 {
            Agent::Claude => "claude-agent-skills",
            Agent::Agy => "agy-agent-skills",
            Agent::Codex => "codex-agent-skills",
        }
    }

    /// 配り先の根 (`<根>/skills/<名前>`)
    fn dest_root(&self, home: &Path) -> PathBuf {
        match self.0 {
            Agent::Claude => home.join(".claude"),
            Agent::Agy => home.join(".gemini").join("config"),
            Agent::Codex => home.join(".codex"),
        }
    }
}

impl Step for AgentSkills {
    fn info(&self) -> StepInfo {
        let (title, tool) = match self.0 {
            Agent::Claude => (
                "agent-skills (public) の skill を claude 向けに展開して ~/.claude/skills/ へ配置する",
                "windowsClaudeCode",
            ),
            Agent::Agy => (
                "agent-skills (public) の skill を agy 向けに展開して ~/.gemini/config/skills/ へ配置する",
                "windowsAgy",
            ),
            Agent::Codex => (
                "agent-skills (public) の skill を codex 向けに展開して ~/.codex/skills/ へ配置する",
                "windowsCodex",
            ),
        };
        StepInfo {
            id: self.id(),
            order: 51,
            title,
            gate: Gate::Tool(tool),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let clone = agent_skills_dir(ctx);
        if !clone.is_dir() {
            ctx.say(format!(
                "!! agent-skills の clone がありません: {}",
                clone.display()
            ));
            return vec![Outcome::new(
                Kind::Manual,
                format!(
                    "agent-skills の clone が無い ({}) → dotfiles --self-update が clone する (bootstrap を流し直しても clone する)",
                    clone.display()
                ),
            )];
        }
        ctx.say(format!("clone: {}", clone.display()));
        if !clone.join("skills").is_dir() {
            // 消えたと読んで片付けると、前に配ったものが全部消える (merge の順の取り違えなど)
            let why = format!(
                "agent-skills の clone に skills/ が無い ({}) → 配らず、前に配ったものも残す。agent-skills の main に skill が入っているか確かめる",
                clone.display()
            );
            ctx.say(format!("!! {why}"));
            return vec![Outcome::new(Kind::Manual, why)];
        }
        let skip_skills = if self.0 == Agent::Claude {
            Vec::new()
        } else {
            match disabled_skills(ctx) {
                Ok(v) => v,
                Err(why) => {
                    ctx.say(format!("!! {why}"));
                    return vec![Outcome::new(Kind::Failed, why)];
                }
            }
        };
        let home = ctx.roots.user_profile.clone();
        let state_path = join_segments(&home, STATE_FILE_REL);
        let prev = read_state_line(&state_path).filter(|p| !same_path(p, &clone));
        let id = self.id();
        let record_path = ctx.state_dir.join(format!("{id}.deployed.json"));
        let records = match Records::load(&record_path) {
            Ok(r) => r,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![
                    Outcome::new(Kind::Failed, format!("{id} のコピーの記録が壊れている")).note(e),
                ];
            }
        };
        let root = self.dest_root(&home);
        let src = Source {
            root: clone.clone(),
            prev,
            foreign_suffix: None,
            kinds: &KINDS,
            skip_skills,
            select: None,
            origin: "clone",
            absorb: "agent-skills",
            step: id,
        };
        let mut w = Linker::new(src, root.clone(), mode, records);
        hold_conflicts(ctx, &mut w, &clone);
        skill_deploy::sync_skills(
            ctx,
            &mut w,
            self.0,
            Visibility::Public,
            &clone,
            &root.join("skills"),
        );
        w.run(ctx);
        let state = sync_state_file(ctx, &mut w, &state_path);
        w.finish(ctx, &record_path, state)
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        let record_path = ctx.state_dir.join(format!("{}.deployed.json", self.id()));
        skip_if_all_ok_with_record(force, check_outcomes, &record_path)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        match self.0 {
            Agent::Claude => &["claude-files", "claude-skills"],
            Agent::Agy => &["agy-files", "agy-skills"],
            Agent::Codex => &["codex-files", "codex-skills"],
        }
    }
}

/// agent-skills から配らない skill (dotfiles・agent-skills-private と同じ名前・mod を兼ねる skill) を、わけを添えて `w` に渡し、⚠ で知らせる。
fn hold_conflicts(ctx: &mut Ctx, w: &mut Linker, clone: &Path) {
    let skills = clone.join("skills");
    let Ok(entries) = std::fs::read_dir(&skills) else {
        return;
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let dotfiles = ctx.repo_path("nix/files/claude/skills");
    let private = ctx
        .host
        .tool("privateSkills")
        .then(|| clone_dir(ctx).join("skills"));
    for name in names {
        let src = skills.join(&name);
        if !src.join("SKILL.md").is_file() {
            continue;
        }
        let why = if dotfiles.join(&name).is_dir() {
            format!(
                "dotfiles にも同じ名前の skill がある ({})。agent-skills の方は配らない → どちらかから消す",
                dotfiles.join(&name).display()
            )
        } else if let Some(p) = private.as_ref().filter(|p| p.join(&name).is_dir()) {
            if exports_public(&p.join(&name)) {
                // 意図した両持ち (private の正本を private の手順が配る)。⚠ にせず、張らない行 (skill_deploy) だけを出す
                w.hold(
                    &name,
                    "agent-skills-private の正本 (metadata.pjp-public-export: true) を配る",
                );
                continue;
            }
            format!(
                "agent-skills-private にも同じ名前の skill がある ({})。agent-skills の方は配らない → どちらかから消す (両方に置くなら、agent-skills-private の SKILL.md の metadata に pjp-public-export: true を書き、agent-skills の方は pjp render export-public で作る)",
                p.join(&name).display()
            )
        } else if src.join(".claude-plugin").join("plugin.json").is_file() {
            "mod を兼ねる skill (.claude-plugin/plugin.json がある)。agent-skills からは配らない → dotfiles か agent-skills-private に置く"
                .to_string()
        } else {
            continue;
        };
        w.skip(ctx, format!("skills/{name} ({why})"));
        w.hold(&name, why);
    }
}

/// agent-skills-private の skill (`dir`) の `SKILL.md` に、public な写しを作る印 (`metadata.pjp-public-export: true`) があるか (読めない・
/// 印の値が読めないなら無いとする)。
fn exports_public(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("SKILL.md"))
        .ok()
        .is_some_and(|text| crate::agent_render::public_export(&text) == Ok(true))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - clone の skill を各エージェント向けに実体展開し (@SKILL_DIR@・条件ブロック・pjp-targets)、clone の場所を agent-skills-dir に書く。
    //!   check・dry-run は書かない
    //! - dotfiles と agent-skills-private (privateSkills が on のときだけ) と同じ名前の skill・mod を兼ねる skill は配らず、⚠ (manual) で知らせる。
    //!   agent-skills-private の SKILL.md に pjp-public-export: true がある両持ちは配らず、⚠ にしない (張らない行だけ)
    //!   前に配っていたら片付ける
    //! - agy と codex は無効 skill (pjp-t3-hub・devTracker が off なら pjp-dev-tracker・!(!devTracker && windowsCcPages) なら pjp-cc-pages-tracker) を配らない
    //! - clone から消えた skill は片付け、手で置いた skill には触らない
    //! - clone が無ければ manual (dotfiles --self-update を勧める)。clone に skills/ が無ければ manual で、前に配ったものを残す。
    //!   clone の場所は AGENT_SKILLS_DIR が隣より先に効く
    //! - 3 つの手順は order 51 で、同じ名前の skill を配る claude-files・agy-files・codex-files と private の手順 (50) の後、
    //!   claude-skill-overrides (60) の前。claude-files が前に置いたコピー (dotfiles から消えた skill) を片付けた後、同じ apply で置ける

    use super::*;
    use crate::host::{Groups, parse};
    use crate::link::is_link;
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir, fake_mklink};

    /// windowsAgy は /browser の前提 (windowsChrome・windowsNodejs) も要る
    const TOOLS: &str = "[tools]\nwindowsClaudeCode = true\nwindowsAgy = true\nwindowsChrome = true\nwindowsNodejs = true\nwindowsCodex = true\n";
    const PRIVATE_TOOLS: &str = "[tools]\nwindowsClaudeCode = true\nwindowsAgy = true\nwindowsChrome = true\nwindowsNodejs = true\nwindowsCodex = true\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n";

    struct Env {
        t: TempDir,
    }

    impl Env {
        fn new() -> Self {
            let t = TempDir::new("agent-skills");
            t.write("g/dotfiles/win/claude-code/skip-skills.txt", "# skip\n");
            t.write(
                "g/agent-skills/skills/pjp-pub/SKILL.md",
                "---\nname: pjp-pub\ndescription: p\n---\n\npath: @SKILL_DIR@/scripts/run.sh\n<!-- @agent: agy -->\nagy-body\n<!-- @else -->\nother-body\n<!-- @end -->\n",
            );
            t.write(
                "g/agent-skills/skills/pjp-pub/references/guide.md",
                "see @SKILL_DIR@/scripts/run.sh\n",
            );
            t.write("g/agent-skills/skills/pjp-pub/scripts/run.sh", "echo\n");
            t.write(
                "g/agent-skills/skills/pjp-claude-only/SKILL.md",
                "---\nname: pjp-claude-only\ndescription: c\nmetadata:\n  pjp-targets: claude\n---\n",
            );
            t.write(
                "g/agent-skills/skills/pjp-t3-hub/SKILL.md",
                "---\nname: pjp-t3-hub\ndescription: t\n---\n",
            );
            t.write(
                "g/agent-skills/skills/pjp-cc-pages-tracker/SKILL.md",
                "---\nname: pjp-cc-pages-tracker\ndescription: cc\n---\n",
            );
            t.write(
                "g/agent-skills/skills/pjp-clash-dot/SKILL.md",
                "---\nname: pjp-clash-dot\ndescription: d\n---\n",
            );
            t.write(
                "g/agent-skills/skills/pjp-clash-priv/SKILL.md",
                "---\nname: pjp-clash-priv\ndescription: p\n---\n",
            );
            t.write(
                "g/agent-skills/skills/pjp-mod/SKILL.md",
                "---\nname: pjp-mod\ndescription: m\n---\n",
            );
            t.write(
                "g/agent-skills/skills/pjp-mod/.claude-plugin/plugin.json",
                "{\"name\":\"pjp-mod\"}\n",
            );
            t.write("g/agent-skills/skills/README.md", "readme\n");
            t.write(
                "g/dotfiles/nix/files/claude/skills/pjp-clash-dot/SKILL.md",
                "---\nname: pjp-clash-dot\ndescription: dotfiles\n---\n",
            );
            t.write(
                "g/agent-skills-private/skills/pjp-clash-priv/SKILL.md",
                "---\nname: pjp-clash-priv\ndescription: private\n---\n",
            );
            // 両持ち: private の正本に印 (pjp-public-export: true) があり、agent-skills にはその写しがある
            t.write(
                "g/agent-skills/skills/pjp-dual/SKILL.md",
                "<!-- Generated by pjp render export-public; do not edit directly. -->\n",
            );
            t.write(
                "g/agent-skills-private/skills/pjp-dual/SKILL.md",
                "---\nname: pjp-dual\ndescription: private\nmetadata:\n  pjp-public-export: true\n---\n",
            );
            Env { t }
        }

        fn clone(&self) -> PathBuf {
            self.t.path().join("g").join("agent-skills")
        }

        fn home(&self, rel: &str) -> PathBuf {
            join_segments(&self.t.path().join("home"), rel)
        }

        fn run_with(
            &self,
            agent: Agent,
            tools: &str,
            env: &[(&str, &str)],
            mode: Mode,
        ) -> (Vec<Outcome>, String) {
            let mut sys = FakeSys::new(|c| fake_mklink(c).expect("mklink だけを打つ"));
            for (k, v) in env {
                sys = sys.with_env(k, v);
            }
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("g").join("dotfiles"),
                    roots: Roots::from_home(&self.t.path().join("home")),
                    state_dir: self.t.path().join("state"),
                    host: parse(tools, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
                    sys: &sys,
                    out: &mut out,
                };
                AgentSkills(agent).run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        }

        fn run(&self, agent: Agent, tools: &str, mode: Mode) -> (Vec<Outcome>, String) {
            self.run_with(agent, tools, &[], mode)
        }
    }

    fn kinds(o: &[Outcome]) -> Vec<Kind> {
        o.iter().map(|x| x.kind).collect()
    }

    fn apply() -> Mode {
        Mode::Apply { force: false }
    }

    #[test]
    fn deploys_to_each_agent_and_writes_state() {
        let e = Env::new();
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let (o, _) = e.run(Agent::Claude, PRIVATE_TOOLS, mode);
            assert_eq!(o[0].kind, Kind::Missing, "{mode:?} {o:?}");
            assert!(!e.home(".claude/skills").exists());
            assert!(!e.home(STATE_FILE_REL).exists());
        }
        let clone = e.clone();
        let skill_dir = agent_render_dir(&clone.join("skills").join("pjp-pub"));

        let (o, out) = e.run(Agent::Claude, PRIVATE_TOOLS, apply());
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        let md = std::fs::read_to_string(e.home(".claude/skills/pjp-pub/SKILL.md")).unwrap();
        assert!(
            md.contains(&format!("path: {skill_dir}/scripts/run.sh")),
            "{md}"
        );
        assert!(
            md.contains("other-body") && !md.contains("agy-body"),
            "{md}"
        );
        let guide =
            std::fs::read_to_string(e.home(".claude/skills/pjp-pub/references/guide.md")).unwrap();
        assert_eq!(guide, format!("see {skill_dir}/scripts/run.sh\n"));
        assert!(!e.home(".claude/skills/pjp-pub/scripts").exists());
        assert!(e.home(".claude/skills/pjp-claude-only/SKILL.md").is_file());
        assert!(
            e.home(".claude/skills/pjp-t3-hub/SKILL.md").is_file(),
            "claude は skillOverrides で隠すので配る"
        );
        assert!(!e.home(".claude/skills/README.md").exists());
        assert_eq!(
            std::fs::read_to_string(e.home(STATE_FILE_REL)).unwrap(),
            format!("{}\n", clone.display())
        );

        let (o, out) = e.run(Agent::Agy, PRIVATE_TOOLS, apply());
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        let md = std::fs::read_to_string(e.home(".gemini/config/skills/pjp-pub/SKILL.md")).unwrap();
        assert!(
            md.contains("agy-body") && !md.contains("other-body"),
            "{md}"
        );
        assert!(!e.home(".gemini/config/skills/pjp-claude-only").exists());
        assert!(
            !e.home(".gemini/config/skills/pjp-t3-hub").exists(),
            "無効 skill"
        );
        assert!(
            !e.home(".gemini/config/skills/pjp-cc-pages-tracker")
                .exists(),
            "windowsCcPages が off なので無効 skill"
        );

        let (o, out) = e.run(Agent::Codex, PRIVATE_TOOLS, apply());
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(e.home(".codex/skills/pjp-pub/SKILL.md").is_file());
        assert!(!e.home(".codex/skills/pjp-claude-only").exists());
        assert!(!e.home(".codex/skills/pjp-t3-hub").exists(), "無効 skill");
        assert!(
            !e.home(".codex/skills/pjp-cc-pages-tracker").exists(),
            "windowsCcPages が off なので無効 skill"
        );

        // devTracker = false && windowsCcPages = true なら agy・codex にも pjp-cc-pages-tracker を配る
        let cc_tools = format!("{TOOLS}windowsCcPages = true\n");
        let (o, out) = e.run(Agent::Agy, &cc_tools, apply());
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(
            e.home(".gemini/config/skills/pjp-cc-pages-tracker/SKILL.md")
                .is_file()
        );
        let (o, out) = e.run(Agent::Codex, &cc_tools, apply());
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(
            e.home(".codex/skills/pjp-cc-pages-tracker/SKILL.md")
                .is_file()
        );

        let (o, _) = e.run(Agent::Claude, PRIVATE_TOOLS, Mode::Check);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}");
    }

    /// agent_render が `@SKILL_DIR@` に書くパス (`/` 区切り)
    fn agent_render_dir(p: &Path) -> String {
        crate::agent_render::skill_dir_str(p)
    }

    #[test]
    fn holds_conflicts_and_mods_with_a_warning() {
        let e = Env::new();
        let (o, out) = e.run(Agent::Claude, PRIVATE_TOOLS, apply());
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}\n{out}");
        for name in ["pjp-clash-dot", "pjp-clash-priv", "pjp-mod"] {
            assert!(
                !e.home(&format!(".claude/skills/{name}")).exists(),
                "{name}"
            );
        }
        let notes = o[1].notes.join("\n");
        assert!(
            notes.contains("skills/pjp-clash-dot (dotfiles にも同じ名前の skill がある"),
            "{notes}"
        );
        assert!(
            notes.contains(
                "skills/pjp-clash-priv (agent-skills-private にも同じ名前の skill がある"
            ),
            "{notes}"
        );
        assert!(
            notes.contains("skills/pjp-mod (mod を兼ねる skill"),
            "{notes}"
        );
        // 印 (pjp-public-export: true) のある両持ちは配らないが、⚠ にはしない (張らない行だけ)
        assert!(!e.home(".claude/skills/pjp-dual").exists(), "{out}");
        assert!(!notes.contains("pjp-dual"), "{notes}");
        assert!(
            out.contains(
                "張らない (agent-skills-private の正本 (metadata.pjp-public-export: true) を配る): skills/pjp-dual"
            ),
            "{out}"
        );

        // privateSkills が off なら private の skill は配られないので、private と同じ名前も配る
        let e = Env::new();
        let (o, out) = e.run(Agent::Codex, TOOLS, apply());
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}\n{out}");
        assert!(e.home(".codex/skills/pjp-clash-priv/SKILL.md").is_file());
        assert!(!e.home(".codex/skills/pjp-clash-dot").exists());
    }

    #[test]
    fn prunes_gone_and_newly_held_skills_but_keeps_hand_made_ones() {
        let e = Env::new();
        e.t.write("home/.claude/skills/user-custom/SKILL.md", "mine\n");
        let (o, out) = e.run(Agent::Claude, TOOLS, apply());
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(e.home(".claude/skills/pjp-pub/SKILL.md").is_file());
        assert!(e.home(".claude/skills/pjp-clash-priv/SKILL.md").is_file());

        // clone から消えた skill と、private を使い始めて同じ名前になった skill は片付ける
        std::fs::remove_dir_all(e.clone().join("skills").join("pjp-pub")).unwrap();
        let (o, out) = e.run(Agent::Claude, PRIVATE_TOOLS, apply());
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(!e.home(".claude/skills/pjp-pub").exists(), "{out}");
        assert!(!e.home(".claude/skills/pjp-clash-priv").exists(), "{out}");
        assert_eq!(
            std::fs::read_to_string(e.home(".claude/skills/user-custom/SKILL.md")).unwrap(),
            "mine\n"
        );
    }

    #[test]
    fn missing_clone_is_manual_and_env_wins_over_sibling() {
        let e = Env::new();
        let other = e.t.path().join("elsewhere");
        e.t.write(
            "elsewhere/skills/pjp-env/SKILL.md",
            "---\nname: pjp-env\ndescription: e\n---\n",
        );
        let other_s = other.to_string_lossy().into_owned();
        let (o, out) = e.run_with(
            Agent::Claude,
            TOOLS,
            &[("AGENT_SKILLS_DIR", &other_s)],
            apply(),
        );
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(e.home(".claude/skills/pjp-env/SKILL.md").is_file());
        assert!(!e.home(".claude/skills/pjp-pub").exists());

        std::fs::remove_dir_all(e.clone()).unwrap();
        std::fs::remove_file(e.home(STATE_FILE_REL)).unwrap();
        let (o, _) = e.run(Agent::Codex, TOOLS, apply());
        assert_eq!(kinds(&o), vec![Kind::Manual], "{o:?}");
        assert!(o[0].text.contains("dotfiles --self-update"), "{o:?}");
        assert!(!e.home(".codex").exists());
    }

    #[test]
    fn clone_without_skills_dir_keeps_previous_copies() {
        let e = Env::new();
        let (o, out) = e.run(Agent::Claude, TOOLS, apply());
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(e.home(".claude/skills/pjp-pub/SKILL.md").is_file());

        // agent-skills の main がまだ skill を持たない clone (skills/ が無い)
        std::fs::remove_dir_all(e.clone().join("skills")).unwrap();
        let (o, out) = e.run(Agent::Claude, TOOLS, apply());
        assert_eq!(kinds(&o), vec![Kind::Manual], "{o:?}\n{out}");
        assert!(o[0].text.contains("skills/ が無い"), "{o:?}");
        assert!(
            e.home(".claude/skills/pjp-pub/SKILL.md").is_file(),
            "前に配ったものは残す"
        );
    }

    #[test]
    fn migrates_copies_left_by_claude_files_in_one_apply() {
        // claude-files (dotfiles の skill) が前に置いたコピーの skill が dotfiles から消え、agent-skills に移ったとき
        let e = Env::new();
        e.t.write(
            "g/dotfiles/nix/files/claude/skills/pjp-pub/SKILL.md",
            "---\nname: pjp-pub\ndescription: dotfiles の写し\n---\n\npath: @SKILL_DIR@/scripts/run.sh\n",
        );
        // claude-files が読む CLAUDE.md の元と、hook の口に写す runner の exe
        e.t.write("g/dotfiles/win/claude-code/CLAUDE.windows.md", "# 指示\n");
        e.t.write("g/dotfiles/nix/files/agents/INSTRUCTIONS.md", "## 言語\n");
        e.t.write("exe/dotfiles-win.exe", "EXE");
        let exe = e.t.path().join("exe").join("dotfiles-win.exe");
        let run_step = |step: &dyn Step| {
            let sys = FakeSys::new(|c| fake_mklink(c).expect("mklink だけを打つ")).with_exe(&exe);
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: e.t.path().join("g").join("dotfiles"),
                    roots: Roots::from_home(&e.t.path().join("home")),
                    state_dir: e.t.path().join("state"),
                    host: parse(TOOLS, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
                    sys: &sys,
                    out: &mut out,
                };
                step.run(&mut ctx, apply())
            };
            (o, String::from_utf8(out).unwrap())
        };
        let files = super::super::claude_files::ClaudeFiles;
        let (o, out) = run_step(&files);
        assert!(o.iter().all(|x| x.kind == Kind::Ok), "{o:?}\n{out}");
        let md = std::fs::read_to_string(e.home(".claude/skills/pjp-pub/SKILL.md")).unwrap();
        assert!(md.contains("dotfiles の写し"), "{md}");

        // dotfiles から消し、同じ apply の順 (claude-files → claude-agent-skills) で流す
        std::fs::remove_dir_all(
            e.t.path()
                .join("g/dotfiles/nix/files/claude/skills/pjp-pub"),
        )
        .unwrap();
        let (o, out) = run_step(&files);
        assert!(o.iter().all(|x| x.kind == Kind::Ok), "{o:?}\n{out}");
        let (o, out) = run_step(&AgentSkills(Agent::Claude));
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        let md = std::fs::read_to_string(e.home(".claude/skills/pjp-pub/SKILL.md")).unwrap();
        assert!(
            !md.contains("dotfiles の写し") && !is_link(&e.home(".claude/skills/pjp-pub")),
            "{md}"
        );

        // 一覧の順: 3 つとも order 51 で、files・private の手順 (50) の後、skill の見え方 (60) の前
        let ids: Vec<(u16, &str)> = crate::steps::all()
            .iter()
            .map(|s| (s.info().order, s.info().id))
            .collect();
        let at = |id: &str| ids.iter().position(|(_, i)| *i == id).unwrap();
        for (agent, files, private) in [
            ("claude-agent-skills", "claude-files", "claude-skills"),
            ("agy-agent-skills", "agy-files", "agy-skills"),
            ("codex-agent-skills", "codex-files", "codex-skills"),
        ] {
            assert_eq!(ids[at(agent)].0, 51, "{agent}");
            assert!(at(files) < at(agent) && at(private) < at(agent), "{ids:?}");
            assert!(at(agent) < at("claude-skill-overrides"), "{ids:?}");
        }
    }
}
