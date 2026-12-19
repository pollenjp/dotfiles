//! `pjp mark hook prompt|stop`: Claude Code (UserPromptSubmit / Stop)・Antigravity (PreInvocation / Stop)・Codex CLI
//! (UserPromptSubmit / Stop) の hook (spec `docs/superpowers/specs/2026-11-19-hub-asking-hook-design.md`)。ハブの雛形は
//! `.claude/settings.json`・`.agents/hooks.json`・`.codex/hooks.json` にこのコマンドを登録する。
//!
//! - prompt (Claude・Codex: UserPromptSubmit / Antigravity: PreInvocation): ユーザーの発言が届き、この端末に pjp.asking があれば、
//!   1 回の hc label で要旨を pjp.asked に移して pjp.asking を外し (`❓` が消える)、そのことを文脈 (Claude・Codex: `additionalContext`、
//!   Antigravity: `injectSteps` の `systemMessage`) で知らせる。PreInvocation は同一ターン内で複数回呼ばれうるが、初回で
//!   `pjp.asking` を外すため 2 回目以降は自然に何もしない
//! - stop (Stop): pjp.asked が残っていれば、1 回目 (Claude・Codex: `stop_hook_active` が false / Antigravity: `continuationActive` が
//!   false) は文脈を返してターンを続けさせ (Claude: `hookSpecificOutput.additionalContext`、Codex: `decision: block` + `reason`、
//!   Antigravity: `decision: continue` + `reason`)、後始末 (`answered` か `asking`) を打たせる。2 回目は pjp.asked を外して終える
//!   (回り続けない)。Antigravity で `terminationReason` が `USER_CANCELED`・`ERROR` のときは続けさせずに通す
//!
//! - panel の木の漏れ (mark/panel.rs): prompt は子の報告 (`<hc from=…>`) の PR の URL を控え、panel.json (label `pjp.panel`) の
//!   進み具合の木に無ければ文脈で知らせる (止めない)。stop は子・子のチケット・控えた PR と木を比べ、まだ知らせていない漏れが
//!   あれば 1 回だけ続けさせる (答え待ちの文脈と 1 つにまとめる。続けさせた回 (`stop_hook_active`) は比べない)
//! - panel の欄の検査 (mark/panel.rs の `on_stop_check`): stop は panel.json を欄の決まり (crate `pjp-panel-schema`。
//!   `pjp hub panel check` と同じ) に照らし、まだ知らせていない誤り・警告があれば 1 回だけ続けさせる (木の漏れと同じ作り)
//! - panel を開いていない会話 (mark/panel_open.rs): panel を使えるハブで label `pjp.panel` が無ければ、prompt は最初の発言で
//!   開くコマンド (`pjp hub panel open`) を文脈に差し込み、stop はその会話で 1 回だけ続けさせる (ほかの文脈と 1 つにまとめる)
//! - panel の出し直し (push.rs の `hook_hc`): stop は label `pjp.panel` の正本を、前に出した時から変わった出し先 (herdr-app の写し・
//!   cc-pages) にだけ出し直す (続けさせた回も。誤りのある正本は出さない。ターンは止めない。cc-pages の session id は Claude Code の形の
//!   入力のときだけ)
//!
//! - Orca の会話 (`ORCA_WORKTREE_ID` があり `HC_TERMINAL_ID` が無い。Orca のハブの雛形が stop だけを登録する): stop は
//!   `pjp mark panel` が控えた正本から cc-pages の panel を出し直す (push.rs の `hook_orca`。木は orca/panel.rs)。prompt は何もしない
//!
//! どんな失敗でも終了コード 0 で終え、失敗は stderr に 1 行出す。stdout は 1 行の ASCII だけの JSON (Claude で何もしないときは空、
//! Codex は常に valid JSON `{}`、Antigravity は PreInvocation は `{}`、Stop は `{"decision":"allow"}`)。

use std::io::Write;
use std::time::Duration;

use pjp_core::exit;
use pjp_core::text::{decode_text, json_ascii};
use serde_json::{Value, json};

use super::{LABEL_ASKED, LABEL_ASKING, USAGE, panel, panel_open};
use crate::hc::{Hc, Runner, label_of};

/// hook の hc の待ち (1 回ごと)。UserPromptSubmit の hook の既定の打ち切り (30 秒) より前に終える。
const HOOK_HC_TIMEOUT: Duration = Duration::from_secs(10);

