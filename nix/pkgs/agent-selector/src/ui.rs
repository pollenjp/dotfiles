//! 選ぶ画面の状態と、描く中身 (`Frame`)。端末には触らない (描くのは `term`。試験は tests/ui.rs がキーを並べて流す)。
//!
//! 画面は上から、見出しとキーの案内・コマンド行・選んでいる項目の名前と選択肢の一覧:
//!
//! ```text
//! agent-selector claude   ←→ / h l 項目   ↑↓ / j k 値   + 引数   Enter 起こす   Esc やめる
//! $ claude [--effort] [--model] --dangerously-skip-permissions [--remote-control] [+ args]
//!
//!   アカウント
//! > claude           (既定)  ~/.claude
//!   claude-personal          ~/.claude-personal
//! ```
//!
//! サブコマンド (`<claude|agy|codex>`) を省略して起動した場合は、先頭に「エージェント」項目 (`claude` / `agy` / `codex`) を置き、
//! 上下キーでエージェントを切り替えると後続の全項目とコマンド行プレビュー (および `--prompt` の展開形) が即座に切り替わる。
//! 各エージェントで選んだカーソルと手入力値はエージェントごとに保持される。
//!
//! 項目はコマンド行の区切りで、(サブコマンド省略時はエージェント →) コマンド / アカウント → `AgentSpec::parts` の並び
//! (末尾に共通の `[+ args]` 項目を置く)。選んでいる項目は、コマンド行の中のその部分の見せ方を変える (`Style::Selected`。
//! 色を付けないときは字の前後に `{` `}` を付ける)。項目の値は一覧のカーソルそのもので、動かせばすぐコマンド行に出る
//! (決める操作は無い)。どの項目も既定に「(既定)」の印を付け、付けない値はコマンド行に灰色の括弧 (`[--effort]`・`[--model]`・
//! `[+ args]` 等) で出し、CLI には渡さない。透過引数 (`extra`) は `[+ args]` の直前に、`--prompt` は `[+ args]` の直後にそのまま出す。
//! コマンド行は端末の幅で折り返して全部出す。
//!
//! | キー | 一覧 | 字を打つ間 (モデルを手で打つ・Remote Control の名前・追加引数) |
//! | --- | --- | --- |
//! | ←→・h l・Tab・Shift+Tab | 項目を移る (端で止まる) | ←・Shift+Tab は字が空なら一覧へ戻る (字があれば何もしない)。→・Tab は何もしない。h・l は字 |
//! | ↑↓・k j・Ctrl+P・Ctrl+N・Home・End | 値を選ぶ (選べない行は飛ばす。Home・End は一覧の端) | k・j は字。ほかは何もしない |
//! | + | どの項目からでも追加引数 (`[+ args]`) の入力へ移る | `+` の字 |
//! | Enter | 今のコマンド行のまま起こす。字を打つ行では打ち始める (打ち終えた直後は起こす) | 決めて一覧へ戻る |
//! | Backspace (Ctrl+H)・Ctrl+U | 何もしない | 1 字消す (字が空なら一覧へ戻る)・全部消す |
//! | Esc・Ctrl+C | やめる (起こさない) | やめる |

use crate::choice::{
    self, Agent, AgentSpec, InputFormat, InputSpec, ModelOverride, OptionKind, Overrides, PartSpec,
};
use crate::launch::Plan;
use crate::quote;
use std::ffi::OsString;
use std::path::PathBuf;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// 画面が受けるキー (term が端末のキーから写す)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Enter,
    Esc,
    Backspace,
    /// Ctrl+C (raw mode では signal でなくキーで届く)
    Interrupt,
    /// Ctrl+U (打った字を全部消す)
    ClearLine,
    Char(char),
}

/// キーを受けた後。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// まだ選んでいる (描き直す)
    Continue,
    /// やめた (起こさない)
    Cancel,
    /// これを起こす
    Launch(Plan),
}

/// 字の見せ方 (色は term が決める。NO_COLOR なら色を付けない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Plain,
    /// 見出し
    Title,
    /// 説明・キーの案内・項目の名前
    Dim,
    /// カーソルの行
    Current,
    /// 「(既定)」の印
    DefaultMark,
    /// 選べない行
    Disabled,
    /// 知らせ
    Warn,
    /// コマンド行
    Command,
    /// コマンド行のうち、選んでいる項目
    Selected,
    /// コマンド行のうち、付けない値の灰色の括弧 (CLI には渡さない)
    Absent,
}

/// 字のひとかたまり。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

/// 1 行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub spans: Vec<Span>,
}

impl Line {
    fn of(spans: Vec<Span>) -> Line {
        Line { spans }
    }

    /// 字だけ (見せ方を除く)
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

/// 描く中身。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub lines: Vec<Line>,
    /// 字を打つ間のカーソルの位置 (行, 桁)。None ならカーソルを隠す
    pub cursor: Option<(usize, usize)>,
}

