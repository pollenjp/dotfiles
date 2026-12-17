//! frontmatter が YAML として読めるかの検査 (`check` が render した後の文書に当てる)。
//!
//! skill・rule の frontmatter に使う形 (一番上が block の map。値は素の値・引用符の値・block scalar (`|`・`>`)・flow (`[…]`・`{…}`)・
//! 字下げした map と列) を字下げで読み、YAML の読み手が誤りにする形を見つける: 閉じの `---` が無い・字下げにタブ・字下げが
//! 合わない・一番上が map でない・素の値の中の「: 」・素の値の頭の予約の字 (`@`・`` ` ``・`%` など)・閉じていない引用符と括弧・
//! 引用符の後ろの余分な字・知らない escape・block scalar の見出しと字下げ。誤りにする形は yq (mikefarah/yq) に合わせてある。
//! ただし同じ段の key の重複は、yq は後ろの値で読むが、Claude Code の YAML の読み手と `nix/scripts/check-claude-frontmatter.sh` が
//! 誤りにするので、ここでも誤りにする。
//! YAML の全部は読まない (anchor・tag は字を読み飛ばすだけ)。値の型 (description が文字列かなど) は見ない (check-claude-frontmatter.sh が
//! yq で見る)。

use crate::frontmatter;

/// `text` の 1 行目が `---` なら、frontmatter が YAML の map として読めるかを確かめる。frontmatter が無ければ何もしない。
pub fn check_frontmatter(text: &str) -> Result<(), String> {
    let normalized = text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    if lines.first().map(|l| l.trim_end_matches([' ', '\t'])) != Some("---") {
        return Ok(());
    }
    let Some((start, end)) = frontmatter::block(&lines) else {
        return Err("frontmatter が --- の行で閉じられていません".to_string());
    };
    let body: Vec<(usize, &str)> = (start..end).map(|i| (i + 1, lines[i])).collect();
    let mut p = Parser { lines: &body, i: 0 };
    p.document()
}

struct Parser<'a> {
    /// (行の番号, 行)
    lines: &'a [(usize, &'a str)],
    /// 次に読む行の index
    i: usize,
}

fn is_blank(line: &str) -> bool {
    line.trim_matches([' ', '\t']).is_empty()
}

fn is_comment(line: &str) -> bool {
    line.trim_start_matches([' ', '\t']).starts_with('#')
}

fn is_seq_item(content: &str) -> bool {
    content == "-" || content.starts_with("- ") || content.starts_with("-\t")
}

/// 素の値の中のコメント (` #`・タブ `#` から先) を除く。
fn strip_comment(s: &str) -> &str {
    if s.starts_with('#') {
        return "";
    }
    let cut = s.find(" #").into_iter().chain(s.find("\t#")).min();
    match cut {
        Some(pos) => &s[..pos],
        None => s,
    }
}

/// 字下げ (頭の空白の数)。字下げにタブがあれば誤り。
fn indent(no: usize, line: &str) -> Result<usize, String> {
    let n = line.bytes().take_while(|&b| b == b' ').count();
    if line[n..].starts_with('\t') {
        return Err(format!(
            "{no} 行目: 字下げにタブがあります (空白で字下げします)"
        ));
    }
    Ok(n)
}

/// 引用符の値の後ろ (空白とコメントだけ)。
fn check_after(no: usize, after: &str) -> Result<(), String> {
    if after.is_empty() {
        return Ok(());
    }
    // 引用符・括弧の直後の # もコメントと読む (yq と同じ)
    let trimmed = after.trim_start_matches([' ', '\t']);
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(());
    }
    Err(format!(
        "{no} 行目: 引用符・括弧の後ろに余分な字があります ({})",
        after.trim()
    ))
}

/// 素の値の 1 行 (コメントを除いた字) に、map の値の印「: 」が無いか。
fn check_plain(no: usize, s: &str) -> Result<(), String> {
    let s = s.trim_end_matches([' ', '\t']);
    if s.contains(": ") || s.contains(":\t") || s.ends_with(':') {
        return Err(format!(
            "{no} 行目: 素の値の中に「: 」があります (YAML の map と読まれます。値を引用符で囲みます)"
        ));
    }
    Ok(())
}

