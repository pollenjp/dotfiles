//! `pjp render <サブコマンド> …` (bin `pjp-render`) の引数を読み、各サブコマンドを流す。
//!
//! 誤りは stderr に `ERROR: <わけ>` を出して終了コード 1 (前の `nix/scripts/agent-render.sh` と同じ)。終了コード 2 は使わない
//! (入口 `pjp` の決まり。Claude Code の hook は 2 を「止める」と読む)。

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::agent::Agent;
use crate::agy;
use crate::check::check_file;
use crate::export::{ExportOptions, export_public};
use crate::frontmatter::{public_export, skill_targets};
use crate::host::{Host, Visibility};
use crate::lint;
use crate::render::{RenderOptions, render_file, render_str};
use crate::rule::render_rule;
use crate::skill::{BuildOptions, build_public_skills, build_skill, compose_instructions_files};

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const USAGE: &str = "\
pjp render — 3 エージェント (claude・agy・codex) 向けの skill と共通指示の条件ブロックの render (dotfiles の nix/pkgs/pjp-tools/crates/pjp-render)

使い方:
  pjp render render --agent <a> [--skill-dir <path>] [--host <条件>] [--visibility <v>] [--include-root <dir>] <file|->
  pjp render targets <SKILL.md>
  pjp render public-export <SKILL.md>
  pjp render check [--include-root <dir>] <file>...
  pjp render render-rule --agent <claude|agy> [--stem <stem>] [--host <条件>] [--visibility <v>] [--include-root <dir>] <file>
  pjp render build-skill --agent <a> --src <dir> --dest <dir> [--skill-dir <path>] [--host <条件>] [--visibility <v>] [--include-root <dir>]
                         [--entries '<pack> …']
  pjp render build-public-skills --agent <a> --dest <dir> [--host <条件>] [--visibility <v>] <名前>=<skill の dir>...
  pjp render compose-instructions --agent <a> --head <file> --common <file> [--dev-tracker <file>] [--host <条件>] [--visibility <v>] [--include-root <dir>]
  pjp render agy-list <skill の置き場>
  pjp render host-features [<group.json>]
  pjp render host-features --all
  pjp render export-public --src <private な skill の dir> --dest <public な skill の dir> [--include-root <dir>] [--force]
  pjp render lint [--repo <dir>] [--over <表>] <見る dir かファイル>...
  pjp render --version

  <a>: claude・agy・codex
  --host: このホストで on の条件 (onePassword・privateSkills・devTracker・videoAutoStart) を空白か , で並べる。全部 off なら ''。省くと @host のブロックで落ちる
  --visibility: private (private な正本から配る) か public (public な写し)。省くと @private のブロックで落ちる
  --include-root: @include の先が収まる dir。省くと skill の dir (上へたどって SKILL.md のある dir。git の work tree の頭より上はたどらない)
                  か、ファイルの dir (render-rule は rule の dir)。export-public は省くと --src で、広げても --src の外の先は誤り

  --entries: agy 向けに、入口 (pjp-pack-<pack>) を配る pack の名前を空白で並べる。その pack の skill (metadata.pjp-pack) に
             disable-model-invocation: true を足して agy の一覧から外し、一覧に戻して起こす (agy --add-dir <入口の dir>) ための
             小さな SKILL.md を <--dest の親>/pjp-pack-<pack>/.agents/skills/<名前>/ に置く。省けば一覧に出す

  targets        metadata.pjp-targets の対象を空白で並べて出す (省けば claude agy codex)
  public-export  metadata.pjp-public-export を true か false で出す
  check          3 エージェント × @host の全組み合わせ × private・public で展開し、構文・出る枝の @include・frontmatter を確かめる
  agy-list       置き場の直下の skill が agy の一覧で取る大きさを 1 行で出す。上限の 8 割を超えたら、知らせる文を次の行に出す
  host-features  group.json (省けば ~/.local/state/dotfiles/group.json) の tools と、隣の video-offer.json の autoStart (videoAutoStart) から
                 --host に渡す字を出す (無い値は onePassword だけ on)。
                 --all は、条件の on・off の組み合わせ全部の --host の字を 1 行ずつ出す (全部 off の空の行から)
  export-public  private な skill から public な写しを作る (@private と、onePassword のほかの @host を畳み、@agent・@host: onePassword・
                 @SKILL_DIR@ は残す。SKILL.md に metadata.pjp-public-export: true が要る。--force で無くても出す)。写す元は git の
                 work tree の中なら git が追うものと ignore に当たらない新しいもの。tests/・.pjp-export-ignore に当たるもの・dotenv は
                 写さない。dest の古いファイルは消す (tests/・dotenv・dest の git が ignore するものは残す)
  lint           skill の太り直しと、切れた見出しの参照を見つける (誤りがあれば終了コード 1。警告だけなら 0)。--repo (省けば今の dir) は
                 git の repo の頭。見るもの: description (450 字で警告・600 字で誤り。pjp-pack-* は 350 字で警告)・SKILL.md (12 KB で警告・
                 20 KB で誤り。どちらも全部の条件で展開した中で一番大きいもの)・名前で指した見出しが、指した先にあるか
                 (「SKILL.md の「<見出し>」」など。先が 1 つに決まるときだけ誤り)。
                 --over は、誤りの境を超えたまま残すものの表 (1 行に「<skill> <SKILL.md か description> <大きさ>」。増えれば誤り)
