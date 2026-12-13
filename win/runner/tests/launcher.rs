//! runner の exe を `claude-<名前>` の名前で写すと launcher として動く (claude-accounts の手順が置く `claude-<名前>.exe`。Linux と Windows の両方)。
//!
//! ## 確かめること
//!
//! - 用意されていない (`~/.claude-<名前>\settings.json` が無い) と、Claude Code を起こさずに 1 と「まだ用意されていません」・add の打ち直し
//! - settings.json が実体なら 1 と「リンクではありません」(片付け方)
//! - (Unix) settings.json がリンクでも、projects が ~/.claude/projects へのリンクでなければ 1
//! - (Unix) 用意されていれば、PATH の claude に引数をそのまま渡し、CLAUDE_CONFIG_DIR を薄い dir にし、ANTHROPIC_API_KEY などを外し、
//!   子の終了コードで終わる。PATH に claude が無ければ 127
//! - 既定でも登録 (claude-account add) でもない名前は 2 (tester は試験の家の登録に subscription で書く)
//! - (Unix) token のアカウント token1: token のファイルが無ければ 1 と忠告。平文なら claude に CLAUDE_CODE_OAUTH_TOKEN が届く。op の参照なら
//!   PATH の op-reason に理由・read・参照を渡して読んだ値が届き、op-reason が 75 なら 75 で claude は起きない
//! - exe の名前が claude-account なら管理のコマンド (help token を出す・知らない名前の check は 2・素の claude の check default は ~/.claude の
//!   ログインが無ければ 1・audit は宣言の無い token のアカウント (token1) を宣言漏れとして並べて 1)
//! - (Unix) 宣言 (claude-tokens.json) のある既定のアカウント claude-personal は、token のファイルが無ければ 1 と宣言の忠告、あれば claude に
//!   CLAUDE_CODE_OAUTH_TOKEN が届く。宣言の無い claude-work には token のファイルがあっても届かない。claude-account list も personal を token、
//!   work を subscription と出す
//! - (Unix) 起こす前に、初めての画面を済ませた印 (hasCompletedOnboarding) を `.claude.json` に入れる (claude が起きたときには入っている)。
//!   token のアカウントは入れ、/login の資格情報 (.credentials.json) の無い subscription のアカウントには入れない。資格情報があれば、ほかのキーを
//!   残して入れる。JSON として読めなければ触らずに 1 行知らせて起こす。token が無くて起こさないときは書かない

mod common;

use common::TempDir;
use std::path::PathBuf;
use std::process::Command;

struct World {
    t: TempDir,
}

impl World {
    fn new() -> Self {
        let t = TempDir::new("launcher");
        t.write("home/.claude/settings.json", "{}\n");
        t.write(
            "home/.config/claude-accounts/accounts.json",
            "{\"version\":1,\"accounts\":{\"tester\":{\"mode\":\"subscription\"},\"token1\":{\"mode\":\"token\"}}}\n",
        );
        std::fs::create_dir_all(t.join("bin")).unwrap();
        std::fs::create_dir_all(t.join("fakebin")).unwrap();
        for name in ["tester", "token1", "nosuch", "account", "personal", "work"] {
            let exe = t
                .join("bin")
                .join(format!("claude-{name}{}", std::env::consts::EXE_SUFFIX));
            std::fs::copy(env!("CARGO_BIN_EXE_dotfiles-win"), &exe).unwrap();
        }
        World { t }
    }

    fn home(&self) -> PathBuf {
        self.t.join("home")
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        self.run_as("tester", args)
    }

