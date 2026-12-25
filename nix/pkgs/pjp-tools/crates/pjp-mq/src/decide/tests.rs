//! 次の 1 手の表駆動テスト。作った GitHub の今と手元の承認から、すること (短い字にしたもの) を見る。
//!
//! ## 確かめること
//!
//! - 0. pause・札・遮断器は新しい仕事を止め、期限の切れた札と仕事の済んだ番の札は外す。知らせる前に落ちた番は知らせ直す
//! - 1. 開いている版上げ PR (branch の名前か VERSION) は新しい merge と release を止め、その PR 自身の承認だけを進める
//! - 2. 済んだ・閉じた・期限切れ・head の替わり・競合・check の失敗・draft・レビュー・保護を、それぞれの種類で知らせる。直すものは後ろを止めない
//! - 3. 単独の release は待たずに始め、後から承認された PR は、その release が済むまで入れない (見込みの無い単独の release は止めない)
//! - 4. check を待つ PR を追い越し、承認の順に 1 本。積んだ PR は下の PR の後。merge.mode ごとに、機械・控え・番に分かれる
//! - 5. まとめの release は、最後の依頼・merge から 60 秒・最初の merge から 900 秒・flush で始まり、依頼を 1 回に合わせる
//! - 版のタグが依頼の PR を全部含めば、release せずに全部の会話へ済んだと知らせる
//! - 番は待っている会話を先に選び、届かない会話には渡さない。2 回実らない番は人に回す

use std::collections::BTreeSet;

use super::*;
use crate::model::{CircuitState, MergeConfig, OutboxEvent, ReleaseConfig};
use crate::observe::{CheckResult, Mergeable};
use crate::testutil::{
    at, caller, check, merge, merged_pr, observation, open_pr, other_pr, record, release, sha, tag,
};

const DAY: i64 = 86_400;

fn state(intents: Vec<IntentRecord>) -> LocalState {
    LocalState {
        key: RepoKey::parse("owner/demo-repo").unwrap(),
        intents,
        events: Vec::new(),
        lease: None,
        circuit: CircuitState::default(),
        waiting: BTreeSet::new(),
        unreachable: BTreeSet::new(),
        bad_lines: 0,
    }
}

/// 機械で merge する設定。
fn mechanical() -> MqConfig {
    MqConfig {
        merge: MergeConfig {
            mode: MergeMode::Mechanical,
            ..MqConfig::default().merge
        },
        ..MqConfig::default()
    }
}

fn event(kind: EventKind, secs: i64, ids: &[&str], targets: &[CallerInfo]) -> OutboxEvent {
    OutboxEvent {
        id: format!("{}-{secs}", kind.name()),
        at: at(secs),
        kind,
        repo: "github.com/owner/demo-repo".to_owned(),
        pr: None,
        intent_ids: ids.iter().map(|s| (*s).to_owned()).collect(),
        targets: targets.to_vec(),
        summary: String::new(),
        detail: None,
        tag: None,
        url: None,
        merge_sha: None,
    }
}

