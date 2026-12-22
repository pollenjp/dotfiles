//! claude-model-settings (order 50): Windows の Claude Code の settings.json の `modelSettings.<モデル>.<キー>` (モデルごとの値。今は auto-compact の
//! 窓を 1M に固定する `autoCompactWindow`) に、dotfiles の `nix/files/claude/model-settings.json` の値を書く。Linux の
//! `nix/scripts/bootstrap-claude-model-settings.sh` に当たり、書き方は同じ:
//!
//! - ファイルにあるモデル・キーだけを書く。同じモデルのほかのキー (Claude Code が書く値) と、ほかのモデルは残す
//! - ファイルから外したキーは消さない
//! - 違う値は書いた値に戻し、元の値を出す (Claude Code の「Autocompact now defaults to …」の選択で Apply を選んで下げた窓も、次の apply で戻る)
//!
//! `~/.claude-<名前>\settings.json` は `~/.claude\settings.json` への symlink なので (手順 claude-accounts)、claude-<名前> のアカウントにも効く。
//! なぜ 1M に固定するか・選択が出るかは nix/README.md の「auto-compact の窓を 1M に固定する」。

use super::claude_settings;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::ojson::OValue;
use crate::report::Kind;

/// modelSettings に書く値の元 (dotfiles の clone の中。Linux の home-manager も同じファイルを置く)
pub const SOURCE: &str = "nix/files/claude/model-settings.json";

pub struct ClaudeModelSettings;

