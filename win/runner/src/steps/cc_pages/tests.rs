//! ## 確かめること
//!
//! - win/pins.json の tools.cc-pages の読み方 (版・CPU ごとの SHA-256・null・知らないキー・形の違う値)。repo の win/pins.json も読める
//! - 版を固定していない (null)・この CPU の SHA-256 が無い・CPU が amd64・arm64 でない: · で知らせ、何も落とさず・起こさない
//! - 版を固定して Release が無い (HTTP 404): check は「無い → apply で入れる」、apply は · (終了コードに数えない) で何も置かない
//! - 落とせない (つながらない)・SHA-256 が合わない・zip に exe が無い・--version が版を名乗らない: ⚠ で、置いてある exe はそのまま
//! - 入れる: zip の SHA-256 と --version を確かめて bin に置き、記録を書き、PATH に足し、task を置いて起こし、答えるのを確かめる。2 回目の
//!   check は ✔ で、2 回目の apply は落とさず・置き直さず・起こさない
//! - config.toml: port を書いたホストだけ addr を書き、port を替えると書き直して serve を起こし直し、port を外すと消す。置いた記録の無い中身は
//!   衝突 (--force で退避して上書き)。port を書かないホストの手で書いた config.toml は触らず、addr が 7777 と違えば知らせる
//! - 版を上げると、動いている serve を止めてから起こし直す。task の形が違えば置き直す。port を cc-pages でないもの・この手順の serve でない
//!   cc-pages (WSL の cc-pages を出す wslrelay など) が持っていれば起こさずに直し方を出す。起こしても答えなければ、task の最後の結果を添えて ⚠
//! - task の引数は conhost に渡す C ランタイムの形 (exe を引用符で囲む。空白のあるパスも)。読んだ task の形と置きたい形の比べ方
//! - 本物の PowerShell (Windows の CI だけ): status が task の無いこと・serve・cc-pages の答え・待ち受けの process を読み、register した task を
//!   読み直すと置きたい形と同じ (apply のたびに置き直さない)。expand と stop も流れる

use super::*;
use crate::host::{Groups, HostValues};
use crate::manifest::Roots;
use crate::process::RunResult;
use crate::testutil::TrackedMutex;
use crate::testutil::{FakeSys, TempDir};
use std::sync::Arc;

/// Release の zip の偽物
#[derive(Clone)]
enum Release {
    /// HTTP 404
    Missing,
    /// 届かない
    Unreachable,
    /// zip の中身 (版・exe の --version が名乗る版・exe があるか)
    Zip {
        version: String,
        names: String,
        has_exe: bool,
    },
}

/// 起こした task の serve の偽物
#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    /// 答える
    Answers,
    /// 動いているが、待ちのうちには答えない (待ち受ける前の読み込みが長い)
    Slow,
    /// すぐ落ちる (port の衝突など)
    Dies,
}

/// 偽の Windows の様子
struct Fake {
    release: Release,
    /// task の欄 (無ければ None)
    task: Option<BTreeMap<String, String>>,
    module: bool,
    serve: Vec<String>,
    /// serve のうち、作られて間もないもの
    young: Vec<String>,
    /// serve のうち、置き場の exe を書いたより前に作られたもの
    old: Vec<String>,
    probe: &'static str,
    listen: Option<(String, String)>,
    start: Start,
    /// stop が serve を止められない
    stop_fails: bool,
    reg: String,
    actions: Vec<String>,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            release: Release::Missing,
            task: None,
            module: true,
            serve: Vec::new(),
            young: Vec::new(),
            old: Vec::new(),
            probe: "none",
            listen: None,
            start: Start::Answers,
            stop_fails: false,
            reg: String::new(),
            actions: Vec::new(),
        }
    }
}

/// serve の行 (status と start の出力)
fn serve_lines(f: &Fake) -> Vec<String> {
    let mut out = Vec::new();
    for p in &f.serve {
        out.push(format!("serve.pid={p}"));
    }
    for p in &f.young {
        out.push(format!("serve.young={p}"));
    }
    for p in &f.old {
        out.push(format!("serve.old={p}"));
    }
    out
}

/// zip の中身 (偽物。SHA-256 を固定する値はこの字から出す)
fn zip_text(version: &str, names: &str, has_exe: bool) -> String {
    format!("zip version={version} names={names} exe={has_exe}\n")
}

fn zip_sha(version: &str) -> String {
    fsutil::sha256_bytes(zip_text(version, version, true).as_bytes())
}

struct World {
    t: TempDir,
    fake: Arc<TrackedMutex<Fake>>,
    arch: &'static str,
}

impl World {
    fn new(tag: &str) -> World {
        World {
            t: TempDir::new(tag),
            fake: Arc::new(TrackedMutex::new(Fake::default())),
            arch: "AMD64",
        }
    }

    fn home(&self) -> PathBuf {
        self.t.path().join("home")
    }

    fn repo(&self) -> PathBuf {
        self.t.path().join("repo")
    }

    fn bin_exe(&self) -> PathBuf {
        Roots::from_home(&self.home())
            .local_app_data
            .join("dotfiles")
            .join("bin")
            .join(exe_name())
    }

    fn config(&self) -> PathBuf {
        self.home()
            .join(".config")
            .join("cc-pages")
            .join("config.toml")
    }

