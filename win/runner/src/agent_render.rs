//! 3 エージェント (`claude` / `agy` / `codex`) 向けの薄い条件ブロックレンダラと `metadata.pjp-targets` 解析。
//!
//! Linux の `nix/scripts/agent-render.sh`・`nix/lib/agent-render.nix` と完全に同じ契約・同じバイト列を出力する。
//!
//! - 対象エージェント: `claude` / `agy` / `codex`
//! - 条件ブロック構文 (fenced code block の外側のみ):
//!   - `<!-- @agent: <list> -->`
//!   - `<!-- @elif-agent: <list> -->`
//!   - `<!-- @else -->`
//!   - `<!-- @end -->`
//!   - `<!-- @host: <条件> -->` (ホストの値で出し分ける。条件は `onePassword` か `!onePassword` の 1 つ。`@else`・`@end` は
//!     `@agent` と同じで、`@elif-agent` は書けない。`@agent` と `@host` は互いにネストできない。ホストの値 (`Host`) を渡さずに
//!     `@host` があればエラー)
//! - プレースホルダ: `@SKILL_DIR@` (fenced code block 内も含めて `/` 区切り・末尾 `/` なしの絶対パスへ置換)
//! - 正規化: CRLF → LF、先頭・末尾の空行除去、2 行以上連続する空行を 1 行 (`\n\n`) へ圧縮、非空なら末尾 `\n` 1 つ

use std::fmt;
use std::path::Path;

/// ビルド・配布先のエージェント識別子。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Agent {
    Claude,
    Agy,
    Codex,
}

impl Agent {
    /// 全 3 エージェント (既定の並び)。
    pub const ALL: [Agent; 3] = [Agent::Claude, Agent::Agy, Agent::Codex];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "claude" => Some(Agent::Claude),
            "agy" => Some(Agent::Agy),
            "codex" => Some(Agent::Codex),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Agy => "agy",
            Agent::Codex => "codex",
        }
    }
}

impl fmt::Display for Agent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `<!-- @host: … -->` を決めるホストの値。Linux は `dotfiles.onePassword.enable`、Windows はホストの値の `[tools] onePassword`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Host {
    pub one_password: bool,
}

impl Host {
    /// `@host:` に書ける条件の名前。名前を足すときは 3 つの実装 (sh・Nix・Rust) に同じく足す (parity の試験が展開を突き合わせる)
    pub const FEATURES: [&'static str; 1] = ["onePassword"];

    /// ホストの値から作る (`[tools] onePassword`)
    pub fn of(values: &crate::host::HostValues) -> Self {
        Host {
            one_password: values.tool("onePassword"),
        }
    }

    fn has(self, name: &str) -> bool {
        match name {
            "onePassword" => self.one_password,
            _ => false,
        }
    }
}

/// `@SKILL_DIR@` に埋め込むパスを `/` 区切り・末尾 `/` なしへ正規化する。
/// Windows の verbatim prefix (`\\?\`, `\\?\UNC\`) も外す。
pub fn normalize_skill_dir(raw: &str) -> String {
    let stripped = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!("//{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.to_string()
    };
    let mut slashed = stripped.replace('\\', "/");
    while slashed.len() > 1 && slashed.ends_with('/') {
        slashed.pop();
    }
    slashed
}

/// `Path` を `@SKILL_DIR@` 用の正規化文字列へ変換する。
pub fn skill_dir_str(path: &Path) -> String {
    normalize_skill_dir(&path.to_string_lossy())
}

/// 行が fenced code block の開始か判定し、開始なら `(fence文字, 長さ)` を返す。
fn fence_open(line: &str) -> Option<(char, usize)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && i < 3 && bytes[i] == b' ' {
        i += 1;
    }
    let rest = &line[i..];
    let ch = rest.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let count = rest.chars().take_while(|&c| c == ch).count();
    if count < 3 {
        return None;
    }
    let info = &rest[count..];
    if ch == '`' && info.contains('`') {
        return None;
    }
    Some((ch, count))
}

