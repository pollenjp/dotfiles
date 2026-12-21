//! `pjp hub panel` の単体のテスト。hc・herdr-app・pwsh を偽物にし、panel.json と控えは一時ディレクトリに書く。

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use pjp_core::process::Output;
use serde_json::{Value, json};

use super::*;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// テストごとの一時ディレクトリ (Drop で消す)。
struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Tmp {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "pjp-hc-hub-panel-{}-{n}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ok(stdout: &str) -> Output {
    Output {
        code: Some(0),
        stdout: stdout.to_owned(),
        stderr: String::new(),
        timed_out: false,
    }
}

fn app_error(message: &str) -> Output {
    Output {
        code: Some(1),
        stdout: json!({"error": message}).to_string(),
        stderr: String::new(),
        timed_out: false,
    }
}

fn failed(code: i32, stderr: &str) -> Output {
    Output {
        code: Some(code),
        stdout: String::new(),
        stderr: stderr.to_owned(),
        timed_out: false,
    }
}

const T: &str = "t9";
/// 偽の pjp-mark (正本を出す道具)。
const MARK: &str = "/fake/bin/pjp-mark";
/// 偽の cc-pages の会話のトップ。
const URL: &str = "http://127.0.0.1:7000/s/s1/";
const TP: &str = "pterm";
const NEW: &str = "pnew";
const SP: &str = "sp1";
const TB: &str = "tb1";

/// 偽の外の場面。
struct Fake {
    tmp: Tmp,
    present: HashSet<&'static str>,
    env: HashMap<String, String>,
    /// herdr-app の home (None は分からない)。
    app_home: Option<PathBuf>,
    labels: RefCell<Value>,
    ls: Value,
    /// doc herdr-app の中身 (None は doc.get が断る)。
    doc: Option<Value>,
    /// herdr-app status の答えの列 (最後の 1 つは繰り返す)。
    status: RefCell<VecDeque<Value>>,
    split: Output,
    /// pane.swap があと何回落ちるか。
    swap_fails: Cell<u32>,
    focus_fails: bool,
    /// pane.close の答え (ペインの ID → 答え。無い ID は ok)。
    close: HashMap<String, Output>,
    label_fails: bool,
    pwsh: String,
    /// このマシンが Windows か (Windows のハブだけが pwsh 7.3 以降を要る)。
    windows: bool,
    /// orca tab list の答えの result (Orca の open の試験)。
    tabs: RefCell<Value>,
    /// 偽の pjp-mark が会話のトップの URL を出すか (cc-pages へ出せるか)。
    url: bool,
    clock: Cell<i64>,
    slept: RefCell<Vec<Duration>>,
    calls: RefCell<Vec<Vec<String>>>,
    /// 打ったコマンドの program と今のフォルダ (打った順。None は道具の今のフォルダを受け継ぐ)。
    cwds: RefCell<Vec<(String, Option<PathBuf>)>>,
}

impl Fake {
    /// ハブの tab (sp1/tb1) にこの端末 (t9・ペイン pterm) だけがあり、ユーザーがその tab を見ていて、キーボードは端末にある。
    /// split はキーボードを新しいペイン (pnew) へ動かす。
    fn new(name: &str) -> Fake {
        let tmp = Tmp::new(name);
        let home = tmp.0.join("herdr-app");
        let main = pjp_core::herdr::panel_mod_main(&home);
        std::fs::create_dir_all(main.parent().unwrap()).unwrap();
        std::fs::write(
            &main,
            "// pjp-hub-panel\n// チケット・進み具合・PR の木 (type: \"work\")\nimport { View } from \"gpui-kit\";\n",
        )
        .unwrap();
        Fake {
            present: ["hc", "herdr-app", "pwsh"].into_iter().collect(),
            env: HashMap::from([("HC_TERMINAL_ID".to_owned(), T.to_owned())]),
            app_home: Some(home),
            labels: RefCell::new(json!({"herdr.space": SP, "herdr.tab": TB, "pjp.role": "hub"})),
            ls: json!({"spaces": [
                {"id": "sp0", "name": "other", "tabs": [{"id": "tb0", "terminals": [{"terminal": "t1", "pane": "p1"}]}]},
                {"id": SP, "name": "ABC-7 panel を開く", "tabs": [
                    {"id": TB, "terminals": [{"terminal": T, "pane": TP, "sub_agents": ["t10"]}]}
                ]}
            ], "recent": []}),
            doc: Some(doc_with(vec![])),
            status: RefCell::new(VecDeque::from([
                json!({"space": SP, "tab": TB, "focused_pane": TP, "errors": []}),
                json!({"space": SP, "tab": TB, "focused_pane": NEW, "errors": []}),
                json!({"space": SP, "tab": TB, "focused_pane": TP, "errors": []}),
            ])),
            split: ok(&json!({"pane": NEW}).to_string()),
            swap_fails: Cell::new(0),
            focus_fails: false,
            close: HashMap::new(),
            label_fails: false,
            pwsh: "PowerShell 7.5.2\n".to_owned(),
            windows: false,
            tabs: RefCell::new(json!({"tabs": []})),
            url: true,
            clock: Cell::new(0),
            slept: RefCell::new(Vec::new()),
            calls: RefCell::new(Vec::new()),
            cwds: RefCell::new(Vec::new()),
            tmp,
        }
    }

    fn files(&self) -> Files {
        Files::at(&self.tmp.0.join("scratchpad"))
    }

    fn ctx(&self) -> Ctx {
        Ctx {
            terminal: T.to_owned(),
            app_home: self.app_home.clone().unwrap(),
        }
    }

    fn statuses(self, list: Vec<Value>) -> Fake {
        *self.status.borrow_mut() = list.into();
        self
    }

    fn lines(&self) -> Vec<String> {
        self.calls.borrow().iter().map(|c| c.join(" ")).collect()
    }

    /// `herdr-app do <command>` に渡した JSON (打った順)。
    fn did(&self, command: &str) -> Vec<Value> {
        self.calls
            .borrow()
            .iter()
            .filter(|c| c.len() == 4 && c[0] == "herdr-app" && c[1] == "do" && c[2] == command)
            .map(|c| serde_json::from_str(&c[3]).unwrap())
            .collect()
    }

