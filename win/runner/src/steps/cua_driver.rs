//! cua-driver (order 97): Windows の dotfiles 段 2（画面設定）を Cua Driver MCP 経由で
//! 自動操作するためのバイナリ (`%LOCALAPPDATA%\Programs\cua-driver\cua-driver.exe` ほか 6 ファイル) と
//! Capability Manifest (`%USERPROFILE%\.config\cua-driver\dotfiles-gui.yaml`) を管理する。
//!
//! - `[tools] windowsCuaDriver = true`（グループ `all` の既定・`almost` / `minimum` では off）のとき:
//!   1. `win/cua-driver/Install-CuaDriver.ps1` で固定版のバイナリ 6 ファイルとユーザー PATH を揃える
//!   2. `%USERPROFILE%\.config\cua-driver\dotfiles-gui.yaml`（UTF-8 BOM なし・LF）を実ユーザーパス展開済みで生成し、
//!      記録つきコピー（`%LOCALAPPDATA%\dotfiles\state\cua-driver.deployed.json`）で配置する
//! - `[tools] windowsCuaDriver = false` のとき:
//!   - バイナリ導入は行わない（外部コマンドを打たない）
//!   - 以前この手順が配置した Capability Manifest が残っていれば安全に削除し、空になったディレクトリを掃除する
//!     （Windows 側で手編集されていれば消さずに知らせ、`--force` で削除できる）
//!
//! また、3 AI（`claude-files`・`agy-files`・`codex-config`）へ隔離配布する MCP 起動定義と
//! subagent 定義の生成関数をこのモジュールに集約する。

use super::linker::Linker;
use super::ps1::powershell_command;
use super::skill_deploy::prune_empty_dirs;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::link::is_link;
use crate::manifest::Roots;
use crate::process::{Exit, strip_ansi};
use crate::record::Records;
use crate::report::Kind;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// バイナリ導入スクリプト (repo 相対)
pub const SCRIPT_REL: &str = "win/cua-driver/Install-CuaDriver.ps1";
/// コピーの記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "cua-driver.deployed.json";
/// Capability Manifest の配置先 (`%USERPROFILE%` 相対)
pub const MANIFEST_REL: &str = ".config/cua-driver/dotfiles-gui.yaml";
/// subagent の名前 (Claude Code / Antigravity 共通)
pub const SUBAGENT_NAME: &str = "pjp-gui-setup";
/// Claude Code / Antigravity 向けの MCP サーバー名
pub const MCP_SERVER_NAME: &str = "cua-driver-dotfiles";
/// Codex CLI の `config.toml` 向けの MCP サーバー名 (TOML のベアキー)
pub const CODEX_MCP_SERVER_NAME: &str = "cua_driver_dotfiles";

const CHECK_SECS: u64 = 60;
const INSTALL_SECS: u64 = 300;
const HEADER_NEEDLE: &str = "Cua Driver (GitHub の Release、";

/// 3 AI 共通の MCP 起動引数 (`--text-only` で UIA ツリーのみ取得、スクリーンショット画像なし)
pub const MCP_ARGS: [&str; 3] = ["mcp", "--direct", "--text-only"];

/// 3 AI 共通の MCP 起動定義 (実ユーザーパス展開済み)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpConfig {
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(&'static str, String)>,
}

/// パス結合: `base` が Windows 形式（`\` を含むかドライブレターで始まる）または Windows 実行時は `\`、
/// それ以外（Linux テストの一時ディレクトリ等）は `/` で結合する。
pub(crate) fn join_native_path(base: &Path, segments: &[&str]) -> String {
    let raw = base.to_string_lossy();
    let is_win = cfg!(windows)
        || raw.contains('\\')
        || (raw.len() >= 2 && raw.as_bytes()[0].is_ascii_alphabetic() && raw.as_bytes()[1] == b':');
    let sep = if is_win { '\\' } else { '/' };
    let mut out = raw.trim_end_matches(['\\', '/']).to_string();
    for seg in segments {
        out.push(sep);
        out.push_str(seg);
    }
    out
}

/// YAML の二重引用符文字列として安全にエスケープする (`\`・`"`・制御文字)。
pub(crate) fn yaml_double_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `cua-driver.exe` の実パス文字列
pub fn exe_path_str(roots: &Roots) -> String {
    join_native_path(
        &roots.local_app_data,
        &["Programs", "cua-driver", "cua-driver.exe"],
    )
}

/// Capability Manifest YAML の実パス (`PathBuf`)
pub fn manifest_path(roots: &Roots) -> PathBuf {
    join_segments(&roots.user_profile, MANIFEST_REL)
}

/// Capability Manifest YAML の実パス文字列
pub fn manifest_path_str(roots: &Roots) -> String {
    join_native_path(
        &roots.user_profile,
        &[".config", "cua-driver", "dotfiles-gui.yaml"],
    )
}

/// 3 AI 共通の MCP 起動定義を組み立てる。
pub fn mcp_config(roots: &Roots) -> McpConfig {
    McpConfig {
        command: exe_path_str(roots),
        args: MCP_ARGS.iter().map(|s| (*s).to_string()).collect(),
        env: vec![
            ("CUA_DRIVER_PERMISSION_MODE", "bounded".to_string()),
            (
                "CUA_DRIVER_CAPABILITY_MANIFEST_FILE",
                manifest_path_str(roots),
            ),
            ("CUA_DRIVER_CAPABILITY_MANIFEST_APPROVED", "1".to_string()),
            ("CUA_DRIVER_RS_TELEMETRY_ENABLED", "false".to_string()),
        ],
    }
}

