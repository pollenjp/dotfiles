//! agy-files (order 50): dotfiles の Antigravity (`agy`) 設定のファイルを Windows の `%USERPROFILE%\.gemini\` と
//! `%LOCALAPPDATA%\dotfiles\bin\` へ置く。Linux の `nix/home/modules/agy.nix` に当たる。
//!
//! | 置くもの | 置き方 |
//! | --- | --- |
//! | `%USERPROFILE%\.gemini\AGENTS.md` | `win/agy/AGENTS.windows.md` + `nix/files/agents/INSTRUCTIONS.md` (+ `devTracker` なら `INSTRUCTIONS.dev-tracker.md`、それ以外で `windowsCcPages` なら `INSTRUCTIONS.cc-pages-tracker.md`) を `agy` 向けにレンダリング。24,000 bytes 上限を検査し、記録つきコピーで配置 |
//! | `%USERPROFILE%\.gemini\config\skills\` | `nix/files/claude/skills/` のうち `README.md`・`win/claude-code/skip-skills.txt`・`pjp-t3-hub`・(!`devTracker` なら `pjp-dev-tracker`)・(!`(!devTracker && windowsCcPages)` なら `pjp-cc-pages-tracker`)・`pjp-targets` 対象外を除いた公開 skill を実体ファイルとして展開配置 (Windows `agy` の junction バグを根本解消) |
//! | `%USERPROFILE%\.gemini\config\hooks\dotfiles-agy.exe` | この runner の exe の写し (`agy-hook` / `agy-statusline` の口) |
//! | `%LOCALAPPDATA%\dotfiles\bin\agy-git.exe` | この runner の exe の写し (`GIT_CONFIG_*` と `GCM_INTERACTIVE=never` を渡して `agy.exe` を起動するラッパー)。置き場をユーザー PATH の末尾へ追加 |

use super::claude_accounts::{self, BIN_DIR_REL, PathState};
use super::claude_files::replace_file;
use super::claude_skills::clone_dir;
use super::cua_driver;
use super::linker::{Linker, Source};
use super::skill_deploy;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::agent_render::{self, Agent, Visibility, agy};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::link::{is_under, link_target};
use crate::process::{CommandSpec, Sys};
use crate::record::Records;
use crate::report::Kind;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// `Linker` に任せる種類 (`skills` は `skill_deploy` で実体展開)
pub const KINDS: [&str; 0] = [];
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
/// private repo に同名がある間は譲るわけ
const YIELD: &str = "agent-skills-private (旧 claude-skills) の写しを使う";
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

/// Windows の `cmd /c` へ引用符なしで渡すと空白分割・コマンド区切り・変数展開等で壊れる文字。
/// Go 製 `agy` の `exec.Command("cmd", "/c", command)` は `syscall.EscapeArg` で `"` を `\"` へエスケープし、
/// `cmd.exe` が `\"` を解釈できず失敗するため、`command` に `"` を含められない。
const UNSAFE_CMD_CHARS: &[char] = &[
    '%', '!', '^', '&', '|', '<', '>', '(', ')', '"', ',', ';', '=',
];

/// PowerShell (`Scripting.FileSystemObject`) でファイルまたはディレクトリの 8.3 短縮パスを取得するスクリプト。
/// パスは環境変数 `DOTFILES_SHORT_PATH` 経由で渡すため、空白や引用符・cmd 特殊文字があっても安全。
const SHORT_PATH_PS: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $p = $env:DOTFILES_SHORT_PATH; $fso = New-Object -ComObject Scripting.FileSystemObject; if (Test-Path -LiteralPath $p -PathType Container) { $fso.GetFolder($p).ShortPath } else { $fso.GetFile($p).ShortPath }";

/// `p` が Go の `exec.Command("cmd", "/c", ...)` へ二重引用符なしでそのまま渡せる安全なパスか。
pub fn is_safe_unquoted_cmd_path(p: &Path) -> bool {
    let s = p.to_string_lossy();
    !s.is_empty()
        && !s
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || UNSAFE_CMD_CHARS.contains(&c))
}

