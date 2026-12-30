//! 監査ログ (`log/YYYY-MM-DD.jsonl`) から [`DecisionGraph`] を構築する。
//!
//! - 新形式 (`what == "decision"`) と旧形式 (`submit`・`event`・`merge`・`update-branch`・`create-tag` 等) の両方を読み込み、
//!   同一操作の重複レコードは統合キー (`intent_id`・`event_id`・`(repo, at, source_what)`) で 1 ノードへ融合する
//! - 旧形式のみのログでも壊れず、会話・`pjp mq`・(必要時 `Release Worker`)・`GitHub` のスイムレーンと因果エッジを再構築する

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::decide::numbers;
use crate::graph::model::{
    DecisionGraph, EdgeKind, GraphEdge, GraphMeta, GraphNode, Lane, LaneKind, NodeCategory,
};
use crate::model::{CallerInfo, short, str_list};
use crate::observe::clean;

pub const LANE_MQ: &str = "mq";
pub const LANE_WORKER: &str = "worker";
pub const LANE_GITHUB: &str = "github";

/// グラフ構築時の絞り込み条件。
#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    pub repo_slug: Option<String>,
    pub pr: Option<u64>,
    pub dates: Vec<String>,
}

/// 監査ログ行の列から [`DecisionGraph`] を構築する。
pub fn build_graph(records: &[Value], opts: &BuildOptions) -> DecisionGraph {
    let filtered: Vec<&Value> = records
        .iter()
        .filter(|v| {
            opts.repo_slug
                .as_ref()
                .is_none_or(|slug| v["repo"].as_str() == Some(slug.as_str()))
        })
        .collect();

    // Pass 1: decision レコードが既に覆っているレガシーレコードの統合キーと、PR→会話の逆引きを集める
    let mut decided_intent_ids: BTreeSet<String> = BTreeSet::new();
    let mut decided_event_ids: BTreeSet<String> = BTreeSet::new();
    let mut decided_source_keys: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut decided_merge_keys: BTreeSet<(String, String, u64)> = BTreeSet::new();
    let mut pr_callers_hint: BTreeMap<(String, u64), Vec<CallerInfo>> = BTreeMap::new();
    let mut pr_intents_hint: BTreeMap<(String, u64), Vec<String>> = BTreeMap::new();
    let mut intent_prs_hint: BTreeMap<(String, String), Vec<u64>> = BTreeMap::new();

    for v in &filtered {
        let what = v["what"].as_str().unwrap_or_default();
        let repo = v["repo"].as_str().unwrap_or_default().to_owned();
        let at = v["at"].as_str().unwrap_or_default().to_owned();
        let d = &v["detail"];
        match what {
            "submit" => {
                let caller = CallerInfo::from_json(&d["caller"]);
                let id = d["id"].as_str().unwrap_or_default().to_owned();
                if let Some(pr) = d["pr"].as_u64() {
                    push_unique_caller(
                        pr_callers_hint.entry((repo.clone(), pr)).or_default(),
                        caller,
                    );
                    if !id.is_empty() {
                        push_unique_str(
                            pr_intents_hint.entry((repo.clone(), pr)).or_default(),
                            &id,
                        );
                        intent_prs_hint.insert((repo, id), vec![pr]);
                    }
                } else if let Some(reqs) = u64_list(&d["requires"])
                    && !id.is_empty()
                {
                    intent_prs_hint.insert((repo, id), reqs);
                }
            }
            "decision" => {
                if let Some(iid) = d["intent_id"].as_str().filter(|s| !s.is_empty()) {
                    decided_intent_ids.insert(iid.to_owned());
                }
                if let Some(eid) = d["event_id"].as_str().filter(|s| !s.is_empty()) {
                    decided_event_ids.insert(eid.to_owned());
                }
                let dec = d["decision"].as_str().unwrap_or_default();
                if let Some(sw) = legacy_what_for_decision(dec) {
                    decided_source_keys.insert((repo.clone(), at.clone(), sw.to_owned()));
                }
                if matches!(dec, "merge_succeeded" | "merge_failed")
                    && let Some(pr) = d["pr"].as_u64()
                {
                    decided_merge_keys.insert((repo.clone(), at.clone(), pr));
                }
                if let Some(pr) = d["pr"].as_u64() {
                    for c in extract_callers(d) {
                        push_unique_caller(
                            pr_callers_hint.entry((repo.clone(), pr)).or_default(),
                            c,
                        );
                    }
                }
                if let Some(iid) = d["intent_id"].as_str().filter(|s| !s.is_empty()) {
                    let mut prs = u64_list(&d["prs"]).unwrap_or_default();
                    if let Some(p) = d["pr"].as_u64()
                        && !prs.contains(&p)
                    {
                        prs.push(p);
                    }
                    if !prs.is_empty() {
                        intent_prs_hint.insert((repo, iid.to_owned()), prs);
                    }
                }
            }
            _ => {}
        }
    }

    // Pass 2: 各レコードを正規化ノードへ変換する
    let mut callers_reg = CallerRegistry::default();
    let mut raw_nodes: Vec<GraphNode> = Vec::new();
    let mut legacy_records = 0usize;
    let mut repos_seen: BTreeSet<String> = BTreeSet::new();
    let mut has_worker_lane = false;

    for v in &filtered {
        let what = v["what"].as_str().unwrap_or_default();
        let repo = v["repo"].as_str().unwrap_or_default().to_owned();
        let at = v["at"].as_str().unwrap_or_default().to_owned();
        let d = &v["detail"];

        let maybe_node = if what == "decision" {
            node_from_decision(&repo, &at, d, &mut callers_reg, &intent_prs_hint)
        } else {
            // 新形式 decision と重複するレガシー行は統合済みとして飛ばす
            let covered = match what {
                "submit" => d["id"]
                    .as_str()
                    .is_some_and(|id| decided_intent_ids.contains(id)),
                "event" => d["id"]
                    .as_str()
                    .is_some_and(|id| decided_event_ids.contains(id)),
                "merge" => {
                    decided_source_keys.contains(&(repo.clone(), at.clone(), what.to_owned()))
                        || d["pr"].as_u64().is_some_and(|pr| {
                            decided_merge_keys.contains(&(repo.clone(), at.clone(), pr))
                        })
                }
                _ => decided_source_keys.contains(&(repo.clone(), at.clone(), what.to_owned())),
            };
            if covered {
                None
            } else {
                let n = node_from_legacy(
                    what,
                    &repo,
                    &at,
                    d,
                    &mut callers_reg,
                    &pr_callers_hint,
                    &pr_intents_hint,
                    &intent_prs_hint,
                );
                if n.is_some() {
                    legacy_records += 1;
                }
                n
            }
        };

        if let Some(node) = maybe_node {
            if !node.repo.is_empty() {
                repos_seen.insert(node.repo.clone());
            }
            if node.lane_id == LANE_WORKER {
                has_worker_lane = true;
            }
            raw_nodes.push(node);
        }
    }

    // --pr フィルタ (該当 PR に関係する全 intent_id・release ステップも推移的に残す)
    let mut nodes = if let Some(target_pr) = opts.pr {
        filter_by_pr(raw_nodes, target_pr)
    } else {
        raw_nodes
    };

    // seq と id を振り直す
    for (i, n) in nodes.iter_mut().enumerate() {
        n.seq = i + 1;
        n.id = format!("n{}", i + 1);
    }

    // 実際に登場した会話レーンだけを残す
    let used_lanes: BTreeSet<&str> = nodes
        .iter()
        .map(|n| n.lane_id.as_str())
        .chain(
            nodes
                .iter()
                .flat_map(|n| n.caller_lanes.iter().map(String::as_str)),
        )
        .collect();
    let mut lanes = callers_reg.into_lanes(&used_lanes);
    if !nodes.is_empty() {
        lanes.push(Lane {
            id: LANE_MQ.to_owned(),
            kind: LaneKind::Mq,
            label: "pjp mq".to_owned(),
            sublabel: Some("調停・意思決定".to_owned()),
        });
        if has_worker_lane && nodes.iter().any(|n| n.lane_id == LANE_WORKER) {
            lanes.push(Lane {
                id: LANE_WORKER.to_owned(),
                kind: LaneKind::Worker,
                label: "Release Worker".to_owned(),
                sublabel: Some("版上げ PR 作成".to_owned()),
            });
        }
        lanes.push(Lane {
            id: LANE_GITHUB.to_owned(),
            kind: LaneKind::Github,
            label: "GitHub".to_owned(),
            sublabel: Some("update-branch・CI・merge・release".to_owned()),
        });
    }

    // レーンのラベル変化をノード側へ同期 (あとから ticket 名が判明した場合に揃える)
    let lane_labels: BTreeMap<&str, &str> = lanes
        .iter()
        .map(|l| (l.id.as_str(), l.label.as_str()))
        .collect();
    for n in &mut nodes {
        if !n.caller_lanes.is_empty() {
            n.caller_labels = n
                .caller_lanes
                .iter()
                .map(|id| {
                    lane_labels
                        .get(id.as_str())
                        .copied()
                        .unwrap_or(id.as_str())
                        .to_owned()
                })
                .collect();
        }
    }

    let edges = build_edges(&nodes);

    let mut dates = opts.dates.clone();
    if dates.is_empty() {
        let mut inferred: BTreeSet<String> = BTreeSet::new();
        for n in &nodes {
            if !n.date_label.is_empty() {
                inferred.insert(n.date_label.clone());
            }
        }
        dates = inferred.into_iter().collect();
    }

    DecisionGraph {
        meta: GraphMeta {
            repos: repos_seen.into_iter().collect(),
            dates,
            filter_repo: opts.repo_slug.clone(),
            filter_pr: opts.pr,
            source_records: filtered.len(),
            legacy_records,
        },
        lanes,
        nodes,
        edges,
    }
}

