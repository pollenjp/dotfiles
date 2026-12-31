//! `pjp mq` の引数と、サブコマンドへの振り分け。

use std::collections::BTreeSet;
use std::io::Write;
use std::time::Duration;

use pjp_core::time::Timestamp;
use pjp_core::{Error, Result, exit};
use pjp_hc_child::args::{self, Parsed, Spec};
use pjp_hc_child::child::rules::{ChildRules, load_hub_child};
use pjp_hc_child::hc::Runner;
use pjp_hc_child::mqbox::{Reader, read_jsonl};
use serde_json::{Value, json};

use crate::decide::{EventDraft, numbers, plus, returned_event};
use crate::decision_log::{DecisionPhase, DecisionRecord, audit_decision};
use crate::execute::{
    Tick, emit, look_pr, look_resolved, message, preview_with_observe, tick, tick_with_observe,
};
use crate::model::{
    BaseKind, CallerInfo, EventKind, HostWorker, Intent, IntentRecord, Lease, LeasePurpose, Level,
    MergeMethod, OutboxEvent, ReleaseMode, RepoConfigSource, RepoKey, RepoVisibility,
    ResolvedConfig, TrackedWorker, WORKER_MODEL_DEFAULT, WorkerBackend, WorkerCli, WorkerDailyView,
    exit_code, iso, short,
};
use crate::observe::{Contains, clean};
use crate::release_worker::{
    REMOTE_DEFAULT_WORKER_DIR_DISPLAY, ResolvedBackend, ResolvedHcWorker, auto_fell_back_to_hc,
    check_given, inspect_found_worker, inspect_hc_worker_with_rules, list_candidates,
    resolve_backend_for, resolve_local_worker_dir, search_clis,
};
use crate::store::{RepoStore, Store, new_id};
use crate::who::{self, Me, OFF_ENV};
use crate::worker::{self, WaitOptions, Worker, mark};

mod status;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Release の exe に埋める key (入口 `pjp --version` と同じ値。手元と Nix の build は空)。
const KEY: Option<&str> = option_env!("PJP_TOOLS_KEY");
/// `pjp mq wait` の待ちの既定 (秒)。Claude Code の Bash の上限 (10 分) より短くする。
const WAIT_SECS: i64 = 540;
/// 1 手を進める錠を、コマンドが待つ長さ (進んでいる 1 手は、merge の時間切れまでかかりうる)。
const LOCK_WAIT: Duration = Duration::from_secs(180);

const USAGE: &str = "\
pjp mq — 同じ repo の PR の merge と release を、複数の会話から 1 本ずつ進める中央調停

会話は自分で merge・release せずに、ユーザーの承認を submit で出し、wait で知らせを待つ。道具は GitHub の今を見て、承認の順に
1 手ずつ進める (check を待つ PR は後ろの進められる PR が追い越す。release の途中は、ほかの merge を止める)。merge と release の
手を動かすのは、既定では番の回ってきた会話 (repo の .pjp/mq.toml で機械にできる。nix/README.md の「pjp mq」)。

使い方 (<R> は owner/repo か host/owner/repo。省くと、今の場所の origin の repo。--repo <R> でも渡せる):
  pjp mq submit merge <R> <PR>… [--head SHA] [--method merge|squash|rebase] [--evidence 文] [--via 道] [--ttl 秒] [--json]
         ユーザーが merge を承認した PR を出す。PR は 12・owner/repo#12・URL。--head は承認したときの head (省くと今の head。
         今の head と違えば断る)。--evidence はユーザーの承認の字、--via は承認の届いた道 (どちらも控えるだけ)。子の会話
         (pjp.role=child) からは断る
  pjp mq submit release <R> --requires <PR>[,<PR>…] [--mode train|now] [--max-level patch|minor|major]
         [--evidence 文] [--via 道] [--ttl 秒] [--json]
         ユーザーが承認した release を出す。PR が全部 merge された後に、ほかの会話の release とまとめて 1 回で出す (train。既定)。now は
         待たずに単独で出す (出し終えるまで、後から承認された PR を入れない)。--max-level は承認された版の段の上限
  pjp mq wait [<R>] [--id <依頼の id>]… [--mine] [--timeout 秒] [--json]
         知らせを待つ (既定は --mine で、この会話の依頼の全部。時間は 540 秒)。もう番を受けていれば、すぐその番で終わる。
         待つものが無ければ、前に届いた知らせを言い直して、その番号で終わる。終了コード: 0 merge・release が済んだ /
         20 PR を直す / 21 承認の後に head が替わった / 22 GitHub の決まりで進めない / 23 人の判断が要る / 24 依頼が終わった
         (期限切れ・取り消し・閉じた) / 30 この会話が release する番 / 31 この会話が merge する番 / 124 時間切れ (続けて待つなら打ち直す)
  pjp mq status [<R>] [--compact] [--all] [--json]
         待っている依頼・占有札・進行中の作業・ワーカー日次起動回数を縦番号キューで表示 (--compact は従来の簡潔表示、--all は idle な repo も展開)
  pjp mq events [<R>] [--mine] [--ack] [--all] [--json]
         知らせの一覧。--mine はこの会話宛てで読んでいないもの (--all で読んだものも)、--ack は読んだことにする
  pjp mq flush [<R>]                       まとめの release を、続く依頼を待たずに出す
  pjp mq cancel [<R>] [--id <依頼の id>… | --pr <番号>[,…] | --mine]
         待っている依頼を取り消す (既定は --mine で、この会話の依頼の全部)。--pr は、その PR の merge の依頼 (どの会話のものも)
  pjp mq lease release [<R>] [--purpose merge|release] [--done [--tag T]] [--owner 名] [--force]
         番の札を返す (merge・release を済ませた後と、できずに止めるとき)。GitHub を見て、済んでいれば待っている会話に知らせる。済んで
         いなければ、この会話の依頼は終わる (続けるなら出し直す)。GitHub を読めなければ返さない (打ち直す)。--done は、版のタグの
         付かない release が済んだとき
  pjp mq lease renew [<R>] [--ttl 秒] [--owner 名]           自分の札の期限を延ばす
  pjp mq lease acquire [<R>] --purpose merge|release [--ttl 秒] [--reason 文] [--owner 名]
         番によらず手で merge・release する間の札を取る (ほかの merge・release を止める。期限は merge 900 秒・release 3600 秒)
  pjp mq tick [<R>] [--nonblocking] [--dry-run] [--json]
         今すぐ 1 手だけ進める。--dry-run は次の 1 手を出すだけ、--nonblocking はほかが進めていれば待たない
  pjp mq pause [<R> | --all] [--reason 文]                   止める (新しい merge・release を始めない)
  pjp mq resume [<R> | --all]              動かす (遮断器を閉じ、release 専用ワーカーの日次起動カウンタもリセットする)
  pjp mq prune [<R>] [--terminal <住所>] [--include-asking] [--dry-run] [--json]
         完了済み・孤児の release 専用ワーカー端末と space (Orca は worktree) を安全ガード付きで一括片付けする
         (現行 lease・working・blocked・pjp.asking 付き・ユーザー追加タブ/ペインは保護。--include-asking で pjp.asking 保護のみ監査ログ付きで解除)
  pjp mq doctor [<R>]                      gh・hc・常駐・設定・置き場の点検 (<R> を渡すと、効いている設定とワーカー日次起動回数も)
  pjp mq log [<R>] [--date YYYY-MM-DD] [--tail 件数] [--json]    したことの控え
  pjp mq graph [<R>] [--date YYYY-MM-DD | --days N] [--pr N] [--format html|mermaid|ascii|json] [--out <path>] [--open]
         意思決定ログをスイムレーン図・Mermaid・ASCII・JSON で可視化 (<R> 省略時は対象期間の全 repo)
  pjp mq work                              常駐 (submit と wait が hc の裏の端末で起こす。人は打たない)
  pjp mq --version

PJP_MQ=off を立てた端末では依頼を断る (前からの手順で進める)。
";

pub fn main(r: &dyn Runner, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    main_with_tty(r, args, false, out, err)
}

/// 標準出力が端末 (`is_tty`) かを受け取って実行する (既定では非端末扱い)。
pub fn main_with_tty(
    r: &dyn Runner,
    args: &[String],
    is_tty: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    exit::report("pjp mq", run(r, args, is_tty, out), err)
}

