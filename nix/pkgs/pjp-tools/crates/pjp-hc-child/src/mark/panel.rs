//! ハブの panel (herdr-app の mod `pjp-hub-panel`) の木の漏れを知らせる (`pjp mark hook prompt|stop` から呼ぶ)。
//!
//! ハブの会話は、子・子のチケット・PR を panel.json の進み具合の木 (節 `work`) に書く決まり (pjp-hc-hub の
//! `references/panel.md` の「チケット・進み具合・PR」)。書き忘れを人の注意に頼らないよう、hook が手元で引けるものだけで
//! 照らし合わせる (gh も Notion も引かない)。
//!
//! - panel.json の置き場所: この端末の label `pjp.panel` (panel の正本。`pjp hub panel open` と `pjp mark panel '<panel.json>'` が付ける)。
//!   label が無い・ファイルが無い会話 (panel を開いていないハブ・子・ハブの外) では何もしない
//! - 立っている子・子のチケット・控えた PR は [`Kids`] が引く (木に足す行の材料も同じものにする。木にある・無いの見分けがずれない)
//! - 子: この会話の子の控え (`<state>/pjp/children/<親のチケット>.tsv`。`pjp child ls` と同じ) の、立っている (live の) 子。
//!   片付けた子は見ない。子のチケットは子の端末の label `pjp.ticket` (引けたら控えのファイルに残し、次から hc を打たない)
//! - PR: 子の報告 (`<hc from=…>` の札の文) が届いたとき、`prompt` の hook が文の中の GitHub の PR の URL を控えのファイル
//!   (`<親のチケット>.panel.json`。子の控えの隣) に残す。Stop はその控えと比べる
//!
//! 木にあるとみなす単位: 子は、木の行の `id` が英字かチケットの ID か、どこかの字に `子 <英字>` がある (`who` の
//! `子 E · <machine>/t13`・前の形の flow の `label` `子 E …`)。チケットは、行の `id` か字のどこかにその ID がある。PR は、
//! 字のどこかに URL (`github.com/<owner>/<repo>/pull/<番号>`) か `<repo>#<番号>` (`<repo> #<番号>`・`<owner>/<repo>#<番号>` も)
//! がある。見るのは行を持つ節 (`work`・前の形の `prs`・`tickets`・`flow`) だけ (「いま」の文に書いただけでは足りない)。
//!
//! Stop は同じ漏れで何度も止めない: 知らせた漏れを控えのファイルの `nudged` に残し、まだ知らせていない漏れがあるときだけ
//! 1 回続けさせる。
//!
//! Stop は panel.json の欄も確かめる (`on_stop_check`。crate `pjp-panel-schema` の決まり。`pjp hub panel check` と同じ検査)。
//! 知らせた行は同じ `nudged` に `check:<行>` で残し、木の漏れと同じく、まだ知らせていない行があるときだけ 1 回続けさせる。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pjp_core::text::{decode_text, write_atomic};
use pjp_core::{Error, Result};
use serde_json::{Map, Value, json};

use super::{LABEL_PANEL, LABEL_TICKET};
use crate::hc::{Hc, Runner, label_of, split_addr};
use crate::ledger::{Ledger, Row, sanitize_key, terminal_key};
use crate::push::tree::{Child, Material, PrRef};

/// 子の端末を読む待ち (1 回ごと)。Stop の hook を遅らせないよう短くし、落ちたマシンの残りの子は読まない。
const CHILD_HC_TIMEOUT: Duration = Duration::from_secs(3);

/// 行を持つ節の type (今の `work` と、`work` を知らない mod の前の 3 つの節)。
const ROW_SECTIONS: [&str; 4] = ["work", "prs", "tickets", "flow"];

/// GitHub の PR (URL から読んだもの)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pr {
    pub owner: String,
    pub repo: String,
    pub number: u64,
}

impl Pr {
    /// 比べるときの鍵 (`owner/repo#n`。小文字)。
    pub fn key(&self) -> String {
        format!(
            "{}/{}#{}",
            self.owner.to_ascii_lowercase(),
            self.repo.to_ascii_lowercase(),
            self.number
        )
    }

