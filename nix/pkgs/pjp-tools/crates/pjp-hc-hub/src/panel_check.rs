//! `pjp hub panel check PANEL`: panel.json を欄の決まり (crate `pjp-panel-schema` の `panel.schema.json`) に照らし、誤りと警告を
//! 1 行ずつ出す (pjp-hc-hub の `references/panel.md` の「panel.json を壊さない」)。
//!
//! - 出す行は `<誤り|警告> <欄の場所>: <わけ>` (場所は `sections[<節の id>].items[<項目の id>].<欄>`)。最後に件数の 1 行
//! - 終了コード: 誤りが 1 つでもあれば 1 (JSON として読めないときも)、警告だけ・何も無ければ 0、ファイルを読めない・引数の誤りは 2
//! - 誤りと警告の分け方は `pjp-panel-schema` の頭 (知らない欄は警告。mod が後で欄を足したとき、古い道具で止まらないように)

use std::io::Write;
use std::path::Path;

use pjp_core::exit;
use pjp_core::text::decode_text;
use pjp_panel_schema::{Level, Problem, check_text};

/// `pjp hub panel check PANEL` を打つ。終了コード。
pub fn run_check(path: &Path) -> u8 {
    check_file(path, &mut std::io::stdout(), &mut std::io::stderr())
}

/// ファイルを読んで確かめ、行を out に、読めないわけを err に書く。終了コード。
pub fn check_file(path: &Path, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            let _ = writeln!(
                err,
                "pjp hub panel check: {} を読めない: {e}",
                path.display()
            );
            return exit::CONFIG;
        }
    };
    report(&check_text(&decode_text(&bytes)), out)
}

/// 見つけたものを出し、終了コードを返す。
pub fn report(problems: &[Problem], out: &mut dyn Write) -> u8 {
    for p in problems {
        let _ = writeln!(out, "{p}");
    }
    let errors = problems.iter().filter(|p| p.level == Level::Error).count();
    let warnings = problems.len() - errors;
    let _ = if problems.is_empty() {
        writeln!(out, "ok: 誤りも警告も無い")
    } else {
        writeln!(
            out,
            "誤り {errors} 件・警告 {warnings} 件 (欄は pjp-hc-hub の references/panel.md の「欄」。直したら打ち直す)"
        )
    };
    if errors > 0 { exit::FAILURE } else { exit::OK }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> (u8, String) {
        let dir = std::env::temp_dir().join(format!("pjp-panel-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{}.json", text.len()));
        std::fs::write(&file, text).unwrap();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = check_file(&file, &mut out, &mut err);
        let _ = std::fs::remove_file(&file);
        (code, String::from_utf8(out).unwrap())
    }

    #[test]
    fn clean_panel_is_ok() {
        let (code, out) =
            run(r#"{"sections": [{"type": "markdown", "id": "now", "text": "- a"}]}"#);
        assert_eq!(code, exit::OK);
        assert_eq!(out, "ok: 誤りも警告も無い\n");
    }

    #[test]
    fn warnings_only_exit_zero() {
        // メモの項目を知らない欄 text で書いた (中身が空に出る)
        let (code, out) = run(
            r#"{"sections": [{"type": "memo", "id": "memo", "items": [{"id": "m1", "label": "置き場所", "text": "C:\\x"}]}]}"#,
        );
        assert_eq!(code, exit::OK);
        assert!(
            out.starts_with("警告 sections[memo].items[m1].text: 知らない欄 (メモの項目の欄は "),
            "{out}"
        );
        assert!(out.ends_with("誤り 0 件・警告 1 件 (欄は pjp-hc-hub の references/panel.md の「欄」。直したら打ち直す)\n"), "{out}");
    }

    #[test]
    fn errors_exit_one() {
        let (code, out) =
            run(r#"{"sections": [{"type": "memo", "id": "memo", "items": [{"id": "m1"}]}]}"#);
        assert_eq!(code, exit::FAILURE);
        assert!(
            out.starts_with("誤り sections[memo].items[m1].label: 要る欄が無い\n"),
            "{out}"
        );
        let (code, out) = run("{\"sections\": [");
        assert_eq!(code, exit::FAILURE);
        assert!(
            out.starts_with("誤り (全体): JSON として読めない: "),
            "{out}"
        );
    }

    #[test]
    fn missing_file_is_config_error() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = check_file(Path::new("no/such/panel.json"), &mut out, &mut err);
        assert_eq!(code, exit::CONFIG);
        assert!(String::from_utf8(err).unwrap().contains("を読めない"));
    }
}
