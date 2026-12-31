//! 次の 1 手の表駆動テスト。作った GitHub の今と手元の承認から、すること (短い字にしたもの) を見る。
//!
//! ## 確かめること
//!
//! - 0. pause・札・遮断器は新しい仕事を止め、期限の切れた札と仕事の済んだ番の札は外す。知らせる前に落ちた番は知らせ直す
//! - 1. 開いている版上げ PR (branch の名前か VERSION だけの変更) は新しい merge と release を止め、その PR 自身の承認だけを進める
//! - 2. 済んだ・閉じた・期限切れ・head の替わり・競合・check の失敗・draft・レビュー・保護を、それぞれの種類で知らせる。直すものは後ろを止めない
//! - 3. 単独の release は待たずに始め、後から承認された PR は、その release が済むまで入れない (見込みの無い単独の release は止めない)
//! - 4. check を待つ PR を追い越し、承認の順に 1 本。積んだ PR は下の PR の後。merge.mode ごとに、機械・控え・番に分かれる
//! - 5. まとめの release は、最後の依頼・merge から 60 秒・最初の merge から 900 秒・flush で始まり、依頼を 1 回に合わせる
//! - 既定の branch の先頭の check は、先頭ができてから 60 秒は、通っていても通ったと決めない (run がまだ並んでいない)。全部は読めなければ返す
//! - 版のタグが依頼の PR を全部含めば、release せずに全部の会話へ済んだと知らせる
//! - 番は待っている会話を先に選び、届かない会話には渡さない。2 回実らない番は人に回す

use std::collections::BTreeSet;

use super::*;
use crate::model::{CircuitState, MergeConfig, OutboxEvent, ReleaseConfig};
use crate::observe::{CheckResult, Mergeable, TagObs};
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
        mirror_has_work: false,
        worker_stuck: None,
        branch_updates: BTreeMap::new(),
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
        dispatch: None,
        worker: None,
    }
}

fn show_plan(p: &ReleaseWorkerPlan) -> String {
    let prs: Vec<String> = p.prs.iter().map(|n| format!("#{n}")).collect();
    format!(
        "{} {} {} {}",
        p.repo,
        prs.join(","),
        p.max_level.name(),
        p.base_tag
    )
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
        Action::UpdateBranch {
            pr,
            expected_head,
            attempt,
            ..
        } => {
            format!("update-branch #{pr} {} #{attempt}", &expected_head[..1])
        }
        Action::AcceptUpdatedHead {
            pr,
            prev_head,
            new_head,
            ..
        } => {
            format!("accept-head #{pr} {}→{}", &prev_head[..1], &new_head[..1])
        }
        Action::LogShadowUpdateBranch { pr, base_ref, .. } => {
            format!("shadow-update #{pr} {base_ref}")
        }
        Action::ExecuteReleasePrMerge {
            pr,
            head,
            method,
            kind,
            ..
        } => {
            format!(
                "release-merge {kind} #{pr} {} {}",
                &head[..1],
                method.name()
            )
        }
        Action::CreateTag { tag, commit, .. } => {
            format!("create-tag {tag} {}", &commit[..1])
        }
        Action::DispatchReleaseWorkflow {
            workflow, git_ref, ..
        } => {
            format!("dispatch {workflow} {git_ref}")
        }
        Action::SpawnReleaseWorker(p) => format!("spawn-worker {}", show_plan(p)),
        Action::ReplaceReleaseWorker(Some(p)) => format!("replace-worker {}", show_plan(p)),
        Action::ReplaceReleaseWorker(None) => "retire-worker".to_owned(),
        Action::LogShadowMerge { pr, method, .. } => format!("shadow #{pr} {}", method.name()),
        Action::AcquireMergeLease(l) => {
            format!("take merge {} {}", l.owner, l.intent_ids.join(","))
        }
        Action::AcquireReleaseLease(l) => {
            format!("take release {} {}", l.owner, l.intent_ids.join(","))
        }
        Action::OpenReleaseBreaker { .. } => "open-breaker".to_owned(),
        Action::AddMirrorLabel { pr, label } => format!("add-label #{pr} {label}"),
        Action::RemoveMirrorLabel { pr, label } => format!("remove-label #{pr} {label}"),
        Action::WarnMirrorLabel(r) => {
            format!("warn-mirror #{} {} {}", r.pr, r.label, r.code.name())
        }
    }
}

fn actions(d: &Decision) -> Vec<String> {
    d.actions.iter().map(brief).collect()
}

fn run(now: i64, config: &MqConfig, s: &LocalState, obs: &Observation) -> (Vec<String>, View) {
    let d = decide(at(now), config, s, obs);
    (actions(&d), d.view)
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

    // 通常機能ブランチが bump_pr_patterns のファイルと機能コードを両方含んでいても版上げ PR と誤認せず merge・release を止めない
    let mut c_with_changelog = mechanical();
    c_with_changelog.release.bump_pr_patterns =
        vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()];
    let mut obs = observation(prs());
    obs.open_prs = vec![
        other_pr(12, "feat/12", &["src/a.rs"]),
        other_pr(
            30,
            "feat/feature-with-changelog",
            &["CHANGELOG.md", "src/main.rs"],
        ),
    ];
    let (acts, view) = run(10, &c_with_changelog, &s, &obs);
    assert_eq!(acts[1], "take release hc:host-a/t3 i3");
    assert!(view.waiting_reason.is_none());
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
            "base に遅れた (fork PR は自動更新せず needs-fix)",
            1,
            |p| {
                p.merge_state = MergeState::Behind;
                p.is_cross_repository = Some(true);
            },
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

// ---- Step 2a: 機械 release 4 戦略の表駆動テスト ----

fn release_cfg(strategy: ReleaseStrategy) -> MqConfig {
    MqConfig {
        merge: MergeConfig {
            mode: MergeMode::Mechanical,
            ..MqConfig::default().merge
        },
        release: ReleaseConfig {
            strategy,
            ..MqConfig::default().release
        },
        ..MqConfig::default()
    }
}

fn release_with_level(requires: &[u64], mode: ReleaseMode, max_level: Option<Level>) -> Intent {
    Intent::Release {
        requires: requires.to_vec(),
        mode,
        max_level,
        expires_at: at(DAY),
    }
}

#[test]
fn strategy_tag_table() {
    struct Case {
        name: &'static str,
        title: &'static str,
        head_ref: &'static str,
        tags: Vec<TagObs>,
        prerelease_tags: Vec<TagObs>,
        max_level: Option<Level>,
        head_check: CheckResult,
        on_default_branch: bool,
        tag_prefix: &'static str,
        want: &'static str,
    }
    let cases = [
        Case {
            name: "patch 正常",
            title: "fix: null pointer",
            head_ref: "fix/12",
            tags: vec![tag("v1.2.0", '9')],
            prerelease_tags: vec![],
            max_level: Some(Level::Patch),
            head_check: CheckResult::Pass,
            on_default_branch: true,
            tag_prefix: "v",
            want: "create-tag v1.2.1 0",
        },
        Case {
            name: "minor 正常",
            title: "feat: add tag strategy",
            head_ref: "feat/12",
            tags: vec![tag("v1.2.0", '9')],
            prerelease_tags: vec![],
            max_level: Some(Level::Minor),
            head_check: CheckResult::Pass,
            on_default_branch: true,
            tag_prefix: "v",
            want: "create-tag v1.3.0 0",
        },
        Case {
            name: "空 prefix 正常",
            title: "fix: typo",
            head_ref: "fix/12",
            tags: vec![tag("1.2.0", '9')],
            prerelease_tags: vec![],
            max_level: None,
            head_check: CheckResult::Pass,
            on_default_branch: true,
            tag_prefix: "",
            want: "create-tag 1.2.1 0",
        },
        Case {
            name: "初回 release は escalated",
            title: "fix: first",
            head_ref: "fix/12",
            tags: vec![],
            prerelease_tags: vec![],
            max_level: None,
            head_check: CheckResult::Pass,
            on_default_branch: true,
            tag_prefix: "v",
            want: "escalated r1 → ABC-1",
        },
        Case {
            name: "major 上げは escalated",
            title: "feat!: breaking change",
            head_ref: "feat/12",
            tags: vec![tag("v1.2.0", '9')],
            prerelease_tags: vec![],
            max_level: Some(Level::Major),
            head_check: CheckResult::Pass,
            on_default_branch: true,
            tag_prefix: "v",
            want: "escalated r1 → ABC-1",
        },
        Case {
            name: "--max-level 超過は escalated",
            title: "feat: new feature",
            head_ref: "feat/12",
            tags: vec![tag("v1.2.0", '9')],
            prerelease_tags: vec![],
            max_level: Some(Level::Patch),
            head_check: CheckResult::Pass,
            on_default_branch: true,
            tag_prefix: "v",
            want: "escalated r1 → ABC-1",
        },
        Case {
            name: "より新しい pre-release タグがあれば escalated",
            title: "fix: bug",
            head_ref: "fix/12",
            tags: vec![tag("v1.2.0", '9')],
            prerelease_tags: vec![tag("v1.3.0-rc.1", '8')],
            max_level: None,
            head_check: CheckResult::Pass,
            on_default_branch: true,
            tag_prefix: "v",
            want: "escalated r1 → ABC-1",
        },
        Case {
            name: "defaultBranch の祖先でないなら escalated",
            title: "fix: bug",
            head_ref: "fix/12",
            tags: vec![tag("v1.2.0", '9')],
            prerelease_tags: vec![],
            max_level: None,
            head_check: CheckResult::Pass,
            on_default_branch: false,
            tag_prefix: "v",
            want: "escalated r1 → ABC-1",
        },
        Case {
            name: "head CI 失敗は escalated",
            title: "fix: bug",
            head_ref: "fix/12",
            tags: vec![tag("v1.2.0", '9')],
            prerelease_tags: vec![],
            max_level: None,
            head_check: CheckResult::Fail,
            on_default_branch: true,
            tag_prefix: "v",
            want: "escalated r1 → ABC-1",
        },
        Case {
            name: "head CI 実行中は待機",
            title: "fix: bug",
            head_ref: "fix/12",
            tags: vec![tag("v1.2.0", '9')],
            prerelease_tags: vec![],
            max_level: None,
            head_check: CheckResult::Pending,
            on_default_branch: true,
            tag_prefix: "v",
            want: "",
        },
    ];
    for tc in cases {
        let mut c = release_cfg(ReleaseStrategy::Tag);
        c.release.tag_prefix = tc.tag_prefix.to_owned();
        let s = state(vec![record(
            "r1",
            0,
            who(1),
            release_with_level(&[12], ReleaseMode::Now, tc.max_level),
        )]);
        let mut p = merged_pr(12, 'a', 'c', -300);
        p.title = tc.title.to_owned();
        p.head_ref = tc.head_ref.to_owned();
        let mut obs = observation(vec![p]);
        obs.tags = tc.tags;
        obs.prerelease_tags = tc.prerelease_tags;
        obs.head_checks = vec![check("test", tc.head_check)];
        if !tc.on_default_branch {
            obs.default_branch_contains.clear();
        }
        let (acts, _) = run(20, &c, &s, &obs);
        let got = acts.join(";");
        assert_eq!(got, tc.want, "{}", tc.name);
    }
}

