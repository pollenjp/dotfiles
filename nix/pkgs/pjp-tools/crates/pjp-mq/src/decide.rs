//! 次の 1 手を決める純関数 [`decide`]。GitHub の今 ([`Observation`]) と手元の承認の集まり ([`LocalState`]) と時刻だけを見て、すること
//! ([`Action`]) と見せる写し ([`View`]) を返す。外のコマンドもファイルも触らない (同じ入力なら同じ答えなので、いつ落ちても次の回が続きを決める)。
//!
//! 順番:
//!
//! 0. 止めてある (pause) なら何もしない。生きた占有札があれば、新しい仕事を始めない。期限の切れた札と、GitHub で仕事の済んだ札は外す。
//!    遮断器が開いていれば、その仕事 (merge か release) を始めない
//! 1. 開いている版上げ PR があれば、release の途中とみて、新しい merge と release を始めない (その PR 自身の merge の承認だけは進める)
//! 2. 済んだこと・直すことを知らせる: merge された・閉じた・期限切れ・head が替わった・競合や check の失敗・draft やレビュー待ち・依頼の
//!    PR を全部含む版が出た。ここで終わる依頼は、後ろの PR とまとめの release を待たせない
//! 3. 単独 (`now`) の release: 要る PR が全部 merge されていれば、待たずに始める
//! 4. merge: 進められる承認済みの PR を、承認の順に 1 本 (機械で merge するのは、base が既定の branch の PR だけ)。check を待つ PR は飛ばし、後ろの進められる PR が先に進む
//! 5. まとめ (`train`) の release: 要る PR が全部 merge された依頼を 1 回に合わせる。承認済みで check を待つ PR が無く、最後の依頼・merge
//!    から `debounce_seconds` がたったら始める。最初の merge (前に merge した PR なら依頼) から `max_hold_seconds` がたったか、flush が
//!    あれば待たない
//!
//! 2 の知らせは、札があるときと版上げ PR が開いているときにも出す (どちらも新しい merge と release だけを止める)。ただし札の番に当たる
//! 依頼は、番の会話が手を動かしているので、済んだことだけを知らせる。

use std::collections::{BTreeMap, BTreeSet};

use pjp_core::time::Timestamp;

use crate::decision_log::{DecisionPhase, DecisionRecord, DecisionTrace};
use crate::mirror::{
    MirrorKind, RejectCode, RejectedMirrorLabel, is_mirror_intent_id, is_prefixed_label,
    mirror_caller, mirror_merge_intent_id, mirror_release_intent_id, verify_pr_labels,
};
use crate::model::{
    BranchUpdateRecord, CallerInfo, CheckSummaryView, DispatchRecord, EventKind, ExtractedVersion,
    Intent, IntentRecord, Lease, LeaseActivityView, LeasePurpose, Level, MergeMethod, MergeMode,
    MergeView, MqConfig, PrLinkView, ReleaseMode, ReleaseStrategy, ReleaseView,
    ReleaseWorkerConfig, RepoKey, SemVer, View, WorkerDailyView, extract_version_from_pr,
    infer_pr_level, is_bot_release_file, iso, path_matches, short,
};
use crate::observe::{
    BaseSync, CheckObs, CheckResult, CheckSummary, MergeState, Mergeable, MergedPr, Observation,
    OpenPr, PrObs, PrState, Review, TagObs, WorkflowRunObs, clean, summarize_checks,
};
use crate::release_worker::{
    LEASE_DROP_WORKER_ASKING, LEASE_DROP_WORKER_ENDED, is_safe_branch, is_safe_pattern, is_safe_tag,
};
use crate::store::{LocalState, MergeRequest, ReleaseRequest, WorkerStuck};

/// check も保護の状態も落ち着くのを待つ長さ (秒)。push の直後は check がまだ並んでいないので、無い・止められているとすぐには決めない。
const SETTLE_SECS: i64 = 180;
// dotfiles-ref.LINT.IfChange(mq-head-runs-secs)
/// 既定の branch の先頭ができてから、その push の workflow の run が並びきるまで待つ長さ (秒)。ふだんは数秒で並ぶが、その間は、check が無いか、先に
/// 出た check だけが通って見える。
const HEAD_RUNS_SECS: i64 = 60;
// dotfiles-ref.LINT.ThenChange(nix/README.md:mq-head-runs-secs)
// dotfiles-ref.LINT.IfChange(mq-up-to-date)
/// 自動 `update-branch` (202 Accepted) 実行後、GitHub 上で `headRefOid` が新 commit へ切り替わるのを待つ長さ (秒)。
const UPDATE_BRANCH_REFLECT_SECS: i64 = 60;
/// 自動 `update-branch` 後の新 `head` を観測してから、GitHub が check run を登録しきるまで最低限待つ猶予 (秒)。
/// `allow_no_checks = true` や一部 check の先行完了による誤通過を防ぐ。
const UPDATE_BRANCH_CI_SETTLE_SECS: i64 = 30;
// dotfiles-ref.LINT.ThenChange(nix/README.md:mq-up-to-date, nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml:mq-up-to-date)
/// bot release PR が merge された後、bot が版のタグを付けるのを待つ上限 (秒)。
const BOT_TAG_WAIT_SECS: i64 = 600;
/// workflow-dispatch 起動直後の時計ズレ許容幅 (秒)。
const DISPATCH_CLOCK_SKEW_SECS: i64 = 30;
/// check を全部は読めていないときの、人に見せるわけ。
const UNREADABLE_CHECKS: &str = "check か workflow の run が 100 件を超え、全部は確かめられない";
/// 同じ依頼に番を渡す回数の上限 (札の期限が切れても進んでいなければ、人の判断に回す)。
const MAX_TURNS: usize = 2;
/// `view.json` に保存する pending / failed check 名の最大件数。
const CHECK_NAMES_MAX: usize = 5;
/// `view.json` に保存する PR タイトルの最大文字数。
const TITLE_MAX: usize = 100;

/// すること。並びの順に行う ([`crate::execute`])。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// 占有札を外す (期限が切れたか、札の仕事が済んだ)。
    DropLease { why: String },
    /// 知らせを書く (届けるのは後で)。
    EmitEvent(EventDraft),
    /// 機械で merge する (承認した head のままのときだけ)。
    ExecuteMerge {
        pr: u64,
        head: String,
        method: MergeMethod,
    },
    /// 最新 `base` を取り込むため、GitHub の `update-branch` API を `expected_head_sha` つきで実行する。
    UpdateBranch {
        pr: u64,
        approved_head: String,
        expected_head: String,
        base_ref: String,
        base_oid: Option<String>,
        attempt: u32,
        max_attempts: u32,
        intent_ids: Vec<String>,
        targets: Vec<CallerInfo>,
    },
    /// 自動 `update-branch` 後の新しい `head` がゼロトラスト検証を通ったことを永続記録する。
    AcceptUpdatedHead {
        pr: u64,
        approved_head: String,
        prev_head: String,
        new_head: String,
        base_parent: String,
        seen_at: Timestamp,
    },
    /// `mode = "shadow"` で、機械なら `update-branch` した所を控えるだけ。
    LogShadowUpdateBranch {
        pr: u64,
        head: String,
        base_ref: String,
    },
    /// release の承認で版上げ PR または bot release PR を機械 merge する (`--match-head-commit` つき)。
    ExecuteReleasePrMerge {
        pr: u64,
        head: String,
        method: MergeMethod,
        /// 監査・ログ用の種別 (`"bump-pr"`・`"release-pr-bot"`)。
        kind: &'static str,
        intent_ids: Vec<String>,
        targets: Vec<CallerInfo>,
    },
    /// 既定の branch の commit を指す注釈つきタグを作成する (force push はしない)。
    CreateTag {
        tag: String,
        commit: String,
        intent_ids: Vec<String>,
        targets: Vec<CallerInfo>,
        release_workflow: Option<String>,
        repo_url: String,
    },
    /// release 用の workflow を release lease 下で 1 回だけ起動する。
    DispatchReleaseWorkflow {
        workflow: String,
        git_ref: String,
        head_oid: String,
        intent_ids: Vec<String>,
        targets: Vec<CallerInfo>,
    },
    /// `strategy = "bump-pr"` で可視 space 付き release 専用ワーカーを自動起動する。
    SpawnReleaseWorker(ReleaseWorkerPlan),
    /// ログインの切れていた release 専用ワーカーを片付け、残りの CLI で起こし直す。None は、もう起こせない (片付けて札を外し、次の回が今の設定で
    /// 決め直す)。
    ReplaceReleaseWorker(Option<ReleaseWorkerPlan>),
    /// 機械ならこう merge した、と控えるだけ。
    LogShadowMerge {
        pr: u64,
        head: String,
        method: MergeMethod,
    },
    /// merge の番の札を取る。取れなければ (ほかの process が先に取った)、続きをしない。
    AcquireMergeLease(LeaseDraft),
    /// release の番の札を取る。取れなければ、続きをしない。
    AcquireReleaseLease(LeaseDraft),
    /// release の遮断器を開く。
    OpenReleaseBreaker { why: String },
    /// PR にミラーラベルを付与する (ラベル未作成なら作成して付与。失敗してもローカル処理を壊さない)。
    AddMirrorLabel { pr: u64, label: String },
    /// PR から不要なミラーラベルを削除する (冪等。失敗してもローカル処理を壊さない)。
    RemoveMirrorLabel { pr: u64, label: String },
    /// セキュリティ検証を通らなかったミラーラベルを監査ログへ警告記録する (dedup つき)。
    WarnMirrorLabel(RejectedMirrorLabel),
}

/// `strategy = "bump-pr"` で自動起動する release 専用ワーカーの計画 (検証済み・構造化済みの値のみ)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseWorkerPlan {
    pub repo: RepoKey,
    pub default_branch: String,
    pub prs: Vec<u64>,
    pub max_level: Level,
    /// 検証済みの基準 SemVer タグ (例: `"v1.2.0"`)。
    pub base_tag: String,
    pub bump_pr_patterns: Vec<String>,
    /// 版上げ PR の merge も、release の承認に含むか。
    pub bump_pr_auto_merge: bool,
    pub worker: ReleaseWorkerConfig,
    pub intent_ids: Vec<String>,
    pub targets: Vec<CallerInfo>,
}

/// 会話が自分で release するときの文に入れる、版上げ PR の merge が承認の範囲か (`bump_pr_auto_merge`)。
pub fn bump_merge_note(included: bool) -> &'static str {
    if included {
        "版上げ PR の merge も、この承認に含む"
    } else {
        "版上げ PR の merge は、別にユーザーに聞く"
    }
}

/// これから書く知らせ (id と時刻は書くときに付ける)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDraft {
    pub kind: EventKind,
    pub pr: Option<u64>,
    pub intent_ids: Vec<String>,
    pub targets: Vec<CallerInfo>,
    pub summary: String,
    pub detail: Option<String>,
    pub tag: Option<String>,
    pub url: Option<String>,
    pub merge_sha: Option<String>,
}

/// これから取る札。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseDraft {
    pub owner: String,
    pub ttl_seconds: i64,
    pub reason: String,
    pub intent_ids: Vec<String>,
}

/// 決めたこと。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub actions: Vec<Action>,
    pub view: View,
    /// 次回 tick でも GitHub を観測してミラー承認・ラベル後片付けを続ける必要があるか。
    pub mirror_has_work: bool,
    /// エッジトリガで監査ログへ追記する意思決定トレース。
    pub traces: Vec<DecisionTrace>,
}

/// 待っている merge の PR の今。
#[derive(Debug, Clone, PartialEq, Eq)]
enum Health {
    Merged {
        sha: Option<String>,
        /// 承認した head と違う head で merge された (その head)。
        other_head: Option<String>,
    },
    Closed,
    Missing,
    /// 承認の後に head が替わった (今の head)。
    Stale(String),
    /// 自動 `update-branch` 後の新 head がゼロトラスト検証を通過した (永続化 & CI 登録待ち)。
    AcceptUpdatedHead {
        prev_head: String,
        new_head: String,
        base_parent: String,
    },
    /// 未追従だが自動 `update-branch` で最新 base を取り込める。
    NeedsUpdateBranch {
        expected_head: String,
        base_ref: String,
        base_oid: Option<String>,
        next_attempt: u32,
    },
    /// `mode = "shadow"` で、機械なら `update-branch` した所 (自動更新せず `needs-fix` を返す)。
    ShadowNeedsUpdateBranch {
        head: String,
        base_ref: String,
        reason: String,
    },
    /// 自動 `update-branch` の試行回数上限を超過した (`escalated`)。
    UpdateLimitExceeded {
        attempts: u32,
        limit: u32,
    },
    /// 直すまで進めない (競合・check の失敗・base の遅れ)。
    Broken(String),
    /// GitHub の決まりで進めない (draft・レビュー・保護)。
    Held(String),
    /// PR の作成者が `merge.allowed_pr_authors` の許可外または不明 (`mode = "mechanical"` 時は機械 merge せず元会話へ返す)。
    UnauthorizedAuthor(String),
    /// 待てば進みうる (わけと、見直す時刻)。
    Waiting(String, Option<Timestamp>),
    /// 進められる。
    Ready,
    /// 進められるが、機械では確かめきれない (わけ)。会話に番を渡す。
    ReadyByHand(String),
}

impl Health {
    /// これから merge される見込みがあるか (まとめの release が待つ)。
    fn alive(&self) -> bool {
        matches!(
            self,
            Health::Waiting(..)
                | Health::Ready
                | Health::ReadyByHand(_)
                | Health::AcceptUpdatedHead { .. }
                | Health::NeedsUpdateBranch { .. }
        )
    }

    fn ready(&self) -> bool {
        matches!(self, Health::Ready | Health::ReadyByHand(_))
    }
}

/// GitHub を読まなくても決まるもの: 止めてある・待っている依頼が無い。決まらなければ None。
pub fn decide_local(now: Timestamp, state: &LocalState) -> Option<Decision> {
    let mut d = Deciding::new(now, state);
    if state.circuit.paused {
        let reason = state
            .circuit
            .pause_reason
            .as_ref()
            .map_or_else(String::new, |r| format!(": {r}"));
        let msg = format!("止めてある (pause{reason})。pjp mq resume で動かす");
        if state.has_pending() {
            let prs: Vec<u64> = state.watched_prs().into_iter().collect();
            let fp = format!(
                "paused:{}",
                state.circuit.pause_reason.as_deref().unwrap_or("")
            );
            d.trace(DecisionTrace::after(
                "repo:paused",
                fp,
                DecisionRecord::new("wait_paused", DecisionPhase::Control, &msg)
                    .prs(prs)
                    .callers(state.pending_callers()),
            ));
        }
        d.wait(msg);
        d.describe_plainly("止めてある");
        return Some(d.finish());
    }
    if state.has_pending() || !state.untold_cancels().is_empty() || state.mirror_has_work {
        return None;
    }
    d.gate_lease(None);
    d.blocked_by_lease();
    Some(d.finish())
}

/// GitHub か設定を読めず、決められないときの写し (することは無い)。
pub fn stalled(now: Timestamp, state: &LocalState, why: &str) -> Decision {
    let mut d = Deciding::new(now, state);
    d.wait(why);
    d.describe_plainly(why);
    d.finish()
}

/// 次の 1 手を決める (このファイルの頭の順番)。
pub fn decide(
    now: Timestamp,
    config: &MqConfig,
    state: &LocalState,
    obs: &Observation,
) -> Decision {
    if state.circuit.paused {
        return decide_local(now, state).expect("paused は常にローカルで決まる");
    }
    if !config.mirror.enabled
        && let Some(d) = decide_local(now, state)
    {
        return d;
    }
    let mut d = Deciding::new(now, state);
    d.view.worker_daily = WorkerDailyView::resolve(&state.circuit, Some(config), None, now);
    let round = Round::new(now, config, state, obs);
    for rej in &round.mirror_rejected {
        d.actions.push(Action::WarnMirrorLabel(rej.clone()));
    }
    // 0. の札 (外す札はここで外す)。1. の版上げ PR。どちらも新しい仕事だけを止める
    let lease = d.gate_lease(Some(&round));
    let bump = round.gate_bump_pr();
    // 2. 済んだこと・直すこと
    let left = d.tell(&round, lease.as_ref());
    // 自動 update-branch 後の検証済み新 head は、札や版上げ PR の有無によらず永続化しておく (CI 登録猶予の起算点を逃さない)
    d.accept_updated_heads(&round, &left);
    if let Some(why) = d.blocked_by_lease() {
        // ワーカーを替えるのはこの回のうちに済むので、待つわけに残さない (次の回が来なくても、写しに古いわけが残らないように)
        if state.worker_stuck.is_some() {
            d.view.waiting_reason = None;
        }
        d.sync_mirror_labels(&round, &left);
        d.describe(&round, &left, &why);
        return d.finish();
    }
    match bump {
        Bump::None => {}
        // 版上げ PR 自身の承認だけを進める
        Bump::OwnMerge(pr) => {
            if !d.start_merge(&round, &left, Some(pr)) {
                d.wait(format!("版上げ PR #{pr} の merge を待つ"));
            }
            d.sync_mirror_labels(&round, &left);
            d.describe(&round, &left, "版上げ PR の後");
            return d.finish();
        }
        Bump::Wait(why) => {
            if round.config.release.strategy == ReleaseStrategy::BumpPr
                && round.config.release.bump_pr_auto_merge
                && d.start_bump_pr_open(&round, &left)
            {
                d.view.waiting_reason = None;
                d.sync_mirror_labels(&round, &left);
                d.describe(&round, &left, "");
                return d.finish();
            }
            d.wait(why.clone());
            d.sync_mirror_labels(&round, &left);
            d.describe(&round, &left, &why);
            return d.finish();
        }
    }
    // bump-pr で版上げ PR が merge 済みかつ未タグのときは、新しい merge より先にタグ作成を終わらせる (同 tree 最適化を守る)
    if round.config.release.strategy == ReleaseStrategy::BumpPr
        && d.handle_merged_bump_pr(&round, &left)
    {
        d.sync_mirror_labels(&round, &left);
        d.describe(&round, &left, "");
        return d.finish();
    }
    // 3. 単独の release → 4. merge → 5. まとめの release のうち、始められる最初の 1 つ
    let started = d.start_now(&round, &left)
        || d.start_merge(&round, &left, None)
        || d.start_train(&round, &left);
    if started {
        d.view.waiting_reason = None;
    } else {
        d.explain_idle(&left);
    }
    d.sync_mirror_labels(&round, &left);
    d.describe(&round, &left, "");
    d.finish()
}

/// 版上げ PR の見え方。
enum Bump {
    None,
    /// 版上げ PR に、進められる merge の承認がある。
    OwnMerge(u64),
    /// 開いているので待つ (わけ)。
    Wait(String),
}

/// 1 回の判断で使い回すもの。
struct Round<'a> {
    config: &'a MqConfig,
    obs: &'a Observation,
    /// `obs.prs` に、`mirror.enabled` 時の `open_prs` / `recent_merged` 由来の PR を補完した辞書。
    prs: BTreeMap<u64, PrObs>,
    merges: Vec<MergeRequest>,
    releases: Vec<ReleaseRequest>,
    health: BTreeMap<u64, Health>,
    /// セキュリティ検証を通らなかったミラーラベル (監査ログへ警告記録)。
    mirror_rejected: Vec<RejectedMirrorLabel>,
}

/// 2. の後に残っている依頼。
struct Left<'a> {
    merges: Vec<&'a MergeRequest>,
    releases: Vec<&'a ReleaseRequest>,
}

