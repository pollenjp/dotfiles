//! ## 確かめること
//!
//! - task の引数は conhost に渡す C ランタイムの形 (exe を引用符で囲む。空白のあるパスも)。task の説明に自分の印がある
//! - [herdr] coreAtLogon = true: task が無ければ missing、形が違えば fix で、apply だけが置く。揃っていれば何もしない (2 回目の apply も)
//! - 書いていない・false: 前にこの手順が置いた task だけを apply が消す。task が無ければ何もしない
//! - 印の無い同じ名前の task (手で作ったもの) は、on でも off でも、--force でも、置き直しも消しもしない
//! - check と dry-run は、読む (status) ほかに何も流さない。どの流し方でも task を起こさない・止めない (本文にその命令が無い)
//! - herdr-core.exe が公式の置き場所に無ければ、何も流さずに知らせる (hc.exe は見ない)
//! - 読めない・置けない・消せない・読み直すと形が違うときは、わけを出して failed (off のホストで読めないだけなら info)
//! - 本物の PowerShell 7 と 5.1 (Windows の CI だけ): 無い → register で置きたい形と同じに読める → 印を変えると自分のものでない → remove で無くなる

use super::*;
use crate::host::{Groups, HostValues};
use crate::manifest::Roots;
use crate::process::Exit;
use crate::testutil::{FakeSys, TempDir, TrackedMutex};
use std::sync::Arc;

const APPLY: Mode = Mode::Apply { force: false };
const FORCE: Mode = Mode::Apply { force: true };
const DRY: Mode = Mode::DryRun { force: false };

/// 偽の Task Scheduler
#[derive(Default)]
struct Fake {
    /// task の欄 (`ours` も)。無ければ None
    task: Option<BTreeMap<String, String>>,
    /// この動きは、この文で落ちる
    fails: Option<(&'static str, &'static str)>,
    /// register しても、この欄はこの値になる
    drifts: Option<(&'static str, &'static str)>,
    /// remove しても残る
    sticks: bool,
    actions: Vec<String>,
}

struct World {
    t: TempDir,
    fake: Arc<TrackedMutex<Fake>>,
    core_at_logon: bool,
    shell: bool,
}

impl World {
    /// herdr-core.exe を公式の置き場所に置いた PC
    fn new(core_at_logon: bool) -> World {
        let t = TempDir::new("hc-core-at-logon");
        let w = World {
            t,
            fake: Arc::new(TrackedMutex::new(Fake::default())),
            core_at_logon,
            shell: true,
        };
        std::fs::create_dir_all(w.core().parent().unwrap()).unwrap();
        std::fs::write(w.core(), "x").unwrap();
        w
    }

    fn roots(&self) -> Roots {
        Roots::from_home(&self.t.path().join("home"))
    }

    fn core(&self) -> PathBuf {
        join_segments(&self.roots().local_app_data, CORE_EXE)
    }

    /// 置きたい形の、自分の task の欄
    fn wanted(&self) -> BTreeMap<String, String> {
        let execute = PathBuf::from("C:\\Windows")
            .join("System32")
            .join("conhost.exe");
        let arguments = task_arguments(&self.core()).unwrap();
        want_task(&execute, &arguments, &self.roots().user_profile)
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .chain([("ours".to_string(), "True".to_string())])
            .collect()
    }

    /// 自分の task がある。`field` をこの値に替えておく
    fn with_task(self, field: &str, value: &str) -> World {
        let mut task = self.wanted();
        task.insert(field.to_string(), value.to_string());
        self.fake.lock().task = Some(task);
        self
    }

