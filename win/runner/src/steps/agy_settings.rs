//! agy-settings (order 50): Windows の Antigravity (`agy`) の `%USERPROFILE%\.gemini\antigravity-cli\settings.json` の
//! `statusLine` のみを部分管理し、runner が写した `dotfiles-agy.exe agy-statusline` へ向ける。
//! Linux の `nix/scripts/bootstrap-agy-settings.sh` に当たる。
//!
//! `settings.json` は agy 自身がモデル選択などを書き込むため、`statusLine` 以外のキーと順序を `ojson` で保持し、
//! 不要な既定キーは書き足さない。変更があるときだけ `%LOCALAPPDATA%\dotfiles\state\agy-settings\backup\` へ退避する。

use super::agy_files::hook_exe;
use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::Ctx;
use crate::fsutil;
use crate::ojson::OValue;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// バックアップの保持数
const BACKUPS: usize = 10;

/// settings.json の置き場
pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .user_profile
        .join(".gemini")
        .join("antigravity-cli")
        .join("settings.json")
}

/// `statusLine.command` の文字列 (`cmd /c` で空白入りパスも通る形式)
pub fn statusline_command(exe: &Path) -> String {
    format!("\"{}\" agy-statusline", exe.display())
}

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

pub struct AgySettings;

impl Step for AgySettings {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-settings",
            order: 50,
            title: "Antigravity (agy) の settings.json の statusLine を dotfiles-agy.exe agy-statusline へ向ける",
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
        let want_cmd = statusline_command(&exe);
        let mut after = before.clone();
        after.set(
            "statusLine",
            OValue::Object(vec![
                ("type".to_string(), OValue::String("command".to_string())),
                ("command".to_string(), OValue::String(want_cmd)),
            ]),
        );

        let mut o = if existed && before.to_value() == after.to_value() {
            ctx.say(format!("登録済みです: {shown} の statusLine"));
            Outcome::new(Kind::Ok, "agy settings.json の statusLine は登録済み")
        } else {
            let kind = if existed { Kind::Fix } else { Kind::Missing };
            match mode {
                Mode::Check => {
                    ctx.say(format!("statusLine を書く (apply で): {shown}"));
                    Outcome::new(
                        kind,
                        "agy settings.json の statusLine が無い・違う → apply で書く",
                    )
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!("[dry-run] statusLine を書く: {shown}"));
                    Outcome::new(kind, "[dry-run] agy settings.json の statusLine を書く")
                }
                Mode::Apply { .. } => {
                    if existed {
                        let dir = ctx.state_dir.join("agy-settings").join("backup");
                        match fsutil::backup_copy(&p, &dir, "settings", BACKUPS) {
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
                            ctx.say(format!("登録しました: {shown} の statusLine"));
                            Outcome::new(Kind::Ok, "agy settings.json の statusLine を書いた")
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
    //! - 新規作成で statusLine のみが書かれ、不要な既定キーは足されない
    //! - 既存の他キー (model 等) と順序を保持して statusLine だけを更新し、変更時にバックアップを作成する
    //! - 壊れた JSON は上書きせず Failed になる

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};

    #[test]
    fn updates_only_status_line_and_preserves_order() {
        let t = TempDir::new("agy-settings");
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
            AgySettings.run(&mut ctx, mode).remove(0)
        };

        let p = t.write(
            "home/.gemini/antigravity-cli/settings.json",
            "{\n  \"zKey\": \"keep\",\n  \"model\": \"Gemini 4 Carbon (High)\"\n}\n",
        );
        assert_eq!(run(Mode::Check).kind, Kind::Fix);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.find("\"zKey\"").unwrap() < text.find("\"model\"").unwrap());
        assert!(text.find("\"model\"").unwrap() < text.find("\"statusLine\"").unwrap());
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(
            parsed["statusLine"]["command"]
                .as_str()
                .unwrap()
                .ends_with("dotfiles-agy.exe\" agy-statusline"),
            "{text}"
        );
        assert_eq!(
            std::fs::read_dir(t.path().join("state/agy-settings/backup"))
                .unwrap()
                .count(),
            1
        );
        assert_eq!(run(Mode::Check).kind, Kind::Ok);

        // 壊れた JSON は失敗
        std::fs::write(&p, "not json").unwrap();
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "not json");
    }
}
