//! public-vocab-guard (PreToolUse・matcher Bash|PowerShell) と、その検査の CLI (`public-vocab check|mark`): public な repo へ、業務や private の語・
//! 画像が混ざっていないかを確かめていないものを出す git push・gh pr create などを、打つ前に止める。Linux の
//! `nix/files/claude/hooks/public-vocab-guard.sh` の写しで、止めるもの・通すもの・返す文・CLI の出力は bash の版と同じ (Linux の CI が bash の版の
//! 試験 `nix/tests/public-vocab-guard.test.sh` を、hook と CLI の両方の口に流す)。
//!
//! Windows だけの足し (bash の版に無い): PowerShell の tool も読む (`guard::pslex`)。通す口は PowerShell では `$env:PJP_PUBLIC_VOCAB='skip';`
//! (返す文も PowerShell の形にする)。`wsl` の後ろの git push と glab は、出すものを Windows の hook から読めないので、行き先が private と分からな
//! ければ止める。`pwsh -Command`・`cmd /c` の中も読む。読むだけと分かっている PowerShell の cmdlet (`PS_HARMLESS`。Get-ChildItem・Select-String
//! など) は、後ろの push と本文のファイルを確かめられないものにしない。git log に渡す commit は 200 個ずつに分ける (Windows のコマンドの行の
//! 長さの上限。bash の版は stdin で 1 回に渡す。出力は同じ)。

use super::{
    FOREIGN, LEX_LIMIT, Lang, World, base_name, cmd_command, deny, is_name, ps_alias, ps_named,
    ps_params, pwsh_command, skip_opts, split, var_ref, wsl_command,
};
use crate::hooks::field;
use crate::process::{CommandSpec, Exit, Sys};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 押す commit を数える上限 (超えたら allow でだけ通す)
const MAX_COMMITS: usize = 1000;
/// 1 段目で読むファイルの頭の長さ
const FILE_SCAN: u64 = 8 * 1024 * 1024;
/// git log・git log --format に 1 回で渡す commit の数
const CHUNK: usize = 200;

pub fn run(raw: &str, input: &Value, sys: &dyn Sys) -> Option<String> {
    // 安い前段: push も gh も glab も無い入力は読まない (この hook は Bash のたびに走る)
    if !(raw.contains("push") || raw.contains("gh") || raw.contains("glab")) {
        return None;
    }
    let lang = match field(input, &["tool_name"]).as_str() {
        "Bash" => Lang::Bash,
        "PowerShell" => Lang::PowerShell,
        _ => return None,
    };
    let cmd = field(input, &["tool_input", "command"]);
    let cwd = field(input, &["cwd"]);
    let has = |s: &str| cmd.contains(s);
    if !(has("push")
        || (has("gh")
            && (has("pr") || has("issue") || has("release") || has("api") || has("repo")))
        || (has("glab") && (has("mr") || has("issue"))))
    {
        return None;
    }
    let mut v = Vocab::new(sys, &cwd, lang);
    let bytes = cmd.len();
    if bytes > LEX_LIMIT {
        v.long_command(bytes.div_ceil(1024), &cmd);
    } else {
        let dir = v.w.cwd.clone();
        v.scan_command(&dir, 0, &cmd, lang);
    }
    (!v.hit_sections.is_empty() || !v.block_sections.is_empty() || !v.need_sections.is_empty())
        .then(|| deny(&v.emit()))
}

/// 通す口の値
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    None,
    Skip,
    Allow,
}

/// bash の mode_of: skip・allow のほかは無し
fn mode_of(v: &str) -> Mode {
    match v {
        "skip" => Mode::Skip,
        "allow" => Mode::Allow,
        _ => Mode::None,
    }
}

/// bash の版の simple の local (dynamic scope なので、中で動く関数からも見える変数) の写し
#[derive(Clone, Default)]
struct Local {
    mode: Mode,
    env_repo: String,
    env_host: String,
    env_glhost: String,
    in_text: String,
    in_known: bool,
}

/// 行き先
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Dest {
    #[default]
    None,
    /// gh repo view で引く repo (`host/owner/repo`。空なら dir の repo)
    Github(String),
    /// 資格情報なしの curl で引く GitLab の project (host・path・scheme)
    Gitlab(String, String, String),
    /// 引かずに public (gh repo create --public・gh repo edit --visibility public)。名前
    Public(String),
    /// 引けずに、公開範囲を確かめられないもの (同じコマンドで足す remote へ押すとき)。名前とわけ
    Unknown(String, String),
}

/// 1 つのコマンドが出すもの (bash の job_*)
#[derive(Clone, Debug, Default)]
struct Job {
    label: String,
    dir: String,
    dest: Dest,
    hint: String,
    commits: Vec<String>,
    over: bool,
    texts: Vec<(String, String)>,
    files: Vec<(String, String)>,
    names: Vec<(String, String)>,
    special: Vec<String>,
    /// 確かめられないもの (読めない・同じコマンドの前の方で変えうる)。allow でだけ通す
    blocks: Vec<String>,
}

impl Job {
    fn new(label: &str, dir: &str) -> Self {
        Job {
            label: label.to_string(),
            dir: dir.to_string(),
            ..Job::default()
        }
    }

    fn is_empty(&self) -> bool {
        self.commits.is_empty()
            && !self.over
            && self.texts.is_empty()
            && self.files.is_empty()
            && self.special.is_empty()
            && self.blocks.is_empty()
    }
}

// --- 1 段目の突き合わせ (bash の matcher の awk)

/// 一覧の 1 語
struct Pattern {
    /// ASCII を小文字にした語のバイト列
    pat: Vec<u8>,
    /// 一覧の行の番号
    no: usize,
    /// 語の頭・終わりが ASCII の英数字か _ (その外側に英数字・_ が続けば当てない)
    left: bool,
    right: bool,
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'
}

/// 一覧を読む (1 行 1 語。CR を 1 つ外し、前後の空白・タブを外し、空行と # で始まる行を飛ばす)
fn load_patterns(path: &Path) -> Option<Vec<Pattern>> {
    let raw = std::fs::read(path).ok()?;
    let bytes = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw);
    let mut out = Vec::new();
    let mut lines: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    if bytes.ends_with(b"\n") {
        lines.pop();
    }
    for (i, line) in lines.iter().enumerate() {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let start = line.iter().position(|&b| b != b' ' && b != b'\t');
        let Some(start) = start else { continue };
        let end = line.iter().rposition(|&b| b != b' ' && b != b'\t').unwrap() + 1;
        let w = &line[start..end];
        if w.first() == Some(&b'#') {
            continue;
        }
        let pat = w.to_ascii_lowercase();
        let left = is_word_byte(pat[0]);
        let right = is_word_byte(pat[pat.len() - 1]);
        out.push(Pattern {
            pat,
            no: i + 1,
            left,
            right,
        });
    }
    Some(out)
}

/// s に当たる語の、一覧の行の番号 (一覧の順。語ごとに 1 つ)
fn hits(pats: &[Pattern], s: &[u8]) -> Vec<usize> {
    let t = s.to_ascii_lowercase();
    let n = t.len();
    let mut out = Vec::new();
    for p in pats {
        let m = p.pat.len();
        if m == 0 || m > n {
            continue;
        }
        let mut from = 0;
        while from + m <= n {
            let Some(i) = t[from..].windows(m).position(|w| w == p.pat.as_slice()) else {
                break;
            };
            let at = from + i;
            let before = at > 0 && is_word_byte(t[at - 1]);
            let after = at + m < n && is_word_byte(t[at + m]);
            if !(p.left && before) && !(p.right && after) {
                out.push(p.no);
                break;
            }
            from = at + 1;
        }
    }
    out
}

/// 名前の後ろに「の」をつなぐ (ASCII の印字できる字で終わる名前は空白を挟む)
fn sep(s: &str) -> &'static str {
    match s.as_bytes().last() {
        Some(b) if (0x20..=0x7e).contains(b) => " の ",
        _ => "の ",
    }
}

fn report(out: &mut Vec<(String, usize)>, pats: &[Pattern], where_: &str, s: &[u8]) {
    for no in hits(pats, s) {
        out.push((where_.to_string(), no));
    }
}

/// 文の当たり (awk の text の形: 行に分け、1 行なら場所は名前だけ、ほかは「<名前>の N 行目」)
fn scan_text(pats: &[Pattern], label: &str, text: &[u8]) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    if text.is_empty() {
        return out;
    }
    let mut recs: Vec<&[u8]> = text.split(|&b| b == b'\n').collect();
    if text.ends_with(b"\n") {
        recs.pop();
    }
    let nr = recs.len();
    for (j, r) in recs.iter().enumerate() {
        let where_ = if nr == 1 {
            label.to_string()
        } else {
            format!("{label}{}{} 行目", sep(label), j + 1)
        };
        report(&mut out, pats, &where_, r);
    }
    out
}

/// `a/P b/P` (同じパスの両側) の P。違えば空
fn gitpath(s: &[u8]) -> Vec<u8> {
    let l = s.len();
    if l < 7 || !(l - 5).is_multiple_of(2) {
        return Vec::new();
    }
    let p = (l - 5) / 2;
    if &s[..2] != b"a/" || &s[p + 2..p + 5] != b" b/" || s[2..p + 2] != s[p + 5..] {
        return Vec::new();
    }
    s[2..p + 2].to_vec()
}

/// git log の出力 (stage1_log の形) の当たり (awk の log の形)
fn scan_log(pats: &[Pattern], lines: &[String]) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut sha = String::new();
    let (mut inmsg, mut inhunk, mut secdone) = (false, false, false);
    let (mut mline, mut fileno, mut nline) = (0usize, 0usize, 0usize);
    let mut fileshow = String::new();
    let mut dpath: Vec<u8> = Vec::new();
    let hunk = |s: &str| -> usize {
        let b = s.as_bytes();
        let mut i = 0;
        while i + 1 < b.len() {
            if b[i] == b'+' && b[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                let mut n = 0usize;
                while j < b.len() && b[j].is_ascii_digit() {
                    n = n.saturating_mul(10).saturating_add((b[j] - b'0') as usize);
                    j += 1;
                }
                return n;
            }
            i += 1;
        }
        1
    };
    for line in lines {
        let lb = line.as_bytes();
        if lb.first() == Some(&0x1e) {
            sha = line[1..].chars().take(7).collect();
            inmsg = true;
            mline = 0;
            inhunk = false;
            fileno = 0;
            continue;
        }
        if inmsg {
            if let Some(i) = line.find('\u{1f}') {
                if i > 0 {
                    mline += 1;
                    let w = format!("commit {sha} の message の {mline} 行目");
                    report(&mut out, pats, &w, &lb[..i]);
                }
                inmsg = false;
                continue;
            }
            mline += 1;
            let w = format!("commit {sha} の message の {mline} 行目");
            report(&mut out, pats, &w, lb);
            continue;
        }
        if let Some(rest) = line.strip_prefix("diff --git ") {
            fileno += 1;
            inhunk = false;
            secdone = false;
            fileshow = format!("{fileno} 個目のファイル");
            dpath = gitpath(rest.as_bytes());
            continue;
        }
        let mut newfile = |p: &[u8], isnew: bool, out: &mut Vec<(String, usize)>| {
            if secdone {
                return;
            }
            secdone = true;
            let h = hits(pats, p);
            fileshow = if h.is_empty() {
                String::from_utf8_lossy(p).into_owned()
            } else {
                format!("{fileno} 個目のファイル")
            };
            if isnew {
                for no in h {
                    out.push((format!("commit {sha} の {fileno} 個目のファイルの名前"), no));
                }
            }
        };
        if !inhunk {
            if line.starts_with("new file mode ") {
                if !dpath.is_empty() {
                    let p = dpath.clone();
                    newfile(&p, true, &mut out);
                }
            } else if let Some(p) = line.strip_prefix("rename to ") {
                newfile(p.as_bytes(), true, &mut out);
            } else if let Some(p) = line.strip_prefix("copy to ") {
                newfile(p.as_bytes(), true, &mut out);
            } else if let Some(p) = line.strip_prefix("+++ b/") {
                newfile(p.as_bytes(), false, &mut out);
            } else if line.starts_with("@@ ") {
                inhunk = true;
                nline = hunk(line);
            }
            continue;
        }
        if line.starts_with("@@ ") {
            nline = hunk(line);
            continue;
        }
        match lb.first() {
            Some(b'+') => {
                let w = format!("commit {sha} の {fileshow}{}{nline} 行目", sep(&fileshow));
                report(&mut out, pats, &w, &lb[1..]);
                nline += 1;
            }
            Some(b' ') | None => nline += 1,
            _ => {}
        }
    }
    out
}

/// 当たりを「- <場所> (一覧の N 行目)」の行にする (同じものは 1 つ。cap を超えたら件数だけ)
fn hit_lines(hits: &[(String, usize)], cap: usize) -> String {
    let mut seen = HashSet::new();
    let mut lines = Vec::new();
    let mut n = 0;
    for (w, no) in hits {
        if !seen.insert((w.clone(), *no)) {
            continue;
        }
        n += 1;
        if lines.len() < cap {
            lines.push(format!("- {w} (一覧の {no} 行目)"));
        }
    }
    if n > lines.len() {
        lines.push(format!("- ほか {} 件", n - lines.len()));
    }
    lines.join("\n")
}

/// 文の印の鍵 (CRLF を LF にし、末尾の空白・タブ・CR・LF を外した文の SHA-256)
fn text_key(t: &str) -> String {
    let t = t.replace("\r\n", "\n");
    let t = t.trim_end_matches([' ', '\t', '\r', '\n']);
    hex(&Sha256::digest(t.as_bytes()))
}

/// ファイルの印の鍵 (バイトのままの SHA-256)
fn file_key(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// RFC 3986 の unreserved のほかを %XX にする (バイトごと)
fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'-') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// git の remote の URL の欄 (bash の url_parse の url_host・url_path・url_slug・url_ssh・url_scheme)
#[derive(Clone, Debug, PartialEq, Eq)]
struct Url {
    host: String,
    path: String,
    slug: String,
    ssh: bool,
    scheme: String,
}

/// git の remote の URL を分ける。手元の path・file:// は None
fn url_parse(u: &str, win: bool) -> Option<Url> {
    if u.is_empty()
        || u.starts_with("file://")
        || u.starts_with('/')
        || u.starts_with("./")
        || u.starts_with("../")
        || u.starts_with('~')
    {
        return None;
    }
    // Windows の手元の path (C:\…・C:/…・\\server\…) も届かない
    if win {
        let b = u.as_bytes();
        if u.starts_with('\\')
            || (b.len() >= 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && matches!(b[2], b'/' | b'\\'))
        {
            return None;
        }
    }
    let mut ssh = false;
    let mut scheme = "https".to_string();
    let (host, mut rest): (String, String) = if let Some((sch, after)) = u.split_once("://") {
        match sch {
            "ssh" | "git+ssh" | "ssh+git" => ssh = true,
            "http" => scheme = "http".to_string(),
            _ => {}
        }
        let hostpart = after.split('/').next().unwrap_or(after);
        let hostpart = hostpart.rsplit('@').next().unwrap_or(hostpart);
        let host = hostpart.split(':').next().unwrap_or(hostpart).to_string();
        let rest = after.split_once('/').map_or(after, |(_, r)| r).to_string();
        (host, rest)
    } else {
        // ^([^@/:]+@)?([^/:]+):(.*)$
        let (user_and_host, rest) = u.split_once(':')?;
        let host = match user_and_host.split_once('@') {
            Some((user, h)) => {
                if user.is_empty() || user.contains('/') || h.contains(['@', '/']) {
                    return None;
                }
                h
            }
            None => user_and_host,
        };
        if host.is_empty() || host.contains('/') {
            return None;
        }
        ssh = true;
        (host.to_string(), rest.to_string())
    };
    if let Some(r) = rest.strip_suffix('/') {
        rest = r.to_string();
    }
    if let Some(r) = rest.strip_suffix(".git") {
        rest = r.to_string();
    }
    if let Some(r) = rest.strip_prefix('/') {
        rest = r.to_string();
    }
    let (head, name) = rest.rsplit_once('/')?;
    let owner = head.rsplit('/').next().unwrap_or(head);
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    let host = host.to_lowercase();
    if host.is_empty() {
        return None;
    }
    Some(Url {
        host,
        slug: format!("{owner}/{name}"),
        path: rest,
        ssh,
        scheme,
    })
}

/// 長いコマンドの区切り (; & | 改行) で分けた所。bash の版の tr ';&|' '\n' と同じ
fn segments(cmd: &str) -> impl Iterator<Item = &[u8]> {
    cmd.as_bytes()
        .split(|b| matches!(b, b';' | b'&' | b'|' | b'\n'))
}

/// awk の [[:space:]] (LC_ALL=C)
fn is_space_byte(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// awk の [^[:alnum:]_.-] (LC_ALL=C) の外か (語の頭に置けない字)
fn is_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')
}

