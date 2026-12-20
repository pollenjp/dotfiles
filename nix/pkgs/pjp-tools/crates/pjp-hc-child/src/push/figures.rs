//! 正本の図 (image の節の src とミニ絵の行のパス。[`pjp_panel_schema::figures`]) を読み、出し先ごとに参照を直す。
//!
//! - 正本の形: 正本のフォルダからの相対パス (`fig/x.svg`) か絶対パス。herdr-app の写しでは、herdr-app の home の
//!   `pjp-hub-panel-media/push/<正本の鍵>/<中身の指紋>-<名前>.<拡張子>` へ写して参照を `push/<鍵>/…` にする (mod の `image()` は home の外を
//!   読めない。名前を中身から作るので、同じ名前で描き直した図も別の名前になり、パスで図を覚える herdr-app でも描き直る)。cc-pages には
//!   そのまま渡す (`--base-dir` に正本のフォルダを渡し、cc-pages が写す)
//! - 前の形: herdr-app の home の `pjp-hub-panel-media/` からの相対パス (正本のフォルダに無く、図のフォルダにあるもの) と `mods/…` (home
//!   から)。herdr-app の写しでは書き換えず (mod がそのまま読む)、cc-pages には home の中の絶対パスにして渡す
//! - URL・`data:`・空の参照は触らない。写せない図 (無い・図の拡張子でない・大きすぎる・読めない) は参照を残し、わけを返す

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use pjp_core::herdr::{PANEL_MEDIA, PANEL_MEDIA_PUSH};
use pjp_core::paths;
use pjp_core::text::write_atomic;
use pjp_core::{Error, Result};
use pjp_panel_schema::figures;
use serde_json::Value;

/// 写してよい図の拡張子 (cc-pages の panel-media と同じ)。
const EXTS: [&str; 6] = ["svg", "png", "jpg", "jpeg", "gif", "webp"];
/// 図 1 つの大きさの上限 (cc-pages と同じ 16 MiB)。
const MAX_BYTES: u64 = 16 << 20;
/// 写した名前の、元の名前の部分の長さの上限。
const NAME_MAX: usize = 40;

/// FNV-1a 64 bit (図の名前と正本の鍵に使う指紋。暗号には使わない)。
pub fn fnv64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// 16 桁の 16 進。
pub fn hex(v: u64) -> String {
    format!("{v:016x}")
}

/// 正本の鍵 (正本の絶対パスを比べる形 (`\` を `/` に、Windows は小文字) にした字の指紋)。図の写しのフォルダと、正本ごとの控えの名前。
pub fn source_key(source: &Path, windows: bool) -> String {
    let norm = paths::normalize_for_compare(&source.to_string_lossy(), windows);
    hex(fnv64(norm.as_bytes()))
}

/// 参照の見つかった所。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// 正本の形 (正本のフォルダからの相対パスか絶対パス)。
    Local(PathBuf),
    /// 前の形 (herdr-app の home の図のフォルダ)。
    Media(PathBuf),
    /// `mods/…` (herdr-app の home から)。
    Home(PathBuf),
    /// どこにも無い。
    Missing,
    /// 触らない参照 (URL・`data:`・空)。
    Skip,
}

/// 図 1 つ。
#[derive(Debug, Clone)]
pub struct Figure {
    pub reference: String,
    pub found: Found,
    /// 正本の形の図の中身 (写せるときだけ)。
    pub bytes: Option<Vec<u8>>,
    /// 写せないわけ (`図:` の行に出す)。
    pub problem: Option<String>,
}

impl Figure {
    /// 写した名前 (`<中身の指紋>-<名前>.<拡張子>`)。写せない図は None。
    pub fn copy_name(&self) -> Option<String> {
        let (Found::Local(p), Some(bytes)) = (&self.found, &self.bytes) else {
            return None;
        };
        let ext = ext_of(p)?;
        let stem = p
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        Some(format!("{}-{}.{ext}", hex(fnv64(bytes)), safe_name(&stem)))
    }
}

fn ext_of(p: &Path) -> Option<String> {
    let e = p.extension()?.to_string_lossy().to_ascii_lowercase();
    EXTS.contains(&e.as_str()).then_some(e)
}

