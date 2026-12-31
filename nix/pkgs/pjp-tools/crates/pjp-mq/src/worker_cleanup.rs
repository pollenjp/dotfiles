//! release 専用ワーカー (`pjp.role=mq-worker`) の自動片付けと `pjp mq prune`。
//!
//! - 占有札 (`lease.json`) から引き継いだ追跡レコード (`workers.json`) を見て、release 完了 (`released`)・
//!   取り消し (`canceled`)・期限切れ (`expired`)・PR クローズ (`withdrawn`) 後に安全ガード付きで自動片付けする
//! - 追跡レコードに紐づく全依頼が明示的に `canceled` で終わっており、かつ占有札なし・非 `working`・非 `blocked`・
//!   生きた子端末なし等の他安全ガードをすべて満たす場合のみ、`pjp.asking` (Orca は `comment` の `答え待ち: `) の
//!   元の問い文字列を監査ログ (`clear-worker-asking`) へ記録したうえで解除し自動回収へ進める
//! - `escalated` / `blocked` で終わった依頼のワーカーは、原因調査のログを残すため自動削除せず追跡一覧から外し、
//!   `pjp mq prune` (`pjp.asking` 付きは `--include-asking`) またはサイドバーの手動クローズ (`×`) で回収できるようにする
//! - `herdr-app do space.new` が自動生成する初期の空シェルペインを `initial_terminal` 記録 + タブ数確認 +
//!   未操作空シェル検査で安全に除外し、ユーザーが手動追加したタブ・ペイン・使用中シェルがある space は閉じずに保護する
//! - hc バックエンドと Orca バックエンドの両方に対応する

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use pjp_core::herdr;
use pjp_core::time::Timestamp;
use pjp_core::{Error, Result};
use pjp_hc_child::appdoc;
use pjp_hc_child::child::end_terminal;
use pjp_hc_child::hc::{Hc, HerdrApp, Runner, app_id, finished, label_of, split_addr, state_of};
use pjp_hc_child::mark::{LABEL_ASKING, LABEL_ROLE};
use pjp_hc_child::orca::{self, Orca};
use serde_json::{Value, json};

use crate::mirror::is_mirror_intent_id;
use crate::model::{
    EventKind, Intent, Lease, RepoKey, TrackedWorker, WORKER_LEASE_PREFIX, WorkerLeaseRecord,
};
use crate::release_worker::{
    LABEL_MQ_REPO, LEASE_DROP_WORKER_ASKING, LEASE_DROP_WORKER_ENDED, ROLE_MQ_WORKER, close_space,
};
use crate::store::{LocalState, RepoStore, Store};

/// release 専用ワーカーの端末名・worktree 名の接頭辞。
pub const WORKER_NAME_PREFIX: &str = "pjp-mq-rel-";
/// `working` 等で一時見送りした追跡レコードに対し、常駐 (`pjp mq work`) を継続させる上限 (秒)。
const DEFERRED_RETRY_SECS: i64 = 3600;
/// Orca CLI 呼び出しの待ち時間。
const ORCA_CLEANUP_TIMEOUT: Duration = Duration::from_secs(60);

/// `space` のクローズ判定・実行結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceCloseResult {
    NoSpace,
    AlreadyGone,
    Closed { initial_shell: Option<String> },
    WouldClose { initial_shell: Option<String> },
    Kept { reason: String },
}

impl SpaceCloseResult {
    pub fn action_name(&self) -> &'static str {
        match self {
            Self::NoSpace => "none",
            Self::AlreadyGone => "already-gone",
            Self::Closed { .. } => "closed",
            Self::WouldClose { .. } => "would-close",
            Self::Kept { .. } => "kept",
        }
    }

    pub fn initial_shell(&self) -> Option<&str> {
        match self {
            Self::Closed { initial_shell } | Self::WouldClose { initial_shell } => {
                initial_shell.as_deref()
            }
            _ => None,
        }
    }

    pub fn kept_reason(&self) -> Option<&str> {
        match self {
            Self::Kept { reason } => Some(reason.as_str()),
            _ => None,
        }
    }
}

/// 安全ガードによるスキップ理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    ActiveLease,
    Asking(String),
    Working,
    Blocked,
    HasChildren,
    OtherTerminals,
    SelfWorktree,
    NotReady,
}

impl SkipReason {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ActiveLease => "active-lease",
            Self::Asking(_) => "asking",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::HasChildren => "has-children",
            Self::OtherTerminals => "other-terminals",
            Self::SelfWorktree => "self-worktree",
            Self::NotReady => "not-ready",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::ActiveLease => "占有札 (lease) がまだ有効".to_owned(),
            Self::Asking(s) if !s.is_empty() => format!("pjp.asking が付いている ({s})"),
            Self::Asking(_) => "pjp.asking が付いている".to_owned(),
            Self::Working => "ワーカーが作業中 (working)".to_owned(),
            Self::Blocked => "確認待ち (blocked) のため保護".to_owned(),
            Self::HasChildren => "生きている子端末があるため保護".to_owned(),
            Self::OtherTerminals => "ユーザーが追加した別端末があるため保護".to_owned(),
            Self::SelfWorktree => "この実行元自身の worktree のため保護".to_owned(),
            Self::NotReady => "まだ片付け対象ではない".to_owned(),
        }
    }
}

/// `pjp mq prune` の実行オプション。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PruneOptions {
    pub repo: Option<RepoKey>,
    pub terminal: Option<String>,
    pub dry_run: bool,
    pub include_asking: bool,
}

/// `pjp mq prune` で片付けた (または `--dry-run` で片付け予定の) 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneEntry {
    pub backend: String,
    pub repo: Option<String>,
    pub name: String,
    pub terminal: Option<String>,
    pub space: Option<String>,
    pub worktree: Option<String>,
    pub already_gone: bool,
    pub space_action: String,
    pub space_kept_reason: Option<String>,
    pub initial_shell_closed: Option<String>,
    pub cleared_asking: Option<String>,
}

impl PruneEntry {
    pub fn to_json(&self) -> Value {
        json!({
            "backend": self.backend,
            "repo": self.repo,
            "name": self.name,
            "terminal": self.terminal,
            "space": self.space,
            "worktree": self.worktree,
            "already_gone": self.already_gone,
            "space_action": self.space_action,
            "space_kept_reason": self.space_kept_reason,
            "initial_shell_closed": self.initial_shell_closed,
            "cleared_asking": self.cleared_asking,
        })
    }
}

/// `pjp mq prune` で安全ガードによりスキップした 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneSkip {
    pub backend: String,
    pub repo: Option<String>,
    pub name: String,
    pub terminal: Option<String>,
    pub worktree: Option<String>,
    pub reason: String,
    pub detail: String,
}

impl PruneSkip {
    pub fn to_json(&self) -> Value {
        json!({
            "backend": self.backend,
            "repo": self.repo,
            "name": self.name,
            "terminal": self.terminal,
            "worktree": self.worktree,
            "reason": self.reason,
            "detail": self.detail,
        })
    }
}

/// `pjp mq prune` で失敗した 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneError {
    pub backend: String,
    pub repo: Option<String>,
    pub name: String,
    pub terminal: Option<String>,
    pub worktree: Option<String>,
    pub error: String,
}

impl PruneError {
    pub fn to_json(&self) -> Value {
        json!({
            "backend": self.backend,
            "repo": self.repo,
            "name": self.name,
            "terminal": self.terminal,
            "worktree": self.worktree,
            "error": self.error,
        })
    }
}

/// `pjp mq prune` の結果全体。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PruneReport {
    pub dry_run: bool,
    pub include_asking: bool,
    pub cleaned: Vec<PruneEntry>,
    pub skipped: Vec<PruneSkip>,
    pub errors: Vec<PruneError>,
}

impl PruneReport {
    /// `SkipReason::Asking` で見送られた件数。
    pub fn asking_skipped_count(&self) -> usize {
        self.skipped
            .iter()
            .filter(|s| s.reason == SkipReason::Asking(String::new()).code())
            .count()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "dry_run": self.dry_run,
            "include_asking": self.include_asking,
            "cleaned": self.cleaned.iter().map(PruneEntry::to_json).collect::<Vec<_>>(),
            "skipped": self.skipped.iter().map(PruneSkip::to_json).collect::<Vec<_>>(),
            "errors": self.errors.iter().map(PruneError::to_json).collect::<Vec<_>>(),
        })
    }
}

/// 端末住所の書式検証 (`t12` または `<machine>/t12`)。
pub fn is_valid_terminal_addr(addr: &str) -> bool {
    if addr.is_empty() || addr.len() > 128 || addr != addr.trim() || addr.starts_with('-') {
        return false;
    }
    let clean_part = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && !s.starts_with('-')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    match addr.split_once('/') {
        Some((m, t)) => !t.contains('/') && clean_part(m) && clean_part(t),
        None => clean_part(addr),
    }
}

/// 比較用のパス正規化 (`\\?\` / `//?/` を外し、`\` → `/`、末尾 `/` を除き、Windows ドライブパスは小文字化)。
fn normalize_path(path: &str) -> String {
    let stripped = path
        .trim()
        .strip_prefix(r"\\?\")
        .or_else(|| path.trim().strip_prefix("//?/"))
        .unwrap_or(path.trim());
    let mut s = stripped.replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    let b = s.as_bytes();
    let is_win_drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    if is_win_drive {
        s.make_ascii_lowercase();
    }
    s
}

/// 実行ファイル名・パスの語幹 (先頭の `-` (login shell) と末尾 `.exe` を外した小文字)。
fn exe_stem(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let base = base.trim_start_matches('-').to_ascii_lowercase();
    base.strip_suffix(".exe").unwrap_or(&base).to_owned()
}

fn is_known_shell_stem(stem: &str) -> bool {
    matches!(
        stem,
        "pwsh"
            | "powershell"
            | "cmd"
            | "bash"
            | "zsh"
            | "fish"
            | "sh"
            | "dash"
            | "ash"
            | "nu"
            | "elvish"
    )
}

fn is_console_host_stem(stem: &str) -> bool {
    matches!(stem, "conhost" | "openconsole")
}

/// Windows の `herdr-app` / `hc` が `space.new` で作る初期 `pwsh` / `powershell` 端末へ仕込む CWD 同期プロンプトフック。
/// 余計なコマンド連結を弾くため、制御文字を含まずスペース区切りのトークン列がこれと完全一致する場合のみ許可する。
const HERDR_PWSH_CWD_HOOK: &str = "$global:__hc_prompt = $function:prompt; function global:prompt { $p = & $global:__hc_prompt; $l = $ExecutionContext.SessionState.Path.CurrentLocation; if ($l.Provider.Name -eq 'FileSystem') { try { [Environment]::CurrentDirectory = $l.ProviderPath } catch {} }; $p }";

/// `pwsh` / `powershell` の `-Command` 本文が `herdr` / `hc` の CWD 同期プロンプトフックのみか厳格に判定する。
fn is_herdr_pwsh_cwd_hook(cmd: &str) -> bool {
    !cmd.chars().any(char::is_control)
        && cmd
            .split(' ')
            .filter(|s| !s.is_empty())
            .eq(HERDR_PWSH_CWD_HOOK.split(' '))
}

/// 対話シェルの起動引数のみか (`-c` / `-Command` / `-File` / 位置引数のスクリプト実行を拒否する)。
///
/// 例外として、Windows の `herdr-app` / `hc` が `space.new` で作る初期 `pwsh` / `powershell` 端末は
/// `-NoExit -Command <CWD 同期プロンプトフック>` を持つため、`pwsh` / `powershell` で `-NoExit` の後に
/// 末尾の `-Command` (または `-c`) 1 引数だけが続き、本文が [`HERDR_PWSH_CWD_HOOK`] のみのときだけ許可する。
fn shell_argv_is_interactive(argv: &[Value]) -> bool {
    let is_ps = argv
        .first()
        .and_then(Value::as_str)
        .is_some_and(|a0| matches!(exe_stem(a0).as_str(), "pwsh" | "powershell"));
    let mut has_noexit = false;
    let mut idx = 1;
    while idx < argv.len() {
        let Some(s) = argv[idx].as_str() else {
            return false;
        };
        if s.is_empty() {
            return false;
        }
        let lower = s.to_ascii_lowercase();
        if lower == "-noexit" {
            has_noexit = true;
            idx += 1;
            continue;
        }
        if is_ps && has_noexit && matches!(lower.as_str(), "-command" | "-c") {
            if idx + 2 != argv.len() {
                return false;
            }
            let Some(cmd) = argv[idx + 1].as_str() else {
                return false;
            };
            return is_herdr_pwsh_cwd_hook(cmd);
        }
        if matches!(
            lower.as_str(),
            "-c" | "-command"
                | "--command"
                | "-encodedcommand"
                | "-enc"
                | "-ec"
                | "-file"
                | "-f"
                | "/c"
                | "/k"
                | "--"
        ) || lower.starts_with("-c=")
            || lower.starts_with("-c:")
            || lower.starts_with("-command=")
            || lower.starts_with("-command:")
            || lower.starts_with("--command=")
            || lower.starts_with("-file=")
            || lower.starts_with("-file:")
            || lower.starts_with("-encodedcommand=")
            || lower.starts_with("-encodedcommand:")
            || lower.starts_with("-enc=")
            || lower.starts_with("-enc:")
            || lower.starts_with("-ec=")
            || lower.starts_with("-ec:")
        {
            return false;
        }
        if !s.starts_with('-') {
            return false;
        }
        idx += 1;
    }
    true
}

/// hc 端末 (`hc get --json`) に `pjp.asking` が付いていれば、その要旨を返す。
pub(crate) fn hc_asking_text(term: &Value) -> Option<String> {
    label_of(term, LABEL_ASKING)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// Orca worktree (`orca worktree list --json` の 1 要素) に答え待ちコメント (`答え待ち: …`) が付いていれば、その要旨を返す。
pub(crate) fn orca_asking_text(wt: &Value) -> Option<String> {
    let comment = wt["comment"].as_str()?.trim();
    if let Some(rest) = comment.strip_prefix(pjp_hc_child::orca::mark::ASKING_PREFIX) {
        return Some(rest.trim().to_owned());
    }
    if comment == pjp_hc_child::orca::mark::ASKING_PREFIX.trim_end() {
        return Some(String::new());
    }
    None
}

/// `orca worktree list --json` の一覧から、ワーカーに対応する worktree 要素を探す。
pub(crate) fn find_orca_worker_worktree<'a>(
    list: &'a Value,
    worktree_id: Option<&str>,
    expected_name: &str,
) -> Option<&'a Value> {
    list["worktrees"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|w| match worktree_id {
            Some(wid) => w["id"].as_str() == Some(wid),
            None => {
                w["name"].as_str() == Some(expected_name)
                    || w["path"]
                        .as_str()
                        .is_some_and(|p| p.ends_with(expected_name))
            }
        })
}

