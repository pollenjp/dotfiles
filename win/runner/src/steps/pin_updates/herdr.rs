//! herdr-app・herdr-core の、固定した版より新しい版。WSL の `nix/scripts/check-herdr-app-version.sh --json` を写した: `nix/pkgs/herdr-core/releases.json`
//! から固定した版を読んで確かめ (sha256 の形も)、隣の見送りの一覧を読み (`read_local`)、GitHub の tag (`vX.Y.Z`。呼ぶ側が GraphQL でまとめて
//! 引いて渡す) のうち固定した版より新しく、Windows の成果物が releases.herdr.dev にある (HEAD が 404 でない) ものを、古い順に出す
//! (`component`)。出た日は、その HEAD の Last-Modified (WSL の `published_at`。呼び出しを増やさない)。見送った版は HEAD を打たない。
//! 確かめられなければ、WSL の口の stderr に当たる行を返す。

use super::{
    Age, Found, Newer, Trouble, cannot_check, is_space, newer_than, read_fields, read_lines,
    remaining, run_split, timed_out, version_cmp, version_form,
};
use crate::context::Ctx;
use crate::jv::Jv;
use crate::process::{CommandSpec, Exit};
use std::path::Path;
use std::time::Instant;

/// 固定した版と sha256 (repo からの相対)
pub const RELEASES_REL: &str = "nix/pkgs/herdr-core/releases.json";
/// 見送りの一覧 (「app か core・版・理由」)
pub const SKIPPED_REL: &str = "nix/pkgs/herdr-core/skipped-versions.txt";
/// 版つきの成果物の置き場
pub const RELEASES_URL: &str = "https://releases.herdr.dev";
/// 部品ごとの名前・releases.json と見送りの一覧の鍵・GitHub の repo (WSL の json_component の引数と同じ並び)
pub const COMPONENTS: [(&str, &str, &str); 2] = [
    ("herdr-app", "app", "herdrdev/herdr-app"),
    ("herdr-core", "core", "herdrdev/herdr-core"),
];
/// sha256 の形を確かめる部品と target。並びは WSL が誤りの文に並べる順 (bash の連想配列の鍵の並び)
pub const SHA_KEYS: &[(&str, &str)] = &[
    ("app", "linux-x86_64"),
    ("app", "linux-aarch64"),
    ("core", "linux-aarch64"),
    ("app", "windows-x86_64"),
    ("core", "windows-x86_64"),
    ("core", "linux-x86_64"),
];
/// 版の形 (`^[0-9]+\.[0-9]+\.[0-9]+$`)
const PARTS_3: (usize, usize) = (3, 3);

/// releases.json の値 (WSL の `jq -r "<式> // \"\" | tostring"`。無い・null・false・途中が object でないなら空)
pub(super) fn pin(doc: &Jv, path: &[&str]) -> String {
    let mut v = doc;
    for k in path {
        v = match v {
            Jv::Object(_) => v.get(k).unwrap_or(&Jv::Null),
            _ => return String::new(),
        };
    }
    match v {
        Jv::Null | Jv::Bool(false) => String::new(),
        other => other.tostring(),
    }
}

/// `^[1-9][0-9]*$`
fn generation_form(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && (b'1'..=b'9').contains(&b[0]) && b.iter().all(u8::is_ascii_digit)
}

