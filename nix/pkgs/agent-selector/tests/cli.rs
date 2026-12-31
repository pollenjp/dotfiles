//! check: agent-selector-test (nix/flake.nix。doCheck を戻した package の build の中の cargo test が流す)
//!
//! ## 確かめること
//!
//! 実行ファイル (agent-selector) のオプション・サブコマンドの解釈、端末でない所での振る舞い、`--yes` 非対話起動。
//!
//! - `-h`・`--help` は使い方を stdout に出して 0、`-V`・`--version` はバージョンを stdout に出して 0
//! - 未知のエージェント・未知のオプション・矛盾指定はエラーと使い方を stderr に出して 2
//! - `<claude|agy|codex>` または `--` の後ろの引数 (`--help`・`-V`・`-c`・`--emit-line` 等) は一切パースせず透過する
//! - `--yes` が無く入力か出力が端末でなければ、選ぶ画面を出さず、何も起こさずに 2 で終わってわけを出す (サブコマンド省略時も)
//! - `--emit-line <FILE>` を付けても、選ぶ画面を出さずにエラーや `--help`/`-V` で終わるときは FILE に何も書かない
//! - `--yes` / `-y` は端末でなくても即座に `Plan` を確定し、`--emit-line` があれば 1 行を書き、無ければ対象コマンドを起動する。
//!   選択コマンドが PATH に無いときはエラーを出して非ゼロ (127) で終わる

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
            stdout.contains("agent-selector [OPTIONS] [<claude|agy|codex>] [EXTRA_ARGS...]"),
            "{stdout}"
        );
        assert!(stdout.contains("--emit-line <FILE>"), "{stdout}");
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
fn unknown_agent_or_bad_options_exit_two() {
    let out = bin().arg("bogus").stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("知らないエージェントです: bogus"), "{err}");
    assert!(err.contains("使い方:"), "{err}");
    assert!(out.stdout.is_empty());

    for bad in [
        &["--unknown"][..],
        &["--prompt", ""],
        &["--default-agent", "agy", "claude"],
        &["--effort", "ultra", "claude"],
        &["--permission", "accept-edits", "codex"],
        &["--effort", "max", "agy"],
    ] {
        let out = bin().args(bad).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{bad:?}");
        assert!(out.stdout.is_empty(), "{bad:?}");
    }
}

#[test]
fn refuses_without_a_terminal_and_passes_through_help() {
    // サブコマンド省略時も非端末では端末チェックで 2 になる
    let out = bin().stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("端末で打ってください"), "{err}");

    for agent in ["claude", "agy", "codex"] {
        // サブコマンドの後ろの --help や -V を agent-selector が奪わず、端末チェックへ進む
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

#[test]
fn yes_mode_emits_line_and_fails_when_command_not_in_path() {
    let tmp = common::TempDir::new("yes-mode");
    let home = tmp.path().join("home");
    std::fs::create_dir_all(home.join(".local/state/dotfiles")).unwrap();
    std::fs::write(
        home.join(".local/state/dotfiles/claude-accounts.json"),
        "[]\n",
    )
    .unwrap();
    std::fs::create_dir_all(home.join(".config/claude-accounts")).unwrap();
    std::fs::write(
        home.join(".config/claude-accounts/accounts.json"),
        "{\"version\":1,\"accounts\":{\"work\":{\"mode\":\"subscription\"}}}\n",
    )
    .unwrap();
    let empty_bin = tmp.path().join("empty-bin");
    std::fs::create_dir_all(&empty_bin).unwrap();

    // PATH にコマンドが無いときは非ゼロ (127) で失敗する
    let out = bin()
        .args(["--yes", "agy"])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PATH", &empty_bin)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(127));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("PATH に見つかりません"), "{err}");

    // 偽の実行ファイルを置いた PATH で --yes + --emit-line を検証する
    let fake_bin = tmp.path().join("bin");
    std::fs::create_dir_all(&fake_bin).unwrap();
    for name in ["claude", "claude-work", "agy-git", "codex-git"] {
        let p = fake_bin.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(&p, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&p, "").unwrap();
        }
    }

    let emit_file = tmp.path().join("emitted");

    // 1) claude: --account work + --permission auto + --effort medium + --model opus + --prompt "- 話題"
    let out = bin()
        .arg("--emit-line")
        .arg(&emit_file)
        .args([
            "--yes",
            "--account",
            "work",
            "--permission",
            "auto",
            "--effort",
            "medium",
            "--model",
            "opus",
            "--prompt",
            "- 話題",
            "claude",
            "--resume",
        ])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PATH", &fake_bin)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let line = std::fs::read_to_string(&emit_file).unwrap();
    assert!(line.starts_with("claude-work "), "{line}");
    assert!(
        line.contains("--effort medium --model opus --permission-mode auto --resume"),
        "{line}"
    );

    // 2) agy: --account が渡された場合は note を出して無視し、--prompt は -i <TEXT> に展開する
    let out = bin()
        .arg("--emit-line")
        .arg(&emit_file)
        .args([
            "-y",
            "--account",
            "work",
            "--prompt",
            "handoff prompt",
            "agy",
        ])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PATH", &fake_bin)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("note: agy では --account"), "{err}");
    let line = std::fs::read_to_string(&emit_file).unwrap();
    assert_eq!(
        line,
        "agy-git --model gemini-4-neon-high --dangerously-skip-permissions -i 'handoff prompt'"
    );

    // 3) unix では --emit-line 無しの --yes が実際にコマンドを exec 起動する
    #[cfg(unix)]
    {
        let out = bin()
            .args([
                "--yes",
                "--default-agent",
                "codex",
                "--permission",
                "workspace-write",
                "--prompt",
                "- check",
                "--",
                "--extra-flag",
            ])
            .env("HOME", &home)
            .env("PATH", &fake_bin)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{:?}", out);
        let got: Vec<&str> = std::str::from_utf8(&out.stdout).unwrap().lines().collect();
        // 最後の引数は "\n- check" なので lines() では空行 + "- check" の 2 行になる
        assert_eq!(
            got,
            [
                "-c",
                "model_reasoning_effort=\"high\"",
                "-m",
                "gpt-6.3-astra",
                "-s",
                "workspace-write",
                "-a",
                "on-request",
                "--no-daemon",
                "--extra-flag",
                "",
                "- check",
            ]
        );
    }
}