/// `content` を `key: <残り>` に分ける。
fn split_key(no: usize, content: &str) -> Result<(String, &str), String> {
    let first = content.chars().next().unwrap_or(' ');
    if first == '"' || first == '\'' {
        let close = find_quote_end(content, first)
            .ok_or_else(|| format!("{no} 行目: key の引用符が閉じていません"))?;
        let key = content[1..close].to_string();
        let after = content[close + 1..].trim_start_matches([' ', '\t']);
        let Some(rest) = after.strip_prefix(':') else {
            return Err(format!("{no} 行目: key: value の形でない行です"));
        };
        if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
            return Err(format!("{no} 行目: key: value の形でない行です"));
        }
        return Ok((key, rest));
    }
    if matches!(
        first,
        '?' | '[' | '{' | '&' | '*' | '!' | '|' | '>' | '%' | '@' | '`' | ',' | ']' | '}' | '#'
    ) {
        return Err(format!(
            "{no} 行目: key として読めない字 ('{first}') で始まります"
        ));
    }
    let bytes = content.as_bytes();
    for (pos, &b) in bytes.iter().enumerate() {
        if b == b':' && matches!(bytes.get(pos + 1), None | Some(b' ' | b'\t')) {
            let key = content[..pos].trim_end_matches([' ', '\t']);
            if key.contains(" #") || key.contains("\t#") {
                break;
            }
            return Ok((key.to_string(), &content[pos + 1..]));
        }
    }
    Err(format!("{no} 行目: key: value の形でない行です"))
}

/// `s` の頭の引用符 (`q`) を閉じる位置 (1 行の中)。
fn find_quote_end(s: &str, q: char) -> Option<usize> {
    let mut chars = s.char_indices().skip(1).peekable();
    while let Some((pos, c)) = chars.next() {
        if q == '"' && c == '\\' {
            chars.next();
            continue;
        }
        if c == q {
            if q == '\'' && chars.peek().is_some_and(|&(_, n)| n == '\'') {
                chars.next();
                continue;
            }
            return Some(pos);
        }
    }
    None
}

/// key として読める行か (`key: …`)。
fn looks_like_key(no: usize, content: &str) -> bool {
    let first = content.chars().next().unwrap_or(' ');
    if first == '"' || first == '\'' {
        return split_key(no, content).is_ok();
    }
    !matches!(first, '[' | '{') && split_key(no, content).is_ok()
}

