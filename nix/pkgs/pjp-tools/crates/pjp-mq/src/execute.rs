//! 決めたことを行う: 1 回の回し方 ([`tick`])・条件つきの merge・知らせの届け方 ([`deliver`])。
//!
//! どこで落ちても、次の回が続きを正しく進める形にしてある。
//!
//! - merge の後・知らせを書く前に落ちた: 依頼は待っているまま残り、次の回が GitHub の「merge 済み」を見て知らせる (2 度目の merge は
//!   打たない)
//! - 札を取った後・番の知らせを書く前に落ちた: 次の回が、知らせの無い番の札を見て知らせ直す
//! - 知らせを端末へ送っている途中に落ちた: 送る前に控え (`sending`) を書くので、次の回は送り直さない。読む側 (`pjp mq wait`・hook) が
//!   しばらく後に拾う

use std::collections::BTreeSet;
use std::time::Duration;

use pjp_core::process::Cmd;
use pjp_core::time::Timestamp;
use pjp_core::{Error, Result};
use pjp_hc_child::child::not_typeable;
use pjp_hc_child::deliver::{self as typing, After};
use pjp_hc_child::hc::{Hc, Runner, first_line, label_of};
use pjp_hc_child::mark::LABEL_TICKET;
use pjp_hc_child::mqbox::{AckState, tagged, turn_is_live};
use pjp_hc_child::orca::{self, JsonError, Orca};
use serde_json::{Value, json};

use crate::decide::{
    Action, Decision, EventDraft, LeaseDraft, after_repair, decide, decide_local, escalation,
    merged_event, numbers, plus, stalled, submit_merge,
};
use crate::decision_log::{
    DecisionPhase, DecisionRecord, TraceOrder, audit_decision, record_for_event,
};
use crate::mirror::{self, MirrorKind, is_mirror_intent_id, is_prefixed_label};
use crate::model::{
    BranchUpdateRecord, CallerInfo, DispatchRecord, EventKind, GITHUB, Lease, LeasePurpose,
    MergeMethod, MirrorConfig, OutboxEvent, ReleaseStrategy, RepoKey, ResolvedConfig,
    TrackedWorker, WorkerDailyView, is_full_sha, short,
};
use crate::observe::{
    Contains, Observation, PrState, clean, confirm, confirm_pr_bases, observe,
    observe_workflow_runs,
};
use crate::store::{LocalState, RepoStore, Store, new_id};

/// `gh pr merge` を待つ長さ。
const MERGE_TIMEOUT: Duration = Duration::from_secs(120);
/// `gh pr view` を待つ長さ。
const VIEW_TIMEOUT: Duration = Duration::from_secs(30);
/// `gh api` (タグ作成・確認) と `gh workflow run` を待つ長さ。
const API_TIMEOUT: Duration = Duration::from_secs(60);
/// `workflow-dispatch` 機械 release 用の占有札の持ち主名。
pub const DISPATCH_LEASE_OWNER: &str = "pjp-mq:workflow-dispatch";
/// 知らせを送る前に hc へ聞く待ち。
const HC_TIMEOUT: Duration = Duration::from_secs(20);
/// Orca へ知らせを送る待ち (`--wait-submit 5` の 5 秒 + Orca 内部 RPC 10 秒に余裕を持たせた値)。
const ORCA_TIMEOUT: Duration = Duration::from_secs(20);
/// `orca terminal send --wait-submit` でターン開始を観測する秒数。
const ORCA_WAIT_SUBMIT_SECS: &str = "5";
/// 端末へ送る知らせの古さの上限 (秒)。これより古いものは、読む側だけが見せる。
const PUSH_SECS: i64 = 86_400;
/// ターンの途中の会話へ、送るのを控える長さ (出来事からの秒)。依頼した会話は続けて `pjp mq wait` を打つので、その前に送ると、同じ知らせが
/// 2 度 (待ちの答えと、後から読まれる発言で) 届く。過ぎても終わらないターンには送る (発言として、次の区切りで読まれる)。
const MID_TURN_SECS: i64 = 120;

/// 1 回の結果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// したこと (1 行ずつ)。
    pub lines: Vec<String>,
    /// まだ見ているものがあるか (待っている依頼・生きた札・届けていない知らせ)。
    pub busy: bool,
    pub waiting: Option<String>,
    pub next_eval_at: Option<Timestamp>,
    /// GitHub か設定を読めなかったわけ (時間をおいて見直す)。
    pub trouble: Option<String>,
}

/// [`tick`] の結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tick {
    /// ほかの process が 1 手を進めている。
    Busy,
    Done(Report),
}

/// 1 回だけ進める: 手元と GitHub を読み、次の 1 手を決めて行い、知らせを届ける。`limit` のうちに錠を取れなければ [`Tick::Busy`]。
/// `known` は、タグが commit を含むかの控え (process の間使い回す)。
pub fn tick(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    known: &mut Contains,
    limit: Duration,
) -> Result<Tick> {
    tick_inner(r, store, repo, known, limit, false)
}

/// [`tick`] と同じだが、`force_observe = true` のときは手元に依頼が無くても 1 回 GitHub を読む (`pjp mq tick <R>` で別マシンのミラー承認を取り込む用)。
pub fn tick_with_observe(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    known: &mut Contains,
    limit: Duration,
    force_observe: bool,
) -> Result<Tick> {
    tick_inner(r, store, repo, known, limit, force_observe)
}

fn tick_inner(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    known: &mut Contains,
    limit: Duration,
    force_observe: bool,
) -> Result<Tick> {
    let Some(exec) = repo.exec_lock(limit)? else {
        return Ok(Tick::Busy);
    };
    let now = r.now()?;
    let state = load_and_look(r, store, repo, now)?;
    let (decision, resolved, trouble) = plan(r, store, repo, &state, known, now, force_observe)?;
    let prune_inactive = trouble.is_none();
    let mut report = Report {
        waiting: decision.view.waiting_reason.clone(),
        next_eval_at: decision.view.next_eval_at,
        trouble,
        ..Report::default()
    };
    let mirror_released = apply(
        r,
        store,
        repo,
        &state,
        resolved.as_ref(),
        decision,
        prune_inactive,
        now,
        &mut report.lines,
    )?;
    let cleanup_retry = crate::worker_cleanup::cleanup_tracked_workers(
        r,
        store,
        repo,
        mirror_released,
        now,
        &mut report.lines,
    )?;
    drop(exec);
    // 送るのは時間がかかりうる (書きかけの入力を待つ) ので、1 手の錠を外してから
    report.lines.extend(deliver(r, store, repo)?);
    let now = r.now()?;
    let after = repo.load(store, now)?;
    crate::labels::sync_for_repo(r, store, repo, now);
    // 止めてある repo は、動かす (resume) まで見なくてよい
    let working = after.has_pending()
        || after.mirror_has_work
        || cleanup_retry
        || after.lease.as_ref().is_some_and(|l| l.alive(now));
    report.busy = (working && !after.circuit.paused) || undelivered(repo, &after.events, now)?;
    Ok(Tick::Done(report))
}

/// 次の 1 手を決めるだけで、何も書かない (`pjp mq tick --dry-run`)。
pub fn preview(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    known: &mut Contains,
) -> Result<(Decision, Option<String>)> {
    preview_with_observe(r, store, repo, known, false)
}

/// [`preview`] の `force_observe` 付き版。
pub fn preview_with_observe(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    known: &mut Contains,
    force_observe: bool,
) -> Result<(Decision, Option<String>)> {
    let now = r.now()?;
    let state = load_and_look(r, store, repo, now)?;
    let (decision, _, trouble) = plan(r, store, repo, &state, known, now, force_observe)?;
    Ok((decision, trouble))
}

/// 手元の今に、ワーカーの端末を見て分かることを足したもの (止めてある間は端末を見ない)。
fn load_and_look(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    now: Timestamp,
) -> Result<LocalState> {
    let mut s = repo.load(store, now)?;
    if !s.circuit.paused {
        s.worker_stuck = crate::release_worker::stuck(r, s.lease.as_ref(), now);
    }
    Ok(s)
}

/// 決める。GitHub か設定を読めなければ、することの無い判断と、そのわけ。
fn plan(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    state: &LocalState,
    known: &mut Contains,
    now: Timestamp,
    force_observe: bool,
) -> Result<(Decision, Option<ResolvedConfig>, Option<String>)> {
    if state.circuit.paused
        && let Some(d) = decide_local(now, state)
    {
        return Ok((d, None, None));
    }
    if !force_observe && let Some(d) = decide_local(now, state) {
        return Ok((d, None, None));
    }
    let seen = look_resolved(r, store, &repo.key, state, known);
    match seen {
        Ok((resolved, obs)) => {
            let decision = decide(now, &resolved.config, state, &obs);
            Ok((decision, Some(resolved), None))
        }
        Err(e) => {
            let why = e.message().to_owned();
            Ok((stalled(now, state, &why), None, Some(why)))
        }
    }
}

