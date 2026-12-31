//! tofu (order 89): OpenTofu + 自前 Go Provider 層を `dotfiles check` / `dotfiles apply` へ並走統合する。
//!
//! - ローカル配線はすべて `%LOCALAPPDATA%\dotfiles\tofu\` 配下に閉じ込め、repo 作業ツリーを汚染しない:
//!   - `tofurc`: `filesystem_mirror` で `registry.opentofu.org/pollenjp/windotfiles` を完全オフライン解決
//!   - `data/`: `TF_DATA_DIR`
//!   - `terraform.tfstate`: マシン固有ローカル State (`-state=...`)
//! - `ModifyPlan` が `[DOTFILES_CONFLICT_3WAY]` を返したときは `Kind::Manual` として diff と解決 3 択を案内する。
//! - `tofu plan -out=<work_root>/plan.tfplan` + `tofu show -json` で純粋な削除予定 (`actions == ["delete"]`) を抽出し、
//!   拡張可能な [`DestroyGuard`] 機構で `[段 2: 画面]` 撤去前提条件（例: Link Picker が既定ブラウザのまま）を検証する。
//! - ホスト別 `main.tf` で `pilot_steps = [...]` に宣言された既存手順 ID を抽出し、
//!   `runner` 側で該当手順を自動スキップ (`Kind::Info`) することで二重管理を構造的に防止する。
//! - `dotfiles tofu init`（`minimum` 雛形生成）・`dotfiles tofu state list` / `state rm`・`dotfiles import tofu [<addr>]`（現地値逆取り込み）の実装もここに集約する。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::manifest::Roots;
use crate::process::{CommandSpec, Exit, strip_ansi};
use crate::report::Kind;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

// dotfiles-ref.LINT.IfChange(supported-pilot-steps)
/// `win/tofu/modules/base` がサポートするストランギュラー移行対象の手順 ID 一覧 (昇順ソート済み・`StepInfo::id` と 1:1 対応)。
pub const SUPPORTED_PILOT_STEPS: &[&str] = &[
    "agy",
    "agy-keybindings",
    "agy-op-reason-skill",
    "alt-tab",
    "ask-reason",
    "aws-cli",
    "cc-pages",
    "claude-env",
    "claude-footer-links",
    "claude-model-settings",
    "claude-statusline",
    "claude-t3",
    "claude-tokens",
    "codex-op-reason-skill",
    "cua-driver",
    "discord",
    "fzf",
    "gcloud",
    "gemini-desktop",
    "ghq",
    "github-tokens",
    "glab",
    "hc-core-at-logon",
    "herdr-app-keys",
    "herdr-app-mods",
    "international",
    "line",
    "link-picker",
    "mise",
    "mise-shims-path",
    "mupdf",
    "notion",
    "notion-app",
    "ntn",
    "op-cli",
    "op-reason-skill",
    "orca",
    "orca-cli-path",
    "orca-settings",
    "pjpd",
    "pr-assignee",
    "privacy-user",
    "slack",
    "starship",
    "t3-code",
    "t3-code-settings",
    "terminal",
    "thorium",
    "treesize",
];
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/locals.tf:supported-pilot-steps, win/tofu/e2e/internal/config/config.go:supported-pilot-steps)

/// 自前 Go Provider のレジストリアドレス
pub const PROVIDER_ADDRESS: &str = "registry.opentofu.org/pollenjp/windotfiles";
/// base モジュールの repo 相対パス
pub const BASE_MODULE_REL: &str = "win/tofu/modules/base";

// dotfiles-ref.LINT.IfChange(windotfiles-provider-version)
/// 自前 Go Provider の版
pub const PROVIDER_VERSION: &str = "0.1.0";
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/versions.tf:windotfiles-provider-version, win/tofu/modules/vscode/versions.tf:windotfiles-provider-version, win/tofu/templates/minimum/main.tf.tmpl:windotfiles-provider-version, .github/workflows/win-tofu.yml:windotfiles-provider-version)
// dotfiles-ref.LINT.IfChange(windotfiles-conflict-marker)
/// Provider の 3-way 衝突エラーマーカー
pub const CONFLICT_MARKER: &str = "[DOTFILES_CONFLICT_3WAY]";
// dotfiles-ref.LINT.ThenChange(win/tofu/provider/internal/backend/conflict.go:windotfiles-conflict-marker)
/// minimum 雛形テンプレート (repo 相対)
pub const MINIMUM_TEMPLATE_REL: &str = "win/tofu/templates/minimum/main.tf.tmpl";

/// `dotfiles import tofu` を PR にする手順の値
pub const PR: super::import_pr::PrPlan = super::import_pr::PrPlan {
    id: "tofu",
    worktree_rel: ".herdr/worktrees/dotfiles/tofu-import",
    branch: "chore/tofu-import",
    commit_message: "chore: OpenTofu 管理ファイルの現地変更を取り込む",
    paths: &["win/tofu"],
    marker: MINIMUM_TEMPLATE_REL,
};

const INIT_SECS: u64 = 120;
const PLAN_SECS: u64 = 300;
const SHOW_SECS: u64 = 60;
const APPLY_SECS: u64 = 600;
const STATE_RM_SECS: u64 = 120;
const GUARD_PS_SECS: u64 = 30;

/// ホスト別 OpenTofu 構成 (`main.tf`) の解決結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TofuSource {
    /// 単一の `main.tf` ディレクトリが決定した
    Dir(PathBuf),
    /// ローカルと dotfiles-private の両方に `main.tf` がある (衝突のため apply 停止)
    Both { local: PathBuf, private: PathBuf },
    /// まだ `main.tf` が無い (未移行ホスト)
    Missing { local: PathBuf, private: PathBuf },
}

/// ローカル OpenTofu 作業ルート (`%LOCALAPPDATA%\dotfiles\tofu`)
pub fn tofu_work_root(roots: &Roots) -> PathBuf {
    join_segments(&roots.local_app_data, "dotfiles/tofu")
}

/// ローカル filesystem mirror のルート (`%LOCALAPPDATA%\dotfiles\tofu\mirror`)
pub fn mirror_root(roots: &Roots) -> PathBuf {
    tofu_work_root(roots).join("mirror")
}

/// 現在の OS/Arch に合わせた filesystem mirror 内の自前 Provider バイナリパス
pub fn provider_binary_path(roots: &Roots) -> PathBuf {
    let os_arch = if cfg!(windows) {
        "windows_amd64"
    } else {
        "linux_amd64"
    };
    let exe_name = format!(
        "terraform-provider-windotfiles_v{PROVIDER_VERSION}{}",
        std::env::consts::EXE_SUFFIX
    );
    join_segments(
        &mirror_root(roots),
        &format!(
            "registry.opentofu.org/pollenjp/windotfiles/{PROVIDER_VERSION}/{os_arch}/{exe_name}"
        ),
    )
}

/// Provider ビルドメタデータ (`%LOCALAPPDATA%\dotfiles\tofu\provider-build.json`)
pub fn provider_build_meta_path(roots: &Roots) -> PathBuf {
    tofu_work_root(roots).join("provider-build.json")
}

/// ホスト `tofu_dir` ごとに前回 `tofu init` 成功時の Provider バイナリ SHA-256 を記録するファイル
pub fn provider_lock_sync_path(roots: &Roots) -> PathBuf {
    tofu_work_root(roots).join("lock-sync.json")
}

/// 自動生成する `.tofurc` (`%LOCALAPPDATA%\dotfiles\tofu\tofurc`)
pub fn tofurc_path(roots: &Roots) -> PathBuf {
    tofu_work_root(roots).join("tofurc")
}

/// ローカル `TF_DATA_DIR` (`%LOCALAPPDATA%\dotfiles\tofu\data`)
pub fn tf_data_dir(roots: &Roots) -> PathBuf {
    tofu_work_root(roots).join("data")
}

/// ローカル State (`%LOCALAPPDATA%\dotfiles\tofu\terraform.tfstate`)
pub fn state_file_path(roots: &Roots) -> PathBuf {
    tofu_work_root(roots).join("terraform.tfstate")
}

/// ローカル `minimum` ホスト用 `main.tf` 配置ディレクトリ (`%USERPROFILE%\.config\dotfiles\tofu`)
pub fn local_tofu_dir(user_profile: &Path) -> PathBuf {
    join_segments(user_profile, ".config/dotfiles/tofu")
}

/// dotfiles-private 側のホスト別 `main.tf` 配置ディレクトリ (`dotfiles-private\win\hosts\<user>@<pc>`)
pub fn private_tofu_dir(ctx: &Ctx) -> PathBuf {
    let user = ctx
        .sys
        .env("USERNAME")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    let pc = ctx
        .sys
        .env("COMPUTERNAME")
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "host".to_string());
    join_segments(
        &ctx.sibling("dotfiles-private"),
        &format!("win/hosts/{user}@{pc}"),
    )
}

/// ホスト別 `main.tf` の場所を解決する。
pub fn resolve_source(ctx: &Ctx, explicit: Option<&Path>) -> TofuSource {
    if let Some(dir) = explicit {
        if dir.join("main.tf").is_file() {
            return TofuSource::Dir(dir.to_path_buf());
        }
        return TofuSource::Missing {
            local: dir.to_path_buf(),
            private: private_tofu_dir(ctx),
        };
    }
    let local = local_tofu_dir(&ctx.roots.user_profile);
    let private = private_tofu_dir(ctx);
    let has_local = local.join("main.tf").is_file();
    let has_private = private.join("main.tf").is_file();
    match (has_local, has_private) {
        (true, true) => TofuSource::Both { local, private },
        (true, false) => TofuSource::Dir(local),
        (false, true) => TofuSource::Dir(private),
        (false, false) => TofuSource::Missing { local, private },
    }
}

/// 指定された手順 ID が `win/tofu/modules/base` の `supported_pilot_steps` に含まれるか。
pub fn is_supported_pilot_step(id: &str) -> bool {
    SUPPORTED_PILOT_STEPS.binary_search(&id).is_ok()
}

/// 抽出した `pilot_steps` を `(対応済み, 未対応)` に振り分ける (それぞれの出現順を維持)。
pub fn partition_pilot_steps(ids: &[String]) -> (Vec<String>, Vec<String>) {
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    for id in ids {
        if is_supported_pilot_step(id) {
            known.push(id.clone());
        } else {
            unknown.push(id.clone());
        }
    }
    (known, unknown)
}

#[derive(Debug, PartialEq, Eq)]
enum HclToken<'a> {
    Ident(&'a str),
    Str(String),
    Assign,
    LBracket,
    RBracket,
    Other,
}

fn is_hcl_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_hcl_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// `main.tf` を軽量レキシカルスキャンし、コメント (`#`・`//`・`/* ... */`)・ヒアドキュメント (`<<EOF` / `<<-EOF`)・
/// 文字列リテラル内の偽マッチを除外したトークン列を返す。
fn tokenize_hcl(src: &str) -> Vec<HclToken<'_>> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut tokens = Vec::new();

    while i < len {
        let b = bytes[i];
        // 空白・改行
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // `#` 行コメント
        if b == b'#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // `//` 行コメント・`/* ... */` ブロックコメント
        if b == b'/' && i + 1 < len {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(len);
                continue;
            }
        }
        // ヒアドキュメント `<<IDENT` / `<<-IDENT`
        if b == b'<' && i + 1 < len && bytes[i + 1] == b'<' {
            let mut j = i + 2;
            let indented = j < len && bytes[j] == b'-';
            if indented {
                j += 1;
            }
            let marker_start = j;
            if j < len && is_hcl_ident_start(bytes[j]) {
                while j < len && is_hcl_ident_continue(bytes[j]) {
                    j += 1;
                }
                let marker = &src[marker_start..j];
                // 現在行の末尾まで進める
                while j < len && bytes[j] != b'\n' {
                    j += 1;
                }
                if j < len {
                    j += 1;
                }
                // 終端マーカー行まで読み飛ばす
                while j < len {
                    let line_start = j;
                    while j < len && bytes[j] != b'\n' {
                        j += 1;
                    }
                    let line = src[line_start..j].trim_end_matches('\r');
                    let candidate = if indented { line.trim_start() } else { line };
                    if j < len {
                        j += 1;
                    }
                    if candidate == marker {
                        break;
                    }
                }
                i = j;
                tokens.push(HclToken::Other);
                continue;
            }
        }
        // ダブルクォート文字列リテラル (`\"`・`\\` エスケープおよび `${...}` 補間対応)
        if b == b'"' {
            i += 1;
            let mut buf = String::new();
            let mut interp_depth = 0usize;
            while i < len {
                let ch_b = bytes[i];
                if interp_depth == 0 {
                    if ch_b == b'\\' && i + 1 < len {
                        let esc = bytes[i + 1];
                        match esc {
                            b'"' => buf.push('"'),
                            b'\\' => buf.push('\\'),
                            b'n' => buf.push('\n'),
                            b'r' => buf.push('\r'),
                            b't' => buf.push('\t'),
                            other => {
                                buf.push('\\');
                                buf.push(char::from(other));
                            }
                        }
                        i += 2;
                        continue;
                    }
                    if ch_b == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
                        // `$$` エスケープでなければ補間開始
                        if !(i > 0 && bytes[i - 1] == b'$') {
                            interp_depth = 1;
                            buf.push_str("${");
                            i += 2;
                            continue;
                        }
                    }
                    if ch_b == b'"' {
                        i += 1;
                        break;
                    }
                    let ch = src[i..].chars().next().unwrap_or('\0');
                    buf.push(ch);
                    i += ch.len_utf8().max(1);
                } else {
                    if ch_b == b'"' {
                        buf.push('"');
                        i += 1;
                        while i < len {
                            if bytes[i] == b'\\' && i + 1 < len {
                                buf.push('\\');
                                buf.push(char::from(bytes[i + 1]));
                                i += 2;
                                continue;
                            }
                            let inner_ch = src[i..].chars().next().unwrap_or('\0');
                            buf.push(inner_ch);
                            i += inner_ch.len_utf8().max(1);
                            if inner_ch == '"' {
                                break;
                            }
                        }
                        continue;
                    }
                    if ch_b == b'{' {
                        interp_depth += 1;
                    } else if ch_b == b'}' {
                        interp_depth -= 1;
                    }
                    let ch = src[i..].chars().next().unwrap_or('\0');
                    buf.push(ch);
                    i += ch.len_utf8().max(1);
                }
            }
            tokens.push(HclToken::Str(buf));
            continue;
        }
        // 識別子
        if is_hcl_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_hcl_ident_continue(bytes[i]) {
                i += 1;
            }
            tokens.push(HclToken::Ident(&src[start..i]));
            continue;
        }
        // 単独代入 `=` (`==`・`=>` は除外)
        if b == b'=' {
            if i + 1 < len && (bytes[i + 1] == b'=' || bytes[i + 1] == b'>') {
                i += 2;
                tokens.push(HclToken::Other);
            } else {
                i += 1;
                tokens.push(HclToken::Assign);
            }
            continue;
        }
        if b == b'!' && i + 1 < len && bytes[i + 1] == b'=' {
            i += 2;
            tokens.push(HclToken::Other);
            continue;
        }
        if b == b'[' {
            i += 1;
            tokens.push(HclToken::LBracket);
            continue;
        }
        if b == b']' {
            i += 1;
            tokens.push(HclToken::RBracket);
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or('\0');
        i += ch.len_utf8().max(1);
        tokens.push(HclToken::Other);
    }

    tokens
}

/// `main.tf` から `pilot_steps = [...]` の文字列配列を抽出する（二重管理防止用）。
/// - 行コメント (`#`・`//`)・ブロックコメント (`/* ... */`)・ヒアドキュメント・他属性の文字列リテラルをすべて無視する。
/// - 複数行配列・末尾カンマ・複数ブロックに対応し、出現順を保ったまま重複を除去して返す。
pub fn extract_pilot_steps(main_tf_text: &str) -> Vec<String> {
    let tokens = tokenize_hcl(main_tf_text);
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut idx = 0usize;

    while idx + 2 < tokens.len() {
        if tokens[idx] == HclToken::Ident("pilot_steps")
            && tokens[idx + 1] == HclToken::Assign
            && tokens[idx + 2] == HclToken::LBracket
        {
            idx += 3;
            let mut bracket_depth = 1usize;
            while idx < tokens.len() && bracket_depth > 0 {
                match &tokens[idx] {
                    HclToken::LBracket => bracket_depth += 1,
                    HclToken::RBracket => bracket_depth -= 1,
                    HclToken::Str(s) if bracket_depth == 1 => {
                        let val = s.trim();
                        if !val.is_empty() && seen.insert(val.to_string()) {
                            result.push(val.to_string());
                        }
                    }
                    _ => {}
                }
                idx += 1;
            }
            continue;
        }
        idx += 1;
    }

    result
}

/// ローカル `.tofurc` (`filesystem_mirror`) を生成する。
pub fn render_tofurc(mirror: &Path) -> String {
    let hcl_path = mirror.to_string_lossy().replace('\\', "/");
    format!(
        "provider_installation {{\n  filesystem_mirror {{\n    path    = \"{hcl_path}\"\n    include = [\"registry.opentofu.org/pollenjp/*\"]\n  }}\n  direct {{\n    exclude = [\"registry.opentofu.org/pollenjp/*\"]\n  }}\n}}\n"
    )
}

// ---------------------------------------------------------------------------
// OpenTofu モジュール `source` 相対パス計算 (Windows 絶対パス `C:/...` 対策)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum PathRoot {
    /// Windows ドライブレター (大文字 1 文字、例: `'C'`)
    Drive(char),
    /// UNC パス (`//server/share` を小文字正規化して比較)
    Unc(String, String),
    /// POSIX ルート (`/`)
    Posix,
    /// 相対パス
    Relative,
}

fn split_normalized_path(raw: &str) -> (PathRoot, Vec<String>) {
    let s = raw.replace('\\', "/");
    let bytes = s.as_bytes();
    let (root, rest) = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = char::from(bytes[0]).to_ascii_uppercase();
        let after = s[2..].trim_start_matches('/');
        (PathRoot::Drive(drive), after)
    } else if let Some(after_slashes) = s.strip_prefix("//") {
        let mut parts = after_slashes.splitn(3, '/');
        let host = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        let tail = parts.next().unwrap_or("");
        if !host.is_empty() && !share.is_empty() {
            (
                PathRoot::Unc(host.to_ascii_lowercase(), share.to_ascii_lowercase()),
                tail,
            )
        } else {
            (PathRoot::Posix, after_slashes.trim_start_matches('/'))
        }
    } else if let Some(after) = s.strip_prefix('/') {
        (PathRoot::Posix, after)
    } else {
        (PathRoot::Relative, s.as_str())
    };

    let mut comps: Vec<String> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if matches!(comps.last().map(String::as_str), Some(last) if last != "..") {
                    comps.pop();
                } else if root == PathRoot::Relative {
                    comps.push("..".to_string());
                }
            }
            other => comps.push(other.to_string()),
        }
    }
    (root, comps)
}

