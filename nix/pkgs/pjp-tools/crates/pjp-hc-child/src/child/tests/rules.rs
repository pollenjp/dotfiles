//! ハブ PC 上のローカルルール (`hub.toml` `[child]`・`child-rules.md`・`pjp child rules`・鮮度ガード・`--model`・`--no-effort-cap`) のテスト。

use std::cell::Cell;
use std::rc::Rc;

use pjp_core::exit::{CONFIG, FAILURE, OK};
use serde_json::json;

use super::{
    Sc, World, has_call, ledger_rows, new_args, respond, run, run_call, value_after, world,
};
use crate::testutil::{Fake, TempDir, exec_ok};

pub(super) fn write_cfg(w: &World, name: &str, body: &str) {
    let dir = w.fake.base().join("config").join("pjp");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), body).unwrap();
}

fn world_env(sc: Sc, env: &[(&str, &str)]) -> World {
    let gets = Rc::new(Cell::new(0));
    let g = Rc::clone(&gets);
    let mut fake = Fake::new(move |argv| respond(&sc, &g, argv)).env("HC_TERMINAL_ID", "t8");
    for (k, v) in env {
        fake = fake.env(k, v);
    }
    let t = TempDir::new("brief");
    let brief = t.write("brief.md", "依頼の本文\n");
    World { fake, brief, _t: t }
}

fn world_with_work_account(sc: Sc, env: &[(&str, &str)]) -> World {
    let gets = Rc::new(Cell::new(0));
    let g = Rc::clone(&gets);
    let mut fake = Fake::new(move |argv| {
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        if a.starts_with(&["hc", "exec"]) && a.iter().any(|x| x.contains("printf 'launcher=")) {
            return exec_ok("launcher=/home/u/.nix-profile/bin/claude-work\nlogin=1\n");
        }
        respond(&sc, &g, argv)
    })
    .env("HC_TERMINAL_ID", "t8");
    for (k, v) in env {
        fake = fake.env(k, v);
    }
    let t = TempDir::new("brief");
    let brief = t.write("brief.md", "依頼の本文\n");
    World { fake, brief, _t: t }
}

pub(super) fn assert_nothing_made(w: &World) {
    for mutating in ["fetch origin", "worktree add", "herdr-app do", "hc run"] {
        assert!(!has_call(w, mutating), "{mutating}: {:#?}", w.fake.lines());
    }
}

// ---- hub.toml バリデーション

/// この文は `pjp mq` の控えと知らせにも写るので、アカウントの欄に貼り間違えたものが残らないようにする。
#[test]
fn a_wrong_default_account_is_not_repeated() {
    for wrong in ["sk-ant-oat01-dummy", "My-Token-123"] {
        let hub = format!("[child]\ndefault_account = \"{wrong}\"\n");
        let table: toml::Table = toml::from_str(&hub).unwrap();
        let e = crate::child::rules::parse_child_rules(
            Some(&table),
            std::path::Path::new("/c/hub.toml"),
        )
        .unwrap_err();
        assert!(
            e.message().contains("/c/hub.toml") && e.message().contains("default_account"),
            "{e}"
        );
        assert!(!e.message().contains(wrong), "{e}");
    }
}

