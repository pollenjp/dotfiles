//! `claude-<名前>.exe` の launcher (claude-accounts の手順が `%LOCALAPPDATA%\dotfiles\bin\` に置く、この runner の exe の写し)。
//!
//! Linux の `nix/home/modules/claude.nix` の `claude-<名前>` に当たる (dotfiles-private の docs/adr/081_win_claude_accounts_*)。exe の名前
//! (`claude-<名前>`) からアカウントを決め、`%USERPROFILE%\.claude-<名前>\settings.json` と `projects` が `~/.claude` の同じ名前へのリンクに
//! なっている (claude-accounts の手順が用意した) ことを確かめてから、`/login` の資格情報より優先される env を外し、`CLAUDE_CONFIG_DIR` を付けて
//! PATH の `claude.exe` を子 process で起こし、その終了コードで終わる (Windows に exec は無い)。用意を確かめるのは、Claude Code が空の
//! `CLAUDE_CONFIG_DIR` に起動しただけで `projects/` などを実体で作り、runner がリンクを張れなくなるため。起こす前に、token のアカウントと
//! `/login` の資格情報 (`.credentials.json`) があるアカウントでは、`.claude.json` に初めての画面を済ませた印を入れる (`crate::onboarding`。
//! 入れられなくても 1 行知らせて起こす)。
//!
//! `.cmd`・`.ps1` にしないのは、Git Bash と `hc run` (shell を通さない) が拡張子の無い名前で `.cmd` を探さず、`.cmd` は Ctrl+C で
//! 「バッチ ジョブを終了しますか」を出すため。
//!
//! アカウントの種類 (`crate::accounts`。dotfiles-private の docs/adr/082_claude_token_accounts_*): 既定 (personal・work) と、`claude-account add`
//! で足した登録 (`%USERPROFILE%\.config\claude-accounts\accounts.json`)。どちらでもない名前は起こさない (2)。既定は subscription で、ホストの値の
//! 宣言 `[claude.tokens.<名前>]` のあるもの (runner の手順 claude-tokens が書く claude-tokens.json に名前があるもの) は token
//! (`accounts::token_defaults`。dotfiles-private の docs/adr/150_win_default_account_token_*)。token のアカウントは、token のファイルを読み
//! (`crate::token`)、`CLAUDE_CODE_OAUTH_TOKEN` に入れて起こす。token が無ければ起こさずに置き方を出す (`/login` に黙って落とさない)。exe の名前が
//! `claude-account` なら管理のコマンド (`crate::account_cli`)。

use crate::accounts::{self, Mode, Registry};
#[cfg(windows)]
use crate::console_ctrl;
use crate::link::{link_target, same_path};
use crate::onboarding;
use crate::steps::claude_accounts::DEFAULT_ACCOUNTS;
use crate::token;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// PATH で探す Claude Code の exe (Windows は winget の claude.exe。ほかの OS の名前は試験のため)
pub const CLAUDE_EXE: &str = if cfg!(windows) {
    "claude.exe"
} else {
    "claude"
};

/// PATH で探す Antigravity CLI の exe (Windows は winget の agy.exe。ほかの OS の名前は試験のため)
pub const AGY_EXE: &str = if cfg!(windows) { "agy.exe" } else { "agy" };

/// PATH で探す Codex CLI の exe (Windows は winget の codex.exe。ほかの OS の名前は試験のため)
pub const CODEX_EXE: &str = if cfg!(windows) { "codex.exe" } else { "codex" };

/// `git-gh` が PATH からコマンドを探すときに試す拡張子 (Windows は `.exe` を最優先し、テスト用に `.cmd`・`.bat` も許す)
#[cfg(windows)]
const PATH_EXTS: &[&str] = &[".exe", ".cmd", ".bat"];
#[cfg(not(windows))]
const PATH_EXTS: &[&str] = &[""];

/// `git-gh` が止まったときに添える案内 (Linux の `nix/pkgs/git-gh/default.nix` と同じ)
const GIT_GH_HINT: &str =
    "  gh を通さずに ssh で通すなら、git gh ではなく git で打ってください (gfp なら gfp-base)。";

/// exe の名前 (拡張子を除き小文字) が `agy-git` かどうか。
pub fn is_agy_git_exe(exe: &Path) -> bool {
    exe.file_stem()
        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("agy-git"))
}

/// exe の名前 (拡張子を除き小文字) が `codex-git` かどうか。
pub fn is_codex_git_exe(exe: &Path) -> bool {
    exe.file_stem()
        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("codex-git"))
}

/// exe の名前 (拡張子を除き小文字) が `git-gh` かどうか。
pub fn is_git_gh_exe(exe: &Path) -> bool {
    exe.file_stem()
        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("git-gh"))
}

/// 絶対パスの PATH 要素から `name` (拡張子 `PATH_EXTS`) の実行ファイルを探す。
pub fn find_on_path(path: Option<&OsStr>, name: &str) -> Option<PathBuf> {
    let path = path?;
    std::env::split_paths(path)
        .filter(|d| d.is_absolute())
        .find_map(|dir| {
            PATH_EXTS
                .iter()
                .map(|ext| dir.join(format!("{name}{ext}")))
                .find(|c| c.is_file())
        })
}