    /// exe を claude-<name> の名前で起こす
    fn run_as(&self, name: &str, args: &[&str]) -> (i32, String, String) {
        let exe = self
            .t
            .join("bin")
            .join(format!("claude-{name}{}", std::env::consts::EXE_SUFFIX));
        let o = Command::new(exe)
            .args(args)
            .env("USERPROFILE", self.home())
            .env("PATH", self.t.join("fakebin"))
            .env("ANTHROPIC_API_KEY", "secret")
            .env("CLAUDE_CODE_OAUTH_TOKEN", "secret")
            .env("CLAUDE_CONFIG_DIR", "/somewhere/else")
            .output()
            .unwrap();
        (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    }
}

#[test]
fn refuses_until_prepared() {
    let w = World::new();
    let (code, out, err) = w.run(&["-p", "hi"]);
    assert_eq!(code, 1, "{out}\n{err}");
    assert!(err.contains("claude-tester: "), "{err}");
    assert!(err.contains("まだ用意されていません"), "{err}");
    // 登録のアカウントの用意は add の打ち直し (既定なら dotfiles apply)
    assert!(
        err.contains("claude-account add tester --mode subscription"),
        "{err}"
    );
    // Claude Code が先に作った実体
    w.t.write("home/.claude-tester/settings.json", "{}\n");
    let (code, _, err) = w.run(&[]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("リンクではありません"), "{err}");
}

#[cfg(unix)]
#[test]
fn passes_arguments_and_exit_code_to_claude() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new();
    std::fs::create_dir_all(w.home().join(".claude-tester")).unwrap();
    std::os::unix::fs::symlink(
        w.home().join(".claude").join("settings.json"),
        w.home().join(".claude-tester").join("settings.json"),
    )
    .unwrap();
    // projects の junction が無ければ起こさない
    let (code, _, err) = w.run(&[]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("projects"), "{err}");
    std::fs::create_dir_all(w.home().join(".claude").join("projects")).unwrap();
    std::os::unix::fs::symlink(
        w.home().join(".claude").join("projects"),
        w.home().join(".claude-tester").join("projects"),
    )
    .unwrap();
    // PATH に claude が無い
    let (code, _, err) = w.run(&[]);
    assert_eq!(code, 127, "{err}");
    assert!(err.contains("PATH に見つかりません"), "{err}");
    let claude = w.t.write(
        "fakebin/claude",
        "#!/bin/sh\necho \"dir=$CLAUDE_CONFIG_DIR\"\necho \"key=${ANTHROPIC_API_KEY-unset}\"\necho \"oauth=${CLAUDE_CODE_OAUTH_TOKEN-unset}\"\nfor a in \"$@\"; do echo \"arg=$a\"; done\nexit 7\n",
    );
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, out, err) = w.run(&["-p", "日本語 の 引数", "--model", "x"]);
    assert_eq!(code, 7, "{out}\n{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            format!("dir={}", w.home().join(".claude-tester").display()).as_str(),
            "key=unset",
            "oauth=unset",
            "arg=-p",
            "arg=日本語 の 引数",
            "arg=--model",
            "arg=x",
        ]
    );
}

#[test]
fn refuses_names_that_are_not_accounts() {
    let w = World::new();
    let (code, _, err) = w.run_as("nosuch", &[]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("claude-account add nosuch"), "{err}");
}

