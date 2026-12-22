//! hook ref-review-gate (`claude-hook ref-review-gate`) と印の CLI (`ref-review mark|status`) を一時的な git の repo で流し、写した元
//! (この repo の `.claude/skills/pjp-dotfiles-ref-review/scripts/pr_gate.py`。agent-skills の pjp-ref-review-builder の雛形の写し) と
//! 食い違わないかを見る (dotfiles-private の docs/adr/165_win_ref_review_gate_*)。
//!
//! ## 確かめること
//!
//! - 見本 (`tests/fixtures/ref-review-gate/cases.json`。元の試験 test_pr_gate.py の例と足した例) の止める・通すが、Bash と PowerShell の
//!   tool で見本どおり
//! - 元の試験の場面: ほかの repo・git の repo の外は通す。cd の先の repo で見る (`$(…)` はそこで効いている cwd、サブシェルの中の cd は外に
//!   漏らさない)。`--head`・`gh pr ready <branch>` はその branch の commit。印を付けると通り、commit を足すとまた止める。印は worktree
//!   どうしで共有する。SKILL.md が無い skill は見ない
//! - 印の CLI: mark は commit していない変更があれば付けず (1)、追っていない新しいファイルは知らせて付け、90 日より古い印を消す。status は
//!   あれば 0・無ければ 1。repo の外・skill が 2 つあって選ばない は 2
//! - exe だけの所: CLAUDE_PROJECT_DIR の project の skill を使い (無ければ入力の cwd から上へ探す)、skill の無い project では止めない。
//!   止める文の印の付け方は tool ごとの書き方。REF_REVIEW_IGNORE_MARKS なら印を見ない。git が無ければ止めずに知らせる。壊れた入力は黙る。
//!   argv の並びのコマンドも読む。skill が 2 つなら、どちらの印も要る。Windows では入力の cwd・CLAUDE_PROJECT_DIR・cd の先が Git Bash の
//!   形 (`/c/…`) でも読む
//! - agy の `Cwd`・Codex の `workdir` が指す repo を見る (hook の入力の cwd が別の repo でも。無い dir なら入力の cwd の repo)
//! - 元との突き合わせ (hook): python3 があれば (Linux の CI は DOTFILES_WIN_PY_PARITY=1 で必須。Windows は飛ばす)、上の hook の入力を全部、元の
//!   `pr_gate.py hook --agent claude` にも流し、止める・通すと止める文の 1 文目が同じ。exe の mark が付けた印を元が読み、元の mark が付けた
//!   印を exe が読む
//! - 元との突き合わせ (見分け): 見本と、断片を組み合わせて字を差し替えたコマンド (種を決めた乱数) を、Rust の scan_commands と元の
//!   scan_commands に流し、止める候補 (cwd・rev)・通す印・読めない (例外) が同じ。python3 が無ければ飛ばす (環境変数 DOTFILES_WIN_PYTHON に
//!   python3 を起こすコマンド (`wsl -d <distro> -- python3` など) を書けば、それで流す)
//! - 元の sha256 が、写した版 (`PORTED_SHA256`) と同じ。定数 (WRAPPER_OPTIONS・SHELLS・印の置き場など) と、登録の matcher が元と同じ
//! - この repo の skill の SKILL.md が書く Windows の印の付け方 (Git Bash と PowerShell) が、配る exe の名前と CLI に合う

mod common;

use common::{TempDir, which};
use dotfiles_win::hooks::ref_review::{self, scan};
use dotfiles_win::steps::claude_hook::REGISTRATIONS;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SKILL: &str = "demo-ref-review";

/// dotfiles の repo の中のパス (`rel` は `/` 区切り)
fn repo_file(rel: &str) -> PathBuf {
    let mut p = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    for seg in rel.split('/') {
        p.push(seg);
    }
    p
}

/// 写した元 (改行を LF にそろえる。Windows の checkout は CRLF になりうる)
fn source() -> String {
    std::fs::read_to_string(repo_file(
        ".claude/skills/pjp-dotfiles-ref-review/scripts/pr_gate.py",
    ))
    .expect("pr_gate.py を読めない")
    .replace("\r\n", "\n")
}

/// 見本の fixture
fn cases() -> Value {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ref-review-gate/cases.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect()
}

/// hook の元 (python3) を、この試験のマシンの git の repo で流せるか。Linux の CI は DOTFILES_WIN_PY_PARITY=1 で、無ければ落ちる
fn native_python() -> bool {
    let must = std::env::var("DOTFILES_WIN_PY_PARITY").is_ok_and(|v| v == "1");
    let found = cfg!(unix) && which("python3").is_some();
    if must && !found {
        panic!("DOTFILES_WIN_PY_PARITY=1 なのに python3 が無い");
    }
    found
}

/// 見分けの突き合わせに使う python3 を起こすコマンド (DOTFILES_WIN_PYTHON があればそれ。無ければ hook と同じ)
fn scan_python() -> Option<Vec<String>> {
    if let Ok(v) = std::env::var("DOTFILES_WIN_PYTHON")
        && !v.trim().is_empty()
    {
        return Some(v.split_whitespace().map(str::to_string).collect());
    }
    native_python().then(|| vec!["python3".to_string()])
}

/// 実体のパス (Windows の `\\?\` は外す)
fn real(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).unwrap();
    let s = c.to_string_lossy();
    PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

/// sh の字句で読まれるコマンドに書くパス (Windows の `\` は sh では逃がしの字なので `/` にする。Git Bash の書き方)
fn sh_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// hook の答え
#[derive(Clone, Debug, PartialEq)]
enum Decision {
    Allow,
    Deny(String),
    /// 止めずに通し、確かめられなかったことを知らせる (exe の systemMessage。元は終了コード 1)
    Notice(String),
}

impl Decision {
    fn kind(&self) -> &'static str {
        match self {
            Decision::Allow | Decision::Notice(_) => "allow",
            Decision::Deny(_) => "deny",
        }
    }

    fn reason(&self) -> &str {
        match self {
            Decision::Deny(r) | Decision::Notice(r) => r,
            Decision::Allow => "",
        }
    }
}

/// 止める文の 1 文目 (最初の「。」まで)。元と exe で同じ字
fn first_sentence(reason: &str) -> &str {
    reason
        .find('。')
        .map_or(reason, |i| &reason[..i + '。'.len_utf8()])
}

