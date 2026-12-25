//! Windows の Orca (`%APPDATA%\orca\profiles\<profile>\profile-state.db`。SQLite の WAL) の `settings` 文書を、Orca が閉じているときだけ
//! 安全に読む・書く共通基盤。[`SettingsEditor`] を実装して [`run_settings_step`] に渡すことで、排他・バックアップ・検証を共通化する。
//!
//! - 排他 ([`access`]): Orca の `.profile-state-access` の `participants` と `maintenance` を Orca 1.4.286〜1.4.307 と同じ形で扱い、
//!   Orca の CLI (`orca status --json`) との二重チェックで稼働中の Orca へは絶対に書かない
//! - SQLite ([`db`]): Windows 同梱の `winsqlite3.dll` を PowerShell の P/Invoke で呼ぶ (check・dry-run は `SQLITE_OPEN_READONLY` で読むだけ)
//! - JSON ([`json`]): `settings` の最上位キー 1 つの値だけをバイト位置で差し替え (無ければ末尾に足す)、ほかのキーのバイトは変えない

pub(crate) mod access;
pub(crate) mod db;
pub(crate) mod json;

use super::ps1::find_powershell;
use super::{Mode, Outcome};
use crate::context::{Ctx, join_segments};
use crate::fsutil::{self, RunBackup};
use crate::report::Kind;
use access::{AcquireError, Maintenance, Participant};
use std::path::{Path, PathBuf};

/// 確かめた表の形の版 (`PRAGMA user_version`)
pub const SCHEMA_VERSION: i64 = 3;
/// `%APPDATA%` の下の Orca の userData
pub const USER_DATA: &str = "orca";
/// 写しを残す回数
pub const KEEP_BACKUPS: usize = 5;
/// Orca の CLI の `orca status --json` を待つ上限 (手順 orca-hub と同じ)
const STATUS_SECS: u64 = 30;

/// 確かめた列 (表・列・型・notnull・pk。Orca の `verifyProfileStateSchema` が確かめる列)。Orca は列が増えても通すが、ここは増えても
/// 形が違うとみる (増えた列の中身を書き直さずに、settings の行だけを書かないため)
const COLUMNS: [(&str, &str, &str, i64, i64); 8] = [
    ("profile_state_meta", "key", "TEXT", 1, 1),
    ("profile_state_meta", "value", "TEXT", 1, 0),
    ("profile_state_documents", "domain", "TEXT", 1, 1),
    ("profile_state_documents", "payload", "TEXT", 1, 0),
    ("profile_state_documents", "domain_version", "INTEGER", 1, 0),
    ("profile_state_documents", "revision", "INTEGER", 1, 0),
    ("profile_state_documents", "updated_at", "INTEGER", 1, 0),
    ("profile_state_documents", "content_hash", "TEXT", 1, 0),
];

/// `settings` JSON を検査して決めた差分
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditPlan<T> {
    /// 揃っている
    Done,
    /// 書く
    Write(T),
    /// 確かめた形と違う (わけ)
    Unexpected(String),
}

/// 共通エンジンが呼ぶ、手順ごとの `settings` 編集と表示の契約
pub trait SettingsEditor {
    /// 書くべき差分 (手順固有の要約情報と新しい payload を持つ)
    type Edit;

    /// 手順の id (`maintenance` の `dotfilesStep` にも書く)
    fn id(&self) -> &'static str;
    /// エラー・未作成メッセージに出す対象の名 (例: `"Update delay"`・`"既定モデルと effort"`)
    fn subject(&self) -> &'static str;
    /// 写しの置き場 (`state_dir` からの相対。`/` 区切り)
    fn backup_rel(&self) -> &'static str;
    /// 書く payload を書く本文に渡すファイル (`state_dir` からの相対。`/` 区切り。書いたら消す)
    fn payload_rel(&self) -> &'static str;
    /// Orca が動いているときの ※ の行
    fn quit_note(&self) -> &'static str;
    /// profile がまだできていないときの ※ の行
    fn first_run_note(&self) -> &'static str;
    /// 形が違うときの ※ の行 (runner は書かない)
    fn hand_note(&self) -> String;

    /// 揃っていたときのログ行
    fn done_log(&self, profile: &str) -> String;
    /// 揃っていたときの締めの行 (`cleaned_shown` は stale 掃除の添え文または空)
    fn done_text(&self, profile: &str, cleaned_shown: &str) -> String;
    /// 揃っているが stale maintenance が残っていたとき (check / dry-run) の締めの行
    fn done_stale_text(&self, tag: &str) -> String;
    /// ロック後に読み直したら既に揃っていたときの締めの行
    fn done_reread_text(&self) -> String;

