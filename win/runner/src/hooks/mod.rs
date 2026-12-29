//! Windows の Claude Code の hook と status line の口 (`dotfiles-win claude-hook <名前>…`・`dotfiles-win claude-statusline`)。
//!
//! Linux の `nix/files/claude/hooks/<名前>.sh` と `nix/files/claude/statusline-command.sh` (bash と jq) を写したもの。bash の hook は jq が PATH に
//! 無いと黙って何もせず、Git for Windows は jq を同梱しない。そこで runner の claude-files が runner の exe を
//! `%USERPROFILE%\.claude\hooks\dotfiles-claude.exe` に写し、claude-hook と claude-statusline が settings.json にこの口を登録する
//! (dotfiles-private の docs/adr/065_win_claude_config_*)。手順 mise-tools が入れる jq には頼らない (mise の shims の jq は、`mise trust` の要る
//! `mise.toml` をまだ信頼していないディレクトリでは失敗する)。
//!
//! ふるまいは bash の版と同じにする。bash の版を直したら、ここも同じに直す (Linux の試験が bash の版と突き合わせる。bash と jq が無い
//! マシンでは飛ばし、`DOTFILES_WIN_BASH_PARITY=1` なら落ちる)。hook はいつも終了コード 0 で終える (止めるときは JSON の permissionDecision。
//! 入力の誤りで tool の流れを止めない)。

pub mod agy;
pub mod codex;
pub mod docs_guard;
pub mod entry;
pub mod guard;
pub mod lang_nudge;
pub mod ntn_auth_nudge;
pub mod pr_assignee_nudge;
pub mod ref_review;
pub mod run_through_nudge;
pub mod statusline;
pub mod video_offer_nudge;

use crate::process::Sys;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Windows に写した hook の名前 (`claude-hook <名前>`)。Linux の `nix/files/claude/hooks/<名前>.sh` と同じ名前 (`WINDOWS_ONLY` のものを除く)
pub const NAMES: [&str; 12] = [
    "docs-guard",
    "gist-guard",
    "install-iac-guard",
    "lang-nudge",
    "ntn-auth-nudge",
    guard::op::NAME,
    "pr-assignee-nudge",
    "public-vocab-guard",
    "ref-review-gate",
    "run-through-nudge",
    "video-offer-nudge",
    "xref-guard",
];

/// `NAMES` のうち、Linux の `nix/files/claude/hooks/` に同じ名前の bash の版が無いもの。ref-review-gate は repo の skill の pr_gate (Go) の写しで、
/// repo の `.claude/settings.json` が同じものを起こす (Go が動かない PC では黙って通るので、Windows では exe にも持つ)。op-guard は Linux の
/// op-reason-guard.sh の「打つ前」に当たる Windows の guard (Windows の op は op.exe そのもので、止める名前と打ち直し方が違う)
pub const WINDOWS_ONLY: [&str; 2] = [ref_review::NAME, guard::op::NAME];

/// Windows の agy・Codex のアダプタが、シェルのコマンドを guard と念押しに渡すときの `tool_name`。Windows の agy・Codex はシェルのコマンドを
/// PowerShell で流すので、PowerShell の書き方で読ませる (guard は `PowerShell` のときだけ PowerShell の lexer で読む)。Windows でない所
/// (Linux の CI) では、Linux の agy・Codex のアダプタ (bash) と突き合わせるため `Bash`
pub const AGENT_SHELL_TOOL: &str = if cfg!(windows) { "PowerShell" } else { "Bash" };

/// hook を流す。stdout に出す文 (JSON の 1 行と改行) を返す。黙るときは None。知らない名前も黙る (登録の誤りで tool を止めない)。
pub fn run(name: &str, raw: &str, sys: &dyn Sys) -> Option<String> {
    let input: Value = serde_json::from_str(raw).ok()?;
    match name {
        "docs-guard" => docs_guard::run(&input, sys),
        "gist-guard" => quiet(|| guard::gist::run(raw, &input, sys)),
        "install-iac-guard" => quiet(|| guard::iac::run(raw, &input, sys)),
        "lang-nudge" => quiet(|| lang_nudge::run(raw, &input, sys)),
        "ntn-auth-nudge" => quiet(|| ntn_auth_nudge::run(raw, &input, sys)),
        guard::op::NAME => quiet(|| guard::op::run(raw, &input, sys)),
        "pr-assignee-nudge" => pr_assignee_nudge::run(&input, sys),
        "public-vocab-guard" => quiet(|| guard::vocab::run(raw, &input, sys)),
        // 落ちたら止めずに知らせる (panic も中で受ける)
        "ref-review-gate" => ref_review::run(&input, sys),
        "run-through-nudge" => run_through_nudge::run(&input),
        "video-offer-nudge" => video_offer_nudge::run(&input, sys),
        "xref-guard" => quiet(|| guard::xref::run(raw, &input, sys)),
        _ => None,
    }
}

