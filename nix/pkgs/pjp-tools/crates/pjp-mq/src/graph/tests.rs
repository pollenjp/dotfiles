//! ## 確かめること
//!
//! - エッジトリガ重複抑止: 同じ状態・理由が毎 tick 繰り返されても `decision` ログが 1 件しか増えず、状態が変わったときだけ追記される。GitHub 観測エラー時は既存スロットを壊さない
//! - 結合シナリオ (会話 X & Y): 連続 merge + 自動 `update-branch` + 4 条件検証 + CI 登録猶予/CI 待ち + merge + `train` 合流 + debounce + tag release の一連が重複なくグラフ化される
//! - 追い越し: 先行 PR が CI 待ちの間に後続の Ready PR が追い越した判断が `overtake` ノードと `Overtake` エッジで可視化される
//! - エラー返却・停止 (`needs-fix`・`stale-approval`・`blocked`・`escalated`) とキュー破棄 (`canceled`・`expired`・`withdrawn`)、手動制御 (`pause`・`resume`・`flush`) が返却先会話・理由・メッセージ要旨ごと可視化される
//! - 旧形式 JSONL (`decision` レコード無し) を読み込んでも壊れず、既存イベントからグラフを構築できる
//! - HTML 出力は単一ファイル・ゼロ依存・厳格 CSP で、`</script>` や HTML タグ・`javascript:` URL 等の XSS ペイロードを無害化し、`innerHTML` を使わない
//! - CLI 引数 (`--date`・`--days`・`--pr`・`--format`・`--out`・`--open`・`<R>` 省略) とエラー検証が意図どおりに動く

use std::time::Duration;

use pjp_hc_child::mqbox::read_jsonl;
use serde_json::{Value, json};

use crate::cli;
use crate::decision_log::{
    DecisionPhase, DecisionRecord, DecisionState, DecisionTrace, TraceOrder,
};
use crate::execute::{Tick, tick};
use crate::graph::build::{BuildOptions, build_graph};
use crate::graph::model::{EdgeKind, LaneKind, NodeCategory};
use crate::graph::render_ascii::render_ascii;
use crate::graph::render_html::{escape_html, escape_json_for_script, render_html};
use crate::graph::render_mermaid::render_mermaid;
use crate::model::{
    CallerInfo, Intent, IntentRecord, MergeMethod, ReleaseMode, RepoKey, iso, jst_date,
};
use crate::observe::Contains;
use crate::store::{RepoStore, Store};
use crate::testutil::{Fake, World, at, ok, sha};

const R: &str = "acme/widget";
const DAY: i64 = 86_400;

struct Bench {
    store: Store,
    repo: RepoStore,
}

impl Bench {
    fn open(f: &Fake) -> Self {
        let store = Store::open(f).unwrap();
        let repo = store.repo(&RepoKey::parse(R).unwrap());
        Self { store, repo }
    }

    fn tick(&self, f: &Fake) {
        match tick(
            f,
            &self.store,
            &self.repo,
            &mut Contains::new(),
            Duration::ZERO,
        )
        .unwrap()
        {
            Tick::Done(_) => {}
            Tick::Busy => panic!("unexpected busy"),
        }
    }

    fn log_lines(&self) -> Vec<Value> {
        let path = self.store.log_file(None).expect("log file should exist");
        read_jsonl(&path, None).unwrap().0
    }

    fn decisions(&self) -> Vec<Value> {
        self.log_lines()
            .into_iter()
            .filter(|v| v["what"] == "decision")
            .collect()
    }
}