    /// 検証済みの `settings` JSON 文字列・object マップから差分を計画する
    fn plan_settings(
        &self,
        text: &str,
        before: &serde_json::Map<String, serde_json::Value>,
    ) -> EditPlan<Self::Edit>;
    /// 書く新しい `settings` JSON 本文
    fn payload<'a>(&self, edit: &'a Self::Edit) -> &'a str;
    /// 差分があるときの `Kind` (`Missing` か `Fix`)
    fn diff_kind(&self, edit: &Self::Edit) -> Kind;
    /// check / dry-run の先頭文
    fn check_head(&self, edit: &Self::Edit) -> String;
    /// check / dry-run のログ行
    fn check_log(&self, tag: &str, db_path: &Path, edit: &Self::Edit) -> String;
    /// Orca 稼働中で apply を止めたときの締めの行
    fn busy_text(&self, edit: &Self::Edit, busy_shown: &str) -> String;
    /// 書き込み成功時のログ行
    fn applied_log(&self, profile: &str, revision: i64, edit: &Self::Edit) -> String;
    /// 書き込み成功時の締めの行
    fn applied_text(&self, edit: &Self::Edit, copied: &str) -> String;
}

/// db を読んで決めたこと
#[derive(Clone, Debug, PartialEq, Eq)]
enum Plan<T> {
    Done,
    Write(Change<T>),
    NotYet(String),
    Unexpected(String),
}

/// 書くもの
#[derive(Clone, Debug, PartialEq, Eq)]
struct Change<T> {
    edit: T,
    hash: String,
    /// 読んだ meta の revision
    revision: i64,
    /// 読んだ settings の content_hash
    old_hash: String,
}

/// db のスキーマ・ハッシュ・settings JSON の基本形を検証し、`editor` に差分計画を委ねる (読むだけ)
fn plan<E: SettingsEditor>(editor: &E, d: &db::Db, profile_id: &str) -> Plan<E::Edit> {
    let odd = |s: String| Plan::Unexpected(s);
    if d.user_version < SCHEMA_VERSION {
        return Plan::NotYet(format!(
            "db の表の形の版 (user_version) が {} で、Orca がまだ今の形 ({SCHEMA_VERSION}) に直していない",
            d.user_version
        ));
    }
    if d.user_version != SCHEMA_VERSION {
        return odd(format!(
            "db の表の形の版 (user_version) が {} で、確かめた {SCHEMA_VERSION} でない (Orca の新しい版で変わった)",
            d.user_version
        ));
    }
    // Orca は WAL にした db しか書かない (頭の 18・19 バイト目が 2)
    if d.header != [100, 2, 2] {
        return odd(format!(
            "db が WAL の形でない (頭の 18・19 バイト目が {}・{})",
            d.header[1], d.header[2]
        ));
    }
    let mut got: Vec<(&str, &str, &str, i64, i64)> = d
        .columns
        .iter()
        .map(|c| {
            (
                c.table.as_str(),
                c.name.as_str(),
                c.ty.as_str(),
                c.notnull,
                c.pk,
            )
        })
        .collect();
    let mut want = COLUMNS.to_vec();
    got.sort();
    want.sort();
    if got != want {
        return odd(
            "profile_state_meta・profile_state_documents の列が、確かめた形と違う".to_string(),
        );
    }
    let meta = |key: &str| {
        d.meta
            .iter()
            .find(|(k, t, _)| k == key && t == "text")
            .map(|(_, _, v)| v.as_str())
    };
    if meta("profile_id") != Some(profile_id) {
        return odd(format!("db の profile id が {profile_id} でない"));
    }
    let Some(revision) = meta("revision")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|&r| r >= 0)
    else {
        return odd("db の revision が読めない".to_string());
    };
    if d.parts_settings.is_some_and(|n| n > 0) {
        return odd("settings が分割の表 (profile_state_document_parts) にある".to_string());
    }
    let Some(s) = &d.settings else {
        return Plan::NotYet("settings がまだ無い".to_string());
    };
    if !d.domains.iter().any(|x| x == "ui") {
        return Plan::NotYet("ui がまだ無い (Orca がまだ profile を保存していない)".to_string());
    }
    let int = |i: usize, min: i64| {
        let (t, v) = &s.cells[i];
        (t == "integer")
            .then(|| v.parse::<i64>().ok())
            .flatten()
            .filter(|&n| n >= min)
    };
    let (Some(_), Some(row_revision), Some(_)) = (int(0, 1), int(1, 1), int(2, 0)) else {
        return odd("settings の行の domain_version・revision・updated_at が数でない".to_string());
    };
    if row_revision > revision {
        return odd("settings の行の revision が db の revision より大きい".to_string());
    }
    let (hash_type, old_hash) = &s.cells[3];
    let hex = old_hash.len() == 64
        && old_hash
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c));
    if hash_type != "text" || !hex || s.cells[4].0 != "text" {
        return odd("settings の行の content_hash か payload が字でない".to_string());
    }
    if fsutil::sha256_bytes(&s.payload) != *old_hash {
        return odd(
            "settings の payload の sha256 が content_hash と合わない (Orca も壊れた文書とみなす)"
                .to_string(),
        );
    }
    let Ok(text) = std::str::from_utf8(&s.payload) else {
        return odd("settings の payload が UTF-8 でない".to_string());
    };
    let before: serde_json::Map<String, serde_json::Value> = match serde_json::from_str(text) {
        Ok(serde_json::Value::Object(m)) => m,
        Ok(_) => return odd("settings が object ({…}) でない".to_string()),
        Err(e) => return odd(format!("settings が JSON として読めない ({e})")),
    };
    if before.len() == 1 && before.contains_key("telemetry") {
        return Plan::NotYet(
            "settings がテレメトリの値だけ (Orca が初めて読むときに既定値を入れる profile)"
                .to_string(),
        );
    }
    match editor.plan_settings(text, &before) {
        EditPlan::Done => Plan::Done,
        EditPlan::Unexpected(why) => odd(why),
        EditPlan::Write(edit) => {
            let hash = fsutil::sha256_bytes(editor.payload(&edit).as_bytes());
            Plan::Write(Change {
                edit,
                hash,
                revision,
                old_hash: old_hash.clone(),
            })
        }
    }
}

