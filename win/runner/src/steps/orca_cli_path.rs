//! orca-cli-path (order 98): Windows の Orca (道具の switch `windowsOrca`) の CLI (`orca.exe`) の置き場
//! `%LOCALAPPDATA%\Programs\orca\resources\bin` を、ユーザーの PATH の末尾に足す (入っていれば何もしない)。Windows にしか無い手順で、Orca を
//! 入れるのは手順 orca (order 97。`Install-Orca.ps1`)。
//!
//! - Orca は CLI を同梱の `resources\bin` (`orca.exe` と、それを呼ぶ薄い包みの `orca.cmd`) に置き、PATH の頭に足すのは Orca の中の端末だけ
//!   (installer も手順 orca もユーザーの PATH を触らない)。足すと、Orca の外の端末 (herdr-app の中の端末・PowerShell) でも `orca` と打てる
//!   (拡張子の無い `orca` は PATHEXT の順で `orca.exe` に当たる)
//! - 足し方は launcher の置き場と同じ `sync_user_path` (`claude_accounts`): 展開した絶対パスを、値の型と、ほかの要素の `%VAR%` の書き方を
//!   変えずに末尾へ足し、読み直して確かめる。入っているかは `%VAR%` を展開し、大文字小文字・区切り・末尾の `\` を見ずに比べる
//!   (`%LOCALAPPDATA%\Programs\orca\resources\bin` と書いた要素も入っているとみる)。Orca の画面の「CLI を入れる」も、同じ置き場を同じ形で
//!   足して同じく比べる (Orca 1.4.307 の `cli-path-registration.ts`) ので、どちらが先に足しても二重にならない
//! - 置き場は winget の StablyAI.Orca (NSIS の per-user の installer を `--silent` で流す) の既定の場所。`orca.exe` が無ければ足さない
//!   (既定の場所の外に入れた Orca は見ない)
//! - 足しても、開いている端末と動いているプログラムには効かない (新しく開く端末から効く)。そう ※ で出す
//!
//! check と dry-run は読むだけ。dotfiles-private の docs/superpowers/specs/2026-12-12-orca-cli-path-and-hub-register-design.md。

use super::claude_accounts::{PathState, sync_user_path};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::report::Kind;
use std::path::PathBuf;

/// 手順の名前
pub const ID: &str = "orca-cli-path";
/// Orca の CLI の置き場 (`%LOCALAPPDATA%` からの相対。`/` 区切り)
pub const CLI_DIR_REL: &str = "Programs/orca/resources/bin";
/// Orca の CLI (同じ置き場の `orca.cmd` は cmd を通して引数を渡すので、runner は打たない)
pub const CLI_EXE: &str = "orca.exe";
/// 足した後の ※ の行
pub const NEW_TERMINAL_NOTE: &str = "PATH は新しく開く端末から効く。開いている端末 (herdr-app の中の端末・PowerShell) と、動いている herdr-app・Claude Code には効かないので、開き直してから orca を打つ (Orca の中の端末は、前から Orca が PATH の頭に置いている)";

/// Orca の CLI の置き場
pub fn cli_dir(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, CLI_DIR_REL)
}

pub struct OrcaCliPath;

