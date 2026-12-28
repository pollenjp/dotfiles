//! mq-config (order 60): `pjp mq` の手元設定を `%USERPROFILE%\.config\pjp\mq.toml` (`XDG_CONFIG_HOME` があればその下) へ配り、
//! あわせて release 専用ワーカーの既定起動ディレクトリ (`%USERPROFILE%\.local\state\pjp\mq\worker`、`XDG_STATE_HOME` が絶対パスならその下) を事前作成する。
//! Linux は `nix/scripts/bootstrap-mq-config.sh`。
//!
//! - `dotfiles-private` の clone (`Ctx::sibling("dotfiles-private")`) に `pjp/mq.toml` (通常のファイル) があるホストでは、それを正本として配る。
//!   前に置いた既定テンプレート (手書き変更の無いもの) が置き先にあれば、衝突にせず正本へ切り替える。手書き変更があれば衝突 (`Manual`) とし、
//!   diff と取り込み方・`--force` を案内する (`--force` は `<名前>.dotfiles-bak-<日時>` に退避して上書き)
//! - `dotfiles-private` にアクセスできない (clone または `pjp/mq.toml` が無い) ホストでは、この repo 同梱の既定テンプレート (`TEMPLATE_REL`) を
//!   初期配置する。置いた後にそのホスト向けに手で書き換えたファイル (および前に private から配ったファイル) は上書きせず維持し (`Ok`)、
//!   未編集のまま既定テンプレート側だけ更新されたときは追従する (`--force` は退避して既定テンプレートに戻す)
//! - この PC だけの値 (ホストの値の `[mq.worker]`) があれば、見本 (`HOST_SAMPLE_REL`) の値の行を替えて `mq.host.toml` (`mq.toml` の隣) に書く。
//!   `[mq.worker]` を外したら、前に配ったものだけを消す。手で書いたもの・配った後に変わったものは衝突 (`Manual`) として残し (`--force` は退避して
//!   上書き・消す)、`[mq.worker]` を書いたことの無いホストの手書きのファイルには触らない
//! - 専用ワーカーディレクトリは `Check` / `DryRun` では作成せず (`Missing`)、`Apply` で冪等に `create_dir_all` する。
//!   置き先または親パスに通常ファイル等の非ディレクトリがある場合は壊さずに `Failed` を返す。
//!   `XDG_STATE_HOME` が相対パスまたは空のときは XDG 仕様および `pjp-core::paths::resolve_xdg` と同じく既定の `%USERPROFILE%\.local\state\pjp\mq\worker` へフォールバックする
//! - 記録は `%LOCALAPPDATA%\dotfiles\state\mq-config.deployed.json` (`Records`: `mq.toml`・`mq.host.toml` の SHA-256 と、`mq.toml` の
//!   `source` = `private` | `template`)

use super::deploy::{self, Action, Gone, Problem};
use super::{
    ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, record_update_outcome, skip_if_no_action,
};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::host::{MqWorker, Source};
use crate::record::Records;
use crate::report::Kind;
use std::borrow::Cow;
use std::path::{Path, PathBuf};

pub const ID: &str = "mq-config";
// dotfiles-ref.LINT.IfChange(mq-config-sync)
pub const RECORD_FILE: &str = "mq-config.deployed.json";
/// 公開の既定テンプレート (dotfiles の clone からの相対)
pub const TEMPLATE_REL: &str = "nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml";
/// private の正本 (dotfiles-private の clone からの相対)
pub const PRIVATE_REL: &str = "pjp/mq.toml";
/// 置き先 (`%USERPROFILE%` からの相対。`XDG_CONFIG_HOME` が無いとき)
pub const DST_REL: &str = ".config/pjp/mq.toml";
/// この PC だけの値の置き先の名前 (`DST_REL` と同じディレクトリ)
pub const HOST_NAME: &str = "mq.host.toml";
/// その見本 (dotfiles の clone からの相対。値の行だけをホストの値に替えて書く)
pub const HOST_SAMPLE_REL: &str = "nix/pkgs/pjp-tools/crates/pjp-mq/assets/host-mq.toml";
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-mq-config.sh:mq-config-sync)

// dotfiles-ref.LINT.IfChange(mq-worker-dir)
/// release 専用ワーカーの既定起動ディレクトリ (`%USERPROFILE%` からの相対。`XDG_STATE_HOME` が絶対パスでないとき)
pub const WORKER_DIR_REL: &str = ".local/state/pjp/mq/worker";
/// `XDG_STATE_HOME` が絶対パスのときにその下へ足す相対パス
pub const WORKER_DIR_XDG_REL: &str = "pjp/mq/worker";
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-mq-config.sh:mq-worker-dir, nix/scripts/bootstrap-agy-settings.sh:mq-worker-dir, nix/scripts/bootstrap-codex-config.sh:mq-worker-dir, nix/scripts/bootstrap-claude-mq-trust.sh:mq-worker-dir)

const KEY_SHA: &str = "mq.toml";
const KEY_SOURCE: &str = "source";
const SRC_PRIVATE: &str = "private";
const SRC_TEMPLATE: &str = "template";

pub struct MqConfigStep;

fn mark(mode: Mode) -> &'static str {
    match mode {
        Mode::DryRun { .. } => "[dry-run] ",
        Mode::Check | Mode::Apply { .. } => "",
    }
}

fn dst_path(ctx: &Ctx) -> Result<PathBuf, String> {
    match ctx.sys.env("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(v) if Path::new(&v).is_absolute() => Ok(PathBuf::from(v).join("pjp").join("mq.toml")),
        Some(v) => Err(v),
        None => Ok(join_segments(&ctx.roots.user_profile, DST_REL)),
    }
}

fn strip_verbatim(path: &str) -> Cow<'_, str> {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        return Cow::Owned(format!(r"\\{rest}"));
    }
    Cow::Borrowed(path.strip_prefix(r"\\?\").unwrap_or(path))
}

fn is_windows_style_path(path: &str) -> bool {
    if path.starts_with(r"\\") {
        return true;
    }
    let b = path.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\')
}

/// `pjp mq` release 専用ワーカーの既定起動ディレクトリを解決する。
/// `XDG_STATE_HOME` が設定されており絶対パスなら `<XDG_STATE_HOME>/pjp/mq/worker`、
/// 未設定・空・相対パスなら `<user_profile>/.local/state/pjp/mq/worker` へフォールバックする
/// (XDG Base Directory 仕様および `pjp-core::paths::resolve_xdg` と同じ契約)。
pub fn mq_worker_dir(ctx: &Ctx) -> PathBuf {
    let raw_xdg = ctx.sys.env("XDG_STATE_HOME").filter(|v| !v.is_empty());
    resolve_mq_worker_dir(&ctx.roots.user_profile, raw_xdg.as_deref())
}

pub(crate) fn resolve_mq_worker_dir(user_profile: &Path, xdg_state_home: Option<&str>) -> PathBuf {
    if let Some(v) = xdg_state_home.filter(|v| !v.is_empty()) {
        let stripped = strip_verbatim(v);
        if Path::new(stripped.as_ref()).is_absolute() || is_windows_style_path(&stripped) {
            return join_segments(Path::new(stripped.as_ref()), WORKER_DIR_XDG_REL);
        }
    }
    join_segments(user_profile, WORKER_DIR_REL)
}

/// パスを `\\?\` プレフィックス無しの OS ネイティブ表現へ正規化する。
/// Windows 形式のパス (`C:\…`・`C:/…`・`\\server\…`) は区切りを `\` に揃え、末尾の余分な `\` を落とす。
pub fn format_native_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = strip_verbatim(&raw);
    if cfg!(windows) || is_windows_style_path(&stripped) {
        let is_unc = stripped.starts_with(r"\\") || stripped.starts_with("//");
        let replaced = stripped.replace('/', "\\");
        let mut out = String::with_capacity(replaced.len());
        let body = if is_unc {
            out.push_str(r"\\");
            replaced.trim_start_matches('\\')
        } else {
            replaced.as_str()
        };
        let mut prev_sep = false;
        for ch in body.chars() {
            if ch == '\\' {
                if !prev_sep {
                    out.push(ch);
                }
                prev_sep = true;
            } else {
                out.push(ch);
                prev_sep = false;
            }
        }
        while out.ends_with('\\') && out.len() > 3 {
            out.pop();
        }
        out
    } else {
        let mut out = String::with_capacity(stripped.len());
        let mut prev_sep = false;
        for ch in stripped.chars() {
            if ch == '/' {
                if !prev_sep {
                    out.push(ch);
                }
                prev_sep = true;
            } else {
                out.push(ch);
                prev_sep = false;
            }
        }
        while out.ends_with('/') && out.len() > 1 {
            out.pop();
        }
        out
    }
}

