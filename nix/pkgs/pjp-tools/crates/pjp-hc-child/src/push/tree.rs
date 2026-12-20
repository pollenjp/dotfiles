//! 進み具合の木 (type `work`) に、道具が機械で引ける子と PR のうち木に無い行を足す (出す中身にだけ。正本は書き換えない)。
//!
//! - 材料 ([`Material`]) は渡されたものを使う (ここでは外を引かない。PR の状態の gh は、足す PR の行を作る `pr_row` だけが引く)
//! - 「木にある」の見分けは木の漏れの hook と同じ ([`Tree`]。行を持つ節 `work`・`prs`・`tickets`・`flow` の行の id と字)
//! - 正本の木に出たことのある子と PR の鍵は `seen` に残し、木に無くても足さない (ユーザーが × で木を外した後に、ハブは外した行を戻さない。
//!   道具も戻さない)
//! - 足す場所: 正本に work の節が無ければ道具の木の節を qa の節の後ろ (無ければ先頭) に置く (前の形の行の節 `prs`・`tickets`・`flow` を
//!   書いた正本には置かない)。あれば最初の work の節の根の行 (rows の頭の、who が `ハブ` の行) の children の末尾 (根がハブの行で
//!   なければ rows の末尾、rows が空なら道具の根の行を置く)。子の PR は、その子の行 (id が英字かチケット・who に `子 <英字>`) の下
//! - 段 (steps) は足さない。ハブが書いた行は書き換えない (状態も)。PR の状態は足す PR の行だけ gh で引く

use std::collections::BTreeSet;

use pjp_core::process::Cmd;
use serde_json::{Map, Value, json};

use crate::hc::Runner;
use crate::mark::panel::{Pr, Tree, mentions_child, pr_urls};

/// 木の節の id と題 (pjp-hc-hub の panel.md の「チケット・進み具合・PR」と同じ)。
pub const WORK_ID: &str = "work";
pub const WORK_TITLE: &str = "チケット・進み具合・PR";
/// PR の題を縮める字数。
const PR_TITLE_CHARS: usize = 24;
/// 前の形 (`work` を知らない mod) の、行を持つ節。
const OLD_ROW_SECTIONS: [&str; 3] = ["prs", "tickets", "flow"];

/// PR (URL と、読めれば owner・repo・番号)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrRef {
    pub url: String,
    pub pr: Option<Pr>,
}

impl PrRef {
    pub fn from_url(url: &str) -> Self {
        Self {
            url: url.to_owned(),
            pr: pr_urls(url).into_iter().next(),
        }
    }

    /// `seen` の鍵。
    pub fn key(&self) -> String {
        match &self.pr {
            Some(p) => format!("pr:{}", p.key()),
            None => format!("pr:{}", self.url),
        }
    }

    /// 行の id の形 (`<repo>#<番号>`)。
    pub fn short(&self) -> String {
        self.pr
            .as_ref()
            .map_or_else(|| pr_short(&self.url), Pr::short)
    }
}

/// 子 1 つ。
#[derive(Debug, Clone, PartialEq)]
pub struct Child {
    /// 子の英字 (控えに無い Orca の worktree は空)。
    pub letter: String,
    pub ticket: Option<String>,
    /// `seen` の鍵 (`child:<英字>`。英字が無ければ `wt:<worktree の id>`)。
    pub seen_key: String,
    /// 行 (children を除く)。
    pub row: Map<String, Value>,
    /// 子の PR。
    pub prs: Vec<PrRef>,
    /// 英字もチケットも無い子を木で見分ける字 (行の who。同じ字の欄があれば木にあるとみる)。
    pub mark: Option<String>,
}

impl Child {
    /// 出力の行に書く呼び名 (`子 A (TKT-5)`)。
    pub fn label(&self) -> String {
        let head = if self.letter.is_empty() {
            "子".to_owned()
        } else {
            format!("子 {}", self.letter)
        };
        match &self.ticket {
            Some(t) => format!("{head} ({t})"),
            None => head,
        }
    }
}

