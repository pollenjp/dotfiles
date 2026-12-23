//! child-rules (order 60): 子の運用ルールの既定 (`SOURCE_REL`) を、ユーザーの変更を残して `%USERPROFILE%\.config\pjp\child-rules.md` へ配る。
//! Linux は `nix/scripts/bootstrap-child-rules.sh`。
//!
//! 判定 (前に配った版・既定・ローカルの 3-way)・退避・記録は、手順 pjp-tools が `%LOCALAPPDATA%\dotfiles\bin\` に置く
//! `pjp-child.exe rules sync` が持つ。runner は clone の正本を `--source` で渡し、終了コードと `state=` の行を読むだけ (exe に埋めた既定でなく
//! clone の正本を渡すので、exe が clone より古くても clone の既定が配られる)。
//!
//! - 手で直していなければ既定で書き換え、ローカルだけが変わっていれば残す (ok)
//! - 両方が変わっていれば (衝突) 何も書かず、差分と取り込み方を出して ⚠。`--force` は既定を取り込む (ローカルは退避する)
//! - exe が無い・`rules sync` を知らない前の版なら、check と dry-run は「手順 pjp-tools が置いた後に流れる」、apply は直し方を出して ⚠
//!
//! dotfiles-private の docs/adr/171_*。

use super::claude_accounts::BIN_DIR_REL;
use super::deploy::force_command;
use super::pjp_tools::exe_name;
use super::ps1::run_streaming;
use super::{
    ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, record_update_outcome, skip_if_no_action,
};
use crate::context::{Ctx, join_segments};
use crate::process::{CommandSpec, Exit};
use crate::report::Kind;
use std::time::Duration;

const ID: &str = "child-rules";
/// 既定の正本 (clone からの相対。pjp-child にも同じファイルが埋まっている)
pub const SOURCE_REL: &str = "nix/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md";
/// `pjp-child.exe rules sync` の待ちの上限 (衝突では git diff を 2 回打つ)
const SYNC_SECS: u64 = 120;

// `pjp-child.exe rules sync` の答え: 衝突の終了コード・`state=` の値・ローカルを残すコマンドの行の頭
// dotfiles-ref.LINT.IfChange(child-rules-sync)
const CONFLICT_CODE: i32 = 3;
const MISSING: &str = "missing";
const SAME: &str = "same";
const RECORD: &str = "record";
const OUTDATED: &str = "outdated";
const KEPT_LOCAL: &str = "kept-local";
const CONFLICT: &str = "conflict";
const TAKE_LOCAL: &str = "pjp child rules sync --accept-local";
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-child/src/child/sync.rs:child-rules-sync, nix/scripts/bootstrap-child-rules.sh:child-rules-sync)

/// `rules sync` を知らない前の版の pjp-child が断る文 (`rules` が無い版と、`sync` の無い版。もう配った exe の文なので変わらない)
const OLD_REFUSALS: [&str; 3] = [
    "知らないサブコマンドです: rules",
    "知らない option です: --",
    "余分な引数です: sync",
];

pub struct ChildRules;

/// 文の頭に付ける印 (dry-run だけ)
fn mark(mode: Mode) -> &'static str {
    match mode {
        Mode::DryRun { .. } => "[dry-run] ",
        Mode::Check | Mode::Apply { .. } => "",
    }
}

/// pjp-child.exe が無い・古いときの行。check と dry-run では、同じ apply の手順 pjp-tools が置いた後に流れるので `kind` で知らせる。
/// apply でここに来たら、pjp-tools が置けていない
fn unavailable(mode: Mode, kind: Kind, why: &str) -> Outcome {
    if mode.writes() {
        Outcome::new(
            Kind::Manual,
            format!(
                "{why} → 手順 pjp-tools が新しい版を置けていない (child-rules.md は配っていない)"
            ),
        )
        .note("上の pjp-tools の行を直してから: dotfiles apply --steps pjp-tools,child-rules")
    } else {
        Outcome::new(
            kind,
            format!(
                "{}{why} → apply で手順 pjp-tools が置いた後に、child-rules.md を配る",
                mark(mode)
            ),
        )
    }
}