impl Frame {
    /// 字だけを行ごとに改行でつないだもの (試験が読む)
    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(Line::text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn span(text: impl Into<String>, style: Style) -> Span {
    Span {
        text: text.into(),
        style,
    }
}

/// `spans` の後ろに字を足す (最後の塊と同じ見せ方なら、その塊につなぐ)
fn push(spans: &mut Vec<Span>, text: &str, style: Style) {
    match spans.last_mut() {
        Some(last) if last.style == style => last.text.push_str(text),
        _ => spans.push(span(text, style)),
    }
}

/// 既定の選択肢に付ける印
const DEFAULT_MARK: &str = "  (既定)";

/// キーの案内 (一覧・字を打つ行・字を打つ間)
const HELP: &str = "←→ / h l 項目   ↑↓ / j k 値   + 引数   Enter 起こす   Esc やめる";
const HELP_ASKS_NAME: &str = "←→ / h l 項目   ↑↓ / j k 値   + 引数   Enter 名前を打つ   Esc やめる";
const HELP_ASKS_ARGS: &str = "←→ / h l 項目   ↑↓ / j k 値   + 引数   Enter 引数を打つ   Esc やめる";
const HELP_INPUT: &str = "Enter 決める   Backspace (空で) 一覧へ戻る   Esc やめる";

/// 端末の上の桁数 (日本語の字は 2 桁)
fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// `s` の後ろに空白を足して `w` 桁にする
fn pad(s: &str, w: usize) -> String {
    format!("{s}{}", " ".repeat(w.saturating_sub(width(s))))
}

/// 項目の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// エージェント選択 (サブコマンド省略モードの先頭項目)
    Agent,
    /// 起こすもの (コマンド / アカウント)
    Command,
    /// 引数の組 (`parts[idx]`)
    Part(usize),
}

/// 一覧で Enter を押したら何をするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnterDoes {
    /// 選んでいる項目の字を打ち始める (字を打つ行で、打ち終えた直後でない)
    Type,
    /// 選べるコマンドが無い (知らせてコマンドの項目へ移る)
    Refuse,
    /// 名前の形のままの組の項目へ移って打ち始める
    TypeAt(usize),
    /// 起こす
    Launch,
}

/// 字を打つ値の組の今の値。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Typed {
    /// カーソルが字を打つ行に無い (選択肢の値)
    Listed,
    /// 打っている字か、決めた字 (前後の空白を外したもの)
    Text(String),
    /// 打っている間で、字が空
    TypingEmpty,
    /// 打つ値がまだ無い (名前の形を見せる。起こさない)
    Placeholder,
}

/// 選択肢 1 つ。
#[derive(Clone, Debug)]
struct Item {
    label: String,
    note: String,
    /// 選べるか (PATH に無いコマンドは選べない)
    enabled: bool,
    /// 字を打つ値か
    asks: bool,
}

/// 項目 1 つ。値は一覧のカーソル (`cursor`) そのもの。
#[derive(Clone, Debug)]
struct Field {
    kind: Kind,
    title: &'static str,
    items: Vec<Item>,
    default: usize,
    cursor: usize,
}

impl Field {
    /// カーソルの初めの位置は既定。選べなければ最初の選べる行 (どれも選べなければ既定)
    fn new(kind: Kind, title: &'static str, items: Vec<Item>, default: usize) -> Field {
        let cursor = if items.get(default).is_some_and(|i| i.enabled) {
            default
        } else {
            items.iter().position(|i| i.enabled).unwrap_or(default)
        };
        Field {
            kind,
            title,
            items,
            default,
            cursor,
        }
    }

    /// カーソルを選べる行へ `forward` の向きに 1 つ動かす (端で止まる)
    fn step(&mut self, forward: bool) {
        let enabled = |i: &usize| self.items[*i].enabled;
        let next = if forward {
            (self.cursor + 1..self.items.len()).find(enabled)
        } else {
            (0..self.cursor).rev().find(enabled)
        };
        if let Some(n) = next {
            self.cursor = n;
        }
    }

    /// カーソルを端の選べる行へ
    fn jump(&mut self, last: bool) {
        let mut all = 0..self.items.len();
        let found = if last {
            all.rfind(|i| self.items[*i].enabled)
        } else {
            all.find(|i| self.items[*i].enabled)
        };
        if let Some(n) = found {
            self.cursor = n;
        }
    }

    /// カーソルが字を打つ行にあるか
    fn asks(&self) -> bool {
        self.items[self.cursor].asks
    }
}

/// 1 エージェント分の選択状態。
struct AgentState {
    spec: AgentSpec,
    cmd_field: Field,
    part_fields: Vec<Field>,
    /// 各 part で手で打って決めた値
    decided: Vec<Option<String>>,
}

