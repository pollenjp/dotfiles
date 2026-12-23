//! codex-files (order 50): dotfiles の Codex CLI 設定のファイルを Windows の `%USERPROFILE%\.codex\` と
//! `%LOCALAPPDATA%\dotfiles\bin\` へ置く。Linux の `nix/home/modules/codex.nix` に当たる。
//!
//! | 置くもの | 置き方 |
//! | --- | --- |
//! | `%USERPROFILE%\.codex\AGENTS.md` | `win/codex/AGENTS.windows.md` + `nix/files/agents/INSTRUCTIONS.md` (+ `devTracker` なら `INSTRUCTIONS.dev-tracker.md`、それ以外で `windowsCcPages` なら `INSTRUCTIONS.cc-pages-tracker.md`) を `codex` 向けにレンダリング。32,768 bytes 上限を検査し、記録つきコピーで配置 |
//! | `%USERPROFILE%\.codex\skills\` | `nix/files/claude/skills/` のうち `README.md`・`win/claude-code/skip-skills.txt`・`pjp-t3-hub`・(!`devTracker` なら `pjp-dev-tracker`)・(!`(!devTracker && windowsCcPages)` なら `pjp-cc-pages-tracker`)・`pjp-targets` 対象外を除いた公開 skill を実体ファイルとして展開配置 |
//! | `%USERPROFILE%\.codex\hooks\dotfiles-codex.exe` | この runner の exe の写し (`codex-hook` の口) |
//! | `%LOCALAPPDATA%\dotfiles\bin\codex-git.exe` | この runner の exe の写し (`GIT_CONFIG_*` と `GCM_INTERACTIVE=never` を渡して `codex.exe` を起動するラッパー)。置き場をユーザー PATH の末尾へ追加 |

use super::agy_files::{disabled_skills, plan_base_skills, sync_exe, worse_kind};
use super::claude_accounts::{self, BIN_DIR_REL, PathState};
use super::linker::{Linker, Source};
use super::skill_deploy;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::agent_render::{self, Agent, Visibility};
use crate::context::{Ctx, join_segments};
use crate::record::Records;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// `Linker` に任せる種類 (`skills` は `skill_deploy` で実体展開)
pub const KINDS: [&str; 0] = [];
/// コピーの記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "codex-files.deployed.json";
/// Windows の AGENTS.md の冒頭
pub const WINDOWS_HEAD: &str = "win/codex/AGENTS.windows.md";
/// Codex CLI のグローバル AGENTS.md の上限バイト数 (project_doc_max_bytes 既定)
pub const MAX_AGENTS_BYTES: usize = 32_768;
/// hook の口の exe 名
pub const HOOK_EXE: &str = "dotfiles-codex.exe";
/// git 環境変数付きラッパーの exe 名
pub const LAUNCHER_EXE: &str = "codex-git.exe";
/// PATH に足したときに添える案内
const NEW_TERMINAL: &str = "PATH は新しい端末から効く。新しい PowerShell で x / codex-git を打つ";

/// runner が写す Codex CLI の hook の口 (`%USERPROFILE%\.codex\hooks\dotfiles-codex.exe`)
pub fn hook_exe(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .user_profile
        .join(".codex")
        .join("hooks")
        .join(HOOK_EXE)
}

/// runner が写す `codex-git.exe` (`%LOCALAPPDATA%\dotfiles\bin\codex-git.exe`)
pub fn launcher_exe(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, BIN_DIR_REL).join(LAUNCHER_EXE)
}

pub struct CodexFiles;