/// `git-gh` が `credential.https://github.com.helper` に渡す値 (`!'<gh>' auth git-credential`)。
/// git は `!` 付きの helper を shell (Windows では Git for Windows の sh) で起こすので、`\` を `/` にし、空白や特殊文字のために `'…'` で囲む。
pub fn git_gh_helper_value(gh: &Path) -> String {
    let path = gh.to_string_lossy().replace('\\', "/");
    format!("!'{}' auth git-credential", path.replace('\'', "'\\''"))
}

/// `git-gh` が `git` の先頭へ渡す `-c <k>=<v>` の 4 組 (Linux の `nix/pkgs/git-gh/default.nix` と同じ順・同じ意味)。
pub fn git_gh_config_args(gh: &Path) -> Vec<String> {
    vec![
        "-c".to_string(),
        "credential.https://github.com.helper=".to_string(),
        "-c".to_string(),
        "url.https://github.com/.insteadOf=git@github.com:".to_string(),
        "-c".to_string(),
        "url.https://github.com/.insteadOf=ssh://git@github.com/".to_string(),
        "-c".to_string(),
        format!(
            "credential.https://github.com.helper={}",
            git_gh_helper_value(gh)
        ),
    ]
}

/// `git-gh` 起動の準備: PATH から `gh` と `git` を探し、`gh auth token --hostname github.com` が通ることを確かめる。
/// 失敗時は `(終了コード, stderr に出す文)` を返す (gh 無し 127・未ログイン 1・git 無し 127)。
pub fn prepare_git_gh(path: Option<&OsStr>) -> Result<(PathBuf, PathBuf), (i32, String)> {
    let Some(gh) = find_on_path(path, "gh") else {
        return Err((
            127,
            format!(
                "git-gh: gh が見つかりません。GitHub へ gh の資格情報で通すには gh が要ります。\n{GIT_GH_HINT}"
            ),
        ));
    };
    let mut check = std::process::Command::new(&gh);
    check
        .args(["auth", "token", "--hostname", "github.com"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    if let Some(p) = path {
        check.env("PATH", p);
    }
    match check.output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let reason = String::from_utf8_lossy(&out.stderr);
            let reason = reason.trim();
            let mut msg = "git-gh: gh が github.com にログインしていません。gh auth login --web -h github.com -p https -s workflow でログインしてください (Authenticate Git の問いは n)。".to_string();
            if !reason.is_empty() {
                for line in reason.lines() {
                    msg.push_str(&format!("\n  gh: {line}"));
                }
            }
            msg.push('\n');
            msg.push_str(GIT_GH_HINT);
            return Err((1, msg));
        }
        Err(e) => {
            return Err((
                1,
                format!(
                    "git-gh: gh が github.com にログインしていません。gh auth login --web -h github.com -p https -s workflow でログインしてください (Authenticate Git の問いは n)。\n  gh: {} を起こせません ({e})\n{GIT_GH_HINT}",
                    gh.display()
                ),
            ));
        }
    }
    let Some(git) = find_on_path(path, "git") else {
        return Err((
            127,
            format!("git-gh: git が PATH に見つかりません。\n{GIT_GH_HINT}"),
        ));
    };
    Ok((git, gh))
}

/// `git-gh` として `git` を 4 組の `-c` と `GCM_INTERACTIVE=never` 付きで起こし、子の終了コードを返す。
pub fn run_git_gh(git: &Path, gh: &Path, path: Option<&OsStr>, args: &[OsString]) -> i32 {
    #[cfg(windows)]
    let _ = console_ctrl::pass_to_children();
    let mut cmd = std::process::Command::new(git);
    cmd.args(git_gh_config_args(gh));
    cmd.args(args);
    cmd.env("GCM_INTERACTIVE", "never");
    if let Some(p) = path {
        cmd.env("PATH", p);
    }
    match cmd.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("git-gh: {} を起こせません ({e})", git.display());
            1
        }
    }
}

/// `agy-git` 起動時に PATH から `agy.exe` を解決する。
pub fn prepare_agy_git(path: Option<&OsStr>) -> Result<PathBuf, (i32, String)> {
    let program = path.and_then(|p| {
        std::env::split_paths(p)
            .filter(|d| d.is_absolute())
            .map(|d| d.join(AGY_EXE))
            .find(|c| c.is_file())
    });
    program.ok_or_else(|| {
        (
            127,
            format!(
                "agy-git: {AGY_EXE} が PATH に見つかりません (Windows の Antigravity CLI は Install-Agy で入れる)。"
            ),
        )
    })
}

/// `codex-git` 起動時に PATH から `codex.exe` を解決する。
pub fn prepare_codex_git(path: Option<&OsStr>) -> Result<PathBuf, (i32, String)> {
    let program = path.and_then(|p| {
        std::env::split_paths(p)
            .filter(|d| d.is_absolute())
            .map(|d| d.join(CODEX_EXE))
            .find(|c| c.is_file())
    });
    program.ok_or_else(|| {
        (
            127,
            format!(
                "codex-git: {CODEX_EXE} が PATH に見つかりません (Windows の Codex CLI は Install-Codex で入れる)。"
            ),
        )
    })
}