impl<'a> Round<'a> {
    fn new(now: Timestamp, config: &'a MqConfig, state: &LocalState, obs: &'a Observation) -> Self {
        let mut prs = obs.prs.clone();
        let mut merges = state.pending_merges();
        let mut releases = state.pending_releases();
        let mut mirror_rejected = Vec::new();

        if config.mirror.enabled {
            for p in &obs.open_prs {
                prs.entry(p.number).or_insert_with(|| p.to_pr_obs());
            }
            for p in &obs.recent_merged {
                prs.entry(p.number).or_insert_with(|| p.to_pr_obs());
            }

            let local_merge_prs: BTreeSet<u64> = merges.iter().map(|m| m.pr).collect();
            let local_release_prs: BTreeSet<u64> = releases
                .iter()
                .flat_map(|q| q.requires.iter().copied())
                .collect();
            // ローカルで cancel または escalated で閉じた依頼の (pr, kind) -> 終了時刻。それ以前のラベルは復活させず削除する
            let mut canceled_before: BTreeMap<(u64, MirrorKind), Timestamp> = BTreeMap::new();
            let by_id: BTreeMap<&str, &IntentRecord> =
                state.intents.iter().map(|r| (r.id.as_str(), r)).collect();
            for rec in &state.intents {
                let Intent::Cancel { intent_ids } = &rec.intent else {
                    continue;
                };
                for id in intent_ids {
                    let Some(orig) = by_id.get(id.as_str()) else {
                        continue;
                    };
                    match &orig.intent {
                        Intent::Merge { pr, .. } => {
                            canceled_before
                                .entry((*pr, MirrorKind::Merge))
                                .and_modify(|t| *t = (*t).max(rec.at))
                                .or_insert(rec.at);
                        }
                        Intent::Release { requires, mode, .. } => {
                            let kind = match mode {
                                ReleaseMode::Train => MirrorKind::ReleaseTrain,
                                ReleaseMode::Now => MirrorKind::ReleaseNow,
                            };
                            for pr in requires {
                                canceled_before
                                    .entry((*pr, kind))
                                    .and_modify(|t| *t = (*t).max(rec.at))
                                    .or_insert(rec.at);
                            }
                        }
                        _ => {}
                    }
                }
            }
            for ev in &state.events {
                if ev.kind != EventKind::Escalated {
                    continue;
                }
                for id in &ev.intent_ids {
                    let Some(orig) = by_id.get(id.as_str()) else {
                        continue;
                    };
                    if let Intent::Release { requires, mode, .. } = &orig.intent {
                        let kind = match mode {
                            ReleaseMode::Train => MirrorKind::ReleaseTrain,
                            ReleaseMode::Now => MirrorKind::ReleaseNow,
                        };
                        for pr in requires {
                            canceled_before
                                .entry((*pr, kind))
                                .and_modify(|t| *t = (*t).max(ev.at))
                                .or_insert(ev.at);
                        }
                    }
                }
            }
            let mut next_order = state.intents.len();

            for pr in prs.values() {
                if pr.state == PrState::Closed {
                    continue;
                }
                let ver = verify_pr_labels(
                    now,
                    config,
                    obs.viewer_login.as_deref(),
                    pr.number,
                    &pr.head_oid,
                    &pr.labels,
                    &pr.timeline,
                );
                // ローカル依頼で既にカバーされているラベル種別はローカルが正なので不要な警告を出さない。
                // また、このマシンが自動 update-branch を実行したミラー承認ラベルは、
                // 4 条件ゼロトラスト検証を通った head のまま維持するため CommitPushed/CommittedAfterLabel を引き継ぐ
                let mut inherited_mirror_merge: Option<(String, Timestamp, String)> = None;
                let mut inherited_mirror_releases: Vec<(MirrorKind, String, Timestamp)> =
                    Vec::new();
                for rej in ver.rejected {
                    let covered_by_local = match rej.kind {
                        MirrorKind::Merge => local_merge_prs.contains(&rej.pr),
                        MirrorKind::ReleaseTrain | MirrorKind::ReleaseNow => {
                            local_release_prs.contains(&rej.pr)
                        }
                    };
                    if covered_by_local {
                        continue;
                    }
                    let can_inherit_mirror = matches!(
                        rej.code,
                        RejectCode::CommitPushedAfterLabel | RejectCode::CommitCommittedAfterLabel
                    ) && rej.actor.is_some()
                        && rej.labeled_at.is_some()
                        && pr.is_cross_repository == Some(false);
                    if can_inherit_mirror
                        && let (Some(actor), Some(labeled_at)) = (&rej.actor, rej.labeled_at)
                        && canceled_before
                            .get(&(rej.pr, rej.kind))
                            .is_none_or(|c| labeled_at > *c)
                        && now < plus(labeled_at, config.merge.approval_ttl_seconds)
                        && pr
                            .timeline
                            .latest_force_push_at
                            .is_none_or(|fp| fp < labeled_at)
                        && let Some(u) = state.branch_updates.get(&pr.number)
                        && u.last_updated_at >= labeled_at
                    {
                        match rej.kind {
                            MirrorKind::Merge
                                if pr.state == PrState::Open
                                    && (pr.head_oid == u.accepted_head
                                        || u.pending_from_head.as_deref()
                                            == Some(u.accepted_head.as_str())) =>
                            {
                                inherited_mirror_merge =
                                    Some((actor.clone(), labeled_at, u.approved_head.clone()));
                                continue;
                            }
                            MirrorKind::ReleaseTrain | MirrorKind::ReleaseNow
                                if pr.head_oid == u.accepted_head
                                    || (pr.state == PrState::Open
                                        && u.pending_from_head.as_deref()
                                            == Some(u.accepted_head.as_str())) =>
                            {
                                inherited_mirror_releases.push((
                                    rej.kind,
                                    actor.clone(),
                                    labeled_at,
                                ));
                                continue;
                            }
                            _ => {}
                        }
                    }
                    mirror_rejected.push(rej);
                }

                if pr.state == PrState::Open && !local_merge_prs.contains(&pr.number) {
                    if let Some(v) = ver.verified.iter().find(|v| {
                        v.kind == MirrorKind::Merge
                            && canceled_before
                                .get(&(v.pr, MirrorKind::Merge))
                                .is_none_or(|c| v.labeled_at > *c)
                    }) {
                        merges.push(MergeRequest {
                            pr: v.pr,
                            head: v.head_oid.clone(),
                            method: None,
                            expires_at: v.expires_at,
                            order: next_order,
                            approved_at: v.labeled_at,
                            latest_at: v.labeled_at,
                            intent_ids: vec![mirror_merge_intent_id(v.pr, &v.head_oid)],
                            callers: vec![mirror_caller(&v.actor)],
                        });
                        next_order += 1;
                    } else if let Some((actor, labeled_at, approved_head)) = inherited_mirror_merge
                    {
                        let expires_at = plus(labeled_at, config.merge.approval_ttl_seconds);
                        merges.push(MergeRequest {
                            pr: pr.number,
                            head: approved_head.clone(),
                            method: None,
                            expires_at,
                            order: next_order,
                            approved_at: labeled_at,
                            latest_at: labeled_at,
                            intent_ids: vec![mirror_merge_intent_id(pr.number, &approved_head)],
                            callers: vec![mirror_caller(&actor)],
                        });
                        next_order += 1;
                    }
                }

                if !local_release_prs.contains(&pr.number) {
                    // release-train と release-now が両方有効なら新しい方を優先 (同時刻なら安全側の train)
                    let mut candidates: Vec<(MirrorKind, String, Timestamp, Timestamp)> = ver
                        .verified
                        .iter()
                        .filter(|v| {
                            matches!(v.kind, MirrorKind::ReleaseTrain | MirrorKind::ReleaseNow)
                                && canceled_before
                                    .get(&(v.pr, v.kind))
                                    .is_none_or(|c| v.labeled_at > *c)
                        })
                        .map(|v| (v.kind, v.actor.clone(), v.labeled_at, v.expires_at))
                        .collect();
                    for (kind, actor, labeled_at) in inherited_mirror_releases {
                        let expires_at = plus(labeled_at, config.merge.approval_ttl_seconds);
                        candidates.push((kind, actor, labeled_at, expires_at));
                    }
                    let chosen = candidates
                        .into_iter()
                        .max_by_key(|(kind, _, labeled_at, _)| {
                            (*labeled_at, *kind == MirrorKind::ReleaseTrain)
                        });
                    if let Some((kind, actor, labeled_at, expires_at)) = chosen {
                        let mode = match kind {
                            MirrorKind::ReleaseNow => ReleaseMode::Now,
                            MirrorKind::ReleaseTrain | MirrorKind::Merge => ReleaseMode::Train,
                        };
                        releases.push(ReleaseRequest {
                            id: mirror_release_intent_id(mode, pr.number),
                            mode,
                            // 合成承認の max_level は安全側の既定 minor (major は自動実行しない)
                            max_level: Some(Level::Minor),
                            requires: vec![pr.number],
                            expires_at,
                            order: next_order,
                            approved_at: labeled_at,
                            caller: mirror_caller(&actor),
                        });
                        next_order += 1;
                    }
                }
            }
        }

        let health = merges
            .iter()
            .map(|m| (m.pr, health(now, config, state, m, obs, &prs)))
            .collect();
        Self {
            config,
            obs,
            prs,
            merges,
            releases,
            health,
            mirror_rejected,
        }
    }

    fn pr(&self, number: u64) -> Option<&PrObs> {
        self.prs.get(&number)
    }

    fn of(&self, m: &MergeRequest) -> &Health {
        &self.health[&m.pr]
    }

    /// merge の commit (merge されていなければ None)。
    fn merged(&self, pr: u64) -> Option<(&str, Option<Timestamp>)> {
        let p = self.pr(pr)?;
        if p.state != PrState::Merged {
            return None;
        }
        Some((p.merge_commit.as_deref()?, p.merged_at))
    }

    /// 要る PR が全部 merge されているか。
    fn all_merged(&self, r: &ReleaseRequest) -> bool {
        r.requires.iter().all(|n| self.merged(*n).is_some())
    }

    /// 要る PR の merge を全部含む版のタグ。
    fn released_in(&self, requires: &[u64]) -> Option<&'a str> {
        self.released_tag(requires).map(|t| t.name.as_str())
    }

    fn released_tag(&self, requires: &[u64]) -> Option<&'a crate::observe::TagObs> {
        let commits: Option<Vec<&str>> = requires
            .iter()
            .map(|n| self.merged(*n).map(|(sha, _)| sha))
            .collect();
        self.obs.tag_with(&commits?)
    }

    /// `tag` 作成後の `release_workflow` に一致する最新の workflow run。
    fn matching_release_workflow_run(&self, tag: &TagObs) -> Option<&'a WorkflowRunObs> {
        let wf = self.config.release.release_workflow.as_deref()?;
        self.obs
            .workflow_runs
            .iter()
            .filter(|run| {
                let tag_hit = run.head_branch.as_deref() == Some(tag.name.as_str())
                    || run.head_sha.as_deref() == Some(tag.commit.as_str());
                let wf_hit = run.workflow == wf
                    || wf.rsplit('/').next().is_some_and(|f| {
                        f.strip_suffix(".yml")
                            .or_else(|| f.strip_suffix(".yaml"))
                            .is_some_and(|stem| stem.eq_ignore_ascii_case(&run.workflow))
                    });
                tag_hit
                    && (wf_hit
                        || self
                            .obs
                            .workflow_runs
                            .iter()
                            .all(|r| r.workflow == run.workflow))
            })
            .max_by_key(|run| run.created_at)
    }

    /// `tag` 作成後の `release_workflow` 完了確認 (設定が無ければ Pass)。
    fn release_workflow_state(&self, tag: &TagObs) -> CheckResult {
        if self.config.release.release_workflow.is_none() {
            return CheckResult::Pass;
        }
        self.matching_release_workflow_run(tag)
            .map_or(CheckResult::Pending, |run| run.result)
    }

    /// `workflow-dispatch` の起動控えに対応する最新の workflow run。
    fn matching_dispatch_workflow_run(
        &self,
        dispatch: &DispatchRecord,
    ) -> Option<&'a WorkflowRunObs> {
        let min_created = plus(dispatch.dispatched_at, -DISPATCH_CLOCK_SKEW_SECS);
        self.obs
            .workflow_runs
            .iter()
            .filter(|run| {
                run.created_at.is_none_or(|t| t >= min_created)
                    && run
                        .event
                        .as_deref()
                        .is_none_or(|e| e == "workflow_dispatch")
            })
            .max_by_key(|run| run.created_at)
    }

    /// PR 番号から表示用のリンク情報 (`number`・`title`・`url`) を組み立てる。
    fn pr_link(&self, repo: &RepoKey, number: u64) -> PrLinkView {
        if let Some(p) = self.pr(number) {
            return PrLinkView {
                number,
                title: clean_opt(&p.title, TITLE_MAX),
                url: safe_url(&p.url)
                    .or_else(|| Some(fallback_pr_url(&self.obs.url, repo, number))),
            };
        }
        if let Some(p) = self.obs.open_prs.iter().find(|p| p.number == number) {
            return PrLinkView {
                number,
                title: clean_opt(&p.title, TITLE_MAX),
                url: safe_url(&p.url)
                    .or_else(|| Some(fallback_pr_url(&self.obs.url, repo, number))),
            };
        }
        if let Some(p) = self.obs.recent_merged.iter().find(|p| p.number == number) {
            return PrLinkView {
                number,
                title: clean_opt(&p.title, TITLE_MAX),
                url: safe_url(&p.url)
                    .or_else(|| Some(fallback_pr_url(&self.obs.url, repo, number))),
            };
        }
        PrLinkView {
            number,
            title: None,
            url: Some(fallback_pr_url(&self.obs.url, repo, number)),
        }
    }

    /// 要る PR の merge commit がすべて既定の branch の祖先か。
    fn all_on_default_branch(&self, prs: &[u64]) -> bool {
        prs.iter().all(|n| {
            self.merged(*n)
                .is_some_and(|(sha, _)| self.obs.default_branch_has(sha))
        })
    }

    /// 1. の見分け。
    fn gate_bump_pr(&self) -> Bump {
        let open = self.obs.open_bump_prs(self.config);
        let Some(first) = open.first() else {
            return Bump::None;
        };
        if let Some(own) = self
            .merges
            .iter()
            .find(|m| open.contains(&m.pr) && self.of(m).ready())
        {
            return Bump::OwnMerge(own.pr);
        }
        Bump::Wait(format!(
            "版上げ PR {} が開いているので、release が済むまで待つ",
            if open.len() == 1 {
                format!("#{first}")
            } else {
                numbers(&open)
            }
        ))
    }
}

/// 自動 `update-branch` 実行後の新しい `head` に対するゼロトラスト承認引き継ぎ検証 (4 条件すべて必須)。
///
/// 1. `pjp mq` が `effective_head` から `update-branch` を実行して反映待ち中 (`pending_from_head == Some(effective_head)`) であり、
///    かつ新 `head` が厳密に 2 親の merge commit (`head_commit_oid == head_oid`・`head_parent_count == Some(2)`・`head_parents.len() == 2`) であること
/// 2. 第 1 親 = 承認済み `head` (または直前の検証済み自動追従 `head` = `effective_head`) であること
/// 3. 第 2 親 = `base` branch (`pr.base_ref`) 履歴上の commit であること
/// 4. `isCrossRepository == Some(false)` (非 fork) かつ承認時刻以降に `HEAD_REF_FORCE_PUSHED_EVENT` が無いこと
fn verify_auto_updated_head(
    m: &MergeRequest,
    pr: &PrObs,
    rec: Option<&BranchUpdateRecord>,
    effective_head: &str,
    obs: &Observation,
) -> Option<String> {
    let u = rec?;
    if u.pending_from_head.as_deref() != Some(effective_head) {
        return None;
    }
    if pr.is_cross_repository != Some(false) {
        return None;
    }
    if pr
        .timeline
        .latest_force_push_at
        .is_some_and(|fp| fp >= m.latest_at)
    {
        return None;
    }
    if pr.head_commit_oid.as_deref() != Some(pr.head_oid.as_str()) {
        return None;
    }
    if pr.head_parent_count != Some(2) || pr.head_parents.len() != 2 {
        return None;
    }
    if pr.head_parents[0] != effective_head {
        return None;
    }
    let base_parent = &pr.head_parents[1];
    if !obs.base_branch_contains(&pr.base_ref, base_parent) {
        return None;
    }
    Some(base_parent.clone())
}

fn behind_reason(pr: &PrObs, behind_by_github: bool, fork_note: bool) -> String {
    let base = clean(&pr.base_ref, 60);
    if fork_note {
        format!("{base} に追いついていない (fork PR は自動更新できない)")
    } else if behind_by_github {
        format!("{base} に追いついていない (保護の決まり)")
    } else {
        format!("最新の {base} に追いついていない")
    }
}

/// PR の今を見分ける。
fn health(
    now: Timestamp,
    config: &MqConfig,
    state: &LocalState,
    m: &MergeRequest,
    obs: &Observation,
    prs: &BTreeMap<u64, PrObs>,
) -> Health {
    let Some(pr) = prs.get(&m.pr) else {
        return Health::Missing;
    };
    let rec = state.branch_update_for(m);
    let effective_head = rec.map_or(m.head.as_str(), |u| u.accepted_head.as_str());
    match pr.state {
        PrState::Merged => {
            return Health::Merged {
                sha: pr.merge_commit.clone(),
                other_head: (pr.head_oid != effective_head).then(|| pr.head_oid.clone()),
            };
        }
        PrState::Closed => return Health::Closed,
        PrState::Open => {}
    }
    if config.merge.mode == MergeMode::Mechanical
        && !config.merge.is_pr_author_allowed(pr.author.as_deref())
    {
        return Health::UnauthorizedAuthor(disallowed_merge_author_reason(pr.author.as_deref()));
    }
    if pr.head_oid != effective_head {
        if let Some(base_parent) = verify_auto_updated_head(m, pr, rec, effective_head, obs) {
            return Health::AcceptUpdatedHead {
                prev_head: effective_head.to_owned(),
                new_head: pr.head_oid.clone(),
                base_parent,
            };
        }
        return Health::Stale(pr.head_oid.clone());
    }
    if pr.mergeable == Mergeable::Conflicting || pr.merge_state == MergeState::Dirty {
        return Health::Broken("base と競合している".to_owned());
    }
    let checks = pr.check_summary(&config.merge.advisory_checks);
    if !checks.failed.is_empty() {
        return Health::Broken(format!("check が落ちた ({})", few(&checks.failed)));
    }
    if pr.is_draft {
        return Health::Held("draft のまま".to_owned());
    }
    match pr.review {
        Review::ChangesRequested => {
            return Health::Held("レビューで直しを求められている".to_owned());
        }
        Review::Required => return Health::Held("レビューの承認が要る (保護の決まり)".to_owned()),
        Review::Fine => {}
    }
    // 自動 update-branch 直後、まだ GitHub の headRefOid が切り替わっていない間は反映を待つ
    if let Some(u) = rec
        && u.pending_from_head.as_deref() == Some(effective_head)
    {
        let reflect_until = plus(u.last_updated_at, UPDATE_BRANCH_REFLECT_SECS);
        if now < reflect_until {
            return Health::Waiting(
                format!(
                    "最新 {} の取り込み反映を待つ (試行 {}/{})",
                    clean(&pr.base_ref, 60),
                    u.attempts,
                    config.merge.max_update_branch_attempts
                ),
                Some(reflect_until),
            );
        }
    }
    let is_bump_pr = obs.open_bump_prs(config).contains(&m.pr);
    let behind_by_github = pr.merge_state == MergeState::Behind;
    let behind_by_compare =
        config.merge.require_up_to_date && !is_bump_pr && pr.base_sync == BaseSync::Behind;
    if behind_by_github || behind_by_compare {
        let can_auto_base = config.merge.require_up_to_date
            && config.merge.auto_update_branch
            && !is_bump_pr
            && pr.base_ref == obs.default_branch;
        if can_auto_base && pr.is_cross_repository == Some(false) {
            if pr.mergeable == Mergeable::Unknown {
                return Health::Waiting("GitHub が競合を計算している".to_owned(), None);
            }
            match config.merge.mode {
                MergeMode::Mechanical => {
                    let attempts = rec.map_or(0, |u| u.attempts);
                    if attempts >= config.merge.max_update_branch_attempts {
                        return Health::UpdateLimitExceeded {
                            attempts,
                            limit: config.merge.max_update_branch_attempts,
                        };
                    }
                    return Health::NeedsUpdateBranch {
                        expected_head: effective_head.to_owned(),
                        base_ref: pr.base_ref.clone(),
                        base_oid: obs.base_oid_for(pr).map(ToOwned::to_owned),
                        next_attempt: attempts + 1,
                    };
                }
                MergeMode::Shadow => {
                    return Health::ShadowNeedsUpdateBranch {
                        head: effective_head.to_owned(),
                        base_ref: pr.base_ref.clone(),
                        reason: behind_reason(pr, behind_by_github, false),
                    };
                }
                MergeMode::Delegate => {}
            }
        }
        let fork_note = can_auto_base && pr.is_cross_repository != Some(false);
        return Health::Broken(behind_reason(pr, behind_by_github, fork_note));
    }
    if !checks.pending.is_empty() {
        let msg = if let Some(u) = rec {
            format!(
                "最新 {} 取り込み後の check を待つ ({}・試行 {}/{})",
                clean(&pr.base_ref, 60),
                few(&checks.pending),
                u.attempts,
                config.merge.max_update_branch_attempts
            )
        } else {
            format!("check を待つ ({})", few(&checks.pending))
        };
        return Health::Waiting(msg, None);
    }
    if pr.mergeable == Mergeable::Unknown || pr.merge_state == MergeState::Unknown {
        return Health::Waiting("GitHub が競合を計算している".to_owned(), None);
    }
    // 自動 update-branch 後の新 head は、CI 登録ラグによる誤通過 (allow_no_checks=true 含む) を防ぐため最低 settle 猶予を置く
    if let Some(u) = rec
        && let Some(seen_at) = u.new_head_seen_at
    {
        let ci_settle = plus(seen_at, UPDATE_BRANCH_CI_SETTLE_SECS);
        if now < ci_settle {
            return Health::Waiting(
                format!(
                    "最新 {} 取り込み後の CI 登録を待つ (試行 {}/{})",
                    clean(&pr.base_ref, 60),
                    u.attempts,
                    config.merge.max_update_branch_attempts
                ),
                Some(ci_settle),
            );
        }
    }
    // check が出そろっていないだけかもしれないので、最後に動いてからしばらく待つ
    let base_ts = rec
        .and_then(|u| u.new_head_seen_at)
        .map_or(m.latest_at, |t| t.max(m.latest_at));
    let settled = plus(
        checks.last_finished.map_or(base_ts, |t| t.max(base_ts)),
        SETTLE_SECS,
    );
    if pr.merge_state == MergeState::Blocked {
        return if now < settled {
            Health::Waiting(
                "保護の決まりの check が出そろうのを待つ".to_owned(),
                Some(settled),
            )
        } else {
            Health::Held("保護の決まりが止めている (要る check が報告されないなど)".to_owned())
        };
    }
    if config.merge.require_up_to_date && !is_bump_pr && pr.base_sync == BaseSync::Unknown {
        return if now < settled {
            Health::Waiting(
                format!(
                    "最新 {} への追従状態を確認している",
                    clean(&pr.base_ref, 60)
                ),
                Some(settled),
            )
        } else {
            Health::ReadyByHand(format!(
                "最新 {} への追従状態を確かめられない",
                clean(&pr.base_ref, 60)
            ))
        };
    }
    if pr.base_ref != obs.default_branch {
        return Health::ReadyByHand(format!(
            "base が既定の branch でない ({})",
            clean(&pr.base_ref, 60)
        ));
    }
    if pr.checks_truncated {
        return Health::ReadyByHand(UNREADABLE_CHECKS.to_owned());
    }
    if checks.total == 0 && !config.merge.allow_no_checks {
        return if now < settled {
            Health::Waiting("check が 1 つも出ていない".to_owned(), Some(settled))
        } else {
            Health::ReadyByHand("check が 1 つも無い".to_owned())
        };
    }
    if config.merge.mode == MergeMode::Shadow
        && !config.merge.is_pr_author_allowed(pr.author.as_deref())
    {
        return Health::ReadyByHand(disallowed_merge_author_reason(pr.author.as_deref()));
    }
    Health::Ready
}