/// GitHub の今と、3 段階解決の結果 ([`ResolvedConfig`])。
pub fn look_resolved(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoKey,
    state: &LocalState,
    known: &mut Contains,
) -> Result<(ResolvedConfig, Observation)> {
    let mut obs = observe(r, repo, &state.watched_prs())?;
    let resolved = store.user_config()?.resolve(repo, &obs.config, &obs.meta)?;
    let config = &resolved.config;
    // 版が出たか・defaultBranch に含まれるかを比べるのは、要る PR が全部 merge された依頼の分だけ
    let pending_releases = state.pending_releases();
    let mut commits: BTreeSet<String> = pending_releases
        .iter()
        .filter_map(|q| {
            q.requires
                .iter()
                .map(|n| obs.prs.get(n)?.merge_commit.clone())
                .collect::<Option<Vec<String>>>()
        })
        .flatten()
        .collect();
    if config.mirror.enabled {
        let prefix = &config.mirror.label_prefix;
        for mp in &obs.recent_merged {
            if mp.labels.iter().any(|l| is_prefixed_label(prefix, l))
                && let Some(mc) = &mp.merge_commit
            {
                commits.insert(mc.oid.clone());
            }
        }
        for pr in obs.prs.values() {
            if pr.labels.iter().any(|l| is_prefixed_label(prefix, l))
                && let Some(mc) = &pr.merge_commit
            {
                commits.insert(mc.clone());
            }
        }
    }
    if config.release.strategy == ReleaseStrategy::BumpPr && !commits.is_empty() {
        for mp in &obs.recent_merged {
            if mp.is_cross_repository == Some(false)
                && config.release.is_pr_author_allowed(mp.author.as_deref())
                && Observation::is_bump_pr_fields(
                    &mp.head_ref,
                    &mp.files,
                    mp.files_truncated,
                    config,
                )
                && let Some(mc) = &mp.merge_commit
            {
                commits.insert(mc.oid.clone());
            }
        }
    }
    if !commits.is_empty() {
        confirm(r, repo, &mut obs, &commits, known)?;
    }
    // 通常 PR の最新 base 追従判定と、自動 update-branch 後のゼロトラスト第 2 親検証
    let pending_merges = state.pending_merges();
    let mut check_sync_prs: BTreeSet<u64> = BTreeSet::new();
    if config.merge.require_up_to_date {
        for m in &pending_merges {
            check_sync_prs.insert(m.pr);
        }
        if config.mirror.enabled {
            let merge_label = MirrorKind::Merge.label_name(&config.mirror.label_prefix);
            for p in &obs.open_prs {
                if p.labels.iter().any(|l| l == &merge_label) {
                    check_sync_prs.insert(p.number);
                }
            }
        }
    }
    let mut parent2_targets: Vec<(String, String, String)> = Vec::new();
    for u in state.branch_updates.values() {
        if u.pending_from_head.as_deref() != Some(u.accepted_head.as_str()) {
            continue;
        }
        if let Some(pr) = obs.prs.get(&u.pr) {
            if pr.state == PrState::Open
                && pr.head_oid != u.accepted_head
                && pr.head_parent_count == Some(2)
                && pr.head_parents.len() == 2
                && pr.head_parents[0] == u.accepted_head
                && let Some(base_oid) = obs.base_oid_for(pr)
            {
                parent2_targets.push((
                    pr.base_ref.clone(),
                    base_oid.to_owned(),
                    pr.head_parents[1].clone(),
                ));
            }
        } else if let Some(pr) = obs.open_prs.iter().find(|o| o.number == u.pr) {
            let base_oid = pr
                .base_head_oid
                .as_deref()
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    (pr.base_ref == obs.default_branch && !obs.head_oid.is_empty())
                        .then_some(obs.head_oid.as_str())
                });
            if pr.head_oid != u.accepted_head
                && pr.head_parent_count == Some(2)
                && pr.head_parents.len() == 2
                && pr.head_parents[0] == u.accepted_head
                && let Some(base_oid) = base_oid
            {
                parent2_targets.push((
                    pr.base_ref.clone(),
                    base_oid.to_owned(),
                    pr.head_parents[1].clone(),
                ));
            }
        }
    }
    if !check_sync_prs.is_empty() || !parent2_targets.is_empty() {
        confirm_pr_bases(r, repo, &mut obs, &check_sync_prs, &parent2_targets, known)?;
    }
    // workflow-dispatch の起動済み札があるか、release_workflow 指定時にタグが見えていれば run を観測する
    let mut workflows: BTreeSet<String> = BTreeSet::new();
    if let Some(d) = state.lease.as_ref().and_then(|l| l.dispatch.as_ref()) {
        workflows.insert(d.workflow.clone());
    }
    if let Some(wf) = &config.release.release_workflow {
        let any_tagged = pending_releases.iter().any(|q| {
            let cs: Option<Vec<&str>> = q
                .requires
                .iter()
                .map(|n| obs.prs.get(n)?.merge_commit.as_deref())
                .collect();
            cs.is_some_and(|c| obs.tag_with(&c).is_some())
        }) || (config.mirror.enabled
            && obs.recent_merged.iter().any(|mp| {
                mp.labels
                    .iter()
                    .any(|l| is_prefixed_label(&config.mirror.label_prefix, l))
                    && mp
                        .merge_commit
                        .as_ref()
                        .is_some_and(|mc| obs.tag_with(&[mc.oid.as_str()]).is_some())
            }));
        if any_tagged {
            workflows.insert(wf.clone());
        }
    }
    for wf in workflows {
        obs.workflow_runs
            .extend(observe_workflow_runs(r, repo, &wf)?);
    }
    Ok((resolved, obs))
}

/// 決めたことを順に行い、写しを書く。
#[expect(
    clippy::too_many_arguments,
    reason = "1 か所からだけ、行う事柄をそのまま渡す"
)]
fn apply(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    state: &LocalState,
    resolved: Option<&ResolvedConfig>,
    decision: Decision,
    prune_inactive: bool,
    now: Timestamp,
    lines: &mut Vec<String>,
) -> Result<bool> {
    let config = resolved.map(|c| &c.config);
    let origins = resolved.map(|c| &c.origins);
    let mirror_cfg = config.map(|c| &c.mirror);
    let mut mirror_released = false;
    let trace_records =
        repo.update_decision_state(|ds| ds.apply_traces(&decision.traces, prune_inactive))?;
    for (order, rec) in &trace_records {
        if *order == TraceOrder::BeforeActions {
            audit_decision(store, now, &repo.key, rec)?;
        }
    }
    let merge_ctx = |pr: u64| -> (Vec<String>, Vec<CallerInfo>) {
        state
            .pending_merges()
            .into_iter()
            .find(|m| m.pr == pr)
            .map_or_else(Default::default, |m| (m.intent_ids, m.callers))
    };
    for action in decision.actions {
        match action {
            Action::DropLease { why } => {
                // release 専用ワーカーの札を外す前に、release 完了後の自動片付け用に workers.json へ引き継ぐ (write-ahead)
                let dropped_lease = repo.lease()?;
                if let Some(cur) = dropped_lease.clone()
                    && let Some(w) = cur.worker
                    && !w.retiring()
                {
                    repo.record_tracked_worker(TrackedWorker {
                        worker: w,
                        intent_ids: cur.intent_ids,
                        tracked_at: now,
                        lease_dropped_why: why.clone(),
                    })?;
                }
                repo.drop_lease()?;
                store.audit(now, Some(&repo.key), "lease-drop", json!({"why": why}))?;
                let mut d = DecisionRecord::new("lease_dropped", DecisionPhase::Control, &why);
                if let Some(cur) = dropped_lease {
                    d = d
                        .intent_ids(cur.intent_ids)
                        .meta_str("lease_owner", &cur.owner)
                        .meta_str("lease_purpose", cur.purpose.name());
                }
                audit_decision(store, now, &repo.key, &d)?;
                lines.push(format!("{}: 札を外した ({why})", repo.key));
            }
            Action::EmitEvent(e) => {
                let ev = emit(store, repo, e, now)?;
                lines.push(ev.summary);
            }
            Action::ExecuteMerge { pr, head, method } => {
                merge(r, store, repo, mirror_cfg, pr, &head, method, now, lines)?;
            }
            Action::UpdateBranch {
                pr,
                approved_head,
                expected_head,
                base_ref,
                base_oid,
                attempt,
                max_attempts,
                intent_ids,
                targets,
            } => {
                update_branch(
                    r,
                    store,
                    repo,
                    mirror_cfg,
                    pr,
                    &approved_head,
                    &expected_head,
                    &base_ref,
                    base_oid.as_deref(),
                    attempt,
                    max_attempts,
                    &intent_ids,
                    &targets,
                    now,
                    lines,
                )?;
            }
            Action::AcceptUpdatedHead {
                pr,
                approved_head,
                prev_head,
                new_head,
                base_parent,
                seen_at,
            } => {
                let (intent_ids, callers) = merge_ctx(pr);
                accept_updated_head(
                    store,
                    repo,
                    pr,
                    &approved_head,
                    &prev_head,
                    &new_head,
                    &base_parent,
                    &intent_ids,
                    &callers,
                    seen_at,
                    lines,
                )?;
            }
            Action::LogShadowUpdateBranch { pr, head, base_ref } => {
                store.audit(
                    now,
                    Some(&repo.key),
                    "shadow-update-branch",
                    json!({"pr": pr, "head": head, "base_ref": base_ref}),
                )?;
                let (intent_ids, callers) = merge_ctx(pr);
                let msg = format!(
                    "機械なら最新 {} を update-branch で取り込んだ所 (shadow)",
                    clean(&base_ref, 60)
                );
                audit_decision(
                    store,
                    now,
                    &repo.key,
                    &DecisionRecord::new("shadow_update_branch", DecisionPhase::UpdateBranch, &msg)
                        .pr(pr)
                        .intent_ids(intent_ids)
                        .callers(callers)
                        .meta_str("head", &head)
                        .meta_str("base_ref", &base_ref),
                )?;
                lines.push(format!("{} #{pr}: {msg}", repo.key));
            }
            Action::ExecuteReleasePrMerge {
                pr,
                head,
                method,
                kind,
                intent_ids,
                targets,
            } => {
                merge_release_pr(
                    r,
                    store,
                    repo,
                    pr,
                    &head,
                    method,
                    kind,
                    &intent_ids,
                    &targets,
                    now,
                    lines,
                )?;
            }
            Action::CreateTag {
                tag,
                commit,
                intent_ids,
                targets,
                release_workflow,
                repo_url,
            } => {
                let tagged_now = create_tag(
                    r,
                    store,
                    repo,
                    mirror_cfg,
                    &tag,
                    &commit,
                    &intent_ids,
                    &targets,
                    release_workflow.as_deref(),
                    &repo_url,
                    now,
                    lines,
                )?;
                if tagged_now
                    && release_workflow.is_none()
                    && intent_ids.iter().any(|id| is_mirror_intent_id(id))
                {
                    mirror_released = true;
                }
            }
            Action::DispatchReleaseWorkflow {
                workflow,
                git_ref,
                head_oid,
                intent_ids,
                targets,
            } => {
                dispatch_workflow(
                    r,
                    store,
                    repo,
                    &workflow,
                    &git_ref,
                    &head_oid,
                    &intent_ids,
                    &targets,
                    now,
                    lines,
                )?;
            }
            Action::SpawnReleaseWorker(plan) => {
                crate::release_worker::spawn(r, store, repo, &plan, origins, now, lines)?;
            }
            Action::ReplaceReleaseWorker(plan) => {
                crate::release_worker::replace(r, store, repo, plan.as_ref(), origins, lines)?;
            }
            Action::LogShadowMerge { pr, head, method } => {
                store.audit(
                    now,
                    Some(&repo.key),
                    "shadow-merge",
                    json!({"pr": pr, "head": head, "method": method.name()}),
                )?;
                let (intent_ids, callers) = merge_ctx(pr);
                let msg = format!("機械なら --{} で merge した所 (shadow)", method.name());
                audit_decision(
                    store,
                    now,
                    &repo.key,
                    &DecisionRecord::new("shadow_merge", DecisionPhase::Merge, &msg)
                        .pr(pr)
                        .intent_ids(intent_ids)
                        .callers(callers)
                        .meta_str("head", &head)
                        .meta_str("method", method.name()),
                )?;
                lines.push(format!("{} #{pr}: {msg}", repo.key));
            }
            Action::AcquireMergeLease(l) => {
                if !take(store, repo, LeasePurpose::Merge, l, now, lines)? {
                    break;
                }
            }
            Action::AcquireReleaseLease(l) => {
                if !take(store, repo, LeasePurpose::Release, l, now, lines)? {
                    break;
                }
            }
            Action::OpenReleaseBreaker { why } => {
                repo.update_circuit(|c| c.release_breaker.trip(&why, now))?;
                store.audit(now, Some(&repo.key), "release-breaker", json!({"why": why}))?;
                audit_decision(
                    store,
                    now,
                    &repo.key,
                    &DecisionRecord::new("breaker_opened", DecisionPhase::Error, &why)
                        .callers(state.pending_callers())
                        .meta_str("purpose", "release"),
                )?;
            }
            Action::AddMirrorLabel { pr, label } => {
                let prefix = mirror_cfg.map_or(crate::model::DEFAULT_MIRROR_LABEL_PREFIX, |m| {
                    m.label_prefix.as_str()
                });
                match mirror::add_label(r, &repo.key, pr, &label, prefix) {
                    Ok(created) => {
                        store.audit(
                            now,
                            Some(&repo.key),
                            "mirror-label-add",
                            json!({"pr": pr, "label": label, "created": created}),
                        )?;
                        lines.push(format!(
                            "{} #{pr}: ミラーラベル {label} を付与した{}",
                            repo.key,
                            if created { " (新規作成)" } else { "" }
                        ));
                    }
                    Err(err) => {
                        // 失敗してもローカル処理は壊さず警告と監査ログに留める
                        store.audit(
                            now,
                            Some(&repo.key),
                            "mirror-label-error",
                            json!({"op": "add", "pr": pr, "label": label, "error": err}),
                        )?;
                        lines.push(format!(
                            "{} #{pr}: ミラーラベル {label} の付与に失敗 (ローカル処理は継続): {err}",
                            repo.key
                        ));
                    }
                }
            }
            Action::RemoveMirrorLabel { pr, label } => {
                match mirror::remove_label(r, &repo.key, pr, &label) {
                    Ok(true) => {
                        store.audit(
                            now,
                            Some(&repo.key),
                            "mirror-label-remove",
                            json!({"pr": pr, "label": label}),
                        )?;
                        lines.push(format!(
                            "{} #{pr}: 不要なミラーラベル {label} を削除した",
                            repo.key
                        ));
                    }
                    Ok(false) => {}
                    Err(err) => {
                        store.audit(
                            now,
                            Some(&repo.key),
                            "mirror-label-error",
                            json!({"op": "remove", "pr": pr, "label": label, "error": err}),
                        )?;
                        lines.push(format!(
                            "{} #{pr}: ミラーラベル {label} の削除に失敗 (ローカル処理は継続): {err}",
                            repo.key
                        ));
                    }
                }
            }
            Action::WarnMirrorLabel(rej) => {
                let key = rej.dedup_key();
                let is_new = repo.update_mirror_state(|ms| ms.mark_warned(&key))?;
                if is_new {
                    store.audit(
                        now,
                        Some(&repo.key),
                        "mirror-label-rejected",
                        json!({
                            "pr": rej.pr,
                            "label": rej.label,
                            "actor": rej.actor,
                            "head_oid": rej.head_oid,
                            "code": rej.code.name(),
                            "reason": rej.reason,
                        }),
                    )?;
                    lines.push(format!("{}: [mirror 警告] {}", repo.key, rej.reason));
                }
            }
        }
    }
    for (order, rec) in &trace_records {
        if *order == TraceOrder::AfterActions {
            audit_decision(store, now, &repo.key, rec)?;
        }
    }
    repo.update_mirror_state(|ms| ms.has_work = decision.mirror_has_work)?;
    // 終わった依頼・別 head へ再承認された依頼の自動追従記録を片付ける (稼働中のミラー merge / release は残す)
    if let Ok(after_state) = repo.load(store, now) {
        let active: std::collections::BTreeMap<u64, String> = after_state
            .pending_merges()
            .into_iter()
            .map(|m| (m.pr, m.head))
            .collect();
        let mut active_mirror_prs: BTreeSet<u64> = decision
            .view
            .pending_merges
            .iter()
            .filter(|m| m.intent_ids.iter().all(|id| is_mirror_intent_id(id)))
            .map(|m| m.pr)
            .collect();
        for q in &decision.view.pending_releases {
            if is_mirror_intent_id(&q.intent_id) {
                active_mirror_prs.extend(q.requires.iter().copied());
            }
        }
        let _ = repo.update_branch_updates(|map| {
            map.retain(|pr, rec| {
                active.get(pr).is_some_and(|h| h == &rec.approved_head)
                    || active_mirror_prs.contains(pr)
            });
        });
    }
    let prev_view = repo.view().ok().flatten();
    let fresh_circuit = repo.circuit().unwrap_or_else(|_| state.circuit.clone());
    let mut view = decision.view;
    view.lease = repo.lease()?.filter(|l| l.alive(now));
    if view.lease.is_none() {
        view.lease_activity = None;
    }
    view.paused = fresh_circuit.paused;
    view.worker_daily = WorkerDailyView::resolve(&fresh_circuit, config, prev_view.as_ref(), now);
    repo.write_view(&view)?;
    Ok(mirror_released)
}