/// コマンドを読む guard は、思わぬ入力で panic しても黙って 0 で終える (bash の版の「何があっても exit 0」。0 と 2 のほかの終了コードは tool の
/// 流れを乱す)。panic の文は stderr に出る
fn quiet(f: impl FnOnce() -> Option<String>) -> Option<String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(None)
}

/// agy の `Cwd`・Codex の `workdir` (コマンドが走る dir。相対なら入力の `cwd` から) を guard の cwd にする。在る dir でなければ `cwd` のまま
/// (無い dir を渡すと、guard は自分の今の dir の repo を見て判定が緩む)。Windows では、どちらも Git Bash の形 (`/c/…`) でも読み、`..` と `/` をほどいた形にする
pub fn shell_cwd(cwd: &str, dir: &str) -> String {
    if dir.is_empty() {
        return cwd.to_string();
    }
    let native = |p: &str| {
        if cfg!(windows) {
            ref_review::scan::norm_windows(p)
        } else {
            p.to_string()
        }
    };
    let dir = Path::new(&native(cwd)).join(native(dir));
    if !dir.is_absolute() || !dir.is_dir() {
        return cwd.to_string();
    }
    std::path::absolute(&dir)
        .unwrap_or(dir)
        .to_string_lossy()
        .into_owned()
}

/// ホーム (Windows は `USERPROFILE`、ほかは `HOME`。Linux の hook の `${HOME}` に当たる)。
pub fn home(sys: &dyn Sys) -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    sys.env(name).filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Claude Code の設定の dir (bash の `${CLAUDE_CONFIG_DIR:-${HOME}/.claude}`)。
pub fn config_dir(sys: &dyn Sys) -> Option<PathBuf> {
    match sys.env("CLAUDE_CONFIG_DIR").filter(|s| !s.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => home(sys).map(|h| h.join(".claude")),
    }
}

