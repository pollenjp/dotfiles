//! `check`・`apply --dry-run` の 1 回の実行中で共有する読み取りキャッシュと、並列実行時の `winget` 同時実行制御。
//!
//! 書き込みを伴う `Mode::Apply` では接続しない (書き込みで状態が変わるため)。
//! Step 2 (2 フェーズ `apply`) でも Phase 1 (並列 Check) だけにこのキャッシュを使い、Phase 2 (Apply) は素の `Sys` へ切り替えることで
//! 状態の陳腐化を防ぐ。
//!
//! スレッド安全かつ同一キーへの同時ミス (thundering herd) を抑えるため、単一値は `OnceLock`、キー付き値は
//! `Mutex<HashMap<K, Arc<OnceLock<V>>>>` (マップのロックを即座に外してから `OnceLock::get_or_init`) を使う。追加 crate なし・`unsafe` なし。

use crate::process::{CommandSpec, RunResult, Stream, Sys, strip_ansi};
use crate::steps::WingetNeeds;
use crate::steps::user_path::UserPath;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

/// `.ps1` の `-Check` へ `winget` 一括キャッシュ JSON のパスを渡す環境変数名。
pub const WINGET_CACHE_ENV: &str = "DOTFILES_WINGET_CACHE_FILE";

/// `winget` を直接叩くステップ (`winget show --versions` 等) の同時実行上限。
pub const WINGET_MAX_CONCURRENCY: usize = 3;

/// `winget list` で該当パッケージが 0 件のときの終了コード (`0x8A150014` = `APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND`)。
pub const WINGET_NO_APP_FOUND: i32 = -1978335212;

/// ユーザー環境変数を全件一括で読む PowerShell スクリプト (PS 5.1 / 7 両対応・ASCII のみ)。
const READ_ALL_USER_ENV_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; try { $m = @{}; $e = [Environment]::GetEnvironmentVariables('User'); foreach ($k in $e.Keys) { $m[[string]$k] = [string]$e[$k] }; Write-Output ('json=' + ($m | ConvertTo-Json -Compress)) } catch { Write-Output ('error: ' + $_.Exception.Message); exit 1 }";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// キーごとに初回 1 回だけ計算して共有するスレッドセーフなキャッシュ。
struct KeyedOnce<K, V> {
    map: Mutex<HashMap<K, Arc<OnceLock<V>>>>,
}

impl<K: Eq + Hash, V: Clone> KeyedOnce<K, V> {
    fn new() -> Self {
        KeyedOnce {
            map: Mutex::new(HashMap::new()),
        }
    }

    fn get_or_init(&self, key: K, init: impl FnOnce() -> V) -> V {
        let cell = {
            let mut guard = self.map.lock().unwrap_or_else(|e| e.into_inner());
            Arc::clone(
                guard
                    .entry(key)
                    .or_insert_with(|| Arc::new(OnceLock::new())),
            )
        };
        cell.get_or_init(init).clone()
    }
}

/// `Condvar` + `Mutex` による計数セマフォ (`winget` 同時実行制御用)。
pub struct Semaphore {
    permits: Mutex<usize>,
    cv: Condvar,
}

pub struct SemaphoreGuard<'a> {
    sem: &'a Semaphore,
}

impl Semaphore {
    pub fn new(permits: usize) -> Self {
        Semaphore {
            permits: Mutex::new(permits.max(1)),
            cv: Condvar::new(),
        }
    }

    pub fn acquire(&self) -> SemaphoreGuard<'_> {
        let mut count = self.permits.lock().unwrap_or_else(|e| e.into_inner());
        while *count == 0 {
            count = self.cv.wait(count).unwrap_or_else(|e| e.into_inner());
        }
        *count -= 1;
        SemaphoreGuard { sem: self }
    }
}

impl Drop for SemaphoreGuard<'_> {
    fn drop(&mut self) {
        let mut count = self.sem.permits.lock().unwrap_or_else(|e| e.into_inner());
        *count += 1;
        self.sem.cv.notify_one();
    }
}

/// 実行終了時 (Drop) に一時 JSON ファイルを確実に削除する RAII ラッパー。
#[derive(Debug)]
struct WingetCacheFile(PathBuf);

impl Drop for WingetCacheFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `winget` 一括キャッシュの取得結果。
#[derive(Debug, Default)]
struct WingetCacheState {
    _file: Option<WingetCacheFile>,
    path: Option<PathBuf>,
    has_winget_list: bool,
    has_msstore_list: bool,
}