    pub fn url(&self) -> String {
        format!(
            "https://github.com/{}/{}/pull/{}",
            self.owner, self.repo, self.number
        )
    }

    /// panel の行の id の形 (`<repo>#<番号>`)。
    pub fn short(&self) -> String {
        format!("{}#{}", self.repo, self.number)
    }
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// 文の中の GitHub の PR の URL (`github.com/<owner>/<repo>/pull/<番号>`) を、出てきた順に重ねずに返す。
pub fn pr_urls(text: &str) -> Vec<Pr> {
    let mut found: Vec<Pr> = Vec::new();
    for (at, m) in text.match_indices("github.com/") {
        let rest = &text[at + m.len()..];
        let Some(pr) = parse_pr_path(rest) else {
            continue;
        };
        if !found.iter().any(|p| p.key() == pr.key()) {
            found.push(pr);
        }
    }
    found
}

/// `<owner>/<repo>/pull/<番号>` (後ろは数字でない字か終わり)。
fn parse_pr_path(rest: &str) -> Option<Pr> {
    let take = |s: &str| -> usize { s.find(|c: char| !name_char(c)).unwrap_or(s.len()) };
    let n = take(rest);
    let owner = &rest[..n];
    let rest = rest[n..].strip_prefix('/')?;
    let n = take(rest);
    let repo = &rest[..n];
    let rest = rest[n..].strip_prefix("/pull/")?;
    let n = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if owner.is_empty() || repo.is_empty() || n == 0 {
        return None;
    }
    Some(Pr {
        owner: owner.to_owned(),
        repo: repo.to_owned(),
        number: rest[..n].parse().ok()?,
    })
}

/// 子の報告の札 (`<hc from="<住所> [名前]">…`) の送り手の住所と中身。札でなければ None。
pub fn hc_report(prompt: &str) -> Option<(String, &str)> {
    let mut head = prompt.trim_start();
    if let Some(inner) = after_open_tag(head, "pasted_content") {
        head = inner.trim_start();
    }
    let rest = head.strip_prefix("<hc")?;
    if !rest.starts_with(|c: char| c == '>' || c.is_ascii_whitespace()) {
        return None;
    }
    let (attrs, body) = rest.split_once('>').unwrap_or((rest, ""));
    let from = attrs
        .split_once("from=\"")
        .and_then(|(_, v)| v.split('"').next())
        .and_then(|v| v.split_whitespace().next())
        .unwrap_or_default()
        .to_owned();
    Some((from, body))
}

fn after_open_tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let rest = text.strip_prefix('<')?.strip_prefix(name)?;
    if !rest.starts_with(|c: char| c == '>' || c.is_ascii_whitespace()) {
        return None;
    }
    Some(rest.split_once('>').map_or("", |(_, after)| after))
}

/// panel.json の、行を持つ節の中身 (行の id と、字の全部)。
#[derive(Debug, Default)]
pub struct Tree {
    ids: BTreeSet<String>,
    texts: Vec<String>,
}

impl Tree {
    /// panel.json の中身から読む。JSON として読めない・`sections` が無ければ誤り。
    pub fn parse(text: &str) -> Result<Self> {
        let v: Value = serde_json::from_str(text)
            .map_err(|e| Error::failure(format!("JSON として読めません: {e}")))?;
        if !v["sections"].is_array() {
            return Err(Error::failure("sections がありません"));
        }
        Ok(Self::from_value(&v))
    }

    /// 読んだ panel.json から読む (`sections` が配列でなければ空の木)。
    pub fn from_value(v: &Value) -> Self {
        let sections = v["sections"].as_array().map_or(&[][..], Vec::as_slice);
        let mut tree = Self::default();
        for s in sections {
            let Some(kind) = s["type"].as_str() else {
                continue;
            };
            if !ROW_SECTIONS.contains(&kind) {
                continue;
            }
            for key in ["rows", "items"] {
                if let Some(v) = s.get(key) {
                    tree.walk(v);
                }
            }
        }
        tree
    }

