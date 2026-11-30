//! check: agent-selector-test (nix/flake.nix。package の build の中の cargo test が流す)
//!
//! ## 確かめること
//!
//! 見せるコマンド行の引用 (quote)。起こすのは argv のままで、ここは画面と最後に残す 1 行のため。
//!
//! - POSIX: 囲まなくてよい字 (英数字と `_@%+=:,./-`) だけならそのまま。空・空白・日本語・`'`・`$`・`~`・`"` は '…' で囲み、`'` は `'\''`
//! - PowerShell: `,` (配列)・`@` (splat)・`$`・空白・`"` は '…' で囲み、`'` は `''`。`\` はそのまま
//! - command_line・word は OS の書き方で囲む (codex の `-c model_reasoning_effort="high"` も安全に引用される)
//! - visible は制御文字 (C0・DEL・C1) を `\n`・`\u{1b}` の形にし、ほかの字 (日本語も) はそのまま

use agent_selector::quote::{command_line, posix, powershell, visible, word};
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
