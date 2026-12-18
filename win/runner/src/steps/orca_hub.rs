//! orca-hub (order 98): Orca のハブ `~/o` (`C:\Users\<名前>\o`) を、公開のハブの道具 `pjp-hub.exe init --dir <ハブ> --flavor orca` で作り
//! (作り済みなら雛形との差だけ直す)、Orca に登録する (`orca repo add`)。Windows にしか無い手順。行はハブと Orca への登録の 2 つ。ハブを作る
//! 決め方は herdr-app と hc のハブを作る手順 hc-hub と同じ ([`super::hc_hub`] の頭と [`run_hub`]) で、違うのはハブの場所と、`--flavor`・
//! `--dir` を渡すことだけ。
//!
//! - gate は windowsOrca と herdrHub の両方: Orca のハブの skill `pjp-orca-hub` は土台の `pjp-hc-hub` を読み替えて使い、`pjp-hc-hub` は
//!   herdrHub のホストにだけ配る。skill の依存の表 (`groups.json` の skills) の pjp-orca-hub の Windows の並びも同じ 2 つで、ずれれば試験が
//!   落ちる (ハブを作っても skill が無い・skill があってもハブが無いホストを作らない)。`pjp-hub.exe` を置く手順 pjp-tools (54) も herdrHub で
//!   on になる
//! - 順は 98: pjp-tools (54)・雛形の重ねのファイルのある足し分の skill を張る claude-skills (50)・Orca を入れる orca (97) の後
//!
//! Orca への登録 (2 行目) の決め方:
//!
//! - Orca の CLI は、手順 orca-cli-path と同じ置き場の `orca.exe` を絶対パスで打つ (runner の PATH は流し始めの古いもので、Orca の外の端末の
//!   PATH には CLI が無いこともある)。答えは `--json` の包み (`{ok, result}`。断ると `{ok: false, error: {code, message}}` で終了コード 1)
//! - `orca status --json` で runtime に届けば、`orca repo list --json` にハブがあるかを見る。パスは大文字小文字・`/` と `\`・末尾の区切りを
//!   見ずに比べ、違えば実パスで比べる。SSH 先の repo (`connectionId`)・別のマシンの repo (`executionHostId`) は数えない。無ければ apply で
//!   `orca repo add --path <ハブ> --json` を打ち、一覧で確かめる (`orca repo add` は同じ場所の登録があればそれを返し、二重にしない)
//! - 登録を確かめたら、印 ([`REGISTERED_FILE`]。中身はハブの場所) を書く。`orca repo list` は動いている Orca にしか聞けないので、Orca が
//!   止まっている (`app.running` が false) か runtime に届かないときは、印があれば登録済みとみて起こさない (apply のたびに Orca を起こさない)
//! - 印が無く Orca が止まっていれば、apply で `orca open --json` で起こし (前面は取らない。窓が出るまで CLI が 15 秒待つ。`runtime_open_timeout`
//!   で断っても起きかけているので待つ)、runtime に届くのを待ってから見る。起動中 (`app.running` が true で届かない) なら起こさずに待つ。
//!   SSH の会話 (Win32-OpenSSH はセッション 0) では起こさない (起こした Orca の窓がデスクトップに出ない)
//! - 動いている Orca の一覧に無ければ、印を消してから登録する (登録が落ちても、次の apply が確かめ直す)
//! - 登録できない (CLI が無い・起こせない・runtime に届かない・断った・答えが読めない) ときは manual にし、人が Orca の画面で登録する ※ を
//!   出す (ハブの行には響かせない)
//! - check と dry-run は status と repo list だけを打ち (起こさず、印も書かない)、登録しているか・登録するかを出す。Orca が止まっていて
//!   印も無ければ、分からないと出す
//! - ハブが揃っていない (無い・init が止まる・落ちた) ときは登録を見ない (check・dry-run でハブが無ければ、作った後に登録すると出す)
//!
//! dotfiles-private の docs/superpowers/specs/2026-12-11-orca-hub-design.md・2026-12-12-orca-cli-path-and-hub-register-design.md。

use super::hc_hub::{HubSpec, run_hub};
use super::orca_cli_path::{CLI_EXE, cli_dir};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok};
use crate::context::Ctx;
use crate::fsutil;
use crate::link::{path_key, same_path};
use crate::process::{CommandSpec, Exit, Sys};
use crate::report::Kind;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// dotfiles-ref.LINT.IfChange(orca-flavor)
/// `pjp-hub.exe` に渡すハブの種類 (`--flavor`)
const FLAVOR: &str = "orca";
/// Orca のハブ (`%USERPROFILE%` の下の名前。`pjp-hub.exe init --flavor orca` の既定と同じ)
const DIR_NAME: &str = "o";
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/flavor.rs:orca-flavor)

/// 登録を確かめた印 (`%LOCALAPPDATA%\dotfiles\state` の下)。中身は `{"hub": "<ハブの場所>"}`
pub const REGISTERED_FILE: &str = "orca-hub.registered.json";
/// 登録の行の文の頭
const LABEL: &str = "Orca への登録";
/// `orca status`・`orca repo list` の待ちの上限
const READ_SECS: u64 = 30;
/// `orca repo add` の待ちの上限 (Orca が git で repo を調べる)
const ADD_SECS: u64 = 120;
/// `orca open` の待ちの上限 (CLI は窓が出るまで 15 秒待つ)
const OPEN_SECS: u64 = 60;
/// 起こした・起動中の Orca の runtime に届くまで待つ上限
const WAIT_SECS: u64 = 60;
/// 待つ間に `orca status` を見直す間と、1 回の待ちの上限
const POLL_SECS: u64 = 2;
const POLL_READ_SECS: u64 = 15;

/// SSH の会話の apply が Orca を起こさないときの ※ の行
const SSH_NOTE: &str = "[段 1: コマンド] SSH の会話の apply は、止まっている Orca を起こさない (Win32-OpenSSH の会話はセッション 0 で、起こした Orca の窓がデスクトップに出ない)。PC のデスクトップの端末で dotfiles apply --steps orca-hub を流す";

/// runner が登録できないときに、人が Orca の画面で登録する ※ の行
fn register_note(hub: &Path) -> String {
    let dir = hub.display();
    format!(
        "[段 2: 画面] 手で登録するなら、Orca の画面の Add Project で {dir} を開く (Orca の端末なら orca repo add --path '{dir}' --json でもよい)。Orca を開いてから dotfiles apply --steps orca-hub を流し直してもよい"
    )
}

const ORCA: HubSpec = HubSpec {
    dir_name: DIR_NAME,
    flavor: Some(FLAVOR),
    label: "Orca のハブ",
};

pub struct OrcaHub;

