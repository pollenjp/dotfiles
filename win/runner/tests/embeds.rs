//! runner の exe に埋めるファイルは win/runner の中だけにする (dotfiles-private の docs/adr/117_win_runner_exe_release_*)。
//!
//! Release の exe は、clone の HEAD の、`release-key-paths.txt` に並べたパス (`win/runner`・path で読む crate・その crate が値を継ぐ workspace の
//! `Cargo.toml`) の git の object から作る key で
//! 選ぶ (`.github/workflows/win-runner-release.yml`・`win/powershell/Invoke-DotfilesRunner.ps1`)。exe が win/runner の外のファイルを
//! `include_str!`・`include_bytes!` で埋めると、そのファイルが変わっても key が変わらず、古い中身の exe が選ばれる。外のファイルは、動くときに clone から読む (`steps::t3_code_settings` の
//! managed-settings.json と同じ形)。
//!
//! ## 確かめること
//!
//! - `src` の下の `include_str!("…")`・`include_bytes!("…")`・`include!("…")`・`#[path = "…"]` の字を拾い、その .rs の場所から解いたパスが
//!   win/runner の下にある
//! - build script (`build.rs`) を置かない (置くなら、それが読むファイルも key に入るかを確かめ直す)
//! - `Cargo.toml` の依存の `path =` は、key を作るパス (`release-key-paths.txt`) に並べた dir の crate だけ (ほかの dir の crate の中身は key に
//!   入らない)。その crate が `workspace = true` で値を継ぐなら、継ぐ元の workspace の `Cargo.toml` も並べてある (edition・rust-version・
//!   lints が build を変える)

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

#[test]
fn embeds_only_files_under_win_runner() {
    let root = normalize(Path::new(env!("CARGO_MANIFEST_DIR")));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    assert!(!files.is_empty());
    let mut outside = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        for rel in embedded(&text) {
            let target = normalize(&f.parent().unwrap().join(&rel));
            if !target.starts_with(&root) {
                outside.push(format!(
                    "{}: {rel}",
                    f.strip_prefix(&root).unwrap().display()
                ));
            }
        }
    }
    assert!(
        outside.is_empty(),
        "win/runner の外を exe に埋めている (動くときに clone から読む): {outside:?}"
    );
}

#[test]
fn finds_embedded_paths() {
    let text = "const A: &str = include_str!(\"../a.json\");\nlet b = include_bytes!(\"b.bin\");\ninclude!(\"c.rs\");\n#[path = \"d.rs\"]";
    assert_eq!(embedded(text), vec!["../a.json", "b.bin", "c.rs", "d.rs"]);
}

/// build script は無い (置くなら、読むファイルが key (win/runner の tree) に入るかを確かめ直す)
#[test]
fn has_no_build_script() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !root.join("build.rs").exists(),
        "build.rs を置くなら、それが読むファイルが win/runner の中にあるかを確かめ、この試験を直す"
    );
}

/// 依存の path = は、key を作るパス (`release-key-paths.txt`) に並べた dir の crate だけ (ほかの dir の crate の中身は key に入らない)。
/// その crate が workspace = true で値を継ぐなら、継ぐ元の workspace の Cargo.toml も並べてある
#[test]
fn path_dependencies_are_in_the_key() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = root.parent().and_then(Path::parent).unwrap();
    let text = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let keys: Vec<String> = std::fs::read_to_string(root.join("release-key-paths.txt"))
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();
    assert!(keys.iter().any(|k| k == "win/runner"), "{keys:?}");
    let mut found = Vec::new();
    for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
        let Some(pos) = line.find("path =").or_else(|| line.find("path=")) else {
            continue;
        };
        let rest = &line[pos..];
        let value = rest
            .split('"')
            .nth(1)
            .unwrap_or_else(|| panic!("path の値が読めない: {line}"));
        // win/runner からの相対パスを、repo の root からの相対パスにする
        let mut segs: Vec<&str> = vec!["win", "runner"];
        for seg in value.split('/') {
            match seg {
                "" | "." => {}
                ".." => {
                    segs.pop();
                }
                s => segs.push(s),
            }
        }
        let rel = segs.join("/");
        assert!(
            keys.contains(&rel),
            "Cargo.toml の path の依存 {rel} が release-key-paths.txt に無い (key に入らない): {line}"
        );
        found.push(rel);
    }
    // pjp-render (skill と共通指示の render) は path で読む
    assert!(
        found
            .iter()
            .any(|f| f == "nix/pkgs/pjp-tools/crates/pjp-render"),
        "{found:?}"
    );
    // 値を継ぐ workspace の Cargo.toml
    let mut workspaces = Vec::new();
    for rel in &found {
        let manifest = std::fs::read_to_string(repo.join(rel).join("Cargo.toml")).unwrap();
        let inherits = manifest
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .any(|l| l.contains("workspace = true"));
        if !inherits {
            continue;
        }
        let ws = workspace_manifest_of(repo, rel)
            .unwrap_or_else(|| panic!("{rel} が値を継ぐ workspace の Cargo.toml が見つからない"));
        assert!(
            keys.contains(&ws),
            "{rel} が値を継ぐ {ws} が release-key-paths.txt に無い (edition・lints を変えても key が変わらない)"
        );
        workspaces.push(ws);
    }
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
