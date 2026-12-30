//! テストの道具: 偽の [`Runner`] (時計は sleep で進む)・依頼と観測の作り手・偽の GitHub と hc ([`World`])。

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pjp_core::process::{Cmd, Output};
use pjp_core::time::Timestamp;
use pjp_core::{Error, Result};
use pjp_hc_child::hc::Runner;
use serde_json::{Value, json};

use crate::model::{CallerInfo, Intent, IntentRecord, MergeMethod, ReleaseMode, iso};
use crate::observe::{
    BaseSync, CheckObs, CheckResult, MergeState, Mergeable, MirrorTimeline, Observation, OpenPr,
    PrObs, PrState, Review, TagObs,
};

/// 偽の時計の始まり (2026-11-16T10:05:00+09:00)。
pub const START: i64 = 1_794_791_100;

/// 始まりから `secs` 秒後。
pub fn at(secs: i64) -> Timestamp {
    Timestamp {
        secs: START + secs,
        nanos: 0,
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// テストごとの一時ディレクトリ。Drop で消す。
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(name: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("pjp-mq-test-{}-{n}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("一時ディレクトリを作れない");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub fn ok(stdout: &str) -> Output {
    Output {
        code: Some(0),
        stdout: stdout.to_owned(),
        stderr: String::new(),
        timed_out: false,
    }
}

pub fn fail(code: i32, stderr: &str) -> Output {
    Output {
        code: Some(code),
        stdout: String::new(),
        stderr: stderr.to_owned(),
        timed_out: false,
    }
}

type Respond = Box<dyn Fn(&[String]) -> Output>;

/// 偽の Runner。打たれた argv (stdin を渡したものは、その中身を最後に足す) を控え、閉包で答える。`sleep` は待たずに時計を進める。
pub struct Fake {
    respond: Respond,
    calls: RefCell<Vec<Vec<String>>>,
    cwds: RefCell<Vec<Option<PathBuf>>>,
    missing: HashSet<String>,
    /// PATH の `pjp` の場所 (置いた exe が替わるのを見る試験)。
    entry: Option<PathBuf>,
    env: RefCell<HashMap<String, String>>,
    /// このマシンが Windows であることにするか (既定は false。試験を流す OS によらず同じ道を通す)。
    windows: bool,
    /// Windows の前面 process の子孫実行ファイル名 (pid → 名前一覧)。
    descendants: RefCell<HashMap<u32, std::result::Result<Vec<String>, String>>>,
    clock: Rc<Cell<i64>>,
    dir: Rc<TempDir>,
}

impl Fake {
    pub fn new(respond: impl Fn(&[String]) -> Output + 'static) -> Self {
        Self {
            respond: Box::new(respond),
            calls: RefCell::default(),
            cwds: RefCell::default(),
            missing: HashSet::new(),
            entry: None,
            env: RefCell::new(HashMap::from([(
                "HOSTNAME".to_owned(),
                "host-a".to_owned(),
            )])),
            windows: false,
            descendants: RefCell::default(),
            clock: Rc::default(),
            dir: Rc::new(TempDir::new("fake")),
        }
    }

    /// 何も打たれないはずの Runner。
    pub fn quiet() -> Self {
        Self::new(|argv| panic!("打つはずのないコマンド: {argv:?}"))
    }

    /// `other` と同じ砂場と時計を使う (落ちた process の後を、別の process が続ける)。
    pub fn beside(mut self, other: &Fake) -> Self {
        self.dir = Rc::clone(&other.dir);
        self.clock = Rc::clone(&other.clock);
        self
    }

    /// PATH の `pjp` を `path` にする。
    pub fn entry(mut self, path: PathBuf) -> Self {
        self.entry = Some(path);
        self
    }

    pub fn without(mut self, program: &str) -> Self {
        self.missing.insert(program.to_owned());
        self
    }

    pub fn env(self, key: &str, value: &str) -> Self {
        self.env
            .borrow_mut()
            .insert(key.to_owned(), value.to_owned());
        self
    }

    /// このマシンが Windows であることにする。
    pub fn windows(mut self) -> Self {
        self.windows = true;
        self
    }

    /// Windows 端末の `pid` に対する子孫プロセス名を固定する。
    pub fn descendants(self, pid: u32, names: &[&str]) -> Self {
        self.descendants
            .borrow_mut()
            .insert(pid, Ok(names.iter().map(|s| (*s).to_owned()).collect()));
        self
    }

    pub fn advance(&self, secs: i64) {
        self.clock.set(self.clock.get() + secs);
    }

    pub fn calls(&self) -> Vec<Vec<String>> {
        self.calls.borrow().clone()
    }

    /// 打たれた argv を空白でつないだもののうち、`head` で始まるもの。
    pub fn lines(&self, head: &str) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .map(|c| c.join(" "))
            .filter(|l| l.starts_with(head))
            .collect()
    }

    /// 打たれたコマンドごとの今のフォルダ (`calls` と同じ順)。
    pub fn cwds(&self) -> Vec<Option<PathBuf>> {
        self.cwds.borrow().clone()
    }

    /// 偽の `<pjp の state>`。
    pub fn state(&self) -> PathBuf {
        self.dir.path().join("state").join("pjp")
    }

    /// 偽の `<pjp の設定>`。
    pub fn config(&self) -> PathBuf {
        self.dir.path().join("config").join("pjp")
    }
}

impl Runner for Fake {
    fn run(&self, cmd: &Cmd) -> Result<Output> {
        let program = cmd.program().to_string_lossy().into_owned();
        let mut argv = vec![program.clone()];
        argv.extend(
            cmd.get_args()
                .iter()
                .map(|a| a.to_string_lossy().into_owned()),
        );
        if let Some(input) = cmd.get_stdin() {
            argv.push(String::from_utf8_lossy(input).into_owned());
        }
        self.calls.borrow_mut().push(argv.clone());
        self.cwds
            .borrow_mut()
            .push(cmd.get_cwd().map(Path::to_path_buf));
        if self.missing.contains(&program) {
            return Err(Error::config(format!("{program} が見つかりません")));
        }
        // hc は、端末の中から送った文に、その端末の札を付ける (打った端末を知らせなければ付けない)
        let unnamed = cmd
            .get_envs()
            .any(|(k, v)| k == "HC_TERMINAL_ID" && v.is_none());
        if argv.starts_with(&["hc".to_owned(), "send".to_owned()])
            && !unnamed
            && let (Some(from), Some(text)) = (self.env("HC_TERMINAL_ID"), argv.last_mut())
        {
            *text = format!("<hc from=\"{from}\">{text}</hc>");
        }
        Ok((self.respond)(&argv))
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        if name == "pjp" && self.entry.is_some() {
            return self.entry.clone();
        }
        (!self.missing.contains(name)).then(|| PathBuf::from(format!("/fake/bin/{name}")))
    }

    fn env(&self, key: &str) -> Option<String> {
        self.env
            .borrow()
            .get(key)
            .filter(|v| !v.is_empty())
            .cloned()
    }

    fn cwd(&self) -> Result<PathBuf> {
        Ok(self.dir.path().join("cwd"))
    }

    fn now(&self) -> Result<Timestamp> {
        Ok(at(self.clock.get()))
    }

    fn sleep(&self, d: Duration) {
        // 1 秒に満たない待ちも、待ち続ける loop が終わるよう 1 秒進める
        self.advance(i64::try_from(d.as_secs()).unwrap_or(i64::MAX).max(1));
    }

    fn state_dir(&self) -> Result<PathBuf> {
        Ok(self.state())
    }

    fn config_dir(&self) -> Result<PathBuf> {
        Ok(self.config())
    }

    fn skill_roots(&self) -> Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }

    fn read_stdin(&self) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn extras(&self) -> bool {
        false
    }

    fn windows(&self) -> bool {
        self.windows
    }

    fn descendant_names(&self, pid: u32) -> std::io::Result<Vec<String>> {
        match self.descendants.borrow().get(&pid) {
            Some(Ok(v)) => Ok(v.clone()),
            Some(Err(msg)) => Err(std::io::Error::other(msg.clone())),
            None => Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "fake descendants not configured",
            )),
        }
    }
}

// ---- 依頼 ----

pub fn caller(ticket: &str, terminal: &str) -> CallerInfo {
    CallerInfo {
        via: "hc".to_owned(),
        ticket: Some(ticket.to_owned()),
        terminal: Some(terminal.to_owned()),
        machine: Some("host-a".to_owned()),
        ..CallerInfo::default()
    }
}

/// `c` を 40 個並べた SHA。
pub fn sha(c: char) -> String {
    c.to_string().repeat(40)
}

/// `head` (SHA の字) の PR `pr` の merge の依頼 (期限は始まりから `until` 秒後)。
pub fn merge(pr: u64, head: char, until: i64) -> Intent {
    Intent::Merge {
        pr,
        head: sha(head),
        method: None,
        expires_at: at(until),
    }
}

pub fn release(requires: &[u64], mode: ReleaseMode, until: i64) -> Intent {
    Intent::Release {
        requires: requires.to_vec(),
        mode,
        max_level: None,
        expires_at: at(until),
    }
}

/// 始まりから `secs` 秒後に出した依頼。
pub fn record(id: &str, secs: i64, caller: CallerInfo, intent: Intent) -> IntentRecord {
    IntentRecord {
        id: id.to_owned(),
        at: at(secs),
        caller,
        evidence: None,
        intent,
    }
}

// ---- 観測 ----

