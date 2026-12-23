//! pr-assignee-nudge (PostToolUse・PostToolUseFailure・matcher Bash と PowerShell): `gh pr create` が assignee を指定せずに PR を作ったとき (と、作ったあとの段で
//! 落ちたとき)、gh の認証ユーザーを Assignees に付けて確かめるよう Claude の文脈へ 1 文を差し込む。Linux の
//! `nix/files/claude/hooks/pr-assignee-nudge.sh` (dotfiles-private の ADR 039) の写し。コマンドの読み方 (流れる `gh pr create` だけを数え
//! ([`created`]。video-offer-nudge も使う)、その後ろの語に `--assignee`・`-a` があるか) は bash の版の jq の式と同じ。
//!
//! 黙る場面も同じ: skill (pjp-gh-pr-create) が無い・skillOverrides で off か user-invocable-only・出力に PR の URL が無い・既存の PR を返しただけ・
//! `gh pr create` を流していない (字があるだけのもの)・指定して作った。

use super::{answer, config_dir, contains_in_order, field, is_space};
use crate::process::Sys;
use serde_json::Value;
use std::path::Path;

/// Claude Code の hook (設定の dir は `${CLAUDE_CONFIG_DIR:-~/.claude}`)。
pub fn run(input: &Value, sys: &dyn Sys) -> Option<String> {
    run_in(input, &config_dir(sys)?, sys)
}

/// 期待する Assignee の解決順: 環境変数 `PJP_PR_ASSIGNEE` (非空) → `<home>/.local/state/dotfiles/pr-assignee.json` の `.assignee` (非空文字列) → 既定 `"@me"`。
fn expected_assignee(sys: &dyn Sys) -> String {
    if let Some(v) = sys.env("PJP_PR_ASSIGNEE").filter(|s| !s.is_empty()) {
        return v;
    }
    if let Some(home) = super::home(sys) {
        let path = home
            .join(".local")
            .join("state")
            .join("dotfiles")
            .join("pr-assignee.json");
        if let Some(s) = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_object()?.get("assignee")?.as_str().map(str::to_string))
            .filter(|s| !s.is_empty())
        {
            return s;
        }
    }
    "@me".to_string()
}

/// `config` を設定の dir として流す (skill の有る無しを `<config>/skills/pjp-gh-pr-create`、skillOverrides を `<config>/settings.json` で見る)。
/// Antigravity・Codex のアダプタ (`super::agy`・`super::codex`) は、そのエージェントの skill の置き場の親 (`~/.gemini/config`・`~/.codex`) を
/// 渡す (Linux のアダプタが `CLAUDE_CONFIG_DIR` をそこにして bash の版を流すのと同じ)。
pub fn run_in(input: &Value, config: &Path, sys: &dyn Sys) -> Option<String> {
    if !config
        .join("skills")
        .join("pjp-gh-pr-create")
        .join("SKILL.md")
        .is_file()
    {
        return None;
    }
    // skill を Claude が呼べない値なら黙る (読めない・壊れている・知らない値なら知らせる)
    let overridden = std::fs::read_to_string(config.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|s| field(&s, &["skillOverrides", "pjp-gh-pr-create"]))
        .unwrap_or_default();
    if overridden == "off" || overridden == "user-invocable-only" {
        return None;
    }
    let event = field(input, &["hook_event_name"]);
    if event != "PostToolUse" && event != "PostToolUseFailure" {
        return None;
    }
    // Windows の PowerShell の tool で打った gh pr create も同じに読む (登録は matcher PowerShell・if PowerShell(gh pr create *)。
    // dotfiles-private の docs/adr/067_win_hook_guards_*)
    if !matches!(field(input, &["tool_name"]).as_str(), "Bash" | "PowerShell") {
        return None;
    }
    let cmd = field(input, &["tool_input", "command"]);
    if !contains_in_order(&cmd, &["gh", "pr", "create"]) {
        return None;
    }
    let out = output_text(input)?;
    if contains_in_order(&out, &["a pull request for branch", "already exists"]) {
        return None;
    }
    let pr_url = pr_urls(&out).pop()?;
    let expected = expected_assignee(sys);
    let state = match input.get("tool_input").and_then(|t| t.get("command")) {
        Some(Value::String(c)) => assignee_state(c),
        _ => return None,
    };
    if state == State::NoCreate {
        return None;
    }
    let msg = if out.contains("pull request update failed") {
        format!(
            "[assignee] gh pr create は PR を作ったあとの段で落ちた (pull request update failed) が、PR は出来ている ({pr_url})。作り直さず、pjp-gh-pr-create skill を読み、gh pr view {pr_url} で Assignees を確かめ、空なら gh pr edit {pr_url} --add-assignee {expected} で付けること。"
        )
    } else if state == State::Missing {
        if expected == "@me" {
            format!(
                "[assignee] assignee を指定せずに PR を作った ({pr_url}) ので、Assignees が空かもしれない。pjp-gh-pr-create skill を読み、gh pr edit {pr_url} --add-assignee @me で gh の認証ユーザーを付け、gh pr view で確かめること。"
            )
        } else {
            format!(
                "[assignee] assignee を指定せずに PR を作った ({pr_url}) ので、Assignees が空かもしれない。pjp-gh-pr-create skill を読み、gh pr edit {pr_url} --add-assignee {expected} でこのホストの既定 Assignee ({expected}) を付け、gh pr view で確かめること。"
            )
        }
    } else if state == State::OnlyAtMe && expected != "@me" {
        format!(
            "[assignee] --assignee @me で PR を作った ({pr_url}) が、このホストの既定 Assignee は {expected} です。意図した指定でなければ gh pr edit {pr_url} --add-assignee {expected} で追加し gh pr view で確かめること。"
        )
    } else {
        return None;
    };
    Some(answer(&event, &[("additionalContext", &msg)]))
}

