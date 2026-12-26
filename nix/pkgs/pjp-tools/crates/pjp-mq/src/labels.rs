//! hc 端末の `pjp.mq` label の計算と同期。
//!
//! 未完了の merge / release 依頼・占有札・未読の要対応 (`escalated` / `needs-fix` / `stale-approval` / `blocked` / `release-turn` /
//! `merge-turn`) を持つ hc 端末に対し、コンパクト 1 行の JSON (`{"state":"waiting"|"running"|"action","count":N,"text":"…"}`) を
//! `hc label <addr> pjp.mq=<JSON> --json` で設定し、すべて解消されたら `hc label <addr> pjp.mq= --json` で外す。
//!
//! 複数 repo にまたがる端末は、置き場の全 repo を集約して最も優先度の高い `state` (`action` > `running` > `waiting`)・合計 `count`・
//! 代表 `text` を設定する。`hc label` 呼び出しの失敗は fatal にせず、手元の控え (`<state>/pjp/mq/labels.json`) に書き戻さないことで
//! 次回の同期で再試行する。

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use pjp_core::lock::lock_exclusive_for;
use pjp_core::time::Timestamp;
use pjp_hc_child::hc::{Hc, Runner, label_of};
use pjp_hc_child::mark::{LABEL_MQ, LABEL_TICKET};
use pjp_hc_child::mqbox::{FRESH_SECS, read_json, turn_is_live, write_json};
use serde_json::{Map, Value, json};

use crate::model::{EventKind, Lease, LeasePurpose, OutboxEvent};
use crate::store::{LocalState, RepoStore, Store};

/// `hc label` / `hc get` の待ち時間。
const HC_TIMEOUT: Duration = Duration::from_secs(15);
/// `labels.json` の錠の待ち時間。
const LOCK_WAIT: Duration = Duration::from_secs(5);
/// `pjp.mq` JSON 全体の目安上限文字数 (コンパクト 1 行)。
const MAX_JSON_CHARS: usize = 200;

// dotfiles-ref.LINT.IfChange(mq-label)
/// `pjp.mq` label の状態 (優先度順: `Waiting` < `Running` < `Action`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MqLabelState {
    Waiting,
    Running,
    Action,
}

impl MqLabelState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Running => "running",
            Self::Action => "action",
        }
    }
}

/// `pjp.mq` label の値。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqLabel {
    pub state: MqLabelState,
    pub count: usize,
    pub text: String,
}

impl MqLabel {
    /// コンパクト 1 行の JSON (`{"state":"…","count":N,"text":"…"}`、最大 [`MAX_JSON_CHARS`] 文字目安)。
    pub fn to_compact_json(&self) -> String {
        let mut text = sanitize_one_line(&self.text);
        let build = |t: &str| {
            json!({
                "state": self.state.as_str(),
                "count": self.count,
                "text": t,
            })
            .to_string()
        };
        let mut out = build(&text);
        while out.chars().count() > MAX_JSON_CHARS && !text.is_empty() {
            let mut chars: Vec<char> = text.chars().collect();
            let over = out.chars().count().saturating_sub(MAX_JSON_CHARS);
            let keep = chars.len().saturating_sub(over.max(1) + 1);
            chars.truncate(keep);
            text = chars.into_iter().collect();
            let clipped = if text.is_empty() {
                String::new()
            } else {
                format!("{text}…")
            };
            out = build(&clipped);
        }
        out
    }
}
// dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-spaces/marks.js:mq-label, win/herdr-app/mods/pjp-convo-tree/marks.js:mq-label)

fn sanitize_one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 要対応 (`action`) に当たる出来事の種類か。
fn is_action_kind(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::Escalated
            | EventKind::NeedsFix
            | EventKind::StaleApproval
            | EventKind::Blocked
            | EventKind::ReleaseTurn
            | EventKind::MergeTurn
    )
}

