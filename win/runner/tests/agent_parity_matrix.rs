//! 3 エージェント (Claude Code・Antigravity `agy`・Codex CLI) × 2 OS (Linux・Windows) の
//! パリティ宣言マトリクス (`nix/tests/agent-parity-matrix.toml`) のスキーマ整合と、
//! Windows 側の実物 (`win/runner/src/steps/{claude_hook,agy_hooks,codex_hooks}.rs`・`src/hooks/` 等) との双方向照合を行う。
//!
//! ## 確かめること
//!
//! - `nix/tests/agent-parity-matrix.toml` のスキーマ (schema_version=1・valid_statuses・id 重複なし・
//!   全 6 セル完備・supported 以外の reason 必須・hooks の有効セルの events 必須・非有効セルの events なし)
//! - Windows Claude Code (`claude_hook::REGISTRATIONS`・`hooks::NAMES`・`op-reason`・`ask-reason`) と
//!   マトリクス `win.claude` 列の双方向完全一致
//! - Windows Antigravity (`agy_hooks::{REGISTRATIONS, NUDGE_REGISTRATIONS, with_hooks}`・`hooks::agy::{NAMES, NUDGES}`) と
//!   マトリクス `win.agy` 列の双方向完全一致
//! - Windows Codex CLI (`codex_hooks::{REGISTRATIONS, PRE_NUDGE_REGISTRATIONS, POST_REGISTRATIONS, with_hooks}`・
//!   `hooks::codex::{NAMES, NUDGES}`) とマトリクス `win.codex` 列の双方向完全一致
//! - マトリクス `[[workarounds]]` の全項目について、Windows 側 3 列の宣言状態と実物コード・挙動の契約が一致すること

use dotfiles_win::hooks;
use dotfiles_win::ojson::OValue;
use dotfiles_win::steps::{
    self, agy_hooks, agy_settings, ask_reason_hook, claude_hook, claude_statusline, codex_hooks,
    op_reason_hook,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_repo_file(rel: &str) -> String {
    std::fs::read_to_string(repo_root().join(rel))
        .unwrap_or_else(|e| panic!("{rel} が読めない: {e}"))
        .replace("\r\n", "\n")
}

fn load_matrix() -> toml::Table {
    let text = read_repo_file("nix/tests/agent-parity-matrix.toml");
    text.parse::<toml::Table>()
        .expect("nix/tests/agent-parity-matrix.toml を TOML として読めない")
}

fn table_array<'a>(root: &'a toml::Table, key: &str) -> &'a [toml::Value] {
    root.get(key)
        .and_then(toml::Value::as_array)
        .unwrap_or_else(|| panic!("{key} が配列でない"))
}

fn cell<'a>(entry: &'a toml::Table, os: &str, agent: &str) -> &'a toml::Table {
    entry
        .get(os)
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get(agent))
        .and_then(toml::Value::as_table)
        .unwrap_or_else(|| panic!("セル {os}.{agent} が無い: {entry:?}"))
}

fn str_field<'a>(tbl: &'a toml::Table, key: &str) -> &'a str {
    tbl.get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or_else(|| panic!("{key} が文字列でない: {tbl:?}"))
}

fn events_of(c: &toml::Table) -> BTreeSet<String> {
    c.get("events")
        .and_then(toml::Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|v| {
                    v.as_str()
                        .unwrap_or_else(|| panic!("events の要素が文字列でない: {v:?}"))
                        .to_string()
                })
                .collect()
        })
        .unwrap_or_default()
}

/// マトリクスの `win.<agent>` 列で有効 (`supported` | `workaround`) な hook の
/// `(実物名 -> 発火イベント集合)` マップを返す (`impl_name` があればそれを実物名とする)。
fn expected_win_hooks(matrix: &toml::Table, agent: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut map = BTreeMap::new();
    for v in table_array(matrix, "hooks") {
        let entry = v.as_table().expect("hooks 要素がテーブルでない");
        let id = str_field(entry, "id");
        let c = cell(entry, "win", agent);
        let status = str_field(c, "status");
        if matches!(status, "supported" | "workaround") {
            let impl_name = c
                .get("impl_name")
                .and_then(toml::Value::as_str)
                .unwrap_or(id)
                .to_string();
            let evs = events_of(c);
            assert!(
                !evs.is_empty(),
                "hooks.{id}.win.{agent}: 有効 hook なのに events が空"
            );
            let prev = map.insert(impl_name.clone(), evs);
            assert!(
                prev.is_none(),
                "hooks.{id}.win.{agent}: 実物名 {impl_name} が重複"
            );
        }
    }
    map
}

