//! 手元の置き場 (`<pjp の state>/mq/`) の読み書きと、承認の集まりのまとめ方。
//!
//! ```text
//! mq/
//!   repos/<host>/<owner>/<repo>/
//!     intents.jsonl   承認・取り消し・flush (追記だけ)
//!     outbox.jsonl    知らせ (追記だけ。形は pjp-hc-child の mqbox)
//!     acks/<hash>.json 宛先ごとの届けた控え
//!     lease.json      占有札 (無ければ誰も持っていない)
//!     circuit.json    止める印と遮断器
//!     view.json       見せるための写し
//!     lock            1 手を進める間の錠 (GitHub を読んで書くまで。1 つの repo で同時に 1 つの process)
//!     state.lock      手元のファイルを読み書きする短い間の錠
//!   waits/<hash>.<pid>-<n>.lock  待っている `pjp mq wait` が持つ錠 (端末へ送らずに任せる印)
//!   worker.lock       常駐 (`pjp mq work`) が持つ錠
//!   worker/           release 専用ワーカーの既定起動ディレクトリ
//!   log/YYYY-MM-DD.jsonl  したことの控え
//! ```
//!
//! 錠を両方取るときは `lock` → `state.lock` の順 (lib.rs)。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use pjp_core::lock::{FileLock, lock_exclusive_for, try_lock_exclusive};
use pjp_core::time::Timestamp;
use pjp_core::{Error, Result};
use pjp_hc_child::hc::Runner;
use pjp_hc_child::mqbox::{
    self, AckState, Boxes, LEASE, RepoBox, append_jsonl, read_json, read_jsonl, write_json,
};
use serde_json::Value;

use crate::decision_log::DecisionState;
use crate::model::{
    BranchUpdateRecord, CallerInfo, CircuitState, EventKind, HOST_CONFIG, HostWorker, Intent,
    IntentRecord, Lease, LeasePurpose, Level, MergeMethod, OutboxEvent, ReleaseMode, RepoKey,
    TrackedWorker, USER_CONFIG, UserConfig, View, iso, jst_date,
};

const INTENTS: &str = "intents.jsonl";
const CIRCUIT: &str = "circuit.json";
const VIEW: &str = "view.json";
const MIRROR_STATE: &str = "mirror_state.json";
const WORKERS: &str = "workers.json";
const BRANCH_UPDATES: &str = "branch_updates.json";
const DECISION_STATE: &str = "decision_state.json";
/// 警告 dedup キーの保持上限 (古いものから落とす)。
const MAX_MIRROR_WARNED: usize = 200;

/// PR ラベルミラーの軽量状態 (`mirror_state.json`)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MirrorState {
    /// 未完了の合成承認または要クリーンアップラベルが残っているか。
    pub has_work: bool,
    /// 監査ログへ出力済みの検証不合格キー (毎 tick の洪水防止)。
    pub warned: Vec<String>,
}

impl MirrorState {
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "schema": crate::model::SCHEMA,
            "has_work": self.has_work,
            "warned": self.warned,
        })
    }

    pub fn from_json(v: &Value) -> Self {
        Self {
            has_work: v["has_work"].as_bool().unwrap_or(false),
            warned: crate::model::str_list(&v["warned"]),
        }
    }

    /// `key` が未記録なら追加して `true` (既出なら `false`)。
    pub fn mark_warned(&mut self, key: &str) -> bool {
        if self.warned.iter().any(|k| k == key) {
            return false;
        }
        self.warned.push(key.to_owned());
        if self.warned.len() > MAX_MIRROR_WARNED {
            let excess = self.warned.len() - MAX_MIRROR_WARNED;
            self.warned.drain(..excess);
        }
        true
    }
}

static SEQ: AtomicU64 = AtomicU64::new(0);

/// 新しい id (`<unix の ms の hex>-<pid>-<連番>`)。
pub fn new_id(now: Timestamp) -> String {
    let ms = i128::from(now.secs) * 1000 + i128::from(now.nanos / 1_000_000);
    format!(
        "{:x}-{}-{}",
        ms.max(0),
        std::process::id(),
        SEQ.fetch_add(1, Ordering::SeqCst)
    )
}

/// 置き場の全体。
#[derive(Debug, Clone)]
pub struct Store {
    boxes: Boxes,
    /// 手元の設定 (`<XDG_CONFIG_HOME>/pjp/mq.toml`) の場所。
    config: PathBuf,
    /// その隣の、このホストだけの設定 (`mq.host.toml`) の場所。
    host_config: PathBuf,
}

impl Store {
    pub fn open(r: &dyn Runner) -> Result<Self> {
        Ok(Self {
            boxes: Boxes::at(&r.state_dir()?),
            config: r.config_dir()?.join(USER_CONFIG),
            host_config: r.config_dir()?.join(HOST_CONFIG),
        })
    }

    pub fn boxes(&self) -> &Boxes {
        &self.boxes
    }

    /// 置き場のある repo (名前の順)。repo の名前として読めないディレクトリは飛ばす。
    pub fn repos(&self) -> Vec<RepoStore> {
        self.boxes
            .repos()
            .into_iter()
            .filter_map(|b| {
                Some(RepoStore {
                    key: RepoKey::parse(&b.slug).ok()?,
                    files: b,
                })
            })
            .collect()
    }

    pub fn repo(&self, key: &RepoKey) -> RepoStore {
        RepoStore {
            files: RepoBox {
                slug: key.slug(),
                dir: key.dir(&self.boxes.root.join("repos")),
            },
            key: key.clone(),
        }
    }

