//! Orca のハブの panel: cc-pages の会話のトップ (`/s/<session_id>/`) に、ハブの会話が書く panel.json と、道具が引く
//! 進み具合の木 (子の Orca の worktree と、子に結んだ PR) を合わせて出す。
//!
//! - `pjp mark panel '<panel.json>' [--session <id>]`: ハブの会話が書いた panel.json を読み、進み具合の木の節 (type `work`) を
//!   差し替えた写しを `cc-pages panel --session <id> --stdin --base-dir <panel.json のフォルダ>` で出す。panel.json のパスを
//!   控え (`<state>/orca-panel/<session id>.json`) に残し、標準出力の最後の行に会話のトップの URL を出す
//! - `pjp mark panel --clear [--session <id>]`: 控えを消し、`cc-pages panel --clear` を打つ
//! - `pjp mark hook stop` (Orca のハブの雛形の Stop の hook): 控えがあれば、同じ panel.json から木を引き直して出し直す。
//!   どんな失敗でも黙って 0 で終える (会話を止めない)
//!
//! panel.json を書くのはハブの会話だけで、道具は読むだけ (書き手を 1 つにする)。木は panel.json の type `work` の節を
//! 全部外してから、type `qa` の節の後ろ (無ければ先頭) に置く。cc-pages が無い・`panel` のサブコマンドが無い (古い
//! cc-pages) ときは、出さずに知らせだけを返す (`pjp mark panel` は 0 で終える)。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use pjp_core::process::Cmd;
use pjp_core::text::decode_text;
use pjp_core::{Error, Result, exit};
use serde_json::{Map, Value, json};

use super::{Orca, text};
use crate::hc::Runner;

#[cfg(test)]
mod tests;

/// cc-pages と gh を待つ長さ (Stop の hook の中でも打つので短め)。
const TOOL_TIMEOUT: Duration = Duration::from_secs(20);

/// 木の節の id と題 (pjp-hc-hub の panel.md の「チケット・進み具合・PR」と同じ)。
const WORK_ID: &str = "work";
const WORK_TITLE: &str = "チケット・進み具合・PR";

/// PR の題を縮める字数。
const PR_TITLE_CHARS: usize = 24;

/// `cc-pages panel` を打った結果。
#[derive(Debug, PartialEq, Eq)]
pub enum Published {
    /// 出した。会話のトップの URL (cc-pages の標準出力の最後の行。空なら None)。
    Url(Option<String>),
    /// cc-pages が無い・`panel` のサブコマンドが無い。わけの文。
    Missing(String),
}

/// `pjp mark panel` (Orca の形)。
pub fn mark(
    r: &dyn Runner,
    positionals: &[String],
    clear: bool,
    session: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    let session = session_id(r, session)?;
    if clear {
        if !positionals.is_empty() {
            return Err(Error::config("--clear にパスは渡さない"));
        }
        forget(r, &session)?;
        let _ = writeln!(out, "panel の控えを消した (session {session})");
        match clear_published(r, &session)? {
            Published::Url(_) => {
                let _ = writeln!(out, "cc-pages の panel を消した");
            }
            Published::Missing(why) => {
                let _ = writeln!(err, "note: {why}。cc-pages の panel は消していない");
            }
        }
        return Ok(exit::OK);
    }
    let [file] = positionals else {
        return Err(Error::config(
            "panel.json の絶対パスを 1 つ渡す (pjp mark panel '<panel.json の絶対パス>')",
        ));
    };
    let file = PathBuf::from(file);
    if !file.is_absolute() {
        return Err(Error::config(format!(
            "{}: 絶対パスで渡す (scratchpad の panel.json)",
            file.display()
        )));
    }
    let panel = read_panel(&file)?;
    remember(r, &session, &file)?;
    let orca = Orca::new(r)?;
    let merged = match work_section(r, &orca) {
        Ok(section) => merge(panel, section, &updated_now(r)?),
        Err(e) => {
            let _ = writeln!(
                err,
                "warning: 進み具合の木を引けない ({e})。panel.json の中身だけで出す"
            );
            panel
        }
    };
    match publish(r, &session, &merged, base_dir(&file))? {
        Published::Url(url) => {
            let _ = writeln!(out, "panel を出した (session {session})");
            if let Some(url) = url {
                let _ = writeln!(out, "{url}");
            }
        }
        Published::Missing(why) => {
            let _ = writeln!(
                err,
                "note: {why}。panel は出さない (問い・状況は返答の文に書く。hook も何もしない)"
            );
        }
    }
    Ok(exit::OK)
}