    fn record(&self) -> serde_json::Value {
        let text = std::fs::read_to_string(self.t.path().join("state").join(RECORD)).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// win/pins.json を書く
    fn pin(&self, version: Option<&str>, amd64: Option<&str>) {
        let q = |v: Option<&str>| v.map(|s| format!("\"{s}\"")).unwrap_or("null".to_string());
        std::fs::create_dir_all(self.repo().join("win")).unwrap();
        let releases = match version {
            Some(v) => format!("{{\"{v}\": {{\"amd64\": {}, \"arm64\": null}}}}", q(amd64)),
            None => "{}".to_string(),
        };
        std::fs::write(
            self.repo().join(PIN_REL),
            format!(
                "{{\"schema_version\": 1, \"tools\": {{\"cc-pages\": {{\"kind\": \"release\", \"version\": {}, \"releases\": {releases}}}}}}}\n",
                q(version),
            ),
        )
        .unwrap();
    }

    /// 版を固定し、その版の Release を置く
    fn released(&self, version: &str) {
        self.pin(Some(version), Some(&zip_sha(version)));
        self.fake.lock().release = Release::Zip {
            version: version.to_string(),
            names: version.to_string(),
            has_exe: true,
        };
    }

    fn actions(&self) -> Vec<String> {
        self.fake.lock().actions.clone()
    }

    fn clear_actions(&self) {
        self.fake.lock().actions.clear();
    }

    fn sys(&self) -> FakeSys {
        let f = self.fake.clone();
        FakeSys::new(move |c| {
            let done = |output: Vec<String>| RunResult {
                exit: Exit::Code(0),
                output,
            };
            let fail = |code: i32, output: Vec<String>| RunResult {
                exit: Exit::Code(code),
                output,
            };
            let args = c.args_lossy();
            if let Some(action) = c.env_value(ENV_ACTION) {
                assert!(c.removes_env("PSModulePath"), "PSModulePath を外す");
                assert!(c.stdout_only, "PowerShell は stdout だけを読む");
                let script = crate::steps::ps1::decode_command(c).expect("-EncodedCommand で渡す");
                assert_eq!(script, SCRIPT);
                let mut f = f.lock();
                f.actions.push(action.clone());
                return match action.as_str() {
                    "download" => match f.release.clone() {
                        Release::Missing => fail(1, vec!["status=404".into(), "error=Not Found".into()]),
                        Release::Unreachable => fail(
                            1,
                            vec!["status=0".into(), "error=No such host is known.".into()],
                        ),
                        Release::Zip {
                            version,
                            names,
                            has_exe,
                        } => {
                            assert_eq!(
                                c.env_value(ENV_URL).unwrap(),
                                format!(
                                    "https://github.com/pollenjp/cc-pages/releases/download/v{version}/cc-pages-windows-amd64.zip"
                                )
                            );
                            std::fs::write(
                                c.env_value(ENV_OUT).unwrap(),
                                zip_text(&version, &names, has_exe),
                            )
                            .unwrap();
                            done(Vec::new())
                        }
                    },
                    "expand" => {
                        let zip = std::fs::read_to_string(c.env_value(ENV_ZIP).unwrap()).unwrap();
                        let field = |k: &str| {
                            zip.split_whitespace()
                                .find_map(|w| w.strip_prefix(k))
                                .unwrap()
                                .to_string()
                        };
                        let dest = PathBuf::from(c.env_value(ENV_DEST).unwrap());
                        std::fs::create_dir_all(&dest).unwrap();
                        if field("exe=") == "true" {
                            std::fs::write(
                                dest.join(exe_name()),
                                format!("exe names={}\n", field("names=")),
                            )
                            .unwrap();
                        } else {
                            std::fs::write(dest.join("README.md"), "x").unwrap();
                        }
                        done(Vec::new())
                    }
                    "status" => {
                        assert_eq!(c.env_value(ENV_TASK_PATH).as_deref(), Some("\\"));
                        assert_eq!(c.env_value(ENV_TASK_PREFIX).as_deref(), Some(TASK_PREFIX));
                        let mut out = vec![format!("task.name={TASK_PREFIX}S-1-5-21-1")];
                        if !f.module {
                            out.push("task=unknown".into());
                        } else if let Some(task) = &f.task {
                            out.push("task=present".into());
                            for (k, v) in task {
                                out.push(format!("task.{k}={v}"));
                            }
                            out.push("task.lastresult=267009".into());
                        } else {
                            out.push("task=absent".into());
                        }
                        assert_eq!(c.env_value(ENV_YOUNG).as_deref(), Some("300"));
                        out.extend(serve_lines(&f));
                        out.push(format!("probe={}", f.probe));
                        if let Some((pid, name)) = &f.listen {
                            out.push(format!("listen.pid={pid}"));
                            out.push(format!("listen.name={name}"));
                        }
                        done(out)
                    }
                    "register" => {
                        assert_eq!(
                            c.env_value(ENV_DESCRIPTION).as_deref(),
                            Some(TASK_DESCRIPTION)
                        );
                        let want = want_task(
                            &c.env_value(ENV_EXECUTE).unwrap(),
                            &c.env_value(ENV_ARGUMENTS).unwrap(),
                        );
                        f.task = Some(want.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
                        done(vec![format!("task.name={TASK_PREFIX}S-1-5-21-1")])
                    }
                    "stop" => {
                        if f.stop_fails {
                            let out = f.serve.iter().map(|p| format!("left={p}")).collect();
                            return fail(1, out);
                        }
                        let out = f.serve.iter().map(|p| format!("stopped={p}")).collect();
                        f.serve.clear();
                        f.young.clear();
                        f.old.clear();
                        f.probe = "none";
                        done(out)
                    }
                    "start" => {
                        assert_eq!(c.env_value(ENV_WAIT).as_deref(), Some("30"));
                        assert_eq!(c.env_value(ENV_YOUNG).as_deref(), Some("300"));
                        match f.start {
                            Start::Answers => {
                                f.serve = vec!["4242".to_string()];
                                f.young = vec!["4242".to_string()];
                                f.probe = "cc-pages";
                            }
                            Start::Slow => {
                                f.serve = vec!["4242".to_string()];
                                f.young = vec!["4242".to_string()];
                                f.probe = "none";
                            }
                            Start::Dies => {}
                        }
                        let mut out = vec![
                            format!("probe={}", f.probe),
                            "task.lastresult=2147942402".to_string(),
                        ];
                        out.extend(serve_lines(&f));
                        done(out)
                    }
                    other => panic!("知らない動き: {other}"),
                };
            }
            if args == ["--version"] {
                let text = std::fs::read_to_string(&c.program).unwrap();
                let names = text
                    .split_whitespace()
                    .find_map(|w| w.strip_prefix("names="))
                    .unwrap()
                    .to_string();
                return done(vec![format!("cc-pages {names}")]);
            }
            if let Some(new) = c.env_value("DOTFILES_USER_PATH_NEW") {
                f.lock().reg = new;
                return done(Vec::new());
            }
            if args
                .last()
                .is_some_and(|a| a.contains("DoNotExpandEnvironmentNames"))
            {
                return done(vec![
                    "kind=ExpandString".to_string(),
                    format!("raw={}", f.lock().reg),
                ]);
            }
            panic!("知らないコマンド: {:?} {args:?}", c.program);
        })
        .with_program("pwsh", "pwsh")
        .with_env("PROCESSOR_ARCHITECTURE", self.arch)
        .with_env("SystemRoot", "C:\\Windows")
    }

    fn run(&self, mode: Mode, port: Option<u16>) -> (Outcome, String) {
        let sys = self.sys();
        let mut out = Vec::new();
        let mut host = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        host.cc_pages_port = port;
        let o = {
            let mut ctx = Ctx {
                repo: self.repo(),
                roots: Roots::from_home(&self.home()),
                state_dir: self.t.path().join("state"),
                host,
                sys: &sys,
                out: &mut out,
            };
            CcPages.run(&mut ctx, mode)
        };
        assert_eq!(o.len(), 1, "{o:?}");
        (
            o.into_iter().next().unwrap(),
            String::from_utf8(out).unwrap(),
        )
    }
}

const APPLY: Mode = Mode::Apply { force: false };
const FORCE: Mode = Mode::Apply { force: true };
const DRY: Mode = Mode::DryRun { force: false };

#[test]
fn reads_the_pin() {
    let sha = "a".repeat(64);
    let wrap =
        |inner: &str| format!("{{\"schema_version\": 1, \"tools\": {{\"cc-pages\": {inner}}}}}");
    assert_eq!(
        parse_pin(&wrap(&format!(
            "{{\"kind\": \"release\", \"version\": \"0.1.0\", \"releases\": {{\"0.1.0\": {{\"amd64\": \"{sha}\", \"arm64\": null}}}}}}"
        )))
        .unwrap(),
        Pin {
            version: Some("0.1.0".to_string()),
            sha256: BTreeMap::from([("amd64".to_string(), sha.clone())]),
        }
    );
    assert_eq!(
        parse_pin(&wrap(
            "{\"kind\": \"release\", \"version\": null, \"releases\": {}}"
        ))
        .unwrap(),
        Pin {
            version: None,
            sha256: BTreeMap::new(),
        }
    );
    assert_eq!(parse_pin(&wrap("{}")).unwrap().version, None);
    for (text, want) in [
        ("[]".to_string(), "object"),
        ("{".to_string(), "JSON として読めない"),
        ("{}".to_string(), "tools が object"),
        ("{\"tools\": {}}".to_string(), "tools.cc-pages が object"),
        (wrap("{\"versions\": null}"), "知らないキーがある: versions"),
        (wrap("{\"kind\": \"winget\"}"), "kind は \"release\""),
        (wrap("{\"version\": \"v0.1.0\"}"), "頭に v を付けない"),
        (wrap("{\"version\": \"0.1\"}"), "MAJOR.MINOR.PATCH"),
        (wrap("{\"version\": 1}"), "MAJOR.MINOR.PATCH"),
        (
            wrap("{\"version\": \"0.1.0\", \"releases\": {\"0.1.0\": {\"x86\": null}}}"),
            "知らない CPU がある: x86",
        ),
        (
            wrap("{\"version\": \"0.1.0\", \"releases\": {\"0.1.0\": {\"amd64\": \"ABC\"}}}"),
            "64 字の小文字の 16 進",
        ),
        (
            wrap("{\"version\": \"0.1.0\", \"releases\": []}"),
            "の形で書く",
        ),
        (
            wrap("{\"version\": \"0.1.0\", \"releases\": {\"0.1.0\": []}}"),
            "の形で書く",
        ),
    ] {
        let e = parse_pin(&text).unwrap_err();
        assert!(e.contains(want), "{text}: {e}");
    }
    let e = parse_pin(&wrap(&format!(
        "{{\"version\": null, \"releases\": {{\"0.1.0\": {{\"amd64\": \"{sha}\"}}}}}}"
    )))
    .unwrap_err();
    assert!(e.contains("一緒に書く"), "{e}");
    // repo の win/pins.json も読める
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    parse_pin(&std::fs::read_to_string(repo.join(PIN_REL)).unwrap()).unwrap();
    assert!(version_ok("1.2.3") && version_ok("0.1.0-rc.1") && version_ok("10.20.30"));
    assert!(!version_ok("1.2") && !version_ok("1.2.3-") && !version_ok("1.2.x") && !version_ok(""));
}

#[test]
fn names_and_paths() {
    assert!(names_version("cc-pages 0.1.0", "0.1.0"));
    assert!(names_version("cc-pages v0.1.0 (abc1234)", "0.1.0"));
    // cc-pages の Release の exe が出す 1 行 (`cc-pages <tag>`) は通し、手元の変更のある tree から版を埋めずに build した exe の版 (`+dirty`) は通さない
    assert!(names_version("cc-pages v0.1.0\n", "0.1.0"));
    assert!(!names_version("cc-pages v0.1.0+dirty\n", "0.1.0"));
    assert!(names_version("0.1.0\n", "0.1.0"));
    assert!(!names_version("cc-pages 10.1.0", "0.1.0"));
    assert!(!names_version("cc-pages 0.1.0-rc.1", "0.1.0"));
    assert!(!names_version("cc-pages 0.1.01", "0.1.0"));
    assert!(!names_version("cc-pages 0.1.0.1", "0.1.0"));
    assert!(!names_version("", "0.1.0"));
    assert!(names_version("x 0.1.0-rc.1", "0.1.0-rc.1"));
    assert_eq!(
        zip_url("0.1.0", "arm64"),
        "https://github.com/pollenjp/cc-pages/releases/download/v0.1.0/cc-pages-windows-arm64.zip"
    );
    assert_eq!(config_text(7790), "addr = \"127.0.0.1:7790\"\n");
    let sys = |env: &[(&str, &str)]| {
        env.iter()
            .fold(FakeSys::new(|_| unreachable!()), |s, (k, v)| {
                s.with_env(k, v)
            })
    };
    assert_eq!(
        arch(&sys(&[("PROCESSOR_ARCHITECTURE", "AMD64")])),
        Ok("amd64")
    );
    assert_eq!(
        arch(&sys(&[("PROCESSOR_ARCHITECTURE", "ARM64")])),
        Ok("arm64")
    );
    // 32 bit のプロセスからでも OS の CPU を見る
    assert_eq!(
        arch(&sys(&[
            ("PROCESSOR_ARCHITECTURE", "x86"),
            ("PROCESSOR_ARCHITEW6432", "AMD64")
        ])),
        Ok("amd64")
    );
    assert_eq!(
        arch(&sys(&[("PROCESSOR_ARCHITECTURE", "x86")])),
        Err("x86".to_string())
    );
    assert_eq!(
        conhost(&sys(&[("SystemRoot", "C:\\WINDOWS")])),
        Path::new("C:\\WINDOWS")
            .join("System32")
            .join("conhost.exe")
    );
    assert_eq!(
        conhost(&sys(&[])),
        Path::new("C:\\Windows")
            .join("System32")
            .join("conhost.exe")
    );
}

#[test]
fn task_arguments_quote_the_exe_for_the_c_runtime() {
    assert_eq!(
        task_arguments(Path::new(
            r"C:\Users\alice\AppData\Local\dotfiles\bin\cc-pages.exe"
        ))
        .unwrap(),
        r#"--headless "C:\Users\alice\AppData\Local\dotfiles\bin\cc-pages.exe" serve"#
    );
    assert_eq!(
        task_arguments(Path::new(
            r"C:\Users\Foo Bar\AppData\Local\dotfiles\bin\cc-pages.exe"
        ))
        .unwrap(),
        r#"--headless "C:\Users\Foo Bar\AppData\Local\dotfiles\bin\cc-pages.exe" serve"#
    );
    assert!(task_arguments(Path::new("C:\\a\"b\\cc-pages.exe")).is_err());
}

#[test]
fn compares_the_task_shape() {
    let want = want_task(r"C:\Windows\System32\conhost.exe", "--headless \"x\" serve");
    let mut have: BTreeMap<String, String> = want
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    assert_eq!(task_diff(&have, &want), Vec::<String>::new());
    // execute の大文字小文字は問わない (SystemRoot が C:\WINDOWS の PC)
    have.insert("execute".into(), r"C:\WINDOWS\system32\conhost.exe".into());
    assert_eq!(task_diff(&have, &want), Vec::<String>::new());
    have.insert("trigger".into(), "logon".into());
    have.insert("enabled".into(), "False".into());
    have.remove("priority");
    assert_eq!(
        task_diff(&have, &want),
        vec!["trigger", "priority", "enabled"]
    );
}

#[test]
fn parses_the_status() {
    let lines: Vec<String> = [
        "task.name=cc-pages-serve-S-1",
        "task=present",
        "task.execute=C:\\Windows\\System32\\conhost.exe",
        "task.arguments=--headless \"C:\\x=y\\cc-pages.exe\" serve",
        "task.lastresult=267009",
        "serve.pid=10",
        "serve.pid=11",
        "probe=cc-pages",
        "listen.pid=10",
        "listen.name=cc-pages",
        "junk",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let st = parse_status(&lines);
    assert_eq!(st.task_name, "cc-pages-serve-S-1");
    let TaskSeen::Present(f) = &st.task else {
        panic!("{st:?}");
    };
    assert_eq!(f["arguments"], "--headless \"C:\\x=y\\cc-pages.exe\" serve");
    assert!(!f.contains_key("lastresult") || f["lastresult"] == "267009");
    assert_eq!(st.serve, vec!["10", "11"]);
    assert_eq!(st.probe, Probe::CcPages);
    assert_eq!(st.listen, Some(("10".to_string(), "cc-pages".to_string())));
    assert_eq!(st.last_result.as_deref(), Some("267009"));
    let st = parse_status(&["task=absent".to_string(), "probe=other".to_string()]);
    assert_eq!((st.task, st.probe), (TaskSeen::Absent, Probe::Other));
    assert_eq!(parse_status(&[]).task, TaskSeen::Unknown);
    assert_eq!(last_result_text("2147946720"), "2147946720 (0x800710E0)");
    assert_eq!(last_result_text("x"), "x");
}

#[test]
fn unpinned_version_only_notes() {
    let w = World::new("cc-pages-unpinned");
    w.pin(None, None);
    for mode in [Mode::Check, DRY, APPLY] {
        let (o, out) = w.run(mode, None);
        assert_eq!(o.kind, Kind::Info, "{mode:?} {o:?}");
        assert!(o.text.contains("cc-pages (版を固定していない)"), "{o:?}");
        assert!(o.text.contains("version が null"), "{o:?}");
        assert!(
            o.text.contains("task・serve: exe を置いてから揃える"),
            "{o:?}"
        );
        assert!(!out.contains("PATH"), "{out}");
    }
    assert!(w.actions().is_empty(), "{:?}", w.actions());
    assert!(!w.bin_exe().exists());
}

#[test]
fn unsupported_cpu_and_missing_sha_only_note() {
    let mut w = World::new("cc-pages-cpu");
    w.released("0.1.0");
    w.arch = "x86";
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Info, "{o:?}");
    assert!(
        o.text.contains("CPU (x86) 向けの cc-pages の zip は無い"),
        "{o:?}"
    );
    w.arch = "ARM64";
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Info, "{o:?}");
    assert!(
        o.text.contains("この CPU (arm64) の zip の SHA-256 を"),
        "{o:?}"
    );
    assert!(w.actions().is_empty(), "{:?}", w.actions());
}

#[test]
fn missing_release_is_not_counted_on_apply() {
    let w = World::new("cc-pages-404");
    w.pin(Some("0.1.0"), Some(&zip_sha("0.1.0")));
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Missing, "{o:?}");
    assert!(
        o.text.contains("exe: 無い → Release v0.1.0 から置く"),
        "{o:?}"
    );
    assert!(o.text.ends_with("→ dotfiles apply で揃える"), "{o:?}");
    let (o, _) = w.run(DRY, None);
    assert!(o.text.starts_with("[dry-run] cc-pages v0.1.0: "), "{o:?}");
    assert!(
        w.actions().is_empty(),
        "dry-run は落とさない: {:?}",
        w.actions()
    );
    let (o, out) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Info, "{o:?}");
    assert!(o.text.contains("HTTP 404"), "{o:?}");
    assert!(
        out.contains("· Release v0.1.0 の cc-pages-windows-amd64.zip が無い"),
        "{out}"
    );
    assert_eq!(w.actions(), vec!["download"]);
    assert!(!w.bin_exe().exists());
    // 落とした物を残さない
    let work = Roots::from_home(&w.home())
        .local_app_data
        .join("dotfiles")
        .join("cc-pages");
    assert_eq!(std::fs::read_dir(&work).unwrap().count(), 0);
}

