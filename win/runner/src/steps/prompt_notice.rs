//! 人の操作 (UAC の確認など) が出るコマンドを打つ直前の知らせの口 (手順ではない)。
//!
//! UAC の確認は画面を暗くしてほかの窓を隠すので、何のための確認かは UAC より前に読ませ、続けてよいかを待つ。手順は打つ直前に
//! [`before`] を呼び、[`Decision::Go`] なら打って、打ち終えたら [`Shown::close`] で知らせを閉じる。[`Decision::Stop`] なら打たず (UAC も
//! 出ない)、[`refused`] の行を返す。端末の 1 行 (「UAC の確認が出ます」) は手順がこれまでどおり出す (この口は足すだけ)。
//!
//! 知らせの実装は trait [`Notifier`] を持つ型で、[`NOTIFIERS`] に並べる。今は ask-reason の窓 ([`AskReason`]) だけ。どの知らせも出せない
//! (使わないホスト・窓を開けない) なら、今までどおり端末の行だけで進める (知らせが無いことは、打たない理由にしない)。
//!
//! 呼ぶのは apply で実際に打つときだけ (check・dry-run は打たないので呼ばない)。

use super::ask_reason_hook;
use crate::context::Ctx;
use crate::process::{CommandSpec, Exit};
use crate::report::Kind;
use crate::steps::Outcome;
use std::time::Duration;

/// 人に求める操作の種類
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// 管理者の権限 (UAC の確認)
    Uac,
}

/// 知らせる中身
#[derive(Clone, Debug)]
pub struct Ask<'a> {
    /// 手順の名前 (理由の文と、打ち直し方の `dotfiles apply --steps` に出す)
    pub step: &'a str,
    /// 何をするか (理由の文の「<手順>: 」の後ろ)
    pub what: String,
    /// 打つコマンド (窓に見せる。秘密の値を含めない)
    pub command: String,
    pub prompt: Prompt,
}

impl Ask<'_> {
    /// 窓に出す理由の文
    pub fn reason(&self) -> String {
        format!("dotfiles apply の手順 {}: {}", self.step, self.what)
    }
}

/// 1 つの知らせの答え
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// 出なかった (この知らせを使わないホスト・窓を開けない)。端末の行だけで進める
    Skipped,
    /// 出して、続けてよいと答えた。打ち終えたら `after` にこの id を渡して閉じる
    Shown(String),
    /// 打たない。わけ (止めた・答えが無い)
    Refused(String),
}

/// 人の操作の前の知らせ。
pub trait Notifier: Sync {
    /// 打つ直前に知らせ、続けてよいかを返す
    fn before(&self, ctx: &mut Ctx, ask: &Ask) -> Reply;
    /// 打ち終えた後に閉じる (`before` が `Reply::Shown` を返したときだけ呼ぶ)
    fn after(&self, ctx: &mut Ctx, id: &str);
}

/// 知らせの一覧 (並べた順に出し、どれかが打たないと答えたら、そこで止める)
pub static NOTIFIERS: &[&dyn Notifier] = &[&AskReason];

