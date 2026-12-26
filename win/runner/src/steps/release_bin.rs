//! Release で配布する Windows バイナリ (zip アーカイブ) の共通取得・検証・配置モジュール。
//!
//! キャッシュ (`%LOCALAPPDATA%\<cache_rel>\<key>\`) 確認 → 2 段ダウンロード
//! (第 1 段 `<tag_prefix><key12>` Pre-release、404 時は `<repo>/VERSION` から第 2 段 `v<VERSION>` 公式 Release へフォールバック) →
//! `.sha256` 検証 → zip 解凍 → 入口 exe の `--version` が名乗る `key=` の一致検証 →
//! 古いキャッシュ掃除 → `%LOCALAPPDATA%\dotfiles\bin\` への安全な配置 (`replace_file`、入口 exe は最後) → PATH 同期
//! を 1 か所にまとめる。
//!
//! 新しいバイナリ配布を増やすときは `ReleaseBinSpec` を定義して [`sync`] を呼ぶ。

use super::claude_accounts::{BIN_DIR_REL, PathState, sync_user_path};
use super::claude_files::replace_file;
use super::pjp::{channel_ok, locate_cargo, read_toml_string};
use super::ps1::{find_powershell, run_streaming};
use super::{ApplyDecision, Mode, Outcome, skip_if_all_ok};
use crate::build_info::{is_object_name, read_repo_version};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::process::{CommandSpec, Exit, RunResult};
use crate::report::Kind;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// 写しを確かめた印 (`verified`) のファイル名
pub const MARK_NAME: &str = "verified";
/// cargo build の待ちの上限
const BUILD_SECS: u64 = 1800;
/// 落とす PowerShell の待ちの上限 (中で .sha256 は 20 秒、zip は 300 秒で切る)
const DOWNLOAD_SECS: u64 = 400;
/// 解く PowerShell の待ちの上限
const EXPAND_SECS: u64 = 120;
/// git と exe の --version の待ちの上限
const QUICK_SECS: u64 = 30;
/// cargo の無いホストの check に添える文
const NO_CARGO: &str = "cargo が無い: key の Release が無ければ apply は止まる (merge の直後なら数分待つ。手元で作るなら Install-Bootstrap.ps1 -Rust で Build Tools と rustup を入れる)";
/// exe を起こせないときに添える文 (launcher の Get-DotfilesRunnerLaunchHint と同じ見方)
pub(crate) const LAUNCH_HINT: &str = "Smart App Control か App Control・AppLocker に止められたなら、Windows セキュリティ → アプリとブラウザーの制御 → スマート アプリ コントロールの設定 でオフにする (会社の PC の App Control・AppLocker は管理者に聞く。手元の cargo で作った exe も同じく止められる)。ウイルス対策に止められたなら「保護の履歴」を見る";

/// 汎用 Release バイナリ配布の仕様。
pub struct ReleaseBinSpec {
    /// 手順 ID (例: `"pjp-tools"`)
    pub id: &'static str,
    /// workspace の clone からの相対パス (`/` 区切り。例: `"nix/pkgs/pjp-tools"`)
    pub workspace_rel: &'static str,
    /// key ごとの写しの置き場 (`%LOCALAPPDATA%` からの相対。例: `"dotfiles/pjp-tools"`)
    pub cache_rel: &'static str,
    /// Release の download URL の根 (REST API は呼ばない)
    pub base_url: &'static str,
    /// 第 1 段 Pre-release タグの接頭辞 (後ろに key の頭 12 字)
    pub tag_prefix: &'static str,
    /// Release の zip アセット名
    pub zip_name: &'static str,
    /// Release の .sha256 アセット名
    pub sha_name: &'static str,
    /// 置く道具の名前一覧 (拡張子抜き)
    pub tools: &'static [&'static str],
    /// 最後に bin へ置き、`--version` で `key=` を確かめる入口ツール
    pub entry_tool: &'static str,
    /// cargo build 時に exe へ key を埋める環境変数名
    pub key_env: &'static str,
    /// ビルド用 GitHub Actions workflow のパス (案内文用)
    pub workflow_file: &'static str,
    /// 残すキャッシュ世代数 (今の key を含む)
    pub keep: usize,
    /// ダウンロード・解凍 PowerShell に渡す環境変数名とスクリプト
    pub sha_url_env: &'static str,
    pub sha_out_env: &'static str,
    pub zip_url_env: &'static str,
    pub zip_out_env: &'static str,
    pub zip_env: &'static str,
    pub dest_env: &'static str,
    pub download_script: &'static str,
    pub expand_script: &'static str,
    /// bin 書き込み失敗時の補助案内
    pub locked_hint: &'static str,
    /// PATH に足したときに添える案内
    pub new_terminal_hint: &'static str,
}

impl ReleaseBinSpec {
    /// 置く exe の名前一覧 (`tools` の順)
    pub fn exe_names(&self) -> Vec<String> {
        self.tools.iter().map(|t| exe_name(t)).collect()
    }

    /// 第 1 段 (key12 Pre-release) のタグ
    pub fn tag(&self, key: &str) -> String {
        format!("{}{}", self.tag_prefix, short(key))
    }

    /// 指定タグの Release の asset URL
    pub fn tag_asset_url(&self, release_tag: &str, name: &str) -> String {
        format!(
            "{}/{release_tag}/{name}",
            self.base_url.trim_end_matches('/')
        )
    }

    /// 第 1 段 (key12 Pre-release) の asset URL
    pub fn asset_url(&self, key: &str, name: &str) -> String {
        self.tag_asset_url(&self.tag(key), name)
    }

    /// 第 2 段 (公式 SemVer Release `v<VERSION>`) のタグ
    pub fn version_tag(version: &str) -> String {
        format!("v{version}")
    }
}

/// 道具の exe の名前 (Windows は `<名前>.exe`。ほかの OS の名前は試験のため)
pub fn exe_name(tool: &str) -> String {
    format!("{tool}{}", std::env::consts::EXE_SUFFIX)
}

/// key の頭 12 字 (出す行と tag に使う)
pub fn short(key: &str) -> String {
    key.chars().take(12).collect()
}

