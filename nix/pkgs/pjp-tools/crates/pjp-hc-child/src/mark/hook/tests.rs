//! pjp mark hook のテスト。hc を偽物にし、hook の入力 (stdin) は偽の Runner から渡す。

use std::time::Duration;

use pjp_core::exit::{CONFIG, OK};
use pjp_core::process::Output;
use serde_json::{Value, json};

use super::*;
use crate::testutil::{Fake, TempDir, fail, ok};

/// 偽の hc の場面。
#[derive(Clone)]
struct Hcs {
    labels: Value,
    /// hc get が落ちる (not_found でない失敗)。
    get_fails: bool,
    /// hc label が落ちる。
    label_fails: bool,
    /// ほかの端末 (子) の hc get の答え (住所, 答え)。
    others: Vec<(String, Value)>,
}

impl Default for Hcs {
    fn default() -> Self {
        Self {
            labels: json!({"pjp.role": "hub"}),
            get_fails: false,
            label_fails: false,
            others: Vec::new(),
        }
    }
}

fn with_labels(labels: Value) -> Hcs {
    Hcs {
        labels,
        ..Hcs::default()
    }
}

fn respond(h: &Hcs, argv: &[String]) -> Output {
    let a: Vec<&str> = argv.iter().map(String::as_str).collect();
    let boom = r#"{"error":{"kind":"internal","message":"boom"}}"#;
    match a.as_slice() {
        ["hc", "get", addr, ..] => {
            if h.get_fails {
                return fail(1, boom);
            }
            if addr.starts_with("nope") {
                return fail(3, r#"{"error":{"kind":"not_found","message":"no"}}"#);
            }
            if addr.starts_with("down/") {
                return fail(1, boom);
            }
            if let Some((_, v)) = h.others.iter().find(|(a, _)| a == addr) {
                return ok(&v.to_string());
            }
            ok(&json!({
                "address": addr,
                "name": "hub",
                "state": "live",
                "labels": h.labels,
                "parent": null,
                "status": {"state": "working"},
            })
            .to_string())
        }
        ["hc", "label", ..] => {
            if h.label_fails {
                fail(1, boom)
            } else {
                ok("{}")
            }
        }
        _ => fail(127, &format!("偽物が知らないコマンド: {}", a.join(" "))),
    }
}

fn fake(h: Hcs, stdin: Option<&[u8]>) -> Fake {
    let f = Fake::new(move |argv| respond(&h, argv)).env("HC_TERMINAL_ID", "t8");
    match stdin {
        Some(bytes) => f.stdin(bytes),
        None => f,
    }
}

/// `pjp mark hook <args>…` を打つ。
fn hook(f: &Fake, args: &[&str]) -> (u8, String, String) {
    let mut full = vec!["hook".to_owned()];
    full.extend(args.iter().map(|s| (*s).to_owned()));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::mark::main(f, &full, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// UserPromptSubmit の入力 (2026-11-19 に Windows で書き出した欄と同じ)。
fn prompt_input(prompt: &str) -> Vec<u8> {
    json!({
        "session_id": "s1",
        "transcript_path": "C:\\Users\\u\\.claude\\projects\\h\\s1.jsonl",
        "cwd": "C:\\Users\\u\\h",
        "prompt_id": "p1",
        "permission_mode": "bypassPermissions",
        "hook_event_name": "UserPromptSubmit",
        "prompt": prompt,
    })
    .to_string()
    .into_bytes()
}

/// Stop の入力。
fn stop_input(active: bool) -> Vec<u8> {
    json!({
        "session_id": "s1",
        "hook_event_name": "Stop",
        "stop_hook_active": active,
        "last_assistant_message": "済みました",
        "background_tasks": [],
        "session_crons": [],
    })
    .to_string()
    .into_bytes()
}

fn label_calls(f: &Fake) -> Vec<Vec<String>> {
    f.calls()
        .into_iter()
        .filter(|c| c[0] == "hc" && c[1] == "label")
        .collect()
}

/// stdout を、1 行の ASCII だけの JSON として読む。
fn output_json(out: &str) -> Value {
    assert!(out.ends_with('\n') && out.lines().count() == 1, "{out:?}");
    assert!(out.is_ascii(), "{out}");
    serde_json::from_str(out.trim()).unwrap()
}

/// 長い文が Claude Code の貼り付けの道を通ったときの包み (2026-11-19 に Windows で確かめた形)。
fn wrapped(s: &str) -> String {
    format!("<pasted_content id=\"17ee\">\n{s}\n</pasted_content id=\"17ee\">")
}

#[test]
fn from_user_rejects_child_reports_and_task_notifications() {
    for p in [
        "<hc from=\"wsl1/t13\">ABC-1: x</hc>",
        "<hc>x</hc>",
        "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>",
        "\n  <hc from=\"t2h\">x</hc>",
        "<hc from=\"t2h\"",
    ] {
        assert!(!from_user(p), "{p:?}");
        assert!(!from_user(&wrapped(p)), "包んだ {p:?}");
    }
}

#[test]
fn from_user_accepts_user_text() {
    for p in [
        "ふつうの答え",
        "#12 -> 案 A",
        "<bash-input>ls</bash-input>",
        "/compact",
        "<hcx>a</hcx>",
        "",
    ] {
        assert!(from_user(p), "{p:?}");
        assert!(from_user(&wrapped(p)), "包んだ {p:?}");
    }
    // 包みの中身がふつうの文 (ユーザーの貼り付け)・包みの前に書きかけ (hc が待ってから貼った)
    assert!(from_user(
        "<pasted_content id=\"1\">\n長い貼り付け\n</pasted_content id=\"1\">"
    ));
    assert!(from_user(
        "これ見て <pasted_content id=\"2\">\n<hc from=\"x\">y</hc>\n</pasted_content id=\"2\">"
    ));
}

#[test]
fn prompt_clears_asking_and_tells_it_in_one_line() {
    let f = fake(
        with_labels(json!({"pjp.role": "hub", "pjp.asking": "案 A と B のどちらで進めるか"})),
        Some(&prompt_input("A で")),
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    // 印を外すだけで、控えの label は残さない
    assert_eq!(
        label_calls(&f),
        [["hc", "label", "t8", "pjp.asking=", "--json"]]
    );
    let v = output_json(&out);
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    // 要旨は、まだ待つ問いを同じ字で付け直すのに使う
    for want in ["案 A と B のどちらで進めるか", "pjp mark asking"] {
        assert!(ctx.contains(want), "{want}: {ctx}");
    }
    // 印は外れているので、後始末のコマンドは頼まない
    assert!(!ctx.contains("answered"), "{ctx}");
    assert!(v.get("decision").is_none(), "{v}");
    assert_eq!(err, "");
}

#[test]
fn prompt_from_child_or_task_does_nothing() {
    let long_report = wrapped("<hc from=\"t2h\">長い子の報告</hc>");
    for p in [
        "<hc from=\"wsl1/t13\">ABC-1: x</hc>",
        long_report.as_str(),
        "<task-notification>x</task-notification>",
    ] {
        let f = fake(
            with_labels(json!({"pjp.asking": "どちらにするか"})),
            Some(&prompt_input(p)),
        );
        let (code, out, err) = hook(&f, &["prompt"]);
        assert_eq!((code, out.as_str(), err.as_str()), (OK, "", ""), "{p:?}");
        assert!(f.calls().is_empty(), "{p:?}: {:?}", f.calls());
    }
}

#[test]
fn prompt_without_asking_is_quiet() {
    for labels in [
        json!({"pjp.role": "hub"}),
        json!({"pjp.role": "hub", "pjp.asking": "  "}),
    ] {
        let f = fake(with_labels(labels), Some(&prompt_input("こんにちは")));
        let (code, out, err) = hook(&f, &["prompt"]);
        assert_eq!((code, out.as_str(), err.as_str()), (OK, "", ""));
        // hc get だけ
        assert_eq!(f.calls().len(), 1, "{:?}", f.calls());
        assert!(label_calls(&f).is_empty());
    }
}

#[test]
fn prompt_reads_bom_input() {
    // PowerShell が BOM を付けて流しても読む
    let mut input = "\u{feff}".as_bytes().to_vec();
    input.extend(prompt_input("A で"));
    let f = fake(
        with_labels(json!({"pjp.asking": "どちらにするか"})),
        Some(&input),
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    assert_eq!(label_calls(&f).len(), 1, "{err}");
    assert_eq!(
        output_json(&out)["hookSpecificOutput"]["hookEventName"],
        "UserPromptSubmit"
    );
}

/// 答えの後始末でターンを続けさせない。前の版の道具が残した label `pjp.asked` があっても、何もしない
/// 偽の Runner の砂場に、`pjp mq` の知らせの箱を置く (宛先はチケット ABC-1 の端末 t8)。
fn put_mq_event(f: &Fake, id: &str, summary: &str) {
    let dir = f
        .state_dir()
        .unwrap()
        .join("mq/repos/github.com/owner/demo-repo");
    std::fs::create_dir_all(&dir).unwrap();
    let ev = json!({
        "schema": 1,
        "id": id,
        "at": "2026-11-16T10:05:00+09:00",
        "kind": "merged",
        "repo": "github.com/owner/demo-repo",
        "pr": 12,
        "intent_ids": ["i1"],
        "targets": [{"via": "hc", "terminal": "t8", "ticket": "ABC-1", "machine": "host-a"}],
        "summary": summary,
    });
    let path = dir.join("outbox.jsonl");
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&format!("{ev}\n"));
    std::fs::write(path, text).unwrap();
}

#[test]
fn prompt_brings_unread_mq_notices_once() {
    // ユーザーの発言でなくても (子の報告が届いたときも) 差し込む
    for text in ["こんにちは", "<hc from=\"wsl1/t13\">ABC-2: x</hc>"] {
        let f = fake(
            with_labels(json!({"pjp.role": "hub"})),
            Some(&prompt_input(text)),
        );
        put_mq_event(&f, "e1", "owner/demo-repo #12 を merge した");
        let (code, out, err) = hook(&f, &["prompt"]);
        assert_eq!((code, err.as_str()), (OK, ""), "{text}");
        let ctx = output_json(&out)["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(ctx, "pjp mq: owner/demo-repo #12 を merge した", "{text}");
        // 2 回目は出ない
        let (_, out, _) = hook(&f, &["prompt"]);
        assert_eq!(out, "", "{text}");
    }
}

#[test]
fn prompt_brings_mq_notices_by_ticket_and_with_the_answer() {
    // 端末が替わった会話も、チケットで受け取る。答えを待つ印の知らせと 1 つの文脈にまとめる
    let f = fake(
        with_labels(
            json!({"pjp.role": "hub", "pjp.ticket": "ABC-1", "pjp.asking": "どちらにするか"}),
        ),
        Some(&prompt_input("A で")),
    )
    .env("HC_TERMINAL_ID", "t40");
    put_mq_event(&f, "e1", "owner/demo-repo #12 を merge した");
    let (_, out, err) = hook(&f, &["prompt"]);
    let ctx = output_json(&out)["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(ctx.contains("答えを待つ印"), "{ctx}");
    assert!(ctx.contains("\n\npjp mq: owner/demo-repo #12"), "{ctx}");
    assert_eq!(err, "");
    // 別のチケットの端末には出さない
    let f = fake(
        with_labels(json!({"pjp.role": "hub", "pjp.ticket": "ABC-9"})),
        Some(&prompt_input("こんにちは")),
    )
    .env("HC_TERMINAL_ID", "t40");
    put_mq_event(&f, "e1", "owner/demo-repo #12 を merge した");
    assert_eq!(hook(&f, &["prompt"]).1, "");
}

#[test]
fn a_pushed_mq_notice_is_not_the_user() {
    // 常駐が端末へ送った知らせで、答えを待つ印を外さない
    let text = crate::mqbox::tagged("[pjp mq] owner/demo-repo #12 を merge した (0123abc)");
    assert!(!from_user(&text));
    let f = fake(
        with_labels(json!({"pjp.role": "hub", "pjp.asking": "どちらにするか"})),
        Some(&prompt_input(&text)),
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!((code, out.as_str(), err.as_str()), (OK, "", ""));
    assert!(label_calls(&f).is_empty());
}

#[test]
fn prompt_without_the_mq_box_does_not_ask_hc() {
    // 箱のディレクトリが無ければ、子の報告では hc も起こさない
    let f = fake(
        Hcs::default(),
        Some(&prompt_input("<hc from=\"wsl1/t13\">ABC-1: x</hc>")),
    );
    assert_eq!(hook(&f, &["prompt"]).1, "");
    assert!(f.calls().is_empty(), "{:?}", f.calls());
}

#[test]
fn stop_never_continues_for_a_question() {
    for labels in [
        json!({"pjp.role": "hub", "pjp.asking": "まだ待つ問い"}),
        json!({"pjp.role": "hub", "pjp.asked": "前の版が残した控え"}),
    ] {
        for (input, want) in [
            (stop_input(false), ""),
            (stop_input(true), ""),
            // stop_hook_active の欄が無い
            (b"{}".to_vec(), ""),
            (
                agy_stop_input(false, "END_TURN"),
                "{\"decision\":\"allow\"}\n",
            ),
            (codex_stop_input(false), "{}\n"),
        ] {
            let f = fake(with_labels(labels.clone()), Some(&input));
            let (code, out, err) = hook(&f, &["stop"]);
            assert_eq!(
                (code, out.as_str(), err.as_str()),
                (OK, want, ""),
                "{labels}"
            );
            assert!(label_calls(&f).is_empty(), "{labels}: {:?}", f.calls());
        }
    }
}

/// 差し込む文は、することだけの 1 文にする (会話の終わりまで残り、往復のたびに読み直されるため)。字数は問いの要旨を除いたもの
#[test]
fn injected_context_stays_short() {
    let summary = "どちらにするか";
    let t = super::prompt_context(summary);
    let n = t.chars().count() - summary.chars().count();
    assert!(n <= 90, "{n} 字: {t}");
    for want in [summary, "pjp mark asking"] {
        assert!(t.contains(want), "{want}: {t}");
    }
}

#[test]
fn hooks_never_fail() {
    let labels = json!({"pjp.role": "hub", "pjp.asking": "x"});
    for event in ["prompt", "stop"] {
        let good = if event == "prompt" {
            prompt_input("答え")
        } else {
            stop_input(true)
        };
        let base = || with_labels(labels.clone());
        let cases: Vec<(&str, Fake)> = vec![
            ("stdin が端末", fake(base(), None)),
            ("stdin が空", fake(base(), Some(b""))),
            ("JSON でない", fake(base(), Some(b"not json"))),
            ("object でない", fake(base(), Some(b"[]"))),
            (
                "HC_TERMINAL_ID が無い",
                fake(base(), Some(&good)).env("HC_TERMINAL_ID", ""),
            ),
            ("hc が無い", fake(base(), Some(&good)).without("hc")),
            (
                "hc get が落ちる",
                fake(
                    Hcs {
                        get_fails: true,
                        ..base()
                    },
                    Some(&good),
                ),
            ),
            (
                "端末が無い",
                fake(base(), Some(&good)).env("HC_TERMINAL_ID", "nope1"),
            ),
            (
                "hc label が落ちる",
                fake(
                    Hcs {
                        label_fails: true,
                        ..base()
                    },
                    Some(&good),
                ),
            ),
        ];
        for (name, f) in cases {
            if event == "stop" && name == "hc label が落ちる" {
                // stop は label を書かない
                continue;
            }
            let (code, out, err) = hook(&f, &[event]);
            assert_eq!(code, OK, "{event} {name}: {err}");
            assert_eq!(out, "", "{event} {name}");
            assert!(
                err.starts_with(&format!("pjp mark hook {event}: ")),
                "{event} {name}: {err:?}"
            );
            assert_eq!(err.lines().count(), 1, "{event} {name}: {err:?}");
        }
    }
    // hook の名前が無い・知らない
    let f = fake(Hcs::default(), Some(b"{}"));
    for args in [&[][..], &["nope"][..]] {
        let (code, out, err) = hook(&f, args);
        assert_eq!((code, out.as_str()), (OK, ""), "{args:?}");
        assert!(err.starts_with("pjp mark hook: "), "{args:?}: {err}");
    }
    assert!(f.calls().is_empty(), "{:?}", f.calls());
}

#[test]
fn hook_ignores_extra_args() {
    let f = fake(
        with_labels(json!({"pjp.asking": "どちらにするか"})),
        Some(&prompt_input("A で")),
    );
    let (code, out, err) = hook(&f, &["prompt", "--bogus"]);
    assert_eq!(code, OK);
    assert!(err.contains("--bogus"), "{err}");
    assert_eq!(label_calls(&f).len(), 1);
    assert!(!out.is_empty());
}

#[test]
fn hook_waits_ten_seconds_for_hc() {
    let f = fake(
        with_labels(json!({"pjp.asking": "x"})),
        Some(&prompt_input("答え")),
    );
    let (code, _, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    let t = f.timeouts();
    // hc get と hc label
    assert_eq!(t.len(), 2, "{t:?}");
    assert!(
        t.iter().all(|d| *d == Some(Duration::from_secs(10))),
        "{t:?}"
    );
}

#[test]
fn usage_lists_hooks() {
    let f = fake(Hcs::default(), None);
    let run = |args: &[&str]| -> (u8, String, String) {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = crate::mark::main(&f, &args, &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    };
    for args in [&["--help"][..], &["hook", "--help"][..]] {
        let (code, out, _) = run(args);
        assert_eq!(code, OK, "{args:?}");
        for want in [
            "pjp mark hook prompt",
            "pjp mark hook stop",
            "pjp.asking を外し",
            "; exit 0",
        ] {
            assert!(out.contains(want), "{args:?} {want}: {out}");
        }
    }
    let (code, _, err) = run(&["nope"]);
    assert_eq!(code, CONFIG);
    assert!(err.contains("・hook"), "{err}");
}

fn agy_pre_invocation(last_user_input: &str) -> Vec<u8> {
    json!({
        "hookEventName": "PreInvocation",
        "conversationId": "c1",
        "workspacePaths": ["C:\\Users\\u\\h"],
        "lastUserInput": last_user_input,
    })
    .to_string()
    .into_bytes()
}

fn agy_stop_input(continuation_active: bool, reason: &str) -> Vec<u8> {
    json!({
        "hookEventName": "Stop",
        "conversationId": "c1",
        "continuationActive": continuation_active,
        "terminationReason": reason,
    })
    .to_string()
    .into_bytes()
}

#[test]
fn antigravity_pre_invocation_clears_asking_and_emits_json() {
    // 初回: pjp.asking あり + ユーザー発言 → 外して injectSteps を返す (ASCII のみ)
    let f = fake(
        with_labels(json!({"pjp.asking": "PR の方針を確認したい"})),
        Some(&agy_pre_invocation("案 A で進めて")),
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    assert!(err.is_empty(), "{err}");
    assert!(out.is_ascii(), "{out}");
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    let msg = v["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert!(msg.contains("PR の方針を確認したい"), "{msg}");
    assert_eq!(
        label_calls(&f),
        [["hc", "label", "t8", "pjp.asking=", "--json"]]
    );

    // 2 回目 (pjp.asking なし)・子報告・hc 失敗・lastUserInput なしはすべて {} を返して exit 0
    for (h, input) in [
        (
            with_labels(json!({"pjp.role": "hub"})),
            agy_pre_invocation("案 A で進めて"),
        ),
        (
            with_labels(json!({"pjp.asking": "方針"})),
            agy_pre_invocation("<hc from=\"t1\">子 A の報告</hc>"),
        ),
        (
            Hcs {
                labels: json!({"pjp.asking": "方針"}),
                get_fails: true,
                ..Hcs::default()
            },
            agy_pre_invocation("案 A で進めて"),
        ),
        (
            with_labels(json!({"pjp.asking": "方針"})),
            json!({"hookEventName": "PreInvocation"})
                .to_string()
                .into_bytes(),
        ),
    ] {
        let f = fake(h, Some(&input));
        let (code, out, _) = hook(&f, &["prompt"]);
        assert_eq!(code, OK);
        assert_eq!(out.trim(), "{}");
    }
}

/// agy の PreInvocation の入力 (`dir` は会話の dir。`num` はターンの中の何回目か)
fn agy_call(dir: &std::path::Path, num: u64, text: &str) -> Value {
    json!({
        "hookEventName": "PreInvocation", "conversationId": "c1", "rootConversationId": "c1",
        "artifactDirectoryPath": dir.to_string_lossy(), "invocationNum": num, "lastUserInput": text,
    })
}

#[test]
fn antigravity_acts_only_when_a_message_arrives() {
    let t = TempDir::new("agy-arrived");
    let dir = t.path().join("brain");
    std::fs::create_dir_all(&dir).unwrap();
    // (呼び出し, 答えを待つ印を外すか)。印は毎回付いている (会話が同じターンで付けた印も)
    let fork = {
        let mut v = agy_call(&dir, 0, "subagent への依頼");
        v["conversationId"] = json!("sub");
        v
    };
    let no_dir = |num| agy_call(&t.path().join("none"), num, "控えられない");
    for (input, clears) in [
        (agy_call(&dir, 0, "案 A で進めて"), true),
        (agy_call(&dir, 1, "案 A で進めて"), false),
        (agy_call(&dir, 2, "案 A で進めて"), false),
        // 途中に合流した発言は、番号が続いたまま字だけが替わる
        (agy_call(&dir, 3, "やはり案 B"), true),
        (agy_call(&dir, 4, "やはり案 B"), false),
        // 子の報告が合流しても、ユーザーの発言ではない
        (agy_call(&dir, 5, "<hc from=\"t1\">済み</hc>"), false),
        // 次のターンは、同じ字でも届いた時
        (agy_call(&dir, 0, "続けて"), true),
        (agy_call(&dir, 0, "続けて"), true),
        (fork, false),
        (no_dir(0), true),
        (no_dir(1), false),
    ] {
        let f = fake(
            with_labels(json!({"pjp.asking": "方針"})),
            Some(input.to_string().as_bytes()),
        );
        let (code, out, err) = hook(&f, &["prompt"]);
        assert_eq!((code, err.as_str()), (OK, ""), "{input}");
        assert_eq!(out.contains("injectSteps"), clears, "{input}: {out}");
        assert_eq!(label_calls(&f).len(), usize::from(clears), "{input}");
        if !clears {
            assert_eq!(out.trim(), "{}", "{input}");
            // 子の報告のほかは、hc も起こさない
            assert!(f.calls().is_empty(), "{input}: {:?}", f.calls());
        }
    }
}

#[test]
fn antigravity_stop_continues_once_then_allows_and_respects_termination_reason() {
    // 木に無い子がいる会話 (続けさせるわけがある)
    let stop = |input: Vec<u8>| {
        let f = hub_with_panel(&input, vec![], hub_row(json!([])));
        add_child(&f, "live", "nope/t13", "a");
        let (code, out, err) = hook(&f, &["stop"]);
        assert_eq!(code, OK, "{err}");
        assert!(out.is_ascii(), "{out}");
        serde_json::from_str::<Value>(out.trim()).unwrap()
    };
    let v = stop(agy_stop_input(false, "END_TURN"));
    assert_eq!(v["decision"], "continue");
    assert!(v["reason"].as_str().unwrap().contains("子 A"), "{v}");
    // 続けさせた回・ユーザーが止めた・エラーは通す
    for (active, reason) in [
        (true, "END_TURN"),
        (false, "USER_CANCELED"),
        (false, "ERROR"),
    ] {
        assert_eq!(
            stop(agy_stop_input(active, reason)),
            json!({"decision": "allow"}),
            "{active} {reason}"
        );
    }
    // hc 失敗も通す
    let f = fake(
        Hcs {
            get_fails: true,
            ..Hcs::default()
        },
        Some(&agy_stop_input(false, "END_TURN")),
    );
    let (code, out, _) = hook(&f, &["stop"]);
    assert_eq!((code, out.trim()), (OK, r#"{"decision":"allow"}"#));
}

fn codex_prompt_input(prompt: &str) -> Vec<u8> {
    json!({
        "session_id": "sess-1",
        "transcript_path": "/home/u/.codex/sessions/sess-1.jsonl",
        "cwd": "/home/u/h",
        "hook_event_name": "UserPromptSubmit",
        "model": "gpt-5.4",
        "turn_id": "turn-1",
        "prompt": prompt,
    })
    .to_string()
    .into_bytes()
}

fn codex_stop_input(active: bool) -> Vec<u8> {
    json!({
        "session_id": "sess-1",
        "transcript_path": "/home/u/.codex/sessions/sess-1.jsonl",
        "cwd": "/home/u/h",
        "hook_event_name": "Stop",
        "model": "gpt-5.4",
        "turn_id": "turn-1",
        "stop_hook_active": active,
        "last_assistant_message": "完了しました",
    })
    .to_string()
    .into_bytes()
}

#[test]
fn codex_prompt_clears_asking_and_emits_valid_json() {
    // ユーザー発言 + pjp.asking あり → 外して hookSpecificOutput を返す
    let f = fake(
        with_labels(json!({"pjp.asking": "Codex の方針確認"})),
        Some(&codex_prompt_input("案 A で進めて")),
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    assert!(err.is_empty(), "{err}");
    let v = output_json(&out);
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    assert!(
        v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("Codex の方針確認")
    );
    assert_eq!(label_calls(&f).len(), 1);

    // pjp.asking なし・子報告・hc 失敗・prompt なしでも valid JSON `{}` で exit 0
    for (h, input) in [
        (
            with_labels(json!({"pjp.role": "hub"})),
            codex_prompt_input("こんにちは"),
        ),
        (
            with_labels(json!({"pjp.asking": "方針"})),
            codex_prompt_input("<hc from=\"t1\">子 A の報告</hc>"),
        ),
        (
            Hcs {
                labels: json!({"pjp.asking": "方針"}),
                get_fails: true,
                ..Hcs::default()
            },
            codex_prompt_input("案 A"),
        ),
        (
            with_labels(json!({"pjp.asking": "方針"})),
            json!({"hook_event_name": "UserPromptSubmit", "turn_id": "turn-1"})
                .to_string()
                .into_bytes(),
        ),
    ] {
        let f = fake(h, Some(&input));
        let (code, out, _) = hook(&f, &["prompt"]);
        assert_eq!(code, OK);
        assert_eq!(out.trim(), "{}");
    }
}

#[test]
fn codex_stop_emits_empty_json_object_when_there_is_nothing_to_say() {
    // 続けさせる形 (decision: block) は stop_codex_blocks_once_for_panel_gaps が見る
    for h in [
        with_labels(json!({"pjp.role": "hub"})),
        Hcs {
            get_fails: true,
            ..Hcs::default()
        },
    ] {
        let f = fake(h, Some(&codex_stop_input(false)));
        let (code, out, _) = hook(&f, &["stop"]);
        assert_eq!((code, out.trim()), (OK, "{}"));
    }
}

// ---- panel の木の漏れ (mark/panel.rs) ----

use crate::ledger::{Ledger, Row};

/// この会話 (親のチケット ABC-1) の子の控えに子を足す (英字は A から振られる)。
fn add_child(f: &Fake, state: &str, terminal: &str, name: &str) {
    let dir = f.base().join("state").join("pjp").join("children");
    Ledger::open(&dir, "ABC-1")
        .unwrap()
        .reserve(|_| Row {
            state: state.to_owned(),
            terminal: terminal.to_owned(),
            name: name.to_owned(),
            ..Row::default()
        })
        .unwrap();
}

/// panel.json を書き、そのパスを返す。
fn write_panel(f: &Fake, rows: Value) -> String {
    let dir = f.base().join("panel");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("panel.json");
    let v = json!({"version": 1, "sections": [
        {"type": "work", "id": "work", "title": "チケット・進み具合・PR", "rows": rows}
    ]});
    std::fs::write(&path, v.to_string()).unwrap();
    path.to_string_lossy().into_owned()
}

fn panel_log(f: &Fake) -> Value {
    let p = f
        .base()
        .join("state")
        .join("pjp")
        .join("children")
        .join("ABC-1.panel.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// ハブ (チケット ABC-1) の場面。panel.json のパスは後から label に入れる。
fn hub_fake(stdin: &[u8], others: Vec<(String, Value)>) -> Fake {
    let h = Hcs {
        labels: json!({"pjp.role": "hub", "pjp.ticket": "ABC-1"}),
        others,
        ..Hcs::default()
    };
    fake(h, Some(stdin))
}

/// `hub_fake` の hc の答えを、panel の label 付きにして作り直す (控えと panel.json は同じ一時ディレクトリに残らないので、
/// 先にパスを決めてから作る)。
fn hub_with_panel(stdin: &[u8], others: Vec<(String, Value)>, rows: Value) -> Fake {
    // panel.json の置き場所は Fake の一時ディレクトリの下。Fake を作ってからでないとパスが決まらないので、偽の hc は
    // 共有のセルから label を読む
    let cell: std::rc::Rc<std::cell::RefCell<Value>> = std::rc::Rc::new(std::cell::RefCell::new(
        json!({"pjp.role": "hub", "pjp.ticket": "ABC-1"}),
    ));
    let c = cell.clone();
    let f = Fake::new(move |argv| {
        let h = Hcs {
            labels: c.borrow().clone(),
            others: others.clone(),
            ..Hcs::default()
        };
        respond(&h, argv)
    })
    .env("HC_TERMINAL_ID", "t8")
    .stdin(stdin);
    let path = write_panel(&f, rows);
    cell.borrow_mut()["pjp.panel"] = Value::String(path);
    f
}

fn child_term(addr: &str, name: &str, ticket: Option<&str>) -> (String, Value) {
    let mut labels = json!({"pjp.role": "child"});
    if let Some(t) = ticket {
        labels["pjp.ticket"] = json!(t);
    }
    (
        addr.to_owned(),
        json!({"address": addr, "name": name, "state": "live", "labels": labels, "parent": "t8"}),
    )
}

fn get_calls(f: &Fake, addr: &str) -> usize {
    f.calls()
        .iter()
        .filter(|c| c.len() > 2 && c[0] == "hc" && c[1] == "get" && c[2] == addr)
        .count()
}

fn hub_row(children: Value) -> Value {
    json!([{"id": "ABC-1", "title": "ハブ", "who": "ハブ", "children": children}])
}

#[test]
fn prompt_records_report_prs_and_points_out_missing_ones() {
    let report = "<hc from=\"host-a/t13\">ABC-2: PR を出した https://github.com/o/dotfiles/pull/5 \
                  (文書は https://github.com/o/notes/pull/9)</hc>";
    let f = hub_with_panel(
        &prompt_input(report),
        vec![],
        hub_row(json!([
            {"id": "A", "title": "子", "who": "子 A · host-a/t13", "children": [
                {"kind": "pr", "id": "notes#9", "url": "https://github.com/o/notes/pull/9"}
            ]}
        ])),
    );
    add_child(&f, "live", "host-a/t13", "a");
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    let v = output_json(&out);
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("子 A から"), "{ctx}");
    assert!(
        ctx.contains("dotfiles#5 (https://github.com/o/dotfiles/pull/5)"),
        "{ctx}"
    );
    assert!(!ctx.contains("notes#9"), "木にある PR は出さない: {ctx}");
    assert!(label_calls(&f).is_empty(), "答え待ちの印には触らない");
    let log = panel_log(&f);
    assert_eq!(log["prs"][0]["url"], "https://github.com/o/dotfiles/pull/5");
    assert_eq!(log["prs"][0]["letter"], "A");
    assert_eq!(log["prs"][1]["url"], "https://github.com/o/notes/pull/9");

    // 同じ報告がもう一度届いても控えは重ねない
    let (_, _, _) = hook(&f, &["prompt"]);
    assert_eq!(panel_log(&f)["prs"].as_array().unwrap().len(), 2);
}

#[test]
fn prompt_without_panel_only_records_prs() {
    let report = "<hc from=\"host-a/t13\">PR https://github.com/o/dotfiles/pull/5</hc>";
    let f = hub_fake(&prompt_input(report), vec![]);
    add_child(&f, "live", "host-a/t13", "a");
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    assert!(out.is_empty(), "{out}");
    assert_eq!(panel_log(&f)["prs"][0]["letter"], "A");

    // PR の無い報告・ユーザーの発言の URL は hc も控えも触らない
    for p in [
        "<hc from=\"host-a/t13\">進み具合だけ</hc>",
        "https://github.com/o/dotfiles/pull/6 を見て",
    ] {
        let f = hub_fake(&prompt_input(p), vec![]);
        let (code, out, _) = hook(&f, &["prompt"]);
        assert_eq!(code, OK);
        assert!(out.is_empty(), "{out}");
        assert!(
            !f.base()
                .join("state/pjp/children/ABC-1.panel.json")
                .exists()
        );
    }
}

#[test]
fn prompt_codex_and_antigravity_shapes_for_report_prs() {
    let report = "<hc from=\"host-a/t13\">PR https://github.com/o/dotfiles/pull/5</hc>";
    let agy =
        json!({"hookEventName": "PreInvocation", "invocationNum": 0, "lastUserInput": report})
            .to_string()
            .into_bytes();
    let f = hub_with_panel(&agy, vec![], hub_row(json!([])));
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    let v = output_json(&out);
    let msg = v["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert!(msg.contains("dotfiles#5"), "{msg}");
    assert!(
        msg.contains("host-a/t13 から"),
        "控えに無い送り手は住所で: {msg}"
    );

    // ターンの途中の呼び出し: 前の呼び出しで知らせた報告は知らせ直さず、合流した新しい報告は控えて知らせる
    let dir = f.base().join("brain");
    std::fs::create_dir_all(&dir).unwrap();
    let other = report.replace("pull/5", "pull/6");
    let mut f = f;
    for (num, text, told) in [
        (0, report, true),
        (1, report, false),
        (2, other.as_str(), true),
        (3, other.as_str(), false),
    ] {
        f = f.stdin(agy_call(&dir, num, text).to_string().as_bytes());
        let (_, out, _) = hook(&f, &["prompt"]);
        assert_eq!(out.contains("injectSteps"), told, "{num} {text}: {out}");
    }
    assert_eq!(panel_log(&f)["prs"].as_array().unwrap().len(), 2);
}

#[test]
fn stop_points_out_missing_children_tickets_and_prs_once() {
    let others = vec![
        child_term("host-a/t13", "a", Some("ABC-2")),
        child_term("host-a/t14", "b", None),
    ];
    let f = hub_with_panel(
        &stop_input(false),
        others,
        hub_row(json!([{"id": "B", "title": "子", "who": "子 B · host-a/t14"}])),
    );
    add_child(&f, "live", "host-a/t13", "a"); // A: 木に無い
    add_child(&f, "live", "host-a/t14", "b"); // B: 木にある
    add_child(&f, "cleaned", "host-a/t15", "c"); // C: 片付けた
    // 届いた PR の控え (A の PR・英字を控えていない B の PR (住所で当てる)・片付けた C の PR)
    let log = f.base().join("state/pjp/children/ABC-1.panel.json");
    std::fs::write(
        &log,
        json!({"prs": [
            {"url": "https://github.com/o/dotfiles/pull/5", "from": "host-a/t13", "letter": "A"},
            {"url": "https://github.com/o/dotfiles/pull/7", "from": "host-a/t14", "letter": ""},
            {"url": "https://github.com/o/dotfiles/pull/6", "from": "host-a/t15", "letter": "C"}
        ]})
        .to_string(),
    )
    .unwrap();

    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK, "{err}");
    let v = output_json(&out);
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "Stop");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("子 A (ABC-2)・dotfiles#5 (子 A)・dotfiles#7 (子 B)"),
        "{ctx}"
    );
    assert!(!ctx.contains("子 B ("), "{ctx}");
    assert!(
        !ctx.contains("dotfiles#6"),
        "片付けた子の PR は見ない: {ctx}"
    );
    assert!(label_calls(&f).is_empty());
    assert_eq!(get_calls(&f, "host-a/t13"), 1);
    assert_eq!(panel_log(&f)["tickets"]["A"], "ABC-2");

    // 同じ漏れでは 2 回目から続けさせない (チケットは控えから引くので A の端末は読み直さない)
    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK, "{err}");
    assert!(out.is_empty(), "{out}");
    assert_eq!(get_calls(&f, "host-a/t13"), 1);
}

#[test]
fn stop_points_out_a_child_row_without_its_ticket() {
    let f = hub_with_panel(
        &stop_input(false),
        vec![child_term("host-a/t13", "a", Some("ABC-2"))],
        hub_row(json!([{"id": "A", "title": "子", "who": "子 A · host-a/t13"}])),
    );
    add_child(&f, "live", "host-a/t13", "a");
    let (_, out, err) = hook(&f, &["stop"]);
    let v = output_json(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("子 A のチケット ABC-2"), "{ctx} / {err}");
}

#[test]
fn stop_with_everything_on_the_panel_lets_the_turn_end() {
    let f = hub_with_panel(
        &stop_input(false),
        vec![child_term("host-a/t13", "a", Some("ABC-2"))],
        hub_row(json!([{"id": "ABC-2", "title": "子", "who": "子 A · host-a/t13"}])),
    );
    add_child(&f, "live", "host-a/t13", "a");
    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK, "{err}");
    assert!(out.is_empty(), "{out}");
}

#[test]
fn stop_skips_children_on_a_machine_that_does_not_answer() {
    let f = hub_with_panel(&stop_input(false), vec![], hub_row(json!([])));
    add_child(&f, "live", "down/t1", "a");
    add_child(&f, "live", "down/t2", "b");
    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK, "{err}");
    assert!(err.contains("子 A の端末 (down/t1) を読めない"), "{err}");
    assert_eq!(get_calls(&f, "down/t2"), 0);
    let v = output_json(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("子 A・子 B"), "{ctx}");
}

#[test]
fn stop_does_nothing_without_a_readable_panel() {
    // label が無い (panel を開いていない・子・ハブの外)
    let f = hub_fake(&stop_input(false), vec![]);
    add_child(&f, "live", "host-a/t13", "a");
    let (code, out, _) = hook(&f, &["stop"]);
    assert_eq!(code, OK);
    assert!(out.is_empty(), "{out}");
    assert_eq!(get_calls(&f, "host-a/t13"), 0);

    // 壊れた panel.json: 木は比べない。欄の検査が、読めないことを 1 回だけ知らせる (panel の頭の「読めない」と同じ)
    let f = hub_with_panel(&stop_input(false), vec![], hub_row(json!([])));
    add_child(&f, "live", "host-a/t13", "a");
    let path = f.base().join("panel").join("panel.json");
    std::fs::write(&path, "{\"sections\": [\n").unwrap();
    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK);
    assert!(err.contains("を読めない"), "{err}");
    let v = output_json(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("- 誤り (全体): JSON として読めない: "),
        "{ctx}"
    );
    assert!(!ctx.contains("子 A"), "{ctx}");
    let (_, out, _) = hook(&f, &["stop"]);
    assert!(out.is_empty(), "同じ行では 2 回目から続けさせない: {out}");
    // 消えた panel.json
    std::fs::remove_file(&path).unwrap();
    let (code, out, _) = hook(&f, &["stop"]);
    assert_eq!(code, OK);
    assert!(out.is_empty(), "{out}");
}

// ---- panel の欄の検査 (mark/panel.rs の on_stop_check) ----

/// panel.json を sections ごと書き直す。
fn rewrite_panel(f: &Fake, sections: Value) {
    let path = f.base().join("panel").join("panel.json");
    std::fs::write(
        &path,
        json!({"version": 2, "sections": sections}).to_string(),
    )
    .unwrap();
}

#[test]
fn stop_points_out_panel_field_problems_once_per_line() {
    // 木の漏れは無い (子がいない) 場面で、メモの項目を知らない欄 text で書いた
    let f = hub_with_panel(&stop_input(false), vec![], hub_row(json!([])));
    rewrite_panel(
        &f,
        json!([
            {"type": "work", "id": "work", "rows": hub_row(json!([]))},
            {"type": "memo", "id": "memo", "items": [{"id": "m1", "label": "置き場所", "text": "C:\\x"}]}
        ]),
    );
    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK, "{err}");
    let v = output_json(&out);
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "Stop");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("- 警告 sections[memo].items[m1].text: 知らない欄 (メモの項目の欄は "),
        "{ctx}"
    );
    assert!(ctx.contains("pjp hub panel push"), "{ctx}");
    assert!(
        panel_log(&f)["nudged"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k.as_str().unwrap().starts_with("check:警告 sections[memo]")),
    );

    // 同じ行では 2 回目から続けさせない
    let (_, out, _) = hook(&f, &["stop"]);
    assert!(out.is_empty(), "{out}");

    // 新しい誤りが出れば、もう 1 回だけ (知らせた行も並べる)
    rewrite_panel(
        &f,
        json!([
            {"type": "memo", "id": "memo", "items": [{"id": "m1", "label": "置き場所", "text": "C:\\x"}, {"id": "m2"}]}
        ]),
    );
    let (_, out, _) = hook(&f, &["stop"]);
    let v = output_json(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("- 誤り sections[memo].items[m2].label: 要る欄が無い"),
        "{ctx}"
    );
    assert!(ctx.contains("items[m1].text"), "{ctx}");
    let (_, out, _) = hook(&f, &["stop"]);
    assert!(out.is_empty(), "{out}");

    // 直せば何も出さない
    rewrite_panel(
        &f,
        json!([{"type": "markdown", "id": "now", "text": "- a"}]),
    );
    let (_, out, _) = hook(&f, &["stop"]);
    assert!(out.is_empty(), "{out}");
}

#[test]
fn stop_panel_field_check_lists_at_most_ten_lines() {
    let f = hub_with_panel(&stop_input(false), vec![], hub_row(json!([])));
    let items: Vec<Value> = (0..12)
        .map(|i| json!({"id": format!("m{i}"), "label": "x", "text": "y"}))
        .collect();
    rewrite_panel(&f, json!([{"type": "memo", "id": "memo", "items": items}]));
    let (_, out, _) = hook(&f, &["stop"]);
    let v = output_json(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("items[m9].text") && !ctx.contains("items[m10].text"),
        "{ctx}"
    );
    assert!(ctx.contains("- ほか 2 件"), "{ctx}");
}

#[test]
fn stop_codex_blocks_once_for_panel_gaps() {
    let f = hub_with_panel(&codex_stop_input(false), vec![], hub_row(json!([])));
    add_child(&f, "live", "nope/t1", "a");
    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK, "{err}");
    let v = output_json(&out);
    assert_eq!(v["decision"], "block");
    assert!(v["reason"].as_str().unwrap().contains("子 A"), "{v}");
    let (_, out, _) = hook(&f, &["stop"]);
    assert_eq!(out.trim(), "{}");
}

#[test]
fn prompt_in_a_child_conversation_does_not_record_prs() {
    let report = "<hc from=\"host-a/t1\">PR https://github.com/o/dotfiles/pull/5</hc>";
    let f = fake(
        with_labels(json!({"pjp.role": "child", "pjp.ticket": "ABC-1"})),
        Some(&prompt_input(report)),
    );
    let (code, out, _) = hook(&f, &["prompt"]);
    assert_eq!(code, OK);
    assert!(out.is_empty(), "{out}");
    assert!(
        !f.base()
            .join("state/pjp/children/ABC-1.panel.json")
            .exists()
    );
}

// ---- panel を開いていない会話 (mark/panel_open.rs) ----------------------------------------------------------------

use std::cell::RefCell;
use std::rc::Rc;

use pjp_core::herdr::OPEN_COMMAND;

/// panel を開いていない会話の場面。
#[derive(Clone, Copy)]
struct Open {
    /// cwd がハブの中か (git config pjp.devtracker.repo があり、origin が無い)。
    hub: bool,
    /// herdr-app の home に mod pjp-hub-panel の main.js があるか。
    with_mod: bool,
    /// hc label が落ちる。
    label_fails: bool,
}

impl Default for Open {
    fn default() -> Self {
        Self {
            hub: true,
            with_mod: true,
            label_fails: false,
        }
    }
}

/// panel を使えるハブ (mod・herdr-app・pwsh がある) の会話。label は hc label で書き換わる (同じ入れ物を返す)。
fn open_fake(stdin: &[u8], labels: Value, o: Open) -> (Fake, Rc<RefCell<Value>>) {
    let state = Rc::new(RefCell::new(labels));
    let s = Rc::clone(&state);
    let f = Fake::new(move |argv| {
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        match a.as_slice() {
            ["hc", "get", addr, ..] => ok(&json!({
                "address": addr, "name": "hub", "state": "live", "labels": *s.borrow(),
                "parent": null, "status": {"state": "working"},
            })
            .to_string()),
            ["hc", "label", _, pairs @ .., "--json"] => {
                if o.label_fails {
                    return fail(1, r#"{"error":{"kind":"internal","message":"boom"}}"#);
                }
                for p in pairs {
                    let (k, v) = p.split_once('=').unwrap();
                    let mut labels = s.borrow_mut();
                    if v.is_empty() {
                        labels.as_object_mut().unwrap().remove(k);
                    } else {
                        labels[k] = json!(v);
                    }
                }
                ok("{}")
            }
            ["git", "-C", _, "config", "--get", "pjp.devtracker.repo"] => {
                if o.hub {
                    ok("~/h\n")
                } else {
                    fail(1, "")
                }
            }
            ["git", "-C", _, "remote"] => ok(""),
            _ => fail(127, &format!("偽物が知らないコマンド: {}", a.join(" "))),
        }
    })
    .env("HC_TERMINAL_ID", "t8")
    .stdin(stdin);
    if o.with_mod {
        let main = pjp_core::herdr::panel_mod_main(&f.base().join("herdr-app"));
        std::fs::create_dir_all(main.parent().unwrap()).unwrap();
        std::fs::write(&main, "// pjp-hub-panel\n").unwrap();
    }
    (f, state)
}

fn context_of(out: &str) -> String {
    output_json(out)["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn git_calls(f: &Fake) -> usize {
    f.calls().iter().filter(|c| c[0] == "git").count()
}

#[test]
fn prompt_points_a_hub_without_panel_to_the_open_command_once() {
    let (f, labels) = open_fake(&prompt_input("最初の質問"), json!({}), Open::default());
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    let ctx = context_of(&out);
    assert!(
        ctx.starts_with("pjp mark hook prompt: panel のまとめをまだ開いていない"),
        "{ctx}"
    );
    assert!(ctx.contains(OPEN_COMMAND), "{ctx}");
    assert_eq!(
        label_calls(&f),
        [["hc", "label", "t8", "pjp.panel.nudged=prompt", "--json"]]
    );
    assert_eq!(labels.borrow()["pjp.panel.nudged"], "prompt");
    // 次の発言では、もう知らせない (hc を 1 回読むだけ。git も打たない)
    let calls = f.calls().len();
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    assert!(out.is_empty(), "{out}");
    let again: Vec<Vec<String>> = f.calls()[calls..].to_vec();
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(again[0][1], "get");
}

#[test]
fn prompt_merges_the_answer_and_the_panel_contexts() {
    let (f, _) = open_fake(
        &prompt_input("案 A で"),
        json!({"pjp.role": "hub", "pjp.asking": "案を選ぶ"}),
        Open::default(),
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    let ctx = context_of(&out);
    let parts: Vec<&str> = ctx.split("\n\n").collect();
    assert_eq!(parts.len(), 2, "{ctx}");
    assert!(parts[0].contains("答えを待つ印 (❓) を外した"), "{ctx}");
    assert!(parts[1].contains(OPEN_COMMAND), "{ctx}");
}

#[test]
fn prompt_from_a_child_report_also_counts_as_the_first() {
    let (f, _) = open_fake(
        &prompt_input("<hc from=\"host-a/t13\">ABC-2: 進んだ</hc>"),
        json!({}),
        Open::default(),
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    assert!(context_of(&out).contains(OPEN_COMMAND), "{out}");
}

#[test]
fn panel_nudge_is_skipped_where_it_does_not_apply() {
    // panel を開いている (label pjp.panel がある): git も打たない
    let (f, _) = open_fake(
        &prompt_input("x"),
        json!({"pjp.panel": "/s/hub-panel/panel.json"}),
        Open::default(),
    );
    let (_, out, _) = hook(&f, &["prompt"]);
    assert!(out.is_empty(), "{out}");
    assert_eq!(git_calls(&f), 0);
    // mod の無いハブ (Linux のハブ・子のマシン): 子の報告では hc も打たない
    let (f, _) = open_fake(
        &prompt_input("<hc from=\"host-a/t13\">x</hc>"),
        json!({}),
        Open {
            with_mod: false,
            ..Open::default()
        },
    );
    let (_, out, _) = hook(&f, &["prompt"]);
    assert!(out.is_empty(), "{out}");
    assert!(f.calls().is_empty(), "{:?}", f.calls());
    // Windows のハブで pwsh (PowerShell 7) が PATH に無い・herdr-app が PATH に無い
    for (missing, windows) in [("pwsh", true), ("herdr-app", true), ("herdr-app", false)] {
        let (f, _) = open_fake(&prompt_input("x"), json!({}), Open::default());
        let f = f.without(missing).windows(windows);
        let (_, out, _) = hook(&f, &["prompt"]);
        assert!(out.is_empty(), "{missing} windows={windows}: {out}");
    }
    // Linux・macOS のハブは panel の手を Bash で打つので、pwsh が無くても知らせる
    let (f, _) = open_fake(&prompt_input("x"), json!({}), Open::default());
    let f = f.without("pwsh").windows(false);
    let (_, out, _) = hook(&f, &["prompt"]);
    // 出力は JSON (日本語は \u の escape) なので、開くコマンドの ASCII の頭で見る
    assert!(
        out.contains("pjp hub panel open --scratchpad"),
        "pwsh の無い Linux のハブ: {out}"
    );
    // 子の会話
    let (f, _) = open_fake(
        &prompt_input("x"),
        json!({"pjp.role": "child"}),
        Open::default(),
    );
    let (_, out, _) = hook(&f, &["prompt"]);
    assert!(out.is_empty(), "{out}");
    assert_eq!(git_calls(&f), 0);
    // ハブの外 (repo の checkout など)
    let (f, _) = open_fake(
        &prompt_input("x"),
        json!({}),
        Open {
            hub: false,
            ..Open::default()
        },
    );
    let (_, out, _) = hook(&f, &["prompt"]);
    assert!(out.is_empty(), "{out}");
    assert!(label_calls(&f).is_empty());
}

#[test]
fn panel_nudge_needs_a_hc_terminal() {
    // T3 Code の会話 (HC_TERMINAL_ID が無い)
    let (f, _) = open_fake(&prompt_input("x"), json!({}), Open::default());
    let f = f.env("HC_TERMINAL_ID", "");
    let (code, out, _) = hook(&f, &["prompt"]);
    assert_eq!(code, OK);
    assert!(out.is_empty(), "{out}");
    assert!(f.calls().is_empty(), "{:?}", f.calls());
}

#[test]
fn stop_continues_once_to_open_the_panel() {
    let (f, labels) = open_fake(
        &stop_input(false),
        json!({"pjp.panel.nudged": "prompt"}),
        Open::default(),
    );
    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK, "{err}");
    let v = output_json(&out);
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "Stop");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.starts_with("pjp mark hook stop: panel のまとめを開かないまま"),
        "{ctx}"
    );
    assert!(ctx.contains(OPEN_COMMAND), "{ctx}");
    assert_eq!(labels.borrow()["pjp.panel.nudged"], "prompt,stop");
    // 次のターンの終わりでは止めない
    let (_, out, _) = hook(&f, &["stop"]);
    assert!(out.is_empty(), "{out}");

    // 続けさせた回 (stop_hook_active) は知らせない
    let (f, _) = open_fake(&stop_input(true), json!({}), Open::default());
    let (_, out, _) = hook(&f, &["stop"]);
    assert!(out.is_empty(), "{out}");
    assert!(label_calls(&f).is_empty());
}

#[test]
fn panel_nudge_shapes_for_antigravity_and_codex() {
    let (f, _) = open_fake(&agy_pre_invocation("最初"), json!({}), Open::default());
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK, "{err}");
    let v = output_json(&out);
    let msg = v["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert!(msg.contains(OPEN_COMMAND), "{msg}");
    // 同じターンに PreInvocation がまた呼ばれても、もう知らせない
    let (_, out, _) = hook(&f, &["prompt"]);
    assert_eq!(out.trim(), "{}");

    let (f, _) = open_fake(&codex_stop_input(false), json!({}), Open::default());
    let (code, out, err) = hook(&f, &["stop"]);
    assert_eq!(code, OK, "{err}");
    let v = output_json(&out);
    assert_eq!(v["decision"], "block");
    assert!(v["reason"].as_str().unwrap().contains(OPEN_COMMAND), "{v}");
}

#[test]
fn panel_nudge_still_speaks_when_the_label_cannot_be_written() {
    let (f, _) = open_fake(
        &prompt_input("x"),
        json!({}),
        Open {
            label_fails: true,
            ..Open::default()
        },
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK);
    assert!(context_of(&out).contains(OPEN_COMMAND), "{out}");
    assert!(err.contains("pjp.panel.nudged は残せない"), "{err}");
}

// ---- Orca ハブの prompt hook (pjp mq 未読差し込み) ---------------------------------------------------------------

fn put_orca_mq_event(f: &Fake, id: &str, handle: &str, ticket: Option<&str>, summary: &str) {
    let dir = f
        .state_dir()
        .unwrap()
        .join("mq/repos/github.com/owner/demo-repo");
    std::fs::create_dir_all(&dir).unwrap();
    let mut target = json!({
        "via": "orca",
        "terminal": handle,
        "machine": "host-a",
    });
    if let Some(t) = ticket {
        target["ticket"] = json!(t);
    }
    let ev = json!({
        "schema": 1,
        "id": id,
        "at": "2026-11-16T10:05:00+09:00",
        "kind": "merged",
        "repo": "github.com/owner/demo-repo",
        "pr": 12,
        "intent_ids": ["i1"],
        "targets": [target],
        "summary": summary,
    });
    let path = dir.join("outbox.jsonl");
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&format!("{ev}\n"));
    std::fs::write(path, text).unwrap();
}

fn orca_hook_fake(display_name: &str, stdin: &[u8]) -> Fake {
    let name = display_name.to_owned();
    Fake::new(move |argv| {
        if argv.get(1..3).map(|s| s.join(" ")).as_deref() == Some("worktree current") {
            ok(&json!({
                "ok": true,
                "result": {
                    "worktree": {
                        "id": "r0::/w/o",
                        "displayName": name,
                        "path": "/w/o",
                        "comment": "答え待ち: 既存の確認",
                    }
                }
            })
            .to_string())
        } else {
            fail(127, &format!("想定外のコマンド: {}", argv.join(" ")))
        }
    })
    .env("ORCA_WORKTREE_ID", "r0::/w/o")
    .env("ORCA_TERMINAL_HANDLE", "term_hub")
    .stdin(stdin)
}

#[test]
fn orca_prompt_injects_unread_mq_notices_once_across_all_cli_formats() {
    // 1. Claude Code
    let f = orca_hook_fake("ABC-1 ハブ", &prompt_input("こんにちは"));
    put_orca_mq_event(
        &f,
        "e1",
        "term_hub",
        Some("ABC-1"),
        "owner/demo-repo #12 を merge した",
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!((code, err.as_str()), (OK, ""));
    assert_eq!(
        context_of(&out),
        "pjp mq: owner/demo-repo #12 を merge した"
    );
    // 既存の worktree.comment (asking) には触らない
    assert!(
        f.calls().iter().all(|c| !c.iter().any(|a| a == "set")),
        "orca worktree set は打たない: {:?}",
        f.calls()
    );
    // 2 回目は既読のため空出力
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!((code, out.as_str(), err.as_str()), (OK, "", ""));

    // 2. Antigravity (PreInvocation)
    let f = orca_hook_fake("ABC-1 ハブ", &agy_pre_invocation("こんにちは"));
    put_orca_mq_event(
        &f,
        "e1",
        "term_hub",
        Some("ABC-1"),
        "owner/demo-repo #12 を merge した",
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!((code, err.as_str()), (OK, ""));
    let v = output_json(&out);
    assert_eq!(
        v["injectSteps"][0]["systemMessage"]["systemMessage"],
        "pjp mq: owner/demo-repo #12 を merge した"
    );
    // 2 回目は既読のため {} を返す
    let (code, out, _) = hook(&f, &["prompt"]);
    assert_eq!((code, out.trim()), (OK, "{}"));

    // 3. Codex CLI (UserPromptSubmit)
    let f = orca_hook_fake("ABC-1 ハブ", &codex_prompt_input("こんにちは"));
    put_orca_mq_event(
        &f,
        "e1",
        "term_hub",
        Some("ABC-1"),
        "owner/demo-repo #12 を merge した",
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!((code, err.as_str()), (OK, ""));
    assert_eq!(
        context_of(&out),
        "pjp mq: owner/demo-repo #12 を merge した"
    );
    // 2 回目は既読のため {} を返す
    let (code, out, _) = hook(&f, &["prompt"]);
    assert_eq!((code, out.trim()), (OK, "{}"));
}

#[test]
fn orca_prompt_matches_by_ticket_and_survives_orca_cli_failure() {
    // 端末 handle が替わっても displayName から抽出したチケットで拾う
    let f =
        orca_hook_fake("ABC-1 ハブ", &prompt_input("続き")).env("ORCA_TERMINAL_HANDLE", "term_new");
    put_orca_mq_event(
        &f,
        "e1",
        "term_old",
        Some("ABC-1"),
        "owner/demo-repo #12 を merge した",
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!((code, err.as_str()), (OK, ""));
    assert_eq!(
        context_of(&out),
        "pjp mq: owner/demo-repo #12 を merge した"
    );

    // orca worktree current が失敗しても ORCA_TERMINAL_HANDLE 宛ての未読を拾える
    let f = Fake::new(|_| fail(1, "orca offline"))
        .env("ORCA_WORKTREE_ID", "r0::/w/o")
        .env("ORCA_TERMINAL_HANDLE", "term_hub")
        .stdin(&prompt_input("こんにちは"));
    put_orca_mq_event(
        &f,
        "e1",
        "term_hub",
        Some("ABC-1"),
        "owner/demo-repo #12 を merge した",
    );
    let (code, out, err) = hook(&f, &["prompt"]);
    assert_eq!(code, OK);
    assert!(err.contains("端末 handle だけで探す"), "{err}");
    assert_eq!(
        context_of(&out),
        "pjp mq: owner/demo-repo #12 を merge した"
    );
}

#[test]
fn orca_prompt_without_mq_box_does_not_call_orca() {
    for (input, want) in [
        (prompt_input("こんにちは"), ""),
        (agy_pre_invocation("こんにちは"), "{}\n"),
        (codex_prompt_input("こんにちは"), "{}\n"),
    ] {
        let f = orca_hook_fake("ABC-1 ハブ", &input);
        let (code, out, err) = hook(&f, &["prompt"]);
        assert_eq!((code, out.as_str(), err.as_str()), (OK, want, ""));
        assert!(f.calls().is_empty(), "{:?}", f.calls());
    }
}
