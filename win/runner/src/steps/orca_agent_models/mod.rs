//! orca-agent-models (order 98): Windows の Orca (道具の switch `windowsOrca`) の起動時デフォルトモデルと effort を、
//! `agent-selector` (`nix/pkgs/agent-selector/src/choice.rs`) の既定と同期する。
//! Windows にしか無い手順で、Orca を入れるのは手順 `orca` (order 97。`Install-Orca.ps1`)。
//!
//! 置き場所と反映の仕組みは Orca 1.4.288 の実コード (`out/shared/agent-launch/choices/`・`out/shared/native-chat/input/session-options/`・
//! `out/shared/agent-session/options/catalog-providers/`) で確かめた:
//!
//! - `%APPDATA%\orca\profiles\<profile>\profile-state.db` の `profile_state_documents` (`domain = 'settings'`) の最上位キー
//!   `agentLaunchChoices` (`Record<AgentId, { model?: string, options?: { effort?: string, ... } }>`) が、TUI (`terminal`) と
//!   Native Chat (`chat`) の両方の既定設定の正本になる
//! - TUI 起動 (`projectAgentLaunchProfile`) は `agentLaunchChoices[agent]` から `--model` / `--effort` (`codex` は `-m` / `-c model_reasoning_effort=...`)
//!   を生成し、`agentPermissionDefault` / `agentPermissionOverrides` / `agentDefaultArgs` と合成する
//! - Native Chat 起動 (`structuredLaunchSeedOptions`) は `resolveAgentChoiceLayers` で `[remembered(nativeChatSessionOptions), defaults(agentLaunchChoices), action, explicit]`
//!   の順に重ねるため、`agentLaunchChoices` がチャット履歴キャッシュ (`nativeChatSessionOptions`) より優先される。
//!   そのため `nativeChatSessionOptions` は書き換えず、`agentLaunchChoices` の `claude`・`antigravity`・`codex` の `model` と `options.effort` だけを同期する
//! - `antigravity` は Orca のモデルカタログ・Settings UI・TUI 起動のいずれも family 名と effort を分ける (`gemini-4-neon` + `effort = "high"`) ため、
//!   `agent-selector` の `AGY_DEFAULT_MODEL` (`gemini-4-neon-high`) を Orca の `parseAntigravityLevelModelId` と同じ規則で分解して書き込む
//! - `agentLaunchChoices` 内の他エージェント、対象 3 エージェントの `effort` 以外のオプション (`fastMode`・`serviceTier` 等)、および
//!   `agentLaunchChoices` 以外のトップレベル設定 (`defaultTuiAgent`・権限設定・`agentDefaultArgs` 等) はそのまま保持する
//!
//! SQLite の読み書き・排他・バックアップ・最上位 JSON の部分置換は [`super::orca_profile_state`] を共有する。
//! `agent-selector` の既定との一致は試験 (`tests::defaults_match_agent_selector`) が突き合わせる。
//! dotfiles-private の `docs/adr/184_win_orca_agent_models_*`。

#[cfg(test)]
mod tests;

use super::orca_profile_state::{EditPlan, SettingsEditor, json, run_settings_step};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok};
use crate::context::Ctx;
use crate::report::Kind;
use serde_json::{Map, Value};
use std::path::Path;

/// 手順の名前
pub const ID: &str = "orca-agent-models";
/// settings の key
const KEY: &str = "agentLaunchChoices";
/// 写しの置き場 (記録の置き場からの相対。`/` 区切り)
const BACKUP_REL: &str = "orca-agent-models/backup";
/// 書く payload を書く本文に渡すファイル (記録の置き場からの相対。`/` 区切り。書いたら消す)
const PAYLOAD_REL: &str = "orca-agent-models/next-settings.json";

