//! claude-mq-trust (order 60): Windows の Claude Code の既存 `.claude.json`
//! (`%USERPROFILE%\.claude.json` および全アカウント `%USERPROFILE%\.claude-<名前>\.claude.json`) に、
//! `pjp mq` 専用ワーカーディレクトリ (`C:/Users/<user>/.local/state/pjp/mq/worker`、`XDG_STATE_HOME` が絶対パスならその下) の
//! `projects["<path>"].hasTrustDialogAccepted = true` を事前追記する。
//! Linux の `nix/scripts/bootstrap-claude-mq-trust.sh` に当たる。
//!
//! - 対象は**既に存在する通常ファイルのみ** (未ログインアカウント用に新規ファイルを作らない)
//! - 既存のトップレベルキー・他プロジェクト (大文字小文字違いの重複キーを含む)・対象プロジェクト内の他フィールドと順序を `ojson` で完全保持する
//! - 既に `hasTrustDialogAccepted == true` なら書き換えない (冪等)
//! - `crate::onboarding` と同じく、同じ dir の一時ファイル (`write_temp_beside`) に書いてから直前再読込チェック付きで原子的に入れ替える
//!   (並行書き込みを検知したら最大 [`ATTEMPTS`] 回リトライ)。symlink・非ファイル・JSON 破損・スキーマ異常・リトライ超過時は壊さずに安全にスキップする
//! - `Check` / `DryRun` では一切書き込まない

use super::claude_accounts;
use super::mq_config::mq_worker_dir_claude_key;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::fsutil;
use crate::ojson::OValue;
use crate::report::Kind;
use std::path::{Path, PathBuf};

pub const ID: &str = "claude-mq-trust";
/// 入れ替える直前に元が変わっていたとき、初めから読み直す回数 (尽きたら触らない)
pub const ATTEMPTS: usize = 3;
const PROJECTS_KEY: &str = "projects";
const TRUST_KEY: &str = "hasTrustDialogAccepted";

/// 1 ファイルに対する処理結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileResult {
    /// ファイルが存在しない (新規作成しない)
    Absent,
    /// 既に `projects[key].hasTrustDialogAccepted == true` (無変更)
    Done,
    /// `Check` / `DryRun`: 追記・更新が必要
    NeedsUpdate,
    /// `Apply`: 原子的に更新した
    Updated,
    /// 壊さずにスキップした (理由)
    Skipped(String),
}

fn parse_object(bytes: &[u8]) -> Option<OValue> {
    let text = std::str::from_utf8(bytes).ok()?;
    match OValue::parse(text) {
        Ok(v @ OValue::Object(_)) => Some(v),
        _ => None,
    }
}

enum MergeState {
    Done,
    NeedsUpdate,
    Invalid(String),
}

fn inspect_and_merge(
    value: &mut OValue,
    project_key: &str,
    shown: &str,
    apply_mutation: bool,
) -> MergeState {
    match value.get_mut(PROJECTS_KEY) {
        None => {
            if !apply_mutation {
                return MergeState::NeedsUpdate;
            }
            value.set(
                PROJECTS_KEY,
                OValue::Object(vec![(
                    project_key.to_string(),
                    OValue::Object(vec![(TRUST_KEY.to_string(), OValue::Bool(true))]),
                )]),
            );
            MergeState::NeedsUpdate
        }
        Some(OValue::Object(entries)) => {
            if let Some((_, entry)) = entries.iter_mut().find(|(k, _)| k == project_key) {
                match entry {
                    OValue::Object(_) => {
                        if entry.get(TRUST_KEY) == Some(&OValue::Bool(true)) {
                            return MergeState::Done;
                        }
                        if apply_mutation {
                            entry.set(TRUST_KEY, OValue::Bool(true));
                        }
                        MergeState::NeedsUpdate
                    }
                    _ => MergeState::Invalid(format!(
                        "{shown} の {PROJECTS_KEY}[\"{project_key}\"] が object でない"
                    )),
                }
            } else {
                if apply_mutation {
                    entries.push((
                        project_key.to_string(),
                        OValue::Object(vec![(TRUST_KEY.to_string(), OValue::Bool(true))]),
                    ));
                }
                MergeState::NeedsUpdate
            }
        }
        Some(_) => MergeState::Invalid(format!("{shown} の {PROJECTS_KEY} が object でない")),
    }
}