/// パスを Claude Code の `.claude.json` の `projects` キー形式 (`/` 区切り・`\\?\` 無し・末尾 `/` 無し) へ正規化する。
pub fn format_claude_project_key(path: &Path) -> String {
    let mut s = format_native_path(path).replace('\\', "/");
    while s.ends_with('/') && s.len() > 1 && !s.ends_with(":/") {
        s.pop();
    }
    s
}

/// `pjp mq` 専用ワーカーディレクトリのネイティブ表現文字列 (`\\?\` 無し)。
pub fn mq_worker_dir_native_string(ctx: &Ctx) -> String {
    format_native_path(&mq_worker_dir(ctx))
}

/// `pjp mq` 専用ワーカーディレクトリの Claude Code `.claude.json` `projects` キー文字列 (`/` 区切り)。
pub fn mq_worker_dir_claude_key(ctx: &Ctx) -> String {
    format_claude_project_key(&mq_worker_dir(ctx))
}

fn blocking_non_dir_ancestor(path: &Path) -> Option<PathBuf> {
    for anc in path.ancestors().skip(1) {
        if anc.as_os_str().is_empty() {
            break;
        }
        match std::fs::symlink_metadata(anc) {
            Ok(m) => {
                if m.is_dir() || (m.file_type().is_symlink() && anc.is_dir()) {
                    return None;
                }
                return Some(anc.to_path_buf());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        }
    }
    None
}

fn sync_worker_dir(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let dir = mq_worker_dir(ctx);
    let shown = dir.display().to_string();
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() || (m.file_type().is_symlink() && dir.is_dir()) => {
            ctx.say(format!(
                "あります: {shown} (pjp mq 専用ワーカーディレクトリ)"
            ));
            Outcome::new(Kind::Ok, "pjp mq 専用ワーカーディレクトリはある")
        }
        Ok(_) => {
            ctx.say(format!(
                "!! 通常のファイル等があるため、pjp mq 専用ワーカーディレクトリを作れません: {shown}"
            ));
            Outcome::new(
                Kind::Failed,
                format!("pjp mq 専用ワーカーディレクトリの置き先に非ディレクトリがある ({shown})"),
            )
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(blocker) = blocking_non_dir_ancestor(&dir) {
                let bshown = blocker.display();
                ctx.say(format!(
                    "!! 親パスにディレクトリでないものがあるため、pjp mq 専用ワーカーディレクトリを作れません: {bshown}"
                ));
                return Outcome::new(
                    Kind::Failed,
                    format!(
                        "pjp mq 専用ワーカーディレクトリの親パスがディレクトリでない ({bshown})"
                    ),
                );
            }
            if mode.writes() {
                match std::fs::create_dir_all(&dir) {
                    Ok(()) => {
                        ctx.say(format!(
                            "作りました: {shown} (pjp mq 専用ワーカーディレクトリ)"
                        ));
                        Outcome::new(Kind::Ok, "pjp mq 専用ワーカーディレクトリを作った")
                    }
                    Err(err) => {
                        ctx.say(format!(
                            "!! pjp mq 専用ワーカーディレクトリを作れません: {shown} ({err})"
                        ));
                        Outcome::new(
                            Kind::Failed,
                            format!("pjp mq 専用ワーカーディレクトリを作れない ({err})"),
                        )
                    }
                }
            } else {
                ctx.say(format!(
                    "{}作ります: {shown} (pjp mq 専用ワーカーディレクトリ)",
                    mark(mode)
                ));
                Outcome::new(
                    Kind::Missing,
                    format!(
                        "{}pjp mq 専用ワーカーディレクトリが無い → apply で作る",
                        mark(mode)
                    ),
                )
            }
        }
        Err(e) => {
            ctx.say(format!(
                "!! pjp mq 専用ワーカーディレクトリを確かめられません: {shown} ({e})"
            ));
            Outcome::new(
                Kind::Failed,
                format!("pjp mq 専用ワーカーディレクトリを確かめられない ({e})"),
            )
        }
    }
}

fn save_records(ctx: &mut Ctx, mode: Mode, records: &Records, outcomes: &mut Vec<Outcome>) -> bool {
    if mode.writes() {
        if let Err(e) = records.save_if_changed() {
            ctx.say(format!("!! 配った記録を書けません ({e})"));
            outcomes.push(Outcome::new(
                Kind::Failed,
                format!("配った記録を書けない ({e})"),
            ));
            return false;
        }
    } else if records.would_save() {
        outcomes.push(record_update_outcome());
    }
    true
}

fn sync(ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
    let dst = match dst_path(ctx) {
        Ok(p) => p,
        Err(rel) => {
            ctx.say(format!(
                "!! XDG_CONFIG_HOME ({rel}) が相対パスなので、~/.config/pjp/mq.toml を書きません。"
            ));
            return vec![
                Outcome::new(
                    Kind::Manual,
                    "XDG_CONFIG_HOME が相対パス → ~/.config/pjp/mq.toml を書かない",
                )
                .note("XDG_CONFIG_HOME を絶対パスにするか外して、dotfiles apply --steps mq-config"),
            ];
        }
    };

    let template_path = ctx.repo_path(TEMPLATE_REL);
    let tpl_bytes = match std::fs::read(&template_path) {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => {
            return vec![Outcome::new(
                Kind::Failed,
                format!(
                    "既定の user-mq.toml が空 ({}) → dotfiles --self-update で clone を新しくする",
                    template_path.display()
                ),
            )];
        }
        Err(_) => {
            return vec![Outcome::new(
                Kind::Failed,
                format!(
                    "既定の user-mq.toml が clone に無い ({}) → dotfiles --self-update で clone を新しくする",
                    template_path.display()
                ),
            )];
        }
    };
    let tpl_sha = fsutil::sha256_bytes(&tpl_bytes);

    let record_path = ctx.state_dir.join(RECORD_FILE);
    let mut records = match Records::load(&record_path) {
        Ok(r) => r,
        Err(e) => {
            ctx.say(format!("!! {e}"));
            return vec![Outcome::new(Kind::Failed, "配った記録が壊れている").note(e)];
        }
    };

    let private_dir = ctx.sibling("dotfiles-private");
    let private_path = join_segments(&private_dir, PRIVATE_REL);
    let has_private = std::fs::symlink_metadata(&private_path)
        .map(|m| m.is_file())
        .unwrap_or(false);

    if has_private {
        return sync_private(
            ctx,
            mode,
            &dst,
            &private_dir,
            &private_path,
            &tpl_sha,
            &mut records,
        );
    }

    sync_template(ctx, mode, &dst, &tpl_bytes, &tpl_sha, &mut records)
}

