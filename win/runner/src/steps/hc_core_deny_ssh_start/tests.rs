//! ## 確かめること
//!
//! - [herdr] denySshCoreStart = true: 断られていなければ missing で、apply だけが、記録を書いてから拒否を 1 つ付ける (フォルダが無ければ作る)。
//!   断られていれば何もしない (2 回目の apply も。同じ行を 2 つにしない)
//! - 書いていない・false: 記録があり、行がこの手順の形だけのときに外し、記録も消す。拒否が無くなっていれば記録だけを消す
//! - 記録の無い同じ形の拒否 (手で付けたもの) は、on でも off でも、--force でも、足しも外しもしない。on では記録も書かない
//! - 触らずに知らせる (on は manual): 相手への別の行がある・DACL が無い・フォルダか親がリンク・フォルダでない・XDG_STATE_HOME がある。off で記録が
//!   あるのに別の行・リンクなら manual (外さない)
//! - 別の形でも、書き込みを断っていれば揃っている。足りない形 (許可・片方だけ・継がない・中だけに効く) は、断っていると数えない
//! - 行は上から順に効く: 書き込みを許す行が拒否より先にあれば、断られていない。錠のファイルは、2 つとも断られていないときだけ知らせる
//! - core がデスクトップの外で起きている (普段の権限からつなげない・セッション 0) 間は、付けずに (その core が状態を書けなくなる)、直し方を添えて
//!   manual にする。もう付いていても manual。聞くのは既定の session の server status だけで、起こす・止める命令は流さない
//! - check と dry-run は、読む (status) ほかに何も流さず、フォルダも記録も作らない
//! - 読めない・付けられない・外せない・読み直すと効いていないときは、わけを出して failed (off のホストで読めないだけなら info)
//! - 本物の PowerShell 7 と 5.1 と icacls (Windows だけ。一時フォルダ): 付けると、前からある錠のファイルにも効き、外すと、手で付けた別の権限も、
//!   所有者も、中のファイルの権限も元のまま。名前に空白や角かっこがあってもよい。断られる側の会話からも付け外しできる。DACL の無いフォルダを見分ける。
//!   知らせる直し方のコマンドで、錠のファイルに効くようになる。落ちたら icacls のわけを出す

use super::*;
use crate::host::{Groups, HostValues};
use crate::manifest::Roots;
use crate::process::Exit;
use crate::testutil::{FakeSys, TempDir, TrackedMutex};
use std::sync::Arc;

const APPLY: Mode = Mode::Apply { force: false };
const FORCE: Mode = Mode::Apply { force: true };
const DRY: Mode = Mode::DryRun { force: false };
/// この手順が付ける行と、中のファイルが継いだ行と、このユーザーに全部を許す継いだ行・直に付いた行
const OURS: &str = "network,Deny,6,3,0,explicit";
const INHERITED: &str = "network,Deny,6,0,0,inherited";
const FULL: &str = "other,Allow,2032127,3,0,inherited";
const DIRECT_FULL: &str = "other,Allow,2032127,0,0,explicit";

/// 偽のフォルダの権限と core
#[derive(Default)]
struct Fake {
    no_dacl: bool,
    /// フォルダの権限の行 (上から順)
    rules: Vec<String>,
    /// 錠のファイル → 権限の行
    locks: Vec<(&'static str, Vec<String>)>,
    /// 錠のファイルに、全部を許す行が直に付いている (継いだ拒否より先に効く)
    own_rights: Vec<&'static str>,
    /// `herdr-core.exe server status` の終了コードと出力 (None なら exe が無い)
    core: Option<(i32, String)>,
    /// core のセッションの番号
    session: Option<u32>,
    /// この動きは、この文で落ちる
    fails: Option<(&'static str, &'static str)>,
    /// add しても remove しても変わらない
    sticks: bool,
    actions: Vec<String>,
}

impl Fake {
    /// フォルダの拒否の有る無しに合わせて、錠のファイルの行を作り直す
    fn inherit(&mut self) {
        let denied = self.rules.iter().any(|r| r.starts_with("network,Deny"));
        for (name, rules) in &mut self.locks {
            rules.clear();
            if self.own_rights.contains(name) {
                rules.push(DIRECT_FULL.to_string());
            }
            if denied {
                rules.push(INHERITED.to_string());
            }
            rules.push(FULL.to_string());
        }
    }
}

struct World {
    t: TempDir,
    fake: Arc<TrackedMutex<Fake>>,
    deny: bool,
    shell: bool,
    xdg: bool,
}

impl World {
    /// 状態のフォルダがあり、錠のファイルが 2 つある PC
    fn new(deny: bool) -> World {
        let mut fake = Fake {
            rules: vec![FULL.to_string()],
            locks: LOCKS.map(|n| (n, vec![])).to_vec(),
            ..Fake::default()
        };
        fake.inherit();
        let w = World {
            t: TempDir::new("hc-core-deny-ssh-start"),
            fake: Arc::new(TrackedMutex::new(fake)),
            deny,
            shell: true,
            xdg: false,
        };
        std::fs::create_dir_all(w.folder()).unwrap();
        w
    }

