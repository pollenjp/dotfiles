//! ask-reason の hook (`ask-reason.exe hook claude|codex|agy`) を、Claude Code・Codex CLI・agy の hook に登録するときの決まり (登録するか・
//! 登録する ask-reason.exe・時間切れ) を 1 か所に持つ (手順ではない)。Linux の `nix/home/modules/ask-reason.nix` (ask-reason.json の hook) と
//! `nix/scripts/bootstrap-{claude-hook,codex-hooks,agy-hooks}.sh` に当たる。
//!
//! hook はエージェントがシェルのコマンドを打つ前と後に動く。前は規則に当たるコマンド (UAC・ブラウザのサインインなど) の前に理由の窓を
//! 出し (待つ規則なら「続ける」を待つ。理由が無ければ断る)、後は窓を閉じる。コマンドは書き換えない。登録するのは ask-reason を入れる
//! ホスト (ホストの値の `[tools] windowsAskReason`。手順 ask-reason が入れる) だけで、ほかのホストでは dotfiles が置いたもの (既定の置き場所の
//! ask-reason.exe を指すもの) を外し、手で登録したものは残す。
//!
//! Claude Code の PreToolUse は `onFailure: "block"` (hook が落ちる・時間切れならコマンドを止める) なので、ask-reason.exe が起きない
//! (まだ入っていない・Smart App Control に止められた) のに登録すると、全部の shell のコマンドが止まる。そのため switch が on でも、
//! 置き場所の ask-reason.exe が `--version` に「ask-reason <版>」と答えるときだけ登録し、答えなければ登録せずに (前に登録したものも
//! 外して) 締めの行に知らせる。手順 ask-reason (order 49) が hook の手順 (order 50) より先に入れるので、初めての apply でも登録まで進む。
//!
//! hook の command は Install-AskReason.ps1 の既定の置き場所の ask-reason.exe (版を上げても変わらないので、登録は書き換わらず Codex の
//! 信頼も外れない)。Linux のように世代に属さない入口を挟まないのは、exe を消すのが人のアンインストール (と、入れ替えの数秒) だけで、
//! home-manager の世代の切り替えのように hook の手順と離れて消えることが無いため (アンインストールの順は win/README.md の「ask-reason の
//! hook」)。timeout は ask-reason の README の「Hooks」の形: 前は答えを待つ 60 秒より長い 90 秒、後は 30 秒。

use crate::context::{Ctx, join_segments};
use crate::process::{CommandSpec, Exit};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 置き場所の ask-reason.exe の名前 (前に登録した hook を見分けるのに使う。大文字小文字は問わない)
pub const EXE_NAME: &str = "ask-reason.exe";

// dotfiles-ref.LINT.IfChange(timeouts)
/// コマンドの前の hook の時間切れ (秒)。窓が答えを待つ 60 秒より長くする (短いと、待っている間に hook が切られる)
pub const PRE_TIMEOUT_SECS: u64 = 90;

/// コマンドの後の hook の時間切れ (秒)。窓を閉じて記録を書くだけ
pub const POST_TIMEOUT_SECS: u64 = 30;
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-codex-hooks.sh:ask-reason-timeouts, nix/scripts/bootstrap-agy-hooks.sh:ask-reason-timeouts)

/// `--version` を待つ上限。答えなければ起きないとみなす
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/// Install-AskReason.ps1 の既定の置き場所 (`%LOCALAPPDATA%\Programs\ask-reason`) の ask-reason.exe
// dotfiles-ref.LINT.IfChange(install-dir)
pub fn exe(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, "Programs/ask-reason").join(EXE_NAME)
}
// dotfiles-ref.LINT.ThenChange(win/ask-reason/Install-AskReason.ps1:install-dir, nix/home/modules/ask-reason.nix:install-dir)

/// このホストで ask-reason の hook をどうするか
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 登録しない (switch が off。前に登録したものは外す)
    Off,
    /// この ask-reason.exe で登録する
    On(PathBuf),
    /// switch は on だが、ask-reason.exe が起きないので登録しない (前に登録したものは外す)。わけを締めの行に出す
    NotReady(String),
}

impl Wanted {
    /// 登録する ask-reason.exe (登録しないなら None)
    pub fn exe(&self) -> Option<&Path> {
        match self {
            Wanted::On(p) => Some(p),
            _ => None,
        }
    }

    /// 締めの行に添える文 (登録しないわけ。登録するか、switch が off なら None)
    pub fn note(&self) -> Option<String> {
        match self {
            Wanted::NotReady(why) => Some(format!(
                "ask-reason の hook を登録しない (前に登録したものは外す): {why}。手順 ask-reason (dotfiles apply) で入れると、次の apply で登録する \
                 (Claude Code の PreToolUse は onFailure block なので、起きない ask-reason.exe を登録すると、全部の shell のコマンドが止まる)"
            )),
            _ => None,
        }
    }
}

/// このホストで ask-reason の hook をどうするか (switch が on なら、置き場所の ask-reason.exe に `--version` を聞く)
pub fn wanted(ctx: &Ctx) -> Wanted {
    if !ctx.host.tool("windowsAskReason") {
        return Wanted::Off;
    }
    let exe = exe(ctx);
    match probe(ctx, &exe) {
        Ok(()) => Wanted::On(exe),
        Err(why) => Wanted::NotReady(why),
    }
}

/// ask-reason.exe が起きて `--version` に「ask-reason <版>」と答えるか。答えなければ、わけ
fn probe(ctx: &Ctx, exe: &Path) -> Result<(), String> {
    if let Some(cache) = ctx.sys.cache() {
        return cache.ask_reason_probe(exe, || probe_uncached(ctx, exe));
    }
    probe_uncached(ctx, exe)
}

