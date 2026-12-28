//! pjp-tools (order 54): ハブと子の道具 (`nix/pkgs/pjp-tools` の workspace。入口 `pjp` と `pjp-hub`・`pjp-child`・`pjp-mark`・`pjp-pack`・`pjp-render`・`pjp-mq`・`pjp-agent`) の exe を、
//! clone の HEAD の workspace に合う GitHub の Release から落として `%LOCALAPPDATA%\dotfiles\bin\` に置き、置き場をユーザーの PATH に足す
//! (claude-selector と同じ置き場。win/README.md の「ハブと子の道具 (pjp-tools)」。dotfiles-private の docs/adr/124_*)。cargo の無い PC
//! (Build Tools と rustup を入れない minimum の PC) でも入る。
//!
//! - key: clone の `git rev-parse HEAD:nix/pkgs/pjp-tools` (workspace の git の tree の hash)。Release は `pjp-tools-<key の頭 12 字>`、asset は
//!   `pjp-tools-windows-x86_64.zip` (8 つの exe を root に) と `.sha256`。作るのは CI (`.github/workflows/pjp-tools-release.yml`)。`pjp --version`
//!   は埋めた key を `key=` の行で名乗る
//! - 写し: `%LOCALAPPDATA%\dotfiles\pjp-tools\<key>\` に 8 つの exe と印 `verified` (key・出どころ (release か cargo)・8 つの exe の sha256 の行)。
//!   印は写しの `pjp --version` が key を名乗るのを確かめてから付け、写しの exe を替えたら効かない (落とし直す)。新しい方 (印の時刻。印が無ければ
//!   dir の時刻) から、今の key を含めて 3 つを残す
//! - 決め方 (win/README.md の表): 印の効く写しがあれば bin に写す。無ければ Release から落とし、.sha256 と key を確かめて印を付けて写す。Release が
//!   無い (404)・届かないときは、cargo があれば workspace で `cargo build --release --locked` (`PJP_TOOLS_KEY=<key>`) で作り、無ければわけと直し方
//!   を出して止まる。sha256・key が合わない Release は、cargo があっても使わずに止まる (黙って cargo に戻らない。差し替えの印を隠さない)
//! - 手元の変更 (`git status --porcelain -- nix/pkgs/pjp-tools` が空でない): 写しを使わず・作らず、cargo で作って bin に直に置く (`PJP_TOOLS_KEY`
//!   は外す。手元の build は key を名乗らない)。cargo が無ければ止まる (手元の変更は Release に無い)
//! - bin に写す: 写しと sha256 が違う exe だけを、動いていても上書きできる `claude_files::replace_file` で。入口の `pjp` は最後に写す (ほかの
//!   7 つが置けてから入口が現れる。隣の道具の無い入口は終了コード 127 で終わり、ハブの hook の `pjp hub guard` が黙って効かなくなる)。PATH は claude-selector
//!   と同じ
//! - check は何も落とさず・作らず、写しと印・bin の一致を見る (写しが無ければ、bin の `pjp --version` の key も添える)。dry-run は打つもの
//!   (落とす URL・作る cargo・写すファイル・消す古い写し) を出す。どちらも Release があるかは見ない (ネットワークに出ない)
//!
//! 落とすのと解くのは PowerShell (`Invoke-WebRequest -UseBasicParsing`・`Expand-Archive`。launcher の `Invoke-DotfilesRunner.ps1` と同じ道具)。
//! 値は env で渡し、script は ASCII だけにする (`user_path` と同じ)。止まっても、落ちるのはこの手順の行だけ (ほかの手順は進む)。
//!
//! gate は herdrHub・privateSkills・windowsAgy・windowsClaudeCode・windowsCodex のいずれか (ハブの道具を使うホスト・agent-skills-private の道具を入口 `pjp` から起こすホスト・3 エージェントの hook が `pjp-hub.exe` を使うホスト)。

use super::release_bin::{self, ReleaseBinSpec, exe_name as bin_exe_name};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo};
use crate::context::Ctx;
use std::path::{Path, PathBuf};

/// workspace の置き場 (dotfiles の clone からの相対。`/` 区切り)
pub const WORKSPACE_REL: &str = "nix/pkgs/pjp-tools";
/// key ごとの写しの置き場 (`%LOCALAPPDATA%` からの相対)
pub const CACHE_REL: &str = "dotfiles/pjp-tools";
/// Release の download の URL の根 (REST API は呼ばない)
pub const BASE_URL: &str = "https://github.com/pollenjp/dotfiles/releases/download";
/// Release の tag の頭 (後ろに key の頭 12 字)
pub const TAG_PREFIX: &str = "pjp-tools-";
/// Release の asset (8 つの exe を root に入れた zip と、その sha256)
pub const ZIP_NAME: &str = "pjp-tools-windows-x86_64.zip";
pub const SHA_NAME: &str = "pjp-tools-windows-x86_64.zip.sha256";
/// 残す写しの数 (今の key を含む)
pub const KEEP: usize = 3;
/// 置く道具 (exe の名前は Windows なら `<名前>.exe`)
// dotfiles-ref.LINT.IfChange(pjp-tools-exes)
pub const TOOLS: [&str; 8] = [
    "pjp",
    "pjp-hub",
    "pjp-child",
    "pjp-mark",
    "pjp-pack",
    "pjp-render",
    "pjp-mq",
    "pjp-agent",
];
// dotfiles-ref.LINT.ThenChange(.github/workflows/pjp-tools-release.yml:pjp-tools-exes, .github/workflows/release.yml:pjp-tools-exes, nix/pkgs/pjp-tools/crates/pjp/src/main.rs:pjp-tools-exes)
/// exe に key を埋める環境変数 (`pjp --version` の `key=` の行。nix/pkgs/pjp-tools/crates/pjp)
pub const KEY_ENV: &str = "PJP_TOOLS_KEY";
/// 落とす PowerShell に値を渡す環境変数
pub const SHA_URL_ENV: &str = "DOTFILES_PJP_TOOLS_SHA_URL";
pub const SHA_OUT_ENV: &str = "DOTFILES_PJP_TOOLS_SHA_OUT";
pub const ZIP_URL_ENV: &str = "DOTFILES_PJP_TOOLS_ZIP_URL";
pub const ZIP_OUT_ENV: &str = "DOTFILES_PJP_TOOLS_ZIP_OUT";
/// 解く PowerShell に値を渡す環境変数
pub const ZIP_ENV: &str = "DOTFILES_PJP_TOOLS_ZIP";
pub const DEST_ENV: &str = "DOTFILES_PJP_TOOLS_DEST";
/// PATH に足したときに添える文
const NEW_TERMINAL: &str = "PATH は新しい端末から効く。herdr-app とその中の端末・動いている Claude Code には効かないので、herdr-app を上げ直すか、新しい PowerShell で pjp を打つ";
/// bin 書き込み失敗時に添える文
const LOCKED_HINT: &str = "pjp の道具を使っている端末・会話 (ハブの hook の pjp hub guard など) があれば閉じてから dotfiles apply --steps pjp-tools を流し直す";

/// .sha256 と zip を落とす (launcher の Invoke-DotfilesRunnerDownload と同じ道具)。
pub const DOWNLOAD_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; try { if ($PSVersionTable.PSVersion.Major -lt 6) { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 }; Invoke-WebRequest -Uri $env:DOTFILES_PJP_TOOLS_SHA_URL -OutFile $env:DOTFILES_PJP_TOOLS_SHA_OUT -UseBasicParsing -TimeoutSec 20; Invoke-WebRequest -Uri $env:DOTFILES_PJP_TOOLS_ZIP_URL -OutFile $env:DOTFILES_PJP_TOOLS_ZIP_OUT -UseBasicParsing -TimeoutSec 300; exit 0 } catch { $err = $_; $status = 0; try { $p = $err.Exception.PSObject.Properties['Response']; if (($null -ne $p) -and ($null -ne $p.Value)) { $status = [int]$p.Value.StatusCode } } catch { $status = 0 }; Write-Output ('status=' + $status); Write-Output ('error=' + $err.Exception.Message); exit 1 }";