/// 今の profile (Orca の CLI の `getActiveProfileStateLocation` と同じく、一覧が読めなければ `.bak` を読む)。一覧がどちらも無ければ None
fn active_profile(user_data: &Path) -> Result<Option<String>, String> {
    let index = user_data.join("orca-profile-index.json");
    let candidates: Vec<PathBuf> = [index.clone(), user_data.join("orca-profile-index.json.bak")]
        .into_iter()
        .filter(|p| p.is_file())
        .collect();
    if candidates.is_empty() {
        return Ok(None);
    }
    for c in &candidates {
        let Ok(text) = std::fs::read_to_string(c) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
        else {
            continue;
        };
        let Some(id) = v["activeProfileId"].as_str() else {
            continue;
        };
        let listed = v["profiles"]
            .as_array()
            .is_some_and(|ps| ps.iter().any(|p| p["id"].as_str() == Some(id)));
        if valid_profile_id(id) && listed {
            return Ok(Some(id.to_string()));
        }
    }
    Err(format!(
        "Orca のプロファイルの一覧 ({}) から今の profile を読めない",
        index.display()
    ))
}

/// Orca の profile id の形 (`/^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/`)
fn valid_profile_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 128
        && b[0].is_ascii_alphanumeric()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
}

/// Orca が profile を使っているわけ (表に出す短いわけと、印のパスを入れた詳しいわけ)
struct Busy {
    short: String,
    detail: String,
}

/// Orca のプロセスの名前か (画面の本体と orcad は `Orca`、CLI は `orca`)。印の pid がこれでないプロセスのものなら、その印を置いた Orca は
/// もう終わっていて、pid が使い回されている (生きているプロセスの pid は重ならない)
fn orca_process(name: &str) -> bool {
    name.get(..4)
        .is_some_and(|h| h.eq_ignore_ascii_case("orca"))
}

