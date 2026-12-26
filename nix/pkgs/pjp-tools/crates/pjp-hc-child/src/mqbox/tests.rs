//! 知らせの箱のテスト。
//!
//! ## 確かめること
//!
//! - 宛先は端末 (とマシン) か、同じチケットで当たる。端末もチケットも無い宛先は作業場所で当たる
//! - 出来事の形は書いて読むと元に戻る。知らない種類の行は読めなかった行に数える
//! - 追記のファイル: 途中で切れた最後の行は飛ばし、次の追記はその行の後ろに改行を足してから書く。末尾だけ読むときは途中の行から始めない
//! - 形の版の新しい行・ファイルは失敗 (書き戻さない)
//! - 届けた知らせは 1 回だけ返す。送っている途中・送った知らせは返さず、送れなかったものと、送る途中で落ちて時間のたったものは返す
//! - 今の札と合わない番の知らせは返さず、読んだことにする
//! - 上限で残した知らせは、読んだことにしない。hook の行は 3 行まで

use super::*;
use crate::testutil::{Fake, TempDir, ok};

fn at(secs: i64) -> Timestamp {
    Timestamp {
        secs: 1_794_791_100 + secs,
        nanos: 0,
    }
}

fn caller(ticket: Option<&str>, terminal: Option<&str>) -> CallerInfo {
    CallerInfo {
        via: "hc".to_owned(),
        ticket: ticket.map(ToOwned::to_owned),
        terminal: terminal.map(ToOwned::to_owned),
        machine: Some("host-a".to_owned()),
        ..CallerInfo::default()
    }
}

fn event(id: &str, kind: EventKind, targets: &[CallerInfo]) -> OutboxEvent {
    OutboxEvent {
        id: id.to_owned(),
        at: at(0),
        kind,
        repo: "github.com/owner/demo-repo".to_owned(),
        pr: Some(12),
        intent_ids: vec!["i1".to_owned()],
        targets: targets.to_vec(),
        summary: format!("{id} の要旨"),
        detail: None,
        tag: None,
        url: None,
        merge_sha: None,
    }
}

struct Sandbox {
    dir: TempDir,
    repo: RepoBox,
}

fn sandbox(name: &str) -> Sandbox {
    let dir = TempDir::new(name);
    let repo = RepoBox {
        slug: "github.com/owner/demo-repo".to_owned(),
        dir: dir.path().join("mq/repos/github.com/owner/demo-repo"),
    };
    Sandbox { dir, repo }
}

impl Sandbox {
    fn put(&self, ev: &OutboxEvent) {
        let held = self.repo.state_lock().unwrap();
        append_jsonl(&held, &self.repo.outbox(), &ev.to_json()).unwrap();
    }

    fn lease(&self, purpose: &str, ids: &[&str], expires: Timestamp) {
        write_json(
            &self.repo.dir.join(LEASE),
            &json!({"schema": 1, "purpose": purpose, "intent_ids": ids, "expires_at": iso(expires)}),
        )
        .unwrap();
    }

    fn claim(&self, me: &CallerInfo, now: Timestamp) -> Vec<String> {
        self.claim_ids(me, &[], now)
    }

    fn claim_ids(&self, me: &CallerInfo, ids: &[String], now: Timestamp) -> Vec<String> {
        self.repo
            .claim(&Reader {
                me,
                ids,
                now,
                by: "test",
                limit: None,
                tail: None,
            })
            .unwrap()
            .events
            .into_iter()
            .map(|e| e.id)
            .collect()
    }

    fn set_ack(&self, dest: &CallerInfo, id: &str, state: AckState, when: Timestamp) {
        let held = self.repo.state_lock().unwrap();
        let mut a = self.repo.acks(&dest.key()).unwrap();
        a.set(id, state, when, "test");
        self.repo.write_acks(&held, &a, when).unwrap();
    }
}