/// `agent-selector` (`nix/pkgs/agent-selector/src/choice.rs`) の既定と揃える値。
/// `tests::defaults_match_agent_selector` が `choice.rs` と突き合わせる。
pub const CLAUDE_DEFAULT_MODEL: &str = "claude-opus-5-6";
pub const CLAUDE_DEFAULT_EFFORT: &str = "high";
pub const AGY_DEFAULT_MODEL: &str = "gemini-4-neon-high";
pub const CODEX_DEFAULT_MODEL: &str = "gpt-6.3-astra";
pub const CODEX_DEFAULT_EFFORT: &str = "high";

/// Orca (`agent-session-option-catalog-antigravity.js`) の `ANTIGRAVITY_EFFORT_LEVELS` と同じ一覧。
const ANTIGRAVITY_EFFORT_LEVELS: [&str; 7] =
    ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// Orca が動いているときの ※ の行 (終えるのは人が画面でする)
pub const QUIT_NOTE: &str = "[段 2: 画面] Orca を終える (× で閉じてもタスクトレイ (通知領域) に残って動き続けるので、トレイのアイコンからも終える)。終えたら dotfiles apply --steps orca-agent-models を流し直す";
/// profile がまだできていないときの ※ の行
pub const FIRST_RUN_NOTE: &str = "[段 2: 画面] Orca を一度起こしてから終え (タスクトレイからも)、dotfiles apply --steps orca-agent-models を流し直す";

/// 1 エージェント分の目標設定
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentTarget {
    pub agent: &'static str,
    pub model: &'static str,
    pub effort: Option<&'static str>,
}

/// `agy` のレベル付きモデル ID (`<family>-<level>` または `<family>:<level>`) を、Orca の
/// `parseAntigravityLevelModelId` と同じ規則で `(family, Some(level))` に分解する。
/// レベル接尾辞を持たない ID は `(model_id, None)` のまま返す。
pub fn split_antigravity_level_model(model_id: &str) -> (&str, Option<&str>) {
    for level in ANTIGRAVITY_EFFORT_LEVELS {
        for sep in ['-', ':'] {
            if let Some(rest) = model_id.strip_suffix(level)
                && let Some(family) = rest.strip_suffix(sep)
                && !family.is_empty()
            {
                return (family, Some(level));
            }
        }
    }
    (model_id, None)
}

/// 同期対象 3 エージェント (`claude`・`antigravity`・`codex`) の目標設定
pub fn target_models() -> [AgentTarget; 3] {
    let (agy_model, agy_effort) = split_antigravity_level_model(AGY_DEFAULT_MODEL);
    [
        AgentTarget {
            agent: "claude",
            model: CLAUDE_DEFAULT_MODEL,
            effort: Some(CLAUDE_DEFAULT_EFFORT),
        },
        AgentTarget {
            agent: "antigravity",
            model: agy_model,
            effort: agy_effort,
        },
        AgentTarget {
            agent: "codex",
            model: CODEX_DEFAULT_MODEL,
            effort: Some(CODEX_DEFAULT_EFFORT),
        },
    ]
}

fn format_model_effort(model: Option<&str>, effort: Option<&str>) -> String {
    match (model, effort) {
        (Some(m), Some(e)) => format!("{m} ({e})"),
        (Some(m), None) => m.to_string(),
        (None, Some(e)) => format!("モデル未設定 ({e})"),
        (None, None) => "未設定".to_string(),
    }
}

