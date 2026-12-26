//! 端末の画面の一番下で答えを待っている、選択肢つきの確認を読む。
//!
//! 自動で答えてよいのは、エージェントが起動の直後に出す「フォルダの信頼の確認」だけなので、次の全部が揃ったときだけ
//! [`Dialog::Trust`] を返す。1 つでも欠けたら [`Dialog::Other`] (答えてはいけない) にする:
//!
//! - 選択肢の組のすぐ上に、フォルダを信頼するかを問う文がある
//! - その CLI の肯定の選択肢 ([`yes_labels`]) がちょうど 1 つあり、ほかの選択肢もある
//! - 選択のカーソルがちょうど 1 つあり、肯定の選択肢はそこか、その下にある
//!
//! 見るのは一番下の選択肢の組だけ。答え終わって上に残った確認や、会話に引用された確認は、下に入力欄・shell の行・別の文がある。
//! 終わった直後で字だけが残っている画面は、画面からは見分けられない (答える側が、エージェントの報告と前面のプログラムも見る)。
//!
//! 文言は版ごとに変わる (`screens.rs` の見本)。知らない文言は答えない側に倒れるので、新しい版で止まったら、実物の画面を見本に足して
//! から文言を足す。

use pjp_core::hub_config::HubCli;

/// 答えを待っている確認。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    /// フォルダの信頼の確認。肯定の選択肢が、カーソルの `down` 個下にある (0 ならもう選んでいる)。
    Trust { down: usize },
    /// ほかの確認か、どれを選んでいるかを画面から決められない信頼の確認。
    Other,
}

/// 選択のカーソルの字 (入力欄の頭にも使われる)。
const CURSORS: [char; 3] = ['>', '❯', '›'];

/// 選択肢の組の下に出てよい行の数 (操作の案内と statusline。狭い画面では案内が折り返す)。
const MAX_TRAILING_ROWS: usize = 4;

/// 番号の無い選択肢の文言が折り返してよい行の数。
const MAX_LABEL_ROWS: usize = 3;

/// `cli` が信頼の確認で出す、肯定の選択肢の文言 (小文字)。
fn yes_labels(cli: HubCli) -> &'static [&'static str] {
    match cli {
        HubCli::Claude => &[
            "yes, i trust this folder",
            "yes, i trust this repository",
            "yes, i trust this folder and its repository",
            "yes, proceed",
        ],
        HubCli::Agy => &[
            "yes, i trust this folder",
            "yes, i trust this project",
            "yes, i trust this workspace",
        ],
        HubCli::Codex => &[
            "trust and continue",
            "yes, continue",
            "yes, allow codex to work in this folder without asking for approval",
        ],
    }
}

/// 番号の無い選択肢を見分けるための、否定の選択肢の文言 (小文字)。
const NO_LABELS: [&str; 6] = ["no, exit", "no, quit", "no", "exit", "quit", "cancel"];

/// `text` (小文字・空白 1 つ区切り) に、フォルダを信頼するかを問う文があるか。
fn asks_trust(text: &str) -> bool {
    const HEADS: [&str; 3] = [
        "trust this ",
        "trust the contents of this ",
        "trust the files in this ",
    ];
    const NOUNS: [&str; 5] = [
        "folder?",
        "directory?",
        "project?",
        "repository?",
        "workspace?",
    ];
    HEADS.iter().any(|head| {
        text.match_indices(head)
            .any(|(i, _)| NOUNS.iter().any(|n| text[i + head.len()..].starts_with(n)))
    }) || text.contains("is this a project you created or one you trust?")
        || text.contains("allow codex to work in this folder without asking for approval")
}

/// 操作の案内か (`enter to confirm · esc to cancel` など)。
fn is_key_hint(text: &str) -> bool {
    const VERBS: [&str; 5] = ["confirm", "select", "continue", "submit", "choose"];
    let mut words = text.split(|c: char| !c.is_ascii_alphanumeric());
    words.any(|w| w == "enter") && words.any(|w| VERBS.contains(&w))
}

/// PowerShell か cmd の入力待ちの行 (`PS C:\…>`・`C:\…>`) か。
fn is_windows_shell_prompt(text: &str) -> bool {
    let path = text.strip_prefix("PS ").unwrap_or(text);
    super::is_windows_path(path) && path.contains('>')
}

