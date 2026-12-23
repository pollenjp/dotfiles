//! check: agent-selector-test (nix/flake.nix。doCheck を戻した package の build の中の cargo test が流す)
//!
//! ## 確かめること
//!
//! 選ぶ画面 (ui::Ui) にキーを並べて流し、3 エージェント (`claude`・`agy`・`codex`) の起こすもの (launch::Plan) と
//! 描く中身 (Frame の字と見せ方) を見る。端末には触らない。
//!
//! - claude: 初期カーソルはアカウント。打ってすぐ Enter 1 回で `claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions`
//!   (コマンド行は `$ claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions [--remote-control] [+ args]`)
//! - agy: 初期カーソルは effort (`↓` で即 effort、`→↓` で即モデル、`←` で `agy-git` / `agy` 切替)。
//!   打ってすぐ Enter 1 回で `agy-git --model gemini-4-neon-high --dangerously-skip-permissions`。`agy-git` が無く `agy` があれば自動で `agy` を選ぶ
//! - codex: 初期カーソルは effort。打ってすぐ Enter 1 回で
//!   `codex-git -c 'model_reasoning_effort="high"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon`
//! - effort・model の既定が値でも、「付けない」を選ぶとコマンド行に灰色の括弧 (`[--effort]`・`[--model]` など) が戻り、起こす引数から外れる
//! - NO_COLOR で選んでいる項目を `{ }` で囲む。狭い端末での折り返し・高さ固定・カーソル行スクロール
//! - 選べないコマンドの飛ばしと、全コマンド不在時の拒否 (コマンド項目へ移動して知らせる)
//! - 字を打つ値 (モデルを手で打つ・Remote Control の名前を付ける・`[+ args]` 追加引数) の入力・検証・空 Enter・プレースホルダ拒否・`just_typed`
//! - `+` キーショートカットによる追加引数の即入力・空 Backspace/Left での元項目復帰・再編集・クリア・透過引数との併用 (`Plan::line` 含む)
//! - 決まった種の乱数でキーを並べて流しても、3 エージェントすべてで不変条件 (Enter のみ起動・入力中/プレースホルダは起動しない・
//!   起動コマンド行が直前画面のコマンド行から括弧と `{}` を外したものと一致・枠が端末高に収まる) を満たす

use agent_selector::accounts::{Account, Found, Mode};
use agent_selector::choice::{
    Agent, EffortOverride, ModelOverride, Overrides, Permission, agy_spec, claude_note,
    claude_spec, codex_spec,
};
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
        "claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions [--remote-control] [+ args]"
    );
    assert_eq!(selected_text(&f), "claude");
    assert_eq!(absent_texts(&f), ["[--remote-control]", "[+ args]"]);
    assert!(f.text().contains("  アカウント"));
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/claude"));
    assert_eq!(
        strs(&plan.args),
        [
            "--effort",
            "high",
            "--model",
            "claude-opus-5-6",
            "--dangerously-skip-permissions"
        ]
    );
    assert_eq!(
        plan.shown,
        "claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions"
    );
}

#[test]
fn claude_select_account_effort_model_permission_rc_and_extra() {
    let mut ui = ui_claude(vec!["-c".into(), "質問 です".into()]);
    // アカウント: work (disabled) を飛ばして personal → token1
    press(&mut ui, &[Key::Down, Key::Down]);
    // effort: high (既定) → medium
    press(&mut ui, &[Key::Right, Key::Up]);
    // model: claude-opus-5-6 (既定) → claude-sonnet-5-6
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
            "medium",
            "--model",
            "claude-sonnet-5-6",
            "--remote-control=作業 1",
            "-c",
            "質問 です"
        ]
    );
    assert_eq!(
        plan.shown,
        "claude-token1 --effort medium --model claude-sonnet-5-6 '--remote-control=作業 1' -c '質問 です'"
    );
}