#[test]
fn installs_registers_and_starts() {
    let w = World::new("cc-pages-install");
    w.released("0.1.0");
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Missing, "{o:?}");
    assert!(o.text.contains("PATH: 足す"), "{o:?}");
    assert!(
        w.actions().is_empty(),
        "check は何も流さない: {:?}",
        w.actions()
    );

    let (o, out) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    assert_eq!(
        w.actions(),
        vec!["download", "expand", "status", "register", "start"]
    );
    assert_eq!(
        std::fs::read_to_string(w.bin_exe()).unwrap(),
        "exe names=0.1.0\n"
    );
    let rec = w.record();
    assert_eq!(rec["version"], "0.1.0");
    assert_eq!(rec["arch"], "amd64");
    assert_eq!(rec["zip"], zip_sha("0.1.0").as_str());
    assert_eq!(
        rec["exe"],
        fsutil::sha256_bytes(b"exe names=0.1.0\n").as_str()
    );
    assert!(
        rec.get("config").is_none(),
        "port を書かなければ config.toml を置かない"
    );
    assert!(!w.config().exists());
    // PATH の末尾に bin を足した
    assert!(
        w.fake.lock().reg.contains("dotfiles"),
        "{}",
        w.fake.lock().reg
    );
    // task は conhost --headless で exe の serve を起こす
    let task = w.fake.lock().task.clone().unwrap();
    assert_eq!(
        task["execute"],
        Path::new("C:\\Windows")
            .join("System32")
            .join("conhost.exe")
            .to_string_lossy()
    );
    assert_eq!(
        task["arguments"],
        format!("--headless \"{}\" serve", w.bin_exe().display())
    );
    assert_eq!(task["trigger"], "logon+every PT1M");
    assert!(o.text.contains("task: 置いた (無い)"), "{o:?}");
    assert!(
        o.text
            .contains("serve: 起こした (http://localhost:7777 で答える)"),
        "{o:?}"
    );
    assert!(
        o.notes.iter().any(|n| n.contains("herdr-app を上げ直す")),
        "{o:?}"
    );

    // 2 回目: check は揃っている。apply は落とさず・置き直さず・起こさない
    w.clear_actions();
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(
        o.text,
        "cc-pages v0.1.0: exe: v0.1.0 (記録どおり) / config.toml: 置かない (port は既定の 7777) / PATH: 入っている / task: 揃っている / serve: http://localhost:7777 で答える"
    );
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(w.actions(), vec!["status", "status"]);
}

