//! `pjp mq` のサブコマンドを、偽の GitHub と hc で打つ。
//!
//! ## 確かめること
//!
//! - submit は、開いている PR の今の head で依頼を書き、常駐を起こす。子の会話・head の違い・merge 済み・閉じた PR・PJP_MQ=off では書かない
//! - 常駐を起こせないときは、その場で 1 手だけ進める。GitHub を読めなくても、受けた依頼を失敗と言わない
//! - release の依頼は同じ repo の PR だけで、--now で単独になる
//! - merge・release の skill が打つ形 (repo は位置・--id・--evidence・--via・--max-level・--purpose) で最後まで通り、済んだ知らせに merge の
//!   commit・版・URL が出る
//! - 札は 1 人だけが取れ、持ち主が延ばして返す。番の release は --done で全部の会話に済んだと知らせる
//! - 番の札を済まないまま返すと、返した会話の依頼だけが終わり、ほかの会話に次の番が渡る (返した番は、実らなかった番に数えない)。
//!   済んだかを GitHub で確かめられない間は、返さず、依頼も終わらせない
//! - cancel は id・PR・自分の全部で選べる。pause は遮断器を残し、resume は閉じる
//! - status・events・log・doctor・tick --dry-run は、書かずに (events は --ack のときだけ書いて) 見せる。読めない置き場は、ほかの repo を
//!   隠さない

use super::*;
use crate::testutil::{Fake, World, at, sha};

const DAY: i64 = 86_400;

/// 会話 ABC-n (端末 tn) で打つ。
fn shell(w: &World, n: u32) -> Fake {
    w.fake().env("HC_TERMINAL_ID", &format!("t{n}"))
}

fn world() -> World {
    let w = World::default();
    for (n, role) in [(1, "hub"), (2, "hub"), (3, "child")] {
        w.terminal(&format!("t{n}"), &format!("ABC-{n}"), role);
    }
    w
}

fn pjp(f: &Fake, line: &str) -> (u8, String, String) {
    pjp_args(f, &line.split_whitespace().collect::<Vec<_>>())
}

fn pjp_args(f: &Fake, args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = main(f, &args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn state(f: &Fake) -> crate::store::LocalState {
    let store = Store::open(f).unwrap();
    store
        .repo(&RepoKey::parse("owner/demo-repo").unwrap())
        .load(&store, f.now().unwrap())
        .unwrap()
}

const R: &str = "--repo owner/demo-repo";

#[test]
fn submit_records_the_approved_head_and_starts_the_worker() {
    let w = world();
    let f = shell(&w, 1);
    w.put(12, 'a');
    let (code, out, err) = pjp(
        &f,
        &format!("submit merge 12 {R} --head {}", &sha('a')[..12]),
    );
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let m = &state(&f).pending_merges()[0];
    assert_eq!((m.pr, m.head.as_str()), (12, sha('a').as_str()));
    assert_eq!(m.expires_at, at(21_600), "既定の期限は 6 時間");
    assert_eq!(m.callers[0].key(), "hc:host-a/t1");
    assert_eq!(m.callers[0].ticket.as_deref(), Some("ABC-1"));
    assert!(
        out.contains("受けた: owner/demo-repo #12 の merge (head aaaaaaa・期限 16:05"),
        "{out}"
    );
    assert!(out.contains("常駐を起こした"), "{out}");
    let wait = format!(
        "pjp mq wait github.com/owner/demo-repo --id {}",
        m.intent_ids[0]
    );
    assert!(out.contains(&wait), "{out}");
    assert_eq!(f.lines("hc run").len(), 1);
    // URL でも渡せて、JSON でも受けられる
    let (_, out, _) = pjp(
        &f,
        "submit merge https://github.com/owner/demo-repo/pull/12 --json --ttl 60 --method rebase",
    );
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["submitted"][0]["pr"], 12);
    let m = &state(&f).pending_merges()[0];
    assert_eq!((m.intent_ids.len(), m.expires_at), (2, at(60)));
    assert_eq!(m.method, Some(MergeMethod::Rebase));
}

#[test]
fn submit_refuses_what_was_not_approved() {
    let w = world();
    w.put(12, 'a');
    w.put(13, 'b');
    w.edit(13, |p| p.state = "CLOSED");
    let line = format!("submit merge 12 {R}");
    for (f, line, code, want) in [
        (shell(&w, 3), line.clone(), 2, "指揮役"),
        (shell(&w, 1).env(OFF_ENV, "off"), line, 2, "PJP_MQ=off"),
        (
            shell(&w, 1),
            format!("submit merge 12 {R} --head {}", sha('d')),
            1,
            "聞き直す",
        ),
        (
            shell(&w, 1),
            format!("submit merge 13 {R}"),
            1,
            "開いていない (CLOSED)",
        ),
        (
            shell(&w, 1),
            format!("submit merge 14 {R}"),
            1,
            "gh pr view 14",
        ),
        // 1 つでも断るなら、先に書いた PR も受けない
        (
            shell(&w, 1),
            format!("submit merge 12 13 {R}"),
            1,
            "開いていない (CLOSED)",
        ),
        (shell(&w, 1), format!("submit merge {R}"), 2, "PR を渡す"),
        (
            shell(&w, 1),
            format!("submit merge 12 13 {R} --head x"),
            2,
            "1 つのときだけ",
        ),
        (
            shell(&w, 1),
            format!("submit merge 12 {R} --ttl 0"),
            2,
            "--ttl",
        ),
        (
            shell(&w, 1),
            "submit merge 12".to_owned(),
            2,
            "--repo owner/repo を付ける",
        ),
        (shell(&w, 1), format!("submit release {R}"), 2, "--requires"),
        (
            shell(&w, 1),
            "submit release --requires owner/a#1,owner/b#2".to_owned(),
            2,
            "同じ repo",
        ),
        (
            shell(&w, 3),
            format!("submit release {R} --requires 12"),
            2,
            "指揮役",
        ),
        (shell(&w, 3), format!("flush {R}"), 2, "指揮役"),
        (
            shell(&w, 1),
            "submit push 12".to_owned(),
            2,
            "merge か release",
        ),
        (shell(&w, 1), "ship".to_owned(), 2, "知らないサブコマンド"),
    ] {
        let (got, out, err) = pjp(&f, &line);
        assert_eq!(got, code, "{line}: {out}{err}");
        assert!(err.contains(want), "{line}: {err}");
        assert!(!f.state().join("mq/repos").exists(), "{line}: 何も書かない");
    }
    // merge 済みは、依頼せずに済んだと言う
    w.merge_by_hand(12, 0);
    let f = shell(&w, 1);
    let (code, out, _) = pjp(&f, &format!("submit merge 12 {R}"));
    assert_eq!(code, 0);
    assert!(out.contains("もう merge されている"), "{out}");
    let (_, out, _) = pjp(&f, &format!("submit merge 12 {R} --json"));
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["already_merged"][0]["pr"], 12);
    assert_eq!(v["submitted"], json!([]));
    // 読めない置き場には、依頼を足さない
    let dir = f.state().join("mq/repos/github.com/owner/demo-repo");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("circuit.json"), "{\"schema\":2}\n").unwrap();
    w.put(15, 'c');
    let (code, _, err) = pjp(&f, &format!("submit merge 15 {R}"));
    assert!(code == 2 && err.contains("道具が古い"), "{err}");
    assert!(!dir.join("intents.jsonl").exists());
}

