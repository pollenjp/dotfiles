//! 常駐と待ちを、偽の時計 (sleep で進む) で最後まで回す。
//!
//! ## 確かめること
//!
//! - 常駐は `hc run --bg --no-parent --rm --no-notify --name pjp-mq --label pjp.role=mq -- pjp mq work` で起こし、hc はホームで打つ。
//!   もう動いていれば起こさない。名前が使われていれば 2 つ目の名前で起こす。hc が無い・core が止まっているなら起こさない
//! - 常駐は、承認から release の知らせまでを進め、することが無くなって 600 秒 (設定で替わる) で終わる。番が実らなければ人に回し、期限で終わる
//! - 置いた exe が替わったら終わり、待っているものがあれば起こし直す
//! - GitHub を続けて読めなければ間隔を空け、5 回目に待っている会話へ 1 回知らせる
//! - 待ちは、届いた知らせの種類の終了コードで終わる。時間切れ・知らない id も見分ける。待つものが無ければ、前に届いた知らせの番号で終わる
//! - 待ちに入る前に渡された番 (端末へ送った後でも) と、返していない番では、待たずにその番で終わる
//! - 常駐を起こせないか、起こしても居つかなければ、待っている会話が自分で進める

use super::*;
use crate::model::{Intent, LeasePurpose, ReleaseMode};
use crate::testutil::{Fake, World, at, caller, merge as merge_intent, record, release};

const DAY: i64 = 86_400;

fn key() -> RepoKey {
    RepoKey::parse("owner/demo-repo").unwrap()
}

fn who(n: u32) -> CallerInfo {
    caller(&format!("ABC-{n}"), &format!("t{n}"))
}

fn submit(f: &Fake, id: &str, n: u32, intent: Intent) {
    let store = Store::open(f).unwrap();
    let now = f.now().unwrap();
    let mut rec = record(id, 0, who(n), intent);
    rec.at = now;
    store.repo(&key()).append_intent(&rec).unwrap();
}

fn kinds(f: &Fake) -> Vec<&'static str> {
    let repo = Store::open(f).unwrap().repo(&key());
    let (events, _) = repo.files.events(None).unwrap();
    events.iter().map(|e| e.kind.name()).collect()
}

fn run_work(f: &Fake) -> (u8, String) {
    let mut out = Vec::new();
    let code = work(f, &mut out).unwrap();
    (code, String::from_utf8(out).unwrap())
}

fn run_wait(f: &Fake, n: u32, opts: &WaitOptions) -> (Result<u8>, String) {
    let mut out = Vec::new();
    let code = wait(f, &mut out, &who(n), opts);
    (code, String::from_utf8(out).unwrap())
}

fn mechanical(w: &World) {
    w.with(|s| s.config = Some("schema = 1\n[merge]\nmode = \"mechanical\"\n".to_owned()));
    for n in 1..=2 {
        w.terminal(&format!("t{n}"), &format!("ABC-{n}"), "hub");
    }
}

fn opts(ids: &[&str], timeout_secs: i64) -> WaitOptions {
    WaitOptions {
        repo: None,
        ids: ids.iter().map(|s| (*s).to_owned()).collect(),
        timeout_secs,
        json: false,
    }
}

#[test]
fn the_worker_starts_in_the_background_from_home() {
    let w = World::default();
    let f = w.fake().env("HC_TERMINAL_ID", "t1");
    let store = Store::open(&f).unwrap();
    assert_eq!(ensure(&f, &store), Worker::Started);
    assert_eq!(
        f.lines("hc run"),
        [
            "hc run --bg --no-parent --rm --no-notify --name pjp-mq --label pjp.role=mq -- pjp mq work"
        ]
    );
    // hc はホームを今のフォルダにして打つ (会話の worktree を握らせない)
    let home = pjp_core::paths::home_dir().ok().filter(|h| h.is_dir());
    assert!(f.cwds().iter().all(|c| *c == home), "{:?}", f.cwds());
    // 錠を持っている常駐がいれば、起こさない
    let held = lock_exclusive_for(&store.worker_lock(), Duration::ZERO)
        .unwrap()
        .unwrap();
    assert_eq!(ensure(&f, &store), Worker::Alive);
    drop(held);
    // 前の常駐の端末がまだ残っているときは、2 つ目の名前で起こす
    w.with(|s| s.names = vec!["pjp-mq".to_owned()]);
    assert_eq!(ensure(&f, &store), Worker::Started);
    assert!(
        f.lines("hc run")
            .last()
            .unwrap()
            .contains("--name pjp-mq-2 ")
    );
    w.with(|s| s.names.push("pjp-mq-2".to_owned()));
    assert!(matches!(ensure(&f, &store), Worker::Unavailable(_)));
}

