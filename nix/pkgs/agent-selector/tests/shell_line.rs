//! check: agent-selector-test (nix/flake.nix。doCheck を戻した package の build の中の cargo test が流す。fish は default.nix の nativeCheckInputs) と、
//! CI の win-runner (windows-latest の pwsh)
//!
//! ## 確かめること
//!
//! shell の function に渡す 1 行 (`quote::Syntax::line`。`--emit-line`) を本物の shell に読ませると、元の引数がそのまま外のコマンドに
//! 届く (history から打ち直しても、別の引数・別のコマンドにならない)。shell の function と同じく、bash と fish は `eval`、PowerShell は
//! `Invoke-Expression` で読ませる。
//!
//! - 受け手の外のコマンドは、この試験の実行ファイル自身 (環境変数 `AGENT_SELECTOR_ECHO_TO` があれば、受けた引数をそのファイルに書き足して
//!   終わる)。PATH の頭にこの実行ファイルの dir を置き、名前で呼ぶ (shell が名前を PATH で引くのは selector の 1 行と同じ)
//! - 引数: 空白・日本語・引用符 (`'` `"` と、PowerShell が一重引用符と読む `‘` `’` `‚` `‛`)・`\`・`$` `` ` `` `;` `&` `|` `<` `>` `*` `?`
//!   `[` `]` `{` `}` `~` `#` `!` `%` `^` `@` `,`・`-` で始まり `.` か `:` を含む語 (`-m=gpt-5.4`・`-foo:`。PowerShell が割る・落ちる)・
//!   `--`・数に見える語・改行・CR・ESC・タブ・空の引数。1 つずつと、全部を 1 行に並べたもの
//! - bash と fish は unix の書き方 (`Syntax::Posix`。unix だけ。Windows の bash は Git Bash や WSL の入口で、selector の 1 行を読まない)、
//!   pwsh は PowerShell の書き方 (`Syntax::PowerShell`。Linux の pwsh でも読ませる)。PowerShell の `--%` は書き表せない (None) ので並べない
//! - shell が PATH に無ければ飛ばす。ただし `AGENT_SELECTOR_SHELL_TESTS=require` (default.nix の nix の build) か `CI` (GitHub Actions) が
//!   あれば、この OS の shell (unix は bash と fish、Windows は pwsh) が無いと落ちる
//!
//! 自分を外のコマンドとして起こすので、cargo の試験の枠を使わない (Cargo.toml の `harness = false`)。

use agent_selector::quote::Syntax;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 受けた引数を書き足すファイル (これがあれば、試験を流さずに受け手として振る舞う)
const ECHO_TO: &str = "AGENT_SELECTOR_ECHO_TO";

fn main() {
    if let Some(file) = std::env::var_os(ECHO_TO) {
        echo(Path::new(&file));
        return;
    }
    let require = std::env::var("AGENT_SELECTOR_SHELL_TESTS").as_deref() == Ok("require")
        || std::env::var_os("CI").is_some();
    let mut failures = 0;
    for shell in Shell::ALL.into_iter().filter(|s| s.runs_here()) {
        let Some(path) = which(shell.program()) else {
            if require && shell.required_here() {
                println!("FAIL {}: PATH に無い", shell.program());
                failures += 1;
            } else {
                println!("skip {}: PATH に無い", shell.program());
            }
            continue;
        };
        failures += round_trip(shell, &path);
    }
    if failures > 0 {
        println!("{failures} 件失敗");
        std::process::exit(1);
    }
    println!("すべて通った");
}