#[test]
fn an_accepted_request_is_not_told_as_a_failure() {
    let w = world();
    w.put(12, 'a');
    w.with(|s| s.graphql_errors = 1);
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let (code, out, _) = pjp(&f, &format!("submit merge 12 {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.starts_with("受けた: ") && out.contains("今は進められない: "),
        "{out}"
    );
    assert_eq!(state(&f).pending_merges().len(), 1);
}

#[test]
fn without_a_worker_submit_takes_one_step_itself() {
    let w = world();
    w.with(|s| s.config = Some("schema = 1\n[merge]\nmode = \"mechanical\"\n".to_owned()));
    w.put(12, 'a');
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let (code, out, _) = pjp(&f, &format!("submit merge 12 {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("今 1 手だけ進めた"), "{out}");
    // 自分の端末への知らせは、送らずに出力で見せる
    assert!(
        out.contains("この会話へ: [pjp mq] owner/demo-repo #12 を merge した"),
        "{out}"
    );
    assert!(w.sent().is_empty());
    assert_eq!(pjp(&f, "wait").0, 0, "もう待つものが無い");
}

#[test]
fn release_requests_take_modes_and_flush() {
    let w = world();
    let f = shell(&w, 1);
    let (code, out, _) = pjp(
        &f,
        &format!("submit release {R} --requires 13,12 --requires 12"),
    );
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("(#12・#13 の merge の後・ほかの release とまとめる"),
        "{out}"
    );
    pjp(
        &f,
        "submit release owner/demo-repo#14 --mode now --max-level patch",
    );
    let r = state(&f).pending_releases();
    assert_eq!(
        (r[0].requires.as_slice(), r[0].mode),
        (&[12, 13][..], ReleaseMode::Train)
    );
    assert_eq!(
        (r[1].requires.as_slice(), r[1].mode),
        (&[14][..], ReleaseMode::Now)
    );
    assert_eq!((r[0].max_level, r[1].max_level), (None, Some(Level::Patch)));
    let (code, out, _) = pjp(&f, &format!("flush {R}"));
    assert!(code == 0 && out.contains("待たずに release する"), "{out}");
    assert_eq!(state(&f).intents.last().unwrap().intent, Intent::Flush);
    // まとめの release が無ければ、何も書かない
    let g = shell(&world(), 1);
    let (_, out, _) = pjp(&g, &format!("flush {R}"));
    assert!(out.contains("待っているまとめの release は無い"), "{out}");
}

#[test]
fn a_lease_has_one_owner() {
    let w = world();
    let f = shell(&w, 1);
    let take = format!("lease acquire --purpose release {R} --reason 手で出す");
    let (code, out, _) = pjp(&f, &take);
    assert_eq!(code, 0);
    assert!(out.contains("release の札を取った (11:05 まで"), "{out}");
    let g = w.fake_after(&f).env("HC_TERMINAL_ID", "t2");
    let (code, _, err) = pjp(&g, &take);
    assert_eq!(code, 1);
    assert!(
        err.contains("hc:host-a/t1 が release の札を持っている (11:05 まで。手で出す)"),
        "{err}"
    );
    let (code, _, err) = pjp(&g, &format!("lease renew {R}"));
    assert!(code == 1 && err.contains("延ばせる札が無い"), "{err}");
    let (code, _, err) = pjp(&g, &format!("lease release {R}"));
    assert!(code == 1 && err.contains("--force"), "{err}");
    f.advance(600);
    let (_, out, _) = pjp(&f, &format!("lease renew {R} --ttl 120"));
    assert!(out.contains("10:17 まで延ばした"), "{out}");
    // 名前を渡せば、別の会話が持ち主として返せる
    let (code, out, _) = pjp(&g, &format!("lease release {R} --owner hc:host-a/t1"));
    assert!(code == 0 && out.contains("札を返した"), "{out}");
    let (code, out, _) = pjp(&f, &format!("lease release {R}"));
    assert!(code == 0 && out.contains("札はもう無い"), "{out}");
    for (line, want) in [
        (format!("lease acquire {R}"), "--purpose"),
        (format!("lease acquire --purpose ship {R}"), "--purpose"),
        (format!("lease release --tag v1 {R}"), "--done と一緒に"),
        ("lease".to_owned(), "acquire・renew・release"),
    ] {
        let (code, _, err) = pjp(&f, &line);
        assert!(code == 2 && err.contains(want), "{line}: {err}");
    }
    // 自分で取った札に --done は付けられない (番の札だけ)
    pjp(&f, &take);
    let (code, _, err) = pjp(&f, &format!("lease release --done {R}"));
    assert!(code == 2 && err.contains("番の札"), "{err}");
}

#[test]
fn a_release_without_a_version_tag_is_told_with_done() {
    let w = world();
    w.put(12, 'a');
    w.merge_by_hand(12, 0);
    let f = shell(&w, 2);
    let g = w.fake_after(&f).env("HC_TERMINAL_ID", "t1");
    pjp(&f, &format!("submit release --requires 12 {R}"));
    pjp(&g, &format!("submit release --requires 12 {R}"));
    f.advance(60);
    pjp(&f, &format!("tick {R}"));
    let l = state(&f).lease.unwrap();
    assert_eq!((l.owner.as_str(), l.intent_ids.len()), ("hc:host-a/t1", 2));
    let (code, out, _) = pjp(&g, &format!("lease release --done --tag web-7 {R}"));
    assert_eq!(code, 0, "{out}");
    let s = state(&f);
    assert!(s.pending_releases().is_empty() && s.lease.is_none());
    let done: Vec<_> = s
        .events
        .iter()
        .filter(|e| e.kind == EventKind::Released)
        .collect();
    assert_eq!(done.len(), 2);
    assert_eq!(done[0].tag.as_deref(), Some("web-7"));
}

#[test]
fn returning_a_turn_waits_for_github_to_show_the_result() {
    let w = world();
    w.put(12, 'a');
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    pjp(&f, &format!("submit merge 12 {R}"));
    assert!(state(&f).lease.is_some());
    // merge した直後に返す。GitHub の写しが 5 秒遅れて merge 済みになる
    w.later(5, |s| {
        s.do_merge(12, 5);
    });
    let (code, out, _) = pjp(&f, &format!("lease release {R}"));
    assert_eq!(code, 0, "{out}");
    let s = state(&f);
    let kinds: Vec<&str> = s.events.iter().map(|e| e.kind.name()).collect();
    assert_eq!(
        kinds,
        ["merge-turn", "merged"],
        "番をもう一度渡さない: {out}"
    );
    assert!(s.lease.is_none());
}

#[test]
fn a_turn_is_kept_while_github_cannot_be_read() {
    let w = world();
    w.put(12, 'a');
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    pjp(&f, &format!("submit merge 12 {R}"));
    // merge は済んだが、GitHub を読めない
    w.merge_by_hand(12, 0);
    w.with(|s| s.graphql_errors = 100);
    let (code, out, err) = pjp(&f, &format!("lease release {R}"));
    assert!(
        code == 1 && err.contains("札はまだ返していない"),
        "{out}{err}"
    );
    let s = state(&f);
    assert!(s.lease.is_some());
    assert_eq!(s.pending_merges().len(), 1, "済まなかったことにしない");
    // 読めるようになれば、済んだと分かる
    w.with(|s| s.graphql_errors = 0);
    assert_eq!(pjp(&f, &format!("lease release {R}")).0, 0);
    let s = state(&f);
    let kinds: Vec<&str> = s.events.iter().map(|e| e.kind.name()).collect();
    assert_eq!(kinds, ["merge-turn", "merged"]);
    assert!(s.lease.is_none());
}

#[test]
fn a_turn_given_back_ends_only_that_conversations_request() {
    let w = world();
    w.put(12, 'a');
    w.merge_by_hand(12, 0);
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let g = w
        .fake_after(&f)
        .env("HC_TERMINAL_ID", "t2")
        .env("PJP_MQ_WORKER", "off");
    pjp(&f, "submit release owner/demo-repo --requires 12");
    pjp(&g, "submit release owner/demo-repo --requires 12");
    f.advance(60);
    pjp(&g, "tick owner/demo-repo");
    assert_eq!(state(&f).lease.unwrap().owner, "hc:host-a/t2");
    // 目的の違う札は返さない
    let (code, _, err) = pjp(&g, "lease release owner/demo-repo --purpose merge");
    assert!(
        code == 1 && err.contains("今の札は release のもの"),
        "{err}"
    );
    // ユーザーに聞き直すので返す: 返した ABC-2 の依頼は終わり、残った ABC-1 に次の番が渡る
    let (code, out, _) = pjp(&g, "lease release owner/demo-repo --purpose release");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("まだ済んだと見えない"), "{out}");
    let s = state(&f);
    let left: Vec<String> = s
        .pending_releases()
        .iter()
        .map(|q| q.caller.label())
        .collect();
    assert_eq!(left, ["ABC-1 (t1)"]);
    let l = s.lease.clone().unwrap();
    assert_eq!((l.owner.as_str(), l.intent_ids.len()), ("hc:host-a/t1", 1));
    // 自分で返した会話には、知らせを送らない
    let sent = w.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    // ほかの会話の端末 (t2) から送っても、札は道具の 1 枚だけ
    assert!(
        sent[0].0 == "t1" && sent[0].1.starts_with("<hc from=\"pjp-mq\">[pjp mq] "),
        "{sent:?}"
    );
    // 返しては出し直すことを繰り返しても、実らなかった番に数えない
    for _ in 0..3 {
        pjp(&f, "lease release owner/demo-repo --purpose release");
        pjp(&f, "submit release owner/demo-repo --requires 12");
        f.advance(60);
        pjp(&f, "tick owner/demo-repo");
        let s = state(&f);
        assert!(!s.circuit.release_breaker.open);
        assert_eq!(s.lease.unwrap().owner, "hc:host-a/t1");
    }
}

#[test]
fn the_commands_of_the_skills_work_end_to_end() {
    let w = world();
    w.put(12, 'a');
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    assert_eq!(pjp(&f, "--help").0, 0, "使えるかの見分け");
    let head = sha('a');
    let (code, out, err) = pjp_args(
        &f,
        &[
            "submit",
            "merge",
            "owner/demo-repo",
            "12",
            "--head",
            &head,
            "--method",
            "squash",
            "--evidence",
            "#12 -> merge して",
            "--via",
            "panel",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let rec = &state(&f).intents[0];
    assert_eq!(rec.evidence.as_deref(), Some("#12 -> merge して"));
    assert_eq!(rec.caller.via, "panel");
    let id = rec.id.clone();
    assert!(out.contains(&format!("--id {id}")), "{out}");
    // 常駐が無いので submit が 1 手進め、番の知らせは出力で受けた。待つと、番の札のまま時間切れになる
    assert!(out.contains("merge の番"), "{out}");
    let l = state(&f).lease.unwrap();
    assert_eq!(
        (l.purpose, l.owner.as_str()),
        (LeasePurpose::Merge, "hc:host-a/t1")
    );
    let commit = w.merge_by_hand(12, 5);
    let (code, out, _) = pjp(&f, "lease release owner/demo-repo --purpose merge");
    assert_eq!(code, 0, "{out}");
    let (code, out, _) = pjp_args(&f, &["wait", "owner/demo-repo", "--id", &id]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("merge commit {commit}")), "{out}");
    assert!(
        out.contains("https://github.com/owner/demo-repo/pull/12"),
        "{out}"
    );

    let (code, _, err) = pjp_args(
        &f,
        &[
            "submit",
            "release",
            "owner/demo-repo",
            "--mode",
            "train",
            "--requires",
            "12",
            "--max-level",
            "minor",
            "--evidence",
            "#12 release -> まとめて出す",
        ],
    );
    assert_eq!(code, 0, "{err}");
    f.advance(60);
    let (code, out, _) = pjp(&f, "wait owner/demo-repo --mine --timeout 30");
    assert_eq!(code, 30, "{out}");
    assert!(out.contains("上げてよい版は minor まで"), "{out}");
    let (_, out, _) = pjp(&f, "status owner/demo-repo");
    assert!(out.contains("実行中  release"), "{out}");
    assert!(
        out.contains("https://github.com/owner/demo-repo/pull/12"),
        "{out}"
    );
    let (_, compact, _) = pjp(&f, "status owner/demo-repo --compact");
    assert!(compact.contains("札: release"), "{compact}");
    w.with(|s| s.do_tag("v1.3.0"));
    pjp(&f, "lease release owner/demo-repo --purpose release");
    let id = state(&f).intents.last().unwrap().id.clone();
    let (code, out, _) = pjp_args(&f, &["wait", "owner/demo-repo", "--id", &id]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("版 v1.3.0・https://github.com/owner/demo-repo/releases/tag/v1.3.0"),
        "{out}"
    );
    // 引数なしの cancel は、この会話の依頼の全部
    w.put(13, 'b');
    w.edit(13, |p| p.check = "PENDING");
    pjp(&f, "submit merge owner/demo-repo 13");
    assert_eq!(state(&f).pending_merges().len(), 1);
    assert_eq!(pjp(&f, "cancel").0, 0);
    assert!(state(&f).pending_merges().is_empty());
}

#[test]
fn cancel_picks_by_id_pr_or_owner() {
    let w = world();
    w.put(12, 'a');
    w.put(13, 'b');
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let g = w
        .fake_after(&f)
        .env("HC_TERMINAL_ID", "t2")
        .env("PJP_MQ_WORKER", "off");
    w.edit(12, |p| p.check = "PENDING");
    w.edit(13, |p| p.check = "PENDING");
    pjp(&f, &format!("submit merge 12 13 {R}"));
    pjp(&g, &format!("submit release --requires 12 {R}"));
    let id = state(&f).pending_releases()[0].id.clone();
    let (code, out, _) = pjp(&f, &format!("cancel {R} --id {id}"));
    assert!(code == 0 && out.contains(&id), "{out}");
    assert_eq!(state(&f).events.last().unwrap().kind, EventKind::Canceled);
    pjp(&f, &format!("cancel --pr 13 {R}"));
    let left = state(&f).pending_merges();
    assert_eq!(left.iter().map(|m| m.pr).collect::<Vec<_>>(), [12]);
    let (code, _, err) = pjp(&g, "cancel --mine");
    assert!(
        code == 1 && err.contains("待っている依頼が無い"),
        "ほかの会話の依頼は消さない: {err}"
    );
    assert_eq!(pjp(&f, "cancel --mine").0, 0);
    assert!(state(&f).pending_merges().is_empty());
    let (code, _, err) = pjp(&f, "cancel --mine --id x");
    assert!(code == 2 && err.contains("どれか 1 つ"), "{err}");
}

#[test]
fn pause_stops_and_resume_closes_the_breaker() {
    let w = world();
    w.put(12, 'a');
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let (_, out, _) = pjp(&f, &format!("pause {R} --reason 調べる"));
    assert!(out.contains("止めた"), "{out}");
    let (_, out, _) = pjp(&f, &format!("submit merge 12 {R}"));
    assert_eq!(state(&f).events.len(), 0, "{out}");
    let (_, out, _) = pjp(&f, &format!("status {R}"));
    assert!(
        out.contains("停止中 (pause): 調べる")
            && out.contains("解除: pjp mq resume owner/demo-repo"),
        "{out}"
    );
    let (_, compact, _) = pjp(&f, &format!("status {R} --compact"));
    assert!(compact.contains("止めてある (pause): 調べる"), "{compact}");
    let store = Store::open(&f).unwrap();
    let repo = store.repos().remove(0);
    repo.update_circuit(|c| c.merge_breaker.trip("x", at(0)))
        .unwrap();
    let (_, out, _) = pjp(&f, "resume --all");
    assert!(out.contains("遮断器も閉じた"), "{out}");
    let s = state(&f);
    assert!(!s.circuit.paused && !s.circuit.merge_breaker.open);
    assert_eq!(
        s.events.last().unwrap().kind,
        EventKind::MergeTurn,
        "続きを進める"
    );
}

#[test]
fn views_do_not_change_anything() {
    let w = world();
    w.put(12, 'a');
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let (_, out, _) = pjp(&f, "status");
    assert!(
        out.contains("○ 常駐: 停止中") && out.contains("待っている依頼は無い"),
        "{out}"
    );
    let (_, compact, _) = pjp(&f, "status --compact");
    assert!(
        compact.contains("常駐: 動いていない") && compact.contains("待っている依頼は無い"),
        "{compact}"
    );
    let (_, out, _) = pjp(&f, "log");
    assert!(out.contains("控えはまだ無い"), "{out}");
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
    let rec = crate::testutil::record(
        "i1",
        0,
        crate::testutil::caller("ABC-1", "t1"),
        crate::testutil::merge(12, 'a', DAY),
    );
    repo.append_intent(&rec).unwrap();
    // 次の 1 手を見るだけ
    let (code, out, _) = pjp(&f, &format!("tick --dry-run {R}"));
    assert!(code == 0 && out.contains("AcquireMergeLease"), "{out}");
    assert!(state(&f).events.is_empty() && state(&f).lease.is_none());
    pjp(&f, &format!("tick {R}"));
    let (_, out, _) = pjp(&f, "status");
    assert!(out.contains("1. ▶ 実行中  merge"), "{out}");
    assert!(
        out.contains("https://github.com/owner/demo-repo/pull/12"),
        "{out}"
    );
    let (_, compact, _) = pjp(&f, "status --compact");
    assert!(
        compact.contains("札: merge (#12 の merge の番 (ABC-1 (t1))"),
        "{compact}"
    );
    assert!(compact.contains("merge #12 (head aaaaaaa): "), "{compact}");
    let (_, out, _) = pjp(&f, "status --json");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["repos"][0]["pending_merges"][0]["pr"], 12);
    assert_eq!(
        v["repos"][0]["pending_merges"][0]["url"],
        "https://github.com/owner/demo-repo/pull/12"
    );
    assert_eq!(v["repos"][0]["lease_activity"]["kind"], "merge_pr");
    // 読む前は残っていて、--ack で読んだことになる
    let g = w.fake_after(&f).env("HC_TERMINAL_ID", "t1");
    let ev = repo.files.events(None).unwrap().0;
    assert_eq!(ev.len(), 1);
    let (_, out, _) = pjp(&g, "events");
    assert!(
        out.contains("[番]") && out.contains("→ ABC-1 (t1)"),
        "{out}"
    );
    let (_, out, _) = pjp(&g, "events --mine --all --json");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["events"][0]["code"], 31);
    let (code, _, err) = pjp(&g, "events --ack");
    assert!(code == 2 && err.contains("--mine"), "{err}");
    let (_, out, _) = pjp(&g, "log --tail 50");
    for want in ["lease-take", "event", "owner/demo-repo"] {
        assert!(out.contains(want), "{want}: {out}");
    }
    let (code, _, err) = pjp(&g, "log --date ../x");
    assert!(code == 2 && err.contains("YYYY-MM-DD"), "{err}");
    let newer = g.state().join("mq/repos/github.com/owner/newer");
    std::fs::create_dir_all(&newer).unwrap();
    std::fs::write(newer.join("intents.jsonl"), "{\"schema\":2}\n").unwrap();
    let (code, out, _) = pjp(&g, "status");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("┌─ owner/newer  [読めない]")
            && out.contains("✖ 読めない")
            && out.contains("1. ▶ 実行中  merge"),
        "{out}"
    );
    let (code, compact, _) = pjp(&g, "status --compact");
    assert_eq!(code, 0, "{compact}");
    assert!(
        compact.contains("owner/newer\n  !! 読めない") && compact.contains("merge #12"),
        "{compact}"
    );
    assert_eq!(pjp(&g, "status owner/newer").0, 2);
}

