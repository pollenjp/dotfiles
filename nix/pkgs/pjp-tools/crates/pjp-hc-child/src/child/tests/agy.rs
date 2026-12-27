//! `pjp child` の Antigravity (`--cli agy`)・親端末判定・未ログイン検知・`effort max` 丸め・pack (`--add-dir`)・Windows `--on local`・
//! `pjp child env` のテスト。

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use pjp_core::exit::{CONFIG, FAILURE, OK};
use pjp_core::process::Output;
use serde_json::{Value, json};

use super::super::new::HERDR_ENV_NAMES;
use super::super::{AGY_GIT_CONFIG, parse_env_cmd, parse_env_spec};
use super::{
    AGY, CLAUDE, Sc, World, child_term, has_call, ledger_rows, live_row, new_args, respond, run,
    run_call, seed_row, value_after, world,
};
use crate::testutil::{Fake, TempDir, exec_ok, exec_result, ok};

const MEASURE_MARK: &str = "printf 'os=%s";
const PROBE_MARK: &str = "printf 'home=";
const WSL: &str = "wsl.exe -d wsl1 --cd ~ -e bash -lc";
const GIB: u64 = 1024 * 1024;
const CHECKOUT: &str = "/home/u/ghq/github.com/pollenjp/claude-skills";

fn agy_hub_agent() -> Value {
    json!({
        "reported": true,
        "status": {"app": "antigravity", "state": "working"},
        "foreground": {"argv": ["C:\\agy.exe"], "cwd": "C:\\h", "name": "agy.exe", "pid": 18_668},
    })
}

