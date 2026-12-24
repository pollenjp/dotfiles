//! pr_gate (Go) の「コマンドの中の gh pr を見つける」の写し: コマンドの文字から、gh が `pr create`・`pr new`・`pr ready` として起こされる所
//! (止める候補) と `REF_REVIEW_SKIP=<わけ>` を集める。
//!
//! 写した元は、repo の ref-review の skill の `scripts/cmd/pr_gate/main.go` (agent-skills の `pjp-ref-review-builder` の雛形の写し。この repo では
//! `.claude/skills/pjp-dotfiles-ref-review/scripts/cmd/pr_gate/main.go`)。関数の順と字の数え方 (元は `[]rune` なので code point) を元のまま
//! 写し、見分けを足さない (PowerShell の tool の文も sh の字句として読む。良くするなら雛形を先に直し、ここはそれを追う)。元と食い違わないことは
//! `tests/ref_review_gate.rs` が確かめる (元の sha256・定数の表・同じ入力を元にも流した突き合わせ)。
//!
//! 元と違うのは OS で答えの変わる所だけ: cd の行き先 (`Paths`)。Linux は元 (Unix の filepath) と同じに組み、Windows は `\`・ドライブ (`C:/`)・
//! UNC・Git Bash の `/c/…` を読む (元を Windows で流すと Windows の filepath で組むが、Git Bash の `/c/…` は読めない)。

/// 通す印の名前 (`REF_REVIEW_SKIP=<わけ>`・PowerShell の `$env:REF_REVIEW_SKIP=<わけ>`)
pub const SKIP_VAR: &str = "REF_REVIEW_SKIP";
/// 止める gh pr のサブコマンド
pub const GATED: [&str; 3] = ["create", "new", "ready"];
/// 付いていれば止めないオプション
pub const NOT_GATED_FLAGS: [&str; 3] = ["--help", "-h", "--dry-run"];
/// `-c` の後ろを読み直す shell
pub const SHELLS: [&str; 8] = ["sh", "bash", "zsh", "dash", "ksh", "mksh", "ash", "fish"];
/// `-Command`・`-c` の後ろを読み直す PowerShell
pub const POWERSHELLS: [&str; 2] = ["pwsh", "powershell"];
/// 後ろに来るコマンドの前に置ける shell の予約語
pub const KEYWORDS: [&str; 9] = [
    "!", "{", "if", "then", "else", "elif", "do", "while", "until",
];
/// 読み直す深さの上限 (bash -c の中の $(…) の中の…)
pub const MAX_DEPTH: usize = 4;
/// `clean` が、展開される heredoc の本文の置き場所に入れる印 (私用領域の字で、コマンドの字とぶつからない)
const BODY_START: char = '\u{e000}';
const BODY_END: char = '\u{e001}';

/// 後ろのコマンドを起こすだけのコマンドと、値を取るオプション (オプションと値を読み飛ばした次の語が、起こされるコマンド)。元の
/// `WrapperOptions` と同じ並び (試験が元の表と比べる)
pub const WRAPPER_OPTIONS: &[(&str, &[&str])] = &[
    (
        "env",
        &["-u", "-C", "-S", "--unset", "--chdir", "--split-string"],
    ),
    (
        "sudo",
        &[
            "-u", "-g", "-h", "-p", "-C", "-D", "-T", "-r", "-t", "-U", "--user", "--group",
            "--host", "--prompt", "--chdir",
        ],
    ),
    ("doas", &["-u", "-C"]),
    ("timeout", &["-s", "-k", "--signal", "--kill-after"]),
    ("nice", &["-n", "--adjustment"]),
    (
        "ionice",
        &["-c", "-n", "-p", "-P", "-u", "--class", "--classdata"],
    ),
    (
        "stdbuf",
        &["-i", "-o", "-e", "--input", "--output", "--error"],
    ),
    (
        "xargs",
        &[
            "-n",
            "-I",
            "-L",
            "-P",
            "-s",
            "-d",
            "-E",
            "-a",
            "--max-args",
            "--replace",
            "--max-lines",
            "--max-procs",
        ],
    ),
    ("time", &["-f", "-o", "--format", "--output"]),
    ("exec", &["-a"]),
    ("caffeinate", &["-w", "-t"]),
    ("command", &[]),
    ("builtin", &[]),
    ("nohup", &[]),
];

/// 見るコマンド: 文字列 (Claude Code の Bash・PowerShell の tool) か argv の並び
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Text(String),
    Argv(Vec<String>),
}

/// 止める候補の gh pr。`cwd` か `rev` が None なら、手元と結べないので見ない
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gated {
    pub cwd: Option<String>,
    pub rev: Option<String>,
}

/// 見た結果: 止める候補 (見つけた順) と、`REF_REVIEW_SKIP=<わけ>` があったか
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub gated: Vec<Gated>,
    pub skip: bool,
}

/// cd の行き先の組み方 (元の filepath)。`home` は `~` の行き先 (Linux は HOME、Windows は USERPROFILE)。None か空なら `~` を組まない
#[derive(Clone, Debug)]
pub struct Paths {
    pub home: Option<String>,
    pub windows: bool,
}

impl Paths {
    /// この OS の組み方
    pub fn native(home: Option<String>) -> Self {
        Paths {
            home,
            windows: cfg!(windows),
        }
    }

