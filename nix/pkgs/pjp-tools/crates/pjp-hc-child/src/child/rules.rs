//! ハブ PC 上のローカルルール (`~/.config/pjp/hub.toml` の `[child]`・`[handoff]` と `~/.config/pjp/child-rules.md`)。
//!
//! - `hub.toml`: トップレベルは [`hub_config::TOP_KEYS`] のみ許可。`[child]` と `[child.claude]` / `[child.agy]` /
//!   `[child.codex]` で子エージェントの CLI・effort (既定と `max_effort` 上限キャップ)・model・account の構造化ルールを定義し、
//!   `[handoff]` と `[handoff.<cli>]` でハブの handoff 起動の既定を定義する。`[levels.<レベル>]` は、性能レベルの対応表 ([`AgentLevels`]) を
//!   この PC だけ上書きする
//! - `child-rules.md`: 自然言語の運用ルール。HTML コメント (`<!-- ... -->`) と前後空白を除いた本文が非空のときのみ有効とみなし、
//!   `<state_dir>/rules-seen/<scope>.sha256` で鮮度ガードを行う
//! - `pjp child rules [--path] [--init] [--ticket <TKT-n>]`: 2 ファイルの要約・全文確認と、無いファイルの作成 (hc・Orca 共通)
//! - `pjp child rules sync …`: dotfiles の既定の `child-rules.md` を配る ([`super::sync`])

use std::io::Write;
use std::path::{Path, PathBuf};

use pjp_core::agent_level::{AgentLevel, AgentLevels};
use pjp_core::hub_config::{self, HubCli};
use pjp_core::text::{has_effective_markdown, sha256_hex, write_atomic};
use pjp_core::{Error, Result, exit};

use super::sync;
use super::{Cli, help, read_text_file};
use crate::args::{self, Spec};
use crate::hc::{Hc, Runner, label_of};
use crate::ledger::sanitize_key;

/// ハブの構造化設定ファイル名 (`$XDG_CONFIG_HOME/pjp/hub.toml`)。
pub const HUB_TOML: &str = "hub.toml";
/// 自然言語のローカルルールファイル名 (`$XDG_CONFIG_HOME/pjp/child-rules.md`)。
pub const CHILD_RULES_MD: &str = "child-rules.md";

/// 受ける effort (強さ順: `low < medium < high < xhigh < max`)。
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// `[child]` に書ける鍵。
const CHILD_KEYS: [&str; 7] = [
    "default_cli",
    "default_effort",
    "max_effort",
    "default_account",
    "claude",
    "agy",
    "codex",
];

/// `[child.<cli>]` に書ける鍵。
const CLI_CHILD_KEYS: [&str; 3] = ["default_effort", "max_effort", "model"];

/// `pjp child rules --init` が書く `hub.toml` の雛形 (既存ファイルは上書きしない)。
const HUB_TOML_TEMPLATE: &str = r#"# ハブ PC ローカルの子エージェント起動設定 (git 管理外)
# 編集後、次の pjp child new / restart から即座に効きます。

# default_machine = "auto"

# [auto]
# order = ["ssh", "wsl"]
# exclude = []
# last = []
# min_free_cores = 1
# min_free_mem_gib = 4
# min_free_disk_percent = 10

# [child]
# default_cli = "inherit"       # inherit | claude | agy | codex
# default_effort = "high"       # low | medium | high | xhigh | max
# max_effort = "max"            # 明示 --effort にも効く上限キャップ (--no-effort-cap で外せる)
# default_account = "inherit"   # inherit | default | <アカウント名> (claude のみ。他 CLI では無視)

# [child.claude]
# default_effort = "high"
# max_effort = "max"
# model = "claude-opus-5-6"

# [child.agy]
# default_effort = "high"
# max_effort = "xhigh"
# model = ""

# [child.codex]
# default_effort = "medium"
# max_effort = "xhigh"
# model = ""

# 性能レベルの対応表 (pjp agent level) を、この PC だけ替える。--level と pjp mq の level に効く (child-rules.md の表は直しても効かない)。
# 替えるマスだけを、model と effort の両方で書く (L1〜L4 × claude・agy・codex)

# [levels.L3]
# claude = { model = "claude-opus-5-6", effort = "xhigh" }