fn agy_child_term(state: &str) -> Value {
    json!({
        "address": "wsl1/t13",
        "name": "w22",
        "state": "live",
        "reported": true,
        "status": {"app": "antigravity", "state": state},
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

fn probed_agy(agy: &str, auth: bool) -> Output {
    exec_ok(&format!(
        "home=/home/u\nclaude={CLAUDE}\nagy={agy}\ngemini_dir=1\nagy_auth={}\nghq=/usr/bin/ghq\ngitgh=/home/u/.nix-profile/bin/git-gh\ncheckout={CHECKOUT}\n",
        if auth { "1" } else { "0" }
    ))
}

#[test]
fn new_explicit_agy_unix_argv_ledger_and_ls() {
    let w = world(Sc {
        child: vec![agy_child_term("working")],
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--cli", "agy"]));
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
        AGY.into(),
        "--dangerously-skip-permissions".into(),
        "--effort".into(),
        "high".into(),
        "-i".into(),
        "依頼の本文\n".into(),
    ]);
    assert_eq!(argv, want.as_slice());

    let rows = ledger_rows(&w, "ABC-681");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cli, "agy");
    assert_eq!(rows[0].effort, "high");
    assert!(r.out.contains("CLI: agy (--cli から)"), "{}", r.out);
    assert!(r.out.contains("状態: working"), "{}", r.out);

    let ls = run(&w, &["ls"]);
    assert_eq!(ls.code, OK, "{}\n{}", ls.out, ls.err);
    assert!(ls.out.contains("cli agy"), "{}", ls.out);

    // 新しい worktree で信頼確認 (blocked) が出たときは hc keys <addr> enter の案内が出る
    let w_blocked = world(Sc {
        child: vec![agy_child_term("blocked")],
        ..Sc::default()
    });
    let rb = run(&w_blocked, &new_args(&w_blocked, &["--cli", "agy"]));
    assert_eq!(rb.code, OK, "{}\n{}", rb.out, rb.err);
    assert!(
        rb.out
            .contains("Do you trust the contents of this project?"),
        "{}",
        rb.out
    );
    assert!(rb.out.contains("hc keys wsl1/t13 enter"), "{}", rb.out);
}

#[test]
fn new_agy_passes_pr_assignee_of_child_machine() {
    // 子のマシンの PR の既定の Assignee を、GIT_CONFIG_* の後ろ・agy の前に PJP_PR_ASSIGNEE で渡す (@me も)
    let w = world(Sc {
        child: vec![agy_child_term("working")],
        pr_assignee: "@me".into(),
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--cli", "agy"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let call = run_call(&w);
    let at = call
        .iter()
        .position(|a| a == "PJP_PR_ASSIGNEE=@me")
        .unwrap();
    let last_git = call
        .iter()
        .rposition(|a| a.starts_with("GIT_CONFIG_"))
        .unwrap();
    let agy = call.iter().position(|a| a == AGY).unwrap();
    assert!(last_git < at && at < agy, "{call:?}");
}

#[test]
fn new_defaults_to_agy_when_parent_is_antigravity() {
    // 1. status.app == "antigravity"
    let w = world(Sc {
        hub_agent: agy_hub_agent(),
        child: vec![agy_child_term("working")],
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        r.out
            .contains("CLI: agy (親の端末が Antigravity のため既定)"),
        "{}",
        r.out
    );
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "agy");
    assert!(run_call(&w).iter().any(|a| a == AGY));

    // 2. foreground.name == "agy.exe" (reported: false)
    let w2 = world(Sc {
        hub_agent: json!({
            "reported": false,
            "status": null,
            "foreground": {"argv": ["C:\\agy.exe"], "cwd": "C:\\h", "name": "agy.exe", "pid": 9},
        }),
        child: vec![agy_child_term("working")],
        ..Sc::default()
    });
    let r2 = run(&w2, &new_args(&w2, &[]));
    assert_eq!(r2.code, OK, "{}\n{}", r2.out, r2.err);
    assert_eq!(ledger_rows(&w2, "ABC-681")[0].cli, "agy");

    // 3. 親が Antigravity でも --cli claude なら claude になる
    let w3 = world(Sc {
        hub_agent: agy_hub_agent(),
        ..Sc::default()
    });
    let r3 = run(&w3, &new_args(&w3, &["--cli", "claude"]));
    assert_eq!(r3.code, OK, "{}\n{}", r3.out, r3.err);
    assert_eq!(ledger_rows(&w3, "ABC-681")[0].cli, "claude");
    assert!(run_call(&w3).iter().any(|a| a == CLAUDE));
}

#[test]
fn new_agy_clamps_effort_max_to_xhigh_and_keeps_xhigh() {
    let w = world(Sc {
        child: vec![agy_child_term("working")],
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--cli", "agy", "--effort", "max"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        r.err
            .contains("note: --cli agy には effort max を持つモデルが無いため xhigh で起動します"),
        "{}",
        r.err
    );
    assert_eq!(value_after(&run_call(&w), "--effort"), Some("xhigh"));
    assert_eq!(ledger_rows(&w, "ABC-681")[0].effort, "xhigh");

    let w2 = world(Sc {
        child: vec![agy_child_term("working")],
        ..Sc::default()
    });
    let r2 = run(&w2, &new_args(&w2, &["--cli", "agy", "--effort", "xhigh"]));
    assert_eq!(r2.code, OK, "{}\n{}", r2.out, r2.err);
    assert!(!r2.err.contains("effort max"), "{}", r2.err);
    assert_eq!(value_after(&run_call(&w2), "--effort"), Some("xhigh"));
    assert_eq!(ledger_rows(&w2, "ABC-681")[0].effort, "xhigh");
}

#[test]
fn new_agy_passes_model_and_effort_pairs() {
    // child-rules.md の 4 段階性能レベルの (model, effort) ペアが丸められずにそのまま argv と控えに渡る
    for (model, effort) in [
        ("gemini-4-neon-medium", "medium"),
        ("gemini-4-neon-high", "high"),
        ("gemini-4-neon-xhigh", "xhigh"),
        ("gemini-4-carbon-high", "high"),
    ] {
        let w = world(Sc {
            child: vec![agy_child_term("working")],
            ..Sc::default()
        });
        let r = run(
            &w,
            &new_args(&w, &["--cli", "agy", "--model", model, "--effort", effort]),
        );
        assert_eq!(r.code, OK, "{model}/{effort}: {}\n{}", r.out, r.err);
        assert!(!r.err.contains("note:"), "{model}/{effort}: {}", r.err);
        let call = run_call(&w);
        assert_eq!(value_after(&call, "--model"), Some(model));
        assert_eq!(value_after(&call, "--effort"), Some(effort));
        let row = &ledger_rows(&w, "ABC-681")[0];
        assert_eq!(row.model, model);
        assert_eq!(row.effort, effort);
    }
}

#[test]
fn new_agy_adds_pack_dirs_and_rejects_account_and_chrome() {
    let w = world(Sc {
        child: vec![agy_child_term("working")],
        agy_packs: "diagram docs notion",
        ..Sc::default()
    });
    let packs = ["--pack", "docs", "--pack", "diagram", "--synced", "x"];
    let r = run(&w, &new_args(&w, &[&["--cli", "agy"], &packs[..]].concat()));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert!(
        r.err.contains("note: --synced は --cli agy では使いません"),
        "{}",
        r.err
    );
    assert_eq!(add_dirs(&w), [pack_dir("docs"), pack_dir("diagram")]);
    assert!(!run_call(&w).iter().any(|a| a == "--settings"));
    assert_eq!(ledger_rows(&w, "ABC-681")[0].packs, "docs diagram");
    assert!(r.out.contains("pack: docs diagram"), "{}", r.out);

    // 子のマシンに入口が無い pack は、立てる前に断る
    let w1 = world(Sc {
        agy_packs: "docs",
        ..Sc::default()
    });
    let r1 = run(&w1, &new_args(&w1, &["--cli", "agy", "--pack", "diagram"]));
    assert_eq!(r1.code, CONFIG, "{}\n{}", r1.out, r1.err);
    assert!(
        r1.err
            .contains("pjp-pack-diagram がありません (ある pack: docs)"),
        "{}",
        r1.err
    );
    assert!(!has_call(&w1, "worktree add"), "{:?}", w1.fake.lines());

    let w2 = world(Sc::default());
    let r2 = run(&w2, &new_args(&w2, &["--cli", "agy", "--account", "work"]));
    assert_eq!(r2.code, CONFIG, "{}\n{}", r2.out, r2.err);
    assert!(
        r2.err.contains("--account は --cli agy では使えません"),
        "{}",
        r2.err
    );

    let w3 = world(Sc::default());
    let r3 = run(&w3, &new_args(&w3, &["--cli", "agy", "--chrome"]));
    assert_eq!(r3.code, CONFIG, "{}\n{}", r3.out, r3.err);
    assert!(
        r3.err.contains("--chrome は --cli agy では使えません"),
        "{}",
        r3.err
    );
}

#[test]
fn new_agy_requires_binary_and_login() {
    let w_no_bin = world(Sc {
        agy: String::new(),
        ..Sc::default()
    });
    let r1 = run(&w_no_bin, &new_args(&w_no_bin, &["--cli", "agy"]));
    assert_eq!(r1.code, FAILURE, "{}\n{}", r1.out, r1.err);
    assert!(r1.err.contains("agy が見つかりません"), "{}", r1.err);
    assert!(!has_call(&w_no_bin, "worktree add"));

    let w_unauth = world(Sc {
        agy_auth: false,
        ..Sc::default()
    });
    let r2 = run(&w_unauth, &new_args(&w_unauth, &["--cli", "agy"]));
    assert_eq!(r2.code, FAILURE, "{}\n{}", r2.out, r2.err);
    assert!(r2.err.contains("ログインが完了していません"), "{}", r2.err);
    assert!(r2.err.contains("jetski_state.pbtxt"), "{}", r2.err);
    assert!(!has_call(&w_unauth, "worktree add"));
}

/// `hc run` で起こす agy に渡した `--add-dir` の値 (渡した順)。
fn add_dirs(w: &World) -> Vec<String> {
    let call = run_call(w);
    call.windows(2)
        .filter(|p| p[0] == "--add-dir")
        .map(|p| p[1].clone())
        .collect()
}

/// 子のマシンの pack の入口の dir。
fn pack_dir(pack: &str) -> String {
    format!("/home/u/.gemini/config/skills/pjp-pack-{pack}")
}

#[test]
fn restart_agy_passes_the_packs_again() {
    let start = |cli: &str, packs: &str, args: &[&str]| {
        let w = world(Sc {
            child: vec![agy_child_term("idle"), agy_child_term("working")],
            run_addr: "wsl1/t20".into(),
            agy_packs: "diagram docs",
            ..Sc::default()
        });
        let row = crate::ledger::Row {
            cli: cli.into(),
            packs: packs.into(),
            ..live_row()
        };
        seed_row(&w, "ABC-681", row);
        let r = run(&w, &[&["restart", "A"], args].concat());
        assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
        let kept = ledger_rows(&w, "ABC-681")[0].packs.clone();
        (add_dirs(&w), kept, r)
    };
    // 渡さなければ前の起動の pack。入口の無いものは知らせて外す
    let (dirs, kept, r) = start("agy", "diagram gone", &[]);
    assert_eq!(
        (dirs, kept.as_str()),
        (vec![pack_dir("diagram")], "diagram")
    );
    assert!(r.err.contains("note: 前の起動の pack gone"), "{}", r.err);
    assert!(r.out.contains("、pack diagram"), "{}", r.out);
    // 渡せば渡したものだけ。Claude Code の子を agy に切り替えても引き継ぐ
    let (dirs, kept, _) = start("agy", "diagram", &["--pack", "docs"]);
    assert_eq!((dirs, kept.as_str()), (vec![pack_dir("docs")], "docs"));
    let (dirs, kept, _) = start("claude", "docs", &["--cli", "agy"]);
    assert_eq!((dirs, kept.as_str()), (vec![pack_dir("docs")], "docs"));
}

#[test]
fn restart_inherits_agy_cli_and_supports_continue_resume_fresh_and_switch() {
    let mut agy_row = live_row();
    agy_row.cli = "agy".into();

    // 1. 控え cli=agy を引き継ぎ、--continue で立て直す
    let w = world(Sc {
        child: vec![agy_child_term("idle"), agy_child_term("working")],
        run_addr: "wsl1/t20".into(),
        ..Sc::default()
    });
    seed_row(&w, "ABC-681", agy_row.clone());
    let r = run(&w, &["restart", "A"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let call = run_call(&w);
    assert!(call.iter().any(|a| a == AGY), "{call:?}");
    assert!(call.iter().any(|a| a == "--continue"), "{call:?}");
    assert_eq!(ledger_rows(&w, "ABC-681")[0].cli, "agy");

    // 2. --session <ID> → agy には --resume <ID> が渡る
    let w2 = world(Sc {
        child: vec![agy_child_term("idle"), agy_child_term("working")],
        run_addr: "wsl1/t21".into(),
        ..Sc::default()
    });
    seed_row(&w2, "ABC-681", agy_row.clone());
    let r2 = run(&w2, &["restart", "A", "--session", "conv-42"]);
    assert_eq!(r2.code, OK, "{}\n{}", r2.out, r2.err);
    assert_eq!(value_after(&run_call(&w2), "--resume"), Some("conv-42"));

    // 3. --fresh --brief で -i <brief>
    let w3 = world(Sc {
        child: vec![agy_child_term("idle"), agy_child_term("working")],
        run_addr: "wsl1/t22".into(),
        ..Sc::default()
    });
    seed_row(&w3, "ABC-681", agy_row);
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
    assert_eq!(value_after(&run_call(&w3), "-i"), Some("依頼の本文\n"));

    // 4. 19 列互換 (cli が空) の控えは、親が Antigravity でも claude を引き継ぐ
    let w4 = world(Sc {
        hub_agent: agy_hub_agent(),
        child: vec![child_term("idle", true), child_term("working", true)],
        run_addr: "wsl1/t23".into(),
        ..Sc::default()
    });
    seed_row(&w4, "ABC-681", live_row());
    let r4 = run(&w4, &["restart", "A"]);
    assert_eq!(r4.code, OK, "{}\n{}", r4.out, r4.err);
    assert!(run_call(&w4).iter().any(|a| a == CLAUDE));
    assert_eq!(ledger_rows(&w4, "ABC-681")[0].cli, "claude");

    // 5. --cli agy で claude の子を agy に切り替えられる (effort max → xhigh)
    let w5 = world(Sc {
        child: vec![child_term("idle", true), agy_child_term("working")],
        run_addr: "wsl1/t24".into(),
        ..Sc::default()
    });
    seed_row(&w5, "ABC-681", live_row());
    let r5 = run(&w5, &["restart", "A", "--cli", "agy", "--effort", "max"]);
    assert_eq!(r5.code, OK, "{}\n{}", r5.out, r5.err);
    assert!(run_call(&w5).iter().any(|a| a == AGY));
    assert_eq!(value_after(&run_call(&w5), "--effort"), Some("xhigh"));
    assert_eq!(ledger_rows(&w5, "ABC-681")[0].cli, "agy");
}

#[test]
fn auto_agy_skips_unauthenticated_ssh_and_picks_authenticated() {
    let sc = Sc {
        run_addr: "pc2/t13".into(),
        child: vec![agy_child_term("working")],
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
        ("host-a", probed_agy(AGY, false)),
        ("pc2", probed_agy(AGY, true)),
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
    let t = TempDir::new("brief");
    let brief = t.write("brief.md", "依頼の本文\n");
    let w = World { fake, brief, _t: t };

    let mut args = new_args(&w, &["--cli", "agy"]);
    args.drain(1..3); // --on wsl1 を外す
    let r = run(&w, &args);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(value_after(&run_call(&w), "--on"), Some("pc2"));
    assert!(
        r.out.contains(
            "外した host-a (SSH 先): 子のマシン (host-a) の agy はログインが完了していません"
        ),
        "{}",
        r.out
    );
}

#[test]
fn auto_agy_hints_local_when_remotes_lack_agy_and_picks_local_when_ordered() {
    let sc = Sc {
        run_addr: "t13".into(),
        child: vec![agy_child_term("working")],
        ..Sc::default()
    };
    let list = json!({
        "machines": [
            machine("wsl1", WSL),
            machine("host-a", "host-a.local"),
        ]
    })
    .to_string();
    let measure: HashMap<&str, Output> = HashMap::from([
        ("host-a", measured("Linux", 8, "1.00 1.00 1.00", 8 * GIB)),
        ("wsl1", measured("Linux", 16, "2.00 2.00 2.00", 20 * GIB)),
    ]);
    let probe: HashMap<&str, Output> = HashMap::from([
        ("host-a", probed_agy("", false)),
        ("wsl1", probed_agy(AGY, false)),
    ]);

    let make_world = |with_local_order: bool| {
        let sc = sc.clone();
        let list = list.clone();
        let measure = measure.clone();
        let probe = probe.clone();
        let gets = Rc::new(Cell::new(0));
        let g = Rc::clone(&gets);
        let t = TempDir::new("win-agy");
        let home = t.path().join("home");
        std::fs::create_dir_all(home.join(".gemini").join("antigravity-cli")).unwrap();
        std::fs::write(
            home.join(".gemini")
                .join("antigravity-cli")
                .join("jetski_state.pbtxt"),
            "token: ok\n",
        )
        .unwrap();
        let ck = home
            .join("ghq")
            .join("github.com")
            .join("pollenjp")
            .join("claude-skills");
        let ck_str = ck.to_string_lossy().into_owned();
        let brief = t.write("brief.md", "依頼の本文\n");
        let fake = Fake::new(move |argv| {
            let a: Vec<&str> = argv.iter().map(String::as_str).collect();
            if a.starts_with(&["hc", "machine", "ls"]) {
                return ok(&list);
            }
            if a.starts_with(&["hc", "exec"]) {
                let on = value_after(argv, "--on");
                if let Some(m) = on {
                    if a.iter().any(|x| x.contains(MEASURE_MARK)) {
                        return measure
                            .get(m)
                            .cloned()
                            .unwrap_or_else(|| exec_result(1, "", "測れない"));
                    }
                    if a.iter().any(|x| x.contains(PROBE_MARK))
                        && let Some(ans) = probe.get(m)
                    {
                        return ans.clone();
                    }
                } else {
                    let pos = a.iter().position(|x| *x == "--").unwrap();
                    match &a[pos + 1..] {
                        ["ghq", "list", "-p", "--exact", _] => {
                            return exec_ok(&format!("{ck_str}\n"));
                        }
                        ["git", "-C", _, "for-each-ref", ..] => return exec_ok(""),
                        _ => {}
                    }
                }
            }
            respond(&sc, &g, argv)
        })
        .windows(true)
        .env("HC_TERMINAL_ID", "t8")
        .env("USERPROFILE", home.to_str().unwrap());

        if with_local_order {
            let cfg = fake.base().join("config").join("pjp");
            std::fs::create_dir_all(&cfg).unwrap();
            std::fs::write(
                cfg.join("hub.toml"),
                "[auto]\norder = [\"ssh\", \"wsl\", \"local\"]\n",
            )
            .unwrap();
        }
        World { fake, brief, _t: t }
    };

    // 1. 既定の order (ssh, wsl) のままなら黙って local に落とさず --on local と hub.toml を案内する
    let w1 = make_world(false);
    let mut args1 = new_args(&w1, &["--cli", "agy"]);
    args1.drain(1..3);
    let r1 = run(&w1, &args1);
    assert_eq!(r1.code, FAILURE, "{}\n{}", r1.out, r1.err);
    assert!(r1.err.contains("--on local"), "{}", r1.err);
    assert!(r1.err.contains("hub.toml"), "{}", r1.err);

    // 2. hub.toml の [auto] order に "local" があればローカル Windows に落ちる
    let w2 = make_world(true);
    let mut args2 = new_args(&w2, &["--cli", "agy"]);
    args2.drain(1..3);
    let r2 = run(&w2, &args2);
    assert_eq!(r2.code, OK, "{}\n{}", r2.out, r2.err);
    let call = run_call(&w2);
    assert_eq!(value_after(&call, "--on"), None);
    assert!(
        call.iter().any(|a| a == "GCM_INTERACTIVE=never"),
        "{call:?}"
    );
}

#[test]
fn new_agy_on_local_windows_worktree_and_dir() {
    let t = TempDir::new("win-local");
    let home = t.path().join("home");
    std::fs::create_dir_all(home.join(".gemini").join("antigravity-cli")).unwrap();
    std::fs::write(
        home.join(".gemini")
            .join("antigravity-cli")
            .join("jetski_state.pbtxt"),
        "token: ok\n",
    )
    .unwrap();
    let skills = home.join(".gemini").join("config").join("skills");
    std::fs::create_dir_all(skills.join("pjp-pack-docs").join(".agents").join("skills")).unwrap();
    std::fs::create_dir_all(skills.join("pjp-pack-empty")).unwrap();
    let ck = home
        .join("ghq")
        .join("github.com")
        .join("pollenjp")
        .join("claude-skills");
    let ck_str = ck.to_string_lossy().into_owned();
    let brief = t.write("brief.md", "依頼の本文\n");

    let sc = Sc {
        run_addr: "t13".into(),
        child: vec![agy_child_term("working")],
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
    .env("HC_TERMINAL_ID", "t8")
    .env("USERPROFILE", home.to_str().unwrap());

    let w = World { fake, brief, _t: t };
    let r = run(
        &w,
        &[
            "new",
            "--on",
            "local",
            "--cli",
            "agy",
            "--repo",
            "pollenjp/claude-skills",
            "--label",
            "claude-skills: W2-2",
            "--agent",
            "w22",
            "--brief",
            w.brief.to_str().unwrap(),
            "--pack",
            "docs",
        ],
    );
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    let entry = format!(r"{}\.gemini\config\skills\pjp-pack-docs", home.display());
    assert_eq!(add_dirs(&w), [entry]);
    assert!(!has_call(&w, "sh -c"), "{:?}", w.fake.lines());
    assert!(has_call(&w, "for-each-ref"), "{:?}", w.fake.lines());
    let call = run_call(&w);
    assert_eq!(value_after(&call, "--on"), None);
    let pos = call.iter().position(|a| a == "--").unwrap();
    let argv = &call[pos + 1..];
    assert_eq!(&argv[..3], ["pjp", "child", "env"]);
    assert!(
        argv.iter().any(|a| a == "GCM_INTERACTIVE=never"),
        "{argv:?}"
    );
    assert!(argv.iter().any(|a| a == "--dangerously-skip-permissions"));
    assert_eq!(value_after(argv, "-i"), Some("依頼の本文\n"));
}

#[test]
fn parse_env_cmd_handles_unset_set_and_errors() {
    let args: Vec<String> = [
        "-u",
        "HERDR_SOCKET",
        "-u",
        "HERDR_TAB",
        "GIT_CONFIG_COUNT=1",
        "GCM_INTERACTIVE=never",
        "--",
        "agy.exe",
        "--effort",
        "high",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let spec = parse_env_spec(&args).unwrap();
    assert_eq!(spec.unsets, ["HERDR_SOCKET", "HERDR_TAB"]);
    assert_eq!(
        spec.sets,
        [("GIT_CONFIG_COUNT", "1"), ("GCM_INTERACTIVE", "never"),]
    );
    assert_eq!(spec.program, "agy.exe");
    assert_eq!(spec.rest, ["--effort", "high"]);
    assert!(parse_env_cmd(&args).is_ok());

    for bad in [&["-u"][..], &["-u", ""][..], &["K=V"][..], &["--"][..]] {
        let v: Vec<String> = bad.iter().map(|s| (*s).to_owned()).collect();
        assert!(parse_env_spec(&v).is_err(), "{bad:?}");
    }
}
