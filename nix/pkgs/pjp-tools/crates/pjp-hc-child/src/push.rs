//! ハブの panel の正本 (ハブの会話が書く `<scratchpad>/hub-panel/panel.json`) を、出し先ごとに変えて出す (dotfiles-private の spec
//! `2026-12-20-hub-panel-push-design.md`)。明示に出す形 ([`mark_hc`]・[`mark_orca`]。いつも出す) と、ターンの終わりに出し直す形
//! ([`hook_hc`]・[`hook_orca`]。前に出した中身と同じ出し先には出さない。失敗しても止めない) がある。
//!
//! 1. 正本を読んで確かめる (`pjp hub panel check` と同じ検査。crate `pjp-panel-schema`)。JSON として読めない・誤りがあれば、どこにも出さずに
//!    終了コード 1 (警告は出して進む)
//! 2. 進み具合の木に、道具が機械で引ける子と PR のうち木に無い行を足す ([`tree`]。材料は Orca なら Orca の worktree、hc なら子の控え)。
//!    `updated` を今 (JST の `MM/DD HH:MM`) にし、`version` が無ければ 1 にする
//! 3. 出し先ごとに図の参照を直して出す ([`figures`]):
//!    - herdr-app の panel (hc の端末で panel を使えるとき): 写し `<正本のフォルダ>/herdr-app/panel.json` を書く (mod は写しを読む)。
//!      図は herdr-app の home の `pjp-hub-panel-media/push/<正本の鍵>/` へ写す
//!    - cc-pages (session id があるとき): `cc-pages panel --session <id> --stdin --base-dir <正本のフォルダ>` ([`ccpages`])
//!    - チケット Q&A 同期 (`pjp.ticket` と `pjp-skills` があり `qa` 節に 1 件以上あり差分があるとき):
//!      `pjp-skills ticket panel-qa <TICKET_ID> <正本>` ([`ticket_qa`]。追記専用で、失敗しても写し更新や終了コードを失敗にしない)
//! 4. 正本ごとの控え ([`record`]) に、出し先ごとの指紋・Q&A 同期の指紋・`panel` の無い cc-pages や `panel-qa` の無い pjp-skills の印・
//!    正本の木に出た子と PR (`seen`) を残す
//!
//! hook は指紋の同じ出し先に出し直さず、どう失敗しても 0 で終える (呼ぶ側の決まり)。正本を書き換えるのは、明示に出す形 ([`mark_hc`]) が、
//! ユーザーが × を付けた節と Q&A・メモの項目を外すときだけ ([`settle_marks`]。印だけでは書き換えず、ハブが書いて出すときに外す。hook は
//! 書き換えない)。

pub mod ccpages;
pub mod figures;
pub mod mq;
pub mod record;
pub mod ticket_qa;
pub mod tree;

#[cfg(test)]
mod tests;

use std::io::Write;
use std::path::{Path, PathBuf};

use pjp_core::herdr::{
    PANEL_MEDIA, panel_blocker, panel_copy_of, panel_lock_file, panel_mark_file,
};
use pjp_core::lock::lock_exclusive;
use pjp_core::text::{decode_text, decode_text_exact, write_atomic};
use pjp_core::{Error, Result, exit};
use pjp_panel_schema::{Level, check_text, marks};
use serde_json::{Value, json};

use crate::hc::{Hc, Runner, label_of};
use crate::mark::panel::Kids;
use crate::mark::{LABEL_PANEL, LABEL_TICKET};
use ccpages::Published;
use record::Record;

/// `pjp mark panel` の、label を付けずに出す flag (`pjp hub panel open` が打つ形。pjp-hc-hub の `panel_push` の試験が同じ字かを見る)。
pub const NO_LABEL: &str = "--no-label";

/// 控えの出し先の名前。
const HERDR: &str = "herdr";
const CC_PAGES: &str = "ccPages";

/// herdr-app の panel の写しを書くか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum App {
    /// 書く (herdr-app の home)。
    Write(PathBuf),
    /// 書かない (わけを出力に出す)。
    Skip(String),
    /// 書かない (Orca の会話など、herdr-app の panel の無い会話。出力にも出さない)。
    Off,
}

