//! panel.json の図の参照: image の節の `src` と、markdown の節の `text`・Q&A の項目の `a`・メモの項目の `detail` の絵だけの行
//! (ミニ絵) `![<説明>](<パス>)` のパス。mod (`win/herdr-app/mods/pjp-hub-panel/main.js` の `markdownTexts`・`splitMinis` の `MINI_LINE`・
//! `FENCE`) が図を読む所を、同じ決まりで見る (cc-pages の `cc-pages panel` も同じ所の図を写す)。
//!
//! - 絵だけの行: 前と後ろは空白とタブだけ。説明に `]` を、パスに空白と括弧を含めない (説明もパスも空でよい)
//! - コードの囲み (前の空白が 3 つまでの ```` ``` ```` か `~~~`) の中の行は絵にしない。閉じるのは、同じ字で同じ長さ以上の囲み
//! - 問いの `body` と図の `caption` は見ない (mod はミニ絵にしない)

use serde_json::Value;

/// 絵だけの行の (説明, パス)。行の終わりの `\r` は呼ぶ側が外す。
pub fn mini_line(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_matches([' ', '\t']);
    let rest = t.strip_prefix("![")?;
    let (alt, rest) = rest.split_once(']')?;
    if alt.contains(['\r', '\n']) {
        return None;
    }
    let path = rest.strip_prefix('(')?.strip_suffix(')')?;
    let ok = !path.contains(|c: char| c.is_whitespace() || c == ')' || c == '(');
    ok.then_some((alt, path))
}

/// コードの囲みの行なら、その字と長さ (前の空白は 3 つまで。``` か ~~~ が 3 つ以上)。
pub fn fence_marker(line: &str) -> Option<(char, usize)> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let ch = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = rest.chars().take_while(|c| *c == ch).count();
    (n >= 3).then_some((ch, n))
}

/// 図の参照 (image の節の src と、ミニ絵の行のパス) を、出てきた順に重ねずに返す。
pub fn refs(panel: &Value) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut copy = panel.clone();
    rewrite(&mut copy, &mut |p| {
        if !found.iter().any(|f| f == p) {
            found.push(p.to_owned());
        }
        None
    });
    found
}

/// 図の参照を `f` で書き換える (`f` が None を返した参照は替えない)。ほかの字 (行の終わりの `\r`・空白・説明) は残す。
pub fn rewrite(panel: &mut Value, f: &mut dyn FnMut(&str) -> Option<String>) {
    let Some(sections) = panel.get_mut("sections").and_then(Value::as_array_mut) else {
        return;
    };
    for s in sections {
        let kind = s.get("type").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "image" => {
                if let Some(src) = s.get("src").and_then(Value::as_str)
                    && let Some(new) = f(src)
                {
                    s["src"] = Value::String(new);
                }
            }
            "markdown" => rewrite_field(s, "text", f),
            "qa" => {
                if let Some(items) = s.get_mut("items").and_then(Value::as_array_mut) {
                    for it in items {
                        rewrite_field(it, "a", f);
                    }
                }
            }
            "memo" => {
                if let Some(items) = s.get_mut("items").and_then(Value::as_array_mut) {
                    rewrite_memo_items(items, f);
                }
            }
            _ => {}
        }
    }
}

fn rewrite_memo_items(items: &mut [Value], f: &mut dyn FnMut(&str) -> Option<String>) {
    for it in items {
        rewrite_field(it, "detail", f);
        if let Some(children) = it
            .as_object_mut()
            .and_then(|o| o.get_mut("children"))
            .and_then(Value::as_array_mut)
        {
            rewrite_memo_items(children, f);
        }
    }
}

fn rewrite_field(v: &mut Value, key: &str, f: &mut dyn FnMut(&str) -> Option<String>) {
    let Some(text) = v.get(key).and_then(Value::as_str) else {
        return;
    };
    if let Some(new) = rewrite_text(text, f) {
        v[key] = Value::String(new);
    }
}

