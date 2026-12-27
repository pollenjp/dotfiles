//! tofu-provider (order 88): 自前 Go Provider (`terraform-provider-windotfiles`) を
//! ローカル filesystem mirror (`%LOCALAPPDATA%\dotfiles\tofu\mirror\...`) へ取得・ビルド・配置する。
//!
//! 解決順:
//! 1. `DOTFILES_TOFU_PROVIDER_BIN` 指定時: 指定された事前ビルド済みバイナリをそのまま mirror へ配置する。
//! 2. `DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1` が無く、`win/tofu/provider` に未 commit の変更が無いとき:
//!    `win/tofu/provider/release-key-paths.txt` (無ければ `win/tofu/provider`) の git object から `.github/scripts/tree-key.sh` と同じ
//!    40 字 key を算出し、key12 Pre-release (`win-tofu-provider-<key12>`) から `terraform-provider-windotfiles.exe` と `.sha256` を
//!    ダウンロード・SHA-256 検証して mirror へ配置する (Go 未導入の `minimum` PC でもそのまま動作する)。
//!    `.sha256` が不正または不一致の場合は破損・差し替えを隠さないよう `go build` へ戻らず既存の mirror を保ったまま `Kind::Failed` で止める。
//! 3. Pre-release が HTTP 404 (初回公開前・未公開ブランチ・GC 後) や取得不能時、または `DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1` /
//!    手元の未 commit 変更時: ローカルの純 Go (`CGO_ENABLED=0 go build`) 経路へ安全にフォールバックする。
//! - `%LOCALAPPDATA%\dotfiles\tofu\provider-build.json` と比較して配置済みメタ・バイナリ SHA-256 が一致していれば再取得・再ビルドせず即 `Kind::Ok`。
//! - ホスト別 `main.tf` 未配置の未移行ホストでは `Kind::Info` で待機する。

use super::claude_files::replace_file;
use super::ps1::find_powershell;
use super::release_bin::{Fetch, classify, parse_sha256, powershell, short};
use super::tofu::{
    PROVIDER_VERSION, TofuSource, provider_binary_path, provider_build_meta_path, resolve_source,
    tofu_work_root,
};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::build_info::{is_object_name, key_of};
use crate::context::Ctx;
use crate::fsutil;
use crate::process::{CommandSpec, Exit, strip_ansi};
use crate::report::Kind;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Go Provider ソースの repo 相対パス
pub const PROVIDER_SRC_REL: &str = "win/tofu/provider";
/// Go Provider の Release key 対象パス定義ファイル (repo 相対。実行時に clone から読む)
pub const PROVIDER_KEY_PATHS_REL: &str = "win/tofu/provider/release-key-paths.txt";
/// 事前ビルド済み Provider バイナリを注入する環境変数
pub const PREBUILT_BIN_ENV: &str = "DOTFILES_TOFU_PROVIDER_BIN";
/// Release ダウンロードを飛ばしてローカル `go build` を強制する環境変数 (`1` で有効)
pub const LOCAL_BUILD_ENV: &str = "DOTFILES_TOFU_PROVIDER_LOCAL_BUILD";
/// Release の download URL の根 (REST API は呼ばない)
pub const BASE_URL: &str = "https://github.com/pollenjp/dotfiles/releases/download";
// dotfiles-ref.LINT.IfChange(win-tofu-provider-release-asset)
/// Pre-release タグの接頭辞 (後ろに key の頭 12 字)
pub const TAG_PREFIX: &str = "win-tofu-provider-";
/// Release の exe アセット名
pub const RELEASE_EXE_NAME: &str = "terraform-provider-windotfiles.exe";
/// Release の .sha256 アセット名
pub const RELEASE_SHA_NAME: &str = "terraform-provider-windotfiles.exe.sha256";
// dotfiles-ref.LINT.ThenChange(.github/scripts/win-tofu-provider-publish.sh:win-tofu-provider-release-asset, .github/workflows/win-tofu-provider-release.yml:win-tofu-provider-release-asset, .github/scripts/dist-ready.sh:win-tofu-provider-release-asset)
/// ダウンロード用 PowerShell に値を渡す環境変数
pub const SHA_URL_ENV: &str = "DOTFILES_TOFU_PROVIDER_SHA_URL";
pub const SHA_OUT_ENV: &str = "DOTFILES_TOFU_PROVIDER_SHA_OUT";
pub const EXE_URL_ENV: &str = "DOTFILES_TOFU_PROVIDER_EXE_URL";
pub const EXE_OUT_ENV: &str = "DOTFILES_TOFU_PROVIDER_EXE_OUT";

/// `.sha256` と `.exe` を落とす PowerShell スクリプト (PS 5.1 / 7 両対応・ASCII のみ・`release_bin::classify` 互換)。
pub const DOWNLOAD_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; try { if ($PSVersionTable.PSVersion.Major -lt 6) { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 }; Invoke-WebRequest -Uri $env:DOTFILES_TOFU_PROVIDER_SHA_URL -OutFile $env:DOTFILES_TOFU_PROVIDER_SHA_OUT -UseBasicParsing -TimeoutSec 20; Invoke-WebRequest -Uri $env:DOTFILES_TOFU_PROVIDER_EXE_URL -OutFile $env:DOTFILES_TOFU_PROVIDER_EXE_OUT -UseBasicParsing -TimeoutSec 300; exit 0 } catch { $err = $_; $status = 0; try { $p = $err.Exception.PSObject.Properties['Response']; if (($null -ne $p) -and ($null -ne $p.Value)) { $status = [int]$p.Value.StatusCode } } catch { $status = 0 }; Write-Output ('status=' + $status); Write-Output ('error=' + $err.Exception.Message); exit 1 }";