fn run(r: &dyn Runner, argv: &[String], is_tty: bool, out: &mut dyn Write) -> Result<u8> {
    let Some((sub, rest)) = argv.split_first() else {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    };
    if rest.iter().any(|a| a == "-h" || a == "--help") {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    }
    match sub.as_str() {
        "-h" | "--help" => {
            let _ = write!(out, "{USAGE}");
            Ok(exit::OK)
        }
        "-V" | "--version" => {
            let _ = writeln!(out, "pjp-mq {VERSION}\nkey={}", KEY.unwrap_or(""));
            Ok(exit::OK)
        }
        "submit" => match rest.split_first() {
            Some((k, rest)) if k == "merge" => submit_merge(r, rest, out),
            Some((k, rest)) if k == "release" => submit_release(r, rest, out),
            _ => Err(Error::config(
                "submit の後に merge か release を書く (pjp mq --help)",
            )),
        },
        "wait" => wait(r, rest, out),
        "status" => status::run(r, rest, is_tty, out),
        "events" => events(r, rest, out),
        "flush" => flush(r, rest, out),
        "cancel" => cancel(r, rest, out),
        "lease" => match rest.split_first() {
            Some((k, rest)) if k == "acquire" => lease_acquire(r, rest, out),
            Some((k, rest)) if k == "renew" => lease_renew(r, rest, out),
            Some((k, rest)) if k == "release" => lease_release(r, rest, out),
            _ => Err(Error::config(
                "lease の後に acquire・renew・release のどれかを書く (pjp mq --help)",
            )),
        },
        "tick" => tick_now(r, rest, out),
        "work" => {
            Line::read(rest, &[], &[])?.none_left()?;
            worker::work(r, out)
        }
        "pause" => switch(r, rest, out, true),
        "resume" => switch(r, rest, out, false),
        "prune" => prune_workers(r, rest, out),
        "doctor" => doctor(r, rest, out),
        "log" => log(r, rest, out),
        "graph" => crate::graph::run(r, rest, out),
        other => Err(Error::config(format!(
            "知らないサブコマンドです: {other} (pjp mq --help)"
        ))),
    }
}

/// 読んだ引数。repo は位置 (`owner/repo`) でも `--repo` でも受ける。
struct Line {
    p: Parsed,
    repo: Option<RepoKey>,
    /// repo を除いた位置引数。
    rest: Vec<String>,
}

impl std::ops::Deref for Line {
    type Target = Parsed;

    fn deref(&self) -> &Parsed {
        &self.p
    }
}

impl Line {
    fn read(args: &[String], flags: &[&str], values: &[&str]) -> Result<Self> {
        let mut all = vec!["--repo"];
        all.extend(values);
        let p = args::parse(
            args,
            &Spec {
                flags,
                values: &all,
            },
        )?;
        let mut repo = p.value("--repo")?.map(RepoKey::parse).transpose()?;
        let mut rest = Vec::new();
        for a in &p.positionals {
            // PR の URL と owner/repo#12 は、repo でなく PR
            if !a.contains('/') || a.contains("://") || a.contains('#') {
                rest.push(a.clone());
                continue;
            }
            let k = RepoKey::parse(a)?;
            if repo.as_ref().is_some_and(|r| *r != k) {
                return Err(Error::config(format!(
                    "repo を 2 つ渡している ({k} と {})",
                    repo.as_ref().map_or_else(String::new, ToString::to_string)
                )));
            }
            repo = Some(k);
        }
        Ok(Self { p, repo, rest })
    }

    fn none_left(&self) -> Result<()> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(Error::config(format!(
                "余分な引数です: {}",
                self.rest.join(" ")
            )))
        }
    }

    /// 渡した repo (無ければ今の場所の repo)。
    fn repo_or_here(&self, r: &dyn Runner) -> Result<RepoKey> {
        match &self.repo {
            Some(k) => Ok(k.clone()),
            None => who::repo_here(r),
        }
    }

    /// 渡した repo だけ。省けば、置き場のある repo の全部。
    fn repos(&self, store: &Store) -> Vec<RepoStore> {
        match &self.repo {
            Some(k) => vec![store.repo(k)],
            None => store.repos(),
        }
    }
}

/// 依頼を受けてよいか (`PJP_MQ=off` なら断る)。
fn check_on(r: &dyn Runner) -> Result<()> {
    if who::off(r) {
        return Err(Error::config(format!(
            "{OFF_ENV}=off なので使わない。前からの手順 (gh pr merge・repo の release の手順) で進める"
        )));
    }
    Ok(())
}

/// 秒の値の option。
fn seconds(p: &Line, name: &str) -> Result<Option<i64>> {
    p.value(name)?
        .map(|v| {
            v.parse::<i64>()
                .ok()
                .filter(|n| (1..=7 * 86_400).contains(n))
                .ok_or_else(|| {
                    Error::config(format!(
                        "{name} は 1〜{} の整数 (秒) にする ({v})",
                        7 * 86_400
                    ))
                })
        })
        .transpose()
}

/// `12,13`・`12` の並び (繰り返しも) を番号にする。
fn pr_list(values: &[String]) -> Result<Vec<(Option<RepoKey>, u64)>> {
    values
        .iter()
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(who::pr_ref)
        .collect()
}

/// `HH:MM` (日本時間)。
fn hm(t: Timestamp) -> String {
    iso(t).get(11..16).unwrap_or_default().to_owned()
}

/// 対象 repo に対する依頼の期限の既定 (手元の `[[defaults]]` と厳格化キャップを反映。repo の `.pjp/mq.toml` の方が短ければ、決めるときにそちらが効く)。
fn default_ttl(store: &Store, repo: &RepoKey) -> Result<i64> {
    Ok(store.user_config()?.submit_default_ttl(repo))
}

/// 依頼を書いた後に、進める者を用意する。常駐を起こせなければ、ここで 1 手だけ進める。返りは見せる行。依頼はもう控えてあるので、進められなくても
/// 失敗にせず、わけを見せる (失敗にすると、受けていないと読まれて出し直される)。
fn go_on(r: &dyn Runner, store: &Store, repo: &RepoStore) -> Vec<String> {
    match worker::ensure(r, store) {
        Worker::Alive => vec!["常駐が進める".to_owned()],
        Worker::Started => vec!["常駐を起こした".to_owned()],
        Worker::Unavailable(why) => {
            let mut lines = vec![format!(
                "常駐を起こせないので、今 1 手だけ進めた (続きは pjp mq wait の間に進む。{why})"
            )];
            match tick(r, store, repo, &mut Contains::new(), LOCK_WAIT) {
                Ok(Tick::Done(rep)) => {
                    lines.extend(rep.lines);
                    lines.extend(rep.trouble.map(|t| format!("今は進められない: {t}")));
                }
                Ok(Tick::Busy) => {}
                Err(e) => lines.push(format!("今は進められない: {e}")),
            }
            lines
        }
    }
}

/// 依頼を控える。読めない置き場 (新しい形など) には書かずに失敗する。返りは見せる行 (したことの控えだけ書けなくても、依頼は受けている)。
fn accept(store: &Store, repo: &RepoStore, rec: &IntentRecord) -> Result<Vec<String>> {
    let before = repo.load(store, rec.at)?;
    repo.append_intent(rec)?;
    let mut notes = Vec::new();
    if let Err(e) = store.audit(rec.at, Some(&repo.key), "submit", rec.to_json(&repo.key)) {
        notes.push(format!("したことの控えを書けない: {e}"));
    }
    let decision_rec = match &rec.intent {
        Intent::Merge {
            pr, head, method, ..
        } => {
            let existing_pos = before.pending_merges().iter().position(|m| m.pr == *pr);
            let queue_size = if existing_pos.is_some() {
                before.pending_merges().len()
            } else {
                before.pending_merges().len() + 1
            };
            let queue_pos = existing_pos.map_or(queue_size, |i| i + 1);
            let mut d = DecisionRecord::new(
                "queue_enqueued",
                DecisionPhase::Queue,
                format!(
                    "#{pr} の merge 依頼を受付 (キュー {queue_pos}/{queue_size} 番目・head {})",
                    short(head)
                ),
            )
            .pr(*pr)
            .intent_id(rec.id.clone())
            .intent_ids(vec![rec.id.clone()])
            .caller(rec.caller.clone())
            .meta_str("intent_kind", "merge")
            .meta_str("approved_head", head)
            .meta_u64("queue_position", u64::try_from(queue_pos).unwrap_or(1))
            .meta_u64("queue_size", u64::try_from(queue_size).unwrap_or(1));
            if let Some(m) = method {
                d = d.meta_str("method", m.name());
            }
            d
        }
        Intent::Release {
            requires,
            mode,
            max_level,
            ..
        } => {
            let queue_size = before.pending_releases().len() + 1;
            let mut d = DecisionRecord::new(
                "queue_enqueued",
                DecisionPhase::Queue,
                format!(
                    "{} の release 依頼を受付 (mode={}・キュー {} 件目)",
                    numbers(requires),
                    mode.name(),
                    queue_size
                ),
            )
            .prs(requires.clone())
            .intent_id(rec.id.clone())
            .intent_ids(vec![rec.id.clone()])
            .caller(rec.caller.clone())
            .meta_str("intent_kind", "release")
            .meta_str("mode", mode.name())
            .meta_u64("queue_position", u64::try_from(queue_size).unwrap_or(1))
            .meta_u64("queue_size", u64::try_from(queue_size).unwrap_or(1));
            if let Some(l) = max_level {
                d = d.meta_str("max_level", l.name());
            }
            d
        }
        Intent::Flush => DecisionRecord::new(
            "control_flush",
            DecisionPhase::Control,
            "まとめ release の待ちを打ち切り即時実行 (flush)",
        )
        .intent_id(rec.id.clone())
        .intent_ids(vec![rec.id.clone()])
        .caller(rec.caller.clone())
        .meta_str("intent_kind", "flush"),
        Intent::Cancel { intent_ids } => DecisionRecord::new(
            "discard_cancel_requested",
            DecisionPhase::Discard,
            format!("依頼 {} の取り消しを要求", intent_ids.join("・")),
        )
        .intent_id(rec.id.clone())
        .intent_ids(intent_ids.clone())
        .caller(rec.caller.clone())
        .meta_str("intent_kind", "cancel"),
    };
    if let Err(e) = audit_decision(store, rec.at, &repo.key, &decision_rec)
        && notes.is_empty()
    {
        notes.push(format!("したことの控えを書けない: {e}"));
    }
    Ok(notes)
}