/// 番の札を取る。GitHub を読んでいる間に止められた・当たる依頼が取り消された・ほかが先に札を取ったなら false (番の知らせも出さない)。
fn take(
    store: &Store,
    repo: &RepoStore,
    purpose: LeasePurpose,
    l: LeaseDraft,
    now: Timestamp,
    lines: &mut Vec<String>,
) -> Result<bool> {
    let fresh = repo.load(store, now)?;
    let pending: BTreeSet<String> = fresh
        .pending_merges()
        .into_iter()
        .flat_map(|m| m.intent_ids)
        .chain(fresh.pending_releases().into_iter().map(|q| q.id))
        .collect();
    if fresh.circuit.paused
        || !l
            .intent_ids
            .iter()
            .all(|i| pending.contains(i) || is_mirror_intent_id(i))
    {
        lines.push(format!(
            "{}: 番を渡す直前に止められたか取り消されたので、渡さない",
            repo.key
        ));
        return Ok(false);
    }
    let want = Lease {
        owner: l.owner,
        purpose,
        acquired_at: now,
        expires_at: plus(now, l.ttl_seconds),
        reason: l.reason,
        intent_ids: l.intent_ids,
        dispatch: None,
        worker: None,
    };
    match repo.take_lease(want, now)? {
        Ok(l) => {
            store.audit(now, Some(&repo.key), "lease-take", l.to_json())?;
            Ok(true)
        }
        Err(cur) => {
            lines.push(format!("{}: {} が先に札を取っていた", repo.key, cur.owner));
            Ok(false)
        }
    }
}

/// 知らせを 1 件書く (届けるのは [`deliver`])。
pub fn emit(store: &Store, repo: &RepoStore, e: EventDraft, now: Timestamp) -> Result<OutboxEvent> {
    emit_with_meta(store, repo, e, &serde_json::Map::new(), now)
}

/// 付加メタデータ付きで知らせと構造化意思決定ログを書く。
fn emit_with_meta(
    store: &Store,
    repo: &RepoStore,
    e: EventDraft,
    extra_meta: &serde_json::Map<String, Value>,
    now: Timestamp,
) -> Result<OutboxEvent> {
    let ev = OutboxEvent {
        id: new_id(now),
        at: now,
        kind: e.kind,
        repo: repo.key.slug(),
        pr: e.pr,
        intent_ids: e.intent_ids,
        targets: e.targets,
        summary: e.summary,
        detail: e.detail,
        tag: e.tag,
        url: e.url,
        merge_sha: e.merge_sha,
    };
    repo.append_event(&ev)?;
    store.audit(now, Some(&repo.key), "event", ev.to_json())?;
    audit_decision(store, now, &repo.key, &record_for_event(&ev, extra_meta))?;
    Ok(ev)
}

/// PR `pr` を、承認した head のときだけ merge する。
#[expect(
    clippy::too_many_arguments,
    reason = "1 か所からだけ、行う事柄をそのまま渡す"
)]
fn merge(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    mirror_cfg: Option<&MirrorConfig>,
    pr: u64,
    head: &str,
    method: MergeMethod,
    now: Timestamp,
    lines: &mut Vec<String>,
) -> Result<()> {
    // GitHub を読んでいる間に、止められた・取り消されたかもしれない
    let fresh = repo.load(store, now)?;
    let request = fresh
        .pending_merges()
        .into_iter()
        .find(|m| m.pr == pr && fresh.effective_head(m) == head);
    let allow_mirror = request.is_none() && mirror_cfg.is_some_and(|m| m.enabled);
    if fresh.circuit.paused
        || fresh.circuit.merge_breaker.open
        || (request.is_none() && !allow_mirror)
    {
        lines.push(format!(
            "{} #{pr}: merge の直前に止められたか取り消されたので、merge しない",
            repo.key
        ));
        return Ok(());
    }
    let approved_head = request.as_ref().map(|m| m.head.clone());
    let name = repo.key.to_string();
    let out = r.run(
        &Cmd::new("gh")
            .args([
                "pr",
                "merge",
                &pr.to_string(),
                "--repo",
                &name,
                &format!("--{}", method.name()),
                "--match-head-commit",
                head,
            ])
            .timeout(MERGE_TIMEOUT),
    );
    // 落ちた・時間切れでも、GitHub の側では merge が済んでいることがある。merge されたかは、見て決める
    let seen = view_pr(r, &repo.key, pr);
    let error = match &out {
        Ok(o) if o.success() => None,
        Ok(o) if o.timed_out => Some("gh pr merge が時間切れになった".to_owned()),
        Ok(o) => Some(clean(first_line(&o.stderr), 200)),
        Err(e) => Some(clean(e.message(), 200)),
    };
    let mut audit_detail = json!({
        "pr": pr, "head": head, "method": method.name(), "mirror": allow_mirror, "error": error,
        "seen": seen.as_ref().map_or_else(|e| json!({"error": e.message()}), Clone::clone),
    });
    if let Some(orig) = &approved_head
        && orig != head
    {
        audit_detail["approved_head"] = json!(orig);
    }
    store.audit(now, Some(&repo.key), "merge", audit_detail)?;
    let merged = seen
        .as_ref()
        .ok()
        .filter(|v| v["state"] == "MERGED")
        .map(|v| v["mergeCommit"]["oid"].as_str().map(ToOwned::to_owned));
    if let Some(sha) = merged {
        repo.update_circuit(|c| c.merge_breaker.succeed())?;
        if !allow_mirror {
            let _ = repo.update_branch_updates(|map| {
                map.remove(&pr);
            });
        }
        if let Some(request) = request {
            let url = seen
                .ok()
                .and_then(|v| v["url"].as_str().map(ToOwned::to_owned));
            let e = merged_event(&repo.key, &request, sha.as_deref(), url);
            let mut meta = serde_json::Map::new();
            meta.insert("method".to_owned(), json!(method.name()));
            meta.insert("head".to_owned(), json!(head));
            meta.insert("mechanical".to_owned(), json!(true));
            if let Some(orig) = &approved_head
                && orig != head
            {
                meta.insert("approved_head".to_owned(), json!(orig));
            }
            lines.push(emit_with_meta(store, repo, e, &meta, now)?.summary);
        } else {
            let mut rec = DecisionRecord::new(
                "merge_succeeded",
                DecisionPhase::Merge,
                format!("#{pr} を機械 merge した (mirror)"),
            )
            .pr(pr)
            .meta_str("method", method.name())
            .meta_str("head", head)
            .meta_bool("mirror", true)
            .meta_bool("mechanical", true);
            if let Some(s) = &sha {
                rec = rec.meta_str("merge_sha", s);
            }
            audit_decision(store, now, &repo.key, &rec)?;
            lines.push(format!(
                "{name} #{pr} を merge した{} (mirror)",
                sha.as_deref()
                    .map_or_else(String::new, |s| format!(" ({})", crate::model::short(s)))
            ));
        }
        if let Some(m) = mirror_cfg.filter(|m| m.enabled) {
            let label = MirrorKind::Merge.label_name(&m.label_prefix);
            match mirror::remove_label(r, &repo.key, pr, &label) {
                Ok(true) => {
                    store.audit(
                        now,
                        Some(&repo.key),
                        "mirror-label-remove",
                        json!({"pr": pr, "label": label}),
                    )?;
                }
                Ok(false) => {}
                Err(err) => {
                    store.audit(
                        now,
                        Some(&repo.key),
                        "mirror-label-error",
                        json!({"op": "remove", "pr": pr, "label": label, "error": err}),
                    )?;
                }
            }
        }
        return Ok(());
    }
    let error = error.unwrap_or_else(|| {
        "gh pr merge は通ったが、まだ merge されていない (merge queue か auto-merge の repo)"
            .to_owned()
    });
    lines.push(format!("{name} #{pr}: merge できなかった ({error})"));
    let opened =
        repo.update_circuit(|c| c.merge_breaker.fail(&fingerprint(&error), &error, now))?;
    let (fail_ids, fail_callers) = request.as_ref().map_or_else(Default::default, |m| {
        (m.intent_ids.clone(), m.callers.clone())
    });
    audit_decision(
        store,
        now,
        &repo.key,
        &DecisionRecord::new("merge_failed", DecisionPhase::Error, &error)
            .pr(pr)
            .intent_ids(fail_ids)
            .callers(fail_callers)
            .meta_str("head", head)
            .meta_str("method", method.name())
            .meta_bool("breaker_opened", opened),
    )?;
    if opened {
        let why = format!("#{pr} の merge が続けて失敗したので、merge を止めた ({error})");
        let e = escalation(&fresh, Some(pr), &why, after_repair(&repo.key));
        lines.push(emit(store, repo, e, now)?.summary);
    }
    Ok(())
}