/// 行が `(fence_char, fence_len)` の閉じ fence か判定する。
fn fence_close(line: &str, fence_char: char, fence_len: usize) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && i < 3 && bytes[i] == b' ' {
        i += 1;
    }
    let rest = &line[i..];
    let count = rest.chars().take_while(|&c| c == fence_char).count();
    if count < fence_len {
        return false;
    }
    rest[count..].chars().all(|c| c == ' ' || c == '\t')
}

enum Directive {
    Agent(Vec<Agent>),
    ElifAgent(Vec<Agent>),
    Host { name: String, negate: bool },
    Else,
    End,
}

/// `@host:` の条件 (`onePassword`・`!onePassword`) を読む。1 つだけで、名前は `Host::FEATURES` のどれか
fn parse_host_cond(raw: &str, line_no: usize) -> Result<(String, bool), String> {
    let toks: Vec<&str> = raw
        .split([',', ' ', '\t'])
        .filter(|t| !t.is_empty())
        .collect();
    let tok = match toks.as_slice() {
        [] => return Err(format!("{line_no} 行目: ホストの条件が指定されていません")),
        [t] => *t,
        _ => return Err(format!("{line_no} 行目: ホストの条件は 1 つだけ書けます")),
    };
    let (negate, name) = match tok.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, tok),
    };
    if !Host::FEATURES.contains(&name) {
        return Err(format!(
            "{line_no} 行目: 未知のホストの条件 '{name}' (onePassword のみ指定できます)"
        ));
    }
    Ok((name.to_string(), negate))
}

fn parse_agent_list(raw: &str, line_no: usize) -> Result<Vec<Agent>, String> {
    let mut out = Vec::new();
    for tok in raw.split([',', ' ', '\t']) {
        if tok.is_empty() {
            continue;
        }
        let Some(agent) = Agent::parse(tok) else {
            return Err(format!(
                "{line_no} 行目: 未知のエージェント名 '{tok}' (claude / agy / codex のみ指定できます)"
            ));
        };
        out.push(agent);
    }
    if out.is_empty() {
        return Err(format!(
            "{line_no} 行目: エージェント名が指定されていません"
        ));
    }
    Ok(out)
}

fn is_directive_boundary(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') || rest.starts_with(':')
}

fn parse_directive(line: &str, line_no: usize) -> Result<Option<Directive>, String> {
    let trimmed = line.trim_matches(|c| c == ' ' || c == '\t');
    let Some(body) = trimmed
        .strip_prefix("<!--")
        .and_then(|s| s.strip_suffix("-->"))
    else {
        return Ok(None);
    };
    let inner = body.trim_matches(|c| c == ' ' || c == '\t');
    if let Some(rest) = inner.strip_prefix("@agent:") {
        let list = parse_agent_list(rest, line_no)?;
        return Ok(Some(Directive::Agent(list)));
    }
    if let Some(rest) = inner.strip_prefix("@elif-agent:") {
        let list = parse_agent_list(rest, line_no)?;
        return Ok(Some(Directive::ElifAgent(list)));
    }
    if let Some(rest) = inner.strip_prefix("@host:") {
        let (name, negate) = parse_host_cond(rest, line_no)?;
        return Ok(Some(Directive::Host { name, negate }));
    }
    if inner == "@else" {
        return Ok(Some(Directive::Else));
    }
    if inner == "@end" {
        return Ok(Some(Directive::End));
    }
    for kw in ["@agent", "@elif-agent", "@host", "@else", "@end"] {
        if let Some(rest) = inner.strip_prefix(kw)
            && is_directive_boundary(rest)
        {
            return Err(format!(
                "{line_no} 行目: 不正な条件ディレクティブ構文です: {trimmed}"
            ));
        }
    }
    Ok(None)
}

#[derive(Clone, Copy)]
struct BlockState {
    /// `@host` のブロックか (`@agent` なら false)
    host: bool,
    matched: bool,
    active: bool,
    seen_else: bool,
}