fn disallowed_merge_author_reason(author: Option<&str>) -> String {
    match author {
        Some(a) => format!(
            "PR の作成者 {} が merge.allowed_pr_authors に含まれない",
            clean(a, 60)
        ),
        None => "PR の作成者を確認できない (merge.allowed_pr_authors の制限あり)".to_owned(),
    }
}

/// 組み立てている途中の判断。
struct Deciding<'a> {
    now: Timestamp,
    state: &'a LocalState,
    actions: Vec<Action>,
    view: View,
    next: Option<Timestamp>,
    lease_reason: Option<String>,
    /// 今回の判断の中で既に終わらせた release 依頼の id (二重通知防止)。
    closed_releases: BTreeSet<String>,
    /// 次回 tick でミラーの観測・後片付けを継続する必要があるか。
    mirror_has_work: bool,
    /// 今回の tick で無効化・取り消し・完了した (pr, label_kind) のクリーンアップ候補。
    mirror_cleanup_kinds: BTreeSet<(u64, MirrorKind)>,
    /// エッジトリガで監査ログへ記録する意思決定トレース。
    traces: Vec<DecisionTrace>,
}

impl<'a> Deciding<'a> {
    fn new(now: Timestamp, state: &'a LocalState) -> Self {
        Self {
            now,
            state,
            actions: Vec::new(),
            view: View {
                updated_at: now,
                repo: state.key.slug(),
                paused: state.circuit.paused,
                lease: state.lease.clone().filter(|l| l.alive(now)),
                lease_activity: None,
                release_activity: None,
                pending_merges: Vec::new(),
                pending_releases: Vec::new(),
                waiting_reason: None,
                next_eval_at: None,
                worker_daily: WorkerDailyView::resolve(&state.circuit, None, None, now),
            },
            next: None,
            lease_reason: None,
            closed_releases: BTreeSet::new(),
            mirror_has_work: false,
            mirror_cleanup_kinds: BTreeSet::new(),
            traces: Vec::new(),
        }
    }

    fn finish(mut self) -> Decision {
        self.view.next_eval_at = self.next;
        Decision {
            actions: self.actions,
            view: self.view,
            mirror_has_work: self.mirror_has_work,
            traces: self.traces,
        }
    }

    fn trace(&mut self, t: DecisionTrace) {
        if !self.traces.iter().any(|x| x.slot == t.slot) {
            self.traces.push(t);
        }
    }

