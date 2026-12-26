//! `PLANNER_RESPONSE` 本文から繰り返し崩壊ループ (degeneration loop) を検知する。
//!
//! 判定規則:
//! 1. **行単位反復 ([`RepetitionKind::Line`])**:
//!    - コードフェンス (```` ``` ```` / `~~~`) の内側はスキップし、連続カウントをリセットする
//!    - 空行 (トリム後空) は段落間の `\n\n` 反復を捉えるため、連続カウントをリセットせず無視する
//!    - 誤検知防止のため、トリム後 10 文字未満・Markdown テーブル区切り線・英数字/かな漢字 (`char::is_alphanumeric()`) を
//!      含まない記号/装飾のみの行は除外し、連続カウントをリセットする
//!    - 除外されない同一行 (トリム後) が 3 回以上連続出現したら反復崩壊と判定する
//! 2. **行内反復 ([`RepetitionKind::Inline`])**:
//!    - コードフェンス外かつ除外対象でない 1 行の中で、英数字・かな漢字を含み異なる非空白文字 3 種以上かつ
//!      6 文字以上の同一フレーズが 4 回以上連続し、反復合計長が 40 文字以上になる連打を検知する
//!    - 行末で最大出力トークン到達等により最後の反復が途中切れになった場合も、4 回以上の完全反復に続く
//!      先頭断片を含めて合計 40 文字以上であれば検知する

/// 行単位反復の検知対象の最小文字数 (トリム後、Unicode スカラー値数)。
pub const MIN_LINE_CHARS: usize = 10;
/// 行単位反復の連続出現回数しきい値。
pub const MIN_REPEAT_COUNT: usize = 3;

/// 行内反復のフレーズ最小文字数。
pub const MIN_INLINE_PHRASE_CHARS: usize = 6;
/// 行内反復で探索するフレーズ最大文字数。
pub const MAX_INLINE_PHRASE_CHARS: usize = 1024;
/// 行内反復の連続出現回数しきい値 (完全反復の回数)。
pub const MIN_INLINE_REPEAT_COUNT: usize = 4;
/// 行内反復の合計反復文字数しきい値。
pub const MIN_INLINE_TOTAL_CHARS: usize = 40;
/// 行内反復フレーズに要求する異なる非空白文字の最小種数。
pub const MIN_INLINE_DISTINCT_NON_WS: usize = 3;

/// 1 行あたりの行内走査バイト数上限 (これを超える異常行は先頭 64 KiB + 末尾 192 KiB を走査)。
const MAX_INLINE_SCAN_BYTES: usize = 256 * 1024;
const INLINE_HEAD_BYTES: usize = 64 * 1024;
const INLINE_TAIL_BYTES: usize = 192 * 1024;
const HASH_BUCKETS: usize = 4096;
const HASH_MASK: usize = HASH_BUCKETS - 1;
const NO_POS: u32 = u32::MAX;

/// 検知した反復崩壊の種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepetitionKind {
    /// 改行区切りの同一行連続反復。
    Line,
    /// 1 行内での同一フレーズ連続反復。
    Inline,
}

/// 検知した反復崩壊の詳細。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repetition {
    /// 反復の種別。
    pub kind: RepetitionKind,
    /// 繰り返された行またはフレーズ (トリム済み)。
    pub line: String,
    /// 連続出現回数 (行反復は >= [`MIN_REPEAT_COUNT`]、行内反復は >= [`MIN_INLINE_REPEAT_COUNT`])。
    pub count: usize,
}

/// テキスト内に繰り返し崩壊ループがあるか判定する (行単位反復を先に判定し、無ければ行内反復を判定)。
pub fn detect(text: &str) -> Option<Repetition> {
    if let Some(rep) = detect_line_repetition(text) {
        return Some(rep);
    }
    detect_inline_repetition(text)
}

