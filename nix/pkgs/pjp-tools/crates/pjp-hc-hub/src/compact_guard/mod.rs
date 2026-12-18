//! Antigravity CLI (`agy`) 向けの長大コンテキスト早期警告・反復崩壊ブレーキおよびハブ自動 `/compact`
//! (`pjp hub compact-guard pre-invocation|stop|auto-compact`)。
//!
//! 設計詳細は dotfiles-private の `docs/superpowers/specs/2026-12-18-agy-compact-guard-design.md`。
//!
//! - `pre-invocation`: 全会話向け (案 B)。`PreInvocation` のクリティカルパスで同期実行されるため常に終了コード 0
//!   (fail-open、`{}` または `injectSteps` / `terminationBehavior:"terminate"` の 1 行 ASCII JSON)。
//! - `stop`: ハブ (`~/o`・`~/h` かつ `ORCA_TERMINAL_HANDLE` / `HC_TERMINAL_ID`) 向け (案 A)。常に
//!   `{"decision":"allow"}` を返して終了コード 0。発火条件とクールダウンを通過したときのみ、切り離した裏プロセス
//!   (`pjp-hub compact-guard auto-compact`) を起動する。
//! - `auto-compact`: 切り離された裏プロセス。端末の idle を確認してから `/compact` + Enter を送る。

pub mod dispatch;
pub mod repetition;
pub mod transcript;

#[cfg(test)]
mod tests;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use pjp_core::paths;
use pjp_core::process::{self, Cmd};
use pjp_core::text::{decode_text, json_ascii};
use pjp_core::time;
use serde_json::{Value, json};

use crate::flavor::Flavor;
use crate::git::Git;
use crate::init::SKILL_KEY;

/// `PreInvocation` で何もしないときの JSON 1 行。
pub const EMPTY_JSON: &str = "{}";
/// `Stop` で常に返す JSON 1 行。
pub const ALLOW_JSON: &str = r#"{"decision":"allow"}"#;

/// 残量 % キャッシュの鮮度上限 (5 分)。
pub const CACHE_MAX_AGE_SECS: i64 = 300;
/// 残量 % しきい値 (Tier 1 / 2 / 3)。
pub const PCT_TIER1: f64 = 25.0;
pub const PCT_TIER2: f64 = 15.0;
pub const PCT_TIER3: f64 = 5.0;
/// トークン数フォールバックしきい値 (Tier 1 / 2 / 3)。
pub const TOKENS_TIER1: u64 = 300_000;
pub const TOKENS_TIER2: u64 = 380_000;
pub const TOKENS_TIER3: u64 = 450_000;
/// ハブ自動 `/compact` のクールダウン (秒)。
pub const AUTO_COMPACT_COOLDOWN_SECS: i64 = 180;
/// 同一 compaction 境界内で再送を許可する最小ステップ増分。
pub const AUTO_COMPACT_MIN_STEP_DELTA: u64 = 4;

/// 状態ファイル名 (`<artifactDirectoryPath>/scratch/` の下)。
pub const STATE_FILE_NAME: &str = "dotfiles-compact-guard.json";
/// 残量キャッシュのサブディレクトリ (`<state>/pjp/` の下)。
pub const CONTEXT_CACHE_SUBDIR: &str = "agy-context";

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 観測されたコンテキスト使用状況。
#[derive(Debug, Clone, PartialEq)]
pub enum ContextPressure {
    /// `agy-statusline` のキャッシュ由来 (残量 %)。
    RemainingPct(f64),
    /// `transcript.jsonl` の `cache_read_tokens + input_tokens` 由来。
    Tokens(u64),
}

impl ContextPressure {
    /// 警告ティア (0: 正常、1: <=25% / >=300k、2: <=15% / >=380k、3: <=5% / >=450k)。
    pub fn tier(&self) -> u8 {
        match *self {
            ContextPressure::RemainingPct(pct) => {
                if pct <= PCT_TIER3 {
                    3
                } else if pct <= PCT_TIER2 {
                    2
                } else if pct <= PCT_TIER1 {
                    1
                } else {
                    0
                }
            }
            ContextPressure::Tokens(tok) => {
                if tok >= TOKENS_TIER3 {
                    3
                } else if tok >= TOKENS_TIER2 {
                    2
                } else if tok >= TOKENS_TIER1 {
                    1
                } else {
                    0
                }
            }
        }
    }

