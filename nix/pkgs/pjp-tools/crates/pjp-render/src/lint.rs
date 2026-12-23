//! `lint`: skill の太り直しと、文書が名前で指す見出しの切れを見つける (dotfiles と agent-skills-private の lint が呼ぶ)。
//!
//! | 見るもの | 警告 | 誤り |
//! | --- | --- | --- |
//! | `SKILL.md` の description。全部の条件で展開した中で一番長いもの | 450 字 (pack の入口 `pjp-pack-*` は 350 字) を超える | 600 字を超える |
//! | `SKILL.md`。全部の条件で展開した中で一番大きいもの | 12 KB を超える | 20 KB を超える |
//! | 「`<ファイル>.md` の「<見出し>」」と書いた所 | その字が、見出しでなく本文にある | 見出しにも本文にも無い |
//!
//! - 誤りの境を超えたまま残すものは、repo ごとの表 (`--over`) に「`<skill> <SKILL.md か description> <大きさ>`」の 1 行で書く。それより増えれば
//!   誤り、減っていれば表も下げるよう警告する (`#` で始まる行と空行は読まない)
//! - 大きさは、対象のエージェント × ホストの条件 × 公開範囲の全部で展開して測る。`@SKILL_DIR@` は字のまま数える
//! - 見出しは、指す先のファイルが `repo` にあるときだけ見る (無ければ、ほかの repo を指すとみなす)。`<…>` を含む見出し (置き字) と、
//!   `CLAUDE.md`・`AGENTS.md`・`GEMINI.md` を指すもの (配った先の指示書を言うことが多い) は見ない

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::export::git_ls_files;
use crate::fence;
use crate::frontmatter;
use crate::host::{Host, Visibility};
use crate::render::{RenderOptions, join_rel, read_text, render_file};

const DESCRIPTION: Limit = Limit {
    what: "description",
    unit: "字",
    warn: 450,
    fail: 600,
    fix: "起動のきっかけだけを残し、中身の要約・ほかの skill と重なるきっかけを消す",
};
const SKILL_MD: Limit = Limit {
    what: "SKILL.md",
    unit: "バイト",
    warn: 12 * 1024,
    fail: 20 * 1024,
    fix: "references と重なる文を消し、場面ごとの手順を references/ へ移す (SKILL.md には、いつ読むかの 1 行だけを残す)",
};
/// pack の入口 (`pjp-pack-*`) の description の警告の境
const PACK_DESCRIPTION_WARN: usize = 350;
/// 配った先の指示書を言うことが多いので、見出しを見ない名前
const INSTRUCTIONS: [&str; 3] = ["CLAUDE.md", "AGENTS.md", "GEMINI.md"];

struct Limit {
    what: &'static str,
    unit: &'static str,
    warn: usize,
    fail: usize,
    fix: &'static str,
}

/// 見つけたもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// 誤りか (false なら警告)
    pub error: bool,
    /// repo の root からのパス
    pub file: String,
    pub message: String,
}

/// 見た数と、見つけたもの (ファイルの順)。
#[derive(Debug, Default)]
pub struct Report {
    pub skills: usize,
    pub docs: usize,
    pub findings: Vec<Finding>,
}

/// `repo` の下の `paths` (dir かファイル。`repo` からのパス) の文書を見る。`over` は超えたまま残すものの表。
pub fn lint(repo: &Path, paths: &[String], over: Option<&Path>) -> Result<Report, String> {
    let mut all: Vec<String> = git_ls_files(repo, &["-co", "--exclude-standard"])?
        .into_iter()
        .filter(|f| f.ends_with(".md") && join_rel(repo, f).is_file())
        .collect();
    all.sort();
    all.dedup();
    let mut docs: Vec<&String> = Vec::new();
    for p in paths {
        let p = p.trim_start_matches("./").trim_end_matches('/');
        let under = format!("{p}/");
        let before = docs.len();
        docs.extend(
            all.iter()
                .filter(|f| p.is_empty() || *f == p || f.starts_with(&under)),
        );
        if docs.len() == before {
            return Err(format!("{p} に .md がありません ({})", repo.display()));
        }
    }
    docs.sort();
    docs.dedup();

    let mut report = Report {
        docs: docs.len(),
        ..Report::default()
    };
    let mut table = Table::read(over)?;
    for file in &docs {
        if let Some(name) = skill_name(file) {
            report.skills += 1;
            check_sizes(repo, file, name, &mut table, &mut report.findings)?;
        }
    }
    report.findings.extend(table.unused());
    let mut library = Library::new(repo, &all);
    for file in &docs {
        library.check_references(file, &mut report.findings)?;
    }
    report.findings.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(report)
}

