//! rule (`rules/<stem>.md`) を render する。agy 向けは、render の後に Antigravity の形の frontmatter (`trigger: glob`・
//! `trigger: always_on`) へ変える。

use std::path::Path;

use crate::agent::Agent;
use crate::json;
use crate::render::{RenderOptions, render_file};

/// rule を `opts.agent` 向けに render する。claude は render だけ、agy は render した後に [`convert_rule_to_agy`]。codex は誤り
/// (Codex CLI は rule を読まない)。`stem` を省けばファイル名から `.md` を除いたもの。`@include` の root は `opts.include_root` か、
/// rule のファイルの dir (rule は skill の dir の外に置くので、上の `SKILL.md` をたどらない)。
pub fn render_rule(
    path: &Path,
    stem: Option<&str>,
    opts: &RenderOptions,
) -> Result<String, String> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let opts = &RenderOptions {
        include_root: Some(opts.include_root.unwrap_or(dir)),
        ..*opts
    };
    match opts.agent {
        Agent::Claude => render_file(path, opts),
        Agent::Agy => {
            let rendered = render_file(path, opts)?;
            let stem = match stem {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            };
            Ok(convert_rule_to_agy(&rendered, &stem))
        }
        Agent::Codex => Err(format!(
            "render-rule の --agent は claude か agy です: {}",
            opts.agent
        )),
    }
}

/// YAML の 1 行の値から前後の空白と外側の引用符を除く。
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

/// render した rule を Antigravity の形の frontmatter の Markdown へ変える。
///
/// - `paths:` (列・`[…]`・1 つの値) があれば `trigger: glob` と、`, ` でつないだ `globs:`
/// - `paths:` が無く `trigger:` があれば、その `trigger:` (と `globs:`)
/// - どちらも無ければ `trigger: always_on`
/// - `description:` は frontmatter の値か、本文の最初の `# ` の見出しか、`stem`。値は JSON の文字列の形で書く
/// - frontmatter が閉じていなければ、全部を本文として扱う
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
        body_lines.push(line);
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

    let mut out = String::from("---\n");
    if !paths.is_empty() {
        let globs = paths.join(", ");
        out.push_str("trigger: glob\n");
        out.push_str(&format!("globs: {}\n", json::quote(&globs)));
        out.push_str(&format!("description: {}\n", json::quote(&desc)));
    } else if !existing_trigger.is_empty() {
        out.push_str(&format!("trigger: {existing_trigger}\n"));
        if !existing_globs.is_empty() {
            out.push_str(&format!("globs: {}\n", json::quote(&existing_globs)));
        }
        out.push_str(&format!("description: {}\n", json::quote(&desc)));
    } else {
        out.push_str("trigger: always_on\n");
        out.push_str(&format!("description: {}\n", json::quote(&desc)));
    }
    out.push_str("---\n");
    for line in body_lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - paths: (列・`[…]`) が trigger: glob + 二重引用符の globs: + description: に変わり、paths: の無い rule は trigger: always_on に、
    //!   trigger: のある rule はその trigger: のままになる。description: は frontmatter・最初の見出し・stem の順
    //! - render-rule は claude では条件ブロックの展開だけ、agy では展開してから変える。codex は誤り
    //! - render-rule の `@include` は、root を渡さなければ rule の dir の中だけを読む (上の dir の `SKILL.md` で広げない)

    use super::*;
    use crate::host::Host;
    use crate::testutil::TempDir;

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
        let manual = "---\ntrigger: manual\nglobs: x\n---\nbody\n";
        assert_eq!(
            convert_rule_to_agy(manual, "pjp-m"),
            "---\ntrigger: manual\nglobs: \"x\"\ndescription: \"pjp-m\"\n---\nbody\n"
        );
    }

    #[test]
    fn renders_rules_per_agent() {
        let t = TempDir::new("rule");
        let f = t.write(
            "rules/pjp-rust.md",
            "---\npaths:\n  - \"**/*.rs\"\n---\n# Rust\n\n<!-- @agent: agy -->\nAGY_RULE\n<!-- @else -->\nOTHER_RULE\n<!-- @end -->\n<!-- @host: onePassword -->\nOP\n<!-- @end -->\n",
        );
        let opts = |agent| RenderOptions {
            host: Some(Host::FALLBACK),
            ..RenderOptions::new(agent)
        };
        assert_eq!(
            render_rule(&f, None, &opts(Agent::Claude)).unwrap(),
            "---\npaths:\n  - \"**/*.rs\"\n---\n# Rust\n\nOTHER_RULE\nOP\n"
        );
        assert_eq!(
            render_rule(&f, None, &opts(Agent::Agy)).unwrap(),
            "---\ntrigger: glob\nglobs: \"**/*.rs\"\ndescription: \"Rust\"\n---\n# Rust\n\nAGY_RULE\nOP\n"
        );
        assert!(render_rule(&f, None, &opts(Agent::Codex)).is_err());
    }

    #[test]
    fn keeps_rule_includes_inside_the_rule_dir() {
        let t = TempDir::new("rule-root");
        // 上の dir の SKILL.md (repo の外の skill) と、その隣の秘密
        t.write("SKILL.md", "unrelated\n");
        t.write("secret.md", "secret\n");
        t.write("clone/rules/_part.md", "PART\n");
        let ok = t.write("clone/rules/ok.md", "<!-- @include: _part.md -->\n");
        let up = t.write("clone/rules/up.md", "<!-- @include: ../../secret.md -->\n");
        let opts = RenderOptions::new(Agent::Claude);
        assert_eq!(render_rule(&ok, None, &opts).unwrap(), "PART\n");
        let e = render_rule(&up, None, &opts).unwrap_err();
        assert!(e.contains("include-root"), "{e}");
        // root を渡せば、その中は読める
        let wide = RenderOptions {
            include_root: Some(t.path()),
            ..opts
        };
        assert_eq!(render_rule(&up, None, &wide).unwrap(), "secret\n");
    }
}
