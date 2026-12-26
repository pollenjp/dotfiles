//! `check`・`apply --dry-run` の 1 回の実行中で共有する読み取りキャッシュと、並列実行時の `winget` 同時実行制御。
//!
//! 書き込みを伴う `Mode::Apply` では接続しない (書き込みで状態が変わるため)。
//! Step 2 (2 フェーズ `apply`) でも Phase 1 (並列 Check) だけにこのキャッシュを使い、Phase 2 (Apply) は素の `Sys` へ切り替えることで
//! 状態の陳腐化を防ぐ。
//!
//! スレッド安全かつ同一キーへの同時ミス (thundering herd) を抑えるため、単一値は `OnceLock`、キー付き値は
//! `Mutex<HashMap<K, Arc<OnceLock<V>>>>` (マップのロックを即座に外してから `OnceLock::get_or_init`) を使う。追加 crate なし・`unsafe` なし。
//!
//! 返らずに止まる次の 3 つの形は、release の build でも止まらずに panic にする (runner の不具合として落とす。`--jobs 1` なら共有キャッシュも
//! 許しも使わない):
//!
//! - 共有キャッシュの値を初期化している間に、その中から (遠回りでも) 同じ値を引く (std の `OnceLock` は止まる)
//! - winget の同時実行の許しを持っている間に、また許しを取る (許しが尽きると止まる)
//! - 共有キャッシュの値を初期化している間に、winget の許しを取る。取る順は **許しが先、値の初期化が後** と決める (許しを持ったまま値を
//!   引く・初期化するのはよい)。逆の順を許すと、許しを持って初期化を待つ thread と、初期化しながら許しを待つ thread が輪になり、許しが
//!   尽きると止まる

use crate::process::{CommandSpec, RunResult, Stream, Sys, strip_ansi};
use crate::steps::WingetNeeds;
use crate::steps::user_path::UserPath;
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Debug;
use std::hash::Hash;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

/// 守りが panic するときの文の頭 (利用者に、runner の側の誤りだと分かるように)
const RUNNER_BUG: &str = "runner の不具合 (直す PR が要る)";

/// 守りが panic するときの文の尾 (守りは並列の経路だけにあるので、直るまでは直列で流せる)
const SERIAL_HINT: &str = "--jobs 1 を付けて流し直すと、共有キャッシュと並列を使わずに流せる";

/// この thread が持っているものの種類 (`HELD`)
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holding {
    /// 共有キャッシュの値 (`OnceLock`) を初期化している
    Init,
    /// winget の同時実行の許し (`Semaphore`) を持っている
    Permit,
}

thread_local! {
    /// この thread が今持っているもの (番地と種類)。同じものを同じ thread が取り直す・決めた順と逆に取ると返らずに止まるので、取る前に
    /// ここを見て panic にする。覚えは thread ごとに置くので、覚えるために錠を取らず、覚えそのものは取り合いでも止まらない
    static HELD: RefCell<Vec<(usize, Holding)>> = const { RefCell::new(Vec::new()) };
}

/// この thread が `key` を持っている間の印。作るときに `HELD` に足し、drop で外す (panic で抜けるときも)。別の thread へ渡せない (外すのは
/// 足した thread の `HELD`)
struct HeldMark {
    key: usize,
    _not_send: PhantomData<*const ()>,
}

impl HeldMark {
    fn new(key: usize, what: Holding) -> Self {
        HELD.with(|held| held.borrow_mut().push((key, what)));
        HeldMark {
            key,
            _not_send: PhantomData,
        }
    }
}

impl Drop for HeldMark {
    fn drop(&mut self) {
        // thread の終わりで覚えが先に消えていれば、何もしない
        let _ = HELD.try_with(|held| {
            let mut held = held.borrow_mut();
            if let Some(i) = held.iter().rposition(|(k, _)| *k == self.key) {
                held.remove(i);
            }
        });
    }
}

/// この thread が `key` を持っているか (初期化しているか、許しを持っているか)
fn held_by_this_thread(key: usize) -> bool {
    HELD.with(|held| held.borrow().iter().any(|(k, _)| *k == key))
}

/// この thread が、どれかの共有キャッシュの値を初期化しているか
fn initializing_on_this_thread() -> bool {
    HELD.with(|held| held.borrow().iter().any(|(_, w)| *w == Holding::Init))
}

/// `cell.get_or_init(init)` と同じ。ただし、この thread が `cell` を初期化している間に (初期化の中から、遠回りでも) また `cell` を引いたら、
/// std の `OnceLock` のように返らずに止まるのでなく panic する (`what` は panic の文で値を指す名前)。初期化の済んだ値は `HELD` を見ずに返す。
/// ほかの thread が初期化している値は、std と同じく済むまで待つ
fn get_or_init_guarded<T>(
    cell: &OnceLock<T>,
    what: impl FnOnce() -> String,
    init: impl FnOnce() -> T,
) -> &T {
    if let Some(v) = cell.get() {
        return v;
    }
    let key = std::ptr::from_ref(cell).addr();
    if held_by_this_thread(key) {
        panic!(
            "{RUNNER_BUG}: 共有キャッシュの {} を初期化している間に、同じ thread がまた同じ値を引いた (std の OnceLock では返らずに止まる)。{SERIAL_HINT}",
            what()
        );
    }
    cell.get_or_init(|| {
        let _mark = HeldMark::new(key, Holding::Init);
        init()
    })
}