    /// フォルダの頭に、行 `rules` がある
    fn with_rules(self, rules: &[&str]) -> World {
        {
            let mut f = self.fake.lock();
            f.rules = rules.iter().map(|r| r.to_string()).collect();
            f.rules.push(FULL.to_string());
            f.inherit();
        }
        self
    }

    /// 錠のファイル `names` に、全部を許す行が直に付いている
    fn with_own_rights(self, names: &[&'static str]) -> World {
        {
            let mut f = self.fake.lock();
            f.own_rights = names.to_vec();
            f.inherit();
        }
        self
    }

    /// 前にこの手順が付けた記録がある
    fn with_record(self) -> World {
        std::fs::create_dir_all(self.record().parent().unwrap()).unwrap();
        let text = serde_json::json!({ "folder": self.folder().to_string_lossy() }).to_string();
        std::fs::write(self.record(), text).unwrap();
        self
    }

    /// `server status` がこう答える core の exe を置く
    fn with_core(self, code: i32, output: &str, session: Option<u32>) -> World {
        let exe = join_segments(&self.roots().local_app_data, CORE_EXE);
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(exe, "x").unwrap();
        {
            let mut f = self.fake.lock();
            f.core = Some((code, output.to_string()));
            f.session = session;
        }
        self
    }

    fn roots(&self) -> Roots {
        Roots::from_home(&self.t.path().join("home"))
    }

    fn folder(&self) -> PathBuf {
        self.roots()
            .local_app_data
            .join("herdr-core")
            .join("default")
    }

    fn record(&self) -> PathBuf {
        self.t.path().join("state").join(RECORD)
    }

    fn sys(&self) -> FakeSys {
        let (fake, folder) = (self.fake.clone(), self.folder());
        let mut sys = FakeSys::new(move |c| {
            let mut f = fake.lock();
            if c.program.ends_with("herdr-core.exe") {
                assert_eq!(c.args_lossy(), ["server", "status", "--json"]);
                assert!(c.removes_env("HC_SESSION") && c.removes_env("HC_SOCKET"));
                let (code, output) = f.core.clone().unwrap();
                return RunResult {
                    exit: Exit::Code(code),
                    output: output.lines().map(str::to_string).collect(),
                };
            }
            assert!(c.removes_env("PSModulePath"), "PSModulePath を外す");
            assert!(c.stdout_only, "PowerShell は stdout だけを読む");
            assert_eq!(
                crate::steps::ps1::decode_command(c).as_deref(),
                Some(SCRIPT)
            );
            for (name, value) in [
                (ENV_FOLDER, folder.display().to_string()),
                (ENV_SID, SID.to_string()),
                (ENV_RIGHTS, RIGHTS.to_string()),
                (ENV_LOCKS, "start.lock,core.lock".to_string()),
            ] {
                assert_eq!(c.env_value(name), Some(value));
            }
            let action = c.env_value(ENV_ACTION).unwrap();
            f.actions.push(action.clone());
            if let Some((_, why)) = f.fails.filter(|(a, _)| *a == action) {
                return RunResult {
                    exit: Exit::Code(1),
                    output: vec![format!("error={why}")],
                };
            }
            assert!(folder.is_dir(), "無いフォルダの権限を読ませない");
            match action.as_str() {
                "status" => {}
                _ if f.sticks => {}
                "add" => f.rules.insert(0, OURS.to_string()),
                // icacls の /remove:d は、相手の拒否を全部外す
                "remove" => f.rules.retain(|r| !r.starts_with("network,Deny")),
                other => panic!("知らない動き: {other}"),
            }
            f.inherit();
            let dacl = if f.no_dacl { "none" } else { "present" };
            let mut output = vec![format!("dacl={dacl}\r")];
            output.extend(f.rules.iter().map(|r| format!("folder={r}\r")));
            for (name, rules) in &f.locks {
                output.push(format!("file={name}\r"));
                output.extend(rules.iter().map(|r| format!("file.{name}={r}\r")));
            }
            if let (Some(_), Some(n)) = (c.env_value(ENV_CORE_PID), f.session) {
                output.push(format!("core.session={n}\r"));
            }
            RunResult {
                exit: Exit::Code(0),
                output,
            }
        });
        if self.xdg {
            sys = sys.with_env("XDG_STATE_HOME", "D:\\state");
        }
        if self.shell {
            sys = sys.with_program("pwsh", "pwsh");
        }
        sys
    }

    /// 流して、結果の行と、流した PowerShell の動きを返す
    fn run(&self, mode: Mode) -> (Outcome, Vec<String>) {
        self.fake.lock().actions.clear();
        let sys = self.sys();
        let mut host = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        host.herdr.deny_ssh_core_start = self.deny;
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: self.t.path().join("repo"),
            roots: self.roots(),
            state_dir: self.t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };
        let mut o = HcCoreDenySshStart.run(&mut ctx, mode);
        assert_eq!(o.len(), 1, "{o:?}");
        (o.remove(0), self.fake.lock().actions.clone())
    }

