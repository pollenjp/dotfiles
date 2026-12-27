//! Orca のハブの panel の、進み具合の木の材料 ([`crate::push::tree::Material`]): この会話 (ハブ) の Orca の worktree・子の Orca の
//! worktree (`pjp child new` の控えの子と、この worktree を親に持つ worktree)・worktree に結んだ PR (`orca reference list` の type `pr`)。
//!
//! 引くだけで、出さない (足し方は [`crate::push::tree`]。正本に work の節が無ければ、ここで引いた木がそのまま出る)。orca を何度か打ち、
//! 結んだ PR ごとに `orca reference list` を打つ (PR の状態は引かない)。

use pjp_core::Result;
use serde_json::{Map, Value, json};

use super::{Orca, terminal_handle, text};
use crate::hc::Runner;
use crate::push::mq::MqContext;
use crate::push::tree::{Child, Material, PrRef, split_ticket};

#[cfg(test)]
mod tests;

/// 木の材料: 根にこの会話 (ハブ) の行、子の Orca の worktree の行 (動いている子が先) と、子とハブの worktree に結んだ PR。
pub fn material(r: &dyn Runner, orca: &Orca<'_>) -> Result<Material> {
    gather(r, orca).map(|(mat, _)| mat)
}

/// 木の材料と、`pjp mq` の自動注入 (`mq-auto`) に使うこの会話の端末 handle・チケット文脈をまとめて引く。
pub fn gather(r: &dyn Runner, orca: &Orca<'_>) -> Result<(Material, MqContext)> {
    let cur = orca.current()?;
    let cur_id = text(&cur, "id").unwrap_or_default().to_owned();
    let local = worktrees(orca, None)?;
    let mut remote: Vec<(String, Vec<Value>)> = Vec::new();
    let ledger = super::child::ledger_of(r, &cur)?;
    let mut mq = MqContext::default();
    if let Some(handle) = terminal_handle(r) {
        mq.add_terminal(&handle);
    }
    let mut live = Vec::new();
    let mut done = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for row in ledger.rows()? {
        if row.cleaned() || row.worktree.is_empty() {
            continue;
        }
        seen.push(row.worktree.clone());
        let list: &[Value] = match row.machine() {
            None => &local,
            Some(env) => {
                if !remote.iter().any(|(e, _)| e == env) {
                    let got = worktrees(orca, Some(env)).unwrap_or_default();
                    remote.push((env.to_owned(), got));
                }
                remote
                    .iter()
                    .find(|(e, _)| e == env)
                    .map_or(&[][..], |(_, l)| l.as_slice())
            }
        };
        let w = list
            .iter()
            .find(|w| w["id"].as_str() == Some(row.worktree.as_str()));
        let (c, is_done) = child(
            orca,
            &row.letter,
            &row.worktree,
            w,
            row.machine(),
            &row.name,
        );
        if !is_done {
            if !row.terminal.is_empty() {
                mq.add_terminal(&row.terminal);
            }
            if let Some(t) = &c.ticket {
                mq.add_ticket(t);
            }
            live.push(c);
        } else {
            if let Some(t) = &c.ticket {
                mq.add_ticket(t);
            }
            done.push(c);
        }
    }
    // 控えに無い子 (Orca の画面で足した子の worktree)
    for w in local.iter().filter(|w| {
        w["parentWorktreeId"].as_str() == Some(cur_id.as_str())
            && w["id"]
                .as_str()
                .is_some_and(|id| !seen.iter().any(|s| s == id))
    }) {
        let id = text(w, "id").unwrap_or_default();
        let (c, is_done) = child(orca, "", id, Some(w), None, "");
        if let Some(t) = &c.ticket {
            mq.add_ticket(t);
        }
        if is_done {
            done.push(c);
        } else {
            live.push(c);
        }
    }
    let mut children = live;
    children.extend(done);
    let mut hub = Map::new();
    let name = text(&cur, "displayName").unwrap_or("この会話");
    let (id, title) = split_ticket(name);
    if let Some(id) = id {
        mq.add_ticket(id);
        hub.insert("id".to_owned(), json!(id));
    }
    hub.insert("title".to_owned(), json!(title));
    hub.insert("who".to_owned(), json!("ハブ"));
    Ok((
        Material {
            hub,
            children,
            hub_prs: pr_refs(orca, &cur_id, None),
        },
        mq,
    ))
}

