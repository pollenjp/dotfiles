//! Antigravity (`agy`) の `transcript.jsonl` を末尾から高速に逆走査し、
//! 最新 `CHECKPOINT`（compaction 境界）以降の直近複数件の `PLANNER_RESPONSE` から
//! `step_index`・トークン数・応答本文・`tool_calls` を読む。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use pjp_core::time;
use serde_json::Value;

/// 逆走査 1 回あたりのチャンクサイズ (64 KiB)。
const CHUNK_SIZE: usize = 64 * 1024;
/// 1 ファイルで遡る最大バイト数 (32 MiB。異常に巨大なログで hook を詰まらせない安全上限)。
const MAX_SCAN_BYTES: u64 = 32 * 1024 * 1024;
/// 最新 `CHECKPOINT` 以降で収集する直近 `PLANNER_RESPONSE` の最大件数。
pub const MAX_RECENT_PLANNERS: usize = 16;

/// `transcript.jsonl` から取り出した最新の状態。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranscriptSummary {
    /// 最新の `CHECKPOINT` ステップ番号 (無ければ 0)。
    pub checkpoint_step: u64,
    /// 最新の `CHECKPOINT` の作成時刻 (UNIX 秒。読めなければ None)。
    pub checkpoint_created_at: Option<i64>,
    /// 最新 `CHECKPOINT` 以降の直近 `PLANNER_RESPONSE` 群 (最大 [`MAX_RECENT_PLANNERS`] 件、時系列昇順)。
    pub recent_planners: Vec<PlannerStep>,
}

impl TranscriptSummary {
    /// 最新 `CHECKPOINT` 以降の最新 `PLANNER_RESPONSE` (compaction 直後は None)。
    pub fn latest_planner(&self) -> Option<&PlannerStep> {
        self.recent_planners.last()
    }
}

/// `PLANNER_RESPONSE` 内のツール呼び出し 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub name: String,
    pub args: Value,
}

/// `PLANNER_RESPONSE` 1 件の要約。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannerStep {
    pub step_index: u64,
    /// `cache_read_tokens + input_tokens` (両方欠損していれば None)。
    pub context_tokens: Option<u64>,
    /// 応答本文 (`content`、無ければ `response`)。
    pub text: String,
    /// このステップのツール呼び出し一覧。
    pub tool_calls: Vec<ToolCall>,
}

/// `path` の `transcript.jsonl` を末尾から逆走査して [`TranscriptSummary`] を返す。
/// ファイルが無い・読めないときは空の既定値 (fail-open)。
pub fn scan(path: &Path) -> TranscriptSummary {
    let Ok(mut file) = File::open(path) else {
        return TranscriptSummary::default();
    };
    let Ok(file_len) = file.seek(SeekFrom::End(0)) else {
        return TranscriptSummary::default();
    };
    if file_len == 0 {
        return TranscriptSummary::default();
    }

    let mut summary = TranscriptSummary::default();
    let mut planners_rev: Vec<PlannerStep> = Vec::new();
    let mut found_checkpoint = false;

    let mut pos = file_len;
    let mut scanned: u64 = 0;
    // 前チャンクの先頭に残った未完行 (右側断片)
    let mut carry: Vec<u8> = Vec::new();

    while pos > 0 && scanned < MAX_SCAN_BYTES && !found_checkpoint {
        let read_len = usize::try_from(pos.min(CHUNK_SIZE as u64)).unwrap_or(CHUNK_SIZE);
        pos -= read_len as u64;
        scanned += read_len as u64;
        if file.seek(SeekFrom::Start(pos)).is_err() {
            break;
        }
        let mut buf = vec![0u8; read_len];
        if file.read_exact(&mut buf).is_err() {
            break;
        }
        if !carry.is_empty() {
            buf.extend_from_slice(&carry);
            carry.clear();
        }

        // pos > 0 のときは最初の改行より前が途中切れ行なので次チャンクへ持ち越す
        let start = if pos > 0 {
            match buf.iter().position(|&b| b == b'\n') {
                Some(nl) => {
                    carry.extend_from_slice(&buf[..nl]);
                    nl + 1
                }
                None => {
                    carry = buf;
                    continue;
                }
            }
        } else {
            0
        };

        for line_bytes in buf[start..].rsplit(|&b| b == b'\n') {
            if line_bytes.is_empty() {
                continue;
            }
            if inspect_line(
                line_bytes,
                &mut summary,
                &mut planners_rev,
                &mut found_checkpoint,
            ) {
                break;
            }
        }
    }

    // 先頭 (pos == 0) に carry が残っていれば最後の 1 行として処理する
    if !found_checkpoint && !carry.is_empty() {
        let _ = inspect_line(
            &carry,
            &mut summary,
            &mut planners_rev,
            &mut found_checkpoint,
        );
    }

    planners_rev.reverse();
    summary.recent_planners = planners_rev;
    summary
}

/// 1 行を検査し、探索を終了してよい (`CHECKPOINT` が見つかった) なら `true` を返す。
fn inspect_line(
    line_bytes: &[u8],
    summary: &mut TranscriptSummary,
    planners_rev: &mut Vec<PlannerStep>,
    found_checkpoint: &mut bool,
) -> bool {
    let Ok(line) = std::str::from_utf8(line_bytes) else {
        return false;
    };
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }

    // 高速事前フィルタ: 対象外の行 (GENERIC・USER_INPUT 等) は JSON パースしない
    let need_more_planners = planners_rev.len() < MAX_RECENT_PLANNERS;
    let maybe_checkpoint = trimmed.contains("\"CHECKPOINT\"");
    let maybe_planner = need_more_planners && trimmed.contains("\"PLANNER_RESPONSE\"");
    if !maybe_checkpoint && !maybe_planner {
        return false;
    }

    let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
        return false;
    };
    match v["type"].as_str() {
        Some("CHECKPOINT") => {
            summary.checkpoint_step = v["step_index"].as_u64().unwrap_or(0);
            summary.checkpoint_created_at = v["created_at"]
                .as_str()
                .and_then(|s| time::parse_time(s).ok())
                .map(|ts| ts.secs);
            *found_checkpoint = true;
            true
        }
        Some("PLANNER_RESPONSE") if need_more_planners => {
            let step_index = v["step_index"].as_u64().unwrap_or(0);
            let input = v["input_tokens"].as_u64();
            let cache = v["cache_read_tokens"].as_u64();
            let context_tokens = match (input, cache) {
                (Some(i), Some(c)) => Some(i.saturating_add(c)),
                (Some(i), None) => Some(i),
                (None, Some(c)) => Some(c),
                (None, None) => None,
            };
            let text = v["content"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| v["response"].as_str())
                .unwrap_or("")
                .to_owned();
            let tool_calls = parse_tool_calls(&v);
            planners_rev.push(PlannerStep {
                step_index,
                context_tokens,
                text,
                tool_calls,
            });
            false
        }
        _ => false,
    }
}

fn parse_tool_calls(v: &Value) -> Vec<ToolCall> {
    v["tool_calls"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item["name"].as_str()?.trim();
                    if name.is_empty() {
                        return None;
                    }
                    let args = item.get("args").cloned().unwrap_or(Value::Null);
                    Some(ToolCall {
                        name: name.to_owned(),
                        args,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
