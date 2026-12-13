//! agy-files (order 50): dotfiles の Antigravity (`agy`) 設定のファイルを Windows の `%USERPROFILE%\.gemini\` と
//! `%LOCALAPPDATA%\dotfiles\bin\` へ置く。Linux の `nix/home/modules/agy.nix` に当たる。
//!
//! | 置くもの | 置き方 |
//! | --- | --- |
//! | `%USERPROFILE%\.gemini\AGENTS.md` | `win/agy/AGENTS.windows.md` + `nix/files/agents/INSTRUCTIONS.md` (+ `devTracker` なら `INSTRUCTIONS.dev-tracker.md`) を `agy` 向けにレンダリング。24,000 bytes 上限を検査し、記録つきコピーで配置 |
//! | `%USERPROFILE%\.gemini\config\agents\<name>\agent.md` | `nix/files/agy/agents/<name>/agent.md` を LF 正規化して記録つきコピーで配置 (衝突検知・上流削除分の掃除つき) |
//! | `%USERPROFILE%\.gemini\config\skills\` | `nix/files/claude/skills/` のうち `README.md`・`win/claude-code/skip-skills.txt`・`pjp-t3-hub`・(!`devTracker` なら `pjp-dev-tracker`)・`pjp-targets` 対象外を除いた公開 skill を実体ファイルとして展開配置 (Windows `agy` の junction バグを根本解消) |
//! | `%USERPROFILE%\.gemini\config\hooks\dotfiles-agy.exe` | この runner の exe の写し (`agy-hook` / `agy-statusline` の口) |
//! | `%LOCALAPPDATA%\dotfiles\bin\agy-git.exe` | この runner の exe の写し (`GIT_CONFIG_*` と `GCM_INTERACTIVE=never` を渡して `agy.exe` を起動するラッパー)。置き場をユーザー PATH の末尾へ追加 |

