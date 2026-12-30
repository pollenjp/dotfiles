//! GitHub の今を読む: 1 回の `gh api graphql` で、既定の branch・merge の方法・版のタグ・開いている PR・見ている PR の状態と check・
//! repo の設定をまとめて取る。release が済んだか (版のタグが merge の commit を含むか) を比べるときだけ、もう 1 回問う ([`confirm`])。
//!
//! 問いは stdin から渡す (`--input -`。見る PR が増えてもコマンド行の長さに当たらない)。読めなければ全部を失敗にし、一部だけ読めた
//! 答え (権限の足りない欄・上限) で決めない。無い PR だけは「見つからない」として読む。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::time::Duration;

use pjp_core::process::Cmd;
use pjp_core::time::{Timestamp, parse_time};
use pjp_core::{Error, Result};
use pjp_hc_child::hc::{Runner, first_line};
use serde_json::{Value, json};

use crate::model::{
    GITHUB, MergeMethod, MqConfig, REPO_CONFIG, ReleaseStrategy, RepoConfigSource, RepoKey,
    RepoMeta, RepoVisibility, SemVer, is_version_tag, path_matches,
};

/// GraphQL の答えを待つ長さ。
const TIMEOUT: Duration = Duration::from_secs(60);
/// 知らせや控えに入れる GitHub 由来の文の長さの上限 (字)。
const TEXT_MAX: usize = 200;

/// PR の状態。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrState {
    Open,
    Closed,
    Merged,
}

/// 競合の有無 (GitHub が計算中なら Unknown)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mergeable {
    Yes,
    Conflicting,
    Unknown,
}

/// merge できるかの GitHub の見立て (`mergeStateStatus`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeState {
    /// 進められる (CLEAN・HAS_HOOKS・UNSTABLE)。check の合否は [`PrObs::checks`] で見る。
    Open,
    /// 保護の決まりが止めている (BLOCKED)。
    Blocked,
    /// base に追いついていない (BEHIND。追いつくことを求める保護のある repo だけ)。
    Behind,
    /// 競合 (DIRTY)。
    Dirty,
    /// 計算中 (UNKNOWN)。
    Unknown,
}

/// レビューの決定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Review {
    /// 求められていないか、承認済み。
    Fine,
    ChangesRequested,
    Required,
}

/// check 1 つの結果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckResult {
    Pass,
    Pending,
    Fail,
}

/// check 1 つ。check に現れない workflow の run も、`name` をその今 (「順番待ち」など) にして 1 つと数える。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckObs {
    /// Actions の workflow の名前 (Actions でない check と commit status は None)。
    pub workflow: Option<String>,
    pub name: String,
    pub result: CheckResult,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
}

impl CheckObs {
    /// 設定の `advisory_checks` の 1 つに当たるか (`<workflow> / <名前>` か `<名前>`)。
    fn is(&self, pattern: &str) -> bool {
        pattern == self.name
            || self
                .workflow
                .as_ref()
                .is_some_and(|w| pattern == format!("{w} / {}", self.name))
    }

    /// 人に見せる名前。
    pub fn label(&self) -> String {
        let full = match &self.workflow {
            Some(w) => format!("{w} / {}", self.name),
            None => self.name.clone(),
        };
        clean(&full, 60)
    }
}

/// PR のラベル付与イベント (`LabeledEvent`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabeledEventObs {
    pub label: String,
    /// 付与者の login (Bot は `[bot]` 補完、取れないときは None)。
    pub actor: Option<String>,
    /// 付与者が通常の User (`__typename == "User"`) か。
    pub actor_is_user: bool,
    pub created_at: Timestamp,
}

/// PR のタイムラインのうち、ミラー承認の検証に使う情報。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MirrorTimeline {
    pub labeled_events: Vec<LabeledEventObs>,
    pub latest_force_push_at: Option<Timestamp>,
    pub latest_commit_pushed_at: Option<Timestamp>,
    pub latest_commit_committed_at: Option<Timestamp>,
}

/// PR の head が base branch の先端 commit を含んでいるか (`confirm_pr_bases` で判定)。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BaseSync {
    /// 追従済み (`AHEAD` または `IDENTICAL`、または `head_oid == base_head_oid`)。
    UpToDate,
    /// 未追従 (`BEHIND` または `DIVERGED`)。
    Behind,
    /// 未確認・観測不能 (fail-closed 判定に使う)。
    #[default]
    Unknown,
}

/// 見ている PR 1 つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrObs {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub state: PrState,
    pub is_draft: bool,
    /// 外部 fork からの PR か (観測不能時は None。fail-closed 判定に使う)。
    pub is_cross_repository: Option<bool>,
    pub base_ref: String,
    /// `baseRef.target.oid` (base branch の現在の先端 commit。欠落時は None)。
    pub base_head_oid: Option<String>,
    pub head_ref: String,
    pub head_oid: String,
    /// PR の head commit (`commits(last:1)`) の OID (GraphQL 整合検証用)。
    pub head_commit_oid: Option<String>,
    /// PR の head commit の親 commit 総数 (`parents.totalCount`。2 親厳密検証用)。
    pub head_parent_count: Option<u64>,
    /// PR の head commit の親 commit OID (最大 3 件)。
    pub head_parents: Vec<String>,
    pub head_tree_oid: Option<String>,
    pub mergeable: Mergeable,
    pub merge_state: MergeState,
    pub review: Review,
    /// 作者の login (GraphQL の Bot は `[bot]` を補った形)。
    pub author: Option<String>,
    pub merge_commit: Option<String>,
    pub merged_at: Option<Timestamp>,
    /// 同じ check は最後に始まったものだけ。
    pub checks: Vec<CheckObs>,
    /// check が多すぎて全部は読めていない。
    pub checks_truncated: bool,
    pub labels: Vec<String>,
    pub timeline: MirrorTimeline,
    /// PR の head が base branch 先端を含むかの判定結果 (`confirm_pr_bases` が埋める)。
    pub base_sync: BaseSync,
}

/// 開いている PR (版上げ PR・bot release PR の判定と自動 merge、およびミラー承認の観測に見る)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenPr {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub is_draft: bool,
    /// 外部 fork からの PR か (観測不能時は None。fail-closed 判定に使う)。
    pub is_cross_repository: Option<bool>,
    pub base_ref: String,
    pub base_head_oid: Option<String>,
    pub head_ref: String,
    pub head_oid: String,
    pub head_commit_oid: Option<String>,
    pub head_parent_count: Option<u64>,
    pub head_parents: Vec<String>,
    pub head_tree_oid: Option<String>,
    pub mergeable: Mergeable,
    pub merge_state: MergeState,
    pub review: Review,
    /// 作者の login (GraphQL の Bot は `[bot]` を補った形)。
    pub author: Option<String>,
    pub labels: Vec<String>,
    pub files: Vec<String>,
    pub files_truncated: bool,
    pub checks: Vec<CheckObs>,
    pub checks_truncated: bool,
    pub timeline: MirrorTimeline,
    pub base_sync: BaseSync,
}

impl OpenPr {
    pub fn check_summary(&self, advisory: &[String]) -> CheckSummary {
        summarize_checks(&self.checks, advisory)
    }

    pub fn to_pr_obs(&self) -> PrObs {
        PrObs {
            number: self.number,
            url: self.url.clone(),
            title: self.title.clone(),
            state: PrState::Open,
            is_draft: self.is_draft,
            is_cross_repository: self.is_cross_repository,
            base_ref: self.base_ref.clone(),
            base_head_oid: self.base_head_oid.clone(),
            head_ref: self.head_ref.clone(),
            head_oid: self.head_oid.clone(),
            head_commit_oid: self.head_commit_oid.clone(),
            head_parent_count: self.head_parent_count,
            head_parents: self.head_parents.clone(),
            head_tree_oid: self.head_tree_oid.clone(),
            mergeable: self.mergeable,
            merge_state: self.merge_state,
            review: self.review,
            author: self.author.clone(),
            merge_commit: None,
            merged_at: None,
            checks: self.checks.clone(),
            checks_truncated: self.checks_truncated,
            labels: self.labels.clone(),
            timeline: self.timeline.clone(),
            base_sync: self.base_sync,
        }
    }
}

/// merge commit の親 commit。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentCommitObs {
    pub oid: String,
    pub tree_oid: Option<String>,
    pub checks: Vec<CheckObs>,
    pub checks_truncated: bool,
}

/// merged PR の merge commit (同 tree 判定と第 1 親 CI 確認用)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeCommitObs {
    pub oid: String,
    pub tree_oid: Option<String>,
    pub parents: Vec<ParentCommitObs>,
}

/// 直近に merge された PR (版上げ PR merge 後のタグ作成・bot PR merge 後の待機に使う)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedPr {
    pub number: u64,
    pub url: String,
    pub title: String,
    /// 外部 fork からの PR か (観測不能時は None。fail-closed 判定に使う)。
    pub is_cross_repository: Option<bool>,
    pub base_ref: String,
    pub head_ref: String,
    pub head_oid: String,
    pub head_tree_oid: Option<String>,
    pub author: Option<String>,
    pub labels: Vec<String>,
    pub merged_at: Option<Timestamp>,
    pub files: Vec<String>,
    pub files_truncated: bool,
    pub head_checks: Vec<CheckObs>,
    pub head_checks_truncated: bool,
    pub merge_commit: Option<MergeCommitObs>,
    pub timeline: MirrorTimeline,
}

impl MergedPr {
    pub fn to_pr_obs(&self) -> PrObs {
        PrObs {
            number: self.number,
            url: self.url.clone(),
            title: self.title.clone(),
            state: PrState::Merged,
            is_draft: false,
            is_cross_repository: self.is_cross_repository,
            base_ref: self.base_ref.clone(),
            base_head_oid: None,
            head_ref: self.head_ref.clone(),
            head_oid: self.head_oid.clone(),
            head_commit_oid: None,
            head_parent_count: None,
            head_parents: Vec::new(),
            head_tree_oid: self.head_tree_oid.clone(),
            mergeable: Mergeable::Unknown,
            merge_state: MergeState::Unknown,
            review: Review::Fine,
            author: self.author.clone(),
            merge_commit: self.merge_commit.as_ref().map(|m| m.oid.clone()),
            merged_at: self.merged_at,
            checks: self.head_checks.clone(),
            checks_truncated: self.head_checks_truncated,
            labels: self.labels.clone(),
            timeline: self.timeline.clone(),
            base_sync: BaseSync::Unknown,
        }
    }
}

/// GitHub Release 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseObs {
    pub tag_name: String,
    pub is_draft: bool,
    pub is_prerelease: bool,
}

/// Actions workflow run 1 件 (`workflow-dispatch` や `release_workflow` の完了確認用)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowRunObs {
    pub workflow: String,
    pub head_branch: Option<String>,
    pub head_sha: Option<String>,
    pub event: Option<String>,
    pub result: CheckResult,
    pub created_at: Option<Timestamp>,
    pub url: Option<String>,
}

/// 版のタグ (新しい順)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagObs {
    pub name: String,
    /// タグの指す commit。
    pub commit: String,
}

/// 1 回の観測。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Observation {
    /// GraphQL `viewer.login` (PR ラベル付与者検証の既定本人)。
    pub viewer_login: Option<String>,
    pub url: String,
    /// repo の公開範囲と fork 属性 (欠落時は None で後方互換)。
    pub meta: RepoMeta,
    pub default_branch: String,
    pub head_oid: String,
    pub head_tree_oid: Option<String>,
    /// 先頭の commit の時刻 (GitHub での merge なら、merge の時刻)。
    pub head_committed_at: Option<Timestamp>,
    pub head_checks: Vec<CheckObs>,
    pub head_checks_truncated: bool,
    /// GitHub で許されている merge の方法と、この人の既定。
    pub allowed_methods: Vec<MergeMethod>,
    pub default_method: Option<MergeMethod>,
    pub tags: Vec<TagObs>,
    /// プレリリースの SemVer タグ (新しい順)。
    pub prerelease_tags: Vec<TagObs>,
    pub releases: Vec<ReleaseObs>,
    pub open_prs: Vec<OpenPr>,
    pub recent_merged: Vec<MergedPr>,
    /// 見ている PR (見つからない番号は入らない)。
    pub prs: BTreeMap<u64, PrObs>,
    /// 既定の branch の `.pjp/mq.toml` の観測結果。
    pub config: RepoConfigSource,
    /// タグの指す commit が merge の commit を含むと比べて確かめた組 (タグの commit, merge の commit)。
    pub contains: BTreeSet<(String, String)>,
    /// 既定の branch が含むと確かめた merge の commit。
    pub default_branch_contains: BTreeSet<String>,
    /// base branch の履歴に含まれると確かめた組 `(base_ref_name, commit_oid)` (自動 `update-branch` ゼロトラスト第 2 親検証用)。
    pub base_contains: BTreeSet<(String, String)>,
    /// 観測した workflow run (`workflow-dispatch` / `release_workflow` 使用時のみ取得)。
    pub workflow_runs: Vec<WorkflowRunObs>,
}

impl Observation {
    pub fn head_check_summary(&self, advisory: &[String]) -> CheckSummary {
        summarize_checks(&self.head_checks, advisory)
    }

    fn is_bot_release_pr_fields(
        &self,
        base_ref: &str,
        is_cross_repository: Option<bool>,
        author: Option<&str>,
        labels: &[String],
        config: &MqConfig,
    ) -> bool {
        if is_cross_repository != Some(false) {
            return false;
        }
        if !base_ref.is_empty() && base_ref != self.default_branch {
            return false;
        }
        if !config.release.is_pr_author_allowed(author) {
            return false;
        }
        if config.release.bot_pr_labels_denied || config.release.bot_pr_authors.is_empty() {
            return false;
        }
        let author_hit = author.is_some_and(|a| {
            config
                .release
                .bot_pr_authors
                .iter()
                .any(|b| b.eq_ignore_ascii_case(a))
        });
        if !author_hit {
            return false;
        }
        if config.release.bot_pr_labels.is_empty() {
            true
        } else {
            labels
                .iter()
                .any(|l| config.release.bot_pr_labels.iter().any(|b| b == l))
        }
    }

