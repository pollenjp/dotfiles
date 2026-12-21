//! check: agent-selector-test (nix/flake.nix。doCheck を戻した package の build の中の cargo test が流す)
//!
//! ## 確かめること
//!
//! 見せるコマンド行と、shell の history に入れて打たせる 1 行 (`--emit-line`) の引用 (quote)。本物の bash・fish・PowerShell に
//! 読ませて引数が元に戻るかは tests/shell_line.rs が見る。
//!
//! - POSIX (bash と fish): 囲まなくてよい字 (英数字と `_@+=:,./-`) だけならそのまま。空・空白・日本語・`'`・`$`・`~`・`"`・`%` は '…' で
//!   囲み、`'` は `'\''`、`\` は '…' の外の `\\` (`'\\'`) にする (fish は '…' の中でも `\\`・`\'` を読むため)
//! - PowerShell: `,` (配列)・`@` (splat)・`$`・空白・`"` は '…' で囲み、一重引用符 (`'` と `‘` `’` `‚` `‛`) は 2 つ重ねる。`\` はそのまま。
//!   数に見える語 (`07`・`1e2`・`-1`・`.5`) も囲む
//! - command_line・word は OS の書き方で囲む (codex の `-c model_reasoning_effort="high"` も安全に引用される)
//! - shell_line (`Syntax::line`) は、書き表せるときは command_line と同じ字。コマンドの名前を囲む必要がある・UTF-8 でない引数 (unix)・
//!   PowerShell の `--%` なら None
//! - visible は制御文字 (C0・DEL・C1) を `\n`・`\u{1b}` の形にし、ほかの字 (日本語も) はそのまま

use agent_selector::quote::{Syntax, command_line, posix, powershell, shell_line, visible, word};
use std::ffi::OsString;

#[test]
fn posix_words() {
    for plain in [
        "claude",
        "agy-git",
        "codex-git",
        "--remote-control=",
        "--model",
        "claude-opus-5-5",
        "-c",
        "a,b",
        "x@y",
        "/usr/bin/x",
    ] {
        assert_eq!(posix(plain), plain);
    }
    assert_eq!(posix(""), "''");
    assert_eq!(posix("a b"), "'a b'");
    assert_eq!(posix("質問"), "'質問'");
    assert_eq!(posix("it's"), "'it'\\''s'");
    assert_eq!(posix("$HOME"), "'$HOME'");
    assert_eq!(posix("~"), "'~'");
    assert_eq!(
        posix("model_reasoning_effort=\"high\""),
        "'model_reasoning_effort=\"high\"'"
    );
    assert_eq!(
        posix("--remote-control=作業 1"),
        "'--remote-control=作業 1'"
    );
}

#[test]
fn powershell_words() {
    for plain in ["claude", "--remote-control=", "-c", "C:\\x\\y.exe"] {
        assert_eq!(powershell(plain), plain);
    }
    assert_eq!(powershell(""), "''");
    assert_eq!(powershell("a,b"), "'a,b'");
    assert_eq!(powershell("@x"), "'@x'");
    assert_eq!(powershell("$env:X"), "'$env:X'");
    assert_eq!(powershell("it's"), "'it''s'");
    assert_eq!(powershell("a b"), "'a b'");
    assert_eq!(
        powershell("model_reasoning_effort=\"high\""),
        "'model_reasoning_effort=\"high\"'"
    );
}

#[test]
fn command_line_uses_the_os_quoting() {
    let args: Vec<OsString> = ["--effort", "max", "質問 です"]
        .iter()
        .map(OsString::from)
        .collect();
    assert_eq!(
        command_line("claude-work", &args),
        "claude-work --effort max '質問 です'"
    );
    let quote_args: Vec<OsString> = vec!["it's".into()];
    let expected = if cfg!(windows) {
        "claude 'it''s'"
    } else {
        "claude 'it'\\''s'"
    };
    assert_eq!(command_line("claude", &quote_args), expected);
}

#[test]
fn visible_escapes_control_characters() {
    assert_eq!(visible("plain 質問"), "plain 質問");
    assert_eq!(visible("a\nb\tc\r"), "a\\nb\\tc\\r");
    assert_eq!(
        visible("\u{1b}[31m\u{7f}\u{9b}"),
        "\\u{1b}[31m\\u{7f}\\u{9b}"
    );
}

#[test]
fn word_uses_the_os_quoting() {
    if cfg!(windows) {
        assert_eq!(word("a,b"), "'a,b'");
    } else {
        assert_eq!(word("a,b"), "a,b");
    }
    assert_eq!(word("-c"), "-c");
}

