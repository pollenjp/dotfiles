//! t3-hub (order 98): T3 Code のハブ `~/t3-hub` (`C:\Users\<名前>\t3-hub`) を、公開のハブの道具 `pjp-hub.exe init --dir <ハブ> --flavor t3`
//! で作る (作り済みなら雛形との差だけ直す)。Windows にしか無い手順。決め方は herdr-app と hc のハブを作る手順 hc-hub と同じ
//! ([`super::hc_hub`] の頭と [`run_hub`]) で、違うのはハブの場所と、`--flavor`・`--dir` を渡すことだけ。
//!
//! - gate は windowsT3Code と herdrHub の両方: T3 Code のハブの skill `pjp-t3-hub` は土台の `pjp-hc-hub` を読み替えて使い、`pjp-hc-hub` は
//!   herdrHub のホストにだけ配る。`pjp-hub.exe` を置く手順 pjp-tools (54) も herdrHub で on になる (Orca のハブの手順 orca-hub と同じ)
//! - 順は 98: pjp-tools (54)・雛形の重ねのファイルのある足し分の skill を張る claude-skills (50)・T3 Code を入れる t3-code (97) の後
//! - T3 Code にハブをプロジェクトとして足すのはしない (人が T3 Code の画面で足す)。ハブが無かったとき (check・dry-run は作る前、apply は
//!   作った後) に、足すよう ※ で出す
//!
//! dotfiles-private の docs/superpowers/specs/2026-12-16-t3-hub-split-design.md。

use super::hc_hub::{HubSpec, run_hub};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::report::Kind;
use std::path::Path;

// dotfiles-ref.LINT.IfChange(t3-flavor)
/// `pjp-hub.exe` に渡すハブの種類 (`--flavor`)
const FLAVOR: &str = "t3";
/// T3 Code のハブ (`%USERPROFILE%` の下の名前。`pjp-hub.exe init --flavor t3` の既定と同じ)
const DIR_NAME: &str = "t3-hub";
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/flavor.rs:t3-flavor)

/// ハブが無かったときに、T3 Code にハブを足す ※ の行 (人が T3 Code の画面でする。runner は足さない)
pub fn add_project_note(hub: &Path) -> String {
    format!(
        "[段 2: 画面] T3 Code に T3 Code のハブを足す (一度だけ): T3 Code の画面で {} をプロジェクトとして足し、T3 Code の会話はそこで worktree のスレッドを作って始める (~/h は herdr-app と hc のハブ)。runner は足さない",
        hub.display()
    )
}

const T3: HubSpec = HubSpec {
    dir_name: DIR_NAME,
    flavor: Some(FLAVOR),
    label: "T3 Code のハブ",
};

pub struct T3Hub;

impl Step for T3Hub {
    fn info(&self) -> StepInfo {
        StepInfo {
            // dotfiles-ref.LINT.IfChange(t3-step)
            id: "t3-hub",
            // dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/hello.rs:t3-step)
            order: 98,
            title: "T3 Code のハブ ~/t3-hub を公開の pjp-hub.exe init --flavor t3 で作る (作り済みなら雛形との差だけ直す)",
            gate: Gate::AllTools(&["windowsT3Code", "herdrHub"]),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let hub = ctx.roots.user_profile.join(DIR_NAME);
        // 無かったか (git の repo でない) は、pjp-hub.exe を打つ前に見る (apply は打った後にはある)
        let fresh = !hub.join(".git").exists();
        let mut rows = run_hub(ctx, mode, &T3);
        if fresh
            && let Some(first) = rows.first_mut()
            && matches!(first.kind, Kind::Ok | Kind::Missing)
        {
            first.notes.push(add_project_note(&hub));
        }
        rows
    }

    /// 2 フェーズ apply: hc-hub と同じ決め方 (`run_hub`) なので、同じく check が ok・manual (雛形どおり・init が止まる・重ねの無い
    /// agent-skills-private) なら apply も書かない。--force は読まない
    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }

