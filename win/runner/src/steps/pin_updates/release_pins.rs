//! GitHub の release から入れ、版と target ごとの sha256 を repo の `releases.json` 1 か所に固定したもの (Windows と Linux・macOS で同じ版。
//! codex・claude-code) の、固定した版より新しい版。名前ごとの値は [`Spec`] (`codex.rs`・`claude_code.rs`) で、中身は WSL の
//! `nix/scripts/check-<名前>-version.sh --json` を写した: releases.json から固定した版を読んで確かめ (target ごとの sha256 の形と、余分な target が
//! 無いことも)、隣の見送りの一覧を読み (`read_local`)、GitHub の release (呼ぶ側が GraphQL でまとめて、新しく作った順に `first` 件を引いて渡す)
//! のうち、tag が `<tag_prefix><X.Y.Z>` で draft でなく出た時刻のあるものから、固定した版より新しい版を古い順に出す (`found`)。出た日は release の
//! publishedAt (同じ版の release が 2 つあれば早い方)。確かめられなければ、WSL の口の stderr に当たる行を返す。

use super::github::Release;
use super::herdr::{pin, sha_form};
use super::{
    Age, Found, Newer, Trouble, newer_than, read_version_skips, version_cmp, version_form,
};
use crate::context::Ctx;
use crate::jv::Jv;

/// 版の形 (`^[0-9]+\.[0-9]+\.[0-9]+$`)
const PARTS_3: (usize, usize) = (3, 3);

/// 名前ごとの値 (WSL の check-<名前>-version.sh の頭の変数と同じ。試験が script の字と突き合わせる)。release を読む repo と件数は、
/// 呼ぶ側 (mod.rs) が GraphQL の問い合わせに入れるので、名前ごとの module の REPO・FIRST に置く
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// 固定した版と sha256 (repo からの相対)
    pub releases_rel: &'static str,
    /// 見送りの一覧 (「版 理由」)
    pub skipped_rel: &'static str,
    /// release の tag の頭 (`<tag_prefix><X.Y.Z>`)
    pub tag_prefix: &'static str,
    /// 知らせる行の題
    pub title: &'static str,
    /// 見送りの一覧の書き損じの文に出す版の例
    pub version_example: &'static str,
    /// releases.json の sha256 の target。並びは誤りの文に並べる順
    pub targets: &'static [&'static str],
}

/// repo のファイルから読んだもの (固定した版と見送りの一覧)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub pinned: String,
    pub skipped: Vec<(String, String)>,
}

/// releases.json から固定した版を読んで確かめ (sha256 の形も)、見送りの一覧を読む (WSL の check-<名前>-version.sh の --json の前半。
/// ネットワークを使わない)
pub fn read_local(ctx: &Ctx, spec: &Spec) -> Result<Local, Trouble> {
    let file = ctx.repo_path(spec.releases_rel);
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
    for target in spec.targets {
        let sha = pin(&doc, &["sha256", target]);
        if !sha_form(&sha) {
            bad.push_str(&format!(" sha256.{target}={sha}"));
        }
    }
    // 決めた target のほかの target (WSL の jq の keys と同じく、名前の順に 1 つずつ)
    if let Some(Jv::Object(entries)) = doc.get("sha256") {
        let mut extra: Vec<&str> = entries
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| !spec.targets.contains(k))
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
        skipped: read_version_skips(
            ctx,
            spec.skipped_rel,
            spec.title,
            spec.version_example,
            PARTS_3,
        )?,
    })
}

/// tag の版 (`<tag_prefix><X.Y.Z>` の `<X.Y.Z>`。alpha などの後ろの付いた tag と頭の違う tag は None)
pub fn tag_version<'a>(spec: &Spec, tag: &'a str) -> Option<&'a str> {
    tag.strip_prefix(spec.tag_prefix)
        .filter(|v| version_form(v, PARTS_3))
}

/// release の一覧から、版と出た時刻 (UNIX 秒) を、出た順 (古い順) に (WSL の release_rows: draft と出た時刻の無い release、tag の読めない
/// release は除く。同じ版が 2 つあれば早く出た方だけ。WSL は読めない時刻があると一覧ごと読めないとするが、GitHub はいつも ISO 8601 で返すので、
/// runner はその release だけを除く)
pub fn release_rows(spec: &Spec, releases: &[Release]) -> Vec<(String, i64)> {
    let mut rows: Vec<(String, i64)> = releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let at = crate::token_audit::parse_iso(r.published.as_deref()?)?;
            Some((tag_version(spec, &r.tag)?.to_string(), at))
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
pub fn found(spec: &Spec, local: &Local, releases: &[Release], cutoff: i64) -> Found {
    let mut rows: Vec<(String, i64)> = release_rows(spec, releases)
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
        title: spec.title.to_string(),
        pinned: local.pinned.clone(),
        newer,
    }
}
