//! claude-hook (order 50): Windows の Claude Code の settings.json の `hooks` に、runner が写した hook の口 (`%USERPROFILE%\.claude\hooks\
//! dotfiles-claude.exe`。claude-files が写す) を登録する。Linux の `nix/scripts/bootstrap-claude-hook.sh` に当たる。
//!
//! Windows に入れる hook は、Linux の hook のうち Rust に写したもの (`crate::hooks`) だけ。どれを入れ、どれを入れないかとわけは
//! dotfiles-private の docs/adr/065_win_claude_config_* と win/README.md の「Claude Code の設定」。
//!
//! 登録は exec form (`command` に exe のパス、`args` に引数。shell を通さない。Claude Code 2.1.139 から)。shell form にすると、Git Bash が
//! 見つからない Windows では PowerShell が command を読み、PreToolUse の hook の失敗が tool を止めうる。exec form は exe を直に起こすので、
//! どちらの shell にも頼らない。
//!
//! Linux と同じく、同じ event・matcher・if・command (と args) の組が既にあれば足さない。Linux と違い、この手順の口 (command の名前が
//! `dotfiles-claude.exe`) の登録で、今は入れない組 (前の版で入れた hook・別の場所の exe) は外す (この手順が持つ口なので)。ほかの hook と
//! キーの順は残す。
//!
//! op-reason の SSH の理由の hook (`op-reason.exe --hook claude`。0.10.0 から。`super::op_reason_hook`) も、SSH の中継を使うホストでだけ
//! PreToolUse の matcher `Bash|PowerShell` に exec form で 1 件置く ({type, command: op-reason.exe のフルパス, args: [--hook, claude],
//! timeout: 10, onFailure: continue})。Linux の bootstrap-claude-hook.sh の sync_op_reason_hook に当たる (Linux は matcher Bash で、
//! onFailure を書かない)。前に置いた op-reason の hook (command の名前が op-reason.exe で args が --hook claude の組。別の場所の exe も) は、
//! 今の形でなければ外し、中継を使わないホストでは外す。onFailure を continue にするのは、op-reason.exe が起きない (Smart App Control に
//! 止められた・まだ入っていない) ときに tool を止めないため (exec form では既定も止めないが、op-reason の README の Windows の形に合わせる。
//! Claude Code 2.1.295 から)。

use super::claude_settings::{self, HOOK_EXE, hook_exe};
use super::op_reason_hook;
use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::Ctx;
use crate::ojson::OValue;
use crate::report::Kind;

/// 登録する組 (event・matcher (空なら付けない)・if (空なら付けない)・hook の名前)。Linux の bootstrap-claude-hook.sh の同じ hook の行と同じ形。
///
/// Windows では PowerShell の tool が主の shell になり、Bash だけの matcher の hook は走らない (Claude Code の hooks の docs)。そこでコマンドを読む
/// hook は PowerShell も読む: guard (Linux の matcher が Bash のもの) は matcher を `Bash|PowerShell` にし、if で絞る hook (pr-assignee-nudge) は
/// 1 つの if が 1 つの tool しか名指せないので、PowerShell の組を別に足す (dotfiles-private の docs/adr/067_win_hook_guards_*)
pub const REGISTRATIONS: &[(&str, &str, &str, &str)] = &[
    (
        "PreToolUse",
        "Write|Edit|MultiEdit|NotebookEdit",
        "",
        "docs-guard",
    ),
    ("PostToolUse", "Skill", "", "run-through-nudge"),
    (
        "PostToolUse",
        "Bash",
        "Bash(gh pr create *)",
        "pr-assignee-nudge",
    ),
    (
        "PostToolUseFailure",
        "Bash",
        "Bash(gh pr create *)",
        "pr-assignee-nudge",
    ),
    (
        "PostToolUse",
        "PowerShell",
        "PowerShell(gh pr create *)",
        "pr-assignee-nudge",
    ),
    (
        "PostToolUseFailure",
        "PowerShell",
        "PowerShell(gh pr create *)",
        "pr-assignee-nudge",
    ),
    ("PreToolUse", "Bash|PowerShell", "", "xref-guard"),
    ("PreToolUse", "Bash|PowerShell", "", "gist-guard"),
    ("PreToolUse", "mcp__.*[Gg]ist.*", "", "gist-guard"),
    ("PreToolUse", "Bash|PowerShell", "", "install-iac-guard"),
    ("PreToolUse", "Bash|PowerShell", "", "public-vocab-guard"),
];

