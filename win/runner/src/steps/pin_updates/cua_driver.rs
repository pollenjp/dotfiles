//! Cua Driver の、固定した版より新しい版。`win/cua-driver/Install-CuaDriver.ps1` から固定した版 (`[string]$Version = '<版>'`) を
//! 読み、隣の見送りの一覧 (`win/cua-driver/skipped-versions.txt`) を読み (`read_local`)、`trycua/cua` の GitHub の release
//! (呼ぶ側が GraphQL でまとめて、新しく作った順に `FIRST` 件を引いて渡す) のうち、tag が `cua-driver-rs-v<X.Y.Z>` で
//! draft でなく出た時刻のあるものから、固定した版より新しい版を古い順に出す (`found`)。
//! monorepo の他コンポーネントの tag (`cua-agent-v...`, `lume-v...` 等) やプレリリース (`-rc1` 等) は無視する。

use super::github::Release;
use super::winget::pinned_value;
use super::{
    Age, Found, Newer, Trouble, cannot_check, newer_than, read_version_skips, version_cmp,
    version_form,
};
use crate::context::Ctx;

/// 固定した版を持つ ps1 (repo からの相対)
pub const PS1_REL: &str = "win/cua-driver/Install-CuaDriver.ps1";
/// 見送りの一覧 (「版 理由」)
pub const SKIPPED_REL: &str = "win/cua-driver/skipped-versions.txt";
/// release を読む GitHub の repo
pub const REPO: &str = "trycua/cua";
/// release の一覧を読む件数 (新しく作った順。monorepo のため多めの 100 件)
pub const FIRST: u32 = 100;
/// release の tag の頭 (`cua-driver-rs-v<X.Y.Z>`)
pub const TAG_PREFIX: &str = "cua-driver-rs-v";
/// 知らせる行の題
pub const TITLE: &str = "Cua Driver";
/// 見送りの一覧の書き損じの文に出す版の例
pub const VERSION_EXAMPLE: &str = "0.73.7";
/// 版の形 (`^[0-9]+\.[0-9]+\.[0-9]+$`)
const PARTS_3: (usize, usize) = (3, 3);

/// repo のファイルから読んだもの (固定した版と見送りの一覧)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub pinned: String,
    pub skipped: Vec<(String, String)>,
}

/// `Install-CuaDriver.ps1` から固定した版を読み、見送りの一覧を読む (ネットワークを使わない)
pub fn read_local(ctx: &Ctx) -> Result<Local, Trouble> {
    let ps1 = ctx.repo_path(PS1_REL);
    let text = match std::fs::read(&ps1) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(_) => {
            return Err(cannot_check(
                &format!("Install-CuaDriver.ps1 が読めません: {PS1_REL}"),
                &[],
            ));
        }
    };
    let body = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let Some(pinned) = body.lines().find_map(|l| pinned_value(l, "Version")) else {
        return Err(cannot_check(
            &format!(
                "固定した版が読めません: {PS1_REL} に [string]$Version = '<版>' の行がありません。"
            ),
            &[],
        ));
    };
    if !version_form(&pinned, PARTS_3) {
        return Err(cannot_check(
            &format!(
                "固定した版が読めません: {PS1_REL} の -Version の既定値 '{pinned}' が {TITLE} の版の形ではありません (例: {VERSION_EXAMPLE})。"
            ),
            &[],
        ));
    }
    Ok(Local {
        pinned,
        skipped: read_version_skips(ctx, SKIPPED_REL, TITLE, VERSION_EXAMPLE, PARTS_3)?,
    })
}

/// tag の版 (`^cua-driver-rs-v(\d+\.\d+\.\d+)$` の `<X.Y.Z>`。他コンポーネントやプレリリースは None)
pub fn tag_version(tag: &str) -> Option<&str> {
    tag.strip_prefix(TAG_PREFIX)
        .filter(|v| version_form(v, PARTS_3))
}

/// release の一覧から、版と出た時刻 (UNIX 秒) を、出た順 (古い順) に返す。
/// draft・出た時刻の無い release・対象外 tag は除く。同じ版が複数あれば早く出た方だけを残す。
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

