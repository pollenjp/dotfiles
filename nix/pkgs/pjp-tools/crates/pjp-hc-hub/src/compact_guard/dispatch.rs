//! ハブの自動 `/compact` (`auto-compact`) および hc 子エージェント停止時の親ハブ即座異常通知
//! (`notify-parent`) を実行する切り離し裏プロセス。
//!
//! - `auto-compact`:
//!   - Orca (`ORCA_TERMINAL_HANDLE`): `orca terminal read --screen --json` の画面ポーリングで
//!     終了済みでないことと連続 2 回の idle 候補 (空プロンプトかつ直上に実行中インジケータ無し) を確認後、
//!     `orca terminal send --text "/compact" --enter --json` で送信。スラッシュ補完メニューが最初の Enter を
//!     吸収した可能性を送信後の `orca terminal read --screen --json` で確認し、プロンプト入力欄に `/compact` が
//!     残っていれば 1 回だけ追撃 Enter を送る。
//!   - herdr (`HC_TERMINAL_ID`): `hc get` で `state == "live"` かつ `status.state` が `working`/`blocked` 以外に
//!     なるまで待機後、`hc keys` で `/ c o m p a c t` と `enter` を送信 (`hc send` は `<hc from=...>` で包まれるため
//!     使わない)。`hc read --lines 0 --json` でプロンプトに `/compact` が残っていれば 1 回だけ `enter` を追撃する。
//! - `notify-parent`:
//!   - `hc get <terminal> --json` で自端末の `parent` が非空文字列であることを確認 (`null`/空の通常会話は無視)。
//!   - `hc get <parent> --json` で親端末が `state == "live"` かつエージェント稼働中であることを確認
//!     (終了済み・シェル前面・確認不能なら送信せず静かに終了)。
//!   - `hc send --json <parent> -- <通知文>` で親ハブへ異常通知を 1 回送る。

use std::path::PathBuf;
use std::time::Duration;

use pjp_core::herdr;
use pjp_core::process::{self, Cmd, Output};
use pjp_core::sleep;
use serde_json::{Map, Value};

/// `Stop` hook 終了後、TUI がプロンプトへ戻るまでの初期待機。
const INITIAL_DELAY: Duration = Duration::from_millis(1500);
/// idle 確認後の短い落ち着き待ち。
const SETTLE_DELAY: Duration = Duration::from_millis(300);
/// `hc keys` で `/compact` を打ってから Enter を押すまでの待ち。
const KEYS_ENTER_DELAY: Duration = Duration::from_millis(200);
/// 送信後に入力欄へ `/compact` が残っていないか見直すまでの待ち。
const VERIFY_DELAY: Duration = Duration::from_millis(500);
/// Orca 画面ポーリングの最大回数 (500ms × 30 = 15 秒)。
const ORCA_POLL_ATTEMPTS: usize = 30;
const ORCA_POLL_INTERVAL: Duration = Duration::from_millis(500);
/// Orca 画面ポーリングで idle 確定とみなす連続回数 (ステップ遷移中の誤判定を防ぐ)。
const ORCA_IDLE_STREAK_REQUIRED: usize = 2;
/// `orca` CLI 呼び出し自体のタイムアウト。
const ORCA_CMD_TIMEOUT: Duration = Duration::from_secs(15);
/// プロンプト行直上で実行中インジケータを確認する非空・非区切り線の最大行数。
const BUSY_LOOKBACK_LINES: usize = 5;
/// `hc` ポーリングの最大回数 (500ms × 30 = 15 秒)。
const HC_POLL_ATTEMPTS: usize = 30;
const HC_POLL_INTERVAL: Duration = Duration::from_millis(500);
/// `hc` 1 回の呼び出しタイムアウト。
const HC_CMD_TIMEOUT: Duration = Duration::from_secs(10);

/// 送信先バックエンド。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Orca,
    Hc,
}

impl Backend {
    pub fn as_str(self) -> &'static str {
        match self {
            Backend::Orca => "orca",
            Backend::Hc => "hc",
        }
    }

    pub fn from_str_name(s: &str) -> Option<Self> {
        match s {
            "orca" => Some(Backend::Orca),
            "hc" => Some(Backend::Hc),
            _ => None,
        }
    }
}

