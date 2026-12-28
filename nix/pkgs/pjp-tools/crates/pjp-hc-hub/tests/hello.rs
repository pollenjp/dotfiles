//! `pjp hub hello` の結合のテスト。ハブの見分けと雛形の行を、本物の git で作ったハブで見る (hc の行の中身は src/hello.rs の
//! 単体のテストが偽の hc で見る。ここでは PATH に hc を置かず、hc が無いときの NG を見る)。

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{Sandbox, stderr, stdout};

/// git だけが見える PATH。手元の hc (git と同じ bin にあることがある) を見せない: テストからユーザーの hc の session を
/// 読まない。Unix は git の symlink だけを置いた bin、Windows は Git for Windows の git.exe のある所。
fn path_with_git_only(sb: &Sandbox) -> PathBuf {
    let git = pjp_core::process::find_in_path("git").expect("git が PATH に無い");
    #[cfg(unix)]
    {
        let bin = sb.root.join("bin-git-only");
        if !bin.exists() {
            std::fs::create_dir_all(&bin).unwrap();
            std::os::unix::fs::symlink(&git, bin.join("git")).unwrap();
        }
        bin
    }
    #[cfg(windows)]
    {
        let _ = sb;
        let dir = git.parent().unwrap().to_path_buf();
        assert!(
            pjp_core::process::find_in(dir.as_os_str(), "hc").is_none(),
            "git と同じ所に hc がある"
        );
        dir
    }
}

fn hello(sb: &Sandbox, cwd: &Path) -> Output {
    let mut c = sb.hub(&["hello"]);
    c.current_dir(cwd).env("PATH", path_with_git_only(sb));
    c.output().unwrap()
}

fn line<'a>(out: &'a str, starts: &str) -> &'a str {
    out.lines()
        .map(str::trim)
        .find(|l| l.starts_with(starts))
        .unwrap_or_else(|| panic!("{starts} で始まる行が無い:\n{out}"))
}

/// pjp hub init で作ったハブと、その worktree。
fn hub_and_worktree(sb: &Sandbox) -> (PathBuf, PathBuf) {
    hub_and_branch(sb, "abc-690-hello")
}