/// どこへどう出すか。
#[derive(Debug, Clone)]
pub struct Plan {
    pub app: App,
    /// 前の形の図 (herdr-app の home の図のフォルダ・`mods/`) を探す herdr-app の home。
    pub home: Option<PathBuf>,
    /// cc-pages の session id (無ければ、出さないわけ)。
    pub session: std::result::Result<String, String>,
    /// 進み具合の木の材料 (None は木を足さない)。
    pub tree: Option<tree::Material>,
    /// hc 端末の `pjp.ticket` の値 (空なら None。Orca 等でチケット label が無いときは None)。
    pub ticket: Option<String>,
    /// `pjp mq` の自動注入 (`mq-auto`) に使う、この会話の端末・チケットの文脈。
    pub mq: mq::MqContext,
}

fn read_bytes(source: &Path) -> Result<Vec<u8>> {
    std::fs::read(source).map_err(|e| Error::io(format!("{} を読めません", source.display()), &e))
}

/// 正本を読んで確かめる ([`check_bytes`])。
pub fn read_source(source: &Path, out: &mut dyn Write) -> Result<Option<Value>> {
    check_bytes(source, &read_bytes(source)?, out)
}

/// 正本の中身を確かめる (`pjp hub panel check` と同じ検査)。誤りと警告の行を `out` に出し、誤りがあれば「出さない」の行も出して None。
fn check_bytes(source: &Path, bytes: &[u8], out: &mut dyn Write) -> Result<Option<Value>> {
    let text = decode_text(bytes);
    let problems = check_text(&text);
    for p in &problems {
        let _ = writeln!(out, "{p}");
    }
    let errors = problems.iter().filter(|p| p.level == Level::Error).count();
    if errors > 0 {
        let _ = writeln!(
            out,
            "出さない: {} に誤りが {errors} 件 (直して打ち直す。pjp-hc-hub の references/panel.md の「欄」と「panel.json を壊さない」)",
            source.display()
        );
        return Ok(None);
    }
    serde_json::from_str(&text).map(Some).map_err(|e| {
        Error::failure(format!(
            "{} を JSON として読めません ({e})",
            source.display()
        ))
    })
}

