//! `pjp mq` (crate `pjp-mq`) の知らせの箱: 出来事 (`outbox.jsonl`) と、宛先ごとの届けた控え (`acks/<宛先の hash>.json`) の形と読み書き。
//!
//! 置き場は `<pjp の state>/mq/repos/<host>/<owner>/<repo>/`。出来事を書いて宛先の端末へ送るのは `pjp mq`、発言が届いたときに読み残しを
//! 会話の文脈へ差し込むのは hook (`pjp mark hook prompt`) で、宛先の見分けと控えの形はここの 1 つの実装を使う (2 つに分けると、同じ
//! 知らせが 2 度届くか、1 度も届かない)。
//!
//! - 出来事は追記だけ (1 行 1 件の JSON)。最後の行が途中で切れていても (書いている process が落ちた)、前の行は読める
//! - 1 つの出来事は、宛先ごとに 1 回だけ届ける。届け方は 3 つ (`pjp mq wait` が読む・端末へ送る・hook が差し込む) で、どれも控えに書いて
//!   から届ける ([`Acks`])。端末へ送る方は、送る前に [`AckState::Sending`] を書き、落ちても送り直さない (読む側の 2 つが拾う)
//! - 番の知らせ (`merge-turn`・`release-turn`) は、今の占有札 (`lease.json`) と合うときだけ見せる ([`turn_is_live`])。期限の切れた番を後から
//!   読んで merge・release しないため
//! - 形の版 (`schema`) が知っているものより新しいファイルは、読まずに止まる ([`check_schema`]。書き戻して壊さない)
//! - 錠 (`state.lock`) は、手元のファイルを読み書きする短い間だけ持つ。持ったまま外のコマンドを起こさない

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pjp_core::lock::{FileLock, lock_exclusive_for};
use pjp_core::text::{decode_text, sha256_hex, write_atomic};
use pjp_core::time::{Timestamp, parse_time};
use pjp_core::{Error, Result};
use serde_json::{Map, Value, json};

use crate::hc::Runner;

/// 手元のファイルの形の版。
pub const SCHEMA: u64 = 1;
/// 出来事のファイル。
pub const OUTBOX: &str = "outbox.jsonl";
/// 占有札のファイル。
pub const LEASE: &str = "lease.json";
/// 手元のファイルの錠を待つ長さ (持つのは短い読み書きの間だけなので、超えたら持ち主が止まっている)。
const STATE_LOCK_WAIT: Duration = Duration::from_secs(5);
/// 読む側が届いていない出来事として扱う長さ (秒)。これより古いものは見せない (控えもこの後に消える)。
pub const FRESH_SECS: i64 = 7 * 86_400;
/// 控えを残す長さ (秒)。[`FRESH_SECS`] より長くする (短いと、読んだ出来事が読み残しに戻る)。
const KEEP_ACKS_SECS: i64 = 30 * 86_400;
/// 送っている途中 ([`AckState::Sending`]) の控えを、送る process が落ちたとみるまでの長さ (秒)。
const SENDING_STALE_SECS: i64 = 600;
/// hook が読む出来事のファイルの末尾の長さ (バイト)。
const HOOK_TAIL: u64 = 256 * 1024;
/// hook が差し込む行の数の上限。
const HOOK_LINES: usize = 3;

/// `v` の形の版が、知っているものより新しければ失敗 (`what` は読んだもの)。版が無ければ [`SCHEMA`] とみる。
pub fn check_schema(v: &Value, what: &str) -> Result<()> {
    match v["schema"].as_u64() {
        Some(n) if n > SCHEMA => Err(Error::config(format!(
            "{what} は新しい形 (schema {n}) で書かれています。道具が古いので読みません (dotfiles を反映して pjp-tools を新しくする)"
        ))),
        _ => Ok(()),
    }
}

/// 日時の字 (日本時間の秒まで)。
pub fn iso(t: Timestamp) -> String {
    t.to_jst().iso_seconds()
}

/// 依頼した会話 (知らせの宛先)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallerInfo {
    /// どこから打ったか (`hc`・`orca`・`t3`・`cli`)。
    pub via: String,
    /// 会話のチケットの ID。
    pub ticket: Option<String>,
    /// hc の端末 (`t8`) または Orca の端末 handle (`term_…`)。
    pub terminal: Option<String>,
    /// マシンの名前。
    pub machine: Option<String>,
    /// ハブの種類 (`hc`・`orca`・`t3`。ハブの中のとき)。
    pub flavor: Option<String>,
    /// 会話の作業場所。
    pub worktree: Option<String>,
}

