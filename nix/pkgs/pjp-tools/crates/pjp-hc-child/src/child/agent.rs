//! 送る前の守り: 相手の端末でエージェント (Claude Code・Antigravity `agy`・Codex CLI `codex`) が動いているかを、`hc get <端末> --json` の
//! `status` (OSC 7501 の報告) と `foreground` (前面のプロセス) で見分ける。Windows の手元の端末は、前面のプロセスの子孫も見る。
//!
//! Claude が終わった (落ちた・core が止まって立て直した) 端末は、hc の keep で中身が shell に替わり、名前・label・住所・
//! `turn` は前のまま残る。`argv` と `foreground` は shell になり、`status` は null、`reported` は false になる (hc 0.1.21 で、
//! 本物の子の端末と、自分専用の core で落とした偽の claude の両方で見た)。そこへ文を送ると shell が 1 行ずつコマンドとして
//! 打つので、送る前に確かめる。
//!
//! Windows の hc (0.1.21) は、pwsh の端末の中で claude が動いている間も、`foreground` に端末の根の `pwsh.exe` を出す (herdr-app の
//! ハブの会話は、根の pwsh → launcher (`claude-personal.exe` など) → `claude.exe`)。状態の報告は claude が `/exit` で終わると消えたが、
//! hc の手引きは Windows と PowerShell で報告が残りうると書く (claude が落ちたときなど)。報告だけで見ると、claude の終わった pwsh に
//! 文を打ち込みうる。そこで、このマシンが Windows で端末が手元 (住所に `<machine>/` が無い) なら、前面のプロセス (`foreground.pid`、
//! 無ければ `pid`) の子孫の実行ファイル名を引き、エージェントがいるかで決める (報告の有る無しによらない)。ほかのマシンの端末は、
//! そのマシンの process を引く口が hc に無い (`hc get` は子孫を出さず、`hc exec --on` は `hc machine add` した machine にしか打てない。
//! 子のマシンからハブの Windows へは打てない) ので、報告で見る今の形のまま (届かなくならない側)。子孫を引けないときも今の形に戻る。
//!
//! | 端末 | 前面がエージェント | 見るもの |
//! | --- | --- | --- |
//! | どこでも | はい | 動いている |
//! | Windows の手元 | いいえ | 子孫にエージェントがいれば動いている、いなければ動いていない (引けない・子孫に wsl・ssh がいるなら下の行) |
//! | ほか (Linux・ほかのマシン) | いいえ | 報告があれば動いている、無ければ動いていない |
//!
//! 画面の字 (prompt・status line) では見分けない。hc の手引きが画面の字から状態を推さないよう言い、`restore_screen` を
//! 入れた core は前の program の画面を新しい shell の上に出し、prompt と status line の形は人の設定で変わる。

use serde_json::{Map, Value};

use crate::hc::Runner;

/// 相手の端末のエージェント。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Agent {
    /// 動いている (前面のプロセスか、Windows の手元の端末では前面の子孫がエージェント、か状態を報告している)。
    Running,
    /// 端末が終わっている (終了コード。`?` は分からない)。hc send も断る。
    Finished(String),
    /// 生きた端末の前面に、エージェントでないプロセスがいる (前面のプロセスの名前と、動いていないと見たわけ)。
    Other { front: String, why: NotRunning },
    /// 見分けられない (わけ)。
    Unknown(String),
}

/// 前面がエージェントでない端末を、動いていないと見たわけ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotRunning {
    /// 状態の報告 (OSC 7501) が無い。
    NoReport,
    /// Windows の手元の端末で、前面のプロセスの子孫にエージェントがいない (状態の報告があったか)。
    NoAgentBelow { reported: bool },
}

