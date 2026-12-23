//! `git-gh` launcher (`dotfiles-win` を `git-gh(.exe)` の名前で置いたもの) を本物の `git` と偽の `gh` で通して確かめる。
//!
//! ## 確かめること
//!
//! - `git gh <サブコマンド>` (git のサブコマンド) と `git-gh <サブコマンド>` の両方で呼べる
//! - `git@github.com:` と `ssh://git@github.com/` が `https://github.com/` に読み替わり、GitHub 以外と SSH 別名は読み替わらない。
//!   origin の設定値自体は書き換えない
//! - `credential.https://github.com.helper` が空リセットの後に `gh auth git-credential` に設定され、`github.com` の資格情報を偽 `gh` から取れる
//! - 空白を含むパス・引数・終了コードがそのまま `git` へ透過される
//! - `gh` が PATH に無ければ git を呼ばずに終了コード 127 で止まる
//! - `gh auth token --hostname github.com` が失敗なら git を呼ばずに終了コード 1 で止まり、`gh auth login`・gh の stderr・`gfp-base` を出す

mod common;

use common::{TempDir, which};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn exe_name(base: &str) -> String {
    format!("{base}{}", std::env::consts::EXE_SUFFIX)
}

/// コンパイル済みの `dotfiles-win` バイナリを `dir/git-gh(.exe)` として写す。
fn place_git_gh(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let dest = dir.join(exe_name("git-gh"));
    let src = PathBuf::from(env!("CARGO_BIN_EXE_dotfiles-win"));
    std::fs::copy(&src, &dest).unwrap();
    dest
}

/// 偽の `gh` を `dir` に置く。`FAKE_GH_LOGGED_IN=0` なら `auth token` を失敗させる。
#[cfg(windows)]
fn place_fake_gh(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("gh.cmd");
    let script = concat!(
        "@echo off\r\n",
        "if \"%1\"==\"auth\" if \"%2\"==\"token\" goto :auth_token\r\n",
        "if \"%1\"==\"auth\" if \"%2\"==\"git-credential\" goto :git_credential\r\n",
        "exit /b 2\r\n",
        ":auth_token\r\n",
        "if \"%FAKE_GH_LOGGED_IN%\"==\"0\" goto :not_logged_in\r\n",
        "echo gho_fake\r\n",
        "exit /b 0\r\n",
        ":not_logged_in\r\n",
        "echo no oauth token found for github.com 1>&2\r\n",
        "exit /b 1\r\n",
        ":git_credential\r\n",
        "if not \"%3\"==\"get\" exit /b 0\r\n",
        "echo protocol=https\r\n",
        "echo host=github.com\r\n",
        "echo username=x-access-token\r\n",
        "echo password=gho_fake\r\n",
        "exit /b 0\r\n",
    );
    std::fs::write(&path, script).unwrap();
    path
}