/// `jq -r '<path> // empty'` を bash の `$(…)` で受けた文字列。無い・null・false は空、文字列はそのまま、ほかは JSON の文。途中が object でも
/// null でもなければ jq は落ちるので空 (bash は `|| true`)。末尾の改行は `$(…)` と同じく落とす。
pub fn field(v: &Value, path: &[&str]) -> String {
    let mut cur = v;
    for key in path {
        match cur {
            Value::Object(m) => match m.get(*key) {
                Some(next) => cur = next,
                None => return String::new(),
            },
            _ => return String::new(),
        }
    }
    let text = match cur {
        Value::Null | Value::Bool(false) => return String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(true) => "true".to_string(),
        Value::Number(n) => n.to_string(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    text.trim_end_matches('\n').to_string()
}

/// hook の答え `{hookSpecificOutput: {hookEventName, …}}` の 1 行 (jq -c の出力と同じく末尾に改行)。
pub fn answer(event: &str, fields: &[(&str, &str)]) -> String {
    let mut inner = serde_json::Map::new();
    inner.insert(
        "hookEventName".to_string(),
        Value::String(event.to_string()),
    );
    for (k, v) in fields {
        inner.insert(k.to_string(), Value::String(v.to_string()));
    }
    let mut top = serde_json::Map::new();
    top.insert("hookSpecificOutput".to_string(), Value::Object(inner));
    format!("{}\n", Value::Object(top))
}

/// skill の名前に使える字か (agy・Codex のアダプタの bash の版の `[A-Za-z0-9._-]`)
pub fn is_skill_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
}

/// `path` が skill の置き場 `dir` の `<名前>/SKILL.md` なら <名前> (agy のアダプタの bash の版の `startswith($skills) | ltrimstr($skills) |
/// capture("^(?<n>[A-Za-z0-9._-]+)/SKILL\\.md$")`)。区切りは `/` も `\` も受け、Windows では大文字小文字を区別しない。
pub fn skill_md_name_under(path: &str, dir: &std::path::Path) -> Option<String> {
    let norm = |s: &str| {
        let s = s.replace('\\', "/");
        if cfg!(windows) {
            s.to_ascii_lowercase()
        } else {
            s
        }
    };
    let base = format!("{}/", norm(&dir.to_string_lossy()).trim_end_matches('/'));
    let p = path.replace('\\', "/");
    if !norm(&p).starts_with(&base) {
        return None;
    }
    let rest = &p[base.len()..];
    let (name, file) = rest.split_once('/')?;
    let file_ok = if cfg!(windows) {
        file.eq_ignore_ascii_case("SKILL.md")
    } else {
        file == "SKILL.md"
    };
    (file_ok && !name.is_empty() && name.chars().all(is_skill_name_char)).then(|| name.to_string())
}

/// POSIX の `[[:space:]]` (grep の文字の類)。
pub fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// bash の glob の `*a*b*c*` (字がこの順に現れるか)。
pub fn contains_in_order(text: &str, parts: &[&str]) -> bool {
    let mut rest = text;
    for p in parts {
        match rest.find(p) {
            Some(i) => rest = &rest[i + p.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
pub(crate) mod parity {
    //! bash の版と突き合わせる試験の道具。bash と jq が PATH に無ければ飛ばす (`DOTFILES_WIN_BASH_PARITY=1` なら落ちる。CI の Linux の job)。

    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    /// 突き合わせを流せるか (Windows では、bash と jq が PATH にあっても流さない: bash の版は Linux の形)。
    pub fn available() -> bool {
        let must = std::env::var("DOTFILES_WIN_BASH_PARITY").is_ok_and(|v| v == "1");
        let found = cfg!(unix) && which("bash").is_some() && which("jq").is_some();
        if must && !found {
            panic!("DOTFILES_WIN_BASH_PARITY=1 なのに bash か jq が無い");
        }
        found
    }

    fn which(name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    }

    /// dotfiles の repo の中のパス (`rel` は `/` 区切り)
    pub fn repo_file(rel: &str) -> PathBuf {
        let mut p = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        for seg in rel.split('/') {
            p.push(seg);
        }
        p
    }

    /// 配った形 (入口 bash-hooks.sh・エージェントごとの直し方・hook が 1 つの dir に並ぶ) に写した dir
    pub fn deployed() -> crate::testutil::TempDir {
        let t = crate::testutil::TempDir::new("hooks-deployed");
        for agent in ["claude", "agy", "codex"] {
            let dir = repo_file(&format!("nix/files/{agent}/hooks"));
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|e| e == "sh") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    t.write(&path.file_name().unwrap().to_string_lossy(), &text);
                }
            }
        }
        t
    }

    /// `deployed` の、hook を偽物に替えたもの。`bodies` (hook の名前と中身) のほかは黙る
    pub fn deployed_with(bodies: &[(&str, &str)]) -> crate::testutil::TempDir {
        let t = deployed();
        for entry in std::fs::read_dir(t.path()).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            if !name.ends_with("-hooks.sh") {
                t.write(&name, "exit 0\n");
            }
        }
        for (name, body) in bodies {
            t.write(&format!("{name}.sh"), body);
        }
        t
    }

    /// 答え `answer` を出す偽の hook の中身
    pub fn says(answer: &serde_json::Value) -> String {
        format!(
            "printf '%s\\n' '{}'\n",
            answer.to_string().replace('\'', r"'\''")
        )
    }

    /// bash の script を、stdin に `input` を渡して流し、stdout を返す。`envs` は足す環境変数 (`None` は外す)。
    pub fn run_bash(
        script: &Path,
        input: &str,
        envs: &[(&str, Option<&str>)],
        cwd: Option<&Path>,
    ) -> String {
        let mut c = Command::new("bash");
        c.arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in envs {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        if let Some(d) = cwd {
            c.current_dir(d);
        }
        let mut child = c.spawn().expect("bash を起こせない");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{} が 0 で終わらない",
            script.display()
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// bash の script に引数 `args` を付け、stdin に `input` を渡して流し、stdout を返す (`run_bash` の引数つき。cwd は替えない)。
    pub fn run_bash_args(
        script: &Path,
        args: &[&str],
        input: &str,
        envs: &[(&str, Option<&str>)],
    ) -> String {
        let mut c = Command::new("bash");
        c.arg(script)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in envs {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        let mut child = c.spawn().expect("bash を起こせない");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{} が 0 で終わらない",
            script.display()
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// hook の stdout を比べられる形にする (JSON なら値、空なら None)。
    pub fn parsed(out: &str) -> Option<serde_json::Value> {
        if out.trim().is_empty() {
            return None;
        }
        Some(
            serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("JSON でない ({e}): {out}")),
        )
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `field` は jq の `-r '<path> // empty'` を `$(…)` で受けたのと同じ (null・false・無い・途中が object でない → 空。末尾の改行を落とす)
    //! - 答えの形 (hookSpecificOutput の中に hookEventName と、渡した項目)
    //! - 壊れた入力・知らない名前は黙る
    //! - `shell_cwd` は Windows で、Git Bash の形 (`/c/…`)・ドライブの無い `\dir`・末尾の `\` も、cwd と dir のどちらでも読む

    use super::*;
    use crate::testutil::FakeSys;
    use serde_json::json;

    #[cfg(windows)]
    #[test]
    fn shell_cwd_reads_windows_forms() {
        let t = crate::testutil::TempDir::new("shell-cwd");
        std::fs::create_dir_all(t.path().join("base").join("sub")).unwrap();
        std::fs::create_dir_all(t.path().join("other")).unwrap();
        let root = t.path().to_string_lossy().into_owned();
        let (base, other) = (format!(r"{root}\base"), format!(r"{root}\other"));
        // `C:\x` を Git Bash の `/c/x` に
        let bash = |p: &str| format!("/{}{}", p[..1].to_lowercase(), p[2..].replace('\\', "/"));
        let real = |p: &str| std::fs::canonicalize(p).unwrap();
        for (cwd, dir, want) in [
            (base.clone(), bash(&other), &other),
            (bash(&base), "../other".to_string(), &other),
            (bash(&base), bash(&other), &other),
            (String::new(), bash(&other), &other),
            (base.clone(), other[2..].to_string(), &other),
            (bash(&base), other[2..].to_string(), &other),
            (base.clone(), format!(r"{other}\"), &other),
            (format!(r"{base}\"), r"..\other\".to_string(), &other),
            (base.clone(), other.replace('\\', "/"), &other),
        ] {
            let got = shell_cwd(&cwd, &dir);
            assert!(got.as_bytes()[1] == b':', "{cwd} {dir} -> {got}");
            assert_eq!(real(&got), real(want), "{cwd} {dir} -> {got}");
        }
        // 無い dir なら、入力の cwd をそのまま返す
        for cwd in [bash(&base), format!(r"{base}\")] {
            assert_eq!(shell_cwd(&cwd, "/c/no-such-dir/x"), cwd);
        }
    }

    #[test]
    fn field_reads_like_jq() {
        let v =
            json!({"a": {"b": "x\n\n", "f": false, "n": null, "t": true, "num": 3}, "s": "str"});
        assert_eq!(field(&v, &["a", "b"]), "x");
        assert_eq!(field(&v, &["a", "f"]), "");
        assert_eq!(field(&v, &["a", "n"]), "");
        assert_eq!(field(&v, &["a", "t"]), "true");
        assert_eq!(field(&v, &["a", "num"]), "3");
        assert_eq!(field(&v, &["a", "nope"]), "");
        assert_eq!(field(&v, &["s", "x"]), "");
        assert_eq!(field(&v, &["nope", "x"]), "");
    }

    #[test]
    fn answer_shape() {
        let a = answer("PreToolUse", &[("permissionDecision", "deny")]);
        assert!(a.ends_with('\n'));
        let v: Value = serde_json::from_str(&a).unwrap();
        assert_eq!(
            v,
            json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny"}})
        );
    }

    #[test]
    fn broken_input_and_unknown_names_are_silent() {
        let sys = FakeSys::new(|_| unreachable!());
        assert_eq!(run("run-through-nudge", "{", &sys), None);
        assert_eq!(run("no-such-hook", "{}", &sys), None);
        assert_eq!(run("run-through-nudge", "", &sys), None);
    }

    #[test]
    fn glob_in_order() {
        assert!(contains_in_order(
            "gh pr create -t x",
            &["gh", "pr", "create"]
        ));
        assert!(contains_in_order("ghXprYcreate", &["gh", "pr", "create"]));
        assert!(!contains_in_order("create pr gh", &["gh", "pr", "create"]));
    }
}
