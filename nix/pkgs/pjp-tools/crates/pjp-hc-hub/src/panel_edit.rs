//! `pjp hub panel qa|memo --scratchpad DIR …`: 正本 (`DIR/hub-panel/panel.json`) の Q&A かメモの節に項目を足し (書き換え) て、出す。ハブの
//! 会話がユーザーの問いに答える・会話の中で出た保存先や URL を残すたびに打つ手を、字を書き写さずに 1 手でする。
//!
//! 1. 正本を読んで確かめる (`pjp hub panel check` と同じ検査)。誤りがあれば何も書かない: 形の崩れた節 (配列がほどけた `sections`・`items`) に
//!    足すと、前の中身を空にして書き戻してしまう。UTF-8 (か BOM のある UTF-16) として読めないときも書かない
//! 2. ユーザーが × を付けた節と項目を外す (写しの隣の消す印。crate `pjp-panel-schema` の `marks`)。外すと見えなくなる、押したが送っていない段の
//!    answer は先に出す
//! 3. 項目を足す ([`add_qa`]・[`add_memo`])・答えを書き換える ([`update_qa`])・追いの問いを書き足す ([`append_qa`])。節が無ければ作る
//!    (Q&A は一番上、メモは進み具合の木のすぐ下)。id は使ったことの無いもの (正本・消す印・mod の開け閉めの覚え `panel.view.json` に
//!    無いもの) にする (mod は開け閉めと × を id で覚えるので、使った id に戻すと前の閉じた形が戻る)
//! 4. `updated` を今にして正本を書き直し、出す ([`crate::panel_push`])。読んでから書くまでは鍵 ([`panel_lock_file`]) を持ち、並べて打った
//!    道具どうしが互いの項目を消さないようにする。鍵を取らない書き手 (ハブの会話の Write・Edit) が間に書いていれば、読み直してやり直す

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use pjp_core::herdr::{panel_lock_file, panel_mark_file};
use pjp_core::lock::lock_exclusive;
use pjp_core::text::{decode_text, decode_text_exact, write_atomic};
use pjp_core::time::JstDateTime;
use pjp_core::{Error, Result, exit, paths};
use pjp_panel_schema::{Level, check_text, figures, marks};
use serde_json::{Map, Value, json};

use crate::git::Git;
use crate::panel::{Files, check_scratchpad};
use crate::panel_push::{self, PushOptions};

/// 項目の本文 (markdown) の渡し方。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    /// ファイル (`--a-file`・`--detail-file`)。
    File(PathBuf),
    /// 標準入力 (`-`)。
    Stdin,
    /// 調べている (`--checking`): 何を調べているかの 1 文。
    Checking(String),
}

/// `pjp hub panel qa` ですること。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QaEdit {
    /// 新しい項目を足す。
    Add { q: String, a: Text },
    /// 項目の答えを書き換える (「調べている」の項目に答えを書くとき。書き足した追いの問いは残す)。
    Update { id: String, a: Text },
    /// 項目に追いの問いと答えを書き足す。
    Append { id: String, q: String, a: Text },
}

/// `pjp hub panel qa` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QaOptions {
    pub scratchpad: PathBuf,
    pub edit: QaEdit,
}

/// `pjp hub panel memo` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoOptions {
    pub scratchpad: PathBuf,
    pub label: String,
    pub value: Option<String>,
    pub detail: Option<Text>,
    pub parent: Option<String>,
}

/// 追いの問いの塊の頭。
const FOLLOW_UP: &str = "- **追いの問い (";
/// 調べている項目の頭。
const CHECKING: &str = "- **調べている**";

/// `MM/DD HH:MM` (項目の `at`・全体の `updated`)。
fn at(now: &JstDateTime) -> String {
    format!(
        "{:02}/{:02} {:02}:{:02}",
        now.month, now.day, now.hour, now.minute
    )
}

/// 項目の id (`<kind>-<MMDD-HHMM>`)。
fn item_id(kind: &str, now: &JstDateTime) -> String {
    format!(
        "{kind}-{:02}{:02}-{:02}{:02}",
        now.month, now.day, now.hour, now.minute
    )
}

/// 使ったことの無い id (`<base>`・`<base>-2`・…)。
fn fresh_id(base: &str, used: &BTreeSet<String>) -> String {
    if !used.contains(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !used.contains(id))
        .unwrap_or_else(|| base.to_owned())
}

/// 節の並び (無ければ空の並びにする)。
fn sections(panel: &mut Value) -> &mut Vec<Value> {
    if !panel["sections"].is_array() {
        panel["sections"] = json!([]);
    }
    panel["sections"].as_array_mut().expect("配列にした")
}