/// Linux の組の形に戻す (matcher の `Bash|PowerShell` は `Bash`。PowerShell だけの組 (if の PowerShell(…)) は None)。Linux の
/// bootstrap-claude-hook.sh と突き合わせるため
pub fn linux_form(matcher: &str, cond: &str) -> Option<(String, String)> {
    if matcher == "PowerShell" {
        return None;
    }
    let m = if matcher == "Bash|PowerShell" {
        "Bash"
    } else {
        matcher
    };
    Some((m.to_string(), cond.to_string()))
}

pub struct ClaudeHook;

impl Step for ClaudeHook {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "claude-hook",
            order: 50,
            title: "Claude Code の settings.json の hooks に、runner が写した hook の口 (dotfiles-claude.exe) を登録する",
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
        let exe = hook_exe(ctx);
        let op_exe = op_reason_hook::wanted(ctx);
        let op_cmd = op_exe.as_ref().map(|p| p.to_string_lossy().into_owned());
        let after = match with_hooks(&before, &exe.to_string_lossy(), op_cmd.as_deref()) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {}: {why}", path.display()));
                return vec![Outcome::new(
                    Kind::Failed,
                    format!("{}: {why} → 手で直す", path.display()),
                )];
            }
        };
        let mut o = claude_settings::apply_change(
            ctx,
            mode,
            &path,
            (&before, existed),
            &after,
            "hooks",
            "Claude Code を起動し直すと効く",
        );
        if !exe.is_file() {
            o = o.note(format!(
                "hook の口 {} が無い。claude-files の手順が写す (dotfiles apply)",
                exe.display()
            ));
        }
        if let Some(op) = op_exe.filter(|p| !p.is_file()) {
            o = o.note(op_reason_hook::missing_note(&op));
        }
        vec![o]
    }
}

/// op-reason の SSH の理由の hook の組の matcher (コマンドを読むほかの hook と同じく、PowerShell の tool も読む。Linux は Bash)
pub const OP_REASON_MATCHER: &str = "Bash|PowerShell";

/// op-reason の hook に渡す引数 (`--hook claude`)
fn op_reason_args() -> OValue {
    OValue::Array(vec![
        OValue::String("--hook".to_string()),
        OValue::String("claude".to_string()),
    ])
}

/// op-reason の hook の登録の 1 件 (`{type, command, args, timeout, onFailure}`)
fn op_reason_entry(exe: &str) -> OValue {
    OValue::Object(vec![
        ("type".to_string(), OValue::String("command".to_string())),
        ("command".to_string(), OValue::String(exe.to_string())),
        ("args".to_string(), op_reason_args()),
        (
            "timeout".to_string(),
            OValue::Number(op_reason_hook::TIMEOUT_SECS.into()),
        ),
        (
            "onFailure".to_string(),
            OValue::String("continue".to_string()),
        ),
    ])
}

/// op-reason の hook の登録か (command の名前が op-reason.exe で、args が `--hook claude`。別の場所の exe も)
fn is_op_reason(h: &OValue) -> bool {
    let command = str_of(h, "command");
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    name.eq_ignore_ascii_case(op_reason_hook::EXE_NAME) && h.get("args") == Some(&op_reason_args())
}

/// この組 (`event` の `matcher` の組) の hook `h` が、置きたい op-reason の hook そのものか
fn is_wanted_op_reason(event: &str, matcher: &str, h: &OValue, op: Option<&str>) -> bool {
    op.is_some_and(|exe| {
        event == "PreToolUse" && matcher == OP_REASON_MATCHER && *h == op_reason_entry(exe)
    })
}

