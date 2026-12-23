//! 既定の `child-rules.md` を 3-way で配る (`pjp child rules sync`)。
//!
//! 前に配った版 (記録)・既定の正本・ローカルの 3 つを比べる。手で直していなければ正本で書き換え、ローカルだけが変わっていれば残し、両方が
//! 変わっていれば何も書かずに差分と取り込み方を出す。正本は `assets/child-rules.md` の 1 ファイルで、`--source` が無ければここに埋めた版、
//! あれば渡されたファイル (dotfiles の clone の同じファイル) を使う。
//!
//! 記録は `<state_dir>/child-rules-sync/` の `state.json` (前に配った版の SHA-256) と `base.md` (その本文。衝突の差分に使う)。比べるのは、
//! BOM を除き CRLF を LF にした本文。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pjp_core::process::Cmd;
use pjp_core::text::{decode_text, sha256_hex, write_atomic};
use pjp_core::{Error, Result, exit, paths};
use serde_json::{Value, json};

use super::rules::CHILD_RULES_MD;
use super::{help, read_text_file};
use crate::args::{self, Spec};
use crate::hc::Runner;

/// 正本 (exe に埋めた版)。
const DEFAULT_CHILD_RULES: &str = include_str!("../../assets/child-rules.md");

/// 差分を出す git を待つ長さ。
const DIFF_TIMEOUT: Duration = Duration::from_secs(30);

/// 3-way の判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// ローカルが無い
    Missing,
    /// 正本と同じで、記録も揃っている
    Same,
    /// 正本と同じだが、記録が無い・古い
    Record,
    /// 前に配った版のまま (手で直していない) で、正本が変わった
    Outdated,
    /// ローカルだけが変わった
    KeptLocal,
    /// 両方が変わった (記録が無くて、どちらが変わったか分からないときも)
    Conflict,
}

// この終了コード・`state=` の値・案内のコマンドの行の頭は、別の言語の program が文字で読む
// dotfiles-ref.LINT.IfChange(child-rules-sync)
/// 衝突 (何も書いていない) の終了コード。失敗 (1) と引数の誤り (2) から分ける。
const CONFLICT: u8 = 3;

/// 取り込み方の案内に出すコマンドの頭 (後ろに `--force` か `--accept-local` が続く)。
const SYNC_COMMAND: &str = "pjp child rules sync";

impl Verdict {
    /// 出力の `state=` の値。
    fn token(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Same => "same",
            Self::Record => "record",
            Self::Outdated => "outdated",
            Self::KeptLocal => "kept-local",
            Self::Conflict => "conflict",
        }
    }
}
// dotfiles-ref.LINT.ThenChange(win/runner/src/steps/child_rules.rs:child-rules-sync, nix/scripts/bootstrap-child-rules.sh:child-rules-sync)

/// 本文の SHA-256 どうしを比べて決める。
fn judge(local: Option<&str>, repo: &str, recorded: Option<&str>) -> Verdict {
    match local {
        None => Verdict::Missing,
        Some(l) if l == repo && recorded == Some(repo) => Verdict::Same,
        Some(l) if l == repo => Verdict::Record,
        Some(l) if recorded == Some(l) => Verdict::Outdated,
        Some(_) if recorded == Some(repo) => Verdict::KeptLocal,
        Some(_) => Verdict::Conflict,
    }
}

/// 利用者が選んだ取り込み方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Take {
    Auto,
    Repo,
    Local,
}

/// すること。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Nothing,
    Write { backup: bool },
    RecordOnly,
    Refuse,
}

fn action(verdict: Verdict, take: Take) -> Action {
    match (verdict, take) {
        (Verdict::Missing, _) | (Verdict::Outdated, Take::Auto | Take::Repo) => {
            Action::Write { backup: false }
        }
        (Verdict::KeptLocal | Verdict::Conflict, Take::Repo) => Action::Write { backup: true },
        (Verdict::Record, _) | (Verdict::Outdated | Verdict::Conflict, Take::Local) => {
            Action::RecordOnly
        }
        (Verdict::Same, _) | (Verdict::KeptLocal, Take::Auto | Take::Local) => Action::Nothing,
        (Verdict::Conflict, Take::Auto) => Action::Refuse,
    }
}

