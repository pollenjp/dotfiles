//! agy-keybindings (order 50): Windows の Antigravity (`agy`) の `%USERPROFILE%\.gemini\antigravity-cli\keybindings.json` の
//! `prompt.submit_alternate` のみを部分管理し、処理中の即時送信を Claude Code と同じく `ctrl+enter` に揃える (`alt+m` も残す)。
//! Linux の `nix/scripts/bootstrap-agy-keybindings.sh` に当たる。
//!
//! `keybindings.json` はユーザーが `/keybindings` 等で個別に編集するため、`prompt.submit_alternate` 以外のキーと順序を
//! `ojson` で保持する。変更があるときだけ `%LOCALAPPDATA%\dotfiles\state\agy-keybindings\backup\` へ退避してから
//! 原子的に書き換える。JSON オブジェクトとして壊れているときは上書きせず Failed を返す。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::fsutil;
use crate::ojson::OValue;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// バックアップの保持数
const BACKUPS: usize = 10;

// dotfiles-ref.LINT.IfChange(agy-keybindings)
const KEY_NAME: &str = "prompt.submit_alternate";

/// keybindings.json の置き場
pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .user_profile
        .join(".gemini")
        .join("antigravity-cli")
        .join("keybindings.json")
}

fn desired_value() -> OValue {
    OValue::Array(vec![
        OValue::String("ctrl+enter".to_string()),
        OValue::String("alt+m".to_string()),
    ])
}
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/locals.tf:agy-keybindings)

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

pub struct AgyKeybindings;

impl Step for AgyKeybindings {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-keybindings",
            order: 50,
            title: "Antigravity (agy) の keybindings.json の prompt.submit_alternate を設定する",
            gate: Gate::Tool("windowsAgy"),
            ported: true,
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
        let mut after = before.clone();
        after.set(KEY_NAME, desired_value());

        let o = if existed && before.to_value() == after.to_value() {
            ctx.say(format!("登録済みです: {shown} の {KEY_NAME}"));
            Outcome::new(
                Kind::Ok,
                "agy keybindings.json の prompt.submit_alternate は登録済み",
            )
        } else {
            let kind = if existed { Kind::Fix } else { Kind::Missing };
            match mode {
                Mode::Check => {
                    ctx.say(format!("{KEY_NAME} を書く (apply で): {shown}"));
                    Outcome::new(
                        kind,
                        "agy keybindings.json の prompt.submit_alternate が無い・違う → apply で書く",
                    )
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!("[dry-run] {KEY_NAME} を書く: {shown}"));
                    Outcome::new(
                        kind,
                        "[dry-run] agy keybindings.json の prompt.submit_alternate を書く",
                    )
                }
                Mode::Apply { .. } => {
                    if existed {
                        let dir = ctx.state_dir.join("agy-keybindings").join("backup");
                        match fsutil::backup_copy(&p, &dir, "keybindings", BACKUPS) {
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
                            ctx.say(format!("登録しました: {shown} の {KEY_NAME}"));
                            Outcome::new(
                                Kind::Ok,
                                "agy keybindings.json の prompt.submit_alternate を書いた",
                            )
                        }
                        Err(e) => Outcome::new(Kind::Failed, format!("{shown} を書けない ({e})")),
                    }
                }
            }
        };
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
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 新規作成で prompt.submit_alternate = ["ctrl+enter", "alt+m"] だけが書かれ、2 回目は冪等でバックアップを作らない
    //! - 既存の他キーと順序を保持して prompt.submit_alternate だけを追加・更新し、変更時にバックアップを作成する
    //! - 配列順が異なる既存値 (["alt+m", "ctrl+enter"]) も差分として検出し元の位置で更新する
    //! - 壊れた JSON や JSON オブジェクト以外は上書きせず Failed になる

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};

    fn run(t: &TempDir, mode: Mode) -> Outcome {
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
        AgyKeybindings.run(&mut ctx, mode).remove(0)
    }

    #[test]
    fn creates_new_and_is_idempotent() {
        let t = TempDir::new("agy-keybindings-new");
        assert_eq!(run(&t, Mode::Check).kind, Kind::Missing);
        assert_eq!(run(&t, Mode::DryRun { force: false }).kind, Kind::Missing);
        assert!(
            !t.path()
                .join("home/.gemini/antigravity-cli/keybindings.json")
                .exists()
        );

        assert_eq!(run(&t, Mode::Apply { force: false }).kind, Kind::Ok);
        let p = t
            .path()
            .join("home/.gemini/antigravity-cli/keybindings.json");
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(
            parsed,
            serde_json::json!({
                "prompt.submit_alternate": ["ctrl+enter", "alt+m"]
            })
        );
        assert!(!t.path().join("state/agy-keybindings/backup").exists());

        assert_eq!(run(&t, Mode::Check).kind, Kind::Ok);
        assert_eq!(run(&t, Mode::Apply { force: false }).kind, Kind::Ok);
        assert!(!t.path().join("state/agy-keybindings/backup").exists());
    }

    #[test]
    fn preserves_other_keys_order_and_rejects_broken_json() {
        let t = TempDir::new("agy-keybindings-merge");
        let p = t.write(
            "home/.gemini/antigravity-cli/keybindings.json",
            "{\n  \"z.action\": \"ctrl+z\",\n  \"a.action\": [\"ctrl+a\"]\n}\n",
        );
        assert_eq!(run(&t, Mode::Check).kind, Kind::Fix);
        assert_eq!(run(&t, Mode::Apply { force: false }).kind, Kind::Ok);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.find("\"z.action\"").unwrap() < text.find("\"a.action\"").unwrap());
        assert!(
            text.find("\"a.action\"").unwrap() < text.find("\"prompt.submit_alternate\"").unwrap()
        );
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["z.action"], "ctrl+z");
        assert_eq!(
            parsed["prompt.submit_alternate"],
            serde_json::json!(["ctrl+enter", "alt+m"])
        );
        assert_eq!(
            std::fs::read_dir(t.path().join("state/agy-keybindings/backup"))
                .unwrap()
                .count(),
            1
        );
        assert_eq!(run(&t, Mode::Check).kind, Kind::Ok);

        // 配列順が異なる場合は元の位置で更新しバックアップが増える
        std::fs::write(
            &p,
            "{\n  \"first\": \"ctrl+1\",\n  \"prompt.submit_alternate\": [\"alt+m\", \"ctrl+enter\"],\n  \"last\": \"ctrl+2\"\n}\n",
        )
        .unwrap();
        assert_eq!(run(&t, Mode::Check).kind, Kind::Fix);
        assert_eq!(run(&t, Mode::Apply { force: false }).kind, Kind::Ok);
        let updated = std::fs::read_to_string(&p).unwrap();
        assert!(
            updated.find("\"first\"").unwrap()
                < updated.find("\"prompt.submit_alternate\"").unwrap()
        );
        assert!(
            updated.find("\"prompt.submit_alternate\"").unwrap()
                < updated.find("\"last\"").unwrap()
        );
        assert_eq!(
            std::fs::read_dir(t.path().join("state/agy-keybindings/backup"))
                .unwrap()
                .count(),
            2
        );

        // 壊れた JSON・オブジェクト以外は上書きせず Failed
        std::fs::write(&p, "not json").unwrap();
        assert_eq!(run(&t, Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "not json");

        std::fs::write(&p, "[\"ctrl+enter\"]\n").unwrap();
        assert_eq!(run(&t, Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "[\"ctrl+enter\"]\n");
    }
}