fn probe_uncached(ctx: &Ctx, exe: &Path) -> Result<(), String> {
    if !exe.is_file() {
        return Err(format!("{} が無い", exe.display()));
    }
    let spec = CommandSpec::new(exe)
        .arg("--version")
        .stdout_only()
        .timeout(PROBE_TIMEOUT);
    let r = ctx.sys.run(&spec, &mut |_| {});
    let answered = r
        .output
        .iter()
        .any(|l| l.trim_start().starts_with("ask-reason "));
    match r.code() {
        Some(0) if answered => Ok(()),
        _ => Err(format!(
            "{} --version が答えない ({}。Smart App Control に止められたかもしれない)",
            exe.display(),
            match &r.exit {
                Exit::Code(c) => format!("終了コード {c}"),
                Exit::SpawnFailed(e) => format!("起こせなかった: {e}"),
                Exit::TimedOut => format!("{} 秒で答えない", PROBE_TIMEOUT.as_secs()),
                Exit::NoCode => "終了コードが無い".to_string(),
            }
        )),
    }
}

#[cfg(test)]
pub mod test_support {
    //! 3 つの hook の手順の試験で、ask-reason を入れたホストを作るもの

    use crate::process::{CommandSpec, Exit, RunResult};

    /// ask-reason を入れたホストの値
    pub const HOST: &str = "[tools]\nwindowsAskReason = true\n";

    /// ask-reason.exe の `--version` にだけ「ask-reason 0.2.0」と答える偽の口の答え (ほかのコマンドは試験を落とす)
    pub fn answer(spec: &CommandSpec) -> RunResult {
        let name = spec
            .program
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        assert_eq!(
            name,
            super::EXE_NAME,
            "ask-reason.exe のほかを打った: {spec:?}"
        );
        assert_eq!(spec.args_lossy(), vec!["--version"], "{spec:?}");
        RunResult {
            exit: Exit::Code(0),
            output: vec!["ask-reason 0.2.0".to_string()],
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 登録するのは windowsAskReason が on のホストだけで、ask-reason.exe は %LOCALAPPDATA%\Programs\ask-reason の下
    //! - on でも、ask-reason.exe が無い・--version が 0 で「ask-reason <版>」と答えない (起こせない・別の答え・0 でない) なら登録しない。
    //!   わけを締めの行の文にし、その文は onFailure block のわけを添える
    //! - off のホストでは ask-reason.exe を起こさない

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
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

    #[test]
    fn wanted_only_on_hosts_with_the_switch_and_a_working_exe() {
        let t = TempDir::new("ask-reason-hook");
        // off のホストでは ask-reason.exe を起こさない
        let never = FakeSys::new(|_| unreachable!());
        for host in [
            "",
            "[tools]\nwindowsAskReason = false\n",
            "group = \"all\"\n[tools]\nwindowsAskReason = false\n",
        ] {
            let mut out = Vec::new();
            let ctx = ctx_with(&t, &never, host, &mut out);
            assert_eq!(wanted(&ctx), Wanted::Off, "{host}");
            assert_eq!(wanted(&ctx).note(), None);
        }
        // on で ask-reason.exe が無い: 起こさずに NotReady
        let mut out = Vec::new();
        let ctx = ctx_with(&t, &never, test_support::HOST, &mut out);
        let exe = exe(&ctx);
        assert_eq!(
            exe,
            t.path()
                .join("home/AppData/Local/Programs/ask-reason/ask-reason.exe")
        );
        let w = wanted(&ctx);
        assert!(
            matches!(&w, Wanted::NotReady(why) if why.contains("が無い")),
            "{w:?}"
        );
        let note = w.note().unwrap();
        assert!(
            note.contains("onFailure block") && note.contains("手順 ask-reason"),
            "{note}"
        );
        assert_eq!(w.exe(), None);

        // 置き場所にあり、--version に答える: 登録する
        t.write("home/AppData/Local/Programs/ask-reason/ask-reason.exe", "x");
        let ok = FakeSys::new(test_support::answer);
        let mut out = Vec::new();
        let ctx = ctx_with(&t, &ok, test_support::HOST, &mut out);
        assert_eq!(wanted(&ctx), Wanted::On(exe.clone()));
        assert_eq!(wanted(&ctx).exe(), Some(exe.as_path()));
        assert_eq!(ok.calls.borrow()[0].timeout, Some(PROBE_TIMEOUT));
        // all のグループの既定でも on (Windows の道具は all で on)
        let mut out = Vec::new();
        let ctx = ctx_with(&t, &ok, "group = \"all\"\n", &mut out);
        assert_eq!(wanted(&ctx), Wanted::On(exe.clone()));

        // 起こせない・0 でない・違う答え: 登録しない
        for (exit, output, want) in [
            (
                Exit::SpawnFailed("blocked".into()),
                vec![],
                "起こせなかった: blocked",
            ),
            (
                Exit::Code(1),
                vec!["ask-reason 0.2.0".to_string()],
                "終了コード 1",
            ),
            (
                Exit::Code(0),
                vec!["something else".to_string()],
                "終了コード 0",
            ),
            (Exit::TimedOut, vec![], "秒で答えない"),
        ] {
            let sys = FakeSys::new(move |_| RunResult {
                exit: exit.clone(),
                output: output.clone(),
            });
            let mut out = Vec::new();
            let ctx = ctx_with(&t, &sys, test_support::HOST, &mut out);
            let w = wanted(&ctx);
            assert!(
                matches!(&w, Wanted::NotReady(why) if why.contains(want) && why.contains("--version が答えない")),
                "{w:?}"
            );
        }
    }
}
