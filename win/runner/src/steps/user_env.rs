//! ユーザー環境変数 (`[Environment]::…(…, 'User')`) を 1 つ確かめて書く。道具のテレメトリを切る変数 (手順 t3-code-settings の
//! `T3CODE_TELEMETRY_ENABLED`・手順 orca-settings の `ORCA_TELEMETRY_DISABLED`・`DO_NOT_TRACK`) が使う。
//!
//! `GetEnvironmentVariable(…, 'User')` で読み、違えば `SetEnvironmentVariable(…, 'User')` で書く (動いているプログラムに環境変数が変わった
//! ことを知らせる)。PowerShell で触る (runner は OS の API を外のコマンドで呼ぶ)。名前と値は env で渡し、script は ASCII だけにする
//! (`user_path` と同じ)。別の値が入っていれば上書きする。動いているプログラムには効かないので、書いたら開き直すよう出す。

use super::{Mode, Outcome};
use crate::context::Ctx;
use crate::process::{CommandSpec, Sys};
use crate::report::Kind;
use std::path::Path;
use std::time::Duration;

/// ユーザー環境変数 `DOTFILES_ENV_NAME` を読み、無ければ `none`、あれば `value=<値>` の 1 行を出す。誤りなら 1 で終わる
const READ_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; try { $v = [Environment]::GetEnvironmentVariable([string]$env:DOTFILES_ENV_NAME, 'User'); if ($null -eq $v) { Write-Output 'none' } else { Write-Output ('value=' + $v) } } catch { Write-Output ('error: ' + $_.Exception.Message); exit 1 }";

/// ユーザー環境変数 `DOTFILES_ENV_NAME` を `DOTFILES_ENV_VALUE` にする (動いているプログラムに知らせる)。誤りなら 1 で終わる
const WRITE_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; try { [Environment]::SetEnvironmentVariable([string]$env:DOTFILES_ENV_NAME, [string]$env:DOTFILES_ENV_VALUE, 'User'); exit 0 } catch { Write-Output ('error: ' + $_.Exception.Message); exit 1 }";

fn powershell(shell: &Path, script: &str) -> CommandSpec {
    CommandSpec::new(shell)
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-Command")
        .arg(script)
        .timeout(Duration::from_secs(60))
}

/// ユーザー環境変数を読む (無ければ None)。
pub fn read_user_env(sys: &dyn Sys, shell: &Path, name: &str) -> Result<Option<String>, String> {
    if let Some(cache) = sys.cache() {
        return cache.user_env(sys, shell, name);
    }
    let r = sys.run(
        &powershell(shell, READ_SCRIPT).env("DOTFILES_ENV_NAME", name),
        &mut |_| {},
    );
    if r.code() != Some(0) {
        return Err(format!(
            "ユーザー環境変数 {name} を読めない ({:?}): {}",
            r.exit,
            r.output.join(" / ")
        ));
    }
    if r.output.iter().any(|l| l == "none") {
        return Ok(None);
    }
    r.output
        .iter()
        .find_map(|l| l.strip_prefix("value=").map(|v| Some(v.to_string())))
        .ok_or_else(|| {
            format!(
                "ユーザー環境変数 {name} を読めない (none か value= の行が無い): {}",
                r.output.join(" / ")
            )
        })
}

/// ユーザー環境変数を書く。
pub fn write_user_env(sys: &dyn Sys, shell: &Path, name: &str, value: &str) -> Result<(), String> {
    let spec = powershell(shell, WRITE_SCRIPT)
        .env("DOTFILES_ENV_NAME", name)
        .env("DOTFILES_ENV_VALUE", value);
    let r = sys.run(&spec, &mut |_| {});
    if r.code() == Some(0) {
        Ok(())
    } else {
        Err(format!(
            "ユーザー環境変数 {name} を書けない ({:?}): {}",
            r.exit,
            r.output.join(" / ")
        ))
    }
}

/// 確かめて書く 1 つのユーザー環境変数。
#[derive(Clone, Copy, Debug)]
pub struct UserEnv {
    pub name: &'static str,
    pub value: &'static str,
    /// 締めの表の行に添える、何のための値か (「T3 Code のテレメトリを切る」)
    pub purpose: &'static str,
    /// 読むプログラムの名前 (書いた後に開き直すよう出す。「T3 Code」)
    pub app: &'static str,
}

