//! コマンド行の引用。使い道は 2 つ:
//!
//! - 画面に見せるコマンド行と、終わりに残す 1 行 ([`command_line`])。書き表せない字は U+FFFD にして見せる
//! - shell の function に渡し、history に入れてから shell に打たせる 1 行 ([`shell_line`]。`--emit-line`)。打ち直しても
//!   同じコマンドと引数になるときだけ作る (書き表せない引数があれば None。選んだものは今どおり selector が起こす)
//!
//! どちらも同じ書き方で囲むので、書き表せるときは 2 つが同じ字になる。unix は bash と fish のどちらで読んでも同じ引数になる形
//! ([`posix`])、Windows は PowerShell の書き方 ([`powershell`]) で囲む。
//!
//! 引数・パスの制御文字 (改行・ESC など) は、そのまま端末に書くと画面が崩れる (戻る行の数がずれる・色や位置の命令になる) ので、
//! 見せる前に [`visible`] で `\n`・`\u{1b}` の形にする。shell に渡す 1 行は制御文字をそのまま持つ ('…' の中に置く)。

use std::ffi::OsString;

/// shell の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    /// bash と fish (unix)
    Posix,
    /// PowerShell (Windows)
    PowerShell,
}

impl Syntax {
    /// この OS の shell の書き方 (unix は bash・fish、Windows は PowerShell)
    pub const fn native() -> Syntax {
        if cfg!(windows) {
            Syntax::PowerShell
        } else {
            Syntax::Posix
        }
    }

    /// 1 語
    pub fn word(self, s: &str) -> String {
        match self {
            Syntax::Posix => posix(s),
            Syntax::PowerShell => powershell(s),
        }
    }

    /// shell に打たせる 1 行。打ち直しても `program` と `args` のとおりになるときだけ返す:
    ///
    /// - コマンドの名前は囲まなくてよい名前に限る (PowerShell は囲んだ語を名前でなく文字列と読む)
    /// - 引数は Unicode の字だけ (unix の UTF-8 でない引数・Windows の対にならない surrogate は書き表せない)
    /// - PowerShell は `--%` を囲んでも splat しても外のコマンドへ渡さない (pwsh 7.6 で確かめた) ので、`--%` の引数も書き表せない
    pub fn line(self, program: &str, args: &[OsString]) -> Option<String> {
        if self.word(program) != program {
            return None;
        }
        let mut words = vec![program.to_string()];
        for arg in args {
            let s = arg.to_str()?;
            if self == Syntax::PowerShell && s == "--%" {
                return None;
            }
            words.push(self.word(s));
        }
        Some(words.join(" "))
    }
}

/// `program` と `args` を、この OS の shell の書き方で 1 行にする (見せる用。書き表せない字は U+FFFD。制御文字はそのまま。見せる前に
/// [`visible`] を通す)
pub fn command_line(program: &str, args: &[OsString]) -> String {
    let mut words = vec![word(program)];
    words.extend(args.iter().map(|a| word(&a.to_string_lossy())));
    words.join(" ")
}

/// shell の function に渡す 1 行 (`--emit-line`)。この OS の shell の書き方で、書き表せるときは [`command_line`] と同じ字。
/// 書き表せなければ None ([`Syntax::line`])
pub fn shell_line(program: &str, args: &[OsString]) -> Option<String> {
    Syntax::native().line(program, args)
}

/// この OS の shell の 1 語
pub fn word(s: &str) -> String {
    Syntax::native().word(s)
}

/// bash と fish の 1 語。囲まなくてよい字 (英数字と `_@+=:,./-`) だけなら、そのまま。ほかは '…' で囲み、中の `'` は `'\''`、
/// `\` は `'\\'` にする (`\` は '…' の外に出す。fish は '…' の中でも `\\` と `\'` を読むので、中に置くと bash と別の引数になる)。
/// `%` は fish の `%self` を避けて囲む
pub fn posix(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_@+=:,./-".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_string();
    }
    let mut out = String::with_capacity(word.len() + 2);
    out.push('\'');
    for c in word.chars() {
        match c {
            '\'' => out.push_str("'\\''"),
            '\\' => out.push_str("'\\\\'"),
            _ => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// PowerShell が一重引用符と読む字 (`'` と `‘` `’` `‚` `‛`)。'…' の中では 2 つ重ねる
const POWERSHELL_SINGLE_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'];

/// PowerShell の 1 語。囲まなくてよい字 (英数字と `_+=:./\-`) だけで、次のどれにも当たらない語なら、そのまま。ほかは '…' で囲み、
/// 中の一重引用符 (`'` と、PowerShell が同じに読む `‘` `’` `‚` `‛`) は 2 つ重ねる。`,` (配列)・`@` (splat)・`$`・`` ` ``・空白は囲む。
///
/// - 数に見える語 (頭が数字か、`+` `-` `.` の後に数字): 数として読み直されないように囲む
/// - `-` で始まり `.` か `:` を含む語: PowerShell は `-` で始まる裸の語を parameter と読み、`.` で 2 つに割る (`-m=gpt-5.4` が
///   `-m=gpt-5` と `.4` になる)・行末の `-foo:` は値が無いと落ちる (pwsh 7.6 で確かめた)
pub fn powershell(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_+=:./\\-".contains(c);
    let parameter_like = word.starts_with('-') && word.contains(['.', ':']);
    if !word.is_empty() && word.chars().all(plain) && !looks_numeric(word) && !parameter_like {
        return word.to_string();
    }
    let mut out = String::with_capacity(word.len() + 2);
    out.push('\'');
    for c in word.chars() {
        out.push(c);
        if POWERSHELL_SINGLE_QUOTES.contains(&c) {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// 頭が数字か、`+` `-` `.` の後に数字の語 (PowerShell が数として読みうる)
fn looks_numeric(word: &str) -> bool {
    let mut chars = word.chars();
    match chars.next() {
        Some(c) if c.is_ascii_digit() => true,
        Some('+' | '-' | '.') => chars.next().is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    }
}

/// 制御文字 (C0・DEL・C1) を `\n`・`\t`・`\u{1b}` の形にする (端末に書いても画面が崩れない)。ほかの字はそのまま
pub fn visible(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}
