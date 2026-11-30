//! codex-config (order 50): Windows の Codex CLI の `%USERPROFILE%\.codex\config.toml` に
//! `project_doc_fallback_filenames = ["CLAUDE.md"]` のみを部分管理する。
//! Linux の `nix/scripts/bootstrap-codex-config.sh` に当たる。
//!
//! 既存の他キー・テーブル・コメントを保持し、変更があるときだけ `%LOCALAPPDATA%\dotfiles\state\codex-config\backup\`
//! へ退避してから原子的に書き換える。TOML として壊れているときは上書きせず Failed を返す。

use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::Ctx;
use crate::fsutil;
use crate::report::Kind;
use std::path::PathBuf;

const BACKUPS: usize = 10;
const WANT_LINE: &str = r#"project_doc_fallback_filenames = ["CLAUDE.md"]"#;

pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots.user_profile.join(".codex").join("config.toml")
}

/// 既存の `config.toml` 本文を受け取り、変更が必要なら更新後の本文 (`Some(new_text)`)、
/// 既に期待どおりなら `None`、TOML 構文エラーなら `Err` を返す。
pub fn merge_config_toml(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw else {
        return Ok(Some(format!("{WANT_LINE}\n")));
    };
    let parsed: toml::Value =
        toml::from_str(raw).map_err(|e| format!("TOML として壊れている ({e})"))?;
    let already_ok = parsed
        .get("project_doc_fallback_filenames")
        .and_then(toml::Value::as_array)
        .is_some_and(|arr| arr.len() == 1 && arr[0].as_str().is_some_and(|s| s == "CLAUDE.md"));
    if already_ok {
        return Ok(None);
    }

    let newline = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<String> = raw.split_inclusive('\n').map(str::to_string).collect();
    let first_table_idx = lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len());

    let mut key_range: Option<(usize, usize)> = None;
    for (idx, line) in lines.iter().enumerate().take(first_table_idx) {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("project_doc_fallback_filenames")
            && rest.trim_start().starts_with('=')
        {
            let val_part = rest.split_once('=').map(|(_, v)| v).unwrap_or("");
            let mut depth: isize =
                val_part.matches('[').count() as isize - val_part.matches(']').count() as isize;
            let mut end = idx + 1;
            while depth > 0 && end < first_table_idx {
                depth += lines[end].matches('[').count() as isize
                    - lines[end].matches(']').count() as isize;
                end += 1;
            }
            key_range = Some((idx, end));
            break;
        }
    }

    let new_text = if let Some((start, end)) = key_range {
        let mut out = Vec::with_capacity(lines.len());
        out.extend_from_slice(&lines[..start]);
        out.push(format!("{WANT_LINE}{newline}"));
        out.extend_from_slice(&lines[end..]);
        out.concat()
    } else {
        let mut prefix = lines[..first_table_idx].to_vec();
        let suffix = &lines[first_table_idx..];
        if let Some(last) = prefix.last_mut()
            && !last.ends_with('\n')
        {
            last.push_str(newline);
        }
        let mut out = prefix;
        out.push(format!("{WANT_LINE}{newline}"));
        if !suffix.is_empty() && out.len() == 1 {
            out.push(newline.to_string());
        }
        out.extend_from_slice(suffix);
        out.concat()
    };

    let check: toml::Value =
        toml::from_str(&new_text).map_err(|e| format!("生成した TOML の検証に失敗 ({e})"))?;
    let valid = check
        .get("project_doc_fallback_filenames")
        .and_then(toml::Value::as_array)
        .is_some_and(|arr| arr.len() == 1 && arr[0].as_str().is_some_and(|s| s == "CLAUDE.md"));
    if !valid {
        return Err("生成した TOML の project_doc_fallback_filenames が一致しない".to_string());
    }
    Ok(Some(new_text))
}

pub struct CodexConfig;