fn detect_line_repetition(text: &str) -> Option<Repetition> {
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
                    kind: RepetitionKind::Line,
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

fn detect_inline_repetition(text: &str) -> Option<Repetition> {
    let mut fence: Option<(char, usize)> = None;

    for raw in text.lines() {
        let trimmed = raw.trim();

        if let Some((fch, flen)) = fence {
            if is_closing_fence(trimmed, fch, flen) {
                fence = None;
            }
            continue;
        }
        if let Some(opened) = opening_fence(trimmed) {
            fence = Some(opened);
            continue;
        }

        if trimmed.is_empty() || trimmed.len() < MIN_INLINE_TOTAL_CHARS {
            continue;
        }
        if is_excluded_line(trimmed) {
            continue;
        }

        if let Some(rep) = detect_inline_in_line(trimmed) {
            return Some(rep);
        }
    }

    None
}

fn detect_inline_in_line(line: &str) -> Option<Repetition> {
    if line.len() <= MAX_INLINE_SCAN_BYTES {
        return scan_inline_slice(line, true);
    }
    // 異常に巨大な 1 行は反復崩壊が出やすい末尾側を優先し、念のため先頭側も確認する
    let tail_start = ceil_char_boundary(line, line.len().saturating_sub(INLINE_TAIL_BYTES));
    if let Some(rep) = scan_inline_slice(&line[tail_start..], true) {
        return Some(rep);
    }
    let head_end = floor_char_boundary(line, INLINE_HEAD_BYTES.min(line.len()));
    scan_inline_slice(&line[..head_end], false)
}

fn scan_inline_slice(slice: &str, at_line_end: bool) -> Option<Repetition> {
    let chars: Vec<char> = slice.chars().collect();
    let n = chars.len();
    if n < MIN_INLINE_TOTAL_CHARS {
        return None;
    }

    // 6-gram ハッシュの直近 2 出現位置を固定サイズ配列 (32 KiB) に保持して O(N) で候補周期を引く
    let mut slots = vec![[NO_POS; 2]; HASH_BUCKETS];
    let mut last_run: (usize, usize, usize) = (0, 0, 0);
    let mut i = 0usize;

    while i + MIN_INLINE_PHRASE_CHARS <= n {
        let bucket = hash6(&chars[i..i + MIN_INLINE_PHRASE_CHARS]) & HASH_MASK;
        let prevs = slots[bucket];
        slots[bucket] = [u32::try_from(i).unwrap_or(NO_POS), prevs[0]];

        let mut skip_to: Option<usize> = None;

        for prev_u32 in prevs {
            if prev_u32 == NO_POS {
                continue;
            }
            let prev = prev_u32 as usize;
            let raw_p = i.saturating_sub(prev);
            if raw_p == 0 || raw_p > MAX_INLINE_PHRASE_CHARS {
                continue;
            }
            if chars[prev..prev + MIN_INLINE_PHRASE_CHARS] != chars[i..i + MIN_INLINE_PHRASE_CHARS]
            {
                continue;
            }

            // 短い基本周期 (< 6 文字) が 6 文字以上連続一致した場合は 6 文字以上の最小倍数フレーズとして検査する
            let p = if raw_p >= MIN_INLINE_PHRASE_CHARS {
                raw_p
            } else {
                raw_p * MIN_INLINE_PHRASE_CHARS.div_ceil(raw_p)
            };
            if p > MAX_INLINE_PHRASE_CHARS {
                continue;
            }
            if p == last_run.2 && i >= last_run.0 && i < last_run.1 {
                continue;
            }

            let b = prev + p;
            if b + MIN_INLINE_PHRASE_CHARS > n
                || chars[prev..prev + MIN_INLINE_PHRASE_CHARS]
                    != chars[b..b + MIN_INLINE_PHRASE_CHARS]
            {
                continue;
            }

            let mut left = prev;
            while left > 0 && chars[left - 1] == chars[left - 1 + p] {
                left -= 1;
            }
            let mut right = b + MIN_INLINE_PHRASE_CHARS;
            while right < n && chars[right] == chars[right - p] {
                right += 1;
            }
            last_run = (left, right, p);

            let phrase = &chars[left..left + p];
            if !phrase_is_valid(phrase) {
                // ラン全体が同じ不適フレーズの反復のみで構成されるため、末尾付近まで一気に飛ばして線形時間を保つ
                let target = right.saturating_sub(MIN_INLINE_PHRASE_CHARS);
                if target > i {
                    skip_to = Some(skip_to.map_or(target, |cur| cur.max(target)));
                }
                continue;
            }

            let run_len = right - left;
            let full_repeats = run_len / p;
            let effective_total = if at_line_end && right == n {
                run_len
            } else {
                full_repeats * p
            };
            if full_repeats >= MIN_INLINE_REPEAT_COUNT && effective_total >= MIN_INLINE_TOTAL_CHARS
            {
                let raw_phrase: String = phrase.iter().collect();
                let trimmed = raw_phrase.trim();
                let display = if trimmed.is_empty() {
                    raw_phrase
                } else {
                    trimmed.to_owned()
                };
                return Some(Repetition {
                    kind: RepetitionKind::Inline,
                    line: display,
                    count: full_repeats,
                });
            }
        }

        i = skip_to.filter(|&target| target > i).unwrap_or(i + 1);
    }

    None
}

fn hash6(window: &[char]) -> usize {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &c in window {
        h ^= u64::from(u32::from(c));
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (h ^ (h >> 32) ^ (h >> 16)) as usize
}

fn phrase_is_valid(phrase: &[char]) -> bool {
    if phrase.len() < MIN_INLINE_PHRASE_CHARS {
        return false;
    }
    let mut has_alnum = false;
    let mut distinct = ['\0'; MIN_INLINE_DISTINCT_NON_WS];
    let mut distinct_count = 0usize;
    for &c in phrase {
        if c.is_alphanumeric() {
            has_alnum = true;
        }
        if !c.is_whitespace()
            && distinct_count < MIN_INLINE_DISTINCT_NON_WS
            && !distinct[..distinct_count].contains(&c)
        {
            distinct[distinct_count] = c;
            distinct_count += 1;
        }
        if has_alnum && distinct_count >= MIN_INLINE_DISTINCT_NON_WS {
            return true;
        }
    }
    false
}

fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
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
pub(crate) fn opening_fence(trimmed: &str) -> Option<(char, usize)> {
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
pub(crate) fn is_closing_fence(trimmed: &str, ch: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == ch).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}
