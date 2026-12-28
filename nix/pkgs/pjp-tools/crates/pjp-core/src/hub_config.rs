//! `~/.config/pjp/hub.toml` の共通検証・`[handoff]` スキーマ・親ハブ環境の CLI / アカウント解決。
//!
//! 上位 crate 同士を直接依存させずに、同じ `hub.toml` トップレベル検査と `[handoff]` 規則を共有するための土台。

use std::path::Path;

use crate::paths::{normalize_for_compare, same_path};
use crate::{Error, Result};

/// ハブの構造化設定ファイル名 (`$XDG_CONFIG_HOME/pjp/hub.toml`)。
pub const HUB_TOML: &str = "hub.toml";

/// `hub.toml` のトップレベルで許可する鍵。
pub const TOP_KEYS: [&str; 5] = ["default_machine", "auto", "child", "handoff", "levels"];

/// `[handoff]` に書ける鍵。
pub const HANDOFF_KEYS: [&str; 9] = [
    "mode",
    "default_cli",
    "default_account",
    "permission",
    "effort",
    "model",
    "claude",
    "agy",
    "codex",
];

/// `[handoff.<cli>]` に書ける鍵。
pub const CLI_HANDOFF_KEYS: [&str; 3] = ["effort", "model", "permission"];

/// `handoff` / `agent-selector` が受ける権限指定値。
pub const HANDOFF_PERMISSIONS: [&str; 7] = [
    "skip",
    "auto",
    "default",
    "accept-edits",
    "plan",
    "workspace-write",
    "read-only",
];

/// `handoff` / `agent-selector` が受ける effort 指定値。
pub const HANDOFF_EFFORTS: [&str; 7] = ["none", "low", "medium", "high", "xhigh", "max", "ultra"];

/// 対象エージェント CLI (`claude`・`agy`・`codex`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubCli {
    Claude,
    Agy,
    Codex,
}

impl HubCli {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Agy, Self::Codex];

    pub fn parse(v: &str) -> Option<Self> {
        match v {
            "claude" => Some(Self::Claude),
            "agy" => Some(Self::Agy),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Agy => "agy",
            Self::Codex => "codex",
        }
    }

    /// この CLI が hc に名乗るエージェントの名前 (`hc get` の `status.app`・`hc ls` の `agent`)。
    pub fn app(self) -> &'static str {
        match self {
            Self::Claude => "claude-code",
            Self::Agy => "antigravity",
            Self::Codex => "codex",
        }
    }

    /// `hc get <id> --json` の欄 (`status.app`・`foreground.name`・`foreground.argv[0]`) から親端末の CLI を判定する。
    pub fn detect_from_term_fields(
        status_app: Option<&str>,
        fg_name: Option<&str>,
        fg_argv0: Option<&str>,
    ) -> Self {
        if status_app == Some(Self::Agy.app())
            || fg_name.is_some_and(|n| stem_of(n) == "agy")
            || fg_argv0.is_some_and(|a| stem_of(a) == "agy")
        {
            return Self::Agy;
        }
        if status_app == Some(Self::Codex.app())
            || fg_name.is_some_and(|n| is_codex_stem(&stem_of(n)))
            || fg_argv0.is_some_and(|a| is_codex_stem(&stem_of(a)))
        {
            return Self::Codex;
        }
        Self::Claude
    }
}

fn stem_of(s: &str) -> String {
    let base = s
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(s)
        .to_ascii_lowercase();
    base.strip_suffix(".exe").unwrap_or(&base).to_owned()
}

fn is_codex_stem(stem: &str) -> bool {
    stem == "codex" || stem.starts_with("codex-")
}

/// handoff の起動モード (`auto` = `--yes` で即起動、`selector` = TUI を開いて待機)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffMode {
    Auto,
    Selector,
}

impl HandoffMode {
    pub fn parse(v: &str) -> Option<Self> {
        match v {
            "auto" => Some(Self::Auto),
            "selector" => Some(Self::Selector),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Selector => "selector",
        }
    }
}

/// `[handoff].default_account` の設定値。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum HandoffAccount {
    /// 親の `CLAUDE_CONFIG_DIR` を引き継ぐ (既定)。
    #[default]
    Inherit,
    /// 素の `claude` (`~/.claude`)。
    Default,
    /// `claude-<名前>`。
    Named(String),
}