#[test]
fn agy_default_initial_cursor_and_quick_flows() {
    let mut ui = ui_agy(Vec::new());
    let f = ui.frame(COLS, ROWS);
    assert!(f.lines[0].text().starts_with("agent-selector agy"));
    assert_eq!(
        command_text(&f),
        "agy-git [--effort] --model gemini-4-neon-high --dangerously-skip-permissions [--remote-control] [+ args]"
    );
    // 初期カーソルは effort ([--effort]。effort の既定は付けない)
    assert_eq!(selected_text(&f), "[--effort]");
    assert_eq!(absent_texts(&f), ["[--remote-control]", "[+ args]"]);
    assert!(f.text().contains("  effort"));

    // 打ってすぐ Enter
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/agy-git"));
    assert_eq!(
        strs(&plan.args),
        [
            "--model",
            "gemini-4-neon-high",
            "--dangerously-skip-permissions"
        ]
    );

    // ↓ で即 effort (low → medium → high)、→↓ で即モデル、←← で素の agy、→→→→↓ で RC on
    let mut ui = ui_agy(vec!["-p".into(), "hi".into()]);
    press(&mut ui, &[Key::Down, Key::Down, Key::Down]); // effort = high
    press(&mut ui, &[Key::Right, Key::Down]); // model = gemini-4-neon-high (既定) → gemini-4-neon-xhigh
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
            "gemini-4-neon-xhigh",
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
        "codex-git -c 'model_reasoning_effort=\"high\"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon [--search] [+ args]"
    );
    // 初期カーソルは effort (既定の high)
    assert_eq!(selected_text(&f), "-c 'model_reasoning_effort=\"high\"'");
    assert_eq!(absent_texts(&f), ["[--search]", "[+ args]"]);
    assert!(f.text().contains("  effort"));

    // 打ってすぐ Enter: effort・model と --no-daemon が既定で付く
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/codex-git"));
    assert_eq!(
        strs(&plan.args),
        [
            "-c",
            "model_reasoning_effort=\"high\"",
            "-m",
            "gpt-6.3-astra",
            "--dangerously-bypass-approvals-and-sandbox",
            "--no-daemon"
        ]
    );

    // effort = ultra、model = 手で打つ (o4-mini)、権限 = workspace-write、デーモン = 付けない、Web 検索 = 付ける
    let mut ui = ui_codex(vec!["hello".into()]);
    press(&mut ui, &[Key::End]); // effort = ultra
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
            "model_reasoning_effort=\"ultra\"",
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
fn no_color_wraps_a_default_value_with_braces() {
    let ui = ui_codex(Vec::new()).with_color(false);
    let f = ui.frame(COLS, ROWS);
    assert_eq!(selected_text(&f), "{-c 'model_reasoning_effort=\"high\"'}");
}

/// 既定が値の項目で「付けない」(先頭) を選ぶと、灰色の括弧が戻り、起こす引数から外れる
#[test]
fn choosing_absent_brings_back_the_gray_brackets() {
    // claude: アカウント → effort → Home (付けない) → モデル → Home (付けない)
    let mut ui = ui_claude(Vec::new());
    press(&mut ui, &[Key::Right, Key::Home, Key::Right, Key::Home]);
    let f = ui.frame(COLS, ROWS);
    assert_eq!(
        command_text(&f),
        "claude [--effort] [--model] --dangerously-skip-permissions [--remote-control] [+ args]"
    );
    assert_eq!(selected_text(&f), "[--model]");
    assert_eq!(
        absent_texts(&f),
        ["[--effort]", "[--remote-control]", "[+ args]"]
    );
    // 一覧の既定の印は値の行 (claude-opus-5-6) に残る
    let opus = f
        .lines
        .iter()
        .find(|l| l.text().contains("claude-opus-5-6"))
        .expect("一覧に claude-opus-5-6 がある");
    assert!(
        opus.spans.iter().any(|s| s.style == Style::DefaultMark),
        "{}",
        opus.text()
    );
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(strs(&plan.args), ["--dangerously-skip-permissions"]);

    // agy: effort (初期カーソル) → モデル → Home (付けない)
    let mut ui = ui_agy(Vec::new());
    press(&mut ui, &[Key::Right, Key::Home]);
    let f = ui.frame(COLS, ROWS);
    assert_eq!(
        command_text(&f),
        "agy-git [--effort] [--model] --dangerously-skip-permissions [--remote-control] [+ args]"
    );
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(strs(&plan.args), ["--dangerously-skip-permissions"]);

    // codex: effort (初期カーソル) → Home (付けない) → モデル → Home (付けない)
    let mut ui = ui_codex(Vec::new());
    press(&mut ui, &[Key::Home, Key::Right, Key::Home]);
    let f = ui.frame(COLS, ROWS);
    assert_eq!(
        command_text(&f),
        "codex-git [-c model_reasoning_effort] [--model] --dangerously-bypass-approvals-and-sandbox --no-daemon [--search] [+ args]"
    );
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(
        strs(&plan.args),
        ["--dangerously-bypass-approvals-and-sandbox", "--no-daemon"]
    );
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
        [
            "--effort",
            "high",
            "--model",
            "opus",
            "--dangerously-skip-permissions"
        ]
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
        [
            "--effort",
            "high",
            "--model",
            "claude-opus-5-6",
            "--dangerously-skip-permissions",
            "--remote-control="
        ]
    );
}