/// 会話識別子からスイムレーン ID への対応を管理する。
///
/// 同じ `ticket` や同じ `via:machine/terminal` は 1 つの会話レーンへ束ね、
/// `pause` 等で `ticket` が欠けていても同じ端末なら同一レーンに載せる。
#[derive(Default)]
struct CallerRegistry {
    lanes: Vec<Lane>,
    by_key: BTreeMap<String, usize>,
    by_ticket: BTreeMap<String, usize>,
}

impl CallerRegistry {
    fn register(&mut self, c: &CallerInfo) -> String {
        let key = c.key();
        let idx = c
            .ticket
            .as_deref()
            .and_then(|t| self.by_ticket.get(t).copied())
            .or_else(|| self.by_key.get(&key).copied());

        let idx = match idx {
            Some(i) => {
                // より情報量の多いラベル (`TICKET (t1)`) があれば昇格させる
                let cand = c.label();
                if c.ticket.is_some()
                    && (self.lanes[i].label.len() < cand.len()
                        || !self.lanes[i]
                            .label
                            .contains(c.ticket.as_deref().unwrap_or("")))
                {
                    self.lanes[i].label = cand;
                }
                if self.lanes[i].sublabel.is_none() {
                    self.lanes[i].sublabel = caller_sublabel(c);
                }
                i
            }
            None => {
                let i = self.lanes.len();
                let id = format!("caller_{}", i + 1);
                let label = if c.via == "mirror" {
                    format!("mirror ({})", c.label())
                } else {
                    c.label()
                };
                self.lanes.push(Lane {
                    id,
                    kind: LaneKind::Caller,
                    label,
                    sublabel: caller_sublabel(c),
                });
                i
            }
        };

        self.by_key.insert(key, idx);
        if let Some(t) = &c.ticket {
            self.by_ticket.insert(t.clone(), idx);
        }
        self.lanes[idx].id.clone()
    }

    fn into_lanes(self, used: &BTreeSet<&str>) -> Vec<Lane> {
        self.lanes
            .into_iter()
            .filter(|l| used.contains(l.id.as_str()))
            .collect()
    }
}