/// 受け手: 受けた引数を「数\n」と「長さ:バイト列」の並びにして書き足す (どの字も区切りと取り違えない)
fn echo(file: &Path) {
    use std::io::Write;
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mut record = format!("{}\n", args.len()).into_bytes();
    for a in &args {
        let bytes = a.as_encoded_bytes();
        record.extend_from_slice(format!("{}:", bytes.len()).as_bytes());
        record.extend_from_slice(bytes);
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .unwrap();
    f.write_all(&record).unwrap();
}

/// 受け手が書いた記録を、呼ばれた回ごとの引数の並びに戻す
fn records(bytes: &[u8]) -> Vec<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let nl = rest.iter().position(|&b| b == b'\n').unwrap();
        let count: usize = std::str::from_utf8(&rest[..nl]).unwrap().parse().unwrap();
        rest = &rest[nl + 1..];
        let mut args = Vec::new();
        for _ in 0..count {
            let colon = rest.iter().position(|&b| b == b':').unwrap();
            let len: usize = std::str::from_utf8(&rest[..colon])
                .unwrap()
                .parse()
                .unwrap();
            args.push(rest[colon + 1..colon + 1 + len].to_vec());
            rest = &rest[colon + 1 + len..];
        }
        out.push(args);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shell {
    Bash,
    Fish,
    Pwsh,
}

impl Shell {
    const ALL: [Shell; 3] = [Shell::Bash, Shell::Fish, Shell::Pwsh];

    fn program(self) -> &'static str {
        match self {
            Shell::Bash => "bash",
            Shell::Fish => "fish",
            Shell::Pwsh => "pwsh",
        }
    }

    fn syntax(self) -> Syntax {
        match self {
            Shell::Bash | Shell::Fish => Syntax::Posix,
            Shell::Pwsh => Syntax::PowerShell,
        }
    }

    /// この OS で読ませるか。Windows の bash は Git Bash (MSYS2 が引数のパスを書き換える) や WSL の入口で、selector の 1 行を読む
    /// shell ではないので読ませない。pwsh は unix でもあれば読ませる (PowerShell の書き方を Linux の pwsh でも確かめる)
    fn runs_here(self) -> bool {
        match self {
            Shell::Bash | Shell::Fish => cfg!(unix),
            Shell::Pwsh => true,
        }
    }

    /// この OS で selector の 1 行を読む shell か (require のときは、無ければ落ちる)
    fn required_here(self) -> bool {
        match self {
            Shell::Bash | Shell::Fish => cfg!(unix),
            Shell::Pwsh => cfg!(windows),
        }
    }

    /// 読ませる script (`lines` に NUL 区切りで並べた行を 1 つずつ読ませる)。shell の function と同じく bash と fish は eval、
    /// PowerShell は Invoke-Expression
    fn script(self) -> &'static str {
        match self {
            Shell::Bash => {
                "while IFS= read -r -d '' line; do eval \"$line\"; done < \"$AGENT_SELECTOR_LINES\""
            }
            Shell::Fish => {
                "for line in (string split0 < $AGENT_SELECTOR_LINES); test -n \"$line\"; and eval $line; end"
            }
            Shell::Pwsh => {
                "foreach ($line in [IO.File]::ReadAllText($env:AGENT_SELECTOR_LINES, [Text.UTF8Encoding]::new($false)).Split([char]0)) { if ($line) { Invoke-Expression $line } }"
            }
        }
    }

    fn command(self, path: &Path) -> Command {
        let mut cmd = Command::new(path);
        match self {
            Shell::Bash => cmd.args(["--norc", "--noprofile", "-c", self.script()]),
            Shell::Fish => cmd.args(["--no-config", "-c", self.script()]),
            Shell::Pwsh => cmd.args(["-NoProfile", "-NonInteractive", "-Command", self.script()]),
        };
        cmd
    }
}

/// 読ませる引数の組
fn cases(syntax: Syntax) -> Vec<Vec<String>> {
    let mut words: Vec<&str> = vec![
        "--effort",
        "max",
        "-c",
        "質問 です",
        "a b",
        "it's",
        "'",
        "''",
        "\"double\"",
        "model_reasoning_effort=\"high\"",
        "a'b\"c",
        "don’t",
        "‘x’",
        "‚a‛",
        "“d”„",
        "–x",
        "—x",
        "C:\\dir\\",
        "\\",
        "\\\\",
        "a\\'b",
        "a\\\"b",
        "\\n",
        "$HOME",
        "${x}",
        "$(id)",
        "`id`",
        ";",
        "&&",
        "|",
        ">",
        "<",
        "2>&1",
        "*",
        "?",
        "[a]",
        "{a,b}",
        "~",
        "~/x",
        "a=~/x",
        "#c",
        "!x",
        "!!",
        "%self",
        "50%",
        "^x",
        "@x",
        "a,b",
        "-foo:bar",
        "-foo:",
        "-foo.bar",
        "-m=gpt-5.4",
        "-x=a:",
        "-x:a.b",
        "-x/a.b",
        "--foo.bar",
        "--x=y",
        "--remote-control=作業 1",
        "--",
        "-",
        "-eq",
        "0x10",
        "07",
        "1e2",
        "1kb",
        "+5",
        ".5",
        "-1",
        "",
        " lead",
        "trail ",
        "a\tb",
        "a\nb",
        "a\n",
        "a\r\nb",
        "a\rb",
        "\u{1b}[31m",
        "\u{7}",
        "日本語",
        "🙂",
        "é",
        "\u{a0}",
        "\u{85}",
        "\u{2028}",
    ];
    if syntax == Syntax::Posix {
        // PowerShell は --% を外のコマンドへ渡さない (Syntax::line が None)
        words.push("--%");
    }
    let mut cases: Vec<Vec<String>> = words.iter().map(|w| vec![(*w).to_string()]).collect();
    cases.push(words.iter().map(|w| (*w).to_string()).collect());
    cases.push(Vec::new());
    cases
}