#[test]
fn cancel_and_frame_height_invariant() {
    let mut ui = ui_codex(Vec::new());
    let h0 = ui.frame(80, 30).lines.len();
    for _ in 0..8 {
        ui.handle(Key::Right);
        assert_eq!(ui.frame(80, 30).lines.len(), h0);
    }
    assert_eq!(ui.handle(Key::Esc), Outcome::Cancel);

    let mut ui = ui_agy(Vec::new());
    assert_eq!(ui.handle(Key::Interrupt), Outcome::Cancel);
}

#[test]
fn extra_args_via_field_and_plus_shortcut_for_all_agents() {
    // claude: 末尾の [+ args] 項目へ → で移動して追加引数を入力
    let mut ui = ui_claude(Vec::new());
    press(
        &mut ui,
        &[Key::Right, Key::Right, Key::Right, Key::Right, Key::Right],
    );
    let f = ui.frame(COLS, ROWS);
    assert_eq!(selected_text(&f), "[+ args]");
    assert!(f.text().contains("  追加引数"));
    assert!(f.lines[0].text().contains("+ 引数"));

    // ↓ で「手で打つ」→ プレースホルダとヘルプ確認 → Enter で入力開始
    press(&mut ui, &[Key::Down]);
    let f = ui.frame(COLS, ROWS);
    assert_eq!(selected_text(&f), "<追加引数>");
    assert!(f.lines[0].text().contains("Enter 引数を打つ"));

    press(&mut ui, &[Key::Enter]);
    let f_typing_empty = ui.frame(COLS, ROWS);
    assert!(f_typing_empty.cursor.is_some());
    assert_eq!(selected_text(&f_typing_empty), "[+ args]");
    assert!(f_typing_empty.text().contains("追加引数:"));

    // 未閉じ引用の入力途中はそのままプレビュー表示され、Enter でエラーになる
    typed(&mut ui, "-p \"hello");
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "-p \"hello");
    assert_eq!(ui.handle(Key::Enter), Outcome::Continue);
    let f_err = ui.frame(COLS, ROWS);
    assert!(f_err.cursor.is_some());
    assert!(f_err.text().contains("閉じていません"), "{}", f_err.text());

    // 引用を閉じて --add-dir と + を含む値も確定できる
    typed(&mut ui, " world\" --tag a+b");
    assert_eq!(ui.handle(Key::Enter), Outcome::Continue);
    let f_done = ui.frame(COLS, ROWS);
    assert!(f_done.cursor.is_none());
    assert_eq!(selected_text(&f_done), "-p 'hello world' --tag a+b");

    // 打ち終えた直後の Enter で即起動し、Plan::args と Plan::line が一致
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(
        strs(&plan.args),
        [
            "--effort",
            "high",
            "--model",
            "claude-opus-5-6",
            "--dangerously-skip-permissions",
            "-p",
            "hello world",
            "--tag",
            "a+b"
        ]
    );
    assert_eq!(
        plan.shown,
        "claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions -p 'hello world' --tag a+b"
    );
    assert_eq!(plan.line().as_deref(), Some(plan.shown.as_str()));

    // agy: 初期カーソル (effort) から + キー一発で入力 → Enter で確定 → Enter で起動
    let mut ui = ui_agy(Vec::new());
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    assert!(ui.frame(COLS, ROWS).cursor.is_some());
    typed(&mut ui, "--resume 'session 1'");
    press(&mut ui, &[Key::Enter]);
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(
        strs(&plan.args),
        [
            "--model",
            "gemini-4-neon-high",
            "--dangerously-skip-permissions",
            "--resume",
            "session 1"
        ]
    );

    // codex: + キー一発で入力し、起動時の透過引数と併用 (透過引数の後ろに [+ args] が並ぶ)
    let mut ui = ui_codex(vec!["-c".into(), "foo=1".into()]);
    let f0 = ui.frame(COLS, ROWS);
    assert_eq!(
        command_text(&f0),
        "codex-git -c 'model_reasoning_effort=\"high\"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon [--search] -c foo=1 [+ args]"
    );
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    typed(&mut ui, "\"fix bug\" --verbose");
    press(&mut ui, &[Key::Enter]);
    let f1 = ui.frame(COLS, ROWS);
    assert_eq!(
        command_text(&f1),
        "codex-git -c 'model_reasoning_effort=\"high\"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon [--search] -c foo=1 'fix bug' --verbose"
    );
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(
        strs(&plan.args),
        [
            "-c",
            "model_reasoning_effort=\"high\"",
            "-m",
            "gpt-6.3-astra",
            "--dangerously-bypass-approvals-and-sandbox",
            "--no-daemon",
            "-c",
            "foo=1",
            "fix bug",
            "--verbose"
        ]
    );
    assert_eq!(plan.line().as_deref(), Some(plan.shown.as_str()));
}

