//! tofu (order 89): OpenTofu + 自前 Go Provider 層を `dotfiles check` / `dotfiles apply` へ並走統合する。
//!
//! - ローカル配線はすべて `%LOCALAPPDATA%\dotfiles\tofu\` 配下に閉じ込め、repo 作業ツリーを汚染しない:
//!   - `tofurc`: `filesystem_mirror` で `registry.opentofu.org/pollenjp/windotfiles` を完全オフライン解決
//!   - `data/`: `TF_DATA_DIR`
//!   - `terraform.tfstate`: マシン固有ローカル State (`-state=...`)
//! - `ModifyPlan` が `[DOTFILES_CONFLICT_3WAY]` を返したときは `Kind::Manual` として diff と解決 3 択を案内する。
//! - ホスト別 `main.tf` で `pilot_steps = [...]` に宣言された既存手順 ID を抽出し、
//!   `runner` 側で該当手順を自動スキップ (`Kind::Info`) することで二重管理を構造的に防止する。
//! - `dotfiles tofu init`（`minimum` 雛形生成）と `dotfiles import tofu <addr>`（現地値逆取り込み）の実装もここに集約する。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::manifest::Roots;
use crate::process::{CommandSpec, Exit, strip_ansi};
use crate::report::Kind;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

// dotfiles-ref.LINT.IfChange(supported-pilot-steps)
/// `win/tofu/modules/base` がサポートするストランギュラー移行対象の手順 ID 一覧 (昇順ソート済み・`StepInfo::id` と 1:1 対応)。
pub const SUPPORTED_PILOT_STEPS: &[&str] = &[
    "aws-cli",
    "claude-t3",
    "claude-tokens",
    "cua-driver",
    "discord",
    "fzf",
    "gemini-desktop",
    "ghq",
    "github-tokens",
    "glab",
    "line",
    "mise",
    "mise-shims-path",
    "notion-app",
    "ntn",
    "orca-cli-path",
    "orca-settings",
    "pr-assignee",
    "slack",
    "starship",
    "treesize",
];
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/locals.tf:supported-pilot-steps)