    fn sys(&self) -> FakeSys {
        let fake = self.fake.clone();
        let sys = FakeSys::new(move |c| {
            assert!(c.removes_env("PSModulePath"), "PSModulePath を外す");
            assert!(c.stdout_only, "PowerShell は stdout だけを読む");
            assert_eq!(
                crate::steps::ps1::decode_command(c).as_deref(),
                Some(SCRIPT)
            );
            assert_eq!(c.env_value(ENV_PREFIX).as_deref(), Some(TASK_PREFIX));
            assert_eq!(c.env_value(ENV_MARK).as_deref(), Some(MARK));
            let action = c.env_value(ENV_ACTION).unwrap();
            let mut f = fake.lock();
            f.actions.push(action.clone());
            if let Some((_, why)) = f.fails.filter(|(a, _)| *a == action) {
                return RunResult {
                    exit: Exit::Code(1),
                    output: vec![format!("error={why}")],
                };
            }
            match action.as_str() {
                "status" => {}
                "register" => {
                    let env = |k: &str| c.env_value(k).unwrap();
                    let mut task: BTreeMap<String, String> = want_task(
                        Path::new(&env(ENV_EXECUTE)),
                        &env(ENV_ARGUMENTS),
                        Path::new(&env(ENV_DIRECTORY)),
                    )
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect();
                    let ours = env(ENV_DESCRIPTION).contains(MARK);
                    task.insert("ours".into(), if ours { "True" } else { "False" }.into());
                    if let Some((k, v)) = f.drifts {
                        task.insert(k.into(), v.into());
                    }
                    f.task = Some(task);
                }
                "remove" if f.sticks => {}
                "remove" => f.task = None,
                other => panic!("知らない動き: {other}"),
            }
            let mut output = vec![format!("task.name={TASK_PREFIX}S-1-5-21-1")];
            match &f.task {
                None => output.push("task=absent".into()),
                Some(task) => {
                    output.push("task=present".into());
                    output.extend(task.iter().map(|(k, v)| format!("task.{k}={v}\r")));
                }
            }
            RunResult {
                exit: Exit::Code(0),
                output,
            }
        })
        .with_env("SystemRoot", "C:\\Windows");
        if self.shell {
            sys.with_program("pwsh", "pwsh")
        } else {
            sys
        }
    }

    /// 流して、結果の行と、流した PowerShell の動きを返す
    fn run(&self, mode: Mode) -> (Outcome, Vec<String>) {
        self.fake.lock().actions.clear();
        let sys = self.sys();
        let mut host = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        host.herdr.core_at_logon = self.core_at_logon;
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: self.t.path().join("repo"),
            roots: self.roots(),
            state_dir: self.t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };
        let mut o = HcCoreAtLogon.run(&mut ctx, mode);
        assert_eq!(o.len(), 1, "{o:?}");
        (o.remove(0), self.fake.lock().actions.clone())
    }

    fn task(&self) -> Option<BTreeMap<String, String>> {
        self.fake.lock().task.clone()
    }
}

#[test]
fn task_arguments_quote_the_exe_for_the_c_runtime() {
    assert_eq!(
        task_arguments(Path::new(
            r"C:\Users\Alice Example\AppData\Local\Programs\herdr-core\herdr-core.exe"
        ))
        .unwrap(),
        r#"--headless "C:\Users\Alice Example\AppData\Local\Programs\herdr-core\herdr-core.exe" server start"#
    );
    assert!(DESCRIPTION.contains(MARK));
}

#[test]
fn places_the_task_on_apply_only_and_then_leaves_it() {
    let w = World::new(true);
    for mode in [Mode::Check, DRY] {
        let (o, ran) = w.run(mode);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(
            o.text.ends_with("task が無い → dotfiles apply で置く"),
            "{o:?}"
        );
        assert_eq!(o.text.starts_with("[dry-run] "), mode == DRY, "{o:?}");
        assert_eq!((ran, w.task()), (vec!["status".to_string()], None));
    }
    let (o, ran) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert!(o.text.ends_with("task を置いた"), "{o:?}");
    assert_eq!(o.notes, vec![START_NOTE.to_string()]);
    assert_eq!(ran, vec!["status", "register"]);
    assert_eq!(w.task(), Some(w.wanted()));
    for mode in [Mode::Check, DRY, APPLY, FORCE] {
        let (o, ran) = w.run(mode);
        assert_eq!((o.kind, o.notes), (Kind::Ok, vec![]));
        assert_eq!(ran, vec!["status"], "揃っていれば置き直さない");
    }
}