fn lease(purpose: LeasePurpose, until: i64, ids: &[&str]) -> Lease {
    Lease {
        owner: "hc:host-a/t1".to_owned(),
        purpose,
        acquired_at: at(0),
        expires_at: at(until),
        reason: "番".to_owned(),
        intent_ids: ids.iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// すること 1 つを短い字にする。
fn brief(a: &Action) -> String {
    match a {
        Action::DropLease { why } => format!("drop-lease {why}"),
        Action::EmitEvent(e) => {
            let who: Vec<&str> = e
                .targets
                .iter()
                .filter_map(|t| t.ticket.as_deref())
                .collect();
            format!(
                "{} {} → {}",
                e.kind.name(),
                e.intent_ids.join(","),
                who.join(",")
            )
        }
        Action::ExecuteMerge { pr, head, method } => {
            format!("merge #{pr} {} {}", &head[..1], method.name())
        }
        Action::LogShadowMerge { pr, method, .. } => format!("shadow #{pr} {}", method.name()),
        Action::AcquireMergeLease(l) => {
            format!("take merge {} {}", l.owner, l.intent_ids.join(","))
        }
        Action::AcquireReleaseLease(l) => {
            format!("take release {} {}", l.owner, l.intent_ids.join(","))
        }
        Action::OpenReleaseBreaker { .. } => "open-breaker".to_owned(),
    }
}

fn run(now: i64, config: &MqConfig, s: &LocalState, obs: &Observation) -> (Vec<String>, View) {
    let d = decide(at(now), config, s, obs);
    (d.actions.iter().map(brief).collect(), d.view)
}

/// 会話 ABC-n (端末 tn)。
fn who(n: u32) -> CallerInfo {
    caller(&format!("ABC-{n}"), &format!("t{n}"))
}

// ---- 0. ----

#[test]
fn paused_and_leases_stop_new_work() {
    let intents = vec![record("i1", 0, who(1), merge(12, 'a', DAY))];
    let obs = observation(vec![open_pr(12, 'a')]);
    let c = mechanical();

    let mut s = state(intents.clone());
    s.circuit.paused = true;
    s.circuit.pause_reason = Some("調べている".to_owned());
    let (acts, view) = run(1, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert!(view.paused);
    assert!(view.waiting_reason.unwrap().contains("調べている"));
    assert_eq!(view.pending_merges.len(), 1);

    // 会話が自分で取った札
    let mut s = state(intents.clone());
    s.lease = Some(lease(LeasePurpose::Release, 100, &[]));
    let (acts, view) = run(1, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert_eq!(view.next_eval_at, Some(at(100)));
    // 札の間も、直すことは知らせる
    let mut broken = open_pr(12, 'a');
    broken.mergeable = Mergeable::Conflicting;
    assert_eq!(
        run(1, &c, &s, &observation(vec![broken])).0,
        ["needs-fix i1 → ABC-1"]
    );
    // 期限が切れたら、外して進む
    let (acts, _) = run(100, &c, &s, &obs);
    assert_eq!(acts, ["drop-lease 期限が切れた", "merge #12 a squash"]);

    // 依頼が無くても、期限の切れた札と、依頼の終わった番の札は外す
    for l in [
        lease(LeasePurpose::Merge, 0, &[]),
        lease(LeasePurpose::Merge, 100, &["done"]),
    ] {
        let mut s = state(Vec::new());
        s.lease = Some(l);
        let d = decide_local(at(1), &s).unwrap();
        assert_eq!(d.actions.len(), 1);
        assert!(d.view.lease.is_none());
    }
}

#[test]
fn a_turn_holds_others_until_github_shows_it_is_done() {
    let c = mechanical();
    let mut s = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record("i2", 1, who(2), merge(13, 'b', DAY)),
    ]);
    s.lease = Some(lease(LeasePurpose::Merge, 900, &["i1"]));
    s.events = vec![event(EventKind::MergeTurn, 0, &["i1"], &[who(1)])];
    let obs = observation(vec![open_pr(12, 'a'), open_pr(13, 'b')]);
    let (acts, view) = run(10, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert!(view.waiting_reason.unwrap().contains("merge の札がある"));
    // 番の PR が merge されたら、札を外して次へ
    let obs = observation(vec![merged_pr(12, 'a', 'c', 20), open_pr(13, 'b')]);
    let (acts, _) = run(30, &c, &s, &obs);
    assert_eq!(
        acts,
        [
            "drop-lease 札の仕事が済んだ",
            "merged i1 → ABC-1",
            "merge #13 b squash"
        ]
    );
    // 番の途中の PR は、直すことがあっても終わらせない (番の会話が手を動かしている)。ほかの PR のことは知らせる
    let mut broken = open_pr(12, 'a');
    broken.mergeable = Mergeable::Conflicting;
    let mut failing = open_pr(13, 'b');
    failing.checks = vec![check("test", CheckResult::Fail)];
    let (acts, _) = run(30, &c, &s, &observation(vec![broken, failing]));
    assert_eq!(acts, ["needs-fix i2 → ABC-2"]);
    // 札を取った直後に落ちて知らせが無ければ、知らせ直す
    s.events.clear();
    let obs = observation(vec![open_pr(12, 'a'), open_pr(13, 'b')]);
    let (acts, _) = run(10, &c, &s, &obs);
    assert_eq!(acts, ["merge-turn i1 → ABC-1"]);
}

#[test]
fn breakers_stop_only_their_own_work() {
    let c = mechanical();
    let mut s = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record("i2", 0, who(2), release(&[13], ReleaseMode::Train, DAY)),
    ]);
    let obs = observation(vec![open_pr(12, 'a'), merged_pr(13, 'b', 'c', 0)]);
    s.circuit.merge_breaker.trip("落ちた", at(0));
    let (acts, _) = run(100, &c, &s, &obs);
    assert_eq!(
        acts,
        ["take release hc:host-a/t2 i2", "release-turn i2 → ABC-2"]
    );
    s.circuit = CircuitState::default();
    s.circuit.release_breaker.trip("版が出ない", at(0));
    let (acts, _) = run(100, &c, &s, &obs);
    assert_eq!(acts, ["merge #12 a squash"]);
    let only = observation(vec![merged_pr(13, 'b', 'c', 0)]);
    s.intents.remove(0);
    let (acts, view) = run(100, &c, &s, &only);
    assert!(acts.is_empty(), "{acts:?}");
    assert!(view.waiting_reason.unwrap().contains("pjp mq resume"));
}

// ---- 1. ----

#[test]
fn an_open_bump_pr_stops_merges_and_releases() {
    let c = mechanical();
    let s = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record("i2", 0, who(2), merge(13, 'b', DAY)),
        record("i3", 0, who(3), release(&[14], ReleaseMode::Now, DAY)),
    ]);
    let prs = || {
        vec![
            open_pr(12, 'a'),
            merged_pr(13, 'b', 'c', 5),
            merged_pr(14, 'd', 'e', 5),
        ]
    };
    for bump in [
        other_pr(30, "chore/release-v1-3-0", &[]),
        other_pr(30, "release/1.3", &[]),
        other_pr(30, "feat/version", &["VERSION"]),
    ] {
        let mut obs = observation(prs());
        obs.open_prs = vec![other_pr(12, "feat/12", &["src/a.rs"]), bump.clone()];
        let (acts, view) = run(10, &c, &s, &obs);
        // 済んだことは知らせる
        assert_eq!(acts, ["merged i2 → ABC-2"], "{bump:?}");
        assert!(view.waiting_reason.unwrap().contains("版上げ PR #30"));
        assert!(view.pending_merges[0].state.contains("版上げ PR #30"));
    }
    // release-please の PR は開きっぱなしなので、版上げの途中とみない
    let mut obs = observation(prs());
    obs.open_prs = vec![other_pr(
        30,
        "release-please--branches--main",
        &["CHANGELOG.md"],
    )];
    let (acts, _) = run(10, &c, &s, &obs);
    assert_eq!(acts[1], "take release hc:host-a/t3 i3");
}