impl AgentState {
    fn from_spec(
        spec: AgentSpec,
        overrides: &Overrides,
        is_primary: bool,
    ) -> Result<AgentState, String> {
        let cmd_items: Vec<Item> = spec
            .commands
            .iter()
            .map(|c| Item {
                label: c.label.clone(),
                note: c.note.clone(),
                enabled: c.program.is_some(),
                asks: false,
            })
            .collect();
        let mut cmd_field = Field::new(Kind::Command, spec.command_title, cmd_items, 0);
        if spec.agent == Agent::Claude
            && let Some(acc) = &overrides.account
        {
            let idx = if acc == "default" {
                0
            } else {
                let want = format!("claude-{acc}");
                spec.commands
                    .iter()
                    .position(|c| c.label == want)
                    .ok_or_else(|| {
                        let avail = std::iter::once("default".to_string())
                            .chain(spec.commands.iter().skip(1).filter_map(|c| {
                                c.label.strip_prefix("claude-").map(str::to_string)
                            }))
                            .collect::<Vec<_>>()
                            .join(" | ");
                        format!("知らない claude アカウントです: {acc} (選べるのは {avail})")
                    })?
            };
            // 明示指定されたアカウントが PATH 不在でも他のアカウントへ勝手に移さない
            cmd_field.cursor = idx;
        }

        let mut part_fields = Vec::with_capacity(spec.parts.len());
        let mut decided = vec![None; spec.parts.len()];
        for (i, part) in spec.parts.iter().enumerate() {
            let items: Vec<Item> = part
                .options
                .iter()
                .map(|o| Item {
                    label: o.label.clone(),
                    note: o.note.clone(),
                    enabled: true,
                    asks: matches!(o.kind, OptionKind::Input(_)),
                })
                .collect();
            let mut field = Field::new(Kind::Part(i), part.title, items, part.default);

            if part.title == "effort"
                && let Some(eff) = overrides.effort
            {
                match eff.index_for(spec.agent) {
                    Some(idx) => field.cursor = idx,
                    None if is_primary => {
                        return Err(format!(
                            "{} は --effort {} に対応していません",
                            spec.agent.name(),
                            eff.name()
                        ));
                    }
                    None => {}
                }
            } else if part.title == "モデル"
                && let Some(model) = &overrides.model
            {
                match model {
                    ModelOverride::None => field.cursor = 0,
                    ModelOverride::Named(name) => {
                        let listed = part.options.iter().enumerate().skip(1).find_map(|(oi, o)| {
                            matches!(&o.kind, OptionKind::Fixed(_))
                                .then_some(oi)
                                .filter(|_| o.label == *name)
                        });
                        if let Some(idx) = listed {
                            field.cursor = idx;
                        } else if is_primary
                            && let Some(input_idx) = part.options.iter().position(|o| {
                                matches!(
                                    o.kind,
                                    OptionKind::Input(InputSpec {
                                        format: InputFormat::ModelFlag(_),
                                        ..
                                    })
                                )
                            })
                        {
                            field.cursor = input_idx;
                            decided[i] = Some(name.clone());
                        }
                    }
                }
            } else if part.title.starts_with("権限")
                && let Some(perm) = overrides.permission
            {
                match perm.index_for(spec.agent) {
                    Some(idx) => field.cursor = idx,
                    None if is_primary => {
                        return Err(format!(
                            "{} は --permission {} に対応していません",
                            spec.agent.name(),
                            perm.name()
                        ));
                    }
                    None => {}
                }
            }

            part_fields.push(field);
        }

        Ok(AgentState {
            spec,
            cmd_field,
            part_fields,
            decided,
        })
    }
}

/// 選ぶ画面。
pub struct Ui {
    /// サブコマンド省略時の先頭「エージェント」項目 (`None` なら固定エージェントモード)
    agent_field: Option<Field>,
    /// エージェントごとの状態 (固定モードは 1 要素、選択モードは 3 要素)
    states: Vec<AgentState>,
    /// `states` のうち現在アクティブな index
    active: usize,
    /// 選んでいる項目の位置
    at: usize,
    /// 字を打っている間の字 (選んでいる項目の打つ値)
    input: Option<String>,
    /// `+` ショートカットで入力に入ったときの戻り先 `(元の項目, 移動先の項目, 移動先の元のカーソル)`
    shortcut_origin: Option<(usize, usize, usize)>,
    /// 打ち終えた直後か (次の Enter は打ち直さずに起こす。値を選ぶ・項目を移るキーで外れる)
    just_typed: bool,
    /// サブコマンドまたは `--` 以降の透過引数
    extra: Vec<OsString>,
    /// `--prompt <TEXT>` (エージェント別に末尾へ展開する初期プロンプト)
    prompt: Option<String>,
    /// 1 回だけの知らせ (選べないコマンドで Enter など。次のキーで消す)
    notice: Option<String>,
    /// 色を付けるか (付けないなら、コマンド行の選んでいる項目の前後に `{` `}` を付ける)
    color: bool,
}

impl Ui {
    /// `spec` (単一エージェント仕様) と `extra` (透過引数) で作る (既存互換)
    pub fn new(spec: AgentSpec, extra: Vec<OsString>) -> Ui {
        Self::with_options(spec, &Overrides::default(), extra, None)
            .expect("既定の Overrides は失敗しない")
    }

    /// 単一エージェント仕様に初期値上書き (`overrides`)・透過引数 (`extra`)・初期プロンプト (`prompt`) を適用して作る
    pub fn with_options(
        spec: AgentSpec,
        overrides: &Overrides,
        extra: Vec<OsString>,
        prompt: Option<String>,
    ) -> Result<Ui, String> {
        let initial_field = spec.initial_field;
        let state = AgentState::from_spec(spec, overrides, true)?;
        let field_len = 1 + state.part_fields.len();
        let at = initial_field.min(field_len.saturating_sub(1));
        Ok(Ui {
            agent_field: None,
            states: vec![state],
            active: 0,
            at,
            input: None,
            shortcut_origin: None,
            just_typed: false,
            extra,
            prompt,
            notice: None,
            color: true,
        })
    }

    /// 3 エージェント選択モード (`specs` は `[claude, agy, codex]` の順) で作る
    pub fn new_multi(
        specs: [AgentSpec; 3],
        default_agent: Agent,
        overrides: &Overrides,
        extra: Vec<OsString>,
        prompt: Option<String>,
    ) -> Result<Ui, String> {
        let agent_items: Vec<Item> = Agent::ALL
            .iter()
            .map(|a| Item {
                label: a.name().to_string(),
                note: a.description().to_string(),
                enabled: true,
                asks: false,
            })
            .collect();
        let active = default_agent.index();
        let agent_field = Field::new(Kind::Agent, "エージェント", agent_items, active);
        let mut states = Vec::with_capacity(3);
        for (idx, spec) in specs.into_iter().enumerate() {
            states.push(AgentState::from_spec(spec, overrides, idx == active)?);
        }
        Ok(Ui {
            agent_field: Some(agent_field),
            states,
            active,
            at: 0,
            input: None,
            shortcut_origin: None,
            just_typed: false,
            extra,
            prompt,
            notice: None,
            color: true,
        })
    }

