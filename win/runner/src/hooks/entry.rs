//! 1 回の起動で複数の hook を流す入口 (`claude-hook <名前> <名前>…`。`agy-hook`・`codex-hook` も、流す所 (`gather`) を使う)。
//!
//! hook を 1 本ずつ登録すると、shell の tool を 1 回打つたびに hook の数だけ exe が起きる。同じ event・matcher の hook を 1 件の登録にまとめ、
//! ここで並べて流して答えを 1 つに合わせる (dotfiles-private の ADR 174。Linux は `nix/files/claude/hooks/bash-hooks.sh`)。
//!
//! 1 つの検査の失敗をほかへ広げない:
//!
//! - 検査ごとに thread を分け、panic は検査ごとに受ける (その検査は答えなし)
//! - 検査ごとの時間切れ (`CHECK_LIMIT`) を持つ。登録の timeout (`steps::claude_hook::ENTRY_TIMEOUT_SECS`) より短いので、遅い検査があっても、ほかの
//!   検査の「止める」は必ず返る (外側の時間切れは出力を全部捨てる)。切った thread は、答えを出した後の process の終わりで消える。その thread が
//!   起こした git や gh は残りうるが、エージェントのパイプは継がせていない (`std_handles`) ので、エージェントは待たない
//! - 答えずに終わった検査 (時間切れ・ここまで届いた panic) は、名前を会話の画面に出す (`systemMessage`。文は Linux の入口と同じ)
//!
//! 答えの合わせ方 (`merge`) は Claude Code が別々の hook の答えを合わせるのと同じで、Linux の入口と揃える (下の試験が同じ答えを両方に渡す。
//! Antigravity と Codex CLI の合わせ方は `hooks::agy`・`hooks::codex`):
//! `permissionDecision` は deny > defer > ask > allow の一番強いもの (わけはその答えを出した hook の分だけを空行でつなぐ)、
//! `additionalContext` と `systemMessage` は全部を改行でつなぎ、ほかの欄は登録の順で先のもの。

use crate::process::Sys;
use serde_json::{Map, Value};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// 検査 1 つの時間切れ (Linux の入口の `dotfiles_hook_limit` と同じ)
pub const CHECK_LIMIT: Duration = Duration::from_secs(540);

/// 検査の thread の stack。Windows の exe の main (1 MB) より狭くしない (入れ子のコマンドを読む検査がある)
const STACK: usize = 8 * 1024 * 1024;

/// 名前つきの検査 (答えは hook の stdout の JSON の 1 行。黙るなら None)
pub type Check = (String, Arc<dyn Fn() -> Option<String> + Send + Sync>);

/// `names` の hook を同じ入力 `raw` で流し、合わせた答えを返す。1 つだけなら thread を起こさず、答えをそのまま返す
pub fn run(names: &[String], raw: &str, sys: &'static dyn Sys) -> Option<String> {
    if let [name] = names {
        return super::run(name, raw, sys);
    }
    let raw: Arc<str> = raw.into();
    let checks = names.iter().map(|name| {
        let (n, raw) = (name.clone(), Arc::clone(&raw));
        let check: Check = (name.clone(), Arc::new(move || super::run(&n, &raw, sys)));
        check
    });
    merged(gather(checks.collect(), CHECK_LIMIT, false))
}

/// 集めた答えを 1 つに合わせる。答えずに終わった検査があれば、知らせる文を末尾に足す
fn merged(got: Gathered) -> Option<String> {
    let mut answers: Vec<String> = got.answers.into_iter().map(|(_, a)| a).collect();
    if !got.failed.is_empty() {
        answers.push(format!(
            "{}\n",
            serde_json::json!({ "systemMessage": failed_notice(&got.failed) })
        ));
    }
    merge(&answers)
}

/// 答えずに終わった検査を知らせる文
pub fn failed_notice(names: &[String]) -> String {
    format!(
        "⚠ 答えずに終わった hook: {} (この検査は流れていない。ほかの hook は流れた)",
        names.join("・")
    )
}

/// 検査 1 つの今
#[derive(Clone)]
enum State {
    Running,
    Panicked,
    Answered(Option<String>),
}

/// 並べて流した検査の結果
pub struct Gathered {
    /// 検査の名前と答え (渡した順。黙った検査は無い)
    pub answers: Vec<(String, String)>,
    /// 答えずに終わった検査の名前 (渡した順)
    pub failed: Vec<String>,
}

