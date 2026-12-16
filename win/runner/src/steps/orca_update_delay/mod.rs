//! orca-update-delay (order 98): Windows の Orca (道具の switch `windowsOrca`) の Settings → Updates の「Update delay」(公開からこの日数が
//! たつまで、Orca が新しい版を出さない) を、dotfiles の版の猶予 ([`DELAY_DAYS`]。手順 pin-updates の `GRACE_DAYS` と同じ 7 日) にする。
//! Windows にしか無い手順で、Orca を入れるのは手順 orca (order 97。`Install-Orca.ps1`)。
//!
//! 置き場所は Orca 1.4.286〜1.4.307 のソース (`stablyai/orca`) で確かめた:
//!
//! - 値は Orca の profile の SQLite (`%APPDATA%\orca\profiles\<profile>\profile-state.db`。WAL) の表 `profile_state_documents` の
//!   `domain = 'settings'` の行の `payload` (settings 全体の `JSON.stringify` の 1 行) の、最上位の key `updateDelayDays` (数)。無ければ 0
//!   (遅らせない) で、既定値は持たない (画面で選ぶと末尾に足される)。profile は `%APPDATA%\orca\orca-profile-index.json` の
//!   `activeProfileId` (読めなければ `.bak`。Orca の CLI と同じ)
//! - 行は `content_hash` (payload の UTF-8 の sha256 の 16 進) で確かめられ、合わないと Orca は壊れた文書とみなす。書くたびに行の
//!   `revision` と `profile_state_meta` の `revision` を同じ値 (前 + 1) にし、`BEGIN IMMEDIATE` の中で読んだ revision を確かめる
//!   (Orca の `writeProfileStateDomains`)
//! - 外から設定する公式の口は無い (動いている Orca の RPC `settings.update` は strict な schema で `updateDelayDays` を受けず、CLI にも
//!   設定のコマンドが無い)。Orca の CLI が Orca の止まっているときに settings を書く `orca agent hooks on|off` と同じ手順で書く
//!
//! 決め方:
//!
//! - Orca が動いている間は書かない。動いている Orca (画面の本体と orcad) は `%APPDATA%\orca\.profile-state-access\participants` に印を
//!   置くので、印の pid が生きていて、そのプロセスの名前が `orca` で始まれば動いているとみる (pid が Orca でないプロセスに使い回されて
//!   いれば、その印の Orca は終わっている)。ホスト名・OS の違う印、読めない印、ほかの maintenance も、動いているとみる。2 つ目の確かめと
//!   して Orca の CLI の `orca status --json` も見て、動いている・確かめられないなら書かない (CLI が無ければ見ない)
//! - apply は、Orca の CLI と同じく maintenance の印をこの runner の pid で取ってから読み直す ([`access`])。取った後は Orca が起動しない
//!   (起動しかけた Orca は「使用中」の窓を出して終える)。印には Orca が読み飛ばす目印 (この手順の名前と runner が作られた時刻) を書き、
//!   前に落ちた runner の印 (pid が無い・使い回された・今の runner の pid) は次の apply が片付ける (pid が使い回されると、Orca は片付けずに
//!   起動を止める)。check と dry-run は知らせるだけで、印も取らず消さない
//! - 書く前に db (と、あれば -wal) を `%LOCALAPPDATA%\dotfiles\state\orca-update-delay\backup\<UTC の時刻>-<pid>\` に写す (新しい方から
//!   [`KEEP_BACKUPS`] 回分)
//! - 値だけを差し替え (無ければ末尾に足し)、ほかのバイトは変えない ([`json`])。読み直した値が [`DELAY_DAYS`] なら書かない
//! - 確かめた形 (表の形の版 3・列・profile id・hash・`.authority` の印) と違えば書かず、画面で選ぶよう ※ で出す。profile がまだできて
//!   いない (一覧・db・settings・ui が無い・settings が telemetry だけ (Orca が初めて読むときに既定値を入れる profile)・古い表の形) ときも
//!   書かず、Orca を一度起こして終えるよう ※ で出す
//!
//! SQLite は Windows に入っている `winsqlite3.dll` を PowerShell で呼ぶ ([`db`])。check と dry-run は読むだけ。dotfiles-private の
//! docs/adr/160_win_orca_update_delay_*。

mod access;
mod db;
mod json;
#[cfg(test)]
mod tests;

use super::ps1::find_powershell;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok};
use crate::context::{Ctx, join_segments};
use crate::fsutil::{self, RunBackup};
use crate::report::Kind;
use access::{AcquireError, Maintenance, Participant};
use std::path::{Path, PathBuf};

