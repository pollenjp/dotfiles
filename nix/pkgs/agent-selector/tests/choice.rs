//! check: agent-selector-test (nix/flake.nix。package の build の中の cargo test が流す)
//!
//! ## 確かめること
//!
//! 各エージェント (`claude`・`agy`・`codex`) の選択肢・既定・引数仕様 (`choice`) と CLI 引数解釈 (`app::parse_args`)。
//!
//! - 3 エージェントすべてで effort・model の既定は「付けない」(引数に含まれない)
//! - claude の既定引数は `CLAUDE_DEFAULT_ARGS` (`--dangerously-skip-permissions`) のみ
//! - agy の既定引数は `--dangerously-skip-permissions` のみ (Remote Control は既定 off・effort に `max` が無い・`--remote-control` に `=` を付けない)
//! - codex の既定引数は `--dangerously-bypass-approvals-and-sandbox --no-daemon` (effort に `max` が無く `-c model_reasoning_effort="<値>"` の 2 引数)
//! - `parse_args` はサブコマンドとその前の option (`--emit-line <FILE>`・`-h`・`-V`) だけを解釈し、サブコマンドの後ろは `--help`・`-V`・
//!   `--emit-line`・非 UTF-8 を含め全透過する。`--emit-line` は FILE が無い・空・2 つあるなら誤り
//! - 手で打つモデルの名前の確かめ (空・`-` で始まる・空白・制御文字はだめ)
//! - 追加引数のシェル風分割 (`choice::split_args`): 空白区切り・`'...'`・`"..."`・`\` エスケープ・空・引用符閉じ忘れ / 末尾 `\` エラー

use agent_selector::accounts::Found;
use agent_selector::app::{Command, parse_args};
use agent_selector::choice::{
    self, AGY_EFFORTS, Agent, CLAUDE_DEFAULT_ARGS, CLAUDE_EFFORTS, CODEX_EFFORTS, OptionKind,
    agy_spec, claude_spec, codex_spec,
};
use std::path::PathBuf;

#[test]
fn claude_defaults_have_no_effort_or_model() {
    let spec = claude_spec(
        &Found {
            claude: Some(PathBuf::from("/bin/claude")),
            ..Found::default()
        },
        "~/.claude",
    );
    assert_eq!(spec.agent, Agent::Claude);
    assert_eq!(spec.initial_field, 0);
    assert_eq!(spec.default_args(), CLAUDE_DEFAULT_ARGS);
    assert_eq!(spec.default_args(), ["--dangerously-skip-permissions"]);
    assert_eq!(
        spec.parts.iter().map(|p| p.absent_flag).collect::<Vec<_>>(),
        [
            "--effort",
            "--model",
            "--permission-mode",
            "--remote-control",
            "+ args"
        ]
    );
    assert!(CLAUDE_EFFORTS.contains(&"max"));
}

#[test]
fn agy_defaults_and_options() {
    let spec = agy_spec(
        Some(PathBuf::from("/bin/agy-git")),
        Some(PathBuf::from("/bin/agy")),
        Some("gemini-4-neon-high"),
    );
    assert_eq!(spec.agent, Agent::Agy);
    assert_eq!(spec.initial_field, 1);
    assert_eq!(spec.default_args(), ["--dangerously-skip-permissions"]);
    assert_eq!(
        spec.parts.iter().map(|p| p.absent_flag).collect::<Vec<_>>(),
        [
            "--effort",
            "--model",
            "--mode",
            "--remote-control",
            "+ args"
        ]
    );
    assert!(!AGY_EFFORTS.contains(&"max"));
    // モデル既定の説明に settings.json の値が入る
    assert_eq!(
        spec.parts[1].options[0].note,
        "settings.json の既定 (gemini-4-neon-high)"
    );
    // Remote Control の「付ける」は = を付けない
    assert_eq!(
        spec.parts[3].options[1].kind,
        OptionKind::Fixed(vec!["--remote-control".to_string()])
    );
}