fn sync_private(
    ctx: &mut Ctx,
    mode: Mode,
    dst: &Path,
    private_dir: &Path,
    private_path: &Path,
    tpl_sha: &str,
    records: &mut Records,
) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    if let Some(crlf) = deploy::autocrlf_outcome(ctx, private_dir, "dotfiles-private") {
        outcomes.push(crlf);
    }
    let want_bytes = match std::fs::read(private_path) {
        Ok(b) => b,
        Err(e) => {
            ctx.say(format!(
                "!! 正本が読めません: {} ({e})",
                private_path.display()
            ));
            outcomes.push(
                Outcome::new(
                    Kind::Failed,
                    "正本 (dotfiles-private の pjp/mq.toml) が読めない",
                )
                .note(e.to_string()),
            );
            return outcomes;
        }
    };
    let want_sha = fsutil::sha256_bytes(&want_bytes);
    let recorded_sha = records.get(KEY_SHA).map(str::to_string);
    let action = match deploy::judge(
        dst,
        &want_sha,
        recorded_sha.as_deref(),
        mode.force(),
        &|bytes| fsutil::sha256_bytes(bytes) == tpl_sha,
    ) {
        Ok(a) => a,
        Err(Problem::Directory) => {
            ctx.say(format!("!! 置き先がディレクトリです: {}", dst.display()));
            outcomes.push(Outcome::new(
                Kind::Failed,
                format!("置き先がディレクトリ ({})", dst.display()),
            ));
            return outcomes;
        }
        Err(Problem::Unreadable(e)) => {
            ctx.say(format!("!! 置き先が読めません: {} ({e})", dst.display()));
            outcomes.push(
                Outcome::new(
                    Kind::Failed,
                    format!("置き先が読めない ({})", dst.display()),
                )
                .note(e.to_string()),
            );
            return outcomes;
        }
    };

    match action {
        Action::Same => {
            ctx.say(format!("同じです: {}", dst.display()));
            records.set(KEY_SHA, &want_sha);
            records.set(KEY_SOURCE, SRC_PRIVATE);
            let mut tail = Vec::new();
            if save_records(ctx, mode, records, &mut tail) {
                outcomes.push(Outcome::new(
                    Kind::Ok,
                    "dotfiles-private の pjp/mq.toml と同じ",
                ));
                outcomes.extend(tail);
            } else {
                outcomes.extend(tail);
            }
        }
        Action::Copy => {
            if mode.writes() {
                match deploy::write(dst, &want_bytes, false) {
                    Ok(_) => {
                        ctx.say(format!(
                            "置きました: {} (正本: {})",
                            dst.display(),
                            private_path.display()
                        ));
                        records.set(KEY_SHA, &want_sha);
                        records.set(KEY_SOURCE, SRC_PRIVATE);
                        let mut tail = Vec::new();
                        if save_records(ctx, mode, records, &mut tail) {
                            outcomes.push(Outcome::new(
                                Kind::Ok,
                                "無かったので、dotfiles-private の pjp/mq.toml を置いた",
                            ));
                        }
                        outcomes.extend(tail);
                    }
                    Err(e) => {
                        ctx.say(format!("!! 書けません: {} ({e})", dst.display()));
                        outcomes.push(Outcome::new(
                            Kind::Failed,
                            format!("mq.toml を書けない ({e})"),
                        ));
                    }
                }
            } else {
                ctx.say(format!(
                    "{}置きます: {} (正本: {})",
                    mark(mode),
                    dst.display(),
                    private_path.display()
                ));
                outcomes.push(Outcome::new(
                    Kind::Missing,
                    format!(
                        "{}mq.toml が無い → dotfiles-private の pjp/mq.toml を置く",
                        mark(mode)
                    ),
                ));
            }
        }
        Action::Update | Action::Replace => {
            if mode.writes() {
                match deploy::write(dst, &want_bytes, false) {
                    Ok(_) => {
                        ctx.say(format!(
                            "更新しました: {} (正本: {})",
                            dst.display(),
                            private_path.display()
                        ));
                        records.set(KEY_SHA, &want_sha);
                        records.set(KEY_SOURCE, SRC_PRIVATE);
                        let mut tail = Vec::new();
                        if save_records(ctx, mode, records, &mut tail) {
                            outcomes.push(Outcome::new(
                                Kind::Ok,
                                "dotfiles-private の pjp/mq.toml で更新した",
                            ));
                        }
                        outcomes.extend(tail);
                    }
                    Err(e) => {
                        ctx.say(format!("!! 書けません: {} ({e})", dst.display()));
                        outcomes.push(Outcome::new(
                            Kind::Failed,
                            format!("mq.toml を書けない ({e})"),
                        ));
                    }
                }
            } else {
                ctx.say(format!(
                    "{}更新します: {} (正本: {})",
                    mark(mode),
                    dst.display(),
                    private_path.display()
                ));
                outcomes.push(Outcome::new(
                    Kind::Fix,
                    format!("{}dotfiles-private の pjp/mq.toml で更新する", mark(mode)),
                ));
            }
        }
        Action::Force => {
            if mode.writes() {
                match deploy::write(dst, &want_bytes, true) {
                    Ok(bak) => {
                        if let Some(bak) = &bak {
                            ctx.say(format!(
                                "退避して上書きしました: {} (退避: {})",
                                dst.display(),
                                bak.display()
                            ));
                        }
                        records.set(KEY_SHA, &want_sha);
                        records.set(KEY_SOURCE, SRC_PRIVATE);
                        let mut tail = Vec::new();
                        if save_records(ctx, mode, records, &mut tail) {
                            outcomes.push(Outcome::new(
                                Kind::Ok,
                                "ローカルを退避して、dotfiles-private の pjp/mq.toml で上書きした",
                            ));
                        }
                        outcomes.extend(tail);
                    }
                    Err(e) => {
                        ctx.say(format!("!! 書けません: {} ({e})", dst.display()));
                        outcomes.push(Outcome::new(
                            Kind::Failed,
                            format!("mq.toml を書けない ({e})"),
                        ));
                    }
                }
            } else {
                ctx.say(format!(
                    "{}退避して上書きします: {}",
                    mark(mode),
                    dst.display()
                ));
                outcomes.push(Outcome::new(
                    Kind::Fix,
                    format!(
                        "{}ローカルを退避して、dotfiles-private の pjp/mq.toml で上書きする",
                        mark(mode)
                    ),
                ));
            }
        }
        Action::Conflict => {
            ctx.say(format!(
                "!! 衝突: {} はローカルで変更されており、dotfiles-private の pjp/mq.toml と違います。",
                dst.display()
            ));
            deploy::show_diff(ctx, dst, private_path);
            ctx.say(format!(
                "   ローカルを残すなら {} へ取り込み、退避して正本で上書きするなら: {}",
                private_path.display(),
                deploy::force_command(ID)
            ));
            outcomes.push(
                Outcome::new(
                    Kind::Manual,
                    "衝突: ローカルの mq.toml と dotfiles-private の pjp/mq.toml が違うので、書き換えない",
                )
                .note(deploy::conflict_note(
                    ID,
                    "ローカルの中身を dotfiles-private の pjp/mq.toml へ取り込む",
                )),
            );
        }
    }
    outcomes
}

