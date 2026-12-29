//! 手順の骨組みと一覧。
//!
//! 手順は trait `Step` を持つ型。`all()` が WSL の `# order:` と同じ順番に並べる (同じ数は WSL と同じく script の名前の辞書順)。
//! 手順を足すときは、この下に module を 1 つ書き、`all()` に 1 行足す (win/README.md の「runner の手順を足す」)。

pub mod agent_selector;
pub mod agent_skills;
pub mod agy_browser;
pub mod agy_files;
pub mod agy_hooks;
pub mod agy_keybindings;
pub mod agy_settings;
pub mod agy_skill_list;
pub mod agy_skills;
pub mod ask_reason_hook;
#[cfg(test)]
mod ask_reason_ps1;
pub mod bootstrap;
pub mod cc_pages;
pub mod child_rules;
pub mod claude_accounts;
pub mod claude_env;
pub mod claude_files;
pub mod claude_footer_links;
pub mod claude_hook;
pub mod claude_model_settings;
pub mod claude_mq_trust;
pub mod claude_settings;
pub mod claude_skill_overrides;
pub mod claude_skills;
pub mod claude_statusline;
pub mod claude_t3;
pub mod claude_tokens;
pub mod codex_config;
pub mod codex_files;
pub mod codex_hooks;
pub mod codex_skills;
pub mod cua_driver;
pub mod deploy;
pub mod discord_settings;
pub mod ensure;
pub mod fancyzones;
pub mod files;
pub mod generated;
pub mod git_config;
pub mod git_gh;
pub mod github_tokens;
pub mod google_ime;
pub mod hc_core_at_logon;
pub mod hc_core_deny_ssh_start;
pub mod hc_hub;
pub mod herdr_app_keys;
pub mod herdr_app_mods;
pub mod herdr_app_pjp_spaces;
mod hook_groups;
pub mod import_pr;
pub mod international;
#[cfg(test)]
mod link_picker_ps1;
pub mod linker;
pub mod local_env;
pub mod mise_shims_path;
pub mod mise_tools;
pub mod mq_config;
pub mod notion;
pub mod notion_tokens;
pub mod one_password;
pub mod op_reason_hook;
#[cfg(test)]
mod op_reason_ps1;
pub mod op_reason_skill;
pub mod opentofu;
pub mod orca_agent_models;
pub mod orca_cli_path;
pub mod orca_hub;
pub mod orca_profile_state;
pub mod orca_settings;
pub mod orca_update_delay;
pub mod pending;
pub mod pin_updates;
pub mod pjp;
pub mod pjp_ghq_pull;
pub mod pjp_tools;
#[cfg(test)]
mod pjpd_ps1;
pub mod port_forward;
pub mod powershell_profile;
pub mod powertoys;
pub mod pr_assignee;
pub mod prompt_notice;
pub mod ps1;
pub mod release_bin;
pub mod skill_deploy;
pub mod ssh_config;
pub mod ssh_known_hosts;
pub mod sshd_allow;
pub mod sshd_keys;
pub mod sshd_ports;
pub mod starship_init;
pub mod superpowers_skills;
pub mod t3_code_settings;
pub mod t3_hub;
pub mod terminal;
pub mod tofu;
pub mod tofu_provider;
pub mod tool_skill;
pub mod user_env;
pub mod user_path;

use crate::agent_render::Agent;
use crate::context::Ctx;
use crate::host::HostValues;
use crate::report::Kind;

/// その手順がこのホストで on かの決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// いつも on
    Always,
    /// 道具の switch (`groups.json` の tools の名前) が true のとき
    Tool(&'static str),
    /// 道具の switch がどれも true のとき (Nix の表で効く条件 (requires) のある道具。先頭がその道具、後ろが Windows でも効く条件)
    AllTools(&'static [&'static str]),
    /// 道具の switch のどれかが true のとき (いくつかの道具が同じものを使う。ハブと子の道具の exe (pjp-tools) は herdrHub か claudePrivateSkills)
    AnyTool(&'static [&'static str]),
}

/// 道具の switch が off ならそのわけ。
fn tool_off_reason(host: &HostValues, key: &str) -> Option<String> {
    if host.tool(key) {
        None
    } else {
        Some(format!(
            "このホストでは off ({key} = false。{})",
            host.tool_origin(key)
        ))
    }
}

impl Gate {
    /// on なら None、off ならわけ (締めの表に出す)。
    pub fn off_reason(&self, host: &HostValues) -> Option<String> {
        match self {
            Gate::Always => None,
            Gate::Tool(key) => tool_off_reason(host, key),
            Gate::AllTools(keys) => keys.iter().find_map(|key| tool_off_reason(host, key)),
            Gate::AnyTool(keys) => {
                if keys.iter().any(|key| host.tool(key)) {
                    return None;
                }
                let each: Vec<String> = keys
                    .iter()
                    .map(|key| format!("{key} = false は{}", host.tool_origin(key)))
                    .collect();
                Some(format!(
                    "このホストでは off ({}。どれかが true なら on)",
                    each.join("・")
                ))
            }
        }
    }

    /// 一覧に出す on/off の決め方
    pub fn describe(&self) -> String {
        match self {
            Gate::Always => "いつも".to_string(),
            Gate::Tool(key) => key.to_string(),
            Gate::AllTools(keys) => keys.join("・"),
            Gate::AnyTool(keys) => keys.join(" か "),
        }
    }
}

/// 手順の名札。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepInfo {
    /// `--steps` に渡す名前
    pub id: &'static str,
    /// 順番 (もとの WSL の script の `# order:` と同じ数)
    pub order: u16,
    pub title: &'static str,
    pub gate: Gate,
    /// runner に移したか (false はまだ無い手順)
    pub ported: bool,
}

/// 流し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 確かめるだけ (何も書かない)
    Check,
    /// apply がすることを出すだけ (何も書かない)。`force` は apply の --force のときと同じ予告を出す
    DryRun { force: bool },
    /// 揃える。`force` は files などのコピーの衝突も上書きし (ssh-config・port-forward は元を退避してから。ssh-config は正本から消えたファイルも)、
    /// 足した後で消した `$PROFILE` の 1 行も足し直す (powershell-profile・starship-init)
    Apply { force: bool },
}

impl Mode {
    pub fn writes(self) -> bool {
        matches!(self, Mode::Apply { .. })
    }

    /// --force (files などのコピーの衝突も上書きする・消した `$PROFILE` の 1 行も足し直す・dry-run ならそう予告する)
    pub fn force(self) -> bool {
        matches!(
            self,
            Mode::DryRun { force: true } | Mode::Apply { force: true }
        )
    }
}

/// 手順の結果 (締めの表の 1 行の中身)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub kind: Kind,
    pub text: String,
    pub notes: Vec<String>,
}

impl Outcome {
    pub fn new(kind: Kind, text: impl Into<String>) -> Self {
        Outcome {
            kind,
            text: text.into(),
            notes: Vec::new(),
        }
    }

    pub fn note(mut self, n: impl Into<String>) -> Self {
        self.notes.push(n.into());
        self
    }
}

/// `check`・`apply --dry-run` の並列実行で共有 `winget` キャッシュに事前取得してほしい情報と、
/// 直接 `winget` を叩くときの同時実行制御フラグ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WingetNeeds {
    /// `winget --version` が要る
    pub version: bool,
    /// `winget pin list` が要る
    pub pins: bool,
    /// `winget list --source winget` が要る
    pub list_winget: bool,
    /// `winget list --source msstore` が要る
    pub list_msstore: bool,
    /// キャッシュ併用時も `-Check` 中に直接 `winget` (`winget show --versions` 等) を呼ぶため、専用セマフォで並列度を制御する
    pub direct_winget: bool,
}

impl WingetNeeds {
    /// 共有 `winget` キャッシュに事前取得する項目が 1 つでもあるか
    pub fn any_cache(self) -> bool {
        self.version || self.pins || self.list_winget || self.list_msstore
    }

    /// 別の `WingetNeeds` との論理和
    pub fn merge(&mut self, other: WingetNeeds) {
        self.version |= other.version;
        self.pins |= other.pins;
        self.list_winget |= other.list_winget;
        self.list_msstore |= other.list_msstore;
        self.direct_winget |= other.direct_winget;
    }
}

/// 2 フェーズ `apply` で、Phase 1 (`Mode::Check`) の結果から Phase 2 (`Mode::Apply { force }`) を省略してよいかの判断。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyDecision {
    /// Phase 1 の `Check` 出力・結果行をそのまま採用し、Phase 2 の `Apply` を省略して安全。
    Skip,
    /// Phase 2 の直列 `Apply` を実行する。
    Run,
}

