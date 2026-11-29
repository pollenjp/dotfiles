//! agy-skills (order 50): `claude-skills` の `skills/` を `%USERPROFILE%\.gemini\config\skills\` へ junction でつなぎ、
//! `rules/*.md` を Antigravity 形式 (`trigger: glob` + クォート付き `globs:` + `description:`、または `trigger: always_on`) へ変換して
//! `%USERPROFILE%\.gemini\config\rules\` へ配置する。Linux の `nix/scripts/bootstrap-agy-skills.sh` に当たる。
//!
//! 無効 skill (`win/claude-code/skip-skills.txt`・`pjp-t3-hub`・`!devTracker` 時の `pjp-dev-tracker`) は張らず、以前張った管理対象リンクは掃除する。
//! 上流から消えた skill・ルールも `Linker` の管理記録 (`%LOCALAPPDATA%\dotfiles\state\agy-skills.deployed.json`) で安全に掃除し、
//! ユーザー手動の外部 skill・外部ルールには一切触らない。

use super::agy_files::disabled_skills;
use super::claude_skills::clone_dir;
use super::linker::{Linker, Source};
use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::link::{is_link, same_path};
use crate::record::Records;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// `Linker` に任せる種類 (ディレクトリを junction でつなぐ `skills` のみ。`rules` は変換して `copy_bytes` で書く)
pub const KINDS: [&str; 1] = ["skills"];
/// コピーの記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "agy-skills.deployed.json";
/// 最後に使った clone の場所の控え (ホームからの相対)
pub const STATE_FILE_REL: &str = ".local/state/dotfiles/agy-skills-dir";

/// 控えファイルの 1 行目を読む (BOM・CRLF・前後空白除去)。
fn read_state_line(path: &Path) -> Option<PathBuf> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let line = text.trim_start_matches('\u{feff}').lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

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

/// `claude-skills/rules/<stem>.md` を Antigravity 形式の frontmatter 付き Markdown へ変換する。
///
/// - `paths:` がある場合: `trigger: glob` + 二重引用符囲み `globs: "<p1>, <p2>"` + `description:`
/// - `paths:` が無い場合: 既存の `trigger:` があれば引き継ぎ、無ければ `trigger: always_on` + `description:`
/// - `description:` が元になければ本文の最初の `# ` 見出し、それも無ければ `stem` を使う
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
            title: "claude-skills の skill を ~/.gemini/config/skills/ へ junction し、rules/*.md を Antigravity 形式へ変換して配置する",
            gate: Gate::AllTools(&["windowsAgy", "claudePrivateSkills"]),
            ported: true,
            windows_only: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let clone = clone_dir(ctx);
        if !clone.is_dir() {
            ctx.say(format!(
                "!! claude-skills の clone がありません: {}",
                clone.display()
            ));
            return vec![Outcome::new(
                Kind::Manual,
                format!(
                    "claude-skills の clone が無い ({}) → -Private の bootstrap (Install-Bootstrap.ps1 -Private) が clone する",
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
        let state_file = join_segments(&home, STATE_FILE_REL);
        let prev = read_state_line(&state_file).filter(|p| {
            !same_path(p, &clone)
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("claude-skills"))
        });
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
            absorb: "claude-skills",
            step: "agy-skills",
        };
        let mut w = Linker::new(src, gemini_config.clone(), mode, records);
        sync_rules(ctx, &mut w, &clone, &gemini_config);
        prune_converted_rules(ctx, &mut w, &clone, &gemini_config);
        w.run(ctx);
        let state = sync_state_file(ctx, &mut w, &state_file);
        w.finish(ctx, &record_path, state)
    }
}

/// 記録にある変換済みルール (`~/.gemini/config/rules/<name>`) のうち、上流 `clone/rules/<name>` から消えたものを掃除する。
fn prune_converted_rules(ctx: &mut Ctx, w: &mut Linker, clone: &Path, gemini_config: &Path) {
    let dest_dir = gemini_config.join("rules");
    if is_link(&dest_dir) {
        return;
    }
    let src_dir = clone.join("rules");
    for key in w.records.keys() {
        let dest = PathBuf::from(&key);
        let Ok(rel) = dest.strip_prefix(&dest_dir) else {
            continue;
        };
        if rel.components().count() != 1 {
            continue;
        }
        let name = rel.to_string_lossy().into_owned();
        if name != "README.md" && src_dir.join(&name).is_file() {
            continue;
        }
        let label = format!("rules/{name}");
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
                }
            }
            Err(e) => w.fail(ctx, format!("{label} が読めない ({e})")),
        }
    }
}

