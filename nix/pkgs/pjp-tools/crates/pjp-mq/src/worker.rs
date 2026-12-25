//! 常駐 ([`work`]) と、会話の待ち ([`wait`])。
//!
//! 常駐は、依頼があるときだけ hc の裏の端末で動く (`pjp mq submit`・`wait` が起こし、することが無くなって [`IDLE_SECS`] たてば終わる)。
//! 動いているのは錠 (`worker.lock`) を持っている 1 つだけ。hc の無いマシンでは、待っている会話 (`pjp mq wait`) が 1 手ずつ進める。
//!
//! 道具を新しくしたら、動いている常駐は自分で終わる ([`Placed`])。古い形のまま動き続けて、新しい道具と置き場を取り合わないため
//! (Windows の更新は、動いている exe の名前を変えて新しい exe を置くので、常駐は古い中身のまま動ける)。

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use pjp_core::lock::lock_exclusive_for;
use pjp_core::time::Timestamp;
use pjp_core::{Error, Result, exit, herdr};
use pjp_hc_child::hc::{Hc, Runner, strings};
use pjp_hc_child::mark::LABEL_ROLE;
use pjp_hc_child::mqbox::{Reader, turn_is_live};
use serde_json::{Value, json};

use crate::decide::escalation;
use crate::execute::{Tick, emit, facts, message, tick};
use crate::model::{
    CallerInfo, EventKind, OutboxEvent, RepoKey, exit_code, exit_code_of, iso, wait_code,
};
use crate::observe::Contains;
use crate::store::{LocalState, RepoStore, Store};
use crate::who::{self, OFF_ENV};

/// 常駐が、することの無いまま終わるまでの長さの既定 (秒)。手元の設定の `[worker]` の `idle_seconds` で変えられる。
pub const IDLE_SECS: i64 = 600;
/// GitHub を見直す間隔 (秒)。
const POLL_SECS: i64 = 15;
/// することが無いときに、手元の依頼を見る間隔。
const IDLE_POLL: Duration = Duration::from_secs(3);
/// GitHub を読めないときに空ける間隔の上限 (秒)。
const BACKOFF_MAX: i64 = 300;
/// 続けて読めなければ、待っている会話に知らせる回数。
const TROUBLE_LIMIT: u32 = 5;
/// 待ちが、届いた知らせを見る間隔。
const WAIT_POLL: Duration = Duration::from_secs(2);
/// 常駐を起こしてから、動き出したとみるまで待つ長さ (秒)。
const START_GRACE: i64 = 20;
/// 起こした常駐が続けて居つかなければ、待っている会話が自分で進める回数。
const START_LIMIT: u32 = 2;
/// 待つものの無い `wait` が、前に届いた知らせを言い直す古さの上限 (秒)。
const RETELL_SECS: i64 = 3600;
/// 常駐の hc の端末の名前。前の常駐が終わりきらないうちに起こし直すとき (道具の更新) は、重ならない 2 つ目を使う。
const NAMES: [&str; 2] = ["pjp-mq", "pjp-mq-2"];
/// 常駐の端末の役割 (label)。会話の役割 (`hub`・`child`) と別の値にし、herdr-app の会話の一覧に出さない。
pub const ROLE: &str = "mq";
/// 常駐を起こさない印の env (試験と、手で 1 手ずつ進めたいとき)。
const WORKER_ENV: &str = "PJP_MQ_WORKER";

/// 常駐の様子 ([`ensure`])。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Worker {
    /// もう動いている。
    Alive,
    /// 起こした。
    Started,
    /// 起こせない (わけ)。待っている会話が進める。
    Unavailable(String),
}

/// 常駐を起こす (`hc run --bg … -- pjp mq work`)。もう動いていれば何もしない。hc はホームを今のフォルダにして起こし
/// ([`herdr::command`])、会話の worktree を握らせない。
pub fn ensure(r: &dyn Runner, store: &Store) -> Worker {
    if r.env(WORKER_ENV).is_some_and(|v| v == "off") {
        return Worker::Unavailable(format!("{WORKER_ENV}=off"));
    }
    match store.worker_alive() {
        Ok(true) => return Worker::Alive,
        Ok(false) => {}
        Err(e) => return Worker::Unavailable(e.message().to_owned()),
    }
    if let Err(why) = hc_ready(r) {
        return Worker::Unavailable(why);
    }
    let role = format!("{LABEL_ROLE}={ROLE}");
    let mut why = String::new();
    for name in NAMES {
        let args = strings(&[
            "run",
            "--bg",
            "--no-parent",
            "--rm",
            "--no-notify",
            "--name",
            name,
            "--label",
            &role,
            "--",
            "pjp",
            "mq",
            "work",
        ]);
        match Hc::new(r).try_json(&args, Duration::from_secs(60)) {
            Ok(Ok(_)) => return Worker::Started,
            Ok(Err(f)) => {
                why = format!("hc run: {}", f.message);
                if f.kind != "name_taken" {
                    break;
                }
            }
            Err(e) => {
                why = e.message().to_owned();
                break;
            }
        }
    }
    Worker::Unavailable(why)
}