/// コマンドの出力 (bash の `[(.tool_response | objects | .stdout, .stderr), .error] | map(strings) | join("\n")` を `$(…)` で受けたもの)。
/// 入力が object でなければ jq が落ちる (None)。
fn output_text(input: &Value) -> Option<String> {
    let Value::Object(top) = input else {
        return None;
    };
    let mut parts: Vec<&str> = Vec::new();
    if let Some(Value::Object(r)) = top.get("tool_response") {
        for k in ["stdout", "stderr"] {
            if let Some(Value::String(s)) = r.get(k) {
                parts.push(s);
            }
        }
    }
    if let Some(Value::String(s)) = top.get("error") {
        parts.push(s);
    }
    Some(parts.join("\n").trim_end_matches('\n').to_string())
}

/// 出力の中の PR の URL (grep -oE 'https://[^[:space:]/]+/[^[:space:]/]+/[^[:space:]/]+/pull/[0-9]+' の当たりを順に)。
pub(super) fn pr_urls(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("https://") {
        let start = from + i;
        match pr_url_at(&text[start..]) {
            Some(len) => {
                found.push(text[start..start + len].to_string());
                from = start + len;
            }
            None => from = start + "https://".len(),
        }
    }
    found
}

/// `s` の頭が PR の URL ならその長さ。
fn pr_url_at(s: &str) -> Option<usize> {
    let mut pos = "https://".len();
    // 3 つの区切り (空白と / を含まない 1 字以上) と、その後ろの /
    for _ in 0..3 {
        let seg: usize = s[pos..]
            .chars()
            .take_while(|c| !is_space(*c) && *c != '/')
            .map(char::len_utf8)
            .sum();
        if seg == 0 || !s[pos + seg..].starts_with('/') {
            return None;
        }
        pos += seg + 1;
    }
    let rest = s[pos..].strip_prefix("pull/")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0).then_some(pos + "pull/".len() + digits)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// 流れる gh pr create が無い (引数・コメント・heredoc の本文に字があるだけのものなど)
    NoCreate,
    /// assignee の指定が無い gh pr create がある
    Missing,
    /// どの gh pr create にも指定があり、@me だけを指定したものがある
    OnlyAtMe,
    /// どの gh pr create にも @me 以外の指定がある
    Ok,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CmdStatus {
    Missing,
    OnlyAtMe,
    Other,
}

/// 流れる gh pr create の assignee の指定を見る (bash の版の jq の式と同じ読み方)。
fn assignee_state(command: &str) -> State {
    let found: Vec<CmdStatus> = created(command).iter().map(|a| cmd_status(a)).collect();
    if found.is_empty() {
        State::NoCreate
    } else if found.contains(&CmdStatus::Missing) {
        State::Missing
    } else if found.contains(&CmdStatus::OnlyAtMe) {
        State::OnlyAtMe
    } else {
        State::Ok
    }
}

/// `gh pr create` を含む引用符の印 ([`mask`])
const SCRIPT: char = '\u{2}';