/// participants の印から、Orca が profile を使っているわけ (無ければ空)。pid の無い印と、Orca でないプロセスに使い回された印は数えない
fn participants_busy(ctx: &mut Ctx, read: &db::Read, parts: &[Participant]) -> Vec<Busy> {
    let mut why = Vec::new();
    for p in parts {
        let path = p.path.display();
        let mut push = |short: String, detail: String| why.push(Busy { short, detail });
        match &p.owner {
            Err(e) => push(
                "確かめられない Orca の印がある".to_string(),
                format!("確かめられない Orca の印があります: {path} ({e})"),
            ),
            Ok(o) if o.platform != "win32" => push(
                format!("ほかの OS ({}) の Orca の印がある", o.platform),
                format!("ほかの OS ({}) の Orca の印があります: {path}", o.platform),
            ),
            // Windows のホスト名は大文字小文字を区別しない (Orca が書いた字と .NET の字の大小が違っても、同じマシンとみる)
            Ok(o) if !o.host.eq_ignore_ascii_case(&read.host) => push(
                format!("ほかのホスト名 ({}) の Orca の印がある", o.host),
                format!("ほかのホスト名 ({}) の Orca の印があります: {path}", o.host),
            ),
            Ok(o) => match read.alive.iter().find(|a| a.pid == o.pid) {
                Some(a) if orca_process(&a.name) => push(
                    format!("PID {} {}", o.pid, a.name),
                    format!("Orca が動いています (PID {} {}。印 {path})", o.pid, a.name),
                ),
                Some(a) => ctx.say(format!(
                    "終わった Orca の印は数えません (PID {} は今 {} で、Orca でない): {path}",
                    o.pid, a.name
                )),
                None => {}
            },
        }
    }
    why
}

/// maintenance の見立て
enum Lock {
    /// 無い
    Free,
    /// 前に落ちた runner の印だけ (消してよい。空のディレクトリなら空)
    Stale(Vec<PathBuf>),
    /// ほかの者が持っている (わけ)
    Held(Vec<Busy>),
}

/// maintenance の印を見立てる。この runner の Orca SQLite 手順の目印があり、このホストの印で、pid が今の runner・無い・作られた時刻の違う
/// プロセスに使い回されたものは、前に落ちた runner の印 (消してよい)。ほかは持っているとみる (作られた時刻を読めない生きた pid も)
fn judge_lock(read: &db::Read, owners: Option<&[Participant]>) -> Lock {
    let Some(owners) = owners else {
        return Lock::Free;
    };
    let mut stale = Vec::new();
    let mut held = Vec::new();
    for p in owners {
        let path = p.path.display();
        match &p.owner {
            Ok(o)
                if access::is_known_step_mark(o.step.as_deref())
                    && o.platform == "win32"
                    && o.host.eq_ignore_ascii_case(&read.host) =>
            {
                let gone = o.pid == std::process::id()
                    || match read.alive.iter().find(|a| a.pid == o.pid) {
                        None => true,
                        Some(a) => matches!((o.start_ms, a.start_ms), (Some(r), Some(s)) if r != s),
                    };
                if gone {
                    stale.push(p.path.clone());
                } else {
                    held.push(Busy {
                        short: format!("ほかの runner (PID {}) が書いている", o.pid),
                        detail: format!(
                            "ほかの runner (PID {}) が Orca の印を持っています: {path}",
                            o.pid
                        ),
                    });
                }
            }
            _ => held.push(Busy {
                short: "Orca のプロファイルの保守の印 (maintenance) がある".to_string(),
                detail: format!(
                    "Orca のプロファイルの保守の印 (maintenance) があります: {path} (Orca の CLI が書いているか、前に落ちた印。Orca を一度起こして終えると、Orca が片付けられる印は片付きます)"
                ),
            }),
        }
    }
    if held.is_empty() {
        Lock::Stale(stale)
    } else {
        Lock::Held(held)
    }
}

/// Orca の CLI の `orca status --json` が、Orca が動いているとみるか (2 つ目の確かめ。Orca が印の形を変えても、Orca の CLI は Orca と
/// 同じ版で動いているかを答える)。CLI が無ければ見ない。確かめられなければ、動いているとみる
fn cli_busy(ctx: &mut Ctx) -> Vec<Busy> {
    let exe = super::orca_cli_path::cli_dir(ctx).join(super::orca_cli_path::CLI_EXE);
    if !exe.is_file() {
        ctx.say(format!(
            "Orca の CLI ({}) が無いので、orca status では確かめない",
            exe.display()
        ));
        return Vec::new();
    }
    match super::orca_hub::status(ctx.sys, &exe, STATUS_SECS) {
        Ok(st) if st.running || st.reachable => vec![Busy {
            short: format!("orca status: {}", st.describe()),
            detail: format!(
                "Orca の CLI が、Orca が動いていると答えました (orca status: {})",
                st.describe()
            ),
        }],
        Ok(_) => Vec::new(),
        Err(e) => vec![Busy {
            short: "orca status で確かめられない".to_string(),
            detail: format!(
                "Orca の CLI で、Orca が動いているかを確かめられません ({})",
                e.text
            ),
        }],
    }
}

