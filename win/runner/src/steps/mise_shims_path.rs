//! mise-shims-path (order 98): mise の shims の置き場 (既定は `%LOCALAPPDATA%\mise\shims`) を、ユーザーの PATH の頭 (最初の要素) に置く。
//! Windows にしか無い手順で、mise を入れるのは ps1 の手順 mise (order 97。`Install-Mise.ps1`)。
//!
//! - mise は道具を入れると、shims の置き場に `<道具>.exe` (mise-shim.exe の写し。mise の windows_shim_mode の既定の exe) を作る。shim は PATH の
//!   mise に `mise x -- <道具>` を打たせ、今のディレクトリの mise.toml が決めた版の道具を起こす。`mise activate` の hook は対話のシェルの
//!   prompt で動くので、Claude Code の Bash tool (Git Bash) のような対話でないシェルには効かない。PATH の shims なら、pwsh・Git Bash・cmd・
//!   ほかのプログラムのどれからでも、mise.toml のあるディレクトリで mise の版を引ける
//! - 頭に置くのは、ユーザーの PATH にある WindowsApps (`%LOCALAPPDATA%\Microsoft\WindowsApps`。Microsoft Store の入口の `python.exe`・
//!   `python3.exe` を持つ) より前でないと、mise の python が引けないため。mise.toml に版の無いディレクトリでは、shim は PATH の後ろの同じ名前の
//!   コマンドを起こす (後ろにも無ければ「No version is set for shim」で止まる) ので、頭に置いてもほかの道具を隠さない。PC 全体の PATH は
//!   ユーザーの PATH より前に引かれるので、そこにある同じ名前のコマンド (PC 全体に入れた Node.js の node など) は shims より先に引かれる
//! - 置き場は mise と同じ決め方: 環境変数 `MISE_DATA_DIR`、無ければ `XDG_DATA_HOME` の下の `mise`、無ければ `%LOCALAPPDATA%\mise` の下の
//!   `shims` (runner の環境変数で決める。空の値は無いとみる)。置き場がまだ無くても足す (mise は初めて道具を入れたときに作る)
//! - 入っているかは `%VAR%` を展開し、大文字小文字・区切り・末尾の `\` を見ずに比べる (orca-cli-path と同じ)。頭に無ければ、apply は同じものを
//!   指す要素を全部抜いて、展開した絶対パスを頭に足す (ほかの要素の並びと書き方と、値の型は変えない)。書いたら読み直して確かめる
//! - 足しても、開いている端末と動いているプログラムには効かない (新しく開く端末から効く)。そう ※ で出す
//!
//! check と dry-run は読むだけ。

use super::ps1::find_powershell;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action, user_path};
use crate::context::{Ctx, join_segments};
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// 手順の名前
pub const ID: &str = "mise-shims-path";
/// 環境変数で data dir を決めないときの shims の置き場 (`%LOCALAPPDATA%` からの相対。`/` 区切り)
pub const DEFAULT_SHIMS_REL: &str = "mise/shims";
/// 足した・移した後の ※ の行
pub const NEW_TERMINAL_NOTE: &str = "PATH は新しく開く端末から効く。開いている端末 (herdr-app の中の端末・PowerShell) と、動いている herdr-app・Claude Code には効かないので、開き直してから mise.toml のあるディレクトリで python などを打つ";