/// check が 1 つ通った、進められる PR (head は `head` の SHA、branch は `feat/<番号>`)。
pub fn open_pr(number: u64, head: char) -> PrObs {
    PrObs {
        number,
        url: format!("https://github.com/owner/demo-repo/pull/{number}"),
        title: format!("fix: pr {number}"),
        state: PrState::Open,
        is_draft: false,
        is_cross_repository: Some(false),
        base_ref: "main".to_owned(),
        base_head_oid: Some(sha('0')),
        head_ref: format!("feat/{number}"),
        head_oid: sha(head),
        head_commit_oid: Some(sha(head)),
        head_parent_count: Some(1),
        head_parents: vec![sha('0')],
        head_tree_oid: Some(sha(head)),
        mergeable: Mergeable::Yes,
        merge_state: MergeState::Open,
        review: Review::Fine,
        author: None,
        merge_commit: None,
        merged_at: None,
        checks: vec![check("test", CheckResult::Pass)],
        checks_truncated: false,
        labels: Vec::new(),
        timeline: MirrorTimeline::default(),
        base_sync: BaseSync::UpToDate,
    }
}

/// merge された PR (merge の commit は `commit` の SHA)。
pub fn merged_pr(number: u64, head: char, commit: char, merged_at: i64) -> PrObs {
    PrObs {
        state: PrState::Merged,
        merge_commit: Some(sha(commit)),
        merged_at: Some(at(merged_at)),
        mergeable: Mergeable::Unknown,
        merge_state: MergeState::Unknown,
        ..open_pr(number, head)
    }
}

pub fn check(name: &str, result: CheckResult) -> CheckObs {
    CheckObs {
        workflow: Some("ci".to_owned()),
        name: name.to_owned(),
        result,
        started_at: Some(at(-600)),
        finished_at: (result != CheckResult::Pending).then(|| at(-300)),
    }
}

pub fn observation(prs: Vec<PrObs>) -> Observation {
    let mut default_branch_contains = std::collections::BTreeSet::new();
    for p in &prs {
        if p.state == PrState::Merged
            && let Some(c) = &p.merge_commit
        {
            default_branch_contains.insert(c.clone());
        }
    }
    Observation {
        url: "https://github.com/owner/demo-repo".to_owned(),
        default_branch: "main".to_owned(),
        head_oid: sha('0'),
        head_tree_oid: Some(sha('0')),
        head_checks: vec![check("test", CheckResult::Pass)],
        allowed_methods: MergeMethod::ALL.to_vec(),
        default_method: Some(MergeMethod::Squash),
        prs: prs.into_iter().map(|p| (p.number, p)).collect(),
        default_branch_contains,
        ..Observation::default()
    }
}

/// `commit` を指す版のタグ。
pub fn tag(name: &str, commit: char) -> TagObs {
    TagObs {
        name: name.to_owned(),
        commit: sha(commit),
    }
}

pub fn other_pr(number: u64, head_ref: &str, files: &[&str]) -> OpenPr {
    OpenPr {
        number,
        url: format!("https://github.com/owner/demo-repo/pull/{number}"),
        title: String::new(),
        is_draft: false,
        is_cross_repository: Some(false),
        base_ref: "main".to_owned(),
        base_head_oid: Some(sha('0')),
        head_ref: head_ref.to_owned(),
        head_oid: sha('e'),
        head_commit_oid: Some(sha('e')),
        head_parent_count: Some(1),
        head_parents: vec![sha('0')],
        head_tree_oid: Some(sha('e')),
        mergeable: Mergeable::Yes,
        merge_state: MergeState::Open,
        review: Review::Fine,
        author: None,
        labels: Vec::new(),
        files: files.iter().map(|f| (*f).to_owned()).collect(),
        files_truncated: false,
        checks: vec![check("test", CheckResult::Pass)],
        checks_truncated: false,
        timeline: MirrorTimeline::default(),
        base_sync: BaseSync::UpToDate,
    }
}

// ---- 偽の GitHub と hc ----

