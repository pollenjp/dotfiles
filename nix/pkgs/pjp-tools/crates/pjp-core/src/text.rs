//! 文字のファイルの書き方 (spec §6.6 の「文字コード」と §8.5 の書き方)。改行は LF、一時ファイルに書いて置き換える。

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::{Error, Result};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// `text` の改行を LF にそろえ、`path` と同じディレクトリの一時ファイルに書いてから置き換える (途中で止まっても、
/// 読み手は前の中身か新しい中身のどちらかを読む)。親のディレクトリが無ければ作る。
pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)
        .map_err(|e| Error::io(format!("{} を作れません", dir.display()), &e))?;
    let name = path.file_name().ok_or_else(|| {
        Error::failure(format!(
            "{} はファイルの名前で終わっていません",
            path.display()
        ))
    })?;
    let tmp = dir.join(format!(
        ".{}.{}-{}.tmp",
        name.to_string_lossy(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let body = text.replace("\r\n", "\n");
    let written = std::fs::write(&tmp, body).and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::io(format!("{} を書けません", path.display()), &e));
    }
    Ok(())
}

/// 外から受けたバイト (stdin・ファイル) を文字にする。UTF-8 の BOM と UTF-16 の BOM (LE・BE) を見て、BOM が無ければ UTF-8
/// として読む (壊れたバイトは置き換える)。Windows の shell (PowerShell 5 の Out-File など) が UTF-16 で渡しても読める。
pub fn decode_text(bytes: &[u8]) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&utf16_units(false, rest)),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&utf16_units(true, rest)),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// [`decode_text`] と同じ見分けで読み、壊れたバイトが 1 つでもあれば None。読んだ中身を元のファイルへ書き戻す所で使う (化けた字を
/// 書き戻すと、元の字に戻せない)。
pub fn decode_text_exact(bytes: &[u8]) -> Option<String> {
    let utf16 = |be: bool, rest: &[u8]| {
        String::from_utf16(&utf16_units(be, rest))
            .ok()
            .filter(|_| rest.len().is_multiple_of(2))
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => std::str::from_utf8(rest).ok().map(str::to_owned),
        [0xFF, 0xFE, rest @ ..] => utf16(false, rest),
        [0xFE, 0xFF, rest @ ..] => utf16(true, rest),
        _ => std::str::from_utf8(bytes).ok().map(str::to_owned),
    }
}

/// UTF-16 のバイトを 16 ビットの組にする (`be` は big endian。余った 1 バイトは捨てる)。
fn utf16_units(be: bool, bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| {
            if be {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            }
        })
        .collect()
}

/// base64 (RFC 4648 の標準の字。`=` の埋めは有っても無くてもよい) を読む。読めなければ None。hc の ExecResult の stdout・stderr
/// (`hc exec --json` と API の `machine.exec` の返り。hc 0.1.21 の schema: "What it wrote, base64") を読むのに使う。
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let body = text.trim_end_matches('=').as_bytes();
    if text.len() - body.len() > 2 || body.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    for chunk in body.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= value(c)? << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Some(out)
}

/// JSON の文 (serde_json の `to_string` の出力など) の ASCII でない文字を、4 桁の `\u` (BMP の外はサロゲートの組) に逃がす。
/// JSON の文字列の外に ASCII でない文字は出ないので、全体を逃がしても同じ値の JSON になる。Claude Code の hook の stdout に使う
/// (shell や code page が間に入っても化けない)。
pub fn json_ascii(json: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                let _ = write!(out, "\\u{u:04x}");
            }
        }
    }
    out
}