/// 流れる `gh pr create` の後ろの語を、1 つにつき 1 つ返す (bash の版の jq の式 `created` と同じ読み方)。引用符の中は、shell に渡して流すもの
/// ([`runs_script`]) と、`"…"` の中の `$( )`・`` ` ` `` だけを読む。
pub(super) fn created(command: &str) -> Vec<String> {
    let text = strip_heredocs(command);
    if find_gh_pr_create(&text, 0).is_none() {
        return Vec::new();
    }
    // '…' の中に ' を書く形 ('\'' と '"'"') は、' を落としてつなぐ
    let (masked, scripts) = mask(&text.replace(r"'\''", "").replace(r#"'"'"'"#, ""));
    let mut scripts = scripts.iter();
    let mut found = Vec::new();
    for simple in masked.replace("\\\n", " ").split([';', '&', '|', '\n']) {
        found.extend(create_args(simple));
        for (at, _) in simple.match_indices(SCRIPT) {
            if let Some(script) = scripts.next()
                && runs_script(&simple[..at])
            {
                found.extend(created(script));
            }
        }
    }
    found
}

/// コメントを外し、'…'・"…" を 1 語にした字と、`gh pr create` を含む引用符 ([`SCRIPT`] にしたもの) の中身。`"…` の中で `gh pr create` を流す
/// `$(` か `` ` `` があれば、そこで引用符を開いて、続きを外と同じに読む。左から先に始まる方を取るので、"it's" やコメントの中の ' では切れない。
fn mask(text: &str) -> (String, Vec<String>) {
    let (mut out, mut scripts) = (String::new(), Vec::new());
    let mut rest = text;
    let mut prev = None;
    while let Some(c) = rest.chars().next() {
        let mut len = c.len_utf8();
        let word_start =
            prev.is_none_or(|p: char| p.is_whitespace() || matches!(p, ';' | '&' | '|' | '('));
        if c == '#' && word_start {
            len = rest.find('\n').unwrap_or(rest.len());
        } else if let Some((opener, end)) = substitution(rest) {
            out.push('Q');
            out.push_str(opener);
            len = end;
        } else if let Some((inner, end)) = quoted(rest) {
            if inner == "@me" {
                out.push_str(inner);
            } else if find_gh_pr_create(inner, 0).is_some() {
                out.push(SCRIPT);
                scripts.push(if c == '"' {
                    unescape(inner)
                } else {
                    inner.to_string()
                });
            } else {
                out.push('Q');
            }
            len = end;
        } else {
            out.push(c);
        }
        prev = rest[..len].chars().next_back();
        rest = &rest[len..];
    }
    (out, scripts)
}

/// `s` の頭が '…' か "…" なら、その中身と、閉じまでの長さ。
fn quoted(s: &str) -> Option<(&str, usize)> {
    let quote = s.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let mut escaped = false;
    for (i, c) in s.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if quote == '"' && c == '\\' {
            escaped = true;
        } else if c == quote {
            return Some((&s[1..i], i + 1));
        }
    }
    None
}

/// `s` の頭が `"` で、その中に `gh pr create` を流す `$(` か `` ` `` があれば、その字と、その後ろまでの長さ。
fn substitution(s: &str) -> Option<(&str, usize)> {
    if !s.starts_with('"') {
        return None;
    }
    let mut escaped = false;
    for (i, c) in s.char_indices().skip(1) {
        if escaped {
            escaped = false;
            continue;
        }
        let end = match c {
            '\\' => {
                escaped = true;
                continue;
            }
            '"' => return None,
            '`' => i + 1,
            '$' if s[i + 1..].starts_with('(') => i + 2,
            _ => continue,
        };
        if reaches_create(&s[end..]) {
            return Some((&s[i..end], end));
        }
    }
    None
}

/// `s` の頭から `gh pr create` まで、( ) と ` の外に出ずに届くか (間の ( … ) は 1 段だけまたぐ)。
fn reaches_create(s: &str) -> bool {
    let mut inside = false;
    for (i, c) in s.char_indices() {
        if !inside && match_gh_pr_create(&s[i..]).is_some() {
            return true;
        }
        match c {
            '(' if !inside => inside = true,
            ')' if inside => inside = false,
            '(' | ')' | '`' => return false,
            _ => {}
        }
    }
    false
}

/// `"…"` の中の `\"`・`\\`・`\$`・`` \` `` の `\` を外す。
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(n) if c == '\\' && matches!(n, '"' | '\\' | '$' | '`') => {
                out.push(*n);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// 引用符の前の字 `before` が、中身を shell に渡して流す形か (`bash -lc`・`pwsh -Command`・`cmd /c`・`eval`・`ssh <host>`。名前の大文字と
/// 小文字は分けない)。
fn runs_script(before: &str) -> bool {
    let before = before.strip_suffix('$').unwrap_or(before);
    let before = before.to_ascii_lowercase();
    let words: Vec<&str> = before
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | '`'))
        .filter(|w| !w.is_empty())
        .collect();
    let Some((last, heads)) = words.split_last() else {
        return false;
    };
    let name = |w: &&str| {
        let base = w.rsplit(['/', '\\']).next().unwrap_or_default();
        base.strip_suffix(".exe").unwrap_or(base).to_string()
    };
    let shell = |n: String| {
        matches!(
            n.as_str(),
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish" | "pwsh" | "powershell"
        )
    };
    let script_flag = last
        .strip_prefix('-')
        .and_then(|f| f.strip_suffix("command").or_else(|| f.strip_suffix('c')))
        .is_some_and(|f| f.bytes().all(|b| b.is_ascii_alphabetic()));
    (script_flag && heads.iter().any(|w| shell(name(w))))
        || (*last == "/c" && heads.iter().any(|w| name(w) == "cmd"))
        || name(last) == "eval"
        || words.iter().any(|w| name(w) == "ssh")
}

