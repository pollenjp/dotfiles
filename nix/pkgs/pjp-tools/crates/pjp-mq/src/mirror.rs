//! PR ラベルによる承認ミラーリング (`[mirror]`): ラベル規約・セキュリティ検証・GitHub ラベルの付与/削除。
//!
//! 外部 crate は使わず、GitHub への書き込み・削除はすべて `gh` CLI ([`Runner`]) 経由で行う。
//! 検証を通らないラベル (未許可ユーザー・bot・付与後の push / force push・TTL 超過・`LABELED_EVENT` 欠如) は
//! 承認として完全に無視し、監査ログに理由つきで警告を残す。

use std::time::Duration;

use pjp_core::process::Cmd;
use pjp_core::time::Timestamp;
use pjp_hc_child::hc::{Runner, first_line};

use crate::model::{CallerInfo, MqConfig, ReleaseMode, RepoKey, short};
use crate::observe::{LabeledEventObs, MirrorTimeline, clean};

/// `gh pr edit` / `gh label create` を待つ長さ。
const LABEL_TIMEOUT: Duration = Duration::from_secs(30);

/// 合成承認 (`mirror` 由来) の `intent_id` 接頭辞。
pub const MIRROR_INTENT_PREFIX: &str = "mirror:";

/// 合成承認由来の `intent_id` か。
pub fn is_mirror_intent_id(id: &str) -> bool {
    id.starts_with(MIRROR_INTENT_PREFIX)
}

/// 合成 merge 承認の決定的な ID。
pub fn mirror_merge_intent_id(pr: u64, head: &str) -> String {
    format!("{MIRROR_INTENT_PREFIX}merge:{pr}:{}", short(head))
}

/// 合成 release 承認の決定的な ID。
pub fn mirror_release_intent_id(mode: ReleaseMode, pr: u64) -> String {
    format!("{MIRROR_INTENT_PREFIX}release:{}:{pr}", mode.name())
}

/// 合成承認用の [`CallerInfo`] (どのローカル端末にも一致せず、番の送信対象にならない)。
pub fn mirror_caller(actor: &str) -> CallerInfo {
    CallerInfo {
        via: format!("mirror:{}", clean(actor, 40)),
        ..CallerInfo::default()
    }
}

/// ミラー対象ラベルの種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MirrorKind {
    Merge,
    ReleaseTrain,
    ReleaseNow,
}

impl MirrorKind {
    pub const ALL: [MirrorKind; 3] = [
        MirrorKind::Merge,
        MirrorKind::ReleaseTrain,
        MirrorKind::ReleaseNow,
    ];

    pub fn suffix(self) -> &'static str {
        match self {
            MirrorKind::Merge => "merge",
            MirrorKind::ReleaseTrain => "release-train",
            MirrorKind::ReleaseNow => "release-now",
        }
    }

    pub fn label_name(self, prefix: &str) -> String {
        format!("{prefix}{}", self.suffix())
    }

    pub fn from_label(prefix: &str, name: &str) -> Option<Self> {
        let rest = name.strip_prefix(prefix)?;
        Self::ALL.into_iter().find(|k| k.suffix() == rest)
    }

    pub fn color(self) -> &'static str {
        match self {
            MirrorKind::Merge => "0e8a16",
            MirrorKind::ReleaseTrain => "1d76db",
            MirrorKind::ReleaseNow => "d93f0b",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            MirrorKind::Merge => "pjp mq merge approval mirror",
            MirrorKind::ReleaseTrain => "pjp mq release train approval mirror",
            MirrorKind::ReleaseNow => "pjp mq immediate release approval mirror",
        }
    }
}

/// ラベル名がミラー接頭辞 (`<prefix>*`) に該当するか。
pub fn is_prefixed_label(prefix: &str, name: &str) -> bool {
    !prefix.is_empty() && name.starts_with(prefix)
}

/// セキュリティ検証を通過したミラーラベル承認 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedMirrorLabel {
    pub pr: u64,
    pub kind: MirrorKind,
    pub label: String,
    pub actor: String,
    pub labeled_at: Timestamp,
    pub expires_at: Timestamp,
    pub head_oid: String,
}

