//! `pjp hub handoff-argv`: ハブから新しい集約会話へ切り離す (handoff) ときに起こす `agent-selector` の起動引数を解決し、
//! 標準出力に 1 行の JSON オブジェクトとして出す。
//!
//! 解決優先順位:
//! 1. 明示 CLI 引数 (`--selector` / `--yes`, `--cli`, `--account`, `--permission`, `--effort`, `--model`)
//! 2. `~/.config/pjp/hub.toml` の `[handoff.<解決後cli>]` (`effort`・`model`・`permission`)
//! 3. `~/.config/pjp/hub.toml` の `[handoff]` (`mode`・`default_cli`・`default_account`・`permission`・`effort`・`model`)
//! 4. 親ハブ環境からの引き継ぎ (`HC_TERMINAL_ID` の `hc get` による CLI 判定、`CLAUDE_CONFIG_DIR` によるアカウント判定)
//! 5. 未指定の項目はフラグを出さず `agent-selector` の既定に任せる

use std::path::PathBuf;
use std::time::Duration;

use pjp_core::hub_config::{self, HUB_TOML, HandoffAccount, HandoffMode, HubCli};
use pjp_core::process::{Cmd, Output};
use pjp_core::{Error, Result, exit, herdr, paths};
use serde_json::{Value, json};

/// `hc get` を待つ長さ。
const HC_TIMEOUT: Duration = Duration::from_secs(15);

/// `pjp hub handoff-argv` の明示オプション。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub mode: Option<HandoffMode>,
    pub cli: Option<HubCli>,
    pub account: Option<HandoffAccount>,
    pub permission: Option<String>,
    pub effort: Option<String>,
    pub model: Option<String>,
    pub prompt: Option<String>,
}

/// 解決結果 (JSON 出力に対応)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub mode: HandoffMode,
    pub cli: HubCli,
    pub argv: Vec<String>,
}

impl Resolved {
    /// 標準出力へ出す 1 行の JSON 文字列。
    pub fn to_json_line(&self) -> String {
        let obj = json!({
            "mode": self.mode.name(),
            "cli": self.cli.name(),
            "argv": self.argv,
        });
        serde_json::to_string(&obj).expect("Resolved JSON serialization cannot fail")
    }
}

/// 外の環境とのやりとり (テストは偽物に差し替える)。
pub trait Env {
    fn config_dir(&self) -> Result<PathBuf>;
    fn env(&self, key: &str) -> Option<String>;
    fn which(&self, name: &str) -> Option<PathBuf>;
    fn run(&self, cmd: &Cmd) -> Result<Output>;
}

/// 本物の環境。
pub struct SystemEnv;

impl Env for SystemEnv {
    fn config_dir(&self) -> Result<PathBuf> {
        Ok(paths::xdg_config_home()?.join("pjp"))
    }

    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.is_empty())
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        pjp_core::process::find_in_path(name)
    }

    fn run(&self, cmd: &Cmd) -> Result<Output> {
        cmd.output()
    }
}

/// 実行して 1 行の JSON を標準出力に出す。
pub fn run(opts: &Options) -> Result<u8> {
    let resolved = resolve(opts, &SystemEnv)?;
    println!("{}", resolved.to_json_line());
    Ok(exit::OK)
}