    /// `herdr-app do pane.close --pane <ID>` で閉じた ID (打った順)。
    fn closed(&self) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .filter(|c| {
                c.len() == 5 && c[0] == "herdr-app" && c[2] == "pane.close" && c[3] == "--pane"
            })
            .map(|c| c[4].clone())
            .collect()
    }

    fn label_calls(&self) -> Vec<String> {
        self.lines()
            .into_iter()
            .filter(|l| l.starts_with("hc label"))
            .collect()
    }

    fn respond(&self, argv: &[String]) -> Output {
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        match a.as_slice() {
            ["hc", "get", id, "--json"] => {
                ok(&json!({"address": id, "labels": *self.labels.borrow()}).to_string())
            }
            ["hc", "label", _, pair, "--json"] => {
                if self.label_fails {
                    return failed(1, r#"{"error":{"kind":"internal","message":"boom"}}"#);
                }
                let (k, v) = pair.split_once('=').unwrap();
                self.labels.borrow_mut()[k] = json!(v);
                ok("{}")
            }
            ["hc", "connect", line] => {
                let req: Value = serde_json::from_str(line).unwrap();
                assert_eq!(req["method"], "doc.get");
                assert_eq!(req["params"], json!({"name": "herdr-app"}));
                match &self.doc {
                    Some(v) => ok(
                        &json!({"id": 1, "jsonrpc": "2.0", "result": {"value": v, "version": 5}})
                            .to_string(),
                    ),
                    None => ok(
                        r#"{"id":1,"jsonrpc":"2.0","error":{"code":-32000,"message":"core is busy"}}"#,
                    ),
                }
            }
            ["herdr-app", "ls"] => ok(&serde_json::to_string_pretty(&self.ls).unwrap()),
            ["herdr-app", "status"] => {
                let mut q = self.status.borrow_mut();
                let v = if q.len() > 1 {
                    q.pop_front().unwrap()
                } else {
                    q.front().cloned().unwrap_or(Value::Null)
                };
                ok(&serde_json::to_string_pretty(&v).unwrap())
            }
            ["herdr-app", "do", "pane.split", _] => self.split.clone(),
            ["herdr-app", "do", "pane.swap", _] => {
                if self.swap_fails.get() > 0 {
                    self.swap_fails.set(self.swap_fails.get() - 1);
                    app_error("no pane")
                } else {
                    ok(r#"{ "ok": true }"#)
                }
            }
            ["herdr-app", "do", "pane.focus", _] => {
                if self.focus_fails {
                    app_error("no such pane")
                } else {
                    ok(r#"{ "ok": true }"#)
                }
            }
            ["herdr-app", "do", "pane.close", "--pane", id] => self
                .close
                .get(*id)
                .cloned()
                .unwrap_or_else(|| ok(r#"{ "ok": true }"#)),
            ["pwsh", "--version"] => ok(&self.pwsh),
            ["/fake/bin/orca", "worktree", "current", "--json"] => {
                ok(&json!({"ok": true, "result":
                {"worktree": {"id": "r0::/w/hub", "displayName": "ABC-9 Orca の主題"}}})
                .to_string())
            }
            [
                "/fake/bin/orca",
                "tab",
                "create",
                "--url",
                url,
                "--split",
                "right",
                "--json",
            ] => {
                assert_eq!(*url, URL);
                ok(&json!({"ok": true, "result": {"browserPageId": "page-1"}}).to_string())
            }
            ["/fake/bin/orca", "tab", "list", "--json"] => {
                ok(&json!({"ok": true, "result": *self.tabs.borrow()}).to_string())
            }
            // 正本を出す道具 (pjp mark panel): 本物と同じく写しを書き、最後の行に会話のトップの URL
            [MARK, "panel", source, "--no-label"] => {
                let source = Path::new(source);
                let copy = pjp_core::herdr::panel_copy_of(source);
                match std::fs::read(source) {
                    Ok(b) if serde_json::from_slice::<Value>(&b).is_ok() => {
                        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
                        std::fs::write(&copy, b).unwrap();
                        if self.url {
                            ok(&format!(
                                "herdr-app: {} に写した (図 0)\ncc-pages: 出した (session s1)\n{URL}\n",
                                copy.display()
                            ))
                        } else {
                            Output {
                                code: Some(0),
                                stdout: String::new(),
                                stderr: "note: cc-pages が PATH に無い。cc-pages には出さない\n"
                                    .to_owned(),
                                timed_out: false,
                            }
                        }
                    }
                    _ => Output {
                        code: Some(1),
                        stdout: "誤り (全体): JSON として読めない\n出さない: …\n".to_owned(),
                        stderr: String::new(),
                        timed_out: false,
                    },
                }
            }
            _ => failed(127, &format!("偽物が知らないコマンド: {}", a.join(" "))),
        }
    }
}

/// doc herdr-app: sp1/tb1 の木に、この端末のペインと `extra` の block を並べる。
fn doc_with(extra: Vec<Value>) -> Value {
    let mut children = vec![
        json!({"type": "block", "id": TP, "content": {"terminal": T}, "size": {"weight": 0.5}}),
    ];
    children.extend(extra);
    json!({"spaces": [
        {"id": "sp0", "name": "", "folder": "/x", "tabs": [{"id": "tb0", "name": "", "root": {"type": "row", "id": "tb0", "children": [
            {"type": "block", "id": "p1", "content": {"terminal": "t1"}}
        ]}}]},
        {"id": SP, "name": "", "folder": "/h", "tabs": [{"id": TB, "name": "", "root": {"type": "row", "id": TB, "children": children}}]}
    ]})
}

fn panel_block(id: &str, role: &str, file: &str, terminal: &str) -> Value {
    json!({"type": "block", "id": id, "size": {"weight": 0.5},
           "content": {"mod": "pjp-hub-panel", "props": {"file": file, "terminal": terminal, "role": role}}})
}

impl hello::Runner for Fake {
    fn which(&self, name: &str) -> Option<PathBuf> {
        self.present
            .contains(name)
            .then(|| PathBuf::from(format!("/fake/bin/{name}")))
    }

    fn run(&self, cmd: &Cmd) -> Result<Output> {
        let mut argv = vec![cmd.program().to_string_lossy().into_owned()];
        argv.extend(
            cmd.get_args()
                .iter()
                .map(|a| a.to_string_lossy().into_owned()),
        );
        if let Some(input) = cmd.get_stdin() {
            argv.push(String::from_utf8_lossy(input).into_owned());
        }
        self.calls.borrow_mut().push(argv.clone());
        self.cwds
            .borrow_mut()
            .push((argv[0].clone(), cmd.get_cwd().map(Path::to_path_buf)));
        Ok(self.respond(&argv))
    }

    fn env(&self, key: &str) -> Option<String> {
        self.env.get(key).cloned()
    }

    fn windows(&self) -> bool {
        self.windows
    }

    fn extras(&self) -> bool {
        false
    }

    fn herdr_app_home(&self) -> Option<PathBuf> {
        self.app_home.clone()
    }
}

impl Runner for Fake {
    fn cwd(&self) -> Result<PathBuf> {
        Ok(self.tmp.0.clone())
    }

    fn now(&self) -> Result<Timestamp> {
        // 2026-11-16T10:05:00+09:00 から、待った分だけ進む
        Ok(Timestamp {
            secs: 1_794_791_100 + self.clock.get(),
            nanos: 0,
        })
    }

    fn sleep(&self, d: Duration) {
        self.slept.borrow_mut().push(d);
        self.clock
            .set(self.clock.get() + i64::try_from(d.as_millis().div_ceil(1000)).unwrap());
    }

    fn sibling(&self, tool: &str) -> PathBuf {
        PathBuf::from(format!("/fake/bin/pjp-{tool}"))
    }
}

/// 偽のハブ (hc なら herdr-app と hc のハブ、ほかは旧 herdr のハブ)。
fn hub(hc: bool) -> Hub {
    hub_of(hc.then_some("pjp-hc-hub"))
}

/// `pjp.hub.skill` が `skill` の偽のハブ。
fn hub_of(skill: Option<&str>) -> Hub {
    Hub {
        root: PathBuf::from("hub-root"),
        top: PathBuf::from("hub-root"),
        worktree: true,
        skill: skill.map(str::to_owned),
    }
}

fn run_open(f: &Fake, dry_run: bool) -> (u8, String) {
    let mut out = Vec::new();
    let code = open(f, &f.ctx(), &f.files(), dry_run, &mut out).unwrap();
    (code, String::from_utf8(out).unwrap())
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn pwsh_version_reads_major_and_minor() {
    assert_eq!(pwsh_version("PowerShell 7.5.2\n"), Some((7, 5)));
    assert_eq!(pwsh_version("PowerShell 7.3.0-preview.8"), Some((7, 3)));
    assert_eq!(pwsh_version("PowerShell 7.2.24"), Some((7, 2)));
    assert_eq!(pwsh_version("pwsh"), None);
    assert_eq!(pwsh_version(""), None);
}

#[test]
fn locate_finds_the_terminal_pane_in_ls() {
    let f = Fake::new("locate");
    let p = locate(&f.ls, T).unwrap();
    assert_eq!(
        p,
        Place {
            pane: TP.to_owned(),
            space: SP.to_owned(),
            tab: TB.to_owned(),
            space_name: "ABC-7 panel を開く".to_owned(),
        }
    );
    // sub-agent はペインを持たない。別のマシンの住所も、字が違えば当たらない
    assert_eq!(locate(&f.ls, "t10"), None);
    assert_eq!(locate(&f.ls, "vps/t9"), None);
    assert_eq!(locate(&json!({}), T), None);
}

#[test]
fn read_doc_finds_this_terminals_panel_panes() {
    let file = "/s/hub-panel/panel.json";
    let doc = doc_with(vec![json!({"type": "column", "id": "c1", "children": [
        panel_block("psum", "summary", file, T),
        panel_block("pq", "questions", file, T),
        // ほかの端末の panel・写しの mod・端末の block は数えない
        panel_block("pother", "summary", file, "t1"),
        {"type": "block", "id": "pcopy", "content": {"mod": "pjp-hub-panel-try", "props": {"file": file, "terminal": T, "role": "summary"}}},
        {"type": "block", "id": "pt", "content": {"terminal": "t12"}}
    ]})]);
    let v = read_doc(&doc, T, TP);
    assert!(v.has_terminal);
    assert_eq!(
        v.panes,
        vec![
            PanelPane {
                id: "psum".to_owned(),
                role: "summary".to_owned(),
                file: file.to_owned()
            },
            PanelPane {
                id: "pq".to_owned(),
                role: "questions".to_owned(),
                file: file.to_owned()
            },
        ]
    );
    // ペインの id が違えば、この端末のペインは無いとみる (doc を当てにしない)
    assert!(!read_doc(&doc, T, "pelse").has_terminal);
}

#[test]
fn mod_knows_work_reads_only_the_head_comment() {
    assert!(mod_knows_work("// type: \"work\"\nimport x from \"y\";\n"));
    assert!(!mod_knows_work(
        "// flow だけ\nimport x from \"y\";\n// type: \"work\"\n"
    ));
    assert!(!mod_knows_work("import x from \"y\";\n"));
}

#[test]
fn initial_panel_has_the_tree_with_this_conversation() {
    let v = initial_panel("ABC-7 panel を開く", Some("ABC-7"), true, "11/16 10:05");
    assert_eq!(
        v,
        json!({"version": 1, "title": "ABC-7 panel を開く", "updated": "11/16 10:05", "sections": [
            {"type": "work", "id": "work", "title": "チケット・進み具合・PR",
             "rows": [{"id": "ABC-7", "title": "panel を開く", "who": "ハブ"}]}
        ]})
    );
    // チケットの無いハブ: 行に id を書かない
    let v = initial_panel("hub-a", None, true, "11/16 10:05");
    assert_eq!(
        v["sections"][0]["rows"][0],
        json!({"title": "hub-a", "who": "ハブ"})
    );
    // 名前が無い: title はチケット、行は「この会話」
    let v = initial_panel(" ", Some("ABC-7"), true, "x");
    assert_eq!(v["title"], "ABC-7");
    assert_eq!(v["sections"][0]["rows"][0]["title"], "この会話");
    assert_eq!(initial_panel("", None, true, "x")["title"], "ハブ");
    // 名前の頭がチケットの ID でなければ、名前のまま
    assert_eq!(
        initial_panel("ABC-77 x", Some("ABC-7"), true, "x")["sections"][0]["rows"][0]["title"],
        "ABC-77 x"
    );
    // 進み具合の木を知らない mod: PR とチケットの一覧の節
    let v = initial_panel("ABC-7 panel を開く", Some("ABC-7"), false, "x");
    assert_eq!(
        v["sections"],
        json!([
            {"type": "prs", "id": "prs", "title": "PR", "rows": []},
            {"type": "tickets", "id": "tickets", "title": "チケット", "rows": [{"id": "ABC-7", "title": "panel を開く", "note": "ハブ"}]}
        ])
    );
    let v = initial_panel("hub-a", None, false, "x");
    assert_eq!(v["sections"].as_array().unwrap().len(), 1);
}

#[test]
fn prepare_skips_where_the_panel_is_not_used() {
    let skip = |f: &Fake, hub: Option<&Hub>| match prepare(f, hub) {
        Prep::Skip(why) => why,
        Prep::Ready(_) => panic!("Skip でない"),
    };
    let mut f = Fake::new("prepare");
    assert!(matches!(prepare(&f, Some(&hub(true))), Prep::Ready(c) if c.terminal == T));
    assert!(skip(&f, None).contains("ハブの外"));
    assert!(skip(&f, Some(&hub(false))).contains("旧 herdr"));
    // Windows のハブは pwsh 7.3 以降が要る。Linux・macOS のハブは panel の手を Bash で打つので、pwsh を見ない
    f.windows = true;
    f.pwsh = "PowerShell 7.2.24\n".to_owned();
    assert!(
        skip(&f, Some(&hub(true))).contains("pwsh が 7.2"),
        "{}",
        skip(&f, Some(&hub(true)))
    );
    f.pwsh = "PowerShell 7.5.2\n".to_owned();
    f.present.remove("pwsh");
    assert!(skip(&f, Some(&hub(true))).contains("pwsh (PowerShell 7.3 以降) が PATH に無い"));
    f.windows = false;
    assert!(
        matches!(prepare(&f, Some(&hub(true))), Prep::Ready(_)),
        "pwsh の無い Linux のハブ"
    );
    f.pwsh = "PowerShell 7.2.24\n".to_owned();
    f.present.insert("pwsh");
    assert!(
        matches!(prepare(&f, Some(&hub(true))), Prep::Ready(_)),
        "pwsh の古い Linux のハブ"
    );
    f.pwsh = "PowerShell 7.5.2\n".to_owned();
    f.present.remove("herdr-app");
    assert!(skip(&f, Some(&hub(true))).contains("herdr-app が PATH に無い"));
    f.present.insert("herdr-app");
    f.present.remove("hc");
    assert!(skip(&f, Some(&hub(true))).contains("hc が PATH に無い"));
    f.present.insert("hc");
    let real = f.app_home.take();
    f.app_home = Some(f.tmp.0.join("no-herdr-app"));
    assert!(skip(&f, Some(&hub(true))).contains("mod pjp-hub-panel の無いハブ"));
    f.app_home = real;
    f.env.remove("HC_TERMINAL_ID");
    assert!(skip(&f, Some(&hub(true))).contains("hc の端末の外"));
    f.env
        .insert("T3CODE_THREAD_ID".to_owned(), "th1".to_owned());
    assert!(skip(&f, Some(&hub(true))).contains("T3 Code の会話"));
}

#[test]
fn opens_on_the_left_of_the_terminal_and_records_it() {
    let f = Fake::new("open");
    let files = f.files();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    let panel = files.panel.to_string_lossy().into_owned();
    let app = files.app.to_string_lossy().into_owned();
    // 割る: この端末のペインを右に、role summary で。ペインは写しを読む
    assert_eq!(
        f.did("pane.split"),
        vec![
            json!({"direction": "right", "pane": TP, "mod": "pjp-hub-panel",
                    "props": {"file": app, "terminal": T, "role": "summary"}})
        ]
    );
    // キーボードが新しいペインへ動いたので端末へ戻し、まとめを端末の左へ
    assert_eq!(f.did("pane.focus"), vec![json!({"pane": TP})]);
    assert_eq!(f.did("pane.swap"), vec![json!({"pane": NEW, "target": TP})]);
    // 割る前に正本と写し (と写しのフォルダ) がある (panel は開いたときに写しのフォルダを見張り始める)
    let v = read(&files.panel);
    assert_eq!(v["title"], "ABC-7 panel を開く");
    assert_eq!(v["updated"], "11/16 10:05");
    assert_eq!(v["sections"][0]["type"], "work");
    assert_eq!(read(&files.app), v);
    assert_eq!(
        read(&files.panes),
        json!({"file": app, "source": panel, "terminal": T, "terminalPane": TP, "summary": NEW, "questions": null})
    );
    assert_eq!(
        f.label_calls(),
        vec![format!("hc label {T} pjp.panel={panel} --json")]
    );
    // 打つ順: 読む (端末・ls・doc) → 正本を出す → 割る前の画面 → 割る → 割った後の画面 → 戻す → 入れ替え → label → 終わりの画面
    let order: Vec<String> = f
        .lines()
        .into_iter()
        .map(|l| l.split(" {").next().unwrap().to_owned())
        .collect();
    assert_eq!(
        order,
        vec![
            format!("hc get {T} --json"),
            "herdr-app ls".to_owned(),
            "hc connect".to_owned(),
            format!("{MARK} panel {panel} --no-label"),
            "herdr-app status".to_owned(),
            "herdr-app do pane.split".to_owned(),
            "herdr-app status".to_owned(),
            "herdr-app do pane.focus".to_owned(),
            "herdr-app do pane.swap".to_owned(),
            format!("hc label {T} pjp.panel={panel} --json"),
            "herdr-app status".to_owned(),
        ]
    );
    assert!(
        out.contains(&format!(
            "panel のまとめを開いた: ペイン {NEW} (端末のペイン {TP} の左)"
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!(
            "返答にも 1 行で書く: まとめ {NEW} · file {app} · 正本 {panel} · terminal {T} · 端末のペイン {TP}"
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!("会話のトップ (cc-pages): {URL}")),
        "{out}"
    );
    assert!(!out.contains("!!"), "{out}");
    assert!(!out.contains("見ていない tab"), "{out}");
}

#[test]
fn split_in_an_unseen_tab_asks_for_refocus_and_does_not_focus() {
    // ユーザーは別の space を見ている。split は画面もキーボードも動かさない
    let other = json!({"space": "sp0", "tab": "tb0", "focused_pane": "p1"});
    let f = Fake::new("unseen").statuses(vec![other]);
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(
        f.did("pane.focus").is_empty(),
        "見ていない tab に focus を打った"
    );
    assert_eq!(f.did("pane.swap").len(), 1);
    assert!(
        out.contains(&format!(
            "見ていない tab で割った ({NEW})。ユーザーが来たとき、キーボードは panel のペインに残る。裏で流す (run_in_background): pjp hub panel refocus --scratchpad '{}'",
            f.files().scratchpad.display()
        )),
        "{out}"
    );
    assert!(!out.contains("!!"), "{out}");
}

#[test]
fn already_open_with_the_same_file_fills_only_the_gaps() {
    let mut f = Fake::new("same");
    let files = f.files();
    let panel = files.panel.to_string_lossy().into_owned();
    let app = files.app.to_string_lossy().into_owned();
    f.doc = Some(doc_with(vec![
        panel_block("psum", "summary", &app, T),
        panel_block("pq", "questions", &app, T),
    ]));
    std::fs::create_dir_all(&files.dir).unwrap();
    std::fs::write(&files.panel, "{\"version\": 1, \"sections\": []}\n").unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(f.did("pane.split").is_empty(), "開いているのに割った");
    assert!(
        out.contains("panel のまとめはもう開いている (ペイン psum"),
        "{out}"
    );
    // 控えと label の欠けを埋める (正本は書き換えない)。写しと cc-pages は今の正本にそろえる
    assert_eq!(
        read(&files.panes),
        json!({"file": app, "source": panel, "terminal": T, "terminalPane": TP, "summary": "psum", "questions": "pq"})
    );
    assert_eq!(
        f.label_calls(),
        vec![format!("hc label {T} pjp.panel={panel} --json")]
    );
    assert_eq!(read(&files.panel), json!({"version": 1, "sections": []}));
    assert!(
        f.lines()
            .contains(&format!("{MARK} panel {panel} --no-label")),
        "{:?}",
        f.lines()
    );
    // 打ち直すと、もう何も書かない
    let before = f.lines().len();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    let again: Vec<String> = f.lines()[before..].to_vec();
    assert!(
        again
            .iter()
            .all(|l| !l.starts_with("hc label") && !l.contains("pane.")),
        "{again:?}"
    );
}

/// hc と herdr-app は、どの手もホームを今のフォルダにして打つ (自動で起きる core に、ハブの worktree を受け継がせない)
#[test]
fn hc_and_herdr_app_start_in_home() {
    let f = Fake::new("home-cwd");
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    let home = pjp_core::paths::home_dir().ok().filter(|h| h.is_dir());
    let cwds = f.cwds.borrow();
    let clients: Vec<_> = cwds
        .iter()
        .filter(|(program, _)| program == "hc" || program == "herdr-app")
        .collect();
    assert!(
        clients.iter().any(|(p, _)| p == "hc") && clients.iter().any(|(p, _)| p == "herdr-app"),
        "{cwds:?}"
    );
    assert!(
        clients.iter().all(|(_, c)| c.as_deref() == home.as_deref()),
        "{cwds:?}"
    );
}

#[test]
fn open_with_another_file_stops_without_splitting() {
    let mut f = Fake::new("other");
    f.doc = Some(doc_with(vec![panel_block(
        "pold",
        "summary",
        "/old/hub-panel/panel.json",
        T,
    )]));
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(f.did("pane.split").is_empty());
    assert!(f.label_calls().is_empty());
    assert!(
        out.contains("別の panel.json (/old/hub-panel/panel.json) で開いている (ペイン pold)"),
        "{out}"
    );
    assert!(out.contains("開き直す・置き場所を移す"), "{out}");
}

#[test]
fn unreadable_doc_with_a_record_does_not_split() {
    let mut f = Fake::new("unknown");
    let files = f.files();
    let panel = files.panel.to_string_lossy().into_owned();
    f.doc = None;
    std::fs::create_dir_all(&files.scratchpad).unwrap();
    std::fs::write(
        &files.panes,
        json!({"file": panel, "terminal": T, "terminalPane": TP, "summary": "psum", "questions": null}).to_string(),
    )
    .unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(f.did("pane.split").is_empty(), "確かめられないのに割った");
    assert!(
        out.contains("生きているかは確かめられない (doc.get が断った: core is busy)"),
        "{out}"
    );
    // 控えがこの panel.json を指すので、label の欠けだけを埋める
    assert_eq!(
        f.label_calls(),
        vec![format!("hc label {T} pjp.panel={panel} --json")]
    );
}

#[test]
fn doc_without_this_terminal_and_no_record_opens() {
    let mut f = Fake::new("no-terminal");
    f.doc = Some(json!({"spaces": []}));
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(
        out.contains("note: まとめが開いているかを doc で確かめられない"),
        "{out}"
    );
    assert_eq!(f.did("pane.split").len(), 1);
}

#[test]
fn stale_record_waits_for_the_doc_once_then_opens() {
    let f = Fake::new("stale");
    let files = f.files();
    std::fs::create_dir_all(&files.scratchpad).unwrap();
    std::fs::write(
        &files.panes,
        json!({"summary": "pgone", "closing": ["px"]}).to_string(),
    )
    .unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(
        *f.slept.borrow(),
        vec![DOC_LAG],
        "doc を読み直す前に 1 回だけ待つ"
    );
    assert_eq!(
        f.lines()
            .iter()
            .filter(|l| l.starts_with("hc connect"))
            .count(),
        2
    );
    assert!(
        out.contains("note: 控えのまとめ (pgone) はもう無い。開き直す"),
        "{out}"
    );
    // 控えのほかの欄は残す
    let rec = read(&files.panes);
    assert_eq!(rec["summary"], NEW);
    assert_eq!(rec["closing"], json!(["px"]));
}

#[test]
fn split_failure_writes_no_record_or_label() {
    let mut f = Fake::new("split-fail");
    f.split = app_error("no pane \"pterm\"");
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(
        out.contains("まとめのペインを開けない (herdr-app do pane.split: no pane \"pterm\")"),
        "{out}"
    );
    assert!(!f.files().panes.exists());
    assert!(f.label_calls().is_empty());
    assert!(f.did("pane.swap").is_empty());
}

#[test]
fn swap_is_retried_once_then_left_on_the_right() {
    let f = Fake::new("swap");
    f.swap_fails.set(1);
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(f.did("pane.swap").len(), 2);
    assert!(!out.contains("!!"), "{out}");

    let f = Fake::new("swap2");
    f.swap_fails.set(2);
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(f.did("pane.swap").len(), 2, "2 回で止める");
    assert!(out.contains("!!  まとめを端末の左へ移せない"), "{out}");
    assert_eq!(
        read(&f.files().panes)["summary"],
        NEW,
        "開いたので控えは書く"
    );
}

#[test]
fn focus_back_falls_back_to_the_terminal_once() {
    let mut f = Fake::new("focus");
    f.focus_fails = true;
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(
        f.did("pane.focus"),
        vec![json!({"pane": TP}), json!({"terminal": T})]
    );
    assert!(out.contains("!!  キーボードを pterm へ戻せない"), "{out}");
}

#[test]
fn label_failure_is_a_failure_after_opening() {
    let mut f = Fake::new("label");
    f.label_fails = true;
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(out.contains("panel のまとめを開いた"), "{out}");
    assert!(out.contains("!!  label pjp.panel を付けられない"), "{out}");
    assert!(f.files().panes.exists());
}

#[test]
fn existing_panel_json_is_kept_and_a_broken_one_is_flagged() {
    let f = Fake::new("keep");
    let files = f.files();
    std::fs::create_dir_all(&files.dir).unwrap();
    std::fs::write(
        &files.panel,
        "{\"version\": 1, \"title\": \"前の\", \"sections\": []}",
    )
    .unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(read(&files.panel)["title"], "前の");
    assert!(!out.contains("初めの中身を書いた"), "{out}");

    // 壊れた正本は写しにならないので、ペインを開かない (写しが無いと mod は見張れない)。会話が直して push してから開き直す
    let f = Fake::new("broken");
    let files = f.files();
    std::fs::create_dir_all(&files.dir).unwrap();
    std::fs::write(&files.panel, "{\"text\": \"a\nb\"}").unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(out.contains("を JSON として読めない"), "{out}");
    assert!(
        out.contains("が無いので、まとめのペインを開かない"),
        "{out}"
    );
    assert!(f.did("pane.split").is_empty());
    assert!(f.label_calls().is_empty());
    assert_eq!(
        std::fs::read_to_string(&files.panel).unwrap(),
        "{\"text\": \"a\nb\"}"
    );
}

#[test]
fn old_mod_gets_the_list_sections() {
    let f = Fake::new("old-mod");
    std::fs::write(
        pjp_core::herdr::panel_mod_main(f.app_home.as_ref().unwrap()),
        "// 進み具合 (type \"flow\")\nimport { View } from \"gpui-kit\";\n",
    )
    .unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    let v = read(&f.files().panel);
    assert_eq!(v["sections"][0]["type"], "prs");
    assert_eq!(
        v["sections"].as_array().unwrap().len(),
        1,
        "チケットが無ければ prs だけ"
    );
}

#[test]
fn ticket_label_goes_into_the_tree_row() {
    let f = Fake::new("ticket");
    f.labels.borrow_mut()["pjp.ticket"] = json!("ABC-7");
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(
        read(&f.files().panel)["sections"][0]["rows"][0],
        json!({"id": "ABC-7", "title": "panel を開く", "who": "ハブ"})
    );
}

#[test]
fn dry_run_reads_but_writes_and_splits_nothing() {
    let f = Fake::new("dry");
    let (code, out) = run_open(&f, true);
    assert_eq!(code, exit::OK, "{out}");
    assert!(out.contains("(--dry-run) 開くなら:"), "{out}");
    assert!(out.contains("herdr-app do pane.split {"), "{out}");
    assert!(!f.files().panel.exists());
    assert!(!f.files().panes.exists());
    assert!(f.label_calls().is_empty());
    assert!(
        f.lines().iter().all(|l| !l.starts_with("herdr-app do")),
        "{:?}",
        f.lines()
    );
}

#[test]
fn terminal_not_in_ls_is_a_failure() {
    let mut f = Fake::new("not-in-ls");
    f.ls = json!({"spaces": []});
    let e = open(&f, &f.ctx(), &f.files(), false, &mut Vec::new()).unwrap_err();
    assert!(
        e.message().contains("herdr-app ls にこの端末 (t9) が無い"),
        "{}",
        e.message()
    );
}

#[test]
fn refocus_returns_the_keyboard_when_the_user_comes() {
    let f = Fake::new("refocus").statuses(vec![
        json!({"space": "sp0", "tab": "tb0", "focused_pane": "p1"}),
        json!({"space": "sp0", "tab": "tb0", "focused_pane": "p1"}),
        json!({"space": SP, "tab": TB, "focused_pane": NEW}),
    ]);
    let files = f.files();
    std::fs::create_dir_all(&files.scratchpad).unwrap();
    std::fs::write(
        &files.panes,
        json!({"terminalPane": TP, "summary": NEW, "questions": null}).to_string(),
    )
    .unwrap();
    let mut out = Vec::new();
    let code = refocus(&f, T, &files, 60, &mut out).unwrap();
    let out = String::from_utf8(out).unwrap();
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(f.did("pane.focus"), vec![json!({"pane": TP})]);
    assert_eq!(*f.slept.borrow(), vec![POLL, POLL]);
    assert!(
        out.contains(&format!("キーボードを {NEW} から {TP} へ戻した")),
        "{out}"
    );
}

#[test]
fn refocus_leaves_the_keyboard_outside_the_panel() {
    let f = Fake::new("refocus-leave")
        .statuses(vec![json!({"space": SP, "tab": TB, "focused_pane": TP})]);
    let files = f.files();
    std::fs::create_dir_all(&files.scratchpad).unwrap();
    std::fs::write(
        &files.panes,
        json!({"terminalPane": TP, "summary": NEW}).to_string(),
    )
    .unwrap();
    let mut out = Vec::new();
    assert_eq!(refocus(&f, T, &files, 60, &mut out).unwrap(), exit::OK);
    assert!(f.did("pane.focus").is_empty());
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains("キーボードは pterm にあった (戻さない)")
    );
}

#[test]
fn refocus_gives_up_after_the_minutes() {
    let f = Fake::new("refocus-timeout").statuses(vec![
        json!({"space": "sp0", "tab": "tb0", "focused_pane": "p1"}),
    ]);
    let mut out = Vec::new();
    assert_eq!(refocus(&f, T, &f.files(), 1, &mut out).unwrap(), exit::OK);
    assert!(f.did("pane.focus").is_empty());
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains("1 分のうちに、ユーザーがこの会話の tab に来なかった")
    );
    // 0.5 秒ごとに見る (偽の時計は 1 回の待ちで 1 秒進む)
    assert_eq!(f.slept.borrow().len(), 60);
}

#[test]
fn scratchpad_must_be_absolute() {
    let e = check_scratchpad(None, Path::new("rel/dir")).unwrap_err();
    assert_eq!(e.code(), exit::CONFIG);
    assert!(
        e.message().contains("--scratchpad は絶対パスで渡す"),
        "{}",
        e.message()
    );
    let abs = std::env::temp_dir().join("pjp-panel-scratch");
    assert_eq!(check_scratchpad(None, &abs).unwrap(), pathx::native(&abs));
}

// ---- questions ------------------------------------------------------------------------------------------------------

fn run_q(f: &Fake, action: QuestionsAction, dry_run: bool) -> (u8, String) {
    let mut out = Vec::new();
    let code = questions(f, &f.ctx(), &f.files(), action, dry_run, &mut out).unwrap();
    (code, String::from_utf8(out).unwrap())
}

/// 正本 (問い n 件) と控えを書き、ペインが読む写しのパスを返す。
fn seed(f: &Fake, n: usize, record_q: Option<&str>) -> String {
    let files = f.files();
    let panel = files.app.to_string_lossy().into_owned();
    std::fs::create_dir_all(&files.dir).unwrap();
    let qs: Vec<Value> = (0..n)
        .map(|i| json!({"id": format!("q{i}"), "title": "?"}))
        .collect();
    std::fs::write(
        &files.panel,
        json!({"version": 1, "questions": qs, "sections": []}).to_string(),
    )
    .unwrap();
    std::fs::write(
        &files.panes,
        json!({"file": panel, "terminal": T, "terminalPane": TP, "summary": "psum", "questions": record_q}).to_string(),
    )
    .unwrap();
    panel
}

#[test]
fn questions_show_takes_a_pane_the_mod_opened_into_the_record() {
    // ハブの控えは null だが、まとめのペインの「開く」で mod が開いた問いのペイン (pq) が doc にある
    let mut f = Fake::new("q-show");
    let panel = seed(&f, 1, None);
    f.doc = Some(doc_with(vec![
        panel_block("psum", "summary", &panel, T),
        panel_block("pq", "questions", &panel, T),
        panel_block("px", "questions", &panel, "t1"),
    ]));
    let (code, out) = run_q(&f, QuestionsAction::Show, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(out.contains("問いのペイン: pq"), "{out}");
    assert_eq!(read(&f.files().panes)["questions"], "pq");
    assert_eq!(read(&f.files().panes)["summary"], "psum");
    assert!(f.did("pane.split").is_empty());
}

#[test]
fn questions_show_clears_a_stale_record_after_waiting_once() {
    // 控えには pold があるが、doc には無い (ユーザーが閉じた)。書き遅れを 1 回待ってから null にする
    let mut f = Fake::new("q-stale");
    let panel = seed(&f, 1, Some("pold"));
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &panel, T)]));
    let (code, out) = run_q(&f, QuestionsAction::Show, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(out.contains("問いのペイン: なし"), "{out}");
    assert_eq!(*f.slept.borrow(), vec![DOC_LAG]);
    assert_eq!(read(&f.files().panes)["questions"], Value::Null);
}

#[test]
fn questions_show_without_the_doc_only_reports_the_record() {
    let mut f = Fake::new("q-unknown");
    seed(&f, 1, Some("pq"));
    f.doc = None;
    let (code, out) = run_q(&f, QuestionsAction::Show, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(
        out.contains("確かめられない (doc.get が断った: core is busy)。控えの questions: pq"),
        "{out}"
    );
    assert_eq!(read(&f.files().panes)["questions"], "pq");
}

#[test]
fn questions_open_splits_on_the_right_without_swapping() {
    let mut f = Fake::new("q-open");
    let panel = seed(&f, 2, None);
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &panel, T)]));
    let (code, out) = run_q(&f, QuestionsAction::Open, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(
        f.did("pane.split"),
        vec![
            json!({"direction": "right", "pane": TP, "mod": "pjp-hub-panel",
                    "props": {"file": panel, "terminal": T, "role": "questions"}})
        ]
    );
    assert!(f.did("pane.swap").is_empty(), "問いは入れ替えない");
    assert_eq!(f.did("pane.focus"), vec![json!({"pane": TP})]);
    assert_eq!(read(&f.files().panes)["questions"], NEW);
    assert!(
        out.contains(&format!(
            "問いのペインを開いた: ペイン {NEW} (端末のペイン {TP} の右)"
        )),
        "{out}"
    );
    assert!(!out.contains("!!"), "{out}");
}

#[test]
fn questions_open_does_not_open_a_second_pane() {
    // mod の「開く」で開いた問いのペイン (pq) があれば、控えが null でも開かない
    let mut f = Fake::new("q-twice");
    let panel = seed(&f, 1, None);
    f.doc = Some(doc_with(vec![
        panel_block("psum", "summary", &panel, T),
        panel_block("pq", "questions", &panel, T),
    ]));
    let (code, out) = run_q(&f, QuestionsAction::Open, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(f.did("pane.split").is_empty());
    assert!(
        out.contains("問いのペインはもう開いている (pq)。開かない"),
        "{out}"
    );
    assert_eq!(read(&f.files().panes)["questions"], "pq");
}

#[test]
fn questions_open_needs_questions_in_the_panel_json() {
    let mut f = Fake::new("q-empty");
    let panel = seed(&f, 0, None);
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &panel, T)]));
    let (code, out) = run_q(&f, QuestionsAction::Open, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(out.contains("questions が空"), "{out}");
    assert!(f.did("pane.split").is_empty());
}