impl NotRunning {
    /// 断る文に入れる、わけの句 (「前面のプロセスが pwsh.exe で、」に続く)。
    pub(super) fn text(self) -> &'static str {
        match self {
            Self::NoReport => "状態の報告 (OSC 7501) が無い",
            Self::NoAgentBelow { reported: true } => {
                "その子孫にエージェント (claude・agy・codex の実行ファイル) がいない (Windows の手元の端末。状態の報告は残っているが、\
                 エージェントが落ちると残りうる)"
            }
            Self::NoAgentBelow { reported: false } => {
                "その子孫にエージェント (claude・agy・codex の実行ファイル) がおらず、状態の報告 (OSC 7501) も無い (Windows の手元の端末)"
            }
        }
    }

    /// `pjp child ls` の括弧の中に足す短い句 (前面の名前の後ろ)。
    fn brief(self) -> &'static str {
        match self {
            Self::NoReport => "",
            Self::NoAgentBelow { .. } => "、子孫にもいない",
        }
    }
}

impl Agent {
    /// 動いていない端末の、`pjp child ls` の括弧の中 (`前面 pwsh.exe、子孫にもいない`)。動いていない端末でなければ None。
    pub(super) fn ls_detail(&self) -> Option<String> {
        match self {
            Self::Other { front, why } => Some(format!("前面 {front}{}", why.brief())),
            _ => None,
        }
    }
}

/// `hc get <端末> --json` の答えから見分ける。Windows の手元の端末は、`r` で前面のプロセスの子孫を引く。
pub(super) fn agent_of(r: &dyn Runner, term: &Value) -> Agent {
    if crate::hc::finished(term) {
        let code = term["exit_code"]
            .as_i64()
            .map_or("?".to_owned(), |c| c.to_string());
        return Agent::Finished(code);
    }
    let fg = term.get("foreground").and_then(Value::as_object);
    // 報告しないエージェント (立てた直後・報告しない立てられ方) も、前面にいれば動いている
    if fg.is_some_and(is_agent) {
        return Agent::Running;
    }
    // 状態の報告 (OSC 7501 の root の record) は、program が終わる・root の対話 shell が前面に戻ると消える (hc の手引き)。
    // core の立て直し (hc server restart) では残る。Windows と PowerShell では残りうる (hc の手引き)
    let reported = term["status"]["state"].as_str().is_some();
    if let Some(below) = agents_below(r, term, fg) {
        return if below {
            Agent::Running
        } else {
            Agent::Other {
                front: front_name(fg),
                why: NotRunning::NoAgentBelow { reported },
            }
        };
    }
    if reported {
        return Agent::Running;
    }
    match fg {
        Some(_) => Agent::Other {
            front: front_name(fg),
            why: NotRunning::NoReport,
        },
        // hc 0.1.21 は前面が無いと foreground を省く。生きた端末で reason が付いているのは、program が落ちて、hc が
        // shell に替えている途中 (落とした直後の 1 秒ほど。reason: signaled・pid: null を見た)
        None => Agent::Unknown(match term["reason"].as_str() {
            Some(reason) => format!(
                "前面のプロセスが無く、状態の報告も無い (reason: {reason}。program が落ちて、hc が shell に替えている途中)"
            ),
            None => "hc get に前面のプロセス (foreground) が無く、状態の報告も無い (hc が古いか、前面を読めない)"
                .to_owned(),
        }),
    }
}

/// 端末 `term` (`hc get --json` の答え) に文を送ってはいけないわけ。エージェントが動いていれば None。動いていない端末に送ると、文が shell の
/// コマンドとして打たれる。
pub fn not_typeable(r: &dyn Runner, term: &Value) -> Option<String> {
    match agent_of(r, term) {
        Agent::Running => None,
        Agent::Finished(code) => Some(format!("端末は終わっている (終了コード {code})")),
        Agent::Other { front, why } => Some(format!(
            "エージェントが動いていない (前面のプロセスが {front} で、{})",
            why.text()
        )),
        Agent::Unknown(why) => Some(format!("エージェントが動いているか確かめられない: {why}")),
    }
}

/// 前面のプロセスの名前 (無ければ `(名前なし)`)。
fn front_name(fg: Option<&Map<String, Value>>) -> String {
    fg.and_then(|f| f.get("name"))
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .unwrap_or("(名前なし)")
        .to_owned()
}

