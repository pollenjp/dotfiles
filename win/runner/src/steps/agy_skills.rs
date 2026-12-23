//! agy-skills (order 50): `agent-skills-private` (旧 `claude-skills`) の `skills/` を `agy` 向けに展開して
//! `%USERPROFILE%\.gemini\config\skills\` へ実体出力し、`rules/*.md` を条件ブロック展開したうえで
//! Antigravity 形式 (`trigger: glob` / `trigger: always_on`) へ変換して `%USERPROFILE%\.gemini\config\rules\` へ配置する。
//! Linux の `nix/scripts/bootstrap-agy-skills.sh` に当たる。最後に agy の skill の一覧の大きさを見て、上限に近ければ ※ で知らせる (超えると、
//! 大きい skill から説明が落ちて選ばれなくなる)。

use super::agy_files::disabled_skills;
use super::claude_skills::{clone_dir, read_prev_clone, sync_clone_state_file};
use super::linker::{Linker, Source};
use super::skill_deploy;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::agent_render::{self, Agent, RenderOptions, Visibility, agy, convert_rule_to_agy};
use crate::context::Ctx;
use crate::fsutil;
use crate::link::is_link;
use crate::record::Records;
use crate::report::Kind;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// `Linker` に任せる種類 (`skills` と `rules` は変換・実体展開で配置)
pub const KINDS: [&str; 0] = [];
/// コピーの記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "agy-skills.deployed.json";

pub struct AgySkills;

impl Step for AgySkills {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-skills",
            order: 50,
            title: "agent-skills-private (旧 claude-skills) の skill を ~/.gemini/config/skills/ へ実体展開し、rules/*.md を Antigravity 形式へ変換して配置する",
            gate: Gate::AllTools(&["windowsAgy", "privateSkills"]),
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
                    Outcome::new(Kind::Failed, "agy-skills のコピーの記録が壊れている").note(e),
                ];
            }
        };
        let gemini_config = home.join(".gemini").join("config");
        let src = Source {
            root: clone.clone(),
            prev,
            foreign_suffix: None,
            kinds: &KINDS,
            skip_skills,
            select: None,
            origin: "clone",
            absorb: "agent-skills-private",
            step: "agy-skills",
        };
        let mut w = Linker::new(src, gemini_config.clone(), mode, records);
        skill_deploy::sync_skills(
            ctx,
            &mut w,
            Agent::Agy,
            Visibility::Private,
            &clone,
            &gemini_config.join("skills"),
        );
        let kept_rules = sync_rules(ctx, &mut w, &clone, &gemini_config);
        prune_converted_rules(ctx, &mut w, &gemini_config, &kept_rules);
        w.run(ctx);
        let state = sync_clone_state_file(ctx, &mut w, &home);
        let mut out = w.finish(ctx, &record_path, state);
        if let Ok(size) = agy::list_size(&gemini_config.join("skills")) {
            ctx.say(size.summary());
            if let (Some(note), Some(first)) = (size.warning(), out.first_mut()) {
                first.notes.push(note);
            }
        }
        out
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        skip_if_all_ok_with_record(force, check_outcomes, &ctx.state_dir.join(RECORD_FILE))
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["agy-files"]
    }
}

