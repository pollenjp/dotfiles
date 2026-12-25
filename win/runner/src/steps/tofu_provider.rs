//! tofu-provider (order 88): 自前 Go Provider (`terraform-provider-windotfiles`) を
//! ローカル filesystem mirror (`%LOCALAPPDATA%\dotfiles\tofu\mirror\...`) へビルド・配置する。
//!
//! - `win/tofu/provider/` のソースツリー (`go.mod`, `go.sum`, `*.go`) の SHA-256 を算出し、
//!   `%LOCALAPPDATA%\dotfiles\tofu\provider-build.json` と比較して未変更なら即 `Kind::Ok`。
//! - `DOTFILES_TOFU_PROVIDER_BIN` で事前ビルド済みバイナリが指定されている場合は Go なしでそのまま mirror へ配置可能
//!   （テスト VM や Go 未導入の minimum PC 向け）。
//! - ホスト別 `main.tf` 未配置の未移行ホストでは `Kind::Info` で待機する。

use super::tofu::{
    PROVIDER_VERSION, TofuSource, provider_binary_path, provider_build_meta_path, resolve_source,
};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::fsutil;
use crate::process::{CommandSpec, Exit, strip_ansi};
use crate::report::Kind;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Go Provider ソースの repo 相対パス
pub const PROVIDER_SRC_REL: &str = "win/tofu/provider";
/// 事前ビルド済み Provider バイナリを注入する環境変数
pub const PREBUILT_BIN_ENV: &str = "DOTFILES_TOFU_PROVIDER_BIN";

const BUILD_SECS: u64 = 600;

pub struct TofuProvider {
    pub tofu_dir: Option<PathBuf>,
    pub explicit_selected: bool,
}

impl Step for TofuProvider {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "tofu-provider",
            order: 88,
            title: "自前 Go Provider (terraform-provider-windotfiles) をローカル mirror に配置する",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let src = resolve_source(ctx, self.tofu_dir.as_deref());
        if matches!(src, TofuSource::Missing { .. }) && !self.explicit_selected {
            ctx.say("ホスト別 main.tf 未配置のため Go Provider の配置を待機しています");
            return vec![Outcome::new(
                Kind::Info,
                "ホスト別 main.tf 未配置のため Go Provider の配置を待機中",
            )];
        }
        vec![sync_provider(ctx, mode)]
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["opentofu"]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BuildMeta {
    version: String,
    source_sha256: String,
    binary_sha256: String,
    prebuilt: bool,
}

/// `win/tofu/provider` 配下の `go.mod`・`go.sum`・`*.go` から決定論的なソースツリーハッシュを算出する。
pub fn source_tree_sha256(provider_dir: &Path) -> Result<String, String> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    collect_go_sources(provider_dir, provider_dir, &mut files)?;
    if files.is_empty() {
        return Err(format!(
            "Go Provider のソースが見つからない ({})",
            provider_dir.display()
        ));
    }
    let mut buf = Vec::new();
    for (rel, bytes) in files {
        buf.extend_from_slice(rel.as_bytes());
        buf.push(0);
        buf.extend_from_slice(fsutil::sha256_bytes(&bytes).as_bytes());
        buf.push(b'\n');
    }
    Ok(fsutil::sha256_bytes(&buf))
}

fn collect_go_sources(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("{} を読めない ({e})", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry error ({e})"))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name.starts_with('.') || name == "vendor" {
                continue;
            }
            collect_go_sources(root, &path, out)?;
        } else if name == "go.mod" || name == "go.sum" || name.ends_with(".go") {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let bytes =
                std::fs::read(&path).map_err(|e| format!("{} を読めない ({e})", path.display()))?;
            out.insert(rel, bytes);
        }
    }
    Ok(())
}

fn read_meta(path: &Path) -> Option<BuildMeta> {
    let text = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(BuildMeta {
        version: v.get("version")?.as_str()?.to_string(),
        source_sha256: v.get("source_sha256")?.as_str()?.to_string(),
        binary_sha256: v.get("binary_sha256")?.as_str()?.to_string(),
        prebuilt: v.get("prebuilt").and_then(|b| b.as_bool()).unwrap_or(false),
    })
}

fn write_meta(path: &Path, meta: &BuildMeta) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("{} を作れない ({e})", parent.display()))?;
    }
    let val = serde_json::json!({
        "version": meta.version,
        "source_sha256": meta.source_sha256,
        "binary_sha256": meta.binary_sha256,
        "prebuilt": meta.prebuilt,
    });
    let text =
        serde_json::to_string_pretty(&val).map_err(|e| format!("meta serialize error ({e})"))?;
    std::fs::write(path, format!("{text}\n"))
        .map_err(|e| format!("{} を書けない ({e})", path.display()))
}