fn caller_sublabel(c: &CallerInfo) -> Option<String> {
    let mut parts = Vec::new();
    if !c.via.is_empty() && c.via != "cli" {
        parts.push(c.via.clone());
    }
    if let Some(m) = &c.machine {
        parts.push(m.clone());
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn extract_callers(d: &Value) -> Vec<CallerInfo> {
    let mut out = Vec::new();
    if let Some(arr) = d["callers"].as_array() {
        for item in arr {
            if item.is_object() {
                push_unique_caller(&mut out, CallerInfo::from_json(item));
            }
        }
    }
    if d["caller"].is_object() {
        push_unique_caller(&mut out, CallerInfo::from_json(&d["caller"]));
    }
    out
}

fn push_unique_caller(list: &mut Vec<CallerInfo>, c: CallerInfo) {
    let key = c.key();
    if !list.iter().any(|x| x.key() == key) {
        list.push(c);
    }
}

fn push_unique_str(list: &mut Vec<String>, s: &str) {
    if !list.iter().any(|x| x == s) {
        list.push(s.to_owned());
    }
}

fn u64_list(v: &Value) -> Option<Vec<u64>> {
    let arr = v.as_array()?;
    let nums: Vec<u64> = arr.iter().filter_map(Value::as_u64).collect();
    (!nums.is_empty()).then_some(nums)
}

fn opt_str(v: &Value, key: &str) -> Option<String> {
    v[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn opt_u32(v: &Value, key: &str) -> Option<u32> {
    v[key].as_u64().and_then(|n| u32::try_from(n).ok())
}

fn split_at(at: &str) -> (String, String) {
    let date = at.get(..10).unwrap_or_default().to_owned();
    let time = at.get(11..19).unwrap_or(at).to_owned();
    (date, time)
}

fn base_node(repo: &str, at: &str, raw_what: &str) -> GraphNode {
    let (date_label, time_label) = split_at(at);
    GraphNode {
        id: String::new(),
        seq: 0,
        at: at.to_owned(),
        date_label,
        time_label,
        repo: repo.to_owned(),
        lane_id: LANE_MQ.to_owned(),
        kind: String::new(),
        category: NodeCategory::Queue,
        title: String::new(),
        reason: String::new(),
        message: None,
        pr: None,
        prs: Vec::new(),
        overtaken_prs: Vec::new(),
        intent_ids: Vec::new(),
        caller_lanes: Vec::new(),
        caller_labels: Vec::new(),
        event_kind: None,
        attempt: None,
        max_attempts: None,
        approved_head: None,
        prev_head: None,
        new_head: None,
        base_ref: None,
        base_parent: None,
        method: None,
        merge_sha: None,
        tag: None,
        strategy: None,
        mode: None,
        worker: None,
        lease_owner: None,
        lease_purpose: None,
        checks_pending: Vec::new(),
        checks_failed: Vec::new(),
        url: None,
        raw_what: raw_what.to_owned(),
    }
}

fn node_from_decision(
    repo: &str,
    at: &str,
    d: &Value,
    callers_reg: &mut CallerRegistry,
    intent_prs_hint: &BTreeMap<(String, String), Vec<u64>>,
) -> Option<GraphNode> {
    let decision = d["decision"].as_str()?;
    let mut node = base_node(repo, at, "decision");
    node.kind = decision.to_owned();
    node.pr = d["pr"].as_u64();
    node.prs = u64_list(&d["prs"]).unwrap_or_default();
    node.overtaken_prs = u64_list(&d["overtaken_prs"]).unwrap_or_default();
    node.intent_ids = str_list(&d["intent_ids"]);
    if let Some(iid) = opt_str(d, "intent_id")
        && !node.intent_ids.contains(&iid)
    {
        node.intent_ids.push(iid);
    }
    if node.prs.is_empty() && node.pr.is_none() {
        let mut inferred = BTreeSet::new();
        for iid in &node.intent_ids {
            if let Some(ps) = intent_prs_hint.get(&(repo.to_owned(), iid.clone())) {
                inferred.extend(ps.iter().copied());
            }
        }
        node.prs = inferred.into_iter().collect();
    }

    let callers = extract_callers(d);
    for c in &callers {
        let lid = callers_reg.register(c);
        if !node.caller_lanes.contains(&lid) {
            node.caller_lanes.push(lid);
            node.caller_labels.push(c.label());
        }
    }

    node.reason = opt_str(d, "reason").unwrap_or_default();
    node.message = opt_str(d, "message");
    node.event_kind = opt_str(d, "event_kind");
    node.attempt = opt_u32(d, "attempt");
    node.max_attempts = opt_u32(d, "max_attempts");
    node.approved_head = opt_str(d, "approved_head");
    node.prev_head = opt_str(d, "prev_head").or_else(|| opt_str(d, "head"));
    node.new_head = opt_str(d, "new_head");
    node.base_ref = opt_str(d, "base_ref");
    node.base_parent = opt_str(d, "base_parent");
    node.method = opt_str(d, "method");
    node.merge_sha = opt_str(d, "merge_sha");
    node.tag = opt_str(d, "tag");
    node.strategy = opt_str(d, "strategy");
    node.mode = opt_str(d, "mode");
    node.worker = opt_str(d, "worker");
    node.lease_owner = opt_str(d, "lease_owner");
    node.lease_purpose = opt_str(d, "lease_purpose");
    node.checks_pending = str_list(&d["checks_pending"]);
    node.checks_failed = str_list(&d["checks_failed"]);
    node.url = opt_str(d, "url");

    let single_caller_lane = (node.caller_lanes.len() == 1).then(|| node.caller_lanes[0].clone());
    let intent_kind = opt_str(d, "intent_kind");

    let (lane, category, title) = match decision {
        "queue_enqueued" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            let title = if intent_kind.as_deref() == Some("release") {
                let mode = node.mode.as_deref().unwrap_or("train");
                format!("Release 依頼 ({}・{mode})", numbers(&node.prs))
            } else if let Some(pr) = node.pr {
                format!("Merge 依頼 #{pr}")
            } else {
                "依頼受付".to_owned()
            };
            (lane, NodeCategory::Intake, title)
        }
        "overtake" => {
            let title = match node.pr {
                Some(pr) if !node.overtaken_prs.is_empty() => {
                    format!("追い越し #{pr} > {}", numbers(&node.overtaken_prs))
                }
                Some(pr) => format!("追い越し #{pr}"),
                None => "追い越し".to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::Queue, title)
        }
        "update_branch_start" => {
            let att = format_attempt(node.attempt, node.max_attempts);
            let title = match node.pr {
                Some(pr) => format!("update-branch #{pr}{att}"),
                None => format!("update-branch{att}"),
            };
            (LANE_GITHUB.to_owned(), NodeCategory::UpdateBranch, title)
        }
        "update_branch_conflict" => {
            let title = match node.pr {
                Some(pr) => format!("update-branch 競合 #{pr}"),
                None => "update-branch 競合".to_owned(),
            };
            (LANE_GITHUB.to_owned(), NodeCategory::Error, title)
        }
        "update_branch_head_mismatch" => {
            let title = match node.pr {
                Some(pr) => format!("update-branch head 変化 #{pr}"),
                None => "update-branch head 変化".to_owned(),
            };
            (LANE_GITHUB.to_owned(), NodeCategory::UpdateBranch, title)
        }
        "update_branch_failed" => {
            let title = match node.pr {
                Some(pr) => format!("update-branch 失敗 #{pr}"),
                None => "update-branch 失敗".to_owned(),
            };
            (LANE_GITHUB.to_owned(), NodeCategory::Error, title)
        }
        "wait_update_branch_reflect" => {
            let title = match node.pr {
                Some(pr) => format!("update-branch 反映待ち #{pr}"),
                None => "update-branch 反映待ち".to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::UpdateBranch, title)
        }
        "update_branch_verified" => {
            let title = match node.pr {
                Some(pr) => format!("新 head 4条件検証通過 #{pr}"),
                None => "新 head 4条件検証通過".to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::UpdateBranch, title)
        }
        "shadow_update_branch" => {
            let title = match node.pr {
                Some(pr) => format!("shadow update-branch #{pr}"),
                None => "shadow update-branch".to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::UpdateBranch, title)
        }
        "wait_ci_settle" => {
            let title = match node.pr {
                Some(pr) => format!("CI 登録猶予待ち #{pr}"),
                None => "CI 登録猶予待ち".to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::Ci, title)
        }
        "wait_ci" => {
            let title = match node.pr {
                Some(pr) => format!("CI 待ち #{pr}"),
                None => "CI 待ち".to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::Ci, title)
        }
        "wait_checks_appear" | "wait_mergeable" | "wait_base_sync" => {
            let label = match decision {
                "wait_mergeable" => "競合計算待ち",
                "wait_base_sync" => "base 追従確認待ち",
                _ => "check 出現待ち",
            };
            let title = match node.pr {
                Some(pr) => format!("{label} #{pr}"),
                None => label.to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::Ci, title)
        }
        "wait_update_slot" | "wait_held_back" | "wait_lease" | "wait_bump_pr" => {
            let label = match decision {
                "wait_update_slot" => "先行更新待ち",
                "wait_held_back" => "順序待ち",
                "wait_bump_pr" => "版上げ PR 待ち",
                _ => "占有札待ち",
            };
            let title = match node.pr {
                Some(pr) => format!("{label} #{pr}"),
                None => label.to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::Queue, title)
        }
        "merge_succeeded" | "merge_completed_external" => {
            let suffix = if decision == "merge_completed_external" {
                " (外部)"
            } else {
                ""
            };
            let title = match node.pr {
                Some(pr) => format!("Merge 完了 #{pr}{suffix}"),
                None => format!("Merge 完了{suffix}"),
            };
            (LANE_GITHUB.to_owned(), NodeCategory::Merge, title)
        }
        "merge_failed" => {
            let title = match node.pr {
                Some(pr) => format!("Merge 失敗 #{pr}"),
                None => "Merge 失敗".to_owned(),
            };
            (LANE_GITHUB.to_owned(), NodeCategory::Error, title)
        }
        "merge_turn_assigned" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            let title = match node.pr {
                Some(pr) => format!("Merge の番を割当 #{pr}"),
                None => "Merge の番を割当".to_owned(),
            };
            (lane, NodeCategory::Merge, title)
        }
        "shadow_merge" => {
            let title = match node.pr {
                Some(pr) => format!("shadow merge #{pr}"),
                None => "shadow merge".to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::Merge, title)
        }
        "wait_release_prs" => (
            LANE_MQ.to_owned(),
            NodeCategory::Release,
            format!("Release 前提 merge 待ち ({})", numbers(&node.prs)),
        ),
        "release_train_joined" => (
            LANE_MQ.to_owned(),
            NodeCategory::Release,
            format!("Train 合流 ({})", numbers(&node.prs)),
        ),
        "wait_release_coming_merges" => (
            LANE_MQ.to_owned(),
            NodeCategory::Release,
            "後続 merge 完了待ち (train)".to_owned(),
        ),
        "wait_release_debounce" => (
            LANE_MQ.to_owned(),
            NodeCategory::Release,
            "Release debounce 待ち".to_owned(),
        ),
        "wait_release_lease" => (
            LANE_MQ.to_owned(),
            NodeCategory::Release,
            "Release 占有札待ち".to_owned(),
        ),
        "wait_release_bump_pr" => {
            let title = match node.pr {
                Some(pr) => format!("版上げ PR 待ち #{pr}"),
                None => "版上げ PR 待ち".to_owned(),
            };
            (LANE_MQ.to_owned(), NodeCategory::Release, title)
        }
        "wait_release_main_ci" => (
            LANE_MQ.to_owned(),
            NodeCategory::Ci,
            "main CI 待ち (release)".to_owned(),
        ),
        "wait_release_workflow" => (
            LANE_MQ.to_owned(),
            NodeCategory::Release,
            "Release workflow 完了待ち".to_owned(),
        ),
        "wait_bot_release_pr" => (
            LANE_MQ.to_owned(),
            NodeCategory::Release,
            "bot release PR 待ち".to_owned(),
        ),
        "release_same_tree_shortcut" => (
            LANE_MQ.to_owned(),
            NodeCategory::Release,
            "同 tree 最適化 (main CI 省略)".to_owned(),
        ),
        "release_worker_spawned" => {
            let w = node.worker.as_deref().unwrap_or("worker");
            (
                LANE_WORKER.to_owned(),
                NodeCategory::Release,
                format!("Release ワーカー起動 ({w})"),
            )
        }
        "release_worker_retired" => (
            LANE_WORKER.to_owned(),
            NodeCategory::Release,
            "ワーカー交代 (ログイン切れ)".to_owned(),
        ),
        "release_pr_merged" => {
            let title = match node.pr {
                Some(pr) => format!("版上げ PR 自動 Merge #{pr}"),
                None => "版上げ PR 自動 Merge".to_owned(),
            };
            (LANE_GITHUB.to_owned(), NodeCategory::Release, title)
        }
        "release_pr_merge_failed" => {
            let title = match node.pr {
                Some(pr) => format!("版上げ PR Merge 失敗 #{pr}"),
                None => "版上げ PR Merge 失敗".to_owned(),
            };
            (LANE_GITHUB.to_owned(), NodeCategory::Error, title)
        }
        "release_tag_created" => {
            let tag = node.tag.as_deref().unwrap_or("tag");
            (
                LANE_GITHUB.to_owned(),
                NodeCategory::Release,
                format!("タグ作成 {tag}"),
            )
        }
        "release_tag_failed" => {
            let tag = node.tag.as_deref().unwrap_or("tag");
            (
                LANE_GITHUB.to_owned(),
                NodeCategory::Error,
                format!("タグ作成失敗 {tag}"),
            )
        }
        "release_workflow_dispatched" => (
            LANE_GITHUB.to_owned(),
            NodeCategory::Release,
            "Release workflow 起動".to_owned(),
        ),
        "release_workflow_failed" => (
            LANE_GITHUB.to_owned(),
            NodeCategory::Error,
            "Release workflow 起動失敗".to_owned(),
        ),
        "release_turn_assigned" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            (lane, NodeCategory::Release, "Release の番を割当".to_owned())
        }
        "release_completed" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            let title = match &node.tag {
                Some(tag) => format!("Release 完了 ({tag})"),
                None => "Release 完了".to_owned(),
            };
            (lane, NodeCategory::Release, title)
        }
        "return_needs_fix" | "return_stale_approval" | "return_blocked" | "return_escalated" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            let label = match decision {
                "return_needs_fix" => "エラー返却 (needs-fix)",
                "return_stale_approval" => "再承認返却 (stale-approval)",
                "return_blocked" => "停止返却 (blocked)",
                _ => "エスカレーション停止 (escalated)",
            };
            let title = match node.pr {
                Some(pr) => format!("{label} #{pr}"),
                None => label.to_owned(),
            };
            (lane, NodeCategory::Error, title)
        }
        "breaker_opened" | "wait_merge_breaker" | "wait_release_breaker" => {
            let title = if decision == "breaker_opened" {
                "遮断器を開放 (停止)"
            } else {
                "遮断器により停止中"
            };
            (LANE_MQ.to_owned(), NodeCategory::Error, title.to_owned())
        }
        "discard_cancel_requested" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            (
                lane,
                NodeCategory::Discard,
                "取り消し要求 (cancel)".to_owned(),
            )
        }
        "discard_canceled" | "discard_expired" | "discard_withdrawn" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            let label = match decision {
                "discard_canceled" => "キュー破棄 (canceled)",
                "discard_expired" => "キュー破棄 (expired)",
                _ => "キュー破棄 (withdrawn)",
            };
            let title = match node.pr {
                Some(pr) => format!("{label} #{pr}"),
                None => label.to_owned(),
            };
            (lane, NodeCategory::Discard, title)
        }
        "control_pause" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            (lane, NodeCategory::Control, "一時停止 (pause)".to_owned())
        }
        "control_resume" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            (lane, NodeCategory::Control, "再開 (resume)".to_owned())
        }
        "control_flush" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            (
                lane,
                NodeCategory::Control,
                "即時 release (flush)".to_owned(),
            )
        }
        "wait_paused" => (
            LANE_MQ.to_owned(),
            NodeCategory::Control,
            "一時停止中 (pause)".to_owned(),
        ),
        "lease_acquired" => {
            let lane = single_caller_lane.unwrap_or_else(|| LANE_MQ.to_owned());
            (lane, NodeCategory::Control, "占有札を取得".to_owned())
        }
        "lease_dropped" => (
            LANE_MQ.to_owned(),
            NodeCategory::Control,
            "占有札を解放".to_owned(),
        ),
        other => (LANE_MQ.to_owned(), NodeCategory::Queue, other.to_owned()),
    };

    node.lane_id = lane;
    node.category = category;
    node.title = title;
    Some(node)
}