impl HandoffAccount {
    pub fn summary_value(&self) -> Option<&str> {
        match self {
            Self::Inherit => None,
            Self::Default => Some("default"),
            Self::Named(n) => Some(n.as_str()),
        }
    }
}

/// Claude アカウント名の構文検証 (`[a-z0-9][a-z0-9_-]*`、32 字以内、`default` / `account` / `selector` / `sk-ant-*` 不可)。
pub fn account_name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    let lead_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    lead_ok
        && name.len() <= 32
        && !name.starts_with("sk-ant-")
        && !matches!(name, "default" | "account" | "selector")
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// `--account` または `default_account` の文字列を検証する。
pub fn parse_account_spec(v: &str, allow_inherit: bool, where_: &str) -> Result<HandoffAccount> {
    if v == "inherit" {
        return if allow_inherit {
            Ok(HandoffAccount::Inherit)
        } else {
            Err(Error::config(format!(
                "{where_} に inherit は指定できません (引き継ぐときは省略します)"
            )))
        };
    }
    if v == "default" {
        return Ok(HandoffAccount::Default);
    }
    if let Some(rest) = v.strip_prefix("claude-").filter(|r| account_name_ok(r)) {
        return Err(Error::config(format!(
            "{where_} には claude- を除いた名前を書く (\"{rest}\")"
        )));
    }
    if account_name_ok(v) {
        return Ok(HandoffAccount::Named(v.to_owned()));
    }
    let choices = if allow_inherit {
        "inherit・default"
    } else {
        "default"
    };
    Err(Error::config(format!(
        "{where_} は {choices} か有効なアカウント名 (a-z・0-9・-・_。account・selector は不可) にする ({v})"
    )))
}

fn windows_like(p: &str) -> bool {
    p.contains('\\') || p.as_bytes().get(1) == Some(&b':')
}

/// ハブ環境の `CLAUDE_CONFIG_DIR` から引き継ぐアカウント名を解決する。
///
/// - 空または家の下の `.claude` → `Ok(None)` (既定の素の `claude`)
/// - 家の下の `.claude-<名前>` → `Ok(Some("<名前>"))`
/// - それ以外の不正パス → `Err(Error::config(...))`
pub fn account_from_claude_config_dir(
    dir: Option<&str>,
    homes: &[String],
) -> Result<Option<String>> {
    let Some(dir) = dir.map(str::trim).filter(|d| !d.is_empty()) else {
        return Ok(None);
    };
    let unreadable = || {
        Error::config(format!(
            "ハブの CLAUDE_CONFIG_DIR ({dir}) からアカウントを決められません (家の下の .claude か .claude-<名前> でない。\
             名前は a-z・0-9・-・_ で、default・account・selector は使わない)。--account <名前> か --account default で渡す"
        ))
    };
    let win = windows_like(dir);
    let path = normalize_for_compare(dir, win);
    let (parent, base) = path.rsplit_once('/').ok_or_else(unreadable)?;
    let in_home = parent == "~"
        || homes
            .iter()
            .any(|h| same_path(parent, h, win || windows_like(h)));
    if !in_home {
        return Err(unreadable());
    }
    if base == ".claude" {
        return Ok(None);
    }
    match base.strip_prefix(".claude-").filter(|n| account_name_ok(n)) {
        Some(name) => Ok(Some(name.to_owned())),
        None => Err(unreadable()),
    }
}

/// 権限値 `perm` が未知でないか検証する。
pub fn validate_permission<'a>(perm: &'a str, where_: &str) -> Result<&'a str> {
    if HANDOFF_PERMISSIONS.contains(&perm) {
        Ok(perm)
    } else {
        Err(Error::config(format!(
            "{where_} は {} のどれかにする ({perm} は受けない)",
            HANDOFF_PERMISSIONS.join("・")
        )))
    }
}

/// 権限値 `perm` が `cli` に対応しているか。
pub fn permission_supported_by(perm: &str, cli: HubCli) -> bool {
    matches!(
        (perm, cli),
        ("skip" | "auto" | "default", _)
            | ("accept-edits" | "plan", HubCli::Claude | HubCli::Agy)
            | ("workspace-write" | "read-only", HubCli::Codex)
    )
}

