//! one-password (order 50): このホストで 1Password を使うか (ホストの値の `[tools] onePassword`) を
//! `%USERPROFILE%\.local\state\dotfiles\one-password.json` に書く。
//!
//! Linux の home/modules/agents.nix が `dotfiles.onePassword.enable` から書く中身と同じ (`{"enable":<bool>}` と改行。`json`)。
//! `false` は「シークレットの値をファイルに平文で書かない」決まりを努力義務に緩めてよいホストの印で、ファイルが無い・読めない・`enable` が
//! 真偽値でないときは `true` と同じ (厳しい側) に扱われる。そのため off のホストにも書く (無いのは dotfiles が古い印)。置き場はホームからの
//! 固定の場所 (`XDG_STATE_HOME` を見ない)。
//!
//! 見るのは `onePassword` だけ (WSL の op の wrapper と Windows の op-reason・1Password CLI を入れる switch)。デスクトップアプリの
//! `windowsOnePassword` は見ない (op が使えるかは onePassword で決まる。デスクトップアプリだけでは op の参照を解けない)。
//! dotfiles が持つ生成物なので、違えば書き直す (`generated::sync`)。

use super::{Gate, Mode, Outcome, Step, StepInfo, generated};
use crate::context::{Ctx, join_segments};
use crate::host::HostValues;

/// 置き先 (ホームからの相対。`XDG_STATE_HOME` を見ない固定の場所)
pub const REL: &str = ".local/state/dotfiles/one-password.json";

/// 書く中身。Nix の `builtins.toJSON { enable = <bool>; } + "\n"` と同じバイト列
pub fn json(host: &HostValues) -> String {
    format!("{{\"enable\":{}}}\n", host.tool("onePassword"))
}

pub struct OnePassword;

impl Step for OnePassword {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "one-password",
            order: 50,
            title: "このホストで 1Password を使うか ([tools] onePassword) を one-password.json に書く (false のホストでは skill pjp-secrets の「ファイルに平文で書かない」が努力義務になる)",
            // off のホストにも書く (無いと skill が厳しい側に倒れる)。Linux の agents.nix もエージェントの有無によらず書く
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let path = join_segments(&ctx.roots.user_profile, REL);
        let desired = json(&ctx.host);
        vec![generated::sync(
            ctx,
            mode,
            &path,
            desired.as_bytes(),
            "one-password.json",
        )]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - ホストの値の [tools] onePassword から %USERPROFILE%\.local\state\dotfiles\one-password.json を書く (check と dry-run は書かない。apply で作る。
    //!   同じなら揃っている。違えば書き直す)。off でも {"enable":false} を書く。グループの既定 (all は on・minimum は off) も効く
    //! - windowsOnePassword (デスクトップアプリ) は見ない
    //! - 手順はいつも on

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::report::Kind;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn host(text: &str) -> HostValues {
        parse(text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap()
    }

    fn run_with(t: &TempDir, host_text: &str, mode: Mode) -> Vec<Outcome> {
        let roots = Roots::from_home(&t.path().join("home"));
        let sys = FakeSys::new(|c| panic!("外のコマンドは打たない: {:?}", c.args_lossy()));
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            state_dir: t.path().join("state"),
            roots,
            host: host(host_text),
            sys: &sys,
            out: &mut out,
        };
        OnePassword.run(&mut ctx, mode)
    }

    #[test]
    fn writes_the_switch() {
        let t = TempDir::new("one-password");
        let path = t
            .path()
            .join("home")
            .join(".local")
            .join("state")
            .join("dotfiles")
            .join("one-password.json");
        let on = "[tools]\nonePassword = true\n";
        let rows = run_with(&t, on, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        let rows = run_with(&t, on, Mode::DryRun { force: false });
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        assert!(!path.exists());
        let rows = run_with(&t, on, Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"enable\":true}\n"
        );
        let rows = run_with(&t, on, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        // off にすると {"enable":false} に書き直す (ファイルは消さない)
        let off = "[tools]\nonePassword = false\n";
        let rows = run_with(&t, off, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Fix, "{rows:?}");
        let rows = run_with(&t, off, Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"enable\":false}\n"
        );
    }

    #[test]
    fn follows_the_group_default_and_ignores_the_desktop_app() {
        assert_eq!(json(&host("group = \"all\"\n")), "{\"enable\":true}\n");
        assert_eq!(json(&host("group = \"minimum\"\n")), "{\"enable\":false}\n");
        assert_eq!(
            json(&host(
                "group = \"minimum\"\n[tools]\nwindowsOnePassword = true\n"
            )),
            "{\"enable\":false}\n"
        );
    }

    #[test]
    fn always_on() {
        assert_eq!(OnePassword.info().gate, Gate::Always);
        assert!(OnePassword.info().ported);
    }
}