#[test]
fn manager_runs_under_its_name() {
    let w = World::new();
    let (code, out, err) = w.run_as("account", &["help", "token", "token1"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("claude-account add token1 --mode token"),
        "{out}"
    );
    let (code, _, _) = w.run_as("account", &["check", "nosuch"]);
    assert_eq!(code, 2);
    let (code, _, err) = w.run_as("account", &["check", "default"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("claude を起こし、/login する"), "{err}");
    let (code, out, err) = w.run_as("account", &["audit"]);
    assert_eq!(code, 1, "{out}\n{err}");
    assert!(out.starts_with("claude-account audit: "), "{out}");
    assert!(
        out.contains("| token1 | - | - | 無い | - | - | - | 宣言漏れ |"),
        "{out}"
    );
    assert!(
        out.ends_with("判定: ok 0・回す 0・入れる 0・直す 0・宣言漏れ 1\n"),
        "{out}"
    );
}

/// token1 (登録の token のアカウント) の用意 (settings.json と projects のリンク) と偽の claude
#[cfg(unix)]
fn prepare_token1(w: &World) {
    prepare_account(w, "token1");
}

/// アカウント `name` の用意 (settings.json と projects のリンク) と偽の claude (CLAUDE_CONFIG_DIR と認証の env を出して 5 で終わる)
#[cfg(unix)]
fn prepare_account(w: &World, name: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(w.home().join(format!(".claude-{name}"))).unwrap();
    std::fs::create_dir_all(w.home().join(".claude").join("projects")).unwrap();
    for rel in ["settings.json", "projects"] {
        std::os::unix::fs::symlink(
            w.home().join(".claude").join(rel),
            w.home().join(format!(".claude-{name}")).join(rel),
        )
        .unwrap();
    }
    let claude = w.t.write(
        "fakebin/claude",
        "#!/bin/sh\necho \"dir=$CLAUDE_CONFIG_DIR\"\necho \"key=${ANTHROPIC_API_KEY-unset}\"\necho \"oauth=${CLAUDE_CODE_OAUTH_TOKEN-unset}\"\nexit 5\n",
    );
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// 宣言 (runner の手順 claude-tokens が書く claude-tokens.json) のある既定のアカウント claude-personal は、token のファイルの token を渡して
/// 起こす (無ければ起こさずに宣言の忠告)。宣言の無い claude-work は token を渡さない (subscription)。管理のコマンドの list も同じ種類を出す
#[cfg(unix)]
#[test]
fn declared_default_account_passes_the_token() {
    let w = World::new();
    w.t.write(
        "home/.local/state/dotfiles/claude-tokens.json",
        "{\"accounts\":{\"personal\":{\"item\":null,\"label\":\"personal\"}}}\n",
    );
    prepare_account(&w, "personal");
    prepare_account(&w, "work");
    let (code, out, err) = w.run_as("personal", &["-p", "hi"]);
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert!(err.contains("[claude.tokens.personal]"), "{err}");
    assert!(err.contains("claude-account set-token personal"), "{err}");
    w.t.write(
        "home/.config/claude-accounts/personal.env",
        "CLAUDE_CODE_OAUTH_TOKEN=dummy-plain-11\n",
    );
    w.t.write(
        "home/.config/claude-accounts/work.env",
        "CLAUDE_CODE_OAUTH_TOKEN=dummy-plain-12\n",
    );
    let (code, out, err) = w.run_as("personal", &["-p", "hi"]);
    assert_eq!(code, 5, "{out}\n{err}");
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec![
            format!("dir={}", w.home().join(".claude-personal").display()).as_str(),
            "key=unset",
            "oauth=dummy-plain-11",
        ]
    );
    assert!(!err.contains("dummy"), "{err}");
    let (code, out, err) = w.run_as("work", &[]);
    assert_eq!(code, 5, "{out}\n{err}");
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec![
            format!("dir={}", w.home().join(".claude-work").display()).as_str(),
            "key=unset",
            "oauth=unset",
        ]
    );
    let (code, out, err) = w.run_as("account", &["list"]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.lines()
            .any(|l| l.starts_with("personal ") && l.contains(" token ") && l.contains("既定")),
        "{out}"
    );
    assert!(
        out.lines()
            .any(|l| l.starts_with("work ") && l.contains(" subscription ")),
        "{out}"
    );
}

#[cfg(unix)]
#[test]
fn token_account_passes_the_token() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new();
    prepare_token1(&w);
    let (code, out, err) = w.run_as("token1", &["-p", "hi"]);
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert!(err.contains("token がありません"), "{err}");
    assert!(err.contains("claude-account set-token token1"), "{err}");
    w.t.write(
        "home/.config/claude-accounts/token1.env",
        "CLAUDE_CODE_OAUTH_TOKEN=dummy-plain-7\n",
    );
    let (code, out, err) = w.run_as("token1", &["-p", "hi"]);
    assert_eq!(code, 5, "{out}\n{err}");
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec![
            format!("dir={}", w.home().join(".claude-token1").display()).as_str(),
            "key=unset",
            "oauth=dummy-plain-7",
        ]
    );
    assert!(!err.contains("dummy"), "{err}");
    // op の参照: PATH の op-reason が理由・read・参照を受け、読んだ値が届く
    w.t.write(
        "home/.config/claude-accounts/token1.env",
        "CLAUDE_CODE_OAUTH_TOKEN=op://vault/item/field\n",
    );
    let log = w.t.join("op-reason.args");
    let op = w.t.write(
        "fakebin/op-reason",
        &format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done >\"{}\"\nprintf 'dummy-op-7\\n'\n",
            log.display()
        ),
    );
    std::fs::set_permissions(&op, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, out, err) = w.run_as("token1", &[]);
    assert_eq!(code, 5, "{out}\n{err}");
    assert!(out.lines().any(|l| l == "oauth=dummy-op-7"), "{out}");
    let args = std::fs::read_to_string(&log).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        vec![
            "--reason",
            "claude-token1 を起こすのに Claude Code の token (claude setup-token で出したもの) を読む",
            "read",
            "op://vault/item/field"
        ]
    );
    // op-reason が断られた (75): claude を起こさず 75
    std::fs::write(&op, "#!/bin/sh\nexit 75\n").unwrap();
    let (code, out, err) = w.run_as("token1", &[]);
    assert_eq!((code, out.as_str()), (75, ""), "{err}");
}

