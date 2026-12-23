//! skill の dir を 1 つのエージェント向けに出す (`build-skill`・`build-public-skills`) と、共通指示を組み立てる
//! (`compose-instructions`)。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::agent::Agent;
use crate::agy;
use crate::frontmatter;
use crate::host::{Host, Visibility};
use crate::render::{
    Engine, Mode, RenderOptions, canonical, finish, join_rel, read_text, render_file, skill_dir_str,
};

/// skill を出すときの値。
#[derive(Clone, Copy, Debug)]
pub struct BuildOptions<'a> {
    pub agent: Agent,
    pub host: Option<Host>,
    pub visibility: Option<Visibility>,
    /// `@SKILL_DIR@` に入れるパス。None なら `src` の実体のパス
    pub skill_dir: Option<&'a str>,
    /// `@include` の root。None なら `src`
    pub include_root: Option<&'a Path>,
    /// agy 向けだけ: このホストの agy に入口を配る pack の名前 ([`agy::topic`])。None なら、話題ごとの skill も一覧に出す
    pub entries: Option<&'a BTreeSet<String>>,
}

impl<'a> BuildOptions<'a> {
    pub fn new(agent: Agent) -> Self {
        BuildOptions {
            agent,
            host: None,
            visibility: None,
            skill_dir: None,
            include_root: None,
            entries: None,
        }
    }
}

/// 出すファイルの中身。
enum Output {
    Text(String),
    Copy(PathBuf),
}

/// Codex CLI の skill の `agents/openai.yaml` (skill ごとの Codex の設定)。暗黙に選んで呼ばない (`$<名前>` で名指ししたときだけ使う)。
/// Claude Code の `disable-model-invocation: true` に当たる (Codex は frontmatter のその鍵を読まない)。
pub const CODEX_NO_IMPLICIT_YAML: &str = "policy:\n  allow_implicit_invocation: false\n";

/// `src` (`SKILL.md` のある skill の dir) を `dest` へ出す: `SKILL.md` と `references/**/*.md` を render し、`references/` のほかの
/// ファイルと `pjp-env.txt` は写す。条件ブロックで中身が全部消えた `references/**/*.md` は出さず、`dest` の `references/` に残っている、
/// 今回出さないファイルは消す (前に出した、今は要らない文を残さない)。`scripts/`・`assets/` などは写さない (`@SKILL_DIR@` が `src` を指す)。Codex 向けで、`SKILL.md` の
/// frontmatter に `disable-model-invocation: true` があれば、`agents/openai.yaml` ([`CODEX_NO_IMPLICIT_YAML`]) も書く。全部を render
/// してから書くので、render の誤りで `dest` を半端にしない。agy 向けで `opts.entries` があれば、`dest` の親を skill の置き場とみて、
/// [`agy::topic`] の形で出す (入口の dir の中の、この skill の古いものは消す)。
pub fn build_skill(src: &Path, dest: &Path, opts: &BuildOptions) -> Result<(), String> {
    if !src.is_dir() {
        return Err(format!(
            "skill ディレクトリが見つかりません: {}",
            src.display()
        ));
    }
    let skill_md = src.join("SKILL.md");
    if !skill_md.is_file() {
        return Err(format!("SKILL.md が見つかりません: {}", skill_md.display()));
    }
    let skill_dir = match opts.skill_dir {
        Some(s) => s.to_string(),
        None => skill_dir_str(&canonical(src)?),
    };
    let root = opts.include_root.unwrap_or(src);
    let ropts = RenderOptions {
        agent: opts.agent,
        host: opts.host,
        visibility: opts.visibility,
        skill_dir: Some(&skill_dir),
        include_root: Some(root),
    };
    let render = |rel: &str| -> Result<Output, String> {
        render_file(&join_rel(src, rel), &ropts)
            .map(Output::Text)
            .map_err(|e| format!("{rel}: {e}"))
    };

    let mut outputs: Vec<(String, Output)> = vec![("SKILL.md".to_string(), render("SKILL.md")?)];
    if opts.agent == Agent::Codex && frontmatter::disables_model_invocation(&read_text(&skill_md)?)
    {
        outputs.push((
            "agents/openai.yaml".to_string(),
            Output::Text(CODEX_NO_IMPLICIT_YAML.to_string()),
        ));
    }
    if src.join("pjp-env.txt").is_file() {
        outputs.push((
            "pjp-env.txt".to_string(),
            Output::Copy(src.join("pjp-env.txt")),
        ));
    }
    let refs = src.join("references");
    if refs.is_dir() {
        for rel in walk_files(&refs)? {
            let rel = format!("references/{rel}");
            if rel.ends_with(".md") {
                match render(&rel)? {
                    Output::Text(text) if text.is_empty() => {}
                    text => outputs.push((rel, text)),
                }
            } else {
                let from = join_rel(src, &rel);
                outputs.push((rel, Output::Copy(from)));
            }
        }
    }
    if let (Agent::Agy, Some(entries)) = (opts.agent, opts.entries) {
        hide_topic_skill(dest, entries, &mut outputs)?;
    }
    remove_stale_references(dest, &outputs)?;
    write_outputs(dest, outputs)
}