/// 偽の `LABELED_EVENT`。
#[derive(Debug, Clone)]
pub struct FakeLabeledEvent {
    pub label: String,
    pub actor: Option<(String, &'static str)>,
    pub created_at: i64,
}

/// 偽の GitHub の PR。
#[derive(Debug, Clone)]
pub struct FakePr {
    pub title: String,
    pub head: String,
    pub head_tree: String,
    /// PR の head が取り込んでいる base commit OID (Some なら `current_head()` と一致で追従済み・不一致で未追従)。
    pub base_oid: Option<String>,
    /// 明示的に未追従扱いするか (`base_oid` より優先)。
    pub behind_base: bool,
    /// `commits(last:1).commit.oid` の上書き (None なら `head` と同じ)。
    pub head_commit_oid: Option<String>,
    /// `commits(last:1).commit.parents.nodes` の上書き (None なら `[base_oid または sha('0')]`)。
    pub head_parents: Option<Vec<String>>,
    /// `commits(last:1).commit.parents.totalCount` の上書き (None なら `head_parents.len()`)。
    pub head_parent_count: Option<u64>,
    pub state: &'static str,
    pub draft: bool,
    /// 外部 fork からの PR か (既定 `Some(false)`。`None` で観測不能、`Some(true)` で外部 fork)。
    pub is_cross_repository: Option<bool>,
    pub mergeable: &'static str,
    pub merge_state: &'static str,
    pub branch: String,
    pub author: Option<(String, bool)>,
    pub labels: Vec<String>,
    pub labeled_events: Vec<FakeLabeledEvent>,
    pub force_pushed_at: Option<i64>,
    pub commit_pushed_at: Option<i64>,
    pub commit_committed_at: Option<i64>,
    pub files: Vec<String>,
    /// check の結果 (`SUCCESS`・`FAILURE`・`PENDING`・`NONE`)。
    pub check: &'static str,
    pub merge_commit: Option<String>,
    pub merge_tree: Option<String>,
    pub first_parent_oid: Option<String>,
    pub first_parent_check: &'static str,
    pub merged_at: Option<i64>,
}

impl FakePr {
    /// 外部 fork PR かを切り替えるヘルパー (`cross_repo(true)` で外部 fork)。
    pub fn cross_repo(&mut self, v: bool) -> &mut Self {
        self.is_cross_repository = Some(v);
        self
    }
}

/// 偽の workflow run (`gh run list` と、`head_sha` の commit の check suite の両方に出る)。
#[derive(Debug, Clone)]
pub struct FakeWorkflowRun {
    pub workflow: String,
    pub head_branch: Option<String>,
    pub head_sha: Option<String>,
    pub event: String,
    pub status: &'static str,
    pub conclusion: Option<&'static str>,
    pub created_at: i64,
    pub url: String,
}

/// `gh pr merge` 実行直前に状態を差し替えるフック。
pub type BeforeMergeHook = Box<dyn FnOnce(&mut State)>;

/// 偽の GitHub と hc の core の今。
#[derive(Default)]
pub struct State {
    pub prs: BTreeMap<u64, FakePr>,
    /// GraphQL `viewer.login` (None のときは既定 `"alice"`、Some("") のときは viewer 不明を模擬)。
    pub viewer_login: Option<String>,
    /// repo に存在しないものとして扱い、`gh label create` を要するラベル名。
    pub missing_labels: HashSet<String>,
    /// 付与したラベル `(pr, label)`。
    pub added_labels: Vec<(u64, String)>,
    /// 作成したラベル。
    pub created_labels: Vec<String>,
    /// 削除したラベル `(pr, label)`。
    pub removed_labels: Vec<(u64, String)>,
    /// `gh pr edit --add-label` が落ちる文 (None なら通る)。
    pub label_add_error: Option<String>,
    /// `gh label create` が落ちる文 (None なら通る)。
    pub label_create_error: Option<String>,
    /// `gh pr edit --remove-label` が落ちる文 (None なら通る)。
    pub label_remove_error: Option<String>,
    /// 既定 branch の head SHA (空なら `sha('0')`)。
    pub head_oid: String,
    /// 既定 branch の履歴に含まれる commit 一覧 (ゼロトラスト第 2 親検証用)。
    pub base_history: Vec<String>,
    /// `PUT .../update-branch` が呼ばれた `(pr, expected_head_sha)`。
    pub branch_updates_called: Vec<(u64, String)>,
    /// `PUT .../update-branch` が落ちる文 (None なら通る)。
    pub update_branch_error: Option<String>,
    /// `PUT .../update-branch` が時間切れになる。
    pub update_branch_timeout: bool,
    /// `PUT .../update-branch` 成功後すぐには `headRefOid` を変えない (反映ラグ試験用)。
    pub update_branch_defer_reflect: bool,
    /// `PUT .../update-branch` 成功後に PR の `check` を切り替える値 (None なら据え置き)。
    pub update_branch_post_check: Option<&'static str>,
    /// `PUT .../update-branch` 成功直後に process が落ちる。
    pub crash_after_update_branch: bool,
    /// 既定 branch の先頭の commit の時刻 (始まりからの秒。merge が入れる)。
    pub head_committed_at: Option<i64>,
    /// 既定 branch の check (`""` は `"SUCCESS"` と同じ)。
    pub head_check: &'static str,
    /// 版のタグと、その commit が含む merge の commit。
    pub tags: Vec<(String, String, Vec<String>)>,
    /// GitHub Release (tag_name, is_prerelease)。
    pub releases: Vec<(String, bool)>,
    pub config: Option<String>,
    /// `config` の生 JSON を直接指定したいとき (非 Blob `{}` 等の試験用。Some なら `config` より優先)。
    pub raw_config_json: Option<Value>,
    /// GraphQL `repository.visibility` (None なら既定 `"PUBLIC"`、`Some("")` なら欠落を模擬)。
    pub visibility: Option<&'static str>,
    /// GraphQL `repository.isFork` (None なら既定 `Some(false)`、`Some(None)` なら欠落を模擬)。
    pub is_fork: Option<Option<bool>>,
    /// した merge (番号・方法・head)。
    pub merges: Vec<(u64, String, String)>,
    /// 作成したタグ (tag, commit)。
    pub created_tags: Vec<(String, String)>,
    /// 起動した workflow (workflow, ref)。
    pub dispatches: Vec<(String, String)>,
    /// workflow run (古い順)。
    pub workflow_runs: Vec<FakeWorkflowRun>,
    /// `gh pr merge` が落ちる文 (None なら通る)。
    pub merge_error: Option<String>,
    /// タグ作成 API が落ちる文 (None なら通る)。
    pub tag_error: Option<String>,
    /// `gh workflow run` が落ちる文 (None なら通る)。
    pub dispatch_error: Option<String>,
    /// `gh workflow run` が時間切れになる。
    pub dispatch_timeout: bool,
    /// `gh pr merge` が merge した直後に、道具の process が落ちる。
    pub crash_after_merge: bool,
    /// タグ ref 作成の直後に、道具の process が落ちる。
    pub crash_after_tag: bool,
    /// `gh workflow run` の直後に、道具の process が落ちる。
    pub crash_after_dispatch: bool,
    /// GraphQL が落ちる回数。
    pub graphql_errors: u32,
    /// hc の端末 (住所 → `hc get` の答え)。
    pub terminals: BTreeMap<String, Value>,
    /// `hc send` の (住所, 文)。
    pub sent: Vec<(String, String)>,
    /// `hc send` の途中で、道具の process が落ちる。
    pub crash_on_send: bool,
    /// `orca terminal show` の答え (`handle -> result.terminal`)。
    pub orca_terminals: BTreeMap<String, Value>,
    /// `orca worktree ps` の `result.worktrees` 配列。
    pub orca_worktrees_ps: Vec<Value>,
    /// `orca terminal show` が断るエラー `(code, message)` (None なら `orca_terminals` を参照)。
    pub orca_show_error: Option<(String, String)>,
    /// `orca worktree ps` が断るエラー `(code, message)` (None なら成功)。
    pub orca_ps_error: Option<(String, String)>,
    /// `orca terminal send` の (handle, text)。
    pub orca_sent: Vec<(String, String)>,
    /// `orca terminal send` が断るエラー `(code, message)` (None なら成功)。
    pub orca_send_error: Option<(String, String)>,
    /// `orca terminal send` の `result` 上書き (None なら既定の `turn_started` 成功応答)。
    /// `send.accepted == false` のときは実 CLI と同じく終了コード 1 で返す。
    pub orca_send_result: Option<Value>,
    /// `orca terminal send` の途中で、道具の process が落ちる。
    pub crash_on_orca_send: bool,
    /// `orca repo list` の登録 repo (`(id, canonicalKey)`。空なら既定で `("repo-1", "github.com/owner/demo-repo")`)。
    pub orca_repos: Option<Vec<(String, String)>>,
    /// `orca worktree create` の argv。
    pub orca_worktrees_created: Vec<Vec<String>>,
    /// `orca worktree set` の argv。
    pub orca_worktrees_set: Vec<Vec<String>>,
    /// `orca worktree list` の `result.worktrees` 配列。
    pub orca_worktrees_list: Vec<Value>,
    /// `orca terminal list --worktree <sel>` の答え (worktree id → `terminals` 配列)。
    pub orca_worktree_terminals: BTreeMap<String, Vec<Value>>,
    /// `orca worktree rm` の argv。
    pub orca_worktrees_removed: Vec<Vec<String>>,
    /// `orca worktree rm` が断るエラー (None なら成功)。
    pub orca_rm_error: Option<String>,
    /// `orca worktree create` が断るエラー (None なら成功)。
    pub orca_create_error: Option<String>,
    /// `orca worktree create` が時間切れになる。
    pub orca_create_timeout: bool,
    /// `orca worktree create` の直後に、道具の process が落ちる。
    pub crash_after_orca_create: bool,
    /// `hc run` の argv。
    pub runs: Vec<Vec<String>>,
    /// `hc exec` の argv。
    pub hc_exec_calls: Vec<Vec<String>>,
    /// `hc exec` が返す stdout (None なら既定の `"/remote/home/.local/state/pjp/mq/worker\n"`)。
    pub hc_exec_stdout: Option<String>,
    /// `hc exec` のコマンド失敗 stderr (Some なら code=1 で失敗を返す)。
    pub hc_exec_error: Option<String>,
    /// 使う CLI を探る `hc exec` の答え (HOME のほかの行。[`World::clis`])。
    pub probe: String,
    /// 名前付きの claude のアカウントと、それを探る `hc exec` の答え ([`World::account`])。
    pub accounts: BTreeMap<&'static str, String>,
    /// `hc run` が落ちる文 (None なら通る)。
    pub hc_run_error: Option<String>,
    /// 起こすとすぐ終わる CLI と、その終了コード。
    pub exits: BTreeMap<&'static str, i32>,
    /// 起こすとログインを求める CLI と、`hc get` がその様子を見せる残りの回数。
    pub signed_out: BTreeMap<&'static str, u32>,
    /// `hc kill` が落ちる文 (None なら通る)。
    pub hc_kill_error: Option<String>,
    /// `hc rm` の直後に、道具の process が落ちる。
    pub crash_after_hc_rm: bool,
    /// `hc label` が落ちる文 (None なら通る)。
    pub hc_label_error: Option<String>,
    /// `hc run` が時間切れになる。
    pub hc_run_timeout: bool,
    /// `hc run` の直後に、道具の process が落ちる。
    pub crash_after_hc_run: bool,
    /// `herdr-app do space.new` の引数 JSON。
    pub spaces_created: Vec<Value>,
    /// `herdr-app do space.close` の引数 JSON。
    pub spaces_closed: Vec<Value>,
    /// `herdr-app do space.new` が返す初期空シェルの端末 ID (`terminal` 欄。None なら省略)。
    pub space_new_terminal: Option<String>,
    /// 既定 `sp99` の `folder` 欄 (None なら省略)。
    pub space_folder: Option<String>,
    /// `doc.get` の `spaces` 配列の上書き (None なら `sp99` を動的構築)。
    pub appdoc_spaces: Option<Vec<Value>>,
    /// `doc.set` に渡された JSON。
    pub appdoc_set_calls: Vec<Value>,
    /// `herdr-app do space.new` が落ちる文 (None なら通る)。
    pub space_new_error: Option<String>,
    /// 使われている hc の端末の名前 (`hc run --name` が断る)。
    pub names: Vec<String>,
    /// 時刻 (始まりからの秒) が来たら、次に gh が打たれたときに起きること。
    pub later: Vec<(i64, Later)>,
    /// GraphQL に答える直前に起きること (道具が GitHub を読んでいる間の、ほかの process の動き)。
    pub during_read: Option<Box<dyn FnOnce()>>,
    /// `gh pr merge` を実行する直前に起きること (観測完了後・merge 実行直前のレース再現用)。
    pub before_merge: Option<BeforeMergeHook>,
    /// 使える CLI を探る `hc exec` に答える直前に起きること。
    pub during_probe: Option<Box<dyn FnOnce()>>,
    /// REST で作成した注釈つきタグ object (tag_sha -> commit_sha)。
    tag_objects: HashMap<String, String>,
    /// 今の GraphQL の問いに `checkSuites` があるか。
    asked_suites: bool,
    commits: u32,
    /// `hc run` で立った端末の数 (住所は t99 から順に)。
    started: u32,
}

/// `hc run` の argv が起こすエージェントの CLI か、名前付きの claude の launcher (`env` などを挟んでいても。無ければ空)。
pub fn worker_program(argv: &[String]) -> &str {
    argv.iter()
        .skip_while(|a| *a != "--")
        .filter_map(|a| a.rsplit('/').next())
        .find(|a| matches!(*a, "claude" | "agy" | "codex") || a.starts_with("claude-"))
        .unwrap_or_default()
}

/// 使える CLI を探る `hc exec` か。
fn is_probe(argv: &[String]) -> bool {
    argv.iter().any(|a| a.starts_with("printf 'home="))
}

/// 名前付きの claude のアカウントを探る `hc exec` なら、その名前。
fn probed_account(argv: &[String]) -> Option<&str> {
    argv.iter()
        .any(|a| a.contains("printf 'launcher="))
        .then(|| argv.last().map_or("", String::as_str))
}

fn no_such_terminal() -> Output {
    fail(
        3,
        r#"{"error":{"kind":"not_found","message":"no such terminal"}}"#,
    )
}

/// 後で起きること。
pub type Later = Box<dyn FnOnce(&mut State)>;

/// 偽の GitHub と hc。[`World::fake`] の Runner がこれに答えさせる。
#[derive(Clone, Default)]
pub struct World(Rc<RefCell<State>>);

impl World {
    pub fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.0.borrow_mut())
    }

    /// check の通った開いている PR を置く (head は `head` の SHA)。
    pub fn put(&self, number: u64, head: char) {
        self.with(|s| {
            let cur_base = s.current_head();
            s.prs.insert(
                number,
                FakePr {
                    title: format!("fix: pr {number}"),
                    head: sha(head),
                    head_tree: sha(head),
                    base_oid: Some(cur_base),
                    behind_base: false,
                    head_commit_oid: None,
                    head_parents: None,
                    head_parent_count: None,
                    state: "OPEN",
                    draft: false,
                    is_cross_repository: Some(false),
                    mergeable: "MERGEABLE",
                    merge_state: "CLEAN",
                    branch: format!("feat/{number}"),
                    author: None,
                    labels: Vec::new(),
                    labeled_events: Vec::new(),
                    force_pushed_at: None,
                    commit_pushed_at: Some(-600),
                    commit_committed_at: Some(-600),
                    files: vec!["src/a.rs".to_owned()],
                    check: "SUCCESS",
                    merge_commit: None,
                    merge_tree: None,
                    first_parent_oid: None,
                    first_parent_check: "SUCCESS",
                    merged_at: None,
                },
            );
        });
    }

    pub fn edit(&self, number: u64, f: impl FnOnce(&mut FakePr)) {
        self.with(|s| f(s.prs.get_mut(&number).expect("無い PR")));
    }

    /// 人が Web で merge する (`now` は始まりからの秒)。
    pub fn merge_by_hand(&self, number: u64, now: i64) -> String {
        self.with(|s| s.do_merge(number, now))
    }

    /// 始まりから `secs` 秒たったら `f` を起こす。
    pub fn later(&self, secs: i64, f: impl FnOnce(&mut State) + 'static) {
        self.with(|s| s.later.push((secs, Box::new(f))));
    }

    /// 送った文の宛先と文。
    pub fn sent(&self) -> Vec<(String, String)> {
        self.with(|s| s.sent.clone())
    }

    /// Orca へ `orca terminal send` で送った通知の `(handle, text)`。
    pub fn orca_sent(&self) -> Vec<(String, String)> {
        self.with(|s| s.orca_sent.clone())
    }

    /// エージェントの動いている Orca の端末 (`terminal show` と `worktree ps`) を置く。
    pub fn orca_terminal(&self, handle: &str, ticket: &str, state: &str) {
        let tab_id = format!("tab_{handle}");
        let leaf_id = format!("leaf_{handle}");
        let pane_key = format!("{tab_id}:{leaf_id}");
        let wt_id = format!("r0::/w/{handle}");
        self.with(|s| {
            s.orca_terminals.insert(
                handle.to_owned(),
                json!({
                    "handle": handle,
                    "worktreeId": wt_id,
                    "worktreePath": format!("/w/{handle}"),
                    "branch": "main",
                    "tabId": tab_id,
                    "leafId": leaf_id,
                    "connected": true,
                    "writable": true,
                    "orphaned": false,
                    "agentIdentity": "claude",
                    "verdict": "live",
                }),
            );
            s.orca_worktrees_ps
                .retain(|w| w["worktreeId"].as_str() != Some(wt_id.as_str()));
            s.orca_worktrees_ps.push(json!({
                "worktreeId": wt_id,
                "displayName": format!("{ticket} Orca ハブ"),
                "path": format!("/w/{handle}"),
                "agents": [{
                    "paneKey": pane_key,
                    "address": handle,
                    "state": state,
                    "agentType": "claude",
                }],
            }));
        });
    }

    /// Orca 端末のエージェント状態 (`worktree ps` の `agents[].state`) を替える。
    pub fn orca_agent(&self, handle: &str, state: &str) {
        self.with(|s| {
            for wt in &mut s.orca_worktrees_ps {
                if let Some(agents) = wt["agents"].as_array_mut() {
                    for ag in agents {
                        if ag["address"].as_str() == Some(handle) {
                            ag["state"] = json!(state);
                            return;
                        }
                    }
                }
            }
            panic!("無い Orca 端末: {handle}");
        });
    }

    /// エージェントの動いている hc の端末を置く。
    pub fn terminal(&self, address: &str, ticket: &str, role: &str) {
        self.with(|s| {
            s.terminals.insert(
                address.to_owned(),
                json!({
                    "address": address,
                    "state": "live",
                    "foreground": {"name": "claude", "argv": ["claude"]},
                    "status": {"app": "claude-code", "state": "idle"},
                    "labels": {"pjp.ticket": ticket, "pjp.role": role},
                }),
            );
        });
    }

    /// ワーカーを起こすマシンの CLI。None は入っていない、Some はログイン済みか。
    pub fn clis(&self, claude: Option<bool>, agy: Option<bool>, codex: Option<bool>) {
        let lines = [
            ("claude", "claude_login", claude),
            ("agy", "agy_auth", agy),
            ("codex", "codex_auth", codex),
        ]
        .into_iter()
        .filter_map(|(name, mark, login)| {
            let mark = if login? {
                format!("{mark}=1\n")
            } else {
                String::new()
            };
            Some(format!("{name}=/opt/bin/{name}\n{mark}"))
        })
        .collect();
        self.with(|s| s.probe = lines);
    }

    /// ワーカーを起こすマシンに、名前付きの claude のアカウントを置く (claude-account は無く、ログインの印だけで見分けるマシン)。
    pub fn account(&self, name: &'static str, signed_in: bool) {
        let login = if signed_in { "login=1\n" } else { "" };
        let found = format!("launcher=/opt/bin/claude-{name}\n{login}");
        self.with(|s| s.accounts.insert(name, found));
    }

    /// 名前付きの claude のアカウントはあるが、launcher が hc の core の PATH に無い。
    pub fn account_off_path(&self, name: &'static str) {
        let found = format!("launcher=\noffpath=/home/u/.nix-profile/bin/claude-{name}\nlogin=1\n");
        self.with(|s| s.accounts.insert(name, found));
    }

    /// 端末のエージェントの様子を替える (`hc get` の `status.state`。None は、様子を報せていない)。
    pub fn agent(&self, address: &str, state: Option<&str>) {
        self.with(|s| {
            s.terminals.get_mut(address).expect("無い端末")["status"]["state"] = json!(state);
        });
    }

    /// この世界に答えさせる Runner。
    pub fn fake(&self) -> Fake {
        let state = Rc::clone(&self.0);
        let clock: Rc<Cell<i64>> = Rc::default();
        let now = Rc::clone(&clock);
        let mut f = Fake::new(move |argv| State::answer(&state, argv, now.get()));
        f.clock = clock;
        f
    }

    /// `other` の後を続ける、別の process の Runner (同じ砂場と時計)。
    pub fn fake_after(&self, other: &Fake) -> Fake {
        let state = Rc::clone(&self.0);
        let now = Rc::clone(&other.clock);
        Fake::new(move |argv| State::answer(&state, argv, now.get())).beside(other)
    }
}

