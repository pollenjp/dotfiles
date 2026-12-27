//! `pjp hub panel push` (`pjp mark panel` / `hook stop`) 時に、`pjp mq` の読み取り専用サマリ (`<state>/pjp/mq/repos/*/*/*/view.json`)
//! から、この会話に関係する active な repo を拾い、panel 出力へキュー状態節 (`id: "mq-auto"`) を自動注入する。
//!
//! - herdr-app 側の写し (`herdr-app/panel.json`) には `type: "mq"` 節 ([`inject`])、cc-pages 向け出力には cc-pages 互換の
//!   `type: "markdown"` 節 ([`inject_markdown`]) を差し込む
//! - 正本 `panel.json` に既に `type: "mq"` 節または `id: "mq-auto"` 節がある場合は正本を優先し、二重注入しない
//! - 関係する active な repo が無ければ何も差し込まない
//! - `actions` のボタンは `send-check` 経由の安全なテキスト送信 (`choice.answer`) のみを生成し、UI から直接シェルコマンドを実行させない

use std::collections::BTreeSet;

use pjp_core::time::{Timestamp, parse_time};
use serde_json::{Map, Value, json};

use crate::hc::Runner;
use crate::mark::panel::pr_urls;
use crate::mqbox::{Boxes, EventKind, FRESH_SECS, OutboxEvent, RepoBox, read_json, turn_is_live};

/// 自動注入する節の id と題。
pub const MQ_AUTO_ID: &str = "mq-auto";
pub const MQ_AUTO_TITLE: &str = "merge・release キュー";
const VIEW_FILE: &str = "view.json";

/// この会話に関係する端末・チケットの文脈 (panel の `work` 行にある PR の repo は `inject` 時に panel から集める)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MqContext {
    /// この会話の端末 ID と、紐づく生きている子端末のアドレス。
    pub terminals: BTreeSet<String>,
    /// この会話の `pjp.ticket` と、紐づく生きている子のチケット。
    pub tickets: BTreeSet<String>,
}

impl MqContext {
    pub fn for_terminal(id: &str, ticket: Option<&str>) -> Self {
        let mut ctx = Self::default();
        ctx.add_terminal(id);
        if let Some(t) = ticket {
            ctx.add_ticket(t);
        }
        ctx
    }

    pub fn add_terminal(&mut self, addr: &str) {
        let t = addr.trim();
        if t.is_empty() {
            return;
        }
        self.terminals.insert(t.to_owned());
        if let Some((_, short)) = t.rsplit_once('/')
            && !short.is_empty()
        {
            self.terminals.insert(short.to_owned());
        }
    }

    pub fn add_ticket(&mut self, ticket: &str) {
        let t = ticket.trim();
        if !t.is_empty() {
            self.tickets.insert(t.to_owned());
        }
    }
}

/// 正本に既に `type: "mq"` 節または `id: "mq-auto"` 節があるか。
fn has_existing_mq_section(sections: &[Value]) -> bool {
    sections
        .iter()
        .any(|s| s["type"].as_str() == Some("mq") || s["id"].as_str() == Some(MQ_AUTO_ID))
}

/// 関係する active な repo の表示エントリを集める (正本に既に `mq` / `mq-auto` がある・該当 repo が無い場合は None)。
fn collect_repo_entries(r: &dyn Runner, panel: &Value, ctx: &MqContext) -> Option<Vec<Value>> {
    let sections = panel.get("sections").and_then(Value::as_array)?;
    if has_existing_mq_section(sections) {
        return None;
    }
    let state_dir = r.state_dir().ok()?;
    let boxes = Boxes::at(&state_dir);
    if !boxes.exists() {
        return None;
    }
    let now = r.now().ok()?;
    let panel_repos = repos_in_panel(panel);
    let mut repos_out: Vec<Value> = Vec::new();
    for repo_box in boxes.repos() {
        if let Some(entry) = build_repo_entry(&repo_box, &panel_repos, ctx, now) {
            repos_out.push(entry);
        }
    }
    (!repos_out.is_empty()).then_some(repos_out)
}