/// 終了コード 0 で終わったときの行 (`state` は `state=` の値)。知らない値なら None
fn done(mode: Mode, state: &str) -> Option<Vec<Outcome>> {
    let one = |kind, text: &str| Some(vec![Outcome::new(kind, text)]);
    // 書く判定の行。check と dry-run は `kind` で予告し、apply は ok で「した」と出す
    let wrote = |kind, plan: &str, done: &str| {
        if mode.writes() {
            one(Kind::Ok, done)
        } else {
            one(kind, &format!("{}{plan}", mark(mode)))
        }
    };
    match state {
        SAME => one(Kind::Ok, "既定と同じ"),
        KEPT_LOCAL if !mode.force() => one(
            Kind::Ok,
            "ローカルの変更を維持 (既定は前に配ったときから変わっていない)",
        ),
        RECORD if mode.writes() => one(Kind::Ok, "既定と同じ (配った記録を揃えた)"),
        RECORD => Some(vec![
            Outcome::new(Kind::Ok, "既定と同じ"),
            record_update_outcome(),
        ]),
        MISSING => wrote(
            Kind::Missing,
            "child-rules.md が無い → 既定を置く",
            "無かったので、既定を置いた",
        ),
        OUTDATED => wrote(
            Kind::Fix,
            "既定が変わった (ローカルの変更は無い) → 書き換える",
            "既定が変わったので書き換えた (ローカルの変更は無い)",
        ),
        // --force だけ (付けなければ、衝突は終了コード 3 で終わる)
        KEPT_LOCAL | CONFLICT => wrote(
            Kind::Fix,
            "ローカルを退避して、既定で上書きする",
            "ローカルを退避して、既定で上書きした (退避した先は上の出力)",
        ),
        _ => None,
    }
}

/// 衝突の行。ローカルを残すコマンドは pjp-child が出した行を写す (埋めた既定と clone の正本が違うと `--source` が付いている)。案内は差分の
/// 後に出るので、最後の行を取る (差分の中に、同じ字で始まるルールがあっても拾わない)
fn conflict(output: &[String]) -> Outcome {
    let take_local = output
        .iter()
        .rev()
        .map(|l| l.trim())
        .find(|l| l.starts_with(TAKE_LOCAL))
        .unwrap_or(TAKE_LOCAL);
    Outcome::new(
        Kind::Manual,
        "衝突: repo の既定とローカルの両方が変わっているので、書き換えない (差分は上の出力)",
    )
    .note(format!(
        "repo 側を取り込む (ローカルは退避する): {}",
        force_command(ID)
    ))
    .note(format!(
        "ローカルを残す・手で両方をマージした後: {take_local}"
    ))
}

fn failed(exit: &Exit, output: &[String]) -> Outcome {
    let why = match exit {
        Exit::Code(0) => "答えを読めない (runner と pjp-child の版が合っていない)".to_string(),
        Exit::Code(c) => format!("終了コード {c} で落ちた"),
        Exit::NoCode => "終了コード無しで終わった".to_string(),
        Exit::TimedOut => format!("{SYNC_SECS} 秒たっても終わらなかった"),
        Exit::SpawnFailed(e) => format!("起こせない ({e})"),
    };
    let o = Outcome::new(
        Kind::Failed,
        format!("pjp-child.exe rules sync が{why} (上の出力)"),
    );
    match output.iter().rev().find(|l| !l.trim().is_empty()) {
        Some(last) => o.note(last.trim()),
        None => o,
    }
}

