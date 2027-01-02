//! `pjp hub panel open` の結合のテスト。本物の pjp-hub を、`pjp hub init` で作ったハブの worktree で打つ。hc・herdr-app・pwsh は
//! 打たれた引数を控えて決めた答えを返す shell script にする (手元の hc の session と herdr-app の窓に触らない)。shell script を
//! 道具として起こすので Unix だけ (中身の振る舞いは src/panel.rs の単体のテストが Windows でも見る)。

#![cfg(unix)]

mod common;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{Sandbox, stderr, stdout};

const HC: &str = r#"#!/bin/sh
printf '%s\n' "hc $*" >> "$PANEL_LOG"
case "$1" in
  get) printf '%s\n' '{"address":"t9","labels":{"pjp.role":"hub"}}' ;;
  label) printf '%s\n' '{}' ;;
  connect)
    while read -r _line; do :; done
    printf '%s\n' '{"id":1,"jsonrpc":"2.0","result":{"version":2,"value":{"spaces":[{"id":"sp1","name":"","tabs":[{"id":"tb1","name":"","root":{"type":"row","id":"tb1","children":[{"type":"block","id":"pterm","content":{"terminal":"t9"}}]}}]}]}}}' ;;
  *) echo "unknown: $*" >&2; exit 1 ;;
esac
"#;

const HERDR_APP: &str = r#"#!/bin/sh
printf '%s\n' "herdr-app $*" >> "$PANEL_LOG"
case "$1" in
  ls) printf '%s\n' '{"spaces":[{"id":"sp1","name":"ABC-1 試し","tabs":[{"id":"tb1","terminals":[{"terminal":"t9","pane":"pterm"}]}]}],"recent":[]}' ;;
  status) printf '%s\n' '{"space":"sp1","tab":"tb1","focused_pane":"pterm","errors":[]}' ;;
  do)
    case "$2" in
      pane.split) printf '%s\n' '{"pane":"pnew"}' ;;
      *) printf '%s\n' '{"ok":true}' ;;
    esac ;;
  *) echo "unknown: $*" >&2; exit 2 ;;
esac
"#;

const PWSH: &str = "#!/bin/sh\nprintf '%s\\n' 'PowerShell 7.5.2'\n";

/// 偽の pjp-mark (`pjp mark panel '<正本>' --no-label`): 本物と同じく正本の隣の herdr-app/ に写しを書き、最後の行に会話のトップの URL。
const MARK: &str = r#"#!/bin/sh
printf '%s\n' "pjp-mark $*" >> "$PANEL_LOG"
src="$2"
dir="${src%/*}/herdr-app"
mkdir -p "$dir" && cp "$src" "$dir/panel.json"
printf '%s\n' "herdr-app: $dir/panel.json に写した (図 0)" 'http://127.0.0.1:7000/s/s1/'
"#;

/// 道具の bin (偽の hc・herdr-app・pwsh・pjp-mark と、本物の git・mkdir・cp への symlink)。
fn bin(sb: &Sandbox) -> PathBuf {
    let dir = sb.root.join("bin");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, body) in [
        ("hc", HC),
        ("herdr-app", HERDR_APP),
        ("pwsh", PWSH),
        ("pjp-mark", MARK),
    ] {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // 本物の git と、偽の pjp-mark が使う mkdir・cp
    for tool in ["git", "mkdir", "cp"] {
        let found = pjp_core::process::find_in_path(tool)
            .unwrap_or_else(|| panic!("{tool} が PATH に無い"));
        let link = dir.join(tool);
        if !link.exists() {
            std::os::unix::fs::symlink(found, link).unwrap();
        }
    }
    dir
}

/// mod のある herdr-app の home。
fn app_home(sb: &Sandbox) -> PathBuf {
    let home = sb.root.join("herdr-app");
    let main = pjp_core::herdr::panel_mod_main(&home);
    std::fs::create_dir_all(main.parent().unwrap()).unwrap();
    std::fs::write(
        &main,
        "// 木 (type: \"work\")\nimport { View } from \"gpui-kit\";\n",
    )
    .unwrap();
    home
}

