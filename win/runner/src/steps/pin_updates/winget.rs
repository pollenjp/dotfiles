//! winget で入れるもの (openssh・google-japanese-input・ntn・tailscale・ghq・fzf・starship・mise・agy・thorium・orca・glab・aws-cli と、bootstrap の
//! git・gh・pwsh・vs-buildtools・rustup) の、固定した版より新しい版。WSL の `nix/scripts/check-winget-version.sh --json` の読み方を写した:
//! bootstrap の 5 つは `win/bootstrap/Install-Bootstrap.ps1`、それ以外は `win/pins.json` から固定した版とパッケージ ID を、見送りの一覧から
//! 見送った版を読み (`read_local`)、winget-pkgs の manifest のディレクトリの中の版のうち固定した版より新しいものを、古い順に出す (`newer`)。
//! ディレクトリの一覧と出た日は、呼ぶ側が GitHub の GraphQL でまとめて引いて渡す (`github.rs`)。
//! 確かめられなければ、WSL の口が stderr に出す行を返す (文も同じ)。

use super::{
    Age, Found, Newer, Trouble, cannot_check, is_space, newer_than, read_lines, read_version_skips,
    version_cmp, version_form,
};
use crate::context::Ctx;
use crate::pins::{PINS_REL, is_winget_id, load_root, tool_entry};

/// 固定した版とパッケージ ID の読み先 (WSL の check-winget-version.sh の `pin_source` と同じ)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinSource {
    /// `win/pins.json` の `tools.<name>` (`version` と `package_id`)
    PinsJson,
    /// `win/bootstrap/Install-Bootstrap.ps1` の `[string]$<version_param> = '<版>'` と `$<id_var> = '<ID>'`
    BootstrapPs1 {
        version_param: &'static str,
        id_var: &'static str,
    },
}

/// 名前ごとに違うもの (WSL の check-winget-version.sh の `case ${name}` の写し。試験が script の字と比べる)。
#[derive(Clone, Copy, Debug)]
pub struct WingetSpec {
    pub name: &'static str,
    pub title: &'static str,
    /// 固定した版を書くファイル (repo からの相対: `win/pins.json` または `win/bootstrap/Install-Bootstrap.ps1`)
    pub pin_file: &'static str,
    /// 見送りの一覧 (repo からの相対)
    pub skipped: &'static str,
    /// 固定した版とパッケージ ID の読み先
    pub pin_source: PinSource,
    /// 版の形: `.` で区切った数の欄の数の下限と上限 (WSL の version_re)
    pub version_parts: (usize, usize),
    /// 固定した版に許す形 (WSL の pinned_version_re。None なら version_parts)
    pub pinned_parts: Option<(usize, usize)>,
    /// 版の例 (誤りの文に出す)
    pub version_example: &'static str,
    /// manifest のディレクトリに並ぶ、ID の続く別のパッケージのディレクトリ (版ではない)
    pub nested_dirs: &'static [&'static str],
    /// 候補の線 (WSL の series_re。`^7\.6\.` を `7.6.` の頭の字にしたもの)。Some なら、この字で始まる版だけを読む (線の外の版は新しい版に数えない)
    pub series: Option<&'static str>,
    /// 出た日 (猶予を数える起点) の取り方 (WSL の dates_from)
    pub dates: Dates,
}

/// 出た日の取り方 (WSL の check-winget-version.sh の dates_from と、その release の読み方)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dates {
    /// winget-pkgs に載った日 (`dates_from=winget`)。猶予の境目の commit の木に版のディレクトリがあれば、載ってから猶予の日数以上
    Winget,
    /// GitHub の release が出た日 (`dates_from=github`)。repo (`releases_repo`)・新しく作った順に読む件数 (`releases_per_page`)・release
    /// から winget の版の形の鍵を出す読み方 (`release_key`)
    Release {
        repo: &'static str,
        first: u32,
        key: ReleaseKey,
    },
}

