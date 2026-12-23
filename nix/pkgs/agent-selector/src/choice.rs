//! エージェント (`claude`・`agy`・`codex`) ごとの選択肢・既定・引数仕様 (`AgentSpec`)。
//!
//! `effort` と `model` は既定の値を明示して渡す (CLI 側の設定に任せない。ADR 143)。「付けない」は選択肢として残し、
//! 選んだときはコマンド行に灰色の括弧 (`[--effort]` / `[-c model_reasoning_effort]`・`[--model]`) で出す。
//! agy はモデル名が effort を含むので、effort の既定だけ「付けない」のまま。
//! 選択肢の一覧は repo skill `pjp-agent-models-check` (`.claude/skills/`) で月 1 回、各 CLI の一覧と突き合わせる。
//!
//! - `claude`: 既定 `$ claude --effort high --model claude-opus-5-6 --dangerously-skip-permissions [--remote-control] [+ args]` (初期カーソル: アカウント)
//! - `agy`:    既定 `$ agy-git [--effort] --model gemini-4-neon-high --dangerously-skip-permissions [--remote-control] [+ args]` (初期カーソル: effort)
//! - `codex`:  既定 `$ codex-git -c 'model_reasoning_effort="high"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon [--search] [+ args]` (初期カーソル: effort)

use crate::accounts::{self, Defaults, Found, Mode};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// 扱うエージェント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Agy,
    Codex,
}

impl Agent {
    pub const ALL: [Agent; 3] = [Agent::Claude, Agent::Agy, Agent::Codex];

    /// 第 1 引数から解釈する
    pub fn parse(arg: &str) -> Option<Agent> {
        match arg {
            "claude" => Some(Agent::Claude),
            "agy" => Some(Agent::Agy),
            "codex" => Some(Agent::Codex),
            _ => None,
        }
    }

    /// サブコマンド名
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Agy => "agy",
            Agent::Codex => "codex",
        }
    }

    /// 画面の見出し (固定エージェント時)
    pub fn title(self) -> &'static str {
        match self {
            Agent::Claude => "agent-selector claude",
            Agent::Agy => "agent-selector agy",
            Agent::Codex => "agent-selector codex",
        }
    }

    /// エージェント選択一覧に添える説明
    pub fn description(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Agy => "Antigravity CLI",
            Agent::Codex => "Codex CLI",
        }
    }

    /// `Agent::ALL` 内の位置
    pub fn index(self) -> usize {
        match self {
            Agent::Claude => 0,
            Agent::Agy => 1,
            Agent::Codex => 2,
        }
    }
}

/// `--permission` (および `--skip-permissions` / `--no-skip-permissions`) の権限指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Skip,
    Auto,
    Default,
    AcceptEdits,
    Plan,
    WorkspaceWrite,
    ReadOnly,
}

impl Permission {
    pub fn parse(arg: &str) -> Option<Permission> {
        match arg {
            "skip" => Some(Self::Skip),
            "auto" => Some(Self::Auto),
            "default" => Some(Self::Default),
            "accept-edits" => Some(Self::AcceptEdits),
            "plan" => Some(Self::Plan),
            "workspace-write" => Some(Self::WorkspaceWrite),
            "read-only" => Some(Self::ReadOnly),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::Auto => "auto",
            Self::Default => "default",
            Self::AcceptEdits => "accept-edits",
            Self::Plan => "plan",
            Self::WorkspaceWrite => "workspace-write",
            Self::ReadOnly => "read-only",
        }
    }

    /// 指定エージェントの「権限」項目における選択肢 index (非対応なら `None`)
    pub fn index_for(self, agent: Agent) -> Option<usize> {
        match (self, agent) {
            (Self::Skip, _) => Some(0),
            (Self::Auto, _) => Some(1),
            (Self::Default, _) => Some(2),
            (Self::AcceptEdits, Agent::Claude | Agent::Agy) => Some(3),
            (Self::Plan, Agent::Claude | Agent::Agy) => Some(4),
            (Self::WorkspaceWrite, Agent::Codex) => Some(3),
            (Self::ReadOnly, Agent::Codex) => Some(4),
            _ => None,
        }
    }
}

/// `--effort` の初期値上書き指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffortOverride {
    None,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
    Ultra,
}