/// 64 字の小文字の 16 進か (sha256)
fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// .sha256 の中身 (sha256sum の形「<64 字>  <名前>」) の、1 行目の頭の 64 字の 16 進 (小文字)。無ければ None
pub fn parse_sha256(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let token = line.split_whitespace().next()?.to_ascii_lowercase();
    is_sha256(&token).then_some(token)
}

/// 写しの出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Release から落とした (第 1 段または第 2 段)
    Release,
    /// Release が無く、手元の cargo で作った
    Cargo,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Release => "release",
            Source::Cargo => "cargo",
        }
    }

    fn parse(s: &str) -> Option<Source> {
        match s {
            "release" => Some(Source::Release),
            "cargo" => Some(Source::Cargo),
            _ => None,
        }
    }
}

/// 写しを確かめた印 (`verified`)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub key: String,
    pub source: Source,
    /// exe の名前 → sha256
    pub sums: BTreeMap<String, String>,
}

impl Mark {
    /// 読む。key・出どころ・すべての exe の sha256 が揃っていなければ None (知らない行は読み飛ばす)
    pub fn parse_for(text: &str, exe_names: &[String]) -> Option<Mark> {
        let fields: BTreeMap<&str, &str> = text
            .lines()
            .filter_map(|l| l.trim().split_once('='))
            .collect();
        let key = fields.get("key").filter(|k| is_object_name(k))?.to_string();
        let source = fields.get("source").and_then(|s| Source::parse(s))?;
        let mut sums = BTreeMap::new();
        for name in exe_names {
            let sum = fields.get(name.as_str()).filter(|s| is_sha256(s))?;
            sums.insert(name.clone(), sum.to_string());
        }
        Some(Mark { key, source, sums })
    }

    /// 書く (key・出どころ・exe ごとの sha256 の行)
    pub fn render_for(&self, exe_names: &[String]) -> String {
        let mut s = format!("key={}\nsource={}\n", self.key, self.source.as_str());
        for name in exe_names {
            if let Some(sum) = self.sums.get(name) {
                s.push_str(&format!("{name}={sum}\n"));
            }
        }
        s
    }
}

/// 写しの様子。
enum Cache {
    /// 印が今の exe と合う
    Valid(Mark),
    /// 写しが無い (dir か印が無い)
    Missing,
    /// 印はあるが、今の exe と合わない・読めない (わけ)
    Stale(String),
}

/// key の写しの dir を読む (印を読み、すべての exe の sha256 を印と比べる)
fn read_cache(spec: &ReleaseBinSpec, dir: &Path, key: &str) -> Cache {
    let text = match std::fs::read_to_string(dir.join(MARK_NAME)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Cache::Missing,
        Err(e) => return Cache::Stale(format!("印が読めない: {e}")),
    };
    let Some(mark) = Mark::parse_for(&text, &spec.exe_names()) else {
        return Cache::Stale("印が読めない形".to_string());
    };
    if mark.key != key {
        return Cache::Stale(format!("印の key が {}", short(&mark.key)));
    }
    for (name, want) in &mark.sums {
        match fsutil::sha256_file(&dir.join(name)) {
            Ok(have) if have == *want => {}
            Ok(_) => return Cache::Stale(format!("{name} が印と違う")),
            Err(_) => return Cache::Stale(format!("{name} が無い")),
        }
    }
    Cache::Valid(mark)
}

/// 落とした結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fetch {
    Done,
    /// Release が無い (HTTP 404)
    NotFound,
    /// 落とせない (わけ)。404 でない HTTP の誤り・届かない・時間切れ
    Failed(String),
}

/// 落とす PowerShell の結果を読む (`status=`・`error=` の行)
pub fn classify(r: &RunResult) -> Fetch {
    if r.code() == Some(0) {
        return Fetch::Done;
    }
    let field = |k: &str| {
        r.output
            .iter()
            .find_map(|l| l.trim().strip_prefix(k).map(str::to_string))
    };
    match field("status=").and_then(|s| s.parse::<u16>().ok()) {
        Some(404) => Fetch::NotFound,
        Some(n) if n > 0 => Fetch::Failed(format!("HTTP {n}")),
        _ => Fetch::Failed(match (&r.exit, field("error=").filter(|e| !e.is_empty())) {
            (Exit::TimedOut, _) => format!("{DOWNLOAD_SECS} 秒で時間切れ"),
            (_, Some(e)) => e,
            (exit, None) => format!("{exit:?}: {}", r.output.join(" / ")),
        }),
    }
}

/// 消す古い写しの dir。今の key は消さず、ほかを新しい方 (印の時刻。印が無ければ dir の時刻) から `keep - 1` 個残す。
pub fn stale_dirs(root: &Path, current: &str, keep: usize) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut others: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            is_object_name(&name) && name != current
        })
        .map(|e| (newness(&e.path()), e.path()))
        .collect();
    others.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    others
        .into_iter()
        .skip(keep.saturating_sub(1))
        .map(|(_, p)| p)
        .collect()
}

