//! 性能レベル (`--level`) だけで子を立てる・立て直すときの、model と effort の決め方のテスト。Orca の子は `orca/tests.rs`。

use pjp_core::exit::{CONFIG, OK};

use super::rules::{assert_nothing_made, write_cfg};
use super::{Sc, World, child_term, ledger_rows, new_args, run, value_after, world};

/// 最後に立てた子に渡した (model, effort)。
fn launched(w: &World) -> (String, String) {
    let call = w
        .fake
        .calls()
        .into_iter()
        .rfind(|c| c.starts_with(&["hc".to_owned(), "run".to_owned()]))
        .expect("子を立てている");
    let models = call.iter().filter(|a| *a == "--model").count();
    assert_eq!(models, 1, "--model は 1 つ: {call:?}");
    let codex = |a: &String| {
        let v = a.strip_prefix("model_reasoning_effort=\"")?;
        Some(v.strip_suffix('"')?.to_owned())
    };
    let effort = call
        .iter()
        .find_map(codex)
        .or_else(|| value_after(&call, "--effort").map(str::to_owned));
    let model = value_after(&call, "--model").unwrap().to_owned();
    (model, effort.unwrap())
}

fn pair(model: &str, effort: &str) -> (String, String) {
    (model.to_owned(), effort.to_owned())
}

#[test]
fn new_level_picks_the_column_of_the_cli() {
    for (arg, label, cli, model, effort) in [
        ("L1", "L1 (light)", "claude", "claude-opus-5-6", "medium"),
        ("L1", "L1 (light)", "agy", "gemini-helium-high", "high"),
        ("L1", "L1 (light)", "codex", "gpt-6.2-sol", "medium"),
        ("2", "L2 (standard)", "claude", "claude-opus-5-6", "high"),
        ("2", "L2 (standard)", "agy", "gemini-4-neon-high", "high"),
        ("2", "L2 (standard)", "codex", "gpt-6.3-astra", "medium"),
        ("l3", "L3 (deep)", "claude", "claude-opus-5-6", "max"),
        ("l3", "L3 (deep)", "agy", "gemini-4-neon-xhigh", "xhigh"),
        ("l3", "L3 (deep)", "codex", "gpt-6.3-astra", "high"),
        ("L4", "L4 (top)", "claude", "claude-fable-5-2", "max"),
        ("L4", "L4 (top)", "agy", "gemini-4-carbon-high", "high"),
        ("L4", "L4 (top)", "codex", "gpt-6.3-astra", "xhigh"),
    ] {
        let w = world(Sc::default());
        let args = ["--cli", cli, "--level", arg];
        let dry = run(&w, &new_args(&w, &[&args[..], &["--dry-run"]].concat()));
        assert_eq!(dry.code, OK, "{}\n{}", dry.out, dry.err);
        assert_nothing_made(&w);
        let r = run(&w, &new_args(&w, &args));
        assert_eq!(r.code, OK, "{args:?}: {}\n{}", r.out, r.err);
        assert!(!r.err.contains("note:"), "{args:?}: {}", r.err);
        assert_eq!(launched(&w), pair(model, effort), "{args:?}");
        let row = &ledger_rows(&w, "ABC-681")[0];
        assert_eq!((row.model.as_str(), row.effort.as_str()), (model, effort));
        // 何で決めたかを、立てる前 (--dry-run) も立てた後も出す
        for out in [&dry.out, &r.out] {
            for want in [
                format!("  性能レベル: {label} (--level から)\n"),
                format!("  model: {model} (対応表で引いた)\n"),
            ] {
                assert!(out.contains(&want), "{args:?}: {want}{out}");
            }
        }
        assert!(
            dry.out
                .contains(&format!("  effort: {effort} (対応表で引いた)\n")),
            "{}",
            dry.out
        );
        let note = r.out.lines().find(|l| l.contains("note 用:")).unwrap();
        assert!(
            note.contains(&format!("・{label}・effort {effort}")),
            "{note}"
        );
    }
}