    fn repo(&self) -> &'a RepoKey {
        &self.state.key
    }

    /// 新しい仕事を始めないわけ (最初の 1 つを残す)。
    fn wait(&mut self, why: impl Into<String>) {
        self.view.waiting_reason.get_or_insert_with(|| why.into());
    }

    /// `at` に見直せば進みうる (いちばん早いものを残す)。
    fn look_again(&mut self, at: Timestamp) {
        if at > self.now {
            self.next = Some(self.next.map_or(at, |n| n.min(at)));
        }
    }

    fn emit(&mut self, e: EventDraft) {
        self.actions.push(Action::EmitEvent(e));
    }

    /// 占有札を見る: 期限の切れた札と、GitHub で仕事の済んだ番の札を外す。生きた札があれば返し、新しい仕事を止める印を残す。番を渡したのに
    /// 知らせていなければ (札を取った直後に落ちた)、番の知らせを出し直す。
    fn gate_lease(&mut self, round: Option<&Round<'_>>) -> Option<Lease> {
        let l = self.state.lease.clone()?;
        let drop = |d: &mut Self, why: &str| {
            d.actions.push(Action::DropLease {
                why: why.to_owned(),
            });
            d.view.lease = None;
        };
        if let Some(dispatch) = l.dispatch.clone() {
            return self.gate_dispatch_lease(&l, &dispatch, round);
        }
        if l.is_worker() {
            return self.gate_worker_lease(&l, round);
        }
        if !l.alive(self.now) {
            drop(self, "期限が切れた");
            return None;
        }
        // 当たる依頼が全部終わっている番 (round が無いのは、待っている依頼が 1 つも無いとき)
        if l.is_turn() && round.is_none_or(|r| self.lease_done(&l, r)) {
            drop(self, "札の仕事が済んだ");
            return None;
        }
        self.look_again(l.expires_at);
        if l.is_turn()
            && let Some(r) = round
            && !self
                .state
                .turns(l.purpose)
                .any(|e| e.intent_ids == l.intent_ids && e.at.secs >= l.acquired_at.secs)
        {
            self.tell_turn(r, &l);
        }
        self.lease_reason = Some(format!(
            "{} の札がある ({}。{} まで)",
            l.purpose.name(),
            l.reason,
            clock(l.expires_at)
        ));
        Some(l)
    }

    /// `strategy = "workflow-dispatch"` の起動済み札を観測する (二重起動しない)。
    fn gate_dispatch_lease(
        &mut self,
        l: &Lease,
        dispatch: &DispatchRecord,
        round: Option<&Round<'_>>,
    ) -> Option<Lease> {
        let drop = |d: &mut Self, why: &str| {
            d.actions.push(Action::DropLease {
                why: why.to_owned(),
            });
            d.view.lease = None;
        };
        let Some(r) = round else {
            drop(self, "札の仕事が済んだ");
            return None;
        };
        let batch: Vec<&ReleaseRequest> = r
            .releases
            .iter()
            .filter(|q| l.intent_ids.contains(&q.id))
            .collect();
        if batch.is_empty() {
            drop(self, "札の仕事が済んだ");
            return None;
        }
        // 版のタグが全依頼の PR を含んでいれば (release_workflow も含めて) 完了
        let all_tagged = batch.iter().all(|q| {
            r.released_tag(&q.requires)
                .is_some_and(|t| r.release_workflow_state(t) == CheckResult::Pass)
        });
        if all_tagged {
            drop(self, "workflow-dispatch の版タグが出た");
            return None;
        }
        // workflow run の結果を観測
        let latest_run = r.matching_dispatch_workflow_run(dispatch);
        if let Some(run) = latest_run {
            match run.result {
                CheckResult::Pass => {
                    drop(self, "workflow-dispatch の release が終わった");
                    for q in &batch {
                        let tag = r.released_in(&q.requires).map(ToOwned::to_owned);
                        let url = tag
                            .as_ref()
                            .map(|t| format!("{}/releases/tag/{t}", r.obs.url))
                            .or_else(|| run.url.clone());
                        let summary = match &tag {
                            Some(t) => format!(
                                "{} を {t} で release した ({} を含む)",
                                self.repo(),
                                numbers(&q.requires)
                            ),
                            None => format!(
                                "{} を workflow {} で release した ({} を含む)",
                                self.repo(),
                                clean(&dispatch.workflow, 60),
                                numbers(&q.requires)
                            ),
                        };
                        self.closed_releases.insert(q.id.clone());
                        for pr in &q.requires {
                            self.mirror_cleanup_kinds
                                .insert((*pr, MirrorKind::ReleaseTrain));
                            self.mirror_cleanup_kinds
                                .insert((*pr, MirrorKind::ReleaseNow));
                        }
                        if !is_mirror_intent_id(&q.id) {
                            self.emit(EventDraft {
                                kind: EventKind::Released,
                                pr: None,
                                intent_ids: vec![q.id.clone()],
                                targets: vec![q.caller.clone()],
                                summary,
                                detail: None,
                                tag,
                                url,
                                merge_sha: None,
                            });
                        }
                    }
                    return None;
                }
                CheckResult::Fail => {
                    let why = format!(
                        "release workflow {} が失敗した (二重起動を防ぐため停止)",
                        clean(&dispatch.workflow, 60)
                    );
                    drop(self, "workflow-dispatch が失敗した");
                    self.actions
                        .push(Action::OpenReleaseBreaker { why: why.clone() });
                    let mut e = escalation(self.state, None, &why, after_repair(self.repo()));
                    e.targets = callers(&batch);
                    self.emit(e);
                    self.lease_reason = Some(why);
                    return None;
                }
                CheckResult::Pending => {}
            }
        }
        if !l.alive(self.now) {
            let why = format!(
                "release workflow {} が期限内に終わらなかった (二重起動を防ぐため停止)",
                clean(&dispatch.workflow, 60)
            );
            drop(self, "期限が切れた");
            self.actions
                .push(Action::OpenReleaseBreaker { why: why.clone() });
            let mut e = escalation(self.state, None, &why, after_repair(self.repo()));
            e.targets = callers(&batch);
            self.emit(e);
            self.lease_reason = Some(why);
            return None;
        }
        self.look_again(l.expires_at);
        self.lease_reason = Some(format!(
            "release workflow {} の完了を待つ ({} まで)",
            clean(&dispatch.workflow, 60),
            clock(l.expires_at)
        ));
        Some(l.clone())
    }

    /// `strategy = "bump-pr"` で起動した release 専用ワーカー (`mq-worker`) の札を観測する。
    /// 生きたワーカーが作業中の間は二重起動を防いで待機し、版上げ PR が開いた・merge された・版タグが出た・期限切れになったら札を外す。
    fn gate_worker_lease(&mut self, l: &Lease, round: Option<&Round<'_>>) -> Option<Lease> {
        let drop = |d: &mut Self, why: &str| {
            d.actions.push(Action::DropLease {
                why: why.to_owned(),
            });
            d.view.lease = None;
        };
        let Some(r) = round else {
            drop(self, "札の仕事が済んだ");
            return None;
        };
        let batch: Vec<&ReleaseRequest> = r
            .releases
            .iter()
            .filter(|q| l.intent_ids.contains(&q.id))
            .collect();
        if batch.is_empty() {
            drop(self, "札の仕事が済んだ");
            return None;
        }
        let all_tagged = batch.iter().all(|q| {
            r.released_tag(&q.requires)
                .is_some_and(|t| r.release_workflow_state(t) == CheckResult::Pass)
        });
        if all_tagged {
            drop(self, "版タグが出た");
            return None;
        }
        // ワーカーが版上げ PR を作成済みなら札を外し、bump-pr 後半機械化へ引き継ぐ
        if !r.obs.open_bump_prs(r.config).is_empty() {
            drop(self, "release 専用ワーカーが版上げ PR を作成した");
            return None;
        }
        if find_untagged_merged_bump_pr(r).is_some() {
            drop(self, "release 専用ワーカーの版上げ PR が merge された");
            return None;
        }
        // 人の判断待ち (pjp.asking / Orca 答え待ち) は、札の期限切れ後でも再起動ループへ進ませず元会話へ返す
        if let Some(WorkerStuck::Asking(asking)) = self.state.worker_stuck.clone() {
            let why = format_worker_asking_why(l, &asking);
            drop(self, LEASE_DROP_WORKER_ASKING);
            self.escalate_worker_batch(&batch, &why);
            self.lease_reason = Some(why);
            return None;
        }
        if !l.alive(self.now) {
            drop(self, "期限が切れた");
            return None;
        }
        self.look_again(l.expires_at);
        match &self.state.worker_stuck {
            Some(WorkerStuck::SignedOut) => {
                let release = &r.config.release;
                let startable = release.strategy == ReleaseStrategy::BumpPr
                    && release.worker.enabled
                    && release.worker.daily_limit > 0;
                let plan = startable
                    .then(|| self.release_worker_plan(r, &batch).ok())
                    .flatten();
                self.actions.push(Action::ReplaceReleaseWorker(plan));
                self.lease_reason = Some(format!(
                    "release 専用ワーカー ({}) のログインが切れている。端末を片付けて、ほかの CLI を探す",
                    l.owner
                ));
                return Some(l.clone());
            }
            // 期限まで待っても版上げ PR はできず、その間この repo が止まるので、返す。起こし直さない (人が端末を閉じたのかもしれない)
            Some(WorkerStuck::Ended(how)) => {
                let why = format!(
                    "release 専用ワーカー ({}) が、版上げ PR を作る前に終わった ({how})",
                    l.owner
                );
                drop(self, LEASE_DROP_WORKER_ENDED);
                self.escalate_worker_batch(&batch, &why);
                self.lease_reason = Some(why);
                return None;
            }
            Some(WorkerStuck::Asking(_)) | None => {}
        }
        self.lease_reason = Some(format!(
            "release 専用ワーカー ({}) が版上げ PR を作成中 ({} まで)",
            l.owner,
            clock(l.expires_at)
        ));
        Some(l.clone())
    }

    fn blocked_by_lease(&mut self) -> Option<String> {
        let why = self.lease_reason.clone()?;
        self.wait(why.clone());
        Some(why)
    }

    /// 番の札の仕事が、GitHub で済んだか: 当たる依頼が全部終わったか、merge の番なら PR が開いていない・release の番なら版が出た。
    fn lease_done(&self, l: &Lease, r: &Round<'_>) -> bool {
        match l.purpose {
            LeasePurpose::Merge => r
                .merges
                .iter()
                .filter(|m| m.intent_ids.iter().any(|i| l.intent_ids.contains(i)))
                .all(|m| {
                    matches!(
                        r.of(m),
                        Health::Merged { .. } | Health::Closed | Health::Missing
                    )
                }),
            LeasePurpose::Release => r
                .releases
                .iter()
                .filter(|q| l.intent_ids.contains(&q.id))
                .all(|q| {
                    r.released_tag(&q.requires)
                        .is_some_and(|t| r.release_workflow_state(t) == CheckResult::Pass)
                }),
        }
    }

    /// 2. の知らせ。終わった依頼を除いた残りを返す。
    fn tell<'r>(&mut self, r: &'r Round<'_>, lease: Option<&Lease>) -> Left<'r> {
        for i in self.state.untold_cancels() {
            match &i.intent {
                Intent::Merge { pr, .. } => {
                    self.mirror_cleanup_kinds.insert((*pr, MirrorKind::Merge));
                }
                Intent::Release { requires, mode, .. } => {
                    let kind = match mode {
                        ReleaseMode::Train => MirrorKind::ReleaseTrain,
                        ReleaseMode::Now => MirrorKind::ReleaseNow,
                    };
                    for pr in requires {
                        self.mirror_cleanup_kinds.insert((*pr, kind));
                    }
                }
                _ => {}
            }
            self.emit(canceled(self.repo(), i));
        }
        let covered = |id: &String| lease.is_some_and(|l| l.intent_ids.contains(id));
        let mut left = Left {
            merges: Vec::new(),
            releases: Vec::new(),
        };
        for m in &r.merges {
            let in_turn = m.intent_ids.iter().any(covered);
            let is_mirror = m.intent_ids.iter().all(|id| is_mirror_intent_id(id));
            match self.merge_news(r, m, in_turn) {
                Some(e) => {
                    if e.kind == EventKind::NeedsFix
                        && let Health::ShadowNeedsUpdateBranch { head, base_ref, .. } = r.of(m)
                    {
                        self.actions.push(Action::LogShadowUpdateBranch {
                            pr: m.pr,
                            head: head.clone(),
                            base_ref: base_ref.clone(),
                        });
                    }
                    self.mirror_cleanup_kinds.insert((m.pr, MirrorKind::Merge));
                    if !is_mirror {
                        self.emit(e);
                    }
                }
                None => left.merges.push(m),
            }
        }
        for q in &r.releases {
            if self.closed_releases.contains(&q.id) {
                continue;
            }
            let is_mirror = is_mirror_intent_id(&q.id);
            match self.release_news(r, q, covered(&q.id)) {
                Some(e) => {
                    let kind = match q.mode {
                        ReleaseMode::Train => MirrorKind::ReleaseTrain,
                        ReleaseMode::Now => MirrorKind::ReleaseNow,
                    };
                    for pr in &q.requires {
                        self.mirror_cleanup_kinds.insert((*pr, kind));
                    }
                    if !is_mirror {
                        self.emit(e);
                    }
                }
                None => left.releases.push(q),
            }
        }
        left
    }

    /// 自動 `update-branch` 後のゼロトラスト検証を通過した新 head を永続化するアクションを積む。
    fn accept_updated_heads(&mut self, r: &Round<'_>, left: &Left<'_>) {
        for m in &left.merges {
            if let Health::AcceptUpdatedHead {
                prev_head,
                new_head,
                base_parent,
            } = r.of(m)
            {
                self.actions.push(Action::AcceptUpdatedHead {
                    pr: m.pr,
                    approved_head: m.head.clone(),
                    prev_head: prev_head.clone(),
                    new_head: new_head.clone(),
                    base_parent: base_parent.clone(),
                    seen_at: self.now,
                });
                self.look_again(plus(self.now, UPDATE_BRANCH_CI_SETTLE_SECS));
            }
        }
    }

    /// 他の未追従 PR の同時 `update-branch` を避けるため、既に自動更新の反映・CI 再待機中の PR があればその番号を返す。
    fn active_update_branch_pr(&self, r: &Round<'_>, left: &Left<'_>) -> Option<u64> {
        left.merges.iter().find_map(|m| {
            let active = matches!(r.of(m), Health::AcceptUpdatedHead { .. })
                || (self.state.branch_update_for(m).is_some()
                    && matches!(r.of(m), Health::Waiting(..)));
            active.then_some(m.pr)
        })
    }

    /// merge の依頼 1 つを終わらせる知らせ (まだ終わらないなら None)。
    fn merge_news(&self, r: &Round<'_>, m: &MergeRequest, in_turn: bool) -> Option<EventDraft> {
        let repo = self.repo();
        let name = format!("{repo} #{}", m.pr);
        let pr = r.pr(m.pr);
        let base_head = self.state.effective_head(m);
        let mut e = EventDraft {
            kind: EventKind::Merged,
            pr: Some(m.pr),
            intent_ids: m.intent_ids.clone(),
            targets: m.callers.clone(),
            summary: String::new(),
            detail: None,
            tag: None,
            url: pr.map(|p| p.url.clone()).filter(|u| !u.is_empty()),
            merge_sha: None,
        };
        match r.of(m) {
            Health::Merged { sha, other_head } => {
                let mut e = merged_event(repo, m, sha.as_deref(), e.url);
                e.detail = other_head.as_deref().map(|h| {
                    format!(
                        "承認した head ({}) でなく {} で merge された (人が GitHub で merge した)",
                        short(base_head),
                        short(h)
                    )
                });
                return Some(e);
            }
            Health::Closed => {
                e.kind = EventKind::Withdrawn;
                e.summary = format!("{name} は merge されずに閉じた");
                return Some(e);
            }
            Health::Missing => {
                e.kind = EventKind::Withdrawn;
                e.summary = format!("{name} が見つからない");
                return Some(e);
            }
            _ if in_turn => return None,
            _ => {}
        }
        if self.now >= expiry(m.latest_at, m.expires_at, r.config) {
            e.kind = EventKind::Expired;
            e.summary = format!(
                "{name} の merge の承認が期限切れになった ({} の承認)",
                clock(m.latest_at)
            );
            e.detail = Some(format!(
                "merge されないまま期限が過ぎた。まだ merge するなら、ユーザーに聞き直して {} を打ち直す",
                submit_merge(repo, m.pr)
            ));
            return Some(e);
        }
        match r.of(m) {
            Health::Stale(head) => {
                e.kind = EventKind::StaleApproval;
                e.summary = format!(
                    "{name} は承認の後に head が替わった ({} → {})",
                    short(base_head),
                    short(head)
                );
                e.detail = Some(format!(
                    "新しい差分をユーザーに見せて聞き直し、承認されたら {} --head {head} を打つ",
                    submit_merge(repo, m.pr)
                ));
            }
            Health::Broken(why) | Health::ShadowNeedsUpdateBranch { reason: why, .. } => {
                e.kind = EventKind::NeedsFix;
                e.summary = format!("{name} は直さないと merge できない: {why}");
                e.detail = Some(format!(
                    "直して push し、ユーザーに聞き直してから {} を打つ (ほかの PR は待たずに進む)",
                    submit_merge(repo, m.pr)
                ));
            }
            Health::Held(why) => {
                e.kind = EventKind::Blocked;
                e.summary = format!("{name} は GitHub の決まりで merge できない: {why}");
                e.detail = Some(format!(
                    "妨げを外してから {} を打つ (ほかの PR は待たずに進む)",
                    submit_merge(repo, m.pr)
                ));
            }
            Health::UnauthorizedAuthor(why) => {
                e.kind = EventKind::Escalated;
                e.summary = format!("{name} は機械 merge できない: {why}");
                e.detail = Some(
                    "PR の作成者が設定の merge.allowed_pr_authors の許可外のため自動で merge しない。内容を確認して手で merge するか、設定を見直す"
                        .to_owned(),
                );
            }
            Health::UpdateLimitExceeded { attempts, limit } => {
                e.kind = EventKind::Escalated;
                e.summary = format!(
                    "{name} は最新 base への自動更新が上限 ({attempts}/{limit} 回) に達した"
                );
                e.detail = Some(format!(
                    "連続 merge 等で自動追従を繰り返したため止めた。状態を確認し、手元で最新 base を取り込んでから {} を打ち直す",
                    submit_merge(repo, m.pr)
                ));
            }
            _ => return None,
        }
        Some(e)
    }

    /// release の依頼 1 つを終わらせる知らせ。
    fn release_news(&self, r: &Round<'_>, q: &ReleaseRequest, in_turn: bool) -> Option<EventDraft> {
        let repo = self.repo();
        let what = format!("{repo} の release ({})", numbers(&q.requires));
        let mut e = EventDraft {
            kind: EventKind::Released,
            pr: None,
            intent_ids: vec![q.id.clone()],
            targets: vec![q.caller.clone()],
            summary: String::new(),
            detail: None,
            tag: None,
            url: None,
            merge_sha: None,
        };
        if let Some(tag) = r.released_tag(&q.requires) {
            match r.release_workflow_state(tag) {
                CheckResult::Pass => {
                    e.summary = format!(
                        "{repo} を {} で release した ({} を含む)",
                        tag.name,
                        numbers(&q.requires)
                    );
                    e.tag = Some(tag.name.clone());
                    e.url = Some(format!("{}/releases/tag/{}", r.obs.url, tag.name));
                    return Some(e);
                }
                CheckResult::Fail => {
                    let wf = r
                        .config
                        .release
                        .release_workflow
                        .as_deref()
                        .unwrap_or("release");
                    e.kind = EventKind::Escalated;
                    e.summary = format!(
                        "{repo} の {} の release workflow ({}) が失敗した",
                        tag.name,
                        clean(wf, 60)
                    );
                    e.detail = Some(
                        "Actions のログを確認して対処し、必要なら手で release を完了させる"
                            .to_owned(),
                    );
                    e.tag = Some(tag.name.clone());
                    return Some(e);
                }
                CheckResult::Pending => return None,
            }
        }
        if r.config.release.strategy == ReleaseStrategy::None {
            e.kind = EventKind::Blocked;
            e.summary = format!("{what} はしない: repo の設定で release をしないことにしている");
            return Some(e);
        }
        if let Some(n) = q
            .requires
            .iter()
            .find(|n| r.pr(**n).is_none_or(|p| p.state == PrState::Closed))
        {
            e.kind = EventKind::Withdrawn;
            e.summary = format!("{what} をやめた: #{n} が merge されずに閉じた (か見つからない)");
            e.detail = Some("残りの PR を release するなら、その PR だけで依頼し直す".to_owned());
            return Some(e);
        }
        if !in_turn && self.now >= expiry(q.approved_at, q.expires_at, r.config) {
            e.kind = EventKind::Expired;
            e.summary = format!(
                "{what} の承認が期限切れになった ({} の承認)",
                clock(q.approved_at)
            );
            e.detail = Some("まだ release するなら、ユーザーに聞き直して依頼し直す".to_owned());
            return Some(e);
        }
        None
    }

    /// 4. の後ろに回すわけ (先に進めてよいなら None)。
    fn held_back(&self, r: &Round<'_>, left: &Left<'_>, m: &MergeRequest) -> Option<String> {
        // base が、まだ merge していない承認済みの PR の branch (積んだ PR)。fork の PR の branch が既定の branch と同じ名前でも、積んだと見ない
        let base = r
            .pr(m.pr)
            .map(|p| p.base_ref.as_str())
            .filter(|b| *b != r.obs.default_branch);
        if let Some(under) = left.merges.iter().find(|o| {
            o.pr != m.pr && base.is_some() && r.pr(o.pr).map(|p| p.head_ref.as_str()) == base
        }) {
            return Some(format!("#{} の上に積んであるので、その後", under.pr));
        }
        // 単独の release を待っている間は、後から承認された PR を入れない
        left.releases
            .iter()
            .filter(|q| q.mode == ReleaseMode::Now && m.order > q.order)
            .filter(|q| !q.requires.contains(&m.pr) && Self::coming(r, left, q))
            .map(|q| format!("単独の release ({}) の後", numbers(&q.requires)))
            .next()
    }

    /// release の依頼の要る PR が、全部 merge されたか、これから merge される見込みがあるか。見込みの無い依頼は、ほかを待たせない。
    fn coming(r: &Round<'_>, left: &Left<'_>, q: &ReleaseRequest) -> bool {
        q.requires.iter().all(|n| {
            r.merged(*n).is_some() || left.merges.iter().any(|m| m.pr == *n && r.of(m).alive())
        })
    }

    /// 3. 単独の release を始める。
    fn start_now(&mut self, r: &Round<'_>, left: &Left<'_>) -> bool {
        let Some(q) = left
            .releases
            .iter()
            .find(|q| q.mode == ReleaseMode::Now && r.all_merged(q))
        else {
            return false;
        };
        self.start_release(r, &[*q])
    }

    /// 4. 進められる承認済みの PR を 1 本、merge するか番を渡す。今すぐ merge できる PR が無ければ、未追従の PR を自動更新する。`only` があればその PR だけを見る。
    fn start_merge(&mut self, r: &Round<'_>, left: &Left<'_>, only: Option<u64>) -> bool {
        if self.state.circuit.merge_breaker.open {
            let why = self.breaker_reason(LeasePurpose::Merge);
            if !left.merges.is_empty() {
                let prs: Vec<u64> = left.merges.iter().map(|m| m.pr).collect();
                let ids: Vec<String> = left
                    .merges
                    .iter()
                    .flat_map(|m| m.intent_ids.iter().cloned())
                    .collect();
                let mut who = Vec::new();
                for m in &left.merges {
                    for c in &m.callers {
                        if !who.iter().any(|x: &CallerInfo| x.key() == c.key()) {
                            who.push(c.clone());
                        }
                    }
                }
                let err_fp = self
                    .state
                    .circuit
                    .merge_breaker
                    .error
                    .as_deref()
                    .unwrap_or("");
                self.trace(DecisionTrace::after(
                    "merge:breaker",
                    format!("breaker:{err_fp}"),
                    DecisionRecord::new("wait_merge_breaker", DecisionPhase::Error, &why)
                        .prs(prs)
                        .intent_ids(ids)
                        .callers(who),
                ));
            }
            self.wait(why);
            return false;
        }
        for m in &left.merges {
            let h = r.of(m);
            if only.is_some_and(|n| n != m.pr) || !h.ready() {
                continue;
            }
            if only.is_none() && self.held_back(r, left, m).is_some() {
                continue;
            }
            if self.merge_or_turn(r, m, h) {
                if only.is_none() {
                    self.record_overtake_trace(r, left, m, "merge");
                }
                return true;
            }
        }
        if only.is_some() || self.active_update_branch_pr(r, left).is_some() {
            return false;
        }
        for m in &left.merges {
            let Health::NeedsUpdateBranch {
                expected_head,
                base_ref,
                base_oid,
                next_attempt,
            } = r.of(m)
            else {
                continue;
            };
            if self.held_back(r, left, m).is_some() {
                continue;
            }
            self.record_overtake_trace(r, left, m, "update-branch");
            self.actions.push(Action::UpdateBranch {
                pr: m.pr,
                approved_head: m.head.clone(),
                expected_head: expected_head.clone(),
                base_ref: base_ref.clone(),
                base_oid: base_oid.clone(),
                attempt: *next_attempt,
                max_attempts: r.config.merge.max_update_branch_attempts,
                intent_ids: m.intent_ids.clone(),
                targets: m.callers.clone(),
            });
            return true;
        }
        false
    }

    /// 先行 PR が待機中のため後続 PR `m` が追い越した場合、構造化 `overtake` トレースを記録する。
    fn record_overtake_trace(
        &mut self,
        r: &Round<'_>,
        left: &Left<'_>,
        m: &MergeRequest,
        next_op: &str,
    ) {
        let mut overtaken_prs = Vec::new();
        let mut overtaken_reasons = Vec::new();
        for prev in &left.merges {
            if prev.order >= m.order || prev.pr == m.pr {
                continue;
            }
            let why = self
                .held_back(r, left, prev)
                .unwrap_or_else(|| match r.of(prev) {
                    Health::Waiting(w, _) => w.clone(),
                    Health::NeedsUpdateBranch { base_ref, .. } => {
                        format!("最新 {} 取り込み待ち", clean(base_ref, 40))
                    }
                    Health::AcceptUpdatedHead { .. } => "新 head 検証・CI 登録待ち".to_owned(),
                    _ => "先行待機中".to_owned(),
                });
            overtaken_prs.push(prev.pr);
            overtaken_reasons.push(format!("#{}: {why}", prev.pr));
        }
        if overtaken_prs.is_empty() {
            return;
        }
        let csv = overtaken_prs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let reason = format!(
            "先行 {} が待機中のため #{} が追い越して {next_op} を進行 ({})",
            numbers(&overtaken_prs),
            m.pr,
            overtaken_reasons.join("・")
        );
        self.trace(DecisionTrace::before(
            format!("overtake:{}", m.pr),
            format!("overtake:{}:{next_op}:{csv}", m.pr),
            DecisionRecord::new("overtake", DecisionPhase::Queue, reason)
                .pr(m.pr)
                .overtaken_prs(overtaken_prs)
                .intent_ids(m.intent_ids.clone())
                .callers(m.callers.clone())
                .meta_str("next_op", next_op)
                .meta_raw("overtaken_reasons", serde_json::json!(overtaken_reasons)),
        ));
    }

    /// `m` を merge するか、番を渡す。どちらも始められなければ false (次の PR を見る)。
    fn merge_or_turn(&mut self, r: &Round<'_>, m: &MergeRequest, h: &Health) -> bool {
        let method = match method_of(r.config, m, r.obs) {
            Ok(method) => method,
            Err(why) => {
                self.emit(EventDraft {
                    kind: EventKind::Blocked,
                    pr: Some(m.pr),
                    intent_ids: m.intent_ids.clone(),
                    targets: m.callers.clone(),
                    summary: format!("{} #{} は merge できない: {why}", self.repo(), m.pr),
                    detail: None,
                    tag: None,
                    url: None,
                    merge_sha: None,
                });
                return false;
            }
        };
        let (pr, head) = (m.pr, self.state.effective_head(m).to_owned());
        let by_machine = *h == Health::Ready;
        match r.config.merge.mode {
            MergeMode::Mechanical if by_machine => {
                self.actions.push(Action::ExecuteMerge { pr, head, method });
                return true;
            }
            MergeMode::Shadow if by_machine => {
                self.actions
                    .push(Action::LogShadowMerge { pr, head, method });
            }
            _ => {}
        }
        let given = self
            .state
            .kept_turns(LeasePurpose::Merge)
            .filter(|e| {
                m.intent_ids
                    .last()
                    .is_some_and(|i| e.intent_ids.contains(i))
            })
            .count();
        if given >= MAX_TURNS {
            self.emit(EventDraft {
                kind: EventKind::Escalated,
                pr: Some(pr),
                intent_ids: m.intent_ids.clone(),
                targets: m.callers.clone(),
                summary: format!(
                    "{} #{pr} の merge の番を {given} 回渡したが、merge されなかった",
                    self.repo()
                ),
                detail: Some(format!(
                    "ユーザーに今の状態を伝え、まだ merge するなら {} を打ち直す",
                    submit_merge(self.repo(), pr)
                )),
                tag: None,
                url: None,
                merge_sha: None,
            });
            return false;
        }
        let Some(who) = self.representative(&m.callers, LeasePurpose::Merge) else {
            self.wait(format!(
                "#{pr} の merge の番を渡せる会話が無い (承認した会話で pjp mq wait を打つ)"
            ));
            return false;
        };
        let lease = self.lease_for(
            LeasePurpose::Merge,
            &who,
            format!("#{pr} の merge の番 ({})", who.label()),
            m.intent_ids.clone(),
        );
        self.actions.push(Action::AcquireMergeLease(lease.clone()));
        let e = self.merge_turn(&lease, m, method, &who, h);
        self.emit(e);
        true
    }

    fn merge_turn(
        &self,
        lease: &LeaseDraft,
        m: &MergeRequest,
        method: MergeMethod,
        who: &CallerInfo,
        health: &Health,
    ) -> EventDraft {
        let repo = self.repo();
        let until = clock(plus(self.now, lease.ttl_seconds));
        let head = self.state.effective_head(m);
        EventDraft {
            kind: EventKind::MergeTurn,
            pr: Some(m.pr),
            intent_ids: lease.intent_ids.clone(),
            targets: vec![who.clone()],
            summary: format!(
                "{repo} #{} の merge の番 (この会話が依頼した承認。head {}・札は {until} まで)",
                m.pr,
                short(head)
            ),
            detail: Some(format!(
                "{}gh pr merge {} --repo {repo} --{} --match-head-commit {} を打ち、済んだら pjp mq lease release {repo} --purpose merge を打つ (merge しないときも返す。続けるときは承認を出し直す)",
                match health {
                    Health::ReadyByHand(why) => format!("先に手で確かめる ({why})。"),
                    _ => String::new(),
                },
                m.pr,
                method.name(),
                head
            )),
            tag: None,
            url: None,
            merge_sha: None,
        }
    }

    /// 5. まとめの release を始める。
    fn start_train(&mut self, r: &Round<'_>, left: &Left<'_>) -> bool {
        let batch: Vec<&ReleaseRequest> = left
            .releases
            .iter()
            .copied()
            .filter(|q| q.mode == ReleaseMode::Train && r.all_merged(q))
            .collect();
        if batch.is_empty() {
            return false;
        }
        let batch_prs = merged_union(&batch);
        let batch_ids: Vec<String> = batch.iter().map(|q| q.id.clone()).collect();
        let batch_callers = callers(&batch);
        let ids_fp = batch_ids.join(",");
        if batch.len() >= 2 {
            self.trace(DecisionTrace::before(
                "release:train_join",
                format!("train_join:{ids_fp}"),
                DecisionRecord::new(
                    "release_train_joined",
                    DecisionPhase::Release,
                    format!(
                        "{} 件の release 依頼 ({}) を 1 回の train に合流",
                        batch.len(),
                        numbers(&batch_prs)
                    ),
                )
                .prs(batch_prs.clone())
                .intent_ids(batch_ids.clone())
                .callers(batch_callers.clone())
                .meta_str("mode", "train")
                .meta_u64("batch_size", u64::try_from(batch.len()).unwrap_or(u64::MAX)),
            ));
        }
        let rules = &r.config.release;
        let merged: Vec<Timestamp> = batch
            .iter()
            .flat_map(|q| q.requires.iter())
            .filter_map(|n| r.merged(*n).and_then(|(_, at)| at))
            .collect();
        // 待つ上限は、最初の merge と最初の依頼の遅い方から。merge からだけ数えると、前に merge した PR の release を頼んだときに、もう上限を
        // 過ぎたとみて、続く依頼を待たずに始めてしまう
        let first_merge = merged.iter().copied().min();
        let first_ask = batch.iter().map(|q| q.approved_at).min();
        let hold = plus(
            first_merge.max(first_ask).unwrap_or(self.now),
            rules.max_hold_seconds,
        );
        if self.flushed(&batch) || self.now >= hold {
            return self.start_release(r, &batch);
        }
        self.look_again(hold);
        let coming: Vec<u64> = left
            .merges
            .iter()
            .filter(|m| r.of(m).alive() && self.held_back(r, left, m).is_none())
            .map(|m| m.pr)
            .collect();
        if !coming.is_empty() && !self.state.circuit.merge_breaker.open {
            let msg = format!(
                "{} の merge を待って 1 回で release する (待つのは {} まで)",
                numbers(&coming),
                clock(hold)
            );
            let coming_fp = coming
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");
            self.trace(DecisionTrace::after(
                "release:queue",
                format!("wait_coming:{ids_fp}:{coming_fp}"),
                DecisionRecord::new("wait_release_coming_merges", DecisionPhase::Release, &msg)
                    .prs(batch_prs)
                    .intent_ids(batch_ids)
                    .callers(batch_callers)
                    .meta_str("mode", "train")
                    .meta_raw("coming_prs", serde_json::json!(coming)),
            ));
            self.wait(msg);
            return false;
        }
        let quiet = plus(self.last_activity(&merged, &batch), rules.debounce_seconds);
        if self.now < quiet {
            self.look_again(quiet);
            let msg = format!(
                "ほかの依頼が続くのを {} まで待って 1 回で release する",
                clock(quiet)
            );
            self.trace(DecisionTrace::after(
                "release:queue",
                format!("wait_debounce:{ids_fp}"),
                DecisionRecord::new("wait_release_debounce", DecisionPhase::Release, &msg)
                    .prs(batch_prs)
                    .intent_ids(batch_ids)
                    .callers(batch_callers)
                    .meta_str("mode", "train")
                    .meta_u64(
                        "debounce_seconds",
                        u64::try_from(rules.debounce_seconds).unwrap_or(0),
                    ),
            ));
            self.wait(msg);
            return false;
        }
        self.start_release(r, &batch)
    }

    /// まとめの release に関わる最後の動き: 前の release の後の依頼 (merge・release) と merge のうち、いちばん新しいもの。
    fn last_activity(&self, merged: &[Timestamp], batch: &[&ReleaseRequest]) -> Timestamp {
        let since = self
            .state
            .events
            .iter()
            .filter(|e| matches!(e.kind, EventKind::ReleaseTurn | EventKind::Released))
            .map(|e| e.at)
            .max();
        let submits = self
            .state
            .intents
            .iter()
            .filter(|i| matches!(i.intent, Intent::Merge { .. } | Intent::Release { .. }))
            .map(|i| i.at);
        let merges = self
            .state
            .events
            .iter()
            .filter(|e| e.kind == EventKind::Merged)
            .map(|e| e.at);
        submits
            .chain(merges)
            .chain(batch.iter().map(|q| q.approved_at))
            .filter(|t| since.is_none_or(|s| *t > s))
            .chain(merged.iter().copied())
            .max()
            .unwrap_or(self.now)
    }

    /// 待っているまとめの依頼に、待たずに出す flush が効いているか (依頼より後に打ち、まだ release の番に使っていない)。
    fn flushed(&self, batch: &[&ReleaseRequest]) -> bool {
        let used = self.state.turns(LeasePurpose::Release).map(|e| e.at).max();
        let first = batch.iter().map(|q| q.order).min();
        self.state
            .intents
            .iter()
            .enumerate()
            .filter(|(_, i)| i.intent == Intent::Flush)
            .any(|(order, i)| first.is_some_and(|f| order > f) && used.is_none_or(|u| i.at >= u))
    }

    /// release を始める (戦略に応じて機械実行または代表会話への番)。
    fn start_release(&mut self, r: &Round<'_>, batch: &[&ReleaseRequest]) -> bool {
        let breaker = &self.state.circuit.release_breaker;
        if breaker.open {
            let why = self.breaker_reason(LeasePurpose::Release);
            self.trace(DecisionTrace::after(
                "release:queue",
                format!("breaker:{}", breaker.error.as_deref().unwrap_or("")),
                DecisionRecord::new("wait_release_breaker", DecisionPhase::Error, &why)
                    .prs(merged_union(batch))
                    .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                    .callers(callers(batch))
                    .meta_str("strategy", r.config.release.strategy.name()),
            ));
            self.wait(why);
            return false;
        }
        // すでにタグが出ていて release_workflow 完了待ちなら、二重に release を始めない
        if batch.iter().all(|q| r.released_tag(&q.requires).is_some()) {
            let wf = r
                .config
                .release
                .release_workflow
                .as_deref()
                .unwrap_or("release");
            let tag_name = batch
                .first()
                .and_then(|q| r.released_in(&q.requires))
                .unwrap_or("");
            let msg = format!("タグ作成後の workflow {} の完了を待つ", clean(wf, 60));
            let mut rec =
                DecisionRecord::new("wait_release_workflow", DecisionPhase::Release, &msg)
                    .prs(merged_union(batch))
                    .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                    .callers(callers(batch))
                    .meta_str("workflow", wf);
            if !tag_name.is_empty() {
                rec = rec.meta_str("tag", tag_name);
            }
            self.trace(DecisionTrace::after(
                "release:queue",
                format!("wait_wf:{tag_name}:{wf}"),
                rec,
            ));
            self.wait(msg);
            return false;
        }
        match r.config.release.strategy {
            ReleaseStrategy::None => false,
            ReleaseStrategy::Ai => self.start_release_turn(r, batch),
            ReleaseStrategy::Tag => self.start_release_tag(r, batch),
            ReleaseStrategy::ReleasePrBot => self.start_release_bot_pr(r, batch),
            ReleaseStrategy::WorkflowDispatch => self.start_release_workflow_dispatch(r, batch),
            // bump-pr で open な版上げ PR も未タグの merged 版上げ PR も無いとき:
            // release.worker.enabled = true なら専用ワーカー自動起動、false なら従来どおり代表会話へ番を渡す
            ReleaseStrategy::BumpPr => {
                if r.config.release.worker.enabled {
                    self.start_release_bump_pr_worker(r, batch)
                } else {
                    self.start_release_turn(r, batch)
                }
            }
        }
    }

    /// `strategy = "bump-pr"` + `release.worker.enabled = true`: 検証済み条件を満たせば専用ワーカー自動起動を返す。
    fn start_release_bump_pr_worker(&mut self, r: &Round<'_>, batch: &[&ReleaseRequest]) -> bool {
        let used = self.state.circuit.worker_daily_count(self.now);
        let limit = r.config.release.worker.daily_limit;
        if limit == 0 {
            self.escalate_batch(
                batch,
                &format!(
                    "release 専用ワーカーの 1 日の起動上限 ({used}/{limit}) に達したため自動起動できない (daily_limit = 0 の設定。自動起動するなら [release.worker].daily_limit を 1 以上にする)"
                ),
            );
            return false;
        }
        if used >= limit {
            self.escalate_batch(
                batch,
                &format!(
                    "release 専用ワーカーの 1 日の起動上限 ({used}/{limit}) に達したため自動起動できない。解除して再開するなら pjp mq resume {}",
                    self.repo()
                ),
            );
            return false;
        }
        match self.release_worker_plan(r, batch) {
            Ok(plan) => {
                self.actions.push(Action::SpawnReleaseWorker(plan));
                true
            }
            Err(why) => {
                self.escalate_batch(batch, &why);
                false
            }
        }
    }

    /// release 専用ワーカーの計画を、検証済みの値だけで立てる。立てられなければ、わけ。
    fn release_worker_plan(
        &self,
        r: &Round<'_>,
        batch: &[&ReleaseRequest],
    ) -> std::result::Result<ReleaseWorkerPlan, String> {
        let release = &r.config.release;
        let prs = merged_union(batch);
        if !r.all_on_default_branch(&prs) {
            return Err(format!(
                "{} の merge commit が既定の branch ({}) の祖先でないため release 専用ワーカーを起動できない",
                numbers(&prs),
                clean(&r.obs.default_branch, 60)
            ));
        }
        if !is_safe_branch(&r.obs.default_branch) {
            return Err(
                "既定の branch 名が安全な文字セットを満たさないため release 専用ワーカーを起動できない".to_owned(),
            );
        }
        if release.bump_pr_patterns.is_empty()
            || !release.bump_pr_patterns.iter().all(|p| is_safe_pattern(p))
        {
            return Err(
                "bump_pr_patterns が空か不正なため release 専用ワーカーを起動できない".to_owned(),
            );
        }
        let requested_max = max_level_of(batch);
        if requested_max == Some(Level::Major) {
            return Err("major 上げは release 専用ワーカーでは自動起動できない".to_owned());
        }
        let needed = prs
            .iter()
            .filter_map(|n| r.pr(*n))
            .map(|p| infer_pr_level(&p.title, &p.head_ref))
            .max()
            .unwrap_or(Level::Patch);
        if needed == Level::Major {
            return Err(
                "major 上げが含まれるため release 専用ワーカーを自動起動できない".to_owned(),
            );
        }
        if let Some(max) = requested_max
            && needed > max
        {
            return Err(format!(
                "必要な上げ幅 ({}) が --max-level {} を超えるため release 専用ワーカーを起動できない",
                needed.name(),
                max.name()
            ));
        }
        let prefix = &release.tag_prefix;
        let Some(current) = latest_semver(r.obs, prefix) else {
            return Err(
                "初回 release (既存の版タグが無い) のため release 専用ワーカーを自動起動できない"
                    .to_owned(),
            );
        };
        if has_newer_prerelease(r.obs, prefix, current) {
            return Err(
                "pre-release のタグまたは Release があるため release 専用ワーカーを自動起動できない"
                    .to_owned(),
            );
        }
        let base_tag = format!("{prefix}{current}");
        if !is_safe_tag(&base_tag) {
            return Err(
                "基準 tag 名が安全な文字セットを満たさないため release 専用ワーカーを起動できない"
                    .to_owned(),
            );
        }
        Ok(ReleaseWorkerPlan {
            repo: self.repo().clone(),
            default_branch: r.obs.default_branch.clone(),
            prs,
            max_level: requested_max.unwrap_or(Level::Minor),
            base_tag,
            bump_pr_patterns: release.bump_pr_patterns.clone(),
            bump_pr_auto_merge: release.bump_pr_auto_merge,
            worker: release.worker.clone(),
            intent_ids: batch.iter().map(|q| q.id.clone()).collect(),
            targets: callers(batch),
        })
    }

    /// `strategy = "tag"`: 既定の branch へ注釈つきタグを機械作成する。
    fn start_release_tag(&mut self, r: &Round<'_>, batch: &[&ReleaseRequest]) -> bool {
        let prs = merged_union(batch);
        if !r.all_on_default_branch(&prs) {
            self.escalate_batch(
                batch,
                &format!(
                    "{} の merge commit が既定の branch ({}) の祖先でないため自動タグを打てない",
                    numbers(&prs),
                    clean(&r.obs.default_branch, 60)
                ),
            );
            return false;
        }
        let next_tag = match compute_next_tag_for_prs(r, batch, &prs) {
            Ok(t) => t,
            Err(why) => {
                self.escalate_batch(batch, &why);
                return false;
            }
        };
        let last_merged = latest_merge_time(r, batch).unwrap_or(self.now);
        match check_head_ci(r.obs, r.config, self.now, last_merged) {
            CiGate::Pass => {
                self.actions.push(Action::CreateTag {
                    tag: next_tag,
                    commit: r.obs.head_oid.clone(),
                    intent_ids: batch.iter().map(|q| q.id.clone()).collect(),
                    targets: callers(batch),
                    release_workflow: r.config.release.release_workflow.clone(),
                    repo_url: r.obs.url.clone(),
                });
                true
            }
            CiGate::Wait(why, until) => {
                if let Some(at) = until {
                    self.look_again(at);
                }
                self.trace(DecisionTrace::after(
                    "release:queue",
                    format!("wait_tag_ci:{}", short(&r.obs.head_oid)),
                    DecisionRecord::new("wait_release_main_ci", DecisionPhase::Ci, &why)
                        .prs(prs)
                        .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                        .callers(callers(batch))
                        .meta_str("head", &r.obs.head_oid)
                        .meta_str("strategy", "tag"),
                ));
                self.wait(why);
                false
            }
            CiGate::Escalate(why) => {
                self.escalate_batch(batch, &why);
                false
            }
        }
    }

    /// `strategy = "release-pr-bot"`: bot release PR を特定して機械 merge する。
    fn start_release_bot_pr(&mut self, r: &Round<'_>, batch: &[&ReleaseRequest]) -> bool {
        let prs = merged_union(batch);
        if !r.all_on_default_branch(&prs) {
            self.escalate_batch(
                batch,
                &format!(
                    "{} の merge commit が既定の branch ({}) の祖先でない",
                    numbers(&prs),
                    clean(&r.obs.default_branch, 60)
                ),
            );
            return false;
        }
        let bots = r.obs.open_bot_release_prs(r.config);
        if bots.len() > 1 {
            let nums: Vec<u64> = bots.iter().map(|p| p.number).collect();
            self.escalate_batch(
                batch,
                &format!(
                    "bot の release PR が複数開いている ({}) ため自動 merge できない",
                    numbers(&nums)
                ),
            );
            return false;
        }
        let Some(bot) = bots.first().copied() else {
            // 直近に merge された bot release PR があれば、タグ出現を待つ
            if let Some(mp) = r
                .obs
                .recent_merged
                .iter()
                .find(|p| r.obs.is_merged_bot_release_pr(p, r.config))
            {
                let merged_at = mp.merged_at.unwrap_or(self.now);
                let deadline = plus(merged_at, BOT_TAG_WAIT_SECS);
                if self.now < deadline {
                    self.look_again(deadline);
                    let msg = format!(
                        "bot release PR #{} は merge 済み。版のタグが出るのを待つ",
                        mp.number
                    );
                    self.trace(DecisionTrace::after(
                        "release:queue",
                        format!("wait_bot_tag:{}", mp.number),
                        DecisionRecord::new("wait_bot_release_pr", DecisionPhase::Release, &msg)
                            .pr(mp.number)
                            .prs(prs)
                            .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                            .callers(callers(batch))
                            .meta_str("strategy", "release-pr-bot"),
                    ));
                    self.wait(msg);
                } else {
                    self.escalate_batch(
                        batch,
                        &format!(
                            "bot release PR #{} の merge 後に版のタグが出なかった",
                            mp.number
                        ),
                    );
                }
                return false;
            }
            let base_time = latest_merge_time(r, batch)
                .max(batch.iter().map(|q| q.approved_at).max())
                .unwrap_or(self.now);
            let settled = plus(base_time, SETTLE_SECS);
            if self.now < settled {
                self.look_again(settled);
                let msg = "bot の release PR が開くのを待つ";
                self.trace(DecisionTrace::after(
                    "release:queue",
                    "wait_bot_open",
                    DecisionRecord::new("wait_bot_release_pr", DecisionPhase::Release, msg)
                        .prs(prs)
                        .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                        .callers(callers(batch))
                        .meta_str("strategy", "release-pr-bot"),
                ));
                self.wait(msg);
            } else {
                self.escalate_batch(batch, "bot の release PR が見つからない");
            }
            return false;
        };
        // 変更ファイルが版/CHANGELOG 系のみか
        if bot.files_truncated || bot.files.is_empty() {
            self.escalate_batch(
                batch,
                &format!(
                    "bot release PR #{} の変更ファイル一覧を確かめられない",
                    bot.number
                ),
            );
            return false;
        }
        if let Some(bad) = bot
            .files
            .iter()
            .find(|f| !is_bot_release_file(f, &r.config.release.bump_pr_patterns))
        {
            self.escalate_batch(
                batch,
                &format!(
                    "bot release PR #{} に版・CHANGELOG 以外の変更がある ({})",
                    bot.number,
                    clean(bad, 60)
                ),
            );
            return false;
        }
        // 版の安全性確認
        let extracted =
            extract_version_from_pr(&bot.title, &bot.head_ref, &r.config.release.tag_prefix);
        if let Err(why) = verify_extracted_version(r.obs, r.config, batch, extracted) {
            self.escalate_batch(batch, &format!("bot release PR #{}: {why}", bot.number));
            return false;
        }
        let base_time = latest_merge_time(r, batch).unwrap_or(self.now);
        match check_release_pr_ready(r.obs, r.config, bot, self.now, base_time, true) {
            CiGate::Pass => {}
            CiGate::Wait(why, until) => {
                if let Some(at) = until {
                    self.look_again(at);
                }
                self.trace(DecisionTrace::after(
                    "release:queue",
                    format!("wait_bot_ci:{}:{}", bot.number, short(&bot.head_oid)),
                    DecisionRecord::new("wait_bot_release_pr", DecisionPhase::Ci, &why)
                        .pr(bot.number)
                        .prs(prs)
                        .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                        .callers(callers(batch))
                        .meta_str("head", &bot.head_oid)
                        .meta_str("strategy", "release-pr-bot"),
                ));
                self.wait(why);
                return false;
            }
            CiGate::Escalate(why) => {
                self.escalate_batch(batch, &why);
                return false;
            }
        }
        let method = match release_merge_method(r.config, r.obs) {
            Ok(m) => m,
            Err(why) => {
                self.escalate_batch(batch, &why);
                return false;
            }
        };
        self.actions.push(Action::ExecuteReleasePrMerge {
            pr: bot.number,
            head: bot.head_oid.clone(),
            method,
            kind: "release-pr-bot",
            intent_ids: batch.iter().map(|q| q.id.clone()).collect(),
            targets: callers(batch),
        });
        true
    }

    /// `strategy = "workflow-dispatch"`: 既定 branch の CI 全通過を確認し、workflow を 1 回起動する。
    fn start_release_workflow_dispatch(
        &mut self,
        r: &Round<'_>,
        batch: &[&ReleaseRequest],
    ) -> bool {
        let Some(workflow) = r.config.release.workflow.clone() else {
            self.escalate_batch(
                batch,
                "release.strategy = workflow-dispatch だが release.workflow が設定されていない",
            );
            return false;
        };
        let prs = merged_union(batch);
        if !r.all_on_default_branch(&prs) {
            self.escalate_batch(
                batch,
                &format!(
                    "{} の merge commit が既定の branch ({}) の祖先でない",
                    numbers(&prs),
                    clean(&r.obs.default_branch, 60)
                ),
            );
            return false;
        }
        let last_merged = latest_merge_time(r, batch).unwrap_or(self.now);
        match check_head_ci(r.obs, r.config, self.now, last_merged) {
            CiGate::Pass => {
                let git_ref = r
                    .config
                    .release
                    .workflow_ref
                    .clone()
                    .unwrap_or_else(|| r.obs.default_branch.clone());
                self.actions.push(Action::DispatchReleaseWorkflow {
                    workflow: workflow.clone(),
                    git_ref,
                    head_oid: r.obs.head_oid.clone(),
                    intent_ids: batch.iter().map(|q| q.id.clone()).collect(),
                    targets: callers(batch),
                });
                true
            }
            CiGate::Wait(why, until) => {
                if let Some(at) = until {
                    self.look_again(at);
                }
                self.trace(DecisionTrace::after(
                    "release:queue",
                    format!("wait_dispatch_ci:{workflow}:{}", short(&r.obs.head_oid)),
                    DecisionRecord::new("wait_release_main_ci", DecisionPhase::Ci, &why)
                        .prs(prs)
                        .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                        .callers(callers(batch))
                        .meta_str("head", &r.obs.head_oid)
                        .meta_str("workflow", &workflow)
                        .meta_str("strategy", "workflow-dispatch"),
                ));
                self.wait(why);
                false
            }
            CiGate::Escalate(why) => {
                self.escalate_batch(batch, &why);
                false
            }
        }
    }

    /// `strategy = "bump-pr"` で open な版上げ PR があるときの自動 merge 判定。
    /// 実行または escalate したら true (呼び出し元は Bump::Wait に戻らず終了する)。待機なら false ではなく waiting_reason を設定して true。
    fn start_bump_pr_open(&mut self, r: &Round<'_>, left: &Left<'_>) -> bool {
        let batch = ready_release_batch(r, left);
        if batch.is_empty() {
            return false;
        }
        if self.state.circuit.release_breaker.open {
            self.wait(self.breaker_reason(LeasePurpose::Release));
            return false;
        }
        if batch.iter().all(|q| r.released_tag(&q.requires).is_some()) {
            return false;
        }
        let open = r.obs.open_bump_pr_details(r.config);
        if open.len() > 1 {
            let nums: Vec<u64> = open.iter().map(|p| p.number).collect();
            self.escalate_batch(
                &batch,
                &format!(
                    "版上げ PR が複数開いている ({}) ため自動 merge できない",
                    numbers(&nums)
                ),
            );
            return true;
        }
        let Some(pr) = open.first().copied() else {
            return false;
        };
        let prs = merged_union(&batch);
        if !r.all_on_default_branch(&prs) {
            self.escalate_batch(
                &batch,
                &format!(
                    "{} の merge commit が既定の branch ({}) の祖先でない",
                    numbers(&prs),
                    clean(&r.obs.default_branch, 60)
                ),
            );
            return true;
        }
        if !pr.base_ref.is_empty() && pr.base_ref != r.obs.default_branch {
            self.escalate_batch(
                &batch,
                &format!(
                    "版上げ PR #{} の base が既定の branch でない ({})",
                    pr.number,
                    clean(&pr.base_ref, 60)
                ),
            );
            return true;
        }
        // 変更ファイルがすべて bump_pr_patterns に一致すること
        if pr.files_truncated || pr.files.is_empty() {
            self.escalate_batch(
                &batch,
                &format!(
                    "版上げ PR #{} の変更ファイル一覧を確かめられない",
                    pr.number
                ),
            );
            return true;
        }
        if let Some(bad) = pr.files.iter().find(|f| {
            !r.config
                .release
                .bump_pr_patterns
                .iter()
                .any(|pat| path_matches(pat, f))
        }) {
            self.escalate_batch(
                &batch,
                &format!(
                    "版上げ PR #{} に bump_pr_patterns 外のファイル変更がある ({})",
                    pr.number,
                    clean(bad, 60)
                ),
            );
            return true;
        }
        // 版の安全性確認
        let extracted =
            extract_version_from_pr(&pr.title, &pr.head_ref, &r.config.release.tag_prefix);
        if let Err(why) = verify_extracted_version(r.obs, r.config, &batch, extracted) {
            self.escalate_batch(&batch, &format!("版上げ PR #{}: {why}", pr.number));
            return true;
        }
        let base_time = latest_merge_time(r, &batch).unwrap_or(self.now);
        match check_release_pr_ready(r.obs, r.config, pr, self.now, base_time, false) {
            CiGate::Pass => {}
            CiGate::Wait(why, until) => {
                if let Some(at) = until {
                    self.look_again(at);
                }
                self.trace(DecisionTrace::after(
                    "release:queue",
                    format!("wait_bump_ci:{}:{}", pr.number, short(&pr.head_oid)),
                    DecisionRecord::new("wait_release_bump_pr", DecisionPhase::Ci, &why)
                        .pr(pr.number)
                        .prs(prs)
                        .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                        .callers(callers(&batch))
                        .meta_str("head", &pr.head_oid)
                        .meta_str("strategy", "bump-pr"),
                ));
                self.wait(why);
                return false;
            }
            CiGate::Escalate(why) => {
                self.escalate_batch(&batch, &why);
                return true;
            }
        }
        let method = match release_merge_method(r.config, r.obs) {
            Ok(m) => m,
            Err(why) => {
                self.escalate_batch(&batch, &why);
                return true;
            }
        };
        self.actions.push(Action::ExecuteReleasePrMerge {
            pr: pr.number,
            head: pr.head_oid.clone(),
            method,
            kind: "bump-pr",
            intent_ids: batch.iter().map(|q| q.id.clone()).collect(),
            targets: callers(&batch),
        });
        true
    }

    /// `strategy = "bump-pr"` で版上げ PR が MERGED かつ対応する版タグがまだ無いとき、同 tree 最適化または main CI 通過後にタグを作成する。
    /// 処理 (タグ作成・待機・escalate) を引き受けたら true (この tick で他 PR を merge しない)。
    fn handle_merged_bump_pr(&mut self, r: &Round<'_>, left: &Left<'_>) -> bool {
        let batch = ready_release_batch(r, left);
        if batch.is_empty() {
            return false;
        }
        if self.state.circuit.release_breaker.open {
            return false;
        }
        if batch.iter().all(|q| r.released_tag(&q.requires).is_some()) {
            return false;
        }
        // 直近の merged 版上げ PR (既定 branch 宛て・次版が読める・まだタグが無い) を探す
        let Some((mp, extracted)) = find_untagged_merged_bump_pr(r) else {
            return false;
        };
        let prs = merged_union(&batch);
        if !r.all_on_default_branch(&prs) {
            self.escalate_batch(
                &batch,
                &format!(
                    "{} の merge commit が既定の branch ({}) の祖先でないためタグを打てない",
                    numbers(&prs),
                    clean(&r.obs.default_branch, 60)
                ),
            );
            return true;
        }
        // 変更ファイル確認
        if mp.files_truncated || mp.files.is_empty() {
            self.escalate_batch(
                &batch,
                &format!(
                    "版上げ PR #{} の変更ファイル一覧を確かめられない",
                    mp.number
                ),
            );
            return true;
        }
        if let Some(bad) = mp.files.iter().find(|f| {
            !r.config
                .release
                .bump_pr_patterns
                .iter()
                .any(|pat| path_matches(pat, f))
        }) {
            self.escalate_batch(
                &batch,
                &format!(
                    "merge 済みの版上げ PR #{} に bump_pr_patterns 外の変更がある ({})",
                    mp.number,
                    clean(bad, 60)
                ),
            );
            return true;
        }
        let next_tag = match verify_extracted_version(r.obs, r.config, &batch, extracted) {
            Ok(t) => t,
            Err(why) => {
                self.escalate_batch(&batch, &format!("版上げ PR #{}: {why}", mp.number));
                return true;
            }
        };
        // 同 tree 最適化: merge commit の tree が版上げ PR head の tree と一致し、PR 時点と第 1 親の CI が全通過なら main CI 二重待ちを省略
        if same_tree_ci_ok(r.obs, mp, r.config) {
            let ids: Vec<String> = batch.iter().map(|q| q.id.clone()).collect();
            let who = callers(&batch);
            self.trace(DecisionTrace::before(
                format!("release:same_tree:{}", mp.number),
                format!("same_tree:{}:{next_tag}", mp.number),
                DecisionRecord::new(
                    "release_same_tree_shortcut",
                    DecisionPhase::Release,
                    format!(
                        "版上げ PR #{} と main の tree が一致したため main CI 二重待ちを省略して {next_tag} を作成",
                        mp.number
                    ),
                )
                .pr(mp.number)
                .prs(prs)
                .intent_ids(ids.clone())
                .callers(who.clone())
                .meta_str("tag", &next_tag)
                .meta_str("strategy", "bump-pr"),
            ));
            self.actions.push(Action::CreateTag {
                tag: next_tag,
                commit: r.obs.head_oid.clone(),
                intent_ids: ids,
                targets: who,
                release_workflow: r.config.release.release_workflow.clone(),
                repo_url: r.obs.url.clone(),
            });
            return true;
        }
        let base_time = mp.merged_at.unwrap_or(self.now);
        match check_head_ci(r.obs, r.config, self.now, base_time) {
            CiGate::Pass => {
                self.actions.push(Action::CreateTag {
                    tag: next_tag,
                    commit: r.obs.head_oid.clone(),
                    intent_ids: batch.iter().map(|q| q.id.clone()).collect(),
                    targets: callers(&batch),
                    release_workflow: r.config.release.release_workflow.clone(),
                    repo_url: r.obs.url.clone(),
                });
                true
            }
            CiGate::Wait(why, until) => {
                if let Some(at) = until {
                    self.look_again(at);
                }
                let msg = format!("版上げ PR #{} merge 後の main CI を待つ ({why})", mp.number);
                self.trace(DecisionTrace::after(
                    "release:queue",
                    format!("wait_main_ci:{}:{}", mp.number, short(&r.obs.head_oid)),
                    DecisionRecord::new("wait_release_main_ci", DecisionPhase::Ci, &msg)
                        .pr(mp.number)
                        .prs(prs)
                        .intent_ids(batch.iter().map(|q| q.id.clone()).collect())
                        .callers(callers(&batch))
                        .meta_str("head", &r.obs.head_oid)
                        .meta_str("strategy", "bump-pr"),
                ));
                self.wait(msg);
                true
            }
            CiGate::Escalate(why) => {
                self.escalate_batch(&batch, &why);
                true
            }
        }
    }

    /// release 専用ワーカーの停止 (`Asking` / `Ended`) で担当 batch を `escalated` に返す。
    ///
    /// - ローカル依頼には `escalate_batch` で `Escalated` を通知して閉じる
    /// - `mirror.enabled` 環境で `pjp-mq:release-*` ラベルが残って次 tick で再起動ループするのを防ぐため、
    ///   該当 batch の依頼を `closed_releases`・`mirror_cleanup_kinds` に積んでラベルを外す
    /// - ローカル依頼が無い (mirror 合成依頼のみ) 場合は通知先が無いため、`release_breaker` も開いて無限再起動を遮断する
    fn escalate_worker_batch(&mut self, batch: &[&ReleaseRequest], why: &str) {
        let has_local = batch.iter().any(|q| !is_mirror_intent_id(&q.id));
        for q in batch {
            self.closed_releases.insert(q.id.clone());
            let kind = match q.mode {
                ReleaseMode::Train => MirrorKind::ReleaseTrain,
                ReleaseMode::Now => MirrorKind::ReleaseNow,
            };
            for pr in &q.requires {
                self.mirror_cleanup_kinds.insert((*pr, kind));
            }
        }
        self.escalate_batch(batch, why);
        if !has_local {
            self.actions.push(Action::OpenReleaseBreaker {
                why: why.to_owned(),
            });
        }
    }

    /// 機械 release が自動処理できない理由を元会話へ返し、該当依頼を終える。
    fn escalate_batch(&mut self, batch: &[&ReleaseRequest], why: &str) {
        let local_batch: Vec<&ReleaseRequest> = batch
            .iter()
            .copied()
            .filter(|q| !is_mirror_intent_id(&q.id))
            .collect();
        if local_batch.is_empty() {
            self.wait(why);
            return;
        }
        let ids: Vec<String> = local_batch.iter().map(|q| q.id.clone()).collect();
        self.emit(EventDraft {
            kind: EventKind::Escalated,
            pr: None,
            intent_ids: ids,
            targets: callers(&local_batch),
            summary: format!("{}: {why}", self.repo()),
            detail: Some(
                "自動で release を進められないため元会話へ返した。条件を確認して手で進めるか、修正後に依頼し直す"
                    .to_owned(),
            ),
            tag: None,
            url: None,
            merge_sha: None,
        });
    }

    /// release の番を代表会話へ渡す。遮断器が開いている・渡せる会話が無いなら始めない。
    fn start_release_turn(&mut self, r: &Round<'_>, batch: &[&ReleaseRequest]) -> bool {
        let breaker = &self.state.circuit.release_breaker;
        if breaker.open {
            self.wait(self.breaker_reason(LeasePurpose::Release));
            return false;
        }
        // 前の番が 2 回続けて実らなかったら (版が出ないまま札が切れた・番の知らせが届かなかった)、遮断器を開いて人に渡す
        let since = self
            .state
            .events
            .iter()
            .filter(|e| e.kind == EventKind::Released)
            .map(|e| e.at)
            .chain(breaker.reset_at)
            .max();
        let given = self
            .state
            .kept_turns(LeasePurpose::Release)
            .filter(|e| since.is_none_or(|s| e.at > s))
            .count();
        let prs = merged_union(batch);
        if given >= MAX_TURNS {
            let why = format!(
                "release の番を {given} 回渡したが、{} を含む版のタグが付かなかった",
                numbers(&prs)
            );
            self.actions
                .push(Action::OpenReleaseBreaker { why: why.clone() });
            let mut e = escalation(self.state, None, &why, after_repair(self.repo()));
            e.targets = callers(batch);
            self.emit(e);
            self.wait(why);
            return false;
        }
        let Some(who) = self.representative(&callers(batch), LeasePurpose::Release) else {
            self.wait("release の番を渡せる会話が無い (承認した会話で pjp mq wait を打つ)");
            return false;
        };
        let lease = self.lease_for(
            LeasePurpose::Release,
            &who,
            format!("{} の release の番 ({})", numbers(&prs), who.label()),
            batch.iter().map(|q| q.id.clone()).collect(),
        );
        self.actions
            .push(Action::AcquireReleaseLease(lease.clone()));
        let e = self.release_turn(r, &lease, batch, &who);
        self.emit(e);
        true
    }

    fn release_turn(
        &self,
        r: &Round<'_>,
        lease: &LeaseDraft,
        batch: &[&ReleaseRequest],
        who: &CallerInfo,
    ) -> EventDraft {
        let repo = self.repo();
        let until = clock(plus(self.now, lease.ttl_seconds));
        let prs = merged_union(batch);
        let bump = bump_merge_note(r.config.release.bump_pr_auto_merge);
        // まとめた承認のうち、いちばん低い上限に合わせる
        let level = batch
            .iter()
            .filter_map(|q| q.max_level)
            .min()
            .map_or_else(String::new, |l| {
                format!("上げてよい版は {} まで。", l.name())
            });
        EventDraft {
            kind: EventKind::ReleaseTurn,
            pr: None,
            intent_ids: lease.intent_ids.clone(),
            targets: vec![who.clone()],
            summary: format!(
                "{repo} の release の番 (この会話が依頼した承認。{} を 1 回で出す・札は {until} まで)",
                numbers(&prs)
            ),
            detail: Some(format!(
                "この repo の release の手順で 1 回だけ出す。{level}{bump}。長引くなら pjp mq lease renew {repo}、済んだら pjp mq lease release {repo} --purpose release を打つ (版のタグの無い release なら --done を付ける。出せない・ユーザーに聞き直すときも返し、続けるときは承認を出し直す)"
            )),
            tag: None,
            url: None,
            merge_sha: None,
        }
    }

    /// 知らせの無い番の札 `l` の知らせを作り直す。
    fn tell_turn(&mut self, r: &Round<'_>, l: &Lease) {
        let draft = LeaseDraft {
            owner: l.owner.clone(),
            ttl_seconds: l.expires_at.secs - self.now.secs,
            reason: l.reason.clone(),
            intent_ids: l.intent_ids.clone(),
        };
        let owner = |c: &&CallerInfo| c.key() == l.owner;
        let e = match l.purpose {
            LeasePurpose::Merge => {
                let Some(m) = r
                    .merges
                    .iter()
                    .find(|m| m.intent_ids.iter().any(|i| l.intent_ids.contains(i)))
                else {
                    return;
                };
                let Some(who) = m.callers.iter().find(owner).or(m.callers.last()).cloned() else {
                    return;
                };
                let method = method_of(r.config, m, r.obs).unwrap_or(MergeMethod::Merge);
                self.merge_turn(&draft, m, method, &who, r.of(m))
            }
            LeasePurpose::Release => {
                let batch: Vec<&ReleaseRequest> = r
                    .releases
                    .iter()
                    .filter(|q| l.intent_ids.contains(&q.id))
                    .collect();
                let list = callers(&batch);
                let Some(who) = list.iter().find(owner).or(list.last()).cloned() else {
                    return;
                };
                self.release_turn(r, &draft, &batch, &who)
            }
        };
        self.emit(e);
    }

    fn lease_for(
        &self,
        purpose: LeasePurpose,
        who: &CallerInfo,
        reason: String,
        intent_ids: Vec<String>,
    ) -> LeaseDraft {
        LeaseDraft {
            owner: who.key(),
            ttl_seconds: purpose.default_ttl(),
            reason,
            intent_ids,
        }
    }

    /// 番を渡す会話: 届く会話 (待っているか、端末があって前の番を送れた) のうち、待っている会話 → 前の番と違う会話 → 後から承認した会話の順。
    fn representative(&self, callers: &[CallerInfo], purpose: LeasePurpose) -> Option<CallerInfo> {
        let last = self
            .state
            .turns(purpose)
            .last()
            .and_then(|e| e.targets.first())
            .map(CallerInfo::key);
        callers
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let key = c.key();
                let waiting = self.state.waiting.contains(&key);
                let pushable = c.terminal.is_some() && !self.state.unreachable.contains(&key);
                (waiting || pushable).then(|| ((waiting, last.as_ref() != Some(&key), i), c))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, c)| c.clone())
    }

    fn breaker_reason(&self, which: LeasePurpose) -> String {
        let b = match which {
            LeasePurpose::Merge => &self.state.circuit.merge_breaker,
            LeasePurpose::Release => &self.state.circuit.release_breaker,
        };
        format!(
            "{} が続けて失敗したので止めている ({})。直したら pjp mq resume {}",
            which.name(),
            b.error.as_deref().unwrap_or("?"),
            self.repo()
        )
    }

    /// 始めるものが無いときのわけ。
    fn explain_idle(&mut self, left: &Left<'_>) {
        if left.merges.is_empty() && left.releases.is_empty() {
            return;
        }
        self.wait("GitHub が動くのを待つ");
    }

    /// `mirror.enabled == true` のとき、PR ラベルの付与・自動削除アクションを算出する。
    fn sync_mirror_labels(&mut self, r: &Round<'_>, left: &Left<'_>) {
        if !r.config.mirror.enabled {
            return;
        }
        let prefix = &r.config.mirror.label_prefix;
        let merge_label = MirrorKind::Merge.label_name(prefix);
        let train_label = MirrorKind::ReleaseTrain.label_name(prefix);
        let now_label = MirrorKind::ReleaseNow.label_name(prefix);

        // この tick で即 merge / 即 release 完了する PR には新規ラベル付与を省く
        let merging_now: BTreeSet<u64> = self
            .actions
            .iter()
            .filter_map(|a| match a {
                Action::ExecuteMerge { pr, .. } => Some(*pr),
                _ => None,
            })
            .collect();
        let tagging_now_ids: BTreeSet<&str> = self
            .actions
            .iter()
            .filter_map(|a| match a {
                Action::CreateTag {
                    intent_ids,
                    release_workflow: None,
                    ..
                } => Some(intent_ids.iter().map(String::as_str)),
                _ => None,
            })
            .flatten()
            .collect();

        // 1. 現在有効に維持すべきラベル (ローカル + 検証済み合成承認)
        let mut want_keep: BTreeMap<u64, BTreeSet<String>> = BTreeMap::new();
        let mut want_add: BTreeMap<u64, BTreeSet<String>> = BTreeMap::new();
        for m in &left.merges {
            want_keep
                .entry(m.pr)
                .or_default()
                .insert(merge_label.clone());
            let has_local = m.intent_ids.iter().any(|id| !is_mirror_intent_id(id));
            if has_local && !merging_now.contains(&m.pr) {
                want_add
                    .entry(m.pr)
                    .or_default()
                    .insert(merge_label.clone());
            }
        }
        for q in &left.releases {
            let label = match q.mode {
                ReleaseMode::Train => &train_label,
                ReleaseMode::Now => &now_label,
            };
            let is_local = !is_mirror_intent_id(&q.id);
            let finishing_now = tagging_now_ids.contains(q.id.as_str());
            for pr in &q.requires {
                want_keep.entry(*pr).or_default().insert(label.clone());
                if is_local && !finishing_now {
                    want_add.entry(*pr).or_default().insert(label.clone());
                }
            }
        }

        // 2. ローカル依頼に未付与のミラーラベルを追加
        let mut added_any = false;
        for (pr_num, labels) in &want_add {
            let Some(pr) = r.pr(*pr_num) else {
                continue;
            };
            if pr.state == PrState::Closed {
                continue;
            }
            for label in labels {
                if label == &merge_label && pr.state != PrState::Open {
                    continue;
                }
                if !pr.labels.iter().any(|l| l == label) {
                    self.actions.push(Action::AddMirrorLabel {
                        pr: *pr_num,
                        label: label.clone(),
                    });
                    added_any = true;
                }
            }
        }

        // 3. 失効した本人承認ラベルをクリーンアップ候補へ追加
        for rej in &r.mirror_rejected {
            if rej.code.is_invalidated_approval() {
                self.mirror_cleanup_kinds.insert((rej.pr, rej.kind));
            }
        }

        // 4. 不要になった `<prefix>*` ラベルを削除
        let mut to_remove: BTreeSet<(u64, String)> = BTreeSet::new();
        for pr in r.prs.values() {
            let kept = want_keep.get(&pr.number);
            let is_kept = |l: &str| kept.is_some_and(|s| s.contains(l));
            for label in &pr.labels {
                if !is_prefixed_label(prefix, label) || is_kept(label) {
                    continue;
                }
                match pr.state {
                    PrState::Closed => {
                        to_remove.insert((pr.number, label.clone()));
                    }
                    PrState::Merged => {
                        if label == &merge_label {
                            to_remove.insert((pr.number, label.clone()));
                        } else if let Some(kind) = MirrorKind::from_label(prefix, label) {
                            let explicitly_cleaned =
                                self.mirror_cleanup_kinds.contains(&(pr.number, kind));
                            let already_released = r
                                .released_tag(&[pr.number])
                                .is_some_and(|t| r.release_workflow_state(t) == CheckResult::Pass);
                            if explicitly_cleaned || already_released {
                                to_remove.insert((pr.number, label.clone()));
                            }
                        } else {
                            // 未知の `<prefix>*` ラベルが MERGED PR に残っている場合もクリーンアップ
                            to_remove.insert((pr.number, label.clone()));
                        }
                    }
                    PrState::Open => {
                        if let Some(kind) = MirrorKind::from_label(prefix, label)
                            && self.mirror_cleanup_kinds.contains(&(pr.number, kind))
                        {
                            to_remove.insert((pr.number, label.clone()));
                        }
                    }
                }
            }
        }
        let removed_any = !to_remove.is_empty();
        for (pr, label) in to_remove {
            self.actions.push(Action::RemoveMirrorLabel { pr, label });
        }

        // 5. 次回 tick でもミラー処理を継続すべきか (合成承認が残っている、またはラベル同期を行った)
        let has_mirror_merge = left
            .merges
            .iter()
            .any(|m| m.intent_ids.iter().all(|id| is_mirror_intent_id(id)));
        let has_mirror_release = left.releases.iter().any(|q| is_mirror_intent_id(&q.id));
        self.mirror_has_work = has_mirror_merge || has_mirror_release || added_any || removed_any;
    }

    /// 依頼の今を写しに書く (`fallback` は止めているわけ)。
    fn describe(&mut self, r: &Round<'_>, left: &Left<'_>, fallback: &str) {
        let updating_now: BTreeSet<u64> = self
            .actions
            .iter()
            .filter_map(|a| match a {
                Action::UpdateBranch { pr, .. } => Some(*pr),
                _ => None,
            })
            .collect();
        let acting_merge_prs: BTreeSet<u64> = self
            .actions
            .iter()
            .filter_map(|a| match a {
                Action::ExecuteMerge { pr, .. }
                | Action::UpdateBranch { pr, .. }
                | Action::LogShadowMerge { pr, .. } => Some(*pr),
                Action::EmitEvent(e) if e.kind == EventKind::MergeTurn => e.pr,
                _ => None,
            })
            .collect();
        let active_updater = self.active_update_branch_pr(r, left);
        for m in &left.merges {
            let mut display_head = self.state.effective_head(m).to_owned();
            let state = match r.of(m) {
                h if h.ready() => self
                    .held_back(r, left, m)
                    .unwrap_or_else(|| pick(fallback, "進められる")),
                Health::Waiting(why, at) => {
                    if let Some(at) = at {
                        self.look_again(*at);
                    }
                    why.clone()
                }
                Health::AcceptUpdatedHead { new_head, .. } => {
                    display_head.clone_from(new_head);
                    let base = r
                        .pr(m.pr)
                        .map(|p| clean(&p.base_ref, 60))
                        .unwrap_or_else(|| "base".to_owned());
                    let att = self.state.branch_update_for(m).map_or(1, |u| u.attempts);
                    format!(
                        "最新 {base} 取り込み後の CI 登録を待つ (試行 {att}/{})",
                        r.config.merge.max_update_branch_attempts
                    )
                }
                Health::NeedsUpdateBranch {
                    base_ref,
                    next_attempt,
                    ..
                } => {
                    let base = clean(base_ref, 60);
                    if updating_now.contains(&m.pr) {
                        format!(
                            "最新 {base} を取り込み中 (試行 {next_attempt}/{})",
                            r.config.merge.max_update_branch_attempts
                        )
                    } else if let Some(other) = active_updater.filter(|&o| o != m.pr) {
                        format!("#{other} の最新 base 取り込み・merge の後に更新する")
                    } else {
                        self.held_back(r, left, m).unwrap_or_else(|| {
                            pick(
                                fallback,
                                &format!(
                                    "最新 {base} の取り込み待ち (試行 {next_attempt}/{})",
                                    r.config.merge.max_update_branch_attempts
                                ),
                            )
                        })
                    }
                }
                // 札の番に当たる依頼は、直すことがあっても残っている
                Health::Broken(why)
                | Health::ShadowNeedsUpdateBranch { reason: why, .. }
                | Health::Held(why)
                | Health::UnauthorizedAuthor(why) => why.clone(),
                Health::UpdateLimitExceeded { attempts, limit } => {
                    format!("最新 base への自動更新が上限 ({attempts}/{limit} 回) に達した")
                }
                Health::Stale(h) => format!("head が {} に替わった", short(h)),
                _ => String::new(),
            };
            let until = expiry(m.latest_at, m.expires_at, r.config);
            self.look_again(until);
            let pr_obs = r.pr(m.pr);
            let checks = pr_obs.and_then(|p| {
                check_summary_view(&p.check_summary(&r.config.merge.advisory_checks))
            });
            self.record_merge_wait_trace(
                r,
                left,
                m,
                &display_head,
                &state,
                checks.as_ref(),
                fallback,
                &updating_now,
                &acting_merge_prs,
                active_updater,
            );
            self.view.pending_merges.push(MergeView {
                pr: m.pr,
                url: pr_obs
                    .and_then(|p| safe_url(&p.url))
                    .or_else(|| Some(fallback_pr_url(&r.obs.url, self.repo(), m.pr))),
                title: pr_obs.and_then(|p| clean_opt(&p.title, TITLE_MAX)),
                head: display_head,
                state,
                checks,
                approved_at: m.approved_at,
                expires_at: until,
                intent_ids: m.intent_ids.clone(),
                callers: m.callers.iter().map(CallerInfo::label).collect(),
            });
        }
        for q in &left.releases {
            let missing: Vec<u64> = q
                .requires
                .iter()
                .copied()
                .filter(|n| r.merged(*n).is_none())
                .collect();
            let state = if missing.is_empty() {
                pick(fallback, "merge は済んだ")
            } else {
                format!("{} の merge を待つ", numbers(&missing))
            };
            if !missing.is_empty() {
                let csv = missing
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                self.trace(DecisionTrace::after(
                    format!("release:prs:{}", q.id),
                    format!("wait_prs:{csv}"),
                    DecisionRecord::new("wait_release_prs", DecisionPhase::Release, &state)
                        .prs(q.requires.clone())
                        .intent_ids(vec![q.id.clone()])
                        .caller(q.caller.clone())
                        .meta_raw("missing_prs", serde_json::json!(missing))
                        .meta_str("mode", q.mode.name()),
                ));
            } else if let Some(lease) = &self.view.lease {
                self.trace(DecisionTrace::after(
                    "release:queue",
                    format!("wait_lease:{}:{}", lease.purpose.name(), lease.owner),
                    DecisionRecord::new(
                        "wait_release_lease",
                        DecisionPhase::Release,
                        format!(
                            "{} の占有札 ({}) の完了を待つ",
                            lease.purpose.name(),
                            lease.owner
                        ),
                    )
                    .prs(q.requires.clone())
                    .intent_ids(vec![q.id.clone()])
                    .caller(q.caller.clone())
                    .meta_str("lease_owner", &lease.owner)
                    .meta_str("lease_purpose", lease.purpose.name())
                    .meta_str("mode", q.mode.name()),
                ));
            } else if !fallback.is_empty() {
                let open_bumps = r.obs.open_bump_prs(r.config);
                let fp = if open_bumps.is_empty() {
                    format!("wait_fallback:{fallback}")
                } else {
                    let nums = open_bumps
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(",");
                    format!("wait_bump_open:{nums}")
                };
                self.trace(DecisionTrace::after(
                    "release:queue",
                    fp,
                    DecisionRecord::new("wait_release_bump_pr", DecisionPhase::Release, fallback)
                        .opt_pr(open_bumps.first().copied())
                        .prs(q.requires.clone())
                        .intent_ids(vec![q.id.clone()])
                        .caller(q.caller.clone())
                        .meta_str("mode", q.mode.name()),
                ));
            }
            let until = expiry(q.approved_at, q.expires_at, r.config);
            self.look_again(until);
            let require_prs = q
                .requires
                .iter()
                .map(|&n| r.pr_link(self.repo(), n))
                .collect();
            self.view.pending_releases.push(ReleaseView {
                intent_id: q.id.clone(),
                mode: q.mode,
                requires: q.requires.clone(),
                require_prs,
                state,
                approved_at: q.approved_at,
                expires_at: until,
                caller: q.caller.label(),
            });
        }
        self.populate_activity(r, left);
    }

    /// 待機中の merge 依頼 1 件について、エッジトリガ意思決定トレースを組み立てる。
    #[expect(
        clippy::too_many_arguments,
        reason = "describe から 1 か所だけ待機判定の文脈をそのまま渡す"
    )]
    fn record_merge_wait_trace(
        &mut self,
        r: &Round<'_>,
        left: &Left<'_>,
        m: &MergeRequest,
        display_head: &str,
        state_text: &str,
        checks: Option<&CheckSummaryView>,
        fallback: &str,
        updating_now: &BTreeSet<u64>,
        acting_merge_prs: &BTreeSet<u64>,
        active_updater: Option<u64>,
    ) {
        if acting_merge_prs.contains(&m.pr) {
            return;
        }
        let rec = self.state.branch_update_for(m);
        let eff_head = self.state.effective_head(m);
        let slot = format!("merge:{}", m.pr);
        let max_att = u64::from(r.config.merge.max_update_branch_attempts);

        let attach_common = |mut d: DecisionRecord| -> DecisionRecord {
            d = d
                .pr(m.pr)
                .intent_ids(m.intent_ids.clone())
                .callers(m.callers.clone())
                .meta_str("head", display_head);
            if let Some(u) = rec {
                d = d
                    .meta_u64("attempt", u64::from(u.attempts))
                    .meta_u64("max_attempts", max_att);
            }
            if let Some(c) = checks {
                if !c.pending_names.is_empty() {
                    d = d.meta_raw("checks_pending", serde_json::json!(c.pending_names));
                }
                if !c.failed_names.is_empty() {
                    d = d.meta_raw("checks_failed", serde_json::json!(c.failed_names));
                }
            }
            d
        };

        match r.of(m) {
            Health::AcceptUpdatedHead { new_head, .. } => {
                let d = attach_common(DecisionRecord::new(
                    "wait_ci_settle",
                    DecisionPhase::Ci,
                    state_text,
                ))
                .meta_str("new_head", new_head);
                self.trace(DecisionTrace::after(
                    slot,
                    format!("wait_ci_settle:{new_head}"),
                    d,
                ));
            }
            Health::Waiting(why, _) => {
                let (decision, phase, fp) = if let Some(u) =
                    rec.filter(|u| u.pending_from_head.as_deref() == Some(eff_head))
                {
                    (
                        "wait_update_branch_reflect",
                        DecisionPhase::UpdateBranch,
                        format!("reflect:{eff_head}:{}", u.attempts),
                    )
                } else if why.contains("CI 登録を待つ") {
                    (
                        "wait_ci_settle",
                        DecisionPhase::Ci,
                        format!("wait_ci_settle:{eff_head}"),
                    )
                } else if why.contains("check を待つ") {
                    ("wait_ci", DecisionPhase::Ci, format!("wait_ci:{eff_head}"))
                } else if why.contains("競合を計算") {
                    (
                        "wait_mergeable",
                        DecisionPhase::Ci,
                        format!("wait_mergeable:{eff_head}"),
                    )
                } else if why.contains("追従状態を確認") {
                    (
                        "wait_base_sync",
                        DecisionPhase::UpdateBranch,
                        format!("wait_base_sync:{eff_head}"),
                    )
                } else {
                    (
                        "wait_checks_appear",
                        DecisionPhase::Ci,
                        format!("wait_checks_appear:{eff_head}"),
                    )
                };
                let d = attach_common(DecisionRecord::new(decision, phase, why));
                let trace = if updating_now.contains(&m.pr) {
                    DecisionTrace::after(slot, fp, d)
                } else {
                    DecisionTrace::before(slot, fp, d)
                };
                self.trace(trace);
            }
            Health::NeedsUpdateBranch { .. } => {
                if let Some(other) = active_updater.filter(|&o| o != m.pr) {
                    let d = attach_common(DecisionRecord::new(
                        "wait_update_slot",
                        DecisionPhase::Queue,
                        state_text,
                    ))
                    .meta_u64("blocking_pr", other);
                    self.trace(DecisionTrace::after(
                        slot,
                        format!("wait_update_slot:{other}"),
                        d,
                    ));
                } else if let Some(hb) = self.held_back(r, left, m) {
                    let d = attach_common(DecisionRecord::new(
                        "wait_held_back",
                        DecisionPhase::Queue,
                        &hb,
                    ));
                    self.trace(DecisionTrace::before(
                        slot,
                        format!("wait_held_back:{hb}"),
                        d,
                    ));
                } else if !fallback.is_empty() {
                    let (decision, fp) = self.fallback_block_trace_key(r, eff_head);
                    let d = attach_common(DecisionRecord::new(
                        decision,
                        DecisionPhase::Queue,
                        fallback,
                    ));
                    self.trace(DecisionTrace::after(slot, fp, d));
                }
            }
            h if h.ready() => {
                if let Some(hb) = self.held_back(r, left, m) {
                    let d = attach_common(DecisionRecord::new(
                        "wait_held_back",
                        DecisionPhase::Queue,
                        &hb,
                    ));
                    self.trace(DecisionTrace::before(
                        slot,
                        format!("wait_held_back:{hb}"),
                        d,
                    ));
                } else if !fallback.is_empty() {
                    let (decision, fp) = self.fallback_block_trace_key(r, eff_head);
                    let d = attach_common(DecisionRecord::new(
                        decision,
                        DecisionPhase::Queue,
                        fallback,
                    ));
                    self.trace(DecisionTrace::after(slot, fp, d));
                }
            }
            _ => {}
        }
    }

    /// 占有札・版上げ PR による待ちの安定な重複抑止キーを返す (時刻文字列に依存しない)。
    fn fallback_block_trace_key(&self, r: &Round<'_>, eff_head: &str) -> (&'static str, String) {
        if let Some(lease) = &self.view.lease {
            return (
                "wait_lease",
                format!(
                    "wait_lease:{eff_head}:{}:{}",
                    lease.purpose.name(),
                    lease.owner
                ),
            );
        }
        let open_bumps = r.obs.open_bump_prs(r.config);
        if !open_bumps.is_empty() {
            let nums = open_bumps
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");
            return ("wait_bump_pr", format!("wait_bump_pr:{eff_head}:{nums}"));
        }
        ("wait_lease", format!("wait_block:{eff_head}"))
    }

    /// 占有札または札無し自動 release 処理の作業詳細を `self.view` に算出して載せる。
    fn populate_activity(&mut self, r: &Round<'_>, left: &Left<'_>) {
        if let Some(l) = self.view.lease.clone() {
            self.view.lease_activity = Some(match l.purpose {
                LeasePurpose::Merge => self.build_merge_activity(r, left, &l.intent_ids),
                LeasePurpose::Release => self.build_release_activity(r, left, &l),
            });
            self.view.release_activity = None;
            return;
        }
        // 今回の tick で新しく札を取る予定なら、取得成功後の表示向けに lease_activity を先に算出しておく
        // (実際の札取得が競合・失敗して生きた札が無い場合は lease_activity を破棄する契約)
        for act in &self.actions {
            match act {
                Action::AcquireMergeLease(draft) => {
                    self.view.lease_activity =
                        Some(self.build_merge_activity(r, left, &draft.intent_ids));
                    self.view.release_activity = None;
                    return;
                }
                Action::AcquireReleaseLease(draft) => {
                    let pending = Lease {
                        owner: draft.owner.clone(),
                        purpose: LeasePurpose::Release,
                        acquired_at: self.now,
                        expires_at: plus(self.now, draft.ttl_seconds),
                        reason: draft.reason.clone(),
                        intent_ids: draft.intent_ids.clone(),
                        dispatch: None,
                        worker: None,
                    };
                    self.view.lease_activity = Some(self.build_release_activity(r, left, &pending));
                    self.view.release_activity = None;
                    return;
                }
                Action::DispatchReleaseWorkflow {
                    workflow,
                    intent_ids,
                    ..
                } => {
                    let require_prs = self.release_require_prs(r, left, intent_ids);
                    self.view.lease_activity = Some(LeaseActivityView {
                        kind: "workflow".to_owned(),
                        summary: "release workflow を起動中".to_owned(),
                        pr: None,
                        title: None,
                        url: None,
                        is_draft: false,
                        conflicting: false,
                        checks: None,
                        workflow: Some(clean(workflow, 60)),
                        workflow_status: Some("pending".to_owned()),
                        tag: None,
                        require_prs,
                    });
                    self.view.release_activity = None;
                    return;
                }
                Action::SpawnReleaseWorker(plan) => {
                    let require_prs = plan
                        .prs
                        .iter()
                        .map(|&n| r.pr_link(self.repo(), n))
                        .collect();
                    self.view.lease_activity = Some(LeaseActivityView {
                        kind: "creating_bump_pr".to_owned(),
                        summary: "release 専用ワーカーが版上げ PR を作成中".to_owned(),
                        pr: None,
                        title: None,
                        url: None,
                        is_draft: false,
                        conflicting: false,
                        checks: None,
                        workflow: None,
                        workflow_status: None,
                        tag: None,
                        require_prs,
                    });
                    self.view.release_activity = None;
                    return;
                }
                _ => {}
            }
        }
        self.view.lease_activity = None;
        self.view.release_activity = self.infer_unleased_release_activity(r, left);
    }

    /// `merge` 札が作業中の対象 PR の詳細を算出する。
    fn build_merge_activity(
        &self,
        r: &Round<'_>,
        left: &Left<'_>,
        intent_ids: &[String],
    ) -> LeaseActivityView {
        let target = left
            .merges
            .iter()
            .copied()
            .find(|m| m.intent_ids.iter().any(|id| intent_ids.contains(id)))
            .or_else(|| {
                r.merges
                    .iter()
                    .find(|m| m.intent_ids.iter().any(|id| intent_ids.contains(id)))
            });
        let Some(m) = target else {
            return LeaseActivityView {
                kind: "merge_pr".to_owned(),
                summary: "手動で merge 作業中".to_owned(),
                pr: None,
                title: None,
                url: None,
                is_draft: false,
                conflicting: false,
                checks: None,
                workflow: None,
                workflow_status: None,
                tag: None,
                require_prs: Vec::new(),
            };
        };
        let pr_obs = r.pr(m.pr);
        let checks = pr_obs
            .and_then(|p| check_summary_view(&p.check_summary(&r.config.merge.advisory_checks)));
        let is_draft = pr_obs.is_some_and(|p| p.is_draft);
        let conflicting = pr_obs.is_some_and(|p| {
            p.mergeable == Mergeable::Conflicting || p.merge_state == MergeState::Dirty
        });
        let summary = if conflicting {
            "競合している".to_owned()
        } else if checks.as_ref().is_some_and(|c| c.fail > 0) {
            "CI が失敗".to_owned()
        } else if is_draft {
            "draft のまま".to_owned()
        } else if checks.as_ref().is_some_and(|c| c.pending > 0) {
            "CI 実行中".to_owned()
        } else if checks.as_ref().is_some_and(|c| c.pass > 0) {
            "CI 通過・merge 実行待ち".to_owned()
        } else {
            "merge 作業中".to_owned()
        };
        LeaseActivityView {
            kind: "merge_pr".to_owned(),
            summary,
            pr: Some(m.pr),
            title: pr_obs.and_then(|p| clean_opt(&p.title, TITLE_MAX)),
            url: pr_obs
                .and_then(|p| safe_url(&p.url))
                .or_else(|| Some(fallback_pr_url(&r.obs.url, self.repo(), m.pr))),
            is_draft,
            conflicting,
            checks,
            workflow: None,
            workflow_status: None,
            tag: None,
            require_prs: Vec::new(),
        }
    }

    /// `release` 札 (番・ワーカー・workflow-dispatch・手動) が進行中の作業詳細を算出する。
    fn build_release_activity(
        &self,
        r: &Round<'_>,
        left: &Left<'_>,
        lease: &Lease,
    ) -> LeaseActivityView {
        let require_prs = self.release_require_prs(r, left, &lease.intent_ids);
        // 1. workflow-dispatch の札
        if let Some(dispatch) = &lease.dispatch {
            let run = r.matching_dispatch_workflow_run(dispatch);
            let (wf_status, summary) = match run.map(|x| x.result) {
                Some(CheckResult::Pass) => ("pass", "release workflow 完了"),
                Some(CheckResult::Fail) => ("fail", "release workflow が失敗"),
                _ => ("pending", "release workflow 実行中"),
            };
            return LeaseActivityView {
                kind: "workflow".to_owned(),
                summary: summary.to_owned(),
                pr: None,
                title: None,
                url: run.and_then(|x| x.url.as_deref()).and_then(safe_url),
                is_draft: false,
                conflicting: false,
                checks: None,
                workflow: Some(clean(&dispatch.workflow, 60)),
                workflow_status: Some(wf_status.to_owned()),
                tag: None,
                require_prs,
            };
        }
        // 2. 開いている版上げ PR または bot release PR
        if let Some(pr) = r.obs.open_bump_pr_details(r.config).into_iter().next() {
            return self.open_release_pr_activity(r, pr, "bump_pr", "版上げ PR", require_prs);
        }
        if let Some(pr) = r.obs.open_bot_release_prs(r.config).into_iter().next() {
            return self.open_release_pr_activity(
                r,
                pr,
                "bot_release_pr",
                "bot release PR",
                require_prs,
            );
        }
        // 3. 直近 merge 済み・未タグの版上げ PR
        if let Some((mp, _)) = find_untagged_merged_bump_pr(r) {
            return self.merged_bump_pr_activity(r, mp, require_prs);
        }
        // 4. タグが既に出ていて release_workflow の完了待ち
        if let Some(wf) = self.tagged_workflow_activity(r, left, &lease.intent_ids, &require_prs) {
            return wf;
        }
        // 5. 版上げ PR / workflow がまだ無い状態
        let summary = if lease.is_worker() {
            "release 専用ワーカーが版上げ PR を作成中"
        } else if lease.intent_ids.is_empty() {
            "手動で release 作業中"
        } else {
            "版上げ PR を作成中 (release の番)"
        };
        LeaseActivityView {
            kind: "creating_bump_pr".to_owned(),
            summary: summary.to_owned(),
            pr: None,
            title: None,
            url: None,
            is_draft: false,
            conflicting: false,
            checks: None,
            workflow: None,
            workflow_status: None,
            tag: None,
            require_prs,
        }
    }

    /// 占有札は無いが自動進行中の release 作業 (開いている版上げ PR・未タグ merged 版上げ PR・タグ後 workflow 待ち等)。
    fn infer_unleased_release_activity(
        &self,
        r: &Round<'_>,
        left: &Left<'_>,
    ) -> Option<LeaseActivityView> {
        let ready = ready_release_batch(r, left);
        let ready_ids: Vec<String> = ready.iter().map(|q| q.id.clone()).collect();
        let require_prs = self.release_require_prs(r, left, &ready_ids);
        if let Some(pr) = r.obs.open_bump_pr_details(r.config).into_iter().next() {
            return Some(self.open_release_pr_activity(r, pr, "bump_pr", "版上げ PR", require_prs));
        }
        if let Some((mp, _)) = find_untagged_merged_bump_pr(r) {
            return Some(self.merged_bump_pr_activity(r, mp, require_prs));
        }
        if !ready.is_empty() {
            if let Some(wf) = self.tagged_workflow_activity(r, left, &ready_ids, &require_prs) {
                return Some(wf);
            }
            if r.config.release.strategy == ReleaseStrategy::ReleasePrBot
                && let Some(pr) = r.obs.open_bot_release_prs(r.config).into_iter().next()
            {
                return Some(self.open_release_pr_activity(
                    r,
                    pr,
                    "bot_release_pr",
                    "bot release PR",
                    require_prs,
                ));
            }
        }
        None
    }

    fn open_release_pr_activity(
        &self,
        r: &Round<'_>,
        pr: &OpenPr,
        kind: &str,
        label: &str,
        require_prs: Vec<PrLinkView>,
    ) -> LeaseActivityView {
        let checks = check_summary_view(&pr.check_summary(&r.config.merge.advisory_checks));
        let conflicting =
            pr.mergeable == Mergeable::Conflicting || pr.merge_state == MergeState::Dirty;
        let summary = if conflicting {
            format!("{label} が競合している")
        } else if checks.as_ref().is_some_and(|c| c.fail > 0) {
            format!("{label} の CI が失敗")
        } else if pr.is_draft {
            format!("{label} が draft のまま")
        } else if checks.as_ref().is_some_and(|c| c.pending > 0) {
            format!("{label} の CI 実行中")
        } else if checks.as_ref().is_some_and(|c| c.pass > 0) {
            format!("{label} の CI 通過・merge 待ち")
        } else {
            format!("{label} が開いている")
        };
        LeaseActivityView {
            kind: kind.to_owned(),
            summary,
            pr: Some(pr.number),
            title: clean_opt(&pr.title, TITLE_MAX),
            url: safe_url(&pr.url)
                .or_else(|| Some(fallback_pr_url(&r.obs.url, self.repo(), pr.number))),
            is_draft: pr.is_draft,
            conflicting,
            checks,
            workflow: None,
            workflow_status: None,
            tag: None,
            require_prs,
        }
    }

    fn merged_bump_pr_activity(
        &self,
        r: &Round<'_>,
        mp: &MergedPr,
        require_prs: Vec<PrLinkView>,
    ) -> LeaseActivityView {
        let checks = check_summary_view(&r.obs.head_check_summary(&r.config.merge.advisory_checks));
        let summary = if checks.as_ref().is_some_and(|c| c.fail > 0) {
            "版上げ PR merge 後の main CI が失敗"
        } else if checks.as_ref().is_some_and(|c| c.pending > 0) {
            "版上げ PR merge 後の main CI 実行中"
        } else {
            "版上げ PR merge 済み・タグ作成待ち"
        };
        LeaseActivityView {
            kind: "merged_bump_pr".to_owned(),
            summary: summary.to_owned(),
            pr: Some(mp.number),
            title: clean_opt(&mp.title, TITLE_MAX),
            url: safe_url(&mp.url)
                .or_else(|| Some(fallback_pr_url(&r.obs.url, self.repo(), mp.number))),
            is_draft: false,
            conflicting: false,
            checks,
            workflow: None,
            workflow_status: None,
            tag: None,
            require_prs,
        }
    }

    fn tagged_workflow_activity(
        &self,
        r: &Round<'_>,
        left: &Left<'_>,
        intent_ids: &[String],
        require_prs: &[PrLinkView],
    ) -> Option<LeaseActivityView> {
        let wf = r.config.release.release_workflow.as_deref()?;
        let batch: Vec<&ReleaseRequest> = if intent_ids.is_empty() {
            left.releases.clone()
        } else {
            let from_left: Vec<&ReleaseRequest> = left
                .releases
                .iter()
                .copied()
                .filter(|q| intent_ids.contains(&q.id))
                .collect();
            if from_left.is_empty() {
                r.releases
                    .iter()
                    .filter(|q| intent_ids.contains(&q.id))
                    .collect()
            } else {
                from_left
            }
        };
        let tag = batch.iter().find_map(|q| {
            let t = r.released_tag(&q.requires)?;
            (r.release_workflow_state(t) != CheckResult::Pass).then_some(t)
        })?;
        let run = r.matching_release_workflow_run(tag);
        let (wf_status, summary) = match run.map(|x| x.result) {
            Some(CheckResult::Fail) => (
                "fail",
                format!("タグ {} の release workflow が失敗", tag.name),
            ),
            _ => (
                "pending",
                format!("タグ {} の release workflow 実行中", tag.name),
            ),
        };
        Some(LeaseActivityView {
            kind: "workflow".to_owned(),
            summary,
            pr: None,
            title: None,
            url: run.and_then(|x| x.url.as_deref()).and_then(safe_url),
            is_draft: false,
            conflicting: false,
            checks: None,
            workflow: Some(clean(wf, 60)),
            workflow_status: Some(wf_status.to_owned()),
            tag: Some(tag.name.clone()),
            require_prs: require_prs.to_vec(),
        })
    }

    fn release_require_prs(
        &self,
        r: &Round<'_>,
        left: &Left<'_>,
        intent_ids: &[String],
    ) -> Vec<PrLinkView> {
        let mut nums = BTreeSet::new();
        let source: Vec<&ReleaseRequest> = if intent_ids.is_empty() {
            left.releases.clone()
        } else {
            let from_left: Vec<&ReleaseRequest> = left
                .releases
                .iter()
                .copied()
                .filter(|q| intent_ids.contains(&q.id))
                .collect();
            if from_left.is_empty() {
                r.releases
                    .iter()
                    .filter(|q| intent_ids.contains(&q.id))
                    .collect()
            } else {
                from_left
            }
        };
        for q in source {
            nums.extend(q.requires.iter().copied());
        }
        nums.into_iter()
            .map(|n| r.pr_link(self.repo(), n))
            .collect()
    }

    /// GitHub を読まずに、待っている依頼を写しに書く。
    fn describe_plainly(&mut self, state: &str) {
        for m in self.state.pending_merges() {
            let head = self.state.effective_head(&m).to_owned();
            self.view.pending_merges.push(MergeView {
                pr: m.pr,
                url: None,
                title: None,
                head,
                state: state.to_owned(),
                checks: None,
                approved_at: m.approved_at,
                expires_at: m.expires_at,
                intent_ids: m.intent_ids,
                callers: m.callers.iter().map(CallerInfo::label).collect(),
            });
        }
        for q in self.state.pending_releases() {
            self.view.pending_releases.push(ReleaseView {
                intent_id: q.id,
                mode: q.mode,
                requires: q.requires,
                require_prs: Vec::new(),
                state: state.to_owned(),
                approved_at: q.approved_at,
                expires_at: q.expires_at,
                caller: q.caller.label(),
            });
        }
    }
}