/// 写しの新しさ (印の時刻。印が無ければ dir の時刻)
fn newness(dir: &Path) -> SystemTime {
    std::fs::metadata(dir.join(MARK_NAME))
        .or_else(|_| std::fs::metadata(dir))
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// PowerShell で `script` を流すコマンド (PSModulePath は外す)
pub(crate) fn powershell(shell: &Path, script: &str, secs: u64) -> CommandSpec {
    CommandSpec::new(shell)
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-Command")
        .arg(script)
        .env_remove("PSModulePath")
        .timeout(Duration::from_secs(secs))
}

/// 止まるわけ (締めの表の行の文と、添える行)。
struct Stop {
    why: String,
    notes: Vec<String>,
}

impl Stop {
    fn new(why: impl Into<String>) -> Stop {
        Stop {
            why: why.into(),
            notes: Vec::new(),
        }
    }

    fn note(mut self, n: impl Into<String>) -> Stop {
        self.notes.push(n.into());
        self
    }
}

/// Release の中身が合わないので使わずに止まる (cargo があっても戻らない。差し替えの印を隠さない)
fn refused(release_tag: &str, why: String) -> Stop {
    Stop::new(format!("{why}。使わずに止めた (cargo に戻らない)")).note(format!(
        "Release {release_tag} が壊れているか、差し替えられている → Release の asset を確かめる (CI の公開の job は、同じ key の Release の zip と .sha256 が合うかを見る)。置いてある bin の exe はそのまま"
    ))
}

/// Release から落とせず、cargo も無いときの理由。
enum AcquireMiss {
    NotFound,
    /// 第 1 段が 404 で、第 2 段公式 Release は別 key のため使えない (第 1 段が未公開)
    FallbackKeyMismatch {
        fallback_tag: String,
        got_key: String,
    },
    Failed(String),
}

/// Release 検証時の失敗区分。
enum ReleaseErr {
    /// 改ざん・破損・第 1 段での不一致 (cargo に戻らず即停止)
    Hard(Stop),
    /// 第 2 段公式 Release のバイナリが別 key (第 1 段が未公開。キャッシュ掃除して未公開経路へ)
    FallbackKeyMismatch {
        fallback_tag: String,
        got_key: String,
    },
}

/// Release から落とせず、cargo も無いときの止まるわけと直し方
fn unavailable(ctx: &Ctx, spec: &ReleaseBinSpec, key: &str, miss: &AcquireMiss) -> Stop {
    if let AcquireMiss::Failed(why) = miss {
        return Stop::new(format!(
            "key {} の Release を落とせず ({why})、cargo も無いので置けない",
            short(key)
        ))
        .note("github.com に届くか (ネットワーク・プロキシ) を確かめて dotfiles apply を打ち直す")
        .note("手元で作るなら Install-Bootstrap.ps1 -Rust で Build Tools と rustup を入れる");
    }
    let headline = match miss {
        AcquireMiss::FallbackKeyMismatch {
            fallback_tag,
            got_key,
        } => {
            let shown = if got_key.is_empty() {
                "無い".to_string()
            } else {
                short(got_key)
            };
            format!(
                "key {} の Release ({}) が未公開 (公式 Release {} は別 key {} のため使えない) で、cargo も無いので置けない",
                short(key),
                spec.tag(key),
                fallback_tag,
                shown
            )
        }
        _ => format!(
            "key {} の Release ({}) が無く (HTTP 404)、cargo も無いので置けない",
            short(key),
            spec.tag(key)
        ),
    };
    Stop::new(headline)
        .note(format!(
            "merge の直後なら、CI ({}) が exe を作り終えるまで数分待って dotfiles apply を打ち直す",
            spec.workflow_file
        ))
        .note(format!(
            "clone が main より先 ({} を変えた commit が手元にある) なら、main に戻す (git -C '{}' switch main) か merge まで待つ。手元で作るなら Install-Bootstrap.ps1 -Rust で Build Tools と rustup を入れる",
            spec.workspace_rel,
            super::ps1::ps_quote(&ctx.repo.to_string_lossy())
        ))
        .note("clone が古ければ dotfiles --self-update apply で進める (古い key の Release は 30 日で消える)")
}

/// 置き場所 (workspace・写しの根・bin)。
struct Places {
    ws: PathBuf,
    root: PathBuf,
    bin: PathBuf,
}

/// bin の exe の様子 (行の文の頭・種類・添える行)。
struct State {
    text: String,
    kind: Kind,
    notes: Vec<String>,
}

/// 止まったときの行
fn failed(ctx: &mut Ctx, label: &str, stop: Stop) -> Outcome {
    ctx.say(format!("!! {}", stop.why));
    let mut o = Outcome::new(Kind::Failed, format!("{label}: {}", stop.why));
    for n in stop.notes {
        o = o.note(n);
    }
    o
}

/// 2 フェーズ `apply` 向けのスキップ判断。
/// - `Check` が `Kind::Info` (workspace に未 commit の変更がある `worktree` 経路) のときは `Apply` で `cargo build` を行うため `Run`
/// - `Check` が全 `Kind::Ok` でも、キャッシュ配下の key ディレクトリ数が `spec.keep` を超えていれば古い世代の掃除 (`prune`) が走るため `Run`
pub fn apply_decision(
    ctx: &Ctx,
    spec: &ReleaseBinSpec,
    check_outcomes: &[Outcome],
) -> ApplyDecision {
    if skip_if_all_ok(check_outcomes) == ApplyDecision::Run {
        return ApplyDecision::Run;
    }
    let root = join_segments(&ctx.roots.local_app_data, spec.cache_rel);
    if count_key_dirs(&root) > spec.keep {
        return ApplyDecision::Run;
    }
    ApplyDecision::Skip
}

/// `root` 配下にある key 形式 (40 桁 hex 等 `is_object_name`) のサブディレクトリ数。
fn count_key_dirs(root: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| is_object_name(&e.file_name().to_string_lossy()))
        .count()
}

/// 共通バイナリ配布手順の本体。
pub fn sync(ctx: &mut Ctx, mode: Mode, spec: &ReleaseBinSpec) -> Outcome {
    let places = Places {
        ws: ctx.repo_path(spec.workspace_rel),
        root: join_segments(&ctx.roots.local_app_data, spec.cache_rel),
        bin: join_segments(&ctx.roots.local_app_data, BIN_DIR_REL),
    };
    ctx.say(format!("==> {}", places.bin.display()));
    if !places.ws.join("Cargo.toml").is_file() {
        return failed(
            ctx,
            spec.id,
            Stop::new(format!(
                "workspace が無い ({}。dotfiles の clone を進める: dotfiles --self-update apply)",
                places.ws.display()
            )),
        );
    }
    let (key, dirty) = match read_clone(ctx, spec) {
        Ok(v) => v,
        Err(stop) => return failed(ctx, spec.id, stop),
    };
    let cargo = locate_cargo(ctx);
    let (label, state) = if dirty {
        (
            format!("{} (手元の変更)", spec.id),
            worktree(ctx, mode, spec, cargo.as_deref(), &places),
        )
    } else {
        (
            format!("{} {}", spec.id, short(&key)),
            keyed(ctx, mode, spec, cargo.as_deref(), &key, &places),
        )
    };
    match state {
        Ok(state) => finish(ctx, mode, spec, &label, state, &places.bin),
        Err(stop) => failed(ctx, &label, stop),
    }
}

