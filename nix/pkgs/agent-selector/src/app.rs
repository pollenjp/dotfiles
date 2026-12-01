//! 入口の流れ: サブコマンド (`<claude|agy|codex>`) とその前の option (`--emit-line <FILE>`・`-h`/`--help`・`-V`/`--version`) を
//! 解釈 → 端末か確かめる → エージェント仕様を組み立てる → 選ぶ画面 → 起こす (`--emit-line` なら、起こさずに 1 行を FILE に書く)。
//!
//! サブコマンドの後ろは一切パースせずそのまま起動コマンドの末尾に付ける (`--help`・`-c`・`-m`・`-p`・`--emit-line`・プロンプト等と
//! 衝突しない)。`--emit-line` は shell の function agent-selector (fish・bash は nix/pkgs/agent-selector/shell/。home には
//! modules/agent-selector.nix が置く。PowerShell は win/powershell/dotfiles.ps1) が付け、書かれた 1 行を history に入れてから打つ。
//! 終了コード: 起こしたコマンドのもの / 0 = `-h`/`--help`/`-V`/`--version`・`--emit-line` で 1 行を書いた /
//! 130 = やめた (Esc・Ctrl+C) / 2 = 引数誤り・端末でない / 1 = 端末を扱えない・家が分からない・`--emit-line` の FILE に書けない /
//! 126・127 = 起こせない (unix)。

use crate::choice::{self, Agent};
use crate::launch;
use crate::term::{self, Term};
use crate::ui::{Outcome, Ui};
use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

/// やめたときの終了コード (Ctrl+C と同じ。fzf も同じ)
pub const CANCELED: i32 = 130;

/// Release の exe に埋める key (crate の git の tree の hash。CI が env で渡す。手元と Nix の build は空)
const KEY: Option<&str> = option_env!("AGENT_SELECTOR_KEY");

/// 引数の解釈結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    Run {
        agent: Agent,
        extra: Vec<OsString>,
        /// `--emit-line <FILE>`: 選んでも起こさず、組み立てた 1 行 (`launch::Plan::line`) を FILE に書いて 0 で終わる
        emit_line: Option<PathBuf>,
    },
}

/// 引数 (`argv[1..]`) を解釈する。サブコマンドより前の option (`--emit-line <FILE>`・`-h`/`--help`・`-V`/`--version`) と
/// サブコマンドだけを読み、サブコマンドの後ろは一切パースしない
pub fn parse_args<I, S>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut iter = args.into_iter().map(Into::into);
    let mut emit_line: Option<PathBuf> = None;
    loop {
        let Some(arg) = iter.next() else {
            return Err("エージェントを指定してください (claude | agy | codex)".to_string());
        };
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("-V" | "--version") => return Ok(Command::Version),
            Some("--emit-line") => {
                let file = iter.next().filter(|f| !f.is_empty()).ok_or_else(|| {
                    "--emit-line の後ろに、1 行を書くファイルを指定してください".to_string()
                })?;
                if emit_line.replace(PathBuf::from(file)).is_some() {
                    return Err("--emit-line が 2 つあります".to_string());
                }
            }
            Some(s) => {
                return match Agent::parse(s) {
                    Some(agent) => Ok(Command::Run {
                        agent,
                        extra: iter.collect(),
                        emit_line,
                    }),
                    None => Err(format!(
                        "知らないエージェントです: {s} (claude | agy | codex)"
                    )),
                };
            }
            None => {
                return Err(format!(
                    "知らないエージェントです: {} (claude | agy | codex)",
                    arg.to_string_lossy()
                ));
            }
        }
    }
}

/// 使い方
pub fn usage() -> &'static str {
    "使い方: agent-selector [--emit-line <FILE>] <claude|agy|codex> [EXTRA_ARGS...]\n\
\n\
サブコマンド:\n\
  claude    Claude Code (略語 c / cs・別名 claude-selector)\n\
  agy       Antigravity CLI (略語 a・別名 agy-selector)\n\
  codex     Codex CLI (略語 x・別名 codex-selector)\n\
\n\
オプション (サブコマンドより前だけを解釈。サブコマンドの後ろは起動コマンドへそのまま透過):\n\
  --emit-line <FILE>  選んでも起こさず、組み立てた 1 行を FILE に書いて 0 で終わる (shell の function が history に入れてから打つ)\n\
  -h, --help      使い方を表示\n\
  -V, --version   バージョンと Release の key を表示"
}