#[test]
fn replaces_a_task_of_another_shape() {
    for (field, value) in [
        ("actions", "2"),
        ("execute", r"C:\Windows\System32\cmd.exe"),
        ("arguments", "--headless herdr-core.exe server start"),
        ("directory", ""),
        ("trigger", "logon every PT1M"),
        ("trigger", "logon disabled"),
        ("trigger", "Logon"),
        ("logon", "S4U"),
        ("runlevel", "Highest"),
        ("timelimit", "PT72H"),
        ("multiple", "Parallel"),
        ("batteries", "False"),
        ("hidden", "False"),
        ("priority", "7"),
        ("enabled", "False"),
    ] {
        let w = World::new(true).with_task(field, value);
        let (o, ran) = w.run(Mode::Check);
        assert_eq!(o.kind, Kind::Fix, "{field}: {o:?}");
        assert!(
            o.text
                .ends_with(&format!("の形が違う ({field}) → dotfiles apply で置き直す")),
            "{o:?}"
        );
        assert_eq!(ran, vec!["status"]);
        let (o, ran) = w.run(APPLY);
        assert_eq!(o.kind, Kind::Ok, "{field}: {o:?}");
        assert!(o.text.ends_with("task を置き直した"), "{o:?}");
        assert_eq!(ran, vec!["status", "register"]);
        assert_eq!(w.task(), Some(w.wanted()), "{field}");
    }
}

#[test]
fn removes_only_its_own_task_when_turned_off() {
    // 形が変わっていても、印があれば自分の task
    let w = World::new(false).with_task("priority", "7");
    for mode in [Mode::Check, DRY] {
        let (o, ran) = w.run(mode);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert_eq!(ran, vec!["status"]);
        assert!(w.task().is_some());
    }
    let (o, ran) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(o.notes, vec![KEEP_NOTE.to_string()]);
    assert_eq!((ran.len(), ran[1].as_str()), (2, "remove"));
    assert_eq!(w.task(), None);
    // 消した後と、一度も使っていない PC では、何もしない (herdr-core.exe が無くてもよい)
    std::fs::remove_file(w.core()).unwrap();
    for mode in [Mode::Check, DRY, APPLY, FORCE] {
        let (o, ran) = w.run(mode);
        assert_eq!((o.kind, o.notes), (Kind::Ok, vec![]));
        assert_eq!(ran, vec!["status"]);
    }
}

#[test]
fn never_touches_a_task_without_the_mark() {
    for (core_at_logon, kind) in [(true, Kind::Manual), (false, Kind::Info)] {
        let w = World::new(core_at_logon).with_task("ours", "False");
        let before = w.task();
        for mode in [Mode::Check, DRY, APPLY, FORCE] {
            let (o, ran) = w.run(mode);
            assert_eq!(o.kind, kind, "{o:?}");
            assert!(o.text.contains("hc-core-at-logon-S-1-5-21-1"), "{o:?}");
            assert_eq!(ran, vec!["status"]);
            assert_eq!(w.task(), before);
        }
    }
}

#[test]
fn needs_the_core_at_the_official_place() {
    let w = World::new(true);
    std::fs::rename(w.core(), w.core().with_file_name("hc.exe")).unwrap();
    for mode in [Mode::Check, APPLY] {
        let (o, ran) = w.run(mode);
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(o.text.contains("herdr-core.exe が無いので"), "{o:?}");
        assert!(ran.is_empty(), "{ran:?}");
    }
}

#[test]
fn reports_what_it_could_not_do() {
    // 置けない・消せない: わけと、昇格した会話で置いた task の直し方
    let w = World::new(true);
    w.fake.lock().fails = Some(("register", "Access is denied."));
    let (o, _) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert_eq!(o.text, "ログオンの task を置けない (Access is denied.)");
    assert_eq!(o.notes, vec![DENIED_NOTE.to_string()]);
    let w = World::new(false).with_task("priority", "4");
    w.fake.lock().fails = Some(("remove", "Access is denied."));
    let (o, _) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert!(o.text.contains("を消せない (Access is denied.)"), "{o:?}");
    assert_eq!(o.notes, vec![DENIED_NOTE.to_string()]);
    // したつもりで、なっていない
    let w = World::new(true);
    w.fake.lock().drifts = Some(("runlevel", "Highest"));
    let (o, _) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert!(o.text.ends_with("読み直すと形が違う (runlevel)"), "{o:?}");
    let w = World::new(false).with_task("priority", "4");
    w.fake.lock().sticks = true;
    let (o, _) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert!(o.text.ends_with("まだ残っている"), "{o:?}");
    // 読めない: 使うホストでは failed、使わないホストでは info
    for (core_at_logon, kind) in [(true, Kind::Failed), (false, Kind::Info)] {
        let mut w = World::new(core_at_logon);
        w.fake.lock().fails = Some(("status", "RPC サーバーを利用できません。"));
        let (o, ran) = w.run(APPLY);
        assert_eq!(o.kind, kind, "{o:?}");
        assert!(o.text.contains("RPC サーバーを利用できません。"), "{o:?}");
        assert_eq!(ran, vec!["status"]);
        w.shell = false;
        let (o, ran) = w.run(APPLY);
        assert_eq!(o.kind, kind, "{o:?}");
        assert!(o.text.contains("PowerShell が見つからない"), "{o:?}");
        assert!(ran.is_empty());
    }
}