impl CallerInfo {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("via".to_owned(), json!(self.via));
        for (k, v) in [
            ("ticket", &self.ticket),
            ("terminal", &self.terminal),
            ("machine", &self.machine),
            ("flavor", &self.flavor),
            ("worktree", &self.worktree),
        ] {
            if let Some(v) = v {
                m.insert(k.to_owned(), json!(v));
            }
        }
        Value::Object(m)
    }

    pub fn from_json(v: &Value) -> Self {
        let get = |k: &str| {
            v[k].as_str()
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        };
        Self {
            via: get("via").unwrap_or_else(|| "cli".to_owned()),
            ticket: get("ticket"),
            terminal: get("terminal"),
            machine: get("machine"),
            flavor: get("flavor"),
            worktree: get("worktree"),
        }
    }

    /// 宛先の鍵 (控えのファイルの名前の元)。端末 → チケット → 作業場所の順に、あるもので決める。
    pub fn key(&self) -> String {
        let machine = self.machine.as_deref().unwrap_or_default();
        if let Some(t) = &self.terminal {
            let prefix = if self.via == "orca" { "orca" } else { "hc" };
            return format!("{prefix}:{machine}/{t}");
        }
        if let Some(t) = &self.ticket {
            return format!("ticket:{t}");
        }
        match &self.worktree {
            Some(d) => format!("dir:{machine}:{d}"),
            None => format!("via:{machine}:{}", self.via),
        }
    }

    /// `me` に届けてよい宛先か: 同じ端末か、同じチケット (端末が替わって続きをしている会話)。端末もチケットも無い宛先は作業場所で比べる。
    pub fn matches(&self, me: &CallerInfo) -> bool {
        let same = |a: &Option<String>, b: &Option<String>| a.is_some() && a == b;
        let machine_ok = match (&self.machine, &me.machine) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => true,
        };
        let via_ok = self.via == me.via || self.via.is_empty() || me.via.is_empty();
        if via_ok && same(&self.terminal, &me.terminal) && machine_ok {
            return true;
        }
        if same(&self.ticket, &me.ticket) {
            return true;
        }
        self.terminal.is_none()
            && self.ticket.is_none()
            && machine_ok
            && same(&self.worktree, &me.worktree)
    }

    /// 人に見せる名前 (`ABC-1 (t8)`)。
    pub fn label(&self) -> String {
        match (&self.ticket, &self.terminal) {
            (Some(k), Some(t)) => format!("{k} ({t})"),
            (Some(k), None) => k.clone(),
            (None, Some(t)) => t.clone(),
            (None, None) => self.worktree.clone().unwrap_or_else(|| self.via.clone()),
        }
    }
}

/// 出来事の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EventKind {
    /// PR が merge された。
    Merged,
    /// 依頼の PR を全部含む版が出た。
    Released,
    /// PR を直す (競合・check の失敗)。
    NeedsFix,
    /// 承認の後に PR の head が替わった (聞き直す)。
    StaleApproval,
    /// GitHub の決まりで進めない (draft・レビュー・保護)。
    Blocked,
    /// 機械で進められず、人の判断が要る。
    Escalated,
    /// 承認の期限が切れた。
    Expired,
    /// 取り消した。
    Canceled,
    /// PR が merge されずに閉じた。
    Withdrawn,
    /// この会話が release する番。
    ReleaseTurn,
    /// この会話が merge する番。
    MergeTurn,
}

impl EventKind {
    pub const ALL: [EventKind; 11] = [
        EventKind::Merged,
        EventKind::Released,
        EventKind::NeedsFix,
        EventKind::StaleApproval,
        EventKind::Blocked,
        EventKind::Escalated,
        EventKind::Expired,
        EventKind::Canceled,
        EventKind::Withdrawn,
        EventKind::ReleaseTurn,
        EventKind::MergeTurn,
    ];