#[test]
fn extra_args_reedit_clear_cancel_and_placeholder_guard() {
    // 1) + キーで入って空のまま Backspace / Left で取り消すと元の項目・付けない状態に戻る
    let mut ui = ui_agy(Vec::new());
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "[--effort]");
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    assert!(ui.frame(COLS, ROWS).cursor.is_some());
    assert_eq!(ui.handle(Key::Backspace), Outcome::Continue);
    let f = ui.frame(COLS, ROWS);
    assert!(f.cursor.is_none());
    assert_eq!(selected_text(&f), "[--effort]");
    assert!(command_text(&f).ends_with("[+ args]"));

    // Left でも同様に戻る
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    assert_eq!(ui.handle(Key::Left), Outcome::Continue);
    let f = ui.frame(COLS, ROWS);
    assert!(f.cursor.is_none());
    assert_eq!(selected_text(&f), "[--effort]");
    assert!(command_text(&f).ends_with("[+ args]"));

    // 2) 入力 → 別項目へ移動 → + で再編集 → Ctrl+U + Enter でクリア (付けないへ戻す)
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    typed(&mut ui, "--foo bar");
    press(&mut ui, &[Key::Enter, Key::Left]);
    assert!(command_text(&ui.frame(COLS, ROWS)).ends_with("--foo bar"));

    // + で再編集すると既存の "--foo bar" が入った状態で始まる
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    assert!(ui.frame(COLS, ROWS).text().contains("--foo bar"));
    typed(&mut ui, " --baz");
    press(&mut ui, &[Key::Enter]);
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "--foo bar --baz");

    // Ctrl+U + Enter でクリアすると「付けない」に戻り、次回の + も空から始まる
    press(&mut ui, &[Key::Char('+'), Key::ClearLine, Key::Enter]);
    let f_cleared = ui.frame(COLS, ROWS);
    assert!(f_cleared.cursor.is_none());
    assert_eq!(selected_text(&f_cleared), "[+ args]");
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "[+ args]");
    press(&mut ui, &[Key::Backspace]);

    // 空白だけの入力 + Enter もクリア (付けないへ戻す)
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    typed(&mut ui, "   ");
    press(&mut ui, &[Key::Enter]);
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "[+ args]");

    // 明示的な空文字列引数 ('') は 1 引数として保持される
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    typed(&mut ui, "''");
    press(&mut ui, &[Key::Enter]);
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "''");
    let plan_empty_arg = launched(ui.handle(Key::Enter));
    assert_eq!(
        strs(&plan_empty_arg.args),
        [
            "--model",
            "gemini-4-neon-high",
            "--dangerously-skip-permissions",
            ""
        ]
    );

    // 3) プレースホルダのまま別項目で Enter すると追加引数入力へ誘導され起動しない
    let mut ui = ui_claude(Vec::new());
    press(
        &mut ui,
        &[
            Key::Right,
            Key::Right,
            Key::Right,
            Key::Right,
            Key::Right,
            Key::Down,
            Key::Left,
        ],
    );
    assert_eq!(ui.handle(Key::Enter), Outcome::Continue);
    let f = ui.frame(COLS, ROWS);
    assert!(f.cursor.is_some());
    assert!(f.text().contains("追加引数を入れてから起こします"));

    // 末尾エスケープ空白 (`foo\ `) を含む入力も trim で壊れない
    typed(&mut ui, "foo\\ ");
    press(&mut ui, &[Key::Enter]);
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(
        strs(&plan.args),
        [
            "--effort",
            "high",
            "--model",
            "claude-opus-5-6",
            "--dangerously-skip-permissions",
            "foo "
        ]
    );
}

