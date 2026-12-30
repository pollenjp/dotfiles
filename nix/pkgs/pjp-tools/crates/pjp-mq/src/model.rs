//! 中央調停の値: repo の名前・依頼 (intent)・占有札・遮断器・見せる写し (view)・設定。手元のファイルの形 (JSON・TOML) もここで決める。
//!
//! 知らせの形 ([`OutboxEvent`]・[`CallerInfo`]) は、hook (`pjp mark hook prompt`) も読むので pjp-hc-child の
//! [`pjp_hc_child::mqbox`] にある。

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use pjp_core::agent_level::AgentLevel;
use pjp_core::time::{Timestamp, parse_time};
use pjp_core::{Error, Result};
use pjp_hc_child::child::Account;
use serde_json::{Value, json};

pub use pjp_hc_child::mqbox::{
    CallerInfo, EventKind, OutboxEvent, SCHEMA, check_schema, iso, str_list,
};

/// 日本時間の日付 (`YYYY-MM-DD`)。
pub fn jst_date(now: Timestamp) -> String {
    let d = now.to_jst();
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

/// host を省いたときの host。
pub const GITHUB: &str = "github.com";

/// `pjp mq wait` の終了コード (呼ぶ側の skill が読む契約)。
pub mod wait_code {
    /// merge された・release された。
    pub const DONE: u8 = 0;
    /// PR を直す。
    pub const NEEDS_FIX: u8 = 20;
    /// 承認の後に head が替わった (聞き直す)。
    pub const STALE_APPROVAL: u8 = 21;
    /// GitHub の決まりで進めない。
    pub const BLOCKED: u8 = 22;
    /// 人の判断が要る。
    pub const ESCALATED: u8 = 23;
    /// 依頼が終わった (期限切れ・取り消し・PR が閉じた)。
    pub const CLOSED: u8 = 24;
    /// この会話が release する番。
    pub const RELEASE_TURN: u8 = 30;
    /// この会話が merge する番。
    pub const MERGE_TURN: u8 = 31;
    /// 何も起きないまま待ちの時間が過ぎた。
    pub const TIMEOUT: u8 = 124;
}

/// 出来事 1 件の終了コード。
pub fn exit_code(kind: EventKind) -> u8 {
    match kind {
        EventKind::Merged | EventKind::Released => wait_code::DONE,
        EventKind::NeedsFix => wait_code::NEEDS_FIX,
        EventKind::StaleApproval => wait_code::STALE_APPROVAL,
        EventKind::Blocked => wait_code::BLOCKED,
        EventKind::Escalated => wait_code::ESCALATED,
        EventKind::Expired | EventKind::Canceled | EventKind::Withdrawn => wait_code::CLOSED,
        EventKind::ReleaseTurn => wait_code::RELEASE_TURN,
        EventKind::MergeTurn => wait_code::MERGE_TURN,
    }
}

/// 一度に届いた出来事の終了コード: 番 (札の期限が動いている) → 直すもの → 済んだもの、の順に 1 つ選ぶ。
pub fn exit_code_of(kinds: impl IntoIterator<Item = EventKind>) -> u8 {
    const ORDER: [u8; 8] = [
        wait_code::RELEASE_TURN,
        wait_code::MERGE_TURN,
        wait_code::ESCALATED,
        wait_code::NEEDS_FIX,
        wait_code::STALE_APPROVAL,
        wait_code::BLOCKED,
        wait_code::CLOSED,
        wait_code::DONE,
    ];
    kinds
        .into_iter()
        .map(exit_code)
        .min_by_key(|c| ORDER.iter().position(|o| o == c))
        .unwrap_or(wait_code::DONE)
}

/// repo の公開範囲。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RepoVisibility {
    Public,
    Private,
    Internal,
}

impl RepoVisibility {
    pub const ALL: [RepoVisibility; 3] = [
        RepoVisibility::Public,
        RepoVisibility::Private,
        RepoVisibility::Internal,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RepoVisibility::Public => "public",
            RepoVisibility::Private => "private",
            RepoVisibility::Internal => "internal",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }

    pub fn from_graphql(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|v| v.name().eq_ignore_ascii_case(name))
    }
}

/// GitHub から観測した repo の属性 (`[[defaults]]` のフィルタに使う。欠落時は None)。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RepoMeta {
    pub visibility: Option<RepoVisibility>,
    pub is_fork: Option<bool>,
}

/// 既定 branch の `.pjp/mq.toml` の観測結果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum RepoConfigSource {
    /// ファイルが存在しない (`config` が null)。
    #[default]
    Absent,
    /// 通常ファイル (Blob) として存在し、本文が読めた (空文字列も含む)。
    Present(String),
    /// `config` が null でないが Blob テキストとして読めない (Tree・Submodule・バイナリ等)。
    InvalidObject,
}

/// repo の名前 (`host/owner/repo`)。GitHub は大文字小文字を区別しないので、小文字にそろえて持つ。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepoKey {
    host: String,
    owner: String,
    name: String,
}

impl RepoKey {
    fn clean_part(s: &str) -> Option<String> {
        let ok = !s.is_empty()
            && s.len() <= 100
            && s != "."
            && s != ".."
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        ok.then(|| s.to_ascii_lowercase())
    }

    fn clean_host(host: &str) -> Option<String> {
        let host_ok = host.contains('.')
            && !host.starts_with('.')
            && !host.ends_with('.')
            && !host.contains("..")
            && !host.contains('_');
        Self::clean_part(host).filter(|_| host_ok)
    }

    /// `owner/repo` (host は github.com) か `host/owner/repo`。
    pub fn parse(text: &str) -> Result<Self> {
        let bad = || {
            Error::config(format!(
                "repo の名前として読めません: {text:?} (owner/repo か host/owner/repo の形)"
            ))
        };
        let parts: Vec<&str> = text.trim().split('/').collect();
        let (host, owner, name) = match parts.as_slice() {
            [owner, name] => (GITHUB, *owner, *name),
            [host, owner, name] => (*host, *owner, *name),
            _ => return Err(bad()),
        };
        match (
            Self::clean_host(host),
            Self::clean_part(owner),
            Self::clean_part(name),
        ) {
            (Some(host), Some(owner), Some(name)) => Ok(Self { host, owner, name }),
            _ => Err(bad()),
        }
    }

    /// git の remote か GitHub のページの URL から (`https://…`・`ssh://…`・`git@host:owner/repo.git`)。後ろの `/pull/12` などは見ない。
    pub fn from_url(url: &str) -> Option<Self> {
        let rest = match url.trim().split_once("://") {
            Some((_, rest)) => rest.to_owned(),
            // scp の形 (`git@host:owner/repo`)
            None => {
                let (host, path) = url.trim().split_once(':')?;
                format!("{host}/{path}")
            }
        };
        let mut parts = rest.split('/').filter(|p| !p.is_empty());
        let host = parts.next()?;
        let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
        let host = host.split_once(':').map_or(host, |(h, _)| h);
        let (owner, name) = (parts.next()?, parts.next()?);
        let name = name.strip_suffix(".git").unwrap_or(name);
        Self::parse(&format!("{host}/{owner}/{name}")).ok()
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// `host/owner/repo`。
    pub fn slug(&self) -> String {
        format!("{}/{}/{}", self.host, self.owner, self.name)
    }

    /// `root/<host>/<owner>/<repo>`。
    pub fn dir(&self, root: &Path) -> PathBuf {
        root.join(&self.host).join(&self.owner).join(&self.name)
    }
}

/// gh の `--repo` に渡せる短い形 (github.com なら `owner/repo`)。
impl fmt::Display for RepoKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.host != GITHUB {
            write!(f, "{}/", self.host)?;
        }
        write!(f, "{}/{}", self.owner, self.name)
    }
}

/// merge の方法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMethod {
    Merge,
    Squash,
    Rebase,
}

impl MergeMethod {
    pub const ALL: [MergeMethod; 3] =
        [MergeMethod::Merge, MergeMethod::Squash, MergeMethod::Rebase];

    /// 設定と gh の flag の名前。
    pub fn name(self) -> &'static str {
        match self {
            MergeMethod::Merge => "merge",
            MergeMethod::Squash => "squash",
            MergeMethod::Rebase => "rebase",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}

/// release の出し方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseMode {
    /// ほかの release の依頼とまとめて 1 回で出す。
    Train,
    /// 待たずに単独で出す (出し終えるまで、後から承認された PR を入れない)。
    Now,
}

impl ReleaseMode {
    pub fn name(self) -> &'static str {
        match self {
            ReleaseMode::Train => "train",
            ReleaseMode::Now => "now",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [ReleaseMode::Train, ReleaseMode::Now]
            .into_iter()
            .find(|m| m.name() == name)
    }
}

/// 上げてよい版の段の上限 (小さい順)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Patch,
    Minor,
    Major,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Patch, Level::Minor, Level::Major];

    pub fn name(self) -> &'static str {
        match self {
            Level::Patch => "patch",
            Level::Minor => "minor",
            Level::Major => "major",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == name)
    }
}

/// 依頼の中身。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// PR を、承認したときの head のまま merge する。
    Merge {
        pr: u64,
        head: String,
        method: Option<MergeMethod>,
        expires_at: Timestamp,
    },
    /// `requires` の PR が全部 merge された後に release する。
    Release {
        requires: Vec<u64>,
        mode: ReleaseMode,
        /// 承認された版の段の上限 (None は、問いで決めた版のとおり)。
        max_level: Option<Level>,
        expires_at: Timestamp,
    },
    /// 前の依頼を取り消す。
    Cancel { intent_ids: Vec<String> },
    /// 今待っているまとめの release を、待ち時間を置かずに出す。
    Flush,
}

/// 依頼 1 件 (`intents.jsonl` の 1 行)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentRecord {
    pub id: String,
    pub at: Timestamp,
    pub caller: CallerInfo,
    /// ユーザーの承認の字 (控えるだけで、決めるのには使わない)。
    pub evidence: Option<String>,
    pub intent: Intent,
}

impl IntentRecord {
    pub fn to_json(&self, repo: &RepoKey) -> Value {
        let mut v = json!({
            "schema": SCHEMA,
            "id": self.id,
            "at": iso(self.at),
            "repo": repo.slug(),
        });
        match &self.intent {
            Intent::Merge {
                pr,
                head,
                method,
                expires_at,
            } => {
                v["kind"] = json!("merge");
                v["pr"] = json!(pr);
                v["head"] = json!(head);
                if let Some(m) = method {
                    v["method"] = json!(m.name());
                }
                v["expires_at"] = json!(iso(*expires_at));
            }
            Intent::Release {
                requires,
                mode,
                max_level,
                expires_at,
            } => {
                v["kind"] = json!("release");
                v["requires"] = json!(requires);
                v["mode"] = json!(mode.name());
                if let Some(l) = max_level {
                    v["max_level"] = json!(l.name());
                }
                v["expires_at"] = json!(iso(*expires_at));
            }
            Intent::Cancel { intent_ids } => {
                v["kind"] = json!("cancel");
                v["intent_ids"] = json!(intent_ids);
            }
            Intent::Flush => v["kind"] = json!("flush"),
        }
        v["caller"] = self.caller.to_json();
        if let Some(e) = &self.evidence {
            v["evidence"] = json!(e);
        }
        v
    }

    /// 形の合わない行は None (承認として扱わない)。
    pub fn from_json(v: &Value) -> Option<Self> {
        let time = |k: &str| v[k].as_str().and_then(|t| parse_time(t).ok());
        let intent = match v["kind"].as_str()? {
            "merge" => Intent::Merge {
                pr: v["pr"].as_u64()?,
                head: v["head"].as_str().filter(|h| is_full_sha(h))?.to_owned(),
                method: match v["method"].as_str() {
                    Some(m) => Some(MergeMethod::from_name(m)?),
                    None => None,
                },
                expires_at: time("expires_at")?,
            },
            "release" => Intent::Release {
                requires: v["requires"]
                    .as_array()?
                    .iter()
                    .map(Value::as_u64)
                    .collect::<Option<Vec<u64>>>()
                    .filter(|r| !r.is_empty())?,
                mode: ReleaseMode::from_name(v["mode"].as_str()?)?,
                max_level: match v["max_level"].as_str() {
                    Some(l) => Some(Level::from_name(l)?),
                    None => None,
                },
                expires_at: time("expires_at")?,
            },
            "cancel" => Intent::Cancel {
                intent_ids: str_list(&v["intent_ids"]),
            },
            "flush" => Intent::Flush,
            _ => return None,
        };
        Some(Self {
            id: v["id"].as_str().filter(|s| !s.is_empty())?.to_owned(),
            at: time("at")?,
            caller: CallerInfo::from_json(&v["caller"]),
            evidence: v["evidence"].as_str().map(ToOwned::to_owned),
            intent,
        })
    }
}

/// commit の SHA の全部の桁 (SHA-1 の 40 桁か SHA-256 の 64 桁の小文字の hex) か。
pub fn is_full_sha(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// 人に見せる短い SHA (頭の 7 桁)。
pub fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// 占有札の目的。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeasePurpose {
    Merge,
    Release,
}

impl LeasePurpose {
    pub fn name(self) -> &'static str {
        match self {
            LeasePurpose::Merge => "merge",
            LeasePurpose::Release => "release",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [LeasePurpose::Merge, LeasePurpose::Release]
            .into_iter()
            .find(|p| p.name() == name)
    }

    /// 札の期限の既定 (秒)。release は版上げ PR の CI を待つので長い。
    pub fn default_ttl(self) -> i64 {
        match self {
            LeasePurpose::Merge => 900,
            LeasePurpose::Release => 3600,
        }
    }
}

/// workflow-dispatch で起動した機械 release の控え (二重発火防止)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchRecord {
    pub workflow: String,
    pub git_ref: String,
    /// 起動時の既定 branch の commit SHA。
    pub head_oid: String,
    pub dispatched_at: Timestamp,
}

impl DispatchRecord {
    pub fn to_json(&self) -> Value {
        json!({
            "workflow": self.workflow,
            "ref": self.git_ref,
            "head_oid": self.head_oid,
            "dispatched_at": iso(self.dispatched_at),
        })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            workflow: v["workflow"].as_str().filter(|s| !s.is_empty())?.to_owned(),
            git_ref: v["ref"].as_str().filter(|s| !s.is_empty())?.to_owned(),
            head_oid: v["head_oid"]
                .as_str()
                .filter(|s| is_full_sha(s))?
                .to_owned(),
            dispatched_at: parse_time(v["dispatched_at"].as_str()?).ok()?,
        })
    }
}

/// release 専用ワーカーの占有札 owner の接頭辞 (`mq-worker:<端末住所>`)。
pub const WORKER_LEASE_PREFIX: &str = "mq-worker:";

/// release 専用ワーカーの起動控え (二重起動防止と release 完了後の片付け追跡)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerLeaseRecord {
    /// hc の端末名または Orca の worktree 名 (`pjp-mq-rel-<short>`)。
    pub name: String,
    /// 起動した端末の住所 (hc の端末住所または Orca の端末 handle。起動中は None)。
    pub terminal: Option<String>,
    /// herdr-app の space ID (作成できたときのみ)。
    pub space: Option<String>,
    /// `herdr-app do space.new` が自動生成した初期の空シェル端末の住所 (省略可。schema = 1 後方互換)。
    pub initial_terminal: Option<String>,
    /// Orca の worktree ID (Orca バックエンドで作成できたときのみ。省略可)。
    pub worktree: Option<String>,
    /// 起動バックエンド (`"hc"`・`"orca"`。省略可)。
    pub backend: Option<String>,
    /// 起動先の hc machine または Orca environment (省略可。schema = 1 後方互換)。
    pub machine: Option<String>,
    /// 起こした CLI (hc のワーカーだけ。Orca のワーカーと、この欄の無い版が書いた控えでは None)。
    pub cli: Option<WorkerCli>,
    /// 起こした claude のアカウント (`default` は素の claude)。claude でないワーカーと、この欄の無い版が書いた控えでは None。
    pub account: Option<String>,
    /// この release で起こしてみて、ログインが切れていると分かった CLI (もう選ばない)。
    pub signed_out: Vec<WorkerCli>,
    pub spawned_at: Timestamp,
}

impl WorkerLeaseRecord {
    /// 今の CLI のログインが切れていると分かり、端末を片付けて次へ移る途中か。
    pub fn retiring(&self) -> bool {
        self.cli.is_some_and(|c| self.signed_out.contains(&c))
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "name": self.name,
            "spawned_at": iso(self.spawned_at),
        });
        if let Some(t) = &self.terminal {
            v["terminal"] = json!(t);
        }
        if let Some(s) = &self.space {
            v["space"] = json!(s);
        }
        if let Some(it) = &self.initial_terminal {
            v["initial_terminal"] = json!(it);
        }
        if let Some(w) = &self.worktree {
            v["worktree"] = json!(w);
        }
        if let Some(b) = &self.backend {
            v["backend"] = json!(b);
        }
        if let Some(m) = &self.machine {
            v["machine"] = json!(m);
        }
        if let Some(c) = self.cli {
            v["cli"] = json!(c.name());
        }
        if let Some(a) = &self.account {
            v["account"] = json!(a);
        }
        if !self.signed_out.is_empty() {
            let names: Vec<&str> = self.signed_out.iter().map(|c| c.name()).collect();
            v["signed_out"] = json!(names);
        }
        v
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let opt = |k: &str| {
            v[k].as_str()
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        };
        Some(Self {
            name: v["name"].as_str().filter(|s| !s.is_empty())?.to_owned(),
            terminal: opt("terminal"),
            space: opt("space"),
            initial_terminal: opt("initial_terminal"),
            worktree: opt("worktree"),
            backend: opt("backend"),
            machine: opt("machine"),
            cli: v["cli"].as_str().and_then(WorkerCli::from_name),
            account: opt("account"),
            signed_out: str_list(&v["signed_out"])
                .iter()
                .filter_map(|c| WorkerCli::from_name(c))
                .collect(),
            spawned_at: parse_time(v["spawned_at"].as_str()?).ok()?,
        })
    }
}

/// 占有札を外したあとも release 完了後の自動片付けまで追跡する release 専用ワーカーの控え (`workers.json`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedWorker {
    pub worker: WorkerLeaseRecord,
    /// このワーカーが担当していた release 依頼の id (mirror 合成 ID を含みうる)。
    pub intent_ids: Vec<String>,
    /// 占有札から追跡一覧へ引き継いだ時刻。
    pub tracked_at: Timestamp,
    /// 占有札を外した理由。
    pub lease_dropped_why: String,
}

impl TrackedWorker {
    pub fn to_json(&self) -> Value {
        json!({
            "worker": self.worker.to_json(),
            "intent_ids": self.intent_ids,
            "tracked_at": iso(self.tracked_at),
            "lease_dropped_why": self.lease_dropped_why,
        })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let worker = WorkerLeaseRecord::from_json(&v["worker"])?;
        let tracked_at = parse_time(v["tracked_at"].as_str()?).ok()?;
        Some(Self {
            worker,
            intent_ids: str_list(&v["intent_ids"]),
            tracked_at,
            lease_dropped_why: v["lease_dropped_why"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        })
    }
}

/// 自動 `update-branch` による 1 PR の承認引き継ぎ・試行回数追跡状態 (`branch_updates.json`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchUpdateRecord {
    pub pr: u64,
    /// ユーザーが最初に承認した元の `head` SHA (再承認で `m.head` が替わったら別承認として破棄する)。
    pub approved_head: String,
    /// 最新の検証済み有効 `head` SHA (最初は `approved_head` と同じ。ゼロトラスト検証を通った自動追従 commit ごとに進む)。
    pub accepted_head: String,
    /// 承認から現在までの追従チェーン (`[approved_head, head_1, ..., accepted_head]`)。
    pub head_chain: Vec<String>,
    /// これまで実行した自動 `update-branch` の試行回数。
    pub attempts: u32,
    /// 最後に `update-branch` API を叩いた時刻。
    pub last_updated_at: Timestamp,
    /// 直近の `update-branch` 呼び出し時の `expected_head_sha` (呼び出し直後、GitHub 観測が新 `head` へ切り替わるまでの待機・検証用)。
    pub pending_from_head: Option<String>,
    /// 新 `head` への切り替わりを最初に観測した時刻 (CI 登録ラグの最低 settle 猶予の起算点)。
    pub new_head_seen_at: Option<Timestamp>,
    /// `update-branch` 呼び出し時に期待した対象 `base` の OID (監査・デバッグ用)。
    pub target_base_oid: Option<String>,
}

impl BranchUpdateRecord {
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "pr": self.pr,
            "approved_head": self.approved_head,
            "accepted_head": self.accepted_head,
            "head_chain": self.head_chain,
            "attempts": self.attempts,
            "last_updated_at": iso(self.last_updated_at),
        });
        if let Some(p) = &self.pending_from_head {
            v["pending_from_head"] = json!(p);
        }
        if let Some(t) = self.new_head_seen_at {
            v["new_head_seen_at"] = json!(iso(t));
        }
        if let Some(b) = &self.target_base_oid {
            v["target_base_oid"] = json!(b);
        }
        v
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let pr = v["pr"].as_u64()?;
        let approved_head = v["approved_head"]
            .as_str()
            .filter(|s| is_full_sha(s))?
            .to_owned();
        let accepted_head = v["accepted_head"]
            .as_str()
            .filter(|s| is_full_sha(s))?
            .to_owned();
        let head_chain: Vec<String> = v["head_chain"]
            .as_array()?
            .iter()
            .map(|x| x.as_str().filter(|s| is_full_sha(s)).map(ToOwned::to_owned))
            .collect::<Option<Vec<String>>>()?;
        if head_chain.first().map(String::as_str) != Some(approved_head.as_str())
            || head_chain.last().map(String::as_str) != Some(accepted_head.as_str())
        {
            return None;
        }
        let attempts = u32::try_from(v["attempts"].as_u64()?).ok()?;
        let last_updated_at = parse_time(v["last_updated_at"].as_str()?).ok()?;
        let pending_from_head = match v.get("pending_from_head") {
            None | Some(Value::Null) => None,
            Some(p) => Some(p.as_str().filter(|s| is_full_sha(s))?.to_owned()),
        };
        let new_head_seen_at = match v.get("new_head_seen_at") {
            None | Some(Value::Null) => None,
            Some(t) => Some(parse_time(t.as_str()?).ok()?),
        };
        let target_base_oid = match v.get("target_base_oid") {
            None | Some(Value::Null) => None,
            Some(b) => Some(b.as_str().filter(|s| is_full_sha(s))?.to_owned()),
        };
        Some(Self {
            pr,
            approved_head,
            accepted_head,
            head_chain,
            attempts,
            last_updated_at,
            pending_from_head,
            new_head_seen_at,
            target_base_oid,
        })
    }
}

/// 占有札 (`lease.json`。repo に 1 枚)。期限が過ぎれば無いのと同じ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    /// 持ち主 ([`CallerInfo::key`] か、人が決めた名前、または機械 release / release 専用ワーカーの持ち主名)。
    pub owner: String,
    pub purpose: LeasePurpose,
    pub acquired_at: Timestamp,
    pub expires_at: Timestamp,
    pub reason: String,
    /// 番として渡した札、または機械 release / release 専用ワーカーの札なら、当たる依頼の id。会話が自分で取った札なら空。
    pub intent_ids: Vec<String>,
    /// workflow-dispatch 起動済みの控え (None は通常の札)。
    pub dispatch: Option<DispatchRecord>,
    /// release 専用ワーカー起動済みの控え (None は通常の札)。
    pub worker: Option<WorkerLeaseRecord>,
}

impl Lease {
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "schema": SCHEMA,
            "owner": self.owner,
            "purpose": self.purpose.name(),
            "acquired_at": iso(self.acquired_at),
            "expires_at": iso(self.expires_at),
            "reason": self.reason,
            "intent_ids": self.intent_ids,
        });
        if let Some(d) = &self.dispatch {
            v["dispatch"] = d.to_json();
        }
        if let Some(w) = &self.worker {
            v["worker"] = w.to_json();
        }
        v
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let dispatch = if v.get("dispatch").is_some_and(|d| !d.is_null()) {
            Some(DispatchRecord::from_json(&v["dispatch"])?)
        } else {
            None
        };
        let worker = if v.get("worker").is_some_and(|w| !w.is_null()) {
            Some(WorkerLeaseRecord::from_json(&v["worker"])?)
        } else {
            None
        };
        Some(Self {
            owner: v["owner"].as_str()?.to_owned(),
            purpose: LeasePurpose::from_name(v["purpose"].as_str()?)?,
            acquired_at: parse_time(v["acquired_at"].as_str()?).ok()?,
            expires_at: parse_time(v["expires_at"].as_str()?).ok()?,
            reason: v["reason"].as_str().unwrap_or_default().to_owned(),
            intent_ids: str_list(&v["intent_ids"]),
            dispatch,
            worker,
        })
    }

    pub fn alive(&self, now: Timestamp) -> bool {
        self.expires_at > now
    }

    /// 会話へ番として渡した札か (機械 release・release 専用ワーカーの札は false)。
    pub fn is_turn(&self) -> bool {
        !self.intent_ids.is_empty() && self.dispatch.is_none() && !self.is_worker()
    }

    /// 機械が workflow-dispatch の完了を待つ札か。
    pub fn is_dispatch(&self) -> bool {
        self.dispatch.is_some()
    }

    /// release 専用ワーカー (`mq-worker`) が持っている札か。
    pub fn is_worker(&self) -> bool {
        self.worker.is_some() || self.owner.starts_with(WORKER_LEASE_PREFIX)
    }
}

/// 遮断器 1 つ。同じ失敗が続けて [`BREAKER_LIMIT`] 回起きたら開き、人が `pjp mq resume` で閉じるまで、その仕事を始めない。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Breaker {
    /// 最後の失敗の指紋 (番号と SHA を除いた 1 行)。
    pub fingerprint: Option<String>,
    /// 同じ指紋の失敗が続いた回数。
    pub count: u32,
    pub open: bool,
    /// 最後の失敗の文。
    pub error: Option<String>,
    pub at: Option<Timestamp>,
    /// 人が閉じた時刻 (これより前の失敗は数えない)。
    pub reset_at: Option<Timestamp>,
}

/// 遮断器が開くまでの、同じ失敗の回数。
pub const BREAKER_LIMIT: u32 = 2;

impl Breaker {
    /// 失敗を数える。この失敗で開いたら true。
    pub fn fail(&mut self, fingerprint: &str, error: &str, now: Timestamp) -> bool {
        self.count = if self.fingerprint.as_deref() == Some(fingerprint) {
            self.count + 1
        } else {
            1
        };
        self.fingerprint = Some(fingerprint.to_owned());
        self.error = Some(error.to_owned());
        self.at = Some(now);
        let opened = !self.open && self.count >= BREAKER_LIMIT;
        self.open |= opened;
        opened
    }

    /// 数えずに開く (続けて失敗したことを、ほかの控えから知ったとき)。
    pub fn trip(&mut self, error: &str, now: Timestamp) {
        self.open = true;
        self.count = self.count.max(BREAKER_LIMIT);
        self.error = Some(error.to_owned());
        self.at = Some(now);
    }

    /// うまくいった (続いた失敗の数を戻す。開いていれば開いたまま)。
    pub fn succeed(&mut self) {
        if !self.open {
            self.count = 0;
            self.fingerprint = None;
            self.error = None;
        }
    }

    /// 人が閉じた。
    pub fn resume(&mut self, now: Timestamp) {
        *self = Self {
            reset_at: Some(now),
            ..Self::default()
        };
    }

    fn to_json(&self) -> Value {
        json!({
            "fingerprint": self.fingerprint,
            "count": self.count,
            "open": self.open,
            "error": self.error,
            "at": self.at.map(iso),
            "reset_at": self.reset_at.map(iso),
        })
    }

    fn from_json(v: &Value) -> Self {
        let text = |k: &str| v[k].as_str().map(ToOwned::to_owned);
        let time = |k: &str| v[k].as_str().and_then(|t| parse_time(t).ok());
        Self {
            fingerprint: text("fingerprint"),
            count: v["count"]
                .as_u64()
                .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX)),
            open: v["open"].as_bool().unwrap_or(false),
            error: text("error"),
            at: time("at"),
            reset_at: time("reset_at"),
        }
    }
}

/// release 専用ワーカーの日次自動起動回数 (日本時間の日付境界)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerDaily {
    /// `YYYY-MM-DD` (日本時間)。
    pub date: String,
    pub count: u32,
}

impl WorkerDaily {
    pub fn count_on(&self, date: &str) -> u32 {
        if self.date == date { self.count } else { 0 }
    }

    pub fn increment(&mut self, date: &str) -> u32 {
        if self.date != date {
            self.date = date.to_owned();
            self.count = 0;
        }
        self.count = self.count.saturating_add(1);
        self.count
    }

    pub fn to_json(&self) -> Value {
        json!({
            "date": self.date,
            "count": self.count,
        })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let date = v["date"].as_str()?;
        if !(date.len() == 10 && date.bytes().all(|b| b.is_ascii_digit() || b == b'-')) {
            return None;
        }
        let count = v["count"]
            .as_u64()
            .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX));
        Some(Self {
            date: date.to_owned(),
            count,
        })
    }
}

/// 止める印と遮断器 (`circuit.json`)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CircuitState {
    pub paused: bool,
    pub pause_reason: Option<String>,
    pub merge_breaker: Breaker,
    pub release_breaker: Breaker,
    /// release 専用ワーカーの 1 日あたりの起動回数 (後方互換: 省略可)。
    pub worker_daily: Option<WorkerDaily>,
}

impl CircuitState {
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "schema": SCHEMA,
            "paused": self.paused,
            "pause_reason": self.pause_reason,
            "merge_breaker": self.merge_breaker.to_json(),
            "release_breaker": self.release_breaker.to_json(),
        });
        if let Some(d) = &self.worker_daily {
            v["worker_daily"] = d.to_json();
        }
        v
    }

    pub fn from_json(v: &Value) -> Self {
        let worker_daily = v
            .get("worker_daily")
            .filter(|w| !w.is_null())
            .and_then(WorkerDaily::from_json);
        Self {
            paused: v["paused"].as_bool().unwrap_or(false),
            pause_reason: v["pause_reason"].as_str().map(ToOwned::to_owned),
            merge_breaker: Breaker::from_json(&v["merge_breaker"]),
            release_breaker: Breaker::from_json(&v["release_breaker"]),
            worker_daily,
        }
    }

    pub fn breaker(&mut self, which: LeasePurpose) -> &mut Breaker {
        match which {
            LeasePurpose::Merge => &mut self.merge_breaker,
            LeasePurpose::Release => &mut self.release_breaker,
        }
    }

    /// `now` の日付 (日本時間) での release 専用ワーカー起動回数。日付が替わっていれば 0。
    pub fn worker_daily_count(&self, now: Timestamp) -> u32 {
        let today = jst_date(now);
        self.worker_daily.as_ref().map_or(0, |d| d.count_on(&today))
    }

    /// `now` の日付 (日本時間) で release 専用ワーカー起動を 1 回記録し、新しい回数を返す。
    pub fn record_worker_spawn(&mut self, now: Timestamp) -> u32 {
        let today = jst_date(now);
        match &mut self.worker_daily {
            Some(d) => d.increment(&today),
            None => {
                self.worker_daily = Some(WorkerDaily {
                    date: today,
                    count: 1,
                });
                1
            }
        }
    }

    /// release 専用ワーカーの日次起動カウンタをクリアする。
    /// リセット前に `now` 当日 (日本時間) で 1 回以上の記録があれば、その値を返す
    /// (前日以前の古い記録も消去するが、当日のリセット対象ではないため `None` を返す)。
    pub fn reset_worker_daily(&mut self, now: Timestamp) -> Option<WorkerDaily> {
        let prev = self.worker_daily.take()?;
        let today = jst_date(now);
        (prev.date == today && prev.count > 0).then_some(prev)
    }
}

/// release 専用ワーカーの本日の起動状況 (`view.json`・`status --json` 表示用。`schema = 1` 後方互換)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerDailyView {
    /// 日本時間の日付 (`YYYY-MM-DD`)。
    pub date: String,
    /// `date` 当日の起動回数。
    pub count: u32,
    /// 効いている 1 日の起動上限 (`daily_limit`。設定未観測時は `None`)。
    pub limit: Option<u32>,
}