const WORKFLOW_FILE: &str = ".github/workflows/win-tofu-provider-release.yml";
const BUILD_SECS: u64 = 600;
const DOWNLOAD_SECS: u64 = 400;
const QUICK_SECS: u64 = 30;

/// key12 Pre-release のタグ名 (`win-tofu-provider-<key12>`)
pub fn release_tag(key: &str) -> String {
    format!("{TAG_PREFIX}{}", short(key))
}

/// key12 Pre-release のアセット URL
pub fn release_asset_url(key: &str, name: &str) -> String {
    format!("{BASE_URL}/{}/{name}", release_tag(key))
}

/// `release-key-paths.txt` のテキストから有効なパス行 (`#` コメントと空行を除く) を抽出する。
pub fn parse_key_paths(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// clone から Go Provider の key 対象パス一覧を読む (`release-key-paths.txt` が無い・空のときは `["win/tofu/provider"]`)。
pub fn read_key_paths(repo: &Path) -> Vec<String> {
    if let Ok(text) = std::fs::read_to_string(repo.join(PROVIDER_KEY_PATHS_REL)) {
        let paths = parse_key_paths(&text);
        if !paths.is_empty() {
            return paths;
        }
    }
    vec![PROVIDER_SRC_REL.to_string()]
}

/// `(パス, git object hash)` の並びから `.github/scripts/tree-key.sh` と完全一致する 40 字 key を算出する。
pub fn provider_key_of(trees: &[(&str, &str)]) -> String {
    key_of(trees)
}

pub struct TofuProvider {
    pub tofu_dir: Option<PathBuf>,
    pub explicit_selected: bool,
}

impl Step for TofuProvider {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "tofu-provider",
            order: 88,
            title: "自前 Go Provider (terraform-provider-windotfiles) を Release から取得 (無ければ go build) してローカル mirror に配置する",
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
    tree_key: Option<String>,
    origin: Option<String>,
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
        tree_key: v
            .get("tree_key")
            .and_then(|s| s.as_str())
            .filter(|s| is_object_name(s))
            .map(str::to_string),
        origin: v
            .get("origin")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    })
}