    fn walk(&mut self, v: &Value) {
        match v {
            Value::Object(o) => {
                if let Some(id) = o.get("id").and_then(Value::as_str) {
                    self.ids.insert(id.trim().to_owned());
                }
                for v in o.values() {
                    self.walk(v);
                }
            }
            Value::Array(a) => a.iter().for_each(|v| self.walk(v)),
            Value::String(s) => self.texts.push(s.clone()),
            _ => {}
        }
    }

    /// 子 (英字) の行があるか。
    pub fn has_child(&self, letter: &str) -> bool {
        self.ids.contains(letter) || self.texts.iter().any(|s| mentions_child(s, letter))
    }

    /// チケット (`TKT-n`) があるか。
    pub fn has_ticket(&self, ticket: &str) -> bool {
        self.ids.contains(ticket)
            || self.texts.iter().any(|s| {
                bounded(
                    s,
                    ticket,
                    |c| !(c.is_ascii_alphanumeric() || c == '-'),
                    |c| !c.is_ascii_digit(),
                )
            })
    }

    /// 字 `text` (前後の空白を除いて同じ字) の欄があるか。英字もチケットも無い子 (Orca の画面で足した子) の行を、who の字で見分ける。
    pub fn has_text(&self, text: &str) -> bool {
        let t = text.trim();
        !t.is_empty() && self.texts.iter().any(|s| s.trim() == t)
    }

    /// どこかの字に `needle` があるか (GitHub の形で読めない PR の URL を見分ける)。
    pub fn mentions(&self, needle: &str) -> bool {
        !needle.is_empty() && self.texts.iter().any(|s| s.contains(needle))
    }

    /// PR があるか (URL か `<repo>#<番号>`)。
    pub fn has_pr(&self, pr: &Pr) -> bool {
        let owner = pr.owner.to_ascii_lowercase();
        let repo = pr.repo.to_ascii_lowercase();
        let url = format!("github.com/{owner}/{repo}/pull/{}", pr.number);
        let shorts = [
            format!("{repo}#{}", pr.number),
            format!("{repo} #{}", pr.number),
        ];
        let not_digit = |c: char| !c.is_ascii_digit();
        self.texts.iter().any(|s| {
            let s = s.to_ascii_lowercase();
            bounded(&s, &url, |_| true, not_digit)
                || shorts
                    .iter()
                    .any(|short| bounded(&s, short, |c| !name_char(c), not_digit))
        })
    }
}

/// 字 `text` に `子 <英字>` (後ろに英字が続かない) があるか (`who` の `子 E · <machine>/t13`・前の形の flow の `label` `子 E …`)。
pub fn mentions_child(text: &str, letter: &str) -> bool {
    bounded(
        text,
        &format!("子 {letter}"),
        |_| true,
        |c| !c.is_ascii_alphabetic(),
    )
}

/// `hay` に `needle` があり、その前の字が `prev` を、後ろの字が `next` を満たすか (端は満たすとみる)。
fn bounded(
    hay: &str,
    needle: &str,
    prev: impl Fn(char) -> bool,
    next: impl Fn(char) -> bool,
) -> bool {
    hay.match_indices(needle).any(|(at, m)| {
        hay[..at].chars().next_back().is_none_or(&prev)
            && hay[at + m.len()..].chars().next().is_none_or(&next)
    })
}

/// 子の控えの隣の控えのファイル (`<親のチケット>.panel.json`)。届いた PR・引いた子のチケット・知らせた漏れを持つ。
pub fn log_path(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{}.panel.json", sanitize_key(key)))
}

#[derive(Debug, Default)]
struct Log {
    path: PathBuf,
    v: Map<String, Value>,
    changed: bool,
}

impl Log {
    fn load(path: PathBuf) -> Self {
        let v = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_str::<Value>(&decode_text(&b)).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        Self {
            path,
            v,
            changed: false,
        }
    }