/// `…/<名前>/SKILL.md` の名前。
fn skill_name(file: &str) -> Option<&str> {
    let dir = file.strip_suffix("/SKILL.md")?;
    Some(dir.rsplit('/').next().unwrap_or(dir))
}

/// 超えたまま残すものの表 (`--over`)。
struct Table {
    file: String,
    /// (skill, 見るもの) → (大きさ, 使ったか)
    rows: BTreeMap<(String, String), (usize, bool)>,
}

impl Table {
    fn read(path: Option<&Path>) -> Result<Table, String> {
        let mut table = Table {
            file: path.map(|p| p.display().to_string()).unwrap_or_default(),
            rows: BTreeMap::new(),
        };
        let Some(path) = path else {
            return Ok(table);
        };
        for (i, line) in read_text(path)?.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            let row = match words[..] {
                [name, what, size] if [DESCRIPTION.what, SKILL_MD.what].contains(&what) => size
                    .parse()
                    .ok()
                    .map(|size| ((name.to_string(), what.to_string()), (size, false))),
                _ => None,
            };
            let Some((key, value)) = row else {
                return Err(format!(
                    "{} の {} 行目が「<skill> <SKILL.md か description> <大きさ>」の形でありません: {line}",
                    path.display(),
                    i + 1
                ));
            };
            table.rows.insert(key, value);
        }
        Ok(table)
    }

    /// 表の大きさ (使った印を付ける)
    fn take(&mut self, name: &str, what: &str) -> Option<usize> {
        let row = self.rows.get_mut(&(name.to_string(), what.to_string()))?;
        row.1 = true;
        Some(row.0)
    }

    /// 境の下に収まった・無くなった skill の行
    fn unused(&self) -> Vec<Finding> {
        self.rows
            .iter()
            .filter(|(_, (_, used))| !used)
            .map(|((name, what), _)| Finding {
                error: false,
                file: self.file.clone(),
                message: format!("{name} の {what} は、もう境を超えていないか、無い。表の行を消す"),
            })
            .collect()
    }
}

/// 展開した中で一番大きいものと、その条件。
#[derive(Default)]
struct Largest {
    size: usize,
    at: String,
}

impl Largest {
    fn see(&mut self, size: usize, at: impl FnOnce() -> String) {
        if size > self.size {
            *self = Largest { size, at: at() };
        }
    }
}

fn check_sizes(
    repo: &Path,
    file: &str,
    name: &str,
    table: &mut Table,
    findings: &mut Vec<Finding>,
) -> Result<(), String> {
    let path = join_rel(repo, file);
    let fail = |e: String| format!("{file}: {e}");
    let mut whole = Largest::default();
    let mut description = Largest::default();
    for agent in frontmatter::skill_targets(&read_text(&path)?).map_err(fail)? {
        for host in Host::combinations() {
            for visibility in Visibility::ALL {
                let opts = RenderOptions {
                    host: Some(host),
                    visibility: Some(visibility),
                    ..RenderOptions::new(agent)
                };
                let text = render_file(&path, &opts).map_err(fail)?;
                let at = || {
                    format!(
                        "{}・host「{}」・{}",
                        agent.as_str(),
                        host.to_list(),
                        visibility.as_str()
                    )
                };
                whole.see(text.len(), at);
                description.see(frontmatter::description(&text).chars().count(), at);
            }
        }
    }
    let pack = name.starts_with("pjp-pack-");
    let warn = if pack {
        PACK_DESCRIPTION_WARN
    } else {
        DESCRIPTION.warn
    };
    for (limit, warn, found) in [
        (&DESCRIPTION, warn, description),
        (&SKILL_MD, SKILL_MD.warn, whole),
    ] {
        if let Some((error, message)) = judge(limit, warn, &found, name, table) {
            findings.push(Finding {
                error,
                file: file.to_string(),
                message,
            });
        }
    }
    Ok(())
}