/// 優先順位に従って `mode`・`cli`・`argv` を解決する。
pub fn resolve(opts: &Options, env: &dyn Env) -> Result<Resolved> {
    let hub_path = env.config_dir()?.join(HUB_TOML);
    let table = hub_config::read_hub_table(&hub_path)?;
    let rules = hub_config::parse_handoff_rules(table.as_ref(), &hub_path)?;

    let mode = opts.mode.or(rules.mode).unwrap_or(HandoffMode::Auto);
    let cli = opts
        .cli
        .or(rules.default_cli)
        .unwrap_or_else(|| detect_parent_cli(env));

    let account_arg: Option<String> = if cli != HubCli::Claude {
        if opts.account.is_some() {
            return Err(Error::config(format!(
                "--account は --cli claude のときだけ使えます (解決された CLI は {})",
                cli.name()
            )));
        }
        None
    } else if let Some(acc) = &opts.account {
        match acc {
            HandoffAccount::Default => Some("default".to_owned()),
            HandoffAccount::Named(n) => Some(n.clone()),
            HandoffAccount::Inherit => None,
        }
    } else {
        match &rules.default_account {
            HandoffAccount::Default => Some("default".to_owned()),
            HandoffAccount::Named(n) => Some(n.clone()),
            HandoffAccount::Inherit => {
                let homes: Vec<String> = ["USERPROFILE", "HOME"]
                    .iter()
                    .filter_map(|k| env.env(k))
                    .collect();
                hub_config::account_from_claude_config_dir(
                    env.env("CLAUDE_CONFIG_DIR").as_deref(),
                    &homes,
                )?
            }
        }
    };

    let cli_rules = rules.for_cli(cli);

    let perm_with_src = opts
        .permission
        .as_deref()
        .map(|v| (v, "--permission".to_owned()))
        .or_else(|| {
            cli_rules.permission.as_deref().map(|v| {
                (
                    v,
                    format!(
                        "{} の [handoff.{}].permission",
                        hub_path.display(),
                        cli.name()
                    ),
                )
            })
        })
        .or_else(|| {
            rules
                .permission
                .as_deref()
                .map(|v| (v, format!("{} の [handoff].permission", hub_path.display())))
        });
    if let Some((perm, src)) = &perm_with_src
        && !hub_config::permission_supported_by(perm, cli)
    {
        return Err(Error::config(format!(
            "{src} の {perm} は {} では使えません",
            cli.name()
        )));
    }

    let eff_with_src = opts
        .effort
        .as_deref()
        .map(|v| (v, "--effort".to_owned()))
        .or_else(|| {
            cli_rules.effort.as_deref().map(|v| {
                (
                    v,
                    format!("{} の [handoff.{}].effort", hub_path.display(), cli.name()),
                )
            })
        })
        .or_else(|| {
            rules
                .effort
                .as_deref()
                .map(|v| (v, format!("{} の [handoff].effort", hub_path.display())))
        });
    if let Some((eff, src)) = &eff_with_src
        && !hub_config::effort_supported_by(eff, cli)
    {
        return Err(Error::config(format!(
            "{src} の {eff} は {} では使えません",
            cli.name()
        )));
    }

    let model = opts
        .model
        .as_deref()
        .or(cli_rules.model.as_deref())
        .or(rules.model.as_deref());

    let mut argv = vec!["agent-selector".to_owned()];
    match mode {
        HandoffMode::Auto => argv.push("--yes".to_owned()),
        HandoffMode::Selector => {
            argv.push("--default-agent".to_owned());
            argv.push(cli.name().to_owned());
        }
    }
    if let Some(acc) = account_arg {
        argv.extend(["--account".to_owned(), acc]);
    }
    if let Some((perm, _)) = perm_with_src {
        argv.extend(["--permission".to_owned(), perm.to_owned()]);
    }
    if let Some((eff, _)) = eff_with_src {
        argv.extend(["--effort".to_owned(), eff.to_owned()]);
    }
    if let Some(m) = model {
        argv.extend(["--model".to_owned(), m.to_owned()]);
    }
    if let Some(p) = &opts.prompt {
        argv.extend(["--prompt".to_owned(), p.clone()]);
    }
    if mode == HandoffMode::Auto {
        argv.push(cli.name().to_owned());
    }

    Ok(Resolved { mode, cli, argv })
}