#[test]
fn the_worker_is_not_started_without_a_running_core() {
    // hc の端末の外では、動いている core だけを使う
    let w = World::default();
    let f = w.fake();
    let store = Store::open(&f).unwrap();
    assert_eq!(ensure(&f, &store), Worker::Started);
    for (f, want) in [
        (w.fake().without("hc"), "hc が無い"),
        (w.fake().env(WORKER_ENV, "off"), "PJP_MQ_WORKER=off"),
        (
            Fake::new(|argv| {
                assert_eq!(argv[..3], ["hc", "server", "status"], "core を起こさない");
                crate::testutil::fail(1, "")
            }),
            "core が動いていない",
        ),
    ] {
        let store = Store::open(&f).unwrap();
        match ensure(&f, &store) {
            Worker::Unavailable(why) => assert!(why.contains(want), "{why}"),
            other => panic!("{want}: {other:?}"),
        }
    }
}

#[test]
fn work_carries_two_approvals_to_one_release_and_ends_when_idle() {
    let w = World::default();
    let f = w.fake();
    mechanical(&w);
    w.put(12, 'a');
    w.put(13, 'b');
    submit(&f, "a1", 1, merge_intent(12, 'a', DAY));
    submit(&f, "a2", 1, release(&[12], ReleaseMode::Train, DAY));
    submit(&f, "b1", 2, merge_intent(13, 'b', DAY));
    submit(&f, "b2", 2, release(&[13], ReleaseMode::Train, DAY));
    // 番の会話が、番を受けてから 20 分で版のタグを付ける
    w.later(1300, |s| s.do_tag("v1.3.0"));
    let (code, text) = run_work(&f);
    assert_eq!(code, 0);
    assert_eq!(
        kinds(&f),
        ["merged", "merged", "release-turn", "released", "released"]
    );
    assert_eq!(w.with(|s| s.merges.len()), 2);
    assert!(
        text.contains("することが 600 秒無かったので終わる"),
        "{text}"
    );
    // タグが付いた後、600 秒ほどで終わっている
    let end = f.now().unwrap().secs - at(0).secs;
    assert!((1900..2000).contains(&end), "{end}");
    // 待つわけは、替わったときだけ出す
    let lines = text
        .lines()
        .filter(|l| l.contains("release の札がある"))
        .count();
    assert_eq!(lines, 1, "{text}");
}

#[test]
fn a_dead_conversation_ends_in_escalation_and_expiry() {
    // 番を受けた会話が何もしない: 札 (1 時間) が 2 回切れたら遮断器を開いて知らせ、承認の期限 (9,000 秒) で終える
    let w = World::default();
    let f = w.fake();
    mechanical(&w);
    w.put(12, 'a');
    w.merge_by_hand(12, 0);
    submit(&f, "a", 1, release(&[12], ReleaseMode::Train, 9_000));
    let (_, text) = run_work(&f);
    assert_eq!(
        kinds(&f),
        ["release-turn", "release-turn", "escalated", "expired"],
        "{text}"
    );
    let end = f.now().unwrap().secs - at(0).secs;
    assert!((9_600..9_700).contains(&end), "{end}");
}

#[test]
fn work_ends_when_the_tool_was_replaced() {
    let w = World::default();
    let dir = crate::testutil::TempDir::new("placed");
    let exe = dir
        .path()
        .join(format!("pjp-mq{}", std::env::consts::EXE_SUFFIX));
    let entry = dir.path().join("pjp");
    std::fs::write(&entry, "entry").unwrap();
    std::fs::write(&exe, "old").unwrap();
    let f = w.fake().env("HC_TERMINAL_ID", "t99").entry(entry);
    mechanical(&w);
    w.put(12, 'a');
    w.edit(12, |p| p.check = "PENDING");
    submit(&f, "a1", 1, merge_intent(12, 'a', DAY));
    // 前の常駐 (自分) の端末は、まだ名前を使っている
    w.with(|s| s.names = vec!["pjp-mq".to_owned()]);
    let new = exe.clone();
    w.later(100, move |_| std::fs::write(&new, "new version").unwrap());
    let (_, text) = run_work(&f);
    assert!(text.contains("道具が新しくなったので終わる"), "{text}");
    assert!(f.now().unwrap() < at(200), "すぐ終わる");
    let runs = f.lines("hc run");
    assert!(
        runs.last().unwrap().contains("--name pjp-mq-2 "),
        "{runs:?}"
    );
    // 錠は返してある (新しい常駐が取れる)
    assert!(!Store::open(&f).unwrap().worker_alive().unwrap());
    // 更新の途中で見つからない間は、替わったとみない
    let here = Placed::look(&f);
    std::fs::remove_file(&exe).unwrap();
    assert!(!here.replaced(&Placed::look(&f)));
}