/// 明示に出す前に、ペインでユーザーが付けた印 (写しの隣のファイル) を正本に当て、出す中身を返す (正本に誤りがあれば None)。`before` は先に
/// 確かめた正本。
///
/// - 押したが送っていない段の answer を知らせる。写しから木が消えると mod が印を片付けて、もう引けないので、× を外す前に出す
/// - × の付いた節と Q&A・メモの項目を外し、正本も書き直す。書き直せなければ、出す中身からも外さない (写しから id が消えると mod が × の印を
///   片付け、次に出したときに、外したはずの節が戻る)
///
/// 正本は、書き換えの鍵 ([`panel_lock_file`]) を持って読み直す。先に確かめてからここまでに木の材料を引く間 (hc を打つので数秒かかりうる) が
/// あり、並べて打った `pjp hub panel qa`・`memo` の書いた項目を、前の中身で上書きしないため。
fn settle_marks(
    source: &Path,
    before: (Vec<u8>, Value),
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Option<Value>> {
    let lock = lock_exclusive(&panel_lock_file(source));
    let bytes = read_bytes(source)?;
    let panel = if bytes == before.0 {
        before.1
    } else {
        match check_bytes(source, &bytes, out)? {
            Some(p) => p,
            None => return Ok(None),
        }
    };
    let copy = panel_copy_of(source);
    let read = |p: &Path| -> Option<Value> {
        serde_json::from_str(&decode_text(&std::fs::read(p).ok()?)).ok()
    };
    if let Some(steps) = read(&panel_mark_file(&copy, "steps")) {
        for a in marks::pending(&panel, read(&copy).as_ref(), &steps) {
            let _ = writeln!(out, "押したが送っていない段: {a}");
        }
    }
    let Some(dismiss) = read(&panel_mark_file(&copy, "dismiss")) else {
        return Ok(Some(panel));
    };
    let mut swept = panel.clone();
    let removed = marks::remove_dismissed(&mut swept, &marks::dismissed_ids(&dismiss));
    if removed.is_empty() {
        return Ok(Some(panel));
    }
    let mut text = serde_json::to_string_pretty(&swept).unwrap_or_else(|_| swept.to_string());
    text.push('\n');
    let wrote = match &lock {
        Err(e) => Err(e.to_string()),
        Ok(_) if decode_text_exact(&bytes).is_none() => Err("UTF-8 でない字がある".to_owned()),
        // 鍵を取らない書き手 (ハブの会話の Write・Edit) が、読んだ後に書き換えた
        Ok(_) if std::fs::read(source).ok().as_ref() != Some(&bytes) => {
            Err("読んだ後に書き換わった".to_owned())
        }
        Ok(_) => write_atomic(source, &text).map_err(|e| e.to_string()),
    };
    let names = removed.join("・");
    match wrote {
        Ok(()) => {
            let _ = writeln!(
                out,
                "× で外した: {names} (正本を書き直した。次に直す前に読み直す)"
            );
            Ok(Some(swept))
        }
        Err(e) => {
            let _ = writeln!(
                err,
                "note: × の付いた {names} を正本から外せない ({e})。外さずに出す (次に出すときに、また外す)"
            );
            Ok(Some(panel))
        }
    }
}

/// 確かめた正本 `panel` を出す。`force` が false (hook) なら、前に出した中身と指紋の同じ出し先には出さない。終了コード (出し先の失敗は 1)。
pub fn publish(
    r: &dyn Runner,
    source: &Path,
    mut panel: Value,
    plan: &Plan,
    force: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    let dir = source.parent().unwrap_or(source);
    let key = figures::source_key(source, r.windows());
    let mut rec = Record::load(r, &key);
    let loaded = rec.clone();
    rec.set_file(&source.to_string_lossy());

    let app_on = matches!(plan.app, App::Write(_));
    let cc_bin = plan.session.as_ref().ok().and_then(|_| ccpages::bin(r));
    let cc_on = cc_bin.as_ref().is_some_and(|b| {
        force || rec.cc_pages_missing() != Some(ccpages::binary_stamp(b).as_str())
    });
    let qa_shim = plan.ticket.as_ref().and_then(|_| r.extras_shim());
    let qa_has_items = ticket_qa::has_items(&panel);
    let qa_on = qa_has_items
        && qa_shim.as_ref().is_some_and(|s| {
            force || rec.qa_sync_missing() != Some(ccpages::binary_stamp(s).as_str())
        });
    if !app_on && !cc_on && !qa_on {
        // 出し先が無い (木の PR の状態を gh で引かない)
        if let App::Skip(why) = &plan.app {
            let _ = writeln!(out, "herdr-app: 出さない ({why})");
        }
        match (&plan.session, &cc_bin) {
            (Err(why), _) => {
                let _ = writeln!(err, "note: cc-pages には出さない ({why})");
            }
            (Ok(_), None) => {
                let _ = writeln!(err, "note: cc-pages が PATH に無い。cc-pages には出さない");
            }
            (Ok(_), Some(_)) => {}
        }
        if rec != loaded
            && let Err(e) = rec.save(r, &key)
        {
            let _ = writeln!(err, "note: 正本の控えを書けない ({e})");
        }
        return Ok(exit::OK);
    }
    if (app_on || cc_on)
        && let Some(mat) = &plan.tree
    {
        let mut mat = mat.clone();
        if mat.hub.get("title").is_none() {
            let topic = topic(
                panel["title"].as_str().unwrap_or_default(),
                mat.hub.get("id").and_then(Value::as_str),
            );
            mat.hub.insert("title".to_owned(), json!(topic));
        }
        let mut seen = rec.seen();
        let (grafted, added) = tree::graft(panel, &mat, &mut seen, &mut |p| tree::pr_row(r, p));
        panel = grafted;
        rec.set_seen(&seen);
        for a in &added {
            let _ = writeln!(out, "木に足した: {a}");
        }
    }
    if panel.get("version").is_none_or(Value::is_null) {
        panel["version"] = json!(1);
    }
    let t = r.now()?.to_jst();
    panel["updated"] = json!(format!(
        "{:02}/{:02} {:02}:{:02}",
        t.month, t.day, t.hour, t.minute
    ));
    let at = t.iso_minutes();

    let figs = figures::load(&panel, dir, plan.home.as_deref());
    for f in &figs {
        if let Some(p) = &f.problem {
            let _ = writeln!(out, "図: {p}");
        }
    }
    let mut code = exit::OK;

    match &plan.app {
        App::Write(home) => {
            let app_panel = mq::inject(r, &panel, &plan.mq);
            let app_fp = fingerprint(&app_panel, &figs);
            let copy = panel_copy_of(source);
            let same = rec.fingerprint(HERDR).is_some_and(|(f, _)| f == app_fp) && copy.is_file();
            if !force && same {
                let _ = writeln!(out, "herdr-app: 変わっていない ({})", copy.display());
            } else {
                match write_app(&app_panel, &figs, home, &key, &copy) {
                    Ok((wrote, n)) => {
                        rec.set_sent(HERDR, &app_fp, &at, None);
                        let what = if wrote {
                            "写した"
                        } else {
                            "写した (中身は前と同じ)"
                        };
                        let _ = writeln!(out, "herdr-app: {} に{what} (図 {n})", copy.display());
                    }
                    Err(e) => {
                        let _ = writeln!(err, "!! herdr-app の写しを書けない: {e}");
                        code = exit::FAILURE;
                    }
                }
            }
        }
        App::Skip(why) => {
            let _ = writeln!(out, "herdr-app: 出さない ({why})");
        }
        App::Off => {}
    }

    let mut url = None;
    match &plan.session {
        Err(why) => {
            let _ = writeln!(err, "note: cc-pages には出さない ({why})");
        }
        Ok(session) => match ccpages::bin(r) {
            None => {
                let _ = writeln!(err, "note: cc-pages が PATH に無い。cc-pages には出さない");
            }
            Some(bin) => {
                let stamp = ccpages::binary_stamp(&bin);
                let cc_panel = mq::inject_markdown(r, &panel, &plan.mq);
                let cc_fp = fingerprint(&cc_panel, &figs);
                let same = rec
                    .fingerprint(CC_PAGES)
                    .is_some_and(|(f, s)| f == cc_fp && s == Some(session.as_str()));
                if !force && rec.cc_pages_missing() == Some(stamp.as_str()) {
                    // 前に panel のサブコマンドが無いと分かった cc-pages のまま (入れ替わるまで打たない)
                } else if !force && same {
                    let _ = writeln!(out, "cc-pages: 変わっていない (session {session})");
                } else {
                    let cc = figures::to_cc(&cc_panel, &figs);
                    match ccpages::publish(r, session, &cc, dir) {
                        Ok(Published::Url(u)) => {
                            rec.set_sent(CC_PAGES, &cc_fp, &at, Some(session));
                            rec.set_cc_pages_missing(None);
                            let _ = writeln!(out, "cc-pages: 出した (session {session})");
                            url = u;
                        }
                        Ok(Published::Missing(why)) => {
                            rec.set_cc_pages_missing(Some(&stamp));
                            let _ = writeln!(err, "note: {why}。cc-pages には出さない");
                        }
                        Err(e) => {
                            let _ = writeln!(err, "!! {e}");
                            code = exit::FAILURE;
                        }
                    }
                }
            }
        },
    }
    if let (Some(ticket), Some(shim)) = (&plan.ticket, &qa_shim)
        && qa_has_items
    {
        let stamp = ccpages::binary_stamp(shim);
        let qa_fp = ticket_qa::fingerprint(&panel, &figs);
        let same = rec
            .qa_ticket()
            .is_some_and(|(f, t)| f == qa_fp && t == ticket.as_str());
        if !force && rec.qa_sync_missing() == Some(stamp.as_str()) {
            // 前に panel-qa に未対応と分かった pjp-skills のまま (入れ替わるまで hook からは打たない)
        } else if !same {
            let timeout = if force {
                ticket_qa::PUSH_TIMEOUT
            } else {
                ticket_qa::HOOK_TIMEOUT
            };
            match ticket_qa::sync(r, shim, ticket, source, timeout) {
                Ok(ticket_qa::Synced::Ok(summary)) => {
                    rec.set_qa_ticket(&qa_fp, &at, ticket);
                    rec.set_qa_sync_missing(None);
                    let _ = writeln!(out, "ticket-qa: {summary}");
                }
                Ok(ticket_qa::Synced::Missing(why)) => {
                    rec.set_qa_sync_missing(Some(&stamp));
                    let _ = writeln!(err, "note: {why}。Q&A はチケットへ同期しない");
                }
                Err(e) => {
                    let _ = writeln!(err, "!! ticket-qa: {e} (次回 push で再送)");
                }
            }
        }
    }
    // 変わったときだけ書く (hook は毎ターン打つ)
    if rec != loaded
        && let Err(e) = rec.save(r, &key)
    {
        let _ = writeln!(err, "note: 正本の控えを書けない ({e})");
    }
    if let Some(u) = url {
        let _ = writeln!(out, "{u}");
    }
    Ok(code)
}

/// 出し直すかを決める指紋 (出す中身から `updated` を除いた JSON と、図の中身の指紋)。
fn fingerprint(panel: &Value, figs: &[figures::Figure]) -> String {
    let mut v = panel.clone();
    if let Some(m) = v.as_object_mut() {
        m.remove("updated");
    }
    let text = format!("{v}\n{}", figures::digest(figs));
    figures::hex(figures::fnv64(text.as_bytes()))
}

/// herdr-app の写しを書く (図を写してから写しを書き、写しの指さない図をフォルダから消す)。(書いたか, 写しの指す図の数)。
fn write_app(
    panel: &Value,
    figs: &[figures::Figure],
    home: &Path,
    key: &str,
    copy: &Path,
) -> Result<(bool, usize)> {
    let media = home.join(PANEL_MEDIA);
    let (v, names) = figures::to_app(panel, figs, &media, key)?;
    let mut text = serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string());
    text.push('\n');
    let wrote = figures::write_if_changed(copy, &text)?;
    figures::prune(&figures::folder(&media, key), &names);
    Ok((wrote, names.len()))
}