    /// 元の expandUserHome。`~` と `~/…`・`~\…` だけを組む (`~user` は組まずにそのまま返す)
    fn expanduser(&self, path: &str) -> String {
        let rest = if path == "~" {
            ""
        } else if let Some(rest) = path.strip_prefix("~/").or(path.strip_prefix("~\\")) {
            rest
        } else {
            return path.to_string();
        };
        let Some(home) = self.home.as_deref().filter(|h| !h.is_empty()) else {
            return path.to_string();
        };
        let home = if self.windows {
            norm_windows(home)
        } else {
            home.to_string()
        };
        // 重なった `/` と末尾の `/` は、resolve が詰める
        format!("{home}/{rest}")
    }

    /// 元の resolveCd の終わり (絶対パスでなければ cwd につなぎ、filepath.Clean で詰める)。Windows で組めない形 (別のドライブの `D:foo`) は None
    fn resolve(&self, cwd: &str, target: &str) -> Option<String> {
        if !self.windows {
            let joined = if target.starts_with('/') {
                target.to_string()
            } else if cwd.is_empty() || cwd.ends_with('/') {
                format!("{cwd}{target}")
            } else {
                format!("{cwd}/{target}")
            };
            return Some(clean_posix(&joined));
        }
        let cwd = norm_windows(cwd);
        let target = norm_windows(target);
        let (root, _) = split_root_windows(&target);
        let joined = if !root.is_empty() && root.ends_with('/') {
            // C:/…・//server/share/… (Git Bash の /c/… も norm_windows が C:/… にした)
            target
        } else if root.is_empty() && target.starts_with('/') {
            // ドライブの無い /x は、cwd のドライブ (か UNC の共有) の根から
            let (cwd_root, _) = split_root_windows(&cwd);
            format!("{}{}", cwd_root.trim_end_matches('/'), target)
        } else if !root.is_empty() {
            // D:foo (ドライブの今の dir から): cwd と同じドライブなら cwd から、違えば読めない
            let (cwd_root, _) = split_root_windows(&cwd);
            if !cwd_root
                .to_ascii_lowercase()
                .starts_with(&root.to_ascii_lowercase())
            {
                return None;
            }
            let rest = &target[root.len()..];
            format!("{}/{rest}", cwd.trim_end_matches('/'))
        } else if cwd.is_empty() || cwd.ends_with('/') {
            format!("{cwd}{target}")
        } else {
            format!("{cwd}/{target}")
        };
        Some(normpath_windows(&joined))
    }
}

/// Windows のパスを `/` の形にする (`\` を `/` に、Git Bash の `/c/…` を `C:/…` に)
pub fn norm_windows(p: &str) -> String {
    let p = p.replace('\\', "/");
    let b = p.as_bytes();
    if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/')
    {
        let rest = if b.len() == 2 { "/" } else { &p[2..] };
        return format!("{}:{rest}", (b[1] as char).to_ascii_uppercase());
    }
    p
}

/// `/` の形の Windows のパスの根と残り: `C:/`・`C:` (ドライブの今の dir)・`//server/share/`・無し
fn split_root_windows(p: &str) -> (String, String) {
    let b = p.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        if b.len() >= 3 && b[2] == b'/' {
            return (p[..3].to_string(), p[3..].to_string());
        }
        return (p[..2].to_string(), p[2..].to_string());
    }
    if p.starts_with("//") && !p.starts_with("///") {
        // //server/share/rest
        let rest = &p[2..];
        let mut parts = rest.splitn(3, '/');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        let tail = parts.next().unwrap_or("");
        if !server.is_empty() && !share.is_empty() {
            return (format!("//{server}/{share}/"), tail.to_string());
        }
    }
    (String::new(), p.to_string())
}

/// Unix の filepath.Clean (`.`・`..`・重なった `/` を詰める。`..` は根より上に出ない。空は `.`)
fn clean_posix(path: &str) -> String {
    let rooted = path.starts_with('/');
    let mut comps: Vec<&str> = Vec::new();
    for comp in path.split('/') {
        match comp {
            "" | "." => {}
            ".." if comps.last().is_some_and(|c| *c != "..") => {
                comps.pop();
            }
            ".." if rooted => {}
            _ => comps.push(comp),
        }
    }
    let joined = comps.join("/");
    if rooted {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

/// `/` の形の Windows のパスを詰める (`.`・`..`・重なった `/`。根より上には出ない)
fn normpath_windows(path: &str) -> String {
    let (root, rest) = split_root_windows(path);
    let mut comps: Vec<&str> = Vec::new();
    for comp in rest.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            if comps.last().is_some_and(|c| *c != "..") {
                comps.pop();
            } else if root.is_empty() {
                comps.push(comp);
            }
            continue;
        }
        comps.push(comp);
    }
    let joined = format!("{root}{}", comps.join("/"));
    if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

// ---- 字の道具 (元は `[]rune` の添字で数えるので、char の並びで数える。空白は元の unicode.IsSpace と同じ Unicode の White_Space で、
// char::is_whitespace と同じ)

/// 元の isAllDigits: ASCII の数字だけか (空は違う)
fn is_all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `t[i:]` が `pat` で始まるか
fn starts(t: &[char], i: usize, pat: &str) -> bool {
    (i..).zip(pat.chars()).all(|(k, p)| t.get(k) == Some(&p))
}

/// 元の runeIndex
fn find(t: &[char], c: char, from: usize) -> Option<usize> {
    (from..t.len()).find(|&k| t[k] == c)
}

/// `t[a:b]` (はみ出した添字は端に寄せる)
fn sub(t: &[char], a: usize, b: usize) -> String {
    let n = t.len();
    let (a, b) = (a.min(n), b.min(n));
    if a >= b {
        String::new()
    } else {
        t[a..b].iter().collect()
    }
}

/// 元の assignmentRe (`[A-Za-z_][A-Za-z0-9_]*=` を頭で当てる)
fn is_assignment(w: &str) -> bool {
    let b = w.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_alphabetic() || b[0] == b'_') {
        return false;
    }
    let mut k = 1;
    while k < b.len() && (b[k].is_ascii_alphanumeric() || b[k] == b'_') {
        k += 1;
    }
    k < b.len() && b[k] == b'='
}