impl EffortOverride {
    pub fn parse(arg: &str) -> Option<EffortOverride> {
        match arg {
            "none" => Some(Self::None),
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "xhigh" => Some(Self::Xhigh),
            "max" => Some(Self::Max),
            "ultra" => Some(Self::Ultra),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
            Self::Ultra => "ultra",
        }
    }

    /// 指定エージェントの `effort` 項目における選択肢 index (非対応なら `None`)
    pub fn index_for(self, agent: Agent) -> Option<usize> {
        if self == Self::None {
            return Some(0);
        }
        let values: &[&str] = match agent {
            Agent::Claude => &CLAUDE_EFFORTS,
            Agent::Agy => &AGY_EFFORTS,
            Agent::Codex => &CODEX_EFFORTS,
        };
        values.iter().position(|v| *v == self.name()).map(|i| 1 + i)
    }
}

/// `--model` の初期値上書き指定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelOverride {
    /// `none` (「付けない」)
    None,
    /// 具体的なモデル名 (`model_ok` 検証済み)
    Named(String),
}

impl ModelOverride {
    pub fn parse(arg: &str) -> Result<ModelOverride, &'static str> {
        if arg == "none" {
            return Ok(Self::None);
        }
        model_ok(arg)?;
        Ok(Self::Named(arg.to_string()))
    }
}

/// CLI オプションによる初期値上書き。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overrides {
    pub account: Option<String>,
    pub permission: Option<Permission>,
    pub effort: Option<EffortOverride>,
    pub model: Option<ModelOverride>,
}

/// `--prompt <TEXT>` を指定エージェント向けの起動引数末尾へ展開する。
///
/// - `claude` / `codex`: `<TEXT>` (先頭が `-` ならオプション誤認を防ぐため `\n<TEXT>`)
/// - `agy`: `-i`, `<TEXT>`
pub fn prompt_args(agent: Agent, prompt: &str) -> Vec<String> {
    match agent {
        Agent::Claude | Agent::Codex => {
            if prompt.starts_with('-') {
                vec![format!("\n{prompt}")]
            } else {
                vec![prompt.to_string()]
            }
        }
        Agent::Agy => vec!["-i".to_string(), prompt.to_string()],
    }
}

/// claude の effort 選択肢 (`claude --help` の並び)
pub const CLAUDE_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// claude のモデル選択肢 (今の系列の Opus・Sonnet・Haiku と、ひとつ前の Opus・Sonnet・いちばん新しい Fable。Claude Code 2.1.354 が
/// claude-opus-5-6・claude-sonnet-5-6 を足した。5.5 は 5.6 が使えない組織 (Enterprise の管理者が 5.6 を有効にしていないなど) のために残す)
pub const CLAUDE_MODELS: [&str; 6] = [
    "claude-opus-5-6",
    "claude-sonnet-5-6",
    "claude-opus-5-5",
    "claude-sonnet-5-5",
    "claude-haiku-5-5",
    "claude-fable-5-2",
];
/// claude の既定の effort (`CLAUDE_EFFORTS` の値)
pub const CLAUDE_DEFAULT_EFFORT: &str = "high";
/// claude の既定のモデル (`CLAUDE_MODELS` の値)
pub const CLAUDE_DEFAULT_MODEL: &str = "claude-opus-5-6";
/// claude の既定で渡す引数 (effort・model を明示し、権限確認を飛ばす。Remote Control は付けない)。
/// herdr-app の prefix の mod (win/herdr-app/mods/pjp-prefix/main.js の CLAUDE) と runner の試験
/// claude_argv_matches_selector_default が突き合わせる (試験は字面の "…" を拾うので、値は文字列で並べる)。
/// 各項目の既定と同じかは tests/choice.rs が見る
pub const CLAUDE_DEFAULT_ARGS: [&str; 5] = [
    "--effort",
    "high",
    "--model",
    "claude-opus-5-6",
    "--dangerously-skip-permissions",
];

/// agy の effort 選択肢 (`agy models` に `max` 対応モデルが無いため `max` は除外)
pub const AGY_EFFORTS: [&str; 4] = ["low", "medium", "high", "xhigh"];
/// agy のモデル選択肢 (`agy models` の一覧から)
pub const AGY_MODELS: [&str; 6] = [
    "gemini-4-neon-high",
    "gemini-4-neon-xhigh",
    "gemini-4-carbon-high",
    "gemini-4-hydrogen-high",
    "claude-opus-5-5-high",
    "claude-sonnet-5-5-high",
];
/// agy の既定のモデル (`AGY_MODELS` の値。名前が effort を含むので `--effort` は付けない)
pub const AGY_DEFAULT_MODEL: &str = "gemini-4-neon-high";

