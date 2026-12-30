//! この会話 (打った人) と、この作業場所の repo。

use std::path::Path;
use std::time::Duration;

use pjp_core::process::Cmd;
use pjp_core::{Error, Result};
use pjp_hc_child::hc::{Hc, Runner, label_of};
use pjp_hc_child::mark::{LABEL_ROLE, LABEL_TICKET};
use pjp_hc_child::orca::{self, Orca};

use crate::model::{CallerInfo, RepoKey};

/// 手元のコマンド (git・hostname) と hc を待つ長さ。
const TIMEOUT: Duration = Duration::from_secs(15);

/// 使わない印の env (`PJP_MQ=off`)。立てた端末では、依頼も常駐もせず、前からの手順に戻る。
pub const OFF_ENV: &str = "PJP_MQ";

/// 打った会話。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Me {
    pub caller: CallerInfo,
    /// この端末の label [`LABEL_ROLE`] (hc の端末の外なら Ok(None)、聞けなければわけ)。
    pub role: std::result::Result<Option<String>, String>,
}

/// 依頼を出してはいけない会話の役割。子の会話と、常駐・その下の作業の会話は、ユーザーの承認を受けていない。
const NOT_APPROVERS: [&str; 3] = [
    "child",
    crate::worker::ROLE,
    crate::release_worker::ROLE_MQ_WORKER,
];

impl Me {
    pub fn look(r: &dyn Runner) -> Self {
        let cwd = r.cwd().ok();
        let git = |args: &[&str]| cwd.as_deref().and_then(|d| git_out(r, d, args));
        let mut caller = CallerInfo {
            via: "cli".to_owned(),
            machine: machine(r),
            flavor: git(&["config", "--get", "pjp.hub.skill"]).map(|s| {
                // ハブの skill の名前 (`pjp-<種類>-hub`) から種類だけを取る
                s.strip_prefix("pjp-")
                    .and_then(|s| s.strip_suffix("-hub"))
                    .unwrap_or(&s)
                    .to_owned()
            }),
            worktree: git(&["rev-parse", "--show-toplevel"])
                .or_else(|| cwd.as_ref().map(|d| d.display().to_string())),
            ..CallerInfo::default()
        };
        let mut role = Ok(None);
        if let Some(id) = r.env("HC_TERMINAL_ID") {
            "hc".clone_into(&mut caller.via);
            let term = Hc::with_timeout(r, TIMEOUT).get(&id).and_then(|t| {
                t.ok_or_else(|| Error::failure(format!("hc にこの端末 ({id}) が無い")))
            });
            caller.terminal = Some(id);
            match term {
                Ok(t) => {
                    let label = |k| label_of(&t, k).map(ToOwned::to_owned);
                    caller.ticket = label(LABEL_TICKET);
                    role = Ok(label(LABEL_ROLE));
                }
                Err(e) => role = Err(e.message().to_owned()),
            }
        } else if r.env("ORCA_WORKTREE_ID").is_some() {
            "orca".clone_into(&mut caller.via);
            caller.terminal = orca::terminal_handle(r);
            match Orca::with_timeout(r, TIMEOUT).and_then(|o| o.current()) {
                Ok(w) => {
                    caller.ticket = orca::ticket_of_worktree(&w);
                    role = Ok(orca::is_child_worktree(&w).then(|| "child".to_owned()));
                }
                Err(e) => role = Err(e.message().to_owned()),
            }
        } else if r.env("T3CODE_THREAD_ID").is_some() {
            "t3".clone_into(&mut caller.via);
        }
        Self { caller, role }
    }

    /// 依頼 (承認の届け出) を出してよい会話か。
    pub fn may_submit(&self) -> Result<()> {
        match &self.role {
            Err(why) => {
                let cli = if self.caller.via == "orca" {
                    "orca"
                } else {
                    "hc"
                };
                Err(Error::failure(format!(
                    "この端末の役割を確かめられないので依頼しない ({why})。{cli} が答えるようになってから打ち直す"
                )))
            }
            Ok(Some(role)) if NOT_APPROVERS.contains(&role.as_str()) => {
                let who = if self.caller.via == "orca" {
                    "Orca の子 worktree".to_owned()
                } else {
                    format!("{LABEL_ROLE}={role}")
                };
                Err(Error::config(format!(
                    "この会話 ({who}) からは依頼しない。merge と release の承認はユーザーと話している会話 (指揮役) が受けて打つ。子は PR を報告して待つ"
                )))
            }
            Ok(_) => Ok(()),
        }
    }
}