/// `claude-skills/rules/*.md` (README.md 除外) を Antigravity 形式へ変換し、`~/.gemini/config/rules/` へ配置する。
fn sync_rules(ctx: &mut Ctx, w: &mut Linker, clone: &Path, gemini_config: &Path) {
    let dest_dir = gemini_config.join("rules");
    if is_link(&dest_dir) {
        w.skip(
            ctx,
            "rules (~/.gemini/config/rules がリンク。手でつないだ場所なので、この種類には触らない)"
                .to_string(),
        );
        return;
    }
    let src_dir = clone.join("rules");
    let Ok(entries) = std::fs::read_dir(&src_dir) else {
        return;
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
            Ok(raw) => {
                let converted = convert_rule_to_agy(&raw, stem);
                w.copy_bytes(ctx, converted.as_bytes(), &dest_dir.join(&name), &label);
            }
            Err(e) => w.fail(ctx, format!("{label} の変換元が読めない ({e})")),
        }
    }
}

/// 控え (`agy-skills-dir`) に clone の場所を書く。
fn sync_state_file(ctx: &mut Ctx, w: &mut Linker, path: &Path) -> Option<Kind> {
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

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - paths: (ブロック配列・インライン配列) が trigger: glob + 二重引用符囲み globs: + description: に変換され、
    //!   paths: 無しのルールは trigger: always_on に変換される
    //! - skills は junction、rules は変換済みコピーとして配置され、README.md・pjp-t3-hub・!devTracker 時の pjp-dev-tracker は張られない
    //! - 上流から消えた skill・変換済みルールが掃除され、ユーザー手動の外部ルールは残る

    use super::*;
    use crate::host::{Groups, parse};
    use crate::link::{is_link, link_target, same_path};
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
    fn links_skills_converts_rules_and_prunes() {
        let t = TempDir::new("agy-skills");
        t.write("g/dotfiles/win/claude-code/skip-skills.txt", "# skip\n");
        t.write("g/claude-skills/skills/pjp-sample/SKILL.md", "s\n");
        t.write("g/claude-skills/skills/pjp-t3-hub/SKILL.md", "t3\n");
        t.write("g/claude-skills/skills/pjp-dev-tracker/SKILL.md", "dt\n");
        t.write("g/claude-skills/skills/README.md", "r\n");
        t.write(
            "g/claude-skills/rules/pjp-rust.md",
            "---\npaths:\n  - \"**/*.rs\"\n---\n# Rust\n",
        );
        t.write("g/claude-skills/rules/README.md", "r\n");
        // ユーザー手動ルール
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

        let host = "[tools]\nwindowsAgy = true\nprivateRepos = true\nclaudePrivateSkills = true\n";
        let (o, out) = run(Mode::Apply { force: false }, host);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");

        let cfg = t.path().join("home/.gemini/config");
        assert!(is_link(&cfg.join("skills/pjp-sample")));
        assert!(same_path(
            &link_target(&cfg.join("skills/pjp-sample")).unwrap(),
            &t.path().join("g/claude-skills/skills/pjp-sample")
        ));
        assert!(!cfg.join("skills/pjp-t3-hub").exists());
        assert!(!cfg.join("skills/pjp-dev-tracker").exists());
        let rust = std::fs::read_to_string(cfg.join("rules/pjp-rust.md")).unwrap();
        assert!(rust.contains("trigger: glob\nglobs: \"**/*.rs\""));
        assert!(!cfg.join("rules/README.md").exists());

        // 上流から消えたら掃除され、ユーザー手動ルールは残る
        std::fs::remove_dir_all(t.path().join("g/claude-skills/skills/pjp-sample")).unwrap();
        std::fs::remove_file(t.path().join("g/claude-skills/rules/pjp-rust.md")).unwrap();
        let (o, out) = run(Mode::Apply { force: false }, host);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(!is_link(&cfg.join("skills/pjp-sample")));
        assert!(!cfg.join("rules/pjp-rust.md").exists());
        assert_eq!(
            std::fs::read_to_string(cfg.join("rules/user.md")).unwrap(),
            "keep\n"
        );
    }
}