fn insert_mq_section(panel: &Value, mq_section: Value) -> Value {
    let mut out = panel.clone();
    if let Some(secs) = out.get_mut("sections").and_then(Value::as_array_mut) {
        let at = secs
            .iter()
            .position(|s| s["type"].as_str() == Some("work"))
            .or_else(|| secs.iter().position(|s| s["type"].as_str() == Some("qa")))
            .map_or(0, |i| i + 1);
        secs.insert(at, mq_section);
    }
    out
}

/// `panel` の写しに、関係する active な repo があれば `type: "mq"` 節 (`id: "mq-auto"`) を差し込んで返す。
/// 正本に既に `type: "mq"` 節または `id: "mq-auto"` 節がある場合、または該当 repo が無ければ `panel` をそのまま返す。
pub fn inject(r: &dyn Runner, panel: &Value, ctx: &MqContext) -> Value {
    let Some(repos_out) = collect_repo_entries(r, panel, ctx) else {
        return panel.clone();
    };
    let mq_section = json!({
        "type": "mq",
        "id": MQ_AUTO_ID,
        "title": MQ_AUTO_TITLE,
        "repos": repos_out,
    });
    insert_mq_section(panel, mq_section)
}

/// cc-pages 向けの `panel` に、関係する active な repo があれば cc-pages 互換の `type: "markdown"` 節 (`id: "mq-auto"`) を差し込んで返す。
/// 正本に既に `type: "mq"` 節または `id: "mq-auto"` 節がある場合、または該当 repo が無ければ `panel` をそのまま返す。
pub fn inject_markdown(r: &dyn Runner, panel: &Value, ctx: &MqContext) -> Value {
    let Some(repos_out) = collect_repo_entries(r, panel, ctx) else {
        return panel.clone();
    };
    let mq_section = json!({
        "type": "markdown",
        "id": MQ_AUTO_ID,
        "title": MQ_AUTO_TITLE,
        "text": render_markdown(&repos_out),
    });
    insert_mq_section(panel, mq_section)
}

fn render_markdown(repos: &[Value]) -> String {
    let mut lines = Vec::new();
    for entry in repos {
        let repo = entry["repo"].as_str().unwrap_or("-");
        let paused = entry["paused"].as_bool().unwrap_or(false);
        if paused {
            lines.push(format!("- **`{repo}`** [paused]"));
        } else {
            lines.push(format!("- **`{repo}`**"));
        }
        if let Some(waiting) = entry["waiting"].as_str().filter(|s| !s.is_empty()) {
            lines.push(format!("  - 状態: {waiting}"));
        }
        if let Some(lease) = entry["lease"].as_str().filter(|s| !s.is_empty()) {
            lines.push(format!("  - 占有札: `{lease}`"));
        }
        if let Some(merges) = entry["merges"].as_array().filter(|a| !a.is_empty()) {
            lines.push("  - merge 待ち:".to_owned());
            for item in merges {
                lines.push(format!("    - {}", format_md_item(item)));
            }
        }
        if let Some(releases) = entry["releases"].as_array().filter(|a| !a.is_empty()) {
            lines.push("  - release 待ち:".to_owned());
            for item in releases {
                lines.push(format!("    - {}", format_md_item(item)));
            }
        }
    }
    lines.join("\n")
}

