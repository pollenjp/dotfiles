//! Windows 側の固定版・SHA-256 の正本 (`win/pins.json`) を読む補助。
//!
//! 契約:
//! - ルートは `schema_version` (現在は `1`) と `tools` (ツール名 → オブジェクト) を持つ JSON object。
//! - 先頭に UTF-8 BOM があっても取り除いてパースする。
//! - `is_sha256` は 64 字の小文字 16 進、`is_winget_id` は `^[A-Za-z0-9][A-Za-z0-9.-]*$` を判定する。

use serde_json::{Map, Value};
use std::path::Path;

/// repo の root からの相対パス
pub const PINS_REL: &str = "win/pins.json";
/// 対応するスキーマ版
pub const SCHEMA_VERSION: u64 = 1;

/// `pins.json` を読んで JSON object として返す (先頭に UTF-8 BOM があっても除く)
pub fn load_root(path: &Path) -> Result<Map<String, Value>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("読めない ({e})"))?;
    parse_root(&raw)
}

/// JSON 文字列を `pins.json` のトップレベル object として読む
pub fn parse_root(text: &str) -> Result<Map<String, Value>, String> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let v: Value = serde_json::from_str(body).map_err(|e| format!("JSON として読めない ({e})"))?;
    match v {
        Value::Object(m) => Ok(m),
        _ => Err("object ({…}) でない".to_string()),
    }
}

/// `tools.<name>` の object を返す
pub fn tool_entry<'a>(root: &'a Map<String, Value>, name: &str) -> Option<&'a Map<String, Value>> {
    root.get("tools")?.as_object()?.get(name)?.as_object()
}

/// 64 字の小文字の 16 進か (SHA-256)
pub fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// winget のパッケージ ID の形か (`^[A-Za-z0-9][A-Za-z0-9.-]*$`)
pub fn is_winget_id(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 本物の `win/pins.json` が `schema_version == 1` の有効な JSON で、全ツールの `kind`・`package_id`・`version`・`releases` の SHA-256 が整合する
    //! - OpenTofu `modules/base`・Phase 3c 対象を含む全 27 ツールが `win/pins.json` に載っている

    use super::*;

    #[test]
    fn real_repo_pins_json_is_valid_and_complete() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let root = load_root(&repo.join(PINS_REL)).unwrap();
        assert_eq!(
            root.get("schema_version").and_then(Value::as_u64),
            Some(SCHEMA_VERSION)
        );
        let tools = root.get("tools").and_then(Value::as_object).unwrap();

        let expected = [
            "agy",
            "ask-reason",
            "aws-cli",
            "cc-pages",
            "claude-desktop",
            "cua-driver",
            "fzf",
            "gcloud",
            "ghq",
            "glab",
            "google-japanese-input",
            "link-picker",
            "mise",
            "mupdf",
            "nerd-font",
            "ntn",
            "op-reason",
            "openssh",
            "opentofu",
            "orca",
            "pjpd",
            "starship",
            "t3-code",
            "tailscale",
            "thorium",
            "type-clipboard",
            "winget",
        ];
        for name in expected {
            assert!(tools.contains_key(name), "win/pins.json に {name} が無い");
        }
        assert_eq!(tools.len(), expected.len());

        for (name, val) in tools {
            let obj = val
                .as_object()
                .unwrap_or_else(|| panic!("{name}: object でない"));
            let kind = obj
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("{name}: kind が無い"));
            match kind {
                "winget" => {
                    let id = obj
                        .get("package_id")
                        .and_then(Value::as_str)
                        .unwrap_or_else(|| panic!("{name}: package_id が無い"));
                    assert!(is_winget_id(id), "{name}: package_id={id}");
                    let ver = obj
                        .get("version")
                        .and_then(Value::as_str)
                        .unwrap_or_else(|| panic!("{name}: version が無い"));
                    assert!(!ver.is_empty(), "{name}: version が空");
                }
                "release" => {
                    let releases = obj
                        .get("releases")
                        .and_then(Value::as_object)
                        .unwrap_or_else(|| panic!("{name}: releases が無い"));
                    if let Some(ver) = obj.get("version").and_then(Value::as_str) {
                        assert!(
                            releases.contains_key(ver),
                            "{name}: releases に固定した版 {ver} が無い"
                        );
                    }
                    for (rver, rval) in releases {
                        let robj = rval
                            .as_object()
                            .unwrap_or_else(|| panic!("{name} {rver}: object でない"));
                        for (k, fv) in robj {
                            match (k.as_str(), fv) {
                                ("product_code", Value::String(s)) => {
                                    assert!(
                                        s.starts_with('{') && s.ends_with('}'),
                                        "{name} {rver}: product_code={s}"
                                    );
                                }
                                ("fonts", Value::Array(arr)) => {
                                    assert!(!arr.is_empty(), "{name} {rver}: fonts が空");
                                    for f in arr {
                                        let fo = f.as_object().unwrap();
                                        assert!(!fo["file"].as_str().unwrap().is_empty());
                                        assert!(!fo["name"].as_str().unwrap().is_empty());
                                        assert!(
                                            is_sha256(fo["sha256"].as_str().unwrap()),
                                            "{name} {rver}: font sha256 不正"
                                        );
                                    }
                                }
                                (_, Value::Null) => {}
                                (_, Value::String(s)) => {
                                    assert!(is_sha256(s), "{name} {rver} {k}: SHA-256 でない: {s}");
                                }
                                _ => panic!("{name} {rver} {k}: 想定外の値: {fv}"),
                            }
                        }
                    }
                }
                other => panic!("{name}: 知らない kind: {other}"),
            }
        }
    }
}
