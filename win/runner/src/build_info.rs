//! runner の exe を作ったときの情報 (dotfiles-private の docs/adr/117_win_runner_exe_release_*)。
//!
//! CI (`.github/workflows/win-runner-release.yml`) は、Release に置く exe を作るときに環境変数で 2 つを渡し、`option_env!` で埋める:
//!
//! | 環境変数 | 中身 |
//! | --- | --- |
//! | `DOTFILES_WIN_RUNNER_KEY` | key。作った commit の、`win/runner/release-key-paths.txt` に並べたパス (`win/runner`・path で読む crate・その crate が値を継ぐ workspace の `Cargo.toml`) の git の object から作る 40 字の 16 進 ([`key_of`]) |
//! | `DOTFILES_WIN_RUNNER_COMMIT` | 作った commit (40 字の 16 進) |
//!
//! 手元の `cargo run` (dotfiles 関数の cargo の道・runner を直す人) には無く、そのときは手元の build として扱う。key を埋めた exe は、
//! 既定の clone を bootstrap が clone する所にし (`cli::default_repo`)、clone の HEAD の key が埋めた key と違えば流さない
//! (`cli::check_runner_key`)。launcher (`win/powershell/Invoke-DotfilesRunner.ps1`) は `version` の行の key を読んで、落とした exe を確かめる。

use std::path::Path;

/// 埋めた key (CI の exe だけ。空の値は埋めていないのと同じ。`key()`)
const KEY: Option<&str> = option_env!("DOTFILES_WIN_RUNNER_KEY");

/// 埋めた commit (CI の exe だけ。`commit()`)
const COMMIT: Option<&str> = option_env!("DOTFILES_WIN_RUNNER_COMMIT");

/// 埋めた key。無い・空なら None (手元の build)
pub fn key() -> Option<&'static str> {
    non_empty(KEY)
}

/// 埋めた commit。無い・空なら None
pub fn commit() -> Option<&'static str> {
    non_empty(COMMIT)
}