/// 未追従の非 fork PR に対し、GitHub `PUT /repos/{owner}/{repo}/pulls/{pr}/update-branch` を
/// `expected_head_sha` つきで実行し、write-ahead 永続記録と監査ログを残す。
#[expect(
    clippy::too_many_arguments,
    reason = "1 か所からだけ、行う事柄をそのまま渡す"
)]
fn update_branch(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    mirror_cfg: Option<&MirrorConfig>,
    pr: u64,
    approved_head: &str,
    expected_head: &str,
    base_ref: &str,
    base_oid: Option<&str>,
    attempt: u32,
    max_attempts: u32,
    intent_ids: &[String],
    targets: &[CallerInfo],
    now: Timestamp,
    lines: &mut Vec<String>,
) -> Result<()> {
    let fresh = repo.load(store, now)?;
    let request = fresh.pending_merges().into_iter().find(|m| {
        m.pr == pr && m.head == approved_head && fresh.effective_head(m) == expected_head
    });
    let is_mirror_only = request.is_none()
        && !intent_ids.is_empty()
        && intent_ids.iter().all(|id| is_mirror_intent_id(id));
    let allow_mirror = is_mirror_only && mirror_cfg.is_some_and(|m| m.enabled);
    if fresh.circuit.paused
        || fresh.circuit.merge_breaker.open
        || (request.is_none() && !allow_mirror)
    {
        lines.push(format!(
            "{} #{pr}: update-branch の直前に止められたか取り消されたので、実行しない",
            repo.key
        ));
        return Ok(());
    }
    // 実行直後に落ちても次回ゼロトラスト検証できるよう、API 呼び出し前に write-ahead で控える
    let prev_rec = repo.update_branch_updates(|map| {
        let prev = map.get(&pr).cloned();
        let entry = match map.get(&pr).filter(|u| u.approved_head == approved_head) {
            Some(cur) => BranchUpdateRecord {
                attempts: cur.attempts.saturating_add(1),
                last_updated_at: now,
                pending_from_head: Some(expected_head.to_owned()),
                new_head_seen_at: None,
                target_base_oid: base_oid.map(ToOwned::to_owned),
                ..cur.clone()
            },
            None => BranchUpdateRecord {
                pr,
                approved_head: approved_head.to_owned(),
                accepted_head: expected_head.to_owned(),
                head_chain: vec![expected_head.to_owned()],
                attempts: 1,
                last_updated_at: now,
                pending_from_head: Some(expected_head.to_owned()),
                new_head_seen_at: None,
                target_base_oid: base_oid.map(ToOwned::to_owned),
            },
        };
        map.insert(pr, entry);
        prev
    })?;
    let restore = |repo: &RepoStore, prev: Option<BranchUpdateRecord>| -> Result<()> {
        repo.update_branch_updates(|map| match prev {
            Some(p) => {
                map.insert(pr, p);
            }
            None => {
                map.remove(&pr);
            }
        })
    };

    let ep = format!(
        "repos/{}/{}/pulls/{pr}/update-branch",
        repo.key.owner(),
        repo.key.name()
    );
    let out = r.run(
        &gh_api_cmd(&repo.key)
            .args([
                "--method",
                "PUT",
                &ep,
                "-f",
                &format!("expected_head_sha={expected_head}"),
            ])
            .timeout(API_TIMEOUT),
    );
    let name = repo.key.to_string();
    let (ok, timed_out, raw_msg, short_err) = match &out {
        Ok(o) if o.success() => (true, false, String::new(), None),
        Ok(o) if o.timed_out => (
            false,
            true,
            String::new(),
            Some("gh api update-branch が時間切れになった".to_owned()),
        ),
        Ok(o) => {
            let combined = format!("{} {}", o.stderr, o.stdout);
            let brief = first_line(&o.stderr);
            let brief = if brief.is_empty() {
                first_line(&o.stdout)
            } else {
                brief
            };
            (false, false, combined, Some(clean(brief, 200)))
        }
        Err(e) => {
            let msg = clean(e.message(), 200);
            (false, false, msg.clone(), Some(msg))
        }
    };

    if ok {
        repo.update_circuit(|c| c.merge_breaker.succeed())?;
        store.audit(
            now,
            Some(&repo.key),
            "update-branch",
            json!({
                "pr": pr,
                "approved_head": approved_head,
                "expected_head": expected_head,
                "base_ref": base_ref,
                "base_oid": base_oid,
                "attempt": attempt,
                "max_attempts": max_attempts,
                "ok": true,
            }),
        )?;
        let reason = format!(
            "最新 {} に未追従のため update-branch を実行 (試行 {attempt}/{max_attempts})",
            clean(base_ref, 60)
        );
        let mut rec =
            DecisionRecord::new("update_branch_start", DecisionPhase::UpdateBranch, reason)
                .pr(pr)
                .intent_ids(intent_ids.to_vec())
                .callers(targets.to_vec())
                .meta_str("approved_head", approved_head)
                .meta_str("prev_head", expected_head)
                .meta_str("base_ref", base_ref)
                .meta_u64("attempt", u64::from(attempt))
                .meta_u64("max_attempts", u64::from(max_attempts));
        if let Some(bo) = base_oid {
            rec = rec.meta_str("base_oid", bo);
        }
        audit_decision(store, now, &repo.key, &rec)?;
        lines.push(format!(
            "{name} #{pr}: 最新 {} を取り込むため update-branch を実行した (試行 {attempt}/{max_attempts}・head {})",
            clean(base_ref, 60),
            short(expected_head)
        ));
        return Ok(());
    }
    if timed_out {
        // GitHub 側で受理された可能性があるため write-ahead 記録を残して次回の観測で判定する
        store.audit(
            now,
            Some(&repo.key),
            "update-branch",
            json!({
                "pr": pr,
                "approved_head": approved_head,
                "expected_head": expected_head,
                "base_ref": base_ref,
                "base_oid": base_oid,
                "attempt": attempt,
                "max_attempts": max_attempts,
                "ok": false,
                "timed_out": true,
                "error": short_err,
            }),
        )?;
        audit_decision(
            store,
            now,
            &repo.key,
            &DecisionRecord::new(
                "update_branch_start",
                DecisionPhase::UpdateBranch,
                format!(
                    "update-branch の応答が時間切れのため反映を観測 (試行 {attempt}/{max_attempts})"
                ),
            )
            .pr(pr)
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .meta_str("approved_head", approved_head)
            .meta_str("prev_head", expected_head)
            .meta_str("base_ref", base_ref)
            .meta_u64("attempt", u64::from(attempt))
            .meta_u64("max_attempts", u64::from(max_attempts))
            .meta_bool("timed_out", true),
        )?;
        lines.push(format!(
            "{name} #{pr}: update-branch の応答が時間切れになった (反映を観測する)"
        ));
        return Ok(());
    }

    let err_text = short_err.unwrap_or_else(|| "update-branch に失敗した".to_owned());
    if is_update_branch_conflict(&raw_msg) {
        // 競合 (HTTP 422 等) は遮断器を誤発火させず needs-fix で元会話へ返す
        let _ = repo.update_branch_updates(|map| {
            map.remove(&pr);
        });
        store.audit(
            now,
            Some(&repo.key),
            "update-branch",
            json!({
                "pr": pr,
                "approved_head": approved_head,
                "expected_head": expected_head,
                "base_ref": base_ref,
                "attempt": attempt,
                "ok": false,
                "kind": "conflict",
                "error": err_text,
            }),
        )?;
        audit_decision(
            store,
            now,
            &repo.key,
            &DecisionRecord::new(
                "update_branch_conflict",
                DecisionPhase::Error,
                format!("最新 {} の取り込みで競合が発生", clean(base_ref, 60)),
            )
            .pr(pr)
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .message(&err_text)
            .meta_str("approved_head", approved_head)
            .meta_str("prev_head", expected_head)
            .meta_str("base_ref", base_ref)
            .meta_u64("attempt", u64::from(attempt))
            .meta_u64("max_attempts", u64::from(max_attempts)),
        )?;
        let base_clean = clean(base_ref, 60);
        if allow_mirror {
            if let Some(m) = mirror_cfg.filter(|m| m.enabled) {
                let label = MirrorKind::Merge.label_name(&m.label_prefix);
                let _ = mirror::remove_label(r, &repo.key, pr, &label);
            }
            lines.push(format!(
                "{name} #{pr}: 最新 {base_clean} の取り込みで競合した (mirror)"
            ));
        } else {
            let ev = EventDraft {
                kind: EventKind::NeedsFix,
                pr: Some(pr),
                intent_ids: intent_ids.to_vec(),
                targets: targets.to_vec(),
                summary: format!(
                    "{name} #{pr} は直さないと merge できない: 最新 {base_clean} の取り込みで競合した"
                ),
                detail: Some(format!(
                    "手元で最新 {base_clean} を取り込んで競合を解消して push し、ユーザーに聞き直してから {} を打つ (ほかの PR は待たずに進む)",
                    submit_merge(&repo.key, pr)
                )),
                tag: None,
                url: None,
                merge_sha: None,
            };
            lines.push(emit(store, repo, ev, now)?.summary);
        }
        return Ok(());
    }
    if is_expected_head_mismatch(&raw_msg) {
        // update-branch 直前に別 commit が push された: 遮断器は開かずロールバックし、次回観測で stale-approval 判定する
        restore(repo, prev_rec)?;
        store.audit(
            now,
            Some(&repo.key),
            "update-branch",
            json!({
                "pr": pr,
                "approved_head": approved_head,
                "expected_head": expected_head,
                "base_ref": base_ref,
                "attempt": attempt,
                "ok": false,
                "kind": "head-mismatch",
                "error": err_text,
            }),
        )?;
        audit_decision(
            store,
            now,
            &repo.key,
            &DecisionRecord::new(
                "update_branch_head_mismatch",
                DecisionPhase::UpdateBranch,
                "update-branch 直前に head が替わっていたため見送り (次回観測で検証)",
            )
            .pr(pr)
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .message(&err_text)
            .meta_str("prev_head", expected_head)
            .meta_str("base_ref", base_ref)
            .meta_u64("attempt", u64::from(attempt)),
        )?;
        lines.push(format!(
            "{name} #{pr}: update-branch 直前に head が替わっていたため見送った (次の観測で確認する)"
        ));
        return Ok(());
    }

    // 権限不足・予期せぬ API 失敗: 試行回数はロールバックし、既存の merge 遮断器設計に整合させる
    restore(repo, prev_rec)?;
    store.audit(
        now,
        Some(&repo.key),
        "update-branch",
        json!({
            "pr": pr,
            "approved_head": approved_head,
            "expected_head": expected_head,
            "base_ref": base_ref,
            "attempt": attempt,
            "ok": false,
            "kind": "error",
            "error": err_text,
        }),
    )?;
    lines.push(format!(
        "{name} #{pr}: update-branch に失敗した ({err_text})"
    ));
    let opened = repo.update_circuit(|c| {
        c.merge_breaker
            .fail(&fingerprint(&err_text), &err_text, now)
    })?;
    audit_decision(
        store,
        now,
        &repo.key,
        &DecisionRecord::new("update_branch_failed", DecisionPhase::Error, &err_text)
            .pr(pr)
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .meta_str("prev_head", expected_head)
            .meta_str("base_ref", base_ref)
            .meta_u64("attempt", u64::from(attempt))
            .meta_u64("max_attempts", u64::from(max_attempts))
            .meta_bool("breaker_opened", opened),
    )?;
    if opened {
        let why =
            format!("#{pr} の update-branch が続けて失敗したので、merge を止めた ({err_text})");
        let e = escalation(&fresh, Some(pr), &why, after_repair(&repo.key));
        lines.push(emit(store, repo, e, now)?.summary);
    }
    Ok(())
}