/// 木の材料。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Material {
    /// 根の行 (ハブの行。children を除く)。
    pub hub: Map<String, Value>,
    /// 子 (動いている子が先)。
    pub children: Vec<Child>,
    /// ハブ (この会話の worktree) に結んだ PR。
    pub hub_prs: Vec<PrRef>,
}

/// `panel` の木に、木に無い子と PR を足す。足した行の文 (`子 A (TKT-5) · 題`・`repo#12 (子 A の下)`) も返す。`seen` には、正本の木に
/// ある子と PR の鍵を足す。`pr_row` は足す PR の行を作る (状態は gh で引く)。
pub fn graft(
    mut panel: Value,
    mat: &Material,
    seen: &mut BTreeSet<String>,
    pr_row: &mut dyn FnMut(&PrRef) -> Value,
) -> (Value, Vec<String>) {
    let tree = Tree::from_value(&panel);
    let child_in = |c: &Child| {
        (!c.letter.is_empty() && tree.has_child(&c.letter))
            || c.ticket.as_deref().is_some_and(|t| tree.has_ticket(t))
            || c.mark.as_deref().is_some_and(|m| tree.has_text(m))
    };
    // GitHub の形で読めない PR (GitHub Enterprise・GitLab の MR など) は URL の字で見る
    let pr_in = |p: &PrRef| match &p.pr {
        Some(pr) => tree.has_pr(pr),
        None => tree.mentions(&p.url),
    };
    for c in &mat.children {
        if child_in(c) {
            seen.insert(c.seen_key.clone());
        }
    }
    for p in mat.children.iter().flat_map(|c| &c.prs).chain(&mat.hub_prs) {
        if pr_in(p) {
            seen.insert(p.key());
        }
    }
    let fresh = |p: &&PrRef| !pr_in(p) && !seen.contains(&p.key());
    let mut new_children: Vec<(&Child, Vec<&PrRef>)> = Vec::new();
    let mut new_under: Vec<(&Child, &PrRef)> = Vec::new();
    for c in &mat.children {
        let prs: Vec<&PrRef> = c.prs.iter().filter(fresh).collect();
        if child_in(c) {
            new_under.extend(prs.into_iter().map(|p| (c, p)));
        } else if !seen.contains(&c.seen_key) {
            new_children.push((c, prs));
        }
    }
    let new_hub: Vec<&PrRef> = mat.hub_prs.iter().filter(fresh).collect();
    if new_children.is_empty() && new_under.is_empty() && new_hub.is_empty() {
        return (panel, Vec::new());
    }
    let Some(sections) = panel.get_mut("sections").and_then(Value::as_array_mut) else {
        return (panel, Vec::new());
    };
    let work = sections
        .iter()
        .position(|s| s["type"].as_str() == Some("work"));
    if work.is_none()
        && sections.iter().any(|s| {
            s["type"]
                .as_str()
                .is_some_and(|t| OLD_ROW_SECTIONS.contains(&t))
        })
    {
        return (panel, Vec::new());
    }

    let mut added = Vec::new();
    // 根の行の下に足す行 (新しい子・子の行の見つからない PR・ハブの PR の順)
    let mut top: Vec<Value> = Vec::new();
    for (c, prs) in &new_children {
        let title = c.row.get("title").and_then(Value::as_str).unwrap_or("-");
        added.push(format!("{} · {title}", c.label()));
        let mut row = c.row.clone();
        let kids: Vec<Value> = prs
            .iter()
            .map(|p| {
                added.push(format!("{} ({} の下)", p.short(), c.label()));
                pr_row(p)
            })
            .collect();
        if !kids.is_empty() {
            row.insert("children".to_owned(), Value::Array(kids));
        }
        top.push(Value::Object(row));
    }
    for (c, p) in &new_under {
        let mut row = pr_row(p);
        match find_row(sections, c) {
            Some(path) => {
                if let Some(target) = row_at(sections, &path) {
                    added.push(format!("{} ({} の下)", p.short(), c.label()));
                    push_child(target, row);
                }
            }
            None => {
                if row.get("note").is_none() {
                    row["note"] = json!(c.label());
                }
                added.push(format!(
                    "{} ({} の行が木に見つからないので根の下)",
                    p.short(),
                    c.label()
                ));
                top.push(row);
            }
        }
    }
    for p in &new_hub {
        added.push(format!("{} (ハブの下)", p.short()));
        top.push(pr_row(p));
    }

    match work {
        None => {
            let mut root = mat.hub.clone();
            if !top.is_empty() {
                root.insert("children".to_owned(), Value::Array(top));
            }
            let section = json!({
                "type": "work",
                "id": WORK_ID,
                "title": WORK_TITLE,
                "rows": [Value::Object(root)],
            });
            let at = sections
                .iter()
                .position(|s| s["type"].as_str() == Some("qa"))
                .map_or(0, |i| i + 1);
            sections.insert(at, section);
        }
        Some(i) => {
            let sec = &mut sections[i];
            if !sec["rows"].is_array() {
                sec["rows"] = json!([]);
            }
            if let Some(rows) = sec["rows"].as_array_mut() {
                if rows.is_empty() {
                    rows.push(Value::Object(mat.hub.clone()));
                }
                let hub_root = rows[0]
                    .get("who")
                    .and_then(Value::as_str)
                    .is_some_and(|w| w.trim() == "ハブ");
                if hub_root {
                    for row in top {
                        push_child(&mut rows[0], row);
                    }
                } else {
                    rows.extend(top);
                }
            }
        }
    }
    (panel, added)
}

