//! claude-skills (order 50): `agent-skills-private` (旧 `claude-skills`) の clone の `skills/`・`rules/` を
//! `claude` 向けにビルド展開して `~/.claude/` へ実体出力し、`agents/`・`commands/` は 1 つずつ配置する。
//! Linux の `nix/scripts/bootstrap-claude-skills.sh` に当たる。
//!
//! - `skills/`: `.claude-plugin/plugin.json` を持つ skill のみ Claude Code plugin のため junction、
//!   それ以外は `SKILL.md`・`references/**`・`pjp-env.txt` を実体ファイルとして展開 (`@SKILL_DIR@`・条件ブロック展開)
//! - `rules/`: `agent_render::render_file` で Claude 向け・このホストの値 (`@host`)・private (`@private`) で展開してコピー
//! - clone の場所の控えは `.local/state/dotfiles/agent-skills-private-dir` のみへ書き、旧控えファイルが残っていれば削除する

use super::linker::{Linker, Source};
use super::skill_deploy;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::agent_render::{self, Agent, RenderOptions, Visibility};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::link::{is_link, same_path};
use crate::record::Records;
use crate::report::Kind;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// `Linker` に任せる種類 (`skills` と `rules` はレンダリング展開するため別扱い)
pub const KINDS: [&str; 2] = ["agents", "commands"];
/// コピーの記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "claude-skills.deployed.json";
/// clone の場所の控え (ホームからの相対。正本 1 ファイルのみ)
pub const STATE_FILE_REL: &str = ".local/state/dotfiles/agent-skills-private-dir";
/// 廃止した旧控えファイル (apply 時に残っていれば削除する)
pub const LEGACY_STATE_FILES: [&str; 3] = [
    ".local/state/dotfiles/claude-skills-dir",
    ".local/state/dotfiles/agy-skills-dir",
    ".local/state/dotfiles/codex-skills-dir",
];

/// 控えのファイル名が private skills repo 名として妥当か (新旧両対応)。
pub(crate) fn is_private_skills_name(p: &Path) -> bool {
    p.file_name().is_some_and(|n| {
        let s = n.to_string_lossy();
        s.eq_ignore_ascii_case("agent-skills-private") || s.eq_ignore_ascii_case("claude-skills")
    })
}

/// 控えファイルの 1 行目。BOM・CRLF・前後の空白を落とす。無い・空なら None。
pub(crate) fn read_state_line(path: &Path) -> Option<PathBuf> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let line = text.trim_start_matches('\u{feff}').lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

/// 前の clone の場所を新旧の控えファイルから探す (リンク移行用)。
pub(crate) fn read_prev_clone(home: &Path, clone: &Path) -> Option<PathBuf> {
    std::iter::once(STATE_FILE_REL)
        .chain(LEGACY_STATE_FILES)
        .find_map(|rel| {
            read_state_line(&join_segments(home, rel))
                .filter(|p| !same_path(p, clone) && is_private_skills_name(p))
        })
}