/// したこと (`planned` なら、これからすること) の 1 行。
fn describe(verdict: Verdict, action: Action, planned: bool) -> String {
    let (plan, done) = match (action, verdict) {
        (Action::Nothing, Verdict::KeptLocal) => {
            return "ローカルの変更を維持 (既定は前に配ったときから変わっていない)".to_owned();
        }
        (Action::Nothing, _) => return "既定と同じ".to_owned(),
        (Action::Refuse, _) => {
            return "衝突: repo の既定とローカルの両方が変わっているので、書き換えない".to_owned();
        }
        (Action::Write { backup: true }, _) => (
            "ローカルを退避して、既定で上書きする",
            "ローカルを退避して、既定で上書きした",
        ),
        (Action::Write { .. }, Verdict::Missing) => {
            ("無いので、既定を置く", "無かったので、既定を置いた")
        }
        (Action::Write { .. }, _) => (
            "既定が変わったので書き換える (ローカルの変更は無い)",
            "既定が変わったので書き換えた (ローカルの変更は無い)",
        ),
        (Action::RecordOnly, Verdict::Record) => (
            "既定と同じ。配った記録だけを揃える",
            "既定と同じ。配った記録だけを揃えた",
        ),
        (Action::RecordOnly, _) => (
            "ローカルを残し、今の既定を反映済みにする",
            "ローカルを残し、今の既定を反映済みにした",
        ),
    };
    if planned {
        format!("{plan} (まだ書いていない)")
    } else {
        done.to_owned()
    }
}

/// 比べる形: BOM を除き、CRLF を LF にする。
fn normalized(bytes: &[u8]) -> String {
    decode_text(bytes).replace("\r\n", "\n")
}

fn embedded() -> String {
    normalized(DEFAULT_CHILD_RULES.as_bytes())
}

fn target(r: &dyn Runner) -> Result<PathBuf> {
    Ok(r.config_dir()?.join(CHILD_RULES_MD))
}

/// 前に配った版の控え。
#[derive(Debug, Default)]
struct Record {
    sha256: Option<String>,
    /// 前に配った本文 (`sha256` と合うときだけ)。
    base: Option<String>,
    /// 読めなかったわけ (記録が無いのと同じに扱い、出力に添える)。
    problem: Option<String>,
}

impl Record {
    fn dir(r: &dyn Runner) -> Result<PathBuf> {
        Ok(r.state_dir()?.join("child-rules-sync"))
    }

    fn read(r: &dyn Runner) -> Result<Self> {
        let dir = Self::dir(r)?;
        let path = dir.join("state.json");
        let sha256 = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|v| v["recorded_sha256"].as_str().map(str::to_owned)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => None,
        };
        let Some(sha256) = sha256 else {
            return Ok(Self {
                problem: Some(format!(
                    "記録を読めないので、無いものとして扱う: {}",
                    path.display()
                )),
                ..Self::default()
            });
        };
        let base = std::fs::read(dir.join("base.md"))
            .ok()
            .map(|b| normalized(&b))
            .filter(|b| sha256_hex(b.as_bytes()) == sha256);
        Ok(Self {
            sha256: Some(sha256),
            base,
            problem: None,
        })
    }

    /// 配る本文を `base.md` に控える。`state.json` を書くまでは前の記録と合わないので、使われない。
    fn write_base(r: &dyn Runner, repo: &str) -> Result<()> {
        write_atomic(&Self::dir(r)?.join("base.md"), repo)
    }

    /// `repo` を配った版にする ([`Self::write_base`] の後に)。
    fn commit(r: &dyn Runner, repo: &str) -> Result<()> {
        let state = json!({
            "version": 1,
            "recorded_sha256": sha256_hex(repo.as_bytes()),
            "updated_at": r.now()?.to_jst().iso_seconds(),
        });
        write_atomic(&Self::dir(r)?.join("state.json"), &format!("{state:#}\n"))
    }
}

/// 配布先の今の本文 (無ければ None)。指す先の無い symlink は、ふつうのファイルに替えると先が戻っても使われなくなるので、誤りにする。
fn read_local(path: &Path) -> Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(normalized(&bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match std::fs::read_link(path) {
            Ok(to) => Err(Error::failure(format!(
                "{} は {} へのリンクですが、指す先がありません (先を戻すか、リンクを消してから打ち直す)",
                path.display(),
                to.display()
            ))),
            Err(_) => Ok(None),
        },
        Err(e) => Err(Error::io(format!("{} を読めません", path.display()), &e)),
    }
}