    pub fn is_bot_release_pr(&self, p: &OpenPr, config: &MqConfig) -> bool {
        self.is_bot_release_pr_fields(
            &p.base_ref,
            p.is_cross_repository,
            p.author.as_deref(),
            &p.labels,
            config,
        )
    }

    pub fn is_merged_bot_release_pr(&self, p: &MergedPr, config: &MqConfig) -> bool {
        self.is_bot_release_pr_fields(
            &p.base_ref,
            p.is_cross_repository,
            p.author.as_deref(),
            &p.labels,
            config,
        )
    }

    // dotfiles-ref.LINT.IfChange(mq-release-rules)
    /// 版上げ PR かの判定。
    ///
    /// branch 名が `release/…`・`chore/release-…` の PR は変更ファイルに関わらず版上げ PR とみなす
    /// (版上げ branch に想定外ファイルが混ざった PR も検知し、呼び出し側の安全検査で異常停止できるようにするため)。
    /// それ以外の branch 名では、ファイル一覧が欠けておらず (`!files_truncated`) かつ空でなく、
    /// 変更ファイルすべてが `bump_pr_patterns` に一致する PR だけを版上げ PR とみなす。
    pub fn is_bump_pr_fields(
        head_ref: &str,
        files: &[String],
        files_truncated: bool,
        config: &MqConfig,
    ) -> bool {
        head_ref.starts_with("release/")
            || head_ref.starts_with("chore/release-")
            || (!files_truncated
                && !files.is_empty()
                && files.iter().all(|f| {
                    config
                        .release
                        .bump_pr_patterns
                        .iter()
                        .any(|pat| path_matches(pat, f))
                }))
    }

    /// 開いている版上げ PR (同一 repo かつ `release.allowed_pr_authors` 内の PR で、branch の名前が `release/…`・`chore/release-…` か、設定の印のファイルだけを変える PR)。
    /// `strategy = "release-pr-bot"` では、常時開いている bot release PR は通常 PR の merge を止めないため除く。
    pub fn open_bump_prs(&self, config: &MqConfig) -> Vec<u64> {
        self.open_bump_pr_details(config)
            .into_iter()
            .map(|p| p.number)
            .collect()
    }

    pub fn open_bump_pr_details(&self, config: &MqConfig) -> Vec<&OpenPr> {
        self.open_prs
            .iter()
            .filter(|p| {
                if p.is_cross_repository != Some(false) {
                    return false;
                }
                if !config.release.is_pr_author_allowed(p.author.as_deref()) {
                    return false;
                }
                if config.release.strategy == ReleaseStrategy::ReleasePrBot
                    && self.is_bot_release_pr(p, config)
                {
                    return false;
                }
                Self::is_bump_pr_fields(&p.head_ref, &p.files, p.files_truncated, config)
            })
            .collect()
    }

    /// `strategy = "release-pr-bot"` で対象になる開いている bot release PR (同一 repo かつ許可 author・bot 条件に一致するもの)。
    pub fn open_bot_release_prs(&self, config: &MqConfig) -> Vec<&OpenPr> {
        self.open_prs
            .iter()
            .filter(|p| self.is_bot_release_pr(p, config))
            .collect()
    }
    // dotfiles-ref.LINT.ThenChange(nix/README.md:mq-release-rules, nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml:mq-release-rules)

    /// 既定の branch が `commit` を含むか。
    pub fn default_branch_has(&self, commit: &str) -> bool {
        self.head_oid == commit || self.default_branch_contains.contains(commit)
    }

    /// `pr` の base branch の現在の先端 OID (`base_head_oid`、無ければ `base_ref == default_branch` 時の `head_oid`)。
    pub fn base_oid_for<'a>(&'a self, pr: &'a PrObs) -> Option<&'a str> {
        pr.base_head_oid
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                (pr.base_ref == self.default_branch && !self.head_oid.is_empty())
                    .then_some(self.head_oid.as_str())
            })
    }

    /// `base_ref` の履歴が `commit` を含むか (自動 `update-branch` ゼロトラスト第 2 親検証用)。
    pub fn base_branch_contains(&self, base_ref: &str, commit: &str) -> bool {
        if base_ref == self.default_branch && self.default_branch_has(commit) {
            return true;
        }
        self.base_contains
            .contains(&(base_ref.to_owned(), commit.to_owned()))
    }

    /// 同名のタグまたは Release が既にあるか。
    pub fn has_tag_or_release(&self, name: &str) -> bool {
        self.tags.iter().any(|t| t.name == name)
            || self.prerelease_tags.iter().any(|t| t.name == name)
            || self.releases.iter().any(|r| r.tag_name == name)
    }

    /// `commits` を全部含む版のタグのうち、いちばん古いもの (初めて含んだ版)。`commits` が空なら None。
    pub fn tag_with<'a>(&'a self, commits: &[&str]) -> Option<&'a TagObs> {
        if commits.is_empty() {
            return None;
        }
        self.tags.iter().rev().find(|t| {
            commits.iter().all(|c| {
                t.commit == *c || self.contains.contains(&(t.commit.clone(), (*c).to_owned()))
            })
        })
    }
}

/// 比べた結果の控え ((基準の commit, merge の commit) → 含むか)。commit の祖先は変わらないので、process の間使い回せる。
pub type Contains = HashMap<(String, String), bool>;

/// commit の check (`statusCheckRollup`) と、workflow の run (`checkSuites`)。suite の中の check は問わない (suite の数だけ費用が増える)。
const CHECKS_FRAGMENT: &str = "fragment Checks on Commit{statusCheckRollup{contexts(first:100){pageInfo{hasNextPage} nodes{__typename ... on CheckRun{name status conclusion startedAt completedAt checkSuite{id workflowRun{event workflow{name}}}} ... on StatusContext{context state createdAt}}}} checkSuites(first:100){pageInfo{hasNextPage} nodes{id status conclusion workflowRun{event runNumber workflow{id name}}}}}";

/// GitHub が run の check を commit の合否 (`statusCheckRollup`) に数えるイベント (2026-12 に公開の repo で確かめた)。
///
/// ほかのイベント (`schedule`・`workflow_run`・`workflow_dispatch`・`issue_comment` など) の run も既定の branch の先頭に付くが、check が出ても合否に
/// 入らない。落ちたまま・止まったままのものもあるので、待つ相手にも落ちたものにも数えない。`dynamic` は、GitHub の用意する CodeQL だけが合否に入り、
/// 入らない Dependabot などとイベントでは見分けられないので、数えない側にする。
const ROLLUP_EVENTS: [&str; 5] = [
    "push",
    "pull_request",
    "pull_request_target",
    "pull_request_review",
    "merge_group",
];

const TIMELINE_FRAGMENT: &str = "fragment MirrorTimeline on PullRequest{timelineItems(last:20,itemTypes:[LABELED_EVENT,HEAD_REF_FORCE_PUSHED_EVENT]){nodes{__typename ... on LabeledEvent{createdAt actor{__typename login} label{name}} ... on HeadRefForcePushedEvent{createdAt}}}}";

const PR_FRAGMENT: &str = "fragment Pr on PullRequest{number url title state isDraft isCrossRepository baseRefName baseRef{target{oid}} headRefName headRefOid mergeable mergeStateStatus reviewDecision mergedAt mergeCommit{oid} author{__typename login} labels(first:20){nodes{name}} ...MirrorTimeline commits(last:1){nodes{commit{oid parents(first:3){totalCount nodes{oid}} tree{oid} committedDate pushedDate ...Checks}}}}";

/// 観測の問い (GraphQL の要求の本体)。
pub fn request(repo: &RepoKey, prs: &BTreeSet<u64>) -> Value {
    let mut q = format!(
        "query($owner:String!,$name:String!){{viewer{{login}} repository(owner:$owner,name:$name){{url visibility isFork defaultBranchRef{{name target{{__typename oid ... on Commit{{tree{{oid}} committedDate ...Checks}}}}}} \
viewerDefaultMergeMethod mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed \
tags:refs(refPrefix:\"refs/tags/\",first:10,orderBy:{{field:TAG_COMMIT_DATE,direction:DESC}}){{nodes{{...Tag}}}} \
versions:refs(refPrefix:\"refs/tags/\",query:\".\",first:10,orderBy:{{field:TAG_COMMIT_DATE,direction:DESC}}){{nodes{{...Tag}}}} \
releases(first:10,orderBy:{{field:CREATED_AT,direction:DESC}}){{nodes{{tagName isDraft isPrerelease}}}} \
open:pullRequests(states:OPEN,first:20,orderBy:{{field:UPDATED_AT,direction:DESC}}){{nodes{{number url title isDraft isCrossRepository baseRefName baseRef{{target{{oid}}}} headRefName headRefOid mergeable mergeStateStatus reviewDecision author{{__typename login}} labels(first:20){{nodes{{name}}}} ...MirrorTimeline files(first:100){{pageInfo{{hasNextPage}} nodes{{path}}}} commits(last:1){{nodes{{commit{{oid parents(first:3){{totalCount nodes{{oid}}}} tree{{oid}} committedDate pushedDate ...Checks}}}}}}}}}} \
recentMerged:pullRequests(states:MERGED,first:10,orderBy:{{field:UPDATED_AT,direction:DESC}}){{nodes{{number url title isCrossRepository baseRefName headRefName headRefOid mergedAt author{{__typename login}} labels(first:20){{nodes{{name}}}} ...MirrorTimeline files(first:100){{pageInfo{{hasNextPage}} nodes{{path}}}} commits(last:1){{nodes{{commit{{tree{{oid}} committedDate pushedDate ...Checks}}}}}} mergeCommit{{oid tree{{oid}} parents(first:2){{nodes{{oid tree{{oid}} ...Checks}}}}}}}}}} \
config:object(expression:\"HEAD:{REPO_CONFIG}\"){{__typename ... on Blob{{text isTruncated}}}}"
    );
    for n in prs {
        let _ = write!(q, " pr_{n}:pullRequest(number:{n}){{...Pr}}");
    }
    q.push_str("}} fragment Tag on Ref{name target{__typename oid ... on Tag{target{oid}}}} ");
    q.push_str(CHECKS_FRAGMENT);
    q.push(' ');
    q.push_str(TIMELINE_FRAGMENT);
    if !prs.is_empty() {
        q.push(' ');
        q.push_str(PR_FRAGMENT);
    }
    json!({"query": q, "variables": {"owner": repo.owner(), "name": repo.name()}})
}

/// ref (`refs/tags/<tag>` や `refs/heads/<branch>`) が commit を含むかの問い (順に `c0`・`c1`… で聞く)。
fn compare_request(repo: &RepoKey, pairs: &[(String, String)]) -> Value {
    let mut q =
        String::from("query($owner:String!,$name:String!){repository(owner:$owner,name:$name){");
    for (i, (qualified_ref, commit)) in pairs.iter().enumerate() {
        // GraphQL の文字列は JSON の文字列と同じ書き方で逃がす
        let _ = write!(
            q,
            "c{i}:ref(qualifiedName:{}){{compare(headRef:{}){{status baseTarget{{oid}} headTarget{{oid}}}}}} ",
            json!(qualified_ref),
            json!(commit)
        );
    }
    q.push_str("}}");
    json!({"query": q, "variables": {"owner": repo.owner(), "name": repo.name()}})
}