# [handoff]
# mode = "auto"                 # auto (--yes で即起動) | selector (agent-selector TUI を開いて待機)
# default_cli = "inherit"       # inherit | claude | agy | codex
# default_account = "inherit"   # inherit | default | <アカウント名> (claude のみ)
# permission = "skip"           # skip | auto | default | accept-edits | plan | workspace-write | read-only
# effort = "high"               # none | low | medium | high | xhigh | max | ultra
# model = "none"                # none | <モデル名>

# [handoff.claude]
# effort = "high"
# model = "claude-opus-5-6"
# permission = "skip"

# [handoff.agy]
# effort = "none"
# model = "gemini-4-neon-high"
# permission = "skip"

# [handoff.codex]
# effort = "high"
# model = "gpt-6.3-astra"
# permission = "skip"
"#;

/// `[child].default_account` の値。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AccountDefault {
    /// 親の `CLAUDE_CONFIG_DIR` を引き継ぐ (既定)。
    #[default]
    Inherit,
    /// 素の `claude` (`~/.claude`)。
    Default,
    /// `claude-<名前>`。
    Named(String),
}

impl AccountDefault {
    fn summary_value(&self) -> Option<String> {
        match self {
            Self::Inherit => None,
            Self::Default => Some("default".to_owned()),
            Self::Named(n) => Some(n.clone()),
        }
    }
}

/// CLI 別の `[child.<cli>]` 設定。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliChildRules {
    pub default_effort: Option<String>,
    pub max_effort: Option<String>,
    pub model: Option<String>,
}

impl CliChildRules {
    pub fn is_empty(&self) -> bool {
        self.default_effort.is_none() && self.max_effort.is_none() && self.model.is_none()
    }
}

/// `hub.toml` の、エージェントの起動に効く設定 (`[child]` と、`[levels]` を重ねた対応表)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildRules {
    /// `None` は `"inherit"` または未設定 (親端末引き継ぎ)。
    pub default_cli: Option<Cli>,
    pub default_effort: Option<String>,
    pub max_effort: Option<String>,
    pub default_account: AccountDefault,
    pub claude: CliChildRules,
    pub agy: CliChildRules,
    pub codex: CliChildRules,
    /// 効いている、性能レベルの対応表。
    pub levels: AgentLevels,
}

impl ChildRules {
    pub fn for_cli(&self, cli: Cli) -> &CliChildRules {
        match cli {
            Cli::Claude => &self.claude,
            Cli::Agy => &self.agy,
            Cli::Codex => &self.codex,
        }
    }

    /// 希望 effort の既定値と由来 (`[child.<cli>].default_effort` > `[child].default_effort`)。
    pub fn default_effort_for(&self, cli: Cli) -> Option<(&str, String)> {
        if let Some(e) = self.for_cli(cli).default_effort.as_deref() {
            return Some((
                e,
                format!("hub.toml の [child.{}].default_effort", cli.name()),
            ));
        }
        self.default_effort
            .as_deref()
            .map(|e| (e, "hub.toml の [child].default_effort".to_owned()))
    }

    /// 上限 effort (`max_effort`) と由来 (`[child.<cli>].max_effort` > `[child].max_effort`)。
    pub fn max_effort_for(&self, cli: Cli) -> Option<(&str, String)> {
        if let Some(e) = self.for_cli(cli).max_effort.as_deref() {
            return Some((e, format!("hub.toml の [child.{}].max_effort", cli.name())));
        }
        self.max_effort
            .as_deref()
            .map(|e| (e, "hub.toml の [child].max_effort".to_owned()))
    }

    /// model と由来 (`[child.<cli>].model`)。
    pub fn model_for(&self, cli: Cli) -> Option<(&str, String)> {
        self.for_cli(cli)
            .model
            .as_deref()
            .map(|m| (m, format!("hub.toml の [child.{}].model", cli.name())))
    }

    /// 対応表に上書きがあれば、効いている表 (先頭は見出し)。無ければ空で、`child-rules.md` の表がそのまま効いている。
    pub fn level_lines(&self) -> Vec<String> {
        if self.levels.overrides().is_empty() {
            return Vec::new();
        }
        let heading = "[levels]: 対応表を上書きしている。--level と pjp mq の level には、child-rules.md の表でなく次が効く";
        let rows = self.levels.lines(&AgentLevel::ALL, &HubCli::ALL);
        std::iter::once(heading.to_owned())
            .chain(rows.iter().map(|l| format!("  {l}")))
            .collect()
    }