#[test]
fn trouble_backs_off_and_is_told_once() {
    let w = World::default();
    let f = w.fake();
    mechanical(&w);
    w.put(12, 'a');
    submit(&f, "a1", 1, merge_intent(12, 'a', DAY));
    w.with(|s| s.graphql_errors = 8);
    run_work(&f);
    assert_eq!(kinds(&f), ["escalated", "merged"]);
    let reads = f.lines("gh api graphql").len();
    assert_eq!(
        reads, 10,
        "間を空けて読む (8 失敗 + 観測 1 + base 比較 1。15 秒ごとなら何十回にもなる)"
    );
    let sent = w.sent();
    assert!(sent[0].1.contains("GitHub か設定を読めず"), "{sent:?}");
}

#[test]
fn only_one_worker_and_the_off_switch() {
    let f = Fake::quiet();
    let store = Store::open(&f).unwrap();
    let _held = lock_exclusive_for(&store.worker_lock(), Duration::ZERO)
        .unwrap()
        .unwrap();
    assert!(run_work(&f).1.contains("もう常駐が動いている"));
    let f = Fake::quiet().env(OFF_ENV, "off");
    assert!(run_work(&f).1.contains("常駐しない"));
}

#[test]
fn an_idle_worker_leaves_after_the_configured_time() {
    let f = Fake::quiet();
    std::fs::create_dir_all(f.config()).unwrap();
    std::fs::write(
        f.config().join("mq.toml"),
        "schema = 1\n[worker]\nidle_seconds = 30\n",
    )
    .unwrap();
    assert!(run_work(&f).1.contains("することが 30 秒無かった"));
    assert!(f.now().unwrap() <= at(33));
}

#[test]
fn wait_returns_the_code_of_what_arrived() {
    let w = World::default();
    let f = w.fake().without("hc");
    mechanical(&w);
    w.put(12, 'a');
    w.put(13, 'b');
    w.edit(13, |p| p.check = "PENDING");
    submit(&f, "a1", 1, merge_intent(12, 'a', DAY));
    submit(&f, "b1", 1, merge_intent(13, 'b', DAY));
    // 常駐を起こせないので、待っている会話が自分で進める
    let (code, text) = run_wait(&f, 1, &opts(&[], 500));
    assert_eq!(code.unwrap(), 0, "{text}");
    assert!(
        text.contains("[pjp mq] owner/demo-repo #12 を merge した"),
        "{text}"
    );
    assert!(text.contains("常駐が無いので"), "{text}");
    assert!(text.contains("merge commit "), "{text}");
    assert!(
        text.contains("まだ待っている: owner/demo-repo #13 の merge"),
        "{text}"
    );
    assert!(w.sent().is_empty(), "待っている会話には送らない");
    // check が落ちたら、直す番号で終わる
    w.later(200, |s| s.prs.get_mut(&13).unwrap().check = "FAILURE");
    let (code, text) = run_wait(&f, 1, &opts(&["b1"], 500));
    assert_eq!(code.unwrap(), 20, "{text}");
    // もう届いた依頼を待ち直しても、同じ番号で終わる
    let (code, _) = run_wait(&f, 1, &opts(&["b1"], 500));
    assert_eq!(code.unwrap(), 20);
    // 待つものが無くても、直すように言われた PR を済んだと答えない
    let (code, text) = run_wait(&f, 1, &opts(&[], 500));
    assert_eq!(code.unwrap(), 20, "{text}");
    for want in ["待っている依頼は無い。前に", "#12 を merge した", "#13"] {
        assert!(text.contains(want), "{want}: {text}");
    }
    let mut as_json = opts(&[], 500);
    as_json.json = true;
    let v: Value = serde_json::from_str(run_wait(&f, 1, &as_json).1.trim()).unwrap();
    assert_eq!(
        (v["code"].as_u64(), v["events"][1]["pr"].as_u64()),
        (Some(20), Some(13))
    );
    // ほかの会話の知らせと、古い知らせは言い直さない
    let nothing = (0, "この会話の待っている依頼は無い\n".to_owned());
    let (code, text) = run_wait(&f, 2, &opts(&[], 500));
    assert_eq!((code.unwrap(), text), nothing);
    f.advance(RETELL_SECS);
    let (code, text) = run_wait(&f, 1, &opts(&[], 500));
    assert_eq!((code.unwrap(), text), nothing);
    let v: Value = serde_json::from_str(run_wait(&f, 1, &as_json).1.trim()).unwrap();
    assert_eq!(v, json!({"code": 0, "events": [], "waiting": []}));
    let (code, _) = run_wait(&f, 1, &opts(&["nope"], 500));
    assert_eq!(code.unwrap_err().code(), exit::CONFIG);
    // ほかの repo の置き場が新しい形でも、自分の待ちは止めない (名指しすれば失敗)
    let other = f.state().join("mq/repos/github.com/owner/newer");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("intents.jsonl"), "{\"schema\":2}\n").unwrap();
    let pr13_head = w.with(|s| s.prs[&13].head.clone());
    submit(
        &f,
        "c1",
        1,
        Intent::Merge {
            pr: 13,
            head: pr13_head,
            method: None,
            expires_at: at(DAY),
        },
    );
    let (code, text) = run_wait(&f, 1, &opts(&["c1"], 500));
    assert_eq!(code.unwrap(), 20, "{text}");
    let mut named = opts(&[], 5);
    named.repo = Some(RepoKey::parse("owner/newer").unwrap());
    let (code, _) = run_wait(&f, 1, &named);
    assert!(code.unwrap_err().message().contains("道具が古い"));
}