/// `outputs` の `SKILL.md` を [`agy::topic`] の形にし、一覧に戻すための `SKILL.md` を skill の置き場 (`dest` の親) の入口の中に書く。
fn hide_topic_skill(
    dest: &Path,
    entries: &BTreeSet<String>,
    outputs: &mut [(String, Output)],
) -> Result<(), String> {
    let (Some(skills_dir), Some(name)) = (dest.parent(), dest.file_name()) else {
        return Err(format!("skill の置き場が分かりません: {}", dest.display()));
    };
    let name = name.to_string_lossy();
    let Some((_, Output::Text(text))) = outputs.iter_mut().find(|(rel, _)| rel == "SKILL.md")
    else {
        return Ok(());
    };
    let topic = agy::topic(&name, text, skills_dir, entries);
    *text = topic.skill_md;
    agy::remove_listed(skills_dir, &name)?;
    let listed = topic
        .listed
        .into_iter()
        .map(|(rel, text)| (rel, Output::Text(text)))
        .collect();
    write_outputs(skills_dir, listed)
}

/// `dest/references/` の、`outputs` に無いファイル (と、空になった dir) を消す。`references` が symlink なら、先の中身には触らない。
fn remove_stale_references(dest: &Path, outputs: &[(String, Output)]) -> Result<(), String> {
    let refs = dest.join("references");
    if !refs.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    for rel in walk_files(&refs)? {
        let rel = format!("references/{rel}");
        if outputs.iter().any(|(kept, _)| *kept == rel) {
            continue;
        }
        let path = join_rel(dest, &rel);
        std::fs::remove_file(&path)
            .map_err(|e| format!("{} を消せません ({e})", path.display()))?;
        for dir in path.ancestors().skip(1).take_while(|d| *d != dest) {
            // 空でなければ落ちる (残す)
            if std::fs::remove_dir(dir).is_err() {
                break;
            }
        }
    }
    Ok(())
}

/// 出力を `dest` の下に書く。
fn write_outputs(dest: &Path, outputs: Vec<(String, Output)>) -> Result<(), String> {
    for (rel, out) in outputs {
        let to = join_rel(dest, &rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("{} を作れません ({e})", parent.display()))?;
        }
        match out {
            Output::Text(text) => std::fs::write(&to, text)
                .map_err(|e| format!("{} に書けません ({e})", to.display()))?,
            Output::Copy(from) => {
                std::fs::copy(&from, &to).map_err(|e| {
                    format!("{} を {} へ写せません ({e})", from.display(), to.display())
                })?;
            }
        }
    }
    Ok(())
}