    /// `[child]` 設定の複数行要約 (空なら空 Vec)。
    pub fn summary_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(cli) = self.default_cli {
            lines.push(format!("default_cli = \"{}\"", cli.name()));
        }
        if let Some(e) = &self.default_effort {
            lines.push(format!("default_effort = \"{e}\""));
        }
        if let Some(e) = &self.max_effort {
            lines.push(format!("max_effort = \"{e}\""));
        }
        if let Some(acc) = self.default_account.summary_value() {
            lines.push(format!("default_account = \"{acc}\""));
        }
        for (name, sub) in [
            ("claude", &self.claude),
            ("agy", &self.agy),
            ("codex", &self.codex),
        ] {
            if sub.is_empty() {
                continue;
            }
            let mut parts = Vec::new();
            if let Some(e) = &sub.default_effort {
                parts.push(format!("default_effort = \"{e}\""));
            }
            if let Some(e) = &sub.max_effort {
                parts.push(format!("max_effort = \"{e}\""));
            }
            if let Some(m) = &sub.model {
                parts.push(format!("model = \"{m}\""));
            }
            lines.push(format!("[child.{name}] {}", parts.join("・")));
        }
        lines
    }
}

/// effort の強さ順 (0 = low .. 4 = max)。
pub fn effort_rank(effort: &str) -> Option<usize> {
    EFFORTS.iter().position(|&e| e == effort)
}

/// effort が受け付ける値か確かめる。
pub fn validate_effort<'a>(v: &'a str, where_: &str) -> Result<&'a str> {
    if effort_rank(v).is_some() {
        Ok(v)
    } else {
        Err(Error::config(format!(
            "{where_} は {} のどれかにする ({v} は受けない)",
            EFFORTS.join("・")
        )))
    }
}

/// `desired` を `cap` で上限キャップする。丸めたときは `(cap, true)`、そのままなら `(desired, false)`。
pub fn cap_effort<'a>(desired: &'a str, cap: &'a str) -> (&'a str, bool) {
    match (effort_rank(desired), effort_rank(cap)) {
        (Some(d), Some(c)) if d > c => (cap, true),
        _ => (desired, false),
    }
}

/// model ID を検証する (非空・先頭の `-`・制御文字・空白を禁止)。
pub fn validate_model<'a>(v: &'a str, where_: &str) -> Result<&'a str> {
    if v.trim().is_empty() {
        return Err(Error::config(format!("{where_} は空にできません")));
    }
    if v.starts_with('-') {
        return Err(Error::config(format!(
            "{where_} に - で始まる名前は使えません ({v})"
        )));
    }
    if v.chars().any(char::is_control) {
        return Err(Error::config(format!(
            "{where_} に改行などの制御文字を入れない"
        )));
    }
    if v.chars().any(char::is_whitespace) {
        return Err(Error::config(format!("{where_} に空白を入れない")));
    }
    Ok(v)
}

/// hub.toml の値を、止まるときの文に出す形に (toml の crate は display の feature を入れていない)。
pub(super) fn toml_text(v: &toml::Value) -> String {
    hub_config::toml_text(v)
}

/// `hub.toml` を読み込み、トップレベルのキーを検証する。無ければ `Ok(None)`。
pub fn read_hub_table(path: &Path) -> Result<Option<toml::Table>> {
    hub_config::read_hub_table(path)
}