fn format_md_item(item: &Value) -> String {
    let label = item["label"].as_str().unwrap_or("-");
    let state = item["state"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let note = item["note"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match (state, note) {
        (Some(st), Some(n)) => format!("`{label}`: {st} ({n})"),
        (Some(st), None) => format!("`{label}`: {st}"),
        (None, Some(n)) => format!("`{label}` ({n})"),
        (None, None) => format!("`{label}`"),
    }
}

/// panel の `work` / `prs` 節に含まれる PR URL から repo slug (`github.com/<owner>/<repo>`、小文字) を集める。
fn repos_in_panel(panel: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Some(sections) = panel.get("sections").and_then(Value::as_array) else {
        return out;
    };
    for s in sections {
        if !matches!(s["type"].as_str(), Some("work" | "prs")) {
            continue;
        }
        collect_pr_repos(&s["rows"], &mut out);
    }
    out
}

fn collect_pr_repos(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) => {
            for pr in pr_urls(s) {
                out.insert(format!(
                    "github.com/{}/{}",
                    pr.owner.to_ascii_lowercase(),
                    pr.repo.to_ascii_lowercase()
                ));
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_pr_repos(x, out)),
        Value::Object(m) => m.values().for_each(|x| collect_pr_repos(x, out)),
        _ => {}
    }
}

/// caller のラベル (`ABC-1 (t8)`・`t8`・`ABC-1`) が `ctx` の端末またはチケットに当たるか。
fn caller_matches(label: &str, ctx: &MqContext) -> bool {
    let s = label.trim();
    if s.is_empty() {
        return false;
    }
    for ticket in &ctx.tickets {
        if s == ticket || s.starts_with(&format!("{ticket} (")) {
            return true;
        }
    }
    for term in &ctx.terminals {
        if s == term
            || s.ends_with(&format!("({term})"))
            || s.ends_with(&format!("/{term})"))
            || s.ends_with(&format!("/{term}"))
        {
            return true;
        }
    }
    false
}

/// 占有札の `owner` (`hc:<machine>/<term>`・`orca:<machine>/<handle>`・`ticket:<id>`) が `ctx` に当たるか。
fn lease_owner_matches(owner: &str, ctx: &MqContext) -> bool {
    if let Some(rest) = owner
        .strip_prefix("hc:")
        .or_else(|| owner.strip_prefix("orca:"))
    {
        let term = rest.split_once('/').map_or(rest, |(_, t)| t);
        if ctx.terminals.contains(term) {
            return true;
        }
        if let Some((_, short)) = term.rsplit_once('/')
            && ctx.terminals.contains(short)
        {
            return true;
        }
    }
    if let Some(ticket) = owner.strip_prefix("ticket:")
        && ctx.tickets.contains(ticket)
    {
        return true;
    }
    ctx.terminals.contains(owner)
}

fn is_action_event(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::Escalated
            | EventKind::NeedsFix
            | EventKind::StaleApproval
            | EventKind::Blocked
            | EventKind::ReleaseTurn
            | EventKind::MergeTurn
    )
}

