//! private な足し分 (agent-skills-private、旧 claude-skills) があるか (dotfiles-private の ADR 124・128)。
//!
//! 公開の道具 (pjp hub・child・mark・pack・render と入口 pjp) は足し分を前提にしない。足し分があるときだけ、足し分の道具 (pjp ticket など) に
//! 渡す・その案内を出す:
//!
//! - 道具: private な足し分の shim `pjp-skills` が PATH か `<CARGO_HOME か ~/.cargo>/bin/` にある ([`shim`])。dotfiles の手順 pjp (Windows) と
//!   bootstrap-pjp.sh (Linux) が入れる
//! - クローン: `PJP_SKILLS_DIR` → `~/.local/state/dotfiles/agent-skills-private-dir` (fallback: `claude-skills-dir`) →
//!   `~/ghq/github.com/pollenjp/agent-skills-private` (fallback: `claude-skills`) の順に探す ([`skills_dir`])
//! - skill: `~/.claude/skills/pjp-hc-hub-private/` (無ければクローン配下の `skills/pjp-hc-hub-private/`) がある ([`hub_skill_dir`])。
//!   ハブの雛形の重ね (`assets/hub/settings.overlay.json`) もここ

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::{Error, Result, paths, process, text};

/// private な足し分 (agent-skills-private、旧 claude-skills) の shim (private な道具の入口) の名前。
pub const SHIM: &str = "pjp-skills";
/// ハブの足し分の skill の名前。
pub const HUB_SKILL: &str = "pjp-hc-hub-private";
/// private skills クローンの場所を渡す env。
pub const SKILLS_ENV: &str = "PJP_SKILLS_DIR";
/// dotfiles の bootstrap が private skills クローンの場所を書くファイル (`dotfiles_state_dir()` の下)。
pub const STATE_FILE: &str = "agent-skills-private-dir";
/// 改名前の state ファイル名 (fallback)。
pub const LEGACY_STATE_FILE: &str = "claude-skills-dir";
/// ghq の既定の場所 (ホームからの相対。`/` 区切り)。
pub const GHQ_REL: &str = "ghq/github.com/pollenjp/agent-skills-private";
/// 改名前の ghq の既定の場所 (fallback。ホームからの相対。`/` 区切り)。
pub const LEGACY_GHQ_REL: &str = "ghq/github.com/pollenjp/claude-skills";

/// private skills クローンをどこで見つけたか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillsSource {
    Env,
    StateFile,
    LegacyStateFile,
    GhqDefault,
    LegacyGhqDefault,
}

impl SkillsSource {
    /// 表示の文 (`clone: <path> (<これ>)`)。
    pub fn describe(self) -> &'static str {
        match self {
            Self::Env => "PJP_SKILLS_DIR から",
            Self::StateFile => "~/.local/state/dotfiles/agent-skills-private-dir から",
            Self::LegacyStateFile => "~/.local/state/dotfiles/claude-skills-dir (旧名) から",
            Self::GhqDefault => "ghq の既定の場所 (agent-skills-private)",
            Self::LegacyGhqDefault => "ghq の既定の場所 (旧 claude-skills)",
        }
    }
}

/// 見つけた private skills クローン。`notes` は探す途中で飛ばしたもの (古い控えなど)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillsDir {
    pub path: PathBuf,
    pub source: SkillsSource,
    pub notes: Vec<String>,
}

/// `dir` が Rust の道具を持つ private skills クローンか (`Cargo.toml` と `rust-toolchain.toml` がある)。
pub fn is_skills_clone(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file() && dir.join("rust-toolchain.toml").is_file()
}

/// `dir` がクローンでないわけ (エラーの文に添える)。
fn why_not_clone(dir: &Path) -> String {
    if !dir.exists() {
        "ありません".to_owned()
    } else if !dir.is_dir() {
        "ディレクトリではありません".to_owned()
    } else {
        let missing: Vec<&str> = ["Cargo.toml", "rust-toolchain.toml"]
            .into_iter()
            .filter(|f| !dir.join(f).is_file())
            .collect();
        format!(
            "{} がありません (Rust の道具より前の clone なら git pull)",
            missing.join("・")
        )
    }
}