    fn list(&self, key: &str) -> Vec<Value> {
        self.v
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    fn prs(&self) -> Vec<Value> {
        self.list("prs")
    }

    fn add_pr(&mut self, pr: &Pr, from: &str, letter: Option<&str>) {
        let mut prs = self.prs();
        if prs.iter().any(|p| {
            p["url"]
                .as_str()
                .and_then(|u| pr_urls(u).into_iter().next())
                .is_some_and(|q| q.key() == pr.key())
        }) {
            return;
        }
        prs.push(json!({"url": pr.url(), "from": from, "letter": letter.unwrap_or_default()}));
        self.v.insert("prs".to_owned(), Value::Array(prs));
        self.changed = true;
    }

    fn ticket(&self, letter: &str) -> Option<String> {
        self.v
            .get("tickets")
            .and_then(|t| t[letter].as_str())
            .map(str::to_owned)
    }

    fn set_ticket(&mut self, letter: &str, ticket: &str) {
        let t = self
            .v
            .entry("tickets")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(m) = t {
            m.insert(letter.to_owned(), Value::String(ticket.to_owned()));
            self.changed = true;
        }
    }

    fn nudged(&self) -> BTreeSet<String> {
        self.list("nudged")
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }

    fn add_nudged(&mut self, keys: impl IntoIterator<Item = String>) {
        let mut all = self.nudged();
        all.extend(keys);
        self.v.insert(
            "nudged".to_owned(),
            Value::Array(all.into_iter().map(Value::String).collect()),
        );
        self.changed = true;
    }

    fn save(&self, note: &mut dyn FnMut(&str)) {
        if !self.changed {
            return;
        }
        let text = Value::Object(self.v.clone()).to_string();
        if let Err(e) = write_atomic(&self.path, &text) {
            note(&format!("{e}。panel の控えは書かない"));
        }
    }
}

/// この会話の子の控えの名前 (`pjp child` と同じ: この端末の `pjp.ticket`、無ければ `t-<端末>`)。
fn ledger_key(id: &str, term: &Value) -> String {
    label_of(term, LABEL_TICKET).map_or_else(|| terminal_key(id), str::to_owned)
}

/// panel.json を読む。label が無ければ黙って None、読めなければ note を出して None。
fn panel_tree(term: &Value, note: &mut dyn FnMut(&str)) -> Option<(String, Tree)> {
    let path = label_of(term, LABEL_PANEL)?.trim().to_owned();
    if path.is_empty() {
        return None;
    }
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            note(&format!(
                "panel.json ({path}) を読めない ({e})。panel の木は比べない"
            ));
            return None;
        }
    };
    match Tree::parse(&decode_text(&bytes)) {
        Ok(t) => Some((path, t)),
        Err(e) => {
            note(&format!(
                "panel.json ({path}) を読めない: {e}。panel の木は比べない"
            ));
            None
        }
    }
}

/// 送り手の住所が控えの子の端末か (同じマシンの同じ住所)。
fn same_terminal(from: &str, terminal: &str) -> bool {
    !from.is_empty() && !terminal.is_empty() && split_addr(from) == split_addr(terminal)
}

/// 子の報告が届いたとき (`prompt` の hook。ユーザーの発言でない文)。PR の URL を控えに残し、panel の木に無い PR があれば
/// 差し込む文を返す (止めない)。
pub fn on_report(
    r: &dyn Runner,
    id: &str,
    term: &Value,
    text: &str,
    note: &mut dyn FnMut(&str),
) -> Option<String> {
    let (from, body) = hc_report(text)?;
    let prs = pr_urls(body);
    // 子の会話 (親から届いた文) では控えない
    if prs.is_empty() || label_of(term, super::LABEL_ROLE) == Some("child") {
        return None;
    }
    let dir = match r.state_dir() {
        Ok(d) => d.join("children"),
        Err(e) => {
            note(&format!("{e}。届いた PR は控えない"));
            return None;
        }
    };
    let key = ledger_key(id, term);
    let rows = Ledger::open(&dir, &key)
        .and_then(|l| l.rows())
        .unwrap_or_default();
    let letter = rows
        .iter()
        .rev()
        .find(|row| same_terminal(&from, &row.terminal))
        .map(|row| row.letter.clone());
    let mut log = Log::load(log_path(&dir, &key));
    for pr in &prs {
        log.add_pr(pr, &from, letter.as_deref());
    }
    log.save(note);

    let (path, tree) = panel_tree(term, note)?;
    let missing: Vec<&Pr> = prs.iter().filter(|pr| !tree.has_pr(pr)).collect();
    if missing.is_empty() {
        return None;
    }
    let who = letter.map_or_else(|| format!("{from} から"), |l| format!("子 {l} から"));
    let list = missing
        .iter()
        .map(|pr| format!("{} ({})", pr.short(), pr.url()))
        .collect::<Vec<_>>()
        .join("・");
    Some(format!(
        "pjp mark hook prompt: {who}届いた報告の PR が panel ({path}) の進み具合の木に無い: {list}。pjp-hc-hub の \
         references/panel.md の「チケット・進み具合・PR」のとおり、状態を gh で引いて、その子の行の下に PR の行を足し、段を進めて \
         panel.json を書き直す (ユーザーが × で外した行・関係の無い PR なら足さなくてよい)。"
    ))
}