/// 既存の通常ファイル `file` に対して `projects[project_key].hasTrustDialogAccepted = true` を確認または追記する。
/// `before_swap` は `Apply` で一時ファイルを入れ替える直前に呼ぶ (並行書き込み試験用)。
pub fn trust_file_with(
    file: &Path,
    project_key: &str,
    mode: Mode,
    before_swap: &mut dyn FnMut(),
) -> FileResult {
    let shown = file.display().to_string();
    for _ in 0..ATTEMPTS {
        let meta = match std::fs::symlink_metadata(file) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return FileResult::Absent,
            Err(e) => return FileResult::Skipped(format!("{shown} を読めない ({e})")),
        };
        if meta.file_type().is_symlink() {
            return FileResult::Skipped(format!("{shown} がリンクになっている"));
        }
        if !meta.is_file() {
            return FileResult::Skipped(format!("{shown} がファイルでない"));
        }
        let before = match std::fs::read(file) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return FileResult::Absent,
            Err(e) => return FileResult::Skipped(format!("{shown} を読めない ({e})")),
        };
        let Some(mut value) = parse_object(&before) else {
            if std::fs::read(file).ok().as_deref() != Some(before.as_slice()) {
                continue;
            }
            return FileResult::Skipped(format!("{shown} が JSON の object として読めない"));
        };
        match inspect_and_merge(&mut value, project_key, &shown, mode.writes()) {
            MergeState::Done => return FileResult::Done,
            MergeState::Invalid(msg) => {
                if std::fs::read(file).ok().as_deref() != Some(before.as_slice()) {
                    continue;
                }
                return FileResult::Skipped(msg);
            }
            MergeState::NeedsUpdate => {
                if !mode.writes() {
                    return FileResult::NeedsUpdate;
                }
            }
        }

        let tmp = match fsutil::write_temp_beside(file, value.to_pretty().as_bytes()) {
            Ok(t) => t,
            Err(e) => return FileResult::Skipped(format!("{shown} に書けない ({e})")),
        };
        before_swap();
        // 入れ替える直前に元を読み直す。変わっていれば (ほかの会話が書いた) 入れ替えずに初めから読み直す
        if std::fs::read(file).ok().as_deref() != Some(before.as_slice()) {
            let _ = std::fs::remove_file(&tmp);
            if std::fs::symlink_metadata(file)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                return FileResult::Absent;
            }
            continue;
        }
        return match std::fs::rename(&tmp, file) {
            Ok(()) => FileResult::Updated,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                FileResult::Skipped(format!("{shown} に書けない ({e})"))
            }
        };
    }
    FileResult::Skipped(format!("{shown} が書き換わり続けている"))
}

/// 対象となる `.claude.json` 候補の一覧 (`~/.claude.json` + 各アカウント `~/.claude-<名前>/.claude.json`) と、
/// 登録一覧 (`accounts.json`) の読み込みエラーがあればその文を返す。
pub fn target_files(home: &Path) -> (Vec<PathBuf>, Option<String>) {
    let (names, reg_err) = claude_accounts::account_names(home);
    let mut files = Vec::with_capacity(1 + names.len());
    files.push(home.join(".claude.json"));
    for name in names {
        files.push(home.join(format!(".claude-{name}")).join(".claude.json"));
    }
    (files, reg_err)
}

pub struct ClaudeMqTrust;

