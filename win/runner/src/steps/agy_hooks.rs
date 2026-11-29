//! agy-hooks (order 50): Windows の Antigravity (`agy`) の `%USERPROFILE%\.gemini\config\hooks.json` に、
//! runner が写した `dotfiles-agy.exe` (`agy-hook <guard>`) の 4 つの guard を `dotfiles-*` トップレベルキーで部分管理する。
//! Linux の `nix/scripts/bootstrap-agy-hooks.sh` に当たる。
//!
//! 既存のユーザー定義キーと順序は `ojson` で保持し、古い `dotfiles-*` キーは掃除する。
//! 変更があるときだけ前の中身を `%LOCALAPPDATA%\dotfiles\state\agy-hooks\backup\` へ退避してから原子的に書き換える。

use super::agy_files::hook_exe;
use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::Ctx;
use crate::fsutil;
use crate::ojson::OValue;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// バックアップの保持数
const BACKUPS: usize = 10;

/// 登録する 4 つの guard: `(トップレベルキー, matcher, guard 名)`
pub const REGISTRATIONS: &[(&str, &str, &str)] = &[
    (
        "dotfiles-docs-guard",
        "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
        "docs-guard",
    ),
    ("dotfiles-xref-guard", "run_command", "xref-guard"),
    (
        "dotfiles-gist-guard",
        "run_command|mcp_.*[Gg]ist.*|.*gist.*",
        "gist-guard",
    ),
    (
        "dotfiles-install-iac-guard",
        "run_command",
        "install-iac-guard",
    ),
];

/// hooks.json の置き場
pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .user_profile
        .join(".gemini")
        .join("config")
        .join("hooks.json")
}

/// Windows の `cmd /c` で安全に実行できるコマンド文字列を組み立てる。
/// 末尾が `"` で終わらないため、exe パスに空白が含まれていても `cmd /c` が先頭と末尾の `"` を剥がす罠に掛からない。
pub fn hook_command(exe: &Path, guard: &str) -> String {
    format!("\"{}\" agy-hook {guard}", exe.display())
}