/// ミラーラベル検証不合格の理由種別 (dedup キーとクリーンアップ可否の判定に使う)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RejectCode {
    MissingEvent,
    MissingActor,
    NonUserActor,
    MissingViewer,
    UnauthorizedActor,
    ForcePushedAfterLabel,
    CommitPushedAfterLabel,
    CommitCommittedAfterLabel,
    Expired,
}

impl RejectCode {
    pub fn name(self) -> &'static str {
        match self {
            RejectCode::MissingEvent => "missing_event",
            RejectCode::MissingActor => "missing_actor",
            RejectCode::NonUserActor => "non_user_actor",
            RejectCode::MissingViewer => "missing_viewer",
            RejectCode::UnauthorizedActor => "unauthorized_actor",
            RejectCode::ForcePushedAfterLabel => "force_pushed_after_label",
            RejectCode::CommitPushedAfterLabel => "commit_pushed_after_label",
            RejectCode::CommitCommittedAfterLabel => "commit_committed_after_label",
            RejectCode::Expired => "expired",
        }
    }

    /// 許可された本人/actor の承認が時間経過や後続 push で失効したケースか (不要ラベル自動削除の対象)。
    pub fn is_invalidated_approval(self) -> bool {
        matches!(
            self,
            RejectCode::ForcePushedAfterLabel
                | RejectCode::CommitPushedAfterLabel
                | RejectCode::CommitCommittedAfterLabel
                | RejectCode::Expired
        )
    }
}

/// セキュリティ検証を通らなかったミラーラベルの記録 (承認として完全無視 + 監査ログ警告用)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedMirrorLabel {
    pub pr: u64,
    pub kind: MirrorKind,
    pub label: String,
    pub actor: Option<String>,
    pub labeled_at: Option<Timestamp>,
    pub head_oid: String,
    pub code: RejectCode,
    pub reason: String,
}

impl RejectedMirrorLabel {
    /// 毎 tick の警告洪水を防ぐための安定 dedup キー。
    pub fn dedup_key(&self) -> String {
        let at = self.labeled_at.map_or(0, |t| t.secs);
        format!(
            "{}|{}|{}|{}|{}",
            self.pr,
            self.label,
            self.head_oid,
            at,
            self.code.name()
        )
    }
}

/// 1 つの PR に対するミラーラベル検証結果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MirrorVerification {
    pub verified: Vec<VerifiedMirrorLabel>,
    pub rejected: Vec<RejectedMirrorLabel>,
}

/// 1 つの PR に現在付いているミラーラベルを厳格に検証する (純関数)。
///
/// `config.mirror.enabled == false` のときは一切評価せず空を返す。
pub fn verify_pr_labels(
    now: Timestamp,
    config: &MqConfig,
    viewer_login: Option<&str>,
    pr: u64,
    head_oid: &str,
    labels: &[String],
    timeline: &MirrorTimeline,
) -> MirrorVerification {
    let mut out = MirrorVerification::default();
    if !config.mirror.enabled {
        return out;
    }
    let prefix = &config.mirror.label_prefix;
    let mut seen_kinds = Vec::new();
    for label_name in labels {
        let Some(kind) = MirrorKind::from_label(prefix, label_name) else {
            continue;
        };
        if seen_kinds.contains(&kind) {
            continue;
        }
        seen_kinds.push(kind);
        let latest = latest_labeled_event(&timeline.labeled_events, label_name);
        match verify_one(
            now,
            config,
            viewer_login,
            pr,
            head_oid,
            kind,
            label_name,
            latest,
            timeline,
        ) {
            OneOutcome::Verified(v) => out.verified.push(v),
            OneOutcome::Rejected(r) => out.rejected.push(r),
        }
    }
    out
}

enum OneOutcome {
    Verified(VerifiedMirrorLabel),
    Rejected(RejectedMirrorLabel),
}

fn latest_labeled_event<'a>(
    events: &'a [LabeledEventObs],
    label_name: &str,
) -> Option<&'a LabeledEventObs> {
    events
        .iter()
        .filter(|e| e.label == label_name)
        .max_by_key(|e| e.created_at)
}