impl Parser<'_> {
    /// `self.i` から、空行とコメントの行を飛ばした次の行の index。
    fn next_significant(&self) -> Option<usize> {
        (self.i..self.lines.len()).find(|&j| {
            let l = self.lines[j].1;
            !is_blank(l) && !is_comment(l)
        })
    }

    fn document(&mut self) -> Result<(), String> {
        let Some(j) = self.next_significant() else {
            return Ok(());
        };
        let (no, line) = self.lines[j];
        if indent(no, line)? != 0 {
            return Err(format!("{no} 行目: 一番上の key が字下げされています"));
        }
        if is_seq_item(line) {
            return Err(format!(
                "{no} 行目: frontmatter は key: value の map にします (列になっています)"
            ));
        }
        self.mapping(0, Vec::new())?;
        if let Some(j) = self.next_significant() {
            let (no, _) = self.lines[j];
            return Err(format!("{no} 行目: 字下げが合いません"));
        }
        Ok(())
    }

    /// 字下げ `ind` の map を読む (`keys` は同じ map で先に読んだ key)。
    fn mapping(&mut self, ind: usize, mut keys: Vec<String>) -> Result<(), String> {
        loop {
            let Some(j) = self.next_significant() else {
                return Ok(());
            };
            let (no, line) = self.lines[j];
            let li = indent(no, line)?;
            if li < ind {
                return Ok(());
            }
            if li > ind {
                return Err(format!("{no} 行目: 字下げが合いません"));
            }
            let content = &line[ind..];
            if is_seq_item(content) {
                return Err(format!("{no} 行目: map の中に列の項目 (- ) があります"));
            }
            self.i = j + 1;
            // `? <key>` と次の `: <値>` の行 (複雑な key)。key の字は確かめず、値だけを読む
            if content == "?" || content.starts_with("? ") || content.starts_with("?\t") {
                let key = content[1..].trim_matches([' ', '\t']).to_string();
                if keys.contains(&key) {
                    return Err(format!("{no} 行目: key '{key}' が 2 度あります"));
                }
                keys.push(key);
                self.value(&content[1..], ind, no)?;
                if let Some(k) = self.next_significant() {
                    let (no2, l2) = self.lines[k];
                    if indent(no2, l2)? == ind {
                        let c2 = &l2[ind..];
                        if c2 == ":" || c2.starts_with(": ") || c2.starts_with(":\t") {
                            self.i = k + 1;
                            self.value(&c2[1..], ind, no2)?;
                        }
                    }
                }
                continue;
            }
            let (key, rest) = split_key(no, content)?;
            if keys.contains(&key) {
                return Err(format!("{no} 行目: key '{key}' が 2 度あります"));
            }
            keys.push(key);
            self.value(rest, ind, no)?;
        }
    }

    /// 字下げ `ind` の列を読む。
    fn sequence(&mut self, ind: usize) -> Result<(), String> {
        loop {
            let Some(j) = self.next_significant() else {
                return Ok(());
            };
            let (no, line) = self.lines[j];
            let li = indent(no, line)?;
            if li < ind {
                return Ok(());
            }
            if li > ind {
                return Err(format!("{no} 行目: 字下げが合いません"));
            }
            let content = &line[ind..];
            if !is_seq_item(content) {
                return Ok(());
            }
            self.i = j + 1;
            self.seq_entry(&content[1..], ind, no)?;
        }
    }

    /// 列の項目の `-` の後ろ (`item`)。`ind` は `-` の字下げ。`- - a` の入れ子の列・`- key: v` の map も読む。
    fn seq_entry(&mut self, item: &str, ind: usize, no: usize) -> Result<(), String> {
        let item_rest = item.trim_start_matches([' ', '\t']);
        let item_ind = ind + 1 + (item.len() - item_rest.len());
        if item_rest.is_empty() || item_rest.starts_with('#') {
            self.value("", ind, no)
        } else if is_seq_item(item_rest) {
            self.seq_entry(&item_rest[1..], item_ind, no)?;
            self.sequence(item_ind)
        } else if looks_like_key(no, item_rest) {
            let (key, rest) = split_key(no, item_rest)?;
            self.value(rest, item_ind, no)?;
            self.mapping(item_ind, vec![key])
        } else {
            self.value(item_rest, ind, no)
        }
    }

    /// key の後ろ (か列の項目) の値。`rest` は同じ行の残り、`parent` は親の字下げ。
    fn value(&mut self, rest: &str, parent: usize, no: usize) -> Result<(), String> {
        let rest = rest.trim_start_matches([' ', '\t']);
        if rest.is_empty() || rest.starts_with('#') {
            let Some(j) = self.next_significant() else {
                return Ok(());
            };
            let (no2, l2) = self.lines[j];
            let li = indent(no2, l2)?;
            let c2 = &l2[li..];
            if li > parent {
                if is_seq_item(c2) {
                    return self.sequence(li);
                }
                if looks_like_key(no2, c2) {
                    return self.mapping(li, Vec::new());
                }
                self.i = j + 1;
                return self.value(c2, parent, no2);
            }
            if li == parent && is_seq_item(c2) {
                return self.sequence(li);
            }
            return Ok(());
        }
        let first = rest.chars().next().unwrap_or(' ');
        match first {
            '|' | '>' => self.block_scalar(rest, parent, no),
            '"' | '\'' => self.quoted(rest, first, no),
            '[' | '{' => self.flow(rest, no),
            '&' | '!' => {
                let end = rest.find([' ', '\t']).unwrap_or(rest.len());
                self.value(&rest[end..], parent, no)
            }
            '*' => {
                let end = rest.find([' ', '\t']).unwrap_or(rest.len());
                check_after(no, &rest[end..])
            }
            '@' | '`' | '%' | ',' | ']' | '}' => Err(format!(
                "{no} 行目: 素の値は '{first}' で始められません (値を引用符で囲みます)"
            )),
            '-' | '?' | ':' if rest.len() == 1 || rest[1..].starts_with([' ', '\t']) => Err(
                format!("{no} 行目: 値の頭に '{first} ' は書けません (値を引用符で囲みます)"),
            ),
            _ => self.plain(rest, parent, no),
        }
    }

    /// 素の値 (続きの行は親より深く字下げした行)。
    fn plain(&mut self, rest: &str, parent: usize, no: usize) -> Result<(), String> {
        check_plain(no, strip_comment(rest))?;
        if rest.contains(" #") || rest.contains("\t#") {
            return Ok(());
        }
        while self.i < self.lines.len() {
            let (n, line) = self.lines[self.i];
            if is_blank(line) {
                self.i += 1;
                continue;
            }
            let li = indent(n, line)?;
            if li <= parent || is_comment(line) {
                break;
            }
            let content = &line[li..];
            check_plain(n, strip_comment(content))?;
            self.i += 1;
            if content.contains(" #") || content.contains("\t#") || content.starts_with('#') {
                break;
            }
        }
        Ok(())
    }

    /// 引用符の値 (閉じるまで次の行へ続けてよい)。
    fn quoted(&mut self, rest: &str, q: char, no: usize) -> Result<(), String> {
        let mut text = rest.to_string();
        let mut line_no = no;
        // 頭の引用符の次から探す
        let mut start = 1;
        loop {
            if let Some(end) = scan_quote(&text, start, q, line_no)? {
                return check_after(line_no, &text[end + q.len_utf8()..]);
            }
            // 閉じるまで次の行へ続ける (続きの行の字下げは見ない。yq は浅い字下げも読む)
            let Some(&(n, line)) = self.lines.get(self.i) else {
                return Err(format!("{no} 行目: 引用符 ({q}) が閉じていません"));
            };
            self.i += 1;
            line_no = n;
            text = line.to_string();
            start = 0;
        }
    }

    /// flow の値 (`[…]`・`{…}`。閉じるまで次の行へ続けてよい)。
    fn flow(&mut self, rest: &str, no: usize) -> Result<(), String> {
        let mut stack: Vec<char> = Vec::new();
        let mut text = rest.to_string();
        let mut line_no = no;
        let mut quote: Option<char> = None;
        loop {
            let mut chars = text.char_indices().peekable();
            while let Some((pos, c)) = chars.next() {
                if let Some(q) = quote {
                    if q == '"' && c == '\\' {
                        chars.next();
                    } else if c == q {
                        if q == '\'' && chars.peek().is_some_and(|&(_, n)| n == '\'') {
                            chars.next();
                        } else {
                            quote = None;
                        }
                    }
                    continue;
                }
                match c {
                    '"' | '\'' => quote = Some(c),
                    '[' | '{' => stack.push(c),
                    ']' | '}' => {
                        let want = if c == ']' { '[' } else { '{' };
                        if stack.pop() != Some(want) {
                            return Err(format!("{line_no} 行目: 括弧 ({c}) の対が合いません"));
                        }
                        if stack.is_empty() {
                            return check_after(line_no, &text[pos + 1..]);
                        }
                    }
                    '#' if pos > 0 && text[..pos].ends_with([' ', '\t']) => {
                        // コメントから行の終わりまでは読まない
                        break;
                    }
                    _ => {}
                }
            }
            // 閉じるまで次の行へ続ける (続きの行の字下げは見ない)
            let Some(&(n, line)) = self.lines.get(self.i) else {
                return Err(format!("{no} 行目: 括弧が閉じていません"));
            };
            self.i += 1;
            line_no = n;
            text = line.to_string();
        }
    }

    /// block scalar (`|`・`>`)。見出しを確かめ、親より深く字下げした行を中身として読み飛ばす。
    fn block_scalar(&mut self, rest: &str, parent: usize, no: usize) -> Result<(), String> {
        let head = strip_comment(rest).trim_end_matches([' ', '\t']);
        let ind_chars = &head[1..];
        let mut explicit: Option<usize> = None;
        let mut chomp = 0;
        for c in ind_chars.chars() {
            match c {
                '+' | '-' if chomp == 0 => chomp += 1,
                '1'..='9' if explicit.is_none() => explicit = Some(c as usize - '0' as usize),
                _ => {
                    return Err(format!(
                        "{no} 行目: block scalar の見出し ({head}) が読めません"
                    ));
                }
            }
        }
        let mut content_ind = explicit.map(|e| parent + e);
        while self.i < self.lines.len() {
            let (n, line) = self.lines[self.i];
            if is_blank(line) {
                self.i += 1;
                continue;
            }
            let li = line.bytes().take_while(|&b| b == b' ').count();
            if li <= parent {
                break;
            }
            let want = *content_ind.get_or_insert(li);
            if li < want {
                return Err(format!("{n} 行目: block scalar の中の字下げが合いません"));
            }
            self.i += 1;
        }
        Ok(())
    }
}