/// 表に出す短いわけを並べ、詳しいわけを `!!` の行で出す
fn tell(ctx: &mut Ctx, busy: &[Busy]) -> String {
    for b in busy {
        ctx.say(format!("!! {}", b.detail));
    }
    busy.iter()
        .map(|b| b.short.as_str())
        .collect::<Vec<_>>()
        .join("・")
}

/// 生きているかを読む本文に見せる pid (participants と maintenance の印の pid と、今の runner)
fn pids(parts: &[Participant], owners: Option<&[Participant]>) -> Vec<u32> {
    let mut v: Vec<u32> = parts
        .iter()
        .chain(owners.into_iter().flatten())
        .filter_map(|p| p.owner.as_ref().ok().map(|o| o.pid))
        .collect();
    v.push(std::process::id());
    v.sort_unstable();
    v.dedup();
    v
}

fn manual(text: String, note: String) -> Outcome {
    Outcome::new(Kind::Manual, text).note(note)
}

/// 共通の Orca `profile-state.db` (`settings`) 手順を実行する
pub fn run_settings_step<E: SettingsEditor>(ctx: &mut Ctx, mode: Mode, editor: &E) -> Outcome {
    let subject = editor.subject();
    let user_data = ctx.roots.app_data.join(USER_DATA);
    let profile = match active_profile(&user_data) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return manual(
                format!(
                    "Orca のプロファイルの一覧 ({}) がまだ無い (Orca をまだ一度も起こしていない) ので、{subject}を書けない → ※ の手順の後で流し直す",
                    user_data.join("orca-profile-index.json").display()
                ),
                editor.first_run_note().to_string(),
            );
        }
        Err(e) => {
            return manual(
                format!("{e}。壊さないよう書かない → ※ の手順で直す"),
                editor.hand_note(),
            );
        }
    };
    let dir = user_data.join("profiles").join(&profile);
    let db_path = dir.join("profile-state.db");
    if !db_path.is_file() {
        return manual(
            format!(
                "Orca の profile {profile} の db ({}) がまだ無いので、{subject}を書けない → ※ の手順の後で流し直す",
                db_path.display()
            ),
            editor.first_run_note().to_string(),
        );
    }
    if !dir.join("profile-state.db.authority").is_file() {
        return manual(
            format!(
                "Orca の profile {profile} の db を正にした印 (profile-state.db.authority) が無い (Orca が書き込みで開くたびに置く印)。壊さないよう書かない → ※ の手順で直す"
            ),
            editor.hand_note(),
        );
    }
    let Some(shell) = find_powershell(ctx) else {
        return Outcome::new(
            Kind::Failed,
            format!(
                "PowerShell が見つからない (pwsh・powershell) ので、Orca の {subject} を確かめられない"
            ),
        );
    };
    let access_dir = user_data.join(access::ACCESS_DIR);
    let parts = match access::participants(&access_dir) {
        Ok(p) => p,
        Err(e) => return Outcome::new(Kind::Failed, format!("Orca の印を読めない ({e})")),
    };
    let owners = match access::maintenance_owners(&access_dir) {
        Ok(o) => o,
        Err(e) => return Outcome::new(Kind::Failed, format!("Orca の印を読めない ({e})")),
    };
    let read = match db::read(ctx.sys, &shell, &db_path, &pids(&parts, owners.as_deref())) {
        Ok(r) => r,
        Err(e) => {
            return Outcome::new(
                Kind::Failed,
                format!(
                    "Orca の profile {profile} の db ({}) を読めない ({e})",
                    db_path.display()
                ),
            );
        }
    };
    // 前に落ちた runner の印は、apply が片付ける (pid が使い回された・ホスト名の字が違うと、Orca は片付けずに起動を止めるため)
    let mut busy = Vec::new();
    let mut stale_left = false;
    let mut cleaned = false;
    match judge_lock(&read, owners.as_deref()) {
        Lock::Free => {}
        Lock::Stale(files) => {
            let maintenance = access_dir.join("maintenance");
            if mode.writes() {
                if let Err(e) = access::remove_stale(&access_dir, &files) {
                    return Outcome::new(
                        Kind::Failed,
                        format!("前に落ちた runner の印 (maintenance) を片付けられない ({e})"),
                    );
                }
                ctx.say(format!(
                    "前に落ちた runner の印を片付けました: {}",
                    maintenance.display()
                ));
                cleaned = true;
            } else {
                ctx.say(format!(
                    "!! 前に落ちた runner の印 (maintenance) が残っています: {} (Orca が起動しないことがあります。apply で片付けます)",
                    maintenance.display()
                ));
                stale_left = true;
            }
        }
        Lock::Held(b) => busy.extend(b),
    }
    let tag = match mode {
        Mode::DryRun { .. } => "[dry-run] ",
        _ => "",
    };
    let stale_shown = if stale_left {
        " (前に落ちた runner の印 (maintenance) が残っている。apply で片付ける)"
    } else {
        ""
    };
    let Some(snapshot) = &read.db else {
        return manual(
            format!(
                "Orca の profile {profile} の db がまだ無いので、{subject}を書けない{stale_shown} → ※ の手順の後で流し直す"
            ),
            editor.first_run_note().to_string(),
        );
    };
    let change = match plan(editor, snapshot, &profile) {
        Plan::Done => {
            ctx.say(editor.done_log(&profile));
            if stale_left {
                return Outcome::new(Kind::Fix, editor.done_stale_text(tag));
            }
            let cleaned_shown = if cleaned {
                "。前に落ちた runner の印を片付けた"
            } else {
                ""
            };
            return Outcome::new(Kind::Ok, editor.done_text(&profile, cleaned_shown));
        }
        Plan::NotYet(why) => {
            return manual(
                format!(
                    "Orca の profile {profile} はまだできていない ({why}) ので、{subject}を書けない{stale_shown} → ※ の手順の後で流し直す"
                ),
                editor.first_run_note().to_string(),
            );
        }
        Plan::Unexpected(why) => {
            return manual(
                format!(
                    "Orca の profile {profile} の db が確かめた形と違う ({why})。壊さないよう書かない{stale_shown} → ※ の手順で直す"
                ),
                editor.hand_note(),
            );
        }
        Plan::Write(c) => c,
    };
    let kind = editor.diff_kind(&change.edit);
    let head = editor.check_head(&change.edit);
    busy.extend(participants_busy(ctx, &read, &parts));
    busy.extend(cli_busy(ctx));
    let busy_shown = tell(ctx, &busy);
    match mode {
        Mode::Check | Mode::DryRun { .. } => {
            ctx.say(editor.check_log(tag, &db_path, &change.edit));
            if busy.is_empty() {
                Outcome::new(kind, format!("{tag}{head}{stale_shown}"))
            } else {
                Outcome::new(
                    kind,
                    format!(
                        "{tag}{head} (Orca が動いているので、apply の前に終える: {busy_shown}){stale_shown}"
                    ),
                )
                .note(editor.quit_note())
            }
        }
        Mode::Apply { .. } if !busy.is_empty() => {
            ctx.say("!! Orca が動いているので、Orca の db は書きません。動いている Orca は db を開いたまま、読んだ revision の続きで書くためです。");
            manual(
                editor.busy_text(&change.edit, &busy_shown),
                editor.quit_note().to_string(),
            )
        }
        Mode::Apply { .. } => apply(ctx, editor, &shell, &profile, &db_path, &access_dir, &read),
    }
}

