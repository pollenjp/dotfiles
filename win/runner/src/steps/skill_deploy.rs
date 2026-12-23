//! 3 エージェント (`claude`・`agy`・`codex`) 向けの skill 実体ビルド配置と安全な移行・掃除。
//!
//! 共通契約:
//! - `SKILL.md` の `metadata.pjp-targets` に対象エージェントを含まない skill は配置しない (以前配置していれば掃除する)
//! - 例外: `agent == Agent::Claude` かつ `<src>/.claude-plugin/plugin.json` が存在する skill だけは、
//!   Claude Code が plugin 本体ファイル群を必要とするためディレクトリごと junction で張る
//! - 通常 skill: `<dest_skills>/<name>/` を実体ディレクトリとして作成し、レンダリング済みの `SKILL.md`・
//!   `references/**` (`.md` はレンダリングし、条件で中身が全部消えたものは置かない。その他は生コピー)・`pjp-env.txt` (あればコピー) だけを実体ファイルとして書く
//!   (`scripts/`・`assets/`・`rust/`・`tests/` 等はコピーせず `@SKILL_DIR@` で正本ディレクトリを参照させる)。render は
//!   pjp-render の `render_file` で、`@host` はこのホストの値、`@private` は呼ぶ手順が渡す公開範囲 (private な正本の手順は private、
//!   dotfiles と agent-skills の手順は public)、`@include` は skill の dir の中だけを読む
//! - `agy` 向けでは、入口 (`pjp-pack-<pack>`) を配る pack の skill に印を足して agy の一覧から外し、一覧に戻すための小さな `SKILL.md` を入口の
//!   dir の中に置く (pjp-render の `agy::topic`)
//! - 移行時の安全な置き換え: 以前張っていた自管理 junction / symlink があれば、**リンク先の実体ディレクトリの中身を
//!   絶対に消さずリンク自体だけを `remove_link` で外して**実体ディレクトリへ置き換える
//! - 管理記録 (`Linker::records`) に無い未管理ファイルや、外部を指すリンクには一切触らない
//! - そのまま写す形 ([`sync_skills_verbatim`]。superpowers のように dotfiles の外の skill を配る手順が使う): `metadata.pjp-targets` を見ず、
//!   skill の dir の全部のファイルを中身を変えずに実体ファイルとして書く (junction は張らない)。移行・記録・掃除は上と同じ

use super::Mode;
use super::agy_files::entry_packs;
use super::linker::Linker;
use crate::agent_render::{self, Agent, RenderOptions, Visibility, agy};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::link::{is_link, link_target, remove_link, same_path};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// 配り方: 対象エージェント向けに展開するか、中身を変えずに写すか
#[derive(Clone, Copy)]
enum Style {
    Render(Agent, Visibility),
    Verbatim,
}

/// `src_root/skills/*` を対象エージェント `agent` 向け・公開範囲 `visibility` (`@private`) で展開して `dest_skills` へ配置し、不要な
/// 管理対象を掃除する。
pub fn sync_skills(
    ctx: &mut Ctx,
    w: &mut Linker,
    agent: Agent,
    visibility: Visibility,
    src_root: &Path,
    dest_skills: &Path,
) {
    sync_with(
        ctx,
        w,
        Style::Render(agent, visibility),
        src_root,
        dest_skills,
    );
}

/// `src_root/skills/*` (SKILL.md のある dir) の全部のファイルを、中身を変えずに `dest_skills` へ写し、不要な管理対象を掃除する
/// (dotfiles の外の skill。`metadata.pjp-targets` は見ない)。
pub fn sync_skills_verbatim(ctx: &mut Ctx, w: &mut Linker, src_root: &Path, dest_skills: &Path) {
    sync_with(ctx, w, Style::Verbatim, src_root, dest_skills);
}