#[test]
fn refuses_a_bad_release_and_keeps_the_exe() {
    let w = World::new("cc-pages-bad");
    w.released("0.1.0");
    w.run(APPLY, None);
    let before = std::fs::read(w.bin_exe()).unwrap();
    let bump = |release: Release| {
        w.pin(Some("0.2.0"), Some(&zip_sha("0.2.0")));
        w.fake.lock().release = release;
        w.clear_actions();
        w.run(APPLY, None)
    };
    // SHA-256 が合わない (固定した値と別の中身)
    let (o, _) = bump(Release::Zip {
        version: "0.2.0".into(),
        names: "0.2.0-evil".into(),
        has_exe: true,
    });
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(
        o.text.contains("SHA-256") && o.text.contains("合わない"),
        "{o:?}"
    );
    assert!(!w.actions().contains(&"expand".to_string()));
    // zip に exe が無い
    let text = zip_text("0.2.0", "0.2.0", false);
    w.pin(Some("0.2.0"), Some(&fsutil::sha256_bytes(text.as_bytes())));
    w.fake.lock().release = Release::Zip {
        version: "0.2.0".into(),
        names: "0.2.0".into(),
        has_exe: false,
    };
    w.clear_actions();
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(o.text.contains("直下に"), "{o:?}");
    // --version が固定した版を名乗らない
    let text = zip_text("0.2.0", "0.1.9", true);
    w.pin(Some("0.2.0"), Some(&fsutil::sha256_bytes(text.as_bytes())));
    w.fake.lock().release = Release::Zip {
        version: "0.2.0".into(),
        names: "0.1.9".into(),
        has_exe: true,
    };
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(o.text.contains("v0.2.0 を名乗らない"), "{o:?}");
    // 届かない
    let (o, _) = bump(Release::Unreachable);
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(
        o.text.contains("落とせない (No such host is known.)"),
        "{o:?}"
    );
    assert!(
        o.notes.iter().any(|n| n.contains("github.com に届くか")),
        "{o:?}"
    );
    // どれも置いてある exe はそのままで、serve も前の exe のまま (止めない)
    assert_eq!(std::fs::read(w.bin_exe()).unwrap(), before);
    assert!(
        !w.actions().contains(&"stop".to_string()),
        "{:?}",
        w.actions()
    );
    assert!(
        o.text.contains("serve: http://localhost:7777 で答える"),
        "{o:?}"
    );
}

