//! skill の `SKILL.md` の frontmatter: `metadata.pjp-targets` (対象のエージェント)・`metadata.pjp-pack` (話題の pack)・
//! `metadata.pjp-public-export` (public な写しを作る印) を読み、export-public の写しから印の行を外す。
//!
//! metadata の欄は「`metadata:`」の下に字下げした「`<key>: <値>`」の 1 行の形だけを読む (yq の無いマシンでも同じに読む。形は
//! `nix/scripts/check-claude-frontmatter.sh` が yq で確かめる)。

use crate::agent::Agent;

/// frontmatter の中の行の範囲 (`lines` の index。1 行目の `---` の次から、閉じの `---` の前まで)。閉じの `---` が無ければ None。
pub(crate) fn block(lines: &[&str]) -> Option<(usize, usize)> {
    let first = lines.first()?;
    if first.trim_end_matches([' ', '\t']) != "---" {
        return None;
    }
    let end = lines
        .iter()
        .skip(1)
        .position(|l| l.trim_end_matches([' ', '\t']) == "---")?
        + 1;
    Some((1, end))
}

/// `description` の字 (render した後の文書から読む。続きの行は空白 1 つでつなぎ、block scalar の見出しと、囲む引用符を外す)。無ければ空。
pub(crate) fn description(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let Some((start, end)) = block(&lines) else {
        return String::new();
    };
    let mut parts: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in &lines[start..end] {
        if let Some(rest) = line.strip_prefix("description:") {
            inside = true;
            let rest = rest.trim();
            parts.extend((!rest.starts_with(['>', '|'])).then_some(rest));
        } else if inside && !line.is_empty() && !line.starts_with([' ', '\t']) {
            break;
        } else if inside {
            parts.push(line.trim());
        }
    }
    parts.retain(|p| !p.is_empty());
    let joined = parts.join(" ");
    ['"', '\'']
        .iter()
        .find_map(|q| joined.strip_prefix(*q)?.strip_suffix(*q))
        .unwrap_or(&joined)
        .to_string()
}

/// metadata の `key` の 1 行の値 (末尾のコメントを除き、前後の空白を除いた字。引用符は残す) と、その行の番号 (1 から)。
fn metadata_raw(skill_md: &str, key: &str) -> Option<(usize, String)> {
    let normalized = skill_md.replace("\r\n", "\n");
    let mut lines = normalized.lines();
    let first = lines.next()?;
    if first.trim_end_matches([' ', '\t']) != "---" {
        return None;
    }
    let prefix = format!("{key}:");
    let mut in_meta = false;
    let mut depth: Option<usize> = None;
    for (idx, line) in lines.enumerate() {
        let line_no = idx + 2;
        if line.trim_end_matches([' ', '\t']) == "---" {
            break;
        }
        if let Some(c) = line.chars().next()
            && c != ' '
            && c != '\t'
            && c != '#'
        {
            in_meta = is_metadata_line(line);
            depth = None;
            continue;
        }
        if !in_meta {
            continue;
        }
        let trimmed = line.trim_matches([' ', '\t']);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line
            .bytes()
            .take_while(|&b| b == b' ' || b == b'\t')
            .count();
        let d = *depth.get_or_insert(indent);
        if indent != d {
            continue;
        }
        let Some(val_raw) = line[indent..].strip_prefix(prefix.as_str()) else {
            continue;
        };
        let mut val = val_raw.trim_start_matches([' ', '\t']);
        if let Some(pos) = val.find(" #").or_else(|| val.find("\t#")) {
            val = &val[..pos];
        }
        return Some((line_no, val.trim_end_matches([' ', '\t']).to_string()));
    }
    None
}

/// `metadata:` の行 (値が空か、コメントだけ) か。
fn is_metadata_line(line: &str) -> bool {
    line.strip_prefix("metadata:").is_some_and(|rest| {
        let t = rest.trim_start_matches([' ', '\t']);
        t.is_empty() || t.starts_with('#')
    })
}

fn unquote(val: &str) -> &str {
    if val.len() >= 2
        && ((val.starts_with('"') && val.ends_with('"'))
            || (val.starts_with('\'') && val.ends_with('\'')))
    {
        &val[1..val.len() - 1]
    } else {
        val
    }
}

/// `metadata.pjp-targets` を読む。省けば全 3 エージェント ([`Agent::ALL`])。空・知らない名前・重複は誤り。
pub fn skill_targets(skill_md: &str) -> Result<Vec<Agent>, String> {
    let Some((line_no, raw)) = metadata_raw(skill_md, "pjp-targets") else {
        return Ok(Agent::ALL.to_vec());
    };
    let mut out = Vec::new();
    for tok in unquote(&raw).split([' ', '\t']).filter(|t| !t.is_empty()) {
        let Some(agent) = Agent::parse(tok) else {
            return Err(format!(
                "{line_no} 行目: metadata.pjp-targets に未知のエージェント名 '{tok}' があります"
            ));
        };
        if out.contains(&agent) {
            return Err(format!(
                "{line_no} 行目: metadata.pjp-targets に '{tok}' が重複しています"
            ));
        }
        out.push(agent);
    }
    if out.is_empty() {
        return Err(format!("{line_no} 行目: metadata.pjp-targets が空です"));
    }
    Ok(out)
}