impl Step for ClaudeMqTrust {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 60,
            title: "Claude Code の既存 .claude.json に pjp mq 専用ワーカーディレクトリの事前 trust を追記する",
            gate: Gate::Tool("windowsClaudeCode"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let project_key = mq_worker_dir_claude_key(ctx);
        let (files, reg_err) = target_files(&ctx.roots.user_profile);
        let prefix = match mode {
            Mode::DryRun { .. } => "[dry-run] ",
            Mode::Check | Mode::Apply { .. } => "",
        };

        let (mut done, mut needs_update, mut updated, mut absent) =
            (0usize, 0usize, 0usize, 0usize);
        let mut skipped = Vec::new();

        for file in &files {
            match trust_file_with(file, &project_key, mode, &mut || {}) {
                FileResult::Absent => {
                    absent += 1;
                }
                FileResult::Done => {
                    done += 1;
                    ctx.say(format!("登録済みです: {}", file.display()));
                }
                FileResult::NeedsUpdate => {
                    needs_update += 1;
                    ctx.say(format!(
                        "{prefix}追記します: {} (projects[\"{project_key}\"].{TRUST_KEY} = true)",
                        file.display()
                    ));
                }
                FileResult::Updated => {
                    updated += 1;
                    ctx.say(format!(
                        "追記しました: {} (projects[\"{project_key}\"].{TRUST_KEY} = true)",
                        file.display()
                    ));
                }
                FileResult::Skipped(why) => {
                    ctx.say(format!("!! 飛ばします: {why}"));
                    skipped.push(why);
                }
            }
        }

        let mut out = Vec::new();
        if needs_update > 0 {
            out.push(Outcome::new(
                Kind::Fix,
                format!(
                    "{prefix}.claude.json {needs_update} 件に pjp mq 専用ワーカーの trust を追記する (登録済み {done}・未作成 {absent})"
                ),
            ));
        } else if updated > 0 {
            out.push(Outcome::new(
                Kind::Ok,
                format!(
                    ".claude.json {updated} 件に pjp mq 専用ワーカーの trust を追記した (登録済み {done}・未作成 {absent})"
                ),
            ));
        } else if done > 0 {
            out.push(Outcome::new(
                Kind::Ok,
                format!("pjp mq 専用ワーカーの trust は登録済み ({done} 件・未作成 {absent})"),
            ));
        } else if skipped.is_empty() {
            out.push(Outcome::new(
                Kind::Ok,
                "対象の .claude.json はまだ無い (初回ログイン後に反映される)",
            ));
        }

        if !skipped.is_empty() {
            let mut o = Outcome::new(
                Kind::Manual,
                format!(
                    ".claude.json {} 件は安全のためスキップした (リンク・非ファイル・JSON 異常・並行更新) → ※ を確認する",
                    skipped.len()
                ),
            );
            for s in skipped {
                o = o.note(s);
            }
            out.push(o);
        }

        if let Some(e) = reg_err {
            ctx.say(format!("!! {e}"));
            out.push(
                Outcome::new(
                    Kind::Manual,
                    "claude-account の登録の一覧が読めないので、足したアカウントは飛ばした (~/.claude.json は処理した) → ※ を見て直す",
                )
                .note(e),
            );
        }

        out
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 既存の通常ファイル `~/.claude.json` および全アカウント (`DEFAULT_ACCOUNTS` + `accounts.json` 登録分) の `~/.claude-<名前>/.claude.json` だけに
    //!   `projects["<path>"].hasTrustDialogAccepted = true` を追記し、未存在のファイルは新規作成しない
    //! - 既存トップレベルキー・他プロジェクト (大文字小文字違いの重複キーを含む)・対象プロジェクト内の他フィールドと順序を `ojson` で完全保持する
    //! - 既に `hasTrustDialogAccepted == true` なら書き換えず冪等 (`Check` は `Ok`、`Apply` も無変更)
    //! - `Check` / `DryRun` は一切書き込まない
    //! - 入れ替え直前の並行書き込みを検知して最大 3 回リトライしてマージし、3 回連続競合・削除レース・symlink・ディレクトリ・壊れた JSON・非 object の `projects` / エントリは壊さずにスキップ (`Manual`) する
    //! - `accounts.json` が壊れていても `~/.claude.json` は処理し、登録一覧のエラーを `Manual` で知らせる
    //! - `XDG_STATE_HOME` が絶対パスならそちら、相対パスなら既定 (`~/.local/state/pjp/mq/worker`) を使う

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};

    fn run_step(t: &TempDir, mode: Mode, envs: &[(&str, &str)]) -> Vec<Outcome> {
        let mut sys = FakeSys::new(|_| unreachable!());
        for &(k, v) in envs {
            sys = sys.with_env(k, v);
        }
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        ClaudeMqTrust.run(&mut ctx, mode)
    }

