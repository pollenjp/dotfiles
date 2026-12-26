//! 最新 `CHECKPOINT` 以降の直近複数 `PLANNER_RESPONSE` からターン・ステップをまたぐ膠着ループを検知する。
//!
//! 検知パターン (いずれも直近ステップ群の末尾連続一致):
//! 1. **同一ツール連続反復 ([`LoopKind::ToolRepeat`])**:
//!    揮発フィールド (`toolSummary`・`Description`・待機時間指定等) と空白差を除いて正規化した
//!    `tool_calls` シグネチャが 5 ステップ連続で一致する。
//! 2. **2 ステップ周期ツール反復 ([`LoopKind::ToolCycle2`])**:
//!    異なる 2 つの非空ツールシグネチャ `A != B` が `A, B, A, B, ...` と 4 周期 (8 ステップ) 連続で一致する。
//! 3. **類似応答連続反復 ([`LoopKind::SimilarResponse`])**:
//!    コードフェンスを除外し空白正規化・小文字化した 15 文字以上の応答本文で、隣接ステップ間の文字 3-gram
//!    Jaccard 類似度が 0.75 以上となる状態が 4 ステップ連続する。

use std::collections::HashSet;

use serde_json::{Map, Value};

use super::repetition::{is_closing_fence, opening_fence};
use super::transcript::{PlannerStep, ToolCall};

/// 同一ツール呼び出し連続反復のしきい値 (ステップ数)。
pub const TOOL_REPEAT_THRESHOLD: usize = 5;
/// 2 ステップ周期ツール反復のしきい値 (周期数。4 周期 = 8 ステップ)。
pub const TOOL_CYCLE2_CYCLES: usize = 4;
/// 類似応答連続反復のしきい値 (ステップ数)。
pub const SIMILAR_RESPONSE_THRESHOLD: usize = 4;
/// 類似応答の判定対象とする正規化後の最小文字数。
pub const MIN_SIMILAR_TEXT_CHARS: usize = 15;
/// 類似応答とみなす文字 3-gram Jaccard 類似度の下限。
pub const SIMILAR_JACCARD_THRESHOLD: f64 = 0.75;

/// 3-gram 計算で走査する正規化テキストの上限文字数 (巨大応答でも数 ms 以内に収める)。
const MAX_TRIGRAM_CHARS: usize = 4096;

/// ツール呼び出し引数から除外する説明文・待機時間のみの揮発キー。
const VOLATILE_ARG_KEYS: &[&str] = &[
    "toolSummary",
    "Description",
    "description",
    "WaitMsBeforeAsync",
    "NotificationTimeoutSeconds",
];

/// 検知したターン間ループの種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopKind {
    /// 同一ツール呼び出しの連続反復。
    ToolRepeat,
    /// 2 ステップ周期 (`A, B, A, B, ...`) のツール呼び出し反復。
    ToolCycle2,
    /// 類似応答本文の連続反復。
    SimilarResponse,
}

/// ターン間ループ検知の結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopDetection {
    pub kind: LoopKind,
    /// この末尾連続ループが始まった最初の `step_index`。
    pub continuous_from_step: u64,
    /// 連続ステップ数 (ToolCycle2 では連続ステップ数、周期数は `count / 2`)。
    pub count: usize,
    /// メッセージ・ログ向けの短い要約。
    pub detail: String,
}

impl LoopDetection {
    /// `Stop` → 親ハブ通知の `--reason` に渡す短い要約。
    pub fn short_reason(&self) -> String {
        match self.kind {
            LoopKind::ToolRepeat => {
                format!(
                    "同一ツール呼び出しの連続反復 ({} ステップ連続: {})",
                    self.count, self.detail
                )
            }
            LoopKind::ToolCycle2 => {
                format!(
                    "2 ステップ周期ツール反復 ({} 周期 / {} ステップ連続: {})",
                    self.count / 2,
                    self.count,
                    self.detail
                )
            }
            LoopKind::SimilarResponse => {
                format!("類似応答の連続反復 ({} ステップ連続)", self.count)
            }
        }
    }
}

/// 直近 `PLANNER_RESPONSE` 群 (時系列昇順) の末尾からターン間ループを検知する。
pub fn detect(planners: &[PlannerStep]) -> Option<LoopDetection> {
    if planners.len() < SIMILAR_RESPONSE_THRESHOLD {
        return None;
    }

    let sigs: Vec<Option<String>> = planners.iter().map(step_tool_signature).collect();

    if let Some(hit) = detect_tool_repeat(planners, &sigs) {
        return Some(hit);
    }
    if let Some(hit) = detect_tool_cycle2(planners, &sigs) {
        return Some(hit);
    }
    detect_similar_responses(planners)
}

fn detect_tool_repeat(planners: &[PlannerStep], sigs: &[Option<String>]) -> Option<LoopDetection> {
    let n = planners.len();
    if n < TOOL_REPEAT_THRESHOLD {
        return None;
    }
    let last_sig = sigs[n - 1].as_deref()?;
    let mut streak = 1usize;
    while streak < n && sigs[n - 1 - streak].as_deref() == Some(last_sig) {
        streak += 1;
    }
    if streak < TOOL_REPEAT_THRESHOLD {
        return None;
    }
    let start_idx = n - streak;
    Some(LoopDetection {
        kind: LoopKind::ToolRepeat,
        continuous_from_step: planners[start_idx].step_index,
        count: streak,
        detail: summarize_tool_names(&planners[n - 1].tool_calls),
    })
}