";

/// 引数 (サブコマンドから) を読んで流し、終了コードを返す。
pub fn run(args: &[String], stdin: &mut dyn Read, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    match dispatch(args, stdin, out) {
        Ok(code) => code,
        Err(Failure::Usage(msg)) | Err(Failure::Error(msg)) => {
            let _ = writeln!(err, "ERROR: {msg}");
            1
        }
        Err(Failure::Check(lines)) => {
            for l in lines {
                let _ = writeln!(err, "{l}");
            }
            1
        }
    }
}

enum Failure {
    Usage(String),
    Error(String),
    /// check の落ちた所 (行ごと)
    Check(Vec<String>),
}

impl From<String> for Failure {
    fn from(s: String) -> Self {
        Failure::Error(s)
    }
}

/// 読んだ引数 (`--名前 値`・`--名前`・それ以外の並び)。
struct Parsed {
    values: Vec<(String, String)>,
    flags: Vec<String>,
    positional: Vec<String>,
}

impl Parsed {
    fn get(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn require(&self, name: &str) -> Result<&str, Failure> {
        self.get(name)
            .ok_or_else(|| Failure::Usage(format!("{name} を指定してください")))
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }
}

/// `--名前 値` の名前 (`with_value`) と値の無い `--名前` (`flags`) を読む。`-` は並びに入れる。`--help`・`-h` は None。
fn parse(args: &[String], with_value: &[&str], flags: &[&str]) -> Result<Option<Parsed>, Failure> {
    let mut p = Parsed {
        values: Vec::new(),
        flags: Vec::new(),
        positional: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "-h" || a == "--help" {
            return Ok(None);
        }
        if with_value.contains(&a.as_str()) {
            let Some(v) = it.next() else {
                return Err(Failure::Usage(format!("{a} に値を渡してください")));
            };
            p.values.push((a.clone(), v.clone()));
        } else if flags.contains(&a.as_str()) {
            p.flags.push(a.clone());
        } else if a.starts_with('-') && a != "-" {
            return Err(Failure::Usage(format!("知らないオプション: {a}")));
        } else {
            p.positional.push(a.clone());
        }
    }
    Ok(Some(p))
}

fn agent_of(p: &Parsed) -> Result<Agent, Failure> {
    let raw = p.require("--agent")?;
    Agent::parse(raw).ok_or_else(|| {
        Failure::Usage(format!(
            "未知のエージェント名です: {raw} (claude / agy / codex)"
        ))
    })
}

fn host_of(p: &Parsed) -> Result<Option<Host>, Failure> {
    p.get("--host")
        .map(|h| Host::parse_list(h).map_err(Failure::Usage))
        .transpose()
}

fn visibility_of(p: &Parsed) -> Result<Option<Visibility>, Failure> {
    p.get("--visibility")
        .map(|v| {
            Visibility::parse(v).ok_or_else(|| {
                Failure::Usage(format!("--visibility は private か public です: {v}"))
            })
        })
        .transpose()
}

fn one_positional<'a>(p: &'a Parsed, what: &str) -> Result<&'a str, Failure> {
    match p.positional.as_slice() {
        [one] => Ok(one),
        [] => Err(Failure::Usage(format!("{what}を指定してください"))),
        _ => Err(Failure::Usage(format!(
            "{what}は 1 つだけです: {}",
            p.positional.join(" ")
        ))),
    }
}

fn write_all(out: &mut dyn Write, text: &str) -> Result<(), Failure> {
    out.write_all(text.as_bytes())
        .map_err(|e| Failure::Error(format!("出力に書けません ({e})")))
}