/// 木に無いもの 1 つ (知らせた控えの鍵と、知らせる字)。
struct Gap {
    key: String,
    text: String,
}

/// この会話の子の控えから引いた、立っている子・子のチケット・子の報告から控えた PR (木の漏れの比べと、木に足す行の材料が同じものを見る)。
pub(crate) struct Kids {
    /// 立っている (live の) 子 (控えの順)。
    pub live: Vec<Row>,
    /// 子のチケット (英字 → チケット)。控えのファイルにあればそれ、無ければ子の端末の label `pjp.ticket` (引けたら控えに残す)。
    pub tickets: BTreeMap<String, String>,
    /// 子の報告から控えた PR と、その子の英字 (片付けた子・控えに無い送り手の PR は除く)。
    pub prs: Vec<(Pr, String)>,
    log: Log,
}

impl Kids {
    /// 子の控えと、控えのファイル (`<親のチケット>.panel.json`) を読む。子の控えを読めなければ note を出して None。`ask_hc` が false なら、
    /// 控えのファイルに無い子のチケットを子の端末に聞かない (hook の出し直しは、木の漏れの比べが聞いた後に打つ)。
    pub(crate) fn gather(
        r: &dyn Runner,
        id: &str,
        term: &Value,
        note: &mut dyn FnMut(&str),
        ask_hc: bool,
    ) -> Option<Self> {
        let dir = match r.state_dir() {
            Ok(d) => d.join("children"),
            Err(e) => {
                note(&format!("{e}。panel の木は比べない"));
                return None;
            }
        };
        let key = ledger_key(id, term);
        let rows = match Ledger::open(&dir, &key).and_then(|l| l.rows()) {
            Ok(rows) => rows,
            Err(e) => {
                note(&format!("{e}。panel の木は比べない"));
                return None;
            }
        };
        let live: Vec<Row> = rows.into_iter().filter(Row::live).collect();
        let mut log = Log::load(log_path(&dir, &key));
        let hc = Hc::with_timeout(r, CHILD_HC_TIMEOUT);
        let mut down: BTreeSet<String> = BTreeSet::new();
        let mut tickets = BTreeMap::new();
        for row in &live {
            let letter = row.letter.as_str();
            let ticket = log.ticket(letter).or_else(|| {
                ask_hc
                    .then(|| child_ticket(&hc, row, &mut down, note))
                    .flatten()
            });
            if let Some(t) = ticket {
                if log.ticket(letter).is_none() {
                    log.set_ticket(letter, &t);
                }
                tickets.insert(letter.to_owned(), t);
            }
        }
        let mut prs = Vec::new();
        for p in log.prs() {
            let Some(pr) = p["url"]
                .as_str()
                .and_then(|u| pr_urls(u).into_iter().next())
            else {
                continue;
            };
            let letter = p["letter"].as_str().filter(|l| !l.is_empty());
            let from = p["from"].as_str().unwrap_or_default();
            let child = live.iter().find(|row| match letter {
                Some(l) => row.letter == l,
                None => same_terminal(from, &row.terminal),
            });
            // 片付けた子・控えに無い送り手の PR は見ない
            if let Some(child) = child {
                prs.push((pr, child.letter.clone()));
            }
        }
        Some(Self {
            live,
            tickets,
            prs,
            log,
        })
    }

