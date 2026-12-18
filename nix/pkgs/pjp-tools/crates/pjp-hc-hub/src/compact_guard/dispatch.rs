//! ハブの自動 `/compact` を実行する切り離し裏プロセス (`pjp hub compact-guard auto-compact`)。
//!
//! - Orca (`ORCA_TERMINAL_HANDLE`): `orca terminal wait --for tui-idle` で idle 確認後、
//!   `orca terminal send --text "/compact" --enter --json` で送信。スラッシュ補完メニューが最初の Enter を
//!   吸収した可能性を `orca terminal read --screen --json` で確認し、プロンプトに `/compact` が残っていれば
//!   1 回だけ追撃 Enter を送る。
//! - herdr (`HC_TERMINAL_ID`): `hc get` で `state == "live"` かつ `status.state` が `working`/`blocked` 以外に
//!   なるまで待機後、`hc keys` で `/ c o m p a c t` と `enter` を送信 (`hc send` は `<hc from=...>` で包まれるため
//!   使わない)。`hc read --lines 0 --json` でプロンプトに `/compact` が残っていれば 1 回だけ `enter` を追撃する。

use std::path::PathBuf;
use std::time::Duration;

use pjp_core::herdr;
use pjp_core::process::{self, Cmd, Output};
use pjp_core::sleep;
use serde_json::Value;

/// `Stop` hook 終了後、TUI がプロンプトへ戻るまでの初期待機。
const INITIAL_DELAY: Duration = Duration::from_millis(1500);
/// idle 確認後の短い落ち着き待ち。
const SETTLE_DELAY: Duration = Duration::from_millis(300);
/// `hc keys` で `/compact` を打ってから Enter を押すまでの待ち。
const KEYS_ENTER_DELAY: Duration = Duration::from_millis(200);
/// 送信後に入力欄へ `/compact` が残っていないか見直すまでの待ち。
const VERIFY_DELAY: Duration = Duration::from_millis(500);
/// Orca の `tui-idle` 待機タイムアウト (ミリ秒)。
const ORCA_IDLE_TIMEOUT_MS: u64 = 15_000;
/// `orca` CLI 呼び出し自体のタイムアウト。
const ORCA_CMD_TIMEOUT: Duration = Duration::from_secs(25);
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

/// 外部コマンド実行と待機を差し替えるトレイト (ユニットテスト用)。
pub trait Executor {
    fn which(&self, name: &str) -> Option<PathBuf>;
    fn run(&self, cmd: &Cmd) -> Option<Output>;
    fn sleep(&self, d: Duration);
    fn windows(&self) -> bool {
        cfg!(windows)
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

    let timeout_str = ORCA_IDLE_TIMEOUT_MS.to_string();
    let wait_cmd = Cmd::new(&bin)
        .args([
            "terminal",
            "wait",
            "--terminal",
            handle,
            "--for",
            "tui-idle",
            "--timeout-ms",
            &timeout_str,
            "--json",
        ])
        .timeout(ORCA_CMD_TIMEOUT);
    let Some(wait_out) = exec.run(&wait_cmd) else {
        return DispatchOutcome::NotIdle;
    };
    if !orca_ok(&wait_out) {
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

fn orca_screen_text(out: &Output) -> Option<String> {
    if !out.success() {
        return None;
    }
    let v = parse_json_object(&out.stdout)?;
    if v["ok"] != Value::Bool(true) {
        return None;
    }
    let res = &v["result"];
    for key in ["screen", "text", "output", "content"] {
        if let Some(s) = res[key].as_str() {
            return Some(s.to_owned());
        }
    }
    res.as_str().map(str::to_owned)
}

fn parse_json_object(stdout: &str) -> Option<Value> {
    let text = stdout.trim();
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        return Some(v);
    }
    let (start, end) = (text.find('{')?, text.rfind('}')?);
    serde_json::from_str(text.get(start..=end)?).ok()
}

/// 画面の最後のプロンプト行 (`>`・`❯`・`›`) 以降に `/compact` が残っているか判定する。
pub fn prompt_holds_compact(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().collect();
    let Some(start) = lines.iter().rposition(|l| is_prompt_line(l)) else {
        return false;
    };
    let tail: String = lines[start..]
        .iter()
        .flat_map(|l| l.chars())
        .filter(|c| !c.is_whitespace() && !is_box_frame(*c))
        .collect();
    tail.contains("/compact")
}

fn is_prompt_line(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| c.is_whitespace() || is_box_frame(c));
    let mut chars = rest.chars();
    chars.next().is_some_and(|c| matches!(c, '>' | '❯' | '›'))
        && chars.next().is_none_or(char::is_whitespace)
}

fn is_box_frame(c: char) -> bool {
    ('\u{2500}'..='\u{259F}').contains(&c)
}