/// 根の行の題: panel の title から頭のチケットを除いたもの (空なら `この会話`)。
fn topic(title: &str, ticket: Option<&str>) -> String {
    let t = title.trim();
    let t = ticket
        .and_then(|id| t.strip_prefix(id))
        .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
        .map_or(t, str::trim);
    if t.is_empty() {
        "この会話".to_owned()
    } else {
        t.to_owned()
    }
}

/// hc の端末の会話の Plan。herdr-app の panel を使えれば写しを書き、木の材料は端末 `id` (この会話) の子の控え (`term` が None なら木を
/// 足さない。`ask_hc` が false なら、子のチケットは控えのファイルにあるものだけ。hook は木の漏れの比べの後に打つので、hc を打ち直さない)。
pub fn plan_hc(
    r: &dyn Runner,
    id: &str,
    term: Option<&Value>,
    session: std::result::Result<String, String>,
    ask_hc: bool,
    note: &mut dyn FnMut(&str),
) -> Plan {
    let home = r.herdr_app_home();
    let app = match panel_blocker(
        home.as_deref(),
        &|name| r.which(name).is_some(),
        r.windows(),
    ) {
        None => home.clone().map_or_else(
            || App::Skip("herdr-app の home が分からない".to_owned()),
            App::Write,
        ),
        Some(why) => App::Skip(why),
    };
    // 出し先が無ければ、木の材料も引かない
    let any = matches!(app, App::Write(_)) || (session.is_ok() && ccpages::bin(r).is_some());
    let ticket = term
        .and_then(|t| label_of(t, LABEL_TICKET))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let mut mq = mq::MqContext::for_terminal(id, ticket.as_deref());
    let tree = term.filter(|_| any).and_then(|term| {
        Kids::gather(r, id, term, note, ask_hc).map(|k| {
            k.save(note);
            for row in &k.live {
                mq.add_terminal(&row.terminal);
            }
            for t in k.tickets.values() {
                mq.add_ticket(t);
            }
            k.material(label_of(term, LABEL_TICKET))
        })
    });
    Plan {
        app,
        home,
        session,
        tree,
        ticket,
        mq,
    }
}