/// 依頼を出す会話 (承認を受けてよい会話か確かめる)。`--via` があれば、承認の届いた道として控える。
fn approver(r: &dyn Runner, p: &Line) -> Result<CallerInfo> {
    let me = Me::look(r);
    me.may_submit()?;
    let mut caller = me.caller;
    if let Some(via) = text_of(p, "--via")? {
        caller.via = via;
    }
    Ok(caller)
}

/// 空でない文の option。
fn text_of(p: &Line, name: &str) -> Result<Option<String>> {
    Ok(p.value(name)?
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned))
}

fn submit_merge(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(
        rest,
        &["--json"],
        &["--head", "--method", "--evidence", "--via", "--ttl"],
    )?;
    let prs = pr_list(&p.rest)?;
    if prs.is_empty() {
        return Err(Error::config(
            "merge する PR を渡す (pjp mq submit merge owner/repo 12)",
        ));
    }
    if p.value("--head")?.is_some() && prs.len() != 1 {
        return Err(Error::config("--head は PR が 1 つのときだけ付けられる"));
    }
    let method = p
        .value("--method")?
        .map(|m| {
            MergeMethod::from_name(m).ok_or_else(|| {
                Error::config(format!("--method は merge・squash・rebase のどれか ({m})"))
            })
        })
        .transpose()?;
    check_on(r)?;
    let me = approver(r, &p)?;
    let store = Store::open(r)?;
    let explicit_ttl = seconds(&p, "--ttl")?;
    let user_cfg = if explicit_ttl.is_none() {
        Some(store.user_config()?)
    } else {
        None
    };
    let as_json = p.flag("--json");
    // 全部を確かめてから控える (1 つでも断るなら、どれも受けない)
    let (mut open, mut merged) = (Vec::new(), Vec::new());
    for (own, pr) in prs {
        let key = match own {
            Some(k) => k,
            None => p.repo_or_here(r)?,
        };
        let seen = look_pr(r, &key, pr)?;
        let now_head = seen["headRefOid"].as_str().unwrap_or_default().to_owned();
        match seen["state"].as_str() {
            Some("MERGED") => {
                merged.push((key, pr));
                continue;
            }
            Some("OPEN") => {}
            other => {
                return Err(Error::failure(format!(
                    "{key} #{pr} は開いていない ({})",
                    other.unwrap_or("?")
                )));
            }
        }
        if let Some(want) = p.value("--head")? {
            let want = want.to_ascii_lowercase();
            if want.len() < 7 || !now_head.starts_with(&want) {
                return Err(Error::failure(format!(
                    "{key} #{pr} の今の head は {now_head} で、承認した head ({want}) と違う。今の差分をユーザーに見せて聞き直す"
                )));
            }
        }
        open.push((key, pr, now_head));
    }
    if !as_json {
        for (key, pr) in &merged {
            let _ = writeln!(out, "{key} #{pr} はもう merge されている (依頼しない)");
        }
    }
    let (mut ids, mut notes) = (Vec::new(), Vec::new());
    let mut repos: Vec<RepoStore> = Vec::new();
    for (key, pr, now_head) in open {
        let ttl = match explicit_ttl {
            Some(n) => n,
            None => user_cfg
                .as_ref()
                .map_or(21_600, |u| u.submit_default_ttl(&key)),
        };
        let now = r.now()?;
        let rec = IntentRecord {
            id: new_id(now),
            at: now,
            caller: me.clone(),
            evidence: text_of(&p, "--evidence")?,
            intent: Intent::Merge {
                pr,
                head: now_head.clone(),
                method,
                expires_at: plus(now, ttl),
            },
        };
        let repo = store.repo(&key);
        notes.extend(accept(&store, &repo, &rec)?);
        if !as_json {
            let _ = writeln!(
                out,
                "受けた: {key} #{pr} の merge (head {}・期限 {}・依頼 {})",
                short(&now_head),
                hm(plus(now, ttl)),
                rec.id
            );
        }
        ids.push(json!({"id": rec.id, "repo": key.slug(), "pr": pr, "head": now_head}));
        if !repos.iter().any(|x| x.key == key) {
            repos.push(repo);
        }
    }
    for repo in &repos {
        notes.extend(go_on(r, &store, repo));
        if let Ok(now) = r.now() {
            crate::labels::sync_for_repo(r, &store, repo, now);
        }
    }
    let merged: Vec<Value> = merged
        .iter()
        .map(|(key, pr)| json!({"repo": key.slug(), "pr": pr}))
        .collect();
    tell_wait(out, &ids, &merged, &notes, as_json);
    Ok(exit::OK)
}

fn submit_release(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(
        rest,
        &["--json"],
        &[
            "--requires",
            "--mode",
            "--max-level",
            "--evidence",
            "--via",
            "--ttl",
        ],
    )?;
    let mut values = p.values("--requires").to_vec();
    values.extend(p.rest.iter().cloned());
    let prs = pr_list(&values)?;
    let Some((first, _)) = prs.first() else {
        return Err(Error::config(
            "release に入れる PR を渡す (pjp mq submit release owner/repo --requires 12,13)",
        ));
    };
    if prs.iter().any(|(k, _)| k != first) {
        return Err(Error::config(
            "1 つの依頼に入れる PR は、同じ repo のものにする",
        ));
    }
    check_on(r)?;
    let me = approver(r, &p)?;
    let store = Store::open(r)?;
    let key = match first {
        Some(k) => k.clone(),
        None => p.repo_or_here(r)?,
    };
    let ttl = match seconds(&p, "--ttl")? {
        Some(n) => n,
        None => default_ttl(&store, &key)?,
    };
    let mut requires: Vec<u64> = prs.iter().map(|(_, n)| *n).collect();
    requires.sort_unstable();
    requires.dedup();
    let mode = match p.value("--mode")? {
        None => ReleaseMode::Train,
        Some(m) => ReleaseMode::from_name(m)
            .ok_or_else(|| Error::config(format!("--mode は train か now ({m})")))?,
    };
    let max_level = p
        .value("--max-level")?
        .map(|l| {
            Level::from_name(l).ok_or_else(|| {
                Error::config(format!("--max-level は patch・minor・major のどれか ({l})"))
            })
        })
        .transpose()?;
    let now = r.now()?;
    let rec = IntentRecord {
        id: new_id(now),
        at: now,
        caller: me,
        evidence: text_of(&p, "--evidence")?,
        intent: Intent::Release {
            requires: requires.clone(),
            mode,
            max_level,
            expires_at: plus(now, ttl),
        },
    };
    let repo = store.repo(&key);
    let mut notes = accept(&store, &repo, &rec)?;
    if !p.flag("--json") {
        let _ = writeln!(
            out,
            "受けた: {key} の release ({} の merge の後・{}・期限 {}・依頼 {})",
            numbers(&requires),
            match mode {
                ReleaseMode::Now => "単独で今すぐ",
                ReleaseMode::Train => "ほかの release とまとめる",
            },
            hm(plus(now, ttl)),
            rec.id
        );
    }
    notes.extend(go_on(r, &store, &repo));
    if let Ok(now) = r.now() {
        crate::labels::sync_for_repo(r, &store, &repo, now);
    }
    let ids =
        [json!({"id": rec.id, "repo": key.slug(), "requires": requires, "mode": mode.name()})];
    tell_wait(out, &ids, &[], &notes, p.flag("--json"));
    Ok(exit::OK)
}

/// 出した依頼の id と、進める者の様子 (`notes`)、待つコマンド。`merged` は、もう merge されていて依頼しなかった PR。
fn tell_wait(
    out: &mut dyn Write,
    ids: &[Value],
    merged: &[Value],
    notes: &[String],
    as_json: bool,
) {
    if as_json {
        let _ = writeln!(
            out,
            "{}",
            json!({"submitted": ids, "already_merged": merged, "notes": notes})
        );
        return;
    }
    for l in notes {
        let _ = writeln!(out, "  {l}");
    }
    for v in ids {
        let (id, repo) = (&v["id"], &v["repo"]);
        let _ = writeln!(
            out,
            "知らせを待つ: pjp mq wait {} --id {}",
            repo.as_str().unwrap_or_default(),
            id.as_str().unwrap_or_default()
        );
    }
}

/// `--id` の値 (位置で渡したものも)。
fn ids_of(p: &Line) -> Vec<String> {
    p.values("--id")
        .iter()
        .chain(&p.rest)
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn wait(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &["--mine", "--json"], &["--id", "--timeout"])?;
    let ids = ids_of(&p);
    if p.flag("--mine") && !ids.is_empty() {
        return Err(Error::config("--id と --mine は一緒に渡さない"));
    }
    check_on(r)?;
    let opts = WaitOptions {
        repo: p.repo.clone(),
        ids,
        timeout_secs: seconds(&p, "--timeout")?.unwrap_or(WAIT_SECS),
        json: p.flag("--json"),
    };
    worker::wait(r, out, &Me::look(r).caller, &opts)
}

