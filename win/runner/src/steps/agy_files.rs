//! agy-files (order 50): dotfiles の Antigravity (`agy`) 設定のファイルを Windows の `%USERPROFILE%\.gemini\` と
//! `%LOCALAPPDATA%\dotfiles\bin\` へ置く。Linux の `nix/home/modules/agy.nix` に当たる。
//!
//! | 置くもの | 置き方 |
//! | --- | --- |
//! | `%USERPROFILE%\.gemini\AGENTS.md` | `win/agy/AGENTS.windows.md` (Windows の冒頭) + 空行 + `nix/files/claude/CLAUDE.md` の最初の「## 」の行から後ろ (+ `devTracker` が true なら空行と `CLAUDE.dev-tracker.md`)。24,000 bytes 上限を検査し、記録つきコピーで配置 |
//! | `%USERPROFILE%\.gemini\config\skills\` | `nix/files/claude/skills/` のうち `README.md`・`win/claude-code/skip-skills.txt`・`pjp-t3-hub`・(!`devTracker` なら `pjp-dev-tracker`) を除いた公開 skill を junction で配置。`groups.json` の `skills` 依存を満たさないものは張らず、以前張ったものは外す |
//! | `%USERPROFILE%\.gemini\config\hooks\dotfiles-agy.exe` | この runner の exe の写し (`agy-hook` / `agy-statusline` の口) |
//! | `%LOCALAPPDATA%\dotfiles\bin\agy-git.exe` | この runner の exe の写し (`GIT_CONFIG_*` と `GCM_INTERACTIVE=never` を渡して `agy.exe` を起動するラッパー)。置き場をユーザー PATH の末尾へ追加 |

use super::claude_accounts::{self, BIN_DIR_REL, PathState};
use super::claude_files::replace_file;
use super::claude_skills::clone_dir;
use super::linker::{Linker, Source};
use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::link::{is_under, link_target};
use crate::record::Records;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// つなぐ種類
pub const KINDS: [&str; 1] = ["skills"];
/// コピーの記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "agy-files.deployed.json";
/// Windows の AGENTS.md の冒頭
pub const WINDOWS_HEAD: &str = "win/agy/AGENTS.windows.md";
/// Windows に張らない skill の一覧 (Claude Code と共有)
pub const SKIP_SKILLS: &str = "win/claude-code/skip-skills.txt";
/// Antigravity のグローバル AGENTS.md の上限バイト数
pub const MAX_AGENTS_BYTES: usize = 24_000;
/// hook / statusLine の口の exe 名
pub const HOOK_EXE: &str = "dotfiles-agy.exe";
/// git 環境変数付きラッパーの exe 名
pub const LAUNCHER_EXE: &str = "agy-git.exe";
/// claude-skills の片付けの PR まで、同じ名前の土台の skill を claude-skills の写しに譲るわけ
const YIELD: &str = "claude-skills の写しを使う。claude-skills の片付けの PR まで";
/// PATH に足したときに添える案内
const NEW_TERMINAL: &str = "PATH は新しい端末から効く。新しい PowerShell で a / agy-git を打つ";

/// runner が写す Antigravity の hook / statusLine の口 (`%USERPROFILE%\.gemini\config\hooks\dotfiles-agy.exe`)
pub fn hook_exe(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .user_profile
        .join(".gemini")
        .join("config")
        .join("hooks")
        .join(HOOK_EXE)
}

/// runner が写す `agy-git.exe` (`%LOCALAPPDATA%\dotfiles\bin\agy-git.exe`)
pub fn launcher_exe(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, BIN_DIR_REL).join(LAUNCHER_EXE)
}

/// 無効 skill をまとめた skip 一覧を返す (skip-skills.txt + 常時無効の pjp-t3-hub + !devTracker 時の pjp-dev-tracker)。
pub fn disabled_skills(ctx: &Ctx) -> Result<Vec<String>, String> {
    let skip_path = ctx.repo_path(SKIP_SKILLS);
    let text = std::fs::read_to_string(&skip_path)
        .map_err(|e| format!("{} が読めない ({e})", skip_path.display()))?;
    let mut list: Vec<String> = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    if !list.iter().any(|s| s == "pjp-t3-hub") {
        list.push("pjp-t3-hub".to_string());
    }
    if !ctx.host.tool("devTracker") && !list.iter().any(|s| s == "pjp-dev-tracker") {
        list.push("pjp-dev-tracker".to_string());
    }
    Ok(list)
}