/// codex の effort 選択肢 (`codex debug models` の多くのモデルが持つ値。luna は `ultra`、gpt-5.5 は `max` 以上を持たない。gpt-6.3-astra だけが
/// 持つ `persistent` は入れない)
pub const CODEX_EFFORTS: [&str; 6] = ["low", "medium", "high", "xhigh", "max", "ultra"];
/// codex のモデル選択肢 (`codex debug models` で visibility が list のものから)
pub const CODEX_MODELS: [&str; 6] = [
    "gpt-6.3-astra",
    "gpt-6.2-astra",
    "gpt-6.2-sol",
    "gpt-6.1-terra",
    "gpt-6.1-sol",
    "gpt-6-luna",
];
/// codex の既定の effort (`CODEX_EFFORTS` の値)
pub const CODEX_DEFAULT_EFFORT: &str = "high";
/// codex の既定のモデル (`CODEX_MODELS` の値)
pub const CODEX_DEFAULT_MODEL: &str = "gpt-6.3-astra";

/// 「付けない」を先頭 (index 0) に置いた選択肢の一覧で、`values` の `value` を選ぶ index
fn index_after_absent(values: &[&str], value: &str) -> usize {
    1 + values
        .iter()
        .position(|v| *v == value)
        .expect("既定の値が選択肢の一覧に無い")
}

/// コマンド (先頭項目) の選択肢 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOption {
    /// 一覧とコマンド行に出す名前 (`claude`・`claude-work`・`agy-git`・`codex-git` など)
    pub label: String,
    /// 添える説明
    pub note: String,
    /// PATH で見つけた実行ファイル。None なら選べない
    pub program: Option<PathBuf>,
}

/// 自由入力の値の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputFormat {
    /// `<flag> <モデル名>` (`--model` や `-m`)。`model_ok` で検証し、空は許可しない
    ModelFlag(&'static str),
    /// `--remote-control=<名前>`。空のまま Enter なら `fallback_cursor` (名前なし `--remote-control=`) へ戻す
    RemoteControlNamed { fallback_cursor: usize },
    /// 起動後に足す任意引数 (`split_args` でシェル風分割)。空のまま Enter なら `fallback_cursor` (`付けない`) へ戻す
    ExtraArgs { fallback_cursor: usize },
}

/// 自由入力の案内。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputSpec {
    pub prompt: &'static str,
    pub hint: &'static str,
    pub what: &'static str,
    pub placeholder: &'static str,
    pub format: InputFormat,
}

/// 引数項目の選択肢 1 つの振る舞い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionKind {
    /// 固定の引数 (空なら付けない → 灰色の括弧で表示し CLI に渡さない)
    Fixed(Vec<String>),
    /// ユーザーが文字を打って決める値
    Input(InputSpec),
}

/// 引数項目の選択肢 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionSpec {
    pub label: String,
    pub note: String,
    pub kind: OptionKind,
}

impl OptionSpec {
    pub fn fixed(label: impl Into<String>, note: impl Into<String>, args: &[&str]) -> OptionSpec {
        OptionSpec {
            label: label.into(),
            note: note.into(),
            kind: OptionKind::Fixed(args.iter().map(|s| (*s).to_string()).collect()),
        }
    }

    pub fn input(label: impl Into<String>, note: impl Into<String>, spec: InputSpec) -> OptionSpec {
        OptionSpec {
            label: label.into(),
            note: note.into(),
            kind: OptionKind::Input(spec),
        }
    }
}

/// 引数項目 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartSpec {
    pub title: &'static str,
    /// 付けないときにコマンド行へ灰色の括弧で出す名前 (`--effort`・`--model`・`+ args` など)
    pub absent_flag: &'static str,
    pub options: Vec<OptionSpec>,
    pub default: usize,
}

impl PartSpec {
    /// 起動後に任意引数を足す項目 (`[+ args]`) か
    pub fn is_extra_args(&self) -> bool {
        self.options.iter().any(|o| {
            matches!(
                o.kind,
                OptionKind::Input(InputSpec {
                    format: InputFormat::ExtraArgs { .. },
                    ..
                })
            )
        })
    }
}