/// `s` の `start` から引用符 `q` の閉じを探す (escape を確かめる)。閉じが無ければ None。
fn scan_quote(s: &str, start: usize, q: char, no: usize) -> Result<Option<usize>, String> {
    let mut chars = s.char_indices().skip(start).peekable();
    while let Some((pos, c)) = chars.next() {
        if q == '"' && c == '\\' {
            match chars.next() {
                None => return Ok(None),
                Some((_, e)) => {
                    if !"0abt\tnvfre \"/\\N_LPxuU".contains(e) {
                        return Err(format!(
                            "{no} 行目: 二重引用符の中の escape (\\{e}) が読めません"
                        ));
                    }
                }
            }
            continue;
        }
        if c == q {
            if q == '\'' && chars.peek().is_some_and(|&(_, n)| n == '\'') {
                chars.next();
                continue;
            }
            return Ok(Some(pos));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - skill と rule の frontmatter の形 (素の値・引用符・block scalar・字下げした map・列・flow・コメント・複数行の値) を通す
    //! - 閉じの無い frontmatter・タブの字下げ・字下げの誤り・一番上の列・key の重複・素の値の「: 」と予約の字・閉じない引用符と
    //!   括弧・余分な字・知らない escape・block scalar の見出しと字下げの誤りを、行の番号つきで誤りにする
    //! - frontmatter の無い文書は見ない

    use super::*;

    #[test]
    fn accepts_skill_frontmatter_shapes() {
        for ok in [
            "no frontmatter\nkey: : value\n",
            "---\n---\nbody\n",
            "---\nname: pjp-x\ndescription: Use when the user asks. Do it now\n---\n",
            "---\nname: pjp-x\ndescription: >-\n  folded text: with colon\n\n  second paragraph # not a comment\nmetadata:\n  pjp-pack: lang\n  pjp-targets: \"claude agy\" # c\n---\n",
            "---\ndescription: |\n    keep\n      deeper\n    back\nname: x\n---\n",
            "---\ndescription: \"quoted: with \\\"escape\\\" and \\u3042\"\nname: 'single '' quote'\n---\n",
            "---\ndescription: \"multi\n  line quoted\"\nname: x\n---\n",
            "---\ndescription:\n  plain on the next line\n  and more\nname: x # comment\n---\n",
            "---\n# comment\npaths:\n  - \"**/*.rs\"\n  - '**/Cargo.toml'\n---\n",
            "---\npaths:\n- a\n- b\nname: x\n---\n",
            "---\npaths: [\"*.sh\", 'b, c', {k: v}]\nargs: {a: 1, b: [2, 3]}\n---\n",
            "---\nallowed-tools:\n  - name: Bash\n    note: x\n  - Read\n---\n",
            "---\nurl: https://example.com/a#b\nratio: 1:2\nempty:\n---\n",
            "---\nanchor: &a value\nalias: *a\ntagged: !!str 1\n---\n",
            "---\nmeta:\n  d: \"a\n  b\"\n  e: [1,\n  2]\n---\n",
            "---\npaths:\n  - - a\n    - b\n  - c\n---\n",
            "---\ndescription: \"a\"#c\n---\n",
            "---\n? complex\n: v\n? only\nname: x\n---\n",
            "---\r\nname: x\r\n---\r\n",
        ] {
            assert!(
                check_frontmatter(ok).is_ok(),
                "通るべき: {ok:?} → {:?}",
                check_frontmatter(ok)
            );
        }
    }

    #[test]
    fn rejects_invalid_frontmatter() {
        for (bad, want) in [
            ("---\nname: x\n", "閉じられていません"),
            ("---\nname: x\n\tdescription: y\n---\n", "タブ"),
            ("---\nname: x\n  description: y\n---\n", "「: 」"),
            ("---\nmeta:\n    a: 1\n  b: 2\n---\n", "字下げ"),
            ("---\n  name: x\n---\n", "字下げ"),
            ("---\n- a\n---\n", "列"),
            ("---\nname: x\nname: y\n---\n", "2 度"),
            ("---\ndescription: Use when: x\n---\n", "「: 」"),
            ("---\ndescription: ok\n  continued: bad\n---\n", "「: 」"),
            ("---\ndescription: @foo\n---\n", "'@'"),
            ("---\ndescription: `x`\n---\n", "'`'"),
            ("---\ndescription: - x\n---\n", "'- '"),
            ("---\ndescription: \"open\nname: x\n---\n", "閉じていません"),
            ("---\ndescription: 'open\n---\n", "閉じていません"),
            ("---\ndescription: \"a\" b\n---\n", "余分な字"),
            ("---\ndescription: \"bad \\q\"\n---\n", "escape"),
            ("---\npaths: [a, b\n---\n", "括弧"),
            ("---\npaths: [a}\n---\n", "対が合いません"),
            ("---\ndescription: |x\n  y\n---\n", "見出し"),
            ("---\ndescription: |\n    a\n  b\n---\n", "block scalar"),
            ("---\njust text\n---\n", "key: value"),
            ("---\nmetadata:\n  a: 1\n  a: 2\n---\n", "2 度"),
            ("---\npaths:\n  - a\n  b: c\n---\n", "字下げ"),
        ] {
            match check_frontmatter(bad) {
                Ok(()) => panic!("誤りになるべき: {bad:?}"),
                Err(e) => assert!(e.contains(want), "{bad:?}: {e} に {want} が無い"),
            }
        }
        let e = check_frontmatter("---\nname: x\ndescription: a: b\n---\n").unwrap_err();
        assert!(e.starts_with("3 行目: "), "{e}");
    }
}