fn sync_template(
    ctx: &mut Ctx,
    mode: Mode,
    dst: &Path,
    tpl_bytes: &[u8],
    tpl_sha: &str,
    records: &mut Records,
) -> Vec<Outcome> {
    if dst.is_dir() {
        ctx.say(format!("!! 置き先がディレクトリです: {}", dst.display()));
        return vec![Outcome::new(
            Kind::Failed,
            format!("置き先がディレクトリ ({})", dst.display()),
        )];
    }

    let current = match std::fs::read(dst) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            ctx.say(format!("!! 置き先が読めません: {} ({e})", dst.display()));
            return vec![
                Outcome::new(
                    Kind::Failed,
                    format!("置き先が読めない ({})", dst.display()),
                )
                .note(e.to_string()),
            ];
        }
    };

    let Some(bytes) = current else {
        if mode.writes() {
            return match deploy::write(dst, tpl_bytes, false) {
                Ok(_) => {
                    ctx.say(format!("既定テンプレートを置きました: {}", dst.display()));
                    records.set(KEY_SHA, tpl_sha);
                    records.set(KEY_SOURCE, SRC_TEMPLATE);
                    let mut outcomes = Vec::new();
                    if save_records(ctx, mode, records, &mut outcomes) {
                        outcomes.insert(
                            0,
                            Outcome::new(Kind::Ok, "無かったので、既定テンプレートを置いた"),
                        );
                    }
                    outcomes
                }
                Err(e) => {
                    ctx.say(format!("!! 書けません: {} ({e})", dst.display()));
                    vec![Outcome::new(
                        Kind::Failed,
                        format!("mq.toml を書けない ({e})"),
                    )]
                }
            };
        }
        ctx.say(format!(
            "{}既定テンプレートを置きます: {}",
            mark(mode),
            dst.display()
        ));
        return vec![Outcome::new(
            Kind::Missing,
            format!("{}mq.toml が無い → 既定テンプレートを置く", mark(mode)),
        )];
    };

    let have_sha = fsutil::sha256_bytes(&bytes);
    if have_sha == tpl_sha {
        ctx.say(format!("既定テンプレートと同じです: {}", dst.display()));
        records.set(KEY_SHA, tpl_sha);
        records.set(KEY_SOURCE, SRC_TEMPLATE);
        let mut outcomes = Vec::new();
        if save_records(ctx, mode, records, &mut outcomes) {
            outcomes.insert(0, Outcome::new(Kind::Ok, "既定テンプレートと同じ"));
        }
        return outcomes;
    }

    let is_unmodified_old_template = records.get(KEY_SOURCE) == Some(SRC_TEMPLATE)
        && records.get(KEY_SHA) == Some(have_sha.as_str());
    if is_unmodified_old_template {
        if mode.writes() {
            return match deploy::write(dst, tpl_bytes, false) {
                Ok(_) => {
                    ctx.say(format!(
                        "既定テンプレートが更新されたので書き換えました: {}",
                        dst.display()
                    ));
                    records.set(KEY_SHA, tpl_sha);
                    records.set(KEY_SOURCE, SRC_TEMPLATE);
                    let mut outcomes = Vec::new();
                    if save_records(ctx, mode, records, &mut outcomes) {
                        outcomes.insert(
                            0,
                            Outcome::new(
                                Kind::Ok,
                                "既定テンプレートが変わったので書き換えた (ローカルの変更は無い)",
                            ),
                        );
                    }
                    outcomes
                }
                Err(e) => {
                    ctx.say(format!("!! 書けません: {} ({e})", dst.display()));
                    vec![Outcome::new(
                        Kind::Failed,
                        format!("mq.toml を書けない ({e})"),
                    )]
                }
            };
        }
        ctx.say(format!(
            "{}既定テンプレートが更新されたので書き換えます: {}",
            mark(mode),
            dst.display()
        ));
        return vec![Outcome::new(
            Kind::Fix,
            format!(
                "{}既定テンプレートが変わった (ローカルの変更は無い) → 書き換える",
                mark(mode)
            ),
        )];
    }

    if mode.force() {
        if mode.writes() {
            return match deploy::write(dst, tpl_bytes, true) {
                Ok(bak) => {
                    if let Some(bak) = &bak {
                        ctx.say(format!(
                            "退避して既定テンプレートで上書きしました: {} (退避: {})",
                            dst.display(),
                            bak.display()
                        ));
                    }
                    records.set(KEY_SHA, tpl_sha);
                    records.set(KEY_SOURCE, SRC_TEMPLATE);
                    let mut outcomes = Vec::new();
                    if save_records(ctx, mode, records, &mut outcomes) {
                        outcomes.insert(
                            0,
                            Outcome::new(
                                Kind::Ok,
                                "ローカルを退避して、既定テンプレートで上書きした",
                            ),
                        );
                    }
                    outcomes
                }
                Err(e) => {
                    ctx.say(format!("!! 書けません: {} ({e})", dst.display()));
                    vec![Outcome::new(
                        Kind::Failed,
                        format!("mq.toml を書けない ({e})"),
                    )]
                }
            };
        }
        ctx.say(format!(
            "{}退避して既定テンプレートで上書きします: {}",
            mark(mode),
            dst.display()
        ));
        return vec![Outcome::new(
            Kind::Fix,
            format!(
                "{}ローカルを退避して、既定テンプレートで上書きする",
                mark(mode)
            ),
        )];
    }

    ctx.say(format!(
        "ローカルの mq.toml を維持します (dotfiles-private の pjp/mq.toml が無いため上書きしません): {}",
        dst.display()
    ));
    vec![Outcome::new(
        Kind::Ok,
        "ローカルの設定を維持 (dotfiles-private の pjp/mq.toml が無いため上書きしない)",
    )]
}