/// command の名前が hook の口か (この手順の登録か。別の場所の口も)。
fn is_ours(command: &str) -> bool {
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    name.eq_ignore_ascii_case(HOOK_EXE)
}

/// hook の口に渡す引数 (`claude-hook <名前>`)
fn args_of(name: &str) -> OValue {
    OValue::Array(vec![
        OValue::String("claude-hook".to_string()),
        OValue::String(name.to_string()),
    ])
}

/// 登録の 1 件 (`{type, command, args, if?}`)
fn entry(exe: &str, cond: &str, name: &str) -> OValue {
    let mut e = vec![
        ("type".to_string(), OValue::String("command".to_string())),
        ("command".to_string(), OValue::String(exe.to_string())),
        ("args".to_string(), args_of(name)),
    ];
    if !cond.is_empty() {
        e.push(("if".to_string(), OValue::String(cond.to_string())));
    }
    OValue::Object(e)
}

fn str_of<'a>(v: &'a OValue, key: &str) -> &'a str {
    match v.get(key) {
        Some(OValue::String(s)) => s,
        _ => "",
    }
}

/// この組が登録済みか (同じ event・matcher・if・command・args)。
fn registered(
    hooks: &OValue,
    event: &str,
    matcher: &str,
    cond: &str,
    exe: &str,
    name: &str,
) -> bool {
    let want_args = args_of(name);
    let Some(OValue::Array(groups)) = hooks.get(event) else {
        return false;
    };
    groups.iter().any(|g| {
        str_of(g, "matcher") == matcher
            && matches!(g.get("hooks"), Some(OValue::Array(hs)) if hs.iter().any(|h| {
                str_of(h, "command") == exe && str_of(h, "if") == cond && h.get("args") == Some(&want_args)
            }))
    })
}