/// apply で書いたか (締めの表の行と別に、書いた後の ※ を足すかを手順が決めるため)。
#[derive(Clone, Debug)]
pub struct EnvRow {
    pub outcome: Outcome,
    pub written: bool,
}

/// ユーザー環境変数を確かめ、apply なら書く。PowerShell が無ければ確かめられない (落ちた行)。
pub fn env_row(ctx: &mut Ctx, mode: Mode, env: &UserEnv) -> EnvRow {
    let row = |outcome| EnvRow {
        outcome,
        written: false,
    };
    let UserEnv {
        name,
        value,
        purpose,
        app,
    } = *env;
    let want = format!("{name}={value}");
    let Some(shell) = super::ps1::find_powershell(ctx) else {
        return row(Outcome::new(
            Kind::Failed,
            format!(
                "PowerShell が見つからない (pwsh・powershell) ので、ユーザー環境変数 {name} を確かめられない"
            ),
        ));
    };
    let cur = match read_user_env(ctx.sys, &shell, name) {
        Ok(v) => v,
        Err(e) => return row(Outcome::new(Kind::Failed, e)),
    };
    if cur.as_deref() == Some(value) {
        ctx.say(format!("登録済みです: ユーザー環境変数 {want}"));
        return row(Outcome::new(
            Kind::Ok,
            format!("ユーザー環境変数 {want} ({purpose}) は登録済み"),
        ));
    }
    let shown = match &cur {
        Some(v) => format!("今は {v}"),
        None => "無い".to_string(),
    };
    let kind = if cur.is_some() {
        Kind::Fix
    } else {
        Kind::Missing
    };
    match mode {
        Mode::Check => {
            ctx.say(format!(
                "ユーザー環境変数 {want} を書く (apply で。{shown})"
            ));
            row(Outcome::new(
                kind,
                format!("ユーザー環境変数 {name} が {value} でない ({shown}) → apply で書く"),
            ))
        }
        Mode::DryRun { .. } => {
            ctx.say(format!(
                "[dry-run] ユーザー環境変数 {want} を書く ({shown})"
            ));
            row(Outcome::new(
                kind,
                format!("[dry-run] ユーザー環境変数 {want} を書く"),
            ))
        }
        Mode::Apply { .. } => match write_user_env(ctx.sys, &shell, name, value) {
            Ok(()) => {
                ctx.say(format!("登録しました: ユーザー環境変数 {want}"));
                ctx.say(format!(
                    "動いている {app} には効かない。{app} を開き直す (タスクトレイからも終える)"
                ));
                EnvRow {
                    outcome: Outcome::new(
                        Kind::Ok,
                        format!("ユーザー環境変数 {want} を書いた ({app} を開き直すと効く)"),
                    ),
                    written: true,
                }
            }
            Err(e) => row(Outcome::new(Kind::Failed, e)),
        },
    }
}

#[cfg(test)]
pub(crate) mod tests {
    //! ## 確かめること
    //!
    //! - script は ASCII で、名前と値を env から読む
    //! - 偽の PowerShell の none・value= を読み、違えば apply で名前と値を env で渡して書く。check と dry-run は書かない。落ちたら誤り。
    //!   PowerShell が無ければ確かめられない
    //!
    //! 手順ごとの値 (名前・値・開き直す案内) は、手順 t3-code-settings・orca-settings の試験が確かめる。

