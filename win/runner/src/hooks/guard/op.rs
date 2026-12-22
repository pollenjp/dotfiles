//! op-guard (PreToolUse・matcher Bash|PowerShell): Windows の会話が 1Password CLI (`op`・`op.exe`) を直に打つのを止め、op-reason
//! (`op-reason --reason "<理由>" <op の引数…>`) で打ち直すよう返す。Linux の `nix/files/claude/hooks/op-reason-guard.sh` の「打つ前」に当たる
//! Windows の guard (Linux に同じ名前の bash の版は無い。`crate::hooks::WINDOWS_ONLY`)。
//!
//! Windows の `op` は op.exe そのもので、直に打つと 1Password の承認の画面に呼び手と理由が出ず、記録も残らない。op-reason の Windows の
//! 入口 (`op-reason.exe`・PowerShell の入口 `op-reason.ps1`) は、呼び出しごとに承認を閉じ、理由の窓を出して記録する (op-reason の README の
//! 「On Windows」)。止めた後に問いを出させる Post の部分 (Linux の op-reason-guard.sh の「拒否・時間切れ・止められたあと」) は持たない。
//!
//! 止めるもの: 単純コマンドの名前が `op` (Windows の形で読む: `op.exe`・`OP`・`C:\…\op.exe` も同じ) のもの。包むコマンド (env・sudo・timeout・
//! xargs・nohup・`bash -c`・eval・`pwsh -Command`・`cmd /c`・Invoke-Expression・Start-Process など) の後ろも読む。`wsl` の後ろは WSL の中の
//! コマンドとして読み、Linux の op-reason-guard.sh と同じく `op.exe` だけを止める (WSL の `op` は op-reason の包み)。WSL から起こした
//! Windows の program (cmd・powershell・pwsh と、名前が `.exe` で終わるもの) の中は Windows に戻るので、`op` も止める。
//! `pwsh` は `.exe` が無くても Windows のものとみなすので、WSL に入れた Linux の pwsh の中の `op` も止める。
//!
//! 止めないもの (Linux の op-reason-guard.sh と同じ): 承認の要らない `whoami`・`signout`・`--version`・`-v`・`--help`・`-h`・`help` と引数なし。
//! 引用符・heredoc の本文・コメントの中の `op` (commit の message・grep の引数)。script の中・関数・変数に入れた op は見えない。
//!
//! いつも Windows の形でコマンドの名前を読む (この guard は Windows にだけ登録する。試験を Linux でも同じに流すため)。

use super::{
    LEX_LIMIT, Lang, World, base_name, cmd_command, deny, is_name, ps_alias, ps_params,
    pwsh_command, skip_opts, split, wsl_command,
};
use crate::process::Sys;
use serde_json::Value;

/// hook の名前 (`claude-hook op-guard`)
pub const NAME: &str = "op-guard";

/// 読み直す深さの上限 (Linux の op-reason-guard.sh の find_op と同じ)
const MAX_DEPTH: usize = 3;

/// 承認の要らない op のサブコマンド (2 つ目の語。空は引数なし)
const NO_APPROVAL: &[&str] = &[
    "",
    "whoami",
    "signout",
    "--version",
    "-v",
    "--help",
    "-h",
    "help",
];

pub fn run(_raw: &str, input: &Value, sys: &dyn Sys) -> Option<String> {
    let s = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or("").to_string();
    let lang = match s(input.get("tool_name")).as_str() {
        "Bash" => Lang::Bash,
        "PowerShell" => Lang::PowerShell,
        _ => return None,
    };
    let cmd = s(input.get("tool_input").and_then(|t| t.get("command")));
    // この hook はシェルのたびに走るので、まず op の語の有る無しを文字で見る
    if !mentions_op(&cmd.to_lowercase()) {
        return None;
    }
    let world = World::with_style(sys, &s(input.get("cwd")), true);
    let hit = find(&world, 0, &cmd, lang, false)?;
    Some(deny(&reason(&hit)))
}