/// Orca の maintenance を取り、読み直し、写してから書く
fn apply<E: SettingsEditor>(
    ctx: &mut Ctx,
    editor: &E,
    shell: &Path,
    profile: &str,
    db_path: &Path,
    access_dir: &Path,
    first: &db::Read,
) -> Outcome {
    let me = std::process::id();
    let own_start = first
        .alive
        .iter()
        .find(|a| a.pid == me)
        .and_then(|a| a.start_ms);
    let lock = match Maintenance::acquire(
        access_dir,
        &first.token,
        me,
        &first.host,
        own_start,
        editor.id(),
    ) {
        Ok(m) => m,
        Err(AcquireError::Held(p)) => {
            return manual(
                format!(
                    "Orca のプロファイルの保守の印 (maintenance) を、ほかの者が先に取ったので書かない ({}) → ※ の手順で直す",
                    p.display()
                ),
                editor.quit_note().to_string(),
            );
        }
        Err(AcquireError::Io(e)) => {
            return Outcome::new(
                Kind::Failed,
                format!("Orca の印 (maintenance) を取れない ({e})"),
            );
        }
    };
    ctx.say(format!(
        "Orca の印を取りました: {}",
        lock.owner_path().display()
    ));
    let result = write_locked(ctx, editor, shell, profile, db_path, access_dir);
    match lock.release() {
        Ok(()) => ctx.say("Orca の印を手放しました"),
        Err(e) => ctx.say(format!(
            "!! Orca の印を手放せませんでした ({e})。次の apply が片付けます (この runner が終わっていれば、次に起こした Orca も片付けます)"
        )),
    }
    result
}