    /// このホストだけの設定 (`mq.toml` の隣の `mq.host.toml`) の場所。
    pub fn host_config(&self) -> &Path {
        &self.host_config
    }

    /// 手元の設定 (`mq.toml` と `mq.host.toml`。無ければ空)。どちらかが壊れていれば失敗。
    pub fn user_config(&self) -> Result<UserConfig> {
        let mut out = read_config(&self.config, UserConfig::parse)?.unwrap_or_default();
        out.host = read_config(&self.host_config, HostWorker::parse)?;
        Ok(out)
    }

    /// 常駐の錠。
    pub fn worker_lock(&self) -> PathBuf {
        self.boxes.root.join("worker.lock")
    }

    /// release 専用ワーカーの既定起動ディレクトリ (`<pjp の state>/mq/worker`)。
    pub fn worker_dir(&self) -> PathBuf {
        self.boxes.root.join("worker")
    }

    /// 常駐が動いているか (錠を持っている process がいるか)。
    pub fn worker_alive(&self) -> Result<bool> {
        Ok(try_lock_exclusive(&self.worker_lock())?.is_none())
    }

    fn waits(&self) -> PathBuf {
        self.boxes.root.join("waits")
    }

    /// 待っている印を立てる (返りを持っている間だけ立つ。process が落ちれば消える)。
    pub fn register_waiter(&self, dest: &str) -> Result<Waiter> {
        for _ in 0..20 {
            let path = self.waits().join(format!(
                "{}.{}-{}.lock",
                mqbox::dest_hash(dest),
                std::process::id(),
                SEQ.fetch_add(1, Ordering::SeqCst)
            ));
            // 作ってから錠を取るまでの間に、ほかの process が「落ちた印」とみて消していることがある。消えていれば別の名前で立て直す
            if let Some(lock) = try_lock_exclusive(&path)?
                && path.exists()
            {
                return Ok(Waiter {
                    path,
                    lock: Some(lock),
                });
            }
        }
        Err(Error::failure(format!(
            "{} に待っている印を立てられません",
            self.waits().display()
        )))
    }

    /// 待っている印の立っている宛先の hash。持ち主の落ちた印は片付ける。
    pub fn live_waiters(&self) -> BTreeSet<String> {
        let mut live = BTreeSet::new();
        for e in std::fs::read_dir(self.waits())
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some((hash, rest)) = name.split_once('.') else {
                continue;
            };
            if !rest.ends_with(".lock") {
                continue;
            }
            match try_lock_exclusive(&e.path()) {
                Ok(Some(stale)) => {
                    drop(stale);
                    let _ = std::fs::remove_file(e.path());
                }
                // 読めない印は、待っているとみる (二重に送るより、送らない方がよい。読む側が拾う)
                Ok(None) | Err(_) => {
                    live.insert(hash.to_owned());
                }
            }
        }
        live
    }

    /// したことを控える (`log/YYYY-MM-DD.jsonl`。日本時間の日付)。
    pub fn audit(
        &self,
        now: Timestamp,
        repo: Option<&RepoKey>,
        what: &str,
        detail: Value,
    ) -> Result<()> {
        let path = self
            .boxes
            .root
            .join("log")
            .join(format!("{}.jsonl", jst_date(now)));
        let mut v =
            serde_json::json!({"schema": crate::model::SCHEMA, "at": iso(now), "what": what});
        if let Some(k) = repo {
            v["repo"] = serde_json::json!(k.slug());
        }
        v["detail"] = detail;
        let lock = self.boxes.root.join("log").join("log.lock");
        let held = lock_exclusive_for(&lock, Duration::from_secs(5))?
            .ok_or_else(|| Error::failure(format!("{} のロックを取れません", lock.display())))?;
        append_jsonl(&held, &path, &v)
    }

    /// 控えのある日の `log` のファイル (`YYYY-MM-DD` か、無ければ最後の日)。
    pub fn log_file(&self, date: Option<&str>) -> Option<PathBuf> {
        let dir = self.log_dir();
        if let Some(d) = date {
            return Some(dir.join(format!("{d}.jsonl")));
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".jsonl"))
            .collect();
        names.sort();
        names.last().map(|n| dir.join(n))
    }

    /// 監査ログの置き場 (`<pjp の state>/mq/log`)。
    pub fn log_dir(&self) -> PathBuf {
        self.boxes.root.join("log")
    }

    /// グラフ HTML の既定出力先 (`<pjp の state>/mq/graphs`)。
    pub fn graphs_dir(&self) -> PathBuf {
        self.boxes.root.join("graphs")
    }

    /// `now` (日本時間) を終端とする直近 `days` 日分の `(YYYY-MM-DD, パス)` を古い順に返す (存在しない日のファイルも含める)。
    pub fn log_files_for_days(&self, now: Timestamp, days: u32) -> Vec<(String, PathBuf)> {
        let dir = self.log_dir();
        let count = i64::from(days.max(1));
        let mut out = Vec::with_capacity(usize::try_from(count).unwrap_or(1));
        for offset in (0..count).rev() {
            let ts = Timestamp {
                secs: now.secs.saturating_sub(offset * 86_400),
                nanos: now.nanos,
            };
            let date = jst_date(ts);
            let path = dir.join(format!("{date}.jsonl"));
            out.push((date, path));
        }
        out
    }
}

/// 設定のファイル `path` を読んで `parse` に渡す (`parse` の 2 つ目は、誤りの文に出す場所)。無ければ None。
fn read_config<T>(path: &Path, parse: impl Fn(&str, &str) -> Result<T>) -> Result<Option<T>> {
    let at = path.display().to_string();
    match std::fs::read(path) {
        Ok(b) => parse(&pjp_core::text::decode_text(&b), &at).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(format!("{at} を読めません"), &e)),
    }
}