#[test]
fn posix_keeps_backslashes_outside_the_quotes_for_fish() {
    // fish は '…' の中でも \\ と \' を読むので、\ は '…' の外に出す (bash でも同じ引数になる)
    assert_eq!(posix("a\\b"), "'a'\\\\'b'");
    assert_eq!(posix("\\"), "''\\\\''");
    assert_eq!(posix("C:\\dir\\"), "'C:'\\\\'dir'\\\\''");
    assert_eq!(posix("a\\'b"), "'a'\\\\''\\''b'");
    // fish の %self を避ける
    assert_eq!(posix("%self"), "'%self'");
    assert_eq!(posix("50%"), "'50%'");
    // 改行・制御文字は '…' の中にそのまま置く
    assert_eq!(posix("a\nb"), "'a\nb'");
    assert_eq!(posix("\u{1b}[31m"), "'\u{1b}[31m'");
}

#[test]
fn powershell_doubles_every_single_quote_it_reads() {
    // PowerShell は ‘ ’ ‚ ‛ も一重引用符と読むので、' と同じく 2 つ重ねる
    assert_eq!(powershell("don’t"), "'don’’t'");
    assert_eq!(powershell("‘x’"), "'‘‘x’’'");
    assert_eq!(powershell("‚a‛"), "'‚‚a‛‛'");
    // 二重引用符 (“ ” „ ") とダッシュ (– —) は '…' の中ではそのまま
    assert_eq!(powershell("“d”"), "'“d”'");
    assert_eq!(powershell("–x"), "'–x'");
    assert_eq!(powershell("a`b"), "'a`b'");
    assert_eq!(powershell("a\r\nb"), "'a\r\nb'");
}

#[test]
fn powershell_quotes_words_that_look_like_numbers() {
    for numeric in ["07", "1e2", "1kb", "0x10", "-1", "+5", ".5", "1..3"] {
        assert_eq!(powershell(numeric), format!("'{numeric}'"), "{numeric}");
    }
    for plain in [
        "o3", "gpt-5.4", "-c", "--effort", "+x", ".x", "-", "--", "x1",
    ] {
        assert_eq!(powershell(plain), plain, "{plain}");
    }
}

#[test]
fn powershell_quotes_dash_words_with_dots_or_colons() {
    // - で始まる裸の語は parameter と読まれ、. で割れる・行末の -foo: は落ちる
    for dashed in [
        "-m=gpt-5.4",
        "-foo.bar",
        "-x:a.b",
        "-foo:",
        "-foo:bar",
        "--settings=./x.json",
        "--x=a:",
    ] {
        assert_eq!(powershell(dashed), format!("'{dashed}'"), "{dashed}");
    }
    for plain in [
        "--remote-control=",
        "--dangerously-skip-permissions",
        "-s",
        "-x/a",
        "-x=y",
    ] {
        assert_eq!(powershell(plain), plain, "{plain}");
    }
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

#[test]
fn shell_line_is_the_command_line_when_it_can_be_written() {
    let args = os(&["--effort", "max", "-c", "質問 です", "it's", "a\nb"]);
    assert_eq!(
        Syntax::Posix.line("claude-work", &args).as_deref(),
        Some("claude-work --effort max -c '質問 です' 'it'\\''s' 'a\nb'")
    );
    assert_eq!(
        Syntax::PowerShell.line("claude-work", &args).as_deref(),
        Some("claude-work --effort max -c '質問 です' 'it''s' 'a\nb'")
    );
    assert_eq!(
        shell_line("codex-git", &args),
        Some(command_line("codex-git", &args))
    );
    assert_eq!(Syntax::Posix.line("agy", &[]).as_deref(), Some("agy"));
}

#[test]
fn shell_line_refuses_what_it_cannot_write() {
    // 囲む必要のあるコマンドの名前 (PowerShell は囲んだ語を文字列と読む)
    assert_eq!(Syntax::Posix.line("a b", &[]), None);
    assert_eq!(Syntax::PowerShell.line("a,b", &[]), None);
    // PowerShell は --% を囲んでも外のコマンドへ渡さない。bash・fish では書ける
    let stop = os(&["-c", "--%"]);
    assert_eq!(Syntax::PowerShell.line("claude", &stop), None);
    assert_eq!(
        Syntax::Posix.line("claude", &stop).as_deref(),
        Some("claude -c '--%'")
    );
}

#[cfg(unix)]
#[test]
fn shell_line_refuses_non_utf8_arguments() {
    use std::os::unix::ffi::OsStringExt;
    let args = vec![OsString::from_vec(vec![0x66, 0xff, 0x6f])];
    assert_eq!(shell_line("codex", &args), None);
    // 見せる行は U+FFFD にして出す
    assert_eq!(command_line("codex", &args), "codex 'f\u{fffd}o'");
}