/// 行の children の末尾に足す (children が無い・配列でなければ作る)。
fn push_child(row: &mut Value, child: Value) {
    if !row.is_object() {
        return;
    }
    if !row["children"].is_array() {
        row["children"] = json!([]);
    }
    if let Some(kids) = row["children"].as_array_mut() {
        kids.push(child);
    }
}

/// 子 `c` の行の場所 (節の何番目・rows と children をたどる何番目の並び)。work の節の木を頭から深さを問わずに探す。
fn find_row(sections: &[Value], c: &Child) -> Option<(usize, Vec<usize>)> {
    fn walk(rows: &[Value], c: &Child, path: &mut Vec<usize>) -> bool {
        for (i, row) in rows.iter().enumerate() {
            path.push(i);
            if is_row_of(row, c) {
                return true;
            }
            if let Some(kids) = row.get("children").and_then(Value::as_array)
                && walk(kids, c, path)
            {
                return true;
            }
            path.pop();
        }
        false
    }
    for (si, s) in sections.iter().enumerate() {
        if s["type"].as_str() != Some("work") {
            continue;
        }
        let Some(rows) = s.get("rows").and_then(Value::as_array) else {
            continue;
        };
        let mut path = Vec::new();
        if walk(rows, c, &mut path) {
            return Some((si, path));
        }
    }
    None
}

/// 行が子 `c` の行か (id が英字かチケット、who に `子 <英字>`)。
fn is_row_of(row: &Value, c: &Child) -> bool {
    let id = row.get("id").and_then(Value::as_str).map(str::trim);
    if id.is_some_and(|id| {
        (!c.letter.is_empty() && id == c.letter) || c.ticket.as_deref() == Some(id)
    }) {
        return true;
    }
    !c.letter.is_empty()
        && row
            .get("who")
            .and_then(Value::as_str)
            .is_some_and(|w| mentions_child(w, &c.letter))
}