/// `hub.toml` の `[child]` と `[levels]` を検証して読む (無ければ空の [`ChildRules`])。
pub fn parse_child_rules(table: Option<&toml::Table>, path: &Path) -> Result<ChildRules> {
    let mut rules = ChildRules {
        levels: AgentLevels::from_hub(table, path)?,
        ..ChildRules::default()
    };
    let Some(section) = table.and_then(|t| t.get("child")) else {
        return Ok(rules);
    };
    let shown = path.display();
    let bad = |what: String| {
        Error::config(format!(
            "{shown} の [child] の{what} (書ける鍵は {}。pjp child --help)",
            CHILD_KEYS.join("・")
        ))
    };
    let Some(section) = section.as_table() else {
        return Err(Error::config(format!(
            "{shown} の child は表 ([child]) にする"
        )));
    };
    if let Some(key) = section.keys().find(|k| !CHILD_KEYS.contains(&k.as_str())) {
        return Err(bad(format!(" {key} は知らない鍵です")));
    }
    if let Some(v) = section.get("default_cli") {
        let s = v.as_str().ok_or_else(|| {
            bad(format!(
                " default_cli は文字列 (inherit・claude・agy・codex) にする ({})",
                toml_text(v)
            ))
        })?;
        rules.default_cli = match s {
            "inherit" => None,
            "claude" => Some(Cli::Claude),
            "agy" => Some(Cli::Agy),
            "codex" => Some(Cli::Codex),
            _ => {
                return Err(bad(format!(
                    " default_cli は inherit・claude・agy・codex のどれかにする ({s})"
                )));
            }
        };
    }
    if let Some(v) = section.get("default_effort") {
        let s = v.as_str().ok_or_else(|| {
            bad(format!(
                " default_effort は文字列 ({}) にする ({})",
                EFFORTS.join("・"),
                toml_text(v)
            ))
        })?;
        validate_effort(s, &format!("{shown} の [child].default_effort"))?;
        rules.default_effort = Some(s.to_owned());
    }
    if let Some(v) = section.get("max_effort") {
        let s = v.as_str().ok_or_else(|| {
            bad(format!(
                " max_effort は文字列 ({}) にする ({})",
                EFFORTS.join("・"),
                toml_text(v)
            ))
        })?;
        validate_effort(s, &format!("{shown} の [child].max_effort"))?;
        rules.max_effort = Some(s.to_owned());
    }
    if let Some(v) = section.get("default_account") {
        let s = v.as_str().ok_or_else(|| {
            bad(format!(
                " default_account は文字列 (inherit・default・アカウント名) にする ({})",
                toml_text(v)
            ))
        })?;
        rules.default_account = match s {
            "inherit" => AccountDefault::Inherit,
            "default" => AccountDefault::Default,
            _ => {
                if let Some(rest) = s
                    .strip_prefix("claude-")
                    .filter(|r| hub_config::account_name_ok(r))
                {
                    return Err(Error::config(format!(
                        "{shown} の [child].default_account には claude- を除いた名前を書く (\"{rest}\")"
                    )));
                }
                if !hub_config::account_name_ok(s) {
                    return Err(bad(" default_account は inherit・default か有効なアカウント名 (a-z・0-9・-・_ で 32 字まで。account・selector は不可) にする (書いてある字は出さない)".to_owned()));
                }
                AccountDefault::Named(s.to_owned())
            }
        };
    }
    for (name, slot) in [
        ("claude", &mut rules.claude),
        ("agy", &mut rules.agy),
        ("codex", &mut rules.codex),
    ] {
        if let Some(v) = section.get(name) {
            *slot = parse_cli_child_rules(v, path, name)?;
        }
    }
    Ok(rules)
}

fn parse_cli_child_rules(v: &toml::Value, path: &Path, cli: &str) -> Result<CliChildRules> {
    let shown = path.display();
    let bad = |what: String| {
        Error::config(format!(
            "{shown} の [child.{cli}] の{what} (書ける鍵は {}。pjp child --help)",
            CLI_CHILD_KEYS.join("・")
        ))
    };
    let Some(t) = v.as_table() else {
        return Err(Error::config(format!(
            "{shown} の child.{cli} は表 ([child.{cli}]) にする"
        )));
    };
    if let Some(key) = t.keys().find(|k| !CLI_CHILD_KEYS.contains(&k.as_str())) {
        return Err(bad(format!(" {key} は知らない鍵です")));
    }
    let mut out = CliChildRules::default();
    if let Some(val) = t.get("default_effort") {
        let s = val.as_str().ok_or_else(|| {
            bad(format!(
                " default_effort は文字列 ({}) にする ({})",
                EFFORTS.join("・"),
                toml_text(val)
            ))
        })?;
        validate_effort(s, &format!("{shown} の [child.{cli}].default_effort"))?;
        out.default_effort = Some(s.to_owned());
    }
    if let Some(val) = t.get("max_effort") {
        let s = val.as_str().ok_or_else(|| {
            bad(format!(
                " max_effort は文字列 ({}) にする ({})",
                EFFORTS.join("・"),
                toml_text(val)
            ))
        })?;
        validate_effort(s, &format!("{shown} の [child.{cli}].max_effort"))?;
        out.max_effort = Some(s.to_owned());
    }
    if let Some(val) = t.get("model") {
        let s = val
            .as_str()
            .ok_or_else(|| bad(format!(" model は文字列にする ({})", toml_text(val))))?;
        validate_model(s, &format!("{shown} の [child.{cli}].model"))?;
        out.model = Some(s.to_owned());
    }
    Ok(out)
}