fn add_event(map: &mut BTreeMap<String, BTreeSet<String>>, name: &str, event: &str) {
    map.entry(name.to_string())
        .or_default()
        .insert(event.to_string());
}

fn workaround_win_statuses(matrix: &toml::Table, id: &str) -> (String, String, String) {
    let entry = table_array(matrix, "workarounds")
        .iter()
        .filter_map(toml::Value::as_table)
        .find(|t| t.get("id").and_then(toml::Value::as_str) == Some(id))
        .unwrap_or_else(|| panic!("workarounds.{id} がマトリクスに無い"));
    (
        str_field(cell(entry, "win", "claude"), "status").to_string(),
        str_field(cell(entry, "win", "agy"), "status").to_string(),
        str_field(cell(entry, "win", "codex"), "status").to_string(),
    )
}

#[test]
fn matrix_schema_is_valid() {
    let matrix = load_matrix();
    assert_eq!(
        matrix
            .get("schema_version")
            .and_then(toml::Value::as_integer),
        Some(1),
        "schema_version は 1 であること"
    );
    let valid: BTreeSet<&str> = matrix
        .get("valid_statuses")
        .and_then(toml::Value::as_array)
        .expect("valid_statuses が配列でない")
        .iter()
        .map(|v| v.as_str().expect("valid_statuses 要素が文字列でない"))
        .collect();
    assert_eq!(
        valid,
        BTreeSet::from([
            "supported",
            "workaround",
            "intentional_gap",
            "not_applicable"
        ])
    );

    for kind in ["hooks", "workarounds"] {
        let items = table_array(&matrix, kind);
        assert!(!items.is_empty(), "{kind} が空");
        let mut seen_ids = BTreeSet::new();
        for item in items {
            let entry = item.as_table().expect("エントリがテーブルでない");
            let id = str_field(entry, "id");
            assert!(!id.is_empty(), "{kind}: id が空");
            assert!(seen_ids.insert(id), "{kind}: id が重複: {id}");
            assert!(
                !str_field(entry, "summary").is_empty(),
                "{kind}.{id}: summary が空"
            );
            for (os, agent) in [
                ("linux", "claude"),
                ("linux", "agy"),
                ("linux", "codex"),
                ("win", "claude"),
                ("win", "agy"),
                ("win", "codex"),
            ] {
                let c = cell(entry, os, agent);
                let status = str_field(c, "status");
                assert!(
                    valid.contains(status),
                    "{kind}.{id}.{os}.{agent}: 不正な status={status}"
                );
                if matches!(status, "workaround" | "intentional_gap" | "not_applicable") {
                    let reason = c.get("reason").and_then(toml::Value::as_str).unwrap_or("");
                    assert!(
                        !reason.is_empty(),
                        "{kind}.{id}.{os}.{agent}: status={status} には reason が必須"
                    );
                }
                if kind == "hooks" {
                    let evs = events_of(c);
                    if matches!(status, "supported" | "workaround") {
                        assert!(
                            !evs.is_empty(),
                            "hooks.{id}.{os}.{agent}: 有効 hook には events が必須"
                        );
                    } else {
                        assert!(
                            evs.is_empty(),
                            "hooks.{id}.{os}.{agent}: status={status} なのに events がある: {evs:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn win_claude_hooks_match_matrix() {
    let matrix = load_matrix();
    let expected = expected_win_hooks(&matrix, "claude");

    let mut actual = BTreeMap::new();
    let mut reg_names = BTreeSet::new();
    for &(event, _matcher, _cond, name) in claude_hook::REGISTRATIONS {
        reg_names.insert(name);
        add_event(&mut actual, name, event);
    }
    let impl_names: BTreeSet<&str> = hooks::NAMES.into_iter().collect();
    assert_eq!(
        reg_names, impl_names,
        "claude_hook::REGISTRATIONS と hooks::NAMES の集合が一致しない"
    );

    // 条件付き外部 hook: op-reason-ssh-hook (PreToolUse) と ask-reason-hook (ASK_REASON_EVENTS)
    assert_eq!(claude_hook::OP_REASON_MATCHER, "Bash|PowerShell");
    assert_eq!(op_reason_hook::TIMEOUT_SECS, 10);
    add_event(&mut actual, "op-reason-ssh-hook", "PreToolUse");

    assert_eq!(claude_hook::ASK_REASON_MATCHER, "Bash|PowerShell");
    assert_eq!(ask_reason_hook::PRE_TIMEOUT_SECS, 90);
    assert_eq!(ask_reason_hook::POST_TIMEOUT_SECS, 30);
    for &ev in claude_hook::ASK_REASON_EVENTS {
        add_event(&mut actual, "ask-reason-hook", ev);
    }

    assert_eq!(claude_hook::CHILD_WATCH_TIMEOUT_SECS, 10);
    assert_eq!(
        claude_hook::CHILD_WATCH_ARGS,
        &["child-watch", "stop", "--agent", "claude"]
    );
    add_event(&mut actual, "child-watch", claude_hook::CHILD_WATCH_EVENT);

    assert_eq!(
        actual, expected,
        "win.claude の実物 hook・イベント集合が nix/tests/agent-parity-matrix.toml と一致しない"
    );
}

#[test]
fn win_agy_hooks_match_matrix() {
    let matrix = load_matrix();
    let expected = expected_win_hooks(&matrix, "agy");

    let mut actual = BTreeMap::new();
    let mut guard_names = BTreeSet::new();
    for &(_key, _matcher, name) in agy_hooks::REGISTRATIONS {
        guard_names.insert(name);
        add_event(&mut actual, name, "PreToolUse");
    }
    let impl_guards: BTreeSet<&str> = hooks::agy::NAMES.into_iter().collect();
    assert_eq!(
        guard_names, impl_guards,
        "agy_hooks::REGISTRATIONS と hooks::agy::NAMES が一致しない"
    );

    let mut nudge_names = BTreeSet::new();
    for &(_key, _matcher, name) in agy_hooks::NUDGE_REGISTRATIONS {
        nudge_names.insert(name);
        add_event(&mut actual, name, "PostToolUse");
    }
    let impl_nudges: BTreeSet<&str> = hooks::agy::NUDGES.into_iter().collect();
    assert_eq!(
        nudge_names, impl_nudges,
        "agy_hooks::NUDGE_REGISTRATIONS と hooks::agy::NUDGES が一致しない"
    );

    // with_hooks の実出力から compact-guard / op-reason-ssh-hook / ask-reason-hook の登録イベントを抽出
    let empty = OValue::parse("{}").unwrap();
    let exe = Path::new(r"C:\Users\u\.gemini\config\hooks\dotfiles-agy.exe");
    let hub = Path::new(r"C:\Users\u\AppData\Local\dotfiles\bin\pjp-hub.exe");
    let op = Path::new(r"C:\Users\u\AppData\Local\Programs\op-reason\op-reason.exe");
    let ask = Path::new(r"C:\Users\u\AppData\Local\Programs\ask-reason\ask-reason.exe");
    let v = agy_hooks::with_hooks(&empty, exe, hub, Some(op), Some(ask), true)
        .unwrap()
        .to_value();

    for (key, logical_id) in [
        (agy_hooks::COMPACT_GUARD_KEY, "compact-guard"),
        (agy_hooks::CHILD_WATCH_KEY, "child-watch"),
        (agy_hooks::OP_REASON_KEY, "op-reason-ssh-hook"),
        (agy_hooks::ASK_REASON_KEY, "ask-reason-hook"),
    ] {
        let obj = v[key]
            .as_object()
            .unwrap_or_else(|| panic!("agy_hooks::with_hooks の出力に {key} が無い"));
        for ev in obj.keys() {
            add_event(&mut actual, logical_id, ev);
        }
    }

    assert_eq!(
        actual, expected,
        "win.agy の実物 hook・イベント集合が nix/tests/agent-parity-matrix.toml と一致しない"
    );
}

#[test]
fn win_codex_hooks_match_matrix() {
    let matrix = load_matrix();
    let expected = expected_win_hooks(&matrix, "codex");

    let mut actual = BTreeMap::new();
    let mut guard_names = BTreeSet::new();
    for &(_matcher, name) in codex_hooks::REGISTRATIONS {
        guard_names.insert(name);
        add_event(&mut actual, name, "PreToolUse");
    }
    let impl_guards: BTreeSet<&str> = hooks::codex::NAMES.into_iter().collect();
    assert_eq!(
        guard_names, impl_guards,
        "codex_hooks::REGISTRATIONS と hooks::codex::NAMES が一致しない"
    );

    let mut nudge_names = BTreeSet::new();
    for &(_matcher, name) in codex_hooks::PRE_NUDGE_REGISTRATIONS {
        nudge_names.insert(name);
        add_event(&mut actual, name, "PreToolUse");
    }
    for &(_matcher, name) in codex_hooks::POST_REGISTRATIONS {
        nudge_names.insert(name);
        add_event(&mut actual, name, "PostToolUse");
    }
    let impl_nudges: BTreeSet<&str> = hooks::codex::NUDGES.into_iter().collect();
    assert_eq!(
        nudge_names, impl_nudges,
        "codex_hooks の nudge 登録と hooks::codex::NUDGES が一致しない"
    );

    // with_hooks の実出力から op-reason-ssh-hook / ask-reason-hook / child-watch の登録イベントを抽出
    let empty = OValue::parse("{}").unwrap();
    let exe = Path::new(r"C:\Users\u\.codex\hooks\dotfiles-codex.exe");
    let hub = Path::new(r"C:\Users\u\AppData\Local\dotfiles\bin\pjp-hub.exe");
    let op = Path::new(r"C:\Users\u\AppData\Local\Programs\op-reason\op-reason.exe");
    let ask = Path::new(r"C:\Users\u\AppData\Local\Programs\ask-reason\ask-reason.exe");
    let v = codex_hooks::with_hooks(&empty, exe, hub, Some(op), Some(ask), true)
        .unwrap()
        .to_value();

    for (ev, groups) in v["hooks"].as_object().unwrap() {
        for g in groups.as_array().unwrap() {
            for h in g["hooks"].as_array().unwrap() {
                let cmd = h["command"].as_str().unwrap_or("");
                if cmd.contains("'--hook' 'codex'") {
                    add_event(&mut actual, "op-reason-ssh-hook", ev);
                }
                if cmd.contains("'hook' 'codex'") {
                    add_event(&mut actual, "ask-reason-hook", ev);
                }
                if cmd.contains("'child-watch' 'stop' '--agent' 'codex'") {
                    add_event(&mut actual, "child-watch", ev);
                }
            }
        }
    }

    assert_eq!(
        actual, expected,
        "win.codex の実物 hook・イベント集合が nix/tests/agent-parity-matrix.toml と一致しない"
    );
}

#[test]
fn win_workarounds_match_matrix() {
    let matrix = load_matrix();

    // マトリクスの workarounds ID がすべてこのテストの検証対象に含まれていること
    let actual_ids: BTreeSet<&str> = table_array(&matrix, "workarounds")
        .iter()
        .map(|v| str_field(v.as_table().unwrap(), "id"))
        .collect();
    let expected_ids = BTreeSet::from([
        "agy-nudge-preinvocation-inject",
        "agy-skill-list-budget",
        "codex-apply-patch-translation",
        "codex-claude-md-fallback",
        "disable-model-invocation-workaround",
        "hook-batch-entry",
        "skill-read-emulation",
        "skill-visibility-control",
        "statusline",
        "win-agy-unquoted-cmd-path",
        "windows-powershell-shell-hooks",
    ]);
    assert_eq!(
        actual_ids, expected_ids,
        "workarounds ID 集合がテスト対象と一致しない (追加・削除時はここも更新)"
    );

    let step_ids: BTreeSet<&str> = steps::all().into_iter().map(|s| s.info().id).collect();

    // 1. statusline: Claude & agy は supported、Codex は intentional_gap
    assert!(step_ids.contains("claude-statusline"));
    assert!(claude_statusline::COMMAND.contains("claude-statusline"));
    assert!(step_ids.contains("agy-settings"));
    assert!(
        agy_settings::statusline_command(Path::new(r"C:\h\dotfiles-agy.exe"), None)
            .unwrap()
            .contains("agy-statusline")
    );
    assert!(
        !step_ids
            .iter()
            .any(|id| id.contains("codex") && id.contains("statusline")),
        "Codex の statusline 手順が追加されたら matrix の intentional_gap を更新すること"
    );
    assert_eq!(
        workaround_win_statuses(&matrix, "statusline"),
        (
            "supported".to_string(),
            "supported".to_string(),
            "intentional_gap".to_string()
        )
    );

    // 2. hook-batch-entry: 3 エージェントとも supported
    assert!(claude_hook::ENTRY_TIMEOUT_SECS > hooks::entry::CHECK_LIMIT.as_secs());
    let empty = OValue::parse("{}").unwrap();
    let agy_v = agy_hooks::with_hooks(
        &empty,
        Path::new(r"C:\h\dotfiles-agy.exe"),
        Path::new(r"C:\b\pjp-hub.exe"),
        None,
        None,
        true,
    )
    .unwrap()
    .to_value();
    assert!(agy_v.get(agy_hooks::HOOKS_KEY).is_some());
    let codex_v = codex_hooks::with_hooks(
        &empty,
        Path::new(r"C:\h\dotfiles-codex.exe"),
        Path::new(r"C:\b\pjp-hub.exe"),
        None,
        None,
        true,
    )
    .unwrap()
    .to_value();
    assert!(
        codex_v["hooks"]["PreToolUse"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["hooks"][0]["timeout"] == json!(claude_hook::ENTRY_TIMEOUT_SECS))
    );
    assert_eq!(
        workaround_win_statuses(&matrix, "hook-batch-entry"),
        (
            "supported".to_string(),
            "supported".to_string(),
            "supported".to_string()
        )
    );

    // 3. agy-nudge-preinvocation-inject: win.agy が workaround
    assert_eq!(hooks::agy::INJECT, "nudge-inject");
    assert_eq!(hooks::agy::PENDING_NAME, "dotfiles-nudge.jsonl");
    assert!(
        agy_v[agy_hooks::HOOKS_KEY]["PreInvocation"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("agy-hook nudge-inject")
    );
    assert_eq!(
        workaround_win_statuses(&matrix, "agy-nudge-preinvocation-inject"),
        (
            "not_applicable".to_string(),
            "workaround".to_string(),
            "not_applicable".to_string()
        )
    );

    // 4. codex-apply-patch-translation: win.codex が workaround
    assert!(
        codex_hooks::REGISTRATIONS
            .iter()
            .any(|(m, n)| *n == "docs-guard" && m.split('|').any(|a| a == "apply_patch"))
    );
    assert!(
        codex_hooks::POST_REGISTRATIONS
            .iter()
            .any(|(m, n)| *n == "video-offer-nudge" && m.split('|').any(|a| a == "apply_patch"))
    );
    assert_eq!(
        workaround_win_statuses(&matrix, "codex-apply-patch-translation"),
        (
            "not_applicable".to_string(),
            "not_applicable".to_string(),
            "workaround".to_string()
        )
    );

    // 5. skill-read-emulation: win.agy & win.codex が workaround
    assert!(
        agy_hooks::NUDGE_REGISTRATIONS
            .iter()
            .any(|(_, m, n)| *n == "run-through-nudge"
                && m.contains("read_file")
                && m.contains("view_file"))
    );
    let skill_ev = hooks::codex::skill_inputs(
        &json!({
            "hook_event_name": "PostToolUse",
            "cwd": "C:\\repo",
            "session_id": "s1",
            "tool_name": "PowerShell",
            "tool_input": { "command": "Get-Content C:\\Users\\u\\.codex\\skills\\brainstorming\\SKILL.md" },
            "tool_response": { "exit_code": 0 }
        }),
        r"C:\Users\u\.codex",
    );
    assert_eq!(skill_ev.len(), 1);
    assert_eq!(skill_ev[0]["tool_name"], "Skill");
    assert_eq!(skill_ev[0]["tool_input"]["skill"], "brainstorming");
    assert_eq!(
        workaround_win_statuses(&matrix, "skill-read-emulation"),
        (
            "not_applicable".to_string(),
            "workaround".to_string(),
            "workaround".to_string()
        )
    );

    // 6. windows-powershell-shell-hooks: win 3 セルすべて workaround
    assert!(
        claude_hook::REGISTRATIONS
            .iter()
            .any(|(_, m, _, _)| *m == "Bash|PowerShell")
    );
    assert!(
        claude_hook::REGISTRATIONS
            .iter()
            .any(|(_, m, c, _)| *m == "PowerShell" && c.starts_with("PowerShell("))
    );
    if cfg!(windows) {
        assert_eq!(hooks::AGENT_SHELL_TOOL, "PowerShell");
    } else {
        assert_eq!(hooks::AGENT_SHELL_TOOL, "Bash");
    }
    assert!(
        codex_hooks::REGISTRATIONS
            .iter()
            .any(|(m, _)| m.split('|').any(|a| a == "PowerShell"))
    );
    let codex_cmd =
        codex_hooks::hook_command(Path::new(r"C:\h\dotfiles-codex.exe"), "xref-guard").unwrap();
    assert!(codex_cmd.ends_with(codex_hooks::EXIT_SUFFIX));
    assert_eq!(
        workaround_win_statuses(&matrix, "windows-powershell-shell-hooks"),
        (
            "workaround".to_string(),
            "workaround".to_string(),
            "workaround".to_string()
        )
    );

    // 7. disable-model-invocation-workaround: win.codex は intentional_gap (skill_deploy.rs が openai.yaml 未生成)
    let skill_deploy_rs = read_repo_file("win/runner/src/steps/skill_deploy.rs");
    assert!(
        !skill_deploy_rs.contains("openai.yaml"),
        "skill_deploy.rs が agents/openai.yaml を生成するようになったら matrix の intentional_gap を更新すること"
    );
    assert_eq!(
        workaround_win_statuses(&matrix, "disable-model-invocation-workaround"),
        (
            "supported".to_string(),
            "supported".to_string(),
            "intentional_gap".to_string()
        )
    );

    // 8. skill-visibility-control: Claude は supported (skillOverrides)、agy/Codex は workaround (disabled_skills)
    assert!(step_ids.contains("claude-skill-overrides"));
    assert!(
        read_repo_file("win/runner/src/steps/agy_files.rs").contains("pub fn disabled_skills(")
    );
    assert!(read_repo_file("win/runner/src/steps/codex_files.rs").contains("disabled_skills"));
    assert_eq!(
        workaround_win_statuses(&matrix, "skill-visibility-control"),
        (
            "supported".to_string(),
            "workaround".to_string(),
            "workaround".to_string()
        )
    );

    // 9. codex-claude-md-fallback: win.codex が workaround
    assert!(step_ids.contains("codex-config"));
    assert!(
        read_repo_file("win/runner/src/steps/codex_config.rs")
            .contains("project_doc_fallback_filenames")
    );
    assert_eq!(
        workaround_win_statuses(&matrix, "codex-claude-md-fallback"),
        (
            "not_applicable".to_string(),
            "not_applicable".to_string(),
            "workaround".to_string()
        )
    );

    // 10. agy-skill-list-budget: win.agy が workaround
    assert!(step_ids.contains("agy-skill-list"));
    assert!(skill_deploy_rs.contains("agy::topic("));
    assert_eq!(
        workaround_win_statuses(&matrix, "agy-skill-list-budget"),
        (
            "not_applicable".to_string(),
            "workaround".to_string(),
            "not_applicable".to_string()
        )
    );

    // 11. win-agy-unquoted-cmd-path: win.agy が workaround
    let agy_cmd =
        agy_hooks::hook_command(Path::new(r"C:\h\dotfiles-agy.exe"), "docs-guard").unwrap();
    assert!(!agy_cmd.contains('"'));
    assert!(
        agy_hooks::hook_command(
            Path::new(r"C:\Users\John Doe\dotfiles-agy.exe"),
            "docs-guard"
        )
        .is_err()
    );
    assert_eq!(
        workaround_win_statuses(&matrix, "win-agy-unquoted-cmd-path"),
        (
            "not_applicable".to_string(),
            "workaround".to_string(),
            "not_applicable".to_string()
        )
    );
}