/// ホーム配下の `.local/state/dotfiles/pr-assignee.json` から非空の `.assignee` を読む。無ければ None。
pub fn read_pr_assignee(home: &Path) -> Option<String> {
    let path = home
        .join(".local")
        .join("state")
        .join("dotfiles")
        .join("pr-assignee.json");
    let text = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.as_object()?
        .get("assignee")?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// `agy-git` / `codex-git` が子プロセスに足す環境変数 (`GIT_CONFIG_*` の連番追加と `GCM_INTERACTIVE=never`、および設定時の `PJP_PR_ASSIGNEE`)。
/// 既に `GIT_CONFIG_COUNT` が非負整数で設定されていれば、その後ろに連番で足す。
pub fn agy_git_env_with_assignee(
    existing: &dyn Fn(&str) -> Option<String>,
    pr_assignee: Option<&str>,
) -> Vec<(String, String)> {
    let start: usize = existing("GIT_CONFIG_COUNT")
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let mut vars = Vec::with_capacity(
        crate::steps::claude_env::GIT_CONFIG.len() * 2 + 2 + usize::from(pr_assignee.is_some()),
    );
    let mut idx = start;
    for (k, v) in crate::steps::claude_env::GIT_CONFIG {
        vars.push((format!("GIT_CONFIG_KEY_{idx}"), (*k).to_string()));
        vars.push((format!("GIT_CONFIG_VALUE_{idx}"), (*v).to_string()));
        idx += 1;
    }
    vars.push(("GIT_CONFIG_COUNT".to_string(), idx.to_string()));
    vars.push(("GCM_INTERACTIVE".to_string(), "never".to_string()));
    if let Some(assignee) = pr_assignee {
        vars.push(("PJP_PR_ASSIGNEE".to_string(), assignee.to_string()));
    }
    vars
}

/// `agy-git` が子プロセス (`agy.exe`) に足す環境変数 (`prAssignee` なし版)。
pub fn agy_git_env(existing: &dyn Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    agy_git_env_with_assignee(existing, None)
}

/// `agy-git` として `agy.exe` を起こし、子の終了コードを返す。
pub fn run_agy_git(program: &Path, args: &[OsString]) -> i32 {
    run_git_wrapped("agy-git", program, args)
}

/// `codex-git` として `codex.exe` を起こし、子の終了コードを返す。
pub fn run_codex_git(program: &Path, args: &[OsString]) -> i32 {
    run_git_wrapped("codex-git", program, args)
}

fn run_git_wrapped(label: &str, program: &Path, args: &[OsString]) -> i32 {
    #[cfg(windows)]
    let _ = console_ctrl::pass_to_children();
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    let home = std::env::var_os("USERPROFILE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let pr_assignee = home.as_deref().and_then(read_pr_assignee);
    for (k, v) in agy_git_env_with_assignee(&|key| std::env::var(key).ok(), pr_assignee.as_deref())
    {
        cmd.env(k, v);
    }
    match cmd.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("{label}: {} を起こせません ({e})", program.display());
            1
        }
    }
}

/// 子に渡さない env (`/login` の資格情報より優先されるもの。Linux の claude-<名前> と同じ)
pub const REMOVED_ENV: [&str; 3] = [
    "ANTHROPIC_API_KEY",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "ANTHROPIC_AUTH_TOKEN",
];

/// exe の名前 (拡張子を除いて小文字にしたもの) が `claude-` で始まれば、その残り (アカウントの名前。形は `prepare` が確かめる)。
pub fn account_from_exe(exe: &Path) -> Option<String> {
    let stem = exe.file_stem()?.to_string_lossy().to_ascii_lowercase();
    stem.strip_prefix("claude-").map(str::to_string)
}

/// 起こすもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    /// PATH で見つけた claude.exe
    pub program: PathBuf,
    /// CLAUDE_CONFIG_DIR に渡す薄い dir (`%USERPROFILE%\.claude-<名前>`)
    pub config_dir: PathBuf,
    /// token のアカウントなら token の読み方 (起こす直前に `token::read` で読む)
    pub token: Option<token::Plan>,
    /// 起こす直前に、初めての画面を済ませた印を `config_dir` の `.claude.json` へ入れるか (`crate::onboarding`)。token のアカウントか、`/login`
    /// の資格情報 (`.credentials.json`) があるときだけ true (印はオンボーディングのログインの段も飛ばすので、ログインしていない
    /// subscription のアカウントは今までどおり色の選択とログインを案内させる)
    pub onboarding: bool,
}

