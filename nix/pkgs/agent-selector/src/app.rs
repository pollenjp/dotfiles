//! 入口の流れ: サブコマンド (`<claude|agy|codex>`) または `--` と、その前の option (`--emit-line <FILE>`・`--default-agent`・
//! `--prompt`・`--yes`/`-y`・`--account`・`--permission`/`--skip-permissions`/`--no-skip-permissions`・`--effort`・`--model`・
//! `-h`/`--help`・`-V`/`--version`) を解釈 → (`--yes` でなければ端末か確かめる) → エージェント仕様を組み立てる →
//! (`--yes` ならそのまま、でなければ選ぶ画面で) `Plan` を決める → 起こす (`--emit-line` なら、起こさずに 1 行を FILE に書く)。
//!
//! サブコマンド (または `--`) の後ろは一切パースせずそのまま起動コマンドの末尾に付ける (`--help`・`-c`・`-m`・`-p`・`--emit-line`・
//! プロンプト等と衝突しない)。`--emit-line` は shell の function agent-selector (fish・bash は nix/pkgs/agent-selector/shell/。home には
//! modules/agent-selector.nix が置く。PowerShell は win/powershell/dotfiles.ps1) が付け、書かれた 1 行を history に入れてから打つ。
//! 終了コード: 起こしたコマンドのもの / 0 = `-h`/`--help`/`-V`/`--version`・`--emit-line` で 1 行を書いた /
//! 130 = やめた (Esc・Ctrl+C) / 2 = 引数誤り・端末でない / 1 = 端末を扱えない・家が分からない・`--emit-line` の FILE に書けない /
//! 126・127 = 起こせない・コマンドが PATH に無い。

use crate::choice::{self, Agent, EffortOverride, ModelOverride, Overrides, Permission};
use crate::launch;
use crate::term::{self, Term};
use crate::ui::{Outcome, Ui};
use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

/// やめたときの終了コード (Ctrl+C と同じ。fzf も同じ)
pub const CANCELED: i32 = 130;

/// コマンドが PATH に見つからないときの終了コード
pub const NOT_FOUND: i32 = 127;

/// Release の exe に埋める key (crate の git の tree の hash。CI が env で渡す。手元と Nix の build は空)
const KEY: Option<&str> = option_env!("AGENT_SELECTOR_KEY");

/// `Command::Run` のオプション一式。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunOptions {
    /// 位置引数で明示したエージェント (`None` ならサブコマンド省略のエージェント選択モード)
    pub agent: Option<Agent>,
    /// `--default-agent <claude|agy|codex>` (省略時は `None` → 既定 `Agent::Claude`)
    pub default_agent: Option<Agent>,
    /// `--prompt <TEXT>` (エージェント別に起動引数の末尾へ展開する初期プロンプト)
    pub prompt: Option<String>,
    /// `--yes` / `-y` (TUI を開かず即起動)
    pub yes: bool,
    /// `--account`・`--permission`・`--effort`・`--model` の初期値上書き
    pub overrides: Overrides,
    /// サブコマンドまたは `--` の後ろの透過引数
    pub extra: Vec<OsString>,
    /// `--emit-line <FILE>`: 選んでも起こさず、組み立てた 1 行 (`launch::Plan::line`) を FILE に書いて 0 で終わる
    pub emit_line: Option<PathBuf>,
}

impl RunOptions {
    /// 初期対象のエージェント (`agent` → `default_agent` → `Agent::Claude`)
    pub fn target_agent(&self) -> Agent {
        self.agent.or(self.default_agent).unwrap_or(Agent::Claude)
    }
}

/// 引数の解釈結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    Run(RunOptions),
}

