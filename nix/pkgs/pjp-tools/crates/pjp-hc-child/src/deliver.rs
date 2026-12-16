//! 送った文が相手の入力欄に残っていないかを確かめ、残っていれば Enter だけを入れ直す (`pjp child send`・`report`)。
//!
//! `hc send` は文を貼ってから Enter を押す。Windows の Codex (0.177.3) は、速く続けて届いた打鍵を貼り付けとみる判定が、続いて
//! 届く Enter を改行として飲み込み、文が入力欄に残ることがある (約 1,000〜1,700 字の文で毎回。自分専用の hc の core で確かめた)。
//! `hc send` の返りの `started` (数秒のうちに working になったか) は、作業中の相手へ送ると、文が入力欄に残っても true になる
//! ので、見分けに使えない。そこで送った後に画面を読み、入力欄に送った文が残っていれば Enter を押し直す。
//!
//! - 入力欄は、画面の最後のプロンプトの行から画面の終わりまで。プロンプトの行は、行の頭の空白と罫線を除いた頭が `›` (Codex)・`❯`
//!   (Claude Code)・`>` (agy ほか) で、その後ろが空白か行の終わりの行。受け取られた文は画面の上の履歴に出て、入力欄は空になる
//!   (Claude Code の作業中に送った文も、入力欄より上に Queued として出る)
//! - 残っているとみるのは、その範囲に送った文の末尾 ([`TAIL_CHARS`] 字。空白と罫線を除いて比べ、折り返しをまたいでも当たる) が
//!   あるとき。長い文 ([`LONG_CHARS`] 字以上か 2 行以上) は、貼り付けの置き字 (`[Pasted Content N chars]` (Codex)・
//!   `[Pasted text #N +M lines]` (Claude Code)) があるときも
//! - 文は送り直さない (入力欄に二重に入る)。押すのは Enter だけで、Enter は入力欄の中身を送るだけ (空の入力欄では Codex・
//!   Claude Code・agy のどれも何もしない)。確認の画面 (blocked) では押さない。押すのは [`MAX_ENTERS`] 回までで、押すたびに見直す
//!
//! 見分けの決まり ([`composer`]) は、ハブの panel の mod の send-check.js (win/herdr-app/mods/pjp-hub-panel/) と同じ。決まりの正は
//! 隣の見本 deliver/composer.json で、2 つの実装の試験がどちらもそれに合わせる。

use std::time::Duration;

use serde_json::Value;

use crate::hc::{Hc, HcFail, Runner, finished, state_of};
use pjp_core::Result;

/// 送った後、画面を読むまで待つ長さ (貼った文が入力欄に入りきるのを待つ。started が false なら hc send が数秒待った後)。
const SETTLE: Duration = Duration::from_secs(1);
/// Enter を押した後、見直すまで待つ長さ。
const AFTER_ENTER: Duration = Duration::from_secs(1);
/// Enter を入れ直す回数の上限。
pub const MAX_ENTERS: u32 = 2;
/// 比べる末尾の字数 (空白と罫線を除いた字)。短い文は全部。
pub const TAIL_CHARS: usize = 16;
/// 貼り付けの置き字も見る長い文の字数 (Codex は 1,000 字を超える貼り付けを置き字にする。Claude Code は行の多い貼り付けも)。
pub const LONG_CHARS: usize = 200;
/// プロンプトの行の頭の字。
const PROMPTS: [char; 3] = ['›', '❯', '>'];

/// 画面の入力欄の見え方 ([`composer`])。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Composer {
    /// 送った文が入力欄に残っている。
    Holds,
    /// 入力欄に送った文が無い。
    Clear,
    /// 画面に入力欄 (プロンプトの行) が見つからない。
    Missing,
}

/// 画面 (`hc read --lines 0` の文) の入力欄に、送った文 `text` が残っているか (このモジュールの頭の決まり)。
pub fn composer(screen: &str, text: &str) -> Composer {
    let Some(field) = field(screen) else {
        return Composer::Missing;
    };
    let tail = tail(text);
    if (!tail.is_empty() && field.contains(&tail)) || (long(text) && field.contains("[Pasted")) {
        Composer::Holds
    } else {
        Composer::Clear
    }
}

/// 画面の入力欄 (最後のプロンプトの行から画面の終わりまで) を、比べる字だけにしたもの。プロンプトの行が無ければ None。
fn field(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let start = lines.iter().rposition(|l| prompt_line(l))?;
    Some(
        lines[start..]
            .iter()
            .flat_map(|l| l.chars())
            .filter(|c| kept(*c))
            .collect(),
    )
}

/// 送った文の末尾 (比べる字だけで [`TAIL_CHARS`] 字まで)。文の中にプロンプトの行の形の行 (`> ` で始まる引用など) があれば、
/// 入力欄に残ったその行から下が画面の入力欄になるので、最後のその行から下の字だけで作る。
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.iter().rposition(|l| prompt_line(l)).unwrap_or(0);
    let body: Vec<char> = lines[from..]
        .iter()
        .flat_map(|l| l.chars())
        .filter(|c| kept(*c))
        .collect();
    body[body.len().saturating_sub(TAIL_CHARS)..]
        .iter()
        .collect()
}