/// 続けてよいときの、打ち終えた後に閉じる知らせ
#[must_use = "打ち終えたら close で閉じる"]
pub struct Shown(Vec<(&'static dyn Notifier, String)>);

impl Shown {
    /// 知らせを閉じる
    pub fn close(self, ctx: &mut Ctx) {
        for (n, id) in self.0 {
            n.after(ctx, &id);
        }
    }
}

/// 打つか
#[must_use]
pub enum Decision {
    /// 打つ。打ち終えたら閉じる
    Go(Shown),
    /// 打たない。わけ
    Stop(String),
}

/// 打つ直前に、[`NOTIFIERS`] の知らせを出して答えを待つ
pub fn before(ctx: &mut Ctx, ask: &Ask) -> Decision {
    decide(ctx, ask, NOTIFIERS)
}

fn decide(ctx: &mut Ctx, ask: &Ask, notifiers: &[&'static dyn Notifier]) -> Decision {
    let mut shown = Vec::new();
    for n in notifiers {
        match n.before(ctx, ask) {
            Reply::Skipped => {}
            Reply::Shown(id) => shown.push((*n, id)),
            Reply::Refused(why) => {
                Shown(shown).close(ctx);
                return Decision::Stop(why);
            }
        }
    }
    Decision::Go(Shown(shown))
}

/// 知らせで打たなかったときの行。`kind` は打てば直ったもの (入っていない = Missing・ずれている = Fix)、`did` は「入れ」「揃え」「張れ」
pub fn refused(kind: Kind, step: &str, did: &str, why: &str) -> Outcome {
    Outcome::new(
        kind,
        format!("{did}ていない ({why}。打たなかったので UAC の確認も出していない)"),
    )
    .note(retry_note(step, did))
}

/// 知らせで打たなかったときの打ち直し方
pub fn retry_note(step: &str, did: &str) -> String {
    format!(
        "[段 3: 人] {did}るなら dotfiles apply --steps {step} を流し直し、ask-reason の窓で「続ける」を、UAC の確認で「はい」を押す"
    )
}

/// ask-reason の窓で答えを待つ長さ (秒)。窓の既定 (60 秒) より長く、UAC の前に理由を読んで決める間をとる
pub const ASK_REASON_WAIT_SECS: u64 = 120;

/// `show --wait` を待つ上限 (窓が答えを待つ長さに、窓を開け閉めする間を足す)。過ぎたら答えが無かった扱い
const SHOW_TIMEOUT: Duration = Duration::from_secs(ASK_REASON_WAIT_SECS + 30);

/// `close` を待つ上限
const CLOSE_TIMEOUT: Duration = Duration::from_secs(15);

/// 窓の言語 (runner の字は日本語)。人が `ASK_REASON_LANG` を決めていれば、それに従う
const LANG_ENV: &str = "ASK_REASON_LANG";

/// ask-reason の窓 (`ask-reason.exe show --kind uac --wait`)。出すのは windowsAskReason が on で、置き場所に ask-reason.exe があるホストだけ
/// (無い・起きない・窓を開けない (`no-window`。SSH の会話など) なら Skipped)。答えは `show` の 2 行目の語 (`continue`・`stop`・`timeout`・
/// `no-window`) で読む (`no-window` でも終了コードが 3 のことがあるので、終了コードは語が無いときだけ見る)。窓の id は runner が決めて
/// `--id` で渡す (答えを読めなくても `close` できるように)。`--agent`・`--pid` は渡さず、ask-reason が親のプロセスから決める (人が打てば
/// person、Claude Code が打てば claude)。
pub struct AskReason;

impl AskReason {
    fn id(step: &str) -> String {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default();
        // ask-reason の id は 1〜64 字の A-Z a-z 0-9 . _ - (手順の名前もこの字だけ)
        let step: String = step
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            .take(32)
            .collect();
        format!("dotfiles-{step}-{}-{stamp}", std::process::id())
    }
}

impl Notifier for AskReason {
    fn before(&self, ctx: &mut Ctx, ask: &Ask) -> Reply {
        if !ctx.host.tool("windowsAskReason") {
            return Reply::Skipped;
        }
        let exe = ask_reason_hook::exe(ctx);
        if !exe.is_file() {
            return Reply::Skipped;
        }
        let id = Self::id(ask.step);
        let kind = match ask.prompt {
            Prompt::Uac => "uac",
        };
        let mut spec = CommandSpec::new(&exe)
            .arg("show")
            .arg("--id")
            .arg(&id)
            .arg("--reason")
            .arg(ask.reason())
            .arg("--kind")
            .arg(kind)
            .arg("--wait")
            .arg("--timeout")
            .arg(ASK_REASON_WAIT_SECS.to_string())
            .arg("--command")
            .arg(&ask.command)
            .arg("--cwd")
            .arg(&ctx.repo)
            .stdout_only()
            .timeout(SHOW_TIMEOUT);
        if ctx.sys.env(LANG_ENV).is_none_or(|v| v.is_empty()) {
            spec = spec.env(LANG_ENV, "ja");
        }
        ctx.say(format!(
            "ask-reason の窓に理由を出しました。読んで「続ける」を押すと打ちます ({ASK_REASON_WAIT_SECS} 秒まで待ちます。「やめる」か答えが無ければ打ちません)。"
        ));
        let r = ctx.sys.run(&spec, &mut |_| {});
        let word = r
            .output
            .iter()
            .map(|l| l.trim())
            .find(|l| matches!(*l, "continue" | "stop" | "timeout" | "no-window"));
        let refused_stop = "ask-reason の窓で「やめる」が押された".to_string();
        let refused_timeout = format!("ask-reason の窓に {ASK_REASON_WAIT_SECS} 秒答えが無かった");
        match (word, &r.exit) {
            (Some("continue"), _) => Reply::Shown(id),
            (Some("stop"), _) => Reply::Refused(refused_stop),
            (Some("timeout"), _) => Reply::Refused(refused_timeout),
            (Some(_), _) => {
                ctx.say(
                    "ask-reason の窓を開けなかった (SSH の会話など)。端末の知らせだけで進めます。",
                );
                Reply::Skipped
            }
            // 窓が答えを待つ長さを過ぎても返らない: 窓が残っているかもしれないので閉じ、答えが無かった扱い
            (None, Exit::TimedOut) => {
                self.after(ctx, &id);
                Reply::Refused(refused_timeout)
            }
            (None, Exit::Code(0)) => Reply::Shown(id),
            (None, Exit::Code(3)) => Reply::Refused(refused_stop),
            (None, exit) => {
                ctx.say(format!(
                    "!! ask-reason の窓を出せなかった ({})。端末の知らせだけで進めます。",
                    match exit {
                        Exit::Code(c) => format!("終了コード {c}"),
                        Exit::SpawnFailed(e) => format!("起こせなかった: {e}"),
                        _ => "終了コードが無い".to_string(),
                    }
                ));
                Reply::Skipped
            }
        }
    }

    fn after(&self, ctx: &mut Ctx, id: &str) {
        let exe = ask_reason_hook::exe(ctx);
        let spec = CommandSpec::new(&exe)
            .arg("close")
            .arg("--id")
            .arg(id)
            .stdout_only()
            .timeout(CLOSE_TIMEOUT);
        // 閉じられなくても手順の結果は変えない (窓は runner が終わると閉じる)
        let _ = ctx.sys.run(&spec, &mut |_| {});
    }
}

#[cfg(test)]
pub mod test_support {
    //! 手順の試験で ask-reason の窓を偽物にするもの

    use crate::process::{CommandSpec, Exit, RunResult};

    /// ask-reason を入れたホストの値
    pub use super::super::ask_reason_hook::test_support::HOST;

    /// 打たれたのが ask-reason.exe か
    pub fn is_ask_reason(spec: &CommandSpec) -> bool {
        spec.program
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(super::super::ask_reason_hook::EXE_NAME))
    }

    /// ask-reason の偽の答え
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Fake {
        /// 「続ける」(終了コード 0)
        Continue,
        /// 「やめる」(3)
        Stop,
        /// 答えが無い (3)
        Timeout,
        /// 窓を開けない (SSH の会話。3)
        NoWindow,
        /// 起こせない (Smart App Control に止められた)
        SpawnFailed,
        /// 返らない (runner の待つ上限を過ぎた)
        Hang,
    }

    /// `show` には `fake` の答えを、`close` には 0 を返す
    pub fn answer(spec: &CommandSpec, fake: Fake) -> RunResult {
        let args = spec.args_lossy();
        if args.first().map(String::as_str) == Some("close") {
            return RunResult {
                exit: Exit::Code(0),
                output: vec![],
            };
        }
        assert_eq!(args.first().map(String::as_str), Some("show"), "{args:?}");
        let id = args
            .iter()
            .skip_while(|a| *a != "--id")
            .nth(1)
            .cloned()
            .unwrap_or_default();
        let (exit, word) = match fake {
            Fake::Continue => (Exit::Code(0), Some("continue")),
            Fake::Stop => (Exit::Code(3), Some("stop")),
            Fake::Timeout => (Exit::Code(3), Some("timeout")),
            Fake::NoWindow => (Exit::Code(3), Some("no-window")),
            Fake::SpawnFailed => (Exit::SpawnFailed("blocked".into()), None),
            Fake::Hang => (Exit::TimedOut, None),
        };
        let mut output = Vec::new();
        if word.is_some() {
            output.push(id);
        }
        output.extend(word.map(str::to_string));
        RunResult { exit, output }
    }

    /// 手順の試験の場合: ask-reason の答え (None は ask-reason.exe が無い) と、そのとき手順が打つか
    pub const CASES: &[(Option<Fake>, bool)] = &[
        (None, true),
        (Some(Fake::Continue), true),
        (Some(Fake::Stop), false),
        (Some(Fake::Timeout), false),
        (Some(Fake::NoWindow), true),
        (Some(Fake::SpawnFailed), true),
    ];

    /// 置き場所 (`<home>/AppData/Local/Programs/ask-reason`) に偽の ask-reason.exe を置く
    pub fn put_exe(home: &std::path::Path) {
        let dir = home.join("AppData/Local/Programs/ask-reason");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(super::super::ask_reason_hook::EXE_NAME), "fake").unwrap();
    }

    /// 打たなかったときに `show` が返すわけ
    pub fn refused_why(fake: Fake) -> &'static str {
        match fake {
            Fake::Stop => "ask-reason の窓で「やめる」が押された",
            Fake::Timeout | Fake::Hang => "ask-reason の窓に 120 秒答えが無かった",
            _ => panic!("{fake:?} は打つ"),
        }
    }

    /// 打たれたコマンドのうち、ask-reason のサブコマンド (`show`・`close`) を順に
    pub fn calls(specs: &[CommandSpec]) -> Vec<String> {
        specs
            .iter()
            .filter(|s| is_ask_reason(s))
            .map(|s| s.args_lossy().first().cloned().unwrap_or_default())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - windowsAskReason が off・ask-reason.exe が無いホストでは何も打たずに打つ (Go)
    //! - ask-reason の答え: continue は Go (打ち終えたら同じ id で close)。stop・timeout は Stop (close しない。窓は答えで閉じている)。
    //!   no-window・起こせないは Go (端末の行だけ)。返らないは close してから Stop
    //! - show の引数: --id・理由 (「dotfiles apply の手順 <id>: …」)・--kind uac・--wait・--timeout 120・--command・--cwd (clone)。
    //!   ASK_REASON_LANG が無ければ ja を渡し、あれば渡さない
    //! - どれかの知らせが止めたら、先に出した知らせを閉じる

    use super::test_support::{Fake, HOST, answer, calls};
    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn ctx_with<'a>(t: &TempDir, sys: &'a FakeSys, host: &str, out: &'a mut Vec<u8>) -> Ctx<'a> {
        Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
            sys,
            out,
        }
    }

    fn ask() -> Ask<'static> {
        Ask {
            step: "sample-app",
            what: "Sample App を入れる".into(),
            command: "& 'C:\\x\\Install-Sample.ps1' -IfMissing".into(),
            prompt: Prompt::Uac,
        }
    }

    fn put_exe(t: &TempDir) {
        t.write(
            "home/AppData/Local/Programs/ask-reason/ask-reason.exe",
            "fake",
        );
    }

    /// `fake` で答える ask-reason を入れたホストで before と (Go なら) close を流し、(Go か, Stop のわけ, 打った ask-reason のサブコマンド, 出力)
    fn flow(fake: Fake) -> (bool, Option<String>, Vec<String>, String) {
        let t = TempDir::new("prompt-notice");
        put_exe(&t);
        let sys = FakeSys::new(move |c| answer(c, fake));
        let mut out = Vec::new();
        let (go, why) = {
            let mut ctx = ctx_with(&t, &sys, HOST, &mut out);
            match before(&mut ctx, &ask()) {
                Decision::Go(shown) => {
                    shown.close(&mut ctx);
                    (true, None)
                }
                Decision::Stop(why) => (false, Some(why)),
            }
        };
        let calls = calls(&sys.calls.borrow());
        (go, why, calls, String::from_utf8(out).unwrap())
    }

    #[test]
    fn skipped_without_the_switch_or_the_exe() {
        let t = TempDir::new("prompt-notice");
        let never = FakeSys::new(|c| panic!("打った: {c:?}"));
        // switch が off (exe があっても)
        put_exe(&t);
        for host in ["", "[tools]\nwindowsAskReason = false\n"] {
            let mut out = Vec::new();
            let mut ctx = ctx_with(&t, &never, host, &mut out);
            assert!(matches!(before(&mut ctx, &ask()), Decision::Go(s) if s.0.is_empty()));
        }
        // switch は on だが exe が無い
        let t = TempDir::new("prompt-notice");
        let mut out = Vec::new();
        let mut ctx = ctx_with(&t, &never, HOST, &mut out);
        assert!(matches!(before(&mut ctx, &ask()), Decision::Go(s) if s.0.is_empty()));
    }

    #[test]
    fn continue_goes_and_closes_the_window_after() {
        let (go, why, calls, out) = flow(Fake::Continue);
        assert!(go);
        assert_eq!(why, None);
        assert_eq!(calls, vec!["show", "close"]);
        assert!(out.contains("ask-reason の窓に理由を出しました"), "{out}");
    }

    #[test]
    fn stop_and_timeout_do_not_run() {
        let (go, why, calls, _) = flow(Fake::Stop);
        assert!(!go);
        assert_eq!(
            why.as_deref(),
            Some("ask-reason の窓で「やめる」が押された")
        );
        assert_eq!(calls, vec!["show"]);
        let (go, why, calls, _) = flow(Fake::Timeout);
        assert!(!go);
        assert_eq!(
            why.as_deref(),
            Some("ask-reason の窓に 120 秒答えが無かった")
        );
        assert_eq!(calls, vec!["show"]);
        // 返らないときは窓を閉じてから打たない
        let (go, why, calls, _) = flow(Fake::Hang);
        assert!(!go);
        assert_eq!(
            why.as_deref(),
            Some("ask-reason の窓に 120 秒答えが無かった")
        );
        assert_eq!(calls, vec!["show", "close"]);
    }

    #[test]
    fn no_window_or_spawn_failure_goes_on_with_the_terminal_line() {
        let (go, _, calls, out) = flow(Fake::NoWindow);
        assert!(go);
        assert_eq!(calls, vec!["show"]);
        assert!(out.contains("ask-reason の窓を開けなかった"), "{out}");
        let (go, _, calls, out) = flow(Fake::SpawnFailed);
        assert!(go);
        assert_eq!(calls, vec!["show"]);
        assert!(
            out.contains("!! ask-reason の窓を出せなかった (起こせなかった: blocked)"),
            "{out}"
        );
    }

    #[test]
    fn show_arguments() {
        let t = TempDir::new("prompt-notice");
        put_exe(&t);
        for (lang, want) in [(None, Some("ja")), (Some("en"), None)] {
            let mut sys = FakeSys::new(|c| answer(c, Fake::Continue));
            if let Some(l) = lang {
                sys = sys.with_env(LANG_ENV, l);
            }
            let mut out = Vec::new();
            {
                let mut ctx = ctx_with(&t, &sys, HOST, &mut out);
                let Decision::Go(s) = before(&mut ctx, &ask()) else {
                    panic!("Stop")
                };
                s.close(&mut ctx);
            }
            let specs = sys.calls.borrow();
            let show = &specs[0];
            assert_eq!(
                show.program,
                t.path()
                    .join("home/AppData/Local/Programs/ask-reason/ask-reason.exe")
            );
            let a = show.args_lossy();
            let id = a[2].clone();
            assert!(id.starts_with("dotfiles-sample-app-"), "{id}");
            assert!(id.len() <= 64 && !id.starts_with('.'), "{id}");
            assert_eq!(
                a,
                vec![
                    "show".to_string(),
                    "--id".into(),
                    id.clone(),
                    "--reason".into(),
                    "dotfiles apply の手順 sample-app: Sample App を入れる".into(),
                    "--kind".into(),
                    "uac".into(),
                    "--wait".into(),
                    "--timeout".into(),
                    "120".into(),
                    "--command".into(),
                    "& 'C:\\x\\Install-Sample.ps1' -IfMissing".into(),
                    "--cwd".into(),
                    t.path().join("dotfiles").to_string_lossy().into_owned(),
                ]
            );
            assert_eq!(show.env_value(LANG_ENV).as_deref(), want, "{lang:?}");
            assert_eq!(
                specs[1].args_lossy(),
                vec!["close".to_string(), "--id".into(), id]
            );
        }
    }

    /// 打たないと答える作り物の知らせ
    struct Refuser;
    impl Notifier for Refuser {
        fn before(&self, _: &mut Ctx, _: &Ask) -> Reply {
            Reply::Refused("作り物が止めた".into())
        }
        fn after(&self, _: &mut Ctx, _: &str) {
            panic!("止めた知らせは閉じない")
        }
    }

    #[test]
    fn a_refusal_closes_the_notices_shown_before() {
        let t = TempDir::new("prompt-notice");
        put_exe(&t);
        let sys = FakeSys::new(|c| answer(c, Fake::Continue));
        let mut out = Vec::new();
        {
            let mut ctx = ctx_with(&t, &sys, HOST, &mut out);
            let d = decide(&mut ctx, &ask(), &[&AskReason, &Refuser]);
            assert!(matches!(d, Decision::Stop(w) if w == "作り物が止めた"));
        }
        assert_eq!(calls(&sys.calls.borrow()), vec!["show", "close"]);
    }

    #[test]
    fn refused_row_tells_how_to_retry() {
        let o = refused(
            Kind::Missing,
            "sample-app",
            "入れ",
            "ask-reason の窓で「やめる」が押された",
        );
        assert_eq!(
            o,
            Outcome::new(
                Kind::Missing,
                "入れていない (ask-reason の窓で「やめる」が押された。打たなかったので UAC の確認も出していない)"
            )
            .note(
                "[段 3: 人] 入れるなら dotfiles apply --steps sample-app を流し直し、ask-reason の窓で「続ける」を、UAC の確認で「はい」を押す"
            )
        );
        assert_eq!(crate::report::note_tier(&retry_note("x", "入れ")), Some(3));
    }
}