// dotfiles-ref.LINT.IfChange(windotfiles-winget-cache)
/// `winget` 一括キャッシュ JSON のパスを渡す環境変数名。
pub const WINGET_CACHE_ENV: &str = "DOTFILES_WINGET_CACHE_FILE";

/// `winget` を直接叩くステップ (`winget show --versions` 等) の同時実行上限。
pub const WINGET_MAX_CONCURRENCY: usize = 3;

/// `winget list` で該当パッケージが 0 件のときの終了コード (`0x8A150014` = `APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND`)。
pub const WINGET_NO_APP_FOUND: i32 = -1978335212;
// dotfiles-ref.LINT.ThenChange(win/tofu/provider/internal/backend/winget.go:windotfiles-winget-cache)

/// ユーザー環境変数を全件一括で読む PowerShell スクリプト (PS 5.1 / 7 両対応・ASCII のみ)。
const READ_ALL_USER_ENV_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; try { $m = @{}; $e = [Environment]::GetEnvironmentVariables('User'); foreach ($k in $e.Keys) { $m[[string]$k] = [string]$e[$k] }; Write-Output ('json=' + ($m | ConvertTo-Json -Compress)) } catch { Write-Output ('error: ' + $_.Exception.Message); exit 1 }";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// キーごとに初回 1 回だけ計算して共有するスレッドセーフなキャッシュ。初期化の中から同じキーを引くと panic する (`get_or_init_guarded`)。
struct KeyedOnce<K, V> {
    /// panic の文で値を指す名前 (`<name>(<キー>)`)
    name: &'static str,
    map: Mutex<HashMap<K, Arc<OnceLock<V>>>>,
}

impl<K: Eq + Hash + Clone + Debug, V: Clone> KeyedOnce<K, V> {
    fn new(name: &'static str) -> Self {
        KeyedOnce {
            name,
            map: Mutex::new(HashMap::new()),
        }
    }

    fn get_or_init(&self, key: K, init: impl FnOnce() -> V) -> V {
        // マップの錠は値の cell を写す間だけ持つ (初期化は錠の外)。キーを写すのは、そのキーを初めて足すときだけ (panic の文に使う)
        let cell = {
            let mut guard = self.map.lock().unwrap_or_else(|e| e.into_inner());
            match guard.get(&key) {
                Some(cell) => Arc::clone(cell),
                None => {
                    let cell = Arc::new(OnceLock::new());
                    guard.insert(key.clone(), Arc::clone(&cell));
                    cell
                }
            }
        };
        get_or_init_guarded(&cell, || format!("{}({key:?})", self.name), init).clone()
    }
}

/// `Condvar` + `Mutex` による計数セマフォ (`winget` 同時実行制御用)。許しを持っている thread が同じセマフォの許しをまた取ろうとしたら、
/// panic する (許しが尽きていれば返らずに止まり、尽きていなくても 1 つの thread が許しを 2 つ使う)。
///
/// 取る順は、許しが先、共有キャッシュの値の初期化が後 (許しを持ったまま値を引く・初期化するのはよい)。値を初期化している thread が許しを
/// 取ろうとしたら panic する (許しを持って、その値の初期化を待つ thread と輪になり、許しが尽きると返らずに止まる)。
pub struct Semaphore {
    permits: Mutex<usize>,
    cv: Condvar,
}

/// 許しの守り。drop で許しを返す (panic で抜けるときも)。別の thread へ渡せない (`HELD` から外すのは、許しを取った thread)
pub struct SemaphoreGuard<'a> {
    sem: &'a Semaphore,
    _mark: HeldMark,
}

impl Semaphore {
    pub fn new(permits: usize) -> Self {
        Semaphore {
            permits: Mutex::new(permits.max(1)),
            cv: Condvar::new(),
        }
    }

    pub fn acquire(&self) -> SemaphoreGuard<'_> {
        let key = std::ptr::from_ref(self).addr();
        if held_by_this_thread(key) {
            panic!(
                "{RUNNER_BUG}: winget の同時実行の許しを持っている間に、同じ thread がまた許しを取ろうとした (許しが尽きると返らずに止まる)。{SERIAL_HINT}"
            );
        }
        if initializing_on_this_thread() {
            panic!(
                "{RUNNER_BUG}: 共有キャッシュの値を初期化している間に、winget の同時実行の許しを取ろうとした (取る順は許しが先、値の初期化が後。逆にすると、許しを持って初期化を待つ thread と輪になり、許しが尽きると返らずに止まる)。{SERIAL_HINT}"
            );
        }
        let mut count = self.permits.lock().unwrap_or_else(|e| e.into_inner());
        while *count == 0 {
            count = self.cv.wait(count).unwrap_or_else(|e| e.into_inner());
        }
        *count -= 1;
        drop(count);
        SemaphoreGuard {
            sem: self,
            _mark: HeldMark::new(key, Holding::Permit),
        }
    }
}