fn events(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &["--mine", "--ack", "--all", "--json"], &[])?;
    p.none_left()?;
    let (mine, ack) = (p.flag("--mine"), p.flag("--ack"));
    if ack && !mine {
        return Err(Error::config(
            "--ack は --mine と一緒に使う (ほかの会話宛ての知らせを読んだことにしない)",
        ));
    }
    let store = Store::open(r)?;
    let me = Me::look(r).caller;
    let now = r.now()?;
    let mut list: Vec<OutboxEvent> = Vec::new();
    for repo in p.repos(&store) {
        let who = Reader {
            me: &me,
            ids: &[],
            now,
            by: "events",
            limit: None,
            tail: None,
        };
        let unread = if ack {
            let claimed = repo.files.claim(&who)?.events;
            crate::labels::sync_for_repo(r, &store, &repo, now);
            claimed
        } else {
            repo.files.unread(&who)?
        };
        if mine && !p.flag("--all") {
            list.extend(unread);
            continue;
        }
        let all = repo.files.events(None)?.0;
        list.extend(
            all.into_iter()
                .filter(|e| !mine || e.targets.iter().any(|t| t.matches(&me))),
        );
    }
    list.sort_by_key(|e| e.at);
    if p.flag("--json") {
        let v: Vec<Value> = list
            .iter()
            .map(|e| {
                let mut v = e.to_json();
                v["code"] = json!(exit_code(e.kind));
                v
            })
            .collect();
        let _ = writeln!(out, "{}", json!({"events": v}));
        return Ok(exit::OK);
    }
    let shown = if mine { list.len() } else { 20 };
    for e in list.iter().skip(list.len().saturating_sub(shown)) {
        if mine {
            let _ = writeln!(out, "{} {}", hm(e.at), message(e));
        } else {
            let to: Vec<String> = e.targets.iter().map(CallerInfo::label).collect();
            let _ = writeln!(
                out,
                "{} [{}] {} → {}",
                iso(e.at).get(5..16).unwrap_or_default(),
                mark(e.kind),
                e.summary,
                to.join("・")
            );
        }
    }
    if list.is_empty() {
        let _ = writeln!(out, "知らせは無い");
    }
    Ok(exit::OK)
}

fn flush(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &[], &[])?;
    p.none_left()?;
    check_on(r)?;
    let me = Me::look(r);
    me.may_submit()?;
    let store = Store::open(r)?;
    let repo = store.repo(&p.repo_or_here(r)?);
    let now = r.now()?;
    if !repo
        .load(&store, now)?
        .pending_releases()
        .iter()
        .any(|q| q.mode == ReleaseMode::Train)
    {
        let _ = writeln!(out, "{}: 待っているまとめの release は無い", repo.key);
        return Ok(exit::OK);
    }
    let rec = IntentRecord {
        id: new_id(now),
        at: now,
        caller: me.caller,
        evidence: None,
        intent: Intent::Flush,
    };
    let mut notes = accept(&store, &repo, &rec)?;
    let _ = writeln!(out, "{}: 続く依頼を待たずに release する", repo.key);
    notes.extend(go_on(r, &store, &repo));
    for l in notes {
        let _ = writeln!(out, "  {l}");
    }
    Ok(exit::OK)
}

fn cancel(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &["--mine"], &["--id", "--pr"])?;
    let picked = ids_of(&p);
    let prs: Vec<u64> = pr_list(p.values("--pr"))?
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    let picks = usize::from(!picked.is_empty())
        + usize::from(!prs.is_empty())
        + usize::from(p.flag("--mine"));
    if picks > 1 {
        return Err(Error::config(
            "取り消すものは、--id・--pr・--mine のどれか 1 つで渡す",
        ));
    }
    let mine = picks == 0 || p.flag("--mine");
    let store = Store::open(r)?;
    let me = Me::look(r).caller;
    let now = r.now()?;
    // 番号で選ぶときは repo を決める。id と --mine は、置き場のある repo の全部から探す
    let repos = if prs.is_empty() {
        p.repos(&store)
    } else {
        vec![store.repo(&p.repo_or_here(r)?)]
    };
    let mut found = 0;
    for repo in repos {
        let state = repo.load(&store, now)?;
        let merges = state.pending_merges();
        let releases = state.pending_releases();
        let release_id_set: BTreeSet<&str> = releases.iter().map(|q| q.id.as_str()).collect();
        // (依頼の id, PR の番号, 承認した会話)
        let pending = merges
            .iter()
            .flat_map(|m| m.intent_ids.iter().map(move |i| (i, Some(m.pr))))
            .chain(releases.iter().map(|q| (&q.id, None)));
        let ids: Vec<String> = pending
            .filter(|(id, pr)| {
                picked.contains(id)
                    || pr.is_some_and(|n| prs.contains(&n))
                    || (mine
                        && state
                            .intents
                            .iter()
                            .any(|i| i.id == **id && i.caller.matches(&me)))
            })
            .map(|(id, _)| id.clone())
            .collect();
        if ids.is_empty() {
            continue;
        }
        let canceled_release_ids: BTreeSet<String> = ids
            .iter()
            .filter(|id| release_id_set.contains(id.as_str()))
            .cloned()
            .collect();
        found += ids.len();
        let rec = IntentRecord {
            id: new_id(now),
            at: now,
            caller: me.clone(),
            evidence: None,
            intent: Intent::Cancel {
                intent_ids: ids.clone(),
            },
        };
        let mut notes = accept(&store, &repo, &rec)?;
        let _ = writeln!(out, "{}: 依頼 {} を取り消した", repo.key, ids.join("・"));
        if !who::off(r) {
            notes.extend(go_on(r, &store, &repo));
        }
        crate::labels::sync_for_repo(r, &store, &repo, now);
        if !canceled_release_ids.is_empty() {
            notes.extend(crate::worker_cleanup::canceled_worker_hints(
                r,
                &repo,
                &canceled_release_ids,
            ));
        }
        for l in notes {
            let _ = writeln!(out, "  {l}");
        }
    }
    if found == 0 {
        return Err(Error::failure(
            "当たる、待っている依頼が無い (もう済んだか、取り消してある。pjp mq status で見る)",
        ));
    }
    Ok(exit::OK)
}

/// 札の持ち主の名前 (`--owner` か、この会話)。
fn owner(p: &Line, me: &CallerInfo) -> Result<String> {
    Ok(p.value("--owner")?
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| me.key(), ToOwned::to_owned))
}

/// 進んでいる 1 手が終わるのを待って、`f` を行う (札を取る・返す間に、機械の merge が走らないように)。
fn between_steps<T>(repo: &RepoStore, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let _exec = repo.exec_lock(LOCK_WAIT)?.ok_or_else(|| {
        Error::failure(format!(
            "{}: ほかの process が 1 手を進めている最中で、{} 秒待っても終わらない",
            repo.key,
            LOCK_WAIT.as_secs()
        ))
    })?;
    f()
}

fn lease_acquire(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &[], &["--purpose", "--ttl", "--reason", "--owner"])?;
    p.none_left()?;
    let purpose = p
        .value("--purpose")?
        .and_then(LeasePurpose::from_name)
        .ok_or_else(|| Error::config("--purpose に merge か release を渡す"))?;
    check_on(r)?;
    let store = Store::open(r)?;
    let repo = store.repo(&p.repo_or_here(r)?);
    let me = Me::look(r).caller;
    let owner = owner(&p, &me)?;
    let ttl = seconds(&p, "--ttl")?.unwrap_or_else(|| purpose.default_ttl());
    let reason = p.value("--reason")?.map_or_else(
        || format!("{} が手で {}", me.label(), purpose.name()),
        ToOwned::to_owned,
    );
    let taken = between_steps(&repo, || {
        let now = r.now()?;
        let got = repo.take_lease(
            Lease {
                owner,
                purpose,
                acquired_at: now,
                expires_at: plus(now, ttl),
                reason,
                intent_ids: Vec::new(),
                dispatch: None,
                worker: None,
            },
            now,
        )?;
        if let Ok(l) = &got {
            store.audit(now, Some(&repo.key), "lease-take", l.to_json())?;
            audit_decision(
                &store,
                now,
                &repo.key,
                &DecisionRecord::new(
                    "lease_acquired",
                    DecisionPhase::Control,
                    format!("{} の占有札を手動取得 ({})", l.purpose.name(), l.reason),
                )
                .caller(me.clone())
                .meta_str("lease_owner", &l.owner)
                .meta_str("lease_purpose", l.purpose.name()),
            )?;
        }
        Ok(got)
    })?;
    match taken {
        Ok(l) => {
            if let Ok(now) = r.now() {
                crate::labels::sync_for_repo(r, &store, &repo, now);
            }
            let _ = writeln!(
                out,
                "{}: {} の札を取った ({} まで。持ち主 {})。済んだら pjp mq lease release {0}",
                repo.key,
                purpose.name(),
                hm(l.expires_at),
                l.owner
            );
            Ok(exit::OK)
        }
        Err(cur) => Err(Error::failure(format!(
            "{}: {} が {} の札を持っている ({} まで。{})。待つか、その会話に聞く",
            repo.key,
            cur.owner,
            cur.purpose.name(),
            hm(cur.expires_at),
            cur.reason
        ))),
    }
}

