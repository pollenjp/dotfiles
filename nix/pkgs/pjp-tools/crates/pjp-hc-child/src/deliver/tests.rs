//! 入力欄の見分け (見本 composer.json) と、送った後に Enter を入れ直す並び (hc を偽物にして打つ形を見る)。

use std::cell::Cell;
use std::rc::Rc;

use serde_json::{Value, json};

use super::*;
use crate::hc::Hc;
use crate::testutil::{Fake, fail, ok};

/// 見本: 送った文と画面と、見分けの答え (このモジュールと panel の mod の send-check.js の、見分けの決まりの正)。
const CASES: &str = include_str!("composer.json");

#[test]
fn composer_matches_the_shared_cases() {
    let v: Value = serde_json::from_str(CASES).unwrap();
    let cases = v["cases"].as_array().unwrap();
    assert!(cases.len() >= 10, "見本が少ない: {}", cases.len());
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let text = c["text"].as_str().unwrap();
        let screen: Vec<&str> = c["screen"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap())
            .collect();
        let want = match c["want"].as_str().unwrap() {
            "holds" => Composer::Holds,
            "clear" => Composer::Clear,
            "missing" => Composer::Missing,
            w => panic!("{name}: 知らない want {w}"),
        };
        assert_eq!(
            composer(&screen.join("\n"), text),
            want,
            "{name}\n{}",
            screen.join("\n")
        );
    }
}

#[test]
fn limits_match_the_shared_cases() {
    // 2 つの実装が同じ値を持つ数
    let v: Value = serde_json::from_str(CASES).unwrap();
    let l = &v["limits"];
    let n = |k: &str| {
        l[k].as_u64()
            .unwrap_or_else(|| panic!("limits に {k} が無い"))
    };
    assert_eq!(n("tail_chars"), TAIL_CHARS as u64);
    assert_eq!(n("long_chars"), LONG_CHARS as u64);
    assert_eq!(n("max_enters"), u64::from(MAX_ENTERS));
    assert_eq!(u128::from(n("settle_ms")), SETTLE.as_millis());
    assert_eq!(u128::from(n("after_enter_ms")), AFTER_ENTER.as_millis());
}

#[test]
fn composer_reads_crlf_screens() {
    let screen = "\u{276f} 見本の文\r\n\u{2500}\u{2500}\u{2500}\r\n";
    assert_eq!(composer(screen, "見本の文"), Composer::Holds);
    assert_eq!(composer("", "見本の文"), Composer::Missing);
}

const CODEX_STUCK: &str =
    "› 前の文\n\n› [Pasted Content 1001 chars]\n\n  model-x default · ~\\work\\demo";
const CODEX_CLEAR: &str = "› 送った文の終わり\n\n• Working (0s • esc to interrupt)\n\n› Ask Codex to do anything\n\n  model-x default · ~\\work\\demo";

/// 長い文 (置き字で入力欄に残る見本)。
fn long_text() -> String {
    format!("{}送った文の終わり", "見本の長い文です。".repeat(30))
}

/// 偽の相手の端末 (t7)。`hc read` は `screens` を Enter を押した回数で選んで返し (最後のものを繰り返す)、`hc get` は `state` を返す。
struct Target {
    screens: Vec<&'static str>,
    state: &'static str,
    /// `hc send` の返り。
    reply: &'static str,
}

