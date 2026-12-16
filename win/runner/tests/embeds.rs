//! runner の exe に埋めるファイルは、key を作るパスの中だけにする (dotfiles-private の docs/adr/117_win_runner_exe_release_*)。
//!
//! Release の exe は、clone の HEAD の、`release-key-paths.txt` に並べたパス (`win/runner`・path で読む crate・その crate が値を継ぐ workspace の
//! `Cargo.toml`) の git の object から作る key で選ぶ (`.github/workflows/win-runner-release.yml`・`win/powershell/Invoke-DotfilesRunner.ps1`)。
//! exe の中身を決めるファイルが key の外にあると、そのファイルが変わっても key が変わらず、古い中身の exe が選ばれる。外のファイルは、
//! 動くときに clone から読む (`steps::t3_code_settings` の managed-settings.json と同じ形)。
//!
//! ## 確かめること
//!
//! - path で読む package (`cargo metadata` の source の無いもの。win/runner 自身も) の dir は、どれも key を作るパスの中にある。pjp-render を
//!   path で読む。その package が `workspace = true` で値を継ぐなら、継ぐ元の workspace の `Cargo.toml` も並べてある (edition・rust-version・
//!   lints が build を変える)
//! - それらの package の `src` の下の `include_str!("…")`・`include_bytes!("…")`・`include!("…")`・`#[path = "…"]` の字を拾い、その .rs の
//!   場所から解いたパスが、その package の dir の下にある
//! - それらの package に build script を置かない (置くなら、それが読むファイルも key に入るかを確かめ直す)

use std::path::{Component, Path, PathBuf};

/// `dir` の下の .rs を全部 (相対パスの順)
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// `include_str!("…")`・`include_bytes!("…")`・`include!("…")`・`#[path = "…"]` の中の字 (文字列の literal で書いたものだけ。concat! などは
/// 使っていない)
fn embedded(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for mac in [
        "include_str!(\"",
        "include_bytes!(\"",
        "include!(\"",
        "#[path = \"",
    ] {
        let mut rest = text;
        while let Some(i) = rest.find(mac) {
            let after = &rest[i + mac.len()..];
            if let Some(end) = after.find('"') {
                found.push(after[..end].to_string());
            }
            rest = after;
        }
    }
    found
}

/// `..` と `.` を畳んだパス (ファイルが無くても解く)
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// repo の root
fn repo_root() -> PathBuf {
    normalize(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(".."))
}

/// `p` (repo の中の絶対パス) の、repo の root からの `/` 区切りの相対パス
fn rel_of(repo: &Path, p: &Path) -> String {
    p.strip_prefix(repo)
        .unwrap_or_else(|_| panic!("{} が repo ({}) の外", p.display(), repo.display()))
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// key を作るパス (`release-key-paths.txt`。repo の root からの相対パス)
fn key_paths() -> Vec<String> {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("release-key-paths.txt"))
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// `rel` が key を作るパスのどれかか、その下か
fn covered(keys: &[String], rel: &str) -> bool {
    keys.iter()
        .any(|k| rel == k || rel.starts_with(&format!("{k}/")))
}

/// path で読む package (cargo metadata の source の無いもの。win/runner 自身も)
struct LocalPackage {
    name: String,
    /// manifest のある dir (絶対パス。`..` を畳んだもの)
    dir: PathBuf,
    /// build script がある
    build_script: bool,
}

/// この試験を作った toolchain の host の target triple (`rustc -vV` の `host:`)
fn host_triple() -> String {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = std::process::Command::new(rustc)
        .arg("-vV")
        .output()
        .expect("rustc -vV を起こせない");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .map(|h| h.trim().to_string())
        .expect("rustc -vV に host: が無い")
}

/// `cargo metadata` の出力。`offline` なら手元の cache だけで読む。この platform で使う依存だけに絞る (ほかの platform だけで使う crate
/// は cache に無いことがある。path の依存の確かめは、Linux と Windows の両方の CI で流れる)
fn cargo_metadata(offline: bool) -> std::process::Output {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| env!("CARGO").into());
    let mut cmd = std::process::Command::new(cargo);
    cmd.args(["metadata", "--format-version", "1", "--locked"])
        .arg("--filter-platform")
        .arg(host_triple());
    if offline {
        cmd.arg("--offline");
    }
    cmd.arg("--manifest-path")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .output()
        .expect("cargo metadata を起こせない")
}

/// path で読む package (試験の間で 1 回だけ読む。cargo の cache の lock を取り合わない)
fn local_packages() -> &'static [LocalPackage] {
    static PACKAGES: std::sync::OnceLock<Vec<LocalPackage>> = std::sync::OnceLock::new();
    PACKAGES.get_or_init(load_local_packages)
}