fn run_cli(f: &Fake, line: &str) -> (u8, String, String) {
    let args: Vec<String> = line.split_whitespace().map(ToOwned::to_owned).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = cli::main(f, &args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn conv_caller(name: &str, term: &str) -> CallerInfo {
    CallerInfo {
        via: "hc".to_owned(),
        ticket: Some(name.to_owned()),
        terminal: Some(term.to_owned()),
        machine: Some("host-a".to_owned()),
        ..CallerInfo::default()
    }
}

fn submit_intent(bench: &Bench, id: &str, secs: i64, caller: CallerInfo, intent: Intent) {
    let rec = IntentRecord {
        id: id.to_owned(),
        at: at(secs),
        caller,
        evidence: None,
        intent,
    };
    bench.repo.append_intent(&rec).unwrap();
    bench
        .store
        .audit(
            rec.at,
            Some(&bench.repo.key),
            "submit",
            rec.to_json(&bench.repo.key),
        )
        .unwrap();
}

fn merge_intent(pr: u64, head_ch: char) -> Intent {
    Intent::Merge {
        pr,
        head: sha(head_ch),
        method: Some(MergeMethod::Squash),
        expires_at: at(DAY),
    }
}

fn release_intent(prs: &[u64], mode: ReleaseMode) -> Intent {
    Intent::Release {
        requires: prs.to_vec(),
        mode,
        max_level: None,
        expires_at: at(DAY),
    }
}

#[test]
fn edge_trigger_dedup_suppresses_repeated_ticks_and_retriggers_on_change() {
    let mut ds = DecisionState::default();
    let trace_ci = |head: &str| {
        DecisionTrace::before(
            "merge:12",
            format!("wait_ci:{head}"),
            DecisionRecord::new("wait_ci", DecisionPhase::Ci, "check を待つ (ci / test)")
                .pr(12)
                .meta_str("head", head),
        )
    };
    let trace_settle = |head: &str| {
        DecisionTrace::after(
            "merge:12",
            format!("wait_ci_settle:{head}"),
            DecisionRecord::new("wait_ci_settle", DecisionPhase::Ci, "CI 登録猶予待ち")
                .pr(12)
                .meta_str("head", head),
        )
    };

    // 初回は出力される
    let e1 = ds.apply_traces(&[trace_settle("aaaa")], true);
    assert_eq!(e1.len(), 1);
    assert_eq!(e1[0].0, TraceOrder::AfterActions);
    assert_eq!(e1[0].1.decision, "wait_ci_settle");

    // 同じ状態・同じ fingerprint が続けば出力されない
    let e2 = ds.apply_traces(&[trace_settle("aaaa")], true);
    assert!(e2.is_empty(), "重複出力しない: {e2:?}");

    // 状態が wait_ci へ変わったら 1 件出力される
    let e3 = ds.apply_traces(&[trace_ci("aaaa")], true);
    assert_eq!(e3.len(), 1);
    assert_eq!(e3[0].1.decision, "wait_ci");

    // GitHub 観測エラー (prune_inactive = false) では既存スロットを消さない
    let e4 = ds.apply_traces(&[], false);
    assert!(e4.is_empty());
    let e5 = ds.apply_traces(&[trace_ci("aaaa")], true);
    assert!(e5.is_empty(), "復旧後も同じ状態なら重複出力しない: {e5:?}");

    // PR が一旦完了してアクティブから消えた後、再び同じ状態になったら再出力される
    assert!(ds.apply_traces(&[], true).is_empty());
    let e6 = ds.apply_traces(&[trace_ci("aaaa")], true);
    assert_eq!(e6.len(), 1);
}

#[test]
fn end_to_end_conv_x_and_y_update_branch_ci_merge_and_train_release() {
    let w = World::default();
    w.with(|s| {
        s.config = Some(
            "schema = 1\n[merge]\nmode = \"mechanical\"\nmethod = \"squash\"\nrequire_up_to_date = true\nauto_update_branch = true\n[release]\nstrategy = \"tag\"\ndebounce_seconds = 60\n"
                .to_owned(),
        );
        s.tags.push(("v1.0.0".to_owned(), sha('0'), Vec::new()));
    });
    w.terminal("t1", "CONV-X", "hub");
    w.terminal("t2", "CONV-Y", "hub");
    w.put(12, 'a');
    w.put(13, 'b');
    // 先行コミットで main が進み、#12・#13 とも最新 main に未追従にする
    w.with(|s| {
        s.advance_base(sha('1'), 0);
    });

    let f = w.fake();
    let bench = Bench::open(&f);
    let conv_x = conv_caller("CONV-X", "t1");
    let conv_y = conv_caller("CONV-Y", "t2");

    // 1. 会話 X から #12 merge + train release 依頼、会話 Y から #13 merge + train release 依頼
    submit_intent(&bench, "m12", 0, conv_x.clone(), merge_intent(12, 'a'));
    submit_intent(
        &bench,
        "r12",
        1,
        conv_x.clone(),
        release_intent(&[12], ReleaseMode::Train),
    );
    submit_intent(&bench, "m13", 2, conv_y.clone(), merge_intent(13, 'b'));
    submit_intent(
        &bench,
        "r13",
        3,
        conv_y.clone(),
        release_intent(&[13], ReleaseMode::Train),
    );

    // 2. Tick 1: #12 に対して自動 update-branch 実行 (#13 は先行更新待ち)
    f.advance(5);
    bench.tick(&f);
    let d1: Vec<String> = bench
        .decisions()
        .iter()
        .filter_map(|v| v["detail"]["decision"].as_str().map(ToOwned::to_owned))
        .collect();
    assert!(
        d1.contains(&"update_branch_start".to_owned()),
        "update_branch_start が出る: {d1:?}"
    );

    // 3. Tick 2: #12 の新 head を 4 条件検証通過 → CI 登録猶予待ち → 次に CI pending へ
    f.advance(5);
    bench.tick(&f);
    w.with(|s| {
        s.prs.get_mut(&12).unwrap().check = "PENDING";
    });
    f.advance(35);
    bench.tick(&f);
    let count_before_repeat = bench.decisions().len();
    // 同じ CI 待ちのままもう一度 tick しても重複出力しない (エッジトリガ)
    f.advance(10);
    bench.tick(&f);
    assert_eq!(
        bench.decisions().len(),
        count_before_repeat,
        "CI 待ち継続中は decision レコードが増えない"
    );

    // 4. #12 の CI 通過 → #12 を機械 merge
    w.with(|s| {
        s.prs.get_mut(&12).unwrap().check = "SUCCESS";
    });
    f.advance(10);
    bench.tick(&f);
    // merge により main が進む (simulate #12 merge commit on main)
    let m12_sha = w.with(|s| {
        let mc = s.prs[&12].merge_commit.clone().unwrap();
        s.advance_base(mc.clone(), 65);
        mc
    });
    assert!(!m12_sha.is_empty());

    // 5. #13 も最新 main へ update-branch → 4 条件検証 → CI 猶予 → merge
    f.advance(5);
    bench.tick(&f); // update-branch #13
    f.advance(5);
    bench.tick(&f); // accept updated head #13 + wait_ci_settle
    f.advance(35);
    bench.tick(&f); // merge #13
    w.with(|s| {
        let mc = s.prs[&13].merge_commit.clone().unwrap();
        s.advance_base(mc, 115);
    });

    // 6. train 合流 + debounce 待ち → 65 秒後にタグ作成 + release 完了通知 (会話 X・Y 両方へ)
    f.advance(5);
    bench.tick(&f); // release_train_joined + wait_release_debounce
    let count_in_debounce = bench.decisions().len();
    f.advance(5);
    bench.tick(&f); // まだ debounce 中: 重複出力しない
    assert_eq!(
        bench.decisions().len(),
        count_in_debounce,
        "debounce 継続中は decision が重複しない"
    );

    // debounce (60s) と head_runs (60s) を過ぎたらタグ作成 → release 完了
    f.advance(70);
    bench.tick(&f);

    let decisions = bench.decisions();
    let names: Vec<&str> = decisions
        .iter()
        .filter_map(|v| v["detail"]["decision"].as_str())
        .collect();
    for want in [
        "update_branch_start",
        "update_branch_verified",
        "wait_ci_settle",
        "wait_ci",
        "merge_succeeded",
        "release_train_joined",
        "wait_release_debounce",
        "release_tag_created",
        "release_completed",
    ] {
        assert!(names.contains(&want), "{want} が含まれるはず: {names:?}");
    }

    // 7. グラフ構築と 4 形式レンダラ検証
    let (code, json_out, err) = run_cli(&f, &format!("graph {R} --format json"));
    assert_eq!((code, err.as_str()), (0, ""));
    let parsed: Value = serde_json::from_str(&json_out).unwrap();
    let lanes = parsed["lanes"].as_array().unwrap();
    let lane_labels: Vec<&str> = lanes.iter().filter_map(|l| l["label"].as_str()).collect();
    assert!(lane_labels.contains(&"CONV-X (t1)"), "{lane_labels:?}");
    assert!(lane_labels.contains(&"CONV-Y (t2)"), "{lane_labels:?}");
    assert!(lane_labels.contains(&"pjp mq"), "{lane_labels:?}");
    assert!(lane_labels.contains(&"GitHub"), "{lane_labels:?}");

    let nodes = parsed["nodes"].as_array().unwrap();
    // #12 の merge_succeeded は重複せず 1 件だけ
    let merged_12 = nodes
        .iter()
        .filter(|n| n["kind"] == "merge_succeeded" && n["pr"] == 12)
        .count();
    assert_eq!(merged_12, 1, "merge_succeeded #12 は重複統合されて 1 件");
    // release_completed は会話 X と会話 Y の 2 件
    let rel_done: Vec<&str> = nodes
        .iter()
        .filter(|n| n["kind"] == "release_completed")
        .filter_map(|n| n["caller_labels"][0].as_str())
        .collect();
    assert_eq!(
        rel_done.len(),
        2,
        "会話 X・Y 双方へ release 完了通知: {rel_done:?}"
    );
    assert!(rel_done.contains(&"CONV-X (t1)") && rel_done.contains(&"CONV-Y (t2)"));

    // ASCII 出力に一連のストーリーが含まれる
    let (code, ascii_out, err) = run_cli(&f, &format!("graph {R} --format ascii"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        ascii_out.contains("CONV-X (t1)")
            && ascii_out.contains("CONV-Y (t2)")
            && ascii_out.contains("update-branch #12")
            && ascii_out.contains("新 head 4条件検証通過 #12")
            && ascii_out.contains("CI 待ち #12")
            && ascii_out.contains("Merge 完了 #12")
            && ascii_out.contains("Merge 完了 #13")
            && ascii_out.contains("Train 合流")
            && ascii_out.contains("タグ作成 v1.0.1"),
        "{ascii_out}"
    );

    // Mermaid 出力が sequenceDiagram として整っている
    let (code, mmd_out, err) = run_cli(&f, &format!("graph {R} --format mermaid"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(mmd_out.starts_with("sequenceDiagram\n"), "{mmd_out}");
    assert!(
        mmd_out.contains("participant C1 as CONV-X (t1)")
            && mmd_out.contains("participant C2 as CONV-Y (t2)")
            && mmd_out.contains("participant MQ as pjp mq")
            && mmd_out.contains("participant GH as GitHub"),
        "{mmd_out}"
    );

    // --pr 12 フィルタで PR #12 に関係する流れだけ抽出できる
    let (code, pr12_json, err) = run_cli(&f, &format!("graph {R} --pr 12 --format json"));
    assert_eq!((code, err.as_str()), (0, ""));
    let pr12_v: Value = serde_json::from_str(&pr12_json).unwrap();
    let pr12_nodes = pr12_v["nodes"].as_array().unwrap();
    assert!(
        pr12_nodes
            .iter()
            .any(|n| n["pr"] == 12 && n["kind"] == "merge_succeeded")
    );
    assert!(
        !pr12_nodes
            .iter()
            .any(|n| n["pr"] == 13 && n["kind"] == "merge_succeeded"),
        "PR #13 単独ノードは除外される"
    );
}

#[test]
fn overtake_when_earlier_pr_waits_for_ci() {
    let w = World::default();
    w.with(|s| {
        s.config = Some(
            "schema = 1\n[merge]\nmode = \"mechanical\"\nmethod = \"squash\"\nrequire_up_to_date = false\n"
                .to_owned(),
        );
    });
    w.terminal("t1", "CONV-X", "hub");
    w.terminal("t2", "CONV-Y", "hub");
    w.put(12, 'a');
    w.put(13, 'b');
    w.with(|s| {
        // #12 は CI 実行中、#13 は Ready
        s.prs.get_mut(&12).unwrap().check = "PENDING";
    });

    let f = w.fake();
    let bench = Bench::open(&f);
    submit_intent(
        &bench,
        "m12",
        0,
        conv_caller("CONV-X", "t1"),
        merge_intent(12, 'a'),
    );
    submit_intent(
        &bench,
        "m13",
        1,
        conv_caller("CONV-Y", "t2"),
        merge_intent(13, 'b'),
    );

    f.advance(5);
    bench.tick(&f);

    let graph = build_graph(&bench.log_lines(), &BuildOptions::default());
    let overtake = graph
        .nodes
        .iter()
        .find(|n| n.kind == "overtake")
        .expect("overtake ノードがある");
    assert_eq!(overtake.pr, Some(13));
    assert_eq!(overtake.overtaken_prs, vec![12]);
    assert!(
        graph
            .edges
            .iter()
            .any(|e| e.kind == EdgeKind::Overtake && e.to == overtake.id),
        "追い越しエッジが張られる: {:?}",
        graph.edges
    );
}

#[test]
fn error_return_and_stop_captures_reason_caller_and_message() {
    let w = World::default();
    w.with(|s| {
        s.config = Some(
            "schema = 1\n[merge]\nmode = \"mechanical\"\nmethod = \"squash\"\nrequire_up_to_date = false\n"
                .to_owned(),
        );
    });
    w.terminal("t1", "CONV-X", "hub");
    w.terminal("t2", "CONV-Y", "hub");
    w.terminal("t3", "CONV-Z", "hub");
    w.put(21, 'a');
    w.put(22, 'b');
    w.put(23, 'c');
    w.with(|s| {
        // #21 競合 → needs-fix
        s.prs.get_mut(&21).unwrap().mergeable = "CONFLICTING";
        s.prs.get_mut(&21).unwrap().merge_state = "DIRTY";
        // #22 承認後に別 head へ push → stale-approval
        s.prs.get_mut(&22).unwrap().head = sha('x');
        // #23 draft → blocked
        s.prs.get_mut(&23).unwrap().draft = true;
    });

    let f = w.fake();
    let bench = Bench::open(&f);
    submit_intent(
        &bench,
        "m21",
        0,
        conv_caller("CONV-X", "t1"),
        merge_intent(21, 'a'),
    );
    submit_intent(
        &bench,
        "m22",
        1,
        conv_caller("CONV-Y", "t2"),
        merge_intent(22, 'b'),
    );
    submit_intent(
        &bench,
        "m23",
        2,
        conv_caller("CONV-Z", "t3"),
        merge_intent(23, 'c'),
    );

    f.advance(5);
    bench.tick(&f);

    let graph = build_graph(&bench.log_lines(), &BuildOptions::default());
    let find_err = |kind: &str, pr: u64| {
        graph
            .nodes
            .iter()
            .find(|n| n.kind == kind && n.pr == Some(pr))
            .unwrap_or_else(|| panic!("{kind} #{pr} が見つからない: {:?}", graph.nodes))
    };

    let nf = find_err("return_needs_fix", 21);
    assert_eq!(nf.category, NodeCategory::Error);
    assert_eq!(nf.caller_labels, vec!["CONV-X (t1)"]);
    assert!(nf.reason.contains("競合"), "{}", nf.reason);
    assert!(
        nf.message
            .as_deref()
            .is_some_and(|m| m.contains("pjp mq submit merge"))
    );

    let sa = find_err("return_stale_approval", 22);
    assert_eq!(sa.caller_labels, vec!["CONV-Y (t2)"]);
    assert!(sa.reason.contains("head が替わった"), "{}", sa.reason);
    assert!(sa.message.as_deref().is_some_and(|m| m.contains("--head")));

    let bl = find_err("return_blocked", 23);
    assert_eq!(bl.caller_labels, vec!["CONV-Z (t3)"]);
    assert!(bl.reason.contains("draft"), "{}", bl.reason);

    // いずれも Return エッジが張られ、ASCII 出力に返却先とメッセージが出る
    for target in [nf, sa, bl] {
        assert!(
            graph
                .edges
                .iter()
                .any(|e| e.kind == EdgeKind::Return && e.to == target.id),
            "Return エッジがある: {}",
            target.kind
        );
    }
    let ascii = render_ascii(&graph);
    assert!(ascii.contains("エラー返却 (needs-fix) #21"), "{ascii}");
    assert!(ascii.contains("返却/詳細:"), "{ascii}");
    assert!(ascii.contains("CONV-X (t1)"), "{ascii}");
}

#[test]
fn queue_discard_and_manual_control_flow() {
    let w = World::default();
    w.with(|s| {
        s.config = Some(
            "schema = 1\n[merge]\nmode = \"mechanical\"\nrequire_up_to_date = false\n".to_owned(),
        );
    });
    w.terminal("t1", "CONV-X", "hub");
    w.put(31, 'a');
    w.put(32, 'b');
    w.put(33, 'c');
    w.with(|s| {
        // #32 は merge されずに close → withdrawn
        s.prs.get_mut(&32).unwrap().state = "CLOSED";
    });

    let f = w.fake().env("HC_TERMINAL_ID", "t1");
    let bench = Bench::open(&f);
    let cx = conv_caller("CONV-X", "t1");

    // #31 は cancel で破棄、#32 は withdrawn で破棄、#33 は期限切れ (expired) で破棄
    submit_intent(&bench, "m31", 0, cx.clone(), merge_intent(31, 'a'));
    submit_intent(
        &bench,
        "c31",
        1,
        cx.clone(),
        Intent::Cancel {
            intent_ids: vec!["m31".to_owned()],
        },
    );
    submit_intent(&bench, "m32", 2, cx.clone(), merge_intent(32, 'b'));
    submit_intent(
        &bench,
        "m33",
        3,
        cx.clone(),
        Intent::Merge {
            pr: 33,
            head: sha('c'),
            method: None,
            expires_at: at(10),
        },
    );

    // 手動 pause → resume を挟んで tick
    let (code, _, err) = run_cli(&f, &format!("pause {R} --reason メンテナンス中"));
    assert_eq!((code, err.as_str()), (0, ""));
    f.advance(20); // m33 の期限切れを過ぎる
    bench.tick(&f); // pause 中の wait_paused が記録される
    let (code, _, err) = run_cli(&f, &format!("resume {R}"));
    assert_eq!((code, err.as_str()), (0, ""));
    bench.tick(&f);

    let graph = build_graph(&bench.log_lines(), &BuildOptions::default());
    let kinds: Vec<&str> = graph.nodes.iter().map(|n| n.kind.as_str()).collect();
    for want in [
        "control_pause",
        "wait_paused",
        "control_resume",
        "discard_canceled",
        "discard_withdrawn",
        "discard_expired",
    ] {
        assert!(kinds.contains(&want), "{want} が含まれる: {kinds:?}");
    }
    assert!(
        graph.edges.iter().any(|e| e.kind == EdgeKind::Discard),
        "Discard エッジがある: {:?}",
        graph.edges
    );
}

#[test]
fn legacy_jsonl_without_decision_records_builds_full_graph() {
    let repo = format!("github.com/{R}");
    let legacy_records = vec![
        json!({
            "schema": 1, "at": "2026-11-15T10:00:00+09:00", "repo": repo, "what": "submit",
            "detail": {
                "schema": 1, "id": "i1", "at": "2026-11-15T10:00:00+09:00", "repo": repo,
                "kind": "merge", "pr": 40, "head": sha('a'), "expires_at": "2026-11-15T16:00:00+09:00",
                "caller": {"via": "hc", "ticket": "CONV-X", "terminal": "t1", "machine": "host-a"}
            }
        }),
        json!({
            "schema": 1, "at": "2026-11-15T10:00:05+09:00", "repo": repo, "what": "submit",
            "detail": {
                "schema": 1, "id": "r1", "at": "2026-11-15T10:00:05+09:00", "repo": repo,
                "kind": "release", "requires": [40], "mode": "train", "expires_at": "2026-11-15T16:00:00+09:00",
                "caller": {"via": "hc", "ticket": "CONV-X", "terminal": "t1", "machine": "host-a"}
            }
        }),
        json!({
            "schema": 1, "at": "2026-11-15T10:00:10+09:00", "repo": repo, "what": "update-branch",
            "detail": {
                "pr": 40, "approved_head": sha('a'), "expected_head": sha('a'),
                "base_ref": "main", "attempt": 1, "max_attempts": 3, "ok": true
            }
        }),
        json!({
            "schema": 1, "at": "2026-11-15T10:00:25+09:00", "repo": repo, "what": "update-branch-accepted",
            "detail": {
                "pr": 40, "approved_head": sha('a'), "prev_head": sha('a'),
                "new_head": sha('b'), "base_parent": sha('1'), "attempts": 1
            }
        }),
        json!({
            "schema": 1, "at": "2026-11-15T10:01:30+09:00", "repo": repo, "what": "merge",
            "detail": {
                "pr": 40, "head": sha('b'), "method": "squash", "error": null,
                "seen": {"state": "MERGED", "mergeCommit": {"oid": sha('m')}, "url": "https://github.com/acme/widget/pull/40"}
            }
        }),
        json!({
            "schema": 1, "at": "2026-11-15T10:02:40+09:00", "repo": repo, "what": "spawn-release-worker",
            "detail": {
                "ok": true, "backend": "hc", "name": "pjp-mq-rel-widget", "terminal": "t99",
                "prs": [40], "base_tag": "v1.0.0"
            }
        }),
        json!({
            "schema": 1, "at": "2026-11-15T10:05:00+09:00", "repo": repo, "what": "release-pr-merge",
            "detail": {
                "kind": "bump-pr", "pr": 41, "head": sha('r'), "method": "squash", "error": null,
                "seen": {"state": "MERGED"}
            }
        }),
        json!({
            "schema": 1, "at": "2026-11-15T10:05:10+09:00", "repo": repo, "what": "create-tag",
            "detail": {"tag": "v1.1.0", "commit": sha('t'), "ok": true, "error": null}
        }),
        json!({
            "schema": 1, "at": "2026-11-15T10:05:11+09:00", "repo": repo, "what": "event",
            "detail": {
                "schema": 1, "id": "ev1", "at": "2026-11-15T10:05:11+09:00", "repo": repo,
                "kind": "released", "intent_ids": ["r1"],
                "targets": [{"via": "hc", "ticket": "CONV-X", "terminal": "t1", "machine": "host-a"}],
                "summary": "acme/widget を v1.1.0 で release した (#40 を含む)",
                "tag": "v1.1.0", "url": "https://github.com/acme/widget/releases/tag/v1.1.0"
            }
        }),
    ];

    let graph = build_graph(&legacy_records, &BuildOptions::default());
    assert_eq!(graph.meta.legacy_records, legacy_records.len());
    assert!(graph.lanes.iter().any(|l| l.kind == LaneKind::Worker));
    assert!(graph.lanes.iter().any(|l| l.label == "CONV-X (t1)"));
    assert_eq!(graph.nodes.len(), 9);
    assert!(!graph.edges.is_empty());

    let html = render_html(&graph);
    assert!(html.contains("Release Worker") && html.contains("v1.1.0"));
    let mmd = render_mermaid(&graph);
    assert!(mmd.contains("participant WK as Release Worker"));
    let ascii = render_ascii(&graph);
    assert!(ascii.contains("v1.1.0") && ascii.contains("Release ワーカー起動"));
}

#[test]
fn html_escapes_xss_payloads_and_blocks_javascript_urls() {
    let payload = "</script><img src=x onerror=alert(1)><!-- --><svg onload=alert(2)> & \" ' \u{2028}\u{2029}";
    let rec = json!({
        "schema": 1,
        "at": "2026-11-16T10:05:00+09:00",
        "repo": "github.com/acme/widget",
        "what": "decision",
        "detail": {
            "decision": "return_needs_fix",
            "phase": "error",
            "pr": 99,
            "intent_ids": ["i-xss"],
            "caller": {"via": "hc", "ticket": payload, "terminal": "t1"},
            "reason": payload,
            "message": payload,
            "url": "javascript:alert(1)"
        }
    });

    let graph = build_graph(&[rec], &BuildOptions::default());
    let html = render_html(&graph);

    // 厳格 CSP が入っている
    assert!(html.contains("Content-Security-Policy"));
    assert!(html.contains("default-src 'none'"));

    // 生の </script><img や <svg onload= が一切含まれない
    assert!(
        !html.contains("</script><img"),
        "script 脱出が遮断されている"
    );
    assert!(
        !html.contains("<img src=x"),
        "HTML インジェクションが遮断されている"
    );
    assert!(
        !html.contains("<svg onload="),
        "SVG インジェクションが遮断されている"
    );
    assert!(!html.contains('\u{2028}') && !html.contains('\u{2029}'));

    // クライアント JS は innerHTML 系や eval を一切使わない
    let script_body = html.rsplit("<script>").next().unwrap();
    for forbidden in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
        "eval(",
    ] {
        assert!(
            !script_body.contains(forbidden),
            "{forbidden} を使ってはいけない"
        );
    }

    // 埋め込み JSON は妥当な JSON として復元できる
    let json_start = html.find("id=\"mq-graph-data\">").unwrap() + "id=\"mq-graph-data\">".len();
    let json_end = html[json_start..].find("</script>").unwrap() + json_start;
    let embedded = &html[json_start..json_end];
    assert!(!embedded.contains('<') && !embedded.contains('>') && !embedded.contains('&'));
    let parsed: Value = serde_json::from_str(embedded).expect("埋め込み JSON が妥当");
    assert_eq!(parsed["nodes"][0]["pr"], 99);

    // ヘルパー単体検証
    assert_eq!(escape_html("<a&\"'>"), "&lt;a&amp;&quot;&#39;&gt;");
    assert_eq!(
        escape_json_for_script("</script>&\u{2028}"),
        "\\u003c/script\\u003e\\u0026\\u2028"
    );
}

#[test]
fn cli_options_date_days_out_open_and_validation() {
    let f = Fake::new(|argv| {
        if matches!(
            argv.first().map(String::as_str),
            Some("xdg-open" | "rundll32" | "open" | "wslview")
        ) {
            ok("")
        } else {
            panic!("unexpected cmd: {argv:?}")
        }
    });
    let store = Store::open(&f).unwrap();
    let repo_a = RepoKey::parse("acme/alpha").unwrap();
    let repo_b = RepoKey::parse("acme/beta").unwrap();

    // 2 日分のログを用意する (at(0) = 2026-11-16 JST, 1 日前 = 2026-11-15 JST)
    let yesterday = pjp_core::time::Timestamp {
        secs: at(0).secs - 86_400,
        nanos: 0,
    };
    let today = at(0);
    let d_yest = jst_date(yesterday);
    let d_today = jst_date(today);
    assert_ne!(d_yest, d_today);

    store
        .audit(
            yesterday,
            Some(&repo_a),
            "decision",
            DecisionRecord::new("queue_enqueued", DecisionPhase::Queue, "#1 の merge 依頼")
                .pr(1)
                .caller(conv_caller("CONV-A", "t1"))
                .to_json(),
        )
        .unwrap();
    store
        .audit(
            today,
            Some(&repo_b),
            "decision",
            DecisionRecord::new("queue_enqueued", DecisionPhase::Queue, "#2 の merge 依頼")
                .pr(2)
                .caller(conv_caller("CONV-B", "t2"))
                .to_json(),
        )
        .unwrap();

    // 1. <R> 省略 + --days 2 で両日・両 repo が統合される
    let (code, out, err) = run_cli(&f, "graph --days 2 --format json");
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["meta"]["dates"], json!([d_yest, d_today]));
    assert_eq!(v["nodes"].as_array().unwrap().len(), 2);

    // 2. --date で特定日のみ取得
    let (code, out, err) = run_cli(&f, &format!("graph --date {d_yest} --format json"));
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(v["nodes"][0]["repo"], "github.com/acme/alpha");

    // 3. 既定 (--format html, --out 省略) は <state>/mq/graphs/ へ出力し、--open で xdg-open を呼ぶ
    let (code, out, err) = run_cli(&f, &format!("graph acme/beta --date {d_today} --open"));
    assert_eq!((code, err.as_str()), (0, ""));
    let out_path = out.lines().next().unwrap().trim();
    assert!(
        out_path.contains("graphs") && out_path.ends_with(".html"),
        "{out}"
    );
    assert!(std::path::Path::new(out_path).exists());
    let opened: Vec<Vec<String>> = f
        .calls()
        .into_iter()
        .filter(|c| {
            matches!(
                c.first().map(String::as_str),
                Some("xdg-open" | "open" | "wslview")
            )
        })
        .collect();
    assert_eq!(opened.len(), 1, "{:?}", f.calls());
    assert_eq!(opened[0][1], out_path);

    // 4. Windows モードでの --open は rundll32 url.dll,FileProtocolHandler を使う
    let f_win = Fake::new(|argv| {
        if argv.first().map(String::as_str) == Some("rundll32") {
            ok("")
        } else {
            panic!("unexpected win cmd: {argv:?}")
        }
    })
    .beside(&f)
    .windows();
    let custom = f.state().join("custom.html");
    let (code, _, err) = run_cli(&f_win, &format!("graph --out {} --open", custom.display()));
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(custom.exists());
    assert_eq!(
        f_win.calls()[0],
        vec![
            "rundll32",
            "url.dll,FileProtocolHandler",
            &custom.display().to_string()
        ]
    );

    // 5. 引数バリデーションエラー (exit 2)
    for bad in [
        "graph --date 2026-11-16 --days 2",
        "graph --date 2026-02-30",
        "graph --days 0",
        "graph --format svg",
        "graph --format ascii --open",
        "graph --out - --open",
    ] {
        let (code, _, err) = run_cli(&f, bad);
        assert_eq!(code, pjp_core::exit::CONFIG, "{bad}: {err}");
    }

    // 6. --out - で HTML を標準出力へ出せる
    let (code, html_stdout, err) = run_cli(&f, &format!("graph --date {d_today} --out -"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(html_stdout.starts_with("<!DOCTYPE html>"), "{html_stdout}");

    // 7. ログが空のときはファイルを作らず終了コード 0
    let empty_f = Fake::quiet();
    let (code, out, err) = run_cli(&empty_f, "graph");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("まだ無い"), "{out}");
    assert!(!empty_f.state().join("mq/graphs").exists());
    let _ = iso(today);
}