fn detect_tool_cycle2(planners: &[PlannerStep], sigs: &[Option<String>]) -> Option<LoopDetection> {
    let min_steps = TOOL_CYCLE2_CYCLES * 2;
    let n = planners.len();
    if n < min_steps {
        return None;
    }
    let sig_even = sigs[n - 1].as_deref()?;
    let sig_odd = sigs[n - 2].as_deref()?;
    if sig_even == sig_odd {
        return None;
    }

    let mut streak = 2usize;
    while streak < n {
        let expected = if streak.is_multiple_of(2) {
            sig_even
        } else {
            sig_odd
        };
        if sigs[n - 1 - streak].as_deref() == Some(expected) {
            streak += 1;
        } else {
            break;
        }
    }
    if streak < min_steps {
        return None;
    }
    let start_idx = n - streak;
    let names_a = summarize_tool_names(&planners[n - 2].tool_calls);
    let names_b = summarize_tool_names(&planners[n - 1].tool_calls);
    Some(LoopDetection {
        kind: LoopKind::ToolCycle2,
        continuous_from_step: planners[start_idx].step_index,
        count: streak,
        detail: format!("{names_a} ⇄ {names_b}"),
    })
}

fn detect_similar_responses(planners: &[PlannerStep]) -> Option<LoopDetection> {
    let n = planners.len();
    if n < SIMILAR_RESPONSE_THRESHOLD {
        return None;
    }
    let mut cur_trigrams = response_trigrams(&planners[n - 1].text)?;
    let mut streak = 1usize;
    let mut idx = n - 1;
    while idx > 0 {
        let Some(prev_trigrams) = response_trigrams(&planners[idx - 1].text) else {
            break;
        };
        if jaccard(&prev_trigrams, &cur_trigrams) >= SIMILAR_JACCARD_THRESHOLD {
            streak += 1;
            idx -= 1;
            cur_trigrams = prev_trigrams;
        } else {
            break;
        }
    }
    if streak < SIMILAR_RESPONSE_THRESHOLD {
        return None;
    }
    let excerpt: String = normalize_response_text(&planners[n - 1].text)
        .chars()
        .take(50)
        .collect();
    Some(LoopDetection {
        kind: LoopKind::SimilarResponse,
        continuous_from_step: planners[idx].step_index,
        count: streak,
        detail: excerpt,
    })
}

/// 1 ステップの `tool_calls` から正規化シグネチャを生成する (空なら None)。
pub(crate) fn step_tool_signature(step: &PlannerStep) -> Option<String> {
    if step.tool_calls.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = step.tool_calls.iter().map(normalize_tool_call).collect();
    parts.sort();
    Some(parts.join("\x1f"))
}

fn normalize_tool_call(call: &ToolCall) -> String {
    let norm_args = normalize_value(&call.args, true);
    let args_json = serde_json::to_string(&norm_args).unwrap_or_default();
    format!("{}:{args_json}", call.name.trim())
}

fn normalize_value(v: &Value, top_level: bool) -> Value {
    match v {
        Value::Null | Value::Bool(_) | Value::Number(_) => v.clone(),
        Value::String(s) => Value::String(collapse_whitespace(s)),
        Value::Array(arr) => Value::Array(arr.iter().map(|x| normalize_value(x, false)).collect()),
        Value::Object(map) => {
            let mut keys: Vec<&String> = map
                .keys()
                .filter(|k| !top_level || !VOLATILE_ARG_KEYS.contains(&k.as_str()))
                .collect();
            keys.sort();
            let mut out = Map::with_capacity(keys.len());
            for k in keys {
                if let Some(val) = map.get(k) {
                    out.insert(k.clone(), normalize_value(val, false));
                }
            }
            Value::Object(out)
        }
    }
}

fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, part) in s.split_whitespace().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(part);
    }
    out
}

fn summarize_tool_names(calls: &[ToolCall]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for c in calls {
        let n = c.name.trim();
        if !n.is_empty() && !names.contains(&n) {
            names.push(n);
        }
    }
    if names.is_empty() {
        "unknown".to_owned()
    } else {
        names.join("+")
    }
}

/// 応答本文からコードフェンスを除き、空白正規化・小文字化したテキストを返す。
pub(crate) fn normalize_response_text(text: &str) -> String {
    let mut fence: Option<(char, usize)> = None;
    let mut kept = String::new();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if let Some((fch, flen)) = fence {
            if is_closing_fence(trimmed, fch, flen) {
                fence = None;
            }
            continue;
        }
        if let Some(opened) = opening_fence(trimmed) {
            fence = Some(opened);
            continue;
        }
        if !trimmed.is_empty() {
            if !kept.is_empty() {
                kept.push(' ');
            }
            kept.push_str(trimmed);
        }
    }
    collapse_whitespace(&kept).to_lowercase()
}

fn response_trigrams(text: &str) -> Option<HashSet<[char; 3]>> {
    let norm = normalize_response_text(text);
    let chars: Vec<char> = norm.chars().take(MAX_TRIGRAM_CHARS).collect();
    if chars.len() < MIN_SIMILAR_TEXT_CHARS {
        return None;
    }
    let mut set = HashSet::with_capacity(chars.len());
    for w in chars.windows(3) {
        set.insert([w[0], w[1], w[2]]);
    }
    Some(set)
}

pub(crate) fn jaccard(a: &HashSet<[char; 3]>, b: &HashSet<[char; 3]>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let inter = small.iter().filter(|g| large.contains(*g)).count();
    let union = a.len() + b.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f64 / union as f64
    }
}
