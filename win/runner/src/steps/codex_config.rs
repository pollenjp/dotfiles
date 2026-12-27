//! codex-config (order 50): Windows の Codex CLI の `%USERPROFILE%\.codex\config.toml` に
//! `project_doc_fallback_filenames = ["CLAUDE.md"]`、`[tui.keymap.composer]` (`queue = "tab"` /
//! `submit = "enter"`)、および `pjp mq` 専用ワーカーディレクトリの `[projects."<path>"]` (`trust_level = "trusted"`) を部分管理する。
//! Linux の `nix/scripts/bootstrap-codex-config.sh` に当たる。
//!
//! composer のキーは、Enter を「すぐ送る」(submit) にしておく。hc send は文を貼り付けて Enter で送るため、
//! Enter を queue にすると、作業中 (task running) の Codex には列に積まれるだけでターンが終わるまで届かない。queue は Codex の
//! 既定の Tab に戻す。submit に Ctrl+Enter を足さない: herdr-app の上の codex.exe では、改行を含む文 (CRLF の文) を
//! 貼ると、行の区切りが ConPTY を通って Ctrl+Enter のキーとして届く。submit に Ctrl+Enter があると 1 行ごとに送って
//! しまい、外すと Codex の既定どおり改行として入り、貼った文が 1 つの入力に残る (Codex 0.177.3 で確かめた)。
//! 前の値 (`queue = "enter"` / `submit = "ctrl-enter"`、その後の `submit = ["enter", "ctrl-enter"]`) の config.toml も、
//! この 2 キーだけ書き換えて直す (submit は文字列の `"enter"` だけを期待値とみなすので、配列も書き換わる)。
//!
//! 既存の他キー・テーブル・コメントを保持し、変更があるときだけ `%LOCALAPPDATA%\dotfiles\state\codex-config\backup\`
//! へ退避してから原子的に書き換える。TOML として壊れているときは上書きせず Failed を返す。

use super::cua_driver;
use super::mq_config::mq_worker_dir_native_string;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::fsutil;
use crate::report::Kind;
use std::path::PathBuf;

const BACKUPS: usize = 10;
const WANT_FALLBACK_LINE: &str = r#"project_doc_fallback_filenames = ["CLAUDE.md"]"#;
const WANT_COMPOSER_HEADER: &str = "[tui.keymap.composer]";
/// キーごとの値。1 つなら TOML の文字列、2 つ以上なら文字列の配列 (別のキーの並び) で書き、読むときも同じ形だけを
/// 期待値とみなす。
const WANT_COMPOSER_ITEMS: [(&str, &[&str]); 2] = [("queue", &["tab"]), ("submit", &["enter"])];
const WANT_TRUST_KEY: &str = "trust_level";
const WANT_TRUST_VALUE: &str = "trusted";

pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots.user_profile.join(".codex").join("config.toml")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeaderKind {
    None,
    TargetComposer,
    TargetCuaMcp,
    TargetCuaMcpEnv,
    TargetProject,
    Other,
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return line[..idx].trim(),
                _ => {}
            }
        }
    }
    line.trim()
}

fn split_table_segments(inner: &str) -> Option<Vec<String>> {
    let mut segments = Vec::new();
    let mut cur = String::new();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for ch in inner.chars() {
        if in_double {
            cur.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            cur.push(ch);
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => {
                    in_double = true;
                    cur.push(ch);
                }
                '\'' => {
                    in_single = true;
                    cur.push(ch);
                }
                '.' => {
                    let seg = cur.trim();
                    if seg.is_empty() {
                        return None;
                    }
                    segments.push(seg.to_string());
                    cur.clear();
                }
                _ => cur.push(ch),
            }
        }
    }
    if in_double || in_single {
        return None;
    }
    let seg = cur.trim();
    if seg.is_empty() {
        return None;
    }
    segments.push(seg.to_string());
    let mut unquoted = Vec::with_capacity(segments.len());
    for s in segments {
        if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
            // TOML 基本文字列のエスケープ (Windows パスの \\ 等) を正確に展開する
            let parsed: toml::Table = toml::from_str(&format!("k = {s}")).ok()?;
            unquoted.push(parsed.get("k")?.as_str()?.to_string());
        } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
            unquoted.push(s[1..s.len() - 1].to_string());
        } else {
            unquoted.push(s);
        }
    }
    Some(unquoted)
}

fn parse_table_header(line: &str, trust_project: Option<&str>) -> HeaderKind {
    let s = strip_toml_comment(line);
    if !s.starts_with('[') {
        return HeaderKind::None;
    }
    if s.starts_with("[[") && s.ends_with("]]") {
        return HeaderKind::Other;
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        let Some(segs) = split_table_segments(inner.trim()) else {
            return HeaderKind::None;
        };
        if segs.len() == 3 && segs[0] == "tui" && segs[1] == "keymap" && segs[2] == "composer" {
            return HeaderKind::TargetComposer;
        }
        if segs.len() == 2
            && segs[0] == "mcp_servers"
            && segs[1] == cua_driver::CODEX_MCP_SERVER_NAME
        {
            return HeaderKind::TargetCuaMcp;
        }
        if segs.len() == 3
            && segs[0] == "mcp_servers"
            && segs[1] == cua_driver::CODEX_MCP_SERVER_NAME
            && segs[2] == "env"
        {
            return HeaderKind::TargetCuaMcpEnv;
        }
        if let Some(proj) = trust_project
            && segs.len() == 2
            && segs[0] == "projects"
            && segs[1] == proj
        {
            return HeaderKind::TargetProject;
        }
        return HeaderKind::Other;
    }
    HeaderKind::None
}

