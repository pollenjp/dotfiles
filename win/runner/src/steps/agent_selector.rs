//! agent-selector (order 99): agent-selector (略語 c・cs・a・x、別名 claude-selector・agy-selector・codex-selector。
//! claude・agy・codex のコマンドと option を矢印キーで選んで起こす単一バイナリ) の exe を、clone の HEAD の
//! `nix/pkgs/agent-selector` に合う GitHub の Release から落として `%LOCALAPPDATA%\dotfiles\bin\agent-selector.exe` に置き、
//! 置き場をユーザーの PATH に足す (claude-accounts・agy-git・codex-git・pjp-tools と同じ置き場。win/README.md の
//! 「agent-selector (c / cs / a / x)」。dotfiles-private の docs/adr/132_agent_selector_*・docs/adr/135_*)。
//! cargo の無い PC (Build Tools と rustup を入れない minimum の PC) でも入る。
//!
//! 配布・キャッシュ・2 段フォールバック (`agent-selector-<key12>` → `v<VERSION>`)・検証 (`.sha256` と `--version` の `key=`)・
//! cargo フォールバック・安全配置・PATH 同期は [`release_bin::sync`] を使う。
//!
//! 既存ホストに残っている旧ファイル (`%LOCALAPPDATA%\dotfiles\bin\claude-selector.exe`・
//! `%LOCALAPPDATA%\dotfiles\state\claude-selector.built.json`・旧 cargo build 時代の
//! `%LOCALAPPDATA%\dotfiles\state\agent-selector.built.json`) がある場合は、`agent-selector.exe` が正しく配置できたあとに
//! `apply` で安全に掃除 (削除) する (配置に失敗したときは残す)。
//!
//! gate は `Gate::AnyTool(&["windowsClaudeCode", "windowsAgy", "windowsCodex"])` (3 エージェントのいずれかが on のホスト)。

use super::claude_accounts::BIN_DIR_REL;
use super::release_bin::{self, ReleaseBinSpec, exe_name as bin_exe_name};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo};
use crate::context::{Ctx, join_segments};
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// crate の置き場 (dotfiles の clone からの相対。`/` 区切り)
pub const CRATE_REL: &str = "nix/pkgs/agent-selector";
/// key ごとの写しの置き場 (`%LOCALAPPDATA%` からの相対)
pub const CACHE_REL: &str = "dotfiles/agent-selector";
/// Release の download の URL の根 (REST API は呼ばない)
pub const BASE_URL: &str = "https://github.com/pollenjp/dotfiles/releases/download";
/// Release の tag の頭 (後ろに key の頭 12 字)
pub const TAG_PREFIX: &str = "agent-selector-";
/// Release の asset (agent-selector.exe を root に入れた zip と、その sha256)
pub const ZIP_NAME: &str = "agent-selector-windows-x86_64.zip";
pub const SHA_NAME: &str = "agent-selector-windows-x86_64.zip.sha256";
/// 残す写しの数 (今の key を含む)
pub const KEEP: usize = 3;
/// 置く道具 (exe の名前は Windows なら `agent-selector.exe`)
pub const BIN_TOOLS: [&str; 1] = ["agent-selector"];
/// gate の対象となる道具の switch (いずれかが true なら on)
pub const TOOLS: &[&str] = &["windowsClaudeCode", "windowsAgy", "windowsCodex"];
/// exe に key を埋める環境変数 (`agent-selector --version` の `key=` の行。nix/pkgs/agent-selector)
pub const KEY_ENV: &str = "AGENT_SELECTOR_KEY";
/// 落とす PowerShell に値を渡す環境変数
pub const SHA_URL_ENV: &str = "DOTFILES_AGENT_SELECTOR_SHA_URL";
pub const SHA_OUT_ENV: &str = "DOTFILES_AGENT_SELECTOR_SHA_OUT";
pub const ZIP_URL_ENV: &str = "DOTFILES_AGENT_SELECTOR_ZIP_URL";
pub const ZIP_OUT_ENV: &str = "DOTFILES_AGENT_SELECTOR_ZIP_OUT";
/// 解く PowerShell に値を渡す環境変数
pub const ZIP_ENV: &str = "DOTFILES_AGENT_SELECTOR_ZIP";
pub const DEST_ENV: &str = "DOTFILES_AGENT_SELECTOR_DEST";
/// 旧 cargo build 方式の控え (`%LOCALAPPDATA%\dotfiles\state\` の下。apply で掃除する)
pub const LEGACY_AGENT_RECORD_FILE: &str = "agent-selector.built.json";
/// 旧 claude-selector の控え (`%LOCALAPPDATA%\dotfiles\state\` の下。apply で掃除する)
pub const LEGACY_RECORD_FILE: &str = "claude-selector.built.json";
/// PATH に足したときに添える文 (company グループ等でも共通で通る表現)
const NEW_TERMINAL: &str = "PATH は新しい端末から効く。herdr-app とその中の端末・動いているエージェントには効かないので、herdr-app を上げ直すか、新しい PowerShell で c / cs / a / x (agent-selector) を打つ";
/// bin 書き込み失敗時に添える文
const LOCKED_HINT: &str = "agent-selector を使っている端末があれば閉じてから dotfiles apply --steps agent-selector を流し直す";