/// clone の HEAD の workspace の key と、workspace に commit していない変更があるか
fn read_clone(ctx: &Ctx, spec: &ReleaseBinSpec) -> Result<(String, bool), Stop> {
    let shown = ctx.repo.display().to_string();
    let ws_rel = spec.workspace_rel;
    let Some(git) = ctx.sys.which("git") else {
        return Err(Stop::new(format!(
            "git が見つからない (clone ({shown}) の {ws_rel} の key を読めない。git は bootstrap が入れる)"
        )));
    };
    let rev = format!("HEAD:{ws_rel}");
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
        return Err(Stop::new(format!(
            "clone ({shown}) の HEAD の {ws_rel} を読めない (git -C '{shown}' rev-parse HEAD:{ws_rel}。{:?}。{got})",
            r.exit
        )));
    }
    if let Some(cache) = ctx.sys.cache() {
        let dirty = cache
            .git_status_dirty(ctx.sys, &git, &ctx.repo, ws_rel)
            .map_err(Stop::new)?;
        return Ok((got, dirty));
    }
    let r = ctx.sys.run(
        &CommandSpec::new(&git)
            .arg("--no-optional-locks")
            .arg("-C")
            .arg(ctx.repo.as_os_str())
            .arg("status")
            .arg("--porcelain")
            .arg("--untracked-files=normal")
            .arg("--")
            .arg(ws_rel)
            .timeout(Duration::from_secs(QUICK_SECS)),
        &mut |_| {},
    );
    if r.code() != Some(0) {
        return Err(Stop::new(format!(
            "{ws_rel} に commit していない変更があるかを確かめられない (git status。{:?}: {})",
            r.exit,
            r.output.join(" / ")
        )));
    }
    Ok((got, r.output.iter().any(|l| !l.trim().is_empty())))
}

/// workspace の rust-toolchain.toml の channel
fn read_channel(spec: &ReleaseBinSpec, ws: &Path) -> Result<String, Stop> {
    let toolchain = ws.join("rust-toolchain.toml");
    let channel = read_toml_string(&toolchain, "toolchain", "channel").unwrap_or_default();
    if channel_ok(&channel) {
        Ok(channel)
    } else {
        Err(Stop::new(format!(
            "{} の rust-toolchain.toml の [toolchain] の channel を読めない ({})",
            spec.workspace_rel,
            toolchain.display()
        )))
    }
}

/// 打つ cargo の行 (出す字)
fn cargo_line(spec: &ReleaseBinSpec, ws: &Path, channel: &str, key: Option<&str>) -> String {
    let key = match key {
        Some(k) => format!("{}={k}", spec.key_env),
        None => format!("{} は外す", spec.key_env),
    };
    format!(
        "cargo build --release --locked --manifest-path {} --target-dir {} (cwd は workspace、RUSTUP_TOOLCHAIN={channel}・{key})",
        ws.join("Cargo.toml").display(),
        ws.join("target").display()
    )
}

/// workspace で cargo build を打ち、作った exe の dir (`target\release`) を返す。
fn build(
    ctx: &mut Ctx,
    spec: &ReleaseBinSpec,
    cargo: &Path,
    ws: &Path,
    channel: &str,
    key: Option<&str>,
) -> Result<PathBuf, Stop> {
    let target = ws.join("target");
    ctx.say(format!("+ {}", cargo_line(spec, ws, channel, key)));
    let cmd = CommandSpec::new(cargo)
        .arg("build")
        .arg("--release")
        .arg("--locked")
        .arg("--manifest-path")
        .arg(ws.join("Cargo.toml").as_os_str())
        .arg("--target-dir")
        .arg(target.as_os_str())
        .current_dir(ws)
        .env("RUSTUP_TOOLCHAIN", channel)
        .timeout(Duration::from_secs(BUILD_SECS));
    let cmd = match key {
        Some(k) => cmd.env(spec.key_env, k),
        None => cmd.env_remove(spec.key_env),
    };
    let r = run_streaming(ctx, &cmd);
    if r.code() != Some(0) {
        return Err(Stop::new(format!(
            "cargo build が落ちた (上の cargo の出力。{:?})",
            r.exit
        ))
        .note(format!(
            "直してから dotfiles apply --steps {} を流し直す (置いてある exe はそのまま)",
            spec.id
        )));
    }
    Ok(target.join("release"))
}

/// exe の `--version` が名乗る key (`key=` の行。無ければ空)
fn exe_key(ctx: &Ctx, exe: &Path) -> Result<String, String> {
    let r = ctx.sys.run(
        &CommandSpec::new(exe)
            .arg("--version")
            .stdout_only()
            .timeout(Duration::from_secs(QUICK_SECS)),
        &mut |_| {},
    );
    if r.code() != Some(0) {
        return Err(format!(
            "--version が {:?} で終わった: {}",
            r.exit,
            r.output.join(" / ")
        ));
    }
    Ok(r.output
        .iter()
        .find_map(|l| l.trim().strip_prefix("key=").map(|k| k.trim().to_string()))
        .unwrap_or_default())
}

/// 写しが無いときの check に添える、bin の入口 exe が名乗る key (bin に無ければ None)
fn bin_key_note(ctx: &Ctx, spec: &ReleaseBinSpec, bin: &Path, key: &str) -> Option<String> {
    let entry = spec.entry_tool;
    let exe = bin.join(exe_name(entry));
    if !exe.is_file() {
        return None;
    }
    Some(match exe_key(ctx, &exe) {
        Ok(k) if k == key => format!(
            "bin の {entry} の key は clone の key と同じ ({})",
            short(key)
        ),
        Ok(k) if k.is_empty() => format!("bin の {entry} は key を名乗らない (手元の build)"),
        Ok(k) => format!(
            "bin の {entry} の key は {} (clone の key {} と違う)",
            short(&k),
            short(key)
        ),
        Err(e) => format!("bin の {entry} の key を読めない ({e})"),
    })
}