#[test]
fn reads_the_status_lines() {
    let parse = |ls: &[&str]| parse_status(&ls.iter().map(|l| l.to_string()).collect::<Vec<_>>());
    assert_eq!(
        parse(&["task.name=n", "task=absent"]),
        Ok(("n".to_string(), Seen::Absent))
    );
    assert_eq!(
        parse(&["task.name=n", "task=present", "task.ours=False"]),
        Ok(("n".to_string(), Seen::Foreign))
    );
    // 値の中の = はそのまま
    let Ok((_, Seen::Ours(have))) =
        parse(&["task=present", "task.ours=True", "task.arguments=a=b"])
    else {
        panic!("自分の task と読めない");
    };
    assert_eq!(have.get("arguments").map(String::as_str), Some("a=b"));
    assert!(
        parse(&["task.name=n", "task=unknown"])
            .unwrap_err()
            .contains("module が無い")
    );
    assert!(parse(&["noise"]).unwrap_err().contains("noise"));
}

#[test]
fn script_reads_its_values_from_env_and_never_runs_the_task() {
    for action in ["status", "register", "remove"] {
        assert!(SCRIPT.contains(&format!("'{action}' {{")), "{action}");
    }
    for env in [
        ENV_ACTION,
        ENV_PREFIX,
        ENV_MARK,
        ENV_EXECUTE,
        ENV_ARGUMENTS,
        ENV_DIRECTORY,
        ENV_DESCRIPTION,
    ] {
        assert!(SCRIPT.contains(&format!("$env:{env}")), "{env}");
    }
    for verb in [
        "Start-ScheduledTask",
        "Stop-ScheduledTask",
        "Start-Process",
        "Stop-Process",
    ] {
        assert!(!SCRIPT.contains(verb), "{verb}");
    }
}

/// 本物の PowerShell で SCRIPT を流す (Windows の CI だけ。task を置いて消すので、手元の Windows では流さない)
#[cfg(windows)]
#[test]
fn real_task_is_placed_read_back_and_removed() {
    use crate::process::{RealSys, Sys};
    if std::env::var("CI").is_err() {
        return;
    }
    let t = TempDir::new("hc-core-at-logon-real");
    let execute = conhost(&RealSys);
    let arguments = task_arguments(&t.path().join("no such core.exe")).unwrap();
    let want = want_task(&execute, &arguments, t.path());
    for exe in ["pwsh", "powershell"] {
        let Some(shell) = RealSys.which(exe) else {
            continue;
        };
        let prefix = format!("{TASK_PREFIX}test-{}-{exe}-", std::process::id());
        let action = |a: &str| script(shell.clone(), a, &prefix);
        let run = |spec: CommandSpec| read_result(&RealSys.run(&spec, &mut |_| {}));

        let before = run(action("status"));
        let placed = run(action("register")
            .env(ENV_EXECUTE, &execute)
            .env(ENV_ARGUMENTS, &arguments)
            .env(ENV_DIRECTORY, t.path())
            .env(ENV_DESCRIPTION, DESCRIPTION));
        let other_mark = run(action("status").env(ENV_MARK, "ほかの印"));
        // 消してから比べる (落ちても task を残さない)
        let removed = run(action("remove"));
        let again = run(action("remove"));

        let (name, seen) = before.unwrap();
        assert!(name.starts_with(&format!("{prefix}S-1-5-")), "{name}");
        assert_eq!(seen, Seen::Absent, "{exe}");
        let Ok((_, Seen::Ours(have))) = &placed else {
            panic!("{exe}: {placed:?}");
        };
        assert_eq!(
            task_diff(have, &want),
            Vec::<String>::new(),
            "{exe}: {have:?}"
        );
        assert_eq!(other_mark, Ok((name.clone(), Seen::Foreign)), "{exe}");
        assert_eq!(removed, Ok((name, Seen::Absent)), "{exe}");
        assert!(again.is_err(), "{exe}: 無い task を消すと落ちる: {again:?}");
    }
}