/// zip を写しの dir に解く (上書き)。
pub const EXPAND_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; try { Expand-Archive -LiteralPath $env:DOTFILES_PJP_TOOLS_ZIP -DestinationPath $env:DOTFILES_PJP_TOOLS_DEST -Force; exit 0 } catch { Write-Output ('error=' + $_.Exception.Message); exit 1 }";

/// `release_bin` 共通モジュールへ渡す pjp-tools の配布仕様。
pub const SPEC: ReleaseBinSpec = ReleaseBinSpec {
    id: "pjp-tools",
    workspace_rel: WORKSPACE_REL,
    cache_rel: CACHE_REL,
    base_url: BASE_URL,
    tag_prefix: TAG_PREFIX,
    zip_name: ZIP_NAME,
    sha_name: SHA_NAME,
    tools: &TOOLS,
    entry_tool: "pjp",
    key_env: KEY_ENV,
    workflow_file: ".github/workflows/pjp-tools-release.yml",
    keep: KEEP,
    sha_url_env: SHA_URL_ENV,
    sha_out_env: SHA_OUT_ENV,
    zip_url_env: ZIP_URL_ENV,
    zip_out_env: ZIP_OUT_ENV,
    zip_env: ZIP_ENV,
    dest_env: DEST_ENV,
    download_script: DOWNLOAD_SCRIPT,
    expand_script: EXPAND_SCRIPT,
    locked_hint: LOCKED_HINT,
    new_terminal_hint: NEW_TERMINAL,
};

/// 道具の exe の名前 (Windows は `<名前>.exe`。ほかの OS の名前は試験のため)
pub fn exe_name(tool: &str) -> String {
    bin_exe_name(tool)
}

/// 置く 8 つの exe の名前 (TOOLS の順)
pub fn exe_names() -> Vec<String> {
    SPEC.exe_names()
}

/// key の Release の tag
pub fn tag(key: &str) -> String {
    SPEC.tag(key)
}

/// key の Release の asset の URL
pub fn asset_url(key: &str, name: &str) -> String {
    SPEC.asset_url(key, name)
}

/// 消す古い写しの dir
pub fn stale_dirs(root: &Path, current: &str) -> Vec<PathBuf> {
    release_bin::stale_dirs(root, current, KEEP)
}

pub struct PjpTools;

impl Step for PjpTools {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "pjp-tools",
            // 手順 pjp (55) と hc-hub (60) より先 (どちらも pjp を打つ)
            order: 54,
            title: "ハブと子の道具 (pjp・pjp-hub・pjp-child・pjp-mark・pjp-pack・pjp-render・pjp-mq・pjp-agent) の exe を、clone の nix/pkgs/pjp-tools に合う Release から落として (無く、cargo があれば作って) %LOCALAPPDATA%\\dotfiles\\bin に置き、ユーザーの PATH に足す",
            gate: Gate::AnyTool(&[
                "herdrHub",
                "privateSkills",
                "windowsAgy",
                "windowsClaudeCode",
                "windowsCodex",
            ]),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        vec![release_bin::sync(ctx, mode, &SPEC)]
    }

    fn apply_decision(&self, ctx: &Ctx, _force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        release_bin::apply_decision(ctx, &SPEC, check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["bootstrap"]
    }
}

#[cfg(test)]
impl Mark {
    fn parse(text: &str) -> Option<Mark> {
        Mark::parse_for(text, &exe_names())
    }

    fn render(&self) -> String {
        self.render_for(&exe_names())
    }
}

#[cfg(test)]
use release_bin::{
    Fetch, LAUNCH_HINT, MARK_NAME, Mark, Source, classify, parse_sha256, powershell,
};

#[cfg(test)]
use crate::process::{CommandSpec, RunResult};

#[cfg(test)]
use crate::report::Kind;