impl Step for CodexFiles {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "codex-files",
            order: 50,
            title: "dotfiles の AGENTS.md・公開 skill (実体展開)・hook の口 (dotfiles-codex.exe)・codex-git.exe を ~/.codex/ 等へ置く",
            gate: Gate::Tool("windowsCodex"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let root = ctx.repo_path("nix/files/claude");
        ctx.say(format!("dotfiles: {}", root.display()));
        let record_path = ctx.state_dir.join(RECORD_FILE);
        let records = match Records::load(&record_path) {
            Ok(r) => r,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![
                    Outcome::new(Kind::Failed, "codex-files のコピーの記録が壊れている").note(e),
                ];
            }
        };
        let skip_skills = match disabled_skills(ctx) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {why}"));
                return vec![Outcome::new(Kind::Failed, why)];
            }
        };
        let codex = ctx.roots.user_profile.join(".codex");
        let src = Source {
            root: root.clone(),
            prev: None,
            foreign_suffix: Some("nix/files/claude"),
            kinds: &KINDS,
            skip_skills,
            select: None,
            origin: "clone",
            absorb: "dotfiles",
            step: "codex-files",
        };
        let mut w = Linker::new(src, codex.clone(), mode, records);
        plan_base_skills(ctx, &mut w, &root, &codex);
        match agents_md(
            ctx.repo.as_path(),
            ctx.host.tool("devTracker"),
            ctx.host.tool("windowsCcPages"),
            agent_render::host_of(&ctx.host),
        ) {
            Ok(bytes) => w.copy_bytes(ctx, &bytes, &codex.join("AGENTS.md"), "AGENTS.md"),
            Err(why) => w.fail(ctx, why),
        }
        skill_deploy::sync_skills(
            ctx,
            &mut w,
            Agent::Codex,
            Visibility::Public,
            &root,
            &codex.join("skills"),
        );
        w.run(ctx);

        let hook_kind = sync_exe(ctx, mode, &hook_exe(ctx), "hook の口");
        let launcher_kind = sync_exe(ctx, mode, &launcher_exe(ctx), "codex-git ラッパー");
        let bin_dir = join_segments(&ctx.roots.local_app_data, BIN_DIR_REL);
        let (path_kind, path_note) = match claude_accounts::sync_user_path(ctx, mode, &bin_dir) {
            Ok(PathState::Listed) => (None, None),
            Ok(PathState::ToAdd) => (Some(Kind::Missing), None),
            Ok(PathState::Added) => (None, Some(NEW_TERMINAL.to_string())),
            Err(e) => {
                ctx.say(format!("!! {e}"));
                (Some(Kind::Failed), Some(e))
            }
        };

        let extra = worse_kind(worse_kind(hook_kind, launcher_kind), path_kind);
        let mut out = w.finish(ctx, &record_path, extra);
        if let Some(note) = path_note
            && let Some(first) = out.first_mut()
        {
            first.notes.push(note);
        }
        out
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        skip_if_all_ok_with_record(force, check_outcomes, &ctx.state_dir.join(RECORD_FILE))
    }
}