/// 名前を、URL とファイルの名前にそのまま使える字 (`[A-Za-z0-9_-]`。ほかは `_`) にする (40 字まで。空なら `img`)。
fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(NAME_MAX)
        .collect();
    if t.is_empty() { "img".to_owned() } else { t }
}

/// 参照を `/`・`\` で切った部分 (空の部分を除く)。
fn parts(reference: &str) -> Vec<&str> {
    reference
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect()
}

fn is_absolute(reference: &str) -> bool {
    Path::new(reference).is_absolute()
        || reference.starts_with(['/', '\\'])
        || reference.as_bytes().get(1) == Some(&b':')
}

/// 参照を探す: 正本の形 (正本のフォルダ・絶対パス) → `mods/` (home から) → 前の形 (home の図のフォルダ)。
pub fn resolve(reference: &str, dir: &Path, home: Option<&Path>) -> Found {
    let r = reference.trim();
    if r.is_empty() || r.contains("://") || r.starts_with("data:") {
        return Found::Skip;
    }
    if is_absolute(r) {
        let p = PathBuf::from(r);
        return if p.is_file() {
            Found::Local(p)
        } else {
            Found::Missing
        };
    }
    let ps = parts(r);
    let local = ps.iter().fold(dir.to_path_buf(), |p, c| p.join(c));
    if local.is_file() {
        return Found::Local(local);
    }
    if let Some(home) = home {
        if r.starts_with("mods/") {
            let p = ps.iter().fold(home.to_path_buf(), |p, c| p.join(c));
            if p.is_file() {
                return Found::Home(p);
            }
        }
        let p = ps.iter().fold(home.join(PANEL_MEDIA), |p, c| p.join(c));
        if p.is_file() {
            return Found::Media(p);
        }
    }
    Found::Missing
}

/// 正本の図を全部読む (参照の出てきた順。重ねない)。
pub fn load(panel: &Value, dir: &Path, home: Option<&Path>) -> Vec<Figure> {
    figures::refs(panel)
        .into_iter()
        .map(|reference| {
            let found = resolve(&reference, dir, home);
            let (bytes, problem) = match &found {
                Found::Local(p) => read_local(p),
                Found::Missing => (
                    None,
                    Some(format!(
                        "{reference} が無い (正本のフォルダにも herdr-app の home の図のフォルダにも無い)"
                    )),
                ),
                _ => (None, None),
            };
            Figure {
                reference,
                found,
                bytes,
                problem,
            }
        })
        .collect()
}

fn read_local(p: &Path) -> (Option<Vec<u8>>, Option<String>) {
    if ext_of(p).is_none() {
        return (
            None,
            Some(format!(
                "{} は図の拡張子でない ({} のどれか)",
                p.display(),
                EXTS.join("・")
            )),
        );
    }
    match std::fs::metadata(p) {
        Ok(m) if m.len() > MAX_BYTES => {
            return (
                None,
                Some(format!("{} が大きすぎる (16 MiB まで)", p.display())),
            );
        }
        Ok(_) => {}
        Err(e) => return (None, Some(format!("{} を読めない ({e})", p.display()))),
    }
    match std::fs::read(p) {
        Ok(b) => (Some(b), None),
        Err(e) => (None, Some(format!("{} を読めない ({e})", p.display()))),
    }
}

/// 図の指紋の並び (出し直すかを決める指紋に混ぜる。正本の形の図は中身、前の形は見つかった所)。
pub fn digest(figs: &[Figure]) -> String {
    figs.iter()
        .map(|f| {
            let what = match (&f.found, &f.bytes) {
                (Found::Local(_), Some(b)) => hex(fnv64(b)),
                (Found::Media(p) | Found::Home(p), _) => {
                    let mtime = std::fs::metadata(p)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs());
                    format!("{}@{mtime}", p.display())
                }
                _ => "-".to_owned(),
            };
            format!("{}={what}", f.reference)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 参照から図への引き。
fn by_ref<'a>(figs: &'a [Figure], reference: &str) -> Option<&'a Figure> {
    figs.iter().find(|f| f.reference == reference)
}