/// ゼロトラスト検証を通過した自動 `update-branch` 後の新 `head` を永続化し、監査ログへ記録する。
#[expect(
    clippy::too_many_arguments,
    reason = "1 か所からだけ、検証済みの組をそのまま渡す"
)]
fn accept_updated_head(
    store: &Store,
    repo: &RepoStore,
    pr: u64,
    approved_head: &str,
    prev_head: &str,
    new_head: &str,
    base_parent: &str,
    intent_ids: &[String],
    callers: &[CallerInfo],
    seen_at: Timestamp,
    lines: &mut Vec<String>,
) -> Result<()> {
    let updated = repo.update_branch_updates(|map| {
        let rec = map.get_mut(&pr)?;
        if rec.approved_head != approved_head
            || rec.accepted_head != prev_head
            || rec.pending_from_head.as_deref() != Some(prev_head)
        {
            return None;
        }
        rec.accepted_head = new_head.to_owned();
        if rec.head_chain.last().map(String::as_str) != Some(new_head) {
            rec.head_chain.push(new_head.to_owned());
        }
        rec.pending_from_head = None;
        rec.new_head_seen_at = Some(seen_at);
        Some(rec.clone())
    })?;
    let Some(rec) = updated else {
        return Ok(());
    };
    store.audit(
        seen_at,
        Some(&repo.key),
        "update-branch-accepted",
        json!({
            "pr": pr,
            "approved_head": rec.approved_head,
            "prev_head": prev_head,
            "new_head": rec.accepted_head,
            "base_parent": base_parent,
            "attempts": rec.attempts,
            "head_chain": rec.head_chain,
        }),
    )?;
    audit_decision(
        store,
        seen_at,
        &repo.key,
        &DecisionRecord::new(
            "update_branch_verified",
            DecisionPhase::UpdateBranch,
            format!(
                "自動 update-branch の新 head ({} → {}) が 4 条件検証を通過し承認を引き継いだ (試行 {} 回)",
                short(prev_head),
                short(new_head),
                rec.attempts
            ),
        )
        .pr(pr)
        .intent_ids(intent_ids.to_vec())
        .callers(callers.to_vec())
        .meta_str("approved_head", &rec.approved_head)
        .meta_str("prev_head", prev_head)
        .meta_str("new_head", &rec.accepted_head)
        .meta_str("base_parent", base_parent)
        .meta_u64("attempt", u64::from(rec.attempts)),
    )?;
    lines.push(format!(
        "{} #{pr}: 自動 update-branch の新 head を検証して承認を引き継いだ ({} → {}・試行 {} 回)",
        repo.key,
        short(prev_head),
        short(new_head),
        rec.attempts
    ));
    Ok(())
}

fn is_update_branch_conflict(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("merge conflict") || lower.contains("conflict")
}

fn is_expected_head_mismatch(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("expected head sha")
        || lower.contains("expected_head_sha")
        || lower.contains("didn't match current head")
        || lower.contains("head branch was modified")
}

/// 版上げ PR または bot release PR を `--match-head-commit` つきで機械 merge する。
#[expect(
    clippy::too_many_arguments,
    reason = "1 か所からだけ、行う事柄をそのまま渡す"
)]
fn merge_release_pr(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    pr: u64,
    head: &str,
    method: MergeMethod,
    kind: &str,
    intent_ids: &[String],
    targets: &[CallerInfo],
    now: Timestamp,
    lines: &mut Vec<String>,
) -> Result<()> {
    let fresh = repo.load(store, now)?;
    let pending: BTreeSet<String> = fresh.pending_releases().into_iter().map(|q| q.id).collect();
    if fresh.circuit.paused
        || fresh.circuit.release_breaker.open
        || !intent_ids
            .iter()
            .any(|i| pending.contains(i) || is_mirror_intent_id(i))
    {
        lines.push(format!(
            "{} #{pr}: release PR の merge 直前に止められたか取り消されたので、merge しない",
            repo.key
        ));
        return Ok(());
    }
    let name = repo.key.to_string();
    let out = r.run(
        &Cmd::new("gh")
            .args([
                "pr",
                "merge",
                &pr.to_string(),
                "--repo",
                &name,
                &format!("--{}", method.name()),
                "--match-head-commit",
                head,
            ])
            .timeout(MERGE_TIMEOUT),
    );
    let seen = view_pr(r, &repo.key, pr);
    let error = match &out {
        Ok(o) if o.success() => None,
        Ok(o) if o.timed_out => Some("gh pr merge が時間切れになった".to_owned()),
        Ok(o) => Some(clean(first_line(&o.stderr), 200)),
        Err(e) => Some(clean(e.message(), 200)),
    };
    store.audit(
        now,
        Some(&repo.key),
        "release-pr-merge",
        json!({
            "kind": kind, "pr": pr, "head": head, "method": method.name(), "error": error,
            "seen": seen.as_ref().map_or_else(|e| json!({"error": e.message()}), Clone::clone),
        }),
    )?;
    if seen.as_ref().is_ok_and(|v| v["state"] == "MERGED") {
        repo.update_circuit(|c| c.release_breaker.succeed())?;
        audit_decision(
            store,
            now,
            &repo.key,
            &DecisionRecord::new(
                "release_pr_merged",
                DecisionPhase::Release,
                format!("{kind} PR #{pr} を自動 merge した"),
            )
            .pr(pr)
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .meta_str("strategy", kind)
            .meta_str("head", head)
            .meta_str("method", method.name()),
        )?;
        lines.push(format!("{name} #{pr}: {kind} の PR を機械 merge した"));
        return Ok(());
    }
    let error = error.unwrap_or_else(|| {
        "gh pr merge は通ったが、まだ merge されていない (merge queue か auto-merge の repo)"
            .to_owned()
    });
    lines.push(format!(
        "{name} #{pr}: {kind} の merge に失敗した ({error})"
    ));
    let opened =
        repo.update_circuit(|c| c.release_breaker.fail(&fingerprint(&error), &error, now))?;
    audit_decision(
        store,
        now,
        &repo.key,
        &DecisionRecord::new("release_pr_merge_failed", DecisionPhase::Error, &error)
            .pr(pr)
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .meta_str("strategy", kind)
            .meta_str("head", head)
            .meta_str("method", method.name())
            .meta_bool("breaker_opened", opened),
    )?;
    if opened {
        let why =
            format!("{kind} PR #{pr} の merge が続けて失敗したので、release を止めた ({error})");
        let mut e = escalation(&fresh, Some(pr), &why, after_repair(&repo.key));
        if !targets.is_empty() {
            e.targets = targets.to_vec();
        }
        lines.push(emit(store, repo, e, now)?.summary);
    }
    Ok(())
}

/// 既定 branch の `commit` を指す注釈つきタグを作成し、完了を確認する (force push はしない)。
#[expect(
    clippy::too_many_arguments,
    reason = "1 か所からだけ、行う事柄をそのまま渡す"
)]
fn create_tag(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    mirror_cfg: Option<&MirrorConfig>,
    tag: &str,
    commit: &str,
    intent_ids: &[String],
    targets: &[CallerInfo],
    release_workflow: Option<&str>,
    repo_url: &str,
    now: Timestamp,
    lines: &mut Vec<String>,
) -> Result<bool> {
    let fresh = repo.load(store, now)?;
    let pending: Vec<_> = fresh
        .pending_releases()
        .into_iter()
        .filter(|q| intent_ids.contains(&q.id))
        .collect();
    let has_mirror = intent_ids.iter().any(|id| is_mirror_intent_id(id));
    if fresh.circuit.paused
        || fresh.circuit.release_breaker.open
        || (pending.is_empty() && !has_mirror)
    {
        lines.push(format!(
            "{}: タグ {tag} 作成の直前に止められたか取り消されたので、作成しない",
            repo.key
        ));
        return Ok(false);
    }
    let outcome = create_annotated_tag(r, &repo.key, tag, commit);
    store.audit(
        now,
        Some(&repo.key),
        "create-tag",
        json!({
            "tag": tag,
            "commit": commit,
            "ok": outcome.is_ok(),
            "error": outcome.as_ref().err(),
        }),
    )?;
    match outcome {
        Ok(already_existed) => {
            repo.update_circuit(|c| c.release_breaker.succeed())?;
            let req_prs: Vec<u64> = pending
                .iter()
                .flat_map(|q| q.requires.iter().copied())
                .collect::<BTreeSet<u64>>()
                .into_iter()
                .collect();
            audit_decision(
                store,
                now,
                &repo.key,
                &DecisionRecord::new(
                    "release_tag_created",
                    DecisionPhase::Release,
                    format!(
                        "タグ {tag} を{} ({})",
                        if already_existed {
                            "確認 (作成済み)"
                        } else {
                            "作成"
                        },
                        crate::model::short(commit)
                    ),
                )
                .prs(req_prs)
                .intent_ids(intent_ids.to_vec())
                .callers(targets.to_vec())
                .meta_str("tag", tag)
                .meta_str("commit", commit)
                .meta_bool("already_existed", already_existed),
            )?;
            lines.push(format!(
                "{}: タグ {tag} を{} ({})",
                repo.key,
                if already_existed {
                    "確認した (同じ commit で作成済み)"
                } else {
                    "作成した"
                },
                crate::model::short(commit)
            ));
            // release_workflow が無ければ全対象 PR を含む commit に打てたので即通知する
            if release_workflow.is_none() {
                let url = (!repo_url.is_empty()).then(|| format!("{repo_url}/releases/tag/{tag}"));
                let mut released_prs: BTreeSet<u64> = BTreeSet::new();
                for q in &pending {
                    released_prs.extend(q.requires.iter().copied());
                    let ev = EventDraft {
                        kind: EventKind::Released,
                        pr: None,
                        intent_ids: vec![q.id.clone()],
                        targets: vec![q.caller.clone()],
                        summary: format!(
                            "{} を {tag} で release した ({} を含む)",
                            repo.key,
                            numbers(&q.requires)
                        ),
                        detail: None,
                        tag: Some(tag.to_owned()),
                        url: url.clone(),
                        merge_sha: None,
                    };
                    lines.push(emit(store, repo, ev, now)?.summary);
                }
                for id in intent_ids {
                    if let Some(pr_num) = id
                        .strip_prefix("mirror:release:")
                        .and_then(|rest| rest.rsplit_once(':'))
                        .and_then(|(_, n)| n.parse::<u64>().ok())
                    {
                        released_prs.insert(pr_num);
                    }
                }
                if let Some(m) = mirror_cfg.filter(|m| m.enabled) {
                    let labels = [
                        MirrorKind::ReleaseTrain.label_name(&m.label_prefix),
                        MirrorKind::ReleaseNow.label_name(&m.label_prefix),
                        MirrorKind::Merge.label_name(&m.label_prefix),
                    ];
                    for pr_num in released_prs {
                        for label in &labels {
                            match mirror::remove_label(r, &repo.key, pr_num, label) {
                                Ok(true) => {
                                    store.audit(
                                        now,
                                        Some(&repo.key),
                                        "mirror-label-remove",
                                        json!({"pr": pr_num, "label": label}),
                                    )?;
                                }
                                Ok(false) => {}
                                Err(err) => {
                                    store.audit(
                                        now,
                                        Some(&repo.key),
                                        "mirror-label-error",
                                        json!({"op": "remove", "pr": pr_num, "label": label, "error": err}),
                                    )?;
                                }
                            }
                        }
                    }
                }
            }
            Ok(true)
        }
        Err(err) => {
            lines.push(format!(
                "{}: タグ {tag} を作成できなかった ({err})",
                repo.key
            ));
            let protected = is_tag_protection_error(&err);
            let opened = if protected {
                repo.update_circuit(|c| c.release_breaker.trip(&err, now))?;
                true
            } else {
                repo.update_circuit(|c| c.release_breaker.fail(&fingerprint(&err), &err, now))?
            };
            audit_decision(
                store,
                now,
                &repo.key,
                &DecisionRecord::new("release_tag_failed", DecisionPhase::Error, &err)
                    .intent_ids(intent_ids.to_vec())
                    .callers(targets.to_vec())
                    .meta_str("tag", tag)
                    .meta_str("commit", commit)
                    .meta_bool("protected", protected)
                    .meta_bool("breaker_opened", opened),
            )?;
            if opened {
                let why = if protected {
                    format!("タグ保護ルール等により {tag} を作成できないため停止した ({err})")
                } else {
                    format!("タグ {tag} の作成が続けて失敗したので、release を止めた ({err})")
                };
                let mut e = escalation(&fresh, None, &why, after_repair(&repo.key));
                if !targets.is_empty() {
                    e.targets = targets.to_vec();
                }
                lines.push(emit(store, repo, e, now)?.summary);
            }
            Ok(false)
        }
    }
}