#[test]
fn the_bump_pr_itself_may_go_when_approved() {
    let c = mechanical();
    let s = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record("i2", 9, who(1), merge(30, 'b', DAY)),
    ]);
    let mut obs = observation(vec![open_pr(12, 'a'), open_pr(30, 'b')]);
    obs.open_prs = vec![other_pr(30, "chore/release-v1-3-0", &["VERSION"])];
    let (acts, _) = run(10, &c, &s, &obs);
    assert_eq!(acts, ["merge #30 b squash"]);
    // check を待つ間は、ほかも待つ
    obs.prs.get_mut(&30).unwrap().checks = vec![check("test", CheckResult::Pending)];
    let (acts, _) = run(10, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
}

// ---- 2. ----

#[test]
fn each_condition_has_its_own_news() {
    type Edit = fn(&mut PrObs);
    let long = SETTLE_SECS * 10;
    let cases: &[(&str, i64, Edit, &str)] = &[
        (
            "人が別の head で merge した",
            1,
            |p| {
                p.state = PrState::Merged;
                p.merge_commit = Some(sha('c'));
                p.head_oid = sha('d');
            },
            "merged",
        ),
        ("閉じた", 1, |p| p.state = PrState::Closed, "withdrawn"),
        ("期限切れ", DAY, |_| {}, "expired"),
        (
            "head が替わった",
            1,
            |p| p.head_oid = sha('d'),
            "stale-approval",
        ),
        (
            "期限切れは head の替わりより先",
            DAY,
            |p| p.head_oid = sha('d'),
            "expired",
        ),
        (
            "競合",
            1,
            |p| p.mergeable = Mergeable::Conflicting,
            "needs-fix",
        ),
        (
            "競合 (状態の方)",
            1,
            |p| p.merge_state = MergeState::Dirty,
            "needs-fix",
        ),
        (
            "check の失敗 (ほかの check は待ち)",
            1,
            |p| {
                p.checks = vec![
                    check("a", CheckResult::Pending),
                    check("b", CheckResult::Fail),
                ];
            },
            "needs-fix",
        ),
        (
            "base に遅れた",
            1,
            |p| p.merge_state = MergeState::Behind,
            "needs-fix",
        ),
        ("draft", 1, |p| p.is_draft = true, "blocked"),
        (
            "直しを求められた",
            1,
            |p| p.review = Review::ChangesRequested,
            "blocked",
        ),
        (
            "レビューが要る",
            1,
            |p| p.review = Review::Required,
            "blocked",
        ),
        (
            "保護が止めている (落ち着いた後)",
            long,
            |p| p.merge_state = MergeState::Blocked,
            "blocked",
        ),
        (
            "保護が止めている (check が出そろう前かもしれない)",
            1,
            |p| p.merge_state = MergeState::Blocked,
            "",
        ),
        ("計算中", 1, |p| p.mergeable = Mergeable::Unknown, ""),
        (
            "check の待ち",
            1,
            |p| p.checks = vec![check("a", CheckResult::Pending)],
            "",
        ),
    ];
    for (name, now, edit, want) in cases {
        let s = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
        let mut pr = open_pr(12, 'a');
        edit(&mut pr);
        let d = decide(at(*now), &mechanical(), &s, &observation(vec![pr]));
        let kinds: Vec<&str> = d
            .actions
            .iter()
            .map(|a| match a {
                Action::EmitEvent(e) => e.kind.name(),
                other => panic!("{name}: {other:?}"),
            })
            .collect();
        let want: &[&str] = if want.is_empty() { &[] } else { &[want] };
        assert_eq!(kinds, want, "{name}");
        // 終わらない依頼は、わけつきで写しに残る
        assert_eq!(
            d.view.pending_merges.len(),
            usize::from(want.is_empty()),
            "{name}"
        );
        if let Some(Action::EmitEvent(e)) = d.actions.first() {
            assert!(
                e.summary.starts_with("owner/demo-repo #12"),
                "{name}: {}",
                e.summary
            );
            assert_eq!(e.intent_ids, ["i1"], "{name}");
        }
    }
    // 見つからない PR
    let s = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
    let (acts, _) = run(1, &mechanical(), &s, &observation(Vec::new()));
    assert_eq!(acts, ["withdrawn i1 → ABC-1"]);
}

