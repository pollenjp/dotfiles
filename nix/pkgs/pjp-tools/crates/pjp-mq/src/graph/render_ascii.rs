//! `pjp mq graph --format ascii` レンダラ。
//!
//! 端末上で時系列の意思決定フロー・追い越し・エラー返却メッセージ・キュー破棄理由をそのまま読める形で出す。

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::graph::build::{LANE_GITHUB, LANE_MQ, LANE_WORKER};
use crate::graph::model::{DecisionGraph, GraphNode, LaneKind, NodeCategory};
use crate::model::short;

pub fn render_ascii(graph: &DecisionGraph) -> String {
    let mut out = String::new();
    let repos_desc = if graph.meta.repos.is_empty() {
        graph
            .meta
            .filter_repo
            .clone()
            .unwrap_or_else(|| "(対象なし)".to_owned())
    } else {
        graph.meta.repos.join(", ")
    };
    let dates_desc = match graph.meta.dates.as_slice() {
        [] => "-".to_owned(),
        [d] => d.clone(),
        [first, .., last] => format!("{first} .. {last}"),
    };
    let _ = writeln!(out, "pjp mq 意思決定グラフ — {repos_desc} ({dates_desc})");
    if let Some(pr) = graph.meta.filter_pr {
        let _ = writeln!(out, "フィルタ: PR #{pr}");
    }
    if graph.nodes.is_empty() {
        let _ = writeln!(out, "(表示する意思決定ログはありません)");
        return out;
    }

    let caller_names: Vec<&str> = graph
        .lanes
        .iter()
        .filter(|l| l.kind == LaneKind::Caller)
        .map(|l| l.label.as_str())
        .collect();
    let callers_line = if caller_names.is_empty() {
        "-".to_owned()
    } else {
        caller_names.join(", ")
    };
    let _ = writeln!(
        out,
        "会話: {callers_line} | ノード: {} | エッジ: {}",
        graph.nodes.len(),
        graph.edges.len()
    );
    let _ = writeln!(out);

    let lane_label: BTreeMap<&str, &str> = graph
        .lanes
        .iter()
        .map(|l| (l.id.as_str(), l.label.as_str()))
        .collect();
    let multi_repo = graph.meta.repos.len() > 1;
    let multi_day = graph.meta.dates.len() > 1;
    let mut prev_date = String::new();

    for n in &graph.nodes {
        if multi_day && !n.date_label.is_empty() && n.date_label != prev_date {
            if !prev_date.is_empty() {
                let _ = writeln!(out);
            }
            let _ = writeln!(out, "── {} ──", n.date_label);
            prev_date.clone_from(&n.date_label);
        }
        let badge = format!("[{}]", n.category.jp_badge());
        let flow = format_lane_flow(n, &lane_label);
        let repo_prefix = if multi_repo && !n.repo.is_empty() {
            format!("[{}] ", short_repo(&n.repo))
        } else {
            String::new()
        };
        let detail_line = format_headline(n);
        let _ = writeln!(
            out,
            "{:>8}  {:<10} {:<28} {repo_prefix}{detail_line}",
            n.time_label, badge, flow
        );
        if !n.reason.is_empty() && n.reason != n.title {
            let _ = writeln!(out, "          └─ 理由: {}", n.reason);
        }
        if let Some(msg) = &n.message {
            let _ = writeln!(out, "          └─ 返却/詳細: {msg}");
        }
        if let Some(meta_line) = format_tech_meta(n) {
            let _ = writeln!(out, "          └─ 詳細: {meta_line}");
        }
    }

    // サマリ集計
    let merged = graph
        .nodes
        .iter()
        .filter(|n| {
            matches!(
                n.kind.as_str(),
                "merge_succeeded" | "merge_completed_external"
            )
        })
        .count();
    let released = graph
        .nodes
        .iter()
        .filter(|n| n.kind == "release_completed")
        .count();
    let overtakes = graph.nodes.iter().filter(|n| n.kind == "overtake").count();
    let errors = graph
        .nodes
        .iter()
        .filter(|n| n.category == NodeCategory::Error)
        .count();
    let discards = graph
        .nodes
        .iter()
        .filter(|n| n.category == NodeCategory::Discard)
        .count();
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "集計: merge={merged} / release完了={released} / 追い越し={overtakes} / エラー・停止={errors} / 破棄={discards}"
    );
    out
}