// dotfiles-ref.LINT.IfChange(cua-driver-manifest-yaml)
/// Capability Manifest (`dotfiles-gui.yaml`) を UTF-8 (BOM なし・LF) で生成する。
///
/// 実機検証済みの制約:
/// - UTF-8 BOM なし・LF 必須（BOM があると `serde_yaml` がエラー終了する）
/// - `resources.apps` の各エントリは `bundle_id` と `executable` のどちらか一方のみ宣言する
pub fn manifest_yaml(local_app_data: &Path) -> Vec<u8> {
    let link_picker = join_native_path(
        local_app_data,
        &["Programs", "link-picker", "link-picker.exe"],
    );
    let orca = join_native_path(local_app_data, &["Programs", "orca", "Orca.exe"]);
    let t3 = join_native_path(local_app_data, &["Programs", "T3 Code", "T3 Code.exe"]);
    let t3_beta = join_native_path(
        local_app_data,
        &["Programs", "T3 Code (Beta)", "T3 Code (Beta).exe"],
    );
    let onedrive = join_native_path(local_app_data, &["Microsoft", "OneDrive", "OneDrive.exe"]);

    let mut out = String::new();
    out.push_str("# dotfiles が生成する Cua Driver Capability Manifest (UTF-8 BOM なし・LF)\n");
    out.push_str("# 手で編集しないこと (再生成: dotfiles apply --steps cua-driver)\n");
    out.push_str("version: 3\n");
    out.push_str("expires_after: 1h\n");
    out.push_str("idle_timeout: 10m\n");
    out.push_str("resources:\n");
    out.push_str("  desktop:\n");
    out.push_str("    display: true\n");
    out.push_str("  apps:\n");

    let apps: [(&str, String, bool); 9] = [
        (
            "bundle_id",
            "windows.immersivecontrolpanel_cw5n1h2txyewy!Microsoft.Windows.ImmersiveControlPanel"
                .to_string(),
            true,
        ),
        (
            "executable",
            r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe".to_string(),
            false,
        ),
        (
            "executable",
            r"C:\Windows\System32\ApplicationFrameHost.exe".to_string(),
            false,
        ),
        ("bundle_id", "Claude_pzs8sxrjxfjjc!Claude".to_string(), true),
        ("executable", link_picker, true),
        ("executable", orca, true),
        ("executable", t3, true),
        ("executable", t3_beta, true),
        ("executable", onedrive, false),
    ];
    for (kind, val, launch) in apps {
        out.push_str(&format!("    - {kind}: {}\n", yaml_double_quoted(&val)));
        out.push_str(&format!("      launch: {launch}\n"));
        out.push_str("      windows: all\n");
        out.push_str("      terminate: deny\n");
    }

    out.push_str("allow:\n");
    out.push_str("  tools:\n");
    for tool in [
        "start_session",
        "get_session",
        "end_session",
        "check_permissions",
        "list_apps",
        "list_windows",
        "get_window_state",
        "verify_state",
        "launch_app",
        "bring_to_front",
        "click",
        "invoke_menu",
        "set_value",
        "type_text",
        "press_key",
        "scroll",
        "run_steps",
    ] {
        out.push_str(&format!("    - {tool}\n"));
    }

    out.push_str("deny:\n");
    out.push_str("  tools:\n");
    for tool in [
        "kill_app",
        "clipboard_read",
        "clipboard_write",
        "get_desktop_state",
        "run_script",
        "set_config",
        "install_extension",
        "get_browser_state",
        "browser_prepare",
        "browser_cdp",
        "start_recording",
        "stop_recording",
        "parse_visual_regions",
    ] {
        out.push_str(&format!("    - {tool}\n"));
    }

    out.into_bytes()
}
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/locals.tf:cua-driver-manifest-yaml)

/// subagent 共通の本文 (Claude Code / Antigravity で同じ安全規約・手順を共有)
const SUBAGENT_BODY: &str = "\
# pjp-gui-setup

Windows の dotfiles 段 2（画面設定）のうち、レジストリや CLI で変えられない設定項目を
Cua Driver MCP (`--direct --text-only` / `bounded` モード) 経由で安全に自動操作する専用 subagent。

## 安全規約

- **段 3（人）の操作は行わない:** サインイン・パスワード・PIN・2 段階認証・パスキー認証・UAC・再起動・支払い・課金・アカウント削除は一切操作しない。ログイン画面や認証プロンプトが出たら、その場で止まって親エージェントへ返す。
- **`--text-only` を維持する:** 画面読取は UIA ツリーのみで行う。スクリーンショット画像取得への切替や、Capability Manifest の緩和を無断で行わない。
- **許可リスト外アプリに触らない:** ホワイトリスト（Windows 設定・Claude Desktop・Link Picker・Orca・T3 Code・OneDrive）以外のウィンドウを操作しようとしない。未許可エラーや UIA ツリーから要素が取れない状態に当たったら、無理に座標クリック等へフォールバックせず、手動手順を添えて親エージェントへ返す。
- **秘密情報を出力しない:** 画面の UIA テキストに個人情報・メールアドレス・トークン・秘密が含まれる場合は、値をそのまま報告に書き写さない。

## 作業手順