#[test]
fn level_beats_the_hub_defaults_and_obeys_the_cap() {
    const CAP: &str = "を超えるため";
    for (hub, extra, want, capped) in [
        // hub.toml の既定の model・effort より先
        (
            "[child.agy]\nmodel = \"gemini-3-pro\"\ndefault_effort = \"low\"\n",
            &["--cli", "agy", "--level", "L3"][..],
            pair("gemini-4-neon-xhigh", "xhigh"),
            false,
        ),
        // 上限は効く。名前に effort を含む model は、名前も同じ水準になる
        (
            "[child]\nmax_effort = \"high\"\n",
            &["--cli", "agy", "--level", "L3"],
            pair("gemini-4-neon-high", "high"),
            true,
        ),
        (
            "[child]\nmax_effort = \"medium\"\n",
            &["--cli", "agy", "--level", "L4"],
            pair("gemini-4-carbon-medium", "medium"),
            true,
        ),
        (
            "[child]\nmax_effort = \"medium\"\n",
            &["--cli", "agy", "--level", "L1"],
            pair("gemini-helium-medium", "medium"),
            true,
        ),
        (
            "[child]\nmax_effort = \"high\"\n[child.agy]\nmax_effort = \"xhigh\"\n",
            &["--cli", "agy", "--level", "L3"],
            pair("gemini-4-neon-xhigh", "xhigh"),
            false,
        ),
        (
            "[child]\nmax_effort = \"high\"\n",
            &["--cli", "agy", "--level", "L3", "--no-effort-cap"],
            pair("gemini-4-neon-xhigh", "xhigh"),
            false,
        ),
        // 名前に effort を含まない CLI は、effort だけ
        (
            "[child]\nmax_effort = \"xhigh\"\n",
            &["--cli", "claude", "--level", "L3"],
            pair("claude-opus-5-6", "xhigh"),
            true,
        ),
        (
            "[child.codex]\nmax_effort = \"low\"\n",
            &["--cli", "codex", "--level", "L4"],
            pair("gpt-6.3-astra", "low"),
            true,
        ),
    ] {
        let w = world(Sc::default());
        write_cfg(&w, "hub.toml", hub);
        let r = run(&w, &new_args(&w, extra));
        assert_eq!(r.code, OK, "{hub}{extra:?}: {}\n{}", r.out, r.err);
        assert_eq!(launched(&w), want, "{hub}{extra:?}");
        assert_eq!(r.err.contains(CAP), capped, "{hub}{extra:?}: {}", r.err);
        let row = &ledger_rows(&w, "ABC-681")[0];
        assert_eq!(pair(&row.model, &row.effort), want, "控えも同じ組");
        assert!(
            r.out.contains(&format!("  model: {} (対応表で", want.0)),
            "{}",
            r.out
        );
    }
}

#[test]
fn level_uses_the_override_of_this_machine() {
    let w = world(Sc::default());
    write_cfg(
        &w,
        "hub.toml",
        "[levels.L3]\nclaude = { model = \"claude-sonnet-5-6\", effort = \"xhigh\" }\n",
    );
    let r = run(&w, &new_args(&w, &["--level", "L3"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(launched(&w), pair("claude-sonnet-5-6", "xhigh"));
    assert!(
        r.out.contains(
            "  model: claude-sonnet-5-6 (対応表で引いた。hub.toml の [levels.L3].claude)\n"
        ),
        "{}",
        r.out
    );
}

#[test]
fn level_does_not_mix_with_model_or_effort() {
    for (extra, want) in [
        (
            &["--level", "L3", "--model", "claude-opus-5-6"][..],
            "--level と --model",
        ),
        (&["--level", "L3", "--effort", "max"], "--level と --effort"),
        (&["--level", "L5"], "L1・L2・L3・L4"),
        (&["--level", "high"], "L1・L2・L3・L4"),
    ] {
        let w = world(Sc {
            child: vec![child_term("idle", true)],
            ..Sc::default()
        });
        let r = run(&w, &new_args(&w, extra));
        assert_eq!(r.code, CONFIG, "{extra:?}: {}", r.err);
        assert!(r.err.contains(want), "{extra:?}: {want}: {}", r.err);
        assert_nothing_made(&w);

        let r = run(&w, &new_args(&w, &[]));
        assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
        let before = w.fake.lines().len();
        let r = run(&w, &[&["restart", "A"], extra].concat());
        assert_eq!(r.code, CONFIG, "{extra:?}: {}", r.err);
        assert!(r.err.contains(want), "{extra:?}: {want}: {}", r.err);
        assert!(
            !w.fake.lines()[before..]
                .iter()
                .any(|l| l.contains("hc kill") || l.contains("hc run")),
            "前の端末に触らない: {:#?}",
            &w.fake.lines()[before..]
        );
    }
}

#[test]
fn restart_level_replaces_model_and_effort() {
    let w = world(Sc {
        child: vec![child_term("idle", true)],
        ..Sc::default()
    });
    let r = run(&w, &new_args(&w, &["--level", "L2"]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);

    // 何も渡さなければ、前の起動の組のまま
    let r = run(&w, &["restart", "A"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(launched(&w), pair("claude-opus-5-6", "high"));

    // レベルを上げる
    let r = run(&w, &["restart", "A", "--level", "L4"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(launched(&w), pair("claude-fable-5-2", "max"));
    assert!(
        r.out
            .contains("L4 (top)、effort max、model claude-fable-5-2"),
        "{}",
        r.out
    );

    // CLI も替えるなら、新しい CLI の列から。前の CLI の model の話は出さない
    write_cfg(
        &w,
        "hub.toml",
        "[child.agy]\nmodel = \"gemini-3-pro\"\nmax_effort = \"high\"\n",
    );
    let r = run(&w, &["restart", "A", "--cli", "agy", "--level", "3"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(launched(&w), pair("gemini-4-neon-high", "high"));
    assert!(!r.err.contains("引き継"), "{}", r.err);
    let row = &ledger_rows(&w, "ABC-681")[0];
    assert_eq!(
        (row.cli.as_str(), row.model.as_str(), row.effort.as_str()),
        ("agy", "gemini-4-neon-high", "high")
    );
}