/// `check` / `apply --dry-run` 1 回分の共有キャッシュ。
pub struct RunCache {
    winget_needs: WingetNeeds,
    which: KeyedOnce<String, Option<PathBuf>>,
    user_path: OnceLock<Result<UserPath, String>>,
    /// 小文字化したユーザー環境変数名 → 値
    user_env_all: OnceLock<Result<HashMap<String, String>, String>>,
    /// `which("pwsh")` と `$PROFILE` 問い合わせの生の `RunResult`
    pwsh_profile: OnceLock<Option<RunResult>>,
    ask_reason_probe: KeyedOnce<PathBuf, Result<(), String>>,
    tool_version: KeyedOnce<PathBuf, RunResult>,
    tool_skill: KeyedOnce<PathBuf, (RunResult, Vec<String>)>,
    /// `gh auth token --hostname github.com` の成否 (`bool` のみ。token 文字列は一切保持しない)
    gh_auth_ok: KeyedOnce<PathBuf, bool>,
    git_rev_parse: KeyedOnce<(PathBuf, String), RunResult>,
    /// `git --no-optional-locks -C <repo> status --porcelain -z --untracked-files=normal` の結果
    git_status_paths: KeyedOnce<PathBuf, Result<Vec<String>, String>>,
    /// `deploy::autocrlf_outcome`: `(is_work_tree, autocrlf_is_true)`
    git_autocrlf: KeyedOnce<PathBuf, bool>,
    winget_cache: OnceLock<WingetCacheState>,
    winget_sem: Semaphore,
}

impl RunCache {
    pub fn new(winget_needs: WingetNeeds, winget_concurrency: usize) -> Self {
        RunCache {
            winget_needs,
            which: KeyedOnce::new(),
            user_path: OnceLock::new(),
            user_env_all: OnceLock::new(),
            pwsh_profile: OnceLock::new(),
            ask_reason_probe: KeyedOnce::new(),
            tool_version: KeyedOnce::new(),
            tool_skill: KeyedOnce::new(),
            gh_auth_ok: KeyedOnce::new(),
            git_rev_parse: KeyedOnce::new(),
            git_status_paths: KeyedOnce::new(),
            git_autocrlf: KeyedOnce::new(),
            winget_cache: OnceLock::new(),
            winget_sem: Semaphore::new(winget_concurrency),
        }
    }

    pub fn which(&self, inner: &dyn Sys, name: &str) -> Option<PathBuf> {
        self.which
            .get_or_init(name.to_string(), || inner.which(name))
    }

    pub fn user_path(
        &self,
        init: impl FnOnce() -> Result<UserPath, String>,
    ) -> Result<UserPath, String> {
        self.user_path.get_or_init(init).clone()
    }

    /// ユーザー環境変数を全件一括取得キャッシュから引く (大文字小文字を区別しない)。
    pub fn user_env(
        &self,
        sys: &dyn Sys,
        shell: &Path,
        name: &str,
    ) -> Result<Option<String>, String> {
        let map = self
            .user_env_all
            .get_or_init(|| read_all_user_env(sys, shell));
        match map {
            Ok(m) => Ok(m.get(&name.to_ascii_lowercase()).cloned()),
            Err(e) => Err(format!("ユーザー環境変数 {name} を読めない ({e})")),
        }
    }

    pub fn pwsh_profile(&self, init: impl FnOnce() -> Option<RunResult>) -> Option<RunResult> {
        self.pwsh_profile.get_or_init(init).clone()
    }

    pub fn ask_reason_probe(
        &self,
        exe: &Path,
        init: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        self.ask_reason_probe.get_or_init(exe.to_path_buf(), init)
    }

    pub fn tool_version(&self, exe: &Path, init: impl FnOnce() -> RunResult) -> RunResult {
        self.tool_version.get_or_init(exe.to_path_buf(), init)
    }

    pub fn tool_skill(
        &self,
        exe: &Path,
        init: impl FnOnce() -> (RunResult, Vec<String>),
    ) -> (RunResult, Vec<String>) {
        self.tool_skill.get_or_init(exe.to_path_buf(), init)
    }