#[test]
fn extra_args_no_color_display() {
    let mut ui = ui_claude(Vec::new()).with_color(false);
    press(
        &mut ui,
        &[Key::Right, Key::Right, Key::Right, Key::Right, Key::Right],
    );
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "{[+ args]}");
    press(&mut ui, &[Key::Down]);
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "{<追加引数>}");
    press(&mut ui, &[Key::Enter]);
    typed(&mut ui, "-p 'a b'");
    press(&mut ui, &[Key::Enter]);
    assert_eq!(selected_text(&ui.frame(COLS, ROWS)), "{-p 'a b'}");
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

/// 決まった種の乱数でキーを並べて流しても、固定モード 3 エージェントと選択モードすべてで不変条件が成り立つ
#[test]
fn random_keys_preserve_invariants_for_all_agents() {
    let builders: Vec<Box<dyn Fn() -> Ui>> = vec![
        Box::new(|| {
            Ui::new(
                claude_spec(&claude_found(), "~/.claude"),
                vec!["extra".into()],
            )
        }),
        Box::new(|| {
            Ui::new(
                agy_spec(
                    Some(PathBuf::from("/bin/agy-git")),
                    Some(PathBuf::from("/bin/agy")),
                    Some("gemini-4-neon-high"),
                ),
                vec!["extra".into()],
            )
        }),
        Box::new(|| {
            Ui::new(
                codex_spec(
                    Some(PathBuf::from("/bin/codex-git")),
                    Some(PathBuf::from("/bin/codex")),
                    Some("gpt-5.4"),
                    Some("high"),
                ),
                vec!["extra".into()],
            )
        }),
        Box::new(|| {
            Ui::new_multi(
                [
                    claude_spec(&claude_found(), "~/.claude"),
                    agy_spec(
                        Some(PathBuf::from("/bin/agy-git")),
                        Some(PathBuf::from("/bin/agy")),
                        Some("gemini-4-neon-high"),
                    ),
                    codex_spec(
                        Some(PathBuf::from("/bin/codex-git")),
                        Some(PathBuf::from("/bin/codex")),
                        Some("gpt-5.4"),
                        Some("high"),
                    ),
                ],
                Agent::Claude,
                &Overrides::default(),
                vec!["extra".into()],
                Some("初期プロンプト".to_string()),
            )
            .unwrap()
        }),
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
        Key::Char('+'),
        Key::Char('\''),
        Key::Char('"'),
        Key::Char('\\'),
    ];

    let mut seed: u64 = 0x5eed_cafe_1234_5678;
    let mut next_u64 = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    for build_ui in &builders {
        for trial in 0..40 {
            let color = trial % 2 == 0;
            let cols = 20 + (next_u64() as usize % 120);
            let rows = 6 + (next_u64() as usize % 30);
            let mut ui = build_ui().with_color(color);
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
                        assert!(!plan.shown.contains("<追加引数>"), "{}", plan.shown);
                        break;
                    }
                }
            }
        }
    }
}