/// .sha256 と zip を落とす (pjp-tools・launcher と同じ道具)。
pub const DOWNLOAD_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; try { if ($PSVersionTable.PSVersion.Major -lt 6) { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 }; Invoke-WebRequest -Uri $env:DOTFILES_AGENT_SELECTOR_SHA_URL -OutFile $env:DOTFILES_AGENT_SELECTOR_SHA_OUT -UseBasicParsing -TimeoutSec 20; Invoke-WebRequest -Uri $env:DOTFILES_AGENT_SELECTOR_ZIP_URL -OutFile $env:DOTFILES_AGENT_SELECTOR_ZIP_OUT -UseBasicParsing -TimeoutSec 300; exit 0 } catch { $err = $_; $status = 0; try { $p = $err.Exception.PSObject.Properties['Response']; if (($null -ne $p) -and ($null -ne $p.Value)) { $status = [int]$p.Value.StatusCode } } catch { $status = 0 }; Write-Output ('status=' + $status); Write-Output ('error=' + $err.Exception.Message); exit 1 }";

/// zip を写しの dir に解く (上書き)。
pub const EXPAND_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; try { Expand-Archive -LiteralPath $env:DOTFILES_AGENT_SELECTOR_ZIP -DestinationPath $env:DOTFILES_AGENT_SELECTOR_DEST -Force; exit 0 } catch { Write-Output ('error=' + $_.Exception.Message); exit 1 }";

