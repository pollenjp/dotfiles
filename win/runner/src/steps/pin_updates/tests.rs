//! ## 確かめること
//!
//! runner だけの試験 (偽の Sys。Windows の CI でも流れる。偽の gh は GraphQL の問い合わせの別名とパスを読んで、作り物の winget-pkgs・release・
//! tag から答える。もとは WSL の setup の手順の試験のケースと、check-winget-version.test.sh・check-herdr-app-version.test.sh の JSON の口のうち
//! setup が使うもの):
//! - gh が無い・ログインしていないなら、確かめられないと 1 行出して manual (名前は確かめない)。SSH の会話なら見込みを添える。token は出さない
//! - 見送っていない新しい版のうち、出てから 7 日以上たった版があれば、頼み方の見出しと名前ごとの 1 行 (4 つ以上は頭と末尾と個数) を出し、行は ·
//!   (終了コードに数えない)。GitHub は GraphQL の 1 回の問い合わせで読み、herdr-app と herdr-core の出た日は HEAD の Last-Modified
//! - 出た日: winget-pkgs に載った日 (7 日前の commit の木にあるか)・GitHub の release (openssh は asset の MSI、git は v<X.Y.Z>.windows.<N>、
//!   gh は v<X.Y.Z>。draft・出た時刻の無い release は数えず、同じ鍵は早く出た方)・herdr の Last-Modified。境目はちょうど 7 日
//! - 7 日たっていない版だけ・出た日の分からない版だけ (合う release が無い) なら知らせない。新しい版が無い・見送った版だけでも「無い」の 1 行で ✔。
//!   パッケージのディレクトリごと 7 日以内に載った (7 日前の木に無い。本物の API と同じく null と NOT_FOUND の誤りで答える) ときも ✔
//! - herdr-app に 7 日たった見送っていない新しい版があれば、続きの行の末尾に keys.json の注意を 2 行。herdr-core だけ・herdr-app は見送った版か
//!   7 日たっていない版だけ・windowsHerdr が false なら添えない
//! - 名前の on/off: windowsNtn・windowsClaudeCode・windowsHerdr (herdr-app・herdr-core)・windowsOpenssh・windowsTailscale・windowsCodex・windowsAgy (既定は off) と、bootstrap の 4 つと
//!   ghq・fzf・starship・mise は Windows の ghq に dotfiles の clone があるときだけ。同じものを入れる手順と同じ switch (ghq・fzf・starship・mise を入れる手順は
//!   いつも on の Windows にしか無い手順で、bootstrap の clone の runner が流す)。問い合わせには on の名前だけが入る
//! - 確かめられない名前はわけを添えて 1 行出して failed (ほかの名前の知らせる版は知らせる。わけは最初の名前のもの): 問い合わせの全体の失敗
//!   (gh の stderr・JSON でない応答・上限を過ぎた。全部の名前)・別名だけの失敗 (その名前だけ。出た日の一覧の失敗は、見送っていない新しい版が
//!   あるときだけ。NOT_FOUND のほかの誤りの付いた null も)・パッケージが無い (今の木の NOT_FOUND)・版のディレクトリが無い (pwsh の Preview だけも)・
//!   ps1 と見送りの一覧の誤り (問い合わせに入れない)
//! - winget-pkgs の版: 固定した版より新しい版を sort -V の古い順に、見送った版は理由つきで (知らせない)。版の形でないディレクトリ・ファイル・pwsh の
//!   Preview は数えない。固定した版の形 (tailscale は X.Y.Z だけ)。見送りの一覧の BOM・CRLF・注釈・同じ版は初めの行
//! - herdr-app・herdr-core: tag の vX.Y.Z のうち新しい版で、Windows の成果物の HEAD が (redirect の先で) 404 の版は数えない。見送った版は HEAD を
//!   打たない。HEAD が落ちた・200 でない・Last-Modified が無いか読めない・curl が無いときは、その部品を確かめられない。tag は 100 件ずつ全部読む。
//!   releases.json の誤り・見送りの一覧の誤りは 2 つとも確かめられない
//! - codex・claude-code: nix/pkgs/<名前>/releases.json の版より新しい、openai/codex・anthropics/claude-code の release (新しく作った順に 100 件) の
//!   tag rust-v<X.Y.Z>・v<X.Y.Z> を sort -V の古い順に (alpha などの後ろの付いた tag・頭の違う tag・draft・出た時刻の無い release は数えず、同じ版は
//!   早く出た方の日)。見送った版は理由つきで (知らせない)。releases.json の誤り (版の形・target の sha256 の形・足りない target と余分な target)・
//!   見送りの一覧の誤り・release の一覧の別名の失敗は確かめられない
//! - gh の GraphQL と curl は、上限 (60 秒) の残りまでしか待たない。上限を過ぎていれば打たない
//! - check・dry-run・apply は同じで、何も書かない。2 フェーズの apply は Phase 1 の答えを使い、確かめられなくても問い合わせ直さない
//! - sort -V の比べ方 (filevercmp とバイト列)・bash の read の切り方・reason_of・HTTP の日時・問い合わせの文と応答の読み方
//! - check-*.sh の字と比べる (名前ごとの題と ps1 と param と変数と版の形と例と Preview と出た日の取り方・herdr-app・herdr-core の取得元と title・
//!   codex・claude-code の releases.json と見送りの一覧の場所・repo・tag の形・target・件数・誤りの文の形)
//!
//! WSL の版との突き合わせ (Linux。bash と jq があれば流れ、`DOTFILES_WIN_BASH_PARITY=1` なら無いと落ちる):
//! - WSL の check-winget-version.sh --json --dates <名前>・check-herdr-app-version.sh --json・check-codex-version.sh --json・
//!   check-claude-code-version.sh --json と runner を、同じ
//!   作り物の winget-pkgs・release・tag・
//!   成果物 (WSL の偽の gh には REST の形の答えのファイルに置いて、偽の gh が check-*.sh の GraphQL の問い合わせに答え、runner には
//!   GraphQL の答えに直して) と同じ repo のファイルで流し、新しい版 (と見送った理由) と、出てから 7 日
//!   たったか (WSL の age が 7 以上か) が同じ。確かめられなかったときは stderr の行 (repo のファイルの誤り) か、出た日の失敗が同じ
//! - 同じ作り物で流した依存の更新の skill の口 (windows-pin-updates.sh --candidates --json --grace 7) の猶予 7 日の上げ先が、runner の知らせる版の
//!   いちばん新しいものと同じ (確かめられない名前は、どちらも確かめられない)
//! - 比べ方が sort -V と同じ

use super::github::{self, Reply};
use super::herdr::{SHA_KEYS, artifact_url, final_response, http_date, title_of};
use super::winget::{Dates, PinSource, ReleaseKey, SPECS, id_value, manifest_dir, pinned_value};
use super::*;
use crate::host::{Groups, parse};
use crate::manifest::Roots;
use crate::process::RunResult;
use crate::testutil::{FakeSys, TempDir, stderr_line};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

const GH: &str = "/fake/gh";
const CURL: &str = "/fake/curl";
const CHECK: Mode = Mode::Check;
const DAY: i64 = 86_400;
/// 猶予 (秒)
const GRACE: i64 = GRACE_DAYS as i64 * DAY;
/// 問い合わせの winget-pkgs の頭
const WINGET_REPO: &str = "winget: repository(owner: \"microsoft\", name: \"winget-pkgs\")";

/// 今の UNIX 秒
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// `days` 日前の UNIX 秒
fn ago(days: i64) -> i64 {
    now() - days * DAY
}

/// 名前ごとの作り物の固定した版とパッケージ ID (ID は本物と同じ。manifest のディレクトリを組むため)
fn pinned_of(name: &str) -> &'static str {
    match name {
        "openssh" => "10.1.0.0",
        "google-japanese-input" => "3.35.6300.0",
        "ntn" => "0.23.28",
        "claude-code" => "2.1.318",
        "tailscale" => "1.104.5",
        "ghq" => "1.12.0",
        "fzf" => "0.75.0",
        "starship" => "1.27.0",
        "mise" => "2026.12.0",
        "codex" => "0.170.0",
        "agy" => "1.5.14",
        "thorium" => "3.5.1",
        "orca" => "1.4.286",
        "glab" => "1.140.0",
        "aws-cli" => "2.44.1",
        "gcloud" => "596.0.0",
        "cua-driver" => "0.73.7",
        "git" => "2.56.0.4",
        "gh" => "2.103.3",
        "pwsh" => "7.6.10.0",
        "vs-buildtools" => "17.14.44",
        "rustup" => "1.29.3",
        "herdr-app" => "0.1.15",
        "herdr-core" => "0.1.21",
        other => panic!("知らない名前: {other}"),
    }
}

fn id_of(name: &str) -> &'static str {
    match name {
        "openssh" => "Microsoft.OpenSSH.Preview",
        "google-japanese-input" => "Google.JapaneseIME",
        "ntn" => "Notion.ntn",
        "tailscale" => "Tailscale.Tailscale",
        "ghq" => "x-motemen.ghq",
        "fzf" => "junegunn.fzf",
        "starship" => "Starship.Starship",
        "mise" => "jdx.mise",
        "agy" => "Google.AntigravityCLI",
        "thorium" => "EDRLab.Thorium",
        "orca" => "StablyAI.Orca",
        "glab" => "GLab.GLab",
        "aws-cli" => "Amazon.AWSCLI",
        "git" => "Git.Git",
        "gh" => "GitHub.cli",
        "pwsh" => "Microsoft.PowerShell",
        "vs-buildtools" => "Microsoft.VisualStudio.2022.BuildTools",
        "rustup" => "Rustlang.Rustup",
        other => panic!("winget でない名前: {other}"),
    }
}

fn spec_of(name: &str) -> &'static winget::WingetSpec {
    SPECS.iter().find(|s| s.name == name).unwrap()
}

/// ps1 の作り物 (本物と同じく BOM 付きで、param の頭に固定した版、関数の中に ID の変数)
fn ps1_text(params: &[(&str, &str)], ids: &[(&str, &str)]) -> String {
    let mut s = "\u{feff}<#\n.SYNOPSIS\n作り物\n#>\n[CmdletBinding()]\nparam(\n".to_string();
    for (p, v) in params {
        s.push_str(&format!("    [string]${p} = '{v}',\n"));
    }
    s.push_str("    [switch]$Check\n)\n\nfunction Get-Ids {\n");
    for (var, id) in ids {
        s.push_str(&format!("    ${var} = '{id}'\n"));
    }
    s.push_str("}\n");
    s
}

/// codex の releases.json の作り物 (版と、5 つの target の sha256)
fn codex_releases_json(version: &str) -> String {
    pinned_releases_json(&codex::TARGETS, version)
}

/// claude-code の releases.json の作り物 (版と、5 つの target の sha256)
fn claude_code_releases_json(version: &str) -> String {
    pinned_releases_json(&claude_code::TARGETS, version)
}

/// GitHub の release から入れるもの (codex・claude-code) の releases.json の作り物 (版と、target ごとの sha256)
fn pinned_releases_json(targets: &[&str], version: &str) -> String {
    let sha: Vec<String> = targets
        .iter()
        .zip(['a', 'b', 'c', 'd', 'e'])
        .map(|(t, c)| format!("\"{t}\": \"{}\"", c.to_string().repeat(64)))
        .collect();
    format!(
        "{{\n  \"comment\": \"作り物\",\n  \"version\": \"{version}\",\n  \"sha256\": {{{}}}\n}}\n",
        sha.join(", ")
    )
}

fn releases_json(app: &str, core: &str, generation: &str) -> String {
    let sha = |c: char| c.to_string().repeat(64);
    format!(
        "{{\n  \"comment\": \"作り物\",\n  \"app\": {{\"version\": \"{app}\", \"sha256\": {{\"linux-aarch64\": \"{}\", \"linux-x86_64\": \"{}\", \"windows-x86_64\": \"{}\"}}}},\n  \"core\": {{\"version\": \"{core}\", \"generation\": {generation}, \"sha256\": {{\"linux-aarch64\": \"{}\", \"linux-x86_64\": \"{}\", \"windows-x86_64\": \"{}\"}}}}\n}}\n",
        sha('e'),
        sha('f'),
        sha('a'),
        sha('b'),
        sha('c'),
        sha('d')
    )
}

/// 作り物の `win/pins.json` を組む (`overrides` で特定のツールの定義を上書きできる)
fn pins_json_text(overrides: &[(&str, Value)]) -> String {
    let mut tools = serde_json::Map::new();
    for s in SPECS.iter().filter(|s| s.pin_source == PinSource::PinsJson) {
        tools.insert(
            s.name.to_string(),
            json!({
                "kind": "winget",
                "package_id": id_of(s.name),
                "version": pinned_of(s.name),
            }),
        );
    }
    tools.insert(
        "cua-driver".to_string(),
        json!({
            "kind": "release",
            "version": pinned_of("cua-driver"),
            "releases": {
                pinned_of("cua-driver"): { "zip": "a".repeat(64) }
            }
        }),
    );
    tools.insert(
        "gcloud".to_string(),
        json!({
            "kind": "release",
            "version": pinned_of("gcloud"),
            "releases": {
                pinned_of("gcloud"): { "zip": "b".repeat(64) }
            }
        }),
    );
    for (k, v) in overrides {
        tools.insert((*k).to_string(), v.clone());
    }
    json!({
        "schema_version": 1,
        "tools": tools,
    })
    .to_string()
}