#[test]
fn hub_toml_rejects_unknown_keys_and_bad_values() {
    let cases = [
        ("unknown_top = 1\n", "知らない鍵"),
        ("child = \"x\"\n", "表 ([child])"),
        ("[child]\nunknown_key = \"x\"\n", "知らない鍵"),
        ("[child]\ndefault_cli = \"cursor\"\n", "default_cli"),
        ("[child]\ndefault_effort = \"ultra\"\n", "default_effort"),
        ("[child]\nmax_effort = 3\n", "max_effort"),
        (
            "[child]\ndefault_account = \"account\"\n",
            "default_account",
        ),
        (
            "[child]\ndefault_account = \"claude-work\"\n",
            "claude- を除いた名前",
        ),
        ("[child.claude]\nunknown = \"x\"\n", "知らない鍵"),
        ("[child.agy]\nmodel = \"   \"\n", "空にできません"),
        ("[child.agy]\nmodel = \"-bad\"\n", "- で始まる"),
        ("[child.agy]\nmodel = \"gemini 4\"\n", "空白"),
        ("[child.codex]\nmodel = \"o3\\nmini\"\n", "制御文字"),
        ("[child.claude]\nmax_effort = \"bad\"\n", "max_effort"),
        ("handoff = \"x\"\n", "表 ([handoff])"),
        ("[handoff]\nunknown_key = \"x\"\n", "知らない鍵"),
        ("[handoff]\nmode = \"bad\"\n", "mode"),
        ("[handoff.agy]\neffort = \"max\"\n", "使えません"),
        ("[handoff.codex]\npermission = \"plan\"\n", "使えません"),
        ("[levels.L5]\n", "知らないレベル"),
        (
            "[levels.L3]\nclaude = { model = \"claude-opus-5-6\" }\n",
            "[levels.L3].claude に effort がありません",
        ),
    ];
    for (toml_src, want) in cases {
        let w = world(Sc::default());
        write_cfg(&w, "hub.toml", toml_src);
        let r = run(&w, &new_args(&w, &[]));
        assert_eq!(r.code, CONFIG, "{toml_src}: {}\n{}", r.out, r.err);
        assert!(
            r.err.contains(want),
            "{toml_src}: want {want}, got {}",
            r.err
        );
        assert_nothing_made(&w);
    }
}

#[test]
fn cli_model_flag_validation() {
    for bad in ["", "   ", "-bad", "foo bar", "foo\nbar"] {
        let w = world(Sc::default());
        let r = run(&w, &new_args(&w, &["--model", bad]));
        assert_eq!(r.code, CONFIG, "{bad:?}: {}", r.err);
        assert_nothing_made(&w);
    }
}

// ---- 優先順位 (CLI・model・effort・max_effort・account)