/// `pjp mark hook <名前> …` (args は `hook` を除いたもの)。いつも 0 を返す。
pub(super) fn run(r: &dyn Runner, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let Some((event, rest)) = args.split_first() else {
        let _ = writeln!(
            err,
            "pjp mark hook: hook の名前を渡す (prompt・stop)。何もしない"
        );
        return exit::OK;
    };
    match event.as_str() {
        "-h" | "--help" => {
            let _ = write!(out, "{USAGE}");
            return exit::OK;
        }
        "prompt" | "stop" => {}
        other => {
            let _ = writeln!(
                err,
                "pjp mark hook: 知らない hook です: {other} (prompt・stop)。何もしない"
            );
            return exit::OK;
        }
    }
    let mut note = |msg: &str| {
        let _ = writeln!(err, "pjp mark hook {event}: {msg}");
    };
    if !rest.is_empty() {
        note(&format!("引数 {} は見ない", rest.join(" ")));
    }
    let Some(input) = read_input(r, &mut note) else {
        return exit::OK;
    };
    if crate::orca::active(r) {
        // Orca の会話: hc の label が無い。stop は cc-pages の panel を出し直すだけ (控えの無い会話では何もしない)。
        // prompt はすることが無い。どちらも stdout に何も出さない (ターンを止めない)
        if event == "stop" {
            crate::push::hook_orca(r, &input, err);
        }
        return exit::OK;
    }
    if event == "prompt" {
        prompt(r, &input, out, &mut note);
    } else {
        stop(r, &input, out, &mut note);
    }
    exit::OK
}

/// 発言 (UserPromptSubmit の入力の `prompt`) がユーザーのものか (spec §4.4)。頭の貼り付けの包み (`<pasted_content …>`) を
/// 剥がしてから、子の報告・`hc send` の札 (`<hc …>`) と、裏の作業の知らせ
/// (`<task-notification>`) をユーザーの発言でないとみる。ほか (端末で打った文・panel の答え・ユーザーの貼り付け・
/// `<bash-input>`・slash command) はユーザーの発言。
pub fn from_user(prompt: &str) -> bool {
    let mut head = prompt.trim_start();
    if let Some(inner) = after_open_tag(head, "pasted_content") {
        head = inner.trim_start();
    }
    after_open_tag(head, "hc").is_none() && after_open_tag(head, "task-notification").is_none()
}

/// `text` が札 `<name` (後ろが `>` か空白) で始まれば、開きの札の `>` より後ろを返す (札が閉じていなければ空)。
fn after_open_tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let rest = text.strip_prefix('<')?.strip_prefix(name)?;
    if !rest.starts_with(|c: char| c == '>' || c.is_ascii_whitespace()) {
        return None;
    }
    Some(rest.split_once('>').map_or("", |(_, after)| after))
}

/// stdin の hook の入力 (JSON の object) を読む。読めなければ note を出して None。
fn read_input(r: &dyn Runner, note: &mut dyn FnMut(&str)) -> Option<Value> {
    let bytes = match r.read_stdin() {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            note(
                "Claude Code の hook から打つ (stdin に hook の JSON を渡す)。端末からは読まずに何もしない",
            );
            return None;
        }
        Err(e) => {
            note(&format!("{e}。何もしない"));
            return None;
        }
    };
    // PowerShell が BOM を付けて (UTF-16 で) 流しても読む
    let text = decode_text(&bytes);
    if text.trim().is_empty() {
        note("stdin が空なので何もしない");
        return None;
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if v.is_object() => Some(v),
        _ => {
            note("stdin を hook の JSON (object) として読めないので何もしない");
            None
        }
    }
}

/// この端末 (`HC_TERMINAL_ID`) を hc で読む。読めなければ note を出して None。
fn this_terminal<'a>(
    r: &'a dyn Runner,
    note: &mut dyn FnMut(&str),
) -> Option<(Hc<'a>, String, Value)> {
    let Some(id) = r.env("HC_TERMINAL_ID") else {
        note("hc の端末の外 (HC_TERMINAL_ID が無い) なので何もしない");
        return None;
    };
    let hc = Hc::with_timeout(r, HOOK_HC_TIMEOUT);
    if let Err(e) = hc.require() {
        note(&format!("{e}。何もしない"));
        return None;
    }
    match hc.get(&id) {
        Ok(Some(term)) => Some((hc, id, term)),
        Ok(None) => {
            note(&format!("hc にこの端末 ({id}) が無いので何もしない"));
            None
        }
        Err(e) => {
            note(&format!("{e}。何もしない"));
            None
        }
    }
}

/// label の値 (前後の空白を除く。空なら無いとみる。pjp-spaces も空白だけの pjp.asking に ❓ を出さない)。
fn value_of<'v>(term: &'v Value, key: &str) -> Option<&'v str> {
    label_of(term, key).map(str::trim).filter(|s| !s.is_empty())
}