#[test]
fn wait_times_out_and_starts_the_worker_once() {
    let w = World::default();
    let f = w.fake().env("HC_TERMINAL_ID", "t1");
    mechanical(&w);
    w.put(12, 'a');
    w.edit(12, |p| p.check = "PENDING");
    submit(&f, "a1", 1, merge_intent(12, 'a', DAY));
    let (code, text) = run_wait(&f, 1, &opts(&[], 15));
    assert_eq!(code.unwrap(), wait_code::TIMEOUT, "{text}");
    assert!(text.contains("続けて待つなら打ち直す"), "{text}");
    // 起こした常駐が動き出すのを待つ間は、重ねて起こさない・自分で進めない
    assert_eq!(f.lines("hc run").len(), 1);
    assert!(f.lines("gh ").is_empty());
    assert!(
        Store::open(&f).unwrap().live_waiters().is_empty(),
        "印を片付ける"
    );
}

#[test]
fn a_wait_takes_over_when_the_started_worker_does_not_stay() {
    // hc は起こしたと言うが、常駐がすぐ終わる (裏の端末の環境に pjp が無いなど)
    let w = World::default();
    let f = w.fake().env("HC_TERMINAL_ID", "t1");
    mechanical(&w);
    w.put(12, 'a');
    submit(&f, "a1", 1, merge_intent(12, 'a', DAY));
    let (code, text) = run_wait(&f, 1, &opts(&[], 540));
    assert_eq!(code.unwrap(), 0, "{text}");
    assert!(text.contains("常駐を 2 回起こしても、すぐ終わる"), "{text}");
    assert_eq!(f.lines("hc run").len(), 2);
    assert!(f.now().unwrap() < at(60), "時間切れまで待たせない");
}