#[test]
fn a_renewed_approval_counts_from_the_new_one() {
    // 6 時間の期限の直前に承認し直したら、期限はそこから。並ぶ順は最初のまま
    let c = mechanical();
    let mut s = state(vec![
        record("i1", 0, who(1), merge(12, 'a', 21_600)),
        record("i2", 10, who(2), merge(13, 'b', 21_600)),
        record("i3", 20_000, who(1), merge(12, 'a', 41_600)),
    ]);
    let mut waiting = open_pr(12, 'a');
    waiting.checks = vec![check("test", CheckResult::Pending)];
    let obs = observation(vec![waiting, open_pr(13, 'b')]);
    assert_eq!(run(21_600, &c, &s, &obs).0, ["expired i2 → ABC-2"]);
    s.intents[1] = record("i2", 21_000, who(2), merge(13, 'b', 41_600));
    let obs = observation(vec![open_pr(12, 'a'), open_pr(13, 'b')]);
    assert_eq!(run(21_600, &c, &s, &obs).0, ["merge #12 a squash"]);
}

#[test]
fn news_say_what_to_do_next() {
    let s = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
    let mut pr = open_pr(12, 'a');
    pr.head_oid = sha('d');
    let d = decide(at(1), &mechanical(), &s, &observation(vec![pr]));
    let Action::EmitEvent(e) = &d.actions[0] else {
        panic!("{:?}", d.actions)
    };
    assert_eq!(
        e.summary,
        "owner/demo-repo #12 は承認の後に head が替わった (aaaaaaa → ddddddd)"
    );
    let detail = e.detail.as_deref().unwrap();
    assert!(
        detail.contains(&format!(
            "pjp mq submit merge owner/demo-repo 12 --head {}",
            sha('d')
        )),
        "{detail}"
    );
}

#[test]
fn trouble_in_front_does_not_stop_the_rest() {
    let c = mechanical();
    let s = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record("i2", 1, who(1), release(&[12], ReleaseMode::Train, DAY)),
        record("i3", 2, who(2), merge(13, 'b', DAY)),
        record("i4", 3, who(3), release(&[14], ReleaseMode::Train, DAY)),
    ]);
    let mut broken = open_pr(12, 'a');
    broken.checks = vec![check("test", CheckResult::Fail)];
    let obs = observation(vec![
        broken.clone(),
        open_pr(13, 'b'),
        merged_pr(14, 'd', 'e', 0),
    ]);
    let (acts, _) = run(5, &c, &s, &obs);
    assert_eq!(acts, ["needs-fix i1 → ABC-1", "merge #13 b squash"]);
    // 直す PR の release の依頼は残るが、ほかのまとめを待たせない
    let mut s = s;
    s.events = vec![
        event(EventKind::NeedsFix, 5, &["i1"], &[who(1)]),
        event(EventKind::Merged, 6, &["i3"], &[who(2)]),
    ];
    let obs = observation(vec![broken, merged_pr(14, 'd', 'e', 0)]);
    let (acts, view) = run(66, &c, &s, &obs);
    assert_eq!(
        acts,
        ["take release hc:host-a/t3 i4", "release-turn i4 → ABC-3"]
    );
    assert_eq!(view.pending_releases[0].state, "#12 の merge を待つ");
}