    fn kinds(o: &[Outcome]) -> Vec<Kind> {
        o.iter().map(|x| x.kind).collect()
    }

    fn worker_key(home: &Path) -> String {
        super::super::mq_config::format_claude_project_key(&home.join(".local/state/pjp/mq/worker"))
    }

    #[test]
    fn skips_absent_files_and_updates_existing_accounts_preserving_order_and_case_variants() {
        let t = TempDir::new("claude-mq-trust");
        let home = t.path().join("home");
        let key = worker_key(&home);

        // 1. 何も無いときは Ok、ファイルは作らない
        assert_eq!(kinds(&run_step(&t, Mode::Check, &[])), [Kind::Ok]);
        assert_eq!(
            kinds(&run_step(&t, Mode::Apply { force: false }, &[])),
            [Kind::Ok]
        );
        assert!(!home.join(".claude.json").exists());
        assert!(!home.join(".claude-personal/.claude.json").exists());
        assert!(!home.join(".claude-work/.claude.json").exists());

        // 2. ~/.claude.json・登録アカウント (personal・extra) のみ存在し、work は未ログインで不在
        t.write(
            "home/.config/claude-accounts/accounts.json",
            "{\"version\":1,\"accounts\":{\"extra\":{\"mode\":\"token\"},\"personal\":{\"mode\":\"subscription\"},\"work\":{\"mode\":\"subscription\"}}}\n",
        );
        let bare_before = format!(
            "{{\n  \"zTop\": 1,\n  \"projects\": {{\n    \"C:/Users/alice/repo\": {{\n      \"hasTrustDialogAccepted\": true\n    }},\n    \"c:/Users/alice/repo\": {{\n      \"hasTrustDialogAccepted\": false\n    }},\n    \"{key}\": {{\n      \"allowedTools\": [\"Read\"],\n      \"hasTrustDialogAccepted\": false,\n      \"lastCost\": 0.5\n    }}\n  }},\n  \"aTop\": \"keep\"\n}}\n"
        );
        let bare = t.write("home/.claude.json", &bare_before);
        let personal = t.write(
            "home/.claude-personal/.claude.json",
            "{\"hasCompletedOnboarding\": true}\n",
        );
        let extra = t.write(
            "home/.claude-extra/.claude.json",
            &format!("{{\"projects\": {{\"{key}\": {{\"hasTrustDialogAccepted\": true}}}}}}\n"),
        );

        // Check / DryRun は書き込まない
        assert_eq!(kinds(&run_step(&t, Mode::Check, &[])), [Kind::Fix]);
        assert_eq!(
            kinds(&run_step(&t, Mode::DryRun { force: false }, &[])),
            [Kind::Fix]
        );
        assert_eq!(std::fs::read_to_string(&bare).unwrap(), bare_before);
        assert_eq!(
            std::fs::read_to_string(&personal).unwrap(),
            "{\"hasCompletedOnboarding\": true}\n"
        );

        // Apply で bare と personal を更新し、work は作らず、extra は無変更
        assert_eq!(
            kinds(&run_step(&t, Mode::Apply { force: false }, &[])),
            [Kind::Ok]
        );
        assert!(!home.join(".claude-work/.claude.json").exists());

        let bare_after = std::fs::read_to_string(&bare).unwrap();
        assert!(bare_after.find("\"zTop\"").unwrap() < bare_after.find("\"projects\"").unwrap());
        assert!(bare_after.find("\"projects\"").unwrap() < bare_after.find("\"aTop\"").unwrap());
        assert!(
            bare_after.find("\"C:/Users/alice/repo\"").unwrap()
                < bare_after.find("\"c:/Users/alice/repo\"").unwrap()
        );
        assert!(
            bare_after.find("\"allowedTools\"").unwrap()
                < bare_after
                    .find("\"hasTrustDialogAccepted\": true,\n      \"lastCost\"")
                    .unwrap()
        );
        let parsed_bare: serde_json::Value = serde_json::from_str(&bare_after).unwrap();
        assert_eq!(
            parsed_bare["projects"]["C:/Users/alice/repo"]["hasTrustDialogAccepted"],
            serde_json::json!(true)
        );
        assert_eq!(
            parsed_bare["projects"]["c:/Users/alice/repo"]["hasTrustDialogAccepted"],
            serde_json::json!(false)
        );
        assert_eq!(
            parsed_bare["projects"][&key]["allowedTools"],
            serde_json::json!(["Read"])
        );
        assert_eq!(
            parsed_bare["projects"][&key]["hasTrustDialogAccepted"],
            serde_json::json!(true)
        );
        assert_eq!(
            parsed_bare["projects"][&key]["lastCost"],
            serde_json::json!(0.5)
        );

        let parsed_personal: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&personal).unwrap()).unwrap();
        assert_eq!(
            parsed_personal["hasCompletedOnboarding"],
            serde_json::json!(true)
        );
        assert_eq!(
            parsed_personal["projects"][&key]["hasTrustDialogAccepted"],
            serde_json::json!(true)
        );

        // extra は元々 true だったのでそのまま (整形すら書き換えない)
        assert_eq!(
            std::fs::read_to_string(&extra).unwrap(),
            format!("{{\"projects\": {{\"{key}\": {{\"hasTrustDialogAccepted\": true}}}}}}\n")
        );

        // 2 回目の Check は Ok (冪等)
        assert_eq!(kinds(&run_step(&t, Mode::Check, &[])), [Kind::Ok]);
    }

    #[test]
    fn concurrent_write_retries_deletion_race_and_exhaustion() {
        let t = TempDir::new("claude-mq-trust-race");
        let file = t.write("cfg/.claude.json", "{\"userID\":\"u1\"}");
        let key = "C:/Users/alice/.local/state/pjp/mq/worker";

        // 1. 1 回目の入れ替え直前に他プロセスが書き換えたら再読込して両方残す
        let mut calls = 0;
        let got = trust_file_with(&file, key, Mode::Apply { force: false }, &mut || {
            calls += 1;
            if calls == 1 {
                std::fs::write(&file, "{\"userID\":\"u1\",\"numStartups\":3}").unwrap();
            }
        });
        assert_eq!(got, FileResult::Updated);
        assert_eq!(calls, 2);
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(parsed["numStartups"], serde_json::json!(3));
        assert_eq!(
            parsed["projects"][key]["hasTrustDialogAccepted"],
            serde_json::json!(true)
        );

        // 2. 入れ替え直前に消えたら新規作成せず Absent
        let file_del = t.write("cfg-del/.claude.json", "{\"userID\":\"u2\"}");
        let got_del = trust_file_with(&file_del, key, Mode::Apply { force: false }, &mut || {
            let _ = std::fs::remove_file(&file_del);
        });
        assert_eq!(got_del, FileResult::Absent);
        assert!(!file_del.exists());

        // 3. ATTEMPTS 回連続競合したら諦めて Skipped (他プロセスの中身を壊さない)
        let file_busy = t.write("cfg-busy/.claude.json", "{\"n\":0}");
        let mut busy_calls = 0;
        let got_busy = trust_file_with(&file_busy, key, Mode::Apply { force: false }, &mut || {
            busy_calls += 1;
            std::fs::write(&file_busy, format!("{{\"n\":{busy_calls}}}")).unwrap();
        });
        match got_busy {
            FileResult::Skipped(msg) => assert!(msg.contains("書き換わり続けている"), "{msg}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(busy_calls, ATTEMPTS);
        assert_eq!(
            std::fs::read_to_string(&file_busy).unwrap(),
            format!("{{\"n\":{ATTEMPTS}}}")
        );
    }

    #[test]
    fn safely_skips_symlinks_dirs_broken_json_and_bad_registry() {
        let t = TempDir::new("claude-mq-trust-safe");
        let home = t.path().join("home");
        let key = worker_key(&home);

        // 壊れた accounts.json があっても ~/.claude.json は処理する (登録アカウントの異常ファイルは読めないため Manual は 1 件)
        t.write("home/.config/claude-accounts/accounts.json", "{broken");
        let bare = t.write("home/.claude.json", "{\"ok\":1}\n");

        let check = run_step(&t, Mode::Check, &[]);
        assert_eq!(kinds(&check), [Kind::Fix, Kind::Manual]);

        let applied = run_step(&t, Mode::Apply { force: false }, &[]);
        assert_eq!(kinds(&applied), [Kind::Ok, Kind::Manual]);
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&bare).unwrap()).unwrap();
        assert_eq!(
            parsed["projects"][&key]["hasTrustDialogAccepted"],
            serde_json::json!(true)
        );

        // 登録済みアカウントの壊れた JSON・ディレクトリ (非ファイル) は壊さずにスキップする
        t.write(
            "home/.config/claude-accounts/accounts.json",
            "{\"version\":1,\"accounts\":{\"personal\":{\"mode\":\"subscription\"},\"work\":{\"mode\":\"subscription\"}}}\n",
        );
        let personal = t.write("home/.claude-personal/.claude.json", "not json");
        let work_dir = home.join(".claude-work/.claude.json");
        std::fs::create_dir_all(&work_dir).unwrap();

        let check2 = run_step(&t, Mode::Check, &[]);
        assert_eq!(kinds(&check2), [Kind::Ok, Kind::Manual]);
        let applied2 = run_step(&t, Mode::Apply { force: false }, &[]);
        assert_eq!(kinds(&applied2), [Kind::Ok, Kind::Manual]);
        assert_eq!(std::fs::read_to_string(&personal).unwrap(), "not json");
        assert!(work_dir.is_dir());

        // projects や projects[key] が object 以外ならスキップ
        for bad in [
            "{\"projects\":[]}",
            "{\"projects\":null}",
            &format!("{{\"projects\":{{\"{key}\":\"bad\"}}}}"),
        ] {
            let f = t.write("bad-schema/.claude.json", bad);
            match trust_file_with(&f, &key, Mode::Apply { force: false }, &mut || {}) {
                FileResult::Skipped(_) => {}
                other => panic!("{bad}: {other:?}"),
            }
            assert_eq!(std::fs::read_to_string(&f).unwrap(), bad);
        }

        // symlink は触らずスキップ
        let target = t.write("link/real.json", "{\"a\":1}");
        let link = t.path().join("link/.claude.json");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, &link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&target, &link);
        if made.is_ok() {
            match trust_file_with(&link, &key, Mode::Apply { force: false }, &mut || {}) {
                FileResult::Skipped(msg) => assert!(msg.contains("リンク"), "{msg}"),
                other => panic!("{other:?}"),
            }
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "{\"a\":1}");
        }
    }

    #[test]
    fn uses_xdg_state_home_or_falls_back_when_relative() {
        let t = TempDir::new("claude-mq-trust-xdg");
        let bare = t.write("home/.claude.json", "{}\n");
        let xdg = t.path().join("custom-state");
        let xdg_s = xdg.to_string_lossy().into_owned();
        let want_xdg =
            super::super::mq_config::format_claude_project_key(&xdg.join("pjp/mq/worker"));

        assert_eq!(
            kinds(&run_step(
                &t,
                Mode::Apply { force: false },
                &[("XDG_STATE_HOME", &xdg_s)]
            )),
            [Kind::Ok]
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&bare).unwrap()).unwrap();
        assert_eq!(
            parsed["projects"][&want_xdg]["hasTrustDialogAccepted"],
            serde_json::json!(true)
        );

        // 相対パスは既定へフォールバックして追記 (既存の XDG エントリは保持)
        let want_def = worker_key(&t.path().join("home"));
        assert_eq!(
            kinds(&run_step(
                &t,
                Mode::Apply { force: false },
                &[("XDG_STATE_HOME", "relative/state")]
            )),
            [Kind::Ok]
        );
        let parsed2: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&bare).unwrap()).unwrap();
        assert_eq!(
            parsed2["projects"][&want_xdg]["hasTrustDialogAccepted"],
            serde_json::json!(true)
        );
        assert_eq!(
            parsed2["projects"][&want_def]["hasTrustDialogAccepted"],
            serde_json::json!(true)
        );
    }

    #[test]
    fn step_info_and_gate() {
        let i = ClaudeMqTrust.info();
        assert_eq!(
            (i.id, i.order, i.gate),
            ("claude-mq-trust", 60, Gate::Tool("windowsClaudeCode"))
        );
        assert!(i.ported && !i.title.is_empty());
    }
}
