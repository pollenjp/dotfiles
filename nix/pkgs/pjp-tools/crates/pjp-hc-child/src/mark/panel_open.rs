//! panel (herdr-app の mod `pjp-hub-panel`) のまとめを開いていないハブの会話に、開かせる (`pjp mark hook prompt|stop` から呼ぶ)。
//!
//! ハブの会話は、panel を使えるハブでは一発目で panel のまとめを開く (pjp-hc-hub の SKILL.md の「1. 会話の始め」。開くのは
//! `pjp hub panel open`)。短い質問の会話では開かずに端末で答えて終わりに流れやすいので、hook で守らせる:
//!
//! - prompt: 最初の発言 (この会話でまだ知らせていないとき) で、文脈に「panel を開いていない: <開くコマンド>」を差し込む (止めない)
//! - stop: ターンの終わりに、まだ開いていなければ 1 回だけ続けさせる (続けさせた回 (`stop_hook_active`) と 2 回目からは止めない)
//!
//! 知らせるのは、panel を使えるハブ ([`pjp_core::herdr::panel_blocker`]: mod の main.js・PATH の herdr-app と、Windows では pwsh) の、ハブの中
//! (`pjp.devtracker.repo` を持ち origin の無い repo) の会話で、この端末に label `pjp.panel` (panel のまとめを開いたときに付く) が
//! 無く、子の会話 (`pjp.role=child`) でないときだけ。T3 Code の会話 (`HC_TERMINAL_ID` が無い) では何もしない。知らせたことは、
//! この端末の label `pjp.panel.nudged` (`prompt`・`stop` をカンマでつないだもの) に残し、同じ会話で同じ hook からは二度と知らせない。

use std::path::PathBuf;

use pjp_core::herdr::{self, OPEN_COMMAND};
use serde_json::Value;

use super::{LABEL_PANEL, LABEL_PANEL_NUDGED, LABEL_ROLE};
use crate::hc::{Hc, Runner, label_of};

/// 知らせる hook。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Event {
    Prompt,
    Stop,
}

impl Event {
    fn word(self) -> &'static str {
        match self {
            Event::Prompt => "prompt",
            Event::Stop => "stop",
        }
    }
}

/// panel を使えるハブの、hc の端末の中か (hc を打たずに見られる所だけ: `HC_TERMINAL_ID`・mod・herdr-app・Windows では pwsh)。
pub(super) fn usable(r: &dyn Runner) -> bool {
    r.env("HC_TERMINAL_ID").is_some()
        && herdr::panel_blocker(
            r.herdr_app_home().as_deref(),
            &|name| r.which(name).is_some(),
            r.windows(),
        )
        .is_none()
}

/// hook の入力の、会話の今のディレクトリ (Claude Code・Codex は `cwd`、Antigravity は `workspacePaths` の 1 つ目。無ければこの
/// process の今のディレクトリ)。
fn cwd_of(r: &dyn Runner, input: &Value) -> Option<PathBuf> {
    input["cwd"]
        .as_str()
        .or_else(|| input["workspacePaths"][0].as_str())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| r.cwd().ok())
}

/// 知らせたことのある hook (label `pjp.panel.nudged` の値)。
fn nudged(term: &Value) -> Vec<String> {
    label_of(term, LABEL_PANEL_NUDGED)
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `event` で知らせるなら、知らせたことを label に残して差し込む文を返す。[`usable`] は呼ぶ側が見ておく。
pub(super) fn nudge(
    r: &dyn Runner,
    hc: &Hc<'_>,
    id: &str,
    term: &Value,
    input: &Value,
    event: Event,
    note: &mut dyn FnMut(&str),
) -> Option<String> {
    if label_of(term, LABEL_PANEL).is_some_and(|v| !v.trim().is_empty()) {
        return None;
    }
    if label_of(term, LABEL_ROLE) == Some("child") {
        return None;
    }
    let mut done = nudged(term);
    if done.iter().any(|w| w == event.word()) {
        return None;
    }
    // ハブの中か (git を打つので、ほかを見た後に)
    if !cwd_of(r, input).is_some_and(|cwd| super::is_hub(r, &cwd)) {
        return None;
    }
    done.push(event.word().to_owned());
    if let Err(e) = hc.label(id, &[format!("{LABEL_PANEL_NUDGED}={}", done.join(","))]) {
        // 残せなくても知らせる (hc が答えないなら、この hook は端末も読めずに先に止まる)
        note(&format!("{e}。{LABEL_PANEL_NUDGED} は残せない"));
    }
    Some(match event {
        Event::Prompt => format!(
            "pjp mark hook prompt: この会話は panel (herdr-app の mod pjp-hub-panel のまとめのペイン) をまだ開いていない (この端末に \
             label {LABEL_PANEL} が無い)。返答の前に {OPEN_COMMAND} を打って開く ('<…>' はこの会話の scratchpad の絶対パスに置き換える。\
             初めの panel.json・端末の左のまとめ・控え・label {LABEL_PANEL} まで道具が 1 手でする)。道具が「panel は使わない」と出した・\
             開けなかったら、出た文のとおりにして返答の文だけで進める (pjp-hc-hub の SKILL.md の「1. 会話の始め」)。"
        ),
        Event::Stop => format!(
            "pjp mark hook stop: この会話は panel (herdr-app の mod pjp-hub-panel のまとめのペイン) を開かないままターンを終えようとして \
             いる (この端末に label {LABEL_PANEL} が無い)。ターンを終える前に {OPEN_COMMAND} を打って開く ('<…>' はこの会話の \
             scratchpad の絶対パス)。道具が断った (使わない・開けない) なら、そのままターンを終えてよい。この会話では、この hook は \
             もう続けさせない。"
        ),
    })
}