impl Step for CodexConfig {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "codex-config",
            order: 50,
            title: "Codex CLI の ~/.codex/config.toml に project_doc_fallback_filenames を設定する",
            gate: Gate::Tool("windowsCodex"),
            ported: true,
            windows_only: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let p = path(ctx);
        let shown = p.display().to_string();
        let (existing, existed) = match std::fs::read_to_string(&p) {
            Ok(s) => (Some(s), true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, false),
            Err(e) => {
                ctx.say(format!("!! {shown} が読めない ({e})"));
                return vec![Outcome::new(
                    Kind::Failed,
                    format!("{shown} が読めない ({e})"),
                )];
            }
        };
        let next = match merge_config_toml(existing.as_deref()) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {shown}: {e}"));
                return vec![Outcome::new(Kind::Failed, format!("{shown}: {e}"))];
            }
        };
        let Some(new_text) = next else {
            ctx.say(format!(
                "設定済みです: {shown} の project_doc_fallback_filenames"
            ));
            return vec![Outcome::new(
                Kind::Ok,
                "config.toml の project_doc_fallback_filenames は設定済み",
            )];
        };
        let kind = if existed { Kind::Fix } else { Kind::Missing };
        match mode {
            Mode::Check => {
                ctx.say(format!(
                    "project_doc_fallback_filenames を書く (apply で): {shown}"
                ));
                vec![Outcome::new(
                    kind,
                    "config.toml の project_doc_fallback_filenames が無い・違う → apply で書く",
                )]
            }
            Mode::DryRun { .. } => {
                ctx.say(format!(
                    "[dry-run] project_doc_fallback_filenames を書く: {shown}"
                ));
                vec![Outcome::new(
                    kind,
                    "[dry-run] config.toml の project_doc_fallback_filenames を書く",
                )]
            }
            Mode::Apply { .. } => {
                if existed {
                    let dir = ctx.state_dir.join("codex-config").join("backup");
                    match fsutil::backup_copy(&p, &dir, "config", BACKUPS) {
                        Ok(copied) => {
                            ctx.say(format!("前の中身を写しました: {}", copied.display()));
                        }
                        Err(e) => {
                            return vec![Outcome::new(
                                Kind::Failed,
                                format!("{shown} を控えに写せないので書かない ({e})"),
                            )];
                        }
                    }
                }
                match fsutil::write_atomic(&p, new_text.as_bytes()) {
                    Ok(()) => {
                        ctx.say(format!(
                            "更新しました: {shown} の project_doc_fallback_filenames"
                        ));
                        vec![Outcome::new(
                            Kind::Ok,
                            "config.toml の project_doc_fallback_filenames を書いた",
                        )]
                    }
                    Err(e) => vec![Outcome::new(
                        Kind::Failed,
                        format!("{shown} を書けない ({e})"),
                    )],
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 新規作成・冪等性 (2 回目はバックアップ無し)・既存コメント/テーブル保持・複数行配列更新・壊れた TOML 拒否

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    #[test]
    fn merges_and_preserves_comments_and_tables() {
        let initial =
            "# ユーザーコメント\nmodel = \"gpt-5\"\n\n[mcp_servers.demo]\ncommand = \"demo\"\n";
        let updated = merge_config_toml(Some(initial)).unwrap().unwrap();
        assert!(updated.contains("# ユーザーコメント"));
        assert!(updated.contains("model = \"gpt-5\""));
        assert!(updated.contains("[mcp_servers.demo]"));
        let parsed: toml::Value = toml::from_str(&updated).unwrap();
        assert_eq!(
            parsed["project_doc_fallback_filenames"],
            toml::Value::Array(vec![toml::Value::String("CLAUDE.md".to_string())])
        );
        assert!(merge_config_toml(Some(&updated)).unwrap().is_none());

        let multiline = "project_doc_fallback_filenames = [\n  \"OLD.md\",\n]\nmodel = \"o3\"\n";
        let replaced = merge_config_toml(Some(multiline)).unwrap().unwrap();
        let parsed: toml::Value = toml::from_str(&replaced).unwrap();
        assert_eq!(parsed["model"].as_str(), Some("o3"));
        assert_eq!(
            parsed["project_doc_fallback_filenames"][0].as_str(),
            Some("CLAUDE.md")
        );

        assert!(merge_config_toml(Some("model = [\n")).is_err());
    }

    #[test]
    fn step_backs_up_and_rejects_broken_toml() {
        let t = TempDir::new("codex-config");
        let run = |mode: Mode| {
            let sys = FakeSys::new(|_| unreachable!());
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            CodexConfig.run(&mut ctx, mode).remove(0)
        };
        assert_eq!(run(Mode::Check).kind, Kind::Missing);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        assert_eq!(run(Mode::Check).kind, Kind::Ok);
        assert!(!t.path().join("state/codex-config/backup").exists());

        t.write("home/.codex/config.toml", "model = \"gpt-5\"\n");
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        assert!(t.path().join("state/codex-config/backup").is_dir());

        t.write("home/.codex/config.toml", "model = [\n");
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(
            std::fs::read_to_string(t.path().join("home/.codex/config.toml")).unwrap(),
            "model = [\n"
        );
    }
}