/// `dir` の下のファイルの相対パス (`/` 区切り・字の順)。ファイルを指す symlink も入れ、dir を指す symlink はたどらない。
pub(crate) fn walk_files(dir: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    walk(dir, "", &mut out)?;
    out.sort();
    Ok(out)
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("{} を読めません ({e})", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{} を読めません ({e})", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let ty = entry
            .file_type()
            .map_err(|e| format!("{} を読めません ({e})", entry.path().display()))?;
        if ty.is_dir() {
            walk(&entry.path(), &rel, out)?;
        } else if ty.is_file() || (ty.is_symlink() && entry.path().is_file()) {
            out.push(rel);
        }
    }
    Ok(())
}

/// 複数の skill を `dest/<名前>/` へ出す。`metadata.pjp-targets` にエージェントを含まない skill は
/// 出さない。`@SKILL_DIR@` は渡した skill の dir (`/` 区切り)。出した名前を返す。
pub fn build_public_skills(
    dest: &Path,
    skills: &[(String, PathBuf)],
    opts: &BuildOptions,
) -> Result<Vec<String>, String> {
    let mut built = Vec::new();
    for (name, src) in skills {
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
            return Err(format!("skill の名前として使えません: '{name}'"));
        }
        let md = read_text(&src.join("SKILL.md")).map_err(|e| format!("{name}: {e}"))?;
        if !frontmatter::skill_supports_target(&md, opts.agent)
            .map_err(|e| format!("{name}/SKILL.md: {e}"))?
        {
            continue;
        }
        let sd = skill_dir_str(src);
        let one = BuildOptions {
            skill_dir: Some(&sd),
            ..*opts
        };
        build_skill(src, &dest.join(name), &one).map_err(|e| format!("{name}: {e}"))?;
        built.push(name.clone());
    }
    Ok(built)
}

/// 共通指示 (`head` (OS・エージェント別の冒頭) + `common` + 任意で `dev_tracker`) を組み立てて render する (字から。`@include` は
/// 読めない)。各部分の間は空行 1 つ。
pub fn compose_instructions(
    head: &str,
    common: &str,
    dev_tracker: Option<&str>,
    target: Agent,
    host: Host,
) -> Result<String, String> {
    let opts = RenderOptions {
        host: Some(host),
        ..RenderOptions::new(target)
    };
    let mut parts = vec![head, common];
    parts.extend(dev_tracker);
    let mut lines = Vec::new();
    for (i, part) in parts.into_iter().enumerate() {
        if i > 0 {
            lines.push(String::new());
        }
        let mut engine = Engine::new(mode_of(&opts), None);
        lines.extend(engine.render_text(part, None, None, 0)?);
    }
    Ok(finish(lines, None))
}

/// 共通指示をファイルから組み立てて render する。各ファイルは別々に render し (ブロックはファイルの中で閉じる)、`@include` は
/// そのファイルの dir からの相対パスで読む (root は `include_root` か `common` の dir)。
pub fn compose_instructions_files(
    head: &Path,
    common: &Path,
    dev_tracker: Option<&Path>,
    opts: &RenderOptions,
) -> Result<String, String> {
    let root = match opts.include_root {
        Some(r) => r.to_path_buf(),
        None => common
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf(),
    };
    let mut engine = Engine::new(mode_of(opts), None);
    engine.set_root(&root)?;
    let mut files = vec![head, common];
    files.extend(dev_tracker);
    let mut lines = Vec::new();
    for (i, file) in files.into_iter().enumerate() {
        if i > 0 {
            lines.push(String::new());
        }
        let label = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        lines.extend(
            engine
                .render_path(file)
                .map_err(|e| format!("{label}: {e}"))?,
        );
    }
    Ok(finish(lines, opts.skill_dir))
}