/// mise の data dir (mise と同じ決め方: 環境変数 `MISE_DATA_DIR` → `XDG_DATA_HOME/mise` → `%LOCALAPPDATA%\mise`。空の値は無いとみる)
pub fn data_dir(ctx: &Ctx) -> PathBuf {
    let var = |name: &str| {
        ctx.sys
            .env(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var("MISE_DATA_DIR")
        .or_else(|| var("XDG_DATA_HOME").map(|d| d.join("mise")))
        .unwrap_or_else(|| join_segments(&ctx.roots.local_app_data, "mise"))
}

/// mise の shims の置き場 (mise と同じ決め方。モジュールの頭の説明)
pub fn shims_dir(ctx: &Ctx) -> PathBuf {
    data_dir(ctx).join("shims")
}

pub struct MiseShimsPath;

impl Step for MiseShimsPath {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 98,
            title: "mise の shims の置き場 (%LOCALAPPDATA%\\mise\\shims) をユーザーの PATH の頭に置く",
            gate: Gate::Always,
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
        &["mise"]
    }
}

/// ユーザーの PATH の中の置き場の様子。
enum Place {
    /// 頭にある
    Head,
    /// apply で頭に足す (check・dry-run)
    ToAdd,
    /// 頭でない所 (0 から数えた何番目か) にあり、apply で頭へ移す (check・dry-run)
    ToMove(usize),
    /// 頭に足した (apply)
    Added,
    /// 頭へ移した (apply。前は何番目か)
    Moved(usize),
}

/// 置き場をユーザーの PATH の頭に置く行。
fn path_row(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let dir = shims_dir(ctx);
    let shown = dir.display().to_string();
    let dry = |text: String| {
        if matches!(mode, Mode::DryRun { .. }) {
            format!("[dry-run] {text}")
        } else {
            text
        }
    };
    match place_at_head(ctx, mode, &dir) {
        Ok(Place::Head) => Outcome::new(
            Kind::Ok,
            format!("mise の shims の置き場はユーザーの PATH の頭にある ({shown})"),
        ),
        Ok(Place::ToAdd) => Outcome::new(
            Kind::Missing,
            dry(format!(
                "mise の shims の置き場がユーザーの PATH に無い → apply で頭に足す ({shown})"
            )),
        ),
        Ok(Place::ToMove(at)) => Outcome::new(
            Kind::Fix,
            dry(format!(
                "mise の shims の置き場がユーザーの PATH の頭に無い ({} 番目。前の要素の python.exe などが先に引かれる) → apply で頭へ移す ({shown})",
                at + 1
            )),
        ),
        Ok(Place::Added) => Outcome::new(
            Kind::Ok,
            format!("mise の shims の置き場をユーザーの PATH の頭に足した ({shown})"),
        )
        .note(NEW_TERMINAL_NOTE),
        Ok(Place::Moved(at)) => Outcome::new(
            Kind::Ok,
            format!(
                "mise の shims の置き場をユーザーの PATH の頭へ移した ({} 番目から。{shown})",
                at + 1
            ),
        )
        .note(NEW_TERMINAL_NOTE),
        Err(e) => {
            ctx.say(format!("!! {e}"));
            Outcome::new(Kind::Failed, format!("mise の shims の置き場: {e}"))
        }
    }
}

/// ユーザーの PATH を読み、置き場が頭に無ければ apply で頭に置く (同じものを指す要素は全部抜く)。書いたら読み直して確かめる。
fn place_at_head(ctx: &mut Ctx, mode: Mode, dir: &Path) -> Result<Place, String> {
    let Some(shell) = find_powershell(ctx) else {
        return Err(
            "PowerShell が見つからない (pwsh・powershell) ので、ユーザーの PATH を確かめられない"
                .to_string(),
        );
    };
    let cur = user_path::read(ctx.sys, &shell)?;
    let sys = ctx.sys;
    let env = |n: &str| sys.env(n);
    let shown = dir.display();
    let at = user_path::position(&cur.raw, dir, &env);
    if at == Some(0) {
        ctx.say(format!("ユーザーの PATH の頭にある: {shown}"));
        return Ok(Place::Head);
    }
    // することと、した後の言い方
    let (doing, done) = match at {
        None => ("頭に足す", "頭に足しました"),
        Some(_) => ("頭へ移す", "頭へ移しました"),
    };
    match mode {
        Mode::Check => {
            ctx.say(format!("ユーザーの PATH の{doing} (apply で): {shown}"));
            Ok(at.map_or(Place::ToAdd, Place::ToMove))
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] ユーザーの PATH の{doing}: {shown}"));
            Ok(at.map_or(Place::ToAdd, Place::ToMove))
        }
        Mode::Apply { .. } => {
            let new = user_path::with_entry_first(&cur.raw, dir, &env);
            user_path::write(ctx.sys, &shell, &cur.raw, &new)?;
            // PowerShell が 0 で終わっても、読み直して頭に無ければ置いたと言わない
            let after = user_path::read(ctx.sys, &shell)?;
            if user_path::position(&after.raw, dir, &env) != Some(0) {
                return Err(format!(
                    "ユーザーの PATH に書いたはずが、読み直すと {shown} が頭に無い (registry への書き込みが止められた、など)"
                ));
            }
            ctx.say(format!("ユーザーの PATH の{done}: {shown}"));
            Ok(at.map_or(Place::Added, Place::Moved))
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 手順 mise (mise を入れる) の後に、同じくいつも on で流れる
    //! - 置き場が無ければユーザーの PATH の頭に足す: check・dry-run は missing で書かず、apply は読んだ値の頭に足し (読んだ値と書く値を env で
    //!   渡す)、ok と「新しく開く端末から効く」の ※ を出す。足した後の apply は何も書かない
    //! - 頭でない所にあれば、check・dry-run は fix (何番目か) で書かず、apply は同じものを指す要素を全部抜いて頭へ移す
    //! - `%LOCALAPPDATA%` のままの要素・大文字小文字や末尾の区切りの違う要素が頭にあれば、入っているとみて書かない
    //! - 置き場は mise と同じく `MISE_DATA_DIR`・`XDG_DATA_HOME` を見る (空の値は無いとみる)
    //! - PATH を読めなければ failed で書かない。書いた後に読み直して頭に無ければ failed

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::TrackedMutex;
    use crate::testutil::{FakeSys, TempDir};
    use std::sync::Arc;

    const APPLY: Mode = Mode::Apply { force: false };
    const DRY_RUN: Mode = Mode::DryRun { force: false };

    struct World {
        t: TempDir,
    }

    impl World {
        fn new() -> Self {
            World {
                t: TempDir::new("mise-shims-path"),
            }
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn local(&self) -> PathBuf {
            self.home().join("AppData").join("Local")
        }

        /// 既定の置き場
        fn dir(&self) -> PathBuf {
            join_segments(&self.local(), DEFAULT_SHIMS_REL)
        }

        /// ユーザーの PATH (registry の生の値 `raw`) を持つ偽の PowerShell。`readable` が false なら読めない (1 で終わる)。`keeps` が false なら、
        /// 書いても値が変わらない (registry への書き込みが止められた)。`env` は足す環境変数
        fn sys_with(
            &self,
            raw: &str,
            readable: bool,
            keeps: bool,
            env: &[(&str, &str)],
        ) -> (FakeSys, Arc<TrackedMutex<String>>) {
            let reg = Arc::new(TrackedMutex::new(raw.to_string()));
            let r = reg.clone();
            let mut sys = FakeSys::new(move |c| {
                let done = |output: Vec<String>| RunResult {
                    exit: Exit::Code(0),
                    output,
                };
                if let Some(new) = c.env_value("DOTFILES_USER_PATH_NEW") {
                    assert_eq!(
                        c.env_value("DOTFILES_USER_PATH_OLD").unwrap(),
                        *r.lock(),
                        "読んだ値を渡す"
                    );
                    if keeps {
                        *r.lock() = new;
                    }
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
                        format!("raw={}", r.lock()),
                    ]);
                }
                panic!("知らないコマンド: {:?} {script}", c.program);
            })
            .with_program("pwsh", "pwsh")
            .with_env("LOCALAPPDATA", &self.local().to_string_lossy());
            for (name, value) in env {
                sys = sys.with_env(name, value);
            }
            (sys, reg)
        }

        fn sys(&self, raw: &str) -> (FakeSys, Arc<TrackedMutex<String>>) {
            self.sys_with(raw, true, true, &[])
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
                let mut rows = MiseShimsPath.run(&mut ctx, mode);
                assert_eq!(rows.len(), 1, "{rows:?}");
                rows.remove(0)
            };
            (o, String::from_utf8(out).unwrap())
        }
    }

    /// ユーザーの PATH を書いた回数
    fn writes(sys: &FakeSys) -> usize {
        sys.calls()
            .iter()
            .filter(|c| c.env_value("DOTFILES_USER_PATH_NEW").is_some())
            .count()
    }

    #[test]
    fn runs_after_the_mise_install_and_is_always_on() {
        let i = MiseShimsPath.info();
        assert_eq!(
            (i.id, i.order, i.gate),
            ("mise-shims-path", 98, Gate::Always)
        );
        assert!(i.ported);
        let install = crate::steps::ps1::SPECS
            .iter()
            .find(|s| s.id == "mise")
            .unwrap();
        assert!(install.order < i.order);
        assert_eq!(install.gate, i.gate);
    }

    #[test]
    fn adds_the_shims_dir_to_the_head_of_the_user_path() {
        let w = World::new();
        let dir = w.dir().to_string_lossy().into_owned();
        let (sys, reg) = w.sys("%LOCALAPPDATA%\\Microsoft\\WindowsApps;%USERPROFILE%\\bin;");
        let (o, _) = w.run(&sys, Mode::Check);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.text.contains("apply で頭に足す"), "{o:?}");
        let (o, _) = w.run(&sys, DRY_RUN);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.text.starts_with("[dry-run] "), "{o:?}");
        assert_eq!(writes(&sys), 0);
        let (o, out) = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(o.notes, vec![NEW_TERMINAL_NOTE.to_string()]);
        assert!(NEW_TERMINAL_NOTE.contains("新しく開く端末から効く"));
        assert_eq!(
            *reg.lock(),
            format!("{dir};%LOCALAPPDATA%\\Microsoft\\WindowsApps;%USERPROFILE%\\bin"),
            "値の型とほかの要素の書き方を変えずに頭へ足す"
        );
        assert!(
            out.contains(&format!("ユーザーの PATH の頭に足しました: {dir}")),
            "{out}"
        );
        // 足した後は頭にあるので書かない
        let (o, _) = w.run(&sys, APPLY);
        assert_eq!((o.kind, o.notes.len()), (Kind::Ok, 0), "{o:?}");
        assert_eq!(writes(&sys), 1);
    }

    #[test]
    fn moves_an_entry_behind_others_to_the_head() {
        let w = World::new();
        let dir = w.dir().to_string_lossy().into_owned();
        let raw = format!(
            "%LOCALAPPDATA%\\Microsoft\\WindowsApps;%LOCALAPPDATA%\\mise\\shims;C:\\y;{}\\",
            dir.to_uppercase()
        );
        let (sys, reg) = w.sys(&raw);
        let (o, _) = w.run(&sys, Mode::Check);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert!(o.text.contains("(2 番目。"), "{o:?}");
        assert!(o.text.contains("apply で頭へ移す"), "{o:?}");
        let (o, _) = w.run(&sys, DRY_RUN);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert!(o.text.starts_with("[dry-run] "), "{o:?}");
        assert_eq!(writes(&sys), 0);
        let (o, out) = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(o.text.contains("頭へ移した (2 番目から。"), "{o:?}");
        assert_eq!(o.notes, vec![NEW_TERMINAL_NOTE.to_string()]);
        assert!(
            out.contains(&format!("ユーザーの PATH の頭へ移しました: {dir}")),
            "{out}"
        );
        assert_eq!(
            *reg.lock(),
            format!("{dir};%LOCALAPPDATA%\\Microsoft\\WindowsApps;C:\\y"),
            "同じものを指す要素は全部抜き、ほかの要素の並びと書き方は変えない"
        );
    }

    #[test]
    fn an_entry_at_the_head_with_the_variable_or_another_case_counts() {
        let w = World::new();
        let upper = format!("{}\\", w.dir().to_string_lossy().to_uppercase());
        for raw in [
            "%LOCALAPPDATA%\\mise\\shims;C:\\x".to_string(),
            format!(" \"{upper}\" ;C:\\x"),
            format!(";;{upper};C:\\x"),
        ] {
            let (sys, _) = w.sys(&raw);
            for mode in [Mode::Check, DRY_RUN, APPLY] {
                let (o, _) = w.run(&sys, mode);
                assert_eq!(o.kind, Kind::Ok, "{raw} {mode:?} {o:?}");
                assert!(o.notes.is_empty(), "{o:?}");
            }
            assert_eq!(writes(&sys), 0, "{raw}");
        }
    }

    #[test]
    fn the_shims_dir_follows_the_mise_data_dir_variables() {
        let w = World::new();
        let data = w.t.path().join("data");
        let xdg = w.t.path().join("xdg");
        let data_s = data.to_string_lossy().into_owned();
        let xdg_s = xdg.to_string_lossy().into_owned();
        for (env, want) in [
            (vec![], w.dir()),
            (vec![("MISE_DATA_DIR", data_s.as_str())], data.join("shims")),
            (
                vec![("XDG_DATA_HOME", xdg_s.as_str())],
                xdg.join("mise").join("shims"),
            ),
            (
                vec![
                    ("MISE_DATA_DIR", data_s.as_str()),
                    ("XDG_DATA_HOME", xdg_s.as_str()),
                ],
                data.join("shims"),
            ),
            // 空の値は無いとみる
            (vec![("MISE_DATA_DIR", ""), ("XDG_DATA_HOME", "")], w.dir()),
        ] {
            let (sys, reg) = w.sys_with("C:\\x", true, true, &env);
            let (o, _) = w.run(&sys, APPLY);
            assert_eq!(o.kind, Kind::Ok, "{env:?} {o:?}");
            assert_eq!(
                *reg.lock(),
                format!("{};C:\\x", want.to_string_lossy()),
                "{env:?}"
            );
        }
    }

    #[test]
    fn an_unreadable_user_path_fails_without_writing() {
        let w = World::new();
        let (sys, _) = w.sys_with("C:\\x", false, true, &[]);
        for mode in [Mode::Check, APPLY] {
            let (o, _) = w.run(&sys, mode);
            assert_eq!(o.kind, Kind::Failed, "{mode:?} {o:?}");
            assert!(o.text.contains("ユーザーの PATH を読めない"), "{o:?}");
        }
        assert_eq!(writes(&sys), 0);
    }

    #[test]
    fn a_write_that_does_not_stick_fails() {
        let w = World::new();
        let (sys, _) = w.sys_with("C:\\x", true, false, &[]);
        let (o, _) = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(o.text.contains("読み直すと"), "{o:?}");
        assert_eq!(writes(&sys), 1);
    }
}