/// bash の版の long_scan の 1 つ目 `(^|[^[:alnum:]_.-])git[[:space:]]+(.*[[:space:]])?push([[:space:]]|$)` を、区切りごとに長さに比例する
/// 時間で探す
fn has_git_push(cmd: &str) -> bool {
    for seg in segments(cmd) {
        let n = seg.len();
        // 区切りの中で一番後ろの「空白の後ろの push (後ろは空白か終わり)」
        let mut last_push: Option<usize> = None;
        for q in 1..n.saturating_sub(3) {
            if &seg[q..q + 4] == b"push"
                && is_space_byte(seg[q - 1])
                && (q + 4 == n || is_space_byte(seg[q + 4]))
            {
                last_push = Some(q);
            }
        }
        let Some(lp) = last_push else {
            continue;
        };
        for p in 0..n.saturating_sub(2) {
            if &seg[p..p + 3] == b"git"
                && (p == 0 || !is_name_byte(seg[p - 1]))
                && p + 3 < n
                && is_space_byte(seg[p + 3])
                && lp >= p + 4
            {
                return true;
            }
        }
    }
    false
}

/// bash の版の long_scan の 2 つ目 `(^|[^[:alnum:]_.-])(gh[[:space:]]+(pr|issue|release|api|repo)|glab[[:space:]]+(mr|issue))([[:space:]]|$)`
fn has_publish(cmd: &str) -> bool {
    for seg in segments(cmd) {
        let n = seg.len();
        let at = |i: usize, s: &[u8]| i + s.len() <= n && &seg[i..i + s.len()] == s;
        for i in 0..n {
            if i > 0 && is_name_byte(seg[i - 1]) {
                continue;
            }
            let (tool, subs): (&[u8], &[&[u8]]) = if at(i, b"glab") {
                (b"glab", &[b"mr", b"issue"])
            } else if at(i, b"gh") {
                (b"gh", &[b"pr", b"issue", b"release", b"api", b"repo"])
            } else {
                continue;
            };
            let mut q = i + tool.len();
            if q >= n || !is_space_byte(seg[q]) {
                continue;
            }
            while q < n && is_space_byte(seg[q]) {
                q += 1;
            }
            for s in subs {
                let e = q + s.len();
                if at(q, s) && (e == n || is_space_byte(seg[e])) {
                    return true;
                }
            }
        }
    }
    false
}

/// 通す口 allow がコマンドの文字にあるか (bash の形の `PJP_PUBLIC_VOCAB=allow`・PowerShell の `$env:PJP_PUBLIC_VOCAB = 'allow'`)
fn allow_in_text(cmd: &str, lang: Lang) -> bool {
    if cmd.contains("PJP_PUBLIC_VOCAB=allow") {
        return true;
    }
    if lang != Lang::PowerShell {
        return false;
    }
    let name = "PJP_PUBLIC_VOCAB";
    let mut from = 0;
    while let Some(i) = cmd[from..].find(name) {
        let rest = cmd[from + i + name.len()..].trim_start_matches([' ', '\t']);
        if let Some(v) = rest.strip_prefix('=') {
            let v = v
                .trim_start_matches([' ', '\t'])
                .trim_start_matches(['\'', '"']);
            if v.starts_with("allow") {
                return true;
            }
        }
        from += i + name.len();
    }
    false
}

/// 読むだけと分かっているコマンド。同じコマンドの前の方にあっても、後ろの push と本文のファイルを確かめられないものにしない
// dotfiles-ref.LINT.IfChange(harmless)
const HARMLESS: &[&str] = &[
    "true",
    "false",
    ":",
    "test",
    "[",
    "ls",
    "pwd",
    "grep",
    "egrep",
    "fgrep",
    "rg",
    "head",
    "tail",
    "wc",
    "uniq",
    "cut",
    "tr",
    "jq",
    "date",
    "sleep",
    "basename",
    "dirname",
    "realpath",
    "readlink",
    "which",
    "type",
    "hash",
    "mkdir",
    "diff",
    "cmp",
    "comm",
    "column",
    "fold",
    "nl",
    "od",
    "sha256sum",
    "shasum",
    "md5sum",
    "base64",
    "stat",
    "file",
    "du",
    "df",
    "printenv",
    "id",
    "whoami",
    "hostname",
    "uname",
    "seq",
    "expr",
    "set",
    "shopt",
    "unset",
    "local",
    "declare",
    "typeset",
    "read",
    "wait",
    "trap",
];
// dotfiles-ref.LINT.ThenChange(nix/files/claude/hooks/public-vocab-guard.sh:harmless)

/// PowerShell の tool で読むだけと分かっている cmdlet と別名 (Windows だけの足し。小文字)
const PS_HARMLESS: &[&str] = &[
    "write-host",
    "test-path",
    "get-childitem",
    "gci",
    "dir",
    "select-string",
    "sls",
    "get-location",
    "get-date",
    "start-sleep",
    "out-null",
    "out-string",
    "select-object",
    "select",
    "sort-object",
    "measure-object",
    "measure",
    "convertfrom-json",
    "convertto-json",
    "format-list",
    "fl",
    "format-table",
    "ft",
    "where-object",
    "where",
    "?",
    "get-item",
    "gi",
    "resolve-path",
    "split-path",
    "join-path",
    "get-command",
    "gcm",
];

/// 印の 1 つ (`<種類> <鍵>`)
type MarkKey = String;

struct Vocab<'a> {
    w: World<'a>,
    lang: Lang,
    hit_sections: Vec<String>,
    block_sections: Vec<String>,
    need_sections: Vec<String>,
    fixes: Vec<String>,
    s1_skipped: bool,
    vis_seen: HashMap<String, (String, String, String)>,
    /// 同じコマンドの前の方で、読むだけと分からないコマンドを見た (bash の dirty)
    dirty: bool,
    /// 今の単純コマンドが、後ろの読むファイルと押す commit を変えうる (bash の cmd_dirty)
    cmd_dirty: bool,
    /// glab の行き先を決めた remote の名前 (bash の gl_remote)
    gl_remote: String,
    inh_mode: Mode,
    inh_repo: String,
    inh_host: String,
    inh_glhost: String,
    next_dir: String,
    out_text: String,
    out_known: bool,
    last_out: String,
    last_known: bool,
    deny_looked: bool,
    deny_list: Option<PathBuf>,
    deny_tried: Vec<String>,
    patterns: Vec<Pattern>,
    marks: Option<HashSet<MarkKey>>,
    marks_bad: bool,
    tools: HashMap<&'static str, Option<PathBuf>>,
}

impl<'a> Vocab<'a> {
    fn new(sys: &'a dyn Sys, cwd: &str, lang: Lang) -> Self {
        let w = World::new(sys, cwd);
        Vocab {
            inh_repo: sys.env("GH_REPO").unwrap_or_default(),
            inh_host: sys.env("GH_HOST").unwrap_or_default(),
            inh_glhost: sys.env("GITLAB_HOST").unwrap_or_default(),
            w,
            lang,
            hit_sections: Vec::new(),
            block_sections: Vec::new(),
            need_sections: Vec::new(),
            fixes: Vec::new(),
            s1_skipped: false,
            vis_seen: HashMap::new(),
            dirty: false,
            cmd_dirty: false,
            gl_remote: String::new(),
            inh_mode: Mode::None,
            next_dir: String::new(),
            out_text: String::new(),
            out_known: false,
            last_out: String::new(),
            last_known: false,
            deny_looked: false,
            deny_list: None,
            deny_tried: Vec::new(),
            patterns: Vec::new(),
            marks: None,
            marks_bad: false,
            tools: HashMap::new(),
        }
    }

    fn tool(&mut self, name: &'static str) -> Option<PathBuf> {
        let sys = self.w.sys;
        self.tools
            .entry(name)
            .or_insert_with(|| sys.which(name))
            .clone()
    }

    /// bash の mark_dirty: 後ろの単純コマンドが読むファイルと押す commit を、確かめられないものにする (前に書いたファイルの控えも)
    fn mark_dirty(&mut self) {
        self.dirty = true;
        for v in self.w.written.values_mut() {
            *v = None;
        }
    }

    /// 控えの鍵 (World と同じ。Windows はファイルの名前の大文字小文字を区別しない)
    fn wkey(&self, dir: &str, path: &str) -> String {
        let p = self.w.abs_path(dir, path, false);
        if self.w.win { p.to_lowercase() } else { p }
    }

    /// bash の read_file: 同じコマンドの前の方で書いたファイルは書いた中身 (分からなければ None)。前の方に変えうるコマンドがあれば、ほかの
    /// ファイルも None
    fn read(&self, dir: &str, path: &str) -> Option<String> {
        if let Some(v) = self.w.written.get(&self.wkey(dir, path)) {
            return v.clone();
        }
        if self.dirty {
            return None;
        }
        self.w.read_file(dir, path)
    }

    /// bash の expand_value (と expanded_bad): 語の値。`$(cat <file>)` のファイルを読めなければ bad を true にする
    fn expand(&self, dir: &str, word: &str) -> (String, bool) {
        let mut v = word.to_string();
        if let Some(name) = var_ref(word)
            && let Some(val) = self.w.vars.get(name)
        {
            v = val.clone();
        }
        let mut out = String::new();
        let mut bad = false;
        while let Some(open) = v.find(super::lex::MARK_OPEN) {
            let after = &v[open + 1..];
            let Some(close_rel) = after.find(super::lex::MARK_CLOSE) else {
                break;
            };
            out.push_str(&v[..open]);
            let path = &after[..close_rel];
            match self.read(dir, path) {
                Some(t) => out.push_str(&t),
                None => {
                    out.push_str("$(cat ");
                    out.push_str(path);
                    out.push(')');
                    bad = true;
                }
            }
            v = after[close_rel + 1..].to_string();
        }
        out.push_str(&v);
        (out, bad)
    }

    /// bash の add_value: 語の値を文として足す。中で読むファイルを読めなければ、確かめられないものとして足す
    fn add_value(&self, job: &mut Job, label: &str, dir: &str, word: &str) {
        let (t, bad) = self.expand(dir, word);
        if bad {
            job.blocks.push(format!(
                "{label} (中で読むファイルが無いか、同じコマンドの前の方で書き換えうるので、中身を確かめられない)"
            ));
        } else {
            job.texts.push((label.to_string(), t));
        }
    }

    /// bash の add_file: ファイルを足す。同じコマンドの前の方で書く・書き換えうるファイルは、確かめられないものとして足す
    fn add_file(&self, job: &mut Job, label: &str, path: String) {
        if self.dirty || self.w.written.contains_key(&self.wkey("/", &path)) {
            job.blocks.push(format!(
                "{label} (同じコマンドの前の方で書く・書き換えうるので、中身を確かめられない)"
            ));
            return;
        }
        job.files.push((label.to_string(), path));
    }

    fn add_fix(&mut self, f: &str) {
        if !self.fixes.iter().any(|x| x == f) {
            self.fixes.push(f.to_string());
        }
    }

    fn has_fix(&self, f: &str) -> bool {
        self.fixes.iter().any(|x| x == f)
    }

    /// 外のコマンドを流す (10 秒で切る)。(終わり方、stdout の行、全部の行)
    fn run_tool(
        &mut self,
        prog: PathBuf,
        args: &[&str],
        dir: &str,
    ) -> (Exit, Vec<String>, Vec<String>) {
        let run_dir = if Path::new(dir).is_dir() {
            dir.to_string()
        } else {
            self.w.cwd.clone()
        };
        let mut spec = CommandSpec::new(prog)
            .current_dir(run_dir)
            .timeout(Duration::from_secs(10))
            .stdout_only();
        for a in args {
            spec = spec.arg(a);
        }
        let mut all: Vec<String> = Vec::new();
        let r = self.w.sys.run(&spec, &mut |l| all.push(l.to_string()));
        (r.exit, r.output, all)
    }

    // --- 禁止語の一覧・印

    /// 一覧の置き場を決めて読む (PJP_PUBLIC_VOCAB_DENY → DOTFILES_PRIVATE_DIR → ghq root → ~/ghq)
    fn find_deny_list(&mut self) {
        if self.deny_looked {
            return;
        }
        self.deny_looked = true;
        let sys = self.w.sys;
        let rel = "github.com/pollenjp/dotfiles-private/public-vocab/deny.txt";
        let mut cands: Vec<String> = Vec::new();
        if let Some(v) = sys.env("PJP_PUBLIC_VOCAB_DENY") {
            if !v.is_empty() {
                cands.push(v);
            }
        } else {
            if let Some(d) = sys.env("DOTFILES_PRIVATE_DIR").filter(|d| !d.is_empty()) {
                let d = d.strip_suffix('/').unwrap_or(&d);
                cands.push(format!("{d}/public-vocab/deny.txt"));
            }
            if let Some(ghq) = self.tool("ghq") {
                let cwd = self.w.cwd.clone();
                let (exit, out, _) = self.run_tool(ghq, &["root"], &cwd);
                let root = out.join("\n").trim_end_matches('\n').to_string();
                if exit == Exit::Code(0) && !root.is_empty() {
                    let root = root.strip_suffix('/').unwrap_or(&root);
                    cands.push(format!("{root}/{rel}"));
                }
            }
            cands.push(format!("{}/ghq/{rel}", self.w.home));
        }
        for c in cands {
            if self.deny_tried.contains(&c) {
                continue;
            }
            self.deny_tried.push(c.clone());
            let p = PathBuf::from(&c);
            if p.is_file()
                && let Some(pats) = load_patterns(&p)
            {
                self.deny_list = Some(p);
                self.patterns = pats;
                break;
            }
        }
    }