/// `auto-compact` 裏プロセスの引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub backend: Backend,
    pub target: String,
}

/// 裏プロセスの送信結果 (テストで検証しやすい形)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchOutcome {
    /// `/compact` を送信した (追撃 Enter なし)。
    Sent,
    /// `/compact` 送信後、プロンプト残存を検知して Enter を 1 回追撃した。
    SentWithRetryEnter,
    /// バックエンド CLI が見つからない。
    MissingCli,
    /// 端末が idle にならなかった / 終了 / blocked のため送信を見送った。
    NotIdle,
    /// 送信コマンドが失敗した。
    SendFailed,
}

/// `notify-parent` 裏プロセスの引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotifyOptions {
    pub terminal: String,
    pub reason: String,
}

/// 親ハブ異常通知の結果 (テストで検証しやすい形)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyOutcome {
    /// 親ハブへ `hc send` で異常通知を送った。
    Sent,
    /// `hc` CLI が見つからない。
    MissingCli,
    /// 自端末の取得または JSON 解釈に失敗した。
    SelfUnavailable,
    /// `parent` が null または空のため通常会話とみなし何もしなかった。
    NoParent,
    /// 親端末の取得または JSON 解釈に失敗した。
    ParentUnavailable,
    /// 親端末が終了済み・シェル前面・稼働確認不能のため送信を見送った。
    ParentNotRunning,
    /// `hc send` が失敗した。
    SendFailed,
}

/// 外部コマンド実行と待機を差し替えるトレイト (ユニットテスト用)。
pub trait Executor {
    fn which(&self, name: &str) -> Option<PathBuf>;
    fn run(&self, cmd: &Cmd) -> Option<Output>;
    fn sleep(&self, d: Duration);
    fn windows(&self) -> bool {
        cfg!(windows)
    }
    fn descendant_names(&self, pid: u32) -> std::io::Result<Vec<String>> {
        process::descendant_names(pid)
    }
}

/// 本番の [`Executor`]。
pub struct SystemExecutor;

impl Executor for SystemExecutor {
    fn which(&self, name: &str) -> Option<PathBuf> {
        process::find_in_path(name)
    }

    fn run(&self, cmd: &Cmd) -> Option<Output> {
        cmd.output().ok()
    }

    fn sleep(&self, d: Duration) {
        sleep::sleep(d);
    }
}

/// 裏プロセスの本体を実行する。
pub fn run(opts: &Options, exec: &dyn Executor) -> DispatchOutcome {
    exec.sleep(INITIAL_DELAY);
    match opts.backend {
        Backend::Orca => dispatch_orca(&opts.target, exec),
        Backend::Hc => dispatch_hc(&opts.target, exec),
    }
}