impl Step for OrcaHub {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "orca-hub",
            order: 98,
            title: "Orca のハブ ~/o を公開の pjp-hub.exe init --flavor orca で作り (作り済みなら雛形との差だけ直す)、Orca に登録する (orca repo add)",
            gate: Gate::AllTools(&["windowsOrca", "herdrHub"]),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let mut rows = run_hub(ctx, mode, &ORCA);
        let hub_kind = rows.first().map_or(Kind::Failed, |o| o.kind);
        rows.push(register_row(ctx, mode, hub_kind));
        rows
    }

    fn apply_decision(&self, ctx: &Ctx, _force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        let hub = ctx.roots.user_profile.join(DIR_NAME);
        if marked(ctx, &hub) {
            skip_if_all_ok(check_outcomes)
        } else {
            ApplyDecision::Run
        }
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["claude-skills", "pjp-tools", "orca"]
    }
}

/// Orca への登録の行。ハブが揃っているかは、ハブの行の種類 `hub_kind` で見る (apply は ok、check・dry-run は ok か雛形との差だけ)。
fn register_row(ctx: &mut Ctx, mode: Mode, hub_kind: Kind) -> Outcome {
    let hub = ctx.roots.user_profile.join(DIR_NAME);
    let exe = cli_dir(ctx).join(CLI_EXE);
    let dry = matches!(mode, Mode::DryRun { .. });
    let tag = |text: String| {
        if dry {
            format!("[dry-run] {text}")
        } else {
            text
        }
    };
    ctx.say("");
    ctx.say(format!("{LABEL}: {}", hub.display()));
    let ready = if mode.writes() {
        hub_kind == Kind::Ok
    } else {
        matches!(hub_kind, Kind::Ok | Kind::Fix)
    };
    if !ready {
        if !mode.writes() && hub_kind == Kind::Missing {
            return Outcome::new(
                Kind::Missing,
                tag(format!(
                    "{LABEL}: ハブを作った後に、apply で Orca に登録する (Orca が止まっていれば orca open で起こす)"
                )),
            );
        }
        return Outcome::new(
            Kind::Info,
            tag(format!(
                "{LABEL}は見ない (ハブが揃っていない。上の行を直してから)"
            )),
        );
    }
    if !exe.is_file() {
        let why = format!("Orca の CLI が無い ({})", exe.display());
        return if mode.writes() {
            Outcome::new(
                Kind::Manual,
                format!(
                    "{LABEL}: {why} → 手順 orca が Orca を入れた後に dotfiles apply --steps orca-hub を流し直す"
                ),
            )
            .note(register_note(&hub))
        } else {
            Outcome::new(
                Kind::Missing,
                tag(format!(
                    "{LABEL}: {why} → apply で手順 orca が Orca を入れた後に登録する"
                )),
            )
        };
    }
    if mode.writes() {
        register(ctx, &exe, &hub)
    } else {
        report(ctx, &exe, &hub, dry)
    }
}

/// check・dry-run: 登録しているか・apply で登録するかを出す (status と repo list だけを打つ)。
fn report(ctx: &mut Ctx, exe: &Path, hub: &Path, dry: bool) -> Outcome {
    let tag = |text: String| {
        if dry {
            format!("[dry-run] {text}")
        } else {
            text
        }
    };
    let seen = match look(ctx, exe, hub) {
        Ok(s) => s,
        Err(e) => {
            return Outcome::new(
                Kind::Failed,
                tag(format!("{LABEL}を確かめられない: {}", e.text)),
            );
        }
    };
    match seen {
        Seen::Listed(name) => {
            Outcome::new(Kind::Ok, tag(format!("{LABEL}: 登録している ({name})")))
        }
        Seen::Unlisted => Outcome::new(
            Kind::Missing,
            tag(format!(
                "{LABEL}: 登録していない → apply で orca repo add で登録する"
            )),
        ),
        Seen::Stopped | Seen::Unreachable(_) if marked(ctx, hub) => Outcome::new(
            Kind::Ok,
            tag(format!(
                "{LABEL}: 登録している (前の apply で確かめた。Orca に届かないので、今は確かめていない)"
            )),
        ),
        Seen::Stopped => {
            let o = Outcome::new(
                Kind::Missing,
                tag(format!(
                    "{LABEL}: Orca が止まっていて、登録したか分からない → apply で Orca を起こし (orca open)、登録していなければ登録する"
                )),
            );
            if ctx.in_ssh() { o.note(SSH_NOTE) } else { o }
        }
        Seen::Unreachable(state) => Outcome::new(
            Kind::Missing,
            tag(format!(
                "{LABEL}: Orca に届かず、登録したか分からない ({state}) → apply で届くのを待って確かめ、登録していなければ登録する"
            )),
        ),
    }
}

/// apply: 登録していなければ登録する (止まっている Orca は、印が無いときだけ起こす)。
fn register(ctx: &mut Ctx, exe: &Path, hub: &Path) -> Outcome {
    let manual =
        |why: &str| Outcome::new(Kind::Manual, format!("{LABEL}: {why}")).note(register_note(hub));
    let seen = match look(ctx, exe, hub) {
        Ok(s) => s,
        Err(e) => return manual(&e.text),
    };
    let woke = matches!(seen, Seen::Stopped);
    let seen = match seen {
        Seen::Stopped | Seen::Unreachable(_) if marked(ctx, hub) => {
            return Outcome::new(
                Kind::Ok,
                format!(
                    "{LABEL}: 登録している (前の apply で確かめた。Orca に届かないので、起こさずに済ませた)"
                ),
            );
        }
        Seen::Stopped if ctx.in_ssh() => {
            return Outcome::new(
                Kind::Manual,
                format!(
                    "{LABEL}: SSH の会話なので Orca を起こさない (Orca が止まっていて、登録したか分からない)"
                ),
            )
            .note(SSH_NOTE)
            .note(register_note(hub));
        }
        Seen::Stopped | Seen::Unreachable(_) => {
            if woke && let Err(why) = open(ctx, exe) {
                return manual(&why);
            }
            if let Err(why) = wait_reachable(ctx, exe) {
                return manual(&why);
            }
            match listed(ctx, exe, hub) {
                Ok(Some(name)) => Seen::Listed(name),
                Ok(None) => Seen::Unlisted,
                Err(e) => return manual(&e.text),
            }
        }
        s => s,
    };
    let after = if woke {
        "。Orca を起こして確かめた"
    } else {
        ""
    };
    match seen {
        Seen::Listed(name) => kept(ctx, hub, format!("{LABEL}: 登録している ({name}{after})")),
        Seen::Unlisted => {
            // 前に確かめた印があっても、動いている Orca の一覧に無い。登録が落ちたら、次の apply が確かめ直す
            forget_mark(ctx);
            let path = hub.to_string_lossy().into_owned();
            if let Err(e) = orca(
                ctx,
                exe,
                &["repo", "add", "--path", &path, "--json"],
                ADD_SECS,
            ) {
                return manual(&e.text);
            }
            match listed(ctx, exe, hub) {
                Ok(Some(name)) => kept(ctx, hub, format!("{LABEL}: 登録した ({name}{after})")),
                Ok(None) => manual(
                    "orca repo add は通ったが、orca repo list にハブが出ない (Orca の画面の一覧を見る)",
                ),
                Err(e) => manual(&e.text),
            }
        }
        Seen::Stopped | Seen::Unreachable(_) => manual("Orca に届かない"),
    }
}