/// 比べるときに残す字 (空白と罫線・ブロック要素 (U+2500〜U+259F) を除く。入力欄の枠と、折り返しの字下げを読まない)。
fn kept(c: char) -> bool {
    !c.is_whitespace() && !frame(c)
}

fn frame(c: char) -> bool {
    ('\u{2500}'..='\u{259F}').contains(&c)
}

/// プロンプトの行か (頭の空白と罫線を除いた頭が [`PROMPTS`] の字で、その後ろが空白か行の終わり)。
fn prompt_line(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| c.is_whitespace() || frame(c));
    let mut chars = rest.chars();
    chars.next().is_some_and(|c| PROMPTS.contains(&c))
        && chars.next().is_none_or(char::is_whitespace)
}

/// 貼り付けの置き字も見る長い文か。
fn long(text: &str) -> bool {
    text.chars().count() >= LONG_CHARS || text.trim().lines().count() >= 2
}

/// 送った後の入力欄 ([`send`])。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    /// 入力欄に残っていない (受け取られた)。
    Taken,
    /// Enter を [`MAX_ENTERS`] 回入れ直しても残っている。
    Stuck,
    /// 送った後に確認の画面で止まっている (Enter は押さない)。
    Blocked,
    /// 確かめられない (わけ)。
    Unknown(String),
}

/// [`send`] の結果。
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    /// `hc send` の返り (`started`・`status`・`turn`)。
    pub reply: Value,
    /// 入れ直した Enter の数。
    pub enters: u32,
    pub after: After,
}

impl Sent {
    /// 返りの `started` を出す字 (相手が状態を報告していなければ不明)。
    pub fn started(&self) -> String {
        self.reply["started"].as_bool().map_or(
            "不明 (相手が状態を報告していない)".to_owned(),
            |b| b.to_string(),
        )
    }

    /// 相手が数秒のうちに動き出したか (`started` が true)。
    pub fn moved(&self) -> bool {
        self.reply["started"].as_bool() == Some(true)
    }
}

/// `hc send` で `addr` に `text` を送り、入力欄に残っていれば Enter を入れ直す (このモジュールの頭)。hc が断ったら内側の Err。
/// 送った後の確かめで hc が落ちても失敗にしない ([`After::Unknown`]。文はもう送ってある)。
pub fn send(
    hc: &Hc<'_>,
    r: &dyn Runner,
    addr: &str,
    text: &str,
) -> Result<std::result::Result<Sent, HcFail>> {
    let reply = match hc.send(addr, text)? {
        Ok(v) => v,
        Err(f) => return Ok(Err(f)),
    };
    let mut enters = 0;
    let after = loop {
        r.sleep(if enters == 0 { SETTLE } else { AFTER_ENTER });
        match look(hc, addr, text) {
            Look::Holds if enters < MAX_ENTERS => match hc.keys(addr, &["enter"]) {
                Ok(Ok(_)) => enters += 1,
                Ok(Err(f)) => break After::Unknown(format!("Enter を押せない: {}", f.message)),
                Err(e) => break After::Unknown(format!("Enter を押せない: {}", e.message())),
            },
            Look::Holds => break After::Stuck,
            Look::Clear => break After::Taken,
            Look::Blocked => break After::Blocked,
            Look::Unknown(why) => break After::Unknown(why),
        }
    };
    Ok(Ok(Sent {
        reply,
        enters,
        after,
    }))
}

/// 1 回の見直しの結果。
enum Look {
    Holds,
    Clear,
    Blocked,
    Unknown(String),
}

/// 端末の状態と画面を読み、入力欄を見る。確認の画面 (blocked) なら画面は読まない (Enter を押さない)。
fn look(hc: &Hc<'_>, addr: &str, text: &str) -> Look {
    let term = match hc.get(addr) {
        Ok(Some(t)) => t,
        Ok(None) => return Look::Unknown("端末が無くなった".to_owned()),
        Err(e) => return Look::Unknown(e.message().to_owned()),
    };
    if finished(&term) {
        return Look::Unknown("端末が終わった".to_owned());
    }
    if state_of(&term) == Some("blocked") {
        return Look::Blocked;
    }
    let screen = match hc.screen(addr) {
        Ok(s) => s,
        Err(e) => return Look::Unknown(e.message().to_owned()),
    };
    match composer(&screen, text) {
        Composer::Holds => Look::Holds,
        Composer::Clear => Look::Clear,
        Composer::Missing => {
            Look::Unknown("画面に入力欄 (› ❯ > で始まる行) が見つからない".to_owned())
        }
    }
}

#[cfg(test)]
mod tests;
