//! ハブ側切り離し裏監視ループ (`pjp hub child-watch watch`)。
//!
//! - ハブ端末ごとの OS ファイルロック (`<state_dir>/<hub>.lock`) で単一インスタンスを保証する。
//! - 控え TSV に残る `live` な各子をハブホスト側から `hc get` で定期確認し、
//!   未通知の完了・停止遷移 (`done` / `idle` / `blocked` / `error` / `ended`) を検知する。
//! - 検知時はハブ端末が `live`・非 `working`/非 `blocked`・空プロンプト (`screen_is_idle_candidate`) に
//!   なるのを待って、ローカルの `hc send <hub> -- <集約通知>` (`HC_TERMINAL_ID` 除去) で起こす。
//! - 送信後にプロンプト入力欄へ文が残っていれば `hc keys <hub> enter` を最大 2 回追撃する。
//! - 通知済み記録を `<state_dir>/<hub>.json` へ原子的に書き、連投を防ぐ。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pjp_core::herdr;
use pjp_core::lock;
use pjp_core::process::{self, Cmd, Output};
use pjp_core::sleep;
use serde_json::Value;

use super::ledger::{self, ChildRow};
use super::{
    ChildRecord, DEFAULT_POLL_INTERVAL_MS, DEFAULT_TIMEOUT_MS, ENV_INTERVAL_MS, ENV_TIMEOUT_MS,
    MIN_POLL_INTERVAL_MS, Notified, load_state, lock_path, save_state, state_path,
};
use crate::compact_guard::dispatch::{prompt_holds_text, screen_is_idle_candidate};

/// `Stop` hook 終了後、TUI がプロンプトへ戻るまでの既定の初期待機上限。
const INITIAL_DELAY_CAP: Duration = Duration::from_millis(1500);
/// ハブが busy (working / 入力途中) の間に再確認する間隔の上限。
const HUB_BUSY_RETRY_CAP: Duration = Duration::from_secs(5);
/// `hc send` 後にプロンプト残存を確かめるまでの既定待機上限。
const VERIFY_DELAY_CAP: Duration = Duration::from_millis(500);
/// 送信後に残存文を押し出す Enter 追撃の最大回数。
const MAX_RETRY_ENTERS: usize = 2;
/// `hc get` / `hc read` / `hc keys` の 1 回の呼び出しタイムアウト。
const HC_CMD_TIMEOUT: Duration = Duration::from_secs(15);
/// `hc send` の 1 回の呼び出しタイムアウト。
const HC_SEND_TIMEOUT: Duration = Duration::from_secs(30);

/// `watch` 裏プロセスの引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub hub: String,
    pub children_file: PathBuf,
    pub state_dir: PathBuf,
    pub interval: Duration,
    pub timeout: Duration,
    pub initial_delay: Option<Duration>,
    pub verify_delay: Option<Duration>,
}

impl Options {
    /// 環境変数 (`PJP_CHILD_WATCH_INTERVAL_MS`・`PJP_CHILD_WATCH_TIMEOUT_MS`) を既定値として
    /// 解釈し、明示引数があればそちらを優先する。
    pub fn resolve_durations(
        cli_interval_ms: Option<u64>,
        cli_timeout_ms: Option<u64>,
    ) -> (Duration, Duration) {
        let interval_ms = cli_interval_ms
            .or_else(|| env_u64(ENV_INTERVAL_MS))
            .unwrap_or(DEFAULT_POLL_INTERVAL_MS)
            .max(MIN_POLL_INTERVAL_MS);
        let timeout_ms = cli_timeout_ms
            .or_else(|| env_u64(ENV_TIMEOUT_MS))
            .unwrap_or(DEFAULT_TIMEOUT_MS);
        (
            Duration::from_millis(interval_ms),
            Duration::from_millis(timeout_ms),
        )
    }
}

fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key).ok()?.trim().parse::<u64>().ok()
}