/// hooks.json を読み、object であることを検証する。
fn load(p: &Path) -> Result<(OValue, bool), String> {
    let shown = p.display();
    match std::fs::read_to_string(p) {
        Ok(text) => match OValue::parse(&text) {
            Ok(v @ OValue::Object(_)) => Ok((v, true)),
            Ok(_) => Err(format!(
                "{shown} が object でない (中身が {{…}} でない) → 手で直す"
            )),
            Err(e) => Err(format!("{shown} が JSON として壊れている → 手で直す ({e})")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok((OValue::Object(Vec::new()), false))
        }
        Err(e) => Err(format!("{shown} が読めない ({e})")),
    }
}

/// `dotfiles-*` 以外のキーと順序を保持し、4 件の `dotfiles-*` エントリを反映した JSON を返す。
pub fn with_hooks(before: &OValue, exe: &Path) -> Result<OValue, String> {
    let OValue::Object(entries) = before else {
        return Err("object でない (中身が {…} でない)".to_string());
    };
    let mut out: Vec<(String, OValue)> = entries
        .iter()
        .filter(|(k, _)| !k.starts_with("dotfiles-"))
        .cloned()
        .collect();
    for (key, matcher, guard) in REGISTRATIONS {
        let cmd = hook_command(exe, guard);
        let hook = OValue::Object(vec![
            ("type".to_string(), OValue::String("command".to_string())),
            ("command".to_string(), OValue::String(cmd)),
        ]);
        let group = OValue::Object(vec![
            (
                "matcher".to_string(),
                OValue::String((*matcher).to_string()),
            ),
            ("hooks".to_string(), OValue::Array(vec![hook])),
        ]);
        let body = OValue::Object(vec![("PreToolUse".to_string(), OValue::Array(vec![group]))]);
        out.push(((*key).to_string(), body));
    }
    Ok(OValue::Object(out))
}

pub struct AgyHooks;

impl Step for AgyHooks {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-hooks",
            order: 50,
            title: "Antigravity (agy) の ~/.gemini/config/hooks.json の dotfiles-* キーへ 4 件の guard を登録する",
            gate: Gate::Tool("windowsAgy"),
            ported: true,
            windows_only: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let p = path(ctx);
        let shown = p.display().to_string();
        let (before, existed) = match load(&p) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![Outcome::new(Kind::Failed, e)];
            }
        };
        let exe = hook_exe(ctx);
        let after = match with_hooks(&before, &exe) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {shown}: {why}"));
                return vec![Outcome::new(Kind::Failed, format!("{shown}: {why}"))];
            }
        };
        let mut o = if existed && before.to_value() == after.to_value() {
            ctx.say(format!("登録済みです: {shown} の dotfiles-* フック"));
            Outcome::new(Kind::Ok, "hooks.json の dotfiles-* フックは登録済み")
        } else {
            let kind = if existed { Kind::Fix } else { Kind::Missing };
            match mode {
                Mode::Check => {
                    ctx.say(format!("dotfiles-* フックを書く (apply で): {shown}"));
                    Outcome::new(
                        kind,
                        "hooks.json の dotfiles-* フックが無い・違う → apply で書く",
                    )
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!("[dry-run] dotfiles-* フックを書く: {shown}"));
                    Outcome::new(kind, "[dry-run] hooks.json の dotfiles-* フックを書く")
                }
                Mode::Apply { .. } => {
                    if existed {
                        let dir = ctx.state_dir.join("agy-hooks").join("backup");
                        match fsutil::backup_copy(&p, &dir, "hooks", BACKUPS) {
                            Ok(copied) => {
                                ctx.say(format!("前の中身を写しました: {}", copied.display()));
                            }
                            Err(e) => {
                                return vec![Outcome::new(
                                    Kind::Failed,
                                    format!("{shown} を控えに写せないので書かない ({e})"),
                                )];
                            }
                        }
                    }
                    match fsutil::write_atomic(&p, after.to_pretty().as_bytes()) {
                        Ok(()) => {
                            ctx.say(format!("登録しました: {shown} の dotfiles-* フック (4 件)"));
                            Outcome::new(Kind::Ok, "hooks.json の dotfiles-* フックを書いた")
                        }
                        Err(e) => Outcome::new(Kind::Failed, format!("{shown} を書けない ({e})")),
                    }
                }
            }
        };
        if !exe.is_file() {
            o = o.note(format!(
                "hook の口 {} が無い。agy-files の手順が写す (dotfiles apply)",
                exe.display()
            ));
        }
        vec![o]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 新規作成で 4 件の dotfiles-* キーが書かれ、2 回目は登録済みでバックアップを作らない
    //! - ユーザー定義キーと順序を維持し、古い dotfiles-* キーを掃除し、変更時にバックアップを作成する
    //! - 壊れた JSON は上書きせず Failed になる
    //! - Windows 上で実 `cmd /c` 経由の空白入りパスコマンドがクォート崩れせず実行できる

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};

    #[test]
    fn manages_dotfiles_keys_and_preserves_user_keys() {
        let before = OValue::parse(
            r#"{
  "z-user": {"PreToolUse": []},
  "dotfiles-obsolete": {"PreToolUse": []},
  "a-user": {"PostToolUse": []}
}"#,
        )
        .unwrap();
        let exe = Path::new(r"C:\Users\alice\.gemini\config\hooks\dotfiles-agy.exe");
        let after = with_hooks(&before, exe).unwrap();
        let pretty = after.to_pretty();
        assert!(pretty.find("\"z-user\"").unwrap() < pretty.find("\"a-user\"").unwrap());
        assert!(
            pretty.find("\"a-user\"").unwrap() < pretty.find("\"dotfiles-docs-guard\"").unwrap()
        );
        let v = after.to_value();
        assert!(v.get("dotfiles-obsolete").is_none());
        assert_eq!(
            v["dotfiles-docs-guard"]["PreToolUse"][0]["hooks"][0]["command"],
            r#""C:\Users\alice\.gemini\config\hooks\dotfiles-agy.exe" agy-hook docs-guard"#
        );
        assert_eq!(with_hooks(&after, exe).unwrap().to_value(), v);
    }

    #[test]
    fn step_backs_up_and_rejects_broken_json() {
        let t = TempDir::new("agy-hooks");
        let run = |mode: Mode| {
            let sys = FakeSys::new(|_| unreachable!());
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            AgyHooks.run(&mut ctx, mode).remove(0)
        };
        assert_eq!(run(Mode::Check).kind, Kind::Missing);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        assert_eq!(run(Mode::Check).kind, Kind::Ok);
        assert!(!t.path().join("state/agy-hooks/backup").exists());

        // 壊れた JSON は失敗して上書きしない
        t.write("home/.gemini/config/hooks.json", "{broken");
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(
            std::fs::read_to_string(t.path().join("home/.gemini/config/hooks.json")).unwrap(),
            "{broken"
        );
    }

    /// Windows 上で実 `cmd /c` に空白入りパスの hook コマンドを渡しても、引用符が剥がれず正常に実行できる
    #[cfg(windows)]
    #[test]
    fn cmd_c_handles_quoted_exe_with_spaces() {
        use std::os::windows::process::CommandExt;
        let t = TempDir::new("agy-hooks-cmd-c");
        let dir = t.path().join("dir with space");
        std::fs::create_dir_all(&dir).unwrap();
        let bat = dir.join("dotfiles-agy.cmd");
        std::fs::write(&bat, "@echo off\r\necho %1:%2\r\n").unwrap();
        let cmd_str = hook_command(&bat, "docs-guard");
        let out = std::process::Command::new("cmd")
            .raw_arg(format!("/d /c {cmd_str}"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "agy-hook:docs-guard"
        );
    }
}
