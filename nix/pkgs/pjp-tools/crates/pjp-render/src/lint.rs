//! `lint`: skill の太り直しと、文書が名前で指す見出しの切れを見つける (dotfiles と agent-skills-private の lint が呼ぶ)。
//!
//! | 見るもの | 警告 | 誤り |
//! | --- | --- | --- |
//! | `SKILL.md` の description。全部の条件で展開した中で一番長いもの | 450 字 (pack の入口 `pjp-pack-*` は 350 字) を超える | 600 字を超える |
//! | `SKILL.md`。全部の条件で展開した中で一番大きいもの | 12 KB を超える | 20 KB を超える |
//! | 名前で指した見出し (「`<ファイル>.md` の「<見出し>」」など。下の表) | 見出しは無いが、本文に同じ字がある・指す先が 1 つに決まらない | 1 つに決まる先の、見出しにも本文にも無い |
//!
//! - 誤りの境を超えたまま残すものは、repo ごとの表 (`--over`) に「`<skill> <SKILL.md か description> <大きさ>`」の 1 行で書く。それより増えれば
//!   誤り、減っていれば表も下げるよう警告する (`#` で始まる行と空行は読まない)
//! - 大きさは、対象のエージェント × ホストの条件 × 公開範囲の全部で展開して測る。`@SKILL_DIR@` は字のまま数える
//!
//! 見出しは、見誤って CI を止めるより、見逃す側に倒す。
//!
//! | 書き方 | 見る先 | 無いとき |
//! | --- | --- | --- |
//! | `SKILL.md`・`references/<名前>.md`・`<名前>.md` (references の中の文書から) の「…」 | 書いた文書と同じ skill の、そのファイル | 誤り |
//! | `pjp-<名前>` の `<ファイル>.md` の「…」 | その名前の skill の、そのファイル | 誤り (ファイルが無ければ警告) |
//! | 同じファイルの「…」 | 書いた文書 | 誤り (同じ skill の別のファイルにあれば警告) |
//! | `pjp-<名前>` の「…」 | その名前の skill の `SKILL.md` (無ければ references) | 警告 |
//! | repo の頭からのパス・同じ dir のファイルの「…」 | そのファイル | 警告 |
//!
//! - 続けて並べた見出し (「A」「B」・「A」と「B」・「A」・「B」) は、どれも同じ主語として見る
//! - 上のどれでもないもの (その名前の skill が `repo` に無い・「対象 repo の `docs/README.md`」のように別の主語が付く・`repo` に無いパス) は見ない
//! - `testdata/`・`fixtures/` の中のファイルは、見る先にも、見る文書にも入れない
//! - `<…>` を含む見出し (置き字) と、`CLAUDE.md`・`AGENTS.md`・`GEMINI.md` を指すもの (配った先の指示書を言うことが多い) は見ない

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
        .filter(|f| f.ends_with(".md") && !is_sample(f) && join_rel(repo, f).is_file())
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
    let order = |f: &Finding| (f.file.clone(), !f.error, f.message.clone());
    report.findings.sort_by_key(order);
    report.findings.dedup();
    Ok(report)
}

/// 試験の見本の中か
fn is_sample(file: &str) -> bool {
    file.split('/').any(|d| d == "testdata" || d == "fixtures")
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

/// 名前で指した見出し。
#[derive(Debug, PartialEq, Eq)]
struct Reference<'a> {
    subject: Subject,
    heading: &'a str,
}

/// 見出しの主語。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Subject {
    /// `<ファイル>.md` (`pjp-<名前>` の、と付いていれば、その skill の)
    File { path: String, skill: Option<String> },
    /// 同じファイル
    Same,
    /// `pjp-<名前>`
    Skill(String),
}

