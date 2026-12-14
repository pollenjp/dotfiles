//! Codex CLI の、固定した版より新しい版。WSL の `nix/scripts/check-codex-version.sh --json` を写した: `nix/pkgs/codex/releases.json` から固定した
//! 版を読んで確かめ (5 つの target の sha256 の形と、余分な target が無いことも)、隣の見送りの一覧を読み (`read_local`)、openai/codex の GitHub
//! の release (呼ぶ側が GraphQL でまとめて、新しく作った順に `FIRST` 件を引いて渡す) のうち、tag が `rust-v<X.Y.Z>` で draft でなく出た時刻の
//! あるものから、固定した版より新しい版を古い順に出す (`found`)。出た日は release の publishedAt (同じ版の release が 2 つあれば早い方)。
//! 確かめられなければ、WSL の口の stderr に当たる行を返す。

use super::github::Release;
use super::herdr::{pin, sha_form};
use super::{
    Age, Found, Newer, Trouble, newer_than, read_version_skips, version_cmp, version_form,
};
use crate::context::Ctx;
use crate::jv::Jv;

/// 固定した版と sha256 (repo からの相対)
pub const RELEASES_REL: &str = "nix/pkgs/codex/releases.json";
/// 見送りの一覧 (「版 理由」)
pub const SKIPPED_REL: &str = "nix/pkgs/codex/skipped-versions.txt";
/// release を読む GitHub の repo
pub const REPO: &str = "openai/codex";
/// release の一覧を読む件数 (新しく作った順。GraphQL の 1 回ぶん)
pub const FIRST: u32 = 100;
/// release の tag の頭 (`rust-v<X.Y.Z>`)
pub const TAG_PREFIX: &str = "rust-v";
/// 知らせる行の題
pub const TITLE: &str = "Codex CLI";
/// 見送りの一覧の書き損じの文に出す版の例
pub const VERSION_EXAMPLE: &str = "0.171.0";
/// releases.json の sha256 の target (`codex-package-<target>.tar.gz` の `<target>`)。並びは誤りの文に並べる順
pub const TARGETS: [&str; 5] = [
    "aarch64-apple-darwin",
    "aarch64-pc-windows-msvc",
    "aarch64-unknown-linux-musl",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-musl",
];
/// 版の形 (`^[0-9]+\.[0-9]+\.[0-9]+$`)
const PARTS_3: (usize, usize) = (3, 3);

/// repo のファイルから読んだもの (固定した版と見送りの一覧)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub pinned: String,
    pub skipped: Vec<(String, String)>,
}

/// releases.json から固定した版を読んで確かめ (sha256 の形も)、見送りの一覧を読む (WSL の check-codex-version.sh の --json の前半。
/// ネットワークを使わない)
pub fn read_local(ctx: &Ctx) -> Result<Local, Trouble> {
    let file = ctx.repo_path(RELEASES_REL);
    let label = file.display().to_string();
    let doc = std::fs::read(&file)
        .ok()
        .and_then(|b| Jv::parse(&String::from_utf8_lossy(&b)).ok())
        .filter(Jv::is_object);
    let Some(doc) = doc else {
        return Err(vec![format!(
            "!! releases.json が読めません (無い・JSON でない): {label}"
        )]);
    };
    let version = pin(&doc, &["version"]);
    let mut bad = String::new();
    if !version_form(&version, PARTS_3) {
        bad.push_str(&format!(" version={version}"));
    }
    for target in TARGETS {
        let sha = pin(&doc, &["sha256", target]);
        if !sha_form(&sha) {
            bad.push_str(&format!(" sha256.{target}={sha}"));
        }
    }
    // 5 つのほかの target (WSL の jq の keys と同じく、名前の順に 1 つずつ)
    if let Some(Jv::Object(entries)) = doc.get("sha256") {
        let mut extra: Vec<&str> = entries
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| !TARGETS.contains(k))
            .collect();
        extra.sort_unstable();
        extra.dedup();
        for target in extra {
            bad.push_str(&format!(" sha256.{target}=(知らない target)"));
        }
    }
    if !bad.is_empty() {
        return Err(vec![format!(
            "!! releases.json から固定した版と sha256 を読めません ({}): {label}",
            &bad[1..]
        )]);
    }
    Ok(Local {
        pinned: version,
        skipped: read_version_skips(ctx, SKIPPED_REL, TITLE, VERSION_EXAMPLE, PARTS_3)?,
    })
}

/// tag の版 (`rust-v<X.Y.Z>` の `<X.Y.Z>`。alpha などの後ろの付いた tag と頭の違う tag は None)
pub fn tag_version(tag: &str) -> Option<&str> {
    tag.strip_prefix(TAG_PREFIX)
        .filter(|v| version_form(v, PARTS_3))
}

/// release の一覧から、版と出た時刻 (UNIX 秒) を、出た順 (古い順) に (WSL の release_rows: draft と出た時刻の無い release、tag の読めない
/// release は除く。同じ版が 2 つあれば早く出た方だけ。WSL は読めない時刻があると一覧ごと読めないとするが、GitHub はいつも ISO 8601 で返すので、
/// runner はその release だけを除く)
pub fn release_rows(releases: &[Release]) -> Vec<(String, i64)> {
    let mut rows: Vec<(String, i64)> = releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let at = crate::token_audit::parse_iso(r.published.as_deref()?)?;
            Some((tag_version(&r.tag)?.to_string(), at))
        })
        .collect();
    rows.sort_by_key(|(_, at)| *at);
    let mut out: Vec<(String, i64)> = Vec::new();
    for (v, at) in rows {
        if !out.iter().any(|(seen, _)| *seen == v) {
            out.push((v, at));
        }
    }
    out
}

/// 固定した版より新しい版を古い順に (WSL の --json の newer。見送った版も理由つきで入れ、見送っていない版は出た時刻が `cutoff` 以前なら
/// 猶予がたった版にする)
pub fn found(local: &Local, releases: &[Release], cutoff: i64) -> Found {
    let mut rows: Vec<(String, i64)> = release_rows(releases)
        .into_iter()
        .filter(|(v, _)| newer_than(v, &local.pinned))
        .collect();
    rows.sort_by(|a, b| version_cmp(&a.0, &b.0));
    let newer = rows
        .into_iter()
        .map(|(version, at)| {
            // 見送りの一覧の初めの行 (WSL の skip_reason)
            let skipped = local
                .skipped
                .iter()
                .find(|(s, _)| *s == version)
                .map(|(_, reason)| reason.clone());
            let age = if skipped.is_some() {
                Age::Unknown
            } else if at <= cutoff {
                Age::Ripe
            } else {
                Age::Young
            };
            Newer {
                version,
                skipped,
                age,
            }
        })
        .collect();
    Found {
        title: TITLE.to_string(),
        pinned: local.pinned.clone(),
        newer,
    }
}
