//! 各マシンの適用済み状態 (`%USERPROFILE%\.local\state\dotfiles\applied.json`) の読み書き。
//!
//! Linux・WSL・macOS (`nix/scripts/setup.sh`) と共通のスキーマ・ホーム相対パス (`~/.local/state/dotfiles/applied.json`) で、
//! `dotfiles apply` の全手順完走時 (`--dry-run`・`--steps`・失敗時を除く) に `version`・`commit`・`updated_at` を原子的に更新する。
//! 既存の `applied_migrations` マップは必ず保持し、既存ファイルが壊れている場合は上書き破壊せず警告のみを返す。
//!
//! `win/runner` の tree-hash 純粋性 (`tests/embeds.rs`) を保つため、`VERSION` は `include_str!` せず実行時に `<repo>/VERSION` と
//! `<repo>` の HEAD SHA から読む。

use crate::build_info;
use crate::context::Ctx;
use crate::fsutil;
use crate::process::{CommandSpec, Sys};
use crate::report::{Kind, Row};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// 適用済み状態ファイルのパス (`%USERPROFILE%\.local\state\dotfiles\applied.json`)。
pub fn state_path(user_profile: &Path) -> PathBuf {
    user_profile
        .join(".local")
        .join("state")
        .join("dotfiles")
        .join("applied.json")
}

/// `dotfiles apply` の結果行が `applied.json` 更新条件 (全手順完走・未失敗) を満たすか。
///
/// `Failed`・`Blocker`・`Missing`・`Fix` が 1 件でも残る場合は未完走として記録しない。
/// 稼働中プロセスによる更新スキップ等 (`Kind::Manual`) は、Linux `setup.sh` の非致命警告 (`warn`) と対称に完走扱いとする。
pub fn should_record(rows: &[Row]) -> bool {
    !rows.iter().any(|r| {
        matches!(
            r.kind,
            Kind::Failed | Kind::Blocker | Kind::Missing | Kind::Fix
        )
    })
}

/// `SystemTime` を UTC の RFC 3339 文字列 (`YYYY-MM-DDTHH:MM:SSZ`) へ整形する。
pub fn utc_rfc3339(t: SystemTime) -> String {
    let [y, mo, d, h, mi, s] = fsutil::utc_fields(t);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// `<repo>` の HEAD commit SHA (40 字小文字 16 進) を `git -C <repo> rev-parse HEAD` で読む。
pub fn read_head_commit(repo: &Path, sys: &dyn Sys) -> Option<String> {
    let git = sys.which("git")?;
    let spec = CommandSpec::new(git)
        .arg("-C")
        .arg(repo.as_os_str())
        .arg("rev-parse")
        .arg("HEAD")
        .timeout(Duration::from_secs(15));
    let r = sys.run(&spec, &mut |_| {});
    if r.code() != Some(0) {
        return None;
    }
    let sha = r.output.iter().map(|l| l.trim()).find(|l| !l.is_empty())?;
    build_info::is_object_name(sha).then(|| sha.to_string())
}

/// `applied.json` の `schema_version`・`version`・`commit`・`updated_at` を原子的に更新する (既存の `applied_migrations` は保持)。
pub fn update_file(
    path: &Path,
    version: &str,
    commit: &str,
    updated_at: &str,
) -> Result<(), String> {
    let applied_migrations = match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(format!("{} が読めません ({e})", path.display())),
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(mut obj)) => match obj.remove("applied_migrations") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(m)) => m,
                Some(_) => {
                    return Err(format!(
                        "{} の applied_migrations が JSON の object ではありません",
                        path.display()
                    ));
                }
            },
            _ => {
                return Err(format!(
                    "{} が壊れています (JSON の object ではありません)",
                    path.display()
                ));
            }
        },
    };

    // dotfiles-ref.LINT.IfChange(applied-state-schema)
    let mut doc = Map::new();
    doc.insert("schema_version".to_string(), Value::from(1));
    doc.insert("version".to_string(), Value::String(version.to_string()));
    doc.insert("commit".to_string(), Value::String(commit.to_string()));
    doc.insert(
        "updated_at".to_string(),
        Value::String(updated_at.to_string()),
    );
    doc.insert(
        "applied_migrations".to_string(),
        Value::Object(applied_migrations),
    );
    // dotfiles-ref.LINT.ThenChange(nix/scripts/setup.sh:applied-state-schema, tools/dotfiles-migrations/internal/migrations/state.go:applied-state-schema)

    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    fsutil::write_atomic(path, format!("{text}\n").as_bytes())
        .map_err(|e| format!("{} に書けません ({e})", path.display()))
}