fn lease_renew(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &[], &["--ttl", "--owner"])?;
    p.none_left()?;
    let store = Store::open(r)?;
    let repo = store.repo(&p.repo_or_here(r)?);
    let owner = owner(&p, &Me::look(r).caller)?;
    let ttl = seconds(&p, "--ttl")?;
    let renewed = between_steps(&repo, || {
        let now = r.now()?;
        // 期限が過ぎていても、まだ外されずに残っている自分の札なら延ばせる (間に誰も取っていない)
        let Some(mut l) = repo.lease()?.filter(|l| l.owner == owner) else {
            return Err(Error::failure(format!(
                "{}: 延ばせる札が無い (期限が切れて外されたか、持ち主が {owner} でない)。続きをするなら pjp mq lease acquire で取り直す",
                repo.key
            )));
        };
        l.expires_at = plus(now, ttl.unwrap_or_else(|| l.purpose.default_ttl()));
        repo.take_lease(l, now)?
            .map_err(|cur| Error::failure(format!("{}: {} が札を持っている", repo.key, cur.owner)))
    })?;
    let _ = writeln!(
        out,
        "{}: 札を {} まで延ばした",
        repo.key,
        hm(renewed.expires_at)
    );
    Ok(exit::OK)
}

fn lease_release(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(
        rest,
        &["--done", "--force"],
        &["--purpose", "--owner", "--tag"],
    )?;
    p.none_left()?;
    let tag = text_of(&p, "--tag")?;
    if tag.is_some() && !p.flag("--done") {
        return Err(Error::config("--tag は --done と一緒に使う"));
    }
    let purpose = p
        .value("--purpose")?
        .map(|v| {
            LeasePurpose::from_name(v)
                .ok_or_else(|| Error::config(format!("--purpose は merge か release ({v})")))
        })
        .transpose()?;
    let store = Store::open(r)?;
    let repo = store.repo(&p.repo_or_here(r)?);
    let me = Me::look(r).caller;
    let owner = owner(&p, &me)?;
    let Some(held) = repo.lease()? else {
        let _ = writeln!(out, "{}: 札はもう無い", repo.key);
        return Ok(exit::OK);
    };
    if held.owner != owner && !p.flag("--force") {
        return Err(Error::failure(format!(
            "{}: 札の持ち主は {} で、{owner} ではない (持ち主がもういないなら --force)",
            repo.key, held.owner
        )));
    }
    if purpose.is_some_and(|w| w != held.purpose) {
        return Err(Error::failure(format!(
            "{}: 今の札は {} のもので、返す札 ({}) と違う (pjp mq status で見る)",
            repo.key,
            held.purpose.name(),
            purpose.map_or("", LeasePurpose::name)
        )));
    }
    let check = held.is_turn() && !p.flag("--done") && !p.flag("--force") && !who::off(r);
    if check && settled_on_github(r, &store, &repo, &held, out)? {
        return Ok(exit::OK);
    }
    let line = between_steps(&repo, || {
        let now = r.now()?;
        // 見ている間に、常駐が済んだとみて外したか、次の番を渡していることがある
        if repo.lease()?.as_ref() != Some(&held) {
            return Ok(format!("{}: 札はもう外れている", repo.key));
        }
        if p.flag("--done") {
            released(&store, &repo, &held, tag.as_deref(), now)?;
        } else if held.is_turn() && !p.flag("--force") {
            give_back(&store, &repo, &held, &me, now)?;
        }
        if let Some(w) = &held.worker
            && !w.retiring()
        {
            repo.record_tracked_worker(TrackedWorker {
                worker: w.clone(),
                intent_ids: held.intent_ids.clone(),
                tracked_at: now,
                lease_dropped_why: "返した".to_owned(),
            })?;
        }
        repo.drop_lease()?;
        store.audit(
            now,
            Some(&repo.key),
            "lease-drop",
            json!({"why": "返した", "by": owner}),
        )?;
        audit_decision(
            &store,
            now,
            &repo.key,
            &DecisionRecord::new(
                "lease_dropped",
                DecisionPhase::Control,
                format!("{} の占有札を返却", held.purpose.name()),
            )
            .intent_ids(held.intent_ids.clone())
            .caller(me.clone())
            .meta_str("lease_owner", &owner)
            .meta_str("lease_purpose", held.purpose.name()),
        )?;
        Ok(format!(
            "{}: {} の札を返した",
            repo.key,
            held.purpose.name()
        ))
    })?;
    let _ = writeln!(out, "{line}");
    if !who::off(r) {
        for l in go_on(r, &store, &repo) {
            let _ = writeln!(out, "  {l}");
        }
    }
    if let Ok(now) = r.now() {
        crate::labels::sync_for_repo(r, &store, &repo, now);
    }
    Ok(exit::OK)
}

/// 番の札 `held` を返す前に、GitHub で仕事が済んだと見えるかを見る (merge・タグの直後は、GitHub の写しが少し遅れる)。見えたら札は外れて
/// いて true (同じ会話に次の番の札が渡っていることもある)。最後まで読めなければ失敗 (済んだ依頼を、済まなかったと扱わない)。
fn settled_on_github(
    r: &dyn Runner,
    store: &Store,
    repo: &RepoStore,
    held: &Lease,
    out: &mut dyn Write,
) -> Result<bool> {
    let mut known = Contains::new();
    let mut trouble = None;
    for attempt in 0..4 {
        if attempt > 0 {
            r.sleep(Duration::from_secs(3));
        }
        if let Tick::Done(rep) = tick(r, store, repo, &mut known, LOCK_WAIT)? {
            for l in &rep.lines {
                let _ = writeln!(out, "{l}");
            }
            trouble = rep.trouble;
        }
        if repo.lease()?.as_ref() != Some(held) {
            return Ok(true);
        }
    }
    if let Some(why) = trouble {
        return Err(Error::failure(format!(
            "{}: 済んだかを確かめられないので、札はまだ返していない ({why})。少し待って打ち直す (済んでいれば、読めるようになったときに道具が外す)",
            repo.key
        )));
    }
    let _ = writeln!(
        out,
        "GitHub では、まだ済んだと見えないので、この会話の依頼は終える (続けるなら出し直す。版のタグの無い release が済んだのなら、返す前に --done を付ける)"
    );
    Ok(false)
}

/// 済まないまま返した番の、返した会話の依頼を終える。ほかの会話の依頼は残る。自分で返したのなら、知らせは送らない。
fn give_back(
    store: &Store,
    repo: &RepoStore,
    held: &Lease,
    me: &CallerInfo,
    now: Timestamp,
) -> Result<()> {
    let state = repo.load(store, now)?;
    let own: Vec<&IntentRecord> = state
        .intents
        .iter()
        .filter(|i| held.intent_ids.contains(&i.id) && i.caller.key() == held.owner)
        .collect();
    let Some(who) = own.first().map(|i| &i.caller) else {
        return Ok(());
    };
    let ids = own.iter().map(|i| i.id.clone()).collect();
    let mut e = returned_event(&repo.key, held, ids, who);
    e.targets.retain(|t| !t.matches(me));
    emit(store, repo, e, now)?;
    Ok(())
}

/// 番の札 `l` の release が済んだ知らせを書く (版のタグで見分けられない release のため)。
fn released(
    store: &Store,
    repo: &RepoStore,
    l: &Lease,
    tag: Option<&str>,
    now: Timestamp,
) -> Result<()> {
    if l.purpose != LeasePurpose::Release || !l.is_turn() {
        return Err(Error::config(
            "--done は、release の番の札 (release-turn の知らせで受けたもの) だけに付けられる",
        ));
    }
    let state = repo.load(store, now)?;
    for q in state
        .pending_releases()
        .iter()
        .filter(|q| l.intent_ids.contains(&q.id))
    {
        emit(
            store,
            repo,
            EventDraft {
                kind: EventKind::Released,
                pr: None,
                intent_ids: vec![q.id.clone()],
                targets: vec![q.caller.clone()],
                summary: format!(
                    "{} を{} release した ({} を含む)",
                    repo.key,
                    tag.map_or_else(String::new, |t| format!(" {t} で")),
                    numbers(&q.requires)
                ),
                detail: None,
                tag: tag.map(ToOwned::to_owned),
                url: None,
                merge_sha: None,
            },
            now,
        )?;
    }
    Ok(())
}

fn tick_now(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &["--nonblocking", "--dry-run", "--json"], &[])?;
    p.none_left()?;
    check_on(r)?;
    let store = Store::open(r)?;
    let mut known = Contains::new();
    let limit = if p.flag("--nonblocking") {
        Duration::ZERO
    } else {
        LOCK_WAIT
    };
    let mut code = exit::OK;
    let mut results = Vec::new();
    let force_observe = p.repo.is_some();
    for repo in p.repos(&store) {
        let (lines, waiting, trouble) = if p.flag("--dry-run") {
            let (d, trouble) = preview_with_observe(r, &store, &repo, &mut known, force_observe)?;
            let lines = d.actions.iter().map(|a| format!("{a:?}")).collect();
            (lines, d.view.waiting_reason, trouble)
        } else {
            match tick_with_observe(r, &store, &repo, &mut known, limit, force_observe)? {
                Tick::Busy => (vec!["ほかの process が進めている".to_owned()], None, None),
                Tick::Done(rep) => (rep.lines, rep.waiting, rep.trouble),
            }
        };
        if trouble.is_some() {
            code = exit::FAILURE;
        }
        if p.flag("--json") {
            results.push(json!({"repo": repo.key.slug(), "lines": lines, "waiting": waiting, "trouble": trouble}));
            continue;
        }
        for l in &lines {
            let _ = writeln!(out, "{l}");
        }
        if let Some(w) = waiting.filter(|w| trouble.as_ref() != Some(w)) {
            let _ = writeln!(out, "{}: {w}", repo.key);
        }
        if let Some(t) = trouble {
            let _ = writeln!(out, "{}: 進められない: {t}", repo.key);
        } else if lines.is_empty() && p.flag("--dry-run") {
            let _ = writeln!(out, "{}: することは無い", repo.key);
        }
    }
    if p.flag("--json") {
        let _ = writeln!(out, "{}", json!({"repos": results}));
    }
    Ok(code)
}

