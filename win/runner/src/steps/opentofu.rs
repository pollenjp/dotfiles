//! opentofu (order 87): Windows の OpenTofu (`tofu.exe` v1.13.12) を固定版 + SHA-256 検証で揃える。
//!
//! - ホスト別 `main.tf` が存在するホスト（または `--steps opentofu` で明示指定された場合）に
//!   `win/opentofu/Install-OpenTofu.ps1` を呼び、`%LOCALAPPDATA%\Programs\opentofu\tofu.exe` とユーザー PATH を揃える。
//! - 未移行ホスト（ホスト別 `main.tf` 未配置）では何もダウンロードせず `Kind::Info` で待機表示し、
//!   既存の `dotfiles check` 終了コード 0 を壊さない。

use super::ps1::powershell_command;
use super::tofu::{TofuSource, resolve_source};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::process::{Exit, strip_ansi};
use crate::report::Kind;
use std::path::PathBuf;
use std::time::Duration;

/// OpenTofu 導入スクリプト (repo 相対)
pub const SCRIPT_REL: &str = "win/opentofu/Install-OpenTofu.ps1";

const CHECK_SECS: u64 = 120;
const INSTALL_SECS: u64 = 300;
const HEADER_NEEDLE: &str = "OpenTofu (GitHub の Release、";

pub struct OpenTofu {
    pub tofu_dir: Option<PathBuf>,
    pub explicit_selected: bool,
}

impl Step for OpenTofu {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "opentofu",
            order: 87,
            title: "OpenTofu (tofu.exe) を固定版・SHA-256 検証で揃える (main.tf 未配置ホストは待機)",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let src = resolve_source(ctx, self.tofu_dir.as_deref());
        if matches!(src, TofuSource::Missing { .. }) && !self.explicit_selected {
            ctx.say("ホスト別 main.tf 未配置のため OpenTofu 導入を待機しています (開始: dotfiles tofu init)");
            return vec![Outcome::new(
                Kind::Info,
                "ホスト別 main.tf 未配置のため OpenTofu 導入を待機中 (開始: dotfiles tofu init)",
            )];
        }
        vec![sync_binary(ctx, mode)]
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }
}