/// このマシンが Windows で、端末が手元にあるなら、前面のプロセスの子孫にエージェントがいるか。見ない (ほかの OS・ほかのマシンの
/// 端末・pid が無い)・引けないときは None (報告で見る今の形に戻る)。
fn agents_below(r: &dyn Runner, term: &Value, fg: Option<&Map<String, Value>>) -> Option<bool> {
    if !r.windows() || !is_local(term) {
        return None;
    }
    let pid = fg
        .and_then(|f| f.get("pid"))
        .and_then(Value::as_u64)
        .or_else(|| term["pid"].as_u64())
        .and_then(|p| u32::try_from(p).ok())?;
    let names = r.descendant_names(pid).ok()?;
    if names.iter().any(|n| is_agent_exe(n)) {
        return Some(true);
    }
    // WSL・ssh の先の process は Windows の写しに出ない (先で claude が動いて報告していることがある)。報告で見る形に戻る
    if names.iter().any(|n| is_bridge_exe(n)) {
        return None;
    }
    Some(false)
}

/// 先の process が Windows の写しに出ない橋渡しの実行ファイル (wsl・ssh) か。
fn is_bridge_exe(name: &str) -> bool {
    matches!(stem_of(name).as_str(), "wsl" | "wslhost" | "ssh")
}

/// 端末が、この hc の core の手元にあるか (`hc get` の住所が `t7` の形。ほかのマシンの端末は `<machine>/t7`)。住所が無ければ
/// 手元と見ない。
fn is_local(term: &Value) -> bool {
    term["address"]
        .as_str()
        .is_some_and(|a| !a.is_empty() && !a.contains('/'))
}

/// 実行ファイル名がエージェント (claude・agy・codex・codex-*。Windows は `.exe` 付き) か。子孫の名前を見る (Toolhelp は argv を
/// 出さないので、npm で入れた Claude Code (`node.exe`) は見分けない)。
fn is_agent_exe(name: &str) -> bool {
    let stem = stem_of(name);
    stem == "claude" || stem == "agy" || is_codex_stem(&stem)
}

/// 実行ファイル名 (パスの末尾・小文字・`.exe` を外したもの)。
fn stem_of(s: &str) -> String {
    let base = s
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(s)
        .to_ascii_lowercase();
    base.strip_suffix(".exe").unwrap_or(&base).to_owned()
}

/// 前面のプロセスが Antigravity (`agy` / `agy.exe`) か。
fn is_agy_fg(fg: &Map<String, Value>) -> bool {
    let name = fg.get("name").and_then(Value::as_str).unwrap_or_default();
    let argv0 = fg
        .get("argv")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str);
    stem_of(name) == "agy" || argv0.is_some_and(|a| stem_of(a) == "agy")
}

/// 実行ファイル名の語幹が Codex (`codex` または `codex-` で始まるプラットフォーム別バイナリ名) か。
fn is_codex_stem(stem: &str) -> bool {
    stem == "codex" || stem.starts_with("codex-")
}

/// 前面のプロセスが Codex CLI (`codex` / `codex.exe` / `codex-x86_64-pc-windows-msvc` 等) か。
fn is_codex_fg(fg: &Map<String, Value>) -> bool {
    let name = fg.get("name").and_then(Value::as_str).unwrap_or_default();
    let argv0 = fg
        .get("argv")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str);
    is_codex_stem(&stem_of(name)) || argv0.is_some_and(|a| is_codex_stem(&stem_of(a)))
}

/// 端末 (`hc get --json` の答え) が Antigravity で動いているか。親の端末の既定 CLI (`--cli` 省略時) の判定に使う。
pub(super) fn is_antigravity(term: &Value) -> bool {
    if term["status"]["app"].as_str() == Some("antigravity") {
        return true;
    }
    term.get("foreground")
        .and_then(Value::as_object)
        .is_some_and(is_agy_fg)
}