fn clean_opt(s: &str, max: usize) -> Option<String> {
    let c = clean(s, max);
    (!c.is_empty()).then_some(c)
}

fn safe_url(s: &str) -> Option<String> {
    let t = s.trim();
    if (t.starts_with("https://") || t.starts_with("http://"))
        && !t.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        Some(t.to_owned())
    } else {
        None
    }
}

fn fallback_pr_url(obs_url: &str, repo: &RepoKey, pr: u64) -> String {
    if let Some(base) = safe_url(obs_url) {
        format!("{}/pull/{pr}", base.trim_end_matches('/'))
    } else {
        format!("https://{}/pull/{pr}", repo.slug())
    }
}

fn check_summary_view(sum: &CheckSummary) -> Option<CheckSummaryView> {
    let pending = sum.pending.len();
    let fail = sum.failed.len();
    if sum.pass == 0 && pending == 0 && fail == 0 {
        return None;
    }
    Some(CheckSummaryView {
        pass: sum.pass,
        pending,
        fail,
        pending_names: sum.pending.iter().take(CHECK_NAMES_MAX).cloned().collect(),
        failed_names: sum.failed.iter().take(CHECK_NAMES_MAX).cloned().collect(),
    })
}

/// `m` が merge された知らせ (機械で merge した直後と、次の回に GitHub で見つけたときで同じ文にする)。
pub fn merged_event(
    repo: &RepoKey,
    m: &MergeRequest,
    sha: Option<&str>,
    url: Option<String>,
) -> EventDraft {
    EventDraft {
        kind: EventKind::Merged,
        pr: Some(m.pr),
        intent_ids: m.intent_ids.clone(),
        targets: m.callers.clone(),
        summary: format!(
            "{repo} #{} を merge した{}",
            m.pr,
            sha.map_or_else(String::new, |s| format!(" ({})", short(s)))
        ),
        detail: None,
        tag: None,
        url,
        merge_sha: sha.map(ToOwned::to_owned),
    }
}