/// heredoc の本文 (<<EOF・<<'EOF'・<<"EOF"・<<-EOF の次の行から、終わりの印の行まで) を外す。1 行に heredoc が 2 つあれば前の 1 つだけ。
/// `<<<` (here-string) は heredoc と読まない。
fn strip_heredocs(command: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut end: Option<(String, bool)> = None;
    for line in command.split('\n') {
        if let Some((mark, tabs)) = &end {
            let l = if *tabs {
                line.trim_start_matches('\t')
            } else {
                line
            };
            if l == mark {
                end = None;
            }
            continue;
        }
        out.push(line);
        end = heredoc_start(line);
    }
    out.join("\n")
}

/// 行の中の最初の heredoc の始まり (`(?:^|[^<])<<(-?)[ \t]*(['"]?)([A-Za-z_][A-Za-z0-9_]*)\2`) の、終わりの印と `-` の有無。
fn heredoc_start(line: &str) -> Option<(String, bool)> {
    let b = line.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b'<' && b[i + 1] == b'<' && (i == 0 || b[i - 1] != b'<') {
            let mut j = i + 2;
            let tabs = j < b.len() && b[j] == b'-';
            if tabs {
                j += 1;
            }
            while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            let quote = (j < b.len() && (b[j] == b'\'' || b[j] == b'"')).then(|| b[j]);
            // 引用符があり、閉じが合わなければ、引用符なしとして読み直す (正規表現の後戻り。引用符は名前の頭の字にならないので外れる)
            for q in [quote, None] {
                let k = if q.is_some() { j + 1 } else { j };
                if k < b.len() && (b[k].is_ascii_alphabetic() || b[k] == b'_') {
                    let mut e = k + 1;
                    while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'_') {
                        e += 1;
                    }
                    match q {
                        None => return Some((line[k..e].to_string(), tabs)),
                        Some(qc) => {
                            // 名前を短くして閉じの引用符を探す (名前の字に引用符は無いので、閉じは名前のすぐ後ろだけ)
                            if e < b.len() && b[e] == qc {
                                return Some((line[k..e].to_string(), tabs));
                            }
                        }
                    }
                }
                if quote.is_none() {
                    break;
                }
            }
        }
        i += 1;
    }
    None
}

/// '…'・"…" を中身ごと 1 語 (Q) にする。左から先に始まる方を取るので、"it's" の ' では切れない。閉じの無い引用符は字のまま。
pub(super) fn strip_quotes(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let quote = quoted(rest);
        out.push(if quote.is_some() { 'Q' } else { c });
        rest = &rest[quote.map_or(c.len_utf8(), |(_, end)| end)..];
    }
    out
}

/// `from` から先の最初の `gh\s+pr\s+create` の (始まり, 終わり) (前の字は問わない)。
fn find_gh_pr_create(text: &str, from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while let Some(p) = text[i..].find("gh") {
        let start = i + p;
        if let Some(end) = match_gh_pr_create(&text[start..]) {
            return Some((start, start + end));
        }
        i = start + 1;
    }
    None
}

/// `s` の頭が `gh\s+pr\s+create` ならその長さ。
fn match_gh_pr_create(s: &str) -> Option<usize> {
    let mut pos = s.strip_prefix("gh").map(|_| 2)?;
    for word in ["pr", "create"] {
        let ws: usize = s[pos..]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        if ws == 0 || !s[pos + ws..].starts_with(word) {
            return None;
        }
        pos += ws + word.len();
    }
    Some(pos)
}

/// 単純コマンドの `gh pr create` の後ろ (`(?:^|[\s/(\x60])gh\s+pr\s+create(?<a>(?:[\s)\x60].*)?)$` の a)。無ければ None。echo・printf の引数は
/// 流れないので読まない (`$( )` や `` ` ` `` を渡すものは読む)。
fn create_args(simple: &str) -> Option<String> {
    let prints = ["echo", "printf"].iter().any(|p| {
        simple
            .trim_start()
            .strip_prefix(p)
            .is_some_and(|r| r.starts_with(char::is_whitespace))
    });
    if prints && !simple.contains(['(', '`']) {
        return None;
    }
    let mut from = 0;
    while let Some((start, end)) = find_gh_pr_create(simple, from) {
        let before_ok = simple[..start]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || matches!(c, '/' | '(' | '`'));
        let rest = &simple[end..];
        let after_ok = rest
            .chars()
            .next()
            .is_none_or(|c| c.is_whitespace() || matches!(c, ')' | '`'));
        if before_ok && after_ok {
            return Some(rest.to_string());
        }
        from = start + 1;
    }
    None
}