/// `PJP_MQ=off` が立っているか。
pub fn off(r: &dyn Runner) -> bool {
    r.env(OFF_ENV).is_some_and(|v| {
        matches!(
            v.to_ascii_lowercase().as_str(),
            "off" | "0" | "false" | "no"
        )
    })
}

/// 外部コマンドを起こさずに環境変数だけから会話の識別子を読む (`pause`/`resume` の監査ログ用)。
pub fn caller_hint(r: &dyn Runner) -> CallerInfo {
    let machine = r
        .env("COMPUTERNAME")
        .or_else(|| r.env("HOSTNAME"))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let mut caller = CallerInfo {
        via: "cli".to_owned(),
        machine,
        ..CallerInfo::default()
    };
    if let Some(id) = r.env("HC_TERMINAL_ID") {
        "hc".clone_into(&mut caller.via);
        caller.terminal = Some(id);
    } else if r.env("ORCA_WORKTREE_ID").is_some() {
        "orca".clone_into(&mut caller.via);
        caller.terminal = orca::terminal_handle(r);
    } else if r.env("T3CODE_THREAD_ID").is_some() {
        "t3".clone_into(&mut caller.via);
    }
    caller
}

/// このマシンの名前 (分からなければ None)。
fn machine(r: &dyn Runner) -> Option<String> {
    r.env("COMPUTERNAME")
        .or_else(|| r.env("HOSTNAME"))
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
        .or_else(|| {
            r.run(&Cmd::new("hostname").timeout(TIMEOUT))
                .ok()
                .filter(pjp_core::process::Output::success)
                .map(|o| o.stdout)
        })
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
}

fn git_out(r: &dyn Runner, dir: &Path, args: &[&str]) -> Option<String> {
    let out = r
        .run(
            &Cmd::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .timeout(TIMEOUT),
        )
        .ok()?;
    let text = out.stdout.trim();
    (out.success() && !text.is_empty()).then(|| text.to_owned())
}

/// 今の作業場所の repo (origin の URL)。
pub fn repo_here(r: &dyn Runner) -> Result<RepoKey> {
    let cwd = r.cwd()?;
    let url = git_out(r, &cwd, &["remote", "get-url", "origin"]).ok_or_else(|| {
        Error::config("今の場所の repo が分かりません (origin が無い)。--repo owner/repo を付ける")
    })?;
    RepoKey::from_url(&url).ok_or_else(|| {
        Error::config(format!(
            "origin の URL から repo の名前を読めません ({url})。--repo owner/repo を付ける"
        ))
    })
}