fn sync_with(ctx: &mut Ctx, w: &mut Linker, style: Style, src_root: &Path, dest_skills: &Path) {
    if is_link(dest_skills) {
        w.skip(
            ctx,
            format!(
                "skills ({} がリンク。手でつないだ場所なので触らない)",
                dest_skills.display()
            ),
        );
        return;
    }

    let mut kept_files: HashSet<PathBuf> = HashSet::new();
    let mut kept_plugin_links: HashSet<String> = HashSet::new();
    // 描けなかった skill の名前。前に配ったものを残す (掃除が、消えた skill とみなして消さないようにする)
    let mut broken: HashSet<String> = HashSet::new();
    // agy に入口を配る pack (その pack の skill は agy の一覧から外す)
    let packs = match style {
        Style::Render(Agent::Agy, _) => entry_packs(ctx),
        _ => BTreeSet::new(),
    };

    let src_dir = src_root.join("skills");
    if let Ok(entries) = std::fs::read_dir(&src_dir) {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();

        for name in names {
            if name == "README.md" {
                continue;
            }
            let skill_src = src_dir.join(&name);
            if !skill_src.is_dir() {
                continue;
            }
            let label = format!("skills/{name}");
            if let Some(why) = w.skip_reason("skills", &name) {
                ctx.say(format!("張らない ({why}): {label}"));
                continue;
            }
            let dest_dir = dest_skills.join(&name);
            let skill_md_path = skill_src.join("SKILL.md");
            if !skill_md_path.is_file() {
                continue;
            }
            let skill_md_raw = match std::fs::read_to_string(&skill_md_path) {
                Ok(s) => s,
                Err(e) => {
                    broken.insert(name.clone());
                    w.fail(ctx, format!("{label}/SKILL.md が読めない ({e})"));
                    continue;
                }
            };
            if let Style::Render(agent, _) = style {
                let supports = match agent_render::skill_supports_target(&skill_md_raw, agent) {
                    Ok(b) => b,
                    Err(e) => {
                        broken.insert(name.clone());
                        w.fail(ctx, format!("{label}/SKILL.md: {e}"));
                        continue;
                    }
                };
                if !supports {
                    continue;
                }
            }

            let is_claude_plugin = matches!(style, Style::Render(Agent::Claude, _))
                && skill_src
                    .join(".claude-plugin")
                    .join("plugin.json")
                    .is_file();

            if is_claude_plugin {
                // 以前通常 skill として管理していた実体ファイルがあれば先に消して junction に戻す
                if !is_link(&dest_dir)
                    && dest_dir.is_dir()
                    && has_recorded_files_under(w, &dest_dir)
                {
                    if remove_recorded_tree(ctx, w, &dest_dir, dest_skills, &label) {
                        w.link_dir(ctx, &skill_src, &dest_dir, &label);
                        kept_plugin_links.insert(name);
                    }
                } else {
                    w.link_dir(ctx, &skill_src, &dest_dir, &label);
                    kept_plugin_links.insert(name);
                }
                continue;
            }

            // 通常 skill: 移行時の旧 junction / symlink の安全な置き換え
            if let Some(target) = link_target(&dest_dir) {
                if !w.is_ours_for_kind(&target, Some("skills")) && !w.adoptable(&target) {
                    w.skip(
                        ctx,
                        format!("{label} (別のリンクがある: -> {})", target.display()),
                    );
                    continue;
                }
                match w.mode {
                    Mode::Check => {
                        ctx.say(format!(
                            "実体展開へ移行する (apply で): {label} (旧リンク -> {} を外す)",
                            target.display()
                        ));
                        w.tally.updated += 1;
                        continue;
                    }
                    Mode::DryRun { .. } => {
                        ctx.say(format!(
                            "[dry-run] 実体展開へ移行する: {label} (旧リンク -> {} を外す)",
                            target.display()
                        ));
                        w.tally.updated += 1;
                        continue;
                    }
                    Mode::Apply { .. } => {
                        if let Err(e) = remove_link(&dest_dir) {
                            broken.insert(name.clone());
                            w.fail(ctx, format!("{label} の旧リンクを外せない ({e})"));
                            continue;
                        }
                        ctx.say(format!(
                            "旧リンクを外しました (リンク先は保持): {label} (-> {})",
                            target.display()
                        ));
                    }
                }
            } else if dest_dir.symlink_metadata().is_ok() && !dest_dir.is_dir() {
                w.skip(ctx, format!("{label} (ファイルが既にある)"));
                continue;
            }

            let Style::Render(agent, visibility) = style else {
                // そのまま写す: skill の dir の全部のファイル
                let mut files = Vec::new();
                if let Err(e) = collect_files(&skill_src, &skill_src, &mut files) {
                    broken.insert(name.clone());
                    w.fail(ctx, format!("{label} が読めない ({e})"));
                    continue;
                }
                let mut planned: Vec<(PathBuf, Vec<u8>, String)> = Vec::new();
                let mut failed = false;
                for rel in files {
                    let file_label =
                        format!("{label}/{}", rel.to_string_lossy().replace('\\', "/"));
                    match std::fs::read(skill_src.join(&rel)) {
                        Ok(bytes) => planned.push((dest_dir.join(&rel), bytes, file_label)),
                        Err(e) => {
                            broken.insert(name.clone());
                            w.fail(ctx, format!("{file_label} が読めない ({e})"));
                            failed = true;
                            break;
                        }
                    }
                }
                if failed {
                    continue;
                }
                for (dest_file, bytes, file_label) in planned {
                    w.copy_bytes(ctx, &bytes, &dest_file, &file_label);
                    kept_files.insert(dest_file);
                }
                continue;
            };

            // レンダリングと配置対象の収集 (`@host` はこのホストの [tools] の値、`@private` は手順の公開範囲で出し分け、`@include` は
            // skill の dir の中だけを読む)
            let skill_dir = agent_render::skill_dir_str(&skill_src);
            let opts = RenderOptions {
                agent,
                host: Some(agent_render::host_of(&ctx.host)),
                visibility: Some(visibility),
                skill_dir: Some(&skill_dir),
                include_root: Some(&skill_src),
            };
            let rendered_skill_md = match agent_render::render_file(&skill_md_path, &opts) {
                Ok(s) => s,
                Err(e) => {
                    broken.insert(name.clone());
                    w.fail(ctx, format!("{label}/SKILL.md の展開に失敗 ({e})"));
                    continue;
                }
            };

            let mut planned: Vec<(PathBuf, Vec<u8>, String)> = Vec::new();
            let topic = agy::topic(&name, &rendered_skill_md, dest_skills, &packs);
            planned.push((
                dest_dir.join("SKILL.md"),
                topic.skill_md.into_bytes(),
                format!("{label}/SKILL.md"),
            ));
            for (rel, text) in topic.listed {
                let dest_file = join_segments(dest_skills, &rel);
                planned.push((dest_file, text.into_bytes(), format!("skills/{rel}")));
            }

            let env_src = skill_src.join("pjp-env.txt");
            if env_src.is_file() {
                match std::fs::read(&env_src) {
                    Ok(bytes) => planned.push((
                        dest_dir.join("pjp-env.txt"),
                        bytes,
                        format!("{label}/pjp-env.txt"),
                    )),
                    Err(e) => {
                        broken.insert(name.clone());
                        w.fail(ctx, format!("{label}/pjp-env.txt が読めない ({e})"));
                        continue;
                    }
                }
            }

            let refs_src = skill_src.join("references");
            if refs_src.is_dir() {
                let mut ref_files = Vec::new();
                if let Err(e) = collect_files(&refs_src, &refs_src, &mut ref_files) {
                    broken.insert(name.clone());
                    w.fail(ctx, format!("{label}/references が読めない ({e})"));
                    continue;
                }
                let mut ref_failed = false;
                for rel in ref_files {
                    let src_file = refs_src.join(&rel);
                    let dest_file = dest_dir.join("references").join(&rel);
                    let file_label = format!(
                        "{label}/references/{}",
                        rel.to_string_lossy().replace('\\', "/")
                    );
                    if src_file
                        .extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
                    {
                        match agent_render::render_file(&src_file, &opts) {
                            Ok(text) if text.is_empty() => {}
                            Ok(text) => planned.push((dest_file, text.into_bytes(), file_label)),
                            Err(e) => {
                                broken.insert(name.clone());
                                w.fail(ctx, format!("{file_label} の展開に失敗 ({e})"));
                                ref_failed = true;
                                break;
                            }
                        }
                    } else {
                        match std::fs::read(&src_file) {
                            Ok(bytes) => planned.push((dest_file, bytes, file_label)),
                            Err(e) => {
                                broken.insert(name.clone());
                                w.fail(ctx, format!("{file_label} が読めない ({e})"));
                                ref_failed = true;
                                break;
                            }
                        }
                    }
                }
                if ref_failed {
                    continue;
                }
            }

            for (dest_file, bytes, file_label) in planned {
                w.copy_bytes(ctx, &bytes, &dest_file, &file_label);
                kept_files.insert(dest_file);
            }
        }
    }

    prune_deployed_files(ctx, w, dest_skills, &kept_files, &broken);
    prune_old_links(ctx, w, dest_skills, &kept_plugin_links);
}