/// `^[0-9a-f]{64}$`
pub(super) fn sha_form(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `title_of` (herdr-core は Linux にも入るので「Windows の」を付けない)
pub fn title_of(name: &str) -> String {
    if name == "herdr-core" {
        name.to_string()
    } else {
        format!("Windows の {name}")
    }
}

/// 版つきの Windows の成果物の URL (WSL の `artifact_url <app か core> <版> windows-x86_64`)
pub fn artifact_url(kind: &str, version: &str) -> String {
    match kind {
        "app" => format!("{RELEASES_URL}/app/{version}/herdr-app-windows-x86_64.tar.gz"),
        _ => format!("{RELEASES_URL}/core/{version}/herdr-core-windows-x86_64.zip"),
    }
}

/// curl -sSIL の応答の、最後の応答の状態と Last-Modified (redirect の先まで見て、最後の `HTTP/… <3 桁>` と、その後ろの `last-modified:`。WSL の
/// `published_at` と同じく、状態の行ごとに Last-Modified を空に戻す)
pub fn final_response(lines: &[String]) -> (Option<String>, Option<String>) {
    let mut status = None;
    let mut modified = None;
    for l in lines {
        let l = l.strip_suffix('\r').unwrap_or(l);
        if let Some(rest) = l.strip_prefix("HTTP/") {
            let ver_len = rest
                .bytes()
                .take_while(|b| b.is_ascii_digit() || *b == b'.')
                .count();
            if ver_len == 0 {
                continue;
            }
            let Some(code) = rest[ver_len..].strip_prefix(' ') else {
                continue;
            };
            if code.len() >= 3 && code.as_bytes()[..3].iter().all(u8::is_ascii_digit) {
                status = Some(code[..3].to_string());
                modified = None;
            }
        } else if l
            .get(..14)
            .is_some_and(|h| h.eq_ignore_ascii_case("last-modified:"))
        {
            // WSL は `:` の後ろの空白を 1 つだけ落とす (`date -d` は前後の空白を読み飛ばす)
            modified = Some(l[14..].trim_matches(is_space).to_string());
        }
    }
    (status, modified)
}

/// HTTP の日時 (IMF-fixdate。`Wed, 12 Nov 2026 03:04:05 GMT`) を UNIX 秒にする。読めない・暦に無い日なら None (WSL の `date -d` は
/// ほかの形も読むが、releases.herdr.dev はこの形で返す)
pub fn http_date(s: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let f: Vec<&str> = s.split_ascii_whitespace().collect();
    let [wday, day, month, year, time, "GMT"] = f.as_slice() else {
        return None;
    };
    let wday = wday.strip_suffix(',')?;
    if !DAYS.contains(&wday) {
        return None;
    }
    let digits = |t: &str, n: usize| t.len() == n && t.bytes().all(|b| b.is_ascii_digit());
    let m = MONTHS.iter().position(|x| x == month)? + 1;
    let t: Vec<&str> = time.split(':').collect();
    if !digits(day, 2) || !digits(year, 4) || t.len() != 3 || !t.iter().all(|x| digits(x, 2)) {
        return None;
    }
    crate::token_audit::parse_iso(&format!("{year}-{m:02}-{day}T{}:{}:{}Z", t[0], t[1], t[2]))
}

/// 見送りの一覧 (鍵は (app か core, 版)。同じ鍵は後の行の理由。WSL の連想配列と同じ)。
type Skipped = Vec<((String, String), String)>;

fn read_skipped(ctx: &Ctx) -> Result<Skipped, Trouble> {
    let path = ctx.repo_path(SKIPPED_REL);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = match std::fs::read(&path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => {
            return Err(vec![format!(
                "!! 確かめられなかった: 見送りの一覧が読めません ({SKIPPED_REL}): {e}"
            )]);
        }
    };
    let mut out: Skipped = Vec::new();
    for (i, raw) in read_lines(&text).into_iter().enumerate() {
        let n = i + 1;
        let line = if n == 1 {
            raw.strip_prefix('\u{feff}').unwrap_or(raw)
        } else {
            raw
        };
        let line = line.strip_suffix('\r').unwrap_or(line);
        let t = line.trim_start_matches(is_space);
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let f = read_fields(line, 3);
        let (kind, v, reason) = (f[0], f[1], f[2]);
        if !(kind == "app" || kind == "core") || !version_form(v, PARTS_3) || reason.is_empty() {
            return Err(vec![
                format!(
                    "!! 確かめられなかった: 見送りの一覧の {n} 行目が読めません ({SKIPPED_REL}): {line}"
                ),
                "   1 行に「app か core・版・理由」を空白で区切って書く (例: app 0.1.14 試したら窓が開かなかった)。".to_string(),
            ]);
        }
        let key = (kind.to_string(), v.to_string());
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, r)) => *r = reason.to_string(),
            None => out.push((key, reason.to_string())),
        }
    }
    Ok(out)
}

/// repo のファイルから読んだもの (固定した版と見送りの一覧)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub app: String,
    pub core: String,
    skipped: Skipped,
}

impl Local {
    /// 部品 (app か core) の固定した版
    pub fn pinned(&self, kind: &str) -> &str {
        if kind == "app" { &self.app } else { &self.core }
    }
}

/// releases.json から固定した版を読んで確かめ (sha256 の形も)、見送りの一覧を読む (WSL の check-herdr-app-version.sh の --json の前半。
/// ネットワークを使わない)。読めなければ app と core の 2 つとも確かめられない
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
    let app_version = pin(&doc, &["app", "version"]);
    let core_version = pin(&doc, &["core", "version"]);
    let core_generation = pin(&doc, &["core", "generation"]);
    let mut bad = String::new();
    if !version_form(&app_version, PARTS_3) {
        bad.push_str(&format!(" app.version={app_version}"));
    }
    if !version_form(&core_version, PARTS_3) {
        bad.push_str(&format!(" core.version={core_version}"));
    }
    if !generation_form(&core_generation) {
        bad.push_str(&format!(" core.generation={core_generation}"));
    }
    for (kind, target) in SHA_KEYS {
        let sha = pin(&doc, &[kind, "sha256", target]);
        if !sha_form(&sha) {
            bad.push_str(&format!(" {kind}.sha256.{target}={sha}"));
        }
    }
    if !bad.is_empty() {
        return Err(vec![format!(
            "!! releases.json から固定した版と sha256 を読めません ({}): {label}",
            &bad[1..]
        )]);
    }
    Ok(Local {
        app: app_version,
        core: core_version,
        skipped: read_skipped(ctx)?,
    })
}