/// 依頼を終わらせず、待っている会話全部に知らせる ([`EventKind::Escalated`])。道具だけでは進められず、人が直すまで止まるとき。
pub fn escalation(state: &LocalState, pr: Option<u64>, why: &str, next: String) -> EventDraft {
    EventDraft {
        kind: EventKind::Escalated,
        pr,
        intent_ids: Vec::new(),
        targets: state.pending_callers(),
        summary: format!("{}: {why}", state.key),
        detail: Some(next),
        tag: None,
        url: None,
        merge_sha: None,
    }
}

/// 番の会話が、済まないまま札 `l` を返した知らせ。返した会話の依頼 `ids` だけを終える (ほかの会話の依頼は残り、次の番が渡る)。
pub fn returned_event(repo: &RepoKey, l: &Lease, ids: Vec<String>, who: &CallerInfo) -> EventDraft {
    EventDraft {
        kind: EventKind::Canceled,
        pr: None,
        intent_ids: ids,
        targets: vec![who.clone()],
        summary: format!("{repo} の {} の番を、済まないまま返した", l.purpose.name()),
        detail: Some("続けるなら、承認を確かめて出し直す (pjp mq submit)".to_owned()),
        tag: None,
        url: None,
        merge_sha: None,
    }
}

/// 取り消しの知らせ。
pub fn canceled(repo: &RepoKey, i: &IntentRecord) -> EventDraft {
    let (pr, what) = match &i.intent {
        Intent::Merge { pr, .. } => (Some(*pr), format!("#{pr} の merge")),
        Intent::Release { requires, .. } => (None, format!("{} の release", numbers(requires))),
        _ => (None, "依頼".to_owned()),
    };
    EventDraft {
        kind: EventKind::Canceled,
        pr,
        intent_ids: vec![i.id.clone()],
        targets: vec![i.caller.clone()],
        summary: format!("{repo} {what} の依頼を取り消した"),
        detail: None,
        tag: None,
        url: None,
        merge_sha: None,
    }
}

