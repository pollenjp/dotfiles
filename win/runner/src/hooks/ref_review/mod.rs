//! ref-review-gate (PreToolUse・matcher Bash|PowerShell) と、その印の CLI (`ref-review mark|status`): repo の ref-review の skill
//! (`.claude/skills/<skill>/scripts/` の pr_gate と `SKILL.md`) がある project で、確かめた印の無い commit から PR を出すコマンド
//! (`gh pr create`・`gh pr new`・`gh pr ready`) を止める。
//!
//! repo の skill の `go -C <scripts> tool pr_gate hook --agent claude` (repo の `.claude/settings.json` が起こす) を写したもの。repo の hook は、
//! Go が動かない PC では黙って通る。Go を入れていない Windows でも門が効くように、同じ見分け (`scan`) と同じ印 (git の共通ディレクトリの下の
//! `ref-review/<skill>/<commit の SHA>.json`) を、runner の exe (`dotfiles-claude.exe`) に持つ (dotfiles-private の docs/adr/165_win_ref_review_gate_*)。
//!
//! - 効かせる project: `CLAUDE_PROJECT_DIR` (無ければ hook の入力の cwd から上へ、git の root まで探す) の `.claude/skills/*/` のうち、
//!   `scripts/` の pr_gate と `SKILL.md` があるもの (repo の hook が起こすのと同じ所)。pr_gate は `scripts/cmd/pr_gate/main.go` か、前の版の
//!   `scripts/pr_gate.py` (Go に替える前の commit から切った branch でも門が開かないように残す。印の形は同じ)。skill の名前は元と同じく、
//!   scripts/ の実体の 1 つ上のディレクトリの名前
//! - 止める: 見る commit (`--head <branch>`・`gh pr ready <branch>` はその branch、ほかは HEAD) が skill の repo (git の共通ディレクトリが同じ)
//!   にあり、印が無いとき。止める文は元と同じ形で、印の付け方だけを exe の CLI (`ref-review mark`) にする (Go が要らない)
//! - 落ちても止めない: 元は Claude Code に終了コード 1 (止めない失敗) を返す。この exe の hook はいつも 0 で終えるので、確かめられなかった
//!   ことは `systemMessage` で人に知らせて通す (git が無い・時間切れ・思わぬ panic)。入力の JSON が壊れていれば、ほかの hook と同じく黙る
//!
//! 元と食い違わないことは `tests/ref_review_gate.rs` が確かめる (写した元の sha256・定数の表・見本の fixture・同じ入力を元にも流す突き合わせ)。

pub mod scan;

use crate::process::{CommandSpec, Exit, Sys};
use scan::{Input, Paths, SKIP_VAR};
use serde_json::Value;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

/// hook の名前 (`claude-hook ref-review-gate`)
pub const NAME: &str = "ref-review-gate";
/// 写した元 (この repo の `.claude/skills/pjp-dotfiles-ref-review/scripts/cmd/pr_gate/main.go`。agent-skills の雛形の写し) の中身 (改行を LF に
/// そろえたもの) の sha256。元を写し直したら試験が落ちるので、差分を見て、見分け・印・止める文に関わる変更ならここの写しを直してから
/// 新しい値にする
pub const PORTED_SHA256: &str = "18d41f94d3ae86d762b24f3e8951a8d8d2532c69b8bc89c8f05542c92473d27b";
/// 印の置き場 (git の共通ディレクトリの下)
pub const MARK_DIR: &str = "ref-review";
/// 印を残す日数 (印を付けるときに、これより古い印を消す)
pub const KEEP_DAYS: u64 = 90;
/// 印を見ないで流す (元の check-hook が、印のある HEAD でも止める側を確かめるときに付ける)
pub const IGNORE_MARKS_VAR: &str = "REF_REVIEW_IGNORE_MARKS";
/// repo を決める git の環境変数 (-C より先に効くので、外から渡ってきても使わない)
pub const GIT_REPO_ENV: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];
/// git を 1 回待つ上限 (元と同じ)
const GIT_TIMEOUT: Duration = Duration::from_secs(20);

