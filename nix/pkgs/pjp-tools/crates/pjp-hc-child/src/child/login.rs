//! 端末を立てるマシンに、素の CLI (`claude`・`agy`・`codex`) が入っていてログイン済みかを見る。使う CLI を道具が選ぶときの口。
//!
//! - 認証のファイルは有る無しだけを見て、中身を読まず、出さない。ログインの操作もしない
//! - claude は、渡されたアカウント ([`Account`]) だけを見る。ほかのアカウントへは広げない。確かめ方は `pjp child new --account` と同じ
//! - 印があっても、使えるとは限らない: 期限の切れたログインは見分けられず、agy は、ログインしていなくても一度起きると印
//!   (`jetski_state.pbtxt`) を書く。どちらも、起こした後に端末の `status.kind` が auth になる

use pjp_core::Result;

use super::account::{self, Account};
use super::{Cli, Probe, probe};
use crate::hc::{Hc, Runner};

/// 1 つの CLI が使えるか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Login {
    /// 入っていてログイン済み (起こす実行ファイル。名前付きのアカウントなら launcher)。
    Ready(String),
    /// 入っているが、ログインの印が無く、確かめる手も無い (起こす実行ファイル。[`look_claude`] だけが返す)。
    Unchecked(String),
    /// 実行ファイルが無い (名前付きのアカウントなら、launcher か登録が無い)。
    Missing,
    /// 入っているが、ログインの印が無い。
    SignedOut,
    /// 使えるとは言えない (わけ)。
    Unusable(String),
}

/// CLI ごとの、使えるか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logins {
    pub claude: Login,
    pub agy: Login,
    pub codex: Login,
}

impl Logins {
    pub fn of(&self, cli: Cli) -> &Login {
        match cli {
            Cli::Claude => &self.claude,
            Cli::Agy => &self.agy,
            Cli::Codex => &self.codex,
        }
    }
}

/// `machine` (None はこのマシン) で 3 つの CLI を見る。claude は `account` のもの。マシンを探れなければ失敗。
pub fn look(r: &dyn Runner, machine: Option<&str>, account: &Account) -> Result<Logins> {
    let hc = Hc::new(r);
    let pr = probe(r, &hc, machine, "")?;
    let claude = match claude_login(r, &hc, machine, &pr, account) {
        Login::Unchecked(_) => Login::SignedOut,
        login => login,
    };
    Ok(Logins {
        claude,
        agy: by_mark(&pr.agy, pr.agy_auth),
        codex: by_mark(&pr.codex, pr.codex_auth),
    })
}

/// 使うと決まっている claude (`account` のもの) だけを見る。用意を聞けず、ログインの印も無い素の claude は [`Login::Unchecked`] で返す (`pjp child new` は、
/// そのまま起こす。ログインしていなければ、起こせば分かる)。
pub fn look_claude(r: &dyn Runner, machine: Option<&str>, account: &Account) -> Result<Login> {
    let hc = Hc::new(r);
    let pr = probe(r, &hc, machine, "")?;
    Ok(claude_login(r, &hc, machine, &pr, account))
}

fn claude_login(
    r: &dyn Runner,
    hc: &Hc<'_>,
    machine: Option<&str>,
    pr: &Probe,
    account: &Account,
) -> Login {
    match account::ready(r, hc, machine, pr, account) {
        // 用意を聞けない素の claude は、/login の資格情報のファイルの有無で決める。宣言で素の claude を token で起こすホストにはこのファイルが無い
        // ので、聞けるなら、その答えを先にする
        Ok(ready) if ready.checked || pr.claude_login => Login::Ready(ready.program),
        Ok(ready) => Login::Unchecked(ready.program),
        Err(why) => why.login,
    }
}

/// ログインの印の有無で決める。
fn by_mark(program: &str, signed_in: bool) -> Login {
    if program.is_empty() {
        Login::Missing
    } else if signed_in {
        Login::Ready(program.to_owned())
    } else {
        Login::SignedOut
    }
}