    /// `gh auth token --hostname github.com` の成否 (`bool` のみ) をキャッシュする。
    pub fn gh_auth_ok(&self, sys: &dyn Sys, gh: &Path) -> bool {
        self.gh_auth_ok.get_or_init(gh.to_path_buf(), || {
            let spec = CommandSpec::new(gh)
                .arg("auth")
                .arg("token")
                .arg("--hostname")
                .arg("github.com")
                .stderr_only()
                .timeout(Duration::from_secs(30));
            sys.run(&spec, &mut |_| {}).code() == Some(0)
        })
    }

    pub fn git_rev_parse(
        &self,
        repo: &Path,
        rev: &str,
        init: impl FnOnce() -> RunResult,
    ) -> RunResult {
        self.git_rev_parse
            .get_or_init((repo.to_path_buf(), rev.to_string()), init)
    }

    /// `repo` の `ws_rel` 配下に未 commit の変更があるかを、1 回の `git status --porcelain -z` のキャッシュから判定する。
    pub fn git_status_dirty(
        &self,
        sys: &dyn Sys,
        git: &Path,
        repo: &Path,
        ws_rel: &str,
    ) -> Result<bool, String> {
        let paths = self
            .git_status_paths
            .get_or_init(repo.to_path_buf(), || read_git_status_paths(sys, git, repo));
        match paths {
            Ok(all) => Ok(any_path_matches_prefix(&all, ws_rel)),
            Err(e) => Err(format!(
                "{ws_rel} に commit していない変更があるかを確かめられない ({e})"
            )),
        }
    }

    pub fn git_autocrlf(&self, repo: &Path, init: impl FnOnce() -> bool) -> bool {
        self.git_autocrlf.get_or_init(repo.to_path_buf(), init)
    }

    /// `winget` 一括キャッシュを準備 (既に準備済みなら即座に返却) する。
    pub fn ensure_winget_cache(&self, sys: &dyn Sys) {
        let _ = self
            .winget_cache
            .get_or_init(|| build_winget_cache(sys, self.winget_needs));
    }

    /// 作成済みの `winget` 一括キャッシュ JSON ファイルのパス (キャッシュ不要・取得失敗時は `None`)。
    pub fn winget_cache_path(&self, sys: &dyn Sys) -> Option<&Path> {
        let state = self
            .winget_cache
            .get_or_init(|| build_winget_cache(sys, self.winget_needs));
        state.path.as_deref()
    }

    /// 指定の `WingetNeeds` を持つステップが `winget` 専用セマフォを取る必要があるか。
    pub fn needs_winget_semaphore(&self, sys: &dyn Sys, step_needs: WingetNeeds) -> bool {
        if step_needs.direct_winget {
            return true;
        }
        if !step_needs.any_cache() {
            return false;
        }
        let state = self
            .winget_cache
            .get_or_init(|| build_winget_cache(sys, self.winget_needs));
        (step_needs.list_winget && !state.has_winget_list)
            || (step_needs.list_msstore && !state.has_msstore_list)
    }

    pub fn acquire_winget_permit(&self) -> SemaphoreGuard<'_> {
        self.winget_sem.acquire()
    }
}

/// `Sys + Sync` を `RunCache` 付きで包むラッパー (並列実行用)。
pub struct SyncCachedSys<'a> {
    inner: &'a (dyn Sys + Sync),
    cache: &'a RunCache,
}

impl<'a> SyncCachedSys<'a> {
    pub fn new(inner: &'a (dyn Sys + Sync), cache: &'a RunCache) -> Self {
        SyncCachedSys { inner, cache }
    }
}

impl Sys for SyncCachedSys<'_> {
    fn run(&self, spec: &CommandSpec, on_line: &mut dyn FnMut(&str)) -> RunResult {
        self.inner.run(spec, on_line)
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        self.cache.which(self.inner, name)
    }

    fn env(&self, name: &str) -> Option<String> {
        self.inner.env(name)
    }

    fn current_exe(&self) -> Option<PathBuf> {
        self.inner.current_exe()
    }

    fn sleep(&self, d: Duration) {
        self.inner.sleep(d);
    }

    fn is_terminal(&self, stream: Stream) -> bool {
        self.inner.is_terminal(stream)
    }

    fn as_sync(&self) -> Option<&(dyn Sys + Sync)> {
        Some(self)
    }

    fn cache(&self) -> Option<&RunCache> {
        Some(self.cache)
    }
}