fn sync_provider(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let dest = provider_binary_path(&ctx.roots);
    let meta_path = provider_build_meta_path(&ctx.roots);

    // 1. DOTFILES_TOFU_PROVIDER_BIN が明示されている場合は事前ビルド済みバイナリを使用
    if let Some(prebuilt_raw) = ctx.sys.env(PREBUILT_BIN_ENV).filter(|s| !s.is_empty()) {
        let prebuilt = PathBuf::from(&prebuilt_raw);
        let Ok(want_hash) = fsutil::sha256_file(&prebuilt) else {
            return Outcome::new(
                Kind::Failed,
                format!("{PREBUILT_BIN_ENV} ({prebuilt_raw}) を読めない"),
            );
        };
        let have_hash = fsutil::sha256_file(&dest).ok();
        if have_hash.as_deref() == Some(want_hash.as_str()) {
            ctx.say(format!("配置済みです: {} (prebuilt)", dest.display()));
            return Outcome::new(
                Kind::Ok,
                format!("Go Provider v{PROVIDER_VERSION} は最新 (prebuilt)"),
            );
        }
        let kind = if dest.exists() {
            Kind::Fix
        } else {
            Kind::Missing
        };
        return match mode {
            Mode::Check => Outcome::new(
                kind,
                format!(
                    "Go Provider v{PROVIDER_VERSION} (prebuilt) をローカル mirror へ配置する → apply"
                ),
            ),
            Mode::DryRun { .. } => Outcome::new(
                kind,
                format!("[dry-run] {prebuilt_raw} を {} へ写す", dest.display()),
            ),
            Mode::Apply { .. } => {
                if let Some(parent) = dest.parent()
                    && let Err(e) = std::fs::create_dir_all(parent)
                {
                    return Outcome::new(
                        Kind::Failed,
                        format!("{} を作れない ({e})", parent.display()),
                    );
                }
                if let Err(e) = std::fs::copy(&prebuilt, &dest) {
                    return Outcome::new(
                        Kind::Failed,
                        format!("{} へコピーできない ({e})", dest.display()),
                    );
                }
                let meta = BuildMeta {
                    version: PROVIDER_VERSION.to_string(),
                    source_sha256: "prebuilt".to_string(),
                    binary_sha256: want_hash,
                    prebuilt: true,
                };
                if let Err(e) = write_meta(&meta_path, &meta) {
                    return Outcome::new(Kind::Failed, e);
                }
                ctx.say(format!("配置しました: {} (prebuilt)", dest.display()));
                Outcome::new(
                    Kind::Ok,
                    format!(
                        "Go Provider v{PROVIDER_VERSION} をローカル mirror へ配置した (prebuilt)"
                    ),
                )
            }
        };
    }

    // 2. 通常経路: clone 内の win/tofu/provider からソースハッシュを確認して純 Go ビルド
    let src_dir = ctx.repo_path(PROVIDER_SRC_REL);
    let source_hash = match source_tree_sha256(&src_dir) {
        Ok(h) => h,
        Err(e) => {
            ctx.say(format!("!! {e}"));
            return Outcome::new(Kind::Failed, e);
        }
    };

    if let (Some(meta), Ok(bin_hash)) = (read_meta(&meta_path), fsutil::sha256_file(&dest))
        && meta.version == PROVIDER_VERSION
        && (meta.source_sha256 == source_hash || meta.prebuilt)
        && meta.binary_sha256 == bin_hash
    {
        ctx.say(format!(
            "最新です: {} (source={}…)",
            dest.display(),
            &source_hash[..12]
        ));
        return Outcome::new(
            Kind::Ok,
            format!("Go Provider (terraform-provider-windotfiles v{PROVIDER_VERSION}) は最新"),
        );
    }

    let kind = if dest.exists() {
        Kind::Fix
    } else {
        Kind::Missing
    };
    let action = if dest.exists() {
        "再ビルドして更新"
    } else {
        "ビルドして配置"
    };

    match mode {
        Mode::Check => {
            ctx.say(format!(
                "Go Provider v{PROVIDER_VERSION} を {action} する (apply で): {}",
                dest.display()
            ));
            Outcome::new(
                kind,
                format!("Go Provider v{PROVIDER_VERSION} を{action}する → apply で揃える"),
            )
        }
        Mode::DryRun { .. } => {
            ctx.say(format!(
                "[dry-run] CGO_ENABLED=0 go build -o {} . (in {})",
                dest.display(),
                src_dir.display()
            ));
            Outcome::new(
                kind,
                format!("[dry-run] Go Provider v{PROVIDER_VERSION} を{action}する"),
            )
        }
        Mode::Apply { .. } => {
            let Some(go_bin) = ctx.sys.which("go") else {
                return Outcome::new(
                    Kind::Failed,
                    "go が PATH に見つからないため Go Provider をビルドできない",
                )
                .note("dotfiles apply --steps mise-tools で Go を入れるか、DOTFILES_TOFU_PROVIDER_BIN で事前ビルド済み exe を渡す");
            };
            if let Some(parent) = dest.parent()
                && let Err(e) = std::fs::create_dir_all(parent)
            {
                return Outcome::new(
                    Kind::Failed,
                    format!("{} を作れない ({e})", parent.display()),
                );
            }
            ctx.say(format!(
                "Go Provider v{PROVIDER_VERSION} をビルドします: {}",
                dest.display()
            ));
            let spec = CommandSpec::new(go_bin)
                .arg("build")
                .arg("-o")
                .arg(dest.as_os_str())
                .arg(".")
                .current_dir(&src_dir)
                .env("CGO_ENABLED", "0")
                .timeout(Duration::from_secs(BUILD_SECS));
            let res = ctx.sys.run(&spec, &mut |line| ctx.say(strip_ansi(line)));
            match res.exit {
                Exit::Code(0) => {
                    let Ok(bin_hash) = fsutil::sha256_file(&dest) else {
                        return Outcome::new(
                            Kind::Failed,
                            format!("ビルド後の {} が読めない", dest.display()),
                        );
                    };
                    let meta = BuildMeta {
                        version: PROVIDER_VERSION.to_string(),
                        source_sha256: source_hash,
                        binary_sha256: bin_hash,
                        prebuilt: false,
                    };
                    if let Err(e) = write_meta(&meta_path, &meta) {
                        return Outcome::new(Kind::Failed, e);
                    }
                    ctx.say(format!("ビルド完了: {}", dest.display()));
                    Outcome::new(
                        Kind::Ok,
                        format!(
                            "Go Provider v{PROVIDER_VERSION} をローカル mirror へビルド配置した"
                        ),
                    )
                }
                Exit::TimedOut => Outcome::new(
                    Kind::Failed,
                    format!("Go Provider のビルドが {BUILD_SECS} 秒で返らなかった"),
                ),
                _ => Outcome::new(Kind::Failed, "Go Provider のビルドに失敗した")
                    .note("上の go build の出力を確認する"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - main.tf 未配置のホストでは Kind::Info で待機する
    //! - DOTFILES_TOFU_PROVIDER_BIN で事前ビルド済みバイナリを mirror に配置でき、2 回目の Check は Ok になる
    //! - ソースツリーハッシュはソース変更で確実に変わる

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};

    #[test]
    fn source_tree_hash_changes_on_edit() {
        let t = TempDir::new("tofu-provider-hash");
        t.write("p/go.mod", "module x\n");
        t.write("p/main.go", "package main\n");
        let h1 = source_tree_sha256(&t.path().join("p")).unwrap();
        t.write("p/main.go", "package main\n// changed\n");
        let h2 = source_tree_sha256(&t.path().join("p")).unwrap();
        assert_ne!(h1, h2);
    }

    #[test]
    fn prebuilt_binary_copies_into_mirror_and_becomes_ok() {
        let t = TempDir::new("tofu-provider-prebuilt");
        t.write("tofu/main.tf", "# stub\n");
        let prebuilt = t.path().join("prebuilt.exe");
        std::fs::write(&prebuilt, b"fake-provider-exe").unwrap();

        let sys = FakeSys::new(|_| unreachable!("prebuilt 経路は go を呼ばない"))
            .with_env(PREBUILT_BIN_ENV, &prebuilt.to_string_lossy());
        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let step = TofuProvider {
            tofu_dir: Some(t.path().join("tofu")),
            explicit_selected: false,
        };

        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };

        assert_eq!(step.run(&mut ctx, Mode::Check)[0].kind, Kind::Missing);
        assert_eq!(
            step.run(&mut ctx, Mode::Apply { force: false })[0].kind,
            Kind::Ok
        );
        assert_eq!(step.run(&mut ctx, Mode::Check)[0].kind, Kind::Ok);
        assert!(provider_binary_path(&ctx.roots).is_file());
    }
}