    pub fn name(self) -> &'static str {
        match self {
            EventKind::Merged => "merged",
            EventKind::Released => "released",
            EventKind::NeedsFix => "needs-fix",
            EventKind::StaleApproval => "stale-approval",
            EventKind::Blocked => "blocked",
            EventKind::Escalated => "escalated",
            EventKind::Expired => "expired",
            EventKind::Canceled => "canceled",
            EventKind::Withdrawn => "withdrawn",
            EventKind::ReleaseTurn => "release-turn",
            EventKind::MergeTurn => "merge-turn",
        }
    }

    pub fn from_name(name: &str) -> Option<EventKind> {
        EventKind::ALL.into_iter().find(|k| k.name() == name)
    }

    /// 番の知らせか (依頼を終わらせず、会話に手を求める)。
    pub fn is_turn(self) -> bool {
        matches!(self, EventKind::ReleaseTurn | EventKind::MergeTurn)
    }

    /// 並べる順 (小さいほど先に見せる): 番 → 直すもの → 済んだもの。
    fn rank(self) -> u8 {
        match self {
            EventKind::ReleaseTurn | EventKind::MergeTurn => 0,
            EventKind::Merged | EventKind::Released => 2,
            _ => 1,
        }
    }
}

/// 出来事 1 件 ([`OUTBOX`] の 1 行)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEvent {
    pub id: String,
    pub at: Timestamp,
    pub kind: EventKind,
    /// `host/owner/repo`。
    pub repo: String,
    pub pr: Option<u64>,
    /// この出来事が終わらせる (番なら、番に当たる) 依頼の id。空なら知らせるだけ。
    pub intent_ids: Vec<String>,
    pub targets: Vec<CallerInfo>,
    /// それだけで読める 1 行。
    pub summary: String,
    /// 次にすること (無ければ None)。
    pub detail: Option<String>,
    pub tag: Option<String>,
    pub url: Option<String>,
    pub merge_sha: Option<String>,
}

impl OutboxEvent {
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "schema": SCHEMA,
            "id": self.id,
            "at": iso(self.at),
            "kind": self.kind.name(),
            "repo": self.repo,
            "intent_ids": self.intent_ids,
            "targets": self.targets.iter().map(CallerInfo::to_json).collect::<Vec<_>>(),
            "summary": self.summary,
        });
        if let Some(n) = self.pr {
            v["pr"] = json!(n);
        }
        for (k, s) in [
            ("detail", &self.detail),
            ("tag", &self.tag),
            ("url", &self.url),
            ("merge_sha", &self.merge_sha),
        ] {
            if let Some(s) = s {
                v[k] = json!(s);
            }
        }
        v
    }

    /// 形の合わない行は None (版が新しい行は [`check_schema`] が先に止める)。
    pub fn from_json(v: &Value) -> Option<Self> {
        let get = |k: &str| v[k].as_str().map(ToOwned::to_owned);
        Some(Self {
            id: get("id")?,
            at: parse_time(v["at"].as_str()?).ok()?,
            kind: EventKind::from_name(v["kind"].as_str()?)?,
            repo: get("repo").unwrap_or_default(),
            pr: v["pr"].as_u64(),
            intent_ids: str_list(&v["intent_ids"]),
            targets: v["targets"]
                .as_array()
                .map(|a| a.iter().map(CallerInfo::from_json).collect())
                .unwrap_or_default(),
            summary: get("summary").unwrap_or_default(),
            detail: get("detail"),
            tag: get("tag"),
            url: get("url"),
            merge_sha: get("merge_sha"),
        })
    }
}

/// 文字列の配列 (文字列でない要素は落とす)。
pub fn str_list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(ToOwned::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// 番の知らせ `ev` が、今の札 `lease` ([`LEASE`] の中身) と合っているか: 札の依頼が同じで、期限の内。番でない知らせは、いつも true。
pub fn turn_is_live(ev: &OutboxEvent, lease: Option<&Value>, now: Timestamp) -> bool {
    if !ev.kind.is_turn() {
        return true;
    }
    let Some(lease) = lease else {
        return false;
    };
    let purpose = match ev.kind {
        EventKind::MergeTurn => "merge",
        _ => "release",
    };
    let alive = lease["expires_at"]
        .as_str()
        .and_then(|t| parse_time(t).ok())
        .is_some_and(|t| t > now);
    alive
        && lease["purpose"].as_str() == Some(purpose)
        && str_list(&lease["intent_ids"]) == ev.intent_ids
}

/// 宛先 1 つへ届けた控えの状態。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckState {
    /// 端末へ送っている途中 (送る前に書く。落ちても送り直さない)。
    Sending,
    /// 端末へ送った。
    Pushed,
    /// 端末へ送れなかった (読む側が拾う)。
    Failed,
    /// `pjp mq wait`・`events`・hook が読んだ (期限の切れた番を畳んだものも)。
    Read,
}