/// 全手順 `apply` 完走後に `applied.json` を更新する。失敗時は警告のみ出し、apply 自体の終了コードは変えない。
pub fn record_after_apply(ctx: &mut Ctx, rows: &[Row]) {
    if !should_record(rows) {
        return;
    }
    let Some(version) = build_info::read_repo_version(&ctx.repo) else {
        return;
    };
    let commit = read_head_commit(&ctx.repo, ctx.sys).unwrap_or_default();
    let updated_at = utc_rfc3339(SystemTime::now());
    let path = state_path(&ctx.roots.user_profile);
    if let Err(e) = update_file(&path, &version, &commit, &updated_at) {
        ctx.say(format!("!! applied.json を更新しませんでした: {e}"));
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `applied.json` 未作成時は新規に原子的作成し、`schema_version: 1`・`version`・`commit`・`updated_at`・空の `applied_migrations` を書く
    //! - 既存の `applied.json` を更新しても `applied_migrations` の内容が失われない
    //! - 壊れた JSON や不正な `applied_migrations` のファイルはエラーを返し、元ファイルを上書き破壊しない
    //! - `should_record` は `Ok`/`Info`/`Off`/`Manual` のみなら true、`Failed`/`Blocker`/`Missing`/`Fix` が含まれれば false
    //! - `record_after_apply` は実行時に `<repo>/VERSION` と `git rev-parse HEAD` を読み、`%USERPROFILE%\.local\state\dotfiles\applied.json` を書く

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};

    const SHA1: &str = "0123456789abcdef0123456789abcdef01234567";
    const SHA2: &str = "fedcba9876543210fedcba9876543210fedcba98";

    #[test]
    fn creates_and_updates_preserving_applied_migrations() {
        let t = TempDir::new("applied-state");
        let p = state_path(t.path());
        update_file(&p, "1.26.0", SHA1, "2026-12-26T01:00:00Z").unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["version"], "1.26.0");
        assert_eq!(v["commit"], SHA1);
        assert_eq!(v["updated_at"], "2026-12-26T01:00:00Z");
        assert_eq!(v["applied_migrations"], serde_json::json!({}));

        // applied_migrations を追記した状態で再更新しても保持される
        let with_mig = serde_json::json!({
            "schema_version": 1,
            "version": "1.26.0",
            "commit": SHA1,
            "updated_at": "2026-12-26T01:00:00Z",
            "applied_migrations": {
                "20261226-sample": {
                    "status": "applied",
                    "at": "2026-12-26T01:05:00Z",
                    "note": "ok"
                }
            }
        });
        std::fs::write(&p, serde_json::to_string_pretty(&with_mig).unwrap()).unwrap();

        update_file(&p, "1.27.0", SHA2, "2026-12-27T02:00:00Z").unwrap();
        let v2: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v2["version"], "1.27.0");
        assert_eq!(v2["commit"], SHA2);
        assert_eq!(v2["updated_at"], "2026-12-27T02:00:00Z");
        assert_eq!(
            v2["applied_migrations"]["20261226-sample"]["status"],
            "applied"
        );
        assert_eq!(v2["applied_migrations"]["20261226-sample"]["note"], "ok");
    }

    #[test]
    fn refuses_to_clobber_corrupted_file() {
        let t = TempDir::new("applied-broken");
        let p = state_path(t.path());
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "{broken").unwrap();
        assert!(update_file(&p, "1.26.0", SHA1, "2026-12-26T01:00:00Z").is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{broken");

        std::fs::write(&p, r#"{"applied_migrations": []}"#).unwrap();
        assert!(update_file(&p, "1.26.0", SHA1, "2026-12-26T01:00:00Z").is_err());
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            r#"{"applied_migrations": []}"#
        );
    }

    #[test]
    fn should_record_decision_matches_completion_rules() {
        let r = |k: Kind| Row::new(Some(10), "s", k, "x");
        assert!(should_record(&[r(Kind::Ok), r(Kind::Info), r(Kind::Off)]));
        assert!(should_record(&[r(Kind::Ok), r(Kind::Manual)]));
        assert!(!should_record(&[r(Kind::Ok), r(Kind::Failed)]));
        assert!(!should_record(&[r(Kind::Ok), r(Kind::Blocker)]));
        assert!(!should_record(&[r(Kind::Ok), r(Kind::Missing)]));
        assert!(!should_record(&[r(Kind::Ok), r(Kind::Fix)]));
    }

    #[test]
    fn record_after_apply_reads_repo_version_and_git_head() {
        let t = TempDir::new("applied-ctx");
        let repo = t.path().join("repo");
        let home = t.path().join("home");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(repo.join("VERSION"), "1.26.0\n").unwrap();

        let sys = FakeSys::new(|spec| {
            let args: Vec<String> = spec
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            if args.iter().any(|a| a == "rev-parse") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![SHA1.to_string()],
                }
            } else {
                RunResult {
                    exit: Exit::Code(1),
                    output: vec![],
                }
            }
        })
        .with_program("git", "git");

        let mut out = Vec::new();
        {
            let mut ctx = Ctx {
                repo: repo.clone(),
                roots: Roots::from_home(&home),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            // 失敗行があれば書かない
            record_after_apply(&mut ctx, &[Row::new(Some(1), "a", Kind::Failed, "err")]);
            assert!(!state_path(&home).exists());

            // 完走なら書く
            record_after_apply(&mut ctx, &[Row::new(Some(1), "a", Kind::Ok, "ok")]);
        }

        let p = state_path(&home);
        assert!(p.exists());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["version"], "1.26.0");
        assert_eq!(v["commit"], SHA1);
        assert!(v["updated_at"].as_str().unwrap().ends_with('Z'));
        assert_eq!(v["applied_migrations"], serde_json::json!({}));
    }

    #[test]
    fn utc_rfc3339_formats_epoch_and_timestamp() {
        assert_eq!(utc_rfc3339(SystemTime::UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert_eq!(
            utc_rfc3339(SystemTime::UNIX_EPOCH + Duration::from_secs(1_765_681_445)),
            "2025-12-14T03:04:05Z"
        );
    }
}