/// 登録を確かめた行 (印を書く。書けなければ ※ に添える)。
fn kept(ctx: &Ctx, hub: &Path, text: String) -> Outcome {
    let o = Outcome::new(Kind::Ok, text);
    match write_mark(ctx, hub) {
        Ok(()) => o,
        Err(why) => o.note(why),
    }
}

/// Orca から見たハブの登録。
enum Seen {
    /// 一覧にある (Orca の一覧の名前)
    Listed(String),
    /// Orca は答えたが、一覧に無い
    Unlisted,
    /// Orca が止まっている
    Stopped,
    /// Orca は動いているが runtime に届かない (起動中・更新で起こし直している)。状態の字
    Unreachable(String),
}

/// `orca status` で runtime に届けば、`orca repo list` でハブを探す。
fn look(ctx: &mut Ctx, exe: &Path, hub: &Path) -> Result<Seen, CliError> {
    ctx.say(format!("+ {} status --json", exe.display()));
    let st = status(ctx.sys, exe, READ_SECS)?;
    if !st.reachable {
        return Ok(if st.running {
            Seen::Unreachable(st.describe())
        } else {
            Seen::Stopped
        });
    }
    Ok(match listed(ctx, exe, hub)? {
        Some(name) => Seen::Listed(name),
        None => Seen::Unlisted,
    })
}

/// `orca open` で止まっている Orca を起こす (窓が 15 秒で出なくても、runtime は起きかけているので待つ側へ進む)。
fn open(ctx: &mut Ctx, exe: &Path) -> Result<(), String> {
    ctx.say("Orca が止まっていて、登録を確かめた印も無いので、Orca を起こす (orca open。前面は取らない)");
    match orca(ctx, exe, &["open", "--json"], OPEN_SECS) {
        Ok(_) => Ok(()),
        Err(e) if e.code.as_deref() == Some("runtime_open_timeout") => {
            ctx.say(format!("!! {}。runtime に届くのを待つ", e.text));
            Ok(())
        }
        Err(e) => Err(e.text),
    }
}

/// Orca の runtime に届くまで `orca status` を見直す ([`WAIT_SECS`] まで)。
fn wait_reachable(ctx: &mut Ctx, exe: &Path) -> Result<(), String> {
    ctx.say(format!(
        "Orca の runtime に届くのを待つ ({POLL_SECS} 秒ごとに orca status --json。{WAIT_SECS} 秒まで)"
    ));
    let deadline = Instant::now() + Duration::from_secs(WAIT_SECS);
    let mut last = String::new();
    for i in 0..=(WAIT_SECS / POLL_SECS) {
        if i > 0 {
            ctx.sys.sleep(Duration::from_secs(POLL_SECS));
        }
        match status(ctx.sys, exe, POLL_READ_SECS) {
            Ok(st) if st.reachable => return Ok(()),
            Ok(st) => last = st.describe(),
            Err(e) => last = e.text,
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    Err(format!(
        "Orca の runtime に {WAIT_SECS} 秒で届かない ({last})"
    ))
}

/// `orca status` の答えのうち、Orca が動いているか (`app.running`)・runtime に届くか (`runtime.reachable`) と、runtime の状態。
pub(super) struct Status {
    pub(super) running: bool,
    pub(super) reachable: bool,
    state: String,
}

impl Status {
    pub(super) fn describe(&self) -> String {
        format!("app.running {}・runtime {}", self.running, self.state)
    }
}

pub(super) fn status(sys: &dyn Sys, exe: &Path, secs: u64) -> Result<Status, CliError> {
    let v = orca_json(sys, exe, &["status", "--json"], secs)?;
    Ok(Status {
        running: v["app"]["running"].as_bool() == Some(true),
        reachable: v["runtime"]["reachable"].as_bool() == Some(true),
        state: v["runtime"]["state"].as_str().unwrap_or("?").to_string(),
    })
}

/// `orca repo list` の、このマシンの repo のうちハブの登録の名前。無ければ None。
fn listed(ctx: &mut Ctx, exe: &Path, hub: &Path) -> Result<Option<String>, CliError> {
    let v = orca(ctx, exe, &["repo", "list", "--json"], READ_SECS)?;
    Ok(v["repos"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| this_machine(r) && r["path"].as_str().is_some_and(|p| same_hub(p, hub)))
        .map(|r| r["displayName"].as_str().unwrap_or("?").to_string()))
}

/// このマシンの repo か (SSH 先の repo は connectionId、別のマシンの Orca の repo は executionHostId を持つ)。
fn this_machine(repo: &Value) -> bool {
    repo["connectionId"].as_str().is_none_or(str::is_empty)
        && repo["executionHostId"]
            .as_str()
            .is_none_or(|h| h.is_empty() || h == "local")
}

/// Orca が登録したパス `registered` がハブか: 大文字小文字・`/` と `\`・末尾の区切りを見ずに同じ字か、どちらも実パスに解いて同じ。
fn same_hub(registered: &str, hub: &Path) -> bool {
    path_key(registered, true) == path_key(&hub.to_string_lossy(), true)
        || same_path(Path::new(registered), hub)
}

fn mark_path(ctx: &Ctx) -> PathBuf {
    ctx.state_dir.join(REGISTERED_FILE)
}

/// 前の apply がハブの登録を確かめた印があるか (印のハブの場所が今のハブと同じ)。
fn marked(ctx: &Ctx, hub: &Path) -> bool {
    std::fs::read_to_string(mark_path(ctx))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v["hub"].as_str().map(|h| same_hub(h, hub)))
        .unwrap_or(false)
}

/// 印を書く (同じ中身なら書かない)。書けなければわけ。
fn write_mark(ctx: &Ctx, hub: &Path) -> Result<(), String> {
    let path = mark_path(ctx);
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&json!({"hub": hub.to_string_lossy()})).unwrap_or_default()
    );
    if std::fs::read_to_string(&path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    fsutil::write_atomic(&path, text.as_bytes()).map_err(|e| {
        format!(
            "登録を確かめた印 {} を書けない ({e})。次の apply で Orca が止まっていれば、また起こして確かめる",
            path.display()
        )
    })
}

fn forget_mark(ctx: &Ctx) {
    let _ = std::fs::remove_file(mark_path(ctx));
}

/// Orca の CLI が断った・落ちたわけ (`code` は断ったときの `error.code`)。
pub(super) struct CliError {
    code: Option<String>,
    pub(super) text: String,
}