impl AckState {
    fn name(self) -> &'static str {
        match self {
            AckState::Sending => "sending",
            AckState::Pushed => "pushed",
            AckState::Failed => "failed",
            AckState::Read => "read",
        }
    }

    fn from_name(name: &str) -> Option<AckState> {
        [
            AckState::Sending,
            AckState::Pushed,
            AckState::Failed,
            AckState::Read,
        ]
        .into_iter()
        .find(|s| s.name() == name)
    }
}

/// 控え 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ack {
    pub state: AckState,
    pub at: Timestamp,
    /// 書いた者 (`worker`・`wait`・`events`・`hook`) と、送れなかったわけ。
    pub by: String,
}

/// 宛先 1 つの控え (`acks/<宛先の hash>.json`)。出来事の id ごとに 1 件。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Acks {
    /// 宛先の鍵 ([`CallerInfo::key`])。
    pub dest: String,
    events: BTreeMap<String, Ack>,
}

impl Acks {
    pub fn get(&self, event: &str) -> Option<&Ack> {
        self.events.get(event)
    }

    pub fn set(&mut self, event: &str, state: AckState, at: Timestamp, by: &str) {
        self.events.insert(
            event.to_owned(),
            Ack {
                state,
                at,
                by: by.to_owned(),
            },
        );
    }

    /// 読む側にとって、まだ届いていないか (控えが無い・送れなかった・送る途中で落ちた)。
    pub fn unread(&self, event: &str, now: Timestamp) -> bool {
        match self.get(event) {
            None => true,
            Some(a) => match a.state {
                AckState::Failed => true,
                AckState::Sending => now.secs - a.at.secs > SENDING_STALE_SECS,
                AckState::Pushed | AckState::Read => false,
            },
        }
    }

    fn from_json(dest: &str, v: &Value) -> Self {
        let events = v["events"]
            .as_object()
            .map(|m| {
                m.iter()
                    .filter_map(|(id, a)| {
                        Some((
                            id.clone(),
                            Ack {
                                state: AckState::from_name(a["state"].as_str()?)?,
                                at: parse_time(a["at"].as_str()?).ok()?,
                                by: a["by"].as_str().unwrap_or_default().to_owned(),
                            },
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            dest: dest.to_owned(),
            events,
        }
    }

    fn to_json(&self) -> Value {
        let events: Map<String, Value> = self
            .events
            .iter()
            .map(|(id, a)| {
                (
                    id.clone(),
                    json!({"state": a.state.name(), "at": iso(a.at), "by": a.by}),
                )
            })
            .collect();
        json!({"schema": SCHEMA, "dest": self.dest, "events": events})
    }
}

/// 読む人 ([`RepoBox::claim`])。
pub struct Reader<'a> {
    pub me: &'a CallerInfo,
    /// 待っている依頼の id (空なら `me` 宛てだけ)。
    pub ids: &'a [String],
    pub now: Timestamp,
    /// 控えに書く名前 (`wait`・`events`・`hook`)。
    pub by: &'a str,
    /// 返す数の上限 (None は全部)。残りは読んだことにしない。
    pub limit: Option<usize>,
    /// 出来事のファイルの末尾だけを読む長さ (None は全部)。
    pub tail: Option<u64>,
}

impl Reader<'_> {
    /// 出来事を届ける宛先の鍵 (自分宛ての宛先。id で待っているだけなら自分の鍵)。空なら自分のものでない。
    fn dests(&self, ev: &OutboxEvent) -> Vec<String> {
        let mine: Vec<String> = ev
            .targets
            .iter()
            .filter(|t| t.matches(self.me))
            .map(CallerInfo::key)
            .collect();
        if mine.is_empty() && ev.intent_ids.iter().any(|i| self.ids.contains(i)) {
            return vec![self.me.key()];
        }
        mine
    }

    fn fresh(&self, ev: &OutboxEvent) -> bool {
        self.now.secs - ev.at.secs <= FRESH_SECS
    }
}

/// [`RepoBox::claim`] の結果。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Claimed {
    /// 見せる出来事 (番 → 直すもの → 済んだもの。同じ順なら起きた順)。
    pub events: Vec<OutboxEvent>,
    /// 上限で残した数 (読んだことにしていない)。
    pub left: usize,
}

/// repo 1 つの箱。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoBox {
    /// `host/owner/repo`。
    pub slug: String,
    pub dir: PathBuf,
}

impl RepoBox {
    pub fn outbox(&self) -> PathBuf {
        self.dir.join(OUTBOX)
    }