/// 種類 `kind` の節を抜き出し、項目の並び `items` を持つ形にして返す (無ければ `title` の空の節を作る)。
fn take_section(panel: &mut Value, kind: &str, title: &str, used: &BTreeSet<String>) -> Value {
    let list = sections(panel);
    let mut section = match list.iter().position(|s| s["type"] == kind) {
        Some(i) => list.remove(i),
        None => json!({"type": kind, "id": fresh_id(kind, used), "title": title, "items": []}),
    };
    if !section["items"].is_array() {
        section["items"] = json!([]);
    }
    section
}

/// 項目の並び (節は [`take_section`] が形をそろえたもの)。
fn items(section: &mut Value) -> &mut Vec<Value> {
    section["items"]
        .as_array_mut()
        .expect("take_section が配列にする")
}

/// 項目の開け閉めを書く (オブジェクトでない項目には書かない)。
fn set_open(item: &mut Value, open: bool) {
    if let Some(m) = item.as_object_mut() {
        m.insert("open".to_owned(), json!(open));
    }
}

/// 本文の前後の空の行と、全部の行に共通の字下げを外す (手順書や here-string から字下げごと写した本文の、箇条書きの段がずれないように)。
/// 行末の空白 2 つ (markdown の改行) は残す。
fn dedent(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let filled = |l: &str| !l.trim().is_empty();
    let indent = lines
        .iter()
        .filter(|l| filled(l))
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    let from = lines.iter().position(|l| filled(l)).unwrap_or(0);
    let body: Vec<&str> = lines[from..]
        .iter()
        .map(|l| if filled(l) { &l[indent..] } else { "" })
        .collect();
    body.join("\n").trim_end().to_owned()
}

/// 答えの中の、追いの問いの塊 1 つ。
struct FollowUp<'a> {
    /// 答えの中の範囲 (末尾の改行は含まない)。
    start: usize,
    end: usize,
    /// 追いの問いの要旨。
    q: &'a str,
    /// 答えがまだ「調べている」か。
    checking: bool,
}

/// 答え `a` の追いの問いの塊を、上から順に返す。塊は、行の頭の `- **追いの問い (<時刻>): <要旨>**` から、字下げした行 (と間の空の行) が続く所
/// まで。コードの囲みの中の行は、見本として書いた字なので塊の頭とみない。
fn follow_ups(a: &str) -> Vec<FollowUp<'_>> {
    let mut out: Vec<FollowUp<'_>> = Vec::new();
    let mut open: Option<FollowUp<'_>> = None;
    let mut fence: Option<(char, usize)> = None;
    let mut at = 0;
    for raw in a.split_inclusive('\n') {
        let start = at;
        at += raw.len();
        let line = raw.trim_end_matches(['\n', '\r']);
        let marker = figures::fence_marker(line);
        if let Some((ch, len)) = fence {
            if marker.is_some_and(|(c, n)| c == ch && n >= len) {
                fence = None;
            }
        } else if marker.is_some() {
            fence = marker;
        }
        let blank = line.trim().is_empty();
        if let Some(b) = open.as_mut() {
            if blank {
                continue;
            }
            if line.starts_with(' ') {
                if b.end == b.start {
                    b.checking = line.trim_start().starts_with(CHECKING);
                }
                b.end = start + line.len();
                continue;
            }
            let mut b = open.take().expect("上で見た");
            b.end = b.end.max(b.start + first_line(&a[b.start..]).len());
            out.push(b);
        }
        if fence.is_none()
            && marker.is_none()
            && let Some(q) = follow_up_question(line)
        {
            open = Some(FollowUp {
                start,
                end: start,
                q,
                checking: false,
            });
        }
    }
    if let Some(mut b) = open {
        b.end = b.end.max(b.start + first_line(&a[b.start..]).len());
        out.push(b);
    }
    out
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or_default()
}

/// 追いの問いの塊の頭の行なら、その要旨。
fn follow_up_question(line: &str) -> Option<&str> {
    let (_, q) = line.strip_prefix(FOLLOW_UP)?.split_once("): ")?;
    q.trim_end().strip_suffix("**")
}

/// 新しい Q&A の項目を一番上の節の頭に足し、前の項目を畳む。足した id。
pub fn add_qa(
    panel: &mut Value,
    q: &str,
    a: &str,
    used: &BTreeSet<String>,
    now: &JstDateTime,
) -> String {
    let id = fresh_id(&item_id("qa", now), used);
    let mut section = take_section(panel, "qa", "Q&A", used);
    let list = items(&mut section);
    list.iter_mut().for_each(|it| set_open(it, false));
    list.insert(
        0,
        json!({"id": id, "q": q, "at": at(now), "a": dedent(a), "open": true}),
    );
    sections(panel).insert(0, section);
    panel["updated"] = json!(at(now));
    id
}