/// bin の exe のうち、写し (`sums`) と sha256 が違うもの
fn bin_diff(
    spec: &ReleaseBinSpec,
    bin: &Path,
    sums: &BTreeMap<String, String>,
) -> Vec<(String, bool)> {
    let mut diff = Vec::new();
    for name in spec.exe_names() {
        match fsutil::sha256_file(&bin.join(&name)) {
            Ok(have) if sums.get(&name) == Some(&have) => {}
            Ok(_) => diff.push((name, true)),
            Err(_) => diff.push((name, false)),
        }
    }
    diff
}

/// 差の字 (`足す: a・b / 替える: c`)
fn diff_text(diff: &[(String, bool)]) -> String {
    let pick = |existed: bool| {
        diff.iter()
            .filter(|(_, e)| *e == existed)
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>()
            .join("・")
    };
    let mut parts = Vec::new();
    let add = pick(false);
    if !add.is_empty() {
        parts.push(format!("足す: {add}"));
    }
    let replace = pick(true);
    if !replace.is_empty() {
        parts.push(format!("替える: {replace}"));
    }
    parts.join(" / ")
}

/// 写しと bin の差の様子
fn diff_state(diff: &[(String, bool)], source: Source) -> State {
    if diff.is_empty() {
        return same(source);
    }
    let kind = if diff.iter().any(|(_, existed)| *existed) {
        Kind::Fix
    } else {
        Kind::Missing
    };
    State {
        text: format!("bin に写す ({})", diff_text(diff)),
        kind,
        notes: Vec::new(),
    }
}

/// bin が写しと同じ
fn same(source: Source) -> State {
    State {
        text: format!("写しと同じ (出どころ {})", source.as_str()),
        kind: Kind::Ok,
        notes: Vec::new(),
    }
}

/// 写す順 (入口の exe を最後に)
fn placing_order<'a>(
    spec: &ReleaseBinSpec,
    names: impl IntoIterator<Item = &'a String>,
) -> Vec<&'a String> {
    let entry = exe_name(spec.entry_tool);
    let (last, mut order): (Vec<&String>, Vec<&String>) =
        names.into_iter().partition(|n| **n == entry);
    order.extend(last);
    order
}

/// `src` の exe のうち `diff` のものを bin へ写す
fn place(
    ctx: &mut Ctx,
    spec: &ReleaseBinSpec,
    src: &Path,
    diff: &[(String, bool)],
    bin: &Path,
) -> Result<(), Stop> {
    for name in placing_order(spec, diff.iter().map(|(n, _)| n)) {
        let from = src.join(name);
        let dest = bin.join(name);
        let bytes = std::fs::read(&from)
            .map_err(|e| Stop::new(format!("{} が読めない ({e})", from.display())))?;
        replace_file(&bytes, &dest).map_err(|e| {
            Stop::new(format!("{} を書けない ({e})", dest.display())).note(spec.locked_hint)
        })?;
        ctx.say(format!("置きました: {}", dest.display()));
    }
    Ok(())
}

/// dry-run で写すファイルを、写す順 (入口が最後) に出す
fn say_copies(ctx: &mut Ctx, spec: &ReleaseBinSpec, names: &[String], bin: &Path) {
    if !names.is_empty() {
        ctx.say(format!(
            "[dry-run] 写す: {} → {}",
            join_names(spec, names),
            bin.display()
        ));
    }
}

/// 写す順に並べて「・」でつなぐ
fn join_names(spec: &ReleaseBinSpec, names: &[String]) -> String {
    placing_order(spec, names)
        .into_iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("・")
}

/// 古い key の写しを消す
fn prune(ctx: &mut Ctx, mode: Mode, stale: &[PathBuf]) {
    for dir in stale {
        match mode {
            Mode::Check => {}
            Mode::DryRun { .. } => {
                ctx.say(format!(
                    "[dry-run] 消す (古い key の写し): {}",
                    dir.display()
                ));
            }
            Mode::Apply { .. } => match std::fs::remove_dir_all(dir) {
                Ok(()) => ctx.say(format!("消しました (古い key の写し): {}", dir.display())),
                Err(e) => ctx.say(format!(
                    "!! 古い key の写しを消せない (次の apply で消す): {} ({e})",
                    dir.display()
                )),
            },
        }
    }
}

