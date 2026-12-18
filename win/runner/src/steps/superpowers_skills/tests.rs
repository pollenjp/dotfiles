//! ## 確かめること
//!
//! - release.json を読む (dotfiles の nix/pkgs/superpowers/release.json も読め、版・sha256・skills が形どおり)。形の違うものは断る
//! - apply: 写しが無ければ zip を落とし (PowerShell の download)、SHA-256 を照らし、解いて (expand) skill の名前を照らし、写しの置き場に置いて
//!   印を書き、skill の dir の全部のファイル (scripts も) を中身を変えずに agy・Codex の skill の置き場へ写す。無効 skill は写さない
//! - 写しがあれば落とさない。check は落とさず、写しが無ければ「apply で落とす」(Missing)
//! - SHA-256 が合わない・skill の名前が違うときは ⚠ で、写しも skill も置かない
//! - 版を上げると、新しい写しを落とし、古い版の写しを消し、消えた skill・ファイルを片付ける。記録の無い違う中身のファイルは触らない

use super::*;
use crate::host::{Groups, parse};
use crate::manifest::Roots;
use crate::process::{Exit, RunResult};
use crate::testutil::{FakeSys, TempDir};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const ZIP: &[u8] = b"fake zip bytes v1";
const ZIP2: &[u8] = b"fake zip bytes v2";

fn pin_json(version: &str, zip: &[u8], skills: &[&str]) -> String {
    serde_json::json!({
        "version": version,
        "rev": "0000000000000000000000000000000000000000",
        "sha256": fsutil::sha256_bytes(zip),
        "skills": skills,
    })
    .to_string()
}

/// 偽の PowerShell: download は `zip` を書き、expand は `superpowers-<version>/skills/<名前>/` に SKILL.md と scripts/run を作る
fn fake_ps(
    zip: &'static [u8],
    version: &'static str,
    skills: &'static [&'static str],
    calls: Arc<AtomicUsize>,
) -> FakeSys {
    FakeSys::new(move |c| {
        calls.fetch_add(1, Ordering::SeqCst);
        match c.env_value(ENV_ACTION).as_deref() {
            Some("download") => {
                std::fs::write(c.env_value(ENV_OUT).unwrap(), zip).unwrap();
            }
            Some("expand") => {
                let root = PathBuf::from(c.env_value(ENV_DEST).unwrap())
                    .join(format!("superpowers-{version}"))
                    .join("skills");
                for s in skills {
                    let d = root.join(s);
                    std::fs::create_dir_all(d.join("scripts")).unwrap();
                    std::fs::write(
                        d.join("SKILL.md"),
                        format!("---\nname: {s}\n---\n{version}\n"),
                    )
                    .unwrap();
                    std::fs::write(
                        d.join("scripts").join("run"),
                        format!("#!/bin/sh\necho {s}\n"),
                    )
                    .unwrap();
                }
            }
            other => panic!("知らない動き: {other:?}"),
        }
        RunResult {
            exit: Exit::Code(0),
            output: Vec::new(),
        }
    })
    .with_program("pwsh", "C:/pwsh.exe")
}

fn run_step(t: &TempDir, sys: &FakeSys, agent: Agent, mode: Mode) -> (Vec<Outcome>, String) {
    let mut out = Vec::new();
    let o = {
        let mut ctx = Ctx {
            repo: t.path().join("g/dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: parse(
                "[tools]\nwindowsAgy = true\nwindowsChrome = true\nwindowsNodejs = true\nwindowsCodex = true\n",
                Path::new("h.toml"),
                Groups::embedded().unwrap(),
            )
            .unwrap(),
            sys,
            out: &mut out,
        };
        SuperpowersSkills(agent).run(&mut ctx, mode)
    };
    (o, String::from_utf8(out).unwrap())
}

fn setup(pin: &str) -> TempDir {
    let t = TempDir::new("superpowers");
    t.write(
        "g/dotfiles/win/claude-code/skip-skills.txt",
        "# skip\nsp-off\n",
    );
    t.write(&format!("g/dotfiles/{PIN_REL}"), pin);
    t
}