fn sync_binary(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let script = ctx.repo_path(SCRIPT_REL);
    if !script.is_file() {
        let why = format!("{} が見つからない", script.display());
        ctx.say(format!("!! {why}"));
        return Outcome::new(Kind::Failed, why);
    }
    let Some(shell) = ctx
        .sys
        .which("pwsh")
        .or_else(|| ctx.sys.which("powershell"))
    else {
        ctx.say("!! pwsh も powershell も PATH に見つからない");
        return Outcome::new(
            Kind::Failed,
            "PowerShell (pwsh / powershell) が見つからないため OpenTofu を確かめられない",
        );
    };

    let script_str = script.to_string_lossy().into_owned();
    let check_spec = powershell_command(
        shell.clone(),
        &script_str,
        " -Check",
        Duration::from_secs(CHECK_SECS),
    );
    let check_res = ctx.sys.run(&check_spec, &mut |line| {
        ctx.say(strip_ansi(line));
    });
    let check_lines: Vec<String> = check_res.output.iter().map(|l| strip_ansi(l)).collect();
    let has_header = check_lines.iter().any(|l| l.contains(HEADER_NEEDLE));

    match check_res.exit {
        Exit::Code(0) if has_header => Outcome::new(
            Kind::Ok,
            "Windows の OpenTofu は固定した版・PATH に揃っている",
        ),
        Exit::Code(3) if has_header => match mode {
            Mode::Check => Outcome::new(
                Kind::Missing,
                "Windows の OpenTofu が入っていない → apply で固定した版を入れる",
            ),
            Mode::DryRun { .. } => {
                ctx.say("[dry-run] Install-OpenTofu.ps1 -IfMissing で固定した版を入れる");
                Outcome::new(
                    Kind::Missing,
                    "[dry-run] Windows の OpenTofu を固定した版で入れる",
                )
            }
            Mode::Apply { .. } => {
                ctx.say("Windows に OpenTofu が入っていないので、固定した版を入れます (Install-OpenTofu.ps1 -IfMissing)。");
                let spec = powershell_command(
                    shell,
                    &script_str,
                    " -IfMissing",
                    Duration::from_secs(INSTALL_SECS),
                );
                let r = ctx.sys.run(&spec, &mut |line| ctx.say(strip_ansi(line)));
                match r.exit {
                    Exit::Code(0) => Outcome::new(
                        Kind::Ok,
                        "Windows に OpenTofu (固定した版) を入れ、ユーザー PATH に追加した",
                    )
                    .note("新しい端末から tofu が PATH で引ける"),
                    Exit::TimedOut => Outcome::new(
                        Kind::Failed,
                        format!("OpenTofu の導入が {INSTALL_SECS} 秒で返らなかった"),
                    )
                    .note("PowerShell で Install-OpenTofu -IfMissing を打ち直す"),
                    _ => Outcome::new(Kind::Failed, "OpenTofu の導入に失敗した")
                        .note("上の出力を確認し、PowerShell で Install-OpenTofu を打ち直す"),
                }
            }
        },
        Exit::Code(1) if has_header => {
            let busy = check_lines
                .iter()
                .any(|l| l.contains("tofu.exe プロセスが") && l.contains("動いている"));
            match mode {
                Mode::Check => {
                    let mut o = Outcome::new(
                        if busy { Kind::Manual } else { Kind::Fix },
                        "Windows の OpenTofu が固定した版・PATH と揃っていない → apply で揃える",
                    );
                    if busy {
                        o = o.note("実行中の tofu.exe を終えてから dotfiles apply --steps opentofu を流し直す");
                    }
                    o
                }
                Mode::DryRun { .. } => {
                    ctx.say("[dry-run] Install-OpenTofu.ps1 で固定した版に揃える");
                    Outcome::new(
                        Kind::Fix,
                        "[dry-run] Windows の OpenTofu を固定した版に揃える",
                    )
                }
                Mode::Apply { .. } => {
                    if busy {
                        return Outcome::new(
                            Kind::Manual,
                            "tofu.exe が起動中のため上書きしない (終了後に流し直す)",
                        );
                    }
                    let spec = powershell_command(
                        shell,
                        &script_str,
                        "",
                        Duration::from_secs(INSTALL_SECS),
                    );
                    let r = ctx.sys.run(&spec, &mut |line| ctx.say(strip_ansi(line)));
                    match r.exit {
                        Exit::Code(0) => Outcome::new(
                            Kind::Ok,
                            "Windows の OpenTofu を固定した版・ユーザー PATH に揃えた",
                        ),
                        Exit::TimedOut => Outcome::new(
                            Kind::Failed,
                            format!("OpenTofu の更新が {INSTALL_SECS} 秒で返らなかった"),
                        ),
                        _ => Outcome::new(Kind::Failed, "OpenTofu の更新に失敗した"),
                    }
                }
            }
        }
        Exit::TimedOut => Outcome::new(
            Kind::Failed,
            format!("Install-OpenTofu.ps1 -Check が {CHECK_SECS} 秒で返らなかった"),
        ),
        _ => Outcome::new(
            Kind::Failed,
            "Install-OpenTofu.ps1 -Check で OpenTofu の状態を確かめられなかった",
        )
        .note("PowerShell で Install-OpenTofu -Check を打って原因を確認する"),
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - main.tf 未配置のホストでは外部コマンドを打たず Kind::Info で待機する
    //! - main.tf 配置済み (または明示選択時) は Install-OpenTofu.ps1 -Check の終了コード 0/3/1 に応じた行を返す

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::process::RunResult;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn make_ctx<'a>(t: &TempDir, sys: &'a FakeSys, out: &'a mut Vec<u8>) -> Ctx<'a> {
        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        Ctx {
            repo: t.path().join("repo"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host,
            sys,
            out,
        }
    }

    #[test]
    fn waits_without_running_ps1_when_main_tf_absent() {
        let t = TempDir::new("opentofu-absent");
        let sys = FakeSys::new(|_| unreachable!("未移行ホストでは pwsh を呼ばない"));
        let mut out = Vec::new();
        let mut ctx = make_ctx(&t, &sys, &mut out);
        let res = OpenTofu {
            tofu_dir: None,
            explicit_selected: false,
        }
        .run(&mut ctx, Mode::Check);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].kind, Kind::Info);
    }

    #[test]
    fn checks_and_installs_when_tofu_dir_present() {
        let t = TempDir::new("opentofu-present");
        t.write("repo/win/opentofu/Install-OpenTofu.ps1", "# stub\n");
        t.write("tofu/main.tf", "# stub\n");
        let sys = FakeSys::new(|c| {
            let cmd = c.args_lossy().join(" ");
            if cmd.contains("-Check") {
                RunResult {
                    exit: Exit::Code(3),
                    output: vec![
                        "OpenTofu (GitHub の Release、C:\\tofu)".into(),
                        "⚠ 固定した版 : 1.13.12 → 入れる".into(),
                    ],
                }
            } else {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["揃った".into()],
                }
            }
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe");
        let mut out = Vec::new();
        let mut ctx = make_ctx(&t, &sys, &mut out);
        let step = OpenTofu {
            tofu_dir: Some(t.path().join("tofu")),
            explicit_selected: false,
        };
        assert_eq!(step.run(&mut ctx, Mode::Check)[0].kind, Kind::Missing);
        assert_eq!(
            step.run(&mut ctx, Mode::Apply { force: false })[0].kind,
            Kind::Ok
        );
    }

    #[test]
    fn reports_check_timeout_with_120_secs() {
        let t = TempDir::new("opentofu-timeout");
        t.write("repo/win/opentofu/Install-OpenTofu.ps1", "# stub\n");
        t.write("tofu/main.tf", "# stub\n");
        let sys = FakeSys::new(|c| {
            assert_eq!(c.timeout, Some(Duration::from_secs(120)));
            RunResult {
                exit: Exit::TimedOut,
                output: Vec::new(),
            }
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe");
        let mut out = Vec::new();
        let mut ctx = make_ctx(&t, &sys, &mut out);
        let step = OpenTofu {
            tofu_dir: Some(t.path().join("tofu")),
            explicit_selected: false,
        };
        let res = step.run(&mut ctx, Mode::Check);
        assert_eq!(res[0].kind, Kind::Failed);
        assert!(
            res[0].text.contains("120 秒"),
            "タイムアウト秒数 (120 秒) が含まれるはず: {}",
            res[0].text
        );
    }
}