/// hc を使えるか。hc の端末の外では、core が動いているときだけ使う (止まっている core を、道具が起こさない)。
fn hc_ready(r: &dyn Runner) -> std::result::Result<(), String> {
    if r.which("hc").is_none() {
        return Err("hc が無い".to_owned());
    }
    if r.env("HC_TERMINAL_ID").is_some() {
        return Ok(());
    }
    let running = r
        .run(
            &herdr::command("hc")
                .args(["server", "status", "--json"])
                .timeout(Duration::from_secs(15)),
        )
        .ok()
        .filter(pjp_core::process::Output::success)
        .and_then(|o| serde_json::from_str::<Value>(o.stdout.trim()).ok())
        .is_some_and(|v| v["pid"].is_u64());
    if running {
        Ok(())
    } else {
        Err("hc の core が動いていない".to_owned())
    }
}

/// 置いてある `pjp-mq` の実体 (場所・更新の時刻・大きさ)。PATH の `pjp` の隣を見る。Nix では更新のたびに場所 (/nix/store/…) が、Windows では
/// 同じ場所の中身が替わる。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Placed(Option<(PathBuf, Option<SystemTime>, u64)>);

impl Placed {
    fn look(r: &dyn Runner) -> Self {
        let find = || {
            let entry = pjp_core::paths::real_path(&r.which("pjp")?).ok()?;
            let exe = entry.with_file_name(format!("pjp-mq{}", std::env::consts::EXE_SUFFIX));
            let exe = pjp_core::paths::real_path(&exe).ok()?;
            let meta = std::fs::metadata(&exe).ok()?;
            Some((exe, meta.modified().ok(), meta.len()))
        };
        Self(find())
    }

    /// 前に見たものと替わったか。今見つからないとき (更新の途中) は、替わっていないとみて次に見る。
    fn replaced(&self, now: &Placed) -> bool {
        now.0.is_some() && self.0.is_some() && self != now
    }
}

/// `pjp mq work`: 依頼のある repo を巡り、1 手ずつ進める。
pub fn work(r: &dyn Runner, out: &mut dyn Write) -> Result<u8> {
    if who::off(r) {
        let _ = writeln!(out, "{OFF_ENV}=off なので、常駐しない");
        return Ok(exit::OK);
    }
    let store = Store::open(r)?;
    let Some(lock) = lock_exclusive_for(&store.worker_lock(), Duration::from_secs(2))? else {
        let _ = writeln!(out, "もう常駐が動いている");
        return Ok(exit::OK);
    };
    // 手元の設定が壊れていても動き、進める手の中で「読めない」と会話に知らせる
    let idle_limit = match store.user_config() {
        Ok(c) => c.idle_seconds.unwrap_or(IDLE_SECS),
        Err(e) => {
            let _ = writeln!(out, "{e}");
            IDLE_SECS
        }
    };
    let started = Placed::look(r);
    let mut known = Contains::new();
    let mut trouble: BTreeMap<RepoKey, (u32, Timestamp)> = BTreeMap::new();
    let mut said: BTreeMap<RepoKey, Option<String>> = BTreeMap::new();
    // することが無くなった回の時刻 (今あるなら None)
    let mut idle_since: Option<Timestamp> = None;
    let _ = writeln!(out, "pjp mq の常駐を始めた ({})", iso(r.now()?));
    loop {
        let mut busy = false;
        let mut next: Option<Timestamp> = None;
        for repo in store.repos() {
            let now = r.now()?;
            if let Some((_, until)) = trouble.get(&repo.key)
                && now < *until
            {
                busy = true;
                next = earlier(next, Some(*until));
                continue;
            }
            match tick(r, &store, &repo, &mut known, Duration::ZERO) {
                Ok(Tick::Busy) => busy = true,
                Ok(Tick::Done(rep)) => {
                    busy |= rep.busy;
                    next = earlier(next, rep.next_eval_at);
                    say(out, now, &repo, &rep.lines, rep.waiting, &mut said);
                    match rep.trouble {
                        None => {
                            trouble.remove(&repo.key);
                        }
                        Some(why) => back_off(r, &store, &repo, &why, now, &mut trouble)?,
                    }
                }
                // 新しい形のファイル・壊れた設定など、待っても直らないもの。この repo は飛ばす
                Err(e) => say(
                    out,
                    now,
                    &repo,
                    &[],
                    Some(format!("進められない: {e}")),
                    &mut said,
                ),
            }
        }
        if started.replaced(&Placed::look(r)) {
            let _ = writeln!(out, "道具が新しくなったので終わる");
            drop(lock);
            if busy && let Worker::Unavailable(why) = ensure(r, &store) {
                let _ = writeln!(out, "新しい道具で起こし直せない: {why}");
            }
            return Ok(exit::OK);
        }
        let now = r.now()?;
        if busy {
            idle_since = None;
            let left = next.map_or(POLL_SECS, |t| (t.secs - now.secs).clamp(1, POLL_SECS));
            r.sleep(Duration::from_secs(left.unsigned_abs()));
        } else if now.secs - idle_since.get_or_insert(now).secs >= idle_limit {
            let _ = writeln!(out, "することが {idle_limit} 秒無かったので終わる");
            return Ok(exit::OK);
        } else {
            r.sleep(IDLE_POLL);
        }
    }
}