#[test]
fn destinations_match_by_terminal_or_ticket() {
    let t = caller(Some("ABC-1"), Some("t8"));
    // 同じ端末・同じチケットの新しい端末
    assert!(t.matches(&caller(None, Some("t8"))));
    assert!(t.matches(&caller(Some("ABC-1"), Some("t9"))));
    assert!(!t.matches(&caller(Some("ABC-2"), Some("t9"))));
    // 同じ名前の端末でも、マシンが違えば別 (マシンの分からない側は問わない)
    let mut other = caller(None, Some("t8"));
    other.machine = Some("host-b".to_owned());
    assert!(!t.matches(&other));
    other.machine = Some("HOST-A".to_owned());
    assert!(t.matches(&other));
    other.machine = None;
    assert!(t.matches(&other));
    // 端末もチケットも無い宛先は作業場所
    let dir = |d: &str| CallerInfo {
        via: "cli".to_owned(),
        worktree: Some(d.to_owned()),
        ..CallerInfo::default()
    };
    assert!(dir("/w/a").matches(&dir("/w/a")));
    assert!(!dir("/w/a").matches(&dir("/w/b")));
    assert!(!t.matches(&dir("/w/a")));
    // 鍵は端末 → チケット → 作業場所
    assert_eq!(t.key(), "hc:host-a/t8");
    assert_eq!(caller(Some("ABC-1"), None).key(), "ticket:ABC-1");
    assert_eq!(dir("/w/a").key(), "dir::/w/a");
    assert_eq!(CallerInfo::from_json(&t.to_json()), t);

    // Orca: handle があれば orca:<machine>/<handle>、無ければ ticket → worktree → via へフォールバック
    let orca = |ticket: Option<&str>, handle: Option<&str>, worktree: Option<&str>| CallerInfo {
        via: "orca".to_owned(),
        ticket: ticket.map(ToOwned::to_owned),
        terminal: handle.map(ToOwned::to_owned),
        machine: Some("host-a".to_owned()),
        worktree: worktree.map(ToOwned::to_owned),
        ..CallerInfo::default()
    };
    let oh = orca(Some("ABC-1"), Some("term_1"), Some("/w/o"));
    assert_eq!(oh.key(), "orca:host-a/term_1");
    assert_eq!(
        orca(Some("ABC-1"), None, Some("/w/o")).key(),
        "ticket:ABC-1"
    );
    assert_eq!(orca(None, None, Some("/w/o")).key(), "dir:host-a:/w/o");
    assert_eq!(orca(None, None, None).key(), "via:host-a:orca");
    // Orca と hc は同じ端末名でも端末一致せず、同じチケットなら一致する
    let orca_same_id = orca(None, Some("t8"), None);
    assert!(!t.matches(&orca_same_id));
    assert!(!orca_same_id.matches(&t));
    assert!(t.matches(&orca(Some("ABC-1"), Some("term_2"), None)));
    assert!(oh.matches(&CallerInfo {
        via: "orca".to_owned(),
        terminal: Some("term_1".to_owned()),
        ..CallerInfo::default()
    }));
}

#[test]
fn events_round_trip_and_unknown_kinds_are_bad_lines() {
    for k in EventKind::ALL {
        assert_eq!(EventKind::from_name(k.name()), Some(k));
        let mut ev = event("e1", k, &[caller(Some("ABC-1"), Some("t8"))]);
        ev.tag = Some("v1.2.0".to_owned());
        ev.merge_sha = Some("0123abcd".to_owned());
        ev.detail = Some("1 行目\n2 行目".to_owned());
        assert_eq!(OutboxEvent::from_json(&ev.to_json()), Some(ev));
    }
    let s = sandbox("unknown-kind");
    s.put(&event("e1", EventKind::Merged, &[]));
    let held = s.repo.state_lock().unwrap();
    let mut v = event("e2", EventKind::Merged, &[]).to_json();
    v["kind"] = json!("future-kind");
    append_jsonl(&held, &s.repo.outbox(), &v).unwrap();
    let (events, bad) = s.repo.events(None).unwrap();
    assert_eq!((events.len(), bad), (1, 1));
}

#[test]
fn a_torn_last_line_is_skipped_and_repaired_by_the_next_append() {
    let s = sandbox("torn");
    s.put(&event("e1", EventKind::Merged, &[]));
    let path = s.repo.outbox();
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("{\"schema\":1,\"id\":\"e2");
    std::fs::write(&path, &text).unwrap();
    assert_eq!(s.repo.events(None).unwrap().0.len(), 1);
    assert_eq!(s.repo.events(None).unwrap().1, 0);
    s.put(&event("e3", EventKind::Merged, &[]));
    let (events, bad) = s.repo.events(None).unwrap();
    let ids: Vec<&str> = events.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["e1", "e3"]);
    // 切れた行は、改行の足された今は読めない行に数える
    assert_eq!(bad, 1);
}