    /// 相手への行
    fn network_rules(&self) -> Vec<String> {
        let mut rules = self.fake.lock().rules.clone();
        rules.retain(|r| r.starts_with("network"));
        rules
    }

    /// どの流し方でも、この種類の行を出し、読む (`ran`) ほかに何も流さず、権限と記録を変えない
    fn untouched(&self, kind: Kind, ran: &[&str]) -> Outcome {
        let before = (self.network_rules(), self.record().exists());
        let mut last = None;
        for mode in [Mode::Check, DRY, APPLY, FORCE] {
            let (o, actions) = self.run(mode);
            assert_eq!(o.kind, kind, "{mode:?}: {o:?}");
            assert_eq!(actions, ran, "{mode:?}");
            let after = (self.network_rules(), self.record().exists());
            assert_eq!(after, before, "{mode:?}");
            last = Some(o);
        }
        last.unwrap()
    }
}

#[test]
fn denies_on_apply_only_and_then_leaves_it() {
    let w = World::new(true);
    for mode in [Mode::Check, DRY] {
        let (o, ran) = w.run(mode);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(
            o.text.ends_with("→ dotfiles apply で起こせないようにする"),
            "{o:?}"
        );
        assert_eq!(o.text.starts_with("[dry-run] "), mode == DRY, "{o:?}");
        assert_eq!(ran, ["status"]);
        assert!(w.network_rules().is_empty() && !w.record().exists());
    }
    let (o, ran) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(o.notes, vec![LOST_NOTE.to_string()]);
    assert_eq!(ran, ["status", "add"]);
    assert_eq!(w.network_rules(), [OURS]);
    assert!(w.record().exists());
    // 揃っていれば足さない (icacls は同じ行をもう 1 つ足す)
    let o = w.untouched(Kind::Ok, &["status"]);
    assert_eq!(o.text, "SSH の会話からは hc の core を起こせない");
    assert!(o.notes.is_empty());
}

#[test]
fn makes_the_folder_when_the_core_never_ran() {
    let w = World::new(true);
    std::fs::remove_dir_all(w.folder().parent().unwrap()).unwrap();
    for mode in [Mode::Check, DRY] {
        let (o, ran) = w.run(mode);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(ran.is_empty(), "{ran:?}");
        assert!(!w.folder().exists());
    }
    let (o, ran) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(ran, ["add"]);
    assert!(w.folder().is_dir() && w.record().exists());
}

#[test]
fn takes_back_only_what_it_recorded() {
    let w = World::new(false).with_rules(&[OURS]).with_record();
    for mode in [Mode::Check, DRY] {
        let (o, ran) = w.run(mode);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert_eq!(ran, ["status"]);
        assert_eq!(w.network_rules(), [OURS]);
    }
    let (o, ran) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Ok, "{o:?}");
    assert_eq!(ran, ["status", "remove"]);
    assert!(w.network_rules().is_empty() && !w.record().exists());
    // 外した後と、一度も使っていない PC では、何もしない
    assert_eq!(w.untouched(Kind::Ok, &["status"]).text, UNUSED);
    std::fs::remove_dir_all(w.folder()).unwrap();
    assert_eq!(w.untouched(Kind::Ok, &[]).text, UNUSED);
}