impl WorkerDailyView {
    pub fn to_json(&self) -> Value {
        json!({
            "date": self.date,
            "count": self.count,
            "limit": self.limit,
        })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let date = v["date"].as_str()?;
        if !(date.len() == 10 && date.bytes().all(|b| b.is_ascii_digit() || b == b'-')) {
            return None;
        }
        let count = v["count"]
            .as_u64()
            .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX));
        let limit = v["limit"]
            .as_u64()
            .map(|n| u32::try_from(n).unwrap_or(u32::MAX));
        Some(Self {
            date: date.to_owned(),
            count,
            limit,
        })
    }

    /// `circuit` の当日カウントと、設定 (または前回 `view.json` に控えた上限) から表示用サマリを組み立てる。
    /// `[release.worker].enabled` が true・前回 `view.json` に上限あり・当日カウントが 1 以上のいずれかで `Some`。
    pub fn resolve(
        circuit: &CircuitState,
        config: Option<&MqConfig>,
        prev_view: Option<&Value>,
        now: Timestamp,
    ) -> Option<Self> {
        let today = jst_date(now);
        let count = circuit.worker_daily_count(now);
        if let Some(cfg) = config {
            if cfg.release.worker.enabled || count > 0 {
                return Some(Self {
                    date: today,
                    count,
                    limit: Some(cfg.release.worker.daily_limit),
                });
            }
            return None;
        }
        if let Some(prev) = prev_view
            .and_then(|v| v.get("worker_daily"))
            .and_then(Self::from_json)
            && (prev.limit.is_some() || count > 0)
        {
            return Some(Self {
                date: today,
                count,
                limit: prev.limit,
            });
        }
        (count > 0).then_some(Self {
            date: today,
            count,
            limit: None,
        })
    }
}

/// CI チェックのサマリ (`view.json` 表示用。`advisory_checks` は含めない)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckSummaryView {
    pub pass: usize,
    pub pending: usize,
    pub fail: usize,
    /// 実行中の check 名 (先頭の一部)。
    pub pending_names: Vec<String>,
    /// 失敗した check 名 (先頭の一部)。
    pub failed_names: Vec<String>,
}

impl CheckSummaryView {
    pub fn to_json(&self) -> Value {
        json!({
            "pass": self.pass,
            "pending": self.pending,
            "fail": self.fail,
            "pending_names": self.pending_names,
            "failed_names": self.failed_names,
        })
    }
}

/// PR の番号・タイトル・URL (`view.json` 表示用)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrLinkView {
    pub number: u64,
    pub title: Option<String>,
    pub url: Option<String>,
}

impl PrLinkView {
    pub fn to_json(&self) -> Value {
        json!({
            "number": self.number,
            "title": self.title,
            "url": self.url,
        })
    }
}

/// 占有札または自動 release 処理が進行中の作業詳細 (`view.json` 表示用)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseActivityView {
    /// 作業種別 (`"bump_pr"`・`"bot_release_pr"`・`"merged_bump_pr"`・`"workflow"`・`"creating_bump_pr"`・`"merge_pr"`)。
    pub kind: String,
    /// 作業状態の 1 行要約。
    pub summary: String,
    /// 対象 PR 番号 (版上げ PR・bot release PR・merge 対象 PR)。
    pub pr: Option<u64>,
    /// 対象 PR のタイトル (制御文字除去済み)。
    pub title: Option<String>,
    /// 対象 PR または workflow run の URL。
    pub url: Option<String>,
    /// 対象 PR が draft か。
    pub is_draft: bool,
    /// 対象 PR が競合しているか。
    pub conflicting: bool,
    /// CI サマリ (対象 PR または main head)。
    pub checks: Option<CheckSummaryView>,
    /// workflow 名 (`workflow-dispatch`・`release_workflow`)。
    pub workflow: Option<String>,
    /// workflow 状態 (`"pending"`・`"pass"`・`"fail"`)。
    pub workflow_status: Option<String>,
    /// 関連タグ名 (タグ作成後の `release_workflow` 待ちなど)。
    pub tag: Option<String>,
    /// 対象の `requires` PR 一覧 (`creating_bump_pr` や workflow 待ちなど)。
    pub require_prs: Vec<PrLinkView>,
}

impl LeaseActivityView {
    pub fn to_json(&self) -> Value {
        json!({
            "kind": self.kind,
            "summary": self.summary,
            "pr": self.pr,
            "title": self.title,
            "url": self.url,
            "is_draft": self.is_draft,
            "conflicting": self.conflicting,
            "checks": self.checks.as_ref().map(CheckSummaryView::to_json),
            "workflow": self.workflow,
            "workflow_status": self.workflow_status,
            "tag": self.tag,
            "require_prs": self.require_prs.iter().map(PrLinkView::to_json).collect::<Vec<_>>(),
        })
    }
}

/// 待っている merge 1 件の見せ方。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeView {
    pub pr: u64,
    pub url: Option<String>,
    pub title: Option<String>,
    pub head: String,
    /// 今どうなっているか (1 行)。
    pub state: String,
    pub checks: Option<CheckSummaryView>,
    pub approved_at: Timestamp,
    pub expires_at: Timestamp,
    pub intent_ids: Vec<String>,
    pub callers: Vec<String>,
}

/// 待っている release 1 件の見せ方。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseView {
    pub intent_id: String,
    pub mode: ReleaseMode,
    pub requires: Vec<u64>,
    pub require_prs: Vec<PrLinkView>,
    pub state: String,
    pub approved_at: Timestamp,
    pub expires_at: Timestamp,
    pub caller: String,
}

/// 見せるための写し (`view.json`)。正は GitHub と `intents.jsonl` で、道具はこの写しを読んで決めない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub updated_at: Timestamp,
    /// `host/owner/repo`。
    pub repo: String,
    pub paused: bool,
    pub lease: Option<Lease>,
    /// 生きた占有札が進行中の作業詳細。
    pub lease_activity: Option<LeaseActivityView>,
    /// 占有札は無いが自動進行中の release 作業 (開いている版上げ PR の CI 待ちなど)。
    pub release_activity: Option<LeaseActivityView>,
    pub pending_merges: Vec<MergeView>,
    pub pending_releases: Vec<ReleaseView>,
    /// 次の 1 手を始めないわけ (始めたなら None)。
    pub waiting_reason: Option<String>,
    /// 時刻だけで判断が変わる、次の時点 (続く依頼を待つ終わり・承認や札の期限)。GitHub の今は、これによらず見直す。
    pub next_eval_at: Option<Timestamp>,
    /// release 専用ワーカーの本日の起動状況 (`enabled = true` または当日使用ありのとき保存。後方互換: 省略可)。
    pub worker_daily: Option<WorkerDailyView>,
}

// dotfiles-ref.LINT.IfChange(mq-view)
impl View {
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "schema": SCHEMA,
            "updated_at": iso(self.updated_at),
            "repo": self.repo,
            "paused": self.paused,
            "lease": self.lease.as_ref().map(Lease::to_json),
            "lease_activity": self.lease_activity.as_ref().map(LeaseActivityView::to_json),
            "pending_merges": self.pending_merges.iter().map(|m| json!({
                "pr": m.pr,
                "url": m.url,
                "title": m.title,
                "head": m.head,
                "state": m.state,
                "checks": m.checks.as_ref().map(CheckSummaryView::to_json),
                "approved_at": iso(m.approved_at),
                "expires_at": iso(m.expires_at),
                "intent_ids": m.intent_ids,
                "callers": m.callers,
            })).collect::<Vec<_>>(),
            "pending_releases": self.pending_releases.iter().map(|r| json!({
                "intent_id": r.intent_id,
                "mode": r.mode.name(),
                "requires": r.requires,
                "require_prs": r.require_prs.iter().map(PrLinkView::to_json).collect::<Vec<_>>(),
                "state": r.state,
                "approved_at": iso(r.approved_at),
                "expires_at": iso(r.expires_at),
                "caller": r.caller,
            })).collect::<Vec<_>>(),
            "waiting_reason": self.waiting_reason,
            "next_eval_at": self.next_eval_at.map(iso),
        });
        if let Some(ra) = &self.release_activity {
            v["release_activity"] = ra.to_json();
        }
        if let Some(wd) = &self.worker_daily {
            v["worker_daily"] = wd.to_json();
        }
        v
    }
}
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-child/src/push/mq.rs:mq-view)

/// merge を誰がするか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMode {
    /// 会話に番を渡す (既定)。
    Delegate,
    /// 会話に番を渡し、機械ならどう merge したかを控える (機械に替える前の見比べ)。
    Shadow,
    /// 条件が揃えば機械が merge する。
    Mechanical,
}

impl MergeMode {
    pub fn name(self) -> &'static str {
        match self {
            MergeMode::Delegate => "delegate",
            MergeMode::Shadow => "shadow",
            MergeMode::Mechanical => "mechanical",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        [
            MergeMode::Delegate,
            MergeMode::Shadow,
            MergeMode::Mechanical,
        ]
        .into_iter()
        .find(|m| m.name() == name)
    }
}

/// release を誰がどう出すか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseStrategy {
    /// release しない repo。
    None,
    /// 代表の会話に番を渡す (既定)。
    Ai,
    /// 既定の branch に注釈つきタグを機械で打つ。
    Tag,
    /// 版上げ PR の自動 merge と merge 後のタグ作成を機械で行う (未作成なら代表の会話へ番を渡す)。
    BumpPr,
    /// bot の release PR を機械で merge し、タグ出現を待つ。
    ReleasePrBot,
    /// release 用の GitHub Actions workflow を機械で 1 回起動し、完了を待つ。
    WorkflowDispatch,
}

impl ReleaseStrategy {
    const ALL: [ReleaseStrategy; 6] = [
        ReleaseStrategy::None,
        ReleaseStrategy::Ai,
        ReleaseStrategy::Tag,
        ReleaseStrategy::BumpPr,
        ReleaseStrategy::ReleasePrBot,
        ReleaseStrategy::WorkflowDispatch,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ReleaseStrategy::None => "none",
            ReleaseStrategy::Ai => "ai",
            ReleaseStrategy::Tag => "tag",
            ReleaseStrategy::BumpPr => "bump-pr",
            ReleaseStrategy::ReleasePrBot => "release-pr-bot",
            ReleaseStrategy::WorkflowDispatch => "workflow-dispatch",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// 自動 `update-branch` の試行回数上限の既定。
pub const DEFAULT_MAX_UPDATE_BRANCH_ATTEMPTS: u32 = 3;
/// 自動 `update-branch` の試行回数上限として許す最大値。
const MAX_UPDATE_BRANCH_ATTEMPTS: i64 = 20;

/// merge の設定 (`[merge]`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeConfig {
    pub mode: MergeMode,
    /// None なら GitHub の既定 (viewerDefaultMergeMethod)。
    pub method: Option<MergeMethod>,
    /// 落ちていても merge を止めない check (`<workflow> / <名前>` か `<名前>`)。
    pub advisory_checks: Vec<String>,
    /// check が 1 つも報告されていない PR も機械で merge してよいか。
    pub allow_no_checks: bool,
    /// 承認の期限 (秒)。
    pub approval_ttl_seconds: i64,
    /// 機械 merge を許す PR 作成者の login 一覧 (None = 無制限、Some([]) = 全員拒否、ASCII 小文字正規化済み)。
    pub allowed_pr_authors: Option<Vec<String>>,
    /// PR が base branch の先端 commit を含んでいないと merge しないか (既定 true)。
    pub require_up_to_date: bool,
    /// `mode = "mechanical"` かつ `require_up_to_date = true` のとき、自動で GitHub の `update-branch` API を呼んで最新 base を取り込むか (既定 true)。
    pub auto_update_branch: bool,
    /// 自動 `update-branch` の試行回数上限 (既定 3。1〜20)。
    pub max_update_branch_attempts: u32,
}

impl MergeConfig {
    /// PR 作成者 `author` が `allowed_pr_authors` 上許可されているか (None = 無制限、制限あり時に author 不明なら false)。
    pub fn is_pr_author_allowed(&self, author: Option<&str>) -> bool {
        is_author_allowed(&self.allowed_pr_authors, author)
    }
}

/// release 専用ワーカーで使うエージェント CLI (`[release.worker].cli`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerCli {
    Claude,
    Agy,
    Codex,
}

impl WorkerCli {
    pub const ALL: [WorkerCli; 3] = [WorkerCli::Claude, WorkerCli::Agy, WorkerCli::Codex];

    // dotfiles-ref.LINT.IfChange(mq-worker-cli)
    pub fn name(self) -> &'static str {
        match self {
            WorkerCli::Claude => "claude",
            WorkerCli::Agy => "agy",
            WorkerCli::Codex => "codex",
        }
    }
    // dotfiles-ref.LINT.ThenChange(nix/home/options.nix:mq-worker-cli, win/runner/src/host.rs:mq-worker-cli)

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }
}

/// CLI 側の既定モデルを明示的に使うための `[release.worker].model` の特殊値 (`--model` 引数なしで起動)。
pub const WORKER_MODEL_DEFAULT: &str = "default";

/// release 専用ワーカーの effort (`[release.worker].effort`)。小さい順 (手元設定はより低い値への厳格化のみ可)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WorkerEffort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl WorkerEffort {
    pub const ALL: [WorkerEffort; 5] = [
        WorkerEffort::Low,
        WorkerEffort::Medium,
        WorkerEffort::High,
        WorkerEffort::Xhigh,
        WorkerEffort::Max,
    ];

    // dotfiles-ref.LINT.IfChange(mq-worker-effort)
    pub fn name(self) -> &'static str {
        match self {
            WorkerEffort::Low => "low",
            WorkerEffort::Medium => "medium",
            WorkerEffort::High => "high",
            WorkerEffort::Xhigh => "xhigh",
            WorkerEffort::Max => "max",
        }
    }
    // dotfiles-ref.LINT.ThenChange(nix/home/options.nix:mq-worker-effort, win/runner/src/host.rs:mq-worker-effort)

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.name() == name)
    }
}

/// release 専用ワーカーの起動バックエンド (`[release.worker].backend`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkerBackend {
    /// 依頼元・代表会話の `via` と実行環境から自動選定 (既定)。
    #[default]
    Auto,
    /// hc + herdr-app の可視 space で起動する。
    Hc,
    /// Orca の可視 worktree で起動する。
    Orca,
}

impl WorkerBackend {
    pub const ALL: [WorkerBackend; 3] =
        [WorkerBackend::Auto, WorkerBackend::Hc, WorkerBackend::Orca];

    pub fn name(self) -> &'static str {
        match self {
            WorkerBackend::Auto => "auto",
            WorkerBackend::Hc => "hc",
            WorkerBackend::Orca => "orca",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }
}

/// release 専用ワーカーの日次自動起動上限の既定。
pub const DEFAULT_WORKER_DAILY_LIMIT: u32 = 3;
/// release 専用ワーカーの日次自動起動上限として許す最大値。
const MAX_WORKER_DAILY_LIMIT: i64 = 1000;

/// release 専用ワーカーの設定 (`[release.worker]`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseWorkerConfig {
    /// 自動起動を許すか (既定 false。明示オプトイン)。
    pub enabled: bool,
    /// 1 日あたりの自動起動上限 (既定 3。0 なら起動不可)。
    pub daily_limit: u32,
    /// 起動する CLI (省略時は `hub.toml` の `[child].default_cli`、それも無ければ使える CLI を順に探す)。
    pub cli: Option<WorkerCli>,
    /// claude で起こすときのアカウント (手元の設定でのみ指定可)。省略時は素の claude。`cli` が claude に決まらなければ使わない。
    pub account: Option<Account>,
    /// 起動する強さ。CLI によらないので、`cli` がここに無くても、起こす CLI の列から model と effort を引く。省略時は、`hub.toml` の model・effort を
    /// 見て、無いものを既定のレベルから引く。
    pub level: Option<AgentLevel>,
    /// 直に書いた model のうち、`level` より強い所のもの。`cli` と同じ所か、同じ `cli` を書いた所の値だけが入る (`cli` が無いのに入るのは
    /// `"default"` だけ)。`"default"` で CLI 既定モデルを明示する。
    pub model: Option<String>,
    /// 直に書いた effort (`effort_explicit` のときだけ)。`level` もあれば、どちらか低い方で起こす。
    pub effort: WorkerEffort,
    /// 設定ファイル上で `effort` が明示指定されたか。
    pub effort_explicit: bool,
    /// `effort` を `level` の effort で下げないか (`level` を書いた `[[defaults]]` の規則より、強い規則が effort を直に決めたとき)。
    pub effort_over_level: bool,
    /// 起動先の hc machine または Orca environment (省略時は自動/local)。
    pub machine: Option<String>,
    /// 起動バックエンド (`auto` 既定・`hc`・`orca`)。
    pub backend: WorkerBackend,
    /// `hc` ワーカーの起動ディレクトリ (手元の `~/.config/pjp/mq.toml` のみで指定可。省略時は `<state>/pjp/mq/worker`)。
    pub dir: Option<String>,
}

impl Default for ReleaseWorkerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            daily_limit: DEFAULT_WORKER_DAILY_LIMIT,
            cli: None,
            account: None,
            level: None,
            model: None,
            effort: WorkerEffort::High,
            effort_explicit: false,
            effort_over_level: false,
            machine: None,
            backend: WorkerBackend::Auto,
            dir: None,
        }
    }
}

/// release の設定 (`[release]`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseConfig {
    pub strategy: ReleaseStrategy,
    /// まとめの release を、最後の依頼・merge からこれだけ待って出す (秒)。
    pub debounce_seconds: i64,
    /// まとめの release を待たせる上限 (最初の merge と最初の依頼の、遅い方からの秒)。
    pub max_hold_seconds: i64,
    /// 版上げ PR の merge を release の承認に含めるか。
    pub bump_pr_auto_merge: bool,
    /// 版上げ PR とみなす変更ファイルのパターン (`*` は `/` を含まない並び、`**` は含む並び)。
    /// `release/…`・`chore/release-…` 以外の branch では変更ファイルすべてがこれに一致する PR だけを版上げ PR とみなす。
    pub bump_pr_patterns: Vec<String>,
    /// タグの頭に付ける字 (既定 `"v"`。空文字列でプレフィックス無し)。
    pub tag_prefix: String,
    /// `strategy = "workflow-dispatch"` で起動する workflow のファイル名または ID。
    pub workflow: Option<String>,
    /// `strategy = "workflow-dispatch"` で渡す ref (省略時は既定の branch)。
    pub workflow_ref: Option<String>,
    /// `strategy = "release-pr-bot"` で bot release PR とみなす作者の login。
    pub bot_pr_authors: Vec<String>,
    /// `strategy = "release-pr-bot"` で bot release PR とみなす PR の label。
    pub bot_pr_labels: Vec<String>,
    /// `strategy = "bump-pr"` で merge commit の tree が版上げ PR head の tree と同じとき、main の CI 二重待ちを省くか。
    pub skip_main_ci_on_same_tree: bool,
    /// タグ作成後に完了を確かめる workflow の名前またはファイル名 (省略可)。
    pub release_workflow: Option<String>,
    /// `strategy = "bump-pr"` で自動起動する release 専用ワーカーの設定 (`[release.worker]`)。
    pub worker: ReleaseWorkerConfig,
    /// 版上げ PR・bot release PR として認める PR 作成者の login 一覧 (None = 無制限、Some([]) = 全員拒否、ASCII 小文字正規化済み)。
    pub allowed_pr_authors: Option<Vec<String>>,
    /// 手元設定で `bot_pr_labels` を積集合縮小した結果が空になり、bot release PR を一切認めない状態か。
    pub bot_pr_labels_denied: bool,
}

impl ReleaseConfig {
    /// PR 作成者 `author` が `allowed_pr_authors` 上許可されているか (None = 無制限、制限あり時に author 不明なら false)。
    pub fn is_pr_author_allowed(&self, author: Option<&str>) -> bool {
        is_author_allowed(&self.allowed_pr_authors, author)
    }
}

fn is_author_allowed(allowed: &Option<Vec<String>>, author: Option<&str>) -> bool {
    match allowed {
        None => true,
        Some(list) => author.is_some_and(|a| list.iter().any(|u| a.eq_ignore_ascii_case(u))),
    }
}

/// 既定の bot release PR の作者。
pub const DEFAULT_BOT_PR_AUTHORS: [&str; 3] = [
    "release-please[bot]",
    "github-actions[bot]",
    "changeset-bot[bot]",
];

/// 既定の bot release PR の label。
pub const DEFAULT_BOT_PR_LABELS: [&str; 1] = ["autorelease: pending"];

/// 既定の PR ラベルミラー接頭辞。
pub const DEFAULT_MIRROR_LABEL_PREFIX: &str = "pjp-mq:";
/// `label_prefix` の文字数上限 (GitHub ラベル上限 50 文字から最長接尾辞 `"release-train"` 13 文字を引いた範囲)。
const MAX_MIRROR_LABEL_PREFIX_LEN: usize = 36;

/// PR ラベルによる承認ミラーリングの設定 (`[mirror]`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirrorConfig {
    /// PR ラベルによる承認ミラーリングを使うか (既定 false。明示オプトイン)。
    pub enabled: bool,
    /// ミラーに使うラベルの接頭辞 (既定 `"pjp-mq:"`)。
    pub label_prefix: String,
    /// ラベル付与を承認として許す GitHub login 一覧 (空なら `viewer.login` 本人のみ許可)。
    pub allowed_actors: Vec<String>,
    /// 手元設定で `allowed_actors = []` を指定して `viewer.login` 本人のみに追加制限したか。
    pub require_viewer: bool,
    /// 手元設定との積集合が空になり、誰も許可しない状態か (`allowed_actors` 空による viewer フォールバックを防ぐ)。
    pub denied_all: bool,
}

impl Default for MirrorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            label_prefix: DEFAULT_MIRROR_LABEL_PREFIX.to_owned(),
            allowed_actors: Vec::new(),
            require_viewer: false,
            denied_all: false,
        }
    }
}

impl MirrorConfig {
    /// 付与者検証に `viewer.login` が必要か。
    pub fn needs_viewer(&self) -> bool {
        !self.denied_all && (self.allowed_actors.is_empty() || self.require_viewer)
    }

    /// 付与者 `actor` が設定上許可されているか (GitHub login の規則どおり ASCII 大文字小文字を区別しない)。
    pub fn is_actor_allowed(&self, actor: &str, viewer: Option<&str>) -> bool {
        if self.denied_all || actor.is_empty() {
            return false;
        }
        let matches_viewer = viewer.is_some_and(|v| !v.is_empty() && actor.eq_ignore_ascii_case(v));
        if self.allowed_actors.is_empty() {
            return matches_viewer;
        }
        let in_list = self
            .allowed_actors
            .iter()
            .any(|a| actor.eq_ignore_ascii_case(a));
        in_list && (!self.require_viewer || matches_viewer)
    }
}

/// repo の設定 (`.pjp/mq.toml` に、手元の `~/.config/pjp/mq.toml` を重ねたもの)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqConfig {
    pub merge: MergeConfig,
    pub release: ReleaseConfig,
    pub mirror: MirrorConfig,
}

impl Default for MqConfig {
    fn default() -> Self {
        Self {
            merge: MergeConfig {
                mode: MergeMode::Delegate,
                method: None,
                advisory_checks: Vec::new(),
                allow_no_checks: false,
                approval_ttl_seconds: 21_600,
                allowed_pr_authors: None,
                require_up_to_date: true,
                auto_update_branch: true,
                max_update_branch_attempts: DEFAULT_MAX_UPDATE_BRANCH_ATTEMPTS,
            },
            release: ReleaseConfig {
                strategy: ReleaseStrategy::Ai,
                debounce_seconds: 60,
                max_hold_seconds: 900,
                bump_pr_auto_merge: true,
                bump_pr_patterns: vec!["VERSION".to_owned()],
                tag_prefix: "v".to_owned(),
                workflow: None,
                workflow_ref: None,
                bot_pr_authors: DEFAULT_BOT_PR_AUTHORS
                    .into_iter()
                    .map(ToOwned::to_owned)
                    .collect(),
                bot_pr_labels: DEFAULT_BOT_PR_LABELS
                    .into_iter()
                    .map(ToOwned::to_owned)
                    .collect(),
                skip_main_ci_on_same_tree: true,
                release_workflow: None,
                worker: ReleaseWorkerConfig::default(),
                allowed_pr_authors: None,
                bot_pr_labels_denied: false,
            },
            mirror: MirrorConfig::default(),
        }
    }
}

/// `[merge]` に書けるキー。
const MERGE_KEYS: [&str; 9] = [
    "mode",
    "method",
    "advisory_checks",
    "allow_no_checks",
    "approval_ttl_seconds",
    "allowed_pr_authors",
    "require_up_to_date",
    "auto_update_branch",
    "max_update_branch_attempts",
];
/// `[release]` に書けるキー (`worker` はサブテーブル `[release.worker]`)。
const RELEASE_KEYS: [&str; 14] = [
    "strategy",
    "debounce_seconds",
    "max_hold_seconds",
    "bump_pr_auto_merge",
    "bump_pr_patterns",
    "tag_prefix",
    "workflow",
    "workflow_ref",
    "bot_pr_authors",
    "bot_pr_labels",
    "skip_main_ci_on_same_tree",
    "release_workflow",
    "worker",
    "allowed_pr_authors",
];
/// `[release.worker]` に書けるキー (`account` と `dir` は手元の設定のみ許可し、repo 側 `.pjp/mq.toml` では拒否する)。
const RELEASE_WORKER_KEYS: [&str; 10] = [
    "enabled",
    "daily_limit",
    "cli",
    "account",
    "level",
    "model",
    "effort",
    "machine",
    "backend",
    "dir",
];
/// `[mirror]` に書けるキー。
const MIRROR_KEYS: [&str; 3] = ["enabled", "label_prefix", "allowed_actors"];

/// 時間のキーの上限 (秒)。書き間違い (分とミリ秒など) で、いつまでも終わらない待ちを作らない。
const MAX_SECONDS: i64 = 7 * 86_400;

/// 書いてある分だけの設定 (`[merge]` と `[release]`。書いていないキーは None)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Layer {
    mode: Option<MergeMode>,
    method: Option<MergeMethod>,
    advisory_checks: Option<Vec<String>>,
    allow_no_checks: Option<bool>,
    approval_ttl_seconds: Option<i64>,
    merge_allowed_pr_authors: Option<Vec<String>>,
    require_up_to_date: Option<bool>,
    auto_update_branch: Option<bool>,
    max_update_branch_attempts: Option<u32>,
    strategy: Option<ReleaseStrategy>,
    debounce_seconds: Option<i64>,
    max_hold_seconds: Option<i64>,
    bump_pr_auto_merge: Option<bool>,
    bump_pr_patterns: Option<Vec<String>>,
    tag_prefix: Option<String>,
    workflow: Option<String>,
    workflow_ref: Option<String>,
    bot_pr_authors: Option<Vec<String>>,
    bot_pr_labels: Option<Vec<String>>,
    skip_main_ci_on_same_tree: Option<bool>,
    release_workflow: Option<String>,
    release_allowed_pr_authors: Option<Vec<String>>,
    worker_enabled: Option<bool>,
    worker_daily_limit: Option<u32>,
    worker_cli: Option<WorkerCli>,
    worker_account: Option<Account>,
    worker_level: Option<AgentLevel>,
    worker_model: Option<String>,
    worker_effort: Option<WorkerEffort>,
    worker_machine: Option<String>,
    worker_backend: Option<WorkerBackend>,
    worker_dir: Option<String>,
    mirror_enabled: Option<bool>,
    mirror_label_prefix: Option<String>,
    mirror_allowed_actors: Option<Vec<String>>,
}

/// 表 `t` (場所 `at`) のキーが `allowed` だけか。知らないキーは失敗 (書き間違いを黙って既定にしない)。
fn only_keys(t: &toml::Table, at: &str, allowed: &[&str]) -> Result<()> {
    match t.keys().find(|k| !allowed.contains(&k.as_str())) {
        None => Ok(()),
        Some(k) => Err(Error::config(format!(
            "{at} に知らないキー {k} があります (書けるのは {})",
            allowed.join("・")
        ))),
    }
}

/// 表の中の表 (無ければ空)。
fn sub<'t>(t: &'t toml::Table, at: &str, key: &str) -> Result<Option<&'t toml::Table>> {
    match t.get(key) {
        None => Ok(None),
        Some(toml::Value::Table(s)) => Ok(Some(s)),
        Some(_) => Err(Error::config(format!("{at} の {key} は表にする"))),
    }
}

fn bad_value(at: &str, key: &str, want: &str) -> Error {
    Error::config(format!("{at} の {key} は{want}"))
}

fn text<'t>(t: &'t toml::Table, at: &str, key: &str) -> Result<Option<&'t str>> {
    t.get(key)
        .map(|v| v.as_str().ok_or_else(|| bad_value(at, key, "文字列にする")))
        .transpose()
}

fn named<T>(
    t: &toml::Table,
    at: &str,
    key: &str,
    from: impl Fn(&str) -> Option<T>,
    names: &[&str],
) -> Result<Option<T>> {
    text(t, at, key)?
        .map(|s| {
            from(s).ok_or_else(|| bad_value(at, key, &format!(" {} のどれか", names.join("・"))))
        })
        .transpose()
}

fn flag(t: &toml::Table, at: &str, key: &str) -> Result<Option<bool>> {
    t.get(key)
        .map(|v| {
            v.as_bool()
                .ok_or_else(|| bad_value(at, key, " true か false"))
        })
        .transpose()
}

fn seconds(t: &toml::Table, at: &str, key: &str) -> Result<Option<i64>> {
    t.get(key)
        .map(|v| {
            v.as_integer()
                .filter(|n| (0..=MAX_SECONDS).contains(n))
                .ok_or_else(|| bad_value(at, key, &format!(" 0〜{MAX_SECONDS} の整数 (秒)")))
        })
        .transpose()
}

fn texts(t: &toml::Table, at: &str, key: &str) -> Result<Option<Vec<String>>> {
    t.get(key)
        .map(|v| {
            v.as_array()
                .and_then(|a| {
                    a.iter()
                        .map(|s| {
                            s.as_str()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToOwned::to_owned)
                        })
                        .collect::<Option<Vec<String>>>()
                })
                .ok_or_else(|| bad_value(at, key, "空でない文字列の配列にする"))
        })
        .transpose()
}

fn non_empty_text(t: &toml::Table, at: &str, key: &str) -> Result<Option<String>> {
    text(t, at, key)?
        .map(|s| {
            let s = s.trim();
            if s.is_empty()
                || s.starts_with('-')
                || s.contains("..")
                || s.chars().any(char::is_control)
            {
                Err(bad_value(
                    at,
                    key,
                    "空でない文字列 (先頭の -・..・制御文字は不可) にする",
                ))
            } else {
                Ok(s.to_owned())
            }
        })
        .transpose()
}

fn tag_prefix_text(t: &toml::Table, at: &str, key: &str) -> Result<Option<String>> {
    text(t, at, key)?
        .map(|s| {
            let bad = s.contains("..")
                || s.starts_with('/')
                || s.chars().any(|c| {
                    c.is_control()
                        || c.is_whitespace()
                        || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
                });
            if bad {
                Err(bad_value(at, key, "git のタグに使える文字列にする"))
            } else {
                Ok(s.to_owned())
            }
        })
        .transpose()
}

fn daily_limit_num(t: &toml::Table, at: &str, key: &str) -> Result<Option<u32>> {
    t.get(key)
        .map(|v| {
            v.as_integer()
                .filter(|n| (0..=MAX_WORKER_DAILY_LIMIT).contains(n))
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| bad_value(at, key, &format!(" 0〜{MAX_WORKER_DAILY_LIMIT} の整数")))
        })
        .transpose()
}

fn update_attempts_num(t: &toml::Table, at: &str, key: &str) -> Result<Option<u32>> {
    t.get(key)
        .map(|v| {
            v.as_integer()
                .filter(|n| (1..=MAX_UPDATE_BRANCH_ATTEMPTS).contains(n))
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| {
                    bad_value(at, key, &format!(" 1〜{MAX_UPDATE_BRANCH_ATTEMPTS} の整数"))
                })
        })
        .transpose()
}

fn machine_text(t: &toml::Table, at: &str, key: &str) -> Result<Option<String>> {
    non_empty_text(t, at, key)?
        .map(|s| {
            if s.chars().any(char::is_whitespace) {
                Err(bad_value(at, key, "空白を含まない machine 名にする"))
            } else {
                Ok(s)
            }
        })
        .transpose()
}

fn worker_model_text(t: &toml::Table, at: &str, key: &str) -> Result<Option<String>> {
    text(t, at, key)?
        .map(|s| {
            pjp_hc_child::child::rules::validate_model(s, &format!("{at} の {key}"))
                .map(str::to_owned)
        })
        .transpose()
}

/// `[release.worker].account`。書ける値は `pjp child new --account` と同じ。誤った値は文に入れない (token を貼り間違えたときに、控えと知らせに
/// 残さない)。
fn worker_account(t: &toml::Table, at: &str) -> Result<Option<Account>> {
    text(t, at, "account")?
        .map(|s| {
            Account::parse(s).ok_or_else(|| {
                bad_value(
                    at,
                    "account",
                    " default (素の claude) か、アカウントの名前 (a-z・0-9・-・_ で 32 字まで。claude-work なら work) にする",
                )
            })
        })
        .transpose()
}

/// `[release.worker].level`。model と effort は level から引くので、同じ表には書けない。
fn worker_level(t: &toml::Table, at: &str) -> Result<Option<AgentLevel>> {
    let names = AgentLevel::ALL.map(AgentLevel::name);
    let level = named(t, at, "level", AgentLevel::from_name, &names)?;
    let mixed = ["model", "effort"].into_iter().find(|k| t.contains_key(*k));
    match (level, mixed) {
        (Some(_), Some(other)) => Err(Error::config(format!(
            "{at} の level と {other} は一緒に書けません (level は、対応表から model と effort の両方を引く)"
        ))),
        _ => Ok(level),
    }
}