    /// 色を付けるか (既定は付ける)。付けないなら、コマンド行の選んでいる項目の前後に `{` `}` を付ける (色と反転の替わり)
    pub fn with_color(mut self, color: bool) -> Ui {
        self.color = color;
        self
    }

    /// 現在選ばれているエージェント
    pub fn current_agent(&self) -> Agent {
        self.state().spec.agent
    }

    /// `--yes` モード向けに、TUI を開かず現在の選択状態から `Plan` を確定する (コマンドが PATH 不在なら `Err`)
    pub fn non_interactive_plan(&self) -> Result<Plan, String> {
        let st = self.state();
        let cmd = &st.spec.commands[st.cmd_field.cursor];
        if cmd.program.is_none() {
            return Err(format!(
                "{} が PATH に見つかりません ({})",
                cmd.label, cmd.note
            ));
        }
        Ok(self.plan())
    }

    fn state(&self) -> &AgentState {
        &self.states[self.active]
    }

    fn state_mut(&mut self) -> &mut AgentState {
        &mut self.states[self.active]
    }

    fn has_agent_field(&self) -> bool {
        self.agent_field.is_some()
    }

    /// コマンド / アカウント項目の位置 (固定モードは 0、エージェント選択モードは 1)
    fn cmd_field_index(&self) -> usize {
        usize::from(self.has_agent_field())
    }

    /// 引数の組 `part_idx` の項目の位置
    fn part_field_index(&self, part_idx: usize) -> usize {
        self.cmd_field_index() + 1 + part_idx
    }

    /// 現在の項目数
    fn field_count(&self) -> usize {
        self.cmd_field_index() + 1 + self.state().part_fields.len()
    }

    fn field(&self, idx: usize) -> &Field {
        if let Some(af) = &self.agent_field {
            match idx {
                0 => af,
                1 => &self.state().cmd_field,
                _ => &self.state().part_fields[idx - 2],
            }
        } else if idx == 0 {
            &self.state().cmd_field
        } else {
            &self.state().part_fields[idx - 1]
        }
    }

    fn field_mut(&mut self, idx: usize) -> &mut Field {
        if self.agent_field.is_some() {
            match idx {
                0 => self.agent_field.as_mut().expect("agent_field is Some"),
                1 => &mut self.state_mut().cmd_field,
                _ => &mut self.state_mut().part_fields[idx - 2],
            }
        } else if idx == 0 {
            &mut self.state_mut().cmd_field
        } else {
            &mut self.state_mut().part_fields[idx - 1]
        }
    }

    fn sync_active_agent(&mut self) {
        if let Some(af) = &self.agent_field {
            self.active = af.cursor;
        }
    }

    /// キーを 1 つ受ける
    pub fn handle(&mut self, key: Key) -> Outcome {
        self.notice = None;
        if matches!(key, Key::Esc | Key::Interrupt) {
            return Outcome::Cancel;
        }
        if self.input.is_some() {
            self.handle_input(key);
            return Outcome::Continue;
        }
        let at = self.at;
        let before = (at, self.field(at).cursor, self.active);
        match key {
            Key::Up | Key::Char('k') => {
                self.field_mut(at).step(false);
                self.sync_active_agent();
            }
            Key::Down | Key::Char('j') => {
                self.field_mut(at).step(true);
                self.sync_active_agent();
            }
            Key::Home => {
                self.field_mut(at).jump(false);
                self.sync_active_agent();
            }
            Key::End => {
                self.field_mut(at).jump(true);
                self.sync_active_agent();
            }
            Key::Left | Key::Char('h') => self.at = at.saturating_sub(1),
            Key::Right | Key::Char('l') => {
                self.at = (at + 1).min(self.field_count().saturating_sub(1));
            }
            Key::Char('+') => {
                self.open_extra_args();
                return Outcome::Continue;
            }
            Key::Enter => return self.enter(),
            _ => {}
        }
        // 値か項目が替わったら、打ち終えた直後ではない (端で動かなかったキーでは外さない)
        if (self.at, self.field(self.at).cursor, self.active) != before {
            self.just_typed = false;
        }
        Outcome::Continue
    }

    /// 一覧画面の `+` キーから追加引数 (`[+ args]`) の自由入力へ一発で移る
    fn open_extra_args(&mut self) {
        let Some((part_idx, opt_idx)) =
            self.state()
                .spec
                .parts
                .iter()
                .enumerate()
                .find_map(|(pi, part)| {
                    part.options
                        .iter()
                        .position(|o| {
                            matches!(
                                o.kind,
                                OptionKind::Input(InputSpec {
                                    format: InputFormat::ExtraArgs { .. },
                                    ..
                                })
                            )
                        })
                        .map(|oi| (pi, oi))
                })
        else {
            return;
        };
        let target = self.part_field_index(part_idx);
        let prev_cursor = self.field(target).cursor;
        self.shortcut_origin = Some((self.at, target, prev_cursor));
        self.at = target;
        self.field_mut(target).cursor = opt_idx;
        self.just_typed = false;
        self.begin_input();
    }