/// `base` に作り物の repo のファイル (`win/pins.json`・`Install-Bootstrap.ps1`・`releases.json`) を書く (見送りの一覧は無い)。
fn write_repo(base: &Path) {
    let write = |rel: &str, text: &str| {
        let p = crate::context::join_segments(base, rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write(crate::pins::PINS_REL, &pins_json_text(&[]));
    let mut params: Vec<(&str, &str)> = Vec::new();
    let mut ids: Vec<(&str, &str)> = Vec::new();
    for s in SPECS {
        if let PinSource::BootstrapPs1 {
            version_param,
            id_var,
        } = s.pin_source
        {
            params.push((version_param, pinned_of(s.name)));
            ids.push((id_var, id_of(s.name)));
        }
    }
    write(
        "win/bootstrap/Install-Bootstrap.ps1",
        &ps1_text(&params, &ids),
    );
    write(
        "nix/pkgs/herdr-core/releases.json",
        &releases_json(pinned_of("herdr-app"), pinned_of("herdr-core"), "1"),
    );
    write(
        codex::RELEASES_REL,
        &codex_releases_json(pinned_of("codex")),
    );
    write(
        claude_code::RELEASES_REL,
        &claude_code_releases_json(pinned_of("claude-code")),
    );
}

/// 偽の gh・curl の 1 つの答え
#[derive(Clone, Debug)]
struct Answer {
    exit: Exit,
    out: Vec<String>,
    err: Vec<String>,
}

impl Answer {
    fn ok(out: &[&str]) -> Answer {
        Answer {
            exit: Exit::Code(0),
            out: out.iter().map(|s| s.to_string()).collect(),
            err: Vec::new(),
        }
    }

    fn fail(code: i32, out: &[&str], err: &[&str]) -> Answer {
        Answer {
            exit: Exit::Code(code),
            out: out.iter().map(|s| s.to_string()).collect(),
            err: err.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn timed_out() -> Answer {
        Answer {
            exit: Exit::TimedOut,
            out: Vec::new(),
            err: Vec::new(),
        }
    }
}

/// UNIX 秒を HTTP の日時 (IMF-fixdate) にする
fn http_date_of(secs: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let f = crate::fsutil::utc_fields(
        std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(secs as u64),
    );
    // 1970-01-01 は木曜
    let wday = DAYS[((secs.div_euclid(DAY) + 3) % 7) as usize];
    format!(
        "{wday}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        f[2],
        MONTHS[(f[1] - 1) as usize],
        f[0],
        f[3],
        f[4],
        f[5]
    )
}

/// curl -sSIL の答え: 状態の行を並べる (redirect なら 301 の後ろに最後の状態)。200 には `published` の Last-Modified を付ける
fn head(codes: &[&str], published: i64) -> Answer {
    let mut out = Vec::new();
    for c in codes {
        out.push(format!("HTTP/2 {c}"));
        if *c == "200" {
            out.push(format!("last-modified: {}", http_date_of(published)));
        }
        out.push(String::new());
    }
    Answer {
        exit: Exit::Code(0),
        out,
        err: Vec::new(),
    }
}

/// winget-pkgs の manifest のディレクトリの中の項目 (版のディレクトリかファイル) と、載った時刻
#[derive(Clone, Debug)]
struct Entry {
    name: String,
    dir: bool,
    added: i64,
}

/// `days` 日前に載った版のディレクトリ
fn dir_ago(name: &str, days: i64) -> Entry {
    Entry {
        name: name.to_string(),
        dir: true,
        added: ago(days),
    }
}

/// 30 日前に載った版のディレクトリ (`file:` で始まる名前はファイル)
fn entries(names: &[&str]) -> Vec<Entry> {
    names
        .iter()
        .map(|n| match n.strip_prefix("file:") {
            Some(f) => Entry {
                name: f.to_string(),
                dir: false,
                added: ago(30),
            },
            None => dir_ago(n, 30),
        })
        .collect()
}

/// GitHub の release
#[derive(Clone, Debug)]
struct Rel {
    tag: String,
    /// 出た時刻 (draft は無い)
    published: Option<i64>,
    draft: bool,
    assets: Vec<String>,
}

/// 名前の版 `v` の release (tag と asset は名前ごとの形)
fn rel_of(name: &str, v: &str, published: i64) -> Rel {
    let (tag, assets) = match name {
        "openssh" => (
            format!("v{v}p1-Preview"),
            vec![
                format!("OpenSSH-ARM64-v{v}.msi"),
                format!("OpenSSH-Win64-v{v}.msi"),
                "OpenSSH-Win64.zip".to_string(),
            ],
        ),
        "git" => {
            let parts: Vec<&str> = v.split('.').collect();
            let n = parts.get(3).copied().unwrap_or("1");
            (format!("v{}.windows.{n}", parts[..3].join(".")), Vec::new())
        }
        "codex" => (format!("{}{v}", codex::TAG_PREFIX), Vec::new()),
        "claude-code" => (format!("{}{v}", claude_code::TAG_PREFIX), Vec::new()),
        "cua-driver" => (format!("{}{v}", cua_driver::TAG_PREFIX), Vec::new()),
        _ => (format!("v{v}"), Vec::new()),
    };
    Rel {
        tag,
        published: Some(published),
        draft: false,
        assets,
    }
}

/// 名前の出た日を引く GitHub の repo (release で数える名前だけ。codex・claude-code は版の一覧も release から読む)
fn release_repo(name: &str) -> Option<&'static str> {
    if name == CODEX {
        return Some(codex::REPO);
    }
    if name == CLAUDE_CODE {
        return Some(claude_code::REPO);
    }
    match spec_of(name).dates {
        Dates::Release { repo, .. } => Some(repo),
        Dates::Winget => None,
    }
}

/// `s` の中の `open` と `close` の間の字
fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let i = s.find(open)? + open.len();
    let j = s[i..].find(close)? + i;
    Some(&s[i..j])
}

/// 問い合わせの `<別名>: file(path: "<パス>")` を並べる
fn files_of(q: &str) -> Vec<(&str, &str)> {
    q.match_indices(": file(path: \"")
        .map(|(i, m)| {
            let alias = q[..i].rsplit(' ').next().unwrap();
            let rest = &q[i + m.len()..];
            (alias, &rest[..rest.find('"').unwrap()])
        })
        .collect()
}

/// 問い合わせの `<別名>: repository(owner: "<o>", name: "<n>") …` を、別名・`o/n`・次の repository までの字で並べる
fn repositories_of(q: &str) -> Vec<(&str, String, &str)> {
    let starts: Vec<usize> = q
        .match_indices(": repository(owner: \"")
        .map(|(i, _)| i)
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(k, &i)| {
            let alias = q[..i].rsplit(' ').next().unwrap();
            let end = starts.get(k + 1).copied().unwrap_or(q.len());
            let seg = &q[i..end];
            let owner = between(seg, "owner: \"", "\"").unwrap();
            let name = between(seg, "name: \"", "\"").unwrap();
            (alias, format!("{owner}/{name}"), seg)
        })
        .collect()
}

/// 偽の GitHub (GraphQL) と releases.herdr.dev の答え
#[derive(Clone, Default)]
struct Net {
    no_login: bool,
    /// manifest のディレクトリ → 項目 (無ければディレクトリが無い)
    winget: BTreeMap<String, Vec<Entry>>,
    /// repo (owner/name) → release (新しく作った順。無ければ repo が無い)
    releases: BTreeMap<String, Vec<Rel>>,
    /// repo → tag の名前 (無ければ repo が無い)
    tags: BTreeMap<String, Vec<String>>,
    /// 落とす別名 (`winget` も) → errors の文 (値は null)
    broken: BTreeMap<String, String>,
    /// GraphQL の答えを丸ごと差し替える
    graphql: Option<Answer>,
    /// URL → HEAD の答え (無ければ 200 と 30 日前の Last-Modified)
    heads: BTreeMap<String, Answer>,
    /// GCS JSON API の答え (無ければ空の items)
    gcs: Option<Answer>,
}

impl Net {
    /// GraphQL の問い合わせに答える (本物と同じく、落ちた別名を null にして errors に足し、errors があれば終了コード 1 と stderr の 1 行。
    /// 木に無いパスの `file(path:)` と、無い repo は `type: NOT_FOUND`。`broken` の別名は type の無い誤り)
    fn graphql(&self, q: &str) -> Answer {
        if let Some(a) = &self.graphql {
            return a.clone();
        }
        let mut data = serde_json::Map::new();
        let mut errors: Vec<Value> = Vec::new();
        let mut fail = |path: Vec<&str>, kind: Option<&str>, msg: &str| {
            let mut e = json!({"path": path, "message": msg});
            if let Some(k) = kind {
                e["type"] = json!(k);
            }
            errors.push(e);
        };
        if q.contains(WINGET_REPO) {
            let until = between(q, "history(until: \"", "\"")
                .map(|u| crate::token_audit::parse_iso(u).unwrap());
            let mut commit = serde_json::Map::new();
            let mut node = serde_json::Map::new();
            for (alias, path) in files_of(q) {
                let old = alias.starts_with("o_");
                let shown: Option<Vec<&Entry>> = self.winget.get(path).map(|es| {
                    es.iter()
                        .filter(|e| !old || e.added <= until.unwrap())
                        .collect()
                });
                let value = match shown {
                    // git の木に空のディレクトリは無い (載る前は、ディレクトリごと無い)
                    Some(es) if !old || !es.is_empty() => json!({"object": {"entries": es
                        .iter()
                        .map(|e| json!({"name": e.name, "type": if e.dir { "tree" } else { "blob" }}))
                        .collect::<Vec<_>>()}}),
                    _ => Value::Null,
                };
                let (map, mut epath) = if old {
                    (&mut node, vec!["winget", "object", "history", "nodes", "0"])
                } else {
                    (&mut commit, vec!["winget", "object"])
                };
                epath.push(alias);
                if let Some(msg) = self.broken.get(alias) {
                    map.insert(alias.to_string(), Value::Null);
                    fail(epath, None, msg);
                } else {
                    if value.is_null() {
                        // 本物の API は、木に無いパスに NOT_FOUND の誤りを付ける
                        fail(
                            epath,
                            Some("NOT_FOUND"),
                            &format!("Could not resolve file for path '{path}'."),
                        );
                    }
                    map.insert(alias.to_string(), value);
                }
            }
            if until.is_some() {
                commit.insert("history".into(), json!({"nodes": [node]}));
            }
            match self.broken.get("winget") {
                Some(msg) => {
                    data.insert("winget".into(), Value::Null);
                    fail(vec!["winget"], None, msg);
                }
                None => {
                    data.insert("winget".into(), json!({"object": commit}));
                }
            }
        }
        for (alias, repo, seg) in repositories_of(q) {
            if alias == "winget" {
                continue;
            }
            let known = if alias.starts_with("r_") {
                self.releases.contains_key(&repo)
            } else {
                self.tags.contains_key(&repo)
            };
            if let Some(msg) = self.broken.get(alias) {
                data.insert(alias.into(), Value::Null);
                fail(vec![alias], None, msg);
                continue;
            }
            if !known {
                data.insert(alias.into(), Value::Null);
                fail(
                    vec![alias],
                    Some("NOT_FOUND"),
                    &format!("Could not resolve to a Repository with the name '{repo}'."),
                );
                continue;
            }
            let v = if alias.starts_with("r_") {
                let first: usize = between(seg, "releases(first: ", ",")
                    .unwrap()
                    .parse()
                    .unwrap();
                let assets = seg.contains("releaseAssets(first: 100) { nodes { name } }");
                let nodes: Vec<Value> = self.releases[&repo]
                    .iter()
                    .take(first)
                    .map(|r| {
                        let mut n = json!({"tagName": r.tag, "publishedAt": r.published.map(iso_utc), "isDraft": r.draft});
                        if assets {
                            n["releaseAssets"] = json!({"nodes": r.assets.iter().map(|a| json!({"name": a})).collect::<Vec<_>>()});
                        }
                        n
                    })
                    .collect();
                json!({"releases": {"nodes": nodes}})
            } else {
                assert!(alias.starts_with("t_"), "知らない別名: {alias}");
                assert!(
                    seg.contains("refs(refPrefix: \"refs/tags/\", first: 100"),
                    "{seg}"
                );
                let tags = &self.tags[&repo];
                let start: usize = between(seg, "after: \"", "\"")
                    .map(|c| c.parse().unwrap())
                    .unwrap_or(0);
                let end = (start + 100).min(tags.len());
                let next = end < tags.len();
                json!({"refs": {
                    "pageInfo": {"hasNextPage": next, "endCursor": next.then(|| end.to_string())},
                    "nodes": tags[start..end].iter().map(|t| json!({"name": t})).collect::<Vec<_>>()
                }})
            };
            data.insert(alias.into(), v);
        }
        let mut body = json!({ "data": data });
        if !errors.is_empty() {
            body["errors"] = json!(errors);
        }
        Answer {
            exit: Exit::Code(if errors.is_empty() { 0 } else { 1 }),
            out: vec![body.to_string()],
            err: errors
                .first()
                .map(|e| format!("gh: {}", e["message"].as_str().unwrap()))
                .into_iter()
                .collect(),
        }
    }

    fn answer(&self, c: &CommandSpec) -> Answer {
        let args = c.args_lossy();
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        match (c.program.to_string_lossy().as_ref(), a.as_slice()) {
            // 並列の check の共有キャッシュは --hostname github.com を付けて打つ (cache::RunCache::gh_auth_ok)
            (GH, ["auth", "token"] | ["auth", "token", "--hostname", "github.com"]) => {
                if self.no_login {
                    Answer::fail(1, &[], &["no oauth token found for github.com"])
                } else {
                    Answer::ok(&["gho_fake"])
                }
            }
            (GH, ["api", "graphql", "-f", q]) if q.starts_with("query=") => {
                self.graphql(&q["query=".len()..])
            }
            (CURL, ["-sSIL", "--max-time", "60", url]) => self
                .heads
                .get(*url)
                .cloned()
                .unwrap_or_else(|| head(&["200"], ago(30))),
            (CURL, ["-fsSL", "--max-time", "60", url]) if url.starts_with(gcloud::GCS_API_BASE) => {
                self.gcs
                    .clone()
                    .unwrap_or_else(|| Answer::ok(&[r#"{"items":[]}"#]))
            }
            (p, a) => panic!("知らないコマンド: {p} {a:?}"),
        }
    }

    /// この答えを返す偽の口 (stderr の行は印を付ける)
    fn sys(&self) -> FakeSys {
        let net = self.clone();
        FakeSys::new(move |c| {
            let a = net.answer(c);
            let mut output = a.out.clone();
            output.extend(a.err.iter().map(|e| stderr_line(e)));
            RunResult {
                exit: a.exit,
                output,
            }
        })
    }
}

/// 作り物の Windows と repo と GitHub。
struct World {
    t: TempDir,
    host: String,
    env: Vec<(String, String)>,
    no_gh: bool,
    no_curl: bool,
    net: Net,
}

/// 流した結果
struct Ran {
    outcomes: Vec<Outcome>,
    /// 手順の出力の行
    out: Vec<String>,
    /// 打ったコマンド (`gh …`・`curl …`)
    calls: Vec<String>,
    specs: Vec<CommandSpec>,
}

impl Ran {
    /// GraphQL の問い合わせの文 (打った順)
    fn queries(&self) -> Vec<String> {
        self.specs
            .iter()
            .filter_map(|c| {
                let a = c.args_lossy();
                (a.len() == 4 && a[0] == "api" && a[1] == "graphql")
                    .then(|| a[3]["query=".len()..].to_string())
            })
            .collect()
    }
}

impl World {
    /// グループ minimum に Claude Code・herdr-app・ntn・OpenSSH を足したホスト (tailscale は off)・bootstrap の clone は無い・どの名前も固定した版が
    /// 最新 (30 日前に出た)
    fn new() -> World {
        let t = TempDir::new("pin-updates");
        write_repo(&t.path().join("repo"));
        std::fs::create_dir_all(t.path().join("home")).unwrap();
        let mut w = World {
            t,
            host: "group = \"minimum\"\n[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nwindowsNtn = true\nwindowsOpenssh = true\n"
                .to_string(),
            env: Vec::new(),
            no_gh: false,
            no_curl: false,
            net: Net::default(),
        };
        for s in SPECS {
            w.set_entries(s.name, entries(&[pinned_of(s.name)]));
            if let Some(repo) = release_repo(s.name) {
                w.net.releases.insert(
                    repo.into(),
                    vec![rel_of(s.name, pinned_of(s.name), ago(30))],
                );
            }
        }
        w.set_tags("herdr-app", &[&format!("v{}", pinned_of("herdr-app"))]);
        w.set_tags("herdr-core", &[&format!("v{}", pinned_of("herdr-core"))]);
        w.net.releases.insert(
            codex::REPO.into(),
            vec![rel_of(CODEX, pinned_of(CODEX), ago(30))],
        );
        w.net.releases.insert(
            claude_code::REPO.into(),
            vec![rel_of(CLAUDE_CODE, pinned_of(CLAUDE_CODE), ago(30))],
        );
        w
    }

    /// winget-pkgs の manifest のディレクトリの中身
    fn set_entries(&mut self, name: &str, es: Vec<Entry>) {
        self.net.winget.insert(manifest_dir(id_of(name)), es);
    }

    /// winget-pkgs に `days` 日前に載せ、release で数える名前は同じ日に release も出す (codex・claude-code は release だけ)
    fn add(&mut self, name: &str, v: &str, days: i64) {
        if name != CODEX && name != CLAUDE_CODE {
            self.net
                .winget
                .get_mut(&manifest_dir(id_of(name)))
                .unwrap()
                .push(dir_ago(v, days));
        }
        if let Some(repo) = release_repo(name) {
            self.net
                .releases
                .get_mut(repo)
                .unwrap()
                .insert(0, rel_of(name, v, ago(days)));
        }
    }

    fn set_tags(&mut self, name: &str, names: &[&str]) {
        self.net.tags.insert(
            format!("herdrdev/{name}"),
            names.iter().map(|s| s.to_string()).collect(),
        );
    }

    fn set_head(&mut self, url: String, a: Answer) {
        self.net.heads.insert(url, a);
    }

    fn ctx_parts(&self) -> (PathBuf, Roots, PathBuf, crate::host::HostValues) {
        let groups = Groups::embedded().unwrap();
        (
            self.t.path().join("repo"),
            Roots::from_home(&self.t.path().join("home")),
            self.t.path().join("state"),
            parse(&self.host, Path::new("h.toml"), groups).unwrap(),
        )
    }

    fn write(&self, rel: &str, text: &str) {
        self.t.write(&format!("repo/{rel}"), text);
    }

    /// Windows の ghq に dotfiles の clone を置く (bootstrap を流した)
    fn bootstrapped(&self) {
        std::fs::create_dir_all(
            self.t
                .path()
                .join("home")
                .join("ghq")
                .join("github.com")
                .join("pollenjp")
                .join("dotfiles")
                .join(".git"),
        )
        .unwrap();
    }

    fn sys(&self) -> FakeSys {
        let mut sys = self.net.sys();
        if !self.no_gh {
            sys = sys.with_program("gh", GH);
        }
        if !self.no_curl {
            sys = sys.with_program("curl", CURL);
        }
        for (k, v) in &self.env {
            sys = sys.with_env(k, v);
        }
        sys
    }

    fn run(&self, mode: Mode) -> Ran {
        let sys = self.sys();
        let (repo, roots, state_dir, host) = self.ctx_parts();
        let mut out = Vec::new();
        let outcomes = {
            let mut ctx = Ctx {
                repo,
                roots,
                state_dir,
                host,
                sys: &sys,
                out: &mut out,
            };
            PinUpdates.run(&mut ctx, mode)
        };
        assert!(
            !self.t.path().join("state").exists(),
            "記録の置き場に何も書かない"
        );
        let specs = sys.calls();
        let calls = specs
            .iter()
            .map(|c| {
                let p = c.program.to_string_lossy();
                let name = if p == GH { "gh" } else { "curl" };
                let a = c.args_lossy();
                if a.len() == 4 && a[1] == "graphql" {
                    "gh api graphql".to_string()
                } else {
                    format!("{name} {}", a.join(" "))
                }
            })
            .collect();
        Ran {
            outcomes,
            out: String::from_utf8(out)
                .unwrap()
                .lines()
                .map(str::to_string)
                .collect(),
            calls,
            specs,
        }
    }

    /// 名前ごとの結果 (手順を通さずに `check_all` を呼ぶ。境目は今から 7 日前)
    fn results(&self, names: &[&'static str]) -> Vec<(&'static str, Result<Found, Trouble>)> {
        let sys = self.sys();
        let (repo, roots, state_dir, host) = self.ctx_parts();
        let mut out = Vec::new();
        let ctx = Ctx {
            repo,
            roots,
            state_dir,
            host,
            sys: &sys,
            out: &mut out,
        };
        let curl = (!self.no_curl).then(|| Path::new(CURL));
        check_all(&ctx, Path::new(GH), curl, names, now() - GRACE)
    }

    /// 1 つの名前の結果 (確かめられたもの)
    fn found(&self, name: &'static str) -> Found {
        self.results(&[name]).remove(0).1.unwrap()
    }

    /// 1 つの名前の、確かめられなかったわけ (1 行)
    fn reason(&self, name: &'static str) -> String {
        match self.results(&[name]).remove(0).1 {
            Ok(f) => panic!("{name} は確かめられた: {f:?}"),
            Err(t) => reason_of(&t),
        }
    }
}

fn head_call(kind: &str, version: &str) -> String {
    format!("curl -sSIL --max-time 60 {}", artifact_url(kind, version))
}

fn rows(outcomes: &[Outcome]) -> Vec<crate::report::Row> {
    outcomes
        .iter()
        .map(|o| crate::report::Row::new(Some(97), "pin-updates", o.kind, o.text.clone()))
        .collect()
}

/// 見送っていない版の、版と出てからの日数
fn ages(f: &Found) -> Vec<(&str, Age)> {
    f.newer
        .iter()
        .filter(|n| n.skipped.is_none())
        .map(|n| (n.version.as_str(), n.age))
        .collect()
}

// ------------------------------------------------------------------ gh が無い・ログインしていない

/// gh が無い・ログインしていないなら、確かめられないと 1 行出して manual (名前は確かめない)。SSH の会話なら見込みを添える
#[test]
fn gh_missing_or_not_logged_in_checks_nothing() {
    let mut w = World::new();
    w.no_gh = true;
    let r = w.run(CHECK);
    assert_eq!(r.out, vec![format!("!! {NO_GH}")]);
    assert!(r.calls.is_empty());
    assert_eq!(r.outcomes.len(), 1);
    assert_eq!(r.outcomes[0].kind, Kind::Manual);
    assert!(r.outcomes[0].text.contains("gh が見つからない"));

    let mut w = World::new();
    w.net.no_login = true;
    let r = w.run(CHECK);
    assert_eq!(r.out, vec![format!("!! {NOT_LOGGED_IN}")]);
    assert_eq!(r.calls, vec!["gh auth token"]);
    assert_eq!(r.outcomes[0].kind, Kind::Manual);
    assert!(r.outcomes[0].text.contains("gh にログインしていない"));
    assert!(!r.outcomes[0].notes.iter().any(|n| n.contains("SSH")));

    w.env
        .push(("SSH_CONNECTION".into(), "10.0.0.1 50000 10.0.0.2 22".into()));
    let r = w.run(CHECK);
    assert_eq!(r.outcomes[0].kind, Kind::Manual);
    assert!(r.outcomes[0].notes.iter().any(|n| n == SSH_NOTE));
}

/// gh auth token の出力 (token) は流す口にも出力にも出さない。stdout だけを取り、30 秒で打ち切る
#[test]
fn token_never_reaches_the_output() {
    let w = World::new();
    let r = w.run(CHECK);
    assert!(!r.out.join("\n").contains("gho_fake"));
    assert!(
        r.outcomes.iter().all(
            |o| !o.text.contains("gho_fake") && o.notes.iter().all(|n| !n.contains("gho_fake"))
        )
    );
    // token (stdout) は写しに取らない
    let auth = &r.specs[0];
    assert_eq!(auth.args_lossy(), vec!["auth", "token"]);
    assert!(auth.stderr_only && !auth.stdout_only);
    assert_eq!(auth.timeout, Some(Duration::from_secs(30)));
}

/// GraphQL の問い合わせと curl は、上限 (WSL の timeout 60) の残りまでしか待たない。上限を過ぎていれば打たずに「60 秒で返らなかった」
#[test]
fn every_call_waits_at_most_the_limit() {
    let mut w = World::new();
    w.set_tags("herdr-app", &["v0.1.15", "v0.1.16"]);
    w.set_tags("herdr-core", &["v0.1.21", "v0.1.22"]);
    let r = w.run(CHECK);
    let limit = Duration::from_secs(LIMIT_SECS);
    assert_eq!(LIMIT_SECS, 60);
    assert_eq!(
        r.calls,
        vec![
            "gh auth token".to_string(),
            "gh api graphql".to_string(),
            head_call("app", "0.1.16"),
            head_call("core", "0.1.22"),
        ]
    );
    for c in r.specs.iter().skip(1) {
        let t = c
            .timeout
            .unwrap_or_else(|| panic!("待つ上限が無い: {:?}", c.args_lossy()));
        assert!(
            t <= limit && t > limit - Duration::from_secs(10),
            "{t:?}: {:?}",
            c.args_lossy()
        );
    }
    // 上限を過ぎていれば打たない
    let sys = w.net.sys();
    let (repo, roots, state_dir, host) = w.ctx_parts();
    let mut out = Vec::new();
    let ctx = Ctx {
        repo,
        roots,
        state_dir,
        host,
        sys: &sys,
        out: &mut out,
    };
    let past = std::time::Instant::now();
    let reply = github::fetch(&ctx, Path::new(GH), "query { x }", past);
    assert_eq!(
        reply
            .winget_now("ntn", "manifests/n/Notion/ntn")
            .unwrap_err(),
        vec!["60 秒で返らなかった"]
    );
    assert_eq!(
        herdr::head(&ctx, Some(Path::new(CURL)), "https://x/y", past),
        herdr::Head::Unknown(vec!["60 秒で返らなかった".into()])
    );
    assert!(sys.calls().is_empty());
}

// ------------------------------------------------------------------ 知らせる版

/// 見送っていない新しい版のうち、出てから 7 日以上たった版を名前ごとに 1 行 (4 つ以上は頭と末尾と個数)。行は · で、終了コードに数えない。GitHub は
/// GraphQL の 1 回で読み、herdr-app と herdr-core の出た日は HEAD の Last-Modified
#[test]
fn reports_ripe_versions_per_name() {
    let mut w = World::new();
    // winget-pkgs に載った日で数える
    w.add("ntn", "0.23.29", 10);
    w.add("ntn", "0.23.30", 2);
    // GitHub の release で数える (claude-code は版の一覧も release から読む)
    for (v, days) in [
        ("2.1.321", 20),
        ("2.1.322", 15),
        ("2.1.323", 9),
        ("2.1.325", 8),
        ("2.1.330", 1),
    ] {
        w.add("claude-code", v, days);
    }
    // Last-Modified で数える
    w.set_tags("herdr-core", &["v0.1.21", "v0.1.22", "v0.1.23"]);
    w.set_head(artifact_url("core", "0.1.22"), head(&["200"], ago(10)));
    w.set_head(artifact_url("core", "0.1.23"), head(&["200"], ago(3)));
    let r = w.run(CHECK);
    assert_eq!(
        r.out,
        vec![
            format!("!! {HEADING}"),
            "   Windows の ntn: 0.23.28 → 0.23.29".to_string(),
            "   Claude Code: 2.1.318 → 2.1.321・…・2.1.325 (新しい版 4 個)".to_string(),
            "   herdr-core: 0.1.21 → 0.1.22".to_string(),
        ]
    );
    assert_eq!(r.outcomes.len(), 1);
    assert_eq!(r.outcomes[0].kind, Kind::Info);
    assert_eq!(r.outcomes[0].text, HEADING);
    assert_eq!(
        r.outcomes[0].notes,
        vec![
            "Windows の ntn: 0.23.28 → 0.23.29",
            "Claude Code: 2.1.318 → 2.1.321・…・2.1.325 (新しい版 4 個)",
            "herdr-core: 0.1.21 → 0.1.22",
        ]
    );
    assert_eq!(crate::report::exit_code(&rows(&r.outcomes)), 0);
    // GitHub は 1 回。HEAD は見送っていない新しい版ごと
    assert_eq!(
        r.calls,
        vec![
            "gh auth token".to_string(),
            "gh api graphql".to_string(),
            head_call("core", "0.1.22"),
            head_call("core", "0.1.23"),
        ]
    );
    // 問い合わせ: on の winget の名前の今の版、winget-pkgs で数える名前の 7 日前の版、release で数える名前の release、herdr の tag
    let q = &r.queries()[0];
    assert!(!q.contains('\n'));
    for want in [
        "w_openssh: file(path: \"manifests/m/Microsoft/OpenSSH/Preview\")",
        "w_google_japanese_input: file(path: \"manifests/g/Google/JapaneseIME\")",
        "w_ntn: file(path: \"manifests/n/Notion/ntn\")",
        "o_google_japanese_input: file(path: \"manifests/g/Google/JapaneseIME\")",
        "o_ntn: file(path: \"manifests/n/Notion/ntn\")",
        "r_openssh: repository(owner: \"PowerShell\", name: \"Win32-OpenSSH\") { releases(first: 30,",
        "r_claude_code: repository(owner: \"anthropics\", name: \"claude-code\") { releases(first: 100,",
        "t_herdr_app: repository(owner: \"herdrdev\", name: \"herdr-app\")",
        "t_herdr_core: repository(owner: \"herdrdev\", name: \"herdr-core\")",
    ] {
        assert!(q.contains(want), "{want}: {q}");
    }
    for unwanted in [
        "o_openssh",
        "w_claude_code",
        "o_claude_code",
        "r_ntn",
        "w_tailscale",
        "w_git",
    ] {
        assert!(!q.contains(unwanted), "{unwanted}: {q}");
    }
    // 7 日前の境目 (UTC の ISO 8601)
    let until =
        crate::token_audit::parse_iso(between(q, "history(until: \"", "\"").unwrap()).unwrap();
    assert!((until - (now() - GRACE)).abs() <= 60, "{until}");

    // 3 つまでは並べ、4 つからは頭と末尾と個数 (数えるのは 7 日たった版だけ)
    let mut w = World::new();
    for v in ["0.23.29", "0.23.30", "0.23.31"] {
        w.add("ntn", v, 9);
    }
    w.add("ntn", "0.23.32", 1);
    for v in ["10.1.0.1", "10.1.0.2", "10.1.0.3", "10.1.0.4"] {
        w.add("openssh", v, 30);
    }
    let r = w.run(CHECK);
    assert_eq!(
        r.out[1],
        "   Windows の OpenSSH: 10.1.0.0 → 10.1.0.1・…・10.1.0.4 (新しい版 4 個)"
    );
    assert_eq!(
        r.out[2],
        "   Windows の ntn: 0.23.28 → 0.23.29・0.23.30・0.23.31"
    );
}

/// 出てから 7 日たっていない版だけなら知らせず「無い」の 1 行で ✔。境目はちょうど 7 日 (WSL の日数 (24 時間の数) が 7 以上と同じ)
#[test]
fn young_versions_are_not_notified() {
    let mut w = World::new();
    w.add("ntn", "0.23.29", 2);
    w.add("claude-code", "2.1.321", 6);
    w.set_tags("herdr-app", &["v0.1.15", "v0.1.16"]);
    w.set_head(artifact_url("app", "0.1.16"), head(&["200"], ago(1)));
    let r = w.run(CHECK);
    assert_eq!(
        r.out,
        vec![format!(
            "{NONE_PREFIX}openssh・google-japanese-input・ntn・claude-code・herdr-app・herdr-core)。"
        )]
    );
    assert_eq!(r.outcomes.len(), 1);
    assert_eq!(r.outcomes[0].kind, Kind::Ok);
    assert_eq!(
        r.outcomes[0].text,
        "固定した版より新しく、出てから 7 日以上たった版は無い (見送った版・出た日の分からない版を除く。6 個を確かめた)"
    );
    assert!(HEADING.contains(&format!("出てから {GRACE_DAYS} 日以上たった")));
    assert!(NONE_PREFIX.contains(&format!("出てから {GRACE_DAYS} 日以上たった")));
    assert!(
        PinUpdates
            .info()
            .title
            .contains(&format!("出てから {GRACE_DAYS} 日以上たった"))
    );

    // パッケージのディレクトリごと 7 日以内に載った (7 日前の木にディレクトリが無い。本物の API は null と NOT_FOUND の誤りを返す) なら、
    // 確かめられないのでなく、どの版も 7 日たっていない
    let mut w = World::new();
    w.set_entries("ntn", vec![dir_ago("0.23.28", 3), dir_ago("0.23.29", 1)]);
    let r = w.run(CHECK);
    assert_eq!(r.outcomes.len(), 1, "{:?}", r.out);
    assert_eq!(r.outcomes[0].kind, Kind::Ok);
    assert_eq!(ages(&w.found("ntn")), vec![("0.23.29", Age::Young)]);

    // 境目: 7 日と 1 分前は知らせ、7 日の 1 分後 (6 日と 23 時間 59 分前) は知らせない (境目の時刻を渡して決める)
    let mut w = World::new();
    let edge = now() - GRACE;
    w.set_entries(
        "ntn",
        vec![
            dir_ago("0.23.28", 30),
            Entry {
                name: "0.23.29".into(),
                dir: true,
                added: edge - 60,
            },
            Entry {
                name: "0.23.30".into(),
                dir: true,
                added: edge + 60,
            },
        ],
    );
    w.net.releases.insert(
        "anthropics/claude-code".into(),
        vec![
            rel_of("claude-code", "2.1.320", edge + 60),
            rel_of("claude-code", "2.1.319", edge - 60),
        ],
    );
    w.set_tags("herdr-app", &["v0.1.15", "v0.1.16", "v0.1.17"]);
    w.set_head(artifact_url("app", "0.1.16"), head(&["200"], edge - 60));
    w.set_head(artifact_url("app", "0.1.17"), head(&["200"], edge + 60));
    let results = w.results(&["ntn", "claude-code", "herdr-app"]);
    let want = |v1: &'static str, v2: &'static str| vec![(v1, Age::Ripe), (v2, Age::Young)];
    assert_eq!(
        ages(results[0].1.as_ref().unwrap()),
        want("0.23.29", "0.23.30")
    );
    assert_eq!(
        ages(results[1].1.as_ref().unwrap()),
        want("2.1.319", "2.1.320")
    );
    assert_eq!(
        ages(results[2].1.as_ref().unwrap()),
        want("0.1.16", "0.1.17")
    );
}

/// 出た日の分からない版 (合う release が無い。draft と出た時刻の無い release・鍵の読めない release は数えない) は知らせない。同じ鍵の release が
/// 2 つあれば、早く出た方の日 (WSL の date_rows の並び)
#[test]
fn undated_versions_are_not_notified() {
    let mut w = World::new();
    w.bootstrapped();
    // claude-code は版を release から読む (codex と同じ)。draft・出た時刻の無い release・後ろの付いた tag は版に数えない
    w.net.releases.insert(
        "anthropics/claude-code".into(),
        vec![
            // draft と、出た時刻の無いもの
            Rel {
                tag: "v2.1.320".into(),
                published: None,
                draft: false,
                assets: Vec::new(),
            },
            Rel {
                tag: "v2.1.319".into(),
                published: Some(ago(30)),
                draft: true,
                assets: Vec::new(),
            },
            Rel {
                tag: "v2.1.319-beta".into(),
                published: Some(ago(30)),
                draft: false,
                assets: Vec::new(),
            },
            rel_of("claude-code", "2.1.318", ago(40)),
        ],
    );
    // git: X.Y.Z.1 に合う tag は無い (v<X.Y.Z>.windows.1 は X.Y.Z)。rc の tag は鍵にならない
    w.set_entries(
        "git",
        entries(&["2.56.0.4", "2.56.0.5", "2.56.1", "2.56.1.1"]),
    );
    w.net.releases.insert(
        "git-for-windows/git".into(),
        vec![
            Rel {
                tag: "v2.57.0-rc0.windows.1".into(),
                published: Some(ago(30)),
                draft: false,
                assets: Vec::new(),
            },
            rel_of("git", "2.56.1", ago(20)),
            rel_of("git", "2.56.0.5", ago(25)),
        ],
    );
    // openssh: MSI の asset が無い release は鍵にならない。同じ版の release が 2 つなら、早い方の日
    w.set_entries("openssh", entries(&["10.1.0.0", "10.2.0.0", "10.3.0.0"]));
    w.net.releases.insert(
        "PowerShell/Win32-OpenSSH".into(),
        vec![
            rel_of("openssh", "10.3.0.0", ago(2)),
            Rel {
                tag: "v10.3.0.0p0-Preview".into(),
                published: Some(ago(9)),
                draft: false,
                assets: vec!["OpenSSH-Win64-v10.3.0.0.msi".into()],
            },
            Rel {
                tag: "v10.2.0.0p1-Preview".into(),
                published: Some(ago(20)),
                draft: false,
                assets: vec!["OpenSSH-Win64.zip".into()],
            },
        ],
    );
    let cc = w.found("claude-code");
    assert_eq!(ages(&cc), vec![]);
    assert_eq!(cc.line(), None);
    let git = w.found("git");
    assert_eq!(
        ages(&git),
        vec![
            ("2.56.0.5", Age::Ripe),
            ("2.56.1", Age::Ripe),
            ("2.56.1.1", Age::Unknown)
        ]
    );
    assert_eq!(
        git.line().unwrap(),
        "Windows の Git for Windows: 2.56.0.4 → 2.56.0.5・2.56.1"
    );
    let ssh = w.found("openssh");
    assert_eq!(
        ages(&ssh),
        vec![("10.2.0.0", Age::Unknown), ("10.3.0.0", Age::Ripe)]
    );
}

/// herdr-app に 7 日たった見送っていない新しい版があれば、続きの行の末尾 (ほかの名前の行より後ろ) に keys.json の注意を 2 行。herdr-core だけ・
/// herdr-app は見送った版か 7 日たっていない版だけ・windowsHerdr が false なら添えない
#[test]
fn keys_json_note_follows_only_a_herdr_app_update() {
    let mut w = World::new();
    w.add("openssh", "10.2.0.0", 30);
    w.set_tags("herdr-app", &["v0.1.15", "v0.1.16"]);
    w.set_tags("herdr-core", &["v0.1.21", "v0.1.22"]);
    let r = w.run(CHECK);
    assert_eq!(
        r.out,
        vec![
            format!("!! {HEADING}"),
            "   Windows の OpenSSH: 10.1.0.0 → 10.2.0.0".to_string(),
            "   Windows の herdr-app: 0.1.15 → 0.1.16".to_string(),
            "   herdr-core: 0.1.21 → 0.1.22".to_string(),
            format!("   {}", KEYS_NOTE[0]),
            format!("   {}", KEYS_NOTE[1]),
        ]
    );
    let notes = &r.outcomes[0].notes;
    assert_eq!(notes.len(), 5);
    assert!(notes[3].starts_with("herdr-app を上げるなら、新しい既定のキーも足す"));
    assert!(notes[4].starts_with("→ 上げる版までの更新ノート"));

    // herdr-core だけ・herdr-app は見送った版と 7 日たっていない版だけ
    let mut w = World::new();
    w.set_tags("herdr-core", &["v0.1.21", "v0.1.22"]);
    w.write(
        herdr::SKIPPED_REL,
        "# 見送った版\napp 0.1.16 設定が読めなかった\n",
    );
    w.set_tags("herdr-app", &["v0.1.15", "v0.1.16", "v0.1.17"]);
    w.set_head(artifact_url("app", "0.1.17"), head(&["200"], ago(2)));
    let r = w.run(CHECK);
    assert_eq!(r.out.last().unwrap(), "   herdr-core: 0.1.21 → 0.1.22");
    assert!(!r.out.join("\n").contains("keys.json"));
    // 見送った版は HEAD を打たない
    assert!(!r.calls.contains(&head_call("app", "0.1.16")));
    assert!(r.calls.contains(&head_call("app", "0.1.17")));
    assert!(r.calls.contains(&head_call("core", "0.1.22")));

    // windowsHerdr が false なら herdr-app・herdr-core を確かめない (ntn・Claude Code は確かめる)
    let mut w = World::new();
    w.host =
        "[tools]\nwindowsHerdr = false\nwindowsClaudeCode = true\nwindowsNtn = true\nwindowsOpenssh = true\n".to_string();
    w.add("openssh", "10.2.0.0", 30);
    w.set_tags("herdr-app", &["v0.1.15", "v0.1.16"]);
    let r = w.run(CHECK);
    assert_eq!(
        r.out,
        vec![
            format!("!! {HEADING}"),
            "   Windows の OpenSSH: 10.1.0.0 → 10.2.0.0".to_string(),
        ]
    );
    assert!(
        r.calls.iter().all(|c| !c.contains("herdr")),
        "{:?}",
        r.calls
    );
    assert!(!r.queries()[0].contains("herdr"));
}

/// 新しい版が無い・見送った版だけなら「無い」の 1 行で ✔ (見送っていない新しい版が無ければ、出た日の一覧が読めなくても確かめられたとする)
#[test]
fn nothing_newer_is_ok() {
    let mut w = World::new();
    w.add("ntn", "0.23.29", 10);
    w.write(
        "win/ntn/skipped-versions.txt",
        "0.23.29 試したら設定が読めなかった\n",
    );
    // winget の名前の出た日の一覧 (openssh の release) は、見送っていない新しい版が無ければ読めなくてよい (claude-code・codex は版の一覧そのもの
    // なので、読めなければ確かめられない)
    w.net.broken.insert(
        "r_openssh".into(),
        "Could not resolve to a Repository with the name 'PowerShell/Win32-OpenSSH'.".into(),
    );
    let r = w.run(CHECK);
    assert_eq!(
        r.out,
        vec![format!(
            "{NONE_PREFIX}openssh・google-japanese-input・ntn・claude-code・herdr-app・herdr-core)。"
        )]
    );
    assert_eq!(r.outcomes.len(), 1);
    assert_eq!(r.outcomes[0].kind, Kind::Ok);
}

// ------------------------------------------------------------------ 名前の on/off

/// ntn・Claude Code は windowsNtn・windowsClaudeCode が false なら確かめない。openssh・tailscale・codex・agy は windowsOpenssh・windowsTailscale・windowsCodex・windowsAgy が true のときだけ。bootstrap の 4 つと
/// ghq・fzf・starship・mise は Windows の ghq に dotfiles の clone があるときだけ。問い合わせに入るのは on の名前だけ
#[test]
fn names_follow_the_host_switches() {
    let checked = |w: &World| -> Vec<String> {
        let r = w.run(CHECK);
        files_of(&r.queries()[0])
            .into_iter()
            .filter_map(|(a, _)| a.strip_prefix("w_").map(|n| n.replace('_', "-")))
            .collect()
    };
    // codex は winget でなく、openai/codex の release の一覧 (r_codex) を問い合わせる
    let codex_asked = |w: &World| -> bool {
        w.run(CHECK).queries()[0].contains(
            "r_codex: repository(owner: \"openai\", name: \"codex\") { releases(first: 100,",
        )
    };
    let mut w = World::new();
    w.host =
        "[tools]\nwindowsNtn = false\nwindowsClaudeCode = false\nwindowsHerdr = true\nwindowsOpenssh = true\n".to_string();
    assert_eq!(checked(&w), vec!["openssh", "google-japanese-input"]);
    assert!(!codex_asked(&w));
    w.host = "[tools]\nwindowsOpenssh = true\nwindowsTailscale = true\nwindowsCodex = true\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\nwindowsThorium = true\nwindowsOrca = true\nwindowsGlab = true\nwindowsAwsCli = true\nwindowsGcloud = true\nwindowsClaudeCode = true\nwindowsHerdr = true\nwindowsNtn = true\n"
        .to_string();
    w.bootstrapped();
    assert_eq!(
        checked(&w),
        SPECS.iter().map(|s| s.name.to_string()).collect::<Vec<_>>()
    );
    assert!(codex_asked(&w));
    assert!(selected_of(&w).contains(&CODEX));
    // グループ minimum のまま (道具を足さない) なら、OpenSSH (Windows に初めからあるもののまま) も ntn も Claude Code も入れない
    let mut w = World::new();
    w.host = "group = \"minimum\"\n".to_string();
    assert_eq!(checked(&w), vec!["google-japanese-input"]);
    assert_eq!(selected_of(&w), vec!["google-japanese-input"]);
}

fn selected_of(w: &World) -> Vec<&'static str> {
    let sys = FakeSys::new(|_| unreachable!());
    let (repo, roots, state_dir, host) = w.ctx_parts();
    let mut out = Vec::new();
    let ctx = Ctx {
        repo,
        roots,
        state_dir,
        host,
        sys: &sys,
        out: &mut out,
    };
    selected(&ctx)
}

/// 名前の on/off の switch は、同じものを入れる手順 (ps1 の手順) の gate と同じ
#[test]
fn name_switches_match_the_install_steps() {
    for (name, step) in [
        ("openssh", "openssh"),
        ("ntn", "ntn"),
        ("claude-code", "claude-code"),
        ("tailscale", "tailscale"),
        ("codex", "codex"),
        ("agy", "agy"),
        ("thorium", "thorium"),
        ("orca", "orca"),
        ("glab", "glab"),
        ("aws-cli", "aws-cli"),
        ("gcloud", "gcloud"),
        ("herdr-app", "herdr-app"),
        ("herdr-core", "herdr-app"),
    ] {
        let gate = crate::steps::ps1::SPECS
            .iter()
            .find(|s| s.id == step)
            .unwrap_or_else(|| panic!("{step} の手順が無い"))
            .gate;
        match (name_gate(name), gate) {
            (NameGate::Tool(a), Gate::Tool(b)) => assert_eq!(a, b, "{name}"),
            other => panic!("{name}: {other:?}"),
        }
    }
    assert_eq!(name_gate("google-japanese-input"), NameGate::Always);
    assert_eq!(name_gate("cua-driver"), NameGate::Tool("windowsCuaDriver"));
    for name in ["git", "gh", "pwsh", "vs-buildtools", "rustup"] {
        assert_eq!(name_gate(name), NameGate::Bootstrapped);
    }
    // ghq・fzf・starship・mise を入れる手順はいつも on の手順で、bootstrap が clone した dotfiles の runner が流す。知らせるのも、bootstrap の
    // 4 つと同じく clone があるときだけ
    for name in ["ghq", "fzf", "starship", "mise"] {
        let step = crate::steps::ps1::SPECS
            .iter()
            .find(|s| s.id == name)
            .unwrap_or_else(|| panic!("{name} の手順が無い"));
        assert_eq!(step.gate, Gate::Always, "{name}");
        assert_eq!(name_gate(name), NameGate::Bootstrapped, "{name}");
    }
}

// ------------------------------------------------------------------ 確かめられない

/// 確かめられない名前は、わけ (最初の名前のもの) を添えて 1 行出して failed。ほかの名前の知らせる版は知らせる。別名だけが落ちたら、その名前だけ
#[test]
fn unreadable_names_are_failed_with_the_first_reason() {
    let mut w = World::new();
    w.net.winget.remove(&manifest_dir(id_of("openssh")));
    w.add("claude-code", "2.1.321", 10);
    w.add("ntn", "0.23.29", 10);
    w.net.broken.insert(
        "o_ntn".into(),
        "Something went wrong while executing your query.".into(),
    );
    let r = w.run(CHECK);
    let failed = format!(
        "!! {FAILED_PREFIX}openssh・ntn (Microsoft.OpenSSH.Preview が winget-pkgs に無い (manifests/m/Microsoft/OpenSSH/Preview が無い)。新しい版を出せない)。"
    );
    assert_eq!(
        r.out,
        vec![
            format!("!! {HEADING}"),
            "   Claude Code: 2.1.318 → 2.1.321".to_string(),
            failed,
        ]
    );
    assert_eq!(r.outcomes.len(), 2);
    assert_eq!(r.outcomes[0].kind, Kind::Info);
    assert_eq!(r.outcomes[1].kind, Kind::Failed);
    assert_eq!(
        r.outcomes[1].text,
        "固定した版より新しい版があるかを確かめられなかったもの: openssh・ntn"
    );
    assert_eq!(
        r.outcomes[1].notes[1],
        "ntn: GitHub の winget-pkgs の manifests/n/Notion/ntn (猶予の境目の commit) を読めませんでした (gh api graphql): / Something went wrong while executing your query."
    );
    assert_eq!(crate::report::exit_code(&rows(&r.outcomes)), 1);
}

/// 問い合わせの全体が落ちたら (gh の stderr・JSON でない応答・data の無い errors・上限)、全部の名前を確かめられない (HEAD も打たない)
#[test]
fn whole_reply_failures_fail_every_name() {
    let first_reason = |a: Answer| -> (Vec<String>, Vec<String>) {
        let mut w = World::new();
        w.set_tags("herdr-app", &["v0.1.15", "v0.1.16"]);
        w.net.graphql = Some(a);
        let r = w.run(CHECK);
        let f = r.outcomes.iter().find(|o| o.kind == Kind::Failed).unwrap();
        assert_eq!(r.outcomes.len(), 1, "{:?}", r.out);
        assert_eq!(
            f.text,
            "固定した版より新しい版があるかを確かめられなかったもの: openssh・google-japanese-input・ntn・claude-code・herdr-app・herdr-core"
        );
        (f.notes.clone(), r.calls)
    };
    let (notes, calls) = first_reason(Answer::fail(
        1,
        &["<html>502 Bad Gateway</html>"],
        &["gh: HTTP 502: 502 Bad Gateway (https://api.github.com/graphql)"],
    ));
    assert_eq!(
        notes[0],
        "openssh: GitHub を読めませんでした (gh api graphql): / gh: HTTP 502: 502 Bad Gateway (https://api.github.com/graphql)"
    );
    assert_eq!(notes[5], notes[0].replacen("openssh", "herdr-core", 1));
    assert_eq!(calls, vec!["gh auth token", "gh api graphql"]);
    let (notes, _) = first_reason(Answer::timed_out());
    assert_eq!(notes[2], "ntn: 60 秒で返らなかった");
    let (notes, _) = first_reason(Answer::ok(&["not json"]));
    assert_eq!(
        notes[0],
        "openssh: GitHub の応答が読めませんでした (data が無い): / not json"
    );
    let (notes, _) = first_reason(Answer::fail(
        1,
        &[r#"{"errors":[{"path":["query"],"message":"Parse error on \"}\" (RCURLY)"}]}"#],
        &[],
    ));
    assert_eq!(
        notes[0],
        "openssh: GitHub を読めませんでした (gh api graphql): / Parse error on \"}\" (RCURLY)"
    );
}

/// winget のわけの文 (WSL の check-winget-version.sh と同じ): パッケージが無い・版のディレクトリが無い (pwsh の Preview だけも)。別名が落ちたら
/// GitHub の errors の文。出た日の一覧は、見送っていない新しい版があるときだけ読む
#[test]
fn winget_trouble_reasons() {
    let reason = |name: &'static str, f: &dyn Fn(&mut World)| -> String {
        let mut w = World::new();
        // pwsh (Preview のディレクトリを持つ) は bootstrap の clone があるときだけ確かめる
        w.bootstrapped();
        f(&mut w);
        w.reason(name)
    };
    assert_eq!(
        reason("gh", &|w| {
            w.net.winget.remove(&manifest_dir(id_of("gh")));
        }),
        "GitHub.cli が winget-pkgs に無い (manifests/g/GitHub/cli が無い)。新しい版を出せない"
    );
    assert_eq!(
        reason("ntn", &|w| w.set_entries("ntn", entries(&["file:a.yaml"]))),
        "Notion.ntn が winget-pkgs に無い (manifests/n/Notion/ntn に版のディレクトリが無い)。新しい版を出せない"
    );
    assert_eq!(
        reason("pwsh", &|w| w.set_entries("pwsh", entries(&["Preview"]))),
        "Microsoft.PowerShell が winget-pkgs に無い (manifests/m/Microsoft/PowerShell に版のディレクトリが無い)。新しい版を出せない"
    );
    assert_eq!(
        reason("openssh", &|w| {
            w.net
                .broken
                .insert("w_openssh".into(), "Timeout on validation of query".into());
        }),
        "GitHub の winget-pkgs の manifests/m/Microsoft/OpenSSH/Preview を読めませんでした (gh api graphql): / Timeout on validation of query"
    );
    assert_eq!(
        reason("ghq", &|w| {
            w.net
                .broken
                .insert("winget".into(), "Something went wrong".into());
        }),
        "GitHub の winget-pkgs の manifests/x/x-motemen/ghq を読めませんでした (gh api graphql): / Something went wrong"
    );
    // 出た日の一覧 (release) が読めないのは、見送っていない新しい版があるときだけ
    assert_eq!(
        reason("gh", &|w| {
            w.add("gh", "2.104.0", 10);
            w.net.releases.remove("cli/cli");
        }),
        "GitHub の cli/cli の release の一覧を読めませんでした (gh api graphql): / Could not resolve to a Repository with the name 'cli/cli'."
    );
    let mut w = World::new();
    w.bootstrapped();
    w.net.releases.remove("cli/cli");
    assert!(w.found("gh").newer.is_empty());
}

/// pins.json・Install-Bootstrap.ps1 と見送りの一覧の誤りは、問い合わせに入れずに確かめられない (WSL と同じ文)
#[test]
fn ps1_and_skip_list_troubles() {
    let first_reason = |w: &World| -> (String, String) {
        let r = w.run(CHECK);
        let f = r.outcomes.iter().find(|o| o.kind == Kind::Failed).unwrap();
        (f.notes[0].clone(), r.queries()[0].clone())
    };
    // pins.json 自体が読めない / JSON でない
    let w = World::new();
    std::fs::remove_file(w.t.path().join("repo/win/pins.json")).unwrap();
    let (why, q) = first_reason(&w);
    assert_eq!(
        why,
        "openssh: pins.json が読めません (無い・JSON でない): win/pins.json"
    );
    assert!(!q.contains("w_ntn") && !q.contains("o_ntn"), "{q}");

    // tools.ntn の version 欠損・形式不正・package_id 欠損
    w.write(
        "win/pins.json",
        &pins_json_text(&[("ntn", json!({"kind": "winget", "package_id": "Notion.ntn"}))]),
    );
    assert_eq!(
        first_reason(&w).0,
        "ntn: 固定した版が読めません: win/pins.json の tools.ntn.version がありません。"
    );
    w.write(
        "win/pins.json",
        &pins_json_text(&[(
            "ntn",
            json!({"kind": "winget", "package_id": "Notion.ntn", "version": "0.23"}),
        )]),
    );
    assert_eq!(
        first_reason(&w).0,
        "ntn: 固定した版が読めません: win/pins.json の tools.ntn.version の値 '0.23' が Windows の ntn の版の形ではありません (例: 0.23.28)。"
    );
    w.write(
        "win/pins.json",
        &pins_json_text(&[("ntn", json!({"kind": "winget", "version": "0.23.28"}))]),
    );
    assert_eq!(
        first_reason(&w).0,
        "ntn: パッケージ ID が読めません: win/pins.json の tools.ntn.package_id がありません。"
    );
    // tailscale の固定した版は X.Y.Z だけ (winget-pkgs の版は 4 つ区切りも読む)
    let mut w = World::new();
    w.host = "[tools]\nwindowsTailscale = true\n".to_string();
    w.write(
        "win/pins.json",
        &pins_json_text(&[(
            "tailscale",
            json!({"kind": "winget", "package_id": "Tailscale.Tailscale", "version": "1.104.5.0"}),
        )]),
    );
    assert_eq!(
        first_reason(&w).0,
        "tailscale: 固定した版が読めません: win/pins.json の tools.tailscale.version の値 '1.104.5.0' が Windows の Tailscale の版の形ではありません (例: 1.104.5)。"
    );
    // bootstrap の ps1 (Install-Bootstrap.ps1) の誤り
    let w = World::new();
    w.bootstrapped();
    std::fs::remove_file(w.t.path().join("repo/win/bootstrap/Install-Bootstrap.ps1")).unwrap();
    let (why, q) = first_reason(&w);
    assert_eq!(
        why,
        "git: Install-Bootstrap.ps1 が読めません: win/bootstrap/Install-Bootstrap.ps1"
    );
    assert!(!q.contains("w_git"), "{q}");
    w.write(
        "win/bootstrap/Install-Bootstrap.ps1",
        "$gitPackageId = 'Git.Git'\n",
    );
    assert_eq!(
        first_reason(&w).0,
        "git: 固定した版が読めません: win/bootstrap/Install-Bootstrap.ps1 に [string]$GitVersion = '<版>' の行がありません。"
    );
    // 見送りの一覧の書き損じ (理由が無い・版の形でない)
    let w = World::new();
    w.write(claude_code::SKIPPED_REL, "# 注釈\n\n2.1.321\n");
    let (why, q) = first_reason(&w);
    assert_eq!(
        why,
        "claude-code: 見送りの一覧の 3 行目が読めません (nix/pkgs/claude-code/skipped-versions.txt): 2.1.321 / 1 行に「版 理由」を空白で区切って書く。版は Claude Code の版の形 (例: 2.1.360 試したら設定が読めなかった)。"
    );
    assert!(
        !q.contains("w_claude_code") && !q.contains("r_claude_code"),
        "{q}"
    );
    w.write(claude_code::SKIPPED_REL, "preview-1 速すぎた\n");
    assert!(first_reason(&w).0.starts_with(
        "claude-code: 見送りの一覧の 1 行目が読めません (nix/pkgs/claude-code/skipped-versions.txt): preview-1 速すぎた"
    ));
    // どの名前も repo のファイルで確かめられなければ、GitHub に問い合わせない
    let w = World::new();
    w.write(herdr::RELEASES_REL, "not json");
    w.write(claude_code::RELEASES_REL, "not json");
    std::fs::remove_file(w.t.path().join("repo/win/pins.json")).unwrap();
    let r = w.run(CHECK);
    assert_eq!(r.calls, vec!["gh auth token"]);
    assert_eq!(r.outcomes[0].kind, Kind::Failed);
}

// ------------------------------------------------------------------ winget-pkgs の版

/// 固定した版より新しい版を sort -V の古い順に。版の形でないディレクトリ (Preview など)・ファイルは数えない。見送った版は理由つきで知らせない
#[test]
fn winget_versions_are_ordered_and_filtered() {
    let mut w = World::new();
    // gh は bootstrap の clone があるときだけ確かめる
    w.bootstrapped();
    w.set_entries(
        "gh",
        entries(&[
            "2.104.0",
            "2.103.3",
            "Preview",
            "2.103.1000",
            "2.103.4",
            "odd",
            "file:2.103.5",
            "2.103.2",
        ]),
    );
    w.net.releases.insert(
        "cli/cli".into(),
        ["2.104.0", "2.103.1000", "2.103.5", "2.103.4"]
            .iter()
            .map(|v| rel_of("gh", v, ago(20)))
            .collect(),
    );
    // claude-code は版を release の tag から読む (後ろの付いた tag・頭の違う tag は数えない)
    w.net.releases.insert(
        claude_code::REPO.into(),
        [
            "v2.2.0",
            "v2.1.1000",
            "2.1.330",
            "v2.1.321-beta",
            "v2.1.319",
            "v2.1.318",
        ]
        .iter()
        .map(|t| Rel {
            tag: t.to_string(),
            published: Some(ago(20)),
            draft: false,
            assets: Vec::new(),
        })
        .collect(),
    );
    w.set_entries(
        "openssh",
        entries(&["10.1.0.0", "9.8.3.0", "10.1.0.1", "10.2", "10.1.0.0.1"]),
    );
    w.net.releases.insert(
        "PowerShell/Win32-OpenSSH".into(),
        ["10.2", "10.1.0.1"]
            .iter()
            .map(|v| rel_of("openssh", v, ago(20)))
            .collect(),
    );
    let r = w.run(CHECK);
    assert_eq!(r.out[1], "   Windows の OpenSSH: 10.1.0.0 → 10.1.0.1・10.2");
    assert_eq!(
        r.out[2],
        "   Claude Code: 2.1.318 → 2.1.319・2.1.1000・2.2.0"
    );
    assert_eq!(
        r.out[3],
        "   Windows の GitHub CLI: 2.103.3 → 2.103.4・2.103.1000・2.104.0"
    );
    // 見送りの一覧: BOM・CRLF・注釈と空行・前後の空白。同じ版は初めの行の理由
    let mut w2 = World::new();
    w2.write(
        claude_code::SKIPPED_REL,
        "\u{feff}# 見送った版\r\n\r\n  2.1.319   試したら  設定が読めなかった \r\n2.1.319 後の行\r\n",
    );
    w2.add("claude-code", "2.1.319", 20);
    w2.add("claude-code", "2.1.320", 20);
    let found = w2.found("claude-code");
    assert_eq!(
        found.newer,
        vec![
            Newer {
                version: "2.1.319".into(),
                skipped: Some("試したら  設定が読めなかった".into()),
                age: Age::Unknown,
            },
            Newer {
                version: "2.1.320".into(),
                skipped: None,
                age: Age::Ripe,
            },
        ]
    );
    assert_eq!(found.line().unwrap(), "Claude Code: 2.1.318 → 2.1.320");
}

/// 候補の線を決めた名前 (pwsh の 7.6 の線) は、その線の版だけを新しい版にする (7.7 の版と Preview のディレクトリは数えない)
#[test]
fn series_limits_the_candidates() {
    let mut w = World::new();
    w.bootstrapped();
    w.set_entries(
        "pwsh",
        entries(&[
            "7.6.9.0", "7.6.10.0", "7.7.0.0", "Preview", "7.6.11.0", "7.7.1.0",
        ]),
    );
    let found = w.found("pwsh");
    assert_eq!(found.title, "Windows の PowerShell 7");
    assert_eq!(found.pinned, "7.6.10.0");
    assert_eq!(
        found.newer,
        vec![Newer {
            version: "7.6.11.0".into(),
            skipped: None,
            age: Age::Ripe,
        }]
    );
    assert_eq!(
        found.line().unwrap(),
        "Windows の PowerShell 7: 7.6.10.0 → 7.6.11.0"
    );
    // 7.6 の線に新しい版が無ければ、7.7 の版があっても知らせない
    let mut w = World::new();
    w.bootstrapped();
    w.set_entries("pwsh", entries(&["7.6.10.0", "7.7.0.0", "Preview"]));
    assert!(w.found("pwsh").newer.is_empty());
}

/// 空白は C.UTF-8 の bash の [[:space:]] と同じに読む: 全角の空白などだけの行・その後ろの注釈は見送りの一覧で読み飛ばし、ps1 の行頭と `=` の前後も
/// 空白。改行しない空白 (U+00A0) は空白でない (書き損じの行)
#[test]
fn unicode_spaces_follow_bash_in_c_utf8() {
    let mut w = World::new();
    w.add("claude-code", "2.1.319", 10);
    w.add("claude-code", "2.1.320", 10);
    w.write(
        claude_code::SKIPPED_REL,
        "\u{3000}\n\u{3000}# 全角の空白の後ろの注釈\n\u{2003}\u{205f}\t\n2.1.319 試したら設定が読めなかった\n",
    );
    w.write(
        herdr::SKIPPED_REL,
        "\u{3000}\n\u{2028}# 注釈\napp 0.1.16 窓が開かなかった\n",
    );
    w.set_tags("herdr-app", &["v0.1.15", "v0.1.16"]);
    w.bootstrapped();
    let boot_text =
        std::fs::read_to_string(w.t.path().join("repo/win/bootstrap/Install-Bootstrap.ps1"))
            .unwrap()
            .replace(
                "    [string]$RustupVersion = '1.29.3',",
                "\u{3000}[string]$RustupVersion\u{2003}=\u{3000}'1.29.3',",
            )
            .replace(
                "    $rustupPackageId = 'Rustlang.Rustup'",
                "\u{1680}$rustupPackageId = 'Rustlang.Rustup'",
            );
    w.write("win/bootstrap/Install-Bootstrap.ps1", &boot_text);
    w.add("rustup", "1.29.4", 10);
    let r = w.run(CHECK);
    assert_eq!(
        r.out,
        vec![
            format!("!! {HEADING}"),
            "   Claude Code: 2.1.318 → 2.1.320".to_string(),
            "   Windows の rustup: 1.29.3 → 1.29.4".to_string(),
        ]
    );
    w.write(claude_code::SKIPPED_REL, "\u{a0}\n");
    let r = w.run(CHECK);
    let failed = r.outcomes.iter().find(|o| o.kind == Kind::Failed).unwrap();
    assert!(failed.notes[0].starts_with(
        "claude-code: 見送りの一覧の 1 行目が読めません (nix/pkgs/claude-code/skipped-versions.txt): \u{a0}"
    ));
    // わけの行頭の空白も同じ
    assert_eq!(
        reason_of(&["!! \u{3000}a".into(), "\u{2003}b".into()]),
        "a / b"
    );
    for c in [
        '\u{a0}', '\u{2007}', '\u{202f}', '\u{85}', '\u{200b}', '\u{feff}',
    ] {
        assert!(!is_space(c), "{:04X}", c as u32);
    }
}

// ------------------------------------------------------------------ herdr-app・herdr-core

/// tag の vX.Y.Z のうち新しい版で、Windows の成果物の HEAD が (redirect の先で) 404 の版は数えない。出た日は最後の応答の Last-Modified
#[test]
fn herdr_versions_follow_tags_and_artifacts() {
    let mut w = World::new();
    w.set_tags(
        "herdr-app",
        &[
            "v0.1.15",
            "v0.1.9",
            "preview-20261101-abc",
            "v0.1.16",
            "v0.1.17",
            "v0.1.18",
            "v0.1.20",
            "0.1.19",
            "v0.1.21-rc1",
        ],
    );
    w.set_head(artifact_url("app", "0.1.16"), head(&["404"], 0));
    w.set_head(artifact_url("app", "0.1.17"), head(&["302", "404"], 0));
    // redirect の先が 200 なら、その Last-Modified
    w.set_head(artifact_url("app", "0.1.20"), head(&["302", "200"], ago(8)));
    let r = w.run(CHECK);
    assert_eq!(r.out[1], "   Windows の herdr-app: 0.1.15 → 0.1.18・0.1.20");
    assert_eq!(
        r.calls
            .iter()
            .filter(|c| c.starts_with("curl"))
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            head_call("app", "0.1.16"),
            head_call("app", "0.1.17"),
            head_call("app", "0.1.18"),
            head_call("app", "0.1.20"),
        ]
    );
    // tag は 100 件ずつ全部読む (続きは別の問い合わせ)
    let mut w = World::new();
    let many: Vec<String> = (0..250).map(|i| format!("v0.0.{i}")).collect();
    let mut tags: Vec<&str> = many.iter().map(String::as_str).collect();
    tags.push("v0.1.21");
    tags.push("v0.1.22");
    w.set_tags("herdr-core", &tags);
    let r = w.run(CHECK);
    assert_eq!(r.out[1], "   herdr-core: 0.1.21 → 0.1.22");
    let q = r.queries();
    assert_eq!(q.len(), 3, "{q:?}");
    assert_eq!(
        q[1],
        "query { t_herdr_core: repository(owner: \"herdrdev\", name: \"herdr-core\") { refs(refPrefix: \"refs/tags/\", first: 100, after: \"100\") { pageInfo { hasNextPage endCursor } nodes { name } } } }"
    );
    assert!(q[2].contains("after: \"200\""));
    assert!(r.specs[2].timeout.is_some() && r.specs[3].timeout.is_some());
}

/// releases.json・見送りの一覧の誤りは、herdr-app と herdr-core の 2 つとも確かめられない (tag を問い合わせない)。tag が読めない・出た日を確かめ
/// られない (HEAD が落ちた・200 でない・Last-Modified が無いか読めない・curl が無い) のは、その部品だけ
#[test]
fn herdr_troubles() {
    let failed = |w: &World| -> (Vec<String>, String, Vec<String>) {
        let r = w.run(CHECK);
        let f = r
            .outcomes
            .iter()
            .find(|o| o.kind == Kind::Failed)
            .unwrap_or_else(|| panic!("{:?}", r.out));
        (f.notes.clone(), r.out.last().unwrap().clone(), r.queries())
    };
    let w = World::new();
    w.write(herdr::RELEASES_REL, "not json");
    let (notes, _, q) = failed(&w);
    let path =
        w.t.path()
            .join("repo")
            .join("nix")
            .join("pkgs")
            .join("herdr-core")
            .join("releases.json");
    let why = format!(
        "releases.json が読めません (無い・JSON でない): {}",
        path.display()
    );
    assert_eq!(notes[0], format!("herdr-app: {why}"));
    assert_eq!(notes[1], format!("herdr-core: {why}"));
    assert!(!q[0].contains("herdr"));
    let w = World::new();
    w.write(
        herdr::RELEASES_REL,
        r#"{"app":{"version":"0.1","sha256":{"windows-x86_64":"x"}},"core":{"version":"0.1.21","generation":0,"sha256":{}}}"#,
    );
    let (notes, _, _) = failed(&w);
    assert!(notes[0].starts_with(
        "herdr-app: releases.json から固定した版と sha256 を読めません (app.version=0.1 core.generation=0 app.sha256.linux-x86_64= app.sha256.linux-aarch64= core.sha256.linux-aarch64= app.sha256.windows-x86_64=x core.sha256.windows-x86_64= core.sha256.linux-x86_64=): "
    ), "{}", notes[0]);
    let w = World::new();
    w.write(herdr::SKIPPED_REL, "app 0.1.16\n");
    let (notes, _, _) = failed(&w);
    assert_eq!(
        notes[0],
        "herdr-app: 確かめられなかった: 見送りの一覧の 1 行目が読めません (nix/pkgs/herdr-core/skipped-versions.txt): app 0.1.16 / 1 行に「app か core・版・理由」を空白で区切って書く (例: app 0.1.14 試したら窓が開かなかった)。"
    );
    assert!(notes[1].starts_with("herdr-core: 確かめられなかった: 見送りの一覧の 1 行目"));

    // tag が読めないのは、その部品だけ
    let mut w = World::new();
    w.net.tags.remove("herdrdev/herdr-app");
    w.set_tags("herdr-core", &["v0.1.21", "v0.1.22"]);
    let (notes, line, _) = failed(&w);
    let why = "GitHub の herdrdev/herdr-app の tag を読めませんでした (gh api graphql): / Could not resolve to a Repository with the name 'herdrdev/herdr-app'.";
    assert_eq!(notes[0], format!("herdr-app: {why}"));
    assert_eq!(line, format!("!! {FAILED_PREFIX}herdr-app ({why})。"));
    let r = w.run(CHECK);
    assert!(
        r.out
            .contains(&"   herdr-core: 0.1.21 → 0.1.22".to_string())
    );

    // 出た日を確かめられない (curl のわけを添える)。その部品の後ろの版の HEAD は打たない
    let unknown = |a: Option<Answer>| -> (String, Vec<String>) {
        let mut w = World::new();
        w.set_tags("herdr-app", &["v0.1.15", "v0.1.16", "v0.1.17"]);
        match a {
            Some(a) => w.set_head(artifact_url("app", "0.1.16"), a),
            None => w.no_curl = true,
        }
        let r = w.run(CHECK);
        let f = r.outcomes.iter().find(|o| o.kind == Kind::Failed).unwrap();
        (f.notes[0].clone(), r.calls)
    };
    let url = artifact_url("app", "0.1.16");
    let head_of = |why: &str| {
        format!(
            "herdr-app: 出た日を確かめられなかった: app 0.1.16 の成果物の公開日 (HEAD の Last-Modified) を読めない: {url} / {why}"
        )
    };
    let (why, calls) = unknown(Some(Answer::fail(
        6,
        &[],
        &["curl: (6) Could not resolve host: releases.herdr.dev"],
    )));
    assert_eq!(
        why,
        head_of("curl: (6) Could not resolve host: releases.herdr.dev")
    );
    assert!(!calls.contains(&head_call("app", "0.1.17")));
    assert_eq!(unknown(Some(head(&["500"], 0))).0, head_of("HTTP 500"));
    assert_eq!(
        unknown(Some(Answer::ok(&["HTTP/2 200", ""]))).0,
        head_of("Last-Modified が無い")
    );
    assert_eq!(
        unknown(Some(Answer::ok(&[
            "HTTP/2 200",
            "last-modified: yesterday",
            ""
        ])))
        .0,
        head_of("Last-Modified が読めない: yesterday")
    );
    assert_eq!(
        unknown(Some(Answer::timed_out())).0,
        head_of("60 秒で返らなかった")
    );
    assert_eq!(unknown(None).0, head_of("curl が見つからない"));
    // curl が無くても、新しい版が無ければ確かめられる
    let mut w = World::new();
    w.no_curl = true;
    let r = w.run(CHECK);
    assert_eq!(r.outcomes[0].kind, Kind::Ok);
}

// ------------------------------------------------------------------ codex

/// codex だけを on にしたホスト (グループ minimum。google-japanese-input はいつも確かめるが、新しい版は無い)
fn codex_world() -> World {
    let mut w = World::new();
    w.host = "group = \"minimum\"\n[tools]\nwindowsCodex = true\n".to_string();
    w
}

/// codex: openai/codex の release の tag rust-v<X.Y.Z> のうち固定した版より新しい版を sort -V の古い順に。alpha などの後ろの付いた tag・頭の違う
/// tag・draft・出た時刻の無い release は数えず、同じ版は早く出た方の日。見送った版は理由つきで知らせない (同じ版の行は初めの行)。境目はちょうど
/// 7 日。問い合わせは release の一覧 (r_codex) を新しく作った順に 100 件で、curl は打たない
#[test]
fn codex_versions_follow_releases() {
    let rel = |tag: &str, days: Option<i64>, draft: bool| github::Release {
        tag: tag.to_string(),
        published: days.map(|d| iso_utc(ago(d))),
        draft,
        assets: Vec::new(),
    };
    let releases = vec![
        rel("rust-v0.172.0", Some(3), false),
        rel("rust-v0.170.5", Some(2), false),
        rel("rust-v0.173.0-alpha.1", Some(20), false),
        rel("v0.174.0", Some(20), false),
        rel("codex-v0.174.1", Some(20), false),
        rel("rust-v0.175.0", None, true),
        rel("rust-v0.176.0", None, false),
        rel("rust-v0.177.0", Some(20), true),
        rel("rust-v0.171.0", Some(9), false),
        rel("rust-v0.170.10", Some(12), false),
        rel("rust-v0.170.5", Some(20), false),
        rel("rust-v0.170.0", Some(30), false),
        rel("rust-v0.169.0", Some(40), false),
    ];
    let local = codex::Local {
        pinned: "0.170.0".to_string(),
        skipped: vec![
            ("0.171.0".to_string(), "速すぎた".to_string()),
            ("0.171.0".to_string(), "二つ目".to_string()),
        ],
    };
    let f = codex::found(&local, &releases, now() - GRACE);
    assert_eq!(f.title, "Codex CLI");
    assert_eq!(f.pinned, "0.170.0");
    let newer = |v: &str, skipped: Option<&str>, age: Age| Newer {
        version: v.to_string(),
        skipped: skipped.map(str::to_string),
        age,
    };
    assert_eq!(
        f.newer,
        vec![
            newer("0.170.5", None, Age::Ripe),
            newer("0.170.10", None, Age::Ripe),
            newer("0.171.0", Some("速すぎた"), Age::Unknown),
            newer("0.172.0", None, Age::Young),
        ]
    );
    assert_eq!(
        f.line().as_deref(),
        Some("Codex CLI: 0.170.0 → 0.170.5・0.170.10")
    );
    // 境目はちょうど 7 日 (WSL の日数 (24 時間の数) が 7 以上と同じ)
    let f = codex::found(
        &local,
        &[
            rel("rust-v0.170.1", Some(7), false),
            rel("rust-v0.170.2", Some(6), false),
        ],
        now() - GRACE,
    );
    assert_eq!(
        f.newer,
        vec![
            newer("0.170.1", None, Age::Ripe),
            newer("0.170.2", None, Age::Young)
        ]
    );
    for (tag, want) in [
        ("rust-v0.177.3", Some("0.177.3")),
        ("rust-v0.177.3-alpha.1", None),
        ("rust-v0.177", None),
        ("v0.177.3", None),
        ("rust-v0.177.3.1", None),
    ] {
        assert_eq!(codex::tag_version(tag), want, "{tag}");
    }
    // claude-code の tag は v<X.Y.Z> (後ろの付いた tag・頭の違う tag は版にしない)
    for (tag, want) in [
        ("v2.1.354", Some("2.1.354")),
        ("v2.1.354-beta", None),
        ("2.1.354", None),
        ("rust-v2.1.354", None),
        ("v2.1", None),
    ] {
        assert_eq!(claude_code::tag_version(tag), want, "{tag}");
    }

    // 手順として流す: 知らせる行と、問い合わせ (release の一覧の 100 件だけ。curl は打たない)
    let mut w = codex_world();
    w.add(CODEX, "0.171.0", 9);
    w.add(CODEX, "0.172.0", 3);
    let r = w.run(CHECK);
    assert_eq!(
        r.out,
        vec![
            format!("!! {HEADING}"),
            "   Codex CLI: 0.170.0 → 0.171.0".to_string()
        ]
    );
    assert_eq!(
        r.calls,
        vec!["gh auth token".to_string(), "gh api graphql".to_string()]
    );
    let q = &r.queries()[0];
    assert!(
        q.contains("r_codex: repository(owner: \"openai\", name: \"codex\") { releases(first: 100, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { tagName publishedAt isDraft } } }"),
        "{q}"
    );
    // 見送りの一覧 (BOM・CRLF・注釈) の版は知らせない
    w.write(
        codex::SKIPPED_REL,
        "\u{feff}# 注釈\r\n\r\n0.171.0 試したら sandbox が動かなかった\r\n",
    );
    let r = w.run(CHECK);
    assert_eq!(r.outcomes[0].kind, Kind::Ok, "{:?}", r.out);
}

/// codex: releases.json の誤り (無い・JSON でない・版の形・target の sha256 の形・足りない target・余分な target)・見送りの一覧の誤りは、
/// release を問い合わせずに確かめられない。release の一覧の別名が落ちたら codex だけを確かめられない
#[test]
fn codex_troubles() {
    let failed = |w: &World| -> (Vec<String>, Vec<String>) {
        let r = w.run(CHECK);
        let f = r
            .outcomes
            .iter()
            .find(|o| o.kind == Kind::Failed)
            .unwrap_or_else(|| panic!("{:?}", r.out));
        (f.notes.clone(), r.queries())
    };
    let path_of = |w: &World| {
        crate::context::join_segments(&w.t.path().join("repo"), codex::RELEASES_REL)
            .display()
            .to_string()
    };
    let w = codex_world();
    w.write(codex::RELEASES_REL, "not json");
    let (notes, q) = failed(&w);
    assert_eq!(
        notes[0],
        format!(
            "codex: releases.json が読めません (無い・JSON でない): {}",
            path_of(&w)
        )
    );
    assert!(!q[0].contains("r_codex"));
    let w = codex_world();
    w.write(
        codex::RELEASES_REL,
        r#"{"version":"0.177","sha256":{"aarch64-pc-windows-msvc":"bbbb","zz-new":"x","riscv64-linux":"y","aarch64-unknown-linux-musl":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc","x86_64-pc-windows-msvc":"DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD","x86_64-unknown-linux-musl":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}}"#,
    );
    let (notes, q) = failed(&w);
    assert_eq!(
        notes[0],
        format!(
            "codex: releases.json から固定した版と sha256 を読めません (version=0.177 sha256.aarch64-apple-darwin= sha256.aarch64-pc-windows-msvc=bbbb sha256.x86_64-pc-windows-msvc=DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD sha256.riscv64-linux=(知らない target) sha256.zz-new=(知らない target)): {}",
            path_of(&w)
        )
    );
    assert!(!q[0].contains("r_codex"));
    let w = codex_world();
    w.write(codex::SKIPPED_REL, "0.171 速すぎた\n");
    let (notes, _) = failed(&w);
    assert_eq!(
        notes[0],
        "codex: 見送りの一覧の 1 行目が読めません (nix/pkgs/codex/skipped-versions.txt): 0.171 速すぎた / 1 行に「版 理由」を空白で区切って書く。版は Codex CLI の版の形 (例: 0.171.0 試したら設定が読めなかった)。"
    );

    // release の一覧が読めないのは codex だけ (ほかの名前は知らせる)
    let mut w = codex_world();
    w.host = "group = \"minimum\"\n[tools]\nwindowsCodex = true\nwindowsNtn = true\n".to_string();
    w.net.releases.remove(codex::REPO);
    w.add("ntn", "0.23.29", 10);
    let r = w.run(CHECK);
    let f = r.outcomes.iter().find(|o| o.kind == Kind::Failed).unwrap();
    assert_eq!(
        f.notes[0],
        "codex: GitHub の openai/codex の release の一覧を読めませんでした (gh api graphql): / Could not resolve to a Repository with the name 'openai/codex'."
    );
    assert!(
        r.out
            .contains(&"   Windows の ntn: 0.23.28 → 0.23.29".to_string())
    );
}

// ------------------------------------------------------------------ 流し方

/// check・dry-run・apply は同じことをして、何も書かない (World::run が記録の置き場を見る)
#[test]
fn every_mode_only_reads() {
    let mut w = World::new();
    w.add("ntn", "0.23.29", 10);
    let check = w.run(CHECK);
    for mode in [
        Mode::DryRun { force: false },
        Mode::DryRun { force: true },
        Mode::Apply { force: false },
        Mode::Apply { force: true },
    ] {
        let r = w.run(mode);
        assert_eq!(r.out, check.out, "{mode:?}");
        assert_eq!(r.calls, check.calls, "{mode:?}");
        assert_eq!(r.outcomes, check.outcomes, "{mode:?}");
    }
    let info = PinUpdates.info();
    assert_eq!(
        (info.id, info.order, info.gate, info.ported,),
        ("pin-updates", 97, Gate::Tool("windowsGh"), true)
    );
}

/// 2 フェーズの apply (jobs > 1) では、Phase 1 の check の答えを使い、Phase 2 で GitHub に問い合わせ直さない。確かめられなかった
/// (GitHub が答えない・オフライン) ときも 1 回だけで、行は Phase 1 の failed のまま (待ちが倍にならない)
#[test]
fn two_phase_apply_asks_github_once_even_when_it_fails() {
    for graphql in [
        None,
        Some(Answer::fail(1, &[], &["gh: HTTP 502: 502 Bad Gateway"])),
    ] {
        let mut w = World::new();
        w.host.push_str("windowsGh = true\n");
        let failing = graphql.is_some();
        w.net.graphql = graphql;
        let sys = w.sys();
        let (repo, roots, state_dir, host) = w.ctx_parts();
        let mut out = Vec::new();
        let rows = {
            let mut ctx = Ctx {
                repo,
                roots,
                state_dir,
                host,
                sys: &sys,
                out: &mut out,
            };
            let steps: Vec<Box<dyn Step>> = vec![Box::new(PinUpdates)];
            crate::runner::execute_with_jobs(&mut ctx, Mode::Apply { force: false }, &steps, 4)
        };
        let asked = sys
            .calls()
            .iter()
            .filter(|c| {
                let a = c.args_lossy();
                a.len() == 4 && a[0] == "api" && a[1] == "graphql"
            })
            .count();
        assert_eq!(asked, 1, "failing={failing}");
        let kinds: Vec<Kind> = rows.iter().map(|r| r.kind).collect();
        let want = if failing { Kind::Failed } else { Kind::Ok };
        assert_eq!(kinds, vec![want], "{rows:?}");
    }
}

// ------------------------------------------------------------------ 部品

#[test]
fn version_cmp_is_sort_v() {
    use std::cmp::Ordering::*;
    for (a, b, o) in [
        ("1.9", "1.10", Less),
        ("0.9.5", "0.10.0", Less),
        ("9.8.3.0", "10.0.0.0", Less),
        ("1.104.6", "1.104.6.0", Less),
        ("2.56.0.4", "2.56.1", Less),
        ("1.01", "1.1", Less),
        ("01.1", "1.001", Less),
        ("1.2.3", "1.2.3", Equal),
        ("1.0~rc1", "1.0", Less),
        ("1.0a", "1.0", Greater),
        ("a.tar.gz", "a.1.tar.gz", Less),
        ("", "1", Less),
        (".", "..", Less),
        (".a", "b", Less),
    ] {
        assert_eq!(version_cmp(a, b), o, "{a} {b}");
        assert_eq!(version_cmp(b, a), o.reverse(), "{b} {a}");
    }
    assert!(newer_than("0.10.0", "0.9.5"));
    assert!(!newer_than("0.9.5", "0.9.5"));
    assert!(!newer_than("0.9.4", "0.9.5"));
}

#[test]
fn bash_like_helpers() {
    assert_eq!(
        read_fields("  1.2.3 \t  a  b \t ", 2),
        vec!["1.2.3", "a  b"]
    );
    assert_eq!(read_fields("1.2.3", 2), vec!["1.2.3", ""]);
    assert_eq!(
        read_fields(" app  0.1.14   x y  ", 3),
        vec!["app", "0.1.14", "x y"]
    );
    assert_eq!(read_fields("app", 3), vec!["app", "", ""]);
    assert_eq!(read_lines("a\n\nb"), vec!["a", "", "b"]);
    assert_eq!(read_lines("a\r\n"), vec!["a\r"]);
    assert!(read_lines("").is_empty());
    assert_eq!(
        reason_of(&["!! a".into(), "   ".into(), "   b".into(), "c".into()]),
        "a / b"
    );
    assert_eq!(reason_of(&["x".into()]), "x");
    assert_eq!(
        pinned_value("    [string]$Version = '0.9.5',\r", "Version").as_deref(),
        Some("0.9.5")
    );
    assert_eq!(pinned_value("[string]$VersionX = '1'", "Version"), None);
    assert_eq!(pinned_value("[String]$Version = '1'", "Version"), None);
    assert_eq!(
        pinned_value("[string]$Version = ''", "Version").as_deref(),
        Some("")
    );
    assert_eq!(
        id_value("    $packageId = 'Notion.ntn'", "packageId").as_deref(),
        Some("Notion.ntn")
    );
    assert_eq!(id_value("$packageId = '.x'", "packageId"), None);
    assert_eq!(id_value("$packageId = 'a b'", "packageId"), None);
    assert_eq!(
        manifest_dir("Microsoft.VisualStudio.2022.BuildTools"),
        "manifests/m/Microsoft/VisualStudio/2022/BuildTools"
    );
    assert_eq!(title_of("herdr-core"), "herdr-core");
    assert_eq!(title_of("herdr-app"), "Windows の herdr-app");
}

/// HEAD の応答の最後の状態と Last-Modified (状態の行ごとに空に戻す)・HTTP の日時・UTC の ISO 8601
#[test]
fn http_dates_and_iso_times() {
    let lines = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        final_response(&lines(&[
            "HTTP/1.1 301 Moved",
            "Last-Modified: Wed, 12 Nov 2026 03:04:05 GMT\r",
            "HTTP/2 404"
        ])),
        (Some("404".into()), None)
    );
    assert_eq!(
        final_response(&lines(&[
            "HTTP/2 302",
            "location: x",
            "",
            "HTTP/2 200\r",
            "LAST-MODIFIED:  Wed, 12 Nov 2026 03:04:05 GMT \r",
            "x-other: 1"
        ])),
        (
            Some("200".into()),
            Some("Wed, 12 Nov 2026 03:04:05 GMT".into())
        )
    );
    assert_eq!(final_response(&lines(&["x", "HTTP/x 200"])), (None, None));
    // 2026-11-12T03:04:05Z
    assert_eq!(
        http_date("Thu, 12 Nov 2026 03:04:05 GMT"),
        crate::token_audit::parse_iso("2026-11-12T03:04:05Z")
    );
    assert_eq!(http_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
    for bad in [
        "Thu, 12 Nov 2026 03:04:05 UTC",
        "Thu 12 Nov 2026 03:04:05 GMT",
        "Thu, 12 November 2026 03:04:05 GMT",
        "Thu, 31 Feb 2026 03:04:05 GMT",
        "Thu, 12 Nov 26 03:04:05 GMT",
        "Thu, 12 Nov 2026 3:04:05 GMT",
        "2026-11-12T03:04:05Z",
        "",
    ] {
        assert_eq!(http_date(bad), None, "{bad}");
    }
    // 偽の HEAD が書く字と読む字が戻る
    for t in [0, 1_700_000_000, now()] {
        assert_eq!(http_date(&http_date_of(t)), Some(t), "{t}");
    }
    assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(
        crate::token_audit::parse_iso(&iso_utc(1_765_432_100)),
        Some(1_765_432_100)
    );
}

/// release の鍵 (WSL の release_key の jq の式と同じ字): v<X.Y.Z>・v<X.Y.Z>.windows.<N>・asset の OpenSSH-Win64-v<版>.msi
#[test]
fn release_keys() {
    let k = |key: ReleaseKey, tag: &str, assets: &[&str]| {
        key.key(
            tag,
            &assets.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        k(ReleaseKey::VTag, "v2.1.318", &[]).as_deref(),
        Some("2.1.318")
    );
    for bad in ["2.1.318", "v2.1", "v2.1.318.1", "v2.1.318-beta", "v2.1.x"] {
        assert_eq!(k(ReleaseKey::VTag, bad, &[]), None, "{bad}");
    }
    assert_eq!(
        k(ReleaseKey::GitForWindows, "v2.56.0.windows.1", &[]).as_deref(),
        Some("2.56.0")
    );
    assert_eq!(
        k(ReleaseKey::GitForWindows, "v2.56.0.windows.4", &[]).as_deref(),
        Some("2.56.0.4")
    );
    for bad in [
        "v2.57.0-rc0.windows.1",
        "v2.56.0.windows.",
        "v2.56.0.windows.1.windows.2",
        "v2.56.windows.1",
        "2.56.0.windows.1",
    ] {
        assert_eq!(k(ReleaseKey::GitForWindows, bad, &[]), None, "{bad}");
    }
    assert_eq!(
        k(
            ReleaseKey::OpenSshMsi,
            "10.0.0.0p2-Preview",
            &[
                "OpenSSH-ARM64-v10.0.0.0.msi",
                "OpenSSH-Win64.zip",
                "OpenSSH-Win64-v10.0.0.0.msi",
                "OpenSSH-Win64-v10.0.0.1.msi"
            ]
        )
        .as_deref(),
        Some("10.0.0.0")
    );
    assert_eq!(
        k(ReleaseKey::OpenSshMsi, "x", &["OpenSSH-Win64-v10.msi"]),
        None
    );
    assert!(ReleaseKey::OpenSshMsi.needs_assets());
    assert!(!ReleaseKey::VTag.needs_assets());
    // 出た順 (古い順) に並べ、draft・出た時刻の無いもの・鍵の読めないものは除く
    let rel = |tag: &str, published: Option<&str>, draft: bool| github::Release {
        tag: tag.into(),
        published: published.map(str::to_string),
        draft,
        assets: Vec::new(),
    };
    assert_eq!(
        release_rows(
            ReleaseKey::VTag,
            &[
                rel("v1.0.2", Some("2026-12-02T00:00:00Z"), false),
                rel("v1.0.1", Some("2026-12-03T00:00:00Z"), false),
                rel("v1.0.1", Some("2026-12-01T00:00:00Z"), false),
                rel("v1.0.3", None, false),
                rel("v1.0.4", Some("2026-12-04T00:00:00Z"), true),
                rel("v1.0.5-rc1", Some("2026-12-05T00:00:00Z"), false),
                rel("v1.0.6", Some("yesterday"), false),
            ]
        ),
        vec![
            ("1.0.1".to_string(), 1_796_083_200),
            ("1.0.2".to_string(), 1_796_169_600),
            ("1.0.1".to_string(), 1_796_256_000),
        ]
    );
}

/// 問い合わせの文と応答の読み方: 1 行・別名・winget-pkgs の頭と fragment は winget の名前があるときだけ・7 日前の木は数える名前だけ・asset は
/// openssh だけ。応答は、別名の null と errors の path でその名前だけを落とす
#[test]
fn graphql_query_and_reply() {
    let ask = github::Ask {
        winget: vec![
            github::WingetAsk {
                name: "vs-buildtools",
                dir: "manifests/m/Microsoft/VisualStudio/2022/BuildTools".into(),
                old: true,
            },
            github::WingetAsk {
                name: "gh",
                dir: "manifests/g/GitHub/cli".into(),
                old: false,
            },
        ],
        releases: vec![github::ReleaseAsk {
            name: "gh",
            repo: "cli/cli",
            first: 30,
            assets: false,
        }],
        tags: Vec::new(),
    };
    assert_eq!(
        github::query(&ask, "2026-12-04T06:44:31Z"),
        "query { winget: repository(owner: \"microsoft\", name: \"winget-pkgs\") { object(expression: \"master\") { ... on Commit { w_vs_buildtools: file(path: \"manifests/m/Microsoft/VisualStudio/2022/BuildTools\") { ...dir } w_gh: file(path: \"manifests/g/GitHub/cli\") { ...dir } history(until: \"2026-12-04T06:44:31Z\", first: 1) { nodes { o_vs_buildtools: file(path: \"manifests/m/Microsoft/VisualStudio/2022/BuildTools\") { ...dir } } } } } } r_gh: repository(owner: \"cli\", name: \"cli\") { releases(first: 30, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { tagName publishedAt isDraft } } } } fragment dir on TreeEntry { object { ... on Tree { entries { name type } } } }"
    );
    // winget の名前が無ければ winget-pkgs の頭も fragment も無い (使わない fragment は GraphQL の誤り)
    let tags_only = github::Ask {
        tags: vec![github::TagAsk {
            name: "herdr-app",
            repo: "herdrdev/herdr-app",
        }],
        ..Default::default()
    };
    let q = github::query(&tags_only, "x");
    assert!(
        !q.contains("winget") && !q.contains("fragment") && !q.contains("history"),
        "{q}"
    );
    // 7 日前の木を読まないなら history も無い
    let no_old = github::Ask {
        winget: vec![github::WingetAsk {
            name: "gh",
            dir: "d".into(),
            old: false,
        }],
        ..Default::default()
    };
    assert!(!github::query(&no_old, "x").contains("history"));
    assert_eq!(
        github::alias('w', "google-japanese-input"),
        "w_google_japanese_input"
    );

    // 応答: 別名ごとに読む
    let body = json!({
        "data": {
            "winget": {"object": {
                "w_ntn": {"object": {"entries": [{"name": "0.23.29", "type": "tree"}, {"name": "x.yaml", "type": "blob"}]}},
                "w_gone": null,
                "w_missing": null,
                "w_mixed": null,
                "w_bad": null,
                "w_file": {"object": {}},
                "history": {"nodes": [{"o_ntn": {"object": {"entries": [{"name": "0.23.28", "type": "tree"}]}}, "o_new": null, "o_missing": null, "o_bad": null}]}
            }},
            "r_gh": {"releases": {"nodes": [{"tagName": "v2.104.0", "publishedAt": "2026-12-01T00:00:00Z", "isDraft": false,
                "releaseAssets": {"nodes": [{"name": "a.msi"}]}}]}},
            "r_bad": null,
            "t_herdr_app": {"refs": {"pageInfo": {"hasNextPage": true, "endCursor": "MTAw"}, "nodes": [{"name": "v0.1.15"}]}},
            "t_herdr_core": {"refs": {"pageInfo": {"hasNextPage": true, "endCursor": null}, "nodes": []}}
        },
        "errors": [
            {"type": "NOT_FOUND", "path": ["winget", "object", "w_missing"], "message": "Could not resolve file for path 'm'."},
            {"type": "NOT_FOUND", "path": ["winget", "object", "w_mixed"], "message": "Could not resolve file for path 'x'."},
            {"type": "SERVICE_UNAVAILABLE", "path": ["winget", "object", "w_mixed"], "message": "w_mixed の誤り"},
            {"path": ["winget", "object", "w_bad"], "message": "w_bad の誤り"},
            {"type": "NOT_FOUND", "path": ["winget", "object", "history", "nodes", 0, "o_missing"], "message": "Could not resolve file for path 'm'."},
            {"path": ["winget", "object", "history", "nodes", 0, "o_bad"], "message": "o_bad の誤り"},
            {"path": ["r_bad"], "message": "r_bad の誤り"}
        ]
    })
    .to_string();
    let reply = Reply::parse(&body, &["gh: w_bad の誤り".to_string()], false);
    assert_eq!(
        reply.winget_now("ntn", "d").unwrap(),
        Some(vec!["0.23.29".to_string()])
    );
    assert_eq!(reply.winget_now("gone", "d").unwrap(), None);
    // 木に無いパス (本物の API は NOT_FOUND の誤りを付ける) は、ディレクトリが無い。NOT_FOUND のほかの誤りもあれば読めない
    assert_eq!(reply.winget_now("missing", "d").unwrap(), None);
    assert_eq!(
        reason_of(&reply.winget_now("mixed", "d").unwrap_err()),
        "GitHub の winget-pkgs の d を読めませんでした (gh api graphql): / Could not resolve file for path 'x'."
    );
    assert_eq!(reply.winget_now("file", "d").unwrap(), Some(Vec::new()));
    assert_eq!(
        reason_of(&reply.winget_now("bad", "d").unwrap_err()),
        "GitHub の winget-pkgs の d を読めませんでした (gh api graphql): / w_bad の誤り"
    );
    // 問い合わせていない別名は読めない (stderr をわけに)
    assert_eq!(
        reason_of(&reply.winget_now("other", "d").unwrap_err()),
        "GitHub の winget-pkgs の d を読めませんでした (gh api graphql): / gh: w_bad の誤り"
    );
    assert_eq!(
        reply.winget_old("ntn", "d").unwrap(),
        ["0.23.28".to_string()].into_iter().collect()
    );
    assert!(reply.winget_old("new", "d").unwrap().is_empty());
    assert!(reply.winget_old("missing", "d").unwrap().is_empty());
    assert_eq!(
        reason_of(&reply.winget_old("bad", "d").unwrap_err()),
        "GitHub の winget-pkgs の d (猶予の境目の commit) を読めませんでした (gh api graphql): / o_bad の誤り"
    );
    assert_eq!(
        reply.releases("gh", "cli/cli").unwrap(),
        vec![github::Release {
            tag: "v2.104.0".into(),
            published: Some("2026-12-01T00:00:00Z".into()),
            draft: false,
            assets: vec!["a.msi".into()],
        }]
    );
    assert_eq!(
        reason_of(&reply.releases("bad", "o/n").unwrap_err()),
        "GitHub の o/n の release の一覧を読めませんでした (gh api graphql): / r_bad の誤り"
    );
    assert_eq!(
        reply.tags("herdr-app", "herdrdev/herdr-app").unwrap(),
        github::Page {
            names: vec!["v0.1.15".into()],
            next: Some("MTAw".into()),
        }
    );
    assert!(
        reason_of(&reply.tags("herdr-core", "herdrdev/herdr-core").unwrap_err())
            .ends_with("続きがあるのに endCursor が無い")
    );
    // history が読めなければ、history の誤りだけをわけにする (ほかの名前の NOT_FOUND を混ぜない)
    let hist = Reply::parse(
        &json!({
            "data": {"winget": {"object": {"w_x": null, "history": null}}},
            "errors": [
                {"type": "NOT_FOUND", "path": ["winget", "object", "w_x"], "message": "Could not resolve file for path 'x'."},
                {"path": ["winget", "object", "history"], "message": "history の誤り"}
            ]
        })
        .to_string(),
        &[],
        false,
    );
    assert_eq!(
        reason_of(&hist.winget_old("ntn", "d").unwrap_err()),
        "GitHub の winget-pkgs の d (猶予の境目の commit) を読めませんでした (gh api graphql): / history の誤り"
    );
    // 7 日前より前の commit が無ければ、どの版も 7 日たっていない
    let none = Reply::parse(
        r#"{"data":{"winget":{"object":{"history":{"nodes":[]}}}}}"#,
        &[],
        true,
    );
    assert!(none.winget_old("ntn", "d").unwrap().is_empty());
}

/// run_split: 流す口に来た行から写しの行を順に除いたものが stderr
#[test]
fn run_split_separates_stderr() {
    let sys = FakeSys::new(|_| RunResult {
        exit: Exit::Code(1),
        output: vec!["body".into(), stderr_line("gh: x"), "body2".into()],
    });
    let mut out = Vec::new();
    let ctx = Ctx {
        repo: "/r".into(),
        roots: Roots::from_home(Path::new("/h")),
        state_dir: "/s".into(),
        host: parse("", Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
        sys: &sys,
        out: &mut out,
    };
    let s = run_split(&ctx, CommandSpec::new("gh"));
    assert_eq!(s.out, vec!["body", "body2"]);
    assert_eq!(s.err, vec!["gh: x"]);
    assert!(sys.calls()[0].stdout_only);
}

// ------------------------------------------------------------------ check-*.sh の字

fn script_text(rel: &str) -> String {
    let p = crate::context::join_segments(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(".."),
        rel,
    );
    // Windows の CI の checkout は CRLF になりうる
    std::fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("\r\n", "\n")
}

/// 版の正規表現を、runner の欄の数にする
fn parts_of(re: &str) -> (usize, usize) {
    match re {
        r"^[0-9]+(\.[0-9]+){1,3}$" => (2, 4),
        r"^[0-9]+\.[0-9]+\.[0-9]+$" => (3, 3),
        r"^[0-9]+\.[0-9]+\.[0-9]+(\.[0-9]+)?$" => (3, 4),
        r"^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$" => (4, 4),
        other => panic!("知らない版の形: {other} (runner の version_parts に写す)"),
    }
}

/// release の鍵の jq の式を、runner の読み方にする
fn key_of(jq: &str) -> ReleaseKey {
    match jq {
        r#"[.assets[]?.name | capture("^OpenSSH-Win64-v(?<v>[0-9]+(\\.[0-9]+){1,3})\\.msi$").v] | first // """# => {
            ReleaseKey::OpenSshMsi
        }
        r#"(.tag_name // "" | capture("^v(?<k>[0-9]+\\.[0-9]+\\.[0-9]+)$").k) // """# => {
            ReleaseKey::VTag
        }
        r#"(.tag_name // "" | capture("^v(?<v>[0-9]+\\.[0-9]+\\.[0-9]+)\\.windows\\.(?<n>[0-9]+)$") | if .n == "1" then .v else .v + "." + .n end) // """# => {
            ReleaseKey::GitForWindows
        }
        other => panic!("知らない release の鍵: {other} (runner の ReleaseKey に写す)"),
    }
}

/// 名前ごとの題・読み先・見送りの一覧・param・変数・版の形・例・Preview・出た日の取り方は WSL の check-winget-version.sh と同じ
#[test]
fn winget_specs_match_the_wsl_script() {
    let s = script_text("nix/scripts/check-winget-version.sh");
    let start = s.find("case ${name} in\n").unwrap();
    let body = &s[start..s[start..].find("\nesac\n").unwrap() + start];
    let value = |block: &str, key: &str| -> Option<String> {
        block.lines().find_map(|l| {
            let l = l.trim();
            let v = l.strip_prefix(&format!("{key}="))?;
            Some(v.trim_matches('\'').to_string())
        })
    };
    for spec in SPECS {
        let open = format!("\n  {})\n", spec.name);
        let i = body
            .find(&open)
            .unwrap_or_else(|| panic!("{} の case が無い", spec.name));
        let block = &body[i + open.len()..];
        let block = &block[..block.find("\n    ;;").unwrap()];
        assert_eq!(
            value(block, "title").as_deref(),
            Some(spec.title),
            "{}",
            spec.name
        );
        let pin_source = value(block, "pin_source").unwrap_or_else(|| "pins".into());
        let pin_file = format!(
            "win/{}",
            value(block, "pin_rel").unwrap_or_else(|| "pins.json".into())
        );
        assert_eq!(pin_file, spec.pin_file, "{}", spec.name);
        let skipped = value(block, "skipped_rel")
            .map(|r| format!("win/{r}"))
            .unwrap_or_else(|| format!("win/{}/skipped-versions.txt", spec.name));
        assert_eq!(skipped, spec.skipped, "{}", spec.name);
        match spec.pin_source {
            PinSource::PinsJson => {
                assert_eq!(pin_source, "pins", "{}", spec.name);
            }
            PinSource::BootstrapPs1 {
                version_param,
                id_var,
            } => {
                assert_eq!(pin_source, "ps1", "{}", spec.name);
                assert_eq!(
                    value(block, "version_param").unwrap_or_else(|| "Version".into()),
                    version_param,
                    "{}",
                    spec.name
                );
                assert_eq!(
                    value(block, "id_var").unwrap_or_else(|| "packageId".into()),
                    id_var,
                    "{}",
                    spec.name
                );
            }
        }
        assert_eq!(
            parts_of(&value(block, "version_re").unwrap()),
            spec.version_parts,
            "{}",
            spec.name
        );
        assert_eq!(
            value(block, "pinned_version_re").map(|r| parts_of(&r)),
            spec.pinned_parts,
            "{}",
            spec.name
        );
        assert_eq!(
            value(block, "version_example").as_deref(),
            Some(spec.version_example),
            "{}",
            spec.name
        );
        let nested: Vec<String> = value(block, "nested_dirs")
            .map(|v| {
                v.trim_start_matches('(')
                    .trim_end_matches(')')
                    .split_whitespace()
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(nested, spec.nested_dirs, "{}", spec.name);
        // 候補の線は正規表現の `^7\.6\.` を頭の字の `7.6.` にしたもの
        let series =
            value(block, "series_re").map(|r| r.trim_start_matches('^').replace("\\.", "."));
        assert_eq!(series.as_deref(), spec.series, "{}", spec.name);
        // 出た日の取り方 (github なら repo・読む件数 (既定 30)・鍵の読み方)
        let dates = match value(block, "dates_from").as_deref() {
            Some("winget") => Dates::Winget,
            Some("github") => Dates::Release {
                repo: Box::leak(value(block, "releases_repo").unwrap().into_boxed_str()),
                first: value(block, "releases_per_page")
                    .map(|n| n.parse().unwrap())
                    .unwrap_or(30),
                key: key_of(&value(block, "release_key").unwrap()),
            },
            other => panic!("{}: 知らない dates_from: {other:?}", spec.name),
        };
        assert_eq!(dates, spec.dates, "{}", spec.name);
    }
    // case の名前は SPECS と同じ並び (WSL の all_names の winget の名前)
    let names: Vec<&str> = body
        .lines()
        .filter_map(|l| l.strip_prefix("  ")?.strip_suffix(')'))
        .filter(|n| !n.starts_with(' ') && *n != "*")
        .collect();
    assert_eq!(names, SPECS.iter().map(|s| s.name).collect::<Vec<_>>());
    // 読み方と誤りの文の形・出た日の数え方
    for needle in [
        r#"releases_per_page=30"#,
        r#"cannot_check "pins.json が読めません (無い・JSON でない): ${pin_label}""#,
        r#"cannot_check "固定した版が読めません: ${pin_label} の tools.${name}.version がありません。""#,
        r#"cannot_check "固定した版が読めません: ${pin_label} の tools.${name}.version の値 '${pinned}' が ${title} の版の形ではありません (例: ${version_example})。""#,
        r#"cannot_check "パッケージ ID が読めません: ${pin_label} の tools.${name}.package_id がありません。""#,
        r#"pinned_re="^[[:space:]]*\\[string\\][\$]${version_param}[[:space:]]*=[[:space:]]*'([^']*)'""#,
        r#"id_re="^[[:space:]]*[\$]${id_var}[[:space:]]*=[[:space:]]*'([A-Za-z0-9][A-Za-z0-9.-]*)'""#,
        r#"cannot_check "${ps1_name} が読めません: ${pin_label}""#,
        r#"cannot_check "固定した版が読めません: ${pin_label} に [string]\$${version_param} = '<版>' の行がありません。""#,
        r#"cannot_check "固定した版が読めません: ${pin_label} の -${version_param} の既定値 '${pinned}' が ${title} の版の形ではありません (例: ${version_example})。""#,
        r#"cannot_check "パッケージ ID が読めません: ${pin_label} に \$${id_var} = '<ID>' の行がありません。""#,
        r#"manifest_dir="manifests/${initial,,}/${package_id//.//}""#,
        r#"cannot_check "見送りの一覧の ${n} 行目が読めません (${skipped_label}): ${line}" \"#,
        r#""1 行に「版 理由」を空白で区切って書く。版は ${title} の版の形 (例: ${version_example} 試したら設定が読めなかった)。""#,
        r#"gone_why="${manifest_dir} に版のディレクトリが無い""#,
        r#"cannot_check "${package_id} が winget-pkgs に無い (${gone_why})。新しい版を出せない""#,
        r#"versions=$(grep -E "${version_re}" <<<"${names}" | sort -V -r || true)"#,
        r#"versions=$(grep -E "${series_re}" <<<"${versions}" || true)"#,
        // release の一覧は runner と同じく、新しく作った順に releases_per_page 件
        r#"releases(first: $first, orderBy: {field: CREATED_AT, direction: DESC})"#,
        r#"-F "first=${releases_per_page}""#,
        r#"| [.[] | select((.draft | not) and .published_at != null)"#,
        r#"| sort_by(.at)[]"#,
        // winget-pkgs に載った日は、版のディレクトリの history のいちばん古い commit の日
        r#"vars+=(-f "p${k}=${manifest_dir}/${unskipped[k]}")"#,
        r#"h${k}: history(path: \$p${k}, first: 100"#,
        r#"| last // empty"#,
        r#"| (.committedDate | fromdateiso8601) as $at"#,
        r#"((now - $at) / 86400 | floor | tostring)"#,
    ] {
        assert!(
            s.contains(needle),
            "check-winget-version.sh に無い: {needle}"
        );
    }
    // 依存の更新の skill の候補は、日数 (24 時間の数) が猶予以上の版を選ぶ (runner の境目と同じ)
    let candidates = script_text("nix/scripts/windows-pin-updates.sh");
    assert!(candidates.contains("select(.age != null and .age >= $g)"));
}

/// herdr-app・herdr-core の読み方と文は WSL の check-herdr-app-version.sh と同じ
#[test]
fn herdr_texts_match_the_wsl_script() {
    let s = script_text("nix/scripts/check-herdr-app-version.sh");
    for needle in [
        format!("releases='{}'", herdr::RELEASES_URL),
        r#"app:*) echo "${releases}/app/$2/herdr-app-$3.tar.gz" ;;"#.to_string(),
        r#"core:windows-x86_64) echo "${releases}/core/$2/herdr-core-windows-x86_64.zip" ;;"#.to_string(),
        r#"releases_file=${args[0]:-${repo_dir}/nix/pkgs/herdr-core/releases.json}"#.to_string(),
        r#"echo "!! releases.json が読めません (無い・JSON でない): ${releases_file}" >&2"#.to_string(),
        r#"echo "!! releases.json から固定した版と sha256 を読めません (${bad# }): ${releases_file}" >&2"#.to_string(),
        r#"echo "!! 確かめられなかった: 見送りの一覧の ${n} 行目が読めません (${skipped_label}): ${line}" >&2"#.to_string(),
        r#"echo "   1 行に「app か core・版・理由」を空白で区切って書く (例: app 0.1.14 試したら窓が開かなかった)。" >&2"#.to_string(),
        r#"refs='refs(refPrefix: "refs/tags/", first: 100'"#.to_string(),
        r#"sed -n 's/^v\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)$/\1/p' "${tags}" | sort -V"#.to_string(),
        r#"headers=$(curl -sSIL --max-time 60 "$1" </dev/null) || return 1"#.to_string(),
        r#"if [[ ${line} =~ ^HTTP/[0-9.]+\ ([0-9]{3}) ]]; then"#.to_string(),
        r#"elif [[ ${line,,} == last-modified:* ]]; then"#.to_string(),
        r#"if [[ ${status} == 404 ]]; then"#.to_string(),
        r#"[[ ${status} == 200 && -n ${lm} ]] || return 1"#.to_string(),
        r#"age=$(((now - t) / 86400))"#.to_string(),
        r#"problem=${problem:-"${kind} ${v} の成果物の公開日 (HEAD の Last-Modified) を読めない: $(artifact_url "${kind}" "${v}" windows-x86_64)"}"#.to_string(),
        r#"json_component app "${app_version}" herdrdev/herdr-app herdr-app "${tmp}/app.json" || exit 2"#.to_string(),
        r#"json_component core "${core_version}" herdrdev/herdr-core herdr-core "${tmp}/core.json" || exit 2"#.to_string(),
        r#"if [[ $1 == herdr-core ]]; then"#.to_string(),
        r#"echo "Windows の $1""#.to_string(),
        "app_targets=(linux-aarch64 linux-x86_64 windows-x86_64)".to_string(),
        "core_targets=(linux-aarch64 linux-x86_64 windows-x86_64)".to_string(),
    ] {
        assert!(s.contains(&needle), "check-herdr-app-version.sh に無い: {needle}");
    }
    assert_eq!(herdr::RELEASES_REL, "nix/pkgs/herdr-core/releases.json");
    assert_eq!(
        herdr::SKIPPED_REL,
        "nix/pkgs/herdr-core/skipped-versions.txt"
    );
    assert_eq!(
        herdr::COMPONENTS,
        [
            ("herdr-app", "app", "herdrdev/herdr-app"),
            ("herdr-core", "core", "herdrdev/herdr-core")
        ]
    );
    // sha256 の誤りの並びは、WSL の連想配列が持つ 6 つの鍵 (並びは bash の鍵の順)
    let mut keys: Vec<String> = SHA_KEYS.iter().map(|(k, t)| format!("{k}:{t}")).collect();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "app:linux-aarch64",
            "app:linux-x86_64",
            "app:windows-x86_64",
            "core:linux-aarch64",
            "core:linux-x86_64",
            "core:windows-x86_64"
        ]
    );
}

/// codex の読み方と文は WSL の check-codex-version.sh と同じ (場所・repo・tag の形・target・件数・題・誤りの文・release の数え方)
#[test]
fn codex_texts_match_the_wsl_script() {
    let s = script_text("nix/scripts/check-codex-version.sh");
    let (owner, name) = codex::REPO.split_once('/').unwrap();
    for needle in [
        format!(
            "releases_file=${{args[0]:-${{repo_dir}}/{}}}",
            codex::RELEASES_REL
        ),
        format!("repo_owner={owner}"),
        format!("repo_name={name}"),
        format!("tag_prefix={}", codex::TAG_PREFIX),
        format!("releases_first={}", codex::FIRST),
        format!("targets=({})", codex::TARGETS.join(" ")),
        format!("title='{}'", codex::TITLE),
        format!("version_example={}", codex::VERSION_EXAMPLE),
        r#"echo "!! releases.json が読めません (無い・JSON でない): ${releases_file}" >&2"#.to_string(),
        r#"echo "!! releases.json から固定した版と sha256 を読めません (${bad# }): ${releases_file}" >&2"#.to_string(),
        r#"[[ ${version} =~ ${version_re} ]] || bad+=" version=${version}""#.to_string(),
        r#"[[ ${pinned_sha[${target}]} =~ ^[0-9a-f]{64}$ ]] || bad+=" sha256.${target}=${pinned_sha[${target}]}""#.to_string(),
        r#"[[ -z ${target} ]] || bad+=" sha256.${target}=(知らない target)""#.to_string(),
        r#"cannot_check "見送りの一覧の ${n} 行目が読めません (${skipped_label}): ${line}" \"#.to_string(),
        r#""1 行に「版 理由」を空白で区切って書く。版は ${title} の版の形 (例: ${version_example} 試したら設定が読めなかった)。""#.to_string(),
        r#"cannot_check "GitHub の ${repo_owner}/${repo_name} の release の一覧を読めませんでした (gh api graphql):" "${list_why}""#.to_string(),
        // release の一覧は runner と同じく、新しく作った順に releases_first 件
        r#"releases(first: $first, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { tagName publishedAt isDraft isPrerelease url } }"#.to_string(),
        r#"-F "first=${releases_first}""#.to_string(),
        r#"| [ .[] | select((.isDraft | not) and .publishedAt != null)"#.to_string(),
        r#"capture("^" + $prefix + "(?<v>[0-9]+[.][0-9]+[.][0-9]+)$")"#.to_string(),
        "| sort_by(.at)".to_string(),
        r#"| reduce .[] as $r ([]; if any(.[]; .v == $r.v) then . else . + [$r] end)"#.to_string(),
        r#"--argjson age "$(((now - ${at[${v}]}) / 86400))""#.to_string(),
    ] {
        assert!(s.contains(&needle), "check-codex-version.sh に無い: {needle}");
    }
    assert_eq!(codex::RELEASES_REL, "nix/pkgs/codex/releases.json");
    assert_eq!(codex::SKIPPED_REL, "nix/pkgs/codex/skipped-versions.txt");
}

/// claude-code の読み方と文は WSL の check-claude-code-version.sh と同じ (場所・repo・tag の形・target・件数・題・誤りの文・release の数え方。
/// 中身は codex と共通の release_pins.rs なので、codex と同じ字を見る)
#[test]
fn claude_code_texts_match_the_wsl_script() {
    let s = script_text("nix/scripts/check-claude-code-version.sh");
    let (owner, name) = claude_code::REPO.split_once('/').unwrap();
    for needle in [
        format!(
            "releases_file=${{args[0]:-${{repo_dir}}/{}}}",
            claude_code::RELEASES_REL
        ),
        format!("repo_owner={owner}"),
        format!("repo_name={name}"),
        format!("tag_prefix={}", claude_code::TAG_PREFIX),
        format!("releases_first={}", claude_code::FIRST),
        format!("targets=({})", claude_code::TARGETS.join(" ")),
        format!("title='{}'", claude_code::TITLE),
        format!("version_example={}", claude_code::VERSION_EXAMPLE),
        r#"echo "!! releases.json が読めません (無い・JSON でない): ${releases_file}" >&2"#.to_string(),
        r#"echo "!! releases.json から固定した版と sha256 を読めません (${bad# }): ${releases_file}" >&2"#.to_string(),
        r#"[[ ${version} =~ ${version_re} ]] || bad+=" version=${version}""#.to_string(),
        r#"[[ ${pinned_sha[${target}]} =~ ^[0-9a-f]{64}$ ]] || bad+=" sha256.${target}=${pinned_sha[${target}]}""#.to_string(),
        r#"[[ -z ${target} ]] || bad+=" sha256.${target}=(知らない target)""#.to_string(),
        r#"cannot_check "見送りの一覧の ${n} 行目が読めません (${skipped_label}): ${line}" \"#.to_string(),
        r#""1 行に「版 理由」を空白で区切って書く。版は ${title} の版の形 (例: ${version_example} 試したら設定が読めなかった)。""#.to_string(),
        r#"cannot_check "GitHub の ${repo_owner}/${repo_name} の release の一覧を読めませんでした (gh api graphql):" "${list_why}""#.to_string(),
        r#"releases(first: $first, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { tagName publishedAt isDraft isPrerelease url } }"#.to_string(),
        r#"-F "first=${releases_first}""#.to_string(),
        r#"| [ .[] | select((.isDraft | not) and .publishedAt != null)"#.to_string(),
        r#"capture("^" + $prefix + "(?<v>[0-9]+[.][0-9]+[.][0-9]+)$")"#.to_string(),
        "| sort_by(.at)".to_string(),
        r#"| reduce .[] as $r ([]; if any(.[]; .v == $r.v) then . else . + [$r] end)"#.to_string(),
        r#"--argjson age "$(((now - ${at[${v}]}) / 86400))""#.to_string(),
    ] {
        assert!(
            s.contains(&needle),
            "check-claude-code-version.sh に無い: {needle}"
        );
    }
    assert_eq!(
        claude_code::RELEASES_REL,
        "nix/pkgs/claude-code/releases.json"
    );
    assert_eq!(
        claude_code::SKIPPED_REL,
        "nix/pkgs/claude-code/skipped-versions.txt"
    );
}

/// `reads_the_real_repo_files` が名前ごとに足す新しい版 (どの固定した版よりも新しい版。pwsh は読む線 7.6 の中、mise は年の版)
fn far_newer(name: &str) -> &'static str {
    match name {
        "pwsh" => "7.6.99.0",
        "mise" => "2999.1.0",
        "gcloud" => "999.0.0",
        _ => "99.0.0",
    }
}

/// repo の本物の ps1・見送りの一覧・releases.json を読める (GitHub には新しい版を 1 つずつ、30 日前に出たと答えさせる)
#[test]
fn reads_the_real_repo_files() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let groups = Groups::embedded().unwrap();
    let t = TempDir::new("pin-updates-real");
    // 名前ごとに、固定した版に関わらず新しい版 (far_newer) を足した作り物
    let mut net = Net::default();
    for s in SPECS {
        let new = far_newer(s.name);
        let others: &[&str] = if s.name == "pwsh" {
            &["7.7.0.0", "Preview"]
        } else {
            &["0.0.1"]
        };
        let mut es = entries(others);
        es.push(dir_ago(new, 30));
        net.winget.insert(manifest_dir(id_of(s.name)), es);
        if let Some(repo) = release_repo(s.name) {
            net.releases
                .insert(repo.into(), vec![rel_of(s.name, new, ago(30))]);
        }
    }
    for (name, _, repo) in herdr::COMPONENTS {
        let _ = name;
        net.tags
            .insert(repo.into(), vec!["v99.0.0".into(), "v0.0.1".into()]);
    }
    net.releases.insert(
        codex::REPO.into(),
        vec![
            rel_of(CODEX, "99.0.0", ago(30)),
            rel_of(CODEX, "0.0.1", ago(400)),
        ],
    );
    net.releases.insert(
        claude_code::REPO.into(),
        vec![
            rel_of(CLAUDE_CODE, "99.0.0", ago(30)),
            rel_of(CLAUDE_CODE, "0.0.1", ago(400)),
        ],
    );
    net.releases.insert(
        cua_driver::REPO.into(),
        vec![
            rel_of(CUA_DRIVER, "99.0.0", ago(30)),
            rel_of(CUA_DRIVER, "0.0.1", ago(400)),
        ],
    );
    let gcs_body = json!({
        "items": [
            {
                "name": "google-cloud-sdk-999.0.0-windows-x86_64-bundled-python.zip",
                "timeCreated": iso_utc(ago(30)),
            }
        ]
    })
    .to_string();
    net.gcs = Some(Answer::ok(&[&gcs_body]));
    let sys = net.sys().with_program("gh", GH).with_program("curl", CURL);
    std::fs::create_dir_all(t.path().join("ghq/github.com/pollenjp/dotfiles/.git")).unwrap();
    let mut out = Vec::new();
    let outcomes = {
        let mut ctx = Ctx {
            repo,
            roots: Roots::from_home(t.path()),
            state_dir: t.path().join("state"),
            host: parse(
                "[tools]\nwindowsOpenssh = true\nwindowsTailscale = true\nwindowsCodex = true\nwindowsClaudeCode = true\nwindowsHerdr = true\nwindowsNtn = true\nwindowsAgy = true\nwindowsNodejs = true\nwindowsChrome = true\nwindowsThorium = true\nwindowsOrca = true\nwindowsGlab = true\nwindowsAwsCli = true\nwindowsGcloud = true\nwindowsCuaDriver = true\n",
                Path::new("h.toml"),
                groups,
            )
            .unwrap(),
            sys: &sys,
            out: &mut out,
        };
        PinUpdates.run(&mut ctx, CHECK)
    };
    let out = String::from_utf8(out).unwrap();
    assert_eq!(outcomes[0].kind, Kind::Info, "{out}");
    assert_eq!(outcomes[0].notes.len(), NAMES.len() + 2, "{out}");
    for spec in SPECS {
        let want = far_newer(spec.name);
        assert!(
            out.contains(&format!("   {}: ", spec.title)) && out.contains(&format!(" → {want}\n")),
            "{}: {out}",
            spec.name
        );
    }
    // codex は nix/pkgs/codex/releases.json の版と、隣の見送りの一覧
    assert!(
        out.lines()
            .any(|l| l.starts_with("   Codex CLI: ") && l.ends_with(" → 99.0.0")),
        "{out}"
    );
    // claude-code は nix/pkgs/claude-code/releases.json の版と、隣の見送りの一覧
    assert!(
        out.lines()
            .any(|l| l.starts_with("   Claude Code: ") && l.ends_with(" → 99.0.0")),
        "{out}"
    );
    // cua-driver は win/pins.json の版と、見送りの一覧
    assert!(
        out.lines()
            .any(|l| l.starts_with("   Cua Driver: ") && l.ends_with(" → 99.0.0")),
        "{out}"
    );
    // gcloud は win/pins.json の版と、見送りの一覧
    assert!(
        out.lines().any(
            |l| l.starts_with("   Windows の Google Cloud CLI (gcloud): ")
                && l.ends_with(" → 999.0.0")
        ),
        "{out}"
    );
}