/// 旧形式 (`decision` レコード追加前の `log/YYYY-MM-DD.jsonl`) の 1 行を [`GraphNode`] へ変換する。
#[expect(
    clippy::too_many_arguments,
    reason = "旧形式変換に必要な逆引きテーブルをそのまま渡す"
)]
fn node_from_legacy(
    what: &str,
    repo: &str,
    at: &str,
    d: &Value,
    callers_reg: &mut CallerRegistry,
    pr_callers_hint: &BTreeMap<(String, u64), Vec<CallerInfo>>,
    pr_intents_hint: &BTreeMap<(String, u64), Vec<String>>,
    intent_prs_hint: &BTreeMap<(String, String), Vec<u64>>,
) -> Option<GraphNode> {
    let mut node = base_node(repo, at, what);

    let attach_callers =
        |node: &mut GraphNode, callers: &[CallerInfo], reg: &mut CallerRegistry| {
            for c in callers {
                let lid = reg.register(c);
                if !node.caller_lanes.contains(&lid) {
                    node.caller_lanes.push(lid);
                    node.caller_labels.push(c.label());
                }
            }
        };

    match what {
        "submit" => {
            let kind = d["kind"].as_str()?;
            let caller = CallerInfo::from_json(&d["caller"]);
            let lane = callers_reg.register(&caller);
            node.caller_lanes = vec![lane.clone()];
            node.caller_labels = vec![caller.label()];
            node.lane_id = lane;
            if let Some(id) = opt_str(d, "id") {
                node.intent_ids.push(id);
            }
            match kind {
                "merge" => {
                    let pr = d["pr"].as_u64()?;
                    let head = opt_str(d, "head").unwrap_or_default();
                    node.kind = "queue_enqueued".to_owned();
                    node.category = NodeCategory::Intake;
                    node.pr = Some(pr);
                    node.approved_head = (!head.is_empty()).then_some(head.clone());
                    node.method = opt_str(d, "method");
                    node.title = format!("Merge 依頼 #{pr}");
                    node.reason = format!("#{pr} の merge 依頼を受付 (head {})", short(&head));
                }
                "release" => {
                    let reqs = u64_list(&d["requires"]).unwrap_or_default();
                    let mode = opt_str(d, "mode").unwrap_or_else(|| "train".to_owned());
                    node.kind = "queue_enqueued".to_owned();
                    node.category = NodeCategory::Intake;
                    node.prs = reqs.clone();
                    node.mode = Some(mode.clone());
                    node.title = format!("Release 依頼 ({}・{mode})", numbers(&reqs));
                    node.reason = format!("{} の release 依頼を受付 (mode={mode})", numbers(&reqs));
                }
                "flush" => {
                    node.kind = "control_flush".to_owned();
                    node.category = NodeCategory::Control;
                    node.title = "即時 release (flush)".to_owned();
                    node.reason = "まとめ release の待ちを打ち切り即時実行 (flush)".to_owned();
                }
                "cancel" => {
                    let ids = str_list(&d["intent_ids"]);
                    node.kind = "discard_cancel_requested".to_owned();
                    node.category = NodeCategory::Discard;
                    node.intent_ids = ids.clone();
                    node.title = "取り消し要求 (cancel)".to_owned();
                    node.reason = format!("依頼 {} の取り消しを要求", ids.join("・"));
                }
                _ => return None,
            }
            Some(node)
        }
        "event" => {
            let kind = d["kind"].as_str()?;
            let targets: Vec<CallerInfo> = d["targets"]
                .as_array()
                .map(|a| a.iter().map(CallerInfo::from_json).collect())
                .unwrap_or_default();
            attach_callers(&mut node, &targets, callers_reg);
            node.pr = d["pr"].as_u64();
            node.intent_ids = str_list(&d["intent_ids"]);
            if node.pr.is_none() {
                let mut inferred = BTreeSet::new();
                for iid in &node.intent_ids {
                    if let Some(ps) = intent_prs_hint.get(&(repo.to_owned(), iid.clone())) {
                        inferred.extend(ps.iter().copied());
                    }
                }
                node.prs = inferred.into_iter().collect();
            }
            node.event_kind = Some(kind.to_owned());
            node.reason = opt_str(d, "summary").unwrap_or_default();
            node.message = opt_str(d, "detail");
            node.tag = opt_str(d, "tag");
            node.url = opt_str(d, "url");
            node.merge_sha = opt_str(d, "merge_sha");

            let single_lane = (node.caller_lanes.len() == 1).then(|| node.caller_lanes[0].clone());
            let (dec, lane, cat, title) = match kind {
                "merged" => (
                    "merge_succeeded",
                    LANE_GITHUB.to_owned(),
                    NodeCategory::Merge,
                    match node.pr {
                        Some(pr) => format!("Merge 完了 #{pr}"),
                        None => "Merge 完了".to_owned(),
                    },
                ),
                "released" => (
                    "release_completed",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Release,
                    match &node.tag {
                        Some(t) => format!("Release 完了 ({t})"),
                        None => "Release 完了".to_owned(),
                    },
                ),
                "needs-fix" => (
                    "return_needs_fix",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Error,
                    match node.pr {
                        Some(pr) => format!("エラー返却 (needs-fix) #{pr}"),
                        None => "エラー返却 (needs-fix)".to_owned(),
                    },
                ),
                "stale-approval" => (
                    "return_stale_approval",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Error,
                    match node.pr {
                        Some(pr) => format!("再承認返却 (stale-approval) #{pr}"),
                        None => "再承認返却 (stale-approval)".to_owned(),
                    },
                ),
                "blocked" => (
                    "return_blocked",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Error,
                    match node.pr {
                        Some(pr) => format!("停止返却 (blocked) #{pr}"),
                        None => "停止返却 (blocked)".to_owned(),
                    },
                ),
                "escalated" => (
                    "return_escalated",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Error,
                    match node.pr {
                        Some(pr) => format!("エスカレーション停止 (escalated) #{pr}"),
                        None => "エスカレーション停止 (escalated)".to_owned(),
                    },
                ),
                "canceled" => (
                    "discard_canceled",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Discard,
                    match node.pr {
                        Some(pr) => format!("キュー破棄 (canceled) #{pr}"),
                        None => "キュー破棄 (canceled)".to_owned(),
                    },
                ),
                "expired" => (
                    "discard_expired",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Discard,
                    match node.pr {
                        Some(pr) => format!("キュー破棄 (expired) #{pr}"),
                        None => "キュー破棄 (expired)".to_owned(),
                    },
                ),
                "withdrawn" => (
                    "discard_withdrawn",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Discard,
                    match node.pr {
                        Some(pr) => format!("キュー破棄 (withdrawn) #{pr}"),
                        None => "キュー破棄 (withdrawn)".to_owned(),
                    },
                ),
                "merge-turn" => (
                    "merge_turn_assigned",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Merge,
                    match node.pr {
                        Some(pr) => format!("Merge の番を割当 #{pr}"),
                        None => "Merge の番を割当".to_owned(),
                    },
                ),
                "release-turn" => (
                    "release_turn_assigned",
                    single_lane.unwrap_or_else(|| LANE_MQ.to_owned()),
                    NodeCategory::Release,
                    "Release の番を割当".to_owned(),
                ),
                _ => return None,
            };
            node.kind = dec.to_owned();
            node.lane_id = lane;
            node.category = cat;
            node.title = title;
            Some(node)
        }
        "update-branch" => {
            let pr = d["pr"].as_u64()?;
            node.pr = Some(pr);
            node.lane_id = LANE_GITHUB.to_owned();
            node.approved_head = opt_str(d, "approved_head");
            node.prev_head = opt_str(d, "expected_head");
            node.base_ref = opt_str(d, "base_ref");
            node.attempt = opt_u32(d, "attempt");
            node.max_attempts = opt_u32(d, "max_attempts");
            if let Some(cs) = pr_callers_hint.get(&(repo.to_owned(), pr)) {
                attach_callers(&mut node, cs, callers_reg);
            }
            if let Some(ids) = pr_intents_hint.get(&(repo.to_owned(), pr)) {
                node.intent_ids = ids.clone();
            }
            let ok = d["ok"].as_bool().unwrap_or(false);
            let kind = opt_str(d, "kind");
            if ok || d["timed_out"].as_bool() == Some(true) {
                let att = format_attempt(node.attempt, node.max_attempts);
                node.kind = "update_branch_start".to_owned();
                node.category = NodeCategory::UpdateBranch;
                node.title = format!("update-branch #{pr}{att}");
                node.reason = format!(
                    "最新 {} を取り込むため update-branch を実行{att}",
                    node.base_ref.as_deref().unwrap_or("base")
                );
            } else if kind.as_deref() == Some("conflict") {
                node.kind = "update_branch_conflict".to_owned();
                node.category = NodeCategory::Error;
                node.title = format!("update-branch 競合 #{pr}");
                node.reason = "最新 base の取り込みで競合が発生".to_owned();
                node.message = opt_str(d, "error");
            } else {
                node.kind = "update_branch_failed".to_owned();
                node.category = NodeCategory::Error;
                node.title = format!("update-branch 失敗 #{pr}");
                node.reason =
                    opt_str(d, "error").unwrap_or_else(|| "update-branch 失敗".to_owned());
            }
            Some(node)
        }
        "update-branch-accepted" => {
            let pr = d["pr"].as_u64()?;
            node.pr = Some(pr);
            node.lane_id = LANE_MQ.to_owned();
            node.kind = "update_branch_verified".to_owned();
            node.category = NodeCategory::UpdateBranch;
            node.approved_head = opt_str(d, "approved_head");
            node.prev_head = opt_str(d, "prev_head");
            node.new_head = opt_str(d, "new_head");
            node.base_parent = opt_str(d, "base_parent");
            node.attempt = opt_u32(d, "attempts");
            if let Some(cs) = pr_callers_hint.get(&(repo.to_owned(), pr)) {
                attach_callers(&mut node, cs, callers_reg);
            }
            if let Some(ids) = pr_intents_hint.get(&(repo.to_owned(), pr)) {
                node.intent_ids = ids.clone();
            }
            node.title = format!("新 head 4条件検証通過 #{pr}");
            node.reason = format!(
                "自動 update-branch の新 head ({} → {}) を検証して承認を引き継いだ",
                short(node.prev_head.as_deref().unwrap_or("")),
                short(node.new_head.as_deref().unwrap_or(""))
            );
            Some(node)
        }
        "merge" => {
            let pr = d["pr"].as_u64()?;
            node.pr = Some(pr);
            node.lane_id = LANE_GITHUB.to_owned();
            node.prev_head = opt_str(d, "head");
            node.approved_head = opt_str(d, "approved_head");
            node.method = opt_str(d, "method");
            if let Some(cs) = pr_callers_hint.get(&(repo.to_owned(), pr)) {
                attach_callers(&mut node, cs, callers_reg);
            }
            if let Some(ids) = pr_intents_hint.get(&(repo.to_owned(), pr)) {
                node.intent_ids = ids.clone();
            }
            let merged = d["seen"]["state"].as_str() == Some("MERGED");
            if merged {
                node.kind = "merge_succeeded".to_owned();
                node.category = NodeCategory::Merge;
                node.merge_sha = d["seen"]["mergeCommit"]["oid"]
                    .as_str()
                    .map(ToOwned::to_owned);
                node.url = d["seen"]["url"].as_str().map(ToOwned::to_owned);
                node.title = format!("Merge 完了 #{pr}");
                node.reason = format!(
                    "#{pr} を {} で merge した",
                    node.method.as_deref().unwrap_or("merge")
                );
            } else {
                node.kind = "merge_failed".to_owned();
                node.category = NodeCategory::Error;
                node.title = format!("Merge 失敗 #{pr}");
                node.reason = opt_str(d, "error").unwrap_or_else(|| "merge に失敗".to_owned());
            }
            Some(node)
        }
        "release-pr-merge" => {
            let pr = d["pr"].as_u64()?;
            let kind = opt_str(d, "kind").unwrap_or_else(|| "bump-pr".to_owned());
            let merged = d["seen"]["state"].as_str() == Some("MERGED");
            node.pr = Some(pr);
            node.lane_id = LANE_GITHUB.to_owned();
            node.strategy = Some(kind.clone());
            node.method = opt_str(d, "method");
            node.prev_head = opt_str(d, "head");
            if merged {
                node.kind = "release_pr_merged".to_owned();
                node.category = NodeCategory::Release;
                node.title = format!("版上げ PR 自動 Merge #{pr}");
                node.reason = format!("{kind} PR #{pr} を自動 merge した");
            } else {
                node.kind = "release_pr_merge_failed".to_owned();
                node.category = NodeCategory::Error;
                node.title = format!("版上げ PR Merge 失敗 #{pr}");
                node.reason =
                    opt_str(d, "error").unwrap_or_else(|| "release PR merge 失敗".to_owned());
            }
            Some(node)
        }
        "create-tag" => {
            let tag = opt_str(d, "tag")?;
            let ok = d["ok"].as_bool().unwrap_or(false);
            node.lane_id = LANE_GITHUB.to_owned();
            node.tag = Some(tag.clone());
            node.merge_sha = opt_str(d, "commit");
            if ok {
                node.kind = "release_tag_created".to_owned();
                node.category = NodeCategory::Release;
                node.title = format!("タグ作成 {tag}");
                node.reason = format!("タグ {tag} を作成");
            } else {
                node.kind = "release_tag_failed".to_owned();
                node.category = NodeCategory::Error;
                node.title = format!("タグ作成失敗 {tag}");
                node.reason = opt_str(d, "error").unwrap_or_else(|| "タグ作成失敗".to_owned());
            }
            Some(node)
        }
        "workflow-dispatch" => {
            let wf = opt_str(d, "workflow")?;
            let ok = d["ok"].as_bool().unwrap_or(false);
            node.lane_id = LANE_GITHUB.to_owned();
            node.strategy = Some("workflow-dispatch".to_owned());
            node.base_ref = opt_str(d, "ref");
            if ok || d["timed_out"].as_bool() == Some(true) {
                node.kind = "release_workflow_dispatched".to_owned();
                node.category = NodeCategory::Release;
                node.title = format!("Release workflow 起動 ({})", clean(&wf, 30));
                node.reason = format!("workflow {wf} を起動");
            } else {
                node.kind = "release_workflow_failed".to_owned();
                node.category = NodeCategory::Error;
                node.title = "Release workflow 起動失敗".to_owned();
                node.reason = opt_str(d, "error").unwrap_or_else(|| "workflow 起動失敗".to_owned());
            }
            Some(node)
        }
        "spawn-release-worker" => {
            let ok = d["ok"].as_bool().unwrap_or(false);
            let w = opt_str(d, "terminal")
                .or_else(|| opt_str(d, "name"))
                .unwrap_or_else(|| "worker".to_owned());
            node.lane_id = LANE_WORKER.to_owned();
            node.worker = Some(w.clone());
            node.prs = u64_list(&d["prs"]).unwrap_or_default();
            node.strategy = Some("bump-pr".to_owned());
            if ok {
                node.kind = "release_worker_spawned".to_owned();
                node.category = NodeCategory::Release;
                node.title = format!("Release ワーカー起動 ({w})");
                node.reason = format!("release 専用ワーカー {w} を起動");
            } else {
                node.kind = "release_worker_failed".to_owned();
                node.category = NodeCategory::Error;
                node.title = "Release ワーカー起動失敗".to_owned();
                node.reason = opt_str(d, "error").unwrap_or_else(|| "ワーカー起動失敗".to_owned());
            }
            Some(node)
        }
        "retire-release-worker" => {
            node.lane_id = LANE_WORKER.to_owned();
            node.worker = opt_str(d, "terminal").or_else(|| opt_str(d, "name"));
            node.kind = "release_worker_retired".to_owned();
            node.category = NodeCategory::Release;
            node.title = "ワーカー交代 (ログイン切れ)".to_owned();
            node.reason = "ログイン切れのためワーカーを交代".to_owned();
            Some(node)
        }
        "pause" => {
            node.lane_id = LANE_MQ.to_owned();
            node.kind = "control_pause".to_owned();
            node.category = NodeCategory::Control;
            node.title = "一時停止 (pause)".to_owned();
            let reason = opt_str(d, "reason");
            node.reason = match &reason {
                Some(r) => format!("手動でキューを一時停止 (pause: {r})"),
                None => "手動でキューを一時停止 (pause)".to_owned(),
            };
            node.message = reason;
            Some(node)
        }
        "resume" => {
            node.lane_id = LANE_MQ.to_owned();
            node.kind = "control_resume".to_owned();
            node.category = NodeCategory::Control;
            node.title = "再開 (resume)".to_owned();
            node.reason = "手動でキューを再開 (resume)".to_owned();
            Some(node)
        }
        "release-breaker" => {
            node.lane_id = LANE_MQ.to_owned();
            node.kind = "breaker_opened".to_owned();
            node.category = NodeCategory::Error;
            node.title = "遮断器を開放 (停止)".to_owned();
            node.reason = opt_str(d, "why").unwrap_or_else(|| "release 遮断器を開放".to_owned());
            Some(node)
        }
        "shadow-merge" => {
            let pr = d["pr"].as_u64()?;
            node.pr = Some(pr);
            node.lane_id = LANE_MQ.to_owned();
            node.kind = "shadow_merge".to_owned();
            node.category = NodeCategory::Merge;
            node.method = opt_str(d, "method");
            node.title = format!("shadow merge #{pr}");
            node.reason = format!(
                "機械なら --{} で merge した所 (shadow)",
                node.method.as_deref().unwrap_or("merge")
            );
            Some(node)
        }
        "shadow-update-branch" => {
            let pr = d["pr"].as_u64()?;
            node.pr = Some(pr);
            node.lane_id = LANE_MQ.to_owned();
            node.kind = "shadow_update_branch".to_owned();
            node.category = NodeCategory::UpdateBranch;
            node.base_ref = opt_str(d, "base_ref");
            node.title = format!("shadow update-branch #{pr}");
            node.reason = format!(
                "機械なら最新 {} を update-branch で取り込んだ所 (shadow)",
                node.base_ref.as_deref().unwrap_or("base")
            );
            Some(node)
        }
        "lease-take" => {
            // 手動取得 (intent_ids 空) だけをノイズ少なめに表示する
            if !str_list(&d["intent_ids"]).is_empty() {
                return None;
            }
            node.lane_id = LANE_MQ.to_owned();
            node.kind = "lease_acquired".to_owned();
            node.category = NodeCategory::Control;
            node.lease_owner = opt_str(d, "owner");
            node.lease_purpose = opt_str(d, "purpose");
            node.title = "占有札を手動取得".to_owned();
            node.reason = opt_str(d, "reason").unwrap_or_else(|| "占有札を取得".to_owned());
            Some(node)
        }
        "lease-drop" => {
            node.lane_id = LANE_MQ.to_owned();
            node.kind = "lease_dropped".to_owned();
            node.category = NodeCategory::Control;
            node.title = "占有札を解放".to_owned();
            node.reason = opt_str(d, "why").unwrap_or_else(|| "占有札を解放".to_owned());
            Some(node)
        }
        _ => None,
    }
}