fn earlier(a: Option<Timestamp>, b: Option<Timestamp>) -> Option<Timestamp> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// したことと、替わったときだけ待つわけを出す。
fn say(
    out: &mut dyn Write,
    now: Timestamp,
    repo: &RepoStore,
    lines: &[String],
    waiting: Option<String>,
    said: &mut BTreeMap<RepoKey, Option<String>>,
) {
    let at = iso(now);
    let at = at.get(11..19).unwrap_or_default();
    for l in lines {
        let _ = writeln!(out, "{at} {l}");
    }
    if said.get(&repo.key) != Some(&waiting) {
        if let Some(w) = &waiting {
            let _ = writeln!(out, "{at} {}: {w}", repo.key);
        }
        said.insert(repo.key.clone(), waiting);
    }
}

/// GitHub (か設定) を読めなかった: 間隔を倍に空け、続けて [`TROUBLE_LIMIT`] 回なら、待っている会話に 1 回知らせる。
fn back_off(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    why: &str,
    now: Timestamp,
    trouble: &mut BTreeMap<RepoKey, (u32, Timestamp)>,
) -> Result<()> {
    let count = trouble.get(&repo.key).map_or(0, |(n, _)| *n) + 1;
    let gap = (POLL_SECS << count.min(5)).min(BACKOFF_MAX);
    trouble.insert(repo.key.clone(), (count, crate::decide::plus(now, gap)));
    if count == TROUBLE_LIMIT {
        let state = repo.load(store, now)?;
        let e = escalation(
            &state,
            None,
            &format!("続けて {count} 回 GitHub か設定を読めず、進められない ({why})"),
            format!(
                "ユーザーに伝える (gh の認証・ネットワーク・{} と手元の設定を見る)。読めるようになれば自分で続ける",
                crate::model::REPO_CONFIG
            ),
        );
        emit(store, repo, e, now)?;
        crate::execute::deliver(r, store, repo)?;
    }
    Ok(())
}

/// [`wait`] の頼み方。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaitOptions {
    /// None なら、置き場のある repo 全部。
    pub repo: Option<RepoKey>,
    /// 待つ依頼 (空なら、この会話の依頼の全部)。
    pub ids: Vec<String>,
    pub timeout_secs: i64,
    pub json: bool,
}

