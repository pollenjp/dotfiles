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

use crate::model::{
    CallerInfo, EventKind, Intent, IntentRecord, Lease, LeasePurpose, MergeMethod, MergeMode,
    MergeView, MqConfig, ReleaseMode, ReleaseStrategy, ReleaseView, RepoKey, View, iso, short,
};
use crate::observe::{MergeState, Mergeable, Observation, PrObs, PrState, Review, clean};
use crate::store::{LocalState, MergeRequest, ReleaseRequest};

/// check も保護の状態も落ち着くのを待つ長さ (秒)。push の直後は check がまだ並んでいないので、無い・止められているとすぐには決めない。
const SETTLE_SECS: i64 = 180;
/// 同じ依頼に番を渡す回数の上限 (札の期限が切れても進んでいなければ、人の判断に回す)。
const MAX_TURNS: usize = 2;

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
    /// 直すまで進めない (競合・check の失敗・base の遅れ)。
    Broken(String),
    /// GitHub の決まりで進めない (draft・レビュー・保護)。
    Held(String),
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
            Health::Waiting(..) | Health::Ready | Health::ReadyByHand(_)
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
        d.wait(format!(
            "止めてある (pause{reason})。pjp mq resume で動かす"
        ));
        d.describe_plainly("止めてある");
        return Some(d.finish());
    }
    if state.has_pending() || !state.untold_cancels().is_empty() {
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
    if let Some(d) = decide_local(now, state) {
        return d;
    }
    let mut d = Deciding::new(now, state);
    let round = Round::new(now, config, state, obs);
    // 0. の札 (外す札はここで外す)。1. の版上げ PR。どちらも新しい仕事だけを止める
    let lease = d.gate_lease(Some(&round));
    let bump = round.gate_bump_pr();
    // 2. 済んだこと・直すこと
    let left = d.tell(&round, lease.as_ref());
    if let Some(why) = d.blocked_by_lease() {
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
            d.describe(&round, &left, "版上げ PR の後");
            return d.finish();
        }
        Bump::Wait(why) => {
            d.wait(why.clone());
            d.describe(&round, &left, &why);
            return d.finish();
        }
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
    merges: Vec<MergeRequest>,
    releases: Vec<ReleaseRequest>,
    health: BTreeMap<u64, Health>,
}

/// 2. の後に残っている依頼。
struct Left<'a> {
    merges: Vec<&'a MergeRequest>,
    releases: Vec<&'a ReleaseRequest>,
}

impl<'a> Round<'a> {
    fn new(now: Timestamp, config: &'a MqConfig, state: &LocalState, obs: &'a Observation) -> Self {
        let merges = state.pending_merges();
        let health = merges
            .iter()
            .map(|m| (m.pr, health(now, config, m, obs)))
            .collect();
        Self {
            config,
            obs,
            merges,
            releases: state.pending_releases(),
            health,
        }
    }

    fn of(&self, m: &MergeRequest) -> &Health {
        &self.health[&m.pr]
    }