/// 大きさの境と表から、出すもの (誤りか, 文)。
fn judge(
    limit: &Limit,
    warn: usize,
    found: &Largest,
    name: &str,
    table: &mut Table,
) -> Option<(bool, String)> {
    let Limit {
        what, unit, fix, ..
    } = limit;
    let Largest { size, at } = found;
    let now = format!("{what} が {size} {unit} ({at})");
    if *size <= limit.fail {
        return (*size > warn).then(|| (false, format!("{now}。{warn} {unit}を超えた")));
    }
    let row = format!("{name} {what} {size}");
    match table.take(name, what) {
        None => Some((
            true,
            format!(
                "{now}。{} {unit}を超えた。{fix}。どうしても残すなら、表 (--over) に「{row}」を足し、わけを PR に書く",
                limit.fail
            ),
        )),
        Some(kept) if *size > kept => Some((
            true,
            format!(
                "{now}。表の {kept} {unit}より増えた。{fix}。増やすなら、表の行を「{row}」に直し、わけを PR に書く"
            ),
        )),
        Some(kept) if *size < kept => Some((
            false,
            format!("{now}。表の {kept} {unit}より減った。表の行を「{row}」に下げる"),
        )),
        Some(_) => None,
    }
}

/// 文書の見出しと本文 (比べる形。[`plain`])。
struct Doc {
    headings: Vec<String>,
    body: String,
}

/// repo の文書 (読んだものを控える)。
struct Library<'a> {
    repo: &'a Path,
    all: &'a [String],
    docs: HashMap<String, Doc>,
}

/// 「`<ファイル>.md` の「<見出し>」」と書いた所。
#[derive(Debug, PartialEq, Eq)]
struct Reference<'a> {
    file: String,
    heading: &'a str,
}

impl<'a> Library<'a> {
    fn new(repo: &'a Path, all: &'a [String]) -> Self {
        Library {
            repo,
            all,
            docs: HashMap::new(),
        }
    }

    fn doc(&mut self, file: &str) -> Result<&Doc, String> {
        if !self.docs.contains_key(file) {
            let text = read_text(&join_rel(self.repo, file))?;
            self.docs.insert(file.to_string(), Doc::read(&text));
        }
        Ok(&self.docs[file])
    }

    fn check_references(&mut self, file: &str, findings: &mut Vec<Finding>) -> Result<(), String> {
        let text = outside_fences(&read_text(&join_rel(self.repo, file))?);
        for r in references(&text) {
            let want = plain(r.heading);
            // 折り返しをつないで出す
            let shown: String = r.heading.lines().map(str::trim).collect();
            let base = r.file.rsplit('/').next().unwrap_or(&r.file);
            if want.is_empty() || r.heading.contains('<') || INSTRUCTIONS.contains(&base) {
                continue;
            }
            let under = format!("/{}", r.file);
            let all = self.all;
            let targets: Vec<&String> = all
                .iter()
                .filter(|f| **f == r.file || f.ends_with(&under))
                .collect();
            let (mut heading, mut body) = (targets.is_empty(), false);
            for t in &targets {
                let doc = self.doc(t)?;
                heading |= doc.has_heading(&want);
                body |= doc.body.contains(&want);
            }
            if heading {
                continue;
            }
            let message = if body {
                format!(
                    "{} の「{shown}」は、見出しでなく本文の字。見出しを指すなら名前を直す",
                    r.file
                )
            } else {
                let mut moved = Vec::new();
                for f in all {
                    if self.doc(f)?.has_heading(&want) {
                        moved.push(f.as_str());
                    }
                }
                let hint = if moved.is_empty() || moved.len() > 3 {
                    String::new()
                } else {
                    format!("。同じ見出しは {} にある", moved.join("・"))
                };
                format!(
                    "{} に見出し「{shown}」が無い (名前を変えた・移した・消した見出しは、指す所も直す){hint}",
                    r.file
                )
            };
            findings.push(Finding {
                error: !body,
                file: file.to_string(),
                message,
            });
        }
        Ok(())
    }
}