/// `watch` 終了理由 (テスト検証用)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchOutcome {
    /// 別プロセスが既にこのハブ端末の監視ロックを保持している。
    AlreadyLocked,
    /// `hc` CLI が PATH に見つからない。
    MissingCli,
    /// ハブ端末が消滅または終了した。
    HubGone,
    /// 監視対象の `live` な子が 0 件になった。
    NoChildren,
    /// 全子が通知済み (または初回 idle ベースライン済み) で稼働中の子が 0 件になった。
    AllSettled,
    /// 監視上限時間に達した。
    TimedOut,
}

/// 外部コマンド実行・待機・現在時刻の抽象 (ユニットテストで差し替え)。
pub trait WatchEnv {
    fn which(&self, name: &str) -> Option<PathBuf>;
    fn run(&self, cmd: &Cmd) -> Option<Output>;
    fn sleep(&self, d: Duration);
    /// 単調増加の現在時刻 (ミリ秒)。
    fn now_ms(&self) -> u64;
}

/// 本番の [`WatchEnv`]。
pub struct SystemWatchEnv {
    epoch: Instant,
}

impl SystemWatchEnv {
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
        }
    }
}

impl Default for SystemWatchEnv {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchEnv for SystemWatchEnv {
    fn which(&self, name: &str) -> Option<PathBuf> {
        process::find_in_path(name)
    }

    fn run(&self, cmd: &Cmd) -> Option<Output> {
        cmd.output().ok()
    }