/// 待っている印 ([`Store::register_waiter`])。
#[derive(Debug)]
pub struct Waiter {
    path: PathBuf,
    lock: Option<FileLock>,
}

impl Drop for Waiter {
    fn drop(&mut self) {
        // 錠を外してから消す (Windows では、開いているファイルを消しても名前が残りうる)
        drop(self.lock.take());
        let _ = std::fs::remove_file(&self.path);
    }
}

/// repo 1 つの置き場。
#[derive(Debug, Clone)]
pub struct RepoStore {
    pub key: RepoKey,
    pub files: RepoBox,
}

impl RepoStore {
    /// 1 手を進める錠 (`limit` のうちに取れなければ None。ほかの process が進めている)。
    pub fn exec_lock(&self, limit: Duration) -> Result<Option<FileLock>> {
        lock_exclusive_for(&self.files.dir.join("lock"), limit)
    }

    pub fn append_intent(&self, rec: &IntentRecord) -> Result<()> {
        let held = self.files.state_lock()?;
        append_jsonl(
            &held,
            &self.files.dir.join(INTENTS),
            &rec.to_json(&self.key),
        )
    }

    pub fn append_event(&self, ev: &OutboxEvent) -> Result<()> {
        let held = self.files.state_lock()?;
        append_jsonl(&held, &self.files.outbox(), &ev.to_json())
    }

    /// 手元の今 (`store` は待っている印を見るため)。版の新しいファイルがあれば失敗。
    pub fn load(&self, store: &Store, now: Timestamp) -> Result<LocalState> {
        let (lines, bad_intents) = read_jsonl(&self.files.dir.join(INTENTS), None)?;
        let mut bad = bad_intents;
        let mut intents = Vec::with_capacity(lines.len());
        for v in &lines {
            match IntentRecord::from_json(v) {
                Some(i) => intents.push(i),
                None => bad += 1,
            }
        }
        let (events, bad_events) = self.files.events(None)?;
        bad += bad_events;
        let circuit = self.circuit()?;
        let mirror_state = self.mirror_state()?;
        let branch_updates = self.branch_updates()?;
        let mut s = LocalState {
            key: self.key.clone(),
            intents,
            events,
            lease: self.lease()?,
            circuit,
            waiting: BTreeSet::new(),
            unreachable: BTreeSet::new(),
            bad_lines: bad,
            mirror_has_work: mirror_state.has_work,
            worker_stuck: None,
            branch_updates,
        };
        let live = store.live_waiters();
        for c in s.pending_callers() {
            let key = c.key();
            if live.contains(&mqbox::dest_hash(&key)) {
                s.waiting.insert(key.clone());
            }
            if self.turn_failed_lately(&s.events, &key, now)? {
                s.unreachable.insert(key);
            }
        }
        Ok(s)
    }

    /// 宛先 `dest` への番の知らせを、しばらく前に送れなかったか (その宛先には番を渡さない)。
    fn turn_failed_lately(
        &self,
        events: &[OutboxEvent],
        dest: &str,
        now: Timestamp,
    ) -> Result<bool> {
        let acks = self.files.acks(dest)?;
        Ok(events.iter().rev().filter(|e| e.kind.is_turn()).any(|e| {
            acks.get(&e.id).is_some_and(|a| {
                a.state == AckState::Failed && now.secs - a.at.secs < UNREACHABLE_SECS
            })
        }))
    }

    pub fn lease(&self) -> Result<Option<Lease>> {
        Ok(self.files.lease()?.as_ref().and_then(Lease::from_json))
    }

    /// 札を取る。ほかの持ち主の生きた札があれば、書かずにその札を返す。同じ持ち主の同じ目的の札なら、期限を延ばす。
    pub fn take_lease(
        &self,
        want: Lease,
        now: Timestamp,
    ) -> Result<std::result::Result<Lease, Lease>> {
        let _held = self.files.state_lock()?;
        if let Some(cur) = self.lease()?.filter(|l| l.alive(now))
            && !(cur.owner == want.owner
                && cur.purpose == want.purpose
                && cur.intent_ids == want.intent_ids)
        {
            return Ok(Err(cur));
        }
        write_json(&self.files.dir.join(LEASE), &want.to_json())?;
        Ok(Ok(want))
    }

    /// 札を上書きする (呼び出し元が `exec_lock` を持ち、直前に自分が取った札の持ち主・端末住所を確定させるとき)。
    pub fn replace_lease(&self, want: Lease) -> Result<Lease> {
        let _held = self.files.state_lock()?;
        write_json(&self.files.dir.join(LEASE), &want.to_json())?;
        Ok(want)
    }

