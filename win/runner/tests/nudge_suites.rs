//! Rust に写した念押しの hook のうち、Linux の bash の版に試験 (`nix/tests/<名前>.test.sh`) があるもの (video-offer-nudge・lang-nudge・ntn-auth-nudge) を、その試験に
//! そのまま流す。試験の script は hook のパスを引数で受けるので、この crate の exe の `claude-hook <名前>` を呼ぶ包みを渡す (`guard_suites.rs` と同じ
//! 形)。例の正本は bash の版の試験の 1 つだけで、bash の版を直したときに Rust の写しがずれると、ここが落ちる。
//!
//! ## 確かめること
//!
//! - 3 つの試験が、どれも Rust の口で全部通る (知らせる文の中身・黙るとき・skill の有る無しと skillOverrides・`PJP_HOOK_AGENT`・
//!   「このセッションでは作らない」の印・autoStart・同じ会話で 1 回だけの印)
//!
//! bash・jq が PATH に無ければ飛ばす (Windows の CI など)。`DOTFILES_WIN_BASH_PARITY=1` なら飛ばさずに落ちる (CI の Linux の job)。

mod common;

use common::{TempDir, which};
use std::path::Path;
use std::process::Command;

fn available() -> bool {
    let must = std::env::var("DOTFILES_WIN_BASH_PARITY").is_ok_and(|v| v == "1");
    let found = cfg!(unix) && ["bash", "jq"].iter().all(|n| which(n).is_some());
    if must && !found {
        panic!("DOTFILES_WIN_BASH_PARITY=1 なのに bash・jq のどれかが無い");
    }
    found
}

/// `nix/tests/<name>.test.sh` を、exe の `claude-hook <name>` を呼ぶ包みに流す
fn suite(name: &str) {
    if !available() {
        return;
    }
    let t = TempDir::new(&format!("suite-{name}"));
    let exe = env!("CARGO_BIN_EXE_dotfiles-win");
    let wrapper = t.write(
        "hook.sh",
        &format!("#!/usr/bin/env bash\nexec '{exe}' claude-hook {name}\n"),
    );
    let test = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../nix/tests")
        .join(format!("{name}.test.sh"));
    let out = Command::new("bash")
        .arg(&test)
        .arg(&wrapper)
        .env("TMPDIR", t.path())
        .output()
        .expect("bash を起こせない");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let failed: Vec<&str> = stdout
        .lines()
        .filter(|l| l.starts_with("  FAIL") || l.starts_with("       "))
        .collect();
    assert!(
        out.status.success(),
        "{name}.test.sh が Rust の口で落ちた:\n{}\n(最後の行: {})\nstderr: {}",
        failed.join("\n"),
        stdout.lines().last().unwrap_or(""),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn video_offer_nudge_suite() {
    suite("video-offer-nudge");
}

#[test]
fn lang_nudge_suite() {
    suite("lang-nudge");
}

#[test]
fn ntn_auth_nudge_suite() {
    suite("ntn-auth-nudge");
}
