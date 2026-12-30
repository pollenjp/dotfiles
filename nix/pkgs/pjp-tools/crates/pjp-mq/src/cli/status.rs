//! `pjp mq status` のデータ収集と表示 (既定リッチ表示・`--compact`・`--all`・`--json`)。

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use pjp_core::time::{Timestamp, parse_time};
use pjp_core::{Error, Result, exit};
use pjp_hc_child::hc::Runner;
use serde_json::{Value, json};

use crate::decide::numbers;
use crate::model::{CallerInfo, Lease, WorkerDailyView, iso, short};
use crate::store::Store;

use super::Line;

/// CI チェック名の表示上限 (これを超えた分は「ほか N 件」で畳む)。
const DISPLAY_CHECK_NAMES_MAX: usize = 3;
/// 占有札残り時間プログレスバーのマス数。
const BAR_WIDTH: usize = 10;

pub(super) fn run(
    r: &dyn Runner,
    rest: &[String],
    is_tty: bool,
    out: &mut dyn Write,
) -> Result<u8> {
    let p = Line::read(rest, &["--compact", "--all", "--json"], &[])?;
    p.none_left()?;
    if p.flag("--json") && p.flag("--compact") {
        return Err(Error::config("--json と --compact は一緒に使えない"));
    }
    let store = Store::open(r)?;
    let now = r.now()?;
    let mut all = Vec::new();
    for repo in p.repos(&store) {
        let (state, view) = match repo.load(&store, now).and_then(|s| Ok((s, repo.view()?))) {
            Ok((s, v)) => (s, v.unwrap_or(Value::Null)),
            // 名指しなら失敗。全部を見せるときは、読めない repo がほかを隠さない
            Err(e) if p.repo.is_some() => return Err(e),
            Err(e) => {
                all.push(json!({"repo": repo.key.slug(), "error": e.message()}));
                continue;
            }
        };
        let slug = repo.key.slug();
        let view_merge = |pr: u64| -> Option<&Value> {
            view["pending_merges"]
                .as_array()?
                .iter()
                .find(|v| v["pr"].as_u64() == Some(pr))
        };
        let view_release = |id: &str| -> Option<&Value> {
            view["pending_releases"]
                .as_array()?
                .iter()
                .find(|v| v["intent_id"].as_str() == Some(id))
        };
        let merges: Vec<Value> = state
            .pending_merges()
            .iter()
            .map(|m| {
                let vm = view_merge(m.pr);
                let bu = state.branch_update_for(m);
                let effective_head = bu.map_or(m.head.as_str(), |u| u.accepted_head.as_str());
                let url = vm
                    .and_then(|v| non_empty_str(&v["url"]))
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("https://{slug}/pull/{}", m.pr));
                let title = vm.and_then(|v| non_empty_str(&v["title"]));
                let checks = vm
                    .and_then(|v| v.get("checks"))
                    .filter(|c| c.is_object())
                    .cloned()
                    .unwrap_or(Value::Null);
                let st = vm
                    .and_then(|v| v["state"].as_str())
                    .unwrap_or("まだ見ていない");
                let mut item = json!({
                    "pr": m.pr,
                    "url": url,
                    "title": title,
                    "head": effective_head,
                    "approved_at": iso(m.approved_at),
                    "expires_at": iso(m.expires_at),
                    "intent_ids": m.intent_ids,
                    "callers": m.callers.iter().map(CallerInfo::label).collect::<Vec<_>>(),
                    "state": st,
                    "checks": checks,
                });
                if let Some(u) = bu {
                    item["approved_head"] = json!(u.approved_head);
                    item["update_branch_attempts"] = json!(u.attempts);
                }
                item
            })
            .collect();
        let releases: Vec<Value> = state
            .pending_releases()
            .iter()
            .map(|q| {
                let vr = view_release(&q.id);
                let st = vr
                    .and_then(|v| v["state"].as_str())
                    .unwrap_or("まだ見ていない");
                let require_prs = build_require_prs(&slug, &q.requires, vr);
                json!({
                    "intent_id": q.id,
                    "mode": q.mode.name(),
                    "requires": q.requires,
                    "require_prs": require_prs,
                    "approved_at": iso(q.approved_at),
                    "expires_at": iso(q.expires_at),
                    "caller": q.caller.label(),
                    "state": st,
                })
            })
            .collect();
        let lease = state.lease.as_ref().filter(|l| l.alive(now));
        let lease_activity = lease
            .filter(|l| lease_matches(l, &view["lease"]))
            .and_then(|_| view.get("lease_activity"))
            .filter(|a| a.is_object())
            .cloned()
            .unwrap_or(Value::Null);
        let release_activity = if lease.is_none()
            && state.has_pending()
            && view["lease"].is_null()
            && view["release_activity"].is_object()
        {
            view["release_activity"].clone()
        } else {
            Value::Null
        };
        let c = &state.circuit;
        let worker_daily = WorkerDailyView::resolve(c, None, Some(&view), now)
            .map(|w| w.to_json())
            .unwrap_or(Value::Null);
        all.push(json!({
            "repo": slug,
            "paused": c.paused,
            "pause_reason": c.pause_reason,
            "merge_breaker": c.merge_breaker.open.then(|| c.merge_breaker.error.clone()),
            "release_breaker": c.release_breaker.open.then(|| c.release_breaker.error.clone()),
            "worker_daily": worker_daily,
            "lease": lease.map(Lease::to_json),
            "lease_activity": lease_activity,
            "release_activity": release_activity,
            "pending_merges": merges,
            "pending_releases": releases,
            "waiting_reason": view["waiting_reason"],
            "next_eval_at": view["next_eval_at"],
            "viewed_at": view["updated_at"],
            "bad_lines": state.bad_lines,
        }));
    }
    let alive = store.worker_alive()?;
    if p.flag("--json") {
        let _ = writeln!(out, "{}", json!({"worker": alive, "repos": all}));
        return Ok(exit::OK);
    }
    if p.flag("--compact") {
        render_compact(out, alive, &all);
        return Ok(exit::OK);
    }
    let no_color = r.env("NO_COLOR").is_some_and(|v| !v.is_empty());
    let style = Style {
        color: is_tty && !no_color,
    };
    let explicit_repo = p.repo.is_some();
    let expand_idle = p.flag("--all") || explicit_repo;
    render_rich(out, alive, &all, now, expand_idle, explicit_repo, style);
    Ok(exit::OK)
}