/// 元のバイト列を `child-rules.md.dotfiles-bak-<UTC の日時>` に写す (同じ名前があれば `-1`・`-2` を足す)。
fn back_up(r: &dyn Runner, path: &Path) -> Result<PathBuf> {
    let name = format!("{CHILD_RULES_MD}.dotfiles-bak-{}", r.now()?.utc_stamp());
    let mut bak = path.with_file_name(&name);
    let mut n = 0;
    while bak.exists() {
        n += 1;
        bak = path.with_file_name(format!("{name}-{n}"));
    }
    std::fs::copy(path, &bak)
        .map_err(|e| Error::io(format!("{} に退避できません", bak.display()), &e))?;
    Ok(bak)
}

/// 正本を配布先に書き、配った版にする ([`Record::write_base`] の後に)。symlink なら、リンクを残して指す先に書く。
fn place(r: &dyn Runner, path: &Path, repo: &str) -> Result<()> {
    let dest = if path.is_symlink() {
        paths::real_path(path)
            .map_err(|e| Error::io(format!("{} の指す先を辿れません", path.display()), &e))?
    } else {
        path.to_path_buf()
    };
    write_atomic(&dest, repo)?;
    Record::commit(r, repo).map_err(|e| {
        Error::failure(format!(
            "{CHILD_RULES_MD} は書いたが、配った記録を書けません (次に打つと揃える): {e}"
        ))
    })
}

/// `--init`: `child-rules.md` が無ければ、埋めた正本を置いて記録し、true を返す。
pub(super) fn install_default(r: &dyn Runner) -> Result<bool> {
    let path = target(r)?;
    if read_local(&path)?.is_some() {
        return Ok(false);
    }
    let repo = embedded();
    Record::write_base(r, &repo)?;
    place(r, &path, &repo)?;
    Ok(true)
}

