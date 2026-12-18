//! `PLANNER_RESPONSE` 本文から繰り返し崩壊ループ (degeneration loop) を検知する。
//!
//! 判定規則:
//! - コードフェンス (```` ``` ```` / `~~~`) の内側はスキップし、連続カウントをリセットする
//! - 空行 (トリム後空) は段落間の `\n\n` 反復を捉えるため、連続カウントをリセットせず無視する
//! - 誤検知防止のため、トリム後 10 文字未満・Markdown テーブル区切り線・英数字/かな漢字 (`char::is_alphanumeric()`) を
//!   含まない記号/装飾のみの行は除外し、連続カウントをリセットする
//! - 除外されない同一行 (トリム後) が 3 回以上連続出現したら反復崩壊と判定する

/// 検知対象の最小文字数 (トリム後、Unicode スカラー値数)。
pub const MIN_LINE_CHARS: usize = 10;
/// 反復崩壊とみなす連続出現回数。
pub const MIN_REPEAT_COUNT: usize = 3;

/// 検知した反復崩壊の詳細。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repetition {
    /// 繰り返された行 (トリム済み)。
    pub line: String,
    /// 連続出現回数 (>= [`MIN_REPEAT_COUNT`])。
    pub count: usize,
}

/// テキスト内に繰り返し崩壊ループがあるか判定する。
pub fn detect(text: &str) -> Option<Repetition> {
    let mut fence: Option<(char, usize)> = None;
    let mut prev: Option<&str> = None;
    let mut streak: usize = 0;

    for raw in text.lines() {
        let trimmed = raw.trim();

        if let Some((fch, flen)) = fence {
            if is_closing_fence(trimmed, fch, flen) {
                fence = None;
            }
            prev = None;
            streak = 0;
            continue;
        }
        if let Some(opened) = opening_fence(trimmed) {
            fence = Some(opened);
            prev = None;
            streak = 0;
            continue;
        }

        // 空行は段落間の空行を挟んだ反復を拾うためスキップ (streak は切らない)
        if trimmed.is_empty() {
            continue;
        }

        if is_excluded_line(trimmed) {
            prev = None;
            streak = 0;
            continue;
        }

        if prev == Some(trimmed) {
            streak += 1;
            if streak >= MIN_REPEAT_COUNT {
                return Some(Repetition {
                    line: trimmed.to_owned(),
                    count: streak,
                });
            }
        } else {
            prev = Some(trimmed);
            streak = 1;
        }
    }

    None
}

/// 除外対象の行か (10 文字未満・Markdown テーブル区切り線・記号/装飾文字のみ)。
fn is_excluded_line(trimmed: &str) -> bool {
    if trimmed.chars().count() < MIN_LINE_CHARS {
        return true;
    }
    if is_table_separator(trimmed) {
        return true;
    }
    !trimmed.chars().any(char::is_alphanumeric)
}

/// Markdown テーブル区切り線 (`| --- | :---: | ---: |` 等) か。
fn is_table_separator(trimmed: &str) -> bool {
    trimmed.contains('-')
        && trimmed
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// Markdown コードフェンスの開始行か (3 文字以上の `` ` `` または `~`)。
fn opening_fence(trimmed: &str) -> Option<(char, usize)> {
    let ch = trimmed.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == ch).count();
    if count < 3 {
        return None;
    }
    let rest = &trimmed[count..];
    // CommonMark: バッククォートフェンスの info string にバッククォートは含められない
    if ch == '`' && rest.contains('`') {
        return None;
    }
    Some((ch, count))
}

/// Markdown コードフェンスの終了行か (開始と同種の文字が開始長以上あり、残りは空白のみ)。
fn is_closing_fence(trimmed: &str, ch: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == ch).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}
