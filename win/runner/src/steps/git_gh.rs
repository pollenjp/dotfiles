//! git-gh (order 50): GitHub との通信だけを gh の資格情報 (HTTPS) に向けて git を呼ぶ `git-gh.exe` を
//! `%LOCALAPPDATA%\dotfiles\bin\git-gh.exe` に置き、置き場をユーザーの PATH に足す。あわせて
//! `%USERPROFILE%\.local\state\dotfiles\git-via-gh.json` を書き出す (`pjp-ghq-pull` と PowerShell の fetch 系略語が読む)。
//!
//! Linux の `nix/pkgs/git-gh` と `nix/home/modules/agents.nix` (`git-via-gh.json`) に当たる。
//! `git-gh.exe` はどの Windows ホストでも `git gh <コマンド>` で使えるよう `Gate::Always` とし、
//! `git-via-gh.json` の `enable` は `[agents] gitViaGh` の明示値、未指定時は道具 `windowsGh` の値を使う
//! (`minimum` で gh を使わない PC は `false`、`almost`・`all`・`windowsGh = true` の PC は `true`)。

use super::agy_files::{sync_exe, worse_kind};
use super::claude_accounts::{self, BIN_DIR_REL, PathState};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, generated, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::host::git_via_gh_json;
use crate::report::Kind;
use std::path::PathBuf;

/// 配置する `git-gh` の exe 名
pub const LAUNCHER_EXE: &str = "git-gh.exe";
/// 状態ファイルの置き先 (ホームからの相対。Linux の `home/modules/agents.nix` と同じ)
pub const STATE_REL: &str = ".local/state/dotfiles/git-via-gh.json";
/// PATH に足したときに添える案内
const NEW_TERMINAL: &str = "PATH は新しい端末から効く。新しい PowerShell で git gh を打つ";

/// runner が写す `git-gh.exe` (`%LOCALAPPDATA%\dotfiles\bin\git-gh.exe`)
pub fn launcher_exe(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, BIN_DIR_REL).join(LAUNCHER_EXE)
}

pub struct GitGh;

impl Step for GitGh {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "git-gh",
            order: 50,
            title: "git-gh.exe を %LOCALAPPDATA%\\dotfiles\\bin に置いて PATH に足し、git-via-gh.json を書く",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let exe_kind = sync_exe(ctx, mode, &launcher_exe(ctx), "git-gh ラッパー");
        let bin_dir = join_segments(&ctx.roots.local_app_data, BIN_DIR_REL);
        let (path_kind, path_note) = match claude_accounts::sync_user_path(ctx, mode, &bin_dir) {
            Ok(PathState::Listed) => (None, None),
            Ok(PathState::ToAdd) => (Some(Kind::Missing), None),
            Ok(PathState::Added) => (None, Some(NEW_TERMINAL.to_string())),
            Err(e) => {
                ctx.say(format!("!! {e}"));
                (Some(Kind::Failed), Some(e))
            }
        };
        let enabled = ctx.host.git_via_gh();
        let state_path = join_segments(&ctx.roots.user_profile, STATE_REL);
        let desired = git_via_gh_json(enabled);
        let state_outcome = generated::sync(
            ctx,
            mode,
            &state_path,
            desired.as_bytes(),
            "git-via-gh.json",
        );
        let state_kind = (state_outcome.kind != Kind::Ok).then_some(state_outcome.kind);
        let overall = worse_kind(worse_kind(exe_kind, path_kind), state_kind).unwrap_or(Kind::Ok);