/// 手元の変更が無いとき: key の写しを使う (無ければ作る)
fn keyed(
    ctx: &mut Ctx,
    mode: Mode,
    spec: &ReleaseBinSpec,
    cargo: Option<&Path>,
    key: &str,
    places: &Places,
) -> Result<State, Stop> {
    let dir = places.root.join(key);
    let bin = &places.bin;
    ctx.say(format!(
        "key {key} (clone の HEAD の {})",
        spec.workspace_rel
    ));
    let cache = read_cache(spec, &dir, key);
    let stale = stale_dirs(&places.root, key, spec.keep);
    if let Cache::Valid(mark) = &cache {
        ctx.say(format!(
            "写し: {} (印あり。出どころ {})",
            dir.display(),
            mark.source.as_str()
        ));
        let diff = bin_diff(spec, bin, &mark.sums);
        return match mode {
            Mode::Check => {
                if !diff.is_empty() {
                    ctx.say(format!("bin に写す (apply で): {}", diff_text(&diff)));
                }
                Ok(diff_state(&diff, mark.source))
            }
            Mode::DryRun { .. } => {
                let names: Vec<String> = diff.iter().map(|(n, _)| n.clone()).collect();
                say_copies(ctx, spec, &names, bin);
                prune(ctx, mode, &stale);
                Ok(diff_state(&diff, mark.source))
            }
            Mode::Apply { .. } => {
                place(ctx, spec, &dir, &diff, bin)?;
                prune(ctx, mode, &stale);
                if diff.is_empty() {
                    Ok(same(mark.source))
                } else {
                    Ok(State {
                        text: format!("写しから置いた ({})", diff_text(&diff)),
                        kind: Kind::Ok,
                        notes: Vec::new(),
                    })
                }
            }
        };
    }
    let (kind, what) = match &cache {
        Cache::Stale(why) => (Kind::Fix, format!("写しが印と合わない ({why})")),
        _ => (Kind::Missing, "写しが無い".to_string()),
    };
    let mut notes = Vec::new();
    match mode {
        Mode::Check => {
            ctx.say(format!(
                "{what} → Release から落として置く (apply で): {}",
                dir.display()
            ));
            notes.extend(bin_key_note(ctx, spec, bin, key));
            if cargo.is_none() {
                notes.push(NO_CARGO.to_string());
            }
            Ok(State {
                text: format!("{what} → Release から落として置く"),
                kind,
                notes,
            })
        }
        Mode::DryRun { .. } => {
            for name in [spec.sha_name, spec.zip_name] {
                ctx.say(format!("[dry-run] 落とす: {}", spec.asset_url(key, name)));
            }
            if let Some(ver) = read_repo_version(&ctx.repo) {
                let vtag = ReleaseBinSpec::version_tag(&ver);
                ctx.say(format!(
                    "[dry-run] 404 なら公式 Release {vtag} へフォールバック: {}",
                    spec.tag_asset_url(&vtag, spec.zip_name)
                ));
            }
            ctx.say(format!(
                "[dry-run] sha256 を確かめて解く: {}",
                dir.display()
            ));
            if cargo.is_some() {
                let channel = read_channel(spec, &places.ws).unwrap_or_else(|_| "?".to_string());
                ctx.say(format!(
                    "[dry-run] Release が無ければ: {}",
                    cargo_line(spec, &places.ws, &channel, Some(key))
                ));
            } else {
                ctx.say("[dry-run] Release が無ければ止まる (cargo が無い)");
            }
            say_copies(ctx, spec, &spec.exe_names(), bin);
            prune(ctx, mode, &stale);
            Ok(State {
                text: format!("{what} → Release から落として置く"),
                kind,
                notes,
            })
        }
        Mode::Apply { .. } => {
            if let Cache::Stale(why) = &cache {
                ctx.say(format!("!! 写しが印と合わない ({why}) → 落とし直す"));
            }
            let (mark, fallback) = match acquire(ctx, spec, key, &dir, &places.ws, cargo) {
                Ok(v) => v,
                Err(stop) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    return Err(stop);
                }
            };
            let diff = bin_diff(spec, bin, &mark.sums);
            place(ctx, spec, &dir, &diff, bin)?;
            prune(ctx, mode, &stale);
            let how = match mark.source {
                Source::Release => "Release から落として",
                Source::Cargo => "cargo で作って",
            };
            let text = if diff.is_empty() {
                format!("{how}写しを作った (bin と同じ)")
            } else {
                format!("{how}置いた ({})", diff_text(&diff))
            };
            notes.extend(fallback);
            Ok(State {
                text,
                kind: Kind::Ok,
                notes,
            })
        }
    }
}

/// 落とした zip と .sha256 を、成否によらず消す
struct Downloads<'a> {
    dir: PathBuf,
    zip_name: &'a str,
    sha_name: &'a str,
}

impl Drop for Downloads<'_> {
    fn drop(&mut self) {
        for name in [self.zip_name, self.sha_name] {
            let _ = std::fs::remove_file(self.dir.join(name));
        }
    }
}

/// 指定タグの Release からダウンロードする。
fn fetch_tag(
    ctx: &mut Ctx,
    spec: &ReleaseBinSpec,
    shell: &Path,
    release_tag: &str,
    dir: &Path,
) -> Fetch {
    for name in [spec.sha_name, spec.zip_name] {
        ctx.say(format!(
            "+ 落とす: {}",
            spec.tag_asset_url(release_tag, name)
        ));
    }
    let cmd = powershell(shell, spec.download_script, DOWNLOAD_SECS)
        .env(
            spec.sha_url_env,
            spec.tag_asset_url(release_tag, spec.sha_name),
        )
        .env(spec.sha_out_env, dir.join(spec.sha_name))
        .env(
            spec.zip_url_env,
            spec.tag_asset_url(release_tag, spec.zip_name),
        )
        .env(spec.zip_out_env, dir.join(spec.zip_name));
    classify(&ctx.sys.run(&cmd, &mut |_| {}))
}