/// 項目 `id` を持つ Q&A の節と、その中の位置。
fn find_qa<'a>(panel: &'a mut Value, id: &str) -> Result<(&'a mut Vec<Value>, usize)> {
    let found = panel["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, s)| s["type"] == "qa")
        .find_map(|(i, s)| {
            let k = s["items"]
                .as_array()?
                .iter()
                .position(|it| it["id"] == id)?;
            Some((i, k))
        });
    let Some((i, k)) = found else {
        return Err(Error::failure(format!(
            "Q&A の項目 {id} が無い (ユーザーが × で外したか、id の写し違い)。--id・--append を付けずに、新しい項目として足す"
        )));
    };
    Ok((
        panel["sections"][i]["items"]
            .as_array_mut()
            .expect("上で項目を見つけた"),
        k,
    ))
}

/// 項目 `id` の答えを書き換える (id・q・at・開け閉めは変えない)。書き足してある追いの問い (初めの塊から後ろ) は残す。
pub fn update_qa(panel: &mut Value, id: &str, a: &str, now: &JstDateTime) -> Result<()> {
    let (list, k) = find_qa(panel, id)?;
    let old = list[k]["a"].as_str().unwrap_or_default();
    let mut text = dedent(a);
    if let Some(f) = follow_ups(old).first() {
        text.push('\n');
        text.push_str(old[f.start..].trim_end());
    }
    list[k]["a"] = json!(text);
    panel["updated"] = json!(at(now));
    Ok(())
}

/// 項目 `id` に追いの問いを書き足し、頭に移して開く (ほかは畳む)。同じ要旨 `q` の「調べている」の塊があれば、足さずにその塊を替える。
/// 替えたか。
pub fn append_qa(panel: &mut Value, id: &str, q: &str, a: &str, now: &JstDateTime) -> Result<bool> {
    let (list, k) = find_qa(panel, id)?;
    let mut item = list.remove(k);
    let old = item["a"].as_str().unwrap_or_default().trim_end().to_owned();
    let mut block = format!("{FOLLOW_UP}{}): {q}**", at(now));
    for line in dedent(a).lines() {
        block.push('\n');
        if !line.is_empty() {
            block.push_str("  ");
            block.push_str(line);
        }
    }
    let waiting = follow_ups(&old)
        .into_iter()
        .find(|f| f.checking && f.q == q)
        .map(|f| f.start..f.end);
    let replaced = waiting.is_some();
    item["a"] = json!(match waiting {
        Some(range) => format!("{}{block}{}", &old[..range.start], &old[range.end..]),
        None if old.is_empty() => block,
        None => format!("{old}\n{block}"),
    });
    set_open(&mut item, true);
    list.iter_mut().for_each(|it| set_open(it, false));
    list.insert(0, item);
    panel["updated"] = json!(at(now));
    Ok(replaced)
}

/// メモの節の `items` から id が一致する項目を再帰的に探す。
fn find_memo_mut<'a>(items: &'a mut [Value], id: &str) -> Option<&'a mut Map<String, Value>> {
    for it in items {
        if it["id"] == id {
            return it.as_object_mut();
        }
        if let Some(children) = it
            .as_object_mut()
            .and_then(|o| o.get_mut("children"))
            .and_then(Value::as_array_mut)
            && let Some(found) = find_memo_mut(children, id)
        {
            return Some(found);
        }
    }
    None
}

/// 新しいメモの項目を足す。`parent` が `None` なら節の頭に足して進み具合の木のすぐ下に置き、`Some(id)` なら一致する親メモの
/// `children` 末尾へ足す (見つからなければエラー)。足した id。
pub fn add_memo(
    panel: &mut Value,
    label: &str,
    value: Option<&str>,
    detail: Option<&str>,
    parent: Option<&str>,
    used: &BTreeSet<String>,
    now: &JstDateTime,
) -> Result<String> {
    let id = fresh_id(&item_id("memo", now), used);
    let mut item = Map::new();
    item.insert("id".to_owned(), json!(id));
    item.insert("label".to_owned(), json!(label));
    item.insert("at".to_owned(), json!(at(now)));
    if let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) {
        item.insert("value".to_owned(), json!(v));
    }
    if let Some(d) = detail.map(dedent).filter(|d| !d.is_empty()) {
        item.insert("detail".to_owned(), json!(d));
        item.insert("open".to_owned(), json!(false));
    }
    if let Some(parent_id) = parent {
        let Some(parent_obj) = panel["sections"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter(|s| s["type"] == "memo")
            .find_map(|s| find_memo_mut(s["items"].as_array_mut()?, parent_id))
        else {
            return Err(Error::failure(format!(
                "親メモ {parent_id} が無い (ユーザーが × で外したか、id の写し違い)。先に親メモを足すか、--parent を外してトップレベルに足す"
            )));
        };
        let children = parent_obj
            .entry("children".to_owned())
            .or_insert_with(|| json!([]));
        if !children.is_array() {
            *children = json!([]);
        }
        children
            .as_array_mut()
            .expect("配列にした")
            .push(Value::Object(item));
        panel["updated"] = json!(at(now));
        return Ok(id);
    }
    let mut section = take_section(panel, "memo", "メモ", used);
    items(&mut section).insert(0, Value::Object(item));
    let list = sections(panel);
    // 進み具合の木のすぐ下 (無ければ Q&A の下、それも無ければ頭)
    let under = |kind: &str| list.iter().rposition(|s| s["type"] == kind);
    let place = under("work").or_else(|| under("qa")).map_or(0, |i| i + 1);
    list.insert(place, section);
    panel["updated"] = json!(at(now));
    Ok(id)
}