fn dispatch(args: &[String], stdin: &mut dyn Read, out: &mut dyn Write) -> Result<u8, Failure> {
    let Some(cmd) = args.first() else {
        write_all(out, USAGE)?;
        return Ok(0);
    };
    let rest = &args[1..];
    let help = |out: &mut dyn Write| -> Result<u8, Failure> {
        write_all(out, USAGE)?;
        Ok(0)
    };
    match cmd.as_str() {
        "-h" | "--help" | "help" => help(out),
        "-V" | "--version" => {
            write_all(out, &format!("pjp-render {VERSION}\n"))?;
            Ok(0)
        }
        "render" => {
            let Some(p) = parse(
                rest,
                &[
                    "--agent",
                    "--skill-dir",
                    "--host",
                    "--visibility",
                    "--include-root",
                ],
                &[],
            )?
            else {
                return help(out);
            };
            let agent = agent_of(&p)?;
            let input = one_positional(&p, "入力ファイル")?;
            let include_root = p.get("--include-root").map(PathBuf::from);
            let opts = RenderOptions {
                agent,
                host: host_of(&p)?,
                visibility: visibility_of(&p)?,
                skill_dir: p.get("--skill-dir"),
                include_root: include_root.as_deref(),
            };
            let text = if input == "-" {
                let mut s = String::new();
                stdin
                    .read_to_string(&mut s)
                    .map_err(|e| Failure::Error(format!("標準入力を読めません ({e})")))?;
                let cwd = std::env::current_dir()
                    .map_err(|e| Failure::Error(format!("今のディレクトリが分かりません ({e})")))?;
                render_str(&s, &opts, Some(&cwd))?
            } else {
                let path = Path::new(input);
                if !path.is_file() {
                    return Err(Failure::Error(format!("ファイルが見つかりません: {input}")));
                }
                render_file(path, &opts)?
            };
            write_all(out, &text)?;
            Ok(0)
        }
        "targets" => {
            let Some(p) = parse(rest, &[], &[])? else {
                return help(out);
            };
            let file = one_positional(&p, "SKILL.md のパス")?;
            let text = read(file)?;
            let names: Vec<&str> = skill_targets(&text)?
                .into_iter()
                .map(Agent::as_str)
                .collect();
            write_all(out, &format!("{}\n", names.join(" ")))?;
            Ok(0)
        }
        "public-export" => {
            let Some(p) = parse(rest, &[], &[])? else {
                return help(out);
            };
            let file = one_positional(&p, "SKILL.md のパス")?;
            let flag = public_export(&read(file)?)?;
            write_all(out, &format!("{flag}\n"))?;
            Ok(0)
        }
        "check" => {
            let Some(p) = parse(rest, &["--include-root"], &[])? else {
                return help(out);
            };
            if p.positional.is_empty() {
                return Err(Failure::Usage(
                    "check は 1 つ以上のファイルを受けます".to_string(),
                ));
            }
            let include_root = p.get("--include-root").map(PathBuf::from);
            let mut lines = Vec::new();
            for file in &p.positional {
                let path = Path::new(file);
                if !path.is_file() {
                    lines.push(format!("ERROR: ファイルが見つかりません: {file}"));
                    continue;
                }
                if let Err(f) = check_file(path, include_root.as_deref()) {
                    let host = f.host.to_list();
                    lines.push(format!("ERROR: {}", f.message));
                    lines.push(format!(
                        "  (ファイル: {file}, target: {}, host: {}, visibility: {})",
                        f.agent,
                        if host.is_empty() { "なし" } else { &host },
                        f.visibility.as_str()
                    ));
                }
            }
            if lines.is_empty() {
                Ok(0)
            } else {
                Err(Failure::Check(lines))
            }
        }
        "render-rule" => {
            let Some(p) = parse(
                rest,
                &[
                    "--agent",
                    "--stem",
                    "--host",
                    "--visibility",
                    "--include-root",
                ],
                &[],
            )?
            else {
                return help(out);
            };
            let agent = agent_of(&p)?;
            if agent == Agent::Codex {
                return Err(Failure::Usage(format!(
                    "render-rule の --agent は claude か agy です: {agent}"
                )));
            }
            let file = one_positional(&p, "入力ファイル")?;
            let path = Path::new(file);
            if !path.is_file() {
                return Err(Failure::Error(format!("ファイルが見つかりません: {file}")));
            }
            let include_root = p.get("--include-root").map(PathBuf::from);
            let opts = RenderOptions {
                agent,
                host: host_of(&p)?,
                visibility: visibility_of(&p)?,
                skill_dir: None,
                include_root: include_root.as_deref(),
            };
            let text = render_rule(path, p.get("--stem"), &opts)?;
            write_all(out, &text)?;
            Ok(0)
        }
        "build-skill" => {
            let Some(p) = parse(
                rest,
                &[
                    "--agent",
                    "--src",
                    "--dest",
                    "--skill-dir",
                    "--host",
                    "--visibility",
                    "--include-root",
                    "--entries",
                ],
                &[],
            )?
            else {
                return help(out);
            };
            if !p.positional.is_empty() {
                return Err(Failure::Usage(format!(
                    "知らない引数: {}",
                    p.positional.join(" ")
                )));
            }
            let agent = agent_of(&p)?;
            let src = PathBuf::from(p.require("--src")?);
            let dest = PathBuf::from(p.require("--dest")?);
            let include_root = p.get("--include-root").map(PathBuf::from);
            let entries: Option<BTreeSet<String>> = p
                .get("--entries")
                .map(|v| v.split_whitespace().map(str::to_string).collect());
            let opts = BuildOptions {
                agent,
                host: host_of(&p)?,
                visibility: visibility_of(&p)?,
                skill_dir: p.get("--skill-dir"),
                include_root: include_root.as_deref(),
                entries: entries.as_ref(),
            };
            build_skill(&src, &dest, &opts)?;
            Ok(0)
        }
        "build-public-skills" => {
            let Some(p) = parse(
                rest,
                &[
                    "--agent",
                    "--dest",
                    "--host",
                    "--visibility",
                    "--include-root",
                ],
                &[],
            )?
            else {
                return help(out);
            };
            let agent = agent_of(&p)?;
            let dest = PathBuf::from(p.require("--dest")?);
            let mut skills = Vec::new();
            for spec in &p.positional {
                let Some((name, dir)) = spec.split_once('=') else {
                    return Err(Failure::Usage(format!(
                        "skill は <名前>=<skill の dir> の形で渡します: {spec}"
                    )));
                };
                skills.push((name.to_string(), PathBuf::from(dir)));
            }
            let include_root = p.get("--include-root").map(PathBuf::from);
            let opts = BuildOptions {
                agent,
                host: host_of(&p)?,
                visibility: visibility_of(&p)?,
                skill_dir: None,
                include_root: include_root.as_deref(),
                entries: None,
            };
            std::fs::create_dir_all(&dest)
                .map_err(|e| Failure::Error(format!("{} を作れません ({e})", dest.display())))?;
            build_public_skills(&dest, &skills, &opts)?;
            Ok(0)
        }
        "compose-instructions" => {
            let Some(p) = parse(
                rest,
                &[
                    "--agent",
                    "--head",
                    "--common",
                    "--dev-tracker",
                    "--host",
                    "--visibility",
                    "--include-root",
                ],
                &[],
            )?
            else {
                return help(out);
            };
            let agent = agent_of(&p)?;
            let head = PathBuf::from(p.require("--head")?);
            let common = PathBuf::from(p.require("--common")?);
            let dev_tracker = p.get("--dev-tracker").map(PathBuf::from);
            let include_root = p.get("--include-root").map(PathBuf::from);
            let opts = RenderOptions {
                agent,
                host: host_of(&p)?,
                visibility: visibility_of(&p)?,
                skill_dir: None,
                include_root: include_root.as_deref(),
            };
            let text = compose_instructions_files(&head, &common, dev_tracker.as_deref(), &opts)?;
            write_all(out, &text)?;
            Ok(0)
        }
        "agy-list" => {
            let Some(p) = parse(rest, &[], &[])? else {
                return help(out);
            };
            let size = agy::list_size(Path::new(one_positional(&p, "skill の置き場")?))?;
            for line in [Some(size.summary()), size.warning()].iter().flatten() {
                write_all(out, &format!("{line}\n"))?;
            }
            Ok(0)
        }
        "host-features" => {
            let Some(p) = parse(rest, &[], &["--all"])? else {
                return help(out);
            };
            if p.flag("--all") {
                if !p.positional.is_empty() {
                    return Err(Failure::Usage(
                        "host-features --all は group.json を受けません".to_string(),
                    ));
                }
                let text: String = Host::combinations()
                    .into_iter()
                    .map(|h| format!("{}\n", h.to_list()))
                    .collect();
                write_all(out, &text)?;
                return Ok(0);
            }
            let file = match p.positional.as_slice() {
                [] => default_group_json(),
                [one] => Some(PathBuf::from(one)),
                _ => {
                    return Err(Failure::Usage(
                        "host-features は group.json のパスを 1 つまで受けます".to_string(),
                    ));
                }
            };
            let read = |f: PathBuf| std::fs::read_to_string(f).unwrap_or_default();
            // 前の世代の home-manager が書いた、旧い名前の video-offer.json も読む (解説動画の hook と同じ)
            let video_offer = |group: &Path| {
                ["video-offer.json", "claude-video-offer.json"]
                    .map(|name| group.with_file_name(name))
                    .into_iter()
                    .find(|f| f.is_file())
                    .map(read)
                    .unwrap_or_default()
            };
            let host = file.map_or(Host::FALLBACK, |f| {
                let video_offer = video_offer(&f);
                Host::from_state(&read(f), &video_offer)
            });
            write_all(out, &format!("{}\n", host.to_list()))?;
            Ok(0)
        }
        "export-public" => {
            let Some(p) = parse(rest, &["--src", "--dest", "--include-root"], &["--force"])? else {
                return help(out);
            };
            if !p.positional.is_empty() {
                return Err(Failure::Usage(format!(
                    "知らない引数: {}",
                    p.positional.join(" ")
                )));
            }
            let src = PathBuf::from(p.require("--src")?);
            let dest = PathBuf::from(p.require("--dest")?);
            let include_root = p.get("--include-root").map(PathBuf::from);
            let opts = ExportOptions {
                include_root: include_root.as_deref(),
                force: p.flag("--force"),
            };
            let report = export_public(&src, &dest, &opts)?;
            let mut text = format!(
                "export-public: {} → {} (render {}・写す {}・消す {})\n",
                src.display(),
                dest.display(),
                report.rendered.len(),
                report.copied.len(),
                report.removed.len()
            );
            for r in &report.rendered {
                text.push_str(&format!("  render: {r}\n"));
            }
            for r in &report.copied {
                text.push_str(&format!("  写す: {r}\n"));
            }
            for r in &report.removed {
                text.push_str(&format!("  消す: {r}\n"));
            }
            for r in &report.untracked {
                text.push_str(&format!(
                    "  git がまだ追っていない (写した・中身を入れた): {r}\n"
                ));
            }
            write_all(out, &text)?;
            Ok(0)
        }
        "lint" => {
            let Some(p) = parse(rest, &["--repo", "--over"], &[])? else {
                return help(out);
            };
            if p.positional.is_empty() {
                return Err(Failure::Usage(
                    "見る dir かファイルを渡してください".to_string(),
                ));
            }
            let repo = PathBuf::from(p.get("--repo").unwrap_or("."));
            let paths = p
                .positional
                .iter()
                .map(|x| lint::relative_to(&repo, Path::new(x)))
                .collect::<Result<Vec<_>, _>>()?;
            let report = lint::lint(&repo, &paths, p.get("--over").map(Path::new))?;
            // 警告は CI を止めないので、ログだけでは誰も見ない。GitHub Actions では PR の画面にも出す
            let on_actions = std::env::var_os("GITHUB_ACTIONS").is_some_and(|v| v == "true");
            let mut text = String::new();
            for f in &report.findings {
                let (name, level) = if f.error {
                    ("誤り", "error")
                } else {
                    ("警告", "warning")
                };
                text.push_str(&format!("{name}: {}: {}\n", f.file, f.message));
                if on_actions {
                    let message = f.message.replace('%', "%25");
                    text.push_str(&format!("::{level} file={}::{message}\n", f.file));
                }
            }
            let errors = report.findings.iter().filter(|f| f.error).count();
            text.push_str(&format!(
                "lint: skill {} 個・文書 {} 個を見た。誤り {errors}・警告 {}\n",
                report.skills,
                report.docs,
                report.findings.len() - errors
            ));
            write_all(out, &text)?;
            Ok(u8::from(errors > 0))
        }
        other => Err(Failure::Usage(format!("知らないサブコマンド: {other}"))),
    }
}

fn read(file: &str) -> Result<String, Failure> {
    let path = Path::new(file);
    if !path.is_file() {
        return Err(Failure::Error(format!("ファイルが見つかりません: {file}")));
    }
    std::fs::read_to_string(path).map_err(|e| Failure::Error(format!("{file} を読めません ({e})")))
}

/// home-manager が書く group.json (`$HOME/.local/state/dotfiles/group.json`。HOME が無ければ USERPROFILE)。
fn default_group_json() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|h| !h.is_empty()))?;
    Some(
        PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("dotfiles")
            .join("group.json"),
    )
}