    use super::*;
    use crate::host::Groups;
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};

    /// 偽の PowerShell: 読む script には、env の名前で `read` から引いた行 (無ければ `none`) を、書く script には 0 を返す
    pub(crate) fn pwsh(read: &'static [(&'static str, &'static str)]) -> FakeSys {
        FakeSys::new(move |c| {
            let script = c.args_lossy().last().cloned().unwrap_or_default();
            if script.contains("GetEnvironmentVariable") {
                let name = c.env_value("DOTFILES_ENV_NAME").unwrap_or_default();
                let line = read
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, l)| *l)
                    .unwrap_or("none");
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![line.to_string()],
                }
            } else {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![],
                }
            }
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe")
    }

    /// 書いた (名前, 値) の組 (打った順)
    pub(crate) fn writes(sys: &FakeSys) -> Vec<(String, String)> {
        sys.calls
            .borrow()
            .iter()
            .filter(|c| {
                c.args_lossy()
                    .last()
                    .is_some_and(|s| s.contains("SetEnvironmentVariable"))
            })
            .map(|c| {
                assert!(c.args_lossy().last().unwrap().contains("'User'"));
                (
                    c.env_value("DOTFILES_ENV_NAME").unwrap(),
                    c.env_value("DOTFILES_ENV_VALUE").unwrap(),
                )
            })
            .collect()
    }

    const ENV: UserEnv = UserEnv {
        name: "FOO_TELEMETRY",
        value: "0",
        purpose: "Foo のテレメトリを切る",
        app: "Foo",
    };

    fn run(sys: &FakeSys, mode: Mode) -> (EnvRow, String) {
        let t = TempDir::new("user-env");
        let mut out = Vec::new();
        let host =
            crate::host::parse("", Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let row = {
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host,
                sys,
                out: &mut out,
            };
            env_row(&mut ctx, mode, &ENV)
        };
        (row, String::from_utf8(out).unwrap())
    }

    #[test]
    fn scripts_are_ascii_and_take_names_from_env() {
        for s in [READ_SCRIPT, WRITE_SCRIPT] {
            assert!(s.is_ascii());
            assert!(s.contains("$env:DOTFILES_ENV_NAME"));
            assert!(s.contains("'User'"));
        }
        assert!(WRITE_SCRIPT.contains("$env:DOTFILES_ENV_VALUE"));
    }

    #[test]
    fn env_row_reads_and_writes_only_in_apply() {
        // 同じ値なら ok で書かない
        let sys = pwsh(&[("FOO_TELEMETRY", "value=0")]);
        let (r, _) = run(&sys, Mode::Apply { force: false });
        assert_eq!(r.outcome.kind, Kind::Ok);
        assert!(r.outcome.text.contains("Foo のテレメトリを切る"));
        assert!(!r.written);
        assert!(writes(&sys).is_empty());
        // 無ければ missing、違う値なら fix。check と dry-run は書かない
        let sys = pwsh(&[]);
        let (r, _) = run(&sys, Mode::Check);
        assert_eq!(r.outcome.kind, Kind::Missing);
        let sys = pwsh(&[("FOO_TELEMETRY", "value=1")]);
        let (r, _) = run(&sys, Mode::Check);
        assert_eq!(r.outcome.kind, Kind::Fix);
        assert!(r.outcome.text.contains("今は 1"), "{}", r.outcome.text);
        let (r, _) = run(&sys, Mode::DryRun { force: false });
        assert_eq!(r.outcome.kind, Kind::Fix);
        assert!(writes(&sys).is_empty());
        // apply は上書きし、開き直すよう出す
        let (r, out) = run(&sys, Mode::Apply { force: false });
        assert_eq!(r.outcome.kind, Kind::Ok);
        assert!(r.written);
        assert!(out.contains("Foo を開き直す"), "{out}");
        assert_eq!(
            writes(&sys),
            vec![("FOO_TELEMETRY".to_string(), "0".to_string())]
        );
    }

    #[test]
    fn env_row_fails_when_it_cannot_read_or_write() {
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::Code(1),
            output: vec!["error: boom".into()],
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe");
        let (r, _) = run(&sys, Mode::Check);
        assert_eq!(r.outcome.kind, Kind::Failed);
        assert!(r.outcome.text.contains("読めない"), "{}", r.outcome.text);
        // 読めたが書けない
        let sys = FakeSys::new(|c| {
            let script = c.args_lossy().last().cloned().unwrap_or_default();
            if script.contains("GetEnvironmentVariable") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["none".into()],
                }
            } else {
                RunResult {
                    exit: Exit::Code(1),
                    output: vec!["error: denied".into()],
                }
            }
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe");
        let (r, _) = run(&sys, Mode::Apply { force: false });
        assert_eq!(r.outcome.kind, Kind::Failed);
        assert!(r.outcome.text.contains("書けない"), "{}", r.outcome.text);
        assert!(!r.written);
        // PowerShell が無ければ確かめられない
        let sys = FakeSys::new(|_| unreachable!());
        let (r, _) = run(&sys, Mode::Check);
        assert_eq!(r.outcome.kind, Kind::Failed);
        assert!(r.outcome.text.contains("PowerShell が見つからない"));
    }
}