fn non_empty(v: Option<&'static str>) -> Option<&'static str> {
    v.filter(|s| !s.is_empty())
}

/// `version` が出す行。1 行目は版、続く 3 行は `名前=値` (launcher が読む。無い値は空)。key があれば Release の exe (`build=release`)、
/// 無ければ手元の build (`build=local`)
pub fn lines(key: Option<&str>, commit: Option<&str>) -> Vec<String> {
    lines_with_dotfiles(key, commit, None)
}

/// `version` が出す行 (実行時に `<repo>/VERSION` が読めたときは `dotfiles=<version>` も添える)。
pub fn lines_with_dotfiles(
    key: Option<&str>,
    commit: Option<&str>,
    dotfiles_version: Option<&str>,
) -> Vec<String> {
    let build = if key.is_some() { "release" } else { "local" };
    let mut out = vec![
        format!("dotfiles-win {}", env!("CARGO_PKG_VERSION")),
        format!("key={}", key.unwrap_or_default()),
        format!("commit={}", commit.unwrap_or_default()),
        format!("build={build}"),
    ];
    if let Some(v) = dotfiles_version {
        out.push(format!("dotfiles={v}"));
    }
    out
}

/// SemVer 2.0 の `MAJOR.MINOR.PATCH` を 3 整数タプルへ変換する (先頭ゼロ不可、`0` のみ可)。
pub fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let mut parts = s.split('.');
    let major = parse_semver_part(parts.next()?)?;
    let minor = parse_semver_part(parts.next()?)?;
    let patch = parse_semver_part(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_semver_part(part: &str) -> Option<u64> {
    if part.is_empty()
        || (part.len() > 1 && part.starts_with('0'))
        || !part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    part.parse::<u64>().ok()
}

/// リポジトリ直下の `VERSION` ファイルを実行時に読み取り、SemVer 形式なら返す (`include_str!` は使わない)。
pub fn read_repo_version(repo: &Path) -> Option<String> {
    let text = std::fs::read_to_string(repo.join("VERSION")).ok()?;
    let trimmed = text.trim();
    parse_semver(trimmed)?;
    Some(trimmed.to_string())
}

/// 40 字の小文字の 16 進か (git の SHA-1 の object の名前の形。key と commit)
pub fn is_object_name(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// key を作るパスの並び (`win/runner/release-key-paths.txt`。repo の root からの相対パス。dir もファイルもある)。
const KEY_PATHS: &str = include_str!("../release-key-paths.txt");

/// key を作るパス (repo の root からの相対パス。並びのまま。`#` で始まる行と空行は読まない)
pub fn key_paths() -> Vec<&'static str> {
    KEY_PATHS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

/// git の object の hash から key を作る (`trees` は key_paths の並びの (パス, `git rev-parse HEAD:<パス>` の hash。dir は tree・ファイルは
/// blob))。1 つならその hash、2 つ以上なら
/// 「<パス> <hash>」の行 (LF で終える) をつないだ字の SHA-256 の頭 40 字 (`.github/scripts/tree-key.sh` と同じ式)。
pub fn key_of(trees: &[(&str, &str)]) -> String {
    if let [(_, only)] = trees {
        return (*only).to_string();
    }
    let material: String = trees.iter().map(|(p, t)| format!("{p} {t}\n")).collect();
    crate::fsutil::sha256_bytes(material.as_bytes())[..40].to_string()
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - key と commit があれば `build=release`、無ければ空の値と `build=local`。1 行目は版
    //! - object の名前は 40 字の小文字の 16 進だけ
    //! - key を作るパスは win/runner・pjp-render の crate の dir・pjp-render が値を継ぐ workspace の Cargo.toml の 3 つ。key は 1 つなら
    //!   その hash、2 つ以上なら行をつないだ字の
    //!   SHA-256 の頭 40 字 (`.github/scripts/tree-key.sh` と同じ値。DOTFILES_WIN_BASH_PARITY=1 で突き合わせる)

    use super::*;

    const K: &str = "261aff1f714694bfe0c0199428617dfc448336a4";
    const C: &str = "ce27ad2d6c0a3d3f3f6c3e1a0e8f9f6a1b2c3d4e";

    #[test]
    fn release_lines() {
        let l = lines(Some(K), Some(C));
        assert_eq!(l.len(), 4);
        assert_eq!(l[0], format!("dotfiles-win {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(l[1], format!("key={K}"));
        assert_eq!(l[2], format!("commit={C}"));
        assert_eq!(l[3], "build=release");
    }

    #[test]
    fn local_lines() {
        assert_eq!(
            lines(None, None)[1..],
            ["key=", "commit=", "build=local"].map(String::from)
        );
    }

    #[test]
    fn empty_values_are_absent() {
        assert_eq!(non_empty(Some("")), None);
        assert_eq!(non_empty(None), None);
        assert_eq!(non_empty(Some(K)), Some(K));
    }

    #[test]
    fn object_names() {
        assert!(is_object_name(K));
        assert!(!is_object_name(&K.to_uppercase()));
        assert!(!is_object_name(&K[..39]));
        assert!(!is_object_name(&format!("{}g", &K[..39])));
        assert!(!is_object_name(""));
    }

    #[test]
    fn lines_include_dotfiles_version_when_present() {
        let l = lines_with_dotfiles(Some(K), Some(C), Some("1.0.0"));
        assert_eq!(l.len(), 5);
        assert_eq!(l[1], format!("key={K}"));
        assert_eq!(l[2], format!("commit={C}"));
        assert_eq!(l[3], "build=release");
        assert_eq!(l[4], "dotfiles=1.0.0");
    }

    #[test]
    fn semver_parsing() {
        assert_eq!(parse_semver("1.0.0"), Some((1, 0, 0)));
        assert_eq!(parse_semver("0.12.34"), Some((0, 12, 34)));
        assert_eq!(parse_semver("10.2.99"), Some((10, 2, 99)));
        assert_eq!(parse_semver("v1.0.0"), None);
        assert_eq!(parse_semver("01.0.0"), None);
        assert_eq!(parse_semver("1.0"), None);
        assert_eq!(parse_semver("1.0.0-rc.1"), None);
        assert_eq!(parse_semver(""), None);
    }

    #[test]
    fn read_repo_version_reads_valid_file() {
        let dir = crate::testutil::TempDir::new("build_info_ver");
        assert_eq!(read_repo_version(dir.path()), None);
        dir.write("VERSION", "1.2.3\n");
        assert_eq!(read_repo_version(dir.path()), Some("1.2.3".to_string()));
        dir.write("VERSION", "not-semver\n");
        assert_eq!(read_repo_version(dir.path()), None);
    }
    #[test]
    fn key_paths_and_key_formula() {
        assert_eq!(
            key_paths(),
            vec![
                "win/runner",
                "nix/pkgs/pjp-tools/crates/pjp-render",
                "nix/pkgs/pjp-tools/Cargo.toml"
            ]
        );
        assert_eq!(key_of(&[("win/runner", K)]), K);
        let two = key_of(&[
            ("win/runner", K),
            ("nix/pkgs/pjp-tools/crates/pjp-render", C),
        ]);
        assert!(is_object_name(&two), "{two}");
        assert_eq!(
            two,
            crate::fsutil::sha256_bytes(
                format!("win/runner {K}\nnix/pkgs/pjp-tools/crates/pjp-render {C}\n").as_bytes()
            )[..40]
        );
        // 並びが変われば key も変わる
        assert_ne!(
            two,
            key_of(&[
                ("nix/pkgs/pjp-tools/crates/pjp-render", C),
                ("win/runner", K)
            ])
        );
    }

    /// `.github/scripts/tree-key.sh` (CI が Release の key を作る) と同じ値になる
    #[test]
    fn key_matches_tree_key_sh() {
        if !crate::hooks::parity::available() {
            return;
        }
        let repo = crate::hooks::parity::repo_file("");
        let script = crate::hooks::parity::repo_file(".github/scripts/tree-key.sh");
        let out = std::process::Command::new("bash")
            .arg(&script)
            .arg("--repo")
            .arg(&repo)
            .arg("--paths-file")
            .arg("win/runner/release-key-paths.txt")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let sh = String::from_utf8(out.stdout).unwrap().trim().to_string();
        let trees: Vec<(&str, String)> = key_paths()
            .into_iter()
            .map(|p| {
                let o = std::process::Command::new("git")
                    .arg("-C")
                    .arg(&repo)
                    .arg("rev-parse")
                    .arg(format!("HEAD:{p}"))
                    .output()
                    .unwrap();
                (p, String::from_utf8(o.stdout).unwrap().trim().to_string())
            })
            .collect();
        let refs: Vec<(&str, &str)> = trees.iter().map(|(p, t)| (*p, t.as_str())).collect();
        assert_eq!(key_of(&refs), sh);
    }
}