/// `hub.toml` の `[child]` と `[levels]` を読む (`[handoff]` がある場合はその構文も検証する)。ファイルが無ければ空の [`ChildRules`]。
pub fn load_hub_child(r: &dyn Runner) -> Result<(PathBuf, Option<toml::Table>, ChildRules)> {
    let path = r.config_dir()?.join(HUB_TOML);
    let table = read_hub_table(&path)?;
    let rules = parse_child_rules(table.as_ref(), &path)?;
    let _ = hub_config::parse_handoff_rules(table.as_ref(), &path)?;
    Ok((path, table, rules))
}

/// `child-rules.md` の読込結果。
#[derive(Debug, Clone)]
pub(crate) struct RulesFile {
    pub(crate) path: PathBuf,
    pub(crate) exists: bool,
    pub(crate) text: String,
    pub(crate) lines: usize,
    pub(crate) sha256: String,
    /// HTML コメントと前後空白を除いた本文が非空か。
    pub(crate) effective: bool,
}

impl RulesFile {
    /// SHA-256 の先頭 8 桁。
    pub(crate) fn short_hash(&self) -> &str {
        &self.sha256[..8.min(self.sha256.len())]
    }
}

/// `child-rules.md` を読む (無ければ `exists: false`)。
pub(crate) fn load_rules_file(r: &dyn Runner) -> Result<RulesFile> {
    let path = r.config_dir()?.join(CHILD_RULES_MD);
    if !path.exists() {
        return Ok(RulesFile {
            path,
            exists: false,
            text: String::new(),
            lines: 0,
            sha256: String::new(),
            effective: false,
        });
    }
    let text = read_text_file(&path.to_string_lossy())?;
    let lines = text.lines().count();
    let sha256 = sha256_hex(text.as_bytes());
    let effective = has_effective_markdown(&text);
    Ok(RulesFile {
        path,
        exists: true,
        text,
        lines,
        sha256,
        effective,
    })
}

/// スコープ文字列をファイル名安全なキーにする。80 文字を超える長いキーは先頭 32 文字 + `-` + SHA-256 先頭 16 桁に縮める。
pub(crate) fn scope_key(raw: &str) -> String {
    let clean = sanitize_key(raw.trim());
    if clean.is_empty() || clean.chars().all(|c| c == '.') {
        return "default".to_owned();
    }
    if clean.len() <= 80 {
        clean
    } else {
        let hash = sha256_hex(raw.as_bytes());
        format!("{}-{}", &clean[..32], &hash[..16])
    }
}

/// 確認済みハッシュの保存先 (`<state_dir>/rules-seen/<scope>.sha256`)。
pub(crate) fn seen_path(r: &dyn Runner, scope: &str) -> Result<PathBuf> {
    Ok(r.state_dir()?
        .join("rules-seen")
        .join(format!("{}.sha256", scope_key(scope))))
}

/// 確認済みハッシュを記録する。
pub(crate) fn record_seen(r: &dyn Runner, scope: &str, sha256: &str) -> Result<()> {
    let path = seen_path(r, scope)?;
    write_atomic(&path, &format!("{sha256}\n"))
}

/// 記録済みのハッシュを読む (無ければ None)。
fn read_seen(r: &dyn Runner, scope: &str) -> Result<Option<String>> {
    let path = seen_path(r, scope)?;
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(Some(s.trim().to_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(format!("{} を読めません", path.display()), &e)),
    }
}

/// スコープ文字列を決定する (`--ticket` → 親チケット → `HC_TERMINAL_ID` → `ORCA_WORKTREE_ID` → `"default"`)。
pub(crate) fn resolve_scope(r: &dyn Runner, ticket: Option<&str>) -> String {
    if let Some(t) = ticket.filter(|s| !s.trim().is_empty()) {
        return scope_key(t);
    }
    if let Some(id) = r.env("HC_TERMINAL_ID") {
        return scope_key(&id);
    }
    if let Some(id) = r.env("ORCA_WORKTREE_ID") {
        return scope_key(&id);
    }
    "default".to_owned()
}