    /// `pjp-hub.exe` を置く pjp-tools と、雛形の重ねのファイルのある足し分の skill を張る claude-skills が変えたら、ハブの差も変わりうる
    /// (hc-hub と同じ。T3 Code を入れる t3-code はハブの差に関わらない)
    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["claude-skills", "pjp-tools"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 打つのは手順 pjp-tools が置いた公開の `pjp-hub.exe` の `check`・`init` で、どちらにも `--dir %USERPROFILE%\t3-hub --flavor t3` を渡す
    //! - ハブが無い → check・dry-run は missing、apply は init で作って ok。どれも T3 Code にハブを足す ※ を添える。作り済みで差だけ・
    //!   雛形どおりなら ※ は添えない
    //! - init が止まる差 (ほかの種類のハブなど) → manual で init を打たない
    //! - gate は windowsT3Code と herdrHub の両方。順は pjp-tools・claude-skills・t3-code の後

    use super::*;
    use crate::host::{Groups, HostValues, parse};
    use crate::manifest::Roots;
    use crate::process::{CommandSpec, Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};
    use std::path::PathBuf;

    const APPLY: Mode = Mode::Apply { force: false };

    struct World {
        t: TempDir,
    }

    impl World {
        /// pjp-tools が pjp-hub.exe を置いた後
        fn new() -> Self {
            let t = TempDir::new("t3-hub");
            std::fs::create_dir_all(t.path().join("g").join("dotfiles")).unwrap();
            let w = World { t };
            std::fs::create_dir_all(w.hub_exe().parent().unwrap()).unwrap();
            std::fs::write(w.hub_exe(), "pjp-hub").unwrap();
            w
        }

        fn hub_exe(&self) -> PathBuf {
            self.t
                .path()
                .join("home")
                .join("AppData")
                .join("Local")
                .join("dotfiles")
                .join("bin")
                .join(format!("pjp-hub{}", std::env::consts::EXE_SUFFIX))
        }

        fn hub(&self) -> PathBuf {
            self.t.path().join("home").join("t3-hub")
        }

        /// 作り済みのハブ (git の repo)
        fn made(&self) {
            std::fs::create_dir_all(self.hub().join(".git")).unwrap();
        }

        /// `pjp-hub.exe check` と `init` の答え。どちらも `--dir <T3 Code のハブ> --flavor t3` を渡されたときだけ答える
        fn sys(&self, check: (i32, Vec<&str>), init: (i32, Vec<&str>)) -> FakeSys {
            let lines = |v: Vec<&str>| -> Vec<String> { v.iter().map(|s| s.to_string()).collect() };
            let (check_code, check_lines) = (check.0, lines(check.1));
            let (init_code, init_lines) = (init.0, lines(init.1));
            let exe = self.hub_exe();
            let hub = self.hub().to_string_lossy().into_owned();
            FakeSys::new(move |c: &CommandSpec| {
                assert_eq!(c.program, exe, "公開の pjp-hub.exe を絶対パスで打つ");
                let args = c.args_lossy();
                assert_eq!(
                    args[1..],
                    ["--dir", hub.as_str(), "--flavor", "t3"],
                    "{args:?}"
                );
                match args[0].as_str() {
                    "check" => RunResult {
                        exit: Exit::Code(check_code),
                        output: check_lines.clone(),
                    },
                    "init" => RunResult {
                        exit: Exit::Code(init_code),
                        output: init_lines.clone(),
                    },
                    other => panic!("思わぬコマンド: {other:?}"),
                }
            })
        }

        fn run_out(&self, sys: &FakeSys, mode: Mode) -> (Outcome, String) {
            let mut out = Vec::new();
            let rows = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("g").join("dotfiles"),
                    roots: Roots::from_home(&self.t.path().join("home")),
                    state_dir: self.t.path().join("state"),
                    host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                    sys,
                    out: &mut out,
                };
                T3Hub.run(&mut ctx, mode)
            };
            assert_eq!(rows.len(), 1, "ハブの行だけ: {rows:?}");
            let o = rows.into_iter().next().unwrap();
            (o, String::from_utf8(out).unwrap())
        }