fn collect_item_ids(items: &Value, used: &mut BTreeSet<String>) {
    for it in items.as_array().into_iter().flatten() {
        if let Some(s) = it["id"].as_str() {
            used.insert(s.to_owned());
        }
        collect_item_ids(&it["children"], used);
    }
}

/// 使ったことのある id: 正本の節と項目 (メモの `children` も含む)・消す印・mod の開け閉めの覚え (`toggles` の section と item)。
pub fn used_ids(panel: &Value, dismissed: &[String], view: Option<&Value>) -> BTreeSet<String> {
    let mut used: BTreeSet<String> = dismissed.iter().cloned().collect();
    for s in panel["sections"].as_array().into_iter().flatten() {
        if let Some(id) = s["id"].as_str() {
            used.insert(id.to_owned());
        }
        collect_item_ids(&s["items"], &mut used);
    }
    for t in view
        .and_then(|v| v["toggles"].as_array())
        .into_iter()
        .flatten()
    {
        if let Some(sec) = t["section"].as_str() {
            used.insert(sec.to_owned());
        }
        if let Some(item) = t["item"].as_str() {
            used.insert(item.to_owned());
        }
    }
    used
}

/// 本文を読む (Windows では Git Bash の形 `/c/…` のパスも受ける)。
fn read_text(t: &Text) -> Result<String> {
    let bytes = match t {
        Text::Checking(what) => {
            return Ok(format!("{CHECKING}\n  - {}", one_line("--checking", what)?));
        }
        Text::File(p) => {
            let p = cfg!(windows)
                .then(|| paths::from_msys(&p.to_string_lossy()))
                .flatten()
                .map_or_else(|| p.clone(), PathBuf::from);
            std::fs::read(&p).map_err(|e| Error::io(format!("{} を読めません", p.display()), &e))?
        }
        Text::Stdin => {
            let mut bytes = Vec::new();
            std::io::stdin()
                .read_to_end(&mut bytes)
                .map_err(|e| Error::io("標準入力を読めません", &e))?;
            bytes
        }
    };
    let text = decode_text_exact(&bytes)
        .ok_or_else(|| Error::config("本文が UTF-8 でない (UTF-8 で書いて渡す)"))?;
    if text.trim().is_empty() {
        return Err(Error::config(
            "本文が空 (--a-file・--detail-file の中身を確かめる)",
        ));
    }
    Ok(text)
}

/// 1 行の字か (制御文字を断る)。
fn one_line<'a>(flag: &str, s: &'a str) -> Result<&'a str> {
    let s = s.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return Err(Error::config(format!(
            "{flag} は空でない 1 行で渡す (改行は本文に書く)"
        )));
    }
    Ok(s)
}

/// 書く直前に正本が書き換わっていたとき、読み直してやり直す回数。
const TRIES: usize = 5;

/// 読んだ正本 (バイトと JSON)。UTF-8 でない・欄の誤りがあるときは、何も書かせない (わけは `out` と返す誤り)。
fn read_source(source: &Path, out: &mut dyn Write) -> Result<(Vec<u8>, Value)> {
    let bytes = std::fs::read(source).map_err(|e| {
        Error::io(
            format!(
                "panel の正本 {} を読めません (先に pjp hub panel open で開く)",
                source.display()
            ),
            &e,
        )
    })?;
    let text = decode_text_exact(&bytes).ok_or_else(|| {
        Error::failure(format!(
            "正本 {} が UTF-8 でない。何も書いていない (UTF-8 で書き直してから打つ)",
            source.display()
        ))
    })?;
    let errors: Vec<_> = check_text(&text)
        .into_iter()
        .filter(|p| p.level == Level::Error)
        .collect();
    if !errors.is_empty() {
        for p in &errors {
            let _ = writeln!(out, "{p}");
        }
        return Err(Error::failure(format!(
            "正本 {} に誤りが {} 件。何も書いていない (直してから打つ)",
            source.display(),
            errors.len()
        )));
    }
    let panel = serde_json::from_str(&text).map_err(|e| {
        Error::failure(format!(
            "正本 {} を JSON として読めない ({e})。何も書いていない",
            source.display()
        ))
    })?;
    Ok((bytes, panel))
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_str(&decode_text(&bytes)).ok()
}

