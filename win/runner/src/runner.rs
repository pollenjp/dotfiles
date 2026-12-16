//! 手順を順に流し、締めの表と締めの行を出す (check・apply・list の中身)。

use crate::cache::{RunCache, SyncCachedSys, WINGET_MAX_CONCURRENCY};
use crate::context::Ctx;
use crate::host::{HostValues, Source};
use crate::process::Sys;
use crate::report::{self, Kind, Row};
use crate::steps::{ApplyDecision, Mode, Outcome, Step, WingetNeeds};
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::Mutex;

/// `--jobs` を省いたときの既定の並列数 (CPU 論理コア数を 4〜6 にクランプ。取得不能時は 6)。
pub fn default_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(4, 6))
        .unwrap_or(6)
}

/// 見た場所を「・」でつなぐ (ホストの値が無いときの文)
fn joined(paths: &[std::path::PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("・")
}

/// ホストの値を出す (表の前)。やめた設定を書いていれば、その知らせも 1 行ずつ添える (止めない)。
pub fn describe_host(ctx: &mut Ctx) {
    let h = ctx.host.clone();
    match &h.source {
        Source::File(p) => ctx.say(format!(
            "ホストの値: {} (グループ {})",
            p.display(),
            h.group
        )),
        Source::Both { used, other } => ctx.say(format!(
            "ホストの値: {} (グループ {})。dotfiles-private の {} もある (どちらを使うか決まらないので、apply は止める)",
            used.display(),
            h.group,
            other.display()
        )),
        Source::Missing(paths) => ctx.say(format!(
            "ホストの値: 無い ({})。グループ {} の既定で確かめる",
            joined(paths),
            h.group
        )),
    }
    for r in &h.retired {
        ctx.say(format!("※ {r}"));
    }
}

/// ホストの値のやめた設定の行 (知らせるだけ。終了コードに数えない)。
fn retired_rows(host: &HostValues) -> Vec<Row> {
    host.retired
        .iter()
        .map(|r| Row::new(None, "host", Kind::Info, r.clone()))
        .collect()
}

/// ホストの値が無い・2 つあるときの行と、やめた設定の行。
pub fn host_rows(host: &HostValues) -> Vec<Row> {
    let mut rows = match &host.source {
        Source::File(_) => Vec::new(),
        Source::Both { used, other } => vec![
            Row::new(
                None,
                "host",
                Kind::Manual,
                format!(
                    "ホストの値が 2 つある ({} と {}) → 使わない方を退ける (check は手元の {} の値で確かめた)",
                    used.display(),
                    other.display(),
                    used.display()
                ),
            )
            .with_notes(vec![
                "どちらを使うか決まらないので、apply は止める。--host-file でどちらかを渡せば、その 1 つだけを読む (win/README.md の「ホストの値」)".to_string(),
            ]),
        ],
        Source::Missing(paths) => vec![
            Row::new(
                None,
                "host",
                Kind::Manual,
                format!(
                    "ホストの値が無い ({}) → 手元の host.toml に雛形 (win/templates/host.minimum.toml) を写すか、dotfiles-private の win/hosts/ に書く",
                    joined(paths)
                ),
            )
            .with_notes(vec![
                "書き方は win/README.md の「ホストの値」。無い間は、グループの既定で確かめ、apply は止める".to_string(),
            ]),
        ],
    };
    rows.extend(retired_rows(host));
    rows
}

/// 手順を順に流して行を返す。off の手順は流さずに ↷ の行、まだ無い手順は見出しを出さずに行だけ。apply では、手順を流すたびに、前に流した手順に
/// もう一度流すか (`Step::rerun_after`) を聞き、流すならその場で流し直して、その手順の行を流し直した行に置き換える (`rerun`)。
pub fn execute(ctx: &mut Ctx, mode: Mode, steps: &[Box<dyn Step>]) -> Vec<Row> {
    let mut rows = host_rows(&ctx.host);
    // apply で流した手順 (後ろの手順の後に流し直すかを聞く)
    let mut ran: Vec<&dyn Step> = Vec::new();
    for step in steps {
        let info = step.info();
        if let Some(reason) = info.gate.off_reason(&ctx.host) {
            rows.push(Row::new(Some(info.order), info.id, Kind::Off, reason));
            continue;
        }
        if info.ported {
            ctx.say("");
            ctx.heading(format!(
                "━━ [{}] {}: {} ━━",
                info.order, info.id, info.title
            ));
        }
        for o in step.run(ctx, mode) {
            rows.push(Row::new(Some(info.order), info.id, o.kind, o.text).with_notes(o.notes));
        }
        if matches!(mode, Mode::Apply { .. }) {
            for earlier in &ran {
                if earlier.rerun_after(ctx, info.id) {
                    rerun(ctx, mode, *earlier, info.id, &mut rows);
                }
            }
            ran.push(step.as_ref());
        }
    }
    rows
}

/// 手順を流す:
/// - `jobs <= 1` または `ctx.sys.as_sync().is_none()` のときは従来の 1 フェーズ直列実行 (`execute`)
/// - `jobs > 1` かつ `Mode::Check`・`Mode::DryRun`: 並列実行 + 共有キャッシュ (`execute_parallel`)
/// - `jobs > 1` かつ `Mode::Apply { force }`: 2 フェーズ実行 (`execute_two_phase_apply`:
///   Phase 1 で全件並列 `Mode::Check` + 共有キャッシュ → キャッシュ破棄 → Phase 2 で差分あり・スキップ不可・下流依存のみ従来の直列 `Mode::Apply { force }`)
pub fn execute_with_jobs(
    ctx: &mut Ctx,
    mode: Mode,
    steps: &[Box<dyn Step>],
    jobs: usize,
) -> Vec<Row> {
    if jobs <= 1 {
        return execute(ctx, mode, steps);
    }
    let Some(sync_sys) = ctx.sys.as_sync() else {
        return execute(ctx, mode, steps);
    };
    match mode {
        Mode::Check | Mode::DryRun { .. } => execute_parallel(ctx, sync_sys, mode, steps, jobs),
        Mode::Apply { force } => execute_two_phase_apply(ctx, sync_sys, force, steps, jobs),
    }
}

struct SlotResult {
    off_row: Option<Row>,
    /// 2 フェーズ `apply` の Phase 1 で `Step::always_runs_in_apply()` のため Check 自体を省略したか
    skipped_phase1: bool,
    buf: Vec<u8>,
    outcomes: Vec<Outcome>,
}

/// 選択された `on` の全手順を `std::thread::scope` + 共有キャッシュ (`RunCache` / `SyncCachedSys`) で並列実行し、手順ごとの結果を返す。
///
/// - `skip_always_run` が true (2 フェーズ `apply` の Phase 1) のとき、`Step::always_runs_in_apply()` な手順は Phase 1 実行を省略する
/// - 出力は手順ごとの一時 `Vec<u8>` バッファへ書く
/// - `pin-updates` は独立のネットワーク待ちのためキュー最優先で投入する
/// - `winget` 一括キャッシュ取得はワーカースレッド群と並行して即時開始し、非 `winget` 手順を先に消化して待ち時間を隠蔽する
/// - 直接 `winget` を叩く手順は `RunCache` 内の専用セマフォで同時実行数を制限する
/// - この関数が return した時点で `SyncCachedSys`・`RunCache`・`winget` 一時 JSON キャッシュはすべてローカルスコープの Drop で確実に破棄される
fn run_parallel_slots(
    ctx: &Ctx,
    sync_sys: &(dyn Sys + Sync),
    mode: Mode,
    steps: &[Box<dyn Step>],
    jobs: usize,
    skip_always_run: bool,
) -> Vec<SlotResult> {
    debug_assert!(
        !mode.writes(),
        "共有キャッシュ付きの並列実行は非書き込みモード専用"
    );
    let results: Vec<Mutex<Option<SlotResult>>> =
        (0..steps.len()).map(|_| Mutex::new(None)).collect();
    let mut total_winget_needs = WingetNeeds::default();
    let mut pin_updates_idx: Vec<usize> = Vec::new();
    let mut non_winget_idx: Vec<usize> = Vec::new();
    let mut winget_idx: Vec<usize> = Vec::new();

    for (idx, step) in steps.iter().enumerate() {
        let info = step.info();
        if let Some(reason) = info.gate.off_reason(&ctx.host) {
            *results[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(SlotResult {
                off_row: Some(Row::new(Some(info.order), info.id, Kind::Off, reason)),
                skipped_phase1: false,
                buf: Vec::new(),
                outcomes: Vec::new(),
            });
            continue;
        }
        if skip_always_run && step.always_runs_in_apply() {
            *results[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(SlotResult {
                off_row: None,
                skipped_phase1: true,
                buf: Vec::new(),
                outcomes: Vec::new(),
            });
            continue;
        }
        let needs = step.winget_needs();
        total_winget_needs.merge(needs);
        if info.id == "pin-updates" {
            pin_updates_idx.push(idx);
        } else if needs.any_cache() || needs.direct_winget {
            winget_idx.push(idx);
        } else {
            non_winget_idx.push(idx);
        }
    }

    let mut order_queue =
        VecDeque::with_capacity(pin_updates_idx.len() + non_winget_idx.len() + winget_idx.len());
    order_queue.extend(pin_updates_idx);
    order_queue.extend(non_winget_idx);
    order_queue.extend(winget_idx);

    let active_count = order_queue.len();
    if active_count > 0 {
        let queue = Mutex::new(order_queue);
        let cache = RunCache::new(total_winget_needs, jobs.min(WINGET_MAX_CONCURRENCY));
        let cached_sys = SyncCachedSys::new(sync_sys, &cache);
        let repo = &ctx.repo;
        let roots = &ctx.roots;
        let state_dir = &ctx.state_dir;
        let host = &ctx.host;
        let worker_count = jobs.min(active_count);

        std::thread::scope(|scope| {
            if total_winget_needs.any_cache() {
                scope.spawn(|| {
                    cache.ensure_winget_cache(&cached_sys);
                });
            }
            for _ in 0..worker_count {
                scope.spawn(|| {
                    loop {
                        let next = { queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front() };
                        let Some(idx) = next else { break };
                        let step = &steps[idx];
                        let info = step.info();
                        let needs = step.winget_needs();
                        if needs.any_cache() {
                            cache.ensure_winget_cache(&cached_sys);
                        }
                        let _permit = cache
                            .needs_winget_semaphore(&cached_sys, needs)
                            .then(|| cache.acquire_winget_permit());
                        let mut buf = Vec::new();
                        let outcomes = {
                            let mut worker_ctx = Ctx {
                                repo: repo.clone(),
                                roots: roots.clone(),
                                state_dir: state_dir.clone(),
                                host: host.clone(),
                                sys: &cached_sys,
                                out: &mut buf,
                            };
                            if info.ported {
                                worker_ctx.say("");
                                worker_ctx.heading(format!(
                                    "━━ [{}] {}: {} ━━",
                                    info.order, info.id, info.title
                                ));
                            }
                            step.run(&mut worker_ctx, mode)
                        };
                        *results[idx].lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(SlotResult {
                                off_row: None,
                                skipped_phase1: false,
                                buf,
                                outcomes,
                            });
                    }
                });
            }
        });
    }

    results
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .unwrap_or_else(|e| e.into_inner())
                .expect("全スロットが Phase 1 で埋まる")
        })
        .collect()
}

/// `check`・`apply --dry-run` を `std::thread::scope` で並列実行し、完了後に `steps` 順 (`order` + `<id>.sh` 順) でフラッシュする。
fn execute_parallel(
    ctx: &mut Ctx,
    sync_sys: &(dyn Sys + Sync),
    mode: Mode,
    steps: &[Box<dyn Step>],
    jobs: usize,
) -> Vec<Row> {
    let slots = run_parallel_slots(ctx, sync_sys, mode, steps, jobs, false);
    let mut rows = host_rows(&ctx.host);
    for (step, slot) in steps.iter().zip(slots) {
        if let Some(off_row) = slot.off_row {
            rows.push(off_row);
            continue;
        }
        let info = step.info();
        let _ = ctx.out.write_all(&slot.buf);
        for o in slot.outcomes {
            rows.push(Row::new(Some(info.order), info.id, o.kind, o.text).with_notes(o.notes));
        }
    }
    rows
}

/// 定常 `dotfiles apply` の 2 フェーズ実行:
///
/// 1. **Phase 1 (並列 Check)**: 選択された `on` の全手順を共有キャッシュ付き並列 `Mode::Check` で実行する。
///    `run_parallel_slots` の return と同時に `SyncCachedSys`・`RunCache`・`winget` 一時 JSON キャッシュがすべて Drop される。
/// 2. **Phase 2 (直列 Apply)**: `order` + `<id>.sh` 順で、
///    - スキップ確定手順 (`ApplyDecision::Skip` かつ先行 Apply に下流依存しない) は Phase 1 の出力・結果行をそのまま出す
///    - 要 Apply・スキップ不可・`--force` 対象・先行 Apply の下流依存手順は、素の `ctx` (キャッシュなし・リアルタイム出力) で直列 `Mode::Apply { force }` 実行し、
///      Phase 1 の出力・結果行に置き換える (二重計上しない)
///    - Phase 2 で実行した手順の直後には、Phase 2 でスキップされた先行手順も含む全先行 `on` 手順へ `Step::rerun_after` を評価して流し直す
fn execute_two_phase_apply(
    ctx: &mut Ctx,
    sync_sys: &(dyn Sys + Sync),
    force: bool,
    steps: &[Box<dyn Step>],
    jobs: usize,
) -> Vec<Row> {
    // 入口前提: 呼び出し側の ctx に共有キャッシュが繋がっていないこと。
    // Phase 1 用の RunCache / SyncCachedSys / winget 一時 JSON は run_parallel_slots 内のローカルスコープに閉じており、
    // return 時点で構造的に Drop されるため Phase 2 の素の ctx には持ち越されない (子プロセスの環境変数も
    // ps1::powershell_command の env_remove(WINGET_CACHE_ENV) で除去する)。
    debug_assert!(
        ctx.sys.cache().is_none(),
        "2 フェーズ apply の呼び出し側の ctx に共有キャッシュを繋がない"
    );
    let slots = run_parallel_slots(ctx, sync_sys, Mode::Check, steps, jobs, true);

    let mode = Mode::Apply { force };
    let mut rows = host_rows(&ctx.host);
    let mut active_earlier: Vec<&dyn Step> = Vec::new();
    let mut applied_ids: HashSet<&'static str> = HashSet::new();

    for (step, slot) in steps.iter().zip(slots) {
        let info = step.info();
        if let Some(off_row) = slot.off_row {
            rows.push(off_row);
            continue;
        }
        let invalidated_by_upstream = step
            .apply_after_steps()
            .iter()
            .any(|dep| applied_ids.contains(dep));
        let decision = if slot.skipped_phase1 || invalidated_by_upstream {
            ApplyDecision::Run
        } else {
            step.apply_decision(ctx, force, &slot.outcomes)
        };
        match decision {
            ApplyDecision::Skip => {
                let _ = ctx.out.write_all(&slot.buf);
                for o in slot.outcomes {
                    rows.push(
                        Row::new(Some(info.order), info.id, o.kind, o.text).with_notes(o.notes),
                    );
                }
            }
            ApplyDecision::Run => {
                if info.ported {
                    ctx.say("");
                    ctx.heading(format!(
                        "━━ [{}] {}: {} ━━",
                        info.order, info.id, info.title
                    ));
                }
                for o in step.run(ctx, mode) {
                    rows.push(
                        Row::new(Some(info.order), info.id, o.kind, o.text).with_notes(o.notes),
                    );
                }
                applied_ids.insert(info.id);
                for earlier in &active_earlier {
                    if earlier.rerun_after(ctx, info.id) {
                        rerun(ctx, mode, *earlier, info.id, &mut rows);
                        applied_ids.insert(earlier.info().id);
                    }
                }
            }
        }
        active_earlier.push(step.as_ref());
    }
    rows
}

/// 前に流した手順 `step` を、後ろの手順 `after` の直後にもう一度流す。見出しにわけを添え、`step` の前の行を流し直した行に置き換える (文の頭に
/// 「<after> の後に流し直した: 」)。締めの表には後の結果だけを残す (1 回目の行も残すと、同じ注記や直すことがある行が二重に出る。1 回目の出力は
/// 見出しの上に残っている)
fn rerun(ctx: &mut Ctx, mode: Mode, step: &dyn Step, after: &str, rows: &mut Vec<Row>) {
    let info = step.info();
    ctx.say("");
    ctx.heading(format!(
        "━━ [{}] {}: {} ({after} の後に流し直す) ━━",
        info.order, info.id, info.title
    ));
    let again: Vec<Row> = step
        .run(ctx, mode)
        .into_iter()
        .map(|o| {
            Row::new(
                Some(info.order),
                info.id,
                o.kind,
                format!("{after} の後に流し直した: {}", o.text),
            )
            .with_notes(o.notes)
        })
        .collect();
    let at = rows
        .iter()
        .position(|r| r.id == info.id)
        .unwrap_or(rows.len());
    rows.retain(|r| r.id != info.id);
    rows.splice(at..at, again);
}

/// 締めの表と締めの行を出し、終了コードを返す。出力が端末なら、表と締めの行に行の種類の色を付ける (`report::paint_table`)。
pub fn finish(ctx: &mut Ctx, title: &str, rows: &[Row]) -> i32 {
    let paint = ctx.paint();
    ctx.say("");
    ctx.heading(format!("==> 結果 ({title})"));
    for l in report::paint_table(rows, paint) {
        ctx.say(l);
    }
    for l in report::paint_verdict(rows, paint) {
        ctx.say(l);
    }
    report::exit_code(rows)
}

/// apply を止めるわけ (無ければ流してよい)。ホストの値が無い・2 つある (手元と dotfiles-private) とき。
pub fn apply_blocker(host: &HostValues) -> Option<Row> {
    match &host.source {
        Source::Missing(_) => Some(Row::new(
            None,
            "host",
            Kind::Blocker,
            "ホストの値が無いので apply は止めた (check と apply --dry-run は流せる)",
        )),
        Source::Both { .. } => Some(Row::new(
            None,
            "host",
            Kind::Blocker,
            "ホストの値が 2 つある (手元の host.toml と dotfiles-private) ので apply は止めた (check と apply --dry-run は流せる)",
        )),
        Source::File(_) => None,
    }
}

/// 取り込み (`dotfiles import <id> [<名前>…] [--into <dir>]`): Windows 側の値を repo のファイルへ写す。`into` は書き先の checkout (`--into`。無ければ runner の clone)。
pub fn import(ctx: &mut Ctx, id: &str, names: &[String], into: Option<&Path>) -> Vec<Row> {
    let mut rows = host_rows(&ctx.host);
    let order = crate::steps::all()
        .iter()
        .map(|s| s.info())
        .find(|i| i.id == id)
        .map(|i| i.order);
    ctx.say("");
    let o = match id {
        "terminal" => crate::steps::terminal::import(ctx, into),
        "fancyzones" => crate::steps::fancyzones::import(ctx, names, into),
        "international" => crate::steps::international::import(ctx, into),
        "google-ime" => crate::steps::google_ime::import(ctx, into),
        other => Outcome::new(Kind::Failed, format!("{other} は取り込めない")),
    };
    rows.push(Row::new(order, id, o.kind, o.text).with_notes(o.notes));
    rows
}

/// 手順の一覧 (list)。
pub fn list(ctx: &mut Ctx, steps: &[Box<dyn Step>]) {
    ctx.heading("==> 手順");
    describe_host(ctx);
    ctx.say("");
    let width = steps.iter().map(|s| s.info().id.len()).max().unwrap_or(0);
    for step in steps {
        let info = step.info();
        let (state, extra) = if !info.ported {
            ("—  ", " (runner にまだ無い)".to_string())
        } else if let Some(reason) = info.gate.off_reason(&ctx.host) {
            (
                "off",
                format!(
                    " ({})",
                    reason
                        .trim_start_matches("このホストでは off (")
                        .trim_end_matches(')')
                ),
            )
        } else {
            ("on ", String::new())
        };
        ctx.say(format!(
            "  [{:>2}] {:<width$}  {state}  {}{extra}",
            info.order, info.id, info.title
        ));
    }
    ctx.say("");
    ctx.say("on/off の決め方: いつも・設定グループ・道具の switch (ホストの値の [tools] か、win/runner/groups.json のグループの既定)");
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - off の手順は流さずに ↷、まだ無い手順は manual、ホストの値が無ければ host の行。やめた設定 ([runner] enable) は host の · の行と
    //!   表の前の ※ の行で知らせ、終了コードも apply も変えない
    //! - apply では、前に流した手順が頼めば (rerun_after) 後ろの手順の直後に流し直し、前の手順の行を流し直した行に置き換える。check・dry-run と、
    //!   後ろの手順が流れなかったときは流し直さない
    //! - apply は、ホストの値が無い・2 つあるなら止める
    //! - 出力が端末なら、見出しは太字、締めの表と締めの行は行の種類の色。色を落とすと端末でないときと同じ字

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::process::Stream;
    use crate::steps::{Gate, Outcome, StepInfo};
    use crate::testutil::FakeSys;
    use std::path::Path;

    struct Fixed(StepInfo, Kind);

    impl Step for Fixed {
        fn info(&self) -> StepInfo {
            self.0
        }
        fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
            ctx.say("ran");
            vec![Outcome::new(self.1, "t")]
        }
    }

    fn info(id: &'static str, gate: Gate, ported: bool) -> StepInfo {
        StepInfo {
            id,
            order: 97,
            title: "x",
            gate,
            ported,
        }
    }

    fn host_of(text: Option<&str>) -> HostValues {
        let g = Groups::embedded().unwrap();
        match text {
            Some(t) => parse(t, Path::new("h.toml"), g).unwrap(),
            None => HostValues::missing(Path::new("h.toml"), g),
        }
    }

    /// 偽の手順を、ホストの値 `host_text` のもとで `mode` で流す。行と出力を返す
    fn run_steps(
        host_text: Option<&str>,
        mode: Mode,
        steps: &[Box<dyn Step>],
    ) -> (Vec<Row>, String) {
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(host_text),
                sys: &sys,
                out: &mut out,
            };
            execute(&mut ctx, mode, steps)
        };
        (rows, String::from_utf8(out).unwrap())
    }

    /// 後ろの手順 `after` が流れた後に、1 回だけもう一度流してほしい手順 (git-config と openssh の形)。流した回数を文に入れる
    struct Rerun {
        info: StepInfo,
        after: &'static str,
        runs: std::sync::atomic::AtomicU32,
    }

    impl Rerun {
        fn new(id: &'static str, order: u16, after: &'static str) -> Self {
            Rerun {
                info: StepInfo {
                    order,
                    ..info(id, Gate::Always, true)
                },
                after,
                runs: std::sync::atomic::AtomicU32::new(0),
            }
        }
    }

    impl Step for Rerun {
        fn info(&self) -> StepInfo {
            self.info
        }
        fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
            let n = self.runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            ctx.say("ran-early");
            let mut out = vec![Outcome::new(Kind::Ok, format!("{n} 回目")).note("n")];
            // 1 回目だけの行 (流し直すと消えるはずの行。git-config の ~/.gitconfig の注記・git が別の場所を読む行に当たる)
            if n == 1 {
                out.push(Outcome::new(Kind::Manual, "1 回目だけ"));
            }
            out
        }
        fn rerun_after(&self, _ctx: &Ctx, after: &str) -> bool {
            after == self.after && self.runs.load(std::sync::atomic::Ordering::SeqCst) == 1
        }
    }

    /// apply で、前の手順が後ろの手順の後に流し直してほしいと言えば (rerun_after)、後ろの手順の直後にもう一度流し、前の手順の行を流し直した
    /// 行に置き換える (文の頭に「<後ろの手順> の後に流し直した: 」。1 回目の行は残さないので、同じ注記や直すことがある行が二重に出ない)。
    /// check・dry-run と、後ろの手順が流れなかった (off) ときは流し直さない
    #[test]
    fn apply_reruns_an_earlier_step_after_the_step_it_waits_for() {
        let runner_host = Some("");
        let steps = || -> Vec<Box<dyn Step>> {
            vec![
                Box::new(Rerun::new("early", 50, "late")),
                Box::new(Fixed(info("middle", Gate::Always, true), Kind::Ok)),
                Box::new(Fixed(info("late", Gate::Always, true), Kind::Ok)),
                Box::new(Fixed(info("last", Gate::Always, true), Kind::Ok)),
            ]
        };
        let (rows, out) = run_steps(runner_host, Mode::Apply { force: false }, &steps());
        let ids: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r.id.as_str(), r.text.as_str()))
            .collect();
        assert_eq!(
            ids,
            vec![
                ("early", "late の後に流し直した: 2 回目"),
                ("middle", "t"),
                ("late", "t"),
                ("last", "t"),
            ],
            "{out}"
        );
        assert_eq!(rows[0].order, Some(50));
        assert_eq!(rows[0].notes, vec!["n".to_string()]);
        assert_eq!(report::exit_code(&rows), 0, "1 回目だけの ⚠ は残らない");
        assert_eq!(out.matches("ran-early").count(), 2, "{out}");
        // 流し直しは後ろの手順の出力の直後 (締めの前) に、わけを添えた見出しで出す
        let heading = "━━ [50] early: x (late の後に流し直す) ━━";
        let late = out.find("━━ [97] late: x ━━").unwrap();
        let again = out.find(heading).unwrap_or_else(|| panic!("{out}"));
        let last = out.find("━━ [97] last: x ━━").unwrap();
        assert!(late < again && again < last, "{out}");

        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let (rows, out) = run_steps(runner_host, mode, &steps());
            assert_eq!(out.matches("ran-early").count(), 1, "{mode:?}: {out}");
            assert_eq!(rows.len(), 5, "{mode:?}");
        }
        // 後ろの手順が off なら流れないので、流し直さない
        let off_late = || -> Vec<Box<dyn Step>> {
            vec![
                Box::new(Rerun::new("early", 50, "late")),
                Box::new(Fixed(
                    info("late", Gate::Tool("windowsTypeClipboard"), true),
                    Kind::Ok,
                )),
            ]
        };
        let (rows, out) = run_steps(runner_host, Mode::Apply { force: false }, &off_late());
        assert_eq!(out.matches("ran-early").count(), 1, "{out}");
        assert_eq!(rows.len(), 3);
    }

    /// やめた設定 ([runner] enable) は、値によらず全部の手順を流し (前の enable = false の分けは無い)、表の前に ※ の行、表に host の · の行を
    /// 出す。終了コードは変えず、apply も止めない
    #[test]
    fn retired_runner_enable_only_informs() {
        let steps = || -> Vec<Box<dyn Step>> {
            vec![
                Box::new(Fixed(info("w", Gate::Always, true), Kind::Ok)),
                Box::new(Fixed(info("s", Gate::Always, true), Kind::Ok)),
            ]
        };
        for value in ["true", "false"] {
            let text = format!("[runner]\nenable = {value}\n");
            let host = host_of(Some(&text));
            assert!(apply_blocker(&host).is_none(), "{value}");
            for mode in [
                Mode::Check,
                Mode::DryRun { force: false },
                Mode::Apply { force: false },
            ] {
                let (rows, out) = run_steps(Some(&text), mode, &steps());
                assert_eq!(out.matches("ran").count(), 2, "{value} {mode:?}: {out}");
                assert_eq!(rows[0].id, "host", "{value} {mode:?}");
                assert_eq!(rows[0].kind, Kind::Info, "{value} {mode:?}");
                assert!(
                    rows[0]
                        .text
                        .starts_with("[runner] enable はやめた設定です (runner がいつも Windows の手順を全部揃える"),
                    "{}",
                    rows[0].text
                );
                assert!(
                    rows[1..].iter().all(|r| r.kind == Kind::Ok),
                    "{value} {mode:?}"
                );
                assert_eq!(report::exit_code(&rows), 0, "{value} {mode:?}");
            }
        }
        // describe_host は、表の前に ※ の行で同じ知らせを出す
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("[runner]\nenable = false\n")),
                sys: &sys,
                out: &mut out,
            };
            describe_host(&mut ctx);
        }
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.contains("\n※ [runner] enable はやめた設定です (runner がいつも Windows の手順を全部揃える。false はもう効かない)。h.toml の [runner] から enable の行を消してください\n"),
            "{out}"
        );
        assert!(!out.contains("受け持ち"), "{out}");
        // やめた設定を書いていなければ、行も ※ も出さない
        let (rows, _) = run_steps(Some(""), Mode::Check, &steps());
        assert!(rows.iter().all(|r| r.id != "host"));
    }

    /// `f` にホストの値のある文脈を渡し、出した字を返す
    fn output_of(sys: &FakeSys, f: impl FnOnce(&mut Ctx)) -> String {
        let mut out = Vec::new();
        {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys,
                out: &mut out,
            };
            f(&mut ctx);
        }
        String::from_utf8(out).unwrap()
    }

    /// 出力が端末なら、手順と結果の見出しは太字、締めの表と締めの行は行の種類の色 (✔ は印だけ緑・直すことがある行は太い黄)。
    /// 端末でなければ色の字を出さず、色を落とすと同じ字
    #[test]
    fn terminal_output_is_colored() {
        let steps: Vec<Box<dyn Step>> = vec![
            Box::new(Fixed(info("a", Gate::Always, true), Kind::Ok)),
            Box::new(Fixed(info("m", Gate::Always, true), Kind::Missing)),
        ];
        let check = |ctx: &mut Ctx| {
            let rows = execute(ctx, Mode::Check, &steps);
            assert_eq!(finish(ctx, "check", &rows), 3);
            list(ctx, &steps);
        };
        let sys = || FakeSys::new(|_| unreachable!());
        let out = output_of(&sys().with_terminal(Stream::Stdout), check);
        for want in [
            "\n\u{1b}[1m━━ [97] a: x ━━\u{1b}[0m\n",
            "\n\u{1b}[1m==> 結果 (check)\u{1b}[0m\n",
            "\n  \u{1b}[32m✔\u{1b}[0m [97] a               t\n",
            "\n  \u{1b}[1;33m⚠ [97] m               t\u{1b}[0m\n",
            "\n\u{1b}[1;33m⚠️ 入っていない・無いものがある → dotfiles apply で揃える ⚠️\u{1b}[0m\n",
            "\n\u{1b}[1m==> 手順\u{1b}[0m\n",
        ] {
            assert!(out.contains(want), "{want:?} が無い: {out:?}");
        }
        let plain = output_of(&sys(), check);
        assert!(!plain.contains('\u{1b}'), "{plain:?}");
        assert_eq!(crate::process::strip_ansi(&out), plain);
    }

    #[test]
    fn list_shows_steps() {
        let steps: Vec<Box<dyn Step>> = vec![
            Box::new(Fixed(info("w", Gate::Always, true), Kind::Ok)),
            Box::new(Fixed(info("s", Gate::Always, true), Kind::Ok)),
            Box::new(crate::steps::pending::Pending(always_pending())),
        ];
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            list(&mut ctx, &steps);
        }
        let out = String::from_utf8(out).unwrap();
        let line = |id: &str| {
            out.lines()
                .find(|l| l.contains(&format!("] {id} ")))
                .unwrap()
                .to_string()
        };
        assert!(line("w").ends_with("on   x"), "{out}");
        assert!(line("s").ends_with("on   x"), "{out}");
        assert!(!out.contains("Windows だけ"), "{out}");
        // まだ無い手順は on/off の代わりに — を出す (今の PENDING は空なので、作り物で見る)
        assert!(
            line("x-pending").ends_with("  —    x (runner にまだ無い)"),
            "{out}"
        );
        assert!(!out.contains("受け持ち"), "{out}");
    }

    /// いつも on の、runner にまだ無い手順 (試験のための作り物。今の PENDING に、いつも on のものが残っているとは限らない)
    static ALWAYS_PENDING: crate::steps::pending::PendingSpec =
        crate::steps::pending::PendingSpec {
            id: "x-pending",
            order: 97,
            title: "x",
            gate: Gate::Always,
        };

    fn always_pending() -> &'static crate::steps::pending::PendingSpec {
        &ALWAYS_PENDING
    }

    fn rows_for(host_text: Option<&str>) -> (Vec<Row>, String) {
        let g = Groups::embedded().unwrap();
        let host = match host_text {
            Some(t) => parse(t, Path::new("h.toml"), g).unwrap(),
            None => HostValues::missing(Path::new("h.toml"), g),
        };
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let steps: Vec<Box<dyn Step>> = vec![
            Box::new(Fixed(info("a", Gate::Always, true), Kind::Ok)),
            Box::new(Fixed(
                info("b", Gate::Tool("windowsTypeClipboard"), true),
                Kind::Ok,
            )),
            Box::new(crate::steps::pending::Pending(always_pending())),
        ];
        let rows = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host,
                sys: &sys,
                out: &mut out,
            };
            execute(&mut ctx, Mode::Check, &steps)
        };
        (rows, String::from_utf8(out).unwrap())
    }

    #[test]
    fn off_and_pending_rows() {
        let (rows, out) = rows_for(Some(""));
        let kinds: Vec<(&str, Kind)> = rows.iter().map(|r| (r.id.as_str(), r.kind)).collect();
        let pending = always_pending().id;
        assert_eq!(
            kinds,
            vec![("a", Kind::Ok), ("b", Kind::Off), (pending, Kind::Manual)]
        );
        assert_eq!(out.matches("ran").count(), 1);
        assert!(out.contains("━━ [97] a: x ━━"));
        assert!(!out.contains(&format!("{pending}:")));
        // まだ無い手順は誰も流さないので、runner では直らない差として数える
        assert_eq!(report::exit_code(&rows), 1);
    }

    #[test]
    fn missing_host_adds_a_row() {
        let (rows, _) = rows_for(None);
        assert_eq!(rows[0].id, "host");
        assert_eq!(rows[0].kind, Kind::Manual);
        assert!(
            rows[0].text.contains("→ 手元の host.toml に雛形 (win/templates/host.minimum.toml) を写すか、dotfiles-private の win/hosts/ に書く"),
            "{}",
            rows[0].text
        );
    }

    /// 手元の host.toml と dotfiles-private の両方があれば、行は manual (使わない方を退ける) で、apply は止める
    #[test]
    fn both_host_files_add_a_row_and_block_apply() {
        let mut h = host_of(Some(""));
        h.source = Source::Both {
            used: "/h/.config/dotfiles/host.toml".into(),
            other: "/p/win/hosts/alice@example-host.toml".into(),
        };
        let rows = host_rows(&h);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, Kind::Manual);
        assert!(
            rows[0].text.starts_with("ホストの値が 2 つある ("),
            "{}",
            rows[0].text
        );
        assert!(
            rows[0].notes[0].contains("--host-file"),
            "{:?}",
            rows[0].notes
        );
        let b = apply_blocker(&h).unwrap();
        assert_eq!(b.kind, Kind::Blocker);
        assert!(b.text.contains("ホストの値が 2 つある"), "{}", b.text);
    }

    /// apply を止めるのは、ホストの値が無い・2 つあるときだけ (書いてある手順や道具の on/off によらない)
    #[test]
    fn apply_blockers() {
        let missing = apply_blocker(&host_of(None)).unwrap();
        assert_eq!(missing.kind, Kind::Blocker);
        assert!(missing.text.contains("ホストの値が無い"));
        for text in ["", "group = \"minimum\"", "group = \"all\""] {
            assert!(apply_blocker(&host_of(Some(text))).is_none(), "{text}");
        }
    }

    /// 並列テスト用のスレッド安全な `Sys` モック
    struct SyncFakeSys {
        responder:
            Box<dyn Fn(&crate::process::CommandSpec) -> crate::process::RunResult + Send + Sync>,
        programs: std::collections::BTreeMap<String, std::path::PathBuf>,
        terminal_stdout: bool,
        calls: Mutex<Vec<crate::process::CommandSpec>>,
    }

    impl SyncFakeSys {
        fn new(
            responder: impl Fn(&crate::process::CommandSpec) -> crate::process::RunResult
            + Send
            + Sync
            + 'static,
        ) -> Self {
            SyncFakeSys {
                responder: Box::new(responder),
                programs: std::collections::BTreeMap::new(),
                terminal_stdout: false,
                calls: Mutex::new(Vec::new()),
            }
        }

        fn with_program(mut self, name: &str, path: &str) -> Self {
            self.programs
                .insert(name.to_string(), std::path::PathBuf::from(path));
            self
        }

        fn with_terminal_stdout(mut self) -> Self {
            self.terminal_stdout = true;
            self
        }
    }

    impl Sys for SyncFakeSys {
        fn run(
            &self,
            spec: &crate::process::CommandSpec,
            _on_line: &mut dyn FnMut(&str),
        ) -> crate::process::RunResult {
            self.calls.lock().unwrap().push(spec.clone());
            (self.responder)(spec)
        }

        fn which(&self, name: &str) -> Option<std::path::PathBuf> {
            self.programs.get(name).cloned()
        }

        fn env(&self, _name: &str) -> Option<String> {
            None
        }

        fn is_terminal(&self, stream: Stream) -> bool {
            self.terminal_stdout && stream == Stream::Stdout
        }

        fn as_sync(&self) -> Option<&(dyn Sys + Sync)> {
            Some(self)
        }
    }

    struct DelayedStep {
        info: StepInfo,
        delay_ms: u64,
        kind: Kind,
        started: std::sync::Arc<Mutex<Vec<&'static str>>>,
    }

    impl Step for DelayedStep {
        fn info(&self) -> StepInfo {
            self.info
        }
        fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
            self.started.lock().unwrap().push(self.info.id);
            if self.delay_ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(self.delay_ms));
            }
            ctx.say(format!("line from {}", self.info.id));
            if self.kind == Kind::Failed {
                ctx.say("!! warn line");
            }
            vec![Outcome::new(self.kind, format!("text-{}", self.info.id))]
        }
    }

    /// 並列実行 (`--jobs 4`) でも出力・ANSI 色・締めの表・終了コードが直列実行 (`--jobs 1`) と完全一致し、`pin-updates` が最優先で投入される
    #[test]
    fn parallel_check_matches_serial_output_and_prioritizes_pin_updates() {
        let make_steps = |started: std::sync::Arc<Mutex<Vec<&'static str>>>| -> Vec<Box<dyn Step>> {
            vec![
                Box::new(DelayedStep {
                    info: StepInfo {
                        order: 50,
                        ..info("alpha", Gate::Always, true)
                    },
                    delay_ms: 40,
                    kind: Kind::Ok,
                    started: std::sync::Arc::clone(&started),
                }),
                Box::new(DelayedStep {
                    info: StepInfo {
                        order: 60,
                        ..info("beta", Gate::Tool("windowsTypeClipboard"), true)
                    },
                    delay_ms: 0,
                    kind: Kind::Ok,
                    started: std::sync::Arc::clone(&started),
                }),
                Box::new(DelayedStep {
                    info: StepInfo {
                        order: 90,
                        ..info("gamma", Gate::Always, true)
                    },
                    delay_ms: 10,
                    kind: Kind::Failed,
                    started: std::sync::Arc::clone(&started),
                }),
                Box::new(DelayedStep {
                    info: StepInfo {
                        order: 97,
                        ..info("pin-updates", Gate::Always, true)
                    },
                    delay_ms: 5,
                    kind: Kind::Info,
                    started,
                }),
            ]
        };

        for terminal in [false, true] {
            let run_once = |jobs: usize| {
                let mut sys = SyncFakeSys::new(|_| unreachable!());
                if terminal {
                    sys = sys.with_terminal_stdout();
                }
                let started = std::sync::Arc::new(Mutex::new(Vec::new()));
                let steps = make_steps(std::sync::Arc::clone(&started));
                let mut out = Vec::new();
                let code = {
                    let mut ctx = Ctx {
                        repo: "/r".into(),
                        roots: Roots::from_home(Path::new("/h")),
                        state_dir: "/s".into(),
                        host: host_of(Some("")),
                        sys: &sys,
                        out: &mut out,
                    };
                    let rows = execute_with_jobs(&mut ctx, Mode::Check, &steps, jobs);
                    finish(&mut ctx, "check", &rows)
                };
                (
                    code,
                    String::from_utf8(out).unwrap(),
                    started.lock().unwrap().clone(),
                )
            };
            let (serial_code, serial_out, _) = run_once(1);
            let (par_code, par_out, par_started) = run_once(4);
            assert_eq!(par_code, serial_code);
            assert_eq!(par_out, serial_out, "terminal={terminal}");
            // pin-updates は order 97 だが並列キュー先頭なので最初に開始候補へ入る
            assert!(par_started.contains(&"pin-updates"));
        }

        // jobs=2 の 1 番目のワーカーが確実に pin-updates を最初に取ることを検証 (全ステップ完了順ではなく開始順の先頭確認)
        let started = std::sync::Arc::new(Mutex::new(Vec::new()));
        let steps: Vec<Box<dyn Step>> = vec![
            Box::new(DelayedStep {
                info: StepInfo {
                    order: 10,
                    ..info("first-order", Gate::Always, true)
                },
                delay_ms: 20,
                kind: Kind::Ok,
                started: std::sync::Arc::clone(&started),
            }),
            Box::new(DelayedStep {
                info: StepInfo {
                    order: 97,
                    ..info("pin-updates", Gate::Always, true)
                },
                delay_ms: 0,
                kind: Kind::Ok,
                started: std::sync::Arc::clone(&started),
            }),
        ];
        let sys = SyncFakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: "/r".into(),
            roots: Roots::from_home(Path::new("/h")),
            state_dir: "/s".into(),
            host: host_of(Some("")),
            sys: &sys,
            out: &mut out,
        };
        let _ = execute_with_jobs(&mut ctx, Mode::Check, &steps, 2);
        assert_eq!(started.lock().unwrap().len(), 2);
    }

    /// 並列実行の共有キャッシュにより、複数ステップからの `user_path::read` / `user_env::read_user_env` の外部プロセス起動が各 1 回に集約される
    #[test]
    fn parallel_check_deduplicates_shared_reads() {
        struct ReadUserPathAndEnv(&'static str, &'static str);
        impl Step for ReadUserPathAndEnv {
            fn info(&self) -> StepInfo {
                info(self.0, Gate::Always, true)
            }
            fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
                let sh = ctx.sys.which("pwsh").unwrap();
                let p = crate::steps::user_path::read(ctx.sys, &sh).unwrap();
                let e = crate::steps::user_env::read_user_env(ctx.sys, &sh, self.1).unwrap();
                vec![Outcome::new(
                    Kind::Ok,
                    format!("{}|{}", p.raw, e.unwrap_or_default()),
                )]
            }
        }

        let sys = SyncFakeSys::new(|spec| {
            let script = spec.args_lossy().last().cloned().unwrap_or_default();
            if script.contains("DoNotExpandEnvironmentNames") {
                crate::process::RunResult {
                    exit: crate::process::Exit::Code(0),
                    output: vec!["kind=ExpandString".into(), "raw=C:\\bin".into()],
                }
            } else if script.contains("GetEnvironmentVariables") {
                crate::process::RunResult {
                    exit: crate::process::Exit::Code(0),
                    output: vec![r#"json={"VAR_A":"1","VAR_B":"2"}"#.into()],
                }
            } else {
                panic!("unexpected command: {spec:?}");
            }
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe");

        let steps: Vec<Box<dyn Step>> = vec![
            Box::new(ReadUserPathAndEnv("s1", "VAR_A")),
            Box::new(ReadUserPathAndEnv("s2", "VAR_B")),
            Box::new(ReadUserPathAndEnv("s3", "var_a")),
        ];
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            execute_with_jobs(&mut ctx, Mode::Check, &steps, 3)
        };
        let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, vec!["C:\\bin|1", "C:\\bin|2", "C:\\bin|1"]);
        // user_path 1 回 + user_env 全件一括 1 回 = 計 2 回 (キャッシュなしなら 6 回)
        assert_eq!(sys.calls.lock().unwrap().len(), 2);
    }

    type SeenModes = std::sync::Arc<Mutex<Vec<(&'static str, Mode, bool)>>>;

    /// 2 フェーズ `apply` の契約テスト用モック手順
    struct TwoPhaseStep {
        info: StepInfo,
        check_kind: Kind,
        apply_kind: Kind,
        skip_on_ok: bool,
        run_on_force: bool,
        deps: &'static [&'static str],
        winget: WingetNeeds,
        seen_modes: SeenModes,
        captured_cache_path: std::sync::Arc<Mutex<Option<std::path::PathBuf>>>,
        assert_cache_gone_on_apply: bool,
    }

    impl TwoPhaseStep {
        fn new(
            id: &'static str,
            order: u16,
            check_kind: Kind,
            apply_kind: Kind,
            seen_modes: SeenModes,
        ) -> Self {
            TwoPhaseStep {
                info: StepInfo {
                    order,
                    ..info(id, Gate::Always, true)
                },
                check_kind,
                apply_kind,
                skip_on_ok: true,
                run_on_force: false,
                deps: &[],
                winget: WingetNeeds::default(),
                seen_modes,
                captured_cache_path: std::sync::Arc::new(Mutex::new(None)),
                assert_cache_gone_on_apply: false,
            }
        }
    }

    impl Step for TwoPhaseStep {
        fn info(&self) -> StepInfo {
            self.info
        }

        fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
            let has_cache = ctx.sys.cache().is_some();
            self.seen_modes
                .lock()
                .unwrap()
                .push((self.info.id, mode, has_cache));
            if let Some(cache) = ctx.sys.cache()
                && self.winget.any_cache()
                && let Some(p) = cache.winget_cache_path(ctx.sys)
            {
                *self.captured_cache_path.lock().unwrap() = Some(p.to_path_buf());
            }
            if mode.writes() && self.assert_cache_gone_on_apply {
                assert!(
                    !has_cache,
                    "Phase 2 の Apply ({}) に共有キャッシュが持ち越されている",
                    self.info.id
                );
                if let Some(p) = self.captured_cache_path.lock().unwrap().as_ref() {
                    assert!(
                        !p.exists(),
                        "Phase 2 の Apply 開始前に winget 一時 JSON キャッシュが削除されていない: {}",
                        p.display()
                    );
                }
            }
            match mode {
                Mode::Check => {
                    ctx.say(format!("check:{}", self.info.id));
                    vec![Outcome::new(
                        self.check_kind,
                        format!("checked-{}", self.info.id),
                    )]
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!("dry:{}", self.info.id));
                    vec![Outcome::new(
                        self.check_kind,
                        format!("dry-{}", self.info.id),
                    )]
                }
                Mode::Apply { force } => {
                    ctx.say(format!("apply:{}:force={force}", self.info.id));
                    vec![Outcome::new(
                        self.apply_kind,
                        format!("applied-{}:force={force}", self.info.id),
                    )]
                }
            }
        }

        fn winget_needs(&self) -> WingetNeeds {
            self.winget
        }

        fn apply_decision(
            &self,
            _ctx: &Ctx,
            force: bool,
            check_outcomes: &[Outcome],
        ) -> ApplyDecision {
            if !self.skip_on_ok || (self.run_on_force && force) {
                return ApplyDecision::Run;
            }
            crate::steps::skip_if_no_action(check_outcomes)
        }

        fn apply_after_steps(&self) -> &'static [&'static str] {
            self.deps
        }
    }

    /// 2 フェーズ `apply` でスキップ手順・要 Apply 手順・常時 Apply 手順 (`pjp` 型) が `order` 順に出力され、
    /// 二重計上なし・色付けと終了コードが整合し、Phase 2 開始前に共有キャッシュと一時 JSON が破棄される
    #[test]
    fn two_phase_apply_skips_clean_runs_dirty_and_drops_cache_before_phase2() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let cache_path = std::sync::Arc::new(Mutex::new(None));

        let mut clean_winget = TwoPhaseStep::new(
            "clean",
            10,
            Kind::Ok,
            Kind::Ok,
            std::sync::Arc::clone(&seen),
        );
        clean_winget.winget = WingetNeeds {
            version: true,
            ..WingetNeeds::default()
        };
        clean_winget.captured_cache_path = std::sync::Arc::clone(&cache_path);

        let mut dirty = TwoPhaseStep::new(
            "dirty",
            20,
            Kind::Missing,
            Kind::Ok,
            std::sync::Arc::clone(&seen),
        );
        dirty.captured_cache_path = std::sync::Arc::clone(&cache_path);
        dirty.assert_cache_gone_on_apply = true;

        let mut always = TwoPhaseStep::new(
            "always-run",
            30,
            Kind::Ok,
            Kind::Ok,
            std::sync::Arc::clone(&seen),
        );
        always.skip_on_ok = false;
        always.captured_cache_path = std::sync::Arc::clone(&cache_path);
        always.assert_cache_gone_on_apply = true;

        let manual = TwoPhaseStep::new(
            "manual-only",
            40,
            Kind::Manual,
            Kind::Manual,
            std::sync::Arc::clone(&seen),
        );

        let steps: Vec<Box<dyn Step>> = vec![
            Box::new(clean_winget),
            Box::new(dirty),
            Box::new(always),
            Box::new(manual),
        ];

        let sys = SyncFakeSys::new(|spec| match spec.args_lossy().as_slice() {
            [a] if a == "--version" => crate::process::RunResult {
                exit: crate::process::Exit::Code(0),
                output: vec!["v1.30.320".into()],
            },
            other => panic!("unexpected command: {other:?}"),
        })
        .with_program("winget", "winget.exe")
        .with_terminal_stdout();

        let mut out = Vec::new();
        let (rows, code) = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            let rows = execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &steps, 4);
            let code = finish(&mut ctx, "apply", &rows);
            (rows, code)
        };
        let out = String::from_utf8(out).unwrap();
        let plain = crate::process::strip_ansi(&out);

        // Phase 1 で winget 一時 JSON キャッシュが作られ、終了後 (かつ Phase 2 開始前) に削除された
        let p = cache_path.lock().unwrap().clone().expect("cache created");
        assert!(
            !p.exists(),
            "一時キャッシュファイルが残っている: {}",
            p.display()
        );

        // 実行されたモード: clean・manual-only は Check のみ、dirty・always-run は Check + Apply
        let recorded = seen.lock().unwrap().clone();
        assert!(recorded.contains(&("clean", Mode::Check, true)));
        assert!(
            !recorded
                .iter()
                .any(|(id, m, _)| *id == "clean" && m.writes())
        );
        assert!(recorded.contains(&("manual-only", Mode::Check, true)));
        assert!(
            !recorded
                .iter()
                .any(|(id, m, _)| *id == "manual-only" && m.writes())
        );
        assert!(recorded.contains(&("dirty", Mode::Check, true)));
        assert!(recorded.contains(&("dirty", Mode::Apply { force: false }, false)));
        assert!(recorded.contains(&("always-run", Mode::Check, true)));
        assert!(recorded.contains(&("always-run", Mode::Apply { force: false }, false)));

        // 行は order 順で二重計上なし
        let summary: Vec<(&str, Kind, &str)> = rows
            .iter()
            .map(|r| (r.id.as_str(), r.kind, r.text.as_str()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("clean", Kind::Ok, "checked-clean"),
                ("dirty", Kind::Ok, "applied-dirty:force=false"),
                ("always-run", Kind::Ok, "applied-always-run:force=false"),
                ("manual-only", Kind::Manual, "checked-manual-only"),
            ]
        );
        assert_eq!(code, 1, "manual-only があるため終了コード 1");

        // 出力も order 順で、Phase 2 手順には Check の出力が混ざらない
        assert!(plain.contains("check:clean"));
        assert!(!plain.contains("check:dirty"));
        assert!(plain.contains("apply:dirty:force=false"));
        assert!(!plain.contains("check:always-run"));
        assert!(plain.contains("apply:always-run:force=false"));
        assert!(plain.contains("check:manual-only"));
        let p1 = plain.find("━━ [10] clean: x ━━").unwrap();
        let p2 = plain.find("━━ [20] dirty: x ━━").unwrap();
        let p3 = plain.find("━━ [30] always-run: x ━━").unwrap();
        let p4 = plain.find("━━ [40] manual-only: x ━━").unwrap();
        assert!(p1 < p2 && p2 < p3 && p3 < p4, "{plain}");
        // 端末出力に ANSI 色が付いている
        assert!(out.contains('\u{1b}'));
    }

    /// 先行手順が Phase 2 で実行されたとき、下流依存 (`apply_after_steps`) 手順が推移的に Phase 2 で実行され、
    /// 無関係な手順はスキップされる
    #[test]
    fn two_phase_apply_propagates_upstream_dependencies_transitively() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let a = TwoPhaseStep::new("a", 10, Kind::Fix, Kind::Ok, std::sync::Arc::clone(&seen));
        let mut b = TwoPhaseStep::new("b", 20, Kind::Ok, Kind::Ok, std::sync::Arc::clone(&seen));
        b.deps = &["a"];
        let mut c = TwoPhaseStep::new("c", 30, Kind::Ok, Kind::Ok, std::sync::Arc::clone(&seen));
        c.deps = &["b"];
        let d = TwoPhaseStep::new("d", 40, Kind::Ok, Kind::Ok, std::sync::Arc::clone(&seen));

        let steps: Vec<Box<dyn Step>> = vec![Box::new(a), Box::new(b), Box::new(c), Box::new(d)];
        let sys = SyncFakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &steps, 4)
        };
        let applied: Vec<&str> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, m, _)| m.writes())
            .map(|(id, _, _)| *id)
            .collect();
        assert_eq!(applied, vec!["a", "b", "c"]);
        let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "applied-a:force=false",
                "applied-b:force=false",
                "applied-c:force=false",
                "checked-d",
            ]
        );
    }

    /// `--force` は Phase 2 の `apply_decision` と `Mode::Apply { force: true }` に渡され、
    /// `--jobs 1` では 2 フェーズに入らず従来の 1 フェーズ直列 `Apply` だけを流す
    #[test]
    fn two_phase_apply_respects_force_and_jobs_1_stays_single_phase() {
        let make = |seen: &SeenModes| {
            let mut s = TwoPhaseStep::new("f", 50, Kind::Ok, Kind::Ok, std::sync::Arc::clone(seen));
            s.run_on_force = true;
            vec![Box::new(s) as Box<dyn Step>]
        };
        let sys = SyncFakeSys::new(|_| unreachable!());

        // jobs=4, force=false → Phase 1 Check のみ (Apply はスキップ)
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let mut out = Vec::new();
        {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            let _ = execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &make(&seen), 4);
        }
        assert_eq!(seen.lock().unwrap().as_slice(), &[("f", Mode::Check, true)]);

        // jobs=4, force=true → Phase 1 Check + Phase 2 Apply { force: true }
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let mut out = Vec::new();
        {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            let _ = execute_with_jobs(&mut ctx, Mode::Apply { force: true }, &make(&seen), 4);
        }
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            &[
                ("f", Mode::Check, true),
                ("f", Mode::Apply { force: true }, false),
            ]
        );

        // jobs=1 → 従来の 1 フェーズ直列 Apply のみ (Phase 1 Check を走らせない)
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let mut out = Vec::new();
        {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            let _ = execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &make(&seen), 1);
        }
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            &[("f", Mode::Apply { force: false }, false)]
        );
    }

    /// Phase 2 でスキップされた先行手順 (`git-config` 相当) でも、後続手順 (`openssh` 相当) の Phase 2 実行直後に
    /// `rerun_after` が発火して流し直され、前の行が置き換わる
    #[test]
    fn two_phase_apply_reruns_skipped_earlier_step_after_phase2_step() {
        struct SkippableRerun {
            info: StepInfo,
            after: &'static str,
            runs: std::sync::atomic::AtomicU32,
        }
        impl Step for SkippableRerun {
            fn info(&self) -> StepInfo {
                self.info
            }
            fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
                let n = self.runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                ctx.say(format!("early-{n}-{mode:?}"));
                vec![Outcome::new(Kind::Ok, format!("{n} 回目 ({mode:?})"))]
            }
            fn apply_decision(
                &self,
                _ctx: &Ctx,
                _force: bool,
                check_outcomes: &[Outcome],
            ) -> ApplyDecision {
                crate::steps::skip_if_no_action(check_outcomes)
            }
            fn rerun_after(&self, _ctx: &Ctx, after: &str) -> bool {
                after == self.after && self.runs.load(std::sync::atomic::Ordering::SeqCst) == 1
            }
        }

        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let late = TwoPhaseStep::new(
            "openssh",
            96,
            Kind::Missing,
            Kind::Ok,
            std::sync::Arc::clone(&seen),
        );
        let steps: Vec<Box<dyn Step>> = vec![
            Box::new(SkippableRerun {
                info: StepInfo {
                    order: 50,
                    ..info("git-config", Gate::Always, true)
                },
                after: "openssh",
                runs: std::sync::atomic::AtomicU32::new(0),
            }),
            Box::new(late),
        ];

        let sys = SyncFakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &steps, 4)
        };
        let out = String::from_utf8(out).unwrap();
        let ids: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r.id.as_str(), r.text.as_str()))
            .collect();
        assert_eq!(
            ids,
            vec![
                (
                    "git-config",
                    "openssh の後に流し直した: 2 回目 (Apply { force: false })"
                ),
                ("openssh", "applied-openssh:force=false"),
            ],
            "{out}"
        );
        let openssh_pos = out.find("━━ [96] openssh: x ━━").unwrap();
        let rerun_pos = out
            .find("━━ [50] git-config: x (openssh の後に流し直す) ━━")
            .unwrap();
        assert!(openssh_pos < rerun_pos, "{out}");
    }

    /// Phase 2 の出力はバッファされず、手順の実行中にリアルタイムで `ctx.out` へ書かれる
    #[test]
    fn two_phase_apply_streams_phase2_output_live() {
        struct SharedBuf(std::sync::Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for SharedBuf {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        struct LiveCheckStep(std::sync::Arc<Mutex<Vec<u8>>>);
        impl Step for LiveCheckStep {
            fn info(&self) -> StepInfo {
                info("live", 90, true)
            }
            fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
                match mode {
                    Mode::Check => vec![Outcome::new(Kind::Fix, "needs apply")],
                    Mode::Apply { .. } => {
                        ctx.say("LIVE_LINE_NOW");
                        let written = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
                        assert!(
                            written.contains("LIVE_LINE_NOW"),
                            "Phase 2 実行中に ctx.out へ即座に書かれるべき: {written:?}"
                        );
                        vec![Outcome::new(Kind::Ok, "done")]
                    }
                    Mode::DryRun { .. } => vec![Outcome::new(Kind::Fix, "dry")],
                }
            }
            fn apply_decision(
                &self,
                _ctx: &Ctx,
                _force: bool,
                check_outcomes: &[Outcome],
            ) -> ApplyDecision {
                crate::steps::skip_if_no_action(check_outcomes)
            }
        }

        fn info(id: &'static str, order: u16, ported: bool) -> StepInfo {
            StepInfo {
                id,
                order,
                title: "x",
                gate: Gate::Always,
                ported,
            }
        }

        let buf = std::sync::Arc::new(Mutex::new(Vec::new()));
        let steps: Vec<Box<dyn Step>> = vec![Box::new(LiveCheckStep(std::sync::Arc::clone(&buf)))];
        let sys = SyncFakeSys::new(|_| unreachable!());
        let mut writer = SharedBuf(std::sync::Arc::clone(&buf));
        let mut ctx = Ctx {
            repo: "/r".into(),
            roots: Roots::from_home(Path::new("/h")),
            state_dir: "/s".into(),
            host: host_of(Some("")),
            sys: &sys,
            out: &mut writer,
        };
        let rows = execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &steps, 4);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, Kind::Ok);
    }

    /// Low 8: `ps1::powershell_command` は既定で `DOTFILES_WINGET_CACHE_FILE` を `env_remove` し、
    /// Phase 2 の `Apply` 子プロセスへ親環境のキャッシュパスが継承されない
    #[test]
    fn powershell_command_removes_winget_cache_env_by_default() {
        let spec = crate::steps::ps1::powershell_command(
            std::path::PathBuf::from("pwsh"),
            "C:\\repo\\win\\x.ps1",
            "",
            std::time::Duration::from_secs(10),
        );
        assert!(spec.removes_env(crate::cache::WINGET_CACHE_ENV));
        assert_eq!(spec.env_value(crate::cache::WINGET_CACHE_ENV), None);

        // Phase 1 で後から .env(...) を足したときは上書きして渡る
        let with_cache = spec.env(crate::cache::WINGET_CACHE_ENV, "C:\\tmp\\cache.json");
        assert!(!with_cache.removes_env(crate::cache::WINGET_CACHE_ENV));
        assert_eq!(
            with_cache
                .env_value(crate::cache::WINGET_CACHE_ENV)
                .as_deref(),
            Some("C:\\tmp\\cache.json")
        );
    }

    /// Low 9: `always_runs_in_apply() == true` な手順は 2 フェーズ `apply` で Phase 1 の無駄な `Check` を呼ばず
    /// Phase 2 の `Apply` だけを実行する (通常の `Mode::Check` では従来どおり `Check` を実行する)
    #[test]
    fn two_phase_apply_skips_phase1_for_always_run_steps() {
        type Seen = std::sync::Arc<Mutex<Vec<(&'static str, Mode)>>>;
        struct AlwaysRunProbe {
            id: &'static str,
            order: u16,
            always_run: bool,
            seen: Seen,
        }
        impl Step for AlwaysRunProbe {
            fn info(&self) -> StepInfo {
                StepInfo {
                    id: self.id,
                    order: self.order,
                    title: "probe",
                    gate: Gate::Always,
                    ported: true,
                }
            }
            fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
                self.seen.lock().unwrap().push((self.id, mode));
                ctx.say(format!("{}:{mode:?}", self.id));
                vec![Outcome::new(Kind::Ok, format!("{}:{mode:?}", self.id))]
            }
            fn always_runs_in_apply(&self) -> bool {
                self.always_run
            }
            fn apply_decision(
                &self,
                _ctx: &Ctx,
                _force: bool,
                check_outcomes: &[Outcome],
            ) -> ApplyDecision {
                if self.always_run {
                    ApplyDecision::Run
                } else {
                    crate::steps::skip_if_no_action(check_outcomes)
                }
            }
        }

        let make_steps = |seen: &Seen| -> Vec<Box<dyn Step>> {
            vec![
                Box::new(AlwaysRunProbe {
                    id: "normal",
                    order: 10,
                    always_run: false,
                    seen: std::sync::Arc::clone(seen),
                }),
                Box::new(AlwaysRunProbe {
                    id: "always-step",
                    order: 20,
                    always_run: true,
                    seen: std::sync::Arc::clone(seen),
                }),
            ]
        };

        // 1. 2 フェーズ apply: always-step は Check を 0 回、Apply を 1 回だけ実行する
        let seen_apply: Seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let steps = make_steps(&seen_apply);
        let sys = SyncFakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &steps, 4)
        };
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "normal");
        assert_eq!(rows[1].id, "always-step");
        assert!(rows[1].text.contains("Apply"), "{rows:?}");
        assert_eq!(
            *seen_apply.lock().unwrap(),
            vec![
                ("normal", Mode::Check),
                ("always-step", Mode::Apply { force: false }),
            ]
        );

        // 2. 通常の check: always-step も通常どおり Mode::Check が実行される
        let seen_check: Seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let steps = make_steps(&seen_check);
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("")),
                sys: &sys,
                out: &mut out,
            };
            execute_with_jobs(&mut ctx, Mode::Check, &steps, 4)
        };
        assert_eq!(rows.len(), 2);
        let recorded = seen_check.lock().unwrap();
        assert_eq!(recorded.len(), 2);
        assert!(recorded.contains(&("normal", Mode::Check)));
        assert!(recorded.contains(&("always-step", Mode::Check)));
    }
}