    /// 札を外す (無ければ何もしない)。
    pub fn drop_lease(&self) -> Result<()> {
        let _held = self.files.state_lock()?;
        let path = self.files.dir.join(LEASE);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(Error::io(format!("{} を消せません", path.display()), &e))
            }
            _ => Ok(()),
        }
    }

    pub fn circuit(&self) -> Result<CircuitState> {
        Ok(read_json(&self.files.dir.join(CIRCUIT))?
            .map(|v| CircuitState::from_json(&v))
            .unwrap_or_default())
    }

    /// `circuit.json` を読み直して `change` で変え、書く。`change` の中で錠を取らない・外のコマンドを起こさない。
    pub fn update_circuit<T>(&self, change: impl FnOnce(&mut CircuitState) -> T) -> Result<T> {
        let _held = self.files.state_lock()?;
        let mut c = self.circuit()?;
        let out = change(&mut c);
        write_json(&self.files.dir.join(CIRCUIT), &c.to_json())?;
        Ok(out)
    }

    pub fn write_view(&self, v: &View) -> Result<()> {
        let _held = self.files.state_lock()?;
        write_json(&self.files.dir.join(VIEW), &v.to_json())
    }

    pub fn view(&self) -> Result<Option<Value>> {
        read_json(&self.files.dir.join(VIEW))
    }

    pub fn mirror_state(&self) -> Result<MirrorState> {
        Ok(read_json(&self.files.dir.join(MIRROR_STATE))?
            .map(|v| MirrorState::from_json(&v))
            .unwrap_or_default())
    }

    /// `mirror_state.json` を読み直して `change` で変え、必要時だけ書く (`mirror.enabled = false` で空ならファイルを作らない)。
    pub fn update_mirror_state<T>(&self, change: impl FnOnce(&mut MirrorState) -> T) -> Result<T> {
        let _held = self.files.state_lock()?;
        let path = self.files.dir.join(MIRROR_STATE);
        let existed = path.exists();
        let mut m = self.mirror_state()?;
        let out = change(&mut m);
        if existed || m.has_work || !m.warned.is_empty() {
            write_json(&path, &m.to_json())?;
        }
        Ok(out)
    }

    /// 占有札から引き継いで片付けを追跡している release 専用ワーカーの一覧 (`workers.json`)。
    pub fn tracked_workers(&self) -> Result<Vec<TrackedWorker>> {
        let Some(v) = read_json(&self.files.dir.join(WORKERS))? else {
            return Ok(Vec::new());
        };
        Ok(v["workers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(TrackedWorker::from_json)
            .collect())
    }

    /// `workers.json` を読み直して `change` で変え、必要時だけ書く (空かつ未作成ならファイルを作らない)。
    pub fn update_tracked_workers<T>(
        &self,
        change: impl FnOnce(&mut Vec<TrackedWorker>) -> T,
    ) -> Result<T> {
        let _held = self.files.state_lock()?;
        let path = self.files.dir.join(WORKERS);
        let existed = path.exists();
        let mut list = self.tracked_workers()?;
        let out = change(&mut list);
        if list.is_empty() {
            if existed {
                let _ = std::fs::remove_file(&path);
            }
        } else {
            let items: Vec<Value> = list.iter().map(TrackedWorker::to_json).collect();
            write_json(
                &path,
                &serde_json::json!({
                    "schema": crate::model::SCHEMA,
                    "workers": items,
                }),
            )?;
        }
        Ok(out)
    }

    /// release 専用ワーカー 1 件を追跡一覧 (`workers.json`) へ登録する (同一端末/worktree/名前があれば更新)。
    pub fn record_tracked_worker(&self, entry: TrackedWorker) -> Result<()> {
        self.update_tracked_workers(|list| {
            let same = |a: &TrackedWorker, b: &TrackedWorker| {
                a.worker.name == b.worker.name
                    || (a.worker.terminal.is_some() && a.worker.terminal == b.worker.terminal)
                    || (a.worker.worktree.is_some() && a.worker.worktree == b.worker.worktree)
            };
            if let Some(existing) = list.iter_mut().find(|w| same(w, &entry)) {
                *existing = entry;
            } else {
                list.push(entry);
            }
        })
    }

    /// 自動 `update-branch` の追跡状態 (`branch_updates.json`。PR 番号 → 状態)。
    pub fn branch_updates(&self) -> Result<BTreeMap<u64, BranchUpdateRecord>> {
        let Some(v) = read_json(&self.files.dir.join(BRANCH_UPDATES))? else {
            return Ok(BTreeMap::new());
        };
        let mut out = BTreeMap::new();
        for item in v["prs"].as_array().into_iter().flatten() {
            if let Some(rec) = BranchUpdateRecord::from_json(item) {
                out.insert(rec.pr, rec);
            }
        }
        Ok(out)
    }

    /// `branch_updates.json` を読み直して `change` で変え、必要時だけ書く (空かつ未作成ならファイルを作らない)。
    pub fn update_branch_updates<T>(
        &self,
        change: impl FnOnce(&mut BTreeMap<u64, BranchUpdateRecord>) -> T,
    ) -> Result<T> {
        let _held = self.files.state_lock()?;
        let path = self.files.dir.join(BRANCH_UPDATES);
        let existed = path.exists();
        let mut map = self.branch_updates()?;
        let out = change(&mut map);
        if map.is_empty() {
            if existed {
                let _ = std::fs::remove_file(&path);
            }
        } else {
            let items: Vec<Value> = map.values().map(BranchUpdateRecord::to_json).collect();
            write_json(
                &path,
                &serde_json::json!({
                    "schema": crate::model::SCHEMA,
                    "prs": items,
                }),
            )?;
        }
        Ok(out)
    }

    /// 構造化意思決定ログのエッジトリガ重複抑止状態 (`decision_state.json`)。
    pub fn decision_state(&self) -> Result<DecisionState> {
        Ok(read_json(&self.files.dir.join(DECISION_STATE))?
            .map(|v| DecisionState::from_json(&v))
            .unwrap_or_default())
    }

    /// `decision_state.json` を読み直して `change` で変え、必要時だけ書く (空かつ未作成ならファイルを作らない)。
    pub fn update_decision_state<T>(
        &self,
        change: impl FnOnce(&mut DecisionState) -> T,
    ) -> Result<T> {
        let _held = self.files.state_lock()?;
        let path = self.files.dir.join(DECISION_STATE);
        let existed = path.exists();
        let mut state = self.decision_state()?;
        let out = change(&mut state);
        if state.slots.is_empty() {
            if existed {
                let _ = std::fs::remove_file(&path);
            }
        } else {
            write_json(&path, &state.to_json())?;
        }
        Ok(out)
    }
}