pub struct AgyFiles;

impl Step for AgyFiles {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-files",
            order: 50,
            title: "dotfiles の AGENTS.md・公開 skill・hook の口 (dotfiles-agy.exe)・agy-git.exe を ~/.gemini/ 等へ置く",
            gate: Gate::Tool("windowsAgy"),
            ported: true,
            windows_only: true,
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
                    Outcome::new(Kind::Failed, "agy-files のコピーの記録が壊れている").note(e),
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
        let gemini = ctx.roots.user_profile.join(".gemini");
        let gemini_config = gemini.join("config");
        let src = Source {
            root: root.clone(),
            prev: None,
            foreign_suffix: Some("nix/files/claude"),
            kinds: &KINDS,
            skip_skills,
            select: None,
            origin: "clone",
            absorb: "dotfiles",
            step: "agy-files",
        };
        let mut w = Linker::new(src, gemini_config.clone(), mode, records);
        plan_base_skills(ctx, &mut w, &root, &gemini_config);
        match agents_md(ctx.repo.as_path(), ctx.host.tool("devTracker")) {
            Ok(bytes) => w.copy_bytes(ctx, &bytes, &gemini.join("AGENTS.md"), "AGENTS.md"),
            Err(why) => w.fail(ctx, why),
        }
        w.run(ctx);

        let hook_kind = sync_exe(ctx, mode, &hook_exe(ctx), "hook の口");
        let launcher_kind = sync_exe(ctx, mode, &launcher_exe(ctx), "agy-git ラッパー");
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
}

fn worse_kind(a: Option<Kind>, b: Option<Kind>) -> Option<Kind> {
    match (a, b) {
        (Some(Kind::Failed), _) | (_, Some(Kind::Failed)) => Some(Kind::Failed),
        (Some(Kind::Fix), _) | (_, Some(Kind::Fix)) => Some(Kind::Fix),
        (Some(Kind::Missing), _) | (_, Some(Kind::Missing)) => Some(Kind::Missing),
        (Some(x), _) => Some(x),
        (None, y) => y,
    }
}

/// skill の依存の表 (`groups.json` の skills) にある skill (ハブと子の土台) の張り方を `w` に渡す。
fn plan_base_skills(ctx: &Ctx, w: &mut Linker, root: &Path, gemini_config: &Path) {
    let clone = clone_dir(ctx).join("skills");
    let private = ctx.host.tool("claudePrivateSkills");
    for name in ctx.host.table_skills() {
        if !root.join("skills").join(name).is_dir() {
            continue;
        }
        let off = ctx.host.skill_off_tools(name);
        if !off.is_empty() {
            w.hold(
                name,
                format!(
                    "このホストでは使わない。skill の依存の表の {} が off",
                    off.join("・")
                ),
            );
            continue;
        }
        let theirs = clone.join(name);
        let to_clone = link_target(&gemini_config.join("skills").join(name))
            .is_some_and(|t| is_under(&t, &clone) && t.exists());
        if to_clone || (private && theirs.join("SKILL.md").is_file()) {
            w.hold(name, YIELD);
        } else {
            w.adopt_dangling(theirs);
        }
    }
}

