//! `pjp child` の OpenAI Codex CLI (`--cli codex`)・親端末判定・未ログイン検知・`effort max` 丸め・`resume`・Windows `--on local` のテスト。

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use pjp_core::exit::{CONFIG, FAILURE, OK};
use pjp_core::process::Output;
use serde_json::{Value, json};

use super::super::AGY_GIT_CONFIG;
use super::super::new::HERDR_ENV_NAMES;
use super::{
    CLAUDE, CODEX, Sc, World, child_term, diagram_pack, has_call, ledger_rows, live_row, new_args,
    respond, run, run_call, seed_row, value_after, world,
};
use crate::testutil::{Fake, TempDir, exec_ok, exec_result, ok};

const MEASURE_MARK: &str = "printf 'os=%s";
const PROBE_MARK: &str = "printf 'home=";
const WSL: &str = "wsl.exe -d wsl1 --cd ~ -e bash -lc";
const GIB: u64 = 1024 * 1024;
const CHECKOUT: &str = "/home/u/ghq/github.com/pollenjp/claude-skills";

fn codex_hub_agent() -> Value {
    json!({
        "reported": true,
        "status": {"app": "codex", "state": "working"},
        "foreground": {"argv": ["C:\\pwsh.exe"], "cwd": "C:\\h", "name": "pwsh.exe", "pid": 18_668},
    })
}

fn codex_child_term(state: &str) -> Value {
    json!({
        "address": "wsl1/t13",
        "name": "w22",
        "state": "live",
        "reported": true,
        "status": {"app": "codex", "state": state},
        "labels": {"pjp.role": "child", "pjp.letter": "A", "pjp.ticket": "ABC-700"},
        "parent": "t8",
    })
}

fn machine(name: &str, target: &str) -> Value {
    json!({
        "name": name,
        "target": target,
        "via": target.starts_with("wsl.exe"),
        "id": format!("id-{name}"),
        "host": name,
        "version": "0.1.21",
        "state": "connected",
    })
}

fn measured(os: &str, nproc: u32, loadavg: &str, mem_kb: u64) -> Output {
    exec_ok(&format!(
        "os={os}\nnproc={nproc}\nloadavg={loadavg} 2/345 6789\nmemavail_kb={mem_kb}\n"
    ))
}

fn probed_codex(codex: &str, auth: bool) -> Output {
    exec_ok(&format!(
        "home=/home/u\nclaude={CLAUDE}\ncodex={codex}\ncodex_auth={}\nghq=/usr/bin/ghq\ngitgh=/home/u/.nix-profile/bin/git-gh\ncheckout={CHECKOUT}\n",
        if auth { "1" } else { "0" }
    ))
}