    fn deny_text(&self) -> String {
        self.deny_list
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn tried_text(&self) -> String {
        if self.deny_tried.is_empty() {
            "なし".to_string()
        } else {
            self.deny_tried.join("・")
        }
    }

    fn marks_file(&self) -> PathBuf {
        let base = self
            .w
            .sys
            .env("XDG_STATE_HOME")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{}/.local/state", self.w.home));
        PathBuf::from(format!("{base}/pjp-public-vocab/marks"))
    }

    fn load_marks(&mut self) {
        if self.marks.is_some() {
            return;
        }
        let mut set = HashSet::new();
        let f = self.marks_file();
        if f.exists() {
            match std::fs::read(&f) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    for line in text.split('\n') {
                        let mut fields = line.split(' ').filter(|s| !s.is_empty());
                        if let (Some(k), Some(h)) = (fields.next(), fields.next()) {
                            set.insert(format!("{k} {h}"));
                        }
                    }
                }
                Err(_) => self.marks_bad = true,
            }
        }
        self.marks = Some(set);
    }

    fn marked(&mut self, key: &str) -> bool {
        self.load_marks();
        self.marks.as_ref().is_some_and(|m| m.contains(key))
    }

    // --- 1 段目

    /// git log の出力 (commit の message・差分) の行。git が落ちたら None
    fn log_lines(&mut self, dir: &str, shas: &[String]) -> Option<Vec<String>> {
        let gopts = vec!["-c".to_string(), "core.quotePath=false".to_string()];
        let mut all = Vec::new();
        for chunk in shas.chunks(CHUNK) {
            let mut args: Vec<&str> = vec![
                "log",
                "--no-walk=unsorted",
                "-p",
                "-M",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--no-relative",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--format=%x1e%H%n%B%x1f",
            ];
            args.extend(chunk.iter().map(String::as_str));
            args.push("--");
            let (ok, out) = self.w.git(dir, &gopts, &args);
            if !ok {
                return None;
            }
            if !out.is_empty() {
                all.extend(out.split('\n').map(str::to_string));
            }
        }
        Some(all)
    }

    /// job の出すものに 1 段目を流す。(当たり、流せなかったわけ)
    fn run_stage1(&mut self, job: &Job) -> (Vec<(String, usize)>, Option<String>) {
        let mut out = Vec::new();
        let mut fail = None;
        self.find_deny_list();
        if self.deny_list.is_none() {
            self.s1_skipped = true;
            return (out, fail);
        }
        if self.patterns.is_empty() {
            return (out, fail);
        }
        if !job.commits.is_empty() {
            match self.log_lines(&job.dir, &job.commits) {
                Some(lines) => out.extend(scan_log(&self.patterns, &lines)),
                None => fail = Some("押す commit の差分を読めない (git log が落ちた)".to_string()),
            }
        }
        for (label, t) in job.texts.iter().chain(job.names.iter()) {
            out.extend(scan_text(&self.patterns, label, t.as_bytes()));
        }
        for (label, f) in &job.files {
            let p = Path::new(f);
            if !p.is_file() {
                continue;
            }
            let Ok(file) = std::fs::File::open(p) else {
                continue;
            };
            let mut buf = Vec::new();
            use std::io::Read;
            if file.take(FILE_SCAN).read_to_end(&mut buf).is_err() {
                continue;
            }
            buf.retain(|&b| b != 0);
            out.extend(scan_text(&self.patterns, label, &buf));
        }
        (out, fail)
    }

    /// 「<40 桁> <件名>」の組
    fn commit_subjects(&mut self, dir: &str, shas: &[String]) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for chunk in shas.chunks(CHUNK) {
            let mut args: Vec<&str> = vec!["log", "--no-walk=unsorted", "--format=%H %s"];
            args.extend(chunk.iter().map(String::as_str));
            args.push("--");
            for line in self.w.git_lines(dir, &[], &args) {
                if line.is_empty() {
                    continue;
                }
                let (sha, subj) = line.split_once(' ').unwrap_or((line.as_str(), ""));
                out.push((sha.to_string(), subj.to_string()));
            }
        }
        out
    }

    /// 印の無い出すものを「- …」の行にする (commit は 10 個まで)。検査して印を付けられるものがあれば check、読めないファイルがあれば
    /// nofile、印を付けられない操作 (special) があれば ask を fixes に足す (止める文のどうするかを、emit がこれで選ぶ)
    fn need_lines(&mut self, job: &Job) -> String {
        let mut lines: Vec<String> = Vec::new();
        let todo: Vec<String> = job
            .commits
            .iter()
            .filter(|s| !self.marked(&format!("commit {s}")))
            .cloned()
            .collect();
        if !todo.is_empty() {
            self.add_fix("check");
            let shown: Vec<String> = todo.iter().take(10).cloned().collect();
            for (sha, subj) in self.commit_subjects(&job.dir, &shown) {
                let short: String = sha.chars().take(7).collect();
                lines.push(format!("- commit {short}「{subj}」"));
            }
            if todo.len() > 10 {
                lines.push(format!("- ほか {} 個の commit", todo.len() - 10));
            }
        }
        for (label, t) in &job.texts {
            let k = text_key(t);
            if !self.marked(&format!("text {k}")) {
                lines.push(format!("- {label} (印の鍵 text:{})", &k[..12]));
                self.add_fix("check");
                self.add_fix("text");
            }
        }
        for (label, f) in &job.files {
            let p = Path::new(f);
            match (p.is_file(), file_key(p)) {
                (true, Some(k)) => {
                    if !self.marked(&format!("file {k}")) {
                        lines.push(format!("- {label} (印の鍵 file:{})", &k[..12]));
                        self.add_fix("check");
                    }
                }
                _ => {
                    lines.push(format!("- {label} (ファイルを読めない)"));
                    self.add_fix("nofile");
                }
            }
        }
        for s in &job.special {
            lines.push(format!("- {s}"));
            self.add_fix("ask");
        }
        lines.join("\n")
    }

    /// job の出すものを、行き先が public (か公開範囲を引けない) なら 1 段目と印で確かめ、止める理由の節を足す
    fn check_job(&mut self, job: &Job, mode: Mode) {
        if job.is_empty() || mode == Mode::Allow {
            return;
        }
        let (vis, vis_name, why) = match &job.dest {
            Dest::Github(target) => self.visibility(&job.dir, target),
            Dest::Gitlab(host, path, scheme) => self.gl_visibility(host, path, scheme),
            Dest::Public(name) => ("PUBLIC".to_string(), name.clone(), String::new()),
            Dest::Unknown(name, why) => (String::new(), name.clone(), why.clone()),
            Dest::None => return,
        };
        if vis == "PRIVATE" || vis == "INTERNAL" {
            return;
        }
        let name = if !vis_name.is_empty() {
            vis_name
        } else if !job.hint.is_empty() {
            job.hint.clone()
        } else {
            "この dir の repo".to_string()
        };
        let desc = if vis == "PUBLIC" {
            "public な repo".to_string()
        } else {
            format!("公開範囲を確かめられない: {why}")
        };
        let head = format!("{} → {name} ({desc}):", job.label);
        if job.over {
            self.block_sections.push(format!(
                "{head}\n- 押す commit が 1000 個を超える (1 段目も 2 段目も流しきれない)"
            ));
            self.add_fix("over");
            return;
        }
        if !job.blocks.is_empty() {
            let lines: Vec<String> = job.blocks.iter().map(|b| format!("- {b}")).collect();
            self.block_sections
                .push(format!("{head}\n{}", lines.join("\n")));
            self.add_fix("unread");
            return;
        }
        let (hits, fail) = self.run_stage1(job);
        if let Some(f) = fail {
            self.block_sections.push(format!("{head}\n- {f}"));
            self.add_fix("s1fail");
        }
        if !hits.is_empty() {
            self.hit_sections
                .push(format!("{head}\n{}", hit_lines(&hits, 20)));
        }
        if mode == Mode::Skip {
            return;
        }
        let need = self.need_lines(job);
        if !need.is_empty() {
            self.need_sections.push(format!("{head}\n{need}"));
            if vis != "PUBLIC" {
                self.add_fix("vis");
            }
        }
    }

    // --- 公開範囲

    /// dir の repo の remote の owner/repo
    fn remote_slugs(&mut self, dir: &str) -> Vec<String> {
        let mut out = Vec::new();
        for r in self.w.git_lines(dir, &[], &["remote"]) {
            if r.is_empty() {
                continue;
            }
            let (ok, u) = self.w.git(dir, &[], &["remote", "get-url", &r]);
            if ok && let Some(p) = url_parse(&u, self.w.win) {
                out.push(p.slug);
            }
        }
        out
    }

    fn first_slug(&mut self, dir: &str) -> String {
        self.remote_slugs(dir)
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    /// GitHub の公開範囲を (PUBLIC・PRIVATE・INTERNAL か空、owner/repo、引けなかったわけ) で返す。同じ repo は 1 回の実行で 1 回だけ引く
    fn visibility(&mut self, dir: &str, target: &str) -> (String, String, String) {
        let key = if target.is_empty() {
            format!("dir:{dir}")
        } else {
            target.to_string()
        };
        if let Some(v) = self.vis_seen.get(&key) {
            return v.clone();
        }
        let result = self.lookup_visibility(dir, target);
        self.vis_seen.insert(key, result.clone());
        result
    }

    fn lookup_visibility(&mut self, dir: &str, target: &str) -> (String, String, String) {
        let Some(gh) = self.tool("gh") else {
            return (
                String::new(),
                String::new(),
                "gh が見つからない".to_string(),
            );
        };
        if target.is_empty() && dir.starts_with(FOREIGN) {
            return (
                String::new(),
                String::new(),
                "WSL の中の repo は Windows の hook から確かめられない".to_string(),
            );
        }
        let mut args: Vec<&str> = vec!["repo", "view"];
        if !target.is_empty() {
            args.push(target);
        }
        args.extend(["--json", "nameWithOwner,visibility"]);
        let (exit, output, all) = self.run_tool(gh, &args, dir);
        match exit {
            Exit::TimedOut => (
                String::new(),
                String::new(),
                "gh が 10 秒で返らなかった".to_string(),
            ),
            Exit::Code(0) => {
                let v: Option<Value> = serde_json::from_str(output.join("\n").trim()).ok();
                let vis = v
                    .as_ref()
                    .and_then(|v| v.get("visibility"))
                    .and_then(Value::as_str)
                    .map(str::to_ascii_uppercase)
                    .unwrap_or_default();
                let name = v
                    .as_ref()
                    .and_then(|v| v.get("nameWithOwner"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let why = if vis.is_empty() {
                    "gh の出力を読めない".to_string()
                } else {
                    String::new()
                };
                (vis, name, why)
            }
            other => (
                String::new(),
                String::new(),
                fail_why("gh", &other, &output, &all),
            ),
        }
    }

    /// GitLab の project を資格情報なしで引く。200 なら PUBLIC、401・404 なら PRIVATE (public でない)、403 (前に置いた CDN などが断る
    /// ことがある) とほかは空とわけ
    fn gl_visibility(&mut self, host: &str, path: &str, scheme: &str) -> (String, String, String) {
        let key = format!("gl:{host}/{path}");
        if let Some(v) = self.vis_seen.get(&key) {
            return v.clone();
        }
        let result = match self.tool("curl") {
            None => (
                String::new(),
                path.to_string(),
                "curl が見つからない".to_string(),
            ),
            Some(curl) => {
                let url = format!("{scheme}://{host}/api/v4/projects/{}", urlencode(path));
                let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
                let cwd = self.w.cwd.clone();
                let (exit, output, all) = self.run_tool(
                    curl,
                    &[
                        "-q",
                        "-sS",
                        "-o",
                        null,
                        "-w",
                        "%{http_code}",
                        "--max-time",
                        "10",
                        url.as_str(),
                    ],
                    &cwd,
                );
                let code = output.join("\n");
                match exit {
                    Exit::Code(0) => match code.trim() {
                        "200" => ("PUBLIC".to_string(), path.to_string(), String::new()),
                        "401" | "404" => ("PRIVATE".to_string(), path.to_string(), String::new()),
                        c => (
                            String::new(),
                            path.to_string(),
                            format!("GitLab の API が HTTP {c} を返した"),
                        ),
                    },
                    Exit::TimedOut => (
                        String::new(),
                        path.to_string(),
                        "curl が 10 秒で返らなかった".to_string(),
                    ),
                    other => (
                        String::new(),
                        path.to_string(),
                        fail_why("curl", &other, &output, &all),
                    ),
                }
            }
        };
        self.vis_seen.insert(key, result.clone());
        result
    }

    /// ssh の別名の本当の host 名 (ssh -G の hostname)。引けなければそのまま
    fn ssh_host(&mut self, h: &str) -> String {
        if let Some(ssh) = self.tool("ssh") {
            let cwd = self.w.cwd.clone();
            let (exit, output, _) = self.run_tool(ssh, &["-G", h], &cwd);
            if exit == Exit::Code(0) {
                for line in output {
                    if let Some(v) = line.strip_prefix("hostname ") {
                        return v.to_string();
                    }
                }
            }
        }
        h.to_string()
    }

    /// 行き先の種類 (github・gitlab・空) と、別名を解いた host
    fn classify(&mut self, host: &str, ssh: bool) -> (String, String) {
        let mut h = host.to_lowercase();
        if ssh && h != "github.com" && h != "ssh.github.com" && h != "gitlab.com" {
            h = self.ssh_host(&h).to_lowercase();
        }
        match h.as_str() {
            "github.com" | "www.github.com" | "ssh.github.com" => {
                ("github".to_string(), "github.com".to_string())
            }
            _ if h.contains("gitlab") => ("gitlab".to_string(), h),
            _ => (String::new(), h),
        }
    }

    // --- gh

    /// gh の -R・GH_REPO の値から (名前の目安、公開範囲を引く repo)
    fn gh_target(v: &str, env_host: &str) -> (String, String) {
        let v = v.strip_suffix('/').unwrap_or(v);
        let (host, slug) = if v.matches('/').count() >= 2 {
            let (h, s) = v.split_once('/').unwrap();
            (h.to_string(), s.to_string())
        } else {
            let h = if env_host.is_empty() {
                "github.com"
            } else {
                env_host
            };
            (h.to_string(), v.to_string())
        };
        (slug.clone(), format!("{}/{slug}", host.to_lowercase()))
    }

    /// gh repo set-default が書く remote.<名前>.gh-resolved
    fn gh_default(&mut self, dir: &str) -> Option<(String, String)> {
        for line in self.w.git_lines(
            dir,
            &[],
            &["config", "--get-regexp", "^remote\\..*\\.gh-resolved$"],
        ) {
            let line = line.trim_start();
            let (key, val) = match line.split_once([' ', '\t']) {
                Some((k, v)) => (k, v.trim()),
                None => (line, ""),
            };
            let name = key.strip_prefix("remote.").unwrap_or(key);
            let name = name.strip_suffix(".gh-resolved").unwrap_or(name);
            let (ok, u) = self.w.git(dir, &[], &["remote", "get-url", name]);
            let u = if ok { u } else { String::new() };
            if val == "base" {
                let Some(p) = url_parse(&u, self.w.win) else {
                    continue;
                };
                return Some((p.slug.clone(), format!("{}/{}", p.host, p.slug)));
            } else if val.contains('/') {
                let host =
                    url_parse(&u, self.w.win).map_or_else(|| "github.com".to_string(), |p| p.host);
                return Some((val.to_string(), format!("{host}/{val}")));
            }
        }
        None
    }

    /// gh のコマンドの行き先 (引数の URL → -R → GH_REPO → gh repo set-default → dir の repo)
    fn gh_dest(
        &mut self,
        job: &mut Job,
        dir: &str,
        arg: Option<(String, String)>,
        repo_flag: &str,
        l: &Local,
    ) {
        job.dir = dir.to_string();
        let (hint, target) = if let Some((host, repo)) = arg {
            (repo.clone(), format!("{host}/{repo}"))
        } else if !repo_flag.is_empty() {
            Self::gh_target(repo_flag, &l.env_host)
        } else if !l.env_repo.is_empty() {
            Self::gh_target(&l.env_repo, &l.env_host)
        } else if let Some(v) = self.gh_default(dir) {
            v
        } else {
            (self.first_slug(dir), String::new())
        };
        job.hint = hint;
        job.dest = Dest::Github(target);
    }

    /// 本文のファイル (- は stdin) を読んで足す。読めなければ、確かめられないものとして足す
    fn add_body(&self, job: &mut Job, label: &str, dir: &str, f: &str, l: &Local) {
        if f == "-" || f == "/dev/stdin" {
            if l.in_known {
                job.texts.push((label.to_string(), l.in_text.clone()));
            } else {
                job.blocks.push(format!(
                    "{label} (stdin の中身を読めないので、確かめられない。ファイルに書いて渡す)"
                ));
            }
        } else if let Some(t) = self.read(dir, f) {
            job.texts.push((label.to_string(), t));
        } else {
            job.blocks.push(format!(
                "{label} (ファイルが無いか、同じコマンドの前の方で書き換えうるので、中身を確かめられない)"
            ));
        }
    }

    /// gh pr|issue のタイトル・本文 (読み方は xref-guard の gh_cmd と同じ)
    fn gh_texts(&mut self, dir: &str, args: &[String], l: &Local) {
        let kind = format!(
            "{} {}",
            args.first().map_or("", String::as_str),
            args.get(1).map_or("", String::as_str)
        );
        let mut head_t = "タイトル";
        let mut head_b = "本文";
        let (vshort, vlong): (&str, &[&str]) = match kind.as_str() {
            "pr create" => (
                "tbFRBHalmprT",
                &[
                    "title",
                    "body",
                    "body-file",
                    "repo",
                    "base",
                    "head",
                    "assignee",
                    "label",
                    "milestone",
                    "project",
                    "reviewer",
                    "template",
                    "recover",
                ],
            ),
            "pr edit" => (
                "tbFRBm",
                &[
                    "title",
                    "body",
                    "body-file",
                    "repo",
                    "base",
                    "milestone",
                    "add-assignee",
                    "remove-assignee",
                    "add-label",
                    "remove-label",
                    "add-project",
                    "remove-project",
                    "add-reviewer",
                    "remove-reviewer",
                ],
            ),
            "pr comment" | "issue comment" => {
                head_b = "コメント";
                ("bFR", &["body", "body-file", "repo"])
            }
            "pr review" => {
                head_b = "review の本文";
                ("bFR", &["body", "body-file", "repo"])
            }
            "pr merge" => {
                head_t = "merge の commit の件名";
                head_b = "merge の commit の本文";
                (
                    "tbFRA",
                    &[
                        "subject",
                        "body",
                        "body-file",
                        "repo",
                        "match-head-commit",
                        "author-email",
                    ],
                )
            }
            "issue create" => (
                "tbFRalmpT",
                &[
                    "title",
                    "body",
                    "body-file",
                    "repo",
                    "assignee",
                    "label",
                    "milestone",
                    "project",
                    "template",
                    "recover",
                ],
            ),
            "issue edit" => (
                "tbFRm",
                &[
                    "title",
                    "body",
                    "body-file",
                    "repo",
                    "milestone",
                    "add-assignee",
                    "remove-assignee",
                    "add-label",
                    "remove-label",
                    "add-project",
                    "remove-project",
                ],
            ),
            "pr close" | "pr reopen" | "issue reopen" => {
                head_b = "コメント";
                ("cR", &["comment", "repo"])
            }
            "issue close" => {
                head_b = "コメント";
                ("crR", &["comment", "reason", "repo"])
            }
            _ => return,
        };
        let a: Vec<String> = args.iter().skip(2).cloned().collect();
        let mut dry = false;
        let mut title: Option<String> = None;
        let mut body: Option<String> = None;
        let mut body_file: Option<String> = None;
        let mut repo_flag = String::new();
        let mut arg_repo: Option<(String, String)> = None;
        let mut flag = |name: &str, v: String| match name {
            "t" | "title" | "subject" => title = Some(v),
            "b" | "body" | "c" | "comment" => body = Some(v),
            "F" | "body-file" => body_file = Some(v),
            "R" | "repo" => repo_flag = v,
            _ => {}
        };
        let mut i = 0;
        while i < a.len() {
            let x = a[i].as_str();
            if x == "--" {
                break;
            } else if x == "--dry-run" {
                dry = true;
            } else if let Some(rest) = x.strip_prefix("--") {
                if let Some((n, v)) = rest.split_once('=') {
                    flag(n, v.to_string());
                } else if vlong.contains(&rest) {
                    flag(rest, a.get(i + 1).cloned().unwrap_or_default());
                    i += 1;
                }
            } else if x.len() >= 2 && x.starts_with('-') {
                let cs: Vec<char> = x.chars().collect();
                for k in 1..cs.len() {
                    let c = cs[k];
                    if !vshort.contains(c) {
                        continue;
                    }
                    let mut v: String = cs[k + 1..].iter().collect();
                    if v.is_empty() {
                        v = a.get(i + 1).cloned().unwrap_or_default();
                        i += 1;
                    }
                    let v = v.strip_prefix('=').map(str::to_string).unwrap_or(v);
                    flag(&c.to_string(), v);
                    break;
                }
            } else if let Some(p) = pr_url(x) {
                arg_repo = Some(p);
            }
            i += 1;
        }
        // gh pr create --dry-run は PR を作らない
        if kind == "pr create" && dry {
            return;
        }
        let mut job = Job::new(&format!("gh {kind}"), dir);
        self.gh_dest(&mut job, dir, arg_repo, &repo_flag, l);
        if let Some(t) = title {
            self.add_value(&mut job, head_t, dir, &t);
        }
        if let Some(b) = body {
            self.add_value(&mut job, head_b, dir, &b);
        }
        if let Some(f) = body_file {
            self.add_body(&mut job, head_b, dir, &f, l);
        }
        self.check_job(&job, l.mode);
    }

    /// gh release create・edit・upload のタイトル・notes・asset
    fn gh_release(&mut self, dir: &str, args: &[String], l: &Local) {
        let sub = args.get(1).cloned().unwrap_or_default();
        let vlong = [
            "title",
            "notes",
            "notes-file",
            "repo",
            "target",
            "discussion-category",
            "notes-start-tag",
            "tag",
        ];
        let a: Vec<String> = args.iter().skip(2).cloned().collect();
        let (mut title, mut notes, mut nfile) = (None, None, None);
        let mut repo_flag = String::new();
        let mut pos: Vec<String> = Vec::new();
        let mut set = |name: &str, v: String| match name {
            "title" | "t" => title = Some(v),
            "notes" | "n" => notes = Some(v),
            "notes-file" | "F" => nfile = Some(v),
            "repo" | "R" => repo_flag = v,
            _ => {}
        };
        let mut i = 0;
        while i < a.len() {
            let x = a[i].as_str();
            if x == "--" {
                pos.extend(a[i + 1..].iter().cloned());
                break;
            } else if let Some(rest) = x.strip_prefix("--") {
                if let Some((n, v)) = rest.split_once('=') {
                    set(n, v.to_string());
                } else if vlong.contains(&rest) {
                    set(rest, a.get(i + 1).cloned().unwrap_or_default());
                    i += 1;
                }
            } else if x.len() >= 2 && x.starts_with('-') {
                let c = x.chars().nth(1).unwrap_or(' ');
                if "tnFR".contains(c) {
                    let mut v: String = x.chars().skip(2).collect();
                    if v.is_empty() {
                        v = a.get(i + 1).cloned().unwrap_or_default();
                        i += 1;
                    }
                    let v = v.strip_prefix('=').map(str::to_string).unwrap_or(v);
                    set(&c.to_string(), v);
                }
            } else {
                pos.push(x.to_string());
            }
            i += 1;
        }
        let mut job = Job::new(&format!("gh release {sub}"), dir);
        self.gh_dest(&mut job, dir, None, &repo_flag, l);
        if let Some(t) = title {
            self.add_value(&mut job, "release のタイトル", dir, &t);
        }
        if let Some(n) = notes {
            self.add_value(&mut job, "notes", dir, &n);
        }
        if let Some(f) = nfile {
            self.add_body(&mut job, "notes", dir, &f, l);
        }
        if sub != "edit" {
            for (n, x) in pos.iter().skip(1).enumerate() {
                let n = n + 1;
                let mut f = self.w.abs_path(dir, x, false);
                let mut label = String::new();
                if !Path::new(&f).exists()
                    && let Some((p, lab)) = x.split_once('#')
                {
                    label = lab.to_string();
                    f = self.w.abs_path(dir, p, false);
                }
                let base = f.rsplit('/').next().unwrap_or(&f).to_string();
                self.add_file(&mut job, &format!("asset の {n} 個目"), f);
                let name = if label.is_empty() {
                    base
                } else {
                    format!("{base} {label}")
                };
                job.names.push((format!("asset の {n} 個目の名前"), name));
            }
        }
        self.check_job(&job, l.mode);
    }

    /// gh api (REST) で repos/<owner>/<repo>/… へ書くもの (POST・PUT・PATCH) のフィールドと --input
    fn gh_api(&mut self, dir: &str, args: &[String], l: &Local) {
        let a: Vec<String> = args.iter().skip(1).cloned().collect();
        let mut method = String::new();
        let mut endpoint = String::new();
        let mut host = String::new();
        let mut input: Option<String> = None;
        let mut fields: Vec<(bool, String)> = Vec::new();
        let mut i = 0;
        while i < a.len() {
            let x = a[i].as_str();
            match x {
                "-X" | "--method" => {
                    method = a.get(i + 1).cloned().unwrap_or_default();
                    i += 1;
                }
                _ if x.starts_with("--method=") => method = x["--method=".len()..].to_string(),
                _ if x.starts_with("-X") && x.len() > 2 => method = x[2..].to_string(),
                "-f" | "--raw-field" | "-F" | "--field" => {
                    fields.push((
                        x == "-F" || x == "--field",
                        a.get(i + 1).cloned().unwrap_or_default(),
                    ));
                    i += 1;
                }
                _ if x.starts_with("--raw-field=") => {
                    fields.push((false, x["--raw-field=".len()..].to_string()));
                }
                _ if x.starts_with("--field=") => {
                    fields.push((true, x["--field=".len()..].to_string()));
                }
                _ if (x.starts_with("-f") || x.starts_with("-F")) && x.len() > 2 => {
                    fields.push((x.starts_with("-F"), x[2..].to_string()));
                }
                "--input" => {
                    input = Some(a.get(i + 1).cloned().unwrap_or_default());
                    i += 1;
                }
                _ if x.starts_with("--input=") => input = Some(x["--input=".len()..].to_string()),
                "--hostname" => {
                    host = a.get(i + 1).cloned().unwrap_or_default();
                    i += 1;
                }
                _ if x.starts_with("--hostname=") => host = x["--hostname=".len()..].to_string(),
                "-H" | "--header" | "-q" | "--jq" | "-t" | "--template" | "--cache" | "-p"
                | "--preview" => i += 1,
                _ if x.starts_with('-') => {}
                _ => {
                    if endpoint.is_empty() {
                        endpoint = x.to_string();
                    }
                }
            }
            i += 1;
        }
        if method.is_empty() {
            method = if !fields.is_empty() || input.is_some() {
                "POST".to_string()
            } else {
                "GET".to_string()
            };
        }
        let method = method.to_uppercase();
        if !matches!(method.as_str(), "POST" | "PUT" | "PATCH") {
            return;
        }
        let ep = endpoint
            .strip_prefix("https://api.github.com/")
            .unwrap_or(&endpoint);
        let ep = ep.strip_prefix("https://uploads.github.com/").unwrap_or(ep);
        let ep = ep.strip_prefix('/').unwrap_or(ep);
        let ep: String = ep.chars().take_while(|c| !matches!(c, '?' | '#')).collect();
        let mut public = false;
        let mut private = false;
        for (_, kv) in &fields {
            match kv.as_str() {
                "visibility=public" | "private=false" => public = true,
                "visibility=private" | "visibility=internal" | "private=true" => private = true,
                _ => {}
            }
        }
        let mut job = Job::new("gh api", dir);
        let parts: Vec<&str> = ep.split('/').collect();
        let repo_only = parts.len() == 3 || (parts.len() == 4 && parts[3].is_empty());
        if parts.first() == Some(&"repos")
            && repo_only
            && !parts[1].is_empty()
            && !parts[2].is_empty()
            && method != "POST"
            && public
        {
            // repo の設定を書き換えて public にする
            job.dest = Dest::Public(format!("{}/{}", parts[1], parts[2]));
            job.special.push("repo を public にする (今までの全部の commit・issue・PR が公開される。印を付けられないので、いつも聞く)".to_string());
        } else if ep == "user/repos"
            || (parts.len() == 3
                && parts[0] == "orgs"
                && !parts[1].is_empty()
                && parts[2] == "repos")
        {
            // repo を作る。private を渡さなければ public で作られる
            if private {
                return;
            }
            job.dest = Dest::Public("新しい repo".to_string());
        } else if parts.first() == Some(&"repos")
            && parts.len() >= 3
            && !parts[1].is_empty()
            && !parts[2].is_empty()
        {
            let pair = format!("{}/{}", parts[1], parts[2]);
            if pair.contains('{') || pair.contains(":owner") || pair.contains(":repo") {
                self.gh_dest(&mut job, dir, None, "", l);
            } else {
                job.hint = pair.clone();
                let h = if !host.is_empty() {
                    host
                } else if !l.env_host.is_empty() {
                    l.env_host.clone()
                } else {
                    "github.com".to_string()
                };
                job.dest = Dest::Github(format!("{}/{pair}", h.to_lowercase()));
            }
        } else {
            return;
        }
        for (typed, kv) in fields {
            // repo を public にする欄は special が伝える (値に、検査する語は無い)
            if !job.special.is_empty()
                && matches!(kv.as_str(), "visibility=public" | "private=false")
            {
                continue;
            }
            let (k, v) = kv.split_once('=').unwrap_or((kv.as_str(), kv.as_str()));
            if typed && let Some(p) = v.strip_prefix('@') {
                if p == "-" {
                    self.add_body(&mut job, &format!("フィールド {k}"), dir, "-", l);
                } else {
                    let f = self.w.abs_path(dir, p, false);
                    self.add_file(&mut job, &format!("フィールド {k} のファイル"), f);
                }
            } else {
                self.add_value(&mut job, &format!("フィールド {k}"), dir, v);
            }
        }
        if let Some(f) = input {
            if f == "-" {
                self.add_body(&mut job, "--input (stdin)", dir, "-", l);
            } else {
                let p = self.w.abs_path(dir, &f, false);
                self.add_file(&mut job, "--input のファイル", p);
            }
        }
        self.check_job(&job, l.mode);
    }

    /// bash の push_commits: 押す commit (1000 個まで。超えたら over)。押す先の remote の追跡 ref から辿れる commit は数えない。ほかの remote
    /// の追跡 ref から辿れる commit は、その remote が public と分かったときだけ数えない (private な remote に先に押しただけの commit は、
    /// public には無い)。ほかの remote の公開範囲は、押す先の remote だけを外して残る commit があるときだけ引く
    fn push_commits(
        &mut self,
        dir: &str,
        gopts: &[String],
        dest: &str,
        revs: &[String],
    ) -> (Vec<String>, bool) {
        if revs.is_empty() {
            return (Vec::new(), false);
        }
        let mut excl: Vec<String> = Vec::new();
        if !dest.is_empty() {
            excl.push(format!("--remotes={dest}"));
        }
        let max = format!("--max-count={}", MAX_COMMITS + 1);
        let list = |this: &mut Self, excl: &[String]| -> Vec<String> {
            let mut args: Vec<&str> = vec!["rev-list", &max];
            args.extend(revs.iter().map(String::as_str));
            args.push("--not");
            args.extend(excl.iter().map(String::as_str));
            args.push("--");
            this.w.git_lines(dir, gopts, &args)
        };
        let mut commits = list(self, &excl);
        if commits.is_empty() {
            return (commits, false);
        }
        let mut more: Vec<String> = Vec::new();
        for r in self.w.git_lines(dir, gopts, &["remote"]) {
            if r.is_empty() || r == dest {
                continue;
            }
            let pat = format!("refs/remotes/{r}/");
            if self
                .w
                .git_lines(dir, gopts, &["for-each-ref", "--count=1", &pat])
                .is_empty()
            {
                continue;
            }
            let (ok, u) = self.w.git(dir, gopts, &["remote", "get-url", &r]);
            if !ok {
                continue;
            }
            let Some(p) = url_parse(&u, self.w.win) else {
                continue;
            };
            let (kind, host) = self.classify(&p.host, p.ssh);
            let vis = match kind.as_str() {
                "github" => self.visibility(dir, &format!("{host}/{}", p.slug)).0,
                "gitlab" => self.gl_visibility(&host, &p.path, &p.scheme).0,
                _ => continue,
            };
            if vis == "PUBLIC" {
                more.push(format!("--remotes={r}"));
            }
        }
        if !more.is_empty() {
            excl.extend(more);
            commits = list(self, &excl);
        }
        let over = commits.len() > MAX_COMMITS;
        commits.truncate(MAX_COMMITS);
        (commits, over)
    }

    /// bash の commits_of: dir の HEAD を押すときの commit。同じコマンドの前の方に変えうるコマンドがあれば、確かめられないものとして足す
    fn commits_of(&mut self, job: &mut Job, dir: &str, dest: &str, l: &Local) {
        job.commits.clear();
        if dir.starts_with(FOREIGN) || !Path::new(dir).is_dir() || l.mode == Mode::Allow {
            return;
        }
        if self.dirty {
            job.blocks.push("押す commit (同じコマンドの前の方のコマンドが、押す commit や branch を変えうるので、hook が走る時点では確かめられない)".to_string());
            return;
        }
        let (commits, over) = self.push_commits(dir, &[], dest, &["HEAD".to_string()]);
        job.commits = commits;
        job.over = over;
    }

    /// gh repo create --public (説明・--template・--push の commit) と gh repo edit (--visibility public・-d)
    fn gh_repo(&mut self, dir: &str, args: &[String], l: &Local) {
        let sub = args.get(1).cloned().unwrap_or_default();
        let vlong = [
            "description",
            "source",
            "remote",
            "homepage",
            "team",
            "template",
            "gitignore",
            "license",
            "visibility",
            "add-topic",
            "remove-topic",
            "default-branch",
        ];
        let a: Vec<String> = args.iter().skip(2).cloned().collect();
        let (mut public, mut push) = (false, false);
        let mut src = String::new();
        let mut desc: Option<String> = None;
        let mut visibility = String::new();
        let mut template = String::new();
        let mut pos: Vec<String> = Vec::new();
        let mut i = 0;
        while i < a.len() {
            let x = a[i].as_str();
            match x {
                "--public" => public = true,
                _ if x.starts_with("--public=") => {
                    let v = &x["--public=".len()..];
                    if v == "true" || v == "1" {
                        public = true;
                    }
                }
                "--push" => push = true,
                "-p" | "--template" => {
                    template = a.get(i + 1).cloned().unwrap_or_default();
                    i += 1;
                }
                _ if x.starts_with("--template=") => {
                    template = x["--template=".len()..].to_string()
                }
                "-d" | "--description" => {
                    desc = Some(a.get(i + 1).cloned().unwrap_or_default());
                    i += 1;
                }
                _ if x.starts_with("--description=") => {
                    desc = Some(x["--description=".len()..].to_string());
                }
                "-s" | "--source" => {
                    src = a.get(i + 1).cloned().unwrap_or_default();
                    i += 1;
                }
                _ if x.starts_with("--source=") => src = x["--source=".len()..].to_string(),
                "--visibility" => {
                    visibility = a.get(i + 1).cloned().unwrap_or_default();
                    i += 1;
                }
                _ if x.starts_with("--visibility=") => {
                    visibility = x["--visibility=".len()..].to_string();
                }
                _ if x.starts_with("--") && x.contains('=') => {}
                _ if x.starts_with("--") => {
                    if vlong.contains(&&x[2..]) {
                        i += 1;
                    }
                }
                "-r" | "-h" | "-t" | "-g" | "-l" => i += 1,
                _ if x.starts_with('-') => {}
                _ => pos.push(x.to_string()),
            }
            i += 1;
        }
        let mut job = Job::new(&format!("gh repo {sub}"), dir);
        if sub == "create" {
            if !public {
                return;
            }
            job.dest = Dest::Public(
                pos.first()
                    .cloned()
                    .unwrap_or_else(|| "新しい repo".to_string()),
            );
            if let Some(d) = &desc {
                self.add_value(&mut job, "repo の説明", dir, d);
            }
            if !template.is_empty() {
                job.special.push("テンプレートの repo の中身が public な repo に写る (印を付けられないので、いつも聞く)".to_string());
            }
            if push {
                let s = if src.is_empty() { "." } else { src.as_str() };
                job.dir = self.w.abs_path(dir, s, false);
                let d = job.dir.clone();
                self.commits_of(&mut job, &d, "", l);
            }
        } else {
            let target = pos.first().cloned().unwrap_or_default();
            if visibility.eq_ignore_ascii_case("public") {
                let name = if target.is_empty() {
                    self.first_slug(dir)
                } else {
                    target
                };
                job.dest = Dest::Public(name);
                job.special.push("repo を public にする (今までの全部の commit・issue・PR が公開される。印を付けられないので、いつも聞く)".to_string());
            } else {
                self.gh_dest(&mut job, dir, None, &target, l);
            }
            if let Some(d) = &desc {
                self.add_value(&mut job, "repo の説明", dir, d);
            }
        }
        self.check_job(&job, l.mode);
    }

    /// bash の gh_main: gh の出すコマンドを見る。手元のファイルや branch を書くもの (pr checkout・repo clone・download など) は cmd_dirty
    fn gh_main(&mut self, dir: &str, args: &[String], l: &Local) {
        let a0 = args.first().map_or("", String::as_str).to_string();
        let mut a1 = args.get(1).map_or("", String::as_str).to_string();
        if a1 == "new" {
            a1 = "create".to_string();
        }
        let mut norm: Vec<String> = vec![a0.clone(), a1.clone()];
        norm.extend(args.iter().skip(2).cloned());
        match (a0.as_str(), a1.as_str()) {
            ("pr", "create" | "edit" | "comment" | "review" | "merge" | "close" | "reopen")
            | ("issue", "create" | "edit" | "comment" | "close" | "reopen") => {
                self.gh_texts(dir, &norm, l)
            }
            ("release", "create" | "edit" | "upload") => self.gh_release(dir, &norm, l),
            ("repo", "create" | "edit") => self.gh_repo(dir, &norm, l),
            ("pr", "checkout")
            | ("repo", "clone" | "sync")
            | ("release", "download")
            | ("run", "download")
            | ("gist", "clone") => self.cmd_dirty = true,
            ("api", _) => self.gh_api(dir, args, l),
            _ => {}
        }
    }

    // --- glab

    /// GitLab の行き先 (-R の URL か path (host は GITLAB_HOST か gitlab.com)、無ければ dir の origin か、最初の GitLab の remote)。決まらなければ false
    fn gl_dest(&mut self, job: &mut Job, dir: &str, repo_flag: &str, l: &Local) -> bool {
        job.dir = dir.to_string();
        self.gl_remote.clear();
        if !repo_flag.is_empty() {
            let parsed = if repo_flag.contains("://")
                || (repo_flag.contains('@') && repo_flag.contains(':'))
            {
                url_parse(repo_flag, self.w.win)
            } else {
                None
            };
            let (host, path, scheme) = match parsed {
                Some(p) => (p.host, p.path, p.scheme),
                None => {
                    let h = l
                        .env_glhost
                        .split_once("://")
                        .map_or(l.env_glhost.as_str(), |(_, r)| r);
                    let h = h.split('/').next().unwrap_or("");
                    let h = if h.is_empty() { "gitlab.com" } else { h };
                    let p = repo_flag.strip_prefix('/').unwrap_or(repo_flag);
                    let p = p.strip_suffix('/').unwrap_or(p);
                    (h.to_lowercase(), p.to_string(), "https".to_string())
                }
            };
            job.hint = path.clone();
            job.dest = Dest::Gitlab(host, path, scheme);
            return true;
        }
        let mut remotes = vec!["origin".to_string()];
        remotes.extend(self.w.git_lines(dir, &[], &["remote"]));
        for r in remotes {
            let (ok, u) = self.w.git(dir, &[], &["remote", "get-url", &r]);
            if !ok {
                continue;
            }
            let Some(p) = url_parse(&u, self.w.win) else {
                continue;
            };
            let (kind, host) = self.classify(&p.host, p.ssh);
            if kind != "gitlab" {
                continue;
            }
            job.hint = p.path.clone();
            job.dest = Dest::Gitlab(host, p.path, p.scheme);
            self.gl_remote = r;
            return true;
        }
        false
    }

    /// bash の glab_main: glab mr・issue のタイトル・説明・コメント・merge の message・添付と、mr create --push の commit
    fn glab_main(&mut self, dir: &str, args: &[String], l: &Local) {
        let a0 = args.first().map_or("", String::as_str).to_string();
        let mut a1 = args.get(1).map_or("", String::as_str).to_string();
        if a1 == "new" {
            a1 = "create".to_string();
        }
        if a0 == "issue" && a1 == "comment" {
            a1 = "note".to_string();
        }
        let kind = format!("{a0} {a1}");
        let (note, merge) = match kind.as_str() {
            "mr note" | "mr comment" | "issue note" => (true, false),
            "mr merge" => (false, true),
            "mr create" | "mr update" | "issue create" | "issue update" => (false, false),
            "mr checkout" | "repo clone" | "release download" => {
                self.cmd_dirty = true;
                return;
            }
            _ => return,
        };
        let a: Vec<String> = args.iter().skip(2).cloned().collect();
        let (mut title, mut desc, mut msg, mut sq) = (None, None, None, None);
        let mut attach: Vec<String> = Vec::new();
        let mut repo_flag = String::new();
        let mut push = false;
        let mut i = 0;
        while i < a.len() {
            let x = a[i].as_str();
            let next = || a.get(i + 1).cloned().unwrap_or_default();
            match x {
                "-t" | "--title" => {
                    title = Some(next());
                    i += 1;
                }
                _ if x.starts_with("--title=") => title = Some(x["--title=".len()..].to_string()),
                "-d" | "--description" => {
                    desc = Some(next());
                    i += 1;
                }
                _ if x.starts_with("--description=") => {
                    desc = Some(x["--description=".len()..].to_string());
                }
                // -m は note・comment と merge のときだけ本文。ほかは milestone
                "-m" | "--message" => {
                    if note || merge {
                        msg = Some(next());
                    }
                    i += 1;
                }
                _ if x.starts_with("--message=") => msg = Some(x["--message=".len()..].to_string()),
                "--squash-message" => {
                    sq = Some(next());
                    i += 1;
                }
                _ if x.starts_with("--squash-message=") => {
                    sq = Some(x["--squash-message=".len()..].to_string());
                }
                "--attach" => {
                    attach.push(next());
                    i += 1;
                }
                _ if x.starts_with("--attach=") => attach.push(x["--attach=".len()..].to_string()),
                "-R" | "--repo" => {
                    repo_flag = next();
                    i += 1;
                }
                _ if x.starts_with("--repo=") => repo_flag = x["--repo=".len()..].to_string(),
                "--push" => push = true,
                "-a" | "--assignee" | "-l" | "--label" | "-u" | "--unlabel" | "--reviewer"
                | "-s" | "--source-branch" | "-b" | "--target-branch" | "-H" | "--head"
                | "--related-issue" | "-w" | "--weight" | "--link-type" | "--linked-mr" | "-e"
                | "--epic" | "--milestone" => i += 1,
                // 値をつなげた短いフラグ (-tTitle・-dText・-mText)
                _ if x.len() > 2 && x.starts_with("-t") => title = Some(x[2..].to_string()),
                _ if x.len() > 2 && x.starts_with("-d") => desc = Some(x[2..].to_string()),
                _ if x.len() > 2 && x.starts_with("-m") && (note || merge) => {
                    msg = Some(x[2..].to_string())
                }
                _ => {}
            }
            i += 1;
        }
        let mut job = Job::new(&format!("glab {kind}"), dir);
        if !self.gl_dest(&mut job, dir, &repo_flag, l) {
            if dir.starts_with(FOREIGN) && l.mode != Mode::Allow {
                self.block_sections.push(format!(
                    "glab {kind} → WSL の中の repo (公開範囲を確かめられない: WSL の中の repo は Windows の hook から確かめられない):\n- 出すものを確かめられない"
                ));
                self.add_fix("wsl");
            }
            return;
        }
        if let Some(t) = title {
            self.add_value(&mut job, "タイトル", dir, &t);
        }
        if let Some(d) = desc.filter(|d| d != "-") {
            self.add_value(&mut job, "説明", dir, &d);
        }
        if merge {
            if let Some(m) = msg {
                self.add_value(&mut job, "merge の commit の message", dir, &m);
            }
            if let Some(m) = sq {
                self.add_value(&mut job, "squash の commit の message", dir, &m);
            }
        } else if note {
            if let Some(m) = msg {
                self.add_value(&mut job, "コメント", dir, &m);
            } else if l.in_known {
                // -m が無ければ、glab は stdin を本文として読む
                job.texts.push(("コメント".to_string(), l.in_text.clone()));
            } else {
                job.blocks.push(
                    "コメント (-m が無く、stdin の中身を読めないので、確かめられない)".to_string(),
                );
            }
        }
        for (n, x) in attach.iter().enumerate() {
            let p = self.w.abs_path(dir, x, false);
            self.add_file(&mut job, &format!("添付の {} 個目", n + 1), p);
        }
        if push && a1 == "create" {
            let r = self.gl_remote.clone();
            self.commits_of(&mut job, dir, &r, l);
        }
        self.check_job(&job, l.mode);
    }

    // --- git

    fn git_cmd(&mut self, dir: &str, args: &[String], l: &Local) {
        let mut gdir = dir.to_string();
        let mut gopts: Vec<String> = Vec::new();
        let mut a: Vec<String> = args.to_vec();
        let mut sub = String::new();
        while let Some(first) = a.first().cloned() {
            match first.as_str() {
                "-C" => {
                    let target = a.get(1).cloned().unwrap_or_default();
                    gdir = self.w.join_dir(&gdir, &target, true);
                    a.drain(..2.min(a.len()));
                }
                "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--config-env" => {
                    gopts.push(first.clone());
                    gopts.push(a.get(1).cloned().unwrap_or_default());
                    a.drain(..2.min(a.len()));
                }
                s if [
                    "--git-dir=",
                    "--work-tree=",
                    "--namespace=",
                    "--config-env=",
                ]
                .iter()
                .any(|p| s.starts_with(p)) =>
                {
                    gopts.push(first.clone());
                    a.remove(0);
                }
                s if s.starts_with('-') => {
                    a.remove(0);
                }
                _ => {
                    sub = first;
                    a.remove(0);
                    break;
                }
            }
        }
        // git gh <コマンド> (GitHub へ gh の資格情報で通す dotfiles の git-gh) は、後ろの語を git の語として読む
        if sub == "gh" {
            sub = a.first().cloned().unwrap_or_default();
            if !a.is_empty() {
                a.remove(0);
            }
        }
        // dotfiles-ref.LINT.IfChange(git-classify)
        match sub.as_str() {
            "push" => self.push_job(&gdir, &gopts, &a, l),
            // 見るだけ・index だけを変えるもの (commit・branch・HEAD・作業ツリーのファイルと、push の行き先の設定を変えない)
            "" | "status" | "log" | "diff" | "show" | "rev-parse" | "ls-files" | "ls-remote"
            | "describe" | "show-ref" | "symbolic-ref" | "cat-file" | "rev-list" | "shortlog"
            | "blame" | "grep" | "reflog" | "merge-base" | "name-rev" | "for-each-ref" | "var"
            | "version" | "help" | "add" | "count-objects" | "check-ignore" | "check-attr"
            | "whatchanged" | "cherry" | "range-diff" | "verify-commit" | "verify-tag" => {}
            // fetch は remote-tracking ref を進めるだけ (押す commit は減る向きにしか変わらない)。2 つ目からの語の <src>:<dst> は
            // 手元の ref を書く
            "fetch" => {
                if a.iter()
                    .filter(|x| !x.starts_with('-'))
                    .skip(1)
                    .any(|x| x.contains(':'))
                {
                    self.cmd_dirty = true;
                }
            }
            // 一覧・URL を見るだけのもの (最初のオプションでない語が無い・get-url・show) のほかは、押す先の URL を変えうる
            "remote" => {
                let first = a
                    .iter()
                    .find(|x| !x.starts_with('-'))
                    .map_or("", String::as_str);
                if !matches!(first, "" | "get-url" | "show") {
                    self.cmd_dirty = true;
                }
            }
            // 読むもの (--get・--list と、get・list の形) のほかは、押す先・mirror・push.default などを書きうる
            "config" => {
                let ro = a.iter().any(|x| {
                    matches!(
                        x.as_str(),
                        "--get"
                            | "--get-all"
                            | "--get-regexp"
                            | "--get-urlmatch"
                            | "--get-color"
                            | "--get-colorbool"
                            | "--list"
                            | "-l"
                    )
                }) || matches!(a.first().map(String::as_str), Some("get" | "list"));
                if !ro {
                    self.cmd_dirty = true;
                }
            }
            "branch" | "tag" => {
                if git_ref_dirty(&sub, &a) {
                    self.cmd_dirty = true;
                }
            }
            "stash" | "worktree" | "notes" => {
                if !matches!(a.first().map(String::as_str), Some("list" | "show")) {
                    self.cmd_dirty = true;
                }
            }
            _ => self.cmd_dirty = true,
        }
        // dotfiles-ref.LINT.ThenChange(nix/files/claude/hooks/public-vocab-guard.sh:git-classify)
    }

    /// 押す commit と、同じコマンドで作る commit を確かめる (押す先と押す ref の決め方は xref-guard の push_job と同じ)
    fn push_job(&mut self, dir: &str, gopts: &[String], a: &[String], l: &Local) {
        let mut repo_opt = String::new();
        let (mut all, mut mirror, mut tags) = (false, false, false);
        let mut pos: Vec<String> = Vec::new();
        let mut i = 0;
        while i < a.len() {
            let x = a[i].as_str();
            match x {
                "--" => {
                    pos.extend(a[i + 1..].iter().cloned());
                    break;
                }
                // 削除・--dry-run は commit を送らない
                "-h" | "--help" | "-n" | "--dry-run" | "-d" | "--delete" => return,
                "--all" | "--branches" => all = true,
                "--mirror" => mirror = true,
                "--tags" => tags = true,
                _ if x.starts_with("--repo=") => repo_opt = x["--repo=".len()..].to_string(),
                "--repo" | "-o" | "--push-option" | "--receive-pack" | "--exec" => {
                    if x == "--repo" {
                        repo_opt = a.get(i + 1).cloned().unwrap_or_default();
                    }
                    i += 1;
                }
                _ if x.starts_with("--") => {}
                _ if x.starts_with('-') => {
                    let cs: Vec<char> = x.chars().collect();
                    for k in 1..cs.len() {
                        let c = cs[k];
                        if c == 'n' || c == 'd' {
                            return;
                        }
                        if c == 'o' {
                            if k + 1 >= cs.len() {
                                i += 1;
                            }
                            break;
                        }
                    }
                }
                _ => pos.push(x.to_string()),
            }
            i += 1;
        }

        // WSL の中の repo (Windows の hook から読めない): 押す先が private と分からなければ止める
        if dir.starts_with(FOREIGN) {
            if l.mode == Mode::Allow {
                return;
            }
            let arg = pos.first().cloned().unwrap_or(repo_opt);
            let parsed = url_parse(&arg, false);
            if let Some(p) = &parsed {
                let (kind, host) = self.classify(&p.host, p.ssh);
                let vis = match kind.as_str() {
                    "github" => {
                        let cwd = self.w.cwd.clone();
                        self.visibility(&cwd, &format!("{host}/{}", p.slug)).0
                    }
                    "gitlab" => self.gl_visibility(&host, &p.path, &p.scheme).0,
                    _ => return,
                };
                if vis == "PRIVATE" || vis == "INTERNAL" {
                    return;
                }
            }
            let name = parsed.map_or_else(|| "WSL の中の repo".to_string(), |p| p.slug);
            self.block_sections.push(format!(
                "git push → {name} (公開範囲を確かめられない: WSL の中の repo は Windows の hook から確かめられない):\n- 押す commit を確かめられない"
            ));
            self.add_fix("wsl");
            return;
        }

        // allow は両方の段を飛ばすので、何も引かない
        if l.mode == Mode::Allow {
            return;
        }

        // 押す先: 引数・--repo、無ければ branch.<今>.pushRemote → remote.pushDefault → branch.<今>.remote → origin
        let mut remote = pos
            .first()
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or(repo_opt);
        let (ok, cur) = self
            .w
            .git(dir, gopts, &["symbolic-ref", "-q", "--short", "HEAD"]);
        let cur = if ok { cur } else { String::new() };
        if remote.is_empty() {
            if !cur.is_empty() {
                remote = self
                    .w
                    .git(
                        dir,
                        gopts,
                        &["config", "--get", &format!("branch.{cur}.pushRemote")],
                    )
                    .1;
            }
            if remote.is_empty() {
                remote = self
                    .w
                    .git(dir, gopts, &["config", "--get", "remote.pushDefault"])
                    .1;
            }
            if remote.is_empty() && !cur.is_empty() {
                remote = self
                    .w
                    .git(
                        dir,
                        gopts,
                        &["config", "--get", &format!("branch.{cur}.remote")],
                    )
                    .1;
            }
            if remote.is_empty() {
                remote = "origin".to_string();
            }
        }
        // 押す先の URL (push の URL が複数ならどれも) と、押す先の remote の名前
        let (urls, dest_remote): (Vec<String>, String) = if !remote.contains('/')
            && !self
                .w
                .git(
                    dir,
                    gopts,
                    &["config", "--get", &format!("remote.{remote}.url")],
                )
                .1
                .is_empty()
        {
            (
                self.w.git_lines(
                    dir,
                    gopts,
                    &["remote", "get-url", "--push", "--all", &remote],
                ),
                remote.clone(),
            )
        } else {
            let url = self
                .w
                .git(dir, gopts, &["ls-remote", "--get-url", &remote])
                .1;
            let u = if url.is_empty() { remote.clone() } else { url };
            let r = self.remote_of(dir, gopts, &u);
            (vec![u], r)
        };
        // 手元の path・file:// と、github.com・GitLab でない host は見ない
        let mut dests: Vec<Dest> = Vec::new();
        let mut hints: Vec<String> = Vec::new();
        for u in &urls {
            let Some(p) = url_parse(u, self.w.win) else {
                continue;
            };
            let (kind, host) = self.classify(&p.host, p.ssh);
            match kind.as_str() {
                "github" => {
                    dests.push(Dest::Github(format!("{host}/{}", p.slug)));
                    hints.push(p.slug.clone());
                }
                "gitlab" => {
                    dests.push(Dest::Gitlab(host, p.path.clone(), p.scheme.clone()));
                    hints.push(p.path.clone());
                }
                _ => {}
            }
        }
        if dests.is_empty() {
            // remote の名前 (まだ無いものも) へ押すとき、同じコマンドの前の方のコマンドがその remote を足す・付け替えうるなら、押す先が
            // 決まらない
            let is_remote_name = remote
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                && remote
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
            if self.dirty
                && is_remote_name
                && !Path::new(&self.w.abs_path(dir, &remote, false)).exists()
            {
                let mut job = Job::new("git push", dir);
                job.dest = Dest::Unknown(
                    remote.clone(),
                    "同じコマンドの前の方のコマンドが remote を足す・付け替えうるので、hook が走る時点では押す先が決まっていない".to_string(),
                );
                job.blocks
                    .push("押す commit (押す先が決まらないので確かめられない)".to_string());
                self.check_job(&job, l.mode);
            }
            return;
        }

        // 押す ref: refspec の左 (+・tag <名前>・glob も)。無ければ remote.<名前>.push、それも無ければ HEAD (push.default=matching なら :)
        let mut specs: Vec<String> = pos.iter().skip(1).cloned().collect();
        let mut revs: Vec<String> = Vec::new();
        if mirror
            || self
                .w
                .git(
                    dir,
                    gopts,
                    &[
                        "config",
                        "--type=bool",
                        "--get",
                        &format!("remote.{remote}.mirror"),
                    ],
                )
                .1
                == "true"
        {
            revs.push("--all".to_string());
        }
        if all {
            revs.push("--branches".to_string());
        }
        if tags {
            revs.push("--tags".to_string());
        }
        if specs.is_empty() && revs.is_empty() {
            specs = self.w.git_lines(
                dir,
                gopts,
                &["config", "--get-all", &format!("remote.{remote}.push")],
            );
            if specs.is_empty() {
                let matching = self
                    .w
                    .git(dir, gopts, &["config", "--get", "push.default"])
                    .1
                    == "matching";
                specs = vec![if matching { ":" } else { "HEAD" }.to_string()];
            }
        }
        let mut k = 0;
        while k < specs.len() {
            let mut src = specs[k].strip_prefix('+').unwrap_or(&specs[k]).to_string();
            if src == "tag" {
                src = format!("refs/tags/{}", specs.get(k + 1).map_or("", String::as_str));
                k += 1;
            }
            k += 1;
            // : は同じ名前の branch を全部押す
            if src == ":" {
                revs.push("--branches".to_string());
                continue;
            }
            if src.starts_with('^') {
                continue;
            }
            let src = src.split(':').next().unwrap_or("").to_string();
            if src.is_empty() {
                continue;
            }
            if src.contains('*') {
                revs.push(format!("--glob={src}"));
                continue;
            }
            let (expanded, _) = self.expand(dir, &src);
            let (ok, r) = self.w.git(
                dir,
                gopts,
                &[
                    "rev-parse",
                    "--verify",
                    "-q",
                    &format!("{expanded}^{{commit}}"),
                ],
            );
            if ok {
                revs.push(r);
            } else {
                // 解けない ref (同じコマンドで作る branch・$( )・変数) は、HEAD から作るものとみなす
                let (ok, r) = self.w.git(
                    dir,
                    gopts,
                    &["rev-parse", "--verify", "-q", "HEAD^{commit}"],
                );
                if ok {
                    revs.push(r);
                }
            }
        }

        if self.dirty {
            for (d, h) in dests.iter().zip(hints.iter()) {
                let mut job = Job::new("git push", dir);
                job.dest = d.clone();
                job.hint = h.clone();
                job.blocks.push("押す commit (同じコマンドの前の方のコマンドが、押す commit や branch を変えうるので、hook が走る時点では確かめられない)".to_string());
                self.check_job(&job, l.mode);
            }
            return;
        }
        if revs.is_empty() {
            return;
        }
        // 押すものが無ければ、公開範囲を引かない
        let mut probe: Vec<&str> = vec!["rev-list", "--max-count=1"];
        probe.extend(revs.iter().map(String::as_str));
        probe.push("--not");
        let excl = format!("--remotes={dest_remote}");
        if !dest_remote.is_empty() {
            probe.push(&excl);
        }
        probe.push("--");
        if self.w.git_lines(dir, gopts, &probe).is_empty() {
            return;
        }
        let mut computed: Option<(Vec<String>, bool)> = None;
        for (d, h) in dests.iter().zip(hints.iter()) {
            let vis = match d {
                Dest::Github(target) => self.visibility(dir, target).0,
                Dest::Gitlab(host, path, scheme) => self.gl_visibility(host, path, scheme).0,
                _ => continue,
            };
            if vis == "PRIVATE" || vis == "INTERNAL" {
                continue;
            }
            if computed.is_none() {
                computed = Some(self.push_commits(dir, gopts, &dest_remote, &revs));
            }
            let (commits, over) = computed.clone().unwrap_or_default();
            let mut job = Job::new("git push", dir);
            job.dest = d.clone();
            job.hint = h.clone();
            job.commits = commits;
            job.over = over;
            self.check_job(&job, l.mode);
        }
    }

    /// bash の remote_of: URL と同じ host と path の remote の名前 (無ければ空)
    fn remote_of(&mut self, dir: &str, gopts: &[String], u: &str) -> String {
        let Some(want) = url_parse(u, self.w.win) else {
            return String::new();
        };
        for r in self.w.git_lines(dir, gopts, &["remote"]) {
            let (ok, ru) = self.w.git(dir, gopts, &["remote", "get-url", &r]);
            if !ok {
                continue;
            }
            if let Some(p) = url_parse(&ru, self.w.win)
                && p.host == want.host
                && p.path == want.path
            {
                return r;
            }
        }
        String::new()
    }

    /// bash -c などに文字列で渡したものを読み直す。頭の VAR=値 (通す口・GH_REPO・GH_HOST・GITLAB_HOST) は中にも効かせる
    fn rescan(&mut self, dir: &str, depth: usize, s: &str, lang: Lang, l: &Local) {
        let saved = (
            self.inh_mode,
            self.inh_repo.clone(),
            self.inh_host.clone(),
            self.inh_glhost.clone(),
        );
        self.inh_mode = l.mode;
        self.inh_repo = l.env_repo.clone();
        self.inh_host = l.env_host.clone();
        self.inh_glhost = l.env_glhost.clone();
        self.scan_command(dir, depth + 1, s, lang);
        (self.inh_mode, self.inh_repo, self.inh_host, self.inh_glhost) = saved;
    }

    /// 頭の VAR=値 のうち、この hook が読むもの。読んだら true
    fn env_word(word: &str, l: &mut Local) -> bool {
        if let Some(v) = word.strip_prefix("PJP_PUBLIC_VOCAB=") {
            l.mode = mode_of(v);
        } else if let Some(v) = word.strip_prefix("GH_REPO=") {
            l.env_repo = v.to_string();
        } else if let Some(v) = word.strip_prefix("GH_HOST=") {
            l.env_host = v.to_string();
        } else if let Some(v) = word.strip_prefix("GITLAB_HOST=") {
            l.env_glhost = v.to_string();
        } else {
            return false;
        }
        true
    }

    /// 単純コマンドを 1 つ見る。cd なら next_dir に行き先を入れ、出力 (パイプの先の stdin・> f の中身) が分かれば out_text・out_known に入れる
    fn simple(&mut self, dir: &str, depth: usize, rec: &super::lex::Cmd) {
        let mut dir = dir.to_string();
        let ci = self.w.win || rec.ps;
        let mut w: Vec<String> = rec.words.clone();
        let mut l = Local {
            mode: self.inh_mode,
            env_repo: self.inh_repo.clone(),
            env_host: self.inh_host.clone(),
            env_glhost: self.inh_glhost.clone(),
            ..Local::default()
        };
        match &rec.stdin {
            super::lex::Stdin::Here(t) => {
                l.in_text = t.clone();
                l.in_known = true;
            }
            super::lex::Stdin::File(p) => {
                if let Some(t) = self.read(&dir, p) {
                    l.in_text = t;
                    l.in_known = true;
                }
            }
            super::lex::Stdin::None => {
                if rec.pipe {
                    l.in_text = self.last_out.clone();
                    l.in_known = self.last_known;
                }
            }
        }

        // 頭の VAR=値 と予約語
        let mut assigns: Vec<String> = Vec::new();
        while let Some(first) = w.first().cloned() {
            if Self::env_word(&first, &mut l)
                || matches!(
                    first.as_str(),
                    "!" | "{" | "}" | "if" | "then" | "else" | "elif" | "do" | "while" | "until"
                )
            {
            } else if matches!(
                first.as_str(),
                "for" | "case" | "select" | "function" | "fi" | "done" | "esac" | "[[" | "["
            ) {
                return;
            } else if let Some((name, _)) = first.split_once('=') {
                if !is_name(name) {
                    break;
                }
                assigns.push(first.clone());
            } else {
                break;
            }
            w.remove(0);
        }
        if w.is_empty() {
            // 代入だけの単純コマンドは、後ろの "$NAME" のために覚える
            self.w.remember(&assigns);
            return;
        }

        // 包むコマンドを外す。中に文字列で渡すものは読み直す
        let mut guard = 0;
        while !w.is_empty() && guard < 16 {
            guard += 1;
            let mut name = base_name(&w[0], ci);
            if rec.ps {
                name = ps_alias(&name).to_string();
            }
            match name.as_str() {
                "cd" | "pushd" => {
                    self.next_dir = if w.len() > 1 {
                        let last = w[w.len() - 1].clone();
                        self.w.join_dir(&dir, &last, true)
                    } else {
                        self.w.home.clone()
                    };
                    return;
                }
                "export" => {
                    self.w.remember(&w[1..]);
                    return;
                }
                "env" => {
                    w.remove(0);
                    while let Some(first) = w.first().cloned() {
                        match first.as_str() {
                            "-S" | "--split-string" => {
                                let s = w[1..].join(" ");
                                self.rescan(&dir, depth, &s, Lang::Bash, &l);
                                return;
                            }
                            _ if first.starts_with("--split-string=") => {
                                let mut s = first["--split-string=".len()..].to_string();
                                for x in &w[1..] {
                                    s.push(' ');
                                    s.push_str(x);
                                }
                                self.rescan(&dir, depth, &s, Lang::Bash, &l);
                                return;
                            }
                            _ if first.len() > 2 && first.starts_with("-S") => {
                                let mut s = first[2..].to_string();
                                for x in &w[1..] {
                                    s.push(' ');
                                    s.push_str(x);
                                }
                                self.rescan(&dir, depth, &s, Lang::Bash, &l);
                                return;
                            }
                            "-u" | "--unset" | "-C" | "--chdir" => {
                                w.drain(..2.min(w.len()));
                            }
                            _ if Self::env_word(&first, &mut l) => {
                                w.remove(0);
                            }
                            _ if first.starts_with('-') || first.contains('=') => {
                                w.remove(0);
                            }
                            _ => break,
                        }
                    }
                }
                "sudo" | "doas" => {
                    w.remove(0);
                    skip_opts(
                        &mut w,
                        &[
                            "-u", "-g", "-h", "-p", "-C", "-D", "-r", "-t", "-U", "-T", "-R",
                        ],
                    );
                    while let Some(first) = w.first().cloned() {
                        let Some((n, _)) = first.split_once('=') else {
                            break;
                        };
                        if !is_name(n) {
                            break;
                        }
                        Self::env_word(&first, &mut l);
                        w.remove(0);
                    }
                }
                "exec" => {
                    w.remove(0);
                    skip_opts(&mut w, &["-a"]);
                }
                "command" | "builtin" => {
                    if matches!(w.get(1).map(String::as_str), Some("-v" | "-V")) {
                        return;
                    }
                    w.remove(0);
                    skip_opts(&mut w, &[]);
                }
                "nohup" | "setsid" | "unbuffer" | "chronic" | "time" => {
                    w.remove(0);
                    skip_opts(&mut w, &[]);
                }
                "nice" => {
                    w.remove(0);
                    skip_opts(&mut w, &["-n", "--adjustment"]);
                }
                "ionice" => {
                    w.remove(0);
                    skip_opts(&mut w, &["-c", "-n", "--class", "--classdata"]);
                }
                "stdbuf" => {
                    w.remove(0);
                    skip_opts(
                        &mut w,
                        &["-i", "-o", "-e", "--input", "--output", "--error"],
                    );
                }
                "timeout" => {
                    w.remove(0);
                    skip_opts(&mut w, &["-s", "-k", "--signal", "--kill-after"]);
                    if !w.is_empty() {
                        w.remove(0);
                    }
                }
                "xargs" => {
                    w.remove(0);
                    skip_opts(
                        &mut w,
                        &[
                            "-I",
                            "-n",
                            "-P",
                            "-L",
                            "-d",
                            "-E",
                            "-s",
                            "-a",
                            "--max-args",
                            "--max-procs",
                            "--max-lines",
                            "--delimiter",
                            "--eof",
                            "--max-chars",
                            "--arg-file",
                        ],
                    );
                }
                "watch" => {
                    w.remove(0);
                    skip_opts(&mut w, &["-n", "--interval", "-q", "--equexit"]);
                    let s = w.join(" ");
                    self.rescan(&dir, depth, &s, Lang::Bash, &l);
                    return;
                }
                "flock" => {
                    // -c は lock のファイルの後ろにも置ける (flock FILE -c CMD)
                    if let Some(i) = w.iter().skip(1).position(|x| x == "-c" || x == "--command") {
                        let s = w.get(i + 2).cloned().unwrap_or_default();
                        self.rescan(&dir, depth, &s, Lang::Bash, &l);
                        return;
                    }
                    w.remove(0);
                    skip_opts(&mut w, &["-w", "-E", "--timeout", "--conflict-exit-code"]);
                    if !w.is_empty() {
                        w.remove(0);
                    }
                }
                "bash" | "sh" | "zsh" | "dash" | "ksh" | "fish" => {
                    let mut i = 1;
                    while i < w.len() {
                        let x = w[i].as_str();
                        match x {
                            "-o" | "+o" | "-O" | "+O" => i += 1,
                            _ if x.starts_with('-') => {
                                if super::xref::is_c_flag(x) {
                                    let s = w.get(i + 1).cloned().unwrap_or_default();
                                    self.rescan(&dir, depth, &s, Lang::Bash, &l);
                                    return;
                                }
                            }
                            _ => {
                                // script のファイルの中は読めない
                                self.mark_dirty();
                                return;
                            }
                        }
                        i += 1;
                    }
                    // -c も script のファイルも無い shell (bash <<EOF・bash -s・cat … | bash) は stdin を読む
                    if l.in_known {
                        let s = l.in_text.clone();
                        self.rescan(&dir, depth, &s, Lang::Bash, &l);
                    }
                    return;
                }
                "eval" => {
                    let s = w[1..].join(" ");
                    self.rescan(&dir, depth, &s, Lang::Bash, &l);
                    return;
                }
                "su" | "runuser" | "script" => {
                    for i in 1..w.len() {
                        if w[i] == "-c" || w[i] == "--command" {
                            let s = w.get(i + 1).cloned().unwrap_or_default();
                            self.rescan(&dir, depth, &s, Lang::Bash, &l);
                            return;
                        }
                        if let Some(v) = w[i].strip_prefix("--command=") {
                            let s = v.to_string();
                            self.rescan(&dir, depth, &s, Lang::Bash, &l);
                            return;
                        }
                    }
                    self.mark_dirty();
                    return;
                }
                "nix-shell" => {
                    if let Some(i) = w
                        .iter()
                        .skip(1)
                        .position(|x| x == "--run" || x == "--command")
                    {
                        let s = w.get(i + 2).cloned().unwrap_or_default();
                        self.rescan(&dir, depth, &s, Lang::Bash, &l);
                        return;
                    }
                    break;
                }
                "nix" => {
                    if matches!(w.get(1).map(String::as_str), Some("develop" | "shell"))
                        && let Some(i) =
                            w.iter().skip(2).position(|x| x == "-c" || x == "--command")
                    {
                        w.drain(..i + 3);
                        continue;
                    }
                    break;
                }
                "mise" => {
                    if matches!(w.get(1).map(String::as_str), Some("exec" | "x"))
                        && let Some(i) = w.iter().skip(2).position(|x| x == "--")
                    {
                        w.drain(..i + 3);
                        continue;
                    }
                    break;
                }
                // Windows: PowerShell・cmd の中のコマンド、WSL の中のコマンド
                "pwsh" | "powershell" => {
                    if let Some(s) = pwsh_command(&w[1..]) {
                        self.rescan(&dir, depth, &s, Lang::PowerShell, &l);
                    }
                    return;
                }
                "cmd" => {
                    if let Some(s) = cmd_command(&w[1..]) {
                        self.rescan(&dir, depth, &s, Lang::PowerShell, &l);
                    }
                    return;
                }
                "wsl" => {
                    w = wsl_command(&w[1..]);
                    dir = FOREIGN.to_string();
                }
                "invoke-expression" if rec.ps => {
                    let mut rest: Vec<String> = w[1..].to_vec();
                    if rest
                        .first()
                        .is_some_and(|x| "-command".starts_with(&x.to_lowercase()) && x.len() > 1)
                    {
                        rest.remove(0);
                    }
                    self.rescan(&dir, depth, &rest.join(" "), Lang::PowerShell, &l);
                    return;
                }
                _ => break,
            }
        }
        if w.is_empty() {
            return;
        }

        let mut name = base_name(&w[0], ci);
        if rec.ps {
            name = ps_alias(&name).to_string();
        }
        // 読むだけと分かっているコマンドのほかは、後ろの単純コマンドの読むファイルと押す commit を変えうる (cmd_dirty → mark_dirty)
        self.cmd_dirty = false;
        match name.as_str() {
            "git" => self.git_cmd(&dir, &w[1..], &l),
            "gh" => self.gh_main(&dir, &w[1..], &l),
            "glab" => self.glab_main(&dir, &w[1..], &l),
            "cat" => {
                if w.len() == 1 || w[1] == "-" {
                    self.out_text = l.in_text.clone();
                    self.out_known = l.in_known;
                } else if let Some(t) = self.read(&dir, &w[1]) {
                    self.out_text = t;
                    self.out_known = true;
                }
            }
            "echo" | "printf" => {
                self.out_text = w[1..].join(" ");
                self.out_known = true;
            }
            "tee" => {
                self.out_text = l.in_text.clone();
                self.out_known = l.in_known;
                for a in &w[1..] {
                    if !a.starts_with('-') {
                        self.w.remember_write(&dir, a, l.in_known, &l.in_text);
                    }
                }
            }
            // PowerShell の Get-Content・Tee-Object・Set-Content (Out-File・Add-Content)
            "get-content" => {
                let (named, pos) = ps_params(&w[1..], super::GET_CONTENT_VALUES);
                if let Some(p) = ps_named(&named, &["path", "literalpath"])
                    .map(str::to_string)
                    .or(pos.first().cloned())
                    && let Some(t) = self.read(&dir, &p)
                {
                    self.out_text = t;
                    self.out_known = true;
                }
            }
            "tee-object" => {
                self.out_text = l.in_text.clone();
                self.out_known = l.in_known;
                let (named, pos) = ps_params(&w[1..], super::TEE_VALUES);
                if let Some(p) = ps_named(&named, &["filepath", "literalpath", "path"])
                    .map(str::to_string)
                    .or(pos.first().cloned())
                {
                    self.w.remember_write(&dir, &p, l.in_known, &l.in_text);
                }
            }
            "set-content" | "out-file" => {
                if let Some((p, known, v)) =
                    super::ps_write_target(&name, &w[1..], &l.in_text, l.in_known)
                {
                    self.w.remember_write(&dir, &p, known, &v);
                }
            }
            "sed" => {
                if w[1..].iter().any(|a| {
                    a.starts_with("--in-place")
                        || (a.starts_with('-')
                            && a[1..]
                                .chars()
                                .take_while(|c| c.is_ascii_alphabetic())
                                .any(|c| c == 'i'))
                }) {
                    self.cmd_dirty = true;
                }
            }
            "awk" | "gawk" | "mawk" => {
                if w[1..]
                    .iter()
                    .any(|a| a.starts_with("-i") || a.starts_with("--include"))
                {
                    self.cmd_dirty = true;
                }
            }
            "sort" => {
                if w[1..]
                    .iter()
                    .any(|a| a.starts_with("-o") || a.starts_with("--output"))
                {
                    self.cmd_dirty = true;
                }
            }
            "yq" => {
                if w[1..]
                    .iter()
                    .any(|a| a.starts_with("-i") || a.starts_with("--inplace"))
                {
                    self.cmd_dirty = true;
                }
            }
            _ if HARMLESS.contains(&name.as_str())
                || (rec.ps && PS_HARMLESS.contains(&name.as_str())) => {}
            _ => self.cmd_dirty = true,
        }
        if self.cmd_dirty {
            self.mark_dirty();
        }
        if !rec.outf.is_empty() {
            let (known, text) = (self.out_known, self.out_text.clone());
            self.w.remember_write(&dir, &rec.outf, known, &text);
        }
    }

    /// 単純コマンドを順に見る。cd は後ろの単純コマンドの dir に効かせる
    fn scan_command(&mut self, dir: &str, depth: usize, s: &str, lang: Lang) {
        if depth > 3 || s.len() > LEX_LIMIT {
            return;
        }
        let mut dir = dir.to_string();
        self.last_out.clear();
        self.last_known = false;
        let cmds = split(lang, s, false, &self.w);
        for rec in &cmds {
            self.next_dir.clear();
            self.out_text.clear();
            self.out_known = false;
            if !rec.words.is_empty() {
                self.simple(&dir, depth, rec);
            }
            if !self.next_dir.is_empty() {
                dir = self.next_dir.clone();
            }
            self.last_out = self.out_text.clone();
            self.last_known = self.out_known;
        }
    }

    /// 読む長さを超えたコマンドは中を読まず、git … push か gh・glab の出すコマンドの字があれば止める (dir の repo が private・internal なら通す)
    fn long_command(&mut self, kb: usize, cmd: &str) {
        if allow_in_text(cmd, self.lang) {
            return;
        }
        if !has_git_push(cmd) && !has_publish(cmd) {
            return;
        }
        let cwd = self.w.cwd.clone();
        let (vis, vis_name, why) = self.visibility(&cwd, "");
        if vis == "PRIVATE" || vis == "INTERNAL" {
            return;
        }
        let name = if !vis_name.is_empty() {
            vis_name
        } else {
            let s = self.first_slug(&cwd);
            if s.is_empty() {
                "この dir の repo".to_string()
            } else {
                s
            }
        };
        let desc = if vis == "PUBLIC" {
            "public な repo".to_string()
        } else {
            format!("公開範囲を確かめられない: {why}")
        };
        self.block_sections.push(format!(
            "コマンドの文字 → {name} ({desc}):\n- コマンドが長すぎて ({kb} KB。中を読むのは {} KB まで) 中を読めない",
            LEX_LIMIT / 1024
        ));
        self.add_fix("long");
    }

    fn emit(&self) -> String {
        let ps = self.lang == Lang::PowerShell;
        let (skip_env, allow_env) = if ps {
            (
                "$env:PJP_PUBLIC_VOCAB='skip'; (PowerShell の tool。Bash の tool なら PJP_PUBLIC_VOCAB=skip)",
                "$env:PJP_PUBLIC_VOCAB='allow'; (PowerShell の tool。Bash の tool なら PJP_PUBLIC_VOCAB=allow)",
            )
        } else {
            ("PJP_PUBLIC_VOCAB=skip", "PJP_PUBLIC_VOCAB=allow")
        };
        let who = "指揮役から任された子の会話なら、聞く文を書いて止まり、指揮役に";
        let mut msg = String::new();
        if !self.hit_sections.is_empty() || !self.block_sections.is_empty() {
            msg.push_str("[public-vocab-guard] ");
            if !self.hit_sections.is_empty() {
                msg.push_str(&format!(
                    "public な repo へ出すものに、禁止語の一覧 ({}) の語が入っているので止めた。語はここに書かない (会話のログに残さないため)。",
                    self.deny_text()
                ));
            }
            if !self.block_sections.is_empty() {
                msg.push_str(
                    "public な repo へ出すものを、この hook では確かめきれないので止めた。",
                );
            }
            for s in self.hit_sections.iter().chain(self.block_sections.iter()) {
                msg.push_str("\n\n");
                msg.push_str(s);
            }
            msg.push_str("\n\n直し方:");
            if !self.hit_sections.is_empty() {
                msg.push_str("\n- 当たった所を開き、語を一般的な語や架空の語に替える。commit なら書き直してから (直前の commit は git commit --amend、前の commit は git rebase) push し直す。タイトル・本文なら直した文で打ち直す");
                msg.push_str("\n- 当たった語を、返答・commit・PR・チケットに書き写さない");
            }
            if self.has_fix("long") {
                msg.push_str("\n- PR などの本文はファイルに書いて --body-file で渡し、push は別のコマンドで打つ (短いコマンドなら、中を読んで確かめる)");
            }
            if self.has_fix("over") {
                msg.push_str("\n- 押す commit をまとめて減らすか、範囲に分けて push する (skill の CLI の check・mark は数を限らない)");
            }
            if self.has_fix("unread") {
                msg.push_str("\n- 同じコマンドの前の方で commit を作る・branch や HEAD を動かす・ファイルを書き換えるコマンド (読むだけと分からないもの) があるときは、それを先に打ち、push・gh・glab は分けて打つ (hook が走る時点では、押す commit や本文の中身がまだ決まっていない)。本文はファイルに書いてから、別のコマンドで --body-file で渡す");
            }
            if self.has_fix("s1fail") {
                msg.push_str(
                    "\n- git log が落ちるわけ (shallow な clone・壊れた object など) を確かめる",
                );
            }
            if self.has_fix("wsl") {
                msg.push_str("\n- WSL の中の repo への push・PR は、WSL の Claude の会話 (hc の子) で打つ (WSL の hook が出すものを読んで確かめる)");
            }
            msg.push_str(&format!(
                "\n- ユーザーが確かめずに出してよい (禁止語も出してよい) と明示したときだけ、コマンドの頭に {allow_env} を付けて打ち直す (自分の判断では付けない)"
            ));
        } else {
            msg.push_str("[public-vocab-guard] public な repo へ、public 語彙の検査の印が無いものを出そうとしたので止めた。");
            for s in &self.need_sections {
                msg.push_str("\n\n");
                msg.push_str(s);
            }
            msg.push_str("\n\nどうするか:");
            if self.has_fix("nofile") {
                msg.push_str("\n- 読めないファイルは検査できない。検査の前に、パスを直すか、glob や変数を使わずに 1 つずつ名前を書いて打ち直す");
            }
            if self.has_fix("vis") {
                msg.push_str("\n- 公開範囲を確かめられない行き先は、public とみて検査する。わけ (上の見出し) が時間切れや通信の失敗なら、検査の前に打ち直す (private と分かれば、検査なしで通る)");
            }
            if self.has_fix("check") {
                msg.push_str("\n- 検査するかを聞かずに、skill pjp-public-vocab-check の手順で検査する (subagent が差分・commit の message・画像・本文を読む)。怪しい語や画像が無ければ、印を付けて、同じコマンドを打ち直す");
                msg.push_str(&format!(
                    "\n- 怪しい語や画像が見つかったら (読み切れないものも)、ユーザーに ({who}) 見せて、直すか出してよいかを聞く"
                ));
                msg.push_str(&format!(
                    "\n- 検査を飛ばすのは、ユーザーが今回はしないと言ったときだけ。コマンドの頭に {skip_env} を付けて打ち直す (自分の判断では付けない。禁止語の一覧との突き合わせは skip でも流す)"
                ));
                if self.has_fix("text") {
                    msg.push_str("\n- 本文はファイルに書いて --body-file で渡すと、skill がそのファイルを確かめて印を付けられる");
                }
                msg.push_str("\n- public な repo への push は、不要な細かい push を避け、commit を手元に積んで PR を出すとき (と CI やレビューの直しを出すとき) にまとめて押す (印の無い push のたびに、検査の時間と費用がかかる。重いテストの全体は、CI で同じものが走るなら手元で流さず CI に任せ、語彙・秘密の確かめは各 push の前に毎回手元で行う)");
            }
            if self.has_fix("ask") {
                msg.push_str(&format!(
                    "\n- 「いつも聞く」の項目は、検査しても印を付けられない。ユーザーに ({who}) 出してよいかを聞き、よいと言われたときだけ、コマンドの頭に {skip_env} を付けて打ち直す (自分の判断では付けない。skip は検査も飛ばすので、ほかの項目の検査は先に済ませる)"
                ));
            }
        }
        if self.s1_skipped {
            msg.push_str(&format!(
                "\n\n禁止語の一覧が無いので、1 段目 (決まった語の突き合わせ) は飛ばした (探した所: {})。",
                self.tried_text()
            ));
        }
        if self.marks_bad {
            msg.push_str(&format!(
                "\n\n印のファイル ({}) を読めないので、印は無いものとして扱った。このままでは検査しても通らないので、先に読み書きできるように直す。",
                self.marks_file().to_string_lossy()
            ));
        }
        msg
    }
}

/// bash の git_ref_dirty: branch・tag を付け替えるもの (-f・-m・-c など)・HEAD でない所に作るもの (名前と commit の 2 つ)・branch の
/// upstream を変えるもの (-u・--set-upstream-to・--unset-upstream。引数なしの push の押す先が変わる) は true (後ろの push が、hook の
/// 見た時点と違う commit や行き先へ押しうる)。一覧・消す・HEAD に作るものは見るだけ
fn git_ref_dirty(kind: &str, a: &[String]) -> bool {
    let mut n = 0;
    let mut i = 0;
    while i < a.len() {
        let x = a[i].as_str();
        let tag = kind == "tag";
        match x {
            "--" => break,
            "-f" | "--force" => return true,
            "-m" | "-M" | "-c" | "-C" | "--move" | "--copy" | "--set-upstream-to"
            | "--unset-upstream"
                if !tag =>
            {
                return true;
            }
            _ if !tag && (x.starts_with("-u") || x.starts_with("--set-upstream-to=")) => {
                return true;
            }
            "-l" | "--list" | "-d" | "--delete" | "-v" | "--verify" if tag => return false,
            _ if tag && x.starts_with("-n") => return false,
            "-d" | "-D" | "--delete" | "-l" | "--list" if !tag => return false,
            "-m" | "-F" | "-u" | "--message" | "--file" | "--local-user" if tag => i += 1,
            _ if x.starts_with('-') => {}
            _ => n += 1,
        }
        i += 1;
    }
    n >= 2
}

/// 外のコマンドが落ちたわけ (stdout でない最初の空でない行 → 終了コード)
fn fail_why(tool: &str, exit: &Exit, output: &[String], all: &[String]) -> String {
    let mut out_left: Vec<&String> = output.iter().collect();
    let mut first = None;
    for l in all {
        if let Some(i) = out_left.iter().position(|o| *o == l) {
            out_left.remove(i);
            continue;
        }
        if !l.trim().is_empty() {
            first = Some(l.clone());
            break;
        }
    }
    match (first, exit) {
        (Some(f), _) => format!("{tool}: {f}"),
        (None, Exit::Code(c)) => format!("{tool}: 終了コード {c}"),
        (None, Exit::SpawnFailed(m)) => format!("{tool}: {m}"),
        (None, _) => format!("{tool}: 終了コード 1"),
    }
}

/// `^https?://([^/]+)/([^/]+)/([^/]+)/(pull|issues)/[0-9]+` の (host (小文字)、owner/repo)
fn pr_url(x: &str) -> Option<(String, String)> {
    let rest = x
        .strip_prefix("https://")
        .or_else(|| x.strip_prefix("http://"))?;
    let parts: Vec<&str> = rest.splitn(5, '/').collect();
    if parts.len() == 5
        && parts[..3].iter().all(|p| !p.is_empty())
        && matches!(parts[3], "pull" | "issues")
        && parts[4].starts_with(|c: char| c.is_ascii_digit())
    {
        return Some((
            parts[0].to_lowercase(),
            format!("{}/{}", parts[1], parts[2]),
        ));
    }
    None
}

// --- CLI (`public-vocab check|mark …`。bash の版の cli_main)

const CLI_USAGE: &str = "public-vocab-guard.sh check|mark [--dir <repo>] [--text <文>]… [--text-file <f>]… [--file <f>]… [<rev>…]

  check  禁止語の一覧の突き合わせ (1 段目) と、項目ごとの印の有無を出す。当たりがあれば終了コード 1
  mark   当たりが無ければ、commit・文・ファイルに印 (AI の検査で確かめた印) を付ける。当たりがあれば付けずに 1

  <rev>… は git rev-list に渡す (origin/main..HEAD・--no-walk <40 桁>… など)。何も渡さなければ、今の branch の push 先の
  remote の追跡 ref から辿れない commit (HEAD --not --remotes=<push 先>)。
  --text-file は文 (末尾の改行は鍵に入らない)、--file はバイトのままのファイル (release の asset・gh api の --input)。
";

/// CLI を流して終了コードを返す (0: 当たりなし・印を付けた、1: 当たりあり、2: 使い方の誤り・読めない・書けない)
pub fn cli(args: &[String], sys: &dyn Sys, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let sub = args.first().map_or("", String::as_str);
    match sub {
        "check" | "mark" => {}
        "-h" | "--help" | "help" => {
            let _ = out.write_all(CLI_USAGE.as_bytes());
            return 0;
        }
        _ => {
            let _ = err.write_all(CLI_USAGE.as_bytes());
            return 2;
        }
    }
    let here = std::env::current_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut v = Vocab::new(sys, &here, Lang::Bash);
    let here = v.w.cwd.clone();
    let mut job = Job::new("", ".");
    let mut dir = ".".to_string();
    let mut revs: Vec<String> = Vec::new();
    let (mut ti, mut tfi, mut fi) = (0, 0, 0);
    let mut i = 1;
    while i < args.len() {
        let x = args[i].as_str();
        let val = args.get(i + 1).cloned();
        match x {
            "--dir" => {
                dir = val.unwrap_or_default();
                i += 1;
            }
            _ if x.starts_with("--dir=") => dir = x["--dir=".len()..].to_string(),
            "--text" => {
                ti += 1;
                job.texts
                    .push((format!("--text の {ti} 個目"), val.unwrap_or_default()));
                i += 1;
            }
            "--text-file" => {
                let f = val.unwrap_or_default();
                let Some(t) = v.w.read_file(&here, &f) else {
                    let _ = writeln!(err, "読めない: {f}");
                    return 2;
                };
                tfi += 1;
                job.texts.push((format!("--text-file の {tfi} 個目"), t));
                i += 1;
            }
            "--file" => {
                let f = val.unwrap_or_default();
                let p = v.w.abs_path(&here, &f, false);
                if !Path::new(&p).is_file() || std::fs::File::open(&p).is_err() {
                    let _ = writeln!(err, "読めない: {f}");
                    return 2;
                }
                fi += 1;
                job.files.push((format!("--file の {fi} 個目"), p));
                i += 1;
            }
            _ => revs.push(x.to_string()),
        }
        i += 1;
    }
    let gdir = v.w.abs_path(&here, &dir, false);
    if revs.is_empty() && job.texts.is_empty() && job.files.is_empty() {
        let r = default_remote(&mut v, &gdir);
        revs = vec!["HEAD".into(), "--not".into(), format!("--remotes={r}")];
    }
    job.dir = gdir.clone();
    if !revs.is_empty() {
        let (ok, _) = v.w.git(&gdir, &[], &["rev-parse", "--git-dir"]);
        if !ok {
            let _ = writeln!(err, "git の repo ではない: {dir}");
            return 2;
        }
        let mut a: Vec<&str> = vec!["rev-list"];
        a.extend(revs.iter().map(String::as_str));
        a.push("--");
        let (ok, list) = v.w.git(&gdir, &[], &a);
        if !ok {
            let _ = writeln!(err, "git rev-list が落ちた: {}", revs.join(" "));
            return 2;
        }
        if !list.is_empty() {
            job.commits = list.split('\n').map(str::to_string).collect();
        }
    }
    v.find_deny_list();
    if v.deny_list.is_some() {
        let _ = writeln!(out, "一覧: {} (語 {} 個)", v.deny_text(), v.patterns.len());
    } else {
        let _ = writeln!(out, "一覧: なし (探した所: {})", v.tried_text());
    }
    let (hits, fail) = v.run_stage1(&job);
    let mut n_hit = 0;
    if v.deny_list.is_none() {
        let _ = writeln!(out, "1 段目: 飛ばした (一覧が無い)");
    } else if let Some(f) = fail {
        let _ = writeln!(out, "1 段目: 流せなかった ({f})");
        return 2;
    } else if !hits.is_empty() {
        n_hit = hit_lines(&hits, usize::MAX)
            .lines()
            .filter(|l| l.starts_with("- "))
            .count();
        let _ = writeln!(out, "1 段目: 当たり {n_hit} 件");
        let _ = writeln!(out, "{}", hit_lines(&hits, 100));
    } else {
        let _ = writeln!(out, "1 段目: 当たりなし");
    }
    let mut lines: Vec<String> = Vec::new();
    let mut new: Vec<String> = Vec::new();
    if !job.commits.is_empty() {
        for (sha, subj) in v.commit_subjects(&gdir, &job.commits.clone()) {
            // 1 段目に当たったときは件名を出さない (件名に語が入っていることがある)
            let tail = if n_hit == 0 && !subj.is_empty() {
                format!(" {subj}")
            } else {
                String::new()
            };
            if v.marked(&format!("commit {sha}")) {
                lines.push(format!("済 commit {sha}{tail}"));
            } else {
                lines.push(format!("未 commit {sha}{tail}"));
                new.push(format!("commit {sha}"));
            }
        }
    }
    for (label, t) in &job.texts {
        let k = text_key(t);
        if v.marked(&format!("text {k}")) {
            lines.push(format!("済 text {k} {label}"));
        } else {
            lines.push(format!("未 text {k} {label}"));
            new.push(format!("text {k}"));
        }
    }
    for (label, f) in &job.files {
        let Some(k) = file_key(Path::new(f)) else {
            let _ = writeln!(err, "読めない: {f}");
            return 2;
        };
        if v.marked(&format!("file {k}")) {
            lines.push(format!("済 file {k} {label}"));
        } else {
            lines.push(format!("未 file {k} {label}"));
            new.push(format!("file {k}"));
        }
    }
    let marks = v.marks_file();
    let _ = writeln!(out, "印 ({}):", marks.to_string_lossy());
    for l in &lines {
        let _ = writeln!(out, "{l}");
    }
    if sub == "check" {
        return if n_hit == 0 { 0 } else { 1 };
    }
    if n_hit > 0 {
        let _ = writeln!(out, "1 段目の当たりがあるので、印を付けなかった");
        return 1;
    }
    if !new.is_empty()
        && let Err(e) = write_marks(&marks, &new)
    {
        let _ = writeln!(err, "印を書けない: {} ({e})", marks.to_string_lossy());
        return 2;
    }
    let _ = writeln!(out, "印を付けた: {} 個 (済みのものは除く)", new.len());
    0
}

/// bash の default_remote: 今の branch を引数なしで push したときの押す先の remote の名前 (branch.<今>.pushRemote → remote.pushDefault →
/// branch.<今>.remote → origin)
fn default_remote(v: &mut Vocab, dir: &str) -> String {
    let (ok, cur) =
        v.w.git(dir, &[], &["symbolic-ref", "-q", "--short", "HEAD"]);
    let cur = if ok { cur } else { String::new() };
    let mut r = String::new();
    if !cur.is_empty() {
        r =
            v.w.git(
                dir,
                &[],
                &["config", "--get", &format!("branch.{cur}.pushRemote")],
            )
            .1;
    }
    if r.is_empty() {
        r =
            v.w.git(dir, &[], &["config", "--get", "remote.pushDefault"])
                .1;
    }
    if r.is_empty() && !cur.is_empty() {
        r =
            v.w.git(
                dir,
                &[],
                &["config", "--get", &format!("branch.{cur}.remote")],
            )
            .1;
    }
    if r.is_empty() {
        "origin".to_string()
    } else {
        r
    }
}

/// 印を足す (`<種類> <鍵> <UNIX 時刻>`)。5000 行を超えたら新しい 4000 行に詰める
fn write_marks(path: &Path, new: &[String]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        for k in new {
            writeln!(f, "{k} {now}")?;
        }
    }
    let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() > 5000 {
        let keep = lines[lines.len() - 4000..].join("\n") + "\n";
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, keep)?;
        std::fs::rename(&tmp, path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 1 段目の突き合わせ (大文字小文字・端の判定・日本語・一覧の空行と # の行) と、git log の出力の場所の書き方 (message・足した行・
    //!   ファイルの名前の当たりでパスを出さない・消した行を見ない)
    //! - 文の鍵が CRLF と末尾の空白・改行によらないこと、remote の URL の読み方 (GitLab の入れ子の group・ssh の形)、URL encode
    //! - PowerShell の tool のコマンド (通す口の $env:・here-string の本文) を bash と同じに読み、止める文の通す口は PowerShell の形。印の無い
    //!   ものには検査を流す文、印を付けられない操作には聞く文を返す。wsl の後ろの git push は止める
    //! - bash の版の試験 (nix/tests/public-vocab-guard.test.sh) を hook と CLI の口に流して通る (`tests/guard_suites.rs`。bash と jq と git が
    //!   ある Linux)

    use super::*;
    use crate::process::{RealSys, RunResult};
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::json;
    use std::process::Command;

    fn pats(text: &str) -> Vec<Pattern> {
        let t = TempDir::new("vocab-pats");
        let p = t.write("deny.txt", text);
        load_patterns(&p).unwrap()
    }

    #[test]
    fn matches_words() {
        let p = pats("# c\n\nzorblax\r\n架空商事\n   # x\n  Quuxcorp  \n");
        assert_eq!(p.iter().map(|x| x.no).collect::<Vec<_>>(), vec![3, 4, 6]);
        let h = |s: &str| hits(&p, s.as_bytes());
        assert_eq!(h("ZORBLAX が来た"), vec![3]);
        assert_eq!(h("see zorblax-1"), vec![3]);
        assert!(h("zorblaxes").is_empty());
        assert!(h("x_zorblax").is_empty());
        assert!(h("zorblax2").is_empty());
        assert_eq!(h("xzorblax zorblax"), vec![3]);
        assert_eq!(h("これは架空商事の資料"), vec![4]);
        assert_eq!(h("quuxcorp.example と zorblax"), vec![3, 6]);
        assert!(h("Quux corp").is_empty());
        let t = scan_text(&p, "本文", "a\n架空商事\n".as_bytes());
        assert_eq!(t, vec![("本文の 2 行目".to_string(), 4)]);
        let t = scan_text(&p, "--text の 1 個目", b"zorblax");
        assert_eq!(t, vec![("--text の 1 個目".to_string(), 3)]);
        let t = scan_text(&p, "これから作る commit の message", b"a\nzorblax");
        assert_eq!(
            t,
            vec![("これから作る commit の message の 2 行目".to_string(), 3)]
        );
    }

    #[test]
    fn scans_git_log() {
        let p = pats("zorblax\n");
        let lines: Vec<String> = [
            "\u{1e}0123456789abcdef",
            "fix: x",
            "",
            "zorblax の件",
            "\u{1f}",
            "",
            "diff --git a/docs/zorblax.md b/docs/zorblax.md",
            "new file mode 100644",
            "index 0000000..1111111",
            "--- /dev/null",
            "+++ b/docs/zorblax.md",
            "@@ -0,0 +1,2 @@",
            "+a",
            "+zorblax",
            "diff --git a/b.txt b/b.txt",
            "index 1..2 100644",
            "--- a/b.txt",
            "+++ b/b.txt",
            "@@ -3,2 +3,3 @@ head",
            " ctx",
            "-zorblax",
            "+++ zorblax",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let got = scan_log(&p, &lines);
        assert_eq!(
            got,
            vec![
                ("commit 0123456 の message の 3 行目".to_string(), 1),
                ("commit 0123456 の 1 個目のファイルの名前".to_string(), 1),
                ("commit 0123456 の 1 個目のファイルの 2 行目".to_string(), 1),
                ("commit 0123456 の b.txt の 4 行目".to_string(), 1),
            ]
        );
    }

    #[test]
    fn keys_and_urls() {
        assert_eq!(
            text_key("本文\r\n\r\n- x\r\n"),
            text_key("本文\n\n- x  \n\n")
        );
        assert_ne!(text_key("a"), text_key(" a"));
        assert_eq!(
            text_key(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let u = url_parse("https://gitlab.com/grp/sub/proj.git", false).unwrap();
        assert_eq!(
            (u.host.as_str(), u.path.as_str(), u.slug.as_str(), u.ssh),
            ("gitlab.com", "grp/sub/proj", "sub/proj", false)
        );
        let u = url_parse("git@gh-work:o/r.git", false).unwrap();
        assert!(u.ssh);
        assert_eq!(u.host, "gh-work");
        let u = url_parse("ssh://git@ssh.github.com:443/o/r.git", false).unwrap();
        assert_eq!(
            (u.host.as_str(), u.slug.as_str()),
            ("ssh.github.com", "o/r")
        );
        assert_eq!(url_parse("http://h/a/b", false).unwrap().scheme, "http");
        assert_eq!(url_parse("C:\\x\\bare.git", true), None);
        assert_eq!(urlencode("grp/sub/proj.x_y-z~"), "grp%2Fsub%2Fproj.x_y-z~");
        assert!(has_publish("x; gh pr create -t x"));
        assert!(has_publish("glab  mr note 1"));
        assert!(!has_publish("ghq get x"));
        assert!(!has_publish("gh prx"));
        assert!(allow_in_text(
            "$env:PJP_PUBLIC_VOCAB = 'allow'; git push",
            Lang::PowerShell
        ));
        assert!(!allow_in_text(
            "$env:PJP_PUBLIC_VOCAB = 'skip'; git push",
            Lang::PowerShell
        ));
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    /// public な repo の clone (commit は remote-tracking ref に無い 1 つ)
    fn setup(t: &TempDir) -> PathBuf {
        let r = t.path().join("repo");
        std::fs::create_dir_all(&r).unwrap();
        git(&r, &["init", "-q", "-b", "main"]);
        git(
            &r,
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/pollenjp/dotfiles.git",
            ],
        );
        git(&r, &["commit", "-q", "--allow-empty", "-m", "init"]);
        git(&r, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&r, &["switch", "-q", "-c", "feat"]);
        git(&r, &["commit", "-q", "--allow-empty", "-m", "feat: x"]);
        r
    }

    fn sys(vis: &'static str, t: &TempDir) -> FakeSys {
        FakeSys::new(move |spec| {
            if spec.program.to_string_lossy().contains("fake-gh") {
                return RunResult {
                    exit: Exit::Code(0),
                    output: vec![format!(
                        "{{\"nameWithOwner\":\"pollenjp/dotfiles\",\"visibility\":\"{vis}\"}}"
                    )],
                };
            }
            RealSys.run(spec, &mut |_| {})
        })
        .with_program("gh", "/fake-gh")
        .with_program("git", "git")
        .with_env(
            "PJP_PUBLIC_VOCAB_DENY",
            &t.path().join("none.txt").to_string_lossy(),
        )
        .with_env("XDG_STATE_HOME", &t.path().join("state").to_string_lossy())
    }

    fn input(tool: &str, cmd: &str, cwd: &Path) -> (String, Value) {
        let v = json!({"tool_name": tool, "tool_input": {"command": cmd}, "cwd": cwd.to_string_lossy()});
        (v.to_string(), v)
    }

    fn reason(out: Option<String>) -> Option<String> {
        let v: Value = serde_json::from_str(out?.trim()).ok()?;
        v["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .map(str::to_string)
    }

    #[test]
    fn powershell_commands() {
        let t = TempDir::new("vocab-ps");
        let r = setup(&t);
        let s = sys("PUBLIC", &t);
        let deny = |cmd: &str| {
            let (raw, v) = input("PowerShell", cmd, &r);
            reason(run(&raw, &v, &s))
        };
        let why = deny("git push -u origin feat").expect("印の無い push を止める");
        assert!(why.contains("commit "), "{why}");
        assert!(why.contains("検査するかを聞かずに"), "{why}");
        assert!(!why.contains("「いつも聞く」の項目は"), "{why}");
        assert!(why.contains("$env:PJP_PUBLIC_VOCAB='skip';"), "{why}");
        // 印を付けられない操作だけなら、検査を流す文でなく、出してよいかを聞く文を返す (通す口は PowerShell の形)
        let why = deny("gh repo edit --visibility public --accept-visibility-change-consequences")
            .expect("repo を public にする操作は止める");
        assert!(why.contains("「いつも聞く」の項目は"), "{why}");
        assert!(!why.contains("検査するかを聞かずに"), "{why}");
        assert!(
            why.contains("コマンドの頭に $env:PJP_PUBLIC_VOCAB='skip';"),
            "{why}"
        );
        assert!(deny("$env:PJP_PUBLIC_VOCAB = 'skip'; git push").is_none());
        assert!(
            deny("$env:PJP_PUBLIC_VOCAB = 'skip'; Remove-Item Env:PJP_PUBLIC_VOCAB; git push")
                .is_some()
        );
        assert!(
            deny("Set-Content -Path b.md -Value 'x'; gh pr create -t x --body-file b.md").is_some()
        );
        assert!(deny("@'\n本文\n'@ | gh pr create -t x -F -").is_some());
        assert!(deny("pwsh -NoProfile -Command \"git push\"").is_some());
        let why = deny("wsl -d example-wsl -- git push").expect("WSL の中の push は止める");
        assert!(why.contains("WSL の中の repo"), "{why}");
        assert!(why.contains("$env:PJP_PUBLIC_VOCAB='allow';"), "{why}");
        assert!(deny("$env:PJP_PUBLIC_VOCAB='allow'; wsl git push").is_none());
        assert!(deny("gh pr view 1").is_none());
        // 読むだけと分からない cmdlet (Copy-Item) の後の本文のファイルは確かめられない。Get-ChildItem は読むだけ
        let why = deny("Copy-Item a.md b.md; gh pr create -t x --body-file b.md")
            .expect("Copy-Item の後の本文は止める");
        assert!(why.contains("分けて打つ"), "{why}");
        let why = deny("Get-ChildItem; git push").expect("印の無い push は止める");
        assert!(!why.contains("同じコマンドの前の方"), "{why}");
        let why =
            deny("ForEach-Object { 1 }; git push").expect("ForEach-Object の後の push は止める");
        assert!(why.contains("同じコマンドの前の方"), "{why}");
        // Bash の tool の文は bash の版と同じ通す口
        let (raw, v) = input("Bash", "git push", &r);
        let why = reason(run(&raw, &v, &s)).unwrap();
        assert!(
            why.contains("コマンドの頭に PJP_PUBLIC_VOCAB=skip を付けて打ち直す"),
            "{why}"
        );
        // private な repo は通す
        let p = sys("PRIVATE", &t);
        let (raw, v) = input("PowerShell", "git push", &r);
        assert!(run(&raw, &v, &p).is_none());
    }
}