/// 正本を読み、消す印を当て、`edit` を流して書き直し、出す。`edit` は出力に出す 1 行を返す (正本が書き換わっていれば、打ち直す)。
fn run_edit(
    prog: &str,
    scratchpad: &Path,
    edit: impl Fn(&mut Value, &BTreeSet<String>, &JstDateTime) -> Result<String>,
) -> u8 {
    let result: Result<PathBuf> = (|| {
        let scratchpad = check_scratchpad(Git::find().as_ref(), scratchpad)?;
        let files = Files::at(&scratchpad);
        let mut out = std::io::stdout();
        // 出す (`pjp-mark` も同じ鍵を取る) 前に放す
        let _lock = lock_exclusive(&panel_lock_file(&files.panel))?;
        for _ in 0..TRIES {
            let (bytes, mut panel) = read_source(&files.panel, &mut out)?;
            // 消す印は写しの隣のものだけを当てる (前の形のペインが正本の隣に残した印は、mod がもう片付けない)
            let dismissed = read_json(&panel_mark_file(&files.app, "dismiss"))
                .map(|m| marks::dismissed_ids(&m))
                .unwrap_or_default();
            let pressed = crate::panel_marks::read(&files);
            let shown = read_json(&files.app);
            let waiting = marks::pending(&panel, shown.as_ref(), &pressed);
            let removed = marks::remove_dismissed(&mut panel, &dismissed);
            let left = marks::pending(&panel, shown.as_ref(), &pressed);
            let used = used_ids(
                &panel,
                &dismissed,
                read_json(&panel_mark_file(&files.app, "view")).as_ref(),
            );
            let line = edit(&mut panel, &used, &pjp_core::time::now()?.to_jst())?;
            let mut text =
                serde_json::to_string_pretty(&panel).unwrap_or_else(|_| panel.to_string());
            text.push('\n');
            if std::fs::read(&files.panel).ok().as_ref() != Some(&bytes) {
                continue;
            }
            write_atomic(&files.panel, &text)?;
            // 木ごと外れて、この後の push からは見えなくなる押した印 (残るものは push が知らせる)
            for a in waiting.iter().filter(|a| !left.contains(a)) {
                let _ = writeln!(out, "押したが送っていない段: {a}");
            }
            if !removed.is_empty() {
                let _ = writeln!(out, "× で外した: {}", removed.join("・"));
            }
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
            return Ok(scratchpad);
        }
        Err(Error::failure(format!(
            "正本 {} が書き換わり続けている。何も書いていない (打ち直す)",
            files.panel.display()
        )))
    })();
    match result {
        Ok(scratchpad) => panel_push::run_push(&PushOptions { scratchpad }),
        Err(e) => exit::report(prog, Err(e), &mut std::io::stderr()),
    }
}

/// `pjp hub panel qa` を打つ。終了コード。
pub fn run_qa(opts: &QaOptions) -> u8 {
    let prog = "pjp hub panel qa";
    let (QaEdit::Add { a, .. } | QaEdit::Update { a, .. } | QaEdit::Append { a, .. }) = &opts.edit;
    // 本文は正本より先に読む (標準入力を待つ間に、正本が書き換わることがある)
    let a = match read_text(a) {
        Ok(a) => a,
        Err(e) => return exit::report(prog, Err(e), &mut std::io::stderr()),
    };
    run_edit(prog, &opts.scratchpad, |panel, used, now| {
        match &opts.edit {
            QaEdit::Add { q, .. } => {
                let id = add_qa(panel, one_line("--q", q)?, &a, used, now);
                Ok(format!("足した: {id}"))
            }
            QaEdit::Update { id, .. } => {
                update_qa(panel, id, &a, now)?;
                Ok(format!("書き換えた: {id}"))
            }
            QaEdit::Append { id, q, .. } => {
                let replaced = append_qa(panel, id, one_line("--q", q)?, &a, now)?;
                Ok(if replaced {
                    format!("書き換えた: {id} (追いの問い「{q}」の「調べている」)")
                } else {
                    format!("書き足した: {id}")
                })
            }
        }
    })
}