fn gh_api_cmd(repo: &RepoKey) -> Cmd {
    let mut cmd = Cmd::new("gh").args(["api"]);
    if repo.host() != GITHUB {
        cmd = cmd.args(["--hostname", repo.host()]);
    }
    cmd
}

/// 既存タグを確認しつつ、無ければ GitHub REST API で注釈つきタグと `refs/tags/<tag>` を作成する (force push はしない)。
/// 返りの bool は、既に同じ commit を指すタグがあったか (冪等再開)。
fn create_annotated_tag(
    r: &dyn Runner,
    repo: &RepoKey,
    tag: &str,
    commit: &str,
) -> std::result::Result<bool, String> {
    if let Some(existing) = lookup_tag_commit(r, repo, tag)? {
        if existing == commit {
            return Ok(true);
        }
        return Err(format!(
            "タグ {tag} は既に別の commit ({}) を指している",
            crate::model::short(&existing)
        ));
    }
    // 1. 注釈つきタグの git object を作成
    let tags_ep = format!("repos/{}/{}/git/tags", repo.owner(), repo.name());
    let tag_obj = r
        .run(
            &gh_api_cmd(repo)
                .args([
                    "--method",
                    "POST",
                    &tags_ep,
                    "-f",
                    &format!("tag={tag}"),
                    "-f",
                    &format!("message=Release {tag}"),
                    "-f",
                    &format!("object={commit}"),
                    "-f",
                    "type=commit",
                ])
                .timeout(API_TIMEOUT),
        )
        .map_err(|e| clean(e.message(), 200))?;
    if !tag_obj.success() {
        return Err(if tag_obj.timed_out {
            "gh api git/tags が時間切れになった".to_owned()
        } else {
            clean(first_line(&tag_obj.stderr), 200)
        });
    }
    let v: Value = serde_json::from_str(tag_obj.stdout.trim())
        .map_err(|e| format!("git/tags の出力を読めません: {e}"))?;
    let tag_sha = v["sha"]
        .as_str()
        .filter(|s| is_full_sha(s))
        .ok_or_else(|| "git/tags の出力に sha がありません".to_owned())?;
    // 2. refs/tags/<tag> を作成 (POST のみ。PATCH/force はしない)
    let refs_ep = format!("repos/{}/{}/git/refs", repo.owner(), repo.name());
    let created = r
        .run(
            &gh_api_cmd(repo)
                .args([
                    "--method",
                    "POST",
                    &refs_ep,
                    "-f",
                    &format!("ref=refs/tags/{tag}"),
                    "-f",
                    &format!("sha={tag_sha}"),
                ])
                .timeout(API_TIMEOUT),
        )
        .map_err(|e| clean(e.message(), 200))?;
    if created.success() {
        return Ok(false);
    }
    let err_msg = if created.timed_out {
        "gh api git/refs が時間切れになった".to_owned()
    } else {
        clean(first_line(&created.stderr), 200)
    };
    // 競合や時間切れで実際には作られていた場合、同じ commit を指していれば冪等成功
    if let Ok(Some(existing)) = lookup_tag_commit(r, repo, tag) {
        if existing == commit {
            return Ok(true);
        }
        return Err(format!(
            "タグ {tag} は別の commit ({}) を指している",
            crate::model::short(&existing)
        ));
    }
    Err(err_msg)
}

/// `refs/tags/<tag>` の指す commit SHA を取得 (無ければ None)。
fn lookup_tag_commit(
    r: &dyn Runner,
    repo: &RepoKey,
    tag: &str,
) -> std::result::Result<Option<String>, String> {
    let ep = format!("repos/{}/{}/git/ref/tags/{tag}", repo.owner(), repo.name());
    let out = r
        .run(&gh_api_cmd(repo).args([&ep]).timeout(API_TIMEOUT))
        .map_err(|e| clean(e.message(), 200))?;
    if !out.success() {
        if out.timed_out {
            return Err("gh api git/ref/tags が時間切れになった".to_owned());
        }
        let msg = format!("{} {}", out.stderr, out.stdout);
        if msg.contains("404") || msg.contains("Not Found") {
            return Ok(None);
        }
        return Err(clean(first_line(&out.stderr), 200));
    }
    let v: Value = serde_json::from_str(out.stdout.trim())
        .map_err(|e| format!("git/ref/tags の出力を読めません: {e}"))?;
    let obj_type = v["object"]["type"].as_str().unwrap_or_default();
    let sha = v["object"]["sha"]
        .as_str()
        .filter(|s| is_full_sha(s))
        .ok_or_else(|| "git/ref/tags の出力に object.sha がありません".to_owned())?;
    if obj_type == "commit" {
        return Ok(Some(sha.to_owned()));
    }
    if obj_type == "tag" {
        let tag_ep = format!("repos/{}/{}/git/tags/{sha}", repo.owner(), repo.name());
        let tout = r
            .run(&gh_api_cmd(repo).args([&tag_ep]).timeout(API_TIMEOUT))
            .map_err(|e| clean(e.message(), 200))?;
        if !tout.success() {
            return Err(clean(first_line(&tout.stderr), 200));
        }
        let tv: Value = serde_json::from_str(tout.stdout.trim())
            .map_err(|e| format!("git/tags/<sha> の出力を読めません: {e}"))?;
        let target = tv["object"]["sha"]
            .as_str()
            .filter(|s| is_full_sha(s))
            .ok_or_else(|| "git/tags/<sha> の出力に object.sha がありません".to_owned())?;
        return Ok(Some(target.to_owned()));
    }
    Err(format!("想定外のタグ参照種別: {obj_type}"))
}

fn is_tag_protection_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("protected")
        || lower.contains("rule violation")
        || lower.contains("repository rule")
        || lower.contains("403")
}

/// `strategy = "workflow-dispatch"`: 先に release lease に起動済みを記録してから `gh workflow run` を 1 回だけ起動する。
#[expect(
    clippy::too_many_arguments,
    reason = "1 か所からだけ、行う事柄をそのまま渡す"
)]
fn dispatch_workflow(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    workflow: &str,
    git_ref: &str,
    head_oid: &str,
    intent_ids: &[String],
    targets: &[CallerInfo],
    now: Timestamp,
    lines: &mut Vec<String>,
) -> Result<()> {
    let fresh = repo.load(store, now)?;
    let pending: BTreeSet<String> = fresh.pending_releases().into_iter().map(|q| q.id).collect();
    if fresh.circuit.paused
        || fresh.circuit.release_breaker.open
        || !intent_ids
            .iter()
            .any(|i| pending.contains(i) || is_mirror_intent_id(i))
    {
        lines.push(format!(
            "{}: workflow {workflow} 起動の直前に止められたか取り消されたので、起動しない",
            repo.key
        ));
        return Ok(());
    }
    // 二重発火防止のため、gh workflow run を打つ前に lease.json に起動済みを書く
    let lease = Lease {
        owner: DISPATCH_LEASE_OWNER.to_owned(),
        purpose: LeasePurpose::Release,
        acquired_at: now,
        expires_at: plus(now, LeasePurpose::Release.default_ttl()),
        reason: format!("workflow {workflow} の release を実行中"),
        intent_ids: intent_ids.to_vec(),
        dispatch: Some(DispatchRecord {
            workflow: workflow.to_owned(),
            git_ref: git_ref.to_owned(),
            head_oid: head_oid.to_owned(),
            dispatched_at: now,
        }),
        worker: None,
    };
    match repo.take_lease(lease, now)? {
        Ok(l) => {
            store.audit(now, Some(&repo.key), "lease-take", l.to_json())?;
        }
        Err(cur) => {
            lines.push(format!("{}: {} が先に札を取っていた", repo.key, cur.owner));
            return Ok(());
        }
    }
    let name = repo.key.to_string();
    let out = r.run(
        &Cmd::new("gh")
            .args([
                "workflow", "run", workflow, "--repo", &name, "--ref", git_ref,
            ])
            .timeout(API_TIMEOUT),
    );
    let (ok, timed_out, error) = match &out {
        Ok(o) if o.success() => (true, false, None),
        Ok(o) if o.timed_out => (
            false,
            true,
            Some("gh workflow run が時間切れになった".to_owned()),
        ),
        Ok(o) => (false, false, Some(clean(first_line(&o.stderr), 200))),
        Err(e) => (false, false, Some(clean(e.message(), 200))),
    };
    store.audit(
        now,
        Some(&repo.key),
        "workflow-dispatch",
        json!({
            "workflow": workflow,
            "ref": git_ref,
            "head_oid": head_oid,
            "ok": ok,
            "timed_out": timed_out,
            "error": error,
        }),
    )?;
    if ok {
        repo.update_circuit(|c| c.release_breaker.succeed())?;
        audit_decision(
            store,
            now,
            &repo.key,
            &DecisionRecord::new(
                "release_workflow_dispatched",
                DecisionPhase::Release,
                format!("release workflow {workflow} (--ref {git_ref}) を起動した"),
            )
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .meta_str("workflow", workflow)
            .meta_str("base_ref", git_ref)
            .meta_str("head", head_oid)
            .meta_str("strategy", "workflow-dispatch"),
        )?;
        lines.push(format!(
            "{name}: release workflow {workflow} (--ref {git_ref}) を起動した"
        ));
        return Ok(());
    }
    if timed_out {
        // GitHub 側で起動された可能性があるため、二重発火防止のため札は残して完了観測へ任せる
        audit_decision(
            store,
            now,
            &repo.key,
            &DecisionRecord::new(
                "release_workflow_dispatched",
                DecisionPhase::Release,
                format!("workflow {workflow} の起動応答が時間切れ (完了を観測する)"),
            )
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .meta_str("workflow", workflow)
            .meta_str("base_ref", git_ref)
            .meta_str("head", head_oid)
            .meta_bool("timed_out", true),
        )?;
        lines.push(format!(
            "{name}: workflow {workflow} の起動応答が時間切れ (二重起動を防ぐため完了を観測する)"
        ));
        return Ok(());
    }
    // 明確に起動失敗したときだけ札を外して遮断器に計上する
    repo.drop_lease()?;
    let err = error.unwrap_or_else(|| "gh workflow run が失敗した".to_owned());
    lines.push(format!(
        "{name}: workflow {workflow} を起動できなかった ({err})"
    ));
    let opened = repo.update_circuit(|c| c.release_breaker.fail(&fingerprint(&err), &err, now))?;
    audit_decision(
        store,
        now,
        &repo.key,
        &DecisionRecord::new("release_workflow_failed", DecisionPhase::Error, &err)
            .intent_ids(intent_ids.to_vec())
            .callers(targets.to_vec())
            .meta_str("workflow", workflow)
            .meta_str("base_ref", git_ref)
            .meta_bool("breaker_opened", opened),
    )?;
    if opened {
        let why = format!(
            "release workflow {workflow} の起動が続けて失敗したので、release を止めた ({err})"
        );
        let mut e = escalation(&fresh, None, &why, after_repair(&repo.key));
        if !targets.is_empty() {
            e.targets = targets.to_vec();
        }
        lines.push(emit(store, repo, e, now)?.summary);
    }
    Ok(())
}