impl State {
    pub fn do_merge(&mut self, number: u64, now: i64) -> String {
        let prev_head = self.current_head();
        if !self.base_history.contains(&prev_head) {
            self.base_history.push(prev_head.clone());
        }
        self.commits += 1;
        let commit = format!("{:040x}", 0xc000 + self.commits);
        let p = self.prs.get_mut(&number).expect("無い PR");
        p.state = "MERGED";
        p.merge_commit = Some(commit.clone());
        if p.merge_tree.is_none() {
            p.merge_tree = Some(p.head_tree.clone());
        }
        if p.first_parent_oid.is_none() {
            p.first_parent_oid = Some(prev_head);
        }
        p.merged_at = Some(now);
        self.head_oid = commit.clone();
        self.head_committed_at = Some(now);
        self.base_history.push(commit.clone());
        commit
    }

    /// 既定 branch の先端に外部 commit を 1 つ進める (先行 merge / 直接 push の再現用)。
    pub fn advance_base(&mut self, oid: String, now: i64) {
        let prev = self.current_head();
        if !self.base_history.contains(&prev) {
            self.base_history.push(prev);
        }
        self.head_oid = oid.clone();
        self.head_committed_at = Some(now);
        if !self.base_history.contains(&oid) {
            self.base_history.push(oid);
        }
    }

    /// PR `number` に `update-branch` 相当の 2 親 merge commit を作成する。
    pub fn apply_update_branch(&mut self, number: u64, now: i64) -> String {
        let base_head = self.current_head();
        if !self.base_history.contains(&base_head) {
            self.base_history.push(base_head.clone());
        }
        self.commits += 1;
        let new_head = format!("{:040x}", 0x000b_0000 + self.commits);
        let post_check = self.update_branch_post_check;
        let p = self.prs.get_mut(&number).expect("無い PR");
        let old_head = p.head.clone();
        p.head = new_head.clone();
        p.head_tree = new_head.clone();
        p.head_commit_oid = Some(new_head.clone());
        p.head_parents = Some(vec![old_head, base_head.clone()]);
        p.head_parent_count = Some(2);
        p.base_oid = Some(base_head);
        p.behind_base = false;
        p.merge_state = "CLEAN";
        p.commit_pushed_at = Some(now);
        p.commit_committed_at = Some(now);
        if let Some(chk) = post_check {
            p.check = chk;
        }
        new_head
    }

    pub fn current_head(&self) -> String {
        if self.head_oid.is_empty() {
            sha('0')
        } else {
            self.head_oid.clone()
        }
    }

    /// 今ある merge の commit を全部含む版のタグを付ける。
    pub fn do_tag(&mut self, name: &str) {
        let all: Vec<String> = self
            .prs
            .values()
            .filter_map(|p| p.merge_commit.clone())
            .collect();
        self.commits += 1;
        let commit = format!("{:040x}", 0xf000 + self.commits);
        self.tags.insert(0, (name.to_owned(), commit, all));
    }

    /// `commit` の欄に、check と workflow の run を足す: `check` の状態の `ci / test` と、`workflow_runs` のうちこの commit のもの。run の job
    /// (check) は出さない。Actions でない app の suite は、check を 1 つも出さないまま、いつも QUEUED で混ざる。
    fn with_ci(&self, mut commit: Value, oid: &str, check: &str) -> Value {
        let ci = match check {
            "PENDING" => Some(("IN_PROGRESS", Value::Null)),
            "NONE" => None,
            "" => Some(("COMPLETED", json!("SUCCESS"))),
            done => Some(("COMPLETED", json!(done))),
        };
        let suite = |id: String, status: String, conclusion: Value, run: Value| json!({"id": id, "status": status, "conclusion": conclusion, "workflowRun": run});
        let run = |event: &str, number: usize, workflow: &str| {
            json!({"event": event, "runNumber": number,
                   "workflow": {"id": format!("WF_{workflow}"), "name": workflow}})
        };
        let mut checks = Vec::new();
        let mut suites = vec![suite(
            "CS_app".to_owned(),
            "QUEUED".to_owned(),
            Value::Null,
            Value::Null,
        )];
        if let Some((status, conclusion)) = ci {
            let of = run("pull_request", 1, "ci");
            checks.push(json!({
                "__typename": "CheckRun", "name": "test", "status": status, "conclusion": conclusion,
                "startedAt": iso(at(-600)), "completedAt": iso(at(-300)),
                "checkSuite": {"id": "CS_ci", "workflowRun": of},
            }));
            suites.push(suite("CS_ci".to_owned(), status.to_owned(), conclusion, of));
        }
        for (i, r) in self.workflow_runs.iter().enumerate() {
            if r.head_sha.as_deref() == Some(oid) {
                suites.push(suite(
                    format!("CS_{i}"),
                    r.status.to_ascii_uppercase(),
                    json!(r.conclusion.map(str::to_ascii_uppercase)),
                    run(&r.event, i + 2, &r.workflow),
                ));
            }
        }
        let page = json!({"hasNextPage": false});
        commit["statusCheckRollup"] = json!({"contexts": {"pageInfo": page, "nodes": checks}});
        // 問いに無い欄は、本物と同じく答えに出ない
        if self.asked_suites {
            commit["checkSuites"] = json!({"pageInfo": page, "nodes": suites});
        }
        commit
    }

