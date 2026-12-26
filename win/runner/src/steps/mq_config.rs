//! mq-config (order 60): `pjp mq` の手元設定を `%USERPROFILE%\.config\pjp\mq.toml` (`XDG_CONFIG_HOME` があればその下) へ配る。
//! Linux は `nix/scripts/bootstrap-mq-config.sh`。
//!
//! - `dotfiles-private` の clone (`Ctx::sibling("dotfiles-private")`) に `pjp/mq.toml` (通常のファイル) があるホストでは、それを正本として配る。
//!   前に置いた既定テンプレート (手書き変更の無いもの) が置き先にあれば、衝突にせず正本へ切り替える。手書き変更があれば衝突 (`Manual`) とし、
//!   diff と取り込み方・`--force` を案内する (`--force` は `<名前>.dotfiles-bak-<日時>` に退避して上書き)
//! - `dotfiles-private` にアクセスできない (clone または `pjp/mq.toml` が無い) ホストでは、この repo 同梱の既定テンプレート (`TEMPLATE_REL`) を
//!   初期配置する。置いた後にそのホスト向けに手で書き換えたファイル (および前に private から配ったファイル) は上書きせず維持し (`Ok`)、
//!   未編集のまま既定テンプレート側だけ更新されたときは追従する (`--force` は退避して既定テンプレートに戻す)
//! - 記録は `%LOCALAPPDATA%\dotfiles\state\mq-config.deployed.json` (`Records`: `mq.toml` の SHA-256 と `source` = `private` | `template`)

use super::deploy::{self, Action, Problem};
use super::{
    ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, record_update_outcome, skip_if_no_action,
};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::record::Records;
use crate::report::Kind;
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
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-mq-config.sh:mq-config-sync)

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

impl Step for MqConfigStep {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            // Linux の bootstrap-mq-config.sh と同じ数。dotfiles-private を取る bootstrap (5) の後
            order: 60,
            title: "pjp mq の手元設定 (dotfiles-private の pjp/mq.toml、無ければ既定テンプレート) を ~/.config/pjp/mq.toml へ配る",
            // private にアクセスできないホストでも既定テンプレートを配置するため、いつも流す
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        sync(ctx, mode)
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
    //! - 2 フェーズ apply: `Ok` と `Manual` は飛ばし、記録更新 (`Info`)・`Missing`・`Fix`・`--force` は流す。`bootstrap` の後に確かめ直す
    //! - `TEMPLATE_REL` の既定テンプレートがこの repo に実在して空でない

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

        fn write_private(&self, body: &str) {
            self.t
                .write(&format!("g/dotfiles-private/{PRIVATE_REL}"), body);
        }

        fn run(&self, mode: Mode) -> Vec<Outcome> {
            let sys = FakeSys::new(|_| crate::process::RunResult {
                exit: crate::process::Exit::Code(1),
                output: vec!["-old".to_string(), "+new".to_string()],
            })
            .with_program("git", "/usr/bin/git");
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: self.t.path().join("g").join("dotfiles"),
                roots: Roots::from_home(&self.t.path().join("home")),
                state_dir: self.t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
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

        // 1. private 不在時は既定テンプレートを置く
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Missing]);
        assert_eq!(kinds(&w.run(DRY_RUN)), [Kind::Missing]);
        assert!(!w.dst().exists());

        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok]);
        assert_eq!(
            std::fs::read_to_string(w.dst()).unwrap(),
            "schema = 1\n[worker]\nidle_seconds = 600\n"
        );
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Ok]);

        // 2. 未編集のままテンプレートが更新されたら追従する
        w.t.write(
            &format!("g/dotfiles/{TEMPLATE_REL}"),
            "schema = 1\n[worker]\nidle_seconds = 600\n# v2\n",
        );
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Fix]);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok]);
        assert!(std::fs::read_to_string(w.dst()).unwrap().contains("# v2"));

        // 3. 後から dotfiles-private/pjp/mq.toml が現れたら衝突せず自動で正本に切り替わる
        let priv_body = "schema = 1\n[[defaults]]\nmatch = [\"example-user/*\"]\n";
        w.write_private(priv_body);
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Fix]);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok]);
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), priv_body);
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Ok]);

        // 4. 一時的に dotfiles-private が見えなくなっても、既に配られた private 設定をテンプレートで潰さない
        std::fs::remove_file(
            w.t.path()
                .join("g")
                .join("dotfiles-private")
                .join("pjp")
                .join("mq.toml"),
        )
        .unwrap();
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Ok]);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok]);
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), priv_body);
    }

    #[test]
    fn non_private_keeps_local_edits_unless_forced() {
        let w = World::new();
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok]);

        let custom = "schema = 1\n[[defaults]]\nmatch = [\"example-org/app\"]\n";
        std::fs::write(w.dst(), custom).unwrap();
        assert_eq!(kinds(&w.run(CHECK)), [Kind::Ok]);
        assert_eq!(kinds(&w.run(APPLY)), [Kind::Ok]);
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), custom);

        // --force で退避して既定テンプレートに戻す
        assert_eq!(kinds(&w.run(DRY_FORCE)), [Kind::Fix]);
        assert_eq!(kinds(&w.run(FORCE)), [Kind::Ok]);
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

        for mode in [CHECK, DRY_RUN, APPLY] {
            let o = w.run(mode);
            assert_eq!(kinds(&o), [Kind::Manual], "{mode:?}");
            assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), local_edit);
        }

        assert_eq!(kinds(&w.run(FORCE)), [Kind::Ok]);
        assert_eq!(std::fs::read_to_string(w.dst()).unwrap(), priv_body);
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