/// 番の知らせを送れなかった宛先に、番を渡さない長さ (秒)。過ぎたら、もう一度渡してみる。
const UNREACHABLE_SECS: i64 = 600;

/// 手元の今 ([`crate::decide::decide`] の入力)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalState {
    pub key: RepoKey,
    pub intents: Vec<IntentRecord>,
    pub events: Vec<OutboxEvent>,
    pub lease: Option<Lease>,
    pub circuit: CircuitState,
    /// `pjp mq wait` で待っている宛先の鍵。
    pub waiting: BTreeSet<String>,
    /// 番の知らせを送れなかった宛先の鍵。
    pub unreachable: BTreeSet<String>,
    /// 読めなかった行の数。
    pub bad_lines: usize,
    /// 前回観測で未完了のミラー承認または要クリーンアップラベルが残っていたか。
    pub mirror_has_work: bool,
    /// release 専用ワーカーの端末を見て分かった、待っても版上げ PR ができないわけ。置き場からは分からないので [`RepoStore::load`] では None で、
    /// 端末を見る側 ([`crate::release_worker::stuck`]) が入れる。
    pub worker_stuck: Option<WorkerStuck>,
    /// 自動 `update-branch` の追跡状態 (`branch_updates.json`)。
    pub branch_updates: BTreeMap<u64, BranchUpdateRecord>,
}

/// release 専用ワーカーが、待っても版上げ PR を作らないわけ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerStuck {
    /// ログインを求める画面で止まっている (その片付けの途中も)。
    SignedOut,
    /// 端末の program がもう終わっている (終わり方)。
    Ended(String),
    /// 人の判断待ち (`pjp.asking` または Orca の `comment` `答え待ち: `) で停止している (問いの要旨)。
    Asking(String),
}

/// 同じ PR の待っている merge の依頼を 1 つにまとめたもの。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeRequest {
    pub pr: u64,
    /// 最新の承認の head・方法・期限。
    pub head: String,
    pub method: Option<MergeMethod>,
    pub expires_at: Timestamp,
    /// 最初の承認の順 (`intents.jsonl` の行) と時刻 (並ぶ順はこれで決まる)。
    pub order: usize,
    pub approved_at: Timestamp,
    /// 最新の承認の時刻 (期限と、check が出そろうのを待つ長さはここから数える)。
    pub latest_at: Timestamp,
    pub intent_ids: Vec<String>,
    /// 承認した会話 (重なりを除き、承認の順)。
    pub callers: Vec<CallerInfo>,
}

/// 待っている release の依頼 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseRequest {
    pub id: String,
    pub mode: ReleaseMode,
    pub max_level: Option<Level>,
    pub requires: Vec<u64>,
    pub expires_at: Timestamp,
    pub order: usize,
    pub approved_at: Timestamp,
    pub caller: CallerInfo,
}

impl LocalState {
    /// 終わった依頼の id (終わりの知らせが指すもの) と、取り消した依頼の id。
    fn closed(&self) -> BTreeSet<&str> {
        let told = self
            .events
            .iter()
            .filter(|e| !e.kind.is_turn())
            .flat_map(|e| e.intent_ids.iter());
        let canceled = self.intents.iter().flat_map(|i| match &i.intent {
            Intent::Cancel { intent_ids } => intent_ids.iter(),
            _ => std::slice::Iter::default(),
        });
        told.chain(canceled).map(String::as_str).collect()
    }

    /// 取り消したのに、まだ知らせていない依頼。
    pub fn untold_cancels(&self) -> Vec<&IntentRecord> {
        let told: BTreeSet<&str> = self
            .events
            .iter()
            .filter(|e| !e.kind.is_turn())
            .flat_map(|e| e.intent_ids.iter().map(String::as_str))
            .collect();
        let canceled: BTreeSet<&str> = self
            .intents
            .iter()
            .filter_map(|i| match &i.intent {
                Intent::Cancel { intent_ids } => Some(intent_ids.iter().map(String::as_str)),
                _ => None,
            })
            .flatten()
            .collect();
        self.intents
            .iter()
            .filter(|i| canceled.contains(i.id.as_str()) && !told.contains(i.id.as_str()))
            .collect()
    }

    /// 待っている merge の依頼 (PR ごとに 1 つ。最初の承認の順)。
    pub fn pending_merges(&self) -> Vec<MergeRequest> {
        let closed = self.closed();
        let mut by_pr: BTreeMap<u64, MergeRequest> = BTreeMap::new();
        for (order, rec) in self.intents.iter().enumerate() {
            let Intent::Merge {
                pr,
                head,
                method,
                expires_at,
            } = &rec.intent
            else {
                continue;
            };
            if closed.contains(rec.id.as_str()) {
                continue;
            }
            let m = by_pr.entry(*pr).or_insert_with(|| MergeRequest {
                pr: *pr,
                head: head.clone(),
                method: *method,
                expires_at: *expires_at,
                order,
                approved_at: rec.at,
                latest_at: rec.at,
                intent_ids: Vec::new(),
                callers: Vec::new(),
            });
            m.head.clone_from(head);
            m.method = method.or(m.method);
            m.expires_at = *expires_at;
            m.latest_at = rec.at;
            m.intent_ids.push(rec.id.clone());
            if !m.callers.iter().any(|c| c.key() == rec.caller.key()) {
                m.callers.push(rec.caller.clone());
            }
        }
        let mut out: Vec<MergeRequest> = by_pr.into_values().collect();
        out.sort_by_key(|m| m.order);
        out
    }