#[test]
fn upgrade_restarts_the_running_serve() {
    let w = World::new("cc-pages-upgrade");
    w.released("0.1.0");
    w.run(APPLY, None);
    w.released("0.2.0");
    w.clear_actions();
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Fix, "{o:?}");
    assert!(
        o.text.contains("固定した版でない (置いてあるのは v0.1.0)"),
        "{o:?}"
    );
    let (o, out) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(
        w.actions(),
        vec!["status", "download", "expand", "status", "stop", "start"]
    );
    assert!(
        out.contains("serve を止める (pid 4242。exe を置き直した)"),
        "{out}"
    );
    assert!(o.text.contains("serve: 起こし直した"), "{o:?}");
    assert_eq!(w.record()["version"], "0.2.0");
    // 手で替えた exe は置き直す
    std::fs::write(w.bin_exe(), "other").unwrap();
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Fix, "{o:?}");
    assert!(o.text.contains("置いた記録と違う"), "{o:?}");
    assert!(
        o.text.contains("task・serve: exe を置いてから揃える"),
        "{o:?}"
    );
}

#[test]
fn config_toml_follows_the_port() {
    let w = World::new("cc-pages-config");
    w.released("0.1.0");
    let (o, _) = w.run(Mode::Check, Some(7790));
    assert!(
        o.text
            .contains("config.toml: 無い → addr = 127.0.0.1:7790 を書く"),
        "{o:?}"
    );
    let (o, _) = w.run(APPLY, Some(7790));
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(
        std::fs::read_to_string(w.config()).unwrap(),
        "addr = \"127.0.0.1:7790\"\n"
    );
    assert!(
        o.text
            .contains("serve: 起こした (http://localhost:7790 で答える)"),
        "{o:?}"
    );
    assert!(w.record().get("config").is_some());
    // port を替えると書き直し、動いている serve を起こし直す
    w.clear_actions();
    let (o, out) = w.run(APPLY, Some(7791));
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(
        std::fs::read_to_string(w.config()).unwrap(),
        "addr = \"127.0.0.1:7791\"\n"
    );
    assert!(out.contains("config.toml を替えた"), "{out}");
    assert_eq!(w.actions(), vec!["status", "stop", "start"]);
    // port を外すと消す
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Fix, "{o:?}");
    assert!(
        o.text
            .contains("config.toml: 前に置いたものを消す (port を外した)"),
        "{o:?}"
    );
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert!(!w.config().exists());
    assert!(w.record().get("config").is_none());
    // 置いた記録の無い中身は衝突 (触らない)。--force で退避して上書き
    std::fs::write(w.config(), "addr = \"127.0.0.1:9999\"\nroot = 'D:/pages'\n").unwrap();
    let (o, _) = w.run(APPLY, Some(7790));
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(
        o.text.contains("置いた記録の無い中身なので書かない"),
        "{o:?}"
    );
    assert!(
        std::fs::read_to_string(w.config())
            .unwrap()
            .contains("9999")
    );
    let (o, _) = w.run(FORCE, Some(7790));
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(
        std::fs::read_to_string(w.config()).unwrap(),
        "addr = \"127.0.0.1:7790\"\n"
    );
    let baks = std::fs::read_dir(w.config().parent().unwrap())
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("dotfiles-bak-")
        })
        .count();
    assert_eq!(baks, 1);
}

