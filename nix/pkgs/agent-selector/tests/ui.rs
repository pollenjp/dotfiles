//! check: agent-selector-test (nix/flake.nix。package の build の中の cargo test が流す)
//!
//! ## 確かめること
//!
//! 選ぶ画面 (ui::Ui) にキーを並べて流し、3 エージェント (`claude`・`agy`・`codex`) の起こすもの (launch::Plan) と
//! 描く中身 (Frame の字と見せ方) を見る。端末には触らない。
//!
//! - claude: 初期カーソルはアカウント。打ってすぐ Enter 1 回で `claude --dangerously-skip-permissions`
//!   (コマンド行は `$ claude [--effort] [--model] --dangerously-skip-permissions [--remote-control]`)
//! - agy: 初期カーソルは effort (`↓` で即 effort、`→↓` で即モデル、`←` で `agy-git` / `agy` 切替)。
//!   打ってすぐ Enter 1 回で `agy-git --dangerously-skip-permissions`。`agy-git` が無く `agy` があれば自動で `agy` を選ぶ
//! - codex: 初期カーソルは effort。打ってすぐ Enter 1 回で `codex-git --dangerously-bypass-approvals-and-sandbox --no-daemon`。
//!   コマンド行は `$ codex-git [-c model_reasoning_effort] [--model] --dangerously-bypass-approvals-and-sandbox --no-daemon [--search]`
//! - NO_COLOR で選んでいる項目を `{ }` で囲む。狭い端末での折り返し・高さ固定・カーソル行スクロール
//! - 選べないコマンドの飛ばしと、全コマンド不在時の拒否 (コマンド項目へ移動して知らせる)
//! - 字を打つ値 (モデルを手で打つ・Remote Control の名前を付ける) の入力・検証・空 Enter・プレースホルダ拒否・`just_typed`
//! - 決まった種の乱数でキーを並べて流しても、3 エージェントすべてで不変条件 (Enter のみ起動・入力中/プレースホルダは起動しない・
//!   起動コマンド行が直前画面のコマンド行から括弧と `{}` を外したものと一致・枠が端末高に収まる) を満たす

use agent_selector::accounts::{Account, Found, Mode};
use agent_selector::choice::{AgentSpec, agy_spec, claude_note, claude_spec, codex_spec};
use agent_selector::launch::Plan;
use agent_selector::ui::{Frame, Key, Line, Outcome, Style, Ui};
use std::ffi::OsString;
use std::path::PathBuf;
use unicode_width::UnicodeWidthStr;

fn account(name: &str, mode: Mode, launcher: bool) -> Account {
    Account {
        name: name.to_string(),
        mode,
        default: mode == Mode::Subscription,
        launcher: launcher.then(|| PathBuf::from(format!("/bin/claude-{name}"))),
    }
}

fn claude_found() -> Found {
    Found {
        claude: Some(PathBuf::from("/bin/claude")),
        accounts: vec![
            account("personal", Mode::Subscription, true),
            account("work", Mode::Subscription, false),
            account("token1", Mode::Token, true),
        ],
        warnings: Vec::new(),
    }
}

fn ui_claude(extra: Vec<OsString>) -> Ui {
    Ui::new(claude_spec(&claude_found(), "~/.claude"), extra)
}

fn ui_agy(extra: Vec<OsString>) -> Ui {
    Ui::new(
        agy_spec(
            Some(PathBuf::from("/bin/agy-git")),
            Some(PathBuf::from("/bin/agy")),
            Some("gemini-4-neon-high"),
        ),
        extra,
    )
}

fn ui_codex(extra: Vec<OsString>) -> Ui {
    Ui::new(
        codex_spec(
            Some(PathBuf::from("/bin/codex-git")),
            Some(PathBuf::from("/bin/codex")),
            Some("gpt-5.4"),
            None,
        ),
        extra,
    )
}

fn press(ui: &mut Ui, keys: &[Key]) -> Outcome {
    let mut last = Outcome::Continue;
    for (i, k) in keys.iter().enumerate() {
        assert_eq!(last, Outcome::Continue, "{i} 番目のキーの前に終わった");
        last = ui.handle(*k);
    }
    last
}

fn typed(ui: &mut Ui, text: &str) {
    for c in text.chars() {
        assert_eq!(ui.handle(Key::Char(c)), Outcome::Continue);
    }
}

fn launched(o: Outcome) -> Plan {
    match o {
        Outcome::Launch(p) => p,
        other => panic!("起こしていない: {other:?}"),
    }
}