/// SHA-256 (FIPS 180-4) の 64 桁小文字 hex を返す (外部 crate に依存しない純 Rust 実装)。
pub fn sha256_hex(input: &[u8]) -> String {
    use std::fmt::Write as _;

    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((input.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        let _ = write!(hex, "{word:08x}");
    }
    hex
}

/// HTML コメント (`<!-- ... -->`) を除いた文字列を返す。閉じていない `<!--` は末尾までをコメントとみなす。
pub fn strip_html_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        match after.find("-->") {
            Some(end) => rest = &after[end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// HTML コメントと前後空白を除いた内容が非空か (`child-rules.md` に有効な本文があるかの判定)。
pub fn has_effective_markdown(text: &str) -> bool {
    !strip_html_comments(text).trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn exact_decoding_refuses_broken_bytes() {
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(decode_text_exact("いま\n".as_bytes()), some("いま\n"));
        assert_eq!(decode_text_exact(b"\xEF\xBB\xBFa"), some("a"));
        // UTF-16 の BOM (LE・BE)
        assert_eq!(decode_text_exact(b"\xFF\xFE\x44\x30"), some("い"));
        assert_eq!(decode_text_exact(b"\xFE\xFF\x30\x44"), some("い"));
        for broken in [
            &b"\x82\xA2"[..],            // CP932 の「い」
            b"a\xFF",                    // UTF-8 に無いバイト
            b"\xEF\xBB\xBF\x82\xA2",     // BOM の後ろが UTF-8 でない
            b"\xFF\xFE\x44\x30\x00",     // UTF-16 の端数
            b"\xFF\xFE\x00\xD8\x44\x30", // 組にならないサロゲート
        ] {
            assert_eq!(decode_text_exact(broken), None, "{broken:?}");
            // 置き換えて読む方は落ちない
            assert!(!decode_text(broken).is_empty(), "{broken:?}");
        }
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn html_comments_and_effective_markdown() {
        assert!(!has_effective_markdown(""));
        assert!(!has_effective_markdown("   \n\t\n"));
        assert!(!has_effective_markdown("<!-- comment -->"));
        assert!(!has_effective_markdown(
            "<!--\nmulti-line\ncomment\n-->\n  <!-- second -->\n"
        ));
        assert!(!has_effective_markdown("<!-- unclosed comment"));
        assert!(has_effective_markdown("<!-- head -->\n- rule 1\n"));
        assert_eq!(strip_html_comments("a<!-- x -->b<!-- y -->c"), "abc");
    }

    #[test]
    fn json_ascii_escapes_non_ascii() {
        // BMP の字は 4 桁の \u、BMP の外 (U+1F5D1) はサロゲートの組。ASCII はそのまま
        assert_eq!(
            json_ascii("{\"a\":\"ハ\u{1F5D1} b\"}"),
            "{\"a\":\"\\u30cf\\ud83d\\uddd1 b\"}"
        );
        assert_eq!(json_ascii("{\"a\":[1,\"x\"]}"), "{\"a\":[1,\"x\"]}");
    }

    #[test]
    fn base64_decode_reads_the_standard_alphabet() {
        assert_eq!(
            base64_decode("aG9tZT0vdG1wL2NsYXVkZS0xMDAwL3cyMmhjL2hvbWUKc2Vjb25kCg==").unwrap(),
            b"home=/tmp/claude-1000/w22hc/home\nsecond\n"
        );
        // 埋めの = は有っても無くてもよい
        assert_eq!(base64_decode("QzpcVXNlcnM=").unwrap(), b"C:\\Users");
        assert_eq!(base64_decode("QzpcVXNlcnM").unwrap(), b"C:\\Users");
        assert_eq!(base64_decode("").unwrap(), b"");
        assert_eq!(base64_decode("a"), None);
        assert_eq!(base64_decode("ab$d"), None);
        assert_eq!(base64_decode("a==="), None);
    }

    #[test]
    fn decode_text_handles_boms() {
        assert_eq!(decode_text(b"{\"a\":1}"), "{\"a\":1}");
        assert_eq!(decode_text("\u{feff}ハブ".as_bytes()), "ハブ");
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("ハブ".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode_text(&le), "ハブ");
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain("x".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        assert_eq!(decode_text(&be), "x");
        assert_eq!(decode_text(b"a\xffb"), "a\u{fffd}b");
        assert_eq!(decode_text(b""), "");
    }

    #[test]
    fn write_atomic_normalizes_newlines_and_replaces() {
        let t = TempDir::new("write-atomic");
        let path = t.path().join("pjp").join("inbox.json");
        write_atomic(&path, "{\r\n  \"a\": 1\r\n}\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"{\n  \"a\": 1\n}\n");
        write_atomic(&path, "x").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
        // 一時ファイルは残さない
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("inbox.json")]);
    }
}