#[test]
fn unmanaged_config_is_left_alone() {
    let w = World::new("cc-pages-unmanaged");
    w.pin(None, None);
    std::fs::create_dir_all(w.config().parent().unwrap()).unwrap();
    std::fs::write(w.config(), "addr = \"127.0.0.1:7777\"\n").unwrap();
    let (o, _) = w.run(APPLY, None);
    assert!(
        o.text.contains("置かない (手で書いたものがあり、触らない)"),
        "{o:?}"
    );
    std::fs::write(w.config(), "addr = \"127.0.0.1:7801\"\n").unwrap();
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(o.text.contains("手で書いた addr (127.0.0.1:7801)"), "{o:?}");
    // 触らない
    assert_eq!(
        std::fs::read_to_string(w.config()).unwrap(),
        "addr = \"127.0.0.1:7801\"\n"
    );
}

#[test]
fn rewrites_a_task_of_another_shape() {
    let w = World::new("cc-pages-task");
    w.released("0.1.0");
    w.run(APPLY, None);
    w.fake
        .lock()
        .task
        .as_mut()
        .unwrap()
        .insert("trigger".into(), "logon".into());
    w.clear_actions();
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Fix, "{o:?}");
    assert!(o.text.contains("task: 形が違う (trigger) → 置く"), "{o:?}");
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(
        w.actions(),
        vec!["status", "status", "register", "stop", "start"]
    );
    // ScheduledTasks の module が無ければ確かめられない
    w.fake.lock().module = false;
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(o.text.contains("ScheduledTasks の module が無く"), "{o:?}");
}

#[test]
fn does_not_start_when_another_program_has_the_port() {
    let w = World::new("cc-pages-taken");
    w.released("0.1.0");
    {
        let mut f = w.fake.lock();
        f.probe = "other";
        f.listen = Some(("880".into(), "wslrelay".into()));
    }
    w.run(APPLY, None);
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(
        o.text
            .contains("port 7777 を cc-pages でないもの (wslrelay (pid 880)) が使っている"),
        "{o:?}"
    );
    assert!(
        o.notes.iter().any(|n| n.contains("[ccPages] port")),
        "{o:?}"
    );
    assert!(
        o.notes.iter().any(|n| n.contains("wslrelay は WSL")),
        "{o:?}"
    );
    w.clear_actions();
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(
        !w.actions().contains(&"start".to_string()),
        "{:?}",
        w.actions()
    );
}

#[test]
fn another_cc_pages_on_the_port_is_not_ours() {
    // WSL の cc-pages を wslrelay が Windows の localhost:7777 に出している: cc-pages が答えるが、この手順の serve ではない
    let w = World::new("cc-pages-wslrelay");
    w.released("0.1.0");
    {
        let mut f = w.fake.lock();
        f.probe = "cc-pages";
        f.listen = Some(("880".into(), "wslrelay".into()));
    }
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(
        o.text.contains(
            "port 7777 で、この手順の serve でない cc-pages (wslrelay (pid 880)) が答えている"
        ),
        "{o:?}"
    );
    assert!(
        !w.actions().contains(&"start".to_string()),
        "{:?}",
        w.actions()
    );
    assert!(
        o.notes.iter().any(|n| n.contains("wslrelay は WSL")),
        "{o:?}"
    );
    // 別の port にすれば起こす (偽物では port によらず同じ様子なので、待ち受けを消して見る)
    w.fake.lock().listen = None;
    w.fake.lock().probe = "none";
    let (o, _) = w.run(APPLY, Some(7790));
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
}

#[test]
fn decides_whose_answer_it_is() {
    let st = |probe: Probe, serve: &[&str], listen: Option<&str>| Status {
        task_name: String::new(),
        task: TaskSeen::Absent,
        serve: serve.iter().map(|s| s.to_string()).collect(),
        young: Vec::new(),
        old: Vec::new(),
        probe,
        listen: listen.map(|p| (p.to_string(), "x".to_string())),
        last_result: None,
    };
    assert_eq!(answer(&st(Probe::CcPages, &["1"], Some("1"))), Answer::Ours);
    // 待ち受けている process が serve なら、一覧の字が違っても (cc-pages が字を変えた版) 自分のもの
    assert_eq!(answer(&st(Probe::Other, &["1"], Some("1"))), Answer::Ours);
    // 自分の serve が待ち受けていて答えない
    assert_eq!(answer(&st(Probe::None, &["1"], Some("1"))), Answer::None);
    // 待ち受けている process が serve でなければ、cc-pages が答えても・HTTP で答えなくても別のもの
    assert_eq!(
        answer(&st(Probe::CcPages, &["1"], Some("2"))),
        Answer::Taken
    );
    assert_eq!(answer(&st(Probe::None, &[], Some("2"))), Answer::Taken);
    // 待ち受けを読めなければ、答えの字で決める
    assert_eq!(answer(&st(Probe::CcPages, &["1"], None)), Answer::Ours);
    assert_eq!(answer(&st(Probe::CcPages, &[], None)), Answer::Taken);
    assert_eq!(answer(&st(Probe::Other, &["1"], None)), Answer::Taken);
    assert_eq!(answer(&st(Probe::None, &["1"], None)), Answer::None);
}