#[test]
fn status_tells_why_it_waits_without_a_misleading_time() {
    let w = world();
    w.put(12, 'a');
    w.put(30, 'f');
    w.edit(30, |p| p.files = vec!["VERSION".to_owned()]);
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    pjp(&f, &format!("submit merge 12 {R}"));
    let (_, out, _) = pjp(&f, "status");
    let line = out.lines().find(|l| l.contains("進めないわけ: ")).unwrap();
    assert!(line.contains("版上げ PR #30"), "{out}");
    // 時刻は見た時刻だけ (承認の期限を出すと、そこまで見直さないと読まれる)
    assert!(line.ends_with("(10:05 に見た)"), "{out}");
}

#[test]
fn unread_events_are_listed_until_acked() {
    let w = world();
    w.put(12, 'a');
    w.with(|s| s.terminals.remove("t1"));
    let f = w.fake().env("PJP_MQ_WORKER", "off");
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
    let rec = crate::testutil::record(
        "i1",
        0,
        crate::testutil::caller("ABC-1", "t1"),
        crate::testutil::merge(12, 'a', DAY),
    );
    repo.append_intent(&rec).unwrap();
    w.edit(12, |p| p.draft = true);
    pjp(&f, &format!("tick {R}"));
    // 端末が無くて送れなかった知らせは、同じチケットの新しい端末で読める
    w.terminal("t7", "ABC-1", "hub");
    let g = w.fake_after(&f).env("HC_TERMINAL_ID", "t7");
    for _ in 0..2 {
        let (_, out, _) = pjp(&g, "events --mine");
        assert!(
            out.contains("GitHub の決まりで merge できない: draft"),
            "{out}"
        );
    }
    pjp(&g, "events --mine --ack");
    assert!(pjp(&g, "events --mine").1.contains("知らせは無い"));
}

#[test]
fn doctor_reports_what_is_broken() {
    let w = world();
    let f = shell(&w, 1);
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        "OK gh の認証: github.com 通った",
        "merge.mode=delegate・release.strategy=ai",
        "まとめる待ち 60 秒",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }
    let path = f.config().join("mq.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "schema = 1\n[merge]\nmode = \"mechanical\"\n").unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert!(code == 0 && out.contains("使わない手元の値"), "{out}");
    std::fs::write(&path, "[merge]\n").unwrap();
    let (code, out, _) = pjp(&f, "doctor");
    assert!(code == 1 && out.contains("NG 手元の設定"), "{out}");
    let (code, out, _) = pjp(&w.fake().without("gh"), "doctor");
    assert!(code == 1 && out.contains("NG gh"), "{out}");
}

#[test]
fn global_defaults_apply_to_unconfigured_repo_and_doctor_shows_origins() {
    let w = world();
    w.put(12, 'a');
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let path = f.config().join("mq.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"
schema = 1

[[defaults]]
name = "owner-wide"
match = ["owner/*"]
[defaults.merge]
mode = "mechanical"
approval_ttl_seconds = 43200

[[defaults]]
name = "private-only"
match = ["owner/*"]
visibility = ["private"]
[defaults.release]
debounce_seconds = 180

[release]
max_hold_seconds = 1200
"#,
    )
    .unwrap();

    // doctor が .pjp/mq.toml 有無 (visibility・非 fork)・土台・除外ルール・由来・手元での厳格化をすべて表示する
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        "OK repo の .pjp/mq.toml: なし (visibility=public・非 fork)",
        "OK 設定の土台: 組み込み既定 + [[defaults]] #1 \"owner-wide\" (owner/*)",
        "OK 除外した既定ルール: [[defaults]] #2 \"private-only\" (owner/*): visibility=public が許可 (private) 外",
        "OK 効いている設定: merge.mode=mechanical・release.strategy=ai・まとめる待ち 60 秒 (上限 1200 秒)・承認の期限 43200 秒",
        "OK 項目の由来:",
        "merge.mode ← [[defaults]] #1 \"owner-wide\" (owner/*)",
        "release.max_hold_seconds ← 手元の全体の設定 (厳格化)",
        "OK 手元での厳格化: 手元の全体の設定: release.max_hold_seconds (900 → 1200)",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }

    // submit merge で --ttl 省略時に [[defaults]] の 43200 秒が使われ、未配置 repo でも機械 merge がそのまま通る
    let (code, out, err) = pjp(&f, &format!("submit merge 12 {R}"));
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("owner/demo-repo #12 を merge した"), "{out}");
    let rec = &state(&f).intents[0];
    match &rec.intent {
        Intent::Merge { expires_at, .. } => assert_eq!(*expires_at, at(43_200)),
        other => panic!("unexpected intent: {other:?}"),
    }

    // 空の .pjp/mq.toml や非 Blob は未配置にフォールバックせず NG になる
    w.with(|s| s.config = Some(String::new()));
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("NG repo の設定: .pjp/mq.toml の頭に schema = 1"),
        "{out}"
    );

    w.with(|s| {
        s.config = None;
        s.raw_config_json = Some(json!({"__typename": "Tree"}));
    });
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("NG repo の設定: .pjp/mq.toml が通常のファイル (Blob)"),
        "{out}"
    );
}

#[test]
fn doctor_displays_allowed_pr_authors_and_tightening() {
    let w = world();
    let f = shell(&w, 1);
    let path = f.config().join("mq.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"
schema = 1
[merge]
allowed_pr_authors = ["example-user", "extra-user"]
[release]
allowed_pr_authors = ["example-user"]
"#,
    )
    .unwrap();
    w.with(|s| {
        s.config = Some(
            r#"
schema = 1
[merge]
mode = "mechanical"
allowed_pr_authors = ["example-user", "other-user"]
[release]
strategy = "bump-pr"
"#
            .to_owned(),
        );
    });

    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        "OK PR 作成者の制限: merge=example-user・release=example-user",
        "merge.allowed_pr_authors ← 手元の全体の設定 (厳格化)",
        "release.allowed_pr_authors ← 手元の全体の設定 (厳格化)",
        "OK 手元での厳格化: 手元の全体の設定: merge.allowed_pr_authors (2 件 → 1 件)",
        "OK 手元での厳格化: 手元の全体の設定: release.allowed_pr_authors (無制限 → 1 件 (example-user))",
        "OK 使わない手元の値: 手元の全体の設定の merge.allowed_pr_authors は使わない",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }

    // 積集合が空になった場合は「全員拒否 ([])」と表示される
    std::fs::write(
        &path,
        "schema = 1\n[merge]\nallowed_pr_authors = [\"outsider\"]\n",
    )
    .unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("OK PR 作成者の制限: merge=全員拒否 ([])・release=制限なし"),
        "{out}"
    );
}

#[test]
fn doctor_reports_release_worker_hub_toml_and_missing_warnings() {
    let w = world();
    let f = shell(&w, 1);
    let mq_path = f.config().join("mq.toml");
    let hub_path = f.config().join("hub.toml");
    std::fs::create_dir_all(mq_path.parent().unwrap()).unwrap();

    // 1. worker.enabled = true で cli がどこにも無く、使える CLI も無い → NG
    w.with(|s| {
        s.config = Some(
            "schema = 1\n[release]\nstrategy = \"bump-pr\"\n[release.worker]\nenabled = true\n"
                .to_owned(),
        );
    });
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 1, "{out}");
    for want in [
        "OK hub.toml: なし (未設定)",
        "NG 使える CLI: claude: 無い・agy: 無い・codex: 無い → どれも使えない",
        "NG release 専用ワーカー: on・backend=auto (hc)・cli=使えるものが無い",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }

    // 2. Stage 2 mq.toml に cli = "agy" のみ設定 → 既定のレベルから引いたものと、そのわけ
    std::fs::write(&mq_path, "schema = 1\n[release.worker]\ncli = \"agy\"\n").unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("OK release 専用ワーカー: on・backend=auto (hc)・cli=agy (手元の全体の設定 (厳格化))・level=L2 (既定)・model=gemini-4-neon-high (level=L2 から、対応表で引いた)・effort=high (level=L2 から、対応表で引いた)・daily_limit=3"),
        "{out}"
    );

    // 2b. level を書いたら、どこの設定の level かが出る。既定より高い手元の level は、使わないわけと書く所
    w.clis(Some(true), None, None);
    std::fs::write(
        &mq_path,
        "schema = 1\n[release.worker]\ncli = \"claude\"\nlevel = \"L1\"\n",
    )
    .unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        "・level=L1 (手元の全体の設定 (厳格化))・model=claude-opus-5-6 (level=L1 から、対応表で引いた)・effort=medium (level=L1 から、対応表で引いた)・",
        "release.worker.level ← 手元の全体の設定 (厳格化)",
        "OK 手元での厳格化: 手元の全体の設定: release.worker.level (未指定 → L1)",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }
    std::fs::write(
        &mq_path,
        "schema = 1\n[release.worker]\ncli = \"claude\"\nlevel = \"L3\"\n",
    )
    .unwrap();
    let (_, out, _) = pjp(&f, &format!("doctor {R}"));
    for want in [
        "・level=L2 (既定)・",
        "OK 使わない手元の値: 手元の全体の設定の release.worker.level は使わない (既定の L2 より高い。上げるなら、repo の .pjp/mq.toml か mq.host.toml に書く)",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }
    std::fs::write(&mq_path, "schema = 1\n[release.worker]\ncli = \"agy\"\n").unwrap();

    // 3. hub.toml に [child.agy] model・default_effort と [child].max_effort を設定 → OK で由来・キャップを表示
    std::fs::write(
        &hub_path,
        r#"
[child]
max_effort = "high"

[child.agy]
model = "gemini-4-neon-xhigh"
default_effort = "xhigh"
"#,
    )
    .unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        "OK hub.toml: 読めた",
        "OK release 専用ワーカー: on・backend=auto (hc)・cli=agy (手元の全体の設定 (厳格化))・model=gemini-4-neon-xhigh (hub.toml の [child.agy].model)・effort=high (hub.toml の [child].max_effort (high) で上限キャップ (元: xhigh))・daily_limit=3",
        "release.worker.cli ← 手元の全体の設定 (厳格化)",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }

    // 4. Stage 2 mq.toml で model = "default" + repo で effort = "max" (hub.toml なし) → agy の max→xhigh 丸めと origin_summary 表示
    std::fs::remove_file(&hub_path).unwrap();
    std::fs::write(
        &mq_path,
        "schema = 1\n[release.worker]\ncli = \"agy\"\nmodel = \"default\"\n",
    )
    .unwrap();
    w.with(|s| {
        s.config = Some(
            "schema = 1\n[release]\nstrategy = \"bump-pr\"\n[release.worker]\nenabled = true\neffort = \"max\"\n"
                .to_owned(),
        );
    });
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        "OK release 専用ワーカー: on・backend=auto (hc)・cli=agy (手元の全体の設定 (厳格化))・model=default (CLI 既定モデル・手元の全体の設定 (厳格化))・effort=xhigh (max から CLI 制約で丸め・.pjp/mq.toml)・daily_limit=3",
        "release.worker.model ← 手元の全体の設定 (厳格化)",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }

    // 5. hub.toml 構文エラー時は NG
    std::fs::write(&hub_path, "[child\nbroken").unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("NG hub.toml:"), "{out}");
    assert!(
        out.contains(
            "NG release 専用ワーカー: on・backend=auto (hc)・hub.toml エラーのため解決不可"
        ),
        "{out}"
    );
    // 既定のワーカー起動ディレクトリも doctor に表示される
    let expected_default_dir = f.state().join("mq").join("worker").display().to_string();
    assert!(
        out.contains(&format!("dir={expected_default_dir} (既定)")),
        "{out}"
    );

    // 6. 手元 mq.toml で [release.worker].dir を上書きすると解決済み dir と由来が doctor に表示される
    std::fs::remove_file(&hub_path).unwrap();
    let custom_dir = f.state().parent().unwrap().join("custom-mq-worker");
    std::fs::write(
        &mq_path,
        format!(
            "schema = 1\n[release.worker]\ncli = \"agy\"\nmodel = \"default\"\ndir = {:?}\n",
            custom_dir.display().to_string()
        ),
    )
    .unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!(
            "dir={} (手元の全体の設定 (厳格化))",
            custom_dir.display()
        )),
        "{out}"
    );
    assert!(
        out.contains("release.worker.dir ← 手元の全体の設定 (厳格化)"),
        "{out}"
    );

    // 7. リモート machine 指定時はリモート側展開の案内を doctor に表示する
    std::fs::write(
        &mq_path,
        "schema = 1\n[release.worker]\ncli = \"agy\"\nmodel = \"default\"\nmachine = \"box-a\"\ndir = \"~/remote-mq\"\n",
    )
    .unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("dir=~/remote-mq (手元の全体の設定 (厳格化)・リモート側で展開)"),
        "{out}"
    );
}