// ------------------------------------------------------------------ check-*.sh との突き合わせ

#[cfg(unix)]
mod parity {
    use super::*;
    use crate::hooks::parity as bash;
    use crate::process::{RealSys, Sys};
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    /// winget-pkgs の contents の REST の endpoint の頭
    const CONTENTS: &str = "repos/microsoft/winget-pkgs/contents/";

    /// 偽の gh (WSL が打つ)。打たれた引数を FAKE_LOG に足し、FAKE_DIR の作り物から答える。
    ///   auth token   FAKE_DIR/nologin があればログインしていない
    ///   api graphql  check-*.sh の問い合わせの欄 (winget-pkgs の今の木 now・release の一覧 releases・境目の commit past・版の history
    ///                h<番号>・herdr の tag t<番号>・ソース) ごとに、`serve` が置いた REST の形の答え (FAKE_DIR/api/<endpoint の
    ///                / ? = & : を _ にしたもの>.json) から本物と同じ形の答えを組む。答えの無い木は null (errors なし)、答えの無い
    ///                repo は null と NOT_FOUND の誤り (gh は終了コード 1)。境目の木は、版のディレクトリのうち載った時刻が until
    ///                以前のもの。1 つも無ければ null と NOT_FOUND の誤り。history は since があれば until より前の commit を除く
    const FAKE_GH: &str = r##"printf 'gh %s\n' "$*" >>"${FAKE_LOG}"
if [[ $1 == auth && $2 == token ]]; then
  if [[ -e ${FAKE_DIR}/nologin ]]; then
    echo 'no oauth token found for github.com' >&2
    exit 1
  fi
  echo gho_fake
  exit 0
fi
[[ $1 == api && $2 == graphql ]] || { echo "偽の gh: 知らない: $*" >&2; exit 99; }
shift 2
query=''
declare -A var=()
while (($#)); do
  case $1 in
    -f | -F)
      if [[ ${2%%=*} == query ]]; then
        query=${2#*=}
      else
        var[${2%%=*}]=${2#*=}
      fi
      shift 2
      ;;
    *)
      echo "偽の gh: 知らない引数: $1" >&2
      exit 99
      ;;
  esac
done
# REST の endpoint の答えのファイルを出す (無ければ 1)
api() {
  local f
  f="${FAKE_DIR}/api/$(printf '%s' "$1" | tr '/?=&:' '_____').json"
  [[ -e ${f} ]] || return 1
  cat "${f}"
}
data='{}'
errors='[]'
fail() {
  errors=$(jq -c --argjson p "$1" --arg m "$2" '. + [{path: $p, message: $m, type: "NOT_FOUND"}]' <<<"${errors}")
}
if [[ ${query} == *'now: object(expression: $tree)'* ]]; then
  if c=$(api "repos/microsoft/winget-pkgs/contents/${var[tree]#master:}"); then
    data=$(jq -c --argjson c "${c}" \
      '.winget.now = {entries: [$c[] | {name, type: (if .type == "dir" then "tree" else "blob" end)}]}' <<<"${data}")
  else
    data=$(jq -c '.winget.now = null' <<<"${data}")
  fi
fi
if [[ ${query} == *' releases: repository(owner: $owner, name: $name)'* ]]; then
  if r=$(api "repos/${var[owner]}/${var[name]}/releases?per_page=${var[first]}"); then
    assets=false
    [[ ${query} != *releaseAssets* ]] || assets=true
    data=$(jq -c --argjson r "${r}" --argjson assets "${assets}" '.releases = {releases: {nodes: [$r[]
      | {tagName: .tag_name, publishedAt: .published_at, isDraft: .draft, isPrerelease: .prerelease, url: .html_url}
        + (if $assets then {releaseAssets: {nodes: [.assets[] | {name}]}} else {} end)]}}' <<<"${data}")
  else
    data=$(jq -c '.releases = null' <<<"${data}")
    fail '["releases"]' "Could not resolve to a Repository with the name '${var[owner]}/${var[name]}'."
  fi
fi
hist=$(grep -oE 'h[0-9]+: history\(path: \$p[0-9]+, first: 100(, since: \$until)?\)' <<<"${query}" || true)
if [[ -n ${hist} || ${query} == *' past: history(until: $until, first: 1)'* ]]; then
  object='{}'
  if [[ ${query} == *' past: history(until: $until, first: 1)'* ]]; then
    entries='[]'
    if c=$(api "repos/microsoft/winget-pkgs/contents/${var[dir]}"); then
      while IFS= read -r n; do
        at=$(api "repos/microsoft/winget-pkgs/commits?path=${var[dir]}/${n}&per_page=100" | jq -r '[.[].commit.committer.date] | min // empty')
        if [[ -z ${at} ]] || jq -en --arg a "${at}" --arg u "${var[until]}" '($a | fromdateiso8601) <= ($u | fromdateiso8601)' >/dev/null; then
          entries=$(jq -c --arg n "${n}" '. + [{name: $n, type: "tree"}]' <<<"${entries}")
        fi
      done < <(jq -r '.[] | select(.type == "dir") | .name' <<<"${c}")
    fi
    dir=null
    if [[ ${entries} != '[]' ]]; then
      dir=$(jq -c '{object: {entries: .}}' <<<"${entries}")
    else
      fail '["winget","object","past","nodes",0,"dir"]' "Could not resolve file for path '${var[dir]}'."
    fi
    object=$(jq -c --arg u "${var[until]}" --argjson d "${dir}" \
      '.past = {nodes: [{oid: "b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0", committedDate: $u, dir: $d}]}' <<<"${object}")
  fi
  while IFS= read -r h; do
    [[ -n ${h} ]] || continue
    a=${h%%:*}
    since=''
    [[ ${h} != *since* ]] || since=${var[until]}
    c=$(api "repos/microsoft/winget-pkgs/commits?path=${var[p${a#h}]}&per_page=100") || c='[]'
    object=$(jq -c --arg a "${a}" --argjson c "${c}" --arg since "${since}" '.[$a] = {nodes: [$c[]
      | {oid: "c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0", committedDate: .commit.committer.date}
      | select($since == "" or ((.committedDate | fromdateiso8601) >= ($since | fromdateiso8601)))]}' <<<"${object}")
  done <<<"${hist}"
  data=$(jq -c --argjson o "${object}" '.winget.object = $o' <<<"${data}")