#[cfg(not(windows))]
fn place_fake_gh(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("gh");
    let script = concat!(
        "#!/bin/sh\n",
        "if [ \"$1\" = \"auth\" ] && [ \"$2\" = \"token\" ]; then\n",
        "  if [ \"${FAKE_GH_LOGGED_IN:-1}\" = \"0\" ]; then\n",
        "    echo \"no oauth token found for github.com\" >&2\n",
        "    exit 1\n",
        "  fi\n",
        "  echo gho_fake\n",
        "  exit 0\n",
        "fi\n",
        "if [ \"$1\" = \"auth\" ] && [ \"$2\" = \"git-credential\" ]; then\n",
        "  cat >/dev/null\n",
        "  if [ \"$3\" = \"get\" ]; then\n",
        "    printf 'protocol=https\\nhost=github.com\\nusername=x-access-token\\npassword=gho_fake\\n'\n",
        "  fi\n",
        "  exit 0\n",
        "fi\n",
        "exit 2\n",
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn clean_git_cmd(program: &Path, path_var: &OsString, home: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env("PATH", path_var)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.join("empty-gitconfig"))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_ASKPASS")
        .env_remove("SSH_ASKPASS");
    cmd
}

#[test]
fn git_gh_rewrites_urls_resolves_credentials_and_handles_errors() {
    let Some(real_git) = which(&exe_name("git")) else {
        eprintln!("git が PATH に無いためスキップ");
        return;
    };
    let git_dir = real_git.parent().unwrap().to_path_buf();

    let t = TempDir::new("git-gh-e2e");
    let home = t.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("empty-gitconfig"), "").unwrap();

    // 空白を含むディレクトリに偽 gh と git-gh を配置する (空白パス耐性も同時に検証)
    let bin = t.join("bin dir");
    let git_gh = place_git_gh(&bin);
    let _fake_gh = place_fake_gh(&bin);

    // 偽 gh + git-gh + real git (+ Windows では System32 が cmd.exe のため要る)
    let system32 = if cfg!(windows) {
        std::env::var_os("SystemRoot").map(|sysroot| PathBuf::from(sysroot).join("System32"))
    } else {
        None
    };
    let path_with_gh = std::env::join_paths([bin, git_dir].into_iter().chain(system32)).unwrap();

    // 1. `git gh ls-remote --get-url` で ssh URL が https へ読み替わり、GitHub 以外は読み替わらない
    let out = clean_git_cmd(&real_git, &path_with_gh, &home)
        .args(["gh", "ls-remote", "--get-url", "git@github.com:o/r.git"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "https://github.com/o/r.git"
    );

    let out = clean_git_cmd(&git_gh, &path_with_gh, &home)
        .args(["ls-remote", "--get-url", "ssh://git@github.com/o/r.git"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "https://github.com/o/r.git"
    );

    let out = clean_git_cmd(&real_git, &path_with_gh, &home)
        .args(["gh", "ls-remote", "--get-url", "git@gitlab.com:o/r.git"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "git@gitlab.com:o/r.git"
    );

    // 2. 空白を含む repo の origin URL は書き換えず、使うときだけ https に読み替わる・終了コード透過
    let repo = t.join("repo dir");
    std::fs::create_dir_all(&repo).unwrap();
    assert!(
        clean_git_cmd(&real_git, &path_with_gh, &home)
            .args(["init", "-q"])
            .arg(&repo)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        clean_git_cmd(&real_git, &path_with_gh, &home)
            .arg("-C")
            .arg(&repo)
            .args(["remote", "add", "origin", "ssh://git@github.com/o/r.git"])
            .status()
            .unwrap()
            .success()
    );
    let out = clean_git_cmd(&real_git, &path_with_gh, &home)
        .args(["gh", "-C"])
        .arg(&repo)
        .args(["remote", "get-url", "origin"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "https://github.com/o/r.git"
    );
    let stored = clean_git_cmd(&real_git, &path_with_gh, &home)
        .arg("-C")
        .arg(&repo)
        .args(["config", "--get", "remote.origin.url"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&stored.stdout).trim(),
        "ssh://git@github.com/o/r.git"
    );

    // 終了コード透過 (存在しない ref -> 1)
    let rc = clean_git_cmd(&real_git, &path_with_gh, &home)
        .args(["gh", "-C"])
        .arg(&repo)
        .args(["rev-parse", "--verify", "--quiet", "refs/heads/nope"])
        .status()
        .unwrap();
    assert_eq!(rc.code(), Some(1));

    // 3. credential fill で github.com の資格情報が偽 gh から取れる
    let mut child = clean_git_cmd(&real_git, &path_with_gh, &home)
        .args(["gh", "credential", "fill"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"protocol=https\nhost=github.com\n\n")
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "credential fill failed: stdout={stdout} stderr={stderr}"
    );
    assert!(
        stdout.lines().any(|l| l.trim() == "password=gho_fake"),
        "stdout={stdout} stderr={stderr}"
    );

    // 4. 未ログイン: git を呼ばず exit 1 で止まり、案内と gh の stderr を出す
    let uninit = t.join("should-not-create-1");
    let out = clean_git_cmd(&real_git, &path_with_gh, &home)
        .env("FAKE_GH_LOGGED_IN", "0")
        .args(["gh", "init", "-q"])
        .arg(&uninit)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(!uninit.exists());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("gh auth login"), "{stderr}");
    assert!(
        stderr.contains("no oauth token found for github.com"),
        "{stderr}"
    );
    assert!(stderr.contains("gfp-base"), "{stderr}");

    // 5. gh が PATH に無い: git を呼ばず exit 127 で止まる
    //    (Linux では git_dir (/usr/bin) に本物の gh が同居しうるため、PATH には nogh_bin だけを渡す)
    let nogh_bin = t.join("nogh-bin");
    place_git_gh(&nogh_bin);
    let path_without_gh = std::env::join_paths([&nogh_bin]).unwrap();
    let uninit2 = t.join("should-not-create-2");
    let out = clean_git_cmd(&real_git, &path_without_gh, &home)
        .args(["gh", "init", "-q"])
        .arg(&uninit2)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(127));
    assert!(!uninit2.exists());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("gh が見つかりません"), "{stderr}");
    assert!(stderr.contains("gfp-base"), "{stderr}");
}
