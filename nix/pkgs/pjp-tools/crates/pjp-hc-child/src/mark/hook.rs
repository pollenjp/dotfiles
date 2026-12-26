//! `pjp mark hook prompt|stop`: Claude Code (UserPromptSubmit / Stop)・Antigravity (PreInvocation / Stop)・Codex CLI
//! (UserPromptSubmit / Stop) の hook (spec `docs/superpowers/specs/2026-11-19-hub-asking-hook-design.md`)。ハブの雛形は
//! `.claude/settings.json`・`.agents/hooks.json`・`.codex/hooks.json` にこのコマンドを登録する。
//!
//! - prompt (Claude・Codex: UserPromptSubmit / Antigravity: PreInvocation): ユーザーの発言が届き、この端末に pjp.asking があれば
//!   外し (`❓` が消える)、そのことを文脈 (Claude・Codex: `additionalContext`、Antigravity: `injectSteps` の `systemMessage`) で
//!   1 文だけ知らせる (要旨つき。まだ待つ問いなら、会話が pjp mark asking で付け直す)。後始末はこれで終わりで、ターンの終わりには
//!   確かめない。PreInvocation はモデルを呼ぶたびに流れるので、発言が届いた時の呼び出しだけを見て、ほかは hc も起こさずに抜ける
//!   ([`arrived`]。会話がこのターンで付けた pjp.asking を外さない)
//! - stop (Stop): 下の 3 つの知らせのどれかがあれば、1 回目 (Claude・Codex: `stop_hook_active` が false / Antigravity:
//!   `continuationActive` が false) に文脈を返してターンを続けさせる (Claude: `hookSpecificOutput.additionalContext`、Codex:
//!   `decision: block` + `reason`、Antigravity: `decision: continue` + `reason`)。2 回目は続けさせない (回り続けない)。Antigravity で
//!   `terminationReason` が `USER_CANCELED`・`ERROR` のときは続けさせずに通す
//!
//! - panel の木の漏れ (mark/panel.rs): prompt は子の報告 (`<hc from=…>`) の PR の URL を控え、panel.json (label `pjp.panel`) の
//!   進み具合の木に無ければ文脈で知らせる (止めない)。stop は子・子のチケット・控えた PR と木を比べ、まだ知らせていない漏れが
//!   あれば 1 回だけ続けさせる (ほかの文脈と 1 つにまとめる。続けさせた回 (`stop_hook_active`) は比べない)
//! - panel の欄の検査 (mark/panel.rs の `on_stop_check`): stop は panel.json を欄の決まり (crate `pjp-panel-schema`。
//!   `pjp hub panel check` と同じ) に照らし、まだ知らせていない誤り・警告があれば 1 回だけ続けさせる (木の漏れと同じ作り)
//! - panel を開いていない会話 (mark/panel_open.rs): panel を使えるハブで label `pjp.panel` が無ければ、prompt は最初の発言で
//!   開くコマンド (`pjp hub panel open`) を文脈に差し込み、stop はその会話で 1 回だけ続けさせる (ほかの文脈と 1 つにまとめる)
//! - `pjp mq` の知らせの読み残し (mqbox.rs): prompt は、この端末 (かチケット) 宛てで届いていないものを 1〜3 行にして差し込み、読んだと
//!   控える (子の報告が届いたときも。`pjp mq` を使っていないマシンでは、箱のディレクトリを 1 回見るだけ)
//! - panel の出し直し (push.rs の `hook_hc`): stop は label `pjp.panel` の正本を、前に出した時から変わった出し先 (herdr-app の写し・
//!   cc-pages) にだけ出し直す (続けさせた回も。誤りのある正本は出さない。ターンは止めない。cc-pages の session id は入力の会話の id
//!   ([`session_of`]))
//!
//! - Orca の会話 (`ORCA_WORKTREE_ID` があり `HC_TERMINAL_ID` が無い。Orca のハブの雛形が prompt と stop を登録する):
//!   prompt は `pjp mq` の知らせの読み残しを 1〜3 行差し込んで既読化する (答え待ちのコメント `pjp mark asking` 等は触らない)。
//!   stop は `pjp mark panel` が控えた正本から cc-pages の panel を出し直す (push.rs の `hook_orca`。木は orca/panel.rs。ターンは続けさせない)
//!
//! どんな失敗でも終了コード 0 で終え、失敗は stderr に 1 行出す。stdout は 1 行の ASCII だけの JSON (Claude で何もしないときは空、
//! Codex は常に valid JSON `{}`、Antigravity は PreInvocation は `{}`、Stop は `{"decision":"allow"}`)。

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use pjp_core::exit;
use pjp_core::text::{decode_text, json_ascii};
use serde_json::{Value, json};