/// Claude Code の hook。止めるなら deny の答え、確かめられなければ知らせ (systemMessage)、通すなら None
pub fn run(input: &Value, sys: &dyn Sys) -> Option<String> {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decide(input, sys)));
    match outcome {
        Ok(Ok(None)) => None,
        Ok(Ok(Some(reason))) => Some(super::guard::deny(&reason)),
        Ok(Err(why)) => Some(notice(&why)),
        Err(_) => Some(notice("思わぬ誤りで落ちた")),
    }
}

/// 確かめられなかったことを人に知らせて通す答え (PreToolUse の `systemMessage`。許す・止めるは決めない)
fn notice(why: &str) -> String {
    let mut top = serde_json::Map::new();
    top.insert(
        "systemMessage".to_string(),
        Value::String(format!(
            "{NAME}: PR の前の review の印を確かめられませんでした ({why})。止めずに通します"
        )),
    );
    format!("{}\n", Value::Object(top))
}

/// 元の commandsFromPayload (claude): hook の入力から (コマンドの並び, cwd) を取り出す。コマンドは文字列か argv の並び
fn commands_from_payload(input: &Value) -> (Vec<Input>, String) {
    let Value::Object(top) = input else {
        return (Vec::new(), String::new());
    };
    let cwd = top
        .get("cwd")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let Some(Value::Object(tool_input)) = top.get("tool_input") else {
        return (Vec::new(), cwd);
    };
    match tool_input.get("command") {
        Some(Value::String(s)) => (vec![Input::Text(s.clone())], cwd),
        Some(Value::Array(a)) if a.iter().all(Value::is_string) => (
            vec![Input::Argv(
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect(),
            )],
            cwd,
        ),
        _ => (Vec::new(), cwd),
    }
}