/// この会話宛ての未読の要対応イベントを集める。
fn unread_actions(
    repo_box: &RepoBox,
    lease: Option<&Value>,
    ctx: &MqContext,
    now: Timestamp,
) -> Vec<OutboxEvent> {
    let Ok((events, _)) = repo_box.events(None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ev in events {
        if !is_action_event(ev.kind) || now.secs - ev.at.secs > FRESH_SECS {
            continue;
        }
        if !turn_is_live(&ev, lease, now) {
            continue;
        }
        let mine: Vec<String> = ev
            .targets
            .iter()
            .filter(|t| {
                t.terminal
                    .as_deref()
                    .is_some_and(|term| ctx.terminals.contains(term))
                    || t.ticket
                        .as_deref()
                        .is_some_and(|tk| ctx.tickets.contains(tk))
            })
            .map(crate::mqbox::CallerInfo::key)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let unread = mine
            .iter()
            .any(|dest| repo_box.acks(dest).is_ok_and(|a| a.unread(&ev.id, now)));
        if unread {
            out.push(ev);
        }
    }
    out
}

// dotfiles-ref.LINT.IfChange(mq-view)
fn build_repo_entry(
    repo_box: &RepoBox,
    panel_repos: &BTreeSet<String>,
    ctx: &MqContext,
    now: Timestamp,
) -> Option<Value> {
    // panel 側の要約は基本フィールド (repo・paused・lease・pending_merges・pending_releases・waiting_reason・next_eval_at)
    // と任意拡張の worker_daily (本日の日次上限到達時のみ resume ボタンを出す) を使い、
    // リッチ表示向けの追加フィールド (lease_activity・release_activity・title・checks・require_prs) は後方互換で無視する
    let view = read_json(&repo_box.dir.join(VIEW_FILE)).ok()??;
    let slug = view["repo"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&repo_box.slug)
        .to_ascii_lowercase();
    let short_repo = slug.strip_prefix("github.com/").unwrap_or(&slug);
    let paused = view["paused"].as_bool().unwrap_or(false);

    let live_lease = view.get("lease").filter(|l| l.is_object()).filter(|l| {
        l["expires_at"]
            .as_str()
            .and_then(|t| parse_time(t).ok())
            .is_some_and(|t| t > now)
    });

    let pending_merges = view["pending_merges"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let pending_releases = view["pending_releases"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let actions_unread = unread_actions(repo_box, live_lease, ctx, now);
    let today = {
        let d = now.to_jst();
        format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
    };
    let worker_daily_reached = view
        .get("worker_daily")
        .and_then(Value::as_object)
        .and_then(|wd| {
            let same_day = wd.get("date").and_then(Value::as_str) == Some(today.as_str());
            let count = wd.get("count").and_then(Value::as_u64)?;
            let limit = wd.get("limit").and_then(Value::as_u64)?;
            (same_day && limit > 0 && count >= limit).then_some((count, limit))
        });

    // active 判定: 未完了 merge/release・生きた占有札・pause・日次ワーカー上限到達・未読の要対応のいずれか
    let active = !pending_merges.is_empty()
        || !pending_releases.is_empty()
        || live_lease.is_some()
        || paused
        || worker_daily_reached.is_some()
        || !actions_unread.is_empty();
    if !active {
        return None;
    }

    // この会話との関係判定
    let related = panel_repos.contains(&slug)
        || !actions_unread.is_empty()
        || live_lease
            .and_then(|l| l["owner"].as_str())
            .is_some_and(|o| lease_owner_matches(o, ctx))
        || pending_merges.iter().any(|m| {
            m["callers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|c| caller_matches(c, ctx))
        })
        || pending_releases
            .iter()
            .filter_map(|r| r["caller"].as_str())
            .any(|c| caller_matches(c, ctx));
    if !related {
        return None;
    }

    let mut entry = Map::new();
    entry.insert("repo".to_owned(), json!(short_repo));
    if paused {
        entry.insert("paused".to_owned(), json!(true));
    }

    let waiting_reason = view["waiting_reason"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let next_eval = view["next_eval_at"]
        .as_str()
        .and_then(|t| parse_time(t).ok());
    let remaining = next_eval
        .map(|t| t.secs - now.secs)
        .filter(|&s| (1..=3600).contains(&s));
    let waiting = match (waiting_reason, remaining) {
        (Some(w), Some(rem)) => Some(format!("{w} (残り {})", format_remaining(rem))),
        (Some(w), None) => Some(w.to_owned()),
        (None, Some(rem)) => Some(format!("残り {}", format_remaining(rem))),
        (None, None) => actions_unread
            .first()
            .map(|ev| format!("要対応: {}", ev.summary))
            .or_else(|| {
                worker_daily_reached.map(|(count, limit)| {
                    format!("release 専用ワーカー日次上限に到達 ({count}/{limit})")
                })
            }),
    };
    if let Some(w) = waiting {
        entry.insert("waiting".to_owned(), json!(w));
    }

    if let Some(l) = live_lease {
        entry.insert("lease".to_owned(), json!(format_lease(l)));
    }

    if !pending_merges.is_empty() {
        let items: Vec<Value> = pending_merges
            .iter()
            .filter_map(|m| {
                let pr = m["pr"].as_u64()?;
                let mut item = Map::new();
                item.insert("id".to_owned(), json!(format!("pr-{pr}")));
                item.insert("label".to_owned(), json!(format!("#{pr}")));
                if let Some(st) = m["state"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    item.insert("state".to_owned(), json!(st));
                }
                let callers: Vec<&str> = m["callers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                if !callers.is_empty() {
                    item.insert("note".to_owned(), json!(callers.join("・")));
                }
                Some(Value::Object(item))
            })
            .collect();
        if !items.is_empty() {
            entry.insert("merges".to_owned(), Value::Array(items));
        }
    }

    if !pending_releases.is_empty() {
        let items: Vec<Value> = pending_releases
            .iter()
            .map(|r| {
                let mut item = Map::new();
                if let Some(id) = r["intent_id"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    item.insert("id".to_owned(), json!(id));
                }
                let reqs: Vec<String> = r["requires"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                    .map(|n| format!("#{n}"))
                    .collect();
                let mode_tag = if r["mode"].as_str() == Some("now") {
                    " [単独]"
                } else {
                    ""
                };
                let label = if reqs.is_empty() {
                    format!("release{mode_tag}")
                } else {
                    format!("release ({}){mode_tag}", reqs.join("・"))
                };
                item.insert("label".to_owned(), json!(label));
                if let Some(st) = r["state"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    item.insert("state".to_owned(), json!(st));
                }
                if let Some(c) = r["caller"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    item.insert("note".to_owned(), json!(c));
                }
                Value::Object(item)
            })
            .collect();
        if !items.is_empty() {
            entry.insert("releases".to_owned(), Value::Array(items));
        }
    }

    // 安全なテキスト送信ボタン (UI から直接シェルコマンドを実行させない)
    let mut actions = Vec::new();
    if paused {
        actions.push(json!({
            "label": "resume",
            "answer": format!("pjp mq resume --repo {short_repo} して"),
        }));
    } else {
        actions.push(json!({
            "label": "pause",
            "answer": format!("pjp mq pause --repo {short_repo} して"),
        }));
        if worker_daily_reached.is_some() {
            actions.push(json!({
                "label": "resume",
                "answer": format!("pjp mq resume --repo {short_repo} して"),
            }));
        }
    }
    let has_train = pending_releases
        .iter()
        .any(|r| r["mode"].as_str() == Some("train"));
    if has_train {
        actions.push(json!({
            "label": "今すぐ流す",
            "answer": format!("pjp mq flush --repo {short_repo} して"),
        }));
    }
    entry.insert("actions".to_owned(), Value::Array(actions));

    Some(Value::Object(entry))
}
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/model.rs:mq-view)

fn format_remaining(secs: i64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else {
        let m = secs / 60;
        let s = secs % 60;
        if s == 0 {
            format!("{m}m")
        } else {
            format!("{m}m{s}s")
        }
    }
}

fn format_lease(l: &Value) -> String {
    let purpose = l["purpose"].as_str().unwrap_or("lease");
    let owner = l["owner"].as_str().unwrap_or("");
    if l.get("worker").is_some_and(|w| !w.is_null()) || owner.starts_with("mq-worker:") {
        return format!("{purpose} (mq-worker)");
    }
    if l.get("dispatch").is_some_and(|d| !d.is_null()) {
        return format!("{purpose} (workflow-dispatch)");
    }
    if let Some(reason) = l["reason"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return format!("{purpose}: {reason}");
    }
    format!("{purpose} ({owner})")
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 関係する active な repo があれば `id: "mq-auto"` の `type: "mq"` 節を差し込み、panel-schema の検査に通る
    //! - 正本に既に `type: "mq"` 節がある場合は二重注入しない
    //! - 関係する active な repo が無ければ何も差し込まない
    //! - pause / resume / train 待ち (flush) の安全な action ボタンを生成する
    //! - 端末・チケット・panel の `work` 行の PR のいずれかから関連 repo を拾える

    use super::*;
    use crate::testutil::{Fake, fail};

    fn write_view(f: &Fake, slug: &str, v: &Value) {
        let mut p = f.state_dir().unwrap().join("mq").join("repos");
        for part in slug.split('/') {
            p = p.join(part);
        }
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("view.json"), v.to_string()).unwrap();
    }

    fn base_panel() -> Value {
        json!({
            "version": 1,
            "title": "ハブ",
            "sections": [
                {
                    "type": "work",
                    "id": "work",
                    "title": "チケット・進み具合・PR",
                    "rows": [
                        {
                            "id": "ABC-1",
                            "who": "ハブ",
                            "children": [
                                {
                                    "kind": "pr",
                                    "id": "demo#12",
                                    "url": "https://github.com/example/demo/pull/12",
                                    "state": "open"
                                }
                            ]
                        }
                    ]
                }
            ]
        })
    }

    #[test]
    fn injects_active_related_repo_and_passes_schema() {
        let f = Fake::new(|a| fail(127, &a.join(" ")));
        let now = f.now().unwrap();
        let future = Timestamp {
            secs: now.secs + 42,
            nanos: 0,
        };
        let expires = Timestamp {
            secs: now.secs + 600,
            nanos: 0,
        };
        write_view(
            &f,
            "github.com/example/demo",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/demo",
                "paused": false,
                "lease": {
                    "schema": 1,
                    "owner": "mq-worker:t99",
                    "purpose": "release",
                    "acquired_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "reason": "bump",
                    "intent_ids": ["r1"]
                },
                "pending_merges": [{
                    "pr": 12,
                    "url": "https://github.com/example/demo/pull/12",
                    "head": "a".repeat(40),
                    "state": "CI 待ち",
                    "approved_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "intent_ids": ["m1"],
                    "callers": ["ABC-1 (t8)"]
                }],
                "pending_releases": [{
                    "intent_id": "r1",
                    "mode": "train",
                    "requires": [12],
                    "state": "#12 の merge を待つ",
                    "approved_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "caller": "ABC-1 (t8)"
                }],
                "waiting_reason": "まとめ待ち",
                "next_eval_at": crate::mqbox::iso(future),
            }),
        );
        // 無関係な repo は拾わない
        write_view(
            &f,
            "github.com/other/unrelated",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/other/unrelated",
                "paused": true,
                "lease": null,
                "pending_merges": [],
                "pending_releases": [],
                "waiting_reason": "止めてある",
                "next_eval_at": null,
            }),
        );

        let ctx = MqContext::for_terminal("t8", Some("ABC-1"));
        let out = inject(&f, &base_panel(), &ctx);
        let problems = pjp_panel_schema::check(&out);
        assert!(problems.is_empty(), "{problems:?}\n{out:#}");

        let secs = out["sections"].as_array().unwrap();
        assert_eq!(secs.len(), 2);
        assert_eq!(secs[1]["type"], "mq");
        assert_eq!(secs[1]["id"], MQ_AUTO_ID);
        assert_eq!(secs[1]["title"], MQ_AUTO_TITLE);
        let repos = secs[1]["repos"].as_array().unwrap();
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0]["repo"], "example/demo");
        assert_eq!(repos[0]["lease"], "release (mq-worker)");
        assert_eq!(repos[0]["waiting"], "まとめ待ち (残り 42s)");
        assert_eq!(repos[0]["merges"][0]["label"], "#12");
        assert_eq!(repos[0]["releases"][0]["label"], "release (#12)");
        assert_eq!(
            repos[0]["actions"],
            json!([
                {"label": "pause", "answer": "pjp mq pause --repo example/demo して"},
                {"label": "今すぐ流す", "answer": "pjp mq flush --repo example/demo して"}
            ])
        );
    }

    #[test]
    fn skips_when_canonical_already_has_mq_section() {
        let f = Fake::new(|a| fail(127, &a.join(" ")));
        let now = f.now().unwrap();
        write_view(
            &f,
            "github.com/example/demo",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/demo",
                "paused": true,
                "lease": null,
                "pending_merges": [],
                "pending_releases": [],
                "waiting_reason": "止めてある",
                "next_eval_at": null,
            }),
        );
        let mut p = base_panel();
        p["sections"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type": "mq", "id": "custom-mq", "title": "独自", "repos": []}));
        let ctx = MqContext::for_terminal("t8", Some("ABC-1"));
        let out = inject(&f, &p, &ctx);
        assert_eq!(out, p);
    }

    #[test]
    fn skips_when_no_active_repos() {
        let f = Fake::new(|a| fail(127, &a.join(" ")));
        let now = f.now().unwrap();
        write_view(
            &f,
            "github.com/example/demo",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/demo",
                "paused": false,
                "lease": null,
                "pending_merges": [],
                "pending_releases": [],
                "waiting_reason": null,
                "next_eval_at": null,
            }),
        );
        let ctx = MqContext::for_terminal("t8", Some("ABC-1"));
        let p = base_panel();
        assert_eq!(inject(&f, &p, &ctx), p);
    }

    #[test]
    fn paused_repo_offers_resume_action() {
        let f = Fake::new(|a| fail(127, &a.join(" ")));
        let now = f.now().unwrap();
        write_view(
            &f,
            "github.com/example/demo",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/demo",
                "paused": true,
                "lease": null,
                "pending_merges": [],
                "pending_releases": [],
                "waiting_reason": "止めてある",
                "next_eval_at": null,
            }),
        );
        let ctx = MqContext::for_terminal("t8", Some("ABC-1"));
        let out = inject(&f, &base_panel(), &ctx);
        let actions = &out["sections"][1]["repos"][0]["actions"];
        assert_eq!(
            actions,
            &json!([{"label": "resume", "answer": "pjp mq resume --repo example/demo して"}])
        );
    }

    #[test]
    fn inject_markdown_renders_queue_and_respects_existing_mq_auto() {
        let f = Fake::new(|a| fail(127, &a.join(" ")));
        let now = f.now().unwrap();
        let future = Timestamp {
            secs: now.secs + 42,
            nanos: 0,
        };
        let expires = Timestamp {
            secs: now.secs + 600,
            nanos: 0,
        };
        write_view(
            &f,
            "github.com/example/demo",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/demo",
                "paused": true,
                "lease": {
                    "schema": 1,
                    "owner": "orca:host-a/term_hub",
                    "purpose": "release",
                    "acquired_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "reason": "bump",
                    "intent_ids": ["r1"]
                },
                "pending_merges": [{
                    "pr": 12,
                    "url": "https://github.com/example/demo/pull/12",
                    "head": "a".repeat(40),
                    "state": "CI 待ち",
                    "approved_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "intent_ids": ["m1"],
                    "callers": ["ABC-1 (term_hub)"]
                }],
                "pending_releases": [{
                    "intent_id": "r1",
                    "mode": "train",
                    "requires": [12],
                    "state": "#12 の merge を待つ",
                    "approved_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "caller": "ABC-1 (term_hub)"
                }],
                "waiting_reason": "まとめ待ち",
                "next_eval_at": crate::mqbox::iso(future),
            }),
        );
        // PR が panel に無くても orca:<machine>/<handle> の占有札から関連 repo を拾える
        let panel_without_pr = json!({
            "version": 1,
            "title": "Orca ハブ",
            "sections": [
                {"type": "qa", "id": "qa", "title": "Q&A", "items": []}
            ]
        });
        let ctx = MqContext::for_terminal("term_hub", None);
        let out = inject_markdown(&f, &panel_without_pr, &ctx);
        let problems = pjp_panel_schema::check(&out);
        assert!(problems.is_empty(), "{problems:?}\n{out:#}");
        let secs = out["sections"].as_array().unwrap();
        assert_eq!(secs.len(), 2);
        assert_eq!(secs[1]["type"], "markdown");
        assert_eq!(secs[1]["id"], MQ_AUTO_ID);
        assert_eq!(secs[1]["title"], MQ_AUTO_TITLE);
        let text = secs[1]["text"].as_str().unwrap();
        assert!(text.contains("`example/demo`** [paused]"), "{text}");
        assert!(text.contains("まとめ待ち (残り 42s)"), "{text}");
        assert!(text.contains("release: bump"), "{text}");
        assert!(text.contains("`#12`: CI 待ち (ABC-1 (term_hub))"), "{text}");
        assert!(
            text.contains("`release (#12)`: #12 の merge を待つ (ABC-1 (term_hub))"),
            "{text}"
        );

        // 正本に既に id: "mq-auto" (markdown) があるときは inject・inject_markdown どちらも二重注入しない
        let mut with_custom_auto = panel_without_pr.clone();
        with_custom_auto["sections"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "type": "markdown",
                "id": MQ_AUTO_ID,
                "title": "手書きキュー",
                "text": "- 手書き"
            }));
        assert_eq!(inject(&f, &with_custom_auto, &ctx), with_custom_auto);
        assert_eq!(
            inject_markdown(&f, &with_custom_auto, &ctx),
            with_custom_auto
        );

        // 正本に既に type: "mq" があるときも inject_markdown は二重注入しない
        let mut with_custom_mq = panel_without_pr;
        with_custom_mq["sections"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "type": "mq",
                "id": "custom-mq",
                "title": "独自",
                "repos": []
            }));
        assert_eq!(inject_markdown(&f, &with_custom_mq, &ctx), with_custom_mq);
    }

    #[test]
    fn lease_owner_matches_orca_and_hc_prefixes() {
        let ctx = MqContext::for_terminal("term_hub", Some("ABC-1"));
        assert!(lease_owner_matches("orca:host-a/term_hub", &ctx));
        assert!(lease_owner_matches("orca:/term_hub", &ctx));
        assert!(lease_owner_matches("orca:term_hub", &ctx));
        assert!(!lease_owner_matches("orca:host-a/term_other", &ctx));
        assert!(lease_owner_matches("ticket:ABC-1", &ctx));
        let hc_ctx = MqContext::for_terminal("host-a/t8", None);
        assert!(lease_owner_matches("hc:host-a/t8", &hc_ctx));
        assert!(lease_owner_matches("hc:other/t8", &hc_ctx));
    }

    #[test]
    fn ignores_rich_view_fields_backwards_compatibly() {
        let f = Fake::new(|a| fail(127, &a.join(" ")));
        let now = f.now().unwrap();
        let expires = Timestamp {
            secs: now.secs + 600,
            nanos: 0,
        };
        write_view(
            &f,
            "github.com/example/demo",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/demo",
                "paused": false,
                "lease": {
                    "schema": 1,
                    "owner": "mq-worker:t99",
                    "purpose": "release",
                    "acquired_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "reason": "bump",
                    "intent_ids": ["r1"]
                },
                "lease_activity": {
                    "kind": "bump_pr",
                    "summary": "版上げ PR の CI 実行中",
                    "pr": 30,
                    "title": "chore(release): v1.2.0",
                    "url": "https://github.com/example/demo/pull/30",
                    "is_draft": false,
                    "conflicting": false,
                    "checks": {
                        "pass": 3,
                        "pending": 1,
                        "fail": 0,
                        "pending_names": ["ci / test"],
                        "failed_names": []
                    },
                    "workflow": null,
                    "workflow_status": null,
                    "tag": null,
                    "require_prs": []
                },
                "pending_merges": [{
                    "pr": 12,
                    "url": "https://github.com/example/demo/pull/12",
                    "title": "feat: add demo",
                    "head": "a".repeat(40),
                    "state": "CI 待ち",
                    "checks": {"pass": 2, "pending": 1, "fail": 0, "pending_names": ["ci / build"], "failed_names": []},
                    "approved_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "intent_ids": ["m1"],
                    "callers": ["ABC-1 (t8)"]
                }],
                "pending_releases": [{
                    "intent_id": "r1",
                    "mode": "train",
                    "requires": [12],
                    "require_prs": [{"number": 12, "title": "feat: add demo", "url": "https://github.com/example/demo/pull/12"}],
                    "state": "#12 の merge を待つ",
                    "approved_at": crate::mqbox::iso(now),
                    "expires_at": crate::mqbox::iso(expires),
                    "caller": "ABC-1 (t8)"
                }],
                "waiting_reason": "版上げ PR #30 が開いている",
                "next_eval_at": null,
            }),
        );
        let ctx = MqContext::for_terminal("t8", Some("ABC-1"));
        let out = inject(&f, &base_panel(), &ctx);
        let problems = pjp_panel_schema::check(&out);
        assert!(problems.is_empty(), "{problems:?}\n{out:#}");
        let repos = out["sections"][1]["repos"].as_array().unwrap();
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0]["lease"], "release (mq-worker)");
        assert_eq!(repos[0]["merges"][0]["label"], "#12");
        assert_eq!(repos[0]["releases"][0]["label"], "release (#12)");
    }

    #[test]
    fn worker_daily_reached_offers_resume_action() {
        let f = Fake::new(|a| fail(127, &a.join(" ")));
        let now = f.now().unwrap();
        let d = now.to_jst();
        let today = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
        write_view(
            &f,
            "github.com/example/demo",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/demo",
                "paused": false,
                "lease": null,
                "pending_merges": [],
                "pending_releases": [],
                "waiting_reason": null,
                "next_eval_at": null,
                "worker_daily": {"date": today, "count": 3, "limit": 3},
            }),
        );
        let ctx = MqContext::for_terminal("t8", Some("ABC-1"));
        let out = inject(&f, &base_panel(), &ctx);
        let problems = pjp_panel_schema::check(&out);
        assert!(problems.is_empty(), "{problems:?}\n{out:#}");
        let repo = &out["sections"][1]["repos"][0];
        assert_eq!(repo["waiting"], "release 専用ワーカー日次上限に到達 (3/3)");
        assert_eq!(
            repo["actions"],
            json!([
                {"label": "pause", "answer": "pjp mq pause --repo example/demo して"},
                {"label": "resume", "answer": "pjp mq resume --repo example/demo して"}
            ])
        );

        // 上限未満・前日のカウントは active にせず resume も出さない
        write_view(
            &f,
            "github.com/example/demo",
            &json!({
                "schema": 1,
                "updated_at": crate::mqbox::iso(now),
                "repo": "github.com/example/demo",
                "paused": false,
                "lease": null,
                "pending_merges": [],
                "pending_releases": [],
                "waiting_reason": null,
                "next_eval_at": null,
                "worker_daily": {"date": "2020-01-01", "count": 3, "limit": 3},
            }),
        );
        assert_eq!(inject(&f, &base_panel(), &ctx), base_panel());
    }
}