/// 手順の名前
pub const ID: &str = "orca-update-delay";
/// Orca の Update delay にする日数 (dotfiles の版の猶予と同じ。Orca は 1〜90 を受ける)
pub const DELAY_DAYS: u64 = super::pin_updates::GRACE_DAYS;
/// settings の key
const KEY: &str = "updateDelayDays";
/// 確かめた表の形の版 (`PRAGMA user_version`)
const SCHEMA_VERSION: i64 = 3;
/// `%APPDATA%` の下の Orca の userData
const USER_DATA: &str = "orca";
/// 写しの置き場 (記録の置き場からの相対。`/` 区切り)
const BACKUP_REL: &str = "orca-update-delay/backup";
/// 書く payload を書く本文に渡すファイル (記録の置き場からの相対。`/` 区切り。書いたら消す)
const PAYLOAD_REL: &str = "orca-update-delay/next-settings.json";
/// 写しを残す回数
pub const KEEP_BACKUPS: usize = 5;

/// Orca が動いているときの ※ の行 (終えるのは人が画面でする)
pub const QUIT_NOTE: &str = "[段 2: 画面] Orca を終える (× で閉じてもタスクトレイ (通知領域) に残って動き続けるので、トレイのアイコンからも終える)。終えたら dotfiles apply --steps orca-update-delay を流し直す";
/// profile がまだできていないときの ※ の行
pub const FIRST_RUN_NOTE: &str = "[段 2: 画面] Orca を一度起こしてから終え (タスクトレイからも)、dotfiles apply --steps orca-update-delay を流し直す";

/// 形が違うときの ※ の行 (runner は書かない)
pub fn hand_note() -> String {
    format!(
        "[段 2: 画面] runner は書かないので、Orca の Settings → Updates の Update delay で {DELAY_DAYS} days を選ぶ"
    )
}

pub struct OrcaUpdateDelay;

impl Step for OrcaUpdateDelay {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 98,
            title: "Orca の Update delay (公開からこの日数がたつまで新しい版を出さない) を dotfiles の版の猶予 (7 日) にする (Orca の profile の SQLite の settings の updateDelayDays。Orca が閉じているときだけ書く)",
            gate: Gate::Tool("windowsOrca"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        vec![row(ctx, mode)]
    }

    /// `Manual` 時に古い maintenance ロック (`Lock::Stale`) の削除が走るため、全 `Ok` のときのみスキップする。
    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_all_ok(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["orca", "orca-hub"]
    }
}

/// db を読んで決めたこと
#[derive(Clone, Debug, PartialEq, Eq)]
enum Plan {
    /// 揃っている
    Done,
    /// 書く
    Write(Change),
    /// profile がまだできていない (わけ)
    NotYet(String),
    /// 確かめた形と違う (わけ)
    Unexpected(String),
}

/// 書くもの
#[derive(Clone, Debug, PartialEq, Eq)]
struct Change {
    /// 前の値の字 (無ければ None)
    before: Option<String>,
    payload: String,
    hash: String,
    /// 読んだ meta の revision
    revision: i64,
    /// 読んだ settings の content_hash
    old_hash: String,
}

impl Change {
    /// 「Orca の Update delay が」に続く今の値
    fn before_shown(&self) -> String {
        match &self.before {
            Some(v) => format!(" {v} 日"),
            None => "無い (遅らせない)".to_string(),
        }
    }
}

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