#[test]
fn new_explicit_codex_unix_argv_ledger_and_ls() {
    let w = world(Sc {
        child: vec![codex_child_term("working")],
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--cli", "codex"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);

    let call = run_call(&w);
    let pos = call.iter().position(|a| a == "--").unwrap();
    let argv = &call[pos + 1..];

    let mut want: Vec<String> = vec!["env".into()];
    for name in HERDR_ENV_NAMES {
        want.extend(["-u".into(), name.into()]);
    }
    want.push(format!("GIT_CONFIG_COUNT={}", AGY_GIT_CONFIG.len()));
    for (i, (k, v)) in AGY_GIT_CONFIG.iter().enumerate() {
        want.push(format!("GIT_CONFIG_KEY_{i}={k}"));
        want.push(format!("GIT_CONFIG_VALUE_{i}={v}"));
    }
    want.extend([
        CODEX.into(),
        "--dangerously-bypass-approvals-and-sandbox".into(),
        "-c".into(),
        "model_reasoning_effort=\"high\"".into(),
        "依頼の本文\n".into(),
    ]);
    assert_eq!(argv, want.as_slice());

    let rows = ledger_rows(&w, "ABC-681");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cli, "codex");
    assert_eq!(rows[0].effort, "high");
    assert!(r.out.contains("CLI: codex (--cli から)"), "{}", r.out);
    assert!(r.out.contains("・cli codex"), "{}", r.out);

    let ls = run(&w, &["ls"]);
    assert_eq!(ls.code, OK, "{}\n{}", ls.out, ls.err);
    assert!(ls.out.contains("cli codex"), "{}", ls.out);
}

#[test]
fn new_codex_passes_pr_assignee_of_child_machine() {
    // 子のマシンの PR の既定の Assignee を、GIT_CONFIG_* の後ろ・codex の前に PJP_PR_ASSIGNEE で渡す
    let w = world(Sc {
        child: vec![codex_child_term("working")],
        pr_assignee: "alice".into(),
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--cli", "codex"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let call = run_call(&w);
    let at = call
        .iter()
        .position(|a| a == "PJP_PR_ASSIGNEE=alice")
        .unwrap();
    let last_git = call
        .iter()
        .rposition(|a| a.starts_with("GIT_CONFIG_"))
        .unwrap();
    let codex = call.iter().position(|a| a == CODEX).unwrap();
    assert!(last_git < at && at < codex, "{call:?}");

    // 形の違う値 (dotfiles の prAssignee の形でないもの) は渡さない
    let w = world(Sc {
        child: vec![codex_child_term("working")],
        pr_assignee: "not a user".into(),
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--cli", "codex"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        !run_call(&w)
            .iter()
            .any(|a| a.starts_with("PJP_PR_ASSIGNEE=")),
        "{:?}",
        run_call(&w)
    );
}

#[test]
fn new_defaults_to_codex_when_parent_is_codex() {
    // 1. status.app == "codex"
    let w = world(Sc {
        hub_agent: codex_hub_agent(),
        child: vec![codex_child_term("working")],
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        r.out.contains("CLI: codex (親の端末が Codex のため既定)"),
        "{}",
        r.out
    );
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "codex");
    assert!(run_call(&w).iter().any(|a| a == CODEX));

    // 2. foreground.name == "codex-x86_64-pc-windows-msvc.exe" (reported: false)
    let w2 = world(Sc {
        hub_agent: json!({
            "reported": false,
            "status": null,
            "foreground": {
                "argv": ["C:\\bin\\codex-x86_64-pc-windows-msvc.exe"],
                "cwd": "C:\\h",
                "name": "codex-x86_64-pc-windows-msvc.exe",
                "pid": 9
            },
        }),
        child: vec![codex_child_term("working")],
        ..Sc::default()
    });
    let r2 = run(&w2, &new_args(&w2, &[]));
    assert_eq!(r2.code, OK, "{}\n{}", r2.out, r2.err);
    assert_eq!(ledger_rows(&w2, "ABC-681")[0].cli, "codex");

    // 3. 親が Codex でも --cli claude なら claude になる
    let w3 = world(Sc {
        hub_agent: codex_hub_agent(),
        ..Sc::default()
    });
    let r3 = run(&w3, &new_args(&w3, &["--cli", "claude"]));
    assert_eq!(r3.code, OK, "{}\n{}", r3.out, r3.err);
    assert_eq!(ledger_rows(&w3, "ABC-681")[0].cli, "claude");
    assert!(run_call(&w3).iter().any(|a| a == CLAUDE));
}

#[test]
fn new_codex_clamps_effort_max_to_xhigh_and_keeps_xhigh() {
    let w = world(Sc {
        child: vec![codex_child_term("working")],
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--cli", "codex", "--effort", "max"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        r.err
            .contains("note: --cli codex には effort max が無いため xhigh で起動します"),
        "{}",
        r.err
    );
    assert_eq!(
        value_after(&run_call(&w), "-c"),
        Some("model_reasoning_effort=\"xhigh\"")
    );
    assert_eq!(ledger_rows(&w, "ABC-681")[0].effort, "xhigh");

    let w2 = world(Sc {
        child: vec![codex_child_term("working")],
        ..Sc::default()
    });
    let r2 = run(
        &w2,
        &new_args(&w2, &["--cli", "codex", "--effort", "xhigh"]),
    );
    assert_eq!(r2.code, OK, "{}\n{}", r2.out, r2.err);
    assert!(!r2.err.contains("effort max"), "{}", r2.err);
    assert_eq!(
        value_after(&run_call(&w2), "-c"),
        Some("model_reasoning_effort=\"xhigh\"")
    );
    assert_eq!(ledger_rows(&w2, "ABC-681")[0].effort, "xhigh");
}

#[test]
fn new_codex_ignores_pack_and_synced_and_rejects_account_and_chrome() {
    let w = world(Sc {
        child: vec![codex_child_term("working")],
        ..Sc::default()
    });
    diagram_pack(&w);
    let r = run(
        &w,
        &new_args(
            &w,
            &["--cli", "codex", "--pack", "diagram", "--synced", "x"],
        ),
    );
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        r.err.contains("note: --pack は --cli codex では使いません")
            && r.err
                .contains("note: --synced は --cli codex では使いません"),
        "{}",
        r.err
    );
    assert!(!run_call(&w).iter().any(|a| a == "--settings"));

    let w2 = world(Sc::default());
    let r2 = run(
        &w2,
        &new_args(&w2, &["--cli", "codex", "--account", "work"]),
    );
    assert_eq!(r2.code, CONFIG, "{}\n{}", r2.out, r2.err);
    assert!(
        r2.err.contains("--account は --cli codex では使えません"),
        "{}",
        r2.err
    );

    let w3 = world(Sc::default());
    let r3 = run(&w3, &new_args(&w3, &["--cli", "codex", "--chrome"]));
    assert_eq!(r3.code, CONFIG, "{}\n{}", r3.out, r3.err);
    assert!(
        r3.err.contains("--chrome は --cli codex では使えません"),
        "{}",
        r3.err
    );
}

#[test]
fn new_codex_requires_binary_and_login() {
    let w_no_bin = world(Sc {
        codex: String::new(),
        ..Sc::default()
    });
    let r1 = run(&w_no_bin, &new_args(&w_no_bin, &["--cli", "codex"]));
    assert_eq!(r1.code, FAILURE, "{}\n{}", r1.out, r1.err);
    assert!(r1.err.contains("codex が見つかりません"), "{}", r1.err);
    assert!(!has_call(&w_no_bin, "worktree add"));

    let w_unauth = world(Sc {
        codex_auth: false,
        ..Sc::default()
    });
    let r2 = run(&w_unauth, &new_args(&w_unauth, &["--cli", "codex"]));
    assert_eq!(r2.code, FAILURE, "{}\n{}", r2.out, r2.err);
    assert!(r2.err.contains("ログインが完了していません"), "{}", r2.err);
    assert!(r2.err.contains("codex login"), "{}", r2.err);
    assert!(!has_call(&w_unauth, "worktree add"));
}

#[test]
fn restart_inherits_codex_cli_and_supports_resume_last_session_fresh_and_switch() {
    let mut codex_row = live_row();
    codex_row.cli = "codex".into();

    // 1. 控え cli=codex を引き継ぎ、バイパスフラグ付き resume --last で立て直す
    let w = world(Sc {
        child: vec![codex_child_term("idle"), codex_child_term("working")],
        run_addr: "wsl1/t20".into(),
        ..Sc::default()
    });
    seed_row(&w, "ABC-681", codex_row.clone());
    let r = run(&w, &["restart", "A", "--brief", w.brief.to_str().unwrap()]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let call = run_call(&w);
    let pos = call.iter().position(|a| a == CODEX).unwrap();
    assert_eq!(
        &call[pos..],
        [
            CODEX,
            "--dangerously-bypass-approvals-and-sandbox",
            "-c",
            "model_reasoning_effort=\"high\"",
            "resume",
            "--last",
            "依頼の本文\n",
        ]
    );
    assert!(r.out.contains("resume --last"), "{}", r.out);
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "codex");

    // 2. --session <ID> → resume <ID>
    let w2 = world(Sc {
        child: vec![codex_child_term("idle"), codex_child_term("working")],
        run_addr: "wsl1/t21".into(),
        ..Sc::default()
    });
    seed_row(&w2, "ABC-681", codex_row.clone());
    let r2 = run(
        &w2,
        &[
            "restart",
            "A",
            "--session",
            "sess-42",
            "--brief",
            w2.brief.to_str().unwrap(),
        ],
    );
    assert_eq!(r2.code, OK, "{}\n{}", r2.out, r2.err);
    let call2 = run_call(&w2);
    let pos2 = call2.iter().position(|a| a == CODEX).unwrap();
    assert_eq!(
        &call2[pos2..],
        [
            CODEX,
            "--dangerously-bypass-approvals-and-sandbox",
            "-c",
            "model_reasoning_effort=\"high\"",
            "resume",
            "sess-42",
            "依頼の本文\n",
        ]
    );

    // 3. --fresh --brief で resume なしの新規起動
    let w3 = world(Sc {
        child: vec![codex_child_term("idle"), codex_child_term("working")],
        run_addr: "wsl1/t22".into(),
        ..Sc::default()
    });
    seed_row(&w3, "ABC-681", codex_row);
    let r3 = run(
        &w3,
        &[
            "restart",
            "A",
            "--fresh",
            "--brief",
            w3.brief.to_str().unwrap(),
        ],
    );
    assert_eq!(r3.code, OK, "{}\n{}", r3.out, r3.err);
    let call3 = run_call(&w3);
    assert!(!call3.iter().any(|a| a == "resume"), "{call3:?}");
    assert_eq!(call3.last().map(String::as_str), Some("依頼の本文\n"));

    // 4. --cli codex で claude の子を codex に切り替えられる (effort max → xhigh)
    let w4 = world(Sc {
        child: vec![child_term("idle", true), codex_child_term("working")],
        run_addr: "wsl1/t24".into(),
        ..Sc::default()
    });
    seed_row(&w4, "ABC-681", live_row());
    let r4 = run(&w4, &["restart", "A", "--cli", "codex", "--effort", "max"]);
    assert_eq!(r4.code, OK, "{}\n{}", r4.out, r4.err);
    assert!(run_call(&w4).iter().any(|a| a == CODEX));
    assert_eq!(
        value_after(&run_call(&w4), "-c"),
        Some("model_reasoning_effort=\"xhigh\"")
    );
    assert_eq!(ledger_rows(&w4, "ABC-681")[0].cli, "codex");
}

#[test]
fn auto_codex_skips_unauthenticated_ssh_and_picks_authenticated() {
    let sc = Sc {
        run_addr: "pc2/t13".into(),
        child: vec![codex_child_term("working")],
        ..Sc::default()
    };
    let list = json!({
        "machines": [
            machine("wsl1", WSL),
            machine("host-a", "host-a.local"),
            machine("pc2", "pc2.local"),
        ]
    })
    .to_string();
    let measure: HashMap<&str, Output> = HashMap::from([
        ("host-a", measured("Linux", 8, "1.00 1.00 1.00", 8 * GIB)),
        ("pc2", measured("Linux", 4, "0.50 0.50 0.50", 6 * GIB)),
        ("wsl1", measured("Linux", 16, "2.00 2.00 2.00", 20 * GIB)),
    ]);
    let probe: HashMap<&str, Output> = HashMap::from([
        ("host-a", probed_codex(CODEX, false)),
        ("pc2", probed_codex(CODEX, true)),
    ]);
    let gets = Rc::new(Cell::new(0));
    let g = Rc::clone(&gets);
    let fake = Fake::new(move |argv| {
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        if a.starts_with(&["hc", "machine", "ls"]) {
            return ok(&list);
        }
        if a.starts_with(&["hc", "exec"]) {
            let on = value_after(argv, "--on").unwrap_or("local");
            if a.iter().any(|x| x.contains(MEASURE_MARK)) {
                return measure
                    .get(on)
                    .cloned()
                    .unwrap_or_else(|| exec_result(1, "", "測れない"));
            }
            if a.iter().any(|x| x.contains(PROBE_MARK))
                && let Some(ans) = probe.get(on)
            {
                return ans.clone();
            }
        }
        respond(&sc, &g, argv)
    })
    .env("HC_TERMINAL_ID", "t8");
    let t = TempDir::new("brief-codex");
    let brief = t.write("brief.md", "依頼の本文\n");
    let w = World { fake, brief, _t: t };

    let mut args = new_args(&w, &["--cli", "codex"]);
    args.drain(1..3); // --on wsl1 を外す
    let r = run(&w, &args);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--on"), Some("pc2"));
    assert!(
        r.out.contains(
            "外した host-a (SSH 先): 子のマシン (host-a) の codex はログインが完了していません"
        ),
        "{}",
        r.out
    );
}

#[test]
fn new_codex_on_local_windows_finds_winget_link_and_uses_pjp_child_env() {
    let t = TempDir::new("win-local-codex");
    let home = t.path().join("home");
    let local_app_data = home.join("AppData").join("Local");
    let codex_exe = local_app_data
        .join("Microsoft")
        .join("WinGet")
        .join("Links")
        .join("codex.exe");
    std::fs::create_dir_all(codex_exe.parent().unwrap()).unwrap();
    std::fs::write(&codex_exe, "fake-exe").unwrap();
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    std::fs::write(home.join(".codex").join("auth.json"), "{\"tokens\":{}}\n").unwrap();

    let ck = home
        .join("ghq")
        .join("github.com")
        .join("pollenjp")
        .join("claude-skills");
    let ck_str = ck.to_string_lossy().into_owned();
    let brief = t.write("brief.md", "依頼の本文\n");

    let sc = Sc {
        run_addr: "t13".into(),
        child: vec![codex_child_term("working")],
        ..Sc::default()
    };
    let gets = Rc::new(Cell::new(0));
    let g = Rc::clone(&gets);
    let ck_for_cb = ck_str.clone();
    let fake = Fake::new(move |argv| {
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        if a.starts_with(&["hc", "exec"]) {
            let pos = a.iter().position(|x| *x == "--").unwrap();
            match &a[pos + 1..] {
                ["ghq", "list", "-p", "--exact", _] => return exec_ok(&format!("{ck_for_cb}\n")),
                ["git", "-C", _, "for-each-ref", ..] => return exec_ok(""),
                _ => {}
            }
        }
        respond(&sc, &g, argv)
    })
    .windows(true)
    .without("codex")
    .env("HC_TERMINAL_ID", "t8")
    .env("USERPROFILE", home.to_str().unwrap())
    .env("LOCALAPPDATA", local_app_data.to_str().unwrap());

    let w = World { fake, brief, _t: t };
    let r = run(
        &w,
        &[
            "new",
            "--on",
            "local",
            "--cli",
            "codex",
            "--repo",
            "pollenjp/claude-skills",
            "--label",
            "claude-skills: W2-2",
            "--agent",
            "w22",
            "--brief",
            w.brief.to_str().unwrap(),
        ],
    );
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let call = run_call(&w);
    let pos = call.iter().position(|a| a == "--").unwrap();
    let argv = &call[pos + 1..];
    assert_eq!(&argv[..3], ["pjp", "child", "env"]);
    assert!(
        argv.iter().any(|a| a == "GCM_INTERACTIVE=never"),
        "{argv:?}"
    );
    assert!(
        argv.iter()
            .any(|a| a == codex_exe.to_string_lossy().as_ref()),
        "{argv:?}"
    );
    assert!(
        argv.iter()
            .any(|a| a == "--dangerously-bypass-approvals-and-sandbox"),
        "{argv:?}"
    );
    assert_eq!(
        value_after(argv, "-c"),
        Some("model_reasoning_effort=\"high\"")
    );
    assert_eq!(argv.last().map(String::as_str), Some("依頼の本文\n"));
}