#[test]
fn multi_agent_mode_switches_specs_prompt_and_preserves_per_agent_state() {
    let make_specs = || {
        [
            claude_spec(&claude_found(), "~/.claude"),
            agy_spec(
                Some(PathBuf::from("/bin/agy-git")),
                Some(PathBuf::from("/bin/agy")),
                Some("gemini-4-neon-high"),
            ),
            codex_spec(
                Some(PathBuf::from("/bin/codex-git")),
                Some(PathBuf::from("/bin/codex")),
                Some("gpt-6.3-astra"),
                Some("high"),
            ),
        ]
    };

    // --default-agent agy + --prompt "- 引き継ぎ内容"
    let mut ui = Ui::new_multi(
        make_specs(),
        Agent::Agy,
        &Overrides {
            account: Some("personal".to_string()),
            permission: Some(Permission::Plan),
            ..Overrides::default()
        },
        vec!["--extra".into()],
        Some("- 引き継ぎ内容".to_string()),
    )
    .unwrap();

    // 初期状態: 先頭「エージェント」項目・agy が選択中・見出しは agent-selector
    assert_eq!(ui.current_agent(), Agent::Agy);
    let f_agy = ui.frame(COLS, ROWS);
    assert!(f_agy.lines[0].text().starts_with("agent-selector   "));
    assert!(f_agy.text().contains("  エージェント"));
    assert_eq!(
        command_text(&f_agy),
        "agy-git [--effort] --model gemini-4-neon-high --mode plan [--remote-control] --extra [+ args] -i '- 引き継ぎ内容'"
    );
    assert_eq!(selected_text(&f_agy), "agy-git");
    let h_agy = f_agy.lines.len();

    // ↑ で claude に切り替え -> --account personal と --permission plan と `\n- 引き継ぎ内容` が反映される
    assert_eq!(ui.handle(Key::Up), Outcome::Continue);
    assert_eq!(ui.current_agent(), Agent::Claude);
    let f_claude = ui.frame(COLS, ROWS);
    assert_eq!(f_claude.lines.len(), h_agy);
    assert!(
        command_text(&f_claude).starts_with(
            "claude-personal --effort high --model claude-opus-5-6 --permission-mode plan [--remote-control] --extra [+ args] "
        ),
        "{}",
        command_text(&f_claude)
    );

    // claude で + キーを押して追加引数を設定
    assert_eq!(ui.handle(Key::Char('+')), Outcome::Continue);
    typed(&mut ui, "--verbose");
    press(&mut ui, &[Key::Enter]);
    // エージェント項目 (左端) へ戻って codex (End) へ切り替え -> plan 非対応なので codex 既定の skip になる
    press(
        &mut ui,
        &[
            Key::Left,
            Key::Left,
            Key::Left,
            Key::Left,
            Key::Left,
            Key::Left,
        ],
    );
    assert_eq!(ui.handle(Key::End), Outcome::Continue);
    assert_eq!(ui.current_agent(), Agent::Codex);
    let f_codex = ui.frame(COLS, ROWS);
    assert_eq!(f_codex.lines.len(), h_agy);
    assert!(
        command_text(&f_codex).contains("--dangerously-bypass-approvals-and-sandbox"),
        "{}",
        command_text(&f_codex)
    );
    assert!(!command_text(&f_codex).contains("--verbose"));

    // Home で再び claude に戻すと、先ほど入力した --verbose と claude-personal が保持されている
    assert_eq!(ui.handle(Key::Home), Outcome::Continue);
    let plan = launched(ui.handle(Key::Enter));
    assert_eq!(plan.program, PathBuf::from("/bin/claude-personal"));
    assert_eq!(
        strs(&plan.args),
        [
            "--effort",
            "high",
            "--model",
            "claude-opus-5-6",
            "--permission-mode",
            "plan",
            "--extra",
            "--verbose",
            "\n- 引き継ぎ内容"
        ]
    );
}

#[test]
fn overrides_for_model_effort_permission_and_disabled_account() {
    // 1) 一覧に無いモデルは「手で打つ」の確定値になり、--effort none・--permission default は「付けない」になる
    let ui = Ui::with_options(
        claude_spec(&claude_found(), "~/.claude"),
        &Overrides {
            account: Some("token1".to_string()),
            permission: Some(Permission::Default),
            effort: Some(EffortOverride::None),
            model: Some(ModelOverride::Named("opus".to_string())),
        },
        Vec::new(),
        Some("hello".to_string()),
    )
    .unwrap();
    let plan = ui.non_interactive_plan().unwrap();
    assert_eq!(plan.program, PathBuf::from("/bin/claude-token1"));
    assert_eq!(strs(&plan.args), ["--model", "opus", "hello"]);

    // 2) PATH に launcher が無いアカウント (work) を --account で明示したときは、素の claude に落ちずエラー / 拒否になる
    let mut ui_missing = Ui::with_options(
        claude_spec(&claude_found(), "~/.claude"),
        &Overrides {
            account: Some("work".to_string()),
            ..Overrides::default()
        },
        Vec::new(),
        None,
    )
    .unwrap();
    assert!(ui_missing.non_interactive_plan().is_err());
    assert_eq!(ui_missing.handle(Key::Enter), Outcome::Continue);
    assert!(ui_missing.frame(COLS, ROWS).text().contains("選べません"));

    // 3) 一覧に無いアカウント名はエラー
    let err = Ui::with_options(
        claude_spec(&claude_found(), "~/.claude"),
        &Overrides {
            account: Some("no-such-acc".to_string()),
            ..Overrides::default()
        },
        Vec::new(),
        None,
    );
    assert!(err.is_err());
}