#[test]
fn codex_defaults_and_options() {
    let spec = codex_spec(
        Some(PathBuf::from("/bin/codex-git")),
        Some(PathBuf::from("/bin/codex")),
        Some("gpt-5.4"),
        Some("high"),
    );
    assert_eq!(spec.agent, Agent::Codex);
    assert_eq!(spec.initial_field, 1);
    assert_eq!(
        spec.default_args(),
        ["--dangerously-bypass-approvals-and-sandbox", "--no-daemon"]
    );
    assert_eq!(
        spec.parts.iter().map(|p| p.absent_flag).collect::<Vec<_>>(),
        [
            "-c model_reasoning_effort",
            "--model",
            "--sandbox",
            "--no-daemon",
            "--search",
            "+ args"
        ]
    );
    assert!(!CODEX_EFFORTS.contains(&"max"));
    // effort high は -c と model_reasoning_effort="high" の 2 引数
    assert_eq!(
        spec.parts[0].options[3].kind,
        OptionKind::Fixed(vec![
            "-c".to_string(),
            "model_reasoning_effort=\"high\"".to_string()
        ])
    );
    assert_eq!(spec.parts[0].options[0].note, "config.toml の既定 (high)");
    assert_eq!(
        spec.parts[1].options[0].note,
        "config.toml の既定 (gpt-5.4)"
    );
}

#[test]
fn parse_args_interprets_only_first_arg() {
    assert_eq!(parse_args(["-h"]), Ok(Command::Help));
    assert_eq!(parse_args(["--help"]), Ok(Command::Help));
    assert_eq!(parse_args(["-V"]), Ok(Command::Version));
    assert_eq!(parse_args(["--version"]), Ok(Command::Version));
    assert!(parse_args::<_, &str>([]).is_err());
    assert!(parse_args(["unknown"]).is_err());

    assert_eq!(
        parse_args(["claude", "--help", "-V", "-c", "質問"]),
        Ok(Command::Run {
            agent: Agent::Claude,
            extra: vec!["--help".into(), "-V".into(), "-c".into(), "質問".into()],
            emit_line: None,
        })
    );
    assert_eq!(
        parse_args(["agy", "-p", "hello"]),
        Ok(Command::Run {
            agent: Agent::Agy,
            extra: vec!["-p".into(), "hello".into()],
            emit_line: None,
        })
    );
    assert_eq!(
        parse_args(["codex", "-m", "o3"]),
        Ok(Command::Run {
            agent: Agent::Codex,
            extra: vec!["-m".into(), "o3".into()],
            emit_line: None,
        })
    );
}

#[test]
fn parse_args_emit_line_before_the_agent() {
    assert_eq!(
        parse_args(["--emit-line", "/tmp/x", "claude", "-c"]),
        Ok(Command::Run {
            agent: Agent::Claude,
            extra: vec!["-c".into()],
            emit_line: Some(PathBuf::from("/tmp/x")),
        })
    );
    // サブコマンドより前の -h・-V は、--emit-line の後ろでも読む (何も書かずに 0 で終わる)
    assert_eq!(
        parse_args(["--emit-line", "/tmp/x", "--help"]),
        Ok(Command::Help)
    );
    assert_eq!(
        parse_args(["--emit-line", "/tmp/x", "-V"]),
        Ok(Command::Version)
    );
    // サブコマンドの後ろの --emit-line は読まずに透過する
    assert_eq!(
        parse_args(["codex", "--emit-line", "/tmp/x"]),
        Ok(Command::Run {
            agent: Agent::Codex,
            extra: vec!["--emit-line".into(), "/tmp/x".into()],
            emit_line: None,
        })
    );
    for bad in [
        &["--emit-line"][..],
        &["--emit-line", ""],
        &["--emit-line", "/tmp/x"],
        &["--emit-line", "/tmp/x", "--emit-line", "/tmp/y", "agy"],
        &["--emit-line=/tmp/x", "agy"],
    ] {
        assert!(parse_args(bad.iter().copied()).is_err(), "{bad:?}");
    }
}

