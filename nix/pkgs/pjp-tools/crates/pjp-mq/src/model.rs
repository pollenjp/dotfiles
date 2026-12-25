//! 中央調停の値: repo の名前・依頼 (intent)・占有札・遮断器・見せる写し (view)・設定。手元のファイルの形 (JSON・TOML) もここで決める。
//!
//! 知らせの形 ([`OutboxEvent`]・[`CallerInfo`]) は、hook (`pjp mark hook prompt`) も読むので pjp-hc-child の
//! [`pjp_hc_child::mqbox`] にある。

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use pjp_core::time::{Timestamp, parse_time};
use pjp_core::{Error, Result};
use serde_json::{Value, json};

pub use pjp_hc_child::mqbox::{
    CallerInfo, EventKind, OutboxEvent, SCHEMA, check_schema, iso, str_list,
};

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

/// repo の名前 (`host/owner/repo`)。GitHub は大文字小文字を区別しないので、小文字にそろえて持つ。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepoKey {
    host: String,
    owner: String,
    name: String,
}

impl RepoKey {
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
        let part = |s: &str| {
            let ok = !s.is_empty()
                && s.len() <= 100
                && s != "."
                && s != ".."
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
            ok.then(|| s.to_ascii_lowercase())
        };
        let host_ok = host.contains('.')
            && !host.starts_with('.')
            && !host.ends_with('.')
            && !host.contains("..")
            && !host.contains('_');
        match (part(host).filter(|_| host_ok), part(owner), part(name)) {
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

/// 占有札 (`lease.json`。repo に 1 枚)。期限が過ぎれば無いのと同じ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    /// 持ち主 ([`CallerInfo::key`] か、人が決めた名前)。
    pub owner: String,
    pub purpose: LeasePurpose,
    pub acquired_at: Timestamp,
    pub expires_at: Timestamp,
    pub reason: String,
    /// 番として渡した札なら、番に当たる依頼の id。会話が自分で取った札なら空。
    pub intent_ids: Vec<String>,
}

impl Lease {
    pub fn to_json(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "owner": self.owner,
            "purpose": self.purpose.name(),
            "acquired_at": iso(self.acquired_at),
            "expires_at": iso(self.expires_at),
            "reason": self.reason,
            "intent_ids": self.intent_ids,
        })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            owner: v["owner"].as_str()?.to_owned(),
            purpose: LeasePurpose::from_name(v["purpose"].as_str()?)?,
            acquired_at: parse_time(v["acquired_at"].as_str()?).ok()?,
            expires_at: parse_time(v["expires_at"].as_str()?).ok()?,
            reason: v["reason"].as_str().unwrap_or_default().to_owned(),
            intent_ids: str_list(&v["intent_ids"]),
        })
    }

    pub fn alive(&self, now: Timestamp) -> bool {
        self.expires_at > now
    }

    /// 番として渡した札か。
    pub fn is_turn(&self) -> bool {
        !self.intent_ids.is_empty()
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

/// 止める印と遮断器 (`circuit.json`)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CircuitState {
    pub paused: bool,
    pub pause_reason: Option<String>,
    pub merge_breaker: Breaker,
    pub release_breaker: Breaker,
}

impl CircuitState {
    pub fn to_json(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "paused": self.paused,
            "pause_reason": self.pause_reason,
            "merge_breaker": self.merge_breaker.to_json(),
            "release_breaker": self.release_breaker.to_json(),
        })
    }

    pub fn from_json(v: &Value) -> Self {
        Self {
            paused: v["paused"].as_bool().unwrap_or(false),
            pause_reason: v["pause_reason"].as_str().map(ToOwned::to_owned),
            merge_breaker: Breaker::from_json(&v["merge_breaker"]),
            release_breaker: Breaker::from_json(&v["release_breaker"]),
        }
    }

    pub fn breaker(&mut self, which: LeasePurpose) -> &mut Breaker {
        match which {
            LeasePurpose::Merge => &mut self.merge_breaker,
            LeasePurpose::Release => &mut self.release_breaker,
        }
    }
}

/// 待っている merge 1 件の見せ方。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeView {
    pub pr: u64,
    pub url: Option<String>,
    pub head: String,
    /// 今どうなっているか (1 行)。
    pub state: String,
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
    pub pending_merges: Vec<MergeView>,
    pub pending_releases: Vec<ReleaseView>,
    /// 次の 1 手を始めないわけ (始めたなら None)。
    pub waiting_reason: Option<String>,
    /// 時刻だけで判断が変わる、次の時点 (続く依頼を待つ終わり・承認や札の期限)。GitHub の今は、これによらず見直す。
    pub next_eval_at: Option<Timestamp>,
}