    /// 引いたチケットを控えのファイルに残す (変わったときだけ書く)。
    pub(crate) fn save(&self, note: &mut dyn FnMut(&str)) {
        self.log.save(note);
    }

    /// 木を足す材料 ([`crate::push::tree::Material`])。根の行はハブ (id はこの会話のチケット。題は出すときに panel の title から)。子の行の
    /// 題は控えの space の名前 (`<英字> <label>`) の label (無ければ端末の名前)、who は `子 <英字> · <子の端末の住所>`、id は子のチケット
    /// (無ければ英字)。
    pub(crate) fn material(&self, ticket: Option<&str>) -> Material {
        let mut hub = Map::new();
        if let Some(t) = ticket {
            hub.insert("id".to_owned(), json!(t));
        }
        hub.insert("who".to_owned(), json!("ハブ"));
        let children = self
            .live
            .iter()
            .map(|row| {
                let letter = row.letter.clone();
                let ticket = self.tickets.get(&letter).cloned();
                let label = row
                    .space_name
                    .strip_prefix(&format!("{letter} "))
                    .unwrap_or(&row.space_name)
                    .trim();
                let title = [label, row.name.trim()]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or("(名前なし)");
                let mut m = Map::new();
                m.insert(
                    "id".to_owned(),
                    json!(ticket.clone().unwrap_or_else(|| letter.clone())),
                );
                m.insert("title".to_owned(), json!(title));
                let who = if row.terminal.is_empty() {
                    format!("子 {letter}")
                } else {
                    format!("子 {letter} · {}", row.terminal)
                };
                m.insert("who".to_owned(), json!(who));
                if ticket.is_some() {
                    m.insert("status".to_owned(), json!("In Progress"));
                }
                let prs = self
                    .prs
                    .iter()
                    .filter(|(_, l)| *l == letter)
                    .map(|(pr, _)| PrRef::from_url(&pr.url()))
                    .collect();
                Child {
                    seen_key: format!("child:{letter}"),
                    letter,
                    ticket,
                    row: m,
                    prs,
                    mark: None,
                }
            })
            .collect();
        Material {
            hub,
            children,
            hub_prs: Vec::new(),
        }
    }
}

/// ターンの終わり (`stop` の hook。続けさせる回でないとき)。まだ知らせていない漏れがあれば、続けさせる文を返す。
pub fn on_stop(
    r: &dyn Runner,
    id: &str,
    term: &Value,
    note: &mut dyn FnMut(&str),
) -> Option<String> {
    let (path, tree) = panel_tree(term, note)?;
    let mut kids = Kids::gather(r, id, term, note, true)?;
    let mut gaps: Vec<Gap> = Vec::new();

    for row in &kids.live {
        let letter = row.letter.as_str();
        let ticket = kids.tickets.get(letter).map(String::as_str);
        let child_in = tree.has_child(letter) || ticket.is_some_and(|t| tree.has_ticket(t));
        if !child_in {
            gaps.push(Gap {
                key: format!("child:{letter}"),
                text: ticket
                    .map_or_else(|| format!("子 {letter}"), |t| format!("子 {letter} ({t})")),
            });
        } else if let Some(t) = ticket
            && !tree.has_ticket(t)
        {
            gaps.push(Gap {
                key: format!("ticket:{t}"),
                text: format!("子 {letter} のチケット {t}"),
            });
        }
    }

    for (pr, letter) in &kids.prs {
        if !tree.has_pr(pr) {
            gaps.push(Gap {
                key: format!("pr:{}", pr.key()),
                text: format!("{} (子 {letter})", pr.short()),
            });
        }
    }

    let nudged = kids.log.nudged();
    let fresh = gaps.iter().any(|g| !nudged.contains(&g.key));
    if fresh {
        kids.log.add_nudged(gaps.iter().map(|g| g.key.clone()));
    }
    kids.log.save(note);
    if !fresh {
        return None;
    }
    let list = gaps
        .iter()
        .map(|g| g.text.as_str())
        .collect::<Vec<_>>()
        .join("・");
    Some(format!(
        "pjp mark hook stop: panel ({path}) の進み具合の木 (work の節) に無い: {list}。ターンを終える前に、pjp-hc-hub の \
         references/panel.md の「チケット・進み具合・PR」のとおり、子の行・チケット・PR の行を足して (PR の状態は gh で引く) \
         panel.json を書き直す。ユーザーが × で外した節・行なら足さずに終えてよい。同じ漏れでは、この hook はもう続けさせない。"
    ))
}