fn is_fallback_ok(parsed: &toml::Value) -> bool {
    parsed
        .get("project_doc_fallback_filenames")
        .and_then(toml::Value::as_array)
        .is_some_and(|arr| arr.len() == 1 && arr[0].as_str().is_some_and(|s| s == "CLAUDE.md"))
}

fn get_composer_table(parsed: &toml::Value) -> Option<&toml::Table> {
    parsed
        .get("tui")
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get("keymap"))
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get("composer"))
        .and_then(toml::Value::as_table)
}

/// `want` が 1 つなら文字列、2 つ以上なら同じ並びの文字列の配列のときだけ true。
fn composer_value_matches(value: Option<&toml::Value>, want: &[&str]) -> bool {
    match (value, want) {
        (Some(toml::Value::String(s)), [one]) => s == one,
        (Some(toml::Value::Array(arr)), _) if want.len() >= 2 => {
            arr.len() == want.len() && arr.iter().zip(want).all(|(v, w)| v.as_str() == Some(*w))
        }
        _ => false,
    }
}

/// `want` を TOML の値の字にする (`"tab"`・`["a", "b"]`)。値は引用符や `\` を含まない ASCII。
fn composer_value_literal(want: &[&str]) -> String {
    match want {
        [one] => format!("\"{one}\""),
        _ => {
            let items: Vec<String> = want.iter().map(|w| format!("\"{w}\"")).collect();
            format!("[{}]", items.join(", "))
        }
    }
}

fn is_composer_ok(parsed: &toml::Value) -> bool {
    let Some(composer) = get_composer_table(parsed) else {
        return false;
    };
    WANT_COMPOSER_ITEMS
        .iter()
        .all(|(k, v)| composer_value_matches(composer.get(*k), v))
}

fn toml_basic_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\x7f' => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn is_project_trust_ok(parsed: &toml::Value, trust_project: Option<&str>) -> bool {
    let Some(proj) = trust_project else {
        return true;
    };
    parsed
        .get("projects")
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get(proj))
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get(WANT_TRUST_KEY))
        .and_then(toml::Value::as_str)
        == Some(WANT_TRUST_VALUE)
}

fn is_cua_mcp_ok(parsed: &toml::Value, want: Option<&cua_driver::McpConfig>) -> bool {
    let entry = parsed
        .get("mcp_servers")
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get(cua_driver::CODEX_MCP_SERVER_NAME));
    let Some(cfg) = want else {
        return entry.is_none();
    };
    let Some(tbl) = entry.and_then(toml::Value::as_table) else {
        return false;
    };
    if tbl.get("command").and_then(toml::Value::as_str) != Some(cfg.command.as_str()) {
        return false;
    }
    if tbl.get("enabled").and_then(toml::Value::as_bool) != Some(false) {
        return false;
    }
    let Some(args) = tbl.get("args").and_then(toml::Value::as_array) else {
        return false;
    };
    if args.len() != cfg.args.len()
        || !args
            .iter()
            .zip(&cfg.args)
            .all(|(v, w)| v.as_str() == Some(w.as_str()))
    {
        return false;
    }
    let Some(env) = tbl.get("env").and_then(toml::Value::as_table) else {
        return false;
    };
    env.len() == cfg.env.len()
        && cfg
            .env
            .iter()
            .all(|(k, v)| env.get(*k).and_then(toml::Value::as_str) == Some(v.as_str()))
}

fn render_cua_mcp_sections(cfg: &cua_driver::McpConfig, newline: &str) -> String {
    let args: Vec<String> = cfg.args.iter().map(|a| toml_basic_string(a)).collect();
    let mut out = String::new();
    out.push_str(&format!(
        "[mcp_servers.{}]{newline}",
        cua_driver::CODEX_MCP_SERVER_NAME
    ));
    out.push_str(&format!(
        "command = {}{newline}",
        toml_basic_string(&cfg.command)
    ));
    out.push_str(&format!("args = [{}]{newline}", args.join(", ")));
    out.push_str(&format!("enabled = false{newline}"));
    out.push_str(newline);
    out.push_str(&format!(
        "[mcp_servers.{}.env]{newline}",
        cua_driver::CODEX_MCP_SERVER_NAME
    ));
    for (k, v) in &cfg.env {
        out.push_str(&format!("{k} = {}{newline}", toml_basic_string(v)));
    }
    out
}

/// `lines` から `[mcp_servers.cua_driver_dotfiles]` および `[mcp_servers.cua_driver_dotfiles.env]` のセクションを除去する。
fn remove_cua_mcp_sections(lines: &mut Vec<String>) {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut skipping = false;
    for line in lines.drain(..) {
        match parse_table_header(&line, None) {
            HeaderKind::TargetCuaMcp | HeaderKind::TargetCuaMcpEnv => {
                // セクション直前の余分な空行を 1 つ落とす (連続空行を作らない)
                if out.last().is_some_and(|l| l.trim().is_empty()) {
                    out.pop();
                }
                skipping = true;
            }
            HeaderKind::TargetComposer | HeaderKind::TargetProject | HeaderKind::Other => {
                skipping = false;
                out.push(line);
            }
            HeaderKind::None => {
                if !skipping {
                    out.push(line);
                }
            }
        }
    }
    // 末尾の余分な空行を整理 (ファイル末尾は 1 改行で終える)
    while out.len() >= 2
        && out[out.len() - 1].trim().is_empty()
        && out[out.len() - 2].trim().is_empty()
    {
        out.pop();
    }
    *lines = out;
}

