//! 画面の一番下で答えを待っている確認の見分け。
//!
//! ## 確かめること
//!
//! - 3 つの CLI の実物の画面 (今の版・前の版・狭い画面) で、肯定の選択肢がカーソルの何個下にあるかを読む
//! - 似ているが別の確認 (ログイン・bypass permissions だけの注意書き・道具の許可・hook の見直し・制限つきで開く) と、カーソルや
//!   選択肢の位置が決まらない信頼の確認は、答えてはいけない確認 ([`Dialog::Other`]) にする
//! - 動いている画面・入力欄・shell の画面・上に残った (答え終わった・会話に引用された) 確認は、今の確認とみない

use pjp_core::hub_config::HubCli::{self, Agy, Claude, Codex};

use super::super::screens as s;
use super::{Dialog, read};

const ALL: [HubCli; 3] = [Claude, Agy, Codex];

fn trust(down: usize) -> Option<Dialog> {
    Some(Dialog::Trust { down })
}

#[test]
fn reads_real_trust_screens_and_the_distance_to_yes() {
    for (what, cli, screen, down) in [
        ("agy", Agy, s::AGY_TRUST, 0),
        ("claude の worktree", Claude, s::CLAUDE_REPOSITORY, 1),
        (
            "claude の worktree で down を押した後",
            Claude,
            s::CLAUDE_REPOSITORY_ON_YES,
            0,
        ),
        ("claude のフォルダ", Claude, s::CLAUDE_FOLDER, 1),
        ("claude の狭い画面", Claude, s::CLAUDE_NARROW, 1),
        ("claude の枠つき", Claude, s::CLAUDE_BOXED, 0),
        (
            "claude の bypass の注意書きつき",
            Claude,
            s::CLAUDE_SAFETY_CHECK_WITH_BYPASS,
            1,
        ),
        ("codex", Codex, s::CODEX_FOLDER, 0),
        ("codex の狭い画面", Codex, s::CODEX_NARROW, 0),
        ("codex の You are in の形", Codex, s::CODEX_DIRECTORY, 0),
        ("codex の Yes, allow の形", Codex, s::CODEX_ALLOW, 0),
    ] {
        assert_eq!(read(cli, screen), trust(down), "{what}");
    }
}

/// Windows の端末から読んだ画面 (行末が CRLF・`C:\…` のパス) でも同じに読む。
#[test]
fn reads_windows_screens() {
    let win = |screen: &str| {
        screen
            .replace(
                "/home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b",
                r"C:\Users\u\.herdr\worktrees\h\hc-calm-cedar-0a1b",
            )
            .replace("/home/u/h", r"C:\Users\u\h")
            .replace('\n', "\r\n")
    };
    assert_eq!(read(Agy, &win(s::AGY_TRUST)), trust(0));
    assert_eq!(read(Claude, &win(s::CLAUDE_REPOSITORY)), trust(1));
    let codex = win(s::CODEX_FOLDER).replace(
        "enter continue · esc back · ^c quit",
        "enter continue and create sandbox · esc quit",
    );
    assert_eq!(read(Codex, &codex), trust(0));
}

/// 選択肢つきでも、フォルダの信頼でない確認には答えさせない。どの CLI として読んでも同じ。
#[test]
fn other_dialogs_are_not_to_be_answered() {
    for (what, screen) in [
        ("agy のログイン", s::AGY_SIGN_IN),
        ("claude の bypass だけ", s::CLAUDE_BYPASS_ONLY),
        ("claude の道具の許可", s::CLAUDE_PERMISSION),
        ("codex の hook の見直し", s::CODEX_HOOKS),
        ("codex の制限つき", s::CODEX_RESTRICTED),
    ] {
        for cli in ALL {
            assert_eq!(
                read(cli, screen),
                Some(Dialog::Other),
                "{what} ({})",
                cli.name()
            );
        }
    }
}

/// 答えを待っていない画面 (動いている・入力欄・起動の途中・shell) は、確認とみない。
#[test]
fn screens_without_a_waiting_dialog_are_none() {
    let quoted =
        "● 新しい worktree では「Do you trust the contents of this project?」と聞かれます。\n\n❯\n";
    for (what, screen) in [
        ("claude が動いている", s::CLAUDE_WORKING),
        ("claude の未ログインの入力欄", s::CLAUDE_NOT_LOGGED_IN),
        ("codex が動いている", s::CODEX_WORKING),
        ("codex の表紙", s::CODEX_SPLASH),
        ("問いを引用した返事と空の入力欄", quoted),
        (
            "字下げした出力の続く shell",
            "❯ agent-selector --yes agy\n  起動しています\n",
        ),
        (
            "番号つきの箇条書き",
            " Please verify:\n\n   1. Run the login command\n   2. Or unset the variable\n",
        ),
        ("空の画面", ""),
        ("空行だけ", "\n\n  \n"),
    ] {
        for cli in ALL {
            assert_eq!(read(cli, screen), None, "{what} ({})", cli.name());
        }
    }
}

