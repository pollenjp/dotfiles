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
        &["graph"][..],
        &["graph", "--format", "json"][..],
        &["graph", "--format", "ascii"][..],
        &["graph", "--format", "mermaid"][..],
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

#[test]
fn resume_resets_worker_daily_and_status_reflects_it() {
    let h = Home::new("worker-daily-resume");
    let now = "2026-11-23T01:00:00Z"; // JST 2026-11-23 10:00
    let today = "2026-11-23";
    let repo_dir = "state/pjp/mq/repos/github.com/example/demo";
    write(
        &h.path(&format!("{repo_dir}/circuit.json")),
        &format!(
            r#"{{"schema":1,"paused":false,"pause_reason":null,"merge_breaker":{{}},"release_breaker":{{}},"worker_daily":{{"date":"{today}","count":3}}}}"#
        ),
    );
    write(
        &h.path(&format!("{repo_dir}/view.json")),
        &format!(
            r#"{{"schema":1,"updated_at":"{now}","repo":"github.com/example/demo","paused":false,"lease":null,"pending_merges":[],"pending_releases":[],"waiting_reason":null,"next_eval_at":null,"worker_daily":{{"date":"{today}","count":3,"limit":3}}}}"#
        ),
    );

    let run_at = |args: &[&str]| {
        h.command(args)
            .env("PJP_NOW", now)
            .env("PJP_MQ_WORKER", "off")
            .output()
            .unwrap()
    };

    // 上限到達時は status に警告と解除コマンドが出る
    let st = run_at(&["status"]);
    assert_eq!(st.status.code(), Some(0), "{}", text(&st.stderr));
    let st_out = text(&st.stdout);
    assert!(
        st_out.contains("[ワーカー上限]")
            && st_out.contains("3/3")
            && st_out.contains("pjp mq resume example/demo"),
        "{st_out}"
    );

    // resume で日次カウンタが 0 にリセットされ、監査ログと status --json へ反映される
    let res = run_at(&["resume", "example/demo"]);
    assert_eq!(res.status.code(), Some(0), "{}", text(&res.stderr));
    let res_out = text(&res.stdout);
    assert!(
        res_out.contains(&format!(
            "release ワーカー日次カウンタもリセットした ({today} の 3 回 → 0)"
        )),
        "{res_out}"
    );
    let log = std::fs::read_to_string(h.path(&format!("state/pjp/mq/log/{today}.jsonl"))).unwrap();
    assert!(
        log.contains("\"what\":\"resume\"")
            && log.contains("\"worker_daily_reset\"")
            && log.contains("\"previous_count\":3"),
        "{log}"
    );

    let st_json = run_at(&["status", "--json"]);
    assert_eq!(st_json.status.code(), Some(0), "{}", text(&st_json.stderr));
    let json_out = text(&st_json.stdout);
    assert!(
        json_out.contains(&format!(r#""date":"{today}""#))
            && json_out.contains(r#""count":0"#)
            && json_out.contains(r#""limit":3"#),
        "{json_out}"
    );
}