    /// メッセージ表示用の短い要約。
    pub fn label(&self) -> String {
        match *self {
            ContextPressure::RemainingPct(pct) => format!("残量 {:.0}%", pct.max(0.0)),
            ContextPressure::Tokens(tok) => format!("使用量 約 {}k tokens", tok / 1000),
        }
    }
}

/// 会話ごとのガード状態 (debounce・ブレーキ済みステップ・自動 `/compact` クールダウン)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuardState {
    pub checkpoint_step: u64,
    pub warned_tier: u8,
    pub last_braked_step: Option<u64>,
    pub last_auto_compact_at: Option<i64>,
    pub last_auto_compact_checkpoint: Option<u64>,
    pub last_auto_compact_step: Option<u64>,
}

impl GuardState {
    fn from_value(v: &Value) -> Self {
        Self {
            checkpoint_step: v["checkpoint_step"].as_u64().unwrap_or(0),
            warned_tier: u8::try_from(v["warned_tier"].as_u64().unwrap_or(0)).unwrap_or(0),
            last_braked_step: v["last_braked_step"].as_u64(),
            last_auto_compact_at: v["last_auto_compact_at"].as_i64(),
            last_auto_compact_checkpoint: v["last_auto_compact_checkpoint"].as_u64(),
            last_auto_compact_step: v["last_auto_compact_step"].as_u64(),
        }
    }

    fn to_value(&self) -> Value {
        json!({
            "checkpoint_step": self.checkpoint_step,
            "warned_tier": self.warned_tier,
            "last_braked_step": self.last_braked_step,
            "last_auto_compact_at": self.last_auto_compact_at,
            "last_auto_compact_checkpoint": self.last_auto_compact_checkpoint,
            "last_auto_compact_step": self.last_auto_compact_step,
        })
    }
}

/// hook 実行時の環境 (テストは偽物を渡す)。
pub struct Context {
    pub home: Option<PathBuf>,
    pub state_dir: Option<PathBuf>,
    pub git: Option<Git>,
    pub orca_terminal_handle: Option<String>,
    pub hc_terminal_id: Option<String>,
    pub now_secs: i64,
    pub windows: bool,
    pub self_exe: Option<PathBuf>,
}