fn encode_file_url_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for b in seg.as_bytes() {
        let keep =
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'@' | b'+');
        if keep {
            out.push(char::from(*b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `from_dir` (`main.tf` の配置ディレクトリ) から `target_dir` (`win/tofu/modules/base`) への
/// OpenTofu `module.source` 文字列を計算する。
///
/// - 実 OpenTofu v1.13.12 は Windows 絶対パス `source = "C:/..."` を `download not supported for scheme 'c'` で拒否するため、
///   同一ドライブ / 同一ルート上では必ず `./...` または `../...` 形式の相対パスを返す。
/// - 別ドライブ (例: `C:` から `D:`) 等で相対パスを構成できない場合は `file:///D:/...` URL へフォールバックする。
pub fn compute_module_source(from_dir: &Path, target_dir: &Path) -> String {
    let from_str = from_dir.to_string_lossy();
    let target_str = target_dir.to_string_lossy();
    let (from_root, from_comps) = split_normalized_path(&from_str);
    let (target_root, target_comps) = split_normalized_path(&target_str);

    if from_root == target_root {
        let case_insensitive = matches!(from_root, PathRoot::Drive(_) | PathRoot::Unc(_, _));
        let mut common = 0usize;
        while common < from_comps.len() && common < target_comps.len() {
            let eq = if case_insensitive {
                from_comps[common].eq_ignore_ascii_case(&target_comps[common])
            } else {
                from_comps[common] == target_comps[common]
            };
            if eq {
                common += 1;
            } else {
                break;
            }
        }
        let mut rel: Vec<String> = Vec::new();
        for _ in common..from_comps.len() {
            rel.push("..".to_string());
        }
        for comp in &target_comps[common..] {
            rel.push(comp.clone());
        }
        if rel.is_empty() {
            return "./".to_string();
        }
        let joined = rel.join("/");
        if joined.starts_with("./") || joined.starts_with("../") || joined == ".." {
            return joined;
        }
        return format!("./{joined}");
    }

    let encoded: Vec<String> = target_comps
        .iter()
        .map(|s| encode_file_url_segment(s))
        .collect();
    match target_root {
        PathRoot::Drive(drive) => {
            if encoded.is_empty() {
                format!("file:///{drive}:/")
            } else {
                format!("file:///{drive}:/{}", encoded.join("/"))
            }
        }
        PathRoot::Unc(host, share) => {
            if encoded.is_empty() {
                format!("file://{host}/{share}")
            } else {
                format!("file://{host}/{share}/{}", encoded.join("/"))
            }
        }
        PathRoot::Posix => format!("file:///{}", encoded.join("/")),
        PathRoot::Relative => {
            let joined = target_comps.join("/");
            if joined.is_empty() {
                "./".to_string()
            } else if joined.starts_with("./") || joined.starts_with("../") {
                joined
            } else {
                format!("./{joined}")
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Provider バイナリ更新時の `.terraform.lock.hcl` 整合管理
// ---------------------------------------------------------------------------

/// mirror 上の自前 Provider バイナリ SHA-256 (実バイナリを優先し、読めなければ `provider-build.json` を読む)。
pub fn current_provider_sha256(roots: &Roots) -> Option<String> {
    let bin_path = provider_binary_path(roots);
    if let Ok(hash) = fsutil::sha256_file(&bin_path) {
        return Some(hash);
    }
    let meta_text = std::fs::read_to_string(provider_build_meta_path(roots)).ok()?;
    let val: serde_json::Value = serde_json::from_str(&meta_text).ok()?;
    val.get("binary_sha256")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn lock_sync_dir_key(dir: &Path) -> String {
    let normalized = dir.to_string_lossy().replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

fn load_lock_sync_map(path: &Path) -> BTreeMap<String, String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
        return BTreeMap::new();
    };
    let Some(dirs) = val.get("dirs").and_then(serde_json::Value::as_object) else {
        return BTreeMap::new();
    };
    dirs.iter()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect()
}

fn save_lock_sync_entry(path: &Path, tofu_dir: &Path, sha256: &str) -> Result<(), String> {
    let mut dirs = load_lock_sync_map(path);
    let key = lock_sync_dir_key(tofu_dir);
    if dirs.get(&key).map(String::as_str) == Some(sha256) {
        return Ok(());
    }
    dirs.insert(key, sha256.to_string());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("{} を作れない ({e})", parent.display()))?;
    }
    let val = serde_json::json!({
        "version": 1,
        "dirs": dirs,
    });
    let text = serde_json::to_string_pretty(&val)
        .map_err(|e| format!("lock-sync.json を直列化できない ({e})"))?;
    fsutil::write_atomic(path, format!("{text}\n").as_bytes())
        .map_err(|e| format!("{} を書けない ({e})", path.display()))
}

/// `.terraform.lock.hcl` のテキストから、指定 `provider "<provider_addr>" { ... }` ブロックだけを除去する。
/// 他のプロバイダーブロックおよびコメントはそのまま保持する。戻り値は `(更新後テキスト, 除去したか)`。
pub fn strip_provider_from_lockfile(lock_text: &str, provider_addr: &str) -> (String, bool) {
    let bytes = lock_text.as_bytes();
    let len = bytes.len();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    let mut brace_depth = 0usize;

    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // `#` 行コメント
        if b == b'#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // `//` 行コメント・`/* ... */` ブロックコメント
        if b == b'/' && i + 1 < len {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(len);
                continue;
            }
        }
        // 文字列リテラル
        if b == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b == b'{' {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if b == b'}' {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        // トップレベルの `provider "<addr>" { ... }` ブロックを検出
        if brace_depth == 0 && is_hcl_ident_start(b) {
            let block_start = i;
            let ident_start = i;
            i += 1;
            while i < len && is_hcl_ident_continue(bytes[i]) {
                i += 1;
            }
            if &lock_text[ident_start..i] != "provider" {
                continue;
            }
            // 空白を読み飛ばしてラベル文字列を読む
            let mut j = i;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= len || bytes[j] != b'"' {
                continue;
            }
            j += 1;
            let label_start = j;
            while j < len {
                if bytes[j] == b'\\' && j + 1 < len {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'"' {
                    break;
                }
                j += 1;
            }
            if j >= len {
                break;
            }
            let label = &lock_text[label_start..j];
            j += 1;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= len || bytes[j] != b'{' {
                continue;
            }
            // ブロック終端 `}` まで対応括弧を辿る
            let mut depth = 1usize;
            j += 1;
            while j < len && depth > 0 {
                let cb = bytes[j];
                if cb == b'#' {
                    while j < len && bytes[j] != b'\n' {
                        j += 1;
                    }
                    continue;
                }
                if cb == b'/' && j + 1 < len && bytes[j + 1] == b'/' {
                    j += 2;
                    while j < len && bytes[j] != b'\n' {
                        j += 1;
                    }
                    continue;
                }
                if cb == b'/' && j + 1 < len && bytes[j + 1] == b'*' {
                    j += 2;
                    while j + 1 < len && !(bytes[j] == b'*' && bytes[j + 1] == b'/') {
                        j += 1;
                    }
                    j = (j + 2).min(len);
                    continue;
                }
                if cb == b'"' {
                    j += 1;
                    while j < len {
                        if bytes[j] == b'\\' && j + 1 < len {
                            j += 2;
                            continue;
                        }
                        if bytes[j] == b'"' {
                            j += 1;
                            break;
                        }
                        j += 1;
                    }
                    continue;
                }
                if cb == b'{' {
                    depth += 1;
                } else if cb == b'}' {
                    depth -= 1;
                }
                j += 1;
            }
            if depth == 0 && label == provider_addr {
                // ブロック末尾の改行 (CRLF / LF) と余分な直後の空行 1 行を一緒に除去
                let mut block_end = j;
                if block_end < len && bytes[block_end] == b'\r' {
                    block_end += 1;
                }
                if block_end < len && bytes[block_end] == b'\n' {
                    block_end += 1;
                }
                ranges.push((block_start, block_end));
            }
            i = j;
            continue;
        }

        let ch = lock_text[i..].chars().next().unwrap_or('\0');
        i += ch.len_utf8().max(1);
    }

    if ranges.is_empty() {
        return (lock_text.to_string(), false);
    }

    let mut out = String::with_capacity(lock_text.len());
    let mut cursor = 0usize;
    for (start, end) in ranges {
        out.push_str(&lock_text[cursor..start]);
        cursor = end;
    }
    out.push_str(&lock_text[cursor..]);
    (out, true)
}

fn lockfile_has_any_provider_block(lock_text: &str) -> bool {
    let tokens = tokenize_hcl(lock_text);
    tokens.windows(2).any(|w| {
        matches!(
            (&w[0], &w[1]),
            (HclToken::Ident("provider"), HclToken::Str(_))
        )
    })
}

/// `TF_DATA_DIR` 内の自前 Provider キャッシュを削除し、`<tofu_dir>/.terraform.lock.hcl` から
/// `registry.opentofu.org/pollenjp/windotfiles` ブロックだけを安全に除去する。
/// 他のプロバイダーブロックが残っていなければ `.terraform.lock.hcl` 自体を削除し、`tofu init` でクリーンに再生成させる。
pub fn reset_windotfiles_lock_and_cache(tofu_dir: &Path, data_dir: &Path) -> Result<bool, String> {
    let mut changed = false;
    let cached_provider_dir = join_segments(
        data_dir,
        "providers/registry.opentofu.org/pollenjp/windotfiles",
    );
    if cached_provider_dir.exists() {
        std::fs::remove_dir_all(&cached_provider_dir)
            .map_err(|e| format!("{} を削除できない ({e})", cached_provider_dir.display()))?;
        changed = true;
    }

    let lock_path = tofu_dir.join(".terraform.lock.hcl");
    if lock_path.is_file() {
        let text = std::fs::read_to_string(&lock_path)
            .map_err(|e| format!("{} を読めない ({e})", lock_path.display()))?;
        let (stripped, removed) = strip_provider_from_lockfile(&text, PROVIDER_ADDRESS);
        if removed {
            changed = true;
            if lockfile_has_any_provider_block(&stripped) {
                fsutil::write_atomic(&lock_path, stripped.as_bytes())
                    .map_err(|e| format!("{} を更新できない ({e})", lock_path.display()))?;
            } else {
                std::fs::remove_file(&lock_path)
                    .map_err(|e| format!("{} を削除できない ({e})", lock_path.display()))?;
            }
        }
    }

    Ok(changed)
}

/// `tofu init` 失敗出力が `.terraform.lock.hcl` のチェックサム不一致によるものかを判定する。
pub fn is_lockfile_checksum_mismatch(lines: &[String]) -> bool {
    let joined = lines.join("\n").to_ascii_lowercase();
    let mentions_checksum = joined.contains("match any of the checksums")
        || joined.contains("inconsistent dependency lock file")
        || joined.contains("checksum verification")
        || joined.contains("dependency-lock/#checksum-verification");
    let mentions_target = joined.contains("windotfiles") || joined.contains("lock file");
    mentions_checksum && mentions_target
}

/// `tofu.exe` を探す（`%LOCALAPPDATA%\Programs\opentofu\tofu.exe` を優先し、無ければ PATH の `tofu`）。
pub fn find_tofu_exe(ctx: &Ctx) -> Option<PathBuf> {
    let pinned = join_segments(
        &ctx.roots.local_app_data,
        &format!("Programs/opentofu/tofu{}", std::env::consts::EXE_SUFFIX),
    );
    if pinned.is_file() {
        return Some(pinned);
    }
    ctx.sys.which("tofu")
}

/// `Plan: X to add, Y to change, Z to destroy[, W to forget].` の行をパースする。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanCounts {
    pub add: usize,
    pub change: usize,
    pub destroy: usize,
    pub forget: usize,
}

pub fn parse_plan_counts(lines: &[String]) -> Option<PlanCounts> {
    for line in lines {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("Plan: ") else {
            continue;
        };
        let rest = rest.trim_end_matches('.');
        let parts: Vec<&str> = rest.split(',').collect();
        if parts.len() < 3 {
            continue;
        }
        let mut counts = PlanCounts::default();
        let mut matched = 0usize;
        for part in parts {
            let mut tokens = part.split_whitespace();
            let Some(num_str) = tokens.next() else {
                continue;
            };
            let Ok(num) = num_str.parse::<usize>() else {
                continue;
            };
            let label = tokens.collect::<Vec<_>>().join(" ");
            match label.as_str() {
                "to add" => {
                    counts.add = num;
                    matched += 1;
                }
                "to change" => {
                    counts.change = num;
                    matched += 1;
                }
                "to destroy" => {
                    counts.destroy = num;
                    matched += 1;
                }
                "to forget" => {
                    counts.forget = num;
                    matched += 1;
                }
                _ => {}
            }
        }
        if matched >= 3 {
            return Some(counts);
        }
    }
    None
}

/// `tofu plan` 出力から変更対象リソース行 (`# <addr> will be ...`) を抽出する。
pub fn parse_plan_actions(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| {
            l.starts_with("# ")
                && (l.contains("will be created")
                    || l.contains("will be updated")
                    || l.contains("will be destroyed")
                    || l.contains("must be replaced")
                    || l.contains("will be removed from the OpenTofu state"))
        })
        .map(|l| l.trim_start_matches("# ").to_string())
        .collect()
}

fn is_tofu_diag_location_line(trimmed: &str) -> bool {
    if trimmed.starts_with("with ") {
        return true;
    }
    if trimmed.starts_with("on ") && trimmed.contains(" line ") {
        return true;
    }
    if let Some((num, _)) = trimmed.split_once(':') {
        let num = num.trim();
        if !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) {
            return true;
        }
    }
    false
}

fn is_tofu_unboxed_boundary(trimmed: &str) -> bool {
    trimmed == "╷"
        || trimmed == "╵"
        || trimmed.starts_with("Error:")
        || trimmed.starts_with("Plan: ")
        || trimmed.starts_with("Apply complete!")
        || trimmed.starts_with("No changes.")
        || trimmed == "Outputs:"
        || trimmed == "Changes to Outputs:"
        || trimmed.starts_with("Note: ")
        || trimmed.starts_with("Releasing state lock.")
}

fn strip_box_prefix(line: &str) -> Option<&str> {
    let trimmed_start = line.trim_start();
    trimmed_start
        .strip_prefix('│')
        .or_else(|| trimmed_start.strip_prefix('|'))
}

/// `tofu plan` / `tofu apply` の `-no-color` 出力から `Warning:` ブロック (枠線付き `│ Warning:` と
/// Windows パイプ時の枠線なし `Warning:` の両方) を抽出し、締めの表 (`Outcome::notes`) 向けの要約行を返す。
pub fn extract_tofu_warnings(lines: &[String]) -> Vec<String> {
    const MAX_NOTES: usize = 30;
    let mut notes: Vec<String> = Vec::new();
    let mut truncated = false;
    let mut i = 0usize;

    let push_note = |notes: &mut Vec<String>, truncated: &mut bool, msg: String| {
        if notes.len() < MAX_NOTES {
            notes.push(msg);
        } else {
            *truncated = true;
        }
    };

    while i < lines.len() {
        let raw = &lines[i];
        let (boxed, summary) = if let Some(inner) = strip_box_prefix(raw) {
            match inner.trim().strip_prefix("Warning:") {
                Some(s) => (true, s.trim()),
                None => {
                    i += 1;
                    continue;
                }
            }
        } else {
            match raw.trim().strip_prefix("Warning:") {
                Some(s) => (false, s.trim()),
                None => {
                    i += 1;
                    continue;
                }
            }
        };

        if !summary.is_empty() {
            push_note(&mut notes, &mut truncated, format!("警告: {summary}"));
        }
        i += 1;

        let mut in_header_context = true;
        while i < lines.len() {
            let cur = &lines[i];
            if boxed {
                let cur_trim = cur.trim();
                if cur_trim == "╵" {
                    i += 1;
                    break;
                }
                let Some(inner) = strip_box_prefix(cur) else {
                    break;
                };
                let trimmed = inner.trim();
                if trimmed.starts_with("Warning:") || trimmed.starts_with("Error:") {
                    break;
                }
                if trimmed.is_empty() {
                    i += 1;
                    continue;
                }
                if in_header_context && is_tofu_diag_location_line(trimmed) {
                    i += 1;
                    continue;
                }
                in_header_context = false;
                let detail = inner.strip_prefix(' ').unwrap_or(inner).trim_end();
                push_note(&mut notes, &mut truncated, format!("  {detail}"));
                i += 1;
            } else {
                let trimmed = cur.trim();
                if trimmed.starts_with("Warning:") || is_tofu_unboxed_boundary(trimmed) {
                    break;
                }
                if trimmed.is_empty() {
                    i += 1;
                    continue;
                }
                if in_header_context && is_tofu_diag_location_line(trimmed) {
                    i += 1;
                    continue;
                }
                in_header_context = false;
                push_note(&mut notes, &mut truncated, format!("  {}", cur.trim_end()));
                i += 1;
            }
        }
    }

    if truncated {
        notes.push("... (警告の詳細が上限を超えたため省略。上の出力を参照)".to_string());
    }
    notes
}

/// 3-way 衝突エラーの要約・diff 行を抽出する。
fn extract_conflict_notes(lines: &[String]) -> Vec<String> {
    let mut notes = Vec::new();
    for line in lines {
        let t = line.trim().trim_start_matches('│').trim();
        if (t.starts_with("対象:")
            || t.starts_with("Base ")
            || t.starts_with("Actual ")
            || t.starts_with("Desired ")
            || t.starts_with('-')
            || t.starts_with('+'))
            && notes.len() < 12
        {
            notes.push(t.to_string());
        }
    }
    notes.push(
        "[段 1: コマンド] 解決 1 (現地変更を取り込む): dotfiles import tofu <resource_address>"
            .to_string(),
    );
    notes.push(
        "[段 1: コマンド] 解決 2 (退避バックアップ後に強制適用/撤去): dotfiles apply --steps tofu --force"
            .to_string(),
    );
    notes.push(
        "[段 1: コマンド] 解決 3 (実物を残して管理外へ離脱): main.tf に removed { from = <addr>; lifecycle { destroy = false } } を書く (または dotfiles tofu state rm <addr>)"
            .to_string(),
    );
    notes
}

// ---------------------------------------------------------------------------
// `[段 2: 画面]` 撤去前提ガード機構 (`tofu show -json` + `DestroyGuard`)
// ---------------------------------------------------------------------------

/// `tofu show -json <planfile>` から抽出した純粋な削除予定 (`actions == ["delete"]`) リソース。
/// `replace` (`["delete", "create"]` / `["create", "delete"]`) や `forget` (`["forget"]`) は含めない。
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedDelete {
    pub address: String,
    pub resource_type: String,
    pub name: String,
    pub before: serde_json::Value,
}

/// `tofu show -json <planfile>` の JSON 出力から、純粋な削除予定 (`actions == ["delete"]`) の
/// managed リソースのみを抽出する。
///
/// `["delete", "create"]` / `["create", "delete"]` のような `replace`（更新・再導入）は撤去ではないため除外する。
pub fn parse_plan_deletes(json_text: &str) -> Result<Vec<PlannedDelete>, String> {
    let trimmed = json_text.trim();
    if trimmed.is_empty() {
        return Err("tofu show -json の出力が空です".to_string());
    }
    let root: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("tofu show -json の JSON を解釈できない ({e})"))?;
    let Some(obj) = root.as_object() else {
        return Err("tofu show -json のルートが JSON オブジェクトではない".to_string());
    };
    let Some(changes) = obj.get("resource_changes") else {
        return Ok(Vec::new());
    };
    if changes.is_null() {
        return Ok(Vec::new());
    }
    let Some(arr) = changes.as_array() else {
        return Err("tofu show -json の resource_changes が配列ではない".to_string());
    };

    let mut deletes = Vec::new();
    for item in arr {
        // データソース (mode == "data") は撤去対象外
        if item.get("mode").and_then(|v| v.as_str()) == Some("data") {
            continue;
        }
        let Some(actions) = item
            .get("change")
            .and_then(|c| c.get("actions"))
            .and_then(|a| a.as_array())
        else {
            continue;
        };
        let is_pure_delete =
            actions.len() == 1 && actions[0].as_str().is_some_and(|a| a == "delete");
        if !is_pure_delete {
            continue;
        }
        let address = item
            .get("address")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let resource_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let before = item
            .get("change")
            .and_then(|c| c.get("before"))
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        deletes.push(PlannedDelete {
            address,
            resource_type,
            name,
            before,
        });
    }
    Ok(deletes)
}

/// 撤去前提ガードがブロックした際の詳細。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardBlock {
    pub guard_id: &'static str,
    pub matched_addresses: Vec<String>,
    pub summary: String,
    pub notes: Vec<String>,
}

/// OpenTofu の削除予定リソースに対する撤去前提ガード。
pub trait DestroyGuard: Send + Sync {
    /// ガードの識別子
    fn id(&self) -> &'static str;

    /// 削除予定リソース一覧から、このガードが検査対象とするリソースアドレスを抽出する。
    /// 空ならこのガードのホスト検査はスキップする。
    fn match_deletes(&self, deletes: &[PlannedDelete]) -> Vec<String>;

    /// ホスト環境を検査し、撤去前提条件が未解除なら `Ok(Some(GuardBlock))` を返す。
    /// ホスト状態の読み取り自体に失敗した場合は `Err` を返し、安全側に倒して停止する。
    fn check(&self, ctx: &Ctx, matched: &[String]) -> Result<Option<GuardBlock>, String>;
}

/// 既定で有効化する撤去前提ガード一覧。
pub fn default_destroy_guards() -> Vec<Box<dyn DestroyGuard>> {
    vec![Box::new(LinkPickerDefaultBrowserGuard)]
}

/// 登録済みの全 [`DestroyGuard`] を評価し、ブロック対象の [`GuardBlock`] を集める。
pub fn evaluate_destroy_guards(
    ctx: &Ctx,
    deletes: &[PlannedDelete],
    guards: &[Box<dyn DestroyGuard>],
) -> Result<Vec<GuardBlock>, String> {
    let mut blocks = Vec::new();
    for guard in guards {
        let matched = guard.match_deletes(deletes);
        if matched.is_empty() {
            continue;
        }
        if let Some(block) = guard.check(ctx, &matched)? {
            blocks.push(block);
        }
    }
    Ok(blocks)
}

/// Link Picker 撤去前提ガードの `[段 2: 画面]` 案内文。
pub const LINK_PICKER_GUARD_NOTE: &str = "[段 2: 画面] ⚠ 既定のアプリから HTTP/HTTPS を別のブラウザ (Chrome 等) へ戻してから dotfiles apply を再実行してください";

/// `HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{http,https}\UserChoice`
/// （および Windows 11 24H2 以降の `UserChoiceLatest\ProgId`）から現在の `ProgId` を読み取る PowerShell スクリプト。
/// ASCII のみで書き、`http=<ProgId>`・`https=<ProgId>` の 2 行を標準出力へ出す。
const READ_DEFAULT_BROWSER_SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; try { foreach ($p in @('http','https')) { $v = ''; foreach ($sub in @('UserChoiceLatest\\ProgId','UserChoice')) { $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\' + $p + '\\' + $sub, $false); if ($null -ne $k) { try { $raw = $k.GetValue('ProgId', $null); if ($null -ne $raw -and [string]$raw -ne '') { $v = [string]$raw; break } } finally { $k.Close() } } }; Write-Output ($p + '=' + $v) }; exit 0 } catch { Write-Output ('error: ' + $_.Exception.Message); exit 1 }";

/// HTTP / HTTPS の既定ブラウザ `ProgId`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefaultBrowserProgIds {
    pub http: String,
    pub https: String,
}

fn contains_link_picker_token(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("link_picker")
        || lower.contains("link-picker")
        || lower.contains("link picker")
        || lower.contains("linkpicker")
}

/// 削除予定リソースが `link-picker` 本体に関連するかを判定する。
/// リソース名・アドレス、または `before` の識別用属性 (`display_name_prefix`・`name`・`package_id`・`install_dir`・`binary_name`) を検査し、
/// `content` 等の無関係な文字列フィールドでの誤発火を防ぐ。
pub fn is_link_picker_delete(delete: &PlannedDelete) -> bool {
    if contains_link_picker_token(&delete.address) || contains_link_picker_token(&delete.name) {
        return true;
    }
    if let Some(obj) = delete.before.as_object() {
        for key in [
            "display_name_prefix",
            "name",
            "package_id",
            "install_dir",
            "binary_name",
        ] {
            if let Some(val) = obj.get(key).and_then(|v| v.as_str())
                && contains_link_picker_token(val)
            {
                return true;
            }
        }
    }
    false
}

/// `ProgId` が Link Picker (`LinkPickerURL` 等) を指しているか判定する。
pub fn is_link_picker_prog_id(prog_id: &str) -> bool {
    let lower = prog_id.trim().to_ascii_lowercase();
    !lower.is_empty()
        && (lower == "linkpickerurl"
            || lower.contains("linkpicker")
            || lower.contains("link-picker")
            || lower.contains("link_picker"))
}

/// PowerShell で `UrlAssociations\{http,https}\UserChoice` の `ProgId` を読み取る。
pub fn read_default_browser_prog_ids(ctx: &Ctx) -> Result<DefaultBrowserProgIds, String> {
    let Some(shell) = super::ps1::find_powershell(ctx) else {
        return Err(
            "PowerShell (pwsh / powershell) が見つからないため既定ブラウザを検査できない"
                .to_string(),
        );
    };
    let spec = CommandSpec::new(shell)
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-Command")
        .arg(READ_DEFAULT_BROWSER_SCRIPT)
        .timeout(Duration::from_secs(GUARD_PS_SECS));
    let res = ctx.sys.run(&spec, &mut |_| {});
    let lines: Vec<String> = res.output.iter().map(|l| strip_ansi(l)).collect();
    if res.code() != Some(0) {
        if let Some(err) = lines.iter().find_map(|l| l.trim().strip_prefix("error: ")) {
            return Err(format!("既定ブラウザのレジストリを読めない: {err}"));
        }
        return Err(format!(
            "既定ブラウザのレジストリを読めない ({:?}): {}",
            res.exit,
            lines.join(" / ")
        ));
    }
    let mut http: Option<String> = None;
    let mut https: Option<String> = None;
    for line in &lines {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("http=") {
            http = Some(v.trim().to_string());
        } else if let Some(v) = t.strip_prefix("https=") {
            https = Some(v.trim().to_string());
        }
    }
    match (http, https) {
        (Some(http), Some(https)) => Ok(DefaultBrowserProgIds { http, https }),
        _ => Err(format!(
            "既定ブラウザの検査出力に http= / https= の行がそろっていない: {}",
            lines.join(" / ")
        )),
    }
}

/// `link-picker` 削除時に、Windows の既定ブラウザ (HTTP/HTTPS) が Link Picker のままでないか検証するガード。
pub struct LinkPickerDefaultBrowserGuard;

impl DestroyGuard for LinkPickerDefaultBrowserGuard {
    fn id(&self) -> &'static str {
        "link-picker-default-browser"
    }

    fn match_deletes(&self, deletes: &[PlannedDelete]) -> Vec<String> {
        deletes
            .iter()
            .filter(|d| is_link_picker_delete(d))
            .map(|d| d.address.clone())
            .collect()
    }

    fn check(&self, ctx: &Ctx, matched: &[String]) -> Result<Option<GuardBlock>, String> {
        let prog_ids = read_default_browser_prog_ids(ctx)?;
        let http_is_lp = is_link_picker_prog_id(&prog_ids.http);
        let https_is_lp = is_link_picker_prog_id(&prog_ids.https);
        if !http_is_lp && !https_is_lp {
            return Ok(None);
        }
        fn show_val(v: &str) -> &str {
            if v.is_empty() { "(未設定)" } else { v }
        }
        let detail = format!(
            "現在の既定ブラウザ: http={}, https={} / 削除予定リソース: {}",
            show_val(&prog_ids.http),
            show_val(&prog_ids.https),
            matched.join(", ")
        );
        let mut notes = vec![LINK_PICKER_GUARD_NOTE.to_string(), detail];
        if let Some(first) = matched.first() {
            notes.push(format!(
                "[段 1: コマンド] 実物を残したまま管理外へ切り離す場合: dotfiles tofu state rm {first}"
            ));
        }
        Ok(Some(GuardBlock {
            guard_id: self.id(),
            matched_addresses: matched.to_vec(),
            summary: "Link Picker が既定ブラウザのまま削除されようとしている".to_string(),
            notes,
        }))
    }
}

/// `tofu plan -out=...` の一時プランファイルをスコープ終了時に確実に掃除する RAII ガード。
struct TempPlanFile(PathBuf);

impl TempPlanFile {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempPlanFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// ローカル OpenTofu 配線 (`%LOCALAPPDATA%\dotfiles\tofu\`) を整えて主要パスを返す。
struct LocalWiring {
    work_root: PathBuf,
    rc_path: PathBuf,
    data_dir: PathBuf,
    state_path: PathBuf,
}

fn ensure_local_wiring(roots: &Roots) -> Result<LocalWiring, String> {
    let work_root = tofu_work_root(roots);
    let rc_path = tofurc_path(roots);
    let data_dir = tf_data_dir(roots);
    let state_path = state_file_path(roots);
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("{} を作れない ({e})", data_dir.display()))?;
    let rc_content = render_tofurc(&mirror_root(roots));
    if std::fs::read_to_string(&rc_path).ok().as_deref() != Some(rc_content.as_str()) {
        std::fs::write(&rc_path, &rc_content)
            .map_err(|e| format!("{} を書けない ({e})", rc_path.display()))?;
    }
    Ok(LocalWiring {
        work_root,
        rc_path,
        data_dir,
        state_path,
    })
}

pub struct Tofu {
    pub tofu_dir: Option<PathBuf>,
}

impl Step for Tofu {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "tofu",
            order: 89,
            title: "OpenTofu + 自前 Go Provider でホスト別 main.tf を検査・適用・撤去する",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn delegated_step_ids(&self, ctx: &Ctx) -> Vec<String> {
        let TofuSource::Dir(dir) = resolve_source(ctx, self.tofu_dir.as_deref()) else {
            return Vec::new();
        };
        let Ok(text) = std::fs::read_to_string(dir.join("main.tf")) else {
            return Vec::new();
        };
        let extracted = extract_pilot_steps(&text);
        let (known, _) = partition_pilot_steps(&extracted);
        known
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let tofu_dir = match resolve_source(ctx, self.tofu_dir.as_deref()) {
            TofuSource::Dir(d) => d,
            TofuSource::Both { local, private } => {
                return vec![
                    Outcome::new(
                        Kind::Manual,
                        format!(
                            "ホスト別 main.tf が 2 つある ({} と {}) → 使わない方を退ける",
                            local.display(),
                            private.display()
                        ),
                    )
                    .note("--tofu-dir で 1 つを指定するか、使わない方の main.tf を退ける"),
                ];
            }
            TofuSource::Missing { .. } => {
                ctx.say("ホスト別 main.tf が未配置のため OpenTofu 層は待機しています (開始: dotfiles tofu init)");
                return vec![Outcome::new(
                    Kind::Info,
                    "ホスト別 main.tf 未配置 (OpenTofu 層は未有効化。開始: dotfiles tofu init)",
                )];
            }
        };

        let main_tf_path = tofu_dir.join("main.tf");
        let main_tf_text = match std::fs::read_to_string(&main_tf_path) {
            Ok(t) => t,
            Err(e) => {
                return vec![Outcome::new(
                    Kind::Failed,
                    format!("{} が読めない ({e})", main_tf_path.display()),
                )];
            }
        };
        let extracted_pilots = extract_pilot_steps(&main_tf_text);
        let (_, unknown_pilots) = partition_pilot_steps(&extracted_pilots);
        if !unknown_pilots.is_empty() {
            let joined_unknown = unknown_pilots.join(", ");
            ctx.say(format!(
                "!! main.tf の pilot_steps に未対応の手順 ID が指定されています: {joined_unknown}"
            ));
            return vec![
                Outcome::new(
                    Kind::Failed,
                    format!(
                        "main.tf の pilot_steps に未対応の手順 ID がある: {joined_unknown}"
                    ),
                )
                .note(format!(
                    "対応している pilot_steps: {}",
                    SUPPORTED_PILOT_STEPS.join(", ")
                ))
                .note("未知の手順 ID は OpenTofu 層へ移管できないため、旧手順の誤スキップを防いで停止しました"),
            ];
        }

        let Some(tofu_exe) = find_tofu_exe(ctx) else {
            return vec![
                Outcome::new(
                    Kind::Missing,
                    "tofu.exe が見つからない → dotfiles apply で OpenTofu (手順 opentofu) を入れる",
                )
                .note("PowerShell で Install-OpenTofu または dotfiles apply --steps opentofu"),
            ];
        };

        let provider_bin = provider_binary_path(&ctx.roots);
        if !provider_bin.is_file() {
            return vec![
                Outcome::new(
                    Kind::Missing,
                    "自前 Go Provider (terraform-provider-windotfiles) が未配置 → dotfiles apply でビルド配置する",
                )
                .note("dotfiles apply --steps tofu-provider を実行する"),
            ];
        }

        // ローカル配線 (.tofurc / TF_DATA_DIR / terraform.tfstate) を用意する
        let wiring = match ensure_local_wiring(&ctx.roots) {
            Ok(w) => w,
            Err(e) => return vec![Outcome::new(Kind::Failed, e)],
        };

        let winget_cache_path = if !mode.writes() {
            ctx.sys
                .cache()
                .and_then(|c| c.winget_cache_path(ctx.sys))
                .map(Path::to_path_buf)
        } else {
            None
        };

        let build_cmd = |secs: u64, force: bool| {
            let mut spec = CommandSpec::new(&tofu_exe)
                .arg(format!("-chdir={}", tofu_dir.display()))
                .env("TF_CLI_CONFIG_FILE", &wiring.rc_path)
                .env("TF_DATA_DIR", &wiring.data_dir)
                .env("TF_IN_AUTOMATION", "1")
                .timeout(Duration::from_secs(secs));
            // dotfiles-ref.LINT.IfChange(windotfiles-force-env)
            if force {
                spec = spec.env("DOTFILES_FORCE", "1");
            } else {
                spec = spec.env_remove("DOTFILES_FORCE");
            }
            // dotfiles-ref.LINT.ThenChange(win/tofu/provider/internal/provider/provider.go:windotfiles-force-env)
            if let Some(cache_path) = &winget_cache_path {
                spec = spec.env(crate::cache::WINGET_CACHE_ENV, cache_path);
            } else {
                spec = spec.env_remove(crate::cache::WINGET_CACHE_ENV);
            }
            spec
        };

        // 1. tofu init (ローカル mirror から完全オフライン初期化)
        // Provider バイナリ更新を検知した場合は、TF_DATA_DIR キャッシュと .terraform.lock.hcl の
        // windotfiles ブロックのみを安全にリセットしてから初期化する。
        let lock_sync_path = provider_lock_sync_path(&ctx.roots);
        let current_sha = current_provider_sha256(&ctx.roots);
        let recorded_sha = load_lock_sync_map(&lock_sync_path)
            .get(&lock_sync_dir_key(&tofu_dir))
            .cloned();
        let mut reset_done = false;
        if let (Some(cur), Some(prev)) = (current_sha.as_deref(), recorded_sha.as_deref())
            && cur != prev
        {
            ctx.say("自前 Go Provider バイナリの更新を検知したため、windotfiles のキャッシュとロックを整合更新します");
            if let Err(e) = reset_windotfiles_lock_and_cache(&tofu_dir, &wiring.data_dir) {
                return vec![Outcome::new(
                    Kind::Failed,
                    format!("Provider ロック整合更新に失敗した: {e}"),
                )];
            }
            reset_done = true;
        }

        let run_init = |sys: &dyn crate::process::Sys| {
            let init_spec = build_cmd(INIT_SECS, false)
                .arg("init")
                .arg("-input=false")
                .arg("-no-color")
                .arg("-upgrade=false");
            sys.run(&init_spec, &mut |_| {})
        };

        let mut init_res = run_init(ctx.sys);
        if init_res.code() != Some(0) && !reset_done {
            let init_lines: Vec<String> = init_res.output.iter().map(|l| strip_ansi(l)).collect();
            if is_lockfile_checksum_mismatch(&init_lines) {
                ctx.say("tofu init で windotfiles の .terraform.lock.hcl ハッシュ不一致を検知したため、対象ブロックのみ再初期化します");
                match reset_windotfiles_lock_and_cache(&tofu_dir, &wiring.data_dir) {
                    Ok(true) => {
                        init_res = run_init(ctx.sys);
                    }
                    Ok(false) => {}
                    Err(e) => {
                        return vec![Outcome::new(
                            Kind::Failed,
                            format!("Provider ロック再初期化に失敗した: {e}"),
                        )];
                    }
                }
            }
        }
        if init_res.exit == Exit::TimedOut {
            for line in &init_res.output {
                ctx.say(strip_ansi(line));
            }
            let msg = format!("tofu init がタイムアウトした ({INIT_SECS} 秒で返らなかった)");
            ctx.say(format!("!! {msg}"));
            return vec![
                Outcome::new(Kind::Failed, msg)
                    .note("ローカル mirror の Provider 配置や環境負荷を確認して再実行する"),
            ];
        }
        if init_res.code() != Some(0) {
            for line in &init_res.output {
                ctx.say(strip_ansi(line));
            }
            return vec![
                Outcome::new(Kind::Failed, "tofu init に失敗した")
                    .note("上の tofu init 出力とローカル mirror の Provider 配置を確認する"),
            ];
        }
        if let Some(sha) = current_sha.as_deref()
            && let Err(e) = save_lock_sync_entry(&lock_sync_path, &tofu_dir, sha)
        {
            ctx.say(format!("!! lock-sync.json の保存に失敗しました ({e})"));
        }

        // 2. tofu plan -detailed-exitcode -out=<work_root>/plan.tfplan
        // 全モードでプランファイルを出力し、終了時は RAII (TempPlanFile::drop) で確実に掃除する
        let plan_file = TempPlanFile(wiring.work_root.join("plan.tfplan"));
        let plan_spec = build_cmd(PLAN_SECS, mode.force())
            .arg("plan")
            .arg("-detailed-exitcode")
            .arg("-input=false")
            .arg("-no-color")
            .arg(format!("-state={}", wiring.state_path.display()))
            .arg(format!("-out={}", plan_file.path().display()));
        let plan_res = ctx
            .sys
            .run(&plan_spec, &mut |line| ctx.say(strip_ansi(line)));
        let plan_lines: Vec<String> = plan_res.output.iter().map(|l| strip_ansi(l)).collect();

        match plan_res.exit {
            Exit::Code(0) => {
                let mut o = Outcome::new(Kind::Ok, "OpenTofu: 差分なし (すべて揃っている)");
                for w in extract_tofu_warnings(&plan_lines) {
                    o = o.note(w);
                }
                vec![o]
            }
            Exit::Code(2) => {
                let counts = parse_plan_counts(&plan_lines).unwrap_or_default();
                let actions = parse_plan_actions(&plan_lines);
                let summary = if counts.forget > 0 {
                    format!(
                        "+{} ~{} -{} (forget {})",
                        counts.add, counts.change, counts.destroy, counts.forget
                    )
                } else {
                    format!("+{} ~{} -{}", counts.add, counts.change, counts.destroy)
                };

                // 3. tofu show -json <planfile> で純粋な削除対象を抽出し、`[段 2: 画面]` 撤去前提ガードを検査する
                let show_spec = build_cmd(SHOW_SECS, false)
                    .arg("show")
                    .arg("-json")
                    .arg("-no-color")
                    .arg(plan_file.path().as_os_str());
                let show_res = ctx.sys.run(&show_spec, &mut |_| {});
                if show_res.exit == Exit::TimedOut {
                    for line in &show_res.output {
                        ctx.say(strip_ansi(line));
                    }
                    let msg = format!(
                        "tofu show -json がタイムアウトした ({SHOW_SECS} 秒で返らなかった) ため撤去前提ガードを検証できず停止した"
                    );
                    ctx.say(format!("!! {msg}"));
                    return vec![Outcome::new(Kind::Failed, msg).note(
                        "安全のため tofu apply は実行していません。環境を確認して再実行する",
                    )];
                }
                if show_res.code() != Some(0) {
                    for line in &show_res.output {
                        ctx.say(strip_ansi(line));
                    }
                    return vec![
                        Outcome::new(
                            Kind::Failed,
                            "tofu show -json に失敗したため撤去前提ガードを検証できず停止した",
                        )
                        .note("安全のため tofu apply は実行していません。上の tofu show 出力を確認する"),
                    ];
                }
                let show_json = show_res
                    .output
                    .iter()
                    .map(|l| strip_ansi(l))
                    .collect::<Vec<_>>()
                    .join("\n");
                let deletes = match parse_plan_deletes(&show_json) {
                    Ok(d) => d,
                    Err(e) => {
                        return vec![
                            Outcome::new(
                                Kind::Failed,
                                format!("tofu show -json の解析に失敗したため停止した: {e}"),
                            )
                            .note("安全のため tofu apply は実行していません"),
                        ];
                    }
                };

                if !deletes.is_empty() {
                    let guards = default_destroy_guards();
                    match evaluate_destroy_guards(ctx, &deletes, &guards) {
                        Err(e) => {
                            return vec![
                                Outcome::new(
                                    Kind::Failed,
                                    format!("撤去前提ガードの検査に失敗したため停止した: {e}"),
                                )
                                .note("安全のため tofu apply は実行していません。環境を確認してから再実行してください"),
                            ];
                        }
                        Ok(blocks) if !blocks.is_empty() => {
                            let mut outcomes = Vec::new();
                            for block in blocks {
                                ctx.say(format!(
                                    "!! 撤去前提ガード [{}]: {}",
                                    block.guard_id, block.summary
                                ));
                                for n in &block.notes {
                                    ctx.say(format!("   {n}"));
                                }
                                let headline = match mode {
                                    Mode::Check => format!(
                                        "OpenTofu: 撤去前提が未解除 ({}) → 画面操作の後に dotfiles apply",
                                        block.summary
                                    ),
                                    Mode::DryRun { .. } => format!(
                                        "[dry-run] OpenTofu: 撤去前提が未解除 ({}) → 画面操作の後に dotfiles apply",
                                        block.summary
                                    ),
                                    Mode::Apply { .. } => format!(
                                        "OpenTofu: 撤去前提が未解除のため apply を停止 ({})",
                                        block.summary
                                    ),
                                };
                                let mut o = Outcome::new(Kind::Manual, headline);
                                for n in block.notes {
                                    o = o.note(n);
                                }
                                if mode.force() {
                                    o = o.note(
                                        "既定ブラウザ等の画面前提未解除による OS 破損を防ぐため、--force 指定時でも停止します",
                                    );
                                }
                                o = o.note(format!("予定されていた差分: {summary}"));
                                outcomes.push(o);
                            }
                            return outcomes;
                        }
                        Ok(_) => {}
                    }
                }

                let kind = if counts.add > 0
                    && counts.change == 0
                    && counts.destroy == 0
                    && counts.forget == 0
                {
                    Kind::Missing
                } else {
                    Kind::Fix
                };

                let plan_warnings = extract_tofu_warnings(&plan_lines);
                match mode {
                    Mode::Check => {
                        let mut o = Outcome::new(
                            kind,
                            format!("OpenTofu: 変更予定 ({summary}) → apply で反映"),
                        );
                        for a in actions.into_iter().take(10) {
                            o = o.note(a);
                        }
                        for w in plan_warnings {
                            o = o.note(w);
                        }
                        vec![o]
                    }
                    Mode::DryRun { .. } => {
                        let mut o =
                            Outcome::new(kind, format!("[dry-run] OpenTofu: 変更予定 ({summary})"));
                        for a in actions.into_iter().take(10) {
                            o = o.note(a);
                        }
                        for w in plan_warnings {
                            o = o.note(w);
                        }
                        vec![o]
                    }
                    Mode::Apply { force } => {
                        let apply_spec = build_cmd(APPLY_SECS, force)
                            .arg("apply")
                            .arg("-input=false")
                            .arg("-no-color")
                            .arg("-auto-approve")
                            .arg(format!("-state={}", wiring.state_path.display()))
                            .arg(plan_file.path().as_os_str());
                        let apply_res = ctx
                            .sys
                            .run(&apply_spec, &mut |line| ctx.say(strip_ansi(line)));
                        let apply_lines: Vec<String> =
                            apply_res.output.iter().map(|l| strip_ansi(l)).collect();
                        match apply_res.exit {
                            Exit::Code(0) => {
                                let mut o = Outcome::new(
                                    Kind::Ok,
                                    format!("OpenTofu: 適用完了 ({summary})"),
                                );
                                for w in extract_tofu_warnings(&apply_lines) {
                                    o = o.note(w);
                                }
                                vec![o]
                            }
                            Exit::TimedOut => {
                                let msg = format!(
                                    "tofu apply がタイムアウトした ({APPLY_SECS} 秒で返らなかった)"
                                );
                                ctx.say(format!("!! {msg}"));
                                vec![
                                    Outcome::new(Kind::Failed, msg)
                                        .note("上の tofu apply 出力を確認し、外部インストーラの応答や状態を確認して再実行する"),
                                ]
                            }
                            _ => vec![
                                Outcome::new(Kind::Failed, "tofu apply に失敗した")
                                    .note("上の tofu apply 出力を確認する"),
                            ],
                        }
                    }
                }
            }
            Exit::Code(1) => {
                if plan_lines.iter().any(|l| l.contains(CONFLICT_MARKER)) {
                    let mut o = Outcome::new(
                        Kind::Manual,
                        "OpenTofu: 3-way 衝突を検知したため停止 (手動/GUI 変更あり)",
                    );
                    for n in extract_conflict_notes(&plan_lines) {
                        o = o.note(n);
                    }
                    vec![o]
                } else {
                    vec![
                        Outcome::new(Kind::Failed, "tofu plan に失敗した")
                            .note("上の tofu plan 出力を確認する"),
                    ]
                }
            }
            Exit::TimedOut => {
                let msg = format!("tofu plan がタイムアウトした ({PLAN_SECS} 秒で返らなかった)");
                ctx.say(format!("!! {msg}"));
                vec![
                    Outcome::new(Kind::Failed, msg)
                        .note("上の tofu plan 出力を確認し、高負荷・外部コマンドの応答待ちが無いか確認して再実行する"),
                ]
            }
            _ => vec![Outcome::new(Kind::Failed, "tofu plan が異常終了した")],
        }
    }

    fn apply_decision(&self, _ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        if force {
            return ApplyDecision::Run;
        }
        skip_if_no_action(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["winget", "opentofu", "tofu-provider"]
    }
}

/// `dotfiles tofu init`: `minimum` 雛形 `main.tf` を `%USERPROFILE%\.config\dotfiles\tofu\main.tf` (または `--tofu-dir`) へ生成する。
pub fn init_minimum_template(ctx: &mut Ctx, tofu_dir: Option<&Path>, force: bool) -> Outcome {
    let tmpl_path = ctx.repo_path(MINIMUM_TEMPLATE_REL);
    let tmpl = match std::fs::read_to_string(&tmpl_path) {
        Ok(t) => t,
        Err(e) => {
            return Outcome::new(
                Kind::Failed,
                format!("雛形 {} が読めない ({e})", tmpl_path.display()),
            );
        }
    };
    let dest_dir = tofu_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| local_tofu_dir(&ctx.roots.user_profile));
    let dest = dest_dir.join("main.tf");
    if dest.exists() && !force {
        return Outcome::new(
            Kind::Manual,
            format!("{} は既に存在する (上書きするなら --force)", dest.display()),
        );
    }
    if let Err(e) = std::fs::create_dir_all(&dest_dir) {
        return Outcome::new(
            Kind::Failed,
            format!("{} を作れない ({e})", dest_dir.display()),
        );
    }
    let hcl_slash = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let hcl_win = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
    let base_module_dir = join_segments(&ctx.repo, BASE_MODULE_REL);
    let module_source = compute_module_source(&dest_dir, &base_module_dir);
    let rendered = tmpl
        .replace("__DOTFILES_BASE_MODULE_SOURCE__", &module_source)
        .replace("__DOTFILES_REPO_ROOT__", &hcl_slash(&ctx.repo))
        .replace("__USER_PROFILE__", &hcl_win(&ctx.roots.user_profile))
        .replace("__LOCAL_APP_DATA__", &hcl_win(&ctx.roots.local_app_data));
    if let Err(e) = std::fs::write(&dest, rendered) {
        return Outcome::new(Kind::Failed, format!("{} を書けない ({e})", dest.display()));
    }
    ctx.say(format!("作成しました: {}", dest.display()));
    Outcome::new(
        Kind::Ok,
        format!("minimum 雛形 main.tf を生成した ({})", dest.display()),
    )
    .note("次の手順: dotfiles check で確認し、dotfiles apply で OpenTofu + 自前 Go Provider を適用する")
}

// ---------------------------------------------------------------------------
// ローカル `terraform.tfstate` 読み取り・`dotfiles tofu state list` / `state rm`・`import tofu`
// ---------------------------------------------------------------------------

/// ローカル `terraform.tfstate` から抽出した管理中リソース 1 インスタンス分。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateEntry {
    /// OpenTofu 標準のリソースアドレス (例: `module.base.windotfiles_winget_package.pkg["ntn"]`)
    pub address: String,
    /// `module` プレフィックスを除いた短縮アドレス (例: `windotfiles_winget_package.pkg["ntn"]`)
    pub short_address: String,
    pub resource_type: String,
    pub name: String,
    /// `origin` 属性 (`"installed"` / `"adopted"` 等。属性が無ければ `None`)
    pub origin: Option<String>,
    /// `windotfiles_managed_file` の `path` 属性
    pub managed_file_path: Option<String>,
    /// `windotfiles_managed_file` の `source` 属性
    pub managed_file_source: Option<String>,
}

fn format_index_key(key: Option<&serde_json::Value>) -> String {
    match key {
        Some(serde_json::Value::String(s)) => {
            format!("[{}]", serde_json::to_string(s).unwrap_or_default())
        }
        Some(serde_json::Value::Number(n)) => format!("[{n}]"),
        _ => String::new(),
    }
}

/// `terraform.tfstate` の JSON テキストから管理中 (`mode != "data"`) の全リソースインスタンスを抽出する。
pub fn parse_state_entries(state_json_text: &str) -> Result<Vec<StateEntry>, String> {
    let state: serde_json::Value = serde_json::from_str(state_json_text)
        .map_err(|e| format!("OpenTofu state JSON が壊れている ({e})"))?;
    let Some(obj) = state.as_object() else {
        return Err("OpenTofu state JSON のルートがオブジェクトではない".to_string());
    };
    let Some(resources) = obj.get("resources") else {
        return Ok(Vec::new());
    };
    if resources.is_null() {
        return Ok(Vec::new());
    }
    let Some(arr) = resources.as_array() else {
        return Err("OpenTofu state JSON の resources が配列ではない".to_string());
    };

    let mut entries = Vec::new();
    for res in arr {
        if res.get("mode").and_then(|v| v.as_str()) == Some("data") {
            continue;
        }
        let r_module = res.get("module").and_then(|v| v.as_str()).unwrap_or("");
        let r_type = res.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let r_name = res.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let Some(instances) = res.get("instances").and_then(|v| v.as_array()) else {
            continue;
        };
        for inst in instances {
            let suffix = format_index_key(inst.get("index_key"));
            let short_address = format!("{r_type}.{r_name}{suffix}");
            let address = if r_module.is_empty() {
                short_address.clone()
            } else {
                format!("{r_module}.{short_address}")
            };
            let attrs = inst.get("attributes");
            let origin = attrs
                .and_then(|a| a.get("origin"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let managed_file_path = attrs
                .and_then(|a| a.get("path"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let managed_file_source = attrs
                .and_then(|a| a.get("source"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            entries.push(StateEntry {
                address,
                short_address,
                resource_type: r_type.to_string(),
                name: r_name.to_string(),
                origin,
                managed_file_path,
                managed_file_source,
            });
        }
    }
    entries.sort_by(|a, b| a.address.cmp(&b.address));
    Ok(entries)
}

fn origin_display(origin: Option<&str>) -> (&str, &'static str) {
    match origin {
        Some("installed") => ("installed", "削除時自動撤去"),
        Some("adopted") => ("adopted", "削除時実物保護"),
        Some(other) => (other, "不明"),
        None => ("-", "不明"),
    }
}

/// `dotfiles tofu state list [--tofu-dir <dir>]`:
/// ローカル `terraform.tfstate` を読み込み、管理中の全リソースアドレスと `origin` を一覧表で表示する。
pub fn state_list(ctx: &mut Ctx, _tofu_dir: Option<&Path>) -> Outcome {
    let state_path = state_file_path(&ctx.roots);
    let text = match std::fs::read_to_string(&state_path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            ctx.say(format!(
                "OpenTofu state ({}) がまだ作成されていません。",
                state_path.display()
            ));
            return Outcome::new(
                Kind::Info,
                format!("OpenTofu state 未作成 ({})", state_path.display()),
            )
            .note("先に dotfiles tofu init と dotfiles apply を実行して state を作成してください");
        }
        Err(e) => {
            return Outcome::new(
                Kind::Failed,
                format!("OpenTofu state ({}) が読めない ({e})", state_path.display()),
            );
        }
    };
    let entries = match parse_state_entries(&text) {
        Ok(e) => e,
        Err(e) => return Outcome::new(Kind::Failed, e),
    };
    if entries.is_empty() {
        ctx.say(format!(
            "state ({}) に管理中のリソースはありません (0 件)。",
            state_path.display()
        ));
        return Outcome::new(Kind::Info, "OpenTofu 管理中リソース: 0 件");
    }

    let addr_width = entries
        .iter()
        .map(|e| e.address.len())
        .max()
        .unwrap_or(20)
        .max(20);
    ctx.say(format!("state: {}", state_path.display()));
    ctx.say("");
    ctx.say(format!(
        "{:<addr_width$}  {:<10}  削除時の挙動",
        "リソースアドレス", "origin"
    ));
    ctx.say(format!(
        "{}  {}  {}",
        "-".repeat(addr_width),
        "-".repeat(10),
        "-".repeat(14)
    ));
    let mut installed_count = 0usize;
    let mut adopted_count = 0usize;
    let mut other_count = 0usize;
    for entry in &entries {
        let (label, behavior) = origin_display(entry.origin.as_deref());
        match entry.origin.as_deref() {
            Some("installed") => installed_count += 1,
            Some("adopted") => adopted_count += 1,
            _ => other_count += 1,
        }
        ctx.say(format!(
            "{:<addr_width$}  {:<10}  {behavior}",
            entry.address, label
        ));
    }

    let summary = if other_count > 0 {
        format!(
            "OpenTofu 管理中リソース: {} 件 (installed {installed_count}, adopted {adopted_count}, その他 {other_count})",
            entries.len()
        )
    } else {
        format!(
            "OpenTofu 管理中リソース: {} 件 (installed {installed_count}, adopted {adopted_count})",
            entries.len()
        )
    };
    Outcome::new(Kind::Ok, summary)
}

/// `dotfiles tofu state rm <address>… [--tofu-dir <dir>]`:
/// ローカル `.tofurc`・`TF_DATA_DIR`・`-state=...` を自動配線して `tofu state rm` を実行し、
/// 実物を残したまま OpenTofu の管理外へ安全に切り離す。
pub fn state_rm(ctx: &mut Ctx, tofu_dir: Option<&Path>, addresses: &[String]) -> Outcome {
    if addresses.is_empty() {
        return Outcome::new(
            Kind::Failed,
            "tofu state rm には切り離すリソースアドレス (例: windotfiles_managed_file.demo) を指定してください",
        )
        .note("管理中のリソース一覧は dotfiles tofu state list で確認できます");
    }
    let Some(tofu_exe) = find_tofu_exe(ctx) else {
        return Outcome::new(
            Kind::Missing,
            "tofu.exe が見つからない → dotfiles apply で OpenTofu (手順 opentofu) を入れる",
        )
        .note("PowerShell で Install-OpenTofu または dotfiles apply --steps opentofu");
    };
    let wiring = match ensure_local_wiring(&ctx.roots) {
        Ok(w) => w,
        Err(e) => return Outcome::new(Kind::Failed, e),
    };
    if !wiring.state_path.is_file() {
        return Outcome::new(
            Kind::Failed,
            format!(
                "OpenTofu state ({}) がまだ作成されていません",
                wiring.state_path.display()
            ),
        )
        .note("先に dotfiles tofu init と dotfiles apply を実行して state を作成してください");
    }
    let chdir = match resolve_source(ctx, tofu_dir) {
        TofuSource::Dir(d) => d,
        TofuSource::Both { local, private } => {
            return Outcome::new(
                Kind::Manual,
                format!(
                    "ホスト別 main.tf が 2 つある ({} と {}) → --tofu-dir で 1 つを指定してください",
                    local.display(),
                    private.display()
                ),
            );
        }
        TofuSource::Missing { local, .. } => {
            if tofu_dir.is_some() {
                return Outcome::new(
                    Kind::Failed,
                    format!(
                        "指定された --tofu-dir ({}) に main.tf が見つかりません",
                        local.display()
                    ),
                );
            }
            // main.tf を削除した後に state だけ切り離すケースでも動かせるよう work_root を chdir にする
            wiring.work_root.clone()
        }
    };

    let mut spec = CommandSpec::new(&tofu_exe)
        .arg(format!("-chdir={}", chdir.display()))
        .arg("state")
        .arg("rm")
        .arg("-no-color")
        .arg(format!("-state={}", wiring.state_path.display()))
        .env("TF_CLI_CONFIG_FILE", &wiring.rc_path)
        .env("TF_DATA_DIR", &wiring.data_dir)
        .env("TF_IN_AUTOMATION", "1")
        .timeout(Duration::from_secs(STATE_RM_SECS));
    for addr in addresses {
        spec = spec.arg(addr);
    }

    let res = ctx.sys.run(&spec, &mut |line| ctx.say(strip_ansi(line)));
    match res.exit {
        Exit::Code(0) => Outcome::new(
            Kind::Ok,
            format!(
                "実物を残したまま OpenTofu state から切り離した: {}",
                addresses.join(", ")
            ),
        )
        .note("次回の dotfiles apply で再作成されないよう、main.tf 側の宣言も整理してください"),
        Exit::TimedOut => Outcome::new(
            Kind::Failed,
            format!("tofu state rm がタイムアウトした ({STATE_RM_SECS} 秒で返らなかった)"),
        ),
        _ => Outcome::new(
            Kind::Failed,
            format!("tofu state rm に失敗した: {}", addresses.join(", ")),
        )
        .note("管理中のリソース一覧は dotfiles tofu state list で確認できます"),
    }
}

fn print_import_candidates(ctx: &mut Ctx, candidates: &[&StateEntry], total_entries: usize) {
    if candidates.is_empty() {
        ctx.say(format!(
            "state に逆取り込み可能な windotfiles_managed_file リソースはありません (管理中リソース合計 {total_entries} 件)。"
        ));
        return;
    }
    ctx.say(format!(
        "逆取り込み可能な windotfiles_managed_file リソース候補 ({} 件):",
        candidates.len()
    ));
    for entry in candidates {
        let path_str = entry.managed_file_path.as_deref().unwrap_or("(path なし)");
        let src_info = match entry.managed_file_source.as_deref() {
            Some(src) => format!("source: {src}"),
            None => "inline content".to_string(),
        };
        ctx.say(format!(
            "  {}  (path: {path_str}, {src_info})",
            entry.address
        ));
    }
}

/// `dotfiles import tofu [<resource_address>] [--into <dir>]`:
/// `terraform.tfstate` から対象リソースを特定し、`windotfiles_managed_file` の現地ファイルを
/// repo 側の元ファイル (`source`) へ逆取り込みする（inline `content` 等の場合は取り込みガイドを出す）。
/// リソースアドレスを省略した場合や見つからない場合は、state 内の取り込み可能な候補一覧を表示して案内する。
pub fn import_resource(ctx: &mut Ctx, names: &[String], into: Option<&Path>) -> Outcome {
    let state_path = state_file_path(&ctx.roots);
    let text = match std::fs::read_to_string(&state_path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Outcome::new(
                Kind::Failed,
                format!(
                    "OpenTofu state ({}) がまだ作成されていません",
                    state_path.display()
                ),
            )
            .note("先に dotfiles tofu init と dotfiles apply を実行して state を作成してください");
        }
        Err(e) => {
            return Outcome::new(
                Kind::Failed,
                format!("OpenTofu state ({}) が読めない ({e})", state_path.display()),
            )
            .note("先に dotfiles apply で OpenTofu の state を作成してください");
        }
    };
    let entries = match parse_state_entries(&text) {
        Ok(e) => e,
        Err(e) => return Outcome::new(Kind::Failed, e),
    };
    let candidates: Vec<&StateEntry> = entries
        .iter()
        .filter(|e| e.resource_type == "windotfiles_managed_file")
        .collect();

    let Some(address) = names.first() else {
        print_import_candidates(ctx, &candidates, entries.len());
        if let Some(first) = candidates.first() {
            let mut o = Outcome::new(
                Kind::Manual,
                format!(
                    "取り込むリソースアドレスを指定してください (windotfiles_managed_file 候補 {} 件)",
                    candidates.len()
                ),
            );
            o = o.note(format!(
                "[段 1: コマンド] 例: dotfiles import tofu {}",
                first.address
            ));
            for c in candidates.iter().take(10) {
                o = o.note(format!("候補: {}", c.address));
            }
            if entries.len() > candidates.len() {
                o = o.note(format!(
                    "全管理中リソース ({} 件) は dotfiles tofu state list で確認できます",
                    entries.len()
                ));
            }
            return o;
        }
        return Outcome::new(
            Kind::Info,
            format!(
                "state に取り込み可能な windotfiles_managed_file がありません (管理中リソース合計 {} 件)",
                entries.len()
            ),
        )
        .note("管理中の全リソース一覧は dotfiles tofu state list で確認できます");
    };

    if let Some(entry) = entries
        .iter()
        .find(|e| e.address == *address || e.short_address == *address)
    {
        if entry.resource_type == "windotfiles_managed_file" {
            let Some(live_path) = entry.managed_file_path.as_deref() else {
                return Outcome::new(Kind::Failed, format!("{address} の path 属性が空です"));
            };
            let live_bytes = match std::fs::read(live_path) {
                Ok(b) => b,
                Err(e) => {
                    return Outcome::new(
                        Kind::Failed,
                        format!("現地ファイル {live_path} が読めない ({e})"),
                    );
                }
            };
            if let Some(src_path) = entry.managed_file_source.as_deref() {
                let target_src = if let Some(into_dir) = into {
                    if let Ok(rel) = Path::new(src_path).strip_prefix(&ctx.repo) {
                        into_dir.join(rel)
                    } else {
                        PathBuf::from(src_path)
                    }
                } else {
                    PathBuf::from(src_path)
                };
                if let Err(e) = std::fs::write(&target_src, &live_bytes) {
                    return Outcome::new(
                        Kind::Failed,
                        format!("{} へ書き込めない ({e})", target_src.display()),
                    );
                }
                ctx.say(format!(
                    "逆取り込みしました: {live_path} -> {}",
                    target_src.display()
                ));
                return Outcome::new(
                    Kind::Ok,
                    format!(
                        "{address} の現地ファイルを {} へ取り込んだ",
                        target_src.display()
                    ),
                )
                .note(
                    "git diff を確認し、dotfiles apply で state の last_applied_sha256 を同期する",
                );
            }
            ctx.say(format!(
                "{address} は inline content で定義されています。現地ファイル ({live_path}) の内容を main.tf の content に反映してください:"
            ));
            ctx.say(String::from_utf8_lossy(&live_bytes));
            return Outcome::new(
                Kind::Manual,
                format!(
                    "{address} は inline content のため、上の現地内容を main.tf へ写してから dotfiles apply する"
                ),
            );
        }
        return Outcome::new(
            Kind::Manual,
            format!(
                "{address} ({}) はファイル逆取り込み対象外です。main.tf の宣言値を現地値に合わせてから dotfiles apply してください",
                entry.resource_type
            ),
        );
    }

    print_import_candidates(ctx, &candidates, entries.len());
    let mut o = Outcome::new(
        Kind::Failed,
        format!("state にリソース {address} が見つかりません"),
    );
    for c in candidates.iter().take(10) {
        o = o.note(format!("取り込み候補: {}", c.address));
    }
    o.note("管理中の全リソース一覧は dotfiles tofu state list で確認できます")
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - main.tf の pilot_steps 抽出が `#`・`//`・`/* ... */`・ヒアドキュメント・文字列リテラル・部分一致識別子・比較式を無視し、重複除去して手順 ID を拾うこと
    //! - 未対応の pilot_steps ID は delegated_step_ids に含めず (旧手順の誤スキップ防止)、手順 tofu の run が Kind::Failed で明示エラーを返すこと
    //! - SUPPORTED_PILOT_STEPS と win/tofu/modules/base/locals.tf の対応一覧・Gate 条件・winget 版固定スクリプト・cua-driver manifest YAML が 100% 一致すること
    //! - 移管対象ステップが pilot_steps に含まれたときに runner::execute / execute_with_jobs で確実に Kind::Info スキップされ二重管理にならないこと
    //! - tofu plan の Plan 行・アクション行・3-way 衝突マーカー ([DOTFILES_CONFLICT_3WAY]) を正しく分類すること
    //! - dotfiles tofu init で minimum 雛形が生成され、既存ファイルは --force なしで上書きしないこと
    //! - dotfiles import tofu で windotfiles_managed_file の現地変更を source ファイルへ逆取り込みでき、省略時・未発見時は候補一覧を案内すること
    //! - tofu show -json の resource_changes から純粋な ["delete"] のみを抽出し、replace (["delete","create"] / ["create","delete"]) を除外すること
    //! - LinkPickerDefaultBrowserGuard が link-picker 削除予定時の既定ブラウザ判定 (Chrome 通過 / Link Picker ブロック / --force でも停止 / replace 誤発火なし) とフェイルセーフを正しく行うこと
    //! - dotfiles tofu state list / state rm の state 読み取り (installed/adopted・未作成時メッセージ) と引数・環境変数配線が正しいこと

    use super::*;
    use crate::host::{Groups, parse};
    use crate::process::RunResult;
    use crate::testutil::{FakeSys, TempDir};

    #[test]
    fn extracts_pilot_steps_ignoring_comments_strings_heredocs_and_duplicates() {
        let tf = r#"
# pilot_steps = ["line-comment"]
// pilot_steps = ["slash-comment"]
/*
  pilot_steps = [
    "block-comment-1",
    "block-comment-2",
  ]
*/
locals {
  note = "pilot_steps = [\"inside-string\"]"
  doc  = <<-EOF
    pilot_steps = ["inside-heredoc"]
  EOF
  my_pilot_steps    = ["prefix-ident"]
  pilot_steps_extra = ["suffix-ident"]
  cond              = var.pilot_steps == ["equality-expr"]
}

module "base" {
  pilot_steps = [
    "orca-settings", # inline hash comment
    "cua-driver",    // inline slash comment
    /* inline block */ "ntn",
    "orca-settings", # duplicate should be removed preserving order
    "mise-shims-path"
  ]
}

module "extra" {
  pilot_steps = ["cua-driver", "discord"]
}
"#;
        assert_eq!(
            extract_pilot_steps(tf),
            vec![
                "orca-settings".to_string(),
                "cua-driver".to_string(),
                "ntn".to_string(),
                "mise-shims-path".to_string(),
                "discord".to_string(),
            ]
        );
        assert!(extract_pilot_steps("module \"base\" { pilot_steps = [] }").is_empty());
        assert!(
            extract_pilot_steps("/* unclosed block comment pilot_steps = [\"ntn\"]").is_empty()
        );
    }

    #[test]
    fn unknown_pilot_steps_are_excluded_from_delegation_and_fail_tofu_run() {
        let t = TempDir::new("tofu-unknown-pilots");
        t.write(
            "tofu/main.tf",
            r#"
module "base" {
  pilot_steps = ["orca-settings", "discord-settings", "ntn", "typo-step"]
}
"#,
        );
        let roots = Roots::from_home(&t.path().join("home"));
        // tofu.exe も外部プロセスも一切呼ばずに設定エラーで止まることを確かめる
        let sys = FakeSys::new(|c| {
            panic!(
                "未知の pilot_steps があるときは外部コマンドを呼ばない: {:?}",
                c.args_lossy()
            )
        });
        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let step = Tofu {
            tofu_dir: Some(t.path().join("tofu")),
        };

        let mut out = Vec::new();
        let ctx = Ctx {
            repo: t.path().join("repo"),
            roots: roots.clone(),
            state_dir: t.path().join("state"),
            host: host.clone(),
            sys: &sys,
            out: &mut out,
        };
        // delegated_step_ids は対応済みの ID のみを返し、未対応 ID (discord-settings, typo-step) を誤スキップさせない
        assert_eq!(
            step.delegated_step_ids(&ctx),
            vec!["orca-settings".to_string(), "ntn".to_string()]
        );

        for mode in [
            Mode::Check,
            Mode::DryRun { force: false },
            Mode::Apply { force: false },
        ] {
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host: host.clone(),
                sys: &sys,
                out: &mut out,
            };
            let res = step.run(&mut ctx, mode);
            assert_eq!(res.len(), 1, "{mode:?}");
            assert_eq!(res[0].kind, Kind::Failed, "{mode:?}: {res:?}");
            assert!(
                res[0].text.contains("discord-settings, typo-step"),
                "{mode:?}: {:?}",
                res[0]
            );
            assert!(
                res[0]
                    .notes
                    .iter()
                    .any(|n| n.contains("対応している pilot_steps:")),
                "{mode:?}: {:?}",
                res[0]
            );
        }
    }

    #[test]
    fn real_runner_skips_migrated_steps_when_listed_in_pilot_steps() {
        let t = TempDir::new("tofu-runner-skip");
        t.write(
            "tofu/main.tf",
            r#"
module "base" {
  pilot_steps = [
    "pr-assignee",
    "claude-t3",
    "ntn",
    "orca-settings",
    "mise-shims-path",
  ]
}
"#,
        );
        let roots = Roots::from_home(&t.path().join("home"));
        let prov_bin = provider_binary_path(&roots);
        std::fs::create_dir_all(prov_bin.parent().unwrap()).unwrap();
        std::fs::write(&prov_bin, b"fake").unwrap();

        // 移管された手順がもし誤って実行されたら pwsh 等を呼びに行くかファイルを書きに行くため、tofu 以外のコマンド呼び出しは panic させる
        let sys = FakeSys::new(|c| {
            let prog = c.program.to_string_lossy();
            assert!(
                prog.contains("tofu"),
                "移管済み手順が外部コマンドを実行してしまった: {prog} {:?}",
                c.args_lossy()
            );
            let args = c.args_lossy();
            if args.iter().any(|a| a == "init") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["initialized".into()],
                }
            } else {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["No changes.".into()],
                }
            }
        })
        .with_program("tofu", "C:/tofu/tofu.exe");

        let host = parse(
            "group = \"almost\"\n[agents]\nprAssignee = \"alice\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();

        let selected_ids = [
            "pr-assignee",
            "claude-t3",
            "tofu",
            "ntn",
            "mise-shims-path",
            "orca-settings",
        ];
        let build_subset = || -> Vec<Box<dyn Step>> {
            crate::steps::all_with(crate::steps::Options {
                tofu_dir: Some(t.path().join("tofu")),
                ..Default::default()
            })
            .into_iter()
            .filter(|s| selected_ids.contains(&s.info().id))
            .collect()
        };

        for (mode, jobs) in [
            (Mode::Check, 1usize),
            (Mode::Check, 4usize),
            (Mode::Apply { force: false }, 1usize),
            (Mode::Apply { force: false }, 4usize),
        ] {
            let subset = build_subset();
            let mut out = Vec::new();
            let rows = {
                let mut ctx = Ctx {
                    repo: t.path().join("repo"),
                    roots: roots.clone(),
                    state_dir: t.path().join("state"),
                    host: host.clone(),
                    sys: &sys,
                    out: &mut out,
                };
                crate::runner::execute_with_jobs(&mut ctx, mode, &subset, jobs)
            };
            for id in [
                "pr-assignee",
                "claude-t3",
                "ntn",
                "mise-shims-path",
                "orca-settings",
            ] {
                let row = rows.iter().find(|r| r.id == id).unwrap();
                assert_eq!(row.kind, Kind::Info, "{mode:?} jobs={jobs} {id}: {row:?}");
                assert_eq!(row.text, "OpenTofu 層へ移管済み (手順 tofu で管理)");
            }
            let tofu_row = rows.iter().find(|r| r.id == "tofu").unwrap();
            assert_eq!(tofu_row.kind, Kind::Ok, "{mode:?} jobs={jobs}");
            // runner 側の pr-assignee.json や ~/.claude/t3 は一切書かれていないこと (OpenTofu 層へ完全委譲)
            assert!(
                !roots
                    .user_profile
                    .join(".local/state/dotfiles/pr-assignee.json")
                    .exists()
            );
            assert!(!roots.user_profile.join(".claude/t3").exists());
        }
    }

    #[test]
    fn supported_pilot_steps_match_base_module_and_runner_contracts() {
        // 1. SUPPORTED_PILOT_STEPS 自体の昇順ソート・重複なし・件数
        assert_eq!(SUPPORTED_PILOT_STEPS.len(), 49);
        for pair in SUPPORTED_PILOT_STEPS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "SUPPORTED_PILOT_STEPS が昇順ソートされていないか重複している: {pair:?}"
            );
        }

        // 2. 全 ID が steps::all() に ported=true で実在すること
        let all_steps = crate::steps::all();
        let step_by_id: std::collections::BTreeMap<&str, StepInfo> =
            all_steps.iter().map(|s| (s.info().id, s.info())).collect();
        for &id in SUPPORTED_PILOT_STEPS {
            let Some(info) = step_by_id.get(id) else {
                panic!("SUPPORTED_PILOT_STEPS の {id} が steps::all() に存在しない");
            };
            assert!(info.ported, "{id} は ported == true でなければならない");
            assert!(
                !matches!(
                    id,
                    "bootstrap" | "winget" | "opentofu" | "tofu-provider" | "tofu"
                ),
                "基盤手順 {id} は pilot_steps に含めない"
            );
        }

        // 3. 実行時に win/tofu/modules/base/locals.tf を読み、supported_pilot_steps と 100% 一致することを検証
        //    (tests/embeds.rs の契約を守るため include_str! は使わず実行時に読む)
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let locals_path = repo_root.join("win/tofu/modules/base/locals.tf");
        let locals_tf = std::fs::read_to_string(&locals_path)
            .unwrap_or_else(|e| panic!("{} が読めない: {e}", locals_path.display()));

        let tokens = tokenize_hcl(&locals_tf);
        let mut hcl_supported = Vec::new();
        for idx in 0..tokens.len().saturating_sub(2) {
            if tokens[idx] == HclToken::Ident("supported_pilot_steps")
                && tokens[idx + 1] == HclToken::Assign
                && tokens[idx + 2] == HclToken::LBracket
            {
                let mut k = idx + 3;
                while k < tokens.len() && tokens[k] != HclToken::RBracket {
                    if let HclToken::Str(s) = &tokens[k] {
                        hcl_supported.push(s.clone());
                    }
                    k += 1;
                }
                break;
            }
        }
        assert_eq!(
            hcl_supported,
            SUPPORTED_PILOT_STEPS
                .iter()
                .map(|s| (*s).to_string())
                .collect::<Vec<_>>(),
            "locals.tf の supported_pilot_steps と SUPPORTED_PILOT_STEPS が一致しない"
        );

        // 4. 各手順の Gate 条件が groups.json の全グループ (minimum / almost / all) と一致し、
        //    かつ locals.tf の step_gates に全キーが定義されていること
        for &id in SUPPORTED_PILOT_STEPS {
            assert!(
                locals_tf.contains(&format!("\"{id}\"")),
                "locals.tf に \"{id}\" の定義が見当たらない"
            );
            let gate = step_by_id[id].gate;
            match gate {
                Gate::Always => {}
                Gate::Tool(sw) => {
                    assert!(
                        locals_tf.contains(&format!("effective_tools[\"{sw}\"]")),
                        "locals.tf が {id} の Gate スイッチ {sw} を参照していない"
                    );
                }
                Gate::AllTools(sws) | Gate::AnyTool(sws) => {
                    for &sw in sws {
                        assert!(
                            locals_tf.contains(&format!("\"{sw}\"")),
                            "locals.tf が {id} の Gate スイッチ {sw} を参照していない"
                        );
                    }
                }
            }
        }

        // 5. locals.tf が win/pins.json を jsondecode で読み、各ツールの版・SHA-256・package_id が整合することを検証
        assert!(
            locals_tf.contains("win/pins.json") && locals_tf.contains("jsondecode("),
            "locals.tf が win/pins.json を jsondecode で読んでいない"
        );
        assert!(
            !locals_tf
                .lines()
                .any(|l| !l.trim_start().starts_with('#') && l.contains(".ps1")),
            "locals.tf に Install-*.ps1 の直接参照が残っている"
        );
        let pins_root = crate::pins::load_root(&repo_root.join(crate::pins::PINS_REL)).unwrap();

        let pinned_winget = [
            ("ntn", "win/ntn/Install-Ntn.ps1", "Notion.ntn"),
            ("ghq", "win/ghq/Install-Ghq.ps1", "x-motemen.ghq"),
            ("fzf", "win/fzf/Install-Fzf.ps1", "junegunn.fzf"),
            (
                "starship",
                "win/starship/Install-Starship.ps1",
                "Starship.Starship",
            ),
            ("mise", "win/mise/Install-Mise.ps1", "jdx.mise"),
            ("glab", "win/glab/Install-Glab.ps1", "GLab.GLab"),
            ("aws-cli", "win/aws-cli/Install-AwsCli.ps1", "Amazon.AWSCLI"),
        ];
        assert!(
            locals_tf.contains("local.win_pins[step_id].package_id")
                && locals_tf.contains("local.win_pins[step_id].version"),
            "locals.tf が local.win_pins[step_id] から package_id と version を読んでいない"
        );
        for (id, rel, pkg_id) in pinned_winget {
            let entry = crate::pins::tool_entry(&pins_root, id)
                .unwrap_or_else(|| panic!("win/pins.json に {id} が無い"));
            assert_eq!(
                entry.get("kind").and_then(serde_json::Value::as_str),
                Some("winget"),
                "{id}"
            );
            assert_eq!(
                entry.get("package_id").and_then(serde_json::Value::as_str),
                Some(pkg_id),
                "{id}"
            );
            let ver = entry
                .get("version")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            assert!(!ver.is_empty(), "{id}: version が空");
            let spec = crate::steps::ps1::SPECS
                .iter()
                .find(|s| s.id == id)
                .unwrap_or_else(|| panic!("ps1::SPECS に {id} が無い"));
            assert_eq!(spec.script, rel);
            assert_eq!(spec.policy, crate::steps::ps1::Policy::Sync, "{id}");
            assert!(!spec.uac, "{id} は user-scope のはず");
            assert!(
                spec.package.contains(pkg_id),
                "{id}: spec.package={} に {pkg_id} が無い",
                spec.package
            );
            assert!(
                locals_tf.contains(&format!("\"{id}\"")),
                "locals.tf に \"{id}\" が無い"
            );
        }

        let unpinned_winget = [
            ("notion-app", "Notion.Notion", None),
            ("discord", "Discord.Discord", None),
            ("slack", "SlackTechnologies.Slack", None),
            ("gemini-desktop", "Google.GeminiDesktop", None),
            ("treesize", "JAMSoftware.TreeSize.Free", None),
            ("line", "XPFCC4CD725961", Some("msstore")),
            ("op-cli", "AgileBits.1Password.CLI", None),
        ];
        for (id, pkg_id, src_opt) in unpinned_winget {
            let spec = crate::steps::ensure::SPECS
                .iter()
                .find(|s| s.id == id)
                .unwrap_or_else(|| panic!("ensure::SPECS に {id} が無い"));
            assert!(!spec.uac, "{id} は user-scope のはず");
            let id_param = spec
                .params
                .iter()
                .find(|(k, _)| *k == "Id")
                .map(|(_, v)| *v);
            assert_eq!(id_param, Some(pkg_id), "{id}");
            let src_param = spec
                .params
                .iter()
                .find(|(k, _)| *k == "Source")
                .map(|(_, v)| *v);
            assert_eq!(src_param, src_opt, "{id}");
            assert!(
                locals_tf.contains(&format!("\"{pkg_id}\"")),
                "locals.tf に {pkg_id} が無い"
            );
        }

        // 自己更新許容 winget 4 種 (agy / t3-code / thorium / orca) の win/pins.json + ps1::SPECS 整合
        let self_updating_winget = [
            ("agy", "win/agy/Install-Agy.ps1", "Google.AntigravityCLI"),
            (
                "t3-code",
                "win/t3-code/Install-T3Code.ps1",
                "T3Tools.T3Code",
            ),
            (
                "thorium",
                "win/thorium/Install-Thorium.ps1",
                "EDRLab.Thorium",
            ),
            ("orca", "win/orca/Install-Orca.ps1", "StablyAI.Orca"),
        ];
        for (id, rel, pkg_id) in self_updating_winget {
            let entry = crate::pins::tool_entry(&pins_root, id)
                .unwrap_or_else(|| panic!("win/pins.json に {id} が無い"));
            assert_eq!(
                entry.get("kind").and_then(serde_json::Value::as_str),
                Some("winget"),
                "{id}"
            );
            assert_eq!(
                entry.get("package_id").and_then(serde_json::Value::as_str),
                Some(pkg_id),
                "{id}"
            );
            let spec = crate::steps::ps1::SPECS
                .iter()
                .find(|s| s.id == id)
                .unwrap_or_else(|| panic!("ps1::SPECS に {id} が無い"));
            assert_eq!(spec.script, rel);
            assert_eq!(spec.policy, crate::steps::ps1::Policy::Warn, "{id}");
            assert!(!spec.uac, "{id} は user-scope のはず");
            assert!(
                locals_tf.contains(&format!("\"{id}\"")),
                "locals.tf に \"{id}\" が無い"
            );
        }

        // per-user MSI 3 種 (ask-reason / link-picker / pjpd) の win/pins.json 整合
        for id in ["ask-reason", "link-picker", "pjpd"] {
            let entry = crate::pins::tool_entry(&pins_root, id)
                .unwrap_or_else(|| panic!("win/pins.json に {id} が無い"));
            let ver = entry
                .get("version")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_else(|| panic!("{id} に version が無い"));
            let msi_sha = entry
                .get("releases")
                .and_then(serde_json::Value::as_object)
                .and_then(|r| r.get(ver))
                .and_then(serde_json::Value::as_object)
                .and_then(|e| e.get("msi"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_else(|| panic!("{id} の固定版に msi SHA-256 が無い"));
            assert!(crate::pins::is_sha256(msi_sha), "{id}: {msi_sha}");
            assert!(
                locals_tf.contains(&format!("win_pins[\"{id}\"]")),
                "locals.tf が win_pins[\"{id}\"] を参照していない"
            );
        }

        // cc-pages の win/pins.json 版・amd64/arm64 SHA-256 整合
        let ccp = crate::pins::tool_entry(&pins_root, "cc-pages")
            .expect("win/pins.json に cc-pages が無い");
        let ccp_ver = ccp
            .get("version")
            .and_then(serde_json::Value::as_str)
            .expect("cc-pages に version が無い");
        for arch_key in ["amd64", "arm64"] {
            let sha = ccp
                .get("releases")
                .and_then(serde_json::Value::as_object)
                .and_then(|r| r.get(ccp_ver))
                .and_then(serde_json::Value::as_object)
                .and_then(|e| e.get(arch_key))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_else(|| panic!("cc-pages に {arch_key} SHA-256 が無い"));
            assert!(crate::pins::is_sha256(sha), "cc-pages {arch_key}: {sha}");
        }
        assert!(locals_tf.contains("win_pins[\"cc-pages\"]"));

        // claude-env の GIT_CONFIG / VARS が locals.tf と完全一致していること
        for (k, v) in crate::steps::claude_env::GIT_CONFIG {
            assert!(
                locals_tf.contains(&format!("key = \"{k}\", value = \"{v}\"")),
                "locals.tf の claude_env_git_config に ({k}, {v}) が無い"
            );
        }
        for (k, v) in crate::steps::claude_env::VARS {
            assert!(
                locals_tf.contains(k) && locals_tf.contains(&format!("\"{v}\"")),
                "locals.tf の claude_env_static_vars に ({k}, {v}) が無い"
            );
        }

        // agy-keybindings / claude-model-settings / claude-footer-links / claude-statusline / hc-core-at-logon の整合
        assert!(
            locals_tf.contains("\"prompt.submit_alternate\" = [\"ctrl+enter\", \"alt+m\"]"),
            "locals.tf の agy_keybindings_managed_json が agy_keybindings.rs と一致しない"
        );
        assert!(
            locals_tf.contains(crate::steps::claude_model_settings::SOURCE)
                && repo_root
                    .join(crate::steps::claude_model_settings::SOURCE)
                    .is_file(),
            "locals.tf が claude_model_settings::SOURCE を参照していない"
        );
        assert!(
            locals_tf.contains(crate::steps::claude_footer_links::SOURCE)
                && repo_root
                    .join(crate::steps::claude_footer_links::SOURCE)
                    .is_file(),
            "locals.tf が claude_footer_links::SOURCE を参照していない"
        );
        assert!(
            locals_tf.contains(crate::steps::claude_statusline::COMMAND),
            "locals.tf が claude_statusline::COMMAND を参照していない"
        );
        assert!(
            locals_tf.contains(crate::steps::hc_core_at_logon::DESCRIPTION),
            "locals.tf の hc_core_at_logon_task_description が hc_core_at_logon::DESCRIPTION と一致しない"
        );

        // mupdf / gcloud の win/pins.json 版・zip SHA-256 整合
        for id in ["mupdf", "gcloud"] {
            let entry = crate::pins::tool_entry(&pins_root, id)
                .unwrap_or_else(|| panic!("win/pins.json に {id} が無い"));
            let ver = entry
                .get("version")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_else(|| panic!("{id} に version が無い"));
            let zip_sha = entry
                .get("releases")
                .and_then(serde_json::Value::as_object)
                .and_then(|r| r.get(ver))
                .and_then(serde_json::Value::as_object)
                .and_then(|e| e.get("zip"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_else(|| panic!("{id} の固定版に zip SHA-256 が無い"));
            assert!(crate::pins::is_sha256(zip_sha), "{id}: {zip_sha}");
            assert!(
                locals_tf.contains(&format!("win_pins[\"{id}\"]")),
                "locals.tf が win_pins[\"{id}\"] を参照していない"
            );
        }

        // cua-driver の win/pins.json 版・SHA-256 整合と claude-t3 ファイル実在確認
        let cua = crate::pins::tool_entry(&pins_root, "cua-driver")
            .expect("win/pins.json に cua-driver が無い");
        let cua_ver = cua
            .get("version")
            .and_then(serde_json::Value::as_str)
            .expect("cua-driver に version が無い");
        let cua_sha = cua
            .get("releases")
            .and_then(serde_json::Value::as_object)
            .and_then(|r| r.get(cua_ver))
            .and_then(serde_json::Value::as_object)
            .and_then(|e| e.get("zip"))
            .and_then(serde_json::Value::as_str)
            .expect("cua-driver の固定版に zip SHA-256 が無い");
        assert!(
            crate::pins::is_sha256(cua_sha),
            "cua-driver の zip SHA-256 が不正: {cua_sha}"
        );
        assert!(
            locals_tf.contains("win_pins[\"cua-driver\"]"),
            "locals.tf が win_pins[\"cua-driver\"] を参照していない"
        );
        for name in crate::steps::claude_t3::FILES {
            let bytes = crate::steps::claude_t3::read_source(
                &repo_root.join(crate::steps::claude_t3::SOURCE),
                name,
            )
            .unwrap();
            assert!(!bytes.is_empty());
        }
    }

    #[test]
    fn cua_driver_manifest_in_base_module_matches_runner() {
        let local_app_data = "C:\\Users\\example\\AppData\\Local";
        let expected = crate::steps::cua_driver::manifest_yaml(Path::new(local_app_data));

        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let locals_tf =
            std::fs::read_to_string(repo_root.join("win/tofu/modules/base/locals.tf")).unwrap();
        let tokens = tokenize_hcl(&locals_tf);
        let mut lines = Vec::new();
        for idx in 0..tokens.len().saturating_sub(3) {
            if tokens[idx] == HclToken::Ident("cua_driver_manifest_yaml")
                && tokens[idx + 1] == HclToken::Assign
                && tokens[idx + 2] == HclToken::Ident("join")
            {
                let mut k = idx + 3;
                while k < tokens.len() && tokens[k] != HclToken::LBracket {
                    k += 1;
                }
                k += 1;
                while k < tokens.len() && tokens[k] != HclToken::RBracket {
                    if let HclToken::Str(s) = &tokens[k] {
                        lines.push(s.clone());
                    }
                    k += 1;
                }
                break;
            }
        }
        assert!(
            !lines.is_empty(),
            "locals.tf から cua_driver_manifest_yaml の行配列を抽出できるはず"
        );
        let escape_yaml = |p: &str| format!("\"{}\"", p.replace('\\', "\\\\").replace('"', "\\\""));
        let joined = lines
            .join("\n")
            .replace(
                "${local.cua_app_paths_yaml.link_picker}",
                &escape_yaml(&format!(
                    "{local_app_data}\\Programs\\link-picker\\link-picker.exe"
                )),
            )
            .replace(
                "${local.cua_app_paths_yaml.orca}",
                &escape_yaml(&format!("{local_app_data}\\Programs\\orca\\Orca.exe")),
            )
            .replace(
                "${local.cua_app_paths_yaml.t3}",
                &escape_yaml(&format!("{local_app_data}\\Programs\\T3 Code\\T3 Code.exe")),
            )
            .replace(
                "${local.cua_app_paths_yaml.t3_beta}",
                &escape_yaml(&format!(
                    "{local_app_data}\\Programs\\T3 Code (Beta)\\T3 Code (Beta).exe"
                )),
            )
            .replace(
                "${local.cua_app_paths_yaml.onedrive}",
                &escape_yaml(&format!(
                    "{local_app_data}\\Microsoft\\OneDrive\\OneDrive.exe"
                )),
            );

        let expected_str = String::from_utf8(expected).unwrap();
        assert_eq!(joined, expected_str);
    }

    #[test]
    fn parses_plan_counts_and_actions() {
        let lines = vec![
            "  # windotfiles_managed_file.demo will be created".to_string(),
            "  # windotfiles_env_var.old will be destroyed".to_string(),
            "Plan: 1 to add, 0 to change, 1 to destroy.".to_string(),
        ];
        assert_eq!(
            parse_plan_counts(&lines),
            Some(PlanCounts {
                add: 1,
                change: 0,
                destroy: 1,
                forget: 0,
            })
        );
        let with_forget = vec![
            "  # windotfiles_managed_file.keep will be removed from the OpenTofu state but will not be destroyed".to_string(),
            "Plan: 0 to add, 0 to change, 5 to destroy, 1 to forget.".to_string(),
        ];
        assert_eq!(
            parse_plan_counts(&with_forget),
            Some(PlanCounts {
                add: 0,
                change: 0,
                destroy: 5,
                forget: 1,
            })
        );
        assert_eq!(
            parse_plan_actions(&with_forget),
            vec![
                "windotfiles_managed_file.keep will be removed from the OpenTofu state but will not be destroyed"
            ]
        );
        assert_eq!(
            parse_plan_actions(&lines),
            vec![
                "windotfiles_managed_file.demo will be created",
                "windotfiles_env_var.old will be destroyed"
            ]
        );
    }

    #[test]
    fn detects_three_way_conflict_as_manual_with_three_choices() {
        let t = TempDir::new("tofu-conflict");
        t.write("tofu/main.tf", "provider \"windotfiles\" {}\n");
        let roots = Roots::from_home(&t.path().join("home"));
        let prov_bin = provider_binary_path(&roots);
        std::fs::create_dir_all(prov_bin.parent().unwrap()).unwrap();
        std::fs::write(&prov_bin, b"fake").unwrap();

        let sys = FakeSys::new(|c| {
            let args = c.args_lossy();
            if args.iter().any(|a| a == "init") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["initialized".into()],
                }
            } else {
                RunResult {
                    exit: Exit::Code(1),
                    output: vec![
                        format!("Error: {CONFLICT_MARKER} managed_file の上書きを停止: C:\\a.txt"),
                        "│ 対象: C:\\a.txt".into(),
                        "│ -manual".into(),
                        "│ +desired".into(),
                    ],
                }
            }
        })
        .with_program("tofu", "C:/tofu/tofu.exe");

        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            roots,
            state_dir: t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };
        let res = Tofu {
            tofu_dir: Some(t.path().join("tofu")),
        }
        .run(&mut ctx, Mode::Check);
        assert_eq!(res[0].kind, Kind::Manual);
        assert!(res[0].text.contains("3-way 衝突"));
        assert!(
            res[0]
                .notes
                .iter()
                .any(|n| n.contains("dotfiles import tofu"))
        );
        assert!(
            res[0]
                .notes
                .iter()
                .any(|n| n.contains("dotfiles apply --steps tofu --force"))
        );
        assert!(res[0].notes.iter().any(|n| n.contains("removed {")));
    }

    #[test]
    fn init_template_and_import_resource_work() {
        let t = TempDir::new("tofu-init-import");
        t.write(
            &format!("repo/{MINIMUM_TEMPLATE_REL}"),
            "repo=__DOTFILES_REPO_ROOT__\nhome=__USER_PROFILE__\n",
        );
        let roots = Roots::from_home(&t.path().join("home"));
        let sys = FakeSys::new(|_| unreachable!());
        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            roots: roots.clone(),
            state_dir: t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };

        let o1 = init_minimum_template(&mut ctx, None, false);
        assert_eq!(o1.kind, Kind::Ok);
        let generated = local_tofu_dir(&roots.user_profile).join("main.tf");
        assert!(generated.is_file());
        // 2 回目は --force なしで Manual
        let o2 = init_minimum_template(&mut ctx, None, false);
        assert_eq!(o2.kind, Kind::Manual);

        // import tofu で現地ファイルを source へ逆取り込み
        let live = t.path().join("live.conf");
        let src = t.path().join("repo").join("win").join("demo.conf");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&live, "gui-edited\n").unwrap();
        std::fs::write(&src, "repo-orig\n").unwrap();
        let state_p = state_file_path(&roots);
        std::fs::create_dir_all(state_p.parent().unwrap()).unwrap();
        let state_json = serde_json::json!({
            "version": 4,
            "resources": [{
                "type": "windotfiles_managed_file",
                "name": "demo",
                "instances": [{
                    "attributes": {
                        "path": live.to_string_lossy(),
                        "source": src.to_string_lossy()
                    }
                }]
            }]
        });
        std::fs::write(&state_p, serde_json::to_string_pretty(&state_json).unwrap()).unwrap();

        let imp = import_resource(
            &mut ctx,
            &["windotfiles_managed_file.demo".to_string()],
            None,
        );
        assert_eq!(imp.kind, Kind::Ok, "{imp:?}");
        assert_eq!(std::fs::read_to_string(&src).unwrap(), "gui-edited\n");
    }

    #[test]
    fn parses_plan_deletes_distinguishing_pure_delete_from_replace_and_forget() {
        let json = serde_json::json!({
            "format_version": "1.2",
            "resource_changes": [
                {
                    "address": "windotfiles_managed_file.created",
                    "mode": "managed",
                    "type": "windotfiles_managed_file",
                    "name": "created",
                    "change": { "actions": ["create"], "before": null, "after": {} }
                },
                {
                    "address": "module.base.windotfiles_msi_package.link_picker_replace",
                    "mode": "managed",
                    "type": "windotfiles_msi_package",
                    "name": "link_picker_replace",
                    "change": {
                        "actions": ["delete", "create"],
                        "before": { "display_name_prefix": "Link Picker" },
                        "after": { "display_name_prefix": "Link Picker" }
                    }
                },
                {
                    "address": "module.base.windotfiles_msi_package.link_picker_cbd",
                    "mode": "managed",
                    "type": "windotfiles_msi_package",
                    "name": "link_picker_cbd",
                    "change": {
                        "actions": ["create", "delete"],
                        "before": { "display_name_prefix": "Link Picker" },
                        "after": { "display_name_prefix": "Link Picker" }
                    }
                },
                {
                    "address": "windotfiles_managed_file.forgotten",
                    "mode": "managed",
                    "type": "windotfiles_managed_file",
                    "name": "forgotten",
                    "change": { "actions": ["forget"], "before": {}, "after": null }
                },
                {
                    "address": "data.windotfiles_something.readonly",
                    "mode": "data",
                    "type": "windotfiles_something",
                    "name": "readonly",
                    "change": { "actions": ["delete"], "before": {}, "after": null }
                },
                {
                    "address": "module.base.windotfiles_msi_package.link_picker",
                    "mode": "managed",
                    "type": "windotfiles_msi_package",
                    "name": "link_picker",
                    "change": {
                        "actions": ["delete"],
                        "before": { "display_name_prefix": "Link Picker", "origin": "installed" },
                        "after": null
                    }
                }
            ]
        });
        let deletes = parse_plan_deletes(&json.to_string()).unwrap();
        assert_eq!(deletes.len(), 1, "{deletes:?}");
        assert_eq!(
            deletes[0].address,
            "module.base.windotfiles_msi_package.link_picker"
        );
        assert_eq!(deletes[0].resource_type, "windotfiles_msi_package");
        assert_eq!(deletes[0].name, "link_picker");
        assert_eq!(
            deletes[0].before["display_name_prefix"].as_str(),
            Some("Link Picker")
        );

        assert!(parse_plan_deletes("").is_err());
        assert!(parse_plan_deletes("not-json").is_err());
        assert!(parse_plan_deletes("{}").unwrap().is_empty());
    }

    #[test]
    fn link_picker_delete_and_prog_id_matching() {
        let mk = |addr: &str, name: &str, before: serde_json::Value| PlannedDelete {
            address: addr.to_string(),
            resource_type: "windotfiles_msi_package".to_string(),
            name: name.to_string(),
            before,
        };
        assert!(is_link_picker_delete(&mk(
            "module.base.windotfiles_msi_package.link_picker",
            "link_picker",
            serde_json::Value::Null
        )));
        assert!(is_link_picker_delete(&mk(
            "module.base.windotfiles_msi_package.custom",
            "custom",
            serde_json::json!({ "display_name_prefix": "Link Picker" })
        )));
        assert!(is_link_picker_delete(&mk(
            "module.base.windotfiles_release_binary.tool",
            "tool",
            serde_json::json!({ "name": "link-picker" })
        )));
        // content 属性に link-picker が書かれているだけのファイル削除では誤マッチしない
        assert!(!is_link_picker_delete(&PlannedDelete {
            address: "module.base.windotfiles_managed_file.cua_manifest".to_string(),
            resource_type: "windotfiles_managed_file".to_string(),
            name: "cua_manifest".to_string(),
            before: serde_json::json!({
                "path": "C:\\Users\\a\\.config\\cua-driver\\dotfiles-gui.yaml",
                "content": "executable: link-picker.exe\n"
            }),
        }));

        assert!(is_link_picker_prog_id("LinkPickerURL"));
        assert!(is_link_picker_prog_id("linkpickerurl"));
        assert!(!is_link_picker_prog_id("ChromeHTML"));
        assert!(!is_link_picker_prog_id("MSEdgeHTM"));
        assert!(!is_link_picker_prog_id(""));
    }

    fn setup_tofu_world(name: &str) -> (TempDir, Roots, crate::host::HostValues, PathBuf) {
        let t = TempDir::new(name);
        t.write("tofu/main.tf", "provider \"windotfiles\" {}\n");
        let roots = Roots::from_home(&t.path().join("home"));
        let prov_bin = provider_binary_path(&roots);
        std::fs::create_dir_all(prov_bin.parent().unwrap()).unwrap();
        std::fs::write(&prov_bin, b"fake").unwrap();
        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let tofu_dir = t.path().join("tofu");
        (t, roots, host, tofu_dir)
    }

    fn run_tofu_with_mock(
        t: &TempDir,
        roots: &Roots,
        host: &crate::host::HostValues,
        tofu_dir: &Path,
        sys: &FakeSys,
        mode: Mode,
    ) -> (Vec<Outcome>, String) {
        let mut out = Vec::new();
        let outcomes = {
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host: host.clone(),
                sys,
                out: &mut out,
            };
            Tofu {
                tofu_dir: Some(tofu_dir.to_path_buf()),
            }
            .run(&mut ctx, mode)
        };
        (outcomes, String::from_utf8(out).unwrap())
    }

    #[test]
    fn destroy_guard_passes_when_no_deletes_and_cleans_up_plan_file() {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-guard-no-delete");
        let show_json = serde_json::json!({
            "format_version": "1.2",
            "resource_changes": [{
                "address": "windotfiles_env_var.demo",
                "mode": "managed",
                "type": "windotfiles_env_var",
                "name": "demo",
                "change": { "actions": ["create"], "before": null, "after": { "name": "DEMO" } }
            }]
        })
        .to_string();

        for mode in [
            Mode::Check,
            Mode::DryRun { force: false },
            Mode::Apply { force: false },
        ] {
            let show_json_c = show_json.clone();
            let sys = FakeSys::new(move |c| {
                let prog = c.program.to_string_lossy();
                assert!(
                    prog.contains("tofu"),
                    "delete 対象が無いときは PowerShell を呼ばない: {prog}"
                );
                let args = c.args_lossy();
                if args.iter().any(|a| a == "init") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![],
                    }
                } else if args.iter().any(|a| a == "plan") {
                    if let Some(out_arg) = args.iter().find_map(|a| a.strip_prefix("-out=")) {
                        std::fs::write(out_arg, b"fake-plan").unwrap();
                    }
                    RunResult {
                        exit: Exit::Code(2),
                        output: vec![
                            "  # windotfiles_env_var.demo will be created".into(),
                            "Plan: 1 to add, 0 to change, 0 to destroy.".into(),
                        ],
                    }
                } else if args.iter().any(|a| a == "show") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![show_json_c.clone()],
                    }
                } else if args.iter().any(|a| a == "apply") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec!["Apply complete!".into()],
                    }
                } else {
                    panic!("unexpected command: {args:?}");
                }
            })
            .with_program("tofu", "C:/tofu/tofu.exe")
            .with_program("pwsh", "C:/pwsh/pwsh.exe");

            let (res, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys, mode);
            assert_eq!(res.len(), 1, "{mode:?}");
            match mode {
                Mode::Check | Mode::DryRun { .. } => {
                    assert_eq!(res[0].kind, Kind::Missing, "{mode:?}: {res:?}");
                    assert!(
                        !sys.calls()
                            .iter()
                            .any(|c| c.args_lossy().iter().any(|a| a == "apply")),
                        "{mode:?} で apply を呼んではいけない"
                    );
                }
                Mode::Apply { .. } => {
                    assert_eq!(res[0].kind, Kind::Ok, "{res:?}");
                    assert!(
                        sys.calls()
                            .iter()
                            .any(|c| c.args_lossy().iter().any(|a| a == "apply"))
                    );
                }
            }
            // plan.tfplan は全モードで終了後に掃除されていること
            assert!(!tofu_work_root(&roots).join("plan.tfplan").exists());
        }
    }

    #[test]
    fn destroy_guard_passes_link_picker_delete_when_default_browser_is_chrome() {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-guard-lp-chrome");
        let show_json = serde_json::json!({
            "format_version": "1.2",
            "resource_changes": [{
                "address": "module.base.windotfiles_msi_package.link_picker",
                "mode": "managed",
                "type": "windotfiles_msi_package",
                "name": "link_picker",
                "change": {
                    "actions": ["delete"],
                    "before": { "display_name_prefix": "Link Picker" },
                    "after": null
                }
            }]
        })
        .to_string();

        for mode in [
            Mode::Check,
            Mode::DryRun { force: false },
            Mode::Apply { force: false },
        ] {
            let show_json_c = show_json.clone();
            let sys = FakeSys::new(move |c| {
                let prog = c.program.to_string_lossy();
                let args = c.args_lossy();
                if prog.contains("pwsh") {
                    assert!(
                        args.iter().any(|a| a.contains("UrlAssociations")),
                        "既定ブラウザ検査のレジストリスクリプトを呼ぶはず: {args:?}"
                    );
                    return RunResult {
                        exit: Exit::Code(0),
                        output: vec!["http=ChromeHTML".into(), "https=ChromeHTML".into()],
                    };
                }
                if args.iter().any(|a| a == "init") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![],
                    }
                } else if args.iter().any(|a| a == "plan") {
                    RunResult {
                        exit: Exit::Code(2),
                        output: vec![
                            "  # module.base.windotfiles_msi_package.link_picker will be destroyed"
                                .into(),
                            "Plan: 0 to add, 0 to change, 1 to destroy.".into(),
                        ],
                    }
                } else if args.iter().any(|a| a == "show") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![show_json_c.clone()],
                    }
                } else if args.iter().any(|a| a == "apply") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec!["Apply complete!".into()],
                    }
                } else {
                    panic!("unexpected: {prog} {args:?}");
                }
            })
            .with_program("tofu", "C:/tofu/tofu.exe")
            .with_program("pwsh", "C:/pwsh/pwsh.exe");

            let (res, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys, mode);
            assert_eq!(res.len(), 1, "{mode:?}: {res:?}");
            match mode {
                Mode::Check | Mode::DryRun { .. } => assert_eq!(res[0].kind, Kind::Fix),
                Mode::Apply { .. } => {
                    assert_eq!(res[0].kind, Kind::Ok);
                    assert!(
                        sys.calls()
                            .iter()
                            .any(|c| c.args_lossy().iter().any(|a| a == "apply"))
                    );
                }
            }
            assert!(
                sys.calls()
                    .iter()
                    .any(|c| c.program.to_string_lossy().contains("pwsh")),
                "link-picker 削除時は既定ブラウザ検査が走るはず"
            );
        }
    }

    #[test]
    fn destroy_guard_blocks_link_picker_delete_when_default_browser_is_link_picker_even_with_force()
    {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-guard-lp-block");
        // display_name_prefix で検出されるケースも検証
        let show_json = serde_json::json!({
            "format_version": "1.2",
            "resource_changes": [{
                "address": "module.base.windotfiles_msi_package.browser_tool",
                "mode": "managed",
                "type": "windotfiles_msi_package",
                "name": "browser_tool",
                "change": {
                    "actions": ["delete"],
                    "before": { "display_name_prefix": "Link Picker" },
                    "after": null
                }
            }]
        })
        .to_string();

        for (mode, http_prog, https_prog) in [
            (Mode::Check, "LinkPickerURL", "LinkPickerURL"),
            (Mode::DryRun { force: false }, "LinkPickerURL", "ChromeHTML"),
            (Mode::Apply { force: false }, "ChromeHTML", "LinkPickerURL"),
            (
                Mode::Apply { force: true },
                "LinkPickerURL",
                "LinkPickerURL",
            ),
        ] {
            let show_json_c = show_json.clone();
            let http_s = format!("http={http_prog}");
            let https_s = format!("https={https_prog}");
            let sys = FakeSys::new(move |c| {
                let prog = c.program.to_string_lossy();
                let args = c.args_lossy();
                if prog.contains("pwsh") {
                    return RunResult {
                        exit: Exit::Code(0),
                        output: vec![http_s.clone(), https_s.clone()],
                    };
                }
                if args.iter().any(|a| a == "init") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![],
                    }
                } else if args.iter().any(|a| a == "plan") {
                    if let Some(out_arg) = args.iter().find_map(|a| a.strip_prefix("-out=")) {
                        std::fs::write(out_arg, b"fake-plan").unwrap();
                    }
                    RunResult {
                        exit: Exit::Code(2),
                        output: vec![
                            "  # module.base.windotfiles_msi_package.browser_tool will be destroyed"
                                .into(),
                            "Plan: 0 to add, 0 to change, 1 to destroy.".into(),
                        ],
                    }
                } else if args.iter().any(|a| a == "show") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![show_json_c.clone()],
                    }
                } else if args.iter().any(|a| a == "apply") {
                    panic!("撤去前提ガードがブロックすべき場面で tofu apply が呼ばれた: {mode:?}");
                } else {
                    panic!("unexpected: {prog} {args:?}");
                }
            })
            .with_program("tofu", "C:/tofu/tofu.exe")
            .with_program("pwsh", "C:/pwsh/pwsh.exe");

            let (res, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys, mode);
            assert_eq!(res.len(), 1, "{mode:?}: {res:?}");
            assert_eq!(res[0].kind, Kind::Manual, "{mode:?}: {res:?}");
            assert!(
                res[0].notes.iter().any(|n| n == LINK_PICKER_GUARD_NOTE),
                "{mode:?}: {:?}",
                res[0].notes
            );
            assert!(
                res[0]
                    .notes
                    .iter()
                    .any(|n| n.contains("dotfiles tofu state rm")),
                "{mode:?}: {:?}",
                res[0].notes
            );
            if mode.force() {
                assert!(
                    res[0].notes.iter().any(|n| n.contains("--force")),
                    "{:?}",
                    res[0].notes
                );
            }
            // 締めの表で [段 2: 画面] が付くことを検証
            let table = crate::report::format_table(&[crate::report::Row::new(
                Some(89),
                "tofu",
                res[0].kind,
                res[0].text.clone(),
            )
            .with_notes(res[0].notes.clone())]);
            assert!(
                table[0].ends_with("[段 2: 画面]"),
                "締めの表の行末に [段 2: 画面] が付くはず: {:?}",
                table[0]
            );
            assert!(!tofu_work_root(&roots).join("plan.tfplan").exists());
        }
    }

    #[test]
    fn destroy_guard_does_not_trigger_on_replace_actions() {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-guard-replace");
        // replace (["delete", "create"] / ["create", "delete"]) は再導入・更新なので撤去ガードを発火させない
        for actions in [vec!["delete", "create"], vec!["create", "delete"]] {
            let show_json = serde_json::json!({
                "format_version": "1.2",
                "resource_changes": [{
                    "address": "module.base.windotfiles_msi_package.link_picker",
                    "mode": "managed",
                    "type": "windotfiles_msi_package",
                    "name": "link_picker",
                    "change": {
                        "actions": actions,
                        "before": { "display_name_prefix": "Link Picker" },
                        "after": { "display_name_prefix": "Link Picker" }
                    }
                }]
            })
            .to_string();

            let sys = FakeSys::new(move |c| {
                let prog = c.program.to_string_lossy();
                assert!(
                    !prog.contains("pwsh"),
                    "replace 時は撤去前提ガードの既定ブラウザ検査を誤発火させない: {prog}"
                );
                let args = c.args_lossy();
                if args.iter().any(|a| a == "init") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![],
                    }
                } else if args.iter().any(|a| a == "plan") {
                    RunResult {
                        exit: Exit::Code(2),
                        output: vec![
                            "  # module.base.windotfiles_msi_package.link_picker must be replaced"
                                .into(),
                            "Plan: 1 to add, 0 to change, 1 to destroy.".into(),
                        ],
                    }
                } else if args.iter().any(|a| a == "show") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![show_json.clone()],
                    }
                } else if args.iter().any(|a| a == "apply") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec!["Apply complete!".into()],
                    }
                } else {
                    panic!("unexpected: {args:?}");
                }
            })
            .with_program("tofu", "C:/tofu/tofu.exe")
            .with_program("pwsh", "C:/pwsh/pwsh.exe");

            let (res, _) = run_tofu_with_mock(
                &t,
                &roots,
                &host,
                &tofu_dir,
                &sys,
                Mode::Apply { force: false },
            );
            assert_eq!(res.len(), 1);
            assert_eq!(res[0].kind, Kind::Ok, "{res:?}");
            assert!(
                sys.calls()
                    .iter()
                    .any(|c| c.args_lossy().iter().any(|a| a == "apply"))
            );
        }
    }

    #[test]
    fn destroy_guard_fails_closed_when_show_or_registry_check_errors() {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-guard-fail-closed");

        // 1. tofu show -json 失敗時は安全停止し apply を呼ばない
        let sys_show_err = FakeSys::new(|c| {
            let args = c.args_lossy();
            if args.iter().any(|a| a == "init") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![],
                }
            } else if args.iter().any(|a| a == "plan") {
                RunResult {
                    exit: Exit::Code(2),
                    output: vec!["Plan: 0 to add, 0 to change, 1 to destroy.".into()],
                }
            } else if args.iter().any(|a| a == "show") {
                RunResult {
                    exit: Exit::Code(1),
                    output: vec!["Error: failed to read plan".into()],
                }
            } else {
                panic!("show 失敗時に apply へ進んではいけない: {args:?}");
            }
        })
        .with_program("tofu", "C:/tofu/tofu.exe");

        let (res, _) = run_tofu_with_mock(
            &t,
            &roots,
            &host,
            &tofu_dir,
            &sys_show_err,
            Mode::Apply { force: false },
        );
        assert_eq!(res[0].kind, Kind::Failed, "{res:?}");

        // 2. 既定ブラウザ検査の PowerShell が失敗したときも安全停止し apply を呼ばない
        let lp_delete_json = serde_json::json!({
            "resource_changes": [{
                "address": "windotfiles_msi_package.link_picker",
                "mode": "managed",
                "type": "windotfiles_msi_package",
                "name": "link_picker",
                "change": { "actions": ["delete"], "before": {}, "after": null }
            }]
        })
        .to_string();
        let sys_reg_err = FakeSys::new(move |c| {
            let prog = c.program.to_string_lossy();
            let args = c.args_lossy();
            if prog.contains("pwsh") {
                return RunResult {
                    exit: Exit::Code(1),
                    output: vec!["error: access denied".into()],
                };
            }
            if args.iter().any(|a| a == "init") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![],
                }
            } else if args.iter().any(|a| a == "plan") {
                RunResult {
                    exit: Exit::Code(2),
                    output: vec!["Plan: 0 to add, 0 to change, 1 to destroy.".into()],
                }
            } else if args.iter().any(|a| a == "show") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![lp_delete_json.clone()],
                }
            } else {
                panic!("レジストリ検査失敗時に apply へ進んではいけない: {args:?}");
            }
        })
        .with_program("tofu", "C:/tofu/tofu.exe")
        .with_program("pwsh", "C:/pwsh/pwsh.exe");

        let (res, _) = run_tofu_with_mock(
            &t,
            &roots,
            &host,
            &tofu_dir,
            &sys_reg_err,
            Mode::Apply { force: false },
        );
        assert_eq!(res[0].kind, Kind::Failed, "{res:?}");
        assert!(res[0].text.contains("access denied"), "{res:?}");
    }

    #[test]
    fn state_list_parses_origins_handles_missing_and_formats_table() {
        let t = TempDir::new("tofu-state-list");
        let roots = Roots::from_home(&t.path().join("home"));
        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let sys = FakeSys::new(|_| unreachable!());

        // 1. state 未作成時は丁寧な案内 (Kind::Info)
        let mut out = Vec::new();
        let missing = {
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host: host.clone(),
                sys: &sys,
                out: &mut out,
            };
            state_list(&mut ctx, None)
        };
        assert_eq!(missing.kind, Kind::Info, "{missing:?}");
        assert!(missing.text.contains("未作成"), "{missing:?}");
        assert!(
            missing
                .notes
                .iter()
                .any(|n| n.contains("dotfiles tofu init") && n.contains("dotfiles apply")),
            "{missing:?}"
        );

        // 2. installed / adopted / for_each / count / data ソース除外を含む state
        let state_p = state_file_path(&roots);
        std::fs::create_dir_all(state_p.parent().unwrap()).unwrap();
        let state_json = serde_json::json!({
            "version": 4,
            "resources": [
                {
                    "mode": "data",
                    "type": "windotfiles_info",
                    "name": "ignored",
                    "instances": [{ "attributes": { "origin": "installed" } }]
                },
                {
                    "module": "module.base",
                    "mode": "managed",
                    "type": "windotfiles_winget_package",
                    "name": "pkg",
                    "instances": [
                        { "index_key": "ntn", "attributes": { "origin": "installed" } },
                        { "index_key": "ghq", "attributes": { "origin": "adopted" } }
                    ]
                },
                {
                    "module": "module.base",
                    "mode": "managed",
                    "type": "windotfiles_env_var",
                    "name": "orca_telemetry",
                    "instances": [
                        { "index_key": 0, "attributes": { "origin": "installed" } }
                    ]
                },
                {
                    "mode": "managed",
                    "type": "windotfiles_managed_file",
                    "name": "demo",
                    "instances": [
                        { "attributes": { "origin": "adopted", "path": "C:\\a.txt", "source": "C:\\src.txt" } }
                    ]
                }
            ]
        });
        std::fs::write(&state_p, serde_json::to_string_pretty(&state_json).unwrap()).unwrap();

        let mut out = Vec::new();
        let ok = {
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host: host.clone(),
                sys: &sys,
                out: &mut out,
            };
            state_list(&mut ctx, None)
        };
        let rendered = String::from_utf8(out).unwrap();
        assert_eq!(ok.kind, Kind::Ok, "{ok:?}");
        assert!(ok.text.contains("4 件 (installed 2, adopted 2)"), "{ok:?}");
        assert!(
            rendered.contains("module.base.windotfiles_winget_package.pkg[\"ntn\"]"),
            "{rendered}"
        );
        assert!(
            rendered.contains("module.base.windotfiles_winget_package.pkg[\"ghq\"]"),
            "{rendered}"
        );
        assert!(
            rendered.contains("module.base.windotfiles_env_var.orca_telemetry[0]"),
            "{rendered}"
        );
        assert!(
            rendered.contains("windotfiles_managed_file.demo"),
            "{rendered}"
        );
        assert!(!rendered.contains("windotfiles_info.ignored"), "{rendered}");
        assert!(rendered.contains("削除時自動撤去"), "{rendered}");
        assert!(rendered.contains("削除時実物保護"), "{rendered}");
    }

    #[test]
    fn state_rm_wires_local_config_data_dir_and_state_path() {
        let t = TempDir::new("tofu-state-rm");
        t.write("tofu/main.tf", "provider \"windotfiles\" {}\n");
        let roots = Roots::from_home(&t.path().join("home"));
        let state_p = state_file_path(&roots);
        std::fs::create_dir_all(state_p.parent().unwrap()).unwrap();
        std::fs::write(&state_p, "{\"version\":4,\"resources\":[]}").unwrap();

        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::Code(0),
            output: vec!["Removed module.base.windotfiles_winget_package.pkg[\"ntn\"]".into()],
        })
        .with_program("tofu", "C:/tofu/tofu.exe");

        let mut out = Vec::new();
        let res = {
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host,
                sys: &sys,
                out: &mut out,
            };
            state_rm(
                &mut ctx,
                Some(&t.path().join("tofu")),
                &["module.base.windotfiles_winget_package.pkg[\"ntn\"]".to_string()],
            )
        };
        assert_eq!(res.kind, Kind::Ok, "{res:?}");
        let calls = sys.calls();
        assert_eq!(calls.len(), 1);
        let c = &calls[0];
        let args = c.args_lossy();
        assert_eq!(
            args[0],
            format!("-chdir={}", t.path().join("tofu").display())
        );
        assert_eq!(args[1], "state");
        assert_eq!(args[2], "rm");
        assert_eq!(args[3], "-no-color");
        assert_eq!(args[4], format!("-state={}", state_p.display()));
        assert_eq!(
            args[5],
            "module.base.windotfiles_winget_package.pkg[\"ntn\"]"
        );
        assert_eq!(
            c.env_value("TF_CLI_CONFIG_FILE"),
            Some(tofurc_path(&roots).to_string_lossy().into_owned())
        );
        assert_eq!(
            c.env_value("TF_DATA_DIR"),
            Some(tf_data_dir(&roots).to_string_lossy().into_owned())
        );
        assert_eq!(c.env_value("TF_IN_AUTOMATION"), Some("1".to_string()));
        assert!(tofurc_path(&roots).is_file());
    }

    #[test]
    fn import_resource_lists_candidates_when_omitted_or_not_found_and_supports_for_each() {
        let t = TempDir::new("tofu-import-candidates");
        let roots = Roots::from_home(&t.path().join("home"));
        let live = t.path().join("live-settings.json");
        let src = t
            .path()
            .join("repo")
            .join("win")
            .join("claude-code")
            .join("t3")
            .join("settings.json");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&live, "{\"edited\":true}\n").unwrap();
        std::fs::write(&src, "{\"edited\":false}\n").unwrap();

        let state_p = state_file_path(&roots);
        std::fs::create_dir_all(state_p.parent().unwrap()).unwrap();
        let state_json = serde_json::json!({
            "version": 4,
            "resources": [
                {
                    "module": "module.base",
                    "mode": "managed",
                    "type": "windotfiles_managed_file",
                    "name": "claude_t3",
                    "instances": [
                        {
                            "index_key": "settings.json",
                            "attributes": {
                                "path": live.to_string_lossy(),
                                "source": src.to_string_lossy(),
                                "origin": "installed"
                            }
                        },
                        {
                            "index_key": "CLAUDE.t3.md",
                            "attributes": {
                                "path": "C:\\Users\\a\\.claude\\t3\\CLAUDE.t3.md",
                                "origin": "installed"
                            }
                        }
                    ]
                },
                {
                    "module": "module.base",
                    "mode": "managed",
                    "type": "windotfiles_env_var",
                    "name": "orca_telemetry",
                    "instances": [{ "attributes": { "origin": "installed" } }]
                }
            ]
        });
        std::fs::write(&state_p, serde_json::to_string_pretty(&state_json).unwrap()).unwrap();

        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let sys = FakeSys::new(|_| unreachable!());

        // 1. アドレス省略時は取り込み可能な windotfiles_managed_file 候補を一覧案内する (Kind::Manual)
        let mut out = Vec::new();
        let omitted = {
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host: host.clone(),
                sys: &sys,
                out: &mut out,
            };
            import_resource(&mut ctx, &[], None)
        };
        let out_str = String::from_utf8(out).unwrap();
        assert_eq!(omitted.kind, Kind::Manual, "{omitted:?}");
        assert!(omitted.text.contains("候補 2 件"), "{omitted:?}");
        assert!(
            out_str.contains("module.base.windotfiles_managed_file.claude_t3[\"settings.json\"]"),
            "{out_str}"
        );
        assert!(
            out_str.contains("module.base.windotfiles_managed_file.claude_t3[\"CLAUDE.t3.md\"]"),
            "{out_str}"
        );

        // 2. 存在しないアドレス指定時は候補一覧付きで Kind::Failed
        let mut out = Vec::new();
        let missing = {
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host: host.clone(),
                sys: &sys,
                out: &mut out,
            };
            import_resource(
                &mut ctx,
                &["windotfiles_managed_file.nope".to_string()],
                None,
            )
        };
        assert_eq!(missing.kind, Kind::Failed, "{missing:?}");
        assert!(
            missing
                .notes
                .iter()
                .any(|n| n.contains("claude_t3[\"settings.json\"]")),
            "{missing:?}"
        );

        // 3. for_each インスタンスの逆取り込みが成功すること
        let mut out = Vec::new();
        let ok = {
            let mut ctx = Ctx {
                repo: t.path().join("repo"),
                roots: roots.clone(),
                state_dir: t.path().join("state"),
                host,
                sys: &sys,
                out: &mut out,
            };
            import_resource(
                &mut ctx,
                &["module.base.windotfiles_managed_file.claude_t3[\"settings.json\"]".to_string()],
                None,
            )
        };
        assert_eq!(ok.kind, Kind::Ok, "{ok:?}");
        assert_eq!(
            std::fs::read_to_string(&src).unwrap(),
            "{\"edited\":true}\n"
        );
    }

    #[test]
    fn compute_module_source_handles_windows_relative_cross_drive_and_posix() {
        // Windows 同一ドライブ: C:\Users\alice\.config\dotfiles\tofu -> C:\Users\alice\ghq\...\base
        assert_eq!(
            compute_module_source(
                Path::new(r"C:\Users\alice\.config\dotfiles\tofu"),
                Path::new(r"C:\Users\alice\ghq\github.com\pollenjp\dotfiles\win\tofu\modules\base"),
            ),
            "../../../ghq/github.com/pollenjp/dotfiles/win/tofu/modules/base"
        );
        // 大文字小文字違いの同一ドライブ
        assert_eq!(
            compute_module_source(
                Path::new(r"c:\Users\Alice\.config\dotfiles\tofu"),
                Path::new(r"C:\users\alice\dotfiles\win\tofu\modules\base"),
            ),
            "../../../dotfiles/win/tofu/modules/base"
        );
        // 同一ドライブの子ディレクトリは ./ を必ず前置 (OpenTofu がローカルパスと認識する条件)
        assert_eq!(
            compute_module_source(
                Path::new(r"C:\repos\dotfiles"),
                Path::new(r"C:\repos\dotfiles\win\tofu\modules\base"),
            ),
            "./win/tofu/modules/base"
        );
        // 別ドライブは file:/// URL へフォールバック (C:/... にならないこと)
        assert_eq!(
            compute_module_source(
                Path::new(r"C:\Users\alice\.config\dotfiles\tofu"),
                Path::new(r"D:\repos\dotfiles\win\tofu\modules\base"),
            ),
            "file:///D:/repos/dotfiles/win/tofu/modules/base"
        );
        // 空白を含む別ドライブパスはパーセントエンコードされる
        assert_eq!(
            compute_module_source(
                Path::new(r"C:\Users\alice\.config\dotfiles\tofu"),
                Path::new(r"D:\my repos\dotfiles\win\tofu\modules\base"),
            ),
            "file:///D:/my%20repos/dotfiles/win/tofu/modules/base"
        );
        // POSIX 同一ルート
        assert_eq!(
            compute_module_source(
                Path::new("/home/alice/.config/dotfiles/tofu"),
                Path::new("/home/alice/dotfiles/win/tofu/modules/base"),
            ),
            "../../../dotfiles/win/tofu/modules/base"
        );
    }

    #[test]
    fn init_minimum_template_writes_relative_module_source_using_real_template() {
        let t = TempDir::new("tofu-init-relative-source");
        let real_repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let real_tmpl = std::fs::read_to_string(real_repo.join(MINIMUM_TEMPLATE_REL)).unwrap();
        t.write(&format!("repo/{MINIMUM_TEMPLATE_REL}"), &real_tmpl);

        let roots = Roots::from_home(&t.path().join("home"));
        let sys = FakeSys::new(|_| unreachable!());
        let host = parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            roots: roots.clone(),
            state_dir: t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };

        let res = init_minimum_template(&mut ctx, None, false);
        assert_eq!(res.kind, Kind::Ok, "{res:?}");
        let main_tf =
            std::fs::read_to_string(local_tofu_dir(&roots.user_profile).join("main.tf")).unwrap();
        assert!(
            !main_tf.contains("__DOTFILES_BASE_MODULE_SOURCE__")
                && !main_tf.contains("__DOTFILES_REPO_ROOT__"),
            "プレースホルダーが残っている: {main_tf}"
        );
        assert!(
            main_tf.contains("source         = \"../../../../repo/win/tofu/modules/base\""),
            "module.base.source が相対パスになっていない: {main_tf}"
        );
    }

    #[test]
    fn strip_provider_from_lockfile_removes_only_windotfiles_block() {
        let lock_single = r#"# This file is maintained automatically by "tofu init".
# Manual edits may be lost in future updates.

provider "registry.opentofu.org/pollenjp/windotfiles" {
  version     = "0.1.0"
  constraints = "0.1.0"
  hashes = [
    "h1:OLD_HASH=",
  ]
}
"#;
        let (stripped_single, removed_single) =
            strip_provider_from_lockfile(lock_single, PROVIDER_ADDRESS);
        assert!(removed_single);
        assert!(!stripped_single.contains("windotfiles"));
        assert!(!lockfile_has_any_provider_block(&stripped_single));

        let lock_multi = r#"# header
provider "registry.opentofu.org/hashicorp/local" {
  version = "2.5.1"
  hashes = [
    "h1:KEEP_ME=",
  ]
}

provider "registry.opentofu.org/pollenjp/windotfiles" {
  version     = "0.1.0"
  constraints = "0.1.0"
  hashes = [
    "h1:OLD_HASH=",
  ]
}
"#;
        let (stripped_multi, removed_multi) =
            strip_provider_from_lockfile(lock_multi, PROVIDER_ADDRESS);
        assert!(removed_multi);
        assert!(!stripped_multi.contains("windotfiles"));
        assert!(stripped_multi.contains("registry.opentofu.org/hashicorp/local"));
        assert!(stripped_multi.contains("h1:KEEP_ME="));
        assert!(lockfile_has_any_provider_block(&stripped_multi));

        // 存在しないプロバイダーを指定しても元の内容を壊さない
        let (unchanged, removed_none) =
            strip_provider_from_lockfile(lock_multi, "registry.opentofu.org/other/none");
        assert!(!removed_none);
        assert_eq!(unchanged, lock_multi);
    }

    #[test]
    fn tofu_run_resets_lock_and_cache_when_provider_binary_changes() {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-lock-sync");
        let lock_path = tofu_dir.join(".terraform.lock.hcl");
        let cached_dir = join_segments(
            &tf_data_dir(&roots),
            "providers/registry.opentofu.org/pollenjp/windotfiles/0.1.0/linux_amd64",
        );

        let multi_lock = r#"# header
provider "registry.opentofu.org/hashicorp/local" {
  version = "2.5.1"
  hashes  = ["h1:KEEP="]
}

provider "registry.opentofu.org/pollenjp/windotfiles" {
  version = "0.1.0"
  hashes  = ["h1:STALE="]
}
"#;

        // 1 回目の実行: 成功時に lock-sync.json が保存される
        let lock_p1 = lock_path.clone();
        let sys1 = FakeSys::new(move |c| {
            let args = c.args_lossy();
            if args.iter().any(|a| a == "init") {
                std::fs::write(&lock_p1, multi_lock).unwrap();
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![],
                }
            } else {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["No changes.".into()],
                }
            }
        })
        .with_program("tofu", "C:/tofu/tofu.exe");

        let (res1, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys1, Mode::Check);
        assert_eq!(res1[0].kind, Kind::Ok, "{res1:?}");
        let sha1 = current_provider_sha256(&roots).unwrap();
        assert_eq!(
            load_lock_sync_map(&provider_lock_sync_path(&roots))
                .get(&lock_sync_dir_key(&tofu_dir))
                .map(String::as_str),
            Some(sha1.as_str())
        );

        // キャッシュを模擬配置し、mirror のバイナリを更新する
        std::fs::create_dir_all(&cached_dir).unwrap();
        std::fs::write(cached_dir.join("old-bin"), b"stale-cache").unwrap();
        std::fs::write(provider_binary_path(&roots), b"fake-updated-v2").unwrap();
        let sha2 = current_provider_sha256(&roots).unwrap();
        assert_ne!(sha1, sha2);

        // 2 回目の実行: tofu init が呼ばれる時点でキャッシュ削除 & windotfiles ブロックのみ除去済みであること
        let lock_p2 = lock_path.clone();
        let cached_root = join_segments(
            &tf_data_dir(&roots),
            "providers/registry.opentofu.org/pollenjp/windotfiles",
        );
        let sys2 = FakeSys::new(move |c| {
            let args = c.args_lossy();
            if args.iter().any(|a| a == "init") {
                assert!(
                    !cached_root.exists(),
                    "バイナリ更新検知時に TF_DATA_DIR 内の windotfiles キャッシュが消されているはず"
                );
                let cur_lock = std::fs::read_to_string(&lock_p2).unwrap();
                assert!(
                    !cur_lock.contains("windotfiles"),
                    "windotfiles ブロックが除去されているはず: {cur_lock}"
                );
                assert!(
                    cur_lock.contains("registry.opentofu.org/hashicorp/local"),
                    "他プロバイダーのロックは保持されているはず: {cur_lock}"
                );
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![],
                }
            } else {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["No changes.".into()],
                }
            }
        })
        .with_program("tofu", "C:/tofu/tofu.exe");

        let (res2, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys2, Mode::Check);
        assert_eq!(res2[0].kind, Kind::Ok, "{res2:?}");
        assert_eq!(
            load_lock_sync_map(&provider_lock_sync_path(&roots))
                .get(&lock_sync_dir_key(&tofu_dir))
                .map(String::as_str),
            Some(sha2.as_str())
        );
    }

    #[test]
    fn tofu_run_retries_init_on_lockfile_checksum_mismatch_without_prior_sync() {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-lock-retry");
        let lock_path = tofu_dir.join(".terraform.lock.hcl");
        std::fs::write(
            &lock_path,
            r#"provider "registry.opentofu.org/pollenjp/windotfiles" {
  version = "0.1.0"
  hashes  = ["h1:STALE="]
}
"#,
        )
        .unwrap();

        let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let attempts_c = attempts.clone();
        let lock_p = lock_path.clone();
        let sys = FakeSys::new(move |c| {
            let args = c.args_lossy();
            if args.iter().any(|a| a == "init") {
                let n = attempts_c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if n == 0 {
                    RunResult {
                        exit: Exit::Code(1),
                        output: vec![
                            "Error: Failed to install provider".into(),
                            "Error while installing pollenjp/windotfiles v0.1.0: the local package for registry.opentofu.org/pollenjp/windotfiles 0.1.0 doesn't match any of the checksums previously recorded in the dependency lock file".into(),
                        ],
                    }
                } else {
                    assert!(
                        !lock_p.exists(),
                        "windotfiles 単体ロックファイルはリトライ前に削除されているはず"
                    );
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec!["OpenTofu has been successfully initialized!".into()],
                    }
                }
            } else {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["No changes.".into()],
                }
            }
        })
        .with_program("tofu", "C:/tofu/tofu.exe");

        let (res, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys, Mode::Check);
        assert_eq!(res[0].kind, Kind::Ok, "{res:?}");
        assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[test]
    fn link_picker_guard_matches_base_module_link_picker_indexed_address() {
        let json = serde_json::json!({
            "format_version": "1.2",
            "resource_changes": [{
                "address": "module.base.windotfiles_msi_package.link_picker[0]",
                "mode": "managed",
                "type": "windotfiles_msi_package",
                "name": "link_picker",
                "change": {
                    "actions": ["delete"],
                    "before": {
                        "name": "link-picker",
                        "display_name_prefix": "Link Picker",
                        "origin": "installed"
                    },
                    "after": null
                }
            }]
        });
        let deletes = parse_plan_deletes(&json.to_string()).unwrap();
        assert_eq!(deletes.len(), 1);
        let guard = LinkPickerDefaultBrowserGuard;
        assert_eq!(
            guard.match_deletes(&deletes),
            vec!["module.base.windotfiles_msi_package.link_picker[0]"]
        );
    }

    #[test]
    fn tofu_init_plan_show_apply_timeout_diagnostics_include_reason_and_seconds() {
        // 1. tofu init timeout
        {
            let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-init-timeout");
            let sys = FakeSys::new(|c| {
                assert!(c.args_lossy().iter().any(|a| a == "init"));
                RunResult {
                    exit: Exit::TimedOut,
                    output: vec!["initializing...".into()],
                }
            })
            .with_program("tofu", "C:/tofu/tofu.exe");
            let (res, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys, Mode::Check);
            assert_eq!(res[0].kind, Kind::Failed);
            assert!(
                res[0].text.contains("tofu init")
                    && res[0].text.contains("タイムアウト")
                    && res[0].text.contains(&format!("{INIT_SECS} 秒")),
                "unexpected init timeout text: {}",
                res[0].text
            );
        }

        // 2. tofu plan timeout
        {
            let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-plan-timeout");
            let sys = FakeSys::new(|c| {
                let args = c.args_lossy();
                if args.iter().any(|a| a == "init") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![],
                    }
                } else {
                    RunResult {
                        exit: Exit::TimedOut,
                        output: vec!["refreshing...".into()],
                    }
                }
            })
            .with_program("tofu", "C:/tofu/tofu.exe");
            let (res, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys, Mode::Check);
            assert_eq!(res[0].kind, Kind::Failed);
            assert!(
                res[0].text.contains("tofu plan")
                    && res[0].text.contains("タイムアウト")
                    && res[0].text.contains(&format!("{PLAN_SECS} 秒")),
                "unexpected plan timeout text: {}",
                res[0].text
            );
        }

        // 3. tofu show -json timeout
        {
            let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-show-timeout");
            let sys = FakeSys::new(|c| {
                let args = c.args_lossy();
                if args.iter().any(|a| a == "init") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![],
                    }
                } else if args.iter().any(|a| a == "plan") {
                    RunResult {
                        exit: Exit::Code(2),
                        output: vec!["Plan: 1 to add, 0 to change, 0 to destroy.".into()],
                    }
                } else {
                    RunResult {
                        exit: Exit::TimedOut,
                        output: vec![],
                    }
                }
            })
            .with_program("tofu", "C:/tofu/tofu.exe");
            let (res, _) = run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys, Mode::Check);
            assert_eq!(res[0].kind, Kind::Failed);
            assert!(
                res[0].text.contains("tofu show -json")
                    && res[0].text.contains("タイムアウト")
                    && res[0].text.contains(&format!("{SHOW_SECS} 秒")),
                "unexpected show timeout text: {}",
                res[0].text
            );
        }

        // 4. tofu apply timeout
        {
            let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-apply-timeout");
            let sys = FakeSys::new(|c| {
                let args = c.args_lossy();
                if args.iter().any(|a| a == "init") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![],
                    }
                } else if args.iter().any(|a| a == "plan") {
                    RunResult {
                        exit: Exit::Code(2),
                        output: vec!["Plan: 1 to add, 0 to change, 0 to destroy.".into()],
                    }
                } else if args.iter().any(|a| a == "show") {
                    RunResult {
                        exit: Exit::Code(0),
                        output: vec![r#"{"resource_changes":[]}"#.into()],
                    }
                } else {
                    RunResult {
                        exit: Exit::TimedOut,
                        output: vec!["applying...".into()],
                    }
                }
            })
            .with_program("tofu", "C:/tofu/tofu.exe");
            let (res, _) = run_tofu_with_mock(
                &t,
                &roots,
                &host,
                &tofu_dir,
                &sys,
                Mode::Apply { force: false },
            );
            assert_eq!(res[0].kind, Kind::Failed);
            assert!(
                res[0].text.contains("tofu apply")
                    && res[0].text.contains("タイムアウト")
                    && res[0].text.contains(&format!("{APPLY_SECS} 秒")),
                "unexpected apply timeout text: {}",
                res[0].text
            );
        }
    }

    #[test]
    fn tofu_passes_winget_cache_in_check_and_removes_it_in_apply() {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-winget-cache-env");
        let sys = FakeSys::new(|c| {
            let prog = c.program.to_string_lossy().to_ascii_lowercase();
            if prog.contains("winget") {
                return RunResult {
                    exit: Exit::Code(0),
                    output: vec![
                        "Name Id Version".into(),
                        "-------------------------".into(),
                        "ghq  x-motemen.ghq 1.12.0".into(),
                    ],
                };
            }
            let args = c.args_lossy();
            if args.iter().any(|a| a == "init") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![],
                }
            } else {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec!["No changes.".into()],
                }
            }
        })
        .with_program("winget", "C:/winget/winget.exe")
        .with_program("tofu", "C:/tofu/tofu.exe");

        // Check mode with RunCache -> DOTFILES_WINGET_CACHE_FILE is passed to tofu
        let needs = crate::steps::WingetNeeds {
            list_winget: true,
            ..Default::default()
        };
        let cache = crate::cache::RunCache::new(needs, 1);
        let cached_sys = crate::cache::CachedSys::new(&sys, &cache);
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("repo"),
            roots: roots.clone(),
            state_dir: t.path().join("state"),
            host: host.clone(),
            sys: &cached_sys,
            out: &mut out,
        };
        let res = Tofu {
            tofu_dir: Some(tofu_dir.clone()),
        }
        .run(&mut ctx, Mode::Check);
        assert_eq!(res[0].kind, Kind::Ok, "{res:?}");
        let check_calls = sys.calls();
        let plan_call = check_calls
            .iter()
            .find(|c| c.args_lossy().iter().any(|a| a == "plan"))
            .expect("tofu plan call");
        assert!(
            plan_call
                .env_value(crate::cache::WINGET_CACHE_ENV)
                .is_some(),
            "Mode::Check + RunCache では DOTFILES_WINGET_CACHE_FILE が渡されるはず"
        );

        // Apply mode -> DOTFILES_WINGET_CACHE_FILE is explicitly removed
        let (apply_res, _) = run_tofu_with_mock(
            &t,
            &roots,
            &host,
            &tofu_dir,
            &sys,
            Mode::Apply { force: false },
        );
        assert_eq!(apply_res[0].kind, Kind::Ok, "{apply_res:?}");
        let all_calls = sys.calls();
        let apply_plan_call = all_calls
            .iter()
            .rev()
            .find(|c| c.args_lossy().iter().any(|a| a == "plan"))
            .expect("apply tofu plan call");
        assert!(
            apply_plan_call.removes_env(crate::cache::WINGET_CACHE_ENV),
            "Mode::Apply では DOTFILES_WINGET_CACHE_FILE が明示除去されるはず"
        );
    }

    #[test]
    fn extracts_tofu_warnings_in_unboxed_and_boxed_formats() {
        // Windows パイプ時 (-no-color / TF_IN_AUTOMATION=1) の枠線なし形式
        let unboxed: Vec<String> = vec![
            "Plan: 0 to add, 1 to change, 0 to destroy.",
            "",
            "Warning: 宣言外の VS Code 拡張を 2 件アンインストール予定です",
            "",
            "  with module.vscode.windotfiles_vscode_extensions.managed[0],",
            "  on ..\\modules\\vscode\\main.tf line 93, in resource \"windotfiles_vscode_extensions\" \"managed\":",
            "  93: resource \"windotfiles_vscode_extensions\" \"managed\" {",
            "",
            "apply 時に削除される宣言外の拡張機能:",
            "  - example.unwanted-a@1.0.0",
            "  - example.unwanted-b@2.0.0",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(
            extract_tofu_warnings(&unboxed),
            vec![
                "警告: 宣言外の VS Code 拡張を 2 件アンインストール予定です",
                "  apply 時に削除される宣言外の拡張機能:",
                "    - example.unwanted-a@1.0.0",
                "    - example.unwanted-b@2.0.0",
            ]
        );

        // Linux / TTY の枠線付き形式 + Apply complete! の境界
        let boxed: Vec<String> = vec![
            "╷",
            "│ Warning: 宣言外の VS Code 拡張を 1 件アンインストールしました",
            "│",
            "│   with module.vscode.windotfiles_vscode_extensions.managed[0],",
            "│   on main.tf line 10, in resource \"windotfiles_vscode_extensions\" \"managed\":",
            "│   10: resource \"windotfiles_vscode_extensions\" \"managed\" {",
            "│",
            "│ 削除した拡張機能:",
            "│   - example.rogue@9.9.9",
            "╵",
            "Apply complete! Resources: 0 added, 1 changed, 0 destroyed.",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(
            extract_tofu_warnings(&boxed),
            vec![
                "警告: 宣言外の VS Code 拡張を 1 件アンインストールしました",
                "  削除した拡張機能:",
                "    - example.rogue@9.9.9",
            ]
        );

        // 警告なしなら空
        let clean: Vec<String> = vec![
            "No changes. Your infrastructure matches the configuration.".into(),
            "Apply complete! Resources: 1 added, 0 changed, 0 destroyed.".into(),
        ];
        assert!(extract_tofu_warnings(&clean).is_empty());
    }

    #[test]
    fn tofu_check_and_apply_surface_provider_warnings_in_outcome_notes() {
        let (t, roots, host, tofu_dir) = setup_tofu_world("tofu-provider-warnings");
        let sys = FakeSys::new(|c| {
            let args = c.args_lossy();
            if args.iter().any(|a| a == "init") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![],
                }
            } else if args.iter().any(|a| a == "plan") {
                RunResult {
                    exit: Exit::Code(2),
                    output: vec![
                        "  # module.vscode.windotfiles_vscode_extensions.managed[0] will be updated in-place".into(),
                        "Plan: 0 to add, 1 to change, 0 to destroy.".into(),
                        "".into(),
                        "Warning: 宣言外の VS Code 拡張を 1 件アンインストール予定です".into(),
                        "".into(),
                        "  with module.vscode.windotfiles_vscode_extensions.managed[0],".into(),
                        "  on main.tf line 93, in resource \"windotfiles_vscode_extensions\" \"managed\":".into(),
                        "  93: resource \"windotfiles_vscode_extensions\" \"managed\" {".into(),
                        "".into(),
                        "apply 時に削除される宣言外の拡張機能:".into(),
                        "  - example.rogue@9.9.9".into(),
                    ],
                }
            } else if args.iter().any(|a| a == "show") {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![r#"{"resource_changes":[]}"#.into()],
                }
            } else {
                RunResult {
                    exit: Exit::Code(0),
                    output: vec![
                        "Warning: 宣言外の VS Code 拡張を 1 件アンインストールしました".into(),
                        "".into(),
                        "削除した拡張機能:".into(),
                        "  - example.rogue@9.9.9".into(),
                        "Apply complete! Resources: 0 added, 1 changed, 0 destroyed.".into(),
                    ],
                }
            }
        })
        .with_program("tofu", "C:/tofu/tofu.exe");

        let (check_res, check_out) =
            run_tofu_with_mock(&t, &roots, &host, &tofu_dir, &sys, Mode::Check);
        assert_eq!(check_res[0].kind, Kind::Fix);
        assert!(check_out.contains("example.rogue@9.9.9"));
        assert!(
            check_res[0]
                .notes
                .iter()
                .any(|n| n.contains("アンインストール予定です")),
            "check notes missing warning summary: {:?}",
            check_res[0].notes
        );
        assert!(
            check_res[0]
                .notes
                .iter()
                .any(|n| n.contains("example.rogue@9.9.9")),
            "check notes missing extension detail: {:?}",
            check_res[0].notes
        );

        let (apply_res, apply_out) = run_tofu_with_mock(
            &t,
            &roots,
            &host,
            &tofu_dir,
            &sys,
            Mode::Apply { force: false },
        );
        assert_eq!(apply_res[0].kind, Kind::Ok);
        assert!(apply_out.contains("example.rogue@9.9.9"));
        assert!(
            apply_res[0]
                .notes
                .iter()
                .any(|n| n.contains("アンインストールしました")),
            "apply notes missing warning summary: {:?}",
            apply_res[0].notes
        );
        assert!(
            apply_res[0]
                .notes
                .iter()
                .any(|n| n.contains("example.rogue@9.9.9")),
            "apply notes missing extension detail: {:?}",
            apply_res[0].notes
        );
    }
}