/// `[release.worker].dir` のパス検証 (絶対パスまたは `~` / `~/` / `~\` のみ許可。空・512 文字超・先頭 `-`・`..`・制御文字・相対パス・`~user` は拒否)。
fn worker_dir_text(t: &toml::Table, at: &str, key: &str) -> Result<Option<String>> {
    text(t, at, key)?
        .map(|s| {
            let s = s.trim();
            let has_dotdot = s.split(['/', '\\']).any(|part| part == "..");
            let is_tilde = s == "~" || s.starts_with("~/") || s.starts_with("~\\");
            let is_abs_unix = s.starts_with('/');
            let is_abs_win = {
                let b = s.as_bytes();
                b.len() >= 3
                    && b[0].is_ascii_alphabetic()
                    && b[1] == b':'
                    && matches!(b[2], b'/' | b'\\')
            } || s.starts_with("\\\\");
            let bad = s.is_empty()
                || s.chars().count() > 512
                || s.starts_with('-')
                || has_dotdot
                || s.chars().any(char::is_control)
                || !(is_tilde || is_abs_unix || is_abs_win);
            if bad {
                Err(bad_value(
                    at,
                    key,
                    "絶対パスまたは ~/... の形式 (空・制御文字・先頭 -・..・相対パスは不可) にする",
                ))
            } else {
                Ok(s.to_owned())
            }
        })
        .transpose()
}

fn mirror_label_prefix_text(t: &toml::Table, at: &str, key: &str) -> Result<Option<String>> {
    text(t, at, key)?
        .map(|s| {
            let bad = s.is_empty()
                || s.chars().count() > MAX_MIRROR_LABEL_PREFIX_LEN
                || s.starts_with('-')
                || s.contains("..")
                || s.chars().any(|c| {
                    c.is_control()
                        || c.is_whitespace()
                        || matches!(c, ',' | '"' | '\'' | '<' | '>' | '\\')
                });
            if bad {
                Err(bad_value(
                    at,
                    key,
                    &format!(
                        "空でなく空白・制御文字・不正文字を含まない {MAX_MIRROR_LABEL_PREFIX_LEN} 文字以内の文字列にする"
                    ),
                ))
            } else {
                Ok(s.to_owned())
            }
        })
        .transpose()
}

fn is_valid_github_login(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 39
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn actor_list(t: &toml::Table, at: &str, key: &str) -> Result<Option<Vec<String>>> {
    t.get(key)
        .map(|v| {
            let arr = v
                .as_array()
                .ok_or_else(|| bad_value(at, key, "GitHub login の配列にする"))?;
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let s = item
                    .as_str()
                    .filter(|s| is_valid_github_login(s))
                    .ok_or_else(|| {
                        bad_value(
                            at,
                            key,
                            "有効な GitHub ユーザー名 (英数字とハイフン、39 文字以内) の配列にする",
                        )
                    })?;
                if !out
                    .iter()
                    .any(|existing: &String| existing.eq_ignore_ascii_case(s))
                {
                    out.push(s.to_owned());
                }
            }
            Ok(out)
        })
        .transpose()
}

fn is_valid_pr_author_login(s: &str) -> bool {
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    let base = lower.strip_suffix("[bot]").unwrap_or(&lower);
    !base.is_empty()
        && base.len() <= 64
        && !base.starts_with('-')
        && !base.ends_with('-')
        && base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn pr_author_list(t: &toml::Table, at: &str, key: &str) -> Result<Option<Vec<String>>> {
    t.get(key)
        .map(|v| {
            let arr = v
                .as_array()
                .ok_or_else(|| bad_value(at, key, "PR 作成者 login の配列にする"))?;
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let s = item
                    .as_str()
                    .filter(|s| is_valid_pr_author_login(s))
                    .ok_or_else(|| {
                        bad_value(
                            at,
                            key,
                            "有効な GitHub login (英数字・ハイフン・アンダースコア、末尾 [bot] 可。空白・制御文字不可) の配列にする",
                        )
                    })?;
                let lower = s.to_ascii_lowercase();
                if !out.contains(&lower) {
                    out.push(lower);
                }
            }
            Ok(out)
        })
        .transpose()
}

impl Layer {
    fn read(t: &toml::Table, at: &str) -> Result<Self> {
        let mut out = Self::default();
        if let Some(m) = sub(t, at, "merge")? {
            let at = &format!("{at} の [merge]");
            only_keys(m, at, &MERGE_KEYS)?;
            out.mode = named(
                m,
                at,
                "mode",
                MergeMode::from_name,
                &["delegate", "shadow", "mechanical"],
            )?;
            out.method = named(
                m,
                at,
                "method",
                MergeMethod::from_name,
                &["merge", "squash", "rebase"],
            )?;
            out.advisory_checks = texts(m, at, "advisory_checks")?;
            out.allow_no_checks = flag(m, at, "allow_no_checks")?;
            out.approval_ttl_seconds = seconds(m, at, "approval_ttl_seconds")?;
            out.merge_allowed_pr_authors = pr_author_list(m, at, "allowed_pr_authors")?;
            out.require_up_to_date = flag(m, at, "require_up_to_date")?;
            out.auto_update_branch = flag(m, at, "auto_update_branch")?;
            out.max_update_branch_attempts =
                update_attempts_num(m, at, "max_update_branch_attempts")?;
        }
        if let Some(r) = sub(t, at, "release")? {
            let at = &format!("{at} の [release]");
            only_keys(r, at, &RELEASE_KEYS)?;
            out.strategy = named(
                r,
                at,
                "strategy",
                ReleaseStrategy::from_name,
                &ReleaseStrategy::ALL.map(ReleaseStrategy::name),
            )?;
            out.debounce_seconds = seconds(r, at, "debounce_seconds")?;
            out.max_hold_seconds = seconds(r, at, "max_hold_seconds")?;
            out.bump_pr_auto_merge = flag(r, at, "bump_pr_auto_merge")?;
            out.bump_pr_patterns = texts(r, at, "bump_pr_patterns")?;
            out.tag_prefix = tag_prefix_text(r, at, "tag_prefix")?;
            out.workflow = non_empty_text(r, at, "workflow")?;
            out.workflow_ref = non_empty_text(r, at, "workflow_ref")?;
            out.bot_pr_authors = texts(r, at, "bot_pr_authors")?;
            out.bot_pr_labels = texts(r, at, "bot_pr_labels")?;
            out.skip_main_ci_on_same_tree = flag(r, at, "skip_main_ci_on_same_tree")?;
            out.release_workflow = non_empty_text(r, at, "release_workflow")?;
            out.release_allowed_pr_authors = pr_author_list(r, at, "allowed_pr_authors")?;
            if let Some(w) = sub(r, at, "worker")? {
                let wat = &format!("{at} の [worker]");
                only_keys(w, wat, &RELEASE_WORKER_KEYS)?;
                out.worker_enabled = flag(w, wat, "enabled")?;
                out.worker_daily_limit = daily_limit_num(w, wat, "daily_limit")?;
                out.worker_cli = named(
                    w,
                    wat,
                    "cli",
                    WorkerCli::from_name,
                    &WorkerCli::ALL.map(WorkerCli::name),
                )?;
                out.worker_account = worker_account(w, wat)?;
                out.worker_level = worker_level(w, wat)?;
                out.worker_model = worker_model_text(w, wat, "model")?;
                out.worker_effort = named(
                    w,
                    wat,
                    "effort",
                    WorkerEffort::from_name,
                    &WorkerEffort::ALL.map(WorkerEffort::name),
                )?;
                out.worker_machine = machine_text(w, wat, "machine")?;
                out.worker_backend = named(
                    w,
                    wat,
                    "backend",
                    WorkerBackend::from_name,
                    &WorkerBackend::ALL.map(WorkerBackend::name),
                )?;
                out.worker_dir = worker_dir_text(w, wat, "dir")?;
            }
        }
        if let Some(mir) = sub(t, at, "mirror")? {
            let at = &format!("{at} の [mirror]");
            only_keys(mir, at, &MIRROR_KEYS)?;
            out.mirror_enabled = flag(mir, at, "enabled")?;
            out.mirror_label_prefix = mirror_label_prefix_text(mir, at, "label_prefix")?;
            out.mirror_allowed_actors = actor_list(mir, at, "allowed_actors")?;
        }
        Ok(out)
    }
}

/// TOML の文 (`at` は場所の名前) を読み、形の版を確かめる。
fn read_toml(text: &str, at: &str) -> Result<toml::Table> {
    let t: toml::Table = toml::from_str(text).map_err(|e| {
        Error::config(format!(
            "{at} を TOML として読めません: {}",
            e.message().lines().next().unwrap_or_default()
        ))
    })?;
    match t.get("schema").map(toml::Value::as_integer) {
        Some(Some(1)) => Ok(t),
        Some(Some(n)) if n > 1 => Err(Error::config(format!(
            "{at} は新しい形 (schema {n}) です。道具が古いので使いません (dotfiles を反映して pjp-tools を新しくする)"
        ))),
        _ => Err(Error::config(format!("{at} の頭に schema = 1 を書く"))),
    }
}

/// repo の設定の場所 (既定の branch)。
pub const REPO_CONFIG: &str = ".pjp/mq.toml";
/// 組み込み既定の由来名。
pub const BUILTIN_ORIGIN: &str = "組み込み既定";

/// 設定の全部のキー (表示の順)。
const ALL_CONFIG_KEYS: [&str; 35] = [
    "merge.mode",
    "merge.method",
    "merge.advisory_checks",
    "merge.allow_no_checks",
    "merge.approval_ttl_seconds",
    "merge.allowed_pr_authors",
    "merge.require_up_to_date",
    "merge.auto_update_branch",
    "merge.max_update_branch_attempts",
    "release.strategy",
    "release.debounce_seconds",
    "release.max_hold_seconds",
    "release.bump_pr_auto_merge",
    "release.bump_pr_patterns",
    "release.tag_prefix",
    "release.workflow",
    "release.workflow_ref",
    "release.bot_pr_authors",
    "release.bot_pr_labels",
    "release.skip_main_ci_on_same_tree",
    "release.release_workflow",
    "release.allowed_pr_authors",
    "release.worker.enabled",
    "release.worker.daily_limit",
    "release.worker.cli",
    "release.worker.account",
    "release.worker.level",
    "release.worker.model",
    "release.worker.effort",
    "release.worker.machine",
    "release.worker.backend",
    "release.worker.dir",
    "mirror.enabled",
    "mirror.label_prefix",
    "mirror.allowed_actors",
];

/// `doctor` で常に出す基本 8 キー。
const CORE_ORIGIN_KEYS: [&str; 8] = [
    "merge.mode",
    "merge.approval_ttl_seconds",
    "merge.require_up_to_date",
    "merge.auto_update_branch",
    "merge.max_update_branch_attempts",
    "release.strategy",
    "release.debounce_seconds",
    "release.max_hold_seconds",
];

/// `Layer` の指定済みキーだけを `MqConfig` に上書きし、指定があったキーの由来を `origins` に記録する。release 専用ワーカーの cli・アカウント・
/// 強さは、段をまたいで決めるので、ここでは見ない ([`settle_worker`]・[`settle_account`])。
fn overlay_layer(
    c: &mut MqConfig,
    l: &Layer,
    origin: &str,
    mut origins: Option<&mut BTreeMap<&'static str, String>>,
) {
    let mut mark = |key: &'static str| {
        if let Some(m) = origins.as_deref_mut() {
            m.insert(key, origin.to_owned());
        }
    };
    if let Some(v) = l.mode {
        c.merge.mode = v;
        mark("merge.mode");
    }
    if let Some(v) = l.method {
        c.merge.method = Some(v);
        mark("merge.method");
    }
    if let Some(v) = &l.advisory_checks {
        c.merge.advisory_checks.clone_from(v);
        mark("merge.advisory_checks");
    }
    if let Some(v) = l.allow_no_checks {
        c.merge.allow_no_checks = v;
        mark("merge.allow_no_checks");
    }
    if let Some(v) = l.approval_ttl_seconds {
        c.merge.approval_ttl_seconds = v;
        mark("merge.approval_ttl_seconds");
    }
    if let Some(v) = &l.merge_allowed_pr_authors {
        c.merge.allowed_pr_authors = Some(v.clone());
        mark("merge.allowed_pr_authors");
    }
    if let Some(v) = l.require_up_to_date {
        c.merge.require_up_to_date = v;
        mark("merge.require_up_to_date");
    }
    if let Some(v) = l.auto_update_branch {
        c.merge.auto_update_branch = v;
        mark("merge.auto_update_branch");
    }
    if let Some(v) = l.max_update_branch_attempts {
        c.merge.max_update_branch_attempts = v;
        mark("merge.max_update_branch_attempts");
    }
    if let Some(v) = l.strategy {
        c.release.strategy = v;
        mark("release.strategy");
    }
    if let Some(v) = l.debounce_seconds {
        c.release.debounce_seconds = v;
        mark("release.debounce_seconds");
    }
    if let Some(v) = l.max_hold_seconds {
        c.release.max_hold_seconds = v;
        mark("release.max_hold_seconds");
    }
    if let Some(v) = l.bump_pr_auto_merge {
        c.release.bump_pr_auto_merge = v;
        mark("release.bump_pr_auto_merge");
    }
    if let Some(v) = &l.bump_pr_patterns {
        c.release.bump_pr_patterns.clone_from(v);
        mark("release.bump_pr_patterns");
    }
    if let Some(v) = &l.tag_prefix {
        c.release.tag_prefix.clone_from(v);
        mark("release.tag_prefix");
    }
    if let Some(v) = &l.workflow {
        c.release.workflow = Some(v.clone());
        mark("release.workflow");
    }
    if let Some(v) = &l.workflow_ref {
        c.release.workflow_ref = Some(v.clone());
        mark("release.workflow_ref");
    }
    if let Some(v) = &l.bot_pr_authors {
        c.release.bot_pr_authors.clone_from(v);
        mark("release.bot_pr_authors");
    }
    if let Some(v) = &l.bot_pr_labels {
        c.release.bot_pr_labels.clone_from(v);
        mark("release.bot_pr_labels");
    }
    if let Some(v) = l.skip_main_ci_on_same_tree {
        c.release.skip_main_ci_on_same_tree = v;
        mark("release.skip_main_ci_on_same_tree");
    }
    if let Some(v) = &l.release_workflow {
        c.release.release_workflow = Some(v.clone());
        mark("release.release_workflow");
    }
    if let Some(v) = &l.release_allowed_pr_authors {
        c.release.allowed_pr_authors = Some(v.clone());
        mark("release.allowed_pr_authors");
    }
    if let Some(v) = l.worker_enabled {
        c.release.worker.enabled = v;
        mark("release.worker.enabled");
    }
    if let Some(v) = l.worker_daily_limit {
        c.release.worker.daily_limit = v;
        mark("release.worker.daily_limit");
    }
    if let Some(v) = &l.worker_machine {
        c.release.worker.machine = Some(v.clone());
        mark("release.worker.machine");
    }
    if let Some(v) = l.worker_backend {
        c.release.worker.backend = v;
        mark("release.worker.backend");
    }
    if let Some(v) = &l.worker_dir {
        c.release.worker.dir = Some(v.clone());
        mark("release.worker.dir");
    }
    if let Some(v) = l.mirror_enabled {
        c.mirror.enabled = v;
        mark("mirror.enabled");
    }
    if let Some(v) = &l.mirror_label_prefix {
        c.mirror.label_prefix.clone_from(v);
        mark("mirror.label_prefix");
    }
    if let Some(v) = &l.mirror_allowed_actors {
        c.mirror.allowed_actors.clone_from(v);
        mark("mirror.allowed_actors");
    }
}

fn parse_repo_layer(content: &str) -> Result<Layer> {
    let t = read_toml(content, REPO_CONFIG)?;
    only_keys(&t, REPO_CONFIG, &["schema", "merge", "release", "mirror"])?;
    let l = Layer::read(&t, REPO_CONFIG)?;
    if l.worker_dir.is_some() {
        return Err(Error::config(format!(
            "{REPO_CONFIG} の [release.worker].dir は指定できません (ワーカーの起動ディレクトリは手元の ~/.config/pjp/mq.toml でのみ指定する)"
        )));
    }
    if l.worker_account.is_some() {
        return Err(Error::config(format!(
            "{REPO_CONFIG} の [release.worker].account は指定できません (アカウントは PC ごとに違うので、手元の ~/.config/pjp/{HOST_CONFIG} か ~/.config/pjp/{USER_CONFIG} でのみ指定する)"
        )));
    }
    Ok(l)
}

/// repo の `.pjp/mq.toml` の中身 (無ければ None) を、既定の値に重ねる。
pub fn repo_config(content: Option<&str>) -> Result<MqConfig> {
    let mut c = MqConfig::default();
    let Some(content) = content else {
        return Ok(c);
    };
    let l = parse_repo_layer(content)?;
    overlay_layer(&mut c, &l, REPO_CONFIG, None);
    settle_worker(
        &mut c,
        &[l.worker_source(REPO_CONFIG, Place::Base)],
        &mut BTreeMap::new(),
        &mut Vec::new(),
        &mut Vec::new(),
    );
    Ok(c)
}

/// `[[defaults]]` ルールの具体度 (低い順: 広域 `owner/*` < 完全一致 `owner/repo`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleScope {
    /// `owner/*` または `host/owner/*`。
    OwnerWildcard,
    /// `owner/repo` または `host/owner/repo`。
    ExactRepo,
}

/// `[[defaults]]` の `match`・`exclude` に書ける repo パターン (ASCII 小文字正規化済み)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoPattern {
    OwnerWildcard { host: String, owner: String },
    Exact(RepoKey),
}

impl RepoPattern {
    pub fn parse(text: &str) -> Result<Self> {
        let bad = || {
            Error::config(format!(
                "repo パターンとして読めません: {text:?} (owner/*・host/owner/*・owner/repo・host/owner/repo の形。*/* や部分ワイルドカードは不可)"
            ))
        };
        let trimmed = text.trim();
        let parts: Vec<&str> = trimmed.split('/').collect();
        match parts.as_slice() {
            [owner, "*"] => match (RepoKey::clean_host(GITHUB), RepoKey::clean_part(owner)) {
                (Some(host), Some(owner)) => Ok(Self::OwnerWildcard { host, owner }),
                _ => Err(bad()),
            },
            [host, owner, "*"] => match (RepoKey::clean_host(host), RepoKey::clean_part(owner)) {
                (Some(host), Some(owner)) => Ok(Self::OwnerWildcard { host, owner }),
                _ => Err(bad()),
            },
            [_, _] | [_, _, _] => {
                if trimmed.contains('*') {
                    return Err(bad());
                }
                RepoKey::parse(trimmed).map(Self::Exact).map_err(|_| bad())
            }
            _ => Err(bad()),
        }
    }

    pub fn scope(&self) -> RuleScope {
        match self {
            Self::OwnerWildcard { .. } => RuleScope::OwnerWildcard,
            Self::Exact(_) => RuleScope::ExactRepo,
        }
    }

    pub fn matches(&self, repo: &RepoKey) -> bool {
        match self {
            Self::OwnerWildcard { host, owner } => repo.host() == host && repo.owner() == owner,
            Self::Exact(k) => k == repo,
        }
    }
}

impl fmt::Display for RepoPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OwnerWildcard { host, owner } => {
                if host != GITHUB {
                    write!(f, "{host}/")?;
                }
                write!(f, "{owner}/*")
            }
            Self::Exact(k) => fmt::Display::fmt(k, f),
        }
    }
}

/// `.pjp/mq.toml` 未配置 repo 向けの既定ルール (`[[defaults]]` の 1 要素)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultRule {
    /// 記述順 (1 始まり)。
    pub index: usize,
    pub name: Option<String>,
    pub scope: RuleScope,
    pub matches: Vec<RepoPattern>,
    pub exclude: Vec<RepoPattern>,
    pub visibility: Option<Vec<RepoVisibility>>,
    pub include_forks: bool,
    layer: Layer,
}

/// `[[defaults]]` に書けるトップレベルキー。
const DEFAULT_RULE_KEYS: [&str; 8] = [
    "name",
    "match",
    "exclude",
    "visibility",
    "include_forks",
    "merge",
    "release",
    "mirror",
];

fn rule_name_text(t: &toml::Table, at: &str, key: &str) -> Result<Option<String>> {
    text(t, at, key)?
        .map(|s| {
            let s = s.trim();
            if s.is_empty() || s.chars().any(char::is_control) {
                Err(bad_value(at, key, "空でなく制御文字を含まない文字列にする"))
            } else {
                Ok(s.to_owned())
            }
        })
        .transpose()
}

fn pattern_list(
    t: &toml::Table,
    at: &str,
    key: &str,
    allow_empty: bool,
) -> Result<Option<Vec<RepoPattern>>> {
    let Some(raw) = texts(t, at, key)? else {
        return Ok(None);
    };
    if raw.is_empty() && !allow_empty {
        return Err(bad_value(
            at,
            key,
            "1 つ以上のパターン (owner/* か owner/repo) の配列にする",
        ));
    }
    let mut out = Vec::with_capacity(raw.len());
    for item in &raw {
        let p =
            RepoPattern::parse(item).map_err(|e| Error::config(format!("{at} の {key}: {e}")))?;
        if !out.contains(&p) {
            out.push(p);
        }
    }
    Ok(Some(out))
}

fn visibility_list(t: &toml::Table, at: &str, key: &str) -> Result<Option<Vec<RepoVisibility>>> {
    let Some(raw) = texts(t, at, key)? else {
        return Ok(None);
    };
    if raw.is_empty() {
        return Err(bad_value(
            at,
            key,
            "1 つ以上の公開範囲 (public・private・internal) の配列にする",
        ));
    }
    let mut out = Vec::with_capacity(raw.len());
    for item in &raw {
        let v = RepoVisibility::from_name(item)
            .ok_or_else(|| bad_value(at, key, " public・private・internal の配列にする"))?;
        if !out.contains(&v) {
            out.push(v);
        }
    }
    Ok(Some(out))
}

fn validate_default_layer(
    l: &Layer,
    scope: RuleScope,
    has_mirror_table: bool,
    at: &str,
) -> Result<()> {
    if has_mirror_table
        || l.mirror_enabled.is_some()
        || l.mirror_label_prefix.is_some()
        || l.mirror_allowed_actors.is_some()
    {
        return Err(Error::config(format!(
            "{at} では mirror を設定できません (repo の {REPO_CONFIG} で明示する)"
        )));
    }
    if l.worker_enabled == Some(true) {
        return Err(Error::config(format!(
            "{at} では release.worker.enabled = true を設定できません (repo の {REPO_CONFIG} で明示する)"
        )));
    }
    if scope == RuleScope::OwnerWildcard {
        if l.allow_no_checks.is_some() {
            return Err(Error::config(format!(
                "{at} (広域 owner/*) では merge.allow_no_checks を設定できません"
            )));
        }
        if l.advisory_checks.is_some() {
            return Err(Error::config(format!(
                "{at} (広域 owner/*) では merge.advisory_checks を設定できません"
            )));
        }
        if l.require_up_to_date == Some(false) {
            return Err(Error::config(format!(
                "{at} (広域 owner/*) では merge.require_up_to_date = false を設定できません (完全一致 owner/repo か repo の {REPO_CONFIG} で指定する)"
            )));
        }
        if let Some(s) = l.strategy
            && !matches!(s, ReleaseStrategy::None | ReleaseStrategy::Ai)
        {
            return Err(Error::config(format!(
                "{at} (広域 owner/*) の release.strategy は none か ai だけ指定できます ({})",
                s.name()
            )));
        }
        for (present, key) in [
            (l.bump_pr_patterns.is_some(), "release.bump_pr_patterns"),
            (l.tag_prefix.is_some(), "release.tag_prefix"),
            (l.workflow.is_some(), "release.workflow"),
            (l.workflow_ref.is_some(), "release.workflow_ref"),
            (l.bot_pr_authors.is_some(), "release.bot_pr_authors"),
            (l.bot_pr_labels.is_some(), "release.bot_pr_labels"),
            (l.release_workflow.is_some(), "release.release_workflow"),
        ] {
            if present {
                return Err(Error::config(format!(
                    "{at} (広域 owner/*) では {key} を設定できません (完全一致 owner/repo か repo の {REPO_CONFIG} で指定する)"
                )));
            }
        }
    }
    Ok(())
}

impl DefaultRule {
    fn read(index: usize, t: &toml::Table, root_at: &str) -> Result<Self> {
        let at = format!("{root_at} の [[defaults]] #{index}");
        only_keys(t, &at, &DEFAULT_RULE_KEYS)?;
        let name = rule_name_text(t, &at, "name")?;
        let matches = pattern_list(t, &at, "match", false)?
            .ok_or_else(|| Error::config(format!("{at} に match がありません")))?;
        let scope = matches[0].scope();
        if matches.iter().any(|p| p.scope() != scope) {
            return Err(Error::config(format!(
                "{at} の match で広域 (owner/*) と完全一致 (owner/repo) は混在できません"
            )));
        }
        let exclude = pattern_list(t, &at, "exclude", true)?.unwrap_or_default();
        let visibility = visibility_list(t, &at, "visibility")?;
        let default_include_forks = match scope {
            RuleScope::OwnerWildcard => false,
            RuleScope::ExactRepo => true,
        };
        let include_forks = flag(t, &at, "include_forks")?.unwrap_or(default_include_forks);
        let layer = Layer::read(t, &at)?;
        validate_default_layer(&layer, scope, t.contains_key("mirror"), &at)?;
        Ok(Self {
            index,
            name,
            scope,
            matches,
            exclude,
            visibility,
            include_forks,
            layer,
        })
    }

    /// 人に見せるルール名 (`[[defaults]] #1 "name" (owner/*)` 等)。
    pub fn label(&self) -> String {
        let pats = self
            .matches
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        match &self.name {
            Some(n) => format!("[[defaults]] #{} \"{n}\" ({pats})", self.index),
            None => format!("[[defaults]] #{} ({pats})", self.index),
        }
    }

    /// `match` のいずれかに当たるか。
    fn matches_target(&self, repo: &RepoKey) -> bool {
        self.matches.iter().any(|p| p.matches(repo))
    }

    /// `match` に当たり、かつ `exclude` に当たらないか (静的なパターン判定)。
    fn matches_static(&self, repo: &RepoKey) -> bool {
        self.matches_target(repo) && !self.exclude.iter().any(|p| p.matches(repo))
    }

    /// `match` に当たったルールが、フィルタ (`exclude`・`visibility`・`include_forks`) を通るか。弾かれたら理由を返す。
    fn filter_skip_reason(&self, repo: &RepoKey, meta: &RepoMeta) -> Option<String> {
        if let Some(ex) = self.exclude.iter().find(|p| p.matches(repo)) {
            return Some(format!("exclude ({ex}) に一致"));
        }
        if let Some(allowed) = &self.visibility {
            let allowed_names = || {
                allowed
                    .iter()
                    .map(|v| v.name())
                    .collect::<Vec<_>>()
                    .join("・")
            };
            match meta.visibility {
                None => {
                    return Some(format!(
                        "visibility が観測できないため除外 (許可: {})",
                        allowed_names()
                    ));
                }
                Some(v) if !allowed.contains(&v) => {
                    return Some(format!(
                        "visibility={} が許可 ({}) 外",
                        v.name(),
                        allowed_names()
                    ));
                }
                Some(_) => {}
            }
        }
        if !self.include_forks {
            match meta.is_fork {
                Some(false) => {}
                Some(true) => return Some("fork のため除外 (include_forks = false)".to_owned()),
                None => {
                    return Some("fork か観測できないため除外 (include_forks = false)".to_owned());
                }
            }
        }
        None
    }
}

/// 設定の土台がどこから決まったか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseKind {
    /// repo の既定 branch に `.pjp/mq.toml` がある。
    RepoFile,
    /// `.pjp/mq.toml` が無く、一致した `[[defaults]]` を組み込み既定へ重ねた。
    GlobalDefaults,
    /// `.pjp/mq.toml` が無く、一致する `[[defaults]]` も無いため組み込み既定のまま。
    BuiltinDefault,
}

/// `match` には当たったが適用されなかった `[[defaults]]` ルールと、その理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedDefaultRule {
    pub label: String,
    pub reason: String,
}

/// 3 段階解決の結果 (`UserConfig::resolve`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConfig {
    pub config: MqConfig,
    pub base_kind: BaseKind,
    /// 適用された `[[defaults]]` ルールの表示名 (適用順: 広域 → 完全一致)。
    pub applied_defaults: Vec<String>,
    /// `match` に一致したがフィルタまたは `.pjp/mq.toml` 存在により適用されなかったルール。
    pub skipped_defaults: Vec<SkippedDefaultRule>,
    /// 全部の設定キーの最終的な由来 (`key` -> 由来ラベル)。
    pub origins: BTreeMap<&'static str, String>,
    /// 手元の全体設定・repo 別設定で実際に厳格化された変更の明細。
    pub tightened: Vec<String>,
    /// 緩める方向のため使わなかった手元の値のわけ (従来の `apply().1` と同じ)。
    pub unused_notes: Vec<String>,
}

impl ResolvedConfig {
    /// `doctor` 向けの項目由来要約 (基本 5 キー + 組み込み既定以外の全キー)。
    pub fn origin_summary(&self) -> String {
        let mut items = Vec::new();
        for key in ALL_CONFIG_KEYS {
            let origin = self.origins.get(key).map_or(BUILTIN_ORIGIN, String::as_str);
            if CORE_ORIGIN_KEYS.contains(&key) || origin != BUILTIN_ORIGIN {
                items.push(format!("{key} ← {origin}"));
            }
        }
        items.join("・")
    }
}

/// 手元の、このホストだけの設定のファイルの名前 ([`USER_CONFIG`] の隣)。
pub const HOST_CONFIG: &str = "mq.host.toml";
/// [`HOST_CONFIG`] の見本。配る側 (Nix の module と Windows の runner) は、これと同じ形で書く。
pub const HOST_CONFIG_SAMPLE: &str = include_str!("../assets/host-mq.toml");
/// [`HOST_CONFIG`] の `[release.worker]` に書けるキー。
const HOST_WORKER_KEYS: [&str; 5] = ["cli", "account", "level", "model", "effort"];

/// このホストだけの、release 専用ワーカーの値 ([`HOST_CONFIG`])。cli だけは必ずある。強さは、書かない・`level`・`model` と `effort` の両方のどれか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostWorker {
    pub cli: WorkerCli,
    pub account: Option<Account>,
    pub level: Option<AgentLevel>,
    pub model: Option<String>,
    pub effort: Option<WorkerEffort>,
    /// dotfiles がホストの値から書いたものか (手で書いたものなら false)。頭のコメントで見分ける。
    pub deployed: bool,
}

impl HostWorker {
    pub fn parse(content: &str, at: &str) -> Result<Self> {
        let t = read_toml(content, at)?;
        only_keys(&t, at, &["schema", "release"])?;
        let empty = toml::Table::new();
        let release = sub(&t, at, "release")?.unwrap_or(&empty);
        let at = &format!("{at} の [release]");
        only_keys(release, at, &["worker"])?;
        let w = sub(release, at, "worker")?.unwrap_or(&empty);
        let at = &format!("{at} の [worker]");
        only_keys(w, at, &HOST_WORKER_KEYS)?;
        let cli = named(
            w,
            at,
            "cli",
            WorkerCli::from_name,
            &WorkerCli::ALL.map(WorkerCli::name),
        )?;
        let account = worker_account(w, at)?;
        let level = worker_level(w, at)?;
        let model = worker_model_text(w, at, "model")?;
        let effort = named(
            w,
            at,
            "effort",
            WorkerEffort::from_name,
            &WorkerEffort::ALL.map(WorkerEffort::name),
        )?;
        let Some(cli) = cli else {
            return Err(Error::config(format!("{at} に cli がありません")));
        };
        for (there, missing) in [(model.is_some(), "effort"), (effort.is_some(), "model")] {
            if there && !w.contains_key(missing) {
                return Err(Error::config(format!(
                    "{at} に {missing} がありません (model と effort は、2 つとも書くか、2 つとも書かない)"
                )));
            }
        }
        let mark = HOST_CONFIG_SAMPLE.lines().nth(1).unwrap_or_default();
        Ok(Self {
            cli,
            account,
            level,
            model,
            effort,
            deployed: content.lines().any(|l| l.trim_end() == mark),
        })
    }

    fn worker_source(&self) -> WorkerSource<'_> {
        WorkerSource {
            from: HOST_ORIGIN,
            place: Place::Host,
            cli: Some(self.cli),
            account: self.account.as_ref(),
            level: self.level,
            model: self.model.as_deref(),
            effort: self.effort,
        }
    }
}