#[test]
fn a_turn_handed_out_before_the_wait_ends_it_at_once() {
    // 依頼してから待ちに入るまでの間に、常駐が番を渡した。ターンの途中 (working) の会話にはまだ送っておらず、様子を報せない会話には送ってある
    for (state, sent) in [(Some("working"), 0), (None, 1)] {
        let w = World::default();
        w.terminal("t1", "ABC-1", "hub");
        w.agent("t1", state);
        w.put(12, 'a');
        w.put(13, 'b');
        let worker = w.fake().env("HC_TERMINAL_ID", "t9");
        submit(&worker, "a1", 1, merge_intent(12, 'a', DAY));
        let store = Store::open(&worker).unwrap();
        let repo = store.repo(&key());
        let mut known = Contains::new();
        tick(&worker, &store, &repo, &mut known, Duration::ZERO).unwrap();
        assert_eq!(kinds(&worker), ["merge-turn"]);
        let f = w.fake_after(&worker).env("HC_TERMINAL_ID", "t1");
        let began = f.now().unwrap();
        // 札を返すまでは、待ち直しても同じ番で終わる
        for ids in [&["a1"][..], &[], &[]] {
            let (code, text) = run_wait(&f, 1, &opts(ids, 540));
            assert_eq!(code.unwrap(), wait_code::MERGE_TURN, "{state:?}: {text}");
            assert!(text.contains("gh pr merge 12"), "{text}");
        }
        assert_eq!(f.now().unwrap(), began, "{state:?}: 待たない");
        assert_eq!(w.sent().len(), sent, "{state:?}");
        // ほかの会話には、この番を見せない
        submit(&f, "b1", 2, merge_intent(13, 'b', DAY));
        let (code, text) = run_wait(&f, 2, &opts(&[], 5));
        assert_eq!(code.unwrap(), wait_code::TIMEOUT, "{text}");
        // 札が無くなれば (期限・返した)、ふつうに待つ
        repo.drop_lease().unwrap();
        let (code, text) = run_wait(&f, 1, &opts(&[], 5));
        assert_eq!(code.unwrap(), wait_code::TIMEOUT, "{text}");
    }
}

#[test]
fn a_turn_wakes_the_waiting_conversation() {
    let w = World::default();
    let f = w.fake().without("hc");
    w.put(12, 'a');
    submit(&f, "a1", 1, merge_intent(12, 'a', DAY));
    let mut json_opts = opts(&[], 100);
    json_opts.json = true;
    let (code, text) = run_wait(&f, 1, &json_opts);
    assert_eq!(code.unwrap(), wait_code::MERGE_TURN, "{text}");
    let v: Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(v["code"], 31);
    assert_eq!(v["events"][0]["kind"], "merge-turn");
    assert_eq!(v["events"][0]["code"], 31);
    assert_eq!(v["waiting"][0], "owner/demo-repo #12 の merge");
    let lease = Store::open(&f)
        .unwrap()
        .repo(&key())
        .lease()
        .unwrap()
        .unwrap();
    assert_eq!(lease.purpose, LeasePurpose::Merge);
}

#[test]
fn work_progresses_pending_release_after_resume_resets_worker_daily() {
    use crate::model::{WorkerDaily, jst_date};

    let w = World::default();
    w.terminal("t1", "ABC-1", "hub");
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
        p.title = "feat: add alpha".to_owned();
    });
    w.merge_by_hand(12, 0);
    let f = w.fake();
    let store = Store::open(&f).unwrap();
    let repo = store.repo(&key());
    let today = jst_date(f.now().unwrap());
    repo.update_circuit(|c| {
        c.release_breaker.trip("前の失敗", at(0));
        c.worker_daily = Some(WorkerDaily {
            date: today,
            count: 3,
        });
    })
    .unwrap();
    submit(&f, "r1", 1, release(&[12], ReleaseMode::Now, DAY));

    // 常駐稼働中 (worker.lock 保持中) に pjp mq resume を実行 → 遮断器解除＋日次カウンタ 0 リセットされ、次 tick で常駐がワーカーを起動する
    let f_resume = w.fake_after(&f).env("HC_TERMINAL_ID", "t1");
    w.with(move |s| {
        s.during_read = Some(Box::new(move || {
            let mut out = Vec::new();
            let mut err = Vec::new();
            let args = vec!["resume".to_owned(), "owner/demo-repo".to_owned()];
            let code = crate::cli::main(&f_resume, &args, &mut out, &mut err);
            assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
            let text = String::from_utf8(out).unwrap();
            assert!(
                text.contains("開いていた遮断器も閉じた")
                    && text.contains("release ワーカー日次カウンタもリセットした")
                    && text.contains("常駐が進める"),
                "{text}"
            );
        }));
    });
    // ワーカー起動後にタグが付いたことにして常駐を完了させる
    w.later(60, |s| s.do_tag("v1.3.0"));

    let (code, text) = run_work(&f);
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        w.with(|s| s.runs.len()),
        1,
        "常駐の次 tick でワーカーを起動する: {text}"
    );
    assert_eq!(kinds(&f), ["released"]);
    assert_eq!(repo.circuit().unwrap().worker_daily_count(at(60)), 1);
}