/// 端末 (`hc get --json` の答え) が Codex CLI で動いているか。親の端末の既定 CLI (`--cli` 省略時) の判定に使う。
pub(super) fn is_codex(term: &Value) -> bool {
    if term["status"]["app"].as_str() == Some("codex") {
        return true;
    }
    term.get("foreground")
        .and_then(Value::as_object)
        .is_some_and(is_codex_fg)
}

/// 前面のプロセスがエージェント (Claude Code・Antigravity `agy`・Codex CLI `codex`) か。名前か argv の頭の名前が
/// claude / agy / codex / codex-* (Windows は `.exe` 付き)、または npm で入れた Claude Code
/// (node の上で `@anthropic-ai/claude-code` を動かす)。
fn is_agent(fg: &Map<String, Value>) -> bool {
    if is_agy_fg(fg) || is_codex_fg(fg) {
        return true;
    }
    let name = fg.get("name").and_then(Value::as_str).unwrap_or_default();
    let argv: Vec<&str> = fg
        .get("argv")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    stem_of(name) == "claude"
        || argv.first().is_some_and(|a| stem_of(a) == "claude")
        || argv
            .iter()
            .any(|a| a.replace('\\', "/").contains("@anthropic-ai/claude-code"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testutil::{Fake, ok};

    /// Linux の手元 (子孫は引かない)。
    fn linux() -> Fake {
        Fake::new(|_| ok(""))
    }

    /// Windows の手元 (子孫は [`Fake::descendants`] で決める)。
    fn windows() -> Fake {
        Fake::new(|_| ok("")).windows(true)
    }

    fn other(front: &str, why: NotRunning) -> Agent {
        Agent::Other {
            front: front.to_owned(),
            why,
        }
    }

    /// hc 0.1.21 の `hc get` で見た、Claude が動いている子の端末 (argv と foreground の依頼の文は縮めた)。
    fn running_child() -> Value {
        json!({
            "address": "t6f",
            "argv": ["env", "-u", "HERDR_ENV", "/home/u/.local/share/mise/shims/claude", "--dangerously-skip-permissions", "依頼"],
            "foreground": {
                "argv": ["/home/u/.local/share/mise/installs/claude/latest/claude", "--dangerously-skip-permissions", "依頼"],
                "cwd": "/home/u/.herdr/worktrees/claude-skills/send-guard",
                "name": "claude",
                "pid": 547_133
            },
            "keep": true,
            "pid": 547_133,
            "reason": null,
            "reported": true,
            "state": "live",
            "status": {"app": "claude-code", "msg": "Reading", "state": "working"},
            "turn": 0
        })
    }

    /// hc 0.1.21 の `hc get` で見た、Claude が終わって hc の keep が shell に替えた子の端末 (名前・label・turn は残る)。
    fn shell_child() -> Value {
        json!({
            "address": "t5j",
            "name": "docs-notion",
            "argv": ["/bin/bash"],
            "foreground": {"argv": ["/bin/bash"], "cwd": "/home/u/.herdr/worktrees/repo-x/docs-notion", "name": "bash", "pid": 714},
            "keep": true,
            "pid": 714,
            "reason": null,
            "reported": false,
            "state": "live",
            "status": null,
            "status_ms": 1_795_041_610_124_u64,
            "turn": 2,
            "labels": {"pjp.letter": "E", "pjp.role": "child", "pjp.ticket": "ABC-790"}
        })
    }

    #[test]
    fn reporting_claude_is_running() {
        assert_eq!(agent_of(&linux(), &running_child()), Agent::Running);
        // 確認の画面 (blocked) も動いている。断るのは hc send (今の振る舞いのまま)
        let mut t = running_child();
        t["status"]["state"] = json!("blocked");
        assert_eq!(agent_of(&linux(), &t), Agent::Running);
    }

    #[test]
    fn shell_after_keep_is_other() {
        assert_eq!(
            agent_of(&linux(), &shell_child()),
            other("bash", NotRunning::NoReport)
        );
    }

    #[test]
    fn claude_exited_back_to_root_shell_is_other() {
        // root の bash の中で立てた claude が終わると、status が消え、前面が bash に戻る (reported は true のまま)
        let t = json!({
            "argv": ["/home/u/.nix-profile/bin/bash"],
            "foreground": {"argv": ["/home/u/.nix-profile/bin/bash"], "cwd": "/w", "name": "bash", "pid": 647_091},
            "pid": 647_091, "reported": true, "state": "live", "status": null
        });
        assert_eq!(agent_of(&linux(), &t), other("bash", NotRunning::NoReport));
    }

    #[test]
    fn quiet_claude_in_front_is_running() {
        // 状態を報告しない claude (前面の名前は claude)
        let mut t = running_child();
        t["status"] = Value::Null;
        t["reported"] = json!(false);
        assert_eq!(agent_of(&linux(), &t), Agent::Running);
        // shell script の claude (名前は script の名前、argv の頭は /bin/sh)
        let t = json!({
            "foreground": {"argv": ["/bin/sh", "/tmp/x/bin-quiet/claude", "x"], "cwd": "/w", "name": "claude", "pid": 1},
            "state": "live", "status": null
        });
        assert_eq!(agent_of(&linux(), &t), Agent::Running);
    }

    #[test]
    fn agent_names_recognize_claude_and_agy() {
        let fg = |name: &str, argv: Value| -> Map<String, Value> {
            json!({"name": name, "argv": argv, "cwd": "/", "pid": 1})
                .as_object()
                .unwrap()
                .clone()
        };
        assert!(is_agent(&fg("claude", json!(["claude"]))));
        assert!(is_agent(&fg(
            "claude.exe",
            json!(["C:\\Users\\u\\.local\\bin\\claude.exe"])
        )));
        assert!(is_agent(&fg("agy", json!(["/home/u/.local/bin/agy"]))));
        assert!(is_agent(&fg(
            "agy.exe",
            json!(["C:\\Users\\u\\AppData\\Local\\agy.exe"])
        )));
        assert!(is_agent(&fg(
            "codex",
            json!(["/home/u/.nix-profile/bin/codex"])
        )));
        assert!(is_agent(&fg(
            "codex.exe",
            json!(["C:\\Users\\u\\AppData\\Local\\Microsoft\\WinGet\\Links\\codex.exe"])
        )));
        assert!(is_agent(&fg(
            "codex-x86_64-pc-windows-msvc",
            json!(["codex-x86_64-pc-windows-msvc"])
        )));
        assert!(is_agent(&fg(
            "codex-x86_64-pc-windows-msvc.exe",
            json!(["C:\\bin\\codex-x86_64-pc-windows-msvc.exe"])
        )));
        assert!(is_agent(&fg(
            "node",
            json!([
                "node",
                "/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js"
            ])
        )));
        assert!(is_agent(&fg(
            "node.exe",
            json!([
                "node.exe",
                "C:\\npm\\node_modules\\@anthropic-ai\\claude-code\\cli.js"
            ])
        )));
        assert!(!is_agent(&fg("bash", json!(["/bin/bash"]))));
        assert!(!is_agent(&fg(
            "pwsh.exe",
            json!(["C:\\pwsh.exe", "-NoExit"])
        )));
        assert!(!is_agent(&fg("vim", json!(["vim", "claude.md"]))));
        assert!(!is_agent(&fg("claude-helper", json!(["claude-helper"]))));
        assert!(!is_agent(&fg("agy-helper", json!(["agy-helper"]))));
    }

    #[test]
    fn antigravity_detection() {
        assert!(is_antigravity(&json!({
            "status": {"app": "antigravity", "state": "working"},
            "foreground": {"name": "pwsh.exe", "argv": ["pwsh.exe"]}
        })));
        assert!(is_antigravity(&json!({
            "status": null,
            "foreground": {"name": "agy", "argv": ["/home/u/.local/bin/agy"]}
        })));
        assert!(is_antigravity(&json!({
            "status": null,
            "foreground": {"name": "agy.exe", "argv": ["C:\\bin\\agy.exe"]}
        })));
        assert!(!is_antigravity(&running_child()));
        assert!(!is_antigravity(&shell_child()));
    }

    #[test]
    fn codex_detection() {
        assert!(is_codex(&json!({
            "status": {"app": "codex", "state": "working"},
            "foreground": {"name": "pwsh.exe", "argv": ["pwsh.exe"]}
        })));
        assert!(is_codex(&json!({
            "status": null,
            "foreground": {"name": "codex", "argv": ["/home/u/.nix-profile/bin/codex"]}
        })));
        assert!(is_codex(&json!({
            "status": null,
            "foreground": {"name": "codex.exe", "argv": ["C:\\bin\\codex.exe"]}
        })));
        assert!(is_codex(&json!({
            "status": null,
            "foreground": {"name": "codex-x86_64-pc-windows-msvc.exe", "argv": ["C:\\bin\\codex-x86_64-pc-windows-msvc.exe"]}
        })));
        assert!(is_codex(&json!({
            "status": null,
            "foreground": {"name": "wrapper", "argv": ["/usr/bin/codex-x86_64-unknown-linux-musl"]}
        })));
        assert!(!is_codex(&running_child()));
        assert!(!is_codex(&shell_child()));
    }

    /// hc 0.1.21 の Windows の `hc get` で見た、pwsh の中で claude が動いているハブの端末 (argv は縮めた)。
    fn windows_hub(address: &str) -> Value {
        json!({
            "address": address,
            "argv": ["C:\\pwsh.exe", "-NoExit"],
            "foreground": {"argv": ["C:\\pwsh.exe", "-NoExit"], "cwd": "C:\\h", "name": "pwsh.exe", "pid": 18_668},
            "pid": 18_668, "reported": true, "state": "live",
            "status": {"app": "claude-code", "state": "idle"}
        })
    }

    #[test]
    fn windows_hub_in_pwsh_from_another_machine() {
        // ほかのマシン (Linux の子) から見た Windows のハブ: 子孫を引く口が無いので、状態の報告で見る (今の形のまま)
        let mut t = windows_hub("win/t109");
        assert_eq!(agent_of(&linux(), &t), Agent::Running);
        // Windows のマシンからでも、ほかのマシンの端末の子孫は引かない
        let w = windows().descendants(18_668, Ok(&[]));
        assert_eq!(agent_of(&w, &t), Agent::Running);
        t["status"] = Value::Null;
        t["reported"] = json!(false);
        assert_eq!(
            agent_of(&linux(), &t),
            other("pwsh.exe", NotRunning::NoReport)
        );
    }

    #[test]
    fn windows_local_pwsh_looks_below_the_front() {
        // 根の pwsh → launcher → claude.exe (herdr-app のハブの会話の形)
        let w = windows().descendants(
            18_668,
            Ok(&["claude-personal.exe", "claude.exe", "conhost.exe"]),
        );
        let mut t = windows_hub("t109");
        assert_eq!(agent_of(&w, &t), Agent::Running);
        // 報告しない claude も、子孫にいれば動いている
        t["status"] = Value::Null;
        assert_eq!(agent_of(&w, &t), Agent::Running);
        // agy・codex の実行ファイルもエージェント
        for exe in ["agy.exe", "codex.exe", "codex-x86_64-pc-windows-msvc.exe"] {
            let w = windows().descendants(18_668, Ok(&[exe]));
            assert_eq!(agent_of(&w, &t), Agent::Running, "{exe}");
        }
    }

    #[test]
    fn windows_local_stale_report_is_not_running() {
        // claude が落ちて報告だけ残った pwsh: 子孫にエージェントがいないので、動いていない
        let w = windows().descendants(18_668, Ok(&[]));
        let mut t = windows_hub("t109");
        let a = agent_of(&w, &t);
        assert_eq!(
            a,
            other("pwsh.exe", NotRunning::NoAgentBelow { reported: true })
        );
        assert_eq!(a.ls_detail().unwrap(), "前面 pwsh.exe、子孫にもいない");
        // 子孫に別の program (git・node) だけがいても同じ
        let w = windows().descendants(18_668, Ok(&["git.exe", "node.exe"]));
        assert_eq!(
            agent_of(&w, &t),
            other("pwsh.exe", NotRunning::NoAgentBelow { reported: true })
        );
        // 報告も無い
        t["status"] = Value::Null;
        let w = windows().descendants(18_668, Ok(&[]));
        assert_eq!(
            agent_of(&w, &t),
            other("pwsh.exe", NotRunning::NoAgentBelow { reported: false })
        );
    }

    #[test]
    fn windows_local_falls_back_to_the_report() {
        let t = windows_hub("t109");
        // 子孫を引けない (前面の process が無い・開けない)
        let w = windows().descendants(18_668, Err(std::io::ErrorKind::NotFound));
        assert_eq!(agent_of(&w, &t), Agent::Running);
        // WSL・ssh の先は写しに出ない
        for exe in ["wsl.exe", "ssh.exe"] {
            let w = windows().descendants(18_668, Ok(&[exe]));
            assert_eq!(agent_of(&w, &t), Agent::Running, "{exe}");
        }
        // 前面に pid が無ければ、端末の pid の子孫を見る
        let mut t2 = t.clone();
        t2["foreground"].as_object_mut().unwrap().remove("pid");
        t2["pid"] = json!(5_000);
        let w = windows().descendants(5_000, Ok(&[]));
        assert_eq!(
            agent_of(&w, &t2),
            other("pwsh.exe", NotRunning::NoAgentBelow { reported: true })
        );
        // 住所の無い答えは手元と見ない
        let mut t3 = t;
        t3.as_object_mut().unwrap().remove("address");
        let w = windows().descendants(18_668, Ok(&[]));
        assert_eq!(agent_of(&w, &t3), Agent::Running);
    }

    #[test]
    fn linux_does_not_look_below() {
        // Linux の手元の端末は子孫を引かない (引くと偽物が panic でなく Unsupported を返すが、決めた答えも使わない)
        let w = linux().descendants(714, Ok(&[]));
        let mut t = shell_child();
        t["status"] = json!({"app": "claude-code", "state": "idle"});
        assert_eq!(agent_of(&w, &t), Agent::Running);
    }

    #[test]
    fn agent_exe_names() {
        for n in [
            "claude.exe",
            "CLAUDE.EXE",
            "claude",
            "agy.exe",
            "codex.exe",
            "codex-aarch64-pc-windows-msvc.exe",
        ] {
            assert!(is_agent_exe(n), "{n}");
        }
        for n in [
            "claude-personal.exe",
            "pwsh.exe",
            "node.exe",
            "conhost.exe",
            "agy-helper.exe",
        ] {
            assert!(!is_agent_exe(n), "{n}");
        }
    }

    #[test]
    fn unknown_and_finished() {
        // 落ちた直後 (hc が shell に替える前): hc 0.1.21 は foreground を省き、reason が付く (自分専用の core で見た)
        let mut t = json!({
            "argv": ["/tmp/x/bin/claude"], "pid": null,
            "reason": "signaled", "reported": true, "state": "live", "status": null
        });
        for fg in [None, Some(Value::Null)] {
            if let Some(v) = fg {
                t["foreground"] = v;
            }
            let Agent::Unknown(why) = agent_of(&linux(), &t) else {
                panic!("Unknown でない: {t}")
            };
            assert!(why.contains("reason: signaled"), "{why}");
        }
        // 前面も reason も無い (foreground を返さない古い hc など)
        let t = json!({"address": "t1", "state": "live", "status": null});
        let Agent::Unknown(why) = agent_of(&linux(), &t) else {
            panic!("Unknown でない")
        };
        assert!(why.contains("hc が古いか"), "{why}");
        // 終わった端末 (foreground は省かれる)
        let t = json!({"state": "finished", "exit_code": 0, "reason": "exited", "status": null});
        assert_eq!(agent_of(&linux(), &t), Agent::Finished("0".to_owned()));
    }
}