/// `pjp hub panel memo` を打つ。終了コード。
pub fn run_memo(opts: &MemoOptions) -> u8 {
    let prog = "pjp hub panel memo";
    let detail = match opts.detail.as_ref().map(read_text).transpose() {
        Ok(d) => d,
        Err(e) => return exit::report(prog, Err(e), &mut std::io::stderr()),
    };
    run_edit(prog, &opts.scratchpad, |panel, used, now| {
        let parent = opts
            .parent
            .as_deref()
            .map(|p| one_line("--parent", p))
            .transpose()?;
        let id = add_memo(
            panel,
            one_line("--label", &opts.label)?,
            opts.value.as_deref(),
            detail.as_deref(),
            parent,
            used,
            now,
        )?;
        Ok(format!("足した: {id}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> JstDateTime {
        JstDateTime {
            year: 2026,
            month: 12,
            day: 23,
            hour: 9,
            minute: 5,
            second: 0,
        }
    }

    fn work() -> Value {
        json!({"type": "work", "id": "work", "title": "木", "rows": []})
    }

    fn panel(sections: Vec<Value>) -> Value {
        json!({"version": 1, "title": "t", "updated": "x", "sections": sections})
    }

    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    fn set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }

    fn types(p: &Value) -> Vec<&str> {
        p["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["type"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn a_first_question_makes_the_section_on_top() {
        let mut p = panel(vec![
            work(),
            json!({"type": "markdown", "id": "now", "text": "x"}),
        ]);
        assert_eq!(
            add_qa(&mut p, "問い", "\n- **答え**\n  - 詳細\n", &none(), &now()),
            "qa-1223-0905"
        );
        assert_eq!(types(&p), ["qa", "work", "markdown"]);
        assert_eq!(
            p["sections"][0],
            json!({"type": "qa", "id": "qa", "title": "Q&A", "items": [
                {"id": "qa-1223-0905", "q": "問い", "at": "12/23 09:05", "a": "- **答え**\n  - 詳細", "open": true}
            ]})
        );
        assert_eq!(p["updated"], "12/23 09:05");
        assert!(pjp_panel_schema::check(&p).is_empty());
    }

    #[test]
    fn a_new_question_goes_first_and_folds_the_others() {
        let mut p = panel(vec![
            work(),
            json!({"type": "qa", "id": "qa-2", "title": "Q&A", "items": [{"id": "qa-1223-0905", "q": "前", "a": "a", "open": true}, {"q": "id なし"}]}),
        ]);
        let used = used_ids(&p, &[], None);
        assert_eq!(add_qa(&mut p, "次", "b", &used, &now()), "qa-1223-0905-2");
        assert_eq!(types(&p), ["qa", "work"]);
        let items = p["sections"][0]["items"].as_array().unwrap();
        assert_eq!(p["sections"][0]["id"], "qa-2");
        assert_eq!(
            (items[0]["id"].as_str(), items[0]["open"].as_bool()),
            (Some("qa-1223-0905-2"), Some(true))
        );
        assert_eq!(
            (items[1]["open"].as_bool(), items[2]["open"].as_bool()),
            (Some(false), Some(false))
        );
    }

    #[test]
    fn a_removed_section_comes_back_under_an_unused_id() {
        let mut p = panel(vec![work()]);
        // mod の覚えには、前に外した節の id も残る
        let view = json!({"toggles": [{"section": "qa", "open": true}, {"section": "qa-2", "item": "qa-1223-0905", "open": false}, {"section": "@markdown:いま#0"}]});
        let used = used_ids(&p, &["memo".to_owned()], Some(&view));
        assert_eq!(
            used,
            set(&[
                "work",
                "memo",
                "qa",
                "qa-2",
                "qa-1223-0905",
                "@markdown:いま#0"
            ])
        );
        assert_eq!(add_qa(&mut p, "問い", "a", &used, &now()), "qa-1223-0905-2");
        assert_eq!(p["sections"][0]["id"], "qa-3");
        add_memo(&mut p, "保存先", None, None, None, &used, &now()).unwrap();
        assert_eq!(p["sections"][2]["id"], "memo-2");
    }

    #[test]
    fn an_answer_replaces_the_text_and_keeps_the_rest() {
        let mut p = panel(vec![
            json!({"type": "qa", "id": "qa", "items": [{"id": "q1", "q": "問い", "at": "12/23 09:00", "a": "- **調べている**", "open": false}]}),
        ]);
        update_qa(&mut p, "q1", "- **わかった**\n", &now()).unwrap();
        assert_eq!(
            p["sections"][0]["items"][0],
            json!({"id": "q1", "q": "問い", "at": "12/23 09:00", "a": "- **わかった**", "open": false})
        );
        let e = update_qa(&mut p, "q9", "x", &now()).unwrap_err();
        assert!(e.to_string().contains("q9 が無い"), "{e}");
    }

    #[test]
    fn follow_ups_are_indented_and_open_the_item() {
        let mut p = panel(vec![json!({"type": "qa", "id": "qa", "items": [
            {"id": "q2", "q": "ほか", "a": "z", "open": true},
            {"id": "q1", "q": "問い", "at": "12/23 09:00", "a": "- **答え**\n  - 1\n", "open": false}
        ]})]);
        append_qa(&mut p, "q1", "追い", "- **見出し**\n  - 詳細\n", &now()).unwrap();
        let items = p["sections"][0]["items"].as_array().unwrap();
        assert_eq!(
            items[0],
            json!({"id": "q1", "q": "問い", "at": "12/23 09:00", "a": "- **答え**\n  - 1\n- **追いの問い (12/23 09:05): 追い**\n  - **見出し**\n    - 詳細", "open": true})
        );
        assert_eq!(
            (items[1]["id"].as_str(), items[1]["open"].as_bool()),
            (Some("q2"), Some(false))
        );
        assert!(append_qa(&mut p, "q9", "追い", "x", &now()).is_err());
    }

    #[test]
    fn an_answer_to_a_follow_up_replaces_its_checking_block() {
        let mut p = panel(vec![
            json!({"type": "qa", "id": "qa", "items": [{"id": "q1", "q": "問い", "a": "- **答え**"}]}),
        ]);
        append_qa(
            &mut p,
            "q1",
            "追い",
            "- **調べている**\n  - ログを読む",
            &now(),
        )
        .unwrap();
        let later = JstDateTime { hour: 10, ..now() };
        append_qa(&mut p, "q1", "追い", "- **わかった**", &later).unwrap();
        assert_eq!(
            p["sections"][0]["items"][0]["a"],
            "- **答え**\n- **追いの問い (12/23 10:05): 追い**\n  - **わかった**"
        );
        // 答えの済んだ追いの問いは残し、次を足す
        append_qa(&mut p, "q1", "さらに", "x", &later).unwrap();
        assert_eq!(
            p["sections"][0]["items"][0]["a"]
                .as_str()
                .unwrap()
                .matches(FOLLOW_UP)
                .count(),
            2
        );
    }

    /// 項目 1 つ (id `q1`) の Q&A の節だけの panel。
    fn one_answer(a: &str) -> Value {
        panel(vec![
            json!({"type": "qa", "id": "qa", "items": [{"id": "q1", "q": "問い", "a": a}]}),
        ])
    }

    fn answer(p: &Value) -> &str {
        p["sections"][0]["items"][0]["a"].as_str().unwrap()
    }

    /// 待つ間に書き足した追いの問いは、元の答えを書いても残る。
    #[test]
    fn answering_the_question_keeps_the_follow_ups() {
        let mut p = one_answer("- **調べている**\n  - 元の問い");
        append_qa(&mut p, "q1", "追い", "- **追いの答え**", &now()).unwrap();
        update_qa(&mut p, "q1", "- **元の答え**\n  - 詳細\n", &now()).unwrap();
        assert_eq!(
            answer(&p),
            "- **元の答え**\n  - 詳細\n- **追いの問い (12/23 09:05): 追い**\n  - **追いの答え**"
        );
    }

    /// 「調べている」の塊を替えるのは、同じ問いの答えだけ。ほかの問いの塊と、後ろに手で足した項目は残す。
    #[test]
    fn a_follow_up_replaces_only_the_block_of_the_same_question() {
        let mut p = one_answer("- **答え**");
        let checking = |what: &str| format!("{CHECKING}\n  - {what}");
        assert!(!append_qa(&mut p, "q1", "A", &checking("a"), &now()).unwrap());
        assert!(!append_qa(&mut p, "q1", "B", &checking("b"), &now()).unwrap());
        assert_eq!(answer(&p).matches(CHECKING).count(), 2);
        let later = JstDateTime { hour: 10, ..now() };
        assert!(append_qa(&mut p, "q1", "A", "- **わかった**", &later).unwrap());
        assert_eq!(
            answer(&p),
            "- **答え**\n- **追いの問い (12/23 10:05): A**\n  - **わかった**\n- **追いの問い (12/23 09:05): B**\n  - **調べている**\n    - b"
        );

        let mut p = one_answer(
            "- **答え**\n- **追いの問い (12/23 09:00): A**\n  - **調べている**\n    - a\n\n    続き\n- **手で足した項目**",
        );
        assert!(append_qa(&mut p, "q1", "A", "- **わかった**", &later).unwrap());
        assert_eq!(
            answer(&p),
            "- **答え**\n- **追いの問い (12/23 10:05): A**\n  - **わかった**\n- **手で足した項目**"
        );
    }

    /// コードの囲みの中に見本として書いた追いの問いの形は、塊とみない。
    #[test]
    fn a_follow_up_in_a_code_fence_is_text() {
        let old = "- **形**\n\n```markdown\n- **追いの問い (12/09 15:40): A**\n  - **調べている**\n```\n\n- **後ろ**";
        let mut p = one_answer(old);
        assert!(!append_qa(&mut p, "q1", "A", "- **答え**", &now()).unwrap());
        assert_eq!(
            answer(&p),
            format!("{old}\n- **追いの問い (12/23 09:05): A**\n  - **答え**")
        );
        update_qa(&mut p, "q1", "- **新しい**", &now()).unwrap();
        assert_eq!(
            answer(&p),
            "- **新しい**\n- **追いの問い (12/23 09:05): A**\n  - **答え**"
        );
    }

    /// 字下げごと渡した本文は、共通の字下げだけを外す (1 行目だけ外すと、2 つ目の項目が 1 つ目の子になる)。行末の空白 2 つ (改行) は残す。
    #[test]
    fn an_indented_body_keeps_its_shape() {
        let body = "\n  - **1 つ目**  \n    続き\n\n  - **2 つ目**\n    - 詳細\n  \n";
        let mut p = panel(vec![]);
        add_qa(&mut p, "問い", body, &none(), &now());
        assert_eq!(
            answer(&p),
            "- **1 つ目**  \n  続き\n\n- **2 つ目**\n  - 詳細"
        );
        let mut p = one_answer("- **答え**");
        append_qa(&mut p, "q1", "追い", body, &now()).unwrap();
        assert_eq!(
            answer(&p),
            "- **答え**\n- **追いの問い (12/23 09:05): 追い**\n  - **1 つ目**  \n    続き\n\n  - **2 つ目**\n    - 詳細"
        );
    }

    #[test]
    fn memos_sit_right_under_the_tree() {
        let mut p = panel(vec![
            json!({"type": "qa", "id": "qa", "items": []}),
            work(),
            json!({"type": "markdown", "id": "now", "text": "x"}),
        ]);
        assert_eq!(
            add_memo(
                &mut p,
                "保存先",
                Some(" C:\\x\\y.png "),
                Some("- **用途**\n"),
                None,
                &none(),
                &now()
            )
            .unwrap(),
            "memo-1223-0905"
        );
        assert_eq!(types(&p), ["qa", "work", "memo", "markdown"]);
        assert_eq!(
            p["sections"][2]["items"][0],
            json!({"id": "memo-1223-0905", "label": "保存先", "at": "12/23 09:05", "value": "C:\\x\\y.png", "detail": "- **用途**", "open": false})
        );
        let used = used_ids(&p, &[], None);
        add_memo(&mut p, "URL", None, Some("  "), None, &used, &now()).unwrap();
        assert_eq!(
            p["sections"][2]["items"][0],
            json!({"id": "memo-1223-0905-2", "label": "URL", "at": "12/23 09:05"})
        );
        assert!(pjp_panel_schema::check(&p).is_empty());

        // 木が無ければ Q&A の下、どちらも無ければ頭
        let mut p = panel(vec![
            json!({"type": "qa", "id": "qa", "items": []}),
            json!({"type": "markdown", "id": "now", "text": "x"}),
        ]);
        add_memo(&mut p, "a", None, None, None, &none(), &now()).unwrap();
        assert_eq!(types(&p), ["qa", "memo", "markdown"]);
        let mut p = panel(vec![json!({"type": "markdown", "id": "now", "text": "x"})]);
        add_memo(&mut p, "a", None, None, None, &none(), &now()).unwrap();
        assert_eq!(types(&p), ["memo", "markdown"]);
    }

    #[test]
    fn nested_memos_append_in_order_and_collect_used_ids() {
        let mut p = panel(vec![work()]);
        let parent = add_memo(&mut p, "確認手順", None, None, None, &none(), &now()).unwrap();
        assert_eq!(parent, "memo-1223-0905");

        let used = used_ids(&p, &[], None);
        let c1 = add_memo(
            &mut p,
            "1. 状態確認",
            Some("git status"),
            None,
            Some(&parent),
            &used,
            &now(),
        )
        .unwrap();
        assert_eq!(c1, "memo-1223-0905-2");

        // 2 件目は 1 件目の後ろ (末尾) に並び、ネストされた id も used_ids で拾われて衝突しない
        let used = used_ids(&p, &[], None);
        assert!(used.contains(&c1), "{used:?}");
        let c2 = add_memo(
            &mut p,
            "2. テスト実行",
            Some("cargo test"),
            Some("- **補足**\n  - 単体テスト"),
            Some(&parent),
            &used,
            &now(),
        )
        .unwrap();
        assert_eq!(c2, "memo-1223-0905-3");

        // 孫レベルの親指定も再帰検索で見つかる
        let used = used_ids(&p, &[], None);
        let gc = add_memo(
            &mut p,
            "2a. 詳細確認",
            Some("cargo test --lib"),
            None,
            Some(&c2),
            &used,
            &now(),
        )
        .unwrap();
        assert_eq!(gc, "memo-1223-0905-4");
        assert!(used_ids(&p, &[], None).contains(&gc));

        let children = p["sections"][1]["items"][0]["children"].as_array().unwrap();
        assert_eq!(children.len(), 2);
        assert_eq!(children[0]["id"], c1);
        assert_eq!(children[0]["label"], "1. 状態確認");
        assert_eq!(children[1]["id"], c2);
        assert_eq!(children[1]["label"], "2. テスト実行");
        assert_eq!(children[1]["children"][0]["id"], gc);
        assert!(pjp_panel_schema::check(&p).is_empty());

        // 存在しない親 ID はエラー
        let e = add_memo(
            &mut p,
            "迷子",
            Some("echo hi"),
            None,
            Some("memo-missing"),
            &used,
            &now(),
        )
        .unwrap_err();
        assert!(e.to_string().contains("親メモ memo-missing が無い"), "{e}");
    }
}