/// 手元の設定 (`~/.config/pjp/mq.toml`)。
/// - `[[defaults]]` は `.pjp/mq.toml` が無い repo にだけ既定値として重ねる (広域 → 完全一致の順)。
/// - トップレベルの `[merge]`・`[release]`・`[mirror]` と `[repos."<host/owner/repo>"]` は、土台より**厳しくする方にだけ**重ねる。
///   緩める値は使わず、わけを返す ([`UserConfig::apply`]・[`UserConfig::resolve`])。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserConfig {
    pub defaults: Vec<DefaultRule>,
    all: Layer,
    repos: BTreeMap<RepoKey, Layer>,
    /// 常駐が、することが無くなってから終わるまでの秒 (`[worker]` の `idle_seconds`)。
    pub idle_seconds: Option<i64>,
    /// このホストだけの値 ([`HOST_CONFIG`]。無ければ None)。`mq.toml` の値より先に効く。
    pub host: Option<HostWorker>,
}

/// 手元の設定のファイルの名前 (`<XDG_CONFIG_HOME>/pjp/` の下)。
pub const USER_CONFIG: &str = "mq.toml";

impl UserConfig {
    pub fn parse(content: &str, at: &str) -> Result<Self> {
        let t = read_toml(content, at)?;
        only_keys(
            &t,
            at,
            &[
                "schema", "defaults", "merge", "release", "mirror", "repos", "worker",
            ],
        )?;
        let mut defaults = Vec::new();
        if let Some(raw_defaults) = t.get("defaults") {
            let arr = raw_defaults.as_array().ok_or_else(|| {
                Error::config(format!("{at} の defaults は [[defaults]] の表の配列にする"))
            })?;
            for (idx, item) in arr.iter().enumerate() {
                let rule_idx = idx + 1;
                let toml::Value::Table(rt) = item else {
                    return Err(Error::config(format!(
                        "{at} の [[defaults]] #{rule_idx} は表にする"
                    )));
                };
                defaults.push(DefaultRule::read(rule_idx, rt, at)?);
            }
        }
        let mut out = Self {
            defaults,
            all: Layer::read(&t, at)?,
            ..Self::default()
        };
        if let Some(w) = sub(&t, at, "worker")? {
            let at = &format!("{at} の [worker]");
            only_keys(w, at, &["idle_seconds"])?;
            out.idle_seconds = seconds(w, at, "idle_seconds")?;
        }
        for (name, v) in sub(&t, at, "repos")?.into_iter().flatten() {
            let at = format!("{at} の [repos.\"{name}\"]");
            let key = RepoKey::parse(name).map_err(|e| Error::config(format!("{at}: {e}")))?;
            let toml::Value::Table(r) = v else {
                return Err(Error::config(format!("{at} は表にする")));
            };
            only_keys(r, &at, &["merge", "release", "mirror"])?;
            if out.repos.insert(key, Layer::read(r, &at)?).is_some() {
                return Err(Error::config(format!("{at} が 2 つあります")));
            }
        }
        Ok(out)
    }

    /// `base` (repo の設定) に、手元の値を重ねる。返りは使う設定と、緩める方なので使わなかった値のわけ。
    pub fn apply(&self, repo: &RepoKey, base: MqConfig) -> (MqConfig, Vec<String>) {
        let (mut c, mut notes) = (base, Vec::new());
        let w = c.release.worker.clone();
        let wrote = WorkerSource {
            from: "repo",
            place: Place::Base,
            cli: w.cli,
            account: None,
            level: w.level,
            model: w.model.as_deref(),
            effort: w.effort_explicit.then_some(w.effort),
        };
        self.overlay_local(
            repo,
            &mut c,
            &[wrote],
            &[],
            &mut BTreeMap::new(),
            &mut Vec::new(),
            &mut notes,
        );
        (c, notes)
    }

    /// 土台 `c` に、このホストの値・手元の全体・手元の repo ごとの値を、この順で重ねる。`repo_sources` と `default_sources` は、土台に入って
    /// いる repo の設定と `[[defaults]]` (強い順) の、release 専用ワーカーの値。
    #[expect(
        clippy::too_many_arguments,
        reason = "apply と resolve だけが、解決の途中の控えをそのまま渡す"
    )]
    fn overlay_local(
        &self,
        repo: &RepoKey,
        c: &mut MqConfig,
        repo_sources: &[WorkerSource<'_>],
        default_sources: &[WorkerSource<'_>],
        origins: &mut BTreeMap<&'static str, String>,
        tightened: &mut Vec<String>,
        notes: &mut Vec<String>,
    ) {
        let mut caps = vec![(USER_ORIGIN, &self.all)];
        caps.extend(self.repos.get(repo).map(|l| (USER_REPO_ORIGIN, l)));
        let mut sources = repo_sources.to_vec();
        sources.extend(self.host.as_ref().map(HostWorker::worker_source));
        sources.extend_from_slice(default_sources);
        sources.extend(
            caps.iter()
                .map(|(from, l)| l.worker_source(from, Place::Cap)),
        );
        settle_worker(c, &sources, origins, tightened, notes);
        for (from, l) in caps {
            tighten(c, l, from, Some(origins), Some(tightened), notes);
        }
    }

    /// 3 段階解決パイプライン:
    /// 1. Stage 1: `.pjp/mq.toml` があればそれのみ (`[[defaults]]` 不適用)。無ければ一致した `[[defaults]]` を
    ///    広域 (`owner/*`) → 完全一致 (`owner/repo`) の順 (同階層は記述順) に組み込み既定へ重ねる。
    /// 2. Stage 2: トップレベル `[merge]`・`[release]`・`[mirror]` で `tighten()`。
    /// 3. Stage 3: `[repos."owner/repo"]` で `tighten()`。
    ///
    /// release 専用ワーカーの cli と強さだけは、repo の設定の次に、このホストだけの値 ([`HostWorker`]) が効く ([`settle_worker`])。
    ///
    /// release 専用ワーカーのアカウントは、この 3 段階によらない ([`settle_account`])。repo の設定には書けず、ワーカーは `.pjp/mq.toml` のある repo でだけ
    /// 起きるので、`[[defaults]]` に書いたものは、`.pjp/mq.toml` のある repo にも効かせる (規則のフィルタは同じに掛ける)。
    pub fn resolve(
        &self,
        repo: &RepoKey,
        source: &RepoConfigSource,
        meta: &RepoMeta,
    ) -> Result<ResolvedConfig> {
        let mut config = MqConfig::default();
        let mut origins: BTreeMap<&'static str, String> = ALL_CONFIG_KEYS
            .into_iter()
            .map(|k| (k, BUILTIN_ORIGIN.to_owned()))
            .collect();
        let mut applied_defaults = Vec::new();
        let mut skipped_defaults = Vec::new();
        let mut matched_rules: Vec<&DefaultRule> = Vec::new();
        // アカウントを見る規則と、その表示名
        let mut account_rules: Vec<(&DefaultRule, String)> = Vec::new();
        let mut repo_layer = None;

        let base_kind = match source {
            RepoConfigSource::InvalidObject => {
                return Err(Error::config(format!(
                    "{REPO_CONFIG} が通常のファイル (Blob) ではありません"
                )));
            }
            RepoConfigSource::Present(raw) => {
                let layer = parse_repo_layer(raw)?;
                overlay_layer(&mut config, &layer, REPO_CONFIG, Some(&mut origins));
                repo_layer = Some(layer);
                for rule in &self.defaults {
                    if !rule.matches_target(repo) {
                        continue;
                    }
                    let label = rule.label();
                    let filtered = rule.filter_skip_reason(repo, meta);
                    let reason = match (&rule.layer.worker_account, filtered) {
                        (None, _) => format!("repo に {REPO_CONFIG} があるため使わない"),
                        (Some(_), Some(filtered)) => filtered,
                        (Some(_), None) => {
                            account_rules.push((rule, label.clone()));
                            format!(
                                "repo に {REPO_CONFIG} があるため、release.worker.account のほかは使わない"
                            )
                        }
                    };
                    skipped_defaults.push(SkippedDefaultRule { label, reason });
                }
                BaseKind::RepoFile
            }
            RepoConfigSource::Absent => {
                for rule in &self.defaults {
                    if !rule.matches_target(repo) {
                        continue;
                    }
                    if let Some(reason) = rule.filter_skip_reason(repo, meta) {
                        skipped_defaults.push(SkippedDefaultRule {
                            label: rule.label(),
                            reason,
                        });
                    } else {
                        matched_rules.push(rule);
                    }
                }
                // 広域 (OwnerWildcard) → 完全一致 (ExactRepo) の具体度順 (同階層は記述順を維持)
                matched_rules.sort_by_key(|r| r.scope);
                for rule in &matched_rules {
                    let label = rule.label();
                    overlay_layer(&mut config, &rule.layer, &label, Some(&mut origins));
                    account_rules.push((rule, label.clone()));
                    applied_defaults.push(label);
                }
                if matched_rules.is_empty() {
                    BaseKind::BuiltinDefault
                } else {
                    BaseKind::GlobalDefaults
                }
            }
        };

        let mut tightened = Vec::new();
        let mut unused_notes = Vec::new();
        let repo_sources: Vec<WorkerSource<'_>> = repo_layer
            .iter()
            .map(|l| l.worker_source(REPO_CONFIG, Place::Base))
            .collect();
        // 後に重ねた規則ほど強い
        let default_sources: Vec<WorkerSource<'_>> = matched_rules
            .iter()
            .zip(&applied_defaults)
            .rev()
            .map(|(rule, label)| rule.layer.worker_source(label, Place::Base))
            .collect();
        self.overlay_local(
            repo,
            &mut config,
            &repo_sources,
            &default_sources,
            &mut origins,
            &mut tightened,
            &mut unused_notes,
        );

        // アカウントは、このホストの値の次に、狭い所 (repo ごと → 完全一致の規則 → 広域の規則 → 全体) から見る
        account_rules.sort_by_key(|(rule, _)| rule.scope);
        let this_repo = self.repos.get(repo);
        let mut account_sources: Vec<WorkerSource<'_>> = Vec::new();
        account_sources.extend(self.host.as_ref().map(HostWorker::worker_source));
        account_sources.extend(this_repo.map(|l| l.worker_source(USER_REPO_ORIGIN, Place::Cap)));
        account_sources.extend(
            account_rules
                .iter()
                .rev()
                .map(|(rule, label)| rule.layer.worker_source(label, Place::Base)),
        );
        account_sources.push(self.all.worker_source(USER_ORIGIN, Place::Cap));
        settle_account(
            &mut config,
            &account_sources,
            &mut origins,
            &mut unused_notes,
        );

        Ok(ResolvedConfig {
            config,
            base_kind,
            applied_defaults,
            skipped_defaults,
            origins,
            tightened,
            unused_notes,
        })
    }

    /// `pjp mq submit` で `--ttl` 省略時に使う承認期限の既定 (秒)。
    /// 組み込み既定と、`repo` に静的に一致しうる `[[defaults]]` の `approval_ttl_seconds` の最大値を取り、
    /// そこからトップレベル `[merge]` と `[repos."owner/repo".merge]` の厳格化上限 (`min`) を掛ける。
    pub fn submit_default_ttl(&self, repo: &RepoKey) -> i64 {
        let mut ttl = MqConfig::default().merge.approval_ttl_seconds;
        for rule in &self.defaults {
            if rule.matches_static(repo)
                && let Some(n) = rule.layer.approval_ttl_seconds
            {
                ttl = ttl.max(n);
            }
        }
        if let Some(n) = self.all.approval_ttl_seconds {
            ttl = ttl.min(n);
        }
        if let Some(n) = self.repos.get(repo).and_then(|l| l.approval_ttl_seconds) {
            ttl = ttl.min(n);
        }
        ttl
    }
}

/// 手元の全体の設定 (`mq.toml` のトップレベル) の由来の名前。
const USER_ORIGIN: &str = "手元の全体の設定";
/// 手元の repo ごとの設定 (`mq.toml` の `[repos."…"]`) の由来の名前。
const USER_REPO_ORIGIN: &str = "手元のこの repo の設定";
/// このホストだけの設定 ([`HOST_CONFIG`]) の由来の名前。
pub const HOST_ORIGIN: &str = "このホストの設定 (mq.host.toml)";

/// release 専用ワーカーの cli・アカウント・強さ (level か、model と effort) を書ける所 1 つ (設定の 1 つの表)。
#[derive(Debug, Clone, Copy)]
struct WorkerSource<'a> {
    /// 由来の名前。
    from: &'a str,
    place: Place,
    cli: Option<WorkerCli>,
    account: Option<&'a Account>,
    level: Option<AgentLevel>,
    model: Option<&'a str>,
    effort: Option<WorkerEffort>,
}

/// [`WorkerSource`] の強さの効き方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// 土台 (repo の設定か、`[[defaults]]` の規則)。強い所の値が、弱い所の値を置き換える。
    Base,
    /// このホストだけの値。もっと強い所 (repo) が決めていれば下げる方だけ、決めていなければそのまま効く。
    Host,
    /// 手元の `mq.toml` の、厳しくする層。決まっている値 (無ければ既定の値) から下げる方だけ効く。由来に「(厳格化)」を付け、決めたことを
    /// 厳格化の明細に残す。
    Cap,
}

impl Layer {
    fn worker_source<'a>(&'a self, from: &'a str, place: Place) -> WorkerSource<'a> {
        WorkerSource {
            from,
            place,
            cli: self.worker_cli,
            account: self.worker_account.as_ref(),
            level: self.worker_level,
            model: self.worker_model.as_deref(),
            effort: self.worker_effort,
        }
    }
}

/// 強い順に並べた `sources` から、release 専用ワーカーの cli と強さを決める。
///
/// - cli は、最初に書いてある所の値
/// - level は、効き方 ([`Place`]) に沿って 1 つに決める。CLI によらないので、その所の cli が負けていても使う
/// - model は、強い所から見て最初に level か model を書いた所で決まる。level なら、起こすときに対応表から引く (ここでは None)。直に書いた model は、
///   決まった cli と同じ cli を書いた所のものだけを使う (別の段の cli と混ざって「claude に gemini の model」のような組にしない)。cli を書いて
///   いない所の model は、どの CLI のものか分からないので使わない。CLI の既定モデルを指す [`WORKER_MODEL_DEFAULT`] だけは、どの CLI とも組にできる
/// - effort は、直に書いたものだけを level と同じ効き方で決める。level の effort は CLI で違うので、比べるのは CLI が決まった後
///
/// このホストの値に、起こす CLI で効く強さがあれば、それより後ろの所の level と effort は見ない (組の一部だけが替わらないように)。
fn settle_worker(
    c: &mut MqConfig,
    sources: &[WorkerSource<'_>],
    origins: &mut BTreeMap<&'static str, String>,
    tightened: &mut Vec<String>,
    notes: &mut Vec<String>,
) {
    const CLI: &str = "release.worker.cli";
    const LEVEL: &str = "release.worker.level";
    const MODEL: &str = "release.worker.model";
    const EFFORT: &str = "release.worker.effort";
    const UNSET: &str = "未指定";
    let mut won = |key: &'static str, s: &WorkerSource<'_>, before: &str, value: &str| {
        let origin = if s.place == Place::Cap {
            tightened.push(format!("{}: {key} ({before} → {value})", s.from));
            format!("{} (厳格化)", s.from)
        } else {
            s.from.to_owned()
        };
        origins.insert(key, origin);
    };

    let cli = sources.iter().find_map(|s| Some((s.cli?, s)));
    if let Some((v, s)) = cli {
        won(CLI, s, UNSET, v.name());
    }
    let is_picked = |own: WorkerCli| cli.is_some_and(|(v, _)| v == own);

    let host = sources.iter().position(|s| s.place == Place::Host);
    let host_sets = host.is_some_and(|i| {
        let h = &sources[i];
        h.level.is_some() || (h.effort.is_some() && h.cli.is_some_and(is_picked))
    });
    // 決まった level と、最初に level を決めた所
    let mut level: Option<(AgentLevel, usize)> = None;
    let mut effort: Option<WorkerEffort> = None;
    let mut effort_over_level = false;
    for (i, s) in sources.iter().enumerate() {
        let now = level.map(|(l, _)| l);
        let mut unused = |key: &str, why: &str| {
            notes.push(format!("{}の {key} は使わない ({why})", s.from));
        };
        if host_sets && host < Some(i) {
            let by_host = format!("{HOST_ORIGIN} が決めている");
            if s.place == Place::Cap && s.level.is_some() && s.level != now {
                unused(LEVEL, &by_host);
            }
            if s.place == Place::Cap && s.effort.is_some() && s.effort != effort {
                unused(EFFORT, &by_host);
            }
            continue;
        }
        match s.place {
            // 強い所の level は、弱い所の level も effort も置き換える
            Place::Base if now.is_some() => {}
            Place::Base => {
                if let Some(l) = s.level {
                    won(LEVEL, s, UNSET, l.name());
                    level = Some((l, i));
                    effort_over_level = effort.is_some();
                }
                if let (Some(e), None) = (s.effort, effort) {
                    won(EFFORT, s, UNSET, e.name());
                    effort = Some(e);
                }
            }
            Place::Host | Place::Cap => {
                let cap = s.place == Place::Cap;
                if let Some(l) = s.level {
                    let limit = now.or(cap.then_some(AgentLevel::DEFAULT));
                    if let Some(limit) = limit.filter(|limit| l > *limit) {
                        let limit = limit.name();
                        unused(
                            LEVEL,
                            &match (cap, now) {
                                (false, _) => format!("repo の {limit} より高い"),
                                (true, Some(_)) => format!("決まっている {limit} より高い"),
                                (true, None) => format!(
                                    "既定の {limit} より高い。上げるなら、repo の {REPO_CONFIG} か {HOST_CONFIG} に書く"
                                ),
                            },
                        );
                    } else {
                        effort_over_level = false;
                        if now != Some(l) {
                            won(LEVEL, s, now.map_or(UNSET, AgentLevel::name), l.name());
                            level = Some((l, level.map_or(i, |(_, first)| first)));
                        }
                    }
                }
                match (s.effort, s.cli) {
                    (Some(_), Some(own)) if !cap && !is_picked(own) => {
                        let own = own.name();
                        unused(EFFORT, &format!("{own} の値なので、別の CLI には使わない"));
                    }
                    (Some(e), _) => {
                        // level の effort は CLI が決まるまで分からないので、既定の値とは比べず、両方を残す
                        let default = (cap && now.is_none()).then_some(WorkerEffort::High);
                        let limit = effort.or(default);
                        if limit.is_some_and(|limit| e > limit) {
                            unused(EFFORT, "repo の effort より高い");
                        } else if effort != Some(e) {
                            let (before, value) = match (limit.filter(|limit| e < *limit), now) {
                                (Some(limit), _) => (limit.name().to_owned(), e.name().to_owned()),
                                (None, Some(l)) if effort.is_none() => (
                                    format!("level={} の effort", l.name()),
                                    format!("{} との低い方", e.name()),
                                ),
                                _ => (UNSET.to_owned(), e.name().to_owned()),
                            };
                            won(EFFORT, s, &before, &value);
                            effort = Some(e);
                        }
                    }
                    (None, _) => {}
                }
            }
        }
    }

    let fits = |s: &WorkerSource<'_>| match s.cli {
        Some(own) => is_picked(own),
        None => s.model == Some(WORKER_MODEL_DEFAULT),
    };
    let model = sources
        .iter()
        .enumerate()
        .filter(|(i, s)| fits(s) && level.is_none_or(|(_, first)| *i < first))
        .find_map(|(_, s)| Some((s.model?, s)));
    if let Some((v, s)) = model {
        won(MODEL, s, UNSET, v);
    }

    for s in sources {
        if let (Some(own), Some((picked, by))) = (s.cli, cli)
            && own != picked
        {
            notes.push(format!(
                "{}の {CLI} は使わない ({} が {} に決めている)",
                s.from,
                by.from,
                picked.name()
            ));
        }
        let Some(own) = s.model else { continue };
        let why = if fits(s) {
            match (model, level) {
                (Some((picked, by)), _) if picked != own => {
                    format!("{} が model を決めている", by.from)
                }
                (Some(_), _) | (None, None) => continue,
                (None, Some((_, first))) => {
                    format!("{} が level を決めている", sources[first].from)
                }
            }
        } else if let Some(cli) = s.cli {
            format!("{} の model なので、別の CLI には使わない", cli.name())
        } else {
            "cli を書いていないので、どの CLI の model か分からない。cli と一緒に書く".to_owned()
        };
        notes.push(format!("{}の {MODEL} は使わない ({why})", s.from));
    }

    let w = &mut c.release.worker;
    w.cli = cli.map(|(v, _)| v);
    w.level = level.map(|(l, _)| l);
    w.model = model.map(|(m, _)| m.to_owned());
    w.effort = effort.unwrap_or(WorkerEffort::High);
    w.effort_explicit = effort.is_some();
    w.effort_over_level = effort_over_level;
}

/// 強い順に並べた `sources` から、release 専用ワーカーのアカウントを決める。最初に書いてある所の値を、そのまま使う (上げ下げの無い値なので、厳格化とは
/// 数えない)。claude だけのものなので、その所の cli によらない。
fn settle_account(
    c: &mut MqConfig,
    sources: &[WorkerSource<'_>],
    origins: &mut BTreeMap<&'static str, String>,
    notes: &mut Vec<String>,
) {
    const ACCOUNT: &str = "release.worker.account";
    let mut written = sources.iter().filter_map(|s| Some((s.account?, s.from)));
    let Some((picked, by)) = written.next() else {
        return;
    };
    for (own, from) in written {
        if own != picked {
            let picked = picked.name();
            notes.push(format!(
                "{from}の {ACCOUNT} は使わない ({by} が {picked} に決めている)"
            ));
        }
    }
    origins.insert(ACCOUNT, by.to_owned());
    c.release.worker.account = Some(picked.clone());
}

/// `l` の値のうち、`c` より厳しいものだけを使う。release 専用ワーカーの cli・アカウント・強さは、ここでは見ない ([`settle_worker`]・
/// [`settle_account`])。
fn tighten(
    c: &mut MqConfig,
    l: &Layer,
    from: &str,
    mut origins: Option<&mut BTreeMap<&'static str, String>>,
    mut tightened: Option<&mut Vec<String>>,
    notes: &mut Vec<String>,
) {
    let mut loose = |key: &str, why: &str| {
        notes.push(format!("{from}の {key} は使わない ({why})"));
    };
    let mut record_tight = |key: &'static str, detail: String| {
        if let Some(m) = origins.as_deref_mut() {
            m.insert(key, format!("{from} (厳格化)"));
        }
        if let Some(t) = tightened.as_deref_mut() {
            t.push(format!("{from}: {key} ({detail})"));
        }
    };
    match l.mode {
        // 機械にするのは土台 (repo または [[defaults]]) が決める
        Some(MergeMode::Mechanical) if c.merge.mode != MergeMode::Mechanical => loose(
            "merge.mode = mechanical",
            "repo の .pjp/mq.toml が mechanical でない",
        ),
        Some(m) if m != c.merge.mode => {
            let prev = c.merge.mode.name();
            c.merge.mode = m;
            record_tight("merge.mode", format!("{prev} → {}", m.name()));
        }
        _ => {}
    }
    match (l.method, c.merge.method) {
        (Some(m), None) => {
            c.merge.method = Some(m);
            record_tight("merge.method", format!("未指定 → {}", m.name()));
        }
        (Some(m), Some(r)) if m != r => loose("merge.method", "repo が方法を決めている"),
        _ => {}
    }
    if let Some(list) = &l.advisory_checks {
        // 落ちてよい check は減らす方だけ
        if list.iter().any(|n| !c.merge.advisory_checks.contains(n)) {
            loose(
                "merge.advisory_checks",
                "repo の一覧に無い check は足せない。両方にあるものだけを使う",
            );
        }
        let before = c.merge.advisory_checks.len();
        c.merge.advisory_checks.retain(|n| list.contains(n));
        if c.merge.advisory_checks.len() != before {
            record_tight(
                "merge.advisory_checks",
                format!("{before} 件 → {} 件", c.merge.advisory_checks.len()),
            );
        }
    }
    match l.allow_no_checks {
        Some(true) if !c.merge.allow_no_checks => loose(
            "merge.allow_no_checks = true",
            "repo は check の無い PR を許していない",
        ),
        Some(false) if c.merge.allow_no_checks => {
            c.merge.allow_no_checks = false;
            record_tight("merge.allow_no_checks", "true → false".to_owned());
        }
        _ => {}
    }
    if let Some(n) = l.approval_ttl_seconds {
        if n > c.merge.approval_ttl_seconds {
            loose("merge.approval_ttl_seconds", "repo の期限より長い");
        } else if n < c.merge.approval_ttl_seconds {
            let prev = c.merge.approval_ttl_seconds;
            c.merge.approval_ttl_seconds = n;
            record_tight("merge.approval_ttl_seconds", format!("{prev} → {n}"));
        }
    }
    if let Some(list) = &l.merge_allowed_pr_authors {
        tighten_allowed_pr_authors(
            &mut c.merge.allowed_pr_authors,
            list,
            "merge.allowed_pr_authors",
            &mut loose,
            &mut record_tight,
        );
    }
    match l.require_up_to_date {
        Some(false) if c.merge.require_up_to_date => loose(
            "merge.require_up_to_date = false",
            "repo は最新 base への追従を必須にしている",
        ),
        Some(true) if !c.merge.require_up_to_date => {
            c.merge.require_up_to_date = true;
            record_tight("merge.require_up_to_date", "false → true".to_owned());
        }
        _ => {}
    }
    match l.auto_update_branch {
        Some(true) if !c.merge.auto_update_branch => loose(
            "merge.auto_update_branch = true",
            "repo は自動 update-branch を使わない",
        ),
        Some(false) if c.merge.auto_update_branch => {
            c.merge.auto_update_branch = false;
            record_tight("merge.auto_update_branch", "true → false".to_owned());
        }
        _ => {}
    }
    if let Some(n) = l.max_update_branch_attempts {
        if n > c.merge.max_update_branch_attempts {
            loose("merge.max_update_branch_attempts", "repo の上限より大きい");
        } else if n < c.merge.max_update_branch_attempts {
            let prev = c.merge.max_update_branch_attempts;
            c.merge.max_update_branch_attempts = n;
            record_tight("merge.max_update_branch_attempts", format!("{prev} → {n}"));
        }
    }
    match l.strategy {
        Some(s) if s == c.release.strategy => {}
        Some(ReleaseStrategy::None) => {
            let prev = c.release.strategy.name();
            c.release.strategy = ReleaseStrategy::None;
            record_tight("release.strategy", format!("{prev} → none"));
        }
        Some(ReleaseStrategy::Ai) if c.release.strategy != ReleaseStrategy::None => {
            let prev = c.release.strategy.name();
            c.release.strategy = ReleaseStrategy::Ai;
            record_tight("release.strategy", format!("{prev} → ai"));
        }
        Some(_) => loose(
            "release.strategy",
            "手元で替えられるのは none と ai (会話に任せる) だけ",
        ),
        None => {}
    }
    for (key, v, now) in [
        (
            "release.debounce_seconds",
            l.debounce_seconds,
            &mut c.release.debounce_seconds,
        ),
        (
            "release.max_hold_seconds",
            l.max_hold_seconds,
            &mut c.release.max_hold_seconds,
        ),
    ] {
        if let Some(n) = v {
            if n < *now {
                loose(key, "repo の値より短い");
            } else if n > *now {
                let prev = *now;
                *now = n;
                record_tight(key, format!("{prev} → {n}"));
            }
        }
    }
    match l.bump_pr_auto_merge {
        Some(true) if !c.release.bump_pr_auto_merge => loose(
            "release.bump_pr_auto_merge = true",
            "repo は版上げ PR の merge を別に聞く",
        ),
        Some(false) if c.release.bump_pr_auto_merge => {
            c.release.bump_pr_auto_merge = false;
            record_tight("release.bump_pr_auto_merge", "true → false".to_owned());
        }
        _ => {}
    }
    if let Some(list) = &l.bump_pr_patterns {
        // 版上げ PR とみる幅は広げる方だけ (広いほど止まる)
        let before = c.release.bump_pr_patterns.len();
        for p in list {
            if !c.release.bump_pr_patterns.contains(p) {
                c.release.bump_pr_patterns.push(p.clone());
            }
        }
        if c.release.bump_pr_patterns.len() != before {
            record_tight(
                "release.bump_pr_patterns",
                format!("{before} 件 → {} 件", c.release.bump_pr_patterns.len()),
            );
        }
    }
    if let Some(v) = &l.tag_prefix
        && *v != c.release.tag_prefix
    {
        loose("release.tag_prefix", "repo の設定で決める");
    }
    if let Some(v) = &l.workflow
        && c.release.workflow.as_ref() != Some(v)
    {
        loose("release.workflow", "repo の設定で決める");
    }
    if let Some(v) = &l.workflow_ref
        && c.release.workflow_ref.as_ref() != Some(v)
    {
        loose("release.workflow_ref", "repo の設定で決める");
    }
    if let Some(list) = &l.bot_pr_authors {
        if list.iter().any(|n| !c.release.bot_pr_authors.contains(n)) {
            loose(
                "release.bot_pr_authors",
                "repo の一覧に無い作者は足せない。両方にあるものだけを使う",
            );
        }
        let before = c.release.bot_pr_authors.len();
        c.release.bot_pr_authors.retain(|n| list.contains(n));
        if c.release.bot_pr_authors.len() != before {
            record_tight(
                "release.bot_pr_authors",
                format!("{before} 件 → {} 件", c.release.bot_pr_authors.len()),
            );
        }
    }
    if let Some(list) = &l.bot_pr_labels {
        if list.iter().any(|n| !c.release.bot_pr_labels.contains(n)) {
            loose(
                "release.bot_pr_labels",
                "repo の一覧に無い label は足せない。両方にあるものだけを使う",
            );
        }
        let before = c.release.bot_pr_labels.len();
        c.release.bot_pr_labels.retain(|n| list.contains(n));
        if before > 0 && c.release.bot_pr_labels.is_empty() {
            c.release.bot_pr_labels_denied = true;
            record_tight("release.bot_pr_labels", "積集合が空 (全拒否)".to_owned());
        } else if c.release.bot_pr_labels.len() != before {
            record_tight(
                "release.bot_pr_labels",
                format!("{before} 件 → {} 件", c.release.bot_pr_labels.len()),
            );
        }
    }
    match l.skip_main_ci_on_same_tree {
        Some(true) if !c.release.skip_main_ci_on_same_tree => loose(
            "release.skip_main_ci_on_same_tree = true",
            "repo は同 tree による main CI 省略を使わない",
        ),
        Some(false) if c.release.skip_main_ci_on_same_tree => {
            c.release.skip_main_ci_on_same_tree = false;
            record_tight(
                "release.skip_main_ci_on_same_tree",
                "true → false".to_owned(),
            );
        }
        _ => {}
    }
    match (&l.release_workflow, &c.release.release_workflow) {
        (Some(w), None) => {
            c.release.release_workflow = Some(w.clone());
            record_tight("release.release_workflow", format!("未指定 → {w}"));
        }
        (Some(w), Some(r)) if w != r => {
            loose("release.release_workflow", "repo が workflow を決めている");
        }
        _ => {}
    }
    if let Some(list) = &l.release_allowed_pr_authors {
        tighten_allowed_pr_authors(
            &mut c.release.allowed_pr_authors,
            list,
            "release.allowed_pr_authors",
            &mut loose,
            &mut record_tight,
        );
    }
    match l.worker_enabled {
        Some(true) if !c.release.worker.enabled => loose(
            "release.worker.enabled = true",
            "repo の .pjp/mq.toml が release.worker.enabled = true でない",
        ),
        Some(false) if c.release.worker.enabled => {
            c.release.worker.enabled = false;
            record_tight("release.worker.enabled", "true → false".to_owned());
        }
        _ => {}
    }
    if let Some(n) = l.worker_daily_limit {
        if n > c.release.worker.daily_limit {
            loose("release.worker.daily_limit", "repo の上限より大きい");
        } else if n < c.release.worker.daily_limit {
            let prev = c.release.worker.daily_limit;
            c.release.worker.daily_limit = n;
            record_tight("release.worker.daily_limit", format!("{prev} → {n}"));
        }
    }
    match (&l.worker_machine, &c.release.worker.machine) {
        (Some(m), None) => {
            c.release.worker.machine = Some(m.clone());
            record_tight("release.worker.machine", format!("未指定 → {m}"));
        }
        (Some(m), Some(r)) if m != r => {
            loose("release.worker.machine", "repo が machine を決めている");
        }
        _ => {}
    }
    match (l.worker_backend, c.release.worker.backend) {
        (Some(b), WorkerBackend::Auto) => {
            if b != WorkerBackend::Auto {
                c.release.worker.backend = b;
                record_tight("release.worker.backend", format!("auto → {}", b.name()));
            }
        }
        (Some(b), repo_b) if b != repo_b => {
            loose("release.worker.backend", "repo が backend を決めている");
        }
        _ => {}
    }
    if let Some(d) = &l.worker_dir {
        match &c.release.worker.dir {
            None => {
                c.release.worker.dir = Some(d.clone());
                record_tight("release.worker.dir", format!("既定 → {d}"));
            }
            Some(prev) if prev != d => {
                let prev = prev.clone();
                c.release.worker.dir = Some(d.clone());
                record_tight("release.worker.dir", format!("{prev} → {d}"));
            }
            Some(_) => {}
        }
    }
    match l.mirror_enabled {
        Some(true) if !c.mirror.enabled => loose(
            "mirror.enabled = true",
            "repo の .pjp/mq.toml が mirror.enabled = true でない",
        ),
        Some(false) if c.mirror.enabled => {
            c.mirror.enabled = false;
            record_tight("mirror.enabled", "true → false".to_owned());
        }
        _ => {}
    }
    if let Some(v) = &l.mirror_label_prefix
        && *v != c.mirror.label_prefix
    {
        loose("mirror.label_prefix", "repo の設定で決める");
    }
    if let Some(list) = &l.mirror_allowed_actors {
        if c.mirror.denied_all {
            if !list.is_empty() {
                loose(
                    "mirror.allowed_actors",
                    "すでに許可された actor が空のため手元から追加できない",
                );
            }
        } else if c.mirror.allowed_actors.is_empty() {
            // repo が省略 (= viewer.login のみ許可) のとき、手元から任意の actor は足せない
            if !list.is_empty() {
                loose(
                    "mirror.allowed_actors",
                    "repo が allowed_actors を指定していないため手元から追加できない (viewer.login のみ許可)",
                );
            }
        } else if list.is_empty() {
            // repo が一覧を指定していて手元が [] なら、viewer.login 本人かつ repo 一覧に含まれるときのみに厳格化
            if !c.mirror.require_viewer {
                c.mirror.require_viewer = true;
                record_tight(
                    "mirror.allowed_actors",
                    "viewer.login 本人必須へ縮小".to_owned(),
                );
            }
        } else {
            if list.iter().any(|u| {
                !c.mirror
                    .allowed_actors
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(u))
            }) {
                loose(
                    "mirror.allowed_actors",
                    "repo の一覧に無い actor は足せない。両方にあるものだけを使う",
                );
            }
            let before = c.mirror.allowed_actors.len();
            c.mirror
                .allowed_actors
                .retain(|a| list.iter().any(|u| a.eq_ignore_ascii_case(u)));
            if c.mirror.allowed_actors.is_empty() {
                c.mirror.denied_all = true;
                record_tight("mirror.allowed_actors", "積集合が空 (全員拒否)".to_owned());
            } else if c.mirror.allowed_actors.len() != before {
                record_tight(
                    "mirror.allowed_actors",
                    format!("{before} 件 → {} 件", c.mirror.allowed_actors.len()),
                );
            }
        }
    }
}