/// 後ろの語から assignee の指定 (`--assignee`・`--assignee=…`・`-a…` と、`-d`・`-e`・`-f`・`-w` と束ねた `-da` など) の値一覧を拾う。
fn assignee_values(args: &str) -> Vec<&str> {
    let words: Vec<&str> = args.split_whitespace().collect();
    let mut vals = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let tok = words[i];
        if tok == "--assignee" {
            vals.push(words.get(i + 1).copied().unwrap_or(""));
            i += 2;
            continue;
        }
        if let Some(rest) = tok.strip_prefix("--assignee=") {
            vals.push(rest);
            i += 1;
            continue;
        }
        if let Some(short) = tok.strip_prefix('-')
            && let Some(after_a) = short
                .trim_start_matches(['d', 'e', 'f', 'w'])
                .strip_prefix('a')
        {
            if after_a.is_empty() {
                vals.push(words.get(i + 1).copied().unwrap_or(""));
                i += 2;
                continue;
            } else if let Some(rest) = after_a.strip_prefix('=') {
                vals.push(rest);
            } else {
                vals.push(after_a);
            }
        }
        i += 1;
    }
    vals
}

fn cmd_status(args: &str) -> CmdStatus {
    let vals = assignee_values(args);
    if vals.is_empty() {
        CmdStatus::Missing
    } else if vals.iter().all(|v| *v == "@me") {
        CmdStatus::OnlyAtMe
    } else {
        CmdStatus::Other
    }
}