impl Context {
    pub fn from_env() -> Self {
        Self {
            home: paths::home_dir().ok(),
            state_dir: paths::pjp_state_dir().ok(),
            git: Git::find(),
            orca_terminal_handle: env_nonempty("ORCA_TERMINAL_HANDLE"),
            hc_terminal_id: env_nonempty("HC_TERMINAL_ID"),
            now_secs: time::now().map(|t| t.secs).unwrap_or(0),
            windows: cfg!(windows),
            self_exe: std::env::current_exe().ok(),
        }
    }
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

/// 切り離し起動の呼び出し口 (テストでは起動コマンドを記録するだけに差し替える)。
pub trait Spawner {
    fn spawn(&self, cmd: &Cmd) -> bool;
}

/// 本番の [`Spawner`] (`pjp_core::process::spawn_detached`)。
pub struct DetachedSpawner;

impl Spawner for DetachedSpawner {
    fn spawn(&self, cmd: &Cmd) -> bool {
        process::spawn_detached(cmd).is_ok()
    }
}

/// `PreInvocation` hook の判定を実行し、stdout へ出す 1 行 ASCII JSON を返す。
pub fn pre_invocation(input: &[u8], ctx: &Context) -> String {
    let Some(v) = parse_input(input) else {
        return EMPTY_JSON.to_owned();
    };

    // ユーザーが /compact・/clear・/new・/exit を打ったターンは復旧を絶対に妨げない
    let last_user = v["lastUserInput"].as_str().unwrap_or("");
    if is_recovery_command(last_user) {
        return EMPTY_JSON.to_owned();
    }

    let conv_id = v["conversationId"].as_str().unwrap_or("");
    let root_id = v["rootConversationId"].as_str().unwrap_or("");
    let is_subagent = !root_id.is_empty() && !conv_id.is_empty() && root_id != conv_id;
    let invocation_num = v["invocationNum"].as_u64().unwrap_or(0);

    let summary = scan_transcript(&v, ctx);
    let state_path = state_file_path(&v, conv_id, ctx);
    let mut state = state_path.as_deref().map(load_state).unwrap_or_default();
    let mut state_dirty = false;

    // compaction 境界が進んだら警告・ブレーキの履歴をリセットする
    if summary.checkpoint_step != state.checkpoint_step {
        state.checkpoint_step = summary.checkpoint_step;
        state.warned_tier = 0;
        state.last_braked_step = None;
        state_dirty = true;
    }

    // 1. 反復崩壊ブレーキ (全会話・subagent 含む・全 invocationNum で優先判定)
    if let Some(planner) = &summary.latest_planner
        && state
            .last_braked_step
            .is_none_or(|prev| planner.step_index > prev)
        && let Some(rep) = repetition::detect(&planner.text)
    {
        state.last_braked_step = Some(planner.step_index);
        if let Some(p) = &state_path {
            save_state(p, &state);
        }
        return brake_json(&rep);
    }

    // 2. 早期警告 (トップレベル会話・ターン開始 invocationNum == 0 のみ)
    if !is_subagent && invocation_num == 0 {
        let pressure = measure_pressure(conv_id, &summary, ctx);
        let tier = pressure.as_ref().map_or(0, ContextPressure::tier);
        if tier == 0 {
            if state.warned_tier != 0 {
                state.warned_tier = 0;
                state_dirty = true;
            }
        } else if tier > state.warned_tier {
            state.warned_tier = tier;
            if let Some(p) = &state_path {
                save_state(p, &state);
            }
            if let Some(pressure) = pressure {
                return warning_json(&pressure, tier);
            }
        }
    }

    if state_dirty && let Some(p) = &state_path {
        save_state(p, &state);
    }

    EMPTY_JSON.to_owned()
}

/// `Stop` hook の判定を実行し、必要に応じてハブの自動 `/compact` 裏プロセスを起動する。
/// 戻り値は常に `{"decision":"allow"}`。
pub fn stop(input: &[u8], ctx: &Context, spawner: &dyn Spawner) -> String {
    let Some(v) = parse_input(input) else {
        return ALLOW_JSON.to_owned();
    };

    // ユーザーが手動キャンセルしたとき・復旧コマンド直後は発火しない
    if v["terminationReason"].as_str() == Some("USER_CANCELED") {
        return ALLOW_JSON.to_owned();
    }
    let last_user = v["lastUserInput"].as_str().unwrap_or("");
    if is_recovery_command(last_user) {
        return ALLOW_JSON.to_owned();
    }

    // subagent は親端末の環境変数を継承しているため絶対に自動 /compact を送らない
    let conv_id = v["conversationId"].as_str().unwrap_or("");
    let root_id = v["rootConversationId"].as_str().unwrap_or("");
    if !root_id.is_empty() && !conv_id.is_empty() && root_id != conv_id {
        return ALLOW_JSON.to_owned();
    }

    // ハブ判定 (端末環境変数 + ハブディレクトリ)
    let Some((backend, target)) = detect_hub_target(&v, ctx) else {
        return ALLOW_JSON.to_owned();
    };

    let summary = scan_transcript(&v, ctx);
    let pressure = measure_pressure(conv_id, &summary, ctx);
    let low_context = pressure.as_ref().is_some_and(|p| p.tier() >= 1);
    let repeated = summary
        .latest_planner
        .as_ref()
        .is_some_and(|p| repetition::detect(&p.text).is_some());

    if !low_context && !repeated {
        return ALLOW_JSON.to_owned();
    }

    let state_path = state_file_path(&v, conv_id, ctx);
    let mut state = state_path.as_deref().map(load_state).unwrap_or_default();

    let latest_step = summary.latest_planner.as_ref().map_or(0, |p| p.step_index);

    if should_suppress_auto_compact(
        &state,
        summary.checkpoint_step,
        latest_step,
        repeated,
        ctx.now_secs,
    ) {
        return ALLOW_JSON.to_owned();
    }

    let Some(self_exe) = &ctx.self_exe else {
        return ALLOW_JSON.to_owned();
    };

    // 二重起動防止のため起動前に状態を保存する
    state.checkpoint_step = summary.checkpoint_step;
    state.last_auto_compact_at = Some(ctx.now_secs);
    state.last_auto_compact_checkpoint = Some(summary.checkpoint_step);
    state.last_auto_compact_step = Some(latest_step);
    if let Some(p) = &state_path {
        save_state(p, &state);
    }

    let cmd = Cmd::new(self_exe).args([
        "compact-guard",
        "auto-compact",
        "--backend",
        backend.as_str(),
        "--target",
        &target,
    ]);
    let _ = spawner.spawn(&cmd);

    ALLOW_JSON.to_owned()
}

/// クールダウン・同一 compaction 境界での重複自動送信を抑止すべきか判定する。
fn should_suppress_auto_compact(
    state: &GuardState,
    checkpoint_step: u64,
    latest_step: u64,
    repeated: bool,
    now_secs: i64,
) -> bool {
    if let Some(last_at) = state.last_auto_compact_at
        && now_secs.saturating_sub(last_at) < AUTO_COMPACT_COOLDOWN_SECS
    {
        return true;
    }
    if state.last_auto_compact_checkpoint == Some(checkpoint_step)
        && let Some(last_step) = state.last_auto_compact_step
    {
        let progressed = latest_step >= last_step.saturating_add(AUTO_COMPACT_MIN_STEP_DELTA);
        let new_repetition = repeated && latest_step > last_step;
        if !progressed && !new_repetition {
            return true;
        }
    }
    false
}

/// ハブ会話 (`~/o`・`~/h` 系、かつ `ORCA_TERMINAL_HANDLE` または `HC_TERMINAL_ID` あり) かを判定し、
/// 送信バックエンドと端末識別子を返す。
pub fn detect_hub_target(input: &Value, ctx: &Context) -> Option<(dispatch::Backend, String)> {
    let (backend, target) = if let Some(handle) = &ctx.orca_terminal_handle {
        (dispatch::Backend::Orca, handle.clone())
    } else if let Some(id) = &ctx.hc_terminal_id {
        (dispatch::Backend::Hc, id.clone())
    } else {
        return None;
    };

    let cwd_str = input["cwd"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            input["workspacePaths"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
        })?;

    if is_hub_path(cwd_str, ctx.home.as_deref(), ctx.windows) {
        return Some((backend, target));
    }

    // パス既定外 (--dir で作ったハブ) は git config pjp.hub.skill でフォールバック判定する
    let cwd_path = expand_input_path(cwd_str, ctx.home.as_deref(), ctx.windows);
    if let Some(git) = &ctx.git
        && let Some(skill) = git.config(&cwd_path, SKILL_KEY)
        && matches!(Flavor::from_skill(&skill), Some(Flavor::Hc | Flavor::Orca))
    {
        return Some((backend, target));
    }

    None
}

/// `cwd` が既定のハブ配置 (`~/o`・`~/orca/workspaces/o/...`・`~/h`・`~/.herdr/worktrees/h/...`) の下にあるか。
pub fn is_hub_path(cwd: &str, home: Option<&Path>, windows: bool) -> bool {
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
    const PREFIXES: [&str; 4] = ["o", "orca/workspaces/o", "h", ".herdr/worktrees/h"];
    PREFIXES
        .iter()
        .any(|p| rel == *p || rel.starts_with(&format!("{p}/")))
}

/// 残量 % キャッシュを最優先で参照し、未取得・古い・compaction 前なら `transcript.jsonl` のトークン数へフォールバックする。
pub fn measure_pressure(
    conv_id: &str,
    summary: &transcript::TranscriptSummary,
    ctx: &Context,
) -> Option<ContextPressure> {
    if let Some(pct) = read_fresh_cache_pct(conv_id, summary.checkpoint_created_at, ctx) {
        return Some(ContextPressure::RemainingPct(pct));
    }
    summary
        .latest_planner
        .as_ref()
        .and_then(|p| p.context_tokens)
        .map(ContextPressure::Tokens)
}

/// `<state>/pjp/agy-context/<conv_id>.json` から鮮度条件を満たす `remaining_percentage` を読む。
fn read_fresh_cache_pct(
    conv_id: &str,
    checkpoint_created_at: Option<i64>,
    ctx: &Context,
) -> Option<f64> {
    if !is_safe_id(conv_id) {
        return None;
    }
    // dotfiles-ref.LINT.IfChange(agy-context-cache)
    let path = ctx
        .state_dir
        .as_ref()?
        .join(CONTEXT_CACHE_SUBDIR)
        .join(format!("{conv_id}.json"));
    let text = std::fs::read_to_string(&path).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let pct = v["remaining_percentage"]
        .as_f64()
        .filter(|x| x.is_finite())?;
    let updated_at = v["updated_at"].as_i64()?;
    // dotfiles-ref.LINT.ThenChange(nix/files/claude/statusline-command.sh:agy-context-cache, win/runner/src/hooks/statusline.rs:agy-context-cache)
    if ctx.now_secs.saturating_sub(updated_at) > CACHE_MAX_AGE_SECS {
        return None;
    }
    // /compact 直後に statusline 更新前の旧キャッシュを読まないよう CHECKPOINT 作成時刻と比較する
    if let Some(cp_ts) = checkpoint_created_at
        && updated_at <= cp_ts
    {
        return None;
    }
    Some(pct)
}

fn scan_transcript(input: &Value, ctx: &Context) -> transcript::TranscriptSummary {
    let Some(raw) = input["transcriptPath"].as_str().filter(|s| !s.is_empty()) else {
        return transcript::TranscriptSummary::default();
    };
    let path = expand_input_path(raw, ctx.home.as_deref(), ctx.windows);
    transcript::scan(&path)
}

fn expand_input_path(raw: &str, home: Option<&Path>, windows: bool) -> PathBuf {
    let msys = windows.then(|| paths::from_msys(raw)).flatten();
    let raw = msys.as_deref().unwrap_or(raw);
    match home {
        Some(h) => paths::expand_tilde(std::ffi::OsStr::new(raw), h, windows),
        None => PathBuf::from(raw),
    }
}

/// 復旧用スラッシュコマンド (`/compact`・`/clear`・`/new`・`/exit`) か。
pub fn is_recovery_command(last_user_input: &str) -> bool {
    let trimmed = last_user_input.trim_start();
    for cmd in ["/compact", "/clear", "/new", "/exit"] {
        if let Some(rest) = trimmed.strip_prefix(cmd)
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            return true;
        }
    }
    false
}