/// 出来事 1 件の短い説明 (`dotfiles#12 要修正` など)。
fn event_text(repo_name: &str, ev: &OutboxEvent) -> String {
    let target = match ev.pr {
        Some(n) => format!("{repo_name}#{n}"),
        None => repo_name.to_owned(),
    };
    let what = match ev.kind {
        EventKind::ReleaseTurn => "release番",
        EventKind::MergeTurn => "merge番",
        EventKind::NeedsFix => {
            if ev.summary.contains("競合") || ev.summary.to_ascii_lowercase().contains("conflict")
            {
                "conflict"
            } else {
                "要修正"
            }
        }
        EventKind::StaleApproval => "再承認",
        EventKind::Blocked => "ブロック",
        EventKind::Escalated => "要対応",
        _ => ev.kind.name(),
    };
    format!("{target} {what}")
}

/// 占有札 `lease` の持ち主が hc 端末 `addr` か (`hc:<machine>/<addr>` または `addr` 一致)。
fn lease_owned_by(lease: &Lease, addr: &str) -> bool {
    if lease.owner == addr {
        return true;
    }
    lease
        .owner
        .strip_prefix("hc:")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, term)| term == addr)
}

/// 端末 `addr` の `pjp.mq` 値を全 repo から集約して計算する。未完了依頼・占有札・未読の要対応がゼロなら None。
pub fn compute_for_terminal(store: &Store, addr: &str, now: Timestamp) -> Option<MqLabel> {
    let mut best_state: Option<MqLabelState> = None;
    let mut best_text: Option<String> = None;
    let mut count: usize = 0;

    let mut consider = |state: MqLabelState, text: String| {
        if best_state.is_none_or(|cur| state > cur) {
            best_state = Some(state);
            best_text = Some(text);
        }
    };

    for repo in store.repos() {
        let Ok(state) = repo.load(store, now) else {
            continue;
        };
        collect_repo(&repo, &state, addr, now, &mut count, &mut consider);
    }

    if count == 0 {
        return None;
    }
    Some(MqLabel {
        state: best_state.unwrap_or(MqLabelState::Waiting),
        count,
        text: best_text.unwrap_or_default(),
    })
}