    /// PR の最後の commit。
    fn last_commit_json(&self, p: &FakePr) -> Value {
        let commit_oid = p.head_commit_oid.as_deref().unwrap_or(&p.head);
        let default_parent = p.base_oid.clone().unwrap_or_else(|| sha('0'));
        let parents: Vec<String> = p
            .head_parents
            .clone()
            .unwrap_or_else(|| vec![default_parent]);
        let parent_count = p.head_parent_count.unwrap_or(parents.len() as u64);
        let parent_nodes: Vec<Value> = parents.iter().map(|oid| json!({"oid": oid})).collect();
        let commit = json!({
            "oid": commit_oid,
            "parents": {"totalCount": parent_count, "nodes": parent_nodes},
            "tree": {"oid": p.head_tree},
            "committedDate": p.commit_committed_at.map(|t| iso(at(t))),
            "pushedDate": p.commit_pushed_at.map(|t| iso(at(t))),
        });
        json!({"nodes": [{"commit": self.with_ci(commit, &p.head, p.check)}]})
    }

    fn author_json(author: &Option<(String, bool)>) -> Value {
        match author {
            Some((login, is_bot)) => json!({
                "__typename": if *is_bot { "Bot" } else { "User" },
                "login": login,
            }),
            None => Value::Null,
        }
    }

    fn timeline_json(p: &FakePr) -> Value {
        let mut nodes: Vec<Value> = p
            .labeled_events
            .iter()
            .map(|ev| {
                let actor = match &ev.actor {
                    Some((login, typename)) => json!({"__typename": typename, "login": login}),
                    None => Value::Null,
                };
                json!({
                    "__typename": "LabeledEvent",
                    "createdAt": iso(at(ev.created_at)),
                    "actor": actor,
                    "label": {"name": ev.label},
                })
            })
            .collect();
        if let Some(fp) = p.force_pushed_at {
            nodes.push(json!({
                "__typename": "HeadRefForcePushedEvent",
                "createdAt": iso(at(fp)),
            }));
        }
        json!({"nodes": nodes})
    }

    fn open_pr_json(&self, n: u64, p: &FakePr) -> Value {
        json!({
            "number": n,
            "url": format!("https://github.com/owner/demo-repo/pull/{n}"),
            "title": p.title,
            "isDraft": p.draft,
            "isCrossRepository": p.is_cross_repository,
            "baseRefName": "main",
            "baseRef": {"target": {"oid": self.current_head()}},
            "headRefName": p.branch,
            "headRefOid": p.head,
            "mergeable": p.mergeable,
            "mergeStateStatus": p.merge_state,
            "reviewDecision": null,
            "author": Self::author_json(&p.author),
            "labels": {"nodes": p.labels.iter().map(|l| json!({"name": l})).collect::<Vec<_>>()},
            "timelineItems": Self::timeline_json(p),
            "files": {"pageInfo": {"hasNextPage": false}, "nodes": p.files.iter().map(|f| json!({"path": f})).collect::<Vec<_>>()},
            "commits": self.last_commit_json(p),
        })
    }

    fn merged_pr_json(&self, n: u64, p: &FakePr) -> Value {
        let mc_oid = p.merge_commit.clone().unwrap_or_else(|| sha('c'));
        let mc_tree = p.merge_tree.clone().unwrap_or_else(|| p.head_tree.clone());
        let p1_oid = p.first_parent_oid.clone().unwrap_or_else(|| sha('0'));
        let parent = json!({"oid": p1_oid, "tree": {"oid": p1_oid}});
        json!({
            "number": n,
            "url": format!("https://github.com/owner/demo-repo/pull/{n}"),
            "title": p.title,
            "isCrossRepository": p.is_cross_repository,
            "baseRefName": "main",
            "headRefName": p.branch,
            "headRefOid": p.head,
            "mergedAt": p.merged_at.map(|t| iso(at(t))),
            "author": Self::author_json(&p.author),
            "labels": {"nodes": p.labels.iter().map(|l| json!({"name": l})).collect::<Vec<_>>()},
            "timelineItems": Self::timeline_json(p),
            "files": {"pageInfo": {"hasNextPage": false}, "nodes": p.files.iter().map(|f| json!({"path": f})).collect::<Vec<_>>()},
            "commits": self.last_commit_json(p),
            "mergeCommit": {
                "oid": mc_oid,
                "tree": {"oid": mc_tree},
                "parents": {"nodes": [self.with_ci(parent, &p1_oid, p.first_parent_check)]}
            }
        })
    }

    fn pr_json(&self, n: u64) -> Value {
        let Some(p) = self.prs.get(&n) else {
            return Value::Null;
        };
        json!({
            "number": n,
            "url": format!("https://github.com/owner/demo-repo/pull/{n}"),
            "title": p.title,
            "state": p.state,
            "isDraft": p.draft,
            "isCrossRepository": p.is_cross_repository,
            "baseRefName": "main",
            "baseRef": {"target": {"oid": self.current_head()}},
            "headRefName": p.branch,
            "headRefOid": p.head,
            "mergeable": if p.state == "OPEN" { p.mergeable } else { "UNKNOWN" },
            "mergeStateStatus": if p.state == "OPEN" { p.merge_state } else { "UNKNOWN" },
            "reviewDecision": null,
            "author": Self::author_json(&p.author),
            "mergedAt": p.merged_at.map(|t| iso(at(t))),
            "mergeCommit": p.merge_commit.as_ref().map(|c| json!({"oid": c})),
            "labels": {"nodes": p.labels.iter().map(|l| json!({"name": l})).collect::<Vec<_>>()},
            "timelineItems": Self::timeline_json(p),
            "commits": self.last_commit_json(p),
        })
    }

    fn graphql(&mut self, body: &str) -> Output {
        if self.graphql_errors > 0 {
            self.graphql_errors -= 1;
            return fail(1, "error connecting to api.github.com\n");
        }
        let v: Value = serde_json::from_str(body).expect("問いが JSON でない");
        let q = v["query"].as_str().expect("query が無い").to_owned();
        let mut repo = json!({});
        if q.contains("compare(headRef:") {
            let cur_head = self.current_head();
            for part in q.split("ref(qualifiedName:").skip(1).enumerate() {
                let (i, text) = part;
                let words: Vec<&str> = text.split('"').collect();
                let (qref, commit) = (words[1], words[3]);
                let (status, base_target) = if let Some(tag) = qref.strip_prefix("refs/tags/") {
                    let has = self
                        .tags
                        .iter()
                        .any(|(t, _, all)| t == tag && all.iter().any(|c| c == commit));
                    let tag_oid = self
                        .tags
                        .iter()
                        .find(|(t, _, _)| t == tag)
                        .map(|(_, c, _)| c.clone())
                        .unwrap_or_else(|| cur_head.clone());
                    (if has { "BEHIND" } else { "AHEAD" }, tag_oid)
                } else if qref.starts_with("refs/heads/") {
                    let st = if cur_head == commit {
                        "IDENTICAL"
                    } else if self.base_history.iter().any(|c| c == commit)
                        || self.prs.values().any(|p| {
                            p.state == "MERGED" && p.merge_commit.as_deref() == Some(commit)
                        })
                    {
                        "BEHIND"
                    } else if let Some(p) = self.prs.values().find(|p| p.head == commit) {
                        let up_to_date = !p.behind_base
                            && p.base_oid.as_deref().is_none_or(|b| b == cur_head.as_str());
                        if up_to_date { "AHEAD" } else { "DIVERGED" }
                    } else {
                        "DIVERGED"
                    };
                    (st, cur_head.clone())
                } else {
                    ("DIVERGED", cur_head.clone())
                };
                repo[format!("c{i}")] = json!({
                    "compare": {
                        "status": status,
                        "baseTarget": {"oid": base_target},
                        "headTarget": {"oid": commit},
                    }
                });
            }
            return ok(&json!({"data": {"repository": repo}}).to_string());
        }
        self.asked_suites = q.contains("checkSuites(first:");
        let tags: Vec<Value> = self
            .tags
            .iter()
            .map(|(name, commit, _)| json!({"name": name, "target": {"__typename": "Commit", "oid": commit}}))
            .collect();
        let releases: Vec<Value> = self
            .releases
            .iter()
            .map(|(tag_name, is_pre)| json!({"tagName": tag_name, "isDraft": false, "isPrerelease": is_pre}))
            .collect();
        let head_oid = self.current_head();
        let head = json!({"__typename": "Commit", "oid": head_oid, "tree": {"oid": head_oid},
                          "committedDate": self.head_committed_at.map(|t| iso(at(t)))});
        let head = self.with_ci(head, &head_oid, self.head_check);
        let config_json = match &self.raw_config_json {
            Some(raw) => raw.clone(),
            None => self
                .config
                .as_ref()
                .map_or(Value::Null, |c| json!({"text": c, "isTruncated": false})),
        };
        let visibility_json = match self.visibility {
            Some("") => Value::Null,
            Some(v) => json!(v),
            None => json!("PUBLIC"),
        };
        let is_fork_json = match self.is_fork {
            Some(None) => Value::Null,
            Some(Some(b)) => json!(b),
            None => json!(false),
        };
        repo = json!({
            "url": "https://github.com/owner/demo-repo",
            "visibility": visibility_json,
            "isFork": is_fork_json,
            "defaultBranchRef": {"name": "main", "target": head},
            "viewerDefaultMergeMethod": "SQUASH",
            "mergeCommitAllowed": true,
            "squashMergeAllowed": true,
            "rebaseMergeAllowed": true,
            "tags": {"nodes": tags},
            "versions": {"nodes": tags},
            "releases": {"nodes": releases},
            "open": {"nodes": self.prs.iter().filter(|(_, p)| p.state == "OPEN").map(|(n, p)| self.open_pr_json(*n, p)).collect::<Vec<_>>()},
            "recentMerged": {"nodes": self.prs.iter().filter(|(_, p)| p.state == "MERGED").map(|(n, p)| self.merged_pr_json(*n, p)).collect::<Vec<_>>()},
            "config": config_json,
        });
        let mut errors = Vec::new();
        for part in q.split("pr_").skip(1) {
            let n: u64 = part
                .split(':')
                .next()
                .and_then(|d| d.parse().ok())
                .expect("PR の番号");
            repo[format!("pr_{n}")] = self.pr_json(n);
            if !self.prs.contains_key(&n) {
                errors.push(json!({"type": "NOT_FOUND", "path": ["repository", format!("pr_{n}")], "message": "Could not resolve"}));
            }
        }
        let viewer_v = match self.viewer_login.as_deref() {
            Some("") => Value::Null,
            Some(login) => json!({"login": login}),
            None => json!({"login": "alice"}),
        };
        let mut v = json!({"data": {"viewer": viewer_v, "repository": repo}});
        if errors.is_empty() {
            return ok(&v.to_string());
        }
        v["errors"] = json!(errors);
        let mut out = fail(1, "gh: Could not resolve\n");
        out.stdout = v.to_string();
        out
    }