/// pjp hub init で作ったハブの worktree。
fn hub_worktree(sb: &Sandbox) -> (PathBuf, PathBuf) {
    let hub = sb.home.join("h");
    let out = sb.hub(&["init"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let wt = sb
        .home
        .join(".herdr")
        .join("worktrees")
        .join("h")
        .join("abc-1");
    sb.git(
        &hub,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "abc-1",
            &wt.to_string_lossy(),
        ],
    );
    (hub, wt)
}

fn panel(sb: &Sandbox, cwd: &Path, args: &[&str]) -> Output {
    command(sb, cwd, args).output().unwrap()
}

fn command(sb: &Sandbox, cwd: &Path, args: &[&str]) -> Command {
    let mut c: Command = sb.hub(&["panel"]);
    c.args(args)
        .current_dir(cwd)
        .env("PATH", bin(sb))
        .env("HC_TERMINAL_ID", "t9")
        .env("HERDR_APP_HOME", app_home(sb))
        .env("PJP_MARK_EXE", bin(sb).join("pjp-mark"))
        .env("PANEL_LOG", sb.root.join("calls.log"));
    c
}

/// 標準入力に `input` を渡して打つ。
fn panel_stdin(sb: &Sandbox, cwd: &Path, args: &[&str], input: &str) -> Output {
    let mut child = command(sb, cwd, args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// 中身が `body` の正本を置き、(scratchpad, 正本) を返す。
fn write_source(sb: &Sandbox, body: &[u8]) -> (String, PathBuf) {
    let scratch = sb.root.join("scratch");
    let source = scratch.join("hub-panel").join("panel.json");
    std::fs::create_dir_all(source.parent().unwrap().join("herdr-app")).unwrap();
    std::fs::write(&source, body).unwrap();
    (scratch.to_string_lossy().into_owned(), source)
}

fn read(source: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(source).unwrap()).unwrap()
}

/// 節 `kind` の項目。
fn items(v: &serde_json::Value, kind: &str) -> Vec<serde_json::Value> {
    v["sections"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["type"] == kind)
        .flat_map(|s| s["items"].as_array().unwrap().clone())
        .collect()
}

fn calls(sb: &Sandbox) -> Vec<String> {
    std::fs::read_to_string(sb.root.join("calls.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn opens_the_summary_in_a_hub_worktree() {
    let sb = Sandbox::new("panel-open");
    let (_, wt) = hub_worktree(&sb);
    let scratch = sb.root.join("scratch");
    let out = panel(
        &sb,
        &wt,
        &["open", "--scratchpad", &scratch.to_string_lossy()],
    );
    let o = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{o}{}", stderr(&out));
    assert!(
        o.contains("panel のまとめを開いた: ペイン pnew (端末のペイン pterm の左)"),
        "{o}"
    );

    let panel_json = scratch.join("hub-panel").join("panel.json");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&panel_json).unwrap()).unwrap();
    assert_eq!(v["title"], "ABC-1 試し");
    assert_eq!(v["sections"][0]["type"], "work");
    let panes: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(scratch.join("hub-panel-panes.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(panes["summary"], "pnew");
    assert_eq!(panes["terminalPane"], "pterm");

    let c = calls(&sb);
    let file = panel_json.to_string_lossy();
    assert!(
        c.iter().any(|l| l.starts_with("herdr-app do pane.split {")
            && l.contains("\"mod\":\"pjp-hub-panel\"")
            && l.contains("\"role\":\"summary\"")),
        "{c:?}"
    );
    assert!(
        c.contains(&r#"herdr-app do pane.swap {"pane":"pnew","target":"pterm"}"#.to_owned()),
        "{c:?}"
    );
    assert!(
        c.contains(&format!("hc label t9 pjp.panel={file} --json")),
        "{c:?}"
    );
    // 割る前に正本を出し (label は open が付ける)、ペインは写しを読む
    assert!(
        c.contains(&format!("pjp-mark panel {file} --no-label")),
        "{c:?}"
    );
    let copy = scratch
        .join("hub-panel")
        .join("herdr-app")
        .join("panel.json");
    assert!(copy.is_file());
    assert!(
        c.iter().any(|l| l.starts_with("herdr-app do pane.split {")
            && l.contains(&format!("\"file\":\"{}\"", copy.to_string_lossy()))),
        "{c:?}"
    );
    assert!(
        o.contains("会話のトップ (cc-pages): http://127.0.0.1:7000/s/s1/"),
        "{o}"
    );

    // 偽の doc はまとめのペインを持たない (閉じた後と同じ)。控えがあるので、herdr-app の書き遅れを待って doc を 1 回
    // 読み直してから開き直す
    let before = calls(&sb).len();
    let out = panel(
        &sb,
        &wt,
        &["open", "--scratchpad", &scratch.to_string_lossy()],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let again = calls(&sb)[before..].to_vec();
    assert_eq!(
        again.iter().filter(|l| l.starts_with("hc connect")).count(),
        2,
        "控えがあれば doc を 1 回読み直す: {again:?}"
    );
}

#[test]
fn scratchpad_inside_the_hub_is_refused() {
    let sb = Sandbox::new("panel-in-hub");
    let (_, wt) = hub_worktree(&sb);
    let out = panel(
        &sb,
        &wt,
        &["open", "--scratchpad", &wt.join("tmp").to_string_lossy()],
    );
    assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
    assert!(stderr(&out).contains("がハブ ("), "{}", stderr(&out));
    assert!(
        calls(&sb).iter().all(|l| !l.starts_with("herdr-app do")),
        "{:?}",
        calls(&sb)
    );
    assert!(!wt.join("tmp").exists());

    let out = panel(&sb, &wt, &["open", "--scratchpad", "relative"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("--scratchpad は絶対パスで渡す"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn outside_a_hub_the_panel_is_not_used() {
    let sb = Sandbox::new("panel-outside");
    let plain = sb.root.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let out = panel(
        &sb,
        &plain,
        &["open", "--scratchpad", &sb.root.join("s").to_string_lossy()],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stdout(&out).starts_with("panel は使わない: ハブの外"),
        "{}",
        stdout(&out)
    );
    assert!(
        calls(&sb).iter().all(|l| !l.starts_with("herdr-app")),
        "{:?}",
        calls(&sb)
    );
}

/// `qa`・`memo` は、× の印を当ててから項目を足し、正本を書き直して出す。
#[test]
fn qa_and_memo_edit_the_source_and_push_it() {
    let sb = Sandbox::new("panel-edit");
    let (_, wt) = hub_worktree(&sb);
    let scratch = sb.root.join("scratch");
    let source = scratch.join("hub-panel").join("panel.json");
    std::fs::create_dir_all(source.parent().unwrap().join("herdr-app")).unwrap();
    std::fs::write(
        &source,
        r#"{"version":1,"title":"t","sections":[{"type":"work","id":"work","rows":[]},{"type":"markdown","id":"now","title":"いま","text":"x"}]}"#,
    )
    .unwrap();
    std::fs::write(
        source
            .parent()
            .unwrap()
            .join("herdr-app")
            .join("panel.dismiss.json"),
        r#"{"dismissed":[{"id":"now"}]}"#,
    )
    .unwrap();
    let answer = sb.root.join("a.md");
    std::fs::write(&answer, "- **答え**\r\n  - `pjp` の $x\r\n").unwrap();
    let s = scratch.to_string_lossy().into_owned();
    let out = panel(
        &sb,
        &wt,
        &[
            "qa",
            "--scratchpad",
            &s,
            "--q",
            "問い",
            "--a-file",
            &answer.to_string_lossy(),
        ],
    );
    let o = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{o}{}", stderr(&out));
    assert!(o.starts_with("× で外した: now\n足した: qa-"), "{o}");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&source).unwrap()).unwrap();
    assert_eq!(v["sections"].as_array().unwrap().len(), 2);
    assert_eq!(
        v["sections"][0]["items"][0]["a"],
        "- **答え**\n  - `pjp` の $x"
    );
    let id = v["sections"][0]["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        calls(&sb).iter().any(|l| l.starts_with("pjp-mark panel ")),
        "{:?}",
        calls(&sb)
    );

    let out = panel(
        &sb,
        &wt,
        &[
            "memo",
            "--scratchpad",
            &s,
            "--label",
            "保存先",
            "--value",
            "/x/y.png",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        stdout(&out),
        stderr(&out)
    );
    let out = panel(
        &sb,
        &wt,
        &[
            "qa",
            "--scratchpad",
            &s,
            "--append",
            &id,
            "--q",
            "追い",
            "--checking",
            "ログ",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        stdout(&out),
        stderr(&out)
    );
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&source).unwrap()).unwrap();
    let kinds: Vec<&str> = v["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["qa", "work", "memo"]);

    // 無い項目・無い正本には書かず、出しもしない
    let before = calls(&sb).len();
    let out = panel(
        &sb,
        &wt,
        &[
            "qa",
            "--scratchpad",
            &s,
            "--id",
            "qa-none",
            "--checking",
            "x",
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("qa-none が無い"), "{}", stderr(&out));
    assert_eq!(
        std::fs::read_to_string(&source).unwrap(),
        serde_json::to_string_pretty(&v).unwrap() + "\n"
    );
    assert_eq!(calls(&sb).len(), before);
}

/// 並べて打った `qa`・`memo` は、どれも残る (正本を書き換えるのは 1 つずつ。同じ分に足した項目の id も重ならない)。
#[test]
fn edits_run_side_by_side_all_stay() {
    let sb = Sandbox::new("panel-parallel");
    let (_, wt) = hub_worktree(&sb);
    let (s, source) = write_source(
        &sb,
        br#"{"version":1,"title":"t","sections":[{"type":"work","id":"work","rows":[]}]}"#,
    );
    let mut commands: Vec<Command> = (0..8)
        .map(|i| {
            command(
                &sb,
                &wt,
                &["memo", "--scratchpad", &s, "--label", &format!("m{i}")],
            )
        })
        .collect();
    commands.extend((0..4).map(|i| {
        let q = format!("q{i}");
        command(
            &sb,
            &wt,
            &["qa", "--scratchpad", &s, "--q", &q, "--checking", "x"],
        )
    }));
    let running: Vec<_> = commands
        .iter_mut()
        .map(|c| {
            c.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in running {
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    }
    let v = read(&source);
    let (memo, qa) = (items(&v, "memo"), items(&v, "qa"));
    assert_eq!((memo.len(), qa.len()), (8, 4), "{v:#}");
    let ids: std::collections::BTreeSet<String> = memo
        .iter()
        .chain(&qa)
        .map(|it| it["id"].to_string())
        .collect();
    assert_eq!(ids.len(), 12, "{v:#}");
}

/// 無い・壊れた・欄の誤りがある・UTF-8 でない正本には、何も書かず、出しもしない。
#[test]
fn edits_leave_a_broken_source_alone() {
    let sb = Sandbox::new("panel-broken");
    let (_, wt) = hub_worktree(&sb);
    // 「いま」の CP932
    let mut cp932 = br#"{"version":1,"sections":[{"type":"markdown","id":"now","text":""#.to_vec();
    cp932.extend([0x82, 0xA2, 0x82, 0xDC]);
    cp932.extend(br#""}]}"#);
    for (name, body) in [
        (
            "JSON が途中で切れている",
            br#"{"version":1,"sections":["#.to_vec(),
        ),
        (
            "節が 1 つで配列がほどけた",
            br#"{"version":1,"sections":{"type":"qa","id":"qa","items":[]}}"#.to_vec(),
        ),
        (
            "項目が 1 つで配列がほどけた",
            br#"{"version":1,"sections":[{"type":"qa","id":"qa","items":{"id":"qa-1","q":"x"}}]}"#
                .to_vec(),
        ),
        ("CP932", cp932),
    ] {
        let (s, source) = write_source(&sb, &body);
        for args in [
            &["qa", "--scratchpad", &s, "--q", "問い", "--checking", "x"][..],
            &["memo", "--scratchpad", &s, "--label", "x"],
        ] {
            let out = panel(&sb, &wt, args);
            assert_eq!(out.status.code(), Some(1), "{name}: {}", stderr(&out));
            assert!(
                stderr(&out).contains("何も書いていない"),
                "{name}: {}",
                stderr(&out)
            );
            assert_eq!(std::fs::read(&source).unwrap(), body, "{name}");
        }
    }
    let (s, source) = write_source(&sb, b"");
    std::fs::remove_file(&source).unwrap();
    let out = panel(&sb, &wt, &["memo", "--scratchpad", &s, "--label", "x"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("pjp hub panel open"),
        "{}",
        stderr(&out)
    );
    assert!(!source.exists());
    assert!(calls(&sb).iter().all(|l| !l.starts_with("pjp-mark")));
}

/// 答えは標準入力からも読み、答えを書き換えても、書き足した追いの問いは残る。
#[test]
fn an_answer_from_stdin_keeps_the_follow_ups() {
    let sb = Sandbox::new("panel-stdin");
    let (_, wt) = hub_worktree(&sb);
    let (s, source) = write_source(&sb, br#"{"version":1,"sections":[]}"#);
    let run = |args: &[&str], input: &str| {
        let mut full = vec!["qa", "--scratchpad", &s];
        full.extend(args);
        let out = panel_stdin(&sb, &wt, &full, input);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    };
    run(&["--q", "問い", "--checking", "ログ"], "");
    let id = items(&read(&source), "qa")[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    run(
        &["--append", &id, "--q", "追い", "--a-file", "-"],
        "- 追いの答え\n",
    );
    run(&["--id", &id, "--a-file", "-"], "- **答え** `$x` \\n\n");
    let a = items(&read(&source), "qa")[0]["a"]
        .as_str()
        .unwrap()
        .to_owned();
    let (head, tail) = a.split_once("\n- **追いの問い (").expect(&a);
    assert_eq!(head, "- **答え** `$x` \\n");
    assert!(tail.ends_with("): 追い**\n  - 追いの答え"), "{a}");
    // UTF-8 でない・空の本文は、書く前に断る
    let before = std::fs::read(&source).unwrap();
    let out = panel_stdin(
        &sb,
        &wt,
        &["qa", "--scratchpad", &s, "--q", "x", "--a-file", "-"],
        " \n",
    );
    assert_ne!(out.status.code(), Some(0), "{}", stdout(&out));
    assert_eq!(std::fs::read(&source).unwrap(), before);
}

/// 木に × が付いて外れる往復で、押しただけの段の answer を先に知らせる (木が残る往復は、続く push が知らせる)。
#[test]
fn edits_tell_pressed_steps_that_go_with_the_tree() {
    let sb = Sandbox::new("panel-pressed");
    let (_, wt) = hub_worktree(&sb);
    let (s, source) = write_source(
        &sb,
        r#"{"version":1,"sections":[{"type":"work","id":"work","rows":[{"id":"E","title":"x","steps":[{"label":"確かめ","state":"active","answer":"子 E -> 確かめた"}]}]}]}"#.as_bytes(),
    );
    let marks = source.parent().unwrap().join("herdr-app");
    std::fs::write(
        marks.join("panel.steps.json"),
        r#"{"pressed":[{"section":"work","label":"確かめ","answer":"子 E -> 確かめた","sent":false}]}"#,
    )
    .unwrap();
    std::fs::write(
        marks.join("panel.dismiss.json"),
        r#"{"dismissed":[{"id":"work"}]}"#,
    )
    .unwrap();
    let out = panel(&sb, &wt, &["memo", "--scratchpad", &s, "--label", "x"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stdout(&out).starts_with(
            "押したが送っていない段: 子 E -> 確かめた\n× で外した: work\n足した: memo-"
        ),
        "{}",
        stdout(&out)
    );
}

/// `pjp hub panel memo --parent <親 id>` で子メモを末尾追加でき、親 ID が無ければ正本を変えずにエラーになる。
#[test]
fn memo_parent_appends_children_and_rejects_missing_parent() {
    let sb = Sandbox::new("panel-memo-parent");
    let (_, wt) = hub_worktree(&sb);
    let (s, source) = write_source(
        &sb,
        br#"{"version":1,"title":"t","sections":[{"type":"work","id":"work","rows":[]}]}"#,
    );
    let out = panel(
        &sb,
        &wt,
        &["memo", "--scratchpad", &s, "--label", "確認手順"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let parent_id = items(&read(&source), "memo")[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let out = panel(
        &sb,
        &wt,
        &[
            "memo",
            "--scratchpad",
            &s,
            "--parent",
            &parent_id,
            "--label",
            "1. 確認",
            "--value",
            "git status",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let out = panel(
        &sb,
        &wt,
        &[
            "memo",
            "--scratchpad",
            &s,
            "--parent",
            &parent_id,
            "--label",
            "2. テスト",
            "--value",
            "cargo test",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));

    let v = read(&source);
    let memo = items(&v, "memo");
    let children = memo[0]["children"].as_array().unwrap();
    assert_eq!(children.len(), 2);
    assert_eq!(children[0]["label"], "1. 確認");
    assert_eq!(children[0]["value"], "git status");
    assert_eq!(children[1]["label"], "2. テスト");
    assert_eq!(children[1]["value"], "cargo test");

    // 存在しない親 ID は正本を書き換えずエラー
    let before = std::fs::read(&source).unwrap();
    let before_calls = calls(&sb).len();
    let out = panel(
        &sb,
        &wt,
        &[
            "memo",
            "--scratchpad",
            &s,
            "--parent",
            "memo-missing",
            "--label",
            "3. 失敗",
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stderr(&out).contains("親メモ memo-missing が無い"),
        "{}",
        stderr(&out)
    );
    assert_eq!(std::fs::read(&source).unwrap(), before);
    assert_eq!(calls(&sb).len(), before_calls);

    // 親メモに × が付いている状態で --parent すると、親が消されて見つからず正本を書き換えない
    std::fs::write(
        source
            .parent()
            .unwrap()
            .join("herdr-app")
            .join("panel.dismiss.json"),
        format!(r#"{{"dismissed":[{{"id":"{parent_id}"}}]}}"#),
    )
    .unwrap();
    let out = panel(
        &sb,
        &wt,
        &[
            "memo",
            "--scratchpad",
            &s,
            "--parent",
            &parent_id,
            "--label",
            "3. 消えた親",
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stderr(&out).contains(&format!("親メモ {parent_id} が無い")),
        "{}",
        stderr(&out)
    );
    assert_eq!(std::fs::read(&source).unwrap(), before);
    assert_eq!(calls(&sb).len(), before_calls);
}