/// 問いを打って `data` (`viewer`・`repository`) を受ける。
fn graphql_data(r: &dyn Runner, repo: &RepoKey, body: &Value) -> Result<Value> {
    let mut cmd = Cmd::new("gh").args(["api", "graphql"]);
    if repo.host() != GITHUB {
        cmd = cmd.args(["--hostname", repo.host()]);
    }
    let out = r.run(
        &cmd.args(["--input", "-"])
            .stdin_bytes(body.to_string())
            .timeout(TIMEOUT),
    )?;
    if out.timed_out {
        return Err(Error::failure(format!(
            "gh api graphql が {} 秒で返りません",
            TIMEOUT.as_secs()
        )));
    }
    // gh は、答えに errors があると本文を出してから終了コード 1 で終わる
    let v: Value = serde_json::from_str(out.stdout.trim()).unwrap_or(Value::Null);
    let why = || clean(first_line(&out.stderr), TEXT_MAX);
    for e in v["errors"].as_array().into_iter().flatten() {
        let path: Vec<&str> = e["path"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let missing_pr = e["type"] == "NOT_FOUND"
            && matches!(path.as_slice(), ["repository", p] if p.starts_with("pr_"));
        if !missing_pr {
            let message = clean(e["message"].as_str().unwrap_or("?"), TEXT_MAX);
            return Err(Error::failure(format!(
                "GitHub の {repo} を読めません: {message}"
            )));
        }
    }
    if v["data"]["repository"].is_object() {
        return Ok(v["data"].clone());
    }
    Err(Error::failure(format!(
        "gh api graphql の答えを読めません ({repo}): {}",
        if why().is_empty() {
            "空".to_owned()
        } else {
            why()
        }
    )))
}

/// 問いを打って `data.repository` を受ける。
fn graphql(r: &dyn Runner, repo: &RepoKey, body: &Value) -> Result<Value> {
    Ok(graphql_data(r, repo, body)?["repository"].clone())
}

/// GitHub の今を読む。
pub fn observe(r: &dyn Runner, repo: &RepoKey, prs: &BTreeSet<u64>) -> Result<Observation> {
    parse(&graphql_data(r, repo, &request(repo, prs))?)
}

/// `commits` (merge の commit) を版のタグと既定の branch が含むかを比べ、`obs.contains` と `obs.default_branch_contains` に足す。
/// もう知っている組は問わない。
pub fn confirm(
    r: &dyn Runner,
    repo: &RepoKey,
    obs: &mut Observation,
    commits: &BTreeSet<String>,
    known: &mut Contains,
) -> Result<()> {
    let mut ask: Vec<(String, String, String)> = Vec::new();
    for t in &obs.tags {
        for c in commits {
            if t.commit != *c && !known.contains_key(&(t.commit.clone(), c.clone())) {
                ask.push((format!("refs/tags/{}", t.name), t.commit.clone(), c.clone()));
            }
        }
    }
    if !obs.default_branch.is_empty() && !obs.head_oid.is_empty() {
        let head_ref = format!("refs/heads/{}", obs.default_branch);
        for c in commits {
            if obs.head_oid != *c && !known.contains_key(&(obs.head_oid.clone(), c.clone())) {
                ask.push((head_ref.clone(), obs.head_oid.clone(), c.clone()));
            }
        }
    }
    if !ask.is_empty() {
        let pairs: Vec<(String, String)> = ask
            .iter()
            .map(|(qref, _, c)| (qref.clone(), c.clone()))
            .collect();
        let data = graphql(r, repo, &compare_request(repo, &pairs))?;
        for (i, (_, base_commit, c)) in ask.into_iter().enumerate() {
            // 基準 ref から見て merge の commit が後ろ (BEHIND) か同じなら、含む。ref がまだ見えなければ (付いた直後の写しの遅れ・消えた)、
            // 今の回は含まないとみるだけで控えない (控えると、見えるようになっても聞き直さない)
            if let Some(status) = data[format!("c{i}")]["compare"]["status"].as_str() {
                known.insert((base_commit, c), matches!(status, "BEHIND" | "IDENTICAL"));
            }
        }
    }
    let tags: BTreeSet<&str> = obs.tags.iter().map(|t| t.commit.as_str()).collect();
    let found: Vec<(String, String)> = known
        .iter()
        .filter(|((t, _), yes)| **yes && tags.contains(t.as_str()))
        .map(|(k, _)| k.clone())
        .collect();
    obs.contains.extend(found);
    if !obs.head_oid.is_empty() {
        for c in commits {
            if obs.head_oid == *c || known.get(&(obs.head_oid.clone(), c.clone())) == Some(&true) {
                obs.default_branch_contains.insert(c.clone());
            }
        }
    }
    Ok(())
}

/// 開いている PR 群について、最新 `base` への追従判定 (`base_sync`) と自動 `update-branch` ゼロトラスト第 2 親検証 (`base_contains`)
/// を 1 回の GraphQL `compare` バッチで行う。`known` に結果が既にある commit ペアは問い合わせを省く。
pub fn confirm_pr_bases(
    r: &dyn Runner,
    repo: &RepoKey,
    obs: &mut Observation,
    check_sync_prs: &BTreeSet<u64>,
    parent2_targets: &[(String, String, String)],
    known: &mut Contains,
) -> Result<()> {
    enum Ask {
        PrSync {
            pr: u64,
            head_oid: String,
            base_oid: String,
        },
        BaseContains {
            base_ref: String,
            base_oid: String,
            commit_oid: String,
        },
    }

    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut asks: Vec<(usize, Ask)> = Vec::new();
    let mut pair_index: HashMap<(String, String), usize> = HashMap::new();
    let mut add_pair = |qref: String, commit: String| -> usize {
        if let Some(&idx) = pair_index.get(&(qref.clone(), commit.clone())) {
            return idx;
        }
        let idx = pairs.len();
        pairs.push((qref.clone(), commit.clone()));
        pair_index.insert((qref, commit), idx);
        idx
    };

    // 1. 各 PR の head が base branch 先端を含むか (obs.prs と obs.open_prs の両方を対象にする)
    let mut sync_targets: Vec<(u64, String, String, String)> = Vec::new();
    for &pr_num in check_sync_prs {
        if let Some(p) = obs.prs.get(&pr_num) {
            if p.state != PrState::Open || p.base_ref.is_empty() || p.head_oid.is_empty() {
                continue;
            }
            if let Some(base_oid) = obs.base_oid_for(p) {
                sync_targets.push((
                    pr_num,
                    p.base_ref.clone(),
                    base_oid.to_owned(),
                    p.head_oid.clone(),
                ));
            }
        } else if let Some(p) = obs.open_prs.iter().find(|o| o.number == pr_num) {
            if p.base_ref.is_empty() || p.head_oid.is_empty() {
                continue;
            }
            let base_oid = p
                .base_head_oid
                .as_deref()
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    (p.base_ref == obs.default_branch && !obs.head_oid.is_empty())
                        .then_some(obs.head_oid.as_str())
                });
            if let Some(base_oid) = base_oid {
                sync_targets.push((
                    pr_num,
                    p.base_ref.clone(),
                    base_oid.to_owned(),
                    p.head_oid.clone(),
                ));
            }
        }
    }

    let mut sync_results: BTreeMap<u64, BaseSync> = BTreeMap::new();
    for (pr_num, base_ref, base_oid, head_oid) in sync_targets {
        if head_oid == base_oid {
            sync_results.insert(pr_num, BaseSync::UpToDate);
        } else if let Some(&yes) = known.get(&(head_oid.clone(), base_oid.clone())) {
            sync_results.insert(
                pr_num,
                if yes {
                    BaseSync::UpToDate
                } else {
                    BaseSync::Behind
                },
            );
        } else {
            let idx = add_pair(format!("refs/heads/{base_ref}"), head_oid.clone());
            asks.push((
                idx,
                Ask::PrSync {
                    pr: pr_num,
                    head_oid,
                    base_oid,
                },
            ));
        }
    }

    // 2. ゼロトラスト第 2 親検証: base_ref が parent2_oid を含むか
    for (base_ref, base_oid, commit_oid) in parent2_targets {
        if base_ref.is_empty() || base_oid.is_empty() || commit_oid.is_empty() {
            continue;
        }
        if commit_oid == base_oid
            || known.get(&(base_oid.clone(), commit_oid.clone())) == Some(&true)
        {
            obs.base_contains
                .insert((base_ref.clone(), commit_oid.clone()));
        } else if known.get(&(base_oid.clone(), commit_oid.clone())) == Some(&false) {
            // 既に base 履歴外と確定済み
        } else {
            let idx = add_pair(format!("refs/heads/{base_ref}"), commit_oid.clone());
            asks.push((
                idx,
                Ask::BaseContains {
                    base_ref: base_ref.clone(),
                    base_oid: base_oid.clone(),
                    commit_oid: commit_oid.clone(),
                },
            ));
        }
    }

    if !pairs.is_empty() {
        let data = graphql(r, repo, &compare_request(repo, &pairs))?;
        for (idx, ask) in asks {
            let cmp = &data[format!("c{idx}")]["compare"];
            let Some(status) = cmp["status"].as_str() else {
                continue;
            };
            let observed_base = cmp["baseTarget"]["oid"].as_str().filter(|s| !s.is_empty());
            let observed_head = cmp["headTarget"]["oid"].as_str().filter(|s| !s.is_empty());
            match ask {
                Ask::PrSync {
                    pr,
                    head_oid,
                    base_oid,
                } => {
                    if observed_head.is_some_and(|ht| ht != head_oid) {
                        continue;
                    }
                    // base ref (refs/heads/<base_ref>) に対して headRef (pr.head_oid) が AHEAD / IDENTICAL なら追従済み
                    let up_to_date = matches!(status, "AHEAD" | "IDENTICAL");
                    sync_results.insert(
                        pr,
                        if up_to_date {
                            BaseSync::UpToDate
                        } else {
                            BaseSync::Behind
                        },
                    );
                    if let Some(bt) = observed_base {
                        known.insert((head_oid.clone(), bt.to_owned()), up_to_date);
                        if bt == base_oid || up_to_date {
                            known.insert((head_oid, base_oid), up_to_date);
                        }
                    } else {
                        known.insert((head_oid, base_oid), up_to_date);
                    }
                }
                Ask::BaseContains {
                    base_ref,
                    base_oid,
                    commit_oid,
                } => {
                    if observed_head.is_some_and(|ht| ht != commit_oid) {
                        continue;
                    }
                    // base ref に対して headRef (parent2) が BEHIND / IDENTICAL なら base 履歴上にある
                    let in_base = matches!(status, "BEHIND" | "IDENTICAL");
                    if in_base {
                        obs.base_contains
                            .insert((base_ref.clone(), commit_oid.clone()));
                    }
                    if let Some(bt) = observed_base {
                        known.insert((bt.to_owned(), commit_oid.clone()), in_base);
                        if bt == base_oid {
                            known.insert((base_oid, commit_oid), in_base);
                        }
                    } else {
                        known.insert((base_oid, commit_oid), in_base);
                    }
                }
            }
        }
    }

    for (pr_num, sync) in sync_results {
        if let Some(p) = obs.prs.get_mut(&pr_num) {
            p.base_sync = sync;
        }
        if let Some(p) = obs.open_prs.iter_mut().find(|o| o.number == pr_num) {
            p.base_sync = sync;
        }
    }
    Ok(())
}

/// 指定した workflow の直近 run を `gh run list` で読む (`workflow-dispatch` / `release_workflow` 確認用)。
pub fn observe_workflow_runs(
    r: &dyn Runner,
    repo: &RepoKey,
    workflow: &str,
) -> Result<Vec<WorkflowRunObs>> {
    let out = r.run(
        &Cmd::new("gh")
            .args([
                "run",
                "list",
                "--repo",
                &repo.to_string(),
                "--workflow",
                workflow,
                "--limit",
                "10",
                "--json",
                "workflowName,headBranch,headSha,event,status,conclusion,createdAt,url",
            ])
            .timeout(TIMEOUT),
    )?;
    if !out.success() {
        return Err(Error::failure(format!(
            "gh run list --workflow {workflow} --repo {repo} が落ちました: {}",
            if out.timed_out {
                "時間切れ".to_owned()
            } else {
                clean(first_line(&out.stderr), TEXT_MAX)
            }
        )));
    }
    let v: Value = serde_json::from_str(out.stdout.trim())
        .map_err(|e| Error::failure(format!("gh run list の出力を読めません: {e}")))?;
    let mut runs = Vec::new();
    for item in v.as_array().into_iter().flatten() {
        let status = item["status"].as_str().unwrap_or_default();
        let conclusion = item["conclusion"].as_str().unwrap_or_default();
        let result = if status.eq_ignore_ascii_case("completed") {
            match conclusion.to_ascii_lowercase().as_str() {
                "success" | "skipped" | "neutral" => CheckResult::Pass,
                _ => CheckResult::Fail,
            }
        } else {
            CheckResult::Pending
        };
        runs.push(WorkflowRunObs {
            workflow: text(&item["workflowName"]).unwrap_or_else(|| workflow.to_owned()),
            head_branch: text(&item["headBranch"]),
            head_sha: text(&item["headSha"]),
            event: text(&item["event"]),
            result,
            created_at: time(&item["createdAt"]),
            url: text(&item["url"]),
        });
    }
    Ok(runs)
}

/// `data` (`viewer` + `repository`) または `data.repository` を [`Observation`] にする。
pub fn parse(root: &Value) -> Result<Observation> {
    let (viewer_login, v) = if root["repository"].is_object() {
        (text(&root["viewer"]["login"]), &root["repository"])
    } else {
        (text(&root["viewer"]["login"]), root)
    };
    let need = |what: &str| Error::failure(format!("GitHub の答えに {what} がありません"));
    let head = &v["defaultBranchRef"];
    let head_target = &head["target"];
    let (head_checks, head_checks_truncated) = parse_checks(head_target);
    let config = if v["config"].is_null() {
        RepoConfigSource::Absent
    } else if v["config"]["isTruncated"].as_bool() == Some(true) {
        return Err(Error::failure(format!("{REPO_CONFIG} が大きすぎます")));
    } else if let Some(raw) = v["config"]["text"].as_str() {
        RepoConfigSource::Present(raw.to_owned())
    } else {
        RepoConfigSource::InvalidObject
    };
    let meta = RepoMeta {
        visibility: v["visibility"]
            .as_str()
            .and_then(RepoVisibility::from_graphql),
        is_fork: v["isFork"].as_bool(),
    };
    let mut obs = Observation {
        viewer_login,
        url: text(&v["url"]).unwrap_or_default(),
        meta,
        default_branch: text(&head["name"]).ok_or_else(|| need("既定の branch"))?,
        head_oid: text(&head_target["oid"]).ok_or_else(|| need("既定の branch の commit"))?,
        head_tree_oid: text(&head_target["tree"]["oid"]),
        head_committed_at: time(&head_target["committedDate"]),
        head_checks,
        head_checks_truncated,
        default_method: match v["viewerDefaultMergeMethod"].as_str() {
            Some("MERGE") => Some(MergeMethod::Merge),
            Some("SQUASH") => Some(MergeMethod::Squash),
            Some("REBASE") => Some(MergeMethod::Rebase),
            _ => None,
        },
        config,
        ..Observation::default()
    };
    for (key, m) in [
        ("mergeCommitAllowed", MergeMethod::Merge),
        ("squashMergeAllowed", MergeMethod::Squash),
        ("rebaseMergeAllowed", MergeMethod::Rebase),
    ] {
        if v[key].as_bool() == Some(true) {
            obs.allowed_methods.push(m);
        }
    }
    // 版のタグだけを残す。CI の付けるタグが多い repo でも、版の名前で絞った側に残る
    let mut seen = BTreeSet::new();
    let mut seen_pre = BTreeSet::new();
    for list in ["versions", "tags"] {
        for t in nodes(&v[list]) {
            let Some(name) = text(&t["name"]) else {
                continue;
            };
            let target = &t["target"];
            let commit = match target["__typename"].as_str() {
                Some("Commit") => text(&target["oid"]),
                // 注釈つきのタグ
                Some("Tag") => text(&target["target"]["oid"]),
                _ => None,
            };
            let Some(commit) = commit else {
                continue;
            };
            if is_version_tag(&name) {
                if seen.insert(name.clone()) {
                    obs.tags.push(TagObs { name, commit });
                }
            } else if is_any_prerelease_tag(&name) && seen_pre.insert(name.clone()) {
                obs.prerelease_tags.push(TagObs { name, commit });
            }
        }
    }
    for rel in nodes(&v["releases"]) {
        if let Some(tag_name) = text(&rel["tagName"]) {
            obs.releases.push(ReleaseObs {
                tag_name,
                is_draft: rel["isDraft"].as_bool().unwrap_or(false),
                is_prerelease: rel["isPrerelease"].as_bool().unwrap_or(false),
            });
        }
    }
    for p in nodes(&v["open"]) {
        let last_commit = nodes(&p["commits"]).next().unwrap_or(&Value::Null);
        let commit_obj = &last_commit["commit"];
        let (checks, checks_truncated) = parse_checks(commit_obj);
        let (head_commit_oid, head_parent_count, head_parents) = parse_commit_parents(commit_obj);
        obs.open_prs.push(OpenPr {
            number: p["number"].as_u64().ok_or_else(|| need("PR の番号"))?,
            url: text(&p["url"]).unwrap_or_default(),
            title: text(&p["title"]).unwrap_or_default(),
            is_draft: p["isDraft"].as_bool().unwrap_or(false),
            is_cross_repository: p["isCrossRepository"].as_bool(),
            base_ref: text(&p["baseRefName"]).unwrap_or_default(),
            base_head_oid: text(&p["baseRef"]["target"]["oid"]),
            head_ref: text(&p["headRefName"]).unwrap_or_default(),
            head_oid: text(&p["headRefOid"]).unwrap_or_default(),
            head_commit_oid,
            head_parent_count,
            head_parents,
            head_tree_oid: text(&commit_obj["tree"]["oid"]),
            mergeable: parse_mergeable(&p["mergeable"]),
            merge_state: parse_merge_state(&p["mergeStateStatus"]),
            review: parse_review(&p["reviewDecision"]),
            author: parse_author(&p["author"]),
            labels: nodes(&p["labels"])
                .filter_map(|l| text(&l["name"]))
                .collect(),
            files: nodes(&p["files"])
                .filter_map(|f| text(&f["path"]))
                .collect(),
            files_truncated: p["files"]["pageInfo"]["hasNextPage"].as_bool() == Some(true),
            checks,
            checks_truncated,
            timeline: parse_timeline(p, last_commit),
            base_sync: BaseSync::Unknown,
        });
    }
    for p in nodes(&v["recentMerged"]) {
        if let Some(mp) = parse_merged_pr(p) {
            obs.recent_merged.push(mp);
        }
    }
    for (key, p) in v.as_object().into_iter().flatten() {
        if key.starts_with("pr_") && p.is_object() {
            let pr = parse_pr(p).ok_or_else(|| need("PR の欄"))?;
            obs.prs.insert(pr.number, pr);
        }
    }
    Ok(obs)
}