/// `--flag <VAL>` または `--flag=<VAL>` の UTF-8 文字列値を取り出す
fn take_str_value<I>(
    iter: &mut I,
    flag: &str,
    inline: Option<&str>,
    missing_msg: &str,
) -> Result<String, String>
where
    I: Iterator<Item = OsString>,
{
    if let Some(v) = inline {
        return Ok(v.to_string());
    }
    let raw = iter.next().ok_or_else(|| missing_msg.to_string())?;
    raw.into_string()
        .map_err(|_| format!("{flag} の値が有効な UTF-8 ではありません"))
}

/// 引数 (`argv[1..]`) を解釈する。サブコマンド (または `--`) より前の option とサブコマンドだけを読み、
/// サブコマンド (または `--`) の後ろは一切パースしない
pub fn parse_args<I, S>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut iter = args.into_iter().map(Into::into);
    let mut opts = RunOptions::default();

    while let Some(arg) = iter.next() {
        let Some(s) = arg.to_str() else {
            return Err(format!(
                "知らないエージェントです: {} (claude | agy | codex)",
                arg.to_string_lossy()
            ));
        };
        if s == "--" {
            opts.extra = iter.collect();
            return Ok(Command::Run(opts));
        }
        if matches!(s, "-h" | "--help") {
            return Ok(Command::Help);
        }
        if matches!(s, "-V" | "--version") {
            return Ok(Command::Version);
        }
        if matches!(s, "-y" | "--yes") {
            opts.yes = true;
            continue;
        }
        if s == "--emit-line" {
            let file = iter.next().filter(|f| !f.is_empty()).ok_or_else(|| {
                "--emit-line の後ろに、1 行を書くファイルを指定してください".to_string()
            })?;
            if opts.emit_line.replace(PathBuf::from(file)).is_some() {
                return Err("--emit-line が 2 つあります".to_string());
            }
            continue;
        }
        if s == "--skip-permissions" {
            if opts
                .overrides
                .permission
                .replace(Permission::Skip)
                .is_some()
            {
                return Err("権限オプションが複数指定されています".to_string());
            }
            continue;
        }
        if s == "--no-skip-permissions" {
            if opts
                .overrides
                .permission
                .replace(Permission::Default)
                .is_some()
            {
                return Err("権限オプションが複数指定されています".to_string());
            }
            continue;
        }

        if s.starts_with('-') {
            let (flag, inline) = match s.strip_prefix("--").and_then(|rest| rest.split_once('=')) {
                Some((_, _)) if s.starts_with("--emit-line=") => {
                    return Err(format!("知らないオプションです: {s}"));
                }
                Some((name, val)) => (format!("--{name}"), Some(val)),
                None => (s.to_string(), None),
            };
            match flag.as_str() {
                "--default-agent" => {
                    let val = take_str_value(
                        &mut iter,
                        "--default-agent",
                        inline,
                        "--default-agent の後ろにエージェント (claude | agy | codex) を指定してください",
                    )?;
                    let agent = Agent::parse(&val).ok_or_else(|| {
                        format!(
                            "--default-agent は claude | agy | codex のどれかを指定してください: {val}"
                        )
                    })?;
                    if opts.default_agent.replace(agent).is_some() {
                        return Err("--default-agent が 2 つあります".to_string());
                    }
                }
                "--prompt" => {
                    let val = take_str_value(
                        &mut iter,
                        "--prompt",
                        inline,
                        "--prompt の後ろに初期プロンプトを指定してください",
                    )?;
                    if val.is_empty() {
                        return Err("--prompt は空にできません".to_string());
                    }
                    if opts.prompt.replace(val).is_some() {
                        return Err("--prompt が 2 つあります".to_string());
                    }
                }
                "--account" => {
                    let val = take_str_value(
                        &mut iter,
                        "--account",
                        inline,
                        "--account の後ろに default またはアカウント名を指定してください",
                    )?;
                    if val.is_empty() {
                        return Err(
                            "--account の後ろに default またはアカウント名を指定してください"
                                .to_string(),
                        );
                    }
                    if let Some(rest) = val.strip_prefix("claude-").filter(|r| !r.is_empty()) {
                        return Err(format!(
                            "--account には claude- を除いた名前を指定してください (--account {rest})"
                        ));
                    }
                    if opts.overrides.account.replace(val).is_some() {
                        return Err("--account が 2 つあります".to_string());
                    }
                }
                "--permission" => {
                    let val = take_str_value(
                        &mut iter,
                        "--permission",
                        inline,
                        "--permission の後ろに権限値を指定してください",
                    )?;
                    let perm = Permission::parse(&val).ok_or_else(|| {
                        format!(
                            "知らない --permission です: {val} (skip | auto | default | accept-edits | plan | workspace-write | read-only)"
                        )
                    })?;
                    if opts.overrides.permission.replace(perm).is_some() {
                        return Err("権限オプションが複数指定されています".to_string());
                    }
                }
                "--effort" => {
                    let val = take_str_value(
                        &mut iter,
                        "--effort",
                        inline,
                        "--effort の後ろに値を指定してください",
                    )?;
                    let eff = EffortOverride::parse(&val).ok_or_else(|| {
                        format!(
                            "知らない --effort です: {val} (none | low | medium | high | xhigh | max | ultra)"
                        )
                    })?;
                    if opts.overrides.effort.replace(eff).is_some() {
                        return Err("--effort が 2 つあります".to_string());
                    }
                }
                "--model" => {
                    let val = take_str_value(
                        &mut iter,
                        "--model",
                        inline,
                        "--model の後ろに none またはモデル名を指定してください",
                    )?;
                    let model = ModelOverride::parse(&val)
                        .map_err(|why| format!("--model の値が不正です ({val}): {why}"))?;
                    if opts.overrides.model.replace(model).is_some() {
                        return Err("--model が 2 つあります".to_string());
                    }
                }
                _ => return Err(format!("知らないオプションです: {s}")),
            }
            continue;
        }

        return match Agent::parse(s) {
            Some(agent) => {
                if opts.default_agent.is_some() {
                    return Err(
                        "--default-agent はサブコマンド (<claude|agy|codex>) を省略するときだけ指定できます"
                            .to_string(),
                    );
                }
                opts.agent = Some(agent);
                opts.extra = iter.collect();
                Ok(Command::Run(opts))
            }
            None => Err(format!(
                "知らないエージェントです: {s} (claude | agy | codex)"
            )),
        };
    }

    Ok(Command::Run(opts))
}