/// `pjp child rules` 実行時のスコープ決定 (hc / Orca の親チケットもベストエフォートで引く)。
fn resolve_scope_for_rules_cmd(r: &dyn Runner, explicit_ticket: Option<&str>) -> String {
    if let Some(t) = explicit_ticket.filter(|s| !s.trim().is_empty()) {
        return scope_key(t);
    }
    if let Some(id) = r.env("HC_TERMINAL_ID") {
        if r.which("hc").is_some() {
            let hc = Hc::new(r);
            if let Ok(Some(term)) = hc.get(&id)
                && let Some(t) = label_of(&term, "pjp.ticket")
            {
                return scope_key(t);
            }
        }
        return scope_key(&id);
    }
    if let Some(wt) = r.env("ORCA_WORKTREE_ID") {
        if let Ok(orca) = crate::orca::Orca::new(r)
            && let Ok(cur) = orca.current()
            && let Some(t) = crate::orca::text(&cur, "displayName").and_then(crate::mark::ticket_of)
        {
            return scope_key(t);
        }
        return scope_key(&wt);
    }
    "default".to_owned()
}

/// `pjp child new` の本実行開始時の鮮度ガード。
///
/// `child-rules.md` に有効な本文があり、かつ記録済み SHA-256 と一致しない (未確認または更新された) 場合、
/// 最新 SHA-256 を確認済みとして記録したうえで、最新 `child-rules.md` 全文と `hub.toml` `[child]` 要約を含む
/// 失敗 (`Error::failure`, 終了コード 1) を返す。
pub(crate) fn check_freshness(
    r: &dyn Runner,
    scope: &str,
    child_rules: &ChildRules,
    hub_path: &Path,
) -> Result<()> {
    let file = load_rules_file(r)?;
    if !file.effective {
        return Ok(());
    }
    if read_seen(r, scope)?.as_deref() == Some(file.sha256.as_str()) {
        return Ok(());
    }
    // 次回の打ち直しで通るよう、ここで最新ハッシュを確認済みとして記録する
    record_seen(r, scope, &file.sha256)?;
    let mut msg = format!(
        "child-rules.md が未確認または更新されています (sha256: {}・{} 行)。\
         最新ルールを確認して方針・引数を見直し、そのまま pjp child new を打ち直してください \
         (この版を確認済みとして記録しました)\n",
        file.short_hash(),
        file.lines
    );
    let summary = child_rules.summary_lines();
    if !summary.is_empty() {
        msg.push_str(&format!("\nhub.toml [child] ({}):\n", hub_path.display()));
        for l in &summary {
            msg.push_str(&format!("  {l}\n"));
        }
    }
    let levels = child_rules.level_lines();
    if !levels.is_empty() {
        msg.push_str(&format!("\nhub.toml {}\n", levels.join("\n")));
    }
    msg.push_str(&format!(
        "\nchild-rules.md ({}):\n---\n{}",
        file.path.display(),
        file.text
    ));
    if !file.text.ends_with('\n') {
        msg.push('\n');
    }
    msg.push_str("---");
    Err(Error::failure(msg))
}

/// `--dry-run` 出力の末尾に有効な `child-rules.md` (と、その表を上書きしていれば効いている対応表) を併記し、確認済みハッシュを記録する。
pub(crate) fn write_dry_run_rules(
    r: &dyn Runner,
    scope: &str,
    child_rules: &ChildRules,
    out: &mut dyn Write,
) -> Result<()> {
    let file = load_rules_file(r)?;
    if !file.effective {
        return Ok(());
    }
    record_seen(r, scope, &file.sha256)?;
    for l in child_rules.level_lines() {
        let _ = writeln!(out, "  hub.toml {l}");
    }
    let _ = writeln!(
        out,
        "  child-rules.md: {} (sha256: {}・{} 行)",
        file.path.display(),
        file.short_hash(),
        file.lines
    );
    let _ = writeln!(out, "  ---");
    for line in file.text.lines() {
        let _ = writeln!(out, "  {line}");
    }
    let _ = writeln!(out, "  ---");
    Ok(())
}