/// hc 子エージェントの異常停止を親ハブへ 1 回通知する。
/// 親が不在・終了済み・シェル前面・確認不能な場合は何も送らず静かに終了する。
pub fn notify_parent(opts: &NotifyOptions, exec: &dyn Executor) -> NotifyOutcome {
    if exec.which("hc").is_none() {
        return NotifyOutcome::MissingCli;
    }

    let self_cmd = herdr::command("hc")
        .args(["get", &opts.terminal, "--json"])
        .timeout(HC_CMD_TIMEOUT);
    let Some(me) = exec
        .run(&self_cmd)
        .filter(Output::success)
        .and_then(|o| parse_json_object(&o.stdout))
    else {
        return NotifyOutcome::SelfUnavailable;
    };

    let Some(parent) = me["parent"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return NotifyOutcome::NoParent;
    };

    let letter = me["labels"]["pjp.letter"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ticket = me["labels"]["pjp.ticket"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let parent_cmd = herdr::command("hc")
        .args(["get", parent, "--json"])
        .timeout(HC_CMD_TIMEOUT);
    let Some(parent_term) = exec
        .run(&parent_cmd)
        .filter(Output::success)
        .and_then(|o| parse_json_object(&o.stdout))
    else {
        return NotifyOutcome::ParentUnavailable;
    };

    if !parent_agent_is_running(exec, &parent_term) {
        return NotifyOutcome::ParentNotRunning;
    }

    let message = format_parent_notice(&opts.terminal, letter, ticket, &opts.reason);
    let send_cmd = herdr::command("hc")
        .args(["send", "--json", parent, "--", &message])
        .timeout(HC_CMD_TIMEOUT);
    let Some(out) = exec.run(&send_cmd) else {
        return NotifyOutcome::SendFailed;
    };
    if !out.success() {
        return NotifyOutcome::SendFailed;
    }
    if let Some(v) = parse_json_object(&out.stdout)
        && v.get("error").is_some_and(|e| !e.is_null())
    {
        return NotifyOutcome::SendFailed;
    }

    NotifyOutcome::Sent
}

fn format_parent_notice(
    terminal_id: &str,
    letter: Option<&str>,
    ticket: Option<&str>,
    reason: &str,
) -> String {
    let ident = match (letter, ticket) {
        (Some(l), Some(t)) => format!("子 {l} ({t} / {terminal_id})"),
        (Some(l), None) => format!("子 {l} ({terminal_id})"),
        (None, Some(t)) => format!("{t} ({terminal_id})"),
        (None, None) => format!("子端末 ({terminal_id})"),
    };
    let read_hint = match letter {
        Some(l) => format!("pjp child read {l}"),
        None => format!("hc read {terminal_id} --lines 0"),
    };
    let clean_reason = collapse_single_line(reason);
    let reason_text = if clean_reason.is_empty() {
        "異常停止"
    } else {
        clean_reason.as_str()
    };
    format!(
        "[compact-guard] {ident} が異常検知により停止しました ({reason_text})。{read_hint} で画面を確認し、/compact または立て直しを判断してください。"
    )
}

fn collapse_single_line(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in s.split_whitespace().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(part);
    }
    out
}

/// 親端末でエージェント (Claude Code・Antigravity `agy`・Codex CLI `codex`) が稼働中かを判定する。
/// 裸のシェルへ文がコマンドとして打ち込まれるのを防ぐため、`state == "live"` かつ前面プロセス・
/// Windows 手元子孫プロセス・OSC 7501 状態報告で安全確認する。
pub(crate) fn parent_agent_is_running(exec: &dyn Executor, term: &Value) -> bool {
    if term["state"].as_str() != Some("live") {
        return false;
    }
    let fg = term.get("foreground").and_then(Value::as_object);
    if fg.is_some_and(is_agent_fg) {
        return true;
    }
    let reported = term["status"]["state"].as_str().is_some();
    if let Some(below) = agents_below(exec, term, fg) {
        return below;
    }
    reported
}

fn agents_below(
    exec: &dyn Executor,
    term: &Value,
    fg: Option<&Map<String, Value>>,
) -> Option<bool> {
    if !exec.windows() || !is_local_hc_term(term) {
        return None;
    }
    let pid = fg
        .and_then(|f| f.get("pid"))
        .and_then(Value::as_u64)
        .or_else(|| term["pid"].as_u64())
        .and_then(|p| u32::try_from(p).ok())?;
    let names = exec.descendant_names(pid).ok()?;
    if names.iter().any(|n| is_agent_exe_name(n)) {
        return Some(true);
    }
    if names.iter().any(|n| is_bridge_exe_name(n)) {
        return None;
    }
    Some(false)
}

fn is_local_hc_term(term: &Value) -> bool {
    term["address"]
        .as_str()
        .is_some_and(|a| !a.is_empty() && !a.contains('/'))
}

fn stem_of(s: &str) -> String {
    let base = s
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(s)
        .to_ascii_lowercase();
    base.strip_suffix(".exe").unwrap_or(&base).to_owned()
}

fn is_codex_stem(stem: &str) -> bool {
    stem == "codex" || stem.starts_with("codex-")
}

fn is_agent_exe_name(name: &str) -> bool {
    let stem = stem_of(name);
    stem == "claude" || stem == "agy" || is_codex_stem(&stem)
}

fn is_bridge_exe_name(name: &str) -> bool {
    matches!(stem_of(name).as_str(), "wsl" | "wslhost" | "ssh")
}

fn is_agent_fg(fg: &Map<String, Value>) -> bool {
    let name = fg.get("name").and_then(Value::as_str).unwrap_or_default();
    let argv: Vec<&str> = fg
        .get("argv")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let name_stem = stem_of(name);
    let argv0_stem = argv.first().map(|a| stem_of(a));
    matches!(name_stem.as_str(), "claude" | "agy")
        || is_codex_stem(&name_stem)
        || argv0_stem
            .as_deref()
            .is_some_and(|s| matches!(s, "claude" | "agy") || is_codex_stem(s))
        || argv
            .iter()
            .any(|a| a.replace('\\', "/").contains("@anthropic-ai/claude-code"))
}

/// Orca バックエンドへ `/compact` を送る。
fn dispatch_orca(handle: &str, exec: &dyn Executor) -> DispatchOutcome {
    let bin = if exec.windows() {
        exec.which("orca.exe").or_else(|| exec.which("orca"))
    } else {
        exec.which("orca")
    };
    let Some(bin) = bin else {
        return DispatchOutcome::MissingCli;
    };

    let read_cmd = Cmd::new(&bin)
        .args([
            "terminal",
            "read",
            "--terminal",
            handle,
            "--screen",
            "--json",
        ])
        .timeout(ORCA_CMD_TIMEOUT);

    // Orca 上の Antigravity 端末では `terminal wait --for tui-idle` が常にタイムアウトするため、
    // 画面読み取りポーリングで連続 2 回 idle 候補を確認する (ユーザー入力途中の誤送信も防げる)。
    let mut idle_streak = 0usize;
    let mut ready = false;
    for attempt in 0..ORCA_POLL_ATTEMPTS {
        if let Some(out) = exec.run(&read_cmd)
            && let Some(read) = parse_orca_read(&out)
        {
            if let Some(status) = read.status.as_deref()
                && !status.eq_ignore_ascii_case("running")
            {
                return DispatchOutcome::NotIdle;
            }
            if read.screen.as_deref().is_some_and(screen_is_idle_candidate) {
                idle_streak += 1;
                if idle_streak >= ORCA_IDLE_STREAK_REQUIRED {
                    ready = true;
                    break;
                }
            } else {
                idle_streak = 0;
            }
        } else {
            idle_streak = 0;
        }
        if attempt + 1 < ORCA_POLL_ATTEMPTS {
            exec.sleep(ORCA_POLL_INTERVAL);
        }
    }
    if !ready {
        return DispatchOutcome::NotIdle;
    }

    exec.sleep(SETTLE_DELAY);

    let send_cmd = Cmd::new(&bin)
        .args([
            "terminal",
            "send",
            "--terminal",
            handle,
            "--text",
            "/compact",
            "--enter",
            "--json",
        ])
        .timeout(ORCA_CMD_TIMEOUT);
    let Some(send_out) = exec.run(&send_cmd) else {
        return DispatchOutcome::SendFailed;
    };
    if !orca_ok(&send_out) {
        return DispatchOutcome::SendFailed;
    }

    // スラッシュ補完メニューが最初の Enter を吸った場合のみ 1 回追撃 Enter を送る
    exec.sleep(VERIFY_DELAY);
    if let Some(read_out) = exec.run(&read_cmd)
        && let Some(screen) = orca_screen_text(&read_out)
        && prompt_holds_compact(&screen)
    {
        let retry_cmd = Cmd::new(&bin)
            .args([
                "terminal",
                "send",
                "--terminal",
                handle,
                "--text",
                "",
                "--enter",
                "--json",
            ])
            .timeout(ORCA_CMD_TIMEOUT);
        let _ = exec.run(&retry_cmd);
        return DispatchOutcome::SentWithRetryEnter;
    }

    DispatchOutcome::Sent
}

/// herdr (`hc`) バックエンドへ `/compact` を送る。
fn dispatch_hc(terminal_id: &str, exec: &dyn Executor) -> DispatchOutcome {
    if exec.which("hc").is_none() {
        return DispatchOutcome::MissingCli;
    }

    let mut ready = false;
    for attempt in 0..HC_POLL_ATTEMPTS {
        let get_cmd = herdr::command("hc")
            .args(["get", terminal_id, "--json"])
            .timeout(HC_CMD_TIMEOUT);
        if let Some(out) = exec.run(&get_cmd)
            && out.success()
            && let Ok(v) = serde_json::from_str::<Value>(out.stdout.trim())
        {
            let live = v["state"].as_str() == Some("live");
            if !live {
                return DispatchOutcome::NotIdle;
            }
            let status = v["status"]["state"].as_str().unwrap_or("");
            if status == "blocked" {
                return DispatchOutcome::NotIdle;
            }
            if status != "working" {
                ready = true;
                break;
            }
        }
        if attempt + 1 < HC_POLL_ATTEMPTS {
            exec.sleep(HC_POLL_INTERVAL);
        }
    }
    if !ready {
        return DispatchOutcome::NotIdle;
    }

    exec.sleep(SETTLE_DELAY);

    let type_cmd = herdr::command("hc")
        .args([
            "keys",
            "--json",
            terminal_id,
            "/",
            "c",
            "o",
            "m",
            "p",
            "a",
            "c",
            "t",
        ])
        .timeout(HC_CMD_TIMEOUT);
    let Some(type_out) = exec.run(&type_cmd) else {
        return DispatchOutcome::SendFailed;
    };
    if !type_out.success() {
        return DispatchOutcome::SendFailed;
    }

    exec.sleep(KEYS_ENTER_DELAY);

    let enter_cmd = herdr::command("hc")
        .args(["keys", "--json", terminal_id, "enter"])
        .timeout(HC_CMD_TIMEOUT);
    let Some(enter_out) = exec.run(&enter_cmd) else {
        return DispatchOutcome::SendFailed;
    };
    if !enter_out.success() {
        return DispatchOutcome::SendFailed;
    }

    // スラッシュ補完メニューが最初の Enter を吸った場合のみ 1 回追撃 Enter を送る
    exec.sleep(VERIFY_DELAY);
    let read_cmd = herdr::command("hc")
        .args(["read", "--lines", "0", "--json", terminal_id])
        .timeout(HC_CMD_TIMEOUT);
    if let Some(read_out) = exec.run(&read_cmd)
        && read_out.success()
        && let Ok(v) = serde_json::from_str::<Value>(read_out.stdout.trim())
        && let Some(screen) = v["text"].as_str()
        && prompt_holds_compact(screen)
    {
        let retry_cmd = herdr::command("hc")
            .args(["keys", "--json", terminal_id, "enter"])
            .timeout(HC_CMD_TIMEOUT);
        let _ = exec.run(&retry_cmd);
        return DispatchOutcome::SentWithRetryEnter;
    }

    DispatchOutcome::Sent
}

fn orca_ok(out: &Output) -> bool {
    if !out.success() {
        return false;
    }
    parse_json_object(&out.stdout).is_some_and(|v| v["ok"] == Value::Bool(true))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OrcaRead {
    status: Option<String>,
    screen: Option<String>,
}

fn parse_orca_read(out: &Output) -> Option<OrcaRead> {
    if !out.success() {
        return None;
    }
    let v = parse_json_object(&out.stdout)?;
    if v["ok"] != Value::Bool(true) {
        return None;
    }
    let res = &v["result"];
    let status = res["terminal"]["status"]
        .as_str()
        .or_else(|| res["status"].as_str())
        .map(str::to_owned);
    let screen = extract_orca_screen(res);
    if status.is_none() && screen.is_none() {
        return None;
    }
    Some(OrcaRead { status, screen })
}

fn extract_orca_screen(res: &Value) -> Option<String> {
    for candidate in [&res["terminal"]["tail"], &res["tail"]] {
        if let Some(arr) = candidate.as_array()
            && let Some(lines) = arr.iter().map(Value::as_str).collect::<Option<Vec<_>>>()
        {
            return Some(lines.join("\n"));
        }
    }
    for key in ["screen", "text", "output", "content"] {
        if let Some(s) = res[key].as_str() {
            return Some(s.to_owned());
        }
    }
    res.as_str().map(str::to_owned)
}

pub(crate) fn orca_screen_text(out: &Output) -> Option<String> {
    parse_orca_read(out).and_then(|r| r.screen)
}

fn parse_json_object(stdout: &str) -> Option<Value> {
    let text = stdout.trim();
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        return Some(v);
    }
    let (start, end) = (text.find('{')?, text.rfind('}')?);
    serde_json::from_str(text.get(start..=end)?).ok()
}

/// 画面テキストから TUI が入力待ち (idle 候補) か判定する。
///
/// 以下のすべてを満たすとき `true` を返す:
/// 1. 最後のプロンプト行 (`>` / `❯` / `›`) が存在し、入力欄が空である
///    (プロンプト行の末尾にも複数行入力の続き行にもテキストが無い)。
/// 2. 最後のプロンプト行より上の直近 [`BUSY_LOOKBACK_LINES`] 行 (空行・区切り線除く) に
///    実行中インジケータ (点字スピナー・`esc to cancel`/`interrupt`・`Generating...` 等) が無い。
pub fn screen_is_idle_candidate(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().collect();
    let Some((prompt_idx, composer)) = locate_composer(&lines) else {
        return false;
    };
    if !composer_is_empty(composer) {
        return false;
    }
    let has_busy = lines[..prompt_idx]
        .iter()
        .rev()
        .filter(|l| !l.trim().is_empty() && !is_divider_line(l))
        .take(BUSY_LOOKBACK_LINES)
        .any(|l| line_has_busy_indicator(l));
    !has_busy
}

/// 画面の最後のプロンプト入力欄 (`>`・`❯`・`›` から区切り線・フッターまで) に `/compact` が残っているか判定する。
pub fn prompt_holds_compact(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().collect();
    let Some((_, composer)) = locate_composer(&lines) else {
        return false;
    };
    let tail: String = composer
        .iter()
        .flat_map(|l| l.chars())
        .filter(|c| !c.is_whitespace() && !is_box_frame(*c))
        .collect();
    tail.contains("/compact")
}

/// 画面の最後のプロンプト入力欄に、送った文 `text` の末尾 (空白と罫線を除いた末尾 16 字) または
/// 長文の貼り付け置き字 (`[Pasted`) が残っているか判定する。
pub fn prompt_holds_text(screen: &str, text: &str) -> bool {
    const TAIL_CHARS: usize = 16;
    const LONG_CHARS: usize = 200;

    let lines: Vec<&str> = screen.lines().collect();
    let Some((_, composer)) = locate_composer(&lines) else {
        return false;
    };
    let field: String = composer
        .iter()
        .flat_map(|l| l.chars())
        .filter(|c| !c.is_whitespace() && !is_box_frame(*c))
        .collect();

    let text_lines: Vec<&str> = text.lines().collect();
    let from = text_lines
        .iter()
        .rposition(|l| is_prompt_line(l))
        .unwrap_or(0);
    let body: Vec<char> = text_lines[from..]
        .iter()
        .flat_map(|l| l.chars())
        .filter(|c| !c.is_whitespace() && !is_box_frame(*c))
        .collect();
    let tail: String = body[body.len().saturating_sub(TAIL_CHARS)..]
        .iter()
        .collect();
    let long = text.chars().count() >= LONG_CHARS || text.trim().lines().count() >= 2;
    (!tail.is_empty() && field.contains(&tail)) || (long && field.contains("[Pasted"))
}

/// 最後のプロンプト行の行番号と、入力欄に属する行スライスを返す。
///
/// プロンプト行の次行以降は、区切り線またはフッター行 (タイマー・ステータスバー・
/// Codex CLI の空行後のステータス行) が現れた時点で入力欄の終わりとみなす。
fn locate_composer<'a>(lines: &'a [&'a str]) -> Option<(usize, &'a [&'a str])> {
    let start = lines.iter().rposition(|l| is_prompt_line(l))?;
    let mut end = start + 1;
    while end < lines.len() {
        let line = lines[end];
        if is_divider_line(line) || is_footer_line(line) {
            break;
        }
        // Codex CLI は区切り線を持たず、入力欄の直後に空行を挟んで `  <model> · <path>` 等のフッター行が出る。
        if line.trim().is_empty()
            && lines[end + 1..]
                .iter()
                .find(|l| !l.trim().is_empty())
                .is_some_and(|next| is_codex_footer_line(next))
        {
            break;
        }
        end += 1;
    }
    Some((start, &lines[start..end]))
}

fn composer_is_empty(composer: &[&str]) -> bool {
    let Some((first, rest)) = composer.split_first() else {
        return false;
    };
    let after_prefix = first.trim_start_matches(|c: char| c.is_whitespace() || is_box_frame(c));
    let mut chars = after_prefix.chars();
    if !chars.next().is_some_and(|c| matches!(c, '>' | '❯' | '›')) {
        return false;
    }

    let mut bodies = Vec::new();
    let first_body = chars
        .as_str()
        .trim_matches(|c: char| c.is_whitespace() || is_box_frame(c));
    if !first_body.is_empty() {
        bodies.push(first_body);
    }
    for line in rest {
        let body = line.trim_matches(|c: char| c.is_whitespace() || is_box_frame(c));
        if !body.is_empty() {
            bodies.push(body);
        }
    }
    if bodies.is_empty() {
        return true;
    }
    is_idle_placeholder(&bodies.join(" "))
}

/// 空の入力欄に表示される既知のプレースホルダかを判定する。
///
/// - `agy`: `<word> mode: ... (shift+tab to cycle)` (狭い端末で折り返された複数行も許容)
/// - `Codex CLI`: `Ask Codex to do anything`
fn is_idle_placeholder(text: &str) -> bool {
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if compact == "askcodextodoanything" {
        return true;
    }
    if !compact.ends_with("(shift+tabtocycle)") {
        return false;
    }
    let Some((head, _)) = compact.split_once(':') else {
        return false;
    };
    head.ends_with("mode")
        && head.len() <= 24
        && head
            .chars()
            .all(|c| c.is_ascii_alphabetic() || matches!(c, '-' | '_'))
}

fn line_has_busy_indicator(line: &str) -> bool {
    if line.chars().any(|c| ('\u{2800}'..='\u{28FF}').contains(&c)) {
        return true;
    }
    let lower = line.to_ascii_lowercase();
    const PATTERNS: &[&str] = &[
        "esc to cancel",
        "esc to interrupt",
        "generating...",
        "generating\u{2026}",
        "compacting conversation",
        "running command...",
        "running command\u{2026}",
        "loading...",
        "loading\u{2026}",
        "thinking...",
        "thinking\u{2026}",
    ];
    PATTERNS.iter().any(|p| lower.contains(p))
}

fn is_prompt_line(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| c.is_whitespace() || is_box_frame(c));
    let mut chars = rest.chars();
    chars.next().is_some_and(|c| matches!(c, '>' | '❯' | '›'))
        && chars
            .next()
            .is_none_or(|c| c.is_whitespace() || is_box_frame(c))
}

fn is_horizontal_rule_char(c: char) -> bool {
    matches!(
        c,
        '-' | '=' | '_' | '─' | '━' | '═' | '┄' | '┅' | '┈' | '┉' | '╌' | '╍'
    )
}

fn is_divider_line(line: &str) -> bool {
    let mut rule_count = 0usize;
    for c in line.chars() {
        if is_horizontal_rule_char(c) {
            rule_count += 1;
        } else if !c.is_whitespace() && !is_box_frame(c) {
            return false;
        }
    }
    rule_count >= 3
}

fn is_footer_line(line: &str) -> bool {
    let trimmed = line.trim_start_matches(|c: char| c.is_whitespace() || is_box_frame(c));
    trimmed.starts_with('●')
        || trimmed.starts_with('📄')
        || (trimmed.contains(" · ") && trimmed.contains("% left"))
}

fn is_codex_footer_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    line.starts_with("  ") && (trimmed.contains(" · ") || trimmed.contains("? for shortcuts"))
}

fn is_box_frame(c: char) -> bool {
    ('\u{2500}'..='\u{259F}').contains(&c)
}
