//! `~/h` ハブ (Antigravity CLI `agy`・Claude Code・Codex CLI) 向けの子完了通知取りこぼし防止 (`pjp hub child-watch stop|watch`)。
//!
//! 設計詳細は dotfiles-private の `docs/superpowers/specs/2026-12-26-agy-hub-child-watch-design.md`。
//!
//! - `stop`: 各エージェントの `Stop` hook から同期実行される (常に終了コード 0・fail-open。
//!   `--agent agy` では `{"decision":"allow"}` を出力、`--agent claude` / `--agent codex` では空 stdout)。
//!   `HC_TERMINAL_ID` 未設定の非 herdr 会話では呼び出し元側の EPIPE を防ぐために stdin を読み切ったうえで、
//!   JSON パース・ファイル I/O・サブプロセス呼び出しなしで即終了し、
//!   `~/h` 系ハブのトップレベル会話で、ロックが空いており、
//!   控え (`<XDG_STATE_HOME>/pjp/children/<key>.tsv`) に `live` な子がいるときだけ、
//!   切り離し裏プロセス (`pjp-hub child-watch watch`) を起動する。
//! - `watch`: ハブホスト側で切り離されて動作し、ハブ端末ごとの OS ファイルロックで多重起動を防ぎつつ
//!   控えと各子の `hc get` 状態を定期ポーリングする。未通知の完了・停止遷移を検知すると、
//!   ハブ端末の idle・空プロンプトを確認してローカル `hc send <hub>` で起こす。

pub mod ledger;
pub mod watch;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pjp_core::herdr;
use pjp_core::lock;
use pjp_core::paths;
use pjp_core::process::Cmd;
use pjp_core::text::{decode_text, write_atomic};
use serde_json::{Value, json};

use crate::compact_guard::{self, Spawner};
use crate::flavor::Flavor;
use crate::git::Git;
use crate::init::SKILL_KEY;

/// `Stop` hook で常に返す JSON 1 行。
pub const ALLOW_JSON: &str = compact_guard::ALLOW_JSON;

/// 状態・ロックファイルのサブディレクトリ (`<state_dir>/child-watch`)。
pub const WATCH_STATE_SUBDIR: &str = "child-watch";

/// テスト・調整用の上書き環境変数 (ミリ秒)。
pub const ENV_INTERVAL_MS: &str = "PJP_CHILD_WATCH_INTERVAL_MS";
pub const ENV_TIMEOUT_MS: &str = "PJP_CHILD_WATCH_TIMEOUT_MS";

/// 既定のポーリング間隔 (20 秒)。
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 20_000;
/// 既定の上限タイムアウト (4 時間)。
pub const DEFAULT_TIMEOUT_MS: u64 = 4 * 60 * 60 * 1000;
/// ポーリング間隔の安全下限 (10 ms)。
pub const MIN_POLL_INTERVAL_MS: u64 = 10;

/// `stop` hook 内でローカル `hc get <hub>` を待つ上限時間 (hook timeout 10s より十分に短く保つ)。
const STOP_HC_TIMEOUT: Duration = Duration::from_secs(2);

/// `Stop` hook の呼び出し元エージェント (`--agent agy|claude|codex`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Agy,
    Claude,
    Codex,
}

impl Agent {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "agy" => Some(Self::Agy),
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }
}

/// `stop` 判定時の環境コンテキスト (テスト時は偽値を渡す)。
pub struct Context {
    pub home: Option<PathBuf>,
    pub state_dir: Option<PathBuf>,
    pub git: Option<Git>,
    pub hc_terminal_id: Option<String>,
    pub windows: bool,
    pub self_exe: Option<PathBuf>,
    pub cwd: Option<PathBuf>,
}