#[test]
fn doctor_shows_the_host_file_and_the_search() {
    let w = world();
    let f = shell(&w, 1);
    std::fs::create_dir_all(f.config()).unwrap();
    let host_path = f.config().join("mq.host.toml");
    let worker = |enabled: bool| {
        w.with(|s| {
            s.config = Some(format!(
                "schema = 1\n[release]\nstrategy = \"bump-pr\"\n[release.worker]\nenabled = {enabled}\n"
            ));
        });
    };
    worker(true);

    // どこにも cli が無い → 使える CLI を探し、起こすものと由来を出す
    w.clis(Some(false), Some(true), None);
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        "OK ホスト別の設定: なし",
        "OK 使える CLI: claude: 未ログイン・agy: 使える・codex: 無い → agy で起こす",
        "OK release 専用ワーカー: on・backend=auto (hc)・cli=agy (自動で探した)・level=L2 (既定)・model=gemini-4-neon-high (level=L2 から、対応表で引いた)・effort=high (level=L2 から、対応表で引いた)・",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }
    // 探せない (そのマシンに届かないなど) → わけを出す
    w.with(|s| s.hc_exec_error = Some("no route to host".to_owned()));
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("NG 使える CLI: 探せない (") && out.contains("no route to host"),
        "{out}"
    );
    // ワーカーを使わない repo では探さない
    worker(false);
    let before = w.with(|s| s.hc_exec_calls.len());
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        !out.contains("使える CLI")
            && out.contains("cli=自動で探す (claude → agy → codex の順に、ログイン済みの最初の 1 つ)・claude なら account=default (既定)・level=L2 (既定)・model=claude-opus-5-6 (level=L2 から、対応表で引いた)・"),
        "{out}"
    );

    // このホストだけの値があれば、中身と由来を出し、探さない。claude なら、起こせるかだけを見る
    worker(true);
    w.with(|s| s.hc_exec_error = None);
    std::fs::write(&host_path, crate::model::HOST_CONFIG_SAMPLE).unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        "OK ホスト別の設定: cli=claude・model=claude-opus-5-6・effort=high (dotfiles がホストの値から配ったもの)",
        "OK 指定した CLI: claude: 入っている (ログインは確かめていない)\n",
        "cli=claude (このホストの設定 (mq.host.toml))・account=default (既定)・model=claude-opus-5-6 (このホストの設定 (mq.host.toml))・effort=high (このホストの設定 (mq.host.toml))",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }
    assert!(!out.contains("使える CLI"), "{out}");
    assert_eq!(w.with(|s| s.hc_exec_calls.len()), before + 1);

    // 手で書いたもの・壊れたもの
    std::fs::write(
        &host_path,
        "schema = 1\n[release.worker]\ncli = \"agy\"\nmodel = \"default\"\neffort = \"low\"\n",
    )
    .unwrap();
    let (_, out, _) = pjp(&f, "doctor");
    assert!(
        out.contains("OK ホスト別の設定: cli=agy・model=default・effort=low (手で書いたもの)"),
        "{out}"
    );
    for (body, want) in [
        ("cli = \"codex\"\n", "cli=codex (手で書いたもの)"),
        (
            "cli = \"codex\"\nlevel = \"L3\"\n",
            "cli=codex・level=L3 (手で書いたもの)",
        ),
    ] {
        std::fs::write(&host_path, format!("schema = 1\n[release.worker]\n{body}")).unwrap();
        let (_, out, _) = pjp(&f, "doctor");
        assert!(
            out.contains(&format!("OK ホスト別の設定: {want}\n")),
            "{out}"
        );
    }
    std::fs::write(&host_path, "schema = 1\n").unwrap();
    let (code, out, _) = pjp(&f, "doctor");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("NG 手元の設定: ") && out.contains("mq.host.toml"),
        "{out}"
    );
}

#[test]
fn doctor_shows_the_account_and_checks_the_given_claude() {
    const HOST: &str = "このホストの設定 (mq.host.toml)";
    let w = world();
    let f = shell(&w, 1);
    std::fs::create_dir_all(f.config()).unwrap();
    let local = |name: &str, body: &str| {
        let text = format!("schema = 1\n[release.worker]\n{body}");
        std::fs::write(f.config().join(name), text).unwrap();
    };
    let repo = |more: &str| {
        w.with(|s| {
            s.config = Some(format!(
                "schema = 1\n[release]\nstrategy = \"bump-pr\"\n[release.worker]\n{more}"
            ));
        });
    };
    let doctor = |want: u8, has: &[&str], lacks: &[&str]| {
        let (code, out, _) = pjp(&f, &format!("doctor {R}"));
        assert_eq!(code, want, "{out}");
        for text in has {
            assert!(out.contains(text), "{text}: {out}");
        }
        for text in lacks {
            assert!(!out.contains(text), "{text}: {out}");
        }
    };
    repo("enabled = true\n");
    w.clis(Some(true), Some(true), None);
    w.account("work", true);

    // 指定した claude: アカウントと由来と、起こせるか
    local("mq.host.toml", "cli = \"claude\"\naccount = \"work\"\n");
    doctor(
        0,
        &[
            "OK ホスト別の設定: cli=claude・account=work (手で書いたもの)\n",
            "OK 指定した CLI: claude (account=work): 使える\n",
            &format!("cli=claude ({HOST})・account=work ({HOST})・level=L2 (既定)・"),
            &format!("release.worker.account ← {HOST}"),
        ],
        &["使える CLI", "使わない手元の値"],
    );
    w.account("work", false);
    doctor(
        1,
        &[
            "NG 指定した CLI: claude (account=work): 未ログイン → 起こせない (release の依頼は、元の会話へ返す。手は、ワーカーを起こすマシンの claude-account check work で出る)\n",
        ],
        &[],
    );
    // 手は、わけごとに違う (claude-account check は「使える」と答えることがある)
    w.account_off_path("tok");
    local("mq.host.toml", "cli = \"claude\"\naccount = \"tok\"\n");
    doctor(
        1,
        &[
            "NG 指定した CLI: claude (account=tok): 使えない (claude-tok が hc の core の PATH に無い",
            "hc server restart --fresh",
            "→ 起こせない (release の依頼は、元の会話へ返す)\n",
        ],
        &["claude-account check tok"],
    );
    local("mq.host.toml", "cli = \"claude\"\naccount = \"nobody\"\n");
    doctor(
        1,
        &[
            "NG 指定した CLI: claude (account=nobody): 無い → 起こせない (",
            "claude-account check nobody で出る (claude-account も無ければ、dotfiles を新しくする)",
        ],
        &[],
    );
    // 書いていなければ素の claude
    local("mq.host.toml", "cli = \"claude\"\n");
    doctor(
        0,
        &[
            "OK 指定した CLI: claude: 使える\n",
            &format!("cli=claude ({HOST})・account=default (既定)・"),
        ],
        &["release.worker.account"],
    );
    w.clis(None, Some(true), None);
    doctor(
        1,
        &[
            "NG 指定した CLI: claude: 無い → 起こせない (release の依頼は、元の会話へ返す。手は、ワーカーを起こすマシンに Claude Code を入れる)\n",
        ],
        &["claude-account check"],
    );
    w.with(|s| s.hc_exec_error = Some("no route to host".to_owned()));
    doctor(
        1,
        &["NG 指定した CLI: 確かめられない (", "no route to host"],
        &[],
    );
    w.with(|s| s.hc_exec_error = None);

    // 起こす CLI が claude でなければ、使わないわけを出す (指定・hub.toml・自動で探した)
    let unused = |from: &str, cli: &str| {
        format!(
            "OK 使わない手元の値: {from}の release.worker.account は使わない (起こす CLI が {cli}。アカウントは claude だけのもの)\n"
        )
    };
    local("mq.host.toml", "cli = \"agy\"\naccount = \"work\"\n");
    doctor(
        0,
        &[&unused(HOST, "agy")],
        &["account=work (このホスト", "指定した CLI"],
    );
    std::fs::remove_file(f.config().join("mq.host.toml")).unwrap();
    local("mq.toml", "account = \"work\"\n");
    let hub = f.config().join("hub.toml");
    std::fs::write(&hub, "[child]\ndefault_cli = \"codex\"\n").unwrap();
    doctor(0, &[&unused("手元の全体の設定", "codex")], &[]);
    std::fs::remove_file(&hub).unwrap();
    w.clis(Some(true), Some(true), None);
    doctor(
        0,
        &[
            "OK 使える CLI: claude (account=work): 未ログイン・agy: 使える・codex: 無い → agy で起こす",
            &unused("手元の全体の設定", "agy"),
        ],
        &[],
    );
    w.account("work", true);
    doctor(
        0,
        &[
            "→ claude で起こす",
            "cli=claude (自動で探した)・account=work (手元の全体の設定)・",
        ],
        &["使わない手元の値"],
    );

    // [[defaults]] の account は、.pjp/mq.toml のある repo でも効く。土台の行にも、それだけを使うと出す
    std::fs::write(
        f.config().join("mq.toml"),
        "schema = 1\n[[defaults]]\nmatch = [\"owner/*\"]\n[defaults.release.worker]\naccount = \"work\"\n",
    )
    .unwrap();
    doctor(
        0,
        &[
            "cli=claude (自動で探した)・account=work ([[defaults]] #1 (owner/*))・",
            "OK 設定の土台: repo の .pjp/mq.toml (不適用: [[defaults]] #1 (owner/*) [repo に .pjp/mq.toml があるため、release.worker.account のほかは使わない])",
        ],
        &["使わない手元の値"],
    );
    local("mq.toml", "account = \"work\"\n");

    // ワーカーを使わない repo では、確かめずに、claude で起こすときの値を見せる
    let before = w.with(|s| s.hc_exec_calls.len());
    repo("enabled = false\n");
    doctor(
        0,
        &["・claude なら account=work (手元の全体の設定)・level=L2 (既定)・"],
        &["使わない手元の値"],
    );
    assert_eq!(w.with(|s| s.hc_exec_calls.len()), before);

    // Orca ではアカウントを選べない
    repo("enabled = true\nbackend = \"orca\"\n");
    doctor(
        1,
        &[
            "NG release 専用ワーカー: on・backend=orca・cli=claude (Orca 固定)・account=work (警告: Orca ではアカウントを選べないため起動時は escalated)・",
        ],
        &["使わない手元の値"],
    );
    repo("enabled = true\nbackend = \"orca\"\ncli = \"agy\"\n");
    doctor(
        1,
        &["cli=agy (警告: Orca は claude のみ対応のため起動時は escalated)・"],
        &[],
    );
}

#[test]
fn doctor_auto_backend_prefers_hc_and_uses_orca_only_without_hc() {
    let w = world();
    let f = w
        .fake()
        .env("ORCA_WORKTREE_ID", "r0::/w/o")
        .env("PJP_MQ_WORKER", "off");
    std::fs::create_dir_all(f.config()).unwrap();
    let repo = |more: &str| {
        w.with(|s| {
            s.config = Some(format!(
                "schema = 1\n[release]\nstrategy = \"bump-pr\"\n[release.worker]\n{more}"
            ));
        });
    };
    w.clis(Some(true), Some(true), None);
    w.account("work", true);

    // 1. Orca 端末内 + backend = auto + hc あり + cli 未指定 (claude 互換) でも常に hc を選ぶ
    std::fs::write(f.config().join("mq.toml"), "schema = 1\n").unwrap();
    repo("enabled = true\n");
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("OK release 専用ワーカー: on・backend=auto (hc)・cli=claude (自動で探した)・"),
        "{out}"
    );
    assert!(!out.contains("フォールバック"), "{out}");
    assert!(!out.contains("起動時は escalated"), "{out}");

    // 2. Orca 端末内 + backend = auto + 手元 mq.toml に cli = agy + hc あり → auto (hc) で OK
    std::fs::write(
        f.config().join("mq.toml"),
        "schema = 1\n[release.worker]\ncli = \"agy\"\n",
    )
    .unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("OK release 専用ワーカー: on・backend=auto (hc)・cli=agy "),
        "{out}"
    );
    assert!(!out.contains("フォールバック"), "{out}");
    assert!(!out.contains("起動時は escalated"), "{out}");

    // 3. Orca 端末内 + backend = auto + account = work + hc あり → auto (hc) で OK (claude-work を確認)
    std::fs::write(
        f.config().join("mq.toml"),
        "schema = 1\n[release.worker]\naccount = \"work\"\n",
    )
    .unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("OK release 専用ワーカー: on・backend=auto (hc)・cli=claude (自動で探した)・account=work "),
        "{out}"
    );
    assert!(!out.contains("フォールバック"), "{out}");
    assert!(!out.contains("起動時は escalated"), "{out}");

    // 4. hc 不在の Orca 端末内 + backend = auto + cli 未指定 → auto (orca) で OK
    let f_no_hc = w
        .fake()
        .env("ORCA_WORKTREE_ID", "r0::/w/o")
        .env("PJP_MQ_WORKER", "off")
        .without("hc");
    std::fs::create_dir_all(f_no_hc.config()).unwrap();
    std::fs::write(f_no_hc.config().join("mq.toml"), "schema = 1\n").unwrap();
    let (code, out, _) = pjp(&f_no_hc, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("OK release 専用ワーカー: on・backend=auto (orca)・cli=claude (Orca 固定)・"),
        "{out}"
    );

    // 5. hc 不在の Orca 端末内 + backend = auto + cli = agy → auto (orca) で NG (escalated 警告)
    std::fs::write(
        f_no_hc.config().join("mq.toml"),
        "schema = 1\n[release.worker]\ncli = \"agy\"\n",
    )
    .unwrap();
    let (code, out, _) = pjp(&f_no_hc, &format!("doctor {R}"));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("NG release 専用ワーカー: on・backend=auto (orca)・cli=agy (警告: Orca は claude のみ対応のため起動時は escalated)・"),
        "{out}"
    );

    // 6. 明示 backend = "orca" + cli = agy は hc があっても Orca のまま NG
    std::fs::write(
        f.config().join("mq.toml"),
        "schema = 1\n[release.worker]\ncli = \"agy\"\n",
    )
    .unwrap();
    repo("enabled = true\nbackend = \"orca\"\n");
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("NG release 専用ワーカー: on・backend=orca・cli=agy (警告: Orca は claude のみ対応のため起動時は escalated)・"),
        "{out}"
    );

    // 7. 明示 backend = "orca" + cli 未指定は hc があっても Orca で OK
    std::fs::write(f.config().join("mq.toml"), "schema = 1\n").unwrap();
    let (code, out, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("OK release 専用ワーカー: on・backend=orca・cli=claude (Orca 固定)・"),
        "{out}"
    );
}