impl View {
    pub fn to_json(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "updated_at": iso(self.updated_at),
            "repo": self.repo,
            "paused": self.paused,
            "lease": self.lease.as_ref().map(Lease::to_json),
            "pending_merges": self.pending_merges.iter().map(|m| json!({
                "pr": m.pr,
                "url": m.url,
                "head": m.head,
                "state": m.state,
                "approved_at": iso(m.approved_at),
                "expires_at": iso(m.expires_at),
                "intent_ids": m.intent_ids,
                "callers": m.callers,
            })).collect::<Vec<_>>(),
            "pending_releases": self.pending_releases.iter().map(|r| json!({
                "intent_id": r.intent_id,
                "mode": r.mode.name(),
                "requires": r.requires,
                "state": r.state,
                "approved_at": iso(r.approved_at),
                "expires_at": iso(r.expires_at),
                "caller": r.caller,
            })).collect::<Vec<_>>(),
            "waiting_reason": self.waiting_reason,
            "next_eval_at": self.next_eval_at.map(iso),
        })
    }
}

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

/// release を誰がどう出すか。Step 1 では、`none` のほかはどれも会話に番を渡す (`ai` と同じ)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseStrategy {
    /// release しない repo。
    None,
    /// 代表の会話に番を渡す (既定)。
    Ai,
    Tag,
    BumpPr,
    ReleasePrBot,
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
    /// 版上げ PR とみなすファイルのパス (`*` は `/` を含まない並び、`**` は含む並び)。
    pub bump_pr_patterns: Vec<String>,
}

/// repo の設定 (`.pjp/mq.toml` に、手元の `~/.config/pjp/mq.toml` を重ねたもの)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqConfig {
    pub merge: MergeConfig,
    pub release: ReleaseConfig,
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
            },
            release: ReleaseConfig {
                strategy: ReleaseStrategy::Ai,
                debounce_seconds: 60,
                max_hold_seconds: 900,
                bump_pr_auto_merge: true,
                bump_pr_patterns: vec!["VERSION".to_owned()],
            },
        }
    }
}

/// `[merge]` に書けるキー。
const MERGE_KEYS: [&str; 5] = [
    "mode",
    "method",
    "advisory_checks",
    "allow_no_checks",
    "approval_ttl_seconds",
];
/// `[release]` に書けるキー。
const RELEASE_KEYS: [&str; 5] = [
    "strategy",
    "debounce_seconds",
    "max_hold_seconds",
    "bump_pr_auto_merge",
    "bump_pr_patterns",
];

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
    strategy: Option<ReleaseStrategy>,
    debounce_seconds: Option<i64>,
    max_hold_seconds: Option<i64>,
    bump_pr_auto_merge: Option<bool>,
    bump_pr_patterns: Option<Vec<String>>,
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

/// repo の `.pjp/mq.toml` の中身 (無ければ None) を、既定の値に重ねる。
pub fn repo_config(content: Option<&str>) -> Result<MqConfig> {
    let mut c = MqConfig::default();
    let Some(content) = content else {
        return Ok(c);
    };
    let t = read_toml(content, REPO_CONFIG)?;
    only_keys(&t, REPO_CONFIG, &["schema", "merge", "release"])?;
    let l = Layer::read(&t, REPO_CONFIG)?;
    macro_rules! take {
        ($($from:ident => $to:expr),* $(,)?) => { $( if let Some(v) = l.$from { $to = v; } )* };
    }
    c.merge.method = l.method;
    take!(
        mode => c.merge.mode,
        advisory_checks => c.merge.advisory_checks,
        allow_no_checks => c.merge.allow_no_checks,
        approval_ttl_seconds => c.merge.approval_ttl_seconds,
        strategy => c.release.strategy,
        debounce_seconds => c.release.debounce_seconds,
        max_hold_seconds => c.release.max_hold_seconds,
        bump_pr_auto_merge => c.release.bump_pr_auto_merge,
        bump_pr_patterns => c.release.bump_pr_patterns,
    );
    Ok(c)
}

/// 手元の設定 (`~/.config/pjp/mq.toml`)。全体の既定と `[repos."<host/owner/repo>"]` を、repo の設定より**厳しくする方にだけ**重ねる。
/// 緩める値は使わず、わけを返す ([`UserConfig::apply`])。repo の決まりを緩めるのは、その repo の `.pjp/mq.toml` を変える PR で行う。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserConfig {
    all: Layer,
    repos: BTreeMap<RepoKey, Layer>,
    /// 常駐が、することが無くなってから終わるまでの秒 (`[worker]` の `idle_seconds`)。
    pub idle_seconds: Option<i64>,
}