/// 対象エージェントに対する静的な上書きオプション (`--permission`・`--effort`) の整合性を確かめる
pub fn validate_target_overrides(target: Agent, overrides: &Overrides) -> Result<(), String> {
    if let Some(perm) = overrides.permission
        && perm.index_for(target).is_none()
    {
        return Err(format!(
            "{} は --permission {} に対応していません",
            target.name(),
            perm.name()
        ));
    }
    if let Some(eff) = overrides.effort
        && eff.index_for(target).is_none()
    {
        return Err(format!(
            "{} は --effort {} に対応していません",
            target.name(),
            eff.name()
        ));
    }
    Ok(())
}

/// 使い方
pub fn usage() -> &'static str {
    "使い方:\n\
  agent-selector [OPTIONS] [<claude|agy|codex>] [EXTRA_ARGS...]\n\
  agent-selector [OPTIONS] -- [EXTRA_ARGS...]\n\
\n\
サブコマンド (省略時は先頭にエージェント選択項目を表示):\n\
  claude    Claude Code (略語 c / cs・別名 claude-selector)\n\
  agy       Antigravity CLI (略語 a・別名 agy-selector)\n\
  codex     Codex CLI (略語 x・別名 codex-selector)\n\
\n\
オプション (サブコマンドまたは -- より前だけを解釈。後ろは起動コマンドへそのまま透過):\n\
  --default-agent <claude|agy|codex>\n\
                      サブコマンド省略時の初期エージェント (既定: claude)\n\
  --prompt <TEXT>     初期プロンプトをエージェント別の形式で末尾へ付与 (claude/codex は位置引数、agy は -i <TEXT>)\n\
  -y, --yes           選ぶ画面を出さずに即起動 (--emit-line 指定時は 1 行を FILE に書いて終了)\n\
  --account <default|<名前>>\n\
                      claude のアカウント初期選択 (default = 素の claude、<名前> = claude-<名前>)\n\
  --permission <skip|auto|default|accept-edits|plan|workspace-write|read-only>\n\
                      権限 / サンドボックスの初期選択\n\
  --skip-permissions  --permission skip の別名\n\
  --no-skip-permissions\n\
                      --permission default の別名\n\
  --effort <none|low|medium|high|xhigh|max|ultra>\n\
                      effort の初期選択 (none = 付けない)\n\
  --model <none|<モデル名>>\n\
                      モデルの初期選択 (none = 付けない、一覧外は手入力の確定値)\n\
  --emit-line <FILE>  選んでも起こさず、組み立てた 1 行を FILE に書いて 0 で終わる (shell の function が history に入れてから打つ)\n\
  -h, --help          使い方を表示\n\
  -V, --version       バージョンと Release の key を表示"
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
    let opts = match cmd {
        Command::Help => {
            println!("{}", usage());
            return 0;
        }
        Command::Version => {
            println!("{}", version());
            return 0;
        }
        Command::Run(opts) => opts,
    };

    let target = opts.target_agent();
    if let Err(why) = validate_target_overrides(target, &opts.overrides) {
        eprintln!("agent-selector: {why}");
        return 2;
    }

    if !opts.yes && (!std::io::stdin().is_terminal() || !std::io::stdout().is_terminal()) {
        eprintln!(
            "agent-selector: 端末で打ってください (矢印キーで選ぶ画面を出すので、入力と出力が端末のときだけ動きます)。選ばずに起こすなら --yes を付けるか {} を直に打ちます。",
            target.name()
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
    let claude_cfg = std::env::var_os("CLAUDE_CONFIG_DIR");

    // 固定エージェントまたは --yes で対象が claude 以外のとき、--account は note を出して無視する
    if (opts.agent.is_some() || opts.yes)
        && target != Agent::Claude
        && let Some(acc) = &opts.overrides.account
    {
        eprintln!(
            "agent-selector: note: {} では --account ({acc}) は使わないため無視します",
            target.name()
        );
    }

    let ui_result = if opts.agent.is_some() || opts.yes {
        let spec = choice::spec_for(target, &home, path.as_deref(), claude_cfg);
        Ui::with_options(spec, &opts.overrides, opts.extra, opts.prompt)
    } else {
        let specs = choice::specs_for_all(&home, path.as_deref(), claude_cfg);
        Ui::new_multi(specs, target, &opts.overrides, opts.extra, opts.prompt)
    };
    let mut ui = match ui_result {
        Ok(u) => u,
        Err(why) => {
            eprintln!("agent-selector: {why}");
            return 2;
        }
    };

    if opts.yes {
        let plan = match ui.non_interactive_plan() {
            Ok(p) => p,
            Err(why) => {
                eprintln!("agent-selector: {why}");
                return NOT_FOUND;
            }
        };
        if let Some(file) = &opts.emit_line {
            match plan.line() {
                Some(line) => return emit(file, &line),
                None => eprintln!(
                    "agent-selector: 引数を shell の 1 行に書き表せないので、history に入れずにそのまま起こします"
                ),
            }
        }
        return launch::run(&plan);
    }

    // NO_COLOR なら色を付けない (選んでいる項目は ui が字の前後に印を付けて見せる)
    let color = std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
    ui = ui.with_color(color);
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
                    ui.current_agent().name()
                );
                return CANCELED;
            }
            Outcome::Launch(plan) => {
                let _ = term.finish(Some(&format!("$ {}", plan.shown)));
                if let Some(file) = &opts.emit_line {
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