/// 正本 `source` を出す会話の session id ([`ccpages::session_id`]) を、出さないわけつきで。使えない字は Err。
fn session_of(
    r: &dyn Runner,
    given: Option<&str>,
    source: Option<&Path>,
) -> Result<std::result::Result<String, String>> {
    Ok(ccpages::session_id(r, given, source)?.ok_or_else(|| {
        "session id が無い (Claude Code・Codex CLI・Antigravity の会話の tool から打つか、--session <id> を渡す)"
            .to_owned()
    }))
}

/// 正本のパスを確かめる (絶対パス・制御文字が無い・ファイルがある)。
fn check_source(path: &str) -> Result<PathBuf> {
    let trimmed = path.trim();
    if trimmed.chars().any(char::is_control) {
        return Err(Error::config("パスに改行などの制御文字を入れない"));
    }
    let p = PathBuf::from(trimmed);
    if !p.is_absolute() {
        return Err(Error::config(format!(
            "panel.json は絶対パスで渡す: {trimmed}"
        )));
    }
    if !p.is_file() {
        return Err(Error::config(format!(
            "panel.json がありません: {trimmed} (先に panel.json を書いてから打つ)"
        )));
    }
    Ok(p)
}

/// `pjp mark panel '<正本>' [--terminal <t>] [--session <id>] [--no-label]` (hc の端末): 端末 `target` に label `pjp.panel` (正本) を
/// 付けて (同じなら付け直さない。`label` が false なら付けない) から出す。`label` が false なのは `pjp hub panel open` が打つ形で、label は
/// open がまとめのペインを開けた後に付ける (割るのに失敗したら付けない)。前の形のペインの知らせも出さない (open が開き直す)。
#[allow(clippy::too_many_arguments)]
pub fn mark_hc(
    r: &dyn Runner,
    hc: &Hc<'_>,
    target: &str,
    path: &str,
    session: Option<&str>,
    label: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    let source = check_source(path)?;
    let session = session_of(r, session, Some(&source))?;
    let shown = source.to_string_lossy().into_owned();
    let term = hc.get(target)?;
    if label
        && term
            .as_ref()
            .and_then(|t| label_of(t, LABEL_PANEL))
            .map(str::trim)
            != Some(shown.as_str())
    {
        hc.label(target, &[format!("{LABEL_PANEL}={shown}")])?;
        let _ = writeln!(out, "{target}: label {LABEL_PANEL}={shown} を付けた");
    }
    let this = r.env("HC_TERMINAL_ID");
    let mut note = |msg: &str| {
        let _ = writeln!(err, "note: {msg}");
    };
    let bytes = read_bytes(&source)?;
    let Some(panel) = check_bytes(&source, &bytes, out)? else {
        return Ok(exit::FAILURE);
    };
    // 木の材料は、この会話 (この端末) の子の控え (ほかの端末の label を付けたときは木を足さない)
    let own = this.as_deref() == Some(target);
    let plan = plan_hc(
        r,
        target,
        term.as_ref().filter(|_| own),
        session,
        true,
        &mut note,
    );
    if label {
        old_form_note(&source, err);
    }
    let Some(panel) = settle_marks(&source, (bytes, panel), out, err)? else {
        return Ok(exit::FAILURE);
    };
    publish(r, &source, panel, &plan, true, out, err)
}