/// `pjp mq wait`: この会話の依頼に知らせが届くまで待ち、届いたものを出して、その種類の終了コードで終わる ([`wait_code`])。待っている間は、
/// 知らせを端末へ送らせない印を立てる。常駐がいなければ起こし、起こせなければ自分で 1 手ずつ進める。
///
/// 別の届け方で先に届いた知らせで、待ち続けることはしない: この会話がもう番を持っていれば、その番で終わる ([`held_turn`])。待つものが
/// 無ければ、前に届いた終わりを言い直す ([`finished`])。
pub fn wait(
    r: &dyn Runner,
    out: &mut dyn Write,
    me: &CallerInfo,
    opts: &WaitOptions,
) -> Result<u8> {
    let store = Store::open(r)?;
    let _standing = store.register_waiter(&me.key())?;
    let started = r.now()?;
    let deadline = crate::decide::plus(started, opts.timeout_secs);
    let mut known = Contains::new();
    let mut keeper = Keeper::default();
    loop {
        let now = r.now()?;
        let repos = match &opts.repo {
            Some(k) => vec![store.repo(k)],
            None => store.repos(),
        };
        let mut events = Vec::new();
        let mut states = Vec::new();
        let mut readable = Vec::new();
        let mut broken = None;
        for repo in repos {
            let who = Reader {
                me,
                ids: &opts.ids,
                now,
                by: "wait",
                limit: None,
                tail: None,
            };
            // 受け取った知らせは読んだと控えてあるので、続きの読み込みが落ちても見せる
            let loaded = repo.files.claim(&who).and_then(|c| {
                events.extend(c.events);
                repo.load(&store, now)
            });
            match loaded {
                Ok(s) => {
                    states.push(s);
                    readable.push(repo);
                }
                Err(e) => broken = Some(e),
            }
        }
        let left: Vec<String> = states
            .iter()
            .flat_map(|s| waited(s, me, &opts.ids))
            .collect();
        if events.is_empty() {
            events.extend(states.iter().filter_map(|s| held_turn(s, me, now)));
        }
        if !events.is_empty() {
            for repo in &readable {
                crate::labels::sync_for_repo(r, &store, repo, now);
            }
            let code = exit_code_of(events.iter().map(|e| e.kind));
            show(out, &events, &left, code, opts.json);
            return Ok(code);
        }
        // 名指しした repo が読めなければ失敗。全部を見ているときは、読めない repo (新しい形など) がほかの待ちを止めない
        if let Some(e) = broken
            && (opts.repo.is_some() || left.is_empty())
        {
            return Err(e);
        }
        if left.is_empty() {
            return finished(out, &states, me, now, opts);
        }
        if now >= deadline {
            show(out, &[], &left, wait_code::TIMEOUT, opts.json);
            return Ok(wait_code::TIMEOUT);
        }
        keeper.keep(r, &store, &readable, &mut known, out, now, opts.json)?;
        r.sleep(WAIT_POLL);
    }
}

/// 待っている依頼の見せ方 (この会話のものか、`ids` のもの)。
fn waited(s: &LocalState, me: &CallerInfo, ids: &[String]) -> Vec<String> {
    let wanted = |id: &str, c: &[CallerInfo]| {
        if ids.is_empty() {
            c.iter().any(|c| c.matches(me))
        } else {
            ids.iter().any(|i| i == id)
        }
    };
    let merges = s
        .pending_merges()
        .into_iter()
        .filter(|m| m.intent_ids.iter().any(|i| wanted(i, &m.callers)))
        .map(|m| format!("{} #{} の merge", s.key, m.pr));
    let releases = s
        .pending_releases()
        .into_iter()
        .filter(|q| wanted(&q.id, std::slice::from_ref(&q.caller)))
        .map(|q| {
            format!(
                "{} の release ({})",
                s.key,
                crate::decide::numbers(&q.requires)
            )
        });
    merges.chain(releases).collect()
}

/// この会話が今持っている番の知らせ。番は、札を返すまで待っても進まない (端末へ送られた後に待ちに入ったか、札を返さずに待ち直した)。
fn held_turn(s: &LocalState, me: &CallerInfo, now: Timestamp) -> Option<OutboxEvent> {
    let lease = s.lease.as_ref().filter(|l| l.is_turn())?.to_json();
    s.events
        .iter()
        .rev()
        .find(|e| e.kind.is_turn() && turn_is_live(e, Some(&lease), now))
        .filter(|e| e.targets.iter().any(|t| t.matches(me)))
        .cloned()
}

/// この会話の依頼を終わらせた最近の知らせ (PR ごとと release で、最後の 1 件ずつ。直して出し直した PR は、出し直した方だけ)。
fn last_told(s: &LocalState, me: &CallerInfo, now: Timestamp) -> Vec<OutboxEvent> {
    let mut last: BTreeMap<Option<u64>, &OutboxEvent> = BTreeMap::new();
    for e in &s.events {
        if !e.kind.is_turn()
            && !e.intent_ids.is_empty()
            && now.secs - e.at.secs <= RETELL_SECS
            && e.targets.iter().any(|t| t.matches(me))
        {
            last.insert(e.pr, e);
        }
    }
    last.into_values().cloned().collect()
}

