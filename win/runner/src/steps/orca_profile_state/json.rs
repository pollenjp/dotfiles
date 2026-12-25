//! Orca の settings の文書 (`JSON.stringify` の 1 行) の、最上位の key の値だけを差し替える・末尾に足す。ほかのバイトは変えない
//! (書き直した文書を Orca が読むと、差し替えた key の外は同じ字のまま。数の字・文字の escape・key の順を読み直して書き直さない)。

use std::ops::Range;

/// 最上位の object の 1 つの member。`key` は escape を解いた字、`value` は値の字のバイトの範囲
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: String,
    pub value: Range<usize>,
}

/// 最上位の object の member を、書いてある順に読む (値の中は読み飛ばす)。JSON として読めない・最上位が object でなければ Err
pub fn top_members(text: &str) -> Result<Vec<Member>, String> {
    Ok(scan(text)?.0)
}

/// 最上位の `key` の値の字を `value` (JSON の字) にした文書を返す。`key` が無ければ、最後の member の値の後ろに `,"key":value` を足す
/// (Orca の画面で選んだときと同じく末尾。member が無ければ `{` の後ろ)。`key` が 2 つ以上あれば Err
pub fn set_top_level(text: &str, key: &str, value: &str) -> Result<String, String> {
    let (members, open) = scan(text)?;
    let hits: Vec<&Member> = members.iter().filter(|m| m.key == key).collect();
    let (at, insert) = match hits.as_slice() {
        [m] => {
            let mut out = String::with_capacity(text.len());
            out.push_str(&text[..m.value.start]);
            out.push_str(value);
            out.push_str(&text[m.value.end..]);
            return Ok(out);
        }
        [] => {
            let field = format!(
                "{}:{value}",
                serde_json::to_string(key).expect("str は JSON にいつも書ける")
            );
            match members.last() {
                Some(last) => (last.value.end, format!(",{field}")),
                None => (open + 1, field),
            }
        }
        _ => return Err(format!("最上位に {key} が {} つある", hits.len())),
    };
    let mut out = String::with_capacity(text.len() + insert.len());
    out.push_str(&text[..at]);
    out.push_str(&insert);
    out.push_str(&text[at..]);
    Ok(out)
}

/// 最上位の member と、最上位の `{` の位置を読む。文法は先に serde_json で確かめ、ここでは値の端を探すだけにする
fn scan(text: &str) -> Result<(Vec<Member>, usize), String> {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(_)) => {}
        Ok(_) => return Err("最上位が object ({…}) でない".to_string()),
        Err(e) => return Err(format!("JSON として読めない ({e})")),
    }
    let b = text.as_bytes();
    let mut i = skip_ws(b, 0);
    let open = i;
    // serde_json が object と読んだので、ここは `{`
    i = skip_ws(b, i + 1);
    let mut members = Vec::new();
    if b.get(i) == Some(&b'}') {
        return Ok((members, open));
    }
    loop {
        let key_start = i;
        let key_end = skip_string(b, i)?;
        let key: String = serde_json::from_str(&text[key_start..key_end])
            .map_err(|e| format!("key を読めない ({e})"))?;
        i = skip_ws(b, key_end);
        if b.get(i) != Some(&b':') {
            return Err(format!("{key} の後ろに : が無い"));
        }
        i = skip_ws(b, i + 1);
        let value_start = i;
        let value_end = skip_value(b, i)?;
        members.push(Member {
            key,
            value: value_start..value_end,
        });
        i = skip_ws(b, value_end);
        match b.get(i) {
            Some(b',') => i = skip_ws(b, i + 1),
            Some(b'}') => return Ok((members, open)),
            _ => return Err("member の後ろが , でも } でもない".to_string()),
        }
    }
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        i += 1;
    }
    i
}

/// `"` で始まる文字の、閉じる `"` の次の位置
fn skip_string(b: &[u8], start: usize) -> Result<usize, String> {
    if b.get(start) != Some(&b'"') {
        return Err("key が文字 (\"…\") でない".to_string());
    }
    let mut i = start + 1;
    while let Some(&c) = b.get(i) {
        match c {
            b'\\' => i += 2,
            b'"' => return Ok(i + 1),
            _ => i += 1,
        }
    }
    Err("文字が閉じていない".to_string())
}