/// `target` またはその最も深い既存祖先の 8.3 短縮パスを PowerShell 経由で取得し、残りの相対部分を結合して返す。
/// 8.3 無効ボリューム等で短縮後も安全な引用符なしパスにならない場合は `None`。
pub fn try_short_path(target: &Path, sys: &dyn Sys) -> Option<PathBuf> {
    let mut existing = target;
    let mut tail_parts = Vec::new();
    while !existing.exists() {
        let name = existing.file_name()?;
        tail_parts.push(name.to_os_string());
        existing = existing.parent()?;
    }
    let shell = sys.which("pwsh").or_else(|| sys.which("powershell"))?;
    let spec = CommandSpec::new(shell)
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-Command")
        .arg(SHORT_PATH_PS)
        .env("DOTFILES_SHORT_PATH", existing.as_os_str())
        .stdout_only()
        .timeout(Duration::from_secs(10));
    let r = sys.run(&spec, &mut |_| {});
    if r.code() != Some(0) {
        return None;
    }
    let short_base = r.output.iter().map(|l| l.trim()).find(|l| !l.is_empty())?;
    let mut resolved = PathBuf::from(short_base);
    for part in tail_parts.into_iter().rev() {
        resolved.push(part);
    }
    is_safe_unquoted_cmd_path(&resolved).then_some(resolved)
}

/// Go 製 `agy` が `cmd /c` で実行する exe パスを、二重引用符なしで安全に渡せる形へ解決する。
/// 通常パスは外部コマンドを呼ばずそのまま返し、空白や cmd 特殊文字を含むときだけ 8.3 短縮パスを試す。
pub fn resolve_cmd_exe(exe: &Path, sys: &dyn Sys) -> Result<PathBuf, String> {
    if is_safe_unquoted_cmd_path(exe) {
        return Ok(exe.to_path_buf());
    }
    if let Some(short) = try_short_path(exe, sys) {
        return Ok(short);
    }
    Err(format!(
        "パスに空白や cmd 特殊文字を含み、8.3 短縮パスへ解決できないため登録しない: {}",
        exe.display()
    ))
}

/// `base` から `exe` への Windows 相対パス (`\` 区切り) を返す。
pub(crate) fn windows_rel_path(base: &Path, exe: &Path) -> Option<String> {
    let rel = exe.strip_prefix(base).ok()?;
    let mut parts = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("\\"))
}

/// `hooks.json` 向けに exe パスを解決する。
/// 通常パスは絶対パス、空白や cmd 特殊文字を含む場合は 8.3 短縮パスを試し、
/// それも取れないときは Antigravity の `hooks.json` 仕様 (cwd が `hooks.json` のディレクトリ) に従い
/// `hooks\dotfiles-agy.exe` 形式の相対パスへフォールバックする。
pub fn resolve_hook_exe(
    hooks_json_dir: &Path,
    exe: &Path,
    sys: &dyn Sys,
) -> Result<PathBuf, String> {
    if is_safe_unquoted_cmd_path(exe) {
        return Ok(exe.to_path_buf());
    }
    if let Some(short) = try_short_path(exe, sys) {
        return Ok(short);
    }
    if let Some(rel) = windows_rel_path(hooks_json_dir, exe) {
        let rel_path = PathBuf::from(&rel);
        if is_safe_unquoted_cmd_path(&rel_path) {
            return Ok(rel_path);
        }
    }
    Err(format!(
        "パスに空白や cmd 特殊文字を含み、8.3 短縮パス・相対パスのいずれにも解決できないため登録しない: {}",
        exe.display()
    ))
}

/// Go 標準ライブラリ `syscall.EscapeArg` (`src/syscall/exec_windows.go`) と同一のエスケープ。
/// Windows の Antigravity CLI (`agy`, Go 製) が `exec.Command("cmd", "/c", command)` で
/// `CreateProcess` へ渡すコマンドライン引数をテストで正確に再現する。
#[cfg(test)]
pub(crate) fn go_escape_arg(s: &str) -> String {
    if s.is_empty() {
        return "\"\"".to_string();
    }
    let has_space = s.chars().any(|c| c == ' ' || c == '\t');
    if !has_space && !s.contains('"') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    if has_space {
        out.push('"');
    }
    let mut slashes = 0usize;
    for c in s.chars() {
        match c {
            '\\' => {
                slashes += 1;
                out.push('\\');
            }
            '"' => {
                for _ in 0..=slashes {
                    out.push('\\');
                }
                out.push('"');
                slashes = 0;
            }
            _ => {
                slashes = 0;
                out.push(c);
            }
        }
    }
    if has_space {
        for _ in 0..slashes {
            out.push('\\');
        }
        out.push('"');
    }
    out
}