fn format_attempt(attempt: Option<u32>, max_attempts: Option<u32>) -> String {
    match (attempt, max_attempts) {
        (Some(a), Some(m)) => format!(" ({a}/{m})"),
        (Some(a), None) => format!(" ({a}回目)"),
        _ => String::new(),
    }
}

/// 新形式 `decision` コードが同じ時刻で覆う既存監査ログの `what` 名。
fn legacy_what_for_decision(dec: &str) -> Option<&'static str> {
    match dec {
        "merge_succeeded" | "merge_failed" => Some("merge"),
        "update_branch_start"
        | "update_branch_conflict"
        | "update_branch_head_mismatch"
        | "update_branch_failed" => Some("update-branch"),
        "update_branch_verified" => Some("update-branch-accepted"),
        "release_pr_merged" | "release_pr_merge_failed" => Some("release-pr-merge"),
        "release_tag_created" | "release_tag_failed" => Some("create-tag"),
        "release_workflow_dispatched" | "release_workflow_failed" => Some("workflow-dispatch"),
        "release_worker_spawned" => Some("spawn-release-worker"),
        "release_worker_retired" => Some("retire-release-worker"),
        "control_pause" => Some("pause"),
        "control_resume" => Some("resume"),
        "breaker_opened" => Some("release-breaker"),
        "shadow_merge" => Some("shadow-merge"),
        "shadow_update_branch" => Some("shadow-update-branch"),
        "lease_acquired" => Some("lease-take"),
        "lease_dropped" => Some("lease-drop"),
        _ => None,
    }
}