/// `dir` 配下の全ファイルを相対パスで再帰収集 (ソート済み)。
fn collect_files(base: &Path, cur: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(cur)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let ty = entry.file_type()?;
        if ty.is_dir() {
            collect_files(base, &path, out)?;
        } else if (ty.is_file() || ty.is_symlink())
            && let Ok(rel) = path.strip_prefix(base)
        {
            out.push(rel.to_path_buf());
        }
    }
    Ok(())
}

/// `w.records` の中に `dir` 配下の管理ファイルが 1 つでもあるか。
fn has_recorded_files_under(w: &Linker, dir: &Path) -> bool {
    w.records.keys().into_iter().any(|k| {
        let p = PathBuf::from(k);
        p.strip_prefix(dir).is_ok()
    })
}

/// `dir` 配下の管理記録にあるファイルを消し、空になったディレクトリを掃除する。
fn remove_recorded_tree(
    ctx: &mut Ctx,
    w: &mut Linker,
    dir: &Path,
    stop_at: &Path,
    label: &str,
) -> bool {
    let keys: Vec<String> = w
        .records
        .keys()
        .into_iter()
        .filter(|k| Path::new(k).strip_prefix(dir).is_ok())
        .collect();
    for key in keys {
        let p = PathBuf::from(&key);
        if p.is_file() && !is_link(&p) {
            if w.mode.writes() {
                if let Err(e) = std::fs::remove_file(&p) {
                    w.fail(ctx, format!("{label}: {} を消せない ({e})", p.display()));
                    return false;
                }
                w.records.remove(&key);
            } else {
                w.records_dirty = true;
            }
        } else if w.mode.writes() {
            w.records.remove(&key);
        } else {
            w.records_dirty = true;
        }
    }
    if w.mode.writes() {
        prune_empty_dirs(dir, stop_at);
    }
    true
}