/// `pause` と `resume`。
fn switch(r: &dyn Runner, rest: &[String], out: &mut dyn Write, pause: bool) -> Result<u8> {
    let p = Line::read(rest, &["--all"], if pause { &["--reason"] } else { &[] })?;
    p.none_left()?;
    let store = Store::open(r)?;
    let repos = if p.flag("--all") {
        store.repos()
    } else {
        vec![store.repo(&p.repo_or_here(r)?)]
    };
    let now = r.now()?;
    for repo in repos {
        let reason = p.value("--reason").ok().flatten().map(ToOwned::to_owned);
        let (was_open, reset_daily) = repo.update_circuit(|c| {
            let open = c.merge_breaker.open || c.release_breaker.open;
            c.paused = pause;
            c.pause_reason = if pause { reason.clone() } else { None };
            let reset_daily = if !pause {
                c.merge_breaker.resume(now);
                c.release_breaker.resume(now);
                c.reset_worker_daily(now)
            } else {
                None
            };
            (open, reset_daily)
        })?;
        let what = if pause { "pause" } else { "resume" };
        let mut detail = json!({"reason": reason});
        if let Some(prev) = &reset_daily {
            detail["worker_daily_reset"] = json!({
                "date": prev.date,
                "previous_count": prev.count,
            });
        }
        store.audit(now, Some(&repo.key), what, detail)?;
        let caller = who::caller_hint(r);
        let control_rec = if pause {
            let msg = match &reason {
                Some(r_txt) => format!("手動でキューを一時停止 (pause: {r_txt})"),
                None => "手動でキューを一時停止 (pause)".to_owned(),
            };
            DecisionRecord::new("control_pause", DecisionPhase::Control, msg)
                .caller(caller)
                .opt_message(reason.as_deref())
        } else {
            let mut msg = "手動でキューを再開 (resume)".to_owned();
            if was_open {
                msg.push_str("・遮断器を閉じた");
            }
            if let Some(prev) = &reset_daily {
                msg.push_str(&format!(
                    "・ワーカー日次カウンタをリセット ({} → 0)",
                    prev.count
                ));
            }
            DecisionRecord::new("control_resume", DecisionPhase::Control, msg)
                .caller(caller)
                .meta_bool("breaker_closed", was_open)
        };
        audit_decision(&store, now, &repo.key, &control_rec)?;
        // view.json の paused・worker_daily もすぐ反映する (pjp hub panel push が次の tick を待たずに見られるように)
        if let Ok(state) = repo.load(&store, now) {
            let prev_view = repo.view().ok().flatten();
            let mut view = crate::decide::decide_local(now, &state)
                .map(|d| d.view)
                .unwrap_or(crate::model::View {
                    updated_at: now,
                    repo: repo.key.slug(),
                    paused: pause,
                    lease: state.lease.filter(|l| l.alive(now)),
                    lease_activity: None,
                    release_activity: None,
                    pending_merges: Vec::new(),
                    pending_releases: Vec::new(),
                    waiting_reason: if pause {
                        Some("止めてある (pause)".to_owned())
                    } else {
                        None
                    },
                    next_eval_at: None,
                    worker_daily: None,
                });
            view.worker_daily =
                WorkerDailyView::resolve(&state.circuit, None, prev_view.as_ref(), now);
            let _ = repo.write_view(&view);
        }
        let msg = if pause {
            "止めた (新しい merge・release を始めない)。動かすなら pjp mq resume".to_owned()
        } else {
            let mut notes = Vec::new();
            if was_open {
                notes.push("開いていた遮断器も閉じた".to_owned());
            }
            if let Some(prev) = &reset_daily {
                notes.push(format!(
                    "release ワーカー日次カウンタもリセットした ({} の {} 回 → 0)",
                    prev.date, prev.count
                ));
            }
            if notes.is_empty() {
                "動かした".to_owned()
            } else {
                format!("動かした ({})", notes.join("・"))
            }
        };
        let _ = writeln!(out, "{}: {msg}", repo.key);
        if !pause && !who::off(r) {
            for l in go_on(r, &store, &repo) {
                let _ = writeln!(out, "  {l}");
            }
        }
        crate::labels::sync_for_repo(r, &store, &repo, now);
    }
    Ok(exit::OK)
}

// dotfiles-ref.LINT.IfChange(mq-prune-cli)
fn prune_workers(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(
        rest,
        &["--dry-run", "--json", "--include-asking"],
        &["--terminal"],
    )?;
    p.none_left()?;
    let terminal = p.value("--terminal")?.map(ToOwned::to_owned);
    // dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-mq-sidebar/main.js:mq-prune-cli)
    let store = Store::open(r)?;
    let opts = crate::worker_cleanup::PruneOptions {
        repo: p.repo.clone(),
        terminal: terminal.clone(),
        dry_run: p.flag("--dry-run"),
        include_asking: p.flag("--include-asking"),
    };
    let report = crate::worker_cleanup::prune(r, &store, &opts, LOCK_WAIT)?;
    let single_skipped =
        terminal.is_some() && report.cleaned.is_empty() && !report.skipped.is_empty();
    let failed = !report.errors.is_empty() || single_skipped;
    if p.flag("--json") {
        let _ = writeln!(out, "{}", report.to_json());
        return Ok(if failed { exit::FAILURE } else { exit::OK });
    }
    let prefix = if report.dry_run { "(--dry-run) " } else { "" };
    for c in &report.cleaned {
        let target = c
            .terminal
            .as_deref()
            .or(c.worktree.as_deref())
            .unwrap_or(&c.name);
        let repo_part = c.repo.as_deref().unwrap_or("-");
        let action = if report.dry_run {
            "片付け予定"
        } else if c.already_gone {
            "追跡を片付けた"
        } else {
            "片付けた"
        };
        let space_part = match c.space_action.as_str() {
            "closed" => " (space も閉じた)".to_owned(),
            "would-close" => " (space も閉じる予定)".to_owned(),
            "removed-worktree" => " (worktree 削除)".to_owned(),
            "would-remove-worktree" => " (worktree 削除予定)".to_owned(),
            "kept" => format!(
                " ({})",
                c.space_kept_reason.as_deref().unwrap_or("space を保護")
            ),
            _ => String::new(),
        };
        let asking_part = match (&c.cleared_asking, report.dry_run) {
            (Some(_), true) => " (pjp.asking を解除予定)",
            (Some(_), false) => " (pjp.asking を解除)",
            (None, _) => "",
        };
        let _ = writeln!(
            out,
            "{prefix}{repo_part}: {target} ({}) を{action}{space_part}{asking_part}",
            c.name
        );
    }
    for s in &report.skipped {
        let target = s
            .terminal
            .as_deref()
            .or(s.worktree.as_deref())
            .unwrap_or(&s.name);
        let repo_part = s.repo.as_deref().unwrap_or("-");
        let _ = writeln!(out, "{prefix}見送り: {repo_part} {target} — {}", s.detail);
    }
    for e in &report.errors {
        let target = e
            .terminal
            .as_deref()
            .or(e.worktree.as_deref())
            .unwrap_or(&e.name);
        let repo_part = e.repo.as_deref().unwrap_or("-");
        let _ = writeln!(out, "!! 失敗: {repo_part} {target} — {}", e.error);
    }
    if report.cleaned.is_empty() && report.skipped.is_empty() && report.errors.is_empty() {
        let _ = writeln!(out, "{prefix}片付け対象の release 専用ワーカーは無い");
    }
    let asking_skipped = report.asking_skipped_count();
    if !opts.include_asking && asking_skipped > 0 {
        let mut cmd = String::from("pjp mq prune");
        if let Some(repo) = &opts.repo {
            cmd.push(' ');
            cmd.push_str(&repo.to_string());
        }
        if let Some(addr) = &opts.terminal {
            cmd.push_str(" --terminal ");
            cmd.push_str(addr);
        }
        cmd.push_str(" --include-asking");
        let _ = writeln!(
            out,
            "案内: pjp.asking 付きの見送り ({asking_skipped} 件) も含めて片付けるなら: {cmd}"
        );
    }
    Ok(if failed { exit::FAILURE } else { exit::OK })
}