/// `skill_md` が `target` 向けに出力対象か。
pub fn skill_supports_target(skill_md: &str, target: Agent) -> Result<bool, String> {
    Ok(skill_targets(skill_md)?.contains(&target))
}

/// frontmatter の一番上の段の `disable-model-invocation:` が真か (Claude Code が自分では呼ばない skill の印)。値は前後の空白・末尾の
/// コメント・引用符を外し、大文字小文字を問わず `true` なら真。frontmatter が無い・閉じていない・鍵が無ければ偽。Nix の評価で読む
/// `nix/lib/skill-targets.nix` の `disablesModelInvocation` と同じ読み方 (どちらも条件ブロックを展開する前の正本を読む)。
pub fn disables_model_invocation(skill_md: &str) -> bool {
    let normalized = skill_md.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let Some((start, end)) = block(&lines) else {
        return false;
    };
    lines[start..end].iter().any(|line| {
        let Some(rest) = line.strip_prefix("disable-model-invocation") else {
            return false;
        };
        let Some(val) = rest.trim_start_matches([' ', '\t']).strip_prefix(':') else {
            return false;
        };
        let mut val = val.trim_start_matches([' ', '\t']);
        if let Some(pos) = val.find(" #").or_else(|| val.find("\t#")) {
            val = &val[..pos];
        }
        unquote(val.trim_end_matches([' ', '\t'])).eq_ignore_ascii_case("true")
    })
}

/// `metadata.pjp-public-export` を読む (private な正本から public な写しを作る skill の印)。省けば false。値は引用符で囲まない
/// `true` か `false` だけで、ほかは誤り。
pub fn public_export(skill_md: &str) -> Result<bool, String> {
    let Some((line_no, raw)) = metadata_raw(skill_md, "pjp-public-export") else {
        return Ok(false);
    };
    match raw.as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!(
            "{line_no} 行目: metadata.pjp-public-export は true か false を引用符で囲まずに書きます ('{other}')"
        )),
    }
}