/// PR の今 (`gh pr view`)。merge の直後は GitHub の写しが遅れることがあるので、開いたままなら少し待って見直す。
fn view_pr(r: &dyn Runner, repo: &RepoKey, pr: u64) -> Result<Value> {
    let mut seen = look_pr(r, repo, pr)?;
    for _ in 0..2 {
        if seen["state"] != "OPEN" {
            break;
        }
        r.sleep(Duration::from_secs(1));
        seen = look_pr(r, repo, pr)?;
    }
    Ok(seen)
}

/// `gh pr view` を 1 回打つ (番号・状態・head・URL・merge の commit)。
pub fn look_pr(r: &dyn Runner, repo: &RepoKey, pr: u64) -> Result<Value> {
    let out = r.run(
        &Cmd::new("gh")
            .args([
                "pr",
                "view",
                &pr.to_string(),
                "--repo",
                &repo.to_string(),
                "--json",
                "number,state,headRefOid,url,mergeCommit",
            ])
            .timeout(VIEW_TIMEOUT),
    )?;
    if !out.success() {
        return Err(Error::failure(format!(
            "gh pr view {pr} --repo {repo} が落ちました: {}",
            if out.timed_out {
                "時間切れ".to_owned()
            } else {
                clean(first_line(&out.stderr), 200)
            }
        )));
    }
    let v: Value = serde_json::from_str(out.stdout.trim())
        .map_err(|e| Error::failure(format!("gh pr view の出力を読めません: {e}")))?;
    if v["headRefOid"].as_str().is_some_and(is_full_sha) {
        Ok(v)
    } else {
        Err(Error::failure(
            "gh pr view の出力に headRefOid がありません",
        ))
    }
}