#[expect(
    clippy::too_many_arguments,
    reason = "ラベル 1 件の検証入力を明示的に渡す"
)]
fn verify_one(
    now: Timestamp,
    config: &MqConfig,
    viewer_login: Option<&str>,
    pr: u64,
    head_oid: &str,
    kind: MirrorKind,
    label_name: &str,
    latest: Option<&LabeledEventObs>,
    timeline: &MirrorTimeline,
) -> OneOutcome {
    let reject =
        |code: RejectCode, actor: Option<String>, labeled_at: Option<Timestamp>, reason: String| {
            OneOutcome::Rejected(RejectedMirrorLabel {
                pr,
                kind,
                label: label_name.to_owned(),
                actor,
                labeled_at,
                head_oid: head_oid.to_owned(),
                code,
                reason,
            })
        };

    let Some(ev) = latest else {
        return reject(
            RejectCode::MissingEvent,
            None,
            None,
            format!("PR #{pr} のラベル {label_name} に対応する LABELED_EVENT が見つからない"),
        );
    };
    let labeled_at = ev.created_at;
    let Some(actor) = ev.actor.as_deref() else {
        return reject(
            RejectCode::MissingActor,
            None,
            Some(labeled_at),
            format!("PR #{pr} のラベル {label_name} の付与者 (actor) を確認できない"),
        );
    };
    if !ev.actor_is_user {
        return reject(
            RejectCode::NonUserActor,
            Some(actor.to_owned()),
            Some(labeled_at),
            format!(
                "PR #{pr} のラベル {label_name} は bot / 非ユーザー ({}) が付与したため承認として扱わない",
                clean(actor, 40)
            ),
        );
    }
    if config.mirror.needs_viewer() && viewer_login.is_none() {
        return reject(
            RejectCode::MissingViewer,
            Some(actor.to_owned()),
            Some(labeled_at),
            format!(
                "PR #{pr} のラベル {label_name}: viewer.login を取得できないため付与者を検証できない"
            ),
        );
    }
    if !config.mirror.is_actor_allowed(actor, viewer_login) {
        return reject(
            RejectCode::UnauthorizedActor,
            Some(actor.to_owned()),
            Some(labeled_at),
            format!(
                "PR #{pr} のラベル {label_name} の付与者 {} は許可された actor ではない",
                clean(actor, 40)
            ),
        );
    }
    // 付与後 push 不在 (headRefOid 鮮度) 検証
    if let Some(fp) = timeline.latest_force_push_at
        && fp > labeled_at
    {
        return reject(
            RejectCode::ForcePushedAfterLabel,
            Some(actor.to_owned()),
            Some(labeled_at),
            format!("PR #{pr} のラベル {label_name} 付与後に force push が入ったため承認無効"),
        );
    }
    if let Some(pushed) = timeline.latest_commit_pushed_at
        && pushed > labeled_at
    {
        return reject(
            RejectCode::CommitPushedAfterLabel,
            Some(actor.to_owned()),
            Some(labeled_at),
            format!(
                "PR #{pr} のラベル {label_name} 付与後に新しい commit が push されたため承認無効"
            ),
        );
    }
    if let Some(committed) = timeline.latest_commit_committed_at
        && committed > labeled_at
    {
        return reject(
            RejectCode::CommitCommittedAfterLabel,
            Some(actor.to_owned()),
            Some(labeled_at),
            format!(
                "PR #{pr} のラベル {label_name} 付与後に新しい commit が追加されたため承認無効"
            ),
        );
    }
    // 承認 TTL 検証
    let expires_at = crate::decide::plus(labeled_at, config.merge.approval_ttl_seconds);
    if now >= expires_at {
        return reject(
            RejectCode::Expired,
            Some(actor.to_owned()),
            Some(labeled_at),
            format!(
                "PR #{pr} のラベル {label_name} は承認有効期限 ({} 秒) を超過した",
                config.merge.approval_ttl_seconds
            ),
        );
    }
    OneOutcome::Verified(VerifiedMirrorLabel {
        pr,
        kind,
        label: label_name.to_owned(),
        actor: actor.to_owned(),
        labeled_at,
        expires_at,
        head_oid: head_oid.to_owned(),
    })
}