/// `pjp mark hook stop` (Orca の形)。控えのある会話だけ、panel を出し直す。失敗は err に 1 行出すだけ。
pub fn hook_stop(r: &dyn Runner, input: &Value, err: &mut dyn Write) {
    let mut note = |msg: &str| {
        let _ = writeln!(err, "pjp mark hook stop (Orca): {msg}");
    };
    let Some(session) = input["session_id"].as_str().filter(|s| valid_session(s)) else {
        note("hook の JSON に session_id が無いので何もしない");
        return;
    };
    let Ok(Some(file)) = remembered(r, session) else {
        // panel を出していない会話 (控えが無い)
        return;
    };
    let Some(bin) = cc_pages(r) else {
        return;
    };
    if missing_seen(r, session, &bin) {
        // 前に panel のサブコマンドが無いと分かった cc-pages のまま (入れ替わるまで打たない)
        return;
    }
    let panel = match read_panel(&file) {
        Ok(p) => p,
        Err(e) => {
            note(&format!("{e}。何もしない"));
            return;
        }
    };
    let section = match Orca::new(r).and_then(|orca| work_section(r, &orca)) {
        Ok(s) => s,
        Err(e) => {
            note(&format!("進み具合の木を引けない ({e})。何もしない"));
            return;
        }
    };
    let Ok(updated) = updated_now(r) else {
        return;
    };
    match publish(
        r,
        session,
        &merge(panel, section, &updated),
        base_dir(&file),
    ) {
        Ok(Published::Url(_)) => {}
        Ok(Published::Missing(_)) => mark_missing(r, session, &bin),
        Err(e) => note(&format!("{e}")),
    }
}

/// 会話の session id: `--session` → `CLAUDE_CODE_SESSION_ID`。
fn session_id(r: &dyn Runner, given: Option<&str>) -> Result<String> {
    let id = given
        .map(str::to_owned)
        .or_else(|| r.env("CLAUDE_CODE_SESSION_ID"))
        .ok_or_else(|| {
            Error::config(
                "CLAUDE_CODE_SESSION_ID が無い (Claude Code の Bash・PowerShell の tool から打つか、--session <id> を渡す)",
            )
        })?;
    if valid_session(&id) {
        Ok(id)
    } else {
        Err(Error::config(format!(
            "session id に使えない字がある: {id}"
        )))
    }
}

/// session id は控えのファイルの名前になるので、英数字・`-`・`_` だけを受ける。
fn valid_session(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// panel.json を読む (BOM・UTF-16 も)。object でなければ Err。
fn read_panel(file: &Path) -> Result<Value> {
    let bytes = std::fs::read(file)
        .map_err(|e| Error::io(format!("{} を読めません", file.display()), &e))?;
    let v: Value = serde_json::from_str(&decode_text(&bytes)).map_err(|e| {
        Error::failure(format!(
            "{} を JSON として読めません ({e})。直してから打ち直す",
            file.display()
        ))
    })?;
    if !v.is_object() {
        return Err(Error::failure(format!(
            "{}: panel.json の頭は object にする",
            file.display()
        )));
    }
    if !(v["sections"].is_null() || v["sections"].is_array()) {
        return Err(Error::failure(format!(
            "{}: sections は配列にする",
            file.display()
        )));
    }
    Ok(v)
}

fn base_dir(file: &Path) -> &Path {
    file.parent().unwrap_or(file)
}

// ---- 控え (`<state>/orca-panel/<session id>.json`) ----

fn record_path(r: &dyn Runner, session: &str) -> Result<PathBuf> {
    Ok(r.state_dir()?
        .join("orca-panel")
        .join(format!("{session}.json")))
}

fn read_record(r: &dyn Runner, session: &str) -> Value {
    record_path(r, session)
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn write_record(r: &dyn Runner, session: &str, record: &Value) -> Result<()> {
    let p = record_path(r, session)?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::io(format!("{} を作れません", dir.display()), &e))?;
    }
    std::fs::write(&p, format!("{record:#}\n"))
        .map_err(|e| Error::io(format!("{} に書けません", p.display()), &e))
}

fn remember(r: &dyn Runner, session: &str, file: &Path) -> Result<()> {
    let mut rec = read_record(r, session);
    rec["file"] = Value::String(file.to_string_lossy().into_owned());
    // panel.json を出し直すたびに cc-pages を打ち直す (入れ替わったかもしれない)
    if let Some(m) = rec.as_object_mut() {
        m.remove("ccPagesMissing");
    }
    write_record(r, session, &rec)
}