#[test]
fn a_port_held_by_a_silent_program_is_taken() {
    // HTTP で答えないもの (固まったもの・HTTP でないもの) が port を持つ: 起こしても待ち受けられないので、起こさずに port を替える案内
    let w = World::new("cc-pages-silent-holder");
    w.released("0.1.0");
    w.fake.lock().listen = Some(("990".into(), "nc".into()));
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(
        o.text
            .contains("port 7777 を cc-pages でないもの (nc (pid 990)) が使っている"),
        "{o:?}"
    );
    assert!(
        !w.actions().contains(&"start".to_string()),
        "{:?}",
        w.actions()
    );
}

#[test]
fn reports_a_serve_that_does_not_answer() {
    let w = World::new("cc-pages-silent");
    w.released("0.1.0");
    // 起こした serve がすぐ落ちる (port の衝突など): ⚠ で、task の最後の結果と手で起こす手を添える
    w.fake.lock().start = Start::Dies;
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(
        o.text.contains("task を起こしたが serve が動いていない (http://localhost:7777 が答えない。task の最後の結果 2147942402 (0x80070002))"),
        "{o:?}"
    );
    assert!(
        o.notes.iter().any(|n| n.contains("serve (port の衝突")),
        "{o:?}"
    );
    // 動いているのに答えない serve (起動中でない) は起こし直す
    {
        let mut f = w.fake.lock();
        f.serve = vec!["77".into()];
        f.start = Start::Answers;
    }
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Fix, "{o:?}");
    assert!(
        o.text
            .contains("動いているが答えない (pid 77) → 起こし直す"),
        "{o:?}"
    );
    w.clear_actions();
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(w.actions(), vec!["status", "stop", "start"]);
}

#[test]
fn a_slow_serve_is_left_starting() {
    // cc-pages の serve は待ち受ける前に会話の記録を全部読む。待ちのうちに答えなくても、動いていれば · で、止めない
    let w = World::new("cc-pages-slow");
    w.released("0.1.0");
    w.fake.lock().start = Start::Slow;
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Info, "{o:?}");
    assert!(
        o.text.contains("serve: 起こした (pid 4242。30 秒のうちには答えなかった。待ち受ける前に会話の記録を読んでいる)"),
        "{o:?}"
    );
    // 起動中 (作られて間もない) の serve は、check も apply も止めない
    w.clear_actions();
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Info, "{o:?}");
    assert!(o.text.contains("serve: 起動中 (pid 4242。"), "{o:?}");
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Info, "{o:?}");
    assert_eq!(
        w.actions(),
        vec!["status", "status"],
        "起動中の serve を止めない"
    );
    // 答えるようになれば揃っている
    w.fake.lock().probe = "cc-pages";
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
}

#[test]
fn a_serve_of_the_previous_exe_is_restarted_later() {
    // 版上げの apply が serve を止められずに終わった: 次の apply は、置き場の exe より前に作られた serve を見て起こし直す
    let w = World::new("cc-pages-stale");
    w.released("0.1.0");
    w.run(APPLY, None);
    w.released("0.2.0");
    w.fake.lock().stop_fails = true;
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Failed, "{o:?}");
    assert!(o.text.contains("serve を止められない"), "{o:?}");
    assert_eq!(w.record()["version"], "0.2.0", "exe は置いた");
    // 前の serve (4242) は置き場の exe を書いたより前に作られた
    {
        let mut f = w.fake.lock();
        f.stop_fails = false;
        f.old = vec!["4242".into()];
    }
    w.clear_actions();
    let (o, _) = w.run(Mode::Check, None);
    assert_eq!(o.kind, Kind::Fix, "{o:?}");
    assert!(
        o.text.contains(
            "serve: 置いた exe より前に起こした serve (pid 4242) が動いている → 起こし直す"
        ),
        "{o:?}"
    );
    let (o, out) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
    assert_eq!(w.actions(), vec!["status", "status", "stop", "start"]);
    assert!(
        out.contains("置いた exe より前に起こした serve (pid 4242) が動いている"),
        "{out}"
    );
    // 起動中でも前の exe の serve なら起こし直す
    {
        let mut f = w.fake.lock();
        f.serve = vec!["5000".into()];
        f.young = vec!["5000".into()];
        f.old = vec!["5000".into()];
        f.probe = "none";
    }
    w.clear_actions();
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(w.actions(), vec!["status", "stop", "start"]);
}

#[test]
fn a_conflicting_config_leaves_the_serve_alone() {
    // config.toml が衝突している (手で書いた addr が違う) 間は、serve がどの port で待ち受けるか分からないので触らない
    let w = World::new("cc-pages-hold");
    w.released("0.1.0");
    w.run(APPLY, None);
    std::fs::create_dir_all(w.config().parent().unwrap()).unwrap();
    std::fs::write(w.config(), "addr = \"127.0.0.1:7801\"\n").unwrap();
    // serve は 7801 で待ち受け、7777 には答えない
    w.fake.lock().probe = "none";
    w.fake.lock().young.clear();
    w.clear_actions();
    let (o, _) = w.run(APPLY, None);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(
        o.text
            .contains("serve: config.toml が揃っていないので触らない"),
        "{o:?}"
    );
    assert!(
        !w.actions().iter().any(|a| a == "stop" || a == "start"),
        "{:?}",
        w.actions()
    );
    // bind 先だけを替えた addr (port は同じ) は知らせない
    std::fs::write(w.config(), "addr = \"0.0.0.0:7777\"\n").unwrap();
    let (o, _) = w.run(Mode::Check, None);
    assert!(
        o.text
            .contains("config.toml: 置かない (手で書いたものがあり、触らない)"),
        "{o:?}"
    );
}

#[test]
fn script_has_every_action() {
    for action in ["download", "expand", "status", "register", "stop", "start"] {
        assert!(SCRIPT.contains(&format!("'{action}' {{")), "{action}");
    }
    // 渡す値は env で読む (本文に値を埋めない)
    for env in [
        ENV_URL,
        ENV_OUT,
        ENV_ZIP,
        ENV_DEST,
        ENV_TASK_PATH,
        ENV_TASK_PREFIX,
        ENV_EXE,
        ENV_PORT,
        ENV_EXECUTE,
        ENV_ARGUMENTS,
        ENV_DESCRIPTION,
        ENV_WAIT,
    ] {
        assert!(SCRIPT.contains(&format!("$env:{env}")), "{env}");
    }
}