        let text = match overall {
            Kind::Ok => match mode {
                Mode::Apply { .. } => {
                    format!("git-gh.exe と git-via-gh.json (enable={enabled}) を揃えた")
                }
                Mode::Check | Mode::DryRun { .. } => {
                    format!("git-gh.exe と git-via-gh.json (enable={enabled}) は揃っている")
                }
            },
            _ => {
                let mut parts = Vec::new();
                if let Some(k) = exe_kind {
                    parts.push(match k {
                        Kind::Missing => "git-gh.exe が無い",
                        Kind::Fix => "git-gh.exe が古い",
                        _ => "git-gh.exe の確認に失敗",
                    });
                }
                if let Some(k) = path_kind {
                    parts.push(match k {
                        Kind::Missing => "PATH に dotfiles\\bin が無い",
                        _ => "PATH の確認に失敗",
                    });
                }
                if state_kind.is_some() {
                    parts.push(state_outcome.text.as_str());
                }
                let prefix = if matches!(mode, Mode::DryRun { .. }) {
                    "[dry-run] "
                } else {
                    ""
                };
                format!("{prefix}{}", parts.join(" / "))
            }
        };
        let mut out = Outcome::new(overall, text);
        if let Some(note) = path_note {
            out.notes.push(note);
        }
        out.notes.extend(state_outcome.notes);
        vec![out]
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

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - gate はいつも on (order 50)
    //! - check / dry-run では何も書かず Missing を返し、apply で %LOCALAPPDATA%\dotfiles\bin\git-gh.exe と
    //!   %USERPROFILE%\.local\state\dotfiles\git-via-gh.json を置き、ユーザー PATH に dotfiles\bin を足す
    //! - 揃った後の check は Ok で apply_decision は Skip
    //! - ホスト設定 (minimum=false・windowsGh=true / all=true・[agents] gitViaGh 明示上書き) に応じて
    //!   git-via-gh.json の enable が切り替わり、差分は Fix として検知・更新される

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir, TrackedMutex};
    use std::path::Path;
    use std::sync::Arc;

    struct Env {
        t: TempDir,
        reg: Arc<TrackedMutex<String>>,
    }

    impl Env {
        fn new() -> Self {
            let t = TempDir::new("git-gh-step");
            t.write("exe/dotfiles-win.exe", "EXE1");
            Env {
                t,
                reg: Arc::new(TrackedMutex::new("C:\\Windows".to_string())),
            }
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn bin(&self) -> PathBuf {
            join_segments(&Roots::from_home(&self.home()).local_app_data, BIN_DIR_REL)
        }

        fn state_file(&self) -> PathBuf {
            join_segments(&self.home(), STATE_REL)
        }

        fn run(&self, host_text: &str, mode: Mode) -> Vec<Outcome> {
            let reg = self.reg.clone();
            let sys = FakeSys::new(move |c| {
                if let Some(new) = c.env_value("DOTFILES_USER_PATH_NEW") {
                    *reg.lock() = new;
                    return RunResult {
                        exit: Exit::Code(0),
                        output: Vec::new(),
                    };
                }
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![
                        "kind=ExpandString".to_string(),
                        format!("raw={}", reg.lock()),
                    ],
                }
            })
            .with_program("pwsh", "pwsh")
            .with_exe(&self.t.path().join("exe/dotfiles-win.exe"));
            let host = parse(host_text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: self.t.path().join("repo"),
                roots: Roots::from_home(&self.home()),
                state_dir: self.t.path().join("state"),
                host,
                sys: &sys,
                out: &mut out,
            };
            GitGh.run(&mut ctx, mode)
        }
    }

    #[test]
    fn info_is_order_50_always() {
        let info = GitGh.info();
        assert_eq!(
            (info.id, info.order, info.gate),
            ("git-gh", 50, Gate::Always)
        );
        assert!(info.ported);
    }

    #[test]
    fn deploys_exe_path_and_state_file() {
        let e = Env::new();
        let host = "[tools]\nwindowsGh = true\n";

        // check / dry-run は書かない
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let rows = e.run(host, mode);
            assert_eq!(rows[0].kind, Kind::Missing, "{mode:?} {rows:?}");
            assert!(!e.bin().join(LAUNCHER_EXE).exists());
            assert!(!e.state_file().exists());
        }

        // apply で配置＋PATH 追加＋git-via-gh.json 作成
        let rows = e.run(host, Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert!(
            rows[0].notes.iter().any(|n| n.contains("git gh")),
            "{rows:?}"
        );
        assert_eq!(std::fs::read(e.bin().join(LAUNCHER_EXE)).unwrap(), b"EXE1");
        assert_eq!(
            std::fs::read_to_string(e.state_file()).unwrap(),
            "{\"enable\":true}\n"
        );
        assert_eq!(*e.reg.lock(), format!("C:\\Windows;{}", e.bin().display()));

        // 2 回目の check は Ok
        let rows = e.run(host, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");

        // windowsGh=false (minimum) に戻すと Fix になり、apply で false に書き直す
        let rows = e.run("group = \"minimum\"\n", Mode::Check);
        assert_eq!(rows[0].kind, Kind::Fix, "{rows:?}");
        let rows = e.run("group = \"minimum\"\n", Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(
            std::fs::read_to_string(e.state_file()).unwrap(),
            "{\"enable\":false}\n"
        );

        // [agents] gitViaGh = true なら minimum でも true
        let rows = e.run("[agents]\ngitViaGh = true\n", Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(
            std::fs::read_to_string(e.state_file()).unwrap(),
            "{\"enable\":true}\n"
        );
    }
}
