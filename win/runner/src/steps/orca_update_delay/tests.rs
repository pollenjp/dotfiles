//! ## 確かめること
//!
//! - 名札: id・order 98 (Orca を入れる手順 orca (97) の後)・道具の switch windowsOrca。日数は Orca が受ける範囲 (1〜90) で、題の日数の字と同じ
//! - 揃っていれば (7) どの mode でも書かない。違う・無ければ check と dry-run は知らせるだけ (印・写し・書く本文のどれも無い)
//! - apply: Orca が動いていなければ、Orca の印 (maintenance。この runner の pid・作られた時刻と、読む本文が出したホスト名と token) を取ってから
//!   読み直し、db (と -wal) を写し、書く本文に読んだ revision・hash と、値の所だけを差し替えた payload を渡し、印を手放して ok。payload の
//!   ファイルは残さない
//! - Orca が動いている (participants の印の pid が生きていて名前が orca で始まる・ホスト名や OS の違う印・読めない印・ほかの maintenance・
//!   orca status が動いていると答えた・確かめられなかった) ときは、どの mode でも書かず、apply は manual と Orca を終える ※。印を取った後に
//!   動き始めたのを見つけたときも書かずに印を手放す。pid の無い印と、pid が Orca でないプロセスに使い回された印は数えない。Orca の CLI が
//!   無ければ orca status は見ない
//! - 前に落ちた runner の印 (maintenance。この手順の目印があり、pid が無い・使い回された・今の runner の pid・空のディレクトリ) は、apply が
//!   片付けてから進め、check と dry-run は知らせるだけ (消さない)。生きている runner の印は片付けない
//! - profile がまだできていない (一覧・db・settings・ui が無い・telemetry だけ・古い表の形) は manual と Orca を一度起こす ※。pwsh も打たない
//!   (一覧と db が無いとき)
//! - 形が違う (表の形の版・列・profile id・hash・key が数でない・2 つある・分割の表・authority の印が無い・一覧が読めない) は manual と、
//!   画面で選ぶ ※ (書かない)
//! - 書く本文が断った (確かめが合わない)・落ちた・読む本文が落ちた・PowerShell が無いのは誤り。印は手放し、payload のファイルは残さない

use super::*;
use crate::host::Groups;
use crate::manifest::Roots;
use crate::process::{CommandSpec, Exit, RunResult, Sys};
use crate::report::Kind;
use crate::testutil::{FakeSys, TempDir};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const APPLY: Mode = Mode::Apply { force: false };
const DRY: Mode = Mode::DryRun { force: false };
const ON: &str = "[tools]\nwindowsOrca = true\n";
const PROFILE: &str = "local-default";
const HOST: &str = "pc-01";
const TOKEN: &str = "0123abcd-4567-89ef-0123-456789abcdef";
const OTHER_TOKEN: &str = "fedcba98-7654-3210-fedc-ba9876543210";
/// この試験の runner (今のプロセス) が作られた時刻として、偽の読む本文が答える値
const RUNNER_START: i64 = 1_765_500_000_500;

/// Orca が書く形の settings (`JSON.stringify` の 1 行)。入れ子の同じ名前の key は触らない
const SETTINGS_3: &str = r#"{"telemetry":{"optedIn":false},"theme":"dark","name":"一覧","updateDelayDays":3,"nested":{"updateDelayDays":1}}"#;
const SETTINGS_3_TO_7: &str = r#"{"telemetry":{"optedIn":false},"theme":"dark","name":"一覧","updateDelayDays":7,"nested":{"updateDelayDays":1}}"#;
const SETTINGS_NONE: &str = r#"{"telemetry":{"optedIn":false},"theme":"dark"}"#;
const SETTINGS_NONE_TO_7: &str =
    r#"{"telemetry":{"optedIn":false},"theme":"dark","updateDelayDays":7}"#;
const SETTINGS_7: &str = r#"{"telemetry":{"optedIn":false},"theme":"dark","updateDelayDays":7}"#;

/// 試験の Windows のホーム・Orca の userData・記録の置き場
struct World {
    t: TempDir,
}