fn build_require_prs(slug: &str, requires: &[u64], vr: Option<&Value>) -> Vec<Value> {
    let from_view = vr.and_then(|v| v["require_prs"].as_array());
    requires
        .iter()
        .map(|&n| {
            let found = from_view
                .and_then(|arr| arr.iter().find(|item| item["number"].as_u64() == Some(n)));
            let title = found.and_then(|item| non_empty_str(&item["title"]));
            let url = found
                .and_then(|item| non_empty_str(&item["url"]))
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("https://{slug}/pull/{n}"));
            json!({
                "number": n,
                "title": title,
                "url": url,
            })
        })
        .collect()
}

fn lease_matches(lease: &Lease, view_lease: &Value) -> bool {
    if !view_lease.is_object() {
        return false;
    }
    let owner_ok = view_lease["owner"].as_str() == Some(lease.owner.as_str());
    let purpose_ok = view_lease["purpose"].as_str() == Some(lease.purpose.name());
    let acq_ok = view_lease["acquired_at"]
        .as_str()
        .and_then(|s| parse_time(s).ok())
        .is_some_and(|t| t == lease.acquired_at);
    owner_ok && purpose_ok && acq_ok
}

/// 従来の簡潔なフラット出力 (`--compact`)。
fn render_compact(out: &mut dyn Write, alive: bool, all: &[Value]) {
    let _ = writeln!(
        out,
        "常駐: {}",
        if alive {
            "動いている"
        } else {
            "動いていない (submit・wait が起こす)"
        }
    );
    for v in all {
        show_compact_repo(out, v);
    }
    if all.is_empty() {
        let _ = writeln!(out, "待っている依頼は無い");
    }
}

fn show_compact_repo(out: &mut dyn Write, v: &Value) {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let time = |v: &Value| text(v).get(11..16).unwrap_or("--:--").to_owned();
    let list = |v: &Value| -> Vec<Value> { v.as_array().cloned().unwrap_or_default() };
    let _ = writeln!(out, "{}", text(&v["repo"]));
    if let Some(why) = v["error"].as_str() {
        let _ = writeln!(out, "  !! 読めない: {why}");
        return;
    }
    if v["paused"] == json!(true) {
        let _ = writeln!(out, "  止めてある (pause): {}", text(&v["pause_reason"]));
    }
    for (k, name) in [("merge_breaker", "merge"), ("release_breaker", "release")] {
        if !v[k].is_null() {
            let _ = writeln!(
                out,
                "  {name} の遮断器が開いている: {} (直したら pjp mq resume)",
                text(&v[k])
            );
        }
    }
    if let Some(wd) = WorkerDailyView::from_json(&v["worker_daily"]) {
        match wd.limit {
            Some(0) => {
                let _ = writeln!(
                    out,
                    "  release 専用ワーカー: 本日 {}/0 (daily_limit = 0 のため自動起動不可)",
                    wd.count
                );
            }
            Some(limit) if wd.count >= limit => {
                let _ = writeln!(
                    out,
                    "  release 専用ワーカー: 本日 {}/{limit} (上限到達・解除は pjp mq resume)",
                    wd.count
                );
            }
            Some(limit) => {
                let _ = writeln!(out, "  release 専用ワーカー: 本日 {}/{limit}", wd.count);
            }
            None if wd.count > 0 => {
                let _ = writeln!(out, "  release 専用ワーカー: 本日 {} 回起動", wd.count);
            }
            None => {}
        }
    }
    if !v["lease"].is_null() {
        let l = &v["lease"];
        let _ = writeln!(
            out,
            "  札: {} ({}・持ち主 {}・{} まで)",
            text(&l["purpose"]),
            text(&l["reason"]),
            text(&l["owner"]),
            time(&l["expires_at"])
        );
    }
    let merges = list(&v["pending_merges"]);
    for m in &merges {
        let who: Vec<String> = list(&m["callers"]).iter().map(&text).collect();
        let _ = writeln!(
            out,
            "  merge #{} (head {}): {} — {} に {} が承認",
            m["pr"],
            short(&text(&m["head"])),
            text(&m["state"]),
            time(&m["approved_at"]),
            who.join("・")
        );
    }
    let releases = list(&v["pending_releases"]);
    for q in &releases {
        let prs: Vec<u64> = list(&q["requires"])
            .iter()
            .filter_map(Value::as_u64)
            .collect();
        let mode = if q["mode"] == "now" {
            "単独"
        } else {
            "まとめる"
        };
        let _ = writeln!(
            out,
            "  release {} ({mode}): {} — {} に {} が承認",
            numbers(&prs),
            text(&q["state"]),
            time(&q["approved_at"]),
            text(&q["caller"])
        );
    }
    if merges.is_empty() && releases.is_empty() {
        let _ = writeln!(out, "  待っている依頼は無い");
    } else if let Some(why) = v["waiting_reason"].as_str() {
        let _ = writeln!(
            out,
            "  進めないわけ: {why} ({} に見た)",
            time(&v["viewed_at"])
        );
    }
    if v["bad_lines"].as_u64().is_some_and(|n| n > 0) {
        let _ = writeln!(
            out,
            "  !! 読めない行が {} 行ある (承認として扱わない)",
            v["bad_lines"]
        );
    }
}