1. 親エージェントから指定された対象項目（`pjp-dotfiles-gui-setup` skill の項目別レシピ）を確認する。
2. `start_session` でセッションを開始し、`list_windows` / `launch_app` / `get_window_state` で対象ウィンドウの UIA 状態を確認する。
3. 指定された設定変更のみを `click` / `set_value` / `invoke_menu` 等で最小限に実行し、`verify_state` または `get_window_state` で反映を確認する。
4. 作業後は必ず `end_session` でセッションを終了する。
5. 実施した操作と結果、および親エージェントが次に実行すべき検証コマンド（`dotfiles check --steps <id>`）を日本語で簡潔に返す。
";

/// Claude Code 向け subagent (`%USERPROFILE%\.claude\agents\pjp-gui-setup.md`) の本文を生成する (UTF-8 BOM なし・LF)。
pub fn claude_agent_md(roots: &Roots) -> Vec<u8> {
    let cfg = mcp_config(roots);
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&format!("name: {SUBAGENT_NAME}\n"));
    out.push_str("description: >-\n");
    out.push_str(
        "  Windows の dotfiles 段 2（画面設定）を Cua Driver MCP (--text-only / bounded) 経由で\n",
    );
    out.push_str(
        "  安全に自動操作する専用 subagent。pjp-dotfiles-gui-setup skill の手順で呼び出す。\n",
    );
    out.push_str("mcpServers:\n");
    out.push_str(&format!("  {MCP_SERVER_NAME}:\n"));
    out.push_str(&format!(
        "    command: {}\n",
        yaml_double_quoted(&cfg.command)
    ));
    out.push_str("    args:\n");
    for arg in &cfg.args {
        out.push_str(&format!("      - {}\n", yaml_double_quoted(arg)));
    }
    out.push_str("    env:\n");
    for (k, v) in &cfg.env {
        out.push_str(&format!("      {k}: {}\n", yaml_double_quoted(v)));
    }
    out.push_str("---\n\n");
    out.push_str(SUBAGENT_BODY);
    out.into_bytes()
}

/// Antigravity (`agy`) 向け subagent (`%USERPROFILE%\.gemini\config\agents\pjp-gui-setup\agent.md`) の
/// 本文を生成する (UTF-8 BOM なし・LF)。PR #444 (`pjp-chrome-browser/agent.md`) の frontmatter 形式に揃える。
pub fn agy_agent_md(roots: &Roots) -> Vec<u8> {
    let cfg = mcp_config(roots);
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&format!("name: {SUBAGENT_NAME}\n"));
    out.push_str("description: >-\n");
    out.push_str(
        "  Windows の dotfiles 段 2（画面設定）を Cua Driver MCP (--text-only / bounded) 経由で\n",
    );
    out.push_str(
        "  安全に自動操作する専用 subagent。pjp-dotfiles-gui-setup skill の手順で呼び出す。\n",
    );
    out.push_str("subagent: true\n");
    out.push_str("mainAgent: false\n");
    out.push_str("mcpServers:\n");
    out.push_str(&format!("  - name: {MCP_SERVER_NAME}\n"));
    out.push_str(&format!(
        "    command: {}\n",
        yaml_double_quoted(&cfg.command)
    ));
    out.push_str("    args:\n");
    for arg in &cfg.args {
        out.push_str(&format!("      - {}\n", yaml_double_quoted(arg)));
    }
    out.push_str("    env:\n");
    for (k, v) in &cfg.env {
        out.push_str(&format!("      {k}: {}\n", yaml_double_quoted(v)));
    }
    out.push_str("---\n\n");
    out.push_str(SUBAGENT_BODY);
    out.into_bytes()
}

/// Antigravity (`agy-files`) 向けに `%USERPROFILE%\.gemini\config\agents\pjp-gui-setup\agent.md` を
/// 配置または掃除する (`windowsCuaDriver = true` で配置、`false` で以前配置した分だけ安全削除＋空ディレクトリ掃除)。
/// `agy_files.rs` 側への変更を最小化するため、ロジックをここに置く。
pub(crate) fn sync_agy_agent(ctx: &mut Ctx, w: &mut Linker, dest_agents: &Path) {
    let dest_dir = dest_agents.join(SUBAGENT_NAME);
    let dest_file = dest_dir.join("agent.md");
    let label = format!("agents/{SUBAGENT_NAME}/agent.md");
    let key = dest_file.to_string_lossy().into_owned();

    if ctx.host.tool("windowsCuaDriver") {
        if is_link(dest_agents) {
            w.skip(
                ctx,
                format!(
                    "agents ({} がリンク。手でつないだ場所なので触らない)",
                    dest_agents.display()
                ),
            );
            return;
        }
        if is_link(&dest_dir) {
            w.skip(ctx, format!("agents/{SUBAGENT_NAME} (リンクがある)"));
            return;
        }
        if dest_dir.symlink_metadata().is_ok() && !dest_dir.is_dir() {
            w.skip(ctx, format!("agents/{SUBAGENT_NAME} (ファイルが既にある)"));
            return;
        }
        let bytes = agy_agent_md(&ctx.roots);
        w.copy_bytes(ctx, &bytes, &dest_file, &label);
        return;
    }

    // windowsCuaDriver = false: この手順が以前に記録つきで配置した pjp-gui-setup/agent.md があれば安全削除する
    let Some(recorded) = w.records.get(&key).map(str::to_string) else {
        return;
    };
    if is_link(dest_agents) || !dest_file.exists() || is_link(&dest_file) {
        if w.mode.writes() {
            w.records.remove(&key);
        } else {
            w.records_dirty = true;
        }
        return;
    }
    match fsutil::sha256_file(&dest_file) {
        Ok(have) if have == recorded || w.mode.force() => {
            match w.mode {
                Mode::Check => ctx.say(format!(
                    "消す (apply で): {label} (windowsCuaDriver = false)"
                )),
                Mode::DryRun { .. } => ctx.say(format!("[dry-run] 消す: {label}")),
                Mode::Apply { .. } => {
                    if let Err(e) = std::fs::remove_file(&dest_file) {
                        w.fail(ctx, format!("{label} を消せない ({e})"));
                        return;
                    }
                    w.records.remove(&key);
                    prune_empty_dirs(&dest_dir, dest_agents);
                    ctx.say(format!("消しました: {label} (windowsCuaDriver = false)"));
                }
            }
            w.tally.removed += 1;
        }
        Ok(_) => {
            w.skip(
                ctx,
                format!(
                    "{label} (windowsCuaDriver = false だが Windows 側で変わっているので消さない。要らなければ手で消すか dotfiles apply --steps agy-files --force)"
                ),
            );
        }
        Err(e) => w.fail(ctx, format!("{label} が読めない ({e})")),
    }
}