/// 写しを作る:
///   1. 第 1 段 (`<tag_prefix><key12>`) からダウンロード → 検証
///   2. 第 1 段が 404 で `<repo>/VERSION` が読めるときは第 2 段 (`v<VERSION>`) へフォールバック → 検証
///      (第 2 段で `.sha256` 不一致・zip 破損は改ざん/破損として即停止。key 不一致のみ第 1 段未公開としてキャッシュ掃除のうえ cargo 経路または未公開案内へ回す)
///   3. Release が無い・届かない・未公開のときは cargo があればビルド (第 1 段の sha256/key 不一致および第 2 段の sha256 不一致時は cargo に戻らず停止)
fn acquire(
    ctx: &mut Ctx,
    spec: &ReleaseBinSpec,
    key: &str,
    dir: &Path,
    ws: &Path,
    cargo: Option<&Path>,
) -> Result<(Mark, Option<String>), Stop> {
    let _ = std::fs::remove_file(dir.join(MARK_NAME));
    std::fs::create_dir_all(dir)
        .map_err(|e| Stop::new(format!("写しの置き場を作れない: {} ({e})", dir.display())))?;
    let miss = match find_powershell(ctx) {
        None => AcquireMiss::Failed("PowerShell が見つからない (pwsh・powershell)".to_string()),
        Some(shell) => {
            let _cleanup = Downloads {
                dir: dir.to_path_buf(),
                zip_name: spec.zip_name,
                sha_name: spec.sha_name,
            };
            let primary_tag = spec.tag(key);
            match fetch_tag(ctx, spec, &shell, &primary_tag, dir) {
                Fetch::Done => {
                    return match from_release(ctx, spec, &shell, key, &primary_tag, dir, false) {
                        Ok(m) => Ok((m, None)),
                        Err(ReleaseErr::Hard(stop)) => Err(stop),
                        Err(ReleaseErr::FallbackKeyMismatch { .. }) => unreachable!(),
                    };
                }
                Fetch::NotFound => {
                    if let Some(ver) = read_repo_version(&ctx.repo) {
                        let fallback_tag = ReleaseBinSpec::version_tag(&ver);
                        ctx.say(format!(
                            "· {primary_tag} が無い (HTTP 404) ので、公式 Release {fallback_tag} へフォールバックする"
                        ));
                        match fetch_tag(ctx, spec, &shell, &fallback_tag, dir) {
                            Fetch::Done => {
                                match from_release(ctx, spec, &shell, key, &fallback_tag, dir, true)
                                {
                                    Ok(m) => return Ok((m, None)),
                                    Err(ReleaseErr::Hard(stop)) => return Err(stop),
                                    Err(ReleaseErr::FallbackKeyMismatch {
                                        fallback_tag,
                                        got_key,
                                    }) => {
                                        // 落とした不整合ファイルをキャッシュから確実に消去する
                                        let _ = std::fs::remove_dir_all(dir);
                                        AcquireMiss::FallbackKeyMismatch {
                                            fallback_tag,
                                            got_key,
                                        }
                                    }
                                }
                            }
                            Fetch::NotFound => AcquireMiss::NotFound,
                            Fetch::Failed(why) => AcquireMiss::Failed(why),
                        }
                    } else {
                        AcquireMiss::NotFound
                    }
                }
                Fetch::Failed(why) => AcquireMiss::Failed(why),
            }
        }
    };
    let reason = match &miss {
        AcquireMiss::Failed(why) => format!("Release を落とせない ({why})"),
        AcquireMiss::FallbackKeyMismatch {
            fallback_tag,
            got_key,
        } => {
            let shown = if got_key.is_empty() {
                "無い".to_string()
            } else {
                short(got_key)
            };
            format!(
                "Release ({}) が未公開 (公式 Release {} は別 key {} のため使えない)",
                spec.tag(key),
                fallback_tag,
                shown
            )
        }
        AcquireMiss::NotFound => format!("Release ({}) が無い (HTTP 404)", spec.tag(key)),
    };
    let Some(cargo) = cargo else {
        return Err(unavailable(ctx, spec, key, &miss));
    };
    ctx.say(format!(
        "· key {} の {reason} ので、cargo で作る",
        short(key)
    ));
    std::fs::create_dir_all(dir)
        .map_err(|e| Stop::new(format!("写しの置き場を作れない: {} ({e})", dir.display())))?;
    let channel = read_channel(spec, ws)?;
    let out = build(ctx, spec, cargo, ws, &channel, Some(key))?;
    for name in spec.exe_names() {
        std::fs::copy(out.join(&name), dir.join(&name)).map_err(|e| {
            Stop::new(format!(
                "作った {} を写しに入れられない ({e})",
                out.join(&name).display()
            ))
        })?;
    }
    let mark = match verify(ctx, spec, key, &spec.tag(key), dir, Source::Cargo, false) {
        Ok(m) => m,
        Err(ReleaseErr::Hard(stop)) => return Err(stop),
        Err(ReleaseErr::FallbackKeyMismatch { .. }) => unreachable!(),
    };
    Ok((
        mark,
        Some(format!(
            "key {} の {reason} ので、cargo で作った",
            short(key)
        )),
    ))
}

/// 落とした zip の sha256 を .sha256 と比べ、合えば写しの dir に解いて確かめる
fn from_release(
    ctx: &mut Ctx,
    spec: &ReleaseBinSpec,
    shell: &Path,
    key: &str,
    release_tag: &str,
    dir: &Path,
    is_fallback: bool,
) -> Result<Mark, ReleaseErr> {
    let expected = std::fs::read_to_string(dir.join(spec.sha_name))
        .ok()
        .and_then(|t| parse_sha256(&t))
        .ok_or_else(|| {
            ReleaseErr::Hard(refused(
                release_tag,
                format!(
                    "Release の {} が読めない (sha256sum の形でない)",
                    spec.sha_name
                ),
            ))
        })?;
    let zip = dir.join(spec.zip_name);
    let actual = fsutil::sha256_file(&zip).map_err(|e| {
        ReleaseErr::Hard(refused(
            release_tag,
            format!("落とした {} が読めない ({e})", spec.zip_name),
        ))
    })?;
    if actual != expected {
        return Err(ReleaseErr::Hard(refused(
            release_tag,
            format!(
                "落とした zip の sha256 ({actual}) が Release の {} の値 ({expected}) と合わない",
                spec.sha_name
            ),
        )));
    }
    ctx.say(format!("sha256 が合う。解く: {}", dir.display()));
    let r = ctx.sys.run(
        &powershell(shell, spec.expand_script, EXPAND_SECS)
            .env(spec.zip_env, &zip)
            .env(spec.dest_env, dir),
        &mut |_| {},
    );
    if r.code() != Some(0) {
        let why = r
            .output
            .iter()
            .find_map(|l| l.trim().strip_prefix("error=").map(str::to_string))
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| format!("{:?}: {}", r.exit, r.output.join(" / ")));
        return Err(ReleaseErr::Hard(refused(
            release_tag,
            format!("Release の zip を解けない ({why})"),
        )));
    }
    verify(
        ctx,
        spec,
        key,
        release_tag,
        dir,
        Source::Release,
        is_fallback,
    )
}