fi
for a in $(grep -oE '(^|[ {])t[0-9]+: repository' <<<"${query}" | grep -oE 't[0-9]+'); do
  i=${a#t}
  repo="${var[o${i}]-${var[o]-}}/${var[n${i}]-${var[n]-}}"
  if t=$(api "repos/${repo}/tags?per_page=100"); then
    data=$(jq -c --arg a "${a}" --argjson t "${t}" --argjson start "${var[after]-0}" '
      ([$t[].name][$start:$start + 100]) as $page
      | (($start + ($page | length)) < ($t | length)) as $more
      | .[$a] = {refs: {pageInfo: {hasNextPage: $more, endCursor: ($start + ($page | length) | tostring)},
          nodes: [$page[] | {name: .}]}}' <<<"${data}")
  else
    data=$(jq -c --arg a "${a}" '.[$a] = null' <<<"${data}")
    fail "[\"${a}\"]" "Could not resolve to a Repository with the name '${repo}'."
  fi
done
if [[ ${query} == *'object(expression: $expr)'* ]]; then
  data=$(jq -c '.repository = {object: null}' <<<"${data}")
fi
jq -cn --argjson d "${data}" --argjson e "${errors}" '{data: $d} + (if ($e | length) > 0 then {errors: $e} else {} end)'
if [[ ${errors} != '[]' ]]; then
  jq -r '"gh: " + .[0].message' <<<"${errors}" >&2
  exit 1
fi
"##;

    /// 偽の curl (WSL と runner が同じものを打つ)。FAKE_DIR/head/<URL の / : を _ にしたもの>.{txt,rc,err} から答える (無ければ 200 と
    /// 30 日ほど前の Last-Modified)
    const FAKE_CURL: &str = r#"printf 'curl %s\n' "$*" >>"${FAKE_LOG}"
url=${*: -1}
key=$(printf '%s' "${url}" | tr '/:' '__')
f="${FAKE_DIR}/head/${key}"
rc=0
[[ ! -e ${f}.rc ]] || rc=$(<"${f}.rc")
[[ ! -e ${f}.err ]] || cat "${f}.err" >&2
if [[ -e ${f}.txt ]]; then
  cat "${f}.txt"
elif [[ ${rc} == 0 ]]; then
  printf 'HTTP/2 200\r\nlast-modified: %s\r\n\r\n' "${FAKE_OLD}"
fi
exit "${rc}"
"#;

    fn key(s: &str, chars: &[char]) -> String {
        s.chars()
            .map(|c| if chars.contains(&c) { '_' } else { c })
            .collect()
    }

    /// 出てからの日数 (WSL の --json の age) の数え方 (猶予以上か)
    fn bucket(age: &Value) -> Age {
        match age.as_i64() {
            None => Age::Unknown,
            Some(n) if n >= GRACE_DAYS as i64 => Age::Ripe,
            Some(_) => Age::Young,
        }
    }

    /// WSL の --json の 1 行の newer を、版・見送った理由・見送っていない版の出てからの日数にする
    fn wsl_newer(v: &Value) -> Vec<(String, Option<String>, Option<Age>)> {
        v["newer"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| {
                let skipped = n["skipped"].as_str().map(str::to_string);
                let age = skipped.is_none().then(|| bucket(&n["age"]));
                (n["version"].as_str().unwrap().to_string(), skipped, age)
            })
            .collect()
    }

    /// runner の newer を同じ形にする
    fn runner_newer(f: &Found) -> Vec<(String, Option<String>, Option<Age>)> {
        f.newer
            .iter()
            .map(|n| {
                (
                    n.version.clone(),
                    n.skipped.clone(),
                    n.skipped.is_none().then_some(n.age),
                )
            })
            .collect()
    }

    /// runner が知らせる版 (見送っていない、猶予がたった版) のいちばん新しいもの
    fn ripe_last(f: &Found) -> Option<String> {
        f.newer
            .iter()
            .filter(|n| n.skipped.is_none() && n.age == Age::Ripe)
            .map(|n| n.version.clone())
            .next_back()
    }

    /// WSL と runner を同じ作り物の GitHub (`Net`。WSL の偽の gh には REST の形の答えのファイルに置き、runner には GraphQL の答えに直す)
    /// と同じ repo のファイルで流す組
    struct Pw {
        _t: TempDir,
        root: PathBuf,
        sys_bin: PathBuf,
        fake_bin: PathBuf,
        repo: PathBuf,
        /// check-*.sh を流す HOME
        wsl_home: PathBuf,
        /// Windows のホーム (runner の %USERPROFILE%)
        win_home: PathBuf,
    }

    impl Pw {
        /// 作り物の repo に 3 つの script を写す
        fn new() -> Option<Pw> {
            if !bash::available() {
                return None;
            }
            let t = TempDir::new("pin-updates-parity");
            let root = std::fs::canonicalize(t.path()).unwrap();
            let sys_bin = root.join("sys-bin");
            let fake_bin = root.join("fake-bin");
            std::fs::create_dir_all(&sys_bin).unwrap();
            std::fs::create_dir_all(&fake_bin).unwrap();
            let path = std::env::var_os("PATH").unwrap_or_default();
            for c in [
                "bash", "env", "jq", "grep", "sed", "sort", "tr", "cat", "head", "tail", "mktemp",
                "rm", "cp", "dirname", "basename", "timeout", "date", "mkdir", "sleep",
            ] {
                let found = std::env::split_paths(&path)
                    .filter(|d| !d.starts_with("/mnt"))
                    .map(|d| d.join(c))
                    .find(|p| p.is_file())
                    .unwrap_or_else(|| panic!("{c} が無い"));
                std::os::unix::fs::symlink(found, sys_bin.join(c)).unwrap();
            }
            for (name, body) in [("gh", FAKE_GH), ("curl", FAKE_CURL)] {
                let f = fake_bin.join(name);
                std::fs::write(&f, format!("#!{}\n{body}", sys_bin.join("bash").display()))
                    .unwrap();
                std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            let repo = root.join("repo");
            write_repo(&repo);
            let scripts = repo.join("nix").join("scripts");
            std::fs::create_dir_all(&scripts).unwrap();
            for s in [
                "check-winget-version.sh",
                "check-herdr-app-version.sh",
                "check-codex-version.sh",
                "check-claude-code-version.sh",
                "windows-pin-updates.sh",
            ] {
                std::fs::copy(
                    bash::repo_file(&format!("nix/scripts/{s}")),
                    scripts.join(s),
                )
                .unwrap();
            }
            for d in ["fx/api", "fx/head", "wsl-home", "win-home", "tmp"] {
                std::fs::create_dir_all(root.join(d)).unwrap();
            }
            Some(Pw {
                wsl_home: root.join("wsl-home"),
                win_home: root.join("win-home"),
                _t: t,
                root,
                sys_bin,
                fake_bin,
                repo,
            })
        }

        fn fx(&self) -> PathBuf {
            self.root.join("fx")
        }

        /// repo のファイルを書く (親のディレクトリも作る)
        fn write(&self, rel: &str, text: impl AsRef<[u8]>) {
            let f = crate::context::join_segments(&self.repo, rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }

        /// gh api の答え (`ep` は gh に渡す endpoint)
        fn api(&self, ep: &str, json: &str) {
            let base = self
                .fx()
                .join("api")
                .join(key(ep, &['/', '?', '=', '&', ':']));
            std::fs::write(format!("{}.json", base.display()), json).unwrap();
        }

        /// curl の答え (`txt` は応答の頭。空なら書かない)
        fn head(&self, url: &str, txt: &str, rc: i32, err: &str) {
            let base = self.fx().join("head").join(key(url, &['/', ':']));
            let file = |ext: &str| PathBuf::from(format!("{}.{ext}", base.display()));
            if !txt.is_empty() {
                std::fs::write(file("txt"), txt).unwrap();
            }
            if rc != 0 {
                std::fs::write(file("rc"), rc.to_string()).unwrap();
            }
            if !err.is_empty() {
                std::fs::write(file("err"), err).unwrap();
            }
        }

        /// 200 と `published` の Last-Modified の答え (`redirect` なら前に 302)
        fn head_at(&self, url: &str, published: i64, redirect: bool) {
            let lead = if redirect {
                "HTTP/1.1 302 Found\r\nlocation: x\r\n\r\n"
            } else {
                ""
            };
            self.head(
                url,
                &format!(
                    "{lead}HTTP/2 200\r\nlast-modified: {}\r\n\r\n",
                    http_date_of(published)
                ),
                0,
                "",
            );
        }

        /// 打った curl (WSL の側か runner の側)
        fn curls(&self, side: &str) -> Vec<String> {
            std::fs::read_to_string(self.root.join(format!("{side}.log")))
                .unwrap_or_default()
                .lines()
                .filter(|l| l.starts_with("curl "))
                .map(str::to_string)
                .collect()
        }

        fn reset_logs(&self) {
            for side in ["wsl", "rn"] {
                let _ = std::fs::remove_file(self.root.join(format!("{side}.log")));
            }
        }

        /// 作り物の GitHub を、WSL の偽の gh が読む REST の形の答えのファイルにする (前の答えは消す。偽の gh が GraphQL の答えに組む):
        /// manifest のディレクトリの一覧、版のディレクトリを足した commit (載った時刻)、release の一覧 (30 件と 100 件)、tag
        fn serve(&self, net: &Net) {
            let api = self.fx().join("api");
            let _ = std::fs::remove_dir_all(&api);
            std::fs::create_dir_all(&api).unwrap();
            for (dir, es) in &net.winget {
                let items: Vec<Value> = es
                    .iter()
                    .map(|e| json!({"name": e.name, "path": format!("{dir}/{}", e.name), "type": if e.dir { "dir" } else { "file" }}))
                    .collect();
                self.api(
                    &format!("{CONTENTS}{dir}"),
                    &Value::Array(items).to_string(),
                );
                for e in es.iter().filter(|e| e.dir) {
                    self.api(
                        &format!(
                            "repos/microsoft/winget-pkgs/commits?path={dir}/{}&per_page=100",
                            e.name
                        ),
                        &json!([{"commit": {"committer": {"date": iso_utc(e.added)}}}]).to_string(),
                    );
                }
            }
            for (repo, rels) in &net.releases {
                for n in [30, 100] {
                    let items: Vec<Value> = rels
                        .iter()
                        .take(n)
                        .map(|r| {
                            json!({
                                "tag_name": r.tag,
                                "published_at": r.published.map(iso_utc),
                                "draft": r.draft,
                                "prerelease": false,
                                "html_url": format!("https://github.com/{repo}/releases/tag/{}", r.tag),
                                "assets": r.assets.iter().map(|a| json!({"name": a})).collect::<Vec<_>>(),
                            })
                        })
                        .collect();
                    self.api(
                        &format!("repos/{repo}/releases?per_page={n}"),
                        &Value::Array(items).to_string(),
                    );
                }
            }
            for (repo, tags) in &net.tags {
                let items: Vec<Value> = tags.iter().map(|t| json!({"name": t})).collect();
                self.api(
                    &format!("repos/{repo}/tags?per_page=100"),
                    &Value::Array(items).to_string(),
                );
            }
        }

        /// WSL の check の口を流す (終了コードと、stdout の行と stderr の行。打った gh と curl は wsl.log に足す)
        fn wsl(&self, script: &str, args: &[&str]) -> (i32, Vec<String>, Vec<String>) {
            self.wsl_logged(script, args, "wsl")
        }

        /// WSL の script を流す (打った gh と curl は `<log>.log` に足す)
        fn wsl_logged(
            &self,
            script: &str,
            args: &[&str],
            log: &str,
        ) -> (i32, Vec<String>, Vec<String>) {
            let path = format!("{}:{}", self.fake_bin.display(), self.sys_bin.display());
            let o = Command::new(self.sys_bin.join("bash"))
                .arg(self.repo.join("nix/scripts").join(script))
                .args(args)
                .env_clear()
                .env("HOME", &self.wsl_home)
                .env("PATH", path)
                .env("FAKE_DIR", self.fx())
                .env("FAKE_LOG", self.root.join(format!("{log}.log")))
                .env("FAKE_OLD", http_date_of(ago(30)))
                .env("TMPDIR", self.root.join("tmp"))
                .env("LC_ALL", "C.UTF-8")
                .stdin(Stdio::null())
                .output()
                .unwrap();
            let lines = |b: &[u8]| -> Vec<String> {
                String::from_utf8_lossy(b)
                    .lines()
                    .map(str::to_string)
                    .collect()
            };
            (
                o.status.code().unwrap_or(-1),
                lines(&o.stdout),
                lines(&o.stderr),
            )
        }

        /// 依存の更新の skill の口 (`windows-pin-updates.sh --candidates --json --grace 7 <名前>…`) の、名前ごとの (猶予 7 日の上げ先、
        /// error が有るか)
        fn candidates(&self, names: &[&str]) -> Vec<(Value, bool)> {
            let mut args = vec!["--candidates", "--json", "--grace", "7"];
            args.extend_from_slice(names);
            // 打った curl を、check の口の突き合わせ (wsl.log) に混ぜない
            let (rc, stdout, stderr) =
                self.wsl_logged("windows-pin-updates.sh", &args, "candidates");
            assert!(rc == 0 || rc == 2, "{rc}: {stderr:?}");
            let v: Value = serde_json::from_str(&stdout.join("\n")).unwrap();
            v["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| (i["targets"]["7"].clone(), !i["error"].is_null()))
                .collect()
        }

        /// runner の `check_all` を、`net` の GraphQL の答えと偽の curl で流す (境目は今から 7 日前)
        fn runner(&self, net: &Net, names: &[&'static str]) -> Vec<Result<Found, Trouble>> {
            let sys = ParitySys {
                net: net.clone(),
                envs: vec![
                    ("PATH".into(), self.sys_bin.display().to_string()),
                    ("FAKE_DIR".into(), self.fx().display().to_string()),
                    (
                        "FAKE_LOG".into(),
                        self.root.join("rn.log").display().to_string(),
                    ),
                    ("FAKE_OLD".into(), http_date_of(ago(30))),
                    ("LC_ALL".into(), "C.UTF-8".into()),
                ],
            };
            let mut out = Vec::new();
            let ctx = Ctx {
                repo: self.repo.clone(),
                roots: Roots::from_home(&self.win_home),
                state_dir: self.root.join("state"),
                host: parse("", Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
                sys: &sys,
                out: &mut out,
            };
            let r = check_all(
                &ctx,
                Path::new(GH),
                Some(&self.fake_bin.join("curl")),
                names,
                now() - GRACE,
            );
            assert!(!self.root.join("state").exists());
            r.into_iter().map(|(_, r)| r).collect()
        }

        /// winget の 1 つの名前を両方で流して比べる (WSL は --json --dates)
        fn same_winget(&self, net: &Net, name: &'static str) {
            self.serve(net);
            let (rc, stdout, stderr) =
                self.wsl("check-winget-version.sh", &["--json", "--dates", name]);
            let (target, error) = self.candidates(&[name]).remove(0);
            match self.runner(net, &[name]).remove(0) {
                Ok(f) => {
                    assert_eq!(rc, 0, "{name}: {stderr:?}");
                    let v: Value = serde_json::from_str(&stdout.join("\n")).unwrap();
                    assert_eq!(v["title"], json!(f.title), "{name}");
                    assert_eq!(v["pinned"], json!(f.pinned), "{name}");
                    assert_eq!(v["datesProblem"], Value::Null, "{name}");
                    assert_eq!(wsl_newer(&v), runner_newer(&f), "{name}");
                    // 依存の更新の skill の猶予 7 日の上げ先は、runner が知らせる版のいちばん新しいもの
                    assert!(!error, "{name}");
                    assert_eq!(target, json!(ripe_last(&f)), "{name}");
                }
                Err(trouble) => {
                    assert_eq!(rc, 2, "{name}: {stdout:?}");
                    assert_eq!(stderr, trouble, "{name}");
                    assert!(error, "{name}");
                }
            }
        }

        /// codex を両方で流して比べる (WSL は check-codex-version.sh --json)。確かめられなかったときは stderr の行が runner のわけと同じ
        fn same_codex(&self, net: &Net) {
            self.same_pinned(net, CODEX, "check-codex-version.sh");
        }

        /// claude-code を両方で流して比べる (WSL は check-claude-code-version.sh --json)
        fn same_claude_code(&self, net: &Net) {
            self.same_pinned(net, CLAUDE_CODE, "check-claude-code-version.sh");
        }

        /// GitHub の release から入れるもの (codex・claude-code) を両方で流して比べる。確かめられなかったときは stderr の行が runner のわけと同じ
        fn same_pinned(&self, net: &Net, name: &'static str, script: &str) {
            self.serve(net);
            let (rc, stdout, stderr) = self.wsl(script, &["--json"]);
            let (target, error) = self.candidates(&[name]).remove(0);
            match self.runner(net, &[name]).remove(0) {
                Ok(f) => {
                    assert_eq!(rc, 0, "{stderr:?}");
                    assert_eq!(stdout.len(), 1, "{stdout:?}");
                    let v: Value = serde_json::from_str(&stdout[0]).unwrap();
                    assert_eq!(v["title"], json!(f.title));
                    assert_eq!(v["pinned"], json!(f.pinned));
                    assert_eq!(v["datesProblem"], Value::Null);
                    assert_eq!(wsl_newer(&v), runner_newer(&f));
                    // 依存の更新の skill の猶予 7 日の上げ先は、runner が知らせる版のいちばん新しいもの
                    assert!(!error);
                    assert_eq!(target, json!(ripe_last(&f)));
                }
                Err(trouble) => {
                    assert_eq!(rc, 2, "{stdout:?}");
                    assert!(stdout.is_empty(), "{stdout:?}");
                    assert_eq!(stderr, trouble);
                    assert!(error);
                }
            }
        }

        /// herdr-app・herdr-core を両方で流して比べる。部品の出た日を確かめられなかったら、WSL の datesProblem が runner のわけの頭
        fn same_herdr(&self, net: &Net) {
            self.serve(net);
            self.reset_logs();
            let (rc, stdout, stderr) = self.wsl("check-herdr-app-version.sh", &["--json"]);
            let found = self.runner(net, &["herdr-app", "herdr-core"]);
            for ((target, error), f) in self
                .candidates(&["herdr-app", "herdr-core"])
                .iter()
                .zip(&found)
            {
                match f {
                    Ok(f) => {
                        assert!(!error);
                        assert_eq!(*target, json!(ripe_last(f)));
                    }
                    Err(_) => assert!(*error),
                }
            }
            if let Err(trouble) = &found[0]
                && found[1].as_ref().err() == Some(trouble)
                && rc == 2
            {
                // releases.json と見送りの一覧の誤りは、2 つとも同じ行
                assert_eq!(&stderr, trouble);
                return;
            }
            assert_eq!(rc, 0, "{stderr:?}");
            assert_eq!(stdout.len(), 2, "{stdout:?}");
            let mut dated = true;
            for (line, f) in stdout.iter().zip(&found) {
                let v: Value = serde_json::from_str(line).unwrap();
                match f {
                    Ok(f) => {
                        assert_eq!(v["title"], json!(f.title));
                        assert_eq!(v["pinned"], json!(f.pinned));
                        assert_eq!(v["datesProblem"], Value::Null, "{line}");
                        assert_eq!(wsl_newer(&v), runner_newer(f), "{line}");
                    }
                    Err(trouble) => {
                        dated = false;
                        let problem = v["datesProblem"]
                            .as_str()
                            .unwrap_or_else(|| panic!("{line}"));
                        assert_eq!(
                            trouble[0],
                            format!("!! 出た日を確かめられなかった: {problem}"),
                            "{line}"
                        );
                    }
                }
            }
            // 出た日を確かめられなかった部品は、runner がそこで HEAD を打つのをやめる (WSL は残りも打つ) ので、打った curl は揃ったときだけ比べる
            if dated {
                assert_eq!(self.curls("wsl"), self.curls("rn"), "打った curl");
            }
        }
    }

    /// runner の側の口: GraphQL は作り物の GitHub が答え、curl は偽の curl を本物の口で打つ (要るコマンドだけを並べた PATH で)
    struct ParitySys {
        net: Net,
        envs: Vec<(String, String)>,
    }

    impl Sys for ParitySys {
        fn run(&self, spec: &CommandSpec, on_line: &mut dyn FnMut(&str)) -> RunResult {
            let a = spec.args_lossy();
            if a.len() == 4 && a[0] == "api" && a[1] == "graphql" {
                let ans = self.net.graphql(&a[3]["query=".len()..]);
                let mut output = Vec::new();
                for l in &ans.out {
                    on_line(l);
                    output.push(l.clone());
                }
                for e in &ans.err {
                    on_line(e);
                    if !spec.stdout_only {
                        output.push(e.clone());
                    }
                }
                return RunResult {
                    exit: ans.exit,
                    output,
                };
            }
            let mut s = spec.clone().env_remove("GH_TOKEN");
            for (k, v) in &self.envs {
                s = s.env(k, v);
            }
            RealSys.run(&s, on_line)
        }

        fn which(&self, _name: &str) -> Option<PathBuf> {
            None
        }

        fn env(&self, _name: &str) -> Option<String> {
            None
        }
    }

    /// 作り物の GitHub (どの名前も固定した版だけが 30 日前に出た)
    fn base_net() -> Net {
        World::new().net
    }

    /// winget の口: 新しい版と出てからの日数 (winget-pkgs に載った日・release の鍵と早い方の日・合う release の無い版)・見送り・版の並び・
    /// Preview・ファイル・パッケージやディレクトリが無い・ps1 と見送りの一覧の誤り
    #[test]
    fn winget_matches_check_winget_version() {
        let Some(p) = Pw::new() else { return };
        let mut w = World::new();
        for s in SPECS {
            p.same_winget(&w.net, s.name);
        }
        // winget-pkgs に載った日で数える名前
        w.add("ntn", "0.23.29", 10);
        w.add("ntn", "0.23.30", 2);
        w.add("ntn", "0.23.31", 8);
        w.add("ntn", "0.23.32", 0);
        w.set_entries(
            "tailscale",
            entries(&["1.104.5", "0.98.0.0", "1.104.6.1", "file:x.yaml"]),
        );
        w.add("tailscale", "1.104.10", 3);
        w.set_entries(
            "pwsh",
            entries(&["7.6.9.0", "7.6.10.0", "7.7.0.0", "Preview", "7.7.1.0"]),
        );
        w.add("pwsh", "7.6.11.0", 9);
        w.add("pwsh", "7.6.12.0", 1);
        // WSL が境目 (90 日前) の木にあった版として全部をたどり直す版と、境目より後だけをたどる版
        w.add("starship", "1.28.0", 120);
        w.add("starship", "1.29.0", 3);
        // release で数える名前 (git・openssh・gh): GitHub だけの版・合う release の無い版・同じ鍵の 2 つの release・asset の無い release・draft
        w.add("git", "2.56.0.5", 10);
        w.add("git", "2.56.1", 2);
        w.net
            .winget
            .get_mut(&manifest_dir(id_of("git")))
            .unwrap()
            .push(dir_ago("2.56.1.1", 9));
        w.net
            .releases
            .get_mut("git-for-windows/git")
            .unwrap()
            .insert(
                0,
                Rel {
                    tag: "v2.57.0-rc0.windows.1".into(),
                    published: Some(ago(1)),
                    draft: false,
                    assets: Vec::new(),
                },
            );
        w.add("openssh", "10.2.0.0", 3);
        w.add("openssh", "10.3.0.0", 20);
        let ssh = w.net.releases.get_mut("PowerShell/Win32-OpenSSH").unwrap();
        // 同じ MSI の版の、後に出た release (早い方の日で数える)
        ssh.insert(0, rel_of("openssh", "10.3.0.0", ago(1)));
        ssh.insert(
            0,
            Rel {
                tag: "v10.4.0.0p1-Preview".into(),
                published: Some(ago(15)),
                draft: false,
                assets: vec!["OpenSSH-Win64.zip".into()],
            },
        );
        w.net
            .winget
            .get_mut(&manifest_dir(id_of("openssh")))
            .unwrap()
            .push(dir_ago("10.4.0.0", 15));
        w.add("gh", "2.104.0", 30);
        w.add("gh", "2.105.0", 4);
        w.write(
            "win/bootstrap/skipped-versions/git.txt",
            "\u{3000}\n\u{3000}# 全角の空白の後ろの注釈\n\u{2003}\u{205f}\t\n2.56.0.5 速すぎた\n",
        );
        // Install-Bootstrap.ps1 の行頭と = の前後の Unicode の空白 (C.UTF-8 の [[:space:]])
        let boot_text =
            std::fs::read_to_string(w.t.path().join("repo/win/bootstrap/Install-Bootstrap.ps1"))
                .unwrap()
                .replace(
                    "    [string]$RustupVersion = '1.29.3',",
                    "\u{3000}[string]$RustupVersion\u{2003}=\u{3000}'1.29.3',",
                )
                .replace(
                    "    $rustupPackageId = 'Rustlang.Rustup'",
                    "\u{1680}$rustupPackageId = 'Rustlang.Rustup'",
                );
        w.write("win/bootstrap/Install-Bootstrap.ps1", &boot_text);
        w.add("google-japanese-input", "3.35.6301.0", 12);
        // テストの repo は World の repo なので、Pw の repo にも写す
        for rel in [
            "win/bootstrap/skipped-versions/git.txt",
            "win/bootstrap/Install-Bootstrap.ps1",
        ] {
            p.write(
                rel,
                std::fs::read(w.t.path().join("repo").join(rel)).unwrap(),
            );
        }
        for s in SPECS {
            p.same_winget(&w.net, s.name);
        }
        // パッケージが無い・版のディレクトリが無い (ファイルだけ・Preview だけ)
        w.net.winget.remove(&manifest_dir(id_of("ntn")));
        w.set_entries("rustup", entries(&["file:x.yaml"]));
        w.set_entries("pwsh", entries(&["Preview"]));
        for n in ["ntn", "rustup", "pwsh"] {
            p.same_winget(&w.net, n);
        }
        // pins.json・Install-Bootstrap.ps1 と見送りの一覧の誤り
        p.write(
            "win/pins.json",
            pins_json_text(&[
                ("ntn", json!({"kind": "winget", "package_id": "Notion.ntn"})),
                ("ghq", json!({"kind": "winget", "version": "1.12.0"})),
                (
                    "tailscale",
                    json!({"kind": "winget", "package_id": "Tailscale.Tailscale", "version": "1.104.5.0"}),
                ),
            ]),
        );
        p.write("win/bootstrap/skipped-versions/gh.txt", "# x\n2.104.0\n");
        p.write(
            "win/bootstrap/skipped-versions/rustup.txt",
            "v1.29.4 速い\n",
        );
        for n in ["ntn", "ghq", "gh", "rustup", "tailscale"] {
            p.same_winget(&w.net, n);
        }
        std::fs::remove_file(p.repo.join("win/pins.json")).unwrap();
        std::fs::remove_file(p.repo.join("win/bootstrap/Install-Bootstrap.ps1")).unwrap();
        for n in ["openssh", "git"] {
            p.same_winget(&w.net, n);
        }
    }

    /// codex の口: 新しい版 (sort -V の並び)・alpha などの後ろの付いた tag・頭の違う tag・draft・出た時刻の無い release・同じ版の早い方の日・
    /// 猶予の境目・見送り (BOM・CRLF・注釈・同じ版は初めの行)・releases.json と見送りの一覧の誤り・release の一覧の別名の失敗
    #[test]
    fn codex_matches_check_codex_version() {
        let Some(p) = Pw::new() else { return };
        let mut net = base_net();
        p.same_codex(&net);
        let rel = |tag: &str, days: Option<i64>, draft: bool| Rel {
            tag: tag.to_string(),
            published: days.map(ago),
            draft,
            assets: Vec::new(),
        };
        let rels = net.releases.get_mut(codex::REPO).unwrap();
        for r in [
            rel("rust-v0.170.5", Some(20), false),
            rel("rust-v0.170.10", Some(12), false),
            rel("rust-v0.171.0", Some(9), false),
            rel("rust-v0.172.0-alpha.1", Some(8), false),
            rel("v0.173.0", Some(8), false),
            rel("rust-v0.174.0", None, true),
            rel("rust-v0.175.0", None, false),
            rel("rust-v0.170.20", Some(7), false),
            rel("rust-v0.171.1", Some(6), false),
            rel("rust-v0.170.5", Some(2), false),
            rel("rust-v0.172.0", Some(1), false),
        ] {
            rels.insert(0, r);
        }
        p.same_codex(&net);
        p.write(
            codex::SKIPPED_REL,
            "\u{feff}# 注釈\r\n\r\n0.171.0 試したら sandbox が動かなかった\r\n0.171.0 二つ目\r\n0.169.0 前に見送った\r\n",
        );
        p.same_codex(&net);
        // release の一覧が読めない
        let mut gone = net.clone();
        gone.releases.remove(codex::REPO);
        p.same_codex(&gone);
        // 見送りの一覧と releases.json の誤り
        p.write(codex::SKIPPED_REL, "0.171 速すぎた\n");
        p.same_codex(&net);
        p.write(codex::SKIPPED_REL, "");
        p.write(
            codex::RELEASES_REL,
            r#"{"version":"0.170","sha256":{"x86_64-pc-windows-msvc":"ABC","zz-new":"x"}}"#,
        );
        p.same_codex(&net);
        p.write(codex::RELEASES_REL, "not json");
        p.same_codex(&net);
    }

    /// claude-code の口: 新しい版 (sort -V の並び)・後ろの付いた tag・頭の違う tag・draft・出た時刻の無い release・同じ版の早い方の日・
    /// 猶予の境目・見送り (BOM・CRLF・注釈・同じ版は初めの行)・releases.json と見送りの一覧の誤り・release の一覧の別名の失敗
    #[test]
    fn claude_code_matches_check_claude_code_version() {
        let Some(p) = Pw::new() else { return };
        let mut net = base_net();
        p.same_claude_code(&net);
        let rel = |tag: &str, days: Option<i64>, draft: bool| Rel {
            tag: tag.to_string(),
            published: days.map(ago),
            draft,
            assets: Vec::new(),
        };
        let rels = net.releases.get_mut(claude_code::REPO).unwrap();
        for r in [
            rel("v2.1.319", Some(20), false),
            rel("v2.1.330", Some(12), false),
            rel("v2.1.321", Some(9), false),
            rel("v2.1.322-beta", Some(8), false),
            rel("2.1.323", Some(8), false),
            rel("v2.1.324", None, true),
            rel("v2.1.325", None, false),
            rel("v2.1.340", Some(7), false),
            rel("v2.1.331", Some(6), false),
            rel("v2.1.319", Some(2), false),
            rel("v2.2.0", Some(1), false),
        ] {
            rels.insert(0, r);
        }
        p.same_claude_code(&net);
        p.write(
            claude_code::SKIPPED_REL,
            "\u{feff}# 注釈\r\n\r\n2.1.321 試したら PowerShell tool が動かなかった\r\n2.1.321 二つ目\r\n2.1.300 前に見送った\r\n",
        );
        p.same_claude_code(&net);
        // release の一覧が読めない
        let mut gone = net.clone();
        gone.releases.remove(claude_code::REPO);
        p.same_claude_code(&gone);
        // 見送りの一覧と releases.json の誤り
        p.write(claude_code::SKIPPED_REL, "2.1 速すぎた\n");
        p.same_claude_code(&net);
        p.write(claude_code::SKIPPED_REL, "");
        p.write(
            claude_code::RELEASES_REL,
            r#"{"version":"2.1","sha256":{"win32-x64":"ABC","zz-new":"x"}}"#,
        );
        p.same_claude_code(&net);
        p.write(claude_code::RELEASES_REL, "not json");
        p.same_claude_code(&net);
    }

    /// herdr-app・herdr-core の口: 新しい版・見送り (HEAD を打たない)・404 (redirect の先も)・Last-Modified (redirect の先も) の日数・出た日を
    /// 確かめられない・releases.json と見送りの一覧の誤り
    #[test]
    fn herdr_matches_check_herdr_app_version() {
        let Some(p) = Pw::new() else { return };
        let mut net = base_net();
        p.same_herdr(&net);
        net.tags.insert(
            "herdrdev/herdr-app".into(),
            [
                "v0.1.15",
                "v0.1.9",
                "preview-20261101-abc",
                "v0.1.16",
                "v0.1.17",
                "v0.1.18",
                "v0.1.20",
                "0.1.19",
                "v0.1.21-rc1",
                "v0.1.22",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        );
        net.tags.insert(
            "herdrdev/herdr-core".into(),
            ["v0.1.21", "v0.1.22", "v0.1.23", "v0.1.24"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        );
        p.head(&artifact_url("app", "0.1.16"), "HTTP/2 404\r\n\r\n", 0, "");
        p.head(
            &artifact_url("app", "0.1.17"),
            "HTTP/1.1 302 Found\r\nlocation: x\r\n\r\nHTTP/2 404\r\n\r\n",
            0,
            "",
        );
        p.head_at(&artifact_url("app", "0.1.18"), ago(2), false);
        p.head_at(&artifact_url("app", "0.1.22"), ago(9), true);
        p.head_at(&artifact_url("core", "0.1.22"), ago(12), false);
        p.write(
            herdr::SKIPPED_REL,
            "# 見送った版\n\u{3000}\n\u{2028}# 注釈\napp 0.1.20 窓が開かなかった\ncore 0.1.23 一つ目\ncore 0.1.23 後の理由\n",
        );
        p.same_herdr(&net);
        // 出た日を確かめられない (5xx・つながらない・Last-Modified が無い)
        p.head(&artifact_url("core", "0.1.24"), "HTTP/2 500\r\n\r\n", 0, "");
        p.same_herdr(&net);
        p.head(
            &artifact_url("core", "0.1.24"),
            "",
            6,
            "curl: (6) Could not resolve host: releases.herdr.dev\n",
        );
        p.same_herdr(&net);
        p.head(&artifact_url("app", "0.1.18"), "HTTP/2 200\r\n\r\n", 0, "");
        p.same_herdr(&net);
        // releases.json と見送りの一覧の誤り
        p.write(herdr::SKIPPED_REL, "app 0.1.16\n");
        p.same_herdr(&net);
        p.write(herdr::SKIPPED_REL, "both 0.1.16 x\n");
        p.same_herdr(&net);
        std::fs::remove_file(p.repo.join(herdr::SKIPPED_REL)).unwrap();
        // sha256 の誤りは 1 つだけにする (2 つ以上の並びは bash の連想配列の鍵の順で、bash の版によって変わりうる。並びは単体の試験で見る)
        p.write(
            herdr::RELEASES_REL,
            json!({"app": {"version": "0.1", "sha256": {"windows-x86_64": "x"}},
                   "core": {"version": "0.1.21", "generation": 0,
                            "sha256": {"linux-aarch64": "b".repeat(64), "linux-x86_64": "c".repeat(64), "windows-x86_64": "d".repeat(64)}}})
            .to_string(),
        );
        p.same_herdr(&net);
        p.write(herdr::RELEASES_REL, "[1]");
        p.same_herdr(&net);
        p.write(
            herdr::RELEASES_REL,
            releases_json("0.1.15", "0.1.21", "\"2\""),
        );
        p.same_herdr(&net);
    }

    /// HTTP の日時の読み方は、WSL の `date -d` と同じ時刻になる (偽の curl が書く Last-Modified の形)
    #[test]
    fn http_date_matches_date_d() {
        if !bash::available() {
            return;
        }
        for t in [0, 951_782_400, 1_794_452_645, now(), ago(7)] {
            let s = http_date_of(t);
            let o = Command::new("date")
                .arg("-d")
                .arg(&s)
                .arg("+%s")
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .output()
                .unwrap();
            let want: i64 = String::from_utf8(o.stdout).unwrap().trim().parse().unwrap();
            assert_eq!(http_date(&s), Some(want), "{s}");
        }
    }

    /// is_space は、C.UTF-8 の bash の `[[:space:]]` (正規表現と glob) と同じ字を空白と読む (Unicode の空白とその近くの字で比べる)
    #[test]
    fn is_space_matches_bash_space_class() {
        if !bash::available() {
            return;
        }
        let mut cands: Vec<u32> = (1..=0x20).collect();
        cands.extend([
            0x7f, 0x85, 0xa0, 0x1680, 0x180e, 0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005,
            0x2006, 0x2007, 0x2008, 0x2009, 0x200a, 0x200b, 0x200c, 0x200d, 0x2028, 0x2029, 0x202f,
            0x205f, 0x2060, 0x3000, 0x3001, 0xfeff,
        ]);
        let script = r#"for cp in "$@"; do printf -v c "\\U$(printf '%08x' "$cp")"; r=0; g=0; [[ $c =~ ^[[:space:]]$ ]] && r=1; case $c in [[:space:]]) g=1 ;; esac; echo "$cp $r $g"; done"#;
        let o = Command::new("bash")
            .arg("-c")
            .arg(script)
            .arg("bash")
            .args(cands.iter().map(|c| c.to_string()))
            .env("LC_ALL", "C.UTF-8")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let out = String::from_utf8(o.stdout).unwrap();
        assert_eq!(out.lines().count(), cands.len(), "{out}");
        for l in out.lines() {
            let f: Vec<&str> = l.split(' ').collect();
            let c = char::from_u32(f[0].parse().unwrap()).unwrap();
            assert_eq!(f[1], f[2], "正規表現と glob が違う: U+{:04X}", c as u32);
            assert_eq!(is_space(c), f[1] == "1", "U+{:04X}", c as u32);
        }
    }

    /// 版の比べ方は sort -V (C の locale) と同じ。比べるのは、WSL と runner が並べる形 (版の形の正規表現を通った、数と `.` だけの字。頭の 0 も
    /// 欄の数の違いも) だけ。`.` で始まる名前・英字や `~` の拡張子の扱いは coreutils の版で違う (CI の ubuntu の sort と nix の sort でも違う) ので
    /// 比べない
    #[test]
    fn version_cmp_matches_sort_v() {
        if !bash::available() {
            return;
        }
        let mut items: Vec<String> = Vec::new();
        let parts = [
            "0", "1", "2", "9", "10", "010", "00", "09", "100", "19", "2026", "0001",
        ];
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..3000 {
            let n = 1 + (next() % 5) as usize;
            let s: Vec<&str> = (0..n)
                .map(|_| parts[(next() % parts.len() as u64) as usize])
                .collect();
            items.push(s.join("."));
        }
        for v in [
            "1.104.6",
            "1.104.6.0",
            "0.9.5",
            "0.10.0",
            "2.56.0.4",
            "2.56.1",
            "1.01",
            "1.1",
            "01.1",
        ] {
            items.push(v.to_string());
        }
        items.sort();
        items.dedup();
        let mut child = Command::new("sort")
            .arg("-V")
            .env("LC_ALL", "C")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        {
            use std::io::Write;
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(items.join("\n").as_bytes()).unwrap();
            stdin.write_all(b"\n").unwrap();
        }
        let out = child.wait_with_output().unwrap();
        let sorted: Vec<String> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        let mut mine = items.clone();
        mine.sort_by(|a, b| version_cmp(a, b));
        assert_eq!(sorted, mine);
    }
}