/// `12`・`#12`・`owner/repo#12`・PR の URL を、(repo, 番号) にする。
pub fn pr_ref(text: &str) -> Result<(Option<RepoKey>, u64)> {
    let bad = || {
        Error::config(format!(
            "PR として読めません: {text:?} (12・owner/repo#12・PR の URL のどれか)"
        ))
    };
    let number = |s: &str| s.parse::<u64>().ok().filter(|n| *n > 0).ok_or_else(bad);
    if let Some((_, rest)) = text.split_once("/pull/") {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let repo = RepoKey::from_url(text).ok_or_else(bad)?;
        return Ok((Some(repo), number(&digits)?));
    }
    match text.split_once('#') {
        Some(("", n)) => Ok((None, number(n)?)),
        Some((repo, n)) => Ok((Some(RepoKey::parse(repo)?), number(n)?)),
        None => Ok((None, number(text)?)),
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - hc の端末ではチケットと役割を label から読み、子・常駐の会話からの依頼を断る。役割を聞けなければ断る
    //! - ハブの種類・作業場所・マシンの名前を入れる。Orca・T3 Code・素の端末も見分ける
    //! - PR は番号・owner/repo#番号・URL で渡せる

    use super::*;
    use crate::testutil::{Fake, World, fail, ok};
    use serde_json::json;

    #[test]
    fn children_and_workers_do_not_approve() {
        let w = World::default();
        w.terminal("t1", "ABC-1", "hub");
        w.terminal("t2", "ABC-2", "child");
        w.terminal("t3", "ABC-3", "mq");
        w.terminal("t4", "ABC-4", "mq-worker");
        let me = |t: &str| Me::look(&w.fake().env("HC_TERMINAL_ID", t));
        let hub = me("t1");
        assert_eq!(hub.caller.key(), "hc:host-a/t1");
        assert_eq!(hub.caller.ticket.as_deref(), Some("ABC-1"));
        hub.may_submit().unwrap();
        for t in ["t2", "t3", "t4"] {
            let e = me(t).may_submit().unwrap_err();
            assert_eq!(e.code(), pjp_core::exit::CONFIG, "{t}");
            assert!(e.message().contains("指揮役"), "{t}: {e}");
        }
        // 端末が見つからない・hc が落ちたら、役割が分からないので断る
        let e = me("t9").may_submit().unwrap_err();
        assert!(e.message().contains("役割を確かめられない"), "{e}");
    }

    #[test]
    fn orca_hub_identifies_handle_and_ticket_and_blocks_children_and_errors() {
        let orca_fake = |wt: serde_json::Value| {
            Fake::new(move |argv| {
                let line = argv.join(" ");
                if line.ends_with("config --get pjp.hub.skill") {
                    ok("pjp-orca-hub\n")
                } else if line.ends_with("rev-parse --show-toplevel") {
                    ok("/w/o\n")
                } else if line.contains("worktree current") {
                    ok(&json!({"ok": true, "result": {"worktree": wt}}).to_string())
                } else {
                    panic!("{line}")
                }
            })
            .env("ORCA_WORKTREE_ID", "r0::/w/o")
        };

        // 1. Orca ハブ (parentWorktreeId なし) + ORCA_TERMINAL_HANDLE あり
        let f = orca_fake(json!({
            "id": "r0::/w/o",
            "displayName": "ABC-7 Orca ハブ",
            "parentWorktreeId": null,
        }))
        .env("ORCA_TERMINAL_HANDLE", "term_hub");
        let me = Me::look(&f);
        assert_eq!(me.caller.via, "orca");
        assert_eq!(me.caller.terminal.as_deref(), Some("term_hub"));
        assert_eq!(me.caller.ticket.as_deref(), Some("ABC-7"));
        assert_eq!(me.caller.key(), "orca:host-a/term_hub");
        assert_eq!(me.role, Ok(None));
        me.may_submit().unwrap();

        // 2. ORCA_TERMINAL_HANDLE が未設定・空・空白のみ → terminal は None、ticket や worktree にフォールバック
        for handle in [None, Some(""), Some("   ")] {
            let f = orca_fake(json!({
                "id": "r0::/w/o",
                "displayName": "ABC-7 Orca ハブ",
            }));
            let f = match handle {
                Some(h) => f.env("ORCA_TERMINAL_HANDLE", h),
                None => f,
            };
            let me = Me::look(&f);
            assert_eq!(me.caller.terminal, None, "{handle:?}");
            assert_eq!(me.caller.key(), "ticket:ABC-7", "{handle:?}");
            me.may_submit().unwrap();
        }
        // handle もチケットも無い Orca ハブは worktree パスの鍵になる
        let f = orca_fake(json!({"id": "r0::/w/o", "displayName": "ハブ"}));
        let me = Me::look(&f);
        assert_eq!(me.caller.terminal, None);
        assert_eq!(me.caller.ticket, None);
        assert_eq!(me.caller.key(), "dir:host-a:/w/o");
        me.may_submit().unwrap();

        // 3. Orca の子 worktree (parentWorktreeId あり) → role = "child" で submit 拒否
        let f = orca_fake(json!({
            "id": "r1::/w/c",
            "displayName": "ABC-8 子作業",
            "parentWorktreeId": "r0::/w/o",
        }))
        .env("ORCA_TERMINAL_HANDLE", "term_child");
        let child = Me::look(&f);
        assert_eq!(child.caller.ticket.as_deref(), Some("ABC-8"));
        assert_eq!(child.role, Ok(Some("child".to_owned())));
        let e = child.may_submit().unwrap_err();
        assert_eq!(e.code(), pjp_core::exit::CONFIG);
        assert!(
            e.message().contains("Orca の子 worktree") && e.message().contains("指揮役"),
            "{e}"
        );

        // 4. orca CLI 取得失敗・orca 不在 → 役割不明として安全側で拒否
        let err_fake = Fake::new(|argv| {
            let line = argv.join(" ");
            if line.contains("worktree current") {
                fail(
                    1,
                    r#"{"ok":false,"error":{"code":"RUNTIME_OFFLINE","message":"orca down"}}"#,
                )
            } else {
                fail(1, "")
            }
        })
        .env("ORCA_WORKTREE_ID", "r0::/w/o")
        .env("ORCA_TERMINAL_HANDLE", "term_hub");
        let unknown = Me::look(&err_fake);
        assert_eq!(unknown.caller.terminal.as_deref(), Some("term_hub"));
        let e = unknown.may_submit().unwrap_err();
        assert_eq!(e.code(), pjp_core::exit::FAILURE);
        assert!(
            e.message().contains("役割を確かめられない") && e.message().contains("orca が答える"),
            "{e}"
        );

        let missing = Fake::new(|_| fail(1, ""))
            .without("orca")
            .env("ORCA_WORKTREE_ID", "r0::/w/o");
        let e = Me::look(&missing).may_submit().unwrap_err();
        assert_eq!(e.code(), pjp_core::exit::FAILURE);
        assert!(e.message().contains("役割を確かめられない"), "{e}");
    }

    #[test]
    fn looks_at_the_hub_and_the_place() {
        let f = Fake::new(|argv| {
            let line = argv.join(" ");
            if line.ends_with("config --get pjp.hub.skill") {
                ok("pjp-orca-hub\n")
            } else if line.ends_with("rev-parse --show-toplevel") {
                ok("/w/o\n")
            } else if line.contains("worktree current") {
                ok(&json!({"ok": true, "result": {"worktree": {"id": "r0::/w/o", "displayName": "ハブ"}}})
                    .to_string())
            } else {
                panic!("{line}")
            }
        })
        .env("ORCA_WORKTREE_ID", "x")
        .env("ORCA_TERMINAL_HANDLE", "term_o");
        let me = Me::look(&f).caller;
        assert_eq!(me.via, "orca");
        assert_eq!(me.terminal.as_deref(), Some("term_o"));
        assert_eq!(me.flavor.as_deref(), Some("orca"));
        assert_eq!(me.worktree.as_deref(), Some("/w/o"));
        assert_eq!(me.machine.as_deref(), Some("host-a"));
        assert_eq!(me.key(), "orca:host-a/term_o");
        let t3 = Me::look(&World::default().fake().env("T3CODE_THREAD_ID", "x")).caller;
        assert_eq!((t3.via.as_str(), t3.flavor), ("t3", None));
        let cli = Me::look(&World::default().fake());
        assert_eq!(cli.caller.via, "cli");
        cli.may_submit().unwrap();
    }

    #[test]
    fn pr_refs() {
        let repo = RepoKey::parse("owner/demo-repo").unwrap();
        assert_eq!(pr_ref("12").unwrap(), (None, 12));
        assert_eq!(pr_ref("#12").unwrap(), (None, 12));
        assert_eq!(
            pr_ref("owner/demo-repo#12").unwrap(),
            (Some(repo.clone()), 12)
        );
        assert_eq!(
            pr_ref("https://github.com/owner/demo-repo/pull/12/files").unwrap(),
            (Some(repo), 12)
        );
        for bad in [
            "",
            "0",
            "x",
            "owner#12",
            "https://github.com/owner/demo-repo/issues/12",
        ] {
            assert!(pr_ref(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn off_switch() {
        for (v, want) in [
            ("off", true),
            ("0", true),
            ("OFF", true),
            ("", false),
            ("on", false),
        ] {
            assert_eq!(off(&Fake::quiet().env(OFF_ENV, v)), want, "{v:?}");
        }
    }
}