/// `release_bin` 共通モジュールへ渡す agent-selector の配布仕様。
pub const SPEC: ReleaseBinSpec = ReleaseBinSpec {
    id: "agent-selector",
    workspace_rel: CRATE_REL,
    cache_rel: CACHE_REL,
    base_url: BASE_URL,
    tag_prefix: TAG_PREFIX,
    zip_name: ZIP_NAME,
    sha_name: SHA_NAME,
    tools: &BIN_TOOLS,
    entry_tool: "agent-selector",
    key_env: KEY_ENV,
    workflow_file: ".github/workflows/agent-selector-release.yml",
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

/// 置く exe の名前 (Windows は agent-selector.exe。ほかの OS の名前は試験のため)
pub fn exe_name() -> String {
    bin_exe_name("agent-selector")
}

/// 掃除する旧 exe の名前 (Windows は claude-selector.exe)
pub fn legacy_exe_name() -> String {
    bin_exe_name("claude-selector")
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

pub struct AgentSelector;

impl Step for AgentSelector {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agent-selector",
            order: 99,
            title: "agent-selector (c・cs・a・x。claude・agy・codex のコマンドと option を矢印キーで選んで起こす単一バイナリ) の exe を、clone の nix/pkgs/agent-selector に合う Release から落として (無く、cargo があれば作って) %LOCALAPPDATA%\\dotfiles\\bin に置き、ユーザーの PATH に足す (旧 claude-selector・旧控えも掃除する)",
            gate: Gate::AnyTool(TOOLS),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        vec![sync(ctx, mode)]
    }

    fn apply_decision(&self, ctx: &Ctx, _force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        release_bin::apply_decision(ctx, &SPEC, check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["bootstrap"]
    }
}

/// 旧ファイル (旧 claude-selector.exe・state\claude-selector.built.json・旧 cargo build 時代の state\agent-selector.built.json)
/// のうち存在するもの
fn existing_legacy_files(bin: &Path, state_dir: &Path) -> Vec<PathBuf> {
    [
        bin.join(legacy_exe_name()),
        state_dir.join(LEGACY_RECORD_FILE),
        state_dir.join(LEGACY_AGENT_RECORD_FILE),
    ]
    .into_iter()
    .filter(|p| p.exists())
    .collect()
}

/// 残っている旧ファイルの種類を表す短い文言
fn legacy_label(legacy: &[PathBuf], bin: &Path, state_dir: &Path) -> &'static str {
    let has_claude_selector = legacy
        .iter()
        .any(|p| *p == bin.join(legacy_exe_name()) || *p == state_dir.join(LEGACY_RECORD_FILE));
    let has_old_record = legacy
        .iter()
        .any(|p| *p == state_dir.join(LEGACY_AGENT_RECORD_FILE));
    match (has_claude_selector, has_old_record) {
        (true, true) => "旧 claude-selector と旧控え",
        (true, false) => "旧 claude-selector",
        (false, true) => "旧控え (agent-selector.built.json)",
        (false, false) => "旧ファイル",
    }
}

const APPLY_HINT: &str = " → dotfiles apply で揃える";

/// `release_bin::sync` の結果に旧ファイル掃除の判定・実行を重ねる
fn sync(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let mut outcome = release_bin::sync(ctx, mode, &SPEC);
    let bin = join_segments(&ctx.roots.local_app_data, BIN_DIR_REL);
    let legacy = existing_legacy_files(&bin, &ctx.state_dir);
    if legacy.is_empty() {
        return outcome;
    }
    let label = legacy_label(&legacy, &bin, &ctx.state_dir);
    match mode {
        Mode::Check => {
            for p in &legacy {
                ctx.say(format!("旧ファイルを掃除 (apply で): {}", p.display()));
            }
            attach_legacy_plan(&mut outcome, label);
        }
        Mode::DryRun { .. } => {
            for p in &legacy {
                ctx.say(format!("[dry-run] 削除: {}", p.display()));
            }
            attach_legacy_plan(&mut outcome, label);
        }
        Mode::Apply { .. } => {
            // 新 exe の配置に成功し、bin に agent-selector.exe が存在するときだけ旧ファイルを消す
            if outcome.kind != Kind::Ok || !bin.join(exe_name()).is_file() {
                return outcome;
            }
            let mut failed_any = false;
            for p in &legacy {
                match std::fs::remove_file(p) {
                    Ok(()) => ctx.say(format!("旧ファイルを削除: {}", p.display())),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => {
                        let msg = format!("旧ファイルを消せない: {} ({e})", p.display());
                        ctx.say(format!("!! {msg}"));
                        outcome.notes.push(msg);
                        failed_any = true;
                    }
                }
            }
            if failed_any {
                outcome.notes.push(
                    "旧 claude-selector を使っている端末があれば閉じてから dotfiles apply --steps agent-selector を流し直す"
                        .to_string(),
                );
                outcome.kind = Kind::Failed;
            }
        }
    }
    outcome
}

/// check / dry-run の Outcome に旧ファイル掃除の予定を足す
fn attach_legacy_plan(outcome: &mut Outcome, label: &str) {
    outcome.notes.push(format!("{label}を掃除する"));
    match outcome.kind {
        Kind::Ok => {
            outcome.kind = Kind::Fix;
            outcome
                .text
                .push_str(&format!(" / {label}を掃除{APPLY_HINT}"));
        }
        Kind::Missing | Kind::Fix => {
            if let Some(head) = outcome.text.strip_suffix(APPLY_HINT) {
                outcome.text = format!("{head} / {label}を掃除{APPLY_HINT}");
            } else {
                outcome.text.push_str(&format!(" / {label}を掃除"));
            }
        }
        Kind::Info | Kind::Failed | Kind::Manual | Kind::Off | Kind::Blocker => {}
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - gate は windowsClaudeCode・windowsAgy・windowsCodex のいずれかが true なら on (3 つとも false の minimum では off)
    //! - Release 配布 (第 1 段 `agent-selector-<key12>`): 写しが無いとき check は missing、dry-run は落とす URL 等を出し、
    //!   apply は .sha256 と zip を落として検証・展開・`agent-selector --version` の `key=` 検証を行い、印を付けて bin に置き PATH に足す。
    //!   cargo の無い minimum PC でもそのまま入る。2 回目の check / apply は落とさず・起こさず Ok
    //! - 第 2 段フォールバック: 第 1 段が 404 のとき `<repo>/VERSION` の `v<VERSION>` から落として検証・配置する
    //! - 検証失敗 (sha256 不一致・読めない .sha256・key 不一致): cargo があっても戻らず failed、既存の bin exe と旧ファイルを壊さない
    //! - Release 404・cargo あり: `cargo build --release --locked` (`RUSTUP_TOOLCHAIN` は crate の channel、`AGENT_SELECTOR_KEY=<key>`) で作って配置
    //! - Release 404・cargo なし: failed で直し方を案内し、旧ファイルを消さない
    //! - 旧 cargo build からの移行と旧 claude-selector の掃除:
    //!   - 既存の `bin\agent-selector.exe` (key なし)・`state\agent-selector.built.json`・`bin\claude-selector.exe`・`state\claude-selector.built.json` があるとき、
    //!     check は missing + 旧ファイル掃除予告 (key なしの note も付く)、dry-run は `[dry-run] 削除:` のみで残し、
    //!     apply で新 exe 配置後に 3 つの旧ファイルを削除する
    //!   - bin が最新でも旧ファイルが残っていれば check / dry-run は fix、apply で削除して次の check は Ok
    //!   - apply が失敗したときは旧ファイルを 1 つも消さない
    //! - 手元の変更 (`git status` が空でない): key の写しを使わず cargo で作って bin に直に置く (`AGENT_SELECTOR_KEY` は外す)
    //! - PowerShell スクリプトは ASCII のみ

    use super::*;
    use crate::fsutil;
    use crate::host::{Groups, HostValues, parse};
    use crate::manifest::Roots;
    use crate::process::{CommandSpec, Exit, RunResult};
    use crate::steps::release_bin::{MARK_NAME, Mark, Source};
    use crate::testutil::{FakeSys, TempDir};
    use std::cell::RefCell;
    use std::rc::Rc;

    const KEY: &str = "0123456789abcdef0123456789abcdef01234567";
    const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba98";
    const APPLY: Mode = Mode::Apply { force: false };
    const DRY_RUN: Mode = Mode::DryRun { force: false };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Release {
        Good,
        BadSha,
        BadShaFile,
        WrongKey,
        Missing,
        FallbackV1Good,
    }

    struct World {
        t: TempDir,
        reg: Rc<RefCell<String>>,
    }

    impl World {
        fn new() -> Self {
            let t = TempDir::new("agent-selector");
            t.write(
                "g/dotfiles/nix/pkgs/agent-selector/Cargo.toml",
                "[package]\nname = \"agent-selector\"\n",
            );
            t.write(
                "g/dotfiles/nix/pkgs/agent-selector/rust-toolchain.toml",
                "[toolchain]\nchannel = \"1.99.1\"\n",
            );
            t.write(
                &format!("home/.cargo/bin/cargo{}", std::env::consts::EXE_SUFFIX),
                "cargo",
            );
            World {
                t,
                reg: Rc::new(RefCell::new("C:\\Windows".to_string())),
            }
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn bin(&self) -> PathBuf {
            join_segments(&join_segments(&self.home(), "AppData/Local"), BIN_DIR_REL)
        }

        fn root(&self) -> PathBuf {
            join_segments(&self.home(), "AppData/Local/dotfiles/agent-selector")
        }

        fn cache(&self) -> PathBuf {
            self.root().join(KEY)
        }

        fn dest(&self) -> PathBuf {
            self.bin().join(exe_name())
        }

        fn legacy_dest(&self) -> PathBuf {
            self.bin().join(legacy_exe_name())
        }

        fn legacy_claude_record(&self) -> PathBuf {
            self.t.path().join("state").join(LEGACY_RECORD_FILE)
        }

        fn legacy_agent_record(&self) -> PathBuf {
            self.t.path().join("state").join(LEGACY_AGENT_RECORD_FILE)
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
                        assert_eq!(args.last().unwrap(), &format!("HEAD:{CRATE_REL}"));
                        return done(vec![KEY.to_string()]);
                    }
                    if args.iter().any(|a| a == "status") {
                        assert_eq!(args.last().unwrap(), CRATE_REL);
                        return done(if dirty {
                            vec![format!(" M {CRATE_REL}/src/app.rs")]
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
                    std::fs::write(out.join(exe_name()), format!("agent-selector key={k} cargo"))
                        .unwrap();
                    return done(vec!["   Compiling agent-selector v0.1.0".to_string()]);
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
                        Release::WrongKey => format!("zip key={OTHER}"),
                        _ => format!("zip key={KEY}"),
                    };
                    let sha = match release {
                        Release::BadSha => {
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
                    let k = zip
                        .split("key=")
                        .nth(1)
                        .unwrap()
                        .split_whitespace()
                        .next()
                        .unwrap();
                    std::fs::write(
                        Path::new(&dest).join(exe_name()),
                        format!("agent-selector key={k}"),
                    )
                    .unwrap();
                    return done(Vec::new());
                }
                if args == ["--version"] {
                    assert!(c.stdout_only, "--version は stdout だけを読む");
                    let text = std::fs::read_to_string(&c.program).unwrap();
                    let k = text
                        .split("key=")
                        .nth(1)
                        .unwrap_or("")
                        .split_whitespace()
                        .next()
                        .unwrap_or("");
                    return done(vec!["agent-selector 0.1.0".to_string(), format!("key={k}")]);
                }
                if let Some(new) = c.env_value("DOTFILES_USER_PATH_NEW") {
                    *reg.borrow_mut() = new;
                    return done(Vec::new());
                }
                if args
                    .last()
                    .is_some_and(|a| a.contains("DoNotExpandEnvironmentNames"))
                {
                    return done(vec![
                        "kind=ExpandString".to_string(),
                        format!("raw={}", reg.borrow()),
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
                AgentSelector.run(&mut ctx, mode)
            };
            assert_eq!(o.len(), 1, "{o:?}");
            (
                o.into_iter().next().unwrap(),
                String::from_utf8(out).unwrap(),
            )
        }

        fn mark(&self) -> Mark {
            Mark::parse_for(
                &std::fs::read_to_string(self.cache().join(MARK_NAME)).unwrap(),
                &SPEC.exe_names(),
            )
            .unwrap()
        }
    }

    fn calls(sys: &FakeSys, f: impl Fn(&CommandSpec) -> bool) -> Vec<CommandSpec> {
        sys.calls
            .borrow()
            .iter()
            .filter(|c| f(c))
            .cloned()
            .collect()
    }

    fn downloads(sys: &FakeSys) -> Vec<CommandSpec> {
        calls(sys, |c| c.env_value(ZIP_URL_ENV).is_some())
    }

    fn builds(sys: &FakeSys) -> Vec<CommandSpec> {
        calls(sys, |c| {
            c.args_lossy().first().is_some_and(|a| a == "build")
        })
    }

    #[test]
    fn info_and_gate() {
        let i = AgentSelector.info();
        assert_eq!((i.id, i.order), ("agent-selector", 99));
        assert_eq!(i.gate, Gate::AnyTool(TOOLS));
        assert!(i.ported);

        let groups = Groups::embedded().unwrap();
        let min = parse("group = \"minimum\"\n", Path::new("h.toml"), groups.clone()).unwrap();
        assert!(i.gate.off_reason(&min).is_some());

        for key in TOOLS {
            let extra = if *key == "windowsAgy" {
                "windowsNodejs = true\nwindowsChrome = true\n"
            } else {
                ""
            };
            let toml = format!("group = \"minimum\"\n[tools]\n{key} = true\n{extra}");
            let host = parse(&toml, Path::new("h.toml"), groups.clone()).unwrap();
            assert!(i.gate.off_reason(&host).is_none(), "{key}");
        }
    }

    #[test]
    fn tags_urls_and_ascii_scripts() {
        assert_eq!(tag(KEY), "agent-selector-0123456789ab");
        assert_eq!(
            asset_url(KEY, ZIP_NAME),
            "https://github.com/pollenjp/dotfiles/releases/download/agent-selector-0123456789ab/agent-selector-windows-x86_64.zip"
        );
        assert!(DOWNLOAD_SCRIPT.is_ascii());
        assert!(EXPAND_SCRIPT.is_ascii());
    }

    #[test]
    fn downloads_verifies_and_places_without_cargo() {
        let w = World::new();
        w.remove_cargo();
        let sys = w.sys(Release::Good);

        let (o, out) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Missing, "{o:?}\n{out}");
        assert!(o.text.contains("写しが無い"), "{o:?}");
        assert!(o.text.contains("PATH: 足す"), "{o:?}");

        let (o, out) = w.run(DRY_RUN, &sys);
        assert_eq!(o.kind, Kind::Missing, "{o:?}\n{out}");
        assert!(out.contains(&asset_url(KEY, ZIP_NAME)), "{out}");
        assert!(downloads(&sys).is_empty() && builds(&sys).is_empty());

        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o.text.contains("Release から落として置いた"), "{o:?}");
        assert!(o.text.contains("PATH: 足した"), "{o:?}");
        assert_eq!(downloads(&sys).len(), 1);
        assert!(builds(&sys).is_empty());
        assert_eq!(
            std::fs::read_to_string(w.dest()).unwrap(),
            format!("agent-selector key={KEY}")
        );
        let mark = w.mark();
        assert_eq!((mark.key.as_str(), mark.source), (KEY, Source::Release));
        assert_eq!(
            *w.reg.borrow(),
            format!("C:\\Windows;{}", w.bin().display())
        );

        // 2 回目は落とさず・作らず Ok
        let sys = w.sys(Release::Good);
        for mode in [Mode::Check, APPLY] {
            let (o, _) = w.run(mode, &sys);
            assert_eq!(o.kind, Kind::Ok, "{mode:?} {o:?}");
            assert!(o.text.contains("写しと同じ"), "{o:?}");
        }
        assert!(downloads(&sys).is_empty() && builds(&sys).is_empty());
    }

    #[test]
    fn falls_back_to_official_semver_release_on_404() {
        let w = World::new();
        w.remove_cargo();
        w.t.write("g/dotfiles/VERSION", "1.0.0\n");
        let sys = w.sys(Release::FallbackV1Good);
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o.text.contains("Release から落として置いた"), "{o:?}");
        let d = downloads(&sys);
        assert_eq!(d.len(), 2);
        assert_eq!(
            d[1].env_value(ZIP_URL_ENV).unwrap(),
            format!("{BASE_URL}/v1.0.0/{ZIP_NAME}")
        );
        assert!(builds(&sys).is_empty());
    }

    #[test]
    fn falls_back_to_cargo_when_release_missing() {
        let w = World::new();
        let sys = w.sys(Release::Missing);
        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o.text.contains("cargo で作って置いた"), "{o:?}");
        let b = builds(&sys);
        assert_eq!(b.len(), 1);
        assert_eq!(
            b[0].env_value("RUSTUP_TOOLCHAIN").as_deref(),
            Some("1.99.1")
        );
        assert_eq!(b[0].env_value(KEY_ENV).as_deref(), Some(KEY));
        let mark = w.mark();
        assert_eq!((mark.key.as_str(), mark.source), (KEY, Source::Cargo));
    }

    #[test]
    fn migration_replaces_old_exe_and_cleans_up_legacy_files() {
        let w = World::new();
        w.remove_cargo();
        // 旧 cargo build 時代の exe (key なし)・控え、旧 claude-selector.exe・控えが全部ある状態
        std::fs::create_dir_all(w.bin()).unwrap();
        std::fs::write(w.dest(), b"old-cargo-built-without-key").unwrap();
        std::fs::write(w.legacy_dest(), b"old-claude-selector").unwrap();
        std::fs::create_dir_all(w.t.path().join("state")).unwrap();
        std::fs::write(w.legacy_claude_record(), b"{\"version\":1}\n").unwrap();
        std::fs::write(w.legacy_agent_record(), b"{\"version\":1}\n").unwrap();

        let (o, out) = w.run(Mode::Check, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Missing, "{o:?}\n{out}");
        assert!(
            o.notes.iter().any(|n| n.contains("key を名乗らない")),
            "{o:?}"
        );
        assert!(
            o.text.contains("旧 claude-selector と旧控えを掃除"),
            "{o:?}"
        );
        assert!(w.legacy_dest().exists());
        assert!(w.legacy_claude_record().exists());
        assert!(w.legacy_agent_record().exists());

        let (o, out) = w.run(DRY_RUN, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Missing, "{o:?}\n{out}");
        assert!(out.contains("[dry-run] 削除:"), "{out}");
        assert!(w.legacy_dest().exists());
        assert!(w.legacy_claude_record().exists());
        assert!(w.legacy_agent_record().exists());

        let (o, out) = w.run(APPLY, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(
            std::fs::read_to_string(w.dest()).unwrap(),
            format!("agent-selector key={KEY}")
        );
        assert!(!w.legacy_dest().exists());
        assert!(!w.legacy_claude_record().exists());
        assert!(!w.legacy_agent_record().exists());

        // 次の check は Ok
        let (o, _) = w.run(Mode::Check, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
    }

    #[test]
    fn cleans_up_legacy_files_when_bin_is_already_current() {
        let w = World::new();
        w.run(APPLY, &w.sys(Release::Good));

        // 旧 claude-selector と旧 agent-selector.built.json だけが残っている
        std::fs::write(w.legacy_dest(), b"old-claude-selector").unwrap();
        std::fs::create_dir_all(w.t.path().join("state")).unwrap();
        std::fs::write(w.legacy_claude_record(), b"{\"version\":1}\n").unwrap();
        std::fs::write(w.legacy_agent_record(), b"{\"version\":1}\n").unwrap();

        let (o, out) = w.run(Mode::Check, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Fix, "{o:?}\n{out}");
        assert!(
            o.text
                .contains("旧 claude-selector と旧控えを掃除 → dotfiles apply で揃える"),
            "{o:?}"
        );

        let (o, out) = w.run(DRY_RUN, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Fix, "{o:?}\n{out}");
        assert!(out.contains("[dry-run] 削除:"), "{out}");
        assert!(w.legacy_dest().exists());

        let (o, out) = w.run(APPLY, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        assert!(!w.legacy_dest().exists());
        assert!(!w.legacy_claude_record().exists());
        assert!(!w.legacy_agent_record().exists());

        let (o, _) = w.run(Mode::Check, &w.sys(Release::Good));
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
    }

    #[test]
    fn keeps_legacy_files_and_existing_exe_when_apply_fails() {
        for release in [
            Release::BadSha,
            Release::BadShaFile,
            Release::WrongKey,
            Release::Missing,
        ] {
            let w = World::new();
            if release == Release::Missing {
                w.remove_cargo();
            }
            std::fs::create_dir_all(w.bin()).unwrap();
            std::fs::write(w.dest(), b"old-exe").unwrap();
            std::fs::write(w.legacy_dest(), b"old-claude-selector").unwrap();
            std::fs::create_dir_all(w.t.path().join("state")).unwrap();
            std::fs::write(w.legacy_claude_record(), b"{\"version\":1}\n").unwrap();
            std::fs::write(w.legacy_agent_record(), b"{\"version\":1}\n").unwrap();

            let sys = w.sys(release);
            let (o, out) = w.run(APPLY, &sys);
            assert_eq!(o.kind, Kind::Failed, "{release:?} {o:?}\n{out}");
            assert!(builds(&sys).is_empty(), "{release:?} cargo に戻らない");
            assert_eq!(std::fs::read(w.dest()).unwrap(), b"old-exe", "{release:?}");
            assert!(w.legacy_dest().exists(), "{release:?}");
            assert!(w.legacy_claude_record().exists(), "{release:?}");
            assert!(w.legacy_agent_record().exists(), "{release:?}");
        }
    }

    #[test]
    fn dirty_worktree_builds_with_cargo_without_key() {
        let w = World::new();
        // PATH が揃っていれば手元の変更の check は Info
        *w.reg.borrow_mut() = format!("C:\\Windows;{}", w.bin().display());
        let sys = w.sys_with(Release::Good, true);
        let (o, _) = w.run(Mode::Check, &sys);
        assert_eq!(o.kind, Kind::Info, "{o:?}");
        assert!(builds(&sys).is_empty());

        let (o, out) = w.run(APPLY, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}\n{out}");
        let b = builds(&sys);
        assert_eq!(b.len(), 1);
        assert!(b[0].env_value(KEY_ENV).is_none());
        assert!(!w.root().exists());
        assert_eq!(
            std::fs::read_to_string(w.dest()).unwrap(),
            "agent-selector key= cargo"
        );
    }
}