/// 元の progBasename: 最後の `/`・`\` の後ろ。`.exe` (大文字小文字を問わない) を外す
pub fn basename(word: &str) -> String {
    let replaced = word.replace('\\', "/");
    let base = replaced.rsplit('/').next().unwrap_or("");
    let chars: Vec<char> = base.chars().collect();
    let n = chars.len();
    if n >= 4 {
        let tail: String = chars[n - 4..].iter().collect::<String>().to_lowercase();
        if tail == ".exe" {
            return chars[..n - 4].iter().collect();
        }
    }
    base.to_string()
}

// ---- heredoc・$(…)・`…` の読み方 (元の heredocWord から lexShell まで)

/// 元の heredocWord: `<<` の後ろの終わりの印 (引用符と `\` を外したもの)・その次の位置・引用符か `\` で囲んだか
fn heredoc_word(t: &[char], mut j: usize) -> (String, usize, bool) {
    let mut word = String::new();
    let mut quoted = false;
    let n = t.len();
    while j < n {
        let c = t[j];
        if c == '\'' || c == '"' {
            let Some(end) = find(t, c, j + 1) else {
                return (String::new(), j, true);
            };
            word.push_str(&sub(t, j + 1, end));
            quoted = true;
            j = end + 1;
            continue;
        }
        if c == '\\' && j + 1 < n {
            word.push(t[j + 1]);
            quoted = true;
            j += 2;
            continue;
        }
        if c.is_whitespace() || ";&|<>()".contains(c) {
            break;
        }
        word.push(c);
        j += 1;
    }
    (word, j, quoted)
}

/// 元の parseHeredocOp: `t[i:]` が heredoc の `<<` なら (タブを外すか, 終わりの印, 次の位置, 囲んだか)。`<<<` と、印の無い `<<` は None
fn heredoc_op(t: &[char], i: usize) -> Option<(bool, String, usize, bool)> {
    if starts(t, i, "<<<") || !starts(t, i, "<<") {
        return None;
    }
    let mut j = i + 2;
    let strip_tabs = j < t.len() && t[j] == '-';
    if strip_tabs {
        j += 1;
    }
    while j < t.len() && (t[j] == ' ' || t[j] == '\t') {
        j += 1;
    }
    let (word, j, quoted) = heredoc_word(t, j);
    if word.is_empty() {
        return None;
    }
    Some((strip_tabs, word, j, quoted))
}

/// 元の skipHeredocBody: heredoc の本文を、終わりの印の行まで読み飛ばす。(次の位置, 本文)
fn skip_body(t: &[char], mut i: usize, strip_tabs: bool, word: &str) -> (usize, String) {
    let n = t.len();
    let mut body: Vec<String> = Vec::new();
    while i < n {
        let end = find(t, '\n', i);
        let mut line = sub(t, i, end.unwrap_or(n));
        i = end.map_or(n, |e| e + 1);
        while line.ends_with('\r') {
            line.pop();
        }
        let seen = if strip_tabs {
            line.trim_start_matches('\t')
        } else {
            line.as_str()
        };
        if seen == word {
            break;
        }
        body.push(line);
    }
    (i, body.join("\n"))
}

/// 元の arithEnd: `$((` の後ろ (start) から、閉じる `))` の次の位置
fn arith_end(t: &[char], start: usize) -> usize {
    let mut depth: i64 = 2;
    let mut i = start;
    while i < t.len() {
        if t[i] == '(' {
            depth += 1;
        } else if t[i] == ')' {
            depth -= 1;
            if depth == 0 {
                return i + 1;
            }
        }
        i += 1;
    }
    t.len()
}

/// 元の backtickEnd: `` ` `` の後ろ (start) から、閉じる `` ` `` の位置 (`\` で逃がしたものは飛ばす)
fn backtick_end(t: &[char], start: usize) -> usize {
    let mut i = start;
    while i < t.len() && t[i] != '`' {
        i += if t[i] == '\\' { 2 } else { 1 };
    }
    i.min(t.len())
}