/// 薄い条件ブロックと `@SKILL_DIR@` を展開して対象エージェント向け Markdown を返す。
/// `host` が None のときに `@host` のブロックがあればエラー (ホストの値を知らない呼び手が黙ってどちらかに倒さない)。
pub fn render_markdown(
    input: &str,
    target: Agent,
    skill_dir: Option<&str>,
    host: Option<Host>,
) -> Result<String, String> {
    let normalized = input.replace("\r\n", "\n");
    let skill_dir_norm = skill_dir.map(normalize_skill_dir);
    let mut fence: Option<(char, usize)> = None;
    let mut block: Option<BlockState> = None;
    let mut out_lines: Vec<String> = Vec::new();

    for (idx, raw_line) in normalized.lines().enumerate() {
        let line_no = idx + 1;

        if let Some((fc, fl)) = fence {
            if fence_close(raw_line, fc, fl) {
                fence = None;
            }
            if block.is_none_or(|b| b.active) {
                out_lines.push(raw_line.to_string());
            }
            continue;
        }

        if let Some(opened) = fence_open(raw_line) {
            fence = Some(opened);
            if block.is_none_or(|b| b.active) {
                out_lines.push(raw_line.to_string());
            }
            continue;
        }

        if let Some(dir) = parse_directive(raw_line, line_no)? {
            match dir {
                Directive::Agent(list) => {
                    if block.is_some() {
                        return Err(format!("{line_no} 行目: @agent ブロックはネストできません"));
                    }
                    let hit = list.contains(&target);
                    block = Some(BlockState {
                        host: false,
                        matched: hit,
                        active: hit,
                        seen_else: false,
                    });
                }
                Directive::Host { name, negate } => {
                    if block.is_some() {
                        return Err(format!("{line_no} 行目: @host ブロックはネストできません"));
                    }
                    let Some(h) = host else {
                        return Err(format!(
                            "{line_no} 行目: @host ブロックを展開するホストの値が渡されていません"
                        ));
                    };
                    let hit = h.has(&name) != negate;
                    block = Some(BlockState {
                        host: true,
                        matched: hit,
                        active: hit,
                        seen_else: false,
                    });
                }
                Directive::ElifAgent(list) => {
                    let Some(st) = block.as_mut() else {
                        return Err(format!(
                            "{line_no} 行目: 対応する @agent が無い @elif-agent です"
                        ));
                    };
                    if st.host {
                        return Err(format!(
                            "{line_no} 行目: @host ブロックに @elif-agent は書けません"
                        ));
                    }
                    if st.seen_else {
                        return Err(format!(
                            "{line_no} 行目: @else の後に @elif-agent は書けません"
                        ));
                    }
                    if st.matched {
                        st.active = false;
                    } else {
                        let hit = list.contains(&target);
                        st.matched = hit;
                        st.active = hit;
                    }
                }
                Directive::Else => {
                    let Some(st) = block.as_mut() else {
                        return Err(format!(
                            "{line_no} 行目: 対応する @agent・@host が無い @else です"
                        ));
                    };
                    if st.seen_else {
                        return Err(format!("{line_no} 行目: @else が重複しています"));
                    }
                    st.active = !st.matched;
                    st.matched = true;
                    st.seen_else = true;
                }
                Directive::End => {
                    if block.is_none() {
                        return Err(format!(
                            "{line_no} 行目: 対応する @agent・@host が無い @end です"
                        ));
                    }
                    block = None;
                }
            }
            continue;
        }

        if block.is_none_or(|b| b.active) {
            out_lines.push(raw_line.to_string());
        }
    }

    if let Some(st) = block {
        let kind = if st.host { "@host" } else { "@agent" };
        return Err(format!("EOF: {kind} ブロックが @end で閉じられていません"));
    }

    if let Some(ref sd) = skill_dir_norm {
        for line in &mut out_lines {
            if line.contains("@SKILL_DIR@") {
                *line = line.replace("@SKILL_DIR@", sd);
            }
        }
    }

    // 先頭の空行を落とす
    let start = out_lines
        .iter()
        .position(|l| !l.is_empty())
        .unwrap_or(out_lines.len());
    // 末尾の空行を落とす
    let end = out_lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(start, |i| i + 1);

    if start >= end {
        return Ok(String::new());
    }

    let mut result = String::new();
    let mut prev_blank = false;
    for line in &out_lines[start..end] {
        let is_blank = line.is_empty();
        if is_blank && prev_blank {
            continue;
        }
        result.push_str(line);
        result.push('\n');
        prev_blank = is_blank;
    }
    Ok(result)
}