/// settings.json に、この手順の登録を入れたもの (ほかの hook とキーの順は残す)。`op` は置く op-reason の hook の op-reason.exe
/// (None なら前に置いたものを外すだけ)
fn with_hooks(settings: &OValue, exe: &str, op: Option<&str>) -> Result<OValue, String> {
    let mut hooks = match settings.get("hooks") {
        None | Some(OValue::Null) => OValue::Object(Vec::new()),
        Some(v @ OValue::Object(_)) => v.clone(),
        Some(_) => return Err("hooks が object でない".to_string()),
    };
    // 1. この手順の口の登録と op-reason の hook で、今は入れない組を外す。外して空になった組と event は消す (もとから空のものは残す)
    let keep = |event: &str, matcher: &str, h: &OValue| -> bool {
        if is_op_reason(h) {
            return is_wanted_op_reason(event, matcher, h, op);
        }
        !is_ours(str_of(h, "command"))
            || REGISTRATIONS.iter().any(|(ev, m, cond, name)| {
                *ev == event
                    && *m == matcher
                    && str_of(h, "if") == *cond
                    && str_of(h, "command") == exe
                    && h.get("args") == Some(&args_of(name))
            })
    };
    if let OValue::Object(events) = &mut hooks {
        events.retain_mut(|(event, groups)| {
            let OValue::Array(gs) = groups else {
                return true;
            };
            let had_groups = !gs.is_empty();
            gs.retain_mut(|g| {
                let matcher = str_of(g, "matcher").to_string();
                let Some(OValue::Array(hs)) = g.get("hooks").cloned() else {
                    return true;
                };
                let before = hs.len();
                let kept: Vec<OValue> = hs
                    .into_iter()
                    .filter(|h| keep(event, &matcher, h))
                    .collect();
                let emptied = kept.len() < before && kept.is_empty();
                g.set("hooks", OValue::Array(kept));
                !emptied
            });
            !(had_groups && gs.is_empty())
        });
    }
    // 2. 無い組を足す (event の配列の末尾に、1 件だけの組として。Linux の bootstrap-claude-hook.sh と同じ形)
    for (event, matcher, cond, name) in REGISTRATIONS {
        if registered(&hooks, event, matcher, cond, exe, name) {
            continue;
        }
        let mut group = Vec::new();
        if !matcher.is_empty() {
            group.push(("matcher".to_string(), OValue::String(matcher.to_string())));
        }
        group.push((
            "hooks".to_string(),
            OValue::Array(vec![entry(exe, cond, name)]),
        ));
        let mut list = match hooks.get(event) {
            Some(OValue::Array(a)) => a.clone(),
            None | Some(OValue::Null) => Vec::new(),
            Some(_) => return Err(format!("hooks.{event} が配列でない")),
        };
        list.push(OValue::Object(group));
        hooks.set(event, OValue::Array(list));
    }
    // 3. op-reason の hook が無ければ足す (PreToolUse の末尾に、1 件だけの組として)
    if let Some(op_exe) = op {
        let mut list = match hooks.get("PreToolUse") {
            Some(OValue::Array(a)) => a.clone(),
            None | Some(OValue::Null) => Vec::new(),
            Some(_) => return Err("hooks.PreToolUse が配列でない".to_string()),
        };
        let present = list.iter().any(|g| {
            let matcher = str_of(g, "matcher");
            matches!(g.get("hooks"), Some(OValue::Array(hs)) if hs
                .iter()
                .any(|h| is_wanted_op_reason("PreToolUse", matcher, h, op)))
        });
        if !present {
            list.push(OValue::Object(vec![
                (
                    "matcher".to_string(),
                    OValue::String(OP_REASON_MATCHER.to_string()),
                ),
                (
                    "hooks".to_string(),
                    OValue::Array(vec![op_reason_entry(op_exe)]),
                ),
            ]));
            hooks.set("PreToolUse", OValue::Array(list));
        }
    }
    let mut result = settings.clone();
    result.set("hooks", hooks);
    Ok(result)
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 無ければ 10 件を exec form (command・args) で足し、2 回目は登録済み。ほかの hook・キーの順は残す
    //! - 前の版の口の登録 (今は入れない hook・別の場所の exe) は外し、外して空になった組・event は消す (もとから空のものは残す)
    //! - hooks が object でない・event が配列でない settings.json は failed (書かない)
    //! - 登録する組 (event・matcher・if) は Linux の bootstrap-claude-hook.sh の同じ hook の行と同じ (matcher の Bash|PowerShell は Bash と読み、
    //!   PowerShell だけの組は除く)。コマンドを読む hook は PowerShell の tool でも走る
    //! - op-reason の SSH の理由の hook: 中継を使うホストでは PreToolUse の Bash|PowerShell に exec form で 1 件置き (op-reason.exe のフルパス・
    //!   args の --hook claude・timeout 10・onFailure continue)、2 回目は同じ。前に置いたもの (別の場所の exe・別の timeout) は今の形の
    //!   1 件に差し替え、同じ組のほかの hook は残す。中継を使わないホストでは外し、外して空になった組は消す。Linux の
    //!   bootstrap-claude-hook.sh の登録と、event・args・timeout が同じ (matcher は Bash を Bash|PowerShell と読む)
    //! - 中継を使うホストで op-reason.exe が無ければ、登録して締めの行に知らせる

    use super::*;
    use crate::hooks;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    const EXE: &str = "C:\\Users\\u\\.claude\\hooks\\dotfiles-claude.exe";
    const OP: &str = "C:\\Users\\u\\AppData\\Local\\Programs\\op-reason\\op-reason.exe";

    /// PreToolUse の op-reason の hook (command の名前が op-reason.exe で args が --hook claude) を、組の matcher と一緒に並べる
    fn op_hooks(v: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
        v["hooks"]["PreToolUse"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|g| {
                let m = g["matcher"].as_str().unwrap_or("").to_string();
                g["hooks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|h| {
                        h["command"]
                            .as_str()
                            .is_some_and(|c| c.to_ascii_lowercase().ends_with("op-reason.exe"))
                            && h["args"] == serde_json::json!(["--hook", "claude"])
                    })
                    .map(move |h| (m.clone(), h.clone()))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn op_wanted() -> (String, serde_json::Value) {
        (
            "Bash|PowerShell".to_string(),
            serde_json::json!({"type": "command", "command": OP, "args": ["--hook", "claude"], "timeout": 10, "onFailure": "continue"}),
        )
    }

    #[test]
    fn places_and_removes_the_op_reason_hook() {
        // 中継を使うホスト: 1 件置き、2 回目は同じ
        let before = OValue::parse("{\"hooks\": {\"PreToolUse\": [{\"matcher\": \"Write\", \"hooks\": [{\"type\": \"command\", \"command\": \"pjp hub guard\"}]}]}}").unwrap();
        let after = with_hooks(&before, EXE, Some(OP)).unwrap();
        let v = after.to_value();
        assert_eq!(op_hooks(&v), vec![op_wanted()], "{v}");
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.last().unwrap()["matcher"], "Bash|PowerShell");
        assert_eq!(pre[0]["hooks"][0]["command"], "pjp hub guard");
        assert_eq!(with_hooks(&after, EXE, Some(OP)).unwrap().to_value(), v);

        // 前に置いたもの (別の場所の exe・別の timeout。同じ組にほかの hook) は、今の形の 1 件に差し替わり、ほかの hook は残る
        let mut stale = v.clone();
        stale["hooks"]["PreToolUse"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"matcher": "Bash", "hooks": [
                {"type": "command", "command": "mine.exe"},
                {"type": "command", "command": "D:/old/OP-REASON.EXE", "args": ["--hook", "claude"], "timeout": 5}
            ]}));
        let after2 = with_hooks(&OValue::parse(&stale.to_string()).unwrap(), EXE, Some(OP))
            .unwrap()
            .to_value();
        assert_eq!(op_hooks(&after2), vec![op_wanted()], "{after2}");
        assert!(after2.to_string().contains("mine.exe"), "{after2}");
        assert!(!after2.to_string().contains("D:/old"), "{after2}");

        // 中継を使わないホスト: 外し、外して空になった組は消す (ほかの登録は残る)
        let removed = with_hooks(&after, EXE, None).unwrap().to_value();
        assert!(op_hooks(&removed).is_empty(), "{removed}");
        assert_eq!(
            removed["hooks"]["PreToolUse"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|g| g["hooks"].as_array().is_some_and(|h| h.is_empty()))
                .count(),
            0,
            "{removed}"
        );
        assert_eq!(removed, with_hooks(&before, EXE, None).unwrap().to_value());

        // args の違う op-reason.exe の登録 (ほかの道具が置いたもの) には触らない
        let other = OValue::parse("{\"hooks\": {\"PreToolUse\": [{\"matcher\": \"Bash\", \"hooks\": [{\"type\": \"command\", \"command\": \"C:\\\\x\\\\op-reason.exe\", \"args\": [\"--hook\", \"codex\"]}]}]}}").unwrap();
        let kept = with_hooks(&other, EXE, None).unwrap().to_value();
        assert!(kept.to_string().contains("\"codex\""), "{kept}");
    }

    /// Linux の bootstrap-claude-hook.sh の sync_op_reason_hook が置く形と、event・args・timeout が同じ
    #[test]
    fn op_reason_hook_follows_linux() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../nix/scripts/bootstrap-claude-hook.sh"),
        )
        .unwrap();
        assert!(
            text.contains(".hooks.PreToolUse += [{matcher: \"Bash\", hooks: [{type: \"command\", command: $cmd, args: [\"--hook\", \"claude\"], timeout: 10}]}]"),
            "Linux の登録の形が変わった (event・matcher・args・timeout をここと揃える)"
        );
        assert_eq!(
            linux_form(OP_REASON_MATCHER, ""),
            Some(("Bash".to_string(), String::new()))
        );
        assert_eq!(op_reason_hook::TIMEOUT_SECS, 10);
    }

    #[test]
    fn adds_exec_form_entries_and_keeps_others() {
        let before = OValue::parse(
            "{\"theme\": \"dark\", \"hooks\": {\"PreToolUse\": [{\"matcher\": \"Write\", \"hooks\": [{\"type\": \"command\", \"command\": \"pjp hub guard\"}]}]}, \"env\": {}}",
        )
        .unwrap();
        let after = with_hooks(&before, EXE, None).unwrap();
        let text = after.to_pretty();
        assert!(text.find("\"theme\"").unwrap() < text.find("\"hooks\"").unwrap());
        assert!(text.find("\"hooks\"").unwrap() < text.find("\"env\"").unwrap());
        let v = after.to_value();
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), 7);
        assert_eq!(pre[0]["hooks"][0]["command"], "pjp hub guard");
        assert_eq!(pre[1]["matcher"], "Write|Edit|MultiEdit|NotebookEdit");
        assert_eq!(pre[2]["matcher"], "Bash|PowerShell");
        assert_eq!(
            pre[2]["hooks"][0]["args"],
            serde_json::json!(["claude-hook", "xref-guard"])
        );
        assert_eq!(pre[4]["matcher"], "mcp__.*[Gg]ist.*");
        assert_eq!(
            pre[6]["hooks"][0]["args"],
            serde_json::json!(["claude-hook", "public-vocab-guard"])
        );
        assert_eq!(pre[1]["hooks"][0]["command"], EXE);
        assert_eq!(
            pre[1]["hooks"][0]["args"],
            serde_json::json!(["claude-hook", "docs-guard"])
        );
        assert!(pre[1]["hooks"][0].get("if").is_none());
        let post = v["hooks"]["PostToolUse"].as_array().unwrap();
        assert_eq!(post[1]["hooks"][0]["if"], "Bash(gh pr create *)");
        assert_eq!(
            v["hooks"]["PostToolUseFailure"][0]["hooks"][0]["args"][1],
            "pr-assignee-nudge"
        );
        // 2 回目は同じ
        assert_eq!(with_hooks(&after, EXE, None).unwrap().to_value(), v);
    }

    #[test]
    fn removes_stale_entries_of_ours() {
        let before = OValue::parse(&format!(
            "{{\"hooks\": {{\"PreToolUse\": [{{\"matcher\": \"Bash\", \"hooks\": [{{\"type\": \"command\", \"command\": \"{old}\", \"args\": [\"claude-hook\", \"xref-guard\"]}}]}}, {{\"matcher\": \"Bash\", \"hooks\": [{{\"type\": \"command\", \"command\": \"mine.sh\"}}, {{\"type\": \"command\", \"command\": \"{old}\", \"args\": [\"claude-hook\", \"x\"]}}]}}], \"Stop\": [], \"SessionStart\": [{{\"hooks\": [{{\"type\": \"command\", \"command\": \"{old}\", \"args\": [\"claude-hook\", \"y\"]}}]}}]}}}}",
            old = "D:/old/dotfiles-claude.exe"
        ))
        .unwrap();
        let after = with_hooks(&before, EXE, None).unwrap().to_value();
        let pre = after["hooks"]["PreToolUse"].as_array().unwrap();
        // 前の口だけの組は消え、ほかの hook がある組は残る
        assert_eq!(
            pre[0]["hooks"],
            serde_json::json!([{"type": "command", "command": "mine.sh"}])
        );
        assert!(
            pre.iter()
                .all(|g| g["hooks"][0]["command"] != "D:/old/dotfiles-claude.exe")
        );
        // もとから空の Stop は残し、外して空になった SessionStart は消す
        assert_eq!(after["hooks"]["Stop"], serde_json::json!([]));
        assert!(after["hooks"].get("SessionStart").is_none());
    }

    #[test]
    fn rejects_odd_shapes() {
        assert!(with_hooks(&OValue::parse("{\"hooks\": []}").unwrap(), EXE, None).is_err());
        assert!(
            with_hooks(
                &OValue::parse("{\"hooks\": {\"PostToolUse\": {}}}").unwrap(),
                EXE,
                None
            )
            .is_err()
        );
        assert!(
            with_hooks(
                &OValue::parse("{\"hooks\": {\"PreToolUse\": {}}}").unwrap(),
                EXE,
                Some(OP)
            )
            .is_err()
        );
    }

    #[test]
    fn step_writes_and_notes_missing_exe() {
        let t = TempDir::new("claude-hook");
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
        let o = ClaudeHook.run(&mut ctx, Mode::Check).remove(0);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("claude-files")), "{o:?}");
        let o = ClaudeHook
            .run(&mut ctx, Mode::Apply { force: false })
            .remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        let o = ClaudeHook.run(&mut ctx, Mode::Check).remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        // 中継を使わないホストには op-reason の hook を置かない
        let text = std::fs::read_to_string(t.path().join("home/.claude/settings.json")).unwrap();
        assert!(!text.contains("op-reason"), "{text}");
    }

    /// 中継を使うホスト: op-reason の hook を置き、op-reason.exe が無ければ締めの行に知らせる。入っていれば知らせない
    #[test]
    fn step_places_op_reason_hook_on_relay_hosts() {
        let t = TempDir::new("claude-hook-op");
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let host = crate::host::parse(
            "[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };
        let o = ClaudeHook
            .run(&mut ctx, Mode::Apply { force: false })
            .remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("op-reason.exe")), "{o:?}");
        let op = op_reason_hook::exe(&ctx);
        let text = std::fs::read_to_string(t.path().join("home/.claude/settings.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(op_hooks(&v).len(), 1, "{text}");
        assert_eq!(op_hooks(&v)[0].1["command"], op.to_string_lossy().as_ref());
        t.write("home/AppData/Local/Programs/op-reason/op-reason.exe", "x");
        let o = ClaudeHook.run(&mut ctx, Mode::Check).remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            !o.notes.iter().any(|n| n.contains("op-reason.exe")),
            "{o:?}"
        );
    }

    /// Linux の bootstrap-claude-hook.sh の `register <event> <matcher> <if> "${…}"` の行と、同じ hook の組が同じ
    #[test]
    fn registrations_follow_linux() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../nix/scripts/bootstrap-claude-hook.sh"),
        )
        .unwrap();
        let var_of = |name: &str| -> String {
            // hooks_dir の下の変数 (guard="${hooks_dir}/nix-managed-guard.sh" の形)
            text.lines()
                .find_map(|l| {
                    let (var, rest) = l.split_once("=\"${hooks_dir}/")?;
                    (rest.trim_end_matches('"') == format!("{name}.sh")).then(|| var.to_string())
                })
                .unwrap_or_else(|| panic!("{name}.sh の変数が無い"))
        };
        for name in hooks::NAMES {
            let var = var_of(name);
            let linux: Vec<(String, String, String)> = text
                .lines()
                .filter_map(|l| l.strip_prefix("register "))
                .filter(|l| l.contains(&format!("\"${{{var}}}\"")))
                .map(|l| {
                    let q: Vec<&str> = l.split('"').collect();
                    (q[0].trim().to_string(), q[1].to_string(), q[3].to_string())
                })
                .collect();
            let ours: Vec<(String, String, String)> = REGISTRATIONS
                .iter()
                .filter(|r| r.3 == name)
                .filter_map(|(e, m, c, _)| linux_form(m, c).map(|(m, c)| (e.to_string(), m, c)))
                .collect();
            assert!(!ours.is_empty(), "{name} を登録していない");
            assert_eq!(ours, linux, "{name}");
        }
    }

    /// コマンドを読む hook は PowerShell の tool も読む: matcher が Bash だけの組は、if で絞る hook (1 つの if は 1 つの tool しか名指せない) に
    /// 限り、PowerShell の組 (if は PowerShell(…)) を対に持つ。ほかは matcher を Bash|PowerShell にする
    #[test]
    fn powershell_is_registered_with_bash() {
        for (event, matcher, cond, name) in REGISTRATIONS {
            if *matcher != "Bash" {
                continue;
            }
            assert!(
                cond.starts_with("Bash("),
                "{name}: matcher Bash だけでは PowerShell の tool で走らない (Bash|PowerShell にする)"
            );
            let want = cond.replacen("Bash(", "PowerShell(", 1);
            assert!(
                REGISTRATIONS
                    .iter()
                    .any(|r| r.0 == *event && r.1 == "PowerShell" && r.2 == want && r.3 == *name),
                "{name}: {event} {cond} の PowerShell の組が無い"
            );
        }
    }
}