/// release から winget の版の形の鍵を出す読み方 (WSL の release_key の jq の式)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseKey {
    /// tag が `v<X.Y.Z>` (gh)。鍵は v の後ろ
    VTag,
    /// tag が `v<X.Y.Z>.windows.<N>` (git)。鍵は N が 1 なら `X.Y.Z`、ほかは `X.Y.Z.N`
    GitForWindows,
    /// asset の `OpenSSH-Win64-v<版>.msi` (openssh。tag の形が揃っていない)。鍵は初めに合う asset の版
    OpenSshMsi,
}

impl ReleaseKey {
    /// 鍵を出すのに asset の名前が要るか
    pub fn needs_assets(self) -> bool {
        self == ReleaseKey::OpenSshMsi
    }

    /// release の鍵 (読めなければ None。WSL は空の鍵の release を数えない)
    pub fn key(self, tag: &str, assets: &[String]) -> Option<String> {
        match self {
            ReleaseKey::VTag => tag
                .strip_prefix('v')
                .filter(|v| version_form(v, PARTS_3))
                .map(str::to_string),
            ReleaseKey::GitForWindows => {
                let (v, n) = tag.strip_prefix('v')?.split_once(".windows.")?;
                if !version_form(v, PARTS_3)
                    || n.is_empty()
                    || !n.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                Some(if n == "1" {
                    v.to_string()
                } else {
                    format!("{v}.{n}")
                })
            }
            ReleaseKey::OpenSshMsi => assets.iter().find_map(|a| {
                a.strip_prefix("OpenSSH-Win64-v")?
                    .strip_suffix(".msi")
                    .filter(|v| version_form(v, PARTS_2_TO_4))
                    .map(str::to_string)
            }),
        }
    }
}

/// 版の形 `^[0-9]+(\.[0-9]+){1,3}$`
const PARTS_2_TO_4: (usize, usize) = (2, 4);
/// 版の形 `^[0-9]+\.[0-9]+\.[0-9]+$`
const PARTS_3: (usize, usize) = (3, 3);
/// 版の形 `^[0-9]+\.[0-9]+\.[0-9]+(\.[0-9]+)?$`
const PARTS_3_TO_4: (usize, usize) = (3, 4);
/// 版の形 `^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$`
const PARTS_4: (usize, usize) = (4, 4);