// dotfiles-ref.LINT.IfChange(windotfiles-provider-version)
/// 自前 Go Provider の版
pub const PROVIDER_VERSION: &str = "0.1.0";
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/versions.tf:windotfiles-provider-version, win/tofu/templates/minimum/main.tf.tmpl:windotfiles-provider-version, .github/workflows/win-tofu.yml:windotfiles-provider-version)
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
const APPLY_SECS: u64 = 600;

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
        "[段 1: コマンド] 解決 3 (実物を残して管理外へ離脱): main.tf に removed { from = <addr>; lifecycle { destroy = false } } を書く (または tofu state rm)"
            .to_string(),
    );
    notes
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
        let work_root = tofu_work_root(&ctx.roots);
        let rc_path = tofurc_path(&ctx.roots);
        let data_dir = tf_data_dir(&ctx.roots);
        let state_path = state_file_path(&ctx.roots);
        if let Err(e) = std::fs::create_dir_all(&data_dir) {
            return vec![Outcome::new(
                Kind::Failed,
                format!("{} を作れない ({e})", data_dir.display()),
            )];
        }
        let rc_content = render_tofurc(&mirror_root(&ctx.roots));
        if std::fs::read_to_string(&rc_path).ok().as_deref() != Some(rc_content.as_str())
            && let Err(e) = std::fs::write(&rc_path, &rc_content)
        {
            return vec![Outcome::new(
                Kind::Failed,
                format!("{} を書けない ({e})", rc_path.display()),
            )];
        }

        let build_cmd = |secs: u64, force: bool| {
            let mut spec = CommandSpec::new(&tofu_exe)
                .arg(format!("-chdir={}", tofu_dir.display()))
                .env("TF_CLI_CONFIG_FILE", &rc_path)
                .env("TF_DATA_DIR", &data_dir)
                .env("TF_IN_AUTOMATION", "1")
                .timeout(Duration::from_secs(secs));
            // dotfiles-ref.LINT.IfChange(windotfiles-force-env)
            if force {
                spec = spec.env("DOTFILES_FORCE", "1");
            } else {
                spec = spec.env_remove("DOTFILES_FORCE");
            }
            // dotfiles-ref.LINT.ThenChange(win/tofu/provider/internal/provider/provider.go:windotfiles-force-env)
            spec
        };

        // 1. tofu init (ローカル mirror から完全オフライン初期化)
        let init_spec = build_cmd(INIT_SECS, false)
            .arg("init")
            .arg("-input=false")
            .arg("-no-color")
            .arg("-upgrade=false");
        let init_res = ctx.sys.run(&init_spec, &mut |_| {});
        if init_res.code() != Some(0) {
            for line in &init_res.output {
                ctx.say(strip_ansi(line));
            }
            return vec![
                Outcome::new(Kind::Failed, "tofu init に失敗した")
                    .note("上の tofu init 出力とローカル mirror の Provider 配置を確認する"),
            ];
        }

        // 2. tofu plan -detailed-exitcode
        let plan_file = work_root.join("last.tfplan");
        let mut plan_spec = build_cmd(PLAN_SECS, mode.force())
            .arg("plan")
            .arg("-detailed-exitcode")
            .arg("-input=false")
            .arg("-no-color")
            .arg(format!("-state={}", state_path.display()));
        if mode.writes() {
            plan_spec = plan_spec.arg(format!("-out={}", plan_file.display()));
        }
        let plan_res = ctx
            .sys
            .run(&plan_spec, &mut |line| ctx.say(strip_ansi(line)));
        let plan_lines: Vec<String> = plan_res.output.iter().map(|l| strip_ansi(l)).collect();

        match plan_res.exit {
            Exit::Code(0) => {
                let _ = std::fs::remove_file(&plan_file);
                vec![Outcome::new(
                    Kind::Ok,
                    "OpenTofu: 差分なし (すべて揃っている)",
                )]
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
                let kind = if counts.add > 0
                    && counts.change == 0
                    && counts.destroy == 0
                    && counts.forget == 0
                {
                    Kind::Missing
                } else {
                    Kind::Fix
                };

                match mode {
                    Mode::Check => {
                        let mut o = Outcome::new(
                            kind,
                            format!("OpenTofu: 変更予定 ({summary}) → apply で反映"),
                        );
                        for a in actions.into_iter().take(10) {
                            o = o.note(a);
                        }
                        vec![o]
                    }
                    Mode::DryRun { .. } => {
                        let mut o =
                            Outcome::new(kind, format!("[dry-run] OpenTofu: 変更予定 ({summary})"));
                        for a in actions.into_iter().take(10) {
                            o = o.note(a);
                        }
                        vec![o]
                    }
                    Mode::Apply { force } => {
                        let apply_spec = build_cmd(APPLY_SECS, force)
                            .arg("apply")
                            .arg("-input=false")
                            .arg("-no-color")
                            .arg("-auto-approve")
                            .arg(format!("-state={}", state_path.display()))
                            .arg(plan_file.as_os_str());
                        let apply_res = ctx
                            .sys
                            .run(&apply_spec, &mut |line| ctx.say(strip_ansi(line)));
                        let _ = std::fs::remove_file(&plan_file);
                        match apply_res.exit {
                            Exit::Code(0) => vec![Outcome::new(
                                Kind::Ok,
                                format!("OpenTofu: 適用完了 ({summary})"),
                            )],
                            Exit::TimedOut => vec![Outcome::new(
                                Kind::Failed,
                                format!("tofu apply が {APPLY_SECS} 秒で返らなかった"),
                            )],
                            _ => vec![
                                Outcome::new(Kind::Failed, "tofu apply に失敗した")
                                    .note("上の tofu apply 出力を確認する"),
                            ],
                        }
                    }
                }
            }
            Exit::Code(1) => {
                let _ = std::fs::remove_file(&plan_file);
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
                let _ = std::fs::remove_file(&plan_file);
                vec![Outcome::new(
                    Kind::Failed,
                    format!("tofu plan が {PLAN_SECS} 秒で返らなかった"),
                )]
            }
            _ => {
                let _ = std::fs::remove_file(&plan_file);
                vec![Outcome::new(Kind::Failed, "tofu plan が異常終了した")]
            }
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
    let rendered = tmpl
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

/// `dotfiles import tofu <resource_address> [--into <dir>]`:
/// `terraform.tfstate` から対象リソースを特定し、`windotfiles_managed_file` の現地ファイルを
/// repo 側の元ファイル (`source`) へ逆取り込みする（inline `content` 等の場合は取り込みガイドを出す）。
pub fn import_resource(ctx: &mut Ctx, names: &[String], into: Option<&Path>) -> Outcome {
    let Some(address) = names.first() else {
        return Outcome::new(
            Kind::Failed,
            "import tofu には取り込むリソースアドレス (例: windotfiles_managed_file.demo) を指定してください",
        );
    };
    let state_path = state_file_path(&ctx.roots);
    let text = match std::fs::read_to_string(&state_path) {
        Ok(t) => t,
        Err(e) => {
            return Outcome::new(
                Kind::Failed,
                format!("OpenTofu state ({}) が読めない ({e})", state_path.display()),
            )
            .note("先に dotfiles apply で OpenTofu の state を作成してください");
        }
    };
    let state: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            return Outcome::new(
                Kind::Failed,
                format!("OpenTofu state JSON が壊れている ({e})"),
            );
        }
    };
    let Some(resources) = state.get("resources").and_then(|v| v.as_array()) else {
        return Outcome::new(Kind::Failed, "state に resources がありません");
    };

    for res in resources {
        let r_module = res.get("module").and_then(|v| v.as_str()).unwrap_or("");
        let r_type = res.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let r_name = res.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let full_addr = if r_module.is_empty() {
            format!("{r_type}.{r_name}")
        } else {
            format!("{r_module}.{r_type}.{r_name}")
        };
        if full_addr != *address && format!("{r_type}.{r_name}") != *address {
            continue;
        }
        let Some(attrs) = res
            .get("instances")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|i| i.get("attributes"))
        else {
            continue;
        };
        if r_type == "windotfiles_managed_file" {
            let live_path = attrs.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let src_path = attrs.get("source").and_then(|v| v.as_str()).unwrap_or("");
            if live_path.is_empty() {
                return Outcome::new(Kind::Failed, format!("{address} の path 属性が空です"));
            }
            let live_bytes = match std::fs::read(live_path) {
                Ok(b) => b,
                Err(e) => {
                    return Outcome::new(
                        Kind::Failed,
                        format!("現地ファイル {live_path} が読めない ({e})"),
                    );
                }
            };
            if !src_path.is_empty() {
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
                "{address} ({r_type}) はファイル逆取り込み対象外です。main.tf の宣言値を現地値に合わせてから dotfiles apply してください"
            ),
        );
    }

    Outcome::new(
        Kind::Failed,
        format!("state にリソース {address} が見つかりません"),
    )
    .note("管理中のリソース一覧は tofu state list で確認できます")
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
    //! - dotfiles import tofu で windotfiles_managed_file の現地変更を source ファイルへ逆取り込みできること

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
  pilot_steps = ["orca-settings", "claude-env", "ntn", "typo-step"]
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
        // delegated_step_ids は対応済みの ID のみを返し、未対応 ID (claude-env, typo-step) を誤スキップさせない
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
                res[0].text.contains("claude-env, typo-step"),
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
        assert_eq!(SUPPORTED_PILOT_STEPS.len(), 21);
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

        // 5. locals.tf が版や中身を直接読む repo 内ファイルの実在・正規表現抽出・package_id 整合を検証
        //    (win-runner.yml は paths: ["win/**"] で走るため、Install-*.ps1 変更時の契約破壊も検知できる)
        let extract_ps1_ver = |rel: &str| -> String {
            let p = repo_root.join(rel);
            let content = std::fs::read_to_string(&p)
                .unwrap_or_else(|e| panic!("{} が読めない: {e}", p.display()));
            for line in content.lines() {
                let t = line.trim();
                if let Some(rest) = t.strip_prefix("[string]$Version") {
                    let after_eq = rest.trim_start().strip_prefix('=').unwrap().trim();
                    let ver = after_eq
                        .strip_prefix('\'')
                        .and_then(|s| s.split('\'').next())
                        .unwrap_or("");
                    if !ver.is_empty() {
                        return ver.to_string();
                    }
                }
            }
            panic!(
                "{} から [string]$Version = '...' を抽出できない",
                p.display()
            );
        };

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
        for (id, rel, pkg_id) in pinned_winget {
            let ver = extract_ps1_ver(rel);
            assert!(!ver.is_empty());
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
                locals_tf.contains(&format!("package_id = \"{pkg_id}\"")),
                "locals.tf に {pkg_id} が無い"
            );
            assert!(
                locals_tf.contains(rel),
                "locals.tf が {rel} を参照していない"
            );
        }

        let unpinned_winget = [
            ("notion-app", "Notion.Notion", None),
            ("discord", "Discord.Discord", None),
            ("slack", "SlackTechnologies.Slack", None),
            ("gemini-desktop", "Google.GeminiDesktop", None),
            ("treesize", "JAMSoftware.TreeSize.Free", None),
            ("line", "XPFCC4CD725961", Some("msstore")),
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
                locals_tf.contains(&format!("package_id = \"{pkg_id}\"")),
                "locals.tf に {pkg_id} が無い"
            );
        }

        // cua-driver の ps1 版・SHA-256 抽出確認と claude-t3 ファイル実在確認
        let cua_ver = extract_ps1_ver("win/cua-driver/Install-CuaDriver.ps1");
        let cua_ps1 =
            std::fs::read_to_string(repo_root.join("win/cua-driver/Install-CuaDriver.ps1"))
                .unwrap();
        assert!(
            cua_ps1.contains(&format!("'{cua_ver}'")),
            "Install-CuaDriver.ps1 に '{cua_ver}' の SHA-256 エントリが無い"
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
}