/// 3 エージェント共通の `[+ args]` 項目 (既定: 付けない / 手で打つ)
fn extra_args_part() -> PartSpec {
    PartSpec {
        title: "追加引数",
        absent_flag: "+ args",
        options: vec![
            OptionSpec::fixed("付けない", "", &[]),
            OptionSpec::input(
                "手で打つ",
                "空白区切り・引用符対応 (どの項目でも + キーで入力)",
                InputSpec {
                    prompt: "  追加引数: ",
                    hint: "  空白区切り (引用 '…' \"…\"・\\ エスケープ可。空のまま Enter で付けない)",
                    what: "追加引数",
                    placeholder: "<追加引数>",
                    format: InputFormat::ExtraArgs { fallback_cursor: 0 },
                },
            ),
        ],
        default: 0,
    }
}

/// 1 エージェント分の画面と引数組み立て仕様。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSpec {
    pub agent: Agent,
    /// 初期カーソルを置く項目 (0 = コマンド / アカウント, 1 = effort)
    pub initial_field: usize,
    pub command_title: &'static str,
    pub commands: Vec<CommandOption>,
    pub parts: Vec<PartSpec>,
    pub warnings: Vec<String>,
}

impl AgentSpec {
    /// 各項目の既定を選んだときの引数 (コマンド本体と extra は含めない)
    pub fn default_args(&self) -> Vec<String> {
        self.parts
            .iter()
            .flat_map(|p| match &p.options[p.default].kind {
                OptionKind::Fixed(args) => args.clone(),
                OptionKind::Input(_) => Vec::new(),
            })
            .collect()
    }
}

/// 素の `claude` に添える説明 (`CLAUDE_CONFIG_DIR` が付いていれば、それが効く)
pub fn claude_note(config_dir: Option<OsString>) -> String {
    match config_dir.filter(|v| !v.is_empty()) {
        Some(dir) => format!("CLAUDE_CONFIG_DIR={}", dir.to_string_lossy()),
        None => "~/.claude".to_string(),
    }
}

/// `claude` 用の仕様を作る
pub fn claude_spec(found: &Found, note: &str) -> AgentSpec {
    let mut commands = vec![CommandOption {
        label: "claude".to_string(),
        note: if found.claude.is_some() {
            note.to_string()
        } else {
            "PATH に claude が無い".to_string()
        },
        program: found.claude.clone(),
    }];
    for a in &found.accounts {
        let account_note = match (&a.launcher, a.mode) {
            (None, _) => "launcher が PATH に無い".to_string(),
            (Some(_), Mode::Token) => format!("~/.claude-{} (token)", a.name),
            (Some(_), Mode::Subscription) => format!("~/.claude-{}", a.name),
        };
        commands.push(CommandOption {
            label: format!("claude-{}", a.name),
            note: account_note,
            program: a.launcher.clone(),
        });
    }

    let mut efforts = vec![OptionSpec::fixed("付けない", "settings.json の既定", &[])];
    efforts.extend(
        CLAUDE_EFFORTS
            .iter()
            .map(|e| OptionSpec::fixed(*e, "", &["--effort", e])),
    );

    let mut models = vec![OptionSpec::fixed("付けない", "settings.json の既定", &[])];
    models.extend(
        CLAUDE_MODELS
            .iter()
            .map(|m| OptionSpec::fixed(*m, "", &["--model", m])),
    );
    models.push(OptionSpec::input(
        "手で打つ",
        "名前を入れる (別名の opus・fable なども)",
        InputSpec {
            prompt: "  モデルの名前: ",
            hint: "  claude --model に渡す名前 (claude-opus-5-6・別名の opus など)",
            what: "モデルの名前",
            placeholder: "<モデル名>",
            format: InputFormat::ModelFlag("--model"),
        },
    ));

    let permissions = vec![
        OptionSpec::fixed(
            "--dangerously-skip-permissions",
            "確認をすべて飛ばす",
            &["--dangerously-skip-permissions"],
        ),
        OptionSpec::fixed(
            "--permission-mode auto",
            "auto モード (安全と見た操作は確認しない)",
            &["--permission-mode", "auto"],
        ),
        OptionSpec::fixed("付けない", "ふつうの確認 (settings.json の既定)", &[]),
        OptionSpec::fixed(
            "--permission-mode acceptEdits",
            "ファイルの編集は確認しない",
            &["--permission-mode", "acceptEdits"],
        ),
        OptionSpec::fixed(
            "--permission-mode plan",
            "計画だけ立てる (書き換えない)",
            &["--permission-mode", "plan"],
        ),
    ];

    // --remote-control [name] は後ろの語を名前として読むので、`=` で値を閉じ extra args を名前に取らせない
    let remote_control = vec![
        OptionSpec::fixed("付けない", "", &[]),
        OptionSpec::fixed(
            "名前なしで付ける",
            "--remote-control=",
            &["--remote-control="],
        ),
        OptionSpec::input(
            "名前を付ける",
            "--remote-control=<名前>",
            InputSpec {
                prompt: "  Remote Control の名前: ",
                hint: "  空のまま Enter で名前なし (--remote-control=)",
                what: "Remote Control の名前",
                placeholder: "<名前>",
                format: InputFormat::RemoteControlNamed { fallback_cursor: 1 },
            },
        ),
    ];

    AgentSpec {
        agent: Agent::Claude,
        initial_field: 0,
        command_title: "アカウント",
        commands,
        parts: vec![
            PartSpec {
                title: "effort",
                absent_flag: "--effort",
                options: efforts,
                default: index_after_absent(&CLAUDE_EFFORTS, CLAUDE_DEFAULT_EFFORT),
            },
            PartSpec {
                title: "モデル",
                absent_flag: "--model",
                options: models,
                default: index_after_absent(&CLAUDE_MODELS, CLAUDE_DEFAULT_MODEL),
            },
            PartSpec {
                title: "権限",
                absent_flag: "--permission-mode",
                options: permissions,
                default: 0,
            },
            PartSpec {
                title: "Remote Control",
                absent_flag: "--remote-control",
                options: remote_control,
                default: 0,
            },
            extra_args_part(),
        ],
        warnings: found.warnings.clone(),
    }
}