#[test]
fn a_fresh_head_is_not_judged_before_its_runs_are_listed() {
    let c = release_cfg(ReleaseStrategy::Tag);
    let s = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Now, DAY),
    )]);
    let mut obs = observation(vec![merged_pr(12, 'a', 'c', 100)]);
    obs.tags = vec![tag("v1.2.0", '9')];
    let tagged = ["create-tag v1.2.1 0"];
    let waits = |c: &MqConfig, obs: &Observation, now: i64, until: i64| {
        let (acts, view) = run(now, c, &s, obs);
        assert!(acts.is_empty(), "{now}: {acts:?}");
        assert_eq!(view.next_eval_at, Some(at(until)), "{now}");
    };
    // 出ている check は通っているが、merge したばかり
    waits(&c, &obs, 101, 160);
    waits(&c, &obs, 159, 160);
    assert_eq!(run(160, &c, &s, &obs).0, tagged);
    // check が無くてよい repo でも、まだ並んでいないだけかもしれない
    let mut free = c.clone();
    free.merge.allow_no_checks = true;
    let mut none = obs.clone();
    none.head_checks.clear();
    waits(&free, &none, 101, 160);
    assert_eq!(run(160, &free, &s, &none).0, tagged);
    // 依頼の PR の後の merge で、先頭が新しくなっている
    obs.head_committed_at = Some(at(500));
    waits(&c, &obs, 501, 560);
    assert_eq!(run(560, &c, &s, &obs).0, tagged);
    // こちらの時計が少し遅れていても (GitHub を読んでいる間に先頭が替わっても)、できたばかりとみる
    waits(&c, &obs, 495, 560);
    // 未来の日付の commit では待ち続けない
    obs.head_committed_at = Some(at(DAY));
    assert_eq!(run(560, &c, &s, &obs).0, tagged);
}

#[test]
fn checks_that_cannot_all_be_read_never_pass() {
    // 既定の branch の先頭
    let c = release_cfg(ReleaseStrategy::Tag);
    let s = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Now, DAY),
    )]);
    let mut obs = observation(vec![merged_pr(12, 'a', 'c', 10)]);
    obs.tags = vec![tag("v1.2.0", '9')];
    let mut head = obs.clone();
    head.head_checks_truncated = true;
    assert_eq!(run(600, &c, &s, &head).0, ["escalated r1 → ABC-1"]);
    // 版上げ PR
    let mut bump = other_pr(30, "chore/release-v1-3-0", &["VERSION"]);
    bump.title = "chore: release v1.3.0".to_owned();
    bump.checks_truncated = true;
    let mut open = obs.clone();
    open.open_prs = vec![bump];
    let c = release_cfg(ReleaseStrategy::BumpPr);
    assert_eq!(run(600, &c, &s, &open).0, ["escalated r1 → ABC-1"]);
    // PR (機械では merge せず、番を渡す)
    let s = state(vec![record("m1", 0, who(1), merge(13, 'b', DAY))]);
    let mut pr = open_pr(13, 'b');
    pr.checks_truncated = true;
    let (acts, _) = run(600, &mechanical(), &s, &observation(vec![pr]));
    assert_eq!(
        acts,
        ["take merge hc:host-a/t1 m1", "merge-turn m1 → ABC-1"]
    );
}

#[test]
fn strategy_release_pr_bot_table() {
    let base_bot = || {
        let mut p = other_pr(
            50,
            "release-please--branches--main",
            &["CHANGELOG.md", "VERSION"],
        );
        p.title = "chore(main): release 1.3.0".to_owned();
        p.author = Some("release-please[bot]".to_owned());
        p.labels = vec!["autorelease: pending".to_owned()];
        p
    };
    type EditObs = fn(&mut Observation);
    let cases: &[(&str, EditObs, Option<Level>, &str)] = &[
        (
            "正常: bot PR を機械 merge",
            |_| {},
            Some(Level::Minor),
            "release-merge release-pr-bot #50 e squash",
        ),
        (
            "想定外 author は label 一致のみでは検出しない",
            |o| o.open_prs[0].author = Some("other-app[bot]".to_owned()),
            Some(Level::Minor),
            "",
        ),
        (
            "外部 fork の bot PR は検出しない",
            |o| o.open_prs[0].is_cross_repository = Some(true),
            Some(Level::Minor),
            "",
        ),
        (
            "想定外ファイル変更は escalated",
            |o| o.open_prs[0].files.push("src/main.rs".to_owned()),
            None,
            "escalated r1 → ABC-1",
        ),
        (
            "major 上げは escalated",
            |o| o.open_prs[0].title = "chore(main): release 2.0.0".to_owned(),
            Some(Level::Major),
            "escalated r1 → ABC-1",
        ),
        (
            "--max-level 超過は escalated",
            |_| {},
            Some(Level::Patch),
            "escalated r1 → ABC-1",
        ),
        (
            "pre-release は escalated",
            |o| o.open_prs[0].title = "chore(main): release 1.3.0-rc.1".to_owned(),
            None,
            "escalated r1 → ABC-1",
        ),
        (
            "初回 release は escalated",
            |o| o.tags.clear(),
            None,
            "escalated r1 → ABC-1",
        ),
        (
            "draft は escalated",
            |o| o.open_prs[0].is_draft = true,
            None,
            "escalated r1 → ABC-1",
        ),
        (
            "競合は escalated",
            |o| o.open_prs[0].mergeable = Mergeable::Conflicting,
            None,
            "escalated r1 → ABC-1",
        ),
        (
            "CI 失敗は escalated",
            |o| o.open_prs[0].checks = vec![check("test", CheckResult::Fail)],
            None,
            "escalated r1 → ABC-1",
        ),
        (
            "CI 実行中は待機",
            |o| o.open_prs[0].checks = vec![check("test", CheckResult::Pending)],
            None,
            "",
        ),
        (
            "bot PR が複数あると escalated",
            |o| {
                let mut second = o.open_prs[0].clone();
                second.number = 51;
                o.open_prs.push(second);
            },
            None,
            "escalated r1 → ABC-1",
        ),
    ];
    for &(name, edit, max_level, want) in cases {
        let c = release_cfg(ReleaseStrategy::ReleasePrBot);
        let s = state(vec![record(
            "r1",
            0,
            who(1),
            release_with_level(&[12], ReleaseMode::Now, max_level),
        )]);
        let mut obs = observation(vec![merged_pr(12, 'a', 'c', 10)]);
        obs.tags = vec![tag("v1.2.0", '9')];
        obs.open_prs = vec![base_bot()];
        edit(&mut obs);
        let (acts, _) = run(20, &c, &s, &obs);
        assert_eq!(acts.join(";"), want, "{name}");
    }
    // bot PR が開いていても、通常の merge 依頼は止まらない
    let c = release_cfg(ReleaseStrategy::ReleasePrBot);
    let s = state(vec![record("m1", 0, who(1), merge(13, 'b', DAY))]);
    let mut obs = observation(vec![open_pr(13, 'b')]);
    obs.open_prs = vec![base_bot()];
    assert_eq!(run(20, &c, &s, &obs).0, ["merge #13 b squash"]);
}

#[test]
fn strategy_workflow_dispatch_and_no_double_fire() {
    let mut c = release_cfg(ReleaseStrategy::WorkflowDispatch);
    let s = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Now, DAY),
    )]);
    let obs = observation(vec![merged_pr(12, 'a', 'c', -300)]);
    // workflow 未設定は escalated
    assert_eq!(run(20, &c, &s, &obs).0, ["escalated r1 → ABC-1"]);
    // workflow 設定済みなら 1 回起動 (workflow_ref 省略時は defaultBranch)
    c.release.workflow = Some("release.yml".to_owned());
    assert_eq!(run(20, &c, &s, &obs).0, ["dispatch release.yml main"]);
    // workflow_ref 指定時はその ref
    c.release.workflow_ref = Some("release".to_owned());
    assert_eq!(run(20, &c, &s, &obs).0, ["dispatch release.yml release"]);
    // dispatch 済み lease がある間は二重起動しない
    let mut dispatched = s.clone();
    dispatched.lease = Some(Lease {
        owner: "pjp-mq:workflow-dispatch".to_owned(),
        purpose: LeasePurpose::Release,
        acquired_at: at(20),
        expires_at: at(3620),
        reason: "workflow release.yml".to_owned(),
        intent_ids: vec!["r1".to_owned()],
        dispatch: Some(DispatchRecord {
            workflow: "release.yml".to_owned(),
            git_ref: "main".to_owned(),
            head_oid: sha('0'),
            dispatched_at: at(20),
        }),
        worker: None,
    });
    let (acts, view) = run(100, &c, &dispatched, &obs);
    assert!(acts.is_empty(), "二重起動しない: {acts:?}");
    assert!(view.waiting_reason.unwrap().contains("release.yml"));
    // workflow run 成功で DropLease + released
    let mut done_obs = obs.clone();
    done_obs.workflow_runs.push(crate::observe::WorkflowRunObs {
        workflow: "release.yml".to_owned(),
        head_branch: Some("main".to_owned()),
        head_sha: Some(sha('0')),
        event: Some("workflow_dispatch".to_owned()),
        result: CheckResult::Pass,
        created_at: Some(at(25)),
        url: Some("https://github.com/owner/demo-repo/actions/runs/1".to_owned()),
    });
    assert_eq!(
        run(120, &c, &dispatched, &done_obs).0,
        [
            "drop-lease workflow-dispatch の release が終わった",
            "released r1 → ABC-1"
        ]
    );
    // workflow run 失敗で DropLease + OpenReleaseBreaker + escalated
    let mut fail_obs = obs.clone();
    fail_obs.workflow_runs.push(crate::observe::WorkflowRunObs {
        workflow: "release.yml".to_owned(),
        head_branch: Some("main".to_owned()),
        head_sha: Some(sha('0')),
        event: Some("workflow_dispatch".to_owned()),
        result: CheckResult::Fail,
        created_at: Some(at(25)),
        url: None,
    });
    assert_eq!(
        run(120, &c, &dispatched, &fail_obs).0,
        [
            "drop-lease workflow-dispatch が失敗した",
            "open-breaker",
            "escalated  → ABC-1"
        ]
    );
    // 期限切れでも二重起動せず breaker を開く
    assert_eq!(
        run(4000, &c, &dispatched, &obs).0,
        [
            "drop-lease 期限が切れた",
            "open-breaker",
            "escalated  → ABC-1"
        ]
    );
}