#[test]
fn questions_open_without_the_doc_trusts_the_record() {
    let mut f = Fake::new("q-open-unknown");
    seed(&f, 1, Some("pq"));
    f.doc = None;
    let (code, out) = run_q(&f, QuestionsAction::Open, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(f.did("pane.split").is_empty());
    assert!(out.contains("控え (pq) がある"), "{out}");
}

#[test]
fn questions_open_failure_keeps_the_record() {
    let mut f = Fake::new("q-open-fail");
    let panel = seed(&f, 1, None);
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &panel, T)]));
    f.split = app_error("no pane");
    let (code, out) = run_q(&f, QuestionsAction::Open, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert_eq!(read(&f.files().panes)["questions"], Value::Null);
}

#[test]
fn questions_close_closes_every_questions_pane_of_this_terminal() {
    // 今のもの (pq)・古い panel.json のもの (pold)・もう無いもの (pgone) を閉じ、まとめ・ほかの端末のものは閉じない
    let mut f = Fake::new("q-close");
    let panel = seed(&f, 1, Some("pq"));
    f.doc = Some(doc_with(vec![
        panel_block("psum", "summary", &panel, T),
        panel_block("pq", "questions", &panel, T),
        panel_block("pold", "questions", "/old/hub-panel/panel.json", T),
        panel_block("pgone", "questions", &panel, T),
        panel_block("px", "questions", &panel, "t1"),
    ]));
    f.close
        .insert("pgone".to_owned(), app_error("no pane \"pgone\""));
    let (code, out) = run_q(&f, QuestionsAction::Close, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(f.closed(), vec!["pq", "pgone", "pold"]);
    assert!(out.contains("問いのペイン pgone はもう無い"), "{out}");
    assert_eq!(read(&f.files().panes)["questions"], Value::Null);
}

#[test]
fn questions_close_failure_keeps_the_record() {
    let mut f = Fake::new("q-close-fail");
    let panel = seed(&f, 1, Some("pq"));
    f.doc = Some(doc_with(vec![panel_block("pq", "questions", &panel, T)]));
    f.close.insert("pq".to_owned(), app_error("boom"));
    let (code, out) = run_q(&f, QuestionsAction::Close, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert_eq!(read(&f.files().panes)["questions"], "pq");
}

#[test]
fn questions_close_without_the_doc_guards_the_record_id() {
    // doc を読めないと控えの ID を閉じる。控えの ID が端末のペインなら閉じない
    let mut f = Fake::new("q-close-unknown");
    seed(&f, 1, Some(TP));
    f.doc = None;
    let (code, out) = run_q(&f, QuestionsAction::Close, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(f.closed().is_empty());
    assert!(
        out.contains("herdr-app ls に出る (端末のペイン)。閉じない"),
        "{out}"
    );
}

#[test]
fn questions_dry_run_writes_and_splits_nothing() {
    let mut f = Fake::new("q-dry");
    let panel = seed(&f, 1, None);
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &panel, T)]));
    let before = std::fs::read_to_string(&f.files().panes).unwrap();
    let (code, out) = run_q(&f, QuestionsAction::Open, true);
    assert_eq!(code, exit::OK, "{out}");
    assert!(f.did("pane.split").is_empty());
    assert!(out.contains("(--dry-run) 開くなら:"), "{out}");
    assert_eq!(std::fs::read_to_string(&f.files().panes).unwrap(), before);
}

