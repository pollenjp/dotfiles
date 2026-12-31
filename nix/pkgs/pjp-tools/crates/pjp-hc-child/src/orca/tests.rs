//! Orca の形の `pjp mark`・`pjp child` のテスト。`orca` を偽物にする (答えは本物の `--json` の形)。

use pjp_core::exit::{CONFIG, OK};
use pjp_core::process::Output;
use serde_json::{Value, json};

use crate::testutil::{Fake, ok};

fn wrap(result: &Value) -> Output {
    ok(&json!({"ok": true, "result": result}).to_string())
}

/// 偽の orca: 打たれた argv の `orca` の後ろの 2 語 (`worktree set` など) で答える。
fn orca_answer(a: &[String]) -> Output {
    let sub = a.get(1..3).map(|s| s.join(" ")).unwrap_or_default();
    match sub.as_str() {
        "worktree current" => wrap(&json!({"worktree": {
            "id": "r0::/w/hub", "displayName": "TKT-9 ハブ", "path": "/w/hub",
            "identity": {"key": "wt2:local:abc"}, "workspaceStatus": "in-progress", "comment": "",
            "branch": "refs/heads/feat/x"
        }})),
        "worktree list" => wrap(&json!({"worktrees": [
            {"id": "r1::C:/w/main", "path": "C:/w/main", "isMainWorktree": true},
            {"id": "r1::C:/w/child", "path": "C:/w/child", "isMainWorktree": false,
             "workspaceStatus": "in-progress", "comment": "答え待ち: x"}
        ]})),
        "repo list" => wrap(&json!({"repos": [
            {"id": "repo-1", "displayName": "dotfiles",
             "gitRemoteIdentity": {"canonicalKey": "github.com/pollenjp/dotfiles"}}
        ]})),
        "worktree create" => wrap(&json!({
            "worktree": {"id": "repo-1::/w/c1", "path": "/w/c1", "branch": "refs/heads/child-a"},
            "launch": {"outcome": {"handle": "term_child"}, "prompt": {"outcome": "journaled"}}
        })),
        // この会話の端末は、handle の後ろの字の agent で動いている (term_codex など)。term_gone は Orca が知らない
        "terminal show" => match a.last().map(String::as_str) {
            Some("--json") if a.iter().any(|x| x == "term_gone") => Output {
                code: Some(1),
                ..ok(
                    &json!({"ok": false, "error": {"code": "terminal_gone", "message": "gone"}})
                        .to_string(),
                )
            },
            _ => {
                let agent = a[4].trim_start_matches("term_");
                wrap(&json!({"terminal": {"handle": a[4], "agentIdentity": agent}}))
            }
        },
        "orchestration send" => wrap(&json!({"messageId": "msg_1"})),
        "terminal read" => wrap(&json!({"terminal": {"tail": ["l1", "l2"]}})),
        _ => wrap(&json!({})),
    }
}

fn orca_fake() -> Fake {
    Fake::new(orca_answer).env("ORCA_WORKTREE_ID", "r0::/w/hub")
}