/// `agy` 用の仕様を作る
pub fn agy_spec(
    agy_git: Option<PathBuf>,
    agy: Option<PathBuf>,
    default_model: Option<&str>,
) -> AgentSpec {
    let commands = vec![
        CommandOption {
            label: "agy-git".to_string(),
            note: if agy_git.is_some() {
                "git 無署名・gh 認証".to_string()
            } else {
                "PATH に agy-git が無い".to_string()
            },
            program: agy_git,
        },
        CommandOption {
            label: "agy".to_string(),
            note: if agy.is_some() {
                "素の agy".to_string()
            } else {
                "PATH に agy が無い".to_string()
            },
            program: agy,
        },
    ];

    let mut efforts = vec![OptionSpec::fixed("付けない", "settings.json の既定", &[])];
    efforts.extend(
        AGY_EFFORTS
            .iter()
            .map(|e| OptionSpec::fixed(*e, "", &["--effort", e])),
    );

    let model_default_note = match default_model {
        Some(m) => format!("settings.json の既定 ({m})"),
        None => "settings.json の既定".to_string(),
    };
    let mut models = vec![OptionSpec::fixed("付けない", model_default_note, &[])];
    models.extend(
        AGY_MODELS
            .iter()
            .map(|m| OptionSpec::fixed(*m, "", &["--model", m])),
    );
    models.push(OptionSpec::input(
        "手で打つ",
        "名前を入れる (agy models で一覧)",
        InputSpec {
            prompt: "  モデルの名前: ",
            hint: "  agy --model に渡す名前 (gemini-4-neon-high など)",
            what: "モデルの名前",
            placeholder: "<モデル名>",
            format: InputFormat::ModelFlag("--model"),
        },
    ));

    let permissions = vec![
        OptionSpec::fixed(
            "--dangerously-skip-permissions",
            "確認をすべて飛ばす",
            &["--dangerously-skip-permissions"],
        ),
        OptionSpec::fixed(
            "--mode auto",
            "auto モード (安全と見た操作は確認しない)",
            &["--mode", "auto"],
        ),
        OptionSpec::fixed("付けない", "settings.json の既定", &[]),
        OptionSpec::fixed(
            "--mode accept-edits",
            "ファイルの編集は確認しない",
            &["--mode", "accept-edits"],
        ),
        OptionSpec::fixed(
            "--mode plan",
            "計画だけ立てる (書き換えない)",
            &["--mode", "plan"],
        ),
    ];

    // agy の --remote-control は Go の bool flag なので末尾に = を付けない
    let remote_control = vec![
        OptionSpec::fixed("付けない", "", &[]),
        OptionSpec::fixed("付ける", "--remote-control", &["--remote-control"]),
    ];

    AgentSpec {
        agent: Agent::Agy,
        initial_field: 1,
        command_title: "コマンド",
        commands,
        parts: vec![
            PartSpec {
                title: "effort",
                absent_flag: "--effort",
                options: efforts,
                default: 0,
            },
            PartSpec {
                title: "モデル",
                absent_flag: "--model",
                options: models,
                default: index_after_absent(&AGY_MODELS, AGY_DEFAULT_MODEL),
            },
            PartSpec {
                title: "権限",
                absent_flag: "--mode",
                options: permissions,
                default: 0,
            },
            PartSpec {
                title: "Remote Control",
                absent_flag: "--remote-control",
                options: remote_control,
                default: 0,
            },
            extra_args_part(),
        ],
        warnings: Vec::new(),
    }
}

