//! 構造化意思決定ログ (`log/YYYY-MM-DD.jsonl` の `what = "decision"`) と、
//! repo 単位のエッジトリガ重複抑止状態 (`decision_state.json`)。
//!
//! 既存の `log/YYYY-MM-DD.jsonl` (`schema = 1`) と後方互換を保ったまま、
//! 「なぜ待ったか・なぜ追い越したか・なぜ `update-branch` したか・どのエラーでどの会話へ返して停止したか・いつ破棄したか」
//! を状態・理由が変わったときだけ 1 件追記する。

use std::collections::{BTreeMap, BTreeSet};

use pjp_core::Result;
use pjp_core::time::Timestamp;
use serde_json::{Map, Value, json};

use crate::model::{CallerInfo, EventKind, OutboxEvent, RepoKey, SCHEMA};
use crate::observe::clean;
use crate::store::Store;

/// `decision_state.json` に保持するエッジトリガスロットの上限。
const MAX_DECISION_SLOTS: usize = 256;
/// 監査ログへ書く `reason` の最大文字数。
const MAX_REASON_LEN: usize = 240;
/// 監査ログへ書く `message` (返却メッセージ要旨) の最大文字数。
const MAX_MESSAGE_LEN: usize = 320;

/// 意思決定のフェーズ分類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DecisionPhase {
    Queue,
    UpdateBranch,
    Ci,
    Merge,
    Release,
    Error,
    Discard,
    Control,
}

impl DecisionPhase {
    pub const ALL: [DecisionPhase; 8] = [
        DecisionPhase::Queue,
        DecisionPhase::UpdateBranch,
        DecisionPhase::Ci,
        DecisionPhase::Merge,
        DecisionPhase::Release,
        DecisionPhase::Error,
        DecisionPhase::Discard,
        DecisionPhase::Control,
    ];

    pub fn name(self) -> &'static str {
        match self {
            DecisionPhase::Queue => "queue",
            DecisionPhase::UpdateBranch => "update_branch",
            DecisionPhase::Ci => "ci",
            DecisionPhase::Merge => "merge",
            DecisionPhase::Release => "release",
            DecisionPhase::Error => "error",
            DecisionPhase::Discard => "discard",
            DecisionPhase::Control => "control",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// 1 tick 内でいつエッジトリガログを出力するか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceOrder {
    /// 今回のアクション実行前に出力 (追い越し理由・train 合流・先行 PR の待機理由など)。
    BeforeActions,
    /// 今回のアクション実行後に出力 (`update-branch` 実行後の反映待ち・新 head 検証後の CI 登録猶予待ちなど)。
    AfterActions,
}

/// 構造化意思決定レコード 1 件 (`what = "decision"` の `detail` 本体)。
///
/// シークレットやトークン類は一切含めず、PR 番号・`intent_id`・会話メタデータ・サニタイズ済みの判断理由と要旨だけを持つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionRecord {
    /// 意思決定コード (例: `"overtake"`, `"update_branch_start"`, `"wait_ci"`, `"return_needs_fix"`)。
    pub decision: String,
    pub phase: DecisionPhase,
    /// 単一 PR に関わる判断の対象 PR 番号。
    pub pr: Option<u64>,
    /// 複数 PR に関わる判断の対象 PR 番号一覧 (release batch など)。
    pub prs: Vec<u64>,
    /// 追い越された先行 PR 番号一覧 (`decision == "overtake"`)。
    pub overtaken_prs: Vec<u64>,
    /// 関連する依頼 ID 一覧。
    pub intent_ids: Vec<String>,
    /// 代表会話 (単一会話の操作・依頼)。
    pub caller: Option<CallerInfo>,
    /// 関係する会話一覧 (返却先会話・複数承認者・train 参加会話)。
    pub callers: Vec<CallerInfo>,
    /// 判断理由 (人間が読める 1 行要約)。
    pub reason: String,
    /// 返却メッセージ要旨・補足説明 (異常系で会話へ返した文・操作の詳細など)。
    pub message: Option<String>,
    /// 対応する `OutboxEvent` の種別名 (`"needs-fix"`・`"canceled"` 等)。
    pub event_kind: Option<String>,
    /// 対応する `OutboxEvent` の ID (`event` 監査レコードとの統合キー)。
    pub event_id: Option<String>,
    /// 対応する `IntentRecord` の ID (`submit` 監査レコードとの統合キー)。
    pub intent_id: Option<String>,
    /// 試行回数・SHA・タグ・check 名・method・strategy 等の構造化付加情報。
    pub meta: Map<String, Value>,
}

impl DecisionRecord {
    pub fn new(decision: impl Into<String>, phase: DecisionPhase, reason: impl AsRef<str>) -> Self {
        Self {
            decision: decision.into(),
            phase,
            pr: None,
            prs: Vec::new(),
            overtaken_prs: Vec::new(),
            intent_ids: Vec::new(),
            caller: None,
            callers: Vec::new(),
            reason: clean(reason.as_ref(), MAX_REASON_LEN),
            message: None,
            event_kind: None,
            event_id: None,
            intent_id: None,
            meta: Map::new(),
        }
    }

