//! 小さな JSON の読み書き (外の crate を使わないため)。読むのは home-manager が書く `group.json` (`tools` の真偽値) だけ、書くのは
//! 文字列の値だけ (agy の rule の frontmatter の `description:`・`globs:`)。

/// JSON の値。数は字のまま持つ (使わない)。object はキーの並びのまま持つ。
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// object の `key` の値 (同じキーが 2 つあれば後ろのもの。JSON の読み手の多くと同じ)。
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

/// JSON の文字列の字 (二重引用符で囲む)。`"`・`\`・制御文字だけを escape する (serde_json の `to_string` と同じ字)。
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// JSON の文書を読む。
pub fn parse(text: &str) -> Result<Value, String> {
    let mut p = Parser {
        s: text.as_bytes(),
        i: 0,
        depth: 0,
    };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i != p.s.len() {
        return Err(format!(
            "JSON の {} バイト目の後ろに余分な字があります",
            p.i
        ));
    }
    Ok(v)
}

/// 入れ子の深さの上限 (壊れたファイルで stack を使い切らない)。
const MAX_DEPTH: usize = 128;

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn err(&self, what: &str) -> String {
        format!("JSON の {} バイト目: {what}", self.i)
    }

    fn value(&mut self) -> Result<Value, String> {
        match self.s.get(self.i) {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Value::String),
            Some(b't') => self.word("true", Value::Bool(true)),
            Some(b'f') => self.word("false", Value::Bool(false)),
            Some(b'n') => self.word("null", Value::Null),
            Some(c) if *c == b'-' || c.is_ascii_digit() => self.number(),
            Some(_) => Err(self.err("値でない字があります")),
            None => Err(self.err("値がありません")),
        }
    }

    fn word(&mut self, w: &str, v: Value) -> Result<Value, String> {
        if self.s[self.i..].starts_with(w.as_bytes()) {
            self.i += w.len();
            Ok(v)
        } else {
            Err(self.err("値でない字があります"))
        }
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        while self.i < self.s.len()
            && matches!(
                self.s[self.i],
                b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
            )
        {
            self.i += 1;
        }
        let t =
            std::str::from_utf8(&self.s[start..self.i]).map_err(|_| self.err("数が読めません"))?;
        if t.parse::<f64>().is_err() {
            return Err(self.err("数が読めません"));
        }
        Ok(Value::Number(t.to_string()))
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err("入れ子が深すぎます"));
        }
        Ok(())
    }

    fn object(&mut self) -> Result<Value, String> {
        self.enter()?;
        self.i += 1;
        let mut entries = Vec::new();
        self.ws();
        if self.s.get(self.i) == Some(&b'}') {
            self.i += 1;
            self.depth -= 1;
            return Ok(Value::Object(entries));
        }
        loop {
            self.ws();
            if self.s.get(self.i) != Some(&b'"') {
                return Err(self.err("object のキーは文字列で書きます"));
            }
            let k = self.string()?;
            self.ws();
            if self.s.get(self.i) != Some(&b':') {
                return Err(self.err("object のキーの後ろに : がありません"));
            }
            self.i += 1;
            self.ws();
            let v = self.value()?;
            entries.push((k, v));
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    self.depth -= 1;
                    return Ok(Value::Object(entries));
                }
                _ => return Err(self.err("object が閉じていません")),
            }
        }
    }

    fn array(&mut self) -> Result<Value, String> {
        self.enter()?;
        self.i += 1;
        let mut items = Vec::new();
        self.ws();
        if self.s.get(self.i) == Some(&b']') {
            self.i += 1;
            self.depth -= 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.ws();
            items.push(self.value()?);
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    self.depth -= 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(self.err("配列が閉じていません")),
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let Some(&c) = self.s.get(self.i) else {
                return Err(self.err("文字列が閉じていません"));
            };
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let Some(&e) = self.s.get(self.i) else {
                        return Err(self.err("文字列が閉じていません"));
                    };
                    self.i += 1;
                    match e {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let ch = self.unicode_escape()?;
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return Err(self.err("知らない escape があります")),
                    }
                }
                c if c < 0x20 => return Err(self.err("文字列に制御文字があります")),
                c => out.push(c),
            }
        }
        String::from_utf8(out).map_err(|_| self.err("文字列が UTF-8 でありません"))
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let Some(h) = self.s.get(self.i..self.i + 4) else {
            return Err(self.err("\\u の後ろに 16 進の 4 字がありません"));
        };
        let t = std::str::from_utf8(h).map_err(|_| self.err("\\u の字が読めません"))?;
        let v = u32::from_str_radix(t, 16).map_err(|_| self.err("\\u の字が読めません"))?;
        self.i += 4;
        Ok(v)
    }

    fn unicode_escape(&mut self) -> Result<char, String> {
        let hi = self.hex4()?;
        if (0xd800..0xdc00).contains(&hi) {
            if self.s.get(self.i..self.i + 2) != Some(b"\\u") {
                return Err(self.err("サロゲートの片方だけがあります"));
            }
            self.i += 2;
            let lo = self.hex4()?;
            if !(0xdc00..0xe000).contains(&lo) {
                return Err(self.err("サロゲートの組が合いません"));
            }
            let code = 0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00);
            return char::from_u32(code).ok_or_else(|| self.err("\\u の字が読めません"));
        }
        char::from_u32(hi).ok_or_else(|| self.err("\\u の字が読めません"))
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 文字列の字は `"`・`\`・制御文字だけを escape し、日本語や `/` はそのまま (serde_json の `to_string` と同じ字)
    //! - `group.json` の形 (空白の無い 1 行・字下げした複数行) を読み、`tools` の真偽値を引ける。escape・サロゲートの組も読む
    //! - 閉じていない・余分な字がある・キーが文字列でない文書は誤りになる

    use super::*;

    #[test]
    fn quotes_like_serde_json() {
        assert_eq!(quote("Rust の作業"), "\"Rust の作業\"");
        assert_eq!(quote("a\"b\\c/d"), "\"a\\\"b\\\\c/d\"");
        assert_eq!(quote("x\ny\tz\u{1}"), "\"x\\ny\\tz\\u0001\"");
        assert_eq!(
            quote("**/*.rs, **/Cargo.toml"),
            "\"**/*.rs, **/Cargo.toml\""
        );
    }

    #[test]
    fn reads_group_json() {
        let compact = r#"{"group":"all","tools":{"claude":true,"onePassword":false,"privateSkills":true},"version":2}"#;
        let v = parse(compact).unwrap();
        let tools = v.get("tools").unwrap();
        assert_eq!(
            tools.get("onePassword").and_then(Value::as_bool),
            Some(false)
        );
        assert_eq!(
            tools.get("privateSkills").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(tools.get("devTracker"), None);

        let pretty = "{\n  \"tools\": {\n    \"onePassword\": true\n  },\n  \"n\": [1, 2.5e3, -0.5, null],\n  \"s\": \"\\u3042\\ud83d\\ude00\\n\"\n}\n";
        let v = parse(pretty).unwrap();
        assert_eq!(
            v.get("tools")
                .and_then(|t| t.get("onePassword"))
                .and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(v.get("s"), Some(&Value::String("あ😀\n".to_string())));
    }

    #[test]
    fn rejects_broken_documents() {
        for bad in [
            "",
            "{",
            "{\"a\":}",
            "{\"a\":1,}",
            "{a:1}",
            "[1,2",
            "\"open",
            "{} x",
            "tru",
            "{\"a\":\"\\x\"}",
        ] {
            assert!(parse(bad).is_err(), "誤りになるべき: {bad:?}");
        }
    }
}