/// `allowed_pr_authors` の厳格化:
/// - 土台が無制限 (`None`) で手元が制限 (`Some(list)`) なら手元を採用する
/// - 土台も手元も制限 (`Some`) なら積集合を取り、土台に無い追加は無視して `loose` へ記録する (積集合が空なら `Some([])` = 全員拒否)
fn tighten_allowed_pr_authors(
    base: &mut Option<Vec<String>>,
    local: &[String],
    key: &'static str,
    loose: &mut impl FnMut(&str, &str),
    record_tight: &mut impl FnMut(&'static str, String),
) {
    match base {
        None => {
            *base = Some(local.to_vec());
            let detail = if local.is_empty() {
                "無制限 → 全員拒否 ([])".to_owned()
            } else {
                format!("無制限 → {} 件 ({})", local.len(), local.join("・"))
            };
            record_tight(key, detail);
        }
        Some(existing) => {
            if local
                .iter()
                .any(|u| !existing.iter().any(|a| a.eq_ignore_ascii_case(u)))
            {
                loose(
                    key,
                    "土台の一覧に無い PR 作成者は足せない。両方にあるものだけを使う",
                );
            }
            let before = existing.len();
            existing.retain(|a| local.iter().any(|u| a.eq_ignore_ascii_case(u)));
            if existing.len() != before {
                if existing.is_empty() {
                    record_tight(key, "積集合が空 (全員拒否)".to_owned());
                } else {
                    record_tight(key, format!("{before} 件 → {} 件", existing.len()));
                }
            }
        }
    }
}

/// パス `path` が `pattern` に合うか。`*` は `/` のほかの並び、`**` は `/` を含む並び、ほかの字はそのまま。
pub fn path_matches(pattern: &str, path: &str) -> bool {
    fn go(p: &[u8], s: &[u8]) -> bool {
        match p {
            [] => s.is_empty(),
            [b'*', b'*', rest @ ..] => {
                // `**/x` は、頭の `x` にも合う
                let rest = rest.strip_prefix(b"/").unwrap_or(rest);
                (0..=s.len())
                    .any(|i| (i == 0 || s[i - 1] == b'/' || rest.is_empty()) && go(rest, &s[i..]))
            }
            [b'*', rest @ ..] => {
                let end = s.iter().position(|c| *c == b'/').unwrap_or(s.len());
                (0..=end).any(|i| go(rest, &s[i..]))
            }
            [c, rest @ ..] => s.first() == Some(c) && go(rest, &s[1..]),
        }
    }
    go(pattern.as_bytes(), path.as_bytes())
}

/// 本番の版のタグか: `v1.2.3`・`1.2`・`<名前>/v1.2.3`・`<名前>@1.2.3`・`<名前>-v1.2.3`・`<名前>-1.2.3`。プレリリースの印 (`-rc.1` など) の
/// 付くものと、CI が commit ごとに付ける `<名前>-<hash>` は数えない (後者を版とみると、merge しただけで release 済みになる)。
pub fn is_version_tag(name: &str) -> bool {
    // ビルドの印 (`+…`) は版の一部でない
    let name = name.split('+').next().unwrap_or(name);
    let tail = name.rsplit(['/', '@']).next().unwrap_or(name);
    if is_plain_version(tail) {
        return true;
    }
    tail.match_indices('-').any(|(i, _)| {
        let (package, version) = (&tail[..i], &tail[i + 1..]);
        // 前が版なら、後ろはプレリリースの印 (`1.2.3-0.3.7`)
        is_plain_version(version) && !package.split('-').any(is_plain_version)
    })
}

/// `v` (あってもよい) と、`.` でつないだ 2 つ以上の数。
fn is_plain_version(s: &str) -> bool {
    let parts: Vec<&str> = s.strip_prefix('v').unwrap_or(s).split('.').collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// SemVer (major.minor.patch)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl SemVer {
    /// `major.minor.patch` (余計な接頭・接尾無し) を読む。
    pub fn parse_plain(s: &str) -> Option<Self> {
        let mut it = s.split('.');
        let major = it.next()?.parse().ok()?;
        let minor = it.next()?.parse().ok()?;
        let patch = it.next()?.parse().ok()?;
        if it.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }

    /// `prefix` の後に `major.minor.patch` (+build は無視、`-pre` は None) が続く本番タグを読む。
    pub fn parse_tag(name: &str, prefix: &str) -> Option<Self> {
        let rest = name.strip_prefix(prefix)?;
        let rest = rest.split('+').next()?;
        if rest.contains('-') {
            return None;
        }
        Self::parse_plain(rest)
    }

    /// `prefix` の後に `major.minor.patch-<pre>` が続くプレリリースのタグを読む。
    pub fn parse_prerelease_tag(name: &str, prefix: &str) -> Option<Self> {
        let rest = name.strip_prefix(prefix)?;
        let rest = rest.split('+').next()?;
        let (core, pre) = rest.split_once('-')?;
        if pre.is_empty() {
            return None;
        }
        Self::parse_plain(core)
    }

    /// `level` だけ上げた次の版。
    pub fn bump(self, level: Level) -> Option<Self> {
        Some(match level {
            Level::Patch => Self {
                patch: self.patch.checked_add(1)?,
                ..self
            },
            Level::Minor => Self {
                minor: self.minor.checked_add(1)?,
                patch: 0,
                ..self
            },
            Level::Major => Self {
                major: self.major.checked_add(1)?,
                minor: 0,
                patch: 0,
            },
        })
    }

    /// `self` から `next` への上げ幅。`next <= self` なら None。
    pub fn diff_level(self, next: Self) -> Option<Level> {
        if next <= self {
            return None;
        }
        if next.major > self.major {
            Some(Level::Major)
        } else if next.minor > self.minor {
            Some(Level::Minor)
        } else {
            Some(Level::Patch)
        }
    }
}

/// PR のタイトル・branch 名から読み取った版。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractedVersion {
    Release(SemVer),
    Prerelease,
    None,
}

/// PR のタイトルと branch 名から次版を読む (例: `chore: release v1.3.0`・`chore(main): release 1.3.0`・`chore/release-v1-3-0`・`release/v1.3.0`)。
pub fn extract_version_from_pr(title: &str, head_ref: &str, prefix: &str) -> ExtractedVersion {
    let from_title = scan_version_tokens(title, prefix, false);
    if from_title != ExtractedVersion::None {
        return from_title;
    }
    scan_version_tokens(head_ref, prefix, true)
}

fn scan_version_tokens(text: &str, prefix: &str, allow_hyphen_sep: bool) -> ExtractedVersion {
    let mut found: Option<SemVer> = None;
    for raw in text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '(' | ')' | '[' | ']' | ':' | ',' | ';' | '/' | '"' | '\''
            )
    }) {
        let tok = raw.trim_matches(|c: char| matches!(c, '.' | '-' | '_'));
        if tok.is_empty() {
            continue;
        }
        // `prefix` (`v` など) か、branch 名の `release-v1-2-3` / `release-1-2-3` の後ろを見る
        let candidates: Vec<&str> = {
            let mut v = vec![tok];
            if let Some(rest) = tok.strip_prefix("release-") {
                v.push(rest);
            }
            if let Some(rest) = tok.strip_prefix("bump-") {
                v.push(rest);
            }
            v
        };
        for cand in candidates {
            let stripped = if !prefix.is_empty() {
                cand.strip_prefix(prefix)
                    .or_else(|| cand.strip_prefix('v'))
                    .unwrap_or(cand)
            } else {
                cand.strip_prefix('v').unwrap_or(cand)
            };
            let core_no_build = stripped.split('+').next().unwrap_or(stripped);
            if let Some((ver, pre)) = core_no_build.split_once('-') {
                if SemVer::parse_plain(ver).is_some() && !pre.is_empty() {
                    return ExtractedVersion::Prerelease;
                }
            } else if let Some(v) = SemVer::parse_plain(core_no_build) {
                found = Some(v);
                continue;
            }
            if allow_hyphen_sep {
                // `v1-3-0` や `1-3-0-rc-1` の形
                let parts: Vec<&str> = core_no_build.split('-').collect();
                if parts.len() >= 3
                    && let (Ok(major), Ok(minor), Ok(patch)) = (
                        parts[0].parse::<u64>(),
                        parts[1].parse::<u64>(),
                        parts[2].parse::<u64>(),
                    )
                {
                    if parts.len() > 3 {
                        return ExtractedVersion::Prerelease;
                    }
                    found = Some(SemVer {
                        major,
                        minor,
                        patch,
                    });
                }
            }
        }
    }
    found.map_or(ExtractedVersion::None, ExtractedVersion::Release)
}

/// PR のタイトルと branch 名から必要な上げ幅 (patch・minor・major) を推定する。
pub fn infer_pr_level(title: &str, head_ref: &str) -> Level {
    let trimmed = title.trim();
    if trimmed.contains("BREAKING CHANGE") || trimmed.contains("BREAKING-CHANGE") {
        return Level::Major;
    }
    if let Some((head, _)) = trimmed.split_once(':') {
        let head = head.trim();
        let breaking = head.ends_with('!');
        let base = head.trim_end_matches('!');
        let kind = base.split_once('(').map_or(base, |(k, _)| k).trim();
        let is_cc = matches!(
            kind,
            "feat"
                | "fix"
                | "chore"
                | "docs"
                | "refactor"
                | "perf"
                | "ci"
                | "build"
                | "style"
                | "test"
                | "revert"
        );
        if is_cc {
            if breaking {
                return Level::Major;
            }
            return if kind == "feat" {
                Level::Minor
            } else {
                Level::Patch
            };
        }
    }
    if head_ref.starts_with("breaking/") || head_ref.starts_with("major/") {
        Level::Major
    } else if head_ref.starts_with("feat/") {
        Level::Minor
    } else {
        Level::Patch
    }
}

/// bot release PR で変更を許すファイル (設定の `bump_pr_patterns` か、版・CHANGELOG 系の標準ファイル)。
const BOT_RELEASE_FILES: [&str; 15] = [
    "CHANGELOG.md",
    "**/CHANGELOG.md",
    "VERSION",
    "**/VERSION",
    "Cargo.toml",
    "**/Cargo.toml",
    "Cargo.lock",
    "package.json",
    "**/package.json",
    "package-lock.json",
    "pyproject.toml",
    "**/pyproject.toml",
    ".release-please-manifest.json",
    "release-please-config.json",
    ".changeset/**",
];