// ---- 前の形の開き直し・Orca ------------------------------------------------------------------------------------------

#[test]
fn old_form_panes_are_closed_and_reopened_on_the_copy() {
    // 前の形: まとめと問いのペインが正本を直に読む
    let mut f = Fake::new("old-form");
    let files = f.files();
    let panel = files.panel.to_string_lossy().into_owned();
    let app = files.app.to_string_lossy().into_owned();
    f.doc = Some(doc_with(vec![
        panel_block("psum", "summary", &panel, T),
        panel_block("pq", "questions", &panel, T),
    ]));
    std::fs::create_dir_all(&files.dir).unwrap();
    std::fs::write(&files.panel, "{\"version\": 1, \"sections\": []}\n").unwrap();
    std::fs::write(
        &files.panes,
        json!({"file": panel, "terminal": T, "terminalPane": TP, "summary": "psum", "questions": "pq"}).to_string(),
    )
    .unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(out.contains("前の形 (正本"), "{out}");
    // 問いを先に、まとめを後に閉じてから、写しで割る
    assert_eq!(f.closed(), vec!["pq", "psum"]);
    assert_eq!(
        f.did("pane.split"),
        vec![
            json!({"direction": "right", "pane": TP, "mod": "pjp-hub-panel",
                    "props": {"file": app, "terminal": T, "role": "summary"}})
        ]
    );
    let rec = read(&files.panes);
    assert_eq!(rec["file"], app.as_str());
    assert_eq!(rec["source"], panel.as_str());
    assert_eq!(rec["summary"], NEW);
    assert_eq!(rec["questions"], Value::Null);
    assert!(rec.get("closing").is_none(), "{rec}");
    assert!(out.contains("問いのペインも閉じた"), "{out}");
}