#[test]
fn blacklisted_checks_only_and_no_checks() {
    // advisory の失敗は止めず、ほかは落ちた・取り消された check が 1 つでも止める (要る check の名前を並べない)
    let s = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
    let mut c = mechanical();
    let mut pr = open_pr(12, 'a');
    pr.checks = vec![
        check("scan", CheckResult::Fail),
        check("test", CheckResult::Pass),
    ];
    assert_eq!(
        run(1, &c, &s, &observation(vec![pr.clone()])).0,
        ["needs-fix i1 → ABC-1"]
    );
    for name in ["ci / scan", "scan"] {
        c.merge.advisory_checks = vec![name.to_owned()];
        assert_eq!(
            run(1, &c, &s, &observation(vec![pr.clone()])).0,
            ["merge #12 a squash"],
            "{name}"
        );
    }
    // check が 1 つも無い PR は、しばらく待ってから会話に番を渡す (機械では merge しない)。許していれば機械で merge する
    pr.checks.clear();
    let obs = observation(vec![pr]);
    let (acts, view) = run(1, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert_eq!(view.next_eval_at, Some(at(SETTLE_SECS)));
    let (acts, _) = run(SETTLE_SECS, &c, &s, &obs);
    assert_eq!(
        acts,
        ["take merge hc:host-a/t1 i1", "merge-turn i1 → ABC-1"]
    );
    c.merge.allow_no_checks = true;
    assert_eq!(run(1, &c, &s, &obs).0, ["merge #12 a squash"]);
}

// ---- 3. ----

#[test]
fn a_now_release_goes_first_and_holds_later_approvals() {
    let c = mechanical();
    let s = state(vec![
        record("i0", 0, who(9), merge(11, 'e', DAY)),
        record("i1", 1, who(1), merge(12, 'a', DAY)),
        record("i2", 2, who(1), release(&[12], ReleaseMode::Now, DAY)),
        record("i3", 3, who(2), merge(13, 'b', DAY)),
    ]);
    // 12 の check を待つ間: 前に承認された 11 は進み、後の 13 は release の後に回る
    let mut waiting = open_pr(12, 'a');
    waiting.checks = vec![check("test", CheckResult::Pending)];
    let obs = observation(vec![open_pr(11, 'e'), waiting.clone(), open_pr(13, 'b')]);
    let (acts, view) = run(5, &c, &s, &obs);
    assert_eq!(acts, ["merge #11 e squash"]);
    assert_eq!(view.pending_merges[2].state, "単独の release (#12) の後");
    // 要る PR そのものは、release の依頼より後に承認されても進む
    let late = state(vec![
        record("i2", 0, who(1), release(&[12], ReleaseMode::Now, DAY)),
        record("i1", 1, who(1), merge(12, 'a', DAY)),
    ]);
    assert_eq!(
        run(5, &c, &late, &observation(vec![open_pr(12, 'a')])).0,
        ["merge #12 a squash"]
    );
    // 12 が merge されたら、待たずに release の番を渡す (前に承認された 11 より先)
    let obs = observation(vec![
        open_pr(11, 'e'),
        merged_pr(12, 'a', 'c', 9),
        open_pr(13, 'b'),
    ]);
    let (acts, _) = run(10, &c, &s, &obs);
    assert_eq!(
        acts,
        [
            "merged i1 → ABC-1",
            "take release hc:host-a/t1 i2",
            "release-turn i2 → ABC-1"
        ]
    );
    // 12 が直しになったら、見込みが無いので 13 を止めない
    waiting.checks = vec![check("test", CheckResult::Fail)];
    let obs = observation(vec![merged_pr(11, 'e', 'f', 6), waiting, open_pr(13, 'b')]);
    let (acts, _) = run(20, &c, &s, &obs);
    assert_eq!(
        acts,
        [
            "merged i0 → ABC-9",
            "needs-fix i1 → ABC-1",
            "merge #13 b squash"
        ]
    );
}

// ---- 4. ----

#[test]
fn merges_overtake_waiting_prs_in_approval_order() {
    let c = mechanical();
    let s = state(vec![
        record("i1", 0, who(1), merge(14, 'a', DAY)),
        record("i2", 1, who(2), merge(13, 'b', DAY)),
        record("i3", 2, who(3), merge(12, 'c', DAY)),
    ]);
    let mut slow = open_pr(14, 'a');
    slow.checks = vec![check("test", CheckResult::Pending)];
    let obs = observation(vec![slow, open_pr(13, 'b'), open_pr(12, 'c')]);
    // 番号の小さい順でなく、承認の順
    assert_eq!(run(5, &c, &s, &obs).0, ["merge #13 b squash"]);
}

#[test]
fn stacked_prs_wait_for_the_one_below() {
    let c = mechanical();
    let s = state(vec![
        record("i1", 0, who(1), merge(13, 'b', DAY)),
        record("i2", 1, who(1), merge(12, 'a', DAY)),
    ]);
    let mut upper = open_pr(13, 'b');
    upper.base_ref = "feat/12".to_owned();
    let obs = observation(vec![open_pr(12, 'a'), upper.clone()]);
    let (acts, view) = run(5, &c, &s, &obs);
    assert_eq!(acts, ["merge #12 a squash"]);
    assert_eq!(
        view.pending_merges[0].state,
        "#12 の上に積んであるので、その後"
    );
    // 下の PR が承認されていなければ、機械では merge しない (base が既定の branch でない)
    let alone = state(vec![record("i1", 0, who(1), merge(13, 'b', DAY))]);
    assert_eq!(
        run(5, &c, &alone, &observation(vec![upper.clone()])).0,
        ["take merge hc:host-a/t1 i1", "merge-turn i1 → ABC-1"]
    );
    // fork の main からの PR は、main に向けたほかの PR の下にはならない
    let mut fork = open_pr(12, 'a');
    fork.head_ref = "main".to_owned();
    fork.checks = vec![check("test", CheckResult::Pending)];
    upper.base_ref = "main".to_owned();
    assert_eq!(
        run(5, &c, &s, &observation(vec![fork, upper])).0,
        ["merge #13 b squash"]
    );
}

#[test]
fn merge_modes() {
    let s = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
    let obs = observation(vec![open_pr(12, 'a')]);
    let mut c = MqConfig::default();
    let turn = ["take merge hc:host-a/t1 i1", "merge-turn i1 → ABC-1"];
    assert_eq!(run(1, &c, &s, &obs).0, turn, "既定は番を渡す");
    c.merge.mode = MergeMode::Shadow;
    let mut want = vec!["shadow #12 squash".to_owned()];
    want.extend(turn.map(ToOwned::to_owned));
    assert_eq!(run(1, &c, &s, &obs).0, want);
    // 番の知らせには、承認した head を付けたコマンドが入る
    let d = decide(at(1), &c, &s, &obs);
    let Some(Action::EmitEvent(e)) = d.actions.last() else {
        panic!("{:?}", d.actions)
    };
    let detail = e.detail.as_deref().unwrap();
    assert!(
        detail.starts_with(&format!(
            "gh pr merge 12 --repo owner/demo-repo --squash --match-head-commit {}",
            sha('a')
        )),
        "{detail}"
    );
    // 方法は 依頼 → 設定 → GitHub の既定。repo が許さない方法なら止まる
    c = mechanical();
    c.merge.method = Some(MergeMethod::Rebase);
    assert_eq!(run(1, &c, &s, &obs).0, ["merge #12 a rebase"]);
    let mut only_squash = obs.clone();
    only_squash.allowed_methods = vec![MergeMethod::Squash];
    assert_eq!(run(1, &c, &s, &only_squash).0, ["blocked i1 → ABC-1"]);
}

#[test]
fn turns_go_to_reachable_conversations_and_give_up_after_two() {
    let c = MqConfig::default();
    let obs = observation(vec![open_pr(12, 'a')]);
    let mut s = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record("i2", 1, who(2), merge(12, 'a', DAY)),
        record("i3", 2, who(3), merge(12, 'a', DAY)),
    ]);
    let first = |s: &LocalState| run(3000, &c, s, &obs).0[0].clone();
    // 後から承認した会話 → 待っている会話 → 届く会話
    assert_eq!(first(&s), "take merge hc:host-a/t3 i1,i2,i3");
    s.waiting.insert(who(1).key());
    assert_eq!(first(&s), "take merge hc:host-a/t1 i1,i2,i3");
    s.waiting.clear();
    s.unreachable = [who(3).key()].into();
    assert_eq!(first(&s), "take merge hc:host-a/t2 i1,i2,i3");
    s.unreachable = [who(1).key(), who(2).key(), who(3).key()].into();
    let (acts, view) = run(3000, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert!(
        view.waiting_reason
            .unwrap()
            .contains("番を渡せる会話が無い")
    );
    // 実らなかった番の次は、別の会話に渡す
    s.unreachable.clear();
    s.events = vec![event(
        EventKind::MergeTurn,
        10,
        &["i1", "i2", "i3"],
        &[who(3)],
    )];
    assert_eq!(first(&s), "take merge hc:host-a/t2 i1,i2,i3");
    // 2 回実らなければ人に回し、依頼を終える
    s.events.push(event(
        EventKind::MergeTurn,
        1000,
        &["i1", "i2", "i3"],
        &[who(2)],
    ));
    assert_eq!(first(&s), "escalated i1,i2,i3 → ABC-1,ABC-2,ABC-3");
    // 承認し直したら、数え直す
    s.intents
        .push(record("i4", 2000, who(1), merge(12, 'a', DAY)));
    assert_eq!(first(&s), "take merge hc:host-a/t3 i1,i2,i3,i4");
}