/// Windows の `~/.codex/AGENTS.md` の中身を組み立てる。改行は LF に揃え、32,768 bytes 上限を検査する (dotfiles の共通指示なので public)。
/// タスク管理節は 3 択: `dev_tracker` が true なら dev-tracker、false かつ `cc_pages` が true なら cc-pages-tracker、どちらも false なら連結なし。
pub fn agents_md(
    repo: &Path,
    dev_tracker: bool,
    cc_pages: bool,
    host: agent_render::Host,
) -> Result<Vec<u8>, String> {
    let path = |rel: &str| join_segments(repo, rel);
    let tracker = if dev_tracker {
        Some(path("nix/files/agents/INSTRUCTIONS.dev-tracker.md"))
    } else if cc_pages {
        Some(path("nix/files/agents/INSTRUCTIONS.cc-pages-tracker.md"))
    } else {
        None
    };
    let out = agent_render::compose_instructions_files(
        &path(WINDOWS_HEAD),
        &path("nix/files/agents/INSTRUCTIONS.md"),
        tracker.as_deref(),
        &agent_render::instructions_options(Agent::Codex, host),
    )?;
    let bytes = out.into_bytes();
    if bytes.len() > MAX_AGENTS_BYTES {
        return Err(format!(
            "生成された AGENTS.md が {MAX_AGENTS_BYTES} bytes を超えている ({} bytes)",
            bytes.len()
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - AGENTS.md は Windows 冒頭 + INSTRUCTIONS.md (+ devTracker / windowsCcPages の 3 択タスク管理節) を codex 向けに展開し、32,768 bytes 上限を検査する
    //! - 本物の repo のファイルから 32,768 bytes 以下で組み立てられる
    //! - 公開 skill は ~/.codex/skills/ へ実体展開され、pjp-pack-hc (Codex に配らない入口)・pjp-t3-hub・skip-skills.txt は入らない
    //! - dotfiles-codex.exe と codex-git.exe が写される

    use super::*;
    use crate::host::{Groups, parse};
    use crate::link::is_link;
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir, fake_mklink};

    #[test]
    fn real_repo_codex_agents_md_is_under_limit() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let without = agents_md(&repo, false, false, agent_render::Host::default()).unwrap();
        let with_dt = agents_md(&repo, true, false, agent_render::Host::default()).unwrap();
        let with_cc = agents_md(&repo, false, true, agent_render::Host::default()).unwrap();
        assert!(without.len() <= MAX_AGENTS_BYTES);
        assert!(with_dt.len() <= MAX_AGENTS_BYTES);
        assert!(with_cc.len() <= MAX_AGENTS_BYTES);
        assert!(!without.starts_with(b"---"));
        assert!(!String::from_utf8_lossy(&with_dt).contains("<!-- @agent:"));
        assert!(String::from_utf8_lossy(&with_dt).contains("pjp-dev-tracker"));
        assert!(String::from_utf8_lossy(&with_cc).contains("pjp-cc-pages-tracker"));
        assert!(!String::from_utf8_lossy(&with_cc).contains("pjp-dev-tracker"));
        assert!(!String::from_utf8_lossy(&without).contains("## タスク管理"));
    }

    #[test]
    fn deploys_codex_files_and_exes() {
        let t = TempDir::new("codex-files");
        t.write(
            "g/dotfiles/win/codex/AGENTS.windows.md",
            "# 指示\n\nCodex 冒頭\n",
        );
        t.write(
            "g/dotfiles/win/claude-code/skip-skills.txt",
            "# skip\npjp-linux-only\n",
        );
        t.write(
            "g/dotfiles/nix/files/agents/INSTRUCTIONS.md",
            "## 共通\n\n<!-- @agent: codex -->\nCODEX\n<!-- @end -->\n",
        );
        t.write(
            "g/dotfiles/nix/files/agents/INSTRUCTIONS.dev-tracker.md",
            "## タスク管理\n\nチケット\n",
        );
        t.write(
            "g/dotfiles/nix/files/agents/INSTRUCTIONS.cc-pages-tracker.md",
            "## タスク管理\n\ncc-pages\n",
        );
        t.write(
            "g/dotfiles/nix/files/claude/skills/pjp-a/SKILL.md",
            "---\nname: pjp-a\ndescription: a\n---\n\npath: @SKILL_DIR@/scripts/a.sh\n",
        );
        t.write(
            "g/dotfiles/nix/files/claude/skills/pjp-claude-only/SKILL.md",
            "---\nname: pjp-claude-only\ndescription: c\nmetadata:\n  pjp-targets: claude\n---\n",
        );
        t.write(
            "g/dotfiles/nix/files/claude/skills/pjp-t3-hub/SKILL.md",
            "---\nname: pjp-t3-hub\ndescription: t3\n---\n",
        );
        t.write("exe/dotfiles-win.exe", "EXE1");

        let home = t.path().join("home");
        let bin = join_segments(&Roots::from_home(&home).local_app_data, BIN_DIR_REL);
        let bin_str = bin.to_string_lossy().into_owned();
        let sys = FakeSys::new(move |c| {
            if let Some(r) = fake_mklink(c) {
                return r;
            }
            RunResult {
                exit: Exit::Code(0),
                output: vec![
                    "kind=ExpandString".to_string(),
                    format!("raw=C:\\Windows;{bin_str}"),
                ],
            }
        })
        .with_program("pwsh", "pwsh")
        .with_exe(&t.path().join("exe/dotfiles-win.exe"));

        let mut out = Vec::new();
        let o = {
            let mut ctx = Ctx {
                repo: t.path().join("g/dotfiles"),
                roots: Roots::from_home(&home),
                state_dir: t.path().join("state"),
                host: parse(
                    "[tools]\nwindowsCodex = true\n",
                    Path::new("h.toml"),
                    Groups::embedded().unwrap(),
                )
                .unwrap(),
                sys: &sys,
                out: &mut out,
            };
            CodexFiles.run(&mut ctx, Mode::Apply { force: false })
        };
        assert_eq!(o.len(), 1, "{o:?}");
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}");
        let codex = home.join(".codex");
        let md = std::fs::read_to_string(codex.join("AGENTS.md")).unwrap();
        assert!(md.contains("CODEX"));
        assert!(!is_link(&codex.join("skills/pjp-a")));
        assert!(codex.join("skills/pjp-a/SKILL.md").is_file());
        assert!(!codex.join("skills/pjp-claude-only").exists());
        assert!(!codex.join("skills/pjp-t3-hub").exists());
        assert_eq!(
            std::fs::read(codex.join("hooks/dotfiles-codex.exe")).unwrap(),
            b"EXE1"
        );
        assert_eq!(std::fs::read(bin.join(LAUNCHER_EXE)).unwrap(), b"EXE1");

        // 32,768 bytes 超過はエラー
        let huge = format!("## 共通\n\n{}\n", "a".repeat(33_000));
        t.write("g/dotfiles/nix/files/agents/INSTRUCTIONS.md", &huge);
        assert!(
            agents_md(
                &t.path().join("g/dotfiles"),
                false,
                false,
                agent_render::Host::default()
            )
            .unwrap_err()
            .contains("32768")
        );
    }
}