/// 一時的な repo (元の試験の helpers.py の RepoCase と同じ形): `.claude/skills/demo-ref-review/` に元の pr_gate.py と SKILL.md を置き、
/// 1 つ commit する。git の設定は流す人の設定に左右されないように、一時的なものに替える
struct World {
    _t: TempDir,
    root: PathBuf,
    home: PathBuf,
    repo: PathBuf,
    gate: PathBuf,
}

impl World {
    fn new(tag: &str) -> Self {
        let t = TempDir::new(tag);
        let root = real(t.path());
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join(".gitconfig"),
            "[user]\n\tname = test\n\temail = test@example.com\n[init]\n\tdefaultBranch = main\n[commit]\n\tgpgsign = false\n[core]\n\tautocrlf = false\n",
        )
        .unwrap();
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let w = World {
            _t: t,
            root,
            home,
            repo: repo.clone(),
            gate: repo.join(format!(".claude/skills/{SKILL}/scripts/pr_gate.py")),
        };
        w.git(&repo, &["init", "-q"]);
        w.add_skill(&repo, SKILL);
        w.commit_all(&repo, "init");
        w
    }

    /// skill を足す (scripts/pr_gate.py は元の写し)
    fn add_skill(&self, repo: &Path, name: &str) {
        let dir = repo.join(".claude").join("skills").join(name);
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(dir.join("scripts").join("pr_gate.py"), source()).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: test\n---\n"),
        )
        .unwrap();
    }

    /// 流すコマンドの環境 (git の設定と HOME を一時的なものに替え、外の GIT_*・CLAUDE_PROJECT_DIR・REF_REVIEW_* を外す)
    fn env(&self, c: &mut Command) {
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy().into_owned();
            if k.starts_with("GIT_") || k.starts_with("REF_REVIEW_") || k == "CLAUDE_PROJECT_DIR" {
                c.env_remove(&k);
            }
        }
        c.env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.home.join(".gitconfig"))
            .env("PYTHONDONTWRITEBYTECODE", "1");
    }

    fn git(&self, cwd: &Path, args: &[&str]) -> String {
        let mut c = Command::new("git");
        self.env(&mut c);
        let out = c
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?} が落ちた: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.repo.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn commit_all(&self, repo: &Path, message: &str) {
        self.git(repo, &["add", "-A"]);
        self.git(repo, &["commit", "-q", "-m", message]);
    }

    /// 印の無い repo (ほかの repo)
    fn make_other_repo(&self) -> PathBuf {
        let other = self.root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        self.git(&other, &["init", "-q"]);
        std::fs::write(other.join("a.txt"), "a\n").unwrap();
        self.commit_all(&other, "a");
        other
    }

    /// exe か元を、stdin に `input` を渡して流す (cwd は repo の外にして、入力の cwd を読むことを確かめる)
    fn run(&self, program: &mut Command, input: &[u8], envs: &[(&str, Option<&str>)]) -> Output {
        self.env(program);
        for (k, v) in envs {
            match v {
                Some(v) => program.env(k, v),
                None => program.env_remove(k),
            };
        }
        let mut child = program
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        child.wait_with_output().unwrap()
    }

    fn exe_hook(&self, input: &[u8], envs: &[(&str, Option<&str>)]) -> Decision {
        let mut c = Command::new(env!("CARGO_BIN_EXE_dotfiles-win"));
        c.args(["claude-hook", ref_review::NAME]);
        let out = self.run(&mut c, input, envs);
        assert_eq!(out.status.code(), Some(0), "exe: {}", text(&out));
        parse_exe(&out)
    }

    fn py_hook(&self, input: &[u8], envs: &[(&str, Option<&str>)]) -> Decision {
        let mut c = Command::new("python3");
        c.arg(&self.gate).args(["hook", "--agent", "claude"]);
        let out = self.run(&mut c, input, envs);
        match out.status.code() {
            Some(0) => {
                let s = String::from_utf8_lossy(&out.stdout);
                if s.trim().is_empty() {
                    return Decision::Allow;
                }
                let v: Value = serde_json::from_str(s.trim()).unwrap();
                Decision::Deny(
                    v["hookSpecificOutput"]["permissionDecisionReason"]
                        .as_str()
                        .unwrap()
                        .to_string(),
                )
            }
            // 落ちても止めない (止めない失敗)
            Some(1) => Decision::Notice(String::from_utf8_lossy(&out.stderr).into_owned()),
            other => panic!("元が {other:?} で終わった: {}", text(&out)),
        }
    }

    /// hook を exe で流し、python3 があれば元にも流して、止める・通すと止める文の 1 文目が同じかを見る
    fn hook_with(&self, payload: &Value, envs: &[(&str, Option<&str>)]) -> Decision {
        let input = payload.to_string();
        let project = self.repo.to_string_lossy().into_owned();
        let mut all: Vec<(&str, Option<&str>)> =
            vec![("CLAUDE_PROJECT_DIR", Some(project.as_str()))];
        all.extend_from_slice(envs);
        let got = self.exe_hook(input.as_bytes(), &all);
        if native_python() {
            let want = self.py_hook(input.as_bytes(), &all);
            assert_eq!(
                got.kind(),
                want.kind(),
                "元と食い違う: {payload}\nexe: {got:?}\n元: {want:?}"
            );
            if let (Decision::Deny(a), Decision::Deny(b)) = (&got, &want) {
                assert_eq!(
                    first_sentence(a),
                    first_sentence(b),
                    "止める文の 1 文目が元と違う: {payload}"
                );
            }
        }
        got
    }

    fn hook(&self, tool: &str, command: &str, cwd: &Path) -> Decision {
        let payload = json!({"tool_name": tool, "tool_input": {"command": command}, "cwd": cwd.to_string_lossy()});
        self.hook_with(&payload, &[])
    }

    fn bash(&self, command: &str) -> Decision {
        self.hook("Bash", command, &self.repo)
    }

    /// exe の `ref-review <args>` を cwd で流す
    fn exe_cli(&self, cwd: &Path, args: &[&str]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_dotfiles-win"));
        self.env(&mut c);
        c.arg("ref-review")
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn mark(&self, cwd: &Path) -> Output {
        let out = self.exe_cli(cwd, &["mark", "--note", "test"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        out
    }

    fn head(&self, cwd: &Path) -> String {
        self.git(cwd, &["rev-parse", "HEAD"]).trim().to_string()
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn parse_exe(out: &Output) -> Decision {
    let s = String::from_utf8_lossy(&out.stdout);
    if s.trim().is_empty() {
        return Decision::Allow;
    }
    let v: Value =
        serde_json::from_str(s.trim()).unwrap_or_else(|e| panic!("JSON でない ({e}): {s}"));
    if let Some(m) = v["systemMessage"].as_str() {
        assert!(v.get("hookSpecificOutput").is_none(), "{v}");
        return Decision::Notice(m.to_string());
    }
    let spec = &v["hookSpecificOutput"];
    assert_eq!(spec["hookEventName"], "PreToolUse", "{v}");
    assert_eq!(spec["permissionDecision"], "deny", "{v}");
    let reason = spec["permissionDecisionReason"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        reason.contains("/SKILL.md の手順") && reason.contains("REF_REVIEW_SKIP"),
        "{reason}"
    );
    Decision::Deny(reason)
}

#[test]
fn fixture_cases() {
    let w = World::new("rrg-fixture");
    let c = cases();
    for tool in ["Bash", "PowerShell"] {
        for (kind, want) in [("deny", "deny"), ("allow", "allow")] {
            for command in strings(&c[tool][kind]) {
                let got = w.hook(tool, &command, &w.repo);
                assert_eq!(got.kind(), want, "{tool} {command:?} -> {got:?}");
                if let Decision::Deny(reason) = &got {
                    assert!(
                        reason.contains(&format!(".claude/skills/{SKILL}/SKILL.md")),
                        "{reason}"
                    );
                }
            }
        }
    }
}

#[test]
fn other_repo_and_outside_git_are_not_gated() {
    let w = World::new("rrg-other");
    let other = w.make_other_repo();
    assert_eq!(w.hook("Bash", "gh pr create", &other), Decision::Allow);
    assert_eq!(w.hook("Bash", "gh pr create", &w.root), Decision::Allow);
}

#[test]
fn cd_in_the_command_decides_the_repo() {
    let w = World::new("rrg-cd");
    let other = w.make_other_repo();
    std::fs::create_dir_all(w.repo.join("sub")).unwrap();
    let (o, r) = (sh_path(&other), sh_path(&w.repo));
    assert_eq!(w.bash(&format!("cd {o} && gh pr create")).kind(), "allow");
    assert_eq!(w.bash(&format!("(cd {o} && gh pr create)")).kind(), "allow");
    assert_eq!(
        w.hook("Bash", &format!("cd {r} && gh pr create"), &other)
            .kind(),
        "deny"
    );
    assert_eq!(w.bash("cd sub && gh pr create").kind(), "deny");
    assert_eq!(
        w.hook(
            "Bash",
            &format!("cd {o} && cd {r}/sub && gh pr create"),
            &other
        )
        .kind(),
        "deny"
    );
}

#[test]
fn cd_reaches_substitutions_and_stays_in_subshells() {
    let w = World::new("rrg-subst");
    let other = w.make_other_repo();
    let (o, r) = (sh_path(&other), sh_path(&w.repo));
    // $(…)・`…`・展開される heredoc の中は、そこで効いている cwd で見る
    for command in [
        format!("cd {o} && PR_URL=$(gh pr create --fill) && echo $PR_URL"),
        format!("cd {o} && echo \"$(gh pr create --fill)\""),
        format!("cd {o} && echo `gh pr create`"),
        format!("cd {o} && cat <<EOF\n$(gh pr create)\nEOF"),
    ] {
        assert_eq!(w.bash(&command).kind(), "allow", "{command}");
    }
    assert_eq!(
        w.hook(
            "Bash",
            &format!("cd {r} && PR_URL=$(gh pr create --fill)"),
            &other
        )
        .kind(),
        "deny"
    );
    // サブシェルの中の cd は外に漏れない
    assert_eq!(
        w.hook(
            "Bash",
            &format!("(cd {r} && git status); gh pr create"),
            &other
        )
        .kind(),
        "allow"
    );
    assert_eq!(
        w.bash(&format!("(cd {o} && git pull) && gh pr create"))
            .kind(),
        "deny"
    );
}

#[test]
fn head_branch_and_ready_target() {
    let w = World::new("rrg-head");
    w.git(&w.repo, &["switch", "-q", "-c", "topic"]);
    w.write("a.txt", "a\n");
    w.commit_all(&w.repo, "topic");
    w.mark(&w.repo);
    w.git(&w.repo, &["switch", "-q", "main"]);
    assert_eq!(w.bash("gh pr create").kind(), "deny"); // main の HEAD には印が無い
    assert_eq!(w.bash("gh pr create --head topic"), Decision::Allow);
    assert_eq!(w.bash("gh pr create -H someone:topic"), Decision::Allow);
    assert_eq!(w.bash("gh pr ready topic"), Decision::Allow);
    let d = w.bash("gh pr ready main");
    assert!(
        first_sentence(d.reason()).starts_with(&format!("{SKILL}: main (")),
        "{d:?}"
    );
    assert_eq!(
        w.bash("gh pr create --head no-such-branch"),
        Decision::Allow
    );
}

#[test]
fn mark_lets_the_head_through_until_a_new_commit() {
    let w = World::new("rrg-mark");
    assert_eq!(w.exe_cli(&w.repo, &["status"]).status.code(), Some(1));
    let out = w.mark(&w.repo);
    assert!(text(&out).contains("印を付けました"), "{}", text(&out));
    assert_eq!(w.exe_cli(&w.repo, &["status"]).status.code(), Some(0));
    assert_eq!(w.bash("gh pr create --fill"), Decision::Allow);
    assert_eq!(
        w.hook("PowerShell", "gh pr ready", &w.repo),
        Decision::Allow
    );
    w.write("a.txt", "a\n");
    w.commit_all(&w.repo, "a");
    assert_eq!(w.bash("gh pr create --fill").kind(), "deny");
}

#[test]
fn mark_is_written_under_the_git_common_dir() {
    let w = World::new("rrg-markfile");
    w.mark(&w.repo);
    let head = w.head(&w.repo);
    let mark = w
        .repo
        .join(".git")
        .join("ref-review")
        .join(SKILL)
        .join(format!("{head}.json"));
    let data: Value = serde_json::from_str(&std::fs::read_to_string(&mark).unwrap()).unwrap();
    assert_eq!(data["head"], head.as_str());
    assert_eq!(data["skill"], SKILL);
    assert_eq!(data["note"], "test");
    assert!(
        data["reviewed_at"].as_str().unwrap().ends_with("+00:00"),
        "{data}"
    );
    let keys: Vec<&String> = data.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 4, "{data}");
    assert_eq!(w.git(&w.repo, &["status", "--porcelain"]), "");
}

#[test]
fn mark_refuses_uncommitted_changes_and_warns_about_untracked_files() {
    let w = World::new("rrg-dirty");
    w.write(
        &format!(".claude/skills/{SKILL}/SKILL.md"),
        "---\nname: x\ndescription: y\n---\nchanged\n",
    );
    let out = w.exe_cli(&w.repo, &["mark"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("commit"), "{}", text(&out));
    assert_eq!(w.bash("gh pr create").kind(), "deny");
    w.git(&w.repo, &["checkout", "--", "."]);
    w.write("forgotten.py", "x = 1\n");
    let out = w.mark(&w.repo);
    assert!(text(&out).contains("forgotten.py"), "{}", text(&out));
    assert_eq!(w.bash("gh pr create"), Decision::Allow);
}

#[test]
fn mark_is_shared_between_worktrees() {
    let w = World::new("rrg-wt");
    let wt = w.root.join("wt");
    w.git(
        &w.repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "topic",
            &wt.to_string_lossy(),
        ],
    );
    w.mark(&wt);
    // 同じ commit なので、元の worktree からも印が見える
    assert_eq!(w.hook("Bash", "gh pr create", &w.repo), Decision::Allow);
    assert_eq!(w.hook("Bash", "gh pr create", &wt), Decision::Allow);
}

#[test]
fn cli_errors_exit_2() {
    let w = World::new("rrg-cli");
    // repo の外
    assert_eq!(w.exe_cli(&w.root, &["mark"]).status.code(), Some(2));
    // skill の無い repo
    let other = w.make_other_repo();
    let out = w.exe_cli(&other, &["status"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("見つかりません"), "{}", text(&out));
    // 知らない引数・値の無い --note
    assert_eq!(
        w.exe_cli(&w.repo, &["mark", "--bogus"]).status.code(),
        Some(2)
    );
    assert_eq!(
        w.exe_cli(&w.repo, &["mark", "--note"]).status.code(),
        Some(2)
    );
    assert_eq!(
        w.exe_cli(&w.repo, &["status", "--note", "x"]).status.code(),
        Some(2)
    );
    assert_eq!(w.exe_cli(&w.repo, &["nope"]).status.code(), Some(2));
    let help = w.exe_cli(&w.repo, &["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(text(&help).contains("ref-review mark"), "{}", text(&help));
}

#[test]
fn old_marks_are_pruned() {
    let w = World::new("rrg-prune");
    let dir = w.repo.join(".git").join("ref-review").join(SKILL);
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join("0000000000000000000000000000000000000000.json");
    std::fs::write(&old, "{}\n").unwrap();
    let past = std::time::SystemTime::now() - std::time::Duration::from_secs(91 * 86_400);
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(past)
        .unwrap();
    w.mark(&w.repo);
    assert!(!old.exists());
    assert!(dir.join(format!("{}.json", w.head(&w.repo))).is_file());
}

#[test]
fn missing_skill_md_is_not_gated() {
    let w = World::new("rrg-noskillmd");
    std::fs::remove_file(w.repo.join(format!(".claude/skills/{SKILL}/SKILL.md"))).unwrap();
    // 元は止めずに通す (終了コード 1)。exe は skill と見ない
    assert_eq!(w.bash("gh pr create").kind(), "allow");
    assert_eq!(w.bash("ls").kind(), "allow");
}

#[test]
fn broken_input_is_silent() {
    let w = World::new("rrg-broken");
    for input in [
        &b"{not json"[..],
        b"",
        b"[1]",
        b"{\"tool_input\": {\"command\": 3}}",
    ] {
        assert_eq!(
            w.exe_hook(input, &[]),
            Decision::Allow,
            "{}",
            String::from_utf8_lossy(input)
        );
    }
}

#[test]
fn argv_commands_are_read() {
    let w = World::new("rrg-argv");
    let payload = json!({"tool_name": "Bash", "tool_input": {"command": ["bash", "-lc", "gh pr create"]}, "cwd": w.repo.to_string_lossy()});
    assert_eq!(w.hook_with(&payload, &[]).kind(), "deny");
    let payload = json!({"tool_name": "Bash", "tool_input": {"command": ["gh", "pr", "view"]}, "cwd": w.repo.to_string_lossy()});
    assert_eq!(w.hook_with(&payload, &[]), Decision::Allow);
}

#[test]
fn project_dir_decides_the_skill() {
    let w = World::new("rrg-project");
    let other = w.make_other_repo();
    let payload = json!({"tool_name": "Bash", "tool_input": {"command": "gh pr create"}, "cwd": w.repo.to_string_lossy()});
    // skill の無い project の会話では止めない (repo の hook が登録されていないのと同じ)
    let o = other.to_string_lossy().into_owned();
    assert_eq!(
        w.exe_hook(
            payload.to_string().as_bytes(),
            &[("CLAUDE_PROJECT_DIR", Some(o.as_str()))]
        ),
        Decision::Allow
    );
    // CLAUDE_PROJECT_DIR が無ければ、入力の cwd から上へ探す
    assert_eq!(
        w.exe_hook(payload.to_string().as_bytes(), &[]).kind(),
        "deny"
    );
    std::fs::create_dir_all(w.repo.join("deep").join("er")).unwrap();
    let payload = json!({"tool_name": "Bash", "tool_input": {"command": "gh pr create"}, "cwd": w.repo.join("deep").join("er").to_string_lossy()});
    assert_eq!(
        w.exe_hook(payload.to_string().as_bytes(), &[]).kind(),
        "deny"
    );
}

/// agy の run_command の Cwd・Codex のシェルの workdir が指す repo を見る
#[test]
fn agent_command_dir_decides_the_repo() {
    let w = World::new("rrg-agent-dir");
    let other = w.make_other_repo();
    let run = |hook: &str, input: Value| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_dotfiles-win"));
        c.args([hook, ref_review::NAME]);
        let out = w.run(&mut c, input.to_string().as_bytes(), &[]);
        assert_eq!(out.status.code(), Some(0), "{hook}: {}", text(&out));
        String::from_utf8_lossy(&out.stdout).contains("\"deny\"")
    };
    let missing = w.root.join("no-such-dir");
    for (cwd, dir, want) in [
        (&other, w.repo.as_path(), true),
        (&w.repo, other.as_path(), false),
        (&w.repo, missing.as_path(), true),
        (&other, missing.as_path(), false),
        (&other, Path::new("../repo"), true),
        (&w.repo, Path::new("../other"), false),
    ] {
        let (cwd, dir) = (cwd.to_string_lossy(), dir.to_string_lossy());
        let agy = json!({ "cwd": cwd, "toolCall": { "name": "run_command",
            "args": { "CommandLine": "gh pr create", "Cwd": dir } } });
        assert_eq!(run("agy-hook", agy), want, "agy: {cwd} {dir}");
        let codex = json!({ "cwd": cwd, "tool_name": "Bash",
            "tool_input": { "command": "gh pr create", "workdir": dir } });
        assert_eq!(run("codex-hook", codex), want, "codex: {cwd} {dir}");
    }
}

#[test]
fn deny_text_shows_the_mark_command_for_the_tool() {
    let w = World::new("rrg-text");
    // 印の付け方は、この exe (hook を流した exe のパス) の ref-review mark
    let exe = Path::new(env!("CARGO_BIN_EXE_dotfiles-win"))
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let tail = format!("{exe}' ref-review mark --note '<確かめた結果を 1 行>'");
    let bash = w.bash("gh pr create");
    assert!(
        bash.reason().contains("印は '") && bash.reason().contains(&tail),
        "{bash:?}"
    );
    assert!(
        bash.reason().contains(&format!(
            "python3 .claude/skills/{SKILL}/scripts/pr_gate.py mark"
        )),
        "{bash:?}"
    );
    let ps = w.hook("PowerShell", "gh pr create", &w.repo);
    assert!(
        ps.reason().contains("印は & '") && ps.reason().contains(&tail),
        "{ps:?}"
    );
    assert!(
        ps.reason().contains("$env:REF_REVIEW_SKIP='<わけ>';"),
        "{ps:?}"
    );
}

#[test]
fn ignore_marks_and_missing_git() {
    let w = World::new("rrg-env");
    w.mark(&w.repo);
    let payload = json!({"tool_name": "Bash", "tool_input": {"command": "gh pr create"}, "cwd": w.repo.to_string_lossy()});
    assert_eq!(w.hook_with(&payload, &[]), Decision::Allow);
    assert_eq!(
        w.hook_with(&payload, &[("REF_REVIEW_IGNORE_MARKS", Some("1"))])
            .kind(),
        "deny"
    );
    // git が無ければ止めずに知らせる (元は終了コード 1)。gh pr でないコマンドは git を探さずに黙って通す
    let empty = w.root.join("empty-path");
    std::fs::create_dir_all(&empty).unwrap();
    let path = empty.to_string_lossy().into_owned();
    let project = w.repo.to_string_lossy().into_owned();
    let envs = [
        ("PATH", Some(path.as_str())),
        ("CLAUDE_PROJECT_DIR", Some(project.as_str())),
    ];
    let d = w.exe_hook(payload.to_string().as_bytes(), &envs);
    assert!(
        matches!(&d, Decision::Notice(m) if m.contains("git")),
        "{d:?}"
    );
    let ls = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "cwd": w.repo.to_string_lossy()});
    assert_eq!(
        w.exe_hook(ls.to_string().as_bytes(), &envs),
        Decision::Allow
    );
}

#[test]
fn two_skills_need_both_marks() {
    let w = World::new("rrg-two");
    w.add_skill(&w.repo, "api-ref-review");
    w.commit_all(&w.repo, "two");
    let out = w.exe_cli(&w.repo, &["mark"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("--skill"), "{}", text(&out));
    let out = w.exe_cli(&w.repo, &["mark", "--skill", SKILL]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let d = w.exe_hook(
        json!({"tool_name": "Bash", "tool_input": {"command": "gh pr create"}, "cwd": w.repo.to_string_lossy()}).to_string().as_bytes(),
        &[("CLAUDE_PROJECT_DIR", Some(w.repo.to_string_lossy().as_ref()))],
    );
    assert!(d.reason().starts_with("api-ref-review: "), "{d:?}");
    let out = w.exe_cli(&w.repo, &["mark", "--skill=api-ref-review"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(
        w.exe_cli(&w.repo, &["status", "--skill", "api-ref-review"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(w.bash("gh pr create"), Decision::Allow);
}

/// 元の mark が付けた印を exe が読む (exe の mark が付けた印を元が読むことは、hook_with の突き合わせが見る)
#[test]
fn marks_written_by_the_original_are_read() {
    if !native_python() {
        return;
    }
    let w = World::new("rrg-pymark");
    let mut c = Command::new("python3");
    w.env(&mut c);
    let out = c
        .arg(&w.gate)
        .args(["mark", "--note", "by python"])
        .current_dir(&w.repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(w.bash("gh pr create"), Decision::Allow);
    assert_eq!(w.exe_cli(&w.repo, &["status"]).status.code(), Some(0));
}

/// Windows: 入力の cwd・CLAUDE_PROJECT_DIR・cd の先が Git Bash の形 (`/c/…`) でも読む
#[test]
fn git_bash_paths_on_windows() {
    if !cfg!(windows) {
        return;
    }
    let w = World::new("rrg-msys");
    let other = w.make_other_repo();
    let msys = |p: &Path| {
        let s = sh_path(p);
        format!("/{}{}", s[..1].to_ascii_lowercase(), &s[2..])
    };
    let project = msys(&w.repo);
    let envs = [("CLAUDE_PROJECT_DIR", Some(project.as_str()))];
    let at = |cwd: String, command: &str| {
        json!({"tool_name": "Bash", "tool_input": {"command": command}, "cwd": cwd}).to_string()
    };
    let d = w.exe_hook(at(msys(&w.repo), "gh pr create").as_bytes(), &envs);
    assert_eq!(d.kind(), "deny", "{d:?}");
    let d = w.exe_hook(
        at(
            msys(&other),
            &format!("cd {} && gh pr create", msys(&w.repo)),
        )
        .as_bytes(),
        &envs,
    );
    assert_eq!(d.kind(), "deny", "{d:?}");
    let d = w.exe_hook(
        at(
            msys(&w.repo),
            &format!("cd {} && gh pr create", msys(&other)),
        )
        .as_bytes(),
        &envs,
    );
    assert_eq!(d, Decision::Allow);
}

/// この repo の skill (pjp-dotfiles-ref-review) が書く Windows の印の付け方が、配る exe の名前と CLI に合う
#[test]
fn skill_shows_the_windows_mark_command() {
    let md = std::fs::read_to_string(repo_file(".claude/skills/pjp-dotfiles-ref-review/SKILL.md"))
        .unwrap();
    let exe = dotfiles_win::steps::claude_settings::HOOK_EXE;
    for want in [
        format!("\"$USERPROFILE/.claude/hooks/{exe}\" ref-review mark --note"),
        format!("& \"$env:USERPROFILE\\.claude\\hooks\\{exe}\" ref-review mark --note"),
    ] {
        assert!(md.contains(&want), "SKILL.md に {want} が無い");
    }
    let w = World::new("rrg-skillmd");
    let help = w.exe_cli(&w.repo, &["--help"]);
    assert!(
        text(&help).contains("ref-review mark [--note <文>]"),
        "{}",
        text(&help)
    );
}

// ---- 写した元と同じか (sha256・定数)

#[test]
fn ported_from_this_version() {
    let got = dotfiles_win::fsutil::sha256_bytes(source().as_bytes());
    assert_eq!(
        got,
        ref_review::PORTED_SHA256,
        "pr_gate.py (.claude/skills/pjp-dotfiles-ref-review/scripts/pr_gate.py) が、Rust に写した版から変わった。差分を見て、見分け・印・止める文・\
         落ちたときの扱いに関わる変更なら win/runner/src/hooks/ref_review/ を同じに直し (試験の見本も足す)、PORTED_SHA256 を {got} にする"
    );
}

/// `NAME = (…)` の中の文字列 (元の表は "…" だけで書く)
fn py_tuple(src: &str, name: &str) -> Vec<String> {
    let start = src
        .find(&format!("\n{name} = ("))
        .unwrap_or_else(|| panic!("{name} が無い"));
    let rest = &src[start..];
    let end = rest.find(")\n").unwrap();
    quoted(&rest[..end])
}

fn quoted(s: &str) -> Vec<String> {
    s.split('"')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, x)| x.to_string())
        .collect()
}

fn py_value(src: &str, name: &str) -> String {
    let line = src
        .lines()
        .find(|l| l.starts_with(&format!("{name} = ")))
        .unwrap_or_else(|| panic!("{name} が無い"));
    line[name.len() + 3..].trim().trim_matches('"').to_string()
}

#[test]
fn constants_follow_the_original() {
    let src = source();
    let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(py_tuple(&src, "GATED"), v(&scan::GATED));
    assert_eq!(py_tuple(&src, "NOT_GATED_FLAGS"), v(&scan::NOT_GATED_FLAGS));
    assert_eq!(py_tuple(&src, "SHELLS"), v(&scan::SHELLS));
    assert_eq!(py_tuple(&src, "POWERSHELLS"), v(&scan::POWERSHELLS));
    assert_eq!(py_tuple(&src, "KEYWORDS"), v(&scan::KEYWORDS));
    assert_eq!(py_tuple(&src, "GIT_REPO_ENV"), v(&ref_review::GIT_REPO_ENV));
    assert_eq!(py_value(&src, "SKIP_VAR"), scan::SKIP_VAR);
    assert_eq!(
        py_value(&src, "IGNORE_MARKS_VAR"),
        ref_review::IGNORE_MARKS_VAR
    );
    assert_eq!(py_value(&src, "MARK_DIR"), ref_review::MARK_DIR);
    assert_eq!(
        py_value(&src, "KEEP_DAYS"),
        ref_review::KEEP_DAYS.to_string()
    );
    assert_eq!(py_value(&src, "MAX_DEPTH"), scan::MAX_DEPTH.to_string());
    // WRAPPER_OPTIONS: `"名前": ("…", …),` の行の並び
    let start = src.find("\nWRAPPER_OPTIONS = {").unwrap();
    let body = &src[start..start + src[start..].find("\n}\n").unwrap()];
    let table: Vec<(String, Vec<String>)> = body
        .lines()
        .skip(2)
        .map(|l| {
            let q = quoted(l);
            (q[0].clone(), q[1..].to_vec())
        })
        .collect();
    let ours: Vec<(String, Vec<String>)> = scan::WRAPPER_OPTIONS
        .iter()
        .map(|(n, o)| (n.to_string(), v(o)))
        .collect();
    assert_eq!(table, ours);
    // 登録の matcher は、元が Claude Code に登録する matcher (SHELL_TOOLS["claude"] を | でつないだもの) と同じ
    let line = src
        .lines()
        .find(|l| l.trim_start().starts_with("\"claude\": ("))
        .unwrap();
    let tools = quoted(line)[1..].join("|");
    let ours: Vec<&str> = REGISTRATIONS
        .iter()
        .filter(|r| r.3 == ref_review::NAME)
        .map(|r| r.1)
        .collect();
    assert_eq!(ours, vec![tools.as_str()]);
}

// ---- 見分けの突き合わせ (Rust の scan_commands と元の scan_commands)

/// 種を決めた乱数 (xorshift64*)
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len())]
    }
}

const SIMPLE: &[&str] = &[
    "gh pr create",
    "gh pr create --fill",
    "gh pr new",
    "gh pr ready",
    "gh pr ready 42",
    "gh pr ready #4",
    "gh pr ready topic",
    "gh pr ready https://example.com/o/r/pull/1",
    "gh pr ready --undo",
    "gh pr view",
    "gh pr list",
    "gh -R o/r pr create",
    "gh pr --repo=o/r create",
    "gh pr -Ro/r new",
    "gh --repo o/r pr ready",
    "gh pr create --head topic",
    "gh pr create -H me:topic",
    "gh pr create -Htopic",
    "gh pr create --head=a:b:c",
    "gh pr create --head",
    "gh pr create -H",
    "gh pr create --help",
    "gh pr create -h",
    "gh pr create --dry-run",
    "gh.exe pr create",
    "/usr/bin/gh pr create",
    "C:\\\\bin\\\\gh.EXE pr new",
    "'C:\\bin\\gh.exe' pr ready",
    "GH pr create",
    "gh pr",
    "gh",
    "gh api repos/o/r/pulls",
    "echo gh pr create",
    "git commit -m 'gh pr create'",
    "ls -la",
    "true",
    "git push -u origin HEAD",
    "gh pr ready -- topic",
    "gh pr ready ٣",
    "gh pr ready ²",
    "gh pr ready 2>/dev/null",
];
const PREFIX: &[&str] = &[
    "",
    "",
    "",
    "",
    "X=1 ",
    "GH_TOKEN=x ",
    "REF_REVIEW_SKIP=x ",
    "REF_REVIEW_SKIP= ",
    "REF_REVIEW_SKIP=' ' ",
    "$env:REF_REVIEW_SKIP='y'; ",
    "$Env:ref_review_skip=z; ",
    "$env:REF_REVIEW_SKIP = 'w'; ",
    "export REF_REVIEW_SKIP=d; ",
    "env ",
    "env -u X ",
    "env -- ",
    "env A=1 B=2 ",
    "sudo -u u ",
    "sudo -- ",
    "doas -u u ",
    "timeout 5 ",
    "timeout -s KILL 5 ",
    "timeout -- 5 ",
    "nohup ",
    "nice -n 3 ",
    "ionice -c 2 ",
    "stdbuf -o L ",
    "xargs -I {} ",
    "xargs -n1 ",
    "time ",
    "time -f %e ",
    "command ",
    "builtin ",
    "exec ",
    "exec -a x ",
    "caffeinate -w 1 ",
    "op run -- ",
    "op run --env-file=.env -- ",
    "mise exec -- ",
    "nix develop -c ",
    "nix develop --command ",
    "nix run x -- ",
    "direnv exec . ",
    "direnv allow ",
    "! ",
    "if ",
    "then ",
    "do ",
    "{ ",
    "& ",
    "while ",
    "elif ",
];
const CDS: &[&str] = &[
    "cd sub",
    "cd ..",
    "cd /tmp",
    "cd /w/other",
    "cd \"$X\"",
    "cd -",
    "cd",
    "cd ~",
    "cd ~/x",
    "pushd sub",
    "popd",
    "cd -P sub",
    "cd -- sub",
    "cd ./a/../b",
    "cd //srv/x",
    "cd ///x",
    "cd a/../../..",
    "cd `pwd`",
    "pushd /w/repo/sub",
];
const MISC: &[&str] = &[
    "echo $((1 << 2))",
    "cat <<< x",
    "x &> f",
    "a 2>&1",
    "echo hi # gh pr create",
    "# gh pr create",
    "echo 'it''s'",
    "echo \"a\\\"b\"",
    "printf '%s' \"$(echo x)\"",
    "cat > n.md <<'EOF'\ngh pr create\nEOF",
    "echo $(( (1+2) ))",
    "a=$(( 2 << 1 ))",
    "cat <<EOF\nplain\nEOF",
    "echo \\# x",
    "x=1;y=2",
];
const SEPS: &[&str] = &[
    "; ", " && ", " || ", " | ", " & ", "\n", ";", " |& ", "\r\n",
];
const MUTATE: &[char] = &[
    '\'', '"', '\\', '$', '(', ')', '`', '#', '<', '>', ';', '&', '|', ' ', '\n', '\t', '-', '{',
    '}', '=', 'E', 'O', 'F', 'É', '\u{a0}', '\u{1c}', '\u{2028}', '\u{3000}', '٣', '\u{e9}',
];

fn simple(r: &mut Rng) -> String {
    match r.below(10) {
        0..=5 => format!("{}{}", r.pick(PREFIX), r.pick(SIMPLE)),
        6 | 7 => r.pick(CDS).to_string(),
        _ => r.pick(MISC).to_string(),
    }
}

/// 1 つのコマンド (深さ `depth` まで包む)
fn gen_command(r: &mut Rng, depth: u32) -> String {
    let n = 1 + r.below(3);
    let mut out = String::new();
    for k in 0..n {
        if k > 0 {
            out.push_str(r.pick(SEPS));
        }
        let wrap = depth < 3 && r.below(3) == 0;
        if !wrap {
            out.push_str(&simple(r));
            continue;
        }
        let inner = gen_command(r, depth + 1);
        let single = inner.replace('\'', "'\\''");
        let double = inner
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "\\$")
            .replace('`', "\\`");
        let wrapped = match r.below(22) {
            0 => format!("bash -c '{single}'"),
            1 => format!("sh -lc \"{double}\""),
            2 => format!("sh -c \"{inner}\""),
            3 => format!("zsh -o x -c '{single}'"),
            4 => format!("pwsh -NoProfile -Command {inner}"),
            5 => format!("powershell -c '{single}'"),
            6 => format!("cmd /c {inner}"),
            7 => format!("eval '{single}'"),
            8 => format!("nix-shell --run '{single}'"),
            9 => format!("x=$({inner})"),
            10 => format!("echo `{inner}`"),
            11 => format!("echo \"$({inner})\""),
            12 => format!("({inner})"),
            13 => format!("{{ {inner}; }}"),
            14 => format!("cat <<EOF\n{inner}\nEOF"),
            15 => format!("cat <<'EOF'\n{inner}\nEOF"),
            16 => format!("cat <<-EOF\n\t{inner}\n\tEOF"),
            17 => format!("cat <<\"E\"\n{inner}\nE"),
            18 => format!("cat <<\\EOF\n$({inner})\nEOF"),
            19 => format!("cat <<EOF\n$({inner})\nEOF"),
            20 => format!("if true; then {inner}; fi"),
            _ => format!("cat <<A <<B\n$({inner})\nA\n`{inner}`\nB"),
        };
        out.push_str(&wrapped);
    }
    out
}

/// 字を差し替える (足す・消す)
fn mutate(r: &mut Rng, s: &str) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    for _ in 0..1 + r.below(3) {
        let at = r.below(chars.len() + 1);
        if r.below(3) == 0 && at < chars.len() {
            chars.remove(at);
        } else {
            chars.insert(at, MUTATE[r.below(MUTATE.len())]);
        }
    }
    chars.into_iter().collect()
}

/// 字の数え方の違いが答えを変える所を狙った例 (乱数の差し替えではまず当たらない)。Python の isspace の U+001C〜U+001F (heredoc の終わりの
/// 印の後ろ・コメントの前・わけの空白)、lower() の KELVIN SIGN、isdigit の ASCII の外の数字、オプションと名前の大文字小文字
const EDGE: &[&str] = &[
    "cat <<'EOF'\u{1c}\nEOF\ngh pr create",
    "cat <<EOF\u{1f}\nEOF\n$(gh pr create)",
    "gh pr view\u{1c}# ; gh pr create",
    "gh pr view\u{a0}# ; gh pr create",
    "gh pr view\u{200b}# ; gh pr create",
    "REF_REVIEW_SKIP=\u{1c} gh pr create",
    "REF_REVIEW_SKIP=\u{3000} gh pr create",
    "$env:REF_REVIEW_S\u{212a}IP=x; gh pr create",
    "$ENV:REF_REVIEW_SKIP=x; gh pr create",
    "gh pr ready \u{0663}\u{0664}",
    "gh pr ready \u{00b2}",
    "gh pr ready 4\u{00e9}",
    "pwsh -COMMAND gh pr create",
    "pwsh -\u{ff23}ommand gh pr create",
    "PWSH -Command gh pr create",
    "GH.EXE pr create",
    "gh.Exe pr create",
    "cmd /C gh pr new",
    "nix develop --COMMAND gh pr create",
    "nix-shell --RUN 'gh pr create'",
    "gh pr create -H\u{e9}topic",
    "gh pr create --head=\u{e9}:x",
];

fn corpus() -> Vec<String> {
    let c = cases();
    let mut seeds: Vec<String> = EDGE.iter().map(|s| s.to_string()).collect();
    for tool in ["Bash", "PowerShell"] {
        for kind in ["deny", "allow"] {
            seeds.extend(strings(&c[tool][kind]));
        }
    }
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    let mut all = seeds.clone();
    for _ in 0..3000 {
        all.push(gen_command(&mut r, 0));
    }
    for _ in 0..2000 {
        let base = if r.below(2) == 0 {
            seeds[r.below(seeds.len())].clone()
        } else {
            gen_command(&mut r, 1)
        };
        all.push(mutate(&mut r, &base));
    }
    all
}

fn rust_scan(command: &str, cwd: &str, home: &str) -> Value {
    let paths = scan::Paths {
        home: Some(home.to_string()),
        windows: false,
    };
    match scan::scan_commands(&[scan::Input::Text(command.to_string())], Some(cwd), &paths) {
        Ok(s) => json!({
            "gated": s.gated.iter().map(|g| json!([g.cwd, g.rev])).collect::<Vec<_>>(),
            "skip": s.skip,
        }),
        Err(e) => json!({"error": e.0}),
    }
}

const DRIVER: &str = r#"
import json, os, sys
os.environ["HOME"] = DATA["home"]
ns = {"__name__": "pr_gate_under_test"}
exec(compile(DATA["source"], "pr_gate.py", "exec"), ns)
out = []
for c in DATA["commands"]:
    try:
        s = ns["scan_commands"]([c], DATA["cwd"])
        out.append({"gated": [[g.cwd, g.rev] for g in s.gated], "skip": s.skip})
    except Exception as e:
        out.append({"error": type(e).__name__ + ": " + str(e)})
sys.stdout.write(json.dumps(out))
"#;

#[test]
fn scan_matches_the_original() {
    let Some(python) = scan_python() else {
        return;
    };
    let commands = corpus();
    let (cwd, home) = ("/w/repo", "/home/u");
    let data = json!({"source": source(), "commands": commands, "cwd": cwd, "home": home});
    // データは python の文字列の literal (JSON の文字列の書き方は python でも読める) として、プログラムに埋め込む
    let program = format!(
        "import json\nDATA = json.loads({})\n{DRIVER}",
        Value::String(data.to_string())
    );
    let mut child = Command::new(&python[0])
        .args(&python[1..])
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3 を起こせない");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(program.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "python3 が落ちた: {}", text(&out));
    let theirs: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(theirs.len(), commands.len());
    let mut diffs = Vec::new();
    for (command, want) in commands.iter().zip(&theirs) {
        let got = rust_scan(command, cwd, home);
        let same = match (got.get("error"), want.get("error")) {
            (Some(_), Some(_)) => true,
            (None, None) => &got == want,
            _ => false,
        };
        if !same {
            diffs.push(format!("{command:?}\n  Rust: {got}\n  元:   {want}"));
        }
    }
    let gated = theirs
        .iter()
        .filter(|v| v["gated"].as_array().is_some_and(|a| !a.is_empty()))
        .count();
    let skipped = theirs.iter().filter(|v| v["skip"] == true).count();
    let errors = theirs.iter().filter(|v| v.get("error").is_some()).count();
    eprintln!(
        "見分けの突き合わせ: {} 件 (止める候補あり {gated}・通す印あり {skipped}・読めない {errors})",
        commands.len()
    );
    assert!(
        diffs.is_empty(),
        "{} / {} 件が元と食い違う (止める候補のある例は {gated} 件):\n{}",
        diffs.len(),
        commands.len(),
        diffs
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    // 生成した例が、止める候補のあるもの・通す印のあるもの・読めないものを含む (偏っていない)
    assert!(
        gated > commands.len() / 5,
        "止める候補のある例が少ない: {gated}"
    );
    assert!(theirs.iter().any(|v| v["skip"] == true));
}