// ---- 5. ----

/// 12 と 13 が merge 済みで、A (0 秒) と B (30 秒) がまとめの release を頼んでいる。
fn two_trains() -> (LocalState, Observation) {
    let s = state(vec![
        record("a", 0, who(1), release(&[12], ReleaseMode::Train, DAY)),
        record("b", 30, who(2), release(&[13], ReleaseMode::Train, DAY)),
    ]);
    let obs = observation(vec![
        merged_pr(12, 'a', 'c', 5),
        merged_pr(13, 'b', 'd', 20),
    ]);
    (s, obs)
}

#[test]
fn trains_wait_for_a_quiet_minute_and_go_once() {
    let c = MqConfig::default();
    let (s, obs) = two_trains();
    for now in [31, 89] {
        let (acts, view) = run(now, &c, &s, &obs);
        assert!(acts.is_empty(), "{now}: {acts:?}");
        assert_eq!(view.next_eval_at, Some(at(90)), "{now}");
    }
    let (acts, _) = run(90, &c, &s, &obs);
    assert_eq!(
        acts,
        ["take release hc:host-a/t2 a,b", "release-turn a,b → ABC-2"]
    );
    // 最後の merge からも数える
    let mut late = obs;
    late.prs.insert(13, merged_pr(13, 'b', 'd', 70));
    assert!(run(129, &c, &s, &late).0.is_empty());
    assert_eq!(run(130, &c, &s, &late).0.len(), 2);
}