/// `~` の行き先 (Linux は HOME。Windows は、Git Bash の外で起きても在る USERPROFILE)
fn home_for_paths(sys: &dyn Sys) -> Option<String> {
    sys.env(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

/// 止めるなら、そのわけ。通すなら None。確かめられなければ Err (呼ぶ側は止めずに知らせる)
fn decide(input: &Value, sys: &dyn Sys) -> Result<Option<String>, String> {
    let (commands, cwd) = commands_from_payload(input);
    if commands.is_empty() {
        return Ok(None);
    }
    let cwd = if cwd.is_empty() {
        std::env::current_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        cwd
    };
    // Windows は Git Bash の形 (`/c/…`) で来ても読めるように `C:/…` にそろえる (コマンドを読む guard の World::norm と同じ)
    let native = |p: String| {
        if cfg!(windows) {
            scan::norm_windows(&p)
        } else {
            p
        }
    };
    let cwd = native(cwd);
    let paths = Paths::native(home_for_paths(sys));
    let scan = scan::scan_commands(&commands, Some(&cwd), &paths);
    if scan.gated.is_empty() || scan.skip {
        return Ok(None);
    }
    let project = match sys.env("CLAUDE_PROJECT_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => Some(PathBuf::from(native(dir))),
        None => search_up(Path::new(&cwd)),
    };
    let skills = project.as_deref().map(discover).unwrap_or_default();
    if skills.is_empty() {
        return Ok(None); // この project は ref-review の skill を使っていない
    }
    let git = Git::new(sys)?;
    let ignore_marks = sys.env(IGNORE_MARKS_VAR).is_some_and(|v| !v.is_empty());
    let powershell = input.get("tool_name").and_then(Value::as_str) == Some("PowerShell");
    for skill in &skills {
        let own = git.common_dir(&skill.dir)?;
        for gated in &scan.gated {
            let (Some(at), Some(rev)) = (&gated.cwd, &gated.rev) else {
                continue; // 手元の commit と結べない (cd の先が読めない・PR の番号)
            };
            let here = Path::new(at);
            let Some(common) = git.common_dir(here)? else {
                continue; // git の repo の外
            };
            if own.as_deref().is_none_or(|o| !same_path(o, &common)) {
                continue; // ほかの repo
            }
            let Some(sha) = git.commit(here, rev)? else {
                continue; // 手元に無い branch
            };
            if !ignore_marks && mark_path(&common, &skill.name, &sha).is_file() {
                continue; // 確かめ終えた commit
            }
            let top = git
                .toplevel(&skill.dir)?
                .ok_or_else(|| format!("{} が git の repo の中にありません", plain(&skill.dir)))?;
            return Ok(Some(deny_reason(skill, rev, &sha, &top, powershell, sys)));
        }
    }
    Ok(None)
}

/// 止める文。元の文と同じ形で、印の付け方だけを exe の CLI にする (1 文目は元と同じ字。試験が元と比べる)
fn deny_reason(
    skill: &Skill,
    rev: &str,
    sha: &str,
    top: &Path,
    powershell: bool,
    sys: &dyn Sys,
) -> String {
    let name = &skill.name;
    let short: String = sha.chars().take(12).collect();
    let what = if rev == "HEAD" {
        format!("今の HEAD ({short})")
    } else {
        format!("{rev} ({short})")
    };
    let skill_md = relative(&skill.dir.join("SKILL.md"), top);
    let scripts = relative(&skill.dir.join("scripts"), top);
    let (original, needs) = match skill.gate {
        Gate::Go => (format!("go -C {scripts} tool pr_gate mark"), "Go"),
        Gate::Python => (format!("python3 {scripts}/pr_gate.py mark"), "python3"),
    };
    let mark = mark_command(sys, powershell);
    format!(
        "{name}: {what} は、まだ review の skill {name} で確かめていません (変えた名前の参照元と、文字で結ばれた所)。\
         {skill_md} の手順を流し、最後に印を付けてから打ち直してください。印は {mark} で付けます \
         ({original} と同じ印を書く。{needs} は要らない)。\
         確かめの要らない PR (文書だけなど) なら、コマンドの頭に {SKIP_VAR}='<わけ>' を付けて打ってください \
         (PowerShell では $env:{SKIP_VAR}='<わけ>'; を前に置く)。"
    )
}

/// 印を付けるコマンド (この exe の `ref-review mark`)。tool に合わせて Git Bash か PowerShell の書き方で、exe のパスを一重引用符で囲む
fn mark_command(sys: &dyn Sys, powershell: bool) -> String {
    let exe = sys
        .current_exe()
        .map(|p| plain(&p))
        .unwrap_or_else(|| "dotfiles-claude.exe".to_string());
    let note = "'<確かめた結果を 1 行>'";
    if powershell {
        format!(
            "& '{}' ref-review mark --note {note}",
            exe.replace('\'', "''")
        )
    } else {
        format!(
            "'{}' ref-review mark --note {note}",
            exe.replace('\'', "'\\''")
        )
    }
}

// ---- skill と印 (元の「skill と印」)

/// skill の scripts/ にある pr_gate の版 (止める文に書く、元の印の付け方が違う)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    /// `scripts/cmd/pr_gate/main.go`
    Go,
    /// 前の版の `scripts/pr_gate.py`
    Python,
}

/// ref-review の skill (pr_gate のある scripts/ の実体の 1 つ上のディレクトリ)
#[derive(Clone, Debug)]
struct Skill {
    name: String,
    /// skill のディレクトリ (実体のパス)
    dir: PathBuf,
    gate: Gate,
}

/// project の `.claude/skills/*/` のうち、scripts/ に pr_gate があり、その実体の 1 つ上に SKILL.md があるもの (名前の順)
fn discover(project: &Path) -> Vec<Skill> {
    let Ok(entries) = std::fs::read_dir(project.join(".claude").join("skills")) else {
        return Vec::new();
    };
    let mut found: Vec<Skill> = entries
        .flatten()
        .filter_map(|e| {
            let scripts = e.path().join("scripts");
            let gate = if scripts.join("cmd/pr_gate/main.go").is_file() {
                Gate::Go
            } else if scripts.join("pr_gate.py").is_file() {
                Gate::Python
            } else {
                return None;
            };
            let dir = canon(&scripts).parent()?.to_path_buf();
            if !dir.join("SKILL.md").is_file() {
                return None;
            }
            let name = dir.file_name()?.to_string_lossy().into_owned();
            Some(Skill { name, dir, gate })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup_by(|a, b| same_path(&a.dir, &b.dir));
    found
}

/// `start` から上へ、ref-review の skill のある project を探す (git の root (`.git` のある dir) で止まる)
fn search_up(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        if !discover(d).is_empty() {
            return Some(d.to_path_buf());
        }
        if d.join(".git").exists() {
            return None;
        }
        dir = d.parent();
    }
    None
}

/// 元の markPath
fn mark_path(common: &Path, skill: &str, sha: &str) -> PathBuf {
    common
        .join(MARK_DIR)
        .join(skill)
        .join(format!("{sha}.json"))
}

/// 実体のパス (Windows の `\\?\` は外す。git と人に渡せる形)。読めなければそのまま
fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p)
        .map(|c| PathBuf::from(plain(&c)))
        .unwrap_or_else(|_| p.to_path_buf())
}