#[test]
fn help_names_every_command_and_code() {
    let f = Fake::quiet();
    for line in ["", "--help", "submit --help", "lease acquire -h"] {
        let (code, out, _) = pjp(&f, line);
        assert_eq!(code, 0, "{line}");
        for want in [
            "submit merge",
            "submit release",
            "wait",
            "status",
            "events",
            "flush",
            "cancel",
            "lease acquire",
            "lease renew",
            "lease release",
            "tick",
            "pause",
            "resume",
            "doctor",
            "log",
        ] {
            assert!(out.contains(&format!("pjp mq {want}")), "{want}");
        }
    }
    // 終了コードの説明は、実際の番号と同じ
    use crate::model::wait_code as c;
    let text = USAGE.replace("\n         ", "");
    for (code, what) in [
        (c::NEEDS_FIX, "PR を直す"),
        (c::STALE_APPROVAL, "承認の後に head が替わった"),
        (c::BLOCKED, "GitHub の決まりで進めない"),
        (c::ESCALATED, "人の判断が要る"),
        (c::CLOSED, "依頼が終わった"),
        (c::RELEASE_TURN, "この会話が release する番"),
        (c::MERGE_TURN, "この会話が merge する番"),
        (c::TIMEOUT, "時間切れ"),
    ] {
        assert!(text.contains(&format!("{code} {what}")), "{code} {what}");
    }
    // 既定の長さも
    assert!(text.contains(&format!("時間は {WAIT_SECS} 秒")));
    assert!(
        text.contains("release 専用ワーカーの日次起動カウンタもリセットする"),
        "{text}"
    );
    let ttl = |p: LeasePurpose| format!("{} {} 秒", p.name(), p.default_ttl());
    assert!(text.contains(&ttl(LeasePurpose::Merge)) && text.contains(&ttl(LeasePurpose::Release)));
    let (_, out, _) = pjp(&f, "--version");
    assert!(out.starts_with(&format!("pjp-mq {VERSION}\nkey=")), "{out}");
}

fn pjp_tty(f: &Fake, args: &[&str], is_tty: bool) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = main_with_tty(f, &args, is_tty, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn status_rich_displays_ordered_queue_ci_urls_progress_and_options() {
    use crate::model::{Lease, LeasePurpose, WorkerLeaseRecord};
    let w = world();
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let store = Store::open(&f).unwrap();
    let active_repo = store.repo(&RepoKey::parse("example/demo").unwrap());
    let idle_repo = store.repo(&RepoKey::parse("example/idle-app").unwrap());
    std::fs::create_dir_all(&idle_repo.files.dir).unwrap();

    // 1. 実行中の mq-worker release 札 (r0 をカバー、残り 44 分) + 待機中の now release + merge + train release
    active_repo
        .append_intent(&crate::testutil::record(
            "r0",
            0,
            crate::testutil::caller("ABC-1", "t1"),
            crate::testutil::release(&[10], ReleaseMode::Train, DAY),
        ))
        .unwrap();
    active_repo
        .append_intent(&crate::testutil::record(
            "m12",
            10,
            crate::testutil::caller("ABC-1", "t1"),
            crate::testutil::merge(12, 'a', DAY),
        ))
        .unwrap();
    active_repo
        .append_intent(&crate::testutil::record(
            "m13",
            20,
            crate::testutil::caller("ABC-2", "t2"),
            crate::testutil::merge(13, 'b', DAY),
        ))
        .unwrap();
    active_repo
        .append_intent(&crate::testutil::record(
            "r_now",
            25,
            crate::testutil::caller("ABC-2", "t2"),
            crate::testutil::release(&[11], ReleaseMode::Now, DAY),
        ))
        .unwrap();
    active_repo
        .append_intent(&crate::testutil::record(
            "r_train",
            30,
            crate::testutil::caller("ABC-2", "t2"),
            crate::testutil::release(&[12, 13], ReleaseMode::Train, DAY),
        ))
        .unwrap();

    let lease = Lease {
        owner: "mq-worker:host-a/t99".to_owned(),
        purpose: LeasePurpose::Release,
        acquired_at: at(0),
        expires_at: at(3600),
        reason: "版上げ PR 作成".to_owned(),
        intent_ids: vec!["r0".to_owned()],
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
            spawned_at: at(0),
        }),
    };
    assert!(
        active_repo
            .take_lease(lease.clone(), at(0))
            .unwrap()
            .is_ok()
    );

    // 時刻を 16 分進める (残り 44 分 / 60 分 = 73% → 7 マス)
    f.advance(16 * 60);
    let view_json = json!({
        "schema": 1,
        "updated_at": iso(at(16 * 60)),
        "repo": "github.com/example/demo",
        "paused": false,
        "lease": lease.to_json(),
        "lease_activity": {
            "kind": "bump_pr",
            "summary": "版上げ PR の CI 実行中",
            "pr": 30,
            "title": "chore(release): v1.2.0 へ版上げ",
            "url": "https://github.com/example/demo/pull/30",
            "is_draft": false,
            "conflicting": false,
            "checks": {
                "pass": 5,
                "pending": 1,
                "fail": 0,
                "pending_names": ["ci / test-suite"],
                "failed_names": []
            },
            "workflow": null,
            "workflow_status": null,
            "tag": null,
            "require_prs": []
        },
        "pending_merges": [
            {
                "pr": 12,
                "url": "https://github.com/example/demo/pull/12",
                "title": "feat: add alpha",
                "head": sha('a'),
                "state": "版上げ PR #30 が開いている",
                "checks": {"pass": 4, "pending": 0, "fail": 0, "pending_names": [], "failed_names": []},
                "approved_at": iso(at(10)),
                "expires_at": iso(at(DAY)),
                "intent_ids": ["m12"],
                "callers": ["ABC-1 (t1)"]
            },
            {
                "pr": 13,
                "url": "https://github.com/example/demo/pull/13",
                "title": "fix: beta",
                "head": sha('b'),
                "state": "check を待つ (ci / lint)",
                "checks": {"pass": 2, "pending": 1, "fail": 0, "pending_names": ["ci / lint"], "failed_names": []},
                "approved_at": iso(at(20)),
                "expires_at": iso(at(DAY)),
                "intent_ids": ["m13"],
                "callers": ["ABC-2 (t2)"]
            }
        ],
        "pending_releases": [
            {
                "intent_id": "r0",
                "mode": "train",
                "requires": [10],
                "require_prs": [{"number": 10, "title": "feat: base", "url": "https://github.com/example/demo/pull/10"}],
                "state": "release の札がある",
                "approved_at": iso(at(0)),
                "expires_at": iso(at(DAY)),
                "caller": "ABC-1 (t1)"
            },
            {
                "intent_id": "r_now",
                "mode": "now",
                "requires": [11],
                "require_prs": [{"number": 11, "title": "fix: hotfix", "url": "https://github.com/example/demo/pull/11"}],
                "state": "release の札がある",
                "approved_at": iso(at(25)),
                "expires_at": iso(at(DAY)),
                "caller": "ABC-2 (t2)"
            },
            {
                "intent_id": "r_train",
                "mode": "train",
                "requires": [12, 13],
                "require_prs": [
                    {"number": 12, "title": "feat: add alpha", "url": "https://github.com/example/demo/pull/12"},
                    {"number": 13, "title": "fix: beta", "url": "https://github.com/example/demo/pull/13"}
                ],
                "state": "#12・#13 の merge を待つ",
                "approved_at": iso(at(30)),
                "expires_at": iso(at(DAY)),
                "caller": "ABC-2 (t2)"
            }
        ],
        "waiting_reason": "release の札がある",
        "next_eval_at": iso(at(3600))
    });
    std::fs::write(
        active_repo.files.dir.join("view.json"),
        serde_json::to_string_pretty(&view_json).unwrap(),
    )
    .unwrap();

    // 既定 (リッチ表示・非 TTY)
    let (code, out, err) = pjp(&f, "status");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.contains('\x1b'), "非 TTY で ANSI 色を出さない:\n{out}");
    for want in [
        "○ 常駐: 停止中",
        "(active 1 / idle 1)",
        "┌─ example/demo  [実行中: release]",
        "[キュー (実行順)]",
        "1. ▶ 実行中  release [mq-worker]  (mq-worker:host-a/t99)",
        "札の残り: [███████░░░] 残り 44m (11:05 まで)",
        "作業: 版上げ PR #30 「chore(release): v1.2.0 へ版上げ」",
        "│      https://github.com/example/demo/pull/30",
        "CI: ⏳ 実行中 (pass 5 / pending 1: ci / test-suite)",
        "2. ⏸ release #11  [単独]  ← 1 の完了待ち",
        "│      https://github.com/example/demo/pull/11",
        "3. ⏸ merge #12 「feat: add alpha」  ← 1 の完了待ち",
        "│      https://github.com/example/demo/pull/12",
        "CI: ✅ 全通過 (pass 4)",
        "4. ⏳ merge #13 「fix: beta」  ← 1 の完了待ち",
        "│      https://github.com/example/demo/pull/13",
        "5. ⏸ release #12・#13  [まとめる]  ← 3・4 の merge 待ち",
        "idle (1): example/idle-app",
    ] {
        assert!(out.contains(want), "missing {want:?} in:\n{out}");
    }
    // 札がカバーしている r0 (#10) は待機リストに重複して出ない
    assert!(!out.contains("release #10"), "札と重複させない:\n{out}");
    // 順番の検証 (1 → 2 → 3 → 4 → 5)
    let p1 = out.find("1. ▶ 実行中").unwrap();
    let p2 = out.find("2. ⏸ release #11").unwrap();
    let p3 = out.find("3. ⏸ merge #12").unwrap();
    let p4 = out.find("4. ⏳ merge #13").unwrap();
    let p5 = out.find("5. ⏸ release #12・#13").unwrap();
    assert!(p1 < p2 && p2 < p3 && p3 < p4 && p4 < p5, "{out}");

    // --all では idle repo も展開される
    let (code, all_out, _) = pjp(&f, "status --all");
    assert_eq!(code, 0);
    assert!(
        all_out.contains("┌─ example/idle-app  [idle]") && all_out.contains("待っている依頼は無い"),
        "{all_out}"
    );
    assert!(!all_out.contains("idle (1):"), "{all_out}");

    // repo を名指しすれば idle でも展開される
    let (code, one_out, _) = pjp(&f, "status example/idle-app");
    assert_eq!(code, 0);
    assert!(one_out.contains("┌─ example/idle-app  [idle]"), "{one_out}");

    // --compact は従来の簡潔出力
    let (code, compact, _) = pjp(&f, "status --compact");
    assert_eq!(code, 0);
    assert!(
        compact.contains("常駐: 動いていない")
            && compact.contains("札: release (版上げ PR 作成")
            && compact.contains("merge #12 (head aaaaaaa)"),
        "{compact}"
    );
    assert!(!compact.contains("┌─"), "{compact}");

    // --json は拡張フィールドを含み既存キーを維持
    let (code, json_out, _) = pjp(&f, "status --json");
    assert_eq!(code, 0);
    let parsed: Value = serde_json::from_str(json_out.trim()).unwrap();
    let demo = parsed["repos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["repo"] == "github.com/example/demo")
        .unwrap();
    assert_eq!(demo["lease_activity"]["kind"], "bump_pr");
    assert_eq!(demo["lease_activity"]["pr"], 30);
    assert_eq!(demo["lease_activity"]["checks"]["pending"], 1);
    assert_eq!(
        demo["pending_merges"][0]["url"],
        "https://github.com/example/demo/pull/12"
    );
    assert_eq!(demo["pending_merges"][0]["title"], "feat: add alpha");
    assert_eq!(demo["pending_merges"][0]["checks"]["pass"], 4);
    assert_eq!(
        demo["pending_releases"][2]["require_prs"][0]["url"],
        "https://github.com/example/demo/pull/12"
    );

    // --json と --compact の併用はエラー (exit 2)
    let (code, _, err) = pjp(&f, "status --json --compact");
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("--json と --compact"), "{err}");

    // TTY と NO_COLOR の制御
    let (_, tty_out, _) = pjp_tty(&f, &["status"], true);
    assert!(
        tty_out.contains('\x1b'),
        "TTY かつ NO_COLOR 未設定なら色付き"
    );
    // URL 行には ANSI コードを混ぜない (どの端末でもクリック・コピー可能)
    let url_line = tty_out
        .lines()
        .find(|l| l.contains("https://github.com/example/demo/pull/30"))
        .unwrap();
    assert!(
        url_line.ends_with("https://github.com/example/demo/pull/30"),
        "{url_line:?}"
    );
    let f_empty_nc = w.fake_after(&f).env("NO_COLOR", "");
    let (_, tty_empty_nc, _) = pjp_tty(&f_empty_nc, &["status"], true);
    assert!(tty_empty_nc.contains('\x1b'), "NO_COLOR 空文字は色あり");
    let f_nc = w.fake_after(&f).env("NO_COLOR", "1");
    let (_, tty_nc, _) = pjp_tty(&f_nc, &["status"], true);
    assert!(
        !tty_nc.contains('\x1b'),
        "NO_COLOR=1 では色を出さない:\n{tty_nc}"
    );
}