/// 欄の検査の知らせに並べる行の数 (残りは数だけ)。
const CHECK_LINES: usize = 10;

/// ターンの終わり (`stop` の hook。続けさせる回でないとき) に、panel.json を欄の決まり (crate `pjp-panel-schema`。
/// `pjp hub panel check` と同じ検査) に照らす。まだ知らせていない誤り・警告があれば、続けさせる文を返す。知らせた行は木の漏れと
/// 同じ控えの `nudged` に `check:<行>` で残し、同じ行では二度と続けさせない (直さずに残した警告でターンを止め続けない)。
pub fn on_stop_check(
    r: &dyn Runner,
    id: &str,
    term: &Value,
    note: &mut dyn FnMut(&str),
) -> Option<String> {
    let path = label_of(term, LABEL_PANEL)?.trim().to_owned();
    if path.is_empty() {
        return None;
    }
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            note(&format!(
                "panel.json ({path}) を読めない ({e})。欄は確かめない"
            ));
            return None;
        }
    };
    let lines: Vec<String> = pjp_panel_schema::check_text(&decode_text(&bytes))
        .iter()
        .map(ToString::to_string)
        .collect();
    if lines.is_empty() {
        return None;
    }
    let dir = match r.state_dir() {
        Ok(d) => d.join("children"),
        Err(e) => {
            note(&format!("{e}。panel の欄は確かめない"));
            return None;
        }
    };
    let mut log = Log::load(log_path(&dir, &ledger_key(id, term)));
    let nudged = log.nudged();
    let keys: Vec<String> = lines.iter().map(|l| format!("check:{l}")).collect();
    if keys.iter().all(|k| nudged.contains(k)) {
        return None;
    }
    log.add_nudged(keys);
    log.save(note);
    let mut list = lines
        .iter()
        .take(CHECK_LINES)
        .map(|l| format!("- {l}"))
        .collect::<Vec<_>>();
    if lines.len() > CHECK_LINES {
        list.push(format!("- ほか {} 件", lines.len() - CHECK_LINES));
    }
    Some(format!(
        "pjp mark hook stop: panel ({path}) の欄が決まり (mod pjp-hub-panel が読む欄) と合わない (pjp hub panel check と同じ検査。\
         誤りは mod がその節・項目を出せない、警告は mod が読まずに捨てる欄):\n{}\nターンを終える前に、pjp-hc-hub の \
         references/panel.md の「panel.json を壊さない」のとおり直し、pjp hub panel check '{path}' で確かめる (欄の意味は mod の \
         main.js の頭のコメント)。同じ行では、この hook はもう続けさせない。",
        list.join("\n")
    ))
}

/// 子の端末の label `pjp.ticket` (控えの子の端末でない・引けないなら None)。落ちたマシンの残りの子は読まない。
fn child_ticket(
    hc: &Hc<'_>,
    row: &Row,
    down: &mut BTreeSet<String>,
    note: &mut dyn FnMut(&str),
) -> Option<String> {
    if row.terminal.is_empty() {
        return None;
    }
    let machine = split_addr(&row.terminal).0.unwrap_or_default().to_owned();
    if down.contains(&machine) {
        return None;
    }
    match hc.get(&row.terminal) {
        Ok(Some(t)) => {
            let name = t["name"].as_str().unwrap_or_default();
            if !row.name.is_empty() && name != row.name {
                return None;
            }
            label_of(&t, LABEL_TICKET).map(str::to_owned)
        }
        Ok(None) => None,
        Err(e) => {
            note(&format!(
                "子 {} の端末 ({}) を読めない: {e}。チケットは比べない",
                row.letter, row.terminal
            ));
            down.insert(machine);
            None
        }
    }
}

#[cfg(test)]
mod tests;