#[test]
fn strategy_bump_pr_open_and_same_tree_vs_diff_tree() {
    let mut c = release_cfg(ReleaseStrategy::BumpPr);
    c.release.bump_pr_patterns = vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()];
    let s = state(vec![record(
        "r1",
        0,
        who(1),
        release_with_level(&[12], ReleaseMode::Now, Some(Level::Minor)),
    )]);

    // 1. 版上げ PR が無ければ従来どおり代表会話へ release-turn
    let mut obs = observation(vec![merged_pr(12, 'a', 'c', -300)]);
    obs.tags = vec![tag("v1.2.0", '9')];
    let (acts, _) = run(20, &c, &s, &obs);
    assert_eq!(
        acts,
        ["take release hc:host-a/t1 r1", "release-turn r1 → ABC-1"]
    );

    // 2. open な版上げ PR あり: 正常 / 異常 (表駆動)
    let make_open_bump = || {
        let mut p = other_pr(30, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
        p.title = "chore: release v1.3.0".to_owned();
        p
    };
    type EditBump = fn(&mut MqConfig, &mut Observation);
    let open_cases: &[(&str, EditBump, &str)] = &[
        (
            "正常: 自動 merge",
            |_, _| {},
            "release-merge bump-pr #30 e squash",
        ),
        (
            "bump_pr_auto_merge = false は待機",
            |cfg, _| cfg.release.bump_pr_auto_merge = false,
            "",
        ),
        (
            "想定外ファイル変更は escalated",
            |_, o| o.open_prs[0].files.push("src/lib.rs".to_owned()),
            "escalated r1 → ABC-1",
        ),
        (
            "files_truncated な版上げブランチは escalated",
            |_, o| o.open_prs[0].files_truncated = true,
            "escalated r1 → ABC-1",
        ),
        (
            "通常ブランチに CHANGELOG.md と機能コードが混在しても版上げ PR と誤認せず release-turn へ進む",
            |_, o| {
                o.open_prs[0].head_ref = "feat/feature-with-changelog".to_owned();
                o.open_prs[0].files = vec!["CHANGELOG.md".to_owned(), "src/main.rs".to_owned()];
            },
            "take release hc:host-a/t1 r1;release-turn r1 → ABC-1",
        ),
        (
            "major 上げは escalated",
            |_, o| {
                o.open_prs[0].title = "chore: release v2.0.0".to_owned();
                o.open_prs[0].head_ref = "chore/release-v2-0-0".to_owned();
            },
            "escalated r1 → ABC-1",
        ),
        (
            "初回 release は escalated",
            |_, o| o.tags.clear(),
            "escalated r1 → ABC-1",
        ),
        (
            "pre-release は escalated",
            |_, o| o.open_prs[0].title = "chore: release v1.3.0-rc.1".to_owned(),
            "escalated r1 → ABC-1",
        ),
        ("draft は待機", |_, o| o.open_prs[0].is_draft = true, ""),
        (
            "CI 失敗は escalated",
            |_, o| o.open_prs[0].checks = vec![check("test", CheckResult::Fail)],
            "escalated r1 → ABC-1",
        ),
    ];
    for &(name, edit, want) in open_cases {
        let mut cfg = c.clone();
        let mut o = obs.clone();
        o.open_prs = vec![make_open_bump()];
        edit(&mut cfg, &mut o);
        assert_eq!(run(20, &cfg, &s, &o).0.join(";"), want, "{name}");
    }

    // 3. merged 版上げ PR あり & 未タグ: 同 tree 省略 vs 異 tree 待機 vs skip_main_ci_on_same_tree=false
    let make_merged_bump = |mc_tree: char, p1_check: CheckResult| crate::observe::MergedPr {
        number: 30,
        url: "https://github.com/owner/demo-repo/pull/30".to_owned(),
        title: "chore: release v1.3.0".to_owned(),
        is_cross_repository: Some(false),
        base_ref: "main".to_owned(),
        head_ref: "chore/release-v1-3-0".to_owned(),
        head_oid: sha('e'),
        head_tree_oid: Some(sha('7')),
        author: None,
        labels: Vec::new(),
        merged_at: Some(at(-100)),
        files: vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()],
        files_truncated: false,
        head_checks: vec![check("test", CheckResult::Pass)],
        head_checks_truncated: false,
        merge_commit: Some(crate::observe::MergeCommitObs {
            oid: sha('0'),
            tree_oid: Some(sha(mc_tree)),
            parents: vec![crate::observe::ParentCommitObs {
                oid: sha('6'),
                tree_oid: Some(sha('6')),
                checks: vec![check("test", p1_check)],
                checks_truncated: false,
            }],
        }),
        timeline: crate::observe::MirrorTimeline::default(),
    };

    // 同 tree + PR CI 通過 + 第 1 親 CI 通過 → main CI が PENDING でも即 CreateTag
    let mut same_obs = obs.clone();
    same_obs.head_checks = vec![check("test", CheckResult::Pending)];
    same_obs.recent_merged = vec![make_merged_bump('7', CheckResult::Pass)];
    assert_eq!(run(20, &c, &s, &same_obs).0, ["create-tag v1.3.0 0"]);

    // skip_main_ci_on_same_tree = false なら main CI を待つ
    let mut no_skip = c.clone();
    no_skip.release.skip_main_ci_on_same_tree = false;
    assert!(run(20, &no_skip, &s, &same_obs).0.is_empty());

    // 異 tree なら main CI が PENDING の間は待機し、Pass になったら CreateTag
    let mut diff_obs = obs.clone();
    diff_obs.head_checks = vec![check("test", CheckResult::Pending)];
    diff_obs.recent_merged = vec![make_merged_bump('8', CheckResult::Pass)];
    let (acts, view) = run(20, &c, &s, &diff_obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert!(view.waiting_reason.unwrap().contains("main CI を待つ"));
    diff_obs.head_checks = vec![check("test", CheckResult::Pass)];
    assert_eq!(run(25, &c, &s, &diff_obs).0, ["create-tag v1.3.0 0"]);

    // 第 1 親の CI が未通過なら同 tree でも省略せず main CI を待つ
    let mut p1_pending = obs.clone();
    p1_pending.head_checks = vec![check("test", CheckResult::Pending)];
    p1_pending.recent_merged = vec![make_merged_bump('7', CheckResult::Pending)];
    assert!(run(20, &c, &s, &p1_pending).0.is_empty());

    // merged 版上げ PR が未タグの間、別の承認済み機能 PR の merge を止めてタグ作成を優先する
    let mut s_with_other = s.clone();
    s_with_other
        .intents
        .push(record("m2", 16, who(2), merge(13, 'b', DAY)));
    same_obs.prs.insert(13, open_pr(13, 'b'));
    assert_eq!(
        run(20, &c, &s_with_other, &same_obs).0,
        ["create-tag v1.3.0 0"]
    );
}

#[test]
fn release_workflow_delays_released_until_workflow_succeeds() {
    let mut c = release_cfg(ReleaseStrategy::Tag);
    c.release.release_workflow = Some("release.yml".to_owned());
    let s = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Now, DAY),
    )]);
    let mut obs = observation(vec![merged_pr(12, 'a', 'c', 10)]);
    obs.tags = vec![tag("v1.2.1", '0'), tag("v1.2.0", '9')];
    obs.contains.insert((sha('0'), sha('c')));
    // タグは出たが workflow run がまだ Pending → 二重タグ作成せず待機
    obs.workflow_runs.push(crate::observe::WorkflowRunObs {
        workflow: "release".to_owned(),
        head_branch: Some("v1.2.1".to_owned()),
        head_sha: Some(sha('0')),
        event: Some("push".to_owned()),
        result: CheckResult::Pending,
        created_at: Some(at(15)),
        url: None,
    });
    let (acts, view) = run(20, &c, &s, &obs);
    assert!(acts.is_empty(), "{acts:?}");
    assert!(view.waiting_reason.unwrap().contains("release.yml"));
    // workflow 成功で released
    obs.workflow_runs[0].result = CheckResult::Pass;
    assert_eq!(run(30, &c, &s, &obs).0, ["released r1 → ABC-1"]);
    // workflow 失敗で escalated
    obs.workflow_runs[0].result = CheckResult::Fail;
    assert_eq!(run(30, &c, &s, &obs).0, ["escalated r1 → ABC-1"]);
}

/// r1 の release の番を持つワーカー (t99) が、ログインを求めて止まっている。
fn worker_asks_login(st: &mut LocalState, expires: i64) {
    use crate::model::{WorkerCli, WorkerLeaseRecord};

    st.lease = Some(Lease {
        owner: "mq-worker:t99".to_owned(),
        purpose: LeasePurpose::Release,
        acquired_at: at(10),
        expires_at: at(expires),
        reason: "release 専用ワーカーが版上げ PR を作成中".to_owned(),
        intent_ids: vec!["r1".to_owned()],
        dispatch: None,
        worker: Some(WorkerLeaseRecord {
            name: "pjp-mq-rel-demo-0001".to_owned(),
            terminal: Some("t99".to_owned()),
            space: Some("sp99".to_owned()),
            initial_terminal: None,
            worktree: None,
            backend: Some("hc".to_owned()),
            machine: None,
            cli: Some(WorkerCli::Claude),
            account: None,
            signed_out: Vec::new(),
            spawned_at: at(10),
        }),
    });
    st.worker_stuck = Some(crate::store::WorkerStuck::SignedOut);
}

