//! `check`: 1 つのファイルを、3 エージェント × ホストの値の全部の組み合わせ × 公開範囲 (private・public) で render し、構文
//! (ブロックの対応・ディレクティブの形)・出る枝の `@include` (先がある・循環しない・root の中・fence を閉じて終わる)・render した後の
//! frontmatter が YAML として読めるかを確かめる。skill の `references/` の下のファイルは frontmatter を持たない (頭の `---` は水平線)
//! ので、YAML としては読まない。

use std::collections::HashSet;
use std::path::Path;

use crate::agent::Agent;
use crate::host::{Host, Visibility};
use crate::render::{RenderOptions, render_file};
use crate::yaml;

/// 確かめて落ちた所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckFailure {
    pub message: String,
    pub agent: Agent,
    pub host: Host,
    pub visibility: Visibility,
}

/// `path` を全部の組み合わせで render して確かめる (最初に落ちた所で止める)。`@SKILL_DIR@` は `/dummy` にする。
pub fn check_file(path: &Path, include_root: Option<&Path>) -> Result<(), CheckFailure> {
    let has_frontmatter = !is_skill_reference(path);
    let mut seen: HashSet<String> = HashSet::new();
    for agent in Agent::ALL {
        for host in Host::combinations() {
            for visibility in Visibility::ALL {
                let opts = RenderOptions {
                    agent,
                    host: Some(host),
                    visibility: Some(visibility),
                    skill_dir: Some("/dummy"),
                    include_root,
                };
                let fail = |message: String| CheckFailure {
                    message,
                    agent,
                    host,
                    visibility,
                };
                let out = render_file(path, &opts).map_err(fail)?;
                if has_frontmatter && out.starts_with("---") && seen.insert(out.clone()) {
                    yaml::check_frontmatter(&out)
                        .map_err(|e| fail(format!("render した後の frontmatter: {e}")))?;
                }
            }
        }
    }
    Ok(())
}

/// `path` が skill の references の下のファイル (上の dir のどれかが `references` で、その親に `SKILL.md` がある) か。
fn is_skill_reference(path: &Path) -> bool {
    let Ok(canon) = std::fs::canonicalize(path) else {
        return false;
    };
    canon.ancestors().skip(1).any(|d| {
        d.file_name().is_some_and(|n| n == "references")
            && d.parent().is_some_and(|p| p.join("SKILL.md").is_file())
    })
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 正しい文書は全部の組み合わせで通る
    //! - 構文の誤り・出る枝の `@include` の誤り (fence を開いたまま終わる先も)・ある組み合わせでだけ壊れる frontmatter を、落ちた
    //!   組み合わせとともに返す
    //! - skill の references の頭の `---` (水平線) は frontmatter として読まない (SKILL.md と references の外のファイルは読む)

    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn checks_all_combinations() {
        let t = TempDir::new("check");
        let ok = t.write(
            "s/SKILL.md",
            "---\nname: s\ndescription: >-\n  <!-- @host: devTracker -->\n  with tickets\n  <!-- @else -->\n  plain\n  <!-- @end -->\n---\n<!-- @private -->\n<!-- @include: references/p.md -->\n<!-- @end -->\n",
        );
        t.write("s/references/p.md", "private part\n");
        assert_eq!(check_file(&ok, None), Ok(()));

        let syntax = t.write("bad/a.md", "<!-- @agent: claude -->\nx\n");
        let f = check_file(&syntax, None).unwrap_err();
        assert!(f.message.contains("閉じられていません"), "{f:?}");

        let missing = t.write(
            "bad/b.md",
            "<!-- @private -->\n<!-- @include: none.md -->\n<!-- @end -->\n",
        );
        let f = check_file(&missing, None).unwrap_err();
        assert!(f.message.contains("見つかりません"), "{f:?}");
        assert_eq!(f.visibility, Visibility::Private);

        // devTracker が on のときだけ「: 」が素の値に入る
        let yaml = t.write(
            "bad/c.md",
            "---\nname: c\n<!-- @host: devTracker -->\ndescription: Use when: tickets\n<!-- @else -->\ndescription: plain\n<!-- @end -->\n---\n",
        );
        let f = check_file(&yaml, None).unwrap_err();
        assert!(f.message.contains("「: 」"), "{f:?}");
        assert!(f.host.dev_tracker, "{f:?}");

        // include の先が fence を開いたまま終わる
        let fence = t.write("s/references/open.md", "<!-- @include: _open.md -->\n");
        t.write("s/references/_open.md", "```\ncode\n");
        let f = check_file(&fence, None).unwrap_err();
        assert!(f.message.contains("fenced code block"), "{f:?}");
    }

    #[test]
    fn reads_a_leading_rule_in_references_as_markdown() {
        let t = TempDir::new("check-hr");
        t.write("s/SKILL.md", "---\nname: s\ndescription: d\n---\n");
        let body = "---\n\n水平線の下の段落。\n\n---\n\nmore\n";
        let hr = t.write("s/references/deep/hr.md", body);
        assert_eq!(check_file(&hr, None), Ok(()));
        // references の外 (rule など) では frontmatter として読む
        let rule = t.write("rules/r.md", body);
        let f = check_file(&rule, None).unwrap_err();
        assert!(f.message.contains("frontmatter"), "{f:?}");
    }
}