/// `SKILL.md` の YAML frontmatter から `metadata.pjp-targets` を読む。
/// 省略時は全 3 エージェント (`Agent::ALL`) を返す。
pub fn skill_targets(skill_md: &str) -> Result<Vec<Agent>, String> {
    let normalized = skill_md.replace("\r\n", "\n");
    let mut lines = normalized.lines();
    let Some(first) = lines.next() else {
        return Ok(Agent::ALL.to_vec());
    };
    if first.trim_end_matches([' ', '\t']) != "---" {
        return Ok(Agent::ALL.to_vec());
    }

    let mut in_meta = false;
    let mut depth: Option<usize> = None;

    for (idx, line) in lines.enumerate() {
        let line_no = idx + 2;
        if line.trim_end_matches([' ', '\t']) == "---" {
            break;
        }
        let first_char = line.chars().next();
        if let Some(c) = first_char
            && c != ' '
            && c != '\t'
            && c != '#'
        {
            in_meta = line.strip_prefix("metadata:").is_some_and(|rest| {
                let t = rest.trim_start_matches([' ', '\t']);
                t.is_empty() || t.starts_with('#')
            });
            depth = None;
            continue;
        }
        if !in_meta {
            continue;
        }
        let trimmed = line.trim_matches([' ', '\t']);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line
            .bytes()
            .take_while(|&b| b == b' ' || b == b'\t')
            .count();
        let d = *depth.get_or_insert(indent);
        if indent != d {
            continue;
        }
        let rest = &line[indent..];
        let Some(val_raw) = rest.strip_prefix("pjp-targets:") else {
            continue;
        };
        let mut val = val_raw.trim_start_matches([' ', '\t']);
        // 末尾コメント (` #...`) を除去
        if let Some(pos) = val.find(" #").or_else(|| val.find("\t#")) {
            val = &val[..pos];
        }
        val = val.trim_end_matches([' ', '\t']);
        if val.len() >= 2
            && ((val.starts_with('"') && val.ends_with('"'))
                || (val.starts_with('\'') && val.ends_with('\'')))
        {
            val = &val[1..val.len() - 1];
        }
        let mut out = Vec::new();
        for tok in val.split([' ', '\t']) {
            if tok.is_empty() {
                continue;
            }
            let Some(agent) = Agent::parse(tok) else {
                return Err(format!(
                    "{line_no} 行目: metadata.pjp-targets に未知のエージェント名 '{tok}' があります"
                ));
            };
            if out.contains(&agent) {
                return Err(format!(
                    "{line_no} 行目: metadata.pjp-targets に '{tok}' が重複しています"
                ));
            }
            out.push(agent);
        }
        if out.is_empty() {
            return Err(format!("{line_no} 行目: metadata.pjp-targets が空です"));
        }
        return Ok(out);
    }

    Ok(Agent::ALL.to_vec())
}

/// `skill_md` が `target` 向けに出力対象か判定する。
pub fn skill_supports_target(skill_md: &str, target: Agent) -> Result<bool, String> {
    Ok(skill_targets(skill_md)?.contains(&target))
}