/// 印を取った後の、読み直し・写し・書き込み
fn write_locked<E: SettingsEditor>(
    ctx: &mut Ctx,
    editor: &E,
    shell: &Path,
    profile: &str,
    db_path: &Path,
    access_dir: &Path,
) -> Outcome {
    let parts = match access::participants(access_dir) {
        Ok(p) => p,
        Err(e) => return Outcome::new(Kind::Failed, format!("Orca の印を読めない ({e})")),
    };
    let read = match db::read(ctx.sys, shell, db_path, &pids(&parts, None)) {
        Ok(r) => r,
        Err(e) => {
            return Outcome::new(
                Kind::Failed,
                format!("Orca の profile {profile} の db を読み直せない ({e})"),
            );
        }
    };
    let mut busy = participants_busy(ctx, &read, &parts);
    busy.extend(cli_busy(ctx));
    if !busy.is_empty() {
        let shown = tell(ctx, &busy);
        return manual(
            format!(
                "Orca が動き始めたので、Orca の {} は書かない ({shown}) → ※ の手順で直す",
                editor.subject()
            ),
            editor.quit_note().to_string(),
        );
    }
    let change = match read.db.as_ref().map(|d| plan(editor, d, profile)) {
        Some(Plan::Write(c)) => c,
        Some(Plan::Done) => {
            return Outcome::new(Kind::Ok, editor.done_reread_text());
        }
        Some(Plan::NotYet(why)) | Some(Plan::Unexpected(why)) => {
            return manual(
                format!(
                    "Orca の profile {profile} の db を読み直すと、書ける形でなかった ({why}) → ※ の手順で直す"
                ),
                editor.hand_note(),
            );
        }
        None => {
            return Outcome::new(
                Kind::Failed,
                format!("Orca の profile {profile} の db が読み直すと無かった"),
            );
        }
    };
    // 書く前の db を写す (-wal があれば一緒に。-shm は SQLite が作り直す)
    let mut backup = RunBackup::new(
        join_segments(&ctx.state_dir, editor.backup_rel()),
        KEEP_BACKUPS,
    );
    let wal = PathBuf::from(format!("{}-wal", db_path.display()));
    for p in [db_path, wal.as_path()] {
        if let Err(e) = backup.copy(p) {
            return Outcome::new(
                Kind::Failed,
                format!("{} を写せないので書かない ({e})", p.display()),
            );
        }
    }
    let copied = backup
        .dir()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    ctx.say(format!("書く前の db を写しました: {copied}"));
    let payload_file = join_segments(&ctx.state_dir, editor.payload_rel());
    if let Err(e) = fsutil::write_atomic(&payload_file, editor.payload(&change.edit).as_bytes()) {
        return Outcome::new(
            Kind::Failed,
            format!(
                "書く settings を {} に置けない ({e})",
                payload_file.display()
            ),
        );
    }
    let written = db::write(
        ctx.sys,
        shell,
        &db::WriteArgs {
            db: db_path,
            profile_id: profile,
            revision: change.revision,
            old_hash: &change.old_hash,
            new_hash: &change.hash,
            payload_file: &payload_file,
        },
    );
    let _ = std::fs::remove_file(&payload_file);
    match written {
        Ok(db::Written::Done { revision, .. }) => {
            ctx.say(editor.applied_log(profile, revision, &change.edit));
            Outcome::new(Kind::Ok, editor.applied_text(&change.edit, &copied))
        }
        Ok(db::Written::Conflict(why)) => Outcome::new(
            Kind::Failed,
            format!(
                "Orca の db を書く直前の確かめが合わなかった ({why}) ので書かなかった。流し直す"
            ),
        ),
        Err(e) => Outcome::new(Kind::Failed, format!("Orca の db を書けない ({e})")),
    }
}