/// 見出しを見る先。
struct Target {
    file: String,
    /// 1 つに決まる (無ければ誤り。決まらなければ警告)
    sure: bool,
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
            if want.is_empty() || r.heading.contains('<') {
                continue;
            }
            if let Some((error, message)) = self.check_reference(file, &r, &want)? {
                findings.push(Finding {
                    error,
                    file: file.to_string(),
                    message,
                });
            }
        }
        Ok(())
    }

    /// `file` に書いた `r` が切れていれば、出すもの (誤りか, 文)。
    fn check_reference(
        &mut self,
        file: &str,
        r: &Reference,
        want: &str,
    ) -> Result<Option<(bool, String)>, String> {
        // 折り返しをつないで出す
        let shown: String = r.heading.lines().map(str::trim).collect();
        let own = self.skill_dir_of(file);
        let (name, target, inside) = match &r.subject {
            Subject::Same => {
                let sure = Target {
                    file: file.to_string(),
                    sure: true,
                };
                ("同じファイル".to_string(), sure, own)
            }
            Subject::Skill(skill) => {
                let Some(dir) = self.skill_dir(skill) else {
                    return Ok(None);
                };
                let file = format!("{dir}/SKILL.md");
                (skill.clone(), Target { file, sure: false }, Some(dir))
            }
            Subject::File {
                path,
                skill: Some(skill),
            } => {
                let Some(dir) = self.skill_dir(skill) else {
                    return Ok(None);
                };
                let name = format!("{skill} の {path}");
                let found = [format!("{dir}/{path}"), format!("{dir}/references/{path}")]
                    .into_iter()
                    .find(|f| self.all.contains(f));
                let Some(file) = found else {
                    return Ok(Some((false, format!("{name} というファイルが無い"))));
                };
                (name, Target { file, sure: true }, None)
            }
            Subject::File { path, skill: None } => {
                let Some(target) = self.resolve(file, own.as_deref(), path) else {
                    return Ok(None);
                };
                (path.clone(), target, None)
            }
        };
        let doc = self.doc(&target.file)?;
        if doc.has_heading(want) {
            return Ok(None);
        }
        let in_body = doc.body.contains(want);
        // 主語がファイルを言わないなら、同じ skill の別のファイルにあれば切れてはいない (どこにあるかを書く方がよい)
        let mut elsewhere = Vec::new();
        for f in self.all {
            if self.doc(f)?.has_heading(want) {
                elsewhere.push(f.as_str());
            }
        }
        let under = inside.map(|dir| format!("{dir}/"));
        let near = under.and_then(|u| elsewhere.iter().find(|f| f.starts_with(&u)));
        if let Some(near) = near {
            return Ok(Some((
                false,
                format!("{name} に見出し「{shown}」は無く、{near} にある。ファイルの名前で指す"),
            )));
        }
        if in_body {
            let message =
                format!("{name} の「{shown}」は、見出しでなく本文の字。見出しを指すなら名前を直す");
            return Ok(target.sure.then_some((false, message)));
        }
        let hint = if elsewhere.is_empty() || elsewhere.len() > 3 {
            String::new()
        } else {
            format!("。同じ見出しは {} にある", elsewhere.join("・"))
        };
        Ok(Some((
            target.sure,
            format!(
                "{name} に見出し「{shown}」が無い (名前を変えた・移した・消した見出しは、指す所も直す){hint}"
            ),
        )))
    }

    /// `file` に、skill の名前なしで書いた `path` の先。`own` は `file` のある skill の dir。
    fn resolve(&self, file: &str, own: Option<&str>, path: &str) -> Option<Target> {
        let known =
            |f: String, sure: bool| self.all.contains(&f).then_some(Target { file: f, sure });
        let (base, name) = path.rsplit_once('/').unwrap_or(("", path));
        if INSTRUCTIONS.contains(&name) {
            return None;
        }
        let here = file.rsplit_once('/').map_or("", |(dir, _)| dir);
        let beside = if here.is_empty() {
            path.to_string()
        } else {
            format!("{here}/{path}")
        };
        if let Some(own) = own {
            if path == "SKILL.md" || base.split('/').next() == Some("references") {
                return known(format!("{own}/{path}"), true);
            }
            if base.is_empty() && here != own {
                return known(beside, true);
            }
        }
        if base.is_empty() {
            known(beside, false)
        } else {
            known(path.to_string(), false)
        }
    }

    /// 名前が `name` の skill の dir (`repo` に 1 つだけあるとき)
    fn skill_dir(&self, name: &str) -> Option<String> {
        let mut dirs = self
            .all
            .iter()
            .filter(|f| skill_name(f) == Some(name))
            .filter_map(|f| f.strip_suffix("/SKILL.md"));
        let dir = dirs.next()?;
        dirs.next().is_none().then(|| dir.to_string())
    }

    /// `file` のある skill の dir (上へたどって `SKILL.md` のある dir)
    fn skill_dir_of(&self, file: &str) -> Option<String> {
        file.match_indices('/')
            .map(|(i, _)| &file[..i])
            .rev()
            .find(|dir| self.all.contains(&format!("{dir}/SKILL.md")))
            .map(str::to_string)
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

/// 比べる形: リンクは文だけにし、括弧書き・空白・`` ` ``・`*` を外す (見出しの括弧書きを省いて指すことが多い)。
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if let Some((text, after)) = link(rest) {
            out.push_str(&plain(text));
            rest = after;
            continue;
        }
        let aside = match c {
            '(' => enclosed(rest, '(', ')'),
            '（' => enclosed(rest, '（', '）'),
            _ => None,
        };
        if let Some(aside) = aside {
            rest = &rest[aside.len() + 2 * c.len_utf8()..];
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

/// 文の中の、名前で指した見出し (「<主語> の「<見出し>」」。間の改行と空白も読む)。続けて並べた見出し (「A」「B」・「A」と「B」・
/// 「A」・「B」) の主語は、前と同じ。
fn references(text: &str) -> Vec<Reference<'_>> {
    let mut found: Vec<Reference> = Vec::new();
    let mut end = 0;
    for (i, _) in text.match_indices('「') {
        let before = text[..i].trim_end();
        let joined = before.strip_suffix(['・', 'と']).unwrap_or(before);
        let subject = match (before.strip_suffix('の'), found.last()) {
            (Some(before), _) => subject(before),
            (None, Some(last)) if joined.trim_end().len() == end => Some(last.subject.clone()),
            _ => None,
        };
        if let (Some(subject), Some(heading)) = (subject, enclosed(&text[i..], '「', '」')) {
            end = i + heading.len() + "「」".len();
            found.push(Reference { subject, heading });
        }
    }
    found
}

/// 文の終わりにある主語。
fn subject(text: &str) -> Option<Subject> {
    let text = text.trim_end();
    if text.ends_with("同じファイル") {
        return Some(Subject::Same);
    }
    if let Some((path, before)) = file_before(text) {
        let Some(owner) = before.trim_end().strip_suffix('の') else {
            return Some(Subject::File { path, skill: None });
        };
        // 「<主語> の `<ファイル>.md`」: 主語が skill の名前でなければ、別の repo などの話かもしれない
        let skill = Some(skill_before(owner)?);
        return Some(Subject::File { path, skill });
    }
    skill_before(text).map(Subject::Skill)
}

/// 文の終わりにある skill の名前 (`` `pjp-x` ``・`pjp-x skill`)。
fn skill_before(text: &str) -> Option<String> {
    let s = text.trim_end();
    let s = s.strip_suffix("skill").map_or(s, str::trim_end);
    let s = s.strip_suffix('`').unwrap_or(s);
    let is_name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let name = &s[s.trim_end_matches(is_name).len()..];
    name.starts_with("pjp-").then(|| name.to_string())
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

/// 文の終わりにある `<ファイル>.md` のパス (`./`・`../`・`@SKILL_DIR@/` を外す) と、その前の文。後ろの括弧書き (`x.md (…) の「…」`) と、リンク
/// (`[…](x.md#…) の「…」`) も読む。`~/`・`/` で始まるもの (配った先のファイル) は None。
fn file_before(text: &str) -> Option<(String, &str)> {
    let mut s = text.trim_end();
    for (open, close) in [('（', '）'), ('(', ')')] {
        if let Some(inner) = s.strip_suffix(close)
            && let Some(at) = inner.rfind(open)
        {
            let link = &inner[at + open.len_utf8()..];
            let link = link.split('#').next().unwrap_or(link);
            if link.ends_with(".md") {
                let before = inner[..at].strip_suffix(']').unwrap_or(&inner[..at]);
                let before = before.rfind('[').map_or(before, |i| &before[..i]);
                return Some((clean_path(link)?, before));
            }
            s = inner[..at].trim_end();
        }
    }
    let s = s.strip_suffix('`').unwrap_or(s);
    let is_path = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '.' | '/' | '-');
    let head = s.trim_end_matches(is_path);
    if head.ends_with('~') {
        return None;
    }
    let path = clean_path(&s[head.len()..])?;
    Some((path, head.strip_suffix('`').unwrap_or(head)))
}

fn clean_path(path: &str) -> Option<String> {
    let mut path = path;
    while let Some(rest) = ["./", "../", "@SKILL_DIR@/"]
        .iter()
        .find_map(|p| path.strip_prefix(p))
    {
        path = rest;
    }
    let named = path.strip_suffix(".md").is_some_and(|p| !p.is_empty());
    (named && !path.starts_with('/')).then(|| path.to_string())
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
    //! - 見出し: 1 つに決まる先 (同じ skill のファイル・`pjp-<名前>` のファイル・同じファイル) に、見出しがあれば (頭の番号・後ろの括弧書き・
    //!   リンク・折り返しがあっても) 何も出さず、本文にだけあれば警告、どちらにも無ければ誤り。ほかの skill の同じ名前の見出しでは通さない
    //! - 決まらない先 (`pjp-<名前>` だけ・repo の頭からのパス) は警告まで。別の主語・repo に無い skill とファイル・指示書・置き字・見本の
    //!   dir・code block の中は見ない。同じ指摘は 1 回だけ出す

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
                (false, "12288 バイトを超えた"),
                (false, "description が 451 字"),
                (true, "場面ごとの手順を references/ へ移す"),
                (true, "表 (--over) に「pjp-over description 601」を足し"),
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

    /// 見出しの参照の試験の repo: skill pjp-a・pjp-b と、`a` の references/x.md に書いた `text` を見る
    fn see(t: &TempDir, text: &str) -> Report {
        t.write(
            "skills/pjp-a/SKILL.md",
            "# a\n\n## 1. 終わったら (子が)\n\n### `x` の [宣言 ([a.b])](c.md#d)\n\n1. **本文の手**: する\n\n```\n## 塊の中\n```\n",
        );
        t.write("skills/pjp-a/references/y.md", "## 隣の節\n");
        t.write("skills/pjp-b/SKILL.md", "## b の節\n");
        t.write("skills/pjp-b/references/y.md", "## b の y の節\n");
        t.write("skills/pjp-b/testdata/docs/README.md", "x\n");
        t.write("docs/z.md", "## z の節\n");
        t.write("CLAUDE.md", "x\n");
        t.write("skills/pjp-a/references/x.md", text);
        run(t, &["skills/pjp-a/references/x.md"], None)
    }

    #[test]
    fn passes_live_and_undecidable_references() {
        let t = TempDir::new("lint-refs-ok");
        for ok in [
            "`SKILL.md` の「終わったら」と `SKILL.md` の「1. 終わったら」",
            "`references/y.md` の「隣の節」・`y.md` の「隣の節」・[y](y.md#a) の「隣の節」",
            "SKILL.md (入口) の\n  「x の宣言\n  ([a.b])」・`SKILL.md` の「x の (前置き) 宣言」",
            "`pjp-b` の `SKILL.md` の「b の節」・pjp-b skill の `references/y.md` の「b の y の節」",
            "## ここ\n\n同じファイルの「ここ」・`pjp-b` の「b の節」・`docs/z.md` の「z の節」",
            // 指す先が決まらない・repo に無い
            "`pjp-gone` の `SKILL.md` の「どこか」・`pjp-gone` の「どこか」",
            "対象 repo の `docs/z.md` の「どこか」・別の話の `references/y.md` の「どこか」",
            "`docs/README.md` の「どこか」・`references/none.md` の「どこか」・`none.md` の「どこか」",
            "`~/.claude/SKILL.md` の「どこか」・`/etc/y.md` の「どこか」・`CLAUDE.md` の「どこか」",
            "`SKILL.md` の「<名前> の節」・この節の「どこか」",
            "`SKILL.md` の「終わったら」「x の宣言」、「どこか」と言われたとき",
            "```\n`SKILL.md` の「どこか」\n```",
        ] {
            check(&see(&t, ok), &[]);
        }
    }

    #[test]
    fn finds_broken_heading_references() {
        let t = TempDir::new("lint-refs");
        // ほかの skill に同じ見出しがあっても、同じ skill のファイルに無ければ誤り。同じ指摘は 1 回だけ
        let r = see(
            &t,
            "`SKILL.md` の「b の節」・`SKILL.md` の「b の\n  節」・`y.md` の「b の y の節」・`SKILL.md` の「塊の中」",
        );
        check(
            &r,
            &[
                (true, "SKILL.md に見出し「b の節」が無い"),
                (true, "SKILL.md に見出し「塊の中」が無い"),
                (true, "y.md に見出し「b の y の節」が無い"),
            ],
        );
        assert!(
            r.findings[0]
                .message
                .ends_with("同じ見出しは skills/pjp-b/SKILL.md にある")
        );
        check(
            &see(
                &t,
                "`pjp-b` の `references/y.md` の「b の節」・同じファイルの「どこにも無い節」",
            ),
            &[
                (true, "pjp-b の references/y.md に見出し「b の節」が無い"),
                (true, "同じファイル に見出し「どこにも無い節」が無い"),
            ],
        );
        // 続けて並べた見出しは、どれも同じ主語
        check(
            &see(
                &t,
                "`SKILL.md` の「終わったら」「無い a」と「無い b」・\n「無い c」、「無い d」",
            ),
            &[
                (true, "SKILL.md に見出し「無い a」が無い"),
                (true, "SKILL.md に見出し「無い b」が無い"),
                (true, "SKILL.md に見出し「無い c」が無い"),
            ],
        );
        // 決まらない先・見出しでない字・同じ skill の別のファイルにあるもの・無いファイルは警告
        check(
            &see(
                &t,
                "`SKILL.md` の「本文の手」・同じファイルの「隣の節」・`pjp-b` の「b の y の節」・`docs/z.md` の「無い節」・`pjp-b` の `none.md` の「節」",
            ),
            &[
                (false, "SKILL.md の「本文の手」は、見出しでなく本文の字"),
                (false, "docs/z.md に見出し「無い節」が無い"),
                (
                    false,
                    "pjp-b に見出し「b の y の節」は無く、skills/pjp-b/references/y.md にある",
                ),
                (false, "pjp-b の none.md というファイルが無い"),
                (
                    false,
                    "同じファイル に見出し「隣の節」は無く、skills/pjp-a/references/y.md にある",
                ),
            ],
        );
    }
}