/// `check_outcomes` が空でなく、全行が `Kind::Ok | Kind::Info | Kind::Manual` (直す差・失敗・停止なし) なら [`ApplyDecision::Skip`]。
/// `--force` を読まず、`Ok`/`Info`/`Manual` 時に `Apply` が書き込み・副作用を一切行わない手順向け。
pub(crate) fn skip_if_no_action(check_outcomes: &[Outcome]) -> ApplyDecision {
    if !check_outcomes.is_empty()
        && check_outcomes
            .iter()
            .all(|o| matches!(o.kind, Kind::Ok | Kind::Info | Kind::Manual))
    {
        ApplyDecision::Skip
    } else {
        ApplyDecision::Run
    }
}

/// `check_outcomes` が空でなければ (行の種類によらず) [`ApplyDecision::Skip`]。
/// `Apply` が `Check` と同じこと (読んで知らせるだけ。何も書かない) しかしない手順向け。`Check` が確かめられなかった (`Failed`) ときも、
/// Phase 2 で同じ問い合わせをもう一度打たない (pin-updates のネットの待ちが倍になる)。
pub(crate) fn skip_if_checked(check_outcomes: &[Outcome]) -> ApplyDecision {
    if check_outcomes.is_empty() {
        ApplyDecision::Run
    } else {
        ApplyDecision::Skip
    }
}

/// `check_outcomes` が空でなく、全行が `Kind::Ok` なら [`ApplyDecision::Skip`]。
/// `--force` を読まないが、`Info`/`Manual` 時に `Apply` が書き込み・掃除・ビルドを行い得る手順向け。
pub(crate) fn skip_if_all_ok(check_outcomes: &[Outcome]) -> ApplyDecision {
    if !check_outcomes.is_empty() && check_outcomes.iter().all(|o| o.kind == Kind::Ok) {
        ApplyDecision::Skip
    } else {
        ApplyDecision::Run
    }
}

/// 置き先の中身は揃っているが、記録ファイル (ハッシュ・鍵・版・余分な鍵の掃除) の更新だけが `apply` で必要なときに
/// `Check` / `DryRun` が末尾へ添える `Kind::Info` 行 (`dotfiles check` の終了コードには数えず、2 フェーズ `apply` では `ApplyDecision::Run` へ倒す)。
pub(crate) fn record_update_outcome() -> Outcome {
    Outcome::new(Kind::Info, "記録の更新が必要 → apply で記録を更新する")
}

/// `force == false` かつ `check_outcomes` が空でなく全行が `Kind::Ok` かつ `record_path` が既存ファイルなら [`ApplyDecision::Skip`]。
/// 記録ファイル (`*.deployed.json`・`*.applied.json`・`*.added.json` 等) を持ち、`--force` で衝突等を上書きする手順向け。
/// 置き先が一致していても記録だけ古い・欠けている・余分な鍵がある場合は、手順の `Check` が [`record_update_outcome`] (`Kind::Info`) を
/// 添えるため全行 `Kind::Ok` にならず安全に `Run` へ倒れる。
pub(crate) fn skip_if_all_ok_with_record(
    force: bool,
    check_outcomes: &[Outcome],
    record_path: &std::path::Path,
) -> ApplyDecision {
    if !force
        && !check_outcomes.is_empty()
        && check_outcomes.iter().all(|o| o.kind == Kind::Ok)
        && record_path.is_file()
    {
        ApplyDecision::Skip
    } else {
        ApplyDecision::Run
    }
}

/// `Check` の行が「置き先は揃っていて、記録の更新だけが要る」形か: [`record_update_outcome`] が 1 行以上あり、ほかの行がどれも ※ の無い
/// `Kind::Ok`。この形で流した `Apply` は、その手順の記録ファイル (`state_dir` の `*.deployed.json` など) だけを書き、置き先 (下流の手順が読む
/// もの) を変えない。
pub(crate) fn record_update_only(check_outcomes: &[Outcome]) -> bool {
    let marker = record_update_outcome();
    check_outcomes.contains(&marker)
        && check_outcomes
            .iter()
            .filter(|o| **o != marker)
            .all(|o| o.kind == Kind::Ok && o.notes.is_empty())
}

/// [`Step::apply_changed`] の既定: `Check` が記録の更新だけ ([`record_update_only`]) なら変えていない、ほかは変えたとみる (安全側)。
pub(crate) fn changed_unless_record_only(checked: &[Outcome]) -> bool {
    !record_update_only(checked)
}

/// [`Step::apply_changed`] の、`Apply` が書いたら必ず `Check` と違う行を返す手順向け: `Apply` の行が `Check` の行と同じ (種類・文・※ が
/// 並びまで同じ) なら変えていない、ほかは変えたとみる。`Check` の行が無ければ、変えたとみる。
pub(crate) fn changed_unless_same(checked: &[Outcome], applied: &[Outcome]) -> bool {
    checked.is_empty() || checked != applied
}

pub trait Step: Send + Sync {
    fn info(&self) -> StepInfo;
    /// 手順を流す。出力は `ctx.say`、結果は締めの表の行 (ふつうは 1 つ)。
    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome>;
    /// apply で、後ろの手順 `after` (id) が流れた直後に、この手順をもう一度流すか。
    ///
    /// 従来の直列実行 (`runner::execute`) では apply で流した手順に聞き、2 フェーズ `apply` (`runner::execute_two_phase_apply`) では
    /// Phase 2 で `Run` した手順 `after` の直後に、Phase 2 でスキップされた先行手順も含む全先行 `on` 手順に対して評価する。
    /// 後ろの手順が、この手順の書いた中身の前提を変えたときに true を返す (git-config は、openssh が OpenSSH を入れて core.sshCommand に
    /// 書く ssh.exe が変わったとき)。既定は流し直さない。
    fn rerun_after(&self, _ctx: &Ctx, _after: &str) -> bool {
        false
    }
    /// `check`・`apply --dry-run` (および 2 フェーズ `apply` の Phase 1) の並列実行時に、共有 `winget` キャッシュに事前取得してほしい情報と
    /// 同時実行制御フラグ。既定は不要
    fn winget_needs(&self) -> WingetNeeds {
        WingetNeeds::default()
    }
    /// 2 フェーズ `apply` で、`Check` 結果や `--force` に依らず Phase 2 の直列 `Apply` を必ず実行する手順か。
    ///
    /// `true` の手順 (`pjp`・`google-ime` 等) は 2 フェーズ `apply` の Phase 1 並列 `Check` を省き、Phase 2 で直接 `Mode::Apply` を実行する
    /// (通常の `dotfiles check`・`apply --dry-run` では従来どおり実行される)。既定は `false`。
    fn always_runs_in_apply(&self) -> bool {
        false
    }
    /// 2 フェーズ `apply` で、Phase 1 (`Mode::Check`) の結果から Phase 2 (`Mode::Apply { force }`) を省略してよいかを返す。
    ///
    /// 安全側に倒すため、**既定は常に [`ApplyDecision::Run`]** (省略を明示的 opt-in とし、新手順が精査なしに `Apply` を飛ばす事故を防ぐ)。
    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        _check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        ApplyDecision::Run
    }
    /// 2 フェーズ `apply` の Phase 2 で、ここに挙げた先行手順の id のいずれかが `Apply` で何かを変えたとき ([`Step::apply_changed`])、
    /// Phase 1 の `Check` の行は古いので、この手順を Phase 2 でもう一度 `Check` して (確かめ直し) `apply_decision` を決め直す (下流依存の宣言)。
    /// 確かめ直して `Run` なら `Apply` し、`Skip` なら確かめ直した出力と行をそのまま使う。
    ///
    /// 既定は空 (`&[]`)。推移的依存は Phase 2 の実行順 (`order` + `<id>.sh`) に沿った 1 パスで伝わる (確かめ直した手順も、`Apply` して
    /// 変えたときだけ、その下流を確かめ直させる)。
    fn apply_after_steps(&self) -> &'static [&'static str] {
        &[]
    }
    /// 2 フェーズ `apply` の Phase 2 で `Apply` を流した後に、この手順が何かを変えたか (下流の手順 (`apply_after_steps`) を確かめ直させるか)。
    /// `checked` は `Apply` を決めた `Check` の行 (Phase 1 か、Phase 2 で確かめ直した行)、`applied` は `Apply` の行。Phase 1 の `Check` を
    /// 省いた手順 (`always_runs_in_apply`) には聞かない (いつも変えたとみる)。
    ///
    /// 既定 ([`changed_unless_record_only`]) は、`Check` が記録の更新だけなら変えていない、ほかは変えたとみる (安全側: 迷えば下流を確かめ直す)。
    /// `Apply` が書いたら必ず `Check` と違う行を返す手順 (ps1・ensure・bootstrap: 書くのは `-Check` が直すことを出したときだけで、そのときの
    /// 行は「入れた」「揃えた」「上げた」や落ちたわけになる) は、[`changed_unless_same`] で、行が同じなら変えていないとみてよい。
    fn apply_changed(&self, checked: &[Outcome], _applied: &[Outcome]) -> bool {
        changed_unless_record_only(checked)
    }
    /// この手順が引き受けて管理するため、現行 runner 側では二重実行を避けてスキップすべき他手順の id 一覧
    /// (OpenTofu 層のストランギュラー移行用。既定は空)。
    fn delegated_step_ids(&self, _ctx: &Ctx) -> Vec<String> {
        Vec::new()
    }
}