impl Context {
    pub fn from_env() -> Self {
        let hc_terminal_id = env_nonempty("HC_TERMINAL_ID");
        if hc_terminal_id.is_none() {
            return Self {
                home: None,
                state_dir: None,
                git: None,
                hc_terminal_id: None,
                windows: cfg!(windows),
                self_exe: None,
                cwd: None,
            };
        }
        Self {
            home: paths::home_dir().ok(),
            state_dir: paths::pjp_state_dir().ok(),
            git: Git::find(),
            hc_terminal_id,
            windows: cfg!(windows),
            self_exe: std::env::current_exe().ok(),
            cwd: std::env::current_dir().ok(),
        }
    }
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

/// 通知済み状態の記録 (子端末ごと)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notified {
    pub kind: String,
    pub fingerprint: String,
    pub turn: Option<u64>,
}

/// 監視対象の子端末ごとの直近観測・通知済み記録。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildRecord {
    pub letter: String,
    pub last_seen: Option<String>,
    pub notified: Option<Notified>,
}

/// ハブ端末ごとの永続化状態 (`<state_dir>/child-watch/<hub>.json`)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WatchState {
    pub hub: String,
    pub children: BTreeMap<String, ChildRecord>,
}

impl WatchState {
    fn from_value(v: &Value) -> Self {
        let hub = v["hub"].as_str().unwrap_or_default().to_owned();
        let mut children = BTreeMap::new();
        if let Some(obj) = v["children"].as_object() {
            for (addr, item) in obj {
                let notified = item.get("notified").and_then(|n| {
                    let kind = n["kind"].as_str()?.to_owned();
                    let fingerprint = n["fingerprint"].as_str()?.to_owned();
                    let turn = n["turn"].as_u64();
                    Some(Notified {
                        kind,
                        fingerprint,
                        turn,
                    })
                });
                children.insert(
                    addr.clone(),
                    ChildRecord {
                        letter: item["letter"].as_str().unwrap_or_default().to_owned(),
                        last_seen: item["last_seen"].as_str().map(str::to_owned),
                        notified,
                    },
                );
            }
        }
        Self { hub, children }
    }

    fn to_value(&self) -> Value {
        let mut children = serde_json::Map::new();
        for (addr, rec) in &self.children {
            let notified = rec.notified.as_ref().map_or(Value::Null, |n| {
                json!({
                    "kind": n.kind,
                    "fingerprint": n.fingerprint,
                    "turn": n.turn,
                })
            });
            children.insert(
                addr.clone(),
                json!({
                    "letter": rec.letter,
                    "last_seen": rec.last_seen,
                    "notified": notified,
                }),
            );
        }
        json!({
            "version": 1,
            "hub": self.hub,
            "children": Value::Object(children),
        })
    }
}

/// ロックファイルのパス (`<watch_state_dir>/<sanitized_hub>.lock`)。
pub fn lock_path(watch_state_dir: &Path, hub: &str) -> PathBuf {
    let key = safe_hub_key(hub);
    watch_state_dir.join(format!("{key}.lock"))
}

/// 状態ファイルのパス (`<watch_state_dir>/<sanitized_hub>.json`)。
pub fn state_path(watch_state_dir: &Path, hub: &str) -> PathBuf {
    let key = safe_hub_key(hub);
    watch_state_dir.join(format!("{key}.json"))
}

/// デフォルトの `child-watch` 状態ディレクトリ (`<pjp_state_dir>/child-watch`)。
pub fn default_watch_state_dir() -> Option<PathBuf> {
    paths::pjp_state_dir()
        .ok()
        .map(|d| d.join(WATCH_STATE_SUBDIR))
}

fn safe_hub_key(hub: &str) -> String {
    let clean = ledger::sanitize_key(hub);
    if clean.is_empty() || clean.chars().all(|c| c == '.') {
        "hub".to_owned()
    } else {
        clean
    }
}

pub(crate) fn load_state(path: &Path, hub: &str) -> WatchState {
    let mut state = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .map(|v| WatchState::from_value(&v))
        .unwrap_or_default();
    if state.hub.is_empty() {
        state.hub = hub.to_owned();
    }
    state
}

pub(crate) fn save_state(path: &Path, state: &WatchState) {
    if let Ok(mut text) = serde_json::to_string_pretty(&state.to_value()) {
        text.push('\n');
        let _ = write_atomic(path, &text);
    }
}