/// db から決める (読むだけ)
fn plan(d: &db::Db, profile_id: &str) -> Plan {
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
    let members = match json::top_members(text) {
        Ok(m) => m,
        Err(e) => return odd(format!("settings を読めない ({e})")),
    };
    let hits: Vec<&json::Member> = members.iter().filter(|m| m.key == KEY).collect();
    let before_value = match hits.as_slice() {
        [] => None,
        [m] => {
            let raw = &text[m.value.clone()];
            match serde_json::from_str::<serde_json::Value>(raw) {
                Ok(serde_json::Value::Number(n)) if n.as_u64() == Some(DELAY_DAYS) => {
                    return Plan::Done;
                }
                Ok(serde_json::Value::Number(_)) => Some(raw.to_string()),
                _ => return odd(format!("settings の {KEY} が数でない ({raw})")),
            }
        }
        _ => return odd(format!("settings に {KEY} が {} つある", hits.len())),
    };
    let payload = match json::set_top_level(text, KEY, &DELAY_DAYS.to_string()) {
        Ok(p) => p,
        Err(e) => return odd(format!("settings を書き換えられない ({e})")),
    };
    // 書き換えたものを読み直し、key の外が同じで、key が日数になったことを確かめる
    let mut after: serde_json::Map<String, serde_json::Value> = match serde_json::from_str(&payload)
    {
        Ok(serde_json::Value::Object(m)) => m,
        _ => return odd("書き換えた settings が object として読めない".to_string()),
    };
    let mut rest = before.clone();
    rest.remove(KEY);
    if after.remove(KEY).and_then(|v| v.as_u64()) != Some(DELAY_DAYS) || after != rest {
        return odd("書き換えた settings を読み直すと、値の外が変わっている".to_string());
    }
    Plan::Write(Change {
        before: before_value,
        hash: fsutil::sha256_bytes(payload.as_bytes()),
        payload,
        revision,
        old_hash: old_hash.clone(),
    })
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

/// maintenance の印を見立てる。この手順の目印があり、このホストの印で、pid が今の runner・無い・作られた時刻の違うプロセスに使い回された
/// ものは、前に落ちた runner の印 (消してよい)。ほかは持っているとみる (作られた時刻を読めない生きた pid も)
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
                if o.step.as_deref() == Some(access::STEP_MARK)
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
                        detail: format!("ほかの runner (PID {}) が Orca の印を持っています: {path}", o.pid),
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

/// Orca の CLI の `orca status --json` を待つ上限 (手順 orca-hub と同じ)
const STATUS_SECS: u64 = 30;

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

fn row(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let user_data = ctx.roots.app_data.join(USER_DATA);
    let profile = match active_profile(&user_data) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return manual(
                format!(
                    "Orca のプロファイルの一覧 ({}) がまだ無い (Orca をまだ一度も起こしていない) ので、Update delay を書けない → ※ の手順の後で流し直す",
                    user_data.join("orca-profile-index.json").display()
                ),
                FIRST_RUN_NOTE.to_string(),
            );
        }
        Err(e) => {
            return manual(
                format!("{e}。壊さないよう書かない → ※ の手順で直す"),
                hand_note(),
            );
        }
    };
    let dir = user_data.join("profiles").join(&profile);
    let db_path = dir.join("profile-state.db");
    if !db_path.is_file() {
        return manual(
            format!(
                "Orca の profile {profile} の db ({}) がまだ無いので、Update delay を書けない → ※ の手順の後で流し直す",
                db_path.display()
            ),
            FIRST_RUN_NOTE.to_string(),
        );
    }
    if !dir.join("profile-state.db.authority").is_file() {
        return manual(
            format!(
                "Orca の profile {profile} の db を正にした印 (profile-state.db.authority) が無い (Orca が書き込みで開くたびに置く印)。壊さないよう書かない → ※ の手順で直す"
            ),
            hand_note(),
        );
    }
    let Some(shell) = find_powershell(ctx) else {
        return Outcome::new(
            Kind::Failed,
            "PowerShell が見つからない (pwsh・powershell) ので、Orca の Update delay を確かめられない",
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
                "Orca の profile {profile} の db がまだ無いので、Update delay を書けない{stale_shown} → ※ の手順の後で流し直す"
            ),
            FIRST_RUN_NOTE.to_string(),
        );
    };
    let change = match plan(snapshot, &profile) {
        Plan::Done => {
            ctx.say(format!(
                "登録済みです: Orca の profile {profile} の settings の {KEY} は {DELAY_DAYS}"
            ));
            if stale_left {
                return Outcome::new(
                    Kind::Fix,
                    format!(
                        "{tag}Orca の Update delay は {DELAY_DAYS} 日。前に落ちた runner の印 (maintenance) が残っている (Orca が起動しないことがある) → apply で片付ける"
                    ),
                );
            }
            let cleaned_shown = if cleaned {
                "。前に落ちた runner の印を片付けた"
            } else {
                ""
            };
            return Outcome::new(
                Kind::Ok,
                format!(
                    "Orca の Update delay は {DELAY_DAYS} 日 (profile {profile} の settings の {KEY}){cleaned_shown}"
                ),
            );
        }
        Plan::NotYet(why) => {
            return manual(
                format!(
                    "Orca の profile {profile} はまだできていない ({why}) ので、Update delay を書けない{stale_shown} → ※ の手順の後で流し直す"
                ),
                FIRST_RUN_NOTE.to_string(),
            );
        }
        Plan::Unexpected(why) => {
            return manual(
                format!(
                    "Orca の profile {profile} の db が確かめた形と違う ({why})。壊さないよう書かない{stale_shown} → ※ の手順で直す"
                ),
                hand_note(),
            );
        }
        Plan::Write(c) => c,
    };
    let kind = if change.before.is_some() {
        Kind::Fix
    } else {
        Kind::Missing
    };
    let head = format!(
        "Orca の Update delay が{} → {DELAY_DAYS} 日にする",
        change.before_shown()
    );
    busy.extend(participants_busy(ctx, &read, &parts));
    busy.extend(cli_busy(ctx));
    let busy_shown = tell(ctx, &busy);
    match mode {
        Mode::Check | Mode::DryRun { .. } => {
            ctx.say(format!(
                "{tag}{KEY} を {DELAY_DAYS} にする (apply で): {} の settings",
                db_path.display()
            ));
            if busy.is_empty() {
                Outcome::new(kind, format!("{tag}{head}{stale_shown}"))
            } else {
                Outcome::new(
                    kind,
                    format!(
                        "{tag}{head} (Orca が動いているので、apply の前に終える: {busy_shown}){stale_shown}"
                    ),
                )
                .note(QUIT_NOTE)
            }
        }
        Mode::Apply { .. } if !busy.is_empty() => {
            ctx.say("!! Orca が動いているので、Orca の db は書きません。動いている Orca は db を開いたまま、読んだ revision の続きで書くためです。");
            manual(
                format!(
                    "Orca の Update delay が{}。Orca が動いているので {DELAY_DAYS} 日にしない ({busy_shown}) → ※ の手順で直す",
                    change.before_shown()
                ),
                QUIT_NOTE.to_string(),
            )
        }
        Mode::Apply { .. } => apply(ctx, &shell, &profile, &db_path, &access_dir, &read),
    }
}