impl World {
    /// Orca が一度動いた後の形 (profile の一覧・db・authority の印) を作る
    fn new(tag: &str) -> World {
        let w = World {
            t: TempDir::new(tag),
        };
        w.t.write(
            "home/AppData/Roaming/orca/orca-profile-index.json",
            &format!(r#"{{"version":1,"activeProfileId":"{PROFILE}","profiles":[{{"id":"{PROFILE}","name":"Local"}}]}}"#),
        );
        w.t.write(
            &format!("home/AppData/Roaming/orca/profiles/{PROFILE}/profile-state.db"),
            "SQLite format 3 (fake)",
        );
        w.t.write(
            &format!("home/AppData/Roaming/orca/profiles/{PROFILE}/profile-state.db.authority"),
            "sqlite\n",
        );
        w.t.write(
            "home/AppData/Local/Programs/orca/resources/bin/orca.exe",
            "",
        );
        w
    }

    fn orca_exe(&self) -> PathBuf {
        self.t
            .path()
            .join("home/AppData/Local/Programs/orca/resources/bin/orca.exe")
    }

    /// maintenance に印を置く
    fn maintenance_owner(&self, token: &str, json: &str) -> PathBuf {
        self.t.write(
            &format!("home/AppData/Roaming/orca/.profile-state-access/maintenance/{token}.owner"),
            json,
        )
    }

    fn user_data(&self) -> PathBuf {
        self.t.path().join("home/AppData/Roaming/orca")
    }

    fn db(&self) -> PathBuf {
        self.user_data()
            .join("profiles")
            .join(PROFILE)
            .join("profile-state.db")
    }

    fn access(&self) -> PathBuf {
        self.user_data().join(".profile-state-access")
    }

    fn state(&self) -> PathBuf {
        self.t.path().join("state")
    }

    /// participants に印を置く
    fn participant(&self, token: &str, pid: u32, host: &str, platform: &str) {
        self.t.write(
            &format!("home/AppData/Roaming/orca/.profile-state-access/participants/{token}/{token}.owner"),
            &format!(
                r#"{{"token":"{token}","pid":{pid},"host":"{host}","platform":"{platform}","pidNamespace":null,"machineIdentity":"win32-machine-guid:0","processStartIdentity":"win32-creation-ms:1"}}"#
            ),
        );
    }

    /// 写しのディレクトリ (1 回の apply で 1 つ)
    fn backups(&self) -> Vec<PathBuf> {
        let root = self.state().join("orca-update-delay").join("backup");
        let mut v: Vec<PathBuf> = std::fs::read_dir(root)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    fn payload_file(&self) -> PathBuf {
        self.state()
            .join("orca-update-delay")
            .join("next-settings.json")
    }

    fn run(&self, sys: &FakeSys, mode: Mode) -> (Outcome, String) {
        let mut out = Vec::new();
        let host =
            crate::host::parse(ON, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let o = {
            let mut ctx = Ctx {
                repo: self.t.path().join("dotfiles"),
                roots: Roots::from_home(&self.t.path().join("home")),
                state_dir: self.state(),
                host,
                sys,
                out: &mut out,
            };
            let mut rows = OrcaUpdateDelay.run(&mut ctx, mode);
            assert_eq!(rows.len(), 1, "{rows:?}");
            rows.remove(0)
        };
        (o, String::from_utf8(out).unwrap())
    }
}

/// 試験の Windows を整える関数
type Setup = Box<dyn Fn(&World)>;
/// 偽の db を変える関数
type Tweak = Box<dyn Fn(&mut FakeDb)>;
/// 生きている pid・作られた時刻 (ms。読めなければ None)・名前・何回目の読む本文から生きているか
type Alive = (u32, Option<i64>, &'static str, usize);

/// 書く本文への答え
#[derive(Clone, Debug)]
enum WriteAnswer {
    /// 書く (受けた値を確かめ、偽の db を書き換える)
    Write,
    /// 確かめが合わない
    Conflict(&'static str),
    /// 落ちる
    Fail,
}

/// 偽の db と PowerShell (読む本文・書く本文に、本物と同じ形の行で答える)
#[derive(Clone, Debug)]
struct FakeDb {
    /// db の頭の 18・19 バイト目 (WAL なら 2)
    header_version: i64,
    user_version: i64,
    columns: Vec<(&'static str, &'static str, &'static str, i64, i64)>,
    profile_id: String,
    revision: i64,
    domains: Vec<String>,
    parts_settings: Option<i64>,
    settings: Option<String>,
    /// 生きている pid (何回目の読む本文から生きているか)
    alive: Vec<Alive>,
    write: WriteAnswer,
    read_fails: bool,
    reads: usize,
    /// orca status が「動いている」と答え始める回 (None なら止まっている)
    cli_running_from: Option<usize>,
    /// orca status が落ちる
    cli_fails: bool,
    cli_calls: usize,
    /// 書く本文が受けた env と、そのときの maintenance の印・payload のファイルの中身
    writes: Vec<WriteSeen>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WriteSeen {
    revision: String,
    old_hash: String,
    new_hash: String,
    profile_id: String,
    payload: String,
    /// 書く本文が流れたときの maintenance の中身 (ファイルの名前と中身)
    maintenance: Vec<(String, String)>,
}

impl FakeDb {
    fn with_settings(settings: &str) -> FakeDb {
        FakeDb {
            header_version: 2,
            user_version: 3,
            columns: vec![
                ("profile_state_meta", "key", "TEXT", 1, 1),
                ("profile_state_meta", "value", "TEXT", 1, 0),
                ("profile_state_documents", "domain", "TEXT", 1, 1),
                ("profile_state_documents", "payload", "TEXT", 1, 0),
                ("profile_state_documents", "domain_version", "INTEGER", 1, 0),
                ("profile_state_documents", "revision", "INTEGER", 1, 0),
                ("profile_state_documents", "updated_at", "INTEGER", 1, 0),
                ("profile_state_documents", "content_hash", "TEXT", 1, 0),
            ],
            profile_id: PROFILE.to_string(),
            revision: 41,
            domains: vec!["settings".into(), "ui".into(), "repos".into()],
            parts_settings: Some(0),
            settings: Some(settings.to_string()),
            alive: Vec::new(),
            write: WriteAnswer::Write,
            read_fails: false,
            reads: 0,
            cli_running_from: None,
            cli_fails: false,
            cli_calls: 0,
            writes: Vec::new(),
        }
    }

    fn read(&mut self, c: &CommandSpec) -> RunResult {
        self.reads += 1;
        if self.read_fails {
            return RunResult {
                exit: Exit::Code(1),
                output: vec!["error: unable to open database file".into()],
            };
        }
        let mut out = vec![format!("host {HOST}"), format!("token {TOKEN}")];
        let pids = c.env_value("DOTFILES_ORCA_PIDS").unwrap_or_default();
        let asked = |pid: u32| pids.split(',').any(|p| p == pid.to_string());
        let me = std::process::id();
        if asked(me) {
            out.push(format!("alive {me} {RUNNER_START} dotfiles-win"));
        }
        for (pid, start, name, from) in &self.alive {
            if self.reads >= *from && asked(*pid) {
                let start = start.map_or("-".to_string(), |s| s.to_string());
                out.push(format!("alive {pid} {start} {name}"));
            }
        }
        out.push(format!(
            "header 100 {} {}",
            self.header_version, self.header_version
        ));
        out.push("open immutable".into());
        out.push(format!("user_version {}", self.user_version));
        for t in [
            "profile_state_automation_runs",
            "profile_state_automation_runs_meta",
            "profile_state_document_parts",
            "profile_state_document_parts_meta",
            "profile_state_documents",
            "profile_state_meta",
        ] {
            out.push(format!("table {t}"));
        }
        for (t, n, ty, nn, pk) in &self.columns {
            out.push(format!("column {t} {n} {ty} {nn} {pk}"));
        }
        out.push(format!("meta profile_id text {}", self.profile_id));
        out.push(format!("meta revision text {}", self.revision));
        for d in &self.domains {
            out.push(format!("domain {d}"));
        }
        if let Some(s) = &self.settings {
            out.push(format!(
                "settings integer 1 integer {} integer 1765500000000 text {} text",
                self.revision - 1,
                crate::fsutil::sha256_bytes(s.as_bytes())
            ));
            out.push(format!(
                "payload {}",
                s.bytes().map(|b| format!("{b:02X}")).collect::<String>()
            ));
        }
        out.push(match self.parts_settings {
            Some(n) => format!("parts_settings {n}"),
            None => "parts_settings absent".into(),
        });
        RunResult {
            exit: Exit::Code(0),
            output: out,
        }
    }

    fn write(&mut self, c: &CommandSpec, access: &Path) -> RunResult {
        let env = |k: &str| c.env_value(k).unwrap_or_default();
        let maintenance = access.join("maintenance");
        let mut held: Vec<(String, String)> = std::fs::read_dir(&maintenance)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| {
                        (
                            e.file_name().to_string_lossy().into_owned(),
                            std::fs::read_to_string(e.path()).unwrap_or_default(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        held.sort();
        let payload = std::fs::read_to_string(env("DOTFILES_ORCA_PAYLOAD")).unwrap_or_default();
        self.writes.push(WriteSeen {
            revision: env("DOTFILES_ORCA_REVISION"),
            old_hash: env("DOTFILES_ORCA_OLD_HASH"),
            new_hash: env("DOTFILES_ORCA_NEW_HASH"),
            profile_id: env("DOTFILES_ORCA_PROFILE_ID"),
            payload: payload.clone(),
            maintenance: held,
        });
        match self.write.clone() {
            WriteAnswer::Write => {
                self.revision += 1;
                self.settings = Some(payload);
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![format!("written {} 1765500009999", self.revision)],
                }
            }
            WriteAnswer::Conflict(why) => RunResult {
                exit: Exit::Code(2),
                output: vec![format!("conflict {why}")],
            },
            WriteAnswer::Fail => RunResult {
                exit: Exit::Code(1),
                output: vec!["error: database is locked".into()],
            },
        }
    }
}

impl FakeDb {
    /// `orca status --json` (Orca の CLI の `--json` の包み)
    fn cli(&mut self, c: &CommandSpec) -> RunResult {
        assert_eq!(c.args_lossy(), vec!["status", "--json"]);
        self.cli_calls += 1;
        if self.cli_fails {
            return RunResult {
                exit: Exit::Code(1),
                output: vec![
                    r#"{"ok":false,"error":{"code":"runtime_error","message":"boom"}}"#.into(),
                ],
            };
        }
        let running = self.cli_running_from.is_some_and(|n| self.cli_calls >= n);
        let body = if running {
            r#"{"ok":true,"result":{"app":{"running":true,"pid":4321},"runtime":{"state":"ready","reachable":true,"runtimeId":"r1"},"graph":{"state":"ready"}}}"#
        } else {
            r#"{"ok":true,"result":{"app":{"running":false,"pid":null},"runtime":{"state":"stale_bootstrap","reachable":false,"runtimeId":null},"graph":{"state":"not_running"}}}"#
        };
        RunResult {
            exit: Exit::Code(0),
            output: vec![body.into()],
        }
    }
}

fn sys(w: &World, db: &Arc<Mutex<FakeDb>>) -> FakeSys {
    let db = Arc::clone(db);
    let access = w.access();
    let orca_exe = w.orca_exe();
    FakeSys::new(move |c| {
        let mut d = db.lock().unwrap();
        if c.program == orca_exe {
            d.cli(c)
        } else if c.env_value("DOTFILES_ORCA_PAYLOAD").is_some() {
            d.write(c, &access)
        } else {
            d.read(c)
        }
    })
    .with_program("pwsh", "C:/pwsh/pwsh.exe")
}

/// この手順が置く形の maintenance の印 (目印と、作られた時刻)
fn runner_owner(token: &str, pid: u32, start: i64) -> String {
    format!(
        r#"{{"token":"{token}","pid":{pid},"host":"{HOST}","platform":"win32","pidNamespace":null,"dotfilesStep":"orca-update-delay","dotfilesStartMs":{start}}}"#
    )
}

fn fake(settings: &str) -> Arc<Mutex<FakeDb>> {
    Arc::new(Mutex::new(FakeDb::with_settings(settings)))
}

#[test]
fn info_runs_after_the_orca_install_with_a_days_value_orca_accepts() {
    let i = OrcaUpdateDelay.info();
    assert_eq!(i.id, "orca-update-delay");
    assert_eq!(i.order, 98);
    assert_eq!(i.gate, Gate::Tool("windowsOrca"));
    assert!(i.ported);
    let install = crate::steps::ps1::SPECS
        .iter()
        .find(|s| s.id == "orca")
        .unwrap();
    assert!(install.order < i.order);
    assert_eq!(install.gate, i.gate);
    // Orca の normalizeUpdateDelayDays は 1〜90 を受け、それより大きい値は 90 に丸める
    assert!((1..=90).contains(&DELAY_DAYS), "{DELAY_DAYS}");
    // 題の日数の字は、版の猶予 (pin-updates の GRACE_DAYS) と同じ日数にする
    assert!(
        i.title.contains(&format!("({DELAY_DAYS} 日)")),
        "{}",
        i.title
    );
}

#[test]
fn already_seven_writes_nothing_in_any_mode() {
    for mode in [Mode::Check, DRY, APPLY] {
        let w = World::new("orca-delay-ok");
        let db = fake(SETTINGS_7);
        let (o, _) = w.run(&sys(&w, &db), mode);
        assert_eq!(o.kind, Kind::Ok, "{mode:?}: {o:?}");
        assert!(o.text.contains("7 日"), "{}", o.text);
        assert!(o.notes.is_empty());
        assert!(db.lock().unwrap().writes.is_empty());
        assert!(!w.access().join("maintenance").exists());
        assert!(w.backups().is_empty());
    }
}

#[test]
fn check_and_dry_run_only_report() {
    for (settings, kind, shown) in [
        (SETTINGS_3, Kind::Fix, "3 日"),
        (SETTINGS_NONE, Kind::Missing, "無い"),
    ] {
        for mode in [Mode::Check, DRY] {
            let w = World::new("orca-delay-check");
            let db = fake(settings);
            let (o, _) = w.run(&sys(&w, &db), mode);
            assert_eq!(o.kind, kind, "{mode:?}: {o:?}");
            assert!(o.text.contains(shown), "{}", o.text);
            assert!(o.text.contains("7 日にする"), "{}", o.text);
            assert_eq!(o.text.starts_with("[dry-run]"), mode == DRY, "{}", o.text);
            assert!(o.notes.is_empty(), "{o:?}");
            assert_eq!(db.lock().unwrap().reads, 1);
            assert!(db.lock().unwrap().writes.is_empty());
            assert!(
                !w.access().exists(),
                "check は Orca の排他のディレクトリも作らない"
            );
            assert!(w.backups().is_empty());
            assert!(!w.payload_file().exists());
        }
    }
}

#[test]
fn apply_takes_orca_maintenance_backs_up_and_writes_only_the_value() {
    for (settings, after, before_shown) in [
        (SETTINGS_3, SETTINGS_3_TO_7, "前は 3 日"),
        (SETTINGS_NONE, SETTINGS_NONE_TO_7, "前は無かった"),
    ] {
        let w = World::new("orca-delay-apply");
        let wal = w.t.write(
            &format!("home/AppData/Roaming/orca/profiles/{PROFILE}/profile-state.db-wal"),
            "wal frames",
        );
        // 終えた Orca が消し残した印 (pid が生きていない) は数えない。Windows のホスト名は大文字小文字を見ずに比べる
        w.participant(OTHER_TOKEN, 5000, "PC-01", "win32");
        // pid が Orca でないプロセスに使い回された印も数えない
        w.participant("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", 6000, HOST, "win32");
        let db = fake(settings);
        db.lock().unwrap().alive = vec![(6000, Some(1), "svchost", 1)];
        let (o, out) = w.run(&sys(&w, &db), APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o.text.contains("7 日にした"), "{}", o.text);
        assert!(o.text.contains(before_shown), "{}", o.text);
        let d = db.lock().unwrap();
        // 印を取った後に読み直す
        assert_eq!(d.reads, 2);
        assert_eq!(
            d.writes,
            vec![WriteSeen {
                revision: "41".into(),
                old_hash: crate::fsutil::sha256_bytes(settings.as_bytes()),
                new_hash: crate::fsutil::sha256_bytes(after.as_bytes()),
                profile_id: PROFILE.into(),
                payload: after.into(),
                maintenance: vec![(
                    format!("{TOKEN}.owner"),
                    runner_owner(TOKEN, std::process::id(), RUNNER_START)
                )],
            }]
        );
        // orca status は、読む前と、印を取った後の 2 回
        assert_eq!(d.cli_calls, 2);
        // 手放し、payload のファイルを残さない。participants の印には触らない
        assert!(!w.access().join("maintenance").exists());
        assert!(!w.payload_file().exists());
        assert!(w.access().join("participants").join(OTHER_TOKEN).is_dir());
        // db と -wal を写した
        let runs = w.backups();
        assert_eq!(runs.len(), 1, "{runs:?}");
        assert_eq!(
            std::fs::read_to_string(runs[0].join("profile-state.db")).unwrap(),
            "SQLite format 3 (fake)"
        );
        assert_eq!(
            std::fs::read_to_string(runs[0].join("profile-state.db-wal")).unwrap(),
            "wal frames"
        );
        assert!(out.contains(&runs[0].display().to_string()), "{out}");
        drop(d);
        // 2 回目は揃っていて書かない
        std::fs::remove_file(&wal).unwrap();
        let (o, _) = w.run(&sys(&w, &db), APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(db.lock().unwrap().writes.len(), 1);
        assert_eq!(w.backups().len(), 1);
    }
}

#[test]
fn running_orca_is_never_written() {
    // 生きている pid の印 (Orca と CLI)・ホスト名の違う印・OS の違う印・読めない印・ほかの maintenance・orca status
    let cases: Vec<(&str, Setup, Vec<Alive>, &str)> = vec![
        (
            "alive",
            Box::new(|w: &World| w.participant(OTHER_TOKEN, 4321, HOST, "win32")),
            vec![(4321, Some(1), "Orca", 1)],
            "PID 4321",
        ),
        (
            "alive cli",
            Box::new(|w: &World| w.participant(OTHER_TOKEN, 4321, HOST, "win32")),
            vec![(4321, None, "orca", 1)],
            "PID 4321",
        ),
        (
            "host",
            Box::new(|w: &World| w.participant(OTHER_TOKEN, 4321, "another-pc", "win32")),
            vec![],
            "another-pc",
        ),
        (
            "platform",
            Box::new(|w: &World| w.participant(OTHER_TOKEN, 4321, HOST, "linux")),
            vec![],
            "linux",
        ),
        (
            "broken",
            Box::new(|w: &World| {
                w.t.write(
                    &format!("home/AppData/Roaming/orca/.profile-state-access/participants/{OTHER_TOKEN}/{OTHER_TOKEN}.owner"),
                    "{",
                );
            }),
            vec![],
            "確かめられない",
        ),
        (
            "maintenance",
            Box::new(|w: &World| {
                w.t.write(
                    &format!("home/AppData/Roaming/orca/.profile-state-access/maintenance/{OTHER_TOKEN}.owner"),
                    "{}",
                );
            }),
            vec![],
            "maintenance",
        ),
        (
            "cli running",
            Box::new(|_: &World| {}),
            vec![],
            "orca status",
        ),
        ("cli fails", Box::new(|_: &World| {}), vec![], "orca status"),
    ];
    for (name, setup, alive, shown) in cases {
        for mode in [Mode::Check, APPLY] {
            let w = World::new("orca-delay-running");
            setup(&w);
            let db = fake(SETTINGS_3);
            db.lock().unwrap().alive = alive.clone();
            db.lock().unwrap().cli_running_from = (name == "cli running").then_some(1);
            db.lock().unwrap().cli_fails = name == "cli fails";
            let (o, out) = w.run(&sys(&w, &db), mode);
            let want = if mode == APPLY {
                Kind::Manual
            } else {
                Kind::Fix
            };
            assert_eq!(o.kind, want, "{name} {mode:?}: {o:?}\n{out}");
            assert!(
                o.text.contains(shown) || out.contains(shown),
                "{name}: {o:?}\n{out}"
            );
            assert_eq!(o.notes, vec![QUIT_NOTE.to_string()], "{name}");
            assert!(db.lock().unwrap().writes.is_empty(), "{name}");
            assert!(w.backups().is_empty(), "{name}");
            assert!(!w.payload_file().exists(), "{name}");
            // ほかの maintenance は消さない。この手順の印は残さない
            let left: Vec<String> = std::fs::read_dir(w.access().join("maintenance"))
                .map(|rd| {
                    rd.filter_map(|e| e.ok())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            if name == "maintenance" {
                assert_eq!(left, vec![format!("{OTHER_TOKEN}.owner")]);
            } else {
                assert!(left.is_empty(), "{name}: {left:?}");
            }
        }
    }
}

#[test]
fn orca_started_after_the_first_read_is_not_written() {
    let w = World::new("orca-delay-race");
    w.participant(OTHER_TOKEN, 4321, HOST, "win32");
    let db = fake(SETTINGS_3);
    // 1 回目に読んだときは動いておらず、印を取った後に読み直すと動いている
    db.lock().unwrap().alive = vec![(4321, Some(1), "Orca", 2)];
    let (o, out) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}\n{out}");
    assert_eq!(o.notes, vec![QUIT_NOTE.to_string()]);
    assert_eq!(db.lock().unwrap().reads, 2);
    assert!(db.lock().unwrap().writes.is_empty());
    assert!(!w.access().join("maintenance").exists());
    assert!(w.backups().is_empty());

    // orca status が、印を取った後にだけ「動いている」と答える
    let w = World::new("orca-delay-race-cli");
    let db = fake(SETTINGS_3);
    db.lock().unwrap().cli_running_from = Some(2);
    let (o, out) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}\n{out}");
    assert_eq!(o.notes, vec![QUIT_NOTE.to_string()]);
    assert_eq!(db.lock().unwrap().cli_calls, 2);
    assert!(db.lock().unwrap().writes.is_empty());
    assert!(!w.access().join("maintenance").exists());
    assert!(w.backups().is_empty());
}

#[test]
fn stale_runner_lock_is_cleaned_by_apply_and_only_reported_by_check() {
    let me = std::process::id();
    // (場面, 印の pid, 印に書いた作られた時刻, 生きているプロセス)
    let cases: Vec<(&str, u32, i64, Vec<Alive>)> = vec![
        ("dead pid", 7000, 5, vec![]),
        (
            "reused pid",
            7000,
            5,
            vec![(7000, Some(9), "dotfiles-win", 1)],
        ),
        ("own pid", me, RUNNER_START, vec![]),
    ];
    for (name, pid, start, alive) in cases {
        for settings in [SETTINGS_7, SETTINGS_3] {
            let w = World::new("orca-delay-stale");
            let file = w.maintenance_owner(OTHER_TOKEN, &runner_owner(OTHER_TOKEN, pid, start));
            let db = fake(settings);
            db.lock().unwrap().alive = alive.clone();
            // check は知らせるだけで消さない
            let (o, out) = w.run(&sys(&w, &db), Mode::Check);
            assert_eq!(o.kind, Kind::Fix, "{name}: {o:?}\n{out}");
            assert!(
                o.text.contains("前に落ちた runner の印"),
                "{name}: {}",
                o.text
            );
            assert!(file.exists(), "{name}");
            // apply は片付けてから進む
            let (o, out) = w.run(&sys(&w, &db), APPLY);
            assert_eq!(o.kind, Kind::Ok, "{name}: {o:?}\n{out}");
            assert!(
                out.contains("前に落ちた runner の印を片付けました"),
                "{name}: {out}"
            );
            assert!(!w.access().join("maintenance").exists(), "{name}");
            let written = usize::from(settings == SETTINGS_3);
            assert_eq!(db.lock().unwrap().writes.len(), written, "{name}");
        }
    }
    // 空の maintenance (手放す途中で落ちた残り) も、apply が片付ける
    let w = World::new("orca-delay-stale-empty");
    std::fs::create_dir_all(w.access().join("maintenance")).unwrap();
    let db = fake(SETTINGS_3);
    let (o, out) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    assert_eq!(db.lock().unwrap().writes.len(), 1);
    assert!(!w.access().join("maintenance").exists());

    // 生きている runner の印 (pid も作られた時刻も同じ) は片付けず、書かない
    let w = World::new("orca-delay-live-runner");
    let file = w.maintenance_owner(OTHER_TOKEN, &runner_owner(OTHER_TOKEN, 7000, 5));
    let db = fake(SETTINGS_3);
    db.lock().unwrap().alive = vec![(7000, Some(5), "dotfiles-win", 1)];
    let (o, out) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}\n{out}");
    assert!(o.text.contains("runner"), "{}", o.text);
    assert!(file.exists());
    assert!(db.lock().unwrap().writes.is_empty());
    // 作られた時刻を読めない生きた pid も、片付けない
    let w = World::new("orca-delay-unknown-runner");
    let file = w.maintenance_owner(OTHER_TOKEN, &runner_owner(OTHER_TOKEN, 7000, 5));
    let db = fake(SETTINGS_3);
    db.lock().unwrap().alive = vec![(7000, None, "dotfiles-win", 1)];
    let (o, _) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(file.exists());
}

#[test]
fn missing_orca_cli_is_not_asked() {
    let w = World::new("orca-delay-no-cli");
    std::fs::remove_file(w.orca_exe()).unwrap();
    let db = fake(SETTINGS_3);
    let (o, out) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    assert!(out.contains("orca status では確かめない"), "{out}");
    assert_eq!(db.lock().unwrap().cli_calls, 0);
    assert_eq!(db.lock().unwrap().writes.len(), 1);
}

#[test]
fn profile_not_made_yet_asks_to_start_orca_once() {
    let w = World::new("orca-delay-no-index");
    std::fs::remove_file(w.user_data().join("orca-profile-index.json")).unwrap();
    let db = fake(SETTINGS_3);
    for mode in [Mode::Check, APPLY] {
        let (o, _) = w.run(&sys(&w, &db), mode);
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert_eq!(o.notes, vec![FIRST_RUN_NOTE.to_string()]);
    }
    let w = World::new("orca-delay-no-db");
    std::fs::remove_file(w.db()).unwrap();
    let (o, _) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert_eq!(o.notes, vec![FIRST_RUN_NOTE.to_string()]);
    // 一覧か db が無ければ PowerShell も打たない
    assert_eq!(db.lock().unwrap().reads, 0);

    let tweaks: Vec<(&str, Tweak)> = vec![
        (
            "no settings",
            Box::new(|d: &mut FakeDb| {
                d.settings = None;
                d.domains = vec!["ui".into()];
            }),
        ),
        (
            "no ui",
            Box::new(|d: &mut FakeDb| d.domains = vec!["settings".into()]),
        ),
        (
            "telemetry only",
            Box::new(|d: &mut FakeDb| {
                d.settings = Some(r#"{"telemetry":{"optedIn":false}}"#.into())
            }),
        ),
        ("old schema", Box::new(|d: &mut FakeDb| d.user_version = 2)),
    ];
    for (name, tweak) in tweaks {
        let w = World::new("orca-delay-not-yet");
        let db = fake(SETTINGS_3);
        tweak(&mut db.lock().unwrap());
        let (o, _) = w.run(&sys(&w, &db), APPLY);
        assert_eq!(o.kind, Kind::Manual, "{name}: {o:?}");
        assert_eq!(o.notes, vec![FIRST_RUN_NOTE.to_string()], "{name}");
        assert!(db.lock().unwrap().writes.is_empty(), "{name}");
        assert!(!w.access().join("maintenance").exists(), "{name}");
    }
}

#[test]
fn unexpected_shapes_are_left_for_the_settings_screen() {
    let hand = hand_note();
    let tweaks: Vec<(&str, Tweak)> = vec![
        (
            "newer schema",
            Box::new(|d: &mut FakeDb| d.user_version = 4),
        ),
        ("not wal", Box::new(|d: &mut FakeDb| d.header_version = 1)),
        (
            "columns",
            Box::new(|d: &mut FakeDb| {
                d.columns
                    .push(("profile_state_documents", "compressed", "INTEGER", 0, 0))
            }),
        ),
        (
            "column type",
            Box::new(|d: &mut FakeDb| d.columns[3].2 = "BLOB"),
        ),
        (
            "profile id",
            Box::new(|d: &mut FakeDb| d.profile_id = "someone-else".into()),
        ),
        (
            "parts",
            Box::new(|d: &mut FakeDb| d.parts_settings = Some(1)),
        ),
        (
            "not a number",
            Box::new(|d: &mut FakeDb| {
                d.settings = Some(r#"{"theme":"dark","updateDelayDays":"7"}"#.into())
            }),
        ),
        (
            "duplicate",
            Box::new(|d: &mut FakeDb| {
                d.settings =
                    Some(r#"{"theme":"dark","updateDelayDays":3,"updateDelayDays":3}"#.into())
            }),
        ),
        (
            "not an object",
            Box::new(|d: &mut FakeDb| d.settings = Some("[1,2]".into())),
        ),
        (
            "broken json",
            Box::new(|d: &mut FakeDb| d.settings = Some(r#"{"theme":"#.into())),
        ),
    ];
    for (name, tweak) in tweaks {
        for mode in [Mode::Check, APPLY] {
            let w = World::new("orca-delay-unexpected");
            let db = fake(SETTINGS_3);
            tweak(&mut db.lock().unwrap());
            let (o, out) = w.run(&sys(&w, &db), mode);
            assert_eq!(o.kind, Kind::Manual, "{name} {mode:?}: {o:?}\n{out}");
            assert_eq!(o.notes, vec![hand.clone()], "{name}");
            assert!(db.lock().unwrap().writes.is_empty(), "{name}");
            assert!(!w.access().join("maintenance").exists(), "{name}");
            assert!(w.backups().is_empty(), "{name}");
        }
    }
}

#[test]
fn hash_mismatch_and_missing_authority_are_left_alone() {
    // 読んだ payload の sha256 が content_hash と合わない (Orca も壊れた文書とみなす)
    let w = World::new("orca-delay-hash");
    let db = fake(SETTINGS_3);
    let s = sys(&w, &db);
    let bad = FakeSys::new({
        let inner = Arc::new(s);
        move |c| {
            let mut r = inner.run(c, &mut |_| {});
            for l in r.output.iter_mut() {
                if l.starts_with("settings ") {
                    *l = l.replace(
                        &crate::fsutil::sha256_bytes(SETTINGS_3.as_bytes()),
                        &"0".repeat(64),
                    );
                }
            }
            r
        }
    })
    .with_program("pwsh", "C:/pwsh/pwsh.exe");
    let (o, _) = w.run(&bad, APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(o.text.contains("hash"), "{}", o.text);
    assert!(db.lock().unwrap().writes.is_empty());

    // db を正にした印 (Orca が書き込みで開くたびに置く) が無い
    let w = World::new("orca-delay-authority");
    std::fs::remove_file(
        w.user_data()
            .join("profiles")
            .join(PROFILE)
            .join("profile-state.db.authority"),
    )
    .unwrap();
    let db = fake(SETTINGS_3);
    let (o, _) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert_eq!(o.notes, vec![hand_note()]);
    assert!(db.lock().unwrap().writes.is_empty());

    // 一覧が読めない (Orca と同じく .bak も見る)
    let w = World::new("orca-delay-index");
    w.t.write("home/AppData/Roaming/orca/orca-profile-index.json", "{");
    let db = fake(SETTINGS_3);
    let (o, _) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert_eq!(o.notes, vec![hand_note()]);
    w.t.write(
        "home/AppData/Roaming/orca/orca-profile-index.json.bak",
        &format!(r#"{{"activeProfileId":"{PROFILE}","profiles":[{{"id":"{PROFILE}"}}]}}"#),
    );
    let (o, _) = w.run(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(db.lock().unwrap().writes.len(), 1);
}

#[test]
fn write_failures_release_the_lock_and_report() {
    for (answer, shown) in [
        (WriteAnswer::Conflict("revision"), "revision"),
        (WriteAnswer::Fail, "database is locked"),
    ] {
        let w = World::new("orca-delay-write-fail");
        let db = fake(SETTINGS_3);
        db.lock().unwrap().write = answer;
        let (o, out) = w.run(&sys(&w, &db), APPLY);
        assert_eq!(o.kind, Kind::Failed, "{o:?}\n{out}");
        assert!(o.text.contains(shown), "{}", o.text);
        assert_eq!(db.lock().unwrap().writes.len(), 1);
        assert!(!w.access().join("maintenance").exists());
        assert!(!w.payload_file().exists());
    }
    // 読む本文が落ちた・PowerShell が無い
    let w = World::new("orca-delay-read-fail");
    let db = fake(SETTINGS_3);
    db.lock().unwrap().read_fails = true;
    let (o, _) = w.run(&sys(&w, &db), Mode::Check);
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(
        o.text.contains("unable to open database file"),
        "{}",
        o.text
    );
    let no_pwsh = FakeSys::new(|_| unreachable!("PowerShell は無い"));
    let (o, _) = w.run(&no_pwsh, Mode::Check);
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(o.text.contains("PowerShell"), "{}", o.text);
}

#[test]
fn notes_carry_a_tier_and_name_the_step() {
    for n in [
        QUIT_NOTE.to_string(),
        FIRST_RUN_NOTE.to_string(),
        hand_note(),
    ] {
        assert_eq!(crate::report::note_tier(&n), Some(2), "{n}");
        assert!(!n.starts_with('※'));
    }
    assert!(QUIT_NOTE.contains(&format!("dotfiles apply --steps {ID}")));
    assert!(FIRST_RUN_NOTE.contains(&format!("dotfiles apply --steps {ID}")));
    assert!(hand_note().contains("7 days"));
}
