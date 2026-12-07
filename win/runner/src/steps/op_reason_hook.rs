//! op-reason の SSH の理由の hook (`op-reason.exe --hook claude|codex|agy`。0.10.0 から) を、エージェントの hook に登録するときの決まり。
//! 登録するのは手順 claude-hook (Claude Code の settings.json)・codex-hooks (Codex CLI の hooks.json)・agy-hooks (agy の hooks.json) で、
//! ここはその 3 つが同じに読む値だけを持つ (手順ではない)。Linux の `nix/home/modules/op-reason.nix` (op-reason.json の hook) と
//! `nix/scripts/bootstrap-{claude-hook,codex-hooks,agy-hooks}.sh` に当たる。
//!
//! hook はエージェントがシェルのコマンドを打つ前に動き、理由 (`OPREASON_SSH_REASON`) の無いコマンドの頭に tool の説明を理由として付け
//! (Codex は説明の欄が無いので付けない)、ssh が見えるコマンドに理由が無ければ止め、`%LOCALAPPDATA%\op-reason\hook.json` (win/manifest.toml が
//! 配る) の forward の道具 (hc exec) に `--env` で理由を渡す。理由が見えるのは SSH の中継の窓だけなので、登録するのは中継を使うホスト
//! (ホストの値の `[tools] opReasonSshRelay`。1Password の switch も要る) だけで、ほかのホストでは前に登録したものを外す。
//! hook の command は Install-OpReason.ps1 の既定の置き場所の op-reason.exe (版を上げても変わらない。Codex は hook の中身の hash で信頼を
//! 覚えるので、版上げで信頼し直さずに済む)。

use crate::context::{Ctx, join_segments};
use std::path::PathBuf;

/// 置き場所の op-reason.exe の名前 (前に登録した hook を見分けるのに使う。大文字小文字は問わない)
pub const EXE_NAME: &str = "op-reason.exe";

/// hook の時間切れ (秒)。op-reason の README の登録の形と同じ
pub const TIMEOUT_SECS: u64 = 10;

/// Install-OpReason.ps1 の既定の置き場所 (`%LOCALAPPDATA%\Programs\op-reason`) の op-reason.exe
pub fn exe(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, "Programs/op-reason").join(EXE_NAME)
}

/// このホストで登録する hook の op-reason.exe (SSH の中継を使うホストだけ)。None なら前に登録したものを外す
pub fn wanted(ctx: &Ctx) -> Option<PathBuf> {
    ctx.host.ssh_relay().map(|_| exe(ctx))
}

/// 置き場所に op-reason.exe が無いときに締めの行へ添える文 (登録はする。手順 op-reason が入れる)
pub fn missing_note(exe: &std::path::Path) -> String {
    format!(
        "op-reason の SSH の理由の hook の {} が無い。手順 op-reason が入れる (dotfiles apply)。入るまで hook は起きず、tool は止めない",
        exe.display()
    )
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 登録するのは SSH の中継を使うホスト (opReasonSshRelay と onePassword が on) だけで、op-reason.exe は %LOCALAPPDATA%\Programs\op-reason の下

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    #[test]
    fn wanted_only_on_relay_hosts() {
        let t = TempDir::new("op-reason-hook");
        let sys = FakeSys::new(|_| unreachable!());
        let host =
            |text: &str| parse(text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let relay = "[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n";
        for (text, want) in [
            (relay, true),
            ("[tools]\nonePassword = true\n", false),
            ("", false),
        ] {
            let mut out = Vec::new();
            let ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: host(text),
                sys: &sys,
                out: &mut out,
            };
            assert_eq!(wanted(&ctx).is_some(), want, "{text}");
            assert_eq!(
                exe(&ctx),
                t.path()
                    .join("home/AppData/Local/Programs/op-reason/op-reason.exe")
            );
        }
    }
}
