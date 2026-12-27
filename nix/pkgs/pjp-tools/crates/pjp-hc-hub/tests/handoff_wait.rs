//! `pjp hub handoff-wait` の結合テスト (実バイナリ `pjp-hub` と、PATH の先頭に置いた偽の `hc`)。
//!
//! ## 確かめること
//!
//! - 引数の誤りは終了コード 2、`hc` が無い・落ちたら 1 で、どちらも標準出力には何も出さない (呼ぶ側が、この command を知らない古い
//!   道具の 2 と、`hc` の不調の 1 と、待った結果の 0 を分ける)
//! - 信頼の確認を `hc keys <端末> enter` で承認し、動き出したら終了コード 0 と 1 行の JSON を出す
//! - 時間切れも終了コード 0。`--json` が無ければ人が読む形で出す

mod common;

use std::path::Path;
use std::process::Output;

use common::{Sandbox, stderr, stdout};

/// `bin` だけを PATH にして `pjp hub handoff-wait <args>` を打つ (手元の本物の `hc` に届かないようにする)。
fn handoff_wait(sb: &Sandbox, bin: &Path, args: &[&str]) -> Output {
    let mut c = sb.hub(&["handoff-wait"]);
    c.args(args).env("PATH", bin).env("PJP_SLEEP_SCALE", "0.05");
    c.output().unwrap()
}

fn empty_bin(sb: &Sandbox) -> std::path::PathBuf {
    let bin = sb.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    bin
}

#[test]
fn argument_errors_exit_2_and_a_missing_hc_exits_1() {
    let sb = Sandbox::new("handoff-wait-args");
    let bin = empty_bin(&sb);
    let dir = sb.home.join("hc-x");
    let dir = dir.to_str().unwrap();
    for bad in [
        &[][..],
        &["--dir", dir],
        &["--cli", "agy"],
        &["--dir", "", "--cli", "agy"],
        &["--dir", dir, "--cli", "cursor"],
        &["--dir", dir, "--cli", "agy", "--timeout", "0"],
        &["--dir", dir, "--cli", "agy", "--unknown"],
    ] {
        let o = handoff_wait(&sb, &bin, bad);
        assert_eq!(o.status.code(), Some(2), "{bad:?}: {}", stderr(&o));
        assert_eq!(stdout(&o), "", "{bad:?}");
        assert!(
            stderr(&o).starts_with("pjp hub handoff-wait: "),
            "{bad:?}: {}",
            stderr(&o)
        );
    }

    let o = handoff_wait(&sb, &bin, &["--dir", dir, "--cli", "agy", "--json"]);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert_eq!(stdout(&o), "");
    assert!(stderr(&o).contains("hc が見つかりません"), "{}", stderr(&o));

    let o = handoff_wait(&sb, &bin, &["--help"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).contains("pjp hub handoff-wait --dir WORKTREE"));
}

/// 偽の `hc` (sh の script)。`$FAKE/keys` にキーが書かれるまでは信頼の確認で止まり、その後は動いている。
#[cfg(unix)]
fn fake_hc(sb: &Sandbox, dir: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = empty_bin(sb);
    let state = sb.root.join("fake");
    std::fs::create_dir_all(&state).unwrap();
    let screen = |rows: &[&str]| rows.join("\\n");
    let trust = screen(&[
        "Do you trust the contents of this project?",
        "",
        "> Yes, I trust this folder",
        "  No, exit",
        "",
        "  ↑/↓ Navigate · enter Confirm",
    ]);
    let script = format!(
        r#"#!/bin/sh
fake='{state}'
if [ -e "$fake/keys" ]; then status='{{"app":"antigravity","state":"working"}}'; text='> '; word=working
else status='{{"app":"antigravity","kind":"permission","state":"blocked"}}'; text='{trust}'; word=blocked; fi
case "$*" in
  "ls --json") printf '%s\n' "{{\"terminals\":[{{\"address\":\"t12\",\"agent\":\"antigravity\",\"cwd\":\"{dir}\",\"state\":\"live\",\"status\":\"$word\"}}]}}" ;;
  "get t12 --json") printf '%s\n' "{{\"address\":\"t12\",\"cwd\":\"{dir}\",\"state\":\"live\",\"reported\":true,\"status\":$status}}" ;;
  "read t12 --lines 0 --json") printf '%s\n' "{{\"complete\":true,\"how\":\"screen\",\"text\":\"$text\"}}" ;;
  "keys --json t12 "*) printf '%s\n' "$*" >> "$fake/keys"; printf '%s\n' '{{"status":null,"turn":0}}' ;;
  *) printf '%s\n' '{{"error":{{"kind":"usage","message":"unexpected call"}}}}' >&2; exit 2 ;;
esac
"#,
        state = state.display(),
    );
    let hc = bin.join("hc");
    std::fs::write(&hc, script).unwrap();
    std::fs::set_permissions(&hc, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

#[cfg(unix)]
#[test]
fn approves_and_prints_one_json_line() {
    let sb = Sandbox::new("handoff-wait-ready");
    let dir = sb.home.join("hc-x");
    let dir = dir.to_str().unwrap();
    let bin = fake_hc(&sb, dir);
    let o = handoff_wait(&sb, &bin, &["--dir", dir, "--cli", "agy", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        concat!(
            r#"{"status":"ready","address":"t12","cli":"agy","trust_approved":true,"#,
            r#""agent":"antigravity","agent_state":"working","screen":""}"#,
            "\n"
        )
    );
    let keys = std::fs::read_to_string(sb.root.join("fake").join("keys")).unwrap();
    assert_eq!(keys, "keys --json t12 enter\n");
}

#[cfg(unix)]
#[test]
fn a_timeout_exits_0_and_prints_text_without_json() {
    let sb = Sandbox::new("handoff-wait-timeout");
    let dir = sb.home.join("hc-x");
    let bin = fake_hc(&sb, "/somewhere/else");
    let o = handoff_wait(
        &sb,
        &bin,
        &[
            "--dir",
            dir.to_str().unwrap(),
            "--cli",
            "agy",
            "--timeout",
            "1",
        ],
    );
    // 時間切れのときに、終わった端末も探す (偽の hc は `ls --all` を知らず、落ちる)
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert!(stderr(&o).contains("hc ls が落ちました: unexpected call"));

    let script = std::fs::read_to_string(bin.join("hc")).unwrap();
    std::fs::write(
        bin.join("hc"),
        script.replace(r#""ls --json")"#, r#""ls --json" | "ls --all --json")"#),
    )
    .unwrap();
    let o = handoff_wait(
        &sb,
        &bin,
        &[
            "--dir",
            dir.to_str().unwrap(),
            "--cli",
            "agy",
            "--timeout",
            "1",
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "端末が見つからないまま時間切れになった\n  信頼の確認: 自動では答えていない\n"
    );
    assert!(!sb.root.join("fake").join("keys").exists());
}