/// 人と git に見せるパス (Windows の verbatim の頭 `\\?\`・`\\?\UNC\` を外す)
fn plain(p: &Path) -> String {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.into_owned()
    }
}

/// 同じパスか (Windows は大文字小文字を区別しない)
fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        plain(a).to_lowercase() == plain(b).to_lowercase()
    } else {
        a == b
    }
}

/// base から見た path (`/` 区切り)。base の下でなければ path のまま (元は `../` を付ける)
fn relative(path: &Path, base: &Path) -> String {
    match path.strip_prefix(base) {
        Ok(rel) => rel
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => plain(path),
    }
}

// ---- git の道 (元の gitOut・commonDir・commitSHA)

struct Git<'a> {
    sys: &'a dyn Sys,
    exe: PathBuf,
}

impl<'a> Git<'a> {
    fn new(sys: &'a dyn Sys) -> Result<Self, String> {
        let exe = sys.which("git").ok_or("git が見つかりません")?;
        Ok(Git { sys, exe })
    }

    /// `git -C <cwd> <args>` の stdout (前後の空白を除く)。0 で終わらなければ None。起こせない・時間切れは Err
    fn run(&self, cwd: &Path, args: &[&str]) -> Result<Option<String>, String> {
        let mut spec = CommandSpec::new(&self.exe)
            .arg("-c")
            .arg("color.ui=never")
            .arg("-C")
            .arg(plain(cwd))
            .stdout_only()
            .timeout(GIT_TIMEOUT)
            .env("GIT_OPTIONAL_LOCKS", "0");
        for name in GIT_REPO_ENV {
            spec = spec.env_remove(name);
        }
        for a in args {
            spec = spec.arg(a);
        }
        let r = self.sys.run(&spec, &mut |_| {});
        match r.exit {
            Exit::Code(0) => Ok(Some(r.output.join("\n").trim().to_string())),
            Exit::Code(_) | Exit::NoCode => Ok(None),
            Exit::TimedOut => Err(format!(
                "git {} が {} 秒で終わらない",
                args.join(" "),
                GIT_TIMEOUT.as_secs()
            )),
            Exit::SpawnFailed(e) => Err(format!("git を起こせない ({e})")),
        }
    }