/// 元の closingParen: `$(` の後ろ (start) から、閉じる `)` の位置。引用符・heredoc の本文・`$((…))` の中の括弧は数えない。無ければ長さ
fn closing_paren(t: &[char], start: usize) -> usize {
    let mut depth: i64 = 1;
    let mut quote: Option<char> = None;
    let mut pending: Vec<(bool, String)> = Vec::new();
    let mut i = start;
    let n = t.len();
    while i < n {
        let c = t[i];
        if quote == Some('\'') {
            if c == '\'' {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '\\' {
            i += 2;
            continue;
        }
        if quote == Some('"') {
            if c == '"' {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '\n' && !pending.is_empty() {
            i += 1;
            for (strip_tabs, word) in std::mem::take(&mut pending) {
                i = skip_body(t, i, strip_tabs, &word).0;
            }
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
        } else if starts(t, i, "$((") {
            i = arith_end(t, i + 3);
            continue;
        } else if starts(t, i, "<<") {
            if let Some((strip_tabs, word, j, _)) = heredoc_op(t, i) {
                pending.push((strip_tabs, word));
                i = j;
                continue;
            }
            i += if starts(t, i, "<<<") { 3 } else { 2 };
            continue;
        } else if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
        i += 1;
    }
    n
}

/// 元の cleanShellText: 引用符の外の、行の続き (`\` と改行)・コメント (語の頭の `#` から行末)・heredoc の本文を除く。展開される heredoc
/// (終わりの印を囲まないもの) の本文は bodies に入れ、`<<` の後ろに印 (BODY_START 番号 BODY_END) を残す (本文の `$(…)` は、その heredoc を
/// 読むコマンドの前に動く)。`$((…))` の中の `<<` は heredoc にしない
fn clean(t: &[char]) -> (Vec<char>, Vec<String>) {
    let mut out: Vec<char> = Vec::new();
    let mut bodies: Vec<String> = Vec::new();
    let mut quote: Option<char> = None;
    let mut prev = '\n';
    let mut arith: u64 = 0;
    let mut pending: Vec<(bool, String, Option<usize>)> = Vec::new();
    let mut i = 0;
    let n = t.len();
    while i < n {
        let c = t[i];
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' && q == '"' && i + 1 < n {
                out.push(t[i + 1]);
                prev = t[i + 1];
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            prev = c;
            i += 1;
            continue;
        }
        if c == '\n' {
            out.push(c);
            prev = c;
            i += 1;
            for (strip_tabs, word, index) in std::mem::take(&mut pending) {
                let (next, body) = skip_body(t, i, strip_tabs, &word);
                i = next;
                if let Some(index) = index {
                    bodies[index] = body;
                }
            }
            continue;
        }
        if c == '\\' && i + 1 < n {
            if t[i + 1] == '\n' {
                i += 2; // 行の続き
                continue;
            }
            out.push(c);
            out.push(t[i + 1]);
            prev = t[i + 1];
            i += 2;
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
            out.push(c);
            prev = c;
            i += 1;
            continue;
        }
        if starts(t, i, "$((") {
            arith += 1;
            out.extend(['$', '(', '(']);
            prev = '(';
            i += 3;
            continue;
        }
        if arith > 0 && starts(t, i, "))") {
            arith -= 1;
            out.extend([')', ')']);
            prev = ')';
            i += 2;
            continue;
        }
        if c == '#' && (prev.is_whitespace() || ";&|()<>`".contains(prev)) {
            match find(t, '\n', i) {
                None => break,
                Some(end) => {
                    i = end;
                    continue;
                }
            }
        }
        if starts(t, i, "<<<") {
            out.extend(['<', '<', '<']);
            prev = '<';
            i += 3;
            continue;
        }
        let op = if arith > 0 { None } else { heredoc_op(t, i) };
        if let Some((strip_tabs, word, j, quoted)) = op {
            out.extend_from_slice(&t[i..j]);
            if quoted {
                pending.push((strip_tabs, word, None));
            } else {
                pending.push((strip_tabs, word, Some(bodies.len())));
                out.push(BODY_START);
                out.extend(bodies.len().to_string().chars());
                out.push(BODY_END);
                bodies.push(String::new());
            }
            prev = 'x';
            i = j;
            continue;
        }
        out.push(c);
        prev = c;
        i += 1;
    }
    (out, bodies)
}

/// 元の extractSubstitutions: `$(…)` と `` `…` `` の中身。一重引用符の中と `\` で逃がした `` ` `` は数えず、二重引用符の中は数える (shell と同じ)。
/// `quotes` が false なら heredoc の本文 (引用符は字のまま)
fn substitutions(t: &[char], quotes: bool) -> Vec<String> {
    let mut found = Vec::new();
    let mut quote: Option<char> = None;
    let mut i = 0;
    let n = t.len();
    while i < n {
        let c = t[i];
        if quote == Some('\'') {
            if c == '\'' {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '\\' {
            i += 2;
            continue;
        }
        if quotes && quote == Some('"') && c == '"' {
            quote = None;
        } else if quotes && quote.is_none() && (c == '\'' || c == '"') {
            quote = Some(c);
        } else if starts(t, i, "$((") {
            i = arith_end(t, i + 3);
            continue;
        } else if starts(t, i, "$(") {
            let end = closing_paren(t, i + 2);
            found.push(sub(t, i + 2, end));
            i = end + 1;
            continue;
        } else if c == '`' {
            let end = backtick_end(t, i + 1);
            found.push(sub(t, i + 1, end));
            i = end + 1;
            continue;
        }
        i += 1;
    }
    found
}

/// 元の readDoubleQuoted: `"` の後ろ (i) から、閉じる `"` の次の位置・中の字・中の `$(…)` と `` `…` `` の中身
fn double_quoted(t: &[char], mut i: usize) -> (usize, String, Vec<String>) {
    let mut out = String::new();
    let mut subs = Vec::new();
    let n = t.len();
    while i < n && t[i] != '"' {
        let c = t[i];
        if c == '\\' && i + 1 < n && "\"\\$`\n".contains(t[i + 1]) {
            if t[i + 1] != '\n' {
                out.push(t[i + 1]);
            }
            i += 2;
            continue;
        }
        if starts(t, i, "$((") {
            let end = arith_end(t, i + 3);
            out.push_str(&sub(t, i, end));
            i = end;
            continue;
        }
        if starts(t, i, "$(") {
            let end = closing_paren(t, i + 2);
            subs.push(sub(t, i + 2, end));
            out.push_str(&sub(t, i, end + 1));
            i = end + 1;
            continue;
        }
        if c == '`' {
            let end = backtick_end(t, i + 1);
            subs.push(sub(t, i + 1, end));
            out.push_str(&sub(t, i, end + 1));
            i = end + 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    (i + 1, out, subs)
}

/// 1 つのコマンド: 語の並びと、その前に動く `$(…)`・`` `…` ``・展開される heredoc の中身
#[derive(Debug, Default)]
struct Command {
    words: Vec<String>,
    subs: Vec<String>,
}

/// lex の並び: コマンドとサブシェルの開き閉じ
#[derive(Debug)]
enum Item {
    Open,
    Close,
    Cmd(Command),
}

/// lex の途中の語とコマンド (元の lexShell の endWord・endCommand)
struct Lexer {
    items: Vec<Item>,
    command: Command,
    word: String,
    in_word: bool,
}

impl Lexer {
    fn end_word(&mut self) {
        if self.in_word {
            self.command.words.push(std::mem::take(&mut self.word));
        }
        self.word.clear();
        self.in_word = false;
    }

    fn end_command(&mut self) {
        self.end_word();
        if !self.command.words.is_empty() || !self.command.subs.is_empty() {
            self.items
                .push(Item::Cmd(std::mem::take(&mut self.command)));
        }
        self.command = Command::default();
    }
}

/// 元の lexShell: clean した字を、コマンドとサブシェルの開き閉じの並びに分ける
fn lex(t: &[char], bodies: &[String]) -> Vec<Item> {
    let mut lx = Lexer {
        items: Vec::new(),
        command: Command::default(),
        word: String::new(),
        in_word: false,
    };
    let mut i = 0;
    let n = t.len();
    while i < n {
        let c = t[i];
        if c == BODY_START {
            // コマンドに私用領域の字があって印に見えるものは飛ばす (閉じていなければ、そこから後ろを読まない)
            let Some(end) = find(t, BODY_END, i) else {
                break;
            };
            let index = sub(t, i + 1, end).parse::<i64>().ok();
            let body = index
                .and_then(|n| usize::try_from(n).ok())
                .and_then(|n| bodies.get(n));
            if let Some(body) = body {
                let chars: Vec<char> = body.chars().collect();
                lx.command.subs.extend(substitutions(&chars, false));
            }
            i = end + 1;
        } else if c == ' ' || c == '\t' || c == '\r' {
            lx.end_word();
            i += 1;
        } else if c == '\n' || c == ';' || c == '|' {
            lx.end_command();
            i += 1;
        } else if c == '&' {
            if starts(t, i, "&>") {
                // &> <file> (出力の向け先)
                lx.end_word();
                let mut j = i + 2;
                while j < n && t[j] == '>' {
                    j += 1;
                }
                lx.command.words.push(sub(t, i, j));
                i = j;
            } else {
                lx.end_command();
                i += 1;
            }
        } else if c == '(' || c == ')' {
            lx.end_command();
            lx.items
                .push(if c == '(' { Item::Open } else { Item::Close });
            i += 1;
        } else if c == '<' || c == '>' {
            lx.end_word();
            let mut j = i + 1;
            while j < n && "<>&".contains(t[j]) {
                j += 1;
            }
            lx.command.words.push(sub(t, i, j));
            i = j;
        } else if c == '\\' {
            if i + 1 < n {
                lx.word.push(t[i + 1]);
                lx.in_word = true;
            }
            i += 2;
        } else if c == '\'' {
            let end = find(t, '\'', i + 1).unwrap_or(n);
            lx.word.push_str(&sub(t, i + 1, end));
            lx.in_word = true;
            i = end + 1;
        } else if c == '"' {
            let (next, inner, subs) = double_quoted(t, i + 1);
            i = next;
            lx.word.push_str(&inner);
            lx.command.subs.extend(subs);
            lx.in_word = true;
        } else if starts(t, i, "$((") {
            let end = arith_end(t, i + 3);
            lx.word.push_str(&sub(t, i, end));
            lx.in_word = true;
            i = end;
        } else if starts(t, i, "$(") {
            let end = closing_paren(t, i + 2);
            lx.command.subs.push(sub(t, i + 2, end));
            lx.word.push_str(&sub(t, i, end + 1));
            lx.in_word = true;
            i = end + 1;
        } else if c == '`' {
            let end = backtick_end(t, i + 1);
            lx.command.subs.push(sub(t, i + 1, end));
            lx.word.push_str(&sub(t, i, end + 1));
            lx.in_word = true;
            i = end + 1;
        } else {
            lx.word.push(c);
            lx.in_word = true;
            i += 1;
        }
    }
    lx.end_command();
    lx.items
}

// ---- コマンドを見る (元の shellScriptArg から scanCommands まで)

/// 元の shellScriptArg: `sh -c '<script>'` の `<script>` (`-c` が無ければ None)
fn shell_script(args: &[String]) -> Option<String> {
    let mut saw_c = false;
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if matches!(arg.as_str(), "-o" | "+o" | "-O" | "+O") {
            skip_next = true;
            continue;
        }
        if arg.starts_with('-') || arg.starts_with('+') {
            if !arg.starts_with("--") && arg.chars().skip(1).any(|c| c == 'c') {
                saw_c = true;
            }
            continue;
        }
        return saw_c.then(|| arg.clone());
    }
    None
}

/// 元の afterFlags: args の中の、flags のどれか (小文字にして比べる) より後ろ (無ければ None)
fn after<'a>(args: &'a [String], flags: &[&str]) -> Option<&'a [String]> {
    args.iter()
        .position(|a| flags.contains(&a.to_lowercase().as_str()))
        .map(|i| &args[i + 1..])
}

/// 元の unwrapCommand: 包むコマンド (env・sudo・timeout など) の、オプションと値を読み飛ばした後ろ (起こされるコマンド)
fn wrapped(program: &str, args: &[String], value_options: &[&str]) -> Vec<String> {
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            i += 1;
            break;
        }
        if program == "env" && is_assignment(arg) {
            i += 1;
        } else if arg.starts_with('-') && arg != "-" {
            i += if value_options.contains(&arg.as_str()) {
                2
            } else {
                1
            };
        } else {
            break;
        }
    }
    let rest: &[String] = args.get(i..).unwrap_or(&[]);
    if program == "timeout" {
        rest.get(1..).unwrap_or(&[]).to_vec() // timeout は <時間> の後ろ
    } else {
        rest.to_vec()
    }
}

/// 元の resolveCd: cd・pushd の行き先。読めなければ (cd -・変数・置き換え) None
fn cd(cwd: Option<&str>, args: &[String], paths: &Paths) -> Option<String> {
    let cwd = cwd?;
    let mut k = 0;
    while k < args.len() && args[k].starts_with('-') && args[k] != "-" {
        k += 1;
        if args[k - 1] == "--" {
            break;
        }
    }
    let target = if k >= args.len() {
        paths.expanduser("~")
    } else {
        let word = &args[k];
        if word == "-" || word.contains('$') || word.contains('`') {
            return None;
        }
        paths.expanduser(word)
    };
    paths.resolve(cwd, &target)
}

/// 元の dropRepoFlags: gh の `-R` / `--repo` とその値を除く
fn drop_repo_flags(args: &[String]) -> Vec<String> {
    let mut rest = Vec::new();
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "-R" || arg == "--repo" {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--repo=") || (arg.starts_with("-R") && arg.chars().count() > 2) {
            continue;
        }
        rest.push(arg.clone());
    }
    rest
}

/// 元の findFlagValue: `-H <v>`・`--head <v>`・`--head=<v>`・`-H<v>` の値
fn flag_value(args: &[String], short: &str, long: &str) -> Option<String> {
    for (i, arg) in args.iter().enumerate() {
        if (arg == short || arg == long) && i + 1 < args.len() {
            return Some(args[i + 1].clone());
        }
        if let Some(v) = arg.strip_prefix(&format!("{long}=")) {
            return Some(v.to_string());
        }
        if arg.starts_with(short)
            && arg.chars().count() > short.chars().count()
            && !arg.starts_with("--")
        {
            return Some(arg[short.len()..].to_string());
        }
    }
    None
}

/// 元の scanGh: gh の引数から、止める候補を足す
fn scan_gh(args: &[String], scan: &mut Scan, cwd: Option<&str>) {
    let rest = drop_repo_flags(args);
    if rest.len() < 2 || rest[0] != "pr" || !GATED.contains(&rest[1].as_str()) {
        return;
    }
    let flags = &rest[2..];
    if flags.iter().any(|f| NOT_GATED_FLAGS.contains(&f.as_str())) {
        return;
    }
    let cwd = cwd.map(str::to_string);
    if rest[1] == "ready" {
        if flags.iter().any(|f| f == "--undo") {
            return;
        }
        let rev = match flags.iter().find(|f| !f.starts_with('-')) {
            None => Some("HEAD".to_string()),
            // PR の番号・URL は手元の commit と結べない
            Some(t) if is_all_digits(t) || t.starts_with('#') || t.contains("://") => None,
            Some(t) => Some(t.clone()),
        };
        scan.gated.push(Gated { cwd, rev });
        return;
    }
    let rev = match flag_value(flags, "-H", "--head") {
        // <owner>:<branch> も受ける
        Some(head) => head
            .split_once(':')
            .map_or(head.clone(), |(_, b)| b.to_string()),
        None => "HEAD".to_string(),
    };
    scan.gated.push(Gated {
        cwd,
        rev: Some(rev),
    });
}

/// 元の extractSkipReason: `REF_REVIEW_SKIP=<わけ>` (sh) か `$env:REF_REVIEW_SKIP=<わけ>` (PowerShell。`$env:` と名前の大文字小文字は問わない)
/// の語なら、わけ。ほかは None
pub fn skip_reason(word: &str) -> Option<String> {
    if let Some(reason) = word.strip_prefix(&format!("{SKIP_VAR}=")) {
        return Some(reason.to_string());
    }
    let powershell = format!("$env:{SKIP_VAR}=");
    let (head, reason) = word.split_at_checked(powershell.len())?;
    head.eq_ignore_ascii_case(&powershell)
        .then(|| reason.to_string())
}

/// 元の scanSkipWords: 語の中に、空でないわけの `REF_REVIEW_SKIP=` があれば通す
fn scan_skip(words: &[String], scan: &mut Scan) {
    for word in words {
        if skip_reason(word).is_some_and(|r| !r.trim().is_empty()) {
            scan.skip = true;
        }
    }
}

/// 元の WrapperOptions を引く
fn wrapper_options(program: &str) -> Option<&'static [&'static str]> {
    WRAPPER_OPTIONS
        .iter()
        .find(|(name, _)| *name == program)
        .map(|(_, options)| *options)
}