/// 検査を並べて流し、答えを渡した順に集める。`limit` までに答えなかった検査は待たない。`first_only` なら、渡した順で最初の答えだけが要るので、
/// それが決まれば後ろの検査を待たない (答えはその 1 つだけになり、後ろの検査は答えずに終わったとも数えない)
pub fn gather(checks: Vec<Check>, limit: Duration, first_only: bool) -> Gathered {
    let deadline = Instant::now() + limit;
    let (tx, rx) = mpsc::channel();
    let mut done = vec![State::Running; checks.len()];
    for (i, (_, check)) in checks.iter().enumerate() {
        let run = |check: &Arc<dyn Fn() -> Option<String> + Send + Sync>| {
            catch_unwind(AssertUnwindSafe(|| check())).map_or(State::Panicked, State::Answered)
        };
        let (tx, in_thread) = (tx.clone(), Arc::clone(check));
        let spawned = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(move || {
                let _ = tx.send((i, run(&in_thread)));
            });
        if spawned.is_err() {
            // thread を作れなくても、検査は飛ばさない
            done[i] = run(check);
        }
    }
    drop(tx);
    // 前から見て、答えより先に、まだ流れている検査に当たれば待つ
    let undecided = |done: &[State]| {
        done.iter()
            .find(|s| match s {
                State::Running => true,
                State::Panicked => false,
                State::Answered(answer) => first_only && answer.is_some(),
            })
            .is_some_and(|s| matches!(s, State::Running))
    };
    while undecided(&done) {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok((i, state)) => done[i] = state,
            Err(_) => break,
        }
    }
    let mut got = Gathered {
        answers: Vec::new(),
        failed: Vec::new(),
    };
    for ((name, _), state) in checks.into_iter().zip(done) {
        match state {
            State::Running | State::Panicked => got.failed.push(name),
            State::Answered(None) => {}
            State::Answered(Some(answer)) => {
                got.answers.push((name, answer));
                if first_only {
                    break;
                }
            }
        }
    }
    got
}

/// 答えを 1 つに合わせる (上の「答えの合わせ方」)。1 つならそのまま返す。JSON の object でない答えは、2 つ以上のときは除く
fn merge(answers: &[String]) -> Option<String> {
    if let [one] = answers {
        return Some(one.clone());
    }
    let objects: Vec<Map<String, Value>> = answers
        .iter()
        .filter_map(|a| match serde_json::from_str(a.trim()) {
            Ok(Value::Object(m)) => Some(m),
            _ => None,
        })
        .collect();
    let specifics: Vec<&Map<String, Value>> = objects
        .iter()
        .filter_map(|o| o.get("hookSpecificOutput")?.as_object())
        .collect();
    let decision = ["deny", "defer", "ask", "allow"].into_iter().find(|d| {
        specifics
            .iter()
            .any(|s| text(s, "permissionDecision") == *d)
    });
    let reasons = joined(
        specifics
            .iter()
            .copied()
            .filter(|s| decision.is_some_and(|d| text(s, "permissionDecision") == d)),
        "permissionDecisionReason",
        "\n\n",
    );
    let contexts = joined(specifics.iter().copied(), "additionalContext", "\n");
    let messages = joined(objects.iter(), "systemMessage", "\n");

    let mut top = first_of(objects.iter())?;
    put(&mut top, "systemMessage", messages);
    if let Some(mut specific) = first_of(specifics.iter().copied()) {
        if let Some(d) = decision {
            specific.remove("permissionDecisionReason");
            put(&mut specific, "permissionDecision", d.to_string());
        }
        put(&mut specific, "permissionDecisionReason", reasons);
        put(&mut specific, "additionalContext", contexts);
        top.insert("hookSpecificOutput".to_string(), Value::Object(specific));
    }
    Some(format!("{}\n", Value::Object(top)))
}

fn text<'a>(m: &'a Map<String, Value>, key: &str) -> &'a str {
    m.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `key` の空でない文を `sep` でつなぐ