/// `gh pr create` の字があるコマンドの見本 (流れるか, コマンド)。この hook と video-offer-nudge の、Rust の版と bash の版の試験が同じものを読む
#[cfg(test)]
pub(super) const CREATE_LINES: &[(bool, &str)] = &[
    // 字があるだけ
    (false, "git grep -n 'gh pr create' -- nix"),
    (false, "rg -n \"gh pr create\" nix"),
    (false, "grep -c 'gh pr create' x"),
    (false, "echo 'gh pr create' > notes.txt"),
    (false, "echo gh pr create; gh pr view 3"),
    (false, "git log -3 # gh pr create の前に見る"),
    (false, "# don't\nls 'gh pr create'"),
    (
        false,
        "gh pr comment 7 --body \"use \\`gh pr create\\` now\"",
    ),
    (false, "echo \"$(date) に gh pr create\""),
    (false, "bash -c \"git grep 'gh pr create'\""),
    (false, "ssh host \"grep 'gh pr create' x\""),
    (
        false,
        "cat <<'EOF' >n.md\ngh pr create を打つ\nEOF\ngh pr view 3",
    ),
    (false, "gh pr createx -t x"),
    // 流れる
    (true, "gh  pr\tcreate -t x"),
    (true, "cd r && GH_DEBUG=1 /usr/bin/gh pr create -t 'a # b'"),
    (true, "# don't stop\ngh pr create -t x # note"),
    (true, "(gh pr create -t x)"),
    (true, "echo `gh pr create`"),
    (
        true,
        "url=\"$(gh pr create -t \"a b\" -a @me)\"; echo \"$url\"",
    ),
    (
        true,
        "echo \"PR: $(cd \"$(git rev-parse --show-toplevel)\" && gh pr create -t x)\"",
    ),
    (true, "mise exec -- gh pr create -t x"),
    (true, "bash -c 'gh pr create -t x'"),
    (
        true,
        "bash -lc \"cd \\\"$d\\\" && gh pr create -t \\\"a b\\\" -a @me\"",
    ),
    (true, "timeout 60 bash -eu -o pipefail -c $'gh pr create'"),
    (
        true,
        "bash -c 'gh pr create -t '\\''x y'\\'' --assignee @me'",
    ),
    (true, "ssh -p 22 host 'gh pr create -t x'"),
    (true, "eval \"gh pr create -t x\""),
    (true, "cmd /c \"gh pr create -t x < NUL\""),
    (true, "pwsh.exe -NoProfile -Command \"gh pr create -t x\""),
];

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 指定なしで作った・作ったあとの段で落ちた、で文を返し、指定して作った・既存の PR・URL の無い出力・gh pr create でないコマンドでは黙る
    //! - `gh pr create` の字があるだけのコマンド (`git grep 'gh pr create'`・コメント・echo の引数) では、出力に PR の URL や
    //!   「pull request update failed」があっても黙る ([`CREATE_LINES`])
    //! - コマンドの読み方: heredoc の本文と引用符の中の `--assignee` を数えない・`-da` などの束ね・`bash -c '…'` の中・`/usr/bin/gh`・複数の gh pr create
    //! - skill が無い・skillOverrides で止めたマシンでは黙る
    //! - bash の版 (nix/files/claude/hooks/pr-assignee-nudge.sh) と同じ入力で同じ答え (bash と jq がある Linux)
    //! - bash の版と video-offer-nudge.sh が、流れる gh pr create を見分ける同じ jq の式を持つ

    use super::*;
    use crate::hooks::parity;
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::json;

    const URL: &str = "https://github.com/o/r/pull/12";

    fn input(event: &str, command: &str, stdout: &str) -> Value {
        let mut v = json!({
            "session_id": "s",
            "hook_event_name": event,
            "tool_name": "Bash",
            "tool_input": {"command": command}
        });
        if event == "PostToolUseFailure" {
            v["error"] = json!(stdout);
        } else {
            v["tool_response"] = json!({"stdout": stdout, "stderr": "", "interrupted": false});
        }
        v
    }

    /// skill を置いた設定の dir と、その dir を CLAUDE_CONFIG_DIR に持つ偽の口
    fn env(settings: Option<&str>) -> (TempDir, FakeSys) {
        let t = TempDir::new("pr-assignee");
        t.write(
            "claude/skills/pjp-gh-pr-create/SKILL.md",
            "---\nname: x\n---\n",
        );
        if let Some(s) = settings {
            t.write("claude/settings.json", s);
        }
        let dir = t.path().join("claude").to_string_lossy().into_owned();
        let sys = FakeSys::new(|_| unreachable!()).with_env("CLAUDE_CONFIG_DIR", &dir);
        (t, sys)
    }

    fn cases() -> Vec<Value> {
        let made = format!("{URL}\n");
        let mut v = Vec::new();
        for cmd in [
            "gh pr create -t x -b y",
            "gh pr create -t x -b y --assignee @me",
            "gh pr create --assignee=@me -t x",
            "gh pr create -da @me -t x",
            "gh pr create --assignee '@me' -t x",
            "gh pr create --assignee \"@me\" -t x",
            "gh pr create --assignee='@me' -t x",
            "gh pr create -a@me -t x",
            "gh pr create -t x --assignee alice",
            "gh pr create -t x --assignee @me,alice",
            "gh pr create -t x -a @me -a alice",
            "gh pr create -t x --assignee \"$PJP_PR_ASSIGNEE\"",
            "gh pr create -w",
            "gh pr create -t 'use --assignee here' -b y",
            "gh pr create -t x -F - <<'EOF'\n--assignee @me\nEOF",
            "gh pr create -t x -F - <<-EOF\n\t-a @me\n\tEOF\necho done",
            "cd r && /usr/bin/gh pr create -t x -a @me",
            "git push && gh pr create -t x; gh pr create -t y -a @me",
            "bash -c 'gh pr create -t x'",
            "bash -c 'gh pr create -t x --assignee @me'",
            "echo 'gh pr create' > notes.txt",
            "gh pr create -t \"it's\" -b \"a \\\" b\" -a @me",
            "cat <<< 'x' && gh pr create -t x",
            "gh  pr\tcreate\\\n  --assignee @me -t x",
            "(gh pr create -t x)",
            "gh pr createx -t x",
        ] {
            v.push(input("PostToolUse", cmd, &made));
        }
        for (_, cmd) in CREATE_LINES {
            v.push(input("PostToolUse", cmd, &made));
            let failed = format!("{made}pull request update failed\n");
            v.push(input("PostToolUse", cmd, &failed));
        }
        v.push(input("PostToolUse", "gh pr create -t x", "a pull request for branch \"b\" into branch \"main\" already exists:\nhttps://github.com/o/r/pull/3\n"));
        v.push(input("PostToolUse", "gh pr create -t x", "no url here\n"));
        v.push(input("PostToolUse", "gh pr create -t x", "https://github.com/o/r/issues/3\nhttps://github.com/o/r/pull/4 and https://ghe.example/a/b/pull/55\n"));
        v.push(input(
            "PostToolUseFailure",
            "gh pr create -t x -a @me",
            &format!("{URL}\npull request update failed: GraphQL: x\n"),
        ));
        v.push(input(
            "PostToolUseFailure",
            "gh pr create -t x",
            "Exit code 1\nhttps://github.com/o/r/pull/9\n",
        ));
        v.push(input("PreToolUse", "gh pr create -t x", &made));
        v.push(json!({"hook_event_name": "PostToolUse", "tool_name": "Write", "tool_input": {"command": "gh pr create"}}));
        v.push(json!({"hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": {"command": "gh pr create"}, "tool_response": "x https://github.com/o/r/pull/1"}));
        v.push(json!({"hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": {"command": ["gh pr create"]}, "error": "https://github.com/o/r/pull/1"}));
        v
    }

    #[test]
    fn nudges_when_no_assignee() {
        let (_t, sys) = env(None);
        let says = |cmd: &str| run(&input("PostToolUse", cmd, &format!("{URL}\n")), &sys);
        let a = says("gh pr create -t x -b y").unwrap();
        let v: Value = serde_json::from_str(&a).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        assert!(
            v["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .contains(URL)
        );
        assert_eq!(says("gh pr create -t x --assignee @me"), None);
        assert_eq!(says("gh pr create -da @me"), None);
        assert!(says("gh pr create -t 'use --assignee here'").is_some());
        assert!(says("gh pr create -t x -F - <<'EOF'\n--assignee @me\nEOF").is_some());
        assert!(says("bash -c 'gh pr create -t x'").is_some());
        assert_eq!(says("bash -c 'gh pr create -t x --assignee @me'"), None);
        assert_eq!(says("echo hi"), None);
        // 作ったあとで落ちた: 指定があっても知らせる
        let failed = input(
            "PostToolUseFailure",
            "gh pr create -a @me",
            &format!("{URL}\npull request update failed\n"),
        );
        let a = run(&failed, &sys).unwrap();
        assert!(
            a.contains("PostToolUseFailure") && a.contains("pull request update failed"),
            "{a}"
        );
    }

    #[test]
    fn nudges_only_when_the_pr_is_really_created() {
        let (_t, sys) = env(None);
        let failed = format!("{URL}\npull request update failed\n");
        for (runs, cmd) in CREATE_LINES {
            let i = input("PostToolUse", cmd, &failed);
            assert_eq!(run(&i, &sys).is_some(), *runs, "{cmd}");
        }
    }

    #[test]
    fn both_bash_hooks_share_the_reader() {
        let reader = |name: &str| {
            let text = std::fs::read_to_string(parity::repo_file(&format!(
                "nix/files/claude/hooks/{name}.sh"
            )))
            .unwrap()
            .replace("\r\n", "\n");
            let from = text
                .find("def strip_heredocs:")
                .expect("def strip_heredocs");
            let end = "| @base64d | created);\n";
            let to = text.find(end).expect("created の終わり") + end.len();
            text[from..to].to_string()
        };
        assert_eq!(reader("pr-assignee-nudge"), reader("video-offer-nudge"));
    }

    /// Windows の PowerShell の tool で打った gh pr create も読む (bash の版に無い足し。突き合わせの例には入れない)
    #[test]
    fn reads_powershell_tool() {
        let (_t, sys) = env(None);
        let mut v = input("PostToolUse", "gh pr create -t x -b y", &format!("{URL}\n"));
        v["tool_name"] = json!("PowerShell");
        assert!(run(&v, &sys).is_some_and(|a| a.contains("--add-assignee @me")));
        v["tool_input"]["command"] = json!("gh pr create -t x -a '@me'");
        assert_eq!(run(&v, &sys), None);
    }

    #[test]
    fn silent_when_skill_is_missing_or_off() {
        let i = input("PostToolUse", "gh pr create -t x", &format!("{URL}\n"));
        let (_t, sys) = env(Some(
            "{\"skillOverrides\": {\"pjp-gh-pr-create\": \"off\"}}",
        ));
        assert_eq!(run(&i, &sys), None);
        let (_t, sys) = env(Some(
            "{\"skillOverrides\": {\"pjp-gh-pr-create\": \"user-invocable-only\"}}",
        ));
        assert_eq!(run(&i, &sys), None);
        let (_t, sys) = env(Some("{broken"));
        assert!(run(&i, &sys).is_some());
        let t = TempDir::new("pr-assignee-noskill");
        let sys = FakeSys::new(|_| unreachable!())
            .with_env("CLAUDE_CONFIG_DIR", &t.path().to_string_lossy());
        assert_eq!(run(&i, &sys), None);
    }

    #[test]
    fn reads_urls_like_grep() {
        assert_eq!(pr_urls("x https://github.com/o/r/pull/12 y"), vec![URL]);
        assert_eq!(
            pr_urls("https://a/b/c/pull/1https://d/e/f/pull/2"),
            vec!["https://a/b/c/pull/1", "https://d/e/f/pull/2"]
        );
        assert!(pr_urls("https://github.com/o/r/issues/1").is_empty());
        assert!(pr_urls("https://github.com/o/pull/1").is_empty());
    }

    #[test]
    fn nudges_with_custom_pr_assignee() {
        let (t, base_sys) = env(None);
        let home_str = t.path().to_string_lossy().into_owned();
        let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        // PJP_PR_ASSIGNEE=alice の場合
        let sys_alice = base_sys
            .with_env(home_var, &home_str)
            .with_env("PJP_PR_ASSIGNEE", "alice");
        let says =
            |cmd: &str, sys: &FakeSys| run(&input("PostToolUse", cmd, &format!("{URL}\n")), sys);
        let a = says("gh pr create -t x -b y", &sys_alice).unwrap();
        assert!(a.contains("--add-assignee alice"), "{a}");
        for cmd in [
            "gh pr create -t x --assignee @me",
            "gh pr create -t x -a @me",
            "gh pr create --assignee=@me -t x",
            "gh pr create -da @me -t x",
            "gh pr create --assignee '@me' -t x",
            "gh pr create --assignee \"@me\" -t x",
            "bash -c 'gh pr create -t x --assignee @me'",
        ] {
            let a = says(cmd, &sys_alice).unwrap_or_else(|| panic!("should nudge for {cmd}"));
            assert!(
                a.contains("このホストの既定 Assignee は alice です")
                    && a.contains(&format!("gh pr edit {URL} --add-assignee alice")),
                "{cmd}: {a}"
            );
        }
        for cmd in [
            "gh pr create -t x --assignee alice",
            "gh pr create -t x --assignee @me,alice",
            "gh pr create -t x -a @me -a alice",
            "gh pr create -t x --assignee \"$PJP_PR_ASSIGNEE\"",
        ] {
            assert_eq!(says(cmd, &sys_alice), None, "{cmd}");
        }
        // pr-assignee.json からの解決と PJP_PR_ASSIGNEE の優先
        t.write(
            ".local/state/dotfiles/pr-assignee.json",
            "{\"assignee\":\"alice\"}\n",
        );
        let dir = t.path().join("claude").to_string_lossy().into_owned();
        let sys_json = FakeSys::new(|_| unreachable!())
            .with_env("CLAUDE_CONFIG_DIR", &dir)
            .with_env(home_var, &home_str);
        let a = says("gh pr create -t x --assignee @me", &sys_json).unwrap();
        assert!(a.contains("既定 Assignee は alice"), "{a}");
        let sys_override = FakeSys::new(|_| unreachable!())
            .with_env("CLAUDE_CONFIG_DIR", &dir)
            .with_env(home_var, &home_str)
            .with_env("PJP_PR_ASSIGNEE", "bob");
        let a = says("gh pr create -t x --assignee @me", &sys_override).unwrap();
        assert!(a.contains("既定 Assignee は bob"), "{a}");
    }

    #[test]
    fn matches_bash() {
        if !parity::available() {
            return;
        }
        let script = parity::repo_file("nix/files/claude/hooks/pr-assignee-nudge.sh");
        let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        struct Scenario {
            label: &'static str,
            settings: Option<&'static str>,
            state_json: Option<&'static str>,
            env_assignee: Option<&'static str>,
        }
        let scenarios = [
            Scenario {
                label: "default",
                settings: None,
                state_json: None,
                env_assignee: None,
            },
            Scenario {
                label: "off",
                settings: Some("{\"skillOverrides\": {\"pjp-gh-pr-create\": \"off\"}}"),
                state_json: None,
                env_assignee: None,
            },
            Scenario {
                label: "env-alice",
                settings: None,
                state_json: None,
                env_assignee: Some("alice"),
            },
            Scenario {
                label: "env-at-me",
                settings: None,
                state_json: None,
                env_assignee: Some("@me"),
            },
            Scenario {
                label: "file-alice",
                settings: None,
                state_json: Some("{\"assignee\":\"alice\"}\n"),
                env_assignee: None,
            },
            Scenario {
                label: "env-overrides-file",
                settings: None,
                state_json: Some("{\"assignee\":\"alice\"}\n"),
                env_assignee: Some("bob"),
            },
            Scenario {
                label: "file-null",
                settings: None,
                state_json: Some("{\"assignee\":null}\n"),
                env_assignee: None,
            },
        ];
        for s in scenarios {
            let (t, _) = env(s.settings);
            let home_dir = t.path().join("home");
            std::fs::create_dir_all(&home_dir).unwrap();
            if let Some(json) = s.state_json {
                t.write("home/.local/state/dotfiles/pr-assignee.json", json);
            }
            let dir = t.path().join("claude");
            let dir_str = dir.to_string_lossy().into_owned();
            let home_str = home_dir.to_string_lossy().into_owned();
            let mut sys = FakeSys::new(|_| unreachable!())
                .with_env("CLAUDE_CONFIG_DIR", &dir_str)
                .with_env(home_var, &home_str);
            if let Some(a) = s.env_assignee {
                sys = sys.with_env("PJP_PR_ASSIGNEE", a);
            }
            for case in cases() {
                let text = case.to_string();
                let bash = parity::run_bash(
                    &script,
                    &text,
                    &[
                        ("CLAUDE_CONFIG_DIR", Some(&dir_str)),
                        ("HOME", Some(&home_str)),
                        ("PJP_PR_ASSIGNEE", s.env_assignee),
                    ],
                    None,
                );
                let ours = run(&case, &sys).unwrap_or_default();
                assert_eq!(
                    parity::parsed(&ours),
                    parity::parsed(&bash),
                    "scenario={} 入力: {text}",
                    s.label
                );
            }
        }
    }
}