/// 元の scanArgv: 1 つのコマンドを見る。後ろのコマンドの cwd (cd・pushd で変わる) を返す。包むコマンドの中 (元の再帰) は loop で
/// 読む (元は中の答えの cwd を捨て、外の cwd を返す)
fn scan_argv(
    argv: &[String],
    scan: &mut Scan,
    depth: usize,
    cwd: Option<String>,
    paths: &Paths,
) -> Option<String> {
    let mut argv: Vec<String> = argv.to_vec();
    let mut nested = false;
    loop {
        let mut i = 0;
        while i < argv.len() && (is_assignment(&argv[i]) || KEYWORDS.contains(&argv[i].as_str())) {
            i += 1;
        }
        if i >= argv.len() {
            return cwd;
        }
        let program = basename(&argv[i]);
        let args = &argv[i + 1..];
        if program == "cd" || program == "pushd" {
            return if nested {
                cwd
            } else {
                cd(cwd.as_deref(), args, paths)
            };
        }
        if program == "popd" {
            return if nested { cwd } else { None };
        }
        let mut inner: Option<Vec<String>> = None;
        let mut script: Option<String> = None;
        if program.eq_ignore_ascii_case("gh") {
            scan_gh(args, scan, cwd.as_deref());
        } else if let Some(value_options) = wrapper_options(&program) {
            inner = Some(wrapped(&program, args, value_options));
        } else if program == "op" || program == "mise" {
            // op run … -- <コマンド>・mise exec … -- <コマンド>
            inner = after(args, &["--"]).map(<[String]>::to_vec);
        } else if program == "nix" {
            // nix develop … -c <コマンド>
            inner = after(args, &["-c", "--command"]).map(<[String]>::to_vec);
        } else if program == "nix-shell" {
            // nix-shell --run '<script>'
            script = after(args, &["--run", "--command"]).and_then(|r| r.first().cloned());
        } else if program == "direnv" && args.first().map(String::as_str) == Some("exec") {
            inner = Some(args.get(2..).unwrap_or(&[]).to_vec());
        } else if SHELLS.contains(&program.as_str()) {
            script = shell_script(args);
        } else if POWERSHELLS.contains(&program.as_str()) {
            script = after(args, &["-command", "-c"]).map(|r| r.join(" "));
        } else if program == "cmd" {
            script = after(args, &["/c", "/k"]).map(|r| r.join(" "));
        } else if program == "eval" {
            script = Some(args.join(" "));
        }
        if let Some(inner) = inner.filter(|v| !v.is_empty()) {
            argv = inner;
            nested = true;
            continue;
        }
        if let Some(script) = script {
            scan_text(&script, scan, depth + 1, cwd.clone(), paths);
        }
        return cwd;
    }
}