/// `agent-skills-private` (旧 `claude-skills`) の clone を新旧両対応で解決する。
pub fn clone_dir(ctx: &Ctx) -> PathBuf {
    for var in ["AGENT_SKILLS_PRIVATE_DIR", "CLAUDE_SKILLS_DIR"] {
        if let Some(v) = ctx.sys.env(var) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    let new_sib = ctx.sibling("agent-skills-private");
    if new_sib.is_dir() {
        return new_sib;
    }
    let old_sib = ctx.sibling("claude-skills");
    if old_sib.is_dir() {
        return old_sib;
    }
    for rel in std::iter::once(STATE_FILE_REL).chain(LEGACY_STATE_FILES) {
        if let Some(p) = read_state_line(&join_segments(&ctx.roots.user_profile, rel))
            && p.is_dir()
        {
            return p;
        }
    }
    new_sib
}

pub struct ClaudeSkills;

impl Step for ClaudeSkills {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "claude-skills",
            order: 50,
            title: "agent-skills-private (旧 claude-skills) の skill・rule などを claude 向けに展開して ~/.claude/ へ配置する",
            gate: Gate::AllTools(&["windowsClaudeCode", "privateSkills"]),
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
        let home = ctx.roots.user_profile.clone();
        let prev = read_prev_clone(&home, &clone);
        let record_path = ctx.state_dir.join(RECORD_FILE);
        let records = match Records::load(&record_path) {
            Ok(r) => r,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![
                    Outcome::new(Kind::Failed, "claude-skills のコピーの記録が壊れている").note(e),
                ];
            }
        };
        let claude = home.join(".claude");
        let src = Source {
            root: clone.clone(),
            prev,
            foreign_suffix: None,
            kinds: &KINDS,
            skip_skills: Vec::new(),
            select: None,
            origin: "clone",
            absorb: "agent-skills-private",
            step: "claude-skills",
        };
        let mut w = Linker::new(src, claude.clone(), mode, records);
        skill_deploy::sync_skills(
            ctx,
            &mut w,
            Agent::Claude,
            Visibility::Private,
            &clone,
            &claude.join("skills"),
        );
        sync_claude_rules(ctx, &mut w, &clone, &claude);
        w.run(ctx);
        let state = sync_clone_state_file(ctx, &mut w, &home);
        w.finish(ctx, &record_path, state)
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        skip_if_all_ok_with_record(force, check_outcomes, &ctx.state_dir.join(RECORD_FILE))
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["claude-files"]
    }
}

/// `clone/rules/*.md` (README.md 除外) を `Agent::Claude` 向けに展開して `~/.claude/rules/` へ配置し、不要な管理ファイルを掃除する。
fn sync_claude_rules(ctx: &mut Ctx, w: &mut Linker, clone: &Path, claude: &Path) {
    let dest_dir = claude.join("rules");
    if is_link(&dest_dir) {
        w.skip(
            ctx,
            "rules (~/.claude/rules がリンク。手でつないだ場所なので、この種類には触らない)"
                .to_string(),
        );
        return;
    }
    let mut kept: HashSet<PathBuf> = HashSet::new();
    let src_dir = clone.join("rules");
    if let Ok(entries) = std::fs::read_dir(&src_dir) {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "README.md" && n.ends_with(".md"))
            .collect();
        names.sort();
        for name in names {
            let src = src_dir.join(&name);
            if !src.is_file() {
                continue;
            }
            let label = format!("rules/{name}");
            let opts = RenderOptions {
                host: Some(agent_render::host_of(&ctx.host)),
                visibility: Some(Visibility::Private),
                // @include は rules/ の中だけを読む (上の dir の SKILL.md で root を広げない)
                include_root: Some(&src_dir),
                ..RenderOptions::new(Agent::Claude)
            };
            let rendered = match agent_render::render_file(&src, &opts) {
                Ok(s) => s,
                Err(e) => {
                    w.fail(ctx, format!("{label} の展開に失敗 ({e})"));
                    kept.insert(dest_dir.join(&name));
                    continue;
                }
            };
            if rendered.is_empty() {
                continue;
            }
            let dest = dest_dir.join(&name);
            w.copy_bytes(ctx, rendered.as_bytes(), &dest, &label);
            kept.insert(dest);
        }
    }

    // 記録にあるルールのうち今回対象外・消滅したものを掃除する
    let mut keys = w.records.keys();
    keys.sort();
    for key in keys {
        let dest = PathBuf::from(&key);
        let Ok(rel) = dest.strip_prefix(&dest_dir) else {
            continue;
        };
        if rel.components().count() != 1 || kept.contains(&dest) {
            continue;
        }
        let name = rel.to_string_lossy().into_owned();
        let label = format!("rules/{name}");
        if !dest.exists() || is_link(&dest) {
            if w.mode.writes() {
                w.records.remove(&key);
            } else {
                w.records_dirty = true;
            }
            continue;
        }
        let recorded = w.records.get(&key).map(str::to_string);
        match fsutil::sha256_file(&dest) {
            Ok(have) if recorded.as_deref() == Some(have.as_str()) => {
                match w.mode {
                    Mode::Check => ctx.say(format!("消す (apply で): {label} (clone から消えた)")),
                    Mode::DryRun { .. } => ctx.say(format!("[dry-run] 消す: {label}")),
                    Mode::Apply { .. } => {
                        if let Err(e) = std::fs::remove_file(&dest) {
                            w.fail(ctx, format!("{label} を消せない ({e})"));
                            continue;
                        }
                        w.records.remove(&key);
                        ctx.say(format!("消しました: {label} (clone から消えた)"));
                    }
                }
                w.tally.removed += 1;
            }
            Ok(_) => {
                w.skip(
                    ctx,
                    format!("{label} (clone から消えたが Windows 側で変わっている。残す)"),
                );
                if w.mode.writes() {
                    w.records.remove(&key);
                } else {
                    w.records_dirty = true;
                }
            }
            Err(e) => w.fail(ctx, format!("{label} が読めない ({e})")),
        }
    }
}