fn doctor(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &[], &[])?;
    p.none_left()?;
    let store = Store::open(r)?;
    let now = r.now()?;
    let mut bad = false;
    let mut line = |ok: bool, what: &str, detail: &str| {
        bad |= !ok;
        let _ = writeln!(out, "{} {what}: {detail}", if ok { "OK" } else { "NG" });
    };
    if who::off(r) {
        line(true, OFF_ENV, "off (この端末では使わない)");
    }
    let gh = r.which("gh").is_some();
    line(
        gh,
        "gh",
        if gh {
            "PATH にある"
        } else {
            "PATH に無い (GitHub を読めない)"
        },
    );
    if gh {
        let host = p.repo.as_ref().map_or(crate::model::GITHUB, RepoKey::host);
        // 出力 (アカウント・token の形) は見せず、通ったかだけを見る
        let ok = r
            .run(
                &pjp_core::process::Cmd::new("gh")
                    .args(["auth", "status", "--hostname", host])
                    .timeout(Duration::from_secs(30)),
            )
            .is_ok_and(|o| o.success());
        line(
            ok,
            "gh の認証",
            &format!(
                "{host} {}",
                if ok {
                    "通った"
                } else {
                    "通らない (gh auth status で見る)"
                }
            ),
        );
    }
    let alive = store.worker_alive()?;
    line(
        true,
        "常駐",
        if alive {
            "動いている"
        } else {
            "動いていない (依頼があれば起きる)"
        },
    );
    let hc = r.which("hc").is_some();
    line(
        true,
        "hc",
        if hc {
            "ある (常駐を起こし、端末へ知らせを送る)"
        } else {
            "無い (待っている会話が 1 手ずつ進める)"
        },
    );
    match store.user_config() {
        Ok(user) => {
            line(true, "手元の設定", "読めた (無ければ既定)");
            line(
                true,
                "ホスト別の設定",
                &host_worker_text(user.host.as_ref()),
            );
        }
        Err(e) => line(false, "手元の設定", e.message()),
    }
    let hub_rules = match load_hub_child(r) {
        Ok((_, Some(_), rules)) => {
            line(true, "hub.toml", "読めた");
            Ok(rules)
        }
        Ok((_, None, rules)) => {
            line(true, "hub.toml", "なし (未設定)");
            Ok(rules)
        }
        Err(e) => {
            let msg = e.message().to_owned();
            line(false, "hub.toml", &msg);
            Err(msg)
        }
    };
    for repo in store.repos() {
        match repo.load(&store, now) {
            Ok(s) => {
                let daily_used = s.circuit.worker_daily_count(now);
                let daily_part = if daily_used > 0 {
                    format!("・本日ワーカー起動 {daily_used} 回")
                } else {
                    String::new()
                };
                line(
                    s.bad_lines == 0,
                    &format!("置き場 {}", repo.key),
                    &format!(
                        "依頼 {} 件・知らせ {} 件・読めない行 {}{daily_part}",
                        s.intents.len(),
                        s.events.len(),
                        s.bad_lines
                    ),
                );
            }
            Err(e) => line(false, &format!("置き場 {}", repo.key), e.message()),
        }
    }
    if let Some(key) = &p.repo {
        let repo = store.repo(key);
        let state = repo.load(&store, now)?;
        match look_resolved(r, &store, &repo.key, &state, &mut Contains::new()) {
            Err(e) => line(false, "repo の設定", e.message()),
            Ok((resolved, obs)) => {
                let c = &resolved.config;
                let vis = obs.meta.visibility.map_or("不明", RepoVisibility::name);
                let fork = match obs.meta.is_fork {
                    Some(true) => "fork",
                    Some(false) => "非 fork",
                    None => "fork 不明",
                };
                let repo_file_desc = match &obs.config {
                    RepoConfigSource::Present(_) => format!("あり (visibility={vis}・{fork})"),
                    RepoConfigSource::Absent => format!("なし (visibility={vis}・{fork})"),
                    RepoConfigSource::InvalidObject => {
                        format!("不正なオブジェクト (visibility={vis}・{fork})")
                    }
                };
                line(true, "repo の .pjp/mq.toml", &repo_file_desc);

                let base_desc = match resolved.base_kind {
                    BaseKind::RepoFile => {
                        if resolved.skipped_defaults.is_empty() {
                            "repo の .pjp/mq.toml ([[defaults]] は使わない)".to_owned()
                        } else {
                            let skipped: Vec<String> = resolved
                                .skipped_defaults
                                .iter()
                                .map(|s| format!("{} [{}]", s.label, s.reason))
                                .collect();
                            format!("repo の .pjp/mq.toml (不適用: {})", skipped.join("・"))
                        }
                    }
                    BaseKind::GlobalDefaults => {
                        format!("組み込み既定 + {}", resolved.applied_defaults.join(" → "))
                    }
                    BaseKind::BuiltinDefault => {
                        "組み込み既定 (一致する [[defaults]] なし)".to_owned()
                    }
                };
                line(true, "設定の土台", &base_desc);
                if resolved.base_kind != BaseKind::RepoFile {
                    for s in &resolved.skipped_defaults {
                        line(
                            true,
                            "除外した既定ルール",
                            &format!("{}: {}", s.label, s.reason),
                        );
                    }
                }

                let mirror_desc = if c.mirror.enabled {
                    format!("on (prefix={})", c.mirror.label_prefix)
                } else {
                    "off".to_owned()
                };
                let up_to_date_desc = format!(
                    "require_up_to_date={}・auto_update_branch={} (上限 {} 回)",
                    c.merge.require_up_to_date,
                    c.merge.auto_update_branch,
                    c.merge.max_update_branch_attempts,
                );
                let what = format!(
                    "merge.mode={}・release.strategy={}・まとめる待ち {} 秒 (上限 {} 秒)・承認の期限 {} 秒・版上げ PR の merge {}・mirror={mirror_desc}・{up_to_date_desc}",
                    c.merge.mode.name(),
                    c.release.strategy.name(),
                    c.release.debounce_seconds,
                    c.release.max_hold_seconds,
                    c.merge.approval_ttl_seconds,
                    if c.release.bump_pr_auto_merge {
                        "含む"
                    } else {
                        "別に聞く"
                    }
                );
                line(true, "効いている設定", &what);
                if c.merge.allowed_pr_authors.is_some() || c.release.allowed_pr_authors.is_some() {
                    let fmt_authors = |opt: &Option<Vec<String>>| match opt {
                        None => "制限なし".to_owned(),
                        Some(list) if list.is_empty() => "全員拒否 ([])".to_owned(),
                        Some(list) => list.join("・"),
                    };
                    line(
                        true,
                        "PR 作成者の制限",
                        &format!(
                            "merge={}・release={}",
                            fmt_authors(&c.merge.allowed_pr_authors),
                            fmt_authors(&c.release.allowed_pr_authors),
                        ),
                    );
                }
                let (looked, picked) = look_for_doctor(r, &resolved, &hub_rules);
                if let Some((what, ok, text)) = looked {
                    let what = match &c.release.worker.machine {
                        Some(m) => format!("{what} ({m})"),
                        None => what.to_owned(),
                    };
                    line(ok, &what, &text);
                }
                let unused = unused_account(r, &resolved, picked.as_ref());
                let (worker_ok, worker_desc) = format_doctor_worker(
                    r,
                    &store,
                    &repo.key,
                    state.circuit.worker_daily_count(now),
                    &resolved,
                    &hub_rules,
                    picked,
                );
                line(worker_ok, "release 専用ワーカー", &worker_desc);
                line(true, "項目の由来", &resolved.origin_summary());
                for t in &resolved.tightened {
                    line(true, "手元での厳格化", t);
                }
                for why in resolved.unused_notes.iter().chain(&unused) {
                    line(true, "使わない手元の値", why);
                }
            }
        }
    }
    Ok(if bad { exit::FAILURE } else { exit::OK })
}

/// `mq.host.toml` の中身と、どこから来たものか。
fn host_worker_text(host: Option<&HostWorker>) -> String {
    host.map_or_else(
        || "なし (共通の設定だけを使う)".to_owned(),
        |h| {
            let mut parts = vec![format!("cli={}", h.cli.name())];
            parts.extend(h.account.as_ref().map(|a| format!("account={}", a.name())));
            parts.extend(h.level.map(|l| format!("level={}", l.name())));
            parts.extend(h.model.as_ref().map(|m| format!("model={m}")));
            parts.extend(h.effort.map(|e| format!("effort={}", e.name())));
            let from = if h.deployed {
                "dotfiles がホストの値から配ったもの"
            } else {
                "手で書いたもの"
            };
            format!("{} ({from})", parts.join("・"))
        },
    )
}