    /// 字を打つ間のキー
    fn handle_input(&mut self, key: Key) {
        let Some(text) = self.input.as_mut() else {
            return;
        };
        match key {
            Key::Char(c) if !c.is_control() => text.push(c),
            Key::Backspace | Key::Left if text.is_empty() => {
                self.input = None;
                if let Some((prev_at, target, prev_cursor)) = self.shortcut_origin.take() {
                    self.field_mut(target).cursor = prev_cursor;
                    self.at = prev_at;
                }
            }
            Key::Backspace => {
                text.pop();
            }
            Key::ClearLine => text.clear(),
            Key::Enter => self.commit_input(),
            _ => {}
        }
    }

    /// `part_idx` の現在カーソルにある選択肢の `InputSpec` (自由入力行でなければ None)
    fn input_spec(&self, part_idx: usize) -> Option<InputSpec> {
        let st = self.state();
        let cursor = st.part_fields[part_idx].cursor;
        match st.spec.parts[part_idx].options[cursor].kind {
            OptionKind::Input(spec) => Some(spec),
            OptionKind::Fixed(_) => None,
        }
    }

    /// 一覧で Enter を押したら何をするか (Enter の動きとキーの案内が同じ決め方を使う)
    fn enter_does(&self) -> EnterDoes {
        // 字を打つ行なら打ち始める (打ち終えた直後は起こす)
        if self.field(self.at).asks() && !self.just_typed {
            return EnterDoes::Type;
        }
        let command = &self.state().cmd_field;
        if !command.items[command.cursor].enabled {
            return EnterDoes::Refuse;
        }
        // 打つ値がまだ無ければ (名前の形を見せている)、起こさずにその項目で打ち始める
        for part_idx in 0..self.state().spec.parts.len() {
            if self.placeholder(part_idx) {
                return EnterDoes::TypeAt(part_idx);
            }
        }
        EnterDoes::Launch
    }

    /// 一覧で Enter
    fn enter(&mut self) -> Outcome {
        let does = self.enter_does();
        self.just_typed = false;
        match does {
            EnterDoes::Type => self.begin_input(),
            EnterDoes::Refuse => {
                let command = &self.state().cmd_field;
                let item = &command.items[command.cursor];
                self.notice = Some(format!("{} は選べません ({})", item.label, item.note));
                self.at = self.cmd_field_index();
            }
            EnterDoes::TypeAt(part_idx) => {
                let what = self.input_spec(part_idx).map_or("値", |spec| spec.what);
                self.at = self.part_field_index(part_idx);
                self.notice = Some(format!("{what}を入れてから起こします"));
                self.begin_input();
            }
            EnterDoes::Launch => return Outcome::Launch(self.plan()),
        }
        Outcome::Continue
    }

    /// 選んでいる項目の字を打ち始める (決めた字があれば、そこから)
    fn begin_input(&mut self) {
        let start = match self.field(self.at).kind {
            Kind::Part(part_idx) => self.state().decided[part_idx].clone(),
            Kind::Agent | Kind::Command => None,
        };
        self.input = Some(start.unwrap_or_default());
    }

    /// 打った字で決めて一覧へ戻る
    fn commit_input(&mut self) {
        let Some(raw) = self.input.clone() else {
            return;
        };
        if let Kind::Part(part_idx) = self.field(self.at).kind
            && let Some(spec) = self.input_spec(part_idx)
        {
            match spec.format {
                InputFormat::ModelFlag(_) => {
                    let text = raw.trim().to_string();
                    if let Err(why) = choice::model_ok(&text) {
                        self.notice = Some(why.to_string());
                        return;
                    }
                    self.state_mut().decided[part_idx] = Some(text);
                }
                InputFormat::RemoteControlNamed { fallback_cursor } => {
                    let text = raw.trim().to_string();
                    // 空のまま決めたら名前なし
                    if text.is_empty() {
                        let at = self.at;
                        self.field_mut(at).cursor = fallback_cursor;
                    } else {
                        self.state_mut().decided[part_idx] = Some(text);
                    }
                }
                InputFormat::ExtraArgs { fallback_cursor } => {
                    // 末尾エスケープ空白 (`foo\ `) を壊さないよう trim せずに分割する
                    match choice::split_args(&raw) {
                        Err(why) => {
                            self.notice = Some(why.to_string());
                            return;
                        }
                        Ok(tokens) if tokens.is_empty() => {
                            self.state_mut().decided[part_idx] = None;
                            let at = self.at;
                            self.field_mut(at).cursor = fallback_cursor;
                        }
                        Ok(_) => {
                            self.state_mut().decided[part_idx] = Some(raw);
                        }
                    }
                }
            }
        }
        self.input = None;
        self.shortcut_origin = None;
        self.just_typed = true;
    }

    /// 組 `part_idx` の字を今打っているか
    fn typing(&self, part_idx: usize) -> bool {
        self.input.is_some() && self.at == self.part_field_index(part_idx)
    }

    /// 字を打つ値の組の今の値。コマンド行に出すもの・起こさない名前の形かを、この 1 つで決める
    fn typed(&self, part_idx: usize) -> Typed {
        let st = self.state();
        if !st.part_fields[part_idx].asks() {
            return Typed::Listed;
        }
        let text = if self.typing(part_idx) {
            self.input.as_deref()
        } else {
            st.decided[part_idx].as_deref()
        };
        let keep_raw = self
            .input_spec(part_idx)
            .is_some_and(|s| matches!(s.format, InputFormat::ExtraArgs { .. }));
        let value = text.and_then(|t| {
            let trimmed = t.trim();
            if trimmed.is_empty() {
                None
            } else if keep_raw {
                Some(t.to_string())
            } else {
                Some(trimmed.to_string())
            }
        });
        match value {
            Some(t) => Typed::Text(t),
            None if self.typing(part_idx) => Typed::TypingEmpty,
            None => Typed::Placeholder,
        }
    }