impl Step for ChildRules {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            // Linux の bootstrap-child-rules.sh と同じ数。pjp-child.exe を置く pjp-tools (54) の後
            order: 60,
            title: "子の運用ルールの既定 (child-rules.md) を、ローカルの変更を残して ~/.config/pjp へ配る (両方が変わっていれば、どちらを取り込むかを聞く)",
            // このルールを読む skill pjp-hc-child を配るホスト (groups.json の skills) と同じ
            gate: Gate::Tool("herdrHub"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let source = ctx.repo_path(SOURCE_REL);
        if !source.is_file() {
            return vec![Outcome::new(
                Kind::Failed,
                format!(
                    "既定の child-rules.md が clone に無い ({}) → dotfiles --self-update で clone を新しくする",
                    source.display()
                ),
            )];
        }
        let exe = join_segments(&ctx.roots.local_app_data, BIN_DIR_REL).join(exe_name("pjp-child"));
        if !exe.is_file() {
            let why = format!("pjp-child.exe が無い ({})", exe.display());
            return vec![unavailable(mode, Kind::Missing, &why)];
        }
        let mut spec = CommandSpec::new(&exe).arg("rules").arg("sync");
        match mode {
            Mode::Check => spec = spec.arg("--check"),
            Mode::DryRun { .. } => spec = spec.arg("--dry-run"),
            Mode::Apply { .. } => {}
        }
        if mode.force() {
            spec = spec.arg("--force");
        }
        let spec = spec
            .arg("--source")
            .arg(source.as_os_str())
            .timeout(Duration::from_secs(SYNC_SECS));
        let r = run_streaming(ctx, &spec);
        let state = r
            .output
            .iter()
            .find_map(|l| l.trim().strip_prefix("state="));
        match (&r.exit, state) {
            (Exit::Code(CONFLICT_CODE), _) => vec![conflict(&r.output)],
            (Exit::Code(2), None)
                if r.output
                    .iter()
                    .any(|l| OLD_REFUSALS.iter().any(|old| l.contains(old))) =>
            {
                let why = "pjp-child.exe が rules sync を知らない前の版";
                vec![unavailable(mode, Kind::Fix, why)]
            }
            (Exit::Code(0), Some(state)) => {
                done(mode, state).unwrap_or_else(|| vec![failed(&r.exit, &r.output)])
            }
            _ => vec![failed(&r.exit, &r.output)],
        }
    }