/// Windows の `~/.gemini/AGENTS.md` の中身を組み立てる。改行は LF に揃え、24,000 bytes 上限を検査する。
pub fn agents_md(repo: &Path, dev_tracker: bool) -> Result<Vec<u8>, String> {
    let read = |rel: &str| -> Result<String, String> {
        let p = join_segments(repo, rel);
        std::fs::read_to_string(&p)
            .map(|t| t.replace("\r\n", "\n"))
            .map_err(|e| format!("{} が読めない ({e})", p.display()))
    };
    let head = read(WINDOWS_HEAD)?;
    let common = read("nix/files/claude/CLAUDE.md")?;
    let at = if common.starts_with("## ") {
        Some(0)
    } else {
        common.find("\n## ").map(|i| i + 1)
    };
    let Some(at) = at else {
        return Err(
            "nix/files/claude/CLAUDE.md に「## 」で始まる行が無い (その行より前を Windows の冒頭に差し替える)"
                .to_string(),
        );
    };
    let mut out = head;
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&common[at..]);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if dev_tracker {
        out.push('\n');
        out.push_str(&read("nix/files/claude/CLAUDE.dev-tracker.md")?);
    }
    let bytes = out.into_bytes();
    if bytes.len() > MAX_AGENTS_BYTES {
        return Err(format!(
            "生成された AGENTS.md が {MAX_AGENTS_BYTES} bytes を超えている ({} bytes)",
            bytes.len()
        ));
    }
    Ok(bytes)
}