/// merge の方法: 依頼 → 設定 → GitHub の既定。repo が許していなければわけ。
fn method_of(
    config: &MqConfig,
    m: &MergeRequest,
    obs: &Observation,
) -> std::result::Result<MergeMethod, String> {
    let want = m.method.or(config.merge.method).or(obs.default_method);
    match want {
        Some(w) if obs.allowed_methods.contains(&w) => Ok(w),
        Some(w) => Err(format!("repo が {} を許していない", w.name())),
        None => obs
            .allowed_methods
            .first()
            .copied()
            .ok_or_else(|| "repo が merge の方法を 1 つも許していない".to_owned()),
    }
}

/// 承認の期限 (依頼の期限と、設定の `approval_ttl_seconds` の早い方)。
fn expiry(approved_at: Timestamp, expires_at: Timestamp, config: &MqConfig) -> Timestamp {
    expires_at.min(plus(approved_at, config.merge.approval_ttl_seconds))
}

/// `t` の `secs` 秒後。
pub(crate) fn plus(t: Timestamp, secs: i64) -> Timestamp {
    Timestamp {
        secs: t.secs.saturating_add(secs),
        nanos: t.nanos,
    }
}

/// `10:05` の形 (日本時間)。
fn clock(t: Timestamp) -> String {
    iso(t).get(11..16).unwrap_or_default().to_owned()
}