/// Orca worktree が release 専用ワーカーのものに見えるか (非 main かつ名前・表示名・パスのいずれかが一致)。
pub(crate) fn orca_worktree_looks_like_worker(wt: &Value, expected_name: &str) -> bool {
    if wt["isMainWorktree"] == Value::Bool(true) {
        return false;
    }
    wt["name"].as_str() == Some(expected_name)
        || wt["name"]
            .as_str()
            .is_some_and(|n| n.starts_with(WORKER_NAME_PREFIX))
        || wt["displayName"]
            .as_str()
            .is_some_and(|d| d.starts_with("mq release: "))
        || wt["path"]
            .as_str()
            .is_some_and(|p| p.ends_with(expected_name))
}

/// 端末 `term` (`hc get --json` の答え) が `space.new` 直後の未操作な空シェルか厳格に判定する (fail-closed)。
pub fn is_untouched_empty_shell(
    r: &dyn Runner,
    term: &Value,
    addr: &str,
    machine: Option<&str>,
    space_folder: Option<&str>,
    live_terms: &[Value],
) -> bool {
    if finished(term) {
        return false;
    }
    if term["labels"]
        .as_object()
        .is_some_and(|m| m.keys().any(|k| k.starts_with("pjp.")))
    {
        return false;
    }
    if term["name"].as_str().is_some_and(|n| !n.trim().is_empty()) {
        return false;
    }
    if state_of(term).is_some()
        || term["reported"].as_bool() == Some(true)
        || term["turn"].as_u64().unwrap_or(0) > 0
    {
        return false;
    }
    let Some(fg) = term.get("foreground").and_then(Value::as_object) else {
        return false;
    };
    let fg_name = fg.get("name").and_then(Value::as_str).unwrap_or_default();
    if !is_known_shell_stem(&exe_stem(fg_name)) {
        return false;
    }
    if let Some(argv) = fg.get("argv").and_then(Value::as_array)
        && !argv.is_empty()
    {
        let argv0 = argv[0].as_str().unwrap_or_default();
        if !argv0.is_empty() && !is_known_shell_stem(&exe_stem(argv0)) {
            return false;
        }
        if !shell_argv_is_interactive(argv) {
            return false;
        }
    }
    if r.windows() && machine.is_none() {
        let Some(pid) = fg
            .get("pid")
            .and_then(Value::as_u64)
            .or_else(|| term["pid"].as_u64())
            .and_then(|p| u32::try_from(p).ok())
        else {
            return false;
        };
        let Ok(names) = r.descendant_names(pid) else {
            return false;
        };
        if !names.iter().all(|n| is_console_host_stem(&exe_stem(n))) {
            return false;
        }
    }
    if has_live_children(live_terms, addr) {
        return false;
    }
    if let (Some(folder), Some(cwd)) = (
        space_folder.filter(|s| !s.trim().is_empty()),
        fg.get("cwd")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty()),
    ) && normalize_path(folder) != normalize_path(cwd)
    {
        return false;
    }
    true
}

/// `live_terms` (`hc ls --json`) の中に、親が `addr` の生きた端末がいるか。
fn has_live_children(live_terms: &[Value], addr: &str) -> bool {
    let (m, local) = split_addr(addr);
    live_terms.iter().any(|t| {
        if finished(t) {
            return false;
        }
        let Some(parent) = t["parent"].as_str().filter(|s| !s.is_empty()) else {
            return false;
        };
        if parent == addr {
            return true;
        }
        let (pm, pl) = split_addr(parent);
        let (tm, _) = split_addr(t["address"].as_str().unwrap_or_default());
        pl == local && pm.or(tm) == m
    })
}

/// ワーカーの space を安全に閉じる (`space.new` が作った未操作の初期空シェル 1 枚だけは安全に除外・終了する)。
/// 複数タブ・他ペイン・使用中シェル・確認不能時は `space.close` をスキップして space を保護する。
pub(crate) fn close_worker_space(
    r: &dyn Runner,
    hc: &Hc<'_>,
    space: Option<&str>,
    machine: Option<&str>,
    ended_local: Option<&str>,
    initial_terminal: Option<&str>,
    dry_run: bool,
) -> SpaceCloseResult {
    let Some(space) = space.filter(|s| !s.trim().is_empty()) else {
        return SpaceCloseResult::NoSpace;
    };
    let info = match appdoc::inspect_space(hc, machine, space, ended_local) {
        Ok(i) => i,
        Err(_) => {
            return SpaceCloseResult::Kept {
                reason: "herdr-app doc を読めないため space を保護".to_owned(),
            };
        }
    };
    if !info.exists {
        return SpaceCloseResult::AlreadyGone;
    }
    if info.duplicate {
        return SpaceCloseResult::Kept {
            reason: "同じ id の space が複数あるため space を保護".to_owned(),
        };
    }
    if info.tab_count > 1 {
        return SpaceCloseResult::Kept {
            reason: format!("タブが {} 枚あるため space を保護", info.tab_count),
        };
    }
    if !info.others.unknown.is_empty() {
        return SpaceCloseResult::Kept {
            reason: "状態を確認できない端末があるため space を保護".to_owned(),
        };
    }

    let initial_shell = match info.others.live.as_slice() {
        [] => None,
        [only_local] => {
            if let Some(init) = initial_terminal
                && split_addr(init).1 != only_local.as_str()
            {
                return SpaceCloseResult::Kept {
                    reason: "初期シェル以外の端末があるため space を保護".to_owned(),
                };
            }
            let other_addr = app_id(only_local, machine);
            let Ok(Some(other_term)) = hc.get(&other_addr) else {
                return SpaceCloseResult::Kept {
                    reason: "space 内の他端末を確認できないため space を保護".to_owned(),
                };
            };
            let Ok(live_terms) = hc.ls(false) else {
                return SpaceCloseResult::Kept {
                    reason: "hc ls を取得できないため space を保護".to_owned(),
                };
            };
            if !is_untouched_empty_shell(
                r,
                &other_term,
                &other_addr,
                machine,
                info.folder.as_deref(),
                &live_terms,
            ) {
                return SpaceCloseResult::Kept {
                    reason: "使用中または手動追加の端末があるため space を保護".to_owned(),
                };
            }
            Some(other_addr)
        }
        _ => {
            return SpaceCloseResult::Kept {
                reason: "他の生きた端末が複数あるため space を保護".to_owned(),
            };
        }
    };

    if dry_run {
        return SpaceCloseResult::WouldClose { initial_shell };
    }
    if let Some(shell_addr) = &initial_shell
        && end_terminal(r, hc, shell_addr).is_err()
    {
        return SpaceCloseResult::Kept {
            reason: format!("初期空シェル {shell_addr} を終えられないため space を保護"),
        };
    }
    let app = HerdrApp::new(r);
    if app.available() {
        close_space(&app, space, machine);
    } else {
        let _ = appdoc::remove(r, hc, machine, space, ended_local, appdoc::GONE_POLLS);
    }
    SpaceCloseResult::Closed { initial_shell }
}

/// 全 repo で現在生きている占有札の集合 (どの repo の active lease にも紐づくワーカーは絶対に片付けない)。
#[derive(Debug, Default)]
struct ActiveLeases {
    leases: Vec<Lease>,
}

impl ActiveLeases {
    fn load(store: &Store, now: Timestamp) -> Self {
        let mut leases = Vec::new();
        for repo in store.repos() {
            if let Ok(Some(l)) = repo.lease()
                && l.alive(now)
            {
                leases.push(l);
            }
        }
        Self { leases }
    }

    fn matches_hc(&self, addr: &str, name: Option<&str>) -> bool {
        let owner_addr = format!("{WORKER_LEASE_PREFIX}{addr}");
        self.leases.iter().any(|l| {
            if l.owner == owner_addr {
                return true;
            }
            l.worker.as_ref().is_some_and(|w| {
                w.terminal.as_deref() == Some(addr)
                    || name.is_some_and(|n| !n.is_empty() && w.name == n)
            })
        })
    }

    fn matches_orca(
        &self,
        worktree_id: Option<&str>,
        terminal: Option<&str>,
        name: Option<&str>,
    ) -> bool {
        self.leases.iter().any(|l| {
            if let Some(h) = terminal
                && l.owner == format!("{WORKER_LEASE_PREFIX}orca:{h}")
            {
                return true;
            }
            l.worker.as_ref().is_some_and(|w| {
                worktree_id.is_some_and(|wid| w.worktree.as_deref() == Some(wid))
                    || terminal.is_some_and(|h| w.terminal.as_deref() == Some(h))
                    || name.is_some_and(|n| !n.is_empty() && w.name == n)
            })
        })
    }

    fn matches_record(&self, w: &WorkerLeaseRecord) -> bool {
        if w.backend.as_deref() == Some("orca") || w.worktree.is_some() {
            self.matches_orca(w.worktree.as_deref(), w.terminal.as_deref(), Some(&w.name))
        } else {
            w.terminal
                .as_deref()
                .is_some_and(|addr| self.matches_hc(addr, Some(&w.name)))
                || self
                    .leases
                    .iter()
                    .any(|l| l.worker.as_ref().is_some_and(|lw| lw.name == w.name))
        }
    }
}

/// `pjp.asking` (Orca は `comment` の `答え待ち: `) に対する片付けポリシー。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AskingPolicy {
    /// 保護して `SkipReason::Asking` で見送る (既定)。
    Protect,
    /// 他の安全ガードをすべて通過したときのみ、監査ログ (`clear-worker-asking`) へ記録して解除し回収へ進む。
    Clear { reason: &'static str },
}

/// ワーカー片付けの共通コンテキスト (安全ガード判定・監査ログ出力・実行モード)。
struct CleanupCtx<'a> {
    r: &'a dyn Runner,
    store: &'a Store,
    active: &'a ActiveLeases,
    now: Timestamp,
    asking: AskingPolicy,
    dry_run: bool,
}