fn write_meta(path: &Path, meta: &BuildMeta) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("{} を作れない ({e})", parent.display()))?;
    }
    let mut obj = serde_json::Map::new();
    obj.insert(
        "version".to_string(),
        serde_json::Value::String(meta.version.clone()),
    );
    obj.insert(
        "source_sha256".to_string(),
        serde_json::Value::String(meta.source_sha256.clone()),
    );
    obj.insert(
        "binary_sha256".to_string(),
        serde_json::Value::String(meta.binary_sha256.clone()),
    );
    obj.insert(
        "prebuilt".to_string(),
        serde_json::Value::Bool(meta.prebuilt),
    );
    if let Some(k) = &meta.tree_key {
        obj.insert("tree_key".to_string(), serde_json::Value::String(k.clone()));
    }
    if let Some(o) = &meta.origin {
        obj.insert("origin".to_string(), serde_json::Value::String(o.clone()));
    }
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(obj))
        .map_err(|e| format!("meta serialize error ({e})"))?;
    fsutil::write_atomic(path, format!("{text}\n").as_bytes())
        .map_err(|e| format!("{} を書けない ({e})", path.display()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CloneKey {
    /// 未 commit の変更が無い clean worktree で 40 字 key が確定した
    Clean(String),
    /// key 対象パスに未 commit の変更がある (手元の変更を反映するためローカル go build へ)
    Dirty,
    /// git が無い・rev-parse が読めない等 (ローカル go build へ)
    Unavailable(String),
}

fn resolve_clone_key(ctx: &Ctx) -> CloneKey {
    let paths = read_key_paths(&ctx.repo);
    let Some(git) = ctx.sys.which("git") else {
        return CloneKey::Unavailable("git が PATH に見つからない".to_string());
    };

    let mut pairs: Vec<(String, String)> = Vec::with_capacity(paths.len());
    for p in &paths {
        let rev = format!("HEAD:{p}");
        let run_rev_parse = || {
            ctx.sys.run(
                &CommandSpec::new(&git)
                    .arg("-C")
                    .arg(ctx.repo.as_os_str())
                    .arg("rev-parse")
                    .arg(&rev)
                    .timeout(Duration::from_secs(QUICK_SECS)),
                &mut |_| {},
            )
        };
        let r = if let Some(cache) = ctx.sys.cache() {
            cache.git_rev_parse(&ctx.repo, &rev, run_rev_parse)
        } else {
            run_rev_parse()
        };
        let got = r
            .output
            .iter()
            .map(|l| l.trim())
            .find(|l| !l.is_empty())
            .unwrap_or_default()
            .to_string();
        if r.code() != Some(0) || !is_object_name(&got) {
            return CloneKey::Unavailable(format!("git rev-parse {rev} を読めない"));
        }
        pairs.push((p.clone(), got));
    }

    for p in &paths {
        let dirty = if let Some(cache) = ctx.sys.cache() {
            match cache.git_status_dirty(ctx.sys, &git, &ctx.repo, p) {
                Ok(d) => d,
                Err(e) => return CloneKey::Unavailable(e),
            }
        } else {
            let r = ctx.sys.run(
                &CommandSpec::new(&git)
                    .arg("--no-optional-locks")
                    .arg("-C")
                    .arg(ctx.repo.as_os_str())
                    .arg("status")
                    .arg("--porcelain")
                    .arg("--untracked-files=normal")
                    .arg("--")
                    .arg(p)
                    .timeout(Duration::from_secs(QUICK_SECS)),
                &mut |_| {},
            );
            if r.code() != Some(0) {
                return CloneKey::Unavailable(format!("git status ({p}) を確かめられない"));
            }
            r.output.iter().any(|l| !l.trim().is_empty())
        };
        if dirty {
            return CloneKey::Dirty;
        }
    }

    let refs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(p, h)| (p.as_str(), h.as_str()))
        .collect();
    CloneKey::Clean(provider_key_of(&refs))
}

fn is_local_build_forced(ctx: &Ctx) -> bool {
    ctx.sys
        .env(LOCAL_BUILD_ENV)
        .is_some_and(|v| v.trim() == "1")
}

/// ダウンロード一時ディレクトリをスコープ終了時に掃除するガード。
struct TempDownloads(PathBuf);

impl Drop for TempDownloads {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Pre-release アセット取得試行の結果。
enum ReleaseAttempt {
    /// ダウンロード・SHA-256 検証・mirror 配置まで完了した
    Placed(Outcome),
    /// 404 または取得不能のためローカル `go build` へフォールバックする
    Fallback { tag: String, fetch: Fetch },
    /// `.sha256` 形式不正やハッシュ不一致のため、`go build` に戻らず即停止する
    HardError(Outcome),
}

fn try_install_from_release(
    ctx: &mut Ctx,
    key: &str,
    source_hash: &str,
    dest: &Path,
    meta_path: &Path,
) -> ReleaseAttempt {
    let tag = release_tag(key);
    let Some(shell) = find_powershell(ctx) else {
        return ReleaseAttempt::Fallback {
            tag,
            fetch: Fetch::Failed("PowerShell (pwsh・powershell) が見つからない".to_string()),
        };
    };

    let dl_dir = tofu_work_root(&ctx.roots).join(format!("provider-dl-{}", std::process::id()));
    let _cleanup = TempDownloads(dl_dir.clone());
    if let Err(e) = std::fs::create_dir_all(&dl_dir) {
        return ReleaseAttempt::Fallback {
            tag,
            fetch: Fetch::Failed(format!("一時置き場を作れない: {} ({e})", dl_dir.display())),
        };
    }

    let sha_url = release_asset_url(key, RELEASE_SHA_NAME);
    let exe_url = release_asset_url(key, RELEASE_EXE_NAME);
    let sha_out = dl_dir.join(RELEASE_SHA_NAME);
    let exe_out = dl_dir.join(RELEASE_EXE_NAME);

    ctx.say(format!("+ 落とす: {sha_url}"));
    ctx.say(format!("+ 落とす: {exe_url}"));

    let cmd = powershell(&shell, DOWNLOAD_SCRIPT, DOWNLOAD_SECS)
        .env(SHA_URL_ENV, &sha_url)
        .env(SHA_OUT_ENV, &sha_out)
        .env(EXE_URL_ENV, &exe_url)
        .env(EXE_OUT_ENV, &exe_out);
    let fetch = classify(&ctx.sys.run(&cmd, &mut |_| {}));
    if fetch != Fetch::Done {
        return ReleaseAttempt::Fallback { tag, fetch };
    }

    let refused = |why: String| -> ReleaseAttempt {
        ReleaseAttempt::HardError(
            Outcome::new(
                Kind::Failed,
                format!("{why}。使わずに止めた (go build には戻らない)"),
            )
            .note(format!(
                "Release {tag} のアセットが壊れているか差し替えられている可能性があるため、既存の mirror は書き換えていない"
            ))
            .note(format!(
                "手元のソースから強制ビルドする場合は {LOCAL_BUILD_ENV}=1 を付けて dotfiles apply --steps tofu-provider を実行する"
            )),
        )
    };

    let Some(expected_sha) = std::fs::read_to_string(&sha_out)
        .ok()
        .and_then(|t| parse_sha256(&t))
    else {
        return refused(format!(
            "Release ({tag}) の {RELEASE_SHA_NAME} が読めない (sha256sum の形でない)"
        ));
    };

    let actual_sha = match fsutil::sha256_file(&exe_out) {
        Ok(h) => h,
        Err(e) => {
            return refused(format!("落とした {RELEASE_EXE_NAME} を読めない ({e})"));
        }
    };
    if actual_sha != expected_sha {
        return refused(format!(
            "落とした {RELEASE_EXE_NAME} の sha256 ({actual_sha}) が Release ({tag}) の {RELEASE_SHA_NAME} ({expected_sha}) と合わない"
        ));
    }

    let bytes = match std::fs::read(&exe_out) {
        Ok(b) => b,
        Err(e) => {
            return ReleaseAttempt::HardError(Outcome::new(
                Kind::Failed,
                format!("落とした {} を読めない ({e})", exe_out.display()),
            ));
        }
    };
    if let Err(e) = replace_file(&bytes, dest) {
        return ReleaseAttempt::HardError(Outcome::new(
            Kind::Failed,
            format!("{} を書けない ({e})", dest.display()),
        ));
    }

    let meta = BuildMeta {
        version: PROVIDER_VERSION.to_string(),
        source_sha256: source_hash.to_string(),
        binary_sha256: actual_sha,
        prebuilt: false,
        tree_key: Some(key.to_string()),
        origin: Some("release".to_string()),
    };
    if let Err(e) = write_meta(meta_path, &meta) {
        return ReleaseAttempt::HardError(Outcome::new(Kind::Failed, e));
    }

    ctx.say(format!(
        "Release ({tag}) から配置しました: {}",
        dest.display()
    ));
    ReleaseAttempt::Placed(Outcome::new(
        Kind::Ok,
        format!(
            "Go Provider v{PROVIDER_VERSION} ({tag}) を Release からローカル mirror へ配置した"
        ),
    ))
}

fn no_go_after_fallback_outcome(tag: &str, fetch: &Fetch) -> Outcome {
    match fetch {
        Fetch::NotFound => Outcome::new(
            Kind::Failed,
            format!(
                "Release ({tag}) が無く (HTTP 404)、go も PATH に見つからないため Go Provider を配置できない"
            ),
        )
        .note(format!(
            "merge の直後や初回公開前なら、CI ({WORKFLOW_FILE}) が exe を公開し終えるまで待って dotfiles apply を打ち直す"
        ))
        .note(format!(
            "手元でビルドするなら dotfiles apply --steps mise,mise-shims-path,mise-tools で Go を入れて新しい端末を開くか、{PREBUILT_BIN_ENV} で事前ビルド済み exe を渡す"
        )),
        Fetch::Failed(why) => Outcome::new(
            Kind::Failed,
            format!(
                "Release ({tag}) を取得できず ({why})、go も PATH に見つからないため Go Provider を配置できない"
            ),
        )
        .note("github.com に届くか (ネットワーク・プロキシ) を確認して dotfiles apply を打ち直す")
        .note(format!(
            "手元でビルドするなら dotfiles apply --steps mise,mise-shims-path,mise-tools で Go を入れて新しい端末を開くか、{PREBUILT_BIN_ENV} で事前ビルド済み exe を渡す"
        )),
        Fetch::Done => unreachable!(),
    }
}

fn build_local_provider(
    ctx: &mut Ctx,
    src_dir: &Path,
    dest: &Path,
    meta_path: &Path,
    source_hash: String,
    tree_key: Option<String>,
    fallback: Option<(&str, &Fetch)>,
) -> Outcome {
    let Some(go_bin) = ctx.sys.which("go") else {
        if let Some((tag, fetch)) = fallback {
            return no_go_after_fallback_outcome(tag, fetch);
        }
        return Outcome::new(
            Kind::Failed,
            "go が PATH に見つからないため Go Provider をビルドできない",
        )
        .note(format!(
            "dotfiles apply --steps mise,mise-shims-path,mise-tools で Go を入れて新しい端末を開くか、{PREBUILT_BIN_ENV} で事前ビルド済み exe を渡す"
        ));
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
        .current_dir(src_dir)
        .env("CGO_ENABLED", "0")
        .timeout(Duration::from_secs(BUILD_SECS));
    let res = ctx.sys.run(&spec, &mut |line| ctx.say(strip_ansi(line)));
    match res.exit {
        Exit::Code(0) => {
            let Ok(bin_hash) = fsutil::sha256_file(dest) else {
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
                tree_key,
                origin: Some("local-build".to_string()),
            };
            if let Err(e) = write_meta(meta_path, &meta) {
                return Outcome::new(Kind::Failed, e);
            }
            ctx.say(format!("ビルド完了: {}", dest.display()));
            let mut out = Outcome::new(
                Kind::Ok,
                format!("Go Provider v{PROVIDER_VERSION} をローカル mirror へビルド配置した"),
            );
            if let Some((tag, fetch)) = fallback {
                let reason = match fetch {
                    Fetch::NotFound => format!("Release ({tag}) が無い (HTTP 404)"),
                    Fetch::Failed(why) => format!("Release ({tag}) を取得できない ({why})"),
                    Fetch::Done => String::new(),
                };
                out = out.note(format!("{reason} ためローカルの go build で配置した"));
            }
            out
        }
        Exit::TimedOut => Outcome::new(
            Kind::Failed,
            format!("Go Provider のビルドが {BUILD_SECS} 秒で返らなかった"),
        ),
        _ => Outcome::new(Kind::Failed, "Go Provider のビルドに失敗した")
            .note("上の go build の出力を確認する"),
    }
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
                let bytes = match std::fs::read(&prebuilt) {
                    Ok(b) => b,
                    Err(e) => {
                        return Outcome::new(
                            Kind::Failed,
                            format!("{PREBUILT_BIN_ENV} ({prebuilt_raw}) を読めない ({e})"),
                        );
                    }
                };
                if let Err(e) = replace_file(&bytes, &dest) {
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
                    tree_key: None,
                    origin: Some("prebuilt".to_string()),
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

    // 2. clone 内の win/tofu/provider のソースハッシュと tree-key を確認
    let src_dir = ctx.repo_path(PROVIDER_SRC_REL);
    let source_hash = match source_tree_sha256(&src_dir) {
        Ok(h) => h,
        Err(e) => {
            ctx.say(format!("!! {e}"));
            return Outcome::new(Kind::Failed, e);
        }
    };

    let local_build_only = is_local_build_forced(ctx);
    let clone_key = if local_build_only {
        None
    } else {
        Some(resolve_clone_key(ctx))
    };
    let clean_key = match &clone_key {
        Some(CloneKey::Clean(k)) => Some(k.as_str()),
        _ => None,
    };

    if let (Some(meta), Ok(bin_hash)) = (read_meta(&meta_path), fsutil::sha256_file(&dest))
        && meta.version == PROVIDER_VERSION
        && meta.binary_sha256 == bin_hash
    {
        let tree_matches = match (&meta.tree_key, clean_key) {
            (Some(mk), Some(ck)) => mk == ck,
            _ => true,
        };
        if meta.prebuilt || (meta.source_sha256 == source_hash && tree_matches) {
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
    }

    let kind = if dest.exists() {
        Kind::Fix
    } else {
        Kind::Missing
    };

    // 2-a. Release 優先取得経路 (DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1 が無く、clean な tree-key が取れるとき)
    if let Some(key) = clean_key {
        let tag = release_tag(key);
        let action = if dest.exists() {
            "更新配置"
        } else {
            "配置"
        };
        return match mode {
            Mode::Check => {
                ctx.say(format!(
                    "Go Provider v{PROVIDER_VERSION} ({tag}) を Release から取得 (無ければ go build) して{action}する (apply で): {}",
                    dest.display()
                ));
                Outcome::new(
                    kind,
                    format!(
                        "Go Provider v{PROVIDER_VERSION} ({tag}) を Release から取得して{action}する → apply で揃える"
                    ),
                )
            }
            Mode::DryRun { .. } => {
                ctx.say(format!(
                    "[dry-run] 落とす: {}",
                    release_asset_url(key, RELEASE_SHA_NAME)
                ));
                ctx.say(format!(
                    "[dry-run] 落とす: {}",
                    release_asset_url(key, RELEASE_EXE_NAME)
                ));
                if ctx.sys.which("go").is_some() {
                    ctx.say(format!(
                        "[dry-run] Release が 404 / 取得不能なら: CGO_ENABLED=0 go build -o {} . (in {})",
                        dest.display(),
                        src_dir.display()
                    ));
                } else {
                    ctx.say("[dry-run] Release が 404 / 取得不能なら止まる (go が PATH に無い)");
                }
                Outcome::new(
                    kind,
                    format!(
                        "[dry-run] Go Provider v{PROVIDER_VERSION} ({tag}) を Release から取得して{action}する"
                    ),
                )
            }
            Mode::Apply { .. } => {
                match try_install_from_release(ctx, key, &source_hash, &dest, &meta_path) {
                    ReleaseAttempt::Placed(o) => o,
                    ReleaseAttempt::HardError(o) => {
                        ctx.say(format!("!! {}", o.text));
                        o
                    }
                    ReleaseAttempt::Fallback { tag, fetch } => {
                        let why = match &fetch {
                            Fetch::NotFound => "HTTP 404".to_string(),
                            Fetch::Failed(e) => e.clone(),
                            Fetch::Done => String::new(),
                        };
                        ctx.say(format!(
                            "· Release ({tag}) を取得できない ({why}) ため、ローカルの go build へフォールバックします"
                        ));
                        build_local_provider(
                            ctx,
                            &src_dir,
                            &dest,
                            &meta_path,
                            source_hash,
                            Some(key.to_string()),
                            Some((&tag, &fetch)),
                        )
                    }
                }
            }
        };
    }

    // 3. ローカル go build 経路 (DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1 / dirty worktree / git 不在)
    let action = if dest.exists() {
        "再ビルドして更新"
    } else {
        "ビルドして配置"
    };
    if matches!(clone_key, Some(CloneKey::Dirty)) {
        ctx.say(format!(
            "· {PROVIDER_SRC_REL} に commit していない変更があるため、Release を使わずローカルで go build します"
        ));
    } else if local_build_only {
        ctx.say(format!(
            "· {LOCAL_BUILD_ENV}=1 が指定されているため、Release を使わずローカルで go build します"
        ));
    }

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
            build_local_provider(ctx, &src_dir, &dest, &meta_path, source_hash, None, None)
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
    //! - `release-key-paths.txt` と `provider_key_of` / `resolve_clone_key` が `.github/scripts/tree-key.sh` と 40 字すべて一致する
    //! - `DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1` が無いとき、`win-tofu-provider-<key12>` から exe と .sha256 を取得・SHA-256 検証して配置し、
    //!   配置済みメタ一致なら再ダウンロードしない (Go 未導入の minimum PC でも成功する)
    //! - `.sha256` 不一致・不正形式のときは `go build` へ戻らず `Kind::Failed` で停止し、既存の mirror バイナリを壊さない
    //! - Pre-release が 404 または取得不能のときはローカル `go build` へフォールバックし、`go` が無い場合は分かりやすい案内を出す
    //! - `DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1` 指定時および未 commit 変更時はダウンロードを飛ばしてローカル `go build` を行う

    use super::*;
    use crate::host::{Groups, HostValues, parse};
    use crate::manifest::Roots;
    use crate::process::{Exit, RealSys, RunResult};
    use crate::testutil::{FakeSys, TempDir};

    const KEY: &str = "0123456789abcdef0123456789abcdef01234567";
    const KEY2: &str = "fedcba9876543210fedcba9876543210fedcba98";
    const APPLY: Mode = Mode::Apply { force: false };
    const DRY_RUN: Mode = Mode::DryRun { force: false };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ReleaseStub {
        Good,
        BadSha,
        CorruptShaFile,
        NotFound,
        NetworkError,
    }

    struct ProviderWorld {
        t: TempDir,
    }

    impl ProviderWorld {
        fn new() -> Self {
            let t = TempDir::new("tofu-provider-release");
            t.write("tofu/main.tf", "# stub\n");
            t.write(
                "repo/win/tofu/provider/release-key-paths.txt",
                "# paths\nwin/tofu/provider\n",
            );
            t.write(
                "repo/win/tofu/provider/go.mod",
                "module example.com/windotfiles\n\ngo 1.27.0\n",
            );
            t.write(
                "repo/win/tofu/provider/main.go",
                "package main\nfunc main() {}\n",
            );
            ProviderWorld { t }
        }

        fn repo(&self) -> PathBuf {
            self.t.path().join("repo")
        }

        fn roots(&self) -> Roots {
            Roots::from_home(&self.t.path().join("home"))
        }

        fn dest(&self) -> PathBuf {
            provider_binary_path(&self.roots())
        }

        fn step(&self) -> TofuProvider {
            TofuProvider {
                tofu_dir: Some(self.t.path().join("tofu")),
                explicit_selected: false,
            }
        }

        fn run(&self, mode: Mode, sys: &FakeSys) -> (Outcome, String) {
            let mut out = Vec::new();
            let outcomes = {
                let mut ctx = Ctx {
                    repo: self.repo(),
                    roots: self.roots(),
                    state_dir: self.t.path().join("state"),
                    host: parse(
                        "group = \"minimum\"\n",
                        Path::new("h.toml"),
                        Groups::embedded().unwrap(),
                    )
                    .unwrap(),
                    sys,
                    out: &mut out,
                };
                self.step().run(&mut ctx, mode)
            };
            assert_eq!(outcomes.len(), 1, "{outcomes:?}");
            (
                outcomes.into_iter().next().unwrap(),
                String::from_utf8(out).unwrap(),
            )
        }

        fn make_sys(
            &self,
            stub: ReleaseStub,
            key: &'static str,
            dirty: bool,
            has_go: bool,
        ) -> FakeSys {
            let mut sys = FakeSys::new(move |c| {
                let args = c.args_lossy();
                let ok = |output: Vec<String>| RunResult {
                    exit: Exit::Code(0),
                    output,
                };
                if c.program == Path::new("git") {
                    if args.iter().any(|a| a == "rev-parse") {
                        assert_eq!(args.last().unwrap(), "HEAD:win/tofu/provider");
                        return ok(vec![key.to_string()]);
                    }
                    if args.iter().any(|a| a == "status") {
                        assert_eq!(args.last().unwrap(), "win/tofu/provider");
                        return ok(if dirty {
                            vec![" M win/tofu/provider/main.go".to_string()]
                        } else {
                            Vec::new()
                        });
                    }
                }
                if let Some(exe_out) = c.env_value(EXE_OUT_ENV) {
                    let sha_out = c.env_value(SHA_OUT_ENV).unwrap();
                    match stub {
                        ReleaseStub::NotFound => {
                            return RunResult {
                                exit: Exit::Code(1),
                                output: vec![
                                    "status=404".to_string(),
                                    "error=404 Not Found".to_string(),
                                ],
                            };
                        }
                        ReleaseStub::NetworkError => {
                            return RunResult {
                                exit: Exit::Code(1),
                                output: vec![
                                    "status=0".to_string(),
                                    "error=The remote name could not be resolved".to_string(),
                                ],
                            };
                        }
                        ReleaseStub::Good | ReleaseStub::BadSha | ReleaseStub::CorruptShaFile => {
                            let exe_bytes = format!("release-provider-bin-key={key}");
                            let sha_text = match stub {
                                ReleaseStub::Good => format!(
                                    "{}  {RELEASE_EXE_NAME}\n",
                                    fsutil::sha256_bytes(exe_bytes.as_bytes())
                                ),
                                ReleaseStub::BadSha => format!(
                                    "{}  {RELEASE_EXE_NAME}\n",
                                    fsutil::sha256_bytes(b"different-binary")
                                ),
                                ReleaseStub::CorruptShaFile => {
                                    "<html>invalid sha256</html>\n".to_string()
                                }
                                _ => unreachable!(),
                            };
                            std::fs::write(sha_out, sha_text).unwrap();
                            std::fs::write(exe_out, exe_bytes).unwrap();
                            return ok(Vec::new());
                        }
                    }
                }
                if c.program == Path::new("go") {
                    assert_eq!(args.first().map(String::as_str), Some("build"));
                    assert_eq!(c.env_value("CGO_ENABLED").as_deref(), Some("0"));
                    let out_idx = args.iter().position(|a| a == "-o").unwrap();
                    let out_path = PathBuf::from(&args[out_idx + 1]);
                    std::fs::create_dir_all(out_path.parent().unwrap()).unwrap();
                    std::fs::write(&out_path, b"local-go-built-provider").unwrap();
                    return ok(Vec::new());
                }
                panic!("予期しないコマンド呼び出し: {:?} {args:?}", c.program);
            })
            .with_program("git", "git")
            .with_program("pwsh", "pwsh");
            if has_go {
                sys = sys.with_program("go", "go");
            }
            sys
        }
    }

    fn download_calls(sys: &FakeSys) -> Vec<CommandSpec> {
        sys.calls()
            .into_iter()
            .filter(|c| c.env_value(EXE_URL_ENV).is_some())
            .collect()
    }

    fn go_build_calls(sys: &FakeSys) -> Vec<CommandSpec> {
        sys.calls()
            .into_iter()
            .filter(|c| c.program == Path::new("go"))
            .collect()
    }

    #[test]
    fn waits_with_info_when_main_tf_missing() {
        let t = TempDir::new("tofu-provider-missing");
        let sys = FakeSys::new(|_| unreachable!());
        let step = TofuProvider {
            tofu_dir: Some(t.path().join("no-such-tofu")),
            explicit_selected: false,
        };
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        assert_eq!(step.run(&mut ctx, Mode::Check)[0].kind, Kind::Info);
    }

    #[test]
    fn release_tag_url_and_ascii_download_script() {
        assert_eq!(release_tag(KEY), "win-tofu-provider-0123456789ab");
        assert_eq!(
            release_asset_url(KEY, RELEASE_EXE_NAME),
            "https://github.com/pollenjp/dotfiles/releases/download/win-tofu-provider-0123456789ab/terraform-provider-windotfiles.exe"
        );
        assert_eq!(
            release_asset_url(KEY, RELEASE_SHA_NAME),
            "https://github.com/pollenjp/dotfiles/releases/download/win-tofu-provider-0123456789ab/terraform-provider-windotfiles.exe.sha256"
        );
        assert!(DOWNLOAD_SCRIPT.is_ascii());
    }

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

        let sys = FakeSys::new(|_| unreachable!("prebuilt 経路は外部コマンドを呼ばない"))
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

    /// `.github/scripts/tree-key.sh` と `read_key_paths` + `resolve_clone_key` / `provider_key_of` が
    /// 単一パス・複数パス・実リポジトリのいずれでも 40 字完全一致する。
    #[test]
    fn tree_key_matches_tree_key_sh() {
        if !crate::hooks::parity::available() {
            return;
        }
        let script = crate::hooks::parity::repo_file(".github/scripts/tree-key.sh");

        // 1. 実リポジトリの win/tofu/provider/release-key-paths.txt で一致確認
        let real_repo = crate::hooks::parity::repo_file("");
        let real_paths = read_key_paths(&real_repo);
        assert_eq!(real_paths, vec!["win/tofu/provider".to_string()]);
        let sh_real = std::process::Command::new("bash")
            .arg(&script)
            .arg("--repo")
            .arg(&real_repo)
            .arg("--paths-file")
            .arg(PROVIDER_KEY_PATHS_REL)
            .output()
            .unwrap();
        assert!(
            sh_real.status.success(),
            "{}",
            String::from_utf8_lossy(&sh_real.stderr)
        );
        let want_real = String::from_utf8(sh_real.stdout)
            .unwrap()
            .trim()
            .to_string();
        let pairs: Vec<(&str, String)> = real_paths
            .iter()
            .map(|p| {
                let o = std::process::Command::new("git")
                    .arg("-C")
                    .arg(&real_repo)
                    .arg("rev-parse")
                    .arg(format!("HEAD:{p}"))
                    .output()
                    .unwrap();
                (
                    p.as_str(),
                    String::from_utf8(o.stdout).unwrap().trim().to_string(),
                )
            })
            .collect();
        let refs: Vec<(&str, &str)> = pairs.iter().map(|(p, h)| (*p, h.as_str())).collect();
        assert_eq!(provider_key_of(&refs), want_real);

        // 2. 一時 git リポジトリ (単一パスおよび複数パス) で resolve_clone_key と tree-key.sh を突き合わせる
        for paths_body in [
            "# single path\nwin/tofu/provider\n",
            "# multi path\nwin/tofu/provider\nshared/go.mod\n",
        ] {
            let t = TempDir::new("tofu-provider-tree-key");
            let repo = t.path().join("repo");
            t.write("repo/win/tofu/provider/release-key-paths.txt", paths_body);
            t.write("repo/win/tofu/provider/go.mod", "module example.com/p\n");
            t.write("repo/win/tofu/provider/main.go", "package main\n");
            t.write("repo/shared/go.mod", "module example.com/shared\n");

            for args in [
                &["init", "--quiet", "--initial-branch=main"][..],
                &["add", "--all"][..],
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@example.invalid",
                    "commit",
                    "--quiet",
                    "-m",
                    "init",
                ][..],
            ] {
                let st = std::process::Command::new("git")
                    .arg("-C")
                    .arg(&repo)
                    .args(args)
                    .status()
                    .unwrap();
                assert!(st.success());
            }

            let sh_out = std::process::Command::new("bash")
                .arg(&script)
                .arg("--repo")
                .arg(&repo)
                .arg("--paths-file")
                .arg(PROVIDER_KEY_PATHS_REL)
                .output()
                .unwrap();
            assert!(
                sh_out.status.success(),
                "{}",
                String::from_utf8_lossy(&sh_out.stderr)
            );
            let want = String::from_utf8(sh_out.stdout).unwrap().trim().to_string();

            let mut out = Vec::new();
            let ctx = Ctx {
                repo,
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &RealSys,
                out: &mut out,
            };
            assert_eq!(resolve_clone_key(&ctx), CloneKey::Clean(want));
        }
    }

    #[test]
    fn downloads_from_prerelease_verifies_sha256_and_caches_without_go() {
        let w = ProviderWorld::new();
        let sys = w.make_sys(ReleaseStub::Good, KEY, false, false);

        let (o, out) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Missing, "{o:?}\n{out}");
        assert!(o.text.contains("win-tofu-provider-0123456789ab"), "{o:?}");
        assert!(download_calls(&sys).is_empty());

        let (o, out) = w.run(DRY_RUN, &sys);
        assert_eq!(o.kind, Kind::Missing, "{o:?}\n{out}");
        assert!(
            out.contains(&release_asset_url(KEY, RELEASE_EXE_NAME)),
            "{out}"
        );
        assert!(download_calls(&sys).is_empty());

        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        let dl = download_calls(&sys);
        assert_eq!(dl.len(), 1);
        assert_eq!(
            dl[0].env_value(EXE_URL_ENV).as_deref(),
            Some(release_asset_url(KEY, RELEASE_EXE_NAME).as_str())
        );
        assert_eq!(
            dl[0].env_value(SHA_URL_ENV).as_deref(),
            Some(release_asset_url(KEY, RELEASE_SHA_NAME).as_str())
        );
        assert!(go_build_calls(&sys).is_empty());
        assert_eq!(
            std::fs::read_to_string(w.dest()).unwrap(),
            format!("release-provider-bin-key={KEY}")
        );

        // 2 回目の Check / Apply はメタ一致により再ダウンロードせず即 Ok
        let sys_cached = w.make_sys(ReleaseStub::Good, KEY, false, false);
        for mode in [Mode::Check, APPLY] {
            let (o, _) = w.run(mode, &sys_cached);
            assert_eq!(o.kind, Kind::Ok, "{mode:?}: {o:?}");
        }
        assert!(download_calls(&sys_cached).is_empty());
        assert!(go_build_calls(&sys_cached).is_empty());

        // tree-key (およびソース) が更新されたら Fix になり新しい key の Release を取りに行く
        w.t.write(
            "repo/win/tofu/provider/main.go",
            "package main\nfunc main() { /* v2 */ }\n",
        );
        let sys_v2 = w.make_sys(ReleaseStub::Good, KEY2, false, false);
        assert_eq!(w.run(Mode::Check, &sys_v2).0.kind, Kind::Fix);
        assert_eq!(w.run(APPLY, &sys_v2).0.kind, Kind::Ok);
        assert_eq!(download_calls(&sys_v2).len(), 1);
        assert_eq!(
            std::fs::read_to_string(w.dest()).unwrap(),
            format!("release-provider-bin-key={KEY2}")
        );
    }

    #[test]
    fn rejects_sha256_mismatch_or_corrupt_sha_without_falling_back_to_go() {
        for stub in [ReleaseStub::BadSha, ReleaseStub::CorruptShaFile] {
            let w = ProviderWorld::new();
            std::fs::create_dir_all(w.dest().parent().unwrap()).unwrap();
            std::fs::write(w.dest(), b"existing-safe-provider").unwrap();

            // go が PATH にあっても、SHA-256 検証失敗時は差し替えを隠さないよう go build へ戻らない
            let sys = w.make_sys(stub, KEY, false, true);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Failed, "{stub:?}: {o:?}\n{out}");
            assert!(
                go_build_calls(&sys).is_empty(),
                "{stub:?}: SHA-256 失敗時に go build へフォールバックしてはならない"
            );
            assert_eq!(
                std::fs::read(w.dest()).unwrap(),
                b"existing-safe-provider",
                "{stub:?}: 既存の mirror バイナリを保護する"
            );
        }
    }

    #[test]
    fn falls_back_to_local_go_build_on_404_or_network_error() {
        for stub in [ReleaseStub::NotFound, ReleaseStub::NetworkError] {
            let w = ProviderWorld::new();
            let sys = w.make_sys(stub, KEY, false, true);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Ok, "{stub:?}: {o:?}\n{out}");
            assert_eq!(download_calls(&sys).len(), 1);
            assert_eq!(go_build_calls(&sys).len(), 1);
            assert_eq!(std::fs::read(w.dest()).unwrap(), b"local-go-built-provider");
            assert!(
                o.notes.iter().any(|n| n.contains("ローカルの go build")),
                "{stub:?}: {o:?}"
            );
        }
    }

    #[test]
    fn fails_with_guidance_when_release_missing_and_no_go() {
        for stub in [ReleaseStub::NotFound, ReleaseStub::NetworkError] {
            let w = ProviderWorld::new();
            let sys = w.make_sys(stub, KEY, false, false);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Failed, "{stub:?}: {o:?}\n{out}");
            assert!(
                o.text.contains("go も PATH に見つからない"),
                "{stub:?}: {o:?}"
            );
            assert!(
                o.notes.iter().any(|n| n.contains(PREBUILT_BIN_ENV)),
                "{stub:?}: {o:?}"
            );
        }
    }

    #[test]
    fn local_build_env_and_dirty_worktree_skip_download_and_use_go_build() {
        // 1. DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1
        {
            let w = ProviderWorld::new();
            let sys = w
                .make_sys(ReleaseStub::Good, KEY, false, true)
                .with_env(LOCAL_BUILD_ENV, "1");
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
            assert!(download_calls(&sys).is_empty());
            assert_eq!(go_build_calls(&sys).len(), 1);
            assert_eq!(std::fs::read(w.dest()).unwrap(), b"local-go-built-provider");
        }

        // 2. 未 commit 変更 (dirty worktree)
        {
            let w = ProviderWorld::new();
            let sys = w.make_sys(ReleaseStub::Good, KEY, true, true);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
            assert!(download_calls(&sys).is_empty());
            assert_eq!(go_build_calls(&sys).len(), 1);
            assert_eq!(std::fs::read(w.dest()).unwrap(), b"local-go-built-provider");
        }
    }
}
