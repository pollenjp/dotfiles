//! orca-hub (order 98): Orca のハブ `~/o` (`C:\Users\<名前>\o`) を、公開のハブの道具 `pjp-hub.exe init --dir <ハブ> --flavor orca` で作る
//! (作り済みなら雛形との差だけ直す)。Windows にしか無い手順。決め方は herdr-app と hc のハブを作る手順 hc-hub と同じ ([`super::hc_hub`] の
//! 頭と [`run_hub`]) で、違うのはハブの場所と、`--flavor`・`--dir` を渡すことだけ。
//!
//! - gate は windowsOrca と herdrHub の両方: Orca のハブの skill `pjp-orca-hub` は土台の `pjp-hc-hub` を読み替えて使い、`pjp-hc-hub` は
//!   herdrHub のホストにだけ配る。skill の依存の表 (`groups.json` の skills) の pjp-orca-hub の Windows の並びも同じ 2 つで、ずれれば試験が
//!   落ちる (ハブを作っても skill が無い・skill があってもハブが無いホストを作らない)。`pjp-hub.exe` を置く手順 pjp-tools (54) も herdrHub で
//!   on になる
//! - 順は 98: pjp-tools (54)・雛形の重ねのファイルのある足し分の skill を張る claude-skills (50)・Orca を入れる orca (97) の後
//! - Orca への登録 (`orca repo add`) はしない。`orca repo add` は動いている Orca の runtime に頼み、Orca が動いていないと `runtime_unavailable`
//!   で落ちる (Orca v1.4.304 の CLI で確かめた。`orca status` だけはオフラインでも答える)。ハブが無いとき (check・dry-run) と作ったとき
//!   (apply) に、ユーザーが Orca の画面で登録するよう ※ で出す
//!
//! dotfiles-private の docs/superpowers/specs/2026-12-11-orca-hub-design.md。

use super::hc_hub::{HubSpec, run_hub};
use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::Ctx;
use std::path::Path;

// dotfiles-ref.LINT.IfChange(orca-flavor)
/// `pjp-hub.exe` に渡すハブの種類 (`--flavor`)
const FLAVOR: &str = "orca";
/// Orca のハブ (`%USERPROFILE%` の下の名前。`pjp-hub.exe init --flavor orca` の既定と同じ)
const DIR_NAME: &str = "o";
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/flavor.rs:orca-flavor)

/// ハブを作ったら Orca に登録する ※ の行 (人が Orca の画面でする。runner は登録しない)
pub fn register_note(hub: &Path) -> String {
    let dir = hub.display();
    format!(
        "[段 2: 画面] Orca に Orca のハブを登録する (一度だけ): Orca の画面の Add Project で {dir} を開く (Orca の端末なら orca repo add --path '{dir}' でもよい)。runner は登録しない (orca repo add は動いている Orca に頼む)"
    )
}

const ORCA: HubSpec = HubSpec {
    dir_name: DIR_NAME,
    flavor: Some(FLAVOR),
    label: "Orca のハブ",
    created_note: Some(register_note),
};

pub struct OrcaHub;

impl Step for OrcaHub {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "orca-hub",
            order: 98,
            title: "Orca のハブ ~/o を公開の pjp-hub.exe init --flavor orca で作る (作り済みなら雛形との差だけ直す)",
            gate: Gate::AllTools(&["windowsOrca", "herdrHub"]),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        run_hub(ctx, mode, &ORCA)
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 打つのは手順 pjp-tools が置いた公開の `pjp-hub.exe` の `check`・`init` で、どちらにも `--dir %USERPROFILE%\o --flavor orca` を渡す
    //! - ハブが無い → check・dry-run は missing、apply は init で作って ok。どれも Orca に登録する ※ を添える。差だけなら ※ は添えない
    //! - init が止まる差 (ほかの種類のハブなど) → manual で init を打たない
    //! - privateSkills のホストで雛形の重ねのファイルが無く、作り済みの Orca のハブの settings.json に skillOverrides があれば、hc-hub と同じく
    //!   打たずに manual
    //! - gate は windowsOrca と herdrHub の両方。順は pjp-tools・claude-skills・orca の後、orca-settings の前