/// pjp hub init で作ったハブと、branch `branch` の worktree。
fn hub_and_branch(sb: &Sandbox, branch: &str) -> (PathBuf, PathBuf) {
    let hub = sb.home.join("h");
    let out = sb.hub(&["init"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let wt = sb
        .home
        .join(".herdr")
        .join("worktrees")
        .join("h")
        .join(branch.replace('/', "-"));
    sb.git(
        &hub,
        &["worktree", "add", "-q", "-b", branch, &wt.to_string_lossy()],
    );
    (hub, wt)
}

#[test]
fn worktree_branch_name_is_not_flagged() {
    // 旧 herdr のハブの worktree と同じ形 (worktree/<名前>) の branch も、ほかの branch と同じに扱う (旧 herdr の見回りはやめた)
    let sb = Sandbox::new("hello-branch");
    let (_, wt) = hub_and_branch(&sb, "worktree/rapid-stone");
    let o = stdout(&hello(&sb, &wt));
    assert!(
        line(&o, "ok  ハブ:").contains("branch worktree/rapid-stone"),
        "{o}"
    );
    assert!(!o.contains("!!  ハブ:"), "{o}");
}

#[test]
fn in_a_hub_worktree() {
    let sb = Sandbox::new("hello-worktree");
    let (_, wt) = hub_and_worktree(&sb);
    let out = hello(&sb, &wt);
    let o = stdout(&out);
    let hub = line(&o, "ok  ハブ:");
    assert!(hub.contains("branch abc-690-hello"), "{hub}");
    assert!(hub.contains("Repositories の行 ~/h"), "{hub}");
    assert!(
        line(&o, "ok  雛形:").contains("この worktree も雛形どおり"),
        "{o}"
    );
    // hc が無いと NG (ハブの会話は hc の端末で動く)
    assert!(line(&o, "NG  hc:").contains("PATH にありません"), "{o}");
    assert_eq!(out.status.code(), Some(1), "{o}");
    assert!(o.trim_end().ends_with("NG が 1 件あります。"), "{o}");
}

#[test]
fn in_the_main_checkout() {
    let sb = Sandbox::new("hello-main");
    let (hub, _) = hub_and_worktree(&sb);
    let out = hello(&sb, &hub);
    let o = stdout(&out);
    assert!(line(&o, "!!  ハブ:").contains("main の checkout"), "{o}");
    assert!(line(&o, "ok  雛形:").contains("は雛形どおり"), "{o}");
}

#[test]
fn outside_a_hub() {
    let sb = Sandbox::new("hello-outside");
    let plain = sb.root.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let out = hello(&sb, &plain);
    let o = stdout(&out);
    assert!(line(&o, "NG  ハブ:").contains("ハブの外"), "{o}");
    assert!(!o.contains("雛形:"), "{o}");

    let repo = sb.root.join("repo");
    sb.init_repo(&repo, true, Some("https://github.com/o/r.git"));
    let o = stdout(&hello(&sb, &repo));
    assert!(line(&o, "NG  ハブ:").contains("remote"), "{o}");
}

#[test]
fn in_an_old_herdr_hub() {
    // hub-init.sh が作った旧 herdr のハブ (pjp.hub.skill が無い) では、雛形を見ない。hc 版のハブへの移し方を出す
    let sb = Sandbox::new("hello-herdr");
    let hub = sb.home.join("h");
    sb.init_repo(&hub, true, None);
    sb.git(&hub, &["config", "pjp.devtracker.repo", "~/h"]);
    let o = stdout(&hello(&sb, &hub));
    let old = line(&o, "!!  ハブ:");
    let root = old
        .strip_prefix("!!  ハブ: ")
        .and_then(|rest| rest.split_once(" は旧 herdr のハブ (hub-init.sh が作ったもの。"))
        .map_or_else(|| panic!("{old}"), |(root, _)| root);
    // 設定を付けてから、ハブの main の checkout に pjp hub init を打つ (init は旧 herdr のハブを黙って書き換えない)
    assert!(
        old.contains(&format!(
            "git -C {root} config pjp.hub.skill pjp-hc-hub を付けて pjp hub init --dir {root} を打つ"
        )),
        "{old}"
    );
    // やめた旧 herdr の skill と見回りを、今あるものとして言わない
    assert!(
        !old.contains("pjp-herdr-hub") && !old.contains("見回り"),
        "{old}"
    );
    assert!(line(&o, "--  雛形:").contains("旧 herdr"), "{o}");

    // Orca の会話では、移す先は Orca のハブ (init に --flavor orca を渡したときの案内と同じ)
    let mut c = sb.hub(&["hello"]);
    c.current_dir(&hub)
        .env("PATH", path_with_git_only(&sb))
        .env("ORCA_WORKTREE_ID", "r1::w");
    let in_orca = stdout(&c.output().unwrap());
    let old = line(&in_orca, "!!  ハブ:");
    assert!(
        old.contains(&format!(
            "Orca のハブにするなら git -C {root} config pjp.hub.skill pjp-orca-hub を付けて pjp hub init --flavor orca --dir {root} を打つ"
        )),
        "{in_orca}"
    );
    // (一時ディレクトリの名前に pjp-hc-hub が入るので、skill の値の形で見る)
    assert!(!old.contains("pjp.hub.skill pjp-hc-hub"), "{in_orca}");

    // T3 Code の会話では、移す先は T3 Code のハブ
    let mut c = sb.hub(&["hello"]);
    c.current_dir(&hub)
        .env("PATH", path_with_git_only(&sb))
        .env("T3CODE_THREAD_ID", "th1");
    let in_t3 = stdout(&c.output().unwrap());
    let old = line(&in_t3, "!!  ハブ:");
    assert!(
        old.contains(&format!(
            "T3 Code のハブにするなら git -C {root} config pjp.hub.skill pjp-t3-hub を付けて pjp hub init --flavor t3 --dir {root} を打つ"
        )),
        "{in_t3}"
    );
}

#[test]
fn old_worktree_files_are_flagged() {
    // 雛形が変わる前に切った worktree は、hook が古いまま
    let sb = Sandbox::new("hello-old-wt");
    let (_, wt) = hub_and_worktree(&sb);
    std::fs::write(wt.join(".claude").join("settings.json"), "{}\n").unwrap();
    let o = stdout(&hello(&sb, &wt));
    let old = line(&o, "!!  雛形:");
    assert!(old.contains(".claude/settings.json"), "{old}");
    assert!(!old.contains("CLAUDE.md"), "{old}");
}

#[test]
fn in_t3_code() {
    // T3 Code の会話 (HC_TERMINAL_ID が無く T3CODE_THREAD_ID がある): この端末の代わりに T3 の行を出す
    let sb = Sandbox::new("hello-t3");
    let out = sb.hub(&["init", "--flavor", "t3"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let hub = sb.home.join("t3-hub");
    // T3 Code の worktree のスレッドの worktree (~/.t3/worktrees/t3-hub/…。branch は t3/…)
    let wt = sb
        .home
        .join(".t3")
        .join("worktrees")
        .join("t3-hub")
        .join("t3-hello");
    sb.git(
        &hub,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "t3/hello",
            &wt.to_string_lossy(),
        ],
    );
    let t3 = sb.home.join(".claude").join("t3");
    sb.write(&t3.join("settings.json"), "{}\n");
    sb.write(&t3.join("CLAUDE.t3.md"), "# T3\n");
    sb.write(
        &sb.home.join(".t3").join("userdata").join("settings.json"),
        r#"{"providerInstances":{"claudeAgent":{"config":{"launchArgs":"--settings ~/.claude/t3/settings.json --append-system-prompt-file ~/.claude/t3/CLAUDE.t3.md"}}}}"#,
    );
    // cli は T3 の CLI (env T3CODE_CLI_PATH)。今は 2026-11-23T00:00:00Z に止める (リンクの期限と比べる)
    let t3_hello = |cwd: &Path, cli: Option<&Path>| {
        let mut c = sb.hub(&["hello"]);
        c.current_dir(cwd)
            .env("PATH", path_with_git_only(&sb))
            .env("T3CODE_THREAD_ID", "thread-it")
            .env("PJP_NOW", "2026-11-23T00:00:00Z");
        if let Some(cli) = cli {
            c.env("T3CODE_CLI_PATH", cli);
        }
        c.output().unwrap()
    };

    let out = t3_hello(&wt, None);
    let o = stdout(&out);
    let hub_line = line(&o, "ok  ハブ:");
    assert!(
        hub_line.contains("branch t3/hello") && hub_line.contains("Repositories の行 ~/t3-hub"),
        "{o}"
    );
    assert!(
        line(&o, "ok  雛形:").contains("この worktree も雛形どおり"),
        "{o}"
    );
    assert_eq!(
        line(&o, "ok  T3 のスレッド:"),
        "ok  T3 のスレッド: thread-it"
    );
    assert!(!o.contains("この端末"), "{o}");
    // T3 の CLI が無ければ、T3 のリンクは見ない
    assert!(
        line(&o, "--  T3 のリンク:").contains("T3CODE_CLI_PATH"),
        "{o}"
    );
    assert_eq!(
        o.lines()
            .filter(|l| l.trim().starts_with("ok  T3 の設定:"))
            .count(),
        2,
        "{o}"
    );
    // hc が無いと NG (長い子の見張りと、Windows に無い pjp ticket の command に使う)。NG はそれだけ
    assert!(line(&o, "NG  hc:").contains("PATH にありません"), "{o}");
    assert_eq!(out.status.code(), Some(1), "{o}");
    assert!(o.trim_end().ends_with("NG が 1 件あります。"), "{o}");

    // T3 の CLI (Windows は本物と同じ .cmd) でリンク先を見る。つなぐ先 (urls) は出さない
    let cli = fake_t3_cli(
        &sb,
        r#"[{"environmentId":"e1","label":"host-a","urls":["https://host-a.example:3773/?token=s3cr3t"],"access":"full-access","linkedAt":"2026-11-22T06:06:54.611Z","expiresAt":"2026-12-22T06:06:54.611Z","lastReachedAt":"2026-11-23T00:27:40.235Z","lastError":null,"status":"reachable"}]"#,
    );
    let o = stdout(&t3_hello(&wt, Some(&cli)));
    assert_eq!(
        line(&o, "ok  T3 のリンク host-a:"),
        "ok  T3 のリンク host-a: reachable (access full-access・期限 2026-12-22 まであと 30 日)",
        "{o}"
    );
    assert!(!o.contains("s3cr3t"), "{o}");

    // main の checkout では、T3 で worktree のスレッドを作るよう促す
    let o = stdout(&t3_hello(&hub, None));
    assert!(
        line(&o, "!!  ハブ:").contains("T3 Code で worktree のスレッド"),
        "{o}"
    );

    // herdr-app と hc のハブ (~/h) の worktree で開いた T3 Code の会話は、T3 Code のハブ (~/t3-hub) へ移る手を出す。雛形は ~/h の雛形で見る
    let (_, h_wt) = hub_and_worktree(&sb);
    let o = stdout(&t3_hello(&h_wt, None));
    let mismatch = line(&o, "!!  ハブ:");
    for want in [
        "herdr-app と hc のハブ",
        "T3 Code の会話は T3 Code のハブ ~/t3-hub の worktree で立てる (skill pjp-t3-hub)",
        "T3 Code の画面で ~/t3-hub をプロジェクトに足し",
        "dotfiles apply --steps t3-hub",
        "pjp hub init --flavor t3",
    ] {
        assert!(mismatch.contains(want), "{want}: {o}");
    }
    assert!(
        line(&o, "ok  雛形:").contains("この worktree も雛形どおり"),
        "{o}"
    );

    // T3 Code のハブの worktree で開いた herdr-app と hc の会話は、~/h を示す (T3 Code のハブへ移る手は添えない)
    let mut c = sb.hub(&["hello"]);
    c.current_dir(&wt).env("PATH", path_with_git_only(&sb));
    let o = stdout(&c.output().unwrap());
    let mismatch = line(&o, "!!  ハブ:");
    for want in [
        "T3 Code のハブ (",
        "pjp-t3-hub",
        "herdr-app と hc の会話は herdr-app と hc のハブ ~/h の worktree で立てる (skill pjp-hc-hub)",
    ] {
        assert!(mismatch.contains(want), "{want}: {o}");
    }
    assert!(!mismatch.contains("プロジェクトに足し"), "{o}");
}

/// 偽の T3 の CLI。どの引数でも `json` を 1 行出す。Windows は本物 (`~/.t3/bin/t3.cmd`) と同じく .cmd、Unix は sh。
fn fake_t3_cli(sb: &Sandbox, json: &str) -> PathBuf {
    let dir = sb.root.join("t3-bin");
    #[cfg(windows)]
    {
        // cmd の echo は残りの字をそのまま出す (json に % ^ & | < > が無いこと)
        assert!(!json.contains(['%', '^', '&', '|', '<', '>']), "{json}");
        let p = dir.join("t3.cmd");
        sb.write(&p, format!("@echo off\r\necho {json}\r\n"));
        p
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert!(!json.contains('\''), "{json}");
        let p = dir.join("t3");
        sb.write(&p, format!("#!/bin/sh\nprintf '%s\\n' '{json}'\n"));
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}

/// 偽の Orca の CLI (`orca`)。`status`・`worktree current`・`repo list` に、Orca の `--json` の包みで答える。repo list は
/// `repo` を登録した形。Windows は .cmd (PATHEXT で `orca` と打てる)、Unix は sh。
fn fake_orca_cli(sb: &Sandbox, repo: &Path) -> PathBuf {
    let dir = sb.root.join("orca-bin");
    let status = r#"{"id":"s","ok":true,"result":{"target":{"kind":"local"},"app":{"running":true,"pid":7},"runtime":{"state":"ready","reachable":true,"runtimeId":"rt","appVersion":"1.4.304"},"graph":{"state":"ready"}}}"#;
    let current = r#"{"id":"c","ok":true,"result":{"worktree":{"id":"r1::w","displayName":"calm-lake","branch":"refs/heads/calm-lake","parentWorktreeId":null}}}"#;
    let path = serde_json::to_string(&repo.to_string_lossy()).unwrap();
    let list = format!(
        r#"{{"id":"l","ok":true,"result":{{"repos":[{{"id":"r1","path":{path},"displayName":"o","connectionId":null}}]}}}}"#
    );
    #[cfg(windows)]
    {
        for json in [status, current, list.as_str()] {
            assert!(!json.contains(['%', '^', '&', '|', '<', '>']), "{json}");
        }
        let p = dir.join("orca.cmd");
        sb.write(
            &p,
            format!(
                "@echo off\r\nif \"%~1\"==\"status\" echo {status}\r\nif \"%~1\"==\"worktree\" echo {current}\r\nif \"%~1\"==\"repo\" echo {list}\r\n"
            ),
        );
        p
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for json in [status, current, list.as_str()] {
            assert!(!json.contains('\''), "{json}");
        }
        let p = dir.join("orca");
        sb.write(
            &p,
            format!(
                "#!/bin/sh\ncase \"$1\" in\n  status) printf '%s\\n' '{status}' ;;\n  worktree) printf '%s\\n' '{current}' ;;\n  repo) printf '%s\\n' '{list}' ;;\n  *) exit 1 ;;\nesac\n"
            ),
        );
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}

/// git と、`extra` (あれば) だけが見える PATH。
fn path_with(sb: &Sandbox, extra: Option<&Path>) -> std::ffi::OsString {
    let mut dirs = vec![path_with_git_only(sb)];
    dirs.extend(extra.map(Path::to_path_buf));
    std::env::join_paths(dirs).unwrap()
}

#[test]
fn in_orca() {
    // Orca の端末の会話 (HC_TERMINAL_ID が無く ORCA_WORKTREE_ID がある): この端末と hc の machine の代わりに Orca の行を出す
    let sb = Sandbox::new("hello-orca");
    let out = sb.hub(&["init", "--flavor", "orca"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let hub = sb.home.join("o");
    // Orca がハブに切った worktree (~/orca/workspaces/o/<名前>)
    let wt = sb
        .home
        .join("orca")
        .join("workspaces")
        .join("o")
        .join("calm-lake");
    sb.git(
        &hub,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "calm-lake",
            &wt.to_string_lossy(),
        ],
    );
    let cli = fake_orca_cli(&sb, &hub);
    let orca_hello = |cwd: &Path, orca: bool| {
        let mut c = sb.hub(&["hello"]);
        c.current_dir(cwd)
            .env("PATH", path_with(&sb, orca.then(|| cli.parent().unwrap())))
            .env("ORCA_WORKTREE_ID", "r1::w")
            .env("ORCA_TERMINAL_HANDLE", "term_it");
        c.output().unwrap()
    };

    let out = orca_hello(&wt, true);
    let o = stdout(&out);
    let hub_line = line(&o, "ok  ハブ:");
    assert!(hub_line.contains("branch calm-lake"), "{o}");
    assert!(hub_line.contains("Repositories の行 ~/o"), "{o}");
    assert!(
        line(&o, "ok  雛形:").contains("この worktree も雛形どおり"),
        "{o}"
    );
    assert_eq!(
        line(&o, "ok  Orca の worktree:"),
        "ok  Orca の worktree: calm-lake (branch calm-lake・親なし・この端末 term_it)"
    );
    assert!(line(&o, "ok  Orca:").contains("runtime ready"), "{o}");
    assert!(
        line(&o, "ok  Orca の repo の登録:").contains("を登録している"),
        "{o}"
    );
    assert!(!o.contains("見回り"), "{o}");
    for not in ["この端末:", "hc の machine", "NG  hc", "panel"] {
        assert!(!o.contains(not), "{not}: {o}");
    }
    assert_eq!(out.status.code(), Some(0), "{o}");
    assert!(o.trim_end().ends_with("NG はありません。"), "{o}");

    // orca が PATH に無ければ NG (子の worktree を立てられない)
    let out = orca_hello(&wt, false);
    let o = stdout(&out);
    assert!(line(&o, "NG  orca:").contains("PATH にありません"), "{o}");
    assert_eq!(out.status.code(), Some(1), "{o}");

    // main の checkout では、Orca でこのハブの worktree を作るよう促す
    let o = stdout(&orca_hello(&hub, true));
    assert!(
        line(&o, "!!  ハブ:").contains("Orca でこのハブの worktree を作って始める"),
        "{o}"
    );
}

#[test]
fn hub_and_conversation_kinds_must_match() {
    // herdr-app と hc のハブ (~/h) を Orca で開いた会話・Orca のハブ (~/o) を herdr-app で開いた会話は、正しいハブを示す
    let sb = Sandbox::new("hello-mismatch");
    let (_, h_wt) = hub_and_worktree(&sb);
    let mut c = sb.hub(&["hello"]);
    c.current_dir(&h_wt)
        .env("PATH", path_with_git_only(&sb))
        .env("ORCA_WORKTREE_ID", "r1::w");
    let o = stdout(&c.output().unwrap());
    let mismatch = line(&o, "!!  ハブ:");
    for want in [
        "herdr-app と hc のハブ",
        "pjp-hc-hub",
        "Orca の会話は Orca のハブ ~/o の worktree で立てる",
        "pjp-orca-hub",
    ] {
        assert!(mismatch.contains(want), "{want}: {o}");
    }
    // 雛形は、ハブの種類 (hc) の雛形で見る
    assert!(
        line(&o, "ok  雛形:").contains("この worktree も雛形どおり"),
        "{o}"
    );

    let out = sb.hub(&["init", "--flavor", "orca"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let o_hub = sb.home.join("o");
    let o_wt = sb.home.join(".herdr").join("worktrees").join("o").join("x");
    sb.git(
        &o_hub,
        &["worktree", "add", "-q", "-b", "x", &o_wt.to_string_lossy()],
    );
    let o = stdout(&hello(&sb, &o_wt));
    let mismatch = line(&o, "!!  ハブ:");
    for want in [
        "Orca のハブ",
        "pjp-orca-hub",
        "herdr-app と hc の会話は herdr-app と hc のハブ ~/h の worktree で立てる (skill pjp-hc-hub)",
    ] {
        assert!(mismatch.contains(want), "{want}: {o}");
    }
    assert!(
        line(&o, "ok  雛形:").contains("この worktree も雛形どおり"),
        "{o}"
    );
    // T3 Code の会話は T3 Code のハブ ~/t3-hub を pjp-t3-hub で使う
    let mut c = sb.hub(&["hello"]);
    c.current_dir(&o_wt)
        .env("PATH", path_with_git_only(&sb))
        .env("T3CODE_THREAD_ID", "th1");
    let o = stdout(&c.output().unwrap());
    assert!(
        line(&o, "!!  ハブ:").contains(
            "T3 Code の会話は T3 Code のハブ ~/t3-hub の worktree で立てる (skill pjp-t3-hub)"
        ),
        "{o}"
    );
}

#[test]
fn hub_with_differences_is_flagged() {
    let sb = Sandbox::new("hello-diff");
    let (hub, wt) = hub_and_worktree(&sb);
    std::fs::write(hub.join("CLAUDE.md"), "# 手で直した\n").unwrap();
    let o = stdout(&hello(&sb, &wt));
    assert!(line(&o, "!!  雛形:").contains("pjp hub check"), "{o}");
}

#[test]
fn local_rules_line_reports_hub_toml_and_child_rules_md() {
    let sb = Sandbox::new("hello-local-rules");
    let (_, wt) = hub_and_worktree(&sb);
    let cfg = sb.home.join(".config").join("pjp");

    // 1. 両方未設定
    let o = stdout(&hello(&sb, &wt));
    assert_eq!(
        line(&o, "ok  ローカルルール:"),
        "ok  ローカルルール: 未設定 (pjp child rules --init で既定を置く)"
    );

    // 2. hub.toml [child] と child-rules.md (コメントのみ)
    sb.write(
        &cfg.join("hub.toml"),
        "[child]\ndefault_cli = \"codex\"\nmax_effort = \"high\"\n",
    );
    sb.write(&cfg.join("child-rules.md"), "<!-- コメントのみ -->\n");
    let o = stdout(&hello(&sb, &wt));
    let l = line(&o, "ok  ローカルルール:");
    assert!(
        l.contains("hub.toml [child] あり (default_cli=codex・max_effort=high)")
            && l.contains("child-rules.md あり (1 行・コメントのみまたは空)"),
        "{l}"
    );

    // 3. child-rules.md に有効な本文を追加 + [handoff] も追加
    sb.write(
        &cfg.join("hub.toml"),
        "[child]\ndefault_cli = \"codex\"\nmax_effort = \"high\"\n[handoff]\nmode = \"selector\"\ndefault_cli = \"agy\"\n",
    );
    sb.write(&cfg.join("child-rules.md"), "# ルール\n- 調査は codex\n");
    let o = stdout(&hello(&sb, &wt));
    let l = line(&o, "ok  ローカルルール:");
    assert!(
        l.contains("hub.toml [child] あり (default_cli=codex・max_effort=high)・[handoff] あり (mode=selector・default_cli=agy)")
            && l.contains("child-rules.md あり (2 行。pjp child rules で確認)"),
        "{l}"
    );

    // 3b. pjp hub handoff-argv 結合テスト (hub.toml [handoff] と明示引数の統合)
    let out_sel = sb
        .hub(&["handoff-argv", "--prompt", "話題を切り離す"])
        .output()
        .unwrap();
    assert_eq!(out_sel.status.code(), Some(0), "{}", stderr(&out_sel));
    assert_eq!(
        stdout(&out_sel).trim(),
        r#"{"mode":"selector","cli":"agy","argv":["agent-selector","--default-agent","agy","--prompt","話題を切り離す"]}"#
    );

    let out_yes = sb
        .hub(&[
            "handoff-argv",
            "--yes",
            "--cli",
            "claude",
            "--account",
            "work",
            "--effort",
            "high",
            "--prompt",
            "即起動",
        ])
        .output()
        .unwrap();
    assert_eq!(out_yes.status.code(), Some(0), "{}", stderr(&out_yes));
    assert_eq!(
        stdout(&out_yes).trim(),
        r#"{"mode":"auto","cli":"claude","argv":["agent-selector","--yes","--account","work","--effort","high","--prompt","即起動","claude"]}"#
    );

    // 3c. 性能レベルの対応表の上書き (それだけでも、ほかの節と一緒でも)。使えない書き方は !!
    let level = "[levels.L3]\nclaude = { model = \"claude-opus-5-6\", effort = \"xhigh\" }\n";
    sb.write(&cfg.join("hub.toml"), level);
    let o = stdout(&hello(&sb, &wt));
    assert!(
        line(&o, "ok  ローカルルール:").contains("hub.toml [levels] あり ([levels.L3].claude)"),
        "{o}"
    );
    sb.write(
        &cfg.join("hub.toml"),
        format!("[child]\nmax_effort = \"high\"\n{level}"),
    );
    let o = stdout(&hello(&sb, &wt));
    assert!(
        line(&o, "ok  ローカルルール:").contains(
            "hub.toml [child] あり (max_effort=high)・[levels] あり ([levels.L3].claude)"
        ),
        "{o}"
    );
    sb.write(&cfg.join("hub.toml"), "[levels.L9]\n");
    let o = stdout(&hello(&sb, &wt));
    let l = line(&o, "!!  ローカルルール:");
    assert!(
        l.contains("hub.toml の設定エラー") && l.contains("L9"),
        "{l}"
    );

    // 4. hub.toml が壊れているときは !! (Warn)
    sb.write(&cfg.join("hub.toml"), "[child\n");
    let o = stdout(&hello(&sb, &wt));
    assert!(
        line(&o, "!!  ローカルルール:").contains("hub.toml の読込エラー"),
        "{o}"
    );
}
