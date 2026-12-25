//! ## 確かめること
//!
//! - 名札: id (`orca-agent-models`)・order 98 (Orca を入れる手順 `orca` (97) の後)・道具の switch `windowsOrca`
//! - `nix/pkgs/agent-selector/src/choice.rs` の 5 定数 (`CLAUDE_DEFAULT_MODEL`・`CLAUDE_DEFAULT_EFFORT`・`AGY_DEFAULT_MODEL`・
//!   `CODEX_DEFAULT_MODEL`・`CODEX_DEFAULT_EFFORT`) と機械的に一致する
//! - `split_antigravity_level_model` が Orca の `parseAntigravityLevelModelId` と同じ規則で family と effort を分解する
//! - 揃っていれば (他エージェントや `fastMode` 等のオプションが併存しても) どの mode でも書かない
//! - 未設定 (`{}`・キー無し) は `Missing`、一部または全部が異なる場合は `Fix`。check・dry-run は書かず、排他もバックアップも作らない
//! - apply は `agentLaunchChoices` の `claude`・`antigravity`・`codex` の `model` と `options.effort` だけを同期し、他エージェント・
//!   対象エージェントの `fastMode` / `serviceTier`・`defaultTuiAgent`・権限設定・`agentDefaultArgs`・`nativeChatSessionOptions`・
//!   他キーのバイト列をそのまま保持する。`maintenance` の `dotfilesStep` には `"orca-agent-models"` を書く
//! - Orca が動いているときは書かず `Manual` + `QUIT_NOTE`。`orca-update-delay` が残した stale maintenance も apply が片付ける
//! - 想定外の形 (`agentLaunchChoices` が配列・重複、`claude` や `options` が非 object、`effort` が非文字列) は `Manual` + `hand_note()` で書かない
//! - Windows の本物の `pwsh` + `winsqlite3.dll` で一時 DB に対して check → apply → check の往復が通る

use super::*;
use crate::context::join_segments;
use crate::host::Groups;
use crate::manifest::Roots;
use crate::process::{CommandSpec, Exit, RealSys, RunResult, Sys};
use crate::report::Kind;
use crate::steps::orca_profile_state::db;
use crate::testutil::{FakeSys, TempDir, TrackedMutex};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const APPLY: Mode = Mode::Apply { force: false };
const DRY: Mode = Mode::DryRun { force: false };
const ON: &str = "[tools]\nwindowsOrca = true\n";
const PROFILE: &str = "local-default";
const HOST: &str = "pc-01";
const TOKEN: &str = "0123abcd-4567-89ef-0123-456789abcdef";
const OTHER_TOKEN: &str = "fedcba98-7654-3210-fedc-ba9876543210";
const RUNNER_START: i64 = 1_765_500_000_500;

struct World {
    t: TempDir,
}