/// 打つコマンドを出してから、`orca <args>` を打つ ([`orca_json`])。
fn orca(ctx: &mut Ctx, exe: &Path, args: &[&str], secs: u64) -> Result<Value, CliError> {
    ctx.say(format!("+ {} {}", exe.display(), args.join(" ")));
    orca_json(ctx.sys, exe, args, secs)
}

/// `orca <args>` を打ち、`--json` の包みの `result` を読む (stdout の頭と末尾にほかの行があっても、最初の `{` から最後の `}` までを読む)。
fn orca_json(sys: &dyn Sys, exe: &Path, args: &[&str], secs: u64) -> Result<Value, CliError> {
    let shown = format!("orca {}", args.join(" "));
    let fail = |text: String| CliError { code: None, text };
    let mut spec = CommandSpec::new(exe)
        .timeout(Duration::from_secs(secs))
        .stdout_only();
    for a in args {
        spec = spec.arg(*a);
    }
    let mut lines: Vec<String> = Vec::new();
    let r = sys.run(&spec, &mut |l| lines.push(l.trim().to_string()));
    match &r.exit {
        Exit::TimedOut => return Err(fail(format!("{shown} が {secs} 秒で返らない"))),
        Exit::SpawnFailed(e) => return Err(fail(format!("{shown} を起こせない ({e})"))),
        _ => {}
    }
    match envelope(&r.output.join("\n")) {
        Some(v) if v["ok"] == json!(true) && r.code() == Some(0) => Ok(v["result"].clone()),
        Some(v) if v["ok"] == json!(false) => {
            let code = v["error"]["code"].as_str().map(str::to_string);
            let message = v["error"]["message"].as_str().unwrap_or_default();
            Err(CliError {
                text: format!(
                    "{shown} が断った ({}: {})",
                    code.as_deref().unwrap_or("?"),
                    message.lines().next().unwrap_or_default().trim()
                ),
                code,
            })
        }
        _ if r.code() != Some(0) => Err(fail(format!(
            "{shown} が落ちた ({:?}): {}",
            r.exit,
            lines
                .iter()
                .find(|l| !l.is_empty())
                .map_or("", String::as_str)
        ))),
        _ => Err(fail(format!("{shown} の出力を JSON として読めない"))),
    }
}

