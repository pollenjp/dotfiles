//! orca-update-delay (order 98): Windows の Orca (道具の switch `windowsOrca`) の Settings → Updates の「Update delay」(公開からこの日数が
//! たつまで、Orca が新しい版を出さない) を、dotfiles の版の猶予 ([`DELAY_DAYS`]。手順 pin-updates の `GRACE_DAYS` と同じ 7 日) にする。
//! Windows にしか無い手順で、Orca を入れるのは手順 orca (order 97。`Install-Orca.ps1`)。
//!
//! SQLite の読み書き・排他 (`maintenance` / `participants`)・`orca status` 二重チェック・バックアップ・最上位 JSON の部分置換は
//! [`super::orca_profile_state`] を共有する。dotfiles-private の `docs/adr/160_win_orca_update_delay_*`。

#[cfg(test)]
mod tests;

use super::orca_profile_state::{EditPlan, SettingsEditor, json, run_settings_step};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok};
use crate::context::Ctx;
use crate::report::Kind;
use std::path::Path;

/// 手順の名前
pub const ID: &str = "orca-update-delay";
/// Orca の Update delay にする日数 (dotfiles の版の猶予と同じ。Orca は 1〜90 を受ける)
pub const DELAY_DAYS: u64 = super::pin_updates::GRACE_DAYS;
/// settings の key
const KEY: &str = "updateDelayDays";
/// 写しの置き場 (記録の置き場からの相対。`/` 区切り)
const BACKUP_REL: &str = "orca-update-delay/backup";
/// 書く payload を書く本文に渡すファイル (記録の置き場からの相対。`/` 区切り。書いたら消す)
const PAYLOAD_REL: &str = "orca-update-delay/next-settings.json";

/// Orca が動いているときの ※ の行 (終えるのは人が画面でする)
pub const QUIT_NOTE: &str = "[段 2: 画面] Orca を終える (× で閉じてもタスクトレイ (通知領域) に残って動き続けるので、トレイのアイコンからも終える)。終えたら dotfiles apply --steps orca-update-delay を流し直す";
/// profile がまだできていないときの ※ の行
pub const FIRST_RUN_NOTE: &str = "[段 2: 画面] Orca を一度起こしてから終え (タスクトレイからも)、dotfiles apply --steps orca-update-delay を流し直す";

/// 形が違うときの ※ の行 (runner は書かない)
pub fn hand_note() -> String {
    format!(
        "[段 2: 画面] runner は書かないので、Orca の Settings → Updates の Update delay で {DELAY_DAYS} days を選ぶ"
    )
}

pub struct OrcaUpdateDelay;

impl Step for OrcaUpdateDelay {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 98,
            title: "Orca の Update delay (公開からこの日数がたつまで新しい版を出さない) を dotfiles の版の猶予 (7 日) にする (Orca の profile の SQLite の settings の updateDelayDays。Orca が閉じているときだけ書く)",
            gate: Gate::Tool("windowsOrca"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        vec![run_settings_step(ctx, mode, &Editor)]
    }

    /// `Manual` 時に古い maintenance ロック (`Lock::Stale`) の削除が走るため、全 `Ok` のときのみスキップする。
    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_all_ok(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["orca", "orca-hub"]
    }
}

struct Editor;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DelayEdit {
    /// 前の値の字 (無ければ None)
    before: Option<String>,
    payload: String,
}

impl DelayEdit {
    /// 「Orca の Update delay が」に続く今の値
    fn before_shown(&self) -> String {
        match &self.before {
            Some(v) => format!(" {v} 日"),
            None => "無い (遅らせない)".to_string(),
        }
    }
}

impl SettingsEditor for Editor {
    type Edit = DelayEdit;