/// 肯定の文言の違う CLI の信頼の確認は、答えてよい形に読まない (agy と Claude Code は同じ文言を使う。取り違えは、エージェントの名前で
/// 防ぐ)。
#[test]
fn a_trust_screen_with_the_wording_of_another_cli_is_not_to_be_answered() {
    for (cli, screen) in [
        (Agy, s::CODEX_FOLDER),
        (Agy, s::CLAUDE_REPOSITORY),
        (Agy, s::CLAUDE_BOXED),
        (Claude, s::CODEX_FOLDER),
        (Claude, s::CODEX_DIRECTORY),
        (Codex, s::AGY_TRUST),
        (Codex, s::CLAUDE_FOLDER),
    ] {
        assert_eq!(
            read(cli, screen),
            Some(Dialog::Other),
            "{}: {screen}",
            cli.name()
        );
    }
}

#[test]
fn a_trust_screen_whose_selection_cannot_be_told_is_not_to_be_answered() {
    let edit = |screen: &str, from: &str, to: &str| {
        assert!(screen.contains(from), "見本に {from:?} が無い");
        screen.replace(from, to)
    };
    for (what, cli, screen) in [
        (
            "カーソルが無い",
            Agy,
            edit(s::AGY_TRUST, "> Yes, I trust", "  Yes, I trust"),
        ),
        (
            "カーソルが 2 つ",
            Agy,
            edit(s::AGY_TRUST, "  No, exit", "> No, exit"),
        ),
        (
            "肯定がカーソルより上",
            Codex,
            edit(
                s::CODEX_FOLDER,
                "› 1. Trust and continue\n  2. Back",
                "  1. Trust and continue\n› 2. Back",
            ),
        ),
        (
            "肯定が 2 つ",
            Claude,
            edit(
                s::CLAUDE_FOLDER,
                "   Yes, I trust this folder\n",
                "   Yes, I trust this folder\n   Yes, I trust this folder and its repository\n",
            ),
        ),
        (
            "肯定の続きに知らない文がある",
            Claude,
            edit(
                s::CLAUDE_FOLDER,
                "   Yes, I trust this folder\n",
                "   Yes, I trust this folder\n   and every folder above it\n",
            ),
        ),
        (
            "番号つきの肯定の続きに知らない文がある",
            Codex,
            edit(
                s::CODEX_DIRECTORY,
                "› 1. Yes, continue\n",
                "› 1. Yes, continue\n     and turn off the sandbox\n",
            ),
        ),
        (
            "選択肢が 1 つしか無い",
            Agy,
            edit(s::AGY_TRUST, "  No, exit\n", ""),
        ),
        (
            "選択肢の文言が知らないもの",
            Agy,
            edit(s::AGY_TRUST, "Yes, I trust this folder", "Proceed"),
        ),
        (
            "カーソルと肯定の間に知らない選択肢がある",
            Claude,
            edit(
                s::CLAUDE_FOLDER,
                " ❯ No, exit\n",
                " ❯ No, exit\n   Open without settings\n",
            ),
        ),
    ] {
        assert_eq!(read(cli, &screen), Some(Dialog::Other), "{what}");
    }
}

/// 番号つきなら、間の選択肢の文言を知らなくても、番号の差で位置が決まる。
#[test]
fn counts_numbered_options_between_cursor_and_yes() {
    let screen = s::CLAUDE_SAFETY_CHECK_WITH_BYPASS.replace(
        "   2. Yes, I trust this folder\n",
        "   2. Review the folder\n   3. Yes, I trust this folder\n",
    );
    assert_eq!(read(Claude, &screen), trust(2));
    // 番号が飛んでいれば (間の行を読み落としている)、位置を決めない
    let gap = screen.replace("   2. Review the folder\n", "");
    assert_eq!(read(Claude, &gap), Some(Dialog::Other));
}

/// 答え終わって上に残った確認・会話に引用された確認は、下に入力欄や別の文があるので、今の確認とみない。
#[test]
fn ignores_a_trust_screen_that_is_no_longer_the_active_dialog() {
    assert_eq!(read(Agy, s::AGY_WORKING), None);
    for (cli, screen) in [
        (Agy, s::AGY_TRUST),
        (Claude, s::CLAUDE_REPOSITORY),
        (Codex, s::CODEX_FOLDER),
    ] {
        let with_input = format!("{screen}\n────────────\n❯ \n────────────\n  model-a\n");
        assert_eq!(read(cli, &with_input), None, "{}", cli.name());
        let scrolled = format!("{screen}\n1 行目\n2 行目\n3 行目\n4 行目\n5 行目\n");
        assert_eq!(read(cli, &scrolled), None, "{}", cli.name());
    }
}