    pub fn pr(mut self, pr: u64) -> Self {
        self.pr = Some(pr);
        self
    }

    pub fn opt_pr(mut self, pr: Option<u64>) -> Self {
        self.pr = pr;
        self
    }

    pub fn prs(mut self, prs: Vec<u64>) -> Self {
        self.prs = prs;
        self
    }

    pub fn overtaken_prs(mut self, prs: Vec<u64>) -> Self {
        self.overtaken_prs = prs;
        self
    }

    pub fn intent_ids(mut self, ids: Vec<String>) -> Self {
        self.intent_ids = ids;
        self
    }

    pub fn intent_id(mut self, id: impl Into<String>) -> Self {
        self.intent_id = Some(id.into());
        self
    }

    pub fn event_id(mut self, id: impl Into<String>) -> Self {
        self.event_id = Some(id.into());
        self
    }

    pub fn event_kind(mut self, kind: impl Into<String>) -> Self {
        self.event_kind = Some(kind.into());
        self
    }

    pub fn caller(mut self, caller: CallerInfo) -> Self {
        self.caller = Some(caller);
        self
    }

    pub fn opt_caller(mut self, caller: Option<CallerInfo>) -> Self {
        self.caller = caller;
        self
    }

    pub fn callers(mut self, callers: Vec<CallerInfo>) -> Self {
        if callers.len() == 1 && self.caller.is_none() {
            self.caller = callers.first().cloned();
        }
        self.callers = callers;
        self
    }

    pub fn message(mut self, msg: impl AsRef<str>) -> Self {
        let s = clean(msg.as_ref(), MAX_MESSAGE_LEN);
        if !s.is_empty() {
            self.message = Some(s);
        }
        self
    }

    pub fn opt_message(self, msg: Option<&str>) -> Self {
        if let Some(m) = msg {
            return self.message(m);
        }
        self
    }

    pub fn meta_str(mut self, key: &str, val: impl AsRef<str>) -> Self {
        let s = clean(val.as_ref(), MAX_REASON_LEN);
        if !s.is_empty() {
            self.meta.insert(key.to_owned(), Value::String(s));
        }
        self
    }

    pub fn meta_raw(mut self, key: &str, val: Value) -> Self {
        if !val.is_null() {
            self.meta.insert(key.to_owned(), val);
        }
        self
    }

    pub fn meta_u64(mut self, key: &str, val: u64) -> Self {
        self.meta.insert(key.to_owned(), json!(val));
        self
    }

    pub fn meta_bool(mut self, key: &str, val: bool) -> Self {
        self.meta.insert(key.to_owned(), json!(val));
        self
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("decision".to_owned(), json!(self.decision));
        m.insert("phase".to_owned(), json!(self.phase.name()));
        if let Some(pr) = self.pr {
            m.insert("pr".to_owned(), json!(pr));
        }
        if !self.prs.is_empty() {
            m.insert("prs".to_owned(), json!(self.prs));
        }
        if !self.overtaken_prs.is_empty() {
            m.insert("overtaken_prs".to_owned(), json!(self.overtaken_prs));
        }
        if !self.intent_ids.is_empty() {
            m.insert("intent_ids".to_owned(), json!(self.intent_ids));
        }
        if let Some(c) = &self.caller {
            m.insert("caller".to_owned(), c.to_json());
        }
        if !self.callers.is_empty() {
            m.insert(
                "callers".to_owned(),
                Value::Array(self.callers.iter().map(CallerInfo::to_json).collect()),
            );
        }
        m.insert("reason".to_owned(), json!(self.reason));
        if let Some(msg) = &self.message {
            m.insert("message".to_owned(), json!(msg));
        }
        if let Some(ek) = &self.event_kind {
            m.insert("event_kind".to_owned(), json!(ek));
        }
        if let Some(eid) = &self.event_id {
            m.insert("event_id".to_owned(), json!(eid));
        }
        if let Some(iid) = &self.intent_id {
            m.insert("intent_id".to_owned(), json!(iid));
        }
        for (k, v) in &self.meta {
            m.entry(k.clone()).or_insert_with(|| v.clone());
        }
        Value::Object(m)
    }
}

/// 純関数 [`crate::decide::decide`] が返すエッジトリガ意思決定トレース 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionTrace {
    /// エッジトリガの状態スロット鍵 (例: `"merge:12"`, `"overtake:13"`, `"release:queue"`)。
    pub slot: String,
    /// 同一状態の判定キー。直前に記録した値と異なるときだけ監査ログへ 1 件追記する。
    pub fingerprint: String,
    /// 1 tick 内でアクション前後どちらに記録するか。
    pub order: TraceOrder,
    pub record: DecisionRecord,
}