/// 手順に渡す引数 (手順が 1 つだけで使うもの)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// google-ime の辞書の衝突で、語の diff も出す (`--show-words`)
    pub show_words: bool,
    /// OpenTofu ホスト構成 (`main.tf`) のディレクトリ (`--tofu-dir`)
    pub tofu_dir: Option<std::path::PathBuf>,
    /// `--steps` で明示指定された手順 id (空なら全手順)
    pub explicit_steps: Vec<String>,
}

/// 手順の一覧 (順番どおり)。
pub fn all() -> Vec<Box<dyn Step>> {
    all_with(Options::default())
}

/// 手順の一覧 (順番どおり。`options` を手順に渡す)。
pub fn all_with(options: Options) -> Vec<Box<dyn Step>> {
    let mut steps: Vec<Box<dyn Step>> = vec![
        Box::new(bootstrap::Bootstrap),
        // Antigravity (agy) の設定一式 (Windows にしか無い手順)
        Box::new(agy_browser::AgyBrowser),
        Box::new(agy_files::AgyFiles),
        Box::new(agy_hooks::AgyHooks),
        Box::new(agy_keybindings::AgyKeybindings),
        Box::new(agy_settings::AgySettings),
        Box::new(agy_skills::AgySkills),
        // Codex CLI の設定一式 (Windows にしか無い手順)
        Box::new(codex_config::CodexConfig),
        Box::new(codex_files::CodexFiles),
        Box::new(codex_hooks::CodexHooks),
        Box::new(codex_skills::CodexSkills),
        // Cua Driver (MCP) バイナリと Capability Manifest (Windows にしか無い手順)
        Box::new(cua_driver::CuaDriver),
        // W0-2 の Windows の側 (Windows にしか無い手順。dotfiles-private の docs/adr/064_win_w02_claude_skills_hub_*)
        Box::new(claude_env::ClaudeEnv),
        Box::new(notion::Notion),
        Box::new(pr_assignee::PrAssignee),
        // 廃止した控え one-password.json が残っていれば消す (1Password の有無は agent_render の @host で出し分ける)
        Box::new(one_password::OnePassword),
        Box::new(claude_skills::ClaudeSkills),
        // 公開の agent-skills の clone の skill を 3 エージェントへ配る (Windows にしか無い手順。Linux は setup の bootstrap-agent-skills.sh。
        // dotfiles-private の docs/superpowers/specs/2026-12-08-agent-skills-plugin-design.md)
        Box::new(agent_skills::AgentSkills(Agent::Claude)),
        Box::new(agent_skills::AgentSkills(Agent::Agy)),
        Box::new(agent_skills::AgentSkills(Agent::Codex)),
        // superpowers の skill を agy・Codex へ配る (Windows にしか無い手順。Linux は home-manager の nix/pkgs/superpowers)
        Box::new(superpowers_skills::SuperpowersSkills(Agent::Agy)),
        Box::new(superpowers_skills::SuperpowersSkills(Agent::Codex)),
        // agy の skill の一覧の大きさを見る (Windows にしか無い手順。Linux は setup の bootstrap-agy-skills.sh・bootstrap-agent-skills.sh が、
        // 配った後に見る)
        Box::new(agy_skill_list::AgySkillList),
        // ハブと子の道具 (nix/pkgs/pjp-tools) の exe を、key ごとの Release から落として dotfiles\bin に置く (Windows にしか無い手順。
        // dotfiles-private の docs/adr/124_*)。手順 pjp・hc-hub より先
        Box::new(pjp_tools::PjpTools),
        Box::new(pjp::Pjp),
        Box::new(hc_hub::HcHub),
        // 子の運用ルールの既定 (pjp-tools の crate の assets/child-rules.md) を、ユーザーの変更を残して ~/.config/pjp/ へ配る (Linux は
        // bootstrap-child-rules.sh。dotfiles-private の docs/adr/171_*)
        Box::new(child_rules::ChildRules),
        // pjp mq の手元設定 (dotfiles-private の pjp/mq.toml、無ければ既定テンプレート user-mq.toml) を ~/.config/pjp/mq.toml へ、この PC だけの値
        // (ホストの値の [mq.worker]) を mq.host.toml へ配る
        // (Linux は bootstrap-mq-config.sh)
        Box::new(mq_config::MqConfigStep),
        // Windows の Claude Code に dotfiles の設定を配る (Windows にしか無い手順。dotfiles-private の docs/adr/065_win_claude_config_*)
        Box::new(claude_files::ClaudeFiles),
        Box::new(claude_hook::ClaudeHook),
        Box::new(claude_statusline::ClaudeStatusline),
        Box::new(claude_footer_links::ClaudeFooterLinks),
        Box::new(claude_model_settings::ClaudeModelSettings),
        Box::new(claude_mq_trust::ClaudeMqTrust),
        Box::new(claude_skill_overrides::ClaudeSkillOverrides),
        // T3 Code の会話だけの Claude の設定 (T3 の Launch arguments が読むファイル) を ~/.claude/t3/ へ置く (Windows にしか無い手順。
        // dotfiles-private の docs/adr/090_win_claude_t3_launch_args_*)
        Box::new(claude_t3::ClaudeT3),
        // git の設定を WSL の home-manager と同じ git.toml から置く (Windows にしか無い手順。dotfiles-private の docs/adr/066_win_git_config_*)
        Box::new(git_config::GitConfig),
        // git-gh.exe を dotfiles\bin に置いて PATH に足し、git-via-gh.json を書く (Linux の nix/pkgs/git-gh・home/modules/agents.nix に当たる)
        Box::new(git_gh::GitGh),
        // マシンローカルの環境変数のファイル (~/.config/pjp/env) の頭の欄を、Linux の bootstrap-local-env と同じ印と規則で書き直す (Windows に
        // しか無い手順。dotfiles-private の docs/adr/105_win_local_env_*)
        Box::new(local_env::LocalEnv),
        // Notion の API キーの宣言 ([claude.notion.tokens]) を notion-tokens.json に書き、~/.config/pjp/env の行と ACL を値を出さずに確かめる (Linux の
        // home/modules/claude.nix と bootstrap-notion-tokens.sh を写した、Windows にしか無い手順。dotfiles-private の docs/adr/114_win_notion_api_token_*)
        Box::new(notion_tokens::NotionTokens),
        // dotfiles の herdr-app の mod を herdr-app の home の mods\ へ置く (Windows にしか無い手順。dotfiles-private の
        // docs/adr/068_win_herdr_app_mods_*)
        Box::new(herdr_app_mods::HerdrAppMods),
        // claude-skills の herdr-app の mod pjp-spaces を置き、main を写した layout pjp-main の spaces を pjp-spaces に替え、sidebar の
        // Spaces と Agents を dotfiles の mod pjp-sidebar-tabs のタブで切り替える形にする (Windows にしか無い手順。dotfiles-private の
        // docs/adr/072_win_herdr_app_pjp_spaces_*・106_win_herdr_app_sidebar_tabs_*)
        Box::new(herdr_app_pjp_spaces::HerdrAppPjpSpaces),
        // dotfiles の herdr-app のキーを herdr-app の home の keys.json に書き足す (Windows にしか無い手順。dotfiles-private の
        // docs/adr/070_win_herdr_app_keys_*)
        Box::new(herdr_app_keys::HerdrAppKeys),
        // ログオンのときに hc の core を普段の権限で起こす task を、ホストの値の [herdr] coreAtLogon を書いたホストに置く (Windows にしか無い
        // 手順。dotfiles-private の docs/adr/199_win_hc_core_at_logon_*)
        Box::new(hc_core_at_logon::HcCoreAtLogon),
        // SSH の会話からは hc の core を起こせないように、[herdr] denySshCoreStart を書いたホストの hc の状態のフォルダに、書き込みを断る権限を
        // 付ける (Windows にしか無い手順。同じ ADR)
        Box::new(hc_core_deny_ssh_start::HcCoreDenySshStart),
        // Windows の claude-personal・claude-work の ~/.claude-<名前> と launcher (Windows にしか無い手順。dotfiles-private の
        // docs/adr/081_win_claude_accounts_*)
        Box::new(claude_accounts::ClaudeAccounts),
        // agent-selector (c・cs・a・x) を Linux と同じ crate から作って dotfiles\bin に置く (Windows にしか無い手順。
        // dotfiles-private の docs/adr/132_agent_selector_*)
        Box::new(agent_selector::AgentSelector),
        // pjp-ghq-pull (ghq の repo をまとめて最新にする TUI) を、Linux と同じ crate の key ごとの Release から落として dotfiles\bin に置く
        // (Windows にしか無い手順。dotfiles-private の docs/adr/138_*)
        Box::new(pjp_ghq_pull::PjpGhqPull),
        // cc-pages (cc-page のページを見せるローカルの web ビューア。自作の OSS) を、版を固定した Release から dotfiles\bin に置き、ログオンの
        // task で cc-pages serve を常駐させる (Windows にしか無い手順。Linux は home/modules/cc-pages.nix と bootstrap-cc-pages.sh。
        // dotfiles-private の docs/superpowers/specs/2026-12-09-win-cc-pages-design.md)
        Box::new(cc_pages::CcPages),
        // claude の token の置き場の宣言 ([claude.tokens]) を claude-tokens.json に書く (Linux の home/modules/claude.nix を写した、Windows にしか無い
        // 手順。読むのは claude-account audit。dotfiles-private の docs/adr/123_claude_token_watch_*)
        Box::new(claude_tokens::ClaudeTokens),
        Box::new(github_tokens::GithubTokens),
        // OpenTofu + 自前 Go Provider ハイブリッド層 (order 87〜89。ホスト別 main.tf 未配置の未移行ホストでは待機)
        Box::new(opentofu::OpenTofu {
            tofu_dir: options.tofu_dir.clone(),
            explicit_selected: options.explicit_steps.iter().any(|s| s == "opentofu"),
        }),
        Box::new(tofu_provider::TofuProvider {
            tofu_dir: options.tofu_dir.clone(),
            explicit_selected: options.explicit_steps.iter().any(|s| s == "tofu-provider"),
        }),
        Box::new(tofu::Tofu {
            tofu_dir: options.tofu_dir,
        }),
        Box::new(files::Files),
        // $PROFILE に starship の init の 1 行を、dotfiles.ps1 を読む行より前に足す (Windows にしか無い手順。starship を入れるのは ps1 の手順
        // starship。dotfiles-private の docs/superpowers/specs/2026-11-25-win-starship-install-design.md)
        Box::new(starship_init::StarshipInit),
        // WSL の setup の手順を写したもの (移す順と移し方は dotfiles-private の docs/adr/060_win_runner_core_* の §2 A)
        Box::new(powershell_profile::PowershellProfile),
        Box::new(powertoys::PowerToys),
        Box::new(fancyzones::FancyZones),
        Box::new(ssh_config::SshConfig),
        // github.com の SSH のホスト鍵を known_hosts に足す (Windows にしか無い手順。ssh-config と同じ pjpPrivateRepos で on/off)
        Box::new(ssh_known_hosts::SshKnownHosts),
        Box::new(port_forward::PortForward),
        Box::new(terminal::Terminal),
        Box::new(international::International),
        Box::new(google_ime::GoogleIme {
            show_words: options.show_words,
        }),
        Box::new(pin_updates::PinUpdates),
        // T3 Code のテレメトリの環境変数と settings.json (Windows にしか無い手順。T3 Code を入れるのは ps1 の手順 t3-code。dotfiles-private の
        // docs/adr/091_t3_code_opt_in_*)
        Box::new(t3_code_settings::T3CodeSettings),
        // Discord の「起動時に自動で開く」と「システムトレイに最小化」を off にする (Windows にしか無い手順。Discord を入れるのは ensure の手順
        // discord。dotfiles-private の docs/superpowers/specs/2026-12-09-win-discord-settings-design.md)
        Box::new(discord_settings::DiscordSettings),
        // Orca の匿名の使用状況データの送信を切るユーザー環境変数 (Windows にしか無い手順。Orca を入れるのは ps1 の手順 orca。dotfiles-private の
        // docs/adr/154_win_orca_telemetry_env_*)
        Box::new(orca_settings::OrcaSettings),
        // Orca の CLI の置き場をユーザーの PATH に足す (Windows にしか無い手順。dotfiles-private の
        // docs/superpowers/specs/2026-12-12-orca-cli-path-and-hub-register-design.md)
        Box::new(orca_cli_path::OrcaCliPath),
        // mise の shims の置き場をユーザーの PATH の頭に置く (Windows にしか無い手順。mise を入れるのは ps1 の手順 mise。dotfiles-private の
        // docs/superpowers/specs/2026-12-14-win-mise-design.md)
        Box::new(mise_shims_path::MiseShimsPath),
        // mise で全体に入れる道具 (win/mise/dotfiles-tools.toml の bottom・go・jq・node) を固定した版で入れる (Windows にしか無い手順。dotfiles-private の
        // docs/superpowers/specs/2026-12-16-win-go-mise-design.md)
        Box::new(mise_tools::MiseTools),
        // Orca のハブ ~/o を公開の pjp-hub.exe init --flavor orca で作り、Orca に登録する (Windows にしか無い手順。dotfiles-private の
        // docs/superpowers/specs/2026-12-11-orca-hub-design.md・2026-12-12-orca-cli-path-and-hub-register-design.md)
        Box::new(orca_hub::OrcaHub),
        // Orca の Update delay を dotfiles の版の猶予にする (Orca が閉じているときだけ Orca の profile の SQLite を書く。Windows にしか無い
        // 手順。dotfiles-private の docs/adr/160_win_orca_update_delay_*)
        Box::new(orca_update_delay::OrcaUpdateDelay),
        // Orca の起動時デフォルトモデルと effort を agent-selector の既定と同期する (Orca が閉じているときだけ Orca の profile の SQLite を
        // 書く。Windows にしか無い手順。dotfiles-private の docs/adr/184_win_orca_agent_models_*)
        Box::new(orca_agent_models::OrcaAgentModels),
        // T3 Code のハブ ~/t3-hub を公開の pjp-hub.exe init --flavor t3 で作る (Windows にしか無い手順。dotfiles-private の
        // docs/superpowers/specs/2026-12-16-t3-hub-split-design.md)
        Box::new(t3_hub::T3Hub),
    ];
    for spec in tool_skill::SPECS {
        steps.push(Box::new(tool_skill::ToolSkill(spec)));
    }
    for spec in op_reason_skill::SPECS {
        steps.push(Box::new(op_reason_skill::OpReasonSkill(spec)));
    }
    for spec in ps1::SPECS {
        steps.push(Box::new(ps1::Ps1Step(spec)));
    }
    // 確かめて揃える ps1 の手順 (版を固定しない winget のアプリと 1Password CLI・MesloLGM Nerd Font・Windows の設定。Windows にしか無い手順)
    for spec in ensure::SPECS {
        steps.push(Box::new(ensure::EnsureStep(spec)));
    }
    for p in pending::PENDING {
        steps.push(Box::new(pending::Pending(p)));
    }
    // 同じ order は、もとの WSL の setup と同じく script の名前 (`<id>.sh`) の辞書順。id だけで比べると、ある id が別の id の頭に
    // なっているとき (foo と foo-bar) に順が変わる (script の名前では foo-bar.sh が先。'-' が '.' より前)
    steps.sort_by_key(|s| (s.info().order, format!("{}.sh", s.info().id)));
    steps
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 一覧の順番 (order・同じ order は `<id>.sh` の辞書順)・id が重ならない
    //! - Windows にしか無い手順の一覧
    //! - on/off の決め方 (道具の switch・グループ)
    //! - 2 フェーズ apply の約束: 手順ごとの `apply_decision`・`apply_after_steps` (先行する手順だけを指す)・`apply_changed` (記録の更新だけ・
    //!   ps1 の形で行が同じなら変えていない)。どの手順も `apply_decision` を書く (既定の Run に黙って頼らない)

    use super::*;
    use crate::host::{Groups, parse};
    use std::path::Path;

    #[test]
    fn order_of_steps() {
        let ids: Vec<(u16, &str)> = all()
            .iter()
            .map(|s| (s.info().order, s.info().id))
            .collect();
        assert_eq!(
            ids,
            vec![
                (5, "bootstrap"),
                (6, "winget"),
                (49, "ask-reason"),
                (50, "agy-browser"),
                (50, "agy-files"),
                (50, "agy-hooks"),
                (50, "agy-keybindings"),
                (50, "agy-settings"),
                (50, "agy-skills"),
                (50, "claude-env"),
                (50, "claude-files"),
                (50, "claude-footer-links"),
                (50, "claude-hook"),
                (50, "claude-model-settings"),
                (50, "claude-skills"),
                (50, "claude-statusline"),
                (50, "claude-t3"),
                (50, "codex-config"),
                (50, "codex-files"),
                (50, "codex-hooks"),
                (50, "codex-skills"),
                (50, "git-config"),
                (50, "git-gh"),
                (50, "local-env"),
                (50, "notion"),
                (50, "one-password"),
                (50, "pr-assignee"),
                (51, "agy-agent-skills"),
                (51, "claude-agent-skills"),
                (51, "codex-agent-skills"),
                (52, "agy-superpowers"),
                (52, "codex-superpowers"),
                (54, "pjp-tools"),
                (55, "notion-tokens"),
                (55, "pjp"),
                (60, "child-rules"),
                (60, "claude-mq-trust"),
                (60, "claude-skill-overrides"),
                (60, "hc-hub"),
                (60, "mq-config"),
                (87, "opentofu"),
                (88, "tofu-provider"),
                (89, "tofu"),
                (90, "files"),
                (90, "op-reason"),
                (91, "powertoys"),
                (91, "ssh-config"),
                (91, "ssh-known-hosts"),
                (92, "fancyzones"),
                (94, "starship-init"),
                (95, "google-ime-install"),
                (95, "powershell-profile"),
                (96, "openssh"),
                (96, "sshd"),
                (96, "tailscale"),
                (97, "1password"),
                (97, "7zip"),
                (97, "agy"),
                (97, "aws-cli"),
                (97, "chrome"),
                (97, "claude-code"),
                (97, "claude-desktop"),
                (97, "codex"),
                (97, "cua-driver"),
                (97, "discord"),
                (97, "everything"),
                (97, "firefox"),
                (97, "fzf"),
                (97, "gcloud"),
                (97, "gemini-desktop"),
                (97, "ghq"),
                (97, "glab"),
                (97, "google-drive"),
                (97, "herdr-app"),
                (97, "line"),
                (97, "link-picker"),
                (97, "mise"),
                (97, "mupdf"),
                (97, "nerd-font"),
                (97, "notion-app"),
                (97, "ntn"),
                (97, "obs-studio"),
                (97, "op-cli"),
                (97, "orca"),
                (97, "pin-updates"),
                (97, "pjpd"),
                (97, "rufus"),
                (97, "screentogif"),
                (97, "slack"),
                (97, "starship"),
                (97, "t3-code"),
                (97, "thorium"),
                (97, "treesize"),
                (97, "type-clipboard"),
                (97, "voicemeeter"),
                (97, "vscode"),
                (98, "agy-hc-skill"),
                (98, "agy-herdr-app-skill"),
                (98, "agy-op-reason-skill"),
                (98, "codex-hc-skill"),
                (98, "codex-herdr-app-skill"),
                (98, "codex-op-reason-skill"),
                (98, "discord-settings"),
                (98, "google-ime"),
                (98, "hc-core-at-logon"),
                (98, "hc-core-deny-ssh-start"),
                (98, "hc-skill"),
                (98, "herdr-app-mods"),
                (98, "herdr-app-pjp-spaces"),
                (98, "herdr-app-skill"),
                (98, "mise-shims-path"),
                (98, "mise-tools"),
                (98, "op-reason-skill"),
                (98, "orca-agent-models"),
                (98, "orca-cli-path"),
                (98, "orca-hub"),
                (98, "orca-settings"),
                (98, "orca-update-delay"),
                (98, "t3-code-settings"),
                (98, "t3-hub"),
                (98, "tailscale-unattended"),
                (99, "agent-selector"),
                (99, "agy-skill-list"),
                (99, "alt-tab"),
                (99, "cc-pages"),
                (99, "claude-accounts"),
                (99, "claude-tokens"),
                (99, "github-tokens"),
                (99, "google-ime-only"),
                (99, "herdr-app-keys"),
                (99, "international"),
                (99, "onedrive-removal"),
                (99, "pjp-ghq-pull"),
                (99, "port-forward"),
                (99, "power"),
                (99, "privacy-machine"),
                (99, "privacy-user"),
                (99, "terminal"),
                (99, "utf8-locale"),
                (99, "wsl"),
            ]
        );
    }

    #[test]
    fn gates() {
        let h = parse(
            "group = \"minimum\"\n[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        assert_eq!(Gate::Always.off_reason(&h), None);
        assert_eq!(Gate::Tool("windowsHerdr").off_reason(&h), None);
        assert_eq!(
            Gate::Tool("windowsNtn").off_reason(&h).unwrap(),
            "このホストでは off (windowsNtn = false。グループ minimum の既定)"
        );
        // 効く条件のある道具: どれも true のときだけ on。off のわけは最初の false の道具
        assert_eq!(
            Gate::AllTools(&["windowsHerdr", "windowsNtn"])
                .off_reason(&h)
                .unwrap(),
            "このホストでは off (windowsNtn = false。グループ minimum の既定)"
        );
        assert_eq!(
            Gate::AllTools(&["windowsClaudeCode", "windowsHerdr"]).off_reason(&h),
            None
        );
        assert_eq!(
            Gate::AllTools(&["windowsClaudeAccounts", "windowsClaudeCode"]).describe(),
            "windowsClaudeAccounts・windowsClaudeCode"
        );
        // どれかが true なら on。off のわけは、どれも false で、それぞれの値がどこで決まったか
        let any = Gate::AnyTool(&["herdrHub", "privateSkills"]);
        assert_eq!(
            any.off_reason(&h).unwrap(),
            "このホストでは off (herdrHub = false はグループ minimum の既定・privateSkills = false はグループ minimum の既定。どれかが true なら on)"
        );
        let host =
            |text: &str| parse(text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let hub = host(
            "group = \"minimum\"\n[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n",
        );
        assert_eq!(any.off_reason(&hub), None);
        let skills = host(
            "group = \"minimum\"\n[tools]\nwindowsClaudeCode = true\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n",
        );
        assert_eq!(any.off_reason(&skills), None);
        let written = host("group = \"minimum\"\n[tools]\nherdrHub = false\n");
        assert_eq!(
            any.off_reason(&written).unwrap(),
            "このホストでは off (herdrHub = false はホストの値・privateSkills = false はグループ minimum の既定。どれかが true なら on)"
        );
        assert_eq!(any.describe(), "herdrHub か privateSkills");
    }

    /// pollenjp の private な repo (dotfiles-private) を読む手順 (ssh-config・port-forward) は pjpPrivateRepos、
    /// gh のログインを読む手順 (pin-updates) は windowsGh で on/off。bootstrap はいつも on (pjpPrivateRepos は -Private、windowsGh のみは -Gh で確かめる)。
    /// google-ime はいつも on (辞書だけを pjpPrivateRepos で扱う)
    #[test]
    fn pjp_private_repos_and_windows_gh_gates() {
        let parse_host =
            |text: &str| parse(text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let minimum = parse_host("group = \"minimum\"\n");
        let gh_only = parse_host("[tools]\nwindowsGh = true\n");
        let private = parse_host("[tools]\npjpPrivateRepos = true\nwindowsGh = true\n");
        let gate_of = |id: &str| {
            all()
                .into_iter()
                .find(|s| s.info().id == id)
                .unwrap()
                .info()
                .gate
        };
        for id in ["ssh-config", "ssh-known-hosts", "port-forward"] {
            assert_eq!(gate_of(id), Gate::Tool("pjpPrivateRepos"), "{id}");
            assert_eq!(
                gate_of(id).off_reason(&minimum).unwrap(),
                "このホストでは off (pjpPrivateRepos = false。グループ minimum の既定)",
                "{id}"
            );
            assert_eq!(
                gate_of(id).off_reason(&gh_only).unwrap(),
                "このホストでは off (pjpPrivateRepos = false。グループ minimum の既定)",
                "{id}"
            );
            assert_eq!(gate_of(id).off_reason(&private), None, "{id}");
        }
        assert_eq!(gate_of("pin-updates"), Gate::Tool("windowsGh"));
        assert_eq!(
            gate_of("pin-updates").off_reason(&minimum).unwrap(),
            "このホストでは off (windowsGh = false。グループ minimum の既定)",
        );
        assert_eq!(gate_of("pin-updates").off_reason(&gh_only), None);
        assert_eq!(gate_of("pin-updates").off_reason(&private), None);
        for id in ["bootstrap", "google-ime"] {
            assert_eq!(gate_of(id), Gate::Always, "{id}");
        }
    }

    /// 全 112 手順の `apply_after_steps()` が実在する手順 id かつ `steps::all()` 順 (`order` + `<id>.sh`) で
    /// 厳密に先行する手順だけを指し、重複が無いことを検証する。
    #[test]
    fn apply_after_steps_reference_strictly_earlier_steps() {
        let steps = all();
        let index_by_id: std::collections::BTreeMap<&str, usize> = steps
            .iter()
            .enumerate()
            .map(|(i, s)| (s.info().id, i))
            .collect();
        for (idx, step) in steps.iter().enumerate() {
            let id = step.info().id;
            let mut seen = std::collections::BTreeSet::new();
            for &dep in step.apply_after_steps() {
                assert!(
                    seen.insert(dep),
                    "{id} の apply_after_steps に重複がある: {dep}"
                );
                let Some(&dep_idx) = index_by_id.get(dep) else {
                    panic!("{id} の apply_after_steps に存在しない手順がある: {dep}");
                };
                assert!(
                    dep_idx < idx,
                    "{id} (idx={idx}, order={}) の apply_after_steps が後続または自身を指している: {dep} (idx={dep_idx}, order={})",
                    step.info().order,
                    steps[dep_idx].info().order
                );
            }
        }
    }

    /// 主要ステップの 2 フェーズ `apply_decision` 契約を検証する。
    #[test]
    fn apply_decision_contracts_for_key_steps() {
        use crate::manifest::Roots;
        use crate::testutil::{FakeSys, TempDir};

        let t = TempDir::new("apply-decision");
        fn make_ctx<'a>(t: &TempDir, sys: &'a FakeSys, out: &'a mut Vec<u8>) -> Ctx<'a> {
            Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys,
                out,
            }
        }
        let steps = all();
        let step_of = |id: &str| -> &dyn Step {
            steps
                .iter()
                .find(|s| s.info().id == id)
                .unwrap_or_else(|| panic!("missing step {id}"))
                .as_ref()
        };

        let ok = [Outcome::new(Kind::Ok, "ok")];
        let info_out = [Outcome::new(Kind::Info, "info")];
        let manual = [Outcome::new(Kind::Manual, "manual")];
        let ok_and_manual = [
            Outcome::new(Kind::Ok, "ok"),
            Outcome::new(Kind::Manual, "alert"),
        ];
        let fix = [Outcome::new(Kind::Fix, "fix")];
        let missing = [Outcome::new(Kind::Missing, "missing")];
        let failed = [Outcome::new(Kind::Failed, "failed")];

        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let ctx = make_ctx(&t, &sys, &mut out);

        // 1. 既定の保守的契約: オーバーライドしていない手順は常に Run
        struct DefaultStep;
        impl Step for DefaultStep {
            fn info(&self) -> StepInfo {
                StepInfo {
                    id: "dummy",
                    order: 99,
                    title: "dummy",
                    gate: Gate::Always,
                    ported: true,
                }
            }
            fn run(&self, _ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
                vec![]
            }
        }
        assert_eq!(
            DefaultStep.apply_decision(&ctx, false, &ok),
            ApplyDecision::Run
        );

        // 2. 常に Phase 2 必須 (pjp・google-ime・agy-skill-list) かつ Phase 1 の無駄な Check 自体を省略する
        for id in ["pjp", "google-ime", "agy-skill-list"] {
            assert!(
                step_of(id).always_runs_in_apply(),
                "{id} は always_runs_in_apply() == true"
            );
            assert_eq!(
                step_of(id).apply_decision(&ctx, false, &ok),
                ApplyDecision::Run,
                "{id} は Ok でも Phase 2 必須"
            );
            assert_eq!(
                step_of(id).apply_decision(&ctx, true, &ok),
                ApplyDecision::Run,
                "{id} (--force)"
            );
        }

        // 3. ps1・ensure (power 除く)・t3-hub・mise-tools: Ok/Info/Manual は Skip、Missing/Fix/Failed は Run
        for id in [
            "winget",
            "sshd",
            "claude-desktop",
            "codex",
            "7zip",
            "alt-tab",
            "google-ime-only",
            "utf8-locale",
            "t3-hub",
            "mise-tools",
            "claude-mq-trust",
        ] {
            let s = step_of(id);
            for force in [false, true] {
                assert_eq!(
                    s.apply_decision(&ctx, force, &ok),
                    ApplyDecision::Skip,
                    "{id}"
                );
                assert_eq!(
                    s.apply_decision(&ctx, force, &info_out),
                    ApplyDecision::Skip,
                    "{id}"
                );
                assert_eq!(
                    s.apply_decision(&ctx, force, &manual),
                    ApplyDecision::Skip,
                    "{id}"
                );
                assert_eq!(
                    s.apply_decision(&ctx, force, &ok_and_manual),
                    ApplyDecision::Skip,
                    "{id}"
                );
                assert_eq!(
                    s.apply_decision(&ctx, force, &fix),
                    ApplyDecision::Run,
                    "{id}"
                );
                assert_eq!(
                    s.apply_decision(&ctx, force, &missing),
                    ApplyDecision::Run,
                    "{id}"
                );
                assert_eq!(
                    s.apply_decision(&ctx, force, &failed),
                    ApplyDecision::Run,
                    "{id}"
                );
                assert_eq!(
                    s.apply_decision(&ctx, force, &[]),
                    ApplyDecision::Run,
                    "{id}"
                );
            }
        }

        // 3a. t3-hub は hc-hub と同じく pjp-hub.exe を置く pjp-tools の後、mise-tools は
        //     dotfiles-tools.toml を置く files と mise を入れる mise の後、hc-core-at-logon と hc-core-deny-ssh-start は herdr-core.exe を入れる
        //     herdr-app の後で確かめ直す
        for id in ["hc-core-at-logon", "hc-core-deny-ssh-start"] {
            assert_eq!(step_of(id).apply_after_steps(), &["herdr-app"], "{id}");
        }
        assert_eq!(
            step_of("t3-hub").apply_after_steps(),
            step_of("hc-hub").apply_after_steps()
        );
        assert_eq!(
            step_of("mise-tools").apply_after_steps(),
            &["files", "mise"]
        );

        // 3a-2. child-rules・mq-config は衝突 (Manual) を check の行のまま出す。--force は ok や衝突の行でも書き換えるので流す
        for id in ["child-rules", "mq-config"] {
            let s = step_of(id);
            assert_eq!(
                s.apply_decision(&ctx, false, &ok),
                ApplyDecision::Skip,
                "{id}"
            );
            assert_eq!(
                s.apply_decision(&ctx, false, &manual),
                ApplyDecision::Skip,
                "{id}"
            );
            assert_eq!(
                s.apply_decision(&ctx, false, &fix),
                ApplyDecision::Run,
                "{id}"
            );
            assert_eq!(
                s.apply_decision(&ctx, true, &ok),
                ApplyDecision::Run,
                "{id}"
            );
        }

        // 3b. pin-updates は apply も check と同じこと (読んで知らせるだけ) なので、行があればどの種類でも Skip (確かめられなかった
        //     failed でも、Phase 2 で問い合わせ直さない)。行が無ければ Run
        let pin = step_of("pin-updates");
        for force in [false, true] {
            for outcomes in [
                &ok[..],
                &info_out,
                &manual,
                &ok_and_manual,
                &fix,
                &missing,
                &failed,
            ] {
                assert_eq!(
                    pin.apply_decision(&ctx, force, outcomes),
                    ApplyDecision::Skip,
                    "{outcomes:?}"
                );
            }
            assert_eq!(pin.apply_decision(&ctx, force, &[]), ApplyDecision::Run);
        }

        // 3c. bootstrap は継続的な Manual を Skip とし、-Upgrade 対象 (Git/gh) の版未取得注記付き Manual のみ Run、
        //     power は Ok のみ Skip (powercfg 一時読み取り失敗で Manual に化けた場合に Run)、
        //     hc-core-at-logon・hc-core-deny-ssh-start も Ok のみ Skip (使わないホストで読めなかった Info でも、読み直して残っていれば片付ける)、
        //     claude-hook / codex-hooks / agy-hooks は注記あり (ask-reason NotReady 等) なら Run
        let bs = step_of("bootstrap");
        assert_eq!(bs.apply_decision(&ctx, false, &ok), ApplyDecision::Skip);
        assert_eq!(
            bs.apply_decision(&ctx, false, &info_out),
            ApplyDecision::Skip
        );
        assert_eq!(bs.apply_decision(&ctx, false, &manual), ApplyDecision::Skip);
        let unreadable_upgrade_manual =
            [
                Outcome::new(Kind::Manual, "bootstrap の差がある").note(format!(
                    "{}Git for Windows",
                    bootstrap::UNREADABLE_UPGRADE_VERSION_NOTE
                )),
            ];
        assert_eq!(
            bs.apply_decision(&ctx, false, &unreadable_upgrade_manual),
            ApplyDecision::Run
        );
        assert_eq!(bs.apply_decision(&ctx, false, &fix), ApplyDecision::Run);

        let pwr = step_of("power");
        assert_eq!(pwr.apply_decision(&ctx, false, &ok), ApplyDecision::Skip);
        assert_eq!(pwr.apply_decision(&ctx, false, &manual), ApplyDecision::Run);

        for id in ["hc-core-at-logon", "hc-core-deny-ssh-start"] {
            let step = step_of(id);
            assert_eq!(step.apply_decision(&ctx, false, &ok), ApplyDecision::Skip);
            assert_eq!(step.apply_decision(&ctx, true, &ok), ApplyDecision::Skip);
            for outcomes in [&info_out[..], &manual, &fix, &missing, &failed, &[]] {
                assert_eq!(
                    step.apply_decision(&ctx, false, outcomes),
                    ApplyDecision::Run,
                    "{id}: {outcomes:?}"
                );
            }
        }

        let ok_with_ask_note =
            [Outcome::new(Kind::Ok, "ok").note("ask-reason の hook を登録しない")];
        for id in ["claude-hook", "codex-hooks", "agy-hooks"] {
            assert_eq!(
                step_of(id).apply_decision(&ctx, false, &ok),
                ApplyDecision::Skip,
                "{id}"
            );
            assert_eq!(
                step_of(id).apply_decision(&ctx, false, &ok_with_ask_note),
                ApplyDecision::Run,
                "{id} は注記ありなら Phase 2 で再確認"
            );
        }

        // 4. powertoys: --force または SSH 会話内では常に Run
        let pt = step_of("powertoys");
        assert_eq!(pt.apply_decision(&ctx, false, &ok), ApplyDecision::Skip);
        assert_eq!(
            pt.apply_decision(&ctx, false, &info_out),
            ApplyDecision::Skip
        );
        assert_eq!(pt.apply_decision(&ctx, true, &ok), ApplyDecision::Run);
        assert_eq!(pt.apply_decision(&ctx, false, &fix), ApplyDecision::Run);
        let ssh_sys = FakeSys::new(|_| unreachable!()).with_env("SSH_CONNECTION", "1 2 3 4");
        let mut ssh_out = Vec::new();
        let ssh_ctx = make_ctx(&t, &ssh_sys, &mut ssh_out);
        assert_eq!(pt.apply_decision(&ssh_ctx, false, &ok), ApplyDecision::Run);

        // 5. fancyzones: 記録ファイル両方あり & !force & Ok だけ Skip、--force は Ok でも Run
        let fz = step_of("fancyzones");
        assert_eq!(fz.apply_decision(&ctx, false, &ok), ApplyDecision::Run);
        t.write("state/windows-fancyzones.applied.json", "{}\n");
        assert_eq!(fz.apply_decision(&ctx, false, &ok), ApplyDecision::Run);
        t.write("state/windows-fancyzones.assigned.json", "{}\n");
        assert_eq!(fz.apply_decision(&ctx, false, &ok), ApplyDecision::Skip);
        assert_eq!(fz.apply_decision(&ctx, true, &ok), ApplyDecision::Run);
        assert_eq!(fz.apply_decision(&ctx, false, &manual), ApplyDecision::Run);

        // 6. release_bin (pjp-tools): dirty worktree (Info) は Run、キャッシュ世代 > 3 も Run
        let pjp_tools = step_of("pjp-tools");
        assert_eq!(
            pjp_tools.apply_decision(&ctx, false, &ok),
            ApplyDecision::Skip
        );
        assert_eq!(
            pjp_tools.apply_decision(&ctx, false, &info_out),
            ApplyDecision::Run
        );
        for i in 0..4 {
            let dir = format!("home/AppData/Local/dotfiles/pjp-tools/{i:040x}");
            std::fs::create_dir_all(t.path().join(dir)).unwrap();
        }
        assert_eq!(
            pjp_tools.apply_decision(&ctx, false, &ok),
            ApplyDecision::Run
        );

        // 7. orca-update-delay・orca-agent-models: Ok のみ Skip、Manual は Lock::Stale 掃除のため Run
        for id in ["orca-update-delay", "orca-agent-models"] {
            let s = step_of(id);
            assert_eq!(
                s.apply_decision(&ctx, false, &ok),
                ApplyDecision::Skip,
                "{id}"
            );
            assert_eq!(
                s.apply_decision(&ctx, false, &manual),
                ApplyDecision::Run,
                "{id}"
            );
        }

        // 8. herdr-app-keys・claude-skill-overrides: 記録破損の note が付いた Ok は Run
        let ok_with_note = [Outcome::new(Kind::Ok, "ok").note("記録が読めない")];
        t.write("state/herdr-app-keys.applied.json", "{}\n");
        t.write("state/claude-skill-overrides.applied.json", "{}\n");
        assert_eq!(
            step_of("herdr-app-keys").apply_decision(&ctx, false, &ok),
            ApplyDecision::Skip
        );
        assert_eq!(
            step_of("herdr-app-keys").apply_decision(&ctx, false, &ok_with_note),
            ApplyDecision::Run
        );
        assert_eq!(
            step_of("claude-skill-overrides").apply_decision(&ctx, false, &ok),
            ApplyDecision::Skip
        );
        assert_eq!(
            step_of("claude-skill-overrides").apply_decision(&ctx, false, &ok_with_note),
            ApplyDecision::Run
        );

        // 9. 記録ファイル型全 27 手順 (24 Ok+Rec + fancyzones + claude-skill-overrides + herdr-app-keys) は、
        //    記録ファイル自体が存在しても Check が record_update_outcome() (Kind::Info) を返したら必ず Run になる
        let ok_and_rec_update = [Outcome::new(Kind::Ok, "ok"), record_update_outcome()];
        let record_steps: &[(&str, &str)] = &[
            ("files", files::RECORD_FILE),
            ("ssh-config", ssh_config::RECORD_FILE),
            ("port-forward", port_forward::RECORD_FILE),
            ("terminal", terminal::RECORD_FILE),
            ("international", international::RECORD_FILE),
            ("starship-init", starship_init::RECORD_FILE),
            ("powershell-profile", powershell_profile::RECORD_FILE),
            ("cc-pages", cc_pages::RECORD),
            ("git-config", git_config::RECORD_FILE),
            ("herdr-app-mods", herdr_app_mods::RECORD_FILE),
            ("herdr-app-pjp-spaces", herdr_app_pjp_spaces::RECORD_FILE),
            ("claude-accounts", claude_accounts::RECORD_FILE),
            ("agy-files", agy_files::RECORD_FILE),
            ("agy-skills", agy_skills::RECORD_FILE),
            ("claude-files", claude_files::RECORD_FILE),
            ("claude-skills", claude_skills::RECORD_FILE),
            ("claude-t3", claude_t3::RECORD_FILE),
            ("codex-files", codex_files::RECORD_FILE),
            ("codex-skills", codex_skills::RECORD_FILE),
            ("agy-agent-skills", "agy-agent-skills.deployed.json"),
            ("claude-agent-skills", "claude-agent-skills.deployed.json"),
            ("codex-agent-skills", "codex-agent-skills.deployed.json"),
            ("agy-superpowers", "agy-superpowers.deployed.json"),
            ("codex-superpowers", "codex-superpowers.deployed.json"),
            ("fancyzones", fancyzones::RECORD_FILE),
            (
                "claude-skill-overrides",
                claude_skill_overrides::RECORD_FILE,
            ),
            ("herdr-app-keys", herdr_app_keys::RECORD_FILE),
        ];
        assert_eq!(record_steps.len(), 27);
        for (id, rec_file) in record_steps {
            t.write(&format!("state/{rec_file}"), "{}\n");
            let s = step_of(id);
            assert_eq!(
                s.apply_decision(&ctx, false, &ok),
                ApplyDecision::Skip,
                "{id}: 記録ファイルあり・全行 Ok なら Skip"
            );
            assert_eq!(
                s.apply_decision(&ctx, false, &ok_and_rec_update),
                ApplyDecision::Run,
                "{id}: 記録更新必要 (Info) があるときは必ず Run"
            );
        }
    }

    /// 記録ファイル自体は存在するがハッシュが古い・鍵が欠けている状態で、中身は repo と一致している場合、
    /// `Mode::Check` が `record_update_outcome()` を返し `apply_decision` が `Run` になり、`Mode::Apply` で記録が修復される
    #[test]
    fn stale_record_file_triggers_two_phase_apply_and_repairs_record() {
        use crate::host::{Groups, HostValues};
        use crate::manifest::Roots;
        use crate::testutil::{FakeSys, TempDir};
        use std::path::Path;

        let t = TempDir::new("stale-record");
        // files 手順: 置き先の中身は repo と同じだが、記録ファイルのハッシュが古い
        t.write("dotfiles/win/a.txt", "hello\n");
        t.write(
            "dotfiles/win/manifest.toml",
            "[[files]]\nsrc = \"a.txt\"\ndst = \"%USERPROFILE%/a.txt\"\n",
        );
        t.write("home/a.txt", "hello\n");
        let dst_key = t.path().join("home").join("a.txt");
        let stale_json = serde_json::json!({
            dst_key.to_string_lossy().into_owned(): "0000000000000000000000000000000000000000000000000000000000000000"
        });
        t.write(
            &format!("state/{}", files::RECORD_FILE),
            &format!("{}\n", serde_json::to_string_pretty(&stale_json).unwrap()),
        );

        let sys = FakeSys::new(|_| unreachable!());
        let host = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        let run_files = |mode: Mode| {
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: host.clone(),
                sys: &sys,
                out: &mut out,
            };
            let outcomes = files::Files.run(&mut ctx, mode);
            let decision = files::Files.apply_decision(&ctx, false, &outcomes);
            (outcomes, decision)
        };

        // 1. 記録が古い状態の Check: Ok + Info (記録の更新が必要) → ApplyDecision::Run
        let (check1, dec1) = run_files(Mode::Check);
        assert_eq!(check1.len(), 2, "{check1:?}");
        assert_eq!(check1[0].kind, Kind::Ok);
        assert_eq!(check1[1], record_update_outcome());
        assert_eq!(dec1, ApplyDecision::Run);

        // 2. Apply で記録を修復
        let (applied, _) = run_files(Mode::Apply { force: false });
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].kind, Kind::Ok);

        // 3. 修復後の Check: Ok のみ → ApplyDecision::Skip
        let (check2, dec2) = run_files(Mode::Check);
        assert_eq!(check2.len(), 1, "{check2:?}");
        assert_eq!(check2[0].kind, Kind::Ok);
        assert_eq!(dec2, ApplyDecision::Skip);
    }

    /// 「変えたか」の決め方の道具: 記録の更新だけ (記録の更新の行と ※ の無い ok だけ) なら変えていない。行が同じなら変えていない (check の
    /// 行が無ければ変えたとみる)。check と同じことをする手順は、行があれば Skip
    #[test]
    fn changed_judgement_helpers() {
        let ok = Outcome::new(Kind::Ok, "ok");
        let rec = record_update_outcome();
        assert!(record_update_only(&[ok.clone(), rec.clone()]));
        assert!(record_update_only(std::slice::from_ref(&rec)));
        assert!(
            !record_update_only(std::slice::from_ref(&ok)),
            "記録の更新の行が無い"
        );
        assert!(!record_update_only(&[]));
        assert!(
            !record_update_only(&[ok.clone().note("x"), rec.clone()]),
            "※ のある ok は、記録の更新だけと言えない"
        );
        assert!(!record_update_only(&[
            Outcome::new(Kind::Manual, "m"),
            rec.clone()
        ]));
        assert!(!changed_unless_record_only(&[ok.clone(), rec.clone()]));
        assert!(changed_unless_record_only(std::slice::from_ref(&ok)));
        assert!(changed_unless_record_only(&[]));

        let same = [ok.clone()];
        assert!(!changed_unless_same(&same, &same));
        assert!(changed_unless_same(
            &same,
            &[Outcome::new(Kind::Ok, "入れた")]
        ));
        assert!(changed_unless_same(&same, &[ok.clone().note("n")]));
        assert!(changed_unless_same(&same, &[ok.clone(), ok.clone()]));
        assert!(
            changed_unless_same(&[], &[]),
            "check の行が無ければ変えたとみる"
        );

        assert_eq!(
            skip_if_checked(&[Outcome::new(Kind::Failed, "f")]),
            ApplyDecision::Skip
        );
        assert_eq!(skip_if_checked(&[]), ApplyDecision::Run);
    }

    /// 手順ごとの「変えたか」(`apply_changed`): ps1・ensure・bootstrap は、apply の行が check と同じなら変えていない (書くときは行が変わる)。
    /// ほかの手順は既定で、記録の更新だけなら変えていない、ほか (行が同じでも) は変えたとみる
    #[test]
    fn apply_changed_contracts() {
        let steps = all();
        let step_of = |id: &str| -> &dyn Step {
            steps
                .iter()
                .find(|s| s.info().id == id)
                .unwrap_or_else(|| panic!("missing step {id}"))
                .as_ref()
        };
        let unreadable = [Outcome::new(Kind::Failed, "確かめられなかった")];
        let acted = [Outcome::new(Kind::Ok, "入れた")];
        for id in [
            "winget",
            "openssh",
            "sshd",
            "mise",
            "codex",
            "7zip",
            "power",
            "tailscale-unattended",
            "bootstrap",
        ] {
            let s = step_of(id);
            assert!(!s.apply_changed(&unreadable, &unreadable), "{id}");
            assert!(s.apply_changed(&unreadable, &acted), "{id}");
        }
        let ok = [Outcome::new(Kind::Ok, "ok")];
        let record_only = [Outcome::new(Kind::Ok, "ok"), record_update_outcome()];
        for id in [
            "files",
            "claude-files",
            "claude-skills",
            "pjp-tools",
            "t3-hub",
            "mise-tools",
            "claude-mq-trust",
        ] {
            let s = step_of(id);
            assert!(
                s.apply_changed(&ok, &ok),
                "{id}: 行が同じでも、既定は変えたとみる"
            );
            assert!(!s.apply_changed(&record_only, &ok), "{id}: 記録の更新だけ");
        }
    }

    /// どの手順も 2 フェーズ apply の判定 (`apply_decision`) を書く。既定 (Run) に黙って頼る手順を足すと、定常の apply でも毎回 Phase 2 で
    /// 流れる (わざと毎回流すなら、書いて Run を返す)。src/steps の試験でない所 (中に書いた `mod tests { … }` より前。試験だけのファイル
    /// `tests.rs` は読まない) の `impl Step for` の数だけ、`&self` を取る `fn apply_decision` がある。module のディレクトリの手順
    /// (`pin_updates/mod.rs` など。頭の `mod tests;` で試験を外に置く) も数えていることを見る
    #[test]
    fn every_step_spells_out_its_apply_decision() {
        fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    rs_files(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        rs_files(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join("steps"),
            &mut files,
        );
        let mut impls = 0;
        let mut counted = Vec::new();
        for f in &files {
            if f.file_name().is_some_and(|n| n == "tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(f).unwrap().replace("\r\n", "\n");
            // 中に書いた試験の module から後ろを外す (頭の `mod tests;` は外に置いた試験の宣言なので、そこで切らない)
            let code = text
                .find("\n#[cfg(test)]\nmod tests {")
                .map_or(text.as_str(), |i| &text[..i]);
            // コメントの行 (`impl Step for` の書き方を説明する文など) は数えない
            let squeezed: String = code
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .flat_map(|l| l.chars().filter(|c| !c.is_whitespace()))
                .collect();
            let steps = squeezed.matches("implStepfor").count();
            let decisions = squeezed.matches("fnapply_decision(&self").count();
            assert!(
                decisions >= steps,
                "{}: impl Step for が {steps} つあるのに、apply_decision は {decisions} つ",
                f.display()
            );
            impls += steps;
            if steps > 0 {
                let rel = f
                    .strip_prefix(
                        Path::new(env!("CARGO_MANIFEST_DIR"))
                            .join("src")
                            .join("steps"),
                    )
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                counted.push(rel);
            }
        }
        assert!(impls > 0, "src/steps の impl Step for を数えられない");
        for want in [
            "t3_hub.rs",
            "mise_tools.rs",
            "ps1.rs",
            "pin_updates/mod.rs",
            "fancyzones/mod.rs",
            "google_ime/mod.rs",
            "orca_agent_models/mod.rs",
            "orca_update_delay/mod.rs",
            "cc_pages.rs",
            "superpowers_skills.rs",
        ] {
            assert!(
                counted.iter().any(|c| c == want),
                "{want} の impl Step for を数えていない: {counted:?}"
            );
        }
    }

    /// 全 `Ps1Step` (winget 自身を除く)・`EnsureStep` で、`winget_needs()` が非空なら
    /// 必ず `apply_after_steps()` に `"winget"` を含むことを検証し、新手順追加時の漏れを防ぐ
    #[test]
    fn ps1_and_ensure_winget_needs_match_apply_after_steps() {
        for spec in ps1::SPECS {
            let step = ps1::Ps1Step(spec);
            let needs = step.winget_needs();
            if spec.id != "winget" && (needs.any_cache() || needs.direct_winget) {
                assert!(
                    step.apply_after_steps().contains(&"winget"),
                    "Ps1Step '{}' は winget_needs={needs:?} だが apply_after_steps に \"winget\" が無い",
                    spec.id
                );
            }
        }
        for spec in ensure::SPECS {
            let step = ensure::EnsureStep(spec);
            let needs = step.winget_needs();
            if needs.any_cache() || needs.direct_winget {
                assert!(
                    step.apply_after_steps().contains(&"winget"),
                    "EnsureStep '{}' は winget_needs={needs:?} だが apply_after_steps に \"winget\" が無い",
                    spec.id
                );
            }
        }
    }
}