/// 選択肢の文言だけが合っていて、信頼を問う文が無ければ、信頼の確認とみない。
#[test]
fn needs_the_trust_question_above_the_options() {
    let screen = "\
 The network is unreachable. Try again?

 › 1. Yes, continue
   2. No, quit

 Press enter to continue
";
    assert_eq!(read(Codex, screen), Some(Dialog::Other));
    let screen =
        " Install the update?\n\n ❯ 1. Yes, proceed\n   2. No, exit\n\n Enter to confirm\n";
    assert_eq!(read(Claude, screen), Some(Dialog::Other));
}

/// 上に残った信頼の問いを、その下に出た別の確認の問いと取り違えない (選択肢の文言が同じでも)。
#[test]
fn does_not_borrow_the_question_of_an_earlier_dialog() {
    let screen = format!(
        "{}\n The network is unreachable. Try again?\n\n › 1. Yes, continue\n   2. No, quit\n\n Press enter to continue\n",
        s::CODEX_DIRECTORY
    );
    assert_eq!(read(Codex, &screen), Some(Dialog::Other));
}

/// 空行を挟まずに続く 2 つの確認では、下の方を読む。
#[test]
fn reads_the_lower_of_two_dialogs_without_a_blank_row_between() {
    let screen = format!(
        "{}  Allow command rm -rf build?\n› 1. Yes\n  2. No\n",
        s::CODEX_NARROW
    );
    assert_eq!(read(Codex, &screen), Some(Dialog::Other));
    let screen = format!(
        "{} Install it?\n ❯ No, exit\n   Yes, I accept\n",
        s::CLAUDE_NARROW
    );
    assert_eq!(read(Claude, &screen), Some(Dialog::Other));
}

/// 操作の案内が折り返して、選択肢の文言と同じ 1 語 (cancel・quit) だけの行ができても、選択肢と読まない。
#[test]
fn a_wrapped_hint_is_not_an_option() {
    let screen = s::CLAUDE_REPOSITORY.replace("esc to cancel\n", "esc to\n cancel\n");
    assert_eq!(read(Claude, &screen), trust(1));
    let screen = s::CODEX_FOLDER.replace(
        "enter continue · esc back · ^c quit\n",
        "enter continue and create sandbox · esc\n  quit\n",
    );
    assert_eq!(read(Codex, &screen), trust(0));
}

/// 番号も知っている文言も無い確認は、下の操作の案内 (enter で決める) で見分ける。
#[test]
fn a_dialog_with_unknown_options_is_recognized_by_its_hint() {
    let screen = "\
 New MCP server found in .mcp.json: demo

 ❯ Use this MCP server
   Continue without using this MCP server

 Enter to confirm · Esc to cancel
";
    for cli in ALL {
        assert_eq!(read(cli, screen), Some(Dialog::Other), "{}", cli.name());
    }
    // 書きかけの複数行の入力欄は、確認ではない
    for below in [
        "? for shortcuts · esc to interrupt",
        "Agent Command Center · select a task",
    ] {
        let draft = format!(" ❯ 1 行目\n   2 行目\n\n  {below}\n");
        for cli in ALL {
            assert_eq!(read(cli, &draft), None, "{below} ({})", cli.name());
        }
    }
}

/// エージェントが終わって、信頼の確認の字の下に shell の行が出た画面は、確認とみない (Enter を押すと shell に入る)。
#[test]
fn a_shell_prompt_below_the_dialog_means_it_is_over() {
    for prompt in [
        r"PS C:\Users\u\.herdr\worktrees\h\hc-calm-cedar-0a1b> rm -r build",
        r"C:\Users\u\h>",
        "❯ rm -rf build",
    ] {
        let screen = format!("{}{prompt}\n", s::AGY_TRUST);
        assert!(
            !matches!(read(Agy, &screen), Some(Dialog::Trust { .. })),
            "{prompt}"
        );
    }
}

#[test]
fn survives_absurd_option_numbers() {
    let screen = s::CLAUDE_SAFETY_CHECK_WITH_BYPASS.replace("❯ 1. ", "❯ 4294967295. ");
    assert_eq!(read(Claude, &screen), Some(Dialog::Other));
    let screen = s::CLAUDE_SAFETY_CHECK_WITH_BYPASS.replace("❯ 1. ", "❯ 99999999999. ");
    assert!(!matches!(read(Claude, &screen), Some(Dialog::Trust { .. })));
}