/// 無効 skill をまとめた skip 一覧を返す (skip-skills.txt + 常時無効の pjp-t3-hub + !devTracker 時の pjp-dev-tracker + !(!devTracker && windowsCcPages) 時の pjp-cc-pages-tracker)。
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
    let dev_tracker = ctx.host.tool("devTracker");
    let cc_pages_tracker = !dev_tracker && ctx.host.tool("windowsCcPages");
    if !list.iter().any(|s| s == "pjp-t3-hub") {
        list.push("pjp-t3-hub".to_string());
    }
    if !dev_tracker && !list.iter().any(|s| s == "pjp-dev-tracker") {
        list.push("pjp-dev-tracker".to_string());
    }
    if !cc_pages_tracker && !list.iter().any(|s| s == "pjp-cc-pages-tracker") {
        list.push("pjp-cc-pages-tracker".to_string());
    }
    Ok(list)
}

/// このホストの agy に入口 (`pjp-pack-<pack>`) を配る pack の名前。その pack の skill は agy の一覧から外す (pjp-render の `agy::topic`)。
/// 手順の順によらず同じになるよう、置き先でなく、配る元 (dotfiles と、`privateSkills` なら agent-skills-private) を見る。
pub(crate) fn entry_packs(ctx: &Ctx) -> BTreeSet<String> {
    let mut sources = vec![ctx.repo_path("nix/files/claude").join("skills")];
    if ctx.host.tool("privateSkills") {
        sources.push(clone_dir(ctx).join("skills"));
    }
    let mut packs = BTreeSet::new();
    for dir in sources {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(pack) = name.strip_prefix(agy::ENTRY_PREFIX) else {
                continue;
            };
            let for_agy = std::fs::read_to_string(entry.path().join("SKILL.md"))
                .is_ok_and(|md| agent_render::skill_supports_target(&md, Agent::Agy) == Ok(true));
            if for_agy && ctx.host.skill_off_tools(&name).is_empty() {
                packs.insert(pack.to_string());
            }
        }
    }
    packs
}

pub struct AgyFiles;

impl Step for AgyFiles {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-files",
            order: 50,
            title: "dotfiles の AGENTS.md・公開 skill (実体展開)・hook の口 (dotfiles-agy.exe)・agy-git.exe を ~/.gemini/ 等へ置く",
            gate: Gate::Tool("windowsAgy"),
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
        match agents_md(
            ctx.repo.as_path(),
            ctx.host.tool("devTracker"),
            ctx.host.tool("windowsCcPages"),
            agent_render::host_of(&ctx.host),
        ) {
            Ok(bytes) => w.copy_bytes(ctx, &bytes, &gemini.join("AGENTS.md"), "AGENTS.md"),
            Err(why) => w.fail(ctx, why),
        }
        cua_driver::sync_agy_agent(ctx, &mut w, &gemini_config.join("agents"));
        skill_deploy::sync_skills(
            ctx,
            &mut w,
            Agent::Agy,
            Visibility::Public,
            &root,
            &gemini_config.join("skills"),
        );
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

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        skip_if_all_ok_with_record(force, check_outcomes, &ctx.state_dir.join(RECORD_FILE))
    }
}

pub(crate) fn worse_kind(a: Option<Kind>, b: Option<Kind>) -> Option<Kind> {
    match (a, b) {
        (Some(Kind::Failed), _) | (_, Some(Kind::Failed)) => Some(Kind::Failed),
        (Some(Kind::Fix), _) | (_, Some(Kind::Fix)) => Some(Kind::Fix),
        (Some(Kind::Missing), _) | (_, Some(Kind::Missing)) => Some(Kind::Missing),
        (Some(x), _) => Some(x),
        (None, y) => y,
    }
}

/// skill の依存の表 (`groups.json` の skills) にある skill (ハブと子の土台) の扱い方を `w` に渡す。
pub(crate) fn plan_base_skills(ctx: &Ctx, w: &mut Linker, root: &Path, dest_base: &Path) {
    let clone = clone_dir(ctx).join("skills");
    let private = ctx.host.tool("privateSkills");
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
        let to_clone = link_target(&dest_base.join("skills").join(name))
            .is_some_and(|t| is_under(&t, &clone) && t.exists());
        if to_clone || (private && theirs.join("SKILL.md").is_file()) {
            w.hold(name, YIELD);
        } else {
            w.adopt_dangling(theirs);
        }
    }
}