fn target_summary() -> String {
    target_models()
        .iter()
        .map(|t| {
            format!(
                "{}={}",
                t.agent,
                format_model_effort(Some(t.model), t.effort)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 形が違うときの ※ の行 (runner は書かない)
pub fn hand_note() -> String {
    format!(
        "[段 2: 画面] runner は書かないので、Orca の Settings → Agents で各エージェントの既定モデルと effort を手動で選ぶ ({})",
        target_summary()
    )
}

pub struct OrcaAgentModels;

impl Step for OrcaAgentModels {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 98,
            title: "Orca の起動時デフォルトモデルと effort (TUI・Native Chat 共通の agentLaunchChoices) を agent-selector の既定 (claude・antigravity・codex) と同期する (Orca が閉じているときだけ書く)",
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
        &["orca"]
    }
}

struct Editor;

#[derive(Clone, Debug, PartialEq, Eq)]
struct AgentDiff {
    agent: &'static str,
    before_model: Option<String>,
    before_effort: Option<String>,
    after_model: &'static str,
    after_effort: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ModelsEdit {
    diffs: Vec<AgentDiff>,
    /// 対象 3 エージェントのいずれも既存の model・effort を持っていなければ true (`Kind::Missing`)
    all_missing: bool,
    payload: String,
}

impl ModelsEdit {
    fn diff_summary(&self) -> String {
        self.diffs
            .iter()
            .map(|d| {
                format!(
                    "{}: {} → {}",
                    d.agent,
                    format_model_effort(d.before_model.as_deref(), d.before_effort.as_deref()),
                    format_model_effort(Some(d.after_model), d.after_effort)
                )
            })
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

struct AgentState {
    model: Option<String>,
    effort: Option<String>,
    obj: Map<String, Value>,
}

fn read_agent_state(agent: &str, entry: Option<&Value>) -> Result<AgentState, String> {
    let Some(val) = entry else {
        return Ok(AgentState {
            model: None,
            effort: None,
            obj: Map::new(),
        });
    };
    let Some(obj) = val.as_object() else {
        return Err(format!("settings の {KEY}.{agent} が object でない"));
    };
    let model = match obj.get("model") {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err(format!("settings の {KEY}.{agent}.model が文字列でない")),
    };
    let effort = match obj.get("options") {
        None => None,
        Some(Value::Object(opts)) => match opts.get("effort") {
            None => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => {
                return Err(format!(
                    "settings の {KEY}.{agent}.options.effort が文字列でない"
                ));
            }
        },
        Some(_) => {
            return Err(format!(
                "settings の {KEY}.{agent}.options が object でない"
            ));
        }
    };
    Ok(AgentState {
        model,
        effort,
        obj: obj.clone(),
    })
}

impl SettingsEditor for Editor {
    type Edit = ModelsEdit;

    fn id(&self) -> &'static str {
        ID
    }

    fn subject(&self) -> &'static str {
        "既定モデルと effort"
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
        format!(
            "登録済みです: Orca の profile {profile} の settings の {KEY} ({})",
            target_summary()
        )
    }

    fn done_text(&self, profile: &str, cleaned_shown: &str) -> String {
        format!(
            "Orca の既定モデルと effort は揃っている ({}。profile {profile} の settings の {KEY}){cleaned_shown}",
            target_summary()
        )
    }

    fn done_stale_text(&self, tag: &str) -> String {
        format!(
            "{tag}Orca の既定モデルと effort は揃っている ({})。前に落ちた runner の印 (maintenance) が残っている (Orca が起動しないことがある) → apply で片付ける",
            target_summary()
        )
    }

    fn done_reread_text(&self) -> String {
        format!(
            "Orca の既定モデルと effort は揃っている ({}。読み直したら揃っていた)",
            target_summary()
        )
    }

    fn plan_settings(&self, text: &str, before: &Map<String, Value>) -> EditPlan<ModelsEdit> {
        let members = match json::top_members(text) {
            Ok(m) => m,
            Err(e) => return EditPlan::Unexpected(format!("settings を読めない ({e})")),
        };
        let hits: Vec<&json::Member> = members.iter().filter(|m| m.key == KEY).collect();
        let existing_choices: Map<String, Value> = match hits.as_slice() {
            [] => Map::new(),
            [m] => {
                let raw = &text[m.value.clone()];
                match serde_json::from_str::<Value>(raw) {
                    Ok(Value::Object(map)) => map,
                    _ => {
                        return EditPlan::Unexpected(format!("settings の {KEY} が object でない"));
                    }
                }
            }
            _ => {
                return EditPlan::Unexpected(format!("settings に {KEY} が {} つある", hits.len()));
            }
        };

        let targets = target_models();
        let mut next_choices = existing_choices.clone();
        let mut diffs = Vec::new();
        let mut any_existing_value = false;

        for target in targets {
            let AgentState {
                model: before_model,
                effort: before_effort,
                mut obj,
            } = match read_agent_state(target.agent, existing_choices.get(target.agent)) {
                Ok(v) => v,
                Err(e) => return EditPlan::Unexpected(e),
            };
            if before_model.is_some() || before_effort.is_some() {
                any_existing_value = true;
            }
            if before_model.as_deref() == Some(target.model)
                && before_effort.as_deref() == target.effort
            {
                continue;
            }
            obj.insert("model".to_string(), Value::String(target.model.to_string()));
            match target.effort {
                Some(eff) => {
                    let mut opts = obj
                        .remove("options")
                        .and_then(|v| match v {
                            Value::Object(m) => Some(m),
                            _ => None,
                        })
                        .unwrap_or_default();
                    opts.insert("effort".to_string(), Value::String(eff.to_string()));
                    obj.insert("options".to_string(), Value::Object(opts));
                }
                None => {
                    if let Some(Value::Object(mut opts)) = obj.remove("options") {
                        opts.remove("effort");
                        if !opts.is_empty() {
                            obj.insert("options".to_string(), Value::Object(opts));
                        }
                    }
                }
            }
            next_choices.insert(target.agent.to_string(), Value::Object(obj));
            diffs.push(AgentDiff {
                agent: target.agent,
                before_model,
                before_effort,
                after_model: target.model,
                after_effort: target.effort,
            });
        }

        if diffs.is_empty() {
            return EditPlan::Done;
        }

        let next_raw = serde_json::to_string(&Value::Object(next_choices.clone()))
            .expect("Map<String, Value> は JSON にいつも書ける");
        let payload = match json::set_top_level(text, KEY, &next_raw) {
            Ok(p) => p,
            Err(e) => return EditPlan::Unexpected(format!("settings を書き換えられない ({e})")),
        };

        // 書き換えたものを読み直し、KEY の外が同じで、KEY が期待どおりであることを確かめる
        let mut after: Map<String, Value> = match serde_json::from_str(&payload) {
            Ok(Value::Object(m)) => m,
            _ => {
                return EditPlan::Unexpected(
                    "書き換えた settings が object として読めない".to_string(),
                );
            }
        };
        let mut rest = before.clone();
        rest.remove(KEY);
        let after_choices = after.remove(KEY);
        if after_choices != Some(Value::Object(next_choices)) || after != rest {
            return EditPlan::Unexpected(
                "書き換えた settings を読み直すと、値の外が変わっている".to_string(),
            );
        }

        EditPlan::Write(ModelsEdit {
            diffs,
            all_missing: !any_existing_value,
            payload,
        })
    }

    fn payload<'a>(&self, edit: &'a ModelsEdit) -> &'a str {
        &edit.payload
    }

    fn diff_kind(&self, edit: &ModelsEdit) -> Kind {
        if edit.all_missing {
            Kind::Missing
        } else {
            Kind::Fix
        }
    }

    fn check_head(&self, edit: &ModelsEdit) -> String {
        format!(
            "Orca の既定モデルと effort を揃える ({})",
            edit.diff_summary()
        )
    }

    fn check_log(&self, tag: &str, db_path: &Path, edit: &ModelsEdit) -> String {
        format!(
            "{tag}{KEY} を揃える (apply で): {} の settings ({})",
            db_path.display(),
            edit.diff_summary()
        )
    }

    fn busy_text(&self, edit: &ModelsEdit, busy_shown: &str) -> String {
        format!(
            "Orca の既定モデルと effort に差がある ({})。Orca が動いているので書かない ({busy_shown}) → ※ の手順で直す",
            edit.diff_summary()
        )
    }

    fn applied_log(&self, profile: &str, revision: i64, edit: &ModelsEdit) -> String {
        format!(
            "書きました: Orca の profile {profile} の settings の {KEY} ({}; revision {revision})",
            edit.diff_summary()
        )
    }

    fn applied_text(&self, edit: &ModelsEdit, copied: &str) -> String {
        format!(
            "Orca の既定モデルと effort を揃えた ({})。次に起こした Orca から効く。書く前の db は {copied}",
            edit.diff_summary()
        )
    }
}