fn short_repo(slug: &str) -> &str {
    slug.strip_prefix("github.com/").unwrap_or(slug)
}

fn format_lane_flow(n: &GraphNode, lane_label: &BTreeMap<&str, &str>) -> String {
    let here = lane_label
        .get(n.lane_id.as_str())
        .copied()
        .unwrap_or(n.lane_id.as_str());
    match n.kind.as_str() {
        "queue_enqueued" | "control_flush" | "discard_cancel_requested" if n.lane_id != LANE_MQ => {
            format!("{here} --> pjp mq")
        }
        "update_branch_start"
        | "update_branch_conflict"
        | "update_branch_head_mismatch"
        | "update_branch_failed"
        | "merge_succeeded"
        | "merge_failed"
        | "release_pr_merged"
        | "release_pr_merge_failed"
        | "release_tag_created"
        | "release_tag_failed"
        | "release_workflow_dispatched"
        | "release_workflow_failed"
            if n.lane_id == LANE_GITHUB =>
        {
            "pjp mq --> GitHub".to_owned()
        }
        "release_worker_spawned" | "release_worker_retired" if n.lane_id == LANE_WORKER => {
            "pjp mq --> Worker".to_owned()
        }
        k if k.starts_with("return_")
            || matches!(
                k,
                "merge_turn_assigned" | "release_turn_assigned" | "release_completed"
            ) =>
        {
            if n.lane_id != LANE_MQ {
                format!("pjp mq --> {here}")
            } else if !n.caller_labels.is_empty() {
                format!("pjp mq --> {}", n.caller_labels.join("・"))
            } else {
                here.to_owned()
            }
        }
        "discard_canceled" | "discard_expired" | "discard_withdrawn" => {
            if n.lane_id != LANE_MQ {
                format!("pjp mq --x {here}")
            } else {
                "pjp mq --x (破棄)".to_owned()
            }
        }
        _ => here.to_owned(),
    }
}

fn format_headline(n: &GraphNode) -> String {
    let mut s = n.title.clone();
    if let Some(a) = n.attempt
        && let Some(m) = n.max_attempts
        && !s.contains(&format!("{a}/{m}"))
    {
        let _ = write!(s, " (試行 {a}/{m})");
    }
    if let Some(tag) = &n.tag
        && !s.contains(tag)
    {
        let _ = write!(s, " [{tag}]");
    }
    s
}

fn format_tech_meta(n: &GraphNode) -> Option<String> {
    let mut parts = Vec::new();
    if let (Some(prev), Some(next)) = (&n.prev_head, &n.new_head) {
        parts.push(format!("head {} → {}", short(prev), short(next)));
    } else if let Some(h) = n.approved_head.as_deref().or(n.prev_head.as_deref()) {
        parts.push(format!("head {}", short(h)));
    }
    if let Some(bp) = &n.base_parent {
        parts.push(format!("base親 {}", short(bp)));
    }
    if let Some(sha) = &n.merge_sha {
        parts.push(format!("sha {}", short(sha)));
    }
    if let Some(m) = &n.method {
        parts.push(format!("method={m}"));
    }
    if !n.checks_pending.is_empty() {
        parts.push(format!("CI待ち={}", n.checks_pending.join(", ")));
    }
    if !n.checks_failed.is_empty() {
        parts.push(format!("CI失敗={}", n.checks_failed.join(", ")));
    }
    if !n.intent_ids.is_empty() {
        parts.push(format!("intent={}", n.intent_ids.join(",")));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}
