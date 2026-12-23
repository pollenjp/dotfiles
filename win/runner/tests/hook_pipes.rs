//! hook の口 (`claude-hook`・`agy-hook`・`codex-hook`) が終わった後に、口が起こした git の子が残っていても、エージェントが口に渡した stdout と
//! stderr のパイプは、口と一緒に閉じる (`src/std_handles.rs`)。
//!
//! ## 確かめること
//!
//! - 子を 1 つ残してすぐ終わる偽の git を PATH の頭に置き、docs-guard が止める入力を渡す。stdout と stderr の両方をパイプで受け、閉じるまで
//!   待っても (エージェントと同じ待ち方)、「止める」の答えがすぐ返る。残った子 (120 秒眠る) は待たない
//!
//! パイプを孫まで継がせうるのは Windows だけ (ほかの OS の std は、子に渡さない fd を閉じて起こす)。Linux では、偽の git と待ち方が動くことを
//! 見る。偽の git は rustc (rust-toolchain.toml の版) でその場で作る。

mod common;

use common::{TempDir, build_exe};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// 偽の git。環境変数 LINGER_PIDS のファイルに、残した子の PID を 1 行ずつ足す。子には標準の入出力を渡さない
const LINGERING_GIT: &str = r#"
use std::io::Write;
use std::process::{Command, Stdio};
fn main() {
    if std::env::var_os("LINGER").is_some() {
        std::thread::sleep(std::time::Duration::from_secs(120));
        return;
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .env("LINGER", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut pids = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::env::var_os("LINGER_PIDS").unwrap())
        .unwrap();
    writeln!(pids, "{}", child.id()).unwrap();
    if std::env::args().any(|a| a == "remote") {
        println!("https://github.com/pollenjp/dotfiles.git");
    }
}
"#;

fn stop(pid: &str) {
    let mut kill = if cfg!(windows) {
        let mut c = Command::new("taskkill");
        c.args(["/F", "/PID", pid]);
        c
    } else {
        let mut c = Command::new("kill");
        c.arg(pid);
        c
    };
    let _ = kill.stdout(Stdio::null()).stderr(Stdio::null()).status();
}

#[test]
fn the_callers_pipes_close_with_the_hook() {
    let t = TempDir::new("hook-pipes");
    let bin = t.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    build_exe(&bin, "git", LINGERING_GIT);
    let mut dirs = vec![bin];
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let path = std::env::join_paths(dirs).unwrap();
    let repo = t.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let file = repo.join("docs").join("a.md");
    let (cwd, file) = (repo.to_string_lossy(), file.to_string_lossy());
    let claude = serde_json::json!({
        "session_id": "s", "hook_event_name": "PreToolUse", "cwd": cwd, "tool_name": "Write", "tool_input": {"file_path": file}
    });
    let agy = serde_json::json!({
        "hookEventName": "PreToolUse", "cwd": cwd, "toolCall": {"name": "write_file", "args": {"Path": file}}
    });
    for (mouth, input) in [
        ("claude-hook", &claude),
        ("agy-hook", &agy),
        ("codex-hook", &claude),
    ] {
        let pids = t.join(&format!("pids-{mouth}"));
        let start = Instant::now();
        let mut child = Command::new(env!("CARGO_BIN_EXE_dotfiles-win"))
            .args([mouth, "docs-guard", "gist-guard"])
            .env("PATH", &path)
            .env("LINGER_PIDS", &pids)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
        // 両方のパイプが閉じるまで待つ
        let out = child.wait_with_output().unwrap();
        let took = start.elapsed();
        let left = std::fs::read_to_string(&pids).unwrap_or_default();
        left.lines().for_each(stop);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            !left.is_empty(),
            "{mouth}: 偽の git が起きていない: {stdout}"
        );
        assert!(stdout.contains("\"deny\""), "{mouth}: {stdout}");
        assert!(
            took < Duration::from_secs(60),
            "{mouth}: 残った git の子を待った ({took:?})"
        );
    }
}