/// プレリリースの SemVer タグか (`v1.2.3-rc.1` や `1.2.3-alpha.1` など。CI の `<名前>-<hash>` は含めない)。
fn is_any_prerelease_tag(name: &str) -> bool {
    let tail = name.rsplit(['/', '@']).next().unwrap_or(name);
    SemVer::parse_prerelease_tag(tail, "v").is_some()
        || SemVer::parse_prerelease_tag(tail, "").is_some()
}

fn parse_author(a: &Value) -> Option<String> {
    let login = text(&a["login"])?;
    if a["__typename"].as_str() == Some("Bot") && !login.ends_with("[bot]") {
        Some(format!("{login}[bot]"))
    } else {
        Some(login)
    }
}

fn parse_mergeable(v: &Value) -> Mergeable {
    match v.as_str() {
        Some("MERGEABLE") => Mergeable::Yes,
        Some("CONFLICTING") => Mergeable::Conflicting,
        _ => Mergeable::Unknown,
    }
}

fn parse_merge_state(v: &Value) -> MergeState {
    match v.as_str() {
        Some("CLEAN" | "HAS_HOOKS" | "UNSTABLE" | "DRAFT") => MergeState::Open,
        Some("BLOCKED") => MergeState::Blocked,
        Some("BEHIND") => MergeState::Behind,
        Some("DIRTY") => MergeState::Dirty,
        _ => MergeState::Unknown,
    }
}

fn parse_review(v: &Value) -> Review {
    match v.as_str() {
        Some("CHANGES_REQUESTED") => Review::ChangesRequested,
        Some("REVIEW_REQUIRED") => Review::Required,
        _ => Review::Fine,
    }
}

/// commit の check (check に現れない workflow の run も) と、全部は読めていないか。
fn parse_checks(commit: &Value) -> (Vec<CheckObs>, bool) {
    let contexts = &commit["statusCheckRollup"]["contexts"];
    let suites = &commit["checkSuites"];
    let shown = latest(nodes(contexts).filter_map(parse_check));
    let hidden = hidden_runs(suites, &shown);
    let more = |v: &Value| v["pageInfo"]["hasNextPage"].as_bool() == Some(true);
    (
        shown.into_iter().map(|(_, c)| c).chain(hidden).collect(),
        more(contexts) || more(suites) || !suites["nodes"].is_array(),
    )
}

/// check に現れない workflow の run を、check 1 つの形にする。`shown` は、数える check とその suite の id。
///
/// `statusCheckRollup` は出ている check だけを数えるので、順番待ち (concurrency) で job がまだ無い run・次の job を出す前の run・job を出さずに
/// 終わった run (始まる前の取り消し・workflow の誤り) があっても、ほかの check が通っていれば通って見える。
///
/// - run の check がもう同じこと (済んでいない・落ちた) を言っていれば足さない。止めない check (`advisory_checks`) は check の名前で見分けるので、
///   run の結果を足すと止まってしまう
/// - 済んでいない run は全部数える。後から来た run (関係の無い label で起きて、job を全部飛ばしたものなど) が先に済んでも、前の run は済んでいない
/// - 終わった run は、同じ workflow とイベントの最後のものだけを見る (取り消された前の run に引きずられない)。`pull_request_target` は見ない:
///   workflow が base の側のもの (label 付けなど) なので、job を出さずに終わっても、この commit の CI が走らなかったことにはならない
/// - Actions でない app の suite (`workflowRun` が null) は見ない。check を出さない app の suite は、ずっと終わらない
fn hidden_runs(suites: &Value, shown: &[(Option<&str>, CheckObs)]) -> Vec<CheckObs> {
    let counted: Vec<&Value> = nodes(suites)
        .filter(|s| {
            let event = s["workflowRun"]["event"].as_str();
            event.is_some_and(|e| ROLLUP_EVENTS.contains(&e))
        })
        .collect();
    let told: HashSet<(Option<&str>, CheckResult)> =
        shown.iter().map(|(id, c)| (*id, c.result)).collect();
    counted
        .iter()
        .filter(|suite| match result_of(suite) {
            CheckResult::Pass => false,
            CheckResult::Pending => true,
            CheckResult::Fail => {
                let run = &suite["workflowRun"];
                let replaced = counted.iter().map(|s| &s["workflowRun"]).any(|r| {
                    r["workflow"]["id"] == run["workflow"]["id"]
                        && r["event"] == run["event"]
                        && r["runNumber"].as_u64() > run["runNumber"].as_u64()
                });
                run["event"] != "pull_request_target" && !replaced
            }
        })
        .filter(|suite| !told.contains(&(suite["id"].as_str(), result_of(suite))))
        .map(|suite| CheckObs {
            workflow: text(&suite["workflowRun"]["workflow"]["name"]),
            name: run_state(suite).to_owned(),
            result: result_of(suite),
            started_at: None,
            finished_at: None,
        })
        .collect()
}

// dotfiles-ref.LINT.IfChange(mq-run-states)
/// check に現れない run の今。人に見せる字で、`advisory_checks` に書ける check の名前でもある (`<workflow> / 取り消し`)。
fn run_state(suite: &Value) -> &'static str {
    match (suite["status"].as_str(), suite["conclusion"].as_str()) {
        (Some("IN_PROGRESS"), _) => "実行中",
        (Some("COMPLETED"), Some("CANCELLED")) => "取り消し",
        (Some("COMPLETED"), Some("ACTION_REQUIRED")) => "承認待ち",
        (Some("COMPLETED"), _) => "失敗",
        _ => "順番待ち",
    }
}
// dotfiles-ref.LINT.ThenChange(nix/README.md:mq-run-states, nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml:mq-run-states)

/// check run か check suite の結果。
fn result_of(v: &Value) -> CheckResult {
    match (v["status"].as_str(), v["conclusion"].as_str()) {
        (Some("COMPLETED"), Some("SUCCESS" | "SKIPPED" | "NEUTRAL")) => CheckResult::Pass,
        // 失敗・時間切れ・取り消し・人の手待ちなど
        (Some("COMPLETED"), _) => CheckResult::Fail,
        _ => CheckResult::Pending,
    }
}

fn parse_merged_pr(p: &Value) -> Option<MergedPr> {
    let last_commit = nodes(&p["commits"]).next().unwrap_or(&Value::Null);
    let (head_checks, head_checks_truncated) = parse_checks(&last_commit["commit"]);
    let mc = &p["mergeCommit"];
    let merge_commit = text(&mc["oid"]).map(|oid| MergeCommitObs {
        oid,
        tree_oid: text(&mc["tree"]["oid"]),
        parents: nodes(&mc["parents"])
            .filter_map(|par| {
                let (checks, checks_truncated) = parse_checks(par);
                Some(ParentCommitObs {
                    oid: text(&par["oid"])?,
                    tree_oid: text(&par["tree"]["oid"]),
                    checks,
                    checks_truncated,
                })
            })
            .collect(),
    });
    Some(MergedPr {
        number: p["number"].as_u64()?,
        url: text(&p["url"]).unwrap_or_default(),
        title: text(&p["title"]).unwrap_or_default(),
        is_cross_repository: p["isCrossRepository"].as_bool(),
        base_ref: text(&p["baseRefName"]).unwrap_or_default(),
        head_ref: text(&p["headRefName"]).unwrap_or_default(),
        head_oid: text(&p["headRefOid"]).unwrap_or_default(),
        head_tree_oid: text(&last_commit["commit"]["tree"]["oid"]),
        author: parse_author(&p["author"]),
        labels: nodes(&p["labels"])
            .filter_map(|l| text(&l["name"]))
            .collect(),
        merged_at: time(&p["mergedAt"]),
        files: nodes(&p["files"])
            .filter_map(|f| text(&f["path"]))
            .collect(),
        files_truncated: p["files"]["pageInfo"]["hasNextPage"].as_bool() == Some(true),
        head_checks,
        head_checks_truncated,
        merge_commit,
        timeline: parse_timeline(p, last_commit),
    })
}

fn parse_timeline(pr: &Value, last_commit: &Value) -> MirrorTimeline {
    let mut labeled_events = Vec::new();
    let mut latest_force_push_at: Option<Timestamp> = None;
    for node in nodes(&pr["timelineItems"]) {
        match node["__typename"].as_str() {
            Some("LabeledEvent") => {
                if let (Some(label), Some(created_at)) =
                    (text(&node["label"]["name"]), time(&node["createdAt"]))
                {
                    let actor_v = &node["actor"];
                    let actor = parse_author(actor_v);
                    // GitHub GraphQL で人間ユーザーは __typename == "User" (Bot・Mannequin・Organization 等は弾く)
                    let actor_is_user = actor_v["__typename"].as_str() == Some("User");
                    labeled_events.push(LabeledEventObs {
                        label,
                        actor,
                        actor_is_user,
                        created_at,
                    });
                }
            }
            Some("HeadRefForcePushedEvent") => {
                if let Some(at) = time(&node["createdAt"]) {
                    latest_force_push_at = Some(latest_force_push_at.map_or(at, |old| old.max(at)));
                }
            }
            _ => {}
        }
    }
    let commit = &last_commit["commit"];
    MirrorTimeline {
        labeled_events,
        latest_force_push_at,
        latest_commit_pushed_at: time(&commit["pushedDate"]),
        latest_commit_committed_at: time(&commit["committedDate"]),
    }
}

fn parse_commit_parents(commit: &Value) -> (Option<String>, Option<u64>, Vec<String>) {
    let oid = text(&commit["oid"]);
    let parents_obj = &commit["parents"];
    let count = parents_obj["totalCount"].as_u64();
    let parents: Vec<String> = nodes(parents_obj)
        .filter_map(|par| text(&par["oid"]))
        .collect();
    (oid, count, parents)
}

fn parse_pr(p: &Value) -> Option<PrObs> {
    let last_commit = nodes(&p["commits"]).next().unwrap_or(&Value::Null);
    let commit_obj = &last_commit["commit"];
    let (checks, checks_truncated) = parse_checks(commit_obj);
    let (head_commit_oid, head_parent_count, head_parents) = parse_commit_parents(commit_obj);
    Some(PrObs {
        number: p["number"].as_u64()?,
        url: text(&p["url"]).unwrap_or_default(),
        title: text(&p["title"]).unwrap_or_default(),
        state: match p["state"].as_str()? {
            "OPEN" => PrState::Open,
            "MERGED" => PrState::Merged,
            _ => PrState::Closed,
        },
        is_draft: p["isDraft"].as_bool().unwrap_or(false),
        is_cross_repository: p["isCrossRepository"].as_bool(),
        base_ref: text(&p["baseRefName"]).unwrap_or_default(),
        base_head_oid: text(&p["baseRef"]["target"]["oid"]),
        head_ref: text(&p["headRefName"]).unwrap_or_default(),
        head_oid: text(&p["headRefOid"])?,
        head_commit_oid,
        head_parent_count,
        head_parents,
        head_tree_oid: text(&commit_obj["tree"]["oid"]),
        mergeable: parse_mergeable(&p["mergeable"]),
        merge_state: parse_merge_state(&p["mergeStateStatus"]),
        review: parse_review(&p["reviewDecision"]),
        author: parse_author(&p["author"]),
        merge_commit: text(&p["mergeCommit"]["oid"]),
        merged_at: time(&p["mergedAt"]),
        checks,
        checks_truncated,
        labels: nodes(&p["labels"])
            .filter_map(|l| text(&l["name"]))
            .collect(),
        timeline: parse_timeline(p, last_commit),
        base_sync: BaseSync::Unknown,
    })
}