#[test]
fn forgets_the_record_when_the_rule_is_gone() {
    // hc の状態を消して作り直した・手で外した
    for gone in [false, true] {
        let w = World::new(false).with_record();
        if gone {
            std::fs::remove_dir_all(w.folder()).unwrap();
        }
        let status: &[&str] = if gone { &[] } else { &["status"] };
        let (o, ran) = w.run(Mode::Check);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert_eq!(ran, status);
        assert!(w.record().exists());
        let (o, ran) = w.run(APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(ran, status);
        assert!(!w.record().exists());
    }
}

#[test]
fn a_rule_without_the_record_is_not_ours() {
    // on: 揃っている。記録を書かない (後で off にしても外さない)
    let w = World::new(true).with_rules(&[OURS]);
    w.untouched(Kind::Ok, &["status"]);
    assert!(!w.record().exists());
    // off: 残っていることと、手で外すコマンドを知らせる
    let o = World::new(false)
        .with_rules(&[OURS])
        .untouched(Kind::Info, &["status"]);
    assert!(o.text.contains("記録が無いので触らない"), "{o:?}");
    assert!(o.notes[0].contains("/remove:d \"*S-1-5-2\""), "{o:?}");
    // 別のフォルダの記録は、このフォルダの記録ではない
    let w = World::new(false).with_rules(&[OURS]).with_record();
    std::fs::write(w.record(), r#"{"folder": "/elsewhere/herdr-core/default"}"#).unwrap();
    w.untouched(Kind::Info, &["status"]);
    std::fs::write(w.record(), "壊れた記録").unwrap();
    w.untouched(Kind::Info, &["status"]);
}

#[test]
fn leaves_other_rules_for_network_alone() {
    // 足すと変わりうる・断っていない: 知らせるだけ
    for rule in [
        "network,Allow,2032127,3,0,explicit",
        "network,Deny,65536,3,0,explicit",
        "network,Deny,2,3,0,explicit",
        "network,Deny,6,0,0,explicit",
        "network,Deny,6,3,2,explicit",
    ] {
        let w = World::new(true).with_rules(&[rule]);
        let o = w.untouched(Kind::Manual, &["status"]);
        assert!(o.text.contains("NETWORK への別の権限"), "{rule}: {o:?}");
        // off で記録も無ければ、よその行は見ない
        let w = World::new(false).with_rules(&[rule]);
        assert_eq!(w.untouched(Kind::Ok, &["status"]).text, UNUSED, "{rule}");
        // off で記録があれば、外さずに知らせる
        let w = World::new(false).with_rules(&[rule]).with_record();
        let o = w.untouched(Kind::Manual, &["status"]);
        assert!(o.text.contains("見分けられない"), "{rule}: {o:?}");
    }
    // 外すと、別の拒否まで外れる
    let both = [OURS, "network,Deny,65536,3,0,explicit"];
    let w = World::new(false).with_rules(&both).with_record();
    w.untouched(Kind::Manual, &["status"]);
    // 別の形でも断っていれば、揃っている (手で付けた広い拒否・まとまって見える行・親から継いだ拒否・ほかの相手への拒否の後。権限の数は符号つき)
    for rules in [
        &["network,Deny,65542,3,0,explicit"][..],
        &["network,Deny,-2147483642,3,0,explicit"],
        &["network,Deny,6,3,0,inherited"],
        &[
            "other,Deny,6,3,0,explicit",
            "network,Deny,2,0,0,explicit",
            OURS,
        ],
    ] {
        let w = World::new(true).with_rules(rules);
        let o = w.untouched(Kind::Ok, &["status"]);
        assert!(
            o.text.contains("この手順の形と違う拒否"),
            "{rules:?}: {o:?}"
        );
    }
}

#[test]
fn an_earlier_allow_wins_over_the_deny() {
    // フォルダ: 許す行が先にあると、継いだ拒否は効かない → 足す (直に付く拒否が頭に来る)
    let inherited = "network,Deny,6,3,0,inherited";
    let w = World::new(true).with_rules(&["other,Allow,2032127,3,0,explicit", inherited]);
    assert_eq!(w.run(Mode::Check).0.kind, Kind::Missing);
    assert_eq!(w.run(APPLY).0.kind, Kind::Ok);
    assert_eq!(w.network_rules(), [OURS, inherited]);
    // 読むだけの許可・中へ継ぐだけの許可が先にあっても、書き込みの拒否は効く
    for allow in [
        "other,Allow,1179785,3,0,explicit",
        "other,Allow,2032127,3,2,explicit",
    ] {
        let w = World::new(true).with_rules(&[allow, inherited]);
        w.untouched(Kind::Ok, &["status"]);
    }
    // 錠のファイル: 直に付いた許可が、継いだ拒否より先に効く。hc は 2 つとも開くので、1 つでも断られれば起こせない
    for one in LOCKS {
        let w = World::new(true).with_rules(&[OURS]).with_own_rights(&[one]);
        w.untouched(Kind::Ok, &["status"]);
    }
    let w = World::new(true).with_rules(&[OURS]).with_own_rights(&LOCKS);
    let o = w.untouched(Kind::Manual, &["status"]);
    assert!(
        o.text.contains("錠のファイル start.lock・core.lock"),
        "{o:?}"
    );
    assert!(o.notes[0].contains("*.lock\" /reset"), "{o:?}");
    // 付けて初めて分かったときも、同じように知らせる
    let w = World::new(true).with_own_rights(&LOCKS);
    let (o, ran) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Manual, "{o:?}");
    assert!(o.notes[0].contains("*.lock\" /reset"), "{o:?}");
    assert_eq!(ran, ["status", "add"]);
    assert!(w.record().exists());
}

#[test]
fn never_touches_a_folder_it_cannot_judge() {
    let w = World::new(true);
    w.fake.lock().no_dacl = true;
    let o = w.untouched(Kind::Manual, &["status"]);
    assert!(o.text.contains("DACL が無く"), "{o:?}");
    // hc の状態のフォルダが別の場所にある
    let mut w = World::new(true);
    w.xdg = true;
    let o = w.untouched(Kind::Manual, &[]);
    assert!(o.text.contains("XDG_STATE_HOME"), "{o:?}");
    // 前に既定の場所へ付けたものは、XDG_STATE_HOME があっても外せる
    let mut w = World::new(false).with_rules(&[OURS]).with_record();
    w.xdg = true;
    assert_eq!(w.run(APPLY).0.kind, Kind::Ok);
    assert!(w.network_rules().is_empty() && !w.record().exists());
    // フォルダでない
    for (deny, record, kind) in [
        (true, false, Kind::Manual),
        (false, true, Kind::Manual),
        (false, false, Kind::Ok),
    ] {
        let mut w = World::new(deny);
        if record {
            w = w.with_record();
        }
        std::fs::remove_dir(w.folder()).unwrap();
        std::fs::write(w.folder(), "x").unwrap();
        w.untouched(kind, &[]);
    }
}

/// リンク (Windows は junction、ほかは symlink) を張る
fn link(link: &Path, target: &Path) {
    #[cfg(windows)]
    crate::link::create_junction(&crate::process::RealSys, link, target).unwrap();
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn never_follows_a_link() {
    for parent in [false, true] {
        for (deny, record, kind) in [
            (true, false, Kind::Manual),
            (false, true, Kind::Manual),
            (false, false, Kind::Ok),
        ] {
            let mut w = World::new(deny);
            if record {
                w = w.with_record();
            }
            let at = if parent {
                w.folder().parent().unwrap().to_path_buf()
            } else {
                w.folder()
            };
            let real = w.t.path().join("elsewhere");
            std::fs::rename(&at, &real).unwrap();
            link(&at, &real);
            let o = w.untouched(kind, &[]);
            if kind == Kind::Manual {
                assert!(o.text.contains("リンク"), "{o:?}");
            }
            crate::link::remove_link(&at).unwrap();
        }
    }
}

#[test]
fn waits_for_a_core_started_outside_the_desktop() {
    let running = r#"{"core":{"name":"pc"},"live":1,"pid":4242}"#;
    let closed = r#"{"error":{"kind":"unavailable","message":"cannot access its pipe: denied (os error 5)"}}"#;
    let stopped =
        r#"{"error":{"kind":"unavailable","message":"not reachable: no file (os error 2)"}}"#;
    for (code, output, session, outside) in [
        // 普段の権限から見た、昇格した core
        (5, closed, None, true),
        // 昇格した会話から見た、SSH の会話から起きた core
        (0, running, Some(0), true),
        (0, running, Some(1), false),
        (0, running, None, false),
        (5, stopped, None, false),
        (0, "読めない出力", Some(0), false),
    ] {
        let w = World::new(true).with_core(code, output, session);
        if outside {
            // 付けると、その core が状態を書けなくなるので、付けない
            let o = w.untouched(Kind::Manual, &["status"]);
            assert!(o.text.contains("まだ付けない"), "{o:?}");
            assert_eq!(o.notes, [OUTSIDE_NOTE, AGAIN_NOTE]);
            assert!(!w.record().exists());
        } else {
            let (o, ran) = w.run(APPLY);
            assert_eq!(o.kind, Kind::Ok, "{output}: {o:?}");
            assert_eq!(ran, ["status", "add"]);
        }
        // もう付いているとき
        let w = World::new(true)
            .with_rules(&[OURS])
            .with_core(code, output, session);
        let kind = if outside { Kind::Manual } else { Kind::Ok };
        let o = w.untouched(kind, &["status"]);
        let note = [OUTSIDE_NOTE.to_string()];
        assert_eq!(o.notes, if outside { &note[..] } else { &[] }, "{output}");
        // 使わないホストでは見ない
        let w = World::new(false).with_core(code, output, session);
        assert_eq!(w.untouched(Kind::Ok, &["status"]).text, UNUSED);
    }
}

#[test]
fn reports_what_it_could_not_do() {
    const WHY: &str = "Access is denied.";
    // 付けられない: 記録は残る (付いていたら、次の off の回が外せる)
    let w = World::new(true);
    w.fake.lock().fails = Some(("add", WHY));
    let (o, _) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert!(
        o.text.ends_with("付けられない (Access is denied.)"),
        "{o:?}"
    );
    assert!(w.record().exists());
    // 外せない: 記録は残る
    let w = World::new(false).with_rules(&[OURS]).with_record();
    w.fake.lock().fails = Some(("remove", WHY));
    let (o, _) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert!(o.text.ends_with("外せない (Access is denied.)"), "{o:?}");
    assert!(w.record().exists());
    // したつもりで、なっていない
    let w = World::new(true);
    w.fake.lock().sticks = true;
    let (o, _) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert!(o.text.contains("読み直すと効いていない"), "{o:?}");
    let w = World::new(false).with_rules(&[OURS]).with_record();
    w.fake.lock().sticks = true;
    let (o, _) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert!(o.text.contains("まだ残っている"), "{o:?}");
    assert!(w.record().exists());
    // 記録を書けない: 付けない
    let w = World::new(true);
    std::fs::write(w.t.path().join("state"), "ファイル").unwrap();
    let (o, ran) = w.run(APPLY);
    assert_eq!(o.kind, Kind::Failed);
    assert!(o.text.starts_with("付ける記録を書けない"), "{o:?}");
    assert_eq!(ran, ["status"]);
    // 読めない: 使うホストでは failed、使わないホストでは info
    for (deny, kind) in [(true, Kind::Failed), (false, Kind::Info)] {
        let mut w = World::new(deny);
        w.fake.lock().fails = Some(("status", WHY));
        let o = w.untouched(kind, &["status"]);
        assert!(o.text.contains(WHY), "{o:?}");
        w.shell = false;
        let o = w.untouched(kind, &[]);
        assert!(o.text.contains("PowerShell が見つからない"), "{o:?}");
    }
}

#[test]
fn reads_the_lines() {
    let parse = |ls: &[&str]| parse_seen(&ls.iter().map(|l| l.to_string()).collect::<Vec<_>>());
    let seen = parse(&[
        "dacl=present",
        "folder=network,Deny,6,3,0,explicit",
        "folder=other,Allow,2032127,3,0,inherited",
        "file=start.lock",
        "file.start.lock=network,Deny,6,0,0,inherited",
        "file.start.lock=other,Allow,2032127,0,0,inherited",
        "file=core.lock",
        "file.core.lock=other,Allow,2032127,0,0,inherited",
        "core.session=0",
    ])
    .unwrap();
    assert!(seen.denied() && !seen.no_dacl);
    assert_eq!(seen.direct(), Direct::Ours);
    assert_eq!(seen.open_locks, ["core.lock"]);
    assert_eq!(seen.core_session, Some(0));
    assert_eq!(parse(&["dacl=present"]).unwrap(), Seen::default());
    assert!(parse(&["noise"]).unwrap_err().contains("noise"));
    for bad in [
        "folder=network,Deny,6,3,0",
        "folder=network,Deny,x,3,0,explicit",
    ] {
        assert!(parse(&["dacl=present", bad]).unwrap_err().contains(bad));
    }
}

#[test]
fn script_reads_its_values_from_env_and_never_runs_the_core() {
    for action in ["status", "add", "remove"] {
        assert!(SCRIPT.contains(&format!("'{action}' {{")), "{action}");
    }
    for env in [
        ENV_ACTION,
        ENV_FOLDER,
        ENV_SID,
        ENV_RIGHTS,
        ENV_LOCKS,
        ENV_CORE_PID,
    ] {
        assert!(SCRIPT.contains(&format!("$env:{env}")), "{env}");
    }
    for word in ["herdr-core.exe", "Start-", "Stop-Process", "Set-Acl"] {
        assert!(!SCRIPT.contains(word), "{word}");
    }
}

/// 本物の PowerShell (7 と 5.1) と icacls。一時フォルダの権限だけを変える
#[cfg(windows)]
mod real {
    use super::*;
    use crate::process::{RealSys, Sys};

    /// 錠のファイルと、中のフォルダのファイルがある状態のフォルダ
    struct Folder {
        shell: PathBuf,
        dir: PathBuf,
        lock: PathBuf,
        deep: PathBuf,
    }

    /// 入っている PowerShell の数だけ、別のフォルダで `f` を流す
    fn each_shell(tag: &str, f: impl Fn(&Folder)) {
        let t = TempDir::new(tag);
        for exe in ["pwsh", "powershell"] {
            let Some(shell) = RealSys.which(exe) else {
                continue;
            };
            let dir = t.path().join(format!("{exe} [1] state")).join("default");
            let folder = Folder {
                shell,
                lock: dir.join("start.lock"),
                deep: dir.join("screens").join("1"),
                dir,
            };
            std::fs::create_dir_all(folder.dir.join("screens")).unwrap();
            for p in [&folder.lock, &folder.dir.join("core.lock"), &folder.deep] {
                std::fs::write(p, "x").unwrap();
            }
            f(&folder);
        }
    }

    impl Folder {
        /// 手順の本文を流す。`sid` は断る相手
        fn run_for(&self, action: &str, sid: &str) -> Result<Seen, String> {
            let core = Core::Pid(std::process::id());
            let spec = script(self.shell.clone(), action, &self.dir, core).env(ENV_SID, sid);
            read_result(&RealSys.run(&spec, &mut |_| {}))
        }

        fn run(&self, action: &str) -> Seen {
            self.run_for(action, SID).unwrap()
        }

        fn icacls(&self, path: &Path, args: &[&str]) {
            let spec = CommandSpec::new("icacls.exe").arg(path);
            let spec = args.iter().fold(spec, |s, a| s.arg(*a));
            let r = RealSys.run(&spec, &mut |_| {});
            assert_eq!(r.code(), Some(0), "{r:?}");
        }

        /// PowerShell の 1 行を、パス `p` (`$env:P`) を渡して流した出力
        fn ps(&self, line: &str, p: &Path) -> String {
            let spec = encoded_command(self.shell.clone(), line, Duration::from_secs(PS_SECS))
                .env_remove("PSModulePath")
                .env("P", p)
                .stdout_only();
            let r = RealSys.run(&spec, &mut |_| {});
            assert_eq!(r.code(), Some(0), "{r:?}");
            r.output.concat()
        }

        /// 所有者・グループ・DACL の全部 (継いだ印の AI は、書き直すと付くだけなので落とす)
        fn sddl(&self, p: &Path) -> String {
            self.ps("[Console]::Out.Write((New-Object Security.AccessControl.FileSecurity $env:P, 'Access,Owner,Group').GetSecurityDescriptorSddlForm('Access,Owner,Group'))", p)
                .replace("D:AI(", "D:(")
        }
    }

    #[test]
    fn one_rule_comes_and_goes_and_every_other_right_stays() {
        each_shell("hc-core-deny-ssh-start-real", |f| {
            // 手で付けた別の権限 (Guests への拒否と、Everyone への読み取り) がある
            f.icacls(&f.dir, &["/deny", "*S-1-5-32-546:(OI)(CI)(W)"]);
            f.icacls(&f.dir, &["/grant", "*S-1-1-0:(OI)(CI)(R)"]);
            let sddls = || [&f.dir, &f.lock, &f.deep].map(|p| f.sddl(p));
            let before = sddls();
            let seen = f.run("status");
            assert_eq!((seen.direct(), seen.denied()), (Direct::None, false));
            assert!(!seen.no_dacl && seen.locks_open());
            assert!(seen.core_session.is_some(), "渡した pid のセッション");

            // 付ける: この手順の形が 1 つで、前からある錠と、後から作り直した錠にも効く
            for recreate in [false, true] {
                let seen = if recreate {
                    std::fs::remove_file(&f.lock).unwrap();
                    std::fs::write(&f.lock, "x").unwrap();
                    f.run("status")
                } else {
                    f.run("add")
                };
                assert_eq!((seen.direct(), seen.denied()), (Direct::Ours, true));
                assert!(seen.open_locks.is_empty(), "{seen:?}");
            }
            assert_eq!(f.sddl(&f.dir).matches(";;;NU)").count(), 1);

            // 外す: 所有者も、手で付けた権限も、中のファイルの権限も元のまま
            let seen = f.run("remove");
            assert_eq!((seen.direct(), seen.denied()), (Direct::None, false));
            assert_eq!(sddls(), before);

            // 別の拒否が一緒にあれば、この手順の形とは読まない
            f.run("add");
            f.icacls(&f.dir, &["/deny", "*S-1-5-2:(OI)(CI)(DE)"]);
            assert_eq!(f.run("status").direct(), Direct::Other);
        });
    }

    #[test]
    fn the_denied_side_can_still_take_the_rule_off() {
        // 断る相手を自分にして、断られる側の会話 (SSH から流した apply) の代わりにする
        each_shell("hc-core-deny-ssh-start-self", |f| {
            let me = f.ps(
                "[Console]::Out.Write([Security.Principal.WindowsIdentity]::GetCurrent().User.Value)",
                &f.dir,
            );
            let seen = f.run_for("add", &me).unwrap();
            assert!(seen.denied() && seen.open_locks.is_empty(), "{seen:?}");
            // hc が core を起こすときと同じ開き方 (書き込みで開く・無ければ作る)
            let open = |name: &str| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(f.dir.join(name))
            };
            for name in ["start.lock", "new.lock"] {
                let denied = open(name).unwrap_err().kind();
                assert_eq!(denied, std::io::ErrorKind::PermissionDenied, "{name}");
            }
            assert!(f.run_for("status", &me).unwrap().denied());
            assert!(!f.run_for("remove", &me).unwrap().denied());
            open("start.lock").unwrap();
        });
    }

    #[test]
    fn sees_what_would_go_wrong() {
        each_shell("hc-core-deny-ssh-start-odd", |f| {
            // 錠のファイルに直に付いた許可は、継いだ拒否より先に効く。知らせる直し方で、効くようになる
            f.icacls(&f.dir.join("*.lock"), &["/grant", "*S-1-1-0:(F)"]);
            let seen = f.run("add");
            assert!(seen.denied() && seen.locks_open(), "{seen:?}");
            f.icacls(&f.dir.join("*.lock"), &["/reset"]);
            let seen = f.run("status");
            assert!(seen.denied() && seen.open_locks.is_empty(), "{seen:?}");
            f.run("remove");
            // 落ちたら、icacls のわけを出す (終了コードと数だけにしない)
            let e = f.run_for("add", "S-1-nothing").unwrap_err();
            assert!(
                e.starts_with("icacls (") && e.contains("S-1-nothing"),
                "{e}"
            );
            // DACL の無いフォルダを見分ける (拒否を足すと、だれも入れなくなる)。中のものを読めなくしないよう、空のフォルダで
            let bare = Folder {
                shell: f.shell.clone(),
                dir: f.dir.with_file_name("bare"),
                lock: PathBuf::new(),
                deep: PathBuf::new(),
            };
            std::fs::create_dir(&bare.dir).unwrap();
            bare.ps(
                "Add-Type -Namespace T -Name N -MemberDefinition '[DllImport(\"advapi32.dll\", CharSet=CharSet.Unicode)] public static extern int SetNamedSecurityInfoW(string n, int t, uint i, IntPtr o, IntPtr g, IntPtr d, IntPtr s);'; exit [T.N]::SetNamedSecurityInfoW($env:P, 1, [uint32]2147483652, [IntPtr]::Zero, [IntPtr]::Zero, [IntPtr]::Zero, [IntPtr]::Zero)",
                &bare.dir,
            );
            assert!(bare.run("status").no_dacl);
            // 無いフォルダは、わけを返す
            std::fs::remove_dir_all(&f.dir).unwrap();
            for action in ["status", "add"] {
                assert!(f.run_for(action, SID).is_err(), "{action}");
            }
        });
    }
}