#[cfg(unix)]
#[test]
fn emit_line_file_may_be_non_utf8() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let file = OsString::from_vec(vec![0x2f, 0x74, 0xff]);
    assert_eq!(
        parse_args([OsString::from("--emit-line"), file.clone(), "agy".into()]),
        Ok(Command::Run {
            agent: Agent::Agy,
            extra: Vec::new(),
            emit_line: Some(PathBuf::from(file)),
        })
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_extra_args_pass_through() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let raw = OsString::from_vec(vec![0x66, 0xff, 0x6f]);
    let cmd = parse_args([OsString::from("codex"), raw.clone()]).unwrap();
    assert_eq!(
        cmd,
        Command::Run {
            agent: Agent::Codex,
            extra: vec![raw],
            emit_line: None,
        }
    );
}

#[test]
fn typed_model_names() {
    assert!(choice::model_ok("opus").is_ok());
    assert!(choice::model_ok("claude-fable-5-2").is_ok());
    assert!(choice::model_ok("claude-opus-5-5[1m]").is_ok());
    assert!(choice::model_ok("gpt-5.4").is_ok());
    for bad in ["", "-x", "--model", "a b", "a\tb", "a\u{7}"] {
        assert!(choice::model_ok(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn split_args_handles_whitespace_quotes_and_escapes() {
    let ok = |input: &str, want: &[&str]| {
        let got = choice::split_args(input).unwrap_or_else(|e| panic!("{input:?}: {e}"));
        let want: Vec<String> = want.iter().map(|s| (*s).to_string()).collect();
        assert_eq!(got, want, "{input:?}");
    };

    // 空・空白のみ
    ok("", &[]);
    ok("   \t\n  ", &[]);

    // 空白区切り
    ok("-c --resume abc", &["-c", "--resume", "abc"]);
    ok(
        "  --verbose   --max-turns  5  ",
        &["--verbose", "--max-turns", "5"],
    );

    // シングルクォート (内部は完全リテラル・隣接連結・空トークン)
    ok("-p 'hello world'", &["-p", "hello world"]);
    ok("'a\"b\\c'", &["a\"b\\c"]);
    ok("--msg='hello world'", &["--msg=hello world"]);
    ok("'it'\\''s'", &["it's"]);
    ok("''", &[""]);
    ok("a''b", &["ab"]);

    // ダブルクォート (空白・' リテラル・\" \\ \$ \` エスケープ・その他の \ は保持)
    ok("-p \"hello world\"", &["-p", "hello world"]);
    ok(
        "\"a 'b' \\\"c\\\" \\\\d \\$e \\`f\\`\"",
        &["a 'b' \"c\" \\d $e `f`"],
    );
    ok("\"C:\\Users\\name\"", &["C:\\Users\\name"]);
    ok("--dir=\"C:\\Users\\my dir\"", &["--dir=C:\\Users\\my dir"]);
    ok("\"\"", &[""]);
    ok("'' \"\"", &["", ""]);

    // クォート外のバックスラッシュエスケープ
    ok("foo\\ bar baz\\ ", &["foo bar", "baz "]);
    ok("\\ ", &[" "]);
    ok(
        "\\'hello\\' \\\"world\\\" \\\\",
        &["'hello'", "\"world\"", "\\"],
    );

    // 日本語・記号混在
    ok(
        "-p '日本語 テスト' --tag=a+b",
        &["-p", "日本語 テスト", "--tag=a+b"],
    );
}

#[test]
fn split_args_rejects_unclosed_quotes_and_dangling_backslash() {
    assert!(choice::split_args("'unclosed").is_err());
    assert!(choice::split_args("-p 'hello world").is_err());
    assert!(choice::split_args("\"unclosed").is_err());
    assert!(choice::split_args("-p \"hello\\").is_err());
    assert!(choice::split_args("\\").is_err());
    assert!(choice::split_args("foo\\").is_err());
    assert!(choice::split_args("-c bar\\").is_err());
}