/// `--pr N` フィルタ: PR `#N` を直接参照するノードと、その PR に関わる `intent_id` を共有するノードを残す。
fn filter_by_pr(nodes: Vec<GraphNode>, target_pr: u64) -> Vec<GraphNode> {
    let mut related_intents: BTreeSet<String> = BTreeSet::new();
    for n in &nodes {
        if n.pr == Some(target_pr)
            || n.prs.contains(&target_pr)
            || n.overtaken_prs.contains(&target_pr)
        {
            for id in &n.intent_ids {
                related_intents.insert(id.clone());
            }
        }
    }
    nodes
        .into_iter()
        .filter(|n| {
            n.pr == Some(target_pr)
                || n.prs.contains(&target_pr)
                || n.overtaken_prs.contains(&target_pr)
                || n.intent_ids.iter().any(|id| related_intents.contains(id))
        })
        .collect()
}

/// 時系列ノード列から有向非巡回 (DAG) の因果エッジを構築する。
fn build_edges(nodes: &[GraphNode]) -> Vec<GraphEdge> {
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut seen_pairs: BTreeSet<(String, String, EdgeKind)> = BTreeSet::new();
    let mut last_by_pr: BTreeMap<(String, u64), String> = BTreeMap::new();
    let mut last_by_intent: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut last_release: BTreeMap<String, String> = BTreeMap::new();
    let mut last_control: BTreeMap<String, String> = BTreeMap::new();

    let mut add_edge = |from: &str, to: &str, kind: EdgeKind, label: String, pr: Option<u64>| {
        if from.is_empty() || from == to {
            return;
        }
        let key = (from.to_owned(), to.to_owned(), kind);
        if seen_pairs.insert(key) {
            let id = format!("e{}", edges.len() + 1);
            edges.push(GraphEdge {
                id,
                from: from.to_owned(),
                to: to.to_owned(),
                kind,
                label,
                pr,
            });
        }
    };

    for n in nodes {
        let repo = &n.repo;
        match n.kind.as_str() {
            "queue_enqueued" => {
                // 同一会話の先行 merge 依頼 → release 依頼は緩やかに繋がない (別 intent として release 合流で結ぶ)
                if let Some(pr) = n.pr {
                    // 同じ PR の再承認なら前の終了/返却ノードから繋ぐ
                    if let Some(prev) = last_by_pr.get(&(repo.clone(), pr)) {
                        add_edge(
                            prev,
                            &n.id,
                            EdgeKind::Submit,
                            format!("再依頼 #{pr}"),
                            Some(pr),
                        );
                    }
                    last_by_pr.insert((repo.clone(), pr), n.id.clone());
                }
                for iid in &n.intent_ids {
                    last_by_intent.insert((repo.clone(), iid.clone()), n.id.clone());
                }
            }
            "overtake" => {
                if let Some(pr) = n.pr {
                    if let Some(prev) = last_by_pr.get(&(repo.clone(), pr)) {
                        add_edge(prev, &n.id, EdgeKind::Flow, format!("#{pr}"), Some(pr));
                    }
                    for &over in &n.overtaken_prs {
                        if let Some(prev) = last_by_pr.get(&(repo.clone(), over)) {
                            add_edge(
                                prev,
                                &n.id,
                                EdgeKind::Overtake,
                                format!("#{over} を追い越し"),
                                Some(pr),
                            );
                        }
                    }
                    last_by_pr.insert((repo.clone(), pr), n.id.clone());
                }
            }
            "control_flush" => {
                if let Some(prev) = last_release.get(repo) {
                    add_edge(prev, &n.id, EdgeKind::Control, "flush".to_owned(), None);
                }
                last_control.insert(repo.clone(), n.id.clone());
            }
            "control_pause" | "control_resume" => {
                if let Some(prev) = last_control.get(repo) {
                    add_edge(prev, &n.id, EdgeKind::Control, n.title.clone(), None);
                }
                last_control.insert(repo.clone(), n.id.clone());
            }
            "discard_cancel_requested" => {
                let mut linked = false;
                for iid in &n.intent_ids {
                    if let Some(prev) = last_by_intent.get(&(repo.clone(), iid.clone())) {
                        add_edge(prev, &n.id, EdgeKind::Discard, "cancel".to_owned(), n.pr);
                        linked = true;
                    }
                    last_by_intent.insert((repo.clone(), iid.clone()), n.id.clone());
                }
                if !linked
                    && let Some(pr) = n.pr
                    && let Some(prev) = last_by_pr.get(&(repo.clone(), pr))
                {
                    add_edge(
                        prev,
                        &n.id,
                        EdgeKind::Discard,
                        "cancel".to_owned(),
                        Some(pr),
                    );
                    last_by_pr.insert((repo.clone(), pr), n.id.clone());
                }
            }
            "release_train_joined"
            | "wait_release_coming_merges"
            | "wait_release_debounce"
            | "wait_release_lease"
            | "wait_release_bump_pr"
            | "wait_release_main_ci"
            | "wait_release_workflow"
            | "wait_bot_release_pr"
            | "release_same_tree_shortcut"
            | "release_worker_spawned"
            | "release_worker_retired"
            | "release_pr_merged"
            | "release_pr_merge_failed"
            | "release_tag_created"
            | "release_tag_failed"
            | "release_workflow_dispatched"
            | "release_workflow_failed"
            | "release_turn_assigned"
            | "release_completed" => {
                let mut sources: Vec<(String, EdgeKind, String, Option<u64>)> = Vec::new();
                let is_join = n.kind == "release_train_joined" || n.intent_ids.len() >= 2;
                let edge_kind = match n.kind.as_str() {
                    "release_completed" | "release_turn_assigned" => EdgeKind::Return,
                    "release_worker_spawned"
                    | "release_pr_merged"
                    | "release_tag_created"
                    | "release_workflow_dispatched" => EdgeKind::Execute,
                    _ if is_join => EdgeKind::Join,
                    _ => EdgeKind::Flow,
                };
                if n.kind == "release_completed" {
                    if let Some(prev) = last_release.get(repo) {
                        let lbl = n
                            .tag
                            .as_ref()
                            .map_or_else(|| "release 完了".to_owned(), |t| format!("完了 {t}"));
                        sources.push((prev.clone(), EdgeKind::Return, lbl, None));
                    } else {
                        for iid in &n.intent_ids {
                            if let Some(prev) = last_by_intent.get(&(repo.clone(), iid.clone())) {
                                sources.push((
                                    prev.clone(),
                                    EdgeKind::Return,
                                    "release 完了".to_owned(),
                                    None,
                                ));
                            }
                        }
                    }
                } else {
                    // まず直前の共有 release ステップから繋ぐ
                    let mut linked_from_release = false;
                    if let Some(prev_rel) = last_release.get(repo) {
                        sources.push((prev_rel.clone(), edge_kind, short_edge_label(n), n.pr));
                        linked_from_release = true;
                    }
                    // flush 制御があれば繋ぐ
                    if matches!(
                        n.kind.as_str(),
                        "release_worker_spawned"
                            | "release_tag_created"
                            | "release_workflow_dispatched"
                            | "release_turn_assigned"
                    ) && let Some(ctrl) = last_control.get(repo)
                        && nodes
                            .iter()
                            .any(|x| x.id == *ctrl && x.kind == "control_flush")
                    {
                        sources.push((ctrl.clone(), EdgeKind::Control, "flush".to_owned(), None));
                    }
                    // まだ release 鎖に未合流の PR / intent を合流エッジで繋ぐ
                    if !linked_from_release || n.kind == "release_train_joined" {
                        for &pr in &n.prs {
                            if let Some(prev) = last_by_pr.get(&(repo.clone(), pr)) {
                                sources.push((
                                    prev.clone(),
                                    if is_join {
                                        EdgeKind::Join
                                    } else {
                                        EdgeKind::Flow
                                    },
                                    format!("#{pr}"),
                                    Some(pr),
                                ));
                            }
                        }
                        for iid in &n.intent_ids {
                            if let Some(prev) = last_by_intent.get(&(repo.clone(), iid.clone())) {
                                sources.push((
                                    prev.clone(),
                                    if is_join {
                                        EdgeKind::Join
                                    } else {
                                        EdgeKind::Flow
                                    },
                                    short_edge_label(n),
                                    None,
                                ));
                            }
                        }
                    }
                }

                for (from, ek, lbl, pr) in sources {
                    add_edge(&from, &n.id, ek, lbl, pr);
                }

                if n.kind != "release_completed" {
                    last_release.insert(repo.clone(), n.id.clone());
                }
                for iid in &n.intent_ids {
                    last_by_intent.insert((repo.clone(), iid.clone()), n.id.clone());
                }
            }
            "wait_release_prs" => {
                for iid in &n.intent_ids {
                    if let Some(prev) = last_by_intent.get(&(repo.clone(), iid.clone())) {
                        add_edge(prev, &n.id, EdgeKind::Flow, "merge 待ち".to_owned(), None);
                    }
                    last_by_intent.insert((repo.clone(), iid.clone()), n.id.clone());
                }
            }
            _ => {
                // 単一 PR / エラー返却 / 破棄 / 遮断器 / 札操作
                let ek = match n.category {
                    NodeCategory::Error => {
                        if n.kind.starts_with("return_") {
                            EdgeKind::Return
                        } else {
                            EdgeKind::Execute
                        }
                    }
                    NodeCategory::Discard => EdgeKind::Discard,
                    NodeCategory::Merge if n.kind == "merge_turn_assigned" => EdgeKind::Return,
                    NodeCategory::UpdateBranch | NodeCategory::Merge
                        if n.lane_id == LANE_GITHUB =>
                    {
                        EdgeKind::Execute
                    }
                    NodeCategory::Control => EdgeKind::Control,
                    _ => EdgeKind::Flow,
                };
                let label = short_edge_label(n);
                let mut linked = false;
                if let Some(pr) = n.pr {
                    if let Some(prev) = last_by_pr.get(&(repo.clone(), pr)) {
                        add_edge(prev, &n.id, ek, label.clone(), Some(pr));
                        linked = true;
                    }
                    last_by_pr.insert((repo.clone(), pr), n.id.clone());
                }
                if !linked {
                    for iid in &n.intent_ids {
                        if let Some(prev) = last_by_intent.get(&(repo.clone(), iid.clone())) {
                            add_edge(prev, &n.id, ek, label.clone(), n.pr);
                            linked = true;
                        }
                    }
                }
                if !linked
                    && n.kind == "breaker_opened"
                    && let Some(prev_rel) = last_release.get(repo)
                {
                    add_edge(
                        prev_rel,
                        &n.id,
                        EdgeKind::Return,
                        "遮断器開放".to_owned(),
                        n.pr,
                    );
                }
                for iid in &n.intent_ids {
                    last_by_intent.insert((repo.clone(), iid.clone()), n.id.clone());
                }
            }
        }
    }

    edges
}