    /// cwd の repo の git の共通ディレクトリ (worktree どうしで同じ。実体のパス)。repo でなければ None
    fn common_dir(&self, cwd: &Path) -> Result<Option<PathBuf>, String> {
        if !cwd.is_dir() {
            return Ok(None);
        }
        let Some(out) = self.run(cwd, &["rev-parse", "--git-common-dir"])? else {
            return Ok(None);
        };
        if out.is_empty() {
            return Ok(None);
        }
        let p = PathBuf::from(&out);
        let p = if p.is_absolute() { p } else { cwd.join(p) };
        Ok(Some(canon(&p)))
    }

    /// rev の commit の SHA。`-` で始まる rev と、手元に無いものは None
    fn commit(&self, cwd: &Path, rev: &str) -> Result<Option<String>, String> {
        if rev.starts_with('-') {
            return Ok(None);
        }
        let spec = format!("{rev}^{{commit}}");
        Ok(self
            .run(cwd, &["rev-parse", "--verify", "--quiet", &spec])?
            .filter(|s| !s.is_empty()))
    }

    /// dir の work tree の root (実体のパス)
    fn toplevel(&self, dir: &Path) -> Result<Option<PathBuf>, String> {
        Ok(self
            .run(dir, &["rev-parse", "--show-toplevel"])?
            .filter(|s| !s.is_empty())
            .map(|s| canon(Path::new(&s))))
    }
}

// ---- 印の CLI (元の「印の口」: mark・status)

const CLI_USAGE: &str = "\
使い方:
  dotfiles-claude.exe ref-review mark [--note <文>] [--skill <名前>]
  dotfiles-claude.exe ref-review status [--skill <名前>]