#[test]
fn parses_pin_and_the_repo_file() {
    let p = parse_pin(&pin_json("7.0.2", ZIP, &["brainstorming", "writing-plans"])).unwrap();
    assert_eq!(p.version, "7.0.2");
    assert_eq!(p.skills, vec!["brainstorming", "writing-plans"]);
    for bad in [
        "not json".to_string(),
        r#"{"version":"7.0.2","sha256":"abc","skills":["a"]}"#.to_string(),
        serde_json::json!({"version": "7 0", "sha256": "a".repeat(64), "skills": ["a"]})
            .to_string(),
        serde_json::json!({"version": "7.0.2", "sha256": "a".repeat(64), "skills": []}).to_string(),
        serde_json::json!({"version": "7.0.2", "sha256": "a".repeat(64), "skills": ["../x"]})
            .to_string(),
        serde_json::json!({"version": "7.0.2", "sha256": "A".repeat(64), "skills": ["a"]})
            .to_string(),
    ] {
        assert!(parse_pin(&bad).is_err(), "{bad}");
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .join(PIN_REL);
    let p = parse_pin(&std::fs::read_to_string(&repo).unwrap()).unwrap();
    assert!(p.skills.iter().any(|s| s == "brainstorming"), "{p:?}");
    assert_eq!(
        zip_url(&p.version),
        format!(
            "https://github.com/obra/superpowers/archive/refs/tags/v{}.zip",
            p.version
        )
    );
}

#[test]
fn check_does_not_download() {
    let t = setup(&pin_json("1.0.0", ZIP, &["sp-a"]));
    let calls = Arc::new(AtomicUsize::new(0));
    let sys = fake_ps(ZIP, "1.0.0", &["sp-a"], calls.clone());
    let (o, out) = run_step(&t, &sys, Agent::Agy, Mode::Check);
    assert_eq!(o[0].kind, Kind::Missing, "{o:?}\n{out}");
    assert!(o[0].text.contains("apply で落として配る"), "{o:?}");
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(!t.path().join("home/.gemini/config/skills/sp-a").exists());
}

#[test]
fn apply_downloads_verifies_and_copies_verbatim() {
    let t = setup(&pin_json("1.0.0", ZIP, &["sp-a", "sp-b", "sp-off"]));
    let calls = Arc::new(AtomicUsize::new(0));
    let sys = fake_ps(ZIP, "1.0.0", &["sp-a", "sp-b", "sp-off"], calls.clone());
    let (o, out) = run_step(&t, &sys, Agent::Agy, Mode::Apply { force: false });
    assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
    assert_eq!(calls.load(Ordering::SeqCst), 2, "download と expand");
    let skills = t.path().join("home/.gemini/config/skills");
    assert_eq!(
        std::fs::read_to_string(skills.join("sp-a/SKILL.md")).unwrap(),
        "---\nname: sp-a\n---\n1.0.0\n"
    );
    assert!(
        skills.join("sp-b/scripts/run").is_file(),
        "scripts もそのまま写す"
    );
    assert!(!skills.join("sp-off").exists(), "無効 skill は写さない");
    let cache = Roots::from_home(&t.path().join("home"))
        .local_app_data
        .join("dotfiles/superpowers")
        .join(format!("1.0.0-{}", &fsutil::sha256_bytes(ZIP)[..12]));
    assert!(cache.join(MARK).is_file());
    assert!(
        t.path()
            .join("state/agy-superpowers.deployed.json")
            .is_file()
    );

    // 写しがあれば落とさない (Codex も同じ写しから)
    let (o, out) = run_step(&t, &sys, Agent::Codex, Mode::Apply { force: false });
    assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(t.path().join("home/.codex/skills/sp-a/SKILL.md").is_file());
    let (o, _) = run_step(&t, &sys, Agent::Agy, Mode::Check);
    assert_eq!(o[0].kind, Kind::Ok, "{o:?}");
}

#[test]
fn refuses_wrong_sha_or_skill_names() {
    // sha256 が合わない
    let t = setup(&pin_json("1.0.0", ZIP2, &["sp-a"]));
    let sys = fake_ps(ZIP, "1.0.0", &["sp-a"], Arc::new(AtomicUsize::new(0)));
    let (o, out) = run_step(&t, &sys, Agent::Agy, Mode::Apply { force: false });
    assert_eq!(o[0].kind, Kind::Failed, "{o:?}\n{out}");
    assert!(o[0].text.contains("SHA-256"), "{o:?}");
    assert!(!t.path().join("home/.gemini/config/skills/sp-a").exists());
    // skill の名前が違う
    let t = setup(&pin_json("1.0.0", ZIP, &["sp-a", "sp-c"]));
    let sys = fake_ps(
        ZIP,
        "1.0.0",
        &["sp-a", "sp-b"],
        Arc::new(AtomicUsize::new(0)),
    );
    let (o, out) = run_step(&t, &sys, Agent::Agy, Mode::Apply { force: false });
    assert_eq!(o[0].kind, Kind::Failed, "{o:?}\n{out}");
    assert!(o[0].text.contains("skills と違う"), "{o:?}");
    assert!(!t.path().join("home/.gemini/config/skills/sp-a").exists());
    let root = Roots::from_home(&t.path().join("home"))
        .local_app_data
        .join("dotfiles/superpowers");
    let left: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().collect();
    assert!(left.is_empty(), "作業の dir も写しも残さない: {left:?}");
}

#[test]
fn upgrade_prunes_old_cache_and_files_but_keeps_unmanaged() {
    let t = setup(&pin_json("1.0.0", ZIP, &["sp-a", "sp-b"]));
    let sys = fake_ps(
        ZIP,
        "1.0.0",
        &["sp-a", "sp-b"],
        Arc::new(AtomicUsize::new(0)),
    );
    let (o, out) = run_step(&t, &sys, Agent::Codex, Mode::Apply { force: false });
    assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
    let skills = t.path().join("home/.codex/skills");
    // ユーザーが置いた同じ名前の skill の、記録の無い違う中身
    t.write("home/.codex/skills/sp-c/SKILL.md", "mine\n");

    t.write(
        &format!("g/dotfiles/{PIN_REL}"),
        &pin_json("2.0.0", ZIP2, &["sp-a", "sp-c"]),
    );
    let sys = fake_ps(
        ZIP2,
        "2.0.0",
        &["sp-a", "sp-c"],
        Arc::new(AtomicUsize::new(0)),
    );
    let (o, out) = run_step(&t, &sys, Agent::Codex, Mode::Apply { force: false });
    assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
    assert!(
        std::fs::read_to_string(skills.join("sp-a/SKILL.md"))
            .unwrap()
            .ends_with("2.0.0\n")
    );
    assert!(!skills.join("sp-b").exists(), "消えた skill を片付ける");
    assert_eq!(
        std::fs::read_to_string(skills.join("sp-c/SKILL.md")).unwrap(),
        "mine\n"
    );
    assert!(
        o.iter().any(|x| x.kind == Kind::Manual),
        "衝突を知らせる: {o:?}"
    );
    let root = Roots::from_home(&t.path().join("home"))
        .local_app_data
        .join("dotfiles/superpowers");
    let names: Vec<String> = std::fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec![format!("2.0.0-{}", &fsutil::sha256_bytes(ZIP2)[..12])]
    );
}