    use super::*;
    use crate::host::{Groups, HostValues, parse};
    use crate::manifest::Roots;
    use crate::process::{CommandSpec, Exit, RunResult};
    use crate::report::Kind;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::PathBuf;

    const APPLY: Mode = Mode::Apply { force: false };

    struct World {
        t: TempDir,
    }

    impl World {
        /// pjp-tools が pjp-hub.exe を置いた後
        fn new() -> Self {
            let t = TempDir::new("orca-hub");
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
            self.t.path().join("home").join("o")
        }

        /// `pjp-hub.exe check` と `init` の答え。どちらも `--dir <Orca のハブ> --flavor orca` を渡されたときだけ答える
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
                    ["--dir", hub.as_str(), "--flavor", "orca"],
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

        fn run_on(&self, sys: &FakeSys, mode: Mode, host: HostValues) -> (Outcome, String) {
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("g").join("dotfiles"),
                    roots: Roots::from_home(&self.t.path().join("home")),
                    state_dir: self.t.path().join("state"),
                    host,
                    sys,
                    out: &mut out,
                };
                OrcaHub.run(&mut ctx, mode).remove(0)
            };
            (o, String::from_utf8(out).unwrap())
        }

        fn run(&self, sys: &FakeSys, mode: Mode) -> Outcome {
            self.run_on(
                sys,
                mode,
                HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            )
            .0
        }
    }

    /// `pjp-hub.exe init` を打った回数 (call_args は引数を空白でつないだ字)
    fn inits(sys: &FakeSys) -> usize {
        sys.call_args()
            .iter()
            .filter(|a| a.starts_with("init "))
            .count()
    }

    fn registers(o: &Outcome) -> bool {
        o.notes
            .iter()
            .any(|n| n.starts_with("[段 2: 画面]") && n.contains("orca repo add --path"))
    }

    #[test]
    fn creates_the_orca_hub_and_says_how_to_register_it() {
        let w = World::new();
        let hub = w.hub().to_string_lossy().into_owned();
        let sys = w.sys(
            (1, vec![&format!("差: {hub} が無い")]),
            (0, vec!["git init した"]),
        );
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let o = w.run(&sys, mode);
            assert_eq!(o.kind, Kind::Missing, "{mode:?} {o:?}");
            assert!(o.text.contains("Orca のハブが無い"), "{o:?}");
            assert!(registers(&o), "{mode:?} {o:?}");
        }
        assert_eq!(inits(&sys), 0);
        let host = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        let (o, out) = w.run_on(&sys, APPLY, host);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(registers(&o), "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains(&hub)), "{o:?}");
        assert_eq!(inits(&sys), 1);
        assert!(
            out.contains(&format!(
                "Orca のハブ: {hub} (pjp-hub.exe init --flavor orca)"
            )),
            "{out}"
        );
        assert!(
            out.contains(&format!("init --dir {hub} --flavor orca")),
            "{out}"
        );
    }

    /// 手順 pjp-tools が新しい版を置く前の pjp-hub.exe は --flavor を断る (終了コード 2)。設定の誤りでなく前の版と出し、init を打たない
    #[test]
    fn old_pjp_hub_without_flavor_is_named() {
        let w = World::new();
        let why = "pjp hub check: 知らない引数: --flavor";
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
        assert!(o.text.contains("上の pjp-tools の行を見る"), "{o:?}");
        assert!(!o.text.contains("設定の誤り"), "{o:?}");
        assert_eq!(inits(&sys), 0);
    }

    #[test]
    fn same_and_differences() {
        let w = World::new();
        let sys = w.sys((0, vec!["差は無い"]), (0, vec![]));
        let o = w.run(&sys, APPLY);
        assert_eq!(
            (o.kind, o.text.as_str()),
            (Kind::Ok, "Orca のハブは雛形どおり")
        );
        assert_eq!(inits(&sys), 0);
        let sys = w.sys((1, vec!["差: AGENTS.md が雛形と違う"]), (0, vec![]));
        assert_eq!(w.run(&sys, Mode::Check).kind, Kind::Fix);
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(!registers(&o), "作り済みのハブには添えない: {o:?}");
        assert_eq!(inits(&sys), 1);
    }

    /// ほかの種類のハブ (~/o に herdr-app と hc のハブがある) など、init が止まる所では init を打たない
    #[test]
    fn stops_where_init_would_stop() {
        let w = World::new();
        let sys = w.sys(
            (
                1,
                vec![
                    "差: C:\\Users\\u\\o は pjp-hc-hub のハブ (git config pjp.hub.skill = pjp-hc-hub。herdr-app と hc のハブなら --flavor hc を付けて打つ)。このままでは pjp hub init は止まる",
                ],
            ),
            (0, vec![]),
        );
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("--flavor hc")), "{o:?}");
        assert_eq!(inits(&sys), 0);
    }

    /// privateSkills のホストで雛形の重ねのファイルが無く、作り済みの Orca のハブに skillOverrides があれば打たない (hc-hub と同じ)
    #[test]
    fn keeps_the_hubs_skill_overrides_without_the_overlay() {
        let w = World::new();
        w.t.write(
            "home/o/.claude/settings.json",
            "{\n  \"hooks\": {},\n  \"skillOverrides\": {\n    \"pjp-x\": \"on\"\n  }\n}\n",
        );
        let host = parse(
            "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\nwindowsOrca = true\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let sys = w.sys(
            (1, vec!["差: .claude/settings.json が雛形と違う"]),
            (0, vec![]),
        );
        let (o, _) = w.run_on(&sys, APPLY, host);
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(sys.calls.borrow().is_empty(), "{:?}", sys.call_args());
    }

    #[test]
    fn runs_after_its_tools_and_before_orca_settings() {
        let i = OrcaHub.info();
        assert_eq!(
            (i.id, i.order, i.gate),
            ("orca-hub", 98, Gate::AllTools(&["windowsOrca", "herdrHub"]))
        );
        assert!(i.ported);
        let ids: Vec<&str> = crate::steps::all().iter().map(|s| s.info().id).collect();
        let at = |id: &str| ids.iter().position(|x| *x == id).unwrap();
        for before in ["claude-skills", "pjp-tools", "orca"] {
            assert!(at(before) < at("orca-hub"), "{before}: {ids:?}");
        }
        assert!(at("orca-hub") < at("orca-settings"), "{ids:?}");
    }

    /// gate の道具は、skill の依存の表の pjp-orca-hub の Windows の並びと同じ (この手順が作るハブの AGENTS.md が読ませる skill を、同じ
    /// ホストに置く)
    #[test]
    fn gate_matches_the_skill_table() {
        let Gate::AllTools(tools) = OrcaHub.info().gate else {
            panic!("gate が AllTools でない");
        };
        // minimum のホストは、どちらの道具も off なので、表の並びが全部 off として出る
        let minimum = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        let mut table = minimum.skill_off_tools("pjp-orca-hub");
        let mut gate = tools.to_vec();
        table.sort_unstable();
        gate.sort_unstable();
        assert_eq!(table, gate);
    }

    /// gate: Orca だけ・ハブだけのホストでは off (Orca のハブの skill と道具が無い)。両方で on
    #[test]
    fn needs_both_orca_and_the_hub() {
        let host =
            |text: &str| parse(text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let gate = OrcaHub.info().gate;
        assert!(
            gate.off_reason(&host("[tools]\nwindowsOrca = true\n"))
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
                "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\nwindowsOrca = true\n"
            )),
            None
        );
        assert_eq!(gate.off_reason(&host("group = \"all\"\n")), None);
    }
}