/// 控えに clone の場所を書く。揃っていれば None、無い・違えばその種類 (apply では書く)。
pub(crate) fn sync_state_file(ctx: &mut Ctx, w: &mut Linker, path: &Path) -> Option<Kind> {
    let desired = format!("{}\n", w.src.root.display());
    let kind = match std::fs::read(path) {
        Ok(have) if have == desired.as_bytes() => return None,
        Ok(_) => Kind::Fix,
        Err(_) => Kind::Missing,
    };
    let shown = path.display();
    match w.mode {
        Mode::Check => ctx.say(format!("clone の場所の控えを書く (apply で): {shown}")),
        Mode::DryRun { .. } => ctx.say(format!("[dry-run] clone の場所の控えを書く: {shown}")),
        Mode::Apply { .. } => match fsutil::write_atomic(path, desired.as_bytes()) {
            Ok(()) => ctx.say(format!("clone の場所の控えを書きました: {shown}")),
            Err(e) => w.fail(ctx, format!("{shown} を書けない ({e})")),
        },
    }
    Some(kind)
}

/// clone の場所の控えを `agent-skills-private-dir` 1 ファイルに統一し、残存する旧控えファイル
/// (`claude-skills-dir`・`agy-skills-dir`・`codex-skills-dir`) を掃除する。
pub(crate) fn sync_clone_state_file(ctx: &mut Ctx, w: &mut Linker, home: &Path) -> Option<Kind> {
    let state_file = join_segments(home, STATE_FILE_REL);
    let mut state = sync_state_file(ctx, w, &state_file);
    for rel in LEGACY_STATE_FILES {
        let old = join_segments(home, rel);
        if !old.exists() && !is_link(&old) {
            continue;
        }
        let shown = old.display();
        match w.mode {
            Mode::Check => {
                ctx.say(format!("旧控えファイルを消す (apply で): {shown}"));
                state = super::agy_files::worse_kind(state, Some(Kind::Fix));
            }
            Mode::DryRun { .. } => {
                ctx.say(format!("[dry-run] 旧控えファイルを消す: {shown}"));
                state = super::agy_files::worse_kind(state, Some(Kind::Fix));
            }
            Mode::Apply { .. } => match std::fs::remove_file(&old) {
                Ok(()) => ctx.say(format!("旧控えファイルを消しました: {shown}")),
                Err(e) => w.fail(ctx, format!("旧控えファイル {shown} を消せない ({e})")),
            },
        }
    }
    state
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 通常 skill は claude 向けに実体展開され (@SKILL_DIR@ と条件ブロック展開)、plugin (.claude-plugin/plugin.json) のみ junction
    //! - rules は条件ブロック展開してコピー、README.md は除外。agent-skills-private-dir と claude-skills-dir の両方に書き出す
    //! - 未管理実体・外部リンクは保護して飛ばす
    //! - 前の clone を指す旧 junction をリンク先を傷つけずに安全に実体展開へ移行し、消えた skill の旧 junction は外す
    //! - clone から消えた管理対象 skill・rule を掃除し、変更済みファイルは残す
    //! - clone が無ければ manual

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::link::{is_link, link_target, same_path};
    use crate::manifest::Roots;
    use crate::report::Kind;
    use crate::testutil::{FakeSys, TempDir, fake_mklink};
    use std::path::{Path, PathBuf};

    struct Env {
        t: TempDir,
    }

    impl Env {
        fn new() -> Self {
            let t = TempDir::new("claude-skills");
            std::fs::create_dir_all(t.path().join("g").join("dotfiles")).unwrap();
            t.write(
                "g/claude-skills/skills/pjp-a/SKILL.md",
                "---\nname: pjp-a\ndescription: a\n---\n\npath: @SKILL_DIR@/scripts/a.sh\n",
            );
            t.write(
                "g/claude-skills/skills/pjp-plug/SKILL.md",
                "---\nname: pjp-plug\ndescription: plug\n---\n",
            );
            t.write(
                "g/claude-skills/skills/pjp-plug/.claude-plugin/plugin.json",
                "{\"name\":\"pjp-plug\"}\n",
            );
            t.write("g/claude-skills/skills/README.md", "readme\n");
            t.write(
                "g/claude-skills/rules/pjp-r.md",
                "<!-- @agent: claude -->\nrule\n<!-- @else -->\nother\n<!-- @end -->\n",
            );
            t.write("g/claude-skills/rules/README.md", "readme\n");
            t.write("g/claude-skills/agents/README.md", "readme\n");
            Env { t }
        }

        fn clone(&self) -> PathBuf {
            self.t.path().join("g").join("claude-skills")
        }

        fn claude(&self, rel: &str) -> PathBuf {
            let mut p = self.t.path().join("home").join(".claude");
            for seg in rel.split('/') {
                if !seg.is_empty() {
                    p.push(seg);
                }
            }
            p
        }

        fn state_file(&self) -> PathBuf {
            join_segments(&self.t.path().join("home"), STATE_FILE_REL)
        }

        fn legacy_state_file(&self, name: &str) -> PathBuf {
            self.t
                .path()
                .join("home")
                .join(".local")
                .join("state")
                .join("dotfiles")
                .join(name)
        }

        fn run(&self, mode: Mode) -> (Vec<Outcome>, String) {
            let sys = FakeSys::new(|c| fake_mklink(c).expect("mklink だけを打つ"));
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("g").join("dotfiles"),
                    roots: Roots::from_home(&self.t.path().join("home")),
                    state_dir: self.t.path().join("state"),
                    host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                    sys: &sys,
                    out: &mut out,
                };
                ClaudeSkills.run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        }
    }

    fn kinds(o: &[Outcome]) -> Vec<Kind> {
        o.iter().map(|x| x.kind).collect()
    }

    #[test]
    fn deploys_skills_plugins_rules_and_single_state_file() {
        let e = Env::new();
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let (o, _) = e.run(mode);
            assert_eq!(kinds(&o), vec![Kind::Missing], "{mode:?} {o:?}");
            assert!(!e.claude("skills").exists());
            assert!(!e.state_file().exists());
        }
        let (o, out) = e.run(Mode::Apply { force: false });
        assert_eq!(kinds(&o), vec![Kind::Ok], "{o:?}\n{out}");

        // 通常 skill は実体展開・@SKILL_DIR@ 置換済み
        assert!(!is_link(&e.claude("skills/pjp-a")));
        let md = std::fs::read_to_string(e.claude("skills/pjp-a/SKILL.md")).unwrap();
        assert!(!md.contains("@SKILL_DIR@"));
        assert!(md.contains("/claude-skills/skills/pjp-a/scripts/a.sh"));

        // plugin のみ junction
        assert!(is_link(&e.claude("skills/pjp-plug")));
        assert!(same_path(
            &link_target(&e.claude("skills/pjp-plug")).unwrap(),
            &e.clone().join("skills/pjp-plug")
        ));

        // rules は条件ブロック展開
        assert_eq!(
            std::fs::read_to_string(e.claude("rules/pjp-r.md")).unwrap(),
            "rule\n"
        );
        assert!(!e.claude("skills/README.md").exists());
        assert!(!e.claude("rules/README.md").exists());

        // state ファイルは agent-skills-private-dir 1 ファイルのみ書き出し
        let want_state = format!("{}\n", e.clone().display());
        assert_eq!(std::fs::read_to_string(e.state_file()).unwrap(), want_state);
        for old in ["claude-skills-dir", "agy-skills-dir", "codex-skills-dir"] {
            assert!(!e.legacy_state_file(old).exists(), "{old} を作らない");
        }

        let (o, _) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok], "{o:?}");

        // 描けないルールは失敗にして、前に配ったものを残す
        e.t.write(
            "g/claude-skills/rules/pjp-r.md",
            "<!-- @host: unknownCondition -->\nx\n<!-- @end -->\n",
        );
        let (o, out) = e.run(Mode::Apply { force: false });
        assert_eq!(kinds(&o), vec![Kind::Failed], "{o:?}\n{out}");
        assert_eq!(
            std::fs::read_to_string(e.claude("rules/pjp-r.md")).unwrap(),
            "rule\n"
        );
    }

    #[test]
    fn migrates_old_junctions_safely_and_prunes_gone() {
        let e = Env::new();
        let old = e.t.path().join("old").join("claude-skills");
        e.t.write("old/claude-skills/skills/pjp-a/SKILL.md", "old\n");
        e.t.write("old/claude-skills/skills/pjp-gone/SKILL.md", "gone\n");
        e.t.write(
            "home/.local/state/dotfiles/claude-skills-dir",
            &format!("\u{feff}{}\r\n", old.display()),
        );
        let sys = FakeSys::new(|c| fake_mklink(c).unwrap());
        std::fs::create_dir_all(e.claude("skills")).unwrap();
        for name in ["pjp-a", "pjp-gone"] {
            crate::link::create_junction(
                &sys,
                &e.claude(&format!("skills/{name}")),
                &old.join("skills").join(name),
            )
            .unwrap();
        }

        let (o, out) = e.run(Mode::Apply { force: false });
        assert_eq!(kinds(&o), vec![Kind::Ok], "{o:?}\n{out}");
        assert!(!is_link(&e.claude("skills/pjp-a")));
        assert!(e.claude("skills/pjp-a/SKILL.md").is_file());
        assert!(!is_link(&e.claude("skills/pjp-gone")) && !e.claude("skills/pjp-gone").exists());
        // リンク先の正本は絶対に消さない!
        assert!(old.join("skills/pjp-a/SKILL.md").is_file());
        assert!(old.join("skills/pjp-gone/SKILL.md").is_file());
    }

    #[test]
    fn prefers_agent_skills_private_over_claude_skills() {
        let e = Env::new();
        e.t.write(
            "g/agent-skills-private/skills/pjp-new/SKILL.md",
            "---\nname: pjp-new\ndescription: new\n---\n",
        );
        let (o, out) = e.run(Mode::Apply { force: false });
        assert_eq!(kinds(&o), vec![Kind::Ok], "{o:?}\n{out}");
        assert!(e.claude("skills/pjp-new/SKILL.md").is_file());
        assert!(!e.claude("skills/pjp-a").exists());
    }

    #[test]
    fn missing_clone_is_manual() {
        let e = Env::new();
        std::fs::remove_dir_all(e.clone()).unwrap();
        let (o, _) = e.run(Mode::Apply { force: false });
        assert_eq!(kinds(&o), vec![Kind::Manual], "{o:?}");
        assert!(!e.claude("skills").exists());
    }
}