fn collect_repo(
    repo: &RepoStore,
    state: &LocalState,
    addr: &str,
    now: Timestamp,
    count: &mut usize,
    consider: &mut impl FnMut(MqLabelState, String),
) {
    let repo_name = repo.key.name();
    let mut counted_intents: BTreeSet<String> = BTreeSet::new();
    let mut has_pending_here = false;

    let pending_merges = state.pending_merges();
    for m in &pending_merges {
        if m.callers
            .iter()
            .any(|c| c.via == "hc" && c.terminal.as_deref() == Some(addr))
        {
            has_pending_here = true;
            *count += 1;
            for id in &m.intent_ids {
                counted_intents.insert(id.clone());
            }
            consider(
                MqLabelState::Waiting,
                format!("{repo_name}#{} merge待ち", m.pr),
            );
        }
    }

    let pending_releases = state.pending_releases();
    for q in &pending_releases {
        if q.caller.via == "hc" && q.caller.terminal.as_deref() == Some(addr) {
            has_pending_here = true;
            *count += 1;
            counted_intents.insert(q.id.clone());
            consider(MqLabelState::Waiting, format!("{repo_name} release待ち"));
        }
    }

    // 生きた占有札: 自分が持ち主か、関係 repo で実行中・占有中
    let live_lease = state.lease.as_ref().filter(|l| l.alive(now));
    if let Some(lease) = live_lease {
        let owns = lease_owned_by(lease, addr);
        if owns || has_pending_here {
            if owns && lease.is_turn() {
                let text = match lease.purpose {
                    LeasePurpose::Release => format!("{repo_name} release番"),
                    LeasePurpose::Merge => {
                        let pr = pending_merges
                            .iter()
                            .find(|m| m.intent_ids.iter().any(|i| lease.intent_ids.contains(i)))
                            .map(|m| m.pr);
                        match pr {
                            Some(n) => format!("{repo_name}#{n} merge番"),
                            None => format!("{repo_name} merge番"),
                        }
                    }
                };
                consider(MqLabelState::Action, text);
            } else {
                let text = match lease.purpose {
                    LeasePurpose::Release => format!("{repo_name} release中"),
                    LeasePurpose::Merge => format!("{repo_name} merge中"),
                };
                consider(MqLabelState::Running, text);
            }
            if !has_pending_here && owns {
                *count += 1;
            }
        }
    }

    // 未読の要対応イベント
    let lease_json = live_lease.map(Lease::to_json);
    let mut ack_cache = BTreeMap::new();
    for ev in &state.events {
        if !is_action_kind(ev.kind) || now.secs - ev.at.secs > FRESH_SECS {
            continue;
        }
        if !turn_is_live(ev, lease_json.as_ref(), now) {
            continue;
        }
        let targeted: Vec<String> = ev
            .targets
            .iter()
            .filter(|t| t.via == "hc" && t.terminal.as_deref() == Some(addr))
            .map(crate::model::CallerInfo::key)
            .collect();
        if targeted.is_empty() {
            continue;
        }
        let mut unread = false;
        for dest in &targeted {
            if !ack_cache.contains_key(dest)
                && let Ok(acks) = repo.files.acks(dest)
            {
                ack_cache.insert(dest.clone(), acks);
            }
            if ack_cache.get(dest).is_some_and(|a| a.unread(&ev.id, now)) {
                unread = true;
            }
        }
        if !unread {
            continue;
        }
        consider(MqLabelState::Action, event_text(repo_name, ev));
        let already_counted =
            !ev.intent_ids.is_empty() && ev.intent_ids.iter().any(|i| counted_intents.contains(i));
        if !already_counted {
            *count += 1;
            for i in &ev.intent_ids {
                counted_intents.insert(i.clone());
            }
        }
    }
}

/// `repo` に関係する hc 端末アドレスと最新のチケット ID を集める。
fn repo_terminals(state: &LocalState) -> BTreeMap<String, Option<String>> {
    let mut out: BTreeMap<String, Option<String>> = BTreeMap::new();
    for rec in &state.intents {
        if rec.caller.via == "hc"
            && let Some(addr) = &rec.caller.terminal
        {
            out.insert(addr.clone(), rec.caller.ticket.clone());
        }
    }
    for ev in &state.events {
        for t in &ev.targets {
            if t.via == "hc"
                && let Some(addr) = &t.terminal
            {
                out.entry(addr.clone()).or_insert_with(|| t.ticket.clone());
            }
        }
    }
    if let Some(lease) = &state.lease
        && let Some(term) = lease
            .owner
            .strip_prefix("hc:")
            .and_then(|rest| rest.split_once('/'))
            .map(|(_, t)| t)
            .filter(|t| !t.is_empty())
    {
        out.entry(term.to_owned()).or_insert(None);
    }
    out
}

fn cache_path(store: &Store) -> PathBuf {
    store.boxes().root.join("labels.json")
}

fn cache_lock_path(store: &Store) -> PathBuf {
    store.boxes().root.join("labels.lock")
}