/// check 1 つと、重なりを見る鍵 (workflow・起こしたイベント・名前)・suite の id。
fn parse_check(c: &Value) -> Option<(String, Option<&str>, CheckObs)> {
    if c["__typename"] == "StatusContext" {
        let name = text(&c["context"])?;
        let result = match c["state"].as_str() {
            Some("SUCCESS") => CheckResult::Pass,
            Some("PENDING" | "EXPECTED") => CheckResult::Pending,
            _ => CheckResult::Fail,
        };
        let at = time(&c["createdAt"]);
        return Some((
            format!("status//{name}"),
            None,
            CheckObs {
                workflow: None,
                name,
                result,
                started_at: at,
                finished_at: at,
            },
        ));
    }
    let name = text(&c["name"])?;
    let run = &c["checkSuite"]["workflowRun"];
    let workflow = text(&run["workflow"]["name"]);
    let key = format!(
        "run/{}/{}/{name}",
        workflow.as_deref().unwrap_or_default(),
        run["event"].as_str().unwrap_or_default()
    );
    Some((
        key,
        c["checkSuite"]["id"].as_str(),
        CheckObs {
            workflow,
            name,
            result: result_of(c),
            started_at: time(&c["startedAt"]),
            finished_at: time(&c["completedAt"]),
        },
    ))
}

/// 同じ鍵の check は最後に始まったものだけを残す (流し直した・取り消された前の回で落とさない)。順は初めに出た順。`T` は check に添えた値で、
/// check と一緒に残る。
fn latest<T>(checks: impl Iterator<Item = (String, T, CheckObs)>) -> Vec<(T, CheckObs)> {
    // 始まりの時刻の無い待ちは、これから流す回なので、いちばん新しい
    let start = |c: &CheckObs| match (c.started_at, c.result) {
        (Some(t), _) => (1, t.secs, t.nanos),
        (None, CheckResult::Pending) => (2, 0, 0),
        (None, _) => (0, 0, 0),
    };
    let mut out: Vec<(String, (T, CheckObs))> = Vec::new();
    for (key, with, c) in checks {
        match out.iter_mut().find(|(k, _)| *k == key) {
            None => out.push((key, (with, c))),
            Some((_, old)) if start(&c) >= start(&old.1) => *old = (with, c),
            Some(_) => {}
        }
    }
    out.into_iter().map(|(_, kept)| kept).collect()
}

/// PR の check のまとめ (`advisory` の失敗は数えない)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckSummary {
    /// 数えた check の数 (advisory も)。
    pub total: usize,
    /// 通った必須 check の数 (`advisory` を除く)。
    pub pass: usize,
    pub failed: Vec<String>,
    pub pending: Vec<String>,
    /// 最後に終わった check の時刻。
    pub last_finished: Option<Timestamp>,
}

/// check の並びをまとめる (`advisory` の失敗・待ちは数えない)。
pub fn summarize_checks(checks: &[CheckObs], advisory: &[String]) -> CheckSummary {
    let mut s = CheckSummary {
        total: checks.len(),
        ..CheckSummary::default()
    };
    for c in checks {
        s.last_finished = s.last_finished.max(c.finished_at);
        if advisory.iter().any(|a| c.is(a)) {
            continue;
        }
        match c.result {
            CheckResult::Pass => s.pass += 1,
            CheckResult::Pending => s.pending.push(c.label()),
            CheckResult::Fail => s.failed.push(c.label()),
        }
    }
    s
}

impl PrObs {
    pub fn check_summary(&self, advisory: &[String]) -> CheckSummary {
        summarize_checks(&self.checks, advisory)
    }
}

/// GitHub 由来の文 (check の名前・誤りの文など) を、知らせと控えに入れる形にする: 制御文字と改行を空白に、`<` `>` を別の字にし (端末へ
/// 送る文の札 `</hc>` を閉じさせない)、`max` 字で切る。PR の題や check のログのような長い文は入れない (会話に、よその人の書いた指示を
/// 流し込まない)。
pub fn clean(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in s.chars() {
        if c.is_control() || c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if out.chars().count() + usize::from(space) >= max {
            out.push('…');
            return out;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(match c {
            '<' => '‹',
            '>' => '›',
            c => c,
        });
    }
    out
}

fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(ToOwned::to_owned)
}

fn time(v: &Value) -> Option<Timestamp> {
    v.as_str().and_then(|t| parse_time(t).ok())
}