impl Step for ClaudeModelSettings {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "claude-model-settings",
            order: 50,
            title: "Claude Code の settings.json の modelSettings に nix/files/claude/model-settings.json の値 (auto-compact の窓を 1M に固定) を書く",
            gate: Gate::Tool("windowsClaudeCode"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let src = ctx.repo_path(SOURCE);
        let desired = match std::fs::read_to_string(&src)
            .map_err(|e| e.to_string())
            .and_then(|t| OValue::parse(&t))
        {
            Ok(v) if shape_ok(&v) => v,
            Ok(_) => {
                let why = format!(
                    "{} が {{<モデル>: {{<キー>: <値>, ...}}, ...}} の形ではない",
                    src.display()
                );
                ctx.say(format!("!! {why}"));
                return vec![Outcome::new(Kind::Failed, why)];
            }
            Err(e) => {
                let why = format!("{} が読めない ({e})", src.display());
                ctx.say(format!("!! {why}"));
                return vec![Outcome::new(Kind::Failed, why)];
            }
        };
        let path = claude_settings::path(ctx);
        let (before, existed) = match claude_settings::load(&path) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![Outcome::new(Kind::Failed, e)];
            }
        };
        let (after, changes) = match merge(&before, &desired) {
            Ok(v) => v,
            Err(why) => {
                let why = format!("{} の {why} → 手で直す", path.display());
                ctx.say(format!("!! {why}"));
                return vec![Outcome::new(Kind::Failed, why)];
            }
        };
        for c in &changes {
            ctx.say(format!("  {c}"));
        }
        vec![claude_settings::apply_change(
            ctx,
            mode,
            &path,
            (&before, existed),
            &after,
            "modelSettings",
            "新しい Claude Code の会話から効く (実行中の会話は /autocompact で今の値を確かめる)",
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

/// `{<モデル>: {<キー>: <値>, ...}, ...}` の形か (bash の版の jq の確かめと同じ)。
fn shape_ok(v: &OValue) -> bool {
    matches!(v, OValue::Object(models) if models.iter().all(|(_, m)| matches!(m, OValue::Object(_))))
}

/// settings.json の modelSettings に `desired` の値を重ねた中身と、変えたキーの行 (`<モデル>.<キー>: <今の値> -> <書く値>`)。modelSettings か
/// その中のモデルの値が object でなければ、上書きで手の値を消さないよう理由を返す。
fn merge(before: &OValue, desired: &OValue) -> Result<(OValue, Vec<String>), String> {
    let mut current = match before.get("modelSettings") {
        None | Some(OValue::Null) => OValue::Object(Vec::new()),
        Some(v @ OValue::Object(_)) => v.clone(),
        Some(_) => return Err("modelSettings が map (JSON object) ではない".to_string()),
    };
    let OValue::Object(models) = desired else {
        unreachable!("shape_ok で確かめた")
    };
    let mut changes = Vec::new();
    for (model, keys) in models {
        let mut entry = match current.get(model) {
            None | Some(OValue::Null) => OValue::Object(Vec::new()),
            Some(v @ OValue::Object(_)) => v.clone(),
            Some(_) => {
                return Err(format!(
                    "modelSettings.{model} が map (JSON object) ではない"
                ));
            }
        };
        let OValue::Object(keys) = keys else {
            unreachable!("shape_ok で確かめた")
        };
        for (key, value) in keys {
            let now = entry.get(key).map(OValue::to_value);
            if now.as_ref() == Some(&value.to_value()) {
                continue;
            }
            let shown = now.map_or_else(|| "(無し)".to_string(), |v| v.to_string());
            changes.push(format!("{model}.{key}: {shown} -> {}", value.to_value()));
            entry.set(key, value.clone());
        }
        current.set(model, entry);
    }
    let mut after = before.clone();
    if !changes.is_empty() {
        after.set("modelSettings", current);
    }
    Ok((after, changes))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - repo の model-settings.json を書く (claude-opus-5-6 (agent-selector の既定) と claude-opus-5-5 の autoCompactWindow が 1000000)。同じモデルのほかのキー・ほかのモデル・他のキーは
    //!   残し、2 回目は登録済み
    //! - 違う値 (選択で下げた窓) は戻し、変えたキーだけを行に出す
    //! - modelSettings (か、その中のモデルの値) が object でなければ failed で書かない。形の合わない元も failed

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn run(t: &TempDir, repo: &Path, mode: Mode) -> Outcome {
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: repo.to_path_buf(),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        ClaudeModelSettings.run(&mut ctx, mode).remove(0)
    }

    fn repo() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
    }

    #[test]
    fn writes_the_repo_values_and_keeps_the_rest() {
        let t = TempDir::new("claude-model-settings");
        let p = t.write(
            "home/.claude/settings.json",
            "{\"effortLevel\": \"high\", \"modelSettings\": {\"claude-opus-5-5\": {\"effortLevel\": \"max\"}, \"claude-opus-4-8\": {\"autoCompactWindow\": 400000}}}\n",
        );
        assert_eq!(run(&t, &repo(), Mode::Check).kind, Kind::Fix);
        assert_eq!(
            run(&t, &repo(), Mode::Apply { force: false }).kind,
            Kind::Ok
        );
        let v = OValue::parse(&std::fs::read_to_string(&p).unwrap())
            .unwrap()
            .to_value();
        assert_eq!(
            v["modelSettings"]["claude-opus-5-6"]["autoCompactWindow"],
            1_000_000
        );
        assert_eq!(
            v["modelSettings"]["claude-opus-5-5"]["autoCompactWindow"],
            1_000_000
        );
        assert_eq!(v["modelSettings"]["claude-opus-5-5"]["effortLevel"], "max");
        assert_eq!(
            v["modelSettings"]["claude-opus-4-8"]["autoCompactWindow"],
            400_000
        );
        assert_eq!(v["effortLevel"], "high");
        assert_eq!(run(&t, &repo(), Mode::Check).kind, Kind::Ok);
    }

    #[test]
    fn puts_back_a_lowered_window() {
        let before = OValue::parse(
            "{\"modelSettings\": {\"a\": {\"autoCompactWindow\": 400000}, \"b\": {\"autoCompactWindow\": 800000}}}",
        )
        .unwrap();
        let desired = OValue::parse(
            "{\"a\": {\"autoCompactWindow\": 1000000}, \"b\": {\"autoCompactWindow\": 800000}}",
        )
        .unwrap();
        let (after, changes) = merge(&before, &desired).unwrap();
        assert_eq!(changes, vec!["a.autoCompactWindow: 400000 -> 1000000"]);
        assert_eq!(
            after.to_value()["modelSettings"]["a"]["autoCompactWindow"],
            1_000_000
        );
        let (same, none) = merge(&after, &desired).unwrap();
        assert!(none.is_empty());
        assert_eq!(same.to_value(), after.to_value());
    }

    #[test]
    fn refuses_bad_shapes() {
        let desired = OValue::parse("{\"a\": {\"autoCompactWindow\": 1000000}}").unwrap();
        for bad in [
            "{\"modelSettings\": []}",
            "{\"modelSettings\": {\"a\": \"x\"}}",
        ] {
            assert!(
                merge(&OValue::parse(bad).unwrap(), &desired).is_err(),
                "{bad}"
            );
        }
        assert!(!shape_ok(&OValue::parse("[]").unwrap()));
        assert!(!shape_ok(&OValue::parse("{\"a\": 1}").unwrap()));

        let t = TempDir::new("claude-model-settings-bad");
        let repo = t.path().join("repo");
        t.write("repo/nix/files/claude/model-settings.json", "{\"a\": 1}");
        assert_eq!(
            run(&t, &repo, Mode::Apply { force: false }).kind,
            Kind::Failed
        );
        assert!(
            !t.path()
                .join("home")
                .join(".claude")
                .join("settings.json")
                .exists()
        );
    }
}