/// 写しの dir の全 exe が揃い、入口 exe が clone の key を名乗るのを確かめて、印を書く
fn verify(
    ctx: &mut Ctx,
    spec: &ReleaseBinSpec,
    key: &str,
    release_tag: &str,
    dir: &Path,
    source: Source,
    is_fallback: bool,
) -> Result<Mark, ReleaseErr> {
    let what = match source {
        Source::Release => "Release の zip",
        Source::Cargo => "作った exe",
    };
    let fail = |why: String| match source {
        Source::Release => ReleaseErr::Hard(refused(release_tag, why)),
        Source::Cargo => ReleaseErr::Hard(Stop::new(why).note(format!(
            "{} の target を消して dotfiles apply --steps {} を流し直す",
            spec.workspace_rel, spec.id
        ))),
    };
    let mut sums = BTreeMap::new();
    for name in spec.exe_names() {
        let sum = fsutil::sha256_file(&dir.join(&name))
            .map_err(|_| fail(format!("{what} に {name} が無い")))?;
        sums.insert(name, sum);
    }
    let entry_path = dir.join(exe_name(spec.entry_tool));
    let got = exe_key(ctx, &entry_path).map_err(|e| {
        ReleaseErr::Hard(
            Stop::new(format!("{} を起こせない ({e})", entry_path.display())).note(LAUNCH_HINT),
        )
    })?;
    if got != key {
        if source == Source::Release && is_fallback {
            return Err(ReleaseErr::FallbackKeyMismatch {
                fallback_tag: release_tag.to_string(),
                got_key: got,
            });
        }
        let shown = if got.is_empty() {
            "無い".to_string()
        } else {
            short(&got)
        };
        return Err(fail(format!(
            "{what} の {} が名乗る key ({shown}) が clone の key ({}) と合わない",
            spec.entry_tool,
            short(key)
        )));
    }
    let mark = Mark {
        key: key.to_string(),
        source,
        sums,
    };
    let path = dir.join(MARK_NAME);
    fsutil::write_atomic(&path, mark.render_for(&spec.exe_names()).as_bytes()).map_err(|e| {
        ReleaseErr::Hard(Stop::new(format!("印を書けない: {} ({e})", path.display())))
    })?;
    ctx.say(format!(
        "確かめて印を付けた: {} (key {}・出どころ {})",
        dir.display(),
        short(key),
        source.as_str()
    ));
    Ok(mark)
}

/// 手元の変更があるとき: 写しを使わず・作らず、cargo で作って bin に直に置く
fn worktree(
    ctx: &mut Ctx,
    mode: Mode,
    spec: &ReleaseBinSpec,
    cargo: Option<&Path>,
    places: &Places,
) -> Result<State, Stop> {
    let ws_rel = spec.workspace_rel;
    ctx.say(format!(
        "· {ws_rel} に commit していない変更がある → key の写しを使わず、cargo で作って bin に直に置く (写しにも印にもしない)"
    ));
    let Some(cargo) = cargo else {
        return Err(Stop::new(format!(
            "{ws_rel} に commit していない変更があるが、cargo が無いので置けない (手元の変更は Release に無い)"
        ))
        .note("commit して merge した後に流し直すか、変更を退ける。手元で作るなら Install-Bootstrap.ps1 -Rust で Build Tools と rustup を入れる"));
    };
    let ws = &places.ws;
    let channel = read_channel(spec, ws)?;
    let todo = State {
        text: format!(
            "{ws_rel} に commit していない変更がある → apply で cargo で作って bin に直に置く (key の写しは使わない)"
        ),
        kind: Kind::Info,
        notes: Vec::new(),
    };
    match mode {
        Mode::Check => Ok(todo),
        Mode::DryRun { .. } => {
            ctx.say(format!(
                "[dry-run] {}",
                cargo_line(spec, ws, &channel, None)
            ));
            ctx.say(format!(
                "[dry-run] 写す: {} の {} → {}",
                ws.join("target").join("release").display(),
                join_names(spec, &spec.exe_names()),
                places.bin.display()
            ));
            Ok(todo)
        }
        Mode::Apply { .. } => {
            let out = build(ctx, spec, cargo, ws, &channel, None)?;
            let mut sums = BTreeMap::new();
            for name in spec.exe_names() {
                let path = out.join(&name);
                let sum = fsutil::sha256_file(&path).map_err(|e| {
                    Stop::new(format!("作った {} が読めない ({e})", path.display()))
                })?;
                sums.insert(name, sum);
            }
            let diff = bin_diff(spec, &places.bin, &sums);
            place(ctx, spec, &out, &diff, &places.bin)?;
            let text = if diff.is_empty() {
                "手元の変更から cargo で作った (bin と同じ)".to_string()
            } else {
                format!("手元の変更から cargo で作って置いた ({})", diff_text(&diff))
            };
            Ok(State {
                text,
                kind: Kind::Ok,
                notes: Vec::new(),
            })
        }
    }
}

/// PATH を揃えて締めの行にする
fn finish(
    ctx: &mut Ctx,
    mode: Mode,
    spec: &ReleaseBinSpec,
    label: &str,
    state: State,
    bin: &Path,
) -> Outcome {
    let State {
        text: exe_text,
        kind: exe_kind,
        mut notes,
    } = state;
    let path = sync_user_path(ctx, mode, bin);
    let path_text = match &path {
        Ok(PathState::Listed) => "入っている",
        Ok(PathState::ToAdd) => {
            notes.push(format!(
                "置き場 {} をユーザーの PATH の末尾に足す (値の型と、ほかの要素の %VAR% の書き方は変えない)",
                bin.display()
            ));
            "足す"
        }
        Ok(PathState::Added) => {
            notes.push(spec.new_terminal_hint.to_string());
            "足した"
        }
        Err(e) => {
            ctx.say(format!("!! {e}"));
            notes.push(e.clone());
            "確かめられない"
        }
    };
    let to_add = matches!(path, Ok(PathState::ToAdd));
    let needs_apply = matches!(exe_kind, Kind::Missing | Kind::Fix);
    let mut text = format!("{label}: {exe_text} / PATH: {path_text}");
    if !mode.writes() && (needs_apply || to_add) {
        text.push_str(" → dotfiles apply で揃える");
    }
    if matches!(mode, Mode::DryRun { .. }) {
        text = format!("[dry-run] {text}");
    }
    let kind = if path.is_err() {
        Kind::Failed
    } else if needs_apply {
        exe_kind
    } else if to_add {
        Kind::Missing
    } else {
        exe_kind
    };
    let mut o = Outcome::new(kind, text);
    for n in notes {
        o = o.note(n);
    }
    o
}