#[test]
fn old_form_close_failure_keeps_closing_and_does_not_split() {
    let mut f = Fake::new("old-form-fail");
    let files = f.files();
    let panel = files.panel.to_string_lossy().into_owned();
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &panel, T)]));
    f.close.insert("psum".to_owned(), app_error("boom"));
    std::fs::create_dir_all(&files.dir).unwrap();
    std::fs::write(&files.panel, "{\"sections\": []}").unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(f.did("pane.split").is_empty());
    assert_eq!(read(&files.panes)["closing"], json!(["psum"]));
    assert!(
        out.contains("閉じられない (herdr-app do pane.close: boom)"),
        "{out}"
    );
}

fn orca_fake(name: &str) -> Fake {
    let mut f = Fake::new(name);
    f.env.remove("HC_TERMINAL_ID");
    f.env
        .insert("ORCA_WORKTREE_ID".to_owned(), "r0::/w/hub".to_owned());
    f.present.insert("orca");
    f
}

fn run_orca(f: &Fake) -> (u8, String) {
    let mut out = Vec::new();
    let code = crate::panel_orca::open(f, &f.files(), false, &mut out).unwrap();
    (code, String::from_utf8(out).unwrap())
}

#[test]
fn orca_open_writes_publishes_and_opens_the_tab_once() {
    let f = orca_fake("orca-open");
    let files = f.files();
    let (code, out) = run_orca(&f);
    assert_eq!(code, exit::OK, "{out}");
    // 初めの正本: title は Orca の worktree の名前、節は無し (木は出す道具が足す)
    let v = read(&files.panel);
    assert_eq!(v["title"], "ABC-9 Orca の主題");
    assert_eq!(v["sections"], json!([]));
    assert!(f.lines().contains(&format!(
        "{MARK} panel {} --no-label",
        files.panel.display()
    )));
    let tab = read(&files.scratchpad.join(crate::panel_orca::TAB_FILE));
    assert_eq!(tab, json!({"page": "page-1", "url": URL}));
    assert!(
        out.contains(&format!("返答の 1 行目に書く: panel: {URL}")),
        "{out}"
    );
    assert!(!out.contains("!!"), "{out}");
    // 開いていれば開かない
    *f.tabs.borrow_mut() = json!({"tabs": [{"browserPageId": "page-1"}]});
    let (code, out) = run_orca(&f);
    assert_eq!(code, exit::OK, "{out}");
    assert!(out.contains("タブはもう開いている (page page-1)"), "{out}");
    // ユーザーが閉じたタブは開き直さない
    *f.tabs.borrow_mut() = json!({"tabs": []});
    let (_, out) = run_orca(&f);
    assert!(
        out.contains("もう無い (ユーザーが閉じた)。開き直さない"),
        "{out}"
    );
    let creates = f
        .lines()
        .iter()
        .filter(|l| l.contains("tab create"))
        .count();
    assert_eq!(creates, 1);
}