repo の ref-review の skill (.claude/skills/<skill>/scripts/) の pr_gate の mark・status と同じ印を、Go なしで付ける・見る。
今の dir から上へ、git の root まで、.claude/skills/*/ の scripts/ に pr_gate があり SKILL.md のある skill を探す (2 つ以上なら --skill で選ぶ)。
  mark    今の HEAD に「確かめ終えた」印を付ける (commit していない変更があれば付けない。終了コード 1)
  status  今の HEAD に印があるかを出す (あれば 0、無ければ 1)
誤り (repo の外・skill が無い・HEAD が無い) は終了コード 2
";

/// 印を付ける・見る所 (元の resolveHere の答え)
struct Here {
    skill: Skill,
    common: PathBuf,
    head: String,
}

/// `ref-review <mark|status> …`。終了コードは元と同じ (mark: 0・変更があれば 1、status: あれば 0・無ければ 1、誤りは 2)
pub fn cli(args: &[String], sys: &dyn Sys, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let sub = args.first().map_or("", String::as_str);
    match sub {
        "mark" | "status" => {}
        "-h" | "--help" | "help" => {
            let _ = out.write_all(CLI_USAGE.as_bytes());
            return 0;
        }
        _ => {
            let _ = err.write_all(CLI_USAGE.as_bytes());
            return 2;
        }
    }
    let mut note = String::new();
    let mut want: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        let value = |i: usize| args.get(i + 1).cloned();
        if sub == "mark" && a == "--note" {
            let Some(v) = value(i) else {
                let _ = writeln!(err, "--note に値がありません");
                return 2;
            };
            note = v;
            i += 2;
        } else if let Some(v) = a.strip_prefix("--note=").filter(|_| sub == "mark") {
            note = v.to_string();
            i += 1;
        } else if a == "--skill" {
            let Some(v) = value(i) else {
                let _ = writeln!(err, "--skill に値がありません");
                return 2;
            };
            want = Some(v);
            i += 2;
        } else if let Some(v) = a.strip_prefix("--skill=") {
            want = Some(v.to_string());
            i += 1;
        } else {
            let _ = writeln!(err, "知らない引数です: {a}");
            let _ = err.write_all(CLI_USAGE.as_bytes());
            return 2;
        }
    }
    let cwd = match std::env::current_dir() {
        Ok(d) => d,
        Err(e) => {
            let _ = writeln!(err, "ref-review: 今の dir を読めません: {e}");
            return 2;
        }
    };
    let result = Git::new(sys).and_then(|git| {
        let here = locate(&git, &cwd, want.as_deref())?;
        if sub == "mark" {
            mark(&git, &cwd, &here, &note, out, err)
        } else {
            Ok(status(&here, out))
        }
    });
    match result {
        Ok(code) => code,
        Err(e) => {
            let _ = writeln!(err, "ref-review: {e}");
            2
        }
    }
}

/// 元の resolveHere: (skill, git の共通ディレクトリ, HEAD)。cwd が skill の repo の中でなければ Err
fn locate(git: &Git, cwd: &Path, want: Option<&str>) -> Result<Here, String> {
    let common = git
        .common_dir(cwd)?
        .ok_or("git の repo の中で流してください")?;
    let project = search_up(cwd).ok_or_else(|| {
        format!(
            "ref-review の skill (.claude/skills/<skill>/ の scripts/ の pr_gate と SKILL.md) が見つかりません ({} から git の root まで探した)",
            plain(cwd)
        )
    })?;
    let skills = discover(&project);
    let skill = match want {
        Some(name) => skills
            .iter()
            .find(|s| s.name == name)
            .cloned()
            .ok_or_else(|| format!("skill {name} が {} にありません", plain(&project)))?,
        None if skills.len() == 1 => skills[0].clone(),
        None => {
            let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
            return Err(format!(
                "ref-review の skill が 2 つ以上あります ({})。--skill で選んでください",
                names.join("・")
            ));
        }
    };
    let own = git.common_dir(&skill.dir)?;
    if own.as_deref().is_none_or(|o| !same_path(o, &common)) {
        return Err(format!(
            "この skill の repo ({}) の中で流してください",
            plain(&skill.dir)
        ));
    }
    let head = git
        .commit(cwd, "HEAD")?
        .ok_or("HEAD に commit がありません")?;
    Ok(Here {
        skill,
        common,
        head,
    })
}

/// 元の runMark
fn mark(
    git: &Git,
    cwd: &Path,
    here: &Here,
    note: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, String> {
    let name = &here.skill.name;
    let status = git
        .run(cwd, &["status", "--porcelain", "--untracked-files=normal"])?
        .ok_or("git status を読めません")?;
    let tracked: Vec<&str> = status.lines().filter(|l| !l.starts_with("??")).collect();
    let untracked: Vec<String> = status
        .lines()
        .filter(|l| l.starts_with("??"))
        .map(|l| l.chars().skip(3).collect())
        .collect();
    if !tracked.is_empty() {
        let _ = writeln!(
            err,
            "{name}: commit していない変更があります。commit してから印を付けてください (印は commit に付く):\n{}",
            tracked.join("\n")
        );
        return Ok(1);
    }
    if !untracked.is_empty() {
        let _ = writeln!(
            err,
            "{name}: 注意: git が追っていない新しいファイルは、印の commit に入っていません: {}",
            untracked.join(", ")
        );
    }
    let path = mark_path(&here.common, name, &here.head);
    let text = mark_json(&here.head, name, &reviewed_at(SystemTime::now()), note);
    crate::fsutil::write_atomic(&path, text.as_bytes())
        .map_err(|e| format!("印を書けません: {e}"))?;
    if let Some(dir) = path.parent() {
        prune(dir, SystemTime::now());
    }
    let short: String = here.head.chars().take(12).collect();
    let _ = writeln!(out, "{name}: 印を付けました ({short}): {}", plain(&path));
    Ok(0)
}

/// 元の runStatus
fn status(here: &Here, out: &mut dyn Write) -> i32 {
    let name = &here.skill.name;
    let short: String = here.head.chars().take(12).collect();
    let path = mark_path(&here.common, name, &here.head);
    if path.is_file() {
        let _ = writeln!(out, "{name}: 印があります ({short}): {}", plain(&path));
        0
    } else {
        let _ = writeln!(out, "{name}: 印がありません ({short})");
        1
    }
}

/// 印の中身 (元の markRecord を字下げ 2 で書いたものと同じ並びと字下げ)
fn mark_json(head: &str, skill: &str, reviewed_at: &str, note: &str) -> String {
    let js = |s: &str| Value::String(s.to_string()).to_string();
    format!(
        "{{\n  \"head\": {},\n  \"note\": {},\n  \"reviewed_at\": {},\n  \"skill\": {}\n}}\n",
        js(head),
        js(note),
        js(reviewed_at),
        js(skill)
    )
}

/// 確かめた時刻 (ISO 8601 の秒まで。元はその PC の時刻帯の時刻と差を書く。ここは UTC と `+00:00`。誰も読み比べない控え)
fn reviewed_at(now: SystemTime) -> String {
    let f = crate::fsutil::utc_fields(now);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        f[0], f[1], f[2], f[3], f[4], f[5]
    )
}

/// 元の pruneOldMarks: 印の dir の `*.json` のうち、KEEP_DAYS 日より古いものを消す
fn prune(dir: &Path, now: SystemTime) {
    let Some(limit) = now.checked_sub(Duration::from_secs(KEEP_DAYS * 86_400)) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let is_json = if cfg!(windows) {
            name.to_lowercase().ends_with(".json")
        } else {
            name.ends_with(".json")
        };
        if !is_json {
            continue;
        }
        if e.metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|m| m < limit)
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - hook の入力: tool_input.command の文字列と argv の並びを読み、cwd が無ければ空 (元の commandsFromPayload)
    //! - 止める文: 1 文目は元と同じ形。印の付け方は exe の `ref-review mark` で、PowerShell の tool なら `& '<exe>'`、ほかは Git Bash の形
    //!   (パスの `'` は shell ごとに逃がす)
    //! - 知らせ: systemMessage だけで、許す・止めるを決めない
    //! - 印: 元と同じ並び・字下げの JSON、時刻は UTC の `+00:00`。古い印 (90 日より前) だけを消し、`.json` でないファイルは残す
    //! - パス: Windows の `\\?\` を外し、base からの相対は `/` 区切り
    //!
    //! 本物の git の repo で流す試験 (止める・通す・印の CLI) と元との突き合わせは tests/ref_review_gate.rs。

    use super::*;
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::json;

    #[test]
    fn payload_forms() {
        let (c, cwd) =
            commands_from_payload(&json!({"cwd": "/r", "tool_input": {"command": "gh pr create"}}));
        assert_eq!(c, vec![Input::Text("gh pr create".to_string())]);
        assert_eq!(cwd, "/r");
        let (c, _) =
            commands_from_payload(&json!({"tool_input": {"command": ["gh", "pr", "new"]}}));
        assert_eq!(
            c,
            vec![Input::Argv(vec!["gh".into(), "pr".into(), "new".into()])]
        );
        let (c, cwd) =
            commands_from_payload(&json!({"cwd": 3, "tool_input": {"command": ["gh", 1]}}));
        assert!(c.is_empty() && cwd.is_empty());
        assert!(commands_from_payload(&json!([1])).0.is_empty());
        assert!(
            commands_from_payload(&json!({"tool_input": "x"}))
                .0
                .is_empty()
        );
    }

    #[test]
    fn deny_text_names_the_skill_and_the_mark_command() {
        let sys = FakeSys::new(|_| unreachable!()).with_exe(Path::new(
            "C:\\Users\\o'neil\\.claude\\hooks\\dotfiles-claude.exe",
        ));
        let skill = Skill {
            name: "demo-ref-review".to_string(),
            dir: PathBuf::from("/r/.claude/skills/demo-ref-review"),
            gate: Gate::Go,
        };
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let bash = deny_reason(&skill, "HEAD", sha, Path::new("/r"), false, &sys);
        assert!(bash.starts_with("demo-ref-review: 今の HEAD (0123456789ab) は、まだ review の skill demo-ref-review で確かめていません (変えた名前の参照元と、文字で結ばれた所)。"), "{bash}");
        assert!(
            bash.contains(".claude/skills/demo-ref-review/SKILL.md の手順"),
            "{bash}"
        );
        assert!(bash.contains("'C:\\Users\\o'\\''neil\\.claude\\hooks\\dotfiles-claude.exe' ref-review mark --note"), "{bash}");
        assert!(
            bash.contains(
                "(go -C .claude/skills/demo-ref-review/scripts tool pr_gate mark と同じ印を書く。Go は要らない)"
            ),
            "{bash}"
        );
        let old = Skill {
            gate: Gate::Python,
            ..skill.clone()
        };
        let old = deny_reason(&old, "HEAD", sha, Path::new("/r"), false, &sys);
        assert!(
            old.contains(
                "(python3 .claude/skills/demo-ref-review/scripts/pr_gate.py mark と同じ印を書く。python3 は要らない)"
            ),
            "{old}"
        );
        assert!(
            bash.contains("REF_REVIEW_SKIP='<わけ>'")
                && bash.contains("$env:REF_REVIEW_SKIP='<わけ>';"),
            "{bash}"
        );
        let ps = deny_reason(&skill, "topic", sha, Path::new("/r"), true, &sys);
        assert!(
            ps.starts_with("demo-ref-review: topic (0123456789ab) は、"),
            "{ps}"
        );
        assert!(
            ps.contains(
                "& 'C:\\Users\\o''neil\\.claude\\hooks\\dotfiles-claude.exe' ref-review mark --note"
            ),
            "{ps}"
        );
    }

    #[test]
    fn notice_only_informs() {
        let v: Value = serde_json::from_str(notice("git が見つかりません").trim()).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 1, "{v}");
        assert!(
            v["systemMessage"]
                .as_str()
                .unwrap()
                .contains("止めずに通します"),
            "{v}"
        );
    }

    #[test]
    fn mark_file_shape_and_prune() {
        let text = mark_json("abc", "demo", "2026-12-14T03:04:05+00:00", "見た \"x\"");
        assert_eq!(
            text,
            "{\n  \"head\": \"abc\",\n  \"note\": \"見た \\\"x\\\"\",\n  \"reviewed_at\": \"2026-12-14T03:04:05+00:00\",\n  \"skill\": \"demo\"\n}\n"
        );
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["note"], "見た \"x\"");
        assert_eq!(
            reviewed_at(SystemTime::UNIX_EPOCH + Duration::from_secs(1_765_681_445)),
            "2025-12-14T03:04:05+00:00"
        );
        let t = TempDir::new("ref-review-prune");
        let old = t.write("old.json", "{}");
        let new = t.write("new.json", "{}");
        let other = t.write("keep.txt", "x");
        let past = SystemTime::now() - Duration::from_secs(100 * 86_400);
        for p in [&old, &other] {
            std::fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(past)
                .unwrap();
        }
        prune(t.path(), SystemTime::now());
        assert!(!old.exists() && new.exists() && other.exists());
    }

    #[test]
    fn display_paths() {
        assert_eq!(plain(Path::new(r"\\?\C:\x\y")), r"C:\x\y");
        assert_eq!(plain(Path::new(r"\\?\UNC\srv\share\x")), r"\\srv\share\x");
        assert_eq!(plain(Path::new("/r/x")), "/r/x");
        assert_eq!(
            relative(Path::new("/r/.claude/skills/s/SKILL.md"), Path::new("/r")),
            ".claude/skills/s/SKILL.md"
        );
        assert_eq!(
            relative(Path::new("/elsewhere/SKILL.md"), Path::new("/r")),
            "/elsewhere/SKILL.md"
        );
    }
}