fn load_local_packages() -> Vec<LocalPackage> {
    // build の後なら、この platform の crate は手元の cache にある。読めなければ (cache を消した後など) 落として読む
    let mut out = cargo_metadata(true);
    if !out.status.success() {
        out = cargo_metadata(false);
    }
    assert!(
        out.status.success(),
        "cargo metadata が落ちた: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    v["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["source"].is_null())
        .map(|p| LocalPackage {
            name: p["name"].as_str().unwrap().to_string(),
            dir: normalize(
                Path::new(p["manifest_path"].as_str().unwrap())
                    .parent()
                    .unwrap(),
            ),
            build_script: p["targets"].as_array().unwrap().iter().any(|t| {
                t["kind"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|k| k == "custom-build")
            }),
        })
        .collect()
}

#[test]
fn embeds_only_files_inside_each_package() {
    let mut outside = Vec::new();
    let mut seen = 0;
    for pkg in local_packages() {
        let mut files = Vec::new();
        rust_files(&pkg.dir.join("src"), &mut files);
        assert!(!files.is_empty(), "{} の src に .rs が無い", pkg.name);
        seen += 1;
        for f in &files {
            let text = std::fs::read_to_string(f).unwrap();
            for rel in embedded(&text) {
                let target = normalize(&f.parent().unwrap().join(&rel));
                if !target.starts_with(&pkg.dir) {
                    outside.push(format!(
                        "{} の {}: {rel}",
                        pkg.name,
                        f.strip_prefix(&pkg.dir).unwrap().display()
                    ));
                }
            }
        }
    }
    assert!(
        seen >= 2,
        "path で読む package が win/runner と pjp-render の 2 つより少ない"
    );
    assert!(
        outside.is_empty(),
        "package の dir の外を exe に埋めている (key に入らない。動くときに clone から読む): {outside:?}"
    );
}

#[test]
fn finds_embedded_paths() {
    let text = "const A: &str = include_str!(\"../a.json\");\nlet b = include_bytes!(\"b.bin\");\ninclude!(\"c.rs\");\n#[path = \"d.rs\"]";
    assert_eq!(embedded(text), vec!["../a.json", "b.bin", "c.rs", "d.rs"]);
}

/// build script は無い (置くなら、読むファイルが key に入るかを確かめ直す)
#[test]
fn has_no_build_script() {
    for pkg in local_packages() {
        assert!(
            !pkg.build_script,
            "{} に build script がある。それが読むファイルが key を作るパスの中にあるかを確かめ、この試験を直す",
            pkg.name
        );
    }
}

/// path で読む package の dir は key を作るパスの中にあり、その package が workspace = true で値を継ぐなら、継ぐ元の workspace の
/// Cargo.toml も並べてある
#[test]
fn local_packages_are_in_the_key() {
    let repo = repo_root();
    let keys = key_paths();
    assert!(keys.iter().any(|k| k == "win/runner"), "{keys:?}");
    let mut names = Vec::new();
    let mut workspaces = Vec::new();
    for pkg in local_packages() {
        let rel = rel_of(&repo, &pkg.dir);
        assert!(
            covered(&keys, &rel),
            "path で読む package {} の dir {rel} が release-key-paths.txt のパスの中に無い (key に入らない)",
            pkg.name
        );
        names.push(pkg.name.clone());
        let manifest = std::fs::read_to_string(pkg.dir.join("Cargo.toml")).unwrap();
        let inherits = manifest
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .any(|l| l.contains("workspace = true"));
        if !inherits {
            continue;
        }
        let ws = workspace_manifest_of(&repo, &rel)
            .unwrap_or_else(|| panic!("{rel} が値を継ぐ workspace の Cargo.toml が見つからない"));
        assert!(
            covered(&keys, &ws),
            "{rel} が値を継ぐ {ws} が release-key-paths.txt に無い (edition・lints を変えても key が変わらない)"
        );
        workspaces.push(ws);
    }
    // pjp-render (skill と共通指示の render) は path で読み、値を pjp-tools の workspace から継ぐ
    assert!(names.iter().any(|n| n == "pjp-render"), "{names:?}");
    assert!(
        workspaces
            .iter()
            .any(|w| w == "nix/pkgs/pjp-tools/Cargo.toml"),
        "{workspaces:?}"
    );
}

/// `rel` (repo の root からの crate の dir) の上の dir のうち、`[workspace]` のある Cargo.toml (repo の root からの相対パス)
fn workspace_manifest_of(repo: &Path, rel: &str) -> Option<String> {
    let mut segs: Vec<&str> = rel.split('/').collect();
    while segs.pop().is_some() {
        let candidate = if segs.is_empty() {
            "Cargo.toml".to_string()
        } else {
            format!("{}/Cargo.toml", segs.join("/"))
        };
        let Ok(text) = std::fs::read_to_string(repo.join(&candidate)) else {
            continue;
        };
        if text.lines().any(|l| l.trim() == "[workspace]") {
            return Some(candidate);
        }
    }
    None
}