/// 手元の設定のファイルの名前 (`<XDG_CONFIG_HOME>/pjp/` の下)。
pub const USER_CONFIG: &str = "mq.toml";

impl UserConfig {
    pub fn parse(content: &str, at: &str) -> Result<Self> {
        let t = read_toml(content, at)?;
        only_keys(&t, at, &["schema", "merge", "release", "repos", "worker"])?;
        let mut out = Self {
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
            only_keys(r, &at, &["merge", "release"])?;
            if out.repos.insert(key, Layer::read(r, &at)?).is_some() {
                return Err(Error::config(format!("{at} が 2 つあります")));
            }
        }
        Ok(out)
    }

    /// `base` (repo の設定) を、この repo の分だけ厳しくする。返りは使う設定と、緩める方なので使わなかった値のわけ。
    pub fn apply(&self, repo: &RepoKey, base: MqConfig) -> (MqConfig, Vec<String>) {
        let (mut c, mut notes) = (base, Vec::new());
        tighten(&mut c, &self.all, "手元の全体の設定", &mut notes);
        if let Some(l) = self.repos.get(repo) {
            tighten(&mut c, l, "手元のこの repo の設定", &mut notes);
        }
        (c, notes)
    }
}

/// `l` の値のうち、`c` より厳しいものだけを使う。
fn tighten(c: &mut MqConfig, l: &Layer, from: &str, notes: &mut Vec<String>) {
    let mut loose = |key: &str, why: &str| {
        notes.push(format!("{from}の {key} は使わない ({why})"));
    };
    match l.mode {
        // 機械にするのは repo が決める
        Some(MergeMode::Mechanical) if c.merge.mode != MergeMode::Mechanical => loose(
            "merge.mode = mechanical",
            "repo の .pjp/mq.toml が mechanical でない",
        ),
        Some(m) => c.merge.mode = m,
        None => {}
    }
    match (l.method, c.merge.method) {
        (Some(m), None) => c.merge.method = Some(m),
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
        c.merge.advisory_checks.retain(|n| list.contains(n));
    }
    match l.allow_no_checks {
        Some(true) if !c.merge.allow_no_checks => loose(
            "merge.allow_no_checks = true",
            "repo は check の無い PR を許していない",
        ),
        Some(false) => c.merge.allow_no_checks = false,
        _ => {}
    }
    if let Some(n) = l.approval_ttl_seconds {
        if n > c.merge.approval_ttl_seconds {
            loose("merge.approval_ttl_seconds", "repo の期限より長い");
        } else {
            c.merge.approval_ttl_seconds = n;
        }
    }
    match l.strategy {
        Some(s) if s == c.release.strategy => {}
        Some(ReleaseStrategy::None) => c.release.strategy = ReleaseStrategy::None,
        Some(ReleaseStrategy::Ai) if c.release.strategy != ReleaseStrategy::None => {
            c.release.strategy = ReleaseStrategy::Ai;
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
            } else {
                *now = n;
            }
        }
    }
    match l.bump_pr_auto_merge {
        Some(true) if !c.release.bump_pr_auto_merge => loose(
            "release.bump_pr_auto_merge = true",
            "repo は版上げ PR の merge を別に聞く",
        ),
        Some(false) => c.release.bump_pr_auto_merge = false,
        _ => {}
    }
    if let Some(list) = &l.bump_pr_patterns {
        // 版上げ PR とみる幅は広げる方だけ (広いほど止まる)
        for p in list {
            if !c.release.bump_pr_patterns.contains(p) {
                c.release.bump_pr_patterns.push(p.clone());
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

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - repo の名前: owner/repo は github.com になり、大文字小文字を区別しない。パスに使えない名前は断る。URL から読める
    //! - 依頼・札・遮断器の形は、書いて読むと元に戻る。SHA の足りない merge の依頼は承認として読まない
    //! - 遮断器は同じ失敗が 2 回続くと開き、違う失敗では数え直し、resume で閉じる
    //! - 設定の見本 (assets/mq.toml) は、書けるキーが全部あり、値は既定と同じ (文書はこの見本を指すだけで、表を写さない)
    //! - 設定: 知らないキー・版の違いは失敗。手元の設定は厳しくする方だけ効き、緩める値はわけを返して使わない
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
        for k in MERGE_KEYS.iter().chain(&RELEASE_KEYS).chain(&["schema"]) {
            assert!(keys.contains(k), "{k}: {keys:?}");
        }
        assert_eq!(keys.len(), MERGE_KEYS.len() + RELEASE_KEYS.len() + 1);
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
}