    pub fn acks_file(&self, dest: &str) -> PathBuf {
        self.dir
            .join("acks")
            .join(format!("{}.json", dest_hash(dest)))
    }

    /// 手元のファイルを読み書きする間だけ持つ錠。1 手を進める錠 (`lock`) と一緒に取るなら、`lock` を先に取る。
    pub fn state_lock(&self) -> Result<FileLock> {
        let path = self.dir.join("state.lock");
        lock_exclusive_for(&path, STATE_LOCK_WAIT)?.ok_or_else(|| {
            Error::failure(format!(
                "{} のロックを {} 秒待っても取れません (ほかの pjp mq が止まっている)",
                path.display(),
                STATE_LOCK_WAIT.as_secs()
            ))
        })
    }

    /// 出来事 (と、読めなかった行の数)。`tail` があれば末尾のそのバイト数だけ読む。
    pub fn events(&self, tail: Option<u64>) -> Result<(Vec<OutboxEvent>, usize)> {
        let (lines, mut bad) = read_jsonl(&self.outbox(), tail)?;
        let mut out = Vec::with_capacity(lines.len());
        for v in &lines {
            match OutboxEvent::from_json(v) {
                Some(e) => out.push(e),
                None => bad += 1,
            }
        }
        Ok((out, bad))
    }

    /// 宛先 `dest` の控え (無ければ空)。
    pub fn acks(&self, dest: &str) -> Result<Acks> {
        let path = self.acks_file(dest);
        Ok(match read_json(&path)? {
            Some(v) => Acks::from_json(dest, &v),
            None => Acks {
                dest: dest.to_owned(),
                events: BTreeMap::new(),
            },
        })
    }

    /// 宛先の控えを書く (錠 [`RepoBox::state_lock`] を持って呼ぶ)。古い控えは消す。
    pub fn write_acks(&self, _held: &FileLock, acks: &Acks, now: Timestamp) -> Result<()> {
        let mut kept = acks.clone();
        kept.events
            .retain(|_, a| now.secs - a.at.secs <= KEEP_ACKS_SECS);
        write_json(&self.acks_file(&acks.dest), &kept.to_json())
    }

    /// 占有札の中身 (無ければ None)。
    pub fn lease(&self) -> Result<Option<Value>> {
        read_json(&self.dir.join(LEASE))
    }

    /// `who` に届いていない出来事を、控えを書かずに見る。
    fn scan(&self, who: &Reader<'_>) -> Result<Scan> {
        let mut out = Scan::default();
        let lease = self.lease()?;
        for ev in self.events(who.tail)?.0 {
            if !who.fresh(&ev) {
                continue;
            }
            let dests = who.dests(&ev);
            let mut unread = false;
            for d in &dests {
                if !out.acks.contains_key(d) {
                    out.acks.insert(d.clone(), self.acks(d)?);
                }
                unread |= out.acks.get(d).is_some_and(|a| a.unread(&ev.id, who.now));
            }
            if !unread {
                continue;
            }
            if turn_is_live(&ev, lease.as_ref(), who.now) {
                out.show.push((ev, dests));
            } else {
                out.expired.push((ev, dests));
            }
        }
        // sort_by_key は同じ順のものの並び (起きた順) を保つ
        out.show.sort_by_key(|(e, _)| e.kind.rank());
        Ok(out)
    }

    /// `who` に届いていない出来事 (控えは書かない。順は [`RepoBox::claim`] と同じ)。
    pub fn unread(&self, who: &Reader<'_>) -> Result<Vec<OutboxEvent>> {
        Ok(self.scan(who)?.show.into_iter().map(|(e, _)| e).collect())
    }

