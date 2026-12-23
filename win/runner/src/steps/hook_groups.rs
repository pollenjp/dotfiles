//! 1 本ずつの登録 (matcher と hook の名前) を、tool を 1 回使うたびに 1 件だけが当たる形にまとめる (手順 agy-hooks・codex-hooks)。
//!
//! 同じ tool に合う hook を 1 本ずつ登録すると、tool を 1 回使うたびに hook の数だけ exe が起きる (dotfiles-private の ADR 176)。matcher の `|` で
//! 並んだ要素ごとに合う hook の組を作り、組が同じ要素を 1 つの matcher に並べる。どの tool も、前と同じ hook にだけ渡る。

/// まとめた登録の 1 件 (matcher と、1 回の起動で流す hook の名前)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub matcher: String,
    pub names: Vec<&'static str>,
}

/// `list` (matcher と hook の名前) をまとめる。hook の名前は `list` の順に並ぶ
pub fn grouped(list: &[(&'static str, &'static str)]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for atom in list.iter().flat_map(|(matcher, _)| matcher.split('|')) {
        if seen.contains(&atom) {
            continue;
        }
        seen.push(atom);
        let names: Vec<&'static str> = list
            .iter()
            .filter(|(matcher, _)| matcher.split('|').any(|a| a == atom))
            .map(|(_, name)| *name)
            .collect();
        match groups.iter_mut().find(|g| g.names == names) {
            Some(g) => {
                g.matcher.push('|');
                g.matcher.push_str(atom);
            }
            None => groups.push(Group {
                matcher: atom.to_string(),
                names,
            }),
        }
    }
    groups
}

#[cfg(test)]
pub(super) mod linux {
    //! Linux の入口の表 (`nix/files/<agent>/hooks/<agent>-hooks.sh`) と突き合わせる試験の道具

    use std::path::Path;

    /// Rust の版が無い hook (Windows の口は受けない)
    const LINUX_ONLY: [&str; 3] = ["nix-managed-guard", "op-reason-guard", "ntn-auth-nudge"];

    /// 表の `arm` (`PreToolUse:Bash` など) で流す hook のうち、Windows にもあるもの (流す順)
    pub fn names(agent: &str, arm: &str) -> Vec<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../nix/files/{agent}/hooks/{agent}-hooks.sh"));
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let (_, rest) = text.split_once(&format!("\n    {arm})")).expect(arm);
        let (body, _) = rest.split_once(";;").expect(arm);
        body.split("dotfiles_hook_names")
            .skip(1)
            .flat_map(|s| {
                let (_, list) = s.split_once('(').expect(arm);
                list.split_once(')').expect(arm).0.split_whitespace()
            })
            .filter(|name| !LINUX_ONLY.contains(name))
            .map(String::from)
            .collect()
    }

    /// 1 本ずつの登録の表 `list` をまとめたとき、道具 `tool` (matcher の要素) に流れる hook のうち、Linux にもあるもの
    pub fn ours(list: &[(&'static str, &'static str)], tool: &str) -> Vec<String> {
        super::grouped(list)
            .into_iter()
            .filter(|g| g.matcher.split('|').any(|atom| atom == tool))
            .flat_map(|g| g.names)
            .filter(|name| !crate::hooks::WINDOWS_ONLY.contains(name))
            .map(String::from)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - matcher の要素はどれも 1 つの組にだけ入り、その要素に合っていた hook が、渡した順のまま全部入る

    use super::*;

    #[test]
    fn every_tool_reaches_the_same_hooks_once() {
        let list = [
            ("write|edit", "docs"),
            ("run|.*g.*", "gist"),
            ("run", "xref"),
        ];
        let groups = grouped(&list);
        assert_eq!(
            groups,
            [
                Group {
                    matcher: "write|edit".to_string(),
                    names: vec!["docs"]
                },
                Group {
                    matcher: "run".to_string(),
                    names: vec!["gist", "xref"]
                },
                Group {
                    matcher: ".*g.*".to_string(),
                    names: vec!["gist"]
                },
            ]
        );
        assert_eq!(grouped(&[]), []);
    }
}
