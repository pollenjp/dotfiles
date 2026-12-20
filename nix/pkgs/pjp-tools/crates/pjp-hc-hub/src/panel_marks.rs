//! `pjp hub panel marks --scratchpad DIR`: mod のペインが書いた印 (消す印 `panel.dismiss.json`・段を押した印 `panel.steps.json`) を読み、
//! 1 行の JSON で出す。ハブの会話は、写しのパス (印は写しの隣にできる) を知らなくても印を読める。
//!
//! 出す形: `{"files": ["<読んだ印のファイル>", …], "dismissed": [<dismissed の要素のまま>], "pressed": [<pressed の要素のまま>]}`。
//! 読む先は、控え (`hub-panel-panes.json`) の `file` (ペインが読むファイル) の隣。控えが無い・`file` が無ければ、写しの隣と正本の隣 (前の形の
//! ペイン) の両方を読み、同じ印は 1 つにする。印のファイルが無ければ空の配列。読むだけ (印のファイルは mod だけが書く)。

use std::io::Write;
use std::path::{Path, PathBuf};

use pjp_core::text::decode_text;
use pjp_core::{Result, exit};
use serde_json::{Value, json};

use crate::git::Git;
use crate::panel::{Files, check_scratchpad};

/// `pjp hub panel marks` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarksOptions {
    pub scratchpad: PathBuf,
}

/// panel.json の隣の印のファイル (名前の `.json` を `.<kind>.json` に替えたもの。mod の決まり)。
pub fn mark_file(panel: &Path, kind: &str) -> PathBuf {
    let name = panel
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = name.strip_suffix(".json").unwrap_or(&name);
    panel.with_file_name(format!("{stem}.{kind}.json"))
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_str(&decode_text(&bytes)).ok()
}

/// 印を読む。
pub fn read(files: &Files) -> Value {
    let recorded = read_json(&files.panes).and_then(|v| {
        v["file"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    });
    let panels: Vec<PathBuf> = match recorded {
        Some(f) => vec![f],
        None => vec![files.app.clone(), files.panel.clone()],
    };
    let mut read_files: Vec<String> = Vec::new();
    let mut dismissed: Vec<Value> = Vec::new();
    let mut pressed: Vec<Value> = Vec::new();
    for p in &panels {
        for (kind, key, list) in [
            ("dismiss", "dismissed", &mut dismissed),
            ("steps", "pressed", &mut pressed),
        ] {
            let f = mark_file(p, kind);
            let Some(v) = read_json(&f) else {
                continue;
            };
            read_files.push(f.to_string_lossy().into_owned());
            for m in v[key].as_array().into_iter().flatten() {
                if !list.contains(m) {
                    list.push(m.clone());
                }
            }
        }
    }
    json!({"files": read_files, "dismissed": dismissed, "pressed": pressed})
}

/// `pjp hub panel marks` を打つ。終了コード。
pub fn run_marks(opts: &MarksOptions) -> u8 {
    let result: Result<u8> = (|| {
        let scratchpad = check_scratchpad(Git::find().as_ref(), &opts.scratchpad)?;
        let v = read(&Files::at(&scratchpad));
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{v}");
        Ok(exit::OK)
    })();
    exit::report("pjp hub panel marks", result, &mut std::io::stderr())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pjp-hub-marks-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(p: &Path, v: &Value) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, v.to_string()).unwrap();
    }

    #[test]
    fn mark_files_follow_the_mod() {
        assert_eq!(
            mark_file(Path::new("/s/hub-panel/panel.json"), "dismiss"),
            Path::new("/s/hub-panel/panel.dismiss.json")
        );
        assert_eq!(
            mark_file(Path::new("/s/x/other.json"), "steps"),
            Path::new("/s/x/other.steps.json")
        );
    }

    #[test]
    fn reads_next_to_what_the_pane_reads() {
        let d = tmp("recorded");
        let files = Files::at(&d);
        let copy_marks =
            json!({"file": "panel.json", "dismissed": [{"id": "now", "title": "いま"}]});
        write(&mark_file(&files.app, "dismiss"), &copy_marks);
        write(
            &mark_file(&files.panel, "dismiss"),
            &json!({"dismissed": [{"id": "old"}]}),
        );
        write(
            &mark_file(&files.app, "steps"),
            &json!({"pressed": [{"section": "work", "label": "見る", "answer": "x -> 見た", "sent": false}]}),
        );
        // 控えの file が写し: 写しの隣だけを読む
        write(&files.panes, &json!({"file": files.app.to_string_lossy()}));
        let v = read(&files);
        assert_eq!(v["dismissed"], json!([{"id": "now", "title": "いま"}]));
        assert_eq!(v["pressed"][0]["answer"], "x -> 見た");
        assert_eq!(v["files"].as_array().unwrap().len(), 2);
        // 控えの file が正本 (前の形のペイン): 正本の隣を読む
        write(
            &files.panes,
            &json!({"file": files.panel.to_string_lossy()}),
        );
        assert_eq!(read(&files)["dismissed"], json!([{"id": "old"}]));
        assert_eq!(read(&files)["pressed"], json!([]));
        // 控えが無い: 両方を読み、同じ印は 1 つにする
        std::fs::remove_file(&files.panes).unwrap();
        write(
            &mark_file(&files.panel, "dismiss"),
            &json!({"dismissed": [{"id": "now", "title": "いま"}, {"id": "old"}]}),
        );
        let both = read(&files);
        let ids: Vec<&str> = both["dismissed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["now", "old"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_marks_is_empty() {
        let d = tmp("none");
        let v = read(&Files::at(&d));
        assert_eq!(v, json!({"files": [], "dismissed": [], "pressed": []}));
        let _ = std::fs::remove_dir_all(&d);
    }
}
