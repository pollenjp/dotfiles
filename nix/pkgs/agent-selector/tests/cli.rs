//! check: agent-selector-test (nix/flake.nix。package の build の中の cargo test が流す)
//!
//! ## 確かめること
//!
//! 実行ファイル (agent-selector) の第 1 引数の解釈と、端末でない所での振る舞い。
//!
//! - `-h`・`--help` は使い方を stdout に出して 0、`-V`・`--version` はバージョンを stdout に出して 0
//! - 第 1 引数が無い・未知のエージェントはエラーと使い方を stderr に出して 2
//! - `<claude|agy|codex>` の後ろの引数 (`--help`・`-V`・`-c` 等) は一切パースせず、端末チェックへ進む
//! - 入力か出力が端末でなければ、選ぶ画面を出さず、何も起こさずに 2 で終わってわけを出す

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
            stdout.contains("agent-selector <claude|agy|codex>"),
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