    /// merge の commit (merge されていなければ None)。
    fn merged(&self, pr: u64) -> Option<(&str, Option<Timestamp>)> {
        let p = self.obs.prs.get(&pr)?;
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
        let commits: Option<Vec<&str>> = requires
            .iter()
            .map(|n| self.merged(*n).map(|(sha, _)| sha))
            .collect();
        self.obs.tag_with(&commits?).map(|t| t.name.as_str())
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

/// PR の今を見分ける。
fn health(now: Timestamp, config: &MqConfig, m: &MergeRequest, obs: &Observation) -> Health {
    let Some(pr) = obs.prs.get(&m.pr) else {
        return Health::Missing;
    };
    match pr.state {
        PrState::Merged => {
            return Health::Merged {
                sha: pr.merge_commit.clone(),
                other_head: (pr.head_oid != m.head).then(|| pr.head_oid.clone()),
            };
        }
        PrState::Closed => return Health::Closed,
        PrState::Open => {}
    }
    if pr.head_oid != m.head {
        return Health::Stale(pr.head_oid.clone());
    }
    if pr.mergeable == Mergeable::Conflicting || pr.merge_state == MergeState::Dirty {
        return Health::Broken("base と競合している".to_owned());
    }
    let checks = pr.check_summary(&config.merge.advisory_checks);
    if !checks.failed.is_empty() {
        return Health::Broken(format!("check が落ちた ({})", few(&checks.failed)));
    }
    if pr.merge_state == MergeState::Behind {
        return Health::Broken(format!(
            "{} に追いついていない (保護の決まり)",
            clean(&pr.base_ref, 60)
        ));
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
    if !checks.pending.is_empty() {
        return Health::Waiting(format!("check を待つ ({})", few(&checks.pending)), None);
    }
    if pr.mergeable == Mergeable::Unknown || pr.merge_state == MergeState::Unknown {
        return Health::Waiting("GitHub が競合を計算している".to_owned(), None);
    }
    // check が出そろっていないだけかもしれないので、最後に動いてからしばらく待つ
    let settled = plus(
        checks
            .last_finished
            .map_or(m.latest_at, |t| t.max(m.latest_at)),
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
    if pr.base_ref != obs.default_branch {
        return Health::ReadyByHand(format!(
            "base が既定の branch でない ({})",
            clean(&pr.base_ref, 60)
        ));
    }
    if pr.checks_truncated {
        return Health::ReadyByHand("check が 100 件を超え、全部は確かめられない".to_owned());
    }
    if checks.total == 0 && !config.merge.allow_no_checks {
        return if now < settled {
            Health::Waiting("check が 1 つも出ていない".to_owned(), Some(settled))
        } else {
            Health::ReadyByHand("check が 1 つも無い".to_owned())
        };
    }
    Health::Ready
}

/// 組み立てている途中の判断。
struct Deciding<'a> {
    now: Timestamp,
    state: &'a LocalState,
    actions: Vec<Action>,
    view: View,
    next: Option<Timestamp>,
    lease_reason: Option<String>,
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
                pending_merges: Vec::new(),
                pending_releases: Vec::new(),
                waiting_reason: None,
                next_eval_at: None,
            },
            next: None,
            lease_reason: None,
        }
    }

    fn finish(mut self) -> Decision {
        self.view.next_eval_at = self.next;
        Decision {
            actions: self.actions,
            view: self.view,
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
                .all(|q| r.released_in(&q.requires).is_some()),
        }
    }

    /// 2. の知らせ。終わった依頼を除いた残りを返す。
    fn tell<'r>(&mut self, r: &'r Round<'_>, lease: Option<&Lease>) -> Left<'r> {
        for i in self.state.untold_cancels() {
            self.emit(canceled(self.repo(), i));
        }
        let covered = |id: &String| lease.is_some_and(|l| l.intent_ids.contains(id));
        let mut left = Left {
            merges: Vec::new(),
            releases: Vec::new(),
        };
        for m in &r.merges {
            let in_turn = m.intent_ids.iter().any(covered);
            match self.merge_news(r, m, in_turn) {
                Some(e) => self.emit(e),
                None => left.merges.push(m),
            }
        }
        for q in &r.releases {
            match self.release_news(r, q, covered(&q.id)) {
                Some(e) => self.emit(e),
                None => left.releases.push(q),
            }
        }
        left
    }