#[test]
fn cli_priority_flag_over_hub_over_parent() {
    // 親端末が Antigravity のとき:
    let agy_parent = Sc {
        hub_agent: json!({
            "reported": true,
            "status": {"app": "antigravity", "state": "working"},
            "foreground": {"argv": ["agy"], "cwd": "/h", "name": "agy", "pid": 100},
        }),
        ..Sc::default()
    };

    // 1. [child].default_cli = "codex" は親端末 (agy) より優先
    let w = world(agy_parent.clone());
    write_cfg(&w, "hub.toml", "[child]\ndefault_cli = \"codex\"\n");
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        r.out
            .contains("CLI: codex (hub.toml の [child].default_cli から)"),
        "{}",
        r.out
    );
    assert!(run_call(&w).iter().any(|a| a.contains("codex")));

    // 2. --cli claude は [child].default_cli = "codex" より優先
    let w = world(agy_parent.clone());
    write_cfg(&w, "hub.toml", "[child]\ndefault_cli = \"codex\"\n");
    let r = run(&w, &new_args(&w, &["--cli", "claude"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(r.out.contains("CLI: claude (--cli から)"), "{}", r.out);

    // 3. [child].default_cli = "inherit" は親端末 (agy) を引き継ぐ
    let w = world(agy_parent);
    write_cfg(&w, "hub.toml", "[child]\ndefault_cli = \"inherit\"\n");
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        r.out
            .contains("CLI: agy (親の端末が Antigravity のため既定)"),
        "{}",
        r.out
    );
}

#[test]
fn model_priority_and_argv_injection_per_cli() {
    // claude: hub.toml の [child.claude].model が claude-args.toml の --model を差し替える (重複しない)
    let w = world(Sc::default());
    write_cfg(
        &w,
        "hub.toml",
        "[child.claude]\nmodel = \"claude-sonnet-4-6\"\n",
    );
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let call = run_call(&w);
    assert_eq!(
        call.iter().filter(|a| a.as_str() == "--model").count(),
        1,
        "{call:?}"
    );
    assert_eq!(value_after(&call, "--model"), Some("claude-sonnet-4-6"));
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "claude-sonnet-4-6");
    assert!(
        r.out
            .contains("model: claude-sonnet-4-6 (hub.toml の [child.claude].model から)"),
        "{}",
        r.out
    );

    // claude: --model は [child.claude].model より優先
    let w = world(Sc::default());
    write_cfg(
        &w,
        "hub.toml",
        "[child.claude]\nmodel = \"claude-sonnet-4-6\"\n",
    );
    let r = run(&w, &new_args(&w, &["--model", "claude-haiku-4-5"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(
        value_after(&run_call(&w), "--model"),
        Some("claude-haiku-4-5")
    );
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "claude-haiku-4-5");

    // agy: [child.agy].model が --model として追加される
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", "[child.agy]\nmodel = \"gemini-3-pro\"\n");
    let r = run(&w, &new_args(&w, &["--cli", "agy"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--model"), Some("gemini-3-pro"));
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "gemini-3-pro");

    // codex: --model が --model として追加される
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", "[child.codex]\nmodel = \"gpt-5-codex\"\n");
    let r = run(&w, &new_args(&w, &["--cli", "codex", "--model", "o4-mini"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--model"), Some("o4-mini"));
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "o4-mini");
}

#[test]
fn effort_priority_max_cap_and_no_effort_cap() {
    // 1. [child].default_effort < [child.claude].default_effort
    let w = world(Sc::default());
    write_cfg(
        &w,
        "hub.toml",
        "[child]\ndefault_effort = \"low\"\n[child.claude]\ndefault_effort = \"medium\"\n",
    );
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--effort"), Some("medium"));

    // 2. max_effort は明示 --effort にも効き、note: を出す ([child.<cli>].max_effort > [child].max_effort)
    let w = world(Sc::default());
    write_cfg(
        &w,
        "hub.toml",
        "[child]\nmax_effort = \"high\"\n[child.claude]\nmax_effort = \"medium\"\n",
    );
    let r = run(&w, &new_args(&w, &["--effort", "max"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--effort"), Some("medium"));
    assert!(
        r.err.contains("note: effort max は hub.toml の [child.claude].max_effort (medium) を超えるため medium に丸めて起動します"),
        "{}",
        r.err
    );
    assert_eq!(ledger_rows(&w, "ABC-681")[0].effort, "medium");

    // 3. --no-effort-cap は max_effort キャップを外す
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", "[child]\nmax_effort = \"medium\"\n");
    let r = run(&w, &new_args(&w, &["--effort", "max", "--no-effort-cap"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--effort"), Some("max"));
    assert!(!r.err.contains("丸めて起動"), "{}", r.err);

    // 4. agy: max_effort (medium) が CLI 固有制約 (max->xhigh) より先に効く
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", "[child.agy]\nmax_effort = \"medium\"\n");
    let r = run(&w, &new_args(&w, &["--cli", "agy", "--effort", "max"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--effort"), Some("medium"));
    assert!(!r.err.contains("xhigh で起動"), "{}", r.err);

    // 4b. agy: max_effort が max なら agy 固有制約 (max->xhigh) が効く
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", "[child.agy]\nmax_effort = \"max\"\n");
    let r = run(&w, &new_args(&w, &["--cli", "agy", "--effort", "max"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--effort"), Some("xhigh"));
    assert!(r.err.contains("xhigh で起動"), "{}", r.err);

    // 5. codex: max_effort が xhigh 以上なら codex 固有制約 (max->xhigh) が効く
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", "[child.codex]\nmax_effort = \"max\"\n");
    let r = run(&w, &new_args(&w, &["--cli", "codex", "--effort", "max"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        run_call(&w)
            .iter()
            .any(|a| a == "model_reasoning_effort=\"xhigh\""),
        "{:?}",
        run_call(&w)
    );
    assert!(r.err.contains("xhigh で起動"), "{}", r.err);
}

#[test]
fn account_priority_and_ignored_for_non_claude() {
    // 1. claude: [child].default_account = "work" は CLAUDE_CONFIG_DIR 空でも claude-work を選ぶ
    let w = world_with_work_account(Sc::default(), &[("HOME", "/home/u")]);
    write_cfg(&w, "hub.toml", "[child]\ndefault_account = \"work\"\n");
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        run_call(&w)
            .iter()
            .any(|a| a == "/home/u/.nix-profile/bin/claude-work"),
        "{:?}",
        run_call(&w)
    );
    assert!(
        r.out.contains("hub.toml の [child].default_account から"),
        "{}",
        r.out
    );

    // 2. claude: --account default は [child].default_account = "work" より優先
    let w = world_with_work_account(Sc::default(), &[("HOME", "/home/u")]);
    write_cfg(&w, "hub.toml", "[child]\ndefault_account = \"work\"\n");
    let r = run(&w, &new_args(&w, &["--account", "default"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        run_call(&w)
            .iter()
            .any(|a| a == "/home/u/.local/bin/claude"),
        "{:?}",
        run_call(&w)
    );

    // 3. claude: [child].default_account = "default" は CLAUDE_CONFIG_DIR = ~/.claude-work より優先
    let w = world_env(
        Sc::default(),
        &[
            ("HOME", "/home/u"),
            ("CLAUDE_CONFIG_DIR", "/home/u/.claude-work"),
        ],
    );
    write_cfg(&w, "hub.toml", "[child]\ndefault_account = \"default\"\n");
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        run_call(&w)
            .iter()
            .any(|a| a == "/home/u/.local/bin/claude"),
        "{:?}",
        run_call(&w)
    );

    // 4. agy / codex: hub.toml の default_account はエラーにせず無視
    for cli in ["agy", "codex"] {
        let w = world(Sc::default());
        write_cfg(&w, "hub.toml", "[child]\ndefault_account = \"work\"\n");
        let r = run(&w, &new_args(&w, &["--cli", cli]));
        assert_eq!(r.code, OK, "{cli}: {}\n{}", r.out, r.err);
        // ただし CLI 引数 --account は従来どおりエラー
        let r_bad = run(&w, &new_args(&w, &["--cli", cli, "--account", "work"]));
        assert_eq!(r_bad.code, CONFIG, "{cli}: {}", r_bad.err);
    }
}

// ---- restart (model 引き継ぎ・上書き、max_effort キャップ、--no-effort-cap)

#[test]
fn restart_inherits_overrides_model_and_caps_effort() {
    let w = world(Sc {
        child: vec![super::child_term("idle", true)],
        ..Sc::default()
    });
    let r = run(
        &w,
        &new_args(&w, &["--model", "claude-sonnet-4-6", "--effort", "high"]),
    );
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);

    // hub.toml に max_effort = "medium" を入れて restart (引数省略) -> model 引き継ぎ、effort は medium にキャップ
    write_cfg(&w, "hub.toml", "[child]\nmax_effort = \"medium\"\n");
    let r = run(&w, &["restart", "A"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let last_run = w
        .fake
        .calls()
        .into_iter()
        .rfind(|c| c.starts_with(&["hc".to_owned(), "run".to_owned()]))
        .unwrap();
    assert_eq!(value_after(&last_run, "--model"), Some("claude-sonnet-4-6"));
    assert_eq!(value_after(&last_run, "--effort"), Some("medium"));
    assert!(r.err.contains("丸めて起動"), "{}", r.err);
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "claude-sonnet-4-6");
    assert_eq!(ledger_rows(&w, "ABC-681")[0].effort, "medium");

    // --model で上書き + --effort max --no-effort-cap でキャップ解除
    let r = run(
        &w,
        &[
            "restart",
            "A",
            "--model",
            "claude-opus-5-6",
            "--effort",
            "max",
            "--no-effort-cap",
        ],
    );
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let last_run = w
        .fake
        .calls()
        .into_iter()
        .rfind(|c| c.starts_with(&["hc".to_owned(), "run".to_owned()]))
        .unwrap();
    assert_eq!(value_after(&last_run, "--model"), Some("claude-opus-5-6"));
    assert_eq!(value_after(&last_run, "--effort"), Some("max"));
    assert!(!r.err.contains("丸めて起動"), "{}", r.err);
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "claude-opus-5-6");
}

#[test]
fn restart_cli_switch_drops_previous_model_and_uses_new_cli_rule() {
    let w = world(Sc {
        child: vec![super::child_term("idle", true)],
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--model", "claude-sonnet-4-6"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);

    // 1. 同じ CLI のまま restart -> 控えの model を引き継ぐ
    let r = run(&w, &["restart", "A"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let last_run = w
        .fake
        .calls()
        .into_iter()
        .rfind(|c| c.starts_with(&["hc".to_owned(), "run".to_owned()]))
        .unwrap();
    assert_eq!(value_after(&last_run, "--model"), Some("claude-sonnet-4-6"));
    assert!(!r.err.contains("引き継"), "{}", r.err);
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "claude");
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "claude-sonnet-4-6");

    // 2. --cli codex で別 CLI へ切り替え (hub.toml に [child.codex].model あり) -> 前の claude model を引き継がず新 CLI の設定を使う
    write_cfg(
        &w,
        "hub.toml",
        "[child.claude]\nmodel = \"claude-opus-5-6\"\n[child.codex]\nmodel = \"gpt-5-codex\"\n",
    );
    let r = run(&w, &["restart", "A", "--cli", "codex"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let last_run = w
        .fake
        .calls()
        .into_iter()
        .rfind(|c| c.starts_with(&["hc".to_owned(), "run".to_owned()]))
        .unwrap();
    assert_eq!(value_after(&last_run, "--model"), Some("gpt-5-codex"));
    assert!(
        r.err.contains("note:")
            && r.err.contains("claude-sonnet-4-6")
            && r.err.contains("引き継がず"),
        "{}",
        r.err
    );
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "codex");
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "gpt-5-codex");

    // 3. --cli agy で別 CLI へ切り替え ([child.agy].model 無し) -> 前の codex model を引き継がず未指定 (既定) にする
    let r = run(&w, &["restart", "A", "--cli", "agy"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let last_run = w
        .fake
        .calls()
        .into_iter()
        .rfind(|c| c.starts_with(&["hc".to_owned(), "run".to_owned()]))
        .unwrap();
    assert_eq!(value_after(&last_run, "--model"), None);
    assert!(
        r.err.contains("note:")
            && r.err.contains("gpt-5-codex")
            && r.err.contains("引き継ぎません"),
        "{}",
        r.err
    );
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "agy");
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "");

    // 4. 控えの model が空の状態で別 CLI へ切り替え -> note は出ず新 CLI の [child.codex].model を使う
    let r = run(&w, &["restart", "A", "--cli", "codex"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let last_run = w
        .fake
        .calls()
        .into_iter()
        .rfind(|c| c.starts_with(&["hc".to_owned(), "run".to_owned()]))
        .unwrap();
    assert_eq!(value_after(&last_run, "--model"), Some("gpt-5-codex"));
    assert!(!r.err.contains("引き継"), "{}", r.err);
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "codex");
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "gpt-5-codex");

    // 5. --cli と --model を両方明示 -> hub.toml ([child.claude].model) より明示 --model が優先される
    let r = run(
        &w,
        &[
            "restart",
            "A",
            "--cli",
            "claude",
            "--model",
            "claude-haiku-4-5",
        ],
    );
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let last_run = w
        .fake
        .calls()
        .into_iter()
        .rfind(|c| c.starts_with(&["hc".to_owned(), "run".to_owned()]))
        .unwrap();
    assert_eq!(value_after(&last_run, "--model"), Some("claude-haiku-4-5"));
    assert!(!r.err.contains("引き継"), "{}", r.err);
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "claude");
    assert_eq!(ledger_rows(&w, "ABC-681")[0].model, "claude-haiku-4-5");
}

// ---- pjp child rules (--path / --init / 通常実行) & 鮮度ガード

#[test]
fn rules_path_and_init_never_overwrites_existing() {
    let w = world(Sc::default());
    let r = run(&w, &["rules", "--path"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(r.out.contains("hub.toml:"), "{}", r.out);
    assert!(r.out.contains("child-rules.md:"), "{}", r.out);

    // 既存の hub.toml は上書きせず、存在しない child-rules.md だけ作成する
    write_cfg(&w, "hub.toml", "default_machine = \"wsl1\"\n");
    let r = run(&w, &["rules", "--init"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(r.out.contains("既存 (上書きしない):"), "{}", r.out);
    assert!(r.out.contains("作成した:"), "{}", r.out);
    let cfg_dir = w.fake.base().join("config").join("pjp");
    assert_eq!(
        std::fs::read_to_string(cfg_dir.join("hub.toml")).unwrap(),
        "default_machine = \"wsl1\"\n"
    );
    assert!(cfg_dir.join("child-rules.md").is_file());

    // --init が置くのは本文のある既定なので、読ませるために直後の pjp child new を鮮度ガードが 1 回止める
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    assert_nothing_made(&w);
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
}

#[test]
fn freshness_guard_blocks_unseen_and_updated_then_passes_on_retry() {
    let w = world(Sc::default());
    write_cfg(
        &w,
        "hub.toml",
        "[child]\ndefault_effort = \"medium\"\nmax_effort = \"high\"\n",
    );
    write_cfg(
        &w,
        "child-rules.md",
        "# 運用ルール\n- 調査タスクは codex を使う\n",
    );

    // 1. 未確認のまま new -> 何も作らず終了コード 1、最新全文と [child] 要約を表示しハッシュ記録
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    assert!(
        r.err
            .contains("child-rules.md が未確認または更新されています"),
        "{}",
        r.err
    );
    assert!(r.err.contains("調査タスクは codex を使う"), "{}", r.err);
    assert!(r.err.contains("default_effort = \"medium\""), "{}", r.err);
    assert_nothing_made(&w);
    assert!(ledger_rows(&w, "ABC-681").is_empty());

    // 2. そのまま再実行 -> 確認済みになっているので通る
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(ledger_rows(&w, "ABC-681").len(), 1);

    // 3. ルールを書き換える -> 再び 1 回だけ止まる
    write_cfg(
        &w,
        "child-rules.md",
        "# 運用ルール\n- 全タスク claude medium に切替\n",
    );
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    assert!(r.err.contains("全タスク claude medium に切替"), "{}", r.err);
    assert_eq!(ledger_rows(&w, "ABC-681").len(), 1);

    // 4. 打ち直し -> 通る
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(ledger_rows(&w, "ABC-681").len(), 2);
}

#[test]
fn rules_cmd_and_dry_run_record_seen_so_first_new_passes() {
    // 1. pjp child rules を先に実行すれば、初回の pjp child new がそのまま通る
    let w = world(Sc::default());
    write_cfg(&w, "child-rules.md", "- 最初は rules で読む\n");
    let r = run(&w, &["rules"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(r.out.contains("sha256:"), "{}", r.out);
    assert!(r.out.contains("最初は rules で読む"), "{}", r.out);
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);

    // 2. --dry-run も全文を併記して確認済み記録するため、続く本実行がそのまま通る
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", "[child]\ndefault_effort = \"medium\"\n");
    write_cfg(&w, "child-rules.md", "- dry-run で確認する\n");
    let r = run(&w, &new_args(&w, &["--dry-run"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(r.out.contains("dry-run で確認する"), "{}", r.out);
    assert!(
        r.out.contains("hub.toml の [child].default_effort から"),
        "{}",
        r.out
    );
    assert_nothing_made(&w);

    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(ledger_rows(&w, "ABC-681").len(), 1);
}

#[test]
fn empty_or_comment_only_child_rules_passes_through() {
    for body in ["", "  \n\t\n", "<!-- コメントだけ\n複数行 -->\n"] {
        let w = world(Sc::default());
        write_cfg(
            &w,
            "hub.toml",
            "[handoff]\nmode = \"selector\"\ndefault_cli = \"agy\"\n",
        );
        write_cfg(&w, "child-rules.md", body);
        let r = run(&w, &new_args(&w, &[]));
        assert_eq!(r.code, OK, "{body:?}: {}\n{}", r.out, r.err);
    }

    // pjp child rules でも [handoff] 設定の要約が出る
    let w = world(Sc::default());
    write_cfg(
        &w,
        "hub.toml",
        "[handoff]\nmode = \"selector\"\ndefault_cli = \"agy\"\n[handoff.claude]\neffort = \"max\"\n",
    );
    let r = run(&w, &["rules"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(r.out.contains("  [handoff]:"), "{}", r.out);
    assert!(r.out.contains("mode = \"selector\""), "{}", r.out);
    assert!(
        r.out.contains("[handoff.claude] effort = \"max\""),
        "{}",
        r.out
    );
}

// ---- 性能レベルの対応表の上書き ([levels])

const LEVEL_OVERRIDE: &str =
    "[levels.L3]\nclaude = { model = \"claude-opus-5-6\", effort = \"xhigh\" }\n";

/// 効いている表の、上書きした行だけに付く字。
const OVERRIDE_MARK: &str = "hub.toml の [levels.L3].claude (埋め込みの表は claude-opus-5-6 / max)";

#[test]
fn rules_shows_the_levels_in_effect_only_when_overridden() {
    // 上書きが無ければ、child-rules.md の表がそのまま効くので出さない
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", "[child]\nmax_effort = \"high\"\n");
    write_cfg(&w, "child-rules.md", "- ルール\n");
    let r = run(&w, &["rules"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(!r.out.contains("levels"), "{}", r.out);

    // 上書きがあれば、12 マス全部の効いている表を、読ませる 3 つの所に出す
    let shows = |text: &str| {
        let rows = text
            .lines()
            .filter(|l| l.contains("claude-") || l.contains("gemini-") || l.contains("gpt-"))
            .count();
        assert_eq!(rows, 12, "{text}");
        assert_eq!(text.matches(OVERRIDE_MARK).count(), 1, "{text}");
    };
    let w = world(Sc::default());
    write_cfg(&w, "hub.toml", LEVEL_OVERRIDE);
    write_cfg(&w, "child-rules.md", "- ルール\n");
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    shows(&r.err);
    let r = run(&w, &["rules"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    shows(&r.out);
    let r = run(&w, &new_args(&w, &["--dry-run"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let after = r.out.split_once("hc run").unwrap().1;
    shows(after.split_once('\n').unwrap().1);
}

#[test]
fn the_template_shows_how_to_override_a_level() {
    let w = world(Sc::default());
    let r = run(&w, &["rules", "--init"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let hub = w.fake.base().join("config").join("pjp").join("hub.toml");
    let text = std::fs::read_to_string(hub).unwrap();
    // 雛形の例のコメントを外すと、そのまま使える
    let example: String = text
        .lines()
        .skip_while(|l| !l.starts_with("# [levels."))
        .take_while(|l| !l.is_empty())
        .map(|l| format!("{}\n", l.trim_start_matches("# ")))
        .collect();
    assert!(example.lines().count() >= 2, "{text}");
    write_cfg(&w, "hub.toml", &example);
    let r = run(&w, &["rules"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(r.out.contains("hub.toml の [levels."), "{}", r.out);
}
