//! export-public で写さないファイルの一覧 (`.pjp-export-ignore`) の pattern。
//!
//! 1 行 1 つ。空行と `#` で始まる行は読まない。形は `.gitignore` の一部:
//!
//! - `/` を含まない pattern (末尾の `/` を除いて) は、どの段のファイル名・ディレクトリ名にも当たる (`*.log`・`notes`)
//! - `/` を含む pattern は skill の dir からの相対パスに当たる (頭の `/` は省いてよい。`scripts/private-*.sh`・`/drafts`)
//! - 末尾の `/` はディレクトリだけに当たる。ディレクトリに当たれば、その下は全部当たる
//! - `*` は `/` 以外の 0 字以上、`?` は `/` 以外の 1 字、`**` だけの段は 0 段以上の段に当たる
//! - `!` (除外の取り消し) は使えない (誤り)

/// 読んだ pattern の並び。
#[derive(Clone, Debug, Default)]
pub(crate) struct IgnoreList {
    patterns: Vec<Pattern>,
}

#[derive(Clone, Debug)]
struct Pattern {
    /// `/` で分けた段
    segments: Vec<String>,
    /// 相対パス全体に当てる (false ならどの段の名前にも当てる 1 段の pattern)
    anchored: bool,
    /// ディレクトリだけに当たる
    dir_only: bool,
}

impl IgnoreList {
    /// `.pjp-export-ignore` の中身を読む。
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut patterns = Vec::new();
        for (idx, raw) in text.lines().enumerate() {
            let line = raw.trim_end_matches([' ', '\t', '\r']);
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('!') {
                return Err(format!(
                    ".pjp-export-ignore: {} 行目: ! (除外の取り消し) は使えません",
                    idx + 1
                ));
            }
            let dir_only = line.ends_with('/');
            let body = line.trim_end_matches('/');
            let anchored = body.contains('/');
            let body = body.trim_start_matches('/');
            if body.is_empty() {
                return Err(format!(
                    ".pjp-export-ignore: {} 行目: pattern が空です",
                    idx + 1
                ));
            }
            patterns.push(Pattern {
                segments: body.split('/').map(str::to_string).collect(),
                anchored,
                dir_only,
            });
        }
        Ok(IgnoreList { patterns })
    }

    /// 相対パス `rel` (`/` 区切り) が当たるか (`is_dir` は `rel` そのものがディレクトリか)。上のディレクトリが当たれば当たる。
    pub(crate) fn matches(&self, rel: &str, is_dir: bool) -> bool {
        let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
        for k in 1..=segs.len() {
            let prefix = &segs[..k];
            let prefix_is_dir = k < segs.len() || is_dir;
            for p in &self.patterns {
                if p.dir_only && !prefix_is_dir {
                    continue;
                }
                let hit = if p.anchored {
                    match_segments(&p.segments, prefix)
                } else {
                    glob(&p.segments[0], prefix[k - 1])
                };
                if hit {
                    return true;
                }
            }
        }
        false
    }
}

/// 段の pattern の並びが、段の並び全体に当たるか (`**` は 0 段以上)。
fn match_segments(pat: &[String], path: &[&str]) -> bool {
    match pat.split_first() {
        None => path.is_empty(),
        Some((first, rest)) if first == "**" => {
            (0..=path.len()).any(|skip| match_segments(rest, &path[skip..]))
        }
        Some((first, rest)) => match path.split_first() {
            Some((p, prest)) => glob(first, p) && match_segments(rest, prest),
            None => false,
        },
    }
}

/// 1 段の glob (`*` と `?`)。
fn glob(pat: &str, s: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = s.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `/` の無い pattern はどの段の名前にも、`/` のある pattern は相対パス全体に当たり、`*`・`?`・`**` が効く
    //! - 末尾の `/` はディレクトリだけに当たり、当たったディレクトリの下は全部当たる
    //! - コメント・空行は読まず、`!` と空の pattern は誤り

    use super::*;

    #[test]
    fn matches_gitignore_like_patterns() {
        let l = IgnoreList::parse(
            "# 写さない\n\n*.log\nnotes/\nscripts/private-*.sh\n/drafts\nassets/**/raw?.png\n",
        )
        .unwrap();
        assert!(l.matches("debug.log", false));
        assert!(l.matches("references/deep/x.log", false));
        assert!(l.matches("notes", true));
        assert!(l.matches("notes/a.md", false));
        assert!(l.matches("references/notes/a.md", false));
        assert!(!l.matches("notes", false));
        assert!(l.matches("scripts/private-a.sh", false));
        assert!(!l.matches("scripts/public.sh", false));
        assert!(!l.matches("other/scripts/private-a.sh", false));
        assert!(l.matches("drafts", false));
        assert!(l.matches("drafts/x/y.md", false));
        assert!(!l.matches("references/drafts", false));
        assert!(l.matches("assets/raw1.png", false));
        assert!(l.matches("assets/a/b/raw2.png", false));
        assert!(!l.matches("assets/raw10.png", false));
        assert!(!l.matches("SKILL.md", false));
    }

    #[test]
    fn rejects_negation_and_empty_patterns() {
        assert!(IgnoreList::parse("!keep.md\n").is_err());
        assert!(IgnoreList::parse("/\n").is_err());
        assert!(IgnoreList::parse("  \n# c\n").unwrap().patterns.is_empty());
    }
}
