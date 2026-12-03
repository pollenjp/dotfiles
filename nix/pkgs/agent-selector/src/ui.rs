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
//! 項目はコマンド行の区切りで、先頭がコマンド / アカウント、後ろが `AgentSpec::parts` の並び (末尾に共通の `[+ args]` 項目を置く)。
//! 選んでいる項目は、コマンド行の中のその部分の見せ方を変える (`Style::Selected`。色を付けないときは字の前後に `{` `}` を付ける)。
//! 項目の値は一覧のカーソルそのもので、動かせばすぐコマンド行に出る (決める操作は無い)。どの項目も既定に「(既定)」の印を付け、
//! カーソルの初めの位置は既定なので、打ってすぐ Enter で既定のまま起こす。付けない値はコマンド行に灰色の括弧 (`[--effort]`・`[--model]`・
//! `[+ args]` 等) で出し、CLI には渡さない。第 2 引数以降の透過引数は `[+ args]` の直前にそのまま出す (項目にはしない)。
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
    self, Agent, AgentSpec, CommandOption, InputFormat, InputSpec, OptionKind, PartSpec,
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

/// コマンドの項目の位置 (一番左)
const COMMAND: usize = 0;

/// 引数の組 `part_idx` の項目の位置 (コマンドの後ろに `parts` の並び)
fn field_index(part_idx: usize) -> usize {
    1 + part_idx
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

/// 選ぶ画面。
pub struct Ui {
    agent: Agent,
    /// 項目 (コマンド行の並び)
    fields: Vec<Field>,
    /// 選んでいる項目
    at: usize,
    /// 字を打っている間の字 (選んでいる項目の打つ値)
    input: Option<String>,
    /// `+` ショートカットで入力に入ったときの戻り先 `(元の項目, 移動先の項目, 移動先の元のカーソル)`
    shortcut_origin: Option<(usize, usize, usize)>,
    /// 各 part で手で打って決めた値
    decided: Vec<Option<String>>,
    /// 打ち終えた直後か (次の Enter は打ち直さずに起こす。値を選ぶ・項目を移るキーで外れる)
    just_typed: bool,
    /// コマンドの選択肢
    commands: Vec<CommandOption>,
    /// 引数項目の仕様
    parts: Vec<PartSpec>,
    /// 第 2 引数以降の透過引数
    extra: Vec<OsString>,
    /// 一覧が読めなかったなどの知らせ (いつも上に出す)
    warnings: Vec<String>,
    /// 1 回だけの知らせ (選べないコマンドで Enter など。次のキーで消す)
    notice: Option<String>,
    /// 色を付けるか (付けないなら、コマンド行の選んでいる項目の前後に `{` `}` を付ける)
    color: bool,
}

impl Ui {
    /// `spec` (エージェント仕様) と `extra` (透過引数) で作る
    pub fn new(spec: AgentSpec, extra: Vec<OsString>) -> Ui {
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
        let mut fields = vec![Field::new(Kind::Command, spec.command_title, cmd_items, 0)];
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
            fields.push(Field::new(Kind::Part(i), part.title, items, part.default));
        }
        let at = spec.initial_field.min(fields.len().saturating_sub(1));
        let decided = vec![None; spec.parts.len()];
        Ui {
            agent: spec.agent,
            fields,
            at,
            input: None,
            shortcut_origin: None,
            decided,
            just_typed: false,
            commands: spec.commands,
            parts: spec.parts,
            extra,
            warnings: spec.warnings,
            notice: None,
            color: true,
        }
    }

    /// 色を付けるか (既定は付ける)。付けないなら、コマンド行の選んでいる項目の前後に `{` `}` を付ける (色と反転の替わり)
    pub fn with_color(mut self, color: bool) -> Ui {
        self.color = color;
        self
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
        let before = (at, self.fields[at].cursor);
        match key {
            Key::Up | Key::Char('k') => self.fields[at].step(false),
            Key::Down | Key::Char('j') => self.fields[at].step(true),
            Key::Home => self.fields[at].jump(false),
            Key::End => self.fields[at].jump(true),
            Key::Left | Key::Char('h') => self.at = at.saturating_sub(1),
            Key::Right | Key::Char('l') => self.at = (at + 1).min(self.fields.len() - 1),
            Key::Char('+') => {
                self.open_extra_args();
                return Outcome::Continue;
            }
            Key::Enter => return self.enter(),
            _ => {}
        }
        // 値か項目が替わったら、打ち終えた直後ではない (端で動かなかったキーでは外さない)
        if (self.at, self.fields[self.at].cursor) != before {
            self.just_typed = false;
        }
        Outcome::Continue
    }

    /// 一覧画面の `+` キーから追加引数 (`[+ args]`) の自由入力へ一発で移る
    fn open_extra_args(&mut self) {
        let Some((part_idx, opt_idx)) = self.parts.iter().enumerate().find_map(|(pi, part)| {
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
        }) else {
            return;
        };
        let target = field_index(part_idx);
        let prev_cursor = self.fields[target].cursor;
        self.shortcut_origin = Some((self.at, target, prev_cursor));
        self.at = target;
        self.fields[target].cursor = opt_idx;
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
                    self.fields[target].cursor = prev_cursor;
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
        let cursor = self.fields[field_index(part_idx)].cursor;
        match self.parts[part_idx].options[cursor].kind {
            OptionKind::Input(spec) => Some(spec),
            OptionKind::Fixed(_) => None,
        }
    }

    /// 一覧で Enter を押したら何をするか (Enter の動きとキーの案内が同じ決め方を使う)
    fn enter_does(&self) -> EnterDoes {
        // 字を打つ行なら打ち始める (打ち終えた直後は起こす)
        if self.fields[self.at].asks() && !self.just_typed {
            return EnterDoes::Type;
        }
        let command = &self.fields[COMMAND];
        if !command.items[command.cursor].enabled {
            return EnterDoes::Refuse;
        }
        // 打つ値がまだ無ければ (名前の形を見せている)、起こさずにその項目で打ち始める
        for part_idx in 0..self.parts.len() {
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
                let command = &self.fields[COMMAND];
                let item = &command.items[command.cursor];
                self.notice = Some(format!("{} は選べません ({})", item.label, item.note));
                self.at = COMMAND;
            }
            EnterDoes::TypeAt(part_idx) => {
                let what = self.input_spec(part_idx).map_or("値", |spec| spec.what);
                self.at = field_index(part_idx);
                self.notice = Some(format!("{what}を入れてから起こします"));
                self.begin_input();
            }
            EnterDoes::Launch => return Outcome::Launch(self.plan()),
        }
        Outcome::Continue
    }

    /// 選んでいる項目の字を打ち始める (決めた字があれば、そこから)
    fn begin_input(&mut self) {
        let start = match self.fields[self.at].kind {
            Kind::Part(part_idx) => self.decided[part_idx].clone(),
            Kind::Command => None,
        };
        self.input = Some(start.unwrap_or_default());
    }

    /// 打った字で決めて一覧へ戻る
    fn commit_input(&mut self) {
        let Some(raw) = self.input.clone() else {
            return;
        };
        if let Kind::Part(part_idx) = self.fields[self.at].kind
            && let Some(spec) = self.input_spec(part_idx)
        {
            match spec.format {
                InputFormat::ModelFlag(_) => {
                    let text = raw.trim().to_string();
                    if let Err(why) = choice::model_ok(&text) {
                        self.notice = Some(why.to_string());
                        return;
                    }
                    self.decided[part_idx] = Some(text);
                }
                InputFormat::RemoteControlNamed { fallback_cursor } => {
                    let text = raw.trim().to_string();
                    // 空のまま決めたら名前なし
                    if text.is_empty() {
                        self.fields[self.at].cursor = fallback_cursor;
                    } else {
                        self.decided[part_idx] = Some(text);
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
                            self.decided[part_idx] = None;
                            self.fields[self.at].cursor = fallback_cursor;
                        }
                        Ok(_) => {
                            self.decided[part_idx] = Some(raw);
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
        self.input.is_some() && self.at == field_index(part_idx)
    }

    /// 字を打つ値の組の今の値。コマンド行に出すもの・起こさない名前の形かを、この 1 つで決める
    fn typed(&self, part_idx: usize) -> Typed {
        if !self.fields[field_index(part_idx)].asks() {
            return Typed::Listed;
        }
        let text = if self.typing(part_idx) {
            self.input.as_deref()
        } else {
            self.decided[part_idx].as_deref()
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
        let cursor = self.fields[field_index(part_idx)].cursor;
        match &self.parts[part_idx].options[cursor].kind {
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

    /// 起こすもの (今のコマンド行から灰色の括弧を外したもの。透過引数の後ろに `[+ args]` を並べる)
    fn plan(&self) -> Plan {
        let cmd = &self.commands[self.fields[COMMAND].cursor];
        let mut args: Vec<OsString> = Vec::new();
        for (part_idx, part) in self.parts.iter().enumerate() {
            if !part.is_extra_args() {
                args.extend(self.part_args(part_idx).into_iter().map(OsString::from));
            }
        }
        args.extend(self.extra.iter().cloned());
        for (part_idx, part) in self.parts.iter().enumerate() {
            if part.is_extra_args() {
                args.extend(self.part_args(part_idx).into_iter().map(OsString::from));
            }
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
                if let Kind::Part(part_idx) = self.fields[self.at].kind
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

    /// コマンド行の塊 (項目ごと。透過引数は `[+ args]` の直前に 1 つの塊) と見せ方。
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
            let idx = field_index(part_idx);
            segments.push(if args.is_empty() {
                (format!("[{}]", part.absent_flag), style(idx, true))
            } else if self.unquoted_preview(part_idx) {
                // 名前の形や入力途中の未閉じ引用は引用しない (起こさない。打つ所だと分かるように)
                (args.join(" "), style(idx, false))
            } else {
                (words(&args), style(idx, false))
            });
        };
        let cmd = &self.commands[self.fields[COMMAND].cursor];
        let mut segments = vec![(quote::word(&cmd.label), style(COMMAND, false))];
        for (part_idx, part) in self.parts.iter().enumerate() {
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
        for (part_idx, part) in self.parts.iter().enumerate() {
            if part.is_extra_args() {
                push_part(&mut segments, part_idx, part);
            }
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
        if item.asks
            && let Kind::Part(part_idx) = field.kind
            && let Some(val) = &self.decided[part_idx]
        {
            if let OptionKind::Input(spec) = self.parts[part_idx].options[i].kind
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
        let (prompt, hint) = match self.fields[self.at].kind {
            Kind::Part(part_idx) => self
                .input_spec(part_idx)
                .map_or(("  値: ", ""), |spec| (spec.prompt, spec.hint)),
            Kind::Command => ("  値: ", ""),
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

    /// 一番長い一覧の行の数 (項目を移っても枠の行の数を変えないように、一覧の下をこの数まで空行で埋める)
    fn tallest(&self) -> usize {
        self.fields
            .iter()
            .map(|f| f.items.len())
            .max()
            .unwrap_or(0)
            .max(2)
    }

    /// 描く中身。`cols` は 1 行に書ける桁 (コマンド行はこの幅で折り返す。ほかの行は term が切る)、`rows` は端末の行の数。
    /// 収まらなければ、一覧の下の空行・項目の名前と上の空行 (一番長い一覧が全部収まるときだけ出す)・一覧が読めない知らせを外し、
    /// 一覧はカーソルの行が見える所だけにする (見出し・コマンド行・1 回だけの知らせ・カーソルの行 (字を打つ間は打つ行) は残す)。
    /// どの項目でも同じ決め方なので、項目を移っても枠の行の数は変わらない
    pub fn frame(&self, cols: usize, rows: usize) -> Frame {
        let cols = cols.max(4);
        let rows = rows.max(1);
        let title = Line::of(vec![
            span(self.agent.title(), Style::Title),
            span("   ", Style::Plain),
            span(self.help(), Style::Dim),
        ]);
        let warnings: Vec<Line> = self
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
        let field = &self.fields[self.at];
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
