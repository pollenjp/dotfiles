//! `check`: 1 つのファイルを、3 エージェント × ホストの値の全部の組み合わせ × 公開範囲 (private・public) で render し、構文
//! (ブロックの対応・ディレクティブの形)・出る枝の `@include` (先がある・循環しない・root の中)・render した後の frontmatter が
//! YAML として読めるかを確かめる。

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
                if out.starts_with("---") && seen.insert(out.clone()) {
                    yaml::check_frontmatter(&out)
                        .map_err(|e| fail(format!("render した後の frontmatter: {e}")))?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 正しい文書は全部の組み合わせで通る
    //! - 構文の誤り・出る枝の `@include` の誤り・ある組み合わせでだけ壊れる frontmatter を、落ちた組み合わせとともに返す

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
    }
}