#[test]
fn orca_open_without_cc_pages_does_not_use_the_panel() {
    let mut f = orca_fake("orca-no-cc");
    f.url = false;
    let (code, out) = run_orca(&f);
    assert_eq!(code, exit::OK, "{out}");
    assert!(
        out.contains("panel は使わない: cc-pages に出せない"),
        "{out}"
    );
    assert!(!f.lines().iter().any(|l| l.contains("tab create")));
}

#[test]
fn old_form_panes_stay_when_the_copy_cannot_be_made() {
    // 前の形のまとめ・問いのペインがあり、正本に誤りがあって写しを書けない: 閉じずに止まる (panel を無くさない)
    let mut f = Fake::new("old-form-broken");
    let files = f.files();
    let panel = files.panel.to_string_lossy().into_owned();
    f.doc = Some(doc_with(vec![
        panel_block("psum", "summary", &panel, T),
        panel_block("pq", "questions", &panel, T),
    ]));
    std::fs::create_dir_all(&files.dir).unwrap();
    std::fs::write(&files.panel, "{\"text\": \"a\nb\"}").unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(f.closed().is_empty(), "{:?}", f.closed());
    assert!(f.did("pane.split").is_empty());
    assert!(out.contains("前の形のペインを閉じない"), "{out}");
}