fn mark(f: &Fake, args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::mark::main(f, &args, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

fn child(f: &Fake, args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::child::main(f, &args, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn active_only_without_hc_terminal() {
    assert!(super::active(&orca_fake()));
    assert!(!super::active(&orca_fake().env("HC_TERMINAL_ID", "t1")));
    assert!(!super::active(&Fake::new(orca_answer)));
}

#[test]
fn orca_worktree_helpers_extract_handle_ticket_and_child_status() {
    // ORCA_TERMINAL_HANDLE: 未設定・空・空白のみは None、前後の空白は trim
    assert_eq!(super::terminal_handle(&orca_fake()), None);
    assert_eq!(
        super::terminal_handle(&orca_fake().env("ORCA_TERMINAL_HANDLE", "")),
        None
    );
    assert_eq!(
        super::terminal_handle(&orca_fake().env("ORCA_TERMINAL_HANDLE", "   ")),
        None
    );
    assert_eq!(
        super::terminal_handle(&orca_fake().env("ORCA_TERMINAL_HANDLE", " term_abc ")),
        Some("term_abc".to_owned())
    );
    // displayName からチケット ID を抽出し、parentWorktreeId で子 worktree を判定する
    let hub = json!({"id": "r0::/w/hub", "displayName": "ABC-1 ハブ", "parentWorktreeId": null});
    assert_eq!(super::ticket_of_worktree(&hub).as_deref(), Some("ABC-1"));
    assert!(!super::is_child_worktree(&hub));
    let child =
        json!({"id": "r1::/w/c", "displayName": "A: repo: 作業", "parentWorktreeId": "r0::/w/hub"});
    assert_eq!(super::ticket_of_worktree(&child), None);
    assert!(super::is_child_worktree(&child));
    let empty_parent =
        json!({"id": "r0::/w/hub", "displayName": "WRK-ABC-2 調査", "parentWorktreeId": "  "});
    assert_eq!(
        super::ticket_of_worktree(&empty_parent).as_deref(),
        Some("WRK-ABC-2")
    );
    assert!(!super::is_child_worktree(&empty_parent));
}

#[test]
fn orca_child_rules_hub_toml_and_freshness_guard() {
    let f = orca_fake();
    let cfg = f.base().join("config").join("pjp");
    std::fs::create_dir_all(&cfg).unwrap();
    let brief = f.base().join("brief.md");
    std::fs::write(&brief, "Orca 子の依頼\n").unwrap();
    let brief_s = brief.to_str().unwrap();

    // 1. pjp child rules は Orca 会話でも共通に動作する
    let (code, out, err) = child(&f, &["rules", "--path"]);
    assert_eq!(code, OK, "{out}\n{err}");
    assert!(
        out.contains("hub.toml:") && out.contains("child-rules.md:"),
        "{out}"
    );

    // 2. [child.claude].model があれば --effort 単体でも Orca の制約を満たし、max_effort キャップも効く
    std::fs::write(
        cfg.join("hub.toml"),
        "[child]\ndefault_effort = \"high\"\nmax_effort = \"medium\"\n[child.claude]\nmodel = \"claude-sonnet-4-6\"\n",
    )
    .unwrap();
    std::fs::write(cfg.join("child-rules.md"), "- Orca のローカルルール\n").unwrap();

    // 未確認の child-rules.md があると worktree create 前に終了コード 1 で止まる
    let (code, out, err) = child(
        &f,
        &[
            "new",
            "--label",
            "dotfiles: test",
            "--brief",
            brief_s,
            "--repo",
            "id:repo-1",
            "--effort",
            "max",
        ],
    );
    assert_eq!(code, pjp_core::exit::FAILURE, "{out}\n{err}");
    assert!(err.contains("Orca のローカルルール"), "{err}");
    assert!(
        !f.lines().iter().any(|l| l.contains("worktree create")),
        "{:?}",
        f.lines()
    );

    // 再実行は通り、model 補完と max_effort (medium) キャップが効く
    let (code, out, err) = child(
        &f,
        &[
            "new",
            "--label",
            "dotfiles: test",
            "--brief",
            brief_s,
            "--repo",
            "id:repo-1",
            "--effort",
            "max",
        ],
    );
    assert_eq!(code, OK, "{out}\n{err}");
    assert!(err.contains("丸めて起動"), "{err}");
    let create = f
        .lines()
        .into_iter()
        .find(|l| l.contains("worktree create"))
        .unwrap();
    assert!(create.contains("--model claude-sonnet-4-6"), "{create}");
    assert!(create.contains("--effort medium"), "{create}");

    // 3. --no-effort-cap でキャップを外せる
    let (code, out, err) = child(
        &f,
        &[
            "new",
            "--label",
            "dotfiles: test2",
            "--brief",
            brief_s,
            "--repo",
            "id:repo-1",
            "--effort",
            "max",
            "--no-effort-cap",
        ],
    );
    assert_eq!(code, OK, "{out}\n{err}");
    assert!(!err.contains("丸めて起動"), "{err}");
    let create2 = f
        .lines()
        .into_iter()
        .rfind(|l| l.contains("worktree create"))
        .unwrap();
    assert!(create2.contains("--effort max"), "{create2}");

    // 4. model 未設定かつ --effort 未指定で hub.toml に default_effort だけある場合は note を出してエラーにしない
    std::fs::write(
        cfg.join("hub.toml"),
        "[child]\ndefault_effort = \"medium\"\n",
    )
    .unwrap();
    let (code, out, err) = child(
        &f,
        &[
            "new",
            "--label",
            "dotfiles: test3",
            "--brief",
            brief_s,
            "--repo",
            "id:repo-1",
        ],
    );
    assert_eq!(code, OK, "{out}\n{err}");
    assert!(
        err.contains("Orca では --model と組むため適用しません"),
        "{err}"
    );
    let create3 = f
        .lines()
        .into_iter()
        .rfind(|l| l.contains("worktree create"))
        .unwrap();
    assert!(!create3.contains("--effort"), "{create3}");
}

#[test]
fn mark_name_asking_answered() {
    let f = orca_fake();
    assert_eq!(mark(&f, &["name", "TKT-1 設計"]).0, OK);
    assert_eq!(mark(&f, &["asking", "A か B か"]).0, OK);
    assert_eq!(mark(&f, &["answered"]).0, OK);
    let lines = f.lines();
    assert_eq!(
        lines[0],
        "/fake/bin/orca worktree set --worktree active --display-name TKT-1 設計 --json"
    );
    assert_eq!(
        lines[1],
        "/fake/bin/orca worktree set --worktree active --comment 答え待ち: A か B か --json"
    );
    assert_eq!(
        lines[2],
        "/fake/bin/orca worktree set --worktree active --comment  --json"
    );
}

#[test]
fn mark_finished_unfinished_active() {
    let f = orca_fake();
    assert_eq!(mark(&f, &["finished"]).0, OK);
    assert_eq!(mark(&f, &["unfinished"]).0, OK);
    let lines = f.lines();
    assert_eq!(
        lines[0],
        "/fake/bin/orca worktree set --worktree active --workspace-status completed --comment  --json"
    );
    assert_eq!(
        lines[1],
        "/fake/bin/orca worktree set --worktree active --workspace-status in-progress --json"
    );
}

#[test]
fn mark_checkout_matches_windows_path_forms() {
    // Orca は C:/… で持ち、pjp ticket は C:\… で渡す
    let f = orca_fake().windows(true);
    let (code, _, _) = mark(&f, &["finished", "--checkout", "c:\\W\\Child\\"]);
    assert_eq!(code, OK);
    let lines = f.lines();
    assert!(lines[0].contains("orca.exe worktree list"), "{lines:?}");
    assert!(
        lines[1].contains("worktree set --worktree id:r1::C:/w/child --workspace-status completed"),
        "{lines:?}"
    );
}

#[test]
fn mark_checkout_skips_main_worktree_and_unknown() {
    let f = orca_fake();
    let (code, out, _) = mark(&f, &["finished", "--checkout", "C:/w/main"]);
    assert_eq!(code, OK);
    assert!(out.contains("本体の checkout"), "{out}");
    let (code, out, _) = mark(&f, &["finished", "--checkout", "/nowhere"]);
    assert_eq!(code, OK);
    assert!(out.contains("Orca の worktree が無い"), "{out}");
    assert!(f.lines().iter().all(|l| !l.contains("worktree set")));
}

#[test]
fn mark_show_reads_orca_and_rejects_terminal() {
    let f = orca_fake();
    let (code, out, _) = mark(&f, &["show"]);
    assert_eq!(code, OK);
    assert!(
        out.contains("TKT-9 ハブ") && out.contains("in-progress"),
        "{out}"
    );
    let (code, _, _) = mark(&f, &["asking", "x", "--terminal", "t1"]);
    assert_eq!(code, CONFIG);
}

#[test]
fn mark_without_orca_binary_is_config_error() {
    let f = orca_fake().without("orca");
    assert_eq!(mark(&f, &["answered"]).0, CONFIG);
}

#[test]
fn mark_does_not_use_orca_inside_hc() {
    // hc の端末の中は今までどおり (hc を打つ。orca は打たない)
    let f = orca_fake().env("HC_TERMINAL_ID", "t1");
    let _ = mark(&f, &["answered"]);
    assert!(
        f.lines().iter().all(|l| !l.contains("orca")),
        "{:?}",
        f.lines()
    );
}

fn brief(f: &Fake, body: &str) -> String {
    f.base()
        .join("brief.md")
        .tap(|p| std::fs::write(p, body).unwrap())
        .to_string_lossy()
        .into_owned()
}

trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl Tap for std::path::PathBuf {}

#[test]
fn child_new_local() {
    let f = orca_fake();
    let b = brief(&f, "やること");
    let (code, out, err) = child(
        &f,
        &[
            "new",
            "--label",
            "dotfiles: 直す",
            "--brief",
            &b,
            "--repo",
            "pollenjp/dotfiles",
            "--model",
            "m1",
            "--effort",
            "high",
        ],
    );
    assert_eq!(code, OK, "{err}");
    let lines = f.lines();
    let create = lines
        .iter()
        .find(|l| l.contains("worktree create"))
        .unwrap();
    assert!(
        create.contains(
            "--name child-a --repo id:repo-1 --parent-worktree active --agent claude --prompt"
        ),
        "{create}"
    );
    assert!(
        create.contains(&format!("{b} を読んで、そのとおりに進める")),
        "{create}"
    );
    assert!(create.contains("--model m1 --effort high"), "{create}");
    assert!(!create.contains("--environment"), "{create}");
    let send = lines
        .iter()
        .find(|l| l.contains("orchestration send"))
        .unwrap();
    assert!(
        send.contains("--to term_child --type dispatch --subject A: 報告の宛先 --body-file"),
        "{send}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("--display-name A: dotfiles: 直す")),
        "{lines:?}"
    );
    assert!(
        out.contains("worktree: repo-1::/w/c1")
            && out.contains("handle: term_child")
            && out.contains("mail: msg_1"),
        "{out}"
    );
    // 控え
    let (code, out, _) = child(&f, &["ls", "--ticket", "TKT-9"]);
    assert_eq!(code, OK);
    assert!(
        out.contains("A  A: dotfiles: 直す  handle term_child  mail msg_1  worktree repo-1::/w/c1"),
        "{out}"
    );
}

#[test]
fn child_new_environment_passes_brief_text_and_identity() {
    let f = orca_fake();
    let b = brief(&f, "中身を渡す");
    let (code, _, err) = child(
        &f,
        &[
            "new",
            "--label",
            "x: y",
            "--brief",
            &b,
            "--repo",
            "id:r9",
            "--environment",
            "srv",
        ],
    );
    assert_eq!(code, OK, "{err}");
    let lines = f.lines();
    let create = lines
        .iter()
        .find(|l| l.contains("worktree create"))
        .unwrap();
    assert!(create.contains("--environment srv --repo id:r9 --parent-worktree identity:wt2:local:abc --parent-environment local"), "{create}");
    assert!(create.contains("--prompt 中身を渡す"), "{create}");
    let send = lines
        .iter()
        .find(|l| l.contains("orchestration send"))
        .unwrap();
    assert!(send.contains("--on srv"), "{send}");
}

/// `pjp child new` (依頼と repo は決まったもの) を打ち、(終了コード, `orca worktree create` の行, stdout, stderr) を返す。
fn new_child(f: &Fake, extra: &[&str]) -> (u8, Option<String>, String, String) {
    let b = brief(f, "やること");
    let mut args = vec![
        "new",
        "--label",
        "dotfiles: 直す",
        "--brief",
        &b,
        "--repo",
        "id:repo-1",
    ];
    args.extend(extra);
    let (code, out, err) = child(f, &args);
    let create = f
        .lines()
        .into_iter()
        .rfind(|l| l.contains("worktree create"));
    (code, create, out, err)
}

/// hub.toml を書く。
fn hub_toml(f: &Fake, text: &str) {
    let cfg = f.base().join("config").join("pjp");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(cfg.join("hub.toml"), text).unwrap();
}

/// 控えの最後の子の (cli, model, effort)。
fn last_row(f: &Fake) -> (String, String, String) {
    let dir = f.base().join("state").join("pjp").join("children");
    let rows = crate::ledger::Ledger::open(&dir, "TKT-9")
        .unwrap()
        .rows()
        .unwrap();
    let r = rows.last().unwrap();
    (r.cli.clone(), r.model.clone(), r.effort.clone())
}

#[test]
fn child_new_launches_each_cli_with_its_orca_agent() {
    for (cli, agent, ls) in [
        ("claude", "claude", ""),
        ("agy", "antigravity", "  cli agy"),
        ("codex", "codex", "  cli codex"),
    ] {
        let f = orca_fake();
        let (code, create, out, err) =
            new_child(&f, &["--cli", cli, "--model", "m1", "--effort", "medium"]);
        assert_eq!((code, err.as_str()), (OK, ""), "{cli}");
        let create = create.unwrap();
        assert!(
            create.contains(&format!("--agent {agent} --prompt ")),
            "{create}"
        );
        assert!(create.contains("--model m1 --effort medium"), "{create}");
        assert!(
            out.contains(&format!("  CLI: {cli} (--cli から)\n  model: m1 (--model から)\n  effort: medium (--effort から)\n")),
            "{out}"
        );
        assert_eq!(last_row(&f), (cli.into(), "m1".into(), "medium".into()));
        // 一覧にも CLI が出る (claude は既定なので出さない)
        let (_, out, _) = child(&f, &["ls"]);
        let want = format!("worktree repo-1::/w/c1{ls}  Orca に worktree が無い");
        assert!(out.contains(&want), "{want}\n{out}");
    }
}

#[test]
fn child_new_without_cli_follows_hub_toml_then_the_parent() {
    // hub.toml の default_cli → この会話の端末の agent → claude
    for (handle, hub, want, why) in [
        (
            Some("term_antigravity"),
            "",
            "antigravity",
            "agy (親の端末が Antigravity のため既定)",
        ),
        (
            Some("term_codex"),
            "",
            "codex",
            "codex (親の端末が Codex のため既定)",
        ),
        (Some("term_claude"), "", "claude", "claude (既定)"),
        (Some("term_cursor"), "", "claude", "claude (既定)"),
        (None, "", "claude", "claude (既定)"),
        (
            Some("term_antigravity"),
            "default_cli = \"codex\"\n",
            "codex",
            "codex (hub.toml の [child].default_cli から)",
        ),
        (
            Some("term_antigravity"),
            "default_cli = \"inherit\"\n",
            "antigravity",
            "agy (親の端末が Antigravity のため既定)",
        ),
    ] {
        let f = orca_fake();
        let f = match handle {
            Some(h) => f.env("ORCA_TERMINAL_HANDLE", h),
            None => f,
        };
        hub_toml(&f, &format!("[child]\n{hub}"));
        let (code, create, out, err) = new_child(&f, &[]);
        assert_eq!((code, err.as_str()), (OK, ""), "{handle:?} {hub}");
        let create = create.unwrap();
        assert!(create.contains(&format!("--agent {want} ")), "{create}");
        assert!(out.contains(&format!("  CLI: {why}\n")), "{out}");
        // --dry-run も同じ CLI を出し、何も立てない
        let made = f
            .lines()
            .iter()
            .filter(|l| l.contains("worktree create"))
            .count();
        let (code, _, out, _) = new_child(&f, &["--dry-run"]);
        assert_eq!(code, OK);
        assert!(out.contains(&format!("  CLI: {why}\n")), "{out}");
        assert_eq!(
            f.lines()
                .iter()
                .filter(|l| l.contains("worktree create"))
                .count(),
            made
        );
    }
    // 端末を読めなければ、そう知らせて claude
    let f = orca_fake().env("ORCA_TERMINAL_HANDLE", "term_gone");
    let (code, create, _, err) = new_child(&f, &[]);
    assert_eq!(code, OK, "{err}");
    assert!(create.unwrap().contains("--agent claude "));
    assert!(err.contains("note: 親の端末の agent が分からない"), "{err}");
}

#[test]
fn child_new_reads_the_hub_toml_section_of_the_chosen_cli() {
    let f = orca_fake().env("ORCA_TERMINAL_HANDLE", "term_antigravity");
    hub_toml(
        &f,
        "[child]\ndefault_effort = \"high\"\n[child.claude]\nmodel = \"claude-m\"\n\
         [child.agy]\nmodel = \"agy-m\"\ndefault_effort = \"medium\"\nmax_effort = \"low\"\n\
         [child.codex]\nmodel = \"codex-m\"\nmax_effort = \"medium\"\n",
    );
    for (extra, agent, launch, capped) in [
        // 親と同じ agy: [child.agy] の model・既定の effort・上限
        (&[][..], "antigravity", "--model agy-m --effort low", true),
        (
            &["--cli", "codex"][..],
            "codex",
            "--model codex-m --effort medium",
            true,
        ),
        (
            &["--cli", "claude"][..],
            "claude",
            "--model claude-m --effort high",
            false,
        ),
        (
            &["--no-effort-cap"][..],
            "antigravity",
            "--model agy-m --effort medium",
            false,
        ),
    ] {
        let (code, create, _, err) = new_child(&f, extra);
        assert_eq!(code, OK, "{extra:?}: {err}");
        let create = create.unwrap();
        assert!(create.contains(&format!("--agent {agent} ")), "{create}");
        assert!(create.contains(launch), "{create}");
        assert_eq!(err.contains("丸めて起動"), capped, "{extra:?}: {err}");
    }
    // model の無い CLI の --effort は、その CLI の節を案内して断る
    let f = orca_fake();
    let (code, create, _, err) = new_child(&f, &["--cli", "codex", "--effort", "high"]);
    assert_eq!((code, create), (CONFIG, None));
    assert!(err.contains("[child.codex].model を設定する"), "{err}");
}

#[test]
fn child_new_fits_the_effort_to_what_orca_accepts() {
    // (CLI, model, --effort, 渡す引数, 控えの effort, note)
    for (cli, model, effort, launch, kept, note) in [
        ("claude", "m1", "max", "--model m1 --effort max", "max", ""),
        (
            "codex",
            "m1",
            "max",
            "--model m1 --effort xhigh",
            "xhigh",
            "effort max が無い",
        ),
        (
            "codex",
            "m1",
            "xhigh",
            "--model m1 --effort xhigh",
            "xhigh",
            "",
        ),
        (
            "agy",
            "fam-high",
            "high",
            "--model fam-high --effort high",
            "high",
            "",
        ),
        // Orca は agy の --effort に xhigh を受けない: 名前に水準があれば名前だけ、無ければ high
        (
            "agy",
            "fam-xhigh",
            "xhigh",
            "--model fam-xhigh",
            "xhigh",
            "",
        ),
        (
            "agy",
            "fam",
            "xhigh",
            "--model fam --effort high",
            "high",
            "--effort に xhigh を受けない",
        ),
        (
            "agy",
            "famxhigh",
            "xhigh",
            "--model famxhigh --effort high",
            "high",
            "--effort に xhigh を受けない",
        ),
        (
            "agy",
            "fam",
            "max",
            "--model fam --effort high",
            "high",
            "effort max を持つモデルが無い",
        ),
        // max は hc の子と同じに xhigh へ丸めてから、同じ決まりで渡す
        (
            "agy",
            "fam-xhigh",
            "max",
            "--model fam-xhigh",
            "xhigh",
            "effort max を持つモデルが無い",
        ),
    ] {
        let f = orca_fake();
        let (code, create, _, err) =
            new_child(&f, &["--cli", cli, "--model", model, "--effort", effort]);
        let what = format!("{cli} {model} {effort}: {err}");
        assert_eq!(code, OK, "{what}");
        let create = create.unwrap();
        assert!(
            create.ends_with(&format!("{launch} --json")),
            "{what}\n{create}"
        );
        assert_eq!(last_row(&f).2, kept, "{what}");
        if note.is_empty() {
            assert_eq!(err, "", "{what}");
        } else {
            assert!(err.contains(note), "{what}");
        }
    }
}

#[test]
fn child_new_level_fits_what_orca_accepts() {
    // (hub.toml, 渡す引数, orca に渡る引数, 控えの model と effort)
    for (hub, extra, launch, kept) in [
        (
            "",
            &["--cli", "claude", "--level", "L4"][..],
            "--model claude-fable-5-2 --effort max",
            ("claude-fable-5-2", "max"),
        ),
        (
            "",
            &["--cli", "codex", "--level", "1"],
            "--model gpt-6.2-sol --effort medium",
            ("gpt-6.2-sol", "medium"),
        ),
        // Orca は agy の --effort に xhigh を受けないので、名前だけで渡す
        (
            "",
            &["--cli", "agy", "--level", "L3"],
            "--model gemini-4-neon-xhigh",
            ("gemini-4-neon-xhigh", "xhigh"),
        ),
        // 上限で下がったら、名前も同じ水準に
        (
            "[child]\nmax_effort = \"high\"\n",
            &["--cli", "agy", "--level", "L3"],
            "--model gemini-4-neon-high --effort high",
            ("gemini-4-neon-high", "high"),
        ),
        // hub.toml の既定より先
        (
            "[child.claude]\nmodel = \"claude-m\"\ndefault_effort = \"low\"\n",
            &["--level", "L2"],
            "--model claude-opus-5-6 --effort high",
            ("claude-opus-5-6", "high"),
        ),
    ] {
        let f = orca_fake();
        hub_toml(&f, hub);
        let (code, create, out, err) = new_child(&f, extra);
        assert_eq!(code, OK, "{extra:?}: {err}");
        let create = create.unwrap();
        assert!(
            create.ends_with(&format!("{launch} --json")),
            "{extra:?}\n{create}"
        );
        let (_, model, effort) = last_row(&f);
        assert_eq!((model.as_str(), effort.as_str()), kept, "{extra:?}");
        assert!(
            out.contains("  性能レベル: L") && out.contains(" (対応表で"),
            "{out}"
        );
    }
    let f = orca_fake();
    for extra in [
        &["--level", "L2", "--model", "m1"][..],
        &["--level", "L2", "--effort", "high"],
        &["--level", "L9"],
    ] {
        let (code, create, _, err) = new_child(&f, extra);
        assert_eq!((code, create), (CONFIG, None), "{extra:?}: {err}");
        assert!(err.contains("--level"), "{extra:?}: {err}");
    }
}

#[test]
fn child_new_rejects_bad_combinations() {
    let f = orca_fake();
    let b = brief(&f, "x");
    let base = ["new", "--label", "a: b", "--brief", &b];
    let with = |extra: &[&str]| {
        let mut v: Vec<&str> = base.to_vec();
        v.extend(extra);
        child(&f, &v).0
    };
    assert_eq!(with(&[]), CONFIG, "--repo が無い");
    assert_eq!(
        with(&["--repo", "id:r", "--effort", "high"]),
        CONFIG,
        "--effort だけ"
    );
    assert_eq!(with(&["--repo", "id:r", "--cli", "cursor"]), CONFIG);
    assert_eq!(with(&["--repo", "id:r", "--chrome"]), CONFIG);
    assert_eq!(child(&f, &["cleanup", "A"]).0, CONFIG);
    assert!(f.lines().iter().all(|l| !l.contains("worktree create")));
}

#[test]
fn child_send_and_read() {
    let f = orca_fake();
    let b = brief(&f, "x");
    child(
        &f,
        &["new", "--label", "a: b", "--brief", &b, "--repo", "id:r"],
    );
    let (code, _, err) = child(&f, &["send", "a", "追加の頼み", "--ticket", "TKT-9"]);
    assert_eq!(code, OK, "{err}");
    assert!(
        f.lines()
            .iter()
            .any(|l| l.contains("--to term_child --type dispatch --subject A: 頼み足し")),
        "{:?}",
        f.lines()
    );
    let (code, out, _) = child(&f, &["read", "A"]);
    assert_eq!(code, OK);
    assert_eq!(out, "l1\nl2\n");
}

/// rm-worktree の偽物: 今の worktree は `C:/w/child` (main の worktree なら `main` を true)。`dirty` は git status の答え。
fn rm_fake(main: bool, dirty: &'static str) -> Fake {
    Fake::new(move |a: &[String]| {
        if a.first().map(String::as_str) == Some("git") {
            return match a.get(3).map(String::as_str) {
                Some("status") => ok(dirty),
                Some("rev-list") => ok("2\n"),
                _ => ok(""),
            };
        }
        let sub = a.get(1..3).map(|s| s.join(" ")).unwrap_or_default();
        match sub.as_str() {
            "worktree current" => wrap(&json!({"worktree": {
                "id": "r1::C:/w/child", "path": "C:/w/child", "displayName": "子の作業",
                "branch": "refs/heads/feat/x", "isMainWorktree": main, "repoId": "r1", "hostId": "local"
            }})),
            "worktree list" => wrap(&json!({"worktrees": [
                {"id": "r2::C:/w/other", "path": "C:/w/other", "isMainWorktree": true, "repoId": "r2", "hostId": "local"},
                {"id": "r1::C:/w/main", "path": "C:/w/main", "isMainWorktree": true, "repoId": "r1", "hostId": "local"},
                {"id": "r1::C:/w/child", "path": "C:/w/child", "isMainWorktree": main, "repoId": "r1", "hostId": "local"}
            ]})),
            "terminal list" => wrap(&json!({"terminals": [
                {"handle": "term_self", "title": "pwsh"},
                {"handle": "term_agent", "title": "claude", "agentIdentity": "claude"}
            ]})),
            "terminal create" => wrap(&json!({"terminal": {"handle": "term_rm"}})),
            _ => wrap(&json!({})),
        }
    })
    .env("ORCA_WORKTREE_ID", "r1::C:/w/child")
    .env("ORCA_TERMINAL_HANDLE", "term_self")
}

fn creates(f: &Fake) -> Vec<Vec<String>> {
    f.calls()
        .into_iter()
        .filter(|c| {
            c.get(1..3)
                .is_some_and(|s| s.join(" ") == "terminal create")
        })
        .collect()
}

#[test]
fn rm_worktree_empty_enter_creates_rm_terminal_in_main() {
    let f = rm_fake(false, "").windows(true).line("\r\n");
    let (code, out, err) = child(&f, &["rm-worktree"]);
    assert_eq!(code, OK, "{err}");
    assert!(out.contains("消す worktree: 子の作業"), "{out}");
    assert!(out.contains("branch feat/x"), "{out}");
    assert!(out.contains("どの remote にも無い commit が 2 個"), "{out}");
    assert!(
        out.contains("claude (claude)") && !out.contains("  pwsh"),
        "{out}"
    );
    assert!(
        out.contains("消すなら Enter (ほかを打って Enter か Ctrl+C で止める): "),
        "{out}"
    );
    let c = creates(&f);
    assert_eq!(c.len(), 1, "{:?}", f.lines());
    let c = &c[0];
    let at = |k: &str| c.iter().position(|a| a == k).map(|i| c[i + 1].as_str());
    assert_eq!(at("--worktree"), Some("id:r1::C:/w/main"));
    assert_eq!(
        at("--command"),
        Some("orca worktree rm --worktree 'id:r1::C:/w/child' --delete-branch; if ($?) { exit }")
    );
    assert_eq!(at("--shell"), Some("pwsh.exe"));
    assert!(c.iter().any(|a| a == "--focus"));
}

#[test]
fn rm_worktree_not_windows_has_no_shell() {
    let f = rm_fake(false, "").line("\n");
    assert_eq!(child(&f, &["rm-worktree"]).0, OK);
    let c = creates(&f);
    assert_eq!(c.len(), 1);
    let c = &c[0];
    let at = |k: &str| c.iter().position(|a| a == k).map(|i| c[i + 1].as_str());
    assert_eq!(
        at("--command"),
        Some("orca worktree rm --worktree 'id:r1::C:/w/child' --delete-branch && exit")
    );
    assert!(!c.iter().any(|a| a == "--shell"), "{c:?}");
}

#[test]
fn rm_worktree_stops_on_input_or_eof() {
    for answer in [
        Some("y\n"),
        Some("yes\n"),
        Some("yes\r\n"),
        Some("n\n"),
        Some("no\n"),
        Some("x\n"),
        None,
    ] {
        let f = rm_fake(false, "");
        let f = match answer {
            Some(a) => f.line(a),
            None => f,
        };
        let (code, out, _) = child(&f, &["rm-worktree"]);
        assert_eq!(code, OK);
        assert!(out.contains("止めた"), "{answer:?}: {out}");
        assert!(creates(&f).is_empty(), "{answer:?}");
    }
}

#[test]
fn rm_worktree_refuses_dirty() {
    let f = rm_fake(false, " M a.txt\n?? b.txt\n").line("\n");
    let (code, out, _) = child(&f, &["rm-worktree"]);
    assert_eq!(code, pjp_core::exit::FAILURE);
    assert!(out.contains("2 件") && out.contains("?? b.txt"), "{out}");
    assert!(creates(&f).is_empty());
}

#[test]
fn rm_worktree_refuses_main_and_outside_orca() {
    let f = rm_fake(true, "").line("\n");
    assert_eq!(child(&f, &["rm-worktree"]).0, CONFIG);
    assert!(creates(&f).is_empty());
    let f = Fake::new(orca_answer).line("\n");
    assert_eq!(child(&f, &["rm-worktree"]).0, CONFIG);
    assert!(f.calls().is_empty());
    let f = rm_fake(false, "");
    assert_eq!(child(&f, &["rm-worktree", "extra"]).0, CONFIG);
}

#[test]
fn rm_worktree_dry_run_does_not_ask() {
    let f = rm_fake(false, "").line("\n");
    let (code, out, _) = child(&f, &["rm-worktree", "--dry-run"]);
    assert_eq!(code, OK);
    assert!(
        out.contains("(--dry-run)") && out.contains("id:r1::C:/w/main"),
        "{out}"
    );
    assert!(creates(&f).is_empty());
}

#[test]
fn try_json_surfaces_terminal_send_refused_reason_on_nonzero_exit() {
    let f = Fake::new(|_| Output {
        code: Some(1),
        stdout: json!({
            "ok": true,
            "result": {
                "send": {
                    "handle": "term_1",
                    "accepted": false,
                    "bytesWritten": 0,
                    "refusedReason": "permission"
                }
            }
        })
        .to_string(),
        stderr: String::new(),
        timed_out: false,
    });
    let orca = super::Orca::new(&f).unwrap();
    let err = orca
        .try_json(&["terminal", "send", "--terminal", "term_1", "--enter"])
        .unwrap_err();
    assert!(
        err.message().contains("が断った (permission)"),
        "{}",
        err.message()
    );
}