        fn run(&self, sys: &FakeSys, mode: Mode) -> Outcome {
            self.run_out(sys, mode).0
        }
    }

    /// `pjp-hub.exe init` を打った回数 (call_args は引数を空白でつないだ字)
    fn inits(sys: &FakeSys) -> usize {
        sys.call_args()
            .iter()
            .filter(|a| a.starts_with("init "))
            .count()
    }

    fn asks_to_add(o: &Outcome) -> bool {
        o.notes
            .iter()
            .any(|n| n.starts_with("[段 2: 画面]") && n.contains("T3 Code の画面で"))
    }

    #[test]
    fn creates_the_t3_hub_and_says_how_to_add_it() {
        let w = World::new();
        let hub = w.hub().to_string_lossy().into_owned();
        let sys = w.sys(
            (1, vec![&format!("差: {hub} が無い")]),
            (0, vec!["git init した"]),
        );
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let o = w.run(&sys, mode);
            assert_eq!(o.kind, Kind::Missing, "{mode:?} {o:?}");
            assert!(o.text.contains("T3 Code のハブが無い"), "{o:?}");
            assert!(asks_to_add(&o), "{mode:?} {o:?}");
        }
        assert_eq!(inits(&sys), 0);
        let (o, out) = w.run_out(&sys, APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(asks_to_add(&o), "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains(&hub)), "{o:?}");
        assert_eq!(inits(&sys), 1);
        assert!(
            out.contains(&format!(
                "T3 Code のハブ: {hub} (pjp-hub.exe init --flavor t3)"
            )),
            "{out}"
        );
        assert!(
            out.contains(&format!("init --dir {hub} --flavor t3")),
            "{out}"
        );
    }

    /// `--flavor` を知っていても t3 を知らない前の版の pjp-hub.exe は、値を断る (終了コード 2)。設定の誤りでなく前の版と出し、init を
    /// 打たない (手順 pjp-tools が新しい版を置く前の check)
    #[test]
    fn old_pjp_hub_without_t3_is_named() {
        let w = World::new();
        let why = "pjp hub check: --flavor に hc・orca のどれかを渡す (渡したのは \"t3\")";
        let sys = w.sys((2, vec![why, "使い方:"]), (0, vec![]));
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let o = w.run(&sys, mode);
            assert_eq!(o.kind, Kind::Fix, "{mode:?} {o:?}");
            assert!(
                o.text.contains("前の版") && o.text.contains("pjp-tools"),
                "{o:?}"
            );
            assert!(o.notes.iter().any(|n| n == why), "{o:?}");
        }
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(!o.text.contains("設定の誤り"), "{o:?}");
        assert_eq!(inits(&sys), 0);
    }

    #[test]
    fn same_and_differences() {
        let w = World::new();
        w.made();
        let sys = w.sys((0, vec!["差は無い"]), (0, vec![]));
        let o = w.run(&sys, APPLY);
        assert_eq!(
            (o.kind, o.text.as_str()),
            (Kind::Ok, "T3 Code のハブは雛形どおり")
        );
        assert!(o.notes.is_empty(), "{o:?}");
        assert_eq!(inits(&sys), 0);
        let sys = w.sys((1, vec!["差: AGENTS.md が雛形と違う"]), (0, vec![]));
        assert_eq!(w.run(&sys, Mode::Check).kind, Kind::Fix);
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(!asks_to_add(&o), "作り済みのハブには添えない: {o:?}");
        assert_eq!(inits(&sys), 1);
    }

    /// ほかの種類のハブ (~/t3-hub に herdr-app と hc のハブがある) など、init が止まる所では init を打たない
    #[test]
    fn stops_where_init_would_stop() {
        let w = World::new();
        w.made();
        let sys = w.sys(
            (
                1,
                vec![
                    "差: C:\\Users\\u\\t3-hub は pjp-hc-hub のハブ (git config pjp.hub.skill = pjp-hc-hub。herdr-app と hc のハブなら --flavor hc を付けて打つ)。このままでは pjp hub init は止まる",
                ],
            ),
            (0, vec![]),
        );
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("--flavor hc")), "{o:?}");
        assert!(!asks_to_add(&o), "{o:?}");
        assert_eq!(inits(&sys), 0);
    }

    #[test]
    fn runs_after_its_tools() {
        let i = T3Hub.info();
        assert_eq!(
            (i.id, i.order, i.gate),
            ("t3-hub", 98, Gate::AllTools(&["windowsT3Code", "herdrHub"]))
        );
        assert!(i.ported);
        let ids: Vec<&str> = crate::steps::all().iter().map(|s| s.info().id).collect();
        let at = |id: &str| ids.iter().position(|x| *x == id).unwrap();
        for before in ["claude-skills", "pjp-tools", "t3-code"] {
            assert!(at(before) < at("t3-hub"), "{before}: {ids:?}");
        }
    }

    /// gate: T3 Code だけ・ハブだけのホストでは off (T3 Code のハブの skill の土台と道具が無い)。両方で on
    #[test]
    fn needs_both_t3_code_and_the_hub() {
        let host =
            |text: &str| parse(text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let gate = T3Hub.info().gate;
        assert!(
            gate.off_reason(&host("[tools]\nwindowsT3Code = true\n"))
                .is_some()
        );
        assert!(
            gate.off_reason(&host(
                "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n"
            ))
            .is_some()
        );
        assert_eq!(
            gate.off_reason(&host(
                "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\nwindowsT3Code = true\n"
            )),
            None
        );
        assert_eq!(gate.off_reason(&host("group = \"all\"\n")), None);
    }
}