use super::claude_accounts::{self, BIN_DIR_REL, PathState};
use super::claude_files::replace_file;
use super::claude_skills::clone_dir;
use super::linker::{Linker, Source};
use super::skill_deploy;
use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::agent_render::{self, Agent};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::link::{is_link, is_under, link_target};
use crate::process::{CommandSpec, Sys};
use crate::record::Records;
use crate::report::Kind;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// `Linker` に任せる種類 (`skills` は `skill_deploy` で実体展開)
pub const KINDS: [&str; 0] = [];
/// コピーの記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "agy-files.deployed.json";
/// Windows の AGENTS.md の冒頭
pub const WINDOWS_HEAD: &str = "win/agy/AGENTS.windows.md";
/// Antigravity のカスタム subagent 正本の置き場 (repo 相対)
pub const AGY_AGENTS_DIR: &str = "nix/files/agy/agents";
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
            title: "dotfiles の AGENTS.md・カスタム subagent・公開 skill (実体展開)・hook の口 (dotfiles-agy.exe)・agy-git.exe を ~/.gemini/ 等へ置く",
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
            agent_render::Host::of(&ctx.host),
        ) {
            Ok(bytes) => w.copy_bytes(ctx, &bytes, &gemini.join("AGENTS.md"), "AGENTS.md"),
            Err(why) => w.fail(ctx, why),
        }
        sync_agents(
            ctx,
            &mut w,
            &ctx.repo_path(AGY_AGENTS_DIR),
            &gemini_config.join("agents"),
        );
        skill_deploy::sync_skills(
            ctx,
            &mut w,
            Agent::Agy,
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

/// Windows の `~/.gemini/AGENTS.md` の中身を組み立てる。改行は LF に揃え、24,000 bytes 上限を検査する。
pub fn agents_md(
    repo: &Path,
    dev_tracker: bool,
    host: agent_render::Host,
) -> Result<Vec<u8>, String> {
    let read = |rel: &str| -> Result<String, String> {
        let p = join_segments(repo, rel);
        std::fs::read_to_string(&p)
            .map(|t| t.replace("\r\n", "\n"))
            .map_err(|e| format!("{} が読めない ({e})", p.display()))
    };
    let head = read(WINDOWS_HEAD)?;
    let common = read("nix/files/agents/INSTRUCTIONS.md")?;
    let dt = if dev_tracker {
        Some(read("nix/files/agents/INSTRUCTIONS.dev-tracker.md")?)
    } else {
        None
    };
    let out = agent_render::compose_instructions(&head, &common, dt.as_deref(), Agent::Agy, host)?;
    let bytes = out.into_bytes();
    if bytes.len() > MAX_AGENTS_BYTES {
        return Err(format!(
            "生成された AGENTS.md が {MAX_AGENTS_BYTES} bytes を超えている ({} bytes)",
            bytes.len()
        ));
    }
    Ok(bytes)
}

/// `nix/files/agy/agents/<name>/agent.md` を `%USERPROFILE%\.gemini\config\agents\<name>\agent.md` へ
/// LF 正規化 + 記録つきコピーで配置し、上流から消えた管理対象を掃除する。
fn sync_agents(ctx: &mut Ctx, w: &mut Linker, src_agents: &Path, dest_agents: &Path) {
    if is_link(dest_agents) {
        w.skip(
            ctx,
            format!(
                "agents ({} がリンク。手でつないだ場所なので触らない)",
                dest_agents.display()
            ),
        );
        return;
    }

    let mut kept_files: HashSet<PathBuf> = HashSet::new();

    if let Ok(entries) = std::fs::read_dir(src_agents) {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();

        for name in names {
            if name == "README.md" {
                continue;
            }
            let agent_src = src_agents.join(&name);
            if !agent_src.is_dir() {
                continue;
            }
            if !agent_name_ok(&name) {
                w.skip(
                    ctx,
                    format!("agents/{name} (名前に英数字・. _ - の外の文字がある)"),
                );
                continue;
            }
            let agent_md_src = agent_src.join("agent.md");
            if !agent_md_src.is_file() {
                continue;
            }
            let dest_agent_dir = dest_agents.join(&name);
            if is_link(&dest_agent_dir) {
                w.skip(ctx, format!("agents/{name} (リンクがある)"));
                continue;
            }
            if dest_agent_dir.symlink_metadata().is_ok() && !dest_agent_dir.is_dir() {
                w.skip(ctx, format!("agents/{name} (ファイルが既にある)"));
                continue;
            }
            let label = format!("agents/{name}/agent.md");
            let bytes = match read_agent_md(&agent_md_src) {
                Ok(b) => b,
                Err(why) => {
                    w.fail(ctx, format!("{label}: {why}"));
                    continue;
                }
            };
            let dest_file = dest_agent_dir.join("agent.md");
            w.copy_bytes(ctx, &bytes, &dest_file, &label);
            kept_files.insert(dest_file);
        }
    }

    prune_deployed_agents(ctx, w, dest_agents, &kept_files);
}

/// カスタム subagent の `agent.md` を読み込み、改行を LF に正規化したバイト列を返す。
pub fn read_agent_md(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read_to_string(path)
        .map(|raw| raw.replace("\r\n", "\n").into_bytes())
        .map_err(|e| format!("{} が読めない ({e})", path.display()))
}

/// カスタム subagent ディレクトリ名に安全な文字だけが使われているか。
fn agent_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// `dest_agents` 配下の管理記録にあるファイルのうち `kept_files` に無いものを掃除する。
fn prune_deployed_agents(
    ctx: &mut Ctx,
    w: &mut Linker,
    dest_agents: &Path,
    kept_files: &HashSet<PathBuf>,
) {
    let mut keys = w.records.keys();
    keys.sort();
    for key in keys {
        let dest = PathBuf::from(&key);
        let Ok(rel) = dest.strip_prefix(dest_agents) else {
            continue;
        };
        if kept_files.contains(&dest) {
            continue;
        }
        let label = format!("agents/{}", rel.to_string_lossy().replace('\\', "/"));
        if !dest.exists() || is_link(&dest) {
            if w.mode.writes() {
                w.records.remove(&key);
            }
            continue;
        }
        let recorded = w.records.get(&key).map(str::to_string);
        match fsutil::sha256_file(&dest) {
            Ok(have) if recorded.as_deref() == Some(have.as_str()) => {
                match w.mode {
                    Mode::Check => ctx.say(format!("消す (apply で): {label} (対象外・削除済み)")),
                    Mode::DryRun { .. } => ctx.say(format!("[dry-run] 消す: {label}")),
                    Mode::Apply { .. } => {
                        if let Err(e) = std::fs::remove_file(&dest) {
                            w.fail(ctx, format!("{label} を消せない ({e})"));
                            continue;
                        }
                        w.records.remove(&key);
                        if let Some(parent) = dest.parent() {
                            skill_deploy::prune_empty_dirs(parent, dest_agents);
                        }
                        ctx.say(format!("消しました: {label}"));
                    }
                }
                w.tally.removed += 1;
            }
            Ok(_) => {
                w.skip(
                    ctx,
                    format!("{label} (対象外・削除済みだが Windows 側で変わっている。残す)"),
                );
                if w.mode.writes() {
                    w.records.remove(&key);
                }
            }
            Err(e) => w.fail(ctx, format!("{label} が読めない ({e})")),
        }
    }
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
    //! - AGENTS.md は Windows 冒頭 + 共通 INSTRUCTIONS.md (+ devTracker ならタスク管理節) を agy 向け展開して組み立て、24,000 bytes 上限を検査する
    //! - 本物の repo の AGENTS.windows.md + INSTRUCTIONS.md (+ INSTRUCTIONS.dev-tracker.md) が 24,000 bytes 以下で組み立てられる
    //! - カスタム subagent (`nix/files/agy/agents/<name>/agent.md`) は `~/.gemini/config/agents/<name>/agent.md` へ LF 正規化 + 記録つきコピーで配置され、check/dry-run/apply・衝突検知 (`--force` 上書き)・上流削除分の掃除が働き、ユーザー手動の subagent やリンクには触らない
    //! - 本物の repo の `nix/files/agy/agents/pjp-chrome-browser/agent.md` を `read_agent_md` で読み込んだ結果が所定の frontmatter (`chrome-devtools-mcp@1.14.0`・`--autoConnect`) と LF 改行を持つ
    //! - 公開 skill は ~/.gemini/config/skills/ へ実体ファイルとして展開され (@SKILL_DIR@ 置換)、README.md・skip-skills.txt・pjp-t3-hub・claude 専用 skill は入らない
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
            t.write(
                "g/dotfiles/nix/files/agy/agents/pjp-chrome-browser/agent.md",
                "---\nname: pjp-chrome-browser\ndescription: chrome\nsubagent: true\nmainAgent: false\n---\n\nbody\n",
            );
            t.write("g/dotfiles/nix/files/agy/agents/README.md", "readme\n");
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
    fn composes_agents_md_and_enforces_limit() {
        let e = Env::new();
        let with_dt =
            String::from_utf8(agents_md(&e.repo(), true, agent_render::Host::default()).unwrap())
                .unwrap();
        assert_eq!(
            with_dt,
            "# 指示\n\nWindows agy 冒頭\n\n## 共通\n\n日本語\n\n## タスク管理\n\nチケット\n"
        );
        let without_dt =
            String::from_utf8(agents_md(&e.repo(), false, agent_render::Host::default()).unwrap())
                .unwrap();
        assert_eq!(
            without_dt,
            "# 指示\n\nWindows agy 冒頭\n\n## 共通\n\n日本語\n"
        );

        let huge = format!("## 共通\n\n{}\n", "a".repeat(25_000));
        e.t.write("g/dotfiles/nix/files/agents/INSTRUCTIONS.md", &huge);
        assert!(
            agents_md(&e.repo(), false, agent_render::Host::default())
                .unwrap_err()
                .contains("24000")
        );
    }

    #[test]
    fn real_repo_agents_md_is_under_limit() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let without = agents_md(&repo, false, agent_render::Host::default()).unwrap();
        let with = agents_md(&repo, true, agent_render::Host::default()).unwrap();
        assert!(without.len() <= MAX_AGENTS_BYTES);
        assert!(with.len() <= MAX_AGENTS_BYTES);
        assert!(!without.starts_with(b"---"));
        assert!(!String::from_utf8_lossy(&with).contains("<!-- @agent:"));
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
        assert!(
            gemini
                .join("config/agents/pjp-chrome-browser/agent.md")
                .is_file()
        );
        assert!(!gemini.join("config/agents/README.md").exists());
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
    fn syncs_custom_agents_check_dry_run_apply_conflict_and_prune() {
        const HOST: &str =
            "[tools]\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\n";
        let e = Env::new();
        // CRLF 取り出しでも LF 正規化されて配置されることを確認する
        let src_rel = "g/dotfiles/nix/files/agy/agents/pjp-chrome-browser/agent.md";
        let lf = "---\nname: pjp-chrome-browser\ndescription: chrome\n---\n\nbody\n";
        e.t.write(src_rel, &lf.replace('\n', "\r\n"));

        let agent_dest = e
            .home()
            .join(".gemini")
            .join("config")
            .join("agents")
            .join("pjp-chrome-browser")
            .join("agent.md");
        let rec_path = e.t.path().join("state").join(RECORD_FILE);

        // check / dry-run は Missing を返し、ファイルも記録も書かない
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let (o, out) = e.run(mode, HOST);
            assert_eq!(o.len(), 1, "{mode:?} {o:?}\n{out}");
            assert_eq!(o[0].kind, Kind::Missing, "{mode:?} {o:?}\n{out}");
            assert!(
                out.contains("agents/pjp-chrome-browser/agent.md"),
                "{mode:?}\n{out}"
            );
            assert!(!agent_dest.exists(), "{mode:?} は書かない");
            assert!(!rec_path.exists(), "{mode:?} は記録を書かない");
        }

        // ユーザー手動の subagent を置いておく (掃除の対象外)
        let manual_dest =
            e.t.write("home/.gemini/config/agents/user-manual/agent.md", "keep\n");

        // apply で配置・LF 正規化・記録される
        let (o, out) = e.run(Mode::Apply { force: false }, HOST);
        assert_eq!(o.len(), 1, "{o:?}\n{out}");
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(std::fs::read_to_string(&agent_dest).unwrap(), lf);
        assert_eq!(std::fs::read_to_string(&manual_dest).unwrap(), "keep\n");

        // 既に最新なら check / apply とも Ok
        for mode in [Mode::Check, Mode::Apply { force: false }] {
            let (o, out) = e.run(mode, HOST);
            assert_eq!(o.len(), 1, "{mode:?} {o:?}\n{out}");
            assert_eq!(o[0].kind, Kind::Ok, "{mode:?} {o:?}\n{out}");
        }

        // 正本を更新すると check は Fix、apply で上書き
        let lf_v2 = "---\nname: pjp-chrome-browser\ndescription: chrome v2\n---\n\nbody v2\n";
        e.t.write(src_rel, lf_v2);
        let (o, out) = e.run(Mode::Check, HOST);
        assert_eq!(o.len(), 1, "{o:?}\n{out}");
        assert_eq!(o[0].kind, Kind::Fix, "{o:?}\n{out}");
        assert_eq!(
            std::fs::read_to_string(&agent_dest).unwrap(),
            lf,
            "check は書かない"
        );
        let (o, out) = e.run(Mode::Apply { force: false }, HOST);
        assert_eq!(o.len(), 1, "{o:?}\n{out}");
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(std::fs::read_to_string(&agent_dest).unwrap(), lf_v2);

        // Windows 側で編集すると衝突検知 (apply でも上書きしない、--force で上書き)
        std::fs::write(&agent_dest, "edited locally\n").unwrap();
        for mode in [Mode::Check, Mode::Apply { force: false }] {
            let (o, out) = e.run(mode, HOST);
            assert_eq!(
                o.iter().map(|x| x.kind).collect::<Vec<_>>(),
                vec![Kind::Ok, Kind::Manual],
                "{mode:?} {o:?}\n{out}"
            );
            assert!(
                o[1].notes.iter().any(|n| n.starts_with(
                    "agents/pjp-chrome-browser/agent.md (中身が違う。Windows 側で変わった"
                ) && n.contains("--steps agy-files --force")),
                "{mode:?} {o:?}"
            );
            assert_eq!(
                std::fs::read_to_string(&agent_dest).unwrap(),
                "edited locally\n"
            );
        }
        let (o, out) = e.run(Mode::Apply { force: true }, HOST);
        assert_eq!(o.len(), 1, "{o:?}\n{out}");
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(std::fs::read_to_string(&agent_dest).unwrap(), lf_v2);

        // 上流から消えると check は Fix、apply でファイルと空ディレクトリが掃除される (手動 subagent は残る)
        std::fs::remove_dir_all(
            join_segments(&e.repo(), AGY_AGENTS_DIR).join("pjp-chrome-browser"),
        )
        .unwrap();
        let (o, out) = e.run(Mode::Check, HOST);
        assert_eq!(o.len(), 1, "{o:?}\n{out}");
        assert_eq!(o[0].kind, Kind::Fix, "{o:?}\n{out}");
        assert!(
            out.contains("消す (apply で): agents/pjp-chrome-browser/agent.md"),
            "{out}"
        );
        assert!(agent_dest.exists());
        let (o, out) = e.run(Mode::Apply { force: false }, HOST);
        assert_eq!(o.len(), 1, "{o:?}\n{out}");
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(!agent_dest.exists());
        assert!(
            !e.home()
                .join(".gemini")
                .join("config")
                .join("agents")
                .join("pjp-chrome-browser")
                .exists()
        );
        assert_eq!(std::fs::read_to_string(&manual_dest).unwrap(), "keep\n");
    }

    #[test]
    fn linked_agents_dir_is_left_alone() {
        const HOST: &str =
            "[tools]\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\n";
        let e = Env::new();
        let elsewhere = e.t.path().join("elsewhere-agents");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let agents_dir = e.home().join(".gemini").join("config").join("agents");
        std::fs::create_dir_all(agents_dir.parent().unwrap()).unwrap();
        let mk = FakeSys::new(|c| fake_mklink(c).unwrap());
        crate::link::create_junction(&mk, &agents_dir, &elsewhere).unwrap();

        let (o, out) = e.run(Mode::Apply { force: false }, HOST);
        assert_eq!(
            o.iter().map(|x| x.kind).collect::<Vec<_>>(),
            vec![Kind::Ok, Kind::Manual],
            "{o:?}\n{out}"
        );
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.starts_with("agents (") && n.contains("リンク")),
            "{o:?}"
        );
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    #[test]
    fn real_repo_agy_agents_are_valid() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let agent_md = join_segments(&repo, AGY_AGENTS_DIR)
            .join("pjp-chrome-browser")
            .join("agent.md");
        let text = String::from_utf8(read_agent_md(&agent_md).unwrap()).unwrap();
        assert!(!text.contains('\r'), "LF 改行に正規化されていること");
        assert!(text.starts_with("---\n"), "YAML frontmatter で始まること");
        for needle in [
            "name: pjp-chrome-browser",
            "subagent: true",
            "mainAgent: false",
            "model: flash",
            "name: chrome-devtools",
            "command: npx",
            "\"chrome-devtools-mcp@1.14.0\"",
            "\"--autoConnect\"",
            "chrome://inspect/#remote-debugging",
        ] {
            assert!(text.contains(needle), "{needle} が agent.md に無い");
        }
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
}