/// `Stop` hook の判定を実行し、必要に応じてハブ側裏監視 (`pjp-hub child-watch watch`) を切り離し起動する。
/// 常に `{"decision":"allow"}` を返す (`agy` 向け・fail-open)。
pub fn stop(
    input: &[u8],
    ctx: &Context,
    env: &dyn watch::WatchEnv,
    spawner: &dyn Spawner,
) -> String {
    stop_for_agent(input, Agent::Agy, ctx, env, spawner).unwrap_or_else(|| ALLOW_JSON.to_owned())
}

/// エージェントごとの `Stop` hook の出力契約に合わせて判定を実行する (常に fail-open)。
///
/// - `Agent::Agy`: `Some({"decision":"allow"})`
/// - `Agent::Claude` / `Agent::Codex`: `None` (空 stdout・終了コード 0)
pub fn stop_for_agent(
    input: &[u8],
    agent: Agent,
    ctx: &Context,
    env: &dyn watch::WatchEnv,
    spawner: &dyn Spawner,
) -> Option<String> {
    let _ = try_start_watcher(input, agent, ctx, env, spawner);
    match agent {
        Agent::Agy => Some(ALLOW_JSON.to_owned()),
        Agent::Claude | Agent::Codex => None,
    }
}

fn try_start_watcher(
    input: &[u8],
    agent: Agent,
    ctx: &Context,
    env: &dyn watch::WatchEnv,
    spawner: &dyn Spawner,
) -> bool {
    // 非 herdr 会話 (HC_TERMINAL_ID 未設定) ではファイル I/O やサブプロセス呼び出しなしで即戻る
    let Some(hub) = ctx.hc_terminal_id.as_deref() else {
        return false;
    };

    let Some(v) = parse_input_for_agent(input, agent) else {
        return false;
    };

    // ユーザーが手動キャンセルしたとき・/exit で終了するときは起動しない
    if v["terminationReason"].as_str() == Some("USER_CANCELED") {
        return false;
    }
    let last_user = v["lastUserInput"].as_str().unwrap_or("");
    if is_exit_command(last_user) {
        return false;
    }

    // subagent は親端末の環境変数を継承しているため絶対に起動しない
    if is_subagent_payload(&v) {
        return false;
    }

    let Some(state_dir) = ctx.state_dir.as_deref() else {
        return false;
    };
    let Some(self_exe) = ctx.self_exe.as_deref() else {
        return false;
    };

    if !is_hc_hub(&v, ctx) {
        return false;
    }

    // 既にこのハブ端末の監視プロセスが動いていれば hc get を呼ばずに即戻る
    let watch_dir = state_dir.join(WATCH_STATE_SUBDIR);
    let lp = lock_path(&watch_dir, hub);
    match lock::try_lock_exclusive(&lp) {
        Ok(Some(held)) => drop(held),
        Ok(None) | Err(_) => return false,
    }

    if env.which("hc").is_none() {
        return false;
    }

    // ローカル hc get <hub> で pjp.role != child と pjp.ticket を確認する
    let get_cmd = herdr::command("hc")
        .args(["get", hub, "--json"])
        .timeout(STOP_HC_TIMEOUT);
    let Some(out) = env.run(&get_cmd) else {
        return false;
    };
    if !out.success() {
        return false;
    }
    let Ok(term) = serde_json::from_str::<Value>(out.stdout.trim()) else {
        return false;
    };
    if term["state"].as_str() != Some("live") {
        return false;
    }
    if term["labels"]["pjp.role"].as_str() == Some("child") {
        return false;
    }

    let key = term["labels"]["pjp.ticket"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map_or_else(|| ledger::terminal_key(hub), str::to_owned);
    let Some(children_file) = ledger::ledger_path(state_dir, &key) else {
        return false;
    };
    let rows = ledger::read_rows(&children_file);
    if !rows.iter().any(ledger::ChildRow::is_live) {
        return false;
    }

    let cmd = Cmd::new(self_exe).args([
        "child-watch",
        "watch",
        "--hub",
        hub,
        "--children-file",
        &children_file.to_string_lossy(),
        "--state-dir",
        &watch_dir.to_string_lossy(),
    ]);
    spawner.spawn(&cmd)
}

fn is_subagent_payload(v: &Value) -> bool {
    let conv_id = v["conversationId"].as_str().unwrap_or("");
    let root_id = v["rootConversationId"].as_str().unwrap_or("");
    if !root_id.is_empty() && !conv_id.is_empty() && root_id != conv_id {
        return true;
    }
    if v["is_subagent"].as_bool() == Some(true) || v["subagent"].as_bool() == Some(true) {
        return true;
    }
    let parent_session = v["parent_session_id"]
        .as_str()
        .or_else(|| v["parentSessionId"].as_str())
        .unwrap_or("");
    !parent_session.trim().is_empty()
}

/// `hc` ハブ (`~/h`・`~/.herdr/worktrees/h/...`、または `git config pjp.hub.skill == pjp-hc-hub`) か判定する。
pub fn is_hc_hub(input: &Value, ctx: &Context) -> bool {
    let fallback_cwd = ctx.cwd.as_ref().map(|p| p.to_string_lossy().into_owned());
    let Some(cwd_str) = input["cwd"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            input["workspacePaths"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
        })
        .or(fallback_cwd.as_deref().filter(|s| !s.trim().is_empty()))
    else {
        return false;
    };

    if is_hc_hub_path(cwd_str, ctx.home.as_deref(), ctx.windows) {
        return true;
    }

    let cwd_path = expand_input_path(cwd_str, ctx.home.as_deref(), ctx.windows);
    if let Some(git) = &ctx.git
        && let Some(skill) = git.config(&cwd_path, SKILL_KEY)
        && Flavor::from_skill(&skill) == Some(Flavor::Hc)
    {
        return true;
    }

    false
}

/// `cwd` が既定の `hc` ハブ配置 (`~/h`・`~/.herdr/worktrees/h/...`) の下にあるか。
pub fn is_hc_hub_path(cwd: &str, home: Option<&Path>, windows: bool) -> bool {
    let Some(home) = home else {
        return false;
    };
    let cwd_norm = paths::normalize_for_compare(cwd, windows);
    let home_norm = paths::normalize_for_compare(&home.to_string_lossy(), windows);
    if home_norm.is_empty() || home_norm == "/" {
        return false;
    }
    let Some(rest) = cwd_norm.strip_prefix(&home_norm) else {
        return false;
    };
    let Some(rel) = rest.strip_prefix('/') else {
        return false;
    };
    const PREFIXES: [&str; 2] = ["h", ".herdr/worktrees/h"];
    PREFIXES
        .iter()
        .any(|p| rel == *p || rel.starts_with(&format!("{p}/")))
}

fn expand_input_path(raw: &str, home: Option<&Path>, windows: bool) -> PathBuf {
    let msys = windows.then(|| paths::from_msys(raw)).flatten();
    let raw = msys.as_deref().unwrap_or(raw);
    match home {
        Some(h) => paths::expand_tilde(std::ffi::OsStr::new(raw), h, windows),
        None => PathBuf::from(raw),
    }
}

fn is_exit_command(last_user_input: &str) -> bool {
    let trimmed = last_user_input.trim_start();
    matches!(
        trimmed.strip_prefix("/exit"),
        Some(rest) if rest.is_empty() || rest.starts_with(char::is_whitespace)
    )
}

fn parse_input_for_agent(input: &[u8], agent: Agent) -> Option<Value> {
    let text = decode_text(input);
    if text.trim().is_empty() {
        return match agent {
            Agent::Agy => None,
            Agent::Claude | Agent::Codex => Some(Value::Object(serde_json::Map::new())),
        };
    }
    serde_json::from_str::<Value>(&text)
        .ok()
        .filter(Value::is_object)
}