/// 固定した版より新しい版を古い順に返す (見送った版も理由つきで入れ、見送っていない版は出た時刻が `cutoff` 以前なら猶予経過)
pub fn found(local: &Local, releases: &[Release], cutoff: i64) -> Found {
    let mut rows: Vec<(String, i64)> = release_rows(releases)
        .into_iter()
        .filter(|(v, _)| newer_than(v, &local.pinned))
        .collect();
    rows.sort_by(|a, b| version_cmp(&a.0, &b.0));
    let newer = rows
        .into_iter()
        .map(|(version, at)| {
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

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `^cua-driver-rs-v(\d+\.\d+\.\d+)$` のみを受理し、他コンポーネント tag・プレリリース・draft・publishedAt なしを除外する
    //! - 7 日猶予 (`cutoff`) の判定と `skipped-versions.txt` の見送り理由が正しく効く
    //! - 本物の `win/cua-driver/Install-CuaDriver.ps1` と `skipped-versions.txt` を読める

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn rel(tag: &str, published: Option<&str>, draft: bool) -> Release {
        Release {
            tag: tag.to_string(),
            published: published.map(str::to_string),
            draft,
            assets: Vec::new(),
        }
    }

    #[test]
    fn filters_only_cua_driver_rs_semver_tags() {
        assert_eq!(tag_version("cua-driver-rs-v0.73.7"), Some("0.73.7"));
        assert_eq!(tag_version("cua-driver-rs-v1.0.0"), Some("1.0.0"));
        for ignore in [
            "cua-driver-rs-v0.74.0-rc1",
            "cua-driver-rs-v0.74.0-alpha.1",
            "cua-agent-v0.9.0",
            "lume-v0.3.0",
            "v0.74.0",
            "cua-driver-rs-v0.74",
            "cua-driver-rs-v0.74.0.1",
        ] {
            assert_eq!(tag_version(ignore), None, "{ignore}");
        }
    }

    #[test]
    fn applies_grace_period_and_skipped_versions() {
        let local = Local {
            pinned: "0.73.7".to_string(),
            skipped: vec![("0.74.0".to_string(), "破壊的変更".to_string())],
        };
        let cutoff = crate::token_audit::parse_iso("2026-12-13T00:00:00Z").unwrap();
        let releases = vec![
            rel("cua-agent-v9.9.9", Some("2026-12-01T00:00:00Z"), false),
            rel("cua-driver-rs-v0.73.7", Some("2026-12-08T00:00:00Z"), false),
            rel("cua-driver-rs-v0.74.0", Some("2026-12-10T00:00:00Z"), false),
            rel("cua-driver-rs-v0.74.1", Some("2026-12-12T00:00:00Z"), false),
            rel("cua-driver-rs-v0.74.2", Some("2026-12-18T00:00:00Z"), false),
            rel("cua-driver-rs-v0.75.0", Some("2026-12-01T00:00:00Z"), true),
            rel("cua-driver-rs-v0.75.1", None, false),
            rel(
                "cua-driver-rs-v0.76.0-rc1",
                Some("2026-12-01T00:00:00Z"),
                false,
            ),
        ];
        let f = found(&local, &releases, cutoff);
        assert_eq!(f.title, "Cua Driver");
        assert_eq!(f.pinned, "0.73.7");
        assert_eq!(
            f.newer,
            vec![
                Newer {
                    version: "0.74.0".to_string(),
                    skipped: Some("破壊的変更".to_string()),
                    age: Age::Unknown,
                },
                Newer {
                    version: "0.74.1".to_string(),
                    skipped: None,
                    age: Age::Ripe,
                },
                Newer {
                    version: "0.74.2".to_string(),
                    skipped: None,
                    age: Age::Young,
                },
            ]
        );
        assert_eq!(f.line().as_deref(), Some("Cua Driver: 0.73.7 → 0.74.1"));
    }

    #[test]
    fn reads_real_repo_ps1_and_skips() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let t = TempDir::new("cua-driver-pin");
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let ctx = Ctx {
            repo,
            roots: Roots::from_home(t.path()),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        let local = read_local(&ctx).unwrap();
        assert_eq!(local.pinned, "0.73.7");
        assert!(local.skipped.is_empty());
    }
}