fn matches_key_assignment<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let trimmed = line.trim_start();
    let rest = trimmed
        .strip_prefix(key)
        .or_else(|| {
            trimmed
                .strip_prefix('"')
                .and_then(|s| s.strip_prefix(key))
                .and_then(|s| s.strip_prefix('"'))
        })
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|s| s.strip_prefix(key))
                .and_then(|s| s.strip_prefix('\''))
        })?;
    rest.trim_start().strip_prefix('=')
}

fn find_key_range(lines: &[String], start: usize, end: usize, key: &str) -> Option<(usize, usize)> {
    for (idx, line) in lines.iter().enumerate().take(end).skip(start) {
        if matches_key_assignment(line, key).is_some() {
            let clean = strip_toml_comment(line);
            let val_part = clean.split_once('=').map(|(_, v)| v.trim()).unwrap_or("");
            let mut range_end = idx + 1;
            if val_part.starts_with("\"\"\"") {
                if val_part.matches("\"\"\"").count() < 2 {
                    while range_end < end {
                        let has_close = lines[range_end].contains("\"\"\"");
                        range_end += 1;
                        if has_close {
                            break;
                        }
                    }
                }
            } else if val_part.starts_with("'''") {
                if val_part.matches("'''").count() < 2 {
                    while range_end < end {
                        let has_close = lines[range_end].contains("'''");
                        range_end += 1;
                        if has_close {
                            break;
                        }
                    }
                }
            } else {
                let mut depth: isize =
                    val_part.matches('[').count() as isize - val_part.matches(']').count() as isize;
                while depth > 0 && range_end < end {
                    let c = strip_toml_comment(&lines[range_end]);
                    depth += c.matches('[').count() as isize - c.matches(']').count() as isize;
                    range_end += 1;
                }
            }
            return Some((idx, range_end));
        }
    }
    None
}

/// 既存の `config.toml` 本文を受け取り、変更が必要なら更新後の本文 (`Some(new_text)`)、
/// 既に期待どおりなら `None`、TOML 構文エラーや型衝突なら `Err` を返す。
pub fn merge_config_toml(raw: Option<&str>) -> Result<Option<String>, String> {
    merge_config_toml_with_options(raw, None, None)
}

/// `merge_config_toml` に加えて、`cua_mcp` が `Some` のときは `[mcp_servers.cua_driver_dotfiles]` (`enabled = false`) を配置・更新し、
/// `None` のときは以前配置した同セクションを安全に削除する。
pub fn merge_config_toml_with_cua(
    raw: Option<&str>,
    cua_mcp: Option<&cua_driver::McpConfig>,
) -> Result<Option<String>, String> {
    merge_config_toml_with_options(raw, cua_mcp, None)
}