/// 起こしてよいかを確かめ、起こすものを返す。断るときは (終了コード, stderr に出す文)。`env` は環境変数、`path` は PATH の値。
pub fn prepare(
    name: &str,
    env: &dyn Fn(&str) -> Option<String>,
    path: Option<&OsStr>,
) -> Result<Launch, (i32, String)> {
    let cmd = format!("claude-{name}");
    if !accounts::name_ok(name) {
        return Err((
            2,
            format!(
                "{cmd}: アカウントの名前に使えません (英小文字・数字で始まり、英小文字・数字・- と _ だけで 32 字まで)"
            ),
        ));
    }
    // runner の置き先の根 (manifest::Roots) と同じく USERPROFILE を家にする
    let Some(home) = env("USERPROFILE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
    else {
        return Err((
            1,
            format!("{cmd}: 環境変数 USERPROFILE がありません (~/.claude-{name} を決められない)"),
        ));
    };
    // 既定か登録か (どちらでもなければ起こさない)。既定は登録を読まずに、宣言 (claude-tokens.json) で種類を決める (登録が壊れていても既定は
    // 起きる。宣言が読めなければ、どちらの認証で起こすかを決められないので起こさない。/login に黙って落とさない)
    let found = if DEFAULT_ACCOUNTS.contains(&name) {
        let tokens = accounts::token_defaults(&home, &DEFAULT_ACCOUNTS)
            .map_err(|e| (1, format!("{cmd}: {e}")))?;
        accounts::lookup(name, &DEFAULT_ACCOUNTS, &tokens, &Registry::default())
    } else {
        let registry = Registry::load(&accounts::registry_path(&home))
            .map_err(|e| (1, format!("{cmd}: {e}")))?;
        accounts::lookup(name, &DEFAULT_ACCOUNTS, &[], &registry)
    };
    let Some((mode, origin)) = found else {
        return Err((
            2,
            format!(
                "{cmd}: {name} は既定のアカウントでも、claude-account で登録したアカウントでもありません。\n  足すなら claude-account add {name} --mode subscription (か --mode token) を打ってください (一覧は claude-account list)。"
            ),
        ));
    };
    let fix = match origin {
        accounts::Origin::Default => {
            "dotfiles apply を打ってください (初回は UAC の確認が 1 回出ます)".to_string()
        }
        accounts::Origin::Registered => format!(
            "claude-account add {name} --mode {} を打ってください (初回は UAC の確認が 1 回出ます)",
            mode.as_str()
        ),
    };
    let dir = home.join(format!(".claude-{name}"));
    // settings.json (symlink) と projects (junction) が ~/.claude を指しているか。Claude Code は空の config dir に起動しただけで実体を作る
    let base = home.join(".claude");
    check_link(
        &cmd,
        &dir.join("settings.json"),
        &base,
        "settings.json",
        format!("{cmd}: {} がまだ用意されていません。{fix}。", dir.display()),
    )?;
    check_link(
        &cmd,
        &dir.join("projects"),
        &base,
        "projects",
        format!(
            "{cmd}: {} がまだ用意されていません (~/.claude/projects への junction が無い)。{fix}。",
            dir.join("projects").display()
        ),
    )?;
    // 空の要素・相対パスの要素は今の dir を探すことになるので見ない
    let program = path.and_then(|p| {
        std::env::split_paths(p)
            .filter(|d| d.is_absolute())
            .map(|d| d.join(CLAUDE_EXE))
            .find(|c| c.is_file())
    });
    let Some(program) = program else {
        return Err((
            127,
            format!(
                "{cmd}: {CLAUDE_EXE} が PATH に見つかりません (Windows の Claude Code は Install-ClaudeCode で入れる)。"
            ),
        ));
    };
    let token = match mode {
        Mode::Subscription => None,
        Mode::Token => {
            let file = token::file(&home, name);
            let stored = token::load(&file)
                .map_err(|p| (1, token::problem_message(&cmd, name, &file, &p, origin)))?;
            Some(token::plan(&cmd, name, stored, env, path)?)
        }
    };
    let onboarding = token.is_some() || dir.join(".credentials.json").exists();
    Ok(Launch {
        program,
        config_dir: dir,
        token,
        onboarding,
    })
}

/// `link` が `~/.claude` の中の `rel` へのリンクかを確かめる。違えば (終了コード, 断る文)。無いときの文は `missing`。
fn check_link(
    cmd: &str,
    link: &Path,
    base: &Path,
    rel: &str,
    missing: String,
) -> Result<(), (i32, String)> {
    match link_target(link) {
        Some(t) if same_path(&t, &base.join(rel)) => Ok(()),
        Some(t) => Err((
            1,
            format!(
                "{cmd}: {} が別の先 ({}) を指しています。dotfiles apply で ~/.claude/{rel} へ張り直してください。",
                link.display(),
                t.display()
            ),
        )),
        None if link.symlink_metadata().is_ok() => Err((
            1,
            format!(
                "{cmd}: {} が ~/.claude/{rel} へのリンクではありません (この dir で先に Claude Code を起動した、など)。win/README.md の「既に ~/.claude-<名前> があるとき」の手順で片付けてから、dotfiles apply を打ってください。",
                link.display()
            ),
        )),
        None => Err((1, missing)),
    }
}

/// 起こして待ち、子の終了コードを返す。標準入出力は引き継ぐ。Windows では、子を起こす前に Ctrl+C・Ctrl+Break を受け流す handler を登録する
/// (console の Ctrl+C は launcher にも届くので、launcher だけが落ちないように)。
pub fn run(name: &str, launch: &Launch, args: &[OsString]) -> i32 {
    #[cfg(windows)]
    let _ = console_ctrl::pass_to_children();
    // token のアカウントは、ここで読む (op の道は op-reason の承認が出る。Ctrl+C は op-reason が受け、その終了コードで止まる)
    let value = match &launch.token {
        None => None,
        Some(plan) => match token::read(&format!("claude-{name}"), name, plan) {
            Ok(v) => Some(v),
            Err((code, msg)) => {
                eprintln!("{msg}");
                return code;
            }
        },
    };
    // 初めての画面 (色の選択・注意書き) を済ませた印を入れる。入れられなくても起動は止めない (画面が出るだけ)
    if launch.onboarding
        && let onboarding::Seed::Skipped(why) =
            onboarding::seed(&launch.config_dir.join(onboarding::FILE))
    {
        eprintln!(
            "claude-{name}: {why}ので、初めての画面を済ませた印 ({}) を入れずに起こします。",
            onboarding::KEY
        );
    }
    let mut cmd = std::process::Command::new(&launch.program);
    cmd.args(args);
    for key in REMOVED_ENV {
        cmd.env_remove(key);
    }
    cmd.env("CLAUDE_CONFIG_DIR", &launch.config_dir);
    if let Some(v) = value {
        cmd.env(token::KEY, v);
    }
    match cmd.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!(
                "claude-{name}: {} を起こせません ({e})",
                launch.program.display()
            );
            1
        }
    }
}