#[test]
fn trains_wait_for_coming_prs_up_to_the_hold() {
    let c = MqConfig::default();
    let (mut s, mut obs) = two_trains();
    s.intents.push(record("m", 40, who(3), merge(14, 'e', DAY)));
    let mut slow = open_pr(14, 'e');
    slow.checks = vec![check("test", CheckResult::Pending)];
    obs.prs.insert(14, slow.clone());
    let (acts, view) = run(200, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    let why = view.waiting_reason.unwrap();
    assert!(why.contains("#14 の merge を待って"), "{why}");
    // 最初の merge (5 秒) から 900 秒で打ち切る
    assert_eq!(view.next_eval_at, Some(at(905)));
    assert_eq!(run(905, &c, &s, &obs).0[0], "take release hc:host-a/t2 a,b");
    // 直しになった PR は待たない
    slow.checks = vec![check("test", CheckResult::Fail)];
    obs.prs.insert(14, slow);
    assert_eq!(run(200, &c, &s, &obs).0.len(), 3);
}

#[test]
fn a_train_for_an_old_merge_still_waits_for_others() {
    // 1 時間前に merge した PR の release を、今 (3600 秒) 頼んだ。待つ上限を過ぎたとみて、すぐ始めない
    let c = MqConfig::default();
    let mut s = state(vec![record(
        "a",
        3600,
        who(1),
        release(&[12], ReleaseMode::Train, DAY),
    )]);
    let mut obs = observation(vec![merged_pr(12, 'a', 'c', 5)]);
    let (acts, view) = run(3601, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert_eq!(view.next_eval_at, Some(at(3660)));
    assert_eq!(run(3660, &c, &s, &obs).0.len(), 2);
    // 続けて承認された PR は、依頼から 900 秒まで待つ
    s.intents
        .push(record("m", 3610, who(2), merge(14, 'e', DAY)));
    let mut slow = open_pr(14, 'e');
    slow.checks = vec![check("test", CheckResult::Pending)];
    obs.prs.insert(14, slow);
    assert!(run(4499, &c, &s, &obs).0.is_empty());
    assert_eq!(run(4500, &c, &s, &obs).0[0], "take release hc:host-a/t1 a");
}

#[test]
fn flush_skips_the_wait_once() {
    let c = MqConfig::default();
    let (mut s, obs) = two_trains();
    s.intents.push(record("f", 32, who(2), Intent::Flush));
    assert_eq!(run(33, &c, &s, &obs).0.len(), 2);
    // 一度使った flush は、次のまとめには効かない
    s.events = vec![
        event(EventKind::ReleaseTurn, 33, &["a", "b"], &[who(2)]),
        event(EventKind::Released, 40, &["a", "b"], &[who(1), who(2)]),
    ];
    s.intents.push(record(
        "c",
        50,
        who(3),
        release(&[12], ReleaseMode::Train, DAY),
    ));
    let (acts, _) = run(51, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    // 依頼より前の flush は効かない
    let mut early = state(vec![record("f", 0, who(1), Intent::Flush)]);
    early.intents.push(record(
        "a",
        1,
        who(1),
        release(&[12], ReleaseMode::Train, DAY),
    ));
    assert!(run(2, &c, &early, &obs).0.is_empty());
}

#[test]
fn a_version_tag_with_all_prs_closes_every_request() {
    let c = MqConfig::default();
    let (mut s, mut obs) = two_trains();
    s.intents.push(record(
        "n",
        31,
        who(3),
        release(&[12, 13], ReleaseMode::Now, DAY),
    ));
    s.intents.push(record(
        "x",
        31,
        who(4),
        release(&[14], ReleaseMode::Train, DAY),
    ));
    obs.prs.insert(14, merged_pr(14, 'e', 'f', 32));
    // v1.3.0 は 12・13 を含み、14 は含まない
    obs.tags = vec![tag("v1.3.0", '9'), tag("v1.2.0", '8')];
    for commit in ['c', 'd'] {
        obs.contains.insert((sha('9'), sha(commit)));
    }
    let d = decide(at(33), &c, &s, &obs);
    let acts: Vec<String> = d.actions.iter().map(brief).collect();
    assert_eq!(
        acts,
        [
            "released a → ABC-1",
            "released b → ABC-2",
            "released n → ABC-3"
        ]
    );
    let Action::EmitEvent(e) = &d.actions[0] else {
        panic!("{:?}", d.actions)
    };
    assert_eq!(e.tag.as_deref(), Some("v1.3.0"));
    assert_eq!(
        e.url.as_deref(),
        Some("https://github.com/owner/demo-repo/releases/tag/v1.3.0")
    );
    assert_eq!(d.view.pending_releases.len(), 1);
    // 番の途中で版が出たら、札を外す
    s.lease = Some(lease(LeasePurpose::Release, 3600, &["a", "b"]));
    s.events = vec![event(EventKind::ReleaseTurn, 1, &["a", "b"], &[who(2)])];
    assert_eq!(run(40, &c, &s, &obs).0[0], "drop-lease 札の仕事が済んだ");
}

#[test]
fn release_requests_end_when_they_cannot_be_met() {
    let mut c = MqConfig::default();
    let s = state(vec![record(
        "a",
        0,
        who(1),
        release(&[12, 13], ReleaseMode::Train, DAY),
    )]);
    let mut closed = open_pr(13, 'b');
    closed.state = PrState::Closed;
    let obs = observation(vec![merged_pr(12, 'a', 'c', 0), closed]);
    assert_eq!(run(1, &c, &s, &obs).0, ["withdrawn a → ABC-1"]);
    let obs = observation(vec![merged_pr(12, 'a', 'c', 0), open_pr(13, 'b')]);
    let (acts, view) = run(100, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert_eq!(view.pending_releases[0].state, "#13 の merge を待つ");
    assert_eq!(run(DAY, &c, &s, &obs).0, ["expired a → ABC-1"]);
    c.release.strategy = ReleaseStrategy::None;
    assert_eq!(run(1, &c, &s, &obs).0, ["blocked a → ABC-1"]);
}

#[test]
fn two_fruitless_release_turns_open_the_breaker() {
    let c = MqConfig::default();
    let (mut s, obs) = two_trains();
    s.events = vec![
        event(EventKind::ReleaseTurn, 90, &["a", "b"], &[who(2)]),
        event(EventKind::ReleaseTurn, 3700, &["a", "b"], &[who(1)]),
    ];
    let (acts, _) = run(7400, &c, &s, &obs);
    // 依頼は終わらせない (resume で続けられる)
    assert_eq!(acts, ["open-breaker", "escalated  → ABC-1,ABC-2"]);
    // 人が resume した後は、数え直して渡す
    s.circuit.release_breaker.resume(at(7500));
    assert_eq!(run(7600, &c, &s, &obs).0.len(), 2);
}

#[test]
fn cancels_are_told_once() {
    let c = MqConfig::default();
    let mut s = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record(
            "x",
            1,
            who(1),
            Intent::Cancel {
                intent_ids: vec!["i1".to_owned()],
            },
        ),
    ]);
    let obs = observation(vec![open_pr(12, 'a')]);
    assert_eq!(run(2, &c, &s, &obs).0, ["canceled i1 → ABC-1"]);
    s.events = vec![event(EventKind::Canceled, 2, &["i1"], &[who(1)])];
    assert!(run(3, &c, &s, &obs).0.is_empty());
}

#[test]
fn defaults_of_the_release_window() {
    // 既定の値は、文書 (nix/README.md) と同じ
    let r: ReleaseConfig = MqConfig::default().release;
    assert_eq!((r.debounce_seconds, r.max_hold_seconds), (60, 900));
}