/// 差分のための写しを置く一時ディレクトリ (Drop で消す)。
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Self> {
        let name = format!("pjp-child-rules-{:032x}", crate::hc::random_u128());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 2 つの本文 (名前と中身) の差分。git の見出しの行は除く。出せなければ、そのわけ。
fn diff(
    r: &dyn Runner,
    old: (&str, &str),
    new: (&str, &str),
) -> std::result::Result<String, String> {
    if r.which("git").is_none() {
        return Err("git が見つからない".to_owned());
    }
    let scratch = Scratch::new().map_err(|e| format!("一時ディレクトリを作れない: {e}"))?;
    for (name, text) in [old, new] {
        std::fs::write(scratch.0.join(name), text)
            .map_err(|e| format!("一時ファイルを書けない: {e}"))?;
    }
    let out = r
        .run(
            &Cmd::new("git")
                .args([
                    "diff",
                    "--no-index",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--text",
                    "--no-prefix",
                    "--",
                    old.0,
                    new.0,
                ])
                .cwd(&scratch.0)
                .timeout(DIFF_TIMEOUT),
        )
        .map_err(|e| e.to_string())?;
    // git diff --no-index は、差があれば 1 で終わる
    if out.timed_out || !matches!(out.code, Some(0 | 1)) {
        return Err(format!("git diff が落ちた: {}", out.stderr.trim()));
    }
    Ok(out
        .stdout
        .lines()
        .skip_while(|l| !l.starts_with("--- "))
        .collect::<Vec<_>>()
        .join("\n"))
}

fn write_diff(
    r: &dyn Runner,
    out: &mut dyn Write,
    title: &str,
    old: (&str, &str),
    new: (&str, &str),
) {
    let _ = writeln!(out, "\n{title}:");
    match diff(r, old, new) {
        Ok(text) => {
            for line in text.lines() {
                let _ = writeln!(out, "  {line}");
            }
        }
        Err(why) => {
            let _ = writeln!(out, "  (差分は出せない: {why})");
        }
    }
}

/// 取り込み方のコマンド。`--source` の中身が埋めた正本と違うときは、打ったコマンドが別の版と比べないよう `--source` も付ける。
fn resolve_command(option: &str, source: Option<&str>, repo: &str) -> String {
    match source {
        Some(path) if repo != embedded() => {
            let quote = if path.contains('\'') { '"' } else { '\'' };
            format!("{SYNC_COMMAND} {option} --source {quote}{path}{quote}")
        }
        _ => format!("{SYNC_COMMAND} {option}"),
    }
}

/// `pjp child rules sync [--check | --dry-run] [--force | --accept-local] [--source <正本>]`。
pub(super) fn cmd(r: &dyn Runner, args: &[String], out: &mut dyn Write) -> Result<u8> {
    let spec = Spec {
        flags: &["--check", "--dry-run", "--force", "--accept-local"],
        values: &["--source"],
    };
    let p = args::parse(args, &spec)?;
    if help(&p, out) {
        return Ok(exit::OK);
    }
    if !p.positionals.is_empty() {
        return Err(Error::config(format!(
            "余分な引数です: {}",
            p.positionals.join(" ")
        )));
    }
    let check = p.flag("--check");
    let take = match (p.flag("--force"), p.flag("--accept-local")) {
        (true, true) => {
            return Err(Error::config(
                "--force (既定を取り込む) と --accept-local (ローカルを残す) はどちらか 1 つにする",
            ));
        }
        (true, false) => Take::Repo,
        (false, true) => Take::Local,
        (false, false) => Take::Auto,
    };
    if check && (p.flag("--dry-run") || take != Take::Auto) {
        return Err(Error::config(
            "--check は、--dry-run・--force・--accept-local と一緒に渡せない (することを先に見るなら --dry-run)",
        ));
    }
    let planned = check || p.flag("--dry-run");

    let source = p.value("--source")?;
    let repo = match source {
        Some(path) => read_text_file(path)?,
        None => embedded(),
    };
    let source_name = source.unwrap_or("pjp child に埋めた版");
    if repo.trim().is_empty() {
        return Err(Error::failure(format!(
            "既定の child-rules.md が空なので、配らない: {source_name}"
        )));
    }
    let repo_sha = sha256_hex(repo.as_bytes());

    let path = target(r)?;
    let local = read_local(&path)?;
    let record = Record::read(r)?;
    let local_sha = local.as_ref().map(|l| sha256_hex(l.as_bytes()));
    let verdict = match judge(local_sha.as_deref(), &repo_sha, record.sha256.as_deref()) {
        // 前の本文の控えが無い・記録と合わない: 次の衝突の差分に要るので、書き直す
        Verdict::Same if record.base.is_none() => Verdict::Record,
        v => v,
    };
    if verdict == Verdict::Missing && take == Take::Local {
        return Err(Error::failure(format!(
            "--accept-local で残すファイルがありません: {} (既定を置くなら {SYNC_COMMAND})",
            path.display()
        )));
    }
    let todo = action(verdict, take);

    let _ = writeln!(
        out,
        "child-rules.md: {} (既定: {source_name}・sha256 {})",
        path.display(),
        &repo_sha[..8]
    );
    if let Some(problem) = &record.problem {
        let _ = writeln!(out, "note: {problem}");
    }
    if !planned {
        match todo {
            Action::Write { backup } => {
                // 記録の置き場に書けないなら、ここで止まって配布先に触らない
                Record::write_base(r, &repo)?;
                if backup {
                    // この後で落ちても退避した先が分かるよう、すぐに出す
                    let _ = writeln!(out, "退避: {}", back_up(r, &path)?.display());
                }
                place(r, &path, &repo)?;
            }
            Action::RecordOnly => {
                Record::write_base(r, &repo)?;
                Record::commit(r, &repo)?;
            }
            Action::Nothing | Action::Refuse => {}
        }
    }
    let _ = writeln!(out, "state={}", verdict.token());
    let _ = writeln!(out, "{}", describe(verdict, todo, planned));
    if todo != Action::Refuse {
        return Ok(exit::OK);
    }

    let local = local.unwrap_or_default();
    let (repo_side, local_side) = (("repo.md", repo.as_str()), ("local.md", local.as_str()));
    match &record.base {
        Some(base) => {
            let base = ("base.md", base.as_str());
            write_diff(r, out, "repo 側の変更 (base → repo)", base, repo_side);
            write_diff(r, out, "ローカルの変更 (base → local)", base, local_side);
        }
        None => write_diff(
            r,
            out,
            "ローカルと repo の差分 (local → repo)",
            local_side,
            repo_side,
        ),
    }
    let runner = if r.windows() {
        "。dotfiles apply --steps child-rules --force でも同じ"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "\nどちらを取り込むかを選ぶ:\n\
         - repo 側を取り込む (ローカルは {CHILD_RULES_MD}.dotfiles-bak-<日時> に退避する{runner})\n    {}\n\
         - ローカルを残す。手で両方をマージした後もこちら (今の既定を反映済みにする)\n    {}",
        resolve_command("--force", source, &repo),
        resolve_command("--accept-local", source, &repo),
    );
    Ok(CONFLICT)
}
