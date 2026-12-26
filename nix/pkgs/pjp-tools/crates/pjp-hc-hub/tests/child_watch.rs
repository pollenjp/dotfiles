//! `pjp hub child-watch` の結合テスト (実バイナリ `pjp-hub`)。
//!
//! ## 確かめること
//!
//! - `stop` は不正 JSON・空入力・非ハブ・パイプバッファ超の大きめ stdin でも EPIPE (BrokenPipe) を
//!   起こさず常に終了コード 0 でエージェントごとの期待出力を返す (fail-open)
//! - `watch` は偽の `hc` を使い、`working` → `done` の遷移を検知してローカル `hc send` を 1 回だけ実行し、
//!   状態ファイルへ記録して終了する (Unix 環境では偽 `hc` シェルスクリプトで実プロセス疎通を検証)

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

fn run_hub_stdin(home: &std::path::Path, args: &[&str], stdin_body: &str) -> (i32, String) {
    let mut child = Command::new(common::HUB)
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env_remove("HC_TERMINAL_ID")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin_body.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn child_watch_stop_is_fail_open() {
    let sb = common::Sandbox::new("child-watch-stop");
    let home = &sb.home;

    for body in ["", "not json", r#"{"cwd":"/tmp/other"}"#] {
        let (code, stdout) = run_hub_stdin(home, &["child-watch", "stop"], body);
        assert_eq!(code, 0, "agy default body={body}");
        assert_eq!(stdout.trim(), r#"{"decision":"allow"}"#, "body={body}");

        for agent in ["claude", "codex"] {
            let (code, stdout) =
                run_hub_stdin(home, &["child-watch", "stop", "--agent", agent], body);
            assert_eq!(code, 0, "agent={agent} body={body}");
            assert!(
                stdout.is_empty(),
                "agent={agent} body={body} stdout={stdout:?}"
            );
        }
    }
}

#[test]
fn child_watch_stop_drains_large_stdin_without_broken_pipe() {
    let sb = common::Sandbox::new("child-watch-stop-large-stdin");
    let home = &sb.home;
    // Linux の既定パイプバッファ (64 KiB) を超えるペイロードで、
    // HC_TERMINAL_ID 未設定の早期終了時でも書き手側で EPIPE が起きないことを確かめる。
    let padding = "x".repeat(128 * 1024);
    let large_body = format!(r#"{{"cwd":"/tmp/other","padding":"{padding}"}}"#);

    for _ in 0..3 {
        let (code, stdout) = run_hub_stdin(home, &["child-watch", "stop"], &large_body);
        assert_eq!(code, 0, "agy default large stdin");
        assert_eq!(stdout.trim(), r#"{"decision":"allow"}"#);

        for agent in ["claude", "codex"] {
            let (code, stdout) = run_hub_stdin(
                home,
                &["child-watch", "stop", "--agent", agent],
                &large_body,
            );
            assert_eq!(code, 0, "agent={agent} large stdin");
            assert!(
                stdout.is_empty(),
                "agent={agent} large stdin stdout={stdout:?}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn child_watch_watch_runs_end_to_end_with_fake_hc() {
    use std::os::unix::fs::PermissionsExt;

    use serde_json::{Value, json};

    let sb = common::Sandbox::new("child-watch-e2e");
    let home = &sb.home;
    let bin_dir = sb.root.join("fake-bin");
    std::fs::create_dir_all(&bin_dir).unwrap();

    let log_file = sb.root.join("hc.log");
    let poll_file = sb.root.join("poll.count");
    let fake_hc = bin_dir.join("hc");
    let script = format!(
        r#"#!/bin/sh
printf '%s\n' "$*" >> "{log}"
case "$1" in
  get)
    case "$2" in
      t8)
        printf '{{"address":"t8","state":"live","status":{{"app":"antigravity","state":"idle"}},"labels":{{"pjp.role":"hub","pjp.ticket":"ABC-1"}},"turn":0}}\n'
        ;;
      host-a/t15)
        n=0
        if [ -f "{poll}" ]; then n=$(cat "{poll}"); fi
        n=$((n + 1))
        printf '%s' "$n" > "{poll}"
        if [ "$n" -eq 1 ]; then
          printf '{{"address":"host-a/t15","name":"work-b","state":"live","status":{{"app":"antigravity","state":"working"}},"labels":{{"pjp.role":"child","pjp.letter":"B","pjp.ticket":"ABC-2"}},"turn":0}}\n'
        else
          printf '{{"address":"host-a/t15","name":"work-b","state":"live","status":{{"app":"antigravity","state":"done"}},"labels":{{"pjp.role":"child","pjp.letter":"B","pjp.ticket":"ABC-2"}},"turn":0}}\n'
        fi
        ;;
      *)
        printf '{{"error":{{"kind":"not_found"}}}}\n' >&2
        exit 3
        ;;
    esac
    ;;
  read)
    printf '{{"text":"────\\n> \\n────\\n"}}\n'
    ;;
  send)
    if [ -n "${{HC_TERMINAL_ID:-}}" ]; then
      printf 'unexpected HC_TERMINAL_ID\n' >&2
      exit 1
    fi
    printf '{{"started":true,"status":"working","turn":1}}\n'
    ;;
  *)
    exit 0
    ;;
esac
"#,
        log = log_file.display(),
        poll = poll_file.display()
    );
    std::fs::write(&fake_hc, script).unwrap();
    std::fs::set_permissions(&fake_hc, std::fs::Permissions::from_mode(0o755)).unwrap();

    let state_root = home.join(".local/state/pjp");
    let tsv = state_root.join("children/ABC-1.tsv");
    std::fs::create_dir_all(tsv.parent().unwrap()).unwrap();
    std::fs::write(
        &tsv,
        "# letter\tstate\tterminal\tname\nB\tlive\thost-a/t15\twork-b\n",
    )
    .unwrap();
    let watch_state_dir = state_root.join("child-watch");

    let path_var = format!(
        "{}:{}",
        bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new(common::HUB)
        .args([
            "child-watch",
            "watch",
            "--hub",
            "t8",
            "--children-file",
            &tsv.to_string_lossy(),
            "--state-dir",
            &watch_state_dir.to_string_lossy(),
            "--interval-ms",
            "20",
            "--timeout-ms",
            "5000",
        ])
        .env("HOME", home)
        .env("PATH", &path_var)
        .env("HC_TERMINAL_ID", "t8")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let log = std::fs::read_to_string(&log_file).unwrap();
    let sends: Vec<&str> = log.lines().filter(|l| l.starts_with("send ")).collect();
    assert_eq!(sends.len(), 1, "log={log}");
    assert!(sends[0].contains("[child-watch]"), "send={}", sends[0]);
    assert!(
        sends[0].contains("子 B (host-a/t15・ABC-2)"),
        "send={}",
        sends[0]
    );

    let state_json: Value =
        serde_json::from_str(&std::fs::read_to_string(watch_state_dir.join("t8.json")).unwrap())
            .unwrap();
    assert_eq!(
        state_json["children"]["host-a/t15"]["notified"]["kind"],
        json!("done")
    );
}