#[test]
fn tail_reads_whole_lines_only() {
    let s = sandbox("tail");
    for i in 0..5 {
        s.put(&event(&format!("e{i}"), EventKind::Merged, &[]));
    }
    let one = std::fs::read_to_string(s.repo.outbox())
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .len() as u64
        + 1;
    let ids = |tail| -> Vec<String> {
        s.repo
            .events(Some(tail))
            .unwrap()
            .0
            .into_iter()
            .map(|e| e.id)
            .collect()
    };
    // ちょうど行の頭から始まるときは、その行も読む
    assert_eq!(ids(one * 2), ["e3", "e4"]);
    assert_eq!(ids(one * 2 + 3), ["e3", "e4"]);
    assert_eq!(ids(one * 2 - 1), ["e4"]);
    assert_eq!(ids(one * 100).len(), 5);
}

#[test]
fn newer_schema_stops_without_writing() {
    let s = sandbox("schema");
    s.put(&event("e1", EventKind::Merged, &[caller(None, Some("t8"))]));
    let held = s.repo.state_lock().unwrap();
    let mut v = event("e2", EventKind::Merged, &[]).to_json();
    v["schema"] = json!(2);
    append_jsonl(&held, &s.repo.outbox(), &v).unwrap();
    drop(held);
    let before = std::fs::read(s.repo.outbox()).unwrap();
    let e = s.repo.events(None).unwrap_err();
    assert_eq!(e.code(), pjp_core::exit::CONFIG);
    assert!(e.message().contains("道具が古い"), "{e}");
    assert_eq!(std::fs::read(s.repo.outbox()).unwrap(), before);
    // JSON 1 つのファイルも同じ
    write_json(&s.repo.dir.join(LEASE), &json!({"schema": 2})).unwrap();
    assert!(s.repo.lease().unwrap_err().message().contains("schema 2"));
}

#[test]
fn an_event_is_delivered_once_per_destination() {
    let s = sandbox("once");
    let (a, b) = (
        caller(Some("ABC-1"), Some("t8")),
        caller(Some("ABC-2"), Some("t9")),
    );
    s.put(&event("e1", EventKind::Merged, &[a.clone(), b.clone()]));
    assert_eq!(s.claim(&a, at(1)), ["e1"]);
    assert!(s.claim(&a, at(2)).is_empty());
    // 続きをしている新しい端末 (同じチケット) にも、もう出さない
    assert!(
        s.claim(&caller(Some("ABC-1"), Some("t20")), at(3))
            .is_empty()
    );
    assert_eq!(s.claim(&b, at(4)), ["e1"]);
    // 自分宛てでなくても、待っている依頼の id なら読める (相手の控えは動かさない)
    s.put(&event("e2", EventKind::Merged, std::slice::from_ref(&b)));
    let c = caller(None, Some("t30"));
    assert!(s.claim(&c, at(5)).is_empty());
    assert_eq!(s.claim_ids(&c, &["i1".to_owned()], at(5)), ["e1", "e2"]);
    assert_eq!(s.claim(&b, at(6)), ["e2"]);
}

#[test]
fn pushed_and_failed_states() {
    let s = sandbox("push-states");
    let a = caller(Some("ABC-1"), Some("t8"));
    for id in ["sending", "pushed", "failed", "crashed"] {
        s.put(&event(id, EventKind::Merged, std::slice::from_ref(&a)));
    }
    s.set_ack(&a, "sending", AckState::Sending, at(0));
    s.set_ack(&a, "pushed", AckState::Pushed, at(0));
    s.set_ack(&a, "failed", AckState::Failed, at(0));
    s.set_ack(
        &a,
        "crashed",
        AckState::Sending,
        at(-SENDING_STALE_SECS - 1),
    );
    assert_eq!(s.claim(&a, at(1)), ["failed", "crashed"]);
    assert!(s.claim(&a, at(2)).is_empty());
}