/// `shell` に、受け手を呼ぶ行を全部読ませ、受け手が受けた引数と比べる。食い違った数を返す
fn round_trip(shell: Shell, path: &Path) -> usize {
    let exe = std::env::current_exe().unwrap();
    let name = exe.file_stem().unwrap().to_str().unwrap().to_string();
    let dir = exe.parent().unwrap().to_path_buf();
    let tmp = std::env::temp_dir().join(format!(
        "agent-selector-shell-line-{}-{}",
        shell.program(),
        std::process::id()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let lines_file = tmp.join("lines");
    let echo_file = tmp.join("echo");
    let _ = std::fs::remove_file(&echo_file);

    let cases = cases(shell.syntax());
    let mut lines = Vec::new();
    for args in &cases {
        let os: Vec<OsString> = args.iter().map(OsString::from).collect();
        let line = shell.syntax().line(&name, &os).unwrap_or_else(|| {
            panic!("{}: 書き表せない: {args:?}", shell.program());
        });
        lines.push(line);
    }
    // 行ごとに NUL で終える (bash の read -d '' は、NUL で終わらない最後の行を読まない)
    let mut bytes = Vec::new();
    for line in &lines {
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(0);
    }
    std::fs::write(&lines_file, bytes).unwrap();

    let mut path_var = vec![dir];
    path_var.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let mut cmd = shell.command(path);
    cmd.env("PATH", std::env::join_paths(path_var).unwrap())
        .env("AGENT_SELECTOR_LINES", &lines_file)
        .env(ECHO_TO, &echo_file);
    if cfg!(unix) {
        // nix の build の HOME (/homeless-shelter) は書けないので、fish・pwsh が設定や cache を書く所を一時ディレクトリにする
        let home = tmp.join("home");
        std::fs::create_dir_all(&home).unwrap();
        cmd.env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_CACHE_HOME", home.join(".cache"));
    }
    let out = cmd.output().unwrap();
    let got = records(&std::fs::read(&echo_file).unwrap_or_default());
    let _ = std::fs::remove_dir_all(&tmp);

    let mut failures = 0;
    if !out.status.success() {
        println!(
            "FAIL {}: 終了コード {:?}",
            shell.program(),
            out.status.code()
        );
        failures += 1;
    }
    // 読めなかった行 (受け手が呼ばれない) は下の回数で落ちる。stderr はそのわけを見るために出す
    if !out.stderr.is_empty() {
        println!(
            "     {} の stderr: {}",
            shell.program(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    if got.len() != cases.len() {
        println!(
            "FAIL {}: 受け手が呼ばれた回数 {} (行は {})",
            shell.program(),
            got.len(),
            cases.len()
        );
        return failures + 1;
    }
    for ((args, line), received) in cases.iter().zip(&lines).zip(&got) {
        let want: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        let have: Vec<&[u8]> = received.iter().map(Vec::as_slice).collect();
        if want != have {
            println!(
                "FAIL {}: {line:?}\n     want: {:?}\n     have: {:?}",
                shell.program(),
                args,
                received
                    .iter()
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .collect::<Vec<_>>()
            );
            failures += 1;
        }
    }
    if failures == 0 {
        println!(
            "ok   {}: {} 行を読ませて、どの引数もそのまま届いた",
            shell.program(),
            cases.len()
        );
    }
    failures
}

/// PATH から `program` を探す (Windows は `<program>.exe`)
fn which(program: &str) -> Option<PathBuf> {
    let file = format!("{program}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}