/// `codex` 用の仕様を作る
pub fn codex_spec(
    codex_git: Option<PathBuf>,
    codex: Option<PathBuf>,
    default_model: Option<&str>,
    default_effort: Option<&str>,
) -> AgentSpec {
    let commands = vec![
        CommandOption {
            label: "codex-git".to_string(),
            note: if codex_git.is_some() {
                "git 無署名・gh 認証".to_string()
            } else {
                "PATH に codex-git が無い".to_string()
            },
            program: codex_git,
        },
        CommandOption {
            label: "codex".to_string(),
            note: if codex.is_some() {
                "素の codex".to_string()
            } else {
                "PATH に codex が無い".to_string()
            },
            program: codex,
        },
    ];

    let effort_default_note = match default_effort {
        Some(e) => format!("config.toml の既定 ({e})"),
        None => "config.toml の既定".to_string(),
    };
    let mut efforts = vec![OptionSpec::fixed("付けない", effort_default_note, &[])];
    efforts.extend(CODEX_EFFORTS.iter().map(|e| {
        let kv = format!("model_reasoning_effort=\"{e}\"");
        OptionSpec {
            label: (*e).to_string(),
            note: String::new(),
            kind: OptionKind::Fixed(vec!["-c".to_string(), kv]),
        }
    }));

    let model_default_note = match default_model {
        Some(m) => format!("config.toml の既定 ({m})"),
        None => "config.toml の既定".to_string(),
    };
    let mut models = vec![OptionSpec::fixed("付けない", model_default_note, &[])];
    models.extend(
        CODEX_MODELS
            .iter()
            .map(|m| OptionSpec::fixed(*m, "", &["-m", m])),
    );
    models.push(OptionSpec::input(
        "手で打つ",
        "名前を入れる (codex debug models で一覧)",
        InputSpec {
            prompt: "  モデルの名前: ",
            hint: "  codex -m に渡す名前 (gpt-6.3-astra など)",
            what: "モデルの名前",
            placeholder: "<モデル名>",
            format: InputFormat::ModelFlag("-m"),
        },
    ));

    let permissions = vec![
        OptionSpec::fixed(
            "--dangerously-bypass-approvals-and-sandbox",
            "確認とサンドボックスをすべて飛ばす",
            &["--dangerously-bypass-approvals-and-sandbox"],
        ),
        OptionSpec::fixed(
            "--approve-for-me",
            "確認を省略 (サンドボックスあり)",
            &["--approve-for-me"],
        ),
        OptionSpec::fixed("付けない", "config.toml の既定", &[]),
        OptionSpec::fixed(
            "-s workspace-write -a on-request",
            "作業ディレクトリのみ書込可・必要時に確認",
            &["-s", "workspace-write", "-a", "on-request"],
        ),
        OptionSpec::fixed(
            "-s read-only -a on-request",
            "読取専用・必要時に確認",
            &["-s", "read-only", "-a", "on-request"],
        ),
    ];

    let daemon = vec![
        OptionSpec::fixed(
            "--no-daemon",
            "共有バックグラウンドサーバを使わない",
            &["--no-daemon"],
        ),
        OptionSpec::fixed("付けない", "共有バックグラウンドサーバを使う", &[]),
    ];

    let search = vec![
        OptionSpec::fixed("付けない", "", &[]),
        OptionSpec::fixed("付ける", "--search", &["--search"]),
    ];

    AgentSpec {
        agent: Agent::Codex,
        initial_field: 1,
        command_title: "コマンド",
        commands,
        parts: vec![
            PartSpec {
                title: "effort",
                absent_flag: "-c model_reasoning_effort",
                options: efforts,
                default: index_after_absent(&CODEX_EFFORTS, CODEX_DEFAULT_EFFORT),
            },
            PartSpec {
                title: "モデル",
                absent_flag: "--model",
                options: models,
                default: index_after_absent(&CODEX_MODELS, CODEX_DEFAULT_MODEL),
            },
            PartSpec {
                title: "権限 / サンドボックス",
                absent_flag: "--sandbox",
                options: permissions,
                default: 0,
            },
            PartSpec {
                title: "デーモン",
                absent_flag: "--no-daemon",
                options: daemon,
                default: 0,
            },
            PartSpec {
                title: "Web 検索",
                absent_flag: "--search",
                options: search,
                default: 0,
            },
            extra_args_part(),
        ],
        warnings: Vec::new(),
    }
}