pub struct CuaDriver;

impl Step for CuaDriver {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "cua-driver",
            order: 97,
            title: "Cua Driver (MCP) の固定版バイナリと Capability Manifest を配置する (windowsCuaDriver = false なら manifest を掃除)",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let record_path = ctx.state_dir.join(RECORD_FILE);
        let mut records = match Records::load(&record_path) {
            Ok(r) => r,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![
                    Outcome::new(Kind::Failed, "cua-driver のコピーの記録が壊れている").note(e),
                ];
            }
        };

        if !ctx.host.tool("windowsCuaDriver") {
            return run_disabled(ctx, mode, &mut records, &record_path);
        }

        let bin_outcome = sync_binary(ctx, mode);
        let (manifest_outcome, records_dirty) = sync_manifest(ctx, mode, &mut records);
        if mode.writes()
            && let Err(e) = records.save_if_changed()
        {
            ctx.say(format!(
                "!! 記録を書けない: {} ({e})",
                record_path.display()
            ));
            return vec![
                bin_outcome,
                Outcome::new(
                    Kind::Failed,
                    format!("cua-driver のコピーの記録を書けない ({e})"),
                ),
            ];
        }
        let mut outcomes = vec![bin_outcome, manifest_outcome];
        if !mode.writes()
            && outcomes.iter().all(|o| o.kind == Kind::Ok)
            && (records_dirty || records.would_save())
        {
            outcomes.push(super::record_update_outcome());
        }
        outcomes
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        let record_path = ctx.state_dir.join(RECORD_FILE);
        if ctx.host.tool("windowsCuaDriver") {
            skip_if_all_ok_with_record(force, check_outcomes, &record_path)
        } else {
            let dest = manifest_path(&ctx.roots);
            if !force
                && !dest.exists()
                && !is_link(&dest)
                && !check_outcomes.is_empty()
                && check_outcomes.iter().all(|o| o.kind == Kind::Ok)
            {
                ApplyDecision::Skip
            } else {
                ApplyDecision::Run
            }
        }
    }
}

/// `windowsCuaDriver = false` のホスト: バイナリ導入は打たず、以前この手順が置いた manifest だけ掃除する。
fn run_disabled(
    ctx: &mut Ctx,
    mode: Mode,
    records: &mut Records,
    record_path: &Path,
) -> Vec<Outcome> {
    let dest = manifest_path(&ctx.roots);
    let key = dest.to_string_lossy().into_owned();
    let recorded = records.get(&key).map(str::to_string);
    let shown = dest.display().to_string();

    if !dest.exists() && !is_link(&dest) {
        let mut dirty = false;
        if recorded.is_some() {
            if mode.writes() {
                records.remove(&key);
                if let Err(e) = records.save_if_changed() {
                    return vec![Outcome::new(
                        Kind::Failed,
                        format!("cua-driver の記録を書けない ({e})"),
                    )];
                }
            } else {
                dirty = true;
            }
        }
        ctx.say("このホストでは windowsCuaDriver = false。manifest は未配置です");
        let mut out = vec![Outcome::new(
            Kind::Ok,
            "windowsCuaDriver = false (manifest は未配置)",
        )];
        if dirty {
            out.push(super::record_update_outcome());
        }
        return out;
    }

    if is_link(&dest) || dest.is_dir() {
        ctx.say(format!(
            "!! 飛ばす: {shown} (リンクまたはディレクトリがあるため触らない)"
        ));
        return vec![Outcome::new(
            Kind::Manual,
            format!("{shown} がリンクまたはディレクトリのため削除しない"),
        )];
    }

    let can_remove = match fsutil::sha256_file(&dest) {
        Ok(have) => recorded.as_deref() == Some(have.as_str()) || mode.force(),
        Err(e) => {
            ctx.say(format!("!! {shown} が読めない ({e})"));
            return vec![Outcome::new(
                Kind::Failed,
                format!("{shown} が読めない ({e})"),
            )];
        }
    };

    if !can_remove {
        let why = if recorded.is_some() {
            "Windows 側で変わっている"
        } else {
            "置いた記録が無い"
        };
        ctx.say(format!(
            "!! 残す: {shown} (windowsCuaDriver = false だが {why}。消すなら dotfiles apply --steps cua-driver --force)"
        ));
        return vec![
            Outcome::new(
                Kind::Manual,
                format!("windowsCuaDriver = false だが {shown} を消せない ({why})"),
            )
            .note("不要なら手で消すか、dotfiles apply --steps cua-driver --force で消す"),
        ];
    }

    match mode {
        Mode::Check => {
            ctx.say(format!(
                "消す (apply で): {shown} (windowsCuaDriver = false)"
            ));
            vec![Outcome::new(
                Kind::Fix,
                "windowsCuaDriver = false なのに Capability Manifest が残っている → apply で消す",
            )]
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] 消す: {shown}"));
            vec![Outcome::new(
                Kind::Fix,
                "[dry-run] windowsCuaDriver = false のため Capability Manifest を消す",
            )]
        }
        Mode::Apply { .. } => match std::fs::remove_file(&dest) {
            Ok(()) => {
                records.remove(&key);
                if let Some(parent) = dest.parent() {
                    let config_root = ctx.roots.user_profile.join(".config");
                    prune_empty_dirs(parent, &config_root);
                }
                if let Err(e) = records.save_if_changed() {
                    return vec![Outcome::new(
                        Kind::Failed,
                        format!("{} を書けない ({e})", record_path.display()),
                    )];
                }
                ctx.say(format!("消しました: {shown}"));
                vec![Outcome::new(
                    Kind::Ok,
                    "windowsCuaDriver = false のため Capability Manifest を消した",
                )]
            }
            Err(e) => {
                ctx.say(format!("!! {shown} を消せない ({e})"));
                vec![Outcome::new(
                    Kind::Failed,
                    format!("{shown} を消せない ({e})"),
                )]
            }
        },
    }
}