/// 配ったファイル (skill の置き場からの相対) が、どの skill のものか。入口の dir の中の、一覧に戻すための `SKILL.md` は、その中の skill のもの。
fn owner(rel: &Path) -> Option<String> {
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let inside = agy::PACK_SKILLS_DIR.split('/').count() + 1;
    let slot = format!("{}/", agy::PACK_SKILLS_DIR);
    let first = parts.first()?;
    if first.starts_with(agy::ENTRY_PREFIX) && parts[1..].join("/").starts_with(&slot) {
        return parts.get(inside).cloned();
    }
    Some(first.clone())
}

/// `dest_skills` 配下の管理記録にあるファイルのうち、`kept_files` に無いものを掃除する (`broken` の skill のものは、記録も残して触らない)。
fn prune_deployed_files(
    ctx: &mut Ctx,
    w: &mut Linker,
    dest_skills: &Path,
    kept_files: &HashSet<PathBuf>,
    broken: &HashSet<String>,
) {
    let mut keys = w.records.keys();
    keys.sort();
    for key in keys {
        let dest = PathBuf::from(&key);
        let Ok(rel) = dest.strip_prefix(dest_skills) else {
            continue;
        };
        if kept_files.contains(&dest) || owner(rel).is_some_and(|name| broken.contains(&name)) {
            continue;
        }
        let label = format!("skills/{}", rel.to_string_lossy().replace('\\', "/"));
        if !dest.exists() || is_link(&dest) {
            if w.mode.writes() {
                w.records.remove(&key);
            } else {
                w.records_dirty = true;
            }
            continue;
        }
        let recorded = w.records.get(&key).map(str::to_string);
        match fsutil::sha256_file(&dest) {
            Ok(have) if recorded.as_deref() == Some(have.as_str()) => {
                match w.mode {
                    Mode::Check => ctx.say(format!("消す (apply で): {label} (対象外・削除済み)")),
                    Mode::DryRun { .. } => ctx.say(format!("[dry-run] 消す: {label}")),
                    Mode::Apply { .. } => {
                        if let Err(e) = std::fs::remove_file(&dest) {
                            w.fail(ctx, format!("{label} を消せない ({e})"));
                            continue;
                        }
                        w.records.remove(&key);
                        if let Some(parent) = dest.parent() {
                            prune_empty_dirs(parent, dest_skills);
                        }
                        ctx.say(format!("消しました: {label}"));
                    }
                }
                w.tally.removed += 1;
            }
            Ok(_) => {
                w.skip(
                    ctx,
                    format!("{label} (対象外・削除済みだが Windows 側で変わっている。残す)"),
                );
                if w.mode.writes() {
                    w.records.remove(&key);
                } else {
                    w.records_dirty = true;
                }
            }
            Err(e) => w.fail(ctx, format!("{label} が読めない ({e})")),
        }
    }
}