    /// 組 `part_idx` が名前の形 (`<モデル名>`・`<名前>`・`<追加引数>`) を見せているか (この形では起こさない。引用せずに出す)
    fn placeholder(&self, part_idx: usize) -> bool {
        match self.typed(part_idx) {
            Typed::Placeholder => true,
            // モデルは打っている間に字が空でも名前の形を見せる (Remote Control は名前なし、追加引数は `[+ args]` を見せる)
            Typed::TypingEmpty => self
                .input_spec(part_idx)
                .is_some_and(|s| matches!(s.format, InputFormat::ModelFlag(_))),
            Typed::Listed | Typed::Text(_) => false,
        }
    }

    /// コマンド行へそのまま (引用せず) 出すプレビュー状態か (プレースホルダ、または入力途中で未閉じ引用等の追加引数)
    fn unquoted_preview(&self, part_idx: usize) -> bool {
        if self.placeholder(part_idx) {
            return true;
        }
        if self.typing(part_idx)
            && self
                .input_spec(part_idx)
                .is_some_and(|s| matches!(s.format, InputFormat::ExtraArgs { .. }))
            && let Typed::Text(raw) = self.typed(part_idx)
        {
            return choice::split_args(&raw).is_err();
        }
        false
    }

    /// 組 `part_idx` の今の引数 (付けないなら空)
    fn part_args(&self, part_idx: usize) -> Vec<String> {
        let st = self.state();
        let cursor = st.part_fields[part_idx].cursor;
        match &st.spec.parts[part_idx].options[cursor].kind {
            OptionKind::Fixed(args) => args.clone(),
            OptionKind::Input(spec) => match (spec.format, self.typed(part_idx)) {
                (InputFormat::ModelFlag(flag), Typed::Text(t)) => vec![flag.to_string(), t],
                (InputFormat::ModelFlag(flag), _) => {
                    vec![flag.to_string(), spec.placeholder.to_string()]
                }
                (InputFormat::RemoteControlNamed { .. }, Typed::Text(n)) => {
                    vec![format!("--remote-control={n}")]
                }
                (InputFormat::RemoteControlNamed { .. }, Typed::TypingEmpty) => {
                    vec!["--remote-control=".to_string()]
                }
                (InputFormat::RemoteControlNamed { .. }, _) => {
                    vec![format!("--remote-control={}", spec.placeholder)]
                }
                (InputFormat::ExtraArgs { .. }, Typed::Text(raw)) => {
                    choice::split_args(&raw).unwrap_or_else(|_| vec![raw])
                }
                (InputFormat::ExtraArgs { .. }, Typed::TypingEmpty) => Vec::new(),
                (InputFormat::ExtraArgs { .. }, _) => vec![spec.placeholder.to_string()],
            },
        }
    }

    /// 起こすもの (今のコマンド行から灰色の括弧を外したもの。透過引数 → `[+ args]` → `--prompt` の順)
    fn plan(&self) -> Plan {
        let st = self.state();
        let cmd = &st.spec.commands[st.cmd_field.cursor];
        let mut args: Vec<OsString> = Vec::new();
        for (part_idx, part) in st.spec.parts.iter().enumerate() {
            if !part.is_extra_args() {
                args.extend(self.part_args(part_idx).into_iter().map(OsString::from));
            }
        }
        args.extend(self.extra.iter().cloned());
        for (part_idx, part) in st.spec.parts.iter().enumerate() {
            if part.is_extra_args() {
                args.extend(self.part_args(part_idx).into_iter().map(OsString::from));
            }
        }
        if let Some(p) = &self.prompt {
            args.extend(
                choice::prompt_args(st.spec.agent, p)
                    .into_iter()
                    .map(OsString::from),
            );
        }
        Plan {
            name: cmd.label.clone(),
            // 選べるのは見つけたものだけ。念のため、無ければ名前で起こす (unix は PATH で探す)
            program: cmd
                .program
                .clone()
                .unwrap_or_else(|| PathBuf::from(&cmd.label)),
            shown: quote::command_line(&cmd.label, &args),
            args,
        }
    }

