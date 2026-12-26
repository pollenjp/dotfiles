//! 子の控え TSV (`<XDG_STATE_HOME>/pjp/children/<key>.tsv`) の読み取り専用パーサ。
//!
//! `pjp-hc-hub` はビルド依存を増やさないため `pjp-hc-child` に直接依存せず、
//! 監視に必要な列だけを読む。列位置とキー正規化の一致は `dev-dependencies` の
//! `pjp_hc_child::ledger` を使った単体テストで機械検証する。

use std::path::{Path, PathBuf};

/// 控え TSV の列位置 (`pjp-hc-child` の `ledger::COLUMNS` と一致)。
const COL_LETTER: usize = 0;
const COL_STATE: usize = 1;
const COL_TERMINAL: usize = 2;
const COL_NAME: usize = 3;
const COL_REPO: usize = 5;
const COL_CLI: usize = 19;

/// 控えの 1 行 (監視に必要な列のみ)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildRow {
    pub letter: String,
    pub state: String,
    pub terminal: String,
    pub name: String,
    pub repo: String,
    pub cli: String,
}

impl ChildRow {
    /// 監視対象の未片付け・稼働可能エントリか (`state == "live"` かつ端末住所あり)。
    pub fn is_live(&self) -> bool {
        self.state == "live" && !self.terminal.is_empty()
    }
}

/// 控えのファイル名に使える形へ正規化する (`pjp_hc_child::ledger::sanitize_key` と同一規則)。
pub fn sanitize_key(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// 親のチケットが決まる前の端末住所ベースキー (`pjp_hc_child::ledger::terminal_key` と同一規則)。
pub fn terminal_key(terminal: &str) -> String {
    format!("t-{terminal}")
}

/// `<state_dir>/children/<sanitized_key>.tsv` のパスを返す。キーが空・`.` のみなら `None`。
pub fn ledger_path(state_dir: &Path, key: &str) -> Option<PathBuf> {
    let clean = sanitize_key(key);
    if clean.is_empty() || clean.chars().all(|c| c == '.') {
        return None;
    }
    Some(state_dir.join("children").join(format!("{clean}.tsv")))
}

/// 控え TSV を読み、コメント行・空行を除いた行一覧を返す。ファイルが無い・読めない場合は空。
pub fn read_rows(path: &Path) -> Vec<ChildRow> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_rows(&text)
}

/// TSV 本文を解析する。
pub fn parse_rows(text: &str) -> Vec<ChildRow> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let get = |idx: usize| fields.get(idx).copied().unwrap_or_default().to_owned();
            ChildRow {
                letter: get(COL_LETTER),
                state: get(COL_STATE),
                terminal: get(COL_TERMINAL),
                name: get(COL_NAME),
                repo: get(COL_REPO),
                cli: get(COL_CLI),
            }
        })
        .collect()
}