/// Windows の `~/.gemini/AGENTS.md` の中身を組み立てる。改行は LF に揃え、24,000 bytes 上限を検査する (dotfiles の共通指示なので public)。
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
        &agent_render::instructions_options(Agent::Agy, host),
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

/// `dest` にこの runner の exe を揃える。揃っていれば None、直すことがあればその種類。
pub(crate) fn sync_exe(ctx: &mut Ctx, mode: Mode, dest: &Path, label: &str) -> Option<Kind> {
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
    //! - AGENTS.md は Windows 冒頭 + 共通 INSTRUCTIONS.md (+ devTracker / windowsCcPages の 3 択タスク管理節) を agy 向け展開して組み立て、24,000 bytes 上限を検査する
    //! - 本物の repo の AGENTS.windows.md + INSTRUCTIONS.md (+ INSTRUCTIONS.dev-tracker.md / INSTRUCTIONS.cc-pages-tracker.md) が 24,000 bytes 以下で組み立てられる
    //! - 公開 skill は ~/.gemini/config/skills/ へ実体ファイルとして展開され (@SKILL_DIR@ 置換)、README.md・skip-skills.txt・pjp-t3-hub・claude 専用 skill は入らない
    //! - 話題ごとの skill は、入口を配る pack のものだけ一覧から外す。入口は、別の手順が配る agent-skills-private のもの (privateSkills が on の
    //!   ときだけ) も数え、agy を対象にしない入口・表の道具が off の入口は数えない
    //! - dotfiles-agy.exe と agy-git.exe が写され、%LOCALAPPDATA%\dotfiles\bin がユーザー PATH に追加される
    //! - cmd /c 向けの exe パス解決は通常パスをそのまま返し、空白や cmd 特殊文字を含む場合は 8.3 短縮パス (hooks はさらに相対パス) へフォールバックする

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
                "g/dotfiles/nix/files/agents/INSTRUCTIONS.md",
                "## 共通\n\n<!-- @agent: agy -->\n日本語\n<!-- @end -->\n",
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
            t.write(
                "g/dotfiles/nix/files/claude/skills/pjp-linux-only/SKILL.md",
                "---\nname: pjp-linux-only\ndescription: l\n---\n",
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
    fn hides_topic_skills_only_when_their_entry_is_deployed() {
        let e = Env::new();
        let entry = |root: &str, pack: &str, targets: &str| {
            e.t.write(
                &format!("g/{root}/skills/pjp-pack-{pack}/SKILL.md"),
                &format!("---\nname: pjp-pack-{pack}\ndescription: e\nmetadata:\n  pjp-targets: {targets}\n---\n"),
            );
        };
        let dotfiles = "dotfiles/nix/files/claude";
        entry("agent-skills-private", "machine", "claude agy");
        entry("agent-skills-private", "repo", "claude");
        entry(dotfiles, "hc", "claude agy");
        for (name, pack) in [("pjp-m", "machine"), ("pjp-r", "repo"), ("pjp-h", "hc")] {
            e.t.write(
                &format!("g/{dotfiles}/skills/{name}/SKILL.md"),
                &format!("---\nname: {name}\ndescription: d\nmetadata:\n  pjp-pack: {pack}\n---\n"),
            );
        }
        let hidden = |tools: &str| -> Vec<&str> {
            let (o, out) = e.run(Mode::Apply { force: false }, tools);
            assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
            let skills = e.home().join(".gemini").join("config").join("skills");
            ["pjp-m", "pjp-r", "pjp-h"]
                .into_iter()
                .filter(|n| {
                    std::fs::read_to_string(skills.join(n).join("SKILL.md"))
                        .unwrap()
                        .contains("disable-model-invocation: true")
                })
                .collect()
        };
        let agy = "[tools]\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\n";
        let private = "pjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n";
        let hub = "windowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n";
        assert!(hidden(agy).is_empty());
        assert_eq!(hidden(&format!("{agy}{private}")), ["pjp-m"]);
        assert_eq!(hidden(&format!("{agy}{private}{hub}")), ["pjp-m", "pjp-h"]);
    }

    #[test]
    fn composes_agents_md_and_enforces_limit() {
        let e = Env::new();
        let with_dt = String::from_utf8(
            agents_md(&e.repo(), true, false, agent_render::Host::default()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            with_dt,
            "# 指示\n\nWindows agy 冒頭\n\n## 共通\n\n日本語\n\n## タスク管理\n\nチケット\n"
        );
        let with_both = String::from_utf8(
            agents_md(&e.repo(), true, true, agent_render::Host::default()).unwrap(),
        )
        .unwrap();
        assert_eq!(with_both, with_dt);
        let with_cc = String::from_utf8(
            agents_md(&e.repo(), false, true, agent_render::Host::default()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            with_cc,
            "# 指示\n\nWindows agy 冒頭\n\n## 共通\n\n日本語\n\n## タスク管理\n\ncc-pages\n"
        );
        let without_dt = String::from_utf8(
            agents_md(&e.repo(), false, false, agent_render::Host::default()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            without_dt,
            "# 指示\n\nWindows agy 冒頭\n\n## 共通\n\n日本語\n"
        );

        let huge = format!("## 共通\n\n{}\n", "a".repeat(25_000));
        e.t.write("g/dotfiles/nix/files/agents/INSTRUCTIONS.md", &huge);
        assert!(
            agents_md(&e.repo(), false, false, agent_render::Host::default())
                .unwrap_err()
                .contains("24000")
        );
    }

    #[test]
    fn real_repo_agents_md_is_under_limit() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let without = agents_md(&repo, false, false, agent_render::Host::default()).unwrap();
        let with_dt = agents_md(&repo, true, false, agent_render::Host::default()).unwrap();
        let with_cc = agents_md(&repo, false, true, agent_render::Host::default()).unwrap();
        assert!(without.len() <= MAX_AGENTS_BYTES);
        assert!(with_dt.len() <= MAX_AGENTS_BYTES);
        assert!(with_cc.len() <= MAX_AGENTS_BYTES);
        assert!(!without.starts_with(b"---"));
        assert!(!String::from_utf8_lossy(&with_dt).contains("<!-- @agent:"));
        assert!(String::from_utf8_lossy(&with_cc).contains("pjp-cc-pages-tracker"));
    }

    #[test]
    fn deploys_agents_skills_and_exes() {
        let e = Env::new();
        let (o, out) = e.run(
            Mode::Apply { force: false },
            "[tools]\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\n",
        );
        assert_eq!(o.len(), 1, "{o:?}\n{out}");
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        let gemini = e.home().join(".gemini");
        assert!(gemini.join("AGENTS.md").is_file());
        assert!(!is_link(&gemini.join("config/skills/pjp-a")));
        let md = std::fs::read_to_string(gemini.join("config/skills/pjp-a/SKILL.md")).unwrap();
        assert!(!md.contains("@SKILL_DIR@"));
        assert!(md.contains("/nix/files/claude/skills/pjp-a/scripts/a.sh"));
        assert!(!gemini.join("config/skills/pjp-claude-only").exists());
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

        let (o, _) = e.run(
            Mode::Check,
            "[tools]\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\n",
        );
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}");
    }

    #[test]
    fn validates_unquoted_cmd_paths_and_go_escape_arg() {
        assert!(is_safe_unquoted_cmd_path(Path::new(
            r"C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe"
        )));
        assert!(is_safe_unquoted_cmd_path(Path::new(
            r"hooks\dotfiles-agy.exe"
        )));
        for bad in [
            "",
            r"C:\Users\John Doe\.gemini\config\hooks\dotfiles-agy.exe",
            r"C:\Users\a&b\dotfiles-agy.exe",
            r"C:\Users\a|b\dotfiles-agy.exe",
            r"C:\Users\a(b)\dotfiles-agy.exe",
            r"C:\Users\a%b\dotfiles-agy.exe",
            r#"C:\Users\a"b\dotfiles-agy.exe"#,
            r"C:\Users\a;b\dotfiles-agy.exe",
            r"C:\Users\a,b\dotfiles-agy.exe",
            r"C:\Users\a=b\dotfiles-agy.exe",
        ] {
            assert!(!is_safe_unquoted_cmd_path(Path::new(bad)), "{bad}");
        }

        // Go の syscall.EscapeArg と同一: 二重引用符付きコマンドは \" に化ける
        assert_eq!(
            go_escape_arg(
                r#""C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe" agy-statusline"#
            ),
            r#""\"C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe\" agy-statusline""#
        );
        // 二重引用符なしなら外側だけが " で囲まれ、内部は壊れない
        assert_eq!(
            go_escape_arg(r"C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe agy-statusline"),
            r#""C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe agy-statusline""#
        );
    }

    #[test]
    fn resolves_cmd_and_hook_exe_with_short_path_and_relative_fallback() {
        // 通常パスは外部コマンドを一切呼ばずにそのまま返す
        let never = FakeSys::new(|_| unreachable!("通常パスでは外部コマンドを呼ばない"));
        let plain = Path::new(r"C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe");
        assert_eq!(resolve_cmd_exe(plain, &never).unwrap(), plain);
        assert_eq!(
            resolve_hook_exe(Path::new(r"C:\Users\polle\.gemini\config"), plain, &never).unwrap(),
            plain
        );

        // 空白入りホーム: exe 未作成でも既存親ディレクトリを PowerShell 経由で 8.3 短縮して結合する
        let t = TempDir::new("agy-short-path");
        let spaced_home = t.path().join("John Doe");
        std::fs::create_dir_all(&spaced_home).unwrap();
        let hooks_dir = spaced_home.join(".gemini").join("config");
        let spaced_exe = hooks_dir.join("hooks").join(HOOK_EXE);

        let short_home = PathBuf::from(r"C:\Users\JOHNDO~1");
        let short_home_out = short_home.to_string_lossy().into_owned();
        let sys_short = FakeSys::new(move |c| {
            assert_eq!(
                c.env_value("DOTFILES_SHORT_PATH").as_deref(),
                Some(spaced_home.to_string_lossy().as_ref())
            );
            RunResult {
                exit: Exit::Code(0),
                output: vec![short_home_out.clone()],
            }
        })
        .with_program("pwsh", "pwsh");

        let want_short = short_home
            .join(".gemini")
            .join("config")
            .join("hooks")
            .join(HOOK_EXE);
        assert_eq!(
            resolve_cmd_exe(&spaced_exe, &sys_short).unwrap(),
            want_short
        );
        assert_eq!(
            resolve_hook_exe(&hooks_dir, &spaced_exe, &sys_short).unwrap(),
            want_short
        );

        // 8.3 短縮パスが取れない (8.3 無効ボリューム等):
        // resolve_cmd_exe は壊れたパスを書かずに Err、resolve_hook_exe は hooks\dotfiles-agy.exe へフォールバック
        let spaced_str = t.path().join("John Doe").to_string_lossy().into_owned();
        let sys_no_short = FakeSys::new(move |_| RunResult {
            exit: Exit::Code(0),
            output: vec![spaced_str.clone()],
        })
        .with_program("pwsh", "pwsh");

        let err = resolve_cmd_exe(&spaced_exe, &sys_no_short).unwrap_err();
        assert!(err.contains("8.3 短縮パス"), "{err}");
        assert_eq!(
            resolve_hook_exe(&hooks_dir, &spaced_exe, &sys_no_short).unwrap(),
            PathBuf::from(r"hooks\dotfiles-agy.exe")
        );
    }

    #[test]
    fn cua_gui_setup_subagent_deploys_and_prunes_by_tool() {
        let e = Env::new();
        let on = "[tools]\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\nwindowsCuaDriver = true\n";
        let off = "[tools]\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\nwindowsCuaDriver = false\n";
        let agents_dir = e.home().join(".gemini/config/agents");
        let agent_file = agents_dir.join("pjp-gui-setup/agent.md");
        let manual_file = agents_dir.join("manual/agent.md");

        // 手動の別 subagent をあらかじめ置いておく
        e.t.write("home/.gemini/config/agents/manual/agent.md", "manual\n");

        let (o, out) = e.run(Mode::Apply { force: false }, on);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        let body = std::fs::read_to_string(&agent_file).unwrap();
        assert!(body.contains("name: pjp-gui-setup"), "{body}");
        assert!(body.contains("subagent: true"), "{body}");
        assert!(body.contains("mainAgent: false"), "{body}");
        assert!(body.contains("name: cua-driver-dotfiles"), "{body}");
        assert!(body.contains("--text-only"), "{body}");
        assert!(body.contains("dotfiles-gui.yaml"), "{body}");

        // 2 回目は Check が Ok
        let (o, _) = e.run(Mode::Check, on);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}");

        // windowsCuaDriver = false に戻すと agent.md と空になった pjp-gui-setup/ は掃除され、manual/ は残る
        let (o, out) = e.run(Mode::Apply { force: false }, off);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(!agent_file.exists(), "off にしたら agent.md が消えるべき");
        assert!(
            !agents_dir.join("pjp-gui-setup").exists(),
            "空になった親ディレクトリも掃除されるべき"
        );
        assert!(manual_file.is_file(), "手動の別 subagent は残るべき");
    }
}