/// herdr-app の写しの中身: 正本の形の図を `<media>/push/<key>/` に書き (同じ名前があれば書かない)、参照を `push/<key>/<名前>` に
/// 書き換えた panel と、写しが指す名前を返す。`media` は herdr-app の home の図のフォルダ。
pub fn to_app(
    panel: &Value,
    figs: &[Figure],
    media: &Path,
    key: &str,
) -> Result<(Value, BTreeSet<String>)> {
    let dir = folder(media, key);
    let mut names = BTreeSet::new();
    for f in figs {
        // 正本が写しの形の参照 (`push/<鍵>/<名前>`) を書いた図は、写しも同じ図を指すので消さない
        if let Found::Media(p) = &f.found
            && p.parent().is_some_and(|d| d == dir)
            && let Some(n) = p.file_name()
        {
            names.insert(n.to_string_lossy().into_owned());
            continue;
        }
        let (Some(name), Some(bytes)) = (f.copy_name(), &f.bytes) else {
            continue;
        };
        if names.insert(name.clone()) {
            let p = dir.join(&name);
            if !p.is_file() {
                std::fs::create_dir_all(&dir)
                    .map_err(|e| Error::io(format!("{} を作れません", dir.display()), &e))?;
                write_bytes_atomic(&p, bytes)?;
            }
        }
    }
    let mut out = panel.clone();
    figures::rewrite(&mut out, &mut |r| {
        by_ref(figs, r)
            .and_then(Figure::copy_name)
            .map(|n| format!("{PANEL_MEDIA_PUSH}/{key}/{n}"))
    });
    Ok((out, names))
}

/// 正本ごとの図の写しのフォルダ (`<media>/push/<key>`)。
pub fn folder(media: &Path, key: &str) -> PathBuf {
    media.join(PANEL_MEDIA_PUSH).join(key)
}

/// 図を書く (一時ファイルに書いて置き換える)。
fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension()
            .map_or_else(String::new, |e| e.to_string_lossy().into_owned())
    ));
    std::fs::write(&tmp, bytes)
        .map_err(|e| Error::io(format!("{} に書けません", tmp.display()), &e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(format!("{} に置けません", path.display()), &e)
    })
}

/// 正本ごとの図の写しのフォルダのうち、`keep` に無いファイルを消す (消せなければ黙って残す。herdr-app が開いている図など)。
pub fn prune(dir: &Path, keep: &BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if keep.contains(&name) || e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let _ = std::fs::remove_file(e.path());
    }
}

/// cc-pages に渡す中身: 前の形の図と `mods/…` を、herdr-app の home の中の絶対パスにする (正本の形は `--base-dir` から cc-pages が読む)。
pub fn to_cc(panel: &Value, figs: &[Figure]) -> Value {
    let mut out = panel.clone();
    figures::rewrite(&mut out, &mut |r| match by_ref(figs, r).map(|f| &f.found) {
        Some(Found::Media(p) | Found::Home(p)) => Some(p.to_string_lossy().into_owned()),
        _ => None,
    });
    out
}

/// 写しを書く (中身が同じなら書かない。mod は写しのフォルダを見張るので、同じ中身で読み直させない)。書いたら true。
pub fn write_if_changed(path: &Path, text: &str) -> Result<bool> {
    if std::fs::read(path).is_ok_and(|b| b == text.as_bytes()) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::io(format!("{} を作れません", dir.display()), &e))?;
    }
    write_atomic(path, text)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_is_stable() {
        assert_eq!(fnv64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hex(fnv64(b"a")), "af63dc4c8601ec8c");
    }

    #[test]
    fn source_key_ignores_slashes_and_case_on_windows() {
        let a = source_key(Path::new(r"C:\Users\u\s\hub-panel\panel.json"), true);
        let b = source_key(Path::new("c:/users/u/s/hub-panel/panel.json"), true);
        assert_eq!(a, b);
        assert_eq!(a.len(), 16);
        assert_ne!(
            source_key(Path::new("/s/A/panel.json"), false),
            source_key(Path::new("/s/a/panel.json"), false)
        );
    }

    #[test]
    fn names_are_safe() {
        assert_eq!(safe_name("図 1.x"), "__1_x");
        assert_eq!(safe_name(""), "img");
        assert_eq!(safe_name(&"a".repeat(50)).len(), 40);
    }
}
