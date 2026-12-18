//! github-tokens (order 99): ホストの値の GitHub の token (PAT) の置き場の宣言 (`[github.tokens.<host>]` の `account`・`label`・`item`) を
//! `%USERPROFILE%\.local\state\dotfiles\github-tokens.json` に書く。
//!
//! Linux の home/modules/github.nix が `dotfiles.github.tokens` から書く中身と同じ (`nix/lib/github-tokens.nix` の `stateText`、
//! `host::github_tokens_json`)。dotfiles が持つ生成物なので、違えば書き直す (`generated::sync`)。
//! 読むのは `pjp token-push` 等。宣言が無くても `{"hosts":{}}` を書く。値 (token) は持たない。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, generated, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::host::github_tokens_json;

/// 置き先 (ホームからの相対)
pub const REL: &str = ".local/state/dotfiles/github-tokens.json";

pub struct GithubTokens;

impl Step for GithubTokens {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "github-tokens",
            order: 99,
            title: "GitHub の token の置き場の宣言 ([github.tokens]) を github-tokens.json に書く",
            // Linux の home/modules/github.nix と同じく常に書き出す (gh は基本の道具)
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let path = join_segments(&ctx.roots.user_profile, REL);
        let desired = github_tokens_json(&ctx.host.github_tokens);
        vec![generated::sync(
            ctx,
            mode,
            &path,
            desired.as_bytes(),
            "github-tokens.json",
        )]
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - ホストの値の [github.tokens] から %USERPROFILE%\.local\state\dotfiles\github-tokens.json を書く
    //!   (check と dry-run は書かない。apply で作る。同じなら揃っている。違えば書き直す)。宣言が無くても {"hosts":{}} を書く
    //! - gate は Always

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::report::Kind;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn run_with(t: &TempDir, host_text: &str, mode: Mode) -> Vec<Outcome> {
        let roots = Roots::from_home(&t.path().join("home"));
        let host = parse(host_text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let sys = FakeSys::new(|c| panic!("外のコマンドは打たない: {:?}", c.args_lossy()));
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            state_dir: t.path().join("state"),
            roots,
            host,
            sys: &sys,
            out: &mut out,
        };
        GithubTokens.run(&mut ctx, mode)
    }

    #[test]
    fn writes_the_declarations() {
        let t = TempDir::new("github-tokens");
        let path = t
            .path()
            .join("home")
            .join(".local")
            .join("state")
            .join("dotfiles")
            .join("github-tokens.json");
        let decl =
            "[github.tokens.\"github.com\"]\naccount = \"bot-user\"\nitem = \"op://v/i/f\"\n";
        let rows = run_with(&t, decl, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        let rows = run_with(&t, decl, Mode::DryRun { force: false });
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        assert!(!path.exists());
        let rows = run_with(&t, decl, Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"hosts\":{\"github.com\":{\"account\":\"bot-user\",\"item\":\"op://v/i/f\",\"label\":\"bot-user\"}}}\n"
        );
        let rows = run_with(&t, decl, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        // 宣言を外すと {"hosts":{}} に書き直す
        let rows = run_with(&t, "", Mode::Check);
        assert_eq!(rows[0].kind, Kind::Fix, "{rows:?}");
        let rows = run_with(&t, "", Mode::Apply { force: false });
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"hosts\":{}}\n");
    }

    #[test]
    fn gate_is_always() {
        let info = GithubTokens.info();
        assert_eq!(info.gate, Gate::Always);
        assert_eq!(info.order, 99);
        assert!(info.ported);
    }
}