#[test]
fn strategy_bump_pr_release_worker_table() {
    use crate::model::{
        ReleaseWorkerConfig, WORKER_LEASE_PREFIX, WorkerCli, WorkerDaily, WorkerEffort,
        WorkerLeaseRecord, jst_date,
    };

    let make_cfg = |enabled: bool| {
        let mut c = release_cfg(ReleaseStrategy::BumpPr);
        c.release.bump_pr_patterns = vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()];
        c.release.worker = ReleaseWorkerConfig {
            enabled,
            daily_limit: 3,
            cli: Some(WorkerCli::Agy),
            model: Some("gemini-4-neon-high".to_owned()),
            effort: WorkerEffort::High,
            effort_explicit: true,
            machine: Some("box-a".to_owned()),
            ..ReleaseWorkerConfig::default()
        };
        c
    };
    let make_state = |max_level: Option<Level>| {
        state(vec![record(
            "r1",
            0,
            who(1),
            release_with_level(&[12], ReleaseMode::Now, max_level),
        )])
    };
    let make_obs = || {
        let mut obs = observation(vec![merged_pr(12, 'a', 'c', 10)]);
        obs.tags = vec![tag("v1.2.0", '9')];
        obs
    };

    type CaseEdit = fn(&mut MqConfig, &mut LocalState, &mut Observation, &mut i64);
    let cases: &[(&str, CaseEdit, &str)] = &[
        (
            "worker.enabled = false → 従来どおり release-turn",
            |cfg, _, _, _| cfg.release.worker.enabled = false,
            "take release hc:host-a/t1 r1;release-turn r1 → ABC-1",
        ),
        (
            "worker.enabled = true・枠内 → SpawnReleaseWorker",
            |_, _, _, _| {},
            "spawn-worker owner/demo-repo #12 minor v1.2.0",
        ),
        (
            "worker_daily.count >= daily_limit → 起動せず escalated",
            |_, st, _, _| {
                st.circuit.worker_daily = Some(WorkerDaily {
                    date: jst_date(at(20)),
                    count: 3,
                });
            },
            "escalated r1 → ABC-1",
        ),
        (
            "daily_limit = 0 → 起動せず escalated",
            |cfg, _, _, _| cfg.release.worker.daily_limit = 0,
            "escalated r1 → ABC-1",
        ),
        (
            "日付跨ぎで worker_daily リセット → 再起動許可",
            |_, st, _, secs| {
                st.circuit.worker_daily = Some(WorkerDaily {
                    date: jst_date(at(20)),
                    count: 3,
                });
                // 翌日 (+86400 秒) に進める (依頼の期限も延長)
                *secs = 86_420;
                st.intents[0].intent =
                    release_with_level(&[12], ReleaseMode::Now, Some(Level::Minor));
                if let Intent::Release { expires_at, .. } = &mut st.intents[0].intent {
                    *expires_at = at(2 * DAY);
                }
                st.intents[0].at = at(86_400);
            },
            "spawn-worker owner/demo-repo #12 minor v1.2.0",
        ),
        (
            "release_breaker オープン中 → 起動せず待機",
            |_, st, _, _| st.circuit.release_breaker.trip("前の失敗", at(5)),
            "",
        ),
        (
            "max_level = major → 起動せず escalated",
            |_, st, _, _| {
                st.intents[0].intent =
                    release_with_level(&[12], ReleaseMode::Now, Some(Level::Major));
            },
            "escalated r1 → ABC-1",
        ),
        (
            "PR に breaking change → 起動せず escalated",
            |_, _, obs, _| {
                obs.prs.get_mut(&12).unwrap().title = "feat!: breaking".to_owned();
            },
            "escalated r1 → ABC-1",
        ),
        (
            "初回 release (基準 tag 無し) → 起動せず escalated",
            |_, _, obs, _| obs.tags.clear(),
            "escalated r1 → ABC-1",
        ),
        (
            "既に生きている mq-worker が release lease を保持中 → 二重起動せず Wait",
            |_, st, _, _| {
                st.lease = Some(Lease {
                    owner: format!("{WORKER_LEASE_PREFIX}t99"),
                    purpose: LeasePurpose::Release,
                    acquired_at: at(10),
                    expires_at: at(3610),
                    reason: "release 専用ワーカーが版上げ PR を作成中".to_owned(),
                    intent_ids: vec!["r1".to_owned()],
                    dispatch: None,
                    worker: Some(WorkerLeaseRecord {
                        name: "pjp-mq-rel-demo-0001".to_owned(),
                        terminal: Some("t99".to_owned()),
                        space: Some("sp99".to_owned()),
                        initial_terminal: None,
                        worktree: None,
                        backend: Some("hc".to_owned()),
                        machine: None,
                        cli: None,
                        account: None,
                        signed_out: Vec::new(),
                        spawned_at: at(10),
                    }),
                });
            },
            "",
        ),
        (
            "期限切れの mq-worker lease → DropLease して枠内なら再起動",
            |_, st, _, secs| {
                st.lease = Some(Lease {
                    owner: format!("{WORKER_LEASE_PREFIX}t99"),
                    purpose: LeasePurpose::Release,
                    acquired_at: at(10),
                    expires_at: at(100),
                    reason: "release 専用ワーカーが版上げ PR を作成中".to_owned(),
                    intent_ids: vec!["r1".to_owned()],
                    dispatch: None,
                    worker: Some(WorkerLeaseRecord {
                        name: "pjp-mq-rel-demo-0001".to_owned(),
                        terminal: Some("t99".to_owned()),
                        space: None,
                        initial_terminal: None,
                        worktree: None,
                        backend: Some("hc".to_owned()),
                        machine: None,
                        cli: None,
                        account: None,
                        signed_out: Vec::new(),
                        spawned_at: at(10),
                    }),
                });
                *secs = 200;
            },
            "drop-lease 期限が切れた;spawn-worker owner/demo-repo #12 minor v1.2.0",
        ),
        (
            "生きた mq-worker がログイン切れ → 札を持ったまま、残りの CLI で起こし直す",
            |_, st, _, _| worker_asks_login(st, 3610),
            "replace-worker owner/demo-repo #12 minor v1.2.0",
        ),
        (
            "ログイン切れの間に設定でワーカーを止めた → 片付けるだけ (次の回が今の設定で決め直す)",
            |cfg, st, _, _| {
                worker_asks_login(st, 3610);
                cfg.release.worker.enabled = false;
            },
            "retire-worker",
        ),
        (
            "ログイン切れの間に daily_limit を 0 (起動しない) にした → 片付けるだけ",
            |cfg, st, _, _| {
                worker_asks_login(st, 3610);
                cfg.release.worker.daily_limit = 0;
            },
            "retire-worker",
        ),
        (
            "版上げ PR を作る前にワーカーが終わっていた → 札を外して返し、起こし直さない",
            |_, st, _, _| {
                worker_asks_login(st, 3610);
                st.worker_stuck = Some(crate::store::WorkerStuck::Ended("終了コード 1".to_owned()));
            },
            "drop-lease release 専用ワーカーが終わっていた;escalated r1 → ABC-1",
        ),
        (
            "ワーカーが pjp.asking で停止中 → 札を外して escalated で返し、起こし直さない",
            |_, st, _, _| {
                worker_asks_login(st, 3610);
                st.worker_stuck = Some(crate::store::WorkerStuck::Asking(
                    "major か minor かの判断が必要".to_owned(),
                ));
            },
            "drop-lease release 専用ワーカーが判断待ち (pjp.asking) で停止している;escalated r1 → ABC-1",
        ),
        (
            "pjp.asking で停止中なら、lease 期限切れ後でも再起動せず escalated で返す",
            |_, st, _, secs| {
                worker_asks_login(st, 100);
                st.worker_stuck = Some(crate::store::WorkerStuck::Asking(
                    "major か minor かの判断が必要".to_owned(),
                ));
                *secs = 200;
            },
            "drop-lease release 専用ワーカーが判断待ち (pjp.asking) で停止している;escalated r1 → ABC-1",
        ),
        (
            "pjp.asking が付いていても、版上げ PR が開いていれば今までどおり引き継ぐ",
            |_, st, obs, _| {
                worker_asks_login(st, 3610);
                st.worker_stuck =
                    Some(crate::store::WorkerStuck::Asking("念のため確認".to_owned()));
                let mut bp = other_pr(30, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
                bp.title = "chore: release v1.3.0".to_owned();
                obs.open_prs = vec![bp];
            },
            "drop-lease release 専用ワーカーが版上げ PR を作成した;release-merge bump-pr #30 e squash",
        ),
        (
            "終わっていても、版上げ PR が開いていれば今までどおり引き継ぐ",
            |_, st, obs, _| {
                worker_asks_login(st, 3610);
                st.worker_stuck = Some(crate::store::WorkerStuck::Ended("終了コード 0".to_owned()));
                let mut bp = other_pr(30, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
                bp.title = "chore: release v1.3.0".to_owned();
                obs.open_prs = vec![bp];
            },
            "drop-lease release 専用ワーカーが版上げ PR を作成した;release-merge bump-pr #30 e squash",
        ),
        (
            "ログイン切れの間に条件を満たさなくなった → 片付けるだけ",
            |_, st, obs, _| {
                worker_asks_login(st, 3610);
                obs.tags.clear();
            },
            "retire-worker",
        ),
        (
            "ログイン切れでも、期限が切れていれば今までどおり",
            |_, st, _, secs| {
                worker_asks_login(st, 100);
                *secs = 200;
            },
            "drop-lease 期限が切れた;spawn-worker owner/demo-repo #12 minor v1.2.0",
        ),
        (
            "ログイン切れでも、版上げ PR が開いていれば今までどおり引き継ぐ",
            |_, st, obs, _| {
                worker_asks_login(st, 3610);
                let mut bp = other_pr(30, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
                bp.title = "chore: release v1.3.0".to_owned();
                obs.open_prs = vec![bp];
            },
            "drop-lease release 専用ワーカーが版上げ PR を作成した;release-merge bump-pr #30 e squash",
        ),
        (
            "open な版上げ PR が既に存在 → SpawnReleaseWorker を出さず Stack 1/4 後半機械化へ",
            |_, _, obs, _| {
                let mut bp = other_pr(30, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
                bp.title = "chore: release v1.3.0".to_owned();
                obs.open_prs = vec![bp];
            },
            "release-merge bump-pr #30 e squash",
        ),
        (
            "mq-worker 保持中に版上げ PR が開いたら lease 解除して自動 merge へ引き継ぐ",
            |_, st, obs, _| {
                st.lease = Some(Lease {
                    owner: format!("{WORKER_LEASE_PREFIX}t99"),
                    purpose: LeasePurpose::Release,
                    acquired_at: at(10),
                    expires_at: at(3610),
                    reason: "release 専用ワーカーが版上げ PR を作成中".to_owned(),
                    intent_ids: vec!["r1".to_owned()],
                    dispatch: None,
                    worker: Some(WorkerLeaseRecord {
                        name: "pjp-mq-rel-demo-0001".to_owned(),
                        terminal: Some("t99".to_owned()),
                        space: Some("sp99".to_owned()),
                        initial_terminal: None,
                        worktree: None,
                        backend: Some("hc".to_owned()),
                        machine: None,
                        cli: None,
                        account: None,
                        signed_out: Vec::new(),
                        spawned_at: at(10),
                    }),
                });
                let mut bp = other_pr(30, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
                bp.title = "chore: release v1.3.0".to_owned();
                obs.open_prs = vec![bp];
            },
            "drop-lease release 専用ワーカーが版上げ PR を作成した;release-merge bump-pr #30 e squash",
        ),
    ];

    for &(name, edit, want) in cases {
        let mut cfg = make_cfg(true);
        let mut st = make_state(Some(Level::Minor));
        let mut obs = make_obs();
        let mut secs = 20;
        edit(&mut cfg, &mut st, &mut obs, &mut secs);
        let (acts, _) = run(secs, &cfg, &st, &obs);
        assert_eq!(acts.join(";"), want, "{name}");
    }

    // 上限到達時の escalated メッセージに pjp mq resume 案内が入り、daily_limit = 0 では設定変更案内が出る
    let mut cfg = make_cfg(true);
    let mut st = make_state(Some(Level::Minor));
    st.circuit.worker_daily = Some(WorkerDaily {
        date: jst_date(at(20)),
        count: 3,
    });
    let obs = make_obs();
    let d_reached = decide(at(20), &cfg, &st, &obs);
    assert_eq!(
        d_reached.view.worker_daily,
        Some(crate::model::WorkerDailyView {
            date: jst_date(at(20)),
            count: 3,
            limit: Some(3),
        })
    );
    let reached_summary = d_reached
        .actions
        .iter()
        .find_map(|a| match a {
            Action::EmitEvent(e) => Some(e.summary.as_str()),
            _ => None,
        })
        .unwrap();
    assert!(
        reached_summary.contains("起動上限 (3/3)")
            && reached_summary.contains("解除して再開するなら pjp mq resume owner/demo-repo"),
        "{reached_summary}"
    );

    cfg.release.worker.daily_limit = 0;
    let st_zero = make_state(Some(Level::Minor));
    let d_zero = decide(at(20), &cfg, &st_zero, &obs);
    let zero_summary = d_zero
        .actions
        .iter()
        .find_map(|a| match a {
            Action::EmitEvent(e) => Some(e.summary.as_str()),
            _ => None,
        })
        .unwrap();
    assert!(
        zero_summary.contains("起動上限 (0/0)")
            && zero_summary.contains("daily_limit = 0")
            && !zero_summary.contains("pjp mq resume"),
        "{zero_summary}"
    );

    // worker.enabled = false かつ当日起動 0 件のときは view.worker_daily を出力しない
    let d_disabled = decide(at(20), &make_cfg(false), &st_zero, &obs);
    assert_eq!(d_disabled.view.worker_daily, None);
}

// ---- Step 3b: PR label 承認ミラーリング ----

#[test]
fn mirror_merges_and_trains_with_local_intents_without_duplication() {
    use crate::observe::{LabeledEventObs, MergeCommitObs, MergedPr, MirrorTimeline};

    let mut cfg = release_cfg(ReleaseStrategy::Tag);
    cfg.mirror.enabled = true;

    let label_tl = |labels: &[&str], actor: &str, labeled_at: i64| MirrorTimeline {
        labeled_events: labels
            .iter()
            .map(|l| LabeledEventObs {
                label: (*l).to_owned(),
                actor: Some(actor.to_owned()),
                actor_is_user: true,
                created_at: at(labeled_at),
            })
            .collect(),
        latest_force_push_at: None,
        latest_commit_pushed_at: Some(at(labeled_at - 30)),
        latest_commit_committed_at: Some(at(labeled_at - 60)),
    };

    // ケース 1: ローカルには PR #10 だけがあり、別マシン承認の PR #11 に検証済み merge + release-train が付いている
    let s1 = state(vec![
        record("a1", 0, who(1), merge(10, 'a', DAY)),
        record("a2", 0, who(1), release(&[10], ReleaseMode::Train, DAY)),
    ]);
    let mut pr11 = other_pr(11, "feat/11", &["src/b.rs"]);
    pr11.title = "feat: pr 11".to_owned();
    pr11.head_oid = sha('b');
    pr11.labels = vec!["pjp-mq:merge".to_owned(), "pjp-mq:release-train".to_owned()];
    pr11.timeline = label_tl(&["pjp-mq:merge", "pjp-mq:release-train"], "alice", 5);

    let mut obs1 = observation(vec![open_pr(10, 'a')]);
    obs1.viewer_login = Some("alice".to_owned());
    obs1.tags = vec![tag("v1.2.0", '9')];
    obs1.open_prs = vec![pr11.clone()];

    // 1 手目: ローカル先頭の #10 を merge し、#10 に release-train ラベルを付与 (#10 は今 merge するので merge ラベルは不要)
    let (acts, view) = run(10, &cfg, &s1, &obs1);
    assert_eq!(
        acts,
        ["merge #10 a squash", "add-label #10 pjp-mq:release-train"]
    );
    assert_eq!(
        view.pending_merges.iter().map(|m| m.pr).collect::<Vec<_>>(),
        [10, 11]
    );

    // 2 手目: #10 が MERGED になり、#11 がまだ OPEN → まとめ release は #11 を待ち、#11 を直列 merge する
    let mut s2 = s1.clone();
    s2.events
        .push(event(EventKind::Merged, 10, &["a1"], &[who(1)]));
    let mut pr10_merged = merged_pr(10, 'a', 'c', 10);
    pr10_merged.labels = vec!["pjp-mq:release-train".to_owned()];
    let mut obs2 = observation(vec![pr10_merged.clone()]);
    obs2.viewer_login = Some("alice".to_owned());
    obs2.tags = vec![tag("v1.2.0", '9')];
    obs2.open_prs = vec![pr11.clone()];
    let (acts, _) = run(20, &cfg, &s2, &obs2);
    assert_eq!(acts, ["merge #11 b squash"]);

    // 3 手目: #10 と #11 の両方が MERGED → debounce (60 秒) 後に 1 回のまとめ release (v1.3.0: #11 が feat なので minor) へ合流
    let mut obs3 = observation(vec![pr10_merged.clone()]);
    obs3.viewer_login = Some("alice".to_owned());
    obs3.tags = vec![tag("v1.2.0", '9')];
    obs3.default_branch_contains.insert(sha('d'));
    obs3.recent_merged = vec![MergedPr {
        number: 11,
        url: "https://github.com/owner/demo-repo/pull/11".to_owned(),
        title: "feat: pr 11".to_owned(),
        is_cross_repository: Some(false),
        base_ref: "main".to_owned(),
        head_ref: "feat/11".to_owned(),
        head_oid: sha('b'),
        head_tree_oid: Some(sha('b')),
        author: Some("alice".to_owned()),
        labels: vec!["pjp-mq:merge".to_owned(), "pjp-mq:release-train".to_owned()],
        merged_at: Some(at(20)),
        files: vec!["src/b.rs".to_owned()],
        files_truncated: false,
        head_checks: vec![check("test", CheckResult::Pass)],
        head_checks_truncated: false,
        merge_commit: Some(MergeCommitObs {
            oid: sha('d'),
            tree_oid: Some(sha('b')),
            parents: Vec::new(),
        }),
        timeline: label_tl(&["pjp-mq:merge", "pjp-mq:release-train"], "alice", 5),
    }];
    // debounce 経過前は待つ (同時に MERGED 済みの #11 から不要な pjp-mq:merge を削除)
    let (acts, _) = run(50, &cfg, &s2, &obs3);
    assert_eq!(acts, ["remove-label #11 pjp-mq:merge"]);
    // debounce 経過後 (20 + 60 = 80 秒) → #10 + #11 を 1 回の CreateTag v1.3.0 で出す
    obs3.recent_merged[0].labels.retain(|l| l != "pjp-mq:merge");
    let d3 = decide(at(80), &cfg, &s2, &obs3);
    assert_eq!(
        d3.actions.iter().map(brief).collect::<Vec<_>>(),
        ["create-tag v1.3.0 0"]
    );
    match &d3.actions[0] {
        Action::CreateTag { intent_ids, .. } => {
            assert_eq!(intent_ids, &["a2", "mirror:release:train:11"]);
        }
        other => panic!("想定外: {other:?}"),
    }

    // ケース 2: ローカル依頼と重複する PR #10 に検証済みラベルも付いている場合 → ローカル優先・二重実行しない
    let mut pr10_dup = open_pr(10, 'a');
    pr10_dup.labels = vec!["pjp-mq:merge".to_owned(), "pjp-mq:release-train".to_owned()];
    pr10_dup.timeline = label_tl(&["pjp-mq:merge", "pjp-mq:release-train"], "alice", 5);
    let mut s_dup = state(vec![
        record(
            "a1",
            0,
            who(1),
            Intent::Merge {
                pr: 10,
                head: sha('a'),
                method: Some(MergeMethod::Rebase),
                expires_at: at(DAY),
            },
        ),
        record("a2", 0, who(1), release(&[10], ReleaseMode::Now, DAY)),
    ]);
    s_dup.intents.shrink_to_fit();
    let mut obs_dup = observation(vec![pr10_dup]);
    obs_dup.viewer_login = Some("alice".to_owned());
    let (acts, view) = run(10, &cfg, &s_dup, &obs_dup);
    assert_eq!(
        acts,
        ["merge #10 a rebase", "add-label #10 pjp-mq:release-now"],
        "ローカル指定 method・mode (now) を優先し二重作成しない"
    );
    assert_eq!(view.pending_merges.len(), 1, "重複しない");
    assert_eq!(view.pending_releases.len(), 1, "重複しない");
    assert_eq!(view.pending_releases[0].mode, ReleaseMode::Now);

    // ケース 2b: CLOSED PR に残っている <prefix>* ラベルは自動削除される
    let mut pr_closed = open_pr(14, 'a');
    pr_closed.state = PrState::Closed;
    pr_closed.labels = vec![
        "pjp-mq:merge".to_owned(),
        "pjp-mq:release-train".to_owned(),
        "other".to_owned(),
    ];
    let mut obs_closed = observation(vec![pr_closed]);
    obs_closed.viewer_login = Some("alice".to_owned());
    let empty_st = state(Vec::new());
    let (acts, _) = run(10, &cfg, &empty_st, &obs_closed);
    assert_eq!(
        acts,
        [
            "remove-label #14 pjp-mq:merge",
            "remove-label #14 pjp-mq:release-train",
        ]
    );

    // ケース 3: mirror.enabled = false なら許可ユーザーの新鮮なラベルが付いていても完全無視
    let mut cfg_off = cfg.clone();
    cfg_off.mirror.enabled = false;
    let empty = state(Vec::new());
    let mut obs_only11 = observation(Vec::new());
    obs_only11.viewer_login = Some("alice".to_owned());
    obs_only11.open_prs = vec![pr11.clone()];
    let d_off = decide(at(10), &cfg_off, &empty, &obs_only11);
    assert!(d_off.actions.is_empty());
    assert!(d_off.view.pending_merges.is_empty());
    assert!(!d_off.mirror_has_work);

    // ケース 4: 第三者ラベル / push 後の古いラベルは承認無視 + 警告 (push 後は不要ラベル削除も)
    let mut pr_evil = other_pr(12, "feat/12", &["src/c.rs"]);
    pr_evil.head_oid = sha('e');
    pr_evil.labels = vec!["pjp-mq:merge".to_owned()];
    pr_evil.timeline = label_tl(&["pjp-mq:merge"], "mallory", 5);
    let mut pr_stale = other_pr(13, "feat/13", &["src/d.rs"]);
    pr_stale.head_oid = sha('f');
    pr_stale.labels = vec!["pjp-mq:merge".to_owned()];
    pr_stale.timeline = MirrorTimeline {
        latest_commit_pushed_at: Some(at(8)),
        ..label_tl(&["pjp-mq:merge"], "alice", 5)
    };
    let mut obs_bad = observation(Vec::new());
    obs_bad.viewer_login = Some("alice".to_owned());
    obs_bad.open_prs = vec![pr_evil, pr_stale];
    let (acts, view) = run(10, &cfg, &empty, &obs_bad);
    assert!(view.pending_merges.is_empty(), "どちらも承認しない");
    assert_eq!(
        acts,
        [
            "warn-mirror #12 pjp-mq:merge unauthorized_actor",
            "warn-mirror #13 pjp-mq:merge commit_pushed_after_label",
            "remove-label #13 pjp-mq:merge",
        ]
    );
}

#[test]
fn zerotrust_cross_repo_and_allowed_pr_authors() {
    use crate::observe::{MergeCommitObs, MergedPr, MirrorTimeline, ParentCommitObs};

    // 1. 外部 fork の版上げ PR (is_cross_repository = true / None) は gate_bump_pr DoS も自動 merge も起こさない
    let mut bump_cfg = release_cfg(ReleaseStrategy::BumpPr);
    bump_cfg.release.bump_pr_patterns = vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()];
    for bad_cross in [Some(true), None] {
        let mut fork_bump = other_pr(99, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
        fork_bump.title = "chore: release v1.3.0".to_owned();
        fork_bump.is_cross_repository = bad_cross;

        // 通常 PR の merge をブロックしない (DoS 防止)
        let s_merge = state(vec![record("m1", 0, who(1), merge(12, 'a', DAY))]);
        let mut obs_m = observation(vec![open_pr(12, 'a')]);
        obs_m.open_prs = vec![fork_bump.clone()];
        assert_eq!(
            run(20, &bump_cfg, &s_merge, &obs_m).0,
            ["merge #12 a squash"],
            "is_cross_repository={bad_cross:?} の偽版上げ PR は通常 merge を止めない"
        );

        // release 承認時も外部 fork の版上げ PR を自動 merge せず、通常の release-turn へ進む
        let s_rel = state(vec![record(
            "r1",
            0,
            who(1),
            release_with_level(&[12], ReleaseMode::Now, Some(Level::Minor)),
        )]);
        let mut obs_r = observation(vec![merged_pr(12, 'a', 'c', 10)]);
        obs_r.tags = vec![tag("v1.2.0", '9')];
        obs_r.open_prs = vec![fork_bump];
        assert_eq!(
            run(20, &bump_cfg, &s_rel, &obs_r).0,
            ["take release hc:host-a/t1 r1", "release-turn r1 → ABC-1"],
            "is_cross_repository={bad_cross:?} の偽版上げ PR を自動 merge しない"
        );

        // merged な外部 fork 版上げ PR に反応してタグ打刻しない
        let mut obs_rm = observation(vec![merged_pr(12, 'a', 'c', 10)]);
        obs_rm.tags = vec![tag("v1.2.0", '9')];
        obs_rm.recent_merged = vec![MergedPr {
            number: 99,
            url: "https://github.com/owner/demo-repo/pull/99".to_owned(),
            title: "chore: release v1.3.0".to_owned(),
            is_cross_repository: bad_cross,
            base_ref: "main".to_owned(),
            head_ref: "chore/release-v1-3-0".to_owned(),
            head_oid: sha('e'),
            head_tree_oid: Some(sha('7')),
            author: Some("example-user".to_owned()),
            labels: Vec::new(),
            merged_at: Some(at(15)),
            files: vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()],
            files_truncated: false,
            head_checks: vec![check("test", CheckResult::Pass)],
            head_checks_truncated: false,
            merge_commit: Some(MergeCommitObs {
                oid: sha('0'),
                tree_oid: Some(sha('7')),
                parents: vec![ParentCommitObs {
                    oid: sha('6'),
                    tree_oid: Some(sha('6')),
                    checks: vec![check("test", CheckResult::Pass)],
                    checks_truncated: false,
                }],
            }),
            timeline: MirrorTimeline::default(),
        }];
        assert_eq!(
            run(20, &bump_cfg, &s_rel, &obs_rm).0,
            ["take release hc:host-a/t1 r1", "release-turn r1 → ABC-1"],
            "is_cross_repository={bad_cross:?} の merged 版上げ PR でタグを打たない"
        );
    }

    // 2. [release].allowed_pr_authors: 許可外/None author の版上げ PR は無視し、許可 author のみ自動 merge・タグ打刻する
    bump_cfg.release.allowed_pr_authors = Some(vec!["example-user".to_owned()]);
    let s_rel = state(vec![record(
        "r1",
        0,
        who(1),
        release_with_level(&[12], ReleaseMode::Now, Some(Level::Minor)),
    )]);
    let mut obs_rel = observation(vec![merged_pr(12, 'a', 'c', 10)]);
    obs_rel.tags = vec![tag("v1.2.0", '9')];
    let mut untrusted_bump = other_pr(30, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
    untrusted_bump.title = "chore: release v1.3.0".to_owned();
    untrusted_bump.author = Some("outsider".to_owned());
    obs_rel.open_prs = vec![untrusted_bump.clone()];
    assert_eq!(
        run(20, &bump_cfg, &s_rel, &obs_rel).0,
        ["take release hc:host-a/t1 r1", "release-turn r1 → ABC-1"]
    );
    obs_rel.open_prs[0].author = Some("Example-User".to_owned());
    assert_eq!(
        run(20, &bump_cfg, &s_rel, &obs_rel).0,
        ["release-merge bump-pr #30 e squash"]
    );

    // 3. [merge].allowed_pr_authors: mechanical で許可外/None author は Escalated で止め、後続の許可 PR はそのまま merge する
    let mut m_cfg = mechanical();
    m_cfg.merge.allowed_pr_authors = Some(vec!["example-user".to_owned()]);
    let s_m = state(vec![
        record("m1", 0, who(1), merge(12, 'a', DAY)),
        record("m2", 1, who(2), merge(13, 'b', DAY)),
        record("m3", 2, who(3), merge(14, 'c', DAY)),
    ]);
    let mut p12 = open_pr(12, 'a');
    p12.author = Some("outsider".to_owned());
    let mut p13 = open_pr(13, 'b');
    p13.author = None;
    let mut p14 = open_pr(14, 'c');
    p14.author = Some("Example-User".to_owned());
    let obs_m = observation(vec![p12.clone(), p13, p14]);
    let d = decide(at(10), &m_cfg, &s_m, &obs_m);
    let acts: Vec<String> = d.actions.iter().map(brief).collect();
    assert_eq!(
        acts,
        [
            "escalated m1 → ABC-1",
            "escalated m2 → ABC-2",
            "merge #14 c squash",
        ]
    );
    let Action::EmitEvent(e1) = &d.actions[0] else {
        panic!("{:?}", d.actions)
    };
    assert!(
        e1.summary.contains("outsider") && e1.summary.contains("merge.allowed_pr_authors"),
        "{e1:?}"
    );
    let Action::EmitEvent(e2) = &d.actions[1] else {
        panic!("{:?}", d.actions)
    };
    assert!(e2.summary.contains("作成者を確認できない"), "{e2:?}");

    // Some([]) (全員拒否) は許可 author がいても機械 merge しない
    m_cfg.merge.allowed_pr_authors = Some(Vec::new());
    let s_one = state(vec![record("m3", 0, who(3), merge(14, 'c', DAY))]);
    assert_eq!(run(10, &m_cfg, &s_one, &obs_m).0, ["escalated m3 → ABC-3"]);

    // shadow モードでは許可外 author に対して LogShadowMerge を出さず MergeTurn (先に手で確かめる) にする
    let mut sh_cfg = MqConfig::default();
    sh_cfg.merge.mode = MergeMode::Shadow;
    sh_cfg.merge.allowed_pr_authors = Some(vec!["example-user".to_owned()]);
    let s_sh = state(vec![record("m1", 0, who(1), merge(12, 'a', DAY))]);
    let d_sh = decide(at(10), &sh_cfg, &s_sh, &observation(vec![p12]));
    let sh_acts: Vec<String> = d_sh.actions.iter().map(brief).collect();
    assert_eq!(
        sh_acts,
        ["take merge hc:host-a/t1 m1", "merge-turn m1 → ABC-1"]
    );
    let Action::EmitEvent(e_sh) = &d_sh.actions[1] else {
        panic!("{:?}", d_sh.actions)
    };
    assert!(
        e_sh.detail
            .as_deref()
            .unwrap()
            .contains("merge.allowed_pr_authors"),
        "{e_sh:?}"
    );
}

#[test]
fn view_captures_lease_activity_and_pr_details() {
    use crate::model::WorkerLeaseRecord;
    use crate::observe::{MergeCommitObs, MergedPr, WorkflowRunObs};

    // 1. release 札 + 開いている版上げ PR (CI pass 2 / pending 1 + 制御文字入りタイトル) + 待機中 merge/release
    let mut s = state(vec![
        record("m1", 0, who(1), merge(12, 'a', DAY)),
        record("r1", 1, who(1), release(&[12], ReleaseMode::Train, DAY)),
    ]);
    s.lease = Some(lease(LeasePurpose::Release, 3600, &["r1"]));
    let mut pr12 = open_pr(12, 'a');
    pr12.title = "feat: improve\nstatus\x1b[31m".to_owned();
    pr12.checks = vec![
        check("lint", CheckResult::Pass),
        check("unit", CheckResult::Pending),
    ];
    let mut bump = other_pr(30, "chore/release-v1-3-0", &["VERSION", "CHANGELOG.md"]);
    bump.title = "chore(release): v1.3.0\tへ版上げ".to_owned();
    bump.url = "https://github.com/owner/demo-repo/pull/30".to_owned();
    bump.checks = vec![
        check("lint", CheckResult::Pass),
        check("build", CheckResult::Pass),
        CheckObs {
            workflow: Some("nix".to_owned()),
            name: "pjp-tools-test".to_owned(),
            result: CheckResult::Pending,
            started_at: Some(at(7)),
            finished_at: None,
        },
    ];
    let mut obs = observation(vec![pr12]);
    obs.open_prs = vec![bump];
    let d = decide(at(20), &MqConfig::default(), &s, &obs);
    let act = d.view.lease_activity.as_ref().expect("lease_activity");
    assert_eq!(act.kind, "bump_pr");
    assert_eq!(act.pr, Some(30));
    assert_eq!(
        act.title.as_deref(),
        Some("chore(release): v1.3.0 へ版上げ")
    );
    assert_eq!(
        act.url.as_deref(),
        Some("https://github.com/owner/demo-repo/pull/30")
    );
    let b_checks = act.checks.as_ref().expect("bump checks");
    assert_eq!((b_checks.pass, b_checks.pending, b_checks.fail), (2, 1, 0));
    assert_eq!(b_checks.pending_names, ["nix / pjp-tools-test"]);
    assert!(d.view.release_activity.is_none());

    // MergeView / ReleaseView にもタイトル・URL・CI サマリが入る
    let mv = &d.view.pending_merges[0];
    assert_eq!(mv.title.as_deref(), Some("feat: improve status [31m"));
    assert_eq!(
        mv.url.as_deref(),
        Some("https://github.com/owner/demo-repo/pull/12")
    );
    let m_checks = mv.checks.as_ref().expect("merge checks");
    assert_eq!((m_checks.pass, m_checks.pending, m_checks.fail), (1, 1, 0));
    assert_eq!(m_checks.pending_names, ["ci / unit"]);
    let rv = &d.view.pending_releases[0];
    assert_eq!(rv.require_prs.len(), 1);
    assert_eq!(rv.require_prs[0].number, 12);
    assert_eq!(
        rv.require_prs[0].url.as_deref(),
        Some("https://github.com/owner/demo-repo/pull/12")
    );
    let json_view = d.view.to_json();
    assert_eq!(json_view["lease_activity"]["kind"], "bump_pr");
    assert_eq!(json_view["pending_merges"][0]["checks"]["pending"], 1);
    assert_eq!(
        json_view["pending_releases"][0]["require_prs"][0]["number"],
        12
    );

    // 2. release 札 + 直近 merge 済み・未タグ版上げ PR + main head CI 実行中
    let mut obs_merged = observation(vec![merged_pr(12, 'a', 'c', 10)]);
    obs_merged.head_oid = sha('m');
    obs_merged.head_checks = vec![
        check("build", CheckResult::Pass),
        check("e2e", CheckResult::Pending),
    ];
    obs_merged.recent_merged = vec![MergedPr {
        number: 31,
        url: "https://github.com/owner/demo-repo/pull/31".to_owned(),
        title: "chore(release): v1.3.0".to_owned(),
        is_cross_repository: Some(false),
        base_ref: "main".to_owned(),
        head_ref: "chore/release-v1-3-0".to_owned(),
        head_oid: sha('e'),
        head_tree_oid: None,
        author: Some("example-user".to_owned()),
        labels: Vec::new(),
        merged_at: Some(at(12)),
        files: vec!["VERSION".to_owned()],
        files_truncated: false,
        head_checks: Vec::new(),
        head_checks_truncated: false,
        merge_commit: Some(MergeCommitObs {
            oid: sha('m'),
            tree_oid: None,
            parents: Vec::new(),
        }),
        timeline: Default::default(),
    }];
    let mut s_m = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Now, DAY),
    )]);
    s_m.lease = Some(lease(LeasePurpose::Release, 3600, &["r1"]));
    let d_m = decide(at(20), &MqConfig::default(), &s_m, &obs_merged);
    let act_m = d_m.view.lease_activity.as_ref().expect("merged_bump_pr");
    assert_eq!(act_m.kind, "merged_bump_pr");
    assert_eq!(act_m.pr, Some(31));
    assert_eq!(
        act_m.url.as_deref(),
        Some("https://github.com/owner/demo-repo/pull/31")
    );
    let head_c = act_m.checks.as_ref().expect("main head checks");
    assert_eq!((head_c.pass, head_c.pending, head_c.fail), (1, 1, 0));

    // 3. workflow-dispatch 札 + workflow_runs に実行中 run (URL 付き)
    let mut s_wf = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Now, DAY),
    )]);
    s_wf.lease = Some(Lease {
        owner: "pjp-mq:workflow-dispatch".to_owned(),
        purpose: LeasePurpose::Release,
        acquired_at: at(15),
        expires_at: at(3615),
        reason: "workflow release.yml".to_owned(),
        intent_ids: vec!["r1".to_owned()],
        dispatch: Some(DispatchRecord {
            workflow: "release.yml".to_owned(),
            git_ref: "main".to_owned(),
            head_oid: sha('f'),
            dispatched_at: at(15),
        }),
        worker: None,
    });
    let mut obs_wf = observation(vec![merged_pr(12, 'a', 'c', 10)]);
    obs_wf.workflow_runs = vec![WorkflowRunObs {
        workflow: "Release".to_owned(),
        head_branch: Some("main".to_owned()),
        head_sha: Some(sha('f')),
        event: Some("workflow_dispatch".to_owned()),
        result: CheckResult::Pending,
        created_at: Some(at(16)),
        url: Some("https://github.com/owner/demo-repo/actions/runs/999".to_owned()),
    }];
    let d_wf = decide(at(20), &MqConfig::default(), &s_wf, &obs_wf);
    let act_wf = d_wf.view.lease_activity.as_ref().expect("workflow");
    assert_eq!(act_wf.kind, "workflow");
    assert_eq!(act_wf.workflow.as_deref(), Some("release.yml"));
    assert_eq!(act_wf.workflow_status.as_deref(), Some("pending"));
    assert_eq!(
        act_wf.url.as_deref(),
        Some("https://github.com/owner/demo-repo/actions/runs/999")
    );
    assert_eq!(act_wf.require_prs.len(), 1);

    // 4. タグ作成済み・release_workflow 待ち (release 札あり)
    let mut wf_cfg = MqConfig::default();
    wf_cfg.release.release_workflow = Some("release.yml".to_owned());
    let mut obs_tag = observation(vec![merged_pr(12, 'a', 'c', 10)]);
    obs_tag.tags = vec![tag("v1.3.0", 'c')];
    obs_tag.workflow_runs = vec![WorkflowRunObs {
        workflow: "release".to_owned(),
        head_branch: Some("v1.3.0".to_owned()),
        head_sha: Some(sha('c')),
        event: Some("push".to_owned()),
        result: CheckResult::Pending,
        created_at: Some(at(18)),
        url: Some("https://github.com/owner/demo-repo/actions/runs/1001".to_owned()),
    }];
    let d_tag = decide(at(20), &wf_cfg, &s_m, &obs_tag);
    let act_tag = d_tag.view.lease_activity.as_ref().expect("tagged workflow");
    assert_eq!(act_tag.kind, "workflow");
    assert_eq!(act_tag.tag.as_deref(), Some("v1.3.0"));
    assert_eq!(
        act_tag.url.as_deref(),
        Some("https://github.com/owner/demo-repo/actions/runs/1001")
    );

    // 5. mq-worker 札で版上げ PR まだ無し → creating_bump_pr + require_prs
    let mut s_wk = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Now, DAY),
    )]);
    s_wk.lease = Some(Lease {
        owner: "mq-worker:host-a/t99".to_owned(),
        purpose: LeasePurpose::Release,
        acquired_at: at(15),
        expires_at: at(3615),
        reason: "worker".to_owned(),
        intent_ids: vec!["r1".to_owned()],
        dispatch: None,
        worker: Some(WorkerLeaseRecord {
            name: "pjp-mq-rel-demo-0001".to_owned(),
            terminal: Some("host-a/t99".to_owned()),
            space: None,
            initial_terminal: None,
            worktree: None,
            backend: Some("hc".to_owned()),
            machine: None,
            cli: None,
            account: None,
            signed_out: Vec::new(),
            spawned_at: at(15),
        }),
    });
    let obs_empty = observation(vec![merged_pr(12, 'a', 'c', 10)]);
    let d_wk = decide(at(20), &MqConfig::default(), &s_wk, &obs_empty);
    let act_wk = d_wk.view.lease_activity.as_ref().expect("creating_bump_pr");
    assert_eq!(act_wk.kind, "creating_bump_pr");
    assert!(act_wk.summary.contains("版上げ PR を作成中"), "{act_wk:?}");
    assert_eq!(act_wk.require_prs.len(), 1);
    assert_eq!(act_wk.require_prs[0].number, 12);

    // 6. merge 札 (新規 AcquireMergeLease) → lease_activity に merge_pr が入る
    let s_mg = state(vec![record("m1", 0, who(1), merge(12, 'a', DAY))]);
    let obs_mg = observation(vec![open_pr(12, 'a')]);
    let d_mg = decide(at(20), &MqConfig::default(), &s_mg, &obs_mg);
    let act_mg = d_mg.view.lease_activity.as_ref().expect("merge_pr");
    assert_eq!(act_mg.kind, "merge_pr");
    assert_eq!(act_mg.pr, Some(12));
    assert_eq!(
        act_mg.url.as_deref(),
        Some("https://github.com/owner/demo-repo/pull/12")
    );
    assert_eq!(act_mg.checks.as_ref().map(|c| c.pass), Some(1));

    // 7. 札無し + 開いている版上げ PR (bump-pr 自動化で CI 待ち) → release_activity に入る
    let mut bump_cfg = MqConfig::default();
    bump_cfg.release.strategy = ReleaseStrategy::BumpPr;
    bump_cfg.release.bump_pr_auto_merge = true;
    let s_no_lease = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Now, DAY),
    )]);
    let mut obs_auto = observation(vec![merged_pr(12, 'a', 'c', 10)]);
    obs_auto.tags = vec![tag("v1.2.0", '9')];
    let mut bump_pending = other_pr(30, "chore/release-v1-3-0", &["VERSION"]);
    bump_pending.title = "chore(release): v1.3.0".to_owned();
    bump_pending.url = "https://github.com/owner/demo-repo/pull/30".to_owned();
    bump_pending.checks = vec![check("test", CheckResult::Pending)];
    obs_auto.open_prs = vec![bump_pending];
    let d_auto = decide(at(20), &bump_cfg, &s_no_lease, &obs_auto);
    assert!(d_auto.view.lease_activity.is_none());
    let ra = d_auto
        .view
        .release_activity
        .as_ref()
        .expect("release_activity");
    assert_eq!(ra.kind, "bump_pr");
    assert_eq!(ra.pr, Some(30));
    assert_eq!(ra.checks.as_ref().map(|c| c.pending), Some(1));

    // 8. 札無し・版上げ PR 無し・通常 merge CI 待ち → lease_activity / release_activity どちらも None
    let mut pr12_wait = open_pr(12, 'a');
    pr12_wait.checks = vec![check("test", CheckResult::Pending)];
    let d_wait = decide(
        at(20),
        &MqConfig::default(),
        &s_mg,
        &observation(vec![pr12_wait]),
    );
    assert!(d_wait.view.lease_activity.is_none());
    assert!(d_wait.view.release_activity.is_none());
    assert_eq!(
        d_wait.view.pending_merges[0]
            .checks
            .as_ref()
            .map(|c| c.pending),
        Some(1)
    );
}