impl Doc {
    fn read(text: &str) -> Doc {
        let text = outside_fences(text);
        let headings = text
            .lines()
            .filter_map(|l| {
                let rest = l.trim_start_matches('#');
                let level = l.len() - rest.len();
                (1..=6).contains(&level).then_some(rest)?.strip_prefix(' ')
            })
            .map(plain)
            .collect();
        // 名前で指した所の字は、その見出しがあることにならないので外す
        let mut body = text.clone();
        for r in references(&text) {
            body = body.replace(&format!("「{}」", r.heading), "");
        }
        Doc {
            headings,
            body: plain(&body),
        }
    }

    /// `want` と同じか、`want` で始まる見出しがあるか (頭の「1. 」の番号は、あってもなくてもよい)。
    fn has_heading(&self, want: &str) -> bool {
        self.headings.iter().any(|h| {
            let digits = h.bytes().take_while(u8::is_ascii_digit).count();
            let bare = (digits > 0)
                .then(|| h[digits..].strip_prefix('.'))
                .flatten();
            h.starts_with(want) || bare.is_some_and(|b| b.starts_with(want))
        })
    }
}

/// 比べる形: リンクは文だけにし、空白・`` ` ``・`*` を外す。
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if let Some((text, after)) = link(rest) {
            out.push_str(&plain(text));
            rest = after;
            continue;
        }
        if !c.is_whitespace() && !matches!(c, '`' | '*') {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// `s` の頭が `[<文>](<先>)` なら、文 (中の [ ] は入れ子に読む) と、その後ろ。
fn link(s: &str) -> Option<(&str, &str)> {
    let text = s
        .starts_with('[')
        .then(|| enclosed(s, '[', ']'))
        .flatten()?;
    let after = s[text.len() + 2..].strip_prefix('(')?;
    Some((text, after.split_once(')')?.1))
}

/// fenced code block の外の行。
fn outside_fences(text: &str) -> String {
    let mut out = String::new();
    let mut open = None;
    for line in text.lines() {
        match open {
            Some(f) if fence::closes(line, f) => open = None,
            Some(_) => {}
            None => {
                open = fence::open(line);
                if open.is_none() {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }
    out
}

/// 文の中の「`<ファイル>.md` の「<見出し>」」。間の改行と空白、ファイルの後ろの括弧書き (`x.md (…) の「…」`)、リンク (`[…](x.md) の「…」`) も読む。
fn references(text: &str) -> Vec<Reference<'_>> {
    let mut found = Vec::new();
    for (i, _) in text.match_indices('「') {
        let Some(before) = text[..i].trim_end().strip_suffix('の') else {
            continue;
        };
        if let (Some(file), Some(heading)) = (file_before(before), enclosed(&text[i..], '「', '」'))
        {
            found.push(Reference { file, heading });
        }
    }
    found
}

/// `open` で始まる字の、対になる `close` までの中身 (中の組は入れ子に読む)。段落 (空行) をまたがない。
fn enclosed(s: &str, open: char, close: char) -> Option<&str> {
    let s = s.split("\n\n").next()?;
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(&s[open.len_utf8()..i]);
            }
        }
    }
    None
}