/// `Install-CuaDriver.ps1` を呼んでバイナリとユーザー PATH を確かめる・揃える。
fn sync_binary(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let script = ctx.repo_path(SCRIPT_REL);
    if !script.is_file() {
        let why = format!("{} が見つからない", script.display());
        ctx.say(format!("!! {why}"));
        return Outcome::new(Kind::Failed, why);
    }
    let Some(shell) = ctx
        .sys
        .which("pwsh")
        .or_else(|| ctx.sys.which("powershell"))
    else {
        ctx.say("!! pwsh も powershell も PATH に見つからない");
        return Outcome::new(
            Kind::Failed,
            "PowerShell (pwsh / powershell) が見つからないため Cua Driver を確かめられない",
        );
    };

    let script_str = script.to_string_lossy().into_owned();
    let check_spec = powershell_command(
        shell.clone(),
        &script_str,
        " -Check",
        Duration::from_secs(CHECK_SECS),
    );
    let check_res = ctx.sys.run(&check_spec, &mut |line| {
        ctx.say(strip_ansi(line));
    });
    let check_lines: Vec<String> = check_res.output.iter().map(|l| strip_ansi(l)).collect();
    let has_header = check_lines.iter().any(|l| l.contains(HEADER_NEEDLE));

    match check_res.exit {
        Exit::Code(0) if has_header => {
            return Outcome::new(
                Kind::Ok,
                "Windows の Cua Driver は固定した版・6 ファイル・ユーザー PATH に揃っている",
            );
        }
        Exit::Code(3) if has_header => match mode {
            Mode::Check => {
                return Outcome::new(
                    Kind::Missing,
                    "Windows の Cua Driver が入っていない → apply で固定した版を入れる",
                );
            }
            Mode::DryRun { .. } => {
                ctx.say("[dry-run] Install-CuaDriver.ps1 -IfMissing で固定した版を入れる");
                return Outcome::new(
                    Kind::Missing,
                    "[dry-run] Windows の Cua Driver を固定した版で入れる",
                );
            }
            Mode::Apply { .. } => {
                ctx.say(
                    "Windows に Cua Driver が入っていないので、固定した版を入れます (Install-CuaDriver.ps1 -IfMissing)。",
                );
                let spec = powershell_command(
                    shell,
                    &script_str,
                    " -IfMissing",
                    Duration::from_secs(INSTALL_SECS),
                );
                let r = ctx.sys.run(&spec, &mut |line| ctx.say(strip_ansi(line)));
                return match r.exit {
                    Exit::Code(0) => Outcome::new(
                        Kind::Ok,
                        "Windows に Cua Driver (固定した版・6 ファイル) を入れ、ユーザー PATH に追加した",
                    )
                    .note("新しい端末から cua-driver が PATH で引ける"),
                    Exit::TimedOut => Outcome::new(
                        Kind::Failed,
                        format!("Cua Driver の導入が {INSTALL_SECS} 秒で返らなかった"),
                    )
                    .note("PowerShell で Install-CuaDriver -IfMissing を打ち直す"),
                    _ => Outcome::new(Kind::Failed, "Cua Driver の導入に失敗した")
                        .note("上の出力を確認し、PowerShell で Install-CuaDriver を打ち直す"),
                };
            }
        },
        Exit::Code(1) if has_header => {
            let busy = check_lines
                .iter()
                .any(|l| l.contains("cua-driver 関連プロセスが") && l.contains("動いている"));
            match mode {
                Mode::Check => {
                    let mut o = Outcome::new(
                        if busy { Kind::Manual } else { Kind::Fix },
                        "Windows の Cua Driver が固定した版・6 ファイル・PATH と揃っていない → apply で揃える",
                    );
                    if busy {
                        o = o.note(
                            "cua-driver.exe 関連プロセスが動いているため上書きできない。セッションを終えてから dotfiles apply --steps cua-driver を流し直す",
                        );
                    }
                    return o;
                }
                Mode::DryRun { .. } => {
                    ctx.say("[dry-run] Install-CuaDriver.ps1 で固定した版に揃える");
                    return Outcome::new(
                        Kind::Fix,
                        "[dry-run] Windows の Cua Driver を固定した版に揃える",
                    );
                }
                Mode::Apply { .. } => {
                    if busy {
                        return Outcome::new(
                            Kind::Manual,
                            "cua-driver.exe が起動中のため上書きしない (セッション終了後に流し直す)",
                        )
                        .note("使用中のエージェントや Cua Driver セッションを終了してから Install-CuaDriver または dotfiles apply --steps cua-driver を実行する");
                    }
                    ctx.say(
                        "Windows の Cua Driver を固定した版に揃えます (Install-CuaDriver.ps1)。",
                    );
                    let spec = powershell_command(
                        shell,
                        &script_str,
                        "",
                        Duration::from_secs(INSTALL_SECS),
                    );
                    let r = ctx.sys.run(&spec, &mut |line| ctx.say(strip_ansi(line)));
                    let r_lines: Vec<String> = r.output.iter().map(|l| strip_ansi(l)).collect();
                    let r_busy = r_lines
                        .iter()
                        .any(|l| l.contains("動いていて置き換えられない"));
                    return match r.exit {
                        Exit::Code(0) => Outcome::new(
                            Kind::Ok,
                            "Windows の Cua Driver を固定した版・6 ファイル・ユーザー PATH に揃えた",
                        ),
                        Exit::Code(1) if r_busy => Outcome::new(
                            Kind::Manual,
                            "cua-driver.exe が起動中のため上書きしなかった (セッション終了後に流し直す)",
                        )
                        .note("使用中のセッションを終了してから dotfiles apply --steps cua-driver を実行する"),
                        Exit::TimedOut => Outcome::new(
                            Kind::Failed,
                            format!("Cua Driver の更新が {INSTALL_SECS} 秒で返らなかった"),
                        )
                        .note("PowerShell で Install-CuaDriver を打ち直す"),
                        _ => Outcome::new(Kind::Failed, "Cua Driver の更新に失敗した")
                            .note("上の出力を確認し、PowerShell で Install-CuaDriver を打ち直す"),
                    };
                }
            }
        }
        Exit::TimedOut => {
            return Outcome::new(
                Kind::Failed,
                format!("Install-CuaDriver.ps1 -Check が {CHECK_SECS} 秒で返らなかった"),
            );
        }
        _ => {}
    }
    Outcome::new(
        Kind::Failed,
        "Install-CuaDriver.ps1 -Check で Cua Driver の状態を確かめられなかった",
    )
    .note("PowerShell で Install-CuaDriver -Check を打って原因を確認する")
}