/// `user_env` 全件取得 (1 回の PowerShell 起動で全 User 環境変数を小文字キーのマップに読む)。
fn read_all_user_env(sys: &dyn Sys, shell: &Path) -> Result<HashMap<String, String>, String> {
    let spec = CommandSpec::new(shell)
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-Command")
        .arg(READ_ALL_USER_ENV_SCRIPT)
        .timeout(Duration::from_secs(60));
    let r = sys.run(&spec, &mut |_| {});
    if r.code() != Some(0) {
        return Err(format!("{:?}: {}", r.exit, r.output.join(" / ")));
    }
    let Some(json_str) = r.output.iter().find_map(|l| l.strip_prefix("json=")) else {
        return Err(format!("json= の行が無い: {}", r.output.join(" / ")));
    };
    let value: Value =
        serde_json::from_str(json_str).map_err(|e| format!("JSON を読めない ({e}): {json_str}"))?;
    let Some(obj) = value.as_object() else {
        return Err(format!("JSON が object でない: {json_str}"));
    };
    let mut map = HashMap::with_capacity(obj.len());
    for (k, v) in obj {
        if let Some(s) = v.as_str() {
            map.insert(k.to_ascii_lowercase(), s.to_string());
        }
    }
    Ok(map)
}

/// `git status --porcelain -z --untracked-files=normal` の結果から変更・未追跡パス一覧を取り出す。
fn read_git_status_paths(sys: &dyn Sys, git: &Path, repo: &Path) -> Result<Vec<String>, String> {
    let r = sys.run(
        &CommandSpec::new(git)
            .arg("--no-optional-locks")
            .arg("-C")
            .arg(repo.as_os_str())
            .arg("status")
            .arg("--porcelain")
            .arg("-z")
            .arg("--untracked-files=normal")
            .timeout(Duration::from_secs(30)),
        &mut |_| {},
    );
    if r.code() != Some(0) {
        return Err(format!(
            "git status。{:?}: {}",
            r.exit,
            r.output.join(" / ")
        ));
    }
    Ok(parse_porcelain_z(&r.output))
}

/// `git status --porcelain -z` の出力行から対象パス (`/` 区切り・末尾 `/` なし) を抽出する。
pub(crate) fn parse_porcelain_z(lines: &[String]) -> Vec<String> {
    let joined = lines.join("\n");
    let mut paths = Vec::new();
    let mut parts = joined.split('\0').peekable();
    while let Some(entry) = parts.next() {
        if entry.len() < 4 {
            continue;
        }
        let bytes = entry.as_bytes();
        let x = bytes[0];
        let path = &entry[3..];
        if !path.is_empty() {
            paths.push(normalize_rel_path(path));
        }
        if matches!(x, b'R' | b'C')
            && let Some(orig) = parts.next()
            && !orig.is_empty()
        {
            paths.push(normalize_rel_path(orig));
        }
    }
    paths
}

fn normalize_rel_path(p: &str) -> String {
    p.replace('\\', "/").trim_end_matches('/').to_string()
}

pub(crate) fn any_path_matches_prefix(paths: &[String], ws_rel: &str) -> bool {
    let want = normalize_rel_path(ws_rel);
    if want.is_empty() {
        return !paths.is_empty();
    }
    let want_prefix = format!("{want}/");
    paths
        .iter()
        .any(|p| p == &want || p.starts_with(&want_prefix) || want.starts_with(&format!("{p}/")))
}

/// `winget` 出力から ANSI エスケープ・スピナー行・進捗バー行を取り除く (`Invoke-Winget` と同じフィルタ)。
pub(crate) fn clean_winget_lines(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|l| strip_ansi(l))
        .filter(|l| {
            let trimmed = l.trim();
            if trimmed.is_empty() || matches!(trimmed, "-" | "\\" | "|" | "/") {
                return false;
            }
            !l.contains('\u{2588}') && !l.contains('\u{2592}')
        })
        .collect()
}

/// `winget list --source <src>` の出力をパースし、`(tokens, truncated)` を返す。
/// 終了コードが `0` で区切り線 (`----------` 以上) がある、または `WINGET_NO_APP_FOUND` (0 件) のときだけ `Some`。
pub(crate) fn parse_winget_list(r: &RunResult) -> Option<(Vec<String>, bool)> {
    match r.code() {
        Some(WINGET_NO_APP_FOUND) => Some((Vec::new(), false)),
        Some(0) => {
            let cleaned = clean_winget_lines(&r.output);
            let sep = cleaned
                .iter()
                .position(|l| l.len() >= 10 && l.bytes().all(|b| b == b'-'))?;
            let rows = &cleaned[sep + 1..];
            let mut tokens = BTreeSet::new();
            let mut truncated = false;
            for line in rows {
                if line.contains('\u{2026}') {
                    truncated = true;
                }
                for tok in line.split_whitespace() {
                    if !tok.is_empty() {
                        tokens.insert(tok.to_string());
                    }
                }
            }
            Some((tokens.into_iter().collect(), truncated))
        }
        _ => None,
    }
}