#[cfg(test)]
use std::collections::BTreeMap;

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 決め方の表の 1 行目: 印の効く写しがあれば、落とさず・cargo も exe も打たずに、bin と sha256 が違う exe だけを写す (check と dry-run は
    //!   差を出すだけで書かない)。bin が写しと同じなら何もしない
    //! - 2 行目: 写しが無ければ、apply は .sha256 と zip を落とし (URL の tag は key の頭 12 字)、sha256 を確かめて写しの dir に解き、写しの
    //!   pjp の --version の key を確かめて印 (release) を付け、bin に写して PATH に足す。落とした zip と .sha256 は消す。check は何も落とさず
    //!   missing、dry-run は落とす URL・解く先・Release が無いときの cargo・写すファイルを出すだけ
    //! - 3 行目: sha256 が合わない・.sha256 が読めない・key が合わない・zip に exe が足りない → failed。cargo があっても打たず、写し・印・PATH に
    //!   触らず、置いてある bin の exe もそのまま (落とした物と解いた物は消す)。sha256 の合わない zip は解かない
    //! - 写しの pjp の --version を起こせない (Smart App Control など)・0 でなく終わる → failed で、わけと起こせないときの案内を添える。cargo に
    //!   戻らず、写しの dir を消し、bin と PATH に触らない
    //! - bin に写すとき、入口の pjp は最後に置く (ほかの 7 つが置けてから入口が現れる)。dry-run の写すファイルも同じ順
    //! - 4 行目: Release が無い (404)・届かない → cargo があれば workspace で cargo build --release --locked (RUSTUP_TOOLCHAIN は workspace の版、
    //!   PJP_TOOLS_KEY は key) を打ち、写しに入れて印 (cargo) を付けて写す。Release を使えなかったわけを添える
    //! - 5 行目: Release が無い・cargo も無い → failed で、わけに直し方 (数分待って打ち直す・main に戻す・--self-update)。届かないなら github.com。
    //!   check と dry-run は落とさないので、cargo が無いことだけを添える
    //! - 写しの exe が印と合わない (替わった) → fix。apply で落とし直す。印の無い写しは無いのと同じ (missing)
    //! - 写しが無いときの check は、bin の pjp の --version の key を添える (同じ・違う)
    //! - 手元の変更 (git status が空でない): 写しを使わず・作らず・消さず、cargo で作って bin に直に置く (PJP_TOOLS_KEY は外す)。check は info で
    //!   cargo を打たない。cargo が無ければ、どの流し方でも failed (手元の変更は Release に無い)
    //! - 古い key の写し: 今の key と、ほかを新しい方 (印の時刻。印が無ければ dir の時刻) から 2 つ残して消す。key の形でない名前には触らない。
    //!   dry-run は消すものを出すだけ、check は消さない
    //! - workspace が無い・git が無い・key を読めない・git status が落ちる・channel を読めない → failed
    //! - 印の形 (書いて読み戻す・CRLF・欠けた行・知らない出どころ)・.sha256 の読み方・落とす PowerShell の結果の読み方・script が ASCII だけ
    //! - 本物の PowerShell (5.1 と 7) で、手元の HTTP server から落とし (404 も見分け)、Expand-Archive で解く (Windows だけ)

    use super::*;
    use crate::context::join_segments;
    use crate::fsutil;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::Exit;
    use crate::steps::claude_accounts::BIN_DIR_REL;
    use crate::testutil::TrackedMutex;
    use crate::testutil::{FakeSys, TempDir};
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    /// clone の key (40 字の 16 進)
    const KEY: &str = "0123456789abcdef0123456789abcdef01234567";
    /// 別の key
    const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba98";
    const APPLY: Mode = Mode::Apply { force: false };
    const DRY_RUN: Mode = Mode::DryRun { force: false };

    /// 偽の Release
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Release {
        /// 合う zip と .sha256
        Good,
        /// .sha256 が zip と合わない
        BadSha,
        /// .sha256 が sha256sum の形でない
        BadShaFile,
        /// zip の中の pjp が別の key を名乗る
        WrongKey,
        /// zip に pjp-pack が無い
        Incomplete,
        /// zip の中の pjp を起こせない (Smart App Control などに止められる)
        Blocked,
        /// zip の中の pjp の --version が 0 でなく終わる
        Crashes,
        /// Release が無い (HTTP 404)
        Missing,
        /// github.com に届かない
        Unreachable,
        /// 第 1 段 (pjp-tools-<key12>) は 404、第 2 段 (v1.0.0) に合う zip がある
        FallbackV1Good,
        /// 第 1 段は 404、第 2 段 (v1.0.0) の zip の pjp が別の key を名乗る
        FallbackV1WrongKey,
        /// 第 1 段は 404、第 2 段 (v1.0.0) の zip の sha256 が .sha256 と合わない
        FallbackV1BadSha,
    }

    struct World {
        t: TempDir,
        /// registry のユーザーの PATH の生の値 (偽物が読み書きする)
        reg: Arc<TrackedMutex<String>>,
    }

    impl World {
        fn new() -> Self {
            let t = TempDir::new("pjp-tools");
            t.write(
                "g/dotfiles/nix/pkgs/pjp-tools/Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\"]\n",
            );
            t.write(
                "g/dotfiles/nix/pkgs/pjp-tools/rust-toolchain.toml",
                "[toolchain]\nchannel = \"1.99.1\"\n",
            );
            t.write(
                &format!("home/.cargo/bin/cargo{}", std::env::consts::EXE_SUFFIX),
                "cargo",
            );
            World {
                t,
                reg: Arc::new(TrackedMutex::new("C:\\Windows".to_string())),
            }
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn ws(&self) -> PathBuf {
            join_segments(self.t.path(), "g/dotfiles/nix/pkgs/pjp-tools")
        }

        fn bin(&self) -> PathBuf {
            join_segments(&join_segments(&self.home(), "AppData/Local"), BIN_DIR_REL)
        }

        fn root(&self) -> PathBuf {
            join_segments(&self.home(), "AppData/Local/dotfiles/pjp-tools")
        }

        fn cache(&self) -> PathBuf {
            self.root().join(KEY)
        }

        fn remove_cargo(&self) {
            std::fs::remove_file(
                self.home()
                    .join(".cargo")
                    .join("bin")
                    .join(format!("cargo{}", std::env::consts::EXE_SUFFIX)),
            )
            .unwrap();
        }

        fn sys(&self, release: Release) -> FakeSys {
            self.sys_with(release, false)
        }

        /// 偽の git (key と、`dirty` なら workspace の変更の行)・PowerShell (落とす・解く・ユーザーの PATH)・cargo・exe の --version
        fn sys_with(&self, release: Release, dirty: bool) -> FakeSys {
            let reg = self.reg.clone();
            FakeSys::new(move |c| {
                let args = c.args_lossy();
                let done = |output: Vec<String>| RunResult {
                    exit: Exit::Code(0),
                    output,
                };
                if c.program == Path::new("git") {
                    if args.iter().any(|a| a == "rev-parse") {
                        assert_eq!(args.last().unwrap(), &format!("HEAD:{WORKSPACE_REL}"));
                        return done(vec![KEY.to_string()]);
                    }
                    if args.iter().any(|a| a == "status") {
                        assert_eq!(args.last().unwrap(), WORKSPACE_REL);
                        return done(if dirty {
                            vec![format!(" M {WORKSPACE_REL}/crates/pjp/src/main.rs")]
                        } else {
                            Vec::new()
                        });
                    }
                }
                if args.first().is_some_and(|a| a == "build") {
                    let i = args.iter().position(|a| a == "--target-dir").unwrap();
                    let out = PathBuf::from(&args[i + 1]).join("release");
                    std::fs::create_dir_all(&out).unwrap();
                    let k = c.env_value(KEY_ENV).unwrap_or_default();
                    for tool in TOOLS {
                        std::fs::write(out.join(exe_name(tool)), format!("{tool} key={k} cargo"))
                            .unwrap();
                    }
                    return done(vec!["   Compiling pjp v0.1.0".to_string()]);
                }
                if let Some(zip_out) = c.env_value(ZIP_OUT_ENV) {
                    let zip_url = c.env_value(ZIP_URL_ENV).unwrap_or_default();
                    let is_v1 = zip_url.contains("/v1.0.0/");
                    let zip = match release {
                        Release::Missing => {
                            return RunResult {
                                exit: Exit::Code(1),
                                output: vec![
                                    "status=404".to_string(),
                                    "error=Response status code does not indicate success: 404 (Not Found).".to_string(),
                                ],
                            };
                        }
                        Release::FallbackV1Good if !is_v1 => {
                            return RunResult {
                                exit: Exit::Code(1),
                                output: vec![
                                    "status=404".to_string(),
                                    "error=404 Not Found (primary)".to_string(),
                                ],
                            };
                        }
                        Release::FallbackV1WrongKey | Release::FallbackV1BadSha if !is_v1 => {
                            return RunResult {
                                exit: Exit::Code(1),
                                output: vec![
                                    "status=404".to_string(),
                                    "error=404 Not Found (primary)".to_string(),
                                ],
                            };
                        }
                        Release::Unreachable => {
                            return RunResult {
                                exit: Exit::Code(1),
                                output: vec![
                                    "status=0".to_string(),
                                    "error=No such host is known. (github.com:443)".to_string(),
                                ],
                            };
                        }
                        Release::WrongKey | Release::FallbackV1WrongKey => format!("zip key={OTHER}"),
                        Release::Incomplete => format!("zip key={KEY} lacks=pjp-pack"),
                        Release::Blocked => format!("zip key={KEY} launch=blocked"),
                        Release::Crashes => format!("zip key={KEY} launch=crash"),
                        _ => format!("zip key={KEY}"),
                    };
                    let sha = match release {
                        Release::BadSha | Release::FallbackV1BadSha => {
                            format!("{}  {ZIP_NAME}\n", fsutil::sha256_bytes(b"other"))
                        }
                        Release::BadShaFile => "<html>not a hash</html>\n".to_string(),
                        _ => format!("{}  {ZIP_NAME}\n", fsutil::sha256_bytes(zip.as_bytes())),
                    };
                    std::fs::write(c.env_value(SHA_OUT_ENV).unwrap(), sha).unwrap();
                    std::fs::write(zip_out, zip).unwrap();
                    return done(Vec::new());
                }
                if let Some(dest) = c.env_value(DEST_ENV) {
                    let zip = std::fs::read_to_string(c.env_value(ZIP_ENV).unwrap()).unwrap();
                    let k = zip.split("key=").nth(1).unwrap().split_whitespace().next().unwrap();
                    let lacks = zip.split_whitespace().find_map(|w| w.strip_prefix("lacks="));
                    let launch = zip
                        .split_whitespace()
                        .find(|w| w.starts_with("launch="))
                        .map(|w| format!(" {w}"))
                        .unwrap_or_default();
                    for tool in TOOLS {
                        if lacks != Some(tool) {
                            std::fs::write(
                                Path::new(&dest).join(exe_name(tool)),
                                format!("{tool} key={k}{launch}"),
                            )
                            .unwrap();
                        }
                    }
                    return done(Vec::new());
                }
                if args == ["--version"] {
                    // 版は stdout だけから読む
                    assert!(c.stdout_only, "--version は stdout だけを読む");
                    let text = std::fs::read_to_string(&c.program).unwrap();
                    if text.contains("launch=blocked") {
                        return RunResult {
                            exit: Exit::SpawnFailed(
                                "An Application Control policy has blocked this file. (os error 4551)"
                                    .to_string(),
                            ),
                            output: Vec::new(),
                        };
                    }
                    if text.contains("launch=crash") {
                        return RunResult {
                            exit: Exit::Code(-1073741819),
                            output: vec!["boom".to_string()],
                        };
                    }
                    let k = text
                        .split("key=")
                        .nth(1)
                        .unwrap_or("")
                        .split_whitespace()
                        .next()
                        .unwrap_or("");
                    return done(vec![
                        "pjp 0.1.0".to_string(),
                        format!("key={k}"),
                        "pjp-skills=無い".to_string(),
                    ]);
                }
                if let Some(new) = c.env_value("DOTFILES_USER_PATH_NEW") {
                    *reg.lock() = new;
                    return done(Vec::new());
                }
                if args
                    .last()
                    .is_some_and(|a| a.contains("DoNotExpandEnvironmentNames"))
                {
                    return done(vec![
                        "kind=ExpandString".to_string(),
                        format!("raw={}", reg.lock()),
                    ]);
                }
                panic!("知らないコマンド: {:?} {args:?}", c.program);
            })
            .with_program("pwsh", "pwsh")
            .with_program("git", "git")
        }

        fn run(&self, mode: Mode, sys: &FakeSys) -> (Outcome, String) {
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("g").join("dotfiles"),
                    roots: Roots::from_home(&self.home()),
                    state_dir: self.t.path().join("state"),
                    host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                    sys,
                    out: &mut out,
                };
                PjpTools.run(&mut ctx, mode)
            };
            assert_eq!(o.len(), 1, "{o:?}");
            (
                o.into_iter().next().unwrap(),
                String::from_utf8(out).unwrap(),
            )
        }

        fn read(&self, dir: &Path, tool: &str) -> String {
            std::fs::read_to_string(dir.join(exe_name(tool))).unwrap()
        }

        fn mark(&self) -> Mark {
            Mark::parse(&std::fs::read_to_string(self.cache().join(MARK_NAME)).unwrap()).unwrap()
        }
    }

    fn calls(sys: &FakeSys, f: impl Fn(&CommandSpec) -> bool) -> Vec<CommandSpec> {
        sys.calls().iter().filter(|c| f(c)).cloned().collect()
    }

    fn downloads(sys: &FakeSys) -> Vec<CommandSpec> {
        calls(sys, |c| c.env_value(ZIP_URL_ENV).is_some())
    }

    fn expands(sys: &FakeSys) -> Vec<CommandSpec> {
        calls(sys, |c| c.env_value(DEST_ENV).is_some())
    }

    fn builds(sys: &FakeSys) -> Vec<CommandSpec> {
        calls(sys, |c| {
            c.args_lossy().first().is_some_and(|a| a == "build")
        })
    }

    fn versions(sys: &FakeSys) -> Vec<CommandSpec> {
        calls(sys, |c| c.args_lossy() == ["--version"])
    }

    /// ファイルの更新の時刻を 1970 年からの `secs` 秒にする
    fn set_mtime(path: &Path, secs: u64) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn info() {
        let i = PjpTools.info();
        assert_eq!((i.id, i.order), ("pjp-tools", 54));
        assert_eq!(
            i.gate,
            Gate::AnyTool(&[
                "herdrHub",
                "privateSkills",
                "windowsAgy",
                "windowsClaudeCode",
                "windowsCodex"
            ])
        );
        assert!(i.ported);
    }

    #[test]
    fn tags_and_urls() {
        assert_eq!(tag(KEY), "pjp-tools-0123456789ab");
        assert_eq!(
            asset_url(KEY, ZIP_NAME),
            "https://github.com/pollenjp/dotfiles/releases/download/pjp-tools-0123456789ab/pjp-tools-windows-x86_64.zip"
        );
    }

    /// 第 1 段 (pjp-tools-<key12>) が 404 のとき、<repo>/VERSION から第 2 段 (v1.0.0) へフォールバックして配置する
    #[test]
    fn falls_back_to_official_semver_release_on_404() {
        let w = World::new();
        w.t.write("g/dotfiles/VERSION", "1.0.0\n");
        let sys = w.sys(Release::FallbackV1Good);
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o.text.contains("Release から落として置いた"), "{o:?}");
        assert!(
            out.contains("公式 Release v1.0.0 へフォールバックする"),
            "{out}"
        );
        let d = downloads(&sys);
        assert_eq!(d.len(), 2, "第 1 段 + 第 2 段の 2 回試行する");
        assert_eq!(
            d[0].env_value(ZIP_URL_ENV).unwrap(),
            asset_url(KEY, ZIP_NAME)
        );
        assert_eq!(
            d[1].env_value(ZIP_URL_ENV).unwrap(),
            format!("{BASE_URL}/v1.0.0/{ZIP_NAME}")
        );
        assert!(
            builds(&sys).is_empty(),
            "フォールバック成功なので cargo は打たない"
        );
        let mark = w.mark();
        assert_eq!((mark.key.as_str(), mark.source), (KEY, Source::Release));
        for tool in TOOLS {
            assert_eq!(w.read(&w.bin(), tool), format!("{tool} key={KEY}"));
        }
    }

    /// 第 2 段 (v1.0.0) で落とした zip の pjp が別の key を名乗るときは、第 1 段未公開として扱い、
    /// キャッシュの不整合ファイルを消去して cargo があれば cargo フォールバックする
    #[test]
    fn falls_back_to_cargo_when_official_semver_release_key_mismatches() {
        let w = World::new();
        w.t.write("g/dotfiles/VERSION", "1.0.0\n");
        let sys = w.sys(Release::FallbackV1WrongKey);
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o.text.contains("cargo で作って置いた"), "{o:?}");
        assert!(
            o.notes.iter().any(|n| n.contains("未公開")
                && n.contains("v1.0.0")
                && n.contains("cargo で作った")),
            "{o:?}"
        );
        assert_eq!(downloads(&sys).len(), 2);
        assert_eq!(
            builds(&sys).len(),
            1,
            "第 2 段 key 不一致時は cargo へフォールバックする"
        );
        let mark = w.mark();
        assert_eq!((mark.key.as_str(), mark.source), (KEY, Source::Cargo));
        for tool in TOOLS {
            assert_eq!(w.read(&w.bin(), tool), format!("{tool} key={KEY} cargo"));
        }
    }

    /// 第 2 段 (v1.0.0) の key 不一致かつ cargo が無いときは、改ざん扱いではなく未公開 (CI ビルド待ち) 案内で停止し、キャッシュを残さない
    #[test]
    fn stops_with_unpublished_hint_when_official_semver_release_key_mismatches_without_cargo() {
        let w = World::new();
        w.remove_cargo();
        w.t.write("g/dotfiles/VERSION", "1.0.0\n");
        let sys = w.sys(Release::FallbackV1WrongKey);
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Failed, "{o:?}\n{out}");
        assert!(o.text.contains("未公開"), "{o:?}");
        assert!(o.text.contains("v1.0.0"), "{o:?}");
        assert!(!o.text.contains("cargo に戻らない"), "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("数分待って")), "{o:?}");
        assert!(
            !o.notes
                .iter()
                .any(|n| n.contains("壊れているか、差し替えられている")),
            "{o:?}"
        );
        assert_eq!(downloads(&sys).len(), 2);
        assert!(builds(&sys).is_empty());
        assert!(!w.cache().exists(), "不整合な写しは片付ける");
        assert!(!w.bin().exists(), "bin には置かない");
    }

    /// 第 2 段 (v1.0.0) の .sha256 不一致は引き続き改ざん・破損として即停止し、cargo に戻らない
    #[test]
    fn refuses_official_semver_release_when_sha256_mismatches() {
        let w = World::new();
        w.t.write("g/dotfiles/VERSION", "1.0.0\n");
        let sys = w.sys(Release::FallbackV1BadSha);
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Failed, "{o:?}\n{out}");
        assert!(o.text.contains("sha256"), "{o:?}");
        assert!(o.text.contains("cargo に戻らない"), "{o:?}");
        assert!(
            o.notes.iter().any(|n| n.contains("Release v1.0.0")),
            "{o:?}"
        );
        assert_eq!(downloads(&sys).len(), 2);
        assert!(
            builds(&sys).is_empty(),
            "第 2 段 sha256 不一致時は cargo に戻らない"
        );
        assert!(!w.cache().exists(), "不整合な写しは片付ける");
        assert!(!w.bin().exists(), "bin には置かない");
    }

    /// 表の 2 行目 (写しが無い・Release がある) と、続けて流したときの 1 行目 (写しも bin も合う)
    #[test]
    fn downloads_verifies_and_places_from_the_release() {
        let w = World::new();
        let sys = w.sys(Release::Good);
        let (o, out) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Missing, "{o:?}\n{out}");
        assert!(
            o.text.contains(&format!("pjp-tools {}", &KEY[..12])),
            "{o:?}"
        );
        assert!(o.text.contains("写しが無い"), "{o:?}");
        assert!(o.text.contains("PATH: 足す"), "{o:?}");
        let (o, out) = w.run(DRY_RUN, &sys);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.text.starts_with("[dry-run] "), "{o:?}");
        for name in [SHA_NAME, ZIP_NAME] {
            assert!(
                out.contains(&format!(
                    "[dry-run] 落とす: https://github.com/pollenjp/dotfiles/releases/download/pjp-tools-{}/{name}",
                    &KEY[..12]
                )),
                "{out}"
            );
        }
        assert!(
            out.contains(&format!(
                "[dry-run] sha256 を確かめて解く: {}",
                w.cache().display()
            )),
            "{out}"
        );
        assert!(
            out.contains("[dry-run] Release が無ければ: cargo build --release --locked"),
            "{out}"
        );
        assert!(out.contains(&format!("{KEY_ENV}={KEY}")), "{out}");
        // 写す順は入口の pjp が最後 (places_the_entry_last)
        assert!(out.contains("[dry-run] 写す: "), "{out}");
        for name in exe_names() {
            assert!(
                out.lines()
                    .any(|l| l.starts_with("[dry-run] 写す: ") && l.contains(&name)),
                "{name}: {out}"
            );
        }
        assert!(downloads(&sys).is_empty() && expands(&sys).is_empty());
        assert!(builds(&sys).is_empty() && versions(&sys).is_empty());
        assert!(!w.root().exists() && !w.bin().exists());
        assert_eq!(*w.reg.lock(), "C:\\Windows");

        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o.text.contains("Release から落として置いた"), "{o:?}");
        assert!(o.text.contains("PATH: 足した"), "{o:?}");
        let d = downloads(&sys);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].program, Path::new("pwsh"));
        assert_eq!(
            d[0].env_value(SHA_URL_ENV).unwrap(),
            asset_url(KEY, SHA_NAME)
        );
        assert_eq!(
            d[0].env_value(ZIP_URL_ENV).unwrap(),
            asset_url(KEY, ZIP_NAME)
        );
        assert_eq!(
            d[0].env_value(ZIP_OUT_ENV).unwrap(),
            w.cache().join(ZIP_NAME).to_string_lossy()
        );
        assert_eq!(d[0].args_lossy().last().unwrap(), DOWNLOAD_SCRIPT);
        let e = expands(&sys);
        assert_eq!(e.len(), 1);
        assert_eq!(
            e[0].env_value(DEST_ENV).unwrap(),
            w.cache().to_string_lossy()
        );
        assert_eq!(
            e[0].env_value(ZIP_ENV).unwrap(),
            w.cache().join(ZIP_NAME).to_string_lossy()
        );
        let v = versions(&sys);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].program, w.cache().join(exe_name("pjp")));
        assert!(builds(&sys).is_empty());
        for tool in TOOLS {
            let want = format!("{tool} key={KEY}");
            assert_eq!(w.read(&w.cache(), tool), want);
            assert_eq!(w.read(&w.bin(), tool), want);
        }
        assert!(!w.cache().join(ZIP_NAME).exists() && !w.cache().join(SHA_NAME).exists());
        let mark = w.mark();
        assert_eq!((mark.key.as_str(), mark.source), (KEY, Source::Release));
        assert_eq!(
            mark.sums.get(&exe_name("pjp-hub")).unwrap(),
            &fsutil::sha256_bytes(format!("pjp-hub key={KEY}").as_bytes())
        );
        assert_eq!(*w.reg.lock(), format!("C:\\Windows;{}", w.bin().display()));
        assert!(
            o.notes.iter().any(|n| n.contains("新しい端末から効く")),
            "{o:?}"
        );

        // 2 回目 (表の 1 行目): 写しも bin も合うので、落とさず・起こさず・写さない
        let sys = w.sys(Release::Good);
        for mode in [Mode::Check, APPLY] {
            let (o, _) = w.run(mode, &sys);
            assert_eq!(o.kind, Kind::Ok, "{mode:?} {o:?}");
            assert!(o.text.contains("写しと同じ"), "{o:?}");
            assert!(o.text.ends_with("/ PATH: 入っている"), "{o:?}");
        }
        assert!(downloads(&sys).is_empty() && builds(&sys).is_empty());
        assert!(versions(&sys).is_empty());
    }

    /// 表の 1 行目: 写しと sha256 が違う exe だけを写す
    #[test]
    fn copies_only_what_differs_from_the_cache() {
        let w = World::new();
        w.run(APPLY, &w.sys(Release::Good));
        std::fs::write(w.bin().join(exe_name("pjp-hub")), "old").unwrap();
        std::fs::remove_file(w.bin().join(exe_name("pjp-mark"))).unwrap();
        let sys = w.sys(Release::Good);
        let (o, _) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert!(
            o.text.contains(&format!("足す: {}", exe_name("pjp-mark"))),
            "{o:?}"
        );
        assert!(
            o.text.contains(&format!("替える: {}", exe_name("pjp-hub"))),
            "{o:?}"
        );
        assert!(o.text.contains("dotfiles apply で揃える"), "{o:?}");
        let (o, out) = w.run(DRY_RUN, &sys);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert!(
            out.contains(&format!(
                "[dry-run] 写す: {}・{} ",
                exe_name("pjp-hub"),
                exe_name("pjp-mark")
            )),
            "{out}"
        );
        assert_eq!(w.read(&w.bin(), "pjp-hub"), "old");
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o.text.contains("写しから置いた"), "{o:?}");
        for tool in TOOLS {
            assert_eq!(w.read(&w.bin(), tool), w.read(&w.cache(), tool), "{tool}");
        }
        assert!(downloads(&sys).is_empty() && builds(&sys).is_empty());
        assert!(versions(&sys).is_empty());

        // bin に 1 つも無ければ missing
        std::fs::remove_dir_all(w.bin()).unwrap();
        let (o, _) = w.run(Mode::Check, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
    }

    /// 表の 3 行目: 合わない Release は使わずに止まり、cargo に戻らない
    #[test]
    fn refuses_a_release_that_does_not_match() {
        for (release, why) in [
            (Release::BadSha, "sha256"),
            (Release::BadShaFile, "読めない"),
            (Release::WrongKey, "名乗る key"),
            (Release::Incomplete, "pjp-pack"),
        ] {
            let w = World::new();
            w.t.write(
                &format!("home/AppData/Local/dotfiles/bin/{}", exe_name("pjp")),
                "old",
            );
            let sys = w.sys(release);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Failed, "{release:?} {o:?}\n{out}");
            assert!(o.text.contains(why), "{release:?} {o:?}");
            assert!(o.text.contains("cargo に戻らない"), "{release:?} {o:?}");
            assert!(
                o.notes
                    .iter()
                    .any(|n| n.contains(&format!("pjp-tools-{}", &KEY[..12]))),
                "{release:?} {o:?}"
            );
            assert!(out.contains("!! "), "{out}");
            assert!(builds(&sys).is_empty(), "{release:?}");
            assert!(!w.cache().exists(), "{release:?}");
            assert_eq!(w.read(&w.bin(), "pjp"), "old", "{release:?}");
            assert!(!w.bin().join(exe_name("pjp-hub")).exists(), "{release:?}");
            assert_eq!(*w.reg.lock(), "C:\\Windows", "{release:?}");
            if release == Release::BadSha {
                assert!(expands(&sys).is_empty(), "sha256 の合わない zip は解かない");
            }
        }
    }

    /// 写しの pjp.exe の --version を起こせない (Smart App Control などに止められる)・0 でなく終わるときは、わけと起こせないときの案内を添えて
    /// 止まる (cargo に戻らない。手元の cargo で作った exe も同じく止められるため)。確かめていない写しの dir は消し、bin と PATH に触らない
    #[test]
    fn stops_when_the_copied_pjp_cannot_be_launched() {
        for (release, why) in [
            (Release::Blocked, "os error 4551"),
            (Release::Crashes, "boom"),
        ] {
            let w = World::new();
            let sys = w.sys(release);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Failed, "{release:?} {o:?}\n{out}");
            assert!(
                o.text.contains("を起こせない") && o.text.contains(why),
                "{release:?} {o:?}"
            );
            assert!(
                o.notes.iter().any(|n| n == LAUNCH_HINT),
                "{release:?} {o:?}"
            );
            let v = versions(&sys);
            assert_eq!(v.len(), 1, "{release:?}");
            assert_eq!(v[0].program, w.cache().join(exe_name("pjp")));
            assert!(builds(&sys).is_empty(), "cargo に戻らない: {release:?}");
            assert!(!w.cache().exists(), "写しの dir は消える: {release:?}");
            assert!(!w.bin().exists(), "{release:?}");
            assert_eq!(*w.reg.lock(), "C:\\Windows", "{release:?}");
            assert!(out.contains("!! "), "{out}");
        }
    }

    /// 入口の pjp.exe は最後に置く (ほかの 7 つが置けてから入口が現れる。入口は隣の道具が無いと止まり、ハブの hook の pjp hub guard を
    /// 落とす)。dry-run の写すファイルも同じ順に出す
    #[test]
    fn places_the_entry_last() {
        let names = |tools: &[&str]| -> Vec<String> { tools.iter().map(|t| exe_name(t)).collect() };
        let placed = |out: &str| -> Vec<String> {
            out.lines()
                .filter_map(|l| l.strip_prefix("置きました: "))
                .map(|p| {
                    Path::new(p)
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        };
        let all = names(&[
            "pjp-hub",
            "pjp-child",
            "pjp-mark",
            "pjp-pack",
            "pjp-render",
            "pjp-mq",
            "pjp-agent",
            "pjp",
        ]);
        let w = World::new();
        let sys = w.sys(Release::Good);
        let (_, out) = w.run(DRY_RUN, &sys);
        assert!(
            out.contains(&format!("[dry-run] 写す: {} ", all.join("・"))),
            "{out}"
        );
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(placed(&out), all, "{out}");

        // 写しから入口と pjp-hub だけを写すときも、入口が後
        for tool in ["pjp", "pjp-hub"] {
            std::fs::write(w.bin().join(exe_name(tool)), "old").unwrap();
        }
        let sys = w.sys(Release::Good);
        let (_, out) = w.run(DRY_RUN, &sys);
        let two = names(&["pjp-hub", "pjp"]);
        assert!(
            out.contains(&format!("[dry-run] 写す: {} ", two.join("・"))),
            "{out}"
        );
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(placed(&out), two, "{out}");

        // 手元の変更から cargo で作って直に置くときも
        let sys = w.sys_with(Release::Good, true);
        let (_, out) = w.run(DRY_RUN, &sys);
        assert!(out.contains(&format!(" の {} → ", all.join("・"))), "{out}");
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(placed(&out), all, "{out}");
    }

    /// 表の 4 行目: Release が無い・届かないときは、cargo があれば手元で作る
    #[test]
    fn builds_with_cargo_when_the_release_is_missing() {
        for (release, why) in [
            (Release::Missing, "HTTP 404"),
            (Release::Unreachable, "No such host"),
        ] {
            let w = World::new();
            let sys = w.sys(release);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Ok, "{release:?} {o:?}\n{out}");
            assert!(o.text.contains("cargo で作って置いた"), "{o:?}");
            assert!(o.notes.iter().any(|n| n.contains(why)), "{release:?} {o:?}");
            let b = builds(&sys);
            assert_eq!(b.len(), 1);
            let args = b[0].args_lossy();
            assert_eq!(args[..3], ["build", "--release", "--locked"]);
            assert_eq!(
                args[3..],
                [
                    "--manifest-path".to_string(),
                    w.ws().join("Cargo.toml").to_string_lossy().into_owned(),
                    "--target-dir".to_string(),
                    w.ws().join("target").to_string_lossy().into_owned(),
                ]
            );
            assert_eq!(b[0].cwd.as_deref(), Some(w.ws().as_path()));
            assert_eq!(
                b[0].env_value("RUSTUP_TOOLCHAIN").as_deref(),
                Some("1.99.1")
            );
            assert_eq!(b[0].env_value(KEY_ENV).as_deref(), Some(KEY));
            assert!(expands(&sys).is_empty());
            let v = versions(&sys);
            assert_eq!(v.len(), 1);
            assert_eq!(v[0].program, w.cache().join(exe_name("pjp")));
            for tool in TOOLS {
                let want = format!("{tool} key={KEY} cargo");
                assert_eq!(w.read(&w.cache(), tool), want);
                assert_eq!(w.read(&w.bin(), tool), want);
            }
            assert_eq!(w.mark().source, Source::Cargo);
            assert!(!w.cache().join(ZIP_NAME).exists());
            assert_eq!(*w.reg.lock(), format!("C:\\Windows;{}", w.bin().display()));
        }
    }

    /// 表の 5 行目: Release が無く cargo も無ければ、わけと直し方を出して止まる
    #[test]
    fn stops_without_a_release_or_cargo() {
        let cases: [(Release, &[&str]); 2] = [
            (
                Release::Missing,
                &["数分待って", "main に戻す", "--self-update"],
            ),
            (Release::Unreachable, &["github.com に届くか"]),
        ];
        for (release, hints) in cases {
            let w = World::new();
            w.remove_cargo();
            let sys = w.sys(release);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Failed, "{release:?} {o:?}\n{out}");
            assert!(o.text.contains("cargo も無い"), "{o:?}");
            for h in hints {
                assert!(o.notes.iter().any(|n| n.contains(h)), "{h}: {o:?}");
            }
            assert!(out.contains("!! "), "{out}");
            assert!(!w.cache().exists() && !w.bin().exists());
            assert_eq!(*w.reg.lock(), "C:\\Windows");
        }

        // check と dry-run は落とさないので、cargo が無いことだけを添える
        let w = World::new();
        w.remove_cargo();
        let sys = w.sys(Release::Missing);
        let (o, _) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("cargo が無い")), "{o:?}");
        let (_, out) = w.run(DRY_RUN, &sys);
        assert!(
            out.contains("[dry-run] Release が無ければ止まる (cargo が無い)"),
            "{out}"
        );
        assert!(downloads(&sys).is_empty());
    }

    /// 写しの exe が印と合わない (替わった) なら fix。apply で落とし直す。印の無い写しは無いのと同じ
    #[test]
    fn redownloads_when_the_cache_does_not_match_its_mark() {
        let w = World::new();
        w.run(APPLY, &w.sys(Release::Good));
        std::fs::write(w.cache().join(exe_name("pjp-hub")), "tampered").unwrap();
        let sys = w.sys(Release::Good);
        let (o, _) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert!(o.text.contains("印と合わない"), "{o:?}");
        assert!(downloads(&sys).is_empty());
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(downloads(&sys).len(), 1);
        assert_eq!(w.read(&w.cache(), "pjp-hub"), format!("pjp-hub key={KEY}"));
        let (o, _) = w.run(Mode::Check, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Ok, "{o:?}");

        std::fs::remove_file(w.cache().join(MARK_NAME)).unwrap();
        let (o, _) = w.run(Mode::Check, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
    }

    /// 写しが無いときの check は、bin の pjp が名乗る key を添える
    #[test]
    fn check_reads_the_bin_key_without_a_cache() {
        let w = World::new();
        w.run(APPLY, &w.sys(Release::Good));
        std::fs::remove_dir_all(w.root()).unwrap();
        let sys = w.sys(Release::Good);
        let (o, _) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(
            o.notes
                .iter()
                .any(|n| n.contains("bin の pjp の key は clone の key と同じ")),
            "{o:?}"
        );
        let v = versions(&sys);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].program, w.bin().join(exe_name("pjp")));
        std::fs::write(w.bin().join(exe_name("pjp")), format!("pjp key={OTHER}")).unwrap();
        let (o, _) = w.run(Mode::Check, &w.sys(Release::Good));
        assert!(
            o.notes
                .iter()
                .any(|n| n.contains(&OTHER[..12]) && n.contains("違う")),
            "{o:?}"
        );
        assert!(!w.root().exists(), "check は写しを作らない");
    }

    /// 手元の変更があれば、写しを使わず・作らず、cargo で作って bin に直に置く
    #[test]
    fn local_changes_build_into_bin_directly() {
        let w = World::new();
        w.run(APPLY, &w.sys(Release::Good));
        let mark_before = std::fs::read(w.cache().join(MARK_NAME)).unwrap();
        let sys = w.sys_with(Release::Good, true);
        let (o, out) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Info, "{o:?}\n{out}");
        assert!(o.text.contains("commit していない変更"), "{o:?}");
        let (o, out) = w.run(DRY_RUN, &sys);
        assert_eq!(o.kind, Kind::Info, "{o:?}");
        assert!(
            out.contains("[dry-run] cargo build --release --locked"),
            "{out}"
        );
        assert!(out.contains(&format!("{KEY_ENV} は外す")), "{out}");
        assert!(builds(&sys).is_empty() && downloads(&sys).is_empty());
        assert!(versions(&sys).is_empty());

        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(
            o.text.contains("手元の変更から cargo で作って置いた"),
            "{o:?}"
        );
        let b = builds(&sys);
        assert_eq!(b.len(), 1);
        assert!(b[0].removes_env(KEY_ENV), "{:?}", b[0]);
        assert_eq!(
            b[0].env_value("RUSTUP_TOOLCHAIN").as_deref(),
            Some("1.99.1")
        );
        assert!(downloads(&sys).is_empty());
        for tool in TOOLS {
            assert_eq!(w.read(&w.bin(), tool), format!("{tool} key= cargo"));
        }
        // 写しと印には触らない
        assert_eq!(
            std::fs::read(w.cache().join(MARK_NAME)).unwrap(),
            mark_before
        );
        assert_eq!(w.read(&w.cache(), "pjp"), format!("pjp key={KEY}"));
        // 2 回目も作るが (cargo が作り直すかを決める)、bin と同じなら写さない
        let (o, _) = w.run(APPLY, &w.sys_with(Release::Good, true));
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(o.text.contains("bin と同じ"), "{o:?}");

        // cargo が無ければ、どの流し方でも failed
        let w = World::new();
        w.remove_cargo();
        for mode in [Mode::Check, DRY_RUN, APPLY] {
            let sys = w.sys_with(Release::Good, true);
            let (o, _) = w.run(mode, &sys);
            assert_eq!(o.kind, Kind::Failed, "{mode:?} {o:?}");
            assert!(o.text.contains("手元の変更は Release に無い"), "{o:?}");
            assert!(downloads(&sys).is_empty());
            assert!(!w.bin().exists() && !w.root().exists());
        }
    }

    /// 古い key の写しは、今の key と、ほかを新しい方から 2 つ残して消す
    #[test]
    fn prunes_old_keys_keeping_the_newest() {
        let w = World::new();
        w.run(APPLY, &w.sys(Release::Good));
        let keys = [
            "1111111111111111111111111111111111111111",
            "2222222222222222222222222222222222222222",
            "3333333333333333333333333333333333333333",
            "4444444444444444444444444444444444444444",
        ];
        for (i, k) in keys.iter().enumerate() {
            let mark = w.t.write(
                &format!("home/AppData/Local/dotfiles/pjp-tools/{k}/{MARK_NAME}"),
                &format!("key={k}\n"),
            );
            set_mtime(&mark, 1_000 * (i as u64 + 1));
        }
        // 印の無い写しは dir の時刻 (今。いちばん新しい)
        let fresh = "5555555555555555555555555555555555555555";
        std::fs::create_dir_all(w.root().join(fresh)).unwrap();
        // 今の key の印がいちばん古くても残す
        set_mtime(&w.cache().join(MARK_NAME), 500);
        // key の形でない名前には触らない
        std::fs::create_dir_all(w.root().join("notes")).unwrap();
        w.t.write("home/AppData/Local/dotfiles/pjp-tools/README.txt", "x");

        let sys = w.sys(Release::Good);
        w.run(Mode::Check, &sys);
        for k in keys {
            assert!(w.root().join(k).exists(), "check は消さない: {k}");
        }
        let (_, out) = w.run(DRY_RUN, &sys);
        let line = |k: &str| {
            format!(
                "[dry-run] 消す (古い key の写し): {}",
                w.root().join(k).display()
            )
        };
        for k in &keys[..3] {
            assert!(out.contains(&line(k)), "{k}\n{out}");
        }
        for k in [keys[3], fresh, KEY] {
            assert!(!out.contains(&line(k)), "{k}\n{out}");
        }
        for k in keys {
            assert!(w.root().join(k).exists(), "dry-run は消さない: {k}");
        }
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        for k in &keys[..3] {
            assert!(!w.root().join(k).exists(), "{k}");
        }
        for k in [keys[3], fresh, KEY, "notes", "README.txt"] {
            assert!(w.root().join(k).exists(), "{k}");
        }
        assert_eq!(stale_dirs(&w.root(), KEY), Vec::<PathBuf>::new());
    }

    #[test]
    fn refuses_without_workspace_git_or_key() {
        let w = World::new();
        std::fs::remove_dir_all(w.ws()).unwrap();
        let (o, _) = w.run(Mode::Check, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(o.text.contains("workspace が無い"), "{o:?}");

        let w = World::new();
        let sys =
            FakeSys::new(|c| panic!("打たない: {:?}", c.program)).with_program("pwsh", "pwsh");
        let (o, _) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(o.text.contains("git が見つからない"), "{o:?}");

        // rev-parse が落ちる・git status が落ちる
        for (fail_at, why) in [
            ("rev-parse", "not a git repository"),
            ("status", "確かめられない"),
        ] {
            let sys = FakeSys::new(move |c| {
                let args = c.args_lossy();
                if args.iter().any(|a| a == fail_at) {
                    return RunResult {
                        exit: Exit::Code(128),
                        output: vec!["fatal: not a git repository".to_string()],
                    };
                }
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![KEY.to_string()],
                }
            })
            .with_program("git", "git");
            let (o, _) = w.run(Mode::Check, &sys);
            assert_eq!(o.kind, Kind::Failed, "{fail_at}: {o:?}");
            assert!(o.text.contains(why), "{fail_at}: {o:?}");
        }

        // 作るときに channel を読めない
        let w = World::new();
        w.t.write(
            "g/dotfiles/nix/pkgs/pjp-tools/rust-toolchain.toml",
            "[toolchain]\n",
        );
        let sys = w.sys_with(Release::Good, true);
        let (o, _) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(o.text.contains("channel を読めない"), "{o:?}");
        assert!(builds(&sys).is_empty());
    }

    #[test]
    fn mark_round_trips_and_rejects_broken_ones() {
        let sums: BTreeMap<String, String> = exe_names()
            .into_iter()
            .enumerate()
            .map(|(i, n)| (n, format!("{i:064x}")))
            .collect();
        let m = Mark {
            key: KEY.to_string(),
            source: Source::Cargo,
            sums,
        };
        let text = m.render();
        assert!(
            text.starts_with(&format!("key={KEY}\nsource=cargo\n")),
            "{text}"
        );
        assert!(
            text.contains(&format!("{}={:064x}\n", exe_name("pjp-hub"), 1)),
            "{text}"
        );
        assert_eq!(Mark::parse(&text), Some(m.clone()));
        assert_eq!(Mark::parse(&text.replace('\n', "\r\n")), Some(m.clone()));
        let without_pjp: String = text
            .lines()
            .filter(|l| !l.starts_with(&format!("{}=", exe_name("pjp"))))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(Mark::parse(&without_pjp), None);
        assert_eq!(
            Mark::parse(&text.replace("source=cargo", "source=hand")),
            None
        );
        assert_eq!(
            Mark::parse(&text.replace(&format!("key={KEY}"), "key=abc")),
            None
        );
        assert_eq!(
            Mark::parse(&text.replace(&format!("{:064x}", 1), "xyz")),
            None
        );
        let release = Mark {
            source: Source::Release,
            ..m
        };
        assert_eq!(Mark::parse(&release.render()), Some(release));
    }

    #[test]
    fn reads_sha256_files() {
        let h = "ab".repeat(32);
        assert_eq!(parse_sha256(&format!("{h}  {ZIP_NAME}\n")), Some(h.clone()));
        assert_eq!(
            parse_sha256(&format!("{}  x\r\n", h.to_uppercase())),
            Some(h.clone())
        );
        assert_eq!(parse_sha256(&format!("\n{h}\n")), Some(h.clone()));
        assert_eq!(parse_sha256("<html>"), None);
        assert_eq!(parse_sha256(""), None);
        assert_eq!(parse_sha256(&"ab".repeat(31)), None);
    }

    #[test]
    fn classifies_download_results() {
        let r = |exit: Exit, lines: &[&str]| RunResult {
            exit,
            output: lines.iter().map(|l| l.to_string()).collect(),
        };
        assert_eq!(classify(&r(Exit::Code(0), &[])), Fetch::Done);
        assert_eq!(
            classify(&r(Exit::Code(1), &["status=404", "error=Not Found"])),
            Fetch::NotFound
        );
        assert_eq!(
            classify(&r(
                Exit::Code(1),
                &["status=503", "error=Service Unavailable"]
            )),
            Fetch::Failed("HTTP 503".to_string())
        );
        assert_eq!(
            classify(&r(
                Exit::Code(1),
                &["status=0", "error=No such host is known."]
            )),
            Fetch::Failed("No such host is known.".to_string())
        );
        let Fetch::Failed(why) = classify(&r(Exit::TimedOut, &[])) else {
            panic!("時間切れは落とせない")
        };
        assert!(why.contains("時間切れ"), "{why}");
        let Fetch::Failed(why) = classify(&r(Exit::Code(1), &["boom"])) else {
            panic!("status の行が無ければ落とせない")
        };
        assert!(why.contains("boom"), "{why}");
    }

    /// PowerShell に渡す script は ASCII だけ (引用符と文字コードに頼らない)。値は env で渡す
    #[test]
    fn scripts_are_ascii_and_read_values_from_env() {
        for s in [DOWNLOAD_SCRIPT, EXPAND_SCRIPT] {
            assert!(s.is_ascii(), "{s}");
            assert!(s.contains("$ErrorActionPreference = 'Stop'"), "{s}");
            assert!(s.contains("exit 1 }"), "{s}");
        }
        for env in [SHA_URL_ENV, SHA_OUT_ENV, ZIP_URL_ENV, ZIP_OUT_ENV] {
            assert!(DOWNLOAD_SCRIPT.contains(&format!("$env:{env} ")), "{env}");
        }
        assert!(DOWNLOAD_SCRIPT.contains("-UseBasicParsing"));
        assert!(DOWNLOAD_SCRIPT.contains("Tls12"));
        for env in [ZIP_ENV, DEST_ENV] {
            assert!(EXPAND_SCRIPT.contains(&format!("$env:{env} ")), "{env}");
        }
        assert!(EXPAND_SCRIPT.contains("Expand-Archive -LiteralPath"));
        let spec = powershell(Path::new("pwsh"), EXPAND_SCRIPT, 60);
        assert_eq!(
            spec.args_lossy(),
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                EXPAND_SCRIPT
            ]
        );
        assert_eq!(spec.timeout, Some(Duration::from_secs(60)));
        // pwsh 7 から受け継いだ PSModulePath を渡さない (Windows PowerShell 5.1 が pwsh の Expand-Archive を読んで落ちるため)
        assert!(spec.removes_env("PSModulePath"));
    }

    /// 本物の PowerShell (Windows PowerShell 5.1 と、あれば 7) で、手元の HTTP server から落とし (404 も見分け)、Expand-Archive で解く
    /// (Windows の CI)
    #[cfg(windows)]
    #[test]
    fn real_powershell_downloads_and_expands() {
        use crate::process::{RealSys, Sys};
        use std::io::{BufRead, BufReader, Write};
        let Some(first) = RealSys
            .which("powershell")
            .or_else(|| RealSys.which("pwsh"))
        else {
            return;
        };
        let t = TempDir::new("pjp-tools-real");
        let src = t.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("pjp.exe"), b"fake exe").unwrap();
        let zip_path = t.path().join(ZIP_NAME);
        let r = RealSys.run(
            &powershell(
                &first,
                "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; Compress-Archive -Path (Join-Path $env:T_SRC '*') -DestinationPath $env:T_ZIP",
                120,
            )
            .env("T_SRC", &src)
            .env("T_ZIP", &zip_path),
            &mut |_| {},
        );
        assert_eq!(r.exit, Exit::Code(0), "{:?}", r.output);
        let zip = std::fs::read(&zip_path).unwrap();
        let sha = format!("{}  {ZIP_NAME}\n", fsutil::sha256_bytes(&zip));
        // /<tag>/<asset> だけを答え、ほかは 404
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let tagged = format!("/{}/", tag(KEY));
        let served = (format!("{tagged}{ZIP_NAME}"), format!("{tagged}{SHA_NAME}"));
        let (zip_body, sha_body) = (zip.clone(), sha.into_bytes());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let Ok(clone) = s.try_clone() else { continue };
                let mut reader = BufReader::new(clone);
                let mut first_line = String::new();
                if reader.read_line(&mut first_line).is_err() {
                    continue;
                }
                loop {
                    let mut h = String::new();
                    match reader.read_line(&mut h) {
                        Ok(n) if n > 0 && h != "\r\n" => {}
                        _ => break,
                    }
                }
                let path = first_line.split_whitespace().nth(1).unwrap_or("");
                let (status, body) = if path == served.0 {
                    ("200 OK", zip_body.clone())
                } else if path == served.1 {
                    ("200 OK", sha_body.clone())
                } else {
                    ("404 Not Found", b"not found".to_vec())
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        let base = format!("http://127.0.0.1:{port}");
        for name in ["powershell", "pwsh"] {
            let Some(shell) = RealSys.which(name) else {
                continue;
            };
            let dir = t.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let fetch = |tagged: &str| {
                RealSys.run(
                    &powershell(&shell, DOWNLOAD_SCRIPT, 120)
                        .env(SHA_URL_ENV, format!("{base}{tagged}{SHA_NAME}"))
                        .env(SHA_OUT_ENV, dir.join(SHA_NAME))
                        .env(ZIP_URL_ENV, format!("{base}{tagged}{ZIP_NAME}"))
                        .env(ZIP_OUT_ENV, dir.join(ZIP_NAME)),
                    &mut |_| {},
                )
            };
            let r = fetch(&tagged);
            assert_eq!(classify(&r), Fetch::Done, "{name}: {r:?}");
            assert_eq!(std::fs::read(dir.join(ZIP_NAME)).unwrap(), zip, "{name}");
            assert_eq!(
                parse_sha256(&std::fs::read_to_string(dir.join(SHA_NAME)).unwrap()),
                Some(fsutil::sha256_bytes(&zip)),
                "{name}"
            );
            let r = fetch(&format!("/{TAG_PREFIX}000000000000/"));
            assert_eq!(classify(&r), Fetch::NotFound, "{name}: {r:?}");
            // 2 回目も上書きで通る
            for _ in 0..2 {
                let r = RealSys.run(
                    &powershell(&shell, EXPAND_SCRIPT, 120)
                        .env(ZIP_ENV, dir.join(ZIP_NAME))
                        .env(DEST_ENV, &dir),
                    &mut |_| {},
                );
                assert_eq!(r.exit, Exit::Code(0), "{name}: {:?}", r.output);
                assert_eq!(
                    std::fs::read(dir.join("pjp.exe")).unwrap(),
                    b"fake exe",
                    "{name}"
                );
            }
        }
    }
}