/// tag の名前から、版の形の tag (`vX.Y.Z`) の版を古い順に (WSL の `tag_versions`)
pub fn tag_versions(tags: &[String]) -> Vec<String> {
    let mut versions: Vec<String> = tags
        .iter()
        .filter_map(|l| l.strip_prefix('v'))
        .filter(|v| version_form(v, PARTS_3))
        .map(str::to_string)
        .collect();
    versions.sort_by(|a, b| version_cmp(a, b));
    versions
}

/// 成果物の HEAD の結果
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    /// 成果物が無い (404。この版に Windows の成果物が無い)
    Missing,
    /// 公開された時刻 (Last-Modified。UNIX 秒)
    Published(i64),
    /// 出た日を確かめられない (ほかの HTTP の状態・つながらない・Last-Modified が無いか読めない・curl が無い)。わけの行
    Unknown(Vec<String>),
}

/// 版つきの Windows の成果物の HEAD を打ち、出た日を読む (WSL の `published_at`)。待つ上限を過ぎていれば打たない。
pub fn head(ctx: &Ctx, curl: Option<&Path>, url: &str, deadline: Instant) -> Head {
    let Some(curl) = curl else {
        return Head::Unknown(vec!["curl が見つからない".to_string()]);
    };
    let Some(limit) = remaining(deadline) else {
        return Head::Unknown(timed_out(&[]));
    };
    let r = run_split(
        ctx,
        CommandSpec::new(curl)
            .arg("-sSIL")
            .arg("--max-time")
            .arg("60")
            .arg(url)
            .timeout(limit),
    );
    match &r.exit {
        Exit::Code(0) => {}
        Exit::TimedOut => return Head::Unknown(timed_out(&r.err)),
        Exit::SpawnFailed(e) => {
            return Head::Unknown(vec![format!("curl を起こせなかった: {e}")]);
        }
        other => {
            let mut why = r.err.clone();
            if why.is_empty() {
                why.push(format!("curl が落ちた ({other:?})"));
            }
            return Head::Unknown(why);
        }
    }
    match final_response(&r.out) {
        (Some(s), _) if s == "404" => Head::Missing,
        (Some(s), Some(lm)) if s == "200" && !lm.is_empty() => match http_date(&lm) {
            Some(t) => Head::Published(t),
            None => Head::Unknown(vec![format!("Last-Modified が読めない: {lm}")]),
        },
        (Some(s), _) if s == "200" => Head::Unknown(vec!["Last-Modified が無い".to_string()]),
        (Some(s), _) => Head::Unknown(vec![format!("HTTP {s}")]),
        (None, _) => Head::Unknown(vec!["HTTP の状態の行が無い".to_string()]),
    }
}

/// 1 つの部品 (app か core) の新しい版 (WSL の `json_component`)。`tags` は GitHub の tag の名前の全部。見送っていない新しい版ごとに HEAD を
/// 打ち、成果物の無い (404) 版は数えず、出た日 (Last-Modified) が `cutoff` 以前なら猶予がたった版にする。出た日を確かめられない版が
/// あれば、その部品は確かめられない (WSL の --json の datesProblem。依存の更新の skill もその名前を確かめられないとする)。
pub fn component(
    ctx: &Ctx,
    curl: Option<&Path>,
    local: &Local,
    (name, kind): (&str, &str),
    tags: &[String],
    cutoff: i64,
    deadline: Instant,
) -> Result<Found, Trouble> {
    let pinned = local.pinned(kind);
    let mut newer = Vec::new();
    for v in tag_versions(tags) {
        if v.is_empty() || !newer_than(&v, pinned) {
            continue;
        }
        // 見送った版は数えない (成果物の HEAD も打たない)
        if let Some((_, reason)) = local
            .skipped
            .iter()
            .find(|((k, sv), _)| k == kind && *sv == v)
        {
            newer.push(Newer {
                version: v,
                skipped: Some(reason.clone()),
                age: Age::Unknown,
            });
            continue;
        }
        let url = artifact_url(kind, &v);
        let age = match head(ctx, curl, &url, deadline) {
            // Windows の成果物が無い版は入れない
            Head::Missing => continue,
            Head::Published(t) if t <= cutoff => Age::Ripe,
            Head::Published(_) => Age::Young,
            Head::Unknown(why) => {
                return Err(cannot_check(
                    &format!(
                        "出た日を確かめられなかった: {kind} {v} の成果物の公開日 (HEAD の Last-Modified) を読めない: {url}"
                    ),
                    &[&why.join("\n")],
                ));
            }
        };
        newer.push(Newer {
            version: v,
            skipped: None,
            age,
        });
    }
    Ok(Found {
        title: title_of(name),
        pinned: pinned.to_string(),
        newer,
    })
}