/// 前の形 (mod が正本を直に読むペイン) で開いた会話なら、開き直しを勧める (控え `hub-panel-panes.json` の file が正本のとき)。
fn old_form_note(source: &Path, err: &mut dyn Write) {
    let Some(panes) = source
        .parent()
        .and_then(Path::parent)
        .map(|s| s.join("hub-panel-panes.json"))
    else {
        return;
    };
    let file = std::fs::read(&panes)
        .ok()
        .and_then(|b| serde_json::from_str::<Value>(&decode_text(&b)).ok())
        .and_then(|v| v["file"].as_str().map(str::to_owned));
    if file
        .is_some_and(|f| pjp_core::paths::same_path(&f, &source.to_string_lossy(), cfg!(windows)))
    {
        let _ = writeln!(
            err,
            "note: panel のまとめのペインは前の形 (正本を直に読む)。fig/ の図はそのペインに出ない。pjp hub panel open --scratchpad '<scratchpad>' で写しのペインに開き直す"
        );
    }
}

/// `pjp mark panel --clear [--terminal <t>] [--session <id>]` (hc の端末): label を外し、cc-pages の panel を消す。
pub fn clear_hc(
    r: &dyn Runner,
    hc: &Hc<'_>,
    target: &str,
    session: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    hc.label(target, &[format!("{LABEL_PANEL}=")])?;
    let _ = writeln!(out, "{target}: label {LABEL_PANEL} を外した");
    if let Some(session) = ccpages::session_id(r, session, None)? {
        clear_cc_pages(r, &session, out, err)?;
    }
    Ok(exit::OK)
}