/// この PC だけの値 (ホストの値の `[mq.worker]`) から `mq.host.toml` を揃える。書いてもおらず、前に配ってもいないホストでは行を足さない
/// (手で書いたファイルがあっても、その PC のもの)。
fn sync_host(ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
    // 相対パスの XDG_CONFIG_HOME は sync が知らせた
    let Ok(dst) = dst_path(ctx).map(|p| p.with_file_name(HOST_NAME)) else {
        return Vec::new();
    };
    // ホストの値がどこにも無ければ、値を外したのかは決まらない
    if matches!(ctx.host.source, Source::Missing(_)) {
        return Vec::new();
    }
    let mut records = match Records::load(&ctx.state_dir.join(RECORD_FILE)) {
        Ok(r) => r,
        Err(e) => {
            return vec![
                Outcome::new(
                    Kind::Failed,
                    format!("配った記録が壊れているので、{HOST_NAME} を揃えない"),
                )
                .note(e),
            ];
        }
    };
    let mut outcomes = match ctx.host.mq_worker.clone() {
        Some(worker) => put_host(ctx, mode, &dst, &worker, &mut records),
        None => drop_host(ctx, mode, &dst, &mut records),
    };
    save_records(ctx, mode, &records, &mut outcomes);
    outcomes
}

fn put_host(
    ctx: &mut Ctx,
    mode: Mode,
    dst: &Path,
    worker: &MqWorker,
    records: &mut Records,
) -> Vec<Outcome> {
    let sample_path = ctx.repo_path(HOST_SAMPLE_REL);
    let Ok(sample) = std::fs::read_to_string(&sample_path) else {
        return vec![Outcome::new(
            Kind::Failed,
            format!(
                "{HOST_NAME} の見本が clone に無い ({}) → dotfiles --self-update で clone を新しくする",
                sample_path.display()
            ),
        )];
    };
    let want = worker.host_toml(&sample);
    let want_sha = fsutil::sha256_bytes(want.as_bytes());
    let action = match deploy::judge(
        dst,
        &want_sha,
        records.get(HOST_NAME),
        mode.force(),
        &deploy::never,
    ) {
        Ok(a) => a,
        Err(e) => return vec![unjudged(dst, &e)],
    };
    let shown = dst.display().to_string();
    let (kind, what) = match action {
        Action::Same => {
            ctx.say(format!("同じです: {shown}"));
            records.set(HOST_NAME, &want_sha);
            return vec![Outcome::new(
                Kind::Ok,
                format!("{HOST_NAME} はホストの値の [mq.worker] と同じ"),
            )];
        }
        Action::Conflict => {
            ctx.say(format!(
                "!! 衝突: {shown} は手で書いたか、配った後に変わっているので、書き換えません。"
            ));
            deploy::show_diff_bytes(ctx, dst, want.as_bytes(), HOST_NAME);
            return vec![
                Outcome::new(
                    Kind::Manual,
                    format!(
                        "衝突: ローカルの {HOST_NAME} がホストの値の [mq.worker] と違うので、書き換えない"
                    ),
                )
                .note(deploy::conflict_note(
                    ID,
                    "ローカルの値をホストの値の [mq.worker] へ移す",
                )),
            ];
        }
        Action::Copy => (Kind::Missing, "無い → ホストの値の [mq.worker] から書く"),
        Action::Update | Action::Replace => (
            Kind::Fix,
            "ホストの値の [mq.worker] が変わった → 書き換える",
        ),
        Action::Force => (
            Kind::Fix,
            "ローカルを退避して、ホストの値の [mq.worker] で上書きする",
        ),
    };
    if !mode.writes() {
        ctx.say(format!("{}書きます: {shown}", mark(mode)));
        return vec![Outcome::new(
            kind,
            format!("{}{HOST_NAME}: {what}", mark(mode)),
        )];
    }
    match deploy::write(dst, want.as_bytes(), action == Action::Force) {
        Ok(bak) => {
            if let Some(bak) = &bak {
                ctx.say(format!("退避しました: {}", bak.display()));
            }
            ctx.say(format!("書きました: {shown}"));
            records.set(HOST_NAME, &want_sha);
            vec![Outcome::new(
                Kind::Ok,
                format!("ホストの値の [mq.worker] から {HOST_NAME} を書いた"),
            )]
        }
        Err(e) => {
            ctx.say(format!("!! 書けません: {shown} ({e})"));
            vec![Outcome::new(
                Kind::Failed,
                format!("{HOST_NAME} を書けない ({e})"),
            )]
        }
    }
}

/// `[mq.worker]` の無いホスト: 前に配ったもの (記録と同じ中身) だけを消す。
fn drop_host(ctx: &mut Ctx, mode: Mode, dst: &Path, records: &mut Records) -> Vec<Outcome> {
    let Some(recorded) = records.get(HOST_NAME).map(str::to_string) else {
        return Vec::new();
    };
    let gone = match deploy::judge_gone(dst, Some(&recorded), mode.force()) {
        Ok(g) => g,
        Err(e) => return vec![unjudged(dst, &e)],
    };
    let shown = dst.display().to_string();
    match gone {
        Gone::Missing => {
            records.remove(HOST_NAME);
            Vec::new()
        }
        Gone::Conflict => {
            ctx.say(format!(
                "!! 衝突: {shown} は配った後に変わっているので、消しません。"
            ));
            vec![
                Outcome::new(
                    Kind::Manual,
                    format!(
                        "衝突: ホストの値から [mq.worker] が無くなったが、{HOST_NAME} は配った後に変わっているので消さない"
                    ),
                )
                .note(deploy::conflict_note(ID, "中身を確かめて手で消す")),
            ]
        }
        Gone::Remove | Gone::Force if !mode.writes() => {
            ctx.say(format!("{}消します: {shown}", mark(mode)));
            vec![Outcome::new(
                Kind::Fix,
                format!(
                    "{}{HOST_NAME}: ホストの値から [mq.worker] が無くなった → 消す",
                    mark(mode)
                ),
            )]
        }
        Gone::Remove | Gone::Force => match deploy::remove(dst, gone == Gone::Force) {
            Ok(bak) => {
                if let Some(bak) = &bak {
                    ctx.say(format!("退避しました: {}", bak.display()));
                }
                ctx.say(format!("消しました: {shown}"));
                records.remove(HOST_NAME);
                vec![Outcome::new(
                    Kind::Ok,
                    format!("ホストの値から [mq.worker] が無くなったので、{HOST_NAME} を消した"),
                )]
            }
            Err(e) => {
                ctx.say(format!("!! 消せません: {shown} ({e})"));
                vec![Outcome::new(
                    Kind::Failed,
                    format!("{HOST_NAME} を消せない ({e})"),
                )]
            }
        },
    }
}

/// 置き先を判定できなかった行。
fn unjudged(dst: &Path, e: &Problem) -> Outcome {
    let shown = dst.display();
    match e {
        Problem::Directory => Outcome::new(Kind::Failed, format!("置き先がディレクトリ ({shown})")),
        Problem::Unreadable(e) => {
            Outcome::new(Kind::Failed, format!("置き先が読めない ({shown})")).note(e.to_string())
        }
    }
}