impl Drop for SemaphoreGuard<'_> {
    fn drop(&mut self) {
        let mut count = self.sem.permits.lock().unwrap_or_else(|e| e.into_inner());
        *count += 1;
        self.sem.cv.notify_one();
    }
}

/// 実行終了時 (Drop) に一時 JSON ファイルを確実に削除する RAII ラッパー。Ctrl+C などで止められたとき (Drop が流れない) も消すよう、
/// 書く前から `console_ctrl` に登録しておき、Drop で消してから登録を外す
#[derive(Debug)]
struct WingetCacheFile {
    path: PathBuf,
    _on_interrupt: crate::console_ctrl::RemoveOnInterrupt,
}

impl Drop for WingetCacheFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// `winget` 一括キャッシュの取得結果。
#[derive(Debug, Default)]
struct WingetCacheState {
    _file: Option<WingetCacheFile>,
    path: Option<PathBuf>,
    has_version: bool,
    has_pins: bool,
    has_winget_list: bool,
    winget_list_truncated: bool,
    has_msstore_list: bool,
    msstore_list_truncated: bool,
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
    /// `ask-reason.exe --version` が正常応答した exe パス集合 (`Ok(())` のみ保持し、一時失敗は保持しない)
    ask_reason_ok: Mutex<std::collections::HashSet<PathBuf>>,
    tool_version: KeyedOnce<PathBuf, RunResult>,
    tool_skill: KeyedOnce<PathBuf, (RunResult, Vec<String>)>,
    /// `gh auth token --hostname github.com` の成否 (`bool` のみ。token 文字列は一切保持しない)
    gh_auth_ok: KeyedOnce<PathBuf, bool>,
    git_rev_parse: KeyedOnce<(PathBuf, String), RunResult>,
    /// `git --no-optional-locks -C <repo> status --porcelain -z --untracked-files=normal` の結果
    git_status_paths: KeyedOnce<PathBuf, Result<Vec<String>, String>>,
    /// `deploy::autocrlf_outcome`: `core.autocrlf == "true"` かどうか (`bool`)
    git_autocrlf: KeyedOnce<PathBuf, bool>,
    winget_cache: OnceLock<WingetCacheState>,
    winget_sem: Semaphore,
}

impl RunCache {
    pub fn new(winget_needs: WingetNeeds, winget_concurrency: usize) -> Self {
        RunCache {
            winget_needs,
            which: KeyedOnce::new("which"),
            user_path: OnceLock::new(),
            user_env_all: OnceLock::new(),
            pwsh_profile: OnceLock::new(),
            ask_reason_ok: Mutex::new(std::collections::HashSet::new()),
            tool_version: KeyedOnce::new("tool_version"),
            tool_skill: KeyedOnce::new("tool_skill"),
            gh_auth_ok: KeyedOnce::new("gh_auth_ok"),
            git_rev_parse: KeyedOnce::new("git_rev_parse"),
            git_status_paths: KeyedOnce::new("git_status_paths"),
            git_autocrlf: KeyedOnce::new("git_autocrlf"),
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
        get_or_init_guarded(&self.user_path, || "user_path".to_string(), init).clone()
    }

    /// ユーザー環境変数を全件一括取得キャッシュから引く (大文字小文字を区別しない)。
    pub fn user_env(
        &self,
        sys: &dyn Sys,
        shell: &Path,
        name: &str,
    ) -> Result<Option<String>, String> {
        let map = get_or_init_guarded(
            &self.user_env_all,
            || "user_env_all".to_string(),
            || read_all_user_env(sys, shell),
        );
        match map {
            Ok(m) => Ok(m.get(&name.to_ascii_lowercase()).cloned()),
            Err(e) => Err(format!("ユーザー環境変数 {name} を読めない ({e})")),
        }
    }

    pub fn pwsh_profile(&self, init: impl FnOnce() -> Option<RunResult>) -> Option<RunResult> {
        get_or_init_guarded(&self.pwsh_profile, || "pwsh_profile".to_string(), init).clone()
    }

    /// `ask-reason.exe --version` 確認。成功 (`Ok(())`) だけを共有キャッシュに保持し、一時失敗 (`Err`) は保持しない。
    pub fn ask_reason_probe(
        &self,
        exe: &Path,
        init: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        if self
            .ask_reason_ok
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(exe)
        {
            return Ok(());
        }
        let res = init();
        if res.is_ok() {
            self.ask_reason_ok
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(exe.to_path_buf());
        }
        res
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

    /// `winget` 一括キャッシュの状態 (まだなら、この thread が作る。ほかの thread が作っていれば済むまで待つ)
    fn winget_state(&self, sys: &dyn Sys) -> &WingetCacheState {
        get_or_init_guarded(
            &self.winget_cache,
            || "winget_cache".to_string(),
            || build_winget_cache(sys, self.winget_needs),
        )
    }

    /// `winget` 一括キャッシュを準備 (既に準備済みなら即座に返却) する。
    pub fn ensure_winget_cache(&self, sys: &dyn Sys) {
        let _ = self.winget_state(sys);
    }

    /// 作成済みの `winget` 一括キャッシュ JSON ファイルのパス (キャッシュ不要・取得失敗時は `None`)。
    pub fn winget_cache_path(&self, sys: &dyn Sys) -> Option<&Path> {
        self.winget_state(sys).path.as_deref()
    }

    /// 指定の `WingetNeeds` を持つステップが `winget` 専用セマフォを取る必要があるか。
    ///
    /// 直接 `winget` を呼ぶステップに加え、一括キャッシュ取得が失敗・未作成・`…` 切り詰めによって
    /// フォールバックで `winget` を直接呼び得る全経路 (`version`・`pins`・`list_winget`・`list_msstore`) でも true を返す。
    pub fn needs_winget_semaphore(&self, sys: &dyn Sys, step_needs: WingetNeeds) -> bool {
        if step_needs.direct_winget {
            return true;
        }
        if !step_needs.any_cache() {
            return false;
        }
        let state = self.winget_state(sys);
        if state.path.is_none() {
            return true;
        }
        (step_needs.version && !state.has_version)
            || (step_needs.pins && !state.has_pins)
            || (step_needs.list_winget && (!state.has_winget_list || state.winget_list_truncated))
            || (step_needs.list_msstore
                && (!state.has_msstore_list || state.msstore_list_truncated))
    }

    pub fn acquire_winget_permit(&self) -> SemaphoreGuard<'_> {
        self.winget_sem.acquire()
    }
}

/// `Sys` を `RunCache` 付きで包むラッパー (書き込まないモードの並列実行用。書き込むと読んだ値が古くなるので `Mode::Apply` には繋がない)。
pub struct CachedSys<'a> {
    inner: &'a dyn Sys,
    cache: &'a RunCache,
}