/// TTY かつ `NO_COLOR` 未設定/空のときだけ ANSI カラーを付けるヘルパー。
#[derive(Debug, Clone, Copy)]
struct Style {
    color: bool,
}

impl Style {
    fn paint(self, code: &str, s: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_owned()
        }
    }

    fn bold(self, s: &str) -> String {
        self.paint("1", s)
    }

    fn dim(self, s: &str) -> String {
        self.paint("2", s)
    }

    fn green(self, s: &str) -> String {
        self.paint("32", s)
    }

    fn yellow(self, s: &str) -> String {
        self.paint("33", s)
    }

    fn red(self, s: &str) -> String {
        self.paint("31", s)
    }

    fn bold_cyan(self, s: &str) -> String {
        self.paint("1;36", s)
    }

    fn bold_red(self, s: &str) -> String {
        self.paint("1;31", s)
    }
}

fn worker_daily_reached(v: &Value) -> bool {
    WorkerDailyView::from_json(&v["worker_daily"])
        .is_some_and(|wd| wd.limit.is_some_and(|l| l > 0 && wd.count >= l))
}

fn is_active_repo(v: &Value) -> bool {
    v["error"].is_string()
        || v["paused"].as_bool() == Some(true)
        || !v["merge_breaker"].is_null()
        || !v["release_breaker"].is_null()
        || worker_daily_reached(v)
        || v["lease"].is_object()
        || v["release_activity"].is_object()
        || v["pending_merges"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
        || v["pending_releases"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
        || v["bad_lines"].as_u64().is_some_and(|n| n > 0)
}

fn short_repo_name(slug: &str) -> &str {
    slug.strip_prefix("github.com/").unwrap_or(slug)
}

/// 既定のリッチ表示。
fn render_rich(
    out: &mut dyn Write,
    alive: bool,
    all: &[Value],
    now: Timestamp,
    expand_idle: bool,
    explicit_repo: bool,
    st: Style,
) {
    let active: Vec<&Value> = all.iter().filter(|v| is_active_repo(v)).collect();
    let idle: Vec<&Value> = all.iter().filter(|v| !is_active_repo(v)).collect();

    let daemon = if alive {
        st.green("● 常駐: 稼働中")
    } else {
        st.dim("○ 常駐: 停止中 (submit・wait が起こす)")
    };
    if !all.is_empty() && !explicit_repo {
        let counts = st.dim(&format!("(active {} / idle {})", active.len(), idle.len()));
        let _ = writeln!(out, "{daemon}  {counts}");
    } else {
        let _ = writeln!(out, "{daemon}");
    }

    if all.is_empty() {
        let _ = writeln!(out, "待っている依頼は無い");
        return;
    }

    if !expand_idle && active.is_empty() {
        let names: Vec<&str> = idle
            .iter()
            .map(|v| short_repo_name(v["repo"].as_str().unwrap_or_default()))
            .collect();
        let _ = writeln!(
            out,
            "待っている依頼は無い ({} repos: {})  {}",
            idle.len(),
            names.join(" · "),
            st.dim("※ --all で一覧表示")
        );
        return;
    }

    let to_expand: Vec<&Value> = if expand_idle {
        all.iter().collect()
    } else {
        active
    };

    for v in &to_expand {
        let _ = writeln!(out);
        render_repo_frame(out, v, now, st);
    }

    if !expand_idle && !idle.is_empty() {
        let names: Vec<&str> = idle
            .iter()
            .map(|v| short_repo_name(v["repo"].as_str().unwrap_or_default()))
            .collect();
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "{}  {}",
            st.dim(&format!("idle ({}): {}", idle.len(), names.join(" · "))),
            st.dim("※ --all で詳細表示")
        );
    }
}

enum QueueItem<'a> {
    ActiveLease {
        lease: &'a Value,
        activity: Option<&'a Value>,
        covered_merge: Option<&'a Value>,
        covered_releases: Vec<&'a Value>,
    },
    ActiveRelease {
        activity: &'a Value,
        covered_releases: Vec<&'a Value>,
    },
    Merge(&'a Value),
    Release(&'a Value),
}

fn render_repo_frame(out: &mut dyn Write, v: &Value, now: Timestamp, st: Style) {
    let slug = v["repo"].as_str().unwrap_or_default();
    let repo_label = short_repo_name(slug);
    let has_error = v["error"].is_string();
    let paused = v["paused"].as_bool() == Some(true);
    let merge_breaker = non_empty_str(&v["merge_breaker"]);
    let release_breaker = non_empty_str(&v["release_breaker"]);
    let has_breaker = merge_breaker.is_some() || release_breaker.is_some();
    let lease = v.get("lease").filter(|l| l.is_object());
    let lease_activity = v.get("lease_activity").filter(|a| a.is_object());
    let release_activity = v.get("release_activity").filter(|a| a.is_object());
    let merges = v["pending_merges"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let releases = v["pending_releases"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let bad_lines = v["bad_lines"].as_u64().unwrap_or(0);
    let worker_daily = WorkerDailyView::from_json(&v["worker_daily"]);
    let daily_reached = worker_daily
        .as_ref()
        .is_some_and(|wd| wd.limit.is_some_and(|l| l > 0 && wd.count >= l));

    let badge = if has_error {
        st.bold_red("[読めない]")
    } else if paused {
        st.bold_red("[停止中 (pause)]")
    } else if has_breaker {
        st.bold_red("[遮断器オープン]")
    } else if let Some(l) = lease {
        let purpose = l["purpose"].as_str().unwrap_or("lease");
        st.bold_cyan(&format!("[実行中: {purpose}]"))
    } else if release_activity.is_some() {
        st.bold_cyan("[進行中: release]")
    } else if !merges.is_empty() || !releases.is_empty() {
        st.yellow("[待機中]")
    } else if daily_reached {
        st.yellow("[ワーカー上限]")
    } else if bad_lines > 0 {
        st.yellow("[警告あり]")
    } else {
        st.dim("[idle]")
    };

    let bar = st.dim("│");
    let _ = writeln!(out, "{} {}  {badge}", st.dim("┌─"), st.bold(repo_label));

    if let Some(why) = v["error"].as_str() {
        let _ = writeln!(out, "{bar} {}", st.bold_red(&format!("✖ 読めない: {why}")));
        let _ = writeln!(out, "{}", st.dim("└─"));
        return;
    }

    // 異常・停止バナー
    let mut has_banner = false;
    if paused {
        has_banner = true;
        let reason = non_empty_str(&v["pause_reason"])
            .map(|r| format!(": {r}"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "{bar} {}",
            st.bold_red(&format!("⏸ 停止中 (pause){reason}"))
        );
        let _ = writeln!(out, "{bar}   解除: pjp mq resume {repo_label}");
    }
    for (name, err) in [("merge", merge_breaker), ("release", release_breaker)] {
        if let Some(err) = err {
            has_banner = true;
            let _ = writeln!(
                out,
                "{bar} {}",
                st.bold_red(&format!("⚠ {name} の遮断器が開いている: {err}"))
            );
            let _ = writeln!(out, "{bar}   解除: pjp mq resume {repo_label}");
        }
    }
    if let Some(wd) = &worker_daily {
        match wd.limit {
            Some(l) if l > 0 && wd.count >= l => {
                has_banner = true;
                let _ = writeln!(
                    out,
                    "{bar} {}",
                    st.yellow(&format!(
                        "⚠ release 専用ワーカー日次上限に到達 ({}/{l}・本日)",
                        wd.count
                    ))
                );
                let _ = writeln!(out, "{bar}   解除: pjp mq resume {repo_label}");
            }
            Some(0) => {
                let _ = writeln!(
                    out,
                    "{bar} {}",
                    st.dim(&format!(
                        "release 専用ワーカー: 本日 {}/0 (daily_limit = 0 のため自動起動不可)",
                        wd.count
                    ))
                );
            }
            Some(l) => {
                let _ = writeln!(
                    out,
                    "{bar} {}",
                    st.dim(&format!("release 専用ワーカー: 本日 {}/{l}", wd.count))
                );
            }
            None if wd.count > 0 => {
                let _ = writeln!(
                    out,
                    "{bar} {}",
                    st.dim(&format!("release 専用ワーカー: 本日 {} 回起動", wd.count))
                );
            }
            None => {}
        }
    }
    if bad_lines > 0 {
        has_banner = true;
        let _ = writeln!(
            out,
            "{bar} {}",
            st.yellow(&format!(
                "⚠ 読めない行が {bad_lines} 行ある (承認として扱わない)"
            ))
        );
    }

    let queue = build_queue(lease, lease_activity, release_activity, merges, releases);
    if queue.is_empty() {
        if !has_banner {
            let _ = writeln!(out, "{bar} {}", st.dim("待っている依頼は無い"));
        }
        render_footer(out, v, st);
        return;
    }

    if has_banner {
        let _ = writeln!(out, "{bar}");
    }
    let _ = writeln!(out, "{bar} {}", st.bold("[キュー (実行順)]"));

    // 番号参照マップを構築する
    let active_pos = matches!(
        queue.first(),
        Some(QueueItem::ActiveLease { .. } | QueueItem::ActiveRelease { .. })
    )
    .then_some(1usize);
    let mut pr_to_pos: BTreeMap<u64, usize> = BTreeMap::new();
    let mut now_release_positions: Vec<usize> = Vec::new();
    for (idx, item) in queue.iter().enumerate() {
        let pos = idx + 1;
        match item {
            QueueItem::ActiveLease {
                covered_merge: Some(m),
                ..
            } => {
                if let Some(pr) = m["pr"].as_u64() {
                    pr_to_pos.insert(pr, pos);
                }
            }
            QueueItem::Merge(m) => {
                if let Some(pr) = m["pr"].as_u64() {
                    pr_to_pos.insert(pr, pos);
                }
            }
            QueueItem::Release(q) if q["mode"].as_str() == Some("now") => {
                now_release_positions.push(pos);
            }
            _ => {}
        }
    }

    for (idx, item) in queue.iter().enumerate() {
        let pos = idx + 1;
        if idx > 0 {
            let _ = writeln!(out, "{bar}   {}", st.dim("↓"));
        }
        match item {
            QueueItem::ActiveLease {
                lease,
                activity,
                covered_merge,
                covered_releases,
            } => {
                render_active_lease(
                    out,
                    pos,
                    lease,
                    *activity,
                    *covered_merge,
                    covered_releases,
                    now,
                    st,
                );
            }
            QueueItem::ActiveRelease {
                activity,
                covered_releases,
            } => {
                render_active_release(out, pos, activity, covered_releases, st);
            }
            QueueItem::Merge(m) => {
                let wait_tag =
                    merge_wait_tag(m, pos, active_pos, &pr_to_pos, &now_release_positions);
                render_merge_item(out, pos, m, wait_tag.as_deref(), st);
            }
            QueueItem::Release(q) => {
                let wait_tag =
                    release_wait_tag(q, pos, active_pos, &pr_to_pos, &now_release_positions);
                render_release_item(out, pos, q, wait_tag.as_deref(), st);
            }
        }
    }

    if let Some(why) = non_empty_str(&v["waiting_reason"]) {
        let _ = writeln!(out, "{bar}");
        let viewed = non_empty_str(&v["viewed_at"])
            .and_then(|s| s.get(11..16))
            .map(|t| format!(" ({t} に見た)"))
            .unwrap_or_default();
        let _ = writeln!(out, "{bar} 進めないわけ: {why}{viewed}");
    }
    render_footer(out, v, st);
}

fn render_footer(out: &mut dyn Write, v: &Value, st: Style) {
    let has_wait = non_empty_str(&v["waiting_reason"]).is_some();
    if !has_wait && let Some(t) = non_empty_str(&v["viewed_at"]).and_then(|s| s.get(11..16)) {
        let _ = writeln!(out, "{}", st.dim(&format!("└─ {t} に確認")));
    } else {
        let _ = writeln!(out, "{}", st.dim("└─"));
    }
}

/// `decide.rs` の優先順に沿って縦番号キューを組み立てる。
///
/// 1. 実行中の占有札または進行中の自動 release (該当依頼は重複させない)
/// 2. 既に merge 済みの単独 (`now`) release
/// 3. 未 merge PR に依存する単独 (`now`) release と、その前提 merge 群
/// 4. 残りの merge 待ち (承認順)
/// 5. 残りのまとめ (`train`) release 待ち
fn build_queue<'a>(
    lease: Option<&'a Value>,
    lease_activity: Option<&'a Value>,
    release_activity: Option<&'a Value>,
    merges: &'a [Value],
    releases: &'a [Value],
) -> Vec<QueueItem<'a>> {
    let mut queue: Vec<QueueItem<'a>> = Vec::new();
    let mut used_merge_prs: BTreeSet<u64> = BTreeSet::new();
    let mut used_release_ids: BTreeSet<String> = BTreeSet::new();

    if let Some(l) = lease {
        let lease_ids: BTreeSet<&str> = l["intent_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let purpose = l["purpose"].as_str().unwrap_or_default();
        let mut covered_merge = None;
        let mut covered_releases = Vec::new();
        if purpose == "merge" && !lease_ids.is_empty() {
            for m in merges {
                let hits = m["intent_ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .any(|id| lease_ids.contains(id));
                if hits && covered_merge.is_none() {
                    covered_merge = Some(m);
                    if let Some(pr) = m["pr"].as_u64() {
                        used_merge_prs.insert(pr);
                    }
                }
            }
        } else if purpose == "release" && !lease_ids.is_empty() {
            for q in releases {
                if let Some(id) = q["intent_id"].as_str()
                    && lease_ids.contains(id)
                {
                    covered_releases.push(q);
                    used_release_ids.insert(id.to_owned());
                }
            }
        }
        queue.push(QueueItem::ActiveLease {
            lease: l,
            activity: lease_activity,
            covered_merge,
            covered_releases,
        });
    } else if let Some(ra) = release_activity {
        let pending_merge_prs: BTreeSet<u64> =
            merges.iter().filter_map(|m| m["pr"].as_u64()).collect();
        let mut covered_releases = Vec::new();
        for q in releases {
            let reqs: Vec<u64> = q["requires"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .collect();
            let all_merged_locally = !reqs.iter().any(|n| pending_merge_prs.contains(n));
            if all_merged_locally {
                covered_releases.push(q);
                if let Some(id) = q["intent_id"].as_str() {
                    used_release_ids.insert(id.to_owned());
                }
            }
        }
        queue.push(QueueItem::ActiveRelease {
            activity: ra,
            covered_releases,
        });
    }

    let rem_merges: Vec<&Value> = merges
        .iter()
        .filter(|m| {
            m["pr"]
                .as_u64()
                .is_none_or(|pr| !used_merge_prs.contains(&pr))
        })
        .collect();
    let rem_merge_prs: BTreeSet<u64> = rem_merges.iter().filter_map(|m| m["pr"].as_u64()).collect();
    let rem_releases: Vec<&Value> = releases
        .iter()
        .filter(|q| {
            q["intent_id"]
                .as_str()
                .is_none_or(|id| !used_release_ids.contains(id))
        })
        .collect();

    let (now_releases, train_releases): (Vec<&Value>, Vec<&Value>) = rem_releases
        .into_iter()
        .partition(|q| q["mode"].as_str() == Some("now"));

    // 2. 既に merge 済みの単独 (now) release
    let mut pending_now: Vec<&Value> = Vec::new();
    for q in now_releases {
        let waits_on_merge = q["requires"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .any(|n| rem_merge_prs.contains(&n) || used_merge_prs.contains(&n));
        if !waits_on_merge {
            queue.push(QueueItem::Release(q));
        } else {
            pending_now.push(q);
        }
    }

    // 3. 未 merge PR に依存する単独 (now) release: 前提の merge 群を先に出し、続けて単独 release
    let mut emitted_merges: BTreeSet<u64> = BTreeSet::new();
    for q in pending_now {
        let reqs: BTreeSet<u64> = q["requires"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect();
        for m in &rem_merges {
            if let Some(pr) = m["pr"].as_u64()
                && reqs.contains(&pr)
                && emitted_merges.insert(pr)
            {
                queue.push(QueueItem::Merge(m));
            }
        }
        queue.push(QueueItem::Release(q));
    }

    // 4. 残りの merge 待ち (承認順)
    for m in &rem_merges {
        if m["pr"].as_u64().is_none_or(|pr| emitted_merges.insert(pr)) {
            queue.push(QueueItem::Merge(m));
        }
    }

    // 5. 残りのまとめ (train) release 待ち
    for q in train_releases {
        queue.push(QueueItem::Release(q));
    }

    queue
}

#[expect(clippy::too_many_arguments, reason = "表示要素の受け渡し用")]
fn render_active_lease(
    out: &mut dyn Write,
    pos: usize,
    lease: &Value,
    activity: Option<&Value>,
    covered_merge: Option<&Value>,
    covered_releases: &[&Value],
    now: Timestamp,
    st: Style,
) {
    let bar = st.dim("│");
    let purpose = lease["purpose"].as_str().unwrap_or("lease");
    let owner = lease["owner"].as_str().unwrap_or("-");
    let kind_tag =
        if lease.get("worker").is_some_and(Value::is_object) || owner.starts_with("mq-worker:") {
            " [mq-worker]"
        } else if lease.get("dispatch").is_some_and(Value::is_object) {
            " [workflow-dispatch]"
        } else {
            ""
        };
    let head_line = format!("{pos}. ▶ 実行中  {purpose}{kind_tag}  ({owner})");
    let _ = writeln!(out, "{bar} {}", st.bold_cyan(&head_line));

    // 残り時間プログレスバー
    if let Some(gauge) = format_lease_bar(lease, now) {
        let _ = writeln!(out, "{bar}    札の残り: {gauge}");
    }

    // 作業詳細 (lease_activity 優先、無ければフォールバック)
    if let Some(act) = activity {
        render_activity_details(out, act, st);
    } else {
        if let Some(reason) = non_empty_str(&lease["reason"]) {
            let _ = writeln!(out, "{bar}    理由: {reason}");
        }
        if let Some(m) = covered_merge {
            render_fallback_merge_detail(out, m, st);
        } else if !covered_releases.is_empty() {
            render_fallback_releases_detail(out, covered_releases, st);
        }
    }
}

fn render_active_release(
    out: &mut dyn Write,
    pos: usize,
    activity: &Value,
    covered_releases: &[&Value],
    st: Style,
) {
    let bar = st.dim("│");
    let head_line = format!("{pos}. ▶ 進行中  release  (自動処理)");
    let _ = writeln!(out, "{bar} {}", st.bold_cyan(&head_line));
    render_activity_details(out, activity, st);
    if !covered_releases.is_empty() && activity["require_prs"].as_array().is_none_or(Vec::is_empty)
    {
        render_fallback_releases_detail(out, covered_releases, st);
    }
}

fn render_activity_details(out: &mut dyn Write, act: &Value, st: Style) {
    let bar = st.dim("│");
    let kind = act["kind"].as_str().unwrap_or_default();
    let summary = non_empty_str(&act["summary"]);
    let pr_num = act["pr"].as_u64();
    let title = non_empty_str(&act["title"]);
    let url = non_empty_str(&act["url"]);
    let is_draft = act["is_draft"].as_bool() == Some(true);
    let conflicting = act["conflicting"].as_bool() == Some(true);
    let checks = act.get("checks").filter(|c| c.is_object());
    let workflow = non_empty_str(&act["workflow"]);
    let wf_status = non_empty_str(&act["workflow_status"]);
    let tag = non_empty_str(&act["tag"]);
    let req_prs = act["require_prs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    match kind {
        "bump_pr" | "bot_release_pr" | "merged_bump_pr" | "merge_pr" => {
            let label = match kind {
                "bump_pr" => "版上げ PR",
                "bot_release_pr" => "bot release PR",
                "merged_bump_pr" => "版上げ PR (merge 済み)",
                _ => "対象 PR",
            };
            let mut flags = String::new();
            if is_draft {
                flags.push_str(" [draft]");
            }
            if conflicting {
                flags.push_str(" [競合]");
            }
            if let Some(n) = pr_num {
                let title_part = title.map(|t| format!(" 「{t}」")).unwrap_or_default();
                let _ = writeln!(out, "{bar}    作業: {label} #{n}{title_part}{flags}");
            } else if let Some(s) = summary {
                let _ = writeln!(out, "{bar}    作業: {s}");
            }
            if let Some(u) = url {
                // 生 URL を単独行で出力 (括弧・罫線をくっつけない)
                let _ = writeln!(out, "{bar}      {u}");
            }
            if let Some(c) = checks {
                let ci_label = if kind == "merged_bump_pr" {
                    "main CI"
                } else {
                    "CI"
                };
                if let Some(ci) = format_checks(c, st) {
                    let _ = writeln!(out, "{bar}      {ci_label}: {ci}");
                }
            } else if let Some(s) = summary {
                let _ = writeln!(out, "{bar}      状態: {s}");
            }
        }
        "workflow" => {
            let wf_name = workflow.unwrap_or("release");
            let tag_part = tag.map(|t| format!(" ({t})")).unwrap_or_default();
            let status_badge = match wf_status {
                Some("pass") => st.green("✅ 完了"),
                Some("fail") => st.red("❌ 失敗"),
                _ => st.yellow("⏳ 実行中"),
            };
            let _ = writeln!(
                out,
                "{bar}    作業: workflow {wf_name}{tag_part}  {status_badge}"
            );
            if let Some(u) = url {
                let _ = writeln!(out, "{bar}      {u}");
            }
            render_pr_links(out, "対象 PR", req_prs, st);
        }
        _ => {
            if let Some(s) = summary {
                let _ = writeln!(out, "{bar}    作業: {s}");
            }
            if let Some(u) = url {
                let _ = writeln!(out, "{bar}      {u}");
            }
            render_pr_links(out, "対象 PR", req_prs, st);
        }
    }
}

fn render_fallback_merge_detail(out: &mut dyn Write, m: &Value, st: Style) {
    let bar = st.dim("│");
    let pr = m["pr"].as_u64().unwrap_or(0);
    let title_part = non_empty_str(&m["title"])
        .map(|t| format!(" 「{t}」"))
        .unwrap_or_default();
    let _ = writeln!(out, "{bar}    対象: PR #{pr}{title_part}");
    if let Some(u) = non_empty_str(&m["url"]) {
        let _ = writeln!(out, "{bar}      {u}");
    }
    if let Some(ci) = m
        .get("checks")
        .filter(|c| c.is_object())
        .and_then(|c| format_checks(c, st))
    {
        let _ = writeln!(out, "{bar}      CI: {ci}");
    } else if let Some(state) = non_empty_str(&m["state"]) {
        let _ = writeln!(out, "{bar}      状態: {state}");
    }
}

fn render_fallback_releases_detail(out: &mut dyn Write, releases: &[&Value], st: Style) {
    let mut seen = BTreeSet::new();
    let mut links = Vec::new();
    for q in releases {
        for item in q["require_prs"].as_array().into_iter().flatten() {
            if let Some(n) = item["number"].as_u64()
                && seen.insert(n)
            {
                links.push(item.clone());
            }
        }
    }
    render_pr_links(out, "対象 PR", &links, st);
}

fn render_pr_links(out: &mut dyn Write, heading: &str, links: &[Value], st: Style) {
    if links.is_empty() {
        return;
    }
    let bar = st.dim("│");
    if links.len() == 1 {
        let item = &links[0];
        let n = item["number"].as_u64().unwrap_or(0);
        let title_part = non_empty_str(&item["title"])
            .map(|t| format!(" 「{t}」"))
            .unwrap_or_default();
        let _ = writeln!(out, "{bar}    {heading}: #{n}{title_part}");
        if let Some(u) = non_empty_str(&item["url"]) {
            let _ = writeln!(out, "{bar}      {u}");
        }
        return;
    }
    let _ = writeln!(out, "{bar}    {heading}:");
    for item in links {
        let n = item["number"].as_u64().unwrap_or(0);
        let title_part = non_empty_str(&item["title"])
            .map(|t| format!(" 「{t}」"))
            .unwrap_or_default();
        let _ = writeln!(out, "{bar}      #{n}{title_part}");
        if let Some(u) = non_empty_str(&item["url"]) {
            let _ = writeln!(out, "{bar}        {u}");
        }
    }
}

fn render_merge_item(
    out: &mut dyn Write,
    pos: usize,
    m: &Value,
    wait_tag: Option<&str>,
    st: Style,
) {
    let bar = st.dim("│");
    let pr = m["pr"].as_u64().unwrap_or(0);
    let title_part = non_empty_str(&m["title"])
        .map(|t| format!(" 「{t}」"))
        .unwrap_or_default();
    let state = m["state"].as_str().unwrap_or_default();
    let checks = m.get("checks").filter(|c| c.is_object());
    let icon = merge_icon(state, checks, wait_tag.is_some());
    let wait_part = wait_tag
        .map(|w| format!("  {}", st.dim(w)))
        .unwrap_or_default();
    let _ = writeln!(
        out,
        "{bar} {pos}. {icon} merge #{pr}{title_part}{wait_part}"
    );
    if let Some(u) = non_empty_str(&m["url"]) {
        let _ = writeln!(out, "{bar}      {u}");
    }
    let ci_part = checks.and_then(|c| format_checks(c, st));
    match (ci_part, non_empty_str(&m["state"])) {
        (Some(ci), Some(s)) => {
            let _ = writeln!(out, "{bar}      CI: {ci}  ・  状態: {s}");
        }
        (Some(ci), None) => {
            let _ = writeln!(out, "{bar}      CI: {ci}");
        }
        (None, Some(s)) => {
            let _ = writeln!(out, "{bar}      状態: {s}");
        }
        (None, None) => {}
    }
    let head = short(m["head"].as_str().unwrap_or_default());
    let update_part = match (
        m["approved_head"].as_str(),
        m["update_branch_attempts"].as_u64(),
    ) {
        (Some(orig), Some(n)) if n > 0 => {
            if short(orig) != head {
                format!(" (元 {}・base 更新 {n} 回)", short(orig))
            } else {
                format!(" (base 更新 {n} 回)")
            }
        }
        _ => String::new(),
    };
    let approved = hhmm(&m["approved_at"]);
    let callers: Vec<&str> = m["callers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let meta = format!(
        "head {head}{update_part}  ・  承認: {approved} {}",
        callers.join("・")
    );
    let _ = writeln!(out, "{bar}      {}", st.dim(&meta));
}

fn render_release_item(
    out: &mut dyn Write,
    pos: usize,
    q: &Value,
    wait_tag: Option<&str>,
    st: Style,
) {
    let bar = st.dim("│");
    let prs: Vec<u64> = q["requires"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    let mode = if q["mode"].as_str() == Some("now") {
        "単独"
    } else {
        "まとめる"
    };
    let icon = if wait_tag.is_some() { "⏸" } else { "⏳" };
    let wait_part = wait_tag
        .map(|w| format!("  {}", st.dim(w)))
        .unwrap_or_default();
    let _ = writeln!(
        out,
        "{bar} {pos}. {icon} release {}  [{mode}]{wait_part}",
        numbers(&prs)
    );
    let links = q["require_prs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    render_pr_links(out, "対象 PR", links, st);
    let state = q["state"].as_str().unwrap_or_default();
    let approved = hhmm(&q["approved_at"]);
    let caller = q["caller"].as_str().unwrap_or_default();
    let meta = format!("状態: {state}  ・  承認: {approved} {caller}");
    let _ = writeln!(out, "{bar}      {}", st.dim(&meta));
}

fn merge_icon(state: &str, checks: Option<&Value>, blocked_by_prev: bool) -> &'static str {
    let has_fail = checks.is_some_and(|c| c["fail"].as_u64().unwrap_or(0) > 0)
        || state.contains("落ちた")
        || state.contains("競合")
        || state.contains("追いついていない")
        || state.contains("替わった");
    if has_fail {
        return "❌";
    }
    let has_pending = checks.is_some_and(|c| c["pending"].as_u64().unwrap_or(0) > 0)
        || state.contains("check を待つ")
        || state.contains("取り込み")
        || state.contains("CI 登録を待つ")
        || state.contains("更新する")
        || state.contains("計算");
    if has_pending {
        return "⏳";
    }
    if blocked_by_prev
        || state.contains("draft")
        || state.contains("レビュー")
        || state.contains("保護")
        || state.contains("止めてある")
    {
        return "⏸";
    }
    if state == "進められる" || checks.is_some_and(|c| c["pass"].as_u64().unwrap_or(0) > 0) {
        return "✅";
    }
    "○"
}

fn merge_wait_tag(
    m: &Value,
    pos: usize,
    active_pos: Option<usize>,
    pr_to_pos: &BTreeMap<u64, usize>,
    now_release_positions: &[usize],
) -> Option<String> {
    let state = m["state"].as_str().unwrap_or_default();
    if state.contains("単独の release")
        && let Some(&k) = now_release_positions.iter().find(|&&p| p < pos)
    {
        return Some(format!("← {k} の完了待ち"));
    }
    if let Some(rest) = state.strip_prefix('#')
        && state.contains("の上に積んである")
        && let Some(num_str) = rest.split_whitespace().next()
        && let Ok(base_pr) = num_str.parse::<u64>()
        && let Some(&k) = pr_to_pos.get(&base_pr)
        && k < pos
    {
        return Some(format!("← {k} の merge 待ち"));
    }
    if let Some(a) = active_pos
        && a < pos
    {
        return Some(format!("← {a} の完了待ち"));
    }
    None
}

fn release_wait_tag(
    q: &Value,
    pos: usize,
    active_pos: Option<usize>,
    pr_to_pos: &BTreeMap<u64, usize>,
    now_release_positions: &[usize],
) -> Option<String> {
    let mut deps: Vec<usize> = q["requires"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .filter_map(|pr| pr_to_pos.get(&pr).copied())
        .filter(|&k| k < pos)
        .collect();
    deps.sort_unstable();
    deps.dedup();
    if !deps.is_empty() {
        let nums: Vec<String> = deps.iter().map(ToString::to_string).collect();
        return Some(format!("← {} の merge 待ち", nums.join("・")));
    }
    if let Some(a) = active_pos
        && a < pos
    {
        return Some(format!("← {a} の完了待ち"));
    }
    if let Some(&k) = now_release_positions.iter().find(|&&p| p < pos) {
        return Some(format!("← {k} の完了待ち"));
    }
    None
}

fn format_lease_bar(lease: &Value, now: Timestamp) -> Option<String> {
    let expires_str = lease["expires_at"].as_str()?;
    let expires = parse_time(expires_str).ok()?;
    let until_hm = expires_str.get(11..16).unwrap_or("--:--");
    let remaining = (expires.secs - now.secs).max(0);
    let dur = format_duration(remaining);
    let acquired = lease["acquired_at"]
        .as_str()
        .and_then(|s| parse_time(s).ok());
    if let Some(acq) = acquired {
        let total = (expires.secs - acq.secs).max(1);
        let filled = if remaining == 0 {
            0
        } else {
            let scaled = (remaining.saturating_mul(BAR_WIDTH as i64) + total / 2) / total;
            usize::try_from(scaled.clamp(1, BAR_WIDTH as i64)).unwrap_or(1)
        };
        let bar = format!("{}{}", "█".repeat(filled), "░".repeat(BAR_WIDTH - filled));
        Some(format!("[{bar}] 残り {dur} ({until_hm} まで)"))
    } else {
        Some(format!("残り {dur} ({until_hm} まで)"))
    }
}

fn format_duration(secs: i64) -> String {
    let s = secs.max(0);
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else {
        let h = s / 3600;
        let m = (s % 3600) / 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h{m:02}m")
        }
    }
}

fn format_checks(c: &Value, st: Style) -> Option<String> {
    let pass = c["pass"].as_u64().unwrap_or(0);
    let pending = c["pending"].as_u64().unwrap_or(0);
    let fail = c["fail"].as_u64().unwrap_or(0);
    if pass == 0 && pending == 0 && fail == 0 {
        return None;
    }
    let pending_names = str_slice(&c["pending_names"]);
    let failed_names = str_slice(&c["failed_names"]);
    if fail > 0 {
        let detail = format_name_list(&failed_names, fail);
        let counts = if pending > 0 {
            format!("pass {pass} / pending {pending} / fail {fail}{detail}")
        } else {
            format!("pass {pass} / fail {fail}{detail}")
        };
        return Some(st.red(&format!("❌ CI 失敗 ({counts})")));
    }
    if pending > 0 {
        let detail = format_name_list(&pending_names, pending);
        return Some(st.yellow(&format!(
            "⏳ 実行中 (pass {pass} / pending {pending}{detail})"
        )));
    }
    Some(st.green(&format!("✅ 全通過 (pass {pass})")))
}

fn format_name_list(names: &[&str], total: u64) -> String {
    if names.is_empty() {
        return String::new();
    }
    let shown: Vec<&str> = names
        .iter()
        .copied()
        .take(DISPLAY_CHECK_NAMES_MAX)
        .collect();
    let shown_len = shown.len() as u64;
    let rest = total.saturating_sub(shown_len);
    if rest > 0 {
        format!(": {} ほか {rest} 件", shown.join(", "))
    } else {
        format!(": {}", shown.join(", "))
    }
}

fn str_slice(v: &Value) -> Vec<&str> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty())
        .collect()
}

fn non_empty_str(v: &Value) -> Option<&str> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn hhmm(v: &Value) -> &str {
    v.as_str().and_then(|s| s.get(11..16)).unwrap_or("--:--")
}