/// PR にミラーラベルを付与する。repo にラベルが無ければ作成してから再試行する。
/// 返りの `Ok(created)` はラベル作成を挟んだかどうか。
pub fn add_label(
    r: &dyn Runner,
    repo: &RepoKey,
    pr: u64,
    label: &str,
    prefix: &str,
) -> std::result::Result<bool, String> {
    let repo_arg = repo.to_string();
    let pr_arg = pr.to_string();
    let run_add = || {
        r.run(
            &Cmd::new("gh")
                .args([
                    "pr",
                    "edit",
                    &pr_arg,
                    "--repo",
                    &repo_arg,
                    "--add-label",
                    label,
                ])
                .timeout(LABEL_TIMEOUT),
        )
    };
    let first = run_add().map_err(|e| clean(e.message(), 200))?;
    if first.success() {
        return Ok(false);
    }
    let first_err = if first.timed_out {
        return Err("gh pr edit --add-label が時間切れになった".to_owned());
    } else {
        clean(first_line(&first.stderr), 200)
    };
    // ラベル未定義の可能性があるときだけ作成を試みて再試行する (権限不足や通信失敗は無駄に作成を試みない)
    if !looks_like_missing_label(&first.stderr, &first.stdout) {
        return Err(first_err);
    }
    let (color, desc) = MirrorKind::from_label(prefix, label)
        .map(|k| (k.color(), k.description()))
        .unwrap_or(("6e7781", "pjp mq approval mirror"));
    let created = r
        .run(
            &Cmd::new("gh")
                .args([
                    "label",
                    "create",
                    label,
                    "--repo",
                    &repo_arg,
                    "--description",
                    desc,
                    "--color",
                    color,
                    "--force",
                ])
                .timeout(LABEL_TIMEOUT),
        )
        .map_err(|e| clean(e.message(), 200))?;
    if !created.success() {
        let create_err = if created.timed_out {
            "gh label create が時間切れになった".to_owned()
        } else {
            clean(first_line(&created.stderr), 200)
        };
        return Err(format!("{first_err} (ラベル作成も失敗: {create_err})"));
    }
    let retry = run_add().map_err(|e| clean(e.message(), 200))?;
    if retry.success() {
        return Ok(true);
    }
    Err(if retry.timed_out {
        "gh pr edit --add-label (再試行) が時間切れになった".to_owned()
    } else {
        clean(first_line(&retry.stderr), 200)
    })
}

/// PR から不要なミラーラベルを削除する (冪等: 既に外れていれば `Ok(false)` で無害に成功)。
pub fn remove_label(
    r: &dyn Runner,
    repo: &RepoKey,
    pr: u64,
    label: &str,
) -> std::result::Result<bool, String> {
    let repo_arg = repo.to_string();
    let pr_arg = pr.to_string();
    let out = r
        .run(
            &Cmd::new("gh")
                .args([
                    "pr",
                    "edit",
                    &pr_arg,
                    "--repo",
                    &repo_arg,
                    "--remove-label",
                    label,
                ])
                .timeout(LABEL_TIMEOUT),
        )
        .map_err(|e| clean(e.message(), 200))?;
    if out.success() {
        return Ok(true);
    }
    if out.timed_out {
        return Err("gh pr edit --remove-label が時間切れになった".to_owned());
    }
    if looks_like_missing_label(&out.stderr, &out.stdout) {
        return Ok(false);
    }
    Err(clean(first_line(&out.stderr), 200))
}

