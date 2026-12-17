//! fenced code block (```` ``` ```` と `~~~`) の開き・閉じ。中の行はディレクティブとして読まず、字のまま通す。

/// 開いた fence (字と長さ)。
pub(crate) type Fence = (char, usize);

/// 行が fenced code block の開きなら、その字と長さ。頭の空白は 3 つまで。`` ` `` の fence の info string に `` ` `` があれば開きでない。
pub(crate) fn open(line: &str) -> Option<Fence> {
    let rest = strip_indent(line);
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

/// 行が `fence` を閉じるか (同じ字が開きの長さ以上並び、後ろが空白だけ)。
pub(crate) fn closes(line: &str, fence: Fence) -> bool {
    let (ch, len) = fence;
    let rest = strip_indent(line);
    let count = rest.chars().take_while(|&c| c == ch).count();
    if count < len {
        return false;
    }
    rest[count * ch.len_utf8()..]
        .chars()
        .all(|c| c == ' ' || c == '\t')
}

fn strip_indent(line: &str) -> &str {
    let n = line.bytes().take(3).take_while(|&b| b == b' ').count();
    &line[n..]
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - ```` ``` ```` と `~~~` (3 字以上・頭の空白 3 つまで) を開きと読み、info string に `` ` `` のある `` ` `` は開きでない
    //! - 閉じは開きと同じ字が開きの長さ以上並び、後ろが空白だけの行

    use super::*;

    #[test]
    fn opens_and_closes_fences() {
        assert_eq!(open("```md"), Some(('`', 3)));
        assert_eq!(open("   ~~~~text"), Some(('~', 4)));
        assert_eq!(open("    ```"), None);
        assert_eq!(open("``"), None);
        assert_eq!(open("```a`b"), None);
        assert!(closes("```", ('`', 3)));
        assert!(closes("````  ", ('`', 3)));
        assert!(!closes("``", ('`', 3)));
        assert!(!closes("``` x", ('`', 3)));
        assert!(!closes("~~~", ('`', 3)));
        assert!(closes("  ~~~~", ('~', 4)));
    }
}