/// バージョン文字列 (`release_bin` が 2 行目の `key=<40字>` を読む)
pub fn version() -> String {
    format!(
        "agent-selector {}\nkey={}",
        env!("CARGO_PKG_VERSION"),
        KEY.unwrap_or("")
    )
}

pub fn main() -> i32 {
    let cmd = match parse_args(std::env::args_os().skip(1)) {
        Ok(c) => c,
        Err(why) => {
            eprintln!("agent-selector: {why}\n\n{}", usage());
            return 2;
        }
    };
    let (agent, extra, emit_line) = match cmd {
        Command::Help => {
            println!("{}", usage());
            return 0;
        }
        Command::Version => {
            println!("{}", version());
            return 0;
        }
        Command::Run {
            agent,
            extra,
            emit_line,
        } => (agent, extra, emit_line),
    };
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        eprintln!(
            "agent-selector: 端末で打ってください (矢印キーで選ぶ画面を出すので、入力と出力が端末のときだけ動きます)。選ばずに起こすなら {} を直に打ちます。",
            agent.name()
        );
        return 2;
    }
    let Some(home) = home_dir() else {
        eprintln!(
            "agent-selector: 家のディレクトリが分かりません (環境変数 {} が無い)",
            home_var()
        );
        return 1;
    };
    let path = std::env::var_os("PATH");
    let spec = choice::spec_for(
        agent,
        &home,
        path.as_deref(),
        std::env::var_os("CLAUDE_CONFIG_DIR"),
    );
    // NO_COLOR なら色を付けない (選んでいる項目は ui が字の前後に印を付けて見せる)
    let color = std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
    let mut ui = Ui::new(spec, extra).with_color(color);
    term::install_panic_hook();
    let mut term = match Term::start(color) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("agent-selector: 端末を raw mode にできません ({e})");
            return 1;
        }
    };
    loop {
        let (cols, rows) = term.size();
        let key = term
            .draw(&ui.frame(cols, rows))
            .and_then(|()| term.read_key());
        let key = match key {
            Ok(Some(k)) => k,
            Ok(None) => continue,
            Err(e) => {
                let _ = term.finish(None);
                eprintln!("agent-selector: 端末を読み書きできません ({e})");
                return 1;
            }
        };
        match ui.handle(key) {
            Outcome::Continue => {}
            Outcome::Cancel => {
                let _ = term.finish(None);
                eprintln!(
                    "agent-selector: やめました ({} は起こしていません)",
                    agent.name()
                );
                return CANCELED;
            }
            Outcome::Launch(plan) => {
                let _ = term.finish(Some(&format!("$ {}", plan.shown)));
                if let Some(file) = &emit_line {
                    match plan.line() {
                        Some(line) => return emit(file, &line),
                        None => eprintln!(
                            "agent-selector: 引数を shell の 1 行に書き表せないので、history に入れずにそのまま起こします"
                        ),
                    }
                }
                return launch::run(&plan);
            }
        }
    }
}

/// `--emit-line` の FILE に 1 行を書く (改行は付けない。shell の function が読み、history に入れてから打つ)。書けなければ 1
/// (function は 0 のときだけ FILE を読むので、書きかけの FILE は打たれない)
fn emit(file: &Path, line: &str) -> i32 {
    match std::fs::write(file, line) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!(
                "agent-selector: 組み立てた行を {} に書けません ({e})",
                file.display()
            );
            1
        }
    }
}

/// 家を指す環境変数 (Windows は runner と同じく USERPROFILE)
fn home_var() -> &'static str {
    if cfg!(windows) { "USERPROFILE" } else { "HOME" }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os(home_var())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}