/// 文の終わりにある `<ファイル>.md` のパス (`./`・`../`・`@SKILL_DIR@/` を外す)。`~/`・`/` で始まるもの (配った先のファイル) は None。
fn file_before(text: &str) -> Option<String> {
    let mut s = text.trim_end();
    for (open, close) in [('（', '）'), ('(', ')')] {
        if let Some(inner) = s.strip_suffix(close)
            && let Some(at) = inner.rfind(open)
        {
            let link = &inner[at + open.len_utf8()..];
            let link = link.split('#').next().unwrap_or(link);
            s = if link.ends_with(".md") {
                link
            } else {
                inner[..at].trim_end()
            };
        }
    }
    let s = s.strip_suffix('`').unwrap_or(s);
    if !s.ends_with(".md") {
        return None;
    }
    let is_path = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '.' | '/' | '-');
    let head = s.trim_end_matches(is_path);
    let mut path = &s[head.len()..];
    if head.ends_with('~') || path.starts_with('/') {
        return None;
    }
    while let Some(rest) = ["./", "../", "@SKILL_DIR@/"]
        .iter()
        .find_map(|p| path.strip_prefix(p))
    {
        path = rest;
    }
    (path != ".md").then(|| path.to_string())
}

/// `lint` の引数のパスを、`repo` からのパス (`/` 区切り) にする。
pub fn relative_to(repo: &Path, path: &Path) -> Result<String, String> {
    let repo = crate::render::canonical(repo)?;
    let path = crate::render::canonical(path)?;
    let rel: PathBuf = path
        .strip_prefix(&repo)
        .map_err(|_| format!("{} は {} の外です", path.display(), repo.display()))?
        .to_path_buf();
    Ok(rel.to_string_lossy().replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 大きさ: 全部の条件で展開した中で一番大きいもので測り、境 (警告・誤り。pack の入口は description の警告だけ低い) の上下で出し分ける。
    //!   description は折り返しと引用符を外して数える
    //! - 表: 書いた大きさより増えれば誤り、同じなら何も出さず、減れば下げる警告、境の下に収まった・無い skill の行は消す警告。壊れた行は誤り
    //! - 見出し: 見出しにあれば (頭の番号・後ろの括弧書き・リンク・折り返しがあっても) 何も出さず、本文にだけあれば警告、どちらにも無ければ誤りで、
    //!   移った先を示す。repo に無いファイル・配った先のファイル・置き字・指示書を指すもの・code block の中は見ない

    use super::*;
    use crate::testutil::TempDir;

    fn run(t: &TempDir, paths: &[&str], over: Option<&str>) -> Report {
        let git = std::process::Command::new("git")
            .arg("-C")
            .arg(t.path())
            .args(["init", "-q"])
            .status();
        assert!(git.unwrap().success());
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        let over = over.map(|text| t.write("over.txt", text));
        lint(t.path(), &paths, over.as_deref()).unwrap()
    }

    /// (誤りか, 文の一部) の並びと合うか
    fn check(report: &Report, want: &[(bool, &str)]) {
        let got: Vec<(bool, &str)> = report
            .findings
            .iter()
            .map(|f| (f.error, f.message.as_str()))
            .collect();
        assert_eq!(got.len(), want.len(), "{got:#?}");
        for ((error, message), (e, part)) in got.iter().zip(want) {
            assert!(error == e && message.contains(part), "{got:#?} に {part}");
        }
    }

    fn skill(t: &TempDir, name: &str, description: usize, body: usize) {
        let text = format!(
            "---\nname: {name}\ndescription: >-\n  {}\n---\n{}\n",
            "字".repeat(description),
            "x".repeat(body)
        );
        t.write(&format!("skills/{name}/SKILL.md"), &text);
    }

    #[test]
    fn measures_the_largest_expansion() {
        let t = TempDir::new("lint-size");
        skill(&t, "pjp-ok", 450, 100);
        skill(&t, "pjp-pack-x", 351, 100);
        skill(&t, "pjp-long", 451, 13 * 1024);
        skill(&t, "pjp-over", 601, 21 * 1024);
        // 一番大きくなる条件で測る
        let block = format!(
            "<!-- @host: devTracker -->\n{}\n<!-- @end -->\n",
            "y".repeat(13 * 1024)
        );
        t.write(
            "skills/pjp-host/SKILL.md",
            format!("---\nname: pjp-host\ndescription: \"d\"\n---\n{block}"),
        );
        let r = run(&t, &["skills"], None);
        assert_eq!((r.skills, r.docs), (5, 5));
        check(
            &r,
            &[
                (false, "host「devTracker」"),
                (false, "description が 451 字"),
                (false, "12288 バイトを超えた"),
                (true, "表 (--over) に「pjp-over description 601」を足し"),
                (true, "場面ごとの手順を references/ へ移す"),
                (false, "description が 351 字"),
            ],
        );
    }

    #[test]
    fn keeps_known_large_skills_from_growing() {
        let t = TempDir::new("lint-over");
        skill(&t, "pjp-over", 601, 100);
        let over = |size: usize| format!("# 残すもの\n\npjp-over description {size}\n");
        check(&run(&t, &["skills"], Some(&over(601))), &[]);
        check(
            &run(&t, &["skills"], Some(&over(600))),
            &[(true, "表の 600 字より増えた")],
        );
        check(
            &run(&t, &["skills"], Some(&over(700))),
            &[(false, "表の行を「pjp-over description 601」に下げる")],
        );
        let rest = format!("{}pjp-gone SKILL.md 30000\n", over(601));
        check(
            &run(&t, &["skills"], Some(&rest)),
            &[(
                false,
                "pjp-gone の SKILL.md は、もう境を超えていないか、無い",
            )],
        );
        let broken = t.write("broken.txt", "pjp-over 601\n");
        let e = lint(t.path(), &["skills".to_string()], Some(&broken)).unwrap_err();
        assert!(e.contains("1 行目"), "{e}");
    }

    #[test]
    fn finds_broken_heading_references() {
        let t = TempDir::new("lint-refs");
        t.write(
            "docs/b.md",
            "# B\n\n## 1. 終わったら (子が)\n\n### `x` の [宣言 ([a.b])](c.md#d)\n\n1. **本文の手**: する\n\n```\n## 塊の中\n```\n",
        );
        t.write("docs/c.md", "# C\n\n## 移した節\n");
        let see = |text: &str| {
            t.write("a.md", text);
            run(&t, &["a.md"], None)
        };
        for ok in [
            "`docs/b.md` の「終わったら」と `./b.md` の「1. 終わったら」",
            "[b](docs/b.md#x) の「終わったら (子が)」",
            "`b.md` (手順) の\n  「x の宣言\n  ([a.b])」",
            "`none.md` の「どこか」・`~/.claude/b.md` の「どこか」・`/etc/b.md` の「どこか」",
            "`b.md` の「<名前> の節」・`CLAUDE.md` の「どこか」",
            "```\n`b.md` の「どこか」\n```",
            "この file の「どこか」",
        ] {
            check(&see(ok), &[]);
        }
        t.write("CLAUDE.md", "x\n");
        check(
            &see("`b.md` の「本文の手」"),
            &[(false, "見出しでなく本文の字")],
        );
        check(
            &see("`b.md` の「移した\n  節」・`b.md` の「塊の中」"),
            &[
                (true, "見出し「移した節」が無い"),
                (true, "見出し「塊の中」が無い"),
            ],
        );
        assert!(
            see("`b.md` の「移した節」").findings[0]
                .message
                .ends_with("同じ見出しは docs/c.md にある")
        );
        // 自分で指した字は、見出しがあることにならない
        t.write("docs/d.md", "`d.md` の「無い節」\n");
        check(
            &run(&t, &["docs"], None),
            &[(true, "見出し「無い節」が無い")],
        );
    }
}