    /// キーの案内 (Enter で打ち始めるなら、そう出す)
    fn help(&self) -> &'static str {
        if self.input.is_some() {
            return HELP_INPUT;
        }
        let asks_args = |part_idx: usize| {
            self.input_spec(part_idx)
                .is_some_and(|s| matches!(s.format, InputFormat::ExtraArgs { .. }))
        };
        match self.enter_does() {
            EnterDoes::Type => {
                if let Kind::Part(part_idx) = self.field(self.at).kind
                    && asks_args(part_idx)
                {
                    HELP_ASKS_ARGS
                } else {
                    HELP_ASKS_NAME
                }
            }
            EnterDoes::TypeAt(part_idx) => {
                if asks_args(part_idx) {
                    HELP_ASKS_ARGS
                } else {
                    HELP_ASKS_NAME
                }
            }
            EnterDoes::Refuse | EnterDoes::Launch => HELP,
        }
    }

    /// コマンド行の塊 (項目ごと。透過引数は `[+ args]` の直前、`--prompt` は直後にそれぞれ 1 つの塊) と見せ方。
    /// 並び・引用・制御文字の見せ方は起こす行 (`Plan::shown`) と同じ
    fn segments(&self) -> Vec<(String, Style)> {
        let style = |i: usize, absent: bool| {
            if i == self.at {
                Style::Selected
            } else if absent {
                Style::Absent
            } else {
                Style::Command
            }
        };
        let words = |args: &[String]| {
            args.iter()
                .map(|a| quote::word(a))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let push_part = |segments: &mut Vec<(String, Style)>, part_idx: usize, part: &PartSpec| {
            let args = self.part_args(part_idx);
            let idx = self.part_field_index(part_idx);
            segments.push(if args.is_empty() {
                (format!("[{}]", part.absent_flag), style(idx, true))
            } else if self.unquoted_preview(part_idx) {
                // 名前の形や入力途中の未閉じ引用は引用しない (起こさない。打つ所だと分かるように)
                (args.join(" "), style(idx, false))
            } else {
                (words(&args), style(idx, false))
            });
        };
        let st = self.state();
        let cmd = &st.spec.commands[st.cmd_field.cursor];
        let cmd_selected =
            self.at == self.cmd_field_index() || (self.has_agent_field() && self.at == 0);
        let cmd_style = if cmd_selected {
            Style::Selected
        } else {
            Style::Command
        };
        let mut segments = vec![(quote::word(&cmd.label), cmd_style)];
        for (part_idx, part) in st.spec.parts.iter().enumerate() {
            if !part.is_extra_args() {
                push_part(&mut segments, part_idx, part);
            }
        }
        if !self.extra.is_empty() {
            let extra: Vec<String> = self
                .extra
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            segments.push((words(&extra), Style::Command));
        }
        for (part_idx, part) in st.spec.parts.iter().enumerate() {
            if part.is_extra_args() {
                push_part(&mut segments, part_idx, part);
            }
        }
        if let Some(p) = &self.prompt {
            let pargs = choice::prompt_args(st.spec.agent, p);
            segments.push((words(&pargs), Style::Command));
        }
        segments
            .into_iter()
            .map(|(text, style)| {
                let text = quote::visible(&text);
                if style == Style::Selected && !self.color {
                    (format!("{{{text}}}"), style)
                } else {
                    (text, style)
                }
            })
            .collect()
    }

    /// 選択肢 `i` に添える説明 (字を打つ行で、打つ値を決めてあれば、その値)
    fn note(&self, field: &Field, i: usize) -> String {
        let item = &field.items[i];
        let st = self.state();
        if item.asks
            && let Kind::Part(part_idx) = field.kind
            && let Some(val) = &st.decided[part_idx]
        {
            if let OptionKind::Input(spec) = st.spec.parts[part_idx].options[i].kind
                && matches!(spec.format, InputFormat::RemoteControlNamed { .. })
            {
                return format!("--remote-control={val}");
            }
            return val.clone();
        }
        item.note.clone()
    }

    /// 選択肢の一覧の行 (全部)
    fn item_lines(&self, field: &Field) -> Vec<Line> {
        let label_width = field
            .items
            .iter()
            .map(|i| width(&i.label))
            .max()
            .unwrap_or(0);
        let mut lines = Vec::new();
        for (i, item) in field.items.iter().enumerate() {
            let current = i == field.cursor;
            let label_style = match (item.enabled, current) {
                (false, _) => Style::Disabled,
                (true, true) => Style::Current,
                (true, false) => Style::Plain,
            };
            let marker_style = if current {
                Style::Current
            } else {
                Style::Plain
            };
            let mut spans = vec![
                span(if current { "> " } else { "  " }, marker_style),
                span(pad(&item.label, label_width), label_style),
            ];
            let note = self.note(field, i);
            // 既定の印は説明より前に置く (狭い端末で行の後ろが切れても見える)。説明のそろえのため、ほかの行は同じ幅の空白
            if i == field.default {
                spans.push(span(DEFAULT_MARK, Style::DefaultMark));
            } else if !note.is_empty() {
                spans.push(span(" ".repeat(width(DEFAULT_MARK)), Style::Plain));
            }
            if !note.is_empty() {
                let note_style = if item.enabled {
                    Style::Dim
                } else {
                    Style::Disabled
                };
                spans.push(span(format!("  {note}"), note_style));
            }
            lines.push(Line::of(spans));
        }
        lines
    }

    /// 字を打つ間の行 (打つ行と案内)。打つ行の桁 (端末のカーソルを置く所) も返す
    fn input_lines(&self, text: &str) -> (Vec<Line>, usize) {
        let (prompt, hint) = match self.field(self.at).kind {
            Kind::Part(part_idx) => self
                .input_spec(part_idx)
                .map_or(("  値: ", ""), |spec| (spec.prompt, spec.hint)),
            Kind::Agent | Kind::Command => ("  値: ", ""),
        };
        let shown = quote::visible(text);
        let col = width(prompt) + width(&shown);
        let lines = vec![
            Line::of(vec![
                span(prompt, Style::Plain),
                span(shown, Style::Current),
            ]),
            Line::of(vec![span(hint, Style::Dim)]),
        ];
        (lines, col)
    }

    /// 一番長い一覧の行の数 (項目やエージェントを移っても枠の行の数を変えないように、全状態の最大行数まで空行で埋める)
    fn tallest(&self) -> usize {
        let agent_len = self.agent_field.as_ref().map_or(0, |af| af.items.len());
        let state_max = self
            .states
            .iter()
            .flat_map(|st| {
                std::iter::once(st.cmd_field.items.len())
                    .chain(st.part_fields.iter().map(|f| f.items.len()))
            })
            .max()
            .unwrap_or(0);
        agent_len.max(state_max).max(2)
    }

    /// 描く中身。`cols` は 1 行に書ける桁 (コマンド行はこの幅で折り返す。ほかの行は term が切る)、`rows` は端末の行の数。
    /// 収まらなければ、一覧の下の空行・項目の名前と上の空行 (一番長い一覧が全部収まるときだけ出す)・一覧が読めない知らせを外し、
    /// 一覧はカーソルの行が見える所だけにする (見出し・コマンド行・1 回だけの知らせ・カーソルの行 (字を打つ間は打つ行) は残す)。
    /// どの項目でも同じ決め方なので、項目を移っても枠の行の数は変わらない
    pub fn frame(&self, cols: usize, rows: usize) -> Frame {
        let cols = cols.max(4);
        let rows = rows.max(1);
        let title_text = if self.has_agent_field() {
            "agent-selector"
        } else {
            self.state().spec.agent.title()
        };
        let title = Line::of(vec![
            span(title_text, Style::Title),
            span("   ", Style::Plain),
            span(self.help(), Style::Dim),
        ]);
        let warnings: Vec<Line> = self
            .state()
            .spec
            .warnings
            .iter()
            .map(|w| {
                Line::of(vec![span(
                    format!("  ! {}", quote::visible(w)),
                    Style::Warn,
                )])
            })
            .collect();
        let command: Vec<Line> = wrap(&self.segments(), cols - 2)
            .into_iter()
            .enumerate()
            .map(|(i, spans)| {
                let mut line = vec![span(if i == 0 { "$ " } else { "  " }, Style::Dim)];
                line.extend(spans);
                Line::of(line)
            })
            .collect();
        let notice = self
            .notice
            .as_ref()
            .map(|n| Line::of(vec![span(format!("  {}", quote::visible(n)), Style::Warn)]));
        let field = self.field(self.at);
        // 一覧 (字を打つ間は打つ行と案内) と、見えていなければならない行
        let (body, focus, input_col) = match &self.input {
            Some(text) => {
                let (lines, col) = self.input_lines(text);
                (lines, 0, Some(col))
            }
            None => (self.item_lines(field), field.cursor, None),
        };
        let mut room = rows.saturating_sub(1 + command.len() + usize::from(notice.is_some()));
        // 収まらなければ、一覧が読めない知らせを外す (一覧の 1 行は残す)
        let show_warnings = room > warnings.len();
        if show_warnings {
            room -= warnings.len();
        }
        // 間の空行 (知らせがあれば知らせの行) と項目の名前は、一番長い一覧が全部収まるときだけ (項目ごとに決めると、項目を移った
        // ときに枠の高さが変わる)
        let tallest = self.tallest();
        let deco_rows = usize::from(notice.is_none()) + 1;
        let deco = room >= deco_rows + tallest;
        if deco {
            room -= deco_rows;
        }
        // カーソルの行が見える所 (下へ動かしたらカーソルを一番下に)
        let shown = room.clamp(1, body.len().max(1));
        let start = (focus + 1)
            .saturating_sub(shown)
            .min(body.len().saturating_sub(shown));
        let body: Vec<Line> = body.into_iter().skip(start).take(shown).collect();
        // 項目を移っても枠の行の数が変わらないように、一番長い一覧の行の数 (入らなければ入るだけ) まで空行で埋める
        let pad = tallest.min(room).saturating_sub(body.len());
        let mut lines = vec![title];
        if show_warnings {
            lines.extend(warnings);
        }
        lines.extend(command);
        match notice {
            Some(n) => lines.push(n),
            None if deco => lines.push(Line::default()),
            None => {}
        }
        if deco {
            lines.push(Line::of(vec![span(
                format!("  {}", field.title),
                Style::Dim,
            )]));
        }
        let cursor = input_col.map(|col| (lines.len(), col.min(cols)));
        lines.extend(body);
        lines.extend(std::iter::repeat_n(Line::default(), pad));
        Frame { lines, cursor }
    }
}

/// 塊を `width` 桁ずつの行に分ける (空白で切れるなら空白で。1 語が幅を超えれば字の境で切る。日本語の字は 2 桁)。塊の見せ方は
/// 折り返した先でも保つ。塊の中の空白はその塊の見せ方、塊と塊の間の空白はコマンド行の見せ方にする (選んでいる項目の塊が途切れずに見える)
fn wrap(segments: &[(String, Style)], width: usize) -> Vec<Vec<Span>> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut line: Vec<Span> = Vec::new();
    let mut used = 0;
    for (text, style) in segments {
        for (i, word) in text.split(' ').enumerate() {
            let gap = if i == 0 { Style::Command } else { *style };
            let need = UnicodeWidthStr::width(word);
            if used > 0 && used + 1 + need <= width {
                push(&mut line, " ", gap);
                push(&mut line, word, *style);
                used += 1 + need;
                continue;
            }
            if used > 0 {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            // 1 語が幅を超えれば字の境で切る
            for c in word.chars() {
                let w = c.width().unwrap_or(0);
                if used + w > width && used > 0 {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }
                let mut buf = [0; 4];
                push(&mut line, c.encode_utf8(&mut buf), *style);
                used += w;
            }
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}