impl World {
    fn new(tag: &str) -> World {
        let w = World {
            t: TempDir::new(tag),
        };
        w.t.write(
            "home/AppData/Roaming/orca/orca-profile-index.json",
            &format!(
                r#"{{"version":1,"activeProfileId":"{PROFILE}","profiles":[{{"id":"{PROFILE}","name":"Local"}}]}}"#
            ),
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

    fn maintenance_owner(&self, token: &str, json: &str) -> PathBuf {
        self.t.write(
            &format!("home/AppData/Roaming/orca/.profile-state-access/maintenance/{token}.owner"),
            json,
        )
    }

    fn participant(&self, token: &str, pid: u32, host: &str, platform: &str) {
        self.t.write(
            &format!(
                "home/AppData/Roaming/orca/.profile-state-access/participants/{token}/{token}.owner"
            ),
            &format!(
                r#"{{"token":"{token}","pid":{pid},"host":"{host}","platform":"{platform}","pidNamespace":null}}"#
            ),
        );
    }

    fn backups(&self) -> Vec<PathBuf> {
        let root = self.state().join(ID).join("backup");
        let mut v: Vec<PathBuf> = std::fs::read_dir(root)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    fn payload_file(&self) -> PathBuf {
        self.state().join(ID).join("next-settings.json")
    }

    fn run_with(&self, sys: &dyn Sys, mode: Mode) -> (Outcome, String) {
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
            let mut rows = OrcaAgentModels.run(&mut ctx, mode);
            assert_eq!(rows.len(), 1, "{rows:?}");
            rows.remove(0)
        };
        (o, String::from_utf8(out).unwrap())
    }
}

#[derive(Clone, Debug)]
struct WriteSeen {
    payload: String,
    maintenance: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
struct FakeDb {
    revision: i64,
    settings: String,
    alive: Vec<(u32, Option<i64>, &'static str)>,
    cli_running: bool,
    writes: Vec<WriteSeen>,
}

impl FakeDb {
    fn new(settings: &str) -> Arc<TrackedMutex<FakeDb>> {
        Arc::new(TrackedMutex::new(FakeDb {
            revision: 10,
            settings: settings.to_string(),
            alive: Vec::new(),
            cli_running: false,
            writes: Vec::new(),
        }))
    }

    fn read(&self, c: &CommandSpec) -> RunResult {
        let mut out = vec![format!("host {HOST}"), format!("token {TOKEN}")];
        let pids = c.env_value("DOTFILES_ORCA_PIDS").unwrap_or_default();
        let asked = |pid: u32| pids.split(',').any(|p| p == pid.to_string());
        let me = std::process::id();
        if asked(me) {
            out.push(format!("alive {me} {RUNNER_START} dotfiles-win"));
        }
        for (pid, start, name) in &self.alive {
            if asked(*pid) {
                let start = start.map_or("-".to_string(), |s| s.to_string());
                out.push(format!("alive {pid} {start} {name}"));
            }
        }
        out.extend([
            "header 100 2 2".into(),
            "open immutable".into(),
            "user_version 3".into(),
            "table profile_state_documents".into(),
            "table profile_state_meta".into(),
            "column profile_state_meta key TEXT 1 1".into(),
            "column profile_state_meta value TEXT 1 0".into(),
            "column profile_state_documents domain TEXT 1 1".into(),
            "column profile_state_documents payload TEXT 1 0".into(),
            "column profile_state_documents domain_version INTEGER 1 0".into(),
            "column profile_state_documents revision INTEGER 1 0".into(),
            "column profile_state_documents updated_at INTEGER 1 0".into(),
            "column profile_state_documents content_hash TEXT 1 0".into(),
            format!("meta profile_id text {PROFILE}"),
            format!("meta revision text {}", self.revision),
            "domain settings".into(),
            "domain ui".into(),
            format!(
                "settings integer 1 integer {} integer 1765500000000 text {} text",
                self.revision - 1,
                crate::fsutil::sha256_bytes(self.settings.as_bytes())
            ),
            format!(
                "payload {}",
                self.settings
                    .bytes()
                    .map(|b| format!("{b:02X}"))
                    .collect::<String>()
            ),
            "parts_settings 0".into(),
        ]);
        RunResult {
            exit: Exit::Code(0),
            output: out,
        }
    }

    fn write(&mut self, c: &CommandSpec, access: &Path) -> RunResult {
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
        let payload =
            std::fs::read_to_string(c.env_value("DOTFILES_ORCA_PAYLOAD").unwrap_or_default())
                .unwrap_or_default();
        self.writes.push(WriteSeen {
            payload: payload.clone(),
            maintenance: held,
        });
        self.revision += 1;
        self.settings = payload;
        RunResult {
            exit: Exit::Code(0),
            output: vec![format!("written {} 1765500009999", self.revision)],
        }
    }

    fn cli(&self) -> RunResult {
        let body = if self.cli_running {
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

fn sys(w: &World, db: &Arc<TrackedMutex<FakeDb>>) -> FakeSys {
    let db = Arc::clone(db);
    let access = w.access();
    let orca_exe = w.orca_exe();
    FakeSys::new(move |c| {
        let mut d = db.lock();
        if c.program == orca_exe {
            d.cli()
        } else if c.env_value("DOTFILES_ORCA_PAYLOAD").is_some() {
            d.write(c, &access)
        } else {
            d.read(c)
        }
    })
    .with_program("pwsh", "C:/pwsh/pwsh.exe")
}

/// `nix/pkgs/agent-selector/src/choice.rs` から `pub const <NAME>: &str = "…";` の字面を抜く
fn read_choice_str_const(src: &str, name: &str) -> String {
    let head = format!("\npub const {name}: &str = ");
    let start = src
        .find(&head)
        .unwrap_or_else(|| panic!("choice.rs に {name} が無い"))
        + head.len();
    let rest = &src[start..];
    let end = rest
        .find(';')
        .unwrap_or_else(|| panic!("{name} の末尾 ; が無い"));
    serde_json::from_str::<String>(rest[..end].trim())
        .unwrap_or_else(|e| panic!("{name} の文字列を読めない ({e})"))
}

#[test]
fn info_runs_after_the_orca_install() {
    let i = OrcaAgentModels.info();
    assert_eq!(i.id, "orca-agent-models");
    assert_eq!(i.order, 98);
    assert_eq!(i.gate, Gate::Tool("windowsOrca"));
    assert!(i.ported);
    let install = crate::steps::ps1::SPECS
        .iter()
        .find(|s| s.id == "orca")
        .unwrap();
    assert!(install.order < i.order);
    assert_eq!(install.gate, i.gate);
}

/// `orca-agent-models` の定数が `nix/pkgs/agent-selector/src/choice.rs` の既定と完全一致することを機械的に保証する
#[test]
fn defaults_match_agent_selector() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let choice = std::fs::read_to_string(join_segments(
        &repo,
        "nix/pkgs/agent-selector/src/choice.rs",
    ))
    .expect("choice.rs が読めない")
    .replace("\r\n", "\n");
    assert_eq!(
        CLAUDE_DEFAULT_MODEL,
        read_choice_str_const(&choice, "CLAUDE_DEFAULT_MODEL")
    );
    assert_eq!(
        CLAUDE_DEFAULT_EFFORT,
        read_choice_str_const(&choice, "CLAUDE_DEFAULT_EFFORT")
    );
    assert_eq!(
        AGY_DEFAULT_MODEL,
        read_choice_str_const(&choice, "AGY_DEFAULT_MODEL")
    );
    assert_eq!(
        CODEX_DEFAULT_MODEL,
        read_choice_str_const(&choice, "CODEX_DEFAULT_MODEL")
    );
    assert_eq!(
        CODEX_DEFAULT_EFFORT,
        read_choice_str_const(&choice, "CODEX_DEFAULT_EFFORT")
    );
}

#[test]
fn split_antigravity_level_model_matches_orca_rules() {
    assert_eq!(
        split_antigravity_level_model("gemini-4-neon-high"),
        ("gemini-4-neon", Some("high"))
    );
    assert_eq!(
        split_antigravity_level_model("gemini-4-neon-xhigh"),
        ("gemini-4-neon", Some("xhigh"))
    );
    assert_eq!(
        split_antigravity_level_model("gemini-4-carbon:medium"),
        ("gemini-4-carbon", Some("medium"))
    );
    assert_eq!(
        split_antigravity_level_model("claude-opus-5-5-low"),
        ("claude-opus-5-5", Some("low"))
    );
    assert_eq!(
        split_antigravity_level_model("gemini-pro-orchestrator-neon"),
        ("gemini-pro-orchestrator-neon", None)
    );
    assert_eq!(split_antigravity_level_model("-high"), ("-high", None));
    assert_eq!(split_antigravity_level_model("high"), ("high", None));
}

#[test]
fn already_aligned_writes_nothing_in_any_mode() {
    let settings = r#"{"telemetry":{"optedIn":false},"defaultTuiAgent":"antigravity","agentLaunchChoices":{"claude":{"model":"claude-opus-5-6","options":{"effort":"high","fastMode":true}},"antigravity":{"model":"gemini-4-neon","options":{"effort":"high"}},"codex":{"model":"gpt-6.3-astra","options":{"effort":"high"}},"cursor":{"model":"composer"}}}"#;
    for mode in [Mode::Check, DRY, APPLY] {
        let w = World::new("orca-models-ok");
        let db = FakeDb::new(settings);
        let (o, _) = w.run_with(&sys(&w, &db), mode);
        assert_eq!(o.kind, Kind::Ok, "{mode:?}: {o:?}");
        assert!(o.notes.is_empty());
        assert!(db.lock().writes.is_empty());
        assert!(!w.access().join("maintenance").exists());
        assert!(w.backups().is_empty());
    }
}

#[test]
fn check_and_dry_run_only_report() {
    let empty_choices = r#"{"telemetry":{"optedIn":false},"agentLaunchChoices":{}}"#;
    let partial_diff = r#"{"telemetry":{"optedIn":false},"agentLaunchChoices":{"claude":{"model":"claude-sonnet-5-5","options":{"effort":"medium"}},"antigravity":{"model":"gemini-4-neon","options":{"effort":"high"}}}}"#;

    for (settings, want_kind) in [(empty_choices, Kind::Missing), (partial_diff, Kind::Fix)] {
        for mode in [Mode::Check, DRY] {
            let w = World::new("orca-models-check");
            let db = FakeDb::new(settings);
            let (o, _) = w.run_with(&sys(&w, &db), mode);
            assert_eq!(o.kind, want_kind, "{mode:?}: {o:?}");
            assert_eq!(o.text.starts_with("[dry-run]"), mode == DRY, "{}", o.text);
            assert!(o.notes.is_empty(), "{o:?}");
            assert!(db.lock().writes.is_empty());
            assert!(!w.access().exists());
            assert!(w.backups().is_empty());
            assert!(!w.payload_file().exists());
        }
    }
}

#[test]
fn apply_merges_only_model_and_effort_preserving_other_settings() {
    let before = concat!(
        r#"{"telemetry":{"optedIn":false},"defaultTuiAgent":"antigravity","agentPermissionDefault":"full-access","#,
        r#""agentPermissionOverrides":{"codex":"auto"},"nativeChatPermissionMode":"full-access","#,
        r#""agentDefaultArgs":{"claude":"--verbose","antigravity":"","codex":""},"#,
        r#""nativeChatSessionOptions":{"claude":{"model":"claude-sonnet-5-5","valuesByModel":{"claude-opus-5-6":{"fastMode":true}}}},"#,
        r#""agentLaunchChoices":{"claude":{"model":"claude-sonnet-5-5","options":{"effort":"medium","fastMode":true},"extra":"keep"},"#,
        r#""codex":{"options":{"serviceTier":"fast"}},"cursor":{"model":"composer","options":{"effort":"low"}}},"#,
        r#""name":"一覧","updateDelayDays":7,"nested":{"agentLaunchChoices":{"claude":{"model":"old"}}}}"#
    );
    let w = World::new("orca-models-merge");
    let db = FakeDb::new(before);
    let (o, out) = w.run_with(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    let d = db.lock();
    assert_eq!(d.writes.len(), 1);
    let written = &d.writes[0];
    // maintenance の dotfilesStep は orca-agent-models
    assert_eq!(written.maintenance.len(), 1);
    assert!(
        written.maintenance[0]
            .1
            .contains(r#""dotfilesStep":"orca-agent-models""#),
        "{:?}",
        written.maintenance
    );

    let after_json: Value = serde_json::from_str(&written.payload).unwrap();
    let before_json: Value = serde_json::from_str(before).unwrap();
    // agentLaunchChoices 以外の全トップレベルキーは完全一致
    for (k, v) in before_json.as_object().unwrap() {
        if k == "agentLaunchChoices" {
            continue;
        }
        assert_eq!(after_json.get(k), Some(v), "key {k} が変わった");
    }
    // 非対象キー部分の生バイトも変わっていない (末尾の日本語・updateDelayDays・nested を確認)
    assert!(
        written.payload.ends_with(
            r#","name":"一覧","updateDelayDays":7,"nested":{"agentLaunchChoices":{"claude":{"model":"old"}}}}"#
        ),
        "{}",
        written.payload
    );
    // agentLaunchChoices の中身: 3 エージェントの model・effort だけ更新、他オプション・他エージェントは保持
    assert_eq!(
        after_json["agentLaunchChoices"],
        json!({
            "claude": {
                "model": "claude-opus-5-6",
                "options": { "effort": "high", "fastMode": true },
                "extra": "keep"
            },
            "antigravity": {
                "model": "gemini-4-neon",
                "options": { "effort": "high" }
            },
            "codex": {
                "model": "gpt-6.3-astra",
                "options": { "effort": "high", "serviceTier": "fast" }
            },
            "cursor": {
                "model": "composer",
                "options": { "effort": "low" }
            }
        })
    );
    assert!(!w.access().join("maintenance").exists());
    assert!(!w.payload_file().exists());
    assert_eq!(w.backups().len(), 1);
    drop(d);

    // 2 回目は揃っていて書かない
    let (o, _) = w.run_with(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(db.lock().writes.len(), 1);
}

#[test]
fn apply_appends_agent_launch_choices_when_key_missing() {
    let before = r#"{"telemetry":{"optedIn":false},"theme":"dark"}"#;
    let w = World::new("orca-models-append");
    let db = FakeDb::new(before);
    let (o, out) = w.run_with(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    let d = db.lock();
    assert_eq!(d.writes.len(), 1);
    let payload = &d.writes[0].payload;
    assert!(
        payload
            .starts_with(r#"{"telemetry":{"optedIn":false},"theme":"dark","agentLaunchChoices":"#),
        "{payload}"
    );
    let parsed: Value = serde_json::from_str(payload).unwrap();
    assert_eq!(
        parsed["agentLaunchChoices"],
        json!({
            "claude": { "model": "claude-opus-5-6", "options": { "effort": "high" } },
            "antigravity": { "model": "gemini-4-neon", "options": { "effort": "high" } },
            "codex": { "model": "gpt-6.3-astra", "options": { "effort": "high" } }
        })
    );
}

#[test]
fn running_orca_is_never_written() {
    let before = r#"{"telemetry":{"optedIn":false},"agentLaunchChoices":{}}"#;
    // participants の生きた Orca
    let w = World::new("orca-models-running-part");
    w.participant(OTHER_TOKEN, 4321, HOST, "win32");
    let db = FakeDb::new(before);
    db.lock().alive = vec![(4321, Some(1), "Orca")];
    let (o, _) = w.run_with(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert_eq!(o.notes, vec![QUIT_NOTE.to_string()]);
    assert!(db.lock().writes.is_empty());

    // orca status が稼働中と返答
    let w = World::new("orca-models-running-cli");
    let db = FakeDb::new(before);
    db.lock().cli_running = true;
    let (o, _) = w.run_with(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert_eq!(o.notes, vec![QUIT_NOTE.to_string()]);
    assert!(db.lock().writes.is_empty());
}

#[test]
fn stale_lock_from_other_orca_step_is_cleaned_by_apply() {
    let before = r#"{"telemetry":{"optedIn":false},"agentLaunchChoices":{}}"#;
    let w = World::new("orca-models-stale-cross");
    // orca-update-delay が残した死んだ pid の印を、orca-agent-models の apply が片付けられる
    let stale_json = format!(
        r#"{{"token":"{OTHER_TOKEN}","pid":7000,"host":"{HOST}","platform":"win32","pidNamespace":null,"dotfilesStep":"orca-update-delay","dotfilesStartMs":5}}"#
    );
    w.maintenance_owner(OTHER_TOKEN, &stale_json);
    let db = FakeDb::new(before);
    let (o, out) = w.run_with(&sys(&w, &db), APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    assert!(
        out.contains("前に落ちた runner の印を片付けました"),
        "{out}"
    );
    assert_eq!(db.lock().writes.len(), 1);
    assert!(!w.access().join("maintenance").exists());
}

#[test]
fn unexpected_shapes_are_left_for_the_settings_screen() {
    let hand = hand_note();
    let cases = [
        (
            "choices not object",
            r#"{"theme":"dark","agentLaunchChoices":[]}"#,
        ),
        (
            "duplicate choices key",
            r#"{"theme":"dark","agentLaunchChoices":{},"agentLaunchChoices":{}}"#,
        ),
        (
            "agent entry not object",
            r#"{"theme":"dark","agentLaunchChoices":{"claude":"opus"}}"#,
        ),
        (
            "model not string",
            r#"{"theme":"dark","agentLaunchChoices":{"claude":{"model":123}}}"#,
        ),
        (
            "options not object",
            r#"{"theme":"dark","agentLaunchChoices":{"codex":{"model":"gpt-6.3-astra","options":[]}}}"#,
        ),
        (
            "effort not string",
            r#"{"theme":"dark","agentLaunchChoices":{"antigravity":{"model":"gemini-4-neon","options":{"effort":1}}}}"#,
        ),
    ];
    for (name, settings) in cases {
        for mode in [Mode::Check, APPLY] {
            let w = World::new("orca-models-unexpected");
            let db = FakeDb::new(settings);
            let (o, out) = w.run_with(&sys(&w, &db), mode);
            assert_eq!(o.kind, Kind::Manual, "{name} {mode:?}: {o:?}\n{out}");
            assert_eq!(o.notes, vec![hand.clone()], "{name}");
            assert!(db.lock().writes.is_empty(), "{name}");
            assert!(w.backups().is_empty(), "{name}");
        }
    }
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
    assert!(hand_note().contains("claude-opus-5-6"));
    assert!(hand_note().contains("gemini-4-neon"));
    assert!(hand_note().contains("gpt-6.3-astra"));
}

/// 本物の `pwsh` と `winsqlite3.dll` (Windows) で一時ディレクトリ上の Orca DB に対して check → apply → check を通す
#[test]
fn real_pwsh_round_trip_with_winsqlite3() {
    let Some(pwsh) = db::real_pwsh() else {
        return;
    };
    let w = World::new("orca-models-real-sqlite");
    // 偽の空 orca.exe を消す (本物の RealSys で空ファイルを実行しないため)
    std::fs::remove_file(w.orca_exe()).unwrap();
    let before = concat!(
        r#"{"telemetry":{"optedIn":false},"defaultTuiAgent":"antigravity","agentPermissionDefault":"full-access","#,
        r#""agentLaunchChoices":{"claude":{"model":"claude-sonnet-5-5","options":{"effort":"medium","fastMode":true}},"cursor":{"model":"composer"}},"#,
        r#""updateDelayDays":7}"#
    );
    db::create_orca_db(&pwsh, &w.db(), before, 12);

    // 1. Check: 差分あり (Fix)、DB は書かれない
    let (o, out) = w.run_with(&RealSys, Mode::Check);
    assert_eq!(o.kind, Kind::Fix, "{o:?}\n{out}");
    assert!(w.backups().is_empty());
    let snap = db::read(&RealSys, &pwsh, &w.db(), &[]).unwrap().db.unwrap();
    assert_eq!(
        String::from_utf8(snap.settings.unwrap().payload).unwrap(),
        before
    );

    // 2. Apply: DB に書き込まれ、revision が 13 になり、バックアップが作られる
    let (o, out) = w.run_with(&RealSys, APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    assert_eq!(w.backups().len(), 1);
    assert!(!w.access().join("maintenance").exists());
    assert!(!w.payload_file().exists());

    let snap = db::read(&RealSys, &pwsh, &w.db(), &[]).unwrap().db.unwrap();
    assert_eq!(
        snap.meta
            .iter()
            .find(|(k, _, _)| k == "revision")
            .map(|(_, _, v)| v.as_str()),
        Some("13")
    );
    let row = snap.settings.unwrap();
    assert_eq!(
        crate::fsutil::sha256_bytes(&row.payload),
        row.cells[3].1,
        "content_hash が payload の sha256 と一致する"
    );
    let after: Value = serde_json::from_slice(&row.payload).unwrap();
    assert_eq!(after["defaultTuiAgent"], "antigravity");
    assert_eq!(after["agentPermissionDefault"], "full-access");
    assert_eq!(after["updateDelayDays"], 7);
    assert_eq!(
        after["agentLaunchChoices"],
        json!({
            "claude": { "model": "claude-opus-5-6", "options": { "effort": "high", "fastMode": true } },
            "antigravity": { "model": "gemini-4-neon", "options": { "effort": "high" } },
            "codex": { "model": "gpt-6.3-astra", "options": { "effort": "high" } },
            "cursor": { "model": "composer" }
        })
    );

    // 3. 2 回目の Check / Apply は Ok で書き込まない (revision は 13 のまま)
    let (o, out) = w.run_with(&RealSys, Mode::Check);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    let (o, out) = w.run_with(&RealSys, APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    assert_eq!(w.backups().len(), 1);
    let snap2 = db::read(&RealSys, &pwsh, &w.db(), &[]).unwrap().db.unwrap();
    assert_eq!(
        snap2
            .meta
            .iter()
            .find(|(k, _, _)| k == "revision")
            .map(|(_, _, v)| v.as_str()),
        Some("13")
    );
}