/// `dest_skills` 直下の自管理 junction/symlink のうち、`kept_plugin_links` に無いものを外す (リンク先は消さない)。
fn prune_old_links(
    ctx: &mut Ctx,
    w: &mut Linker,
    dest_skills: &Path,
    kept_plugin_links: &HashSet<String>,
) {
    let Ok(entries) = std::fs::read_dir(dest_skills) else {
        return;
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in names {
        if kept_plugin_links.contains(&name) {
            continue;
        }
        let dest = dest_skills.join(&name);
        let Some(target) = link_target(&dest) else {
            continue;
        };
        if !w.is_ours_for_kind(&target, Some("skills")) {
            continue;
        }
        let label = format!("skills/{name}");
        match w.mode {
            Mode::Check => ctx.say(format!(
                "外す (apply で): {label} (旧リンク -> {})",
                target.display()
            )),
            Mode::DryRun { .. } => ctx.say(format!("[dry-run] 外す: {label}")),
            Mode::Apply { .. } => {
                if let Err(e) = remove_link(&dest) {
                    w.fail(ctx, format!("{label} のリンクを外せない ({e})"));
                    continue;
                }
                ctx.say(format!("外しました: {label} (先は残す)"));
            }
        }
        w.tally.removed += 1;
    }
}

/// `start` から `stop_at` の手前まで、空ディレクトリを順に削除する。
pub(crate) fn prune_empty_dirs(start: &Path, stop_at: &Path) {
    let mut cur = start.to_path_buf();
    while !same_path(&cur, stop_at) && cur.starts_with(stop_at) {
        if std::fs::remove_dir(&cur).is_err() {
            break;
        }
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent.to_path_buf();
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 通常 skill は SKILL.md・references/**・pjp-env.txt のみ実体展開され (@SKILL_DIR@ と条件ブロック展開)、scripts/ はコピーされない。
    //!   条件で中身が全部消えた references の .md は置かない
    //! - metadata.pjp-targets に対象エージェントを含まない skill は配置されない
    //! - Claude plugin (.claude-plugin/plugin.json) は Claude 向けのみ junction を張り、agy/codex 向けは通常実体展開される
    //! - 移行時に旧自管理 junction があれば、リンク先の中身を一切消さずリンクだけ外して実体展開へ置き換える
    //! - 描けなかった skill (条件の名前を知らない古い runner で流したときなど) は失敗にして、前に配ったものを全部残す (agy の入口の中の、
    //!   一覧に戻すための SKILL.md も、その skill のものとして数える)
    //! - 上流から消えた管理対象は掃除され、ユーザー手動の実体や外部リンクには一切触らない

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::link::create_junction;
    use crate::manifest::Roots;
    use crate::record::Records;
    use crate::steps::linker::Source;
    use crate::testutil::{FakeSys, TempDir, fake_mklink};

    #[test]
    fn owner_of_a_copy_inside_an_entry_is_the_skill() {
        for (rel, want) in [
            ("pjp-a/references/b.md", "pjp-a"),
            ("pjp-pack-x/SKILL.md", "pjp-pack-x"),
            ("pjp-pack-x/.agents/skills/pjp-a/SKILL.md", "pjp-a"),
            ("pjp-a/.agents/skills/pjp-b/SKILL.md", "pjp-a"),
        ] {
            let rel = join_segments(Path::new(""), rel);
            assert_eq!(owner(&rel).as_deref(), Some(want), "{}", rel.display());
        }
    }

    #[test]
    fn builds_real_files_migrates_junction_safely_and_prunes() {
        let t = TempDir::new("skill-deploy");
        let src_root = t.path().join("src");
        t.write(
            "src/skills/pjp-demo/SKILL.md",
            "---\nname: pjp-demo\ndescription: demo\n---\n\n<!-- @agent: agy -->\nAGY_ONLY\n<!-- @else -->\nOTHER\n<!-- @end -->\n\nrun: @SKILL_DIR@/scripts/run.sh\n",
        );
        t.write(
            "src/skills/pjp-demo/references/sub.md",
            "ref: @SKILL_DIR@/scripts/run.sh\n",
        );
        t.write("src/skills/pjp-demo/references/data.json", "{\"a\":1}\n");
        t.write(
            "src/skills/pjp-demo/references/auto.md",
            "<!-- @host: videoAutoStart -->\nauto\n<!-- @end -->\n",
        );
        t.write("src/skills/pjp-demo/pjp-env.txt", "FOO=1\n");
        t.write("src/skills/pjp-demo/scripts/run.sh", "echo hi\n");

        t.write(
            "src/skills/pjp-claude-only/SKILL.md",
            "---\nname: pjp-claude-only\ndescription: c\nmetadata:\n  pjp-targets: claude\n---\n",
        );
        t.write(
            "src/skills/pjp-plug/SKILL.md",
            "---\nname: pjp-plug\ndescription: p\n---\n",
        );
        t.write(
            "src/skills/pjp-plug/.claude-plugin/plugin.json",
            "{\"name\":\"pjp-plug\"}\n",
        );

        let dest_root = t.path().join("dest");
        let dest_skills = dest_root.join("skills");
        std::fs::create_dir_all(&dest_skills).unwrap();

        // 移行前の旧 junction とユーザー手動の外部 skill を置いておく
        let sys = FakeSys::new(|c| fake_mklink(c).expect("mklink だけ"));
        create_junction(
            &sys,
            &dest_skills.join("pjp-demo"),
            &src_root.join("skills").join("pjp-demo"),
        )
        .unwrap();
        t.write("dest/skills/user-manual/SKILL.md", "keep me\n");

        let rec_path = t.path().join("rec.json");
        let run_once = |agent: Agent, mode: Mode| {
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            let records = Records::load(&rec_path).unwrap();
            let src = Source {
                root: src_root.clone(),
                prev: None,
                foreign_suffix: None,
                kinds: &[],
                skip_skills: Vec::new(),
                select: None,
                origin: "clone",
                absorb: "src",
                step: "test",
            };
            let mut w = Linker::new(src, dest_root.clone(), mode, records);
            sync_skills(
                &mut ctx,
                &mut w,
                agent,
                Visibility::Private,
                &src_root,
                &dest_skills,
            );
            w.finish(&mut ctx, &rec_path, None)
        };

        // agy 向け apply: 旧 junction を安全に外して実体展開 (pjp-claude-only は除外、pjp-plug も実体)
        let _ = run_once(Agent::Agy, Mode::Apply { force: false });
        assert!(!is_link(&dest_skills.join("pjp-demo")));
        let md = std::fs::read_to_string(dest_skills.join("pjp-demo/SKILL.md")).unwrap();
        assert!(md.contains("AGY_ONLY") && !md.contains("OTHER"));
        assert!(!md.contains("@SKILL_DIR@"));
        assert!(md.contains("/src/skills/pjp-demo/scripts/run.sh"));
        assert!(dest_skills.join("pjp-demo/references/sub.md").is_file());
        assert!(dest_skills.join("pjp-demo/references/data.json").is_file());
        assert!(!dest_skills.join("pjp-demo/references/auto.md").exists());
        assert!(dest_skills.join("pjp-demo/pjp-env.txt").is_file());
        assert!(!dest_skills.join("pjp-demo/scripts").exists());
        // リンク先正本は無傷!
        assert!(src_root.join("skills/pjp-demo/scripts/run.sh").is_file());
        assert!(!dest_skills.join("pjp-claude-only").exists());
        assert!(!is_link(&dest_skills.join("pjp-plug")));
        assert!(dest_skills.join("pjp-plug/SKILL.md").is_file());
        assert!(dest_skills.join("user-manual/SKILL.md").is_file());

        // 描けない references と、描けない SKILL.md -> 失敗にして、前に配ったものを全部残す
        let broken = "<!-- @host: unknownCondition -->\nx\n<!-- @end -->\n";
        for rel in ["references/sub.md", "SKILL.md"] {
            t.write(&format!("src/skills/pjp-demo/{rel}"), broken);
            let o = run_once(Agent::Agy, Mode::Apply { force: false });
            assert_eq!(o[0].kind, crate::report::Kind::Failed, "{rel}: {o:?}");
            let kept = std::fs::read_to_string(dest_skills.join("pjp-demo/SKILL.md")).unwrap();
            assert_eq!(kept, md, "{rel}");
            for file in ["references/sub.md", "references/data.json", "pjp-env.txt"] {
                assert!(
                    dest_skills.join("pjp-demo").join(file).is_file(),
                    "{rel}: {file}"
                );
            }
        }

        // 上流から pjp-demo を消して再実行 -> 実体と空ディレクトリが掃除され、user-manual は残る
        std::fs::remove_dir_all(src_root.join("skills/pjp-demo")).unwrap();
        let _ = run_once(Agent::Agy, Mode::Apply { force: false });
        assert!(!dest_skills.join("pjp-demo").exists());
        assert!(dest_skills.join("user-manual/SKILL.md").is_file());

        // Claude 向けでは pjp-plug が junction になる
        let _ = run_once(Agent::Claude, Mode::Apply { force: false });
        assert!(is_link(&dest_skills.join("pjp-plug")));
        assert!(dest_skills.join("pjp-claude-only/SKILL.md").is_file());
    }
}