#[test]
fn already_open_reports_a_failed_push() {
    let mut f = Fake::new("same-broken");
    let files = f.files();
    let app = files.app.to_string_lossy().into_owned();
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &app, T)]));
    std::fs::create_dir_all(files.app.parent().unwrap()).unwrap();
    std::fs::write(&files.app, "{\"sections\": []}").unwrap();
    std::fs::write(&files.panel, "{\"text\": \"a\nb\"}").unwrap();
    let (code, out) = run_open(&f, false);
    assert_eq!(code, exit::FAILURE, "{out}");
    assert!(out.contains("正本を出せなかった所がある"), "{out}");
    assert!(f.did("pane.split").is_empty());
}

#[test]
fn questions_of_an_old_form_conversation_read_the_source() {
    // 前の形の控え (file が正本) の会話: 問いのペインもまとめと同じ正本を読み、控えの file は替えない。写しは出さない
    let mut f = Fake::new("q-old-form");
    let files = f.files();
    let panel = files.panel.to_string_lossy().into_owned();
    std::fs::create_dir_all(&files.dir).unwrap();
    std::fs::write(
        &files.panel,
        json!({"version": 1, "questions": [{"id": "q0", "title": "?"}], "sections": []})
            .to_string(),
    )
    .unwrap();
    std::fs::write(
        &files.panes,
        json!({"file": panel, "terminal": T, "terminalPane": TP, "summary": "psum", "questions": null}).to_string(),
    )
    .unwrap();
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &panel, T)]));
    let (code, out) = run_q(&f, QuestionsAction::Open, false);
    assert_eq!(code, exit::OK, "{out}");
    assert_eq!(
        f.did("pane.split"),
        vec![
            json!({"direction": "right", "pane": TP, "mod": "pjp-hub-panel",
                    "props": {"file": panel, "terminal": T, "role": "questions"}})
        ]
    );
    let rec = read(&files.panes);
    assert_eq!(rec["file"], panel.as_str());
    assert_eq!(rec["questions"], NEW);
    assert!(
        !f.lines().iter().any(|l| l.starts_with(MARK)),
        "{:?}",
        f.lines()
    );
}

#[test]
fn questions_open_refreshes_a_stale_copy_first() {
    // 写しを読む会話で、問いを正本に書いたが出していない: 出してから開く
    let mut f = Fake::new("q-stale-copy");
    let panel = seed(&f, 1, None);
    let files = f.files();
    f.doc = Some(doc_with(vec![panel_block("psum", "summary", &panel, T)]));
    assert!(!files.app.exists());
    let (code, out) = run_q(&f, QuestionsAction::Open, false);
    assert_eq!(code, exit::OK, "{out}");
    assert!(files.app.is_file());
    assert!(
        f.lines().contains(&format!(
            "{MARK} panel {} --no-label",
            files.panel.display()
        )),
        "{:?}",
        f.lines()
    );
    assert_eq!(f.did("pane.split").len(), 1);
}