/// `merge_config_toml_with_cua` に加えて、`trust_project` が `Some(path)` のときは
/// `[projects."<path>"]` に `trust_level = "trusted"` を部分管理で追記・更新する。
pub fn merge_config_toml_with_options(
    raw: Option<&str>,
    cua_mcp: Option<&cua_driver::McpConfig>,
    trust_project: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(raw) = raw else {
        let mut body = format!("{WANT_FALLBACK_LINE}\n\n{WANT_COMPOSER_HEADER}\n");
        for (k, v) in WANT_COMPOSER_ITEMS {
            body.push_str(&format!("{k} = {}\n", composer_value_literal(v)));
        }
        if let Some(cfg) = cua_mcp {
            body.push('\n');
            body.push_str(&render_cua_mcp_sections(cfg, "\n"));
        }
        if let Some(proj) = trust_project {
            body.push('\n');
            body.push_str(&format!(
                "[projects.{}]\n{WANT_TRUST_KEY} = \"{WANT_TRUST_VALUE}\"\n",
                toml_basic_string(proj)
            ));
        }
        let check: toml::Value =
            toml::from_str(&body).map_err(|e| format!("生成した TOML の検証に失敗 ({e})"))?;
        if !(is_fallback_ok(&check)
            && is_composer_ok(&check)
            && is_cua_mcp_ok(&check, cua_mcp)
            && is_project_trust_ok(&check, trust_project))
        {
            return Err("生成した TOML の検証に失敗".to_string());
        }
        return Ok(Some(body));
    };
    let parsed: toml::Value =
        toml::from_str(raw).map_err(|e| format!("TOML として壊れている ({e})"))?;
    let fallback_ok = is_fallback_ok(&parsed);
    let composer_ok = is_composer_ok(&parsed);
    let cua_ok = is_cua_mcp_ok(&parsed, cua_mcp);
    let trust_ok = is_project_trust_ok(&parsed, trust_project);
    if fallback_ok && composer_ok && cua_ok && trust_ok {
        return Ok(None);
    }

    let newline = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = raw.split_inclusive('\n').map(str::to_string).collect();

    // 1. トップレベルの project_doc_fallback_filenames
    if !fallback_ok {
        let first_table_idx = lines
            .iter()
            .position(|l| parse_table_header(l, trust_project) != HeaderKind::None)
            .unwrap_or(lines.len());
        if let Some((start, end)) =
            find_key_range(&lines, 0, first_table_idx, "project_doc_fallback_filenames")
        {
            let mut next = Vec::with_capacity(lines.len());
            next.extend_from_slice(&lines[..start]);
            next.push(format!("{WANT_FALLBACK_LINE}{newline}"));
            next.extend_from_slice(&lines[end..]);
            lines = next;
        } else {
            let mut prefix = lines[..first_table_idx].to_vec();
            let suffix = &lines[first_table_idx..];
            if let Some(last) = prefix.last_mut()
                && !last.ends_with('\n')
            {
                last.push_str(newline);
            }
            let mut next = prefix;
            next.push(format!("{WANT_FALLBACK_LINE}{newline}"));
            if !suffix.is_empty() && next.len() == 1 {
                next.push(newline.to_string());
            }
            next.extend_from_slice(suffix);
            lines = next;
        }
    }

    // 2. [tui.keymap.composer] の queue / submit
    if !composer_ok {
        let tui = parsed.get("tui");
        if tui.is_some_and(|v| !v.is_table()) {
            return Err("tui がテーブルではないため更新できない".to_string());
        }
        let keymap = tui
            .and_then(toml::Value::as_table)
            .and_then(|t| t.get("keymap"));
        if keymap.is_some_and(|v| !v.is_table()) {
            return Err("tui.keymap がテーブルではないため更新できない".to_string());
        }
        let composer_val = keymap
            .and_then(toml::Value::as_table)
            .and_then(|t| t.get("composer"));
        if composer_val.is_some_and(|v| !v.is_table()) {
            return Err("tui.keymap.composer がテーブルではないため更新できない".to_string());
        }
        let composer_tbl = composer_val.and_then(toml::Value::as_table);

        let sec_start = lines
            .iter()
            .position(|l| parse_table_header(l, trust_project) == HeaderKind::TargetComposer);

        if let Some(sec_start) = sec_start {
            let mut sec_end = lines
                .iter()
                .enumerate()
                .skip(sec_start + 1)
                .find_map(|(i, l)| {
                    (parse_table_header(l, trust_project) != HeaderKind::None).then_some(i)
                })
                .unwrap_or(lines.len());

            for (k, v) in WANT_COMPOSER_ITEMS {
                if composer_value_matches(composer_tbl.and_then(|t| t.get(k)), v) {
                    continue;
                }
                let want_kv_line = format!("{k} = {}{newline}", composer_value_literal(v));
                if let Some((k_start, k_end)) = find_key_range(&lines, sec_start + 1, sec_end, k) {
                    let removed = k_end - k_start;
                    lines.splice(k_start..k_end, std::iter::once(want_kv_line));
                    sec_end = sec_end + 1 - removed;
                } else {
                    let mut ins_idx = sec_end;
                    while ins_idx > sec_start + 1 && lines[ins_idx - 1].trim().is_empty() {
                        ins_idx -= 1;
                    }
                    if ins_idx > 0 && !lines[ins_idx - 1].ends_with('\n') {
                        lines[ins_idx - 1].push_str(newline);
                    }
                    lines.insert(ins_idx, want_kv_line);
                    sec_end += 1;
                }
            }
        } else {
            if composer_tbl.is_some() {
                return Err(
                    "tui.keymap.composer が [tui.keymap.composer] 以外の形式 (インラインテーブルまたはドットキー) で既に定義されているため自動更新できない → 手で直す"
                        .to_string(),
                );
            }
            if let Some(last) = lines.last_mut()
                && !last.ends_with('\n')
            {
                last.push_str(newline);
            }
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(newline.to_string());
            }
            lines.push(format!("{WANT_COMPOSER_HEADER}{newline}"));
            for (k, v) in WANT_COMPOSER_ITEMS {
                lines.push(format!("{k} = {}{newline}", composer_value_literal(v)));
            }
        }
    }

    // 3. [mcp_servers.cua_driver_dotfiles] (windowsCuaDriver = true のとき enabled = false で配置、false なら削除)
    if !cua_ok {
        if parsed.get("mcp_servers").is_some_and(|v| !v.is_table()) {
            return Err("mcp_servers がテーブルではないため更新できない".to_string());
        }
        remove_cua_mcp_sections(&mut lines);
        let after_remove = lines.concat();
        let after_parsed: toml::Value =
            toml::from_str(&after_remove).map_err(|e| format!("TOML の中間検証に失敗 ({e})"))?;
        if after_parsed
            .get("mcp_servers")
            .and_then(toml::Value::as_table)
            .and_then(|t| t.get(cua_driver::CODEX_MCP_SERVER_NAME))
            .is_some()
        {
            return Err(format!(
                "mcp_servers.{} が [mcp_servers.{}] 以外の形式 (インラインテーブルまたはドットキー) で定義されているため自動更新できない → 手で直す",
                cua_driver::CODEX_MCP_SERVER_NAME,
                cua_driver::CODEX_MCP_SERVER_NAME
            ));
        }
        if let Some(cfg) = cua_mcp {
            if let Some(last) = lines.last_mut()
                && !last.ends_with('\n')
            {
                last.push_str(newline);
            }
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(newline.to_string());
            }
            lines.push(render_cua_mcp_sections(cfg, newline));
        }
    }

    // 4. [projects."<trust_project>"] の trust_level = "trusted"
    if !trust_ok && let Some(proj) = trust_project {
        let projects = parsed.get("projects");
        if projects.is_some_and(|v| !v.is_table()) {
            return Err("projects がテーブルではないため更新できない".to_string());
        }
        let proj_val = projects
            .and_then(toml::Value::as_table)
            .and_then(|t| t.get(proj));
        if proj_val.is_some_and(|v| !v.is_table()) {
            return Err(format!(
                "projects.{} がテーブルではないため更新できない",
                toml_basic_string(proj)
            ));
        }
        let proj_tbl = proj_val.and_then(toml::Value::as_table);

        let sec_start = lines
            .iter()
            .position(|l| parse_table_header(l, trust_project) == HeaderKind::TargetProject);

        let want_kv_line = format!("{WANT_TRUST_KEY} = \"{WANT_TRUST_VALUE}\"{newline}");
        if let Some(sec_start) = sec_start {
            let sec_end = lines
                .iter()
                .enumerate()
                .skip(sec_start + 1)
                .find_map(|(i, l)| {
                    (parse_table_header(l, trust_project) != HeaderKind::None).then_some(i)
                })
                .unwrap_or(lines.len());

            if let Some((k_start, k_end)) =
                find_key_range(&lines, sec_start + 1, sec_end, WANT_TRUST_KEY)
            {
                lines.splice(k_start..k_end, std::iter::once(want_kv_line));
            } else {
                let mut ins_idx = sec_end;
                while ins_idx > sec_start + 1 && lines[ins_idx - 1].trim().is_empty() {
                    ins_idx -= 1;
                }
                if ins_idx > 0 && !lines[ins_idx - 1].ends_with('\n') {
                    lines[ins_idx - 1].push_str(newline);
                }
                lines.insert(ins_idx, want_kv_line);
            }
        } else {
            if proj_tbl.is_some() {
                return Err(format!(
                    "projects.{} が [projects.{}] 以外の形式 (インラインテーブルまたはドットキー) で既に定義されているため自動更新できない → 手で直す",
                    toml_basic_string(proj),
                    toml_basic_string(proj)
                ));
            }
            if let Some(last) = lines.last_mut()
                && !last.ends_with('\n')
            {
                last.push_str(newline);
            }
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(newline.to_string());
            }
            lines.push(format!("[projects.{}]{newline}", toml_basic_string(proj)));
            lines.push(want_kv_line);
        }
    }

    let new_text = lines.concat();
    let check: toml::Value =
        toml::from_str(&new_text).map_err(|e| format!("生成した TOML の検証に失敗 ({e})"))?;
    if !(is_fallback_ok(&check)
        && is_composer_ok(&check)
        && is_cua_mcp_ok(&check, cua_mcp)
        && is_project_trust_ok(&check, trust_project))
    {
        return Err(
            "生成した TOML の project_doc_fallback_filenames・[tui.keymap.composer]・[mcp_servers.cua_driver_dotfiles]・[projects.<worker>] が一致しない"
                .to_string(),
        );
    }
    Ok(Some(new_text))
}