/// `winget` 一括キャッシュを構築して一時 JSON ファイルへ書き出す。
fn build_winget_cache(sys: &dyn Sys, needs: WingetNeeds) -> WingetCacheState {
    if !needs.any_cache() {
        return WingetCacheState::default();
    }
    let Some(winget) = sys.which("winget") else {
        return WingetCacheState::default();
    };
    let mut root = Map::new();
    root.insert("version".to_string(), Value::from(1));
    let mut populated = false;
    let mut list_map = Map::new();
    let mut has_winget_list = false;
    let mut has_msstore_list = false;

    // 1. `winget list --source winget` を最初に 1 回走らせ、ローカルのソース索引更新を 1 回に集約する
    if needs.list_winget {
        let r = run_winget(
            sys,
            &winget,
            &[
                "list",
                "--source",
                "winget",
                "--accept-source-agreements",
                "--disable-interactivity",
            ],
            120,
        );
        if let Some((tokens, truncated)) = parse_winget_list(&r) {
            list_map.insert("winget".to_string(), list_entry_json(tokens, truncated));
            has_winget_list = true;
            populated = true;
        }
    }

    // 2. 残りの一括取得 (`--version`・`pin list`・`list --source msstore`)
    if needs.version {
        let r = run_winget(sys, &winget, &["--version"], 30);
        if r.code() == Some(0) {
            let cleaned = clean_winget_lines(&r.output);
            if !cleaned.is_empty() {
                let mut cv = Map::new();
                cv.insert("exitCode".to_string(), Value::from(0));
                cv.insert(
                    "lines".to_string(),
                    Value::Array(cleaned.into_iter().map(Value::String).collect()),
                );
                root.insert("clientVersion".to_string(), Value::Object(cv));
                populated = true;
            }
        }
    }

    if needs.pins {
        let r = run_winget(
            sys,
            &winget,
            &[
                "pin",
                "list",
                "--accept-source-agreements",
                "--disable-interactivity",
            ],
            60,
        );
        if r.code() == Some(0) {
            let cleaned = clean_winget_lines(&r.output);
            if !cleaned.iter().any(|l| l.contains('\u{2026}')) {
                let mut pins = Map::new();
                pins.insert("exitCode".to_string(), Value::from(0));
                pins.insert(
                    "lines".to_string(),
                    Value::Array(cleaned.into_iter().map(Value::String).collect()),
                );
                root.insert("pins".to_string(), Value::Object(pins));
                populated = true;
            }
        }
    }

    if needs.list_msstore {
        let r = run_winget(
            sys,
            &winget,
            &[
                "list",
                "--source",
                "msstore",
                "--accept-source-agreements",
                "--disable-interactivity",
            ],
            120,
        );
        if let Some((tokens, truncated)) = parse_winget_list(&r) {
            list_map.insert("msstore".to_string(), list_entry_json(tokens, truncated));
            has_msstore_list = true;
            populated = true;
        }
    }

    if !list_map.is_empty() {
        root.insert("list".to_string(), Value::Object(list_map));
    }

    if !populated {
        return WingetCacheState::default();
    }

    let Ok(json) = serde_json::to_string(&Value::Object(root)) else {
        return WingetCacheState::default();
    };
    let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "dotfiles-win-winget-cache-{}-{n}.json",
        std::process::id()
    ));
    if std::fs::write(&path, json.as_bytes()).is_err() {
        return WingetCacheState::default();
    }
    WingetCacheState {
        path: Some(path.clone()),
        _file: Some(WingetCacheFile(path)),
        has_winget_list,
        has_msstore_list,
    }
}

fn list_entry_json(tokens: Vec<String>, truncated: bool) -> Value {
    let mut m = Map::new();
    m.insert(
        "tokens".to_string(),
        Value::Array(tokens.into_iter().map(Value::String).collect()),
    );
    m.insert("truncated".to_string(), Value::from(truncated));
    Value::Object(m)
}