fn remembered(r: &dyn Runner, session: &str) -> Result<Option<PathBuf>> {
    Ok(read_record(r, session)["file"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from))
}

fn forget(r: &dyn Runner, session: &str) -> Result<()> {
    let p = record_path(r, session)?;
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(format!("{} を消せません", p.display()), &e)),
    }
}

/// cc-pages の実行ファイルの印 (パスと更新の時刻)。入れ替わったら別の値になる。
fn binary_stamp(bin: &Path) -> String {
    let secs = std::fs::metadata(bin)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    format!("{}@{secs}", bin.display())
}

fn missing_seen(r: &dyn Runner, session: &str, bin: &Path) -> bool {
    read_record(r, session)["ccPagesMissing"].as_str() == Some(binary_stamp(bin).as_str())
}

fn mark_missing(r: &dyn Runner, session: &str, bin: &Path) {
    let mut rec = read_record(r, session);
    rec["ccPagesMissing"] = Value::String(binary_stamp(bin));
    let _ = write_record(r, session, &rec);
}

// ---- cc-pages ----

fn cc_pages(r: &dyn Runner) -> Option<PathBuf> {
    if r.windows() {
        r.which("cc-pages.exe").or_else(|| r.which("cc-pages"))
    } else {
        r.which("cc-pages")
    }
}

/// `cc-pages panel` の失敗のうち、サブコマンドが無い (古い cc-pages) ものか。
fn lacks_panel(stderr: &str) -> bool {
    stderr.contains("不明なサブコマンド") || stderr.contains("unknown subcommand")
}

fn run_cc_pages(r: &dyn Runner, args: &[&str], stdin: Option<Vec<u8>>) -> Result<Published> {
    let Some(bin) = cc_pages(r) else {
        return Ok(Published::Missing("cc-pages が PATH に無い".to_owned()));
    };
    let mut cmd = Cmd::new(&bin).args(args).timeout(TOOL_TIMEOUT);
    if let Some(data) = stdin {
        cmd = cmd.stdin_bytes(data);
    }
    let shown = format!("cc-pages {}", args.join(" "));
    let o = r
        .run(&cmd)
        .map_err(|e| Error::failure(format!("{shown} を打てません: {e}")))?;
    if o.timed_out {
        return Err(Error::failure(format!(
            "{shown} が {} 秒で返りません",
            TOOL_TIMEOUT.as_secs()
        )));
    }
    if o.success() {
        let url = o
            .stdout
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .map(str::to_owned);
        return Ok(Published::Url(url));
    }
    if lacks_panel(&o.stderr) {
        return Ok(Published::Missing(
            "cc-pages に panel のサブコマンドが無い (古い cc-pages)".to_owned(),
        ));
    }
    let why = o
        .stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("理由の出力なし")
        .to_owned();
    Err(Error::failure(format!("{shown} が落ちた: {why}")))
}

fn publish(r: &dyn Runner, session: &str, panel: &Value, base: &Path) -> Result<Published> {
    let base = base.to_string_lossy();
    run_cc_pages(
        r,
        &[
            "panel",
            "--session",
            session,
            "--stdin",
            "--base-dir",
            &base,
        ],
        Some(format!("{panel:#}\n").into_bytes()),
    )
}

fn clear_published(r: &dyn Runner, session: &str) -> Result<Published> {
    run_cc_pages(r, &["panel", "--session", session, "--clear"], None)
}

// ---- 合わせる ----

/// `MM/DD HH:MM` (JST)。
fn updated_now(r: &dyn Runner) -> Result<String> {
    let t = r.now()?.to_jst();
    Ok(format!(
        "{:02}/{:02} {:02}:{:02}",
        t.month, t.day, t.hour, t.minute
    ))
}

/// panel.json の type `work` の節を外し、木の節を type `qa` の節の後ろ (無ければ先頭) に置く。`updated` は今にする。
pub fn merge(mut panel: Value, section: Value, updated: &str) -> Value {
    let mut sections: Vec<Value> = panel["sections"].as_array().cloned().unwrap_or_default();
    sections.retain(|s| s["type"].as_str() != Some("work"));
    let at = sections
        .iter()
        .position(|s| s["type"].as_str() == Some("qa"))
        .map_or(0, |i| i + 1);
    sections.insert(at, section);
    panel["sections"] = Value::Array(sections);
    panel["updated"] = Value::String(updated.to_owned());
    if panel["version"].is_null() {
        panel["version"] = json!(1);
    }
    panel
}

// ---- 進み具合の木 ----

