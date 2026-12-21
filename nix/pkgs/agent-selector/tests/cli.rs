//! check: agent-selector-test (nix/flake.nix。doCheck を戻した package の build の中の cargo test が流す)
//!
//! ## 確かめること
//!
//! 実行ファイル (agent-selector) の第 1 引数の解釈と、端末でない所での振る舞い。
//!
//! - `-h`・`--help` は使い方を stdout に出して 0、`-V`・`--version` はバージョンを stdout に出して 0
//! - 第 1 引数が無い・未知のエージェントはエラーと使い方を stderr に出して 2
//! - `<claude|agy|codex>` の後ろの引数 (`--help`・`-V`・`-c`・`--emit-line` 等) は一切パースせず、端末チェックへ進む
//! - 入力か出力が端末でなければ、選ぶ画面を出さず、何も起こさずに 2 で終わってわけを出す
//! - `--emit-line <FILE>` を付けても、選ぶ画面を出さずに終わるとき (使い方・バージョン・端末でない) は FILE に何も書かない。
//!   FILE の無い `--emit-line` は引数の誤りで 2

mod common;

use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_agent-selector"))
}

#[test]
fn help_and_version_exit_zero() {
    for flag in ["-h", "--help"] {
        let out = bin().arg(flag).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{flag}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("agent-selector [--emit-line <FILE>] <claude|agy|codex>"),
            "{stdout}"
        );
        assert!(out.stderr.is_empty());
    }
    for flag in ["-V", "--version"] {
        let out = bin().arg(flag).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{flag}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(
            lines,
            vec![
                format!("agent-selector {}", env!("CARGO_PKG_VERSION")),
                format!("key={}", option_env!("AGENT_SELECTOR_KEY").unwrap_or("")),
            ],
            "{stdout}"
        );
        assert!(out.stderr.is_empty());
    }
}

#[test]
fn missing_or_unknown_agent_exits_two() {
    let out = bin().stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("エージェントを指定してください"), "{err}");
    assert!(err.contains("使い方:"), "{err}");
    assert!(out.stdout.is_empty());

    let out = bin().arg("bogus").stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("知らないエージェントです: bogus"), "{err}");
    assert!(err.contains("使い方:"), "{err}");
    assert!(out.stdout.is_empty());
}

#[test]
fn refuses_without_a_terminal_and_passes_through_help() {
    for agent in ["claude", "agy", "codex"] {
        // 第 2 引数の --help や -V を agent-selector が奪わず、端末チェックへ進む
        let out = bin()
            .args([agent, "--help", "-V", "-c", "質問"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{agent}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("端末で打ってください"), "{agent}: {err}");
        assert!(err.contains(agent), "{agent}: {err}");
        assert!(out.stdout.is_empty(), "{agent}");
    }
}

/// `--emit-line <FILE>` は、選ぶ画面を出さずに終わるとき (使い方・バージョン・端末でない・引数誤り) FILE に何も書かない
/// (shell の function は 0 で空の FILE なら何も打たない)
#[test]
fn emit_line_writes_nothing_unless_a_line_was_chosen() {
    let tmp = common::TempDir::new("emit");
    let file = tmp.write("line", "");
    let read = || std::fs::read_to_string(&file).unwrap();

    for flag in ["--help", "-V"] {
        let out = bin()
            .arg("--emit-line")
            .arg(&file)
            .arg(flag)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{flag}");
        assert!(!out.stdout.is_empty(), "{flag}");
        assert_eq!(read(), "", "{flag}");
    }

    for agent in ["claude", "agy", "codex"] {
        let out = bin()
            .arg("--emit-line")
            .arg(&file)
            .args([agent, "-c"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{agent}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("端末で打ってください"), "{agent}: {err}");
        assert_eq!(read(), "", "{agent}");
    }

    // FILE の無い --emit-line は引数の誤り
    let out = bin()
        .args(["--emit-line"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--emit-line"), "{err}");
    assert!(err.contains("使い方:"), "{err}");
}

/// サブコマンドの後ろの `--emit-line` は agent-selector が読まず、起動コマンドへ透過する (端末チェックへ進む)
#[test]
fn emit_line_after_the_agent_passes_through() {
    let out = bin()
        .args(["codex", "--emit-line", "x"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("端末で打ってください"), "{err}");
}
