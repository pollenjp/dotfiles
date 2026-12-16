//! agy-skills (order 50): `agent-skills-private` (旧 `claude-skills`) の `skills/` を `agy` 向けに展開して
//! `%USERPROFILE%\.gemini\config\skills\` へ実体出力し、`rules/*.md` を条件ブロック展開したうえで
//! Antigravity 形式 (`trigger: glob` / `trigger: always_on`) へ変換して `%USERPROFILE%\.gemini\config\rules\` へ配置する。
//! Linux の `nix/scripts/bootstrap-agy-skills.sh` に当たる。

use super::agy_files::disabled_skills;
use super::claude_skills::{clone_dir, read_prev_clone, sync_clone_state_file};
use super::linker::{Linker, Source};
use super::skill_deploy;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::agent_render::{self, Agent};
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

/// YAML のスカラー文字列から前後の空白と外側のクォートを取り除く。
fn unquote_yaml_scalar(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

/// `rules/<stem>.md` (条件ブロック展開後) を Antigravity 形式の frontmatter 付き Markdown へ変換する。
pub fn convert_rule_to_agy(raw: &str, stem: &str) -> String {
    let normalized = raw.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();

    let mut has_fm = false;
    let mut in_fm = false;
    let mut fm_closed = false;
    let mut in_paths = false;
    let mut paths: Vec<String> = Vec::new();
    let mut desc = String::new();
    let mut existing_trigger = String::new();
    let mut existing_globs = String::new();
    let mut body_lines: Vec<&str> = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if idx == 0 && *line == "---" {
            has_fm = true;
            in_fm = true;
            continue;
        }
        if in_fm {
            if *line == "---" {
                in_fm = false;
                in_paths = false;
                fm_closed = true;
                continue;
            }
            if in_paths {
                let trimmed = line.trim_start();
                if let Some(rest) = trimmed.strip_prefix('-')
                    && (rest.is_empty() || rest.starts_with(char::is_whitespace))
                {
                    let val = unquote_yaml_scalar(rest);
                    if !val.is_empty() {
                        paths.push(val);
                    }
                    continue;
                } else if trimmed.is_empty() {
                    continue;
                } else {
                    in_paths = false;
                }
            }
            if let Some(rest) = line.strip_prefix("paths:") {
                let val = rest.trim();
                if val.is_empty() {
                    in_paths = true;
                } else if val.starts_with('[') && val.ends_with(']') {
                    for part in val[1..val.len() - 1].split(',') {
                        let item = unquote_yaml_scalar(part);
                        if !item.is_empty() {
                            paths.push(item);
                        }
                    }
                } else {
                    let item = unquote_yaml_scalar(val);
                    if !item.is_empty() {
                        paths.push(item);
                    }
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("description:") {
                desc = unquote_yaml_scalar(rest);
                continue;
            }
            if let Some(rest) = line.strip_prefix("trigger:") {
                existing_trigger = unquote_yaml_scalar(rest);
                continue;
            }
            if let Some(rest) = line.strip_prefix("globs:") {
                existing_globs = unquote_yaml_scalar(rest);
                continue;
            }
            continue;
        }
        body_lines.push(*line);
    }

    if has_fm && !fm_closed {
        paths.clear();
        desc.clear();
        existing_trigger.clear();
        existing_globs.clear();
        body_lines = lines;
    }

    if desc.is_empty() {
        desc = body_lines
            .iter()
            .find_map(|l| l.strip_prefix("# ").map(|h| h.trim().to_string()))
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| stem.to_string());
    }

    let q = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""));

    let mut out = String::from("---\n");
    if !paths.is_empty() {
        let globs = paths.join(", ");
        out.push_str("trigger: glob\n");
        out.push_str(&format!("globs: {}\n", q(&globs)));
        out.push_str(&format!("description: {}\n", q(&desc)));
    } else if !existing_trigger.is_empty() {
        out.push_str(&format!("trigger: {existing_trigger}\n"));
        if !existing_globs.is_empty() {
            out.push_str(&format!("globs: {}\n", q(&existing_globs)));
        }
        out.push_str(&format!("description: {}\n", q(&desc)));
    } else {
        out.push_str("trigger: always_on\n");
        out.push_str(&format!("description: {}\n", q(&desc)));
    }
    out.push_str("---\n");
    for line in body_lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}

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
            &clone,
            &gemini_config.join("skills"),
        );
        let kept_rules = sync_rules(ctx, &mut w, &clone, &gemini_config);
        prune_converted_rules(ctx, &mut w, &gemini_config, &kept_rules);
        w.run(ctx);
        let state = sync_clone_state_file(ctx, &mut w, &home);
        w.finish(ctx, &record_path, state)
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
        match std::fs::read_to_string(&src) {
            Ok(raw) => match agent_render::render_markdown(
                &raw,
                Agent::Agy,
                None,
                Some(agent_render::Host::of(&ctx.host)),
            ) {
                Ok(rendered) if rendered.is_empty() => {}
                Ok(rendered) => {
                    let converted = convert_rule_to_agy(&rendered, stem);
                    let dest = dest_dir.join(&name);
                    w.copy_bytes(ctx, converted.as_bytes(), &dest, &label);
                    kept.insert(dest);
                }
                Err(e) => w.fail(ctx, format!("{label} の展開に失敗 ({e})")),
            },
            Err(e) => w.fail(ctx, format!("{label} の変換元が読めない ({e})")),
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - paths: (ブロック配列・インライン配列) が trigger: glob + 二重引用符囲み globs: + description: に変換され、
    //!   paths: 無しのルールは trigger: always_on に変換される
    //! - skills は実体展開 (@SKILL_DIR@・条件ブロック展開)、rules は条件ブロック展開後に変換コピーされ、
    //!   README.md・pjp-t3-hub・!devTracker 時の pjp-dev-tracker・claude 専用 skill は入らない
    //! - 上流から消えた skill・変換済みルールが掃除され、ユーザー手動の外部ルールは残る

    use super::*;
    use crate::host::{Groups, parse};
    use crate::link::is_link;
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir, fake_mklink};

    #[test]
    fn converts_rules_to_antigravity_format() {
        let block =
            "---\npaths:\n  - \"**/*.rs\"\n  - \"**/Cargo.toml\"\n---\n# Rust の作業\n\n- 本文\n";
        assert_eq!(
            convert_rule_to_agy(block, "pjp-rust"),
            "---\ntrigger: glob\nglobs: \"**/*.rs, **/Cargo.toml\"\ndescription: \"Rust の作業\"\n---\n# Rust の作業\n\n- 本文\n"
        );

        let inline = "---\npaths: [\"*.sh\", \"scripts/**/*.bash\"]\ndescription: \"シェル規約\"\n---\n# シェル\n";
        assert_eq!(
            convert_rule_to_agy(inline, "pjp-shell"),
            "---\ntrigger: glob\nglobs: \"*.sh, scripts/**/*.bash\"\ndescription: \"シェル規約\"\n---\n# シェル\n"
        );

        let always = "# 常時ルール\n\n- いつでも\n";
        assert_eq!(
            convert_rule_to_agy(always, "pjp-always"),
            "---\ntrigger: always_on\ndescription: \"常時ルール\"\n---\n# 常時ルール\n\n- いつでも\n"
        );
    }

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