#[test]
fn up_to_date_guard_modes_and_serialization() {
    let behind_pr = |num: u64, head: char| {
        let mut p = open_pr(num, head);
        p.base_sync = BaseSync::Behind;
        p
    };

    // 1. require_up_to_date = false: compare が Behind でも mergeStateStatus == Open ならそのまま機械 merge
    let mut opt_out = mechanical();
    opt_out.merge.require_up_to_date = false;
    let s = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
    let d = decide(at(10), &opt_out, &s, &observation(vec![behind_pr(12, 'a')]));
    assert_eq!(actions(&d), ["merge #12 a squash"]);

    // 2. delegate / auto_update_branch = false: 自動更新せず needs-fix
    let d_del = decide(
        at(10),
        &MqConfig::default(),
        &s,
        &observation(vec![behind_pr(12, 'a')]),
    );
    assert_eq!(actions(&d_del), ["needs-fix i1 → ABC-1"]);

    let mut no_auto = mechanical();
    no_auto.merge.auto_update_branch = false;
    let d_no_auto = decide(at(10), &no_auto, &s, &observation(vec![behind_pr(12, 'a')]));
    assert_eq!(actions(&d_no_auto), ["needs-fix i1 → ABC-1"]);

    // 3. shadow + auto_update_branch = true: 監査ログ用アクションと needs-fix を出す (自動更新しない)
    let mut shadow = MqConfig::default();
    shadow.merge.mode = MergeMode::Shadow;
    let d_shadow = decide(at(10), &shadow, &s, &observation(vec![behind_pr(12, 'a')]));
    assert_eq!(
        actions(&d_shadow),
        ["shadow-update #12 main", "needs-fix i1 → ABC-1"]
    );

    // 4. mechanical + require_up_to_date + auto_update_branch: 非 fork の未追従 PR は UpdateBranch
    let d_upd = decide(
        at(10),
        &mechanical(),
        &s,
        &observation(vec![behind_pr(12, 'a')]),
    );
    assert_eq!(actions(&d_upd), ["update-branch #12 a #1"]);
    assert!(
        d_upd.view.pending_merges[0].state.contains("取り込み中"),
        "{:?}",
        d_upd.view.pending_merges[0]
    );

    // 5. fork PR (isCrossRepository = true / None) は自動更新せず needs-fix
    for cross in [Some(true), None] {
        let mut p = behind_pr(12, 'a');
        p.is_cross_repository = cross;
        let d = decide(at(10), &mechanical(), &s, &observation(vec![p]));
        assert_eq!(actions(&d), ["needs-fix i1 → ABC-1"], "cross={cross:?}");
    }

    // 6. max_update_branch_attempts 超過 → escalated
    let mut s_lim = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
    s_lim.branch_updates.insert(
        12,
        BranchUpdateRecord {
            pr: 12,
            approved_head: sha('a'),
            accepted_head: sha('b'),
            head_chain: vec![sha('a'), sha('b')],
            attempts: 3,
            last_updated_at: at(10),
            pending_from_head: None,
            new_head_seen_at: Some(at(20)),
            target_base_oid: Some(sha('0')),
        },
    );
    let d_lim = decide(
        at(100),
        &mechanical(),
        &s_lim,
        &observation(vec![behind_pr(12, 'b')]),
    );
    assert_eq!(actions(&d_lim), ["escalated i1 → ABC-1"]);

    // 7. 追従済み PR が後ろにあれば先に merge し、未追従 PR へ無駄な update-branch を打たない
    let s_two = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record("i2", 1, who(2), merge(13, 'b', DAY)),
    ]);
    let d_overtake = decide(
        at(10),
        &mechanical(),
        &s_two,
        &observation(vec![behind_pr(12, 'a'), open_pr(13, 'b')]),
    );
    assert_eq!(actions(&d_overtake), ["merge #13 b squash"]);

    // 8. 別の PR が自動 update-branch 後の CI 待機中なら、後続の未追従 PR は同時更新しない
    let mut s_ser = state(vec![
        record("i1", 0, who(1), merge(12, 'a', DAY)),
        record("i2", 1, who(2), merge(13, 'b', DAY)),
    ]);
    s_ser.branch_updates.insert(
        12,
        BranchUpdateRecord {
            pr: 12,
            approved_head: sha('a'),
            accepted_head: sha('d'),
            head_chain: vec![sha('a'), sha('d')],
            attempts: 1,
            last_updated_at: at(10),
            pending_from_head: None,
            new_head_seen_at: Some(at(15)),
            target_base_oid: Some(sha('0')),
        },
    );
    let mut pr12_ci = open_pr(12, 'd');
    pr12_ci.checks = vec![check("test", CheckResult::Pending)];
    let d_ser = decide(
        at(20),
        &mechanical(),
        &s_ser,
        &observation(vec![pr12_ci, behind_pr(13, 'b')]),
    );
    assert!(d_ser.actions.is_empty(), "{:?}", d_ser.actions);
    assert!(
        d_ser.view.pending_merges[1]
            .state
            .contains("#12 の最新 base 取り込み"),
        "{:?}",
        d_ser.view.pending_merges[1]
    );

    // 9. BaseSync::Unknown は fail-closed (settled までは待機、超過後は手で確認へ)
    let mut p_unk = open_pr(12, 'a');
    p_unk.base_sync = BaseSync::Unknown;
    let d_wait = decide(at(10), &mechanical(), &s, &observation(vec![p_unk.clone()]));
    assert!(d_wait.actions.is_empty());
    let d_hand = decide(at(200), &mechanical(), &s, &observation(vec![p_unk]));
    assert_eq!(
        actions(&d_hand),
        ["take merge hc:host-a/t1 i1", "merge-turn i1 → ABC-1"]
    );
}