#[test]
fn status_rich_handles_legacy_view_json_and_special_states() {
    use crate::model::{Lease, LeasePurpose};
    let w = world();
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&RepoKey::parse("example/legacy").unwrap());

    // 1. 新フィールドが一切無い古い view.json でもフォールバック表示できる
    repo.append_intent(&crate::testutil::record(
        "m1",
        0,
        crate::testutil::caller("ABC-1", "t1"),
        crate::testutil::merge(5, 'a', DAY),
    ))
    .unwrap();
    repo.append_intent(&crate::testutil::record(
        "r1",
        5,
        crate::testutil::caller("ABC-1", "t1"),
        crate::testutil::release(&[5], ReleaseMode::Train, DAY),
    ))
    .unwrap();
    let lease = Lease {
        owner: "hc:host-a/t1".to_owned(),
        purpose: LeasePurpose::Merge,
        acquired_at: at(0),
        expires_at: at(900),
        reason: "#5 の merge の番".to_owned(),
        intent_ids: vec!["m1".to_owned()],
        dispatch: None,
        worker: None,
    };
    assert!(repo.take_lease(lease.clone(), at(0)).unwrap().is_ok());
    let legacy_view = json!({
        "schema": 1,
        "updated_at": iso(at(0)),
        "repo": "github.com/example/legacy",
        "paused": false,
        "lease": lease.to_json(),
        "pending_merges": [{
            "pr": 5,
            "head": sha('a'),
            "state": "進められる",
            "approved_at": iso(at(0)),
            "expires_at": iso(at(DAY)),
            "intent_ids": ["m1"],
            "callers": ["ABC-1 (t1)"]
        }],
        "pending_releases": [{
            "intent_id": "r1",
            "mode": "train",
            "requires": [5],
            "state": "#5 の merge を待つ",
            "approved_at": iso(at(5)),
            "expires_at": iso(at(DAY)),
            "caller": "ABC-1 (t1)"
        }],
        "waiting_reason": "merge の札がある",
        "next_eval_at": iso(at(900))
    });
    std::fs::write(repo.files.dir.join("view.json"), legacy_view.to_string()).unwrap();

    let (code, out, err) = pjp(&f, "status");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    for want in [
        "1. ▶ 実行中  merge  (hc:host-a/t1)",
        "理由: #5 の merge の番",
        "https://github.com/example/legacy/pull/5",
        "2. ⏸ release #5  [まとめる]  ← 1 の merge 待ち",
    ] {
        assert!(out.contains(want), "missing {want:?} in:\n{out}");
    }

    // 2. 札無し自動進行中 release (release_activity) + 遮断器バナー
    repo.drop_lease().unwrap();
    repo.update_circuit(|c| c.release_breaker.trip("tag failed", at(10)))
        .unwrap();
    let auto_view = json!({
        "schema": 1,
        "updated_at": iso(at(10)),
        "repo": "github.com/example/legacy",
        "paused": false,
        "lease": null,
        "lease_activity": null,
        "release_activity": {
            "kind": "workflow",
            "summary": "タグ v1.0.0 の release workflow 実行中",
            "pr": null,
            "title": null,
            "url": "https://github.com/example/legacy/actions/runs/777",
            "is_draft": false,
            "conflicting": false,
            "checks": null,
            "workflow": "release.yml",
            "workflow_status": "pending",
            "tag": "v1.0.0",
            "require_prs": []
        },
        "pending_merges": [],
        "pending_releases": [],
        "waiting_reason": "タグ作成後の workflow release.yml の完了を待つ",
        "next_eval_at": null
    });
    std::fs::write(repo.files.dir.join("view.json"), auto_view.to_string()).unwrap();
    let (code, out, _) = pjp(&f, "status");
    assert_eq!(code, 0);
    for want in [
        "[遮断器オープン]",
        "⚠ release の遮断器が開いている: tag failed",
        "解除: pjp mq resume example/legacy",
        "1. ▶ 進行中  release  (自動処理)",
        "作業: workflow release.yml (v1.0.0)",
        "https://github.com/example/legacy/actions/runs/777",
    ] {
        assert!(out.contains(want), "missing {want:?} in:\n{out}");
    }

    // 3. 全 repo が idle のとき 1 行に畳まれる
    let f2 = w.fake().env("PJP_MQ_WORKER", "off");
    let st2 = Store::open(&f2).unwrap();
    for name in ["example/one", "example/two"] {
        std::fs::create_dir_all(&st2.repo(&RepoKey::parse(name).unwrap()).files.dir).unwrap();
    }
    let (code, idle_out, _) = pjp(&f2, "status");
    assert_eq!(code, 0);
    assert!(
        idle_out.contains("(active 0 / idle 2)")
            && idle_out.contains("待っている依頼は無い (2 repos: example/one · example/two)")
            && idle_out.contains("--all"),
        "{idle_out}"
    );
}