impl Step for OrcaCliPath {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 98,
            title: "Orca の CLI (orca.exe) の置き場 %LOCALAPPDATA%\\Programs\\orca\\resources\\bin をユーザーの PATH に足す",
            gate: Gate::Tool("windowsOrca"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        vec![path_row(ctx, mode)]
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

/// 置き場をユーザーの PATH に足す行 (`orca.exe` が無ければ PATH を読まない)。
fn path_row(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let dir = cli_dir(ctx);
    let exe = dir.join(CLI_EXE);
    let shown = dir.display().to_string();
    if !exe.is_file() {
        let exe = exe.display();
        return match mode {
            Mode::Apply { .. } => Outcome::new(
                Kind::Failed,
                format!(
                    "Orca の CLI が無い ({exe}) → 手順 orca が Orca を入れていない。上の orca の行を見る (既定の置き場の外に入れた Orca は見ない)"
                ),
            ),
            Mode::Check => Outcome::new(
                Kind::Missing,
                format!(
                    "Orca の CLI が無い ({exe}) → apply で手順 orca が Orca を入れた後に、置き場をユーザーの PATH に足す"
                ),
            ),
            Mode::DryRun { .. } => Outcome::new(
                Kind::Missing,
                format!(
                    "[dry-run] Orca の CLI が無い ({exe}) → 手順 orca が Orca を入れた後に、置き場をユーザーの PATH に足す"
                ),
            ),
        };
    }
    match sync_user_path(ctx, mode, &dir) {
        Ok(PathState::Listed) => Outcome::new(
            Kind::Ok,
            format!("Orca の CLI の置き場はユーザーの PATH に入っている ({shown})"),
        ),
        Ok(PathState::ToAdd) => {
            let text = format!(
                "Orca の CLI の置き場がユーザーの PATH に無い → apply で末尾に足す ({shown})"
            );
            Outcome::new(
                Kind::Missing,
                if matches!(mode, Mode::DryRun { .. }) {
                    format!("[dry-run] {text}")
                } else {
                    text
                },
            )
        }
        Ok(PathState::Added) => Outcome::new(
            Kind::Ok,
            format!("Orca の CLI の置き場をユーザーの PATH の末尾に足した ({shown})"),
        )
        .note(NEW_TERMINAL_NOTE),
        Err(e) => {
            ctx.say(format!("!! {e}"));
            Outcome::new(Kind::Failed, format!("Orca の CLI の置き場: {e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 手順 orca (Orca を入れる) の後に、同じ道具の switch で流れる
    //! - `orca.exe` があれば、置き場をユーザーの PATH の末尾に足す: 無ければ check・dry-run は missing で書かず、apply は読んだ値の末尾に足し
    //!   (読んだ値と書く値を env で渡す)、ok と「新しく開く端末から効く」の ※ を出す。足した後の apply は何も書かない
    //! - `%LOCALAPPDATA%` のままの要素・大文字小文字や末尾の区切りの違う要素も入っているとみて、書かない
    //! - `orca.exe` が無ければ PATH を読みも書きもしない (check・dry-run は missing、apply は failed で手順 orca の行を見るよう出す)
    //! - PATH を読めなければ failed で書かない

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    const APPLY: Mode = Mode::Apply { force: false };
    const DRY_RUN: Mode = Mode::DryRun { force: false };

    struct World {
        t: TempDir,
    }

    impl World {
        fn new() -> Self {
            World {
                t: TempDir::new("orca-cli-path"),
            }
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn local(&self) -> PathBuf {
            self.home().join("AppData").join("Local")
        }

        fn dir(&self) -> PathBuf {
            join_segments(&self.local(), CLI_DIR_REL)
        }

        /// Orca を入れた後 (置き場に orca.exe がある)
        fn installed(self) -> Self {
            std::fs::create_dir_all(self.dir()).unwrap();
            std::fs::write(self.dir().join(CLI_EXE), "orca").unwrap();
            self
        }

        /// ユーザーの PATH (registry の生の値 `raw`) を持つ偽の PowerShell。`readable` が false なら読めない (1 で終わる)
        fn sys(&self, raw: &str, readable: bool) -> (FakeSys, Rc<RefCell<String>>) {
            let reg = Rc::new(RefCell::new(raw.to_string()));
            let r = reg.clone();
            let sys = FakeSys::new(move |c| {
                let done = |output: Vec<String>| RunResult {
                    exit: Exit::Code(0),
                    output,
                };
                if let Some(new) = c.env_value("DOTFILES_USER_PATH_NEW") {
                    assert_eq!(
                        c.env_value("DOTFILES_USER_PATH_OLD").unwrap(),
                        *r.borrow(),
                        "読んだ値を渡す"
                    );
                    *r.borrow_mut() = new;
                    return done(Vec::new());
                }
                let script = c.args_lossy().pop().unwrap_or_default();
                if script.contains("DoNotExpandEnvironmentNames") {
                    if !readable {
                        return RunResult {
                            exit: Exit::Code(1),
                            output: vec!["error: boom".to_string()],
                        };
                    }
                    return done(vec![
                        "kind=ExpandString".to_string(),
                        format!("raw={}", r.borrow()),
                    ]);
                }
                panic!("知らないコマンド: {:?} {script}", c.program);
            })
            .with_program("pwsh", "pwsh")
            .with_env("LOCALAPPDATA", &self.local().to_string_lossy());
            (sys, reg)
        }

        fn run(&self, sys: &FakeSys, mode: Mode) -> (Outcome, String) {
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("dotfiles"),
                    roots: Roots::from_home(&self.home()),
                    state_dir: self.t.path().join("state"),
                    host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                    sys,
                    out: &mut out,
                };
                let mut rows = OrcaCliPath.run(&mut ctx, mode);
                assert_eq!(rows.len(), 1, "{rows:?}");
                rows.remove(0)
            };
            (o, String::from_utf8(out).unwrap())
        }
    }

    /// ユーザーの PATH を書いた回数
    fn writes(sys: &FakeSys) -> usize {
        sys.calls
            .borrow()
            .iter()
            .filter(|c| c.env_value("DOTFILES_USER_PATH_NEW").is_some())
            .count()
    }

    #[test]
    fn runs_after_the_orca_install_with_the_same_switch() {
        let i = OrcaCliPath.info();
        assert_eq!(
            (i.id, i.order, i.gate),
            ("orca-cli-path", 98, Gate::Tool("windowsOrca"))
        );
        assert!(i.ported);
        let install = crate::steps::ps1::SPECS
            .iter()
            .find(|s| s.id == "orca")
            .unwrap();
        assert!(install.order < i.order);
        assert_eq!(install.gate, i.gate);
    }

    #[test]
    fn adds_the_cli_dir_to_the_end_of_the_user_path() {
        let w = World::new().installed();
        let dir = w.dir().to_string_lossy().into_owned();
        let (sys, reg) = w.sys("C:\\Windows;%USERPROFILE%\\bin;", true);
        let (o, _) = w.run(&sys, Mode::Check);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.text.contains("apply で末尾に足す"), "{o:?}");
        let (o, _) = w.run(&sys, DRY_RUN);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.text.starts_with("[dry-run] "), "{o:?}");
        assert_eq!(writes(&sys), 0);
        let (o, out) = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(o.notes, vec![NEW_TERMINAL_NOTE.to_string()]);
        assert!(NEW_TERMINAL_NOTE.contains("新しく開く端末から効く"));
        assert_eq!(
            *reg.borrow(),
            format!("C:\\Windows;%USERPROFILE%\\bin;{dir}"),
            "値の型とほかの要素の書き方を変えずに末尾へ足す"
        );
        assert!(
            out.contains(&format!("ユーザーの PATH の末尾に足しました: {dir}")),
            "{out}"
        );
        // 足した後は入っているので書かない
        let (o, _) = w.run(&sys, APPLY);
        assert_eq!((o.kind, o.notes.len()), (Kind::Ok, 0), "{o:?}");
        assert_eq!(writes(&sys), 1);
    }

    #[test]
    fn an_entry_with_the_variable_or_another_case_counts() {
        let w = World::new().installed();
        let upper = format!("{}\\", w.dir().to_string_lossy().to_uppercase());
        for raw in [
            "C:\\x;%LOCALAPPDATA%\\Programs\\orca\\resources\\bin".to_string(),
            format!("{upper};C:\\x"),
        ] {
            let (sys, _) = w.sys(&raw, true);
            for mode in [Mode::Check, DRY_RUN, APPLY] {
                let (o, _) = w.run(&sys, mode);
                assert_eq!(o.kind, Kind::Ok, "{raw} {mode:?} {o:?}");
                assert!(o.notes.is_empty(), "{o:?}");
            }
            assert_eq!(writes(&sys), 0, "{raw}");
        }
    }

    #[test]
    fn a_missing_cli_is_not_added() {
        let w = World::new();
        let (sys, _) = w.sys("C:\\x", true);
        let (o, _) = w.run(&sys, Mode::Check);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.text.contains("手順 orca が Orca を入れた後"), "{o:?}");
        let (o, _) = w.run(&sys, DRY_RUN);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.text.starts_with("[dry-run] "), "{o:?}");
        let (o, _) = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(o.text.contains("上の orca の行を見る"), "{o:?}");
        assert!(
            sys.calls.borrow().is_empty(),
            "PATH を読みも書きもしない: {:?}",
            sys.call_args()
        );
    }

    #[test]
    fn an_unreadable_user_path_fails_without_writing() {
        let w = World::new().installed();
        let (sys, _) = w.sys("C:\\x", false);
        for mode in [Mode::Check, APPLY] {
            let (o, _) = w.run(&sys, mode);
            assert_eq!(o.kind, Kind::Failed, "{mode:?} {o:?}");
            assert!(o.text.contains("ユーザーの PATH を読めない"), "{o:?}");
        }
        assert_eq!(writes(&sys), 0);
    }
}