fn detect_parent_cli(env: &dyn Env) -> HubCli {
    let Some(term_id) = env.env("HC_TERMINAL_ID") else {
        return HubCli::Claude;
    };
    let Some(hc) = env.which("hc") else {
        return HubCli::Claude;
    };
    let cmd = herdr::command(&hc)
        .args(["get", term_id.as_str(), "--json"])
        .timeout(HC_TIMEOUT);
    let Ok(out) = env.run(&cmd) else {
        return HubCli::Claude;
    };
    if out.timed_out || !out.success() {
        return HubCli::Claude;
    }
    let Ok(v) = serde_json::from_str::<Value>(&out.stdout) else {
        return HubCli::Claude;
    };
    let status_app = v["status"]["app"].as_str();
    let fg = v.get("foreground").and_then(Value::as_object);
    let fg_name = fg.and_then(|f| f.get("name")).and_then(Value::as_str);
    let fg_argv0 = fg
        .and_then(|f| f.get("argv"))
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str);
    HubCli::detect_from_term_fields(status_app, fg_name, fg_argv0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use pjp_core::exit::CONFIG;

    use super::*;

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "pjp-hub-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct FakeEnv {
        dir: TempDir,
        vars: HashMap<String, String>,
        hc_stdout: Option<String>,
        hc_ok: bool,
    }

    impl FakeEnv {
        fn new() -> Self {
            let dir = TempDir::new("handoff-argv");
            let mut vars = HashMap::new();
            vars.insert("HOME".to_owned(), "/home/u".to_owned());
            Self {
                dir,
                vars,
                hc_stdout: None,
                hc_ok: true,
            }
        }

        fn with_env(mut self, k: &str, v: &str) -> Self {
            self.vars.insert(k.to_owned(), v.to_owned());
            self
        }

        fn with_hc_term(mut self, term_json: Value) -> Self {
            self.vars
                .insert("HC_TERMINAL_ID".to_owned(), "t10".to_owned());
            self.hc_stdout = Some(term_json.to_string());
            self
        }

        fn with_hub_toml(self, body: &str) -> Self {
            let cfg = self.dir.path().join("pjp");
            std::fs::create_dir_all(&cfg).unwrap();
            std::fs::write(cfg.join("hub.toml"), body).unwrap();
            self
        }
    }

    impl Env for FakeEnv {
        fn config_dir(&self) -> Result<PathBuf> {
            Ok(self.dir.path().join("pjp"))
        }

        fn env(&self, key: &str) -> Option<String> {
            self.vars.get(key).cloned().filter(|v| !v.is_empty())
        }

        fn which(&self, name: &str) -> Option<PathBuf> {
            (name == "hc" && self.hc_stdout.is_some()).then(|| PathBuf::from("/bin/hc"))
        }

        fn run(&self, _cmd: &Cmd) -> Result<Output> {
            Ok(Output {
                code: Some(if self.hc_ok { 0 } else { 1 }),
                stdout: self.hc_stdout.clone().unwrap_or_default(),
                stderr: String::new(),
                timed_out: false,
            })
        }
    }

    #[test]
    fn defaults_inherit_parent_cli_and_claude_account() {
        // 1) HC_TERMINAL_ID 無し・CLAUDE_CONFIG_DIR 無し -> auto / claude / --account 省略
        let env = FakeEnv::new();
        let r = resolve(&Options::default(), &env).unwrap();
        assert_eq!(r.mode, HandoffMode::Auto);
        assert_eq!(r.cli, HubCli::Claude);
        assert_eq!(r.argv, ["agent-selector", "--yes", "claude"]);
        assert_eq!(
            r.to_json_line(),
            r#"{"mode":"auto","cli":"claude","argv":["agent-selector","--yes","claude"]}"#
        );

        // 2) 親端末が Antigravity + --prompt
        let env = FakeEnv::new().with_hc_term(json!({
            "status": {"app": "antigravity", "state": "working"},
            "foreground": {"name": "pwsh.exe", "argv": ["pwsh.exe"]}
        }));
        let r = resolve(
            &Options {
                prompt: Some("引き継ぎ本文".to_owned()),
                ..Options::default()
            },
            &env,
        )
        .unwrap();
        assert_eq!(r.cli, HubCli::Agy);
        assert_eq!(
            r.to_json_line(),
            r#"{"mode":"auto","cli":"agy","argv":["agent-selector","--yes","--prompt","引き継ぎ本文","agy"]}"#
        );

        // 3) 親端末が Codex (Windows foreground exe)
        let env = FakeEnv::new().with_hc_term(json!({
            "status": null,
            "foreground": {"name": "codex-x86_64-pc-windows-msvc.exe", "argv": ["codex.exe"]}
        }));
        let r = resolve(&Options::default(), &env).unwrap();
        assert_eq!(r.cli, HubCli::Codex);
        assert_eq!(r.argv, ["agent-selector", "--yes", "codex"]);

        // 4) 親ハブが claude-work (Windows USERPROFILE パス) -> --account work が付く
        let env = FakeEnv::new()
            .with_env("USERPROFILE", r"C:\Users\alice")
            .with_env("CLAUDE_CONFIG_DIR", r"C:\Users\alice\.Claude-Work\");
        let r = resolve(&Options::default(), &env).unwrap();
        assert_eq!(
            r.argv,
            ["agent-selector", "--yes", "--account", "work", "claude"]
        );

        // 5) CLAUDE_CONFIG_DIR が不正パスのときは claude 解決時に設定エラー
        let bad_env = FakeEnv::new().with_env("CLAUDE_CONFIG_DIR", "/opt/other/.claude-work");
        let err = resolve(&Options::default(), &bad_env).unwrap_err();
        assert_eq!(err.code(), CONFIG);
    }

    #[test]
    fn priority_cli_flags_over_cli_subtable_over_handoff_table_over_parent() {
        let toml_src = r#"
[handoff]
mode = "selector"
default_cli = "claude"
default_account = "personal"
permission = "auto"
effort = "medium"
model = "claude-sonnet-5-6"

[handoff.claude]
effort = "high"
model = "claude-opus-5-6"
permission = "accept-edits"

[handoff.codex]
effort = "ultra"
permission = "workspace-write"
"#;
        let env = FakeEnv::new()
            .with_hc_term(json!({"status": {"app": "antigravity"}}))
            .with_env("CLAUDE_CONFIG_DIR", "/home/u/.claude-work")
            .with_hub_toml(toml_src);

        // 1) フラグ無し -> hub.toml の selector / claude / personal / [handoff.claude] が効く
        let r = resolve(
            &Options {
                prompt: Some("- 話題".to_owned()),
                ..Options::default()
            },
            &env,
        )
        .unwrap();
        assert_eq!(r.mode, HandoffMode::Selector);
        assert_eq!(r.cli, HubCli::Claude);
        assert_eq!(
            r.argv,
            [
                "agent-selector",
                "--default-agent",
                "claude",
                "--account",
                "personal",
                "--permission",
                "accept-edits",
                "--effort",
                "high",
                "--model",
                "claude-opus-5-6",
                "--prompt",
                "- 話題",
            ]
        );

        // 2) --yes --cli codex -> mode=auto、codex なので --account は付かず、[handoff.codex] が効き、未設定 model は [handoff].model にフォールバック
        let r_codex = resolve(
            &Options {
                mode: Some(HandoffMode::Auto),
                cli: Some(HubCli::Codex),
                model: Some("gpt-6.3-astra".to_owned()),
                ..Options::default()
            },
            &env,
        )
        .unwrap();
        assert_eq!(
            r_codex.argv,
            [
                "agent-selector",
                "--yes",
                "--permission",
                "workspace-write",
                "--effort",
                "ultra",
                "--model",
                "gpt-6.3-astra",
                "codex",
            ]
        );

        // 3) default_account = "default" は CLAUDE_CONFIG_DIR=~/.claude-work を上書きして --account default を出す
        let env_def = FakeEnv::new()
            .with_env("CLAUDE_CONFIG_DIR", "/home/u/.claude-work")
            .with_hub_toml("[handoff]\ndefault_account = \"default\"\n");
        let r_def = resolve(&Options::default(), &env_def).unwrap();
        assert_eq!(
            r_def.argv,
            ["agent-selector", "--yes", "--account", "default", "claude"]
        );
    }

    #[test]
    fn rejects_invalid_hub_toml_and_incompatible_cli_options() {
        let bad_tomls = [
            "handoff = 1\n",
            "[handoff]\nunknown = \"x\"\n",
            "[handoff]\nmode = \"tui\"\n",
            "[handoff]\ndefault_cli = \"cursor\"\n",
            "[handoff]\ndefault_account = \"selector\"\n",
            "[handoff]\ndefault_account = \"claude-work\"\n",
            "[handoff]\npermission = \"sudo\"\n",
            "[handoff]\neffort = \"extreme\"\n",
            "[handoff]\nmodel = \"-bad\"\n",
            "[handoff.agy]\neffort = \"max\"\n",
            "[handoff.claude]\neffort = \"ultra\"\n",
            "[handoff.codex]\npermission = \"accept-edits\"\n",
            "[handoff.claude]\npermission = \"read-only\"\n",
            "[handoff.agy]\nunknown = \"x\"\n",
        ];
        for src in bad_tomls {
            let env = FakeEnv::new().with_hub_toml(src);
            let err = resolve(&Options::default(), &env).unwrap_err();
            assert_eq!(err.code(), CONFIG, "{src}: {err}");
        }

        // cli != claude に明示 --account を渡した場合はエラー
        let env = FakeEnv::new();
        let err = resolve(
            &Options {
                cli: Some(HubCli::Agy),
                account: Some(HandoffAccount::Named("work".to_owned())),
                ..Options::default()
            },
            &env,
        )
        .unwrap_err();
        assert_eq!(err.code(), CONFIG);

        // トップレベル [handoff].permission が解決後 cli に非対応の場合もエラー
        let env_incompat = FakeEnv::new()
            .with_hub_toml("[handoff]\ndefault_cli = \"codex\"\npermission = \"plan\"\n");
        let err = resolve(&Options::default(), &env_incompat).unwrap_err();
        assert_eq!(err.code(), CONFIG);
    }
}