/// 実行環境の `home`・`PATH`・`CLAUDE_CONFIG_DIR` から、指定エージェントの `AgentSpec` を組み立てる
pub fn spec_for(
    agent: Agent,
    home: &Path,
    path: Option<&OsStr>,
    claude_config_dir: Option<OsString>,
) -> AgentSpec {
    match agent {
        Agent::Claude => {
            let found = accounts::find(home, &Defaults::for_this_os(home), path);
            let note = claude_note(claude_config_dir);
            claude_spec(&found, &note)
        }
        Agent::Agy => {
            let agy_git = accounts::which(path, "agy-git");
            let agy = accounts::which(path, "agy");
            let default_model = accounts::read_agy_default_model(home);
            agy_spec(agy_git, agy, default_model.as_deref())
        }
        Agent::Codex => {
            let codex_git = accounts::which(path, "codex-git");
            let codex = accounts::which(path, "codex");
            let default_model = accounts::read_codex_default_key(home, "model");
            let default_effort = accounts::read_codex_default_key(home, "model_reasoning_effort");
            codex_spec(
                codex_git,
                codex,
                default_model.as_deref(),
                default_effort.as_deref(),
            )
        }
    }
}

/// 実行環境の `home`・`PATH`・`CLAUDE_CONFIG_DIR` から、3 エージェントすべての `AgentSpec` を `Agent::ALL` の順に組み立てる
pub fn specs_for_all(
    home: &Path,
    path: Option<&OsStr>,
    claude_config_dir: Option<OsString>,
) -> [AgentSpec; 3] {
    [
        spec_for(Agent::Claude, home, path, claude_config_dir),
        spec_for(Agent::Agy, home, path, None),
        spec_for(Agent::Codex, home, path, None),
    ]
}

/// 手で打ったモデルの名前を確かめる。だめならわけ。名前の中身 (あるモデルか) は各 CLI が確かめる
pub fn model_ok(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("モデルの名前を入れてください");
    }
    if name.starts_with('-') {
        return Err("- で始まる名前は使えません (CLI が option として読む)");
    }
    if name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("空白は使えません");
    }
    Ok(())
}

/// 追加引数の入力文字列をシェル風に分割する (空白区切り・`'...'`・`"..."`・`\` エスケープ)。
/// 引用符の閉じ忘れや末尾の単独 `\` はエラーを返す。空白だけ・空文字列は空の `Vec` を返す
pub fn split_args(input: &str) -> Result<Vec<String>, &'static str> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = input.chars();

    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_token {
                    args.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            '\'' => {
                in_token = true;
                let mut closed = false;
                for sc in chars.by_ref() {
                    if sc == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(sc);
                }
                if !closed {
                    return Err("シングルクォート (') が閉じていません");
                }
            }
            '"' => {
                in_token = true;
                let mut closed = false;
                while let Some(dc) = chars.next() {
                    match dc {
                        '"' => {
                            closed = true;
                            break;
                        }
                        '\\' => match chars.next() {
                            Some(esc @ ('"' | '\\' | '$' | '`')) => current.push(esc),
                            Some(other) => {
                                current.push('\\');
                                current.push(other);
                            }
                            None => break,
                        },
                        other => current.push(other),
                    }
                }
                if !closed {
                    return Err("ダブルクォート (\") が閉じていません");
                }
            }
            '\\' => {
                let Some(next) = chars.next() else {
                    return Err("末尾の \\ の後ろに文字がありません");
                };
                in_token = true;
                current.push(next);
            }
            other => {
                in_token = true;
                current.push(other);
            }
        }
    }

    if in_token {
        args.push(current);
    }
    Ok(args)
}