/// `#12・#13` の形。
pub(crate) fn numbers(prs: &[u64]) -> String {
    prs.iter()
        .map(|n| format!("#{n}"))
        .collect::<Vec<_>>()
        .join("・")
}

/// 名前を 3 つまで並べる。
fn few(names: &[String]) -> String {
    let mut out = names.iter().take(3).cloned().collect::<Vec<_>>().join("・");
    if names.len() > 3 {
        out.push_str(&format!("・ほか {} 件", names.len() - 3));
    }
    out
}

fn pick(a: &str, b: &str) -> String {
    if a.is_empty() { b } else { a }.to_owned()
}

/// 遮断器が開いたときに会話がすること。
pub fn after_repair(repo: &RepoKey) -> String {
    format!(
        "ユーザーに伝える。わけを直したら pjp mq resume {repo} で続け、やめるなら pjp mq cancel {repo} --mine を打つ"
    )
}

/// 会話が打ち直すコマンド。
pub(crate) fn submit_merge(repo: &RepoKey, pr: u64) -> String {
    format!("pjp mq submit merge {repo} {pr}")
}

/// まとめる依頼の PR (番号の順)。
fn merged_union(batch: &[&ReleaseRequest]) -> Vec<u64> {
    batch
        .iter()
        .flat_map(|q| q.requires.iter().copied())
        .collect::<BTreeSet<u64>>()
        .into_iter()
        .collect()
}

/// まとめる依頼の会話 (重なりを除き、依頼の順)。
fn callers(batch: &[&ReleaseRequest]) -> Vec<CallerInfo> {
    let mut out: Vec<CallerInfo> = Vec::new();
    for q in batch {
        if !out.iter().any(|c| c.key() == q.caller.key()) {
            out.push(q.caller.clone());
        }
    }
    out
}

/// CI 待ち・通過・escalate の判定結果。
enum CiGate {
    Pass,
    Wait(String, Option<Timestamp>),
    Escalate(String),
}

/// 対象 PR がすべて merge 済みの release 依頼群 (`now` があればその先頭、無ければ `train` の全部)。
fn ready_release_batch<'a>(r: &Round<'_>, left: &Left<'a>) -> Vec<&'a ReleaseRequest> {
    if let Some(now_req) = left
        .releases
        .iter()
        .copied()
        .find(|q| q.mode == ReleaseMode::Now && r.all_merged(q))
    {
        return vec![now_req];
    }
    left.releases
        .iter()
        .copied()
        .filter(|q| q.mode == ReleaseMode::Train && r.all_merged(q))
        .collect()
}

fn latest_merge_time(r: &Round<'_>, batch: &[&ReleaseRequest]) -> Option<Timestamp> {
    batch
        .iter()
        .flat_map(|q| q.requires.iter())
        .filter_map(|n| r.merged(*n).and_then(|(_, at)| at))
        .max()
}

fn max_level_of(batch: &[&ReleaseRequest]) -> Option<Level> {
    batch.iter().filter_map(|q| q.max_level).min()
}

/// `tag_prefix` に合う最新の本番 SemVer タグ。
fn latest_semver(obs: &Observation, prefix: &str) -> Option<SemVer> {
    obs.tags
        .iter()
        .filter_map(|t| SemVer::parse_tag(&t.name, prefix))
        .max()
}

/// 最新本番タグより新しい pre-release タグまたは Release が存在するか。
fn has_newer_prerelease(obs: &Observation, prefix: &str, current: SemVer) -> bool {
    let pre_tag = obs
        .prerelease_tags
        .iter()
        .filter_map(|t| SemVer::parse_prerelease_tag(&t.name, prefix))
        .any(|v| v > current);
    let pre_rel = obs
        .releases
        .iter()
        .filter(|r| r.is_prerelease)
        .filter_map(|r| {
            SemVer::parse_prerelease_tag(&r.tag_name, prefix)
                .or_else(|| SemVer::parse_tag(&r.tag_name, prefix))
        })
        .any(|v| v > current);
    pre_tag || pre_rel
}

/// `strategy = "tag"` 用: 対象 PR 群から次版タグを計算する。
fn compute_next_tag_for_prs(
    r: &Round<'_>,
    batch: &[&ReleaseRequest],
    prs: &[u64],
) -> std::result::Result<String, String> {
    let prefix = &r.config.release.tag_prefix;
    let Some(current) = latest_semver(r.obs, prefix) else {
        return Err("初回 release (既存の版タグが無い) のため自動では出せない".to_owned());
    };
    if has_newer_prerelease(r.obs, prefix, current) {
        return Err("pre-release のタグまたは Release があるため自動では出せない".to_owned());
    }
    let needed = prs
        .iter()
        .filter_map(|n| r.pr(*n))
        .map(|p| infer_pr_level(&p.title, &p.head_ref))
        .max()
        .unwrap_or(Level::Patch);
    if needed == Level::Major {
        return Err("major 上げが含まれるため自動では出せない".to_owned());
    }
    if let Some(max) = max_level_of(batch)
        && needed > max
    {
        return Err(format!(
            "必要な上げ幅 ({}) が --max-level {} を超える",
            needed.name(),
            max.name()
        ));
    }
    let next = current
        .bump(needed)
        .ok_or_else(|| "次の版の計算が上限を超えた".to_owned())?;
    let tag_name = format!("{prefix}{next}");
    if r.obs.has_tag_or_release(&tag_name) {
        return Err(format!("同名のタグまたは Release ({tag_name}) が既にある"));
    }
    Ok(tag_name)
}

/// PR から抽出した次版を検証し、作成するタグ名を返す。
fn verify_extracted_version(
    obs: &Observation,
    config: &MqConfig,
    batch: &[&ReleaseRequest],
    extracted: ExtractedVersion,
) -> std::result::Result<String, String> {
    let prefix = &config.release.tag_prefix;
    let Some(current) = latest_semver(obs, prefix) else {
        return Err("初回 release (既存の版タグが無い) のため自動では出せない".to_owned());
    };
    if has_newer_prerelease(obs, prefix, current) {
        return Err("pre-release のタグまたは Release があるため自動では出せない".to_owned());
    }
    let next = match extracted {
        ExtractedVersion::Release(v) => v,
        ExtractedVersion::Prerelease => {
            return Err("pre-release の版のため自動では出せない".to_owned());
        }
        ExtractedVersion::None => {
            return Err("タイトル・branch 名から次版を読み取れない".to_owned());
        }
    };
    let Some(level) = current.diff_level(next) else {
        return Err(format!("次版 {next} が最新タグ {current} より新しくない"));
    };
    if level == Level::Major {
        return Err(format!(
            "major 上げ ({current} → {next}) は自動では出せない"
        ));
    }
    if let Some(max) = max_level_of(batch)
        && level > max
    {
        return Err(format!(
            "上げ幅 ({}: {current} → {next}) が --max-level {} を超える",
            level.name(),
            max.name()
        ));
    }
    let tag_name = format!("{prefix}{next}");
    if obs.has_tag_or_release(&tag_name) {
        return Err(format!("同名のタグまたは Release ({tag_name}) が既にある"));
    }
    Ok(tag_name)
}

/// 既定 branch head の非 advisory check の合否判定。`since` は、この release の PR が merge された時刻。
fn check_head_ci(obs: &Observation, config: &MqConfig, now: Timestamp, since: Timestamp) -> CiGate {
    // 後の merge で先頭が新しくなっていれば、そこから数える。`now` は GitHub を読む前の時刻なので、少し先の時刻もできたばかりとみるが、ずっと先の
    // 日付の commit では待ち続けない
    let since = obs
        .head_committed_at
        .filter(|t| *t <= plus(now, HEAD_RUNS_SECS))
        .map_or(since, |t| t.max(since));
    if obs.head_checks_truncated {
        return CiGate::Escalate(format!("既定の branch の {UNREADABLE_CHECKS}"));
    }
    let sum = obs.head_check_summary(&config.merge.advisory_checks);
    if !sum.failed.is_empty() {
        return CiGate::Escalate(format!(
            "既定の branch の check が落ちている ({})",
            few(&sum.failed)
        ));
    }
    if !sum.pending.is_empty() {
        return CiGate::Wait(
            format!("既定の branch の check を待つ ({})", few(&sum.pending)),
            None,
        );
    }
    if sum.total == 0 && !config.merge.allow_no_checks {
        let settled = plus(since, SETTLE_SECS);
        return if now < settled {
            CiGate::Wait(
                "既定の branch の check が出そろうのを待つ".to_owned(),
                Some(settled),
            )
        } else {
            CiGate::Escalate("既定の branch に check が 1 つも無い".to_owned())
        };
    }
    let listed = plus(since, HEAD_RUNS_SECS);
    if now < listed {
        return CiGate::Wait(
            "既定の branch の workflow が出そろうのを待つ".to_owned(),
            Some(listed),
        );
    }
    CiGate::Pass
}

/// 版上げ PR / bot release PR の自動 merge 条件判定。
fn check_release_pr_ready(
    obs: &Observation,
    config: &MqConfig,
    pr: &OpenPr,
    now: Timestamp,
    since: Timestamp,
    draft_is_escalate: bool,
) -> CiGate {
    if pr.is_draft {
        return if draft_is_escalate {
            CiGate::Escalate(format!("release PR #{} が draft のまま", pr.number))
        } else {
            CiGate::Wait(
                format!("版上げ PR #{} が draft のため待つ", pr.number),
                None,
            )
        };
    }
    if pr.mergeable == Mergeable::Conflicting || pr.merge_state == MergeState::Dirty {
        return CiGate::Escalate(format!("release PR #{} が base と競合している", pr.number));
    }
    if pr.merge_state == MergeState::Behind {
        return CiGate::Escalate(format!(
            "release PR #{} が {} に追いついていない",
            pr.number,
            clean(&obs.default_branch, 60)
        ));
    }
    match pr.review {
        Review::ChangesRequested => {
            return CiGate::Escalate(format!(
                "release PR #{} がレビューで直しを求められている",
                pr.number
            ));
        }
        Review::Required => {
            return CiGate::Escalate(format!("release PR #{} にレビューの承認が要る", pr.number));
        }
        Review::Fine => {}
    }
    if pr.checks_truncated {
        return CiGate::Escalate(format!("release PR #{} の {UNREADABLE_CHECKS}", pr.number));
    }
    let sum = pr.check_summary(&config.merge.advisory_checks);
    if !sum.failed.is_empty() {
        return CiGate::Escalate(format!(
            "release PR #{} の check が落ちた ({})",
            pr.number,
            few(&sum.failed)
        ));
    }
    if !sum.pending.is_empty() {
        return CiGate::Wait(
            format!(
                "release PR #{} の check を待つ ({})",
                pr.number,
                few(&sum.pending)
            ),
            None,
        );
    }
    if pr.mergeable == Mergeable::Unknown || pr.merge_state == MergeState::Unknown {
        return CiGate::Wait(format!("release PR #{} の競合を計算中", pr.number), None);
    }
    let settled = plus(
        sum.last_finished.map_or(since, |t| t.max(since)),
        SETTLE_SECS,
    );
    if pr.merge_state == MergeState::Blocked {
        return if now < settled {
            CiGate::Wait(
                format!(
                    "release PR #{} の保護の決まりの check が出そろうのを待つ",
                    pr.number
                ),
                Some(settled),
            )
        } else {
            CiGate::Escalate(format!(
                "release PR #{} が保護の決まりで止められている",
                pr.number
            ))
        };
    }
    if sum.total == 0 && !config.merge.allow_no_checks {
        return if now < settled {
            CiGate::Wait(
                format!("release PR #{} の check が 1 つも出ていない", pr.number),
                Some(settled),
            )
        } else {
            CiGate::Escalate(format!("release PR #{} に check が 1 つも無い", pr.number))
        };
    }
    CiGate::Pass
}

/// 版上げ PR / bot release PR の merge 方法。
fn release_merge_method(
    config: &MqConfig,
    obs: &Observation,
) -> std::result::Result<MergeMethod, String> {
    let want = config.merge.method.or(obs.default_method);
    match want {
        Some(w) if obs.allowed_methods.contains(&w) => Ok(w),
        Some(w) => Err(format!("repo が {} を許していない", w.name())),
        None => obs
            .allowed_methods
            .first()
            .copied()
            .ok_or_else(|| "repo が merge の方法を 1 つも許していない".to_owned()),
    }
}

fn checks_all_passed(checks: &[CheckObs], truncated: bool, config: &MqConfig) -> bool {
    if truncated {
        return false;
    }
    let sum = summarize_checks(checks, &config.merge.advisory_checks);
    sum.failed.is_empty()
        && sum.pending.is_empty()
        && (sum.total > 0 || config.merge.allow_no_checks)
}

/// 直近の merged 版上げ PR (同一 repo・許可 author・既定 branch 宛て・次版が読める・まだタグが無い) を探す。
fn find_untagged_merged_bump_pr<'a>(r: &'a Round<'_>) -> Option<(&'a MergedPr, ExtractedVersion)> {
    r.obs.recent_merged.iter().find_map(|p| {
        if p.is_cross_repository != Some(false) {
            return None;
        }
        if !r.config.release.is_pr_author_allowed(p.author.as_deref()) {
            return None;
        }
        if !p.base_ref.is_empty() && p.base_ref != r.obs.default_branch {
            return None;
        }
        if !Observation::is_bump_pr_fields(&p.head_ref, &p.files, p.files_truncated, r.config) {
            return None;
        }
        let ext = extract_version_from_pr(&p.title, &p.head_ref, &r.config.release.tag_prefix);
        match ext {
            ExtractedVersion::Release(v) => {
                let tag = format!("{}{v}", r.config.release.tag_prefix);
                if r.obs.tags.iter().any(|t| t.name == tag) {
                    return None;
                }
                let mc_oid = p.merge_commit.as_ref().map(|m| m.oid.as_str())?;
                if mc_oid != r.obs.head_oid && !r.obs.default_branch_has(mc_oid) {
                    return None;
                }
                Some((p, ext))
            }
            ExtractedVersion::Prerelease => {
                let mc_oid = p.merge_commit.as_ref().map(|m| m.oid.as_str())?;
                if mc_oid != r.obs.head_oid {
                    return None;
                }
                Some((p, ext))
            }
            ExtractedVersion::None => None,
        }
    })
}

/// 同 tree 最適化判定: merge commit の tree が版上げ PR head の tree と一致し、PR 時点の check と第 1 親 (merge 前 main) の必須 check が全通過しているか。
fn same_tree_ci_ok(obs: &Observation, mp: &MergedPr, config: &MqConfig) -> bool {
    if !config.release.skip_main_ci_on_same_tree {
        return false;
    }
    let Some(mc) = &mp.merge_commit else {
        return false;
    };
    if mc.oid != obs.head_oid {
        return false;
    }
    let (Some(mc_tree), Some(head_tree)) = (&mc.tree_oid, &mp.head_tree_oid) else {
        return false;
    };
    if mc_tree != head_tree {
        return false;
    }
    if !checks_all_passed(&mp.head_checks, mp.head_checks_truncated, config) {
        return false;
    }
    let Some(first_parent) = mc.parents.first() else {
        return false;
    };
    checks_all_passed(&first_parent.checks, first_parent.checks_truncated, config)
}

/// release 専用ワーカーが `pjp.asking` (Orca は `答え待ち: `) で停止したときの理由文を組み立てる。
fn format_worker_asking_why(l: &Lease, asking: &str) -> String {
    let summary = clean(asking, 120);
    if summary.is_empty() {
        format!(
            "release 専用ワーカー ({}) が人の判断待ち (pjp.asking) で停止している",
            l.owner
        )
    } else {
        format!(
            "release 専用ワーカー ({}) が人の判断待ち (pjp.asking: {summary}) で停止している",
            l.owner
        )
    }
}

#[cfg(test)]
mod tests;