/// この exe の名前が `git-gh`・`agy-git`・`codex-git` または `claude-<名前>` なら launcher として動き、終了コードを返す。そうでなければ None (runner として動く)。
pub fn main_if_launcher() -> Option<i32> {
    let exe = std::env::current_exe().ok()?;
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if is_git_gh_exe(&exe) {
        let path = std::env::var_os("PATH");
        return Some(match prepare_git_gh(path.as_deref()) {
            Ok((git, gh)) => run_git_gh(&git, &gh, path.as_deref(), &args),
            Err((code, msg)) => {
                eprintln!("{msg}");
                code
            }
        });
    }
    if is_agy_git_exe(&exe) {
        let path = std::env::var_os("PATH");
        return Some(match prepare_agy_git(path.as_deref()) {
            Ok(program) => run_agy_git(&program, &args),
            Err((code, msg)) => {
                eprintln!("{msg}");
                code
            }
        });
    }
    if is_codex_git_exe(&exe) {
        let path = std::env::var_os("PATH");
        return Some(match prepare_codex_git(path.as_deref()) {
            Ok(program) => run_codex_git(&program, &args),
            Err((code, msg)) => {
                eprintln!("{msg}");
                code
            }
        });
    }
    let name = account_from_exe(&exe)?;
    if name == accounts::MANAGER {
        return Some(crate::account_cli::main(&args));
    }
    let env = |key: &str| std::env::var(key).ok();
    let path = std::env::var_os("PATH");
    Some(match prepare(&name, &env, path.as_deref()) {
        Ok(launch) => run(&name, &launch, &args),
        Err((code, msg)) => {
            eprintln!("{msg}");
            code
        }
    })
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - exe の名前 (拡張子を除き小文字にした名前が `claude-` で始まる) からアカウントの名前を取る。runner (`dotfiles-win`)・hook の口
    //!   (`dotfiles-claude`)・素の `claude` は launcher でない
    //! - 断り方: 名前が規則に合わない → 2・USERPROFILE が無い → 1・settings.json が無い (まだ用意されていない) → 1・実体 → 1 (片付け方)・
    //!   別の先へのリンク → 1 (dotfiles apply で張り直す)・projects が ~/.claude/projects へのリンクでない → 1・PATH に claude が無い → 127。
    //!   通るときは PATH の最初の claude と薄い dir
    //! - 既定でも登録でもない名前は 2 (claude-account add を出す)。登録の一覧が壊れていれば 1
    //! - token のアカウント: token のファイルが無ければ 1 と忠告 (set-token)。平文なら Plan::Plain を返す (読むのは run)
    //! - 宣言 (claude-tokens.json) のある既定のアカウントは token のアカウント (忠告は宣言とブラウザのある端末の setup-token)。宣言の無い既定は
    //!   subscription (token のファイルを読まない)。既定は登録を読まない。宣言が読めない形なら、既定は 1 (直し方つき)
    //! - 初めての画面を済ませた印を入れるか (`Launch::onboarding`): token のアカウントは入れる。subscription は /login の資格情報
    //!   (.credentials.json) があるときだけ

    use super::*;
    use crate::testutil::{FakeSys, TempDir, fake_file_symlink, fake_mklink};

    #[test]
    fn account_from_exe_reads_the_file_name() {
        let got = |p: &str| account_from_exe(Path::new(p));
        assert_eq!(got("claude-work.exe").as_deref(), Some("work"));
        assert_eq!(
            got("/opt/bin/Claude-Personal.EXE").as_deref(),
            Some("personal")
        );
        assert_eq!(got("claude-work").as_deref(), Some("work"));
        assert_eq!(got("claude-Work!.exe").as_deref(), Some("work!"));
        for none in [
            "dotfiles-win.exe",
            "dotfiles-claude.exe",
            "claude.exe",
            "claude",
            "xclaude-work.exe",
        ] {
            assert_eq!(got(none), None, "{none}");
        }
    }

    /// 家 (USERPROFILE) と、claude を置いた PATH の dir を持つ環境
    struct Home {
        t: TempDir,
    }

    impl Home {
        fn new() -> Self {
            let t = TempDir::new("launcher");
            t.write("home/.claude/settings.json", "{}\n");
            t.write(&format!("bin/{CLAUDE_EXE}"), "fake claude");
            Home { t }
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn env(&self) -> impl Fn(&str) -> Option<String> + '_ {
            move |n| (n == "USERPROFILE").then(|| self.home().to_string_lossy().into_owned())
        }

        fn path_var(&self) -> OsString {
            std::env::join_paths([self.t.path().join("empty"), self.t.path().join("bin")]).unwrap()
        }

        /// ~/.claude-<name>/settings.json を ~/.claude/settings.json へのリンクにする (張れなければ false)
        fn prepare_link(&self, name: &str, target: &Path) -> bool {
            std::fs::create_dir_all(self.home().join(format!(".claude-{name}"))).unwrap();
            let link = self
                .home()
                .join(format!(".claude-{name}"))
                .join("settings.json");
            let ok = fake_file_symlink(&link.to_string_lossy(), &target.to_string_lossy()).exit
                == crate::process::Exit::Code(0);
            if !ok {
                eprintln!("ファイルの symlink を張る権限が無いので飛ばす");
            }
            ok
        }

        /// ~/.claude-<name>/projects を ~/.claude/projects への junction にする (試験の偽物は Unix の symlink)
        fn link_projects(&self, name: &str) {
            let target = self.home().join(".claude").join("projects");
            std::fs::create_dir_all(&target).unwrap();
            let sys = FakeSys::new(|c| fake_mklink(c).unwrap());
            crate::link::create_junction(
                &sys,
                &self.home().join(format!(".claude-{name}")).join("projects"),
                &target,
            )
            .unwrap();
        }
    }

    #[test]
    fn prepare_refuses_until_ready() {
        let h = Home::new();
        let path = h.path_var();
        let (code, msg) = prepare("Work", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 2, "{msg}");
        assert!(msg.contains("名前に使えません"), "{msg}");
        let (code, msg) = prepare("work", &|_| None, Some(&path)).unwrap_err();
        assert_eq!(code, 1);
        assert!(msg.contains("USERPROFILE"), "{msg}");
        let (code, msg) = prepare("work", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1);
        assert!(msg.starts_with("claude-work: "), "{msg}");
        assert!(msg.contains("まだ用意されていません"), "{msg}");
        assert!(msg.contains("dotfiles apply"), "{msg}");
        assert!(msg.contains("UAC"), "{msg}");
        // Claude Code が作った実体
        h.t.write("home/.claude-work/settings.json", "{}\n");
        let (code, msg) = prepare("work", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1);
        assert!(msg.contains("リンクではありません"), "{msg}");
        assert!(msg.contains("既に ~/.claude-<名前> があるとき"), "{msg}");
    }

    /// projects が ~/.claude/projects へのリンクでなければ起こさない (Claude Code が実体の projects\ を作り、履歴が分かれる)
    #[test]
    fn prepare_refuses_without_the_projects_link() {
        let h = Home::new();
        if !h.prepare_link("work", &h.home().join(".claude").join("settings.json")) {
            return;
        }
        let path = h.path_var();
        let (code, msg) = prepare("work", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1, "{msg}");
        assert!(msg.contains("projects"), "{msg}");
        assert!(msg.contains("dotfiles apply"), "{msg}");
        // 実体の projects も断り、片付け方を出す
        h.t.write("home/.claude-work/projects/x/s.jsonl", "{}\n");
        let (code, msg) = prepare("work", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1, "{msg}");
        assert!(msg.contains("既に ~/.claude-<名前> があるとき"), "{msg}");
    }

    #[test]
    fn prepare_finds_claude_on_path() {
        let h = Home::new();
        if !h.prepare_link("work", &h.home().join(".claude").join("settings.json")) {
            return;
        }
        h.link_projects("work");
        let path = h.path_var();
        let l = prepare("work", &h.env(), Some(&path)).unwrap();
        assert_eq!(
            l,
            Launch {
                program: h.t.path().join("bin").join(CLAUDE_EXE),
                config_dir: h.home().join(".claude-work"),
                token: None,
                onboarding: false,
            }
        );
        // /login の資格情報があれば、初めての画面を済ませた印を入れる (無ければ、オンボーディングのログインの段を飛ばさない)
        h.t.write("home/.claude-work/.credentials.json", "{}\n");
        assert!(prepare("work", &h.env(), Some(&path)).unwrap().onboarding);
        let empty = std::env::join_paths([h.t.path().join("empty")]).unwrap();
        let (code, msg) = prepare("work", &h.env(), Some(&empty)).unwrap_err();
        assert_eq!(code, 127, "{msg}");
        assert!(msg.contains("PATH に見つかりません"), "{msg}");
        let (code, _) = prepare("work", &h.env(), None).unwrap_err();
        assert_eq!(code, 127);
    }

    #[test]
    fn prepare_refuses_a_link_to_elsewhere() {
        let h = Home::new();
        let other = h.t.write("home/other.json", "{}\n");
        if !h.prepare_link("personal", &other) {
            return;
        }
        let path = h.path_var();
        let (code, msg) = prepare("personal", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1);
        assert!(msg.contains("別の先"), "{msg}");
        assert!(msg.contains("dotfiles apply"), "{msg}");
    }

    #[test]
    fn prepare_refuses_unknown_and_broken_registry() {
        let h = Home::new();
        let path = h.path_var();
        let (code, msg) = prepare("nosuch", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 2, "{msg}");
        assert!(msg.contains("claude-account add nosuch"), "{msg}");
        h.t.write(
            "home/.config/claude-accounts/accounts.json",
            "{\"version\":1,\"accounts\":[",
        );
        let (code, msg) = prepare("token1", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1, "{msg}");
        assert!(msg.contains("accounts.json"), "{msg}");
        // 既定のアカウントは登録を読まない (壊れていても、用意の確かめに進む)
        let (code, msg) = prepare("personal", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1, "{msg}");
        assert!(!msg.contains("accounts.json"), "{msg}");
        assert!(msg.contains("まだ用意されていません"), "{msg}");
    }

    /// 登録の token のアカウント: 用意 (リンク) の後に token のファイルを読み、無ければ忠告、平文なら Plan::Plain
    #[test]
    fn prepare_plans_the_token() {
        let h = Home::new();
        h.t.write(
            "home/.config/claude-accounts/accounts.json",
            "{\"version\":1,\"accounts\":{\"token1\":{\"mode\":\"token\"}}}\n",
        );
        let path = h.path_var();
        let (code, msg) = prepare("token1", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1, "{msg}");
        assert!(
            msg.contains("claude-account add token1 --mode token"),
            "{msg}"
        );
        if !h.prepare_link("token1", &h.home().join(".claude").join("settings.json")) {
            return;
        }
        h.link_projects("token1");
        let (code, msg) = prepare("token1", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1, "{msg}");
        assert!(msg.contains("token がありません"), "{msg}");
        assert!(msg.contains("claude-account set-token token1"), "{msg}");
        h.t.write(
            "home/.config/claude-accounts/token1.env",
            "CLAUDE_CODE_OAUTH_TOKEN=dummy-plain-9\n",
        );
        let l = prepare("token1", &h.env(), Some(&path)).unwrap();
        assert_eq!(l.token, Some(token::Plan::Plain("dummy-plain-9".into())));
        assert_eq!(l.config_dir, h.home().join(".claude-token1"));
        // token のアカウントは、/login の資格情報が無くても印を入れる
        assert!(l.onboarding);
    }

    /// 宣言 (claude-tokens.json) のある既定のアカウントは token のアカウント: token のファイルが無ければ 1 と宣言の忠告、平文なら Plan::Plain。
    /// 宣言の無い既定のアカウントは subscription (token のファイルがあっても読まない)。既定は登録を読まない。宣言が読めない形なら、既定は
    /// どちらの認証で起こすかを決められないので 1 (直し方つき)
    #[test]
    fn prepare_declared_default_uses_the_token() {
        let h = Home::new();
        h.t.write(
            "home/.local/state/dotfiles/claude-tokens.json",
            "{\"accounts\":{\"personal\":{\"item\":null,\"label\":\"personal\"}}}\n",
        );
        h.t.write(
            "home/.config/claude-accounts/accounts.json",
            "{\"version\":1,\"accounts\":[",
        );
        for name in ["personal", "work"] {
            if !h.prepare_link(name, &h.home().join(".claude").join("settings.json")) {
                return;
            }
            h.link_projects(name);
        }
        let path = h.path_var();
        let (code, msg) = prepare("personal", &h.env(), Some(&path)).unwrap_err();
        assert_eq!(code, 1, "{msg}");
        assert!(msg.contains("token がありません"), "{msg}");
        assert!(msg.contains("[claude.tokens.personal]"), "{msg}");
        assert!(msg.contains("claude-account set-token personal"), "{msg}");
        assert!(!msg.contains("accounts.json"), "{msg}");
        h.t.write(
            "home/.config/claude-accounts/personal.env",
            "CLAUDE_CODE_OAUTH_TOKEN=dummy-plain-8\n",
        );
        let l = prepare("personal", &h.env(), Some(&path)).unwrap();
        assert_eq!(l.token, Some(token::Plan::Plain("dummy-plain-8".into())));
        assert_eq!(l.config_dir, h.home().join(".claude-personal"));
        assert!(l.onboarding);
        h.t.write(
            "home/.config/claude-accounts/work.env",
            "CLAUDE_CODE_OAUTH_TOKEN=dummy-plain-9\n",
        );
        let l = prepare("work", &h.env(), Some(&path)).unwrap();
        assert_eq!(l.token, None);
        assert!(!l.onboarding);
        h.t.write(
            "home/.local/state/dotfiles/claude-tokens.json",
            "{\"accounts\":[",
        );
        for name in ["personal", "work"] {
            let (code, msg) = prepare(name, &h.env(), Some(&path)).unwrap_err();
            assert_eq!(code, 1, "{msg}");
            assert!(msg.starts_with(&format!("claude-{name}: ")), "{msg}");
            assert!(msg.contains("claude-tokens.json"), "{msg}");
            assert!(
                msg.contains("dotfiles apply --steps claude-tokens"),
                "{msg}"
            );
        }
    }

    #[test]
    fn agy_git_launcher_and_env() {
        assert!(is_agy_git_exe(Path::new("agy-git.exe")));
        assert!(is_agy_git_exe(Path::new("agy-git")));
        assert!(is_agy_git_exe(Path::new("/opt/bin/AGY-GIT.EXE")));
        #[cfg(windows)]
        assert!(is_agy_git_exe(Path::new(r"C:\bin\AGY-GIT.EXE")));
        assert!(!is_agy_git_exe(Path::new("dotfiles-win.exe")));

        let t = TempDir::new("agy-git-launcher");
        t.write(&format!("bin/{AGY_EXE}"), "fake agy");
        let path = std::env::join_paths([t.path().join("bin")]).unwrap();
        assert_eq!(
            prepare_agy_git(Some(&path)).unwrap(),
            t.path().join("bin").join(AGY_EXE)
        );
        assert_eq!(prepare_agy_git(None).unwrap_err().0, 127);

        // 既存 GIT_CONFIG_COUNT=2 の後ろに 5 組を連番追加し、GCM_INTERACTIVE=never を付与
        let env = agy_git_env(&|k| (k == "GIT_CONFIG_COUNT").then(|| "2".to_string()));
        assert!(env.contains(&("GIT_CONFIG_KEY_2".to_string(), "commit.gpgsign".to_string())));
        assert!(env.contains(&("GIT_CONFIG_VALUE_2".to_string(), "false".to_string())));
        assert!(env.contains(&(
            "GIT_CONFIG_KEY_6".to_string(),
            "credential.https://github.com.helper".to_string()
        )));
        assert!(env.contains(&(
            "GIT_CONFIG_VALUE_6".to_string(),
            "!gh auth git-credential".to_string()
        )));
        assert!(env.contains(&("GIT_CONFIG_COUNT".to_string(), "7".to_string())));
        assert!(env.contains(&("GCM_INTERACTIVE".to_string(), "never".to_string())));
        assert!(!env.iter().any(|(k, _)| k == "PJP_PR_ASSIGNEE"));

        let env_with = agy_git_env_with_assignee(&|_| None, Some("alice"));
        assert!(env_with.contains(&("PJP_PR_ASSIGNEE".to_string(), "alice".to_string())));

        // pr-assignee.json の読み取り
        assert_eq!(read_pr_assignee(t.path()), None);
        t.write(
            ".local/state/dotfiles/pr-assignee.json",
            "{\"assignee\":null}\n",
        );
        assert_eq!(read_pr_assignee(t.path()), None);
        t.write(
            ".local/state/dotfiles/pr-assignee.json",
            "{\"assignee\":\"alice\"}\n",
        );
        assert_eq!(read_pr_assignee(t.path()).as_deref(), Some("alice"));
    }

    #[test]
    fn codex_git_launcher() {
        assert!(is_codex_git_exe(Path::new("codex-git.exe")));
        assert!(is_codex_git_exe(Path::new("codex-git")));
        assert!(is_codex_git_exe(Path::new("/opt/bin/CODEX-GIT.EXE")));
        #[cfg(windows)]
        assert!(is_codex_git_exe(Path::new(r"C:\bin\CODEX-GIT.EXE")));
        assert!(!is_codex_git_exe(Path::new("dotfiles-win.exe")));

        let t = TempDir::new("codex-git-launcher");
        t.write(&format!("bin/{CODEX_EXE}"), "fake codex");
        let path = std::env::join_paths([t.path().join("bin")]).unwrap();
        assert_eq!(
            prepare_codex_git(Some(&path)).unwrap(),
            t.path().join("bin").join(CODEX_EXE)
        );
        assert_eq!(prepare_codex_git(None).unwrap_err().0, 127);
    }

    #[test]
    fn git_gh_launcher_name_and_config_args() {
        assert!(is_git_gh_exe(Path::new("git-gh.exe")));
        assert!(is_git_gh_exe(Path::new("git-gh")));
        assert!(is_git_gh_exe(Path::new("/opt/bin/GIT-GH.EXE")));
        #[cfg(windows)]
        assert!(is_git_gh_exe(Path::new(r"C:\bin\GIT-GH.EXE")));
        assert!(!is_git_gh_exe(Path::new("dotfiles-win.exe")));
        assert!(!is_git_gh_exe(Path::new("agy-git.exe")));

        let gh = Path::new(r"C:\Program Files\GitHub CLI\gh.exe");
        assert_eq!(
            git_gh_helper_value(gh),
            "!'C:/Program Files/GitHub CLI/gh.exe' auth git-credential"
        );
        let quoted = Path::new(r"C:\Users\o'neil\gh.exe");
        assert_eq!(
            git_gh_helper_value(quoted),
            "!'C:/Users/o'\\''neil/gh.exe' auth git-credential"
        );
        assert_eq!(
            git_gh_config_args(gh),
            vec![
                "-c",
                "credential.https://github.com.helper=",
                "-c",
                "url.https://github.com/.insteadOf=git@github.com:",
                "-c",
                "url.https://github.com/.insteadOf=ssh://git@github.com/",
                "-c",
                "credential.https://github.com.helper=!'C:/Program Files/GitHub CLI/gh.exe' auth git-credential",
            ]
        );

        let (code, msg) = prepare_git_gh(None).unwrap_err();
        assert_eq!(code, 127);
        assert!(msg.contains("gh が見つかりません"), "{msg}");
        assert!(msg.contains("gfp-base"), "{msg}");
    }
}
