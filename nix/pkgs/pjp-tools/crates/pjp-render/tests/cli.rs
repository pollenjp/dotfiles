//! `pjp-render` (入口 `pjp render …` が起こす exe) を外から打つ結合のテスト。
//!
//! ## 確かめること
//!
//! - `render` がファイルと標準入力 (`-`) を読み、`--host`・`--visibility`・`--skill-dir` で出し分ける。値の無い `@host`・知らない
//!   オプション・無いファイルは `ERROR: …` を出して終了コード 1
//! - `targets`・`public-export` が metadata の値を 1 行で出す
//! - `check` は通れば何も出さずに 0、落ちれば落ちたファイル・target・host・visibility を出して 1 (ほかのファイルも見る)
//! - `host-features` が group.json の tools と隣の video-offer.json から `--host` の字を出し、無い・読めないファイルは `onePassword`。`--all` は 16 通りの組み合わせ
//! - `build-skill`・`build-public-skills`・`compose-instructions`・`render-rule` が出力を書き、`export-public` が写しを作って
//!   したことを並べる (印が無ければ 1)
//! - `build-skill --entries` が話題ごとの skill を agy の一覧から外し、`agy-list` が一覧の大きさ (上限に近ければ知らせる文も) を出す
//! - `--help` と引数なしは使い方、`--version` は版を出して 0

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const EXE: &str = env!("CARGO_BIN_EXE_pjp-render");
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let p =
            std::env::temp_dir().join(format!("pjp-render-cli-{}-{n}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        // 実体のパス (macOS の /tmp は symlink)。Windows の `\\?\` は外す (`/` 区切りの相対パスをつなぐため)
        let c = std::fs::canonicalize(&p).unwrap();
        let s = c.to_string_lossy().into_owned();
        Tmp(match s.strip_prefix(r"\\?\") {
            Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
            _ => c,
        })
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    run_in(args, None, None)
}

fn run_in(args: &[&str], stdin: Option<&str>, cwd: Option<&Path>) -> Output {
    let mut cmd = Command::new(EXE);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    let mut child = cmd.spawn().unwrap();
    {
        let mut si = child.stdin.take().unwrap();
        if let Some(s) = stdin {
            si.write_all(s.as_bytes()).unwrap();
        }
    }
    child.wait_with_output().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

const DOC: &str = "<!-- @agent: claude -->\nC\n<!-- @else -->\nO\n<!-- @end -->\n<!-- @host: privateSkills -->\nPS\n<!-- @end -->\n<!-- @private -->\nPRIV\n<!-- @end -->\n@SKILL_DIR@/x\n";

#[test]
fn renders_files_and_stdin() {
    let t = Tmp::new("render");
    let f = t.write("doc.md", DOC);
    let f = f.to_str().unwrap();
    let o = run(&[
        "render",
        "--agent",
        "claude",
        "--host",
        "privateSkills",
        "--visibility",
        "private",
        "--skill-dir",
        "/s/",
        f,
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(stdout(&o), "C\nPS\nPRIV\n/s/x\n");

    let o = run_in(
        &[
            "render",
            "--agent",
            "agy",
            "--host",
            "",
            "--visibility",
            "public",
            "-",
        ],
        Some(DOC),
        Some(&t.0),
    );
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(stdout(&o), "O\n@SKILL_DIR@/x\n");

    for (args, want) in [
        (
            vec!["render", "--agent", "claude", "--visibility", "public", f],
            "ホストの値",
        ),
        (
            vec!["render", "--agent", "claude", "--host", "", f],
            "公開範囲",
        ),
        (
            vec!["render", "--agent", "claude", "--host", "foo", f],
            "未知の条件",
        ),
        (vec!["render", "--agent", "nope", f], "未知のエージェント名"),
        (
            vec!["render", "--agent", "claude", "--bogus", f],
            "知らないオプション",
        ),
        (
            vec!["render", "--agent", "claude", "/no/such/file.md"],
            "ファイルが見つかりません",
        ),
        (vec!["render", "--agent"], "値を渡してください"),
        (vec!["nope"], "知らないサブコマンド"),
    ] {
        let o = run(&args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let e = stderr(&o);
        assert!(
            e.starts_with("ERROR: ") && e.contains(want),
            "{args:?}: {e}"
        );
    }
}

#[test]
fn reads_metadata_and_host_features() {
    let t = Tmp::new("meta");
    let s = t.write(
        "SKILL.md",
        "---\nname: x\nmetadata:\n  pjp-targets: claude agy\n  pjp-public-export: true\n---\n",
    );
    let s = s.to_str().unwrap();
    assert_eq!(stdout(&run(&["targets", s])), "claude agy\n");
    assert_eq!(stdout(&run(&["public-export", s])), "true\n");
    let bad = t.write(
        "bad/SKILL.md",
        "---\nmetadata:\n  pjp-public-export: yes\n---\n",
    );
    assert_eq!(
        run(&["public-export", bad.to_str().unwrap()]).status.code(),
        Some(1)
    );

    let g = t.write(
        "group.json",
        r#"{"group":"all","tools":{"onePassword":false,"privateSkills":true,"devTracker":true},"version":2}"#,
    );
    assert_eq!(
        stdout(&run(&["host-features", g.to_str().unwrap()])),
        "privateSkills devTracker\n"
    );
    t.write("video-offer.json", "{\"autoStart\":true}\n");
    assert_eq!(
        stdout(&run(&["host-features", g.to_str().unwrap()])),
        "privateSkills devTracker videoAutoStart\n"
    );
    // 旧い名前のファイルは、新しい名前のファイルが無いときだけ読む
    t.write("old/group.json", "{}");
    t.write("old/claude-video-offer.json", "{\"autoStart\":true}\n");
    let old = t.path("old/group.json");
    let old = || stdout(&run(&["host-features", old.to_str().unwrap()]));
    assert_eq!(old(), "onePassword videoAutoStart\n");
    t.write("old/video-offer.json", "{\"autoStart\":false}\n");
    assert_eq!(old(), "onePassword\n");
    t.write("video-offer.json", "{\"autoStart\":false}\n");
    let none = t.path("none.json");
    assert_eq!(
        stdout(&run(&["host-features", none.to_str().unwrap()])),
        "onePassword\n"
    );
    let all = stdout(&run(&["host-features", "--all"]));
    assert_eq!(all.lines().count(), 16, "{all}");
    assert!(all.starts_with("\nonePassword\n"), "{all}");
    assert!(
        all.ends_with("\nonePassword privateSkills devTracker videoAutoStart\n"),
        "{all}"
    );
}

#[test]
fn checks_files() {
    let t = Tmp::new("check");
    let good = t.write("good.md", DOC);
    let bad = t.write("bad.md", "<!-- @host: devTracker -->\nx\n");
    let o = run(&["check", good.to_str().unwrap()]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(stdout(&o), "");
    let o = run(&["check", bad.to_str().unwrap(), good.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    let e = stderr(&o);
    assert!(
        e.contains("ERROR: EOF: @host ブロックが @end で閉じられていません"),
        "{e}"
    );
    assert!(
        e.contains(&format!(
            "(ファイル: {}, target: claude, host: なし, visibility: private)",
            bad.display()
        )),
        "{e}"
    );
    assert_eq!(e.matches("ERROR:").count(), 1, "{e}");
}

#[test]
fn builds_composes_and_exports() {
    let t = Tmp::new("build");
    t.write(
        "skills/pjp-a/SKILL.md",
        "---\nname: pjp-a\ndescription: a\n---\n<!-- @agent: codex -->\ncodex\n<!-- @end -->\n@SKILL_DIR@\n",
    );
    t.write(
        "skills/pjp-a/references/r.md",
        "<!-- @host: onePassword -->\nop\n<!-- @end -->\n",
    );
    t.write(
        "skills/pjp-b/SKILL.md",
        "---\nname: pjp-b\nmetadata:\n  pjp-targets: claude\n---\nb\n",
    );
    let a = t.path("skills/pjp-a");
    let out = t.path("out");
    let o = run(&[
        "build-public-skills",
        "--agent",
        "codex",
        "--dest",
        out.to_str().unwrap(),
        "--host",
        "onePassword",
        &format!("pjp-a={}", a.display()),
        &format!("pjp-b={}", t.path("skills/pjp-b").display()),
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        std::fs::read_to_string(out.join("pjp-a/SKILL.md")).unwrap(),
        format!(
            "---\nname: pjp-a\ndescription: a\n---\ncodex\n{}\n",
            a.display().to_string().replace('\\', "/")
        )
    );
    assert_eq!(
        std::fs::read_to_string(out.join("pjp-a/references/r.md")).unwrap(),
        "op\n"
    );
    assert!(!out.join("pjp-b").exists());

    let dest = t.path("one");
    let o = run(&[
        "build-skill",
        "--agent",
        "claude",
        "--src",
        a.to_str().unwrap(),
        "--dest",
        dest.to_str().unwrap(),
        "--host",
        "",
        "--skill-dir",
        "/x",
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
        "---\nname: pjp-a\ndescription: a\n---\n/x\n"
    );

    let head = t.write("agents/head/h.md", "# h\n");
    let common = t.write(
        "agents/INSTRUCTIONS.md",
        "<!-- @host: !devTracker -->\nno dt\n<!-- @end -->\n",
    );
    let o = run(&[
        "compose-instructions",
        "--agent",
        "agy",
        "--head",
        head.to_str().unwrap(),
        "--common",
        common.to_str().unwrap(),
        "--host",
        "",
        "--visibility",
        "public",
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(stdout(&o), "# h\n\nno dt\n");

    let rule = t.write(
        "rules/pjp-r.md",
        "# R\n<!-- @agent: agy -->\nagy\n<!-- @end -->\n",
    );
    let o = run(&[
        "render-rule",
        "--agent",
        "agy",
        "--host",
        "",
        rule.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "---\ntrigger: always_on\ndescription: \"R\"\n---\n# R\nagy\n"
    );
    assert_eq!(
        run(&["render-rule", "--agent", "codex", rule.to_str().unwrap()])
            .status
            .code(),
        Some(1)
    );

    t.write(
        "private/pjp-p/SKILL.md",
        "---\nname: pjp-p\nmetadata:\n  pjp-public-export: true\n---\n<!-- @private -->\nsecret\n<!-- @end -->\nbody\n",
    );
    t.write("private/pjp-p/scripts/s.sh", "echo\n");
    let pubdir = t.path("public/pjp-p");
    let o = run(&[
        "export-public",
        "--src",
        t.path("private/pjp-p").to_str().unwrap(),
        "--dest",
        pubdir.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    let s = stdout(&o);
    assert!(s.contains("(render 1・写す 1・消す 0)"), "{s}");
    assert!(
        s.contains("  render: SKILL.md\n") && s.contains("  写す: scripts/s.sh\n"),
        "{s}"
    );
    assert_eq!(
        std::fs::read_to_string(pubdir.join("SKILL.md")).unwrap(),
        "---\nname: pjp-p\n---\n<!-- Generated by pjp render export-public; do not edit directly. -->\n\nbody\n"
    );
    t.write("private/pjp-q/SKILL.md", "---\nname: pjp-q\n---\nq\n");
    let o = run(&[
        "export-public",
        "--src",
        t.path("private/pjp-q").to_str().unwrap(),
        "--dest",
        t.path("public/pjp-q").to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("--force"), "{}", stderr(&o));
}

#[test]
fn keeps_the_agy_list_small() {
    let t = Tmp::new("agy");
    let write = |rel: &str, description: &str| {
        t.write(
            rel,
            &format!(
                "---\nname: pjp-x\ndescription: {description}\nmetadata:\n  pjp-pack: docs\n---\n"
            ),
        )
    };
    write("src/pjp-x/SKILL.md", &"字".repeat(16_000));
    let skills = t.path("skills");
    let build = |entries: &[&str]| {
        let (src, dest) = (t.path("src/pjp-x"), skills.join("pjp-x"));
        let mut args = vec!["build-skill", "--agent", "agy", "--src"];
        args.extend([src.to_str().unwrap(), "--dest", dest.to_str().unwrap()]);
        args.extend(entries);
        let o = run(&args);
        assert!(o.status.success(), "{}", stderr(&o));
        stdout(&run(&["agy-list", skills.to_str().unwrap()]))
    };
    let near = build(&[]);
    assert!(near.starts_with("agy の skill の一覧: 1 本・16"), "{near}");
    assert_eq!(near.lines().count(), 2, "{near}");
    let hidden = build(&["--entries", "docs notion"]);
    assert!(hidden.contains(": 0 本・0 token"), "{hidden}");
    assert_eq!(hidden.lines().count(), 1, "{hidden}");
    assert!(
        t.path("skills/pjp-pack-docs/.agents/skills/pjp-x/SKILL.md")
            .is_file()
    );
}

#[test]
fn prints_usage_and_version() {
    for args in [vec![], vec!["--help"], vec!["render", "--help"]] {
        let o = run(&args);
        assert!(o.status.success(), "{args:?}");
        assert!(stdout(&o).contains("pjp render export-public"), "{args:?}");
    }
    let o = run(&["--version"]);
    assert!(o.status.success());
    assert!(stdout(&o).starts_with("pjp-render "));
}