    /// `who` に届いていない出来事を、読んだと控えて返す。今の札と合わない番の知らせは、控えるだけで返さない。
    pub fn claim(&self, who: &Reader<'_>) -> Result<Claimed> {
        // 錠を取らずに先に見る (ふだんは読み残しが無いので、hook は錠を取らずに抜ける)
        let first = self.scan(who)?;
        if first.show.is_empty() && first.expired.is_empty() {
            return Ok(Claimed::default());
        }
        let held = self.state_lock()?;
        let mut found = self.scan(who)?;
        let left = who.limit.map_or(0, |n| found.show.len().saturating_sub(n));
        found.show.truncate(found.show.len() - left);
        for (ev, dests) in found.show.iter().chain(&found.expired) {
            for d in dests {
                if let Some(a) = found.acks.get_mut(d) {
                    a.set(&ev.id, AckState::Read, who.now, who.by);
                }
            }
        }
        if !(found.show.is_empty() && found.expired.is_empty()) {
            for a in found.acks.values() {
                self.write_acks(&held, a, who.now)?;
            }
        }
        Ok(Claimed {
            events: found.show.into_iter().map(|(e, _)| e).collect(),
            left,
        })
    }
}

/// [`RepoBox::scan`] の結果 (出来事と、届ける宛先の鍵)。
#[derive(Default)]
struct Scan {
    show: Vec<(OutboxEvent, Vec<String>)>,
    /// 今の札と合わない番の知らせ。
    expired: Vec<(OutboxEvent, Vec<String>)>,
    acks: BTreeMap<String, Acks>,
}

/// 宛先の鍵の hash (控えと待ち札のファイルの名前)。
pub fn dest_hash(dest: &str) -> String {
    let mut h = sha256_hex(dest.as_bytes());
    h.truncate(16);
    h
}

/// 箱の置き場 (`<pjp の state>/mq`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boxes {
    pub root: PathBuf,
}

impl Boxes {
    pub fn at(state_dir: &Path) -> Self {
        Self {
            root: state_dir.join("mq"),
        }
    }

    /// 箱が 1 つでもありうるか (`repos` のディレクトリを 1 回見るだけ)。
    pub fn exists(&self) -> bool {
        self.root.join("repos").is_dir()
    }

    /// 置き場のある repo (`repos/<host>/<owner>/<repo>/`) を名前の順に。
    pub fn repos(&self) -> Vec<RepoBox> {
        let mut out = Vec::new();
        for (host, h) in subdirs(&self.root.join("repos")) {
            for (owner, o) in subdirs(&h) {
                for (name, dir) in subdirs(&o) {
                    out.push(RepoBox {
                        slug: format!("{host}/{owner}/{name}"),
                        dir,
                    });
                }
            }
        }
        out
    }
}

fn subdirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(std::result::Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    out.sort();
    out
}

/// JSON のファイル 1 つ (無ければ None)。読めない・JSON でない・版が新しいのは失敗。
pub fn read_json(path: &Path) -> Result<Option<Value>> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(format!("{} を読めません", path.display()), &e)),
    };
    let v: Value = serde_json::from_str(&decode_text(&bytes))
        .map_err(|e| Error::failure(format!("{} を JSON として読めません: {e}", path.display())))?;
    check_schema(&v, &path.display().to_string())?;
    Ok(Some(v))
}

/// JSON のファイル 1 つを置き換える。
pub fn write_json(path: &Path, v: &Value) -> Result<()> {
    write_atomic(path, &format!("{v:#}\n"))
}

/// 1 行 1 件の JSON を読む (無いファイルは空)。返すのは読めた行と、読めなかった行の数。最後の行が改行で終わっていなければ、書いている
/// 途中とみて数えない。版の新しい行があれば失敗。
pub fn read_jsonl(path: &Path, tail: Option<u64>) -> Result<(Vec<Value>, usize)> {
    let io = |e: &std::io::Error| Error::io(format!("{} を読めません", path.display()), e);
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Vec::new(), 0)),
        Err(e) => return Err(io(&e)),
    };
    let len = file.metadata().map_err(|e| io(&e))?.len();
    let from = tail.map_or(0, |t| len.saturating_sub(t));
    // 途中の行から読み始めないよう、1 バイト前から読み、最初の改行までを捨てる
    let start = from.saturating_sub(1);
    file.seek(SeekFrom::Start(start)).map_err(|e| io(&e))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| io(&e))?;
    let text = String::from_utf8_lossy(&bytes);
    let body = if from > 0 {
        text.split_once('\n').map_or("", |(_, rest)| rest)
    } else {
        &text
    };
    let complete = body.is_empty() || body.ends_with('\n');
    let lines: Vec<&str> = body.lines().collect();
    let (mut out, mut bad) = (Vec::with_capacity(lines.len()), 0);
    for (i, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(line) {
            Ok(v) if v.is_object() => {
                check_schema(&v, &path.display().to_string())?;
                out.push(v);
            }
            _ if i + 1 == lines.len() && !complete => {}
            _ => bad += 1,
        }
    }
    Ok((out, bad))
}

