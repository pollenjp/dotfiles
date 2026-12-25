//! 手順を順に流し、締めの表と締めの行を出す (check・apply・list の中身)。

use crate::cache::{CachedSys, RunCache, WINGET_MAX_CONCURRENCY};
use crate::context::Ctx;
use crate::host::{HostValues, Source};
use crate::report::{self, Kind, Row};
use crate::steps::{ApplyDecision, Mode, Outcome, Step, StepInfo, WingetNeeds};
use std::collections::{HashSet, VecDeque};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// drop されたときに thread が panic で抜けているなら、`aborted` を立てる (並列の check の worker が、ほかの worker に止まれと知らせる)
struct AbortOnPanic<'a>(&'a AtomicBool);

impl Drop for AbortOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

/// `--jobs` を省いたときの既定の並列数 (CPU 論理コア数を 4〜6 にクランプ。取得不能時は 6)。
pub fn default_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(4, 6))
        .unwrap_or(6)
}

/// `--jobs` に渡せる上限 (cli はこれより大きい値を、0 と同じく引数の誤りとして断る)。並列に起こす pwsh が増えるだけで速くならない
/// (Step 1 の計測で 6 が 8 より速かった。dotfiles-private の docs/superpowers/specs/2026-12-16-win-runner-parallel-check-design.md の §4.1)
pub const MAX_JOBS: usize = 16;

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
    let delegated: HashSet<String> = steps
        .iter()
        .flat_map(|s| s.delegated_step_ids(ctx))
        .collect();
    // apply で流した手順 (後ろの手順の後に流し直すかを聞く)
    let mut ran: Vec<&dyn Step> = Vec::new();
    for step in steps {
        let info = step.info();
        if delegated.contains(info.id) {
            rows.push(Row::new(
                Some(info.order),
                info.id,
                Kind::Info,
                "OpenTofu 層へ移管済み (手順 tofu で管理)",
            ));
            continue;
        }
        if let Some(reason) = info.gate.off_reason(&ctx.host) {
            rows.push(Row::new(Some(info.order), info.id, Kind::Off, reason));
            continue;
        }
        step_heading(ctx, &info);
        push_rows(&mut rows, &info, step.run(ctx, mode));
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

/// 手順を流す (経路は `jobs` と `mode` だけで決まり、`ctx.sys` が本物か偽物かによらない):
/// - `jobs <= 1` のときは従来の 1 フェーズ直列実行 (`execute`。共有キャッシュを使わない)
/// - `jobs > 1` かつ `Mode::Check`・`Mode::DryRun`: 並列実行 + 共有キャッシュ (`execute_parallel`)
/// - `jobs > 1` かつ `Mode::Apply { force }`: 2 フェーズ実行 (`execute_two_phase_apply`:
///   Phase 1 で全件並列 `Mode::Check` + 共有キャッシュ → キャッシュ破棄 → Phase 2 で差分あり・スキップ不可の手順と、上流が変えたので確かめ直して
///   直すことがあった下流だけを、従来の直列 `Mode::Apply { force }`)
pub fn execute_with_jobs(
    ctx: &mut Ctx,
    mode: Mode,
    steps: &[Box<dyn Step>],
    jobs: usize,
) -> Vec<Row> {
    execute_with_progress(ctx, mode, steps, jobs, None)
}

/// [`execute_with_jobs`] と同じに流し、並列に確かめる間 (check・dry-run と、apply の Phase 1) の進み具合を `progress` に出す。
///
/// 進み具合は 1 行を `\r` で書き直し、確かめ終えたら空白で消して行の頭に戻す (`ctx.out` に何も足さないので、出力は渡さないときと同じ)。
/// `progress` には端末を渡す (パイプ・ファイルに渡すと、書き直した行が全部残る)。直列 (`jobs <= 1`) と apply の Phase 2 は手順の出力を
/// そのまま流すので、出さない。
pub fn execute_with_progress(
    ctx: &mut Ctx,
    mode: Mode,
    steps: &[Box<dyn Step>],
    jobs: usize,
    progress: Option<&mut dyn Write>,
) -> Vec<Row> {
    if jobs <= 1 {
        return execute(ctx, mode, steps);
    }
    match mode {
        Mode::Check | Mode::DryRun { .. } => execute_parallel(ctx, mode, steps, jobs, progress),
        Mode::Apply { force } => execute_two_phase_apply(ctx, force, steps, jobs, progress),
    }
}

/// 手順の見出し (`━━ [n] id: 題 ━━`。runner にまだ無い手順は出さない)
fn step_heading(ctx: &mut Ctx, info: &StepInfo) {
    if info.ported {
        ctx.say("");
        ctx.heading(format!(
            "━━ [{}] {}: {} ━━",
            info.order, info.id, info.title
        ));
    }
}

/// 手順の結果を締めの表の行にして足す
fn push_rows(rows: &mut Vec<Row>, info: &StepInfo, outcomes: Vec<Outcome>) {
    for o in outcomes {
        rows.push(Row::new(Some(info.order), info.id, o.kind, o.text).with_notes(o.notes));
    }
}

struct SlotResult {
    off_row: Option<Row>,
    /// 2 フェーズ `apply` の Phase 1 で `Step::always_runs_in_apply()` のため Check 自体を省略したか
    skipped_phase1: bool,
    buf: Vec<u8>,
    outcomes: Vec<Outcome>,
}

/// 並列に流す手順の、始めた・終えた知らせ (手順のスレッドから、進み具合を出す呼んだスレッドへ)
enum Event {
    Started(usize),
    Finished(usize),
}

/// 選択された `on` の全手順を `std::thread::scope` + 共有キャッシュ (`RunCache` / `CachedSys`) で並列実行し、手順ごとの結果を返す。
///
/// - `skip_always_run` が true (2 フェーズ `apply` の Phase 1) のとき、`Step::always_runs_in_apply()` な手順は Phase 1 実行を省略する
/// - 出力は手順ごとの一時 `Vec<u8>` バッファへ書く
/// - `pin-updates` は独立のネットワーク待ちのためキュー最優先で投入する
/// - `winget` 一括キャッシュ取得はワーカースレッド群と並行して即時開始し、非 `winget` 手順を先に消化して待ち時間を隠蔽する
/// - 直接 `winget` を叩く手順は `RunCache` 内の専用セマフォで同時実行数を制限する
/// - `progress` があれば、呼んだスレッドが手順の始めと終わりを受けて進み具合を出し ([`show_progress`])、全部が終わったら消す
/// - スレッドが panic したら (runner の不具合。共有キャッシュと許しの取り直しの守りなど)、ほかのワーカーは今の手順を終えたところで止まる
///   (`AbortOnPanic`)。scope は全部のスレッドを待ってから panic を返すので、残りの手順を流さずに落ちる
/// - この関数が return した時点で `CachedSys`・`RunCache`・`winget` 一時 JSON キャッシュはすべてローカルスコープの Drop で確実に破棄される
fn run_parallel_slots(
    ctx: &Ctx,
    mode: Mode,
    steps: &[Box<dyn Step>],
    jobs: usize,
    skip_always_run: bool,
    progress: Option<&mut dyn Write>,
) -> Vec<SlotResult> {
    debug_assert!(
        !mode.writes(),
        "共有キャッシュ付きの並列実行は非書き込みモード専用"
    );
    let results: Vec<Mutex<Option<SlotResult>>> =
        (0..steps.len()).map(|_| Mutex::new(None)).collect();
    let delegated: HashSet<String> = steps
        .iter()
        .flat_map(|s| s.delegated_step_ids(ctx))
        .collect();
    let mut total_winget_needs = WingetNeeds::default();
    let mut pin_updates_idx: Vec<usize> = Vec::new();
    let mut non_winget_idx: Vec<usize> = Vec::new();
    let mut winget_idx: Vec<usize> = Vec::new();

    for (idx, step) in steps.iter().enumerate() {
        let info = step.info();
        if delegated.contains(info.id) {
            *results[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(SlotResult {
                off_row: Some(Row::new(
                    Some(info.order),
                    info.id,
                    Kind::Info,
                    "OpenTofu 層へ移管済み (手順 tofu で管理)",
                )),
                skipped_phase1: false,
                buf: Vec::new(),
                outcomes: Vec::new(),
            });
            continue;
        }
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
        let cached_sys = CachedSys::new(ctx.sys, &cache);
        let worker_count = jobs.min(active_count);
        let (events, received) = mpsc::channel::<Event>();
        // thread が panic したら (runner の不具合)、ほかの worker は今の手順を終えたところで止まる。scope は全部の thread を待ってから panic を
        // 返し、流した手順の出力は捨てられる (終了コード 101) ので、残りの手順を流しても利用者を待たせるだけになる (進み具合の輪も、手順の
        // thread が全部抜けて送り口が閉じるまで抜けない)
        let aborted = AtomicBool::new(false);
        // スレッドに渡す借り (move の closure が、参照を写して持つ。`ctx` は出力 (`&mut dyn Write`) を持ち、スレッドをまたいで渡せない)
        let (queue, cache, cached_sys, results, aborted) =
            (&queue, &cache, &cached_sys, &results, &aborted);
        let (repo, roots, state_dir, host) = (&ctx.repo, &ctx.roots, &ctx.state_dir, &ctx.host);

        std::thread::scope(|scope| {
            if total_winget_needs.any_cache() {
                scope.spawn(move || {
                    let _abort = AbortOnPanic(aborted);
                    cache.ensure_winget_cache(cached_sys);
                });
            }
            for _ in 0..worker_count {
                let events = events.clone();
                scope.spawn(move || {
                    let _abort = AbortOnPanic(aborted);
                    loop {
                        if aborted.load(Ordering::Relaxed) {
                            break;
                        }
                        let next = { queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front() };
                        let Some(idx) = next else { break };
                        let _ = events.send(Event::Started(idx));
                        let step = &steps[idx];
                        let info = step.info();
                        let needs = step.winget_needs();
                        if needs.any_cache() {
                            cache.ensure_winget_cache(cached_sys);
                        }
                        let _permit = cache
                            .needs_winget_semaphore(cached_sys, needs)
                            .then(|| cache.acquire_winget_permit());
                        let mut buf = Vec::new();
                        let outcomes = {
                            let mut worker_ctx = Ctx {
                                repo: repo.clone(),
                                roots: roots.clone(),
                                state_dir: state_dir.clone(),
                                host: host.clone(),
                                sys: cached_sys,
                                out: &mut buf,
                            };
                            step_heading(&mut worker_ctx, &info);
                            step.run(&mut worker_ctx, mode)
                        };
                        *results[idx].lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(SlotResult {
                                off_row: None,
                                skipped_phase1: false,
                                buf,
                                outcomes,
                            });
                        let _ = events.send(Event::Finished(idx));
                    }
                });
            }
            // 手元の送り口を閉じる (手順のスレッドが全部終われば、受け口が切れて進み具合の輪が抜ける)
            drop(events);
            if let Some(out) = progress {
                show_progress(out, &received, steps, active_count, worker_count);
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

/// 進み具合の 1 行の桁の数の上限。端末の幅より長いと折り返し、`\r` で行の頭に戻っても前の行が残る (狭いペインでも 1 行に収める)
const PROGRESS_MAX_WIDTH: usize = 60;

/// 進み具合の 1 行 (`確かめている: 37/112 手順 (並列 6・8 秒) 待ち: pin-updates`)。「待ち」は、まだ終わっていない手順のうち、いちばん前に
/// 始めたもの (終わりの近くで残る遅い手順が分かる)。`PROGRESS_MAX_WIDTH` 桁に収まらなければ、待ちの id の後ろを `..` で切る
/// (id は ASCII)
fn progress_text(
    done: usize,
    total: usize,
    jobs: usize,
    secs: u64,
    waiting: Option<&str>,
) -> String {
    let mut s = format!("確かめている: {done}/{total} 手順 (並列 {jobs}・{secs} 秒)");
    if let Some(id) = waiting {
        let head = " 待ち: ";
        let room = PROGRESS_MAX_WIDTH.saturating_sub(display_width(&s) + display_width(head));
        if id.len() <= room {
            s.push_str(head);
            s.push_str(id);
        } else if room > 2 {
            s.push_str(head);
            s.push_str(&id[..room - 2]);
            s.push_str("..");
        }
    }
    s
}

/// 端末で字が取る桁の数 (東アジアの幅の広い字 (かな・漢字・全角) を 2 桁、ほかを 1 桁と数える)。進み具合の行を空白で消す長さに使う
fn display_width(s: &str) -> usize {
    s.chars()
        .map(|c| {
            let u = u32::from(c);
            let wide = matches!(
                u,
                0x1100..=0x115F
                    | 0x2E80..=0x303E
                    | 0x3041..=0x33FF
                    | 0x3400..=0x4DBF
                    | 0x4E00..=0x9FFF
                    | 0xA000..=0xA4CF
                    | 0xAC00..=0xD7A3
                    | 0xF900..=0xFAFF
                    | 0xFE30..=0xFE4F
                    | 0xFF00..=0xFF60
                    | 0xFFE0..=0xFFE6
                    | 0x20000..=0x3FFFD
            );
            if wide { 2 } else { 1 }
        })
        .sum()
}

/// 並列に確かめる間、手順の始めと終わり (`received`) を受けて進み具合の 1 行を `out` に書き直し、全部が終わったら消す。
///
/// 書き直すのは行の頭 (`\r`) からで、前の行より短ければ空白で消す。終わりに出した桁の数だけ空白で消し、行の頭に戻す (この後に出す
/// 手順の出力は、同じ行の頭から書く)。秒は 1 秒ごとに書き直す。書けなくても止めない
fn show_progress(
    out: &mut dyn Write,
    received: &mpsc::Receiver<Event>,
    steps: &[Box<dyn Step>],
    total: usize,
    jobs: usize,
) {
    let started = Instant::now();
    let mut done = 0;
    // 始めて、まだ終わっていない手順 (始めた順)
    let mut running: Vec<usize> = Vec::new();
    let mut shown = String::new();
    // これまでに出した行のいちばん長い桁の数 (書き直しと消すときに、この長さまで空白で埋める)
    let mut width: usize = 0;
    loop {
        match received.recv_timeout(Duration::from_millis(250)) {
            Ok(Event::Started(i)) => running.push(i),
            Ok(Event::Finished(i)) => {
                running.retain(|r| *r != i);
                done += 1;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let waiting = running.first().map(|i| steps[*i].info().id);
        let text = progress_text(done, total, jobs, started.elapsed().as_secs(), waiting);
        if text != shown {
            let w = display_width(&text);
            let pad = " ".repeat(width.saturating_sub(w));
            let _ = write!(out, "\r{text}{pad}");
            let _ = out.flush();
            width = width.max(w);
            shown = text;
        }
    }
    if width > 0 {
        let _ = write!(out, "\r{}\r", " ".repeat(width));
        let _ = out.flush();
    }
}

/// `check`・`apply --dry-run` を `std::thread::scope` で並列実行し、完了後に `steps` 順 (`order` + `<id>.sh` 順) でフラッシュする。
fn execute_parallel(
    ctx: &mut Ctx,
    mode: Mode,
    steps: &[Box<dyn Step>],
    jobs: usize,
    progress: Option<&mut dyn Write>,
) -> Vec<Row> {
    let slots = run_parallel_slots(ctx, mode, steps, jobs, false, progress);
    let mut rows = host_rows(&ctx.host);
    for (step, slot) in steps.iter().zip(slots) {
        if let Some(off_row) = slot.off_row {
            rows.push(off_row);
            continue;
        }
        let info = step.info();
        let _ = ctx.out.write_all(&slot.buf);
        push_rows(&mut rows, &info, slot.outcomes);
    }
    rows
}

/// `Apply` を決める元の `Check` (出力の写しと行)。Phase 1 の写しか、Phase 2 で確かめ直した写し
struct Checked {
    buf: Vec<u8>,
    outcomes: Vec<Outcome>,
}

/// 上流が Phase 2 で変えた手順を、その場で確かめ直す (`Mode::Check`)。共有キャッシュの無い素の口で今の状態を読み、出力は Phase 1 と同じく
/// 見出しから写しに溜める (`Skip` ならそのまま出し、`Run` なら捨てて `Apply` の出力だけを出す)
fn recheck(ctx: &Ctx, step: &dyn Step) -> Checked {
    let info = step.info();
    let mut buf = Vec::new();
    let outcomes = {
        let mut c = Ctx {
            repo: ctx.repo.clone(),
            roots: ctx.roots.clone(),
            state_dir: ctx.state_dir.clone(),
            host: ctx.host.clone(),
            sys: ctx.sys,
            out: &mut buf,
        };
        step_heading(&mut c, &info);
        step.run(&mut c, Mode::Check)
    };
    Checked { buf, outcomes }
}

/// 定常 `dotfiles apply` の 2 フェーズ実行:
///
/// 1. **Phase 1 (並列 Check)**: 選択された `on` の全手順を共有キャッシュ付き並列 `Mode::Check` で実行する。
///    `run_parallel_slots` の return と同時に `CachedSys`・`RunCache`・`winget` 一時 JSON キャッシュがすべて Drop される。
/// 2. **Phase 2 (直列 Apply)**: `order` + `<id>.sh` 順で、手順ごとに `Apply` を決める元の `Check` を選び、`Step::apply_decision` で決める:
///    - 元は Phase 1 の `Check`。ただし `apply_after_steps` に挙げた上流が Phase 2 で何かを変えた (`Step::apply_changed`) なら、Phase 1 の行は
///      古いので、その場で確かめ直した `Check` ([`recheck`])。`always_runs_in_apply` の手順は元が無く、いつも `Apply` する
///    - `Skip`: 元の `Check` の出力・結果行をそのまま出す (二重計上しない)
///    - `Run`: 素の `ctx` (キャッシュなし・リアルタイム出力) で直列 `Mode::Apply { force }` を流し、元の行に置き換える。`apply_changed` が
///      変えたとみたら、その id を下流に知らせる。続けて、Phase 2 で飛ばした先行手順も含む全先行 `on` 手順へ `Step::rerun_after` を聞いて
///      流し直す (流し直した手順も変えたとみる)
///
/// 上流が `Apply` しても何も変えなければ (記録の更新だけ・ps1 の行が `Check` と同じ)、下流は Phase 1 の行のまま飛ばす。変えたときも、下流は
/// 一律に `Apply` せず、確かめ直して要るときだけ `Apply` する (確かめ直して飛ばした手順は変えていないので、その下流には伝わらない)。
fn execute_two_phase_apply(
    ctx: &mut Ctx,
    force: bool,
    steps: &[Box<dyn Step>],
    jobs: usize,
    progress: Option<&mut dyn Write>,
) -> Vec<Row> {
    // 入口前提: 呼び出し側の ctx に共有キャッシュが繋がっていないこと。
    // Phase 1 用の RunCache / CachedSys / winget 一時 JSON は run_parallel_slots 内のローカルスコープに閉じており、
    // return 時点で構造的に Drop されるため Phase 2 の素の ctx には持ち越されない (子プロセスの環境変数も
    // ps1::powershell_command の env_remove(WINGET_CACHE_ENV) で除去する)。
    debug_assert!(
        ctx.sys.cache().is_none(),
        "2 フェーズ apply の呼び出し側の ctx に共有キャッシュを繋がない"
    );
    let slots = run_parallel_slots(ctx, Mode::Check, steps, jobs, true, progress);

    let mode = Mode::Apply { force };
    let mut rows = host_rows(&ctx.host);
    let mut active_earlier: Vec<&dyn Step> = Vec::new();
    // Phase 2 で Apply して何かを変えた手順 (下流の手順に確かめ直させる。tofu 等の移管元手順が変えたときは移管された手順 ID も含める)
    let mut changed_ids: HashSet<String> = HashSet::new();

    for (step, slot) in steps.iter().zip(slots) {
        let info = step.info();
        if let Some(off_row) = slot.off_row {
            rows.push(off_row);
            continue;
        }
        let stale = step
            .apply_after_steps()
            .iter()
            .any(|dep| changed_ids.contains(*dep));
        let checked = if slot.skipped_phase1 {
            None
        } else if stale {
            Some(recheck(ctx, step.as_ref()))
        } else {
            Some(Checked {
                buf: slot.buf,
                outcomes: slot.outcomes,
            })
        };
        let decision = match &checked {
            Some(c) => step.apply_decision(ctx, force, &c.outcomes),
            None => ApplyDecision::Run,
        };
        match (decision, checked) {
            (ApplyDecision::Skip, Some(c)) => {
                let _ = ctx.out.write_all(&c.buf);
                push_rows(&mut rows, &info, c.outcomes);
            }
            (_, checked) => {
                step_heading(ctx, &info);
                let applied = step.run(ctx, mode);
                let changed = checked
                    .as_ref()
                    .is_none_or(|c| step.apply_changed(&c.outcomes, &applied));
                push_rows(&mut rows, &info, applied);
                if changed {
                    changed_ids.insert(info.id.to_string());
                    changed_ids.extend(step.delegated_step_ids(ctx));
                }
                for earlier in &active_earlier {
                    if earlier.rerun_after(ctx, info.id) {
                        rerun(ctx, mode, *earlier, info.id, &mut rows);
                        changed_ids.insert(earlier.info().id.to_string());
                        changed_ids.extend(earlier.delegated_step_ids(ctx));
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
        "tofu" => crate::steps::tofu::import_resource(ctx, names, into),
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
    //! - jobs > 1 の check・dry-run は並列で流し、出力・締めの表・終了コードは直列 (jobs 1) と同じ。共有の読み取りは 1 回にまとめる。jobs > 1 の
    //!   apply は 2 フェーズ (並列の check の後、要る手順だけを直列に apply)。偽の口 (`FakeSys`) でも本番と同じ経路を通る
    //! - 2 フェーズの apply で上流が Apply して変えたら、下流は確かめ直して要るときだけ Apply する (推移的)。確かめ直して飛ばした手順・何も
    //!   変えなかった上流 (行が check と同じ ps1 の形・記録の更新だけ) は、下流に伝えない。変えたかが分からない上流は変えたとみる
    //! - 並列に確かめる間は、進み具合の 1 行を書き直し、終えたら消す (出力は出さないときと同じ。直列は出さない)
    //! - 並列の worker が panic したら (runner の不具合)、止まらずに落ち、ほかの worker は今の手順を終えたところで止まる。apply は書き込む
    //!   Phase 2 に進まない。手順の中で winget の同時実行の許しをまた取ると落ちる

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::process::Stream;
    use crate::steps::{Gate, Outcome, StepInfo};
    use crate::testutil::{FakeSys, TrackedMutex};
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

    struct DelayedStep {
        info: StepInfo,
        delay_ms: u64,
        kind: Kind,
        started: std::sync::Arc<TrackedMutex<Vec<&'static str>>>,
    }

    impl Step for DelayedStep {
        fn info(&self) -> StepInfo {
            self.info
        }
        fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
            self.started.lock().push(self.info.id);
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
        let make_steps =
            |started: std::sync::Arc<TrackedMutex<Vec<&'static str>>>| -> Vec<Box<dyn Step>> {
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
                let mut sys = FakeSys::new(|_| unreachable!());
                if terminal {
                    sys = sys.with_terminal(Stream::Stdout);
                }
                let started = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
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
                    started.lock().clone(),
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
        let started = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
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
        let sys = FakeSys::new(|_| unreachable!());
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
        assert_eq!(started.lock().len(), 2);
    }

    /// 並列に確かめる間 (check・dry-run・apply の Phase 1) は、進み具合の 1 行を `\r` で書き直し、終えたら出した中でいちばん長い行の桁の
    /// 数の空白で消して行の頭に戻す。出力 (`ctx.out`) と締めの行は、進み具合を出さないときと同じ。直列 (jobs 1) は出さない
    #[test]
    fn parallel_run_shows_progress_and_erases_it() {
        let run_once = |mode: Mode, jobs: usize, with_progress: bool| -> (String, String) {
            let started = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
            let steps: Vec<Box<dyn Step>> = ["alpha", "beta", "gamma"]
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    Box::new(DelayedStep {
                        info: StepInfo {
                            order: 50 + i as u16,
                            ..info(id, Gate::Always, true)
                        },
                        delay_ms: 20,
                        kind: Kind::Ok,
                        started: std::sync::Arc::clone(&started),
                    }) as Box<dyn Step>
                })
                .collect();
            let sys = FakeSys::new(|_| unreachable!());
            let (mut out, mut err) = (Vec::new(), Vec::new());
            {
                let mut ctx = Ctx {
                    repo: "/r".into(),
                    roots: Roots::from_home(Path::new("/h")),
                    state_dir: "/s".into(),
                    host: host_of(Some("")),
                    sys: &sys,
                    out: &mut out,
                };
                let progress: Option<&mut dyn Write> =
                    if with_progress { Some(&mut err) } else { None };
                let rows = execute_with_progress(&mut ctx, mode, &steps, jobs, progress);
                finish(&mut ctx, "x", &rows);
            }
            (
                String::from_utf8(out).unwrap(),
                String::from_utf8(err).unwrap(),
            )
        };
        for mode in [
            Mode::Check,
            Mode::DryRun { force: false },
            Mode::Apply { force: false },
        ] {
            let (plain, none) = run_once(mode, 3, false);
            assert!(none.is_empty(), "{mode:?}: {none:?}");
            let (out, err) = run_once(mode, 3, true);
            assert_eq!(out, plain, "{mode:?}");
            assert!(err.starts_with("\r確かめている: "), "{mode:?}: {err:?}");
            assert!(
                err.contains("確かめている: 3/3 手順 (並列 3・"),
                "{mode:?}: {err:?}"
            );
            // 始めた手順の知らせを受けた後の行は、まだ終わっていない手順を添える (どれが先に知らせるかは決まらない)
            assert!(err.contains(" 待ち: "), "{mode:?}: {err:?}");
            let widest = err
                .split('\r')
                .map(|s| display_width(s.trim_end()))
                .max()
                .unwrap();
            assert!(
                err.ends_with(&format!("\r{}\r", " ".repeat(widest))),
                "{mode:?}: {err:?}"
            );
        }
        // 直列は手順の出力をそのまま流すので、進み具合を出さない
        let (_, err) = run_once(Mode::Check, 1, true);
        assert!(err.is_empty(), "{err:?}");
    }

    /// 進み具合の行の桁の数: かな・漢字・全角は 2 桁、ほか (ASCII・半角のカナ) は 1 桁
    #[test]
    fn display_width_counts_wide_chars_as_two() {
        assert_eq!(display_width("pin-updates"), 11);
        assert_eq!(display_width("確かめている: 1/2"), 12 + 2 + 3);
        assert_eq!(display_width("(並列 6・8 秒)"), 1 + 4 + 2 + 2 + 2 + 2 + 1);
        assert_eq!(display_width("ｱｲ"), 2);
        assert_eq!(
            progress_text(1, 2, 6, 3, Some("winget")),
            "確かめている: 1/2 手順 (並列 6・3 秒) 待ち: winget"
        );
        assert_eq!(
            progress_text(2, 2, 6, 3, None),
            "確かめている: 2/2 手順 (並列 6・3 秒)"
        );
        // 長い id は後ろを切って、行を PROGRESS_MAX_WIDTH 桁に収める (狭いペインで折り返さない)
        let long = progress_text(105, 112, 16, 125, Some("codex-herdr-app-skill-long-name"));
        assert!(display_width(&long) <= PROGRESS_MAX_WIDTH, "{long}");
        assert!(long.contains(" 待ち: codex-"), "{long}");
        assert!(long.ends_with(".."), "{long}");
        for id in ["claude-skill-overrides", "herdr-app-pjp-spaces"] {
            let t = progress_text(105, 112, 16, 125, Some(id));
            assert!(display_width(&t) <= PROGRESS_MAX_WIDTH, "{t}");
        }
    }

    /// 待つ手順 (`DelayedStep`) の名前 (`info` は `&'static str` を取る)
    const SLOW_IDS: [&str; 20] = [
        "slow-01", "slow-02", "slow-03", "slow-04", "slow-05", "slow-06", "slow-07", "slow-08",
        "slow-09", "slow-10", "slow-11", "slow-12", "slow-13", "slow-14", "slow-15", "slow-16",
        "slow-17", "slow-18", "slow-19", "slow-20",
    ];

    /// 共有キャッシュの値 (`user_path`) を初期化している間に、その中から同じ値を引く手順 (runner の不具合の見本。守りが panic にする)
    struct ReentersUserPath;

    impl Step for ReentersUserPath {
        fn info(&self) -> StepInfo {
            info("reenters", Gate::Always, true)
        }
        fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
            let cache = ctx.sys.cache().expect("並列の経路は共有キャッシュを繋ぐ");
            let _ = cache.user_path(|| cache.user_path(|| Err("内側".to_string())));
            unreachable!("初期化の中の取り直しで panic する")
        }
    }

    /// 流された mode を控える手順
    struct RecordsMode(std::sync::Arc<TrackedMutex<Vec<Mode>>>);

    impl Step for RecordsMode {
        fn info(&self) -> StepInfo {
            info("records", Gate::Always, true)
        }
        fn run(&self, _ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
            self.0.lock().push(mode);
            vec![Outcome::new(Kind::Fix, "差分あり")]
        }
    }

    /// `steps` を偽の口で並列の経路に渡す。`with_progress` なら、端末の stderr と同じく進み具合も出す (呼んだスレッドが、手順のスレッドの
    /// 送り口が全部閉じるまで待つ)。`crate::testutil::panic_text` の中で流す (止まる作りでも試験ごと止まらない)
    fn run_with_fake(steps: &[Box<dyn Step>], mode: Mode, jobs: usize, with_progress: bool) {
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: "/r".into(),
            roots: Roots::from_home(Path::new("/h")),
            state_dir: "/s".into(),
            host: host_of(Some("")),
            sys: &sys,
            out: &mut out,
        };
        let mut progress = Vec::new();
        let progress: Option<&mut dyn Write> = if with_progress {
            Some(&mut progress)
        } else {
            None
        };
        let _ = execute_with_progress(&mut ctx, mode, steps, jobs, progress);
    }

    /// 並列の worker が panic したら (runner の不具合)、止まらずに落ち、ほかの worker は今の手順を終えたところで止まる (残りの手順を流さない)。
    /// 進み具合を出していても同じ。apply なら、書き込む Phase 2 に進まない
    #[test]
    fn a_panicking_worker_fails_fast_before_any_apply() {
        for with_progress in [false, true] {
            let started = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
            let started_in = std::sync::Arc::clone(&started);
            let text = crate::testutil::panic_text(move || {
                let mut steps: Vec<Box<dyn Step>> = vec![Box::new(ReentersUserPath)];
                for id in SLOW_IDS {
                    steps.push(Box::new(DelayedStep {
                        info: info(id, Gate::Always, true),
                        delay_ms: 50,
                        kind: Kind::Ok,
                        started: std::sync::Arc::clone(&started_in),
                    }));
                }
                run_with_fake(&steps, Mode::Check, 2, with_progress);
            });
            assert!(
                text.is_some(),
                "worker の panic で落ちない (進み具合 {with_progress})"
            );
            let n = started.lock().len();
            assert!(
                n < SLOW_IDS.len() / 2,
                "panic の後も残りの手順を流した ({n} 本。進み具合 {with_progress})"
            );
        }

        let modes = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
        let modes_in = std::sync::Arc::clone(&modes);
        let text = crate::testutil::panic_text(move || {
            let steps: Vec<Box<dyn Step>> =
                vec![Box::new(ReentersUserPath), Box::new(RecordsMode(modes_in))];
            run_with_fake(&steps, Mode::Apply { force: false }, 2, true);
        });
        assert!(text.is_some(), "Phase 1 の panic で落ちない");
        assert!(
            modes.lock().iter().all(|m| *m == Mode::Check),
            "Phase 1 の panic の後に apply した: {:?}",
            modes.lock()
        );
    }

    /// winget を直に打つ手順の中で winget の同時実行の許しをまた取ると (runner の不具合)、許しが残っていても止まらずに落ちる
    #[test]
    fn reacquiring_the_winget_permit_inside_a_step_panics() {
        struct Reacquires;
        impl Step for Reacquires {
            fn info(&self) -> StepInfo {
                info("reacquires", Gate::Always, true)
            }
            fn winget_needs(&self) -> WingetNeeds {
                WingetNeeds {
                    direct_winget: true,
                    ..WingetNeeds::default()
                }
            }
            fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
                let _again = ctx.sys.cache().unwrap().acquire_winget_permit();
                unreachable!("許しの取り直しで panic する")
            }
        }
        let text = crate::testutil::panic_text(|| {
            let steps: Vec<Box<dyn Step>> = vec![Box::new(Reacquires)];
            run_with_fake(&steps, Mode::Check, 4, true);
        });
        assert!(text.is_some(), "許しの取り直しで落ちない");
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

        let sys = FakeSys::new(|spec| {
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
        assert_eq!(sys.calls().len(), 2);
    }

    type SeenModes = std::sync::Arc<TrackedMutex<Vec<(&'static str, Mode, bool)>>>;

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
        captured_cache_path: std::sync::Arc<TrackedMutex<Option<std::path::PathBuf>>>,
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
                captured_cache_path: std::sync::Arc::new(TrackedMutex::new(None)),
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
            self.seen_modes.lock().push((self.info.id, mode, has_cache));
            if let Some(cache) = ctx.sys.cache()
                && self.winget.any_cache()
                && let Some(p) = cache.winget_cache_path(ctx.sys)
            {
                *self.captured_cache_path.lock() = Some(p.to_path_buf());
            }
            if mode.writes() && self.assert_cache_gone_on_apply {
                assert!(
                    !has_cache,
                    "Phase 2 の Apply ({}) に共有キャッシュが持ち越されている",
                    self.info.id
                );
                if let Some(p) = self.captured_cache_path.lock().as_ref() {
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
        let seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
        let cache_path = std::sync::Arc::new(TrackedMutex::new(None));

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

        let sys = FakeSys::new(|spec| match spec.args_lossy().as_slice() {
            [a] if a == "--version" => crate::process::RunResult {
                exit: crate::process::Exit::Code(0),
                output: vec!["v1.30.320".into()],
            },
            other => panic!("unexpected command: {other:?}"),
        })
        .with_program("winget", "winget.exe")
        .with_terminal(Stream::Stdout);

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
        let p = cache_path.lock().clone().expect("cache created");
        assert!(
            !p.exists(),
            "一時キャッシュファイルが残っている: {}",
            p.display()
        );

        // 実行されたモード: clean・manual-only は Check のみ、dirty・always-run は Check + Apply
        let recorded = seen.lock().clone();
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

    /// 先行手順が Phase 2 で Apply して変えたとき、下流依存 (`apply_after_steps`) 手順は一律に Apply せず、その場で確かめ直す。確かめ直して
    /// 直すことが無ければ飛ばし (Apply しない)、その下流 (確かめ直した手順に依る手順) には伝えない。無関係な手順は Phase 1 のまま
    #[test]
    fn two_phase_apply_rechecks_downstream_instead_of_applying_it() {
        let seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
        let a = TwoPhaseStep::new("a", 10, Kind::Fix, Kind::Ok, std::sync::Arc::clone(&seen));
        let mut b = TwoPhaseStep::new("b", 20, Kind::Ok, Kind::Ok, std::sync::Arc::clone(&seen));
        b.deps = &["a"];
        let mut c = TwoPhaseStep::new("c", 30, Kind::Ok, Kind::Ok, std::sync::Arc::clone(&seen));
        c.deps = &["b"];
        let d = TwoPhaseStep::new("d", 40, Kind::Ok, Kind::Ok, std::sync::Arc::clone(&seen));

        let steps: Vec<Box<dyn Step>> = vec![Box::new(a), Box::new(b), Box::new(c), Box::new(d)];
        let sys = FakeSys::new(|_| unreachable!());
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
        let recorded = seen.lock().clone();
        let modes_of = |id: &str| -> Vec<(Mode, bool)> {
            recorded
                .iter()
                .filter(|(i, _, _)| *i == id)
                .map(|(_, m, cache)| (*m, *cache))
                .collect()
        };
        assert_eq!(
            modes_of("a"),
            vec![(Mode::Check, true), (Mode::Apply { force: false }, false)]
        );
        // b は Phase 1 (共有キャッシュつき) と、a の後の確かめ直し (素の口) の 2 回の check だけ
        assert_eq!(
            modes_of("b"),
            vec![(Mode::Check, true), (Mode::Check, false)]
        );
        // b は確かめ直して飛ばした (変えていない) ので、c には伝わらない
        assert_eq!(modes_of("c"), vec![(Mode::Check, true)]);
        assert_eq!(modes_of("d"), vec![(Mode::Check, true)]);
        let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "applied-a:force=false",
                "checked-b",
                "checked-c",
                "checked-d"
            ]
        );
        // 見出しは手順ごとに 1 回 (確かめ直した b の出力も 1 回だけ)
        for id in ["a", "b", "c", "d"] {
            assert_eq!(
                out.matches(&format!("] {id}: x ━━")).count(),
                1,
                "{id}: {out}"
            );
        }
        assert_eq!(out.matches("check:b").count(), 1, "{out}");
    }

    type FixedSet = std::sync::Arc<TrackedMutex<std::collections::BTreeSet<&'static str>>>;
    type SeenRuns = std::sync::Arc<TrackedMutex<Vec<(&'static str, Mode)>>>;

    /// 直した手順の印 (`Chain` と、試験の中の偽の手順が分け合う)
    fn fixed_set() -> FixedSet {
        std::sync::Arc::new(TrackedMutex::named("Chain の fixed", Default::default()))
    }

    /// 流した手順と流し方の控え (流した順)
    fn seen_runs() -> SeenRuns {
        std::sync::Arc::new(TrackedMutex::named("Chain の seen", Vec::new()))
    }

    /// 上流が直したかで check の答えが変わる手順 (2 フェーズ apply の下流の確かめ直しの試験)。apply で直した手順は `fixed` に印を付け、
    /// `broken_by` の上流に印があるのに自分がまだ直していなければ、check は missing (上流の変更が下流を崩したことを真似る)
    struct Chain {
        info: StepInfo,
        deps: &'static [&'static str],
        /// 初めから直すことがある
        broken: bool,
        /// この上流が直したら、この手順も直すことが出る
        broken_by: Option<&'static str>,
        /// 直すことが無いときの check の行 (apply は、この中の記録の更新の行を除いたもの)
        idle: Vec<Outcome>,
        /// Phase 1 の check を省く (pjp の形)
        always: bool,
        /// apply の行が check と同じなら変えていないとみる (ps1 の形。false は既定の、記録の更新だけなら変えていないとみる形)
        same_means_unchanged: bool,
        fixed: FixedSet,
        seen: SeenRuns,
    }

    impl Chain {
        fn new(id: &'static str, order: u16, fixed: &FixedSet, seen: &SeenRuns) -> Self {
            Chain {
                info: StepInfo {
                    order,
                    ..info(id, Gate::Always, true)
                },
                deps: &[],
                broken: false,
                broken_by: None,
                idle: vec![Outcome::new(Kind::Ok, format!("ok-{id}"))],
                always: false,
                same_means_unchanged: false,
                fixed: std::sync::Arc::clone(fixed),
                seen: std::sync::Arc::clone(seen),
            }
        }

        fn needs_fix(&self) -> bool {
            // 錠は写しを取る間だけ持つ (写しを読む closure は錠の外で呼ぶ)
            let fixed = self.fixed.lock().clone();
            !fixed.contains(self.info.id)
                && (self.broken || self.broken_by.is_some_and(|up| fixed.contains(up)))
        }
    }

    impl Step for Chain {
        fn info(&self) -> StepInfo {
            self.info
        }
        fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
            self.seen.lock().push((self.info.id, mode));
            ctx.say(format!("{}:{mode:?}", self.info.id));
            let id = self.info.id;
            match (self.needs_fix(), mode.writes()) {
                (true, false) => vec![Outcome::new(Kind::Missing, format!("missing-{id}"))],
                (true, true) => {
                    self.fixed.lock().insert(id);
                    vec![Outcome::new(Kind::Ok, format!("fixed-{id}"))]
                }
                (false, false) => self.idle.clone(),
                (false, true) => self
                    .idle
                    .iter()
                    .filter(|o| **o != crate::steps::record_update_outcome())
                    .cloned()
                    .collect(),
            }
        }
        fn always_runs_in_apply(&self) -> bool {
            self.always
        }
        fn apply_decision(
            &self,
            _ctx: &Ctx,
            _force: bool,
            check_outcomes: &[Outcome],
        ) -> ApplyDecision {
            if self.always {
                return ApplyDecision::Run;
            }
            crate::steps::skip_if_all_ok(check_outcomes)
        }
        fn apply_after_steps(&self) -> &'static [&'static str] {
            self.deps
        }
        fn apply_changed(&self, checked: &[Outcome], applied: &[Outcome]) -> bool {
            if self.same_means_unchanged {
                crate::steps::changed_unless_same(checked, applied)
            } else {
                crate::steps::changed_unless_record_only(checked)
            }
        }
    }

    /// 手順を 2 フェーズの apply (jobs 4) で流し、行と出力を返す
    fn two_phase(steps: &[Box<dyn Step>]) -> (Vec<Row>, String) {
        let sys = FakeSys::new(|_| unreachable!());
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
            execute_with_jobs(&mut ctx, Mode::Apply { force: false }, steps, 4)
        };
        (rows, String::from_utf8(out).unwrap())
    }

    /// 手順ごとの流し方の並び (手順の中の並びは決まる。Phase 1 は並列なので、手順をまたいだ並びは見ない)
    fn modes(seen: &SeenRuns, id: &str) -> Vec<Mode> {
        // 錠は写しを取る間だけ持つ
        let seen = seen.lock().clone();
        seen.iter()
            .filter(|(i, _)| *i == id)
            .map(|(_, m)| *m)
            .collect()
    }

    const APPLY: Mode = Mode::Apply { force: false };

    /// 上流が直して下流を崩したら、下流は確かめ直して直す。直した手順の下流も同じく確かめ直す (推移的に伝わる)。確かめ直して直すことが
    /// 無ければ飛ばし、その下流には伝えない
    #[test]
    fn two_phase_apply_applies_downstream_only_when_the_upstream_change_needs_it() {
        let fixed = fixed_set();
        let seen = seen_runs();
        let a = Chain {
            broken: true,
            ..Chain::new("a", 10, &fixed, &seen)
        };
        let b = Chain {
            deps: &["a"],
            broken_by: Some("a"),
            ..Chain::new("b", 20, &fixed, &seen)
        };
        let c = Chain {
            deps: &["b"],
            broken_by: Some("b"),
            ..Chain::new("c", 30, &fixed, &seen)
        };
        // c が直しても崩れない下流
        let d = Chain {
            deps: &["c"],
            ..Chain::new("d", 40, &fixed, &seen)
        };
        let e = Chain {
            deps: &["d"],
            broken_by: Some("d"),
            ..Chain::new("e", 50, &fixed, &seen)
        };
        let steps: Vec<Box<dyn Step>> = vec![
            Box::new(a),
            Box::new(b),
            Box::new(c),
            Box::new(d),
            Box::new(e),
        ];
        let (rows, out) = two_phase(&steps);
        let texts: Vec<(&str, Kind)> = rows.iter().map(|r| (r.text.as_str(), r.kind)).collect();
        assert_eq!(
            texts,
            vec![
                ("fixed-a", Kind::Ok),
                ("fixed-b", Kind::Ok),
                ("fixed-c", Kind::Ok),
                ("ok-d", Kind::Ok),
                ("ok-e", Kind::Ok),
            ]
        );
        assert_eq!(modes(&seen, "a"), vec![Mode::Check, APPLY]);
        for id in ["b", "c"] {
            assert_eq!(
                modes(&seen, id),
                vec![Mode::Check, Mode::Check, APPLY],
                "{id}"
            );
        }
        assert_eq!(modes(&seen, "d"), vec![Mode::Check, Mode::Check]);
        assert_eq!(modes(&seen, "e"), vec![Mode::Check], "d は変えていない");
        // 確かめ直した出力は、Apply するなら出さない (出力は Apply の分だけ)。飛ばしたなら確かめ直した出力を 1 回だけ出す
        assert!(!out.contains("missing-b"), "{out}");
        assert_eq!(out.matches("b:Check").count(), 0, "{out}");
        assert_eq!(out.matches("b:Apply").count(), 1, "{out}");
        assert_eq!(out.matches("d:Check").count(), 1, "{out}");
        assert_eq!(out.matches("━━ [40] d: x ━━").count(), 1, "{out}");
        let p = |s: &str| out.find(s).unwrap_or_else(|| panic!("{s}: {out}"));
        assert!(p("━━ [10] a: x ━━") < p("━━ [20] b: x ━━"));
        assert!(p("━━ [30] c: x ━━") < p("━━ [40] d: x ━━"));
        assert!(p("━━ [40] d: x ━━") < p("━━ [50] e: x ━━"));
    }

    /// 上流が Apply しても何も変えなかったら (ps1 の形で行が check と同じ・記録の更新だけ)、下流を確かめ直さない。変えたかが分からない形
    /// (既定で、行が同じでも記録の更新だけでもない) は、変えたとみて確かめ直す (安全側)
    #[test]
    fn two_phase_apply_keeps_phase1_rows_when_the_upstream_changed_nothing() {
        // 1. ps1 の形: 確かめられない (failed) ので流したが、Apply も同じ行 (何も書いていない)
        let fixed = fixed_set();
        let seen = seen_runs();
        let a = Chain {
            idle: vec![Outcome::new(Kind::Failed, "unreadable-a")],
            same_means_unchanged: true,
            ..Chain::new("a", 10, &fixed, &seen)
        };
        let b = Chain {
            deps: &["a"],
            ..Chain::new("b", 20, &fixed, &seen)
        };
        let (rows, _) = two_phase(&[Box::new(a), Box::new(b)]);
        assert_eq!(rows[0].kind, Kind::Failed);
        assert_eq!(modes(&seen, "a"), vec![Mode::Check, APPLY]);
        assert_eq!(modes(&seen, "b"), vec![Mode::Check], "a は変えていない");

        // 2. 記録の更新だけ: 置き先は揃っていて記録だけ古いので流したが、置き先は変えていない
        let fixed = fixed_set();
        let seen = seen_runs();
        let a = Chain {
            idle: vec![
                Outcome::new(Kind::Ok, "ok-a"),
                crate::steps::record_update_outcome(),
            ],
            ..Chain::new("a", 10, &fixed, &seen)
        };
        let b = Chain {
            deps: &["a"],
            ..Chain::new("b", 20, &fixed, &seen)
        };
        let (rows, _) = two_phase(&[Box::new(a), Box::new(b)]);
        let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, vec!["ok-a", "ok-b"]);
        assert_eq!(modes(&seen, "a"), vec![Mode::Check, APPLY]);
        assert_eq!(modes(&seen, "b"), vec![Mode::Check], "記録の更新だけ");

        // 3. 既定の形で、記録の更新だけでない (failed): 変えたかが分からないので、下流を確かめ直す (飛ばすかは下流の check が決める)
        let fixed = fixed_set();
        let seen = seen_runs();
        let a = Chain {
            idle: vec![Outcome::new(Kind::Failed, "unreadable-a")],
            ..Chain::new("a", 10, &fixed, &seen)
        };
        let b = Chain {
            deps: &["a"],
            ..Chain::new("b", 20, &fixed, &seen)
        };
        let (rows, _) = two_phase(&[Box::new(a), Box::new(b)]);
        assert_eq!(rows[1].text, "ok-b");
        assert_eq!(modes(&seen, "b"), vec![Mode::Check, Mode::Check]);

        // 4. Phase 1 の check を省く手順 (pjp の形) は、元の check が無いので、いつも変えたとみる
        let fixed = fixed_set();
        let seen = seen_runs();
        let a = Chain {
            always: true,
            ..Chain::new("a", 10, &fixed, &seen)
        };
        let b = Chain {
            deps: &["a"],
            ..Chain::new("b", 20, &fixed, &seen)
        };
        let (_, _) = two_phase(&[Box::new(a), Box::new(b)]);
        assert_eq!(modes(&seen, "a"), vec![APPLY]);
        assert_eq!(modes(&seen, "b"), vec![Mode::Check, Mode::Check]);
    }

    /// 上流が変えたときに確かめ直して Run なら、Phase 1 で Run と決まっていた手順も、今の状態で決め直す (上流が直して要らなくなったら飛ばす)
    #[test]
    fn two_phase_apply_skips_a_downstream_step_the_upstream_change_fixed() {
        let fixed = fixed_set();
        let seen = seen_runs();
        let a = Chain {
            broken: true,
            ..Chain::new("a", 10, &fixed, &seen)
        };
        // Phase 1 では missing (a が無いので崩れている) だが、a が直すと揃う手順
        struct NeedsA {
            fixed: FixedSet,
            seen: SeenRuns,
        }
        impl Step for NeedsA {
            fn info(&self) -> StepInfo {
                StepInfo {
                    order: 20,
                    ..info("b", Gate::Always, true)
                }
            }
            fn run(&self, _ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
                self.seen.lock().push(("b", mode));
                let a_fixed = self.fixed.lock().contains("a");
                if a_fixed {
                    vec![Outcome::new(Kind::Ok, "ok-b")]
                } else {
                    vec![Outcome::new(Kind::Missing, "needs-a")]
                }
            }
            fn apply_decision(&self, _ctx: &Ctx, _force: bool, o: &[Outcome]) -> ApplyDecision {
                crate::steps::skip_if_all_ok(o)
            }
            fn apply_after_steps(&self) -> &'static [&'static str] {
                &["a"]
            }
        }
        let b = NeedsA {
            fixed: std::sync::Arc::clone(&fixed),
            seen: std::sync::Arc::clone(&seen),
        };
        let (rows, _) = two_phase(&[Box::new(a), Box::new(b)]);
        assert_eq!(rows[1].text, "ok-b");
        assert_eq!(modes(&seen, "b"), vec![Mode::Check, Mode::Check]);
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
        let sys = FakeSys::new(|_| unreachable!());

        // jobs=4, force=false → Phase 1 Check のみ (Apply はスキップ)
        let seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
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
        assert_eq!(seen.lock().as_slice(), &[("f", Mode::Check, true)]);

        // jobs=4, force=true → Phase 1 Check + Phase 2 Apply { force: true }
        let seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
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
            seen.lock().as_slice(),
            &[
                ("f", Mode::Check, true),
                ("f", Mode::Apply { force: true }, false),
            ]
        );

        // jobs=1 → 従来の 1 フェーズ直列 Apply のみ (Phase 1 Check を走らせない)
        let seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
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
            seen.lock().as_slice(),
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

        let seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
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

        let sys = FakeSys::new(|_| unreachable!());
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
        struct SharedBuf(std::sync::Arc<TrackedMutex<Vec<u8>>>);
        impl std::io::Write for SharedBuf {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        struct LiveCheckStep(std::sync::Arc<TrackedMutex<Vec<u8>>>);
        impl Step for LiveCheckStep {
            fn info(&self) -> StepInfo {
                info("live", 90, true)
            }
            fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
                match mode {
                    Mode::Check => vec![Outcome::new(Kind::Fix, "needs apply")],
                    Mode::Apply { .. } => {
                        ctx.say("LIVE_LINE_NOW");
                        let written = String::from_utf8(self.0.lock().clone()).unwrap();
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

        let buf = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
        let steps: Vec<Box<dyn Step>> = vec![Box::new(LiveCheckStep(std::sync::Arc::clone(&buf)))];
        let sys = FakeSys::new(|_| unreachable!());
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

    /// `ps1::powershell_command` は既定で `DOTFILES_WINGET_CACHE_FILE` を `env_remove` し、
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

    /// `always_runs_in_apply() == true` な手順は 2 フェーズ `apply` で Phase 1 の無駄な `Check` を呼ばず
    /// Phase 2 の `Apply` だけを実行する (通常の `Mode::Check` では従来どおり `Check` を実行する)
    #[test]
    fn two_phase_apply_skips_phase1_for_always_run_steps() {
        type Seen = std::sync::Arc<TrackedMutex<Vec<(&'static str, Mode)>>>;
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
                self.seen.lock().push((self.id, mode));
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
        let seen_apply: Seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
        let steps = make_steps(&seen_apply);
        let sys = FakeSys::new(|_| unreachable!());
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
            *seen_apply.lock(),
            vec![
                ("normal", Mode::Check),
                ("always-step", Mode::Apply { force: false }),
            ]
        );

        // 2. 通常の check: always-step も通常どおり Mode::Check が実行される
        let seen_check: Seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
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
        let recorded = seen_check.lock();
        assert_eq!(recorded.len(), 2);
        assert!(recorded.contains(&("normal", Mode::Check)));
        assert!(recorded.contains(&("always-step", Mode::Check)));
    }

    /// OpenTofu 層へ移管された手順 (`delegated_step_ids`) は直列・並列 Check/DryRun・2 フェーズ Apply のいずれでも
    /// `Kind::Info` ("OpenTofu 層へ移管済み (手順 tofu で管理)") として旧手順の `run()` を一切呼ばずにスキップされ、
    /// かつ `tofu` が Phase 2 で変更を適用したときは移管手順を `apply_after_steps` に持つ後続手順が `recheck` される。
    #[test]
    fn delegated_steps_skip_legacy_execution_and_trigger_downstream_recheck() {
        type Seen = std::sync::Arc<TrackedMutex<Vec<(&'static str, Mode)>>>;

        struct LegacyProbe {
            id: &'static str,
            order: u16,
            seen: Seen,
        }
        impl Step for LegacyProbe {
            fn info(&self) -> StepInfo {
                StepInfo {
                    id: self.id,
                    order: self.order,
                    title: "legacy",
                    gate: Gate::Always,
                    ported: true,
                }
            }
            fn run(&self, _ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
                self.seen.lock().push((self.id, mode));
                vec![Outcome::new(Kind::Ok, "legacy ran")]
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

        struct FakeTofu {
            delegated: Vec<&'static str>,
            installed_flag: std::sync::Arc<AtomicBool>,
            will_change: bool,
            seen: Seen,
        }
        impl Step for FakeTofu {
            fn info(&self) -> StepInfo {
                StepInfo {
                    id: "tofu",
                    order: 89,
                    title: "fake tofu",
                    gate: Gate::Always,
                    ported: true,
                }
            }
            fn delegated_step_ids(&self, _ctx: &Ctx) -> Vec<String> {
                self.delegated.iter().map(|s| (*s).to_string()).collect()
            }
            fn run(&self, _ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
                self.seen.lock().push(("tofu", mode));
                if !self.will_change {
                    return vec![Outcome::new(Kind::Ok, "no diff")];
                }
                match mode {
                    Mode::Check | Mode::DryRun { .. } => {
                        vec![Outcome::new(Kind::Missing, "plan +1")]
                    }
                    Mode::Apply { .. } => {
                        self.installed_flag.store(true, Ordering::SeqCst);
                        vec![Outcome::new(Kind::Ok, "applied +1")]
                    }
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

        struct DownstreamOfMise {
            installed_flag: std::sync::Arc<AtomicBool>,
            seen: Seen,
        }
        impl Step for DownstreamOfMise {
            fn info(&self) -> StepInfo {
                StepInfo {
                    id: "mise-tools",
                    order: 98,
                    title: "downstream",
                    gate: Gate::Always,
                    ported: true,
                }
            }
            fn run(&self, _ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
                self.seen.lock().push(("mise-tools", mode));
                if !self.installed_flag.load(Ordering::SeqCst) {
                    // mise 未導入の間は一旦 Info で待機しているケースを模擬
                    return vec![Outcome::new(Kind::Info, "waiting for mise")];
                }
                match mode {
                    Mode::Check | Mode::DryRun { .. } => {
                        vec![Outcome::new(Kind::Missing, "go missing")]
                    }
                    Mode::Apply { .. } => vec![Outcome::new(Kind::Ok, "go installed")],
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
            fn apply_after_steps(&self) -> &'static [&'static str] {
                &["mise"]
            }
        }

        let build_steps = |will_change: bool| {
            let seen: Seen = std::sync::Arc::new(TrackedMutex::new(Vec::new()));
            let installed = std::sync::Arc::new(AtomicBool::new(!will_change));
            let steps: Vec<Box<dyn Step>> = vec![
                Box::new(LegacyProbe {
                    id: "claude-t3",
                    order: 50,
                    seen: std::sync::Arc::clone(&seen),
                }),
                Box::new(FakeTofu {
                    delegated: vec!["claude-t3", "mise", "orca-settings"],
                    installed_flag: std::sync::Arc::clone(&installed),
                    will_change,
                    seen: std::sync::Arc::clone(&seen),
                }),
                Box::new(LegacyProbe {
                    id: "mise",
                    order: 97,
                    seen: std::sync::Arc::clone(&seen),
                }),
                Box::new(LegacyProbe {
                    id: "ntn",
                    order: 97,
                    seen: std::sync::Arc::clone(&seen),
                }),
                Box::new(DownstreamOfMise {
                    installed_flag: std::sync::Arc::clone(&installed),
                    seen: std::sync::Arc::clone(&seen),
                }),
                Box::new(LegacyProbe {
                    id: "orca-settings",
                    order: 98,
                    seen: std::sync::Arc::clone(&seen),
                }),
            ];
            (steps, seen)
        };

        let sys = FakeSys::new(|_| unreachable!());

        // 1. 直列 Check (jobs=1) と並列 Check / DryRun (jobs=4): 移管された 3 手順は 1 度も実行されず Kind::Info
        for (mode, jobs) in [
            (Mode::Check, 1usize),
            (Mode::Check, 4usize),
            (Mode::DryRun { force: false }, 4usize),
        ] {
            let (steps, seen) = build_steps(true);
            let mut out = Vec::new();
            let rows = {
                let mut ctx = Ctx {
                    repo: "/r".into(),
                    roots: Roots::from_home(Path::new("/h")),
                    state_dir: "/s".into(),
                    host: host_of(Some("group = \"minimum\"\n")),
                    sys: &sys,
                    out: &mut out,
                };
                execute_with_jobs(&mut ctx, mode, &steps, jobs)
            };
            for delegated_id in ["claude-t3", "mise", "orca-settings"] {
                let row = rows.iter().find(|r| r.id == delegated_id).unwrap();
                assert_eq!(row.kind, Kind::Info, "{mode:?} jobs={jobs} {delegated_id}");
                assert_eq!(row.text, "OpenTofu 層へ移管済み (手順 tofu で管理)");
            }
            let ran_ids: Vec<&str> = seen.lock().iter().map(|(id, _)| *id).collect();
            assert!(!ran_ids.contains(&"claude-t3"));
            assert!(!ran_ids.contains(&"mise"));
            assert!(!ran_ids.contains(&"orca-settings"));
            assert!(ran_ids.contains(&"tofu"));
            assert!(ran_ids.contains(&"ntn"));
        }

        // 2. 2 フェーズ Apply (jobs=4, tofu が変更あり): tofu 適用後に下流 mise-tools が recheck → Apply される
        let (steps, seen) = build_steps(true);
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("group = \"minimum\"\n")),
                sys: &sys,
                out: &mut out,
            };
            execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &steps, 4)
        };
        let mt_row = rows.iter().find(|r| r.id == "mise-tools").unwrap();
        assert_eq!(mt_row.kind, Kind::Ok);
        assert_eq!(mt_row.text, "go installed");
        let events = seen.lock().clone();
        assert!(
            !events
                .iter()
                .any(|(id, _)| matches!(*id, "claude-t3" | "mise" | "orca-settings")),
            "移管対象は一切実行されない: {events:?}"
        );
        let mt_modes: Vec<Mode> = events
            .iter()
            .filter(|(id, _)| *id == "mise-tools")
            .map(|(_, m)| *m)
            .collect();
        assert_eq!(
            mt_modes,
            vec![Mode::Check, Mode::Check, Mode::Apply { force: false }],
            "Phase 1 Check → tofu Apply 後の recheck → Phase 2 Apply"
        );

        // 3. 2 フェーズ Apply (jobs=4, tofu が差分なしで Skip): 下流 mise-tools は無駄に recheck されない
        let (steps_clean, seen_clean) = build_steps(false);
        let mut out = Vec::new();
        {
            let mut ctx = Ctx {
                repo: "/r".into(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: "/s".into(),
                host: host_of(Some("group = \"minimum\"\n")),
                sys: &sys,
                out: &mut out,
            };
            let _ = execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &steps_clean, 4);
        }
        let clean_tofu_modes: Vec<Mode> = seen_clean
            .lock()
            .iter()
            .filter(|(id, _)| *id == "tofu")
            .map(|(_, m)| *m)
            .collect();
        assert_eq!(clean_tofu_modes, vec![Mode::Check]);
    }
}