fn worktrees(orca: &Orca<'_>, env: Option<&str>) -> Result<Vec<Value>> {
    let mut args = vec!["worktree", "list"];
    if let Some(e) = env {
        args.extend(["--environment", e]);
    }
    Ok(orca.json(&args)?["worktrees"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

/// 子 1 つと、済んだか。`w` は Orca の worktree (閉じた子は None)。`worktree` は控えの worktree の id (`seen` の鍵に使う)。
fn child(
    orca: &Orca<'_>,
    letter: &str,
    worktree: &str,
    w: Option<&Value>,
    env: Option<&str>,
    label: &str,
) -> (Child, bool) {
    let mut m = Map::new();
    let name = w.and_then(|w| text(w, "displayName")).unwrap_or(label);
    let (ticket, title) = split_ticket(name);
    match (ticket, letter) {
        (Some(t), _) => {
            m.insert("id".to_owned(), json!(t));
        }
        (None, l) if !l.is_empty() => {
            m.insert("id".to_owned(), json!(l));
        }
        _ => {}
    }
    m.insert(
        "title".to_owned(),
        json!(if title.is_empty() {
            "(名前なし)"
        } else {
            title
        }),
    );
    let place = w
        .and_then(|w| text(w, "path"))
        .and_then(|p| p.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next())
        .unwrap_or("-");
    let mut who = if letter.is_empty() {
        format!("子 · {place}")
    } else {
        format!("子 {letter} · {place}")
    };
    if let Some(e) = env {
        who.push_str(&format!(" @{e}"));
    }
    m.insert("who".to_owned(), json!(who));
    let done = match w {
        None => {
            m.insert("note".to_owned(), json!("Orca の worktree を閉じた"));
            true
        }
        Some(w) => {
            if let Some(c) = text(w, "comment") {
                m.insert("note".to_owned(), json!(c));
            }
            text(w, "workspaceStatus") == Some("completed")
        }
    };
    if done {
        m.insert("status".to_owned(), json!("Done"));
    } else if ticket.is_some() {
        m.insert("status".to_owned(), json!("In Progress"));
    }
    let prs = w
        .and_then(|w| text(w, "id"))
        .map(|id| pr_refs(orca, id, env))
        .unwrap_or_default();
    let seen_key = if letter.is_empty() {
        format!("wt:{worktree}")
    } else {
        format!("child:{letter}")
    };
    // 英字もチケットも無い子は、who の字 (`子 · <フォルダ名>`) で木にあるかを見分ける
    let mark = (letter.is_empty() && ticket.is_none()).then(|| who.clone());
    (
        Child {
            letter: letter.to_owned(),
            ticket: ticket.map(str::to_owned),
            seen_key,
            row: m,
            prs,
            mark,
        },
        done,
    )
}

/// worktree に結んだ PR (`orca reference list` の type `pr`)。
fn pr_refs(orca: &Orca<'_>, worktree: &str, env: Option<&str>) -> Vec<PrRef> {
    let selector = format!("id:{worktree}");
    let mut args = vec!["reference", "list", "--worktree", selector.as_str()];
    if let Some(e) = env {
        args.extend(["--environment", e]);
    }
    let Ok(list) = orca.json(&args) else {
        return Vec::new();
    };
    list["references"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["type"].as_str() == Some("pr"))
        .filter_map(|x| x["url"].as_str())
        .map(PrRef::from_url)
        .collect()
}