/// 止める文 (Linux の op-reason-guard.sh の文を Windows の呼び方にしたもの)。`hit` は包むコマンドを外した語
pub fn reason(hit: &str) -> String {
    let head: String = hit.chars().take(200).collect();
    format!(
        "[op] op (op.exe) を直接打たない。Windows では op-reason --reason \"<なぜ op を呼ぶか>\" <op の引数…> で呼ぶ \
         (WSL の中では op --reason …。dotfiles が入れる op-reason。承認を呼び出しごとの op-reason.exe に閉じ、承認の画面と一緒に呼び手と理由を\
         窓に出して記録する)。初めて使うなら、先に op-reason --skill で手引きを読む。\
         理由はユーザーが承認の画面の横で読むので、何のために何を読む・書くかを 1 文で書く。\
         承認は呼び出しごとに出るので、呼ぶ回数を減らす (例: vault get を 11 回打たず vault list --format json を 1 回にする。\
         複数の項目は item list --format json や op inject でまとめて読む)。\
         op-reason を打つコマンドは timeout を長く (Claude Code なら 600000) する (承認を待つ間に止められると、窓が消えて承認の画面だけが残る)。\
         op の whoami・signout・--version・--help は打ってよい。 (止めたもの: {head})"
    )
}

/// 小文字にしたコマンドに、語としての `op` (後ろが `.exe`・空白・区切り・終わり) があるか
fn mentions_op(lower: &str) -> bool {
    let b = lower.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-');
    let mut from = 0;
    while let Some(i) = lower[from..].find("op") {
        let p = from + i;
        let before_ok = p == 0 || !(word(b[p - 1]) || b[p - 1] == b'.');
        let after = b.get(p + 2).copied();
        let after_ok = match after {
            None => true,
            Some(b'.') => lower[p + 2..].starts_with(".exe"),
            Some(c) => !word(c),
        };
        if before_ok && after_ok {
            return true;
        }
        from = p + 2;
    }
    false
}

/// コマンドの文字 `src` を `lang` の書き方で読み、op を直に起こす単純コマンドがあれば、包むコマンドを外した語 (空白でつないだもの)
fn find(world: &World, depth: usize, src: &str, lang: Lang, wsl: bool) -> Option<String> {
    if depth > MAX_DEPTH || src.len() > LEX_LIMIT {
        return None;
    }
    split(lang, src, false, world).into_iter().find_map(|c| {
        if c.words.is_empty() {
            return None;
        }
        simple(world, depth, c.words, c.ps, wsl)
    })
}

