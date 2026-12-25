//! Google Cloud CLI (gcloud) の、固定した版より新しい版。`win/gcloud/Install-Gcloud.ps1` から固定した版
//! (`[string]$Version = '<版>'`) を読み、隣の見送りの一覧 (`win/gcloud/skipped-versions.txt`) を読み (`read_local`)、
//! GCS JSON API (`storage.googleapis.com/storage/v1/b/cloud-sdk-release/o`) を `curl` で読んで
//! `google-cloud-sdk-<X.Y.Z>-windows-x86_64-bundled-python.zip` の一覧と公開日時 (`timeCreated`) を取得し、
//! 固定した版より新しい版を古い順に出す (`fetch` / `found`)。

use super::winget::pinned_value;
use super::{
    Age, Found, Newer, Trouble, cannot_check, newer_than, read_version_skips, remaining, run_split,
    timed_out, version_cmp, version_form,
};
use crate::context::Ctx;
use crate::jv::Jv;
use crate::process::{CommandSpec, Exit};
use std::path::Path;
use std::time::Instant;

/// 固定した版を持つ ps1 (repo からの相対)
pub const PS1_REL: &str = "win/gcloud/Install-Gcloud.ps1";
/// 見送りの一覧 (「版 理由」)
pub const SKIPPED_REL: &str = "win/gcloud/skipped-versions.txt";
/// GCS JSON API のオブジェクト一覧 URL
pub const GCS_API_BASE: &str = "https://storage.googleapis.com/storage/v1/b/cloud-sdk-release/o";
/// アーカイブ名の頭と末尾 (`google-cloud-sdk-<X.Y.Z>-windows-x86_64-bundled-python.zip`)
pub const OBJECT_PREFIX: &str = "google-cloud-sdk-";
pub const OBJECT_SUFFIX: &str = "-windows-x86_64-bundled-python.zip";
/// 知らせる行の題
pub const TITLE: &str = "Windows の Google Cloud CLI (gcloud)";
/// 見送りの一覧の書き損じの文に出す版の例
pub const VERSION_EXAMPLE: &str = "596.0.0";
/// 版の形 (`^[0-9]+\.[0-9]+\.[0-9]+$`)
const PARTS_3: (usize, usize) = (3, 3);
/// ページングの上限 (無限ループ防止)
const MAX_PAGES: usize = 20;

/// repo のファイルから読んだもの (固定した版と見送りの一覧)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub pinned: String,
    pub skipped: Vec<(String, String)>,
}

/// GCS の 1 オブジェクト (版と公開時刻)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GcsRelease {
    pub version: String,
    pub published_at: i64,
}

