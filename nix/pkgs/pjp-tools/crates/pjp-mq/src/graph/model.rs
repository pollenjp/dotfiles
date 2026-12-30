//! `pjp mq graph` の正規化グラフモデル (`DecisionGraph`)。
//!
//! 4 形式レンダラ (`html`・`mermaid`・`ascii`・`json`) が共通で読む中間表現。

use serde_json::{Value, json};

use crate::model::SCHEMA;

/// スイムレーンの種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LaneKind {
    Caller,
    Mq,
    Worker,
    Github,
}

impl LaneKind {
    pub fn name(self) -> &'static str {
        match self {
            LaneKind::Caller => "caller",
            LaneKind::Mq => "mq",
            LaneKind::Worker => "worker",
            LaneKind::Github => "github",
        }
    }
}

/// スイムレーン 1 列。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lane {
    pub id: String,
    pub kind: LaneKind,
    pub label: String,
    pub sublabel: Option<String>,
}

impl Lane {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind.name(),
            "label": self.label,
            "sublabel": self.sublabel,
        })
    }
}

/// ノードの色分け・フィルタ用カテゴリ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeCategory {
    Intake,
    Queue,
    UpdateBranch,
    Ci,
    Merge,
    Release,
    Error,
    Discard,
    Control,
}

impl NodeCategory {
    pub fn name(self) -> &'static str {
        match self {
            NodeCategory::Intake => "intake",
            NodeCategory::Queue => "queue",
            NodeCategory::UpdateBranch => "update_branch",
            NodeCategory::Ci => "ci",
            NodeCategory::Merge => "merge",
            NodeCategory::Release => "release",
            NodeCategory::Error => "error",
            NodeCategory::Discard => "discard",
            NodeCategory::Control => "control",
        }
    }

    pub fn jp_badge(self) -> &'static str {
        match self {
            NodeCategory::Intake => "依頼",
            NodeCategory::Queue => "キュー",
            NodeCategory::UpdateBranch => "更新",
            NodeCategory::Ci => "CI",
            NodeCategory::Merge => "Merge",
            NodeCategory::Release => "Release",
            NodeCategory::Error => "エラー",
            NodeCategory::Discard => "破棄",
            NodeCategory::Control => "制御",
        }
    }
}

/// 因果エッジの種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EdgeKind {
    Submit,
    Flow,
    Execute,
    Overtake,
    Join,
    Return,
    Discard,
    Control,
}

impl EdgeKind {
    pub fn name(self) -> &'static str {
        match self {
            EdgeKind::Submit => "submit",
            EdgeKind::Flow => "flow",
            EdgeKind::Execute => "execute",
            EdgeKind::Overtake => "overtake",
            EdgeKind::Join => "join",
            EdgeKind::Return => "return",
            EdgeKind::Discard => "discard",
            EdgeKind::Control => "control",
        }
    }
}

/// グラフのノード 1 件 (意思決定・依頼・実行・返却・破棄)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphNode {
    pub id: String,
    pub seq: usize,
    pub at: String,
    pub date_label: String,
    pub time_label: String,
    pub repo: String,
    pub lane_id: String,
    pub kind: String,
    pub category: NodeCategory,
    pub title: String,
    pub reason: String,
    pub message: Option<String>,
    pub pr: Option<u64>,
    pub prs: Vec<u64>,
    pub overtaken_prs: Vec<u64>,
    pub intent_ids: Vec<String>,
    pub caller_lanes: Vec<String>,
    pub caller_labels: Vec<String>,
    pub event_kind: Option<String>,
    pub attempt: Option<u32>,
    pub max_attempts: Option<u32>,
    pub approved_head: Option<String>,
    pub prev_head: Option<String>,
    pub new_head: Option<String>,
    pub base_ref: Option<String>,
    pub base_parent: Option<String>,
    pub method: Option<String>,
    pub merge_sha: Option<String>,
    pub tag: Option<String>,
    pub strategy: Option<String>,
    pub mode: Option<String>,
    pub worker: Option<String>,
    pub lease_owner: Option<String>,
    pub lease_purpose: Option<String>,
    pub checks_pending: Vec<String>,
    pub checks_failed: Vec<String>,
    pub url: Option<String>,
    pub raw_what: String,
}

impl GraphNode {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "seq": self.seq,
            "at": self.at,
            "date": self.date_label,
            "time": self.time_label,
            "repo": self.repo,
            "lane_id": self.lane_id,
            "kind": self.kind,
            "category": self.category.name(),
            "title": self.title,
            "reason": self.reason,
            "message": self.message,
            "pr": self.pr,
            "prs": self.prs,
            "overtaken_prs": self.overtaken_prs,
            "intent_ids": self.intent_ids,
            "caller_lanes": self.caller_lanes,
            "caller_labels": self.caller_labels,
            "event_kind": self.event_kind,
            "attempt": self.attempt,
            "max_attempts": self.max_attempts,
            "approved_head": self.approved_head,
            "prev_head": self.prev_head,
            "new_head": self.new_head,
            "base_ref": self.base_ref,
            "base_parent": self.base_parent,
            "method": self.method,
            "merge_sha": self.merge_sha,
            "tag": self.tag,
            "strategy": self.strategy,
            "mode": self.mode,
            "worker": self.worker,
            "lease_owner": self.lease_owner,
            "lease_purpose": self.lease_purpose,
            "checks_pending": self.checks_pending,
            "checks_failed": self.checks_failed,
            "url": self.url,
            "raw_what": self.raw_what,
        })
    }

    /// ノードに関係する全 PR 番号 (重複なし昇順)。
    pub fn all_prs(&self) -> Vec<u64> {
        let mut set = std::collections::BTreeSet::new();
        if let Some(p) = self.pr {
            set.insert(p);
        }
        for p in &self.prs {
            set.insert(*p);
        }
        for p in &self.overtaken_prs {
            set.insert(*p);
        }
        set.into_iter().collect()
    }
}

/// 因果エッジ 1 本 (`from` → `to`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    pub label: String,
    pub pr: Option<u64>,
}

impl GraphEdge {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "from": self.from,
            "to": self.to,
            "kind": self.kind.name(),
            "label": self.label,
            "pr": self.pr,
        })
    }
}

/// グラフのメタデータ。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphMeta {
    pub repos: Vec<String>,
    pub dates: Vec<String>,
    pub filter_repo: Option<String>,
    pub filter_pr: Option<u64>,
    pub source_records: usize,
    pub legacy_records: usize,
}

impl GraphMeta {
    pub fn to_json(&self, lanes: usize, nodes: usize, edges: usize) -> Value {
        json!({
            "repos": self.repos,
            "dates": self.dates,
            "filter_repo": self.filter_repo,
            "filter_pr": self.filter_pr,
            "lane_count": lanes,
            "node_count": nodes,
            "edge_count": edges,
            "source_records": self.source_records,
            "legacy_records": self.legacy_records,
        })
    }
}

/// 正規化された意思決定グラフ全体。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecisionGraph {
    pub meta: GraphMeta,
    pub lanes: Vec<Lane>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

impl DecisionGraph {
    pub fn to_json(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "meta": self.meta.to_json(self.lanes.len(), self.nodes.len(), self.edges.len()),
            "lanes": self.lanes.iter().map(Lane::to_json).collect::<Vec<_>>(),
            "nodes": self.nodes.iter().map(GraphNode::to_json).collect::<Vec<_>>(),
            "edges": self.edges.iter().map(GraphEdge::to_json).collect::<Vec<_>>(),
        })
    }
}