/// 値の次の位置 (文字・object・配列は閉じるまで、ほかは区切りの前まで)
fn skip_value(b: &[u8], start: usize) -> Result<usize, String> {
    match b.get(start) {
        Some(b'"') => skip_string(b, start),
        Some(b'{' | b'[') => {
            let mut depth = 0usize;
            let mut i = start;
            while let Some(&c) = b.get(i) {
                match c {
                    b'"' => {
                        i = skip_string(b, i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            Err("object か配列が閉じていない".to_string())
        }
        Some(_) => {
            let mut i = start;
            while let Some(&c) = b.get(i) {
                if matches!(c, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r') {
                    break;
                }
                i += 1;
            }
            Ok(i)
        }
        None => Err("値が無い".to_string()),
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 最上位の key の値だけを差し替え、入れ子の同じ名前の key・文字の中の `{`・`}`・`"`・escape・数の字・日本語には触らない
    //! - 無ければ最後の member の後ろに足す (空の object は `{` の後ろ)
    //! - key の escape (`D`) を解いて比べる
    //! - 同じ key が 2 つ・object でない・JSON として読めない・後ろに余りがあれば誤り

    use super::*;

    const KEY: &str = "updateDelayDays";

    fn set(text: &str) -> Result<String, String> {
        set_top_level(text, KEY, "7")
    }

    #[test]
    fn replaces_only_the_top_level_value() {
        assert_eq!(
            set(r#"{"a":1,"updateDelayDays":3,"b":{"updateDelayDays":9}}"#).unwrap(),
            r#"{"a":1,"updateDelayDays":7,"b":{"updateDelayDays":9}}"#
        );
        // 文字の中の括弧・引用符・escape と、ほかの型の値は読み飛ばす
        assert_eq!(
            set(r#"{"s":"a}\"{,[","t":true,"f":false,"n":null,"x":-1.5e+3,"arr":[{"updateDelayDays":1},"]"],"updateDelayDays":0}"#)
                .unwrap(),
            r#"{"s":"a}\"{,[","t":true,"f":false,"n":null,"x":-1.5e+3,"arr":[{"updateDelayDays":1},"]"],"updateDelayDays":7}"#
        );
        // 日本語の値の後ろ (バイトの位置で数える)
        assert_eq!(
            set(r#"{"name":"一覧","updateDelayDays":14,"tail":"末尾"}"#).unwrap(),
            r#"{"name":"一覧","updateDelayDays":7,"tail":"末尾"}"#
        );
        // key を escape で書いてあっても同じ key
        assert_eq!(
            set(r#"{"updateDelayDays":3}"#).unwrap(),
            r#"{"updateDelayDays":7}"#
        );
        // 字下げした JSON も、値の字だけを替える
        assert_eq!(
            set("{\n  \"a\": 1,\n  \"updateDelayDays\" : 3.5\n}").unwrap(),
            "{\n  \"a\": 1,\n  \"updateDelayDays\" : 7\n}"
        );
    }

    #[test]
    fn appends_after_the_last_member_when_absent() {
        assert_eq!(
            set(r#"{"a":1,"b":[1,2]}"#).unwrap(),
            r#"{"a":1,"b":[1,2],"updateDelayDays":7}"#
        );
        // 入れ子の同じ名前は数えない
        assert_eq!(
            set(r#"{"b":{"updateDelayDays":9}}"#).unwrap(),
            r#"{"b":{"updateDelayDays":9},"updateDelayDays":7}"#
        );
        assert_eq!(
            set("{\n  \"a\": \"}\"\n}").unwrap(),
            "{\n  \"a\": \"}\",\"updateDelayDays\":7\n}"
        );
        assert_eq!(set("{}").unwrap(), r#"{"updateDelayDays":7}"#);
        assert_eq!(set(" { } ").unwrap(), r#" {"updateDelayDays":7 } "#);
    }

    #[test]
    fn rejects_duplicates_and_non_objects() {
        for text in [
            r#"{"updateDelayDays":1,"updateDelayDays":2}"#,
            r#"{"updateDelayDays":1,"updateDelayDays":2}"#,
            "[1]",
            r#""x""#,
            "7",
            r#"{"a":}"#,
            r#"{"a":1,}"#,
            r#"{"a":1}x"#,
            r#"{"a":1"#,
            "",
        ] {
            assert!(set(text).is_err(), "{text}");
        }
    }

    #[test]
    fn lists_members_in_written_order() {
        let text = r#"{"a":1,"b":{"c":"}"},"d":[1,"]"]}"#;
        let m = top_members(text).unwrap();
        let shown: Vec<(&str, &str)> = m
            .iter()
            .map(|m| (m.key.as_str(), &text[m.value.clone()]))
            .collect();
        assert_eq!(
            shown,
            vec![("a", "1"), ("b", r#"{"c":"}"}"#), ("d", r#"[1,"]"]"#)]
        );
        assert!(top_members("{}").unwrap().is_empty());
    }
}