pub fn is_bot_release_file(path: &str, bump_pr_patterns: &[String]) -> bool {
    bump_pr_patterns.iter().any(|p| path_matches(p, path))
        || BOT_RELEASE_FILES.iter().any(|p| path_matches(p, path))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - repo の名前: owner/repo は github.com になり、大文字小文字を区別しない。パスに使えない名前は断る。URL から読める
    //! - 依頼・札・遮断器の形は、書いて読むと元に戻る。SHA の足りない merge の依頼は承認として読まない
    //! - 遮断器は同じ失敗が 2 回続くと開き、違う失敗では数え直し、resume で閉じる
    //! - 設定の見本 (assets/mq.toml) は、書けるキーが全部あり、値は既定と同じ (文書はこの見本を指すだけで、表を写さない)
    //! - この repo 直下の .pjp/mq.toml がエラーなく読め、bump_pr_patterns・release_workflow が実ファイルおよび判定と整合し、落ちても merge を
    //!   止めない check (advisory_checks) は無い。`<workflow> / <job>` で書いた advisory は、別の workflow の同じ名前の job には効かない
    //! - 設定: 知らないキー・版の違いは失敗。手元の設定は厳しくする方だけ効き、緩める値はわけを返して使わない
    //! - ワーカーのアカウント: 手元の設定にだけ書け、repo の設定では断る。このホストの値、無ければ狭い所に書いたものが効く。誤った値は文に出さない
    //! - 版のタグ: v1.2.3 は数え、rc と、CI の付ける <名前>-<hash> は数えない
    //! - wait の終了コードは、番 → 直すもの → 済んだものの順に選ぶ

    use std::collections::BTreeSet;

    use super::*;

    fn at(secs: i64) -> Timestamp {
        Timestamp {
            secs: 1_794_791_100 + secs,
            nanos: 0,
        }
    }

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn repo_keys() {
        let k = RepoKey::parse("Owner/Demo-Repo").unwrap();
        assert_eq!(k.slug(), "github.com/owner/demo-repo");
        assert_eq!(k.to_string(), "owner/demo-repo");
        let g = RepoKey::parse("git.example.com/owner/demo-repo").unwrap();
        assert_eq!(g.to_string(), "git.example.com/owner/demo-repo");
        assert_eq!(
            g.dir(Path::new("r")),
            Path::new("r")
                .join("git.example.com")
                .join("owner")
                .join("demo-repo")
        );
        for bad in [
            "",
            "repo",
            "a/b/c/d",
            "owner/..",
            "o w/r",
            "host/owner/r",
            "x.y/../r",
            "owner/",
        ] {
            assert_eq!(
                RepoKey::parse(bad).unwrap_err().code(),
                pjp_core::exit::CONFIG,
                "{bad:?}"
            );
        }
        for url in [
            "https://github.com/owner/demo-repo.git",
            "https://user@github.com/owner/demo-repo",
            "git@github.com:owner/demo-repo.git",
            "ssh://git@github.com:22/owner/demo-repo",
            "https://github.com/owner/demo-repo/pull/12",
        ] {
            assert_eq!(RepoKey::from_url(url).as_ref(), Some(&k), "{url}");
        }
        assert_eq!(RepoKey::from_url("gh-alias:owner/demo-repo"), None);
        assert_eq!(RepoKey::from_url("/srv/git/demo-repo"), None);
    }

    #[test]
    fn records_round_trip() {
        let repo = RepoKey::parse("owner/demo-repo").unwrap();
        let caller = CallerInfo {
            via: "hc".to_owned(),
            ticket: Some("ABC-1".to_owned()),
            ..CallerInfo::default()
        };
        for intent in [
            Intent::Merge {
                pr: 12,
                head: SHA.to_owned(),
                method: Some(MergeMethod::Squash),
                expires_at: at(60),
            },
            Intent::Release {
                requires: vec![12, 13],
                mode: ReleaseMode::Now,
                max_level: Some(Level::Minor),
                expires_at: at(60),
            },
            Intent::Cancel {
                intent_ids: vec!["a".to_owned()],
            },
            Intent::Flush,
        ] {
            let r = IntentRecord {
                id: "i1".to_owned(),
                at: at(0),
                caller: caller.clone(),
                evidence: Some("#12 release -> 単独で出す".to_owned()),
                intent,
            };
            assert_eq!(IntentRecord::from_json(&r.to_json(&repo)), Some(r));
        }
        let mut v = IntentRecord {
            id: "i1".to_owned(),
            at: at(0),
            caller,
            evidence: None,
            intent: Intent::Merge {
                pr: 12,
                head: SHA.to_owned(),
                method: None,
                expires_at: at(60),
            },
        }
        .to_json(&repo);
        v["head"] = json!("0123456");
        assert_eq!(IntentRecord::from_json(&v), None);
        let lease = Lease {
            owner: "hc:host-a/t8".to_owned(),
            purpose: LeasePurpose::Release,
            acquired_at: at(0),
            expires_at: at(10),
            reason: "番".to_owned(),
            intent_ids: vec!["i1".to_owned()],
            dispatch: None,
            worker: None,
        };
        assert_eq!(Lease::from_json(&lease.to_json()), Some(lease.clone()));
        assert!(lease.alive(at(9)) && !lease.alive(at(10)));
    }

    #[test]
    fn breaker_opens_on_the_same_failure_twice() {
        let mut b = Breaker::default();
        assert!(!b.fail("a", "a: 12", at(0)));
        assert!(!b.fail("b", "b", at(1)));
        assert!(!b.fail("a", "a: 13", at(2)));
        assert!(b.fail("a", "a: 14", at(3)), "2 回続いたら開く");
        assert!(b.open);
        assert!(!b.fail("a", "a", at(4)), "開いたことは 1 回だけ知らせる");
        b.succeed();
        assert!(b.open, "人が閉じるまで開いたまま");
        let mut c = CircuitState {
            merge_breaker: b,
            ..CircuitState::default()
        };
        assert_eq!(CircuitState::from_json(&c.to_json()), c);
        c.breaker(LeasePurpose::Merge).resume(at(9));
        assert!(!c.merge_breaker.open);
        assert_eq!(c.merge_breaker.reset_at, Some(at(9)));
        // 1 回ずつの違う失敗と、間に入った成功では開かない
        let mut b = Breaker::default();
        b.fail("a", "a", at(0));
        b.succeed();
        assert!(!b.fail("a", "a", at(1)));
    }

    #[test]
    fn the_sample_config_is_the_default() {
        let sample = include_str!("../assets/mq.toml");
        assert_eq!(repo_config(Some(sample)).unwrap(), MqConfig::default());
        // 書けるキーは、どれも見本に行がある (既定の無い method はコメントで)
        let keys: BTreeSet<&str> = sample
            .lines()
            .filter_map(|l| l.trim_start_matches("# ").split_once(" = "))
            .map(|(k, _)| k)
            .filter(|k| k.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
            .collect();
        let scalar_release_keys: Vec<&str> = RELEASE_KEYS
            .into_iter()
            .filter(|k| *k != "worker")
            .collect();
        // 手元専用のキーは、repo の .pjp/mq.toml では断るので、repo の見本には書かない
        const LOCAL_ONLY: [&str; 2] = ["account", "dir"];
        let repo_worker_keys: Vec<&str> = RELEASE_WORKER_KEYS
            .into_iter()
            .filter(|k| !LOCAL_ONLY.contains(k))
            .collect();
        assert!(!LOCAL_ONLY.iter().any(|k| keys.contains(k)), "{keys:?}");
        for k in MERGE_KEYS
            .iter()
            .chain(&scalar_release_keys)
            .chain(&repo_worker_keys)
            .chain(&MIRROR_KEYS)
            .chain(&["schema"])
        {
            assert!(keys.contains(k), "{k}: {keys:?}");
        }
        // `enabled` は [release.worker] と [mirror] の両方で同名キーなので BTreeSet 上は 1 つ
        let expected: BTreeSet<&str> = MERGE_KEYS
            .iter()
            .chain(&scalar_release_keys)
            .chain(&repo_worker_keys)
            .chain(&MIRROR_KEYS)
            .chain(&["schema"])
            .copied()
            .collect();
        assert_eq!(keys.len(), expected.len());
        assert!(sample.contains(&format!("既定 {}", crate::worker::IDLE_SECS)));
    }

    #[test]
    fn repo_config_reads_and_rejects() {
        assert_eq!(repo_config(None).unwrap(), MqConfig::default());
        let c = repo_config(Some(
            "schema = 1\n[merge]\nmode = \"mechanical\"\nmethod = \"squash\"\nadvisory_checks = [\"audit / scan\"]\n[release]\nstrategy = \"bump-pr\"\ndebounce_seconds = 90\nbump_pr_patterns = [\"VERSION\", \"crates/*/Cargo.toml\"]\n",
        ))
        .unwrap();
        assert_eq!(c.merge.mode, MergeMode::Mechanical);
        assert_eq!(c.merge.method, Some(MergeMethod::Squash));
        assert_eq!(c.release.strategy, ReleaseStrategy::BumpPr);
        assert_eq!(
            (c.release.debounce_seconds, c.release.max_hold_seconds),
            (90, 900)
        );
        for (bad, want) in [
            ("[merge]\n", "schema = 1"),
            ("schema = 2\n", "道具が古い"),
            ("schema = 1\nmerg = 1\n", "知らないキー merg"),
            (
                "schema = 1\n[merge]\nmod = \"shadow\"\n",
                "知らないキー mod",
            ),
            (
                "schema = 1\n[release]\nmode = \"now\"\n",
                "知らないキー mode",
            ),
            (
                "schema = 1\n[merge]\nmode = \"auto\"\n",
                "delegate・shadow・mechanical",
            ),
            (
                "schema = 1\n[merge]\nallow_no_checks = \"no\"\n",
                "true か false",
            ),
            ("schema = 1\n[release]\ndebounce_seconds = -1\n", "0〜"),
            (
                "schema = 1\n[release]\nbump_pr_patterns = \"VERSION\"\n",
                "配列",
            ),
            ("schema = 1\nmerge = 1\n", "表にする"),
            ("schema = [\n", "TOML として読めません"),
        ] {
            let e = repo_config(Some(bad)).unwrap_err();
            assert!(e.message().contains(want), "{bad:?}: {e}");
        }
    }

    #[test]
    fn user_config_only_tightens() {
        let repo = RepoKey::parse("owner/demo-repo").unwrap();
        let base = repo_config(Some(
            "schema = 1\n[merge]\nmode = \"mechanical\"\nallow_no_checks = true\nadvisory_checks = [\"a\", \"b\"]\n",
        ))
        .unwrap();
        let user =
            |body: &str| UserConfig::parse(&format!("schema = 1\n{body}"), "mq.toml").unwrap();
        // 全体の既定で厳しくし、repo ごとにさらに厳しくする
        let u = user(
            "[merge]\nmode = \"shadow\"\nallow_no_checks = false\nadvisory_checks = [\"a\"]\napproval_ttl_seconds = 3600\n[release]\ndebounce_seconds = 120\nbump_pr_auto_merge = false\n[repos.\"github.com/owner/demo-repo\".release]\nmax_hold_seconds = 1800\n[worker]\nidle_seconds = 60\n",
        );
        let (c, notes) = u.apply(&repo, base.clone());
        assert_eq!(c.merge.mode, MergeMode::Shadow);
        assert!(!c.merge.allow_no_checks);
        assert_eq!(c.merge.advisory_checks, ["a"]);
        assert_eq!(c.merge.approval_ttl_seconds, 3600);
        assert_eq!(
            (c.release.debounce_seconds, c.release.max_hold_seconds),
            (120, 1800)
        );
        assert!(!c.release.bump_pr_auto_merge);
        assert_eq!(u.idle_seconds, Some(60));
        assert!(notes.is_empty(), "{notes:?}");
        // 緩める方は使わず、わけを返す
        let loose = user(
            "[merge]\nmode = \"mechanical\"\nallow_no_checks = true\nadvisory_checks = [\"a\", \"x\"]\napproval_ttl_seconds = 90000\n[release]\nstrategy = \"tag\"\ndebounce_seconds = 5\nmax_hold_seconds = 60\n",
        );
        let (c, notes) = loose.apply(&repo, MqConfig::default());
        let d = MqConfig::default();
        assert_eq!(c, d, "既定のまま");
        assert_eq!(notes.len(), 7, "{notes:?}");
        // repo が機械なら、手元の mechanical はそのまま
        assert_eq!(loose.apply(&repo, base).0.merge.mode, MergeMode::Mechanical);
        // 別の repo の節は効かない
        let other = RepoKey::parse("owner/other").unwrap();
        assert_eq!(u.apply(&other, d.clone()).0.release.max_hold_seconds, 900);
        // none へは止める方なのでできる
        let (c, _) = user("[release]\nstrategy = \"none\"\n").apply(&repo, d);
        assert_eq!(c.release.strategy, ReleaseStrategy::None);
    }

    #[test]
    fn user_config_rejects_mistakes() {
        for (bad, want) in [
            ("schema = 1\n[repo]\n", "知らないキー repo"),
            ("schema = 1\n[worker]\npoll = 1\n", "知らないキー poll"),
            (
                "schema = 1\n[repos.\"owner\"]\n",
                "repo の名前として読めません",
            ),
            (
                "schema = 1\n[repos.\"owner/a\"]\nmode = \"shadow\"\n",
                "知らないキー mode",
            ),
            (
                "schema = 1\n[repos.\"owner/a\"]\n[repos.\"github.com/Owner/A\"]\n",
                "2 つあります",
            ),
        ] {
            let e = UserConfig::parse(bad, "mq.toml").unwrap_err();
            assert!(e.message().contains(want), "{bad:?}: {e}");
        }
    }

    #[test]
    fn version_tags() {
        for yes in [
            "v1.2.3",
            "1.2",
            "v1.2.3+build.5",
            "pkg@1.2.3",
            "tools/v0.4.0",
            "pkg-v2.0.0",
            "demo-tool-1.4.0",
        ] {
            assert!(is_version_tag(yes), "{yes}");
        }
        for no in [
            "v1.2.3-rc.1",
            "1.2.3-0.3.7",
            "pkg-v1.2.3-0.3",
            "win-runner-0a1b2c3d4e5f",
            "pjp-tools-123456789012",
            "nightly",
            "v1",
            "release-2026-12-25",
            "",
        ] {
            assert!(!is_version_tag(no), "{no}");
        }
    }

    #[test]
    fn paths_match_patterns() {
        for (p, s, want) in [
            ("VERSION", "VERSION", true),
            ("VERSION", "docs/VERSION", false),
            ("crates/*/Cargo.toml", "crates/a/Cargo.toml", true),
            ("crates/*/Cargo.toml", "crates/a/b/Cargo.toml", false),
            ("**/version.txt", "version.txt", true),
            ("**/version.txt", "a/b/version.txt", true),
            ("**/version.txt", "a/xversion.txt", false),
            ("charts/**", "charts/a/values.yaml", true),
            ("*.toml", "a.toml", true),
            ("*.toml", "a/b.toml", false),
        ] {
            assert_eq!(path_matches(p, s), want, "{p} {s}");
        }
    }

    #[test]
    fn exit_codes_prefer_turns_then_trouble() {
        use EventKind::{MergeTurn, Merged, NeedsFix, ReleaseTurn, Released};
        assert_eq!(exit_code_of([Merged, Released]), 0);
        assert_eq!(exit_code_of([Merged, NeedsFix]), 20);
        assert_eq!(exit_code_of([NeedsFix, MergeTurn, Merged]), 31);
        assert_eq!(exit_code_of([MergeTurn, ReleaseTurn]), 30);
        assert_eq!(exit_code_of([]), 0);
        let codes: Vec<u8> = EventKind::ALL.into_iter().map(exit_code).collect();
        assert_eq!(codes, [0, 0, 20, 21, 22, 23, 24, 24, 24, 30, 31]);
    }

    #[test]
    fn release_extension_keys_and_tighten_rules() {
        let repo = RepoKey::parse("owner/demo-repo").unwrap();
        let c = repo_config(Some(
            r#"
schema = 1
[release]
strategy = "workflow-dispatch"
tag_prefix = "app/v"
workflow = "release.yml"
workflow_ref = "release"
bot_pr_authors = ["release-please[bot]", "custom-bot[bot]"]
bot_pr_labels = ["autorelease: pending", "release"]
skip_main_ci_on_same_tree = true
release_workflow = "publish.yml"
"#,
        ))
        .unwrap();
        assert_eq!(c.release.tag_prefix, "app/v");
        assert_eq!(c.release.workflow.as_deref(), Some("release.yml"));
        assert_eq!(c.release.workflow_ref.as_deref(), Some("release"));
        assert_eq!(
            c.release.bot_pr_authors,
            ["release-please[bot]", "custom-bot[bot]"]
        );
        assert_eq!(c.release.bot_pr_labels, ["autorelease: pending", "release"]);
        assert!(c.release.skip_main_ci_on_same_tree);
        assert_eq!(c.release.release_workflow.as_deref(), Some("publish.yml"));
        // 空の tag_prefix も許す
        let empty = repo_config(Some("schema = 1\n[release]\ntag_prefix = \"\"\n")).unwrap();
        assert_eq!(empty.release.tag_prefix, "");
        // 不正値は弾く
        for bad in [
            "schema = 1\n[release]\ntag_prefix = \"v..1\"\n",
            "schema = 1\n[release]\ntag_prefix = \"v 1\"\n",
            "schema = 1\n[release]\nworkflow = \"-flag\"\n",
            "schema = 1\n[release]\nworkflow = \"\"\n",
            "schema = 1\n[release]\nrelease_workflow = \"../evil.yml\"\n",
            "schema = 1\n[release]\nskip_main_ci_on_same_tree = \"yes\"\n",
        ] {
            assert!(repo_config(Some(bad)).is_err(), "{bad}");
        }
        // 手元設定の厳格化: false への厳格化・bot リストの縮小・release_workflow 未設定 repo への追加だけ効く
        let u = UserConfig::parse(
            r#"
schema = 1
[release]
skip_main_ci_on_same_tree = false
bot_pr_authors = ["release-please[bot]"]
bot_pr_labels = ["autorelease: pending"]
"#,
            "mq.toml",
        )
        .unwrap();
        let (tight, notes) = u.apply(&repo, c.clone());
        assert!(!tight.release.skip_main_ci_on_same_tree);
        assert_eq!(tight.release.bot_pr_authors, ["release-please[bot]"]);
        assert_eq!(tight.release.bot_pr_labels, ["autorelease: pending"]);
        assert!(notes.is_empty(), "{notes:?}");
        // 緩める方向は使わない
        let mut strict_base = c.clone();
        strict_base.release.skip_main_ci_on_same_tree = false;
        let loose = UserConfig::parse(
            r#"
schema = 1
[release]
tag_prefix = "v"
workflow = "other.yml"
workflow_ref = "main"
bot_pr_authors = ["release-please[bot]", "extra[bot]"]
bot_pr_labels = ["autorelease: pending", "extra"]
skip_main_ci_on_same_tree = true
release_workflow = "other-pub.yml"
"#,
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = loose.apply(&repo, strict_base.clone());
        assert_eq!(got.release.tag_prefix, "app/v");
        assert_eq!(got.release.workflow.as_deref(), Some("release.yml"));
        assert_eq!(got.release.workflow_ref.as_deref(), Some("release"));
        assert_eq!(got.release.bot_pr_authors, ["release-please[bot]"]);
        assert_eq!(got.release.bot_pr_labels, ["autorelease: pending"]);
        assert!(!got.release.skip_main_ci_on_same_tree);
        assert_eq!(got.release.release_workflow.as_deref(), Some("publish.yml"));
        assert_eq!(notes.len(), 7, "{notes:?}");
        // release_workflow が未設定の repo に手元から追加するのは許可
        let add_wf = UserConfig::parse(
            "schema = 1\n[release]\nrelease_workflow = \"release.yml\"\n",
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = add_wf.apply(&repo, MqConfig::default());
        assert_eq!(got.release.release_workflow.as_deref(), Some("release.yml"));
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn dispatch_lease_round_trips_and_is_not_a_turn() {
        let l = Lease {
            owner: "pjp-mq:workflow-dispatch".to_owned(),
            purpose: LeasePurpose::Release,
            acquired_at: at(0),
            expires_at: at(3600),
            reason: "workflow release.yml".to_owned(),
            intent_ids: vec!["r1".to_owned()],
            dispatch: Some(DispatchRecord {
                workflow: "release.yml".to_owned(),
                git_ref: "main".to_owned(),
                head_oid: SHA.to_owned(),
                dispatched_at: at(0),
            }),
            worker: None,
        };
        assert!(l.is_dispatch() && !l.is_turn());
        assert_eq!(Lease::from_json(&l.to_json()), Some(l));
    }

    #[test]
    fn semver_and_pr_extraction() {
        let v = SemVer::parse_tag("v1.2.3", "v").unwrap();
        assert_eq!(v.to_string(), "1.2.3");
        assert_eq!(v.bump(Level::Patch).unwrap().to_string(), "1.2.4");
        assert_eq!(v.bump(Level::Minor).unwrap().to_string(), "1.3.0");
        assert_eq!(v.bump(Level::Major).unwrap().to_string(), "2.0.0");
        assert_eq!(
            v.diff_level(SemVer::parse_plain("1.2.4").unwrap()),
            Some(Level::Patch)
        );
        assert_eq!(
            v.diff_level(SemVer::parse_plain("1.3.0").unwrap()),
            Some(Level::Minor)
        );
        assert_eq!(
            v.diff_level(SemVer::parse_plain("2.0.0").unwrap()),
            Some(Level::Major)
        );
        assert_eq!(v.diff_level(v), None);
        assert_eq!(SemVer::parse_tag("v1.2.3-rc.1", "v"), None);
        assert_eq!(SemVer::parse_prerelease_tag("v1.2.3-rc.1", "v"), Some(v));
        assert_eq!(
            extract_version_from_pr(
                "chore(main): release 1.3.0",
                "release-please--branches--main",
                "v"
            ),
            ExtractedVersion::Release(SemVer {
                major: 1,
                minor: 3,
                patch: 0
            })
        );
        assert_eq!(
            extract_version_from_pr("chore: bump version", "chore/release-v1-25-0", "v"),
            ExtractedVersion::Release(SemVer {
                major: 1,
                minor: 25,
                patch: 0
            })
        );
        assert_eq!(
            extract_version_from_pr("Release v2.0.0-rc.1", "release/v2.0.0-rc.1", "v"),
            ExtractedVersion::Prerelease
        );
        assert_eq!(
            extract_version_from_pr("chore: update docs", "chore/docs", "v"),
            ExtractedVersion::None
        );
        assert_eq!(infer_pr_level("fix: bug", "fix/1"), Level::Patch);
        assert_eq!(infer_pr_level("feat(mq): auto tag", "feat/1"), Level::Minor);
        assert_eq!(infer_pr_level("feat!: drop old", "feat/1"), Level::Major);
        assert_eq!(
            infer_pr_level("chore: BREAKING CHANGE", "chore/1"),
            Level::Major
        );
        assert_eq!(infer_pr_level("update readme", "feat/new"), Level::Minor);
        assert_eq!(infer_pr_level("update readme", "fix/typo"), Level::Patch);
    }

    #[test]
    fn release_worker_config_parsing_and_tighten_rules() {
        assert_eq!(
            WorkerEffort::ALL.map(WorkerEffort::name),
            pjp_hc_child::child::rules::EFFORTS
        );
        let repo = RepoKey::parse("owner/demo-repo").unwrap();
        // 省略時は安全な既定値
        let def = repo_config(Some("schema = 1\n[release]\nstrategy = \"bump-pr\"\n")).unwrap();
        assert!(!def.release.worker.enabled);
        assert_eq!(def.release.worker.daily_limit, 3);
        assert_eq!(def.release.worker.cli, None);
        assert_eq!(def.release.worker.model, None);
        assert_eq!(def.release.worker.effort, WorkerEffort::High);
        assert!(!def.release.worker.effort_explicit);
        assert_eq!(def.release.worker.machine, None);
        assert_eq!(def.release.worker.backend, WorkerBackend::Auto);

        // 明示指定を全部読む (xhigh・model 含む)
        let c = repo_config(Some(
            r#"
schema = 1
[release]
strategy = "bump-pr"
[release.worker]
enabled = true
daily_limit = 5
cli = "agy"
model = "gemini-4-neon-xhigh"
effort = "xhigh"
machine = "box-a"
backend = "orca"
"#,
        ))
        .unwrap();
        assert!(c.release.worker.enabled);
        assert_eq!(c.release.worker.daily_limit, 5);
        assert_eq!(c.release.worker.cli, Some(WorkerCli::Agy));
        assert_eq!(
            c.release.worker.model.as_deref(),
            Some("gemini-4-neon-xhigh")
        );
        assert_eq!(c.release.worker.effort, WorkerEffort::Xhigh);
        assert!(c.release.worker.effort_explicit);
        assert_eq!(c.release.worker.machine.as_deref(), Some("box-a"));
        assert_eq!(c.release.worker.backend, WorkerBackend::Orca);

        // low・max・特殊な明示値 model = "default" も許可
        let low_default = repo_config(Some(
            "schema = 1\n[release.worker]\nmodel = \"default\"\neffort = \"low\"\n",
        ))
        .unwrap();
        assert_eq!(
            low_default.release.worker.model.as_deref(),
            Some(WORKER_MODEL_DEFAULT)
        );
        assert_eq!(low_default.release.worker.effort, WorkerEffort::Low);
        assert!(low_default.release.worker.effort_explicit);

        let max_eff =
            repo_config(Some("schema = 1\n[release.worker]\neffort = \"max\"\n")).unwrap();
        assert_eq!(max_eff.release.worker.effort, WorkerEffort::Max);
        assert!(max_eff.release.worker.effort_explicit);

        // daily_limit = 0 は許可 (起動不可として扱う)
        let zero = repo_config(Some(
            "schema = 1\n[release.worker]\nenabled = true\ndaily_limit = 0\n",
        ))
        .unwrap();
        assert_eq!(zero.release.worker.daily_limit, 0);

        // 不正値は設定エラー
        for (bad, want) in [
            (
                "schema = 1\n[release.worker]\nunknown = 1\n",
                "知らないキー",
            ),
            (
                "schema = 1\n[release.worker]\nenabled = \"yes\"\n",
                "true か false",
            ),
            ("schema = 1\n[release.worker]\ndaily_limit = -1\n", "0〜"),
            (
                "schema = 1\n[release.worker]\ncli = \"gpt\"\n",
                "claude・agy・codex",
            ),
            (
                "schema = 1\n[release.worker]\nmodel = \"\"\n",
                "空にできません",
            ),
            (
                "schema = 1\n[release.worker]\nmodel = \"   \"\n",
                "空にできません",
            ),
            (
                "schema = 1\n[release.worker]\nmodel = \"-bad\"\n",
                "- で始まる",
            ),
            (
                "schema = 1\n[release.worker]\nmodel = \"model a\"\n",
                "空白",
            ),
            (
                "schema = 1\n[release.worker]\nmodel = \"model\\na\"\n",
                "制御文字",
            ),
            (
                "schema = 1\n[release.worker]\neffort = \"ultra\"\n",
                "low・medium・high・xhigh・max",
            ),
            ("schema = 1\n[release.worker]\nmachine = \"a b\"\n", "空白"),
            (
                "schema = 1\n[release.worker]\nmachine = \"-bad\"\n",
                "先頭の -",
            ),
            (
                "schema = 1\n[release.worker]\nbackend = \"t3\"\n",
                "auto・hc・orca",
            ),
        ] {
            let e = repo_config(Some(bad)).unwrap_err();
            assert!(e.message().contains(want), "{bad:?}: {e}");
        }

        // 手元設定の厳格化: false・小さい daily_limit・低い effort は効く
        let tighter = UserConfig::parse(
            r#"
schema = 1
[release.worker]
enabled = false
daily_limit = 2
effort = "medium"
"#,
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = tighter.apply(&repo, c.clone());
        assert!(!got.release.worker.enabled);
        assert_eq!(got.release.worker.daily_limit, 2);
        assert_eq!(got.release.worker.effort, WorkerEffort::Medium);
        assert!(got.release.worker.effort_explicit);
        assert!(notes.is_empty(), "{notes:?}");

        // 手元設定の緩和は無視してわけを返す (model も repo 明示済みなら上書きしない)
        let looser = UserConfig::parse(
            r#"
schema = 1
[release.worker]
enabled = true
daily_limit = 10
cli = "codex"
model = "gpt-5-codex"
effort = "max"
machine = "box-b"
backend = "hc"
"#,
            "mq.toml",
        )
        .unwrap();
        let mut base = c.clone();
        base.release.worker.enabled = false;
        base.release.worker.effort = WorkerEffort::High;
        let (got, notes) = looser.apply(&repo, base.clone());
        assert_eq!(got, base);
        assert_eq!(notes.len(), 7, "{notes:?}");

        // repo が cli / model / machine / backend 未指定 (auto) なら手元設定が効く。
        // effort 未明示の土台に手元で effort = "high" を明示すると effort_explicit = true になる。
        let fill = UserConfig::parse(
            "schema = 1\n[release.worker]\ncli = \"codex\"\nmodel = \"gpt-5-codex\"\neffort = \"high\"\nmachine = \"box-c\"\nbackend = \"orca\"\n",
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = fill.apply(&repo, def.clone());
        assert_eq!(got.release.worker.cli, Some(WorkerCli::Codex));
        assert_eq!(got.release.worker.model.as_deref(), Some("gpt-5-codex"));
        assert_eq!(got.release.worker.effort, WorkerEffort::High);
        assert!(got.release.worker.effort_explicit);
        assert_eq!(got.release.worker.machine.as_deref(), Some("box-c"));
        assert_eq!(got.release.worker.backend, WorkerBackend::Orca);
        assert!(notes.is_empty(), "{notes:?}");

        // effort 未明示の土台に手元で effort = "xhigh" (既定 high より高い) を書いても緩めず、effort_explicit も false のまま
        let loose_eff = UserConfig::parse(
            "schema = 1\n[release.worker]\neffort = \"xhigh\"\n",
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = loose_eff.apply(&repo, def);
        assert_eq!(got.release.worker.effort, WorkerEffort::High);
        assert!(!got.release.worker.effort_explicit);
        assert_eq!(notes.len(), 1, "{notes:?}");
    }

    #[test]
    fn release_worker_dir_is_user_only_and_validated() {
        let repo = RepoKey::parse("owner/demo-repo").unwrap();

        // repo 側の .pjp/mq.toml で [release.worker].dir を指定すると設定エラー (安全境界)
        let repo_err = repo_config(Some(
            "schema = 1\n[release.worker]\ndir = \"~/.local/state/pjp/mq/worker\"\n",
        ))
        .unwrap_err();
        assert!(
            repo_err.message().contains("[release.worker].dir")
                && repo_err.message().contains("指定できません"),
            "{repo_err}"
        );

        // 3 段階解決 (UserConfig::resolve) でも repo 側 .pjp/mq.toml の dir は拒否される
        let empty_user = UserConfig::default();
        let resolve_err = empty_user
            .resolve(
                &repo,
                &RepoConfigSource::Present(
                    "schema = 1\n[release.worker]\ndir = \"/tmp/evil\"\n".to_owned(),
                ),
                &RepoMeta::default(),
            )
            .unwrap_err();
        assert!(
            resolve_err.message().contains("[release.worker].dir"),
            "{resolve_err}"
        );

        // 不正値 (空・空白・相対パス・先頭 -・..・制御文字・~user・512 文字超) は手元設定でも拒否
        let too_long = format!("/{}", "a".repeat(520));
        for bad in [
            "",
            "   ",
            "relative/worker",
            "./worker",
            "../worker",
            "/tmp/../etc",
            "~/../etc",
            "-bad",
            "/tmp/a\nb",
            "~other/worker",
            &too_long,
        ] {
            let toml = format!("schema = 1\n[release.worker]\ndir = {bad:?}\n");
            let e = UserConfig::parse(&toml, "mq.toml").unwrap_err();
            assert!(e.message().contains("dir"), "{bad:?}: {e}");
        }

        // 有効なパス形式 (~ / ~/... / ~\... / Unix 絶対パス / Windows 絶対パス / UNC) を受理
        for ok_path in [
            "~",
            "~/.local/state/pjp/mq/worker",
            r"~\.local\state\pjp\mq\worker",
            "/srv/pjp-mq/worker",
            r"C:\Users\alice\mq-worker",
            "C:/Users/alice/mq-worker",
            r"\\server\share\worker",
        ] {
            let toml = format!("schema = 1\n[release.worker]\ndir = {ok_path:?}\n");
            let u = UserConfig::parse(&toml, "mq.toml").unwrap();
            let resolved = u
                .resolve(&repo, &RepoConfigSource::Absent, &RepoMeta::default())
                .unwrap();
            assert_eq!(resolved.config.release.worker.dir.as_deref(), Some(ok_path));
        }

        // 手元設定の階層優先順: [[defaults]] < トップレベル [release.worker] < [repos."...".release.worker]
        let layered = UserConfig::parse(
            r#"
schema = 1
[[defaults]]
match = ["owner/*"]
[defaults.release.worker]
dir = "~/mq-defaults"

[release.worker]
dir = "~/mq-global"

[repos."owner/demo-repo".release.worker]
dir = "~/mq-repo"
"#,
            "mq.toml",
        )
        .unwrap();
        let meta = RepoMeta {
            visibility: Some(RepoVisibility::Private),
            is_fork: Some(false),
        };
        let res_demo = layered
            .resolve(&repo, &RepoConfigSource::Absent, &meta)
            .unwrap();
        assert_eq!(
            res_demo.config.release.worker.dir.as_deref(),
            Some("~/mq-repo")
        );
        assert!(
            res_demo
                .origins
                .get("release.worker.dir")
                .is_some_and(|o| o.contains("手元のこの repo の設定")),
            "{:?}",
            res_demo.origins
        );

        let other = RepoKey::parse("owner/other-repo").unwrap();
        let res_other = layered
            .resolve(&other, &RepoConfigSource::Absent, &meta)
            .unwrap();
        assert_eq!(
            res_other.config.release.worker.dir.as_deref(),
            Some("~/mq-global")
        );
        assert!(
            res_other
                .origins
                .get("release.worker.dir")
                .is_some_and(|o| o.contains("手元の全体の設定")),
            "{:?}",
            res_other.origins
        );
    }

    #[test]
    fn worker_daily_and_worker_lease_round_trip() {
        // 旧形式 (worker_daily なし) の circuit.json も後方互換で読める
        let old = json!({
            "schema": 1,
            "paused": false,
            "pause_reason": null,
            "merge_breaker": {},
            "release_breaker": {},
        });
        let mut c = CircuitState::from_json(&old);
        assert_eq!(c.worker_daily, None);
        assert_eq!(c.worker_daily_count(at(0)), 0);

        // 同日インクリメント → 日付跨ぎでリセット
        assert_eq!(c.record_worker_spawn(at(0)), 1);
        assert_eq!(c.record_worker_spawn(at(60)), 2);
        assert_eq!(c.worker_daily_count(at(120)), 2);
        assert_eq!(CircuitState::from_json(&c.to_json()), c);
        // 翌日 (+86400 秒) は 0 として数え、次の記録で 1 にリセット
        assert_eq!(c.worker_daily_count(at(86_400)), 0);
        assert_eq!(c.record_worker_spawn(at(86_400)), 1);
        assert_eq!(c.worker_daily.as_ref().unwrap().date, "2026-11-17");

        // 同日リセットはリセット前の記録を返し、以降の当日カウントを 0 に戻す
        let prev = c.reset_worker_daily(at(86_400)).unwrap();
        assert_eq!(prev.date, "2026-11-17");
        assert_eq!(prev.count, 1);
        assert_eq!(c.worker_daily, None);
        assert_eq!(c.worker_daily_count(at(86_400)), 0);
        assert!(c.to_json().get("worker_daily").is_none());
        // 既に 0 のとき・前日以前の古い記録だけのときは None を返す (古い記録自体は消去する)
        assert_eq!(c.reset_worker_daily(at(86_400)), None);
        c.worker_daily = Some(WorkerDaily {
            date: "2026-11-16".to_owned(),
            count: 3,
        });
        assert_eq!(c.reset_worker_daily(at(86_400)), None);
        assert_eq!(c.worker_daily, None);

        // WorkerDailyView の往復と解決 (config 有無・前回 view.json の limit 保持・日付跨ぎ)
        let wv = WorkerDailyView {
            date: "2026-11-16".to_owned(),
            count: 2,
            limit: Some(10),
        };
        assert_eq!(WorkerDailyView::from_json(&wv.to_json()), Some(wv.clone()));
        assert_eq!(
            WorkerDailyView::from_json(&json!({"date": "bad", "count": 1, "limit": 3})),
            None
        );

        let mut enabled_cfg = MqConfig::default();
        enabled_cfg.release.worker.enabled = true;
        enabled_cfg.release.worker.daily_limit = 10;
        let disabled_cfg = MqConfig::default();

        let empty_circuit = CircuitState::default();
        assert_eq!(
            WorkerDailyView::resolve(&empty_circuit, Some(&enabled_cfg), None, at(0)),
            Some(WorkerDailyView {
                date: "2026-11-16".to_owned(),
                count: 0,
                limit: Some(10),
            })
        );
        assert_eq!(
            WorkerDailyView::resolve(&empty_circuit, Some(&disabled_cfg), None, at(0)),
            None
        );
        // config 無し (pause/resume やローカル tick) でも前回 view.json の limit を保持し、日付と回数は最新化する
        let prev_view = json!({
            "worker_daily": {"date": "2026-11-16", "count": 3, "limit": 10}
        });
        assert_eq!(
            WorkerDailyView::resolve(&empty_circuit, None, Some(&prev_view), at(86_400)),
            Some(WorkerDailyView {
                date: "2026-11-17".to_owned(),
                count: 0,
                limit: Some(10),
            })
        );
        // 前回 limit が null かつ当日 0 件ならリークせず None に戻す
        let prev_null_limit = json!({
            "worker_daily": {"date": "2026-11-16", "count": 2, "limit": null}
        });
        assert_eq!(
            WorkerDailyView::resolve(&empty_circuit, None, Some(&prev_null_limit), at(86_400)),
            None
        );

        // worker lease は is_worker() = true かつ is_turn() = false
        let l = Lease {
            owner: format!("{WORKER_LEASE_PREFIX}t99"),
            purpose: LeasePurpose::Release,
            acquired_at: at(0),
            expires_at: at(3600),
            reason: "release 専用ワーカー".to_owned(),
            intent_ids: vec!["r1".to_owned()],
            dispatch: None,
            worker: Some(WorkerLeaseRecord {
                name: "pjp-mq-rel-demo-0001".to_owned(),
                terminal: Some("t99".to_owned()),
                space: Some("sp99".to_owned()),
                initial_terminal: Some("t98".to_owned()),
                worktree: None,
                backend: Some("hc".to_owned()),
                machine: Some("box-a".to_owned()),
                cli: Some(WorkerCli::Agy),
                account: Some("work".to_owned()),
                signed_out: vec![WorkerCli::Claude],
                spawned_at: at(0),
            }),
        };
        assert!(l.is_worker() && !l.is_turn() && !l.is_dispatch());
        assert_eq!(l.to_json()["worker"]["cli"], "agy");
        assert_eq!(l.to_json()["worker"]["initial_terminal"], "t98");
        assert_eq!(l.to_json()["worker"]["machine"], "box-a");
        assert_eq!(l.to_json()["worker"]["account"], "work");
        assert_eq!(l.to_json()["worker"]["signed_out"], json!(["claude"]));
        assert_eq!(Lease::from_json(&l.to_json()), Some(l));

        // 旧形式 (worktree / backend / initial_terminal / machine なし) と Orca 形式の WorkerLeaseRecord も読める
        let old_worker = json!({
            "name": "pjp-mq-rel-demo-0001",
            "terminal": "t99",
            "space": "sp99",
            "spawned_at": iso(at(0)),
        });
        let parsed = WorkerLeaseRecord::from_json(&old_worker).unwrap();
        assert_eq!(parsed.initial_terminal, None);
        assert_eq!(parsed.worktree, None);
        assert_eq!(parsed.backend, None);
        assert_eq!(parsed.machine, None);
        assert_eq!((parsed.cli, parsed.signed_out.len()), (None, 0));
        assert_eq!(parsed.account, None);

        let orca_worker = WorkerLeaseRecord {
            name: "pjp-mq-rel-demo-0002".to_owned(),
            terminal: Some("term_rel".to_owned()),
            space: None,
            initial_terminal: None,
            worktree: Some("repo-1::/w/rel".to_owned()),
            backend: Some("orca".to_owned()),
            machine: Some("dev-linux".to_owned()),
            cli: None,
            account: None,
            signed_out: Vec::new(),
            spawned_at: at(10),
        };
        assert_eq!(
            WorkerLeaseRecord::from_json(&orca_worker.to_json()),
            Some(orca_worker.clone())
        );

        let tracked = TrackedWorker {
            worker: orca_worker,
            intent_ids: vec!["r1".to_owned()],
            tracked_at: at(20),
            lease_dropped_why: "release 専用ワーカーが版上げ PR を作成した".to_owned(),
        };
        assert_eq!(TrackedWorker::from_json(&tracked.to_json()), Some(tracked));
    }

    #[test]
    fn mirror_config_parsing_validation_and_tighten_rules() {
        let repo = RepoKey::parse("owner/demo-repo").unwrap();

        // 既定値: enabled = false, label_prefix = "pjp-mq:", allowed_actors = []
        let def = repo_config(None).unwrap();
        assert!(!def.mirror.enabled);
        assert_eq!(def.mirror.label_prefix, DEFAULT_MIRROR_LABEL_PREFIX);
        assert!(def.mirror.allowed_actors.is_empty());
        assert!(def.mirror.is_actor_allowed("Alice", Some("alice")));
        assert!(!def.mirror.is_actor_allowed("bob", Some("alice")));
        assert!(!def.mirror.is_actor_allowed("alice", None));

        // 正常パース (重複 login は大文字小文字無視で dedup)
        let c = repo_config(Some(
            r#"
schema = 1
[mirror]
enabled = true
label_prefix = "mq/"
allowed_actors = ["alice", "Bob", "ALICE"]
"#,
        ))
        .unwrap();
        assert!(c.mirror.enabled);
        assert_eq!(c.mirror.label_prefix, "mq/");
        assert_eq!(c.mirror.allowed_actors, ["alice", "Bob"]);
        assert!(c.mirror.is_actor_allowed("bob", None));
        assert!(!c.mirror.is_actor_allowed("charlie", Some("charlie")));

        // 不正値拒否 (label_prefix / allowed_actors / 未知キー / 型違い)
        for bad in [
            "schema = 1\n[mirror]\nenabled = \"yes\"\n",
            "schema = 1\n[mirror]\nlabel_prefix = \"\"\n",
            "schema = 1\n[mirror]\nlabel_prefix = \"pjp mq:\"\n",
            "schema = 1\n[mirror]\nlabel_prefix = \"-pjp:\"\n",
            "schema = 1\n[mirror]\nlabel_prefix = \"a..b:\"\n",
            "schema = 1\n[mirror]\nlabel_prefix = \"a,b:\"\n",
            "schema = 1\n[mirror]\nlabel_prefix = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n",
            "schema = 1\n[mirror]\nallowed_actors = [\"\"]\n",
            "schema = 1\n[mirror]\nallowed_actors = [\"bot[bot]\"]\n",
            "schema = 1\n[mirror]\nallowed_actors = [\"-alice\"]\n",
            "schema = 1\n[mirror]\nallowed_actors = [\"alice--bob\"]\n",
            "schema = 1\n[mirror]\nallowed_actors = \"alice\"\n",
            "schema = 1\n[mirror]\nunknown = true\n",
        ] {
            assert!(repo_config(Some(bad)).is_err(), "{bad}");
        }

        // 手元設定の厳格化: enabled は false への厳格化のみ、allowed_actors は積集合縮小のみ
        let strict = UserConfig::parse(
            r#"
schema = 1
[mirror]
enabled = false
allowed_actors = ["Alice"]
"#,
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = strict.apply(&repo, c.clone());
        assert!(!got.mirror.enabled);
        assert_eq!(got.mirror.allowed_actors, ["alice"]);
        assert!(notes.is_empty(), "{notes:?}");

        // repo 別の [repos."owner/demo-repo".mirror] でも縮小できる
        let per_repo = UserConfig::parse(
            r#"
schema = 1
[repos."owner/demo-repo".mirror]
allowed_actors = ["bob", "charlie"]
"#,
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = per_repo.apply(&repo, c.clone());
        assert_eq!(got.mirror.allowed_actors, ["Bob"]);
        assert_eq!(notes.len(), 1, "{notes:?}");

        // 積集合が空になった場合は denied_all = true になり viewer.login へフォールバックしない
        let disjoint = UserConfig::parse(
            "schema = 1\n[mirror]\nallowed_actors = [\"charlie\"]\n",
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = disjoint.apply(&repo, c.clone());
        assert!(got.mirror.denied_all);
        assert!(!got.mirror.is_actor_allowed("alice", Some("alice")));
        assert!(!got.mirror.is_actor_allowed("charlie", Some("charlie")));
        assert_eq!(notes.len(), 1, "{notes:?}");

        // repo が一覧を指定していて手元が [] なら、viewer.login 本人かつ repo 一覧に含まれるときのみ許可
        let only_viewer =
            UserConfig::parse("schema = 1\n[mirror]\nallowed_actors = []\n", "mq.toml").unwrap();
        let (got, notes) = only_viewer.apply(&repo, c.clone());
        assert!(got.mirror.require_viewer);
        assert!(notes.is_empty(), "{notes:?}");
        assert!(got.mirror.is_actor_allowed("alice", Some("alice")));
        assert!(!got.mirror.is_actor_allowed("bob", Some("alice")));
        assert!(!got.mirror.is_actor_allowed("charlie", Some("charlie")));

        // 緩める方向 (enabled = false -> true, label_prefix 上書き, repo=[] なのに actor 追加) は拒否して notes を返す
        let loose = UserConfig::parse(
            r#"
schema = 1
[mirror]
enabled = true
label_prefix = "custom:"
allowed_actors = ["charlie"]
"#,
            "mq.toml",
        )
        .unwrap();
        let (got, notes) = loose.apply(&repo, def.clone());
        assert_eq!(got, def);
        assert_eq!(notes.len(), 3, "{notes:?}");
    }

    #[test]
    fn repo_dotfiles_mq_config_parses_and_matches_workflows() {
        use crate::observe::{CheckObs, CheckResult, Observation, summarize_checks};

        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../..");
        let path = repo_root.join(REPO_CONFIG);
        if !path.is_file() {
            // Nix flake の sandbox は nix/ 以下だけを source にするため、repo 直下の .pjp/mq.toml が見えない
            assert!(
                !repo_root.join(".git").exists(),
                "repo checkout 内に {} が見当たらない",
                path.display()
            );
            return;
        }

        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} を読めない: {e}", path.display()));
        let cfg = repo_config(Some(&raw))
            .unwrap_or_else(|e| panic!("{} のパースに失敗: {e}", path.display()));

        assert_eq!(cfg.merge.mode, MergeMode::Mechanical);
        assert_eq!(cfg.merge.method, None);
        assert!(!cfg.merge.allow_no_checks);
        assert_eq!(cfg.merge.approval_ttl_seconds, 21_600);
        // 固定した版を照らす check (codex-version など) も、落ちたら merge を止める
        assert!(
            cfg.merge.advisory_checks.is_empty(),
            "{:?}",
            cfg.merge.advisory_checks
        );

        assert_eq!(cfg.release.strategy, ReleaseStrategy::BumpPr);
        assert_eq!(cfg.release.debounce_seconds, 60);
        assert_eq!(cfg.release.max_hold_seconds, 900);
        assert!(cfg.release.bump_pr_auto_merge);
        assert_eq!(
            cfg.release.bump_pr_patterns,
            ["VERSION", "nix/lib/version.nix", "CHANGELOG.md"]
        );
        assert_eq!(cfg.release.tag_prefix, "v");
        assert!(cfg.release.skip_main_ci_on_same_tree);
        assert_eq!(cfg.release.release_workflow.as_deref(), Some("release.yml"));

        assert!(cfg.release.worker.enabled);
        assert_eq!(cfg.release.worker.daily_limit, 10);
        assert_eq!(cfg.release.worker.cli, None);
        assert_eq!(cfg.release.worker.effort, WorkerEffort::High);
        assert_eq!(cfg.release.worker.machine, None);
        assert_eq!(cfg.release.worker.backend, WorkerBackend::Auto);

        assert!(cfg.mirror.enabled);
        assert_eq!(cfg.mirror.label_prefix, DEFAULT_MIRROR_LABEL_PREFIX);
        assert!(cfg.mirror.allowed_actors.is_empty());

        // release_workflow と bump_pr_patterns の各ファイルが実在すること
        let rel_wf = repo_root
            .join(".github/workflows")
            .join(cfg.release.release_workflow.as_deref().unwrap());
        assert!(rel_wf.is_file(), "{} が無い", rel_wf.display());
        for pat in &cfg.release.bump_pr_patterns {
            let target = repo_root.join(pat);
            assert!(target.is_file(), "{} が無い", target.display());
        }

        // advisory_checks 判定: この repo の設定ではどの check の失敗も止める。`<workflow> / <job>` で書いた advisory は、別の workflow の
        // 同じ名前の job と、同じ workflow の別の job には効かない
        let mk = |wf: &str, name: &str, result: CheckResult| CheckObs {
            workflow: Some(wf.to_owned()),
            name: name.to_owned(),
            result,
            started_at: None,
            finished_at: None,
        };
        let checks = [
            mk("ci", "lint", CheckResult::Pass),
            mk("audit", "scan", CheckResult::Fail),
            mk("other", "scan", CheckResult::Fail),
            mk("audit", "report", CheckResult::Fail),
        ];
        let sum = summarize_checks(&checks, &cfg.merge.advisory_checks);
        assert_eq!(
            sum.failed,
            ["audit / scan", "other / scan", "audit / report"]
        );
        let sum = summarize_checks(&checks, &["audit / scan".to_owned()]);
        assert_eq!(sum.failed, ["other / scan", "audit / report"]);
        assert!(sum.pending.is_empty(), "{:?}", sum.pending);

        // bump_pr_patterns 判定: 版上げ 3 ファイルのみならマッチし、通常ファイルや混在・切り詰めはマッチしない
        let bump_files: Vec<String> = ["VERSION", "nix/lib/version.nix", "CHANGELOG.md"]
            .into_iter()
            .map(ToOwned::to_owned)
            .collect();
        assert!(Observation::is_bump_pr_fields(
            "feat/x",
            &bump_files,
            false,
            &cfg
        ));
        assert!(!Observation::is_bump_pr_fields(
            "feat/x",
            &bump_files,
            true,
            &cfg
        ));
        assert!(!Observation::is_bump_pr_fields(
            "feat/x",
            &["CHANGELOG.md".to_owned(), "src/main.rs".to_owned()],
            false,
            &cfg
        ));
        assert!(bump_files.iter().all(|f| {
            cfg.release
                .bump_pr_patterns
                .iter()
                .any(|pat| path_matches(pat, f))
        }));
        for non_bump in ["README.md", "nix/flake.nix", ".pjp/mq.toml"] {
            assert!(!Observation::is_bump_pr_fields(
                "feat/x",
                &[non_bump.to_owned()],
                false,
                &cfg
            ));
            assert!(
                !cfg.release
                    .bump_pr_patterns
                    .iter()
                    .any(|pat| path_matches(pat, non_bump)),
                "{non_bump}"
            );
        }
    }

    #[test]
    fn user_mq_template_parses_and_does_not_clobber_configured_repos() {
        let tpl = include_str!("../assets/user-mq.toml");
        assert!(
            tpl.contains("# dir = "),
            "手元見本に [release.worker].dir の例がある"
        );
        let u = UserConfig::parse(tpl, "user-mq.toml").unwrap();
        assert!(u.defaults.is_empty());
        assert_eq!(u.idle_seconds, Some(crate::worker::IDLE_SECS));

        let repo = RepoKey::parse("example-org/managed-app").unwrap();
        let meta = RepoMeta {
            visibility: Some(RepoVisibility::Private),
            is_fork: Some(false),
        };
        // 未配置 repo では組み込み既定のまま
        let unconfigured = u.resolve(&repo, &RepoConfigSource::Absent, &meta).unwrap();
        assert_eq!(unconfigured.base_kind, BaseKind::BuiltinDefault);
        assert_eq!(unconfigured.config, MqConfig::default());
        assert!(unconfigured.tightened.is_empty());
        assert!(unconfigured.unused_notes.is_empty());

        // 配置済み repo の mechanical / bump-pr / worker / mirror を一切ダウングレードしない
        let raw_repo_cfg = r#"
schema = 1
[merge]
mode = "mechanical"
method = "squash"
allow_no_checks = true
advisory_checks = ["audit / scan"]
approval_ttl_seconds = 43200
[release]
strategy = "bump-pr"
[release.worker]
enabled = true
[mirror]
enabled = true
"#;
        let configured = u
            .resolve(
                &repo,
                &RepoConfigSource::Present(raw_repo_cfg.to_owned()),
                &meta,
            )
            .unwrap();
        assert_eq!(configured.base_kind, BaseKind::RepoFile);
        assert_eq!(configured.config, repo_config(Some(raw_repo_cfg)).unwrap());
        assert!(configured.tightened.is_empty());
        assert!(configured.unused_notes.is_empty());
    }

    /// CLI を探す順は、agent-selector (`nix/pkgs/agent-selector/src/choice.rs`) と同じ。既定の model は性能レベルの対応表から引き、そちらの試験が
    /// choice.rs と突き合わせる。
    #[test]
    fn search_order_matches_choice_rs() {
        let pkgs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let choice = std::fs::read_to_string(pkgs.join("agent-selector/src/choice.rs"))
            .expect("choice.rs が読めない (Nix の試験では pjp-tools の src に足してある)");
        assert!(
            choice
                .contains("pub const ALL: [Agent; 3] = [Agent::Claude, Agent::Agy, Agent::Codex];"),
            "agent-selector の並びが変わった"
        );
        assert_eq!(
            WorkerCli::ALL,
            [WorkerCli::Claude, WorkerCli::Agy, WorkerCli::Codex]
        );
    }

    #[test]
    fn host_worker_reads_every_form() {
        let of = |level: Option<AgentLevel>, pair: Option<(&str, WorkerEffort)>| HostWorker {
            cli: WorkerCli::Claude,
            account: None,
            level,
            model: pair.map(|(m, _)| m.to_owned()),
            effort: pair.map(|(_, e)| e),
            deployed: false,
        };
        let opus = Some(("claude-opus-5-6", WorkerEffort::High));
        for (body, want) in [
            ("", of(None, None)),
            ("level = \"L3\"\n", of(Some(AgentLevel::L3), None)),
            (
                "model = \"claude-opus-5-6\"\neffort = \"high\"\n",
                of(None, opus),
            ),
            (
                "account = \"work\"\n",
                HostWorker {
                    account: Account::parse("work"),
                    ..of(None, None)
                },
            ),
        ] {
            let text = format!("schema = 1\n[release.worker]\ncli = \"claude\"\n{body}");
            // Windows のエディターが付ける BOM や CRLF があっても読む
            let crlf = text.replace('\n', "\r\n");
            for t in [&text, &crlf, &format!("\u{feff}{crlf}")] {
                assert_eq!(HostWorker::parse(t, "mq.host.toml").unwrap(), want);
            }
        }
    }

    #[test]
    fn host_worker_reads_the_sample_and_rejects_the_rest() {
        // 頭のコメントのあるものは、dotfiles が配ったもの。行末が CRLF になっていても分かる (見本も、git が CRLF で取り出した Windows では CRLF)
        let lf = HOST_CONFIG_SAMPLE.replace("\r\n", "\n");
        for text in [&lf, &lf.replace('\n', "\r\n")] {
            let got = HostWorker::parse(text, "mq.host.toml").unwrap();
            assert!(got.deployed && got.cli == WorkerCli::Claude, "{got:?}");
        }

        let full = "cli = \"agy\"\nmodel = \"gemini-4-neon-high\"\neffort = \"low\"\n";
        let worker = |body: &str| format!("schema = 1\n[release.worker]\n{body}");
        for (bad, wants) in [
            (format!("[release.worker]\n{full}"), &["schema = 1"][..]),
            ("schema = 1\n".to_owned(), &["cli がありません"]),
            ("schema = 1\n[release]\n".to_owned(), &["cli がありません"]),
            (worker("level = \"L2\"\n"), &["cli がありません"]),
            (
                worker("cli = \"claude\"\neffort = \"high\"\n"),
                &["model がありません", "2 つとも"],
            ),
            (
                worker("cli = \"claude\"\nmodel = \"x\"\n"),
                &["effort がありません", "2 つとも"],
            ),
            (
                worker("cli = \"claude\"\nlevel = \"L2\"\neffort = \"high\"\n"),
                &["level と effort", "一緒に"],
            ),
            (
                worker("cli = \"claude\"\nlevel = \"L5\"\n"),
                &["level", "L1・L2・L3・L4"],
            ),
            (
                worker(&format!("{full}machine = \"box-a\"\n")),
                &["知らないキー machine"],
            ),
            (
                format!("schema = 1\n[merge]\nmode = \"shadow\"\n[release.worker]\n{full}"),
                &["知らないキー merge"],
            ),
            (
                format!("schema = 1\n[release]\nstrategy = \"none\"\n[release.worker]\n{full}"),
                &["知らないキー strategy"],
            ),
            (
                worker("cli = \"claude\"\nmodel = \"claude-opus-5-6\"\neffort = \"ultra\"\n"),
                &["effort", "low・medium・high・xhigh・max"],
            ),
            (
                worker("cli = \"claude\"\nmodel = \"a b\"\neffort = \"high\"\n"),
                &["model", "空白"],
            ),
            (worker("account = \"work\"\n"), &["cli がありません"]),
            (
                worker("cli = \"claude\"\naccount = \"claude-work\"\n"),
                &["account は", "claude-work なら work"],
            ),
        ] {
            let e = HostWorker::parse(&bad, "/c/mq.host.toml").unwrap_err();
            assert!(e.message().contains("/c/mq.host.toml"), "{bad:?}: {e}");
            for want in wants {
                assert!(e.message().contains(want), "{bad:?}: {want}: {e}");
            }
        }
    }

    /// `[release.worker]` の中身 (repo・手元の `mq.toml`) と、このホストの値から、3 段階の解決をした結果。
    fn settle(repo: &str, host: Option<(&str, &str, &str)>, user: &str) -> ResolvedConfig {
        let mut u = UserConfig::parse(&format!("schema = 1\n{user}"), "mq.toml").unwrap();
        u.host = host.map(|(cli, model, effort)| HostWorker {
            cli: WorkerCli::from_name(cli).unwrap(),
            account: None,
            level: None,
            model: Some(model.to_owned()),
            effort: Some(WorkerEffort::from_name(effort).unwrap()),
            deployed: true,
        });
        u.resolve(
            &RepoKey::parse("owner/demo-repo").unwrap(),
            &RepoConfigSource::Present(format!(
                "schema = 1\n[release.worker]\nenabled = true\n{repo}"
            )),
            &RepoMeta::default(),
        )
        .unwrap()
    }

    #[test]
    fn worker_cli_and_model_are_picked_as_a_pair() {
        const REPO: &str = ".pjp/mq.toml";
        const HOST: &str = "このホストの設定 (mq.host.toml)";
        const USER: &str = "手元の全体の設定 (厳格化)";
        const OPUS: (&str, &str, &str) = ("claude", "claude-opus-5-6", "high");
        const GEMINI: &str = "[release.worker]\ncli = \"agy\"\nmodel = \"gemini-4-neon-high\"\n";
        const ONLY_GEMINI: &str = "[release.worker]\nmodel = \"gemini-4-neon-high\"\n";
        type Pick = Option<(&'static str, &'static str)>;
        // (名前, repo, このホスト, 手元, cli と由来, model と由来, 使わないわけに出る字)
        type Case<'a> = (
            &'a str,
            &'a str,
            Option<(&'a str, &'a str, &'a str)>,
            &'a str,
            Pick,
            Pick,
            &'a [&'a str],
        );
        let cases: &[Case<'_>] = &[
            (
                "ホストの組が、共通の組より先",
                "",
                Some(OPUS),
                GEMINI,
                Some(("claude", HOST)),
                Some(("claude-opus-5-6", HOST)),
                &[
                    "手元の全体の設定の release.worker.cli",
                    "手元の全体の設定の release.worker.model",
                ],
            ),
            (
                "ホストの値が無ければ、共通の組",
                "",
                None,
                GEMINI,
                Some(("agy", USER)),
                Some(("gemini-4-neon-high", USER)),
                &[],
            ),
            (
                "repo が cli だけを決めたら、同じ cli を書いた段の model",
                "cli = \"agy\"\n",
                Some(OPUS),
                GEMINI,
                Some(("agy", REPO)),
                Some(("gemini-4-neon-high", USER)),
                &["このホストの設定 (mq.host.toml)の release.worker.cli"],
            ),
            (
                "repo の cli と同じ段が無ければ、model は決まらない",
                "cli = \"codex\"\n",
                Some(OPUS),
                GEMINI,
                Some(("codex", REPO)),
                None,
                &[
                    "このホストの設定 (mq.host.toml)の release.worker.model",
                    "手元の全体の設定の release.worker.model",
                ],
            ),
            (
                "repo の組は、同じ cli のホストの model より先",
                "cli = \"claude\"\nmodel = \"claude-sonnet-5-6\"\n",
                Some(OPUS),
                "",
                Some(("claude", REPO)),
                Some(("claude-sonnet-5-6", REPO)),
                &["このホストの設定 (mq.host.toml)の release.worker.model"],
            ),
            (
                "cli を書いていない段の model は、ほかの段の cli と組にしない",
                "model = \"gemini-4-neon-high\"\n",
                Some(OPUS),
                "",
                Some(("claude", HOST)),
                Some(("claude-opus-5-6", HOST)),
                &[".pjp/mq.tomlの release.worker.model", "cli を書いていない"],
            ),
            (
                "\"default\" は、どの cli とも組にできる",
                "model = \"default\"\n",
                None,
                "[release.worker]\ncli = \"claude\"\n",
                Some(("claude", USER)),
                Some(("default", REPO)),
                &[],
            ),
            (
                "model だけでは、cli も model も決まらない",
                "",
                None,
                ONLY_GEMINI,
                None,
                None,
                &[
                    "手元の全体の設定の release.worker.model",
                    "cli を書いていない",
                ],
            ),
        ];
        for (name, repo, host, user, cli, model, notes) in cases {
            let r = settle(repo, *host, user);
            let w = &r.config.release.worker;
            let from = |key: &str| r.origins[key].as_str();
            assert_eq!(
                w.cli.map(|c| (c.name(), from("release.worker.cli"))),
                *cli,
                "{name}"
            );
            assert_eq!(
                w.model
                    .as_deref()
                    .map(|m| (m, from("release.worker.model"))),
                *model,
                "{name}"
            );
            for want in *notes {
                assert!(
                    r.unused_notes.iter().any(|n| n.contains(want)),
                    "{name}: {want}: {:?}",
                    r.unused_notes
                );
            }
            if notes.is_empty() {
                assert!(r.unused_notes.is_empty(), "{name}: {:?}", r.unused_notes);
            }
        }

        // .pjp/mq.toml の無い repo では、ホストの値が [[defaults]] の組より先。[[defaults]] どうしは今の順のまま
        let user = r#"
schema = 1
[[defaults]]
match = ["owner/*"]
[defaults.release.worker]
cli = "agy"
model = "gemini-4-neon-high"
effort = "low"
[[defaults]]
match = ["owner/demo-repo"]
[defaults.release.worker]
cli = "codex"
"#;
        let mut u = UserConfig::parse(user, "mq.toml").unwrap();
        let repo = RepoKey::parse("owner/demo-repo").unwrap();
        let meta = RepoMeta {
            visibility: Some(RepoVisibility::Private),
            is_fork: Some(false),
        };
        let pick = |u: &UserConfig| {
            let w = u
                .resolve(&repo, &RepoConfigSource::Absent, &meta)
                .unwrap()
                .config
                .release
                .worker;
            (w.cli, w.model, w.effort)
        };
        assert_eq!(
            pick(&u),
            (Some(WorkerCli::Codex), None, WorkerEffort::Low),
            "後の規則の cli に、前の規則の別の cli の model を付けない"
        );
        u.host = Some(
            HostWorker::parse(
                "schema = 1\n[release.worker]\ncli = \"claude\"\nmodel = \"claude-opus-5-6\"\neffort = \"high\"\n",
                "mq.host.toml",
            )
            .unwrap(),
        );
        assert_eq!(
            pick(&u),
            (
                Some(WorkerCli::Claude),
                Some("claude-opus-5-6".to_owned()),
                WorkerEffort::High
            )
        );
    }

    #[test]
    fn worker_effort_of_the_host() {
        let host = |effort: &'static str| Some(("claude", "claude-opus-5-6", effort));
        const LOW: &str = "[release.worker]\neffort = \"low\"\n";
        // (名前, repo, このホスト, 手元, effort, 明示か, 使わないわけに出る字)
        type Case<'a> = (
            &'a str,
            &'a str,
            Option<(&'a str, &'a str, &'a str)>,
            &'a str,
            WorkerEffort,
            bool,
            Option<&'a str>,
        );
        let cases: &[Case<'_>] = &[
            (
                "repo が書いていなければ、既定の high より高くてもそのまま",
                "",
                host("xhigh"),
                "",
                WorkerEffort::Xhigh,
                true,
                None,
            ),
            (
                "repo の値より低ければ下げる",
                "effort = \"high\"\n",
                host("medium"),
                "",
                WorkerEffort::Medium,
                true,
                None,
            ),
            (
                "repo の値より高くはしない",
                "effort = \"high\"\n",
                host("max"),
                "",
                WorkerEffort::High,
                true,
                Some("このホストの設定 (mq.host.toml)の release.worker.effort"),
            ),
            (
                "ホストの組を使ったら、共通の effort は見ない",
                "",
                host("high"),
                LOW,
                WorkerEffort::High,
                true,
                Some("手元の全体の設定の release.worker.effort"),
            ),
            (
                "repo の cli がホストと違えば、ホストの effort も使わない",
                "cli = \"agy\"\n",
                host("max"),
                LOW,
                WorkerEffort::Low,
                true,
                Some("このホストの設定 (mq.host.toml)の release.worker.effort"),
            ),
            (
                "ホストの値が無ければ、今までどおり",
                "",
                None,
                LOW,
                WorkerEffort::Low,
                true,
                None,
            ),
        ];
        for (name, repo, host, user, effort, explicit, note) in cases {
            let r = settle(repo, *host, user);
            let w = &r.config.release.worker;
            assert_eq!(
                (w.effort, w.effort_explicit),
                (*effort, *explicit),
                "{name}"
            );
            let found = |want: &str| r.unused_notes.iter().any(|n| n.contains(want));
            match note {
                Some(want) => assert!(found(want), "{name}: {:?}", r.unused_notes),
                None => assert!(
                    !found("release.worker.effort"),
                    "{name}: {:?}",
                    r.unused_notes
                ),
            }
        }
        let r = settle("", host("xhigh"), "");
        assert_eq!(
            r.origins["release.worker.effort"],
            "このホストの設定 (mq.host.toml)"
        );
    }

    #[test]
    fn level_is_read_and_does_not_mix() {
        // repo・手元の全体・手元の repo ごと・[[defaults]] のどれにも書ける
        let c = repo_config(Some("schema = 1\n[release.worker]\nlevel = \"L3\"\n")).unwrap();
        assert_eq!(c.release.worker.level, Some(AgentLevel::L3));
        let user = |at: &str, body: &str| {
            let text = format!("schema = 1\n[[defaults]]\nmatch = [\"owner/*\"]\n{at}\n{body}\n");
            UserConfig::parse(&text, "mq.toml")
        };
        let places = [
            "[release.worker]",
            "[repos.\"owner/demo-repo\".release.worker]",
            "[defaults.release.worker]",
        ];
        for at in places {
            user(at, "level = \"L1\"").unwrap();
        }
        for (body, want) in [
            ("level = \"L5\"", "L1・L2・L3・L4"),
            ("level = \"2\"", "L1・L2・L3・L4"),
            ("level = 2", "level は文字列"),
            (
                "cli = \"claude\"\nlevel = \"L2\"\nmodel = \"claude-opus-5-6\"",
                "level と model は一緒に書けません",
            ),
            (
                "level = \"L2\"\neffort = \"high\"",
                "level と effort は一緒に書けません",
            ),
        ] {
            let repo = format!("schema = 1\n[release.worker]\n{body}\n");
            let e = repo_config(Some(&repo)).unwrap_err();
            assert!(e.message().contains(want), "{body}: {e}");
            for at in places {
                let e = user(at, body).unwrap_err();
                assert!(
                    e.message().contains(want) && e.message().contains("mq.toml"),
                    "{at} {body}: {e}"
                );
            }
        }
    }

    #[test]
    fn account_is_written_only_on_this_machine() {
        let user = |at: &str, value: &str| {
            let text = format!(
                "schema = 1\n[[defaults]]\nmatch = [\"owner/*\"]\n{at}\naccount = {value}\n"
            );
            UserConfig::parse(&text, "/c/mq.toml")
        };
        for at in [
            "[release.worker]",
            "[repos.\"owner/demo-repo\".release.worker]",
            "[defaults.release.worker]",
        ] {
            for ok in ["\"work\"", "\"default\""] {
                user(at, ok).unwrap();
            }
            // 誤った値は、文に出さない (token を貼り間違えても、控えや知らせに残らないように)
            for bad in [
                "\"sk-ant-oat01-dummy\"",
                "\"My-Token-123\"",
                "\"claude-main\"",
            ] {
                let e = user(at, bad).unwrap_err();
                let text = e.message();
                assert!(
                    text.contains("/c/mq.toml") && text.contains("account は default"),
                    "{at} {bad}: {e}"
                );
                assert!(!text.contains(bad.trim_matches('"')), "{at} {bad}: {e}");
            }
            let e = user(at, "1").unwrap_err();
            assert!(e.message().contains("account は文字列"), "{at}: {e}");
        }

        // repo の設定に書いたら、その repo だけが止まる
        for value in ["work", "default"] {
            let text = format!("schema = 1\n[release.worker]\naccount = \"{value}\"\n");
            let e = repo_config(Some(&text)).unwrap_err();
            for want in [
                ".pjp/mq.toml の [release.worker].account は指定できません",
                "PC ごとに違う",
                "mq.host.toml",
            ] {
                assert!(e.message().contains(want), "{want}: {e}");
            }
        }
    }

    #[test]
    fn account_across_places() {
        const HOST: &str = "このホストの設定 (mq.host.toml)";
        const ALL: &str = "手元の全体の設定";
        const THIS: &str = "手元のこの repo の設定";
        const WIDE: &str = "[[defaults]] #1 (owner/*)";
        const EXACT: &str = "[[defaults]] #2 (owner/demo-repo)";
        // 手元の mq.toml に、所ごとの account を書いたもの (広域・完全一致・全体・repo ごと)
        let user = |wide: &str, exact: &str, all: &str, this: &str| {
            let line = |v: &str| match v {
                "" => String::new(),
                v => format!("account = \"{v}\"\n"),
            };
            format!(
                "[[defaults]]\nmatch = [\"owner/*\"]\n[defaults.release.worker]\n{}\
                 [[defaults]]\nmatch = [\"owner/demo-repo\"]\n[defaults.release.worker]\n{}\
                 [release.worker]\n{}[repos.\"owner/demo-repo\".release.worker]\n{}",
                line(wide),
                line(exact),
                line(all),
                line(this),
            )
        };
        let on_host = |v: &str| format!("cli = \"claude\"\naccount = \"{v}\"\n");
        struct Case<'a> {
            name: &'a str,
            host: Option<String>,
            user: String,
            /// 効くアカウントと由来。
            want: Option<(&'a str, &'a str)>,
            /// 使わないわけが出る所。
            unused: &'a [&'a str],
        }
        let cases = [
            Case {
                name: "どこにも無い",
                host: Some("cli = \"claude\"\n".to_owned()),
                user: user("", "", "", ""),
                want: None,
                unused: &[],
            },
            Case {
                name: "このホストの値が、手元の mq.toml のどれよりも先",
                host: Some(on_host("work")),
                user: user("a", "b", "c", "d"),
                want: Some(("work", HOST)),
                unused: &[THIS, EXACT, WIDE, ALL],
            },
            Case {
                name: "手元の mq.toml の中は、repo ごとの値が先",
                host: None,
                user: user("a", "b", "c", "work"),
                want: Some(("work", THIS)),
                unused: &[EXACT, WIDE, ALL],
            },
            Case {
                name: "次に、狭い規則",
                host: None,
                user: user("a", "work", "c", ""),
                want: Some(("work", EXACT)),
                unused: &[WIDE, ALL],
            },
            Case {
                name: "広い規則も、全体の値より先",
                host: None,
                user: user("work", "", "c", ""),
                want: Some(("work", WIDE)),
                unused: &[ALL],
            },
            Case {
                name: "全体の値",
                host: None,
                user: user("", "", "work", ""),
                want: Some(("work", ALL)),
                unused: &[],
            },
            Case {
                name: "default は、弱い所の名前を打ち消す",
                host: Some(on_host("default")),
                user: user("", "", "work", ""),
                want: Some(("default", HOST)),
                unused: &[ALL],
            },
            Case {
                name: "同じ値なら、使わないわけは出さない",
                host: Some(on_host("work")),
                user: user("", "", "work", "work"),
                want: Some(("work", HOST)),
                unused: &[],
            },
        ];
        // ワーカーは .pjp/mq.toml のある repo でだけ起きる。どちらの repo でも、同じ所の値が効く
        let kinds = [None, Some("")];
        for (c, repo) in cases.iter().flat_map(|c| kinds.map(|repo| (c, repo))) {
            let r = resolve_worker(repo, c.host.as_deref(), &c.user);
            let name = format!("{}・{repo:?}", c.name);
            let got = r.config.release.worker.account.as_ref();
            assert_eq!(got.map(Account::name), c.want.map(|(v, _)| v), "{name}");
            let from = c.want.map_or(BUILTIN_ORIGIN, |(_, from)| from);
            assert_eq!(r.origins["release.worker.account"], from, "{name}");
            let unused: Vec<&String> = r
                .unused_notes
                .iter()
                .filter(|n| n.contains("release.worker.account"))
                .collect();
            let want: Vec<String> = c
                .unused
                .iter()
                .map(|place| {
                    let (v, from) = c.want.unwrap();
                    format!(
                        "{place}の release.worker.account は使わない ({from} が {v} に決めている)"
                    )
                })
                .collect();
            assert_eq!(unused, want.iter().collect::<Vec<_>>(), "{name}");
            assert!(
                !r.tightened.iter().any(|t| t.contains("account")),
                "厳しくする値ではない: {name}: {:?}",
                r.tightened
            );
        }

        // その表の cli によらない: 負けた cli の表のものも、claude でない cli の表のものも効く
        for (host, user) in [
            (
                "cli = \"codex\"\n",
                "[release.worker]\ncli = \"claude\"\naccount = \"work\"\n",
            ),
            ("cli = \"agy\"\naccount = \"work\"\n", ""),
        ] {
            let r = resolve_worker(Some("cli = \"claude\"\n"), Some(host), user);
            let w = &r.config.release.worker;
            assert_eq!(
                (w.cli, w.account.as_ref().map(Account::name)),
                (Some(WorkerCli::Claude), Some("work")),
                "{host}{user}"
            );
        }
    }

    #[test]
    fn a_rule_gives_only_its_account_to_a_repo_with_a_config_file() {
        let user = |head: &str| {
            let text = format!(
                "schema = 1\n[[defaults]]\nmatch = [\"owner/*\"]\n{head}[defaults.merge]\nmode = \"shadow\"\n\
                 [defaults.release.worker]\naccount = \"work\"\ncli = \"claude\"\nlevel = \"L1\"\n"
            );
            UserConfig::parse(&text, "mq.toml").unwrap()
        };
        let resolve = |head: &str, meta: &RepoMeta| {
            let repo = RepoKey::parse("owner/demo-repo").unwrap();
            let source = RepoConfigSource::Present("schema = 1\n".to_owned());
            let r = user(head).resolve(&repo, &source, meta).unwrap();
            let account = r.config.release.worker.account.clone();
            let [skipped] = &r.skipped_defaults[..] else {
                panic!("{:?}", r.skipped_defaults);
            };
            (account, skipped.reason.clone(), r)
        };
        let ours = RepoMeta {
            visibility: Some(RepoVisibility::Private),
            is_fork: Some(false),
        };
        // account だけが効き、ほかの値は、今までどおり使わない
        let (account, reason, r) = resolve("", &ours);
        assert_eq!(account.as_ref().map(Account::name), Some("work"));
        assert_eq!(
            reason,
            "repo に .pjp/mq.toml があるため、release.worker.account のほかは使わない"
        );
        assert_eq!(r.config.merge.mode, MergeMode::Delegate);
        let w = &r.config.release.worker;
        assert_eq!((w.cli, w.level), (None, None));
        assert_eq!(
            r.origins["release.worker.account"],
            "[[defaults]] #1 (owner/*)"
        );

        // 規則のフィルタ (exclude・公開範囲・fork) は、account にも効く
        let fork = RepoMeta {
            is_fork: Some(true),
            ..ours
        };
        for (head, meta, want) in [
            ("exclude = [\"owner/demo-repo\"]\n", &ours, "exclude"),
            ("visibility = [\"public\"]\n", &ours, "visibility=private"),
            ("", &fork, "fork のため除外"),
        ] {
            let (account, reason, _) = resolve(head, meta);
            assert_eq!(account, None, "{head}");
            assert!(reason.contains(want), "{head}: {reason}");
        }
    }

    /// `[release.worker]` の中身 (repo・このホスト) と手元の `mq.toml` から、3 段階の解決をした結果。`repo` が None なら `.pjp/mq.toml` が無い。
    fn resolve_worker(repo: Option<&str>, host: Option<&str>, user: &str) -> ResolvedConfig {
        let mut u = UserConfig::parse(&format!("schema = 1\n{user}"), "mq.toml").unwrap();
        u.host = host.map(|body| {
            let text = format!("schema = 1\n[release.worker]\n{body}");
            HostWorker::parse(&text, "mq.host.toml").unwrap()
        });
        let source = match repo {
            None => RepoConfigSource::Absent,
            Some(body) => RepoConfigSource::Present(format!(
                "schema = 1\n[release.worker]\nenabled = true\n{body}"
            )),
        };
        let meta = RepoMeta {
            visibility: Some(RepoVisibility::Private),
            is_fork: Some(false),
        };
        u.resolve(&RepoKey::parse("owner/demo-repo").unwrap(), &source, &meta)
            .unwrap()
    }

    #[test]
    fn worker_level_across_places() {
        const REPO: &str = ".pjp/mq.toml";
        const HOST: &str = "このホストの設定 (mq.host.toml)";
        const USER: &str = "手元の全体の設定 (厳格化)";
        const THIS: &str = "手元のこの repo の設定 (厳格化)";
        const OPUS: &str = "cli = \"claude\"\nmodel = \"claude-opus-5-6\"\neffort = \"high\"\n";
        struct Case<'a> {
            name: &'a str,
            repo: &'a str,
            host: Option<&'a str>,
            user: &'a str,
            cli: Option<&'a str>,
            /// 決まった level と由来。
            level: Option<(&'a str, &'a str)>,
            /// 直に書いた model・effort のうち、効くもの。
            model: Option<&'a str>,
            effort: Option<&'a str>,
            /// 使わないわけに出る字。
            notes: &'a [&'a str],
        }
        let cases = [
            Case {
                name: "level は共通、cli はホスト。cli の負けた表の level も使う",
                repo: "",
                host: Some("cli = \"claude\"\n"),
                user: "[release.worker]\ncli = \"agy\"\nlevel = \"L2\"\n",
                cli: Some("claude"),
                level: Some(("L2", USER)),
                model: None,
                effort: None,
                notes: &["手元の全体の設定の release.worker.cli"],
            },
            Case {
                name: "effort は repo、level はホスト",
                repo: "effort = \"high\"\n",
                host: Some("cli = \"agy\"\nlevel = \"L3\"\n"),
                user: "",
                cli: Some("agy"),
                level: Some(("L3", HOST)),
                model: None,
                effort: Some("high"),
                notes: &[],
            },
            Case {
                name: "手元の低い level は、repo の level を下げる",
                repo: "level = \"L3\"\n",
                host: None,
                user: "[release.worker]\ncli = \"claude\"\nlevel = \"L2\"\n",
                cli: Some("claude"),
                level: Some(("L2", USER)),
                model: None,
                effort: None,
                notes: &[],
            },
            Case {
                name: "手元の level は、repo の level を上げない",
                repo: "level = \"L1\"\n",
                host: None,
                user: "[release.worker]\nlevel = \"L2\"\n",
                cli: None,
                level: Some(("L1", REPO)),
                model: None,
                effort: None,
                notes: &["手元の全体の設定の release.worker.level", "L1 より高い"],
            },
            Case {
                name: "手元だけの level は、既定の L2 より上げられない",
                repo: "",
                host: None,
                user: "[release.worker]\ncli = \"claude\"\nlevel = \"L3\"\n",
                cli: Some("claude"),
                level: None,
                model: None,
                effort: None,
                notes: &[
                    "手元の全体の設定の release.worker.level",
                    "既定の L2 より高い",
                    "mq.host.toml",
                ],
            },
            Case {
                name: "どこにも無い",
                repo: "",
                host: Some("cli = \"codex\"\n"),
                user: "",
                cli: Some("codex"),
                level: None,
                model: None,
                effort: None,
                notes: &[],
            },
            Case {
                name: "ホストの level は、repo の level を上げない。負けても、共通の level は見ない",
                repo: "level = \"L2\"\n",
                host: Some("cli = \"claude\"\nlevel = \"L3\"\n"),
                user: "[release.worker]\nlevel = \"L1\"\n",
                cli: Some("claude"),
                level: Some(("L2", REPO)),
                model: None,
                effort: None,
                notes: &[
                    "このホストの設定 (mq.host.toml)の release.worker.level は使わない (repo の L2 より高い)",
                    "手元の全体の設定の release.worker.level は使わない (このホストの設定 (mq.host.toml) が決めている)",
                ],
            },
            Case {
                name: "ホストの低い level は、repo の level を下げる",
                repo: "level = \"L4\"\n",
                host: Some("cli = \"claude\"\nlevel = \"L1\"\n"),
                user: "",
                cli: Some("claude"),
                level: Some(("L1", HOST)),
                model: None,
                effort: None,
                notes: &[],
            },
            Case {
                name: "repo が書いていなければ、ホストの level は既定より高くてもそのまま",
                repo: "",
                host: Some("cli = \"claude\"\nlevel = \"L4\"\n"),
                user: "[release.worker]\nlevel = \"L1\"\n",
                cli: Some("claude"),
                level: Some(("L4", HOST)),
                model: None,
                effort: None,
                notes: &["手元の全体の設定の release.worker.level"],
            },
            Case {
                name: "ホストの cli が repo に負けても、level は使う",
                repo: "cli = \"agy\"\n",
                host: Some("cli = \"claude\"\nlevel = \"L3\"\n"),
                user: "",
                cli: Some("agy"),
                level: Some(("L3", HOST)),
                model: None,
                effort: None,
                notes: &["このホストの設定 (mq.host.toml)の release.worker.cli"],
            },
            Case {
                name: "この repo だけの level は、手元の全体の level をさらに下げる",
                repo: "",
                host: None,
                user: "[release.worker]\ncli = \"claude\"\nlevel = \"L2\"\n[repos.\"owner/demo-repo\".release.worker]\nlevel = \"L1\"\n",
                cli: Some("claude"),
                level: Some(("L1", THIS)),
                model: None,
                effort: None,
                notes: &[],
            },
            Case {
                name: "ホストの model と effort を使ったら、共通の level は見ない",
                repo: "",
                host: Some(OPUS),
                user: "[release.worker]\nlevel = \"L1\"\n",
                cli: Some("claude"),
                level: None,
                model: Some("claude-opus-5-6"),
                effort: Some("high"),
                notes: &["手元の全体の設定の release.worker.level"],
            },
            Case {
                name: "ホストの model と effort が別の CLI のものなら、共通の level を使う",
                repo: "cli = \"agy\"\n",
                host: Some(OPUS),
                user: "[release.worker]\nlevel = \"L1\"\n",
                cli: Some("agy"),
                level: Some(("L1", USER)),
                model: None,
                effort: None,
                notes: &["このホストの設定 (mq.host.toml)の release.worker.effort"],
            },
            Case {
                name: "repo の model は、手元の level より先。level は effort に効く",
                repo: "cli = \"claude\"\nmodel = \"claude-sonnet-5-6\"\n",
                host: None,
                user: "[release.worker]\nlevel = \"L1\"\n",
                cli: Some("claude"),
                level: Some(("L1", USER)),
                model: Some("claude-sonnet-5-6"),
                effort: None,
                notes: &[],
            },
            Case {
                name: "repo の level は、手元の同じ CLI の model より先",
                repo: "cli = \"agy\"\nlevel = \"L1\"\n",
                host: None,
                user: "[release.worker]\ncli = \"agy\"\nmodel = \"gemini-4-neon-high\"\n",
                cli: Some("agy"),
                level: Some(("L1", REPO)),
                model: None,
                effort: None,
                notes: &[
                    "手元の全体の設定の release.worker.model は使わない (.pjp/mq.toml が level を決めている)",
                ],
            },
            Case {
                name: "repo の effort と手元の level は、起こすときに低い方へ (ここでは両方を残す)",
                repo: "effort = \"max\"\n",
                host: None,
                user: "[release.worker]\ncli = \"claude\"\nlevel = \"L2\"\n",
                cli: Some("claude"),
                level: Some(("L2", USER)),
                model: None,
                effort: Some("max"),
                notes: &[],
            },
            Case {
                name: "repo の level と手元の effort も、両方を残す (既定の high より高くてもよい)",
                repo: "level = \"L3\"\n",
                host: None,
                user: "[release.worker]\ncli = \"claude\"\neffort = \"xhigh\"\n",
                cli: Some("claude"),
                level: Some(("L3", REPO)),
                model: None,
                effort: Some("xhigh"),
                notes: &[],
            },
        ];
        for c in &cases {
            let r = resolve_worker(Some(c.repo), c.host, c.user);
            let w = &r.config.release.worker;
            let name = c.name;
            assert_eq!(w.cli.map(WorkerCli::name), c.cli, "{name}");
            assert_eq!(
                w.level
                    .map(|l| (l.name(), r.origins["release.worker.level"].as_str())),
                c.level,
                "{name}"
            );
            assert_eq!(w.model.as_deref(), c.model, "{name}");
            assert_eq!(
                w.effort_explicit.then(|| w.effort.name()),
                c.effort,
                "{name}"
            );
            assert!(!w.effort_over_level, "{name}");
            for want in c.notes {
                assert!(
                    r.unused_notes.iter().any(|n| n.contains(want)),
                    "{name}: {want}: {:?}",
                    r.unused_notes
                );
            }
            if c.notes.is_empty() {
                assert!(r.unused_notes.is_empty(), "{name}: {:?}", r.unused_notes);
            }
            let shown = r.origin_summary().contains("release.worker.level ←");
            assert_eq!(shown, c.level.is_some(), "{name}");
        }
        // 手元で効いたものは、厳格化の明細にも出る
        let r = resolve_worker(
            Some("level = \"L3\"\n"),
            None,
            "[release.worker]\nlevel = \"L2\"\n",
        );
        assert_eq!(
            r.tightened,
            ["手元の全体の設定: release.worker.level (L3 → L2)"]
        );
        // どちらが低いかは CLI が決まるまで分からないので、下げたとは言い切らない
        let r = resolve_worker(
            Some("level = \"L1\"\n"),
            None,
            "[release.worker]\neffort = \"max\"\n",
        );
        assert_eq!(
            r.tightened,
            ["手元の全体の設定: release.worker.effort (level=L1 の effort → max との低い方)"]
        );
    }

    #[test]
    fn worker_level_in_the_default_rules() {
        let rules = |wide: &str, exact: &str, rest: &str| {
            format!(
                "[[defaults]]\nmatch = [\"owner/*\"]\n[defaults.release.worker]\n{wide}\n\
                 [[defaults]]\nmatch = [\"owner/demo-repo\"]\n[defaults.release.worker]\n{exact}\n{rest}"
            )
        };
        let worker =
            |host: Option<&str>, user: &str| resolve_worker(None, host, user).config.release.worker;
        // 強い規則の effort は、弱い規則の level では下げない。model は level から引く
        let w = worker(None, &rules("level = \"L1\"", "effort = \"max\"", ""));
        assert_eq!(
            (w.level, w.effort, w.effort_over_level),
            (Some(AgentLevel::L1), WorkerEffort::Max, true)
        );
        // 手元の level は、[[defaults]] で決まった effort も下げる
        let w = worker(
            None,
            &rules(
                "level = \"L1\"",
                "effort = \"max\"",
                "[release.worker]\nlevel = \"L1\"\n",
            ),
        );
        assert_eq!(
            (w.level, w.effort, w.effort_over_level),
            (Some(AgentLevel::L1), WorkerEffort::Max, false)
        );
        // 強い規則の level は、弱い規則の model と effort を置き換える
        let w = worker(
            None,
            &rules(
                "cli = \"agy\"\nmodel = \"gemini-4-neon-high\"\neffort = \"low\"",
                "level = \"L3\"",
                "",
            ),
        );
        assert_eq!(
            (w.cli, w.level, w.model, w.effort_explicit),
            (Some(WorkerCli::Agy), Some(AgentLevel::L3), None, false)
        );
        // ホストに強さがあれば規則のものは見ない。cli だけなら、規則の level が効く
        let wide = rules("level = \"L1\"", "daily_limit = 1", "");
        let w = worker(Some("cli = \"claude\"\nlevel = \"L4\"\n"), &wide);
        assert_eq!(w.level, Some(AgentLevel::L4));
        let w = worker(Some("cli = \"claude\"\n"), &wide);
        assert_eq!(w.level, Some(AgentLevel::L1));
        let w = worker(
            Some("cli = \"claude\"\nmodel = \"claude-opus-5-6\"\neffort = \"high\"\n"),
            &wide,
        );
        assert_eq!(
            (w.level, w.model.as_deref(), w.effort),
            (None, Some("claude-opus-5-6"), WorkerEffort::High)
        );
    }

    #[test]
    fn repo_pattern_and_default_rule_validation() {
        // 正規化とマッチ
        let wild = RepoPattern::parse("Example-User/*").unwrap();
        assert_eq!(wild.scope(), RuleScope::OwnerWildcard);
        assert_eq!(wild.to_string(), "example-user/*");
        assert!(wild.matches(&RepoKey::parse("example-user/app-a").unwrap()));
        assert!(!wild.matches(&RepoKey::parse("other-user/app-a").unwrap()));
        assert!(!wild.matches(&RepoKey::parse("git.example.com/example-user/app-a").unwrap()));

        let host_wild = RepoPattern::parse("Git.Example.Com/Example-Org/*").unwrap();
        assert_eq!(host_wild.to_string(), "git.example.com/example-org/*");
        assert!(host_wild.matches(&RepoKey::parse("git.example.com/example-org/svc").unwrap()));

        let exact = RepoPattern::parse("Example-Org/Managed-App").unwrap();
        assert_eq!(exact.scope(), RuleScope::ExactRepo);
        assert_eq!(exact.to_string(), "example-org/managed-app");
        assert!(exact.matches(&RepoKey::parse("github.com/example-org/managed-app").unwrap()));

        // 不正パターンはすべて拒否
        for bad_pat in [
            "",
            "*",
            "*/*",
            "*/*/*",
            "github.com/*/*",
            "*/managed-app",
            "example-user/app-*",
            "example-user/*-app",
            "host/example-user/*",
            "example-user/",
        ] {
            assert!(RepoPattern::parse(bad_pat).is_err(), "{bad_pat:?}");
        }

        // 広域ルールで許可される全項目
        let ok_wide = r#"
schema = 1
[[defaults]]
name = "own-repos"
match = ["example-user/*"]
exclude = ["example-user/legacy"]
visibility = ["private", "internal"]
include_forks = false
[defaults.merge]
mode = "mechanical"
method = "squash"
approval_ttl_seconds = 43200
[defaults.release]
strategy = "ai"
debounce_seconds = 120
max_hold_seconds = 1800
bump_pr_auto_merge = false
skip_main_ci_on_same_tree = false
[defaults.release.worker]
enabled = false
daily_limit = 2
cli = "agy"
model = "gemini-4-neon-high"
effort = "xhigh"
machine = "local"
"#;
        let parsed = UserConfig::parse(ok_wide, "mq.toml").unwrap();
        assert_eq!(parsed.defaults.len(), 1);
        assert_eq!(parsed.defaults[0].scope, RuleScope::OwnerWildcard);
        assert!(!parsed.defaults[0].include_forks);

        // 完全一致ルールで追加許可される項目 (機械 release・advisory_checks・allow_no_checks)
        let ok_exact = r#"
schema = 1
[[defaults]]
match = ["example-org/managed-app"]
[defaults.merge]
mode = "mechanical"
advisory_checks = ["audit / scan"]
allow_no_checks = true
[defaults.release]
strategy = "bump-pr"
bump_pr_patterns = ["VERSION", "CHANGELOG.md"]
tag_prefix = "v"
workflow = "release.yml"
workflow_ref = "main"
bot_pr_authors = ["release-please[bot]"]
bot_pr_labels = ["autorelease: pending"]
release_workflow = "release.yml"
"#;
        let parsed_exact = UserConfig::parse(ok_exact, "mq.toml").unwrap();
        assert_eq!(parsed_exact.defaults[0].scope, RuleScope::ExactRepo);
        assert!(
            parsed_exact.defaults[0].include_forks,
            "完全一致の include_forks 既定は true"
        );

        // パースエラー (fail-closed) になる不正ルール群
        for (bad, want) in [
            ("schema = 1\ndefaults = 1\n", "[[defaults]] の表の配列"),
            ("schema = 1\n[[defaults]]\n", "match がありません"),
            (
                "schema = 1\n[[defaults]]\nmatch = []\n",
                "1 つ以上のパターン",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"*/*\"]\n",
                "repo パターン",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"*\"]\n",
                "repo パターン",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/app-*\"]\n",
                "repo パターン",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\", \"example-user/app\"]\n",
                "混在できません",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\nvisibility = []\n",
                "1 つ以上の公開範囲",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\nvisibility = [\"secret\"]\n",
                "public・private・internal",
            ),
            (
                "schema = 1\n[[defaults]]\nname = \"   \"\nmatch = [\"example-user/*\"]\n",
                "name",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\nunknown = 1\n",
                "知らないキー unknown",
            ),
            // 広域での安全上限違反
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.merge]\nallow_no_checks = true\n",
                "merge.allow_no_checks",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.merge]\nadvisory_checks = [\"lint\"]\n",
                "merge.advisory_checks",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.release]\nstrategy = \"tag\"\n",
                "none か ai だけ",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.release]\nstrategy = \"bump-pr\"\n",
                "none か ai だけ",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.release]\nbump_pr_patterns = [\"VERSION\"]\n",
                "release.bump_pr_patterns",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.release]\ntag_prefix = \"v\"\n",
                "release.tag_prefix",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.release]\nworkflow = \"rel.yml\"\n",
                "release.workflow",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.release]\nrelease_workflow = \"rel.yml\"\n",
                "release.release_workflow",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.release.worker]\nenabled = true\n",
                "release.worker.enabled = true",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.mirror]\nenabled = false\n",
                "mirror を設定できません",
            ),
            // 完全一致でも worker.enabled = true と mirror.* は禁止
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-org/managed-app\"]\n[defaults.release.worker]\nenabled = true\n",
                "release.worker.enabled = true",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-org/managed-app\"]\n[defaults.mirror]\nenabled = true\n",
                "mirror を設定できません",
            ),
            (
                "schema = 1\n[[defaults]]\nmatch = [\"example-org/managed-app\"]\n[defaults.mirror]\n",
                "mirror を設定できません",
            ),
        ] {
            let err = UserConfig::parse(bad, "mq.toml").unwrap_err();
            assert!(err.message().contains(want), "{bad:?} => {err}");
        }
    }

    #[test]
    fn three_stage_resolution_precedence_filters_and_submit_ttl() {
        // 記述順をわざと「完全一致 → 広域 1 → 広域 2」にして、広域 1 → 広域 2 → 完全一致の順に解決されることを確かめる
        let cfg_toml = r#"
schema = 1

[[defaults]]
name = "exact-managed"
match = ["example-user/managed-app"]
[defaults.merge]
advisory_checks = ["audit / scan"]
approval_ttl_seconds = 50000
[defaults.release]
strategy = "tag"

[[defaults]]
name = "wide-base"
match = ["example-user/*"]
exclude = ["example-user/excluded-app"]
visibility = ["private"]
[defaults.merge]
mode = "shadow"
method = "squash"
approval_ttl_seconds = 30000
[defaults.release.worker]
backend = "orca"
model = "default"

[[defaults]]
name = "wide-override"
match = ["example-user/*"]
exclude = ["example-user/excluded-app"]
visibility = ["private", "public"]
[defaults.merge]
mode = "mechanical"

[release]
debounce_seconds = 120

[repos."example-user/managed-app".merge]
approval_ttl_seconds = 18000
"#;
        let u = UserConfig::parse(cfg_toml, "mq.toml").unwrap();
        let managed = RepoKey::parse("example-user/managed-app").unwrap();
        let normal = RepoKey::parse("example-user/other-app").unwrap();
        let excluded = RepoKey::parse("example-user/excluded-app").unwrap();

        let priv_non_fork = RepoMeta {
            visibility: Some(RepoVisibility::Private),
            is_fork: Some(false),
        };

        // 1. managed-app (Absent, private, non-fork):
        //    wide-base (method=squash) -> wide-override (mode=mechanical) -> exact-managed (strategy=tag, advisory_checks, ttl=50000)
        //    -> Stage 2 (debounce=120) -> Stage 3 (ttl=18000)
        let r = u
            .resolve(&managed, &RepoConfigSource::Absent, &priv_non_fork)
            .unwrap();
        assert_eq!(r.base_kind, BaseKind::GlobalDefaults);
        assert_eq!(r.applied_defaults.len(), 3);
        assert!(r.applied_defaults[0].contains("wide-base"));
        assert!(r.applied_defaults[1].contains("wide-override"));
        assert!(r.applied_defaults[2].contains("exact-managed"));
        assert_eq!(r.config.merge.mode, MergeMode::Mechanical);
        assert_eq!(
            r.config.merge.method,
            Some(MergeMethod::Squash),
            "完全一致ルールで省略した method は広域ルールの値を引き継ぐ"
        );
        assert_eq!(r.config.merge.advisory_checks, ["audit / scan"]);
        assert_eq!(r.config.release.strategy, ReleaseStrategy::Tag);
        assert_eq!(r.config.release.worker.backend, WorkerBackend::Orca);
        assert!(r.origins["release.worker.backend"].contains("wide-base"));
        assert_eq!(
            r.config.release.worker.model.as_deref(),
            Some(WORKER_MODEL_DEFAULT)
        );
        assert!(r.origins["release.worker.model"].contains("wide-base"));
        assert!(
            r.origin_summary()
                .contains("release.worker.model ← [[defaults]] #2 \"wide-base\"")
        );
        assert_eq!(r.config.release.debounce_seconds, 120);
        assert_eq!(r.config.merge.approval_ttl_seconds, 18_000);
        assert_eq!(r.tightened.len(), 2, "{:?}", r.tightened);
        assert!(
            r.origins["merge.approval_ttl_seconds"].contains("手元のこの repo の設定 (厳格化)")
        );

        // 2. .pjp/mq.toml が存在する場合は、省略キーを含め [[defaults]] は一切適用しない
        let present = u
            .resolve(
                &managed,
                &RepoConfigSource::Present("schema = 1\n".to_owned()),
                &priv_non_fork,
            )
            .unwrap();
        assert_eq!(present.base_kind, BaseKind::RepoFile);
        assert!(present.applied_defaults.is_empty());
        assert_eq!(present.skipped_defaults.len(), 3);
        assert_eq!(present.config.merge.mode, MergeMode::Delegate);
        assert_eq!(present.config.merge.method, None);
        assert_eq!(present.config.release.strategy, ReleaseStrategy::Ai);
        assert_eq!(present.config.merge.approval_ttl_seconds, 18_000);

        // 3. 空の .pjp/mq.toml と InvalidObject は fail-closed エラー ([[defaults]] にフォールバックしない)
        assert!(
            u.resolve(
                &managed,
                &RepoConfigSource::Present(String::new()),
                &priv_non_fork
            )
            .unwrap_err()
            .message()
            .contains("schema = 1")
        );
        assert!(
            u.resolve(&managed, &RepoConfigSource::InvalidObject, &priv_non_fork)
                .unwrap_err()
                .message()
                .contains("Blob")
        );

        // 4. exclude 対象は両方の広域ルールから除外される
        let ex = u
            .resolve(&excluded, &RepoConfigSource::Absent, &priv_non_fork)
            .unwrap();
        assert_eq!(ex.base_kind, BaseKind::BuiltinDefault);
        assert_eq!(ex.config.merge.mode, MergeMode::Delegate);
        assert_eq!(ex.skipped_defaults.len(), 2);

        // 5. visibility フィルタ: public なら wide-base (private のみ) は外れ、wide-override (private+public) のみ当たる。
        //    visibility が None (観測不能) なら visibility 指定ありルールは両方 fail-closed で不一致になる
        let pub_non_fork = RepoMeta {
            visibility: Some(RepoVisibility::Public),
            is_fork: Some(false),
        };
        let pub_res = u
            .resolve(&normal, &RepoConfigSource::Absent, &pub_non_fork)
            .unwrap();
        assert_eq!(pub_res.applied_defaults.len(), 1);
        assert!(pub_res.applied_defaults[0].contains("wide-override"));
        assert_eq!(pub_res.config.merge.mode, MergeMode::Mechanical);
        assert_eq!(pub_res.config.merge.method, None);

        let unknown_vis = RepoMeta {
            visibility: None,
            is_fork: Some(false),
        };
        let unk_res = u
            .resolve(&normal, &RepoConfigSource::Absent, &unknown_vis)
            .unwrap();
        assert_eq!(unk_res.base_kind, BaseKind::BuiltinDefault);
        assert_eq!(unk_res.skipped_defaults.len(), 2);

        // 6. include_forks: 広域の既定 false では fork (Some(true)) と観測不能 (None) を除外し、
        //    完全一致の既定 true では fork でも適用される
        for fork_meta in [
            RepoMeta {
                visibility: Some(RepoVisibility::Private),
                is_fork: Some(true),
            },
            RepoMeta {
                visibility: Some(RepoVisibility::Private),
                is_fork: None,
            },
        ] {
            let fork_normal = u
                .resolve(&normal, &RepoConfigSource::Absent, &fork_meta)
                .unwrap();
            assert_eq!(fork_normal.base_kind, BaseKind::BuiltinDefault);
            assert_eq!(fork_normal.config.merge.mode, MergeMode::Delegate);

            let fork_managed = u
                .resolve(&managed, &RepoConfigSource::Absent, &fork_meta)
                .unwrap();
            assert_eq!(fork_managed.applied_defaults.len(), 1);
            assert!(fork_managed.applied_defaults[0].contains("exact-managed"));
            assert_eq!(fork_managed.config.release.strategy, ReleaseStrategy::Tag);
        }

        // 7. submit_default_ttl: 組み込み既定と静的一致する [[defaults]] の最大値から厳格化層の min を取る
        //    - normal: max(21600, 30000) = 30000
        //    - managed: min(max(21600, 30000, 50000), 18000) = 18000
        //    - excluded: exclude 済みなので組み込み既定 21600
        assert_eq!(u.submit_default_ttl(&normal), 30_000);
        assert_eq!(u.submit_default_ttl(&managed), 18_000);
        assert_eq!(u.submit_default_ttl(&excluded), 21_600);
    }

    #[test]
    fn allowed_pr_authors_validation_defaults_and_tightening() {
        let repo = RepoKey::parse("example-user/demo-app").unwrap();
        let meta = RepoMeta {
            visibility: Some(RepoVisibility::Public),
            is_fork: Some(false),
        };

        // 既定は None (無制限)
        let def = repo_config(None).unwrap();
        assert_eq!(def.merge.allowed_pr_authors, None);
        assert_eq!(def.release.allowed_pr_authors, None);
        assert!(def.merge.is_pr_author_allowed(None));
        assert!(def.merge.is_pr_author_allowed(Some("anyone")));

        // 正規化 (ASCII 小文字化・重複排除・[bot] 付き・_ 許可)
        let parsed = repo_config(Some(
            r#"
schema = 1
[merge]
allowed_pr_authors = ["Example-User", "example-user", "example_emu", "Release-Please[BOT]"]
[release]
allowed_pr_authors = []
"#,
        ))
        .unwrap();
        assert_eq!(
            parsed.merge.allowed_pr_authors,
            Some(vec![
                "example-user".to_owned(),
                "example_emu".to_owned(),
                "release-please[bot]".to_owned(),
            ])
        );
        assert!(parsed.merge.is_pr_author_allowed(Some("EXAMPLE-USER")));
        assert!(
            parsed
                .merge
                .is_pr_author_allowed(Some("release-please[bot]"))
        );
        assert!(!parsed.merge.is_pr_author_allowed(Some("other-user")));
        assert!(!parsed.merge.is_pr_author_allowed(None));
        // 空配列 [] は Some([]) = 全員拒否 (fail-closed)
        assert_eq!(parsed.release.allowed_pr_authors, Some(Vec::new()));
        assert!(!parsed.release.is_pr_author_allowed(Some("example-user")));
        assert!(!parsed.release.is_pr_author_allowed(None));

        // 不正値はパースエラー (fail-closed)
        for bad in [
            "schema = 1\n[merge]\nallowed_pr_authors = [\"\"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = [\" \"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = [\"alice bob\"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = [\"alice\\n\"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = [\"[bot]\"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = [\"-alice\"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = [\"alice-\"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = [\"alice/bob\"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = [\"alice*\"]\n",
            "schema = 1\n[merge]\nallowed_pr_authors = \"alice\"\n",
            "schema = 1\n[release]\nallowed_pr_authors = [\"bad user\"]\n",
        ] {
            assert!(repo_config(Some(bad)).is_err(), "{bad:?}");
        }

        // [[defaults]] の広域・完全一致の両方で指定可能
        let u_defaults = UserConfig::parse(
            r#"
schema = 1
[[defaults]]
name = "wide"
match = ["example-user/*"]
[defaults.merge]
allowed_pr_authors = ["example-user", "example-bot[bot]"]
[defaults.release]
allowed_pr_authors = ["example-user", "release-please[bot]"]

[[defaults]]
name = "exact"
match = ["example-user/demo-app"]
[defaults.release]
allowed_pr_authors = ["example-user"]
"#,
            "mq.toml",
        )
        .unwrap();
        let res = u_defaults
            .resolve(&repo, &RepoConfigSource::Absent, &meta)
            .unwrap();
        assert_eq!(
            res.config.merge.allowed_pr_authors,
            Some(vec![
                "example-user".to_owned(),
                "example-bot[bot]".to_owned()
            ])
        );
        assert_eq!(
            res.config.release.allowed_pr_authors,
            Some(vec!["example-user".to_owned()])
        );
        assert!(res.origins["merge.allowed_pr_authors"].contains("wide"));
        assert!(res.origins["release.allowed_pr_authors"].contains("exact"));

        // Stage 2: 土台 None (無制限) に手元トップレベルで制限を強制できる
        let u_cap = UserConfig::parse(
            r#"
schema = 1
[merge]
allowed_pr_authors = ["example-user"]
[release]
allowed_pr_authors = ["example-user", "release-please[bot]"]
"#,
            "mq.toml",
        )
        .unwrap();
        let cap_res = u_cap
            .resolve(
                &repo,
                &RepoConfigSource::Present(
                    "schema = 1\n[merge]\nmode = \"mechanical\"\n".to_owned(),
                ),
                &meta,
            )
            .unwrap();
        assert_eq!(
            cap_res.config.merge.allowed_pr_authors,
            Some(vec!["example-user".to_owned()])
        );
        assert_eq!(
            cap_res.config.release.allowed_pr_authors,
            Some(vec![
                "example-user".to_owned(),
                "release-please[bot]".to_owned(),
            ])
        );
        assert_eq!(cap_res.tightened.len(), 2, "{:?}", cap_res.tightened);
        assert!(
            cap_res.unused_notes.is_empty(),
            "{:?}",
            cap_res.unused_notes
        );

        // Stage 2 / Stage 3 の積集合・追加無視・空積集合 (全員拒否)
        let u_inter = UserConfig::parse(
            r#"
schema = 1
[merge]
allowed_pr_authors = ["bob", "charlie"]
[release]
allowed_pr_authors = ["outsider"]
[repos."example-user/demo-app".merge]
allowed_pr_authors = ["bob"]
"#,
            "mq.toml",
        )
        .unwrap();
        let repo_with_lists = r#"
schema = 1
[merge]
allowed_pr_authors = ["alice", "bob"]
[release]
allowed_pr_authors = ["alice"]
"#;
        let inter_res = u_inter
            .resolve(
                &repo,
                &RepoConfigSource::Present(repo_with_lists.to_owned()),
                &meta,
            )
            .unwrap();
        assert_eq!(
            inter_res.config.merge.allowed_pr_authors,
            Some(vec!["bob".to_owned()])
        );
        assert_eq!(
            inter_res.config.release.allowed_pr_authors,
            Some(Vec::new()),
            "積集合が空のとき None (無制限) に戻らず Some([]) (全員拒否) を維持する"
        );
        assert!(!inter_res.config.release.is_pr_author_allowed(Some("alice")));
        assert!(
            !inter_res
                .config
                .release
                .is_pr_author_allowed(Some("outsider"))
        );
        assert_eq!(
            inter_res.unused_notes.len(),
            2,
            "{:?}",
            inter_res.unused_notes
        );

        // 土台が Some([]) のとき手元から追加して緩められない
        let deny_res = u_cap
            .resolve(
                &repo,
                &RepoConfigSource::Present(
                    "schema = 1\n[merge]\nallowed_pr_authors = []\n".to_owned(),
                ),
                &meta,
            )
            .unwrap();
        assert_eq!(deny_res.config.merge.allowed_pr_authors, Some(Vec::new()));
        assert_eq!(
            deny_res.unused_notes.len(),
            1,
            "{:?}",
            deny_res.unused_notes
        );

        // bot_pr_labels の積集合が空になったら bot_pr_labels_denied = true (緩和しない)
        let u_bot_deny = UserConfig::parse(
            "schema = 1\n[release]\nbot_pr_labels = [\"other-label\"]\n",
            "mq.toml",
        )
        .unwrap();
        let (got_bot, bot_notes) = u_bot_deny.apply(&repo, MqConfig::default());
        assert!(got_bot.release.bot_pr_labels.is_empty());
        assert!(got_bot.release.bot_pr_labels_denied);
        assert_eq!(bot_notes.len(), 1, "{bot_notes:?}");
    }

    #[test]
    fn up_to_date_config_defaults_validation_defaults_rules_and_tightening() {
        let repo = RepoKey::parse("example-user/demo-app").unwrap();
        let meta = RepoMeta {
            visibility: Some(RepoVisibility::Public),
            is_fork: Some(false),
        };

        // 1. 組み込み既定値が ON (true / true / 3)
        let def = repo_config(None).unwrap();
        assert!(def.merge.require_up_to_date);
        assert!(def.merge.auto_update_branch);
        assert_eq!(def.merge.max_update_branch_attempts, 3);

        // 2. 個別 repo の .pjp/mq.toml で外せる・上限を変えられる
        let opt_out = repo_config(Some(
            "schema = 1\n[merge]\nrequire_up_to_date = false\nauto_update_branch = false\nmax_update_branch_attempts = 5\n",
        ))
        .unwrap();
        assert!(!opt_out.merge.require_up_to_date);
        assert!(!opt_out.merge.auto_update_branch);
        assert_eq!(opt_out.merge.max_update_branch_attempts, 5);

        // 3. 範囲・型検証エラー
        for bad in [
            "schema = 1\n[merge]\nrequire_up_to_date = \"yes\"\n",
            "schema = 1\n[merge]\nauto_update_branch = 1\n",
            "schema = 1\n[merge]\nmax_update_branch_attempts = 0\n",
            "schema = 1\n[merge]\nmax_update_branch_attempts = 21\n",
            "schema = 1\n[merge]\nmax_update_branch_attempts = -1\n",
            "schema = 1\n[merge]\nmax_update_branch_attempts = \"3\"\n",
        ] {
            assert!(repo_config(Some(bad)).is_err(), "拒否するべき: {bad}");
        }

        // 4. [[defaults]] 広域ルールでは require_up_to_date = false を禁止、完全一致ルールでは許可
        let wide_bad = UserConfig::parse(
            "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n[defaults.merge]\nrequire_up_to_date = false\n",
            "mq.toml",
        );
        assert!(
            wide_bad
                .unwrap_err()
                .message()
                .contains("merge.require_up_to_date = false")
        );

        let wide_ok = UserConfig::parse(
            "schema = 1\n[[defaults]]\nname = \"wide\"\nmatch = [\"example-user/*\"]\n[defaults.merge]\nrequire_up_to_date = true\nauto_update_branch = false\nmax_update_branch_attempts = 2\n",
            "mq.toml",
        )
        .unwrap();
        let rw = wide_ok
            .resolve(&repo, &RepoConfigSource::Absent, &meta)
            .unwrap();
        assert!(rw.config.merge.require_up_to_date);
        assert!(!rw.config.merge.auto_update_branch);
        assert_eq!(rw.config.merge.max_update_branch_attempts, 2);
        assert!(rw.origin_summary().contains("merge.require_up_to_date ←"));
        assert!(rw.origin_summary().contains("merge.auto_update_branch ←"));
        assert!(
            rw.origin_summary()
                .contains("merge.max_update_branch_attempts ←")
        );

        let exact_ok = UserConfig::parse(
            "schema = 1\n[[defaults]]\nname = \"exact\"\nmatch = [\"example-user/demo-app\"]\n[defaults.merge]\nrequire_up_to_date = false\n",
            "mq.toml",
        )
        .unwrap();
        let re = exact_ok
            .resolve(&repo, &RepoConfigSource::Absent, &meta)
            .unwrap();
        assert!(!re.config.merge.require_up_to_date);

        // 5. 手元全体キャップ・repo 別キャップは厳しくする方向のみ効く
        let tight = UserConfig::parse(
            r#"
schema = 1
[merge]
require_up_to_date = true
auto_update_branch = false
max_update_branch_attempts = 4
[repos."example-user/demo-app".merge]
max_update_branch_attempts = 2
"#,
            "mq.toml",
        )
        .unwrap();
        let res_tight = tight
            .resolve(
                &repo,
                &RepoConfigSource::Present(
                    "schema = 1\n[merge]\nrequire_up_to_date = false\nauto_update_branch = true\nmax_update_branch_attempts = 5\n"
                        .to_owned(),
                ),
                &meta,
            )
            .unwrap();
        assert!(res_tight.config.merge.require_up_to_date);
        assert!(!res_tight.config.merge.auto_update_branch);
        assert_eq!(res_tight.config.merge.max_update_branch_attempts, 2);
        assert!(
            res_tight
                .tightened
                .iter()
                .any(|t| t.contains("merge.require_up_to_date (false → true)"))
        );
        assert!(
            res_tight
                .tightened
                .iter()
                .any(|t| t.contains("merge.auto_update_branch (true → false)"))
        );
        assert!(
            res_tight
                .tightened
                .iter()
                .any(|t| t.contains("merge.max_update_branch_attempts (4 → 2)"))
        );

        // 緩める方向は無視して unused_notes に残す
        let loose = UserConfig::parse(
            r#"
schema = 1
[merge]
require_up_to_date = false
auto_update_branch = true
max_update_branch_attempts = 10
"#,
            "mq.toml",
        )
        .unwrap();
        let res_loose = loose
            .resolve(
                &repo,
                &RepoConfigSource::Present(
                    "schema = 1\n[merge]\nrequire_up_to_date = true\nauto_update_branch = false\nmax_update_branch_attempts = 2\n"
                        .to_owned(),
                ),
                &meta,
            )
            .unwrap();
        assert!(res_loose.config.merge.require_up_to_date);
        assert!(!res_loose.config.merge.auto_update_branch);
        assert_eq!(res_loose.config.merge.max_update_branch_attempts, 2);
        assert!(
            res_loose
                .unused_notes
                .iter()
                .any(|n| n.contains("merge.require_up_to_date = false"))
        );
        assert!(
            res_loose
                .unused_notes
                .iter()
                .any(|n| n.contains("merge.auto_update_branch = true"))
        );
        assert!(
            res_loose
                .unused_notes
                .iter()
                .any(|n| n.contains("merge.max_update_branch_attempts"))
        );

        // 6. BranchUpdateRecord の JSON 往復と不正データ拒否
        let h0 = "a".repeat(40);
        let h1 = "b".repeat(40);
        let m1 = "c".repeat(40);
        let rec = BranchUpdateRecord {
            pr: 42,
            approved_head: h0.clone(),
            accepted_head: h1.clone(),
            head_chain: vec![h0.clone(), h1.clone()],
            attempts: 1,
            last_updated_at: at(10),
            pending_from_head: None,
            new_head_seen_at: Some(at(20)),
            target_base_oid: Some(m1),
        };
        assert_eq!(BranchUpdateRecord::from_json(&rec.to_json()), Some(rec));
        let bad_chain = json!({
            "pr": 42,
            "approved_head": h0,
            "accepted_head": h1,
            "head_chain": [h1],
            "attempts": 1,
            "last_updated_at": iso(at(10)),
        });
        assert_eq!(BranchUpdateRecord::from_json(&bad_chain), None);
    }
}