/// 共通指示コア (`nix/files/agents/INSTRUCTIONS.md` + 任意で `INSTRUCTIONS.dev-tracker.md`) を
/// `head` (OS・エージェント別の冒頭) と結合し、`target` と `host` 向けに条件ブロック展開する。
pub fn compose_instructions(
    head: &str,
    common: &str,
    dev_tracker: Option<&str>,
    target: Agent,
    host: Host,
) -> Result<String, String> {
    let mut combined = head.replace("\r\n", "\n");
    if !combined.ends_with('\n') {
        combined.push('\n');
    }
    combined.push('\n');
    combined.push_str(&common.replace("\r\n", "\n"));
    if !combined.ends_with('\n') {
        combined.push('\n');
    }
    if let Some(dt) = dev_tracker {
        combined.push('\n');
        combined.push_str(&dt.replace("\r\n", "\n"));
    }
    render_markdown(&combined, target, None, Some(host))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `@agent:`・`@elif-agent:`・`@else`・`@end` が 3 agent それぞれに正しく展開され、3 行以上の連続空行が 1 行の空行に正規化される
    //! - fenced code block (```` ``` ```` と `~~~`) の内側のディレクティブ文字列はリテラルとして素通しされる
    //! - `@SKILL_DIR@` が fenced code block 内も含めて `/` 区切り・末尾 `/` なしへ置換される
    //! - 未知エージェント名・ネスト・対応しない `@elif-agent`/`@else`/`@end`・`@else` 後の分岐・EOF 閉じ忘れがすべてエラーになる
    //! - `@host:` が on・off のホストで出し分けられ (frontmatter の description の中も、`!` の否定も)、未知・空・2 つの条件・
    //!   `@host` の中の `@elif-agent`・`@agent` との入れ子がエラーになる。ホストの値を渡さずに `@host` があればエラー
    //! - `metadata.pjp-targets` の省略・単一・複数・エラー (空・未知・重複) が正しく判定される
    //! - Linux の `nix/scripts/agent-render.sh` と全フィクスチャでバイト単位完全一致する (`DOTFILES_WIN_BASH_PARITY=1`)

    use super::*;

    const SAMPLE_DOC: &str = "\
<!-- @agent: claude -->
claude-only-head
<!-- @end -->

# 共通見出し

<!-- @agent: claude -->
Claude 固有の説明
<!-- @elif-agent: agy, codex -->
agy と codex 共通の説明
<!-- @else -->
ここには来ない
<!-- @end -->

```md
<!-- @agent: claude -->
これはリテラル: @SKILL_DIR@/scripts/run.sh
<!-- @end -->
```

~~~text
<!-- @agent: unknown -->
チルダ fence 内も素通し
~~~

本文での参照: `@SKILL_DIR@/scripts/tool.sh`



<!-- @agent: codex -->
Codex だけ
<!-- @end -->

おわり
";

    #[test]
    fn renders_for_all_three_agents() {
        let c = render_markdown(
            SAMPLE_DOC,
            Agent::Claude,
            Some(r"C:\repo\skills\pjp-x\"),
            None,
        )
        .unwrap();
        assert_eq!(
            c,
            "\
claude-only-head

# 共通見出し

Claude 固有の説明

```md
<!-- @agent: claude -->
これはリテラル: C:/repo/skills/pjp-x/scripts/run.sh
<!-- @end -->
```

~~~text
<!-- @agent: unknown -->
チルダ fence 内も素通し
~~~

本文での参照: `C:/repo/skills/pjp-x/scripts/tool.sh`

おわり
"
        );

        let a =
            render_markdown(SAMPLE_DOC, Agent::Agy, Some("/nix/store/abc-pjp-x/"), None).unwrap();
        assert_eq!(
            a,
            "\
# 共通見出し

agy と codex 共通の説明

```md
<!-- @agent: claude -->
これはリテラル: /nix/store/abc-pjp-x/scripts/run.sh
<!-- @end -->
```

~~~text
<!-- @agent: unknown -->
チルダ fence 内も素通し
~~~

本文での参照: `/nix/store/abc-pjp-x/scripts/tool.sh`

おわり
"
        );

        let x =
            render_markdown(SAMPLE_DOC, Agent::Codex, Some("/home/u/skills/pjp-x"), None).unwrap();
        assert_eq!(
            x,
            "\
# 共通見出し

agy と codex 共通の説明

```md
<!-- @agent: claude -->
これはリテラル: /home/u/skills/pjp-x/scripts/run.sh
<!-- @end -->
```

~~~text
<!-- @agent: unknown -->
チルダ fence 内も素通し
~~~

本文での参照: `/home/u/skills/pjp-x/scripts/tool.sh`

Codex だけ

おわり
"
        );
    }

    #[test]
    fn rejects_invalid_directives() {
        let bad = [
            "<!-- @agent: foo -->\nx\n<!-- @end -->\n",
            "<!-- @agent: -->\nx\n<!-- @end -->\n",
            "<!-- @agent: claude -->\n<!-- @agent: agy -->\nx\n<!-- @end -->\n<!-- @end -->\n",
            "<!-- @elif-agent: agy -->\nx\n<!-- @end -->\n",
            "<!-- @else -->\nx\n<!-- @end -->\n",
            "<!-- @end -->\n",
            "<!-- @agent: claude -->\na\n<!-- @else -->\nb\n<!-- @elif-agent: agy -->\nc\n<!-- @end -->\n",
            "<!-- @agent: claude -->\na\n<!-- @else -->\nb\n<!-- @else -->\nc\n<!-- @end -->\n",
            "<!-- @agent: claude -->\nunclosed\n",
            "<!-- @agent claude -->\nx\n<!-- @end -->\n",
            "<!-- @else extra -->\n",
            "<!-- @end extra -->\n",
            "<!-- @host: foo -->\nx\n<!-- @end -->\n",
            "<!-- @host: -->\nx\n<!-- @end -->\n",
            "<!-- @host: ! -->\nx\n<!-- @end -->\n",
            "<!-- @host: onePassword onePassword -->\nx\n<!-- @end -->\n",
            "<!-- @host onePassword -->\nx\n<!-- @end -->\n",
            "<!-- @host: onePassword -->\na\n<!-- @elif-agent: agy -->\nb\n<!-- @end -->\n",
            "<!-- @host: onePassword -->\n<!-- @agent: claude -->\nx\n<!-- @end -->\n<!-- @end -->\n",
            "<!-- @agent: claude -->\n<!-- @host: onePassword -->\nx\n<!-- @end -->\n<!-- @end -->\n",
            "<!-- @host: onePassword -->\na\n<!-- @else -->\nb\n<!-- @else -->\nc\n<!-- @end -->\n",
            "<!-- @host: !onePassword -->\nunclosed\n",
        ];
        for src in bad {
            assert!(
                render_markdown(src, Agent::Claude, None, Some(Host::default())).is_err(),
                "エラーになるべき: {src:?}"
            );
        }
    }

    const HOST_DOC: &str = "\
---
name: pjp-x
description: >-
  <!-- @host: onePassword -->
  1Password で
  <!-- @else -->
  1Password なしで
  <!-- @end -->
---

<!-- @host: onePassword -->
on の本文
<!-- @else -->
off の本文
<!-- @end -->

<!-- @agent: claude -->
claude だけ
<!-- @end -->

<!-- @host: !onePassword -->
off だけ
<!-- @end -->

```md
<!-- @host: unknown -->
fence の中は素通し
```
";

    #[test]
    fn renders_host_blocks() {
        let on = Host { one_password: true };
        let off = Host {
            one_password: false,
        };
        assert_eq!(
            render_markdown(HOST_DOC, Agent::Claude, None, Some(on)).unwrap(),
            "\
---
name: pjp-x
description: >-
  1Password で
---

on の本文

claude だけ

```md
<!-- @host: unknown -->
fence の中は素通し
```
"
        );
        assert_eq!(
            render_markdown(HOST_DOC, Agent::Agy, None, Some(off)).unwrap(),
            "\
---
name: pjp-x
description: >-
  1Password なしで
---

off の本文

off だけ

```md
<!-- @host: unknown -->
fence の中は素通し
```
"
        );
        // ホストの値を渡さなければ、@host のある文書はエラー。@host の無い文書は今までどおり
        let err = render_markdown(HOST_DOC, Agent::Claude, None, None).unwrap_err();
        assert!(err.contains("ホストの値"), "{err}");
        assert!(render_markdown(SAMPLE_DOC, Agent::Claude, None, None).is_ok());
        // ,・タブで区切ってもよい (1 つだけ)
        assert_eq!(
            render_markdown(
                "<!-- @host:\t!onePassword, -->\nx\n<!-- @end -->\n",
                Agent::Codex,
                None,
                Some(off)
            )
            .unwrap(),
            "x\n"
        );
    }

    #[test]
    fn composes_instructions_for_host() {
        let common = "<!-- @host: onePassword -->\nA\n<!-- @else -->\nB\n<!-- @end -->\n";
        let on = compose_instructions(
            "# h\n",
            common,
            None,
            Agent::Claude,
            Host { one_password: true },
        )
        .unwrap();
        let off =
            compose_instructions("# h\n", common, None, Agent::Claude, Host::default()).unwrap();
        assert_eq!(on, "# h\n\nA\n");
        assert_eq!(off, "# h\n\nB\n");
    }

    #[test]
    fn parses_skill_targets() {
        assert_eq!(
            skill_targets("---\nname: pjp-a\ndescription: x\n---\nbody\n").unwrap(),
            vec![Agent::Claude, Agent::Agy, Agent::Codex]
        );
        assert_eq!(
            skill_targets(
                "---\nname: pjp-pack-hc\ndescription: x\nmetadata:\n  pjp-targets: claude\n---\n"
            )
            .unwrap(),
            vec![Agent::Claude]
        );
        assert_eq!(
            skill_targets(
                "---\nname: pjp-b\ndescription: x\nmetadata:\n  pjp-pack: lang\n  pjp-targets: \"claude agy\" # comment\n---\n"
            )
            .unwrap(),
            vec![Agent::Claude, Agent::Agy]
        );
        for bad in [
            "---\nname: x\nmetadata:\n  pjp-targets: \n---\n",
            "---\nname: x\nmetadata:\n  pjp-targets: foo\n---\n",
            "---\nname: x\nmetadata:\n  pjp-targets: claude claude\n---\n",
        ] {
            assert!(skill_targets(bad).is_err(), "エラーになるべき: {bad:?}");
        }
    }

    #[test]
    fn normalizes_skill_dir_paths() {
        assert_eq!(
            normalize_skill_dir(r"\\?\C:\Users\alice\skills\pjp-a\"),
            "C:/Users/alice/skills/pjp-a"
        );
        assert_eq!(
            normalize_skill_dir(r"\\?\UNC\server\share\skills\pjp-a\"),
            "//server/share/skills/pjp-a"
        );
        assert_eq!(
            normalize_skill_dir("/nix/store/abc-pjp-a///"),
            "/nix/store/abc-pjp-a"
        );
    }

    /// Linux の `nix/scripts/agent-render.sh` と全フィクスチャで出力バイト列・エラー判定が一致する。
    #[test]
    fn parity_with_linux_agent_render_sh() {
        if !crate::hooks::parity::available() {
            return;
        }
        let script = crate::hooks::parity::repo_file("nix/scripts/agent-render.sh");
        let t = crate::testutil::TempDir::new("agent-render-parity");

        // (文書, @SKILL_DIR@, ホストの値。None は --host を渡さない)
        let ok_cases: &[(&str, Option<&str>, Option<Host>)] = &[
            (SAMPLE_DOC, Some("/opt/skills/pjp-x/"), None),
            ("plain text\r\n\r\n\r\nline 2\r\n", None, None),
            (
                "<!-- normal comment -->\nhello\n",
                None,
                Some(Host { one_password: true }),
            ),
            (
                "<!-- @agent: claude -->\nonly claude\n<!-- @end -->\n",
                None,
                None,
            ),
            (
                "<!-- @agent: claude agy -->\nA\n<!-- @elif-agent: codex -->\nB\n<!-- @else -->\nC\n<!-- @end -->\n",
                None,
                Some(Host::default()),
            ),
            (
                "<!-- @agent: agy -->\n```sh\n<!-- @end -->\necho @SKILL_DIR@\n```\n<!-- @end -->\nkept\n",
                Some("/a/b"),
                None,
            ),
            (HOST_DOC, Some("/a/b"), Some(Host { one_password: true })),
            (
                HOST_DOC,
                None,
                Some(Host {
                    one_password: false,
                }),
            ),
            (
                "<!-- @host:\t!onePassword, -->\nx\n<!-- @else -->\ny\n<!-- @end -->\n",
                None,
                Some(Host {
                    one_password: false,
                }),
            ),
        ];

        for (i, (doc, skill_dir, host)) in ok_cases.iter().enumerate() {
            let f = t.write(&format!("ok_{i}.md"), doc);
            for agent in Agent::ALL {
                let want = render_markdown(doc, agent, *skill_dir, *host).unwrap();
                let mut cmd = std::process::Command::new("bash");
                cmd.arg(&script)
                    .arg("render")
                    .arg("--agent")
                    .arg(agent.as_str());
                if let Some(sd) = skill_dir {
                    cmd.arg("--skill-dir").arg(sd);
                }
                if let Some(h) = host {
                    cmd.arg("--host")
                        .arg(if h.one_password { "onePassword" } else { "" });
                }
                cmd.arg(&f);
                let out = cmd.output().unwrap();
                assert!(
                    out.status.success(),
                    "case {i} agent {agent}: stderr={}",
                    String::from_utf8_lossy(&out.stderr)
                );
                assert_eq!(
                    String::from_utf8(out.stdout).unwrap(),
                    want,
                    "case {i} agent {agent}"
                );
            }
        }

        let err_cases = [
            "<!-- @agent: unknown -->\nx\n<!-- @end -->\n",
            "<!-- @agent: claude -->\n<!-- @agent: agy -->\n<!-- @end -->\n<!-- @end -->\n",
            "<!-- @else -->\n",
            "<!-- @end -->\n",
            "<!-- @agent: claude -->\na\n<!-- @else -->\nb\n<!-- @elif-agent: agy -->\nc\n<!-- @end -->\n",
            "<!-- @agent: claude -->\nunclosed\n",
            "<!-- @host: foo -->\nx\n<!-- @end -->\n",
            "<!-- @host: onePassword onePassword -->\nx\n<!-- @end -->\n",
            "<!-- @host: onePassword -->\na\n<!-- @elif-agent: agy -->\nb\n<!-- @end -->\n",
            "<!-- @host: onePassword -->\n<!-- @agent: claude -->\n<!-- @end -->\n<!-- @end -->\n",
            "<!-- @agent: claude -->\n<!-- @host: onePassword -->\n<!-- @end -->\n<!-- @end -->\n",
            "<!-- @host: !onePassword -->\nunclosed\n",
        ];
        for (i, doc) in err_cases.iter().enumerate() {
            let f = t.write(&format!("err_{i}.md"), doc);
            assert!(render_markdown(doc, Agent::Claude, None, Some(Host::default())).is_err());
            let out = std::process::Command::new("bash")
                .arg(&script)
                .arg("render")
                .arg("--agent")
                .arg("claude")
                .arg("--host")
                .arg("")
                .arg(&f)
                .output()
                .unwrap();
            assert!(!out.status.success(), "err case {i} should fail");
        }

        // ホストの値を渡さずに @host があれば、どちらも落ちる
        let f = t.write("no_host.md", HOST_DOC);
        assert!(render_markdown(HOST_DOC, Agent::Claude, None, None).is_err());
        let out = std::process::Command::new("bash")
            .arg(&script)
            .arg("render")
            .arg("--agent")
            .arg("claude")
            .arg(&f)
            .output()
            .unwrap();
        assert!(!out.status.success(), "--host なしの @host は落ちる");

        let target_cases = [
            (
                "---\nname: pjp-a\n---\n",
                Ok(vec!["claude", "agy", "codex"]),
            ),
            (
                "---\nname: pjp-a\nmetadata:\n  pjp-targets: claude\n---\n",
                Ok(vec!["claude"]),
            ),
            (
                "---\nname: pjp-a\nmetadata:\n  pjp-targets: agy codex\n---\n",
                Ok(vec!["agy", "codex"]),
            ),
            (
                "---\nname: pjp-a\nmetadata:\n  pjp-targets: foo\n---\n",
                Err(()),
            ),
            (
                "---\nname: pjp-a\nmetadata:\n  pjp-targets: claude claude\n---\n",
                Err(()),
            ),
        ];
        for (i, (doc, expect)) in target_cases.iter().enumerate() {
            let f = t.write(&format!("tgt_{i}.md"), doc);
            let rust_res = skill_targets(doc);
            let out = std::process::Command::new("bash")
                .arg(&script)
                .arg("targets")
                .arg(&f)
                .output()
                .unwrap();
            match expect {
                Ok(want) => {
                    assert!(out.status.success(), "tgt {i}");
                    let sh_list: Vec<&str> = std::str::from_utf8(&out.stdout)
                        .unwrap()
                        .split_whitespace()
                        .collect();
                    let rs_list: Vec<&str> =
                        rust_res.unwrap().into_iter().map(Agent::as_str).collect();
                    assert_eq!(sh_list, *want, "tgt {i} sh");
                    assert_eq!(rs_list, *want, "tgt {i} rs");
                }
                Err(()) => {
                    assert!(rust_res.is_err(), "tgt {i} rs err");
                    assert!(!out.status.success(), "tgt {i} sh err");
                }
            }
        }
    }
}