fn row_at<'a>(sections: &'a mut [Value], path: &(usize, Vec<usize>)) -> Option<&'a mut Value> {
    let (si, idx) = path;
    let mut cur = sections.get_mut(*si)?.get_mut("rows")?;
    let (last, head) = idx.split_last()?;
    for i in head {
        cur = cur.get_mut(*i)?.get_mut("children")?;
    }
    cur.get_mut(*last)
}

// ---- PR の行 ----

/// `https://github.com/<owner>/<repo>/pull/<n>` の `<repo>#<n>` (読めなければ URL のまま)。
pub fn pr_short(url: &str) -> String {
    let parts: Vec<&str> = url.trim_end_matches('/').rsplit('/').collect();
    match parts.as_slice() {
        [n, "pull", repo, ..] => format!("{repo}#{n}"),
        _ => url.to_owned(),
    }
}

/// PR の行 (`kind: "pr"`・id・url・題・state・ci)。状態は gh で引き、引けなければ note に書く。
pub fn pr_row(r: &dyn Runner, p: &PrRef) -> Value {
    let mut m = Map::new();
    m.insert("kind".to_owned(), json!("pr"));
    m.insert("id".to_owned(), json!(p.short()));
    m.insert("url".to_owned(), json!(p.url));
    match gh_pr(r, &p.url) {
        Some(v) => {
            let title = v["title"].as_str().map(str::trim).unwrap_or_default();
            m.insert("title".to_owned(), json!(shorten(title, PR_TITLE_CHARS)));
            let state = match v["state"].as_str().unwrap_or_default() {
                "OPEN" if v["isDraft"] == true => "draft".to_owned(),
                s => s.to_lowercase(),
            };
            m.insert("state".to_owned(), json!(state));
            m.insert("ci".to_owned(), json!(ci_of(&v["statusCheckRollup"])));
        }
        None => {
            m.insert("title".to_owned(), json!(p.short()));
            m.insert("note".to_owned(), json!("gh で状態を引けない"));
        }
    }
    Value::Object(m)
}

fn gh_pr(r: &dyn Runner, url: &str) -> Option<Value> {
    let gh = r.which("gh")?;
    let o = r
        .run(
            &Cmd::new(gh)
                .args([
                    "pr",
                    "view",
                    url,
                    "--json",
                    "state,isDraft,title,statusCheckRollup",
                ])
                .timeout(super::ccpages::TIMEOUT),
        )
        .ok()?;
    if !o.success() || o.timed_out {
        return None;
    }
    serde_json::from_str(&o.stdout).ok()
}

/// `statusCheckRollup` から pass・fail・pending (検査の無い PR は空の字)。
pub fn ci_of(rollup: &Value) -> &'static str {
    let mut pass = false;
    let mut pending = false;
    for c in rollup.as_array().into_iter().flatten() {
        // CheckRun は status と conclusion、StatusContext は state
        let verdict = c["conclusion"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| c["state"].as_str())
            .unwrap_or_default();
        let running = c["status"]
            .as_str()
            .is_some_and(|s| !s.is_empty() && s != "COMPLETED");
        match verdict {
            "FAILURE" | "CANCELLED" | "TIMED_OUT" | "ERROR" | "ACTION_REQUIRED"
            | "STARTUP_FAILURE" => return "fail",
            "PENDING" | "EXPECTED" => pending = true,
            "SUCCESS" => pass = true,
            _ if running => pending = true,
            _ => {}
        }
    }
    if pending {
        "pending"
    } else if pass {
        "pass"
    } else {
        ""
    }
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(max).collect();
        t.push('…');
        t
    }
}

/// 名前の頭のチケット (`TKT-n 主題`) を分ける (チケットが無ければ None と名前のまま)。
pub fn split_ticket(name: &str) -> (Option<&str>, &str) {
    match crate::mark::ticket_of(name) {
        Some(t) => {
            let rest = name[t.len()..].trim();
            (Some(t), if rest.is_empty() { name } else { rest })
        }
        None => (None, name),
    }
}