    /// merge の依頼 1 つを終わらせる知らせ (まだ終わらないなら None)。
    fn merge_news(&self, r: &Round<'_>, m: &MergeRequest, in_turn: bool) -> Option<EventDraft> {
        let repo = self.repo();
        let name = format!("{repo} #{}", m.pr);
        let pr = r.obs.prs.get(&m.pr);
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
                        short(&m.head),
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
                    short(&m.head),
                    short(head)
                );
                e.detail = Some(format!(
                    "新しい差分をユーザーに見せて聞き直し、承認されたら {} --head {head} を打つ",
                    submit_merge(repo, m.pr)
                ));
            }
            Health::Broken(why) => {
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
        if let Some(tag) = r.released_in(&q.requires) {
            e.summary = format!(
                "{repo} を {tag} で release した ({} を含む)",
                numbers(&q.requires)
            );
            e.tag = Some(tag.to_owned());
            e.url = Some(format!("{}/releases/tag/{tag}", r.obs.url));
            return Some(e);
        }
        if r.config.release.strategy == ReleaseStrategy::None {
            e.kind = EventKind::Blocked;
            e.summary = format!("{what} はしない: repo の設定で release をしないことにしている");
            return Some(e);
        }
        if let Some(n) = q
            .requires
            .iter()
            .find(|n| r.obs.prs.get(n).is_none_or(|p| p.state == PrState::Closed))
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
            .obs
            .prs
            .get(&m.pr)
            .map(|p| p.base_ref.as_str())
            .filter(|b| *b != r.obs.default_branch);
        if let Some(under) = left.merges.iter().find(|o| {
            o.pr != m.pr
                && base.is_some()
                && r.obs.prs.get(&o.pr).map(|p| p.head_ref.as_str()) == base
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

    /// 4. 進められる承認済みの PR を 1 本、merge するか番を渡す。`only` があればその PR だけを見る。
    fn start_merge(&mut self, r: &Round<'_>, left: &Left<'_>, only: Option<u64>) -> bool {
        if self.state.circuit.merge_breaker.open {
            self.wait(self.breaker_reason(LeasePurpose::Merge));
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
                return true;
            }
        }
        false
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
        let (pr, head) = (m.pr, m.head.clone());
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
        EventDraft {
            kind: EventKind::MergeTurn,
            pr: Some(m.pr),
            intent_ids: lease.intent_ids.clone(),
            targets: vec![who.clone()],
            summary: format!(
                "{repo} #{} の merge の番 (この会話が依頼した承認。head {}・札は {until} まで)",
                m.pr,
                short(&m.head)
            ),
            detail: Some(format!(
                "{}gh pr merge {} --repo {repo} --{} --match-head-commit {} を打ち、済んだら pjp mq lease release {repo} --purpose merge を打つ (merge しないときも返す。続けるときは承認を出し直す)",
                match health {
                    Health::ReadyByHand(why) => format!("先に手で確かめる ({why})。"),
                    _ => String::new(),
                },
                m.pr,
                method.name(),
                m.head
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
            self.wait(format!(
                "{} の merge を待って 1 回で release する (待つのは {} まで)",
                numbers(&coming),
                clock(hold)
            ));
            return false;
        }
        let quiet = plus(self.last_activity(&merged), rules.debounce_seconds);
        if self.now < quiet {
            self.look_again(quiet);
            self.wait(format!(
                "ほかの依頼が続くのを {} まで待って 1 回で release する",
                clock(quiet)
            ));
            return false;
        }
        self.start_release(r, &batch)
    }

    /// まとめの release に関わる最後の動き: 前の release の後の依頼 (merge・release) と merge のうち、いちばん新しいもの。
    fn last_activity(&self, merged: &[Timestamp]) -> Timestamp {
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

    /// release の番を渡す。遮断器が開いている・渡せる会話が無いなら始めない。
    fn start_release(&mut self, r: &Round<'_>, batch: &[&ReleaseRequest]) -> bool {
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
        let bump = if r.config.release.bump_pr_auto_merge {
            "版上げ PR の merge も、この承認に含む"
        } else {
            "版上げ PR の merge は、別にユーザーに聞く"
        };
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

    /// 依頼の今を写しに書く (`fallback` は止めているわけ)。
    fn describe(&mut self, r: &Round<'_>, left: &Left<'_>, fallback: &str) {
        for m in &left.merges {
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
                // 札の番に当たる依頼は、直すことがあっても残っている
                Health::Broken(why) | Health::Held(why) => why.clone(),
                Health::Stale(h) => format!("head が {} に替わった", short(h)),
                _ => String::new(),
            };
            let until = expiry(m.latest_at, m.expires_at, r.config);
            self.look_again(until);
            self.view.pending_merges.push(MergeView {
                pr: m.pr,
                url: r.obs.prs.get(&m.pr).map(|p: &PrObs| p.url.clone()),
                head: m.head.clone(),
                state,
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
            let until = expiry(q.approved_at, q.expires_at, r.config);
            self.look_again(until);
            self.view.pending_releases.push(ReleaseView {
                intent_id: q.id.clone(),
                mode: q.mode,
                requires: q.requires.clone(),
                state,
                approved_at: q.approved_at,
                expires_at: until,
                caller: q.caller.label(),
            });
        }
    }

    /// GitHub を読まずに、待っている依頼を写しに書く。
    fn describe_plainly(&mut self, state: &str) {
        for m in self.state.pending_merges() {
            self.view.pending_merges.push(MergeView {
                pr: m.pr,
                url: None,
                head: m.head,
                state: state.to_owned(),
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
                state: state.to_owned(),
                approved_at: q.approved_at,
                expires_at: q.expires_at,
                caller: q.caller.label(),
            });
        }
    }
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

#[cfg(test)]
mod tests;