/// 失敗の文から、数 (番号・時間) と commit の hash を除いたもの (違う PR の同じ失敗を、同じ失敗とみる)。
pub(crate) fn fingerprint(error: &str) -> String {
    error
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let hash = w.len() >= 7 && w.bytes().all(|b| b.is_ascii_hexdigit());
            if hash || w.starts_with(|c: char| c.is_ascii_digit()) {
                "#".to_owned()
            } else {
                w.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// まだ誰にも届けていない知らせがあるか。
fn undelivered(repo: &RepoStore, events: &[OutboxEvent], now: Timestamp) -> Result<bool> {
    for ev in events.iter().filter(|e| recent(e, now)) {
        for t in &ev.targets {
            if repo.files.acks(&t.key())?.get(&ev.id).is_none() {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn recent(ev: &OutboxEvent, now: Timestamp) -> bool {
    now.secs - ev.at.secs <= PUSH_SECS
}

/// 届けていない知らせを、宛先ごとに 1 回だけ届ける。`pjp mq wait` で待っている宛先には送らない (待っている方が読む)。hc・Orca の
/// 端末の宛先には、その端末でエージェントが動いているときだけ文を送る (ターンの途中・確認待ちなら [`MID_TURN_SECS`] まで控え、次の回に
/// 見直す)。送れなければ控えて、読む側に任せる。
pub fn deliver(r: &dyn Runner, store: &Store, repo: &RepoStore) -> Result<Vec<String>> {
    let now = r.now()?;
    let mut lines = Vec::new();
    let (events, _) = repo.files.events(None)?;
    for ev in events.iter().filter(|e| recent(e, now)) {
        for target in &ev.targets {
            let dest = target.key();
            if repo.files.acks(&dest)?.get(&ev.id).is_some()
                || store
                    .live_waiters()
                    .contains(&pjp_hc_child::mqbox::dest_hash(&dest))
            {
                continue;
            }
            if !turn_is_live(ev, repo.files.lease()?.as_ref(), now) {
                settle(repo, &dest, &ev.id, AckState::Read, "番が過ぎた", now)?;
                continue;
            }
            if is_self_target(r, target) {
                // 会話が自分で打った tick・submit: 自分の端末には送らず、出力で知らせる
                if settle(repo, &dest, &ev.id, AckState::Read, "tick", now)? {
                    lines.push(format!("この会話へ: {}", message(ev)));
                }
                continue;
            }
            let ready = if target.via == "orca" {
                let checked = orca_terminal_of(r, target);
                if now.secs - ev.at.secs < MID_TURN_SECS
                    && checked.as_ref().is_ok_and(|o| o.mid_turn)
                {
                    continue;
                }
                checked.map(TargetReady::Orca)
            } else {
                let term = terminal_of(r, target);
                if now.secs - ev.at.secs < MID_TURN_SECS && term.as_ref().is_ok_and(mid_turn) {
                    continue;
                }
                term.map(|_| TargetReady::Hc)
            };
            if !settle(repo, &dest, &ev.id, AckState::Sending, "push", now)? {
                continue;
            }
            let pushed = match ready {
                Ok(TargetReady::Orca(orca_target)) => push_orca(r, &orca_target.handle, ev),
                Ok(TargetReady::Hc) => push(r, target, ev),
                Err(why) => Err(why),
            };
            let (state, note) = match pushed {
                Ok(note) => (AckState::Pushed, note),
                Err(why) => (AckState::Failed, why),
            };
            settle(repo, &dest, &ev.id, state, &note, r.now()?)?;
            store.audit(
                now,
                Some(&repo.key),
                "push",
                json!({"event": ev.id, "to": dest, "ok": state == AckState::Pushed, "note": note}),
            )?;
            lines.push(format!(
                "{} へ: {note} ({})",
                target.label(),
                ev.kind.name()
            ));
            if state == AckState::Failed && ev.kind.is_turn() {
                // 番を渡した会話に届かなかった。札を持たせたままにせず、次の回に別の会話へ渡す
                drop_turn(store, repo, ev, now)?;
            }
        }
    }
    Ok(lines)
}

/// 事前状態チェックを通過した送信先の種別。
enum TargetReady {
    Hc,
    Orca(OrcaTarget),
}

/// 事前状態チェックを通過した Orca 送信先端末。
struct OrcaTarget {
    handle: String,
    /// エージェントがターン中・確認待ちか (`working`・`blocked`・`waiting` または `agentWait` あり)。
    mid_turn: bool,
}

/// 番 `ev` の札がまだあれば外す。
fn drop_turn(store: &Store, repo: &RepoStore, ev: &OutboxEvent, now: Timestamp) -> Result<()> {
    if repo.lease()?.is_some_and(|l| l.intent_ids == ev.intent_ids) {
        repo.drop_lease()?;
        store.audit(
            now,
            Some(&repo.key),
            "lease-drop",
            json!({"why": "番の知らせが届かなかった"}),
        )?;
    }
    Ok(())
}

/// 控えを書く。新しく付ける控え ([`AckState::Sending`]・[`AckState::Read`]) は、まだ誰も届けていないときだけ書いて true。送った後の
/// 結果は、いつも書く。
fn settle(
    repo: &RepoStore,
    dest: &str,
    event: &str,
    state: AckState,
    by: &str,
    now: Timestamp,
) -> Result<bool> {
    let held = repo.files.state_lock()?;
    let mut acks = repo.files.acks(dest)?;
    let fresh = matches!(state, AckState::Sending | AckState::Read);
    if fresh && acks.get(event).is_some() {
        return Ok(false);
    }
    acks.set(event, state, now, by);
    repo.files.write_acks(&held, &acks, now)?;
    Ok(true)
}

/// 知らせ 1 件の文 (要旨と、することの行)。
pub fn message(ev: &OutboxEvent) -> String {
    match &ev.detail {
        Some(d) => format!("[pjp mq] {}\n{d}", ev.summary),
        None => format!("[pjp mq] {}", ev.summary),
    }
}

/// 会話が後の手順 (報告・確かめ) で使う値の行: merge の commit の全部の桁・版・URL。
pub fn facts(ev: &OutboxEvent) -> Option<String> {
    let parts: Vec<String> = [
        ev.merge_sha.as_ref().map(|s| format!("merge commit {s}")),
        ev.tag.as_ref().map(|t| format!("版 {t}")),
        ev.url.clone(),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join("・"))
}

/// 知らせの本文 (release 完了時は版や URL の行も添える)。
fn notice_body(ev: &OutboxEvent) -> String {
    let mut text = message(ev);
    // PR の URL は付けない (hook が、子の報告の PR とみて panel の木の漏れを知らせる)
    if ev.kind == EventKind::Released
        && let Some(f) = facts(ev)
    {
        text.push_str(&format!("\n{f}"));
    }
    text
}

/// 端末へ送る文 (hc 用の札つき)。
fn pushed_text(ev: &OutboxEvent) -> String {
    tagged(&notice_body(ev))
}

/// この呼び出し自身の端末宛てか (自分で打った tick・submit は出力で知らせ、自分へ送信しない)。
fn is_self_target(r: &dyn Runner, target: &CallerInfo) -> bool {
    match target.via.as_str() {
        "orca" => {
            orca::active(r)
                && orca::terminal_handle(r).is_some()
                && orca::terminal_handle(r) == target.terminal
        }
        _ => {
            let here = r.env("HC_TERMINAL_ID");
            here.is_some() && here == target.terminal
        }
    }
}

/// Orca の `orca terminal send --text ... --enter` へ渡す 1 行の通知文。
///
/// 複数行 (`detail`・`Released` の `facts`) に含まれる改行を `" / "` で 1 行に畳み、制御文字を除いて 1 回の送信で確実に受理される
/// 形にする (Windows Codex の ConPTY 改行展開・`agy` の複数行貼り付け遅延・旧ホストでの生 PTY 途中送信・`orca.cmd` フォールバック時の
/// 改行切れをまとめて防ぐ)。hc 用の `<hc from="pjp-mq">` 札は付けない。
fn orca_notice_text(ev: &OutboxEvent) -> String {
    notice_body(ev)
        .lines()
        .map(|line| {
            line.chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect::<String>()
        })
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Orca の宛先端末を事前状態チェックする (`orca terminal show` + `orca worktree ps`)。
///
/// - `terminal show`: `connected == true`・`writable == true`・`orphaned != true`・`verdict != "exited"` を確認する
/// - `worktree ps`: `agents[]` で `address == handle` (旧ホスト等で省略時は `paneKey == "<tabId>:<leafId>"`) を照合し、
///   `working` / `blocked` / `waiting` (または `agentWait` あり) を `mid_turn = true` として返す
/// - チケット一致: `target.ticket` が分かっていて、対応 worktree の `displayName` から別チケット ID が読めるなら誤送信を防ぐ
/// - `worktree ps` に該当エージェントが無い場合: `terminal show` の `agentIdentity` も無ければ裸のシェルとみて拒否 (fail-closed) し、
///   `agentIdentity` があれば認識済みエージェント (初回状態報告前・旧ホスト等) とみて `worktreeId` でチケット一致を確認したうえで送る
fn orca_terminal_of(
    r: &dyn Runner,
    target: &CallerInfo,
) -> std::result::Result<OrcaTarget, String> {
    let Some(handle) = target
        .terminal
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err("Orca の端末 handle の無い会話なので送らない".to_owned());
    };
    let orca = Orca::with_timeout(r, ORCA_TIMEOUT).map_err(|e| e.message().to_owned())?;
    let show = orca
        .json(&["terminal", "show", "--terminal", handle])
        .map_err(|e| e.message().to_owned())?;
    let term = &show["terminal"];
    if !term.is_object() {
        return Err("orca terminal show の答えに terminal がありません".to_owned());
    }
    if term["connected"].as_bool() != Some(true) {
        return Err("Orca の端末が未接続のため送らない".to_owned());
    }
    if term["writable"].as_bool() != Some(true) {
        return Err("Orca の端末が書き込み不可のため送らない".to_owned());
    }
    if term["orphaned"].as_bool() == Some(true) {
        return Err("Orca の端末が孤立 (orphaned) しているため送らない".to_owned());
    }
    if term["verdict"].as_str() == Some("exited") {
        return Err("Orca の端末は終了しているため送らない".to_owned());
    }
    let tab_id = term["tabId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let leaf_id = term["leafId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let pane_key = tab_id.zip(leaf_id).map(|(t, l)| format!("{t}:{l}"));
    let worktree_id = term["worktreeId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let has_agent_identity = term["agentIdentity"]
        .as_str()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let has_agent_wait = term.get("agentWait").is_some_and(Value::is_object);

    let ps = orca
        .json(&["worktree", "ps"])
        .map_err(|e| e.message().to_owned())?;
    let worktrees = ps["worktrees"]
        .as_array()
        .ok_or_else(|| "orca worktree ps の答えに worktrees がありません".to_owned())?;

    let matched_agent = find_orca_agent(worktrees, handle, pane_key.as_deref());
    let matched_wt = matched_agent.map(|(wt, _)| wt).or_else(|| {
        let wid = worktree_id?;
        worktrees
            .iter()
            .find(|wt| wt["worktreeId"].as_str().or_else(|| wt["id"].as_str()) == Some(wid))
    });
    if let (Some(want), Some(wt)) = (&target.ticket, matched_wt)
        && let Some(has) = orca::ticket_of_worktree(wt)
        && want != &has
    {
        return Err(format!("Orca の端末の会話が替わっている ({has})"));
    }

    let mid_turn = match matched_agent {
        Some((_, ag)) => orca_agent_mid_turn(ag) || has_agent_wait,
        None if has_agent_identity => has_agent_wait,
        None => {
            return Err(
                "Orca の端末でエージェントが動いていない (agentIdentity・worktree ps のどちらにも該当なし)"
                    .to_owned(),
            );
        }
    };

    Ok(OrcaTarget {
        handle: handle.to_owned(),
        mid_turn,
    })
}

/// `orca worktree ps --json` の `worktrees[]` から対象端末の `(worktree, agent)` を引く。
/// `address` (端末 handle) 一致を優先し、`address` が省略されている場合のみ `paneKey` (`<tabId>:<leafId>`) で照合する。
fn find_orca_agent<'a>(
    worktrees: &'a [Value],
    handle: &str,
    pane_key: Option<&str>,
) -> Option<(&'a Value, &'a Value)> {
    let mut by_pane: Option<(&'a Value, &'a Value)> = None;
    for wt in worktrees {
        for ag in wt["agents"].as_array().into_iter().flatten() {
            let addr = ag["address"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if addr == Some(handle) {
                return Some((wt, ag));
            }
            if by_pane.is_none()
                && addr.is_none()
                && let Some(pk) = pane_key
                && ag["paneKey"].as_str() == Some(pk)
            {
                by_pane = Some((wt, ag));
            }
        }
    }
    by_pane
}

/// `orca worktree ps` のエージェント行がターン中・確認待ちか (`working`・`blocked`・`waiting` または `agentWait` あり)。
fn orca_agent_mid_turn(ag: &Value) -> bool {
    matches!(
        ag["state"].as_str(),
        Some("working" | "blocked" | "waiting")
    ) || ag.get("agentWait").is_some_and(Value::is_object)
}

/// Orca の宛先端末 (`ORCA_TERMINAL_HANDLE`、`orca_terminal_of` で確かめたもの) へ
/// `orca terminal send --terminal <handle> --text <text> --enter --wait-submit 5 --json` で送る。
/// `ORCA_TERMINAL_HANDLE` を持たない hc 常駐 (`pjp mq work`) からも直接呼べる。
fn push_orca(
    r: &dyn Runner,
    handle: &str,
    ev: &OutboxEvent,
) -> std::result::Result<String, String> {
    let orca = Orca::with_timeout(r, ORCA_TIMEOUT).map_err(|e| e.message().to_owned())?;
    let text = orca_notice_text(ev);
    let res = orca
        .try_json(&[
            "terminal",
            "send",
            "--terminal",
            handle,
            "--text",
            &text,
            "--enter",
            "--wait-submit",
            ORCA_WAIT_SUBMIT_SECS,
        ])
        .map_err(|e| format_orca_send_error(&e))?;
    if res["send"]["accepted"].as_bool() == Some(false) {
        let reason = res["send"]["refusedReason"]
            .as_str()
            .unwrap_or("not_accepted");
        return Err(format_orca_refused(reason));
    }
    let prompt = &res["send"]["prompt"];
    let stages = prompt["stages"].as_array();
    let turn_started = stages.is_some_and(|s| s.iter().any(|v| v.as_str() == Some("turn_started")));
    let input_accepted =
        stages.is_some_and(|s| s.iter().any(|v| v.as_str() == Some("input_accepted")));
    let obs = prompt["observation"].as_str();
    let note = if turn_started {
        "Orca で送った (ターン開始を確認)"
    } else if obs == Some("permission") {
        "Orca で送った (確認画面のため開始は未確認)"
    } else if input_accepted {
        "Orca で送った (入力受付済み・開始は未確認)"
    } else {
        "Orca で送った"
    };
    Ok(note.to_owned())
}

fn format_orca_refused(reason: &str) -> String {
    match reason {
        "permission" | "approval-unseen" => {
            format!("確認画面 (permission / trust menu) 表示中のため送らなかった ({reason})")
        }
        "no-agent" => {
            "Orca の端末でエージェントが動いていないため送らなかった (no-agent)".to_owned()
        }
        other => format!("orca terminal send が断った ({other})"),
    }
}

fn format_orca_send_error(err: &JsonError) -> String {
    match err {
        JsonError::TimedOut(_) => format!(
            "orca terminal send が {} 秒で返りません",
            ORCA_TIMEOUT.as_secs()
        ),
        JsonError::Failed(msg) => {
            let detail = msg
                .split_once(" が断った (")
                .and_then(|(_, rest)| rest.strip_suffix(')'));
            if let Some(why) = detail {
                if why.contains("agent_prompt_blocked") {
                    format!("確認画面 (permission / trust menu) 表示中のため送らなかった ({why})")
                } else if matches!(why, "permission" | "approval-unseen" | "no-agent") {
                    format_orca_refused(why)
                } else {
                    format!("orca terminal send が断った ({why})")
                }
            } else {
                msg.clone()
            }
        }
    }
}

/// 宛先の端末の今 (`hc get --json` の答え)。送ってよい端末でなければ、わけ。
fn terminal_of(r: &dyn Runner, target: &CallerInfo) -> std::result::Result<Value, String> {
    let Some(addr) = target.terminal.as_deref() else {
        return Err("hc の端末の無い会話なので送らない".to_owned());
    };
    let hc = Hc::with_timeout(r, HC_TIMEOUT);
    let text = |e: Error| e.message().to_owned();
    hc.require().map_err(text)?;
    let term = hc
        .get(addr)
        .map_err(text)?
        .ok_or_else(|| "端末が無い (閉じた)".to_owned())?;
    // 住所が、別の会話の端末に振り直されていないか
    if let (Some(want), Some(has)) = (&target.ticket, label_of(&term, LABEL_TICKET))
        && want != has
    {
        return Err(format!("端末の会話が替わっている ({has})"));
    }
    match not_typeable(r, &term) {
        Some(why) => Err(why),
        None => Ok(term),
    }
}

/// 端末のエージェントが、ターンの途中か (動いているか、許可や問いの答えを待っている)。様子を報せないエージェントは false。
fn mid_turn(term: &Value) -> bool {
    matches!(
        term["status"]["state"].as_str(),
        Some("working" | "blocked")
    )
}

/// 宛先の端末 ([`terminal_of`] で確かめたもの) へ送る。送れたら入力欄の様子、送れなければわけ。
fn push(
    r: &dyn Runner,
    target: &CallerInfo,
    ev: &OutboxEvent,
) -> std::result::Result<String, String> {
    let addr = target.terminal.as_deref().unwrap_or_default();
    let hc = Hc::with_timeout(r, HC_TIMEOUT).unnamed();
    let text = |e: Error| e.message().to_owned();
    match typing::send(&hc, r, addr, &pushed_text(ev)).map_err(text)? {
        Ok(sent) => Ok(match sent.after {
            After::Taken => "送った".to_owned(),
            After::Stuck => "送ったが、文が入力欄に残っている".to_owned(),
            After::Blocked => "送ったが、確認の画面で止まっている".to_owned(),
            After::Unknown(why) => format!("送った (受け取られたかは確かめられない: {why})"),
        }),
        Err(f) => Err(f.message),
    }
}

#[cfg(test)]
mod tests;