/// 待つものがもう無い: 終わりを言い直す (知らせは、もう別の届け方で届いている)。頼まれた id があればその終わり、無ければこの会話の最近の
/// 終わり。
fn finished(
    out: &mut dyn Write,
    states: &[LocalState],
    me: &CallerInfo,
    now: Timestamp,
    opts: &WaitOptions,
) -> Result<u8> {
    if opts.ids.is_empty() {
        let told: Vec<OutboxEvent> = states.iter().flat_map(|s| last_told(s, me, now)).collect();
        if !opts.json {
            let _ = writeln!(
                out,
                "この会話の待っている依頼は無い{}",
                if told.is_empty() {
                    ""
                } else {
                    "。前に届いた知らせ:"
                }
            );
        }
        let code = exit_code_of(told.iter().map(|e| e.kind));
        show(out, &told, &[], code, opts.json);
        return Ok(code);
    }
    let known: BTreeSet<&str> = states
        .iter()
        .flat_map(|s| s.intents.iter().map(|i| i.id.as_str()))
        .collect();
    if let Some(id) = opts.ids.iter().find(|i| !known.contains(i.as_str())) {
        return Err(Error::config(format!(
            "依頼 {id} が見つかりません (pjp mq status で見る)"
        )));
    }
    let last: Vec<OutboxEvent> = states
        .iter()
        .flat_map(|s| s.events.iter())
        .filter(|e| !e.kind.is_turn() && e.intent_ids.iter().any(|i| opts.ids.contains(i)))
        .cloned()
        .collect();
    let code = exit_code_of(last.iter().map(|e| e.kind));
    show(out, &last, &[], code, opts.json);
    Ok(code)
}

/// 届いた知らせと、まだ待っている依頼を出す。
fn show(out: &mut dyn Write, events: &[OutboxEvent], left: &[String], code: u8, json: bool) {
    if json {
        let v = json!({
            "code": code,
            "events": events.iter().map(|e| {
                let mut v = e.to_json();
                v["code"] = json!(exit_code(e.kind));
                v
            }).collect::<Vec<_>>(),
            "waiting": left,
        });
        let _ = writeln!(out, "{v}");
        return;
    }
    for e in events {
        let _ = writeln!(out, "{}", message(e));
        if let Some(f) = facts(e) {
            let _ = writeln!(out, "{f}");
        }
    }
    if code == wait_code::TIMEOUT {
        let _ = writeln!(
            out,
            "まだ知らせが無い (待ちの時間切れ)。続けて待つなら打ち直す"
        );
    }
    if !left.is_empty() {
        let _ = writeln!(out, "まだ待っている: {}", left.join("・"));
    }
}

/// 待っている間、依頼を進める者を絶やさない。
#[derive(Default)]
struct Keeper {
    /// 常駐を起こした時刻と、起こしても居つかなかった回数。
    started: Option<Timestamp>,
    starts: u32,
    /// 自分で 1 手進めた時刻。
    ticked: Option<Timestamp>,
    said: bool,
}

impl Keeper {
    #[expect(clippy::too_many_arguments, reason = "待ちの loop の中だけの続き")]
    fn keep(
        &mut self,
        r: &dyn Runner,
        store: &Store,
        repos: &[RepoStore],
        known: &mut Contains,
        out: &mut dyn Write,
        now: Timestamp,
        quiet: bool,
    ) -> Result<()> {
        let since = |t: Option<Timestamp>| t.map_or(i64::MAX, |t| now.secs - t.secs);
        if since(self.started) < START_GRACE || since(self.ticked) < POLL_SECS {
            return Ok(());
        }
        let why = if self.starts >= START_LIMIT && !store.worker_alive()? {
            format!("常駐を {} 回起こしても、すぐ終わる", self.starts)
        } else {
            match ensure(r, store) {
                Worker::Alive => {
                    self.starts = 0;
                    return Ok(());
                }
                Worker::Started => {
                    self.started = Some(now);
                    self.starts += 1;
                    return Ok(());
                }
                Worker::Unavailable(why) => why,
            }
        };
        if !std::mem::replace(&mut self.said, true) && !quiet {
            let _ = writeln!(out, "常駐が無いので、待つ間は自分で進める ({why})");
        }
        self.ticked = Some(now);
        for repo in repos {
            // 読めないなどの困りごとは、待ち続ければ次に見直す。待っても直らないもの (新しい形など) は、ここで失敗にする
            if let Tick::Done(rep) = tick(r, store, repo, known, Duration::ZERO)?
                && !quiet
            {
                for l in rep.lines.iter().chain(&rep.trouble) {
                    let _ = writeln!(out, "  {l}");
                }
            }
        }
        Ok(())
    }
}

/// 種類を見せる名前に添える字 (`pjp mq events` の並び)。
pub fn mark(kind: EventKind) -> &'static str {
    match exit_code(kind) {
        wait_code::DONE => "済",
        wait_code::RELEASE_TURN | wait_code::MERGE_TURN => "番",
        wait_code::CLOSED => "終",
        _ => "!!",
    }
}

#[cfg(test)]
mod tests;