fn joined<'a>(maps: impl Iterator<Item = &'a Map<String, Value>>, key: &str, sep: &str) -> String {
    maps.map(|m| text(m, key))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

/// 欄ごとに、先の object のものを取る (object が 1 つも無ければ None)
fn first_of<'a>(maps: impl Iterator<Item = &'a Map<String, Value>>) -> Option<Map<String, Value>> {
    let mut all: Option<Map<String, Value>> = None;
    for m in maps {
        let all = all.get_or_insert_with(Map::new);
        for (k, v) in m {
            all.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    all
}

/// 空でない文だけを入れる
fn put(m: &mut Map<String, Value>, key: &str, value: String) {
    if !value.is_empty() {
        m.insert(key.to_string(), Value::String(value));
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 遅い (時間切れ)・panic する・壊れた JSON・object でない JSON・大きい出力の検査が混ざっても、ほかの検査の「止める」が返る。どの並びでも同じで、
    //!   時間切れの分より長く待たない。答えずに終わった検査の名前を画面に出し (文は Linux の入口と同じ)、黙った検査の名前は出さない
    //! - 最初の答えだけを集めるとき: 渡した順で最初の答えが決まれば、後ろの遅い検査を待たず、名前も出さない。前の検査が答えずに終われば名前が残る
    //! - 答えが 1 つなら 1 字も変えない。0 なら None
    //! - 合わせた答えが、同じ答えを出す偽の hook を並べた Linux の入口 (bash-hooks.sh) と同じ
    //! - 検査の時間切れは Linux の入口と同じ
    //! - 本物の hook: まとめて流した答えに、1 本ずつの答えの「止める」・わけ・文脈が全部入る。大きい入力・深い入れ子の入力でも落ちない

    use super::super::parity;
    use super::*;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::json;

    fn check(name: &str, f: impl Fn() -> Option<String> + Send + Sync + 'static) -> Check {
        (name.to_string(), Arc::new(f))
    }
    fn says(name: &str, answer: Value) -> Check {
        check(name, move || Some(format!("{answer}\n")))
    }
    fn deny(reason: &str) -> Value {
        decided("deny", reason)
    }
    fn decided(decision: &str, reason: &str) -> Value {
        json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": decision, "permissionDecisionReason": reason}})
    }
    fn parsed(answer: Option<String>) -> Value {
        serde_json::from_str(answer.expect("答えが無い").trim()).unwrap()
    }

    #[test]
    fn a_bad_check_never_hides_a_deny() {
        type Bad = fn() -> Option<String>;
        let bad: Vec<(&str, Bad)> = vec![
            ("遅い", || {
                std::thread::sleep(Duration::from_secs(20));
                Some("late".to_string())
            }),
            ("panic する", || panic!("わざと")),
            ("壊れた JSON", || Some("{not json\n".to_string())),
            ("object でない JSON", || Some("[1, 2]\n".to_string())),
            ("大きい出力", || Some("x".repeat(3_000_000))),
            ("黙る", || None),
        ];
        for (kind, f) in bad {
            for bad_first in [true, false] {
                let mut checks = vec![says("guard", deny("止める"))];
                checks.insert(usize::from(!bad_first), check("bad", f));
                let start = Instant::now();
                let got = gather(checks, Duration::from_millis(400), false);
                assert!(start.elapsed() < Duration::from_secs(10), "{kind}");
                let mut want = deny("止める");
                if ["遅い", "panic する"].contains(&kind) {
                    want["systemMessage"] = json!(failed_notice(&["bad".to_string()]));
                }
                assert_eq!(parsed(merged(got)), want, "{kind} (先: {bad_first})");
            }
        }
    }

    #[test]
    fn many_slow_checks_wait_once() {
        let slow = |n: &str| {
            check(n, || {
                std::thread::sleep(Duration::from_secs(20));
                None
            })
        };
        let checks = vec![
            slow("a"),
            slow("b"),
            says("guard", deny("止める")),
            slow("c"),
        ];
        let start = Instant::now();
        let got = gather(checks, Duration::from_millis(500), false);
        assert!(start.elapsed() < Duration::from_secs(10));
        let v = parsed(merged(got));
        assert_eq!(
            v["hookSpecificOutput"],
            deny("止める")["hookSpecificOutput"]
        );
        let names = ["a", "b", "c"].map(String::from);
        assert_eq!(v["systemMessage"], failed_notice(&names));
        // 文は Linux の入口と同じ
        let entry =
            std::fs::read_to_string(parity::repo_file("nix/files/claude/hooks/bash-hooks.sh"))
                .unwrap();
        let (head, tail) = v["systemMessage"]
            .as_str()
            .unwrap()
            .split_once("a・b・c")
            .unwrap();
        assert!(
            entry.contains(&format!("{head}${{names%・}}{tail}")),
            "{head} … {tail}"
        );
    }

    #[test]
    fn the_first_answer_ends_the_wait() {
        let slow = |n: &str| {
            check(n, || {
                std::thread::sleep(Duration::from_secs(20));
                Some("late".to_string())
            })
        };
        let quiet = check("quiet", || None);
        let bad = check("bad", || panic!("わざと"));
        let start = Instant::now();
        let got = gather(
            vec![
                quiet,
                bad,
                says("first", deny("1")),
                says("second", deny("2")),
                slow("slow"),
            ],
            Duration::from_secs(15),
            true,
        );
        assert!(start.elapsed() < Duration::from_secs(10));
        assert_eq!(got.failed, ["bad"]);
        assert_eq!(
            got.answers,
            [("first".to_string(), format!("{}\n", deny("1")))]
        );
        // 前の検査がまだ答えていなければ、後ろの答えが先に来ても待つ
        let late = check("late", || {
            std::thread::sleep(Duration::from_millis(300));
            Some("late".to_string())
        });
        let got = gather(
            vec![late, says("second", deny("2"))],
            Duration::from_secs(15),
            true,
        );
        assert_eq!(got.answers, [("late".to_string(), "late".to_string())]);
    }

    #[test]
    fn one_answer_is_untouched() {
        assert_eq!(merge(&[]), None);
        let one = "{\"b\": 1,  \"a\": 2}\n".to_string();
        assert_eq!(merge(std::slice::from_ref(&one)), Some(one));
        assert_eq!(merge(&["x".to_string(), "[1]".to_string()]), None);
    }

    #[test]
    fn merges_like_the_linux_entry() {
        let context = |c: &str| json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": c}});
        let message = |m: &str| json!({"systemMessage": m});
        let updated = |c: &str| json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "allow", "permissionDecisionReason": "ok", "updatedInput": {"command": c}}});
        let cases: Vec<(Vec<Value>, Value)> = vec![
            (vec![deny("a"), deny("b")], decided("deny", "a\n\nb")),
            (
                vec![
                    decided("allow", "a"),
                    decided("ask", "q"),
                    decided("defer", "f"),
                    deny("d"),
                ],
                deny("d"),
            ),
            (
                vec![
                    decided("allow", "a"),
                    decided("ask", "q"),
                    decided("defer", "f"),
                ],
                decided("defer", "f"),
            ),
            (
                vec![decided("allow", "a"), decided("ask", "q")],
                decided("ask", "q"),
            ),
            (vec![context("1"), context("2")], context("1\n2")),
            (vec![message("m1"), message("m2")], message("m1\nm2")),
            (
                vec![message("m"), deny("d"), context("c")],
                json!({"systemMessage": "m", "hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": "d", "additionalContext": "c"}}),
            ),
            (
                vec![updated("first"), updated("second")],
                json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "allow", "permissionDecisionReason": "ok\n\nok", "updatedInput": {"command": "first"}}}),
            ),
        ];
        // Linux の入口が PreToolUse で並べる hook の頭の 4 つに、答えを 1 つずつ言わせる
        let slots = [
            "nix-managed-guard",
            "ssh-agent-notice",
            "xref-guard",
            "op-reason-guard",
        ];
        for (answers, want) in cases {
            let lines: Vec<String> = answers.iter().map(|a| format!("{a}\n")).collect();
            assert_eq!(parsed(merge(&lines)), want, "{answers:?}");
            if !parity::available() {
                continue;
            }
            let bodies: Vec<String> = answers.iter().map(parity::says).collect();
            let hooks: Vec<(&str, &str)> = slots
                .into_iter()
                .zip(bodies.iter().map(String::as_str))
                .collect();
            let t = parity::deployed_with(&hooks);
            let script = t.path().join("bash-hooks.sh");
            let input = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}).to_string();
            let linux = parity::run_bash_args(&script, &["PreToolUse"], &input, &[]);
            assert_eq!(parity::parsed(&linux), Some(want), "{answers:?}");
        }
    }

    #[test]
    fn the_limit_follows_linux() {
        let entry =
            std::fs::read_to_string(parity::repo_file("nix/files/claude/hooks/bash-hooks.sh"))
                .unwrap();
        let limit = entry
            .lines()
            .find_map(|l| l.strip_prefix("dotfiles_hook_limit="))
            .expect("dotfiles_hook_limit が無い");
        assert_eq!(limit.parse::<u64>().unwrap(), CHECK_LIMIT.as_secs());
    }

    /// PreToolUse の shell の tool に登録する hook
    fn shell_hooks() -> Vec<String> {
        [
            "xref-guard",
            "gist-guard",
            "install-iac-guard",
            "public-vocab-guard",
            "lang-nudge",
            "ntn-auth-nudge",
            "ref-review-gate",
            "op-guard",
        ]
        .map(String::from)
        .to_vec()
    }

    fn leaked(home: &TempDir) -> &'static FakeSys {
        let home = home.path().to_string_lossy().into_owned();
        Box::leak(Box::new(
            FakeSys::new(|_| RunResult {
                exit: Exit::Code(0),
                output: Vec::new(),
            })
            .with_env("HOME", &home)
            .with_env("USERPROFILE", &home),
        ))
    }

    #[test]
    fn real_hooks_answer_the_same_together() {
        let t = TempDir::new("hook-entry-real");
        for skill in ["pjp-rust", "pjp-dep-release-age", "pjp-notion-profile"] {
            t.write(&format!(".claude/skills/{skill}/SKILL.md"), "x");
        }
        let sys = leaked(&t);
        let marks = t.path().join(".local/state/pjp-ntn-auth-nudge");
        for tool in ["Bash", "PowerShell"] {
            for command in [
                "ls -la",
                "gh gist create a.txt",
                "pip install foo",
                "op read op://a/b/c",
                "cargo add serde; ntn api v1/users",
                "op read x; gh gist create a.txt; pip install foo; cargo add serde; ntn api x",
            ] {
                let raw = json!({"session_id": "s", "cwd": t.path(), "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": {"command": command}}).to_string();
                let singles: Vec<Value> = shell_hooks()
                    .iter()
                    .filter_map(|n| super::super::run(n, &raw, sys))
                    .map(|a| serde_json::from_str(a.trim()).unwrap())
                    .collect();
                // 「この会話では済んだ」印を消してから、まとめて流す
                let _ = std::fs::remove_dir_all(&marks);
                let all = run(&shell_hooks(), &raw, sys);
                let _ = std::fs::remove_dir_all(&marks);
                let Some(all) = all else {
                    assert!(singles.is_empty(), "{tool} {command}: {singles:?}");
                    continue;
                };
                let all: Value = serde_json::from_str(all.trim()).unwrap();
                let got = |k: &str| {
                    all["hookSpecificOutput"][k]
                        .as_str()
                        .unwrap_or("")
                        .to_string()
                };
                assert!(!singles.is_empty(), "{tool} {command}: {all}");
                for s in &singles {
                    let s = &s["hookSpecificOutput"];
                    for key in [
                        "permissionDecision",
                        "permissionDecisionReason",
                        "additionalContext",
                    ] {
                        let part = s[key].as_str().unwrap_or("");
                        assert!(
                            got(key).contains(part),
                            "{tool} {command} {key}: {part}\n{all}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn huge_and_deep_inputs_do_not_kill_the_entry() {
        let t = TempDir::new("hook-entry-deep");
        let sys = leaked(&t);
        let deny = "gh gist create a.txt; op read op://a/b/c; ";
        let deep = |open: &str, close: &str, n: usize| {
            format!("{deny}echo {}x{}", open.repeat(n), close.repeat(n))
        };
        let commands = [
            format!("{deny}echo {}", "a ".repeat(500_000)),
            deep("$(", ")", 15_000),
            deep("`", "`", 25_000),
            deep("(", ")", 25_000),
            deep("$((", "))", 10_000),
            deep("${a:-", "}", 8_000),
            deep("{ ", "; }", 10_000),
            deep("@(", ")", 15_000),
            deep("bash -c '", "'", 5_000),
            deep("\"$(", ")\"", 10_000),
        ];
        for command in &commands {
            for tool in ["Bash", "PowerShell"] {
                let raw = json!({"session_id": "s", "cwd": t.path(), "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": {"command": command}}).to_string();
                let all = parsed(run(&shell_hooks(), &raw, sys));
                let head: String = command.chars().take(80).collect();
                assert_eq!(
                    all["hookSpecificOutput"]["permissionDecision"], "deny",
                    "{tool} {head}"
                );
                assert!(all.get("systemMessage").is_none(), "{tool} {head}: {all}");
            }
        }
    }
}