fn fake(t: Target) -> (Fake, Rc<Cell<usize>>) {
    let enters = Rc::new(Cell::new(0));
    let e = Rc::clone(&enters);
    let fake = Fake::new(move |argv| {
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        match a.as_slice() {
            ["hc", "send", ..] => ok(t.reply),
            ["hc", "get", "t7", "--json"] => ok(&json!({
                "address": "t7",
                "state": "live",
                "reported": true,
                "status": {"app": "codex", "state": t.state},
            })
            .to_string()),
            ["hc", "read", "t7", "--lines", "0", "--json"] => {
                let i = e.get().min(t.screens.len() - 1);
                ok(&json!({"text": t.screens[i], "complete": true}).to_string())
            }
            ["hc", "keys", "--json", "t7", "enter"] => {
                e.set(e.get() + 1);
                ok(r#"{"status":"idle","turn":3}"#)
            }
            _ => fail(127, &format!("偽物が知らないコマンド: {}", a.join(" "))),
        }
    });
    (fake, enters)
}

fn count(fake: &Fake, sub: &str) -> usize {
    fake.calls()
        .iter()
        .filter(|c| c.len() > 1 && c[0] == "hc" && c[1] == sub)
        .count()
}

#[test]
fn send_presses_enter_once_when_the_text_stayed() {
    let (fake, enters) = fake(Target {
        screens: vec![CODEX_STUCK, CODEX_CLEAR],
        state: "idle",
        reply: r#"{"started":false,"status":"idle","turn":3}"#,
    });
    let hc = Hc::new(&fake);
    let sent = send(&hc, &fake, "t7", &long_text()).unwrap().unwrap();
    assert_eq!((sent.after.clone(), sent.enters), (After::Taken, 1));
    assert_eq!(enters.get(), 1);
    assert_eq!(sent.started(), "false");
    assert!(!sent.moved());
    // 文は 1 回だけ送り (送り直さない)、Enter の前に状態と画面を見る
    assert_eq!(count(&fake, "send"), 1);
    let order: Vec<String> = fake
        .calls()
        .iter()
        .map(|c| c[..2.min(c.len())].join(" "))
        .collect();
    assert_eq!(
        order,
        [
            "hc send", "hc get", "hc read", "hc keys", "hc get", "hc read"
        ]
    );
    assert_eq!(fake.slept(), [SETTLE, AFTER_ENTER]);
}

#[test]
fn send_gives_up_after_two_enters() {
    let (fake, enters) = fake(Target {
        screens: vec![CODEX_STUCK],
        state: "idle",
        reply: r#"{"started":false,"status":"idle","turn":3}"#,
    });
    let hc = Hc::new(&fake);
    let sent = send(&hc, &fake, "t7", &long_text()).unwrap().unwrap();
    assert_eq!((sent.after, sent.enters), (After::Stuck, MAX_ENTERS));
    assert_eq!(enters.get(), 2);
    assert_eq!(count(&fake, "send"), 1);
    assert_eq!(count(&fake, "read"), 3);
}

#[test]
fn send_leaves_a_clear_field_alone() {
    let (fake, enters) = fake(Target {
        screens: vec![CODEX_CLEAR],
        state: "working",
        reply: r#"{"started":true,"status":"idle","turn":3}"#,
    });
    let hc = Hc::new(&fake);
    let sent = send(&hc, &fake, "t7", "送った文の終わり").unwrap().unwrap();
    assert_eq!((&sent.after, sent.enters), (&After::Taken, 0));
    assert_eq!(enters.get(), 0);
    assert_eq!(sent.reply["turn"], 3);
    assert!(sent.moved());
}

#[test]
fn send_also_checks_a_working_target() {
    // 作業中の Codex へ送ると started は true でも、文が入力欄に残ることがある
    let (fake, enters) = fake(Target {
        screens: vec![CODEX_STUCK, CODEX_CLEAR],
        state: "working",
        reply: r#"{"started":true,"status":"working","turn":6}"#,
    });
    let hc = Hc::new(&fake);
    let sent = send(&hc, &fake, "t7", &long_text()).unwrap().unwrap();
    assert_eq!((sent.after, sent.enters), (After::Taken, 1));
    assert_eq!(enters.get(), 1);
}

#[test]
fn send_never_presses_enter_on_a_blocked_target() {
    let (fake, enters) = fake(Target {
        screens: vec![CODEX_STUCK],
        state: "blocked",
        reply: r#"{"started":false,"status":"idle","turn":3}"#,
    });
    let hc = Hc::new(&fake);
    let sent = send(&hc, &fake, "t7", &long_text()).unwrap().unwrap();
    assert_eq!((sent.after, sent.enters), (After::Blocked, 0));
    assert_eq!(enters.get(), 0);
    // 確認の画面では画面も読まない
    assert_eq!(count(&fake, "read"), 0);
}

#[test]
fn send_without_a_field_does_not_press() {
    let (fake, _) = fake(Target {
        screens: vec!["PS C:\\work> echo hi\nhi\nPS C:\\work> "],
        state: "idle",
        reply: r#"{"started":null,"status":null,"turn":0}"#,
    });
    let hc = Hc::new(&fake);
    let sent = send(&hc, &fake, "t7", "echo hi").unwrap().unwrap();
    assert_eq!(sent.enters, 0);
    assert!(
        matches!(&sent.after, After::Unknown(why) if why.contains("入力欄")),
        "{:?}",
        sent.after
    );
    assert_eq!(sent.started(), "不明 (相手が状態を報告していない)");
    assert_eq!(count(&fake, "keys"), 0);
}

#[test]
fn send_refused_by_hc_checks_nothing() {
    let fake = Fake::new(|_| {
        fail(
            9,
            r#"{"error":{"kind":"blocked","message":"t7 is blocked"}}"#,
        )
    });
    let hc = Hc::new(&fake);
    let f = send(&hc, &fake, "t7", "続けて").unwrap().unwrap_err();
    assert!(f.blocked());
    assert_eq!(fake.calls().len(), 1);
    assert!(fake.slept().is_empty());
}

#[test]
fn send_survives_a_failing_check() {
    // 送った後に端末が消えた・画面を読めない: 失敗にせず、確かめられないとだけ返す (Enter は押さない)
    let fake = Fake::new(|argv| match argv.get(1).map(String::as_str) {
        Some("send") => ok(r#"{"started":false,"status":"idle","turn":3}"#),
        _ => fail(3, r#"{"error":{"kind":"not_found","message":"no t7"}}"#),
    });
    let hc = Hc::new(&fake);
    let sent = send(&hc, &fake, "t7", "続けて").unwrap().unwrap();
    assert_eq!(sent.after, After::Unknown("端末が無くなった".to_owned()));
    assert_eq!(count(&fake, "keys"), 0);
}