/// effort 値 `effort` が未知でないか検証する。
pub fn validate_handoff_effort<'a>(effort: &'a str, where_: &str) -> Result<&'a str> {
    if HANDOFF_EFFORTS.contains(&effort) {
        Ok(effort)
    } else {
        Err(Error::config(format!(
            "{where_} は {} のどれかにする ({effort} は受けない)",
            HANDOFF_EFFORTS.join("・")
        )))
    }
}

/// effort 値 `effort` が `cli` に対応しているか。
pub fn effort_supported_by(effort: &str, cli: HubCli) -> bool {
    matches!(
        (effort, cli),
        ("none" | "low" | "medium" | "high" | "xhigh", _)
            | ("max", HubCli::Claude | HubCli::Codex)
            | ("ultra", HubCli::Codex)
    )
}

/// `agent-selector --model` に渡せるモデル指定値 (`none` または `model_ok` 相当) を検証する。
pub fn validate_handoff_model<'a>(model: &'a str, where_: &str) -> Result<&'a str> {
    if model == "none" {
        return Ok(model);
    }
    if model.is_empty() {
        return Err(Error::config(format!("{where_} は空にできません")));
    }
    if model.starts_with('-') {
        return Err(Error::config(format!(
            "{where_} に - で始まる名前は使えません ({model})"
        )));
    }
    if model.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::config(format!(
            "{where_} に空白や制御文字は使えません"
        )));
    }
    Ok(model)
}

/// TOML 値を止まるときのエラー文に出す文字列へ変換する。
pub fn toml_text(v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) => format!("\"{s}\""),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Float(f) => f.to_string(),
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Array(a) => format!(
            "[{}]",
            a.iter().map(toml_text).collect::<Vec<_>>().join(", ")
        ),
        other => other.type_str().to_owned(),
    }
}

/// `hub.toml` のトップレベルキーを検証する。
pub fn validate_top_keys(table: &toml::Table, path: &Path) -> Result<()> {
    if let Some(key) = table.keys().find(|k| !TOP_KEYS.contains(&k.as_str())) {
        return Err(Error::config(format!(
            "{} の {key} は知らない鍵です (トップレベルに書ける鍵は {}。pjp child --help)",
            path.display(),
            TOP_KEYS.join("・")
        )));
    }
    Ok(())
}

/// `hub.toml` を読み込み、トップレベルのキー ([`TOP_KEYS`]) を検証する。無ければ `Ok(None)`。
pub fn read_hub_table(path: &Path) -> Result<Option<toml::Table>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(format!("{} を読めません", path.display()), &e)),
    };
    let table: toml::Table = toml::from_str(&text)
        .map_err(|e| Error::config(format!("{} を TOML として読めません: {e}", path.display())))?;
    validate_top_keys(&table, path)?;
    Ok(Some(table))
}

/// CLI 別の `[handoff.<cli>]` 設定。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliHandoffRules {
    pub effort: Option<String>,
    pub model: Option<String>,
    pub permission: Option<String>,
}

impl CliHandoffRules {
    pub fn is_empty(&self) -> bool {
        self.effort.is_none() && self.model.is_none() && self.permission.is_none()
    }
}

/// `hub.toml` の `[handoff]` 設定。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HandoffRules {
    pub mode: Option<HandoffMode>,
    /// `None` は `"inherit"` または未設定 (親端末引き継ぎ)。
    pub default_cli: Option<HubCli>,
    pub default_account: HandoffAccount,
    pub permission: Option<String>,
    pub effort: Option<String>,
    pub model: Option<String>,
    pub claude: CliHandoffRules,
    pub agy: CliHandoffRules,
    pub codex: CliHandoffRules,
}