/// 画面の一番下で答えを待っている確認を読む。選択肢つきの確認が出ていなければ None。
pub fn read(cli: HubCli, screen: &str) -> Option<Dialog> {
    let rows: Vec<Option<Row<'_>>> = screen.lines().map(Row::parse).collect();
    let is_anchor = |r: &Option<Row<'_>>| r.as_ref().is_some_and(|r| r.is_anchor(cli));

    // 一番下の選択肢を含む、空行で区切られたひとかたまり
    let anchor = rows.iter().rposition(is_anchor)?;
    let start = rows[..anchor]
        .iter()
        .rposition(Option::is_none)
        .map_or(0, |i| i + 1);
    let group: Vec<&Row<'_>> = rows[start..].iter().map_while(Option::as_ref).collect();
    let block = Block::around(cli, &group, anchor - start)?;

    let below: Vec<&Row<'_>> = rows[start + block.end..].iter().flatten().collect();
    if below.len() > MAX_TRAILING_ROWS || below.iter().any(|r| is_windows_shell_prompt(r.text)) {
        return None;
    }
    let hinted = is_key_hint(&join(below.iter().map(|r| r.text)));

    // 問いは、1 つ上の選択肢 (か入力欄) までの間にあるものだけを見る
    let top = start + block.start;
    let above = rows[..top].iter().rposition(is_anchor).map_or(0, |i| i + 1);
    let asked = asks_trust(&join(rows[above..top].iter().flatten().map(|r| r.text)));
    if asked && let Some(down) = block.steps_to_yes() {
        return Some(Dialog::Trust { down });
    }
    block
        .waits_for_answer(asked, hinted)
        .then_some(Dialog::Other)
}

/// 画面の 1 行 (枠と前後の空白を除いたもの)。空の行は持たない。
#[derive(Debug, Clone, Copy)]
struct Row<'a> {
    text: &'a str,
    /// カーソルと番号を除いた残り。
    label: &'a str,
    /// `label` の始まる桁 (画面の左端から数えた字数)。
    col: usize,
    cursor: bool,
    number: Option<u32>,
}

impl<'a> Row<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let edge = |c: char| c.is_whitespace() || is_frame(c);
        let from_text = line.trim_start_matches(edge);
        let text = from_text.trim_end_matches(edge);
        if text.is_empty() {
            return None;
        }
        let after_cursor = text
            .strip_prefix(CURSORS)
            .filter(|r| r.is_empty() || r.starts_with(char::is_whitespace));
        let rest = after_cursor.unwrap_or(text).trim_start();
        let (number, label) = split_number(rest).map_or((None, rest), |(n, l)| (Some(n), l));
        let label_at = line.len() - from_text.len() + text.len() - label.len();
        Some(Self {
            text,
            label,
            col: line[..label_at].chars().count(),
            cursor: after_cursor.is_some(),
            number,
        })
    }

    /// 選択肢の組の目印になる行か。否定の文言だけの行は、折り返した案内 (`cancel` の 1 語など) かもしれないので、目印にしない。
    fn is_anchor(&self, cli: HubCli) -> bool {
        self.cursor
            || self.number.is_some()
            || yes_labels(cli).contains(&join([self.label]).as_str())
    }
}

/// `1. ラベル`・`1) ラベル` を番号とラベルに分ける。
fn split_number(text: &str) -> Option<(u32, &str)> {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = text[digits..].strip_prefix(['.', ')'])?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some((text[..digits].parse().ok()?, rest.trim_start()))
}

/// 枠の線・塗りの字 (罫線とブロック要素)。
fn is_frame(c: char) -> bool {
    ('\u{2500}'..='\u{259F}').contains(&c)
}