pub struct CodexConfig;

impl Step for CodexConfig {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "codex-config",
            order: 50,
            title: "Codex CLI の ~/.codex/config.toml に project_doc_fallback_filenames・[tui.keymap.composer]・pjp mq 専用ワーカーの trust_level を設定する",
            gate: Gate::Tool("windowsCodex"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let p = path(ctx);
        let shown = p.display().to_string();
        let (existing, existed) = match std::fs::read_to_string(&p) {
            Ok(s) => (Some(s), true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, false),
            Err(e) => {
                ctx.say(format!("!! {shown} が読めない ({e})"));
                return vec![Outcome::new(
                    Kind::Failed,
                    format!("{shown} が読めない ({e})"),
                )];
            }
        };
        let cua_cfg = ctx
            .host
            .tool("windowsCuaDriver")
            .then(|| cua_driver::mcp_config(&ctx.roots));
        let worker_dir = mq_worker_dir_native_string(ctx);
        let next = match merge_config_toml_with_options(
            existing.as_deref(),
            cua_cfg.as_ref(),
            Some(&worker_dir),
        ) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {shown}: {e}"));
                return vec![Outcome::new(Kind::Failed, format!("{shown}: {e}"))];
            }
        };
        let Some(new_text) = next else {
            ctx.say(format!(
                "設定済みです: {shown} の project_doc_fallback_filenames・[tui.keymap.composer]・[projects]"
            ));
            return vec![Outcome::new(
                Kind::Ok,
                "config.toml の project_doc_fallback_filenames・[tui.keymap.composer]・[projects] は設定済み",
            )];
        };
        let kind = if existed { Kind::Fix } else { Kind::Missing };
        match mode {
            Mode::Check => {
                ctx.say(format!(
                    "project_doc_fallback_filenames・[tui.keymap.composer]・[projects] を書く (apply で): {shown}"
                ));
                vec![Outcome::new(
                    kind,
                    "config.toml の project_doc_fallback_filenames・[tui.keymap.composer]・[projects] が無い・違う → apply で書く",
                )]
            }
            Mode::DryRun { .. } => {
                ctx.say(format!(
                    "[dry-run] project_doc_fallback_filenames・[tui.keymap.composer]・[projects] を書く: {shown}"
                ));
                vec![Outcome::new(
                    kind,
                    "[dry-run] config.toml の project_doc_fallback_filenames・[tui.keymap.composer]・[projects] を書く",
                )]
            }
            Mode::Apply { .. } => {
                if existed {
                    let dir = ctx.state_dir.join("codex-config").join("backup");
                    match fsutil::backup_copy(&p, &dir, "config", BACKUPS) {
                        Ok(copied) => {
                            ctx.say(format!("前の中身を写しました: {}", copied.display()));
                        }
                        Err(e) => {
                            return vec![Outcome::new(
                                Kind::Failed,
                                format!("{shown} を控えに写せないので書かない ({e})"),
                            )];
                        }
                    }
                }
                match fsutil::write_atomic(&p, new_text.as_bytes()) {
                    Ok(()) => {
                        ctx.say(format!(
                            "更新しました: {shown} の project_doc_fallback_filenames・[tui.keymap.composer]・[projects]"
                        ));
                        vec![Outcome::new(
                            Kind::Ok,
                            "config.toml の project_doc_fallback_filenames・[tui.keymap.composer]・[projects] を書いた",
                        )]
                    }
                    Err(e) => vec![Outcome::new(
                        Kind::Failed,
                        format!("{shown} を書けない ({e})"),
                    )],
                }
            }
        }
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 新規作成で project_doc_fallback_filenames と [tui.keymap.composer] (queue = "tab" / submit = "enter") が書かれ、2 回目は冪等 (バックアップ無し)
    //! - 前の値 (queue = "enter" / submit = "ctrl-enter"、submit = ["enter", "ctrl-enter"]) を他キーとコメントを保持して新しい値へ書き換える
    //! - 既存のコメント/他キー/他テーブル・複数行配列・既存の [tui.keymap.composer] 内他キーとコメント・既存 [tui]/[tui.keymap.editor] を保持して更新する
    //! - CRLF 改行を保持する
    //! - 壊れた TOML やインラインテーブル等で別値定義済みの tui.keymap.composer は上書きせず Failed になる

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn want_submit() -> toml::Value {
        toml::Value::String("enter".to_string())
    }

    #[test]
    fn merges_and_preserves_comments_and_tables() {
        let initial =
            "# ユーザーコメント\nmodel = \"gpt-5\"\n\n[mcp_servers.demo]\ncommand = \"demo\"\n";
        let updated = merge_config_toml(Some(initial)).unwrap().unwrap();
        assert!(updated.contains("# ユーザーコメント"));
        assert!(updated.contains("model = \"gpt-5\""));
        assert!(updated.contains("[mcp_servers.demo]"));
        let parsed: toml::Value = toml::from_str(&updated).unwrap();
        assert_eq!(
            parsed["project_doc_fallback_filenames"],
            toml::Value::Array(vec![toml::Value::String("CLAUDE.md".to_string())])
        );
        assert_eq!(
            parsed["tui"]["keymap"]["composer"]["queue"].as_str(),
            Some("tab")
        );
        assert_eq!(parsed["tui"]["keymap"]["composer"]["submit"], want_submit());
        assert!(merge_config_toml(Some(&updated)).unwrap().is_none());

        let multiline = "project_doc_fallback_filenames = [\n  \"OLD.md\",\n]\nmodel = \"o3\"\n";
        let replaced = merge_config_toml(Some(multiline)).unwrap().unwrap();
        let parsed: toml::Value = toml::from_str(&replaced).unwrap();
        assert_eq!(parsed["model"].as_str(), Some("o3"));
        assert_eq!(
            parsed["project_doc_fallback_filenames"][0].as_str(),
            Some("CLAUDE.md")
        );
        assert_eq!(
            parsed["tui"]["keymap"]["composer"]["queue"].as_str(),
            Some("tab")
        );
        assert_eq!(parsed["tui"]["keymap"]["composer"]["submit"], want_submit());

        assert!(merge_config_toml(Some("model = [\n")).is_err());
    }

    #[test]
    fn updates_existing_composer_section_and_handles_edge_cases() {
        // 既存 [tui.keymap.composer] の他キー・コメント保持 + queue 更新 + submit 追加
        let existing_composer = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n\n[tui.keymap.composer] # comment\n# 保持されるコメント\nother_action = \"ctrl-x\"\nqueue = \"ctrl-q\"\n\n[mcp_servers.demo]\ncommand = \"demo\"\n";
        let updated = merge_config_toml(Some(existing_composer)).unwrap().unwrap();
        assert!(updated.contains("# 保持されるコメント"));
        assert!(updated.contains("other_action = \"ctrl-x\""));
        let parsed: toml::Value = toml::from_str(&updated).unwrap();
        assert_eq!(
            parsed["tui"]["keymap"]["composer"]["other_action"].as_str(),
            Some("ctrl-x")
        );
        assert_eq!(
            parsed["tui"]["keymap"]["composer"]["queue"].as_str(),
            Some("tab")
        );
        assert_eq!(parsed["tui"]["keymap"]["composer"]["submit"], want_submit());
        assert_eq!(
            parsed["mcp_servers"]["demo"]["command"].as_str(),
            Some("demo")
        );
        assert!(merge_config_toml(Some(&updated)).unwrap().is_none());

        // 既存 [tui] と [tui.keymap.editor] と共存 + CRLF 保持
        let with_tui = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\r\n\r\n[tui]\r\nnotifications = true\r\n\r\n[tui.keymap.editor]\r\ninsert_newline = \"ctrl-j\"\r\n";
        let updated_tui = merge_config_toml(Some(with_tui)).unwrap().unwrap();
        assert!(
            updated_tui
                .contains("[tui.keymap.composer]\r\nqueue = \"tab\"\r\nsubmit = \"enter\"\r\n")
        );
        let parsed_tui: toml::Value = toml::from_str(&updated_tui).unwrap();
        assert_eq!(parsed_tui["tui"]["notifications"].as_bool(), Some(true));
        assert_eq!(
            parsed_tui["tui"]["keymap"]["editor"]["insert_newline"].as_str(),
            Some("ctrl-j")
        );
        assert_eq!(
            parsed_tui["tui"]["keymap"]["composer"]["submit"],
            want_submit()
        );

        // インラインテーブルで期待値どおりなら冪等 (None)、別値なら Err
        let inline_ok = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n[tui.keymap]\ncomposer = { queue = \"tab\", submit = \"enter\" }\n";
        assert!(merge_config_toml(Some(inline_ok)).unwrap().is_none());

        let inline_conflict = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n[tui.keymap]\ncomposer = { queue = \"enter\", submit = \"ctrl-enter\" }\n";
        assert!(merge_config_toml(Some(inline_conflict)).is_err());
    }

    #[test]
    fn rewrites_previous_enter_queue_values() {
        // 前の dotfiles が書いた値 (Enter で積み、Ctrl+Enter で送る) を新しい値へ書き換え、他キーとコメントを残す
        let previous = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\nmodel = \"gpt-5\"\n\n[tui.keymap.composer]\n# 前の値\nqueue = \"enter\"\nsubmit = \"ctrl-enter\"\n\n[mcp_servers.demo]\ncommand = \"demo\"\n";
        let updated = merge_config_toml(Some(previous)).unwrap().unwrap();
        assert_eq!(
            updated,
            "project_doc_fallback_filenames = [\"CLAUDE.md\"]\nmodel = \"gpt-5\"\n\n[tui.keymap.composer]\n# 前の値\nqueue = \"tab\"\nsubmit = \"enter\"\n\n[mcp_servers.demo]\ncommand = \"demo\"\n"
        );
        assert!(merge_config_toml(Some(&updated)).unwrap().is_none());

        // 1 つ前の dotfiles が書いた値 (submit = ["enter", "ctrl-enter"]) は、配列を文字列の "enter" に書き換える
        let enter_and_ctrl = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n\n[tui.keymap.composer]\nqueue = \"tab\"\nsubmit = [\"enter\", \"ctrl-enter\"]\n";
        let updated = merge_config_toml(Some(enter_and_ctrl)).unwrap().unwrap();
        assert_eq!(
            updated,
            "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n\n[tui.keymap.composer]\nqueue = \"tab\"\nsubmit = \"enter\"\n"
        );
        assert!(merge_config_toml(Some(&updated)).unwrap().is_none());

        // 複数行に分けた配列も 1 行の文字列に書き換え、後ろのキーを残す
        let multiline_submit = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n\n[tui.keymap.composer]\nqueue = \"tab\"\nsubmit = [\n  \"enter\",\n  \"ctrl-enter\",\n]\nother = \"x\"\n";
        let updated = merge_config_toml(Some(multiline_submit)).unwrap().unwrap();
        let parsed: toml::Value = toml::from_str(&updated).unwrap();
        assert_eq!(parsed["tui"]["keymap"]["composer"]["submit"], want_submit());
        assert_eq!(
            parsed["tui"]["keymap"]["composer"]["other"].as_str(),
            Some("x")
        );
    }

    #[test]
    fn step_backs_up_and_rejects_broken_toml() {
        let t = TempDir::new("codex-config");
        let run = |mode: Mode| {
            let sys = FakeSys::new(|_| unreachable!());
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            CodexConfig.run(&mut ctx, mode).remove(0)
        };
        assert_eq!(run(Mode::Check).kind, Kind::Missing);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        assert_eq!(run(Mode::Check).kind, Kind::Ok);
        assert!(!t.path().join("state/codex-config/backup").exists());

        t.write("home/.codex/config.toml", "model = \"gpt-5\"\n");
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        assert!(t.path().join("state/codex-config/backup").is_dir());

        t.write("home/.codex/config.toml", "model = [\n");
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(
            std::fs::read_to_string(t.path().join("home/.codex/config.toml")).unwrap(),
            "model = [\n"
        );
    }

    #[test]
    fn cua_mcp_section_adds_updates_and_removes_without_touching_others() {
        let roots = Roots::from_home(Path::new(r"C:\Users\alice"));
        let cfg = cua_driver::mcp_config(&roots);

        // 既存設定 + 他の mcp_servers がある状態へ追加 (enabled = false)
        let base = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n\n[tui.keymap.composer]\nqueue = \"tab\"\nsubmit = \"enter\"\n\n[mcp_servers.other]\ncommand = \"other-mcp\"\n";
        let added = merge_config_toml_with_cua(Some(base), Some(&cfg))
            .unwrap()
            .expect("追加される");
        let parsed: toml::Value = toml::from_str(&added).unwrap();
        assert_eq!(
            parsed["mcp_servers"]["other"]["command"].as_str(),
            Some("other-mcp")
        );
        let cua = &parsed["mcp_servers"]["cua_driver_dotfiles"];
        assert_eq!(cua["enabled"].as_bool(), Some(false));
        assert_eq!(cua["command"].as_str(), Some(cfg.command.as_str()));
        assert_eq!(
            cua["env"]["CUA_DRIVER_PERMISSION_MODE"].as_str(),
            Some("bounded")
        );
        assert_eq!(
            cua["env"]["CUA_DRIVER_RS_TELEMETRY_ENABLED"].as_str(),
            Some("false")
        );

        // 2 回目は冪等 (None)
        assert!(
            merge_config_toml_with_cua(Some(&added), Some(&cfg))
                .unwrap()
                .is_none()
        );

        // enabled = true に変えてあっても false へ戻す
        let drifted = added.replace("enabled = false", "enabled = true");
        let fixed = merge_config_toml_with_cua(Some(&drifted), Some(&cfg))
            .unwrap()
            .expect("enabled = false に戻る");
        let parsed_fixed: toml::Value = toml::from_str(&fixed).unwrap();
        assert_eq!(
            parsed_fixed["mcp_servers"]["cua_driver_dotfiles"]["enabled"].as_bool(),
            Some(false)
        );

        // windowsCuaDriver = false (None) で cua_driver_dotfiles だけ消え、他は残る
        let removed = merge_config_toml_with_cua(Some(&fixed), None)
            .unwrap()
            .expect("削除される");
        let parsed_removed: toml::Value = toml::from_str(&removed).unwrap();
        assert!(
            parsed_removed["mcp_servers"]
                .as_table()
                .unwrap()
                .get("cua_driver_dotfiles")
                .is_none()
        );
        assert_eq!(
            parsed_removed["mcp_servers"]["other"]["command"].as_str(),
            Some("other-mcp")
        );
        assert!(
            merge_config_toml_with_cua(Some(&removed), None)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn trust_project_adds_updates_preserves_and_rejects_conflicts() {
        let win_worker = r"C:\Users\alice\.local\state\pjp\mq\worker";

        // 1. 新規作成: Windows パスが \\ で適切にエスケープされ再パースで復元される
        let created = merge_config_toml_with_options(None, None, Some(win_worker))
            .unwrap()
            .unwrap();
        assert!(
            created.contains(r#"[projects."C:\\Users\\alice\\.local\\state\\pjp\\mq\\worker"]"#)
        );
        let parsed: toml::Value = toml::from_str(&created).unwrap();
        assert_eq!(
            parsed["projects"][win_worker]["trust_level"].as_str(),
            Some("trusted")
        );
        assert!(
            merge_config_toml_with_options(Some(&created), None, Some(win_worker))
                .unwrap()
                .is_none()
        );

        // 2. 既存 [projects."<path>"] (基本文字列・他キー・コメント・他プロジェクト・CRLF 保持)
        let existing = concat!(
            "project_doc_fallback_filenames = [\"CLAUDE.md\"]\r\n",
            "\r\n",
            "[tui.keymap.composer]\r\n",
            "queue = \"tab\"\r\n",
            "submit = \"enter\"\r\n",
            "\r\n",
            "[projects.\"C:\\\\Users\\\\alice\\\\other\"]\r\n",
            "trust_level = \"trusted\"\r\n",
            "\r\n",
            "[projects.\"C:\\\\Users\\\\alice\\\\.local\\\\state\\\\pjp\\\\mq\\\\worker\"] # keep\r\n",
            "# project comment\r\n",
            "sandbox_mode = \"workspace-write\"\r\n",
            "trust_level = \"untrusted\"\r\n",
        );
        let updated = merge_config_toml_with_options(Some(existing), None, Some(win_worker))
            .unwrap()
            .unwrap();
        assert!(updated.contains("# project comment\r\n"));
        assert!(updated.contains("sandbox_mode = \"workspace-write\"\r\n"));
        assert!(updated.contains("trust_level = \"trusted\"\r\n"));
        let parsed2: toml::Value = toml::from_str(&updated).unwrap();
        assert_eq!(
            parsed2["projects"][r"C:\Users\alice\other"]["trust_level"].as_str(),
            Some("trusted")
        );
        assert_eq!(
            parsed2["projects"][win_worker]["sandbox_mode"].as_str(),
            Some("workspace-write")
        );
        assert_eq!(
            parsed2["projects"][win_worker]["trust_level"].as_str(),
            Some("trusted")
        );
        assert!(
            merge_config_toml_with_options(Some(&updated), None, Some(win_worker))
                .unwrap()
                .is_none()
        );

        // 3. シングルクォートのリテラル文字列テーブルでも既存セクションを認識して trust_level を足す
        let literal_header = concat!(
            "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n",
            "\n",
            "[tui.keymap.composer]\n",
            "queue = \"tab\"\n",
            "submit = \"enter\"\n",
            "\n",
            "[projects.'C:\\Users\\alice\\.local\\state\\pjp\\mq\\worker']\n",
            "extra = true\n",
        );
        let lit_updated =
            merge_config_toml_with_options(Some(literal_header), None, Some(win_worker))
                .unwrap()
                .unwrap();
        let parsed_lit: toml::Value = toml::from_str(&lit_updated).unwrap();
        assert_eq!(
            parsed_lit["projects"][win_worker]["extra"].as_bool(),
            Some(true)
        );
        assert_eq!(
            parsed_lit["projects"][win_worker]["trust_level"].as_str(),
            Some("trusted")
        );
        assert!(
            merge_config_toml_with_options(Some(&lit_updated), None, Some(win_worker))
                .unwrap()
                .is_none()
        );

        // 4. インラインテーブルで既に trusted なら冪等 (None)、別値なら Err で保護
        let inline_ok = concat!(
            "project_doc_fallback_filenames = [\"CLAUDE.md\"]\n",
            "[tui.keymap.composer]\n",
            "queue = \"tab\"\n",
            "submit = \"enter\"\n",
            "[projects]\n",
            "\"C:\\\\Users\\\\alice\\\\.local\\\\state\\\\pjp\\\\mq\\\\worker\" = { trust_level = \"trusted\" }\n",
        );
        assert!(
            merge_config_toml_with_options(Some(inline_ok), None, Some(win_worker))
                .unwrap()
                .is_none()
        );

        let inline_conflict = inline_ok.replace("\"trusted\"", "\"untrusted\"");
        assert!(
            merge_config_toml_with_options(Some(&inline_conflict), None, Some(win_worker)).is_err()
        );

        // 5. projects が非テーブルなら Err
        let bad_projects = "project_doc_fallback_filenames = [\"CLAUDE.md\"]\nprojects = \"bad\"\n[tui.keymap.composer]\nqueue = \"tab\"\nsubmit = \"enter\"\n";
        assert!(
            merge_config_toml_with_options(Some(bad_projects), None, Some(win_worker)).is_err()
        );
    }
}