/// stdin の hook JSON の形式 (Antigravity は camelCase、Codex は `turn_id` 等を持つ snake_case、ほかは Claude Code)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Claude,
    Antigravity,
    Codex,
}

fn detect_format(input: &Value) -> Format {
    if input.get("hookEventName").is_some()
        || input.get("lastUserInput").is_some()
        || input.get("continuationActive").is_some()
        || input.get("terminationReason").is_some()
    {
        Format::Antigravity
    } else if input.get("turn_id").is_some()
        || (input.get("model").is_some() && input.get("permission_mode").is_none())
    {
        Format::Codex
    } else {
        Format::Claude
    }
}

/// 答えが届いたとき: pjp.asking を外して要旨を pjp.asked に移し、文脈を返す。
fn prompt(r: &dyn Runner, input: &Value, out: &mut dyn Write, note: &mut dyn FnMut(&str)) {
    let fmt = detect_format(input);
    let noop = |out: &mut dyn Write| {
        if matches!(fmt, Format::Antigravity | Format::Codex) {
            emit_json(out, &json!({}));
        }
    };
    let text = match fmt {
        Format::Claude | Format::Codex => input["prompt"].as_str(),
        Format::Antigravity => input["lastUserInput"]
            .as_str()
            .or_else(|| input["prompt"].as_str()),
    };
    let Some(text) = text else {
        note(match fmt {
            Format::Claude | Format::Codex => "入力に prompt が無いので何もしない",
            Format::Antigravity => "入力に lastUserInput が無いので何もしない",
        });
        noop(out);
        return;
    };
    let user = from_user(text);
    // 子の報告の PR (控えて、panel の木に無ければ知らせる。mark/panel.rs)
    let report =
        !user && panel::hc_report(text).is_some_and(|(_, body)| !panel::pr_urls(body).is_empty());
    // panel を使えるハブ (開いていなければ、最初の発言で開くコマンドを知らせる。mark/panel_open.rs)
    let open = panel_open::usable(r);
    if !(user || report || open) {
        noop(out);
        return;
    }
    let Some((hc, id, term)) = this_terminal(r, note) else {
        noop(out);
        return;
    };
    let mut parts = Vec::new();
    if user && let Some(summary) = value_of(&term, LABEL_ASKING) {
        let pairs = [
            format!("{LABEL_ASKED}={summary}"),
            format!("{LABEL_ASKING}="),
        ];
        match hc.label(&id, &pairs) {
            Ok(_) => parts.push(prompt_context(summary, r.extras())),
            Err(e) => note(&format!("{e}。答え待ちの印は今のまま")),
        }
    }
    if report && let Some(ctx) = panel::on_report(r, &id, &term, text, note) {
        parts.push(ctx);
    }
    if open
        && let Some(ctx) =
            panel_open::nudge(r, &hc, &id, &term, input, panel_open::Event::Prompt, note)
    {
        parts.push(ctx);
    }
    if parts.is_empty() {
        noop(out);
    } else {
        emit_prompt(out, fmt, &parts.join("\n\n"));
    }
}

/// 発言が届いたときの文脈を、CLI の形で書く。
fn emit_prompt(out: &mut dyn Write, fmt: Format, ctx: &str) {
    match fmt {
        Format::Claude | Format::Codex => emit_claude(out, "UserPromptSubmit", ctx),
        Format::Antigravity => emit_json(
            out,
            &json!({
                "injectSteps": [
                    {
                        "systemMessage": {
                            "systemMessage": ctx,
                        }
                    }
                ]
            }),
        ),
    }
}