fn looks_like_missing_label(stderr: &str, stdout: &str) -> bool {
    let lower = format!("{stderr} {stdout}").to_ascii_lowercase();
    lower.contains("not found")
        || lower.contains("does not exist")
        || lower.contains("no such label")
        || lower.contains("could not resolve to a label")
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 許可ユーザー (viewer.login / allowed_actors、大文字小文字無視) の新鮮なラベルだけを採用する
    //! - 第三者・bot・actor 欠如・LABELED_EVENT 欠如・viewer 欠如は絶対に拒否する
    //! - ラベル付与後に新 commit push / commit / force push が入った PR や TTL 超過ラベルは拒否する
    //! - `mirror.enabled = false` のときは許可ユーザーの新鮮なラベルでも完全無視する
    //! - `add_label` はラベル未定義時に作成してから再試行し、`remove_label` は既に外れていても冪等成功する

    use super::*;
    use crate::model::MirrorConfig;
    use crate::testutil::{Fake, at, fail, ok, sha};

    fn mirror_cfg(enabled: bool, actors: &[&str]) -> MqConfig {
        MqConfig {
            mirror: MirrorConfig {
                enabled,
                allowed_actors: actors.iter().map(|s| (*s).to_owned()).collect(),
                ..MirrorConfig::default()
            },
            ..MqConfig::default()
        }
    }

    fn base_timeline(actor: Option<&str>, is_user: bool, labeled_at: i64) -> MirrorTimeline {
        MirrorTimeline {
            labeled_events: vec![LabeledEventObs {
                label: "pjp-mq:merge".to_owned(),
                actor: actor.map(ToOwned::to_owned),
                actor_is_user: is_user,
                created_at: at(labeled_at),
            }],
            latest_force_push_at: None,
            latest_commit_pushed_at: Some(at(labeled_at - 60)),
            latest_commit_committed_at: Some(at(labeled_at - 120)),
        }
    }

    #[test]
    fn security_verification_table() {
        let labels = vec!["pjp-mq:merge".to_owned()];
        let head = sha('b');

        // 1. 許可ユーザー (viewer.login と大文字小文字違い) → 採用
        let ver = verify_pr_labels(
            at(200),
            &mirror_cfg(true, &[]),
            Some("alice"),
            11,
            &head,
            &labels,
            &base_timeline(Some("Alice"), true, 100),
        );
        assert_eq!(ver.verified.len(), 1);
        assert!(ver.rejected.is_empty());
        assert_eq!(ver.verified[0].kind, MirrorKind::Merge);
        assert_eq!(ver.verified[0].actor, "Alice");

        // 2. allowed_actors に含まれる別ユーザー → 採用
        let ver = verify_pr_labels(
            at(200),
            &mirror_cfg(true, &["alice", "bob"]),
            Some("alice"),
            11,
            &head,
            &labels,
            &base_timeline(Some("BOB"), true, 100),
        );
        assert_eq!(ver.verified.len(), 1);
        assert!(ver.rejected.is_empty());

        // 3. mirror.enabled = false → 許可ユーザーの新鮮なラベルでも完全無視
        let ver = verify_pr_labels(
            at(200),
            &mirror_cfg(false, &[]),
            Some("alice"),
            11,
            &head,
            &labels,
            &base_timeline(Some("alice"), true, 100),
        );
        assert!(ver.verified.is_empty() && ver.rejected.is_empty());

        // 4. 拒否ケース表駆動
        type RejectCase<'a> = (
            &'a str,
            MqConfig,
            Option<&'a str>,
            i64,
            MirrorTimeline,
            RejectCode,
        );
        let cases: &[RejectCase<'_>] = &[
            (
                "第三者 (viewer.login 不一致)",
                mirror_cfg(true, &[]),
                Some("alice"),
                200,
                base_timeline(Some("mallory"), true, 100),
                RejectCode::UnauthorizedActor,
            ),
            (
                "未許可ユーザー (allowed_actors 外)",
                mirror_cfg(true, &["alice", "bob"]),
                Some("alice"),
                200,
                base_timeline(Some("charlie"), true, 100),
                RejectCode::UnauthorizedActor,
            ),
            (
                "bot アカウント",
                mirror_cfg(true, &["alice"]),
                Some("alice"),
                200,
                base_timeline(Some("alice"), false, 100),
                RejectCode::NonUserActor,
            ),
            (
                "actor 不明",
                mirror_cfg(true, &[]),
                Some("alice"),
                200,
                base_timeline(None, false, 100),
                RejectCode::MissingActor,
            ),
            (
                "viewer.login 欠如",
                mirror_cfg(true, &[]),
                None,
                200,
                base_timeline(Some("alice"), true, 100),
                RejectCode::MissingViewer,
            ),
            (
                "LABELED_EVENT 欠如",
                mirror_cfg(true, &[]),
                Some("alice"),
                200,
                MirrorTimeline::default(),
                RejectCode::MissingEvent,
            ),
            (
                "ラベル付与後の force push",
                mirror_cfg(true, &[]),
                Some("alice"),
                200,
                MirrorTimeline {
                    latest_force_push_at: Some(at(101)),
                    ..base_timeline(Some("alice"), true, 100)
                },
                RejectCode::ForcePushedAfterLabel,
            ),
            (
                "ラベル付与後の新 commit push",
                mirror_cfg(true, &[]),
                Some("alice"),
                200,
                MirrorTimeline {
                    latest_commit_pushed_at: Some(at(101)),
                    ..base_timeline(Some("alice"), true, 100)
                },
                RejectCode::CommitPushedAfterLabel,
            ),
            (
                "ラベル付与後の新 commit (committedDate)",
                mirror_cfg(true, &[]),
                Some("alice"),
                200,
                MirrorTimeline {
                    latest_commit_committed_at: Some(at(101)),
                    ..base_timeline(Some("alice"), true, 100)
                },
                RejectCode::CommitCommittedAfterLabel,
            ),
            (
                "承認 TTL 超過",
                mirror_cfg(true, &[]),
                Some("alice"),
                100 + 21_600,
                base_timeline(Some("alice"), true, 100),
                RejectCode::Expired,
            ),
        ];

        for (name, cfg, viewer, now_secs, tl, want_code) in cases {
            let ver = verify_pr_labels(at(*now_secs), cfg, *viewer, 11, &head, &labels, tl);
            assert!(ver.verified.is_empty(), "{name}: 承認されてしまった");
            assert_eq!(ver.rejected.len(), 1, "{name}");
            assert_eq!(ver.rejected[0].code, *want_code, "{name}");
            assert!(!ver.rejected[0].dedup_key().is_empty(), "{name}");
        }
    }

    #[test]
    fn latest_labeled_event_wins_when_relabeled() {
        let mut tl = base_timeline(Some("mallory"), true, 50);
        tl.labeled_events.push(LabeledEventObs {
            label: "pjp-mq:merge".to_owned(),
            actor: Some("alice".to_owned()),
            actor_is_user: true,
            created_at: at(100),
        });
        let ver = verify_pr_labels(
            at(150),
            &mirror_cfg(true, &[]),
            Some("alice"),
            11,
            &sha('b'),
            &["pjp-mq:merge".to_owned()],
            &tl,
        );
        assert_eq!(ver.verified.len(), 1, "最新の付与イベント (alice) を見る");
        // 逆に最新が第三者なら拒否
        tl.labeled_events.push(LabeledEventObs {
            label: "pjp-mq:merge".to_owned(),
            actor: Some("mallory".to_owned()),
            actor_is_user: true,
            created_at: at(120),
        });
        let ver = verify_pr_labels(
            at(150),
            &mirror_cfg(true, &[]),
            Some("alice"),
            11,
            &sha('b'),
            &["pjp-mq:merge".to_owned()],
            &tl,
        );
        assert!(ver.verified.is_empty());
        assert_eq!(ver.rejected[0].code, RejectCode::UnauthorizedActor);
    }

    #[test]
    fn add_label_creates_missing_label_and_remove_is_idempotent() {
        let repo = RepoKey::parse("owner/demo-repo").unwrap();
        let created = std::cell::Cell::new(false);
        let f = Fake::new(move |argv| {
            match argv
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice()
            {
                [
                    "gh",
                    "pr",
                    "edit",
                    "12",
                    "--repo",
                    "owner/demo-repo",
                    "--add-label",
                    "pjp-mq:merge",
                ] => {
                    if created.get() {
                        ok("")
                    } else {
                        fail(1, "label \"pjp-mq:merge\" not found\n")
                    }
                }
                [
                    "gh",
                    "label",
                    "create",
                    "pjp-mq:merge",
                    "--repo",
                    "owner/demo-repo",
                    ..,
                ] => {
                    created.set(true);
                    ok("")
                }
                [
                    "gh",
                    "pr",
                    "edit",
                    "12",
                    "--repo",
                    "owner/demo-repo",
                    "--remove-label",
                    "pjp-mq:merge",
                ] => fail(1, "label \"pjp-mq:merge\" not found\n"),
                other => panic!("想定外: {other:?}"),
            }
        });
        assert_eq!(
            add_label(&f, &repo, 12, "pjp-mq:merge", "pjp-mq:"),
            Ok(true)
        );
        assert_eq!(remove_label(&f, &repo, 12, "pjp-mq:merge"), Ok(false));
    }
}
