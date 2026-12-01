//! 起こす。unix は exec で選んだコマンドに置き換わる (終了コードもシグナルもそのコマンドのもの)。Windows には exec が無いので、
//! 子 process で起こして待ち、その終了コードで終わる (runner の launcher の win/runner/src/launcher.rs と同じ考え)。
//!
//! `claude-<名前>`・`agy-git`・`codex-git` は PATH で見つけた launcher をそのまま起こす (CLAUDE_CONFIG_DIR・token・GIT_CONFIG_* などの
//! env は launcher が決める)。unix の launcher (nix/pkgs/claude-account) は呼ばれた名前 ($0) でアカウントを決めるので、symlink を辿らずに
//! PATH の名前のパスで起こす。
//!
//! `--emit-line` (shell の function から呼ばれたとき) は起こさず、[`Plan::line`] を shell に渡す (app)。shell は名前 (`claude-<名前>` など)
//! を PATH で引いて打つので、launcher は同じ名前で呼ばれる。

use crate::quote;
use std::ffi::OsString;
use std::path::PathBuf;

/// 起こすもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// コマンドの名前 (`claude`・`claude-<名前>`・`agy-git`・`agy`・`codex-git`・`codex`)
    pub name: String,
    /// PATH で見つけたコマンド (`name` の実行ファイル)
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// 見せる形のコマンド行 (コマンドの名前と引数。`quote::command_line`)
    pub shown: String,
}

impl Plan {
    /// shell に打たせる 1 行 (`quote::shell_line`。名前と引数を、この OS の shell の書き方で)。打ち直しても同じ引数にならない
    /// (書き表せない引数がある) なら None。書き表せるときは `shown` と同じ字
    pub fn line(&self) -> Option<String> {
        quote::shell_line(&self.name, &self.args)
    }
}

/// 起こす。unix は戻らない (起こせなければ 126・127)。Windows は子の終了コード (起こせなければ 1)
pub fn run(plan: &Plan) -> i32 {
    run_os(plan)
}

#[cfg(unix)]
fn run_os(plan: &Plan) -> i32 {
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new(&plan.program)
        .args(&plan.args)
        .exec();
    eprintln!(
        "agent-selector: {} を起こせません ({err})",
        plan.program.display()
    );
    if err.kind() == std::io::ErrorKind::NotFound {
        127
    } else {
        126
    }
}

#[cfg(not(unix))]
fn run_os(plan: &Plan) -> i32 {
    #[cfg(windows)]
    let _ = console_ctrl::pass_to_children();
    match std::process::Command::new(&plan.program)
        .args(&plan.args)
        .status()
    {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            eprintln!(
                "agent-selector: {} を起こせません ({e})",
                plan.program.display()
            );
            1
        }
    }
}

/// Ctrl+C・Ctrl+Break を agent-selector の中では受け流す (console の Ctrl+C は同じ console の process に全部届く。子のエージェントが
/// 受けて扱い、agent-selector だけが先に落ちないように)。win/runner/src/launcher.rs の `console_ctrl` と同じ形 (TRUE を返す handler の
/// 登録は子に引き継がれない。`SetConsoleCtrlHandler(NULL, TRUE)` は「Ctrl+C を無視する」印を子に引き継がせ、子が Ctrl+C を
/// 受けなくなるので使わない)。この crate で unsafe を書くのはこの module だけ (Cargo.toml の `unsafe_code = "deny"` の例外)。
#[cfg(windows)]
#[allow(unsafe_code)]
mod console_ctrl {
    const CTRL_C_EVENT: u32 = 0;
    const CTRL_BREAK_EVENT: u32 = 1;

    // BOOL WINAPI SetConsoleCtrlHandler(PHANDLER_ROUTINE HandlerRoutine, BOOL Add)
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<extern "system" fn(u32) -> i32>, add: i32) -> i32;
    }

    /// HandlerRoutine (BOOL WINAPI HandlerRoutine(DWORD dwCtrlType))。受け流すときは TRUE (1)。閉じる・ログオフ・シャットダウンは
    /// FALSE を返して既定の扱い (終わる) に任せる
    extern "system" fn handler(ctrl_type: u32) -> i32 {
        i32::from(matches!(ctrl_type, CTRL_C_EVENT | CTRL_BREAK_EVENT))
    }

    /// handler を登録する。登録できたら true
    pub fn pass_to_children() -> bool {
        // SAFETY: handler は 'static な extern "system" の関数で、形は HandlerRoutine と同じ (DWORD を受けて BOOL を返し、panic しない)。
        // 登録は process が終わるまで外さない
        unsafe { SetConsoleCtrlHandler(Some(handler), 1) != 0 }
    }
}