/// 行を空白 1 つでつなぎ、小文字にする (折り返しと字下げの違いを消す)。
fn join<'a>(rows: impl IntoIterator<Item = &'a str>) -> String {
    rows.into_iter()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// 選択肢 1 つ (折り返した行を含む)。
#[derive(Debug, Clone, Copy)]
struct Item {
    /// 信頼の確認の、肯定の選択肢。
    yes: bool,
    /// 文言か番号から、選択肢と分かる (カーソルだけなら、入力欄かもしれない)。
    sure: bool,
    cursor: bool,
    number: Option<u32>,
    col: usize,
    rows: usize,
}

/// 選択肢の組。`start`・`end` は、渡したかたまりの中の行の範囲 (`end` は含まない)。
#[derive(Debug, Default)]
struct Block {
    items: Vec<Item>,
    start: usize,
    end: usize,
    /// 選択肢と同じ字下げの、選択肢として読めない行があった。
    unknown_row: bool,
}

impl Block {
    /// `group` (空行を挟まない行) の中の、`anchor` の行を含む組を読む。1 つのかたまりに 2 つの組が続いていることもある。
    fn around(cli: HubCli, group: &[&Row<'_>], anchor: usize) -> Option<Self> {
        let numbered = group[anchor].number.is_some();
        let mut block = Self::default();
        let mut i = 0;
        while i < group.len() {
            if let Some(item) = Item::at(cli, &group[i..], numbered) {
                if block.items.is_empty() {
                    block.start = i;
                }
                i += item.rows;
                block.items.push(item);
                block.end = i;
            } else if (block.items.last()).is_some_and(|last| group[i].col >= last.col) {
                block.unknown_row = true;
                i += 1;
                block.end = i;
            } else if block.end > anchor {
                // 字下げが戻ったら、選択肢は終わって操作の案内
                break;
            } else {
                block = Self::default();
                i += 1;
            }
        }
        (block.start <= anchor && anchor < block.end).then_some(block)
    }

    /// カーソルから肯定の選択肢まで、いくつ下か。画面から決められなければ None。
    fn steps_to_yes(&self) -> Option<usize> {
        let only = |pick: fn(&Item) -> bool| {
            let mut found = (0..self.items.len()).filter(|i| pick(&self.items[*i]));
            found.next().filter(|_| found.next().is_none())
        };
        let (yes, cursor) = (only(|it| it.yes)?, only(|it| it.cursor)?);
        if self.unknown_row || self.items.len() < 2 || yes < cursor {
            return None;
        }
        // 番号つきなら、間の行を読み落としていないかを番号で確かめる
        let in_order =
            self.items[cursor..=yes]
                .windows(2)
                .all(|w| match (w[0].number, w[1].number) {
                    (Some(a), Some(b)) => b.checked_sub(a) == Some(1),
                    (None, None) => true,
                    _ => false,
                });
        in_order.then_some(yes - cursor)
    }

    /// 答えを待っている選択肢の組か (入力欄・箇条書き・shell の行ではないか)。`asked` は、すぐ上に信頼を問う文があるか。`hinted` は、
    /// すぐ下に操作の案内があるか。
    fn waits_for_answer(&self, asked: bool, hinted: bool) -> bool {
        let several = self.items.len() >= 2 || self.unknown_row;
        let selecting = several && self.items.iter().any(|it| it.cursor);
        let sure = self.items.iter().any(|it| it.sure);
        (asked && sure) || (selecting && (sure || hinted))
    }
}

impl Item {
    /// `rows` の先頭から始まる選択肢を読む。`numbered` (番号つきの組) なら番号の行だけを選択肢とみて、字下げの揃った続きの行まで
    /// 含めて文言を比べる。番号が無ければ、知っている文言の行とカーソルの行を選択肢とみる。
    fn at(cli: HubCli, rows: &[&Row<'_>], numbered: bool) -> Option<Self> {
        let head = rows.first()?;
        let item = |yes: bool, sure: bool, rows: usize| Self {
            yes,
            sure,
            cursor: head.cursor,
            number: head.number,
            col: head.col,
            rows,
        };
        let continued = rows[1..]
            .iter()
            .take_while(|r| r.number.is_none() && !r.cursor && r.col >= head.col)
            .count();
        let label = |n: usize| join(rows[..n].iter().map(|r| r.label));
        let is_yes = |label: &str| yes_labels(cli).contains(&label);
        if numbered {
            head.number?;
            return Some(item(is_yes(&label(1 + continued)), true, 1 + continued));
        }
        let longest = (1 + continued).min(MAX_LABEL_ROWS);
        if let Some(n) = (1..=longest).rev().find(|n| is_yes(&label(*n))) {
            return Some(item(true, true, n));
        }
        let no = NO_LABELS.contains(&label(1).as_str());
        (no || head.cursor).then(|| item(false, no, 1))
    }
}

#[cfg(test)]
mod tests;