/// 起こす前に、初めての画面を済ませた印 (hasCompletedOnboarding) を `.claude.json` に入れる (偽の claude は起きたときの中身を出す)。
/// token のアカウントは入れ、/login の資格情報の無い subscription のアカウントには入れない (オンボーディングのログインの段を飛ばさない)。
/// 資格情報があれば入れる。JSON として読めなければ触らずに知らせ、そのまま起こす。token が無くて起こさないときは書かない
#[cfg(unix)]
#[test]
fn seeds_the_onboarding_flag_before_claude() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new();
    prepare_account(&w, "token1");
    prepare_account(&w, "work");
    // PATH は fakebin だけなので、shell の組み込みだけで中身を 1 行ずつ出す
    let claude = w.t.write(
        "fakebin/claude",
        "#!/bin/sh\nf=\"$CLAUDE_CONFIG_DIR/.claude.json\"\nif [ -e \"$f\" ]; then\n  while IFS= read -r l || [ -n \"$l\" ]; do printf 'seed:%s\\n' \"$l\"; done <\"$f\"\nelse\n  echo 'seed: none'\nfi\nexit 5\n",
    );
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let seeded = |name: &str| {
        w.home()
            .join(format!(".claude-{name}"))
            .join(".claude.json")
    };
    // token が無ければ起こさず、印も書かない
    let (code, _, err) = w.run_as("token1", &[]);
    assert_eq!(code, 1, "{err}");
    assert!(!seeded("token1").exists());
    w.t.write(
        "home/.config/claude-accounts/token1.env",
        "CLAUDE_CODE_OAUTH_TOKEN=dummy-plain-13\n",
    );
    let (code, out, err) = w.run_as("token1", &["-p", "hi"]);
    assert_eq!(code, 5, "{out}\n{err}");
    assert_eq!(
        out, "seed:{\nseed:  \"hasCompletedOnboarding\": true\nseed:}\n",
        "{err}"
    );
    assert!(!err.contains("初めての画面"), "{err}");
    // subscription で /login の資格情報が無ければ入れない
    let (code, out, err) = w.run_as("work", &[]);
    assert_eq!((code, out.as_str()), (5, "seed: none\n"), "{err}");
    assert!(!seeded("work").exists());
    w.t.write("home/.claude-work/.credentials.json", "{}\n");
    w.t.write("home/.claude-work/.claude.json", "{\"userID\":\"u1\"}");
    let (code, out, err) = w.run_as("work", &[]);
    assert_eq!(code, 5, "{out}\n{err}");
    assert_eq!(
        out,
        "seed:{\nseed:  \"userID\": \"u1\",\nseed:  \"hasCompletedOnboarding\": true\nseed:}\n",
        "{err}"
    );
    // JSON として読めなければ触らずに知らせ、そのまま起こす
    w.t.write("home/.claude-token1/.claude.json", "{\"a\":");
    let (code, out, err) = w.run_as("token1", &[]);
    assert_eq!((code, out.as_str()), (5, "seed:{\"a\":\n"), "{err}");
    assert!(err.starts_with("claude-token1: "), "{err}");
    assert!(
        err.contains("が JSON の object として読めないので、初めての画面を済ませた印 (hasCompletedOnboarding) を入れずに起こします"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(seeded("token1")).unwrap(),
        "{\"a\":"
    );
}