/// 本物の PowerShell で SCRIPT を流す (Windows の CI だけ。task を置いて消すので、手元の Windows では流さない)。試験は同じ process の
/// 別の thread で並んで流れるので、task の名前の頭は試験ごとに分ける (同じ頭だと、ほかの試験が置いた task を読む)
#[cfg(windows)]
mod real {
    use crate::process::{CommandSpec, RealSys, Sys};
    use crate::steps::cc_pages::*;
    use crate::testutil::TempDir;
    use std::io::{Read, Write};
    use std::path::PathBuf;

    fn shell() -> Option<PathBuf> {
        if std::env::var("CI").is_err() {
            return None;
        }
        RealSys
            .which("pwsh")
            .or_else(|| RealSys.which("powershell"))
    }

    fn run(spec: CommandSpec) -> (i32, Vec<String>) {
        let r = RealSys.run(&spec, &mut |_| {});
        (r.code().unwrap_or(-1), r.output)
    }

    #[test]
    fn status_reads_a_fake_server_and_no_task() {
        let Some(shell) = shell() else {
            return;
        };
        // cc-pages の一覧のように答える小さな server
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten().take(4) {
                let mut s = stream;
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf);
                let body = "<!doctype html><title>cc-pages</title>";
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let t = TempDir::new("cc-pages-real-status");
        let prefix = format!("cc-pages-serve-test-status-{}-", std::process::id());
        let (code, out) = run(ps(&shell, "status", 120)
            .env(ENV_TASK_PATH, TASK_PATH)
            .env(ENV_TASK_PREFIX, &prefix)
            .env(ENV_EXE, t.path().join("cc-pages.exe"))
            .env(ENV_PORT, port.to_string()));
        assert_eq!(code, 0, "{out:?}");
        let st = parse_status(&out);
        assert!(
            st.task_name.starts_with(&format!("{prefix}S-1-5-")),
            "{out:?}"
        );
        assert_eq!(st.task, TaskSeen::Absent, "{out:?}");
        assert!(st.serve.is_empty(), "{out:?}");
        assert_eq!(st.probe, Probe::CcPages, "{out:?}");
        assert_eq!(
            st.listen.as_ref().map(|(p, _)| p.clone()),
            Some(std::process::id().to_string()),
            "{out:?}"
        );
        // 何も待ち受けていない port は none
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let free_port = free.local_addr().unwrap().port();
        drop(free);
        let (code, out) = run(ps(&shell, "status", 120)
            .env(ENV_TASK_PATH, TASK_PATH)
            .env(ENV_TASK_PREFIX, &prefix)
            .env(ENV_EXE, t.path().join("cc-pages.exe"))
            .env(ENV_PORT, free_port.to_string()));
        assert_eq!(code, 0, "{out:?}");
        assert_eq!(parse_status(&out).probe, Probe::None, "{out:?}");
        // serve の process が無ければ stop は何もせずに 0
        let (code, out) = run(ps(&shell, "stop", 120).env(ENV_EXE, t.path().join("cc-pages.exe")));
        assert_eq!((code, out), (0, Vec::<String>::new()));
    }

    #[test]
    fn registered_task_reads_back_in_the_wanted_shape() {
        let Some(shell) = shell() else {
            return;
        };
        let t = TempDir::new("cc-pages-real-task");
        let exe = t.path().join("cc-pages.exe");
        let prefix = format!("cc-pages-serve-test-task-{}-", std::process::id());
        let execute = conhost(&RealSys);
        let arguments = task_arguments(&exe).unwrap();
        let (code, out) = run(ps(&shell, "register", 120)
            .env(ENV_TASK_PATH, TASK_PATH)
            .env(ENV_TASK_PREFIX, &prefix)
            .env(ENV_EXECUTE, &execute)
            .env(ENV_ARGUMENTS, &arguments)
            .env(ENV_DESCRIPTION, TASK_DESCRIPTION));
        let name = out
            .iter()
            .find_map(|l| l.strip_prefix("task.name="))
            .map(str::to_string);
        let read = run(ps(&shell, "status", 120)
            .env(ENV_TASK_PATH, TASK_PATH)
            .env(ENV_TASK_PREFIX, &prefix)
            .env(ENV_EXE, &exe)
            .env(ENV_PORT, "1"));
        // 消してから比べる (落ちても task を残さない)
        if let Some(name) = &name {
            let _ = run(CommandSpec::new(&shell)
                .arg("-NoProfile")
                .arg("-NonInteractive")
                .arg("-Command")
                .arg("Unregister-ScheduledTask -TaskPath '\\' -TaskName $env:DOTFILES_CC_PAGES_TEST_TASK -Confirm:$false")
                .env("DOTFILES_CC_PAGES_TEST_TASK", name));
        }
        assert_eq!(code, 0, "{out:?}");
        assert_eq!(read.0, 0, "{:?}", read.1);
        let st = parse_status(&read.1);
        let TaskSeen::Present(have) = &st.task else {
            panic!("{:?}", read.1);
        };
        let want = want_task(&execute.to_string_lossy(), &arguments);
        assert_eq!(task_diff(have, &want), Vec::<String>::new(), "{have:?}");
    }

    #[test]
    fn expands_a_zip() {
        let Some(shell) = shell() else {
            return;
        };
        let t = TempDir::new("cc-pages-real-expand");
        let src = t.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join(exe_name()), "x").unwrap();
        let zip = t.path().join("cc-pages-windows-amd64.zip");
        let (code, out) = run(CommandSpec::new(&shell)
            .arg("-NoProfile")
            .arg("-NonInteractive")
            .arg("-Command")
            .arg("Compress-Archive -Path (Join-Path $env:DOTFILES_CC_PAGES_SRC '*') -DestinationPath $env:DOTFILES_CC_PAGES_ZIP")
            .env("DOTFILES_CC_PAGES_SRC", &src)
            .env(ENV_ZIP, &zip)
            .env_remove("PSModulePath"));
        assert_eq!(code, 0, "{out:?}");
        let dest = t.path().join("x");
        let (code, out) = run(ps(&shell, "expand", 120)
            .env(ENV_ZIP, &zip)
            .env(ENV_DEST, &dest));
        assert_eq!(code, 0, "{out:?}");
        assert_eq!(std::fs::read_to_string(dest.join(exe_name())).unwrap(), "x");
    }
}