#[test]
fn zerotrust_approval_inheritance_and_ci_settle_lag_guard() {
    let base_commit = sha('9');
    let make_updated_pr = |new_head: char, p1: String, p2: String| {
        let mut p = open_pr(12, new_head);
        p.head_commit_oid = Some(sha(new_head));
        p.head_parent_count = Some(2);
        p.head_parents = vec![p1, p2];
        p
    };
    let pending_state = |accepted: char| {
        let mut s = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
        let mut chain = vec![sha('a')];
        if accepted != 'a' {
            chain.push(sha(accepted));
        }
        s.branch_updates.insert(
            12,
            BranchUpdateRecord {
                pr: 12,
                approved_head: sha('a'),
                accepted_head: sha(accepted),
                head_chain: chain,
                attempts: 1,
                last_updated_at: at(10),
                pending_from_head: Some(sha(accepted)),
                new_head_seen_at: None,
                target_base_oid: Some(base_commit.clone()),
            },
        );
        s
    };

    // 1. 4 条件すべて通過 (初回 & 2 回目チェーン) -> AcceptUpdatedHead
    for (accepted, new_h) in [('a', 'd'), ('d', 'e')] {
        let mut obs = observation(vec![make_updated_pr(
            new_h,
            sha(accepted),
            base_commit.clone(),
        )]);
        obs.base_contains
            .insert(("main".to_owned(), base_commit.clone()));
        let d = decide(at(20), &mechanical(), &pending_state(accepted), &obs);
        assert_eq!(
            actions(&d),
            [format!("accept-head #12 {accepted}→{new_h}")],
            "accepted={accepted}"
        );
        assert_eq!(d.view.next_eval_at, Some(at(50)));
    }

    // 2. 4 条件のどれか 1 つでも欠ければ stale-approval (21)
    let fail_cases: Vec<(&str, LocalState, PrObs, bool)> = vec![
        (
            "pending_from_head なし (pjp mq が実行していない手動 merge commit)",
            {
                let mut s = pending_state('a');
                s.branch_updates.get_mut(&12).unwrap().pending_from_head = None;
                s
            },
            make_updated_pr('d', sha('a'), base_commit.clone()),
            true,
        ),
        (
            "1 親 commit (通常 push)",
            pending_state('a'),
            {
                let mut p = open_pr(12, 'd');
                p.head_parent_count = Some(1);
                p.head_parents = vec![sha('a')];
                p
            },
            true,
        ),
        (
            "3 親 octopus merge",
            pending_state('a'),
            {
                let mut p = make_updated_pr('d', sha('a'), base_commit.clone());
                p.head_parent_count = Some(3);
                p.head_parents.push(sha('8'));
                p
            },
            true,
        ),
        (
            "第 1 親が承認済み head と不一致",
            pending_state('a'),
            make_updated_pr('d', sha('7'), base_commit.clone()),
            true,
        ),
        (
            "第 2 親が base 履歴外",
            pending_state('a'),
            make_updated_pr('d', sha('a'), sha('6')),
            false,
        ),
        (
            "fork PR (isCrossRepository = true)",
            pending_state('a'),
            {
                let mut p = make_updated_pr('d', sha('a'), base_commit.clone());
                p.is_cross_repository = Some(true);
                p
            },
            true,
        ),
        (
            "承認時刻以降の force push あり",
            pending_state('a'),
            {
                let mut p = make_updated_pr('d', sha('a'), base_commit.clone());
                p.timeline.latest_force_push_at = Some(at(5));
                p
            },
            true,
        ),
        (
            "head_commit_oid 不一致",
            pending_state('a'),
            {
                let mut p = make_updated_pr('d', sha('a'), base_commit.clone());
                p.head_commit_oid = Some(sha('e'));
                p
            },
            true,
        ),
    ];
    for (name, st, pr, register_base) in fail_cases {
        let mut obs = observation(vec![pr]);
        if register_base {
            obs.base_contains
                .insert(("main".to_owned(), base_commit.clone()));
        }
        let d = decide(at(20), &mechanical(), &st, &obs);
        assert_eq!(actions(&d), ["stale-approval i1 → ABC-1"], "{name}");
    }

    // 3. CI 登録ラグ対策: accept 直後の 30 秒間は allow_no_checks = true でも check 0 件で即 merge しない
    let mut cfg = mechanical();
    cfg.merge.allow_no_checks = true;
    let mut s_accepted = state(vec![record("i1", 0, who(1), merge(12, 'a', DAY))]);
    s_accepted.branch_updates.insert(
        12,
        BranchUpdateRecord {
            pr: 12,
            approved_head: sha('a'),
            accepted_head: sha('d'),
            head_chain: vec![sha('a'), sha('d')],
            attempts: 1,
            last_updated_at: at(10),
            pending_from_head: None,
            new_head_seen_at: Some(at(20)),
            target_base_oid: Some(base_commit),
        },
    );
    let mut pr_no_checks = open_pr(12, 'd');
    pr_no_checks.checks.clear();
    let d_lag = decide(
        at(49),
        &cfg,
        &s_accepted,
        &observation(vec![pr_no_checks.clone()]),
    );
    assert!(
        d_lag.actions.is_empty(),
        "30 秒未満は allow_no_checks でも待つ"
    );
    assert_eq!(d_lag.view.next_eval_at, Some(at(50)));
    let d_go = decide(at(50), &cfg, &s_accepted, &observation(vec![pr_no_checks]));
    assert_eq!(actions(&d_go), ["merge #12 d squash"]);
}

