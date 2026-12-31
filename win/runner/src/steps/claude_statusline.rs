//! claude-statusline (order 50): Windows の Claude Code の settings.json の `statusLine` を、runner が写した hook の口の status line
//! (`~/.claude/hooks/dotfiles-claude.exe claude-statusline`。中身は Linux の statusline-command.sh の写し) へ向ける。Linux の
//! `nix/scripts/bootstrap-claude-statusline.sh` に当たる (`statusLine.command` が同じなら何もしない・違えば元の値を出してから置き換える)。
//!
//! status line の command は Git Bash (無ければ PowerShell) が読む shell の文。Claude Code の docs のとおり `~` と `/` で書く (`\` は Git Bash で
//! 読めず、ホームのパスに空白があっても `~` なら割れない)。
//!
//! ホストの値の `[ccPages] port` を書いたホストだけ、後ろに `--cc-pages-port <port>` を足す (status line の 📄top が指す cc-pages の port。Linux は
//! home-manager が statusline-command.sh に port を焼き込む)。書かなければ command は前のまま (口は既定の 7777 で出す)。数字だけなので、
//! Git Bash でも PowerShell でも同じに読む。

use super::claude_settings::{self, hook_exe};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::hooks::statusline::port_arg;
use crate::ojson::OValue;
use crate::report::Kind;

// dotfiles-ref.LINT.IfChange(claude-statusline-command)
/// settings.json の `statusLine.command` (port を書かないホスト)
pub const COMMAND: &str = "~/.claude/hooks/dotfiles-claude.exe claude-statusline";

/// settings.json の `statusLine.command` (ホストの値の `[ccPages] port` を書いたホストは、後ろに `--cc-pages-port <port>`)
pub fn command(port: Option<u16>) -> String {
    format!("{COMMAND}{}", port_arg(port))
}
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/locals.tf:claude-statusline-command)

pub struct ClaudeStatusline;

impl Step for ClaudeStatusline {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "claude-statusline",
            order: 50,
            title: "Claude Code の settings.json の statusLine を、runner が写した hook の口 (dotfiles-claude.exe claude-statusline) へ向ける",
            gate: Gate::Tool("windowsClaudeCode"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let path = claude_settings::path(ctx);
        let (before, existed) = match claude_settings::load(&path) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![Outcome::new(Kind::Failed, e)];
            }
        };
        let current = match before.get("statusLine").and_then(|s| s.get("command")) {
            Some(OValue::String(c)) => c.clone(),
            _ => String::new(),
        };
        let want = command(ctx.host.cc_pages_port);
        let after = if current == want {
            before.clone()
        } else {
            if !current.is_empty() {
                ctx.say(format!("既存の statusLine を置き換えます: {current}"));
            }
            let mut a = before.clone();
            a.set(
                "statusLine",
                OValue::Object(vec![
                    ("type".to_string(), OValue::String("command".to_string())),
                    ("command".to_string(), OValue::String(want.clone())),
                ]),
            );
            a
        };
        let mut o = claude_settings::apply_change(
            ctx,
            mode,
            &path,
            (&before, existed),
            &after,
            "statusLine",
            "Claude Code を起動し直すと効く",
        );
        let exe = hook_exe(ctx);
        if !exe.is_file() {
            o = o.note(format!(
                "hook の口 {} が無い。claude-files の手順が写す (dotfiles apply)",
                exe.display()
            ));
        }
        vec![o]
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["claude-files"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 無ければ statusLine を足し、2 回目は登録済み。ほかのキーと statusLine の後ろの順は残す
    //! - 別の statusLine は置き換える (padding などほかの項目を持っていても、command が同じなら触らない)
    //! - ホストの値の [ccPages] port を書いたホストは、command の後ろに --cc-pages-port <port> を足す (書かなければ前の command のまま)

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn run(t: &TempDir, mode: Mode) -> Outcome {
        run_with(t, mode, None)
    }

    fn run_with(t: &TempDir, mode: Mode, port: Option<u16>) -> Outcome {
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let mut host = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        host.cc_pages_port = port;
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };
        ClaudeStatusline.run(&mut ctx, mode).remove(0)
    }

    #[test]
    fn points_status_line_at_the_hook_exe() {
        let t = TempDir::new("claude-statusline");
        let p = t.write(
            "home/.claude/settings.json",
            "{\"statusLine\": {\"type\": \"command\", \"command\": \"bash ~/.claude/old.sh\"}, \"theme\": \"dark\"}\n",
        );
        assert_eq!(run(&t, Mode::Check).kind, Kind::Fix);
        assert_eq!(run(&t, Mode::Apply { force: false }).kind, Kind::Ok);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains(COMMAND), "{text}");
        assert!(
            text.find("statusLine").unwrap() < text.find("theme").unwrap(),
            "{text}"
        );
        assert_eq!(run(&t, Mode::Check).kind, Kind::Ok);
        // command が同じなら、ほかの項目は触らない
        std::fs::write(&p, format!("{{\"statusLine\": {{\"type\": \"command\", \"command\": \"{COMMAND}\", \"padding\": 0}}}}")).unwrap();
        assert_eq!(run(&t, Mode::Check).kind, Kind::Ok);
    }

    #[test]
    fn adds_the_cc_pages_port_when_the_host_sets_one() {
        let t = TempDir::new("claude-statusline-port");
        let p = t.write(
            "home/.claude/settings.json",
            &format!("{{\"statusLine\": {{\"type\": \"command\", \"command\": \"{COMMAND}\"}}}}\n"),
        );
        assert_eq!(run_with(&t, Mode::Check, None).kind, Kind::Ok);
        assert_eq!(run_with(&t, Mode::Check, Some(7790)).kind, Kind::Fix);
        assert_eq!(
            run_with(&t, Mode::Apply { force: false }, Some(7790)).kind,
            Kind::Ok
        );
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(
            text.contains(
                "\"~/.claude/hooks/dotfiles-claude.exe claude-statusline --cc-pages-port 7790\""
            ),
            "{text}"
        );
        assert_eq!(run_with(&t, Mode::Check, Some(7790)).kind, Kind::Ok);
        // port を外すと前の command に戻す
        assert_eq!(run_with(&t, Mode::Check, None).kind, Kind::Fix);
        assert_eq!(command(None), COMMAND);
        assert_eq!(
            command(Some(7790)),
            "~/.claude/hooks/dotfiles-claude.exe claude-statusline --cc-pages-port 7790"
        );
    }
}