    /// 2 フェーズ apply: 衝突は apply でも同じ答えなので、check の行のまま流し直さない (同じ差分を 2 度出さない)。`--force` は ok や衝突の行でも
    /// 書き換えるので、いつも流す
    fn apply_decision(&self, _ctx: &Ctx, force: bool, check: &[Outcome]) -> ApplyDecision {
        if force || check.contains(&record_update_outcome()) {
            ApplyDecision::Run
        } else {
            skip_if_no_action(check)
        }
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["pjp-tools"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 打つのは、手順 pjp-tools が置いた `%LOCALAPPDATA%\dotfiles\bin\pjp-child.exe` (絶対パス) の `rules sync` 1 回だけ。clone の正本を
    //!   `--source` で渡し、check は `--check`、dry-run は `--dry-run`、`--force` は `--force` を足す
    //! - 終了コード 0 の `state=` ごとの行 (same・kept-local は ok、record は ok と記録の更新、missing・outdated は check と dry-run で
    //!   missing・fix)。`--force` では、ローカルの変更を退避して上書きした (dry-run はする) と出す
    //! - 衝突 (終了コード 3) → manual で、既定を取り込むコマンドと、pjp-child が出したローカルを残すコマンド (`--source` の付いた形も) を ※ に出す
    //! - exe が無い・前の版 → check は missing・fix、apply は manual で直し方を出す (failed にしない)
    //! - 落ちた・時間切れ・起こせない・読めない答え → failed。正本が clone に無い → 打たずに failed
    //! - 2 フェーズの apply: 衝突は check の行のまま流し直さない。`--force` と記録の更新は流す。pjp-tools の後で確かめ直す
    //! - `SOURCE_REL` の正本が、この repo にあって空でない

    use super::*;
    use crate::context::join_segments;
    use crate::host::{Groups, HostValues, parse};
    use crate::manifest::Roots;
    use crate::process::{CommandSpec, Exit, RunResult};
    use crate::report::Kind;
    use crate::steps::record_update_outcome;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::{Path, PathBuf};

    const CHECK: Mode = Mode::Check;
    const DRY_RUN: Mode = Mode::DryRun { force: false };
    const APPLY: Mode = Mode::Apply { force: false };
    const FORCE: Mode = Mode::Apply { force: true };
    const DRY_FORCE: Mode = Mode::DryRun { force: true };

    struct World {
        t: TempDir,
    }

    impl World {
        /// clone に正本があり、pjp-tools が pjp-child.exe を置いた後
        fn new() -> Self {
            let t = TempDir::new("child-rules");
            t.write(&format!("g/dotfiles/{SOURCE_REL}"), "# 既定\n");
            let w = World { t };
            std::fs::create_dir_all(w.exe().parent().unwrap()).unwrap();
            std::fs::write(w.exe(), "pjp-child").unwrap();
            w
        }

        fn exe(&self) -> PathBuf {
            join_segments(self.t.path(), "home/AppData/Local/dotfiles/bin")
                .join(format!("pjp-child{}", std::env::consts::EXE_SUFFIX))
        }

        fn source(&self) -> PathBuf {
            join_segments(&self.t.path().join("g").join("dotfiles"), SOURCE_REL)
        }

        /// 偽の pjp-child.exe の答え
        fn sys(&self, exit: Exit, lines: &[&str]) -> FakeSys {
            let exe = self.exe();
            let lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
            FakeSys::new(move |c: &CommandSpec| {
                assert_eq!(c.program, exe, "pjp-child.exe を絶対パスで打つ");
                RunResult {
                    exit: exit.clone(),
                    output: lines.clone(),
                }
            })
        }

        fn run(&self, sys: &FakeSys, mode: Mode) -> Vec<Outcome> {
            self.run_with_output(sys, mode).0
        }

        /// 行と、runner の出力
        fn run_with_output(&self, sys: &FakeSys, mode: Mode) -> (Vec<Outcome>, String) {
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: self.t.path().join("g").join("dotfiles"),
                roots: Roots::from_home(&self.t.path().join("home")),
                state_dir: self.t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys,
                out: &mut out,
            };
            let outcomes = ChildRules.run(&mut ctx, mode);
            (outcomes, String::from_utf8(out).unwrap())
        }

        /// `state` で 0 で終わったときの行 (種類と文)
        fn answered(&self, mode: Mode, state: &str) -> Vec<Outcome> {
            let line = format!("state={state}");
            self.run(
                &self.sys(Exit::Code(0), &["child-rules.md: x", &line, "…"]),
                mode,
            )
        }
    }

    fn kinds(o: &[Outcome]) -> Vec<Kind> {
        o.iter().map(|o| o.kind).collect()
    }

    #[test]
    fn passes_the_clones_default_and_the_mode() {
        let w = World::new();
        let source = w.source().to_string_lossy().into_owned();
        for (mode, extra) in [
            (CHECK, &["--check"][..]),
            (DRY_RUN, &["--dry-run"]),
            (DRY_FORCE, &["--dry-run", "--force"]),
            (APPLY, &[]),
            (FORCE, &["--force"]),
        ] {
            let sys = w.sys(Exit::Code(0), &["state=same"]);
            w.run(&sys, mode);
            let mut want = vec!["rules", "sync"];
            want.extend(extra);
            want.extend(["--source", source.as_str()]);
            assert_eq!(sys.calls().len(), 1, "{mode:?}");
            assert_eq!(sys.calls()[0].args_lossy(), want, "{mode:?}");
        }
    }

    #[test]
    fn outcomes_follow_the_state() {
        let w = World::new();
        for (state, check, dry_run) in [
            ("same", Kind::Ok, Kind::Ok),
            ("kept-local", Kind::Ok, Kind::Ok),
            ("missing", Kind::Missing, Kind::Missing),
            ("outdated", Kind::Fix, Kind::Fix),
        ] {
            assert_eq!(kinds(&w.answered(CHECK, state)), [check], "{state}");
            let o = w.answered(DRY_RUN, state);
            assert_eq!(kinds(&o), [dry_run], "{state}");
            assert_eq!(
                o[0].text.starts_with("[dry-run] "),
                dry_run != Kind::Ok,
                "{o:?}"
            );
            assert_eq!(kinds(&w.answered(APPLY, state)), [Kind::Ok], "{state}");
        }
        assert!(
            w.answered(APPLY, "kept-local")[0]
                .text
                .contains("ローカルの変更を維持")
        );
        // 記録だけが要る: check と dry-run は記録の更新の行を添える
        for mode in [CHECK, DRY_RUN] {
            let o = w.answered(mode, "record");
            assert_eq!(kinds(&o), [Kind::Ok, Kind::Info], "{mode:?}");
            assert_eq!(o[1], record_update_outcome());
        }
        assert_eq!(kinds(&w.answered(APPLY, "record")), [Kind::Ok]);
    }

    /// `--force` は、ローカルの変更 (衝突も、ローカルだけの変更も) を退避して既定に戻す
    #[test]
    fn force_says_that_local_edits_were_replaced() {
        let w = World::new();
        for state in ["conflict", "kept-local"] {
            let o = w.answered(FORCE, state);
            assert_eq!(kinds(&o), [Kind::Ok], "{state}");
            assert!(o[0].text.contains("退避"), "{o:?}");
            let o = w.answered(DRY_FORCE, state);
            assert_eq!(kinds(&o), [Kind::Fix], "{state}");
            assert!(
                o[0].text.starts_with("[dry-run] ") && o[0].text.contains("退避"),
                "{o:?}"
            );
        }
        for state in ["same", "outdated", "missing"] {
            assert!(
                !w.answered(FORCE, state)[0].text.contains("退避"),
                "{state}"
            );
        }
    }

    #[test]
    fn a_conflict_is_manual_with_both_ways_to_resolve() {
        let w = World::new();
        let accept = "pjp child rules sync --accept-local --source 'C:\\a b\\child-rules.md'";
        let line = format!("    {accept}");
        // 差分の変わっていない行に、同じ字で始まるルールがある
        let quoted = "   pjp child rules sync --accept-local を打つ前に聞く";
        for mode in [CHECK, DRY_RUN, APPLY] {
            let sys = w.sys(Exit::Code(3), &["state=conflict", quoted, "  +差分", &line]);
            let (o, shown) = w.run_with_output(&sys, mode);
            assert_eq!(kinds(&o), [Kind::Manual], "{mode:?}");
            assert!(shown.contains("+差分"), "差分を出す: {shown}");
            for want in ["dotfiles apply --steps child-rules --force", accept] {
                assert!(
                    o[0].notes.iter().any(|n| n.ends_with(want)),
                    "{want}: {o:?}"
                );
            }
        }
        // コマンドの行を見つけられなくても、短い形で出す
        let o = w.run(&w.sys(Exit::Code(3), &["state=conflict"]), APPLY);
        assert!(
            o[0].notes
                .iter()
                .any(|n| n.ends_with("pjp child rules sync --accept-local")),
            "{o:?}"
        );
    }

    /// exe が無い・前の版: ほかの手順を止めず、check は同じ apply の pjp-tools が直すと知らせ、apply は直し方を出す
    #[test]
    fn a_missing_or_old_exe_is_not_a_failure() {
        let w = World::new();
        for refusal in [
            "pjp child: 知らないサブコマンドです: rules (new・restart・ls)",
            "pjp child: 知らない option です: --check",
            "pjp child: 知らない option です: --source",
            "pjp child: 余分な引数です: sync",
        ] {
            let sys = w.sys(Exit::Code(2), &[refusal]);
            for (mode, kind) in [
                (CHECK, Kind::Fix),
                (DRY_RUN, Kind::Fix),
                (APPLY, Kind::Manual),
            ] {
                let o = w.run(&sys, mode);
                assert_eq!(kinds(&o), [kind], "{refusal} {mode:?}");
                assert!(o[0].text.contains("pjp-tools"), "{o:?}");
            }
        }
        std::fs::remove_file(w.exe()).unwrap();
        let sys = w.sys(Exit::Code(0), &[]);
        for (mode, kind) in [
            (CHECK, Kind::Missing),
            (DRY_RUN, Kind::Missing),
            (APPLY, Kind::Manual),
        ] {
            let o = w.run(&sys, mode);
            assert_eq!(kinds(&o), [kind], "{mode:?}");
            assert!(o[0].text.contains("pjp-tools"), "{o:?}");
        }
        assert!(sys.calls().is_empty());
    }

    #[test]
    fn other_answers_are_failures() {
        let w = World::new();
        for (exit, lines) in [
            (
                Exit::Code(1),
                &["pjp child: child-rules.md を書けません"][..],
            ),
            (
                Exit::Code(2),
                &["pjp child: ホームディレクトリが分かりません"],
            ),
            (Exit::Code(0), &["何か"]),
            (Exit::Code(0), &["state=unknown-state"]),
            (Exit::TimedOut, &[]),
            (Exit::SpawnFailed("止められた".to_string()), &[]),
        ] {
            for mode in [CHECK, DRY_RUN, APPLY] {
                let o = w.run(&w.sys(exit.clone(), lines), mode);
                assert_eq!(kinds(&o), [Kind::Failed], "{exit:?} {lines:?} {mode:?}");
            }
        }
        let o = w.run(
            &w.sys(Exit::Code(1), &["pjp child: child-rules.md を書けません"]),
            APPLY,
        );
        assert!(
            o[0].notes.iter().any(|n| n.contains("書けません")),
            "わけを ※ に添える: {o:?}"
        );
        // 記録だけを書けなかったときは、もう書いてある
        assert!(!o[0].text.contains("配っていない"), "{o:?}");
    }

    #[test]
    fn a_clone_without_the_default_is_a_failure() {
        let w = World::new();
        std::fs::remove_file(w.source()).unwrap();
        let sys = w.sys(Exit::Code(0), &["state=same"]);
        for mode in [CHECK, DRY_RUN, APPLY] {
            assert_eq!(kinds(&w.run(&sys, mode)), [Kind::Failed], "{mode:?}");
        }
        assert!(sys.calls().is_empty());
    }

    #[test]
    fn two_phase_apply_does_not_repeat_a_conflict() {
        let w = World::new();
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let ctx = Ctx {
            repo: w.t.path().to_path_buf(),
            roots: Roots::from_home(w.t.path()),
            state_dir: w.t.path().to_path_buf(),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        let conflict = w.run(&w.sys(Exit::Code(3), &["state=conflict"]), CHECK);
        for (check, want) in [
            (conflict, ApplyDecision::Skip),
            (w.answered(CHECK, "same"), ApplyDecision::Skip),
            (w.answered(CHECK, "kept-local"), ApplyDecision::Skip),
            (w.answered(CHECK, "record"), ApplyDecision::Run),
            (w.answered(CHECK, "missing"), ApplyDecision::Run),
            (w.answered(CHECK, "outdated"), ApplyDecision::Run),
        ] {
            assert_eq!(
                ChildRules.apply_decision(&ctx, false, &check),
                want,
                "{check:?}"
            );
            // --force は、ok や衝突の行でも書き換える
            assert_eq!(
                ChildRules.apply_decision(&ctx, true, &check),
                ApplyDecision::Run,
                "{check:?}"
            );
        }
        assert_eq!(ChildRules.apply_after_steps(), ["pjp-tools"]);
    }

    #[test]
    fn step_info() {
        let i = ChildRules.info();
        assert_eq!((i.id, i.order), ("child-rules", 60));
        assert!(i.ported && !i.title.is_empty());
        assert_eq!(i.gate, Gate::Tool("herdrHub"));
        // ルールを読む skill pjp-hc-child を配るホスト (groups.json の skills) と同じ
        for (tools, on) in [("herdrHub = true\n", true), ("", false)] {
            let host = parse(
                &format!("[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\n{tools}"),
                Path::new("h.toml"),
                Groups::embedded().unwrap(),
            )
            .unwrap();
            assert_eq!(i.gate.off_reason(&host).is_none(), on, "{tools}");
            assert_eq!(host.skill_on("pjp-hc-child"), on, "{tools}");
        }
        let ids: Vec<&str> = crate::steps::all().iter().map(|s| s.info().id).collect();
        let at = |id: &str| ids.iter().position(|x| *x == id).unwrap();
        assert!(at("pjp-tools") < at("child-rules"), "{ids:?}");
    }

    #[test]
    fn the_default_is_in_this_repo() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let text = std::fs::read_to_string(join_segments(root, SOURCE_REL)).unwrap();
        assert!(!text.trim().is_empty());
    }
}