fn short_edge_label(n: &GraphNode) -> String {
    match n.kind.as_str() {
        "update_branch_start" => {
            format!("update-branch{}", format_attempt(n.attempt, n.max_attempts))
        }
        "update_branch_verified" => "4条件検証".to_owned(),
        "wait_update_branch_reflect" => "反映待ち".to_owned(),
        "wait_ci_settle" => "CI 登録待ち".to_owned(),
        "wait_ci" => "CI 待ち".to_owned(),
        "merge_succeeded" | "merge_completed_external" => "merge".to_owned(),
        "merge_failed" => "merge 失敗".to_owned(),
        "merge_turn_assigned" => "merge の番".to_owned(),
        "release_train_joined" => "train 合流".to_owned(),
        "wait_release_debounce" => "debounce".to_owned(),
        "release_worker_spawned" => "ワーカー起動".to_owned(),
        "release_pr_merged" => "版上げ PR merge".to_owned(),
        "release_tag_created" => n.tag.clone().unwrap_or_else(|| "tag 作成".to_owned()),
        "release_turn_assigned" => "release の番".to_owned(),
        "return_needs_fix" => "返却 (needs-fix)".to_owned(),
        "return_stale_approval" => "返却 (stale-approval)".to_owned(),
        "return_blocked" => "返却 (blocked)".to_owned(),
        "return_escalated" => "停止 (escalated)".to_owned(),
        "discard_canceled" => "破棄 (canceled)".to_owned(),
        "discard_expired" => "破棄 (expired)".to_owned(),
        "discard_withdrawn" => "破棄 (withdrawn)".to_owned(),
        _ => clean(&n.title, 28),
    }
}