/// `doctor` の 1 行 (見出し・使えるか・文)。
type Looked = (&'static str, bool, String);

/// release 専用ワーカーを起こすときの確かめを、いましてみた結果 (使える CLI を探すか、使うと決まっている claude を見る) と、起こす設定。ワーカーを
/// 使わない・確かめるもの (claude) でない CLI に決まっている・`hub.toml` を読めない repo では、確かめない。
fn look_for_doctor(
    r: &dyn Runner,
    resolved: &ResolvedConfig,
    hub_rules: &std::result::Result<ChildRules, String>,
) -> (Option<Looked>, Option<ResolvedHcWorker>) {
    let (w, origins) = (&resolved.config.release.worker, Some(&resolved.origins));
    let Ok(rules) = hub_rules else {
        return (None, None);
    };
    let given = inspect_hc_worker_with_rules(w, origins, rules);
    if !w.enabled || resolve_backend_for(r, w, &[]) != ResolvedBackend::Hc {
        return (None, given);
    }
    let failed = |e: &Error| clean(e.message(), 200);
    if let Some(given) = given {
        let looked = check_given(r, w, &given).map(|looked| {
            let (ok, text) = match &looked {
                Err(e) => (false, format!("確かめられない ({})", failed(e))),
                Ok(c) if c.program().is_some() => (true, c.to_string()),
                Ok(c) => {
                    let fix = c.fix().map_or_else(String::new, |f| format!("。手は、{f}"));
                    let text = format!("{c} → 起こせない (release の依頼は、元の会話へ返す{fix})");
                    (false, text)
                }
            };
            ("指定した CLI", ok, text)
        });
        return (looked, Some(given));
    }
    let (found, ok, text) = match search_clis(r, w, &[]) {
        Err(e) => (None, false, format!("探せない ({})", failed(&e))),
        Ok(list) => {
            let usable = list.iter().find(|c| c.program().is_some()).map(|c| c.cli);
            let then = usable.map_or_else(
                || "どれも使えない (release の依頼は、元の会話へ返す)".to_owned(),
                |cli| {
                    format!(
                        "{} で起こす (ログインの印で見た。切れていたら、起こした後に次の CLI へ替える)",
                        cli.name()
                    )
                },
            );
            let text = format!("{} → {then}", list_candidates(&list));
            (usable, usable.is_some(), text)
        }
    };
    let picked = found.map(|cli| inspect_found_worker(w, origins, rules, cli));
    (Some(("使える CLI", ok, text)), picked)
}

/// 起こす CLI (`picked`) が claude でないので、設定の `account` を使わないとき、そのわけ。
fn unused_account(
    r: &dyn Runner,
    resolved: &ResolvedConfig,
    picked: Option<&ResolvedHcWorker>,
) -> Option<String> {
    const KEY: &str = "release.worker.account";
    let w = &resolved.config.release.worker;
    let picked = picked.filter(|p| p.cli != WorkerCli::Claude)?;
    let hc = resolve_backend_for(r, w, &[]) == ResolvedBackend::Hc;
    (hc && w.account.is_some()).then(|| {
        format!(
            "{}の {KEY} は使わない (起こす CLI が {}。アカウントは claude だけのもの)",
            resolved.origins[KEY],
            picked.cli.name()
        )
    })
}

fn format_doctor_daily_limit(used: u32, limit: u32, repo: &RepoKey) -> String {
    if limit == 0 {
        format!("daily_limit=0 (本日 {used}/0・自動起動不可)")
    } else if used >= limit {
        format!("daily_limit={limit} (本日 {used}/{limit}・上限到達、解除: pjp mq resume {repo})")
    } else {
        format!("daily_limit={limit} (本日 {used}/{limit})")
    }
}

fn format_doctor_worker(
    r: &dyn Runner,
    store: &Store,
    repo_key: &RepoKey,
    daily_used: u32,
    resolved: &ResolvedConfig,
    hub_rules: &std::result::Result<ChildRules, String>,
    picked: Option<ResolvedHcWorker>,
) -> (bool, String) {
    let w = &resolved.config.release.worker;
    let enabled_str = if w.enabled { "on" } else { "off" };
    let resolved_backend = resolve_backend_for(r, w, &[]);
    let backend_str = if w.backend == WorkerBackend::Auto {
        if auto_fell_back_to_hc(r, w, &[]) {
            "auto (hc・Orca 非対応のためフォールバック)".to_owned()
        } else {
            format!("auto ({})", resolved_backend.name())
        }
    } else {
        w.backend.name().to_owned()
    };
    let daily_part = format_doctor_daily_limit(daily_used, w.daily_limit, repo_key);
    let machine_part = w
        .machine
        .as_deref()
        .map_or_else(String::new, |m| format!("・machine={m}"));

    if resolved_backend == ResolvedBackend::Orca {
        if let Some(cli) = w.cli
            && cli != WorkerCli::Claude
        {
            return (
                !w.enabled,
                format!(
                    "{enabled_str}・backend={backend_str}・cli={} (警告: Orca は claude のみ対応のため起動時は escalated)・{daily_part}{machine_part}",
                    cli.name()
                ),
            );
        }
        let account_part = w.account.as_ref().map_or_else(String::new, |a| {
            format!(
                "・account={} (警告: Orca ではアカウントを選べないため起動時は escalated)",
                a.name()
            )
        });
        return (
            !w.enabled || w.account.is_none(),
            format!(
                "{enabled_str}・backend={backend_str}・cli=claude (Orca 固定){account_part}・{daily_part}{machine_part}"
            ),
        );
    }

    let dir_origin = resolved
        .origins
        .get("release.worker.dir")
        .map(String::as_str);
    let dir_desc = match (&w.machine, &w.dir) {
        (None, None) => format!("{} (既定)", store.worker_dir().display()),
        (None, Some(raw)) => {
            let origin = dir_origin.unwrap_or("mq.toml の [release.worker].dir");
            match resolve_local_worker_dir(r, store, Some(raw)) {
                Ok(p) => format!("{} ({origin})", p.display()),
                Err(_) => format!("{raw} ({origin})"),
            }
        }
        (Some(_), None) => format!("{REMOTE_DEFAULT_WORKER_DIR_DISPLAY} (既定・リモート側で展開)"),
        (Some(_), Some(raw)) => {
            let origin = dir_origin.unwrap_or("mq.toml の [release.worker].dir");
            format!("{raw} ({origin}・リモート側で展開)")
        }
    };

    match hub_rules {
        Err(err_msg) => (
            !w.enabled,
            format!(
                "{enabled_str}・backend={backend_str}・hub.toml エラーのため解決不可 ({err_msg})・{daily_part}{machine_part}・dir={dir_desc}"
            ),
        ),
        Ok(rules) => {
            let ready = picked.is_some();
            // CLI が決まっていなければ、最初に試す CLI で起こすときのアカウントと強さを見せる
            let (cli_part, shown) = match picked {
                Some(p) => (format!("{} ({})・", p.cli.name(), p.cli_origin), p),
                None => {
                    let why = if w.enabled {
                        "使えるものが無い (使う CLI にログインするか、~/.config/pjp/mq.toml の [release.worker] か ~/.config/pjp/hub.toml の [child].default_cli で決める)"
                    } else {
                        "自動で探す (claude → agy → codex の順に、ログイン済みの最初の 1 つ)"
                    };
                    let origins = Some(&resolved.origins);
                    let first = inspect_found_worker(w, origins, rules, WorkerCli::ALL[0]);
                    (format!("{why}・{} なら ", first.cli.name()), first)
                }
            };
            let account_part = shown
                .account_text()
                .map_or_else(String::new, |a| format!("{a}・"));
            let level_part = shown
                .level
                .as_ref()
                .map_or_else(String::new, |(l, origin)| {
                    format!("level={} ({origin})・", l.name())
                });
            let (model, model_origin) = (&shown.model, &shown.model_origin);
            let model_desc = if model == WORKER_MODEL_DEFAULT {
                format!("{model} (CLI 既定モデル・{model_origin})")
            } else {
                format!("{model} ({model_origin})")
            };
            let effort_desc = if shown.effective_effort != shown.effort.name() {
                format!(
                    "{} ({} から CLI 制約で丸め・{})",
                    shown.effective_effort,
                    shown.effort.name(),
                    shown.effort_origin
                )
            } else {
                format!("{} ({})", shown.effective_effort, shown.effort_origin)
            };
            (
                !w.enabled || ready,
                format!(
                    "{enabled_str}・backend={backend_str}・cli={cli_part}{account_part}{level_part}model={model_desc}・effort={effort_desc}・{daily_part}{machine_part}・dir={dir_desc}"
                ),
            )
        }
    }
}

fn log(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = Line::read(rest, &["--json"], &["--date", "--tail"])?;
    p.none_left()?;
    let date = p.value("--date")?;
    if let Some(d) = date
        && !(d.len() == 10 && d.chars().all(|c| c.is_ascii_digit() || c == '-'))
    {
        return Err(Error::config(format!(
            "--date は YYYY-MM-DD の形にする ({d})"
        )));
    }
    let count: usize = match p.value("--tail")? {
        Some(v) => v
            .parse()
            .map_err(|_| Error::config(format!("--tail は 0 以上の整数にする ({v})")))?,
        None => 20,
    };
    let slug = p.repo.as_ref().map(RepoKey::slug);
    let Some(path) = Store::open(r)?.log_file(date) else {
        let _ = writeln!(out, "控えはまだ無い");
        return Ok(exit::OK);
    };
    let (lines, _) = read_jsonl(&path, None)?;
    let lines: Vec<&Value> = lines
        .iter()
        .filter(|v| slug.as_ref().is_none_or(|s| v["repo"] == json!(s)))
        .collect();
    for v in lines.iter().skip(lines.len().saturating_sub(count)) {
        if p.flag("--json") {
            let _ = writeln!(out, "{v}");
        } else {
            let _ = writeln!(
                out,
                "{} {} {} {}",
                v["at"].as_str().and_then(|t| t.get(11..19)).unwrap_or("?"),
                v["repo"].as_str().unwrap_or("-"),
                v["what"].as_str().unwrap_or("?"),
                v["detail"]
            );
        }
    }
    if lines.is_empty() {
        let _ = writeln!(out, "当たる控えは無い ({})", path.display());
    }
    Ok(exit::OK)
}

#[cfg(test)]
mod tests;