pub const SPECS: &[WingetSpec] = &[
    WingetSpec {
        name: "openssh",
        title: "Windows の OpenSSH",
        pin_file: PINS_REL,
        skipped: "win/openssh/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_2_TO_4,
        pinned_parts: None,
        version_example: "10.1.0.0",
        nested_dirs: &[],
        series: None,
        dates: Dates::Release {
            repo: "PowerShell/Win32-OpenSSH",
            first: 30,
            key: ReleaseKey::OpenSshMsi,
        },
    },
    WingetSpec {
        name: "google-japanese-input",
        title: "Google 日本語入力",
        pin_file: PINS_REL,
        skipped: "win/google-japanese-input/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_2_TO_4,
        pinned_parts: None,
        version_example: "3.35.6300.0",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "ntn",
        title: "Windows の ntn",
        pin_file: PINS_REL,
        skipped: "win/ntn/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "0.23.28",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "tailscale",
        title: "Windows の Tailscale",
        pin_file: PINS_REL,
        skipped: "win/tailscale/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3_TO_4,
        pinned_parts: Some(PARTS_3),
        version_example: "1.104.5",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "ghq",
        title: "Windows の ghq",
        pin_file: PINS_REL,
        skipped: "win/ghq/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "1.12.0",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "fzf",
        title: "Windows の fzf",
        pin_file: PINS_REL,
        skipped: "win/fzf/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "0.75.0",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "starship",
        title: "Windows の starship",
        pin_file: PINS_REL,
        skipped: "win/starship/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "1.27.0",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "mise",
        title: "Windows の mise",
        pin_file: PINS_REL,
        skipped: "win/mise/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "2026.12.0",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "agy",
        title: "Windows の Antigravity (agy)",
        pin_file: PINS_REL,
        skipped: "win/agy/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "1.5.14",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "thorium",
        title: "Windows の Thorium Reader",
        pin_file: PINS_REL,
        skipped: "win/thorium/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "3.5.1",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "orca",
        title: "Windows の Orca",
        pin_file: PINS_REL,
        skipped: "win/orca/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "1.4.286",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "glab",
        title: "Windows の GitLab CLI (glab)",
        pin_file: PINS_REL,
        skipped: "win/glab/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "1.140.0",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "aws-cli",
        title: "Windows の AWS CLI",
        pin_file: PINS_REL,
        skipped: "win/aws-cli/skipped-versions.txt",
        pin_source: PinSource::PinsJson,
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "2.44.1",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "git",
        title: "Windows の Git for Windows",
        pin_file: "win/bootstrap/Install-Bootstrap.ps1",
        skipped: "win/bootstrap/skipped-versions/git.txt",
        pin_source: PinSource::BootstrapPs1 {
            version_param: "GitVersion",
            id_var: "gitPackageId",
        },
        version_parts: PARTS_3_TO_4,
        pinned_parts: None,
        version_example: "2.56.0.4",
        nested_dirs: &[],
        series: None,
        dates: Dates::Release {
            repo: "git-for-windows/git",
            first: 30,
            key: ReleaseKey::GitForWindows,
        },
    },
    WingetSpec {
        name: "gh",
        title: "Windows の GitHub CLI",
        pin_file: "win/bootstrap/Install-Bootstrap.ps1",
        skipped: "win/bootstrap/skipped-versions/gh.txt",
        pin_source: PinSource::BootstrapPs1 {
            version_param: "GhVersion",
            id_var: "ghPackageId",
        },
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "2.103.3",
        nested_dirs: &[],
        series: None,
        dates: Dates::Release {
            repo: "cli/cli",
            first: 30,
            key: ReleaseKey::VTag,
        },
    },
    WingetSpec {
        name: "pwsh",
        title: "Windows の PowerShell 7",
        pin_file: "win/bootstrap/Install-Bootstrap.ps1",
        skipped: "win/bootstrap/skipped-versions/pwsh.txt",
        pin_source: PinSource::BootstrapPs1 {
            version_param: "PwshVersion",
            id_var: "pwshPackageId",
        },
        version_parts: PARTS_4,
        pinned_parts: None,
        version_example: "7.6.10.0",
        nested_dirs: &["Preview"],
        // bootstrap が入れる 7.6 (LTS) は、管理者の PC の MSIX (Microsoft.PowerShell-LTS) も管理者でない PC の MSI も 7.7 (MSI が無く、MSIX は
        // 別の package) へ上がらないので、7.6 の線の版だけを読む
        series: Some("7.6."),
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "vs-buildtools",
        title: "Windows の Visual Studio Build Tools 2022",
        pin_file: "win/bootstrap/Install-Bootstrap.ps1",
        skipped: "win/bootstrap/skipped-versions/vs-buildtools.txt",
        pin_source: PinSource::BootstrapPs1 {
            version_param: "VsBuildToolsVersion",
            id_var: "vsBuildToolsPackageId",
        },
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "17.14.44",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
    WingetSpec {
        name: "rustup",
        title: "Windows の rustup",
        pin_file: "win/bootstrap/Install-Bootstrap.ps1",
        skipped: "win/bootstrap/skipped-versions/rustup.txt",
        pin_source: PinSource::BootstrapPs1 {
            version_param: "RustupVersion",
            id_var: "rustupPackageId",
        },
        version_parts: PARTS_3,
        pinned_parts: None,
        version_example: "1.29.3",
        nested_dirs: &[],
        series: None,
        dates: Dates::Winget,
    },
];

/// ps1 の行の `[string]$<param> = '<版>'` の版 (WSL の pinned_re `^[[:space:]]*\[string\][$]<param>[[:space:]]*=[[:space:]]*'([^']*)'`)。
pub fn pinned_value(line: &str, param: &str) -> Option<String> {
    let rest = line
        .trim_start_matches(is_space)
        .strip_prefix("[string]$")?
        .strip_prefix(param)?;
    let rest = rest.trim_start_matches(is_space).strip_prefix('=')?;
    let rest = rest.trim_start_matches(is_space).strip_prefix('\'')?;
    let end = rest.find('\'')?;
    Some(rest[..end].to_string())
}

/// ps1 の行の `$<var> = '<ID>'` の ID (WSL の id_re `^[[:space:]]*[$]<var>[[:space:]]*=[[:space:]]*'([A-Za-z0-9][A-Za-z0-9.-]*)'`)。
pub fn id_value(line: &str, var: &str) -> Option<String> {
    let rest = line
        .trim_start_matches(is_space)
        .strip_prefix('$')?
        .strip_prefix(var)?;
    let rest = rest.trim_start_matches(is_space).strip_prefix('=')?;
    let rest = rest.trim_start_matches(is_space).strip_prefix('\'')?;
    let id = &rest[..rest.find('\'')?];
    let mut chars = id.chars();
    let first = chars.next()?;
    (first.is_ascii_alphanumeric()
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    .then(|| id.to_string())
}

/// 見送りの一覧 (「版 理由」。`read_version_skips` に名前の見送りの一覧・題・版の例・版の形を渡す)。
pub fn read_skipped(ctx: &Ctx, spec: &WingetSpec) -> Result<Vec<(String, String)>, Trouble> {
    read_version_skips(
        ctx,
        spec.skipped,
        spec.title,
        spec.version_example,
        spec.version_parts,
    )
}

/// 固定した版とパッケージ ID を読む (WSL と同じ順に確かめ、同じ文を返す)。
pub fn read_pins(ctx: &Ctx, spec: &WingetSpec) -> Result<(String, String), Trouble> {
    match spec.pin_source {
        PinSource::PinsJson => read_pins_json(ctx, spec),
        PinSource::BootstrapPs1 {
            version_param,
            id_var,
        } => read_pins_ps1(ctx, spec, version_param, id_var),
    }
}

fn read_pins_json(ctx: &Ctx, spec: &WingetSpec) -> Result<(String, String), Trouble> {
    let root = load_root(&ctx.repo_path(spec.pin_file)).map_err(|_| {
        cannot_check(
            &format!(
                "pins.json が読めません (無い・JSON でない): {}",
                spec.pin_file
            ),
            &[],
        )
    })?;
    let entry = tool_entry(&root, spec.name);
    let Some(pinned) = entry
        .and_then(|t| t.get("version"))
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    else {
        return Err(cannot_check(
            &format!(
                "固定した版が読めません: {} の tools.{}.version がありません。",
                spec.pin_file, spec.name
            ),
            &[],
        ));
    };
    if !version_form(&pinned, spec.pinned_parts.unwrap_or(spec.version_parts)) {
        return Err(cannot_check(
            &format!(
                "固定した版が読めません: {} の tools.{}.version の値 '{pinned}' が {} の版の形ではありません (例: {})。",
                spec.pin_file, spec.name, spec.title, spec.version_example
            ),
            &[],
        ));
    }
    let Some(id) = entry
        .and_then(|t| t.get("package_id"))
        .and_then(serde_json::Value::as_str)
        .filter(|s| is_winget_id(s))
        .map(str::to_string)
    else {
        return Err(cannot_check(
            &format!(
                "パッケージ ID が読めません: {} の tools.{}.package_id がありません。",
                spec.pin_file, spec.name
            ),
            &[],
        ));
    };
    Ok((pinned, id))
}

fn read_pins_ps1(
    ctx: &Ctx,
    spec: &WingetSpec,
    version_param: &str,
    id_var: &str,
) -> Result<(String, String), Trouble> {
    let ps1_name = spec.pin_file.rsplit('/').next().unwrap_or(spec.pin_file);
    let text = match std::fs::read(ctx.repo_path(spec.pin_file)) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(_) => {
            return Err(cannot_check(
                &format!("{ps1_name} が読めません: {}", spec.pin_file),
                &[],
            ));
        }
    };
    let mut pinned = None;
    let mut id = None;
    for line in read_lines(&text) {
        if pinned.is_none()
            && let Some(v) = pinned_value(line, version_param)
        {
            pinned = Some(v);
            continue;
        }
        if id.is_none() {
            id = id_value(line, id_var);
        }
    }
    let Some(pinned) = pinned else {
        return Err(cannot_check(
            &format!(
                "固定した版が読めません: {} に [string]${version_param} = '<版>' の行がありません。",
                spec.pin_file
            ),
            &[],
        ));
    };
    if !version_form(&pinned, spec.pinned_parts.unwrap_or(spec.version_parts)) {
        return Err(cannot_check(
            &format!(
                "固定した版が読めません: {} の -{version_param} の既定値 '{pinned}' が {} の版の形ではありません (例: {})。",
                spec.pin_file, spec.title, spec.version_example
            ),
            &[],
        ));
    }
    let Some(id) = id else {
        return Err(cannot_check(
            &format!(
                "パッケージ ID が読めません: {} に ${id_var} = '<ID>' の行がありません。",
                spec.pin_file
            ),
            &[],
        ));
    };
    Ok((pinned, id))
}

/// winget-pkgs の manifest のディレクトリ (`manifests/<ID の頭文字 (小文字)>/<ID の . を / にしたもの>`)
pub fn manifest_dir(id: &str) -> String {
    let initial: String = id.chars().take(1).flat_map(char::to_lowercase).collect();
    format!("manifests/{initial}/{}", id.replace('.', "/"))
}

/// repo のファイルから読んだもの (固定した版・パッケージ ID・見送りの一覧)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub pinned: String,
    pub id: String,
    pub skipped: Vec<(String, String)>,
}