    fn sleep(&self, d: Duration) {
        sleep::sleep(d);
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// `hc get` の取得結果。
enum GetResult {
    Found(Value),
    NotFound,
    TransientError,
}

/// 子端末 1 件の観測結果。
#[derive(Debug, Clone, PartialEq, Eq)]
enum ChildStatus {
    Working,
    Starting,
    Unreachable,
    Done { turn: u64 },
    Idle { turn: u64 },
    Blocked { turn: u64, is_error: bool },
    Ended { detail: String },
}

/// ハブへ送信待ちの通知 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingNotice {
    letter: String,
    terminal: String,
    ticket: Option<String>,
    status_label: String,
    last_seen: String,
    notified: Notified,
}

/// 裏監視の本体を実行する。
pub fn run(opts: &Options, env: &dyn WatchEnv) -> WatchOutcome {
    if env.which("hc").is_none() {
        return WatchOutcome::MissingCli;
    }

    let lp = lock_path(&opts.state_dir, &opts.hub);
    let _held = match lock::try_lock_exclusive(&lp) {
        Ok(Some(l)) => l,
        Ok(None) | Err(_) => return WatchOutcome::AlreadyLocked,
    };

    let sp = state_path(&opts.state_dir, &opts.hub);
    let mut state = load_state(&sp, &opts.hub);

    let start_ms = env.now_ms();
    let timeout_ms = u64::try_from(opts.timeout.as_millis()).unwrap_or(u64::MAX);
    let deadline_ms = start_ms.saturating_add(timeout_ms);

    let initial = opts
        .initial_delay
        .unwrap_or_else(|| INITIAL_DELAY_CAP.min(opts.interval));
    if !initial.is_zero() {
        let rem = remaining(env.now_ms(), deadline_ms);
        if rem.is_zero() && timeout_ms == 0 {
            return WatchOutcome::TimedOut;
        }
        env.sleep(initial.min(rem));
    }

    let verify_delay = opts
        .verify_delay
        .unwrap_or_else(|| VERIFY_DELAY_CAP.min(opts.interval));

    loop {
        let hub_term = match hc_get(&opts.hub, env) {
            GetResult::Found(v) => {
                if v["state"].as_str() != Some("live") {
                    return WatchOutcome::HubGone;
                }
                v
            }
            GetResult::NotFound => return WatchOutcome::HubGone,
            GetResult::TransientError => {
                let rem = remaining(env.now_ms(), deadline_ms);
                if rem.is_zero() {
                    return WatchOutcome::TimedOut;
                }
                env.sleep(opts.interval.min(rem));
                continue;
            }
        };

        let hub_ticket = hub_term["labels"]["pjp.ticket"]
            .as_str()
            .filter(|s| !s.is_empty());
        let rows = read_effective_rows(&opts.children_file, hub_ticket);
        let cleaned_addrs: BTreeSet<&str> = rows
            .iter()
            .filter(|r| r.state == "cleaned" && !r.terminal.is_empty())
            .map(|r| r.terminal.as_str())
            .collect();
        let mut dirty = false;
        for addr in cleaned_addrs {
            if state.children.remove(addr).is_some() {
                dirty = true;
            }
        }

        let live_rows: Vec<&ChildRow> = rows.iter().filter(|r| r.is_live()).collect();
        if live_rows.is_empty() {
            if dirty {
                save_state(&sp, &state);
            }
            return WatchOutcome::NoChildren;
        }

        let mut pending = Vec::new();
        let mut has_active = false;

        for row in &live_rows {
            let prev = state.children.get(&row.terminal).cloned();
            let (obs, child_ticket) = observe_child(row, prev.as_ref(), env);
            match evaluate_child(row, prev.as_ref(), obs, child_ticket) {
                Eval::Active(updated) => {
                    has_active = true;
                    if let Some(rec) = updated
                        && state.children.get(&row.terminal) != Some(&rec)
                    {
                        state.children.insert(row.terminal.clone(), rec);
                        dirty = true;
                    }
                }
                Eval::Settled(updated) => {
                    if let Some(rec) = updated
                        && state.children.get(&row.terminal) != Some(&rec)
                    {
                        state.children.insert(row.terminal.clone(), rec);
                        dirty = true;
                    }
                }
                Eval::Notify(notice) => {
                    pending.push(notice);
                }
            }
        }

        if dirty {
            save_state(&sp, &state);
        }

        if !pending.is_empty() {
            if hub_ready_for_send(&hub_term, &opts.hub, env) {
                let msg = format_notification(&pending);
                if send_to_hub(&opts.hub, &msg, verify_delay, env) {
                    for notice in &pending {
                        state.children.insert(
                            notice.terminal.clone(),
                            ChildRecord {
                                letter: notice.letter.clone(),
                                last_seen: Some(notice.last_seen.clone()),
                                notified: Some(notice.notified.clone()),
                            },
                        );
                    }
                    save_state(&sp, &state);
                    pending.clear();
                }
            }

            if !pending.is_empty() {
                let rem = remaining(env.now_ms(), deadline_ms);
                if rem.is_zero() {
                    return WatchOutcome::TimedOut;
                }
                let wait = opts.interval.min(HUB_BUSY_RETRY_CAP).min(rem);
                env.sleep(wait);
                continue;
            }
        }

        if !has_active {
            return WatchOutcome::AllSettled;
        }

        let rem = remaining(env.now_ms(), deadline_ms);
        if rem.is_zero() {
            return WatchOutcome::TimedOut;
        }
        env.sleep(opts.interval.min(rem));
    }
}

fn remaining(now_ms: u64, deadline_ms: u64) -> Duration {
    Duration::from_millis(deadline_ms.saturating_sub(now_ms))
}

/// 控え TSV を読む。指定パスが存在せず、ハブに `pjp.ticket` が付いていれば
/// 同ディレクトリ内の `<ticket>.tsv` (adopt 後) へフォールバックする。
fn read_effective_rows(children_file: &Path, hub_ticket: Option<&str>) -> Vec<ChildRow> {
    if children_file.is_file() {
        return ledger::read_rows(children_file);
    }
    if let (Some(dir), Some(ticket)) = (children_file.parent(), hub_ticket) {
        let key = ledger::sanitize_key(ticket);
        if !key.is_empty() && !key.chars().all(|c| c == '.') {
            let adopted = dir.join(format!("{key}.tsv"));
            if adopted.is_file() {
                return ledger::read_rows(&adopted);
            }
        }
    }
    Vec::new()
}

fn hc_get(addr: &str, env: &dyn WatchEnv) -> GetResult {
    let cmd = herdr::command("hc")
        .args(["get", addr, "--json"])
        .timeout(HC_CMD_TIMEOUT);
    let Some(out) = env.run(&cmd) else {
        return GetResult::TransientError;
    };
    if !out.success() {
        if is_not_found(&out) {
            return GetResult::NotFound;
        }
        return GetResult::TransientError;
    }
    match serde_json::from_str::<Value>(out.stdout.trim()) {
        Ok(v) if v.is_object() => GetResult::Found(v),
        _ => GetResult::TransientError,
    }
}

fn is_not_found(out: &Output) -> bool {
    if out.timed_out {
        return false;
    }
    if out.code == Some(3) {
        return true;
    }
    serde_json::from_str::<Value>(out.stderr.trim())
        .ok()
        .and_then(|v| v["error"]["kind"].as_str().map(str::to_owned))
        .as_deref()
        == Some("not_found")
}

fn observe_child(
    row: &ChildRow,
    prev: Option<&ChildRecord>,
    env: &dyn WatchEnv,
) -> (ChildStatus, Option<String>) {
    match hc_get(&row.terminal, env) {
        GetResult::NotFound => (
            ChildStatus::Ended {
                detail: "missing".to_owned(),
            },
            None,
        ),
        GetResult::TransientError => (ChildStatus::Unreachable, None),
        GetResult::Found(term) => {
            // 住所の再利用チェック (名前または pjp.letter 不一致なら元の端末は終了扱い)
            let name = term["name"].as_str().unwrap_or_default();
            if !row.name.is_empty() && name != row.name {
                return (
                    ChildStatus::Ended {
                        detail: "reused".to_owned(),
                    },
                    None,
                );
            }
            if let Some(letter) = term["labels"]["pjp.letter"]
                .as_str()
                .filter(|s| !s.is_empty())
                && letter != row.letter
            {
                return (
                    ChildStatus::Ended {
                        detail: "reused".to_owned(),
                    },
                    None,
                );
            }

            let ticket = term["labels"]["pjp.ticket"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned);

            if term["state"].as_str() != Some("live") {
                let code = term["exit_code"]
                    .as_i64()
                    .map_or_else(|| "?".to_owned(), |c| c.to_string());
                return (
                    ChildStatus::Ended {
                        detail: format!("code:{code}"),
                    },
                    ticket,
                );
            }

            let turn = term["turn"].as_u64().unwrap_or(0);
            match term["status"]["state"].as_str() {
                Some("working") => (ChildStatus::Working, ticket),
                Some("done") => (ChildStatus::Done { turn }, ticket),
                Some("idle") => (ChildStatus::Idle { turn }, ticket),
                Some("blocked") => (
                    ChildStatus::Blocked {
                        turn,
                        is_error: false,
                    },
                    ticket,
                ),
                Some("error") => (
                    ChildStatus::Blocked {
                        turn,
                        is_error: true,
                    },
                    ticket,
                ),
                Some(_) => (ChildStatus::Starting, ticket),
                None => {
                    let reported = term["reported"].as_bool() == Some(true);
                    let was_working = prev.and_then(|p| p.last_seen.as_deref()) == Some("working");
                    if reported || was_working {
                        (
                            ChildStatus::Ended {
                                detail: "exited".to_owned(),
                            },
                            ticket,
                        )
                    } else {
                        (ChildStatus::Starting, ticket)
                    }
                }
            }
        }
    }
}

enum Eval {
    Active(Option<ChildRecord>),
    Settled(Option<ChildRecord>),
    Notify(PendingNotice),
}

fn evaluate_child(
    row: &ChildRow,
    prev: Option<&ChildRecord>,
    obs: ChildStatus,
    ticket: Option<String>,
) -> Eval {
    match obs {
        ChildStatus::Working => Eval::Active(Some(ChildRecord {
            letter: row.letter.clone(),
            last_seen: Some("working".to_owned()),
            notified: None,
        })),
        ChildStatus::Starting => {
            let rec = match prev {
                Some(p) => p.clone(),
                None => ChildRecord {
                    letter: row.letter.clone(),
                    last_seen: Some("starting".to_owned()),
                    notified: None,
                },
            };
            Eval::Active(Some(rec))
        }
        ChildStatus::Unreachable => Eval::Active(None),
        ChildStatus::Done { turn } => {
            let notified = Notified {
                kind: "done".to_owned(),
                fingerprint: format!("done:{turn}"),
                turn: Some(turn),
            };
            if prev.and_then(|p| p.notified.as_ref()) == Some(&notified) {
                return Eval::Settled(None);
            }
            Eval::Notify(PendingNotice {
                letter: row.letter.clone(),
                terminal: row.terminal.clone(),
                ticket,
                status_label: "done".to_owned(),
                last_seen: "done".to_owned(),
                notified,
            })
        }
        ChildStatus::Blocked { turn, is_error } => {
            let kind = if is_error { "error" } else { "blocked" };
            let notified = Notified {
                kind: kind.to_owned(),
                fingerprint: format!("{kind}:{turn}"),
                turn: Some(turn),
            };
            if prev.and_then(|p| p.notified.as_ref()) == Some(&notified) {
                return Eval::Settled(None);
            }
            Eval::Notify(PendingNotice {
                letter: row.letter.clone(),
                terminal: row.terminal.clone(),
                ticket,
                status_label: kind.to_owned(),
                last_seen: kind.to_owned(),
                notified,
            })
        }
        ChildStatus::Ended { detail } => {
            let notified = Notified {
                kind: "ended".to_owned(),
                fingerprint: format!("ended:{detail}"),
                turn: None,
            };
            if prev.and_then(|p| p.notified.as_ref()) == Some(&notified) {
                return Eval::Settled(None);
            }
            let status_label = match detail.strip_prefix("code:") {
                Some(code) => format!("ended (exit {code})"),
                None => "ended".to_owned(),
            };
            Eval::Notify(PendingNotice {
                letter: row.letter.clone(),
                terminal: row.terminal.clone(),
                ticket,
                status_label,
                last_seen: "ended".to_owned(),
                notified,
            })
        }
        ChildStatus::Idle { turn } => {
            let notified = Notified {
                kind: "idle".to_owned(),
                fingerprint: format!("idle:{turn}"),
                turn: Some(turn),
            };
            let Some(prev) = prev else {
                // 初回観測時点で既に idle の子 (PR マージ待ち等) はベースライン記録のみで誤通知しない
                return Eval::Settled(Some(ChildRecord {
                    letter: row.letter.clone(),
                    last_seen: Some("idle".to_owned()),
                    notified: Some(notified),
                }));
            };
            // 既に同じ turn で done または idle を通知済みなら重複通知しない (done -> idle 自然遷移を含む)
            if let Some(prev_n) = &prev.notified {
                let same_turn_completion =
                    matches!(prev_n.kind.as_str(), "done" | "idle") && prev_n.turn == Some(turn);
                if same_turn_completion {
                    if prev.last_seen.as_deref() == Some("idle") {
                        return Eval::Settled(None);
                    }
                    return Eval::Settled(Some(ChildRecord {
                        letter: row.letter.clone(),
                        last_seen: Some("idle".to_owned()),
                        notified: Some(prev_n.clone()),
                    }));
                }
            }
            let from_active_or_blocked = matches!(
                prev.last_seen.as_deref(),
                Some("working" | "starting" | "blocked" | "error")
            );
            let turn_advanced = prev
                .notified
                .as_ref()
                .and_then(|n| n.turn)
                .is_some_and(|prev_turn| prev_turn != turn);
            if from_active_or_blocked || turn_advanced {
                Eval::Notify(PendingNotice {
                    letter: row.letter.clone(),
                    terminal: row.terminal.clone(),
                    ticket,
                    status_label: "idle".to_owned(),
                    last_seen: "idle".to_owned(),
                    notified,
                })
            } else {
                Eval::Settled(Some(ChildRecord {
                    letter: row.letter.clone(),
                    last_seen: Some("idle".to_owned()),
                    notified: Some(notified),
                }))
            }
        }
    }
}

/// ハブ端末が送信可能か (`live`・非 `working`/非 `blocked`・画面が空プロンプトかつ非スピナー)。
fn hub_ready_for_send(hub_term: &Value, hub_addr: &str, env: &dyn WatchEnv) -> bool {
    if hub_term["state"].as_str() != Some("live") {
        return false;
    }
    if matches!(
        hub_term["status"]["state"].as_str(),
        Some("working" | "blocked")
    ) {
        return false;
    }
    let read_cmd = herdr::command("hc")
        .args(["read", "--lines", "0", "--json", hub_addr])
        .timeout(HC_CMD_TIMEOUT);
    let Some(out) = env.run(&read_cmd) else {
        return false;
    };
    if !out.success() {
        return false;
    }
    let Ok(v) = serde_json::from_str::<Value>(out.stdout.trim()) else {
        return false;
    };
    v["text"].as_str().is_some_and(screen_is_idle_candidate)
}

/// 通知メッセージを組み立てる (複数件は 1 通に集約)。
fn format_notification(notices: &[PendingNotice]) -> String {
    let describe = |n: &PendingNotice| match &n.ticket {
        Some(t) => format!("子 {} ({}・{})", n.letter, n.terminal, t),
        None => format!("子 {} ({})", n.letter, n.terminal),
    };
    if let [only] = notices {
        return format!(
            "[child-watch] {} が {} になりました。未確認なら pjp child read {} で確認してください",
            describe(only),
            only.status_label,
            only.letter
        );
    }
    let items: Vec<String> = notices
        .iter()
        .map(|n| format!("{}={}", describe(n), n.status_label))
        .collect();
    let letters: Vec<&str> = notices.iter().map(|n| n.letter.as_str()).collect();
    format!(
        "[child-watch] 複数の子が停止しました ({})。未確認なら pjp child ls / pjp child read ({}) で確認してください",
        items.join("、"),
        letters.join("・")
    )
}

/// ローカルの `hc send` (`HC_TERMINAL_ID` 除去) でハブ端末へ通知を送り、
/// 入力欄に文が残っていれば Enter を最大 [`MAX_RETRY_ENTERS`] 回追撃する。
fn send_to_hub(hub_addr: &str, message: &str, verify_delay: Duration, env: &dyn WatchEnv) -> bool {
    let send_cmd = herdr::command("hc")
        .env_remove("HC_TERMINAL_ID")
        .args(["send", "--json", hub_addr, "--", message])
        .timeout(HC_SEND_TIMEOUT);
    let Some(out) = env.run(&send_cmd) else {
        return false;
    };
    if !out.success() {
        return false;
    }

    for _ in 0..MAX_RETRY_ENTERS {
        if !verify_delay.is_zero() {
            env.sleep(verify_delay);
        }
        // 確認画面 (blocked) や終了済み端末には Enter を押さない
        match hc_get(hub_addr, env) {
            GetResult::Found(t) => {
                if t["state"].as_str() != Some("live")
                    || t["status"]["state"].as_str() == Some("blocked")
                {
                    break;
                }
            }
            _ => break,
        }
        let read_cmd = herdr::command("hc")
            .args(["read", "--lines", "0", "--json", hub_addr])
            .timeout(HC_CMD_TIMEOUT);
        let Some(read_out) = env.run(&read_cmd) else {
            break;
        };
        if !read_out.success() {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(read_out.stdout.trim()) else {
            break;
        };
        let Some(screen) = v["text"].as_str() else {
            break;
        };
        if !prompt_holds_text(screen, message) {
            break;
        }
        let enter_cmd = herdr::command("hc")
            .args(["keys", "--json", hub_addr, "enter"])
            .timeout(HC_CMD_TIMEOUT);
        let _ = env.run(&enter_cmd);
    }

    true
}