/// stdout の JSON (頭と末尾にほかの行があっても、最初の `{` から最後の `}` までを読む)。
fn envelope(stdout: &str) -> Option<Value> {
    let text = stdout.trim();
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        return Some(v);
    }
    let (start, end) = (text.find('{')?, text.rfind('}')?);
    serde_json::from_str(text.get(start..=end)?).ok()
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - ハブの行: 打つのは手順 pjp-tools が置いた公開の `pjp-hub.exe` の `check`・`init` で、どちらにも `--dir %USERPROFILE%\o --flavor orca` を
    //!   渡す。ハブが無い → check・dry-run は missing、apply は init で作って ok。init が止まる差 (ほかの種類のハブなど) → manual で init を
    //!   打たない。privateSkills のホストで雛形の重ねのファイルが無く、作り済みの Orca のハブの settings.json に skillOverrides があれば、hc-hub と
    //!   同じく打たずに manual。ハブの行には、登録の ※ を添えない
    //! - 登録の行 (2 行目): Orca の CLI は手順 orca-cli-path と同じ置き場の `orca.exe` を絶対パスで打つ
    //!   - Orca が動いていれば `orca repo list --json` でハブを探し、無ければ apply で `orca repo add --path <ハブ> --json` を打って、一覧で
    //!     確かめてから印を書く。登録済みなら打たない。check・dry-run は status と repo list だけを打ち、登録するかを出す
    //!   - Orca が止まっていれば、印があれば起こさずに ok。印が無ければ apply で `orca open --json` で 1 回だけ起こし、runtime に届くのを
    //!     待ってから見る (窓が 15 秒で出ない runtime_open_timeout も待つ)。check・dry-run は起こさずに「分からない」
    //!   - SSH の会話の apply は起こさずに manual (デスクトップの端末で流す ※)
    //!   - 一覧のパスは大文字小文字・区切り・末尾の区切りを見ずに比べ、SSH 先の repo (connectionId)・別のマシンの repo (executionHostId) は数えない
    //!   - 動いている Orca の一覧に無ければ印を消してから登録する (落ちても次の apply が確かめ直す)
    //!   - 登録できない (起こせない・届かない・断った・CLI が無い) → manual で、Orca の画面で登録する ※ を添える (ハブの行は ok のまま)
    //!   - ハブが揃っていなければ登録を見ない (check・dry-run でハブが無ければ「作った後に登録する」)
    //! - gate は windowsOrca と herdrHub の両方。順は pjp-tools・claude-skills・orca・orca-cli-path の後、orca-settings の前

    use super::*;
    use crate::host::{Groups, HostValues, parse};
    use crate::manifest::Roots;
    use crate::process::{CommandSpec, Exit, RunResult};
    use crate::steps::orca_cli_path::{CLI_DIR_REL, CLI_EXE};
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::{Value, json};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    const APPLY: Mode = Mode::Apply { force: false };
    const DRY_RUN: Mode = Mode::DryRun { force: false };

    /// 偽の Orca (CLI の `--json` の答えと、打たれた open・repo add)
    #[derive(Default)]
    struct FakeOrca {
        running: bool,
        /// Orca を起こした後、status が runtime に届かない (起動中の) 答えを返す回数 (`usize::MAX` なら届かないまま)
        warming: usize,
        /// 登録 (パスと connectionId・executionHostId)
        repos: Vec<(String, Option<&'static str>, Option<&'static str>)>,
        /// `orca open` が断る code (起こさない)。None なら起こす
        open_refuses: Option<&'static str>,
        /// 起こすが、窓が 15 秒で出ずに runtime_open_timeout で断る
        open_times_out: bool,
        /// `orca repo add` が断る
        add_refuses: bool,
        /// status の答えを JSON でない字にする
        status_garbled: bool,
        opens: usize,
        adds: Vec<String>,
    }

    impl FakeOrca {
        fn reachable(&self) -> bool {
            self.running && self.warming == 0
        }
    }

    fn envelope(result: Value) -> RunResult {
        RunResult {
            exit: Exit::Code(0),
            output: vec![
                json!({"id": "local", "ok": true, "result": result, "_meta": {"runtimeId": "r1"}})
                    .to_string(),
            ],
        }
    }

    fn refuse(code: &str, message: &str) -> RunResult {
        RunResult {
            exit: Exit::Code(1),
            output: vec![json!({"id": "local", "ok": false, "error": {"code": code, "message": message}, "_meta": {"runtimeId": null}}).to_string()],
        }
    }

    fn unavailable() -> RunResult {
        refuse(
            "runtime_unavailable",
            "Orca is not running: no runtime metadata\nCheck 'orca status'.",
        )
    }

    /// 偽の Orca に打たれた CLI のコマンドに答える
    fn answer(o: &mut FakeOrca, args: &[String]) -> RunResult {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let ready = json!({"app": {"running": true, "pid": 1}, "runtime": {"state": "ready", "reachable": true, "runtimeId": "r1", "appVersion": "1.4.307"}, "graph": {"state": "ready"}});
        match args.as_slice() {
            ["status", "--json"] => {
                if o.status_garbled {
                    return RunResult {
                        exit: Exit::Code(0),
                        output: vec!["Orca 1.4.307".to_string()],
                    };
                }
                if o.running && o.warming > 0 {
                    o.warming = o.warming.saturating_sub(1);
                    return envelope(
                        json!({"app": {"running": true, "pid": 1}, "runtime": {"state": "starting", "reachable": false, "runtimeId": null}, "graph": {"state": "starting"}}),
                    );
                }
                if o.running {
                    envelope(ready)
                } else {
                    envelope(
                        json!({"target": {"kind": "local"}, "app": {"running": false, "pid": null}, "runtime": {"state": "stale_bootstrap", "reachable": false, "runtimeId": null}, "graph": {"state": "not_running"}}),
                    )
                }
            }
            ["repo", "list", "--json"] => {
                if !o.reachable() {
                    return unavailable();
                }
                let repos: Vec<Value> = o
                    .repos
                    .iter()
                    .map(|(p, conn, host)| json!({"id": "repo-1", "path": p, "displayName": "o", "kind": "git", "connectionId": conn, "executionHostId": host}))
                    .collect();
                envelope(json!({"repos": repos, "repoIconIds": {}}))
            }
            ["open", "--json"] => {
                o.opens += 1;
                if let Some(code) = o.open_refuses {
                    return refuse(code, "Could not determine how to launch Orca.");
                }
                o.running = true;
                if o.open_times_out {
                    return refuse(
                        "runtime_open_timeout",
                        "Timed out waiting for an Orca desktop window. The runtime may still be running headlessly.",
                    );
                }
                envelope(ready)
            }
            ["repo", "add", "--path", path, "--json"] => {
                o.adds.push(path.to_string());
                if !o.reachable() {
                    return unavailable();
                }
                if o.add_refuses {
                    return refuse(
                        "invalid_argument",
                        &format!("Not a valid git repository: {path}"),
                    );
                }
                o.repos.push((path.to_string(), None, None));
                envelope(
                    json!({"repo": {"id": "repo-1", "path": path, "displayName": "o", "kind": "git"}}),
                )
            }
            other => panic!("思わぬ orca のコマンド: {other:?}"),
        }
    }

    struct World {
        t: TempDir,
    }

    impl World {
        /// pjp-tools が pjp-hub.exe を置いた後 (Orca は入っていない)
        fn new() -> Self {
            let t = TempDir::new("orca-hub");
            std::fs::create_dir_all(t.path().join("g").join("dotfiles")).unwrap();
            let w = World { t };
            std::fs::create_dir_all(w.hub_exe().parent().unwrap()).unwrap();
            std::fs::write(w.hub_exe(), "pjp-hub").unwrap();
            w
        }

        /// 手順 orca が Orca を入れた後 (CLI の置き場に orca.exe がある)
        fn with_orca(self) -> Self {
            std::fs::create_dir_all(self.orca_exe().parent().unwrap()).unwrap();
            std::fs::write(self.orca_exe(), "orca").unwrap();
            self
        }

        fn hub_exe(&self) -> PathBuf {
            self.t
                .path()
                .join("home")
                .join("AppData")
                .join("Local")
                .join("dotfiles")
                .join("bin")
                .join(format!("pjp-hub{}", std::env::consts::EXE_SUFFIX))
        }

        fn orca_exe(&self) -> PathBuf {
            crate::context::join_segments(
                &self.t.path().join("home").join("AppData").join("Local"),
                CLI_DIR_REL,
            )
            .join(CLI_EXE)
        }

        fn hub(&self) -> PathBuf {
            self.t.path().join("home").join("o")
        }

        fn mark(&self) -> PathBuf {
            self.t.path().join("state").join(REGISTERED_FILE)
        }

        /// `pjp-hub.exe check` と `init` の答え。どちらも `--dir <Orca のハブ> --flavor orca` を渡されたときだけ答える。Orca の CLI は
        /// `orca` の偽物が答える (無ければ打たれると落ちる)
        fn sys_with(
            &self,
            check: (i32, Vec<&str>),
            init: (i32, Vec<&str>),
            orca: Option<Arc<Mutex<FakeOrca>>>,
        ) -> FakeSys {
            let lines = |v: Vec<&str>| -> Vec<String> { v.iter().map(|s| s.to_string()).collect() };
            let (check_code, check_lines) = (check.0, lines(check.1));
            let (init_code, init_lines) = (init.0, lines(init.1));
            let exe = self.hub_exe();
            let orca_exe = self.orca_exe();
            let hub = self.hub().to_string_lossy().into_owned();
            FakeSys::new(move |c: &CommandSpec| {
                let args = c.args_lossy();
                if c.program == orca_exe {
                    let orca = orca.as_ref().expect("Orca の CLI を打たない場面で打った");
                    return answer(&mut orca.lock().unwrap(), &args);
                }
                assert_eq!(c.program, exe, "公開の pjp-hub.exe を絶対パスで打つ");
                assert_eq!(
                    args[1..],
                    ["--dir", hub.as_str(), "--flavor", "orca"],
                    "{args:?}"
                );
                match args[0].as_str() {
                    "check" => RunResult {
                        exit: Exit::Code(check_code),
                        output: check_lines.clone(),
                    },
                    "init" => RunResult {
                        exit: Exit::Code(init_code),
                        output: init_lines.clone(),
                    },
                    other => panic!("思わぬコマンド: {other:?}"),
                }
            })
        }

        fn sys(&self, check: (i32, Vec<&str>), init: (i32, Vec<&str>)) -> FakeSys {
            self.sys_with(check, init, None)
        }

        /// 作り済みで雛形どおりのハブと、偽の Orca
        fn sys_same(&self, orca: &Arc<Mutex<FakeOrca>>) -> FakeSys {
            self.sys_with((0, vec!["差は無い"]), (0, vec![]), Some(orca.clone()))
        }

        fn run_all_on(
            &self,
            sys: &FakeSys,
            mode: Mode,
            host: HostValues,
        ) -> (Vec<Outcome>, String) {
            let mut out = Vec::new();
            let rows = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("g").join("dotfiles"),
                    roots: Roots::from_home(&self.t.path().join("home")),
                    state_dir: self.t.path().join("state"),
                    host,
                    sys,
                    out: &mut out,
                };
                OrcaHub.run(&mut ctx, mode)
            };
            assert_eq!(rows.len(), 2, "ハブの行と登録の行: {rows:?}");
            (rows, String::from_utf8(out).unwrap())
        }

        fn run_all(&self, sys: &FakeSys, mode: Mode) -> (Vec<Outcome>, String) {
            self.run_all_on(
                sys,
                mode,
                HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            )
        }

        /// ハブの行
        fn run(&self, sys: &FakeSys, mode: Mode) -> Outcome {
            self.run_all(sys, mode).0.remove(0)
        }

        /// 登録の行
        fn register(&self, sys: &FakeSys, mode: Mode) -> Outcome {
            self.run_all(sys, mode).0.remove(1)
        }
    }

    fn orca(state: FakeOrca) -> Arc<Mutex<FakeOrca>> {
        Arc::new(Mutex::new(state))
    }

    /// `pjp-hub.exe init` を打った回数 (call_args は引数を空白でつないだ字)
    fn inits(sys: &FakeSys) -> usize {
        sys.call_args()
            .iter()
            .filter(|a| a.starts_with("init "))
            .count()
    }

    /// 人が Orca の画面で登録する ※ があるか
    fn by_hand(o: &Outcome) -> bool {
        o.notes.iter().any(|n| {
            n.starts_with("[段 2: 画面]")
                && n.contains("Add Project")
                && n.contains("orca repo add --path")
        })
    }

    #[test]
    fn creates_the_orca_hub_then_registers_it() {
        let w = World::new().with_orca();
        let hub = w.hub().to_string_lossy().into_owned();
        let o = orca(FakeOrca {
            running: true,
            ..FakeOrca::default()
        });
        let sys = w.sys_with(
            (1, vec![&format!("差: {hub} が無い")]),
            (0, vec!["git init した"]),
            Some(o.clone()),
        );
        for mode in [Mode::Check, DRY_RUN] {
            let (rows, _) = w.run_all(&sys, mode);
            assert_eq!(rows[0].kind, Kind::Missing, "{mode:?} {rows:?}");
            assert!(rows[0].text.contains("Orca のハブが無い"), "{rows:?}");
            assert!(
                rows[0].notes.is_empty(),
                "ハブの行に登録の ※ を添えない: {rows:?}"
            );
            assert_eq!(rows[1].kind, Kind::Missing, "{mode:?} {rows:?}");
            assert!(rows[1].text.contains("ハブを作った後"), "{rows:?}");
        }
        assert_eq!(inits(&sys), 0);
        assert!(
            !sys.calls().iter().any(|c| c.program == w.orca_exe()),
            "ハブが無い間の check・dry-run は Orca に聞かない: {:?}",
            sys.call_args()
        );
        let (rows, out) = w.run_all(&sys, APPLY);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert!(rows[0].notes.is_empty(), "{rows:?}");
        assert_eq!(inits(&sys), 1);
        assert!(
            out.contains(&format!(
                "Orca のハブ: {hub} (pjp-hub.exe init --flavor orca)"
            )),
            "{out}"
        );
        assert_eq!(rows[1].kind, Kind::Ok, "{rows:?}");
        assert!(rows[1].text.contains("登録した"), "{rows:?}");
        assert_eq!(o.lock().unwrap().adds, vec![hub.clone()]);
        assert_eq!(o.lock().unwrap().opens, 0, "動いている Orca は起こさない");
        assert!(
            out.contains(&format!(
                "{} repo add --path {hub} --json",
                w.orca_exe().display()
            )),
            "打つコマンドを出す: {out}"
        );
    }

    /// 作り済みのハブを、動いている Orca に登録し、登録を確かめた印を書く。登録済みなら打たず、印があれば止まっている Orca を起こさない
    #[test]
    fn registers_with_a_running_orca_and_keeps_a_mark() {
        let w = World::new().with_orca();
        let hub = w.hub().to_string_lossy().into_owned();
        let o = orca(FakeOrca {
            running: true,
            ..FakeOrca::default()
        });
        let sys = w.sys_same(&o);
        let r = w.register(&sys, Mode::Check);
        assert_eq!(r.kind, Kind::Missing, "{r:?}");
        assert!(r.text.contains("登録していない"), "{r:?}");
        assert!(r.text.contains("orca repo add"), "{r:?}");
        let r = w.register(&sys, DRY_RUN);
        assert_eq!(r.kind, Kind::Missing, "{r:?}");
        assert!(r.text.starts_with("[dry-run] "), "{r:?}");
        assert!(
            o.lock().unwrap().adds.is_empty(),
            "check と dry-run は登録しない"
        );
        assert!(!w.mark().exists(), "check と dry-run は印を書かない");
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Ok, "{r:?}");
        assert!(r.notes.is_empty(), "{r:?}");
        assert_eq!(o.lock().unwrap().adds, vec![hub.clone()]);
        let mark: Value =
            serde_json::from_str(&std::fs::read_to_string(w.mark()).unwrap()).unwrap();
        assert_eq!(mark, json!({"hub": hub}));
        // 登録済みなら打たない (check も ok)
        for mode in [Mode::Check, APPLY] {
            let r = w.register(&sys, mode);
            assert_eq!(r.kind, Kind::Ok, "{mode:?} {r:?}");
            assert!(r.text.contains("登録している"), "{r:?}");
        }
        assert_eq!(o.lock().unwrap().adds.len(), 1);
        // ユーザーが Orca を終えた後: 印があれば起こさずに ok (check も)
        o.lock().unwrap().running = false;
        for mode in [Mode::Check, DRY_RUN, APPLY] {
            let r = w.register(&sys, mode);
            assert_eq!(r.kind, Kind::Ok, "{mode:?} {r:?}");
            assert!(r.text.contains("前の apply で確かめた"), "{r:?}");
        }
        assert_eq!(o.lock().unwrap().opens, 0, "印があれば起こさない");
    }

    /// 止まっている Orca は、印が無いときだけ apply で 1 回起こし、登録済み (字の違うパス) なら登録せずに印を書く
    #[test]
    fn wakes_a_stopped_orca_only_until_the_mark_is_written() {
        let w = World::new().with_orca();
        let upper = w.hub().to_string_lossy().to_uppercase().replace('/', "\\") + "\\";
        let o = orca(FakeOrca {
            repos: vec![(upper, None, Some("local"))],
            ..FakeOrca::default()
        });
        let sys = w.sys_same(&o);
        for mode in [Mode::Check, DRY_RUN] {
            let r = w.register(&sys, mode);
            assert_eq!(r.kind, Kind::Missing, "{mode:?} {r:?}");
            assert!(
                r.text.contains("止まっていて、登録したか分からない"),
                "{r:?}"
            );
            assert!(r.text.contains("orca open"), "{r:?}");
        }
        assert_eq!(o.lock().unwrap().opens, 0, "check と dry-run は起こさない");
        let (rows, out) = w.run_all(&sys, APPLY);
        assert_eq!(rows[1].kind, Kind::Ok, "{rows:?}");
        assert!(rows[1].text.contains("登録している"), "{rows:?}");
        assert!(rows[1].text.contains("Orca を起こして確かめた"), "{rows:?}");
        assert!(out.contains("open --json"), "{out}");
        assert_eq!(o.lock().unwrap().opens, 1);
        assert!(
            o.lock().unwrap().adds.is_empty(),
            "登録済みなら repo add を打たない"
        );
        assert!(w.mark().exists());
        // 次の apply で Orca が止まっていても、もう起こさない
        o.lock().unwrap().running = false;
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Ok, "{r:?}");
        assert_eq!(o.lock().unwrap().opens, 1);
    }

    /// 起こした Orca の窓が 15 秒で出なくても (runtime_open_timeout)、runtime に届くまで待ってから登録する
    #[test]
    fn waits_for_a_slow_orca_and_registers() {
        let w = World::new().with_orca();
        let o = orca(FakeOrca {
            open_times_out: true,
            warming: 3,
            ..FakeOrca::default()
        });
        let sys = w.sys_same(&o);
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Ok, "{r:?}");
        assert!(r.text.contains("登録した"), "{r:?}");
        assert_eq!(o.lock().unwrap().opens, 1);
        assert_eq!(o.lock().unwrap().adds.len(), 1);
        assert_eq!(sys.sleeps().len(), 3, "届くまで status を見直す");
        assert!(w.mark().exists());
    }

    /// SSH の会話 (セッション 0) では Orca を起こさない。check はそう予告する
    #[test]
    fn does_not_wake_orca_over_ssh() {
        let w = World::new().with_orca();
        let o = orca(FakeOrca::default());
        let sys = w
            .sys_same(&o)
            .with_env("SSH_CONNECTION", "100.64.0.2 50000 100.64.0.1 22");
        let r = w.register(&sys, Mode::Check);
        assert_eq!(r.kind, Kind::Missing, "{r:?}");
        assert!(r.notes.iter().any(|n| n.contains("SSH の会話")), "{r:?}");
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Manual, "{r:?}");
        assert!(r.text.contains("SSH の会話"), "{r:?}");
        assert!(
            r.notes.iter().any(|n| n.starts_with("[段 1: コマンド]")
                && n.contains("dotfiles apply --steps orca-hub")),
            "{r:?}"
        );
        assert!(by_hand(&r), "{r:?}");
        assert_eq!(o.lock().unwrap().opens, 0);
        assert!(!w.mark().exists());
        // 動いている Orca には SSH の会話からも登録する
        o.lock().unwrap().running = true;
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Ok, "{r:?}");
        assert_eq!(o.lock().unwrap().adds.len(), 1);
    }

    /// 印があっても、動いている Orca の一覧に無ければ印を消してから登録し直す (落ちたら印は残さない)
    #[test]
    fn registers_again_when_a_running_orca_lost_it() {
        let w = World::new().with_orca();
        std::fs::create_dir_all(w.mark().parent().unwrap()).unwrap();
        std::fs::write(
            w.mark(),
            json!({"hub": w.hub().to_string_lossy()}).to_string(),
        )
        .unwrap();
        let o = orca(FakeOrca {
            running: true,
            add_refuses: true,
            ..FakeOrca::default()
        });
        let sys = w.sys_same(&o);
        let (rows, _) = w.run_all(&sys, APPLY);
        assert_eq!(rows[0].kind, Kind::Ok, "ハブの行は ok のまま: {rows:?}");
        assert_eq!(rows[1].kind, Kind::Manual, "{rows:?}");
        assert!(
            rows[1].text.contains("Not a valid git repository"),
            "{rows:?}"
        );
        assert!(by_hand(&rows[1]), "{rows:?}");
        assert!(!w.mark().exists(), "登録できなければ印を消す");
        o.lock().unwrap().add_refuses = false;
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Ok, "{r:?}");
        assert!(w.mark().exists());
    }

    /// 起こせない・届かない・答えが読めないときは、Orca の画面で登録する ※ に戻す
    #[test]
    fn falls_back_to_the_screen_when_orca_does_not_answer() {
        let w = World::new().with_orca();
        // 起こせない
        let o = orca(FakeOrca {
            open_refuses: Some("runtime_open_failed"),
            ..FakeOrca::default()
        });
        let r = w.register(&w.sys_same(&o), APPLY);
        assert_eq!(r.kind, Kind::Manual, "{r:?}");
        assert!(r.text.contains("runtime_open_failed"), "{r:?}");
        assert!(by_hand(&r), "{r:?}");
        assert!(o.lock().unwrap().adds.is_empty());
        // 起こしても runtime に届かない (待つのは上限まで)
        let o = orca(FakeOrca {
            warming: usize::MAX,
            ..FakeOrca::default()
        });
        let sys = w.sys_same(&o);
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Manual, "{r:?}");
        assert!(r.text.contains("届かない"), "{r:?}");
        assert!(by_hand(&r), "{r:?}");
        let sleeps = sys.sleeps().len();
        assert!((1..=30).contains(&sleeps), "{sleeps}");
        assert!(o.lock().unwrap().adds.is_empty());
        // status の答えが読めない (check は failed、apply は manual)
        let o = orca(FakeOrca {
            status_garbled: true,
            ..FakeOrca::default()
        });
        let sys = w.sys_same(&o);
        let r = w.register(&sys, Mode::Check);
        assert_eq!(r.kind, Kind::Failed, "{r:?}");
        assert!(r.text.contains("JSON として読めない"), "{r:?}");
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Manual, "{r:?}");
        assert!(by_hand(&r), "{r:?}");
        assert_eq!(o.lock().unwrap().opens, 0);
        assert!(!w.mark().exists());
    }

    /// SSH 先の repo・別のマシンの repo・ほかのパスは、このハブの登録として数えない
    #[test]
    fn other_machines_and_paths_are_not_the_hub() {
        let w = World::new().with_orca();
        let hub = w.hub().to_string_lossy().into_owned();
        let o = orca(FakeOrca {
            running: true,
            repos: vec![
                (hub.clone(), Some("ssh-target-1"), None),
                (hub.clone(), None, Some("runtime:other-pc")),
                (format!("{hub}x"), None, None),
            ],
            ..FakeOrca::default()
        });
        let sys = w.sys_same(&o);
        assert_eq!(w.register(&sys, Mode::Check).kind, Kind::Missing);
        assert_eq!(w.register(&sys, APPLY).kind, Kind::Ok);
        assert_eq!(o.lock().unwrap().adds, vec![hub]);
    }

    /// Orca の CLI が無い・ハブが揃っていないときは、登録を見ない
    #[test]
    fn skips_the_registration_without_the_cli_or_the_hub() {
        // Orca の CLI が無い (手順 orca が入れていない)
        let w = World::new();
        let sys = w.sys((0, vec!["差は無い"]), (0, vec![]));
        let r = w.register(&sys, Mode::Check);
        assert_eq!(r.kind, Kind::Missing, "{r:?}");
        assert!(r.text.contains("Orca の CLI が無い"), "{r:?}");
        let r = w.register(&sys, APPLY);
        assert_eq!(r.kind, Kind::Manual, "{r:?}");
        assert!(r.text.contains("Orca の CLI が無い"), "{r:?}");
        assert!(by_hand(&r), "{r:?}");
        // ハブの init が止まる (ほかの種類のハブ) → Orca に聞かない
        let w = World::new().with_orca();
        let sys = w.sys(
            (1, vec!["差: C:\\Users\\u\\o は pjp-hc-hub のハブ (…)。このままでは pjp hub init は止まる"]),
            (0, vec![]),
        );
        for mode in [Mode::Check, APPLY] {
            let (rows, _) = w.run_all(&sys, mode);
            assert_eq!(rows[0].kind, Kind::Manual, "{rows:?}");
            assert_eq!(rows[1].kind, Kind::Info, "{rows:?}");
            assert!(rows[1].text.contains("ハブが揃っていない"), "{rows:?}");
        }
    }

    /// 手順 pjp-tools が新しい版を置く前の pjp-hub.exe は --flavor を断る (終了コード 2)。設定の誤りでなく前の版と出し、init を打たない
    #[test]
    fn old_pjp_hub_without_flavor_is_named() {
        let w = World::new();
        let why = "pjp hub check: 知らない引数: --flavor";
        let sys = w.sys((2, vec![why, "使い方:"]), (0, vec![]));
        for mode in [Mode::Check, DRY_RUN] {
            let o = w.run(&sys, mode);
            assert_eq!(o.kind, Kind::Fix, "{mode:?} {o:?}");
            assert!(
                o.text.contains("前の版") && o.text.contains("pjp-tools"),
                "{o:?}"
            );
            assert!(o.notes.iter().any(|n| n == why), "{o:?}");
        }
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(o.text.contains("上の pjp-tools の行を見る"), "{o:?}");
        assert!(!o.text.contains("設定の誤り"), "{o:?}");
        assert_eq!(inits(&sys), 0);
    }

    #[test]
    fn same_and_differences() {
        let w = World::new();
        let sys = w.sys((0, vec!["差は無い"]), (0, vec![]));
        let o = w.run(&sys, APPLY);
        assert_eq!(
            (o.kind, o.text.as_str()),
            (Kind::Ok, "Orca のハブは雛形どおり")
        );
        assert_eq!(inits(&sys), 0);
        let sys = w.sys((1, vec!["差: AGENTS.md が雛形と違う"]), (0, vec![]));
        assert_eq!(w.run(&sys, Mode::Check).kind, Kind::Fix);
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(o.notes.is_empty(), "{o:?}");
        assert_eq!(inits(&sys), 1);
    }

    /// ほかの種類のハブ (~/o に herdr-app と hc のハブがある) など、init が止まる所では init を打たない
    #[test]
    fn stops_where_init_would_stop() {
        let w = World::new();
        let sys = w.sys(
            (
                1,
                vec![
                    "差: C:\\Users\\u\\o は pjp-hc-hub のハブ (git config pjp.hub.skill = pjp-hc-hub。herdr-app と hc のハブなら --flavor hc を付けて打つ)。このままでは pjp hub init は止まる",
                ],
            ),
            (0, vec![]),
        );
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("--flavor hc")), "{o:?}");
        assert_eq!(inits(&sys), 0);
    }

    /// privateSkills のホストで雛形の重ねのファイルが無く、作り済みの Orca のハブに skillOverrides があれば打たない (hc-hub と同じ)
    #[test]
    fn keeps_the_hubs_skill_overrides_without_the_overlay() {
        let w = World::new().with_orca();
        w.t.write(
            "home/o/.claude/settings.json",
            "{\n  \"hooks\": {},\n  \"skillOverrides\": {\n    \"pjp-x\": \"on\"\n  }\n}\n",
        );
        let host = parse(
            "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\nwindowsOrca = true\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let sys = w.sys(
            (1, vec!["差: .claude/settings.json が雛形と違う"]),
            (0, vec![]),
        );
        let (rows, _) = w.run_all_on(&sys, APPLY, host);
        assert_eq!(rows[0].kind, Kind::Manual, "{rows:?}");
        assert_eq!(rows[1].kind, Kind::Info, "{rows:?}");
        assert!(sys.calls().is_empty(), "{:?}", sys.call_args());
    }

    #[test]
    fn runs_after_its_tools_and_before_orca_settings() {
        let i = OrcaHub.info();
        assert_eq!(
            (i.id, i.order, i.gate),
            ("orca-hub", 98, Gate::AllTools(&["windowsOrca", "herdrHub"]))
        );
        assert!(i.ported);
        let ids: Vec<&str> = crate::steps::all().iter().map(|s| s.info().id).collect();
        let at = |id: &str| ids.iter().position(|x| *x == id).unwrap();
        for before in ["claude-skills", "pjp-tools", "orca", "orca-cli-path"] {
            assert!(at(before) < at("orca-hub"), "{before}: {ids:?}");
        }
        assert!(at("orca-hub") < at("orca-settings"), "{ids:?}");
    }

    /// gate の道具は、skill の依存の表の pjp-orca-hub の Windows の並びと同じ (この手順が作るハブの AGENTS.md が読ませる skill を、同じ
    /// ホストに置く)
    #[test]
    fn gate_matches_the_skill_table() {
        let Gate::AllTools(tools) = OrcaHub.info().gate else {
            panic!("gate が AllTools でない");
        };
        // minimum のホストは、どちらの道具も off なので、表の並びが全部 off として出る
        let minimum = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        let mut table = minimum.skill_off_tools("pjp-orca-hub");
        let mut gate = tools.to_vec();
        table.sort_unstable();
        gate.sort_unstable();
        assert_eq!(table, gate);
    }

    /// gate: Orca だけ・ハブだけのホストでは off (Orca のハブの skill と道具が無い)。両方で on
    #[test]
    fn needs_both_orca_and_the_hub() {
        let host =
            |text: &str| parse(text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let gate = OrcaHub.info().gate;
        assert!(
            gate.off_reason(&host("[tools]\nwindowsOrca = true\n"))
                .is_some()
        );
        assert!(
            gate.off_reason(&host(
                "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n"
            ))
            .is_some()
        );
        assert_eq!(
            gate.off_reason(&host(
                "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\nwindowsOrca = true\n"
            )),
            None
        );
        assert_eq!(gate.off_reason(&host("group = \"all\"\n")), None);
    }
}