fn load_cache(store: &Store) -> BTreeMap<String, String> {
    let Ok(Some(v)) = read_json(&cache_path(store)) else {
        return BTreeMap::new();
    };
    v["labels"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

fn save_cache(store: &Store, map: &BTreeMap<String, String>) {
    let labels: Map<String, Value> = map
        .iter()
        .map(|(k, v)| (k.clone(), Value::String(v.clone())))
        .collect();
    let _ = write_json(
        &cache_path(store),
        &json!({"schema": crate::model::SCHEMA, "labels": labels}),
    );
}

/// `repo` に関係する hc 端末の `pjp.mq` label を最新に同期する (失敗は fatal にせずログに留める)。
pub fn sync_for_repo(r: &dyn Runner, store: &Store, repo: &RepoStore, now: Timestamp) {
    if r.which("hc").is_none() {
        return;
    }
    let Ok(state) = repo.load(store, now) else {
        return;
    };
    let terminals = repo_terminals(&state);
    if terminals.is_empty() {
        return;
    }
    sync_terminals(r, store, &terminals, now);
}

/// 特定の端末群について `pjp.mq` label を同期する。
pub fn sync_terminals(
    r: &dyn Runner,
    store: &Store,
    terminals: &BTreeMap<String, Option<String>>,
    now: Timestamp,
) {
    if r.which("hc").is_none() || terminals.is_empty() {
        return;
    }
    let Ok(Some(_lock)) = lock_exclusive_for(&cache_lock_path(store), LOCK_WAIT) else {
        return;
    };
    let mut cache = load_cache(store);
    let mut changed = false;
    let hc = Hc::with_timeout(r, HC_TIMEOUT);

    for (addr, expected_ticket) in terminals {
        let desired = compute_for_terminal(store, addr, now).map(|l| l.to_compact_json());
        let cached = cache.get(addr).cloned();
        if desired == cached {
            continue;
        }
        // 端末の存在と会話の同一性を確かめてから label を更新する
        let term = match hc.get(addr) {
            Ok(Some(t)) => t,
            Ok(None) => {
                // 閉じた端末: 控えから外す
                if cache.remove(addr).is_some() {
                    changed = true;
                }
                continue;
            }
            Err(e) => {
                let _ = store.audit(
                    now,
                    None,
                    "label-sync-error",
                    json!({"terminal": addr, "op": "get", "error": e.message()}),
                );
                continue;
            }
        };
        if let (Some(want), Some(has)) = (expected_ticket.as_deref(), label_of(&term, LABEL_TICKET))
            && want != has
        {
            // 別の会話に振り直された端末には触らない
            if cache.remove(addr).is_some() {
                changed = true;
            }
            continue;
        }
        let current = label_of(&term, LABEL_MQ).map(ToOwned::to_owned);
        if current == desired {
            match desired {
                Some(val) => {
                    cache.insert(addr.clone(), val);
                }
                None => {
                    cache.remove(addr);
                }
            }
            changed = true;
            continue;
        }
        let pair = match &desired {
            Some(val) => format!("{LABEL_MQ}={val}"),
            None => format!("{LABEL_MQ}="),
        };
        match hc.label(addr, &[pair]) {
            Ok(_) => {
                match desired {
                    Some(val) => {
                        cache.insert(addr.clone(), val);
                    }
                    None => {
                        cache.remove(addr);
                    }
                }
                changed = true;
            }
            Err(e) => {
                let _ = store.audit(
                    now,
                    None,
                    "label-sync-error",
                    json!({"terminal": addr, "op": "label", "error": e.message()}),
                );
            }
        }
    }

    if changed {
        save_cache(store, &cache);
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - waiting / running / action の優先度 (`action` > `running` > `waiting`) と `count`・`text` の計算
    //! - 複数 repo にまたがる端末の集約
    //! - 未完了依頼・要対応がゼロになったら `hc label <addr> pjp.mq= --json` で外す
    //! - `hc label` 失敗時は fatal にせず、次回リトライできる
    //! - JSON はコンパクト 1 行で 200 文字以内に収まる

    use super::*;
    use crate::decide::EventDraft;
    use crate::execute::emit;
    use crate::model::{Lease, LeasePurpose, ReleaseMode, RepoKey};
    use crate::testutil::{World, at, caller, merge, record, release};

    fn repo_key(s: &str) -> RepoKey {
        RepoKey::parse(s).unwrap()
    }

    #[test]
    fn waiting_running_action_priority_and_unset() {
        let w = World::default();
        w.terminal("t1", "ABC-1", "hub");
        let f = w.fake();
        let store = Store::open(&f).unwrap();
        let repo = store.repo(&repo_key("owner/dotfiles"));

        // 1. merge 待機中 -> waiting
        repo.append_intent(&record(
            "m1",
            0,
            caller("ABC-1", "t1"),
            merge(12, 'a', 3600),
        ))
        .unwrap();
        sync_for_repo(&f, &store, &repo, at(10));
        let lbl = w.with(|s| {
            s.terminals["t1"]["labels"][LABEL_MQ]
                .as_str()
                .map(str::to_owned)
        });
        let v: Value = serde_json::from_str(lbl.as_deref().unwrap()).unwrap();
        assert_eq!(v["state"], "waiting");
        assert_eq!(v["count"], 1);
        assert_eq!(v["text"], "dotfiles#12 merge待ち");

        // 2. 占有札が付くと running (waiting より優先)
        repo.take_lease(
            Lease {
                owner: "pjp-mq:workflow-dispatch".to_owned(),
                purpose: LeasePurpose::Release,
                acquired_at: at(10),
                expires_at: at(3600),
                reason: "release".to_owned(),
                intent_ids: vec![],
                dispatch: None,
                worker: None,
            },
            at(10),
        )
        .unwrap()
        .unwrap();
        sync_for_repo(&f, &store, &repo, at(20));
        let lbl = w.with(|s| {
            s.terminals["t1"]["labels"][LABEL_MQ]
                .as_str()
                .map(str::to_owned)
        });
        let v: Value = serde_json::from_str(lbl.as_deref().unwrap()).unwrap();
        assert_eq!(v["state"], "running");
        assert_eq!(v["count"], 1);
        assert_eq!(v["text"], "dotfiles release中");

        // 3. 未読の escalated イベントがあると action (running より優先)
        emit(
            &store,
            &repo,
            EventDraft {
                kind: EventKind::Escalated,
                pr: Some(12),
                intent_ids: vec!["m1".to_owned()],
                targets: vec![caller("ABC-1", "t1")],
                summary: "owner/dotfiles #12 の merge が失敗".to_owned(),
                detail: None,
                tag: None,
                url: None,
                merge_sha: None,
            },
            at(30),
        )
        .unwrap();
        repo.drop_lease().unwrap();
        sync_for_repo(&f, &store, &repo, at(30));
        let lbl = w.with(|s| {
            s.terminals["t1"]["labels"][LABEL_MQ]
                .as_str()
                .map(str::to_owned)
        });
        let v: Value = serde_json::from_str(lbl.as_deref().unwrap()).unwrap();
        assert_eq!(v["state"], "action");
        assert_eq!(v["count"], 1);
        assert_eq!(v["text"], "dotfiles#12 要対応");

        // 4. イベントを既読にすると未完了・要対応がゼロになり pjp.mq を外す
        let reader = pjp_hc_child::mqbox::Reader {
            me: &caller("ABC-1", "t1"),
            ids: &[],
            now: at(40),
            by: "events",
            limit: None,
            tail: None,
        };
        repo.files.claim(&reader).unwrap();
        sync_for_repo(&f, &store, &repo, at(40));
        let after = w.with(|s| s.terminals["t1"]["labels"].get(LABEL_MQ).cloned());
        assert!(after.is_none(), "ゼロになったら外れる: {after:?}");
    }

    #[test]
    fn aggregates_across_multiple_repos() {
        let w = World::default();
        w.terminal("t1", "ABC-1", "hub");
        let f = w.fake();
        let store = Store::open(&f).unwrap();
        let repo_a = store.repo(&repo_key("owner/alpha"));
        let repo_b = store.repo(&repo_key("owner/beta"));

        repo_a
            .append_intent(&record(
                "m1",
                0,
                caller("ABC-1", "t1"),
                merge(10, 'a', 3600),
            ))
            .unwrap();
        repo_b
            .append_intent(&record(
                "r1",
                0,
                caller("ABC-1", "t1"),
                release(&[20], ReleaseMode::Train, 3600),
            ))
            .unwrap();
        emit(
            &store,
            &repo_b,
            EventDraft {
                kind: EventKind::ReleaseTurn,
                pr: None,
                intent_ids: vec!["r1".to_owned()],
                targets: vec![caller("ABC-1", "t1")],
                summary: "owner/beta の release の番".to_owned(),
                detail: None,
                tag: None,
                url: None,
                merge_sha: None,
            },
            at(10),
        )
        .unwrap();
        repo_b
            .take_lease(
                Lease {
                    owner: caller("ABC-1", "t1").key(),
                    purpose: LeasePurpose::Release,
                    acquired_at: at(10),
                    expires_at: at(3600),
                    reason: "release番".to_owned(),
                    intent_ids: vec!["r1".to_owned()],
                    dispatch: None,
                    worker: None,
                },
                at(10),
            )
            .unwrap()
            .unwrap();

        sync_for_repo(&f, &store, &repo_a, at(20));
        let lbl = w.with(|s| {
            s.terminals["t1"]["labels"][LABEL_MQ]
                .as_str()
                .map(str::to_owned)
        });
        let v: Value = serde_json::from_str(lbl.as_deref().unwrap()).unwrap();
        assert_eq!(v["state"], "action");
        assert_eq!(v["count"], 2);
        assert_eq!(v["text"], "beta release番");
    }

    #[test]
    fn label_failure_is_non_fatal_and_retries() {
        let w = World::default();
        w.terminal("t1", "ABC-1", "hub");
        w.with(|s| s.hc_label_error = Some("hc temporary error".to_owned()));
        let f = w.fake();
        let store = Store::open(&f).unwrap();
        let repo = store.repo(&repo_key("owner/dotfiles"));
        repo.append_intent(&record("m1", 0, caller("ABC-1", "t1"), merge(5, 'a', 3600)))
            .unwrap();

        // 失敗しても panic せず戻る
        sync_for_repo(&f, &store, &repo, at(10));
        assert!(w.with(|s| s.terminals["t1"]["labels"].get(LABEL_MQ).is_none()));

        // 次回 hc label が直れば設定される
        w.with(|s| s.hc_label_error = None);
        sync_for_repo(&f, &store, &repo, at(20));
        assert!(w.with(|s| s.terminals["t1"]["labels"].get(LABEL_MQ).is_some()));
    }

    #[test]
    fn compact_json_stays_within_200_chars_and_one_line() {
        let lbl = MqLabel {
            state: MqLabelState::Action,
            count: 12,
            text: format!("very-long-repo-name {}", "あ".repeat(250)),
        };
        let s = lbl.to_compact_json();
        assert!(!s.contains('\n'), "{s}");
        assert!(
            s.chars().count() <= MAX_JSON_CHARS,
            "len={}",
            s.chars().count()
        );
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["state"], "action");
        assert_eq!(v["count"], 12);
    }

    #[test]
    fn ignores_orca_callers_when_syncing_hc_labels() {
        let w = World::default();
        let f = w.fake();
        let store = Store::open(&f).unwrap();
        let repo = store.repo(&repo_key("owner/dotfiles"));
        let orca_caller = crate::model::CallerInfo {
            via: "orca".to_owned(),
            ticket: Some("ABC-1".to_owned()),
            terminal: Some("term_hub".to_owned()),
            machine: Some("host-a".to_owned()),
            ..crate::model::CallerInfo::default()
        };
        repo.append_intent(&record("m1", 0, orca_caller, merge(12, 'a', 3600)))
            .unwrap();
        sync_for_repo(&f, &store, &repo, at(10));
        assert!(
            f.lines("hc ").is_empty(),
            "Orca の端末 handle には hc get / hc label を打たない: {:?}",
            f.calls()
        );
    }
}