#[test]
fn resume_resets_worker_daily_visualizes_in_status_and_doctor_and_proceeds_release() {
    use crate::model::{WorkerDaily, jst_date};

    let w = world();
    w.with(|s| {
        s.config = Some(
            r#"
schema = 1
[release]
strategy = "bump-pr"
bump_pr_patterns = ["VERSION", "CHANGELOG.md"]
[release.worker]
enabled = true
daily_limit = 3
cli = "agy"
model = "gemini-4-neon-high"
effort = "high"
"#
            .to_owned(),
        );
        s.do_tag("v1.2.0");
    });
    w.put(12, 'a');
    w.edit(12, |p| {
        p.title = "feat: add widget".to_owned();
    });
    w.merge_by_hand(12, 0);

    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let store = Store::open(&f).unwrap();
    let repo_key = RepoKey::parse("owner/demo-repo").unwrap();
    let repo = store.repo(&repo_key);
    let today = jst_date(f.now().unwrap());

    // 1. 当日の起動上限 (3/3) に達している状態で release を依頼 → escalated に resume 案内が出る
    repo.update_circuit(|c| {
        c.worker_daily = Some(WorkerDaily {
            date: today.clone(),
            count: 3,
        });
    })
    .unwrap();
    let (code, _, err) = pjp(&f, &format!("submit release {R} --requires 12 --mode now"));
    assert_eq!((code, err.as_str()), (0, ""));
    let ev = state(&f).events.last().cloned().unwrap();
    assert_eq!(ev.kind, EventKind::Escalated);
    assert!(
        ev.summary.contains("起動上限 (3/3)")
            && ev
                .summary
                .contains("解除して再開するなら pjp mq resume owner/demo-repo"),
        "{}",
        ev.summary
    );

    // 2. status (通常・--compact・--json) と doctor が 3/3 と解除コマンドを可視化する
    let (code, rich, _) = pjp(&f, "status");
    assert_eq!(code, 0);
    for want in [
        "┌─ owner/demo-repo  [ワーカー上限]",
        "⚠ release 専用ワーカー日次上限に到達 (3/3・本日)",
        "解除: pjp mq resume owner/demo-repo",
    ] {
        assert!(rich.contains(want), "missing {want:?} in:\n{rich}");
    }
    let (code, compact, _) = pjp(&f, "status --compact");
    assert_eq!(code, 0);
    assert!(
        compact.contains("release 専用ワーカー: 本日 3/3 (上限到達・解除は pjp mq resume)"),
        "{compact}"
    );
    let (code, json_out, _) = pjp(&f, "status --json");
    assert_eq!(code, 0);
    let parsed: Value = serde_json::from_str(json_out.trim()).unwrap();
    assert_eq!(
        parsed["repos"][0]["worker_daily"],
        json!({"date": today, "count": 3, "limit": 3})
    );
    let (code, doc, _) = pjp(&f, &format!("doctor {R}"));
    assert_eq!(code, 0, "{doc}");
    assert!(
        doc.contains("本日ワーカー起動 3 回")
            && doc.contains(
                "daily_limit=3 (本日 3/3・上限到達、解除: pjp mq resume owner/demo-repo)"
            ),
        "{doc}"
    );

    // 3. pjp mq resume で日次カウンタを 0 にリセットし、標準出力と監査ログに記録する
    let (code, out, err) = pjp(&f, &format!("resume {R}"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains(&format!(
            "release ワーカー日次カウンタもリセットした ({today} の 3 回 → 0)"
        )),
        "{out}"
    );
    assert_eq!(
        repo.circuit().unwrap().worker_daily_count(f.now().unwrap()),
        0
    );
    let log_text = std::fs::read_to_string(store.log_file(None).unwrap()).unwrap();
    let resume_entry = log_text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .rev()
        .find(|v| v["what"] == "resume")
        .unwrap();
    assert_eq!(
        resume_entry["detail"]["worker_daily_reset"],
        json!({"date": today, "previous_count": 3})
    );
    // リセット直後の status --json / status --all / doctor は 0/3 を表示し、上限バナーは消える
    let (_, json_after, _) = pjp(&f, "status --json");
    let parsed_after: Value = serde_json::from_str(json_after.trim()).unwrap();
    assert_eq!(
        parsed_after["repos"][0]["worker_daily"],
        json!({"date": today, "count": 0, "limit": 3})
    );
    let (_, rich_after, _) = pjp(&f, "status");
    assert!(
        rich_after.contains("待っている依頼は無い (1 repos: owner/demo-repo)"),
        "{rich_after}"
    );
    let (_, all_after, _) = pjp(&f, "status --all");
    assert!(
        all_after.contains("release 専用ワーカー: 本日 0/3"),
        "{all_after}"
    );
    let (_, doc_after, _) = pjp(&f, &format!("doctor {R}"));
    assert!(
        doc_after.contains("daily_limit=3 (本日 0/3)"),
        "{doc_after}"
    );

    // 4. pause 中かつ日次上限到達中に未完了の release 依頼がある状態で pjp mq resume --all を打つと、
    //    日次カウンタがリセットされてそのまま専用ワーカーが自動起動 (1/3) される
    pjp(&f, &format!("pause {R} --reason 確認"));
    repo.update_circuit(|c| {
        c.worker_daily = Some(WorkerDaily {
            date: today.clone(),
            count: 3,
        });
    })
    .unwrap();
    let (code, _, err) = pjp(&f, &format!("submit release {R} --requires 12 --mode now"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(w.with(|s| s.runs.len()), 0, "pause 中は起動しない");
    let (code, out, err) = pjp(&f, "resume --all");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains(&format!(
            "release ワーカー日次カウンタもリセットした ({today} の 3 回 → 0)"
        )),
        "{out}"
    );
    assert_eq!(
        w.with(|s| s.runs.len()),
        1,
        "resume 後の tick で自動起動する"
    );
    assert_eq!(
        repo.circuit().unwrap().worker_daily_count(f.now().unwrap()),
        1
    );
    let (_, status_after_spawn, _) = pjp(&f, &format!("status {R}"));
    assert!(
        status_after_spawn.contains("release 専用ワーカー: 本日 1/3"),
        "{status_after_spawn}"
    );

    // 5. 前日以前の古い worker_daily だけが残っているときの resume は、リセット表示を出さずに消去する
    w.with(|s| s.do_tag("v1.3.0"));
    let (code, _, _) = pjp(&f, &format!("tick {R}"));
    assert_eq!(code, 0);
    assert_eq!(repo.lease().unwrap(), None);
    repo.update_circuit(|c| {
        c.worker_daily = Some(WorkerDaily {
            date: "2020-01-01".to_owned(),
            count: 3,
        });
    })
    .unwrap();
    let (code, stale_out, _) = pjp(&f, &format!("resume {R}"));
    assert_eq!(code, 0);
    assert!(
        !stale_out.contains("日次カウンタもリセットした"),
        "古い日付の記録は当日リセットとして出さない: {stale_out}"
    );
    assert_eq!(repo.circuit().unwrap().worker_daily, None);

    // 6. 旧 view.json (worker_daily 無し) でも circuit.json の当日カウントがあれば status に出る
    repo.update_circuit(|c| {
        c.worker_daily = Some(WorkerDaily {
            date: today.clone(),
            count: 2,
        });
    })
    .unwrap();
    std::fs::write(
        repo.files.dir.join("view.json"),
        json!({
            "schema": 1,
            "updated_at": iso(f.now().unwrap()),
            "repo": "github.com/owner/demo-repo",
            "paused": false,
            "lease": null,
            "pending_merges": [],
            "pending_releases": [],
            "waiting_reason": null,
            "next_eval_at": null
        })
        .to_string(),
    )
    .unwrap();
    let (_, legacy_out, _) = pjp(&f, &format!("status {R}"));
    assert!(
        legacy_out.contains("release 専用ワーカー: 本日 2 回起動"),
        "{legacy_out}"
    );
}

#[test]
fn prune_cleans_tracked_and_orphan_workers_and_enforces_guards() {
    use crate::model::{Lease, LeasePurpose, TrackedWorker, WorkerCli, WorkerLeaseRecord};

    let w = world();
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let store = Store::open(&f).unwrap();
    let repo_key = RepoKey::parse("owner/demo-repo").unwrap();
    let repo = store.repo(&repo_key);
    let worker_dir = f.state().join("mq/worker").display().to_string();

    // 1. 完了済みの追跡ワーカー t99 (初期空シェル t98 と同じ sp99)
    w.with(|s| {
        s.space_folder = Some(worker_dir.clone());
        s.terminals.insert(
            "t98".to_owned(),
            json!({
                "address": "t98",
                "state": "live",
                "name": null,
                "reported": false,
                "turn": 0,
                "status": null,
                "labels": {"herdr.space": "sp99", "herdr.tab": "tb99"},
                "foreground": {"name": "bash", "argv": ["-bash"], "cwd": worker_dir, "pid": 1000}
            }),
        );
        s.terminals.insert(
            "t99".to_owned(),
            json!({
                "address": "t99",
                "name": "pjp-mq-rel-demo-0001",
                "state": "live",
                "status": {"state": "done"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "herdr.space": "sp99"
                }
            }),
        );
        // 2. 過去バージョンの孤児ワーカー (workers.json 未登録、pjp-mq-rel-* 名 + done)
        s.terminals.insert(
            "t101".to_owned(),
            json!({
                "address": "t101",
                "name": "pjp-mq-rel-demo-old1",
                "state": "live",
                "status": {"state": "done"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo"
                }
            }),
        );
        // 3. pjp.asking 付きワーカー → 保護
        s.terminals.insert(
            "t102".to_owned(),
            json!({
                "address": "t102",
                "name": "pjp-mq-rel-demo-ask1",
                "state": "live",
                "status": {"state": "done"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "pjp.asking": "major 版の判断待ち"
                }
            }),
        );
        // 4. working 中ワーカー → 保護
        s.terminals.insert(
            "t103".to_owned(),
            json!({
                "address": "t103",
                "name": "pjp-mq-rel-demo-run1",
                "state": "live",
                "status": {"state": "working"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo"
                }
            }),
        );
        // 5. active lease に紐づくワーカー → 保護
        s.terminals.insert(
            "t104".to_owned(),
            json!({
                "address": "t104",
                "name": "pjp-mq-rel-demo-act1",
                "state": "live",
                "status": {"state": "idle"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo"
                }
            }),
        );
    });
    repo.record_tracked_worker(TrackedWorker {
        worker: WorkerLeaseRecord {
            name: "pjp-mq-rel-demo-0001".to_owned(),
            terminal: Some("t99".to_owned()),
            space: Some("sp99".to_owned()),
            initial_terminal: Some("t98".to_owned()),
            worktree: None,
            backend: Some("hc".to_owned()),
            machine: None,
            cli: Some(WorkerCli::Claude),
            account: None,
            signed_out: Vec::new(),
            spawned_at: at(0),
        },
        intent_ids: vec!["r1".to_owned()],
        tracked_at: at(10),
        lease_dropped_why: "版上げ PR を作成した".to_owned(),
    })
    .unwrap();
    repo.take_lease(
        Lease {
            owner: "mq-worker:t104".to_owned(),
            purpose: LeasePurpose::Release,
            acquired_at: at(0),
            expires_at: at(900),
            reason: "作業中".to_owned(),
            intent_ids: vec!["r2".to_owned()],
            dispatch: None,
            worker: Some(WorkerLeaseRecord {
                name: "pjp-mq-rel-demo-act1".to_owned(),
                terminal: Some("t104".to_owned()),
                space: None,
                initial_terminal: None,
                worktree: None,
                backend: Some("hc".to_owned()),
                machine: None,
                cli: Some(WorkerCli::Claude),
                account: None,
                signed_out: Vec::new(),
                spawned_at: at(0),
            }),
        },
        at(0),
    )
    .unwrap()
    .unwrap();

    // --dry-run --json: 何も消さずに予定とスキップを返す
    let (code, dry_json, err) = pjp(&f, "prune --dry-run --json");
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(dry_json.trim()).unwrap();
    assert_eq!(v["dry_run"], true);
    let cleaned_addrs: Vec<&str> = v["cleaned"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["terminal"].as_str())
        .collect();
    assert_eq!(cleaned_addrs, ["t99", "t101"]);
    assert_eq!(v["cleaned"][0]["space_action"], "would-close");
    assert_eq!(v["cleaned"][0]["initial_shell_closed"], "t98");
    let skipped_reasons: Vec<(&str, &str)> = v["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["terminal"].as_str().unwrap(),
                s["reason"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        skipped_reasons,
        [
            ("t102", "asking"),
            ("t103", "working"),
            ("t104", "active-lease")
        ]
    );
    assert!(w.with(|s| s.terminals.contains_key("t99") && s.terminals.contains_key("t101")));

    // --terminal の異常引数 (空文字・フラグ文字) はバッチ片付けにフォールバックせず exit 2 で拒否
    assert_eq!(pjp_args(&f, &["prune", "--terminal", ""]).0, 2);
    assert_eq!(pjp_args(&f, &["prune", "--terminal", "-evil"]).0, 2);
    // 非 mq-worker 端末 (t1 は hub) は exit 1 で拒否
    let (code, _, err) = pjp(&f, "prune --terminal t1");
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("release 専用ワーカー"), "{err}");
    // ガード対象端末 (active lease の t104) の単体指定は exit 1 で拒否し殺さない
    let (code, out, _) = pjp(&f, "prune --terminal t104");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("見送り") && w.with(|s| s.terminals.contains_key("t104")));

    // 単体指定 --terminal t101: 孤児ワーカー 1 件だけ片付ける
    let (code, out, err) = pjp(&f, "prune --terminal t101");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!w.with(|s| s.terminals.contains_key("t101")));
    assert!(
        w.with(|s| s.terminals.contains_key("t99")),
        "他端末は触らない"
    );

    // repo 指定のバッチ実行: t99 + 初期空シェル t98 + sp99 を片付け、保護対象と t1 は残す
    let (code, out, err) = pjp(&f, &format!("prune {R}"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("t99") && out.contains("space も閉じた"),
        "{out}"
    );
    assert!(!w.with(|s| s.terminals.contains_key("t99")));
    assert!(!w.with(|s| s.terminals.contains_key("t98")));
    assert_eq!(w.with(|s| s.spaces_closed.len()), 1);
    assert!(repo.tracked_workers().unwrap().is_empty());
    for kept in ["t1", "t102", "t103", "t104"] {
        assert!(w.with(|s| s.terminals.contains_key(kept)), "{kept} を保護");
    }
}

#[test]
fn prune_include_asking_flags_hints_and_safety_guards() {
    use crate::model::{Lease, LeasePurpose, TrackedWorker, WorkerCli, WorkerLeaseRecord};

    // --help と prune --help に --include-asking が出る
    let w = world();
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let (code, help_all, _) = pjp(&f, "--help");
    assert_eq!(code, 0);
    assert!(help_all.contains("--include-asking"), "{help_all}");
    let (code, help_prune, _) = pjp(&f, "prune --help");
    assert_eq!(code, 0);
    assert!(help_prune.contains("--include-asking"), "{help_prune}");

    let store = Store::open(&f).unwrap();
    let repo_key = RepoKey::parse("owner/demo-repo").unwrap();
    let repo = store.repo(&repo_key);
    let worker_dir = f.state().join("mq/worker").display().to_string();

    w.with(|s| {
        s.space_folder = Some(worker_dir.clone());
        s.terminals.insert(
            "t98".to_owned(),
            json!({
                "address": "t98",
                "state": "live",
                "name": null,
                "reported": false,
                "turn": 0,
                "status": null,
                "labels": {"herdr.space": "sp99", "herdr.tab": "tb99"},
                "foreground": {"name": "bash", "argv": ["-bash"], "cwd": worker_dir, "pid": 1000}
            }),
        );
        // 追跡ワーカー + pjp.asking + done
        s.terminals.insert(
            "t99".to_owned(),
            json!({
                "address": "t99",
                "name": "pjp-mq-rel-demo-0001",
                "state": "live",
                "status": {"state": "done"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "herdr.space": "sp99",
                    "pjp.asking": "追跡ワーカーの判断待ち"
                }
            }),
        );
        // 孤児ワーカー + pjp.asking + done
        s.terminals.insert(
            "t102".to_owned(),
            json!({
                "address": "t102",
                "name": "pjp-mq-rel-demo-ask1",
                "state": "live",
                "status": {"state": "done"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "pjp.asking": "major 版の判断待ち"
                }
            }),
        );
        // pjp.asking + working → --include-asking でも working 保護
        s.terminals.insert(
            "t103".to_owned(),
            json!({
                "address": "t103",
                "name": "pjp-mq-rel-demo-run1",
                "state": "live",
                "status": {"state": "working"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "pjp.asking": "作業中の問い"
                }
            }),
        );
        // pjp.asking + active lease → --include-asking でも lease 保護
        s.terminals.insert(
            "t104".to_owned(),
            json!({
                "address": "t104",
                "name": "pjp-mq-rel-demo-act1",
                "state": "live",
                "status": {"state": "idle"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "pjp.asking": "占有札中の問い"
                }
            }),
        );
        // pjp.asking + blocked → --include-asking でも blocked 保護
        s.terminals.insert(
            "t105".to_owned(),
            json!({
                "address": "t105",
                "name": "pjp-mq-rel-demo-blk1",
                "state": "live",
                "status": {"state": "blocked"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "pjp.asking": "確認待ちの問い"
                }
            }),
        );
        // pjp.asking + 子端末あり → --include-asking でも HasChildren 保護
        s.terminals.insert(
            "t106".to_owned(),
            json!({
                "address": "t106",
                "name": "pjp-mq-rel-demo-kid1",
                "state": "live",
                "status": {"state": "done"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "pjp.asking": "子端末ありの問い"
                }
            }),
        );
        s.terminals.insert(
            "t206".to_owned(),
            json!({"address": "t206", "parent": "t106", "state": "live", "labels": {}}),
        );
    });
    repo.record_tracked_worker(TrackedWorker {
        worker: WorkerLeaseRecord {
            name: "pjp-mq-rel-demo-0001".to_owned(),
            terminal: Some("t99".to_owned()),
            space: Some("sp99".to_owned()),
            initial_terminal: Some("t98".to_owned()),
            worktree: None,
            backend: Some("hc".to_owned()),
            machine: None,
            cli: Some(WorkerCli::Claude),
            account: None,
            signed_out: Vec::new(),
            spawned_at: at(0),
        },
        intent_ids: vec!["r1".to_owned()],
        tracked_at: at(10),
        lease_dropped_why: "返した".to_owned(),
    })
    .unwrap();
    repo.take_lease(
        Lease {
            owner: "mq-worker:t104".to_owned(),
            purpose: LeasePurpose::Release,
            acquired_at: at(0),
            expires_at: at(900),
            reason: "作業中".to_owned(),
            intent_ids: vec!["r2".to_owned()],
            dispatch: None,
            worker: Some(WorkerLeaseRecord {
                name: "pjp-mq-rel-demo-act1".to_owned(),
                terminal: Some("t104".to_owned()),
                space: None,
                initial_terminal: None,
                worktree: None,
                backend: Some("hc".to_owned()),
                machine: None,
                cli: Some(WorkerCli::Claude),
                account: None,
                signed_out: Vec::new(),
                spawned_at: at(0),
            }),
        },
        at(0),
    )
    .unwrap()
    .unwrap();

    // 1. --include-asking 未指定: 末尾に案内行が出る (バッチ・repo 指定・単体指定)
    let (code, out, err) = pjp(&f, "prune --dry-run");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("案内:") && out.contains("pjp mq prune --include-asking"),
        "{out}"
    );
    let (code, out, err) = pjp(&f, &format!("prune {R} --dry-run"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("pjp mq prune owner/demo-repo --include-asking"),
        "{out}"
    );
    let (code, out, _) = pjp(&f, "prune --terminal t102");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("pjp mq prune --terminal t102 --include-asking"),
        "{out}"
    );

    // 2. --json (未指定): 案内行が混ざらず純 JSON として読める
    let (code, out, err) = pjp(&f, "prune --dry-run --json");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["include_asking"], false);

    // 3. --include-asking --dry-run --json: ラベル削除・終了・監査ログなし。t99 / t102 のみ回収予定、他はガード保護
    let (code, out, err) = pjp(&f, "prune --include-asking --dry-run --json");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["include_asking"], true);
    let cleaned: Vec<(&str, Option<&str>)> = v["cleaned"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["terminal"].as_str().unwrap(),
                e["cleared_asking"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        cleaned,
        [
            ("t99", Some("追跡ワーカーの判断待ち")),
            ("t102", Some("major 版の判断待ち")),
        ]
    );
    let skipped: Vec<(&str, &str)> = v["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["terminal"].as_str().unwrap(),
                s["reason"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        skipped,
        [
            ("t103", "working"),
            ("t104", "active-lease"),
            ("t105", "blocked"),
            ("t106", "has-children"),
        ]
    );
    assert!(
        f.lines("hc label").is_empty(),
        "dry-run ではラベルを消さない"
    );
    assert!(
        store.log_file(None).is_none(),
        "dry-run では監査ログを書かない"
    );

    // 4. 単体指定 --terminal t102 --include-asking --dry-run → 回収予定表示、実削除なし
    let (code, out, err) = pjp(&f, "prune --terminal t102 --include-asking --dry-run");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("片付け予定") && out.contains("pjp.asking を解除予定"),
        "{out}"
    );
    assert!(w.with(|s| s.terminals.contains_key("t102")));

    // 5. 単体指定 --terminal t102 --include-asking 本実行 → 監査ログ (reason=prune-include-asking) + ラベル解除 + 回収
    let (code, out, err) = pjp(&f, "prune --terminal t102 --include-asking");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("t102") && out.contains("pjp.asking を解除") && !out.contains("案内:"),
        "{out}"
    );
    assert!(!w.with(|s| s.terminals.contains_key("t102")));
    assert!(
        f.lines("hc label")
            .iter()
            .any(|l| l == "hc label t102 pjp.asking= --json")
    );
    let logs = read_jsonl(&store.log_file(None).unwrap(), None).unwrap().0;
    assert!(
        logs.iter().any(|v| v["what"] == "clear-worker-asking"
            && v["detail"]["terminal"] == "t102"
            && v["detail"]["asking"] == "major 版の判断待ち"
            && v["detail"]["reason"] == "prune-include-asking"),
        "{logs:?}"
    );

    // 6. repo 指定バッチ --include-asking 本実行 → t99 + t98 + sp99 を回収、保護対象 4 件は asking 付きのまま保護
    let (code, out, err) = pjp(&f, &format!("prune {R} --include-asking"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("t99")
            && out.contains("space も閉じた")
            && out.contains("pjp.asking を解除")
            && !out.contains("案内:"),
        "{out}"
    );
    assert!(!w.with(|s| s.terminals.contains_key("t99")));
    assert!(!w.with(|s| s.terminals.contains_key("t98")));
    assert!(repo.tracked_workers().unwrap().is_empty());
    for (kept, ask) in [
        ("t103", "作業中の問い"),
        ("t104", "占有札中の問い"),
        ("t105", "確認待ちの問い"),
        ("t106", "子端末ありの問い"),
    ] {
        assert!(w.with(|s| s.terminals.contains_key(kept)), "{kept} を保護");
        assert_eq!(
            w.with(|s| s.terminals[kept]["labels"]["pjp.asking"].clone()),
            json!(ask),
            "{kept} の pjp.asking を壊さない"
        );
    }
}

