//! 端末を立てるマシンに、素の CLI (`claude`・`agy`・`codex`) が入っていてログイン済みかを見る。使う CLI を道具が選ぶときの口。
//!
//! - 認証のファイルは有る無しだけを見て、中身を読まず、出さない。ログインの操作もしない
//! - claude は素の claude (`~/.claude`) だけを見る。`claude-<名前>` のアカウントへは広げない
//! - 印があっても、使えるとは限らない: 期限の切れたログインは見分けられず、agy は、ログインしていなくても一度起きると印
//!   (`jetski_state.pbtxt`) を書く。どちらも、起こした後に端末の `status.kind` が auth になる

use pjp_core::Result;

use super::{Cli, Probe, account, probe};
use crate::hc::{Hc, Runner};

/// 1 つの CLI が使えるか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Login {
    /// 入っていてログイン済み (起こす実行ファイル)。
    Ready(String),
    /// 実行ファイルが無い。
    Missing,
    /// 入っているが、ログインの印が無い。
    SignedOut,
    /// 確かめられない (わけ)。
    Unknown(String),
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

/// `claude-account check default` を待つ秒数。
const CHECK_SECS: u64 = 60;

/// `machine` (None はこのマシン) で 3 つの CLI を見る。マシンを探れなければ失敗。
pub fn look(r: &dyn Runner, machine: Option<&str>) -> Result<Logins> {
    let hc = Hc::new(r);
    let pr = probe(r, &hc, machine, "")?;
    Ok(Logins {
        claude: bare_claude_login(&hc, machine, &pr),
        agy: by_mark(&pr.agy, pr.agy_auth),
        codex: by_mark(&pr.codex, pr.codex_auth),
    })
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

/// 素の claude の用意。claude-account があればその答えで、無いか default を知らない版なら `/login` の資格情報のファイルの有無で決める。
/// 宣言で素の claude を token で起こすホストにはそのファイルが無いので、claude-account の答えを先にする。
fn bare_claude_login(hc: &Hc<'_>, machine: Option<&str>, pr: &Probe) -> Login {
    let by_file = by_mark(&pr.claude, pr.claude_login);
    if pr.claude.is_empty() || pr.claude_account.is_empty() {
        return by_file;
    }
    let asked = hc.exec(
        machine,
        None,
        CHECK_SECS,
        &[&pr.claude_account, "check", "default"],
    );
    let how = match asked {
        Ok(out) if !out.timed_out => match out.code {
            Some(0) => return Login::Ready(pr.claude.clone()),
            Some(1) => return Login::SignedOut,
            Some(2) => return by_file,
            Some(c) => format!("終了コード {c}"),
            None => "シグナルなどで終わった".to_owned(),
        },
        Ok(_) => format!("{CHECK_SECS} 秒で時間切れ"),
        Err(e) => e.message().to_owned(),
    };
    Login::Unknown(format!(
        "claude-account check default を確かめられない: {how}"
    ))
}

/// 素の claude で起こす argv の頭 (`program` まで)。core の env に紛れた、別のアカウントの印と API キー・token の env を外す。
/// `windows` は、立てるのが Windows の手元か (`env` が無いので `pjp child env` を挟む)。
pub fn bare_claude(program: &str, windows: bool) -> Vec<String> {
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
    //! - claude は claude-account の答え (0 使える・1 用意が無い) に従い、default を知らない版 (2) と claude-account の無いマシンでは
    //!   `~/.claude/.credentials.json` の有無で決める。ほかの終わり方は「確かめられない」で、claude-account の出した文は写さない
    //! - 探るのは、渡されたマシンの側。Windows の手元では sh を使わない
    //! - 探る script を本物の sh で流しても、認証のファイルの中身は出ない (有る無しだけが出る)
    //! - 素の claude を起こす argv は、アカウントの env を外す

    use super::*;
    use crate::testutil::{Fake, TempDir, exec_ok, exec_result};

    const CLAUDE: &str = "/home/u/.nix-profile/bin/claude";
    const CLAUDE_ACCOUNT: &str = "/home/u/.nix-profile/bin/claude-account";

    /// 探りに `lines` (HOME の行は付ける)、`claude-account check default` に `(終了コード, stdout, stderr)` を返す。
    fn machine(lines: &'static str, check: (i32, &'static str, &'static str)) -> Fake {
        Fake::new(move |argv| {
            if argv.iter().any(|a| a == "check") {
                exec_result(check.0, check.1, check.2)
            } else {
                exec_ok(&format!("home=/home/u\n{lines}"))
            }
        })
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
        let got = look(&f, None).unwrap();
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

        let none = look(&machine("codex_auth=1\nagy_auth=1\n", (0, "", "")), None).unwrap();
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
            look(
                &machine(lines, (code, "", "claude: 秘密かもしれない文\n")),
                None,
            )
            .unwrap()
            .claude
        };
        let ready = Login::Ready(CLAUDE.to_owned());
        // 答えが出れば、ファイルの有無より先
        assert_eq!(with(false, 0), ready);
        assert_eq!(with(true, 1), Login::SignedOut);
        // default を知らない前の版は、ファイルで見分ける
        assert_eq!(with(true, 2), ready);
        assert_eq!(with(false, 2), Login::SignedOut);
        let Login::Unknown(why) = with(true, 3) else {
            panic!("思わぬ終わり方は「確かめられない」");
        };
        assert!(why.contains("終了コード 3"), "{why}");
        assert!(!why.contains("秘密"), "出した文を写さない: {why}");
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
            assert_eq!(look(&f, None).unwrap().claude, want, "{lines}");
            assert_eq!(execs(&f).len(), 1, "claude-account が無ければ聞かない");
        }
    }

    #[test]
    fn looks_at_the_machine() {
        let f = machine(
            "claude=/home/u/.nix-profile/bin/claude\nclaude-account=/home/u/.nix-profile/bin/claude-account\n",
            (0, "", ""),
        );
        look(&f, Some("box-a")).unwrap();
        let calls = execs(&f);
        assert_eq!(calls.len(), 2, "{calls:?}");
        for c in &calls {
            assert!(c.windows(2).any(|p| p == ["--on", "box-a"]), "{c:?}");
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
            look(&f, None).unwrap()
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
    fn bare_claude_clears_the_account_env() {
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
            bare_claude("/bin/claude", false),
            [&["env"][..], &cleared, &["/bin/claude"]].concat()
        );
        assert_eq!(
            bare_claude(r"C:\bin\claude.exe", true),
            [
                &["pjp", "child", "env"][..],
                &cleared,
                &["--", r"C:\bin\claude.exe"]
            ]
            .concat()
        );
    }
}