fn clear_cc_pages(
    r: &dyn Runner,
    session: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<()> {
    match ccpages::clear(r, session)? {
        Published::Url(_) => {
            let _ = writeln!(out, "cc-pages の panel を消した (session {session})");
        }
        Published::Missing(why) => {
            let _ = writeln!(err, "note: {why}。cc-pages の panel は消していない");
        }
    }
    Ok(())
}

// ---- Orca ----

/// Orca の session ごとの控え (`<state>/orca-panel/<session id>.json`。`file` に正本)。Orca の hook が session id (か、その代わりの鍵
/// [`crate::orca::fallback_sessions`]) から正本を引く。
fn orca_record(r: &dyn Runner, session: &str) -> Result<PathBuf> {
    Ok(r.state_dir()?
        .join("orca-panel")
        .join(format!("{session}.json")))
}

fn orca_remembered(r: &dyn Runner, session: &str) -> Option<PathBuf> {
    let p = orca_record(r, session).ok()?;
    let v: Value = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
    v["file"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn orca_remember(r: &dyn Runner, session: &str, file: &Path) -> Result<()> {
    let p = orca_record(r, session)?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::io(format!("{} を作れません", dir.display()), &e))?;
    }
    let v = json!({"file": file.to_string_lossy()});
    std::fs::write(&p, format!("{v:#}\n"))
        .map_err(|e| Error::io(format!("{} に書けません", p.display()), &e))
}

fn orca_forget(r: &dyn Runner, session: &str) -> Result<()> {
    let p = orca_record(r, session)?;
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(format!("{} を消せません", p.display()), &e)),
    }
}

/// Orca の会話の Plan (herdr-app の panel は無い。木の材料と `pjp mq` の文脈は Orca の worktree から引く)。
fn plan_orca(r: &dyn Runner, session: std::result::Result<String, String>) -> Result<Plan> {
    let orca = crate::orca::Orca::new(r)?;
    let (tree, mq) = crate::orca::panel::gather(r, &orca)?;
    Ok(Plan {
        app: App::Off,
        home: r.herdr_app_home(),
        session,
        tree: Some(tree),
        ticket: None,
        mq,
    })
}

/// `pjp mark panel '<正本>' [--session <id>]`・`pjp mark panel --clear [--session <id>]` (Orca の会話)。
pub fn mark_orca(
    r: &dyn Runner,
    positionals: &[String],
    clear: bool,
    session: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    if clear {
        if !positionals.is_empty() {
            return Err(Error::config("--clear にパスは渡さない"));
        }
        let Ok(session) = session_of(r, session, None)? else {
            let _ = writeln!(err, "note: session id が無いので、消すものが無い");
            return Ok(exit::OK);
        };
        orca_forget(r, &session)?;
        let _ = writeln!(out, "panel の控えを消した (session {session})");
        clear_cc_pages(r, &session, out, err)?;
        return Ok(exit::OK);
    }
    let [path] = positionals else {
        return Err(Error::config(
            "panel.json の絶対パスを 1 つ渡す (pjp mark panel '<panel.json の絶対パス>')",
        ));
    };
    let source = check_source(path)?;
    let session = session_of(r, session, Some(&source))?;
    let Some(panel) = read_source(&source, out)? else {
        return Ok(exit::FAILURE);
    };
    let session = match session {
        Ok(s) => s,
        Err(why) => {
            // Orca の会話の出し先は cc-pages だけ
            let _ = writeln!(err, "note: cc-pages には出さない ({why})。panel は出さない");
            return Ok(exit::OK);
        }
    };
    orca_remember(r, &session, &source)?;
    let plan = match plan_orca(r, Ok(session.clone())) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(
                err,
                "warning: 進み具合の木を引けない ({e})。panel.json の中身だけで出す"
            );
            let mut mq = mq::MqContext::default();
            if let Some(handle) = crate::orca::terminal_handle(r) {
                mq.add_terminal(&handle);
            }
            Plan {
                app: App::Off,
                home: r.herdr_app_home(),
                session: Ok(session),
                tree: None,
                ticket: None,
                mq,
            }
        }
    };
    publish(r, &source, panel, &plan, true, out, err)
}