/// markdown の文の絵だけの行のパスを書き換える。何も替えなければ None。
fn rewrite_text(text: &str, f: &mut dyn FnMut(&str) -> Option<String>) -> Option<String> {
    if !text.contains("![") {
        return None;
    }
    let mut fence: Option<(char, usize)> = None;
    let mut changed = false;
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let (line, cr) = raw.strip_suffix('\r').map_or((raw, ""), |l| (l, "\r"));
        let mark = fence_marker(line);
        let mut next = None;
        if let Some((ch, len)) = fence {
            if mark.is_some_and(|(c, n)| c == ch && n >= len) {
                fence = None;
            }
        } else if mark.is_some() {
            fence = mark;
        } else if let Some((alt, path)) = mini_line(line)
            && let Some(new) = f(path)
            // 空白と括弧を含むパスは絵の行にならない (行を壊すので書き換えない)
            && !new.contains(|c: char| c.is_whitespace() || c == '(' || c == ')')
        {
            let lead = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
            let trail = &line[line.trim_end_matches([' ', '\t']).len()..];
            next = Some(format!("{lead}![{alt}]({new}){trail}"));
        }
        match next {
            Some(l) => {
                changed = true;
                out.push(format!("{l}{cr}"));
            }
            None => out.push(raw.to_owned()),
        }
    }
    changed.then(|| out.join("\n"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn mini_line_follows_the_mod() {
        assert_eq!(mini_line("  ![a b](x/y.svg)\t"), Some(("a b", "x/y.svg")));
        assert_eq!(mini_line("![](p.svg)"), Some(("", "p.svg")));
        assert_eq!(mini_line("![]()"), Some(("", "")));
        assert_eq!(mini_line("- ![a](x.svg)"), None, "前に字がある");
        assert_eq!(mini_line("![a](x y.svg)"), None, "パスに空白");
        assert_eq!(mini_line("![a](x(1).svg)"), None, "パスに括弧");
        assert_eq!(mini_line("![a](x.svg) 後ろ"), None, "後ろに字");
    }

    #[test]
    fn fences_need_three_and_at_most_three_spaces() {
        assert_eq!(fence_marker("```rust"), Some(('`', 3)));
        assert_eq!(fence_marker("   ~~~~"), Some(('~', 4)));
        assert_eq!(fence_marker("    ```"), None);
        assert_eq!(fence_marker("``"), None);
    }

    fn panel() -> Value {
        json!({
            "questions": [{"id": "q", "body": "![q](q.svg)", "options": []}],
            "sections": [
                {"type": "image", "id": "i", "src": "fig/a.svg", "caption": "![c](c.svg)"},
                {"type": "markdown", "id": "now", "text": "- x\r\n  ![m](fig/m.svg)\r\n```\n![code](no.svg)\n```\n![a again](fig/a.svg)"},
                {"type": "qa", "id": "qa", "items": [{"id": "1", "q": "?", "a": "![qa](fig/q.svg)"}, "odd"]},
                {"type": "memo", "id": "memo", "items": [
                    {
                        "id": "m",
                        "label": "l",
                        "detail": "  ![d](/abs/d.svg)  ",
                        "children": [
                            {"id": "m-c", "label": "child", "detail": "![nested](fig/nested.svg)"}
                        ]
                    }
                ]},
                {"type": "work", "id": "work", "rows": [{"title": "![w](w.svg)"}]}
            ]
        })
    }

    #[test]
    fn refs_lists_the_places_the_mod_draws() {
        assert_eq!(
            refs(&panel()),
            [
                "fig/a.svg",
                "fig/m.svg",
                "fig/q.svg",
                "/abs/d.svg",
                "fig/nested.svg"
            ]
        );
    }

    #[test]
    fn rewrite_changes_only_the_paths() {
        let mut p = panel();
        rewrite(&mut p, &mut |r| {
            r.strip_prefix("fig/").map(|n| format!("push/k/{n}"))
        });
        assert_eq!(p["sections"][0]["src"], "push/k/a.svg");
        assert_eq!(p["sections"][0]["caption"], "![c](c.svg)");
        assert_eq!(
            p["sections"][1]["text"],
            "- x\r\n  ![m](push/k/m.svg)\r\n```\n![code](no.svg)\n```\n![a again](push/k/a.svg)"
        );
        assert_eq!(p["sections"][2]["items"][0]["a"], "![qa](push/k/q.svg)");
        assert_eq!(p["sections"][2]["items"][1], "odd");
        // 替えなかった行は元のまま (前後の空白も)
        assert_eq!(
            p["sections"][3]["items"][0]["detail"],
            "  ![d](/abs/d.svg)  "
        );
        assert_eq!(
            p["sections"][3]["items"][0]["children"][0]["detail"],
            "![nested](push/k/nested.svg)"
        );
        assert_eq!(p["questions"][0]["body"], "![q](q.svg)");
        let mut q = panel();
        rewrite(&mut q, &mut |r| {
            (r == "/abs/d.svg").then(|| "D.svg".to_owned())
        });
        assert_eq!(q["sections"][3]["items"][0]["detail"], "  ![d](D.svg)  ");
        // 絵の行に書けないパス (空白・括弧) には替えない。image の src は替える
        let mut w = panel();
        rewrite(&mut w, &mut |_| Some(r"C:\Users\A B\x.svg".to_owned()));
        assert_eq!(w["sections"][0]["src"], r"C:\Users\A B\x.svg");
        assert_eq!(w["sections"][2]["items"][0]["a"], "![qa](fig/q.svg)");
    }
}