/// dotfiles の控えの中身から、1 行目のパスを読む。UTF-8 の BOM・UTF-16 の BOM (PowerShell 5 の Out-File)・CRLF・
/// 前後の空白を除く。空なら None。
pub fn read_state_file(bytes: &[u8]) -> Option<String> {
    let decoded = text::decode_text(bytes);
    let line = decoded.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

/// 今の env とホームで private skills クローン (agent-skills-private、旧 claude-skills) を探す。
pub fn skills_dir() -> Result<SkillsDir> {
    let home = paths::home_dir()?;
    skills_dir_in(std::env::var_os(SKILLS_ENV).as_deref(), &home)
}

/// `env` (`PJP_SKILLS_DIR` の値) と `home` で private skills クローンを探す。
///
/// 優先順:
/// 1. `PJP_SKILLS_DIR` (設定されているのにクローンでなければ他へ fallback せず設定エラー)
/// 2. `~/.local/state/dotfiles/agent-skills-private-dir` (無ければ・無効なら旧 `claude-skills-dir` に fallback)
/// 3. `~/ghq/github.com/pollenjp/agent-skills-private` (無ければ旧 `claude-skills` に fallback)
pub fn skills_dir_in(env: Option<&OsStr>, home: &Path) -> Result<SkillsDir> {
    let mut tried = Vec::new();
    let mut notes = Vec::new();

    if let Some(v) = env.filter(|v| !v.is_empty()) {
        let path = std::path::absolute(v).unwrap_or_else(|_| PathBuf::from(v));
        if is_skills_clone(&path) {
            return Ok(SkillsDir {
                path,
                source: SkillsSource::Env,
                notes,
            });
        }
        return Err(Error::config(format!(
            "{SKILLS_ENV} ({}) は agent-skills-private (旧 claude-skills) の clone ではありません: {}",
            path.display(),
            why_not_clone(&path)
        )));
    }
    tried.push(format!("{SKILLS_ENV}: 空"));

    let state_dir = paths::resolve_xdg(home, None, ".local/state/dotfiles");
    for (file_name, source) in [
        (STATE_FILE, SkillsSource::StateFile),
        (LEGACY_STATE_FILE, SkillsSource::LegacyStateFile),
    ] {
        let state = state_dir.join(file_name);
        let skipped = match std::fs::read(&state) {
            Ok(bytes) => match read_state_file(&bytes) {
                Some(line) => {
                    let path = PathBuf::from(&line);
                    if path.is_absolute() && is_skills_clone(&path) {
                        return Ok(SkillsDir {
                            path,
                            source,
                            notes,
                        });
                    }
                    let why = if path.is_absolute() {
                        why_not_clone(&path)
                    } else {
                        "絶対パスではありません".to_owned()
                    };
                    Some(format!(
                        "{} が指す {line} は使えません: {why}",
                        state.display()
                    ))
                }
                None => Some(format!("{} が空です", state.display())),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tried.push(format!("{}: ありません", state.display()));
                None
            }
            Err(e) => Some(format!("{} を読めません: {e}", state.display())),
        };
        if let Some(note) = skipped {
            tried.push(note.clone());
            notes.push(note);
        }
    }

    for (rel, source) in [
        (GHQ_REL, SkillsSource::GhqDefault),
        (LEGACY_GHQ_REL, SkillsSource::LegacyGhqDefault),
    ] {
        let ghq = paths::resolve_xdg(home, None, rel);
        if is_skills_clone(&ghq) {
            return Ok(SkillsDir {
                path: ghq,
                source,
                notes,
            });
        }
        tried.push(format!("{}: {}", ghq.display(), why_not_clone(&ghq)));
    }

    let list: Vec<String> = tried.iter().map(|t| format!("  - {t}")).collect();
    Err(Error::config(format!(
        "agent-skills-private (旧 claude-skills) の clone が見つかりません。試した所:\n{}\n{SKILLS_ENV} に clone のパスを入れるか、dotfiles の bootstrap で clone してください",
        list.join("\n")
    )))
}

/// このマシンの `pjp-skills` の場所 (PATH → `$CARGO_HOME/bin` → `~/.cargo/bin`)。無ければ None。
pub fn shim() -> Option<PathBuf> {
    shim_in(
        std::env::var_os("PATH").as_deref(),
        std::env::var_os("CARGO_HOME").as_deref(),
        paths::home_dir().ok().as_deref(),
    )
}

/// `pjp-skills` を、PATH の形の `path_var` → `cargo_home` の `bin` → `home` の `.cargo/bin` の順に探す (Windows は `.exe` なども)。
/// 空の値は無いものとみる。
pub fn shim_in(
    path_var: Option<&OsStr>,
    cargo_home: Option<&OsStr>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    let bins = cargo_home
        .filter(|v| !v.is_empty())
        .map(|c| Path::new(c).join("bin"))
        .into_iter()
        .chain(home.map(|h| h.join(".cargo").join("bin")));
    path_var
        .filter(|v| !v.is_empty())
        .and_then(|pv| process::find_in(pv, SHIM))
        .or_else(|| {
            bins.filter_map(|dir| std::env::join_paths([dir]).ok())
                .find_map(|pv| process::find_in(&pv, SHIM))
        })
}

/// ホーム `home` の下の、ハブの足し分の skill のディレクトリ (無ければ None)。
///
/// `~/.claude/skills/pjp-hc-hub-private/` を優先し、無ければ private skills クローン新旧パスの
/// `skills/pjp-hc-hub-private/` を探す (`PJP_SKILLS_DIR` は見ない。env 付きで探すときは [`hub_skill_dir_in`])。
pub fn hub_skill_dir(home: &Path) -> Option<PathBuf> {
    hub_skill_dir_in(None, home)
}

/// `env` (`PJP_SKILLS_DIR`) と `home` から、ハブの足し分の skill のディレクトリを探す。
pub fn hub_skill_dir_in(env: Option<&OsStr>, home: &Path) -> Option<PathBuf> {
    let dir = home.join(".claude").join("skills").join(HUB_SKILL);
    if dir.is_dir() {
        return Some(dir);
    }
    let clone = skills_dir_in(env, home).ok()?;
    let in_clone = clone.path.join("skills").join(HUB_SKILL);
    in_clone.is_dir().then_some(in_clone)
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - pjp-skills は PATH → CARGO_HOME の bin → ~/.cargo/bin の順に探し、どこにも無ければ None。空の PATH・CARGO_HOME は無いものとみる
    //! - 実行できないファイル (Unix で実行の権限が無い) は数えない
    //! - private skills クローンは PJP_SKILLS_DIR → agent-skills-private-dir → claude-skills-dir → ghq 新パス → ghq 旧パスの順に探す
    //! - PJP_SKILLS_DIR が無効なら他へ fallback せず設定エラー。新 state が無効なら notes に残して旧 state / ghq へ fallback する
    //! - ハブの足し分の skill は ~/.claude/skills/pjp-hc-hub-private を優先し、無ければクローン新旧パス配下に fallback する

    use super::*;
    use crate::exit::CONFIG;
    use crate::testutil::TempDir;

    fn exe(t: &TempDir, dir: &str) -> PathBuf {
        let name = format!("{SHIM}{}", std::env::consts::EXE_SUFFIX);
        let p = t.write(&format!("{dir}/{name}"), "#!/bin/sh\nexit 0\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    }

    fn pv(t: &TempDir, dir: &str) -> std::ffi::OsString {
        std::env::join_paths([t.path().join(dir)]).unwrap()
    }

    fn make_clone(t: &TempDir, rel: &str) -> PathBuf {
        t.write(&format!("{rel}/Cargo.toml"), "[workspace]\n");
        t.write(
            &format!("{rel}/rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.99.1\"\n",
        );
        t.path().join(rel)
    }

    fn write_state(t: &TempDir, name: &str, contents: impl AsRef<[u8]>) {
        t.write(&format!(".local/state/dotfiles/{name}"), contents);
    }

    #[test]
    fn shim_is_found_in_path_then_cargo_home_then_home() {
        let t = TempDir::new("extras-shim");
        let home = t.path().join("home");
        let cargo = t.path().join("cargo");
        assert_eq!(
            shim_in(Some(&pv(&t, "path")), Some(cargo.as_os_str()), Some(&home)),
            None
        );
        let in_home = exe(&t, "home/.cargo/bin");
        assert_eq!(
            shim_in(Some(&pv(&t, "path")), Some(cargo.as_os_str()), Some(&home)).as_deref(),
            Some(in_home.as_path())
        );
        let in_cargo = exe(&t, "cargo/bin");
        assert_eq!(
            shim_in(Some(&pv(&t, "path")), Some(cargo.as_os_str()), Some(&home)).as_deref(),
            Some(in_cargo.as_path())
        );
        let in_path = exe(&t, "path");
        assert_eq!(
            shim_in(Some(&pv(&t, "path")), Some(cargo.as_os_str()), Some(&home)).as_deref(),
            Some(in_path.as_path())
        );
        // 空の PATH・CARGO_HOME は無いものとみる (~/.cargo/bin で見つかる)
        assert_eq!(
            shim_in(Some(OsStr::new("")), Some(OsStr::new("")), Some(&home)).as_deref(),
            Some(in_home.as_path())
        );
        assert_eq!(shim_in(None, None, None), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_without_the_execute_bit_is_not_the_shim() {
        let t = TempDir::new("extras-noexec");
        t.write(&format!("path/{SHIM}"), "#!/bin/sh\n");
        assert_eq!(shim_in(Some(&pv(&t, "path")), None, None), None);
    }

    #[test]
    fn skills_dir_prefers_env_and_rejects_invalid_env() {
        let home = TempDir::new("skills-env");
        let wt = make_clone(&home, "worktree");
        let ghq_new = make_clone(&home, GHQ_REL);
        write_state(&home, STATE_FILE, format!("{}\n", ghq_new.display()));

        let found = skills_dir_in(Some(wt.as_os_str()), home.path()).unwrap();
        assert_eq!(found.source, SkillsSource::Env);
        assert_eq!(found.path, wt);

        // 空の env は無いのと同じ
        let found = skills_dir_in(Some(OsStr::new("")), home.path()).unwrap();
        assert_eq!(found.source, SkillsSource::StateFile);

        // 無効な PJP_SKILLS_DIR はフォールバックせず設定エラー
        let bad = home.path().join("nope");
        let err = skills_dir_in(Some(bad.as_os_str()), home.path()).unwrap_err();
        assert_eq!(err.code(), CONFIG);
        assert!(err.message().contains(SKILLS_ENV), "{err}");
        assert!(
            err.message()
                .contains("agent-skills-private (旧 claude-skills)"),
            "{err}"
        );
    }

    #[test]
    fn skills_dir_falls_back_through_new_and_legacy_state_and_ghq() {
        // 1. 新 state が旧 state・ghq より優先される
        let home = TempDir::new("skills-state-new");
        let c_new = make_clone(&home, "src/new");
        let c_old = make_clone(&home, "src/old");
        make_clone(&home, GHQ_REL);
        make_clone(&home, LEGACY_GHQ_REL);
        write_state(&home, STATE_FILE, format!("{}\n", c_new.display()));
        write_state(&home, LEGACY_STATE_FILE, format!("{}\n", c_old.display()));
        let found = skills_dir_in(None, home.path()).unwrap();
        assert_eq!(found.source, SkillsSource::StateFile);
        assert_eq!(found.path, c_new);
        assert!(found.notes.is_empty());

        // 2. 新 state が無効 (消えたパス) なら notes に残して旧 state へ fallback
        write_state(&home, STATE_FILE, "/no/such/agent-skills-private\n");
        let found = skills_dir_in(None, home.path()).unwrap();
        assert_eq!(found.source, SkillsSource::LegacyStateFile);
        assert_eq!(found.path, c_old);
        assert_eq!(found.notes.len(), 1);
        assert!(found.notes[0].contains("/no/such/agent-skills-private"));

        // 3. 新 state が空・旧 state が相対パスなら新 ghq へ fallback
        write_state(&home, STATE_FILE, "\n");
        write_state(&home, LEGACY_STATE_FILE, "relative/path\n");
        let found = skills_dir_in(None, home.path()).unwrap();
        assert_eq!(found.source, SkillsSource::GhqDefault);
        assert_eq!(found.path, home.path().join(GHQ_REL));
        assert_eq!(found.notes.len(), 2);

        // 4. 新 ghq が無ければ旧 ghq へ fallback
        let legacy_only = TempDir::new("skills-ghq-legacy");
        let legacy_ghq = make_clone(&legacy_only, LEGACY_GHQ_REL);
        let found = skills_dir_in(None, legacy_only.path()).unwrap();
        assert_eq!(found.source, SkillsSource::LegacyGhqDefault);
        assert_eq!(found.path, legacy_ghq);
        assert!(found.notes.is_empty());
    }

    #[test]
    fn skills_dir_missing_lists_all_new_and_legacy_candidates() {
        let home = TempDir::new("skills-missing");
        home.write(&format!("{GHQ_REL}/README.md"), "not a rust clone\n");
        write_state(&home, STATE_FILE, "/gone/new\n");
        write_state(&home, LEGACY_STATE_FILE, "/gone/old\n");
        let err = skills_dir_in(None, home.path()).unwrap_err();
        assert_eq!(err.code(), CONFIG);
        let m = err.message();
        for want in [
            "agent-skills-private (旧 claude-skills)",
            SKILLS_ENV,
            STATE_FILE,
            LEGACY_STATE_FILE,
            "/gone/new",
            "/gone/old",
            "agent-skills-private",
            "claude-skills",
        ] {
            assert!(m.contains(want), "{want} が無い: {m}");
        }
    }

    #[test]
    fn state_file_reads_bom_crlf_and_utf16() {
        assert_eq!(
            read_state_file(b"\xEF\xBB\xBFC:\\Users\\u\\ghq\\agent-skills-private\r\n").as_deref(),
            Some(r"C:\Users\u\ghq\agent-skills-private")
        );
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("C:\\x\r\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(read_state_file(&le).as_deref(), Some(r"C:\x"));
        assert_eq!(read_state_file(b"  \n"), None);
    }

    #[test]
    fn hub_skill_dir_prefers_claude_skills_then_falls_back_to_clone() {
        let t = TempDir::new("extras-skill");
        assert_eq!(hub_skill_dir(t.path()), None);
        t.write(".claude/skills/pjp-hc-hub-private", "not a dir");
        assert_eq!(hub_skill_dir(t.path()), None);

        // クローン新パス配下へ fallback
        let clone_new = make_clone(&t, GHQ_REL);
        let clone_skill = clone_new.join("skills").join(HUB_SKILL);
        std::fs::create_dir_all(&clone_skill).unwrap();
        assert_eq!(hub_skill_dir(t.path()), Some(clone_skill));

        // ~/.claude/skills/pjp-hc-hub-private がディレクトリなら最優先
        let u = TempDir::new("extras-skill-dir");
        let claude_skill = u.path().join(".claude").join("skills").join(HUB_SKILL);
        std::fs::create_dir_all(&claude_skill).unwrap();
        let clone_old = make_clone(&u, LEGACY_GHQ_REL);
        std::fs::create_dir_all(clone_old.join("skills").join(HUB_SKILL)).unwrap();
        assert_eq!(hub_skill_dir(u.path()), Some(claude_skill));

        // 旧クローン配下へも fallback
        let v = TempDir::new("extras-skill-legacy");
        let legacy_clone = make_clone(&v, LEGACY_GHQ_REL);
        let legacy_skill = legacy_clone.join("skills").join(HUB_SKILL);
        std::fs::create_dir_all(&legacy_skill).unwrap();
        assert_eq!(hub_skill_dir(v.path()), Some(legacy_skill));
    }
}
