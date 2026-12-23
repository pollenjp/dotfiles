//! codex-hooks の手順が hooks.json に書く hook の command (`hook_command`・`hook_command_all`) を、Windows の Codex CLI と同じ形で本物の PowerShell に
//! 渡して起こす。Codex はユーザーの shell (pwsh。無ければ Windows PowerShell 5.1) を `<shell> -NoProfile -Command <command>` で起こす
//! (Codex の `codex-rs/core/src/shell.rs` の `derive_exec_args`)。2026-11-25 より後の Codex は、command の後ろに終了コードを
//! 保つ行 (`if ($?) { exit 0 }` …) を自分で足すので、足さない形と足した形の両方で起こす (`codex-rs/hooks/src/engine/command_runner.rs`)。
//!
//! ## 確かめること
//!
//! - 空白・`$ % & ( ) ^ @ !`・バッククォート・`'`・`; , = + # { } ~`・`[ ]`・ASCII でない字を含むプロファイルのパス (と `[`・`]`・`[a]`
//!   だけのパス) に置いた偽の exe に、引数が `codex-hook <名前>…` のとおりに (1 つでも、まとめても) 届き、stdin のバイトもそのまま届き、exe の終了コード
//!   (0・2・7) が PowerShell の終了コードになる (pwsh と Windows PowerShell 5.1 の両方)。`[a]` は、ワイルドカードとして読むと合う
//!   `a` にも別の exe を置き、そちらが起きないことも見る
//! - exe が無い (起きない) ときは、終了コード 1 で返る (0 で返ると、Codex は hook が通ったと読む)。`a` に別の exe があっても `[a]` の
//!   代わりに起こさない
//! - 同じパスに置いた本物の口 (この crate の exe を `dotfiles-codex.exe` の名前で写したもの) が、gist-guard の拒否の JSON を、
//!   exe を直に起こしたときと同じバイトで PowerShell の stdout に返す
//!
//! Windows だけ。偽の exe は rustc (rust-toolchain.toml の版) でその場で作る。pwsh が PATH に無いときは、CI (環境変数 CI がある) なら落ち、
//! 手元なら pwsh の分を飛ばす。

#![cfg(windows)]

mod common;

use common::{TempDir, which};
use dotfiles_win::steps::codex_hooks::{REGISTRATIONS, hook_command, hook_command_all};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// 引数を 1 行ずつ `arg:<Debug>` で、stdin を 16 進の 1 行で出し、環境変数 ARGV_ECHO_EXIT の値で終わる偽の exe
const ARGV_ECHO: &str = r#"
use std::io::{Read, Write};
fn main() {
    let mut out = String::new();
    for a in std::env::args().skip(1) {
        out.push_str(&format!("arg:{a:?}\n"));
    }
    let mut buf = Vec::new();
    std::io::stdin().read_to_end(&mut buf).unwrap();
    out.push_str("stdin:");
    for b in &buf {
        out.push_str(&format!("{b:02x}"));
    }
    out.push('\n');
    std::io::stdout().write_all(out.as_bytes()).unwrap();
    let code = std::env::var("ARGV_ECHO_EXIT").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    std::process::exit(code);
}
"#;

/// プロファイルのパス (の名前) と、ワイルドカードとして読むとそのパスに合う別のパス (別の exe を置く)。
///
/// 1 つ目は、パスに使われうる字を詰めたもの (Windows のファイル名に使えない `" * ? < > | :` は除く)。`[ ]` は Windows の
/// ユーザー名には使えないが、プロファイルや exe を置く場所のパスには入りうる。PowerShell の `&` は一重引用符のパスでも
/// ``[ ] ` `` をワイルドカードとして読むので、winquote 0.1.1 は版で分けた形で組む。5.1 は `a[]b` のような読めない形・閉じない
/// `[` で exe を起こせず、`[a]` を `a` に合わせて別の exe を起こしていた
const PROFILES: &[(&str, Option<&str>)] = &[
    ("a b$%&()^@!`';,=+#{}~[] café [x] ユーザー", None),
    ("[", None),
    ("]", None),
    ("[a]", Some("a")),
];

/// Codex が起こすのと同じ PowerShell (pwsh と Windows PowerShell 5.1)
fn shells() -> Vec<PathBuf> {
    let mut found = Vec::new();
    match which("pwsh.exe") {
        Some(p) => found.push(p),
        None if std::env::var_os("CI").is_some() => panic!("CI なのに pwsh.exe が PATH に無い"),
        None => eprintln!("pwsh.exe が PATH に無いので、pwsh の分は飛ばす"),
    }
    let root = std::env::var_os("SystemRoot").expect("環境変数 SystemRoot が無い");
    let ps51 = Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    assert!(ps51.is_file(), "{} が無い", ps51.display());
    found.push(ps51);
    found
}

/// Codex が `-Command` の後ろに足す形 (足さない古い版の形も返す)
fn codex_scripts(command: &str) -> [String; 2] {
    [
        command.to_string(),
        format!(
            "{command}\nif ($?) {{ exit 0 }}\nif ($LASTEXITCODE) {{ exit $LASTEXITCODE }}\nexit 1"
        ),
    ]
}