/// ps1 と見送りの一覧を読む (WSL と同じ順: ps1、見送りの一覧。ネットワークを使わない)
pub fn read_local(ctx: &Ctx, spec: &WingetSpec) -> Result<Local, Trouble> {
    let (pinned, id) = read_pins(ctx, spec)?;
    let skipped = read_skipped(ctx, spec)?;
    Ok(Local {
        pinned,
        id,
        skipped,
    })
}

/// winget-pkgs の manifest のディレクトリの中のディレクトリの名前 (`listing`。ディレクトリが無ければ None) から、固定した版より新しい版を
/// 古い順に出す (WSL の `check-winget-version.sh --json <名前>` の newer。見送った版も理由つきで入れる。出た日 (`age`) は呼ぶ側が入れる)。
pub fn newer(
    spec: &WingetSpec,
    local: &Local,
    listing: Option<Vec<String>>,
) -> Result<Vec<Newer>, Trouble> {
    let dir = manifest_dir(&local.id);
    let gone = |why: &str| {
        cannot_check(
            &format!(
                "{} が winget-pkgs に無い ({why})。新しい版を出せない",
                local.id
            ),
            &[],
        )
    };
    // ディレクトリが無いのは、パッケージごと外されたとき
    let Some(names) = listing else {
        return Err(gone(&format!("{dir} が無い")));
    };
    // ID の続く別のパッケージのディレクトリは、版でもこのパッケージの中身でもないので除く
    let names: Vec<String> = names
        .into_iter()
        .filter(|n| !spec.nested_dirs.contains(&n.as_str()))
        .collect();
    if names.iter().all(|n| n.is_empty()) {
        return Err(gone(&format!("{dir} に版のディレクトリが無い")));
    }
    // 候補の線を決めた名前は、その線の版だけを読む (WSL の `grep -E "${series_re}"`。線の外の版は新しい版に数えない)
    let mut versions: Vec<&String> = names
        .iter()
        .filter(|n| version_form(n, spec.version_parts))
        .filter(|n| spec.series.is_none_or(|prefix| n.starts_with(prefix)))
        .collect();
    versions.sort_by(|a, b| version_cmp(a, b));
    Ok(versions
        .into_iter()
        .filter(|v| !v.is_empty() && newer_than(v, &local.pinned))
        .map(|v| Newer {
            version: v.clone(),
            // 見送りの一覧の初めの行 (WSL の skip_reason)
            skipped: local
                .skipped
                .iter()
                .find(|(s, _)| s == v)
                .map(|(_, reason)| reason.clone()),
            age: Age::Unknown,
        })
        .collect())
}

/// 固定した版より新しい版を、題と固定した版と一緒に返す (呼ぶ側が `newer` の `age` を入れてから知らせる)
pub fn found(spec: &WingetSpec, local: &Local, newer: Vec<Newer>) -> Found {
    Found {
        title: spec.title.to_string(),
        pinned: local.pinned.clone(),
        newer,
    }
}