fn is_safe_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// 会話の状態ファイルの置き場 (`<artifactDirectoryPath>/scratch/dotfiles-compact-guard.json`、
/// 無ければ `<state>/pjp/agy-context/guard-<conv_id>.json`)。
fn state_file_path(input: &Value, conv_id: &str, ctx: &Context) -> Option<PathBuf> {
    if let Some(raw) = input["artifactDirectoryPath"]
        .as_str()
        .filter(|s| !s.is_empty())
    {
        let dir = expand_input_path(raw, ctx.home.as_deref(), ctx.windows);
        if dir.is_absolute() && dir.is_dir() {
            return Some(dir.join("scratch").join(STATE_FILE_NAME));
        }
    }
    if is_safe_id(conv_id)
        && let Some(state_dir) = &ctx.state_dir
    {
        return Some(
            state_dir
                .join(CONTEXT_CACHE_SUBDIR)
                .join(format!("guard-{conv_id}.json")),
        );
    }
    None
}

fn load_state(path: &Path) -> GuardState {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .map(|v| GuardState::from_value(&v))
        .unwrap_or_default()
}

fn save_state(path: &Path, state: &GuardState) {
    let Some(dir) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!(
        ".tmp-cg-{}-{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let Ok(mut body) = serde_json::to_string(&state.to_value()) else {
        return;
    };
    body.push('\n');
    let ok = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.flush()
    })()
    .is_ok();
    if !ok || std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn parse_input(input: &[u8]) -> Option<Value> {
    let text = decode_text(input);
    if text.trim().is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(&text)
        .ok()
        .filter(Value::is_object)
}