use super::{LABEL_ASKING, LABEL_TICKET, USAGE, panel, panel_open};
use crate::hc::{Hc, Runner, label_of};
use crate::mqbox::{self, Boxes, CallerInfo};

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
        // Orca の会話: hc の label が無い。prompt は pjp mq の未読通知を差し込む (答え待ちのコメントは触らない)。
        // stop は cc-pages の panel を出し直すだけ (控えの無い会話では何もしない)
        if event == "prompt" {
            prompt_orca(r, &input, out, &mut note);
        } else {
            stop_orca(r, &input, out, err);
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

/// hook の `event` で何も知らせず、ターンも続けさせないときの stdout (Claude Code は空、Codex は `{}`、Antigravity は PreInvocation が
/// `{}`・Stop が `{"decision":"allow"}`)。
fn pass(out: &mut dyn Write, fmt: Format, event: &str) {
    match fmt {
        Format::Claude => {}
        Format::Antigravity if event == "stop" => emit_json(out, &json!({ "decision": "allow" })),
        Format::Antigravity | Format::Codex => emit_json(out, &json!({})),
    }
}

/// Antigravity の subagent の会話の入力か (`rootConversationId` が違う)。
fn subagent(input: &Value) -> bool {
    let id = |key: &str| input[key].as_str().unwrap_or("");
    let (root, conv) = (id("rootConversationId"), id("conversationId"));
    !root.is_empty() && !conv.is_empty() && root != conv
}

/// 入力の会話の id。panel の正本を出し直す cc-pages の会話のトップを決める (`pjp mark panel` が選ぶ id と同じ値。push/ccpages.rs の
/// `session_id`)。Claude Code と Codex は `session_id`、Antigravity は `conversationId` (会話のトップは根の会話のものなので、subagent の
/// 会話は None)。
fn session_of(fmt: Format, input: &Value) -> Option<&str> {
    match fmt {
        Format::Claude | Format::Codex => input["session_id"].as_str(),
        Format::Antigravity => input["conversationId"]
            .as_str()
            .filter(|_| !subagent(input)),
    }
}

/// ユーザーが止めた・エラーで終わった Antigravity のターンか。
fn stopped_short(fmt: Format, input: &Value) -> bool {
    fmt == Format::Antigravity
        && matches!(
            input["terminationReason"].as_str(),
            Some("USER_CANCELED" | "ERROR")
        )
}

/// ターンの終わり (Orca の会話): cc-pages の panel を出し直すだけで、ターンは続けさせない。控えの無い会話と、Antigravity の subagent・
/// 止めたターンでは何もしない。
fn stop_orca(r: &dyn Runner, input: &Value, out: &mut dyn Write, err: &mut dyn Write) {
    let fmt = detect_format(input);
    if !subagent(input) && !stopped_short(fmt, input) {
        crate::push::hook_orca(r, session_of(fmt, input), err);
    }
    pass(out, fmt, "stop");
}

/// 前の呼び出しの `lastUserInput` の hash を控えるファイル (`<artifactDirectoryPath>/scratch/` の下。agy が会話ごとに作る dir)
const LAST_INPUT: &str = "dotfiles-last-user-input";

/// 発言が届いた時の呼び出しか。Claude Code・Codex の hook は、発言が届いた時にだけ流れる。Antigravity の PreInvocation はモデルを呼ぶたびに
/// 流れるので、ターンの頭 (`invocationNum` が 0) か、前の呼び出しから `lastUserInput` が替わった時だけを、届いた時とみる (ターンの途中に送った発言は、
/// 送り方によって、番号が続いたまま次の呼び出しに合流する。agy 1.6.3 で確かめた)。控えを読み書きできなければ、ターンの頭だけ。
/// subagent の会話 (`rootConversationId` が違う) の発言は、ユーザーのものでない
fn arrived(input: &Value, text: &str) -> bool {
    if subagent(input) {
        return false;
    }
    let first = input["invocationNum"].as_u64().unwrap_or(0) == 0;
    let Some(dir) = input["artifactDirectoryPath"]
        .as_str()
        .map(Path::new)
        .filter(|d| d.is_dir())
    else {
        return first;
    };
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let now = format!("{:016x}", hasher.finish());
    let scratch = dir.join("scratch");
    let before = std::fs::read_to_string(scratch.join(LAST_INPUT)).ok();
    if before.as_ref() != Some(&now) {
        let _ = std::fs::create_dir_all(&scratch)
            .and_then(|()| std::fs::write(scratch.join(LAST_INPUT), &now));
    }
    first || before.is_some_and(|b| b != now)
}

/// 発言が届いたとき (Orca の会話): `pjp mq` の未読通知があれば 1〜3 行差し込んで既読化する。
/// 既存の Orca 向け `pjp mark asking` (worktree.comment) 等には触れない。
fn prompt_orca(r: &dyn Runner, input: &Value, out: &mut dyn Write, note: &mut dyn FnMut(&str)) {
    let fmt = detect_format(input);
    let noop = |out: &mut dyn Write| pass(out, fmt, "prompt");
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
    if !arrived(input, text) {
        noop(out);
        return;
    }
    let Some(boxes) = r
        .state_dir()
        .ok()
        .map(|d| Boxes::at(&d))
        .filter(Boxes::exists)
    else {
        noop(out);
        return;
    };
    let terminal = crate::orca::terminal_handle(r);
    let (ticket, worktree) =
        match crate::orca::Orca::with_timeout(r, HOOK_HC_TIMEOUT).and_then(|o| o.current()) {
            Ok(w) => (
                crate::orca::ticket_of_worktree(&w),
                crate::orca::text(&w, "path").map(str::to_owned),
            ),
            Err(e) => {
                note(&format!(
                    "{e}。Orca の worktree を読めないので端末 handle だけで探す"
                ));
                (None, None)
            }
        };
    if terminal.is_none() && ticket.is_none() && worktree.is_none() {
        noop(out);
        return;
    }
    let me = CallerInfo {
        via: "orca".to_owned(),
        terminal,
        ticket,
        worktree,
        ..CallerInfo::default()
    };
    match mqbox::prompt_note(r, &boxes, &me, note) {
        Some(ctx) => emit_prompt(out, fmt, &ctx),
        None => noop(out),
    }
}

/// 発言が届いたとき: pjp.asking を外し、文脈を返す。
fn prompt(r: &dyn Runner, input: &Value, out: &mut dyn Write, note: &mut dyn FnMut(&str)) {
    let fmt = detect_format(input);
    let noop = |out: &mut dyn Write| pass(out, fmt, "prompt");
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
    if !arrived(input, text) {
        noop(out);
        return;
    }
    let user = from_user(text);
    // 子の報告の PR (控えて、panel の木に無ければ知らせる。mark/panel.rs)
    let report =
        !user && panel::hc_report(text).is_some_and(|(_, body)| !panel::pr_urls(body).is_empty());
    // panel を使えるハブ (開いていなければ、最初の発言で開くコマンドを知らせる。mark/panel_open.rs)
    let open = panel_open::usable(r);
    // pjp mq の知らせの箱があるか (無ければここで終わり。hc も起こさない)
    let boxes = r
        .state_dir()
        .ok()
        .map(|d| Boxes::at(&d))
        .filter(Boxes::exists);
    if !(user || report || open || boxes.is_some()) {
        noop(out);
        return;
    }
    let Some((hc, id, term)) = this_terminal(r, note) else {
        noop(out);
        return;
    };
    let mut parts = Vec::new();
    if user && let Some(summary) = value_of(&term, LABEL_ASKING) {
        match hc.label(&id, &[format!("{LABEL_ASKING}=")]) {
            Ok(_) => parts.push(prompt_context(summary)),
            Err(e) => note(&format!("{e}。答えを待つ印は今のまま")),
        }
    }
    if report && let Some(ctx) = panel::on_report(r, &id, &term, text, note) {
        parts.push(ctx);
    }
    if let Some(boxes) = &boxes {
        // マシンの名前は渡さない (箱はこのマシンのもので、端末の住所はこの core のもの)
        let me = CallerInfo {
            via: "hc".to_owned(),
            terminal: Some(id.clone()),
            ticket: value_of(&term, LABEL_TICKET).map(ToOwned::to_owned),
            ..CallerInfo::default()
        };
        if let Some(ctx) = mqbox::prompt_note(r, boxes, &me, note) {
            parts.push(ctx);
        }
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

/// ターンの終わり: panel の木の漏れ・欄の誤り・開いていない panel があれば、1 回目だけ文脈を返して続けさせる。panel の正本は毎回出し直す。
fn stop(r: &dyn Runner, input: &Value, out: &mut dyn Write, note: &mut dyn FnMut(&str)) {
    let fmt = detect_format(input);
    let allow = |out: &mut dyn Write| pass(out, fmt, "stop");
    if stopped_short(fmt, input) {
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
    let session = session_of(fmt, input);
    if again {
        // 続けさせた回: もう続けさせない
        crate::push::hook_hc(r, &id, &term, session, note);
        allow(out);
        return;
    }
    let mut parts = Vec::new();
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

/// 発言が届いたときに差し込む文。会話の終わりまで残り、答えのたびに届くので、することだけの 1 文にする (字数は試験が見る)。要旨は、まだ
/// 待つ問いを同じ字で付け直すため。
fn prompt_context(summary: &str) -> String {
    format!(
        "pjp mark hook prompt: 答えを待つ印 (❓) を外した (問い: {summary})。まだ待つ問いがあれば pjp mark asking '<要旨>' を打つ。"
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