fn mode_of(opts: &RenderOptions) -> Mode {
    Mode::Full {
        agent: opts.agent,
        host: opts.host,
        visibility: opts.visibility,
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - build-skill が SKILL.md・references/**・pjp-env.txt だけを出し (.md は render、ほかは写す)、scripts/・assets/ を写さない。
    //!   `@SKILL_DIR@` は既定で src の実体のパス。render に誤りがあれば何も書かない
    //! - 条件で中身が全部消えた references の .md は出さない。前に出したもの (条件が on だったとき・元から消えたもの) は dest から消し、
    //!   空になった dir も残さない。references の外と、symlink の references の先には触らない
    //! - Codex 向けにだけ、`disable-model-invocation: true` の skill に `agents/openai.yaml` (暗黙に呼ばない) を書く
    //! - build-public-skills が pjp-targets にエージェントを含まない skill を出さず、`@SKILL_DIR@` に渡した dir を入れる
    //! - agy 向けに入口のある pack を渡すと、話題ごとの skill に印を足し、入口の dir の中に一覧に戻すための SKILL.md を書く (入口が変われば
    //!   前のものを消す)。渡さなければ・ほかのエージェント向けなら、そのまま出す
    //! - compose-instructions (字・ファイル) が冒頭・共通・Dev Tracker の節を空行 1 つでつなぎ、ホストの値で出し分ける。ファイルの
    //!   ときは各ファイルの `@include` を読む

    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn builds_a_skill() {
        let t = TempDir::new("build-skill");
        t.write(
            "src/pjp-x/SKILL.md",
            "---\nname: pjp-x\ndescription: d\n---\n\n<!-- @agent: agy -->\nAGY\n<!-- @end -->\n@SKILL_DIR@/scripts/a.sh\n<!-- @include: references/_part.md -->\n",
        );
        t.write(
            "src/pjp-x/references/_part.md",
            "part for <!-- not a directive -->\n",
        );
        t.write(
            "src/pjp-x/references/sub/b.md",
            "<!-- @host: devTracker -->\nDT\n<!-- @end -->\nb\n",
        );
        t.write("src/pjp-x/references/img.svg", "<svg/>");
        t.write("src/pjp-x/pjp-env.txt", "FOO\n");
        t.write("src/pjp-x/scripts/a.sh", "echo\n");
        t.write("src/pjp-x/assets/x.txt", "x\n");
        let src = t.path().join("src/pjp-x");
        let dest = t.path().join("dest/pjp-x");
        let opts = BuildOptions {
            host: Some(Host::parse_list("devTracker").unwrap()),
            ..BuildOptions::new(Agent::Agy)
        };
        build_skill(&src, &dest, &opts).unwrap();
        let real = skill_dir_str(&canonical(&src).unwrap());
        assert_eq!(
            std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
            format!(
                "---\nname: pjp-x\ndescription: d\n---\n\nAGY\n{real}/scripts/a.sh\npart for <!-- not a directive -->\n"
            )
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("references/sub/b.md")).unwrap(),
            "DT\nb\n"
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("references/img.svg")).unwrap(),
            "<svg/>"
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("pjp-env.txt")).unwrap(),
            "FOO\n"
        );
        assert!(!dest.join("scripts").exists());
        assert!(!dest.join("assets").exists());

        // references の render に誤りがあれば、どれも書かない
        t.write("src/pjp-y/SKILL.md", "ok\n");
        t.write("src/pjp-y/references/bad.md", "<!-- @agent: foo -->\n");
        let dest_y = t.path().join("dest/pjp-y");
        let e = build_skill(&t.path().join("src/pjp-y"), &dest_y, &opts).unwrap_err();
        assert!(e.starts_with("references/bad.md: 1 行目"), "{e}");
        assert!(!dest_y.exists());
        // @host があるのにホストの値が無ければ誤り
        let e = build_skill(&src, &dest, &BuildOptions::new(Agent::Agy)).unwrap_err();
        assert!(e.contains("ホストの値"), "{e}");
    }

    #[test]
    fn hides_topic_skills_from_the_agy_list() {
        let t = TempDir::new("build-topic");
        t.write(
            "src/SKILL.md",
            "---\nname: pjp-x\ndescription: d\nmetadata:\n  pjp-pack: notion docs\n---\nbody\n",
        );
        let build = |agent: Agent, entries: &[&str]| {
            let entries: BTreeSet<String> = entries.iter().map(|s| s.to_string()).collect();
            let opts = BuildOptions {
                entries: Some(&entries),
                ..BuildOptions::new(agent)
            };
            let dir = t.path().join(agent.as_str());
            for entry in ["pjp-pack-notion", "pjp-pack-docs"] {
                std::fs::create_dir_all(dir.join(entry)).unwrap();
            }
            build_skill(&t.path().join("src"), &dir.join("pjp-x"), &opts).unwrap();
            let md = std::fs::read_to_string(dir.join("pjp-x/SKILL.md")).unwrap();
            (
                frontmatter::disables_model_invocation(&md),
                walk_files(&dir).unwrap(),
            )
        };
        let own = "pjp-x/SKILL.md";
        let listed = |pack: &str| format!("pjp-pack-{pack}/.agents/skills/pjp-x/SKILL.md");
        assert_eq!(
            build(Agent::Agy, &["notion", "docs"]),
            (
                true,
                vec![listed("docs"), listed("notion"), own.to_string()]
            )
        );
        assert_eq!(
            build(Agent::Agy, &["docs"]),
            (true, vec![listed("docs"), own.to_string()])
        );
        assert_eq!(build(Agent::Agy, &[]), (false, vec![own.to_string()]));
        assert_eq!(
            build(Agent::Claude, &["docs"]),
            (false, vec![own.to_string()])
        );
    }

    #[test]
    fn leaves_out_references_emptied_by_conditions() {
        let t = TempDir::new("build-empty");
        t.write("src/SKILL.md", "body\n");
        t.write(
            "src/references/auto/start.md",
            "<!-- @host: videoAutoStart -->\nauto\n<!-- @end -->\n",
        );
        t.write("src/references/base.md", "base\n");
        let (src, dest) = (t.path().join("src"), t.path().join("dest"));
        let build = |host: &str| {
            let opts = BuildOptions {
                host: Some(Host::parse_list(host).unwrap()),
                ..BuildOptions::new(Agent::Claude)
            };
            build_skill(&src, &dest, &opts).unwrap();
            walk_files(&dest).unwrap()
        };
        let on = ["SKILL.md", "references/auto/start.md", "references/base.md"];
        assert_eq!(build("videoAutoStart"), on);
        // on から off に変えると、前に出したものを dir ごと消す。元から消えた references も残さない
        t.write("dest/references/gone.md", "old\n");
        t.write("dest/mine.txt", "mine\n");
        let off = ["SKILL.md", "mine.txt", "references/base.md"];
        assert_eq!(build(""), off);
        assert!(!dest.join("references/auto").exists());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_clean_through_a_linked_references_dir() {
        let t = TempDir::new("build-link");
        t.write("src/SKILL.md", "body\n");
        t.write("elsewhere/keep.md", "keep\n");
        t.write("dest/SKILL.md", "old\n");
        std::os::unix::fs::symlink(t.path().join("elsewhere"), t.path().join("dest/references"))
            .unwrap();
        let opts = BuildOptions::new(Agent::Claude);
        build_skill(&t.path().join("src"), &t.path().join("dest"), &opts).unwrap();
        assert!(t.path().join("elsewhere/keep.md").is_file());
    }

    #[test]
    fn writes_codex_openai_yaml_for_skills_without_model_invocation() {
        let t = TempDir::new("build-dmi");
        t.write(
            "src/pjp-manual/SKILL.md",
            "---\nname: pjp-manual\ndescription: d\ndisable-model-invocation: true # 手で呼ぶ\n---\nbody\n",
        );
        t.write(
            "src/pjp-auto/SKILL.md",
            "---\nname: pjp-auto\ndescription: d\n---\nbody\n",
        );
        for (agent, want) in [
            (Agent::Codex, true),
            (Agent::Claude, false),
            (Agent::Agy, false),
        ] {
            let dest = t.path().join(format!("out-{agent}"));
            build_skill(
                &t.path().join("src/pjp-manual"),
                &dest.join("pjp-manual"),
                &BuildOptions::new(agent),
            )
            .unwrap();
            build_skill(
                &t.path().join("src/pjp-auto"),
                &dest.join("pjp-auto"),
                &BuildOptions::new(agent),
            )
            .unwrap();
            let yaml = dest.join("pjp-manual/agents/openai.yaml");
            assert_eq!(yaml.is_file(), want, "{agent}");
            if want {
                assert_eq!(
                    std::fs::read_to_string(yaml).unwrap(),
                    "policy:\n  allow_implicit_invocation: false\n"
                );
            }
            assert!(!dest.join("pjp-auto/agents").exists(), "{agent}");
        }
    }

    #[test]
    fn builds_public_skills_for_targets() {
        let t = TempDir::new("build-public");
        t.write("s/pjp-all/SKILL.md", "all @SKILL_DIR@\n");
        t.write(
            "s/pjp-claude/SKILL.md",
            "---\nname: pjp-claude\nmetadata:\n  pjp-targets: claude\n---\nc\n",
        );
        let skills = vec![
            ("pjp-all".to_string(), t.path().join("s/pjp-all")),
            ("pjp-claude".to_string(), t.path().join("s/pjp-claude")),
        ];
        let dest = t.path().join("out");
        let built = build_public_skills(&dest, &skills, &BuildOptions::new(Agent::Codex)).unwrap();
        assert_eq!(built, vec!["pjp-all".to_string()]);
        assert_eq!(
            std::fs::read_to_string(dest.join("pjp-all/SKILL.md")).unwrap(),
            format!("all {}\n", skill_dir_str(&t.path().join("s/pjp-all")))
        );
        assert!(!dest.join("pjp-claude").exists());
        let bad = vec![("../x".to_string(), t.path().join("s/pjp-all"))];
        assert!(build_public_skills(&dest, &bad, &BuildOptions::new(Agent::Codex)).is_err());
    }

    #[test]
    fn composes_instructions() {
        let common = "<!-- @host: onePassword -->\nA\n<!-- @else -->\nB\n<!-- @end -->\n";
        let on =
            compose_instructions("# h\n", common, None, Agent::Claude, Host::FALLBACK).unwrap();
        let off = compose_instructions(
            "# h\n",
            common,
            Some("## dt\n"),
            Agent::Claude,
            Host::default(),
        )
        .unwrap();
        assert_eq!(on, "# h\n\nA\n");
        assert_eq!(off, "# h\n\nB\n\n## dt\n");

        let t = TempDir::new("compose");
        let head = t.write(
            "agents/head/linux-claude.md",
            "# head\n<!-- @include: ../shared/note.md -->\n",
        );
        t.write(
            "agents/shared/note.md",
            "<!-- @private -->\nprivate note\n<!-- @else -->\npublic note\n<!-- @end -->\n",
        );
        let common = t.write("agents/INSTRUCTIONS.md", "common\n");
        let dt = t.write("agents/INSTRUCTIONS.dev-tracker.md", "\n\ndev tracker\n");
        let opts = RenderOptions {
            host: Some(Host::default()),
            visibility: Some(Visibility::Public),
            ..RenderOptions::new(Agent::Codex)
        };
        assert_eq!(
            compose_instructions_files(&head, &common, Some(&dt), &opts).unwrap(),
            "# head\npublic note\n\ncommon\n\ndev tracker\n"
        );
        let e = compose_instructions_files(&head, &common, None, &RenderOptions::new(Agent::Codex))
            .unwrap_err();
        assert!(e.starts_with("linux-claude.md: "), "{e}");
    }
}