fn strs(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

const COLS: usize = 200;
const ROWS: usize = 60;

fn command_lines(f: &Frame) -> Vec<&Line> {
    f.lines
        .iter()
        .filter(|l| {
            l.spans
                .iter()
                .any(|s| matches!(s.style, Style::Command | Style::Selected | Style::Absent))
        })
        .collect()
}

fn command_text(f: &Frame) -> String {
    command_lines(f)
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let t = l.text();
            if i == 0 {
                t.strip_prefix("$ ").unwrap().to_string()
            } else {
                t.strip_prefix("  ").unwrap().to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn selected_text(f: &Frame) -> String {
    command_lines(f)
        .iter()
        .flat_map(|l| &l.spans)
        .filter(|s| s.style == Style::Selected)
        .map(|s| s.text.as_str())
        .collect()
}

fn absent_texts(f: &Frame) -> Vec<String> {
    command_lines(f)
        .iter()
        .flat_map(|l| &l.spans)
        .filter(|s| s.style == Style::Absent)
        .map(|s| s.text.clone())
        .collect()
}

#[test]
fn claude_default_enter_and_initial_frame() {
    let mut ui = ui_claude(Vec::new());
    let f = ui.frame(COLS, ROWS);
    assert!(f.lines[0].text().starts_with("agent-selector claude"));
    assert_eq!(
        command_text(&f),
        "claude [--effort] [--model] --dangerously-skip-permissions [--remote-control]"
    );
    assert_eq!(selected_text(&f), "claude");
    assert_eq!(
        absent_texts(&f),
        ["[--effort]", "[--model]", "[--remote-control]"]
    );
    assert!(f.text().contains("  アカウント"));
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/claude"));
    assert_eq!(strs(&plan.args), ["--dangerously-skip-permissions"]);
    assert_eq!(plan.shown, "claude --dangerously-skip-permissions");
}

#[test]
fn claude_select_account_effort_model_permission_rc_and_extra() {
    let mut ui = ui_claude(vec!["-c".into(), "質問 です".into()]);
    // アカウント: work (disabled) を飛ばして personal → token1
    press(&mut ui, &[Key::Down, Key::Down]);
    // effort: 付けない → low → medium → high
    press(&mut ui, &[Key::Right, Key::Down, Key::Down, Key::Down]);
    // model: 付けない → claude-opus-5-5
    press(&mut ui, &[Key::Right, Key::Down]);
    // permission: Skip → Auto → Ask (付けない)
    press(&mut ui, &[Key::Right, Key::Down, Key::Down]);
    // remote control: 付けない → 名前なしで付ける → 名前を付ける → 入力
    press(&mut ui, &[Key::Right, Key::Down, Key::Down, Key::Enter]);
    typed(&mut ui, "作業 1");
    press(&mut ui, &[Key::Enter]);
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/claude-token1"));
    assert_eq!(
        strs(&plan.args),
        [
            "--effort",
            "high",
            "--model",
            "claude-opus-5-5",
            "--remote-control=作業 1",
            "-c",
            "質問 です"
        ]
    );
    assert_eq!(
        plan.shown,
        "claude-token1 --effort high --model claude-opus-5-5 '--remote-control=作業 1' -c '質問 です'"
    );
}

#[test]
fn agy_default_initial_cursor_and_quick_flows() {
    let mut ui = ui_agy(Vec::new());
    let f = ui.frame(COLS, ROWS);
    assert!(f.lines[0].text().starts_with("agent-selector agy"));
    assert_eq!(
        command_text(&f),
        "agy-git [--effort] [--model] --dangerously-skip-permissions [--remote-control]"
    );
    // 初期カーソルは effort ([--effort])
    assert_eq!(selected_text(&f), "[--effort]");
    assert!(f.text().contains("  effort"));

    // 打ってすぐ Enter
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/agy-git"));
    assert_eq!(strs(&plan.args), ["--dangerously-skip-permissions"]);

    // ↓ で即 effort (low → medium → high)、→↓ で即モデル、←← で素の agy、→→→→↓ で RC on
    let mut ui = ui_agy(vec!["-p".into(), "hi".into()]);
    press(&mut ui, &[Key::Down, Key::Down, Key::Down]); // effort = high
    press(&mut ui, &[Key::Right, Key::Down]); // model = gemini-4-neon-high
    let f_model = ui.frame(COLS, ROWS);
    assert!(
        f_model
            .text()
            .contains("settings.json の既定 (gemini-4-neon-high)"),
        "{}",
        f_model.text()
    );
    press(&mut ui, &[Key::Right, Key::Down]); // mode = auto
    press(&mut ui, &[Key::Right, Key::Down]); // --remote-control (Go bool flag, = 無し)
    press(
        &mut ui,
        &[Key::Left, Key::Left, Key::Left, Key::Left, Key::Down],
    ); // agy
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/agy"));
    assert_eq!(
        strs(&plan.args),
        [
            "--effort",
            "high",
            "--model",
            "gemini-4-neon-high",
            "--mode",
            "auto",
            "--remote-control",
            "-p",
            "hi"
        ]
    );
}

#[test]
fn agy_falls_back_to_plain_when_agy_git_missing() {
    let mut ui = Ui::new(
        agy_spec(None, Some(PathBuf::from("/bin/agy")), None),
        Vec::new(),
    );
    let f = ui.frame(COLS, ROWS);
    assert!(command_text(&f).starts_with("agy "), "{}", command_text(&f));
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/agy"));
}

#[test]
fn codex_default_initial_cursor_and_options() {
    let mut ui = ui_codex(Vec::new());
    let f = ui.frame(COLS, ROWS);
    assert!(f.lines[0].text().starts_with("agent-selector codex"));
    assert_eq!(
        command_text(&f),
        "codex-git [-c model_reasoning_effort] [--model] --dangerously-bypass-approvals-and-sandbox --no-daemon [--search]"
    );
    // 初期カーソルは effort
    assert_eq!(selected_text(&f), "[-c model_reasoning_effort]");
    assert!(f.text().contains("  effort"));

    // 打ってすぐ Enter: --no-daemon が既定で付く
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/codex-git"));
    assert_eq!(
        strs(&plan.args),
        ["--dangerously-bypass-approvals-and-sandbox", "--no-daemon"]
    );

    // effort = xhigh、model = 手で打つ (o4-mini)、権限 = workspace-write、デーモン = 付けない、Web 検索 = 付ける
    let mut ui = ui_codex(vec!["hello".into()]);
    press(&mut ui, &[Key::End]); // effort = xhigh
    press(&mut ui, &[Key::Right, Key::End, Key::Enter]); // model = 手で打つ
    typed(&mut ui, "o4-mini");
    press(&mut ui, &[Key::Enter]);
    press(&mut ui, &[Key::Right, Key::Down, Key::Down, Key::Down]); // -s workspace-write -a on-request
    press(&mut ui, &[Key::Right, Key::Down]); // デーモン: 付けない
    press(&mut ui, &[Key::Right, Key::Down]); // Web 検索: 付ける
    let f = ui.frame(COLS, ROWS);
    assert!(
        command_text(&f).contains("[--no-daemon]"),
        "{}",
        command_text(&f)
    );
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/codex-git"));
    assert_eq!(
        strs(&plan.args),
        [
            "-c",
            "model_reasoning_effort=\"xhigh\"",
            "-m",
            "o4-mini",
            "-s",
            "workspace-write",
            "-a",
            "on-request",
            "--search",
            "hello"
        ]
    );
}

#[test]
fn refuses_launch_when_no_command_in_path() {
    let mut ui = Ui::new(codex_spec(None, None, None, None), Vec::new());
    // 初期カーソルは effort (index 1) だが、Enter でコマンド (index 0) へ移って拒否する
    assert_eq!(ui.handle(Key::Enter), Outcome::Continue);
    let f = ui.frame(COLS, ROWS);
    assert_eq!(selected_text(&f), "codex-git");
    assert!(f.text().contains("選べません"), "{}", f.text());
}

#[test]
fn no_color_wraps_selected_with_braces() {
    let ui = ui_agy(Vec::new()).with_color(false);
    let f = ui.frame(COLS, ROWS);
    assert_eq!(selected_text(&f), "{[--effort]}");
    assert!(command_text(&f).contains("{[--effort]}"));
}

#[test]
fn typed_model_validation_and_placeholder_guard() {
    let mut ui = ui_claude(Vec::new());
    // モデル → 手で打つ
    press(&mut ui, &[Key::Right, Key::Right, Key::End]);
    assert!(command_text(&ui.frame(COLS, ROWS)).contains("--model <モデル名>"));
    // 別の項目へ移って Enter しても、モデル入力に戻る (起動しない)
    press(&mut ui, &[Key::Left]);
    assert_eq!(ui.handle(Key::Enter), Outcome::Continue);
    let f = ui.frame(COLS, ROWS);
    assert!(f.cursor.is_some());
    assert!(f.text().contains("モデルの名前を入れてから起こします"));

    // 不正な名前 (-bad) は拒否
    typed(&mut ui, "-bad");
    assert_eq!(ui.handle(Key::Enter), Outcome::Continue);
    assert!(ui.frame(COLS, ROWS).cursor.is_some());

    // Ctrl+U で消して正常な名前を入れる
    assert_eq!(ui.handle(Key::ClearLine), Outcome::Continue);
    typed(&mut ui, "opus");
    assert_eq!(ui.handle(Key::Enter), Outcome::Continue);
    assert!(ui.frame(COLS, ROWS).cursor.is_none());

    // 打ち終えた直後の Enter はそのまま起動
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(
        strs(&plan.args),
        ["--model", "opus", "--dangerously-skip-permissions"]
    );
}

#[test]
fn remote_control_empty_enter_falls_back_to_unnamed() {
    let mut ui = ui_claude(Vec::new());
    press(
        &mut ui,
        &[
            Key::Right,
            Key::Right,
            Key::Right,
            Key::Right,
            Key::End,
            Key::Enter,
        ],
    );
    assert_eq!(ui.handle(Key::Enter), Outcome::Continue);
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(
        strs(&plan.args),
        ["--dangerously-skip-permissions", "--remote-control="]
    );
}

#[test]
fn cancel_and_frame_height_invariant() {
    let mut ui = ui_codex(Vec::new());
    let h0 = ui.frame(80, 30).lines.len();
    for _ in 0..6 {
        ui.handle(Key::Right);
        assert_eq!(ui.frame(80, 30).lines.len(), h0);
    }
    assert_eq!(ui.handle(Key::Esc), Outcome::Cancel);

    let mut ui = ui_agy(Vec::new());
    assert_eq!(ui.handle(Key::Interrupt), Outcome::Cancel);
}

#[test]
fn claude_note_prefers_env_var() {
    assert_eq!(claude_note(None), "~/.claude");
    assert_eq!(claude_note(Some(OsString::from(""))), "~/.claude");
    assert_eq!(
        claude_note(Some(OsString::from("/tmp/c"))),
        "CLAUDE_CONFIG_DIR=/tmp/c"
    );
}

/// 決まった種の乱数でキーを並べて流しても、3 エージェントすべてで不変条件が成り立つ
#[test]
fn random_keys_preserve_invariants_for_all_agents() {
    let specs: Vec<fn() -> AgentSpec> = vec![
        || claude_spec(&claude_found(), "~/.claude"),
        || {
            agy_spec(
                Some(PathBuf::from("/bin/agy-git")),
                Some(PathBuf::from("/bin/agy")),
                Some("gemini-4-neon-high"),
            )
        },
        || {
            codex_spec(
                Some(PathBuf::from("/bin/codex-git")),
                Some(PathBuf::from("/bin/codex")),
                Some("gpt-5.4"),
                Some("high"),
            )
        },
    ];

    let pool = [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
        Key::Enter,
        Key::Backspace,
        Key::ClearLine,
        Key::Char('j'),
        Key::Char('k'),
        Key::Char('h'),
        Key::Char('l'),
        Key::Char('x'),
        Key::Char('-'),
        Key::Char(' '),
    ];

    let mut seed: u64 = 0x5eed_cafe_1234_5678;
    let mut next_u64 = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    for make_spec in specs {
        for trial in 0..40 {
            let color = trial % 2 == 0;
            let cols = 20 + (next_u64() as usize % 120);
            let rows = 6 + (next_u64() as usize % 30);
            let mut ui = Ui::new(make_spec(), vec!["extra".into()]).with_color(color);
            for _ in 0..80 {
                let before = ui.frame(cols, rows);
                // 折り返したコマンド行の各行は cols 以内に収まる
                for l in command_lines(&before) {
                    assert!(
                        UnicodeWidthStr::width(l.text().as_str()) <= cols,
                        "cols={cols}: {:?}",
                        l.text()
                    );
                }
                let k = pool[next_u64() as usize % pool.len()];
                match ui.handle(k) {
                    Outcome::Continue => {}
                    Outcome::Cancel => panic!("Esc/Interrupt を送っていないのに Cancel"),
                    Outcome::Launch(plan) => {
                        assert_eq!(k, Key::Enter);
                        assert!(before.cursor.is_none(), "入力中に起動した");
                        assert!(!plan.shown.contains("<モデル名>"), "{}", plan.shown);
                        assert!(!plan.shown.contains("<名前>"), "{}", plan.shown);
                        break;
                    }
                }
            }
        }
    }
}