impl HandoffRules {
    pub fn for_cli(&self, cli: HubCli) -> &CliHandoffRules {
        match cli {
            HubCli::Claude => &self.claude,
            HubCli::Agy => &self.agy,
            HubCli::Codex => &self.codex,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.mode.is_none()
            && self.default_cli.is_none()
            && self.default_account == HandoffAccount::Inherit
            && self.permission.is_none()
            && self.effort.is_none()
            && self.model.is_none()
            && self.claude.is_empty()
            && self.agy.is_empty()
            && self.codex.is_empty()
    }

    /// 設定済みの項目だけを `key = "value"` と `[handoff.<cli>]` 行で並べた複数行要約 (未設定なら空)。
    pub fn summary_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(m) = self.mode {
            lines.push(format!("mode = \"{}\"", m.name()));
        }
        if let Some(cli) = self.default_cli {
            lines.push(format!("default_cli = \"{}\"", cli.name()));
        }
        if let Some(acc) = self.default_account.summary_value() {
            lines.push(format!("default_account = \"{acc}\""));
        }
        if let Some(p) = &self.permission {
            lines.push(format!("permission = \"{p}\""));
        }
        if let Some(e) = &self.effort {
            lines.push(format!("effort = \"{e}\""));
        }
        if let Some(m) = &self.model {
            lines.push(format!("model = \"{m}\""));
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
            if let Some(e) = &sub.effort {
                parts.push(format!("effort = \"{e}\""));
            }
            if let Some(m) = &sub.model {
                parts.push(format!("model = \"{m}\""));
            }
            if let Some(p) = &sub.permission {
                parts.push(format!("permission = \"{p}\""));
            }
            lines.push(format!("[handoff.{name}] {}", parts.join("・")));
        }
        lines
    }

    /// 設定済みの項目を `key=value` と `handoff.<cli>(...)` の `・` 区切りにした 1 行要約 (未設定なら `None`)。
    pub fn inline_summary(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(m) = self.mode {
            parts.push(format!("mode={}", m.name()));
        }
        if let Some(cli) = self.default_cli {
            parts.push(format!("default_cli={}", cli.name()));
        }
        if let Some(acc) = self.default_account.summary_value() {
            parts.push(format!("default_account={acc}"));
        }
        if let Some(p) = &self.permission {
            parts.push(format!("permission={p}"));
        }
        if let Some(e) = &self.effort {
            parts.push(format!("effort={e}"));
        }
        if let Some(m) = &self.model {
            parts.push(format!("model={m}"));
        }
        for (name, sub) in [
            ("claude", &self.claude),
            ("agy", &self.agy),
            ("codex", &self.codex),
        ] {
            if !sub.is_empty() {
                parts.push(format!("[handoff.{name}]"));
            }
        }
        (!parts.is_empty()).then(|| parts.join("・"))
    }
}

/// `hub.toml` の `[handoff]` を厳格に検証して読む (無ければ空の [`HandoffRules`])。
pub fn parse_handoff_rules(table: Option<&toml::Table>, path: &Path) -> Result<HandoffRules> {
    let mut rules = HandoffRules::default();
    let Some(section) = table.and_then(|t| t.get("handoff")) else {
        return Ok(rules);
    };
    let shown = path.display();
    let bad = |what: String| {
        Error::config(format!(
            "{shown} の [handoff] の{what} (書ける鍵は {}。pjp hub --help)",
            HANDOFF_KEYS.join("・")
        ))
    };
    let Some(section) = section.as_table() else {
        return Err(Error::config(format!(
            "{shown} の handoff は表 ([handoff]) にする"
        )));
    };
    if let Some(key) = section.keys().find(|k| !HANDOFF_KEYS.contains(&k.as_str())) {
        return Err(bad(format!(" {key} は知らない鍵です")));
    }

    if let Some(v) = section.get("mode") {
        let s = v.as_str().ok_or_else(|| {
            bad(format!(
                " mode は文字列 (auto・selector) にする ({})",
                toml_text(v)
            ))
        })?;
        let mode = HandoffMode::parse(s)
            .ok_or_else(|| bad(format!(" mode は auto・selector のどちらかにする ({s})")))?;
        rules.mode = Some(mode);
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
            _ => Some(HubCli::parse(s).ok_or_else(|| {
                bad(format!(
                    " default_cli は inherit・claude・agy・codex のどれかにする ({s})"
                ))
            })?),
        };
    }

    if let Some(v) = section.get("default_account") {
        let s = v.as_str().ok_or_else(|| {
            bad(format!(
                " default_account は文字列 (inherit・default・アカウント名) にする ({})",
                toml_text(v)
            ))
        })?;
        rules.default_account =
            parse_account_spec(s, true, &format!("{shown} の [handoff].default_account"))?;
    }

    if let Some(v) = section.get("permission") {
        let s = v.as_str().ok_or_else(|| {
            bad(format!(
                " permission は文字列 ({}) にする ({})",
                HANDOFF_PERMISSIONS.join("・"),
                toml_text(v)
            ))
        })?;
        validate_permission(s, &format!("{shown} の [handoff].permission"))?;
        rules.permission = Some(s.to_owned());
    }

    if let Some(v) = section.get("effort") {
        let s = v.as_str().ok_or_else(|| {
            bad(format!(
                " effort は文字列 ({}) にする ({})",
                HANDOFF_EFFORTS.join("・"),
                toml_text(v)
            ))
        })?;
        validate_handoff_effort(s, &format!("{shown} の [handoff].effort"))?;
        rules.effort = Some(s.to_owned());
    }

    if let Some(v) = section.get("model") {
        let s = v
            .as_str()
            .ok_or_else(|| bad(format!(" model は文字列にする ({})", toml_text(v))))?;
        validate_handoff_model(s, &format!("{shown} の [handoff].model"))?;
        rules.model = Some(s.to_owned());
    }

    for (cli, slot) in [
        (HubCli::Claude, &mut rules.claude),
        (HubCli::Agy, &mut rules.agy),
        (HubCli::Codex, &mut rules.codex),
    ] {
        if let Some(v) = section.get(cli.name()) {
            *slot = parse_cli_handoff_rules(v, path, cli)?;
        }
    }

    Ok(rules)
}