    fn id(&self) -> &'static str {
        ID
    }

    fn subject(&self) -> &'static str {
        "Update delay"
    }

    fn backup_rel(&self) -> &'static str {
        BACKUP_REL
    }

    fn payload_rel(&self) -> &'static str {
        PAYLOAD_REL
    }

    fn quit_note(&self) -> &'static str {
        QUIT_NOTE
    }

    fn first_run_note(&self) -> &'static str {
        FIRST_RUN_NOTE
    }

    fn hand_note(&self) -> String {
        hand_note()
    }

    fn done_log(&self, profile: &str) -> String {
        format!("登録済みです: Orca の profile {profile} の settings の {KEY} は {DELAY_DAYS}")
    }

    fn done_text(&self, profile: &str, cleaned_shown: &str) -> String {
        format!(
            "Orca の Update delay は {DELAY_DAYS} 日 (profile {profile} の settings の {KEY}){cleaned_shown}"
        )
    }

    fn done_stale_text(&self, tag: &str) -> String {
        format!(
            "{tag}Orca の Update delay は {DELAY_DAYS} 日。前に落ちた runner の印 (maintenance) が残っている (Orca が起動しないことがある) → apply で片付ける"
        )
    }

    fn done_reread_text(&self) -> String {
        format!("Orca の Update delay は {DELAY_DAYS} 日 (読み直したら揃っていた)")
    }

    fn plan_settings(
        &self,
        text: &str,
        before: &serde_json::Map<String, serde_json::Value>,
    ) -> EditPlan<DelayEdit> {
        let members = match json::top_members(text) {
            Ok(m) => m,
            Err(e) => return EditPlan::Unexpected(format!("settings を読めない ({e})")),
        };
        let hits: Vec<&json::Member> = members.iter().filter(|m| m.key == KEY).collect();
        let before_value = match hits.as_slice() {
            [] => None,
            [m] => {
                let raw = &text[m.value.clone()];
                match serde_json::from_str::<serde_json::Value>(raw) {
                    Ok(serde_json::Value::Number(n)) if n.as_u64() == Some(DELAY_DAYS) => {
                        return EditPlan::Done;
                    }
                    Ok(serde_json::Value::Number(_)) => Some(raw.to_string()),
                    _ => {
                        return EditPlan::Unexpected(format!(
                            "settings の {KEY} が数でない ({raw})"
                        ));
                    }
                }
            }
            _ => {
                return EditPlan::Unexpected(format!("settings に {KEY} が {} つある", hits.len()));
            }
        };
        let payload = match json::set_top_level(text, KEY, &DELAY_DAYS.to_string()) {
            Ok(p) => p,
            Err(e) => return EditPlan::Unexpected(format!("settings を書き換えられない ({e})")),
        };
        // 書き換えたものを読み直し、key の外が同じで、key が日数になったことを確かめる
        let mut after: serde_json::Map<String, serde_json::Value> =
            match serde_json::from_str(&payload) {
                Ok(serde_json::Value::Object(m)) => m,
                _ => {
                    return EditPlan::Unexpected(
                        "書き換えた settings が object として読めない".to_string(),
                    );
                }
            };
        let mut rest = before.clone();
        rest.remove(KEY);
        if after.remove(KEY).and_then(|v| v.as_u64()) != Some(DELAY_DAYS) || after != rest {
            return EditPlan::Unexpected(
                "書き換えた settings を読み直すと、値の外が変わっている".to_string(),
            );
        }
        EditPlan::Write(DelayEdit {
            before: before_value,
            payload,
        })
    }

    fn payload<'a>(&self, edit: &'a DelayEdit) -> &'a str {
        &edit.payload
    }

    fn diff_kind(&self, edit: &DelayEdit) -> Kind {
        if edit.before.is_some() {
            Kind::Fix
        } else {
            Kind::Missing
        }
    }

    fn check_head(&self, edit: &DelayEdit) -> String {
        format!(
            "Orca の Update delay が{} → {DELAY_DAYS} 日にする",
            edit.before_shown()
        )
    }

    fn check_log(&self, tag: &str, db_path: &Path, _edit: &DelayEdit) -> String {
        format!(
            "{tag}{KEY} を {DELAY_DAYS} にする (apply で): {} の settings",
            db_path.display()
        )
    }

    fn busy_text(&self, edit: &DelayEdit, busy_shown: &str) -> String {
        format!(
            "Orca の Update delay が{}。Orca が動いているので {DELAY_DAYS} 日にしない ({busy_shown}) → ※ の手順で直す",
            edit.before_shown()
        )
    }

    fn applied_log(&self, profile: &str, revision: i64, _edit: &DelayEdit) -> String {
        format!(
            "書きました: Orca の profile {profile} の settings の {KEY} を {DELAY_DAYS} (revision {revision})"
        )
    }

    fn applied_text(&self, edit: &DelayEdit, copied: &str) -> String {
        format!(
            "Orca の Update delay を {DELAY_DAYS} 日にした (前は{})。次に起こした Orca から効く。書く前の db は {copied}",
            match &edit.before {
                Some(v) => format!(" {v} 日"),
                None => "無かった".to_string(),
            }
        )
    }
}