fn warning_json(pressure: &ContextPressure, tier: u8) -> String {
    let label = pressure.label();
    let urgency = match tier {
        3 => "危険水準",
        2 => "低水準",
        _ => "注意水準",
    };
    let sys_msg = format!(
        "[compact-guard] コンテキスト{label} ({urgency}) です。長大化による繰り返し崩壊を防ぐため、区切りがよい所でユーザーへ `/compact` の実行を案内してください。"
    );
    let user_md = format!(
        "**⚠️ コンテキスト{label} ({urgency})** — 長大化による繰り返し崩壊ループを防ぐため、区切りがよい所で `/compact` の実行を推奨します。"
    );
    json_ascii(
        &json!({
            "injectSteps": [{
                "systemMessage": {
                    "systemMessage": sys_msg,
                    "metadata": {
                        "user_markdown": user_md
                    }
                }
            }]
        })
        .to_string(),
    )
}

fn brake_json(rep: &repetition::Repetition) -> String {
    let excerpt: String = rep.line.chars().take(60).collect();
    let msg = format!(
        "[compact-guard] 直前の応答で同一行の連続反復（{} 回連続: 「{excerpt}」）を検知したため停止しました。`/compact` で会話履歴を圧縮するか、`/new` で新しい会話へ切り替えてください。",
        rep.count
    );
    json_ascii(
        &json!({
            "injectSteps": [{
                "errorMessage": {
                    "userMessage": msg
                }
            }],
            "terminationBehavior": "terminate"
        })
        .to_string(),
    )
}