impl DecisionTrace {
    pub fn before(
        slot: impl Into<String>,
        fingerprint: impl Into<String>,
        record: DecisionRecord,
    ) -> Self {
        Self {
            slot: slot.into(),
            fingerprint: fingerprint.into(),
            order: TraceOrder::BeforeActions,
            record,
        }
    }

    pub fn after(
        slot: impl Into<String>,
        fingerprint: impl Into<String>,
        record: DecisionRecord,
    ) -> Self {
        Self {
            slot: slot.into(),
            fingerprint: fingerprint.into(),
            order: TraceOrder::AfterActions,
            record,
        }
    }
}

/// エッジトリガ重複抑止の永続状態 (`repos/<host>/<owner>/<repo>/decision_state.json`)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecisionState {
    /// `slot -> fingerprint` のマップ。
    pub slots: BTreeMap<String, String>,
}

impl DecisionState {
    pub fn to_json(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "slots": self.slots,
        })
    }

    pub fn from_json(v: &Value) -> Self {
        let mut slots = BTreeMap::new();
        if let Some(obj) = v["slots"].as_object() {
            for (k, val) in obj {
                if let Some(fp) = val.as_str() {
                    slots.insert(k.clone(), fp.to_owned());
                }
            }
        }
        Self { slots }
    }

    /// 今回の tick で観測された `traces` を反映し、新しく変化した分だけを返す。
    ///
    /// `prune_inactive = true` のときは今回現れなかったスロットを掃除する (PR 完了・待機解除後に再び待機へ入ったら再記録するため)。
    /// GitHub 観測エラー (`stalled`) のときは `prune_inactive = false` で呼び、既存スロットを壊さない。
    pub fn apply_traces(
        &mut self,
        traces: &[DecisionTrace],
        prune_inactive: bool,
    ) -> Vec<(TraceOrder, DecisionRecord)> {
        if prune_inactive {
            let active: BTreeSet<&str> = traces.iter().map(|t| t.slot.as_str()).collect();
            self.slots.retain(|k, _| active.contains(k.as_str()));
        }
        let mut emitted = Vec::new();
        for t in traces {
            let changed = self
                .slots
                .get(&t.slot)
                .is_none_or(|prev| prev != &t.fingerprint);
            if changed {
                self.slots.insert(t.slot.clone(), t.fingerprint.clone());
                emitted.push((t.order, t.record.clone()));
            }
        }
        while self.slots.len() > MAX_DECISION_SLOTS {
            let Some(first) = self.slots.keys().next().cloned() else {
                break;
            };
            self.slots.remove(&first);
        }
        emitted
    }
}

/// 監査ログ (`log/YYYY-MM-DD.jsonl`) へ構造化 `decision` レコードを 1 件追記する。
pub fn audit_decision(
    store: &Store,
    now: Timestamp,
    repo: &RepoKey,
    rec: &DecisionRecord,
) -> Result<()> {
    store.audit(now, Some(repo), "decision", rec.to_json())
}

/// [`OutboxEvent`] から対応する構造化 [`DecisionRecord`] を組み立てる。
pub fn record_for_event(ev: &OutboxEvent, extra_meta: &Map<String, Value>) -> DecisionRecord {
    let (decision, phase) = match ev.kind {
        EventKind::Merged => {
            if extra_meta.get("mechanical").and_then(Value::as_bool) == Some(true) {
                ("merge_succeeded", DecisionPhase::Merge)
            } else {
                ("merge_completed_external", DecisionPhase::Merge)
            }
        }
        EventKind::Released => ("release_completed", DecisionPhase::Release),
        EventKind::NeedsFix => ("return_needs_fix", DecisionPhase::Error),
        EventKind::StaleApproval => ("return_stale_approval", DecisionPhase::Error),
        EventKind::Blocked => ("return_blocked", DecisionPhase::Error),
        EventKind::Escalated => ("return_escalated", DecisionPhase::Error),
        EventKind::Expired => ("discard_expired", DecisionPhase::Discard),
        EventKind::Canceled => ("discard_canceled", DecisionPhase::Discard),
        EventKind::Withdrawn => ("discard_withdrawn", DecisionPhase::Discard),
        EventKind::MergeTurn => ("merge_turn_assigned", DecisionPhase::Merge),
        EventKind::ReleaseTurn => ("release_turn_assigned", DecisionPhase::Release),
    };
    let mut rec = DecisionRecord::new(decision, phase, &ev.summary)
        .opt_pr(ev.pr)
        .intent_ids(ev.intent_ids.clone())
        .callers(ev.targets.clone())
        .event_kind(ev.kind.name())
        .event_id(ev.id.clone())
        .opt_message(ev.detail.as_deref());
    if let Some(tag) = &ev.tag {
        rec = rec.meta_str("tag", tag);
    }
    if let Some(url) = &ev.url {
        rec = rec.meta_str("url", url);
    }
    if let Some(sha) = &ev.merge_sha {
        rec = rec.meta_str("merge_sha", sha);
    }
    for (k, v) in extra_meta {
        rec.meta.insert(k.clone(), v.clone());
    }
    rec
}