/// `metadata.pjp-pack` の pack の名前 (書いた順)。省けば空。名前の形と入口の有る無しは見ない (`pjp pack check` が見る)。
pub fn packs(skill_md: &str) -> Vec<String> {
    metadata_raw(skill_md, "pjp-pack")
        .map(|(_, raw)| raw.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

/// export-public の写しの frontmatter から `pjp-public-export:` の行を外す。`metadata:` の下に他のキーが残らなければ `metadata:` の
/// 行 (と下の空行・コメントの行) も外す。frontmatter が無い・閉じていなければ、そのまま返す。
pub(crate) fn strip_public_export(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let Some((start, end)) = block(&lines) else {
        return text.to_string();
    };
    let mut drop = vec![false; lines.len()];
    let mut i = start;
    while i < end {
        if !is_metadata_line(lines[i]) {
            i += 1;
            continue;
        }
        // metadata: の下の行 (次の字下げしていない行か、frontmatter の終わりまで)
        let meta = i;
        let mut j = i + 1;
        while j < end && (lines[j].is_empty() || lines[j].starts_with([' ', '\t'])) {
            j += 1;
        }
        let children = (meta + 1)..j;
        let mut depth: Option<usize> = None;
        for k in children.clone() {
            let trimmed = lines[k].trim_matches([' ', '\t']);
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let indent = lines[k]
                .bytes()
                .take_while(|&b| b == b' ' || b == b'\t')
                .count();
            if *depth.get_or_insert(indent) == indent
                && lines[k][indent..].starts_with("pjp-public-export:")
            {
                drop[k] = true;
            }
        }
        let others = children.clone().any(|k| {
            let trimmed = lines[k].trim_matches([' ', '\t']);
            !drop[k] && !trimmed.is_empty() && !trimmed.starts_with('#')
        });
        if !others && children.clone().any(|k| drop[k]) {
            drop[meta] = true;
            for k in children {
                drop[k] = true;
            }
        }
        i = j;
    }
    lines
        .iter()
        .zip(drop)
        .filter(|(_, d)| !d)
        .map(|(l, _)| *l)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `metadata.pjp-targets` の省略・単一・複数 (引用符・末尾のコメントも)・誤り (空・未知・重複) が前の 3 実装と同じに読める
    //! - `disable-model-invocation` は frontmatter の一番上の段の行だけを読み、`true` (大文字小文字・引用符・末尾のコメントを問わない)
    //!   なら真。字下げした行・本文・frontmatter の無いファイル・ほかの値は偽
    //! - `metadata.pjp-public-export` は省けば false、`true`・`false` を読み、引用符つき・ほかの値は誤り。metadata の外・別の段の
    //!   同じ名前は読まない
    //! - `metadata.pjp-pack` は書いた順の名前。省けば空
    //! - 印の行を外すと、metadata に他のキーがあれば `metadata:` は残り、無ければ `metadata:` の行ごと外れる。本文の同じ字は触らない

    use super::*;

    #[test]
    fn reads_disable_model_invocation() {
        for md in [
            "---\nname: x\ndisable-model-invocation: true\n---\n",
            "---\ndisable-model-invocation: True # 手で呼ぶ\n---\n",
            "---\r\ndisable-model-invocation : \"true\"\r\n---\r\n",
            "---\ndisable-model-invocation:\t'TRUE'\n---\n",
        ] {
            assert!(disables_model_invocation(md), "{md:?}");
        }
        for md in [
            "---\nname: x\n---\n",
            "---\ndisable-model-invocation: false\n---\n",
            "---\nmetadata:\n  disable-model-invocation: true\n---\n",
            "---\nname: x\n---\ndisable-model-invocation: true\n",
            "disable-model-invocation: true\n",
            "---\ndisable-model-invocation: true\n",
            "---\ndisable-model-invocation-x: true\n---\n",
        ] {
            assert!(!disables_model_invocation(md), "{md:?}");
        }
    }

    #[test]
    fn parses_skill_targets() {
        assert_eq!(
            skill_targets("---\nname: pjp-a\ndescription: x\n---\nbody\n").unwrap(),
            vec![Agent::Claude, Agent::Agy, Agent::Codex]
        );
        assert_eq!(
            skill_targets(
                "---\nname: pjp-pack-hc\ndescription: x\nmetadata:\n  pjp-targets: claude\n---\n"
            )
            .unwrap(),
            vec![Agent::Claude]
        );
        assert_eq!(
            skill_targets("---\nname: pjp-b\ndescription: x\nmetadata:\n  pjp-pack: lang\n  pjp-targets: \"claude agy\" # comment\n---\n").unwrap(),
            vec![Agent::Claude, Agent::Agy]
        );
        assert_eq!(
            skill_targets("no frontmatter\nmetadata:\n  pjp-targets: claude\n").unwrap(),
            Agent::ALL.to_vec()
        );
        for bad in [
            "---\nname: x\nmetadata:\n  pjp-targets: \n---\n",
            "---\nname: x\nmetadata:\n  pjp-targets: foo\n---\n",
            "---\nname: x\nmetadata:\n  pjp-targets: claude claude\n---\n",
        ] {
            assert!(skill_targets(bad).is_err(), "誤りになるべき: {bad:?}");
        }
    }

    #[test]
    fn reads_public_export_flag() {
        assert!(!public_export("---\nname: x\n---\n").unwrap());
        assert!(
            public_export("---\nname: x\nmetadata:\n  pjp-public-export: true\n---\n").unwrap()
        );
        assert!(public_export("---\nname: x\nmetadata: # m\n  pjp-pack: lang\n  pjp-public-export: true # 両持ち\n---\n").unwrap());
        assert!(
            !public_export("---\nname: x\nmetadata:\n  pjp-public-export: false\n---\n").unwrap()
        );
        // metadata の外・別の段は読まない
        assert!(!public_export("---\npjp-public-export: true\n---\n").unwrap());
        assert!(
            !public_export("---\nmetadata:\n  a:\n    pjp-public-export: true\n  b: c\n---\n")
                .unwrap()
        );
        assert!(
            !public_export("---\nname: x\n---\nmetadata:\n  pjp-public-export: true\n").unwrap()
        );
        for bad in ["\"true\"", "yes", "True", ""] {
            let doc = format!("---\nmetadata:\n  pjp-public-export: {bad}\n---\n");
            assert!(public_export(&doc).is_err(), "誤りになるべき: {bad:?}");
        }
    }

    #[test]
    fn reads_packs() {
        let md = "---\nname: x\nmetadata:\n  pjp-pack: repo hc # 話題\n---\n";
        assert_eq!(packs(md), ["repo", "hc"]);
        assert!(packs("---\nname: x\n---\nmetadata:\n  pjp-pack: repo\n").is_empty());
    }

    #[test]
    fn strips_the_export_flag() {
        assert_eq!(
            strip_public_export(
                "---\nname: x\nmetadata:\n  pjp-pack: lang\n  pjp-public-export: true\n---\nmetadata:\n  pjp-public-export: true\n"
            ),
            "---\nname: x\nmetadata:\n  pjp-pack: lang\n---\nmetadata:\n  pjp-public-export: true\n"
        );
        assert_eq!(
            strip_public_export(
                "---\nname: x\nmetadata:\n  pjp-public-export: true\n\ndescription: y\n---\nbody\n"
            ),
            "---\nname: x\ndescription: y\n---\nbody\n"
        );
        assert_eq!(
            strip_public_export(
                "---\nname: x\nmetadata: # 印\n  # 両持ち\n  pjp-public-export: true\n---\n"
            ),
            "---\nname: x\n---\n"
        );
        // 印が無ければ変えない
        let same = "---\nname: x\nmetadata:\n  pjp-pack: lang\n---\n";
        assert_eq!(strip_public_export(same), same);
        assert_eq!(strip_public_export("no frontmatter\n"), "no frontmatter\n");
    }
}