/// Capability Manifest YAML を記録つきコピーで配置する。
fn sync_manifest(ctx: &mut Ctx, mode: Mode, records: &mut Records) -> (Outcome, bool) {
    let dest = manifest_path(&ctx.roots);
    let shown = dest.display().to_string();
    if is_link(&dest) || dest.is_dir() {
        ctx.say(format!(
            "!! 飛ばす: {shown} (リンクまたはディレクトリがある)"
        ));
        return (
            Outcome::new(
                Kind::Manual,
                format!("{shown} がリンクまたはディレクトリのため上書きしない"),
            ),
            false,
        );
    }

    let want_bytes = manifest_yaml(&ctx.roots.local_app_data);
    let want = fsutil::sha256_bytes(&want_bytes);
    let key = dest.to_string_lossy().into_owned();
    let recorded = records.get(&key).map(str::to_string);
    let mut dirty = false;

    let copy = if !dest.exists() {
        true
    } else {
        match fsutil::sha256_file(&dest) {
            Err(e) => {
                ctx.say(format!("!! {shown} が読めない ({e})"));
                return (
                    Outcome::new(Kind::Failed, format!("{shown} が読めない ({e})")),
                    false,
                );
            }
            Ok(have) if have == want => {
                ctx.say(format!("同じです: {shown}"));
                if recorded.as_deref() != Some(want.as_str()) {
                    if mode.writes() {
                        records.set(&key, &want);
                    } else {
                        dirty = true;
                    }
                }
                return (
                    Outcome::new(
                        Kind::Ok,
                        "Capability Manifest (dotfiles-gui.yaml) は揃っている",
                    ),
                    dirty,
                );
            }
            Ok(have) if recorded.as_deref() == Some(have.as_str()) || mode.force() => false,
            Ok(_) => {
                let why = if recorded.is_some() {
                    "Windows 側で変わった"
                } else {
                    "置いた記録が無い"
                };
                ctx.say(format!(
                    "!! 飛ばす: {shown} (中身が違う。{why}。上書きするなら dotfiles apply --steps cua-driver --force)"
                ));
                return (
                    Outcome::new(
                        Kind::Manual,
                        format!("Capability Manifest の中身が違う ({why}) → --force で上書き"),
                    )
                    .note("dotfiles apply --steps cua-driver --force で再生成できる"),
                    false,
                );
            }
        }
    };

    let (kind, todo, done) = if copy {
        (Kind::Missing, "配置する", "配置しました")
    } else {
        (Kind::Fix, "上書きする", "上書きしました")
    };

    match mode {
        Mode::Check => {
            ctx.say(format!("{todo} (apply で): {shown}"));
            (
                Outcome::new(
                    kind,
                    "Capability Manifest (dotfiles-gui.yaml) が無い・違う → apply で配置する",
                ),
                dirty,
            )
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] {todo}: {shown}"));
            (
                Outcome::new(
                    kind,
                    "[dry-run] Capability Manifest (dotfiles-gui.yaml) を配置する",
                ),
                dirty,
            )
        }
        Mode::Apply { .. } => match fsutil::write_atomic(&dest, &want_bytes) {
            Ok(()) => {
                records.set(&key, &want);
                ctx.say(format!("{done}: {shown}"));
                (
                    Outcome::new(
                        Kind::Ok,
                        "Capability Manifest (dotfiles-gui.yaml) を配置した",
                    ),
                    dirty,
                )
            }
            Err(e) => {
                ctx.say(format!("!! {shown} を書けない ({e})"));
                (
                    Outcome::new(Kind::Failed, format!("{shown} を書けない ({e})")),
                    dirty,
                )
            }
        },
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - Capability Manifest YAML が UTF-8 (BOM なし・LF) で生成され、version: 3・expires_after: 1h・idle_timeout: 10m・
    //!   desktop.display: true・9 つの apps (各エントリは bundle_id と executable のどちらか一方のみ)・allow 17 tools・deny 13 tools を持つ
    //! - 3 AI 向け MCP 設定 (command / args / env 4 点) と Claude Code・Antigravity の subagent Markdown が正しい YAML frontmatter と実パス展開で生成される
    //! - windowsCuaDriver = true でバイナリと manifest が配置され、手編集衝突は --force で上書きできる
    //! - windowsCuaDriver = false では外部コマンドを呼ばず、以前配置した manifest と空ディレクトリを掃除する (手編集された manifest は保護)

    use super::*;
    use crate::host::{Groups, parse};
    use crate::process::RunResult;
    use crate::testutil::{FakeSys, TempDir};

    #[test]
    fn manifest_yaml_satisfies_constraints() {
        let bytes = manifest_yaml(Path::new(r"C:\Users\alice\AppData\Local"));
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "BOM を含めない");
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains('\r'), "LF のみ");
        assert!(text.ends_with('\n'));
        for needle in [
            "version: 3\n",
            "expires_after: 1h\n",
            "idle_timeout: 10m\n",
            "  desktop:\n    display: true\n",
            r#"bundle_id: "windows.immersivecontrolpanel_cw5n1h2txyewy!Microsoft.Windows.ImmersiveControlPanel""#,
            r#"executable: "C:\\Windows\\ImmersiveControlPanel\\SystemSettings.exe""#,
            r#"executable: "C:\\Windows\\System32\\ApplicationFrameHost.exe""#,
            r#"bundle_id: "Claude_pzs8sxrjxfjjc!Claude""#,
            r#"executable: "C:\\Users\\alice\\AppData\\Local\\Programs\\link-picker\\link-picker.exe""#,
            r#"executable: "C:\\Users\\alice\\AppData\\Local\\Programs\\orca\\Orca.exe""#,
            r#"executable: "C:\\Users\\alice\\AppData\\Local\\Programs\\T3 Code\\T3 Code.exe""#,
            r#"executable: "C:\\Users\\alice\\AppData\\Local\\Programs\\T3 Code (Beta)\\T3 Code (Beta).exe""#,
            r#"executable: "C:\\Users\\alice\\AppData\\Local\\Microsoft\\OneDrive\\OneDrive.exe""#,
        ] {
            assert!(text.contains(needle), "manifest に無い: {needle}\n{text}");
        }

        // 各 app エントリが bundle_id と executable を同時に持たないことを構造検査
        let apps_section = text
            .split("  apps:\n")
            .nth(1)
            .unwrap()
            .split("allow:\n")
            .next()
            .unwrap();
        let items: Vec<&str> = apps_section.split("    - ").skip(1).collect();
        assert_eq!(items.len(), 9, "{items:?}");
        for item in &items {
            let has_bundle = item.contains("bundle_id:");
            let has_exe = item.contains("executable:");
            assert!(
                has_bundle ^ has_exe,
                "bundle_id と executable は排他的であること: {item}"
            );
            assert!(item.contains("windows: all\n"), "{item}");
            assert!(item.contains("terminate: deny\n"), "{item}");
        }

        // allow 17 / deny 13 (Contract 0.10.0)
        let allow_section = text
            .split("allow:\n  tools:\n")
            .nth(1)
            .unwrap()
            .split("deny:\n")
            .next()
            .unwrap();
        assert_eq!(allow_section.lines().count(), 17);
        let deny_section = text.split("deny:\n  tools:\n").nth(1).unwrap();
        assert_eq!(deny_section.lines().count(), 13);
        assert!(
            deny_section.contains("    - browser_cdp\n"),
            "browser_cdp は明示 deny に含めること\n{deny_section}"
        );
        for retired in [
            "double_click",
            "right_click",
            "hotkey",
            "page",
            "zoom",
            "browser_navigate",
            "browser_click",
            "browser_type",
            "browser_select",
            "browser_dialog",
            "browser_set_input_files",
            "browser_download",
            "browser_pointer",
            "browser_motion_policy",
        ] {
            let line = format!("    - {retired}\n");
            assert!(
                !text.contains(&line),
                "Contract 0.10.0 の廃止ツールが含まれている: {retired}\n{text}"
            );
        }
    }

    #[test]
    fn generates_claude_and_agy_subagent_md() {
        let roots = Roots {
            user_profile: PathBuf::from(r"C:\Users\alice"),
            app_data: PathBuf::from(r"C:\Users\alice\AppData\Roaming"),
            local_app_data: PathBuf::from(r"C:\Users\alice\AppData\Local"),
        };
        let claude = String::from_utf8(claude_agent_md(&roots)).unwrap();
        assert!(!claude.contains('\r'));
        assert!(claude.starts_with("---\nname: pjp-gui-setup\n"));
        assert!(claude.contains("mcpServers:\n  cua-driver-dotfiles:\n"));
        assert!(claude.contains(
            r#"command: "C:\\Users\\alice\\AppData\\Local\\Programs\\cua-driver\\cua-driver.exe""#
        ));
        assert!(claude.contains(r#"- "--text-only""#));
        assert!(claude.contains(r#"CUA_DRIVER_PERMISSION_MODE: "bounded""#));
        assert!(claude.contains(
            r#"CUA_DRIVER_CAPABILITY_MANIFEST_FILE: "C:\\Users\\alice\\.config\\cua-driver\\dotfiles-gui.yaml""#
        ));
        assert!(claude.contains(r#"CUA_DRIVER_CAPABILITY_MANIFEST_APPROVED: "1""#));
        assert!(claude.contains(r#"CUA_DRIVER_RS_TELEMETRY_ENABLED: "false""#));

        let agy = String::from_utf8(agy_agent_md(&roots)).unwrap();
        assert!(!agy.contains('\r'));
        assert!(agy.starts_with("---\nname: pjp-gui-setup\n"));
        assert!(agy.contains("subagent: true\nmainAgent: false\n"));
        assert!(agy.contains("mcpServers:\n  - name: cua-driver-dotfiles\n"));
        assert!(agy.contains(
            r#"command: "C:\\Users\\alice\\AppData\\Local\\Programs\\cua-driver\\cua-driver.exe""#
        ));
    }

    #[test]
    fn step_deploys_when_enabled_and_prunes_manifest_when_disabled() {
        let t = TempDir::new("cua-driver-step");
        t.write("repo/win/cua-driver/Install-CuaDriver.ps1", "# stub\n");
        let roots = Roots::from_home(&t.path().join("home"));
        let manifest = manifest_path(&roots);

        let run_step = |mode: Mode, host_toml: &str, ps_code: i32| {
            let sys = FakeSys::new(move |_| RunResult {
                exit: Exit::Code(ps_code),
                output: vec![
                    "Cua Driver (GitHub の Release、C:\\Users\\u\\AppData\\Local\\Programs\\cua-driver)"
                        .to_string(),
                ],
            })
            .with_program("pwsh", "pwsh");
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: t.path().join("repo"),
                    roots: roots.clone(),
                    state_dir: t.path().join("state"),
                    host: parse(host_toml, Path::new("h.toml"), Groups::embedded().unwrap())
                        .unwrap(),
                    sys: &sys,
                    out: &mut out,
                };
                CuaDriver.run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        };

        // off かつ未配置: 外部コマンドを叩かず Ok
        let sys_never =
            FakeSys::new(|_| unreachable!("windowsCuaDriver=false ではコマンドを打たない"));
        let mut out = Vec::new();
        let o = {
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host: parse(
                    "group = \"almost\"\n",
                    Path::new("h.toml"),
                    Groups::embedded().unwrap(),
                )
                .unwrap(),
                sys: &sys_never,
                out: &mut out,
            };
            CuaDriver.run(&mut ctx, Mode::Check)
        };
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Ok);

        // on で apply: manifest 配置
        let (o, _) = run_step(
            Mode::Apply { force: false },
            "[tools]\nwindowsCuaDriver = true\n",
            0,
        );
        assert!(o.iter().all(|x| x.kind == Kind::Ok), "{o:?}");
        assert!(manifest.is_file());

        // 手編集すると衝突 (Manual)、--force で上書き
        std::fs::write(&manifest, "edited\n").unwrap();
        let (o, _) = run_step(
            Mode::Apply { force: false },
            "[tools]\nwindowsCuaDriver = true\n",
            0,
        );
        assert_eq!(o[1].kind, Kind::Manual, "{o:?}");
        let (o, _) = run_step(
            Mode::Apply { force: true },
            "[tools]\nwindowsCuaDriver = true\n",
            0,
        );
        assert!(o.iter().all(|x| x.kind == Kind::Ok), "{o:?}");

        // off に戻すと check は Fix、apply で manifest と空ディレクトリを掃除
        let (o, _) = run_step(Mode::Check, "group = \"almost\"\n", 0);
        assert_eq!(o[0].kind, Kind::Fix, "{o:?}");
        assert!(manifest.is_file());

        let (o, _) = run_step(Mode::Apply { force: false }, "group = \"almost\"\n", 0);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}");
        assert!(!manifest.exists());
        assert!(!manifest.parent().unwrap().exists());
    }

    #[test]
    fn real_ps1_contains_header_needle() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let ps1 = std::fs::read_to_string(repo.join(SCRIPT_REL)).unwrap();
        assert!(
            ps1.contains(HEADER_NEEDLE),
            "{SCRIPT_REL} に見出し '{HEADER_NEEDLE}' が無い"
        );
    }
}