    /// 待っている release の依頼 (依頼の順)。
    pub fn pending_releases(&self) -> Vec<ReleaseRequest> {
        let closed = self.closed();
        self.intents
            .iter()
            .enumerate()
            .filter(|(_, rec)| !closed.contains(rec.id.as_str()))
            .filter_map(|(order, rec)| match &rec.intent {
                Intent::Release {
                    requires,
                    mode,
                    max_level,
                    expires_at,
                } => Some(ReleaseRequest {
                    id: rec.id.clone(),
                    mode: *mode,
                    max_level: *max_level,
                    requires: requires.clone(),
                    expires_at: *expires_at,
                    order,
                    approved_at: rec.at,
                    caller: rec.caller.clone(),
                }),
                _ => None,
            })
            .collect()
    }

    /// 待っている依頼があるか。
    pub fn has_pending(&self) -> bool {
        !self.pending_merges().is_empty() || !self.pending_releases().is_empty()
    }

    /// 見る PR の番号 (待っている merge と、release が待つ PR)。
    pub fn watched_prs(&self) -> BTreeSet<u64> {
        self.pending_merges()
            .iter()
            .map(|m| m.pr)
            .chain(
                self.pending_releases()
                    .iter()
                    .flat_map(|r| r.requires.clone()),
            )
            .collect()
    }

    /// 待っている依頼を出した会話 (重なりを除く。merge → release の順)。
    pub fn pending_callers(&self) -> Vec<CallerInfo> {
        let mut out: Vec<CallerInfo> = Vec::new();
        let merges = self.pending_merges();
        let releases = self.pending_releases();
        for c in merges
            .iter()
            .flat_map(|m| m.callers.iter())
            .chain(releases.iter().map(|q| &q.caller))
        {
            if !out.iter().any(|o| o.key() == c.key()) {
                out.push(c.clone());
            }
        }
        out
    }

    /// `purpose` の番のうち、実らなかったもの (札が切れた・届かなかった) を数える候補: 番を受けた会話が自分で返した (か取り消した) 番を除く。
    pub fn kept_turns(&self, purpose: LeasePurpose) -> impl Iterator<Item = &OutboxEvent> {
        self.turns(purpose).filter(|t| {
            !self.events.iter().any(|c| {
                c.kind == EventKind::Canceled
                    && c.at >= t.at
                    && !c.intent_ids.is_empty()
                    && c.intent_ids.iter().all(|i| t.intent_ids.contains(i))
            })
        })
    }

    /// `purpose` の番を渡した知らせ (起きた順)。
    pub fn turns(&self, purpose: LeasePurpose) -> impl Iterator<Item = &OutboxEvent> {
        let kind = match purpose {
            LeasePurpose::Merge => EventKind::MergeTurn,
            LeasePurpose::Release => EventKind::ReleaseTurn,
        };
        self.events.iter().filter(move |e| e.kind == kind)
    }

    /// `m` の現在の自動 `update-branch` 追跡状態 (`approved_head == m.head` のものだけ有効)。
    pub fn branch_update_for(&self, m: &MergeRequest) -> Option<&BranchUpdateRecord> {
        self.branch_updates
            .get(&m.pr)
            .filter(|u| u.approved_head == m.head)
    }