impl<'a> CachedSys<'a> {
    pub fn new(inner: &'a dyn Sys, cache: &'a RunCache) -> Self {
        CachedSys { inner, cache }
    }
}

impl Sys for CachedSys<'_> {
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

    fn cache(&self) -> Option<&RunCache> {
        Some(self.cache)
    }
}

/// `user_env` 全件取得 (1 回の PowerShell 起動で全 User 環境変数を小文字キーのマップに読む)。
///
/// ユーザー環境変数にはトークン等のシークレットが含まれ得るため、失敗時のエラー文には
/// 出力の生テキストや生 JSON を一切含めず、終了状態・行数・バイト数などのメタ情報のみを残す。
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
        return Err(format!("{:?} (出力 {} 行)", r.exit, r.output.len()));
    }
    let Some(json_str) = r.output.iter().find_map(|l| l.strip_prefix("json=")) else {
        return Err(format!("json= の行が無い (出力 {} 行)", r.output.len()));
    };
    let value: Value = serde_json::from_str(json_str)
        .map_err(|e| format!("JSON を読めない ({e}。{} バイト)", json_str.len()))?;
    let Some(obj) = value.as_object() else {
        return Err(format!("JSON が object でない ({} バイト)", json_str.len()));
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
///
/// stderr の警告行が `-z` の NUL 区切りストリームに混ざると先頭パスが壊れて dirty を見落とすため `.stdout_only()` とし、
/// stderr に出力があった場合や `-z` 形式として解釈できない項目があった場合も安全側 (`Err`) に倒す。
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
            .stdout_only()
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
    parse_porcelain_z(&r.output)
}