/// 記録にある変換済みルール (`~/.gemini/config/rules/<name>`) のうち、今回対象外・消滅したものを掃除する。
fn prune_converted_rules(
    ctx: &mut Ctx,
    w: &mut Linker,
    gemini_config: &Path,
    kept_rules: &HashSet<PathBuf>,
) {
    let dest_dir = gemini_config.join("rules");
    if is_link(&dest_dir) {
        return;
    }
    let mut keys = w.records.keys();
    keys.sort();
    for key in keys {
        let dest = PathBuf::from(&key);
        let Ok(rel) = dest.strip_prefix(&dest_dir) else {
            continue;
        };
        if rel.components().count() != 1 || kept_rules.contains(&dest) {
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

/// `clone/rules/*.md` (README.md 除外) を `agy` 向けに条件ブロック展開してから Antigravity 形式へ変換し配置する。
fn sync_rules(
    ctx: &mut Ctx,
    w: &mut Linker,
    clone: &Path,
    gemini_config: &Path,
) -> HashSet<PathBuf> {
    let mut kept = HashSet::new();
    let dest_dir = gemini_config.join("rules");
    if is_link(&dest_dir) {
        w.skip(
            ctx,
            "rules (~/.gemini/config/rules がリンク。手でつないだ場所なので、この種類には触らない)"
                .to_string(),
        );
        return kept;
    }
    let src_dir = clone.join("rules");
    let Ok(entries) = std::fs::read_dir(&src_dir) else {
        return kept;
    };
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
        let stem = name.strip_suffix(".md").unwrap_or(&name);
        let label = format!("rules/{name}");
        let opts = RenderOptions {
            host: Some(agent_render::host_of(&ctx.host)),
            visibility: Some(Visibility::Private),
            // @include は rules/ の中だけを読む (上の dir の SKILL.md で root を広げない)
            include_root: Some(&src_dir),
            ..RenderOptions::new(Agent::Agy)
        };
        match agent_render::render_file(&src, &opts) {
            Ok(rendered) if rendered.is_empty() => {}
            Ok(rendered) => {
                let converted = convert_rule_to_agy(&rendered, stem);
                let dest = dest_dir.join(&name);
                w.copy_bytes(ctx, converted.as_bytes(), &dest, &label);
                kept.insert(dest);
            }
            Err(e) => {
                w.fail(ctx, format!("{label} の展開に失敗 ({e})"));
                // 描けなかっただけなので、前に配ったものは残す
                kept.insert(dest_dir.join(&name));
            }
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - rule の Antigravity の形への変換そのものは pjp-render の rule の試験が見る (ここは配る手順)
    //! - skills は実体展開 (@SKILL_DIR@・条件ブロック展開)、rules は条件ブロック展開後に変換コピーされ、
    //!   README.md・pjp-t3-hub・!devTracker 時の pjp-dev-tracker・claude 専用 skill は入らない
    //! - 上流から消えた skill・変換済みルールが掃除され、ユーザー手動の外部ルールは残る
    //! - 入口を配る pack の skill は一覧から外れ、入口の中に一覧に戻すための SKILL.md が置かれる。一覧の大きさを出し、上限に近ければ ※ で知らせる

    use super::*;
    use crate::host::{Groups, parse};
    use crate::link::is_link;
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir, fake_mklink};

    #[test]
    fn deploys_skills_converts_rules_and_prunes() {
        let t = TempDir::new("agy-skills");
        t.write("g/dotfiles/win/claude-code/skip-skills.txt", "# skip\n");
        t.write(
            "g/claude-skills/skills/pjp-sample/SKILL.md",
            "---\nname: pjp-sample\ndescription: s\n---\n\n<!-- @agent: agy -->\nAGY\n<!-- @end -->\n@SKILL_DIR@/scripts/a.sh\n",
        );
        t.write(
            "g/claude-skills/skills/pjp-claude-only/SKILL.md",
            "---\nname: pjp-claude-only\ndescription: c\nmetadata:\n  pjp-targets: claude\n---\n",
        );
        t.write(
            "g/claude-skills/skills/pjp-t3-hub/SKILL.md",
            "---\nname: pjp-t3-hub\ndescription: t3\n---\n",
        );
        t.write(
            "g/claude-skills/skills/pjp-dev-tracker/SKILL.md",
            "---\nname: pjp-dev-tracker\ndescription: dt\n---\n",
        );
        t.write("g/claude-skills/skills/README.md", "r\n");
        t.write(
            "g/claude-skills/rules/pjp-rust.md",
            "---\npaths:\n  - \"**/*.rs\"\n---\n# Rust\n\n<!-- @agent: agy -->\nAGY_RULE\n<!-- @else -->\nOTHER_RULE\n<!-- @end -->\n",
        );
        t.write("g/claude-skills/rules/README.md", "r\n");
        t.write("home/.gemini/config/rules/user.md", "keep\n");

        let run = |mode: Mode, host: &str| {
            let sys = FakeSys::new(|c| fake_mklink(c).expect("mklink のみ"));
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: t.path().join("g/dotfiles"),
                    roots: Roots::from_home(&t.path().join("home")),
                    state_dir: t.path().join("state"),
                    host: parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
                    sys: &sys,
                    out: &mut out,
                };
                AgySkills.run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        };

        let topic = |name: &str, description: &str| {
            t.write(
                &format!("g/claude-skills/skills/{name}/SKILL.md"),
                &format!("---\nname: {name}\ndescription: {description}\nmetadata:\n  pjp-pack: notion video\n---\n"),
            );
        };
        topic("pjp-topic", "topic");
        t.write(
            "g/claude-skills/skills/pjp-pack-notion/SKILL.md",
            "---\nname: pjp-pack-notion\ndescription: n\nmetadata:\n  pjp-targets: claude agy\n---\n",
        );
        t.write(
            "g/claude-skills/skills/pjp-pack-video/SKILL.md",
            "---\nname: pjp-pack-video\ndescription: l\nmetadata:\n  pjp-targets: claude\n---\n",
        );

        let host = "[tools]\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n";
        let (o, out) = run(Mode::Apply { force: false }, host);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");

        let cfg = t.path().join("home/.gemini/config");
        assert!(!is_link(&cfg.join("skills/pjp-sample")));
        let md = std::fs::read_to_string(cfg.join("skills/pjp-sample/SKILL.md")).unwrap();
        assert!(md.contains("AGY"));
        assert!(!md.contains("@SKILL_DIR@"));
        assert!(!cfg.join("skills/pjp-claude-only").exists());
        assert!(!cfg.join("skills/pjp-t3-hub").exists());
        assert!(!cfg.join("skills/pjp-dev-tracker").exists());
        let rust = std::fs::read_to_string(cfg.join("rules/pjp-rust.md")).unwrap();
        assert!(rust.contains("trigger: glob\nglobs: \"**/*.rs\""));
        assert!(rust.contains("AGY_RULE") && !rust.contains("OTHER_RULE"));
        assert!(!cfg.join("rules/README.md").exists());

        let hidden = |name: &str| {
            std::fs::read_to_string(cfg.join("skills").join(name).join("SKILL.md"))
                .unwrap()
                .contains("\ndisable-model-invocation: true # ")
        };
        let listed = cfg.join("skills/pjp-pack-notion/.agents/skills/pjp-topic/SKILL.md");
        assert!(hidden("pjp-topic") && listed.is_file());
        assert!(!hidden("pjp-sample") && !hidden("pjp-pack-notion"));
        assert!(!cfg.join("skills/pjp-pack-video").exists());
        assert!(out.contains("agy の skill の一覧: 2 本"), "{out}");
        assert!(o[0].notes.iter().all(|n| !n.contains("上限")), "{o:?}");

        // 入口が agy の対象から外れると、話題ごとの skill は一覧に戻る。説明が長ければ、上限に近いと知らせる
        topic("pjp-topic", &"字".repeat(16_000));
        t.write(
            "g/claude-skills/skills/pjp-pack-notion/SKILL.md",
            "---\nname: pjp-pack-notion\ndescription: n\nmetadata:\n  pjp-targets: claude\n---\n",
        );
        let (o, out) = run(Mode::Apply { force: false }, host);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(!hidden("pjp-topic") && !cfg.join("skills/pjp-pack-notion").exists());
        assert!(
            o[0].notes.iter().any(|n| n.contains("上限 20000 に近い")),
            "{o:?}"
        );

        // 描けないルールは失敗にして、前に配ったものを残す
        t.write(
            "g/claude-skills/rules/pjp-rust.md",
            "<!-- @host: unknownCondition -->\nx\n<!-- @end -->\n",
        );
        let (o, out) = run(Mode::Apply { force: false }, host);
        assert_eq!(o[0].kind, Kind::Failed, "{o:?}\n{out}");
        assert_eq!(
            std::fs::read_to_string(cfg.join("rules/pjp-rust.md")).unwrap(),
            rust
        );

        std::fs::remove_dir_all(t.path().join("g/claude-skills/skills/pjp-sample")).unwrap();
        std::fs::remove_file(t.path().join("g/claude-skills/rules/pjp-rust.md")).unwrap();
        let (o, out) = run(Mode::Apply { force: false }, host);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(!cfg.join("skills/pjp-sample").exists());
        assert!(!cfg.join("rules/pjp-rust.md").exists());
        assert_eq!(
            std::fs::read_to_string(cfg.join("rules/user.md")).unwrap(),
            "keep\n"
        );
    }
}