/// `dest` にこの runner の exe を揃える。揃っていれば None、直すことがあればその種類。
fn sync_exe(ctx: &mut Ctx, mode: Mode, dest: &Path, label: &str) -> Option<Kind> {
    let shown = dest.display().to_string();
    let Some(src) = ctx.sys.current_exe() else {
        ctx.say(format!(
            "!! runner の exe の場所が分からない ({label} を写せない)"
        ));
        return Some(Kind::Failed);
    };
    let bytes = match std::fs::read(&src) {
        Ok(b) => b,
        Err(e) => {
            ctx.say(format!(
                "!! runner の exe が読めない: {} ({e})",
                src.display()
            ));
            return Some(Kind::Failed);
        }
    };
    let state = match std::fs::read(dest) {
        Ok(have) if fsutil::sha256_bytes(&have) == fsutil::sha256_bytes(&bytes) => {
            ctx.say(format!("同じです: {shown}"));
            return None;
        }
        Ok(_) => Kind::Fix,
        Err(_) => Kind::Missing,
    };
    let todo = if state == Kind::Fix {
        "書き直す"
    } else {
        "写す"
    };
    match mode {
        Mode::Check => ctx.say(format!("{label} を{todo} (apply で): {shown}")),
        Mode::DryRun { .. } => ctx.say(format!("[dry-run] {label} を{todo}: {shown}")),
        Mode::Apply { .. } => match replace_file(&bytes, dest) {
            Ok(()) => {
                ctx.say(format!(
                    "{label} を写しました: {shown} (<- {})",
                    src.display()
                ));
                return None;
            }
            Err(e) => {
                ctx.say(format!("!! {label} を書けない: {shown} ({e})"));
                return Some(Kind::Failed);
            }
        },
    }
    Some(state)
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - AGENTS.md は Windows 冒頭 + 空行 + 共通 CLAUDE.md の最初の「## 」以降 (+ devTracker ならタスク管理節) で組み立てられ、24,000 bytes 上限を超えるものは失敗する
    //! - 本物の repo の AGENTS.windows.md + CLAUDE.md (+ CLAUDE.dev-tracker.md) が 24,000 bytes 以下で組み立てられる
    //! - 公開 skill は ~/.gemini/config/skills/ へ junction され、README.md・skip-skills.txt・pjp-t3-hub は張られない
    //! - dotfiles-agy.exe と agy-git.exe が写され、%LOCALAPPDATA%\dotfiles\bin がユーザー PATH に追加される

    use super::*;
    use crate::host::{Groups, parse};
    use crate::link::is_link;
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir, fake_mklink};

    struct Env {
        t: TempDir,
    }

    impl Env {
        fn new() -> Self {
            let t = TempDir::new("agy-files");
            t.write(
                "g/dotfiles/win/agy/AGENTS.windows.md",
                "# 指示\n\nWindows agy 冒頭\n",
            );
            t.write(
                "g/dotfiles/win/claude-code/skip-skills.txt",
                "# skip\npjp-linux-only\n",
            );
            t.write(
                "g/dotfiles/nix/files/claude/CLAUDE.md",
                "# 指示\n\nNix 冒頭\n\n## 共通\n\n日本語\n",
            );
            t.write(
                "g/dotfiles/nix/files/claude/CLAUDE.dev-tracker.md",
                "## タスク管理\n\nチケット\n",
            );
            t.write("g/dotfiles/nix/files/claude/skills/pjp-a/SKILL.md", "a\n");
            t.write(
                "g/dotfiles/nix/files/claude/skills/pjp-t3-hub/SKILL.md",
                "t3\n",
            );
            t.write(
                "g/dotfiles/nix/files/claude/skills/pjp-linux-only/SKILL.md",
                "l\n",
            );
            t.write("g/dotfiles/nix/files/claude/skills/README.md", "r\n");
            t.write("exe/dotfiles-win.exe", "EXE1");
            Env { t }
        }

        fn repo(&self) -> PathBuf {
            self.t.path().join("g").join("dotfiles")
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn run(&self, mode: Mode, host: &str) -> (Vec<Outcome>, String) {
            let bin = join_segments(&Roots::from_home(&self.home()).local_app_data, BIN_DIR_REL);
            let bin_str = bin.to_string_lossy().into_owned();
            let sys = FakeSys::new(move |c| {
                if let Some(r) = fake_mklink(c) {
                    return r;
                }
                // user_path の読み取り: すでに bin が入っているものとして返す
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![
                        "kind=ExpandString".to_string(),
                        format!("raw=C:\\Windows;{bin_str}"),
                    ],
                }
            })
            .with_program("pwsh", "pwsh")
            .with_exe(&self.t.path().join("exe/dotfiles-win.exe"));
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.repo(),
                    roots: Roots::from_home(&self.home()),
                    state_dir: self.t.path().join("state"),
                    host: parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
                    sys: &sys,
                    out: &mut out,
                };
                AgyFiles.run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        }
    }

    #[test]
    fn composes_agents_md_and_enforces_limit() {
        let e = Env::new();
        let with_dt = String::from_utf8(agents_md(&e.repo(), true).unwrap()).unwrap();
        assert_eq!(
            with_dt,
            "# 指示\n\nWindows agy 冒頭\n\n## 共通\n\n日本語\n\n## タスク管理\n\nチケット\n"
        );
        let without_dt = String::from_utf8(agents_md(&e.repo(), false).unwrap()).unwrap();
        assert_eq!(
            without_dt,
            "# 指示\n\nWindows agy 冒頭\n\n## 共通\n\n日本語\n"
        );

        // 24,000 bytes 超過はエラー
        let huge = format!("# 指示\n\n## 共通\n\n{}\n", "a".repeat(25_000));
        e.t.write("g/dotfiles/nix/files/claude/CLAUDE.md", &huge);
        assert!(agents_md(&e.repo(), false).unwrap_err().contains("24000"));
    }

    #[test]
    fn real_repo_agents_md_is_under_limit() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let without = agents_md(&repo, false).unwrap();
        let with = agents_md(&repo, true).unwrap();
        assert!(without.len() <= MAX_AGENTS_BYTES);
        assert!(with.len() <= MAX_AGENTS_BYTES);
        assert!(!without.starts_with(b"---"));
    }

    #[test]
    fn deploys_agents_skills_and_exes() {
        let e = Env::new();
        let (o, out) = e.run(Mode::Apply { force: false }, "[tools]\nwindowsAgy = true\n");
        assert_eq!(o.len(), 1, "{o:?}\n{out}");
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        let gemini = e.home().join(".gemini");
        assert!(gemini.join("AGENTS.md").is_file());
        assert!(is_link(&gemini.join("config/skills/pjp-a")));
        assert!(!gemini.join("config/skills/pjp-t3-hub").exists());
        assert!(!gemini.join("config/skills/pjp-linux-only").exists());
        assert!(!gemini.join("config/skills/README.md").exists());
        assert_eq!(
            std::fs::read(gemini.join("config/hooks/dotfiles-agy.exe")).unwrap(),
            b"EXE1"
        );
        let bin_exe = join_segments(&Roots::from_home(&e.home()).local_app_data, BIN_DIR_REL)
            .join(LAUNCHER_EXE);
        assert_eq!(std::fs::read(&bin_exe).unwrap(), b"EXE1");

        let (o, _) = e.run(Mode::Check, "[tools]\nwindowsAgy = true\n");
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}");
    }
}