/// `<shell> -NoProfile -Command <script>` を起こし、stdin に `input` を渡す
fn run_shell(
    shell: &Path,
    script: &str,
    input: &[u8],
    envs: &[(&str, &str)],
) -> std::process::Output {
    let mut child = Command::new(shell)
        .args(["-NoProfile", "-Command", script])
        .envs(envs.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{} を起こせない: {e}", shell.display()));
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

/// 偽の exe を rustc で `dir` に作る
fn build_argv_echo(dir: &Path) -> PathBuf {
    let src = dir.join("argv_echo.rs");
    std::fs::write(&src, ARGV_ECHO).unwrap();
    let exe = dir.join("argv_echo.exe");
    let out = Command::new("rustc")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["--edition", "2024", "-o"])
        .arg(&exe)
        .arg(&src)
        .output()
        .expect("rustc を起こせない");
    assert!(
        out.status.success(),
        "偽の exe を作れない: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    exe
}

/// `<tmp>\<profile>\.codex\hooks\dotfiles-codex.exe` のパス (ディレクトリまで作る)
fn hook_path(t: &TempDir, profile: &str) -> PathBuf {
    let dir = t.path().join(profile).join(".codex").join("hooks");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("dotfiles-codex.exe")
}

/// `<tmp>\<profile>\.codex\hooks\dotfiles-codex.exe` に `src` を写す
fn place_hook(t: &TempDir, profile: &str, src: &Path) -> PathBuf {
    let exe = hook_path(t, profile);
    std::fs::copy(src, &exe).unwrap();
    exe
}

/// ワイルドカードとして読むと合う別のパスに、偽の exe と違うものを返す exe (この crate の exe。`codex-hook` に
/// argv を出さない) を置く。起きると stdout か終了コードが合わなくなる
fn place_decoy(t: &TempDir, decoy: Option<&str>) {
    if let Some(name) = decoy {
        place_hook(t, name, Path::new(env!("CARGO_BIN_EXE_dotfiles-win")));
    }
}

#[test]
fn powershell_passes_argv_stdin_and_exit_code_to_the_hook_exe() {
    let t = TempDir::new("codex-ps-argv");
    let fake = build_argv_echo(t.path());
    let input = r#"{"tool_name":"Bash","tool_input":{"command":"echo 'é' $HOME %PATH%"}}"#;
    let stdin_hex: String = input.bytes().map(|b| format!("{b:02x}")).collect();
    let shells = shells();

    let mut failures = Vec::new();
    for (profile, decoy) in PROFILES {
        let exe = place_hook(&t, profile, &fake);
        place_decoy(&t, *decoy);
        for shell in &shells {
            let all: Vec<&str> = REGISTRATIONS.iter().map(|(_, guard)| *guard).collect();
            for names in [&all[..1], &all[..]] {
                let command = hook_command_all(&exe, names).unwrap();
                let args: String = names.iter().map(|n| format!("arg:\"{n}\"\n")).collect();
                let want = format!("arg:\"codex-hook\"\n{args}stdin:{stdin_hex}\n");
                for script in codex_scripts(&command) {
                    for code in [0, 2, 7] {
                        let out = run_shell(
                            shell,
                            &script,
                            input.as_bytes(),
                            &[("ARGV_ECHO_EXIT", &code.to_string())],
                        );
                        let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
                        if stdout != want || out.status.code() != Some(code) {
                            failures.push(format!(
                                "{} -Command {script:?} (exit {code}):\n  status: {:?}\n  stdout: {stdout:?}\n  stderr: {}",
                                shell.display(),
                                out.status.code(),
                                String::from_utf8_lossy(&out.stderr)
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn powershell_returns_the_real_hook_answer_unchanged() {
    let t = TempDir::new("codex-ps-real");
    let exe = place_hook(
        &t,
        PROFILES[0].0,
        Path::new(env!("CARGO_BIN_EXE_dotfiles-win")),
    );
    let input =
        br#"{"tool_name":"Bash","tool_input":{"command":"gh gist create a.txt"},"cwd":"C:\\"}"#;

    let direct = {
        let mut child = Command::new(&exe)
            .args(["codex-hook", "gist-guard"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        child.wait_with_output().unwrap()
    };
    let want = String::from_utf8(direct.stdout).unwrap();
    assert!(
        want.contains("\"deny\""),
        "直に起こした口が拒否しない: {want:?}"
    );

    let command = hook_command(&exe, "gist-guard").unwrap();
    let mut failures = Vec::new();
    for shell in shells() {
        for script in codex_scripts(&command) {
            let out = run_shell(&shell, &script, input, &[]);
            let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            if stdout != want || out.status.code() != Some(0) {
                failures.push(format!(
                    "{} -Command {script:?}:\n  status: {:?}\n  stdout: {stdout:?}\n  want:   {want:?}\n  stderr: {}",
                    shell.display(),
                    out.status.code(),
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn powershell_fails_when_the_hook_exe_does_not_start() {
    let t = TempDir::new("codex-ps-missing");
    let shells = shells();
    let mut failures = Vec::new();
    for (profile, decoy) in PROFILES {
        let exe = hook_path(&t, profile);
        assert!(!exe.exists());
        // `[a]` の exe が無いとき、ワイルドカードとして読んで `a` の exe を起こさない (起こすと、その exe の docs-guard が `{}` を通して 0 で返る)
        place_decoy(&t, *decoy);
        let command = hook_command(&exe, "docs-guard").unwrap();
        for shell in &shells {
            for script in codex_scripts(&command) {
                let out = run_shell(shell, &script, b"{}", &[]);
                if out.status.code() != Some(1) {
                    failures.push(format!(
                        "{} -Command {script:?}:\n  status: {:?}\n  stdout: {}\n  stderr: {}",
                        shell.display(),
                        out.status.code(),
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