/// 1 行足す (錠 [`RepoBox::state_lock`] を持って呼ぶ)。前の行が途中で切れていれば、改行を足してから書く。
pub fn append_jsonl(_held: &FileLock, path: &Path, v: &Value) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::io(format!("{} を作れません", dir.display()), &e))?;
    }
    let write = || -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(path)?;
        let mut line = String::new();
        if f.metadata()?.len() > 0 {
            let mut last = [0u8; 1];
            f.seek(SeekFrom::End(-1))?;
            f.read_exact(&mut last)?;
            if last[0] != b'\n' {
                line.push('\n');
            }
        }
        line.push_str(&v.to_string());
        line.push('\n');
        f.write_all(line.as_bytes())
    };
    write().map_err(|e| Error::io(format!("{} に書けません", path.display()), &e))
}

/// 端末へ送る知らせの文 `text` を、`<hc from="pjp-mq">…</hc>` で包む。hc が札を付けるのは、状態を報告しているエージェントの端末から
/// 送った文だけで (hc 0.1.23)、常駐からの文は素のまま届く。札が無いと、ハブの会話と hook (`pjp mark hook prompt`) がユーザーの発言と読み、
/// 答えを待つ印を外し、承認と取り違える。送る hc は [`crate::hc::Hc::unnamed`] で起こす (会話の端末から送るときに、札を二重にしない)。
pub fn tagged(text: &str) -> String {
    format!("<hc from=\"pjp-mq\">{text}</hc>")
}

/// 発言が届いたときに文脈へ差し込む 1〜3 行 (この端末かチケット宛ての読み残し。無ければ None)。読んだものは控える。hook が使うので、
/// 読めないファイルは note に出して飛ばす。呼ぶ前に [`Boxes::exists`] を見る。
pub fn prompt_note(
    r: &dyn Runner,
    boxes: &Boxes,
    me: &CallerInfo,
    note: &mut dyn FnMut(&str),
) -> Option<String> {
    let now = r.now().ok()?;
    let reader = |limit| Reader {
        me,
        ids: &[],
        now,
        by: "hook",
        limit: Some(limit),
        tail: Some(HOOK_TAIL),
    };
    let repos = boxes.repos();
    let total: usize = repos
        .iter()
        .filter_map(|b| b.unread(&reader(0)).ok())
        .map(|e| e.len())
        .sum();
    // 上限を超えるなら、1 行を残りの数に使う (見せない分は読んだことにしない)
    let room = if total > HOOK_LINES {
        HOOK_LINES - 1
    } else {
        HOOK_LINES
    };
    let (mut lines, mut left) = (Vec::new(), 0);
    for b in &repos {
        match b.claim(&reader(room - lines.len())) {
            Ok(c) => {
                lines.extend(c.events.iter().map(prompt_line));
                left += c.left;
            }
            Err(e) => note(&format!("pjp mq の知らせを読めない ({}): {e}", b.slug)),
        }
    }
    if left > 0 {
        lines.push(format!(
            "pjp mq: ほかに読み残しが {left} 件ある (pjp mq events --mine --ack で読む)"
        ));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// 出来事 1 件の 1 行。番の知らせは、することまで入れる。
fn prompt_line(e: &OutboxEvent) -> String {
    match &e.detail {
        Some(d) if e.kind.is_turn() => {
            format!("pjp mq: {} — {}", e.summary, d.lines().next().unwrap_or(""))
        }
        _ => format!("pjp mq: {}", e.summary),
    }
}

#[cfg(test)]
mod tests;