/// 木の節: 根にこの会話 (ハブ) の行、その下に子の Orca の worktree の行と、子に結んだ PR の行。
fn work_section(r: &dyn Runner, orca: &Orca<'_>) -> Result<Value> {
    let cur = orca.current()?;
    let cur_id = text(&cur, "id").unwrap_or_default().to_owned();
    let local = worktrees(orca, None)?;
    let mut remote: Vec<(String, Vec<Value>)> = Vec::new();
    let ledger = super::child::ledger_of(r, &cur)?;
    let mut rows_live = Vec::new();
    let mut rows_done = Vec::new();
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
        let (line, done) = child_row(r, orca, &row.letter, w, row.machine(), &row.name);
        if done {
            rows_done.push(line);
        } else {
            rows_live.push(line);
        }
    }
    // 控えに無い子 (Orca の画面で足した子の worktree)
    for w in local.iter().filter(|w| {
        w["parentWorktreeId"].as_str() == Some(cur_id.as_str())
            && w["id"]
                .as_str()
                .is_some_and(|id| !seen.iter().any(|s| s == id))
    }) {
        let (line, done) = child_row(r, orca, "", Some(w), None, "");
        if done {
            rows_done.push(line);
        } else {
            rows_live.push(line);
        }
    }
    let mut children = rows_live;
    children.extend(rows_done);
    children.extend(pr_rows(r, orca, &cur_id, None));
    let mut hub = Map::new();
    let name = text(&cur, "displayName").unwrap_or("この会話");
    let (id, title) = split_ticket(name);
    if let Some(id) = id {
        hub.insert("id".to_owned(), json!(id));
    }
    hub.insert("title".to_owned(), json!(title));
    hub.insert("who".to_owned(), json!("ハブ"));
    hub.insert("children".to_owned(), Value::Array(children));
    Ok(json!({
        "type": "work",
        "id": WORK_ID,
        "title": WORK_TITLE,
        "rows": [Value::Object(hub)],
    }))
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

/// 名前の頭のチケット (`TKT-n 主題`) を分ける。
fn split_ticket(name: &str) -> (Option<&str>, &str) {
    match crate::mark::ticket_of(name) {
        Some(t) => {
            let rest = name[t.len()..].trim();
            (Some(t), if rest.is_empty() { name } else { rest })
        }
        None => (None, name),
    }
}

/// 子の行と、済んだか。`w` は Orca の worktree (閉じた子は None)。
fn child_row(
    r: &dyn Runner,
    orca: &Orca<'_>,
    letter: &str,
    w: Option<&Value>,
    env: Option<&str>,
    label: &str,
) -> (Value, bool) {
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
    if let Some(id) = w.and_then(|w| text(w, "id")) {
        let prs = pr_rows(r, orca, id, env);
        if !prs.is_empty() {
            m.insert("children".to_owned(), Value::Array(prs));
        }
    }
    (Value::Object(m), done)
}

/// worktree に結んだ PR (`orca reference list` の type `pr`) の行。状態は gh で引く。
fn pr_rows(r: &dyn Runner, orca: &Orca<'_>, worktree: &str, env: Option<&str>) -> Vec<Value> {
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
        .map(|url| pr_row(r, url))
        .collect()
}

/// `https://github.com/<owner>/<repo>/pull/<n>` の `<repo>#<n>`。
fn pr_short(url: &str) -> String {
    let parts: Vec<&str> = url.trim_end_matches('/').rsplit('/').collect();
    match parts.as_slice() {
        [n, "pull", repo, ..] => format!("{repo}#{n}"),
        _ => url.to_owned(),
    }
}

fn pr_row(r: &dyn Runner, url: &str) -> Value {
    let mut m = Map::new();
    m.insert("kind".to_owned(), json!("pr"));
    m.insert("id".to_owned(), json!(pr_short(url)));
    m.insert("url".to_owned(), json!(url));
    match gh_pr(r, url) {
        Some(v) => {
            let title = text(&v, "title").unwrap_or_default();
            m.insert("title".to_owned(), json!(shorten(title, PR_TITLE_CHARS)));
            let state = match v["state"].as_str().unwrap_or_default() {
                "OPEN" if v["isDraft"] == true => "draft".to_owned(),
                s => s.to_lowercase(),
            };
            m.insert("state".to_owned(), json!(state));
            m.insert("ci".to_owned(), json!(ci_of(&v["statusCheckRollup"])));
        }
        None => {
            m.insert("title".to_owned(), json!(pr_short(url)));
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
                .timeout(TOOL_TIMEOUT),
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