/// claude を起こす argv の頭 (`program` まで)。core の env に紛れた、別のアカウントの印と API キー・token の env を外す。`program` は、確かめて得た
/// 素の claude か launcher (launcher は、そのアカウントに要るものを付け直す)。`windows` は、立てるのが Windows の手元か (`env` が無いので
/// `pjp child env` を挟む)。
pub fn claude_argv(program: &str, windows: bool) -> Vec<String> {
    let mut argv: Vec<&str> = if windows {
        vec!["pjp", "child", "env"]
    } else {
        vec!["env"]
    };
    for name in account::CLEARED_ENV {
        argv.extend(["-u", name]);
    }
    if windows {
        argv.push("--");
    }
    argv.push(program);
    argv.into_iter().map(ToOwned::to_owned).collect()
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 1 回の探りの答えから、CLI ごとに 使える・無い・未ログイン を分ける
    //! - 素の claude は claude-account の答え (0 使える・1 用意が無い) に従い、default を知らない版 (2) と claude-account の無いマシンでは
    //!   `~/.claude/.credentials.json` の有無で決める。ほかの終わり方は「使えない」とわけで、claude-account の出した文は写さない
    //! - 名前付きのアカウントは、その launcher と用意だけで決まり、素の claude が使えても使えなくても変わらない
    //! - 使うと決まっている claude (`look_claude`) は、確かめる手が無いだけなら、使えないとは言わない
    //! - 探るのは、渡されたマシンの側。Windows の手元では sh を使わない
    //! - 探る script を本物の sh で流しても、認証のファイルの中身は出ない (有る無しだけが出る)
    //! - claude を起こす argv は、アカウントの env を外す

    use super::*;
    use crate::testutil::{Fake, TempDir, exec_ok, exec_result};

    const CLAUDE: &str = "/home/u/.nix-profile/bin/claude";
    const CLAUDE_ACCOUNT: &str = "/home/u/.nix-profile/bin/claude-account";
    const CLAUDE_WORK: &str = "/home/u/.nix-profile/bin/claude-work";

    type Check = (i32, &'static str, &'static str);

    /// 探りに `lines` (HOME の行は付ける)、`claude-account check …` に `(終了コード, stdout, stderr)` を返す。
    fn machine(lines: &'static str, check: Check) -> Fake {
        machine_with("", lines, check)
    }

    /// [`machine`] で、名前付きのアカウントの探りには `named` を返すもの。
    fn machine_with(named: &'static str, lines: &'static str, check: Check) -> Fake {
        Fake::new(move |argv| {
            if argv.iter().any(|a| a == "check") {
                exec_result(check.0, check.1, check.2)
            } else if argv.iter().any(|a| a.contains("printf 'launcher=")) {
                exec_ok(named)
            } else {
                exec_ok(&format!("home=/home/u\n{lines}"))
            }
        })
    }

    fn work() -> Account {
        Account::Named("work".to_owned())
    }

    fn plain(f: &Fake, machine: Option<&str>) -> Logins {
        look(f, machine, &Account::Default).unwrap()
    }

    fn execs(f: &Fake) -> Vec<Vec<String>> {
        f.calls()
            .into_iter()
            .filter(|c| c.get(1).is_some_and(|s| s == "exec"))
            .collect()
    }

    #[test]
    fn reads_each_cli_from_one_probe() {
        let f = machine(
            "claude=/home/u/.nix-profile/bin/claude\nagy=/home/u/.local/bin/agy\nagy_auth=1\ncodex=/usr/bin/codex\nclaude-account=/home/u/.nix-profile/bin/claude-account\n",
            (0, "claude: subscription (ログイン済み)\n", ""),
        );
        let got = plain(&f, None);
        assert_eq!(*got.of(Cli::Claude), Login::Ready(CLAUDE.to_owned()));
        assert_eq!(
            *got.of(Cli::Agy),
            Login::Ready("/home/u/.local/bin/agy".to_owned())
        );
        assert_eq!(*got.of(Cli::Codex), Login::SignedOut);
        let calls = execs(&f);
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert!(
            calls[1].ends_with(&[CLAUDE_ACCOUNT, "check", "default"].map(ToOwned::to_owned)),
            "{calls:?}"
        );

        let none = plain(&machine("codex_auth=1\nagy_auth=1\n", (0, "", "")), None);
        assert_eq!(
            none,
            Logins {
                claude: Login::Missing,
                agy: Login::Missing,
                codex: Login::Missing,
            }
        );
    }

    #[test]
    fn claude_follows_claude_account() {
        let with = |file: bool, code: i32| {
            let lines: &'static str = if file {
                "claude=/home/u/.nix-profile/bin/claude\nclaude_login=1\nclaude-account=/home/u/.nix-profile/bin/claude-account\n"
            } else {
                "claude=/home/u/.nix-profile/bin/claude\nclaude-account=/home/u/.nix-profile/bin/claude-account\n"
            };
            let f = machine(lines, (code, "", "claude: 秘密かもしれない文\n"));
            plain(&f, None).claude
        };
        let ready = Login::Ready(CLAUDE.to_owned());
        // 答えが出れば、ファイルの有無より先
        assert_eq!(with(false, 0), ready);
        assert_eq!(with(true, 1), Login::SignedOut);
        // default を知らない前の版は、ファイルで見分ける
        assert_eq!(with(true, 2), ready);
        assert_eq!(with(false, 2), Login::SignedOut);
        assert_eq!(
            with(true, 3),
            Login::Unusable(
                "claude-account check default を確かめられない: 終了コード 3".to_owned()
            )
        );
    }

    #[test]
    fn a_named_account_follows_its_own_launcher() {
        // 素の claude は、いつでも使える所
        const PLAIN: &str = "claude=/home/u/.nix-profile/bin/claude\nclaude_login=1\nclaude-account=/home/u/.nix-profile/bin/claude-account\n";
        const ASKED: &str = "launcher=/home/u/.nix-profile/bin/claude-work\nclaude-account=/home/u/.nix-profile/bin/claude-account\n";
        let with = |named: &'static str, code: i32| {
            let f = machine_with(
                named,
                PLAIN,
                (code, "", "claude-work: 秘密かもしれない文\n"),
            );
            let got = look(&f, None, &work()).unwrap().claude;
            assert_eq!(look_claude(&f, None, &work()).unwrap(), got, "{named}");
            let checks: Vec<Vec<String>> = execs(&f)
                .into_iter()
                .filter(|c| c.iter().any(|a| a == "check"))
                .collect();
            for c in &checks {
                assert_eq!(c.last().unwrap(), "work", "素の claude は見ない: {c:?}");
            }
            got
        };
        let ready = Login::Ready(CLAUDE_WORK.to_owned());
        assert_eq!(with(ASKED, 0), ready);
        assert_eq!(with(ASKED, 1), Login::SignedOut);
        assert_eq!(with(ASKED, 2), Login::Missing, "知らない名前");
        assert_eq!(
            with(ASKED, 3),
            Login::Unusable("claude-account check work を確かめられない: 終了コード 3".to_owned())
        );
        // claude-account の無いマシンは、用意のファイルの有る無し
        for (named, want) in [
            (
                "launcher=/home/u/.nix-profile/bin/claude-work\nlogin=1\n",
                ready.clone(),
            ),
            (
                "launcher=/home/u/.nix-profile/bin/claude-work\ntoken=1\n",
                ready,
            ),
            (
                "launcher=/home/u/.nix-profile/bin/claude-work\n",
                Login::SignedOut,
            ),
            ("launcher=\n", Login::Missing),
        ] {
            assert_eq!(with(named, 0), want, "{named}");
        }
        // core の PATH に無い launcher は、claude を見つけられないので使わない
        for named in [
            "launcher=\noffpath=/home/u/.nix-profile/bin/claude-work\n",
            "launcher=\nclaude-account=/home/u/.nix-profile/bin/claude-account\n",
        ] {
            let Login::Unusable(why) = with(named, 0) else {
                panic!("PATH に無い launcher は使えない: {named}");
            };
            assert!(
                why.contains("claude-work が hc の core の PATH に無い")
                    && why.contains("hc server restart --fresh"),
                "{why}"
            );
        }

        // 素の claude が無くても、launcher だけで決まる
        let f = machine_with(ASKED, "claude=\n", (0, "", ""));
        assert_eq!(
            look(&f, None, &work()).unwrap().claude,
            Login::Ready(CLAUDE_WORK.to_owned())
        );
    }

    #[test]
    fn a_given_claude_is_used_when_nothing_can_tell() {
        const BARE: &str = "claude=/home/u/.nix-profile/bin/claude\nclaude-account=\n";
        const ASKED: &str = "claude=/home/u/.nix-profile/bin/claude\nclaude-account=/home/u/.nix-profile/bin/claude-account\n";
        let given = |lines: &'static str, code: i32| {
            look_claude(&machine(lines, (code, "", "")), None, &Account::Default).unwrap()
        };
        let unchecked = Login::Unchecked(CLAUDE.to_owned());
        // 確かめる手 (claude-account) も /login の資格情報のファイルも無い。探すときは使わない
        assert_eq!(
            plain(&machine(BARE, (0, "", "")), None).claude,
            Login::SignedOut
        );
        assert_eq!(given(BARE, 0), unchecked);
        assert_eq!(given(ASKED, 2), unchecked, "default を知らない版");
        assert_eq!(
            given(
                "claude=/home/u/.nix-profile/bin/claude\nclaude_login=1\n",
                0
            ),
            Login::Ready(CLAUDE.to_owned())
        );
        // 聞けたなら、その答え
        assert_eq!(given(ASKED, 0), Login::Ready(CLAUDE.to_owned()));
        assert_eq!(given(ASKED, 1), Login::SignedOut);
        assert!(matches!(given(ASKED, 3), Login::Unusable(_)));
        assert_eq!(given("claude=\n", 0), Login::Missing);
    }

    #[test]
    fn claude_without_claude_account_looks_at_the_file() {
        for (lines, want) in [
            (
                "claude=/home/u/.nix-profile/bin/claude\nclaude_login=1\nclaude-account=\n",
                Login::Ready(CLAUDE.to_owned()),
            ),
            (
                "claude=/home/u/.nix-profile/bin/claude\nclaude-account=\n",
                Login::SignedOut,
            ),
        ] {
            let f = machine(lines, (0, "", ""));
            assert_eq!(plain(&f, None).claude, want, "{lines}");
            assert_eq!(execs(&f).len(), 1, "claude-account が無ければ聞かない");
        }
    }

    #[test]
    fn looks_at_the_machine() {
        const LINES: &str = "claude=/home/u/.nix-profile/bin/claude\nclaude-account=/home/u/.nix-profile/bin/claude-account\n";
        const NAMED: &str = "launcher=/home/u/.nix-profile/bin/claude-work\nclaude-account=/home/u/.nix-profile/bin/claude-account\n";
        for (account, asks) in [(Account::Default, 2), (work(), 3)] {
            let f = machine_with(NAMED, LINES, (0, "", ""));
            look(&f, Some("box-a"), &account).unwrap();
            assert_eq!(execs(&f).len(), asks, "{account:?}");
            look_claude(&f, Some("box-a"), &account).unwrap();
            let calls = execs(&f);
            assert_eq!(calls.len(), asks * 2, "{calls:?}");
            for c in &calls {
                assert!(c.windows(2).any(|p| p == ["--on", "box-a"]), "{c:?}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_real_script_tells_only_whether_the_files_exist() {
        const SECRET: &str = "do-not-print-this-value";
        let home = TempDir::new("login-sh");
        let run = || {
            let out = std::process::Command::new("sh")
                .args(["-c", &super::super::probe_script(), "sh", ""])
                .env_clear()
                .env("HOME", home.path())
                .env("PATH", "/usr/bin:/bin")
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let marks = |text: &str| -> Vec<String> {
            text.lines()
                .filter(|l| {
                    ["claude_login=", "agy_auth=", "codex_auth="]
                        .iter()
                        .any(|k| l.starts_with(k))
                })
                .map(ToOwned::to_owned)
                .collect()
        };
        // 空のファイルは、ログインの印ではない
        home.write(".claude/.credentials.json", "");
        assert_eq!(marks(&run()), Vec::<String>::new());
        for file in [
            ".claude/.credentials.json",
            ".gemini/antigravity-cli/jetski_state.pbtxt",
            ".codex/auth.json",
        ] {
            home.write(file, SECRET);
        }
        let out = run();
        assert_eq!(
            marks(&out),
            ["claude_login=1", "agy_auth=1", "codex_auth=1"]
        );
        assert!(!out.contains(SECRET), "{out}");
    }

    #[test]
    fn windows_uses_env_and_files() {
        let home = TempDir::new("login-win");
        let at = home.path().display().to_string();
        let run = || {
            let f = Fake::new(|argv| panic!("sh や hc は打たない: {argv:?}"))
                .windows(true)
                .env("USERPROFILE", &at)
                .without("claude-account");
            plain(&f, None)
        };
        assert_eq!(run().claude, Login::SignedOut);
        assert_eq!(run().agy, Login::SignedOut);
        home.write(".claude/.credentials.json", "{}");
        home.write(".gemini/antigravity-cli/jetski_state.pbtxt", "x");
        let got = run();
        assert!(matches!(got.claude, Login::Ready(_)), "{got:?}");
        assert!(matches!(got.agy, Login::Ready(_)), "{got:?}");
        assert_eq!(got.codex, Login::SignedOut);
    }

    #[test]
    fn claude_argv_clears_the_account_env() {
        let cleared = [
            "-u",
            "CLAUDE_CONFIG_DIR",
            "-u",
            "ANTHROPIC_API_KEY",
            "-u",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "-u",
            "ANTHROPIC_AUTH_TOKEN",
        ];
        assert_eq!(
            claude_argv("/bin/claude", false),
            [&["env"][..], &cleared, &["/bin/claude"]].concat()
        );
        assert_eq!(
            claude_argv(r"C:\bin\claude.exe", true),
            [
                &["pjp", "child", "env"][..],
                &cleared,
                &["--", r"C:\bin\claude.exe"]
            ]
            .concat()
        );
    }
}
