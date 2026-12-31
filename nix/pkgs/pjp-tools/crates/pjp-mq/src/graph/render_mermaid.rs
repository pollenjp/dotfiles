//! `pjp mq graph --format mermaid` レンダラ。
//!
//! GitHub Markdown や Notion の Mermaid ブロックへそのまま貼れる `sequenceDiagram` を出力する。

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::graph::build::{LANE_GITHUB, LANE_MQ, LANE_WORKER};
use crate::graph::model::{DecisionGraph, GraphNode, LaneKind};
use crate::observe::clean;

/// Mermaid `sequenceDiagram` 形式へレンダリングする。
pub fn render_mermaid(graph: &DecisionGraph) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "sequenceDiagram");
    if graph.nodes.is_empty() {
        let _ = writeln!(out, "    Note over MQ: 対象の意思決定ログはありません");
        return out;
    }

    let mut id_map: BTreeMap<&str, String> = BTreeMap::new();
    let mut caller_idx = 0usize;
    for lane in &graph.lanes {
        let pid = match lane.kind {
            LaneKind::Caller => {
                caller_idx += 1;
                format!("C{caller_idx}")
            }
            LaneKind::Mq => "MQ".to_owned(),
            LaneKind::Worker => "WK".to_owned(),
            LaneKind::Github => "GH".to_owned(),
        };
        let label = sanitize_mermaid(&lane.label, 48);
        let _ = writeln!(out, "    participant {pid} as {label}");
        id_map.insert(lane.id.as_str(), pid);
    }

    let mq = id_map.get(LANE_MQ).map_or("MQ", String::as_str);
    let gh = id_map.get(LANE_GITHUB).map_or("GH", String::as_str);
    let wk = id_map.get(LANE_WORKER).map(String::as_str);

    for n in &graph.nodes {
        let msg = format_mermaid_msg(n);
        let here = id_map.get(n.lane_id.as_str()).map_or(mq, String::as_str);

        match n.kind.as_str() {
            "queue_enqueued" | "control_flush" | "control_pause" | "control_resume"
            | "lease_acquired"
                if here != mq =>
            {
                let _ = writeln!(out, "    {here}->>{mq}: {msg}");
            }
            "discard_cancel_requested" if here != mq => {
                let _ = writeln!(out, "    {here}--x{mq}: {msg}");
            }
            "update_branch_start"
            | "merge_succeeded"
            | "release_pr_merged"
            | "release_tag_created"
            | "release_workflow_dispatched" => {
                let _ = writeln!(out, "    {mq}->>{gh}: {msg}");
            }
            "update_branch_conflict"
            | "update_branch_head_mismatch"
            | "update_branch_failed"
            | "merge_failed"
            | "release_pr_merge_failed"
            | "release_tag_failed"
            | "release_workflow_failed" => {
                let _ = writeln!(out, "    {gh}--x{mq}: {msg}");
            }
            "release_worker_spawned" | "release_worker_retired" => {
                if let Some(w) = wk {
                    let _ = writeln!(out, "    {mq}->>{w}: {msg}");
                } else {
                    let _ = writeln!(out, "    Note over {mq}: {msg}");
                }
            }
            k if k.starts_with("return_") => {
                if here != mq {
                    let _ = writeln!(out, "    {mq}--x{here}: {msg}");
                } else if !n.caller_lanes.is_empty() {
                    for cl in &n.caller_lanes {
                        if let Some(target) = id_map.get(cl.as_str()) {
                            let _ = writeln!(out, "    {mq}--x{target}: {msg}");
                        }
                    }
                } else {
                    let _ = writeln!(out, "    Note over {mq}: {msg}");
                }
            }
            "merge_turn_assigned" | "release_turn_assigned" | "release_completed" => {
                if here != mq {
                    let _ = writeln!(out, "    {mq}-->>{here}: {msg}");
                } else if !n.caller_lanes.is_empty() {
                    for cl in &n.caller_lanes {
                        if let Some(target) = id_map.get(cl.as_str()) {
                            let _ = writeln!(out, "    {mq}-->>{target}: {msg}");
                        }
                    }
                } else {
                    let _ = writeln!(out, "    Note over {mq}: {msg}");
                }
            }
            "discard_canceled" | "discard_expired" | "discard_withdrawn" => {
                if here != mq {
                    let _ = writeln!(out, "    {mq}--x{here}: {msg}");
                } else {
                    let _ = writeln!(out, "    Note over {mq}: {msg}");
                }
            }
            _ => {
                let _ = writeln!(out, "    Note over {here}: {msg}");
            }
        }
    }

    out
}

fn format_mermaid_msg(n: &GraphNode) -> String {
    let mut text = format!("[{}] {}", n.time_label, n.title);
    if !n.reason.is_empty() && n.reason != n.title {
        let _ = write!(text, " - {}", clean(&n.reason, 60));
    }
    sanitize_mermaid(&text, 100)
}

/// Mermaid sequenceDiagram の構文を壊す記号 (`:`, `;`, `<`, `>`, `#`+数字+`;`, 改行, 矢印) を無害化する。
fn sanitize_mermaid(raw: &str, max_chars: usize) -> String {
    let cleaned = clean(raw, max_chars);
    let mut out = String::with_capacity(cleaned.len());
    for c in cleaned.chars() {
        match c {
            ':' => out.push('：'),
            ';' => out.push('；'),
            '<' => out.push('＜'),
            '>' => out.push('＞'),
            '"' => out.push('\''),
            '\\' => out.push('/'),
            _ => out.push(c),
        }
    }
    out.replace("-->", "→").replace("->>", "→")
}