/// 単純コマンドを 1 つ見る (Linux の op-reason-guard.sh の op_simple に、PowerShell の包みを足したもの)
fn simple(world: &World, depth: usize, mut w: Vec<String>, ps: bool, wsl: bool) -> Option<String> {
    // 頭の予約語と VAR=値
    while let Some(first) = w.first() {
        match first.as_str() {
            "!" | "{" | "}" | "if" | "then" | "else" | "elif" | "do" | "while" | "until" => {}
            "for" | "case" | "select" | "function" | "fi" | "done" | "esac" | "[[" | "[" => {
                return None;
            }
            _ if first.split_once('=').is_some_and(|(n, _)| is_name(n)) => {}
            _ => break,
        }
        w.remove(0);
    }

    let rescan = |s: &str, lang: Lang, wsl: bool| find(world, depth + 1, s, lang, wsl);
    // WSL の中のコマンド (op は op-reason の包みなので、op.exe だけを止める)。読み直す文 (`wsl … bash -c '…'`) にも引き継ぐ
    let mut in_wsl = wsl;
    let mut guard = 0;
    while !w.is_empty() && guard < 16 {
        guard += 1;
        // WSL から起こした Windows の program (名前が .exe で終わる) の先は Windows (もう一度 wsl へ入れば、下で true に戻る)
        if w[0].to_lowercase().ends_with(".exe") {
            in_wsl = false;
        }
        let mut name = base_name(&w[0], true);
        if ps {
            name = ps_alias(&name).to_string();
        }
        match name.as_str() {
            "cd" | "pushd" => return None,
            "env" => {
                w.remove(0);
                while let Some(first) = w.first() {
                    match first.as_str() {
                        "-u" | "--unset" | "-C" | "--chdir" | "-S" | "--split-string" => {
                            w.drain(..2.min(w.len()));
                        }
                        x if x.starts_with('-') || x.contains('=') => {
                            w.remove(0);
                        }
                        _ => break,
                    }
                }
            }
            "sudo" | "doas" => {
                w.remove(0);
                skip_opts(
                    &mut w,
                    &[
                        "-u", "-g", "-h", "-p", "-C", "-D", "-r", "-t", "-U", "-T", "-R",
                    ],
                );
            }
            "exec" => {
                w.remove(0);
                skip_opts(&mut w, &["-a"]);
            }
            "command" | "builtin" => {
                if matches!(w.get(1).map(String::as_str), Some("-v" | "-V")) {
                    return None;
                }
                w.remove(0);
                skip_opts(&mut w, &[]);
            }
            "nohup" | "setsid" | "unbuffer" | "chronic" | "time" => {
                w.remove(0);
                skip_opts(&mut w, &[]);
            }
            "nice" => {
                w.remove(0);
                skip_opts(&mut w, &["-n", "--adjustment"]);
            }
            "ionice" => {
                w.remove(0);
                skip_opts(&mut w, &["-c", "-n", "--class", "--classdata"]);
            }
            "stdbuf" => {
                w.remove(0);
                skip_opts(
                    &mut w,
                    &["-i", "-o", "-e", "--input", "--output", "--error"],
                );
            }
            "timeout" => {
                w.remove(0);
                skip_opts(&mut w, &["-s", "-k", "--signal", "--kill-after"]);
                if !w.is_empty() {
                    w.remove(0);
                }
            }
            "xargs" => {
                w.remove(0);
                skip_opts(
                    &mut w,
                    &[
                        "-I",
                        "-n",
                        "-P",
                        "-L",
                        "-d",
                        "-E",
                        "-s",
                        "-a",
                        "--max-args",
                        "--max-procs",
                        "--max-lines",
                        "--delimiter",
                        "--eof",
                        "--max-chars",
                        "--arg-file",
                    ],
                );
            }
            "watch" => {
                w.remove(0);
                skip_opts(&mut w, &["-n", "--interval", "-q", "--equexit"]);
                return rescan(&w.join(" "), Lang::Bash, in_wsl);
            }
            "flock" => {
                if let Some(i) = w.iter().skip(1).position(|x| x == "-c" || x == "--command") {
                    return rescan(w.get(i + 2).map_or("", String::as_str), Lang::Bash, in_wsl);
                }
                w.remove(0);
                skip_opts(&mut w, &["-w", "-E", "--timeout", "--conflict-exit-code"]);
                if !w.is_empty() {
                    w.remove(0);
                }
            }
            "bash" | "sh" | "zsh" | "dash" | "ksh" | "fish" => {
                let mut i = 1;
                while i < w.len() {
                    let x = w[i].as_str();
                    match x {
                        "-o" | "+o" | "-O" | "+O" => i += 1,
                        _ if x.starts_with('-') => {
                            if super::xref::is_c_flag(x) {
                                return rescan(
                                    w.get(i + 1).map_or("", String::as_str),
                                    Lang::Bash,
                                    in_wsl,
                                );
                            }
                        }
                        _ => return None,
                    }
                    i += 1;
                }
                return None;
            }
            "eval" => return rescan(&w[1..].join(" "), Lang::Bash, in_wsl),
            "su" | "runuser" | "script" => {
                for i in 1..w.len() {
                    if w[i] == "-c" || w[i] == "--command" {
                        return rescan(w.get(i + 1).map_or("", String::as_str), Lang::Bash, in_wsl);
                    }
                    if let Some(v) = w[i].strip_prefix("--command=") {
                        return rescan(v, Lang::Bash, in_wsl);
                    }
                }
                return None;
            }
            "nix-shell" => {
                if let Some(i) = w
                    .iter()
                    .skip(1)
                    .position(|x| x == "--run" || x == "--command")
                {
                    return rescan(w.get(i + 2).map_or("", String::as_str), Lang::Bash, in_wsl);
                }
                break;
            }
            "nix" => {
                if matches!(w.get(1).map(String::as_str), Some("develop" | "shell"))
                    && let Some(i) = w.iter().skip(2).position(|x| x == "-c" || x == "--command")
                {
                    w.drain(..i + 3);
                    continue;
                }
                break;
            }
            "pwsh" | "powershell" => {
                // cmd と同じく Windows の PowerShell とみなす (WSL から起こしても、中の op は op.exe)
                return pwsh_command(&w[1..]).and_then(|s| rescan(&s, Lang::PowerShell, false));
            }
            "cmd" => {
                // cmd は Windows の cmd.exe (WSL から起こしても、中の op は op.exe)
                return cmd_command(&w[1..]).and_then(|s| rescan(&s, Lang::PowerShell, false));
            }
            "invoke-expression" => {
                let (named, pos) = ps_params(&w[1..], &["command"]);
                let s = super::ps_named(&named, &["command"])
                    .map(str::to_string)
                    .unwrap_or_else(|| pos.join(" "));
                return rescan(&s, Lang::PowerShell, in_wsl);
            }
            // PowerShell の Start-Process (別名 saps・start): -FilePath (か 1 つ目の位置の引数) と -ArgumentList (か残りの位置の引数)
            "start-process" | "saps" | "start" if ps => {
                let (named, pos) = ps_params(
                    &w[1..],
                    &[
                        "filepath",
                        "argumentlist",
                        "workingdirectory",
                        "credential",
                        "redirectstandardinput",
                        "redirectstandardoutput",
                        "redirectstandarderror",
                        "verb",
                        "windowstyle",
                        "environment",
                    ],
                );
                let mut pos = pos.into_iter();
                let file = super::ps_named(&named, &["filepath"])
                    .map(str::to_string)
                    .or_else(|| pos.next())?;
                let args: Vec<String> = match super::ps_named(&named, &["argumentlist"]) {
                    Some(a) => vec![a.to_string()],
                    None => pos.collect(),
                };
                let mut next = vec![file];
                next.extend(
                    args.iter()
                        .flat_map(|a| a.split([',', ' ']))
                        .filter(|a| !a.is_empty())
                        .map(|a| a.trim_matches(['\'', '"']).to_string()),
                );
                w = next;
                break;
            }
            "wsl" => {
                w = wsl_command(&w[1..]);
                in_wsl = true;
                // WSL の中は bash の書き方 (頭の VAR=値を外す)
                while w
                    .first()
                    .is_some_and(|f| f.split_once('=').is_some_and(|(n, _)| is_name(n)))
                {
                    w.remove(0);
                }
            }
            _ => break,
        }
    }
    let first = w.first()?;
    let is_op = if in_wsl {
        first
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(first)
            .to_lowercase()
            == "op.exe"
    } else {
        base_name(first, true) == "op"
    };
    if !is_op {
        return None;
    }
    let sub = w.get(1).map_or("", String::as_str);
    // `op = 'add'` は PowerShell の hashtable のキー (pslex は @{ } の中も単純コマンドとして読む)。op のサブコマンドに `=` で始まるものは無い
    if NO_APPROVAL.contains(&sub) || sub.starts_with('=') {
        return None;
    }
    Some(w.join(" "))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - Bash と PowerShell の tool で、`op`・`op.exe`・パスつきの op.exe・大文字の `OP` を直に打つと止め、文に op-reason の打ち方と止めたものを書く
    //! - 包むコマンド (env・sudo・timeout・`bash -c`・eval・`pwsh -Command`・`cmd /c`・Invoke-Expression・Start-Process・`&`) の後ろも止める
    //! - `wsl` の後ろは op.exe だけを止め、WSL の op (op-reason の包み) は通す (`wsl … bash -c '…'` の中も同じ。WSL から起こした cmd・powershell・pwsh と、
    //!   名前が `.exe` で終わる program の中は Windows の op)
    //! - PowerShell の hashtable のキーの op (`@{ op = 'add' }`) は通す
    //! - 承認の要らない whoami・signout・--version・-v・--help・-h・help と引数なしは通す
    //! - op-reason・引用符やコメントの中の op・op で始まる別の名前 (opam・openssl)・ほかの tool・壊れた入力は通す

    use super::*;
    use crate::testutil::FakeSys;
    use serde_json::json;

    fn check(tool: &str, cmd: &str) -> Option<String> {
        let sys = FakeSys::new(|_| unreachable!());
        let input = json!({ "tool_name": tool, "tool_input": { "command": cmd }, "cwd": "" });
        run(&input.to_string(), &input, &sys)
    }

    fn denied(tool: &str, cmd: &str) -> bool {
        check(tool, cmd).is_some_and(|a| {
            let v: Value = serde_json::from_str(a.trim()).unwrap();
            v["hookSpecificOutput"]["permissionDecision"] == "deny"
        })
    }

    #[test]
    fn denies_direct_op() {
        for (tool, cmd) in [
            ("PowerShell", "op item get example --vault Sample"),
            ("PowerShell", "op.exe read op://Sample/item/field"),
            ("PowerShell", "OP.EXE vault list"),
            (
                "PowerShell",
                r#"& 'C:\Users\u\AppData\Local\Microsoft\WinGet\Links\op.exe' item list"#,
            ),
            ("PowerShell", "$env:OP_ACCOUNT='x'; op item list"),
            ("PowerShell", "Get-ChildItem; op inject -i a.tpl"),
            ("PowerShell", "pwsh -NoProfile -Command 'op item list'"),
            ("PowerShell", "cmd /c op.exe item list"),
            ("PowerShell", "Invoke-Expression 'op item list'"),
            ("PowerShell", "iex \"op.exe vault list\""),
            (
                "PowerShell",
                "Start-Process op.exe -ArgumentList 'item','list' -NoNewWindow -Wait",
            ),
            (
                "PowerShell",
                "Start-Process -FilePath op -ArgumentList 'vault list'",
            ),
            ("Bash", "op item get example"),
            ("Bash", "/c/Users/u/bin/op.exe vault list"),
            ("Bash", "OP_ACCOUNT=x env FOO=1 timeout 30 op item list"),
            ("Bash", "bash -c 'op item list'"),
            ("Bash", "echo x | xargs op item get"),
            ("Bash", "eval op item list"),
            ("Bash", "wsl -d sample -- op.exe item list"),
            ("PowerShell", "wsl op.exe vault list"),
            // WSL の中でも op.exe は bash -c の中まで止める。WSL から起こした cmd.exe の中の op は Windows の op.exe
            ("PowerShell", "wsl -- bash -lc 'op.exe item list'"),
            (
                "Bash",
                "wsl -d u -- bash -c \"cd /tmp && op.exe read op://a/b/c\"",
            ),
            ("PowerShell", "wsl -- cmd.exe /c op item list"),
            // WSL から起こした powershell・pwsh と、ほかの .exe の中の op も Windows の op.exe
            (
                "PowerShell",
                "wsl -- powershell.exe -Command \"op item list\"",
            ),
            ("Bash", "wsl -- powershell.exe -Command \"op item list\""),
            ("Bash", "wsl -d u -- PowerShell.EXE op vault list"),
            ("Bash", "wsl -- pwsh.exe -NoProfile -c 'op vault list'"),
            ("Bash", "wsl -- pwsh -c 'op vault list'"),
            (
                "Bash",
                "wsl -- /mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe -Command 'op item list'",
            ),
            (
                "Bash",
                "wsl -- bash -lc 'powershell.exe -Command \"op item list\"'",
            ),
            (
                "Bash",
                "wsl -- timeout 30 powershell.exe -Command \"Start-Process op -ArgumentList 'item list'\"",
            ),
            ("Bash", "wsl -- bash.exe -c 'op item list'"),
            (
                "PowerShell",
                "wsl.exe -e powershell.exe -c \"op item list\"",
            ),
            ("Bash", "WSL.EXE --exec pwsh.exe -c 'op item list'"),
            // コマンドの前の `~` と、値を取る --shell-type
            ("PowerShell", "wsl ~ -- op.exe item list"),
            ("Bash", "wsl ~ -d u op.exe item list"),
            ("Bash", "wsl --shell-type login -- op.exe item list"),
            (
                "PowerShell",
                "wsl ~ -- powershell.exe -Command \"op item list\"",
            ),
        ] {
            assert!(denied(tool, cmd), "{tool}: {cmd}");
        }
        let a = check("PowerShell", "op item get example").unwrap();
        assert!(a.contains("op-reason --reason"), "{a}");
        assert!(a.contains("(止めたもの: op item get example)"), "{a}");
    }

    #[test]
    fn allows_others() {
        for (tool, cmd) in [
            ("PowerShell", "op whoami"),
            ("PowerShell", "op.exe --version"),
            ("PowerShell", "op signout"),
            ("PowerShell", "op --help"),
            ("PowerShell", "op -h"),
            ("PowerShell", "op help"),
            ("PowerShell", "op"),
            (
                "PowerShell",
                "op-reason --reason 'read the sample token' item get example",
            ),
            (
                "PowerShell",
                "op-reason.exe --reason x read op://Sample/a/b",
            ),
            ("PowerShell", "git commit -m 'op item list'"),
            (
                "PowerShell",
                "Select-String -Pattern 'op.exe' -Path a.txt # op item list",
            ),
            (
                "PowerShell",
                "opam install x; openssl version; operator run",
            ),
            ("PowerShell", "Write-Output \"op vault list\""),
            ("Bash", "echo 'op item list'"),
            ("Bash", "cd op && ls"),
            ("Bash", "wsl -- op --reason x item list"),
            ("Bash", "command -v op"),
            // PowerShell の hashtable のキーの op
            ("PowerShell", "$h = @{ op = 'add' }"),
            (
                "PowerShell",
                "$body = @{ op = 'replace'; path = '/x' } | ConvertTo-Json",
            ),
            ("PowerShell", "[pscustomobject]@{ name = 'x'; op = 'add' }"),
            (
                "PowerShell",
                "New-Object psobject -Property @{ op = 'add' }",
            ),
            ("PowerShell", "data { op = 1 }"),
            // WSL の中の op (op-reason の包み) は、bash -c で読み直しても通す
            ("PowerShell", "wsl -- bash -lc 'op --reason x item list'"),
            (
                "PowerShell",
                "wsl -d u -- bash -lc \"op --reason 'r' read op://a/b/c\"",
            ),
            ("Bash", "wsl -- sh -c 'op whoami; op --reason x item list'"),
            ("Bash", "wsl -- op item list"),
            ("PowerShell", "wsl -d u op item list"),
            ("Bash", "wsl -- timeout 30 op item list"),
            ("Bash", "wsl.exe -- op item list"),
            (
                "PowerShell",
                r"C:\Windows\System32\wsl.exe -d u -- op item list",
            ),
            ("PowerShell", "wsl ~ -- op item list"),
            ("Bash", "wsl --shell-type login op item list"),
            // WSL から起こした PowerShell の中でも、承認の要らない op・op-reason と、もう一度 WSL へ入った先の op は通す
            ("Bash", "wsl -- powershell.exe -Command \"op whoami\""),
            (
                "Bash",
                "wsl -- powershell.exe -Command \"op-reason --reason x item list\"",
            ),
            (
                "Bash",
                "wsl -- powershell.exe -Command \"wsl -- op item list\"",
            ),
            ("Bash", "wsl -- git.exe commit -m 'op item list'"),
            ("Bash", "git log --oneline"),
        ] {
            assert!(!denied(tool, cmd), "{tool}: {cmd}");
        }
        let sys = FakeSys::new(|_| unreachable!());
        let other = json!({ "tool_name": "Write", "tool_input": { "command": "op item list" } });
        assert_eq!(run(&other.to_string(), &other, &sys), None);
        let bad = json!({ "tool_name": "Bash", "tool_input": { "command": 3 } });
        assert_eq!(run(&bad.to_string(), &bad, &sys), None);
    }

    #[test]
    fn screens_the_word() {
        assert!(mentions_op("op item list"));
        assert!(mentions_op("x; op.exe a"));
        assert!(mentions_op("c:\\bin\\op.exe a"));
        assert!(mentions_op("& op"));
        assert!(!mentions_op(
            "opam install; operator; op-reason x; stop.exe"
        ));
        assert!(!mentions_op("op.example"));
    }
}