    /// `m` で現在承認済みの有効 head (自動追従でゼロトラスト検証済みの head があればそれ、無ければ承認時の `m.head`)。
    pub fn effective_head<'a>(&'a self, m: &'a MergeRequest) -> &'a str {
        self.branch_update_for(m)
            .map_or(m.head.as_str(), |u| u.accepted_head.as_str())
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 同じ PR の merge の依頼は、最新の head・期限と、承認した会話の集まりにまとめ、順は最初の承認で決まる
    //! - 終わりの知らせと取り消しが指す依頼は、待っているものに数えない。番の知らせは依頼を終わらせない
    //! - 札は 1 枚だけで、期限の切れた札は無いのと同じ。同じ持ち主は延ばせる
    //! - 待っている印は、持っている間だけ立ち、落ちた process の印は片付ける
    //! - 形の版の新しい依頼のファイルは失敗し、書き換えない
    //! - 手元の設定は、共通の mq.toml と、このホストだけの mq.host.toml の両方を読む (どちらも無くてよい。壊れていれば失敗)

    use super::*;
    use crate::testutil::{Fake, at, caller, merge, record, release};

    fn state(intents: Vec<IntentRecord>, events: Vec<OutboxEvent>) -> LocalState {
        LocalState {
            key: RepoKey::parse("owner/demo-repo").unwrap(),
            intents,
            events,
            lease: None,
            circuit: CircuitState::default(),
            waiting: BTreeSet::new(),
            unreachable: BTreeSet::new(),
            bad_lines: 0,
            mirror_has_work: false,
            worker_stuck: None,
            branch_updates: BTreeMap::new(),
        }
    }

    fn event(kind: EventKind, ids: &[&str]) -> OutboxEvent {
        OutboxEvent {
            id: format!("e-{}", ids.join("-")),
            at: at(0),
            kind,
            repo: "github.com/owner/demo-repo".to_owned(),
            pr: None,
            intent_ids: ids.iter().map(|s| (*s).to_owned()).collect(),
            targets: Vec::new(),
            summary: String::new(),
            detail: None,
            tag: None,
            url: None,
            merge_sha: None,
        }
    }

    #[test]
    fn merges_of_one_pr_are_one_request() {
        let s = state(
            vec![
                record("i1", 0, caller("ABC-1", "t1"), merge(12, 'a', 100)),
                record("i2", 1, caller("ABC-2", "t2"), merge(13, 'c', 100)),
                record("i3", 2, caller("ABC-3", "t3"), merge(12, 'b', 200)),
                record("i4", 3, caller("ABC-1", "t1"), merge(12, 'b', 300)),
            ],
            Vec::new(),
        );
        let m = s.pending_merges();
        assert_eq!(m.iter().map(|m| m.pr).collect::<Vec<_>>(), [12, 13]);
        assert_eq!(m[0].head, "b".repeat(40));
        assert_eq!(
            (m[0].order, m[0].approved_at, m[0].latest_at),
            (0, at(0), at(3))
        );
        assert_eq!(m[0].expires_at, at(300));
        assert_eq!(m[0].intent_ids, ["i1", "i3", "i4"]);
        let who: Vec<_> = m[0]
            .callers
            .iter()
            .map(|c| c.ticket.clone().unwrap())
            .collect();
        assert_eq!(who, ["ABC-1", "ABC-3"]);
        assert_eq!(s.pending_callers().len(), 3);
    }

    #[test]
    fn closing_events_and_cancels_end_requests_but_turns_do_not() {
        let intents = vec![
            record("i1", 0, caller("ABC-1", "t1"), merge(12, 'a', 100)),
            record("i2", 1, caller("ABC-1", "t1"), merge(13, 'a', 100)),
            record(
                "i3",
                2,
                caller("ABC-1", "t1"),
                release(&[12], ReleaseMode::Train, 100),
            ),
            record(
                "i4",
                3,
                caller("ABC-1", "t1"),
                release(&[13], ReleaseMode::Now, 100),
            ),
            record(
                "i5",
                4,
                caller("ABC-1", "t1"),
                Intent::Cancel {
                    intent_ids: vec!["i2".to_owned(), "i4".to_owned()],
                },
            ),
        ];
        let s = state(
            intents.clone(),
            vec![
                event(EventKind::MergeTurn, &["i1"]),
                event(EventKind::Merged, &["i1"]),
            ],
        );
        assert!(s.pending_merges().is_empty());
        let r = s.pending_releases();
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].id.as_str(), r[0].requires.as_slice()),
            ("i3", &[12][..])
        );
        assert_eq!(s.watched_prs().into_iter().collect::<Vec<_>>(), [12]);
        // 取り消しは、知らせるまで残る
        let untold: Vec<&str> = s.untold_cancels().iter().map(|i| i.id.as_str()).collect();
        assert_eq!(untold, ["i2", "i4"]);
        // 番の知らせだけなら待っているまま
        let s = state(intents, vec![event(EventKind::MergeTurn, &["i1"])]);
        assert_eq!(
            s.pending_merges().iter().map(|m| m.pr).collect::<Vec<_>>(),
            [12]
        );
    }

    #[test]
    fn one_lease_at_a_time() {
        let f = Fake::quiet();
        let store = Store::open(&f).unwrap();
        let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
        let lease = |owner: &str, until: i64| Lease {
            owner: owner.to_owned(),
            purpose: LeasePurpose::Release,
            acquired_at: at(0),
            expires_at: at(until),
            reason: String::new(),
            intent_ids: Vec::new(),
            dispatch: None,
            worker: None,
        };
        assert_eq!(repo.lease().unwrap(), None);
        assert!(repo.take_lease(lease("a", 100), at(0)).unwrap().is_ok());
        let cur = repo
            .take_lease(lease("b", 100), at(1))
            .unwrap()
            .unwrap_err();
        assert_eq!(cur.owner, "a");
        // 同じ持ち主は延ばせる。期限が切れたら、ほかの持ち主が取れる
        assert!(repo.take_lease(lease("a", 200), at(1)).unwrap().is_ok());
        assert_eq!(repo.lease().unwrap().unwrap().expires_at, at(200));
        assert!(repo.take_lease(lease("b", 300), at(200)).unwrap().is_ok());
        repo.drop_lease().unwrap();
        repo.drop_lease().unwrap();
        assert_eq!(repo.lease().unwrap(), None);
    }

    #[test]
    fn waiters_stand_only_while_held() {
        let f = Fake::quiet();
        let store = Store::open(&f).unwrap();
        let hash = mqbox::dest_hash("hc:host-a/t8");
        assert!(store.live_waiters().is_empty());
        let w = store.register_waiter("hc:host-a/t8").unwrap();
        assert!(store.live_waiters().contains(&hash));
        drop(w);
        assert!(store.live_waiters().is_empty());
        // 落ちた process の残した印は、片付けて数えない
        let stale = f.state().join("mq/waits").join(format!("{hash}.1-0.lock"));
        std::fs::write(&stale, "").unwrap();
        assert!(store.live_waiters().is_empty());
        assert!(!stale.exists());
    }

    #[test]
    fn files_survive_a_reload_and_newer_schema_stops() {
        let f = Fake::quiet();
        let store = Store::open(&f).unwrap();
        let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
        repo.append_intent(&record("i1", 0, caller("ABC-1", "t1"), merge(12, 'a', 100)))
            .unwrap();
        repo.update_circuit(|c| c.paused = true).unwrap();
        let s = repo.load(&store, at(1)).unwrap();
        assert_eq!(s.pending_merges().len(), 1);
        assert!(s.circuit.paused);
        assert_eq!(store.repos().len(), 1);
        assert_eq!(store.repos()[0].key, repo.key);
        // 新しい形の行があれば、読まずに失敗する
        let path = repo.files.dir.join(INTENTS);
        let before = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{before}{{\"schema\":2}}\n")).unwrap();
        let e = repo.load(&store, at(2)).unwrap_err();
        assert!(e.message().contains("道具が古い"), "{e}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{before}{{\"schema\":2}}\n")
        );
    }

    #[test]
    fn audit_goes_to_the_file_of_the_day() {
        let f = Fake::quiet();
        let store = Store::open(&f).unwrap();
        assert_eq!(store.log_file(None), None);
        store
            .audit(at(0), None, "tick", serde_json::json!({"a": 1}))
            .unwrap();
        let path = store.log_file(None).unwrap();
        assert!(path.ends_with("2026-11-16.jsonl"), "{}", path.display());
        let (lines, bad) = read_jsonl(&path, None).unwrap();
        assert_eq!((lines.len(), bad), (1, 0));
        assert_eq!(lines[0]["what"], "tick");
    }

    #[test]
    fn user_config_reads_both_files() {
        let f = Fake::quiet();
        let store = Store::open(&f).unwrap();
        let write = |name: &str, body: &str| {
            std::fs::create_dir_all(f.config()).unwrap();
            std::fs::write(f.config().join(name), body).unwrap();
        };
        assert_eq!(store.user_config().unwrap(), UserConfig::default());
        assert_eq!(store.host_config(), f.config().join("mq.host.toml"));

        // このホストだけの値 (BOM つきも) は、共通の設定が無くても読む
        let sample = crate::model::HOST_CONFIG_SAMPLE;
        write("mq.host.toml", &format!("\u{feff}{sample}"));
        let host = store.user_config().unwrap().host.unwrap();
        assert_eq!(host.cli, crate::model::WorkerCli::Claude);
        assert!(host.deployed);
        write("mq.toml", "schema = 1\n[worker]\nidle_seconds = 60\n");
        let both = store.user_config().unwrap();
        assert_eq!((both.idle_seconds, both.host), (Some(60), Some(host)));

        // 壊れていれば、共通の設定が壊れているときと同じく失敗にする
        write(
            "mq.host.toml",
            "schema = 1\n[release.worker]\nlevel = \"L2\"\n",
        );
        let e = store.user_config().unwrap_err();
        assert!(e.message().contains("mq.host.toml"), "{e}");
    }

    #[test]
    fn worker_daily_persists_across_reload_and_resets_next_day() {
        let f = Fake::quiet();
        let store = Store::open(&f).unwrap();
        let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
        assert_eq!(repo.circuit().unwrap().worker_daily_count(at(0)), 0);
        assert_eq!(
            repo.update_circuit(|c| c.record_worker_spawn(at(0)))
                .unwrap(),
            1
        );
        assert_eq!(
            repo.update_circuit(|c| c.record_worker_spawn(at(30)))
                .unwrap(),
            2
        );
        let loaded = repo.load(&store, at(60)).unwrap();
        assert_eq!(loaded.circuit.worker_daily_count(at(60)), 2);
        assert_eq!(loaded.circuit.worker_daily_count(at(86_400)), 0);
    }

    #[test]
    fn tracked_workers_persists_dedups_and_survives_reload() {
        use crate::model::{TrackedWorker, WorkerCli, WorkerLeaseRecord};

        let f = Fake::quiet();
        let store = Store::open(&f).unwrap();
        let repo = store.repo(&RepoKey::parse("owner/demo-repo").unwrap());
        assert!(repo.tracked_workers().unwrap().is_empty());

        let mk = |name: &str, terminal: Option<&str>, why: &str| TrackedWorker {
            worker: WorkerLeaseRecord {
                name: name.to_owned(),
                terminal: terminal.map(ToOwned::to_owned),
                space: Some("sp99".to_owned()),
                initial_terminal: Some("t98".to_owned()),
                worktree: None,
                backend: Some("hc".to_owned()),
                machine: None,
                cli: Some(WorkerCli::Agy),
                account: None,
                signed_out: Vec::new(),
                spawned_at: at(0),
            },
            intent_ids: vec!["r1".to_owned()],
            tracked_at: at(10),
            lease_dropped_why: why.to_owned(),
        };

        repo.record_tracked_worker(mk("pjp-mq-rel-demo-0001", Some("t99"), "初記録"))
            .unwrap();
        // 同じ name を再記録すると重複追加せず最新で置き換える
        repo.record_tracked_worker(mk("pjp-mq-rel-demo-0001", Some("t99"), "更新"))
            .unwrap();
        repo.record_tracked_worker(mk("pjp-mq-rel-demo-0002", Some("t100"), "2件目"))
            .unwrap();

        let list = repo.tracked_workers().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].worker.name, "pjp-mq-rel-demo-0001");
        assert_eq!(list[0].lease_dropped_why, "更新");
        assert_eq!(list[0].worker.initial_terminal.as_deref(), Some("t98"));
        assert_eq!(list[1].worker.name, "pjp-mq-rel-demo-0002");

        // 全件削除するとファイル自体も綺麗に消える
        repo.update_tracked_workers(|l| l.clear()).unwrap();
        assert!(repo.tracked_workers().unwrap().is_empty());
        assert!(!repo.files.dir.join(WORKERS).exists());
    }
}