/// Orca の maintenance を取り、読み直し、写してから書く
fn apply(
    ctx: &mut Ctx,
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
    let lock = match Maintenance::acquire(access_dir, &first.token, me, &first.host, own_start) {
        Ok(m) => m,
        Err(AcquireError::Held(p)) => {
            return manual(
                format!(
                    "Orca のプロファイルの保守の印 (maintenance) を、ほかの者が先に取ったので書かない ({}) → ※ の手順で直す",
                    p.display()
                ),
                QUIT_NOTE.to_string(),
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
    let result = write_locked(ctx, shell, profile, db_path, access_dir);
    match lock.release() {
        Ok(()) => ctx.say("Orca の印を手放しました"),
        Err(e) => ctx.say(format!("!! Orca の印を手放せませんでした ({e})。次の apply が片付けます (この runner が終わっていれば、次に起こした Orca も片付けます)")),
    }
    result
}

/// 印を取った後の、読み直し・写し・書き込み
fn write_locked(
    ctx: &mut Ctx,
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
                "Orca が動き始めたので、Orca の Update delay は書かない ({shown}) → ※ の手順で直す"
            ),
            QUIT_NOTE.to_string(),
        );
    }
    let change = match read.db.as_ref().map(|d| plan(d, profile)) {
        Some(Plan::Write(c)) => c,
        Some(Plan::Done) => {
            return Outcome::new(
                Kind::Ok,
                format!("Orca の Update delay は {DELAY_DAYS} 日 (読み直したら揃っていた)"),
            );
        }
        Some(Plan::NotYet(why)) | Some(Plan::Unexpected(why)) => {
            return manual(
                format!(
                    "Orca の profile {profile} の db を読み直すと、書ける形でなかった ({why}) → ※ の手順で直す"
                ),
                hand_note(),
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
    let mut backup = RunBackup::new(join_segments(&ctx.state_dir, BACKUP_REL), KEEP_BACKUPS);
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
    let payload_file = join_segments(&ctx.state_dir, PAYLOAD_REL);
    if let Err(e) = fsutil::write_atomic(&payload_file, change.payload.as_bytes()) {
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
            ctx.say(format!(
                "書きました: Orca の profile {profile} の settings の {KEY} を {DELAY_DAYS} (revision {revision})"
            ));
            Outcome::new(
                Kind::Ok,
                format!(
                    "Orca の Update delay を {DELAY_DAYS} 日にした (前は{})。次に起こした Orca から効く。書く前の db は {copied}",
                    match &change.before {
                        Some(v) => format!(" {v} 日"),
                        None => "無かった".to_string(),
                    }
                ),
            )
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
