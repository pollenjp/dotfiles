//! orca-settings (order 98): Windows の Orca (道具の switch `windowsOrca`) の、匿名の使用状況データの送信 (テレメトリ) を切るユーザー環境変数
//! `ORCA_TELEMETRY_DISABLED=1` と `DO_NOT_TRACK=1` を合わせる。Windows にしか無い手順で、Orca を入れるのは手順 orca (order 97。`Install-Orca.ps1`)。
//! 決めたことは dotfiles-private の docs/adr/154_win_orca_telemetry_env_*。
//!
//! Orca の Settings →「プライバシーとテレメトリ」→「匿名の使用状況データを共有する」の値は Orca の SQLite
//! (`%APPDATA%\orca\profiles\local-default\profile-state.db` の `telemetry.optedIn`) にあり、ファイルで書く形ではない。Orca (1.4.286 の main の
//! `chat-ui-launch-tip-cohort-*.js` で確かめた) は、環境変数 `DO_NOT_TRACK` か `ORCA_TELEMETRY_DISABLED` の値が (前後の空白を除き小文字にして)
//! `1` か `true` なら、画面の値より先に送信を止める。`1`・`true` 以外の値は警告して無いものとみなす。
//!
//! - 2 つとも置く (ユーザーの選択)。`DO_NOT_TRACK` は Orca のほかの道具も読む汎用の変数なので、ほかの道具の送信も止まりうる
//! - 読み書きと、別の値が入っているときの扱い (上書きする) は手順 t3-code-settings の環境変数と同じ (`user_env`)
//! - ユーザー環境変数は、起こし直したプロセスから見える。書いたら、Orca を終えて (タスクトレイからも) 起こし直すよう ※ で出す
//! - 手元の診断ファイルを止める `ORCA_DIAGNOSTICS_DISABLED` は触らない
//!
//! check と dry-run は読むだけ。

use super::user_env::{UserEnv, env_row};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;

/// 手順の名前
pub const ID: &str = "orca-settings";

/// テレメトリを切るユーザー環境変数 (書く順)
pub const ENVS: [UserEnv; 2] = [
    UserEnv {
        name: "ORCA_TELEMETRY_DISABLED",
        value: "1",
        purpose: "Orca のテレメトリを切る",
        app: "Orca",
    },
    UserEnv {
        name: "DO_NOT_TRACK",
        value: "1",
        purpose: "Orca のテレメトリを切る。ほかの道具の送信も止まりうる",
        app: "Orca",
    },
];

/// 書いた後の ※ の行 (起こし直すのは人が画面でする)
pub const RESTART_NOTE: &str = "[段 2: 画面] 動いている Orca には効かない。Orca を終えて (タスクトレイ (通知領域) のアイコンからも終える) 起こし直すと効く";

pub struct OrcaSettings;

impl Step for OrcaSettings {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 98,
            title: "Orca の匿名の使用状況データの送信を切るユーザー環境変数 (ORCA_TELEMETRY_DISABLED・DO_NOT_TRACK) を合わせる",
            gate: Gate::Tool("windowsOrca"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        ENVS.iter()
            .map(|env| {
                let row = env_row(ctx, mode, env);
                if row.written {
                    row.outcome.note(RESTART_NOTE)
                } else {
                    row.outcome
                }
            })
            .collect()
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["orca"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 手順 orca の後に、同じ道具の switch で流れる
    //! - 2 つの変数を偽の PowerShell で読み、違えば (別の値でも) apply で名前と値を env で渡して書く。check と dry-run は書かない。書いた行に
    //!   起こし直す ※ を添える。落ちたら誤り

    use super::*;
    use crate::host::Groups;
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::report::Kind;
    use crate::steps::user_env::tests::{pwsh, writes};
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    const ON: &str = "[tools]\nwindowsOrca = true\n";

    fn run_step(sys: &FakeSys, mode: Mode) -> (Vec<Outcome>, String) {
        let t = TempDir::new("orca-settings");
        let mut out = Vec::new();
        let host =
            crate::host::parse(ON, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let outcomes = {
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host,
                sys,
                out: &mut out,
            };
            OrcaSettings.run(&mut ctx, mode)
        };
        (outcomes, String::from_utf8(out).unwrap())
    }

    #[test]
    fn info_runs_after_the_orca_install() {
        let i = OrcaSettings.info();
        assert_eq!(i.id, "orca-settings");
        assert_eq!(i.order, 98);
        assert_eq!(i.gate, Gate::Tool("windowsOrca"));
        assert!(i.ported);
        let install = crate::steps::ps1::SPECS
            .iter()
            .find(|s| s.id == "orca")
            .unwrap();
        assert!(install.order < i.order);
        assert_eq!(install.gate, i.gate);
    }

    #[test]
    fn telemetry_env_is_read_and_written_with_env_values() {
        // 揃っていれば ok で書かない
        let sys = pwsh(&[
            ("ORCA_TELEMETRY_DISABLED", "value=1"),
            ("DO_NOT_TRACK", "value=1"),
        ]);
        let (o, _) = run_step(&sys, Mode::Apply { force: false });
        assert_eq!(
            o.iter().map(|o| o.kind).collect::<Vec<_>>(),
            vec![Kind::Ok, Kind::Ok]
        );
        assert!(o.iter().all(|o| o.notes.is_empty()));
        assert!(writes(&sys).is_empty());
        // 無ければ missing、別の値 (Orca が認めない値も、true も) なら fix。check と dry-run は書かない
        let sys = pwsh(&[("DO_NOT_TRACK", "value=true")]);
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let (o, _) = run_step(&sys, mode);
            assert_eq!(o[0].kind, Kind::Missing);
            assert_eq!(o[1].kind, Kind::Fix);
            assert!(
                o[0].text.contains("ORCA_TELEMETRY_DISABLED"),
                "{}",
                o[0].text
            );
            assert!(o[1].text.contains("DO_NOT_TRACK"), "{}", o[1].text);
        }
        assert!(writes(&sys).is_empty());
        // apply は名前と値を env で渡して書き (上書きする)、起こし直す ※ を添える
        let (o, out) = run_step(&sys, Mode::Apply { force: false });
        assert_eq!(
            o.iter().map(|o| o.kind).collect::<Vec<_>>(),
            vec![Kind::Ok, Kind::Ok]
        );
        assert!(o.iter().all(|o| o.notes == vec![RESTART_NOTE.to_string()]));
        assert!(out.contains("Orca を開き直す"), "{out}");
        assert_eq!(
            writes(&sys),
            vec![
                ("ORCA_TELEMETRY_DISABLED".to_string(), "1".to_string()),
                ("DO_NOT_TRACK".to_string(), "1".to_string()),
            ]
        );
        // 片方だけ違えば、その行だけ書いて ※ を添える
        let sys = pwsh(&[("ORCA_TELEMETRY_DISABLED", "value=1")]);
        let (o, _) = run_step(&sys, Mode::Apply { force: false });
        assert!(o[0].notes.is_empty());
        assert_eq!(o[1].notes, vec![RESTART_NOTE.to_string()]);
        assert_eq!(
            writes(&sys),
            vec![("DO_NOT_TRACK".to_string(), "1".to_string())]
        );
        // 読めなければ誤り
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::Code(1),
            output: vec!["error: boom".into()],
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe");
        let (o, _) = run_step(&sys, Mode::Check);
        assert!(o.iter().all(|o| o.kind == Kind::Failed));
        assert!(o[0].text.contains("読めない"), "{}", o[0].text);
    }
}