    fn answer(cell: &Rc<RefCell<State>>, argv: &[String], now: i64) -> Output {
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        if a[0] == "gh" {
            let due: Vec<Later> = {
                let mut s = cell.borrow_mut();
                let (due, rest) = std::mem::take(&mut s.later)
                    .into_iter()
                    .partition(|(at, _)| *at <= now);
                s.later = rest;
                due.into_iter().map(|(_, f)| f).collect()
            };
            for f in due {
                f(&mut cell.borrow_mut());
            }
        }
        if a.get(2) == Some(&"graphql") {
            // 借用を外してから起こす (閉包が World を触る)
            let during = cell.borrow_mut().during_read.take();
            if let Some(f) = during {
                f();
            }
        }
        if is_probe(argv) {
            let during = cell.borrow_mut().during_probe.take();
            if let Some(f) = during {
                f();
            }
        }
        let mut s = cell.borrow_mut();
        match a.as_slice() {
            ["gh", "api", "graphql", "--input", "-", body] => s.graphql(body),
            ["gh", "api", ep] if ep.contains("/git/ref/tags/") => {
                let tag = ep.rsplit("/git/ref/tags/").next().unwrap_or_default();
                match s.tags.iter().find(|(t, _, _)| t == tag) {
                    Some((_, commit, _)) => ok(&json!({
                        "ref": format!("refs/tags/{tag}"),
                        "object": {"type": "commit", "sha": commit},
                    })
                    .to_string()),
                    None => fail(1, "gh: Not Found (HTTP 404)\n"),
                }
            }
            ["gh", "api", ep] if ep.contains("/git/tags/") => {
                let tsha = ep.rsplit("/git/tags/").next().unwrap_or_default();
                match s.tag_objects.get(tsha) {
                    Some(commit) => {
                        ok(&json!({"object": {"type": "commit", "sha": commit}}).to_string())
                    }
                    None => fail(1, "gh: Not Found (HTTP 404)\n"),
                }
            }
            ["gh", "api", "--method", "PUT", ep, ..] if ep.ends_with("/update-branch") => {
                if s.update_branch_timeout {
                    return Output {
                        code: None,
                        stdout: String::new(),
                        stderr: String::new(),
                        timed_out: true,
                    };
                }
                if let Some(e) = &s.update_branch_error {
                    return fail(1, e);
                }
                let pr_num: u64 = ep
                    .strip_suffix("/update-branch")
                    .and_then(|rest| rest.rsplit('/').next())
                    .and_then(|n| n.parse().ok())
                    .expect("update-branch の PR 番号");
                let expected = a
                    .iter()
                    .find_map(|x| x.strip_prefix("expected_head_sha="))
                    .unwrap_or_default()
                    .to_owned();
                let Some(p) = s.prs.get(&pr_num) else {
                    return fail(1, "gh: Not Found (HTTP 404)\n");
                };
                if p.head != expected {
                    return fail(
                        1,
                        "gh: expected head sha didn't match current head ref (HTTP 422)\n",
                    );
                }
                if p.mergeable == "CONFLICTING" || p.merge_state == "DIRTY" {
                    return fail(1, "gh: merge conflict between base and head (HTTP 422)\n");
                }
                s.branch_updates_called.push((pr_num, expected));
                if !s.update_branch_defer_reflect {
                    s.apply_update_branch(pr_num, now);
                }
                if s.crash_after_update_branch {
                    s.crash_after_update_branch = false;
                    drop(s);
                    panic!("偽の落下: update-branch の直後");
                }
                ok(&json!({"message": "Updating pull request branch."}).to_string())
            }
            ["gh", "api", "--method", "POST", ep, ..] if ep.ends_with("/git/tags") => {
                if let Some(e) = &s.tag_error {
                    return fail(1, e);
                }
                let commit = a
                    .iter()
                    .find_map(|x| x.strip_prefix("object="))
                    .unwrap_or_default()
                    .to_owned();
                s.commits += 1;
                let tsha = format!("{:040x}", 0xd000 + s.commits);
                s.tag_objects.insert(tsha.clone(), commit);
                ok(&json!({"sha": tsha}).to_string())
            }
            ["gh", "api", "--method", "POST", ep, ..] if ep.ends_with("/git/refs") => {
                if let Some(e) = &s.tag_error {
                    return fail(1, e);
                }
                let ref_name = a
                    .iter()
                    .find_map(|x| x.strip_prefix("ref="))
                    .unwrap_or_default();
                let tag = ref_name.strip_prefix("refs/tags/").unwrap_or(ref_name);
                let tsha = a
                    .iter()
                    .find_map(|x| x.strip_prefix("sha="))
                    .unwrap_or_default();
                if s.tags.iter().any(|(t, _, _)| t == tag) {
                    return fail(1, "gh: Reference already exists (HTTP 422)\n");
                }
                let commit = s
                    .tag_objects
                    .get(tsha)
                    .cloned()
                    .unwrap_or_else(|| tsha.to_owned());
                let all: Vec<String> = s
                    .prs
                    .values()
                    .filter_map(|p| p.merge_commit.clone())
                    .collect();
                s.tags.insert(0, (tag.to_owned(), commit.clone(), all));
                s.created_tags.push((tag.to_owned(), commit));
                if s.crash_after_tag {
                    s.crash_after_tag = false;
                    drop(s);
                    panic!("偽の落下: タグ作成の直後");
                }
                ok(&json!({"ref": ref_name}).to_string())
            }
            ["gh", "workflow", "run", wf, "--repo", _, "--ref", git_ref] => {
                if s.dispatch_timeout {
                    return Output {
                        code: None,
                        stdout: String::new(),
                        stderr: String::new(),
                        timed_out: true,
                    };
                }
                if let Some(e) = &s.dispatch_error {
                    return fail(1, e);
                }
                s.dispatches.push(((*wf).to_owned(), (*git_ref).to_owned()));
                if s.crash_after_dispatch {
                    s.crash_after_dispatch = false;
                    drop(s);
                    panic!("偽の落下: workflow dispatch の直後");
                }
                ok("")
            }
            [
                "gh",
                "run",
                "list",
                "--repo",
                _,
                "--workflow",
                wf,
                "--limit",
                _,
                "--json",
                _,
            ] => {
                let items: Vec<Value> = s
                    .workflow_runs
                    .iter()
                    .filter(|r| r.workflow == *wf)
                    .map(|r| {
                        json!({
                            "workflowName": r.workflow,
                            "headBranch": r.head_branch,
                            "headSha": r.head_sha,
                            "event": r.event,
                            "status": r.status,
                            "conclusion": r.conclusion,
                            "createdAt": iso(at(r.created_at)),
                            "url": r.url,
                        })
                    })
                    .collect();
                ok(&json!(items).to_string())
            }
            [
                "gh",
                "pr",
                "merge",
                n,
                "--repo",
                _,
                method,
                "--match-head-commit",
                head,
            ] => {
                if let Some(f) = s.before_merge.take() {
                    f(&mut s);
                }
                let n: u64 = n.parse().unwrap();
                if let Some(e) = &s.merge_error {
                    return fail(1, e);
                }
                if s.prs[&n].head != *head {
                    return fail(
                        1,
                        "GraphQL: Head branch was modified. Review and try the merge again.",
                    );
                }
                s.merges.push((
                    n,
                    method.trim_start_matches("--").to_owned(),
                    (*head).to_owned(),
                ));
                s.do_merge(n, now);
                if s.crash_after_merge {
                    s.crash_after_merge = false;
                    drop(s);
                    panic!("偽の落下: merge の直後");
                }
                ok("")
            }
            ["gh", "pr", "edit", n, "--repo", _, "--add-label", label] => {
                if let Some(e) = &s.label_add_error {
                    return fail(1, e);
                }
                if s.missing_labels.contains(*label) {
                    return fail(1, &format!("label {label:?} not found\n"));
                }
                let n: u64 = n.parse().unwrap();
                let actor = match s.viewer_login.as_deref() {
                    Some("") => None,
                    Some(v) => Some((v.to_owned(), "User")),
                    None => Some(("alice".to_owned(), "User")),
                };
                let Some(p) = s.prs.get_mut(&n) else {
                    return fail(1, "GraphQL: Could not resolve to a PullRequest\n");
                };
                if !p.labels.iter().any(|l| l == label) {
                    p.labels.push((*label).to_owned());
                }
                p.labeled_events.push(FakeLabeledEvent {
                    label: (*label).to_owned(),
                    actor,
                    created_at: now,
                });
                s.added_labels.push((n, (*label).to_owned()));
                ok("")
            }
            ["gh", "pr", "edit", n, "--repo", _, "--remove-label", label] => {
                if let Some(e) = &s.label_remove_error {
                    return fail(1, e);
                }
                let n: u64 = n.parse().unwrap();
                let Some(p) = s.prs.get_mut(&n) else {
                    return fail(1, "GraphQL: Could not resolve to a PullRequest\n");
                };
                let before = p.labels.len();
                p.labels.retain(|l| l != label);
                if p.labels.len() == before {
                    return fail(1, &format!("label {label:?} not found on pull request\n"));
                }
                s.removed_labels.push((n, (*label).to_owned()));
                ok("")
            }
            ["gh", "label", "create", label, "--repo", _, ..] => {
                if let Some(e) = &s.label_create_error {
                    return fail(1, e);
                }
                s.missing_labels.remove(*label);
                s.created_labels.push((*label).to_owned());
                ok("")
            }
            ["gh", "pr", "view", n, "--repo", _, "--json", _] => {
                let n: u64 = n.parse().unwrap();
                match s.prs.get(&n) {
                    None => fail(1, "GraphQL: Could not resolve to a PullRequest\n"),
                    Some(p) => ok(&json!({
                        "number": n,
                        "state": p.state,
                        "headRefOid": p.head,
                        "url": format!("https://github.com/owner/demo-repo/pull/{n}"),
                        "mergeCommit": p.merge_commit.as_ref().map(|c| json!({"oid": c})),
                    })
                    .to_string()),
                }
            }
            ["hc", "get", addr, "--json"] => match s.terminals.get(*addr).cloned() {
                Some(mut t) => {
                    let program = t["program"].as_str().unwrap_or_default();
                    if let Some(left) = s.signed_out.get_mut(program)
                        && *left > 0
                        && t["state"] == "live"
                    {
                        *left -= 1;
                        t["status"] = json!({"state": "blocked", "kind": "auth"});
                    }
                    ok(&t.to_string())
                }
                None => no_such_terminal(),
            },
            ["hc", "kill", addr, "--json"] => {
                if let Some(e) = &s.hc_kill_error {
                    let e = json!({"error": {"kind": "failed", "message": e}});
                    return fail(1, &e.to_string());
                }
                let Some(t) = s.terminals.get_mut(*addr) else {
                    return no_such_terminal();
                };
                t["state"] = json!("finished");
                t["reason"] = json!("killed");
                t["status"] = Value::Null;
                ok("{}")
            }
            ["hc", "wait", _, "--timeout", _, "--json"] => ok("{}"),
            ["hc", "rm", addr, "--json"] => {
                match s.terminals.get(*addr).map(|t| t["state"] == "live") {
                    None => return no_such_terminal(),
                    Some(true) => {
                        return fail(1, r#"{"error":{"kind":"live","message":"still running"}}"#);
                    }
                    Some(false) => s.terminals.remove(*addr),
                };
                if s.crash_after_hc_rm {
                    s.crash_after_hc_rm = false;
                    drop(s);
                    panic!("偽の落下: hc rm の直後");
                }
                ok("{}")
            }
            ["hc", "ls", "--json"] => {
                let live: Vec<Value> = s
                    .terminals
                    .values()
                    .filter(|t| t["state"] == "live")
                    .cloned()
                    .collect();
                ok(&json!({"terminals": live}).to_string())
            }
            ["hc", "ls", "--json", "--all"] | ["hc", "ls", "--all", "--json"] => {
                let all: Vec<Value> = s.terminals.values().cloned().collect();
                ok(&json!({"terminals": all}).to_string())
            }
            // core の doc herdr-app (space と、その中の端末)
            ["hc", "connect", request] if request.contains("\"doc.get\"") => {
                let spaces = match &s.appdoc_spaces {
                    Some(custom) => json!(custom),
                    None => {
                        let panes: Vec<Value> = s
                            .terminals
                            .iter()
                            .filter(|(_, t)| t["labels"]["herdr.space"] == "sp99")
                            .map(|(addr, _)| {
                                let local = addr.rsplit('/').next().unwrap_or(addr);
                                json!({"type": "block", "content": {"terminal": local}})
                            })
                            .collect();
                        let mut sp = json!({"id": "sp99", "tabs": [{"id": "tb99", "root": {"children": panes}}]});
                        if let Some(folder) = &s.space_folder {
                            sp["folder"] = json!(folder);
                        }
                        json!([sp])
                    }
                };
                let doc = json!({"value": {"spaces": spaces}, "version": 3});
                ok(&json!({"jsonrpc": "2.0", "id": 1, "result": doc}).to_string())
            }
            ["hc", "connect", request] if request.contains("\"doc.set\"") => {
                let req: Value = serde_json::from_str(request).unwrap_or(Value::Null);
                if let Some(arr) = req["params"]["value"]["spaces"].as_array() {
                    s.appdoc_spaces = Some(arr.clone());
                }
                s.appdoc_set_calls.push(req);
                ok(&json!({"jsonrpc": "2.0", "id": 1, "result": {"version": 4}}).to_string())
            }
            ["hc", "label", addr, pairs @ .., "--json"] => {
                if let Some(e) = &s.hc_label_error {
                    return fail(
                        1,
                        &json!({"error": {"kind": "failed", "message": e}}).to_string(),
                    );
                }
                let Some(term) = s.terminals.get_mut(*addr) else {
                    return fail(
                        3,
                        r#"{"error":{"kind":"not_found","message":"no such terminal"}}"#,
                    );
                };
                if let Some(labels) = term["labels"].as_object_mut() {
                    for pair in pairs {
                        if let Some((k, v)) = pair.split_once('=') {
                            if v.is_empty() {
                                labels.remove(k);
                            } else {
                                labels.insert(k.to_owned(), Value::String(v.to_owned()));
                            }
                        }
                    }
                }
                ok("{}")
            }
            ["hc", "send", "--json", addr, "--", text] => {
                s.sent.push(((*addr).to_owned(), (*text).to_owned()));
                if s.crash_on_send {
                    s.crash_on_send = false;
                    drop(s);
                    panic!("偽の落下: 送っている途中");
                }
                ok(r#"{"started":true,"status":"working","turn":1}"#)
            }
            ["hc", "read", _, "--lines", "0", "--json"] => ok(r#"{"text":"❯ ","complete":true}"#),
            ["hc", "server", "status", "--json"] => ok(r#"{"pid":1,"version":"0.1.23"}"#),
            ["hc", "exec", "--json", ..] => {
                s.hc_exec_calls.push(argv.to_vec());
                if let Some(e) = &s.hc_exec_error {
                    let b64_err = b64_encode(e.as_bytes());
                    return ok(
                        &json!({"code": 1, "stdout": "", "stderr": b64_err, "timed_out": false})
                            .to_string(),
                    );
                }
                let stdout = if is_probe(argv) {
                    format!("home=/home/u\n{}", s.probe)
                } else if let Some(name) = probed_account(argv) {
                    let found = s.accounts.get(name).cloned();
                    found.unwrap_or_else(|| "launcher=\n".to_owned())
                } else {
                    s.hc_exec_stdout
                        .clone()
                        .unwrap_or_else(|| "/remote/home/.local/state/pjp/mq/worker\n".to_owned())
                };
                let b64_out = b64_encode(stdout.as_bytes());
                ok(
                    &json!({"code": 0, "stdout": b64_out, "stderr": "", "timed_out": false})
                        .to_string(),
                )
            }
            ["hc", "run", ..] => {
                s.runs.push(argv.to_vec());
                if s.hc_run_timeout {
                    return Output {
                        code: None,
                        stdout: String::new(),
                        stderr: String::new(),
                        timed_out: true,
                    };
                }
                if let Some(e) = &s.hc_run_error {
                    return fail(
                        1,
                        &json!({"error": {"kind": "failed", "message": e}}).to_string(),
                    );
                }
                let after = |key: &str| a.iter().position(|x| *x == key).map(|i| a[i + 1]);
                let name = after("--name");
                if name.is_some_and(|n| s.names.iter().any(|x| x == n)) {
                    return fail(
                        1,
                        r#"{"error":{"kind":"name_taken","message":"a live terminal is already named"}}"#,
                    );
                }
                if s.crash_after_hc_run {
                    s.crash_after_hc_run = false;
                    drop(s);
                    panic!("偽の落下: hc run の直後");
                }
                let labels: serde_json::Map<String, Value> = a
                    .windows(2)
                    .filter(|p| p[0] == "--label")
                    .filter_map(|p| p[1].split_once('='))
                    .map(|(k, v)| (k.to_owned(), json!(v)))
                    .collect();
                let on = after("--on").map_or_else(String::new, |m| format!("{m}/"));
                let address = format!("{on}t{}", 99 + s.started);
                s.started += 1;
                let program = worker_program(argv);
                let exit = s.exits.get(program).copied();
                let term = json!({
                    "address": address,
                    "name": name,
                    "state": if exit.is_some() { "finished" } else { "live" },
                    "reason": exit.map(|_| "exited"),
                    "exit_code": exit,
                    "program": program,
                    "status": exit.is_none().then(|| json!({"state": "working"})),
                    "labels": labels,
                });
                s.terminals.insert(address.clone(), term);
                ok(&json!({"address": address}).to_string())
            }
            ["herdr-app", "commands"] => ok(
                r#"[{"name":"space.new","args":[{"name":"name","required":false},{"name":"folder","required":false},{"name":"machine","required":false},{"name":"focus","required":false}]}]"#,
            ),
            ["herdr-app", "do", "space.new", body] => {
                let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
                if let Some(e) = &s.space_new_error {
                    return ok(&json!({"error": e}).to_string());
                }
                s.spaces_created.push(v);
                let mut res = json!({"space": "sp99", "tab": "tb99"});
                if let Some(init) = &s.space_new_terminal {
                    res["terminal"] = json!(init);
                }
                ok(&res.to_string())
            }
            ["herdr-app", "do", "space.close", body] => {
                let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
                s.spaces_closed.push(v);
                ok(r#"{"ok":true}"#)
            }
            ["gh", "auth", "status", ..] => ok(""),
            [bin, "repo", "list", ..] if bin.ends_with("orca") || bin.ends_with("orca.exe") => {
                let repos: Vec<Value> = match &s.orca_repos {
                    Some(list) => list
                        .iter()
                        .map(|(id, key)| {
                            json!({
                                "id": id,
                                "displayName": key.rsplit('/').next().unwrap_or(key),
                                "gitRemoteIdentity": {"canonicalKey": key},
                            })
                        })
                        .collect(),
                    None => vec![json!({
                        "id": "repo-1",
                        "displayName": "demo-repo",
                        "gitRemoteIdentity": {"canonicalKey": "github.com/owner/demo-repo"},
                    })],
                };
                ok(&json!({"ok": true, "result": {"repos": repos}}).to_string())
            }
            [bin, "worktree", "create", ..]
                if bin.ends_with("orca") || bin.ends_with("orca.exe") =>
            {
                s.orca_worktrees_created.push(argv.to_vec());
                if s.orca_create_timeout {
                    return Output {
                        code: None,
                        stdout: String::new(),
                        stderr: String::new(),
                        timed_out: true,
                    };
                }
                if let Some(e) = &s.orca_create_error {
                    let mut out = fail(1, "");
                    out.stdout = json!({
                        "ok": false,
                        "error": {"code": "CREATE_FAILED", "message": e}
                    })
                    .to_string();
                    return out;
                }
                if s.crash_after_orca_create {
                    s.crash_after_orca_create = false;
                    drop(s);
                    panic!("偽の落下: orca worktree create の直後");
                }
                let wt_name = a
                    .iter()
                    .position(|x| *x == "--name")
                    .and_then(|i| a.get(i + 1))
                    .copied()
                    .unwrap_or("pjp-mq-rel")
                    .to_owned();
                if !s
                    .orca_worktrees_list
                    .iter()
                    .any(|w| w["id"].as_str() == Some("repo-1::/w/rel1"))
                {
                    s.orca_worktrees_list.push(json!({
                        "id": "repo-1::/w/rel1",
                        "repoId": "repo-1",
                        "name": wt_name,
                        "path": "/w/rel1",
                        "isMainWorktree": false,
                    }));
                }
                s.orca_worktree_terminals
                    .entry("repo-1::/w/rel1".to_owned())
                    .or_insert_with(|| vec![json!({"handle": "term_rel"})]);
                ok(&json!({
                    "ok": true,
                    "result": {
                        "worktree": {
                            "id": "repo-1::/w/rel1",
                            "path": "/w/rel1",
                            "branch": "refs/heads/pjp-mq-rel"
                        },
                        "launch": {
                            "outcome": {"handle": "term_rel"},
                            "prompt": {"outcome": "journaled"}
                        }
                    }
                })
                .to_string())
            }
            [bin, "worktree", "set", ..] if bin.ends_with("orca") || bin.ends_with("orca.exe") => {
                s.orca_worktrees_set.push(argv.to_vec());
                let arg = |flag: &str| {
                    a.iter()
                        .position(|x| *x == flag)
                        .and_then(|i| a.get(i + 1))
                        .copied()
                };
                if let Some(sel) = arg("--worktree") {
                    let wid = sel.strip_prefix("id:").unwrap_or(sel);
                    if let Some(wt) = s
                        .orca_worktrees_list
                        .iter_mut()
                        .find(|w| w["id"].as_str() == Some(wid))
                    {
                        if let Some(dn) = arg("--display-name") {
                            wt["displayName"] = json!(dn);
                        }
                        if let Some(cm) = arg("--comment") {
                            wt["comment"] = json!(cm);
                        }
                    }
                }
                ok(&json!({"ok": true, "result": {}}).to_string())
            }
            [bin, "worktree", "list", ..] if bin.ends_with("orca") || bin.ends_with("orca.exe") => {
                ok(
                    &json!({"ok": true, "result": {"worktrees": s.orca_worktrees_list}})
                        .to_string(),
                )
            }
            [bin, "terminal", "list", ..] if bin.ends_with("orca") || bin.ends_with("orca.exe") => {
                let sel = a
                    .iter()
                    .position(|x| *x == "--worktree")
                    .and_then(|i| a.get(i + 1))
                    .copied()
                    .unwrap_or_default();
                let wid = sel.strip_prefix("id:").unwrap_or(sel);
                let terms = s
                    .orca_worktree_terminals
                    .get(wid)
                    .cloned()
                    .unwrap_or_default();
                ok(&json!({"ok": true, "result": {"terminals": terms}}).to_string())
            }
            [bin, "worktree", "rm", ..] if bin.ends_with("orca") || bin.ends_with("orca.exe") => {
                s.orca_worktrees_removed.push(argv.to_vec());
                if let Some(e) = &s.orca_rm_error {
                    let mut out = fail(1, "");
                    out.stdout = json!({
                        "ok": false,
                        "error": {"code": "RM_FAILED", "message": e}
                    })
                    .to_string();
                    return out;
                }
                let sel = a
                    .iter()
                    .position(|x| *x == "--worktree")
                    .and_then(|i| a.get(i + 1))
                    .copied()
                    .unwrap_or_default();
                let wid = sel.strip_prefix("id:").unwrap_or(sel);
                s.orca_worktrees_list
                    .retain(|w| w["id"].as_str() != Some(wid));
                s.orca_worktrees_ps
                    .retain(|w| w["worktreeId"].as_str() != Some(wid));
                s.orca_worktree_terminals.remove(wid);
                ok(&json!({"ok": true, "result": {"removed": true}}).to_string())
            }
            [bin, "terminal", "show", ..] if bin.ends_with("orca") || bin.ends_with("orca.exe") => {
                let handle = a
                    .iter()
                    .position(|x| *x == "--terminal")
                    .and_then(|i| a.get(i + 1))
                    .copied()
                    .unwrap_or_default();
                if let Some((code, msg)) = &s.orca_show_error {
                    let mut out = fail(1, "");
                    out.stdout = json!({
                        "ok": false,
                        "error": {"code": code, "message": msg}
                    })
                    .to_string();
                    return out;
                }
                match s.orca_terminals.get(handle) {
                    Some(t) => ok(&json!({"ok": true, "result": {"terminal": t}}).to_string()),
                    None => {
                        let mut out = fail(1, "");
                        out.stdout = json!({
                            "ok": false,
                            "error": {"code": "terminal_not_found", "message": "terminal not found"}
                        })
                        .to_string();
                        out
                    }
                }
            }
            [bin, "worktree", "ps", ..] if bin.ends_with("orca") || bin.ends_with("orca.exe") => {
                if let Some((code, msg)) = &s.orca_ps_error {
                    let mut out = fail(1, "");
                    out.stdout = json!({
                        "ok": false,
                        "error": {"code": code, "message": msg}
                    })
                    .to_string();
                    return out;
                }
                ok(&json!({"ok": true, "result": {"worktrees": s.orca_worktrees_ps}}).to_string())
            }
            [bin, "terminal", "send", ..] if bin.ends_with("orca") || bin.ends_with("orca.exe") => {
                let arg = |flag: &str| {
                    a.iter()
                        .position(|x| *x == flag)
                        .and_then(|i| a.get(i + 1))
                        .copied()
                        .unwrap_or_default()
                        .to_owned()
                };
                if let Some((code, msg)) = &s.orca_send_error {
                    let mut out = fail(1, "");
                    out.stdout = json!({
                        "ok": false,
                        "error": {"code": code, "message": msg}
                    })
                    .to_string();
                    return out;
                }
                let handle = arg("--terminal");
                let text = arg("--text");
                if let Some(res) = &s.orca_send_result
                    && res["send"]["accepted"] == Value::Bool(false)
                {
                    let mut out = fail(1, "");
                    out.stdout = json!({"ok": true, "result": res}).to_string();
                    return out;
                }
                s.orca_sent.push((handle.clone(), text.clone()));
                if s.crash_on_orca_send {
                    s.crash_on_orca_send = false;
                    drop(s);
                    panic!("偽の落下: Orca 送信の途中");
                }
                let result = s.orca_send_result.clone().unwrap_or_else(|| {
                    json!({
                        "send": {
                            "handle": handle,
                            "accepted": true,
                            "bytesWritten": text.len(),
                            "prompt": {
                                "requestId": "req_1",
                                "stages": ["input_accepted", "turn_started"],
                                "provider": "claude",
                                "observation": "supported"
                            }
                        }
                    })
                });
                ok(&json!({"ok": true, "result": result}).to_string())
            }
            ["git", ..] => fail(1, ""),
            _ => fail(127, &format!("偽物が知らないコマンド: {}", a.join(" "))),
        }
    }
}

/// テスト用の最小 RFC 4648 base64 エンコーダ (`hc exec --json` 模擬用)。
fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(TABLE[((n >> 18) & 0x3f) as usize]));
        out.push(char::from(TABLE[((n >> 12) & 0x3f) as usize]));
        if chunk.len() > 1 {
            out.push(char::from(TABLE[((n >> 6) & 0x3f) as usize]));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE[(n & 0x3f) as usize]));
        } else {
            out.push('=');
        }
    }
    out
}