fn run_winget(sys: &dyn Sys, winget: &Path, args: &[&str], timeout_secs: u64) -> RunResult {
    let mut spec = CommandSpec::new(winget).timeout(Duration::from_secs(timeout_secs));
    for a in args {
        spec = spec.arg(*a);
    }
    sys.run(&spec, &mut |_| {})
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `KeyedOnce` は同時呼び出しでも同一キーを 1 回だけ計算する
    //! - `Semaphore` は上限を超える同時実行を防ぐ
    //! - `parse_winget_list` は通常・0 件 (`0x8A150014`)・`…` 切り詰め・エラー終了を正しく分類する
    //! - `WingetCacheFile` は `RunCache` の Drop で確実に一時 JSON ファイルを削除する
    //! - `parse_porcelain_z` / `any_path_matches_prefix` は通常変更・リネーム・ディレクトリ境界を正しく判定する

    use super::*;
    use crate::process::Exit;
    use std::sync::atomic::AtomicUsize;

    struct DummySyncSys {
        calls: Mutex<Vec<Vec<String>>>,
        responder: Box<dyn Fn(&CommandSpec) -> RunResult + Send + Sync>,
        programs: HashMap<String, PathBuf>,
    }

    impl DummySyncSys {
        fn new(responder: impl Fn(&CommandSpec) -> RunResult + Send + Sync + 'static) -> Self {
            DummySyncSys {
                calls: Mutex::new(Vec::new()),
                responder: Box::new(responder),
                programs: HashMap::new(),
            }
        }

        fn with_program(mut self, name: &str, path: &str) -> Self {
            self.programs.insert(name.to_string(), PathBuf::from(path));
            self
        }
    }

    impl Sys for DummySyncSys {
        fn run(&self, spec: &CommandSpec, _on_line: &mut dyn FnMut(&str)) -> RunResult {
            self.calls.lock().unwrap().push(spec.args_lossy());
            (self.responder)(spec)
        }

        fn which(&self, name: &str) -> Option<PathBuf> {
            self.programs.get(name).cloned()
        }

        fn env(&self, _name: &str) -> Option<String> {
            None
        }

        fn as_sync(&self) -> Option<&(dyn Sys + Sync)> {
            Some(self)
        }
    }

    #[test]
    fn keyed_once_computes_each_key_once_under_concurrency() {
        let cache: KeyedOnce<String, usize> = KeyedOnce::new();
        let count = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    let v = cache.get_or_init("same".to_string(), || {
                        std::thread::sleep(Duration::from_millis(20));
                        count.fetch_add(1, Ordering::SeqCst) + 1
                    });
                    assert_eq!(v, 1);
                });
            }
        });
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn semaphore_bounds_concurrency() {
        let sem = Semaphore::new(2);
        let active = AtomicUsize::new(0);
        let max_seen = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    let _g = sem.acquire();
                    let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                    max_seen.fetch_max(cur, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(15));
                    active.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        assert!(max_seen.load(Ordering::SeqCst) <= 2);
        assert_eq!(active.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn parse_winget_list_handles_normal_empty_truncated_and_error() {
        let ok = RunResult {
            exit: Exit::Code(0),
            output: vec![
                "   -".into(),
                "  ███ 100%".into(),
                "名前 ID バージョン".into(),
                "--------------------------------".into(),
                "7-Zip 7zip.7zip 26.06".into(),
                "LINE XPFCC4CD725961 26.3".into(),
            ],
        };
        let (tokens, truncated) = parse_winget_list(&ok).unwrap();
        assert!(!truncated);
        assert!(tokens.contains(&"7zip.7zip".to_string()));
        assert!(tokens.contains(&"XPFCC4CD725961".to_string()));

        let empty = RunResult {
            exit: Exit::Code(WINGET_NO_APP_FOUND),
            output: vec!["見つかりません".into()],
        };
        assert_eq!(parse_winget_list(&empty), Some((Vec::new(), false)));

        let trunc = RunResult {
            exit: Exit::Code(0),
            output: vec![
                "--------------------".into(),
                "LongApp VeryLong.Id… 1.0".into(),
            ],
        };
        assert!(parse_winget_list(&trunc).unwrap().1);

        let err = RunResult {
            exit: Exit::Code(1),
            output: vec!["failed".into()],
        };
        assert_eq!(parse_winget_list(&err), None);
    }

    #[test]
    fn winget_cache_file_is_created_and_removed_on_drop() {
        let sys = DummySyncSys::new(|spec| match spec.args_lossy().as_slice() {
            [a] if a == "--version" => RunResult {
                exit: Exit::Code(0),
                output: vec!["v1.30.320".into()],
            },
            [a, b, ..] if a == "pin" && b == "list" => RunResult {
                exit: Exit::Code(0),
                output: vec![
                    "名前 ID".into(),
                    "--------------------".into(),
                    "ntn Notion.ntn 0.23.36".into(),
                ],
            },
            [a, b, c, ..] if a == "list" && b == "--source" && c == "winget" => RunResult {
                exit: Exit::Code(0),
                output: vec![
                    "名前 ID".into(),
                    "--------------------".into(),
                    "7-Zip 7zip.7zip 26.06".into(),
                ],
            },
            other => panic!("unexpected winget call: {other:?}"),
        })
        .with_program("winget", "winget.exe");

        let needs = WingetNeeds {
            version: true,
            pins: true,
            list_winget: true,
            list_msstore: false,
            direct_winget: false,
        };
        let path = {
            let cache = RunCache::new(needs, 2);
            let p = cache.winget_cache_path(&sys).unwrap().to_path_buf();
            assert!(p.is_file());
            let body: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            assert_eq!(body["version"], 1);
            assert_eq!(body["clientVersion"]["lines"][0], "v1.30.320");
            assert_eq!(body["pins"]["exitCode"], 0);
            assert_eq!(body["list"]["winget"]["truncated"], false);
            assert!(body["list"].get("msstore").is_none());
            p
        };
        assert!(
            !path.exists(),
            "Drop 後に一時ファイルが残っている: {path:?}"
        );
        assert_eq!(sys.calls.lock().unwrap().len(), 3);
    }

    #[test]
    fn porcelain_z_matches_workspace_prefix() {
        let lines = vec![" M nix/pkgs/pjp-tools/src/main.rs\0R  nix/pkgs/agent-selector/new.rs\0nix/pkgs/other/old.rs\0?? nix/pkgs/pjp-ghq-pull/extra/\0".to_string()];
        let paths = parse_porcelain_z(&lines);
        assert!(any_path_matches_prefix(&paths, "nix/pkgs/pjp-tools"));
        assert!(any_path_matches_prefix(&paths, "nix/pkgs/agent-selector"));
        assert!(any_path_matches_prefix(&paths, "nix/pkgs/other"));
        assert!(any_path_matches_prefix(&paths, "nix/pkgs/pjp-ghq-pull"));
        assert!(!any_path_matches_prefix(&paths, "nix/pkgs/pjp"));
        assert!(!any_path_matches_prefix(&paths, "win/runner"));
    }

    /// Rust (`cache.rs`) が書く `DOTFILES_WINGET_CACHE_FILE` 環境変数名と JSON 欄が、
    /// PowerShell (`Install-OpenSSH.ps1`・`Install-Bootstrap.ps1`・`Install-WinGet.ps1`) が読む字と一致する
    #[test]
    fn winget_cache_contract_matches_powershell_scripts() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("dotfiles root");
        let openssh =
            std::fs::read_to_string(repo.join("win/openssh/Install-OpenSSH.ps1")).unwrap();
        let openssh_code = crate::testutil::ps1_code(&openssh);
        for key in [
            WINGET_CACHE_ENV,
            "clientVersion",
            "pins",
            "list",
            "tokens",
            "truncated",
            "-1978335212",
        ] {
            assert!(
                openssh_code.contains(key),
                "Install-OpenSSH.ps1 に {key} が無い"
            );
        }
        let bootstrap =
            std::fs::read_to_string(repo.join("win/bootstrap/Install-Bootstrap.ps1")).unwrap();
        let bootstrap_code = crate::testutil::ps1_code(&bootstrap);
        for key in [WINGET_CACHE_ENV, "pins"] {
            assert!(
                bootstrap_code.contains(key),
                "Install-Bootstrap.ps1 に {key} が無い"
            );
        }
        let winget = std::fs::read_to_string(repo.join("win/winget/Install-WinGet.ps1")).unwrap();
        let winget_code = crate::testutil::ps1_code(&winget);
        for key in [WINGET_CACHE_ENV, "clientVersion"] {
            assert!(
                winget_code.contains(key),
                "Install-WinGet.ps1 に {key} が無い"
            );
        }
    }
}