// ---- hook ----

/// `pjp mark hook stop` (hc の端末): label `pjp.panel` の正本を、前に出した時から変わった出し先にだけ出し直す。誤りのある正本は出さない
/// (欄の検査の知らせに任せる)。失敗は note に 1 行。`session` は hook の入力の会話の id。
pub fn hook_hc(
    r: &dyn Runner,
    id: &str,
    term: &Value,
    session: Option<&str>,
    note: &mut dyn FnMut(&str),
) {
    let Some(path) = label_of(term, LABEL_PANEL)
        .map(str::trim)
        .filter(|p| !p.is_empty())
    else {
        return;
    };
    let source = PathBuf::from(path);
    if !source.is_file() {
        return;
    }
    let session = match session.filter(|s| ccpages::valid_session(s)) {
        Some(s) => Ok(s.to_owned()),
        None => Err("session id が無い".to_owned()),
    };
    // 誤りのある正本は出さない (欄の検査の知らせ (mark/panel.rs の on_stop_check) に任せる)
    let Ok(Some(panel)) = read_source(&source, &mut std::io::sink()) else {
        return;
    };
    let plan = plan_hc(r, id, Some(term), session, false, note);
    rerun(r, &source, panel, &plan, note);
}

/// `pjp mark hook stop` (Orca の会話): 控えのある会話だけ、正本を出し直す (木は毎回引き直し、変わっていれば出す)。`session` は hook の入力の
/// 会話の id。その控えが無ければ、Orca の値から作る鍵の控えを引く ([`mark_orca`] が会話の id を引けずに、その鍵で出した会話)。出し直す先は、
/// 控えの当たった鍵の会話のトップ (前に出して、ユーザーが開いているページ)。
pub fn hook_orca(r: &dyn Runner, session: Option<&str>, err: &mut dyn Write) {
    let mut note = |msg: &str| {
        let _ = writeln!(err, "pjp mark hook stop (Orca): {msg}");
    };
    let Some((session, source)) = session
        .filter(|s| ccpages::valid_session(s))
        .map(str::to_owned)
        .into_iter()
        .chain(crate::orca::fallback_sessions(r))
        .find_map(|s| orca_remembered(r, &s).map(|source| (s, source)))
    else {
        // panel を出していない会話 (控えが無い)
        return;
    };
    let panel = match read_source(&source, &mut std::io::sink()) {
        Ok(Some(p)) => p,
        Ok(None) => {
            note(&format!(
                "{} に誤りがあるので出し直さない",
                source.display()
            ));
            return;
        }
        Err(e) => {
            note(&format!("{e}。何もしない"));
            return;
        }
    };
    let Some(bin) = ccpages::bin(r) else {
        return;
    };
    let key = figures::source_key(&source, r.windows());
    if Record::load(r, &key).cc_pages_missing() == Some(ccpages::binary_stamp(&bin).as_str()) {
        // 前に panel のサブコマンドが無いと分かった cc-pages のまま (入れ替わるまで、orca と gh も引かない)
        return;
    }
    let plan = match plan_orca(r, Ok(session)) {
        Ok(p) => p,
        Err(e) => {
            note(&format!("進み具合の木を引けない ({e})。何もしない"));
            return;
        }
    };
    rerun(r, &source, panel, &plan, &mut note);
}

/// hook の出し直し (出力は捨て、失敗だけを note に 1 行)。
fn rerun(r: &dyn Runner, source: &Path, panel: Value, plan: &Plan, note: &mut dyn FnMut(&str)) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    match publish(r, source, panel, plan, false, &mut out, &mut err) {
        Ok(code) if code == exit::OK => {
            let err_text = String::from_utf8_lossy(&err);
            for line in err_text.lines().filter(|l| l.starts_with("!! ")) {
                note(line);
            }
        }
        Ok(_) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&err),
                String::from_utf8_lossy(&out)
            );
            let line = text
                .lines()
                .find(|l| l.starts_with("!!") || l.starts_with("出さない"))
                .unwrap_or("出せなかった");
            note(&format!("panel を出し直せない: {line}"));
        }
        Err(e) => note(&format!("panel を出し直せない: {e}")),
    }
}