fn parse_cli_handoff_rules(v: &toml::Value, path: &Path, cli: HubCli) -> Result<CliHandoffRules> {
    let shown = path.display();
    let name = cli.name();
    let bad = |what: String| {
        Error::config(format!(
            "{shown} の [handoff.{name}] の{what} (書ける鍵は {}。pjp hub --help)",
            CLI_HANDOFF_KEYS.join("・")
        ))
    };
    let Some(t) = v.as_table() else {
        return Err(Error::config(format!(
            "{shown} の handoff.{name} は表 ([handoff.{name}]) にする"
        )));
    };
    if let Some(key) = t.keys().find(|k| !CLI_HANDOFF_KEYS.contains(&k.as_str())) {
        return Err(bad(format!(" {key} は知らない鍵です")));
    }
    let mut out = CliHandoffRules::default();
    if let Some(val) = t.get("effort") {
        let s = val.as_str().ok_or_else(|| {
            bad(format!(
                " effort は文字列 ({}) にする ({})",
                HANDOFF_EFFORTS.join("・"),
                toml_text(val)
            ))
        })?;
        validate_handoff_effort(s, &format!("{shown} の [handoff.{name}].effort"))?;
        if !effort_supported_by(s, cli) {
            return Err(Error::config(format!(
                "{shown} の [handoff.{name}].effort の {s} は {name} では使えません"
            )));
        }
        out.effort = Some(s.to_owned());
    }
    if let Some(val) = t.get("model") {
        let s = val
            .as_str()
            .ok_or_else(|| bad(format!(" model は文字列にする ({})", toml_text(val))))?;
        validate_handoff_model(s, &format!("{shown} の [handoff.{name}].model"))?;
        out.model = Some(s.to_owned());
    }
    if let Some(val) = t.get("permission") {
        let s = val.as_str().ok_or_else(|| {
            bad(format!(
                " permission は文字列 ({}) にする ({})",
                HANDOFF_PERMISSIONS.join("・"),
                toml_text(val)
            ))
        })?;
        validate_permission(s, &format!("{shown} の [handoff.{name}].permission"))?;
        if !permission_supported_by(s, cli) {
            return Err(Error::config(format!(
                "{shown} の [handoff.{name}].permission の {s} は {name} では使えません"
            )));
        }
        out.permission = Some(s.to_owned());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// hc に名乗る名前から、同じ CLI に戻る (片方だけを変えると、親の端末の CLI や handoff の端末を取り違える)。
    #[test]
    fn the_name_reported_to_hc_leads_back_to_the_same_cli() {
        for (cli, app) in [
            (HubCli::Claude, "claude-code"),
            (HubCli::Agy, "antigravity"),
            (HubCli::Codex, "codex"),
        ] {
            assert_eq!(cli.app(), app);
            assert_eq!(HubCli::detect_from_term_fields(Some(app), None, None), cli);
            assert_eq!(HubCli::parse(cli.name()), Some(cli));
        }
    }
}