/// `Install-Gcloud.ps1` から固定した版を読み、見送りの一覧を読む (ネットワークを使わない)
pub fn read_local(ctx: &Ctx) -> Result<Local, Trouble> {
    let ps1 = ctx.repo_path(PS1_REL);
    let text = match std::fs::read(&ps1) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(_) => {
            return Err(cannot_check(
                &format!("Install-Gcloud.ps1 が読めません: {PS1_REL}"),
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

/// オブジェクト名 (`google-cloud-sdk-<X.Y.Z>-windows-x86_64-bundled-python.zip`) から `<X.Y.Z>` を抜く
pub fn object_version(name: &str) -> Option<&str> {
    name.strip_prefix(OBJECT_PREFIX)?
        .strip_suffix(OBJECT_SUFFIX)
        .filter(|v| version_form(v, PARTS_3))
}

/// GCS の `timeCreated` (`2026-12-15T13:16:53.604Z` や `2026-12-15T13:16:53Z`) を UNIX 秒にする。
/// `token_audit::parse_iso` は秒精度 (`YYYY-MM-DDTHH:MM:SSZ`) のみ受け付けるため、小数秒があれば落とす。
fn parse_gcs_iso(s: &str) -> Option<i64> {
    if let Some(body) = s.strip_suffix('Z')
        && let Some((head, frac)) = body.split_once('.')
        && !frac.is_empty()
        && frac.bytes().all(|b| b.is_ascii_digit())
    {
        return crate::token_audit::parse_iso(&format!("{head}Z"));
    }
    crate::token_audit::parse_iso(s)
}

/// GCS JSON API の 1 ページの応答から `(items, nextPageToken)` を読む
pub fn parse_gcs_page(body: &str) -> Result<(Vec<GcsRelease>, Option<String>), Trouble> {
    let doc = Jv::parse(body)
        .ok()
        .filter(Jv::is_object)
        .ok_or_else(|| cannot_check("GCS の応答が JSON でありません", &[]))?;
    let next = doc.get("nextPageToken").and_then(|v| match v {
        Jv::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    });
    let mut out = Vec::new();
    if let Some(Jv::Array(items)) = doc.get("items") {
        for item in items {
            let Some(Jv::String(name)) = item.get("name") else {
                continue;
            };
            let Some(ver) = object_version(name) else {
                continue;
            };
            let Some(Jv::String(created)) = item.get("timeCreated") else {
                continue;
            };
            let Some(at) = parse_gcs_iso(created) else {
                continue;
            };
            out.push(GcsRelease {
                version: ver.to_string(),
                published_at: at,
            });
        }
    }
    Ok((out, next))
}

/// クエリパラメータ向けの最小パーセントエンコード (pageToken に `/`・`+`・`=` 等が入ることがある)
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// GCS JSON API の URL を組む
pub fn list_url(prefix: &str, start_offset: Option<&str>, page_token: Option<&str>) -> String {
    let mut url = format!(
        "{GCS_API_BASE}?prefix={}&fields=nextPageToken,items(name,timeCreated)",
        url_encode(prefix)
    );
    if let Some(so) = start_offset {
        url.push_str("&startOffset=");
        url.push_str(&url_encode(so));
    }
    if let Some(tok) = page_token {
        url.push_str("&pageToken=");
        url.push_str(&url_encode(tok));
    }
    url
}

fn fetch_pages(
    ctx: &Ctx,
    curl: &Path,
    prefix: &str,
    start_offset: Option<&str>,
    deadline: Instant,
) -> Result<Vec<GcsRelease>, Trouble> {
    let mut all = Vec::new();
    let mut token: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let Some(limit) = remaining(deadline) else {
            return Err(timed_out(&[]));
        };
        let url = list_url(prefix, start_offset, token.as_deref());
        let r = run_split(
            ctx,
            CommandSpec::new(curl)
                .arg("-fsSL")
                .arg("--max-time")
                .arg("60")
                .arg(&url)
                .timeout(limit),
        );
        match &r.exit {
            Exit::Code(0) => {}
            Exit::TimedOut => return Err(timed_out(&r.err)),
            Exit::SpawnFailed(e) => {
                return Err(cannot_check(&format!("curl を起こせなかった: {e}"), &[]));
            }
            other => {
                let why = if r.err.is_empty() {
                    format!("curl が落ちた ({other:?})")
                } else {
                    r.err.join("\n")
                };
                return Err(cannot_check(
                    "GCS から Google Cloud CLI の版一覧を読めませんでした",
                    &[&why],
                ));
            }
        }
        let body = r.out.join("\n");
        let (mut page_items, next) = parse_gcs_page(&body)?;
        all.append(&mut page_items);
        match next {
            Some(t) => token = Some(t),
            None => return Ok(all),
        }
    }
    Ok(all)
}

/// 集めた GCS オブジェクト一覧から、固定した版より新しい版を古い順に返す
pub fn found(local: &Local, releases: &[GcsRelease], cutoff: i64) -> Found {
    let mut rows: Vec<(String, i64)> = releases
        .iter()
        .filter(|r| newer_than(&r.version, &local.pinned))
        .map(|r| (r.version.clone(), r.published_at))
        .collect();
    // 同じ版が重複していれば早く出た方を残す
    rows.sort_by_key(|(_, at)| *at);
    let mut dedup: Vec<(String, i64)> = Vec::new();
    for (v, at) in rows {
        if !dedup.iter().any(|(seen, _)| *seen == v) {
            dedup.push((v, at));
        }
    }
    dedup.sort_by(|a, b| version_cmp(&a.0, &b.0));
    let newer = dedup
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

/// GCS JSON API を `curl` で読んで、固定した版より新しい版を返す
pub fn fetch(
    ctx: &Ctx,
    curl: Option<&Path>,
    local: &Local,
    cutoff: i64,
    deadline: Instant,
) -> Result<Found, Trouble> {
    let Some(curl) = curl else {
        return Err(cannot_check("curl が見つからない", &[]));
    };
    let start_offset = format!("{OBJECT_PREFIX}{}", local.pinned);
    let mut releases = fetch_pages(ctx, curl, OBJECT_PREFIX, Some(&start_offset), deadline)?;
    // 辞書順で 999.x.x → 1000.x.x の桁上がりが起きても取りこぼさないよう、先頭が '9' のときは上位桁も確認する
    if local.pinned.starts_with('9') {
        let major_digits = local.pinned.split('.').next().map_or(0, str::len);
        let next_prefix = format!("{OBJECT_PREFIX}1{}", "0".repeat(major_digits));
        let mut extra = fetch_pages(ctx, curl, &next_prefix, None, deadline)?;
        releases.append(&mut extra);
    }
    Ok(found(local, &releases, cutoff))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `google-cloud-sdk-<X.Y.Z>-windows-x86_64-bundled-python.zip` のみを受理し、他 OS・Python なし・不正版を除外する
    //! - GCS JSON API のページ応答のパースと、7 日猶予 (`cutoff`)・`skipped-versions.txt` の見送り判定が正しく効く
    //! - 本物の `win/gcloud/Install-Gcloud.ps1` と `skipped-versions.txt` を読める

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    #[test]
    fn filters_only_windows_bundled_python_zip_objects() {
        assert_eq!(
            object_version("google-cloud-sdk-596.0.0-windows-x86_64-bundled-python.zip"),
            Some("596.0.0")
        );
        assert_eq!(
            object_version("google-cloud-sdk-1000.1.2-windows-x86_64-bundled-python.zip"),
            Some("1000.1.2")
        );
        for ignore in [
            "google-cloud-sdk-596.0.0-windows-x86_64.zip",
            "google-cloud-sdk-596.0.0-linux-x86_64.tar.gz",
            "google-cloud-sdk-596.0.0-darwin-arm.tar.gz",
            "google-cloud-sdk-596.0-windows-x86_64-bundled-python.zip",
            "google-cloud-sdk-596.0.0-rc1-windows-x86_64-bundled-python.zip",
            "other-596.0.0-windows-x86_64-bundled-python.zip",
        ] {
            assert_eq!(object_version(ignore), None, "{ignore}");
        }
    }

    #[test]
    fn parses_gcs_json_and_applies_grace_and_skips() {
        let body = r#"{
            "nextPageToken": "tok+1/2=",
            "items": [
                {"name": "google-cloud-sdk-596.0.0-windows-x86_64-bundled-python.zip", "timeCreated": "2026-12-15T13:16:53.604Z"},
                {"name": "google-cloud-sdk-596.0.1-windows-x86_64-bundled-python.zip", "timeCreated": "2026-12-18T03:02:00.587Z"},
                {"name": "google-cloud-sdk-597.0.0-windows-x86_64-bundled-python.zip", "timeCreated": "2026-12-20T00:00:00.000Z"},
                {"name": "google-cloud-sdk-598.0.0-windows-x86_64-bundled-python.zip", "timeCreated": "2026-12-25T00:00:00.000Z"},
                {"name": "google-cloud-sdk-598.0.0-windows-x86_64.zip", "timeCreated": "2026-12-25T00:00:00.000Z"},
                {"name": "google-cloud-sdk-99.0.0-windows-x86_64-bundled-python.zip", "timeCreated": "2017-01-13T01:32:37.513Z"}
            ]
        }"#;
        let (items, next) = parse_gcs_page(body).unwrap();
        assert_eq!(next.as_deref(), Some("tok+1/2="));
        assert_eq!(items.len(), 5);

        let local = Local {
            pinned: "596.0.0".to_string(),
            skipped: vec![("596.0.1".to_string(), "不具合".to_string())],
        };
        let cutoff = crate::token_audit::parse_iso("2026-12-21T00:00:00Z").unwrap();
        let f = found(&local, &items, cutoff);
        assert_eq!(f.title, TITLE);
        assert_eq!(f.pinned, "596.0.0");
        assert_eq!(
            f.newer,
            vec![
                Newer {
                    version: "596.0.1".to_string(),
                    skipped: Some("不具合".to_string()),
                    age: Age::Unknown,
                },
                Newer {
                    version: "597.0.0".to_string(),
                    skipped: None,
                    age: Age::Ripe,
                },
                Newer {
                    version: "598.0.0".to_string(),
                    skipped: None,
                    age: Age::Young,
                },
            ]
        );
        assert_eq!(
            f.line().as_deref(),
            Some("Windows の Google Cloud CLI (gcloud): 596.0.0 → 597.0.0")
        );
    }

    #[test]
    fn reads_real_repo_ps1_and_skips() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let t = TempDir::new("gcloud-pin");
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
        assert_eq!(local.pinned, "596.0.1");
        assert!(local.skipped.is_empty());
    }
}