#[test]
fn release_worker_asking_escalates_and_cleans_mirror_without_restart_loop() {
    use crate::model::{ReleaseWorkerConfig, WORKER_LEASE_PREFIX, WorkerCli, WorkerLeaseRecord};
    use crate::observe::{LabeledEventObs, MergeCommitObs, MergedPr, MirrorTimeline};

    let mut cfg = release_cfg(ReleaseStrategy::BumpPr);
    cfg.release.bump_pr_patterns = vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()];
    cfg.release.worker = ReleaseWorkerConfig {
        enabled: true,
        daily_limit: 5,
        ..ReleaseWorkerConfig::default()
    };
    cfg.mirror.enabled = true;

    let label_tl = MirrorTimeline {
        labeled_events: vec![LabeledEventObs {
            label: "pjp-mq:release-train".to_owned(),
            actor: Some("alice".to_owned()),
            actor_is_user: true,
            created_at: at(5),
        }],
        latest_force_push_at: None,
        latest_commit_pushed_at: Some(at(1)),
        latest_commit_committed_at: Some(at(1)),
    };
    let mut pr12 = merged_pr(12, 'a', 'c', 0);
    pr12.labels = vec!["pjp-mq:release-train".to_owned()];
    pr12.timeline = label_tl.clone();

    let mut obs = observation(vec![pr12]);
    obs.viewer_login = Some("alice".to_owned());
    obs.tags = vec![tag("v1.2.0", '9')];
    obs.default_branch_contains.insert(sha('c'));

    // 1. ローカル依頼 + mirror.enabled: asking 検知で escalated 理由に端末住所・要旨が入り、ミラーラベルも削除する
    let mut st = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Train, DAY),
    )]);
    worker_asks_login(&mut st, 100);
    st.worker_stuck = Some(crate::store::WorkerStuck::Asking(
        "major 変更のため v3.0.0 か v2.19.0 か判断待ち".to_owned(),
    ));
    // 期限切れ後 (secs = 200 > expires_at = 100) でも再起動せず escalated
    let d1 = decide(at(200), &cfg, &st, &obs);
    assert_eq!(
        actions(&d1),
        [
            "drop-lease release 専用ワーカーが判断待ち (pjp.asking) で停止している",
            "escalated r1 → ABC-1",
            "remove-label #12 pjp-mq:release-train",
        ]
    );
    let escalated_summary = d1
        .actions
        .iter()
        .find_map(|a| match a {
            Action::EmitEvent(e) if e.kind == EventKind::Escalated => Some(e.summary.clone()),
            _ => None,
        })
        .expect("Escalated イベントが出る");
    assert!(
        escalated_summary.contains("mq-worker:t99")
            && escalated_summary.contains("major 変更のため v3.0.0 か v2.19.0 か判断待ち"),
        "{escalated_summary}"
    );

    // 2. もし RemoveMirrorLabel が一時失敗して古いラベル (t=5) が残っていても、escalated (t=200) 後は再起動しない
    let mut st_after = state(vec![record(
        "r1",
        0,
        who(1),
        release(&[12], ReleaseMode::Train, DAY),
    )]);
    st_after
        .events
        .push(event(EventKind::Escalated, 200, &["r1"], &[who(1)]));
    let d2 = decide(at(220), &cfg, &st_after, &obs);
    assert!(
        d2.actions.is_empty(),
        "escalated 以前のミラーラベルで再起動しない: {:?}",
        actions(&d2)
    );

    // 3. mirror 合成依頼のみ (ローカル依頼なし) のワーカーが asking で停止 → 札解除・ラベル削除・遮断器オープンで無限ループ防止
    let mut obs_mirror = observation(Vec::new());
    obs_mirror.viewer_login = Some("alice".to_owned());
    obs_mirror.tags = vec![tag("v1.2.0", '9')];
    obs_mirror.default_branch_contains.insert(sha('c'));
    obs_mirror.recent_merged = vec![MergedPr {
        number: 12,
        url: "https://github.com/owner/demo-repo/pull/12".to_owned(),
        title: "feat: pr 12".to_owned(),
        is_cross_repository: Some(false),
        base_ref: "main".to_owned(),
        head_ref: "feat/12".to_owned(),
        head_oid: sha('a'),
        head_tree_oid: Some(sha('a')),
        author: Some("alice".to_owned()),
        labels: vec!["pjp-mq:release-train".to_owned()],
        merged_at: Some(at(0)),
        files: vec!["src/lib.rs".to_owned()],
        files_truncated: false,
        head_checks: vec![check("test", CheckResult::Pass)],
        head_checks_truncated: false,
        merge_commit: Some(MergeCommitObs {
            oid: sha('c'),
            tree_oid: Some(sha('a')),
            parents: Vec::new(),
        }),
        timeline: label_tl,
    }];
    let mut st_mirror = state(Vec::new());
    st_mirror.lease = Some(Lease {
        owner: format!("{WORKER_LEASE_PREFIX}t99"),
        purpose: LeasePurpose::Release,
        acquired_at: at(10),
        expires_at: at(100),
        reason: "release 専用ワーカーが版上げ PR を作成中".to_owned(),
        intent_ids: vec!["mirror:release:train:12".to_owned()],
        dispatch: None,
        worker: Some(WorkerLeaseRecord {
            name: "pjp-mq-rel-demo-0001".to_owned(),
            terminal: Some("t99".to_owned()),
            space: Some("sp99".to_owned()),
            initial_terminal: None,
            worktree: None,
            backend: Some("hc".to_owned()),
            machine: None,
            cli: Some(WorkerCli::Claude),
            account: None,
            signed_out: Vec::new(),
            spawned_at: at(10),
        }),
    });
    st_mirror.worker_stuck = Some(crate::store::WorkerStuck::Asking("判断待ち".to_owned()));
    let d3 = decide(at(200), &cfg, &st_mirror, &obs_mirror);
    assert_eq!(
        actions(&d3),
        [
            "drop-lease release 専用ワーカーが判断待ち (pjp.asking) で停止している",
            "open-breaker",
            "remove-label #12 pjp-mq:release-train",
        ]
    );
}