/// 追跡中ワーカー 1 件に対する今回 tick での扱い。
#[derive(Debug, PartialEq, Eq)]
enum Disposition {
    /// まだ release 進行中のため待機。
    InProgress,
    /// `escalated` / `blocked` で終わったためログ保護のため自動削除せず追跡一覧から外す。
    PreserveForInspection(&'static str),
    /// release 完了・cancel・expired・withdrawn のため安全ガード付き自動片付けを実行する。
    /// `all_canceled` は全紐づけ依頼が明示的 `canceled` で終わっているときのみ true。
    ReadyToClean {
        why: &'static str,
        all_canceled: bool,
    },
}

/// 追跡レコード `tw` の担当依頼がどう終わったかを `LocalState` から判定する。
fn tracked_disposition(
    tw: &TrackedWorker,
    state: &LocalState,
    mirror_released: bool,
    has_release_activity: bool,
) -> Disposition {
    if tw.intent_ids.is_empty() {
        return if state.has_pending() || state.mirror_has_work || has_release_activity {
            Disposition::InProgress
        } else {
            Disposition::ReadyToClean {
                why: "担当依頼なし",
                all_canceled: false,
            }
        };
    }

    let local_ids: Vec<&str> = tw
        .intent_ids
        .iter()
        .map(String::as_str)
        .filter(|id| !is_mirror_intent_id(id))
        .collect();

    // mirror 合成依頼のみのケース
    if local_ids.is_empty() {
        if !mirror_released
            && matches!(
                tw.lease_dropped_why.as_str(),
                LEASE_DROP_WORKER_ASKING | LEASE_DROP_WORKER_ENDED
            )
        {
            return Disposition::PreserveForInspection("escalated のため確認用に端末を保持");
        }
        if mirror_released
            || (!state.mirror_has_work && !state.has_pending() && !has_release_activity)
        {
            return Disposition::ReadyToClean {
                why: "release 完了 (mirror)",
                all_canceled: false,
            };
        }
        return Disposition::InProgress;
    }

    let pending_owned: BTreeSet<String> =
        state.pending_releases().into_iter().map(|q| q.id).collect();
    if local_ids.iter().any(|id| pending_owned.contains(*id)) {
        return Disposition::InProgress;
    }

    // 全部のローカル依頼が閉じた: 終わり方を見る (Escalated / Blocked が含まれ、かつ Released でなければ調査用に残す)
    let canceled_ids: BTreeSet<&str> = state
        .intents
        .iter()
        .filter_map(|i| match &i.intent {
            Intent::Cancel { intent_ids } => Some(intent_ids.iter().map(String::as_str)),
            _ => None,
        })
        .flatten()
        .collect();

    let mut saw_released = false;
    let mut saw_canceled = false;
    let mut saw_expired = false;
    let mut saw_withdrawn = false;
    let mut saw_escalated = false;
    let mut all_canceled = local_ids.len() == tw.intent_ids.len();

    for id in &local_ids {
        let closing = state
            .events
            .iter()
            .rev()
            .find(|e| !e.kind.is_turn() && e.intent_ids.iter().any(|x| x == id));
        let is_canceled = match closing.map(|e| e.kind) {
            Some(EventKind::Released) => {
                saw_released = true;
                false
            }
            Some(EventKind::Canceled) => {
                saw_canceled = true;
                true
            }
            Some(EventKind::Expired) => {
                saw_expired = true;
                false
            }
            Some(EventKind::Withdrawn) => {
                saw_withdrawn = true;
                false
            }
            Some(EventKind::Escalated | EventKind::Blocked) => {
                saw_escalated = true;
                false
            }
            None if canceled_ids.contains(id) => {
                saw_canceled = true;
                true
            }
            _ => false,
        };
        all_canceled &= is_canceled;
    }

    if saw_escalated && !saw_released {
        return Disposition::PreserveForInspection("escalated のため確認用に端末を保持");
    }
    let why = if saw_released {
        "release 完了"
    } else if saw_canceled {
        "依頼が取り消された"
    } else if saw_expired {
        "依頼が期限切れになった"
    } else if saw_withdrawn {
        "対象 PR が閉じた"
    } else {
        "依頼が終了した"
    };
    Disposition::ReadyToClean { why, all_canceled }
}

/// 1 件の片付け結果。
enum TargetOutcome {
    Cleaned(Box<PruneEntry>),
    Reassigned,
    Skipped(SkipReason),
    Error(String),
}

/// hc バックエンドの release 専用ワーカー 1 件を安全ガード付きで片付ける。
fn cleanup_hc_target(
    ctx: &CleanupCtx<'_>,
    addr: &str,
    expected_name: Option<&str>,
    recorded_space: Option<&str>,
    initial_terminal: Option<&str>,
    recorded_machine: Option<&str>,
    repo_slug: Option<&str>,
) -> TargetOutcome {
    if ctx.active.matches_hc(addr, expected_name) {
        return TargetOutcome::Skipped(SkipReason::ActiveLease);
    }
    let hc = Hc::new(ctx.r);
    if let Err(e) = hc.require() {
        return TargetOutcome::Error(e.message().to_owned());
    }
    let term = match hc.get(addr) {
        Ok(t) => t,
        Err(e) => return TargetOutcome::Error(e.message().to_owned()),
    };
    let (addr_machine, local_addr) = split_addr(addr);
    let machine = addr_machine.or(recorded_machine);

    let Some(term) = term else {
        // 端末自体は既に無い。追跡された space だけが残っていれば安全チェックして閉じる
        let space_res = close_worker_space(
            ctx.r,
            &hc,
            recorded_space,
            machine,
            Some(local_addr),
            initial_terminal,
            ctx.dry_run,
        );
        return TargetOutcome::Cleaned(Box::new(PruneEntry {
            backend: "hc".to_owned(),
            repo: repo_slug.map(ToOwned::to_owned),
            name: expected_name.unwrap_or(addr).to_owned(),
            terminal: Some(addr.to_owned()),
            space: recorded_space.map(ToOwned::to_owned),
            worktree: None,
            already_gone: true,
            space_action: space_res.action_name().to_owned(),
            space_kept_reason: space_res.kept_reason().map(ToOwned::to_owned),
            initial_shell_closed: space_res.initial_shell().map(ToOwned::to_owned),
            cleared_asking: None,
        }));
    };

    // 住所再利用チェック: name 不一致または pjp.role != mq-worker なら絶対に殺さない
    if let Some(want) = expected_name
        && term["name"].as_str() != Some(want)
    {
        return TargetOutcome::Reassigned;
    }
    if label_of(&term, LABEL_ROLE) != Some(ROLE_MQ_WORKER) {
        return TargetOutcome::Reassigned;
    }
    let actual_name = term["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or(expected_name)
        .unwrap_or(addr)
        .to_owned();
    let actual_repo = label_of(&term, LABEL_MQ_REPO)
        .map(ToOwned::to_owned)
        .or_else(|| repo_slug.map(ToOwned::to_owned));

    // 安全ガード 1: pjp.asking が付いているワーカーは既定では片付けない
    let asking = hc_asking_text(&term);
    if matches!(ctx.asking, AskingPolicy::Protect)
        && let Some(text) = asking
    {
        return TargetOutcome::Skipped(SkipReason::Asking(text));
    }
    // 安全ガード 2: 稼働中 (working) や確認待ち (blocked) のワーカーは片付けない
    if !finished(&term) {
        match state_of(&term) {
            Some("working") => return TargetOutcome::Skipped(SkipReason::Working),
            Some("blocked") => return TargetOutcome::Skipped(SkipReason::Blocked),
            _ => {}
        }
        // 安全ガード 3: 生きている子端末 (孫) があるワーカーは片付けない
        match hc.ls(false) {
            Ok(live) if has_live_children(&live, addr) => {
                return TargetOutcome::Skipped(SkipReason::HasChildren);
            }
            Ok(_) => {}
            Err(e) => return TargetOutcome::Error(e.message().to_owned()),
        }
    }

    // 他の安全ガードをすべて満たした場合のみ、pjp.asking を監査ログへ残したうえで外す
    let cleared_asking = match (asking, ctx.asking) {
        (Some(text), AskingPolicy::Clear { reason }) => {
            if !ctx.dry_run {
                let audit_repo = actual_repo.as_deref().and_then(|s| RepoKey::parse(s).ok());
                if let Err(e) = ctx.store.audit(
                    ctx.now,
                    audit_repo.as_ref(),
                    "clear-worker-asking",
                    json!({
                        "backend": "hc",
                        "repo": actual_repo,
                        "name": actual_name,
                        "terminal": addr,
                        "worktree": Value::Null,
                        "asking": text,
                        "reason": reason,
                    }),
                ) {
                    return TargetOutcome::Error(e.message().to_owned());
                }
                if let Err(e) = hc.label(addr, &[format!("{LABEL_ASKING}=")]) {
                    return TargetOutcome::Error(e.message().to_owned());
                }
            }
            Some(text)
        }
        _ => None,
    };

    let term_space = label_of(&term, "herdr.space").map(|s| app_id(s, machine));
    let space = recorded_space.or(term_space.as_deref());

    if !ctx.dry_run
        && let Err(e) = end_terminal(ctx.r, &hc, addr)
    {
        return TargetOutcome::Error(e.message().to_owned());
    }

    let space_res = close_worker_space(
        ctx.r,
        &hc,
        space,
        machine,
        Some(local_addr),
        initial_terminal,
        ctx.dry_run,
    );
    TargetOutcome::Cleaned(Box::new(PruneEntry {
        backend: "hc".to_owned(),
        repo: actual_repo,
        name: actual_name,
        terminal: Some(addr.to_owned()),
        space: space.map(ToOwned::to_owned),
        worktree: None,
        already_gone: false,
        space_action: space_res.action_name().to_owned(),
        space_kept_reason: space_res.kept_reason().map(ToOwned::to_owned),
        initial_shell_closed: space_res.initial_shell().map(ToOwned::to_owned),
        cleared_asking,
    }))
}

/// `hc run` タイムアウト等で `terminal` 未記録のまま追跡された hc ワーカーを `name` から逆引きする。
fn resolve_hc_addr_by_name(
    r: &dyn Runner,
    name: &str,
    machine: Option<&str>,
    repo_slug: &str,
) -> Result<Option<String>> {
    let hc = Hc::new(r);
    if !hc_available(r) {
        return Ok(None);
    }
    let all = hc.ls(true)?;
    for item in all {
        if item["name"].as_str() != Some(name) {
            continue;
        }
        let Some(addr) = item["address"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        if split_addr(addr).0 != machine {
            continue;
        }
        if let Ok(Some(term)) = hc.get(addr)
            && label_of(&term, LABEL_ROLE) == Some(ROLE_MQ_WORKER)
            && label_of(&term, LABEL_MQ_REPO) == Some(repo_slug)
        {
            return Ok(Some(addr.to_owned()));
        }
    }
    Ok(None)
}

/// Orca バックエンドの release 専用ワーカー 1 件を安全ガード付きで片付ける。
fn cleanup_orca_target(
    ctx: &CleanupCtx<'_>,
    worktree_id: Option<&str>,
    terminal: Option<&str>,
    expected_name: &str,
    environment: Option<&str>,
    repo_slug: Option<&str>,
) -> TargetOutcome {
    if ctx
        .active
        .matches_orca(worktree_id, terminal, Some(expected_name))
    {
        return TargetOutcome::Skipped(SkipReason::ActiveLease);
    }
    let orca = match Orca::with_timeout(ctx.r, ORCA_CLEANUP_TIMEOUT) {
        Ok(o) => o,
        Err(e) => return TargetOutcome::Error(e.message().to_owned()),
    };

    let mut list_args = vec!["worktree", "list"];
    if let Some(env) = environment {
        list_args.extend(["--environment", env]);
    }
    let list = match orca.json(&list_args) {
        Ok(v) => v,
        Err(e) => return TargetOutcome::Error(e.message().to_owned()),
    };
    let wt = find_orca_worker_worktree(&list, worktree_id, expected_name);
    let Some(wt) = wt else {
        return TargetOutcome::Cleaned(Box::new(PruneEntry {
            backend: "orca".to_owned(),
            repo: repo_slug.map(ToOwned::to_owned),
            name: expected_name.to_owned(),
            terminal: terminal.map(ToOwned::to_owned),
            space: None,
            worktree: worktree_id.map(ToOwned::to_owned),
            already_gone: true,
            space_action: "already-gone".to_owned(),
            space_kept_reason: None,
            initial_shell_closed: None,
            cleared_asking: None,
        }));
    };

    if wt["isMainWorktree"] == Value::Bool(true) {
        return TargetOutcome::Reassigned;
    }
    let Some(wid) = wt["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
        return TargetOutcome::Error("Orca worktree の id が読めません".to_owned());
    };
    // 自分自身の worktree は絶対に消さない
    if ctx.r.env("ORCA_WORKTREE_ID").as_deref() == Some(wid) {
        return TargetOutcome::Skipped(SkipReason::SelfWorktree);
    }
    // 同一性確認: release 専用ワーカーの worktree か確かめる
    if !orca_worktree_looks_like_worker(wt, expected_name) {
        return TargetOutcome::Reassigned;
    }

    // 安全ガード 1: pjp mark asking (Orca の comment = "答え待ち: …") が付いているなら既定では片付けない
    let asking = orca_asking_text(wt);
    if matches!(ctx.asking, AskingPolicy::Protect)
        && let Some(text) = asking
    {
        return TargetOutcome::Skipped(SkipReason::Asking(text));
    }

    // 安全ガード 2: orca worktree ps で working / blocked / waiting のエージェントがいないか確認する
    let mut ps_args = vec!["worktree", "ps"];
    if let Some(env) = environment {
        ps_args.extend(["--environment", env]);
    }
    let ps = match orca.json(&ps_args) {
        Ok(v) => v,
        Err(e) => return TargetOutcome::Error(e.message().to_owned()),
    };
    if let Some(ps_wt) = ps["worktrees"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|w| w["worktreeId"].as_str() == Some(wid) || w["id"].as_str() == Some(wid))
        && let Some(agents) = ps_wt["agents"].as_array()
    {
        for ag in agents {
            let st = ag["state"].as_str().unwrap_or_default();
            if st == "working" {
                return TargetOutcome::Skipped(SkipReason::Working);
            }
            if matches!(st, "blocked" | "waiting")
                || ag.get("agentWait").is_some_and(Value::is_object)
            {
                return TargetOutcome::Skipped(SkipReason::Blocked);
            }
        }
    }

    // 安全ガード 3: ユーザーが追加した別端末があれば保護する
    let sel = format!("id:{wid}");
    let mut tl_args = vec!["terminal", "list", "--worktree", &sel];
    if let Some(env) = environment {
        tl_args.extend(["--environment", env]);
    }
    let tl = match orca.json(&tl_args) {
        Ok(v) => v,
        Err(e) => return TargetOutcome::Error(e.message().to_owned()),
    };
    let terms = tl["terminals"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let has_other_terminal = match terminal {
        Some(h) => terms
            .iter()
            .any(|t| t["handle"].as_str().is_some_and(|th| th != h)),
        None => terms.len() > 1,
    };
    if has_other_terminal {
        return TargetOutcome::Skipped(SkipReason::OtherTerminals);
    }

    // 他の安全ガードをすべて満たした場合のみ、Orca の答え待ちコメントを監査ログへ残したうえで外す
    let cleared_asking = match (asking, ctx.asking) {
        (Some(text), AskingPolicy::Clear { reason }) => {
            if !ctx.dry_run {
                let audit_repo = repo_slug.and_then(|s| RepoKey::parse(s).ok());
                if let Err(e) = ctx.store.audit(
                    ctx.now,
                    audit_repo.as_ref(),
                    "clear-worker-asking",
                    json!({
                        "backend": "orca",
                        "repo": repo_slug,
                        "name": expected_name,
                        "terminal": terminal,
                        "worktree": wid,
                        "asking": text,
                        "reason": reason,
                    }),
                ) {
                    return TargetOutcome::Error(e.message().to_owned());
                }
                if let Err(e) = orca.set(&sel, environment, &["--comment", ""]) {
                    return TargetOutcome::Error(e.message().to_owned());
                }
            }
            Some(text)
        }
        _ => None,
    };

    if !ctx.dry_run {
        let mut rm_args = vec!["worktree", "rm", "--worktree", &sel, "--delete-branch"];
        if let Some(env) = environment {
            rm_args.extend(["--environment", env]);
        }
        if let Err(e) = orca.json(&rm_args) {
            return TargetOutcome::Error(e.message().to_owned());
        }
    }

    TargetOutcome::Cleaned(Box::new(PruneEntry {
        backend: "orca".to_owned(),
        repo: repo_slug.map(ToOwned::to_owned),
        name: expected_name.to_owned(),
        terminal: terminal.map(ToOwned::to_owned),
        space: None,
        worktree: Some(wid.to_owned()),
        already_gone: false,
        space_action: if ctx.dry_run {
            "would-remove-worktree".to_owned()
        } else {
            "removed-worktree".to_owned()
        },
        space_kept_reason: None,
        initial_shell_closed: None,
        cleared_asking,
    }))
}

/// 追跡レコード 1 件 (`WorkerLeaseRecord`) をバックエンドに応じて安全片付けする。
fn cleanup_worker_record(
    ctx: &CleanupCtx<'_>,
    repo_key: &RepoKey,
    w: &WorkerLeaseRecord,
) -> TargetOutcome {
    let is_orca = w.backend.as_deref() == Some("orca") || w.worktree.is_some();
    if is_orca {
        return cleanup_orca_target(
            ctx,
            w.worktree.as_deref(),
            w.terminal.as_deref(),
            &w.name,
            w.machine.as_deref(),
            Some(&repo_key.slug()),
        );
    }
    let resolved_addr = match &w.terminal {
        Some(a) => Some(a.clone()),
        None => {
            match resolve_hc_addr_by_name(ctx.r, &w.name, w.machine.as_deref(), &repo_key.slug()) {
                Ok(found) => found,
                Err(e) => return TargetOutcome::Error(e.message().to_owned()),
            }
        }
    };
    let Some(addr) = resolved_addr else {
        // 端末が見つからない (hc run タイムアウト後に起動されていなかった等)。space だけ残っていれば閉じる
        let hc = Hc::new(ctx.r);
        let space_res = if w.space.is_some() && hc_available(ctx.r) {
            close_worker_space(
                ctx.r,
                &hc,
                w.space.as_deref(),
                w.machine.as_deref(),
                None,
                w.initial_terminal.as_deref(),
                ctx.dry_run,
            )
        } else {
            SpaceCloseResult::NoSpace
        };
        return TargetOutcome::Cleaned(Box::new(PruneEntry {
            backend: "hc".to_owned(),
            repo: Some(repo_key.slug()),
            name: w.name.clone(),
            terminal: None,
            space: w.space.clone(),
            worktree: None,
            already_gone: true,
            space_action: space_res.action_name().to_owned(),
            space_kept_reason: space_res.kept_reason().map(ToOwned::to_owned),
            initial_shell_closed: space_res.initial_shell().map(ToOwned::to_owned),
            cleared_asking: None,
        }));
    };
    cleanup_hc_target(
        ctx,
        &addr,
        Some(&w.name),
        w.space.as_deref(),
        w.initial_terminal.as_deref(),
        w.machine.as_deref(),
        Some(&repo_key.slug()),
    )
}

/// `workers.json` の追跡ワーカーのうち、release 完了・取り消し・期限切れ・クローズ済みの
/// ものを安全ガード付きで自動片付けする。返り値は「一時見送り (working や一時エラー) があり次回 tick で再試行すべきか」。
pub fn cleanup_tracked_workers(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    mirror_released: bool,
    now: Timestamp,
    lines: &mut Vec<String>,
) -> Result<bool> {
    let tracked = repo.tracked_workers()?;
    if tracked.is_empty() {
        return Ok(false);
    }
    let state = repo.load(store, now)?;
    if state.circuit.paused {
        return Ok(false);
    }
    let has_release_activity = repo
        .view()
        .ok()
        .flatten()
        .is_some_and(|v| v["release_activity"].is_object());
    let active = ActiveLeases::load(store, now);

    let mut remaining: Vec<TrackedWorker> = Vec::new();
    let mut changed = false;
    let mut retry_soon = false;

    for tw in tracked {
        if active.matches_record(&tw.worker) {
            remaining.push(tw);
            continue;
        }
        match tracked_disposition(&tw, &state, mirror_released, has_release_activity) {
            Disposition::InProgress => {
                remaining.push(tw);
            }
            Disposition::PreserveForInspection(why) => {
                changed = true;
                let _ = store.audit(
                    now,
                    Some(&repo.key),
                    "cleanup-release-worker",
                    json!({
                        "action": "preserved",
                        "why": why,
                        "name": tw.worker.name,
                        "terminal": tw.worker.terminal,
                        "worktree": tw.worker.worktree,
                    }),
                );
            }
            Disposition::ReadyToClean { why, all_canceled } => {
                let ctx = CleanupCtx {
                    r,
                    store,
                    active: &active,
                    now,
                    asking: if all_canceled {
                        AskingPolicy::Clear { reason: "canceled" }
                    } else {
                        AskingPolicy::Protect
                    },
                    dry_run: false,
                };
                match cleanup_worker_record(&ctx, &repo.key, &tw.worker) {
                    TargetOutcome::Cleaned(entry) => {
                        changed = true;
                        let _ = store.audit(
                            now,
                            Some(&repo.key),
                            "cleanup-release-worker",
                            json!({
                                "ok": true,
                                "why": why,
                                "entry": entry.to_json(),
                            }),
                        );
                        lines.push(format_cleaned_line(
                            &repo.key.to_string(),
                            &entry,
                            Some(why),
                        ));
                    }
                    TargetOutcome::Reassigned => {
                        changed = true;
                        let _ = store.audit(
                            now,
                            Some(&repo.key),
                            "cleanup-release-worker",
                            json!({
                                "action": "reassigned-skipped",
                                "why": why,
                                "name": tw.worker.name,
                                "terminal": tw.worker.terminal,
                                "worktree": tw.worker.worktree,
                            }),
                        );
                    }
                    TargetOutcome::Skipped(reason) => {
                        let transient =
                            matches!(reason, SkipReason::Working | SkipReason::ActiveLease);
                        if transient && now.secs - tw.tracked_at.secs < DEFERRED_RETRY_SECS {
                            retry_soon = true;
                        }
                        remaining.push(tw);
                    }
                    TargetOutcome::Error(err) => {
                        let _ = store.audit(
                            now,
                            Some(&repo.key),
                            "cleanup-release-worker",
                            json!({
                                "ok": false,
                                "why": why,
                                "name": tw.worker.name,
                                "terminal": tw.worker.terminal,
                                "worktree": tw.worker.worktree,
                                "error": err,
                            }),
                        );
                        if now.secs - tw.tracked_at.secs < DEFERRED_RETRY_SECS {
                            retry_soon = true;
                        }
                        remaining.push(tw);
                    }
                }
            }
        }
    }

    if changed {
        repo.update_tracked_workers(|list| *list = remaining)?;
    }
    Ok(retry_soon)
}

fn format_cleaned_line(repo_label: &str, entry: &PruneEntry, why: Option<&str>) -> String {
    let target = entry
        .terminal
        .as_deref()
        .or(entry.worktree.as_deref())
        .unwrap_or(&entry.name);
    let why_part = match (entry.cleared_asking.is_some(), why) {
        (true, Some(w)) => format!(" (pjp.asking を解除・{w})"),
        (true, None) => " (pjp.asking を解除)".to_owned(),
        (false, Some(w)) => format!(" ({w})"),
        (false, None) => String::new(),
    };
    if entry.already_gone {
        match entry.space_action.as_str() {
            "closed" => format!(
                "{repo_label}: release 専用ワーカー {target} の残存 space を閉じた{why_part}"
            ),
            "kept" => format!(
                "{repo_label}: release 専用ワーカー {target} は終了済み ({}){why_part}",
                entry.space_kept_reason.as_deref().unwrap_or("space を保護")
            ),
            _ => format!("{repo_label}: release 専用ワーカー {target} の追跡を片付けた{why_part}"),
        }
    } else if entry.backend == "orca" {
        format!(
            "{repo_label}: Orca release 専用ワーカー {} (worktree {}) を片付けた{why_part}",
            entry.name,
            entry.worktree.as_deref().unwrap_or("-")
        )
    } else {
        match entry.space_action.as_str() {
            "closed" => {
                format!("{repo_label}: release 専用ワーカー {target} と space を片付けた{why_part}")
            }
            "kept" => format!(
                "{repo_label}: release 専用ワーカー {target} を終了した ({}){why_part}",
                entry.space_kept_reason.as_deref().unwrap_or("space を保護")
            ),
            _ => format!("{repo_label}: release 専用ワーカー {target} を片付けた{why_part}"),
        }
    }
}

/// 問い文字列を 1 行の短い要旨に整える (案内出力用)。
fn summarize_asking(raw: &str) -> String {
    const MAX_CHARS: usize = 60;
    let one_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = one_line.chars();
    let head: String = chars.by_ref().take(MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// `pjp mq cancel` で release 依頼を取り消した直後に、取り消した依頼に紐づく生存中の release 専用ワーカーがあれば
/// 1 行ずつの片付け案内を返す (best-effort: `hc` / `orca` が使えない環境やエラー時も `cancel` を落とさない)。
pub fn canceled_worker_hints(
    r: &dyn Runner,
    repo: &RepoStore,
    canceled_release_ids: &BTreeSet<String>,
) -> Vec<String> {
    if canceled_release_ids.is_empty() {
        return Vec::new();
    }
    let mut candidates: Vec<(WorkerLeaseRecord, bool)> = Vec::new();
    if let Ok(tracked) = repo.tracked_workers() {
        for tw in tracked {
            if tw
                .intent_ids
                .iter()
                .any(|id| canceled_release_ids.contains(id))
            {
                candidates.push((tw.worker, false));
            }
        }
    }
    if let Ok(Some(lease)) = repo.lease()
        && let Some(w) = lease.worker
        && !w.retiring()
        && lease
            .intent_ids
            .iter()
            .any(|id| canceled_release_ids.contains(id))
    {
        let dup = candidates.iter().any(|(existing, _)| {
            existing.name == w.name
                || (existing.terminal.is_some() && existing.terminal == w.terminal)
                || (existing.worktree.is_some() && existing.worktree == w.worktree)
        });
        if !dup {
            candidates.push((w, true));
        }
    }
    if candidates.is_empty() {
        return Vec::new();
    }

    let mut hints = Vec::new();
    let hc_ok = hc_available(r);
    let hc = Hc::with_timeout(r, Duration::from_secs(10));
    let repo_display = repo.key.to_string();

    for (w, has_lease) in candidates {
        let is_orca = w.backend.as_deref() == Some("orca") || w.worktree.is_some();
        if is_orca {
            if let Some(line) = canceled_orca_worker_hint(r, &repo_display, &w, has_lease) {
                hints.push(line);
            }
            continue;
        }
        let addr = match &w.terminal {
            Some(a) => Some(a.clone()),
            None if hc_ok => {
                resolve_hc_addr_by_name(r, &w.name, w.machine.as_deref(), &repo.key.slug())
                    .ok()
                    .flatten()
            }
            None => None,
        };
        let Some(addr) = addr else {
            let cmd = format!("pjp mq prune {repo_display} --include-asking");
            hints.push(format_canceled_hint(
                &w.name,
                "端末住所未記録",
                has_lease,
                &cmd,
            ));
            continue;
        };
        if !hc_ok {
            let cmd = format!("pjp mq prune {repo_display} --terminal {addr} --include-asking");
            hints.push(format_canceled_hint(
                &w.name,
                &format!("{addr}・状態未確認"),
                has_lease,
                &cmd,
            ));
            continue;
        }
        match hc.get(&addr) {
            Ok(None) => {}
            Ok(Some(term)) => {
                if term["name"].as_str() != Some(w.name.as_str())
                    || label_of(&term, LABEL_ROLE) != Some(ROLE_MQ_WORKER)
                    || finished(&term)
                {
                    continue;
                }
                let status = state_of(&term).unwrap_or("live");
                let asking = hc_asking_text(&term);
                let (state_desc, cmd) = match asking.as_deref() {
                    Some(ask) => (
                        format!("{addr}・{status}・pjp.asking: {}", summarize_asking(ask)),
                        format!("pjp mq prune {repo_display} --terminal {addr} --include-asking"),
                    ),
                    None => (
                        format!("{addr}・{status}"),
                        format!("pjp mq prune {repo_display} --terminal {addr}"),
                    ),
                };
                hints.push(format_canceled_hint(&w.name, &state_desc, has_lease, &cmd));
            }
            Err(_) => {
                let cmd = format!("pjp mq prune {repo_display} --terminal {addr} --include-asking");
                hints.push(format_canceled_hint(
                    &w.name,
                    &format!("{addr}・状態未確認"),
                    has_lease,
                    &cmd,
                ));
            }
        }
    }
    hints
}

fn canceled_orca_worker_hint(
    r: &dyn Runner,
    repo_display: &str,
    w: &WorkerLeaseRecord,
    has_lease: bool,
) -> Option<String> {
    let target = w.worktree.as_deref().unwrap_or(&w.name);
    let fallback_cmd = format!("pjp mq prune {repo_display} --include-asking");
    let Ok(orca) = Orca::with_timeout(r, Duration::from_secs(10)) else {
        return Some(format_canceled_hint(
            &w.name,
            &format!("Orca {target}・状態未確認"),
            has_lease,
            &fallback_cmd,
        ));
    };
    let mut list_args = vec!["worktree", "list"];
    if let Some(env) = w.machine.as_deref() {
        list_args.extend(["--environment", env]);
    }
    let Ok(list) = orca.json(&list_args) else {
        return Some(format_canceled_hint(
            &w.name,
            &format!("Orca {target}・状態未確認"),
            has_lease,
            &fallback_cmd,
        ));
    };
    let wt = find_orca_worker_worktree(&list, w.worktree.as_deref(), &w.name)?;
    if wt["isMainWorktree"] == Value::Bool(true) {
        return None;
    }
    let asking = orca_asking_text(wt);
    let (state_desc, cmd) = match asking.as_deref() {
        Some(ask) if !ask.is_empty() => (
            format!("Orca {target}・答え待ち: {}", summarize_asking(ask)),
            format!("pjp mq prune {repo_display} --include-asking"),
        ),
        Some(_) => (
            format!("Orca {target}・答え待ちあり"),
            format!("pjp mq prune {repo_display} --include-asking"),
        ),
        None => (
            format!("Orca {target}・残存"),
            format!("pjp mq prune {repo_display}"),
        ),
    };
    Some(format_canceled_hint(&w.name, &state_desc, has_lease, &cmd))
}

fn format_canceled_hint(name: &str, state_desc: &str, has_lease: bool, cmd: &str) -> String {
    if has_lease {
        format!(
            "関連 release ワーカー: {name} ({state_desc}・占有札あり) — 占有札の解除後に常駐の自動片付け対象になる / 手動で片付けるなら: {cmd}"
        )
    } else {
        format!(
            "関連 release ワーカー: {name} ({state_desc}) — 常駐の自動片付け対象になる / 手動で今すぐ片付けるなら: {cmd}"
        )
    }
}

/// hc コマンドと core が利用可能か (hc の端末外では止まっている core を起こさない)。
fn hc_available(r: &dyn Runner) -> bool {
    if r.which("hc").is_none() {
        return false;
    }
    if r.env("HC_TERMINAL_ID").is_some() {
        return true;
    }
    r.run(
        &herdr::command("hc")
            .args(["server", "status", "--json"])
            .timeout(Duration::from_secs(15)),
    )
    .ok()
    .filter(pjp_core::process::Output::success)
    .and_then(|o| serde_json::from_str::<Value>(o.stdout.trim()).ok())
    .is_some_and(|v| v["pid"].is_u64())
}

/// `pjp mq prune`: 完了済み・孤児の `mq-worker` 端末／space／Orca worktree を安全ガード付きで片付ける。
pub fn prune(
    r: &dyn Runner,
    store: &Store,
    opts: &PruneOptions,
    lock_wait: Duration,
) -> Result<PruneReport> {
    let now = r.now()?;
    let asking = if opts.include_asking {
        AskingPolicy::Clear {
            reason: "prune-include-asking",
        }
    } else {
        AskingPolicy::Protect
    };
    let mut report = PruneReport {
        dry_run: opts.dry_run,
        include_asking: opts.include_asking,
        ..PruneReport::default()
    };

    if let Some(addr) = opts.terminal.as_deref() {
        if !is_valid_terminal_addr(addr) {
            return Err(Error::config(format!(
                "--terminal の住所の書式が不正です: {addr:?}"
            )));
        }
        return prune_single_terminal(r, store, opts, asking, addr, now, lock_wait);
    }

    let repos: Vec<RepoStore> = match &opts.repo {
        Some(k) => vec![store.repo(k)],
        None => store.repos(),
    };

    let mut seen_hc_addrs: BTreeSet<String> = BTreeSet::new();
    let mut seen_orca_wts: BTreeSet<String> = BTreeSet::new();
    let mut seen_names: BTreeSet<String> = BTreeSet::new();
    let mut any_orca_tracked = false;

    // 1. 各 repo の workers.json に追跡されているワーカーを処理する (repo ごとに exec_lock を取る)
    for repo in &repos {
        let tracked = repo.tracked_workers()?;
        if tracked.is_empty() {
            continue;
        }
        let Some(_exec) = repo.exec_lock(lock_wait)? else {
            report.errors.push(PruneError {
                backend: "hc".to_owned(),
                repo: Some(repo.key.slug()),
                name: repo.key.to_string(),
                terminal: None,
                worktree: None,
                error: "ほかの process が 1 手を進めている最中のためロックを取れません".to_owned(),
            });
            continue;
        };
        let active = ActiveLeases::load(store, now);
        let ctx = CleanupCtx {
            r,
            store,
            active: &active,
            now,
            asking,
            dry_run: opts.dry_run,
        };
        let tracked = repo.tracked_workers()?;
        let mut kept_records: Vec<TrackedWorker> = Vec::new();
        let mut changed = false;

        for tw in tracked {
            let is_orca =
                tw.worker.backend.as_deref() == Some("orca") || tw.worker.worktree.is_some();
            if is_orca {
                any_orca_tracked = true;
            }
            seen_names.insert(tw.worker.name.clone());
            if let Some(t) = &tw.worker.terminal {
                seen_hc_addrs.insert(t.clone());
            }
            if let Some(w) = &tw.worker.worktree {
                seen_orca_wts.insert(w.clone());
            }

            match cleanup_worker_record(&ctx, &repo.key, &tw.worker) {
                TargetOutcome::Cleaned(entry) => {
                    if let Some(t) = &entry.terminal {
                        seen_hc_addrs.insert(t.clone());
                    }
                    if let Some(w) = &entry.worktree {
                        seen_orca_wts.insert(w.clone());
                    }
                    if !opts.dry_run {
                        changed = true;
                        let _ = store.audit(
                            now,
                            Some(&repo.key),
                            "prune-release-worker",
                            json!({"ok": true, "entry": entry.to_json()}),
                        );
                    }
                    report.cleaned.push(*entry);
                }
                TargetOutcome::Reassigned => {
                    if !opts.dry_run {
                        changed = true;
                    }
                    report.skipped.push(PruneSkip {
                        backend: if is_orca { "orca" } else { "hc" }.to_owned(),
                        repo: Some(repo.key.slug()),
                        name: tw.worker.name.clone(),
                        terminal: tw.worker.terminal.clone(),
                        worktree: tw.worker.worktree.clone(),
                        reason: "reassigned".to_owned(),
                        detail: "端末の住所が別端末に再利用されているため保護".to_owned(),
                    });
                }
                TargetOutcome::Skipped(reason) => {
                    kept_records.push(tw.clone());
                    report.skipped.push(PruneSkip {
                        backend: if is_orca { "orca" } else { "hc" }.to_owned(),
                        repo: Some(repo.key.slug()),
                        name: tw.worker.name.clone(),
                        terminal: tw.worker.terminal.clone(),
                        worktree: tw.worker.worktree.clone(),
                        reason: reason.code().to_owned(),
                        detail: reason.detail(),
                    });
                }
                TargetOutcome::Error(err) => {
                    kept_records.push(tw.clone());
                    report.errors.push(PruneError {
                        backend: if is_orca { "orca" } else { "hc" }.to_owned(),
                        repo: Some(repo.key.slug()),
                        name: tw.worker.name.clone(),
                        terminal: tw.worker.terminal.clone(),
                        worktree: tw.worker.worktree.clone(),
                        error: err,
                    });
                }
            }
        }
        if changed && !opts.dry_run {
            repo.update_tracked_workers(|list| *list = kept_records)?;
        }
    }

    // 2. hc ls --all --json で、過去バージョンや異常終了で workers.json に載っていない孤児 mq-worker をスキャン
    let active = ActiveLeases::load(store, now);
    let scan_ctx = CleanupCtx {
        r,
        store,
        active: &active,
        now,
        asking,
        dry_run: opts.dry_run,
    };
    if hc_available(r) {
        let hc = Hc::new(r);
        match hc.ls(true) {
            Ok(all_terms) => {
                for item in all_terms {
                    let Some(addr) = item["address"].as_str().filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    if seen_hc_addrs.contains(addr) {
                        continue;
                    }
                    let name = item["name"].as_str().unwrap_or_default();
                    if !name.starts_with(WORKER_NAME_PREFIX) {
                        continue;
                    }
                    let Ok(Some(term)) = hc.get(addr) else {
                        continue;
                    };
                    if label_of(&term, LABEL_ROLE) != Some(ROLE_MQ_WORKER) {
                        continue;
                    }
                    let term_repo = label_of(&term, LABEL_MQ_REPO).map(str::to_ascii_lowercase);
                    if let Some(want_repo) = &opts.repo
                        && term_repo.as_deref() != Some(want_repo.slug().as_str())
                    {
                        continue;
                    }
                    seen_hc_addrs.insert(addr.to_owned());
                    let repo_key = term_repo.as_deref().and_then(|s| RepoKey::parse(s).ok());
                    match cleanup_hc_target(
                        &scan_ctx,
                        addr,
                        Some(name),
                        None,
                        None,
                        None,
                        term_repo.as_deref(),
                    ) {
                        TargetOutcome::Cleaned(entry) => {
                            if !opts.dry_run {
                                let _ = store.audit(
                                    now,
                                    repo_key.as_ref(),
                                    "prune-release-worker",
                                    json!({"ok": true, "orphan": true, "entry": entry.to_json()}),
                                );
                            }
                            report.cleaned.push(*entry);
                        }
                        TargetOutcome::Reassigned => {}
                        TargetOutcome::Skipped(reason) => {
                            report.skipped.push(PruneSkip {
                                backend: "hc".to_owned(),
                                repo: term_repo,
                                name: name.to_owned(),
                                terminal: Some(addr.to_owned()),
                                worktree: None,
                                reason: reason.code().to_owned(),
                                detail: reason.detail(),
                            });
                        }
                        TargetOutcome::Error(err) => {
                            report.errors.push(PruneError {
                                backend: "hc".to_owned(),
                                repo: term_repo,
                                name: name.to_owned(),
                                terminal: Some(addr.to_owned()),
                                worktree: None,
                                error: err,
                            });
                        }
                    }
                }
            }
            Err(e) => {
                report.errors.push(PruneError {
                    backend: "hc".to_owned(),
                    repo: opts.repo.as_ref().map(RepoKey::slug),
                    name: "hc ls".to_owned(),
                    terminal: None,
                    worktree: None,
                    error: e.message().to_owned(),
                });
            }
        }
    }

    // 3. Orca の孤児 worktree (pjp-mq-rel-*) をスキャン (Orca 環境または Orca 追跡レコードがあるとき)
    if (orca::active(r) || any_orca_tracked)
        && let Ok(orca) = Orca::with_timeout(r, ORCA_CLEANUP_TIMEOUT)
        && let Ok(list) = orca.json(&["worktree", "list"])
    {
        let repo_slug_by_id: BTreeMap<String, String> = orca
            .json(&["repo", "list"])
            .ok()
            .and_then(|v| v["repos"].as_array().cloned())
            .into_iter()
            .flatten()
            .filter_map(|rp| {
                Some((
                    rp["id"].as_str()?.to_owned(),
                    rp["gitRemoteIdentity"]["canonicalKey"]
                        .as_str()?
                        .to_ascii_lowercase(),
                ))
            })
            .collect();
        let repo_id_filter: Option<BTreeSet<String>> = opts.repo.as_ref().map(|want| {
            let want_slug = want.slug();
            repo_slug_by_id
                .iter()
                .filter(|(_, slug)| **slug == want_slug)
                .map(|(id, _)| id.clone())
                .collect()
        });

        for wt in list["worktrees"].as_array().into_iter().flatten() {
            if wt["isMainWorktree"] == Value::Bool(true) {
                continue;
            }
            let Some(wid) = wt["id"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            if seen_orca_wts.contains(wid) {
                continue;
            }
            let name = wt["name"].as_str().unwrap_or_default();
            if !name.starts_with(WORKER_NAME_PREFIX) || seen_names.contains(name) {
                continue;
            }
            let rid = wt["repoId"].as_str().unwrap_or_default();
            if let Some(allowed) = &repo_id_filter
                && !allowed.contains(rid)
            {
                continue;
            }
            let slug = repo_slug_by_id.get(rid).cloned();
            let repo_key = slug.as_deref().and_then(|s| RepoKey::parse(s).ok());
            match cleanup_orca_target(&scan_ctx, Some(wid), None, name, None, slug.as_deref()) {
                TargetOutcome::Cleaned(entry) => {
                    if !opts.dry_run {
                        let _ = store.audit(
                            now,
                            repo_key.as_ref(),
                            "prune-release-worker",
                            json!({"ok": true, "orphan": true, "entry": entry.to_json()}),
                        );
                    }
                    report.cleaned.push(*entry);
                }
                TargetOutcome::Reassigned => {}
                TargetOutcome::Skipped(reason) => {
                    report.skipped.push(PruneSkip {
                        backend: "orca".to_owned(),
                        repo: slug,
                        name: name.to_owned(),
                        terminal: None,
                        worktree: Some(wid.to_owned()),
                        reason: reason.code().to_owned(),
                        detail: reason.detail(),
                    });
                }
                TargetOutcome::Error(err) => {
                    report.errors.push(PruneError {
                        backend: "orca".to_owned(),
                        repo: slug,
                        name: name.to_owned(),
                        terminal: None,
                        worktree: Some(wid.to_owned()),
                        error: err,
                    });
                }
            }
        }
    }

    Ok(report)
}

/// `--terminal <addr>` 指定時の単一 hc 端末片付け (安全ガード該当や非 `mq-worker` 端末はエラー・スキップで保護する)。
fn prune_single_terminal(
    r: &dyn Runner,
    store: &Store,
    opts: &PruneOptions,
    asking: AskingPolicy,
    addr: &str,
    now: Timestamp,
    lock_wait: Duration,
) -> Result<PruneReport> {
    let mut report = PruneReport {
        dry_run: opts.dry_run,
        include_asking: opts.include_asking,
        ..PruneReport::default()
    };
    let hc = Hc::new(r);
    hc.require()?;

    // 追跡レコードがあれば space / initial_terminal / machine を引き継ぐ
    let mut tracked_match: Option<(RepoStore, TrackedWorker)> = None;
    for repo in store.repos() {
        if let Ok(list) = repo.tracked_workers()
            && let Some(tw) = list
                .into_iter()
                .find(|w| w.worker.terminal.as_deref() == Some(addr))
        {
            tracked_match = Some((repo, tw));
            break;
        }
    }

    let term = hc.get(addr)?;
    let term_repo = term
        .as_ref()
        .and_then(|t| label_of(t, LABEL_MQ_REPO))
        .map(str::to_ascii_lowercase);
    if let Some(t) = &term {
        if label_of(t, LABEL_ROLE) != Some(ROLE_MQ_WORKER) {
            return Err(Error::failure(format!(
                "端末 {addr} は release 専用ワーカー ({LABEL_ROLE}={ROLE_MQ_WORKER}) ではないため片付けない"
            )));
        }
        if let Some(want) = &opts.repo
            && term_repo.as_deref() != Some(want.slug().as_str())
        {
            return Err(Error::failure(format!(
                "端末 {addr} の repo ({}) が指定した repo ({want}) と一致しません",
                term_repo.as_deref().unwrap_or("-")
            )));
        }
    } else if tracked_match.is_none() {
        return Err(Error::failure(format!("端末 {addr} が見つかりません")));
    }

    let lock_repo = tracked_match
        .as_ref()
        .map(|(rs, _)| rs.clone())
        .or_else(|| {
            term_repo
                .as_deref()
                .and_then(|s| RepoKey::parse(s).ok())
                .map(|k| store.repo(&k))
        });
    let _exec = match &lock_repo {
        Some(rs) => Some(rs.exec_lock(lock_wait)?.ok_or_else(|| {
            Error::failure(format!(
                "{}: ほかの process が 1 手を進めている最中のため片付けられません",
                rs.key
            ))
        })?),
        None => None,
    };

    let active = ActiveLeases::load(store, now);
    let ctx = CleanupCtx {
        r,
        store,
        active: &active,
        now,
        asking,
        dry_run: opts.dry_run,
    };
    let (expected_name, rec_space, init_term, rec_machine, repo_slug) = match &tracked_match {
        Some((rs, tw)) => (
            Some(tw.worker.name.as_str()),
            tw.worker.space.as_deref(),
            tw.worker.initial_terminal.as_deref(),
            tw.worker.machine.as_deref(),
            Some(rs.key.slug()),
        ),
        None => (None, None, None, None, term_repo.clone()),
    };

    match cleanup_hc_target(
        &ctx,
        addr,
        expected_name,
        rec_space,
        init_term,
        rec_machine,
        repo_slug.as_deref(),
    ) {
        TargetOutcome::Cleaned(entry) => {
            if !opts.dry_run {
                if let Some((rs, tw)) = &tracked_match {
                    let _ = rs.update_tracked_workers(|list| {
                        list.retain(|w| {
                            w.worker.name != tw.worker.name
                                && w.worker.terminal.as_deref() != Some(addr)
                        });
                    });
                }
                let audit_key = lock_repo.as_ref().map(|rs| &rs.key);
                let _ = store.audit(
                    now,
                    audit_key,
                    "prune-release-worker",
                    json!({"ok": true, "single": true, "entry": entry.to_json()}),
                );
            }
            report.cleaned.push(*entry);
        }
        TargetOutcome::Reassigned => {
            report.errors.push(PruneError {
                backend: "hc".to_owned(),
                repo: repo_slug,
                name: expected_name.unwrap_or(addr).to_owned(),
                terminal: Some(addr.to_owned()),
                worktree: None,
                error: "端末の住所が別端末に再利用されているため片付けない".to_owned(),
            });
        }
        TargetOutcome::Skipped(reason) => {
            report.skipped.push(PruneSkip {
                backend: "hc".to_owned(),
                repo: repo_slug,
                name: term
                    .as_ref()
                    .and_then(|t| t["name"].as_str())
                    .or(expected_name)
                    .unwrap_or(addr)
                    .to_owned(),
                terminal: Some(addr.to_owned()),
                worktree: None,
                reason: reason.code().to_owned(),
                detail: reason.detail(),
            });
        }
        TargetOutcome::Error(err) => {
            report.errors.push(PruneError {
                backend: "hc".to_owned(),
                repo: repo_slug,
                name: expected_name.unwrap_or(addr).to_owned(),
                terminal: Some(addr.to_owned()),
                worktree: None,
                error: err,
            });
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::Fake;

    #[test]
    fn valid_terminal_addr_rejects_flags_and_garbage() {
        for ok in ["t1", "t99", "box-a/t12", "win_1.local/t4a"] {
            assert!(is_valid_terminal_addr(ok), "{ok}");
        }
        for ng in [
            "",
            " t1",
            "t1 ",
            "-t1",
            "box/-t1",
            "a/b/c",
            "../t1",
            "t1;rm -rf /",
            "t1\nt2",
        ] {
            assert!(!is_valid_terminal_addr(ng), "{ng:?}");
        }
    }

    #[test]
    fn untouched_empty_shell_checks_all_safety_guards() {
        let linux = Fake::quiet();
        let base_shell = || {
            json!({
                "address": "t98",
                "state": "live",
                "name": null,
                "reported": false,
                "turn": 0,
                "status": null,
                "labels": {"herdr.space": "sp99", "herdr.tab": "tb99"},
                "foreground": {
                    "name": "pwsh.exe",
                    "argv": ["C:\\Program Files\\PowerShell\\7\\pwsh.exe", "-NoLogo"],
                    "cwd": "C:\\Users\\alice\\.local\\state\\pjp\\mq\\worker",
                    "pid": 1234
                }
            })
        };

        // 1. 正常な初期空シェル (Windows パス表記差も正規化して一致)
        assert!(is_untouched_empty_shell(
            &linux,
            &base_shell(),
            "t98",
            None,
            Some(r"\\?\C:\Users\Alice\.local\state\pjp\mq\worker\"),
            &[],
        ));

        // 2. ユーザーが cd で別ディレクトリへ移動 → 保護
        assert!(!is_untouched_empty_shell(
            &linux,
            &base_shell(),
            "t98",
            None,
            Some(r"C:\Users\alice\other-repo"),
            &[],
        ));

        // 3. pjp.* ラベルあり → 保護
        let mut with_role = base_shell();
        with_role["labels"]["pjp.role"] = json!("hub");
        assert!(!is_untouched_empty_shell(
            &linux,
            &with_role,
            "t98",
            None,
            None,
            &[]
        ));

        // 4. 名前付き端末 → 保護
        let mut named = base_shell();
        named["name"] = json!("my-shell");
        assert!(!is_untouched_empty_shell(
            &linux,
            &named,
            "t98",
            None,
            None,
            &[]
        ));

        // 5. reported = true (過去に agent が動いた) → 保護
        let mut reported = base_shell();
        reported["reported"] = json!(true);
        assert!(!is_untouched_empty_shell(
            &linux,
            &reported,
            "t98",
            None,
            None,
            &[]
        ));

        // 6. foreground が非シェル (vim / claude) またはコマンド実行引数 (-c / script.sh) → 保護
        let mut vim = base_shell();
        vim["foreground"]["name"] = json!("vim");
        vim["foreground"]["argv"] = json!(["vim", "README.md"]);
        assert!(!is_untouched_empty_shell(
            &linux,
            &vim,
            "t98",
            None,
            None,
            &[]
        ));

        let mut script = base_shell();
        script["foreground"]["name"] = json!("bash");
        script["foreground"]["argv"] = json!(["/bin/bash", "build.sh"]);
        assert!(!is_untouched_empty_shell(
            &linux,
            &script,
            "t98",
            None,
            None,
            &[]
        ));

        let mut cmd_flag = base_shell();
        cmd_flag["foreground"]["name"] = json!("pwsh.exe");
        cmd_flag["foreground"]["argv"] = json!(["pwsh.exe", "-Command", "cargo test"]);
        assert!(!is_untouched_empty_shell(
            &linux,
            &cmd_flag,
            "t98",
            None,
            None,
            &[]
        ));

        // 7. foreground 欠落 → fail-closed で保護
        let mut no_fg = base_shell();
        no_fg.as_object_mut().unwrap().remove("foreground");
        assert!(!is_untouched_empty_shell(
            &linux,
            &no_fg,
            "t98",
            None,
            None,
            &[]
        ));

        // 8. 子端末あり → 保護
        let kids = vec![json!({"address": "t200", "parent": "t98", "state": "live"})];
        assert!(!is_untouched_empty_shell(
            &linux,
            &base_shell(),
            "t98",
            None,
            None,
            &kids
        ));
    }

    #[test]
    fn untouched_empty_shell_checks_windows_descendants_fail_closed() {
        let shell = json!({
            "address": "t98",
            "state": "live",
            "name": null,
            "reported": false,
            "turn": 0,
            "status": null,
            "labels": {"herdr.space": "sp99"},
            "foreground": {
                "name": "pwsh.exe",
                "argv": ["pwsh.exe", "-NoLogo"],
                "cwd": "C:\\Users\\alice\\.local\\state\\pjp\\mq\\worker",
                "pid": 4242
            }
        });

        // 1. Windows ローカル: 子孫なし・conhost / OpenConsole のみ → 未操作空シェル
        let win_empty = Fake::quiet().windows().descendants(4242, &[]);
        assert!(is_untouched_empty_shell(
            &win_empty,
            &shell,
            "t98",
            None,
            None,
            &[]
        ));
        let win_conhost = Fake::quiet()
            .windows()
            .descendants(4242, &["conhost.exe", "OpenConsole.exe"]);
        assert!(is_untouched_empty_shell(
            &win_conhost,
            &shell,
            "t98",
            None,
            None,
            &[]
        ));

        // 2. Windows ローカル: ユーザーが中で別プロセス (vim / claude) を実行中 → 保護
        let win_busy = Fake::quiet()
            .windows()
            .descendants(4242, &["conhost.exe", "vim.exe"]);
        assert!(!is_untouched_empty_shell(
            &win_busy,
            &shell,
            "t98",
            None,
            None,
            &[]
        ));

        // 3. Windows ローカル: 子孫取得失敗 (未設定/エラー) や pid 欠落 → fail-closed で保護
        let win_err = Fake::quiet().windows();
        assert!(!is_untouched_empty_shell(
            &win_err,
            &shell,
            "t98",
            None,
            None,
            &[]
        ));
        let mut no_pid = shell.clone();
        no_pid["foreground"].as_object_mut().unwrap().remove("pid");
        assert!(!is_untouched_empty_shell(
            &win_empty,
            &no_pid,
            "t98",
            None,
            None,
            &[]
        ));

        // 4. リモートマシン (machine = Some("wsl1")) では Windows ローカル PID 検査を走らせない
        assert!(is_untouched_empty_shell(
            &win_err,
            &shell,
            "wsl1/t98",
            Some("wsl1"),
            None,
            &[]
        ));
    }

    #[test]
    fn untouched_empty_shell_allows_herdr_pwsh_cwd_hook_only() {
        let make_shell = |name: &str, argv: Value| {
            json!({
                "address": "t98",
                "state": "live",
                "name": null,
                "reported": false,
                "turn": 0,
                "status": null,
                "labels": {"herdr.space": "sp99", "herdr.tab": "tb99"},
                "foreground": {
                    "name": name,
                    "argv": argv,
                    "cwd": "C:\\Users\\alice\\.local\\state\\pjp\\mq\\worker",
                    "pid": 4242
                }
            })
        };
        let win_ok = Fake::quiet().windows().descendants(4242, &["conhost.exe"]);

        // 1. Windows 実機の herdr/hc 初期 pwsh.exe (CWD 同期プロンプトフックのみ) → 許可
        let real_pwsh = make_shell(
            "pwsh.exe",
            json!([
                "C:\\Users\\alice\\AppData\\Local\\Microsoft\\WindowsApps\\pwsh.exe",
                "-NoExit",
                "-Command",
                HERDR_PWSH_CWD_HOOK
            ]),
        );
        assert!(is_untouched_empty_shell(
            &win_ok,
            &real_pwsh,
            "t98",
            None,
            Some(r"C:\Users\alice\.local\state\pjp\mq\worker"),
            &[]
        ));

        // 2. powershell.exe・大文字小文字揺れ・-c・-NoLogo 付き・余分な空白も CWD フックのみなら許可
        for (exe_name, argv) in [
            (
                "powershell.exe",
                json!([
                    "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe",
                    "-NoExit",
                    "-Command",
                    HERDR_PWSH_CWD_HOOK
                ]),
            ),
            (
                "pwsh.exe",
                json!([
                    "pwsh.exe",
                    "-NoLogo",
                    "-noexit",
                    "-c",
                    format!("  {HERDR_PWSH_CWD_HOOK}  ")
                ]),
            ),
        ] {
            let term = make_shell(exe_name, argv);
            assert!(
                is_untouched_empty_shell(&win_ok, &term, "t98", None, None, &[]),
                "{exe_name}: {term}"
            );
        }

        // 3. 任意コマンド・フックへのコマンド連結・-NoExit 欠落・引数位置不正・改行混入・非 PowerShell はすべて fail-closed で保護
        for (label, exe_name, argv) in [
            (
                "任意コマンド (-NoExit -Command cargo test)",
                "pwsh.exe",
                json!(["pwsh.exe", "-NoExit", "-Command", "cargo test"]),
            ),
            (
                "フックの後ろに別コマンド連結",
                "pwsh.exe",
                json!([
                    "pwsh.exe",
                    "-NoExit",
                    "-Command",
                    format!("{HERDR_PWSH_CWD_HOOK}; cargo test")
                ]),
            ),
            (
                "フックの前に別コマンド連結",
                "pwsh.exe",
                json!([
                    "pwsh.exe",
                    "-NoExit",
                    "-Command",
                    format!("Set-Location ..; {HERDR_PWSH_CWD_HOOK}")
                ]),
            ),
            (
                "フック本文の改変",
                "pwsh.exe",
                json!([
                    "pwsh.exe",
                    "-NoExit",
                    "-Command",
                    HERDR_PWSH_CWD_HOOK.replace("$p }", "whoami; $p }")
                ]),
            ),
            (
                "-Command の後ろに余分な引数",
                "pwsh.exe",
                json!([
                    "pwsh.exe",
                    "-NoExit",
                    "-Command",
                    HERDR_PWSH_CWD_HOOK,
                    "extra"
                ]),
            ),
            (
                "-NoExit 無し",
                "pwsh.exe",
                json!(["pwsh.exe", "-Command", HERDR_PWSH_CWD_HOOK]),
            ),
            (
                "-NoExit が -Command の後ろ",
                "pwsh.exe",
                json!(["pwsh.exe", "-Command", HERDR_PWSH_CWD_HOOK, "-NoExit"]),
            ),
            (
                "改行混入",
                "pwsh.exe",
                json!([
                    "pwsh.exe",
                    "-NoExit",
                    "-Command",
                    format!("{HERDR_PWSH_CWD_HOOK}\nwhoami")
                ]),
            ),
            (
                "非 PowerShell (bash -NoExit -c)",
                "bash",
                json!(["/bin/bash", "-NoExit", "-c", HERDR_PWSH_CWD_HOOK]),
            ),
        ] {
            let term = make_shell(exe_name, argv);
            assert!(
                !is_untouched_empty_shell(&win_ok, &term, "t98", None, None, &[]),
                "{label} は保護されるべき"
            );
        }

        // 4. close_worker_space でも Windows 初期 pwsh (CWD フック付き) のみ残った space を閉じられる
        let w = crate::testutil::World::default();
        let f = w
            .fake()
            .windows()
            .env("HC_TERMINAL_ID", "t1")
            .descendants(4242, &["conhost.exe"]);
        w.with(|s| {
            s.space_folder = Some(r"C:\Users\alice\.local\state\pjp\mq\worker".to_owned());
            s.terminals.insert("t98".to_owned(), real_pwsh.clone());
        });
        let hc = Hc::new(&f);
        let res = close_worker_space(&f, &hc, Some("sp99"), None, Some("t99"), Some("t98"), false);
        assert_eq!(
            res,
            SpaceCloseResult::Closed {
                initial_shell: Some("t98".to_owned())
            }
        );
        assert!(
            f.lines("hc kill").iter().any(|l| l.contains("t98")),
            "{:?}",
            f.lines("hc kill")
        );
        assert_eq!(w.with(|s| s.spaces_closed.len()), 1);
        assert_eq!(w.with(|s| s.spaces_closed[0]["id"].clone()), json!("sp99"));
    }

    fn test_worker_record(
        name: &str,
        terminal: Option<&str>,
        space: Option<&str>,
        initial_terminal: Option<&str>,
    ) -> WorkerLeaseRecord {
        use crate::model::WorkerCli;

        WorkerLeaseRecord {
            name: name.to_owned(),
            terminal: terminal.map(ToOwned::to_owned),
            space: space.map(ToOwned::to_owned),
            initial_terminal: initial_terminal.map(ToOwned::to_owned),
            worktree: None,
            backend: Some("hc".to_owned()),
            machine: None,
            cli: Some(WorkerCli::Claude),
            account: None,
            signed_out: Vec::new(),
            spawned_at: crate::testutil::at(0),
        }
    }

    fn audit_records(store: &Store) -> Vec<Value> {
        let Some(path) = store.log_file(None) else {
            return Vec::new();
        };
        pjp_hc_child::mqbox::read_jsonl(&path, None).unwrap().0
    }

    fn setup_hc_tracked_asking(
        asking: &str,
        status: &str,
        intent_ids: &[&str],
    ) -> (crate::testutil::World, Fake, Store, RepoStore) {
        let w = crate::testutil::World::default();
        let f = w.fake().env("HC_TERMINAL_ID", "t1");
        let store = Store::open(&f).unwrap();
        let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
        let worker_dir = f.state().join("mq/worker").display().to_string();
        w.with(|s| {
            s.space_folder = Some(worker_dir.clone());
            s.terminals.insert(
                "t98".to_owned(),
                json!({
                    "address": "t98",
                    "state": "live",
                    "name": null,
                    "reported": false,
                    "turn": 0,
                    "status": null,
                    "labels": {"herdr.space": "sp99", "herdr.tab": "tb99"},
                    "foreground": {"name": "bash", "argv": ["-bash"], "cwd": worker_dir, "pid": 1000}
                }),
            );
            s.terminals.insert(
                "t99".to_owned(),
                json!({
                    "address": "t99",
                    "name": "pjp-mq-rel-demo-0001",
                    "state": "live",
                    "status": {"state": status},
                    "labels": {
                        "pjp.role": "mq-worker",
                        "pjp.mq.repo": "github.com/owner/demo-repo",
                        "herdr.space": "sp99",
                        "pjp.asking": asking
                    }
                }),
            );
        });
        repo.record_tracked_worker(TrackedWorker {
            worker: test_worker_record(
                "pjp-mq-rel-demo-0001",
                Some("t99"),
                Some("sp99"),
                Some("t98"),
            ),
            intent_ids: intent_ids.iter().map(|s| (*s).to_owned()).collect(),
            tracked_at: crate::testutil::at(10),
            lease_dropped_why: "返した".to_owned(),
        })
        .unwrap();
        (w, f, store, repo)
    }

    #[test]
    fn canceled_asking_worker_auto_clears_and_cleans_with_audit_log() {
        use crate::decide::EventDraft;
        use crate::execute::emit;
        use crate::model::ReleaseMode;
        use crate::testutil::{at, caller, record, release};

        let (w, f, store, repo) =
            setup_hc_tracked_asking("main CI 失敗のため停止", "done", &["r1"]);
        repo.append_intent(&record(
            "r1",
            0,
            caller("ABC-1", "t1"),
            release(&[12], ReleaseMode::Now, 3600),
        ))
        .unwrap();
        repo.append_intent(&record(
            "c1",
            5,
            caller("ABC-1", "t1"),
            Intent::Cancel {
                intent_ids: vec!["r1".to_owned()],
            },
        ))
        .unwrap();
        emit(
            &store,
            &repo,
            EventDraft {
                kind: EventKind::Canceled,
                pr: None,
                intent_ids: vec!["r1".to_owned()],
                targets: vec![caller("ABC-1", "t1")],
                summary: "owner/demo-repo の release の依頼を取り消した".to_owned(),
                detail: None,
                tag: None,
                url: None,
                merge_sha: None,
            },
            at(10),
        )
        .unwrap();

        let mut lines = Vec::new();
        let retry = cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(!retry);
        assert!(!w.with(|s| s.terminals.contains_key("t99")));
        assert!(!w.with(|s| s.terminals.contains_key("t98")));
        assert_eq!(w.with(|s| s.spaces_closed.len()), 1);
        assert!(repo.tracked_workers().unwrap().is_empty());
        assert!(
            lines
                .iter()
                .any(|l| l.contains("pjp.asking を解除") && l.contains("t99")),
            "{lines:?}"
        );

        // hc label t99 pjp.asking= --json が hc kill t99 より先に呼ばれている
        let hc_calls = f.lines("hc ");
        let label_pos = hc_calls
            .iter()
            .position(|l| l == "hc label t99 pjp.asking= --json")
            .unwrap_or_else(|| panic!("hc label が呼ばれていない: {hc_calls:?}"));
        let kill_pos = hc_calls
            .iter()
            .position(|l| l == "hc kill t99 --json")
            .unwrap_or_else(|| panic!("hc kill が呼ばれていない: {hc_calls:?}"));
        assert!(label_pos < kill_pos, "{hc_calls:?}");

        // clear-worker-asking 監査ログに元の問い文字列と reason=canceled が残っている
        let logs = audit_records(&store);
        let cleared = logs
            .iter()
            .find(|v| v["what"] == "clear-worker-asking")
            .unwrap_or_else(|| panic!("clear-worker-asking ログが無い: {logs:?}"));
        assert_eq!(cleared["repo"], "github.com/owner/demo-repo");
        assert_eq!(cleared["detail"]["backend"], "hc");
        assert_eq!(cleared["detail"]["terminal"], "t99");
        assert_eq!(cleared["detail"]["name"], "pjp-mq-rel-demo-0001");
        assert_eq!(cleared["detail"]["asking"], "main CI 失敗のため停止");
        assert_eq!(cleared["detail"]["reason"], "canceled");
    }

    #[test]
    fn canceled_asking_worker_respects_other_safety_guards() {
        use crate::model::{LeasePurpose, ReleaseMode};
        use crate::testutil::{at, caller, record, release};

        let cancel_r1 = |repo: &RepoStore| {
            repo.append_intent(&record(
                "r1",
                0,
                caller("ABC-1", "t1"),
                release(&[12], ReleaseMode::Now, 3600),
            ))
            .unwrap();
            repo.append_intent(&record(
                "c1",
                5,
                caller("ABC-1", "t1"),
                Intent::Cancel {
                    intent_ids: vec!["r1".to_owned()],
                },
            ))
            .unwrap();
        };

        // 1. 占有札 (ActiveLease) あり → 保護 (pjp.asking 外さない・監査ログなし)
        let (w, f, store, repo) = setup_hc_tracked_asking("判断待ち", "done", &["r1"]);
        cancel_r1(&repo);
        repo.take_lease(
            Lease {
                owner: "mq-worker:t99".to_owned(),
                purpose: LeasePurpose::Release,
                acquired_at: at(0),
                expires_at: at(900),
                reason: "作業中".to_owned(),
                intent_ids: vec!["r1".to_owned()],
                dispatch: None,
                worker: Some(test_worker_record(
                    "pjp-mq-rel-demo-0001",
                    Some("t99"),
                    Some("sp99"),
                    Some("t98"),
                )),
            },
            at(0),
        )
        .unwrap()
        .unwrap();
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(w.with(|s| s.terminals.contains_key("t99")));
        assert_eq!(
            w.with(|s| s.terminals["t99"]["labels"]["pjp.asking"].clone()),
            json!("判断待ち")
        );
        assert!(
            audit_records(&store)
                .iter()
                .all(|v| v["what"] != "clear-worker-asking")
        );

        // 2. working 中 → 一時見送り (pjp.asking は残す)。done になれば次 tick で解除＆回収
        let (w, f, store, repo) = setup_hc_tracked_asking("作業中の問い", "working", &["r1"]);
        cancel_r1(&repo);
        let mut lines = Vec::new();
        let retry = cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(retry, "working 中は次回 tick で再試行する");
        assert!(w.with(|s| s.terminals.contains_key("t99")));
        assert_eq!(
            w.with(|s| s.terminals["t99"]["labels"]["pjp.asking"].clone()),
            json!("作業中の問い")
        );
        assert!(
            audit_records(&store)
                .iter()
                .all(|v| v["what"] != "clear-worker-asking")
        );
        w.agent("t99", Some("done"));
        let retry2 = cleanup_tracked_workers(&f, &store, &repo, false, at(35), &mut lines).unwrap();
        assert!(!retry2);
        assert!(!w.with(|s| s.terminals.contains_key("t99")));
        assert!(
            audit_records(&store)
                .iter()
                .any(|v| v["what"] == "clear-worker-asking" && v["detail"]["reason"] == "canceled")
        );

        // 3. blocked → 保護 (pjp.asking 外さない)
        let (w, f, store, repo) = setup_hc_tracked_asking("確認画面待ち", "blocked", &["r1"]);
        cancel_r1(&repo);
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(w.with(|s| s.terminals.contains_key("t99")));
        assert_eq!(
            w.with(|s| s.terminals["t99"]["labels"]["pjp.asking"].clone()),
            json!("確認画面待ち")
        );
        assert!(
            audit_records(&store)
                .iter()
                .all(|v| v["what"] != "clear-worker-asking")
        );

        // 4. 生きている子端末あり (HasChildren) → 保護 (pjp.asking 外さない)
        let (w, f, store, repo) = setup_hc_tracked_asking("子ありの問い", "done", &["r1"]);
        cancel_r1(&repo);
        w.with(|s| {
            s.terminals.insert(
                "t200".to_owned(),
                json!({"address": "t200", "parent": "t99", "state": "live", "labels": {}}),
            );
        });
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(w.with(|s| s.terminals.contains_key("t99")));
        assert_eq!(
            w.with(|s| s.terminals["t99"]["labels"]["pjp.asking"].clone()),
            json!("子ありの問い")
        );
        assert!(
            audit_records(&store)
                .iter()
                .all(|v| v["what"] != "clear-worker-asking")
        );

        // 5. 手動追加タブがある space → ワーカーは回収するが、手動追加タブと初期シェル・space は保護
        let (w, f, store, repo) = setup_hc_tracked_asking("タブ保護確認", "done", &["r1"]);
        cancel_r1(&repo);
        w.with(|s| {
            s.appdoc_spaces = Some(vec![json!({
                "id": "sp99",
                "folder": s.space_folder.clone(),
                "tabs": [
                    {"id": "tb99", "root": {"children": [
                        {"type": "block", "content": {"terminal": "t98"}},
                        {"type": "block", "content": {"terminal": "t99"}}
                    ]}},
                    {"id": "tb2", "root": {"children": []}}
                ]
            })]);
        });
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(!w.with(|s| s.terminals.contains_key("t99")));
        assert!(w.with(|s| s.terminals.contains_key("t98")));
        assert!(w.with(|s| s.spaces_closed.is_empty()));

        // 6. hc label 失敗時は端末を殺さず次回再試行する
        let (w, f, store, repo) = setup_hc_tracked_asking("一時エラー確認", "done", &["r1"]);
        cancel_r1(&repo);
        w.with(|s| s.hc_label_error = Some("hc temporary error".to_owned()));
        let mut lines = Vec::new();
        let retry = cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(retry);
        assert!(w.with(|s| s.terminals.contains_key("t99")));
        assert_eq!(repo.tracked_workers().unwrap().len(), 1);
    }

    #[test]
    fn non_canceled_and_mixed_dispositions_preserve_asking_guard() {
        use crate::decide::EventDraft;
        use crate::execute::emit;
        use crate::model::ReleaseMode;
        use crate::testutil::{at, caller, record, release};

        let run_kind = |kind: EventKind| {
            let (w, f, store, repo) = setup_hc_tracked_asking("調査用の問い", "done", &["r1"]);
            repo.append_intent(&record(
                "r1",
                0,
                caller("ABC-1", "t1"),
                release(&[12], ReleaseMode::Now, 3600),
            ))
            .unwrap();
            emit(
                &store,
                &repo,
                EventDraft {
                    kind,
                    pr: None,
                    intent_ids: vec!["r1".to_owned()],
                    targets: vec![caller("ABC-1", "t1")],
                    summary: "終了".to_owned(),
                    detail: None,
                    tag: None,
                    url: None,
                    merge_sha: None,
                },
                at(10),
            )
            .unwrap();
            let mut lines = Vec::new();
            cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
            assert!(
                w.with(|s| s.terminals.contains_key("t99")),
                "{kind:?} では自動削除しない"
            );
            assert_eq!(
                w.with(|s| s.terminals["t99"]["labels"]["pjp.asking"].clone()),
                json!("調査用の問い"),
                "{kind:?} では pjp.asking を外さない"
            );
            assert!(
                audit_records(&store)
                    .iter()
                    .all(|v| v["what"] != "clear-worker-asking"),
                "{kind:?} では clear-worker-asking を書かない"
            );
        };

        // escalated / blocked (未キャンセル) および released / expired / withdrawn はすべて pjp.asking 保護維持
        for kind in [
            EventKind::Escalated,
            EventKind::Blocked,
            EventKind::Released,
            EventKind::Expired,
            EventKind::Withdrawn,
        ] {
            run_kind(kind);
        }

        // 複数依頼: 片方 canceled・片方 expired の混在 → 全依頼が canceled ではないため保護維持
        let (w, f, store, repo) = setup_hc_tracked_asking("混在の問い", "done", &["r1", "r2"]);
        for id in ["r1", "r2"] {
            repo.append_intent(&record(
                id,
                0,
                caller("ABC-1", "t1"),
                release(&[12], ReleaseMode::Train, 3600),
            ))
            .unwrap();
        }
        repo.append_intent(&record(
            "c1",
            5,
            caller("ABC-1", "t1"),
            Intent::Cancel {
                intent_ids: vec!["r1".to_owned()],
            },
        ))
        .unwrap();
        emit(
            &store,
            &repo,
            EventDraft {
                kind: EventKind::Canceled,
                pr: None,
                intent_ids: vec!["r1".to_owned()],
                targets: vec![caller("ABC-1", "t1")],
                summary: "r1 canceled".to_owned(),
                detail: None,
                tag: None,
                url: None,
                merge_sha: None,
            },
            at(10),
        )
        .unwrap();
        emit(
            &store,
            &repo,
            EventDraft {
                kind: EventKind::Expired,
                pr: None,
                intent_ids: vec!["r2".to_owned()],
                targets: vec![caller("ABC-1", "t1")],
                summary: "r2 expired".to_owned(),
                detail: None,
                tag: None,
                url: None,
                merge_sha: None,
            },
            at(10),
        )
        .unwrap();
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(w.with(|s| s.terminals.contains_key("t99")));
        assert_eq!(
            w.with(|s| s.terminals["t99"]["labels"]["pjp.asking"].clone()),
            json!("混在の問い")
        );

        // 複数依頼: 全依頼 (r1, r2) が canceled → 自動解除＆回収
        let (w, f, store, repo) = setup_hc_tracked_asking("両方キャンセル", "done", &["r1", "r2"]);
        for id in ["r1", "r2"] {
            repo.append_intent(&record(
                id,
                0,
                caller("ABC-1", "t1"),
                release(&[12], ReleaseMode::Train, 3600),
            ))
            .unwrap();
        }
        repo.append_intent(&record(
            "c1",
            5,
            caller("ABC-1", "t1"),
            Intent::Cancel {
                intent_ids: vec!["r1".to_owned(), "r2".to_owned()],
            },
        ))
        .unwrap();
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(!w.with(|s| s.terminals.contains_key("t99")));

        // mirror 合成依頼が混ざるケース → 全依頼が明示的 canceled ではないため保護維持
        let (w, f, store, repo) =
            setup_hc_tracked_asking("mirror 混在", "done", &["r1", "mirror:12:release-train"]);
        repo.append_intent(&record(
            "r1",
            0,
            caller("ABC-1", "t1"),
            release(&[12], ReleaseMode::Train, 3600),
        ))
        .unwrap();
        repo.append_intent(&record(
            "c1",
            5,
            caller("ABC-1", "t1"),
            Intent::Cancel {
                intent_ids: vec!["r1".to_owned()],
            },
        ))
        .unwrap();
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(w.with(|s| s.terminals.contains_key("t99")));
    }

    #[test]
    fn canceled_orca_asking_worker_auto_clears_and_respects_guards() {
        use crate::model::{ReleaseMode, WorkerCli};
        use crate::testutil::{at, caller, record, release};

        let setup_orca = |extra_terminal: bool, self_wt: bool| {
            let w = crate::testutil::World::default();
            let mut f = w.fake();
            if self_wt {
                f = f.env("ORCA_WORKTREE_ID", "repo-1::/w/rel1");
            }
            let store = Store::open(&f).unwrap();
            let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
            w.with(|s| {
                s.orca_worktrees_list.push(json!({
                    "id": "repo-1::/w/rel1",
                    "repoId": "repo-1",
                    "name": "pjp-mq-rel-demo-0001",
                    "path": "/w/rel1",
                    "isMainWorktree": false,
                    "comment": "答え待ち: main CI 失敗"
                }));
                let mut terms = vec![json!({"handle": "term_rel"})];
                if extra_terminal {
                    terms.push(json!({"handle": "term_user"}));
                }
                s.orca_worktree_terminals
                    .insert("repo-1::/w/rel1".to_owned(), terms);
            });
            repo.record_tracked_worker(TrackedWorker {
                worker: WorkerLeaseRecord {
                    name: "pjp-mq-rel-demo-0001".to_owned(),
                    terminal: Some("term_rel".to_owned()),
                    space: None,
                    initial_terminal: None,
                    worktree: Some("repo-1::/w/rel1".to_owned()),
                    backend: Some("orca".to_owned()),
                    machine: None,
                    cli: Some(WorkerCli::Claude),
                    account: None,
                    signed_out: Vec::new(),
                    spawned_at: at(0),
                },
                intent_ids: vec!["r1".to_owned()],
                tracked_at: at(10),
                lease_dropped_why: "返した".to_owned(),
            })
            .unwrap();
            repo.append_intent(&record(
                "r1",
                0,
                caller("ABC-1", "t1"),
                release(&[12], ReleaseMode::Now, 3600),
            ))
            .unwrap();
            repo.append_intent(&record(
                "c1",
                5,
                caller("ABC-1", "t1"),
                Intent::Cancel {
                    intent_ids: vec!["r1".to_owned()],
                },
            ))
            .unwrap();
            (w, f, store, repo)
        };

        // 1. SelfWorktree は保護し、comment も消さない
        let (w, f, store, repo) = setup_orca(false, true);
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(w.with(|s| s.orca_worktrees_removed.is_empty()));
        assert!(w.with(|s| s.orca_worktrees_set.is_empty()));

        // 2. OtherTerminals は保護し、comment も消さない
        let (w, f, store, repo) = setup_orca(true, false);
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert!(w.with(|s| s.orca_worktrees_removed.is_empty()));
        assert!(w.with(|s| s.orca_worktrees_set.is_empty()));

        // 3. 安全ガードをすべて通過すれば、監査ログ記録 + comment 解除 + worktree rm を実行
        let (w, f, store, repo) = setup_orca(false, false);
        let mut lines = Vec::new();
        cleanup_tracked_workers(&f, &store, &repo, false, at(20), &mut lines).unwrap();
        assert_eq!(w.with(|s| s.orca_worktrees_set.len()), 1);
        assert_eq!(w.with(|s| s.orca_worktrees_removed.len()), 1);
        assert!(repo.tracked_workers().unwrap().is_empty());
        let logs = audit_records(&store);
        let cleared = logs
            .iter()
            .find(|v| v["what"] == "clear-worker-asking")
            .unwrap_or_else(|| panic!("clear-worker-asking ログが無い: {logs:?}"));
        assert_eq!(cleared["detail"]["backend"], "orca");
        assert_eq!(cleared["detail"]["worktree"], "repo-1::/w/rel1");
        assert_eq!(cleared["detail"]["asking"], "main CI 失敗");
        assert_eq!(cleared["detail"]["reason"], "canceled");

        // 4. prune --include-asking でも Orca の答え待ち付き worktree を監査ログ付きで回収できる (--dry-run 含む)
        let (w, f, store, _repo) = setup_orca(false, false);
        let dry = prune(
            &f,
            &store,
            &PruneOptions {
                repo: Some(RepoKey::parse("owner/demo-repo").unwrap()),
                terminal: None,
                dry_run: true,
                include_asking: true,
            },
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(dry.cleaned.len(), 1);
        assert_eq!(
            dry.cleaned[0].cleared_asking.as_deref(),
            Some("main CI 失敗")
        );
        assert!(w.with(|s| s.orca_worktrees_set.is_empty() && s.orca_worktrees_removed.is_empty()));

        let real = prune(
            &f,
            &store,
            &PruneOptions {
                repo: Some(RepoKey::parse("owner/demo-repo").unwrap()),
                terminal: None,
                dry_run: false,
                include_asking: true,
            },
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(real.cleaned.len(), 1);
        assert_eq!(w.with(|s| s.orca_worktrees_set.len()), 1);
        assert_eq!(w.with(|s| s.orca_worktrees_removed.len()), 1);
        assert!(audit_records(&store).iter().any(|v| {
            v["what"] == "clear-worker-asking"
                && v["detail"]["backend"] == "orca"
                && v["detail"]["reason"] == "prune-include-asking"
        }));
    }
}