fn nodes(v: &Value) -> impl Iterator<Item = &Value> {
    v["nodes"].as_array().into_iter().flatten()
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 問いは 1 回で、見る PR を `pr_<番号>` で聞き、stdin から渡す。github.com でない host には --hostname を付ける
    //! - 無い PR は入らず、ほかの誤り (権限・上限・repo が無い) は全体の失敗にする
    //! - 版のタグは注釈つき・軽いタグのどちらも commit にし、CI の付けるタグを落とす
    //! - check は workflow と名前で見分け、流し直しは最後の回だけを見る。SKIPPED・NEUTRAL は通り、取り消しは落ちた扱い
    //! - 出ている check に現れない workflow の run (順番待ち・job の合間・始まる前の取り消し) を、check 1 つとして足す。check に現れている run・
    //!   Actions でない app の suite・commit の合否に入らないイベントの run は足さない。全部は読めなければ、そう印を付ける
    //! - タグが commit を含むかは、知らない組だけを 1 回で聞く。タグがまだ見えなかった組は控えず、次に聞き直す

    use super::*;
    use crate::testutil::{Fake, at, fail, ok};

    fn repo() -> RepoKey {
        RepoKey::parse("owner/demo-repo").unwrap()
    }

    fn prs(list: &[u64]) -> BTreeSet<u64> {
        list.iter().copied().collect()
    }

    /// 2026-12 に github.com の public な repo で受けた答えの形 (値は作り物。`~x` は字 x を 40 個並べた SHA)。
    const ANSWER: &str = r#"{
        "url": "https://github.com/owner/demo-repo",
        "defaultBranchRef": {"name": "main", "target": {"oid": "~f", "committedDate": "2026-11-16T00:59:00Z"}},
        "viewerDefaultMergeMethod": "SQUASH",
        "mergeCommitAllowed": false,
        "squashMergeAllowed": true,
        "rebaseMergeAllowed": true,
        "tags": {"nodes": [
            {"name": "win-runner-0a1b2c3d4e5f", "target": {"__typename": "Commit", "oid": "~9"}},
            {"name": "v1.2.0", "target": {"__typename": "Tag", "oid": "~8", "target": {"oid": "~7"}}}
        ]},
        "versions": {"nodes": [
            {"name": "v1.2.0", "target": {"__typename": "Tag", "oid": "~8", "target": {"oid": "~7"}}},
            {"name": "v1.2.0-rc.1", "target": {"__typename": "Commit", "oid": "~5"}},
            {"name": "v1.1.0", "target": {"__typename": "Commit", "oid": "~6"}}
        ]},
        "open": {"nodes": [
            {"number": 30, "isCrossRepository": false, "headRefName": "chore/release-v1-3-0", "files": {"nodes": [{"path": "CHANGELOG.md"}]}},
            {"number": 31, "isCrossRepository": false, "headRefName": "feat/x", "files": {"nodes": [{"path": "src/a.rs"}]}}
        ]},
        "config": {"text": "schema = 1\n", "isTruncated": false},
        "pr_12": {
            "number": 12, "url": "https://github.com/owner/demo-repo/pull/12", "state": "OPEN", "isDraft": false,
            "isCrossRepository": false, "author": {"__typename": "User", "login": "example-user"},
            "baseRefName": "main", "headRefName": "feat/a", "headRefOid": "~a",
            "mergeable": "MERGEABLE", "mergeStateStatus": "UNSTABLE", "reviewDecision": null,
            "mergedAt": null, "mergeCommit": null,
            "commits": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {
                "pageInfo": {"hasNextPage": false},
                "nodes": [
                    {"__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "CANCELLED",
                     "startedAt": "2026-11-16T01:00:00Z", "completedAt": "2026-11-16T01:01:00Z",
                     "checkSuite": {"id": "CS_1", "workflowRun": {"event": "pull_request", "workflow": {"name": "ci"}}}},
                    {"__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "SUCCESS",
                     "startedAt": "2026-11-16T01:02:00Z", "completedAt": "2026-11-16T01:03:00Z",
                     "checkSuite": {"id": "CS_2", "workflowRun": {"event": "pull_request", "workflow": {"name": "ci"}}}},
                    {"__typename": "CheckRun", "name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED",
                     "startedAt": "2026-11-16T01:00:00Z", "completedAt": "2026-11-16T01:00:00Z",
                     "checkSuite": {"id": "CS_2", "workflowRun": {"event": "pull_request", "workflow": {"name": "ci"}}}},
                    {"__typename": "CheckRun", "name": "scan", "status": "COMPLETED", "conclusion": "FAILURE",
                     "startedAt": "2026-11-16T01:00:00Z", "completedAt": "2026-11-16T01:00:30Z",
                     "checkSuite": {"id": "CS_3", "workflowRun": {"event": "pull_request_target", "workflow": {"name": "audit"}}}},
                    {"__typename": "CheckRun", "name": "build", "status": "IN_PROGRESS", "conclusion": null,
                     "startedAt": "2026-11-16T01:00:00Z", "completedAt": null,
                     "checkSuite": {"id": "CS_4", "workflowRun": null}},
                    {"__typename": "StatusContext", "context": "deploy/preview", "state": "PENDING",
                     "createdAt": "2026-11-16T01:00:00Z"}
                ]
            }}, "checkSuites": {
                "pageInfo": {"hasNextPage": false},
                "nodes": [
                    {"id": "CS_0", "status": "QUEUED", "conclusion": null, "workflowRun": null},
                    {"id": "CS_1", "status": "COMPLETED", "conclusion": "CANCELLED",
                     "workflowRun": {"event": "pull_request", "runNumber": 1, "workflow": {"id": "W_1", "name": "ci"}}},
                    {"id": "CS_2", "status": "COMPLETED", "conclusion": "SUCCESS",
                     "workflowRun": {"event": "pull_request", "runNumber": 2, "workflow": {"id": "W_1", "name": "ci"}}},
                    {"id": "CS_3", "status": "COMPLETED", "conclusion": "FAILURE",
                     "workflowRun": {"event": "pull_request_target", "runNumber": 7, "workflow": {"id": "W_2", "name": "audit"}}},
                    {"id": "CS_4", "status": "IN_PROGRESS", "conclusion": null, "workflowRun": null}
                ]
            }}}]}
        }
    }"#;

    fn answer() -> Value {
        let mut text = ANSWER.to_owned();
        for c in "0123456789abcdef".chars() {
            text = text.replace(&format!("~{c}"), &c.to_string().repeat(40));
        }
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn request_asks_each_pr_once() {
        let v = request(&repo(), &prs(&[12, 13]));
        let q = v["query"].as_str().unwrap();
        for want in [
            "pr_12:pullRequest(number:12){...Pr}",
            "pr_13:pullRequest(number:13){...Pr}",
            "HEAD:.pjp/mq.toml",
            "query:\".\"",
            "fragment Pr on PullRequest",
        ] {
            assert!(q.contains(want), "{want}: {q}");
        }
        assert_eq!(
            v["variables"],
            json!({"owner": "owner", "name": "demo-repo"})
        );
        // 括弧の数が合う (文の組み立ての間違い)
        assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");
        let none = request(&repo(), &prs(&[]));
        assert!(!none["query"].as_str().unwrap().contains("...Pr"));
    }

    #[test]
    fn reads_the_answer() {
        let obs = parse(&answer()).unwrap();
        assert_eq!(
            (obs.default_branch.as_str(), obs.head_oid),
            ("main", "f".repeat(40))
        );
        assert_eq!(
            obs.head_committed_at,
            parse_time("2026-11-16T00:59:00Z").ok()
        );
        assert_eq!(
            obs.allowed_methods,
            [MergeMethod::Squash, MergeMethod::Rebase]
        );
        assert_eq!(obs.default_method, Some(MergeMethod::Squash));
        let tags: Vec<(&str, &str)> = obs
            .tags
            .iter()
            .map(|t| (t.name.as_str(), &t.commit[..1]))
            .collect();
        assert_eq!(tags, [("v1.2.0", "7"), ("v1.1.0", "6")]);
        assert_eq!(obs.open_prs.len(), 2);
        assert_eq!(
            obs.config,
            RepoConfigSource::Present("schema = 1\n".to_owned())
        );
        assert_eq!(obs.meta, RepoMeta::default());
        let pr = &obs.prs[&12];
        assert_eq!(
            (pr.state, pr.mergeable, pr.merge_state),
            (PrState::Open, Mergeable::Yes, MergeState::Open)
        );
        let results: Vec<(String, CheckResult)> =
            pr.checks.iter().map(|c| (c.label(), c.result)).collect();
        assert_eq!(
            results,
            [
                ("ci / test".to_owned(), CheckResult::Pass),
                ("ci / docs".to_owned(), CheckResult::Pass),
                ("audit / scan".to_owned(), CheckResult::Fail),
                ("build".to_owned(), CheckResult::Pending),
                ("deploy/preview".to_owned(), CheckResult::Pending),
            ]
        );
        let sum = pr.check_summary(&["audit / scan".to_owned(), "build".to_owned()]);
        assert_eq!((sum.total, sum.failed.len()), (5, 0));
        assert_eq!(sum.pending, ["deploy/preview"]);
        // 名前だけでも当たる
        assert!(pr.check_summary(&["scan".to_owned()]).failed.is_empty());
        assert_eq!(pr.check_summary(&[]).failed, ["audit / scan"]);
        assert_eq!(sum.last_finished, parse_time("2026-11-16T01:03:00Z").ok());
        assert!(!pr.checks_truncated);
    }

    /// 出ている check: run の番号・名前・status・conclusion (null は空の字)。
    type Shown = (u64, &'static str, &'static str, &'static str);
    /// workflow の run: 番号 (suite の id と、workflow ごとの通し番号を兼ねる)・workflow・イベント・status・conclusion (null は空の字)。
    type Run = (u64, &'static str, &'static str, &'static str, &'static str);

    /// 既定の branch の先頭の commit に、check と run を置いて読む。
    fn head_with(checks: &[Shown], runs: &[Run]) -> Observation {
        let or_null = |s: &str| {
            if s.is_empty() { Value::Null } else { json!(s) }
        };
        let run = |n: u64| {
            let (_, workflow, event, ..) = runs.iter().find(|r| r.0 == n).unwrap();
            json!({"event": event, "runNumber": n, "workflow": {"id": format!("W_{workflow}"), "name": workflow}})
        };
        let mut a = answer();
        let head = &mut a["defaultBranchRef"]["target"];
        head["statusCheckRollup"]["contexts"] = json!({
            "pageInfo": {"hasNextPage": false},
            "nodes": checks.iter().map(|(n, name, status, conclusion)| json!({
                "__typename": "CheckRun", "name": name, "status": status, "conclusion": or_null(conclusion),
                "startedAt": "2026-11-16T01:00:00Z", "completedAt": null,
                "checkSuite": {"id": format!("CS_{n}"), "workflowRun": run(*n)},
            })).collect::<Vec<_>>(),
        });
        head["checkSuites"] = json!({
            "pageInfo": {"hasNextPage": false},
            "nodes": runs.iter().map(|(n, _, _, status, conclusion)| json!({
                "id": format!("CS_{n}"), "status": status, "conclusion": or_null(conclusion), "workflowRun": run(*n),
            })).collect::<Vec<_>>(),
        });
        let obs = parse(&a).unwrap();
        assert!(!obs.head_checks_truncated);
        obs
    }

    /// 待っている check と、落ちた check の名前。
    fn open_checks(obs: &Observation, advisory: &[&str]) -> (Vec<String>, Vec<String>) {
        let sum = obs.head_check_summary(&own(advisory));
        (sum.pending, sum.failed)
    }

    fn own(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn runs_that_no_check_shows_are_added_as_one_check() {
        struct Case {
            name: &'static str,
            checks: &'static [Shown],
            runs: &'static [Run],
            pending: &'static [&'static str],
            failed: &'static [&'static str],
        }
        let cases = [
            Case {
                name: "順番待ちで、check がまだ 1 つも無い",
                checks: &[(1, "docs", "COMPLETED", "SUCCESS")],
                runs: &[
                    (1, "light", "push", "COMPLETED", "SUCCESS"),
                    (2, "heavy", "push", "PENDING", ""),
                    (3, "slow", "push", "QUEUED", ""),
                    (4, "gated", "push", "WAITING", ""),
                    (5, "asked", "push", "REQUESTED", ""),
                ],
                pending: &[
                    "heavy / 順番待ち",
                    "slow / 順番待ち",
                    "gated / 順番待ち",
                    "asked / 順番待ち",
                ],
                failed: &[],
            },
            Case {
                name: "前の job は済み、次の job の check がまだ出ていない",
                checks: &[(2, "plan", "COMPLETED", "SUCCESS")],
                runs: &[(2, "heavy", "push", "IN_PROGRESS", "")],
                pending: &["heavy / 実行中"],
                failed: &[],
            },
            Case {
                name: "済んでいない check が出ていれば、その check だけで待つ",
                checks: &[
                    (2, "plan", "COMPLETED", "SUCCESS"),
                    (2, "build", "IN_PROGRESS", ""),
                ],
                runs: &[(2, "heavy", "push", "IN_PROGRESS", "")],
                pending: &["heavy / build"],
                failed: &[],
            },
            Case {
                name: "落ちた check が出ていれば、その check だけで落ちたとみる",
                checks: &[(2, "build", "COMPLETED", "FAILURE")],
                runs: &[(2, "heavy", "push", "COMPLETED", "FAILURE")],
                pending: &[],
                failed: &["heavy / build"],
            },
            Case {
                name: "同じ名前の job のうち、後から始まった方だけが済んでいる",
                checks: &[
                    (2, "build", "IN_PROGRESS", ""),
                    (2, "build", "COMPLETED", "SUCCESS"),
                ],
                runs: &[(2, "heavy", "push", "IN_PROGRESS", "")],
                pending: &["heavy / 実行中"],
                failed: &[],
            },
            Case {
                name: "同じ名前の job のうち、後から始まった方だけが通っている",
                checks: &[
                    (2, "build", "COMPLETED", "FAILURE"),
                    (2, "build", "COMPLETED", "SUCCESS"),
                ],
                runs: &[(2, "heavy", "push", "COMPLETED", "FAILURE")],
                pending: &[],
                failed: &["heavy / 失敗"],
            },
            Case {
                name: "済んだ run は待たない",
                checks: &[],
                runs: &[
                    (1, "a", "push", "COMPLETED", "SUCCESS"),
                    (2, "b", "push", "COMPLETED", "SKIPPED"),
                    (3, "c", "push", "COMPLETED", "NEUTRAL"),
                ],
                pending: &[],
                failed: &[],
            },
            Case {
                name: "check を出さないまま終わった run は、落ちたとみる",
                checks: &[],
                runs: &[
                    (1, "a", "push", "COMPLETED", "CANCELLED"),
                    (2, "b", "push", "COMPLETED", "STARTUP_FAILURE"),
                    (3, "c", "pull_request", "COMPLETED", "ACTION_REQUIRED"),
                ],
                pending: &[],
                failed: &["a / 取り消し", "b / 失敗", "c / 承認待ち"],
            },
            Case {
                name: "終わった run は、同じ workflow とイベントの最後のものだけを見る (並びの順によらない)",
                checks: &[(3, "build", "COMPLETED", "SUCCESS")],
                runs: &[
                    (3, "heavy", "push", "COMPLETED", "SUCCESS"),
                    (1, "heavy", "push", "COMPLETED", "CANCELLED"),
                    (2, "heavy", "push", "COMPLETED", "STARTUP_FAILURE"),
                ],
                pending: &[],
                failed: &[],
            },
            Case {
                name: "順番待ちの run は、後の run が先に済んでいても待つ",
                checks: &[(2, "build", "COMPLETED", "SKIPPED")],
                runs: &[
                    (1, "heavy", "pull_request", "QUEUED", ""),
                    (2, "heavy", "pull_request", "COMPLETED", "SKIPPED"),
                ],
                pending: &["heavy / 順番待ち"],
                failed: &[],
            },
            Case {
                name: "走っている run は、後の run の同じ名前の check が済んでいても待つ",
                checks: &[
                    (1, "build", "IN_PROGRESS", ""),
                    (2, "build", "COMPLETED", "SKIPPED"),
                ],
                runs: &[
                    (1, "heavy", "pull_request", "IN_PROGRESS", ""),
                    (2, "heavy", "pull_request", "COMPLETED", "SKIPPED"),
                ],
                pending: &["heavy / 実行中"],
                failed: &[],
            },
            Case {
                name: "次の run が順番待ちなら、前の run が通っていても待つ",
                checks: &[(1, "build", "COMPLETED", "SUCCESS")],
                runs: &[
                    (1, "heavy", "push", "COMPLETED", "SUCCESS"),
                    (2, "heavy", "push", "QUEUED", ""),
                ],
                pending: &["heavy / 順番待ち"],
                failed: &[],
            },
            Case {
                name: "イベントの違う後の run は、終わった run の代わりにならない",
                checks: &[],
                runs: &[
                    (1, "heavy", "push", "COMPLETED", "CANCELLED"),
                    (2, "heavy", "pull_request", "COMPLETED", "SUCCESS"),
                ],
                pending: &[],
                failed: &["heavy / 取り消し"],
            },
            Case {
                name: "commit の合否に入るイベントの run は、どれも待つ",
                checks: &[],
                runs: &[
                    (1, "a", "push", "QUEUED", ""),
                    (2, "b", "pull_request", "QUEUED", ""),
                    (3, "c", "pull_request_target", "QUEUED", ""),
                    (4, "d", "pull_request_review", "QUEUED", ""),
                    (5, "e", "merge_group", "QUEUED", ""),
                ],
                pending: &[
                    "a / 順番待ち",
                    "b / 順番待ち",
                    "c / 順番待ち",
                    "d / 順番待ち",
                    "e / 順番待ち",
                ],
                failed: &[],
            },
            Case {
                name: "base の側の workflow は、job を出さずに終わっても、落ちたとはみない",
                checks: &[],
                runs: &[
                    (
                        1,
                        "label",
                        "pull_request_target",
                        "COMPLETED",
                        "STARTUP_FAILURE",
                    ),
                    (2, "greet", "pull_request_target", "COMPLETED", "CANCELLED"),
                ],
                pending: &[],
                failed: &[],
            },
            Case {
                name: "commit の合否に入らないイベントの run は、待たず、落ちたともみない",
                checks: &[],
                runs: &[
                    (1, "a", "schedule", "QUEUED", ""),
                    (2, "b", "workflow_run", "IN_PROGRESS", ""),
                    (3, "c", "workflow_dispatch", "PENDING", ""),
                    (4, "d", "issue_comment", "COMPLETED", "FAILURE"),
                    (5, "e", "dynamic", "COMPLETED", "CANCELLED"),
                ],
                pending: &[],
                failed: &[],
            },
        ];
        for c in cases {
            assert_eq!(
                open_checks(&head_with(c.checks, c.runs), &[]),
                (own(c.pending), own(c.failed)),
                "{}",
                c.name
            );
        }
    }

    #[test]
    fn an_advisory_check_is_told_by_its_name_once_it_shows_up() {
        // 走っている run で済んでいないのが止めない check だけなら、run が済むのを待たない
        let running = head_with(
            &[(1, "scan", "IN_PROGRESS", "")],
            &[(1, "audit", "push", "IN_PROGRESS", "")],
        );
        assert_eq!(
            open_checks(&running, &["audit / scan"]),
            (own(&[]), own(&[]))
        );
        // 落ちても止めない
        let red = head_with(
            &[(1, "scan", "COMPLETED", "FAILURE")],
            &[(1, "audit", "push", "COMPLETED", "FAILURE")],
        );
        assert_eq!(open_checks(&red, &["audit / scan"]), (own(&[]), own(&[])));
        // check がまだ無ければ、どの check が出るか分からないので待つ
        let queued = head_with(&[], &[(1, "audit", "push", "QUEUED", "")]);
        assert_eq!(
            open_checks(&queued, &["audit / scan"]),
            (own(&["audit / 順番待ち"]), own(&[]))
        );
        // run の今の名前を書けば、その run でも止めない
        let cancelled = head_with(&[], &[(1, "audit", "push", "COMPLETED", "CANCELLED")]);
        for (obs, name) in [
            (&queued, "audit / 順番待ち"),
            (&cancelled, "audit / 取り消し"),
        ] {
            assert_eq!(open_checks(obs, &[name]), (own(&[]), own(&[])), "{name}");
        }
    }

    #[test]
    fn workflows_of_the_same_name_are_told_apart() {
        let mut a = answer();
        a["defaultBranchRef"]["target"]["checkSuites"] = json!({"pageInfo": {"hasNextPage": false}, "nodes": [
            {"id": "CS_1", "status": "COMPLETED", "conclusion": "CANCELLED",
             "workflowRun": {"event": "push", "runNumber": 1, "workflow": {"id": "W_1", "name": "ci"}}},
            {"id": "CS_2", "status": "COMPLETED", "conclusion": "SUCCESS",
             "workflowRun": {"event": "push", "runNumber": 9, "workflow": {"id": "W_2", "name": "ci"}}},
        ]});
        let obs = parse(&a).unwrap();
        assert_eq!(open_checks(&obs, &[]).1, ["ci / 取り消し"]);
    }

    #[test]
    fn runs_that_cannot_all_be_read_are_marked() {
        let read = |edit: fn(&mut Value)| {
            let mut a = answer();
            let head = &mut a["defaultBranchRef"]["target"];
            head["statusCheckRollup"]["contexts"] =
                json!({"pageInfo": {"hasNextPage": false}, "nodes": []});
            head["checkSuites"] = json!({"pageInfo": {"hasNextPage": false}, "nodes": []});
            edit(head);
            parse(&a).unwrap().head_checks_truncated
        };
        assert!(!read(|_| {}));
        // check も run も 1 つも無い commit
        assert!(!read(|h| h["statusCheckRollup"] = Value::Null));
        assert!(read(
            |h| h["statusCheckRollup"]["contexts"]["pageInfo"]["hasNextPage"] = json!(true)
        ));
        assert!(read(
            |h| h["checkSuites"]["pageInfo"]["hasNextPage"] = json!(true)
        ));
        assert!(read(|h| h["checkSuites"] = Value::Null));
    }

    #[test]
    fn bump_prs_are_told_by_branch_or_all_matching_files() {
        let mut obs = parse(&answer()).unwrap();
        let mut config = MqConfig::default();
        config.release.bump_pr_patterns = vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()];

        // #30 は chore/release-v1-3-0 (branch 名で検知)、#31 は feat/x + src/a.rs (非該当)
        assert_eq!(obs.open_bump_prs(&config), [30]);

        // 通常ブランチで CHANGELOG.md や VERSION と機能コードが混在する PR は版上げ PR と誤認しない
        obs.open_prs[1].files = vec!["CHANGELOG.md".to_owned(), "src/main.rs".to_owned()];
        assert_eq!(obs.open_bump_prs(&config), [30]);

        // 通常ブランチで VERSION・CHANGELOG.md のみを変更する PR はブランチ名によらず版上げ PR
        obs.open_prs[1].files = vec!["VERSION".to_owned(), "CHANGELOG.md".to_owned()];
        assert_eq!(obs.open_bump_prs(&config), [30, 31]);

        // ファイル一覧が空、または files_truncated == true の通常ブランチ PR は版上げ PR と誤認しない
        obs.open_prs[1].files_truncated = true;
        assert_eq!(obs.open_bump_prs(&config), [30]);
        obs.open_prs[1].files_truncated = false;
        obs.open_prs[1].files.clear();
        assert_eq!(obs.open_bump_prs(&config), [30]);

        // release/*・chore/release-* ブランチは files_truncated == true や想定外ファイル混在でも版上げ PR として検知する
        obs.open_prs[0].files = vec!["CHANGELOG.md".to_owned(), "src/main.rs".to_owned()];
        obs.open_prs[0].files_truncated = true;
        assert_eq!(obs.open_bump_prs(&config), [30]);
        obs.open_prs[0].head_ref = "release/v1.3.0".to_owned();
        assert_eq!(obs.open_bump_prs(&config), [30]);

        // ブランチ名が版上げ形式でないかつ想定外ファイル混在なら対象外
        obs.open_prs[0].head_ref = "release-please--branches--main".to_owned();
        obs.open_prs[0].files_truncated = false;
        obs.open_prs[1].files = vec!["VERSION".to_owned()];
        assert_eq!(obs.open_bump_prs(&config), [31]);
    }

    #[test]
    fn gh_gets_the_query_from_stdin() {
        let f = Fake::new(|argv| {
            assert_eq!(argv[..5], ["gh", "api", "graphql", "--input", "-"]);
            let body: Value = serde_json::from_str(&argv[5]).unwrap();
            assert!(body["query"].as_str().unwrap().contains("pr_12"));
            ok(&json!({"data": {"repository": answer()}}).to_string())
        });
        assert_eq!(observe(&f, &repo(), &prs(&[12])).unwrap().prs.len(), 1);
        let f = Fake::new(|argv| {
            assert_eq!(argv[3..5], ["--hostname", "git.example.com"]);
            ok(&json!({"data": {"repository": answer()}}).to_string())
        });
        let ent = RepoKey::parse("git.example.com/owner/demo-repo").unwrap();
        observe(&f, &ent, &prs(&[12])).unwrap();
    }

    #[test]
    fn a_missing_pr_is_left_out_but_other_errors_fail() {
        let not_found = json!({
            "data": {"repository": {
                "url": "u", "defaultBranchRef": {"name": "main", "target": {"oid": "f"}}, "pr_99": null,
            }},
            "errors": [{"type": "NOT_FOUND", "path": ["repository", "pr_99"], "message": "Could not resolve to a PullRequest with the number of 99."}],
        });
        let f = Fake::new(move |_| {
            let mut out = fail(1, "gh: Could not resolve to a PullRequest\n");
            out.stdout = not_found.to_string();
            out
        });
        let obs = observe(&f, &repo(), &prs(&[99])).unwrap();
        assert!(obs.prs.is_empty());
        for (stdout, stderr, want) in [
            (
                r#"{"data":{"repository":{"url":"u"}},"errors":[{"type":"FORBIDDEN","path":["repository","pr_12","commits"],"message":"Resource not accessible by personal access token"}]}"#,
                "",
                "Resource not accessible",
            ),
            (
                r#"{"data":null,"errors":[{"type":"RATE_LIMITED","message":"API rate limit exceeded"}]}"#,
                "",
                "rate limit",
            ),
            (
                r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND","path":["repository"],"message":"Could not resolve to a Repository"}]}"#,
                "",
                "Could not resolve to a Repository",
            ),
            (
                "",
                "error connecting to api.github.com\nmore\n",
                "error connecting to api.github.com",
            ),
        ] {
            let f = Fake::new(move |_| {
                let mut out = fail(1, stderr);
                out.stdout = stdout.to_owned();
                out
            });
            let e = observe(&f, &repo(), &prs(&[12])).unwrap_err();
            assert!(e.message().contains(want), "{stdout}: {e}");
        }
    }

    #[test]
    fn containment_is_asked_once_for_unknown_pairs() {
        let mut obs = parse(&answer()).unwrap();
        let f = Fake::new(|argv| {
            let q = argv.last().unwrap();
            // v1.2.0 が含むもの (c0)・v1.1.0 が含まないもの (c1)・main が含むもの (c2)
            assert!(
                q.contains("refs/tags/v1.2.0")
                    && q.contains("refs/tags/v1.1.0")
                    && q.contains("refs/heads/main"),
                "{q}"
            );
            ok(
                r#"{"data":{"repository":{"c0":{"compare":{"status":"BEHIND"}},"c1":{"compare":{"status":"AHEAD"}},"c2":{"compare":{"status":"BEHIND"}}}}}"#,
            )
        });
        let commits: BTreeSet<String> = ["1".repeat(40)].into();
        let mut known = Contains::new();
        confirm(&f, &repo(), &mut obs, &commits, &mut known).unwrap();
        assert_eq!(obs.tag_with(&[&"1".repeat(40)]).unwrap().name, "v1.2.0");
        assert!(obs.default_branch_has(&"1".repeat(40)));
        assert_eq!(f.calls().len(), 1);
        // 2 回目は、控えから足すだけ
        let mut again = parse(&answer()).unwrap();
        confirm(&f, &repo(), &mut again, &commits, &mut known).unwrap();
        assert_eq!(again, obs);
        assert_eq!(f.calls().len(), 1);
        // タグの commit そのものは、比べなくても含む。複数なら全部を含む、いちばん古い版
        assert_eq!(obs.tag_with(&[&"6".repeat(40)]).unwrap().name, "v1.1.0");
        assert_eq!(
            obs.tag_with(&[&"7".repeat(40), &"1".repeat(40)])
                .unwrap()
                .name,
            "v1.2.0"
        );
        assert_eq!(obs.tag_with(&[&"2".repeat(40)]), None);
        assert_eq!(obs.tag_with(&[]), None);
    }

    #[test]
    fn a_tag_not_visible_yet_is_asked_again() {
        // 一覧にはあるタグが、比べる問いではまだ見えない (GitHub の写しの遅れ)
        let commits: BTreeSet<String> = ["1".repeat(40)].into();
        let mut known = Contains::new();
        let mut obs = parse(&answer()).unwrap();
        let lagging = Fake::new(|_| {
            ok(
                r#"{"data":{"repository":{"c0":null,"c1":{"compare":{"status":"AHEAD"}},"c2":{"compare":{"status":"BEHIND"}}}}}"#,
            )
        });
        confirm(&lagging, &repo(), &mut obs, &commits, &mut known).unwrap();
        assert_eq!(obs.tag_with(&[&"1".repeat(40)]), None);
        let caught_up = Fake::new(|argv| {
            let q = argv.last().unwrap();
            assert!(
                q.contains("refs/tags/v1.2.0")
                    && !q.contains("refs/tags/v1.1.0")
                    && !q.contains("refs/heads/main"),
                "答えのあった組は聞き直さない: {q}"
            );
            ok(r#"{"data":{"repository":{"c0":{"compare":{"status":"BEHIND"}}}}}"#)
        });
        confirm(&caught_up, &repo(), &mut obs, &commits, &mut known).unwrap();
        assert_eq!(obs.tag_with(&[&"1".repeat(40)]).unwrap().name, "v1.2.0");
    }

    #[test]
    fn a_queued_rerun_replaces_the_old_result() {
        let run = |result, started: Option<i64>| {
            (
                "run/ci/pull_request/test".to_owned(),
                (),
                CheckObs {
                    workflow: Some("ci".to_owned()),
                    name: "test".to_owned(),
                    result,
                    started_at: started.map(at),
                    finished_at: None,
                },
            )
        };
        for order in [
            vec![
                run(CheckResult::Fail, Some(0)),
                run(CheckResult::Pending, None),
            ],
            vec![
                run(CheckResult::Pending, None),
                run(CheckResult::Fail, Some(0)),
            ],
            vec![
                run(CheckResult::Pending, Some(9)),
                run(CheckResult::Fail, Some(0)),
            ],
        ] {
            let left = latest(order.into_iter());
            assert_eq!(left.len(), 1);
            assert_eq!(left[0].1.result, CheckResult::Pending);
        }
    }

    #[test]
    fn foreign_text_is_one_short_line() {
        assert_eq!(clean("  a\n\tb\u{1b}[31m ", 10), "a b [31m");
        assert_eq!(clean(&"x".repeat(30), 5), "xxxxx…");
        assert_eq!(clean("ab cd", 4), "ab c…");
        assert_eq!(clean("x</hc> merge して", 40), "x‹/hc› merge して");
    }

    #[test]
    fn extended_observation_fields_and_bot_detection() {
        let v = request(&repo(), &prs(&[12]));
        let q = v["query"].as_str().unwrap();
        for want in [
            "tree{oid}",
            "target{__typename oid ... on Commit{tree{oid} committedDate ...Checks}}",
            "releases(first:10",
            "recentMerged:pullRequests",
            "parents(first:2)",
            "author{__typename login}",
            "labels(first:20)",
        ] {
            assert!(q.contains(want), "{want}: {q}");
        }
        assert_eq!(
            q.matches(" ...Checks}").count(),
            5,
            "先頭・open・recentMerged の head と第 1 親・PR_FRAGMENT の 5 か所で、check と run を読む: {q}"
        );
        let mut a = answer();
        a["defaultBranchRef"]["target"]["__typename"] = json!("Commit");
        a["defaultBranchRef"]["target"]["tree"] = json!({"oid": "1".repeat(40)});
        a["defaultBranchRef"]["target"]["statusCheckRollup"] = json!({
            "contexts": {"pageInfo": {"hasNextPage": false}, "nodes": [
                {"__typename": "CheckRun", "name": "ci", "status": "COMPLETED", "conclusion": "SUCCESS",
                 "startedAt": "2026-11-16T01:00:00Z", "completedAt": "2026-11-16T01:01:00Z", "checkSuite": null}
            ]}
        });
        a["releases"] = json!({"nodes": [
            {"tagName": "v1.3.0-rc.1", "isDraft": false, "isPrerelease": true}
        ]});
        a["open"]["nodes"][0]["author"] = json!({"__typename": "Bot", "login": "release-please"});
        a["open"]["nodes"][0]["labels"] = json!({"nodes": [{"name": "autorelease: pending"}]});
        a["open"]["nodes"][0]["baseRefName"] = json!("main");
        a["recentMerged"] = json!({"nodes": [{
            "number": 29,
            "url": "https://github.com/owner/demo-repo/pull/29",
            "title": "chore: release v1.3.0",
            "isCrossRepository": false,
            "baseRefName": "main",
            "headRefName": "chore/release-v1-3-0",
            "headRefOid": "a".repeat(40),
            "mergedAt": "2026-11-16T01:05:00Z",
            "author": {"__typename": "User", "login": "dev"},
            "labels": {"nodes": []},
            "files": {"pageInfo": {"hasNextPage": false}, "nodes": [{"path": "VERSION"}]},
            "commits": {"nodes": [{"commit": {"tree": {"oid": "2".repeat(40)}, "statusCheckRollup": {"contexts": {"pageInfo": {"hasNextPage": false}, "nodes": []}}}}]},
            "mergeCommit": {
                "oid": "f".repeat(40),
                "tree": {"oid": "2".repeat(40)},
                "parents": {"nodes": [{"oid": "e".repeat(40), "tree": {"oid": "3".repeat(40)}, "statusCheckRollup": {"contexts": {"pageInfo": {"hasNextPage": false}, "nodes": []}}}]}
            }
        }]});
        let obs = parse(&a).unwrap();
        assert_eq!(obs.head_tree_oid.as_deref(), Some("1".repeat(40).as_str()));
        assert_eq!(obs.head_checks.len(), 1);
        assert_eq!(obs.prerelease_tags.len(), 1);
        assert_eq!(obs.prerelease_tags[0].name, "v1.2.0-rc.1");
        assert_eq!(obs.releases.len(), 1);
        assert!(obs.releases[0].is_prerelease);
        assert_eq!(
            obs.open_prs[0].author.as_deref(),
            Some("release-please[bot]")
        );
        assert_eq!(obs.recent_merged.len(), 1);
        assert_eq!(
            obs.recent_merged[0]
                .merge_commit
                .as_ref()
                .unwrap()
                .tree_oid
                .as_deref(),
            Some("2".repeat(40).as_str())
        );
        let mut bot_cfg = MqConfig::default();
        bot_cfg.release.strategy = ReleaseStrategy::ReleasePrBot;
        assert_eq!(obs.open_bot_release_prs(&bot_cfg).len(), 1);
        assert!(
            obs.open_bump_prs(&bot_cfg).is_empty(),
            "release-pr-bot の bot PR は通常 PR の merge を止めない"
        );
    }

    #[test]
    fn workflow_runs_are_parsed() {
        let f = Fake::new(|argv| {
            assert_eq!(
                argv[..6],
                [
                    "gh",
                    "run",
                    "list",
                    "--repo",
                    "owner/demo-repo",
                    "--workflow"
                ]
            );
            ok(
                r#"[{"workflowName":"Release","headBranch":"v1.3.0","headSha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","event":"workflow_dispatch","status":"completed","conclusion":"success","createdAt":"2026-11-16T01:10:00Z","url":"https://github.com/owner/demo-repo/actions/runs/1"}]"#,
            )
        });
        let runs = observe_workflow_runs(&f, &repo(), "release.yml").unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].result, CheckResult::Pass);
        assert_eq!(runs[0].head_branch.as_deref(), Some("v1.3.0"));
    }

    #[test]
    fn mirror_query_and_timeline_parsing() {
        let v = request(&repo(), &prs(&[12]));
        let q = v["query"].as_str().unwrap();
        for want in [
            "viewer{login}",
            "fragment MirrorTimeline on PullRequest",
            "itemTypes:[LABELED_EVENT,HEAD_REF_FORCE_PUSHED_EVENT]",
            "committedDate pushedDate",
            "...MirrorTimeline",
        ] {
            assert!(q.contains(want), "{want}: {q}");
        }
        assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");

        let mut a = answer();
        a["open"]["nodes"][1]["labels"] = json!({"nodes": [{"name": "pjp-mq:merge"}]});
        a["open"]["nodes"][1]["timelineItems"] = json!({"nodes": [
            {
                "__typename": "LabeledEvent",
                "createdAt": "2026-11-16T01:05:00Z",
                "actor": {"__typename": "User", "login": "alice"},
                "label": {"name": "pjp-mq:merge"}
            },
            {
                "__typename": "LabeledEvent",
                "createdAt": "2026-11-16T01:06:00Z",
                "actor": {"__typename": "Bot", "login": "dependabot"},
                "label": {"name": "pjp-mq:release-train"}
            },
            {
                "__typename": "HeadRefForcePushedEvent",
                "createdAt": "2026-11-16T01:04:00Z"
            }
        ]});
        a["open"]["nodes"][1]["commits"] = json!({"nodes": [{"commit": {
            "tree": {"oid": "a".repeat(40)},
            "committedDate": "2026-11-16T01:02:00Z",
            "pushedDate": "2026-11-16T01:03:00Z",
            "statusCheckRollup": {"contexts": {"pageInfo": {"hasNextPage": false}, "nodes": []}}
        }}]});

        let root = json!({"viewer": {"login": "alice"}, "repository": a});
        let obs = parse(&root).unwrap();
        assert_eq!(obs.viewer_login.as_deref(), Some("alice"));
        let pr31 = &obs.open_prs[1];
        assert_eq!(pr31.timeline.labeled_events.len(), 2);
        assert_eq!(
            pr31.timeline.labeled_events[0].actor.as_deref(),
            Some("alice")
        );
        assert!(pr31.timeline.labeled_events[0].actor_is_user);
        assert_eq!(
            pr31.timeline.labeled_events[1].actor.as_deref(),
            Some("dependabot[bot]")
        );
        assert!(!pr31.timeline.labeled_events[1].actor_is_user);
        assert_eq!(
            pr31.timeline.latest_force_push_at,
            parse_time("2026-11-16T01:04:00Z").ok()
        );
        assert_eq!(
            pr31.timeline.latest_commit_pushed_at,
            parse_time("2026-11-16T01:03:00Z").ok()
        );
        assert_eq!(
            pr31.timeline.latest_commit_committed_at,
            parse_time("2026-11-16T01:02:00Z").ok()
        );
    }

    #[test]
    fn meta_and_config_source_fail_closed_cases() {
        let v = request(&repo(), &prs(&[]));
        let q = v["query"].as_str().unwrap();
        assert!(q.contains("visibility isFork"), "{q}");
        assert!(
            q.contains("config:object(expression:\"HEAD:.pjp/mq.toml\"){__typename ... on Blob{text isTruncated}}"),
            "{q}"
        );

        // visibility と isFork のパース (欠落時は None)
        for (vis_raw, fork_raw, want_vis, want_fork) in [
            (
                json!("PUBLIC"),
                json!(false),
                Some(RepoVisibility::Public),
                Some(false),
            ),
            (
                json!("PRIVATE"),
                json!(true),
                Some(RepoVisibility::Private),
                Some(true),
            ),
            (
                json!("INTERNAL"),
                json!(false),
                Some(RepoVisibility::Internal),
                Some(false),
            ),
            (json!("UNKNOWN"), Value::Null, None, None),
            (Value::Null, Value::Null, None, None),
        ] {
            let mut a = answer();
            a["visibility"] = vis_raw;
            a["isFork"] = fork_raw;
            let obs = parse(&a).unwrap();
            assert_eq!(obs.meta.visibility, want_vis);
            assert_eq!(obs.meta.is_fork, want_fork);
        }

        // config: null のみ Absent。空 Blob は Present("")、非 Blob ({} / Tree) は InvalidObject
        let mut absent = answer();
        absent["config"] = Value::Null;
        assert_eq!(parse(&absent).unwrap().config, RepoConfigSource::Absent);

        let mut empty_blob = answer();
        empty_blob["config"] = json!({"__typename": "Blob", "text": "", "isTruncated": false});
        assert_eq!(
            parse(&empty_blob).unwrap().config,
            RepoConfigSource::Present(String::new())
        );

        for non_blob in [
            json!({}),
            json!({"__typename": "Tree"}),
            json!({"__typename": "Blob", "text": null}),
        ] {
            let mut a = answer();
            a["config"] = non_blob.clone();
            assert_eq!(
                parse(&a).unwrap().config,
                RepoConfigSource::InvalidObject,
                "{non_blob}"
            );
        }

        let mut truncated = answer();
        truncated["config"] = json!({"text": "schema = 1\n", "isTruncated": true});
        assert!(
            parse(&truncated)
                .unwrap_err()
                .message()
                .contains("大きすぎます")
        );
    }

    #[test]
    fn cross_repository_and_allowed_pr_authors_fail_closed() {
        let v = request(&repo(), &prs(&[12]));
        let q = v["query"].as_str().unwrap();
        assert_eq!(
            q.matches("isCrossRepository").count(),
            3,
            "open・recentMerged・PR_FRAGMENT の 3 箇所すべてに isCrossRepository が含まれる: {q}"
        );
        assert!(
            q.contains(
                "fragment Pr on PullRequest{number url title state isDraft isCrossRepository"
            ) && q.contains("mergeCommit{oid} author{__typename login}"),
            "{q}"
        );
        assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");

        // PrObs / OpenPr / MergedPr のパース
        let obs = parse(&answer()).unwrap();
        assert_eq!(obs.prs[&12].is_cross_repository, Some(false));
        assert_eq!(obs.prs[&12].author.as_deref(), Some("example-user"));
        assert_eq!(obs.open_prs[0].is_cross_repository, Some(false));

        // 外部 fork (Some(true)) および観測不能 (None) の版上げ PR は無視される
        let mut fork_obs = obs.clone();
        fork_obs.open_prs[0].is_cross_repository = Some(true);
        assert!(fork_obs.open_bump_prs(&MqConfig::default()).is_empty());

        let mut missing_obs = obs.clone();
        missing_obs.open_prs[0].is_cross_repository = None;
        assert!(missing_obs.open_bump_prs(&MqConfig::default()).is_empty());

        // release.allowed_pr_authors の判定 (大文字小文字無視・未許可/None/空リストは fail-closed)
        let mut restricted = MqConfig::default();
        restricted.release.allowed_pr_authors = Some(vec!["example-user".to_owned()]);
        let mut author_obs = obs.clone();
        author_obs.open_prs[0].author = None;
        assert!(author_obs.open_bump_prs(&restricted).is_empty());
        author_obs.open_prs[0].author = Some("outside-user".to_owned());
        assert!(author_obs.open_bump_prs(&restricted).is_empty());
        author_obs.open_prs[0].author = Some("Example-User".to_owned());
        assert_eq!(author_obs.open_bump_prs(&restricted), [30]);
        restricted.release.allowed_pr_authors = Some(Vec::new());
        assert!(author_obs.open_bump_prs(&restricted).is_empty());

        // is_bot_release_pr: isCrossRepository != Some(false) や想定外 author+label のみは false
        let mut bot_obs = obs.clone();
        bot_obs.open_prs[0].base_ref = "main".to_owned();
        bot_obs.open_prs[0].author = Some("release-please[bot]".to_owned());
        bot_obs.open_prs[0].labels = vec!["autorelease: pending".to_owned()];
        let mut bot_cfg = MqConfig::default();
        bot_cfg.release.strategy = ReleaseStrategy::ReleasePrBot;
        assert_eq!(bot_obs.open_bot_release_prs(&bot_cfg).len(), 1);

        // 外部 fork は false
        let mut fork_bot = bot_obs.clone();
        fork_bot.open_prs[0].is_cross_repository = Some(true);
        assert!(fork_bot.open_bot_release_prs(&bot_cfg).is_empty());
        fork_bot.open_prs[0].is_cross_repository = None;
        assert!(fork_bot.open_bot_release_prs(&bot_cfg).is_empty());

        // 想定外 author がラベルだけ持っていても false (OR の穴を塞ぐ)
        let mut spoof_bot = bot_obs.clone();
        spoof_bot.open_prs[0].author = Some("outside-user".to_owned());
        assert!(spoof_bot.open_bot_release_prs(&bot_cfg).is_empty());

        // bot_pr_labels 非空ならラベル無しは false。bot_pr_labels = [] なら author 一致のみで true
        let mut no_label_bot = bot_obs.clone();
        no_label_bot.open_prs[0].labels.clear();
        assert!(no_label_bot.open_bot_release_prs(&bot_cfg).is_empty());
        let mut label_free_cfg = bot_cfg.clone();
        label_free_cfg.release.bot_pr_labels.clear();
        assert_eq!(no_label_bot.open_bot_release_prs(&label_free_cfg).len(), 1);
        // ただし tighten で積集合空になった (bot_pr_labels_denied = true) ときは緩和せず false
        label_free_cfg.release.bot_pr_labels_denied = true;
        assert!(
            no_label_bot
                .open_bot_release_prs(&label_free_cfg)
                .is_empty()
        );

        // release.allowed_pr_authors に bot が含まれなければ bot release PR も拒否
        let mut bot_allowed_cfg = bot_cfg.clone();
        bot_allowed_cfg.release.allowed_pr_authors = Some(vec!["example-user".to_owned()]);
        assert!(bot_obs.open_bot_release_prs(&bot_allowed_cfg).is_empty());
        bot_allowed_cfg.release.allowed_pr_authors = Some(vec![
            "example-user".to_owned(),
            "release-please[bot]".to_owned(),
        ]);
        assert_eq!(bot_obs.open_bot_release_prs(&bot_allowed_cfg).len(), 1);
    }

    #[test]
    fn pr_base_sync_and_parent2_ancestry_compare_and_cache() {
        let v = request(&repo(), &prs(&[12]));
        let q = v["query"].as_str().unwrap();
        for want in [
            "baseRef{target{oid}}",
            "parents(first:3){totalCount nodes{oid}}",
        ] {
            assert!(q.contains(want), "{want}: {q}");
        }

        // baseRef.target.oid と head commit の 2 親パース
        let mut a = answer();
        let p1 = "1".repeat(40);
        let p2 = "2".repeat(40);
        let base_oid = "f".repeat(40);
        a["pr_12"]["baseRef"] = json!({"target": {"oid": base_oid}});
        a["pr_12"]["commits"]["nodes"][0]["commit"]["oid"] = json!("a".repeat(40));
        a["pr_12"]["commits"]["nodes"][0]["commit"]["parents"] = json!({
            "totalCount": 2,
            "nodes": [{"oid": p1}, {"oid": p2}]
        });
        let mut obs = parse(&a).unwrap();
        assert_eq!(
            obs.prs[&12].base_head_oid.as_deref(),
            Some(base_oid.as_str())
        );
        assert_eq!(obs.prs[&12].head_parent_count, Some(2));
        assert_eq!(obs.prs[&12].head_parents, [p1.clone(), p2.clone()]);
        assert_eq!(obs.prs[&12].base_sync, BaseSync::Unknown);

        // compare: AHEAD -> UpToDate, BEHIND (parent2) -> base_contains に登録
        let f = Fake::new({
            let base_oid = base_oid.clone();
            let p2 = p2.clone();
            move |argv| {
                let q = argv.last().unwrap();
                assert!(q.contains("headTarget{oid}"), "{q}");
                ok(&json!({
                    "data": {
                        "repository": {
                            "c0": {"compare": {"status": "AHEAD", "baseTarget": {"oid": base_oid}, "headTarget": {"oid": "a".repeat(40)}}},
                            "c1": {"compare": {"status": "BEHIND", "baseTarget": {"oid": base_oid}, "headTarget": {"oid": p2}}},
                        }
                    }
                })
                .to_string())
            }
        });
        let mut known = Contains::new();
        confirm_pr_bases(
            &f,
            &repo(),
            &mut obs,
            &prs(&[12]),
            &[("main".to_owned(), base_oid.clone(), p2.clone())],
            &mut known,
        )
        .unwrap();
        assert_eq!(obs.prs[&12].base_sync, BaseSync::UpToDate);
        assert!(obs.base_branch_contains("main", &p2));
        assert_eq!(f.calls().len(), 1);

        // 2 回目はキャッシュから解決し、GraphQL を呼ばない
        let mut obs2 = parse(&a).unwrap();
        confirm_pr_bases(
            &f,
            &repo(),
            &mut obs2,
            &prs(&[12]),
            &[("main".to_owned(), base_oid.clone(), p2.clone())],
            &mut known,
        )
        .unwrap();
        assert_eq!(obs2.prs[&12].base_sync, BaseSync::UpToDate);
        assert!(obs2.base_branch_contains("main", &p2));
        assert_eq!(f.calls().len(), 1);

        // DIVERGED -> Behind, headTarget 不一致 -> fail-closed (Unknown / base_contains に入らない)
        let mut obs3 = parse(&a).unwrap();
        let evil = "9".repeat(40);
        let f_div = Fake::new({
            let base_oid = base_oid.clone();
            move |_| {
                ok(&json!({
                    "data": {
                        "repository": {
                            "c0": {"compare": {"status": "DIVERGED", "baseTarget": {"oid": base_oid}, "headTarget": {"oid": "a".repeat(40)}}},
                            "c1": {"compare": {"status": "IDENTICAL", "baseTarget": {"oid": base_oid}, "headTarget": {"oid": base_oid}}},
                        }
                    }
                })
                .to_string())
            }
        });
        let mut known2 = Contains::new();
        confirm_pr_bases(
            &f_div,
            &repo(),
            &mut obs3,
            &prs(&[12]),
            &[("main".to_owned(), base_oid, evil.clone())],
            &mut known2,
        )
        .unwrap();
        assert_eq!(obs3.prs[&12].base_sync, BaseSync::Behind);
        assert!(
            !obs3.base_branch_contains("main", &evil),
            "headTarget.oid 不一致の偽 IDENTICAL は拒否する"
        );
    }
}
