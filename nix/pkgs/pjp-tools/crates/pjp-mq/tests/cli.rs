//! `pjp-mq` の exe を外から打つ結合のテスト (一時のホームで、gh・hc・git の無い PATH で打つ)。
//!
//! ## 確かめること
//!
//! - `--help`・`--version`・`status` は、置き場が無くても、gh と hc の無いマシンでも動き、ホームに何も書かない
//! - 誤りは標準エラーに 1 行で出し、終了コードを分ける (使い方の誤りは 2、GitHub を読めないのは 1)
//! - 常駐は 1 つだけで、錠を持っている間は 2 つ目がすぐ終わる

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_pjp-mq");

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pjp-mq-it-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["home", "empty"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        Self(dir)
    }

    fn path(&self, rel: &str) -> PathBuf {
        rel.split('/').fold(self.0.clone(), |p, c| p.join(c))
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(EXE);
        c.args(args)
            .current_dir(self.path("empty"))
            .env("PATH", self.path("empty"))
            .env("HOME", self.path("home"))
            .env("USERPROFILE", self.path("home"))
            .env("XDG_STATE_HOME", self.path("state"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env_remove("HC_TERMINAL_ID")
            .env_remove("ORCA_WORKTREE_ID")
            .env_remove("ORCA_TERMINAL_HANDLE")
            .env_remove("PJP_MQ")
            .env_remove("PJP_NOW")
            .stdin(Stdio::null());
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn write(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

#[test]
fn reads_without_github_or_hc_and_writes_nothing() {
    let h = Home::new("reads");
    for args in [
        &["--help"][..],
        &[][..],
        &["--version"][..],
        &["status"][..],
        &["status", "--compact"][..],
        &["status", "--all"][..],
        &["status", "--json"][..],
        &["events"][..],
        &["log"][..],
    ] {
        let out = h.run(args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&out.stderr)
        );
        assert!(!out.stdout.is_empty(), "{args:?}");
        assert!(
            !text(&out.stdout).contains('\x1b'),
            "非 TTY の出力に ANSI コードを含めない: {args:?}"
        );
    }
    let written: Vec<_> = std::fs::read_dir(h.path("home")).unwrap().collect();
    assert!(written.is_empty(), "{written:?}");
}

#[test]
fn errors_are_one_line_with_their_code() {
    let h = Home::new("errors");
    for (args, code, want) in [
        (&["nope"][..], 2, "知らないサブコマンド"),
        (&["submit", "merge", "12"][..], 2, "--repo owner/repo"),
        (
            &["submit", "merge", "12", "--repo", "owner/demo-repo"][..],
            2,
            "gh が見つかりません",
        ),
    ] {
        let out = h.run(args);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{args:?}: {err}");
        assert!(err.starts_with("pjp mq: ") && err.contains(want), "{err}");
        assert_eq!(err.trim_end().lines().count(), 1, "{err}");
    }
}

#[test]
fn a_second_worker_leaves_at_once() {
    let h = Home::new("worker");
    write(
        &h.path("config/pjp/mq.toml"),
        "schema = 1\n[worker]\nidle_seconds = 5\n",
    );
    let mut first = h.command(&["work"]).stdout(Stdio::piped()).spawn().unwrap();
    let lock = h.path("state/pjp/mq/worker.lock");
    for _ in 0..200 {
        if lock.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let out = h.run(&["work"]);
    assert!(
        text(&out.stdout).contains("もう常駐が動いている"),
        "{}",
        text(&out.stdout)
    );
    // 1 つ目は、することが無いまま 5 秒たって自分で終わる
    assert_eq!(first.wait().unwrap().code(), Some(0));
}