/// `pjp child rules [--path] [--init] [--ticket <TKT-n>]` と `pjp child rules sync …`。
pub fn cmd(
    r: &dyn Runner,
    args: &[String],
    out: &mut dyn Write,
    _err: &mut dyn Write,
) -> Result<u8> {
    if let Some((first, rest)) = args.split_first()
        && first == "sync"
    {
        return sync::cmd(r, rest, out);
    }
    let spec = Spec {
        flags: &["--path", "--init"],
        values: &["--ticket"],
    };
    let p = args::parse(args, &spec)?;
    if help(&p, out) {
        return Ok(exit::OK);
    }
    if !p.positionals.is_empty() {
        return Err(Error::config(format!(
            "余分な引数です: {}",
            p.positionals.join(" ")
        )));
    }
    let show_path = p.flag("--path");
    let do_init = p.flag("--init");
    if show_path && do_init {
        return Err(Error::config("--path と --init はどちらか 1 つにする"));
    }
    let cfg_dir = r.config_dir()?;
    let hub_path = cfg_dir.join(HUB_TOML);
    let md_path = cfg_dir.join(CHILD_RULES_MD);

    if show_path {
        let _ = writeln!(out, "hub.toml: {}", hub_path.display());
        let _ = writeln!(out, "child-rules.md: {}", md_path.display());
        return Ok(exit::OK);
    }

    if do_init {
        let created = !hub_path.exists();
        if created {
            write_atomic(&hub_path, HUB_TOML_TEMPLATE)?;
        }
        write_init_line(out, &hub_path, created);
        write_init_line(out, &md_path, sync::install_default(r)?);
        return Ok(exit::OK);
    }

    // 通常実行: hub.toml の要約 + child-rules.md 全文表示 + 有効本文ならハッシュ記録
    let table = read_hub_table(&hub_path)?;
    let child_rules = parse_child_rules(table.as_ref(), &hub_path)?;
    let handoff_rules = hub_config::parse_handoff_rules(table.as_ref(), &hub_path)?;
    let _ = writeln!(out, "hub.toml: {}", hub_path.display());
    match &table {
        None => {
            let _ = writeln!(out, "  (未設定 — ファイルが無い)");
        }
        Some(t) => {
            let machine_summary = summarize_machine_section(t);
            let _ = writeln!(out, "  マシン設定: {machine_summary}");
            let child_lines = child_rules.summary_lines();
            if child_lines.is_empty() {
                let _ = writeln!(out, "  [child]: 未設定");
            } else {
                let _ = writeln!(out, "  [child]:");
                for l in &child_lines {
                    let _ = writeln!(out, "    {l}");
                }
            }
            let handoff_lines = handoff_rules.summary_lines();
            if handoff_lines.is_empty() {
                let _ = writeln!(out, "  [handoff]: 未設定");
            } else {
                let _ = writeln!(out, "  [handoff]:");
                for l in &handoff_lines {
                    let _ = writeln!(out, "    {l}");
                }
            }
            for l in child_rules.level_lines() {
                let _ = writeln!(out, "  {l}");
            }
        }
    }

    let md = load_rules_file(r)?;
    if !md.exists {
        let _ = writeln!(out, "child-rules.md: {}", md.path.display());
        let _ = writeln!(
            out,
            "  (未配置 — ファイルが無い。pjp child rules --init で dotfiles の既定を置ける)"
        );
    } else if !md.effective {
        let _ = writeln!(
            out,
            "child-rules.md: {} (sha256: {}・{} 行・有効な本文なし (コメントのみまたは空))",
            md.path.display(),
            md.short_hash(),
            md.lines
        );
    } else {
        let scope = resolve_scope_for_rules_cmd(r, p.value("--ticket")?);
        record_seen(r, &scope, &md.sha256)?;
        let _ = writeln!(
            out,
            "child-rules.md: {} (sha256: {}・{} 行)",
            md.path.display(),
            md.short_hash(),
            md.lines
        );
        let _ = writeln!(out, "---");
        let _ = write!(out, "{}", md.text);
        if !md.text.ends_with('\n') {
            let _ = writeln!(out);
        }
        let _ = writeln!(out, "---");
    }
    Ok(exit::OK)
}

fn write_init_line(out: &mut dyn Write, path: &Path, created: bool) {
    let what = if created {
        "作成した"
    } else {
        "既存 (上書きしない)"
    };
    let _ = writeln!(out, "{what}: {}", path.display());
}

fn summarize_machine_section(t: &toml::Table) -> String {
    let mut parts = Vec::new();
    if let Some(dm) = t.get("default_machine") {
        parts.push(format!("default_machine = {}", toml_text(dm)));
    }
    if let Some(auto) = t.get("auto").and_then(toml::Value::as_table) {
        let keys: Vec<&str> = auto.keys().map(String::as_str).collect();
        if keys.is_empty() {
            parts.push("[auto] (空)".to_owned());
        } else {
            parts.push(format!("[auto] ({})", keys.join("・")));
        }
    }
    if parts.is_empty() {
        "未設定".to_owned()
    } else {
        parts.join(" / ")
    }
}