#[test]
fn turns_show_only_while_the_lease_matches() {
    let s = sandbox("turns");
    let a = caller(None, Some("t8"));
    s.put(&event(
        "old",
        EventKind::MergeTurn,
        std::slice::from_ref(&a),
    ));
    // 札が無い → 見せない (読んだことにする)
    assert!(s.claim(&a, at(1)).is_empty());
    s.lease("merge", &["i1"], at(100));
    assert!(s.claim(&a, at(2)).is_empty(), "一度畳んだ番は戻らない");
    s.put(&event(
        "now",
        EventKind::MergeTurn,
        std::slice::from_ref(&a),
    ));
    assert_eq!(s.claim(&a, at(3)), ["now"]);
    // 期限の後・別の目的・別の依頼の札
    for (id, purpose, ids, expires) in [
        ("late", "merge", ["i1"], at(3)),
        ("other-purpose", "release", ["i1"], at(100)),
        ("other-intent", "merge", ["i9"], at(100)),
    ] {
        s.lease(purpose, &ids, expires);
        s.put(&event(id, EventKind::MergeTurn, std::slice::from_ref(&a)));
        assert!(s.claim(&a, at(4)).is_empty(), "{id}");
    }
}

#[test]
fn claims_show_turns_first_and_leave_the_rest_unread() {
    let s = sandbox("limit");
    let a = caller(None, Some("t8"));
    s.lease("release", &["i1"], at(100));
    s.put(&event("done", EventKind::Merged, std::slice::from_ref(&a)));
    s.put(&event("fix", EventKind::NeedsFix, std::slice::from_ref(&a)));
    s.put(&event(
        "turn",
        EventKind::ReleaseTurn,
        std::slice::from_ref(&a),
    ));
    let c = s
        .repo
        .claim(&Reader {
            me: &a,
            ids: &[],
            now: at(1),
            by: "hook",
            limit: Some(2),
            tail: None,
        })
        .unwrap();
    let ids: Vec<&str> = c.events.iter().map(|e| e.id.as_str()).collect();
    assert_eq!((ids, c.left), (vec!["turn", "fix"], 1));
    assert_eq!(s.claim(&a, at(2)), ["done"]);
}

#[test]
fn prompt_note_is_at_most_three_lines() {
    let s = sandbox("note");
    let boxes = Boxes::at(s.dir.path());
    let f = Fake::new(|_| ok(""));
    let me = caller(None, Some("t8"));
    let mut notes = Vec::new();
    let mut note = |m: &str| notes.push(m.to_owned());
    assert!(!boxes.exists());
    // Fake の時計は at(0)
    for i in 0..5 {
        s.put(&event(
            &format!("e{i}"),
            EventKind::Merged,
            std::slice::from_ref(&me),
        ));
    }
    assert!(boxes.exists());
    let text = prompt_note(&f, &boxes, &me, &mut note).unwrap();
    assert_eq!(text.lines().count(), 3, "{text}");
    assert!(
        text.contains("e0 の要旨") && text.contains("e1 の要旨"),
        "{text}"
    );
    assert!(text.contains("ほかに読み残しが 3 件ある"), "{text}");
    // 見せなかった分は、次に出る
    let text = prompt_note(&f, &boxes, &me, &mut note).unwrap();
    assert_eq!(text.lines().count(), 3, "{text}");
    assert!(
        text.contains("e4 の要旨") && !text.contains("ほか"),
        "{text}"
    );
    assert_eq!(prompt_note(&f, &boxes, &me, &mut note), None);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn prompt_note_tells_what_to_do_on_a_turn() {
    let s = sandbox("note-turn");
    let me = caller(None, Some("t8"));
    s.lease("release", &["i1"], at(100));
    let mut ev = event("turn", EventKind::ReleaseTurn, std::slice::from_ref(&me));
    ev.detail = Some("release の手順で出す\n2 行目は出さない".to_owned());
    s.put(&ev);
    let f = Fake::new(|_| ok(""));
    let text = prompt_note(&f, &Boxes::at(s.dir.path()), &me, &mut |_| {}).unwrap();
    assert_eq!(text, "pjp mq: turn の要旨 — release の手順で出す");
}