/// 元の scanText: 文字のコマンドを見る。`(…)` の中の cd は外に漏らさない
fn scan_text(text: &str, scan: &mut Scan, depth: usize, mut cwd: Option<String>, paths: &Paths) {
    if depth > MAX_DEPTH {
        return;
    }
    let chars: Vec<char> = text.chars().collect();
    let (cleaned, bodies) = clean(&chars);
    let mut saved: Vec<Option<String>> = Vec::new();
    for item in lex(&cleaned, &bodies) {
        match item {
            Item::Open => saved.push(cwd.clone()),
            Item::Close => {
                if let Some(before) = saved.pop() {
                    cwd = before;
                }
            }
            Item::Cmd(command) => {
                for s in &command.subs {
                    scan_text(s, scan, depth + 1, cwd.clone(), paths);
                }
                scan_skip(&command.words, scan);
                cwd = scan_argv(&command.words, scan, depth, cwd, paths);
            }
        }
    }
}

/// 元の scanCommands: コマンドの並びを見て、止める候補の gh pr と `REF_REVIEW_SKIP` を集める。`cwd` は最初の今の dir
pub fn scan_commands(commands: &[Input], cwd: Option<&str>, paths: &Paths) -> Scan {
    let mut scan = Scan::default();
    for command in commands {
        match command {
            Input::Argv(argv) => {
                scan_skip(argv, &mut scan);
                scan_argv(argv, &mut scan, 0, cwd.map(str::to_string), paths);
            }
            Input::Text(text) => scan_text(text, &mut scan, 0, cwd.map(str::to_string), paths),
        }
    }
    scan
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - cd の行き先: Linux は元 (expandUserHome と、Unix の filepath の Join・Clean) と同じ。重なった `/` は詰め、`..` は根で止まる
    //! - Windows: `\`・ドライブ・UNC・Git Bash の `/c/…`・ドライブの無い `/x` (cwd のドライブの根から)・`~\…` を組み、別のドライブの `D:foo` は
    //!   読めない (None)
    //! - 字の数え方: PR の番号は ASCII の数字だけ・`.exe` を外す名前・`$env:` の大文字小文字 (ASCII だけを同じと読む)
    //! - 私用領域の字で heredoc の印をまねても、印を飛ばして続きを読む (閉じていない印は、そこから後ろを読まない)
    //! - 包むコマンドの中の cd は、外の cwd を変えない (元の再帰と同じ)
    //!
    //! 見分けの全体は tests/ref_review_gate.rs (見本の fixture と、元に同じ入力を流す突き合わせ)。

    use super::*;

    fn posix() -> Paths {
        Paths {
            home: Some("/home/u".to_string()),
            windows: false,
        }
    }

    fn win() -> Paths {
        Paths {
            home: Some("C:\\Users\\u".to_string()),
            windows: true,
        }
    }

    fn words(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn cd_targets_like_filepath() {
        let p = posix();
        let cd1 = |cwd: &str, args: &[&str]| cd(Some(cwd), &words(args), &p);
        assert_eq!(cd1("/w/repo", &["sub"]).as_deref(), Some("/w/repo/sub"));
        assert_eq!(
            cd1("/w/repo", &["../x/./y//z"]).as_deref(),
            Some("/w/x/y/z")
        );
        assert_eq!(cd1("/w/repo", &["/a/../../b"]).as_deref(), Some("/b"));
        assert_eq!(cd1("/w/repo", &["//srv/x"]).as_deref(), Some("/srv/x"));
        assert_eq!(cd1("/w/repo", &["///srv/x"]).as_deref(), Some("/srv/x"));
        assert_eq!(cd1("/w/repo", &[]).as_deref(), Some("/home/u"));
        assert_eq!(cd1("/w/repo", &["~/r"]).as_deref(), Some("/home/u/r"));
        assert_eq!(cd1("/w/repo", &["~\\r"]).as_deref(), Some("/home/u/r"));
        assert_eq!(
            cd1("/w/repo", &["-P", "--", "-x"]).as_deref(),
            Some("/w/repo/-x")
        );
        assert_eq!(cd1("/w/repo", &["-"]), None);
        assert_eq!(cd1("/w/repo", &["$X"]), None);
        assert_eq!(
            cd1("/w/repo", &["~other/x"]).as_deref(),
            Some("/w/repo/~other/x")
        );
        assert_eq!(cd(None, &words(&["x"]), &p), None);
        assert_eq!(clean_posix(""), ".");
        assert_eq!(clean_posix("a/.."), ".");
        assert_eq!(clean_posix("../a/../.."), "../..");
        assert_eq!(clean_posix("/../.."), "/");
        let home = |home: Option<&str>| Paths {
            home: home.map(str::to_string),
            windows: false,
        };
        assert_eq!(cd(Some("/w"), &[], &home(Some("/"))).as_deref(), Some("/"));
        // HOME が無い・空なら `~` を組まない
        for h in [None, Some("")] {
            assert_eq!(cd(Some("/w"), &[], &home(h)).as_deref(), Some("/w/~"));
        }
    }

    #[test]
    fn cd_targets_on_windows() {
        let p = win();
        let cd1 = |cwd: &str, args: &[&str]| cd(Some(cwd), &words(args), &p);
        assert_eq!(
            cd1("C:\\w\\repo", &["sub"]).as_deref(),
            Some("C:/w/repo/sub")
        );
        assert_eq!(
            cd1("C:\\w\\repo", &["..\\other"]).as_deref(),
            Some("C:/w/other")
        );
        assert_eq!(cd1("C:\\w\\repo", &["D:/x/../y"]).as_deref(), Some("D:/y"));
        assert_eq!(
            cd1("C:\\w\\repo", &["/d/work/r"]).as_deref(),
            Some("D:/work/r")
        );
        assert_eq!(cd1("C:\\w\\repo", &["/c"]).as_deref(), Some("C:/"));
        assert_eq!(cd1("C:\\w\\repo", &["/tmp/x"]).as_deref(), Some("C:/tmp/x"));
        assert_eq!(cd1("C:\\w\\repo", &["C:/../.."]).as_deref(), Some("C:/"));
        assert_eq!(
            cd1("C:\\w\\repo", &["~\\r"]).as_deref(),
            Some("C:/Users/u/r")
        );
        assert_eq!(cd1("C:\\w\\repo", &[]).as_deref(), Some("C:/Users/u"));
        assert_eq!(
            cd1("C:\\w\\repo", &["\\\\srv\\share\\a\\..\\b"]).as_deref(),
            Some("//srv/share/b")
        );
        assert_eq!(
            cd1("\\\\srv\\share\\w", &["/top/x"]).as_deref(),
            Some("//srv/share/top/x")
        );
        // `/x` (1 字) は Git Bash のドライブ X:
        assert_eq!(cd1("\\\\srv\\share\\w", &["/x"]).as_deref(), Some("X:/"));
        assert_eq!(
            cd1("C:\\w\\repo", &["c:sub"]).as_deref(),
            Some("C:/w/repo/sub")
        );
        assert_eq!(cd1("C:\\w\\repo", &["D:sub"]), None);
    }

    #[test]
    fn string_rules() {
        assert!(is_all_digits("42"));
        assert!(!is_all_digits("") && !is_all_digits("4a") && !is_all_digits("\u{0661}"));
        assert_eq!(basename("C:\\Program Files\\GitHub CLI\\gh.EXE"), "gh");
        assert_eq!(basename("/usr/bin/gh"), "gh");
        assert_eq!(basename("gh.exe.bak"), "gh.exe.bak");
        assert_eq!(basename("dir/"), "");
        assert_eq!(skip_reason("REF_REVIEW_SKIP=docs").as_deref(), Some("docs"));
        assert_eq!(skip_reason("$Env:ref_review_skip=x").as_deref(), Some("x"));
        // KELVIN SIGN (U+212A) は小文字にすると k になるが、同じ名前と読まない
        assert_eq!(skip_reason("$env:REF_REVIEW_S\u{212a}IP=y"), None);
        assert_eq!(skip_reason("$env:REF_REVIEW_SKIPX=y"), None);
        assert_eq!(skip_reason("$env:"), None);
        assert!(is_assignment("A_1=") && !is_assignment("1A=") && !is_assignment("A"));
    }

    #[test]
    fn forged_body_marks_are_skipped() {
        let gated = |text: &str| {
            scan_commands(&[Input::Text(text.to_string())], Some("/r"), &posix())
                .gated
                .len()
        };
        assert_eq!(gated("echo \u{e000}9\u{e001} && gh pr create"), 1);
        assert_eq!(gated("echo \u{e000}x\u{e001} && gh pr create"), 1);
        assert_eq!(gated("gh pr new; echo \u{e000}x && gh pr create"), 1);
    }

    #[test]
    fn cd_inside_a_wrapper_does_not_move_the_outer_cwd() {
        let s = scan_commands(
            &[Input::Text(
                "env cd /x; gh pr create; command popd; gh pr new".to_string(),
            )],
            Some("/r"),
            &posix(),
        );
        assert_eq!(
            s.gated,
            vec![
                Gated {
                    cwd: Some("/r".to_string()),
                    rev: Some("HEAD".to_string())
                },
                Gated {
                    cwd: Some("/r".to_string()),
                    rev: Some("HEAD".to_string())
                },
            ]
        );
        let s = scan_commands(&[Input::Argv(words(&["cd", "/x"]))], Some("/r"), &posix());
        assert!(s.gated.is_empty() && !s.skip);
    }
}