/// `git status --porcelain -z` の出力行から対象パス (`/` 区切り・末尾 `/` なし) を抽出する。
///
/// 非空エントリが 3 バイト未満・UTF-8 境界外・3 バイト目が空白でない等、porcelain `-z` 形式として解釈できない場合は
/// panic せず `Err` を返して安全側 (dirty 相当) に倒す。
pub(crate) fn parse_porcelain_z(lines: &[String]) -> Result<Vec<String>, String> {
    let joined = lines.join("\n");
    let mut paths = Vec::new();
    let mut parts = joined.split('\0').peekable();
    while let Some(entry) = parts.next() {
        if entry.is_empty() {
            continue;
        }
        let bytes = entry.as_bytes();
        let Some(path) = entry.get(3..) else {
            return Err("git status --porcelain -z の出力形式が不正 (先頭 3 バイトが UTF-8 境界外または短すぎる)".to_string());
        };
        if bytes.get(2) != Some(&b' ') || path.is_empty() {
            return Err(
                "git status --porcelain -z の出力形式が不正 (区切り空白またはパスが無い)"
                    .to_string(),
            );
        }
        let x = bytes[0];
        paths.push(normalize_rel_path(path));
        if matches!(x, b'R' | b'C')
            && let Some(orig) = parts.next()
            && !orig.is_empty()
        {
            paths.push(normalize_rel_path(orig));
        }
    }
    Ok(paths)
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

/// `winget list` の 1 トークンがパッケージ ID 候補として有効かを判定する。
///
/// 名前列の通常単語 ("7-Zip", "LINE", "Discord" 等)・純粋な数値バージョン ("26.06", "1.30.320")・
/// ソース名 ("winget", "msstore") を除外し、`Publisher.Package` 型 (ASCII で `.` と英字を含む) または
/// Microsoft Store ID 型 (9 文字以上の ASCII 大文字英数字) のみを抽出する。
fn is_winget_id_token(tok: &str) -> bool {
    if !tok.is_ascii() || tok.is_empty() {
        return false;
    }
    let has_dot = tok.contains('.');
    let has_alpha = tok.bytes().any(|b| b.is_ascii_alphabetic());
    if has_dot && has_alpha {
        return true;
    }
    tok.len() >= 9
        && tok
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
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
                    if is_winget_id_token(tok) {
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
    let mut has_version = false;
    let mut has_pins = false;
    let mut has_winget_list = false;
    let mut winget_list_truncated = false;
    let mut has_msstore_list = false;
    let mut msstore_list_truncated = false;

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
            winget_list_truncated = truncated;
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
                // 版を読んだ winget (PATH で見つけたもの)。Install-WinGet.ps1 は自分の選んだ winget (-Exe) と同じときだけ、この版を使う
                cv.insert(
                    "exe".to_string(),
                    Value::String(winget.to_string_lossy().into_owned()),
                );
                root.insert("clientVersion".to_string(), Value::Object(cv));
                has_version = true;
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
                has_pins = true;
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
            msstore_list_truncated = truncated;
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
    // 書く前に登録する (書いている間に Ctrl+C で止められても残らない。書けなければ、この file を落として消し、登録も外す)
    let file = WingetCacheFile {
        path: path.clone(),
        _on_interrupt: crate::console_ctrl::remove_on_interrupt(&path),
    };
    if std::fs::write(&path, json.as_bytes()).is_err() {
        return WingetCacheState::default();
    }
    WingetCacheState {
        path: Some(path),
        _file: Some(file),
        has_version,
        has_pins,
        has_winget_list,
        winget_list_truncated,
        has_msstore_list,
        msstore_list_truncated,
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
    //! - 共有キャッシュの値を初期化している間に、その中から (遠回りでも) 同じ値を引くと、返らずに止まるのでなく panic する (文は runner の
    //!   不具合と値の名前・キーと `--jobs 1` の知らせ)。初期化の中から別のキーは引け、ほかの thread が初期化している値は済むまで待つ
    //! - winget の同時実行の許しを持つ thread がまた許しを取ると、許しが残っていても panic する。返した許しはまた取れる
    //! - 共有キャッシュの値を初期化している間に許しを取ると (取る順の逆)、許しが残っていても panic する。許しを持ったまま値を初期化するのは
    //!   よい
    //! - 止まる作りでも試験ごと止まらないよう、取り直しの試験は別の thread で流して時間を切って待つ
    //! - `parse_winget_list` は通常・0 件 (`0x8A150014`)・`…` 切り詰め・エラー終了を正しく分類する
    //! - `WingetCacheFile` は `RunCache` の Drop で確実に一時 JSON ファイルを削除する。ある間は、止められたとき (Ctrl+C) に消すファイルとして
    //!   `console_ctrl` に登録し、Drop で外す
    //! - `parse_porcelain_z` / `any_path_matches_prefix` は通常変更・リネーム・ディレクトリ境界を正しく判定する
    //! - `git status --porcelain -z` は `.stdout_only()` を使い、UTF-8 境界外・短すぎる・空白欠落の不正エントリを `Err` で弾く
    //! - `read_all_user_env` 失敗時のエラー文に環境変数の生 JSON やシークレット値を露出しない
    //! - `needs_winget_semaphore` は list 切り詰め (`…`)・`pins` 取得失敗・`version` 取得失敗のフォールバック経路でもセマフォを要求する
    //! - `ask_reason_probe` は一時失敗 (`Err`) を共有キャッシュに保持せず、成功 (`Ok(())`) のみを保持する
    //! - `DOTFILES_WINGET_CACHE_FILE` の環境変数名と JSON 欄は PowerShell スクリプト側と一致する

    use super::*;
    use crate::process::Exit;
    use crate::testutil::{FakeSys, TrackedMutex, panic_text};
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn keyed_once_computes_each_key_once_under_concurrency() {
        let cache: KeyedOnce<String, usize> = KeyedOnce::new("試験");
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

    /// 素の口の `which` が、また共有キャッシュの `which` を引く (初期化の中からの遠回りの取り直し)
    struct ReentersWhich<'a>(&'a RunCache);

    impl Sys for ReentersWhich<'_> {
        fn run(&self, _spec: &CommandSpec, _on_line: &mut dyn FnMut(&str)) -> RunResult {
            unreachable!("打たない")
        }
        fn which(&self, name: &str) -> Option<PathBuf> {
            self.0.which(self, name)
        }
        fn env(&self, _name: &str) -> Option<String> {
            None
        }
    }

    fn exit_0() -> RunResult {
        RunResult {
            exit: Exit::Code(0),
            output: Vec::new(),
        }
    }

    #[test]
    fn reentering_a_value_from_its_own_init_panics_instead_of_hanging() {
        // 単一の値 (OnceLock)。std の作りでは、初期化の中の取り直しが返らない
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 2);
            let _ = cache.user_path(|| cache.user_path(|| Err("内側".to_string())));
        })
        .expect("初期化の中の取り直しで panic しない");
        assert!(text.starts_with(RUNNER_BUG), "{text}");
        assert!(
            text.contains("共有キャッシュの user_path を初期化している間に"),
            "{text}"
        );
        assert!(text.ends_with(SERIAL_HINT), "{text}");

        // キー付きの値 (KeyedOnce)。文にキーが入る
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 2);
            let exe = Path::new("C:/t/tool.exe");
            let _ = cache.tool_version(exe, || cache.tool_version(exe, exit_0));
        })
        .expect("キー付きの値の取り直しで panic しない");
        assert!(text.contains(r#"tool_version("C:/t/tool.exe")"#), "{text}");

        // 遠回り: 初期化の中で呼んだ素の口が、また同じ値を引く
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 2);
            let _ = cache.which(&ReentersWhich(&cache), "pwsh");
        })
        .expect("遠回りの取り直しで panic しない");
        assert!(text.contains(r#"which("pwsh")"#), "{text}");
    }

    #[test]
    fn other_keys_and_other_threads_values_are_not_reentry() {
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 2);
            // 初期化の中から、別のキーの値は引ける
            let r = cache.tool_version(Path::new("C:/t/a.exe"), || {
                cache.tool_version(Path::new("C:/t/b.exe"), exit_0);
                exit_0()
            });
            assert_eq!(r.code(), Some(0));
            // ほかの thread が初期化している値は、済むまで待って同じ値を受ける (初期化は 1 回)
            let inits = AtomicUsize::new(0);
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        let p = cache.user_path(|| {
                            inits.fetch_add(1, Ordering::SeqCst);
                            std::thread::sleep(Duration::from_millis(30));
                            Err("読めない".to_string())
                        });
                        assert_eq!(p, Err("読めない".to_string()));
                    });
                }
            });
            assert_eq!(inits.load(Ordering::SeqCst), 1);
        });
        assert_eq!(text, None);
    }

    #[test]
    fn taking_a_permit_while_initializing_a_value_panics() {
        // 取る順の逆 (値の初期化が先、許しが後)。許しが残っていても panic する
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 3);
            let _ = cache.user_path(|| {
                let _permit = cache.acquire_winget_permit();
                Err("内側".to_string())
            });
        })
        .expect("初期化の中で許しを取っても panic しない");
        assert!(text.starts_with(RUNNER_BUG), "{text}");
        assert!(
            text.contains(
                "共有キャッシュの値を初期化している間に、winget の同時実行の許しを取ろうとした"
            ),
            "{text}"
        );
        assert!(text.ends_with(SERIAL_HINT), "{text}");

        // 決めた順 (許しが先、値の初期化が後) はよい。初期化を終えた後なら、同じ thread がまた許しを取れる
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 1);
            {
                let _permit = cache.acquire_winget_permit();
                let _ = cache.user_path(|| Err("読めない".to_string()));
            }
            let _ = cache.pwsh_profile(|| None);
            let _again = cache.acquire_winget_permit();
        });
        assert_eq!(text, None);
    }

    #[test]
    fn reacquiring_a_winget_permit_on_the_same_thread_panics_instead_of_hanging() {
        // 許しが 1 つなら、std の作りでは 2 つ目の取得が返らない
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 1);
            let _first = cache.acquire_winget_permit();
            let _second = cache.acquire_winget_permit();
        })
        .expect("許しの取り直しで panic しない");
        assert!(text.starts_with(RUNNER_BUG), "{text}");
        assert!(
            text.contains("winget の同時実行の許しを持っている間に"),
            "{text}"
        );
        assert!(text.ends_with(SERIAL_HINT), "{text}");

        // 許しが残っていても、取り直しは panic にする (1 つの thread が許しを 2 つ使わない)
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 3);
            let _first = cache.acquire_winget_permit();
            let _second = cache.acquire_winget_permit();
        });
        assert!(
            text.is_some(),
            "許しが残っているときの取り直しで panic しない"
        );

        // 返した許しは、同じ thread がまた取れる
        let text = panic_text(|| {
            let cache = RunCache::new(WingetNeeds::default(), 1);
            {
                let _first = cache.acquire_winget_permit();
            }
            let _again = cache.acquire_winget_permit();
        });
        assert_eq!(text, None);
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
        assert!(!tokens.contains(&"7-Zip".to_string()), "名前列は除外");
        assert!(!tokens.contains(&"LINE".to_string()), "名前列は除外");
        assert!(
            !tokens.contains(&"26.06".to_string()),
            "純粋バージョン列は除外"
        );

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
        let sys = FakeSys::new(|spec| match spec.args_lossy().as_slice() {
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
            // 版を読んだ winget (Install-WinGet.ps1 が -Exe と比べる)
            assert_eq!(body["clientVersion"]["exe"], "winget.exe");
            assert_eq!(body["pins"]["exitCode"], 0);
            assert_eq!(body["list"]["winget"]["truncated"], false);
            assert!(body["list"].get("msstore").is_none());
            // Ctrl+C などで止められたとき (Drop が流れない) にも消すよう登録してある
            assert!(crate::console_ctrl::registered(&p));
            p
        };
        assert!(
            !path.exists(),
            "Drop 後に一時ファイルが残っている: {path:?}"
        );
        assert!(
            !crate::console_ctrl::registered(&path),
            "Drop 後は登録も外す"
        );
        assert_eq!(sys.calls().len(), 3);
    }

    #[test]
    fn porcelain_z_matches_workspace_prefix() {
        let lines = vec![" M nix/pkgs/pjp-tools/src/main.rs\0R  nix/pkgs/agent-selector/new.rs\0nix/pkgs/other/old.rs\0?? nix/pkgs/pjp-ghq-pull/extra/\0".to_string()];
        let paths = parse_porcelain_z(&lines).unwrap();
        assert!(any_path_matches_prefix(&paths, "nix/pkgs/pjp-tools"));
        assert!(any_path_matches_prefix(&paths, "nix/pkgs/agent-selector"));
        assert!(any_path_matches_prefix(&paths, "nix/pkgs/other"));
        assert!(any_path_matches_prefix(&paths, "nix/pkgs/pjp-ghq-pull"));
        assert!(!any_path_matches_prefix(&paths, "nix/pkgs/pjp"));
        assert!(!any_path_matches_prefix(&paths, "win/runner"));
    }

    /// `git status --porcelain -z` は `.stdout_only()` を使い、UTF-8 境界外・短すぎる・空白欠落の不正エントリは panic せず `Err` (安全側) を返す
    #[test]
    fn git_status_uses_stdout_only_and_rejects_malformed_utf8_boundaries() {
        // 先頭 3 バイトが UTF-8 文字境界に当たらないマルチバイト文字 (例: "あ" は 3 バイト、"aあ" は 1+3=4 バイトで 3 は境界外)
        assert!(parse_porcelain_z(&["aあx".to_string()]).is_err());
        assert!(parse_porcelain_z(&["ab".to_string()]).is_err());
        assert!(parse_porcelain_z(&["warning: CRLF will be replaced".to_string()]).is_err());
        assert!(parse_porcelain_z(&[" M ".to_string()]).is_err());
        assert_eq!(
            parse_porcelain_z(&["".to_string()]).unwrap(),
            Vec::<String>::new()
        );

        let saw_stdout_only = Arc::new(TrackedMutex::new(false));
        let flag = Arc::clone(&saw_stdout_only);
        let sys = FakeSys::new(move |spec| {
            *flag.lock() = spec.stdout_only;
            RunResult {
                exit: Exit::Code(0),
                output: vec![" M nix/pkgs/pjp-tools/src/main.rs\0".into()],
            }
        });
        let cache = RunCache::new(WingetNeeds::default(), 2);
        let dirty = cache
            .git_status_dirty(
                &sys,
                Path::new("git"),
                Path::new("/repo"),
                "nix/pkgs/pjp-tools",
            )
            .unwrap();
        assert!(dirty);
        assert!(*saw_stdout_only.lock());
    }

    /// `read_all_user_env` 失敗時のエラー文に環境変数の生 JSON やシークレット文字列を露出しない
    #[test]
    fn user_env_errors_never_leak_raw_json_or_secret_values() {
        let secret = "TOP_SECRET_API_TOKEN_987654321";
        let cases: &[RunResult] = &[
            // 非 0 終了で出力にシークレットが含まれる
            RunResult {
                exit: Exit::Code(1),
                output: vec![format!("json={{\"MY_KEY\":\"{secret}\"}}")],
            },
            // json= 行が無い出力にシークレットが含まれる
            RunResult {
                exit: Exit::Code(0),
                output: vec![format!("unexpected {secret}")],
            },
            // 壊れた JSON にシークレットが含まれる
            RunResult {
                exit: Exit::Code(0),
                output: vec![format!("json={{\"MY_KEY\":\"{secret}\"")],
            },
            // object でない JSON (配列) にシークレットが含まれる
            RunResult {
                exit: Exit::Code(0),
                output: vec![format!("json=[\"{secret}\"]")],
            },
        ];
        for r in cases {
            let r = r.clone();
            let sys = FakeSys::new(move |_| r.clone());
            let cache = RunCache::new(WingetNeeds::default(), 2);
            let err = cache
                .user_env(&sys, Path::new("pwsh"), "MY_KEY")
                .unwrap_err();
            assert!(
                !err.contains(secret),
                "エラー文にシークレットが露出した: {err}"
            );
            assert!(
                !err.contains("{\"MY_KEY\""),
                "エラー文に生 JSON が露出した: {err}"
            );
        }
    }

    /// `winget` キャッシュが切り詰め (`…`)・`pins` 取得失敗・`version` 取得失敗になったフォールバック経路でもセマフォを取る
    #[test]
    fn needs_winget_semaphore_covers_all_fallback_paths() {
        // 1. list が … で切り詰められた経路
        let sys_trunc = FakeSys::new(|spec| match spec.args_lossy().as_slice() {
            [a, b, c, ..] if a == "list" && b == "--source" && c == "winget" => RunResult {
                exit: Exit::Code(0),
                output: vec![
                    "--------------------".into(),
                    "LongApp VeryLong.Id… 1.0".into(),
                ],
            },
            [a, b, c, ..] if a == "list" && b == "--source" && c == "msstore" => RunResult {
                exit: Exit::Code(0),
                output: vec!["--------------------".into(), "StoreApp XPFCC… 1.0".into()],
            },
            _ => RunResult {
                exit: Exit::Code(1),
                output: vec![],
            },
        })
        .with_program("winget", "winget.exe");
        let cache = RunCache::new(
            WingetNeeds {
                version: true,
                pins: true,
                list_winget: true,
                list_msstore: true,
                direct_winget: false,
            },
            2,
        );
        // list 切り詰め (winget / msstore)、pins 失敗、version 失敗の 4 経路すべてでセマフォを取る
        assert!(cache.needs_winget_semaphore(
            &sys_trunc,
            WingetNeeds {
                list_winget: true,
                ..WingetNeeds::default()
            }
        ));
        assert!(cache.needs_winget_semaphore(
            &sys_trunc,
            WingetNeeds {
                list_msstore: true,
                ..WingetNeeds::default()
            }
        ));
        assert!(cache.needs_winget_semaphore(
            &sys_trunc,
            WingetNeeds {
                pins: true,
                ..WingetNeeds::default()
            }
        ));
        assert!(cache.needs_winget_semaphore(
            &sys_trunc,
            WingetNeeds {
                version: true,
                ..WingetNeeds::default()
            }
        ));

        // 2. すべて正常取得 (非切り詰め) のときは direct_winget=false ならセマフォ不要
        let sys_ok = FakeSys::new(|spec| match spec.args_lossy().as_slice() {
            [a] if a == "--version" => RunResult {
                exit: Exit::Code(0),
                output: vec!["v1.30.320".into()],
            },
            [a, b, ..] if a == "pin" && b == "list" => RunResult {
                exit: Exit::Code(0),
                output: vec!["--------------------".into(), "ntn Notion.ntn 0.23".into()],
            },
            [a, b, c, ..]
                if a == "list" && b == "--source" && (c == "winget" || c == "msstore") =>
            {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![
                        "--------------------".into(),
                        "7-Zip 7zip.7zip 26.06".into(),
                    ],
                }
            }
            other => panic!("unexpected winget call: {other:?}"),
        })
        .with_program("winget", "winget.exe");
        let cache_ok = RunCache::new(
            WingetNeeds {
                version: true,
                pins: true,
                list_winget: true,
                list_msstore: true,
                direct_winget: false,
            },
            2,
        );
        assert!(!cache_ok.needs_winget_semaphore(
            &sys_ok,
            WingetNeeds {
                version: true,
                pins: true,
                list_winget: true,
                list_msstore: true,
                direct_winget: false,
            }
        ));
    }

    /// `ask_reason_probe` は一時失敗 (`Err`) を共有キャッシュに永続保持せず、成功 (`Ok(())`) のみを保持する
    #[test]
    fn ask_reason_probe_caches_only_success() {
        let cache = RunCache::new(WingetNeeds::default(), 2);
        let exe = Path::new("/fake/ask-reason.exe");
        let calls = AtomicUsize::new(0);

        // 1 回目: 一時失敗 (キャッシュされない)
        let r1 = cache.ask_reason_probe(exe, || {
            calls.fetch_add(1, Ordering::SeqCst);
            Err("timeout".to_string())
        });
        assert!(r1.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 2 回目: 再試行して成功 (キャッシュされる)
        let r2 = cache.ask_reason_probe(exe, || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        });
        assert!(r2.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        // 3 回目: キャッシュヒットし init を呼ばない
        let r3 = cache.ask_reason_probe(exe, || {
            calls.fetch_add(1, Ordering::SeqCst);
            Err("should not be called".to_string())
        });
        assert!(r3.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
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
        for key in [WINGET_CACHE_ENV, "clientVersion", "clientVersion.exe"] {
            assert!(
                winget_code.contains(key),
                "Install-WinGet.ps1 に {key} が無い"
            );
        }
        let go_winget =
            std::fs::read_to_string(repo.join("win/tofu/provider/internal/backend/winget.go"))
                .unwrap();
        for key in [
            WINGET_CACHE_ENV,
            "`json:\"list\"`",
            "`json:\"tokens\"`",
            "`json:\"truncated\"`",
            "-1978335212",
        ] {
            assert!(
                go_winget.contains(key),
                "win/tofu/provider/internal/backend/winget.go に {key} が無い"
            );
        }
    }
}