impl Step for MqConfigStep {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            // Linux の bootstrap-mq-config.sh と同じ数。dotfiles-private を取る bootstrap (5) の後
            order: 60,
            title: "pjp mq の手元設定 (dotfiles-private の pjp/mq.toml、無ければ既定テンプレート) を ~/.config/pjp/mq.toml へ、この PC だけの値 (ホストの値の [mq.worker]) を mq.host.toml へ配り、専用ワーカーディレクトリ (~/.local/state/pjp/mq/worker) を事前作成する",
            // private にアクセスできないホストでも既定テンプレートと専用ディレクトリを配置するため、いつも流す
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let mut outcomes = sync(ctx, mode);
        outcomes.extend(sync_host(ctx, mode));
        outcomes.push(sync_worker_dir(ctx, mode));
        outcomes
    }

    fn apply_decision(&self, _ctx: &Ctx, force: bool, check: &[Outcome]) -> ApplyDecision {
        if force || check.contains(&record_update_outcome()) {
            ApplyDecision::Run
        } else {
            skip_if_no_action(check)
        }
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["bootstrap"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `dotfiles-private` に `pjp/mq.toml` があるときはそれを `%USERPROFILE%\.config\pjp\mq.toml` へ配り、正本更新時は自動追従する
    //! - `dotfiles-private` が無い・`pjp/mq.toml` が無いときは同梱の `user-mq.toml` を初期配置し、未編集時のテンプレート更新に追従する
    //! - 非 private で置いた未編集の既定テンプレート (記録あり・記録なしとも) は、後から `dotfiles-private/pjp/mq.toml` が現れたときに衝突せず正本へ切り替わる
    //! - 非 private ホストでの手書き編集 (および以前 private から置いた設定) は `Ok` で維持され、`--force` で `.dotfiles-bak-*` に退避して既定テンプレートへ戻せる
    //! - private ホストでの手書き変更は衝突 (`Manual`) として保護し、`--force` で `.dotfiles-bak-*` に退避して正本で上書きする
    //! - ホストの値に `[mq.worker]` があれば `mq.host.toml` を書き (値が変われば書き換え)、外したら配ったものだけを消す。手で書いたもの・配った後に
    //!   手で直したものは残し (`--force` で `.dotfiles-bak-*` に退避)、ホストの値を読めなかった回は触らない
    //! - 2 フェーズ apply: `Ok` と `Manual` は飛ばし、記録更新 (`Info`)・`Missing`・`Fix`・`--force` は流す。`bootstrap` の後に確かめ直す
    //! - `TEMPLATE_REL` の既定テンプレートがこの repo に実在して空でない
    //! - `pjp mq` 専用ワーカーディレクトリは `Check` / `DryRun` で `Missing` (未作成)、`Apply` で冪等に作成し、ファイル衝突や親パスの非ディレクトリ衝突は `Failed` で保護する
    //! - `XDG_STATE_HOME` が絶対パスなら `<XDG_STATE_HOME>/pjp/mq/worker`、空・相対パスなら `<user_profile>/.local/state/pjp/mq/worker` へフォールバックする (`\\?\` 除去・`/` 区切り変換も含む)

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};

    const CHECK: Mode = Mode::Check;
    const DRY_RUN: Mode = Mode::DryRun { force: false };
    const APPLY: Mode = Mode::Apply { force: false };
    const FORCE: Mode = Mode::Apply { force: true };
    const DRY_FORCE: Mode = Mode::DryRun { force: true };

    struct World {
        t: TempDir,
    }

    impl World {
        fn new() -> Self {
            let t = TempDir::new("mq-config");
            t.write(
                &format!("g/dotfiles/{TEMPLATE_REL}"),
                "schema = 1\n[worker]\nidle_seconds = 600\n",
            );
            Self { t }
        }

        fn dst(&self) -> PathBuf {
            join_segments(&self.t.path().join("home"), DST_REL)
        }

        fn host_dst(&self) -> PathBuf {
            self.dst().with_file_name(HOST_NAME)
        }

        /// ホストの値 `text` で流したときの、mq.host.toml の行 (mq.toml と専用ワーカーディレクトリはもう揃えてある)。
        fn host_rows(&self, text: &str, mode: Mode) -> Vec<Outcome> {
            let groups = Groups::embedded().unwrap();
            let host = crate::host::parse(text, Path::new("h.toml"), groups).unwrap();
            let mut rows = self.run_as(host, mode, &[]);
            assert_eq!(rows.first().map(|o| o.kind), Some(Kind::Ok), "mq.toml");
            assert_eq!(rows.last().map(|o| o.kind), Some(Kind::Ok), "ディレクトリ");
            rows.remove(0);
            rows.pop();
            rows
        }

        fn worker_dir(&self) -> PathBuf {
            join_segments(&self.t.path().join("home"), WORKER_DIR_REL)
        }

        fn write_private(&self, body: &str) {
            self.t
                .write(&format!("g/dotfiles-private/{PRIVATE_REL}"), body);
        }

        fn run(&self, mode: Mode) -> Vec<Outcome> {
            self.run_with_env(mode, &[])
        }

        fn run_with_env(&self, mode: Mode, envs: &[(&str, &str)]) -> Vec<Outcome> {
            let host = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
            self.run_as(host, mode, envs)
        }

        fn run_as(&self, host: HostValues, mode: Mode, envs: &[(&str, &str)]) -> Vec<Outcome> {
            let mut sys = FakeSys::new(|_| crate::process::RunResult {
                exit: crate::process::Exit::Code(1),
                output: vec!["-old".to_string(), "+new".to_string()],
            })
            .with_program("git", "/usr/bin/git");
            for &(k, v) in envs {
                sys = sys.with_env(k, v);
            }
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: self.t.path().join("g").join("dotfiles"),
                roots: Roots::from_home(&self.t.path().join("home")),
                state_dir: self.t.path().join("state"),
                host,
                sys: &sys,
                out: &mut out,
            };
            MqConfigStep.run(&mut ctx, mode)
        }
    }

    fn kinds(o: &[Outcome]) -> Vec<Kind> {
        o.iter().map(|x| x.kind).collect()
    }

    #[test]
    fn template_fallback_local_edit_and_upgrade_to_private() {
        let w = World::new();

        // 1. private 不在時は既定テンプレートと専用ディレクトリを置く
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Missing, Kind::Missing]);
        assert_eq!(kinds(&w.run(DRY_RUN)), [Kind::Missing, Kind::Missing]);
        assert!(!w.dst().exists());
        assert!(!w.worker_dir().exists());

        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok, Kind::Ok]);
        assert_eq!(
            std::fs::read_to_string(w.dst()).unwrap(),
            "schema = 1\n[worker]\nidle_seconds = 600\n"
        );
        assert!(w.worker_dir().is_dir());
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Ok, Kind::Ok]);

        // 2. 未編集のままテンプレートが更新されたら追従する
        w.t.write(
            &format!("g/dotfiles/{TEMPLATE_REL}"),
            "schema = 1\n[worker]\nidle_seconds = 600\n# v2\n",
        );
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Fix, Kind::Ok]);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok, Kind::Ok]);
        assert!(std::fs::read_to_string(w.dst()).unwrap().contains("# v2"));

        // 3. 後から dotfiles-private/pjp/mq.toml が現れたら衝突せず自動で正本に切り替わる
        let priv_body = "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n";
        w.write_private(priv_body);
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Fix, Kind::Ok]);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok, Kind::Ok]);
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), priv_body);
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Ok, Kind::Ok]);

        // 4. 一時的に dotfiles-private が見えなくなっても、既に配られた private 設定をテンプレートで潰さない
        std::fs::remove_file(
            w.t.path()
                .join("g")
                .join("dotfiles-private")
                .join("pjp")
                .join("mq.toml"),
        )
        .unwrap();
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Ok, Kind::Ok]);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok, Kind::Ok]);
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), priv_body);
    }

    #[test]
    fn non_private_keeps_local_edits_unless_forced() {
        let w = World::new();
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok, Kind::Ok]);

        let custom = "schema = 1\n[[defaults]]\nmatch = [\"example-org/app\"]\n";
        std::fs::write(w.dst(), custom).unwrap();
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Ok, Kind::Ok]);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok, Kind::Ok]);
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), custom);

        // --force で退避して既定テンプレートに戻す
        assert_eq!(kinds(&w.run(DRY_FORCE)), [Kind::Fix, Kind::Ok]);
        assert_eq!(kinds(&w.run(FORCE)), [Kind::Ok, Kind::Ok]);
        assert_eq!(
            std::fs::read_to_string(w.dst()).unwrap(),
            "schema = 1\n[worker]\nidle_seconds = 600\n"
        );
        let baks: Vec<_> = std::fs::read_dir(w.dst().parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .contains("mq.toml.dotfiles-bak-")
            })
            .collect();
        assert_eq!(baks.len(), 1);
        assert_eq!(std::fs::read_to_string(baks[0].path()).unwrap(), custom);
    }

    #[test]
    fn private_conflict_is_manual_and_force_backs_up() {
        let w = World::new();
        let priv_body = "schema = 1\n[worker]\nidle_seconds = 300\n";
        w.write_private(priv_body);
        std::fs::create_dir_all(w.dst().parent().unwrap()).unwrap();
        let local_edit = "schema = 1\n[merge]\nmode = \"shadow\"\n";
        std::fs::write(w.dst(), local_edit).unwrap();

        // 専用ワーカーディレクトリが無い間は Check/DryRun で [Manual, Missing]、Apply で mq.toml は保護しつつ dir のみ作成する
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Manual, Kind::Missing]);
        assert_eq!(kinds(&w.run(DRY_RUN)), [Kind::Manual, Kind::Missing]);
        assert!(!w.worker_dir().exists());
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Manual, Kind::Ok]);
        assert!(w.worker_dir().is_dir());
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), local_edit);

        for mode in [CHECK, DRY_RUN, APPLY] {
            let o = w.run(mode);
            assert_eq!(kinds(&o), [Kind::Manual, Kind::Ok], "{mode:?}");
            assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), local_edit);
        }

        assert_eq!(kinds(&w.run(FORCE)), [Kind::Ok, Kind::Ok]);
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), priv_body);
    }

    /// `[mq.worker]` を書いたホストの値。
    fn declared(effort: &str) -> String {
        format!(
            "[mq.worker]\ncli = \"claude\"\nmodel = \"claude-opus-5-6\"\neffort = \"{effort}\"\n"
        )
    }

    /// mq.toml と専用ワーカーディレクトリを揃え、この repo の本物の見本を置いた所。
    fn world_with_sample() -> World {
        let w = World::new();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let sample = std::fs::read_to_string(join_segments(root, HOST_SAMPLE_REL)).unwrap();
        w.t.write(&format!("g/dotfiles/{HOST_SAMPLE_REL}"), &sample);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok, Kind::Ok]);
        w
    }

    #[test]
    fn host_file_follows_the_declaration() {
        let w = world_with_sample();
        let read = || std::fs::read_to_string(w.host_dst()).unwrap();

        // 書いていないホストには、行も足さない
        assert_eq!(w.host_rows("", CHECK), []);
        assert_eq!(w.host_rows("", APPLY), []);
        assert!(!w.host_dst().exists());

        // 書いたら置き、2 回目は同じ
        for mode in [CHECK, DRY_RUN] {
            assert_eq!(
                kinds(&w.host_rows(&declared("high"), mode)),
                [Kind::Missing]
            );
            assert!(!w.host_dst().exists());
        }
        assert_eq!(kinds(&w.host_rows(&declared("high"), APPLY)), [Kind::Ok]);
        assert!(read().contains("cli = \"claude\"") && read().contains("effort = \"high\""));
        assert_eq!(kinds(&w.host_rows(&declared("high"), CHECK)), [Kind::Ok]);

        // 値を変えたら書き換える
        for mode in [CHECK, DRY_RUN] {
            assert_eq!(kinds(&w.host_rows(&declared("low"), mode)), [Kind::Fix]);
        }
        assert_eq!(kinds(&w.host_rows(&declared("low"), APPLY)), [Kind::Ok]);
        assert!(read().contains("effort = \"low\""));

        // 書き方を level に変えても書き換える (前の形の行は残らない)
        let level = "[mq.worker]\ncli = \"agy\"\nlevel = \"L2\"\n";
        assert_eq!(kinds(&w.host_rows(level, CHECK)), [Kind::Fix]);
        assert_eq!(kinds(&w.host_rows(level, APPLY)), [Kind::Ok]);
        assert!(read().ends_with("[release.worker]\ncli = \"agy\"\nlevel = \"L2\"\n"));

        // ホストの値を読めなかった回 (どこにも無い) は、外したとみなさない
        for mode in [CHECK, APPLY] {
            assert_eq!(kinds(&w.run(mode)), [Kind::Ok, Kind::Ok], "{mode:?}");
        }
        assert!(w.host_dst().exists());

        // 外したら、配ったものを消す
        for mode in [CHECK, DRY_RUN] {
            assert_eq!(kinds(&w.host_rows("", mode)), [Kind::Fix]);
            assert!(w.host_dst().exists());
        }
        assert_eq!(kinds(&w.host_rows("", APPLY)), [Kind::Ok]);
        assert!(!w.host_dst().exists());
        assert_eq!(w.host_rows("", CHECK), []);
    }

    #[test]
    fn hand_written_host_file_is_kept() {
        let hand = "schema = 1\n[release.worker]\ncli = \"agy\"\n";
        let backups = |w: &World| -> Vec<String> {
            std::fs::read_dir(w.host_dst().parent().unwrap())
                .unwrap()
                .filter_map(|e| Some(e.ok()?.path()))
                .filter(|p| p.to_string_lossy().contains("mq.host.toml.dotfiles-bak-"))
                .map(|p| std::fs::read_to_string(p).unwrap())
                .collect()
        };

        // 書いていないホスト: --force でも触らず、何も言わない
        let w = world_with_sample();
        std::fs::write(w.host_dst(), hand).unwrap();
        for mode in [CHECK, APPLY, FORCE] {
            assert_eq!(w.host_rows("", mode), [], "{mode:?}");
        }
        assert_eq!(std::fs::read_to_string(w.host_dst()).unwrap(), hand);

        // 書いたホスト: 衝突として残し、--force で退避して書く
        for mode in [CHECK, DRY_RUN, APPLY] {
            assert_eq!(
                kinds(&w.host_rows(&declared("high"), mode)),
                [Kind::Manual],
                "{mode:?}"
            );
        }
        assert_eq!(std::fs::read_to_string(w.host_dst()).unwrap(), hand);
        assert_eq!(
            kinds(&w.host_rows(&declared("high"), DRY_FORCE)),
            [Kind::Fix]
        );
        assert_eq!(kinds(&w.host_rows(&declared("high"), FORCE)), [Kind::Ok]);
        assert_eq!(backups(&w), [hand]);

        // 配った後に手で直し、値を外した: 消さずに知らせ、--force で退避して消す
        let w = world_with_sample();
        assert_eq!(kinds(&w.host_rows(&declared("high"), APPLY)), [Kind::Ok]);
        std::fs::write(w.host_dst(), hand).unwrap();
        for mode in [CHECK, DRY_RUN, APPLY] {
            assert_eq!(kinds(&w.host_rows("", mode)), [Kind::Manual], "{mode:?}");
        }
        assert_eq!(std::fs::read_to_string(w.host_dst()).unwrap(), hand);
        assert_eq!(kinds(&w.host_rows("", FORCE)), [Kind::Ok]);
        assert!(!w.host_dst().exists());
        assert_eq!(backups(&w), [hand]);

        // 配った後に手で消し、値も外した: 記録だけを片付ける
        let w = world_with_sample();
        assert_eq!(kinds(&w.host_rows(&declared("high"), APPLY)), [Kind::Ok]);
        std::fs::remove_file(w.host_dst()).unwrap();
        assert_eq!(w.host_rows("", CHECK), [record_update_outcome()]);
        assert_eq!(w.host_rows("", APPLY), []);
        assert_eq!(w.host_rows("", CHECK), []);
    }

    #[test]
    fn worker_dir_handles_xdg_state_home_and_file_collisions() {
        let w = World::new();
        let xdg_abs = w.t.path().join("custom-state");
        let xdg_str = xdg_abs.to_string_lossy().into_owned();

        // 絶対パスの XDG_STATE_HOME を使う
        assert_eq!(
            kinds(&w.run_with_env(CHECK, &[("XDG_STATE_HOME", &xdg_str)])),
            [Kind::Missing, Kind::Missing]
        );
        assert_eq!(
            kinds(&w.run_with_env(APPLY, &[("XDG_STATE_HOME", &xdg_str)])),
            [Kind::Ok, Kind::Ok]
        );
        assert!(xdg_abs.join("pjp").join("mq").join("worker").is_dir());
        assert!(!w.worker_dir().exists());

        // 相対パスの XDG_STATE_HOME は既定 (~/.local/state/pjp/mq/worker) へフォールバックする
        assert_eq!(
            kinds(&w.run_with_env(CHECK, &[("XDG_STATE_HOME", "relative/state")])),
            [Kind::Ok, Kind::Missing]
        );
        assert_eq!(
            kinds(&w.run_with_env(APPLY, &[("XDG_STATE_HOME", "relative/state")])),
            [Kind::Ok, Kind::Ok]
        );
        assert!(w.worker_dir().is_dir());

        // 置き先が通常ファイルのときは壊さず Failed
        let w2 = World::new();
        std::fs::create_dir_all(w2.worker_dir().parent().unwrap()).unwrap();
        std::fs::write(w2.worker_dir(), "keep me").unwrap();
        for mode in [CHECK, DRY_RUN, APPLY] {
            let o = w2.run(mode);
            assert_eq!(o.last().unwrap().kind, Kind::Failed, "{mode:?}");
            assert_eq!(std::fs::read_to_string(w2.worker_dir()).unwrap(), "keep me");
        }

        // 親パスが通常ファイルのときも壊さず Failed
        let w3 = World::new();
        let mq_parent = w3.worker_dir().parent().unwrap().to_path_buf();
        std::fs::create_dir_all(mq_parent.parent().unwrap()).unwrap();
        std::fs::write(&mq_parent, "parent file").unwrap();
        for mode in [CHECK, DRY_RUN, APPLY] {
            let o = w3.run(mode);
            assert_eq!(o.last().unwrap().kind, Kind::Failed, "{mode:?}");
            assert_eq!(std::fs::read_to_string(&mq_parent).unwrap(), "parent file");
        }
    }

    #[test]
    fn formats_worker_dir_paths_without_verbatim_prefix() {
        let win_home = Path::new(r"C:\Users\alice");
        let default_win = resolve_mq_worker_dir(win_home, None);
        assert_eq!(
            format_native_path(&default_win),
            r"C:\Users\alice\.local\state\pjp\mq\worker"
        );
        assert_eq!(
            format_claude_project_key(&default_win),
            "C:/Users/alice/.local/state/pjp/mq/worker"
        );

        let verbatim = resolve_mq_worker_dir(win_home, Some(r"\\?\C:\State\"));
        assert_eq!(format_native_path(&verbatim), r"C:\State\pjp\mq\worker");
        assert_eq!(
            format_claude_project_key(&verbatim),
            "C:/State/pjp/mq/worker"
        );

        let slash_xdg = resolve_mq_worker_dir(win_home, Some("C:/Custom/State/"));
        assert_eq!(
            format_native_path(&slash_xdg),
            r"C:\Custom\State\pjp\mq\worker"
        );
        assert_eq!(
            format_claude_project_key(&slash_xdg),
            "C:/Custom/State/pjp/mq/worker"
        );

        let rel_fallback = resolve_mq_worker_dir(win_home, Some("relative/state"));
        assert_eq!(
            format_native_path(&rel_fallback),
            r"C:\Users\alice\.local\state\pjp\mq\worker"
        );

        let unc = resolve_mq_worker_dir(win_home, Some(r"\\?\UNC\srv\share\state"));
        assert_eq!(format_native_path(&unc), r"\\srv\share\state\pjp\mq\worker");
        assert_eq!(
            format_claude_project_key(&unc),
            "//srv/share/state/pjp/mq/worker"
        );
    }

    #[test]
    fn step_info_two_phase_contract_and_repo_template_exists() {
        let i = MqConfigStep.info();
        assert_eq!((i.id, i.order, i.gate), ("mq-config", 60, Gate::Always));
        assert!(i.ported && !i.title.is_empty());
        assert_eq!(MqConfigStep.apply_after_steps(), ["bootstrap"]);

        let t = TempDir::new("mq-config-contract");
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let ctx = Ctx {
            repo: t.path().to_path_buf(),
            roots: Roots::from_home(t.path()),
            state_dir: t.path().to_path_buf(),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        let ok = [Outcome::new(Kind::Ok, "ok")];
        let manual = [Outcome::new(Kind::Manual, "conflict")];
        let rec = [Outcome::new(Kind::Ok, "ok"), record_update_outcome()];
        let fix = [Outcome::new(Kind::Fix, "fix")];
        assert_eq!(
            MqConfigStep.apply_decision(&ctx, false, &ok),
            ApplyDecision::Skip
        );
        assert_eq!(
            MqConfigStep.apply_decision(&ctx, false, &manual),
            ApplyDecision::Skip
        );
        assert_eq!(
            MqConfigStep.apply_decision(&ctx, false, &rec),
            ApplyDecision::Run
        );
        assert_eq!(
            MqConfigStep.apply_decision(&ctx, false, &fix),
            ApplyDecision::Run
        );
        assert_eq!(
            MqConfigStep.apply_decision(&ctx, true, &ok),
            ApplyDecision::Run
        );

        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let text = std::fs::read_to_string(join_segments(root, TEMPLATE_REL)).unwrap();
        assert!(!text.trim().is_empty());
    }
}