#[test]
fn cancel_release_shows_surviving_worker_hint_best_effort() {
    use crate::model::{Lease, LeasePurpose, TrackedWorker, WorkerCli, WorkerLeaseRecord};
    use crate::testutil::{caller, record, release};

    let worker_rec = |addr: &str| WorkerLeaseRecord {
        name: "pjp-mq-rel-demo-0001".to_owned(),
        terminal: Some(addr.to_owned()),
        space: Some("sp99".to_owned()),
        initial_terminal: Some("t98".to_owned()),
        worktree: None,
        backend: Some("hc".to_owned()),
        machine: None,
        cli: Some(WorkerCli::Claude),
        account: None,
        signed_out: Vec::new(),
        spawned_at: at(0),
    };

    // 1. workers.json に紐づく生存中ワーカー (pjp.asking 付き) がいる状態で cancel (PJP_MQ=off で即時 tick なし)
    let w = world();
    let f = shell(&w, 1).env("PJP_MQ", "off");
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
    repo.append_intent(&record(
        "r1",
        0,
        caller("ABC-1", "t1"),
        release(&[12], ReleaseMode::Now, 3600),
    ))
    .unwrap();
    repo.record_tracked_worker(TrackedWorker {
        worker: worker_rec("t99"),
        intent_ids: vec!["r1".to_owned()],
        tracked_at: at(5),
        lease_dropped_why: "返した".to_owned(),
    })
    .unwrap();
    w.with(|s| {
        s.terminals.insert(
            "t99".to_owned(),
            json!({
                "address": "t99",
                "name": "pjp-mq-rel-demo-0001",
                "state": "live",
                "status": {"state": "done"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "pjp.asking": "main CI 失敗のため停止"
                }
            }),
        );
    });
    let (code, out, err) = pjp(&f, &format!("cancel {R} --id r1"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("関連 release ワーカー: pjp-mq-rel-demo-0001")
            && out.contains("t99・done・pjp.asking: main CI 失敗のため停止")
            && out.contains("常駐の自動片付け対象になる")
            && out.contains("pjp mq prune owner/demo-repo --terminal t99 --include-asking"),
        "{out}"
    );

    // 2. lease.json に紐づくワーカーがまだ占有札を持ったまま cancel (常駐稼働中を想定)
    let w = world();
    let f = shell(&w, 1).env("PJP_MQ", "off");
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
    repo.append_intent(&record(
        "r1",
        0,
        caller("ABC-1", "t1"),
        release(&[12], ReleaseMode::Now, 3600),
    ))
    .unwrap();
    repo.take_lease(
        Lease {
            owner: "mq-worker:t99".to_owned(),
            purpose: LeasePurpose::Release,
            acquired_at: at(0),
            expires_at: at(900),
            reason: "作業中".to_owned(),
            intent_ids: vec!["r1".to_owned()],
            dispatch: None,
            worker: Some(worker_rec("t99")),
        },
        at(0),
    )
    .unwrap()
    .unwrap();
    w.with(|s| {
        s.terminals.insert(
            "t99".to_owned(),
            json!({
                "address": "t99",
                "name": "pjp-mq-rel-demo-0001",
                "state": "live",
                "status": {"state": "idle"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "pjp.asking": "判断待ち"
                }
            }),
        );
    });
    let (code, out, err) = pjp(&f, &format!("cancel {R} --id r1"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("占有札あり")
            && out.contains("pjp mq prune owner/demo-repo --terminal t99 --include-asking"),
        "{out}"
    );

    // 3. hc が無い環境でも cancel は失敗しない (best-effort)
    let w = world();
    let f = shell(&w, 1).without("hc").env("PJP_MQ", "off");
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
    repo.append_intent(&record(
        "r1",
        0,
        caller("ABC-1", "t1"),
        release(&[12], ReleaseMode::Now, 3600),
    ))
    .unwrap();
    repo.record_tracked_worker(TrackedWorker {
        worker: worker_rec("t99"),
        intent_ids: vec!["r1".to_owned()],
        tracked_at: at(5),
        lease_dropped_why: "返した".to_owned(),
    })
    .unwrap();
    let (code, out, err) = pjp(&f, &format!("cancel {R} --id r1"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("状態未確認")
            && out.contains("pjp mq prune owner/demo-repo --terminal t99 --include-asking"),
        "{out}"
    );

    // 4. ワーカー端末が既に終了・消滅していれば案内を出さない
    let w = world();
    let f = shell(&w, 1).env("PJP_MQ", "off");
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
    repo.append_intent(&record(
        "r1",
        0,
        caller("ABC-1", "t1"),
        release(&[12], ReleaseMode::Now, 3600),
    ))
    .unwrap();
    repo.record_tracked_worker(TrackedWorker {
        worker: worker_rec("t99"),
        intent_ids: vec!["r1".to_owned()],
        tracked_at: at(5),
        lease_dropped_why: "返した".to_owned(),
    })
    .unwrap();
    let (code, out, err) = pjp(&f, &format!("cancel {R} --id r1"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.contains("関連 release ワーカー"), "{out}");

    // 5. 同期 tick (PJP_MQ_WORKER=off) で cancel と同時に自動回収された場合は、片付けログが出て残存案内は出ない
    let w = world();
    w.put(12, 'a');
    w.merge_by_hand(12, 0);
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
    let worker_dir = f.state().join("mq/worker").display().to_string();
    repo.append_intent(&record(
        "r1",
        0,
        caller("ABC-1", "t1"),
        release(&[12], ReleaseMode::Now, 3600),
    ))
    .unwrap();
    repo.record_tracked_worker(TrackedWorker {
        worker: worker_rec("t99"),
        intent_ids: vec!["r1".to_owned()],
        tracked_at: at(5),
        lease_dropped_why: "返した".to_owned(),
    })
    .unwrap();
    w.with(|s| {
        s.space_folder = Some(worker_dir.clone());
        s.terminals.insert(
            "t98".to_owned(),
            json!({
                "address": "t98",
                "state": "live",
                "name": null,
                "reported": false,
                "turn": 0,
                "status": null,
                "labels": {"herdr.space": "sp99", "herdr.tab": "tb99"},
                "foreground": {"name": "bash", "argv": ["-bash"], "cwd": worker_dir, "pid": 1000}
            }),
        );
        s.terminals.insert(
            "t99".to_owned(),
            json!({
                "address": "t99",
                "name": "pjp-mq-rel-demo-0001",
                "state": "live",
                "status": {"state": "done"},
                "labels": {
                    "pjp.role": "mq-worker",
                    "pjp.mq.repo": "github.com/owner/demo-repo",
                    "herdr.space": "sp99",
                    "pjp.asking": "main CI 失敗"
                }
            }),
        );
    });
    let (code, out, err) = pjp(&f, &format!("cancel {R} --id r1"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!w.with(|s| s.terminals.contains_key("t99")));
    assert!(!w.with(|s| s.terminals.contains_key("t98")));
    assert!(out.contains("pjp.asking を解除"), "{out}");
    assert!(!out.contains("関連 release ワーカー"), "{out}");
}

#[test]
fn doctor_and_status_display_up_to_date_settings_and_branch_update_progress() {
    let w = world();
    let f = shell(&w, 1).env("PJP_MQ_WORKER", "off");
    w.put(12, 'a');
    w.with(|s| {
        s.config = Some(
            "schema = 1\n[merge]\nmode = \"mechanical\"\nrequire_up_to_date = false\nauto_update_branch = true\nmax_update_branch_attempts = 5\n"
                .to_owned(),
        );
    });
    std::fs::create_dir_all(f.config()).unwrap();
    std::fs::write(
        f.config().join("mq.toml"),
        "schema = 1\n[merge]\nrequire_up_to_date = true\nauto_update_branch = false\nmax_update_branch_attempts = 2\n",
    )
    .unwrap();

    // doctor: 効いている設定・項目の由来・手元での厳格化に 3 項目すべて出る
    let (code, out, err) = pjp(&f, &format!("doctor {R}"));
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    for want in [
        "require_up_to_date=true・auto_update_branch=false (上限 2 回)",
        "merge.require_up_to_date ← 手元の全体の設定 (厳格化)",
        "merge.auto_update_branch ← 手元の全体の設定 (厳格化)",
        "merge.max_update_branch_attempts ← 手元の全体の設定 (厳格化)",
        "OK 手元での厳格化: 手元の全体の設定: merge.require_up_to_date (false → true)",
        "OK 手元での厳格化: 手元の全体の設定: merge.auto_update_branch (true → false)",
        "OK 手元での厳格化: 手元の全体の設定: merge.max_update_branch_attempts (5 → 2)",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }

    // status: 自動 update-branch 後の CI 再待機中が ⏳ + 元 head・更新回数つきで表示される
    std::fs::remove_file(f.config().join("mq.toml")).unwrap();
    w.with(|s| {
        s.config = Some("schema = 1\n[merge]\nmode = \"mechanical\"\n".to_owned());
        s.advance_base(sha('1'), 0);
        s.update_branch_post_check = Some("PENDING");
    });
    let (code, _, err) = pjp(&f, &format!("submit merge 12 {R}"));
    assert_eq!((code, err.as_str()), (0, ""));
    // submit 内の 1 手で update-branch 実行済み。次の tick で新 head 承認引き継ぎ (CI 登録待ち)
    let (code, _, err) = pjp(&f, &format!("tick {R}"));
    assert_eq!((code, err.as_str()), (0, ""));

    let (code, rich, err) = pjp(&f, &format!("status {R}"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(rich.contains("⏳ merge #12"), "{rich}");
    assert!(
        rich.contains("最新 main 取り込み後の CI 登録を待つ"),
        "{rich}"
    );
    assert!(rich.contains("(元 aaaaaaa・base 更新 1 回)"), "{rich}");

    let (code, raw_json, err) = pjp(&f, &format!("status {R} --json"));
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(raw_json.trim()).unwrap();
    let m = &v["repos"][0]["pending_merges"][0];
    assert_eq!(m["approved_head"], sha('a'));
    assert_eq!(m["update_branch_attempts"], 1);
    assert_ne!(m["head"], sha('a'));
}