/// ターンの終わり: pjp.asked が残っていれば、1 回目は文脈を返して続けさせ、2 回目は外して終える。
fn stop(r: &dyn Runner, input: &Value, out: &mut dyn Write, note: &mut dyn FnMut(&str)) {
    let fmt = detect_format(input);
    let allow = |out: &mut dyn Write| match fmt {
        Format::Claude => {}
        Format::Antigravity => emit_json(out, &json!({ "decision": "allow" })),
        Format::Codex => emit_json(out, &json!({})),
    };
    if fmt == Format::Antigravity
        && matches!(
            input["terminationReason"].as_str(),
            Some("USER_CANCELED" | "ERROR")
        )
    {
        allow(out);
        return;
    }
    let again = match fmt {
        Format::Claude | Format::Codex => input["stop_hook_active"].as_bool().unwrap_or(false),
        Format::Antigravity => input["continuationActive"].as_bool().unwrap_or(false),
    };
    let Some((hc, id, term)) = this_terminal(r, note) else {
        allow(out);
        return;
    };
    let asked = value_of(&term, LABEL_ASKED);
    // panel の正本を出し直すときの cc-pages の session id (Claude Code の会話だけ。cc-pages の会話のトップは Claude Code の session で決まる)
    let session = (fmt == Format::Claude)
        .then(|| input["session_id"].as_str())
        .flatten();
    if again {
        // 続けさせた回: 答え待ちの控えを外して終える。panel の木の漏れも、もう続けさせない
        if asked.is_some()
            && let Err(e) = hc.label(&id, &[format!("{LABEL_ASKED}=")])
        {
            note(&format!("{e}。{LABEL_ASKED} は今のまま"));
        }
        crate::push::hook_hc(r, &id, &term, session, note);
        allow(out);
        return;
    }
    let mut parts = Vec::new();
    if let Some(summary) = asked {
        parts.push(stop_context(summary, r.extras()));
    }
    if let Some(ctx) = panel::on_stop(r, &id, &term, note) {
        parts.push(ctx);
    }
    // 木の漏れの控えを書いた後に読む (同じ控えのファイルの nudged に足す)
    if let Some(ctx) = panel::on_stop_check(r, &id, &term, note) {
        parts.push(ctx);
    }
    if panel_open::usable(r)
        && let Some(ctx) =
            panel_open::nudge(r, &hc, &id, &term, input, panel_open::Event::Stop, note)
    {
        parts.push(ctx);
    }
    // 出し忘れた正本を出し直す (木の漏れの比べが子のチケットを控えた後に。ターンは止めない。push.rs)
    crate::push::hook_hc(r, &id, &term, session, note);
    if parts.is_empty() {
        allow(out);
        return;
    }
    let ctx = parts.join("\n\n");
    match fmt {
        Format::Claude => emit_claude(out, "Stop", &ctx),
        Format::Codex => emit_json(
            out,
            &json!({
                "decision": "block",
                "reason": ctx,
            }),
        ),
        Format::Antigravity => emit_json(
            out,
            &json!({
                "decision": "continue",
                "reason": ctx,
            }),
        ),
    }
}

/// private な足し分 (Dev Tracker) があるときに添える、チケットの待ちの済ませ方 (頭の「。」は前の文との区切り)。
const TICKET_WAIT: &str = "。チケットに 👤 回答 を出していれば pjp ticket wait TKT-n --done も";

fn prompt_context(summary: &str, extras: bool) -> String {
    let ticket = if extras { TICKET_WAIT } else { "" };
    format!(
        "pjp mark hook prompt: ユーザーの発言が届いたので、答え待ちの印 (❓。label {LABEL_ASKING}) を外し、問いの要旨を label \
         {LABEL_ASKED} に移した。問い: {summary}。この問いが済んだら pjp mark answered を、まだ答えを待つ問い (答えていない問い・\
         新しい問い) を出してターンを終えるなら pjp mark asking '<その要旨>' を打つ (どちらも {LABEL_ASKED} を外す{ticket})。\
         どちらも打たずにターンを終えると、Stop の hook (pjp mark hook stop) が 1 回だけターンを続けさせて確かめさせる。"
    )
}

fn stop_context(summary: &str, extras: bool) -> String {
    let ticket = if extras {
        TICKET_WAIT.trim_start_matches('。')
    } else {
        ""
    };
    let ticket = if ticket.is_empty() {
        String::new()
    } else {
        format!(" ({ticket})")
    };
    format!(
        "pjp mark hook stop: ユーザーの発言が届いたときに答え待ちの印 (❓) を外し、問いの要旨を label {LABEL_ASKED} に残して\
         いる。問い: {summary}。ターンを終える前に、問いが済んだなら pjp mark answered を、まだ答えを待つ問い (答えていない問い・\
         新しい問い) があるなら pjp mark asking '<その要旨>' を打つ{ticket}。どちらも打たずに終えれば、この hook は \
         {LABEL_ASKED} を外し、もう続けさせない。"
    )
}

/// Claude Code の hook 出力 (1 行の ASCII だけの JSON) を書く。
fn emit_claude(out: &mut dyn Write, event: &str, context: &str) {
    emit_json(
        out,
        &json!({
            "hookSpecificOutput": {
                "hookEventName": event,
                "additionalContext": context,
            }
        }),
    );
}

/// 1 行の ASCII だけの JSON を書く。
fn emit_json(out: &mut dyn Write, v: &Value) {
    let _ = writeln!(out, "{}", json_ascii(&v.to_string()));
    let _ = out.flush();
}

#[cfg(test)]
mod tests;
