//! mise-tools (order 98): mise で全体に入れる道具 (`win/mise/dotfiles-tools.toml` の `[tools]`。bottom・go・jq・node) を、固定した版で入れる。Windows にしか
//! 無い手順で、mise を入れるのは ps1 の手順 mise (order 97。`Install-Mise.ps1`)、`dotfiles-tools.toml` を mise の conf.d に置くのは手順 files
//! (order 90)。
//!
//! - 道具と版は clone の `win/mise/dotfiles-tools.toml` から読む (配った写しは手順 files が揃える)。版は全部の桁まで数字で書いたものだけを受ける
//!   (`latest`・`1.27` のように mise が入れる版を決める書き方では、版がずれたかを確かめられない)
//! - 入っているかは `mise where <道具>@<版>` (入っていなければ「not installed」で 0 以外)。apply は `mise install <道具>@<版>` で入れ、`mise where`
//!   で読み直して確かめる。入れると mise が shims (`<道具>.exe`) を作り、shims の置き場は手順 mise-shims-path がユーザーの PATH の頭に置く
//! - mise は PATH から探し、無ければ winget の portable の置き場 (`WINGET_MISE_REL`) を見る (同じ apply の手順 mise が入れた直後は、この runner
//!   の PATH にまだ無い)。どちらにも無ければ、check・dry-run は missing (apply で手順 mise が入れる)、apply は failed
//! - mise は `%USERPROFILE%` で起こす (clone などの `mise.toml` を読まない)
//! - 知らせるだけのこと (行の ※。終了コードに数えない):
//!   - mise のグローバルの設定 (`mise ls --global --json`) で、道具の版が固定した版でない (`mise use -g` で書いた config.toml が勝っている・
//!     `dotfiles-tools.toml` がまだ置かれていない)
//!   - PATH で mise の shims (`%LOCALAPPDATA%\mise\shims`) や installs 以外の実行ファイルが優先されている (Windows では Machine PATH の旧 winget 版
//!     `C:\Program Files\nodejs\node.exe` 等が User PATH の shims より先に評価される)
//!   - 固定した版より新しい版がある (`mise latest <道具>`。mise の `minimum_release_age` を過ぎた版の中の最新)。確かめられなければ `!!` の
//!     行だけを出す。`mise latest` は版の一覧の cache を使わずに引く (`LATEST_ENV`): mise 2026.12.0 は、入っていない版の `mise where`・
//!     `mise install` で版の一覧を出た日なしで cache に書き、その cache が切れるまで (`fetch_remote_versions_cache` の 1 時間) の `mise latest`
//!     が猶予の中の版を返す。出た日つきで引き直すと cache も書き直されるので、`where`・`install` の後に打つ
//! - check と dry-run は読むだけ (mise の版の一覧の問い合わせは mise の cache を書く)

use super::mise_shims_path::data_dir as mise_data_dir;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::link::path_key;
use crate::process::{CommandSpec, Exit, RunResult, strip_ansi};
use crate::report::Kind;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 手順の名前
pub const ID: &str = "mise-tools";
/// 道具と版を読むファイル (clone の中。`/` 区切り)
pub const TOOLS_FILE: &str = "win/mise/dotfiles-tools.toml";
/// mise が PATH に無いときに見る、winget の portable の mise の置き場 (`%LOCALAPPDATA%` からの相対。`Install-Mise.ps1` の表の `ExePath` の前に
/// winget の Packages の置き場を足したもの)
pub const WINGET_MISE_REL: &str =
    "Microsoft/WinGet/Packages/jdx.mise_Microsoft.Winget.Source_8wekyb3d8bbwe/mise/bin/mise.exe";
/// `mise latest` に渡す環境変数 (版の一覧の cache を使わない。モジュールの頭の説明)
pub const LATEST_ENV: (&str, &str) = ("MISE_FETCH_REMOTE_VERSIONS_CACHE", "0s");
/// 読むだけのコマンド (`where`・`ls`・`latest`) を待つ上限
const QUERY_SECS: u64 = 60;
/// `mise install` を待つ上限 (go は落として解くのに 20 秒ほど)
const INSTALL_SECS: u64 = 900;
/// 入れた後の ※ の行
pub const INSTALLED_NOTE: &str = "shims (mise-shims-path がユーザーの PATH の頭に置く) から引ける。新しく開く端末で node -v・go version・jq --version・btm --version などを打って確かめる (mise.toml で別の版を決めたディレクトリでは、その版になる)";

pub struct MiseTools;

impl Step for MiseTools {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 98,
            title: "mise で全体に入れる道具 (win/mise/dotfiles-tools.toml の bottom・go・jq・node など) を固定した版で入れる",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let tools = match read_tools(&ctx.repo_path(TOOLS_FILE)) {
            Ok(t) => t,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![Outcome::new(Kind::Failed, e)];
            }
        };
        if tools.is_empty() {
            return vec![Outcome::new(
                Kind::Ok,
                format!("mise で全体に入れる道具は無い ({TOOLS_FILE} の [tools] が空)"),
            )];
        }
        let Some(mise) = find_mise(ctx) else {
            let shown = list(&tools);
            return vec![match mode {
                Mode::Check => Outcome::new(
                    Kind::Missing,
                    format!(
                        "mise が無いので {shown} を確かめられない → apply で手順 mise が mise を入れた後に入れる"
                    ),
                ),
                Mode::DryRun { .. } => Outcome::new(
                    Kind::Missing,
                    format!(
                        "[dry-run] mise が無いので {shown} を確かめられない → apply で手順 mise が mise を入れた後に入れる"
                    ),
                ),
                Mode::Apply { .. } => Outcome::new(
                    Kind::Failed,
                    format!(
                        "mise が見つからない (PATH にも winget の置き場にも無い) ので {shown} を入れられない (手順 mise が入れる。入れた後に dotfiles apply --steps mise-tools を流し直す)"
                    ),
                ),
            }];
        };
        let global = global_versions(ctx, &mise);
        tools
            .iter()
            .map(|(name, want)| {
                let row = tool_row(ctx, mode, &mise, name, want);
                let row = match override_note(&global, name, want) {
                    Some(n) => row.note(n),
                    None => row,
                };
                let row = match shadow_note(ctx, name) {
                    Some(n) => row.note(n),
                    None => row,
                };
                match newer_note(ctx, &mise, name, want) {
                    Some(n) => row.note(n),
                    None => row,
                }
            })
            .collect()
    }

    /// 2 フェーズ apply: apply が書くのは、入っていない道具の `mise install` だけ (check の missing)。ok の行の ※ (グローバルの設定の版・
    /// PATH で別の実行ファイルが優先されている知らせ・新しい版) は知らせるだけで、apply も何もしない。--force は読まない
    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }

    /// `dotfiles-tools.toml` を mise の conf.d に置く files (グローバルの設定の ※ が変わる) と、mise を入れる・上げる mise (mise の置き場と
    /// `mise where` の答えが変わりうる) の後
    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["files", "mise"]
    }
}

/// `dotfiles-tools.toml` の `[tools]` を (道具, 版) で読む (道具の名前の順)。
pub fn read_tools(path: &Path) -> Result<Vec<(String, String)>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{} を読めない ({e})", path.display()))?;
    let table: toml::Table = text
        .parse()
        .map_err(|e| format!("{} を TOML として読めない ({e})", path.display()))?;
    let Some(tools) = table.get("tools") else {
        return Ok(Vec::new());
    };
    let tools = tools
        .as_table()
        .ok_or_else(|| format!("{} の tools が表でない", path.display()))?;
    let mut out = Vec::new();
    for (name, v) in tools {
        let version = v.as_str().ok_or_else(|| {
            format!(
                "{} の {name} の版が文字列でない (\"1.27.4\" のように書く)",
                path.display()
            )
        })?;
        if parse_version(version).is_none() {
            return Err(format!(
                "{} の {name} の版 \"{version}\" は、全部の桁まで数字で書いた版でない (latest や 1.27 のような書き方では、版がずれたかを確かめられない)",
                path.display()
            ));
        }
        out.push((name.clone(), version.to_string()));
    }
    Ok(out)
}

/// 数字を `.` でつないだ版 (2 桁以上) を数の並びにする。ほかの形は None。
pub fn parse_version(v: &str) -> Option<Vec<u64>> {
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    parts
        .iter()
        .map(|p| {
            if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) {
                p.parse().ok()
            } else {
                None
            }
        })
        .collect()
}

/// 版を比べる (どちらかが版の形でなければ None)。
fn compare(a: &str, b: &str) -> Option<Ordering> {
    Some(parse_version(a)?.cmp(&parse_version(b)?))
}

/// 道具を並べた字 (`go 1.27.4`・`go 1.27.4・node 24.1.0`)
fn list(tools: &[(String, String)]) -> String {
    tools
        .iter()
        .map(|(n, v)| format!("{n} {v}"))
        .collect::<Vec<_>>()
        .join("・")
}

/// mise を探す: PATH、無ければ winget の portable の置き場。
fn find_mise(ctx: &Ctx) -> Option<PathBuf> {
    ctx.sys.which("mise").or_else(|| {
        let p = join_segments(&ctx.roots.local_app_data, WINGET_MISE_REL);
        p.is_file().then_some(p)
    })
}

/// mise を `%USERPROFILE%` で、色を付けずに打つ。`env` は足す環境変数。
fn run_mise(
    ctx: &Ctx,
    mise: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    secs: u64,
    stdout_only: bool,
) -> RunResult {
    let mut spec = CommandSpec::new(mise)
        .current_dir(&ctx.roots.user_profile)
        .env("NO_COLOR", "1")
        .env("MISE_COLOR", "false")
        .timeout(Duration::from_secs(secs));
    if stdout_only {
        spec = spec.stdout_only();
    }
    for (k, v) in env {
        spec = spec.env(*k, *v);
    }
    for a in args {
        spec = spec.arg(*a);
    }
    ctx.sys.run(&spec, &mut |_| {})
}

/// 打てなかったときのわけ (時間切れ・起こせない・0 以外で終わった)。0 で終わったなら None。
fn failure(r: &RunResult, shown: &str, secs: u64) -> Option<String> {
    match &r.exit {
        Exit::Code(0) => None,
        Exit::TimedOut => Some(format!("{shown} が {secs} 秒で返らない")),
        Exit::SpawnFailed(e) => Some(format!("{shown} を起こせない ({e})")),
        _ => {
            let last = r
                .output
                .iter()
                .map(|l| strip_ansi(l).trim().to_string())
                .rfind(|l| !l.is_empty() && !l.contains("Run with --verbose"))
                .unwrap_or_default();
            Some(format!("{shown} が落ちた ({last})"))
        }
    }
}

/// `mise where <道具>@<版>`: 入っていれば置き場、入っていなければ None。
fn installed(ctx: &Ctx, mise: &Path, name: &str, want: &str) -> Result<Option<String>, String> {
    let spec = format!("{name}@{want}");
    let r = run_mise(ctx, mise, &["where", &spec], &[], QUERY_SECS, false);
    if r.code() == Some(0) {
        let path = r
            .output
            .iter()
            .map(|l| strip_ansi(l).trim().to_string())
            .rfind(|l| !l.is_empty())
            .unwrap_or_default();
        return Ok(Some(path));
    }
    if r.code().is_some() && r.output.iter().any(|l| l.contains("not installed")) {
        return Ok(None);
    }
    Err(failure(&r, &format!("mise where {spec}"), QUERY_SECS).unwrap_or_default())
}

/// 道具 1 つの行。
fn tool_row(ctx: &mut Ctx, mode: Mode, mise: &Path, name: &str, want: &str) -> Outcome {
    let spec = format!("{name}@{want}");
    let at = match installed(ctx, mise, name, want) {
        Ok(at) => at,
        Err(e) => {
            ctx.say(format!("!! {e}"));
            return Outcome::new(Kind::Failed, format!("{name} {want}: {e}"));
        }
    };
    if let Some(path) = at {
        ctx.say(format!("入っている: {spec} ({path})"));
        return Outcome::new(
            Kind::Ok,
            format!("{name} {want} は mise で入っている ({path})"),
        );
    }
    match mode {
        Mode::Check => {
            ctx.say(format!(
                "入っていない (apply で mise install {spec}): {spec}"
            ));
            Outcome::new(
                Kind::Missing,
                format!("{name} {want} が mise で入っていない → apply で mise install {spec}"),
            )
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] mise install {spec}"));
            Outcome::new(
                Kind::Missing,
                format!(
                    "[dry-run] {name} {want} が mise で入っていない → apply で mise install {spec}"
                ),
            )
        }
        Mode::Apply { .. } => {
            ctx.say(format!("mise install {spec}"));
            let r = run_mise(ctx, mise, &["install", &spec], &[], INSTALL_SECS, false);
            for l in &r.output {
                let l = strip_ansi(l);
                let l = l.trim();
                if !l.is_empty() {
                    ctx.say(format!("  {l}"));
                }
            }
            if let Some(e) = failure(&r, &format!("mise install {spec}"), INSTALL_SECS) {
                ctx.say(format!("!! {e}"));
                return Outcome::new(Kind::Failed, format!("{name} {want}: {e}"));
            }
            // 0 で終わっても、読み直して入っていなければ入れたと言わない
            match installed(ctx, mise, name, want) {
                Ok(Some(path)) => {
                    Outcome::new(Kind::Ok, format!("{name} {want} を mise で入れた ({path})"))
                        .note(INSTALLED_NOTE)
                }
                Ok(None) => Outcome::new(
                    Kind::Failed,
                    format!(
                        "{name} {want}: mise install {spec} は 0 で終わったが、読み直すと入っていない"
                    ),
                ),
                Err(e) => Outcome::new(Kind::Failed, format!("{name} {want}: {e}")),
            }
        }
    }
}

/// mise のグローバルの設定が決める版 (`mise ls --global --json` の道具ごとの `requested_version` と `source.path`)。読めなければ None。
fn global_versions(ctx: &mut Ctx, mise: &Path) -> Option<serde_json::Value> {
    let r = run_mise(
        ctx,
        mise,
        &["ls", "--global", "--json"],
        &[],
        QUERY_SECS,
        true,
    );
    if let Some(e) = failure(&r, "mise ls --global --json", QUERY_SECS) {
        ctx.say(format!("!! {e}"));
        return None;
    }
    match serde_json::from_str::<serde_json::Value>(&r.output.join("\n")) {
        Ok(v) if v.is_object() => Some(v),
        _ => {
            ctx.say("!! mise ls --global --json の出力を JSON として読めない");
            None
        }
    }
}

/// グローバルの設定の版が固定した版でなければ、その ※ の行。
pub fn override_note(global: &Option<serde_json::Value>, name: &str, want: &str) -> Option<String> {
    let global = global.as_ref()?;
    let entries = global.get(name).and_then(|v| v.as_array());
    let requested: Vec<(String, String)> = entries
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let v = e.get("requested_version")?.as_str()?.to_string();
            let src = e
                .pointer("/source/path")
                .and_then(|p| p.as_str())
                .unwrap_or("?")
                .to_string();
            Some((v, src))
        })
        .collect();
    if requested.is_empty() {
        return Some(format!(
            "mise のグローバルの設定に {name} が無い (conf.d の dotfiles-tools.toml がまだ置かれていない。手順 files が置く)。置かれるまで、mise.toml の無いディレクトリの {name} は shims から引けない"
        ));
    }
    if requested.iter().any(|(v, _)| v == want) {
        return None;
    }
    let (v, src) = &requested[0];
    Some(format!(
        "mise のグローバルの設定では {name} が {v} ({src}) で、dotfiles の版 {want} より勝っている (mise use -g で書いた config.toml など)。dotfiles の版にするなら、その行を消す"
    ))
}

/// `dotfiles-tools.toml` の道具名から PATH で探すコマンド名を返す (`bottom` だけ実行ファイル名が `btm`)。
pub fn command_name(tool: &str) -> &str {
    match tool {
        "bottom" => "btm",
        other => other,
    }
}

/// `path` が `dir` の配下にあるか (Windows のパスの決まり: `/` と `\`・大文字小文字・末尾区切りを揃えて境界で比べる。
/// 書いた形で合わなければ、両方存在するときは `canonicalize` 後でも比べる)。
fn is_under_dir(path: &Path, dir: &Path) -> bool {
    let check = |p: &Path, d: &Path| {
        let pk = path_key(&p.to_string_lossy(), true);
        let dk = path_key(&d.to_string_lossy(), true);
        !dk.is_empty() && pk.starts_with(&format!("{dk}\\"))
    };
    if check(path, dir) {
        return true;
    }
    match (std::fs::canonicalize(path), std::fs::canonicalize(dir)) {
        (Ok(p), Ok(d)) => check(&p, &d),
        _ => false,
    }
}

/// PATH 上で mise の shims (および `mise exec` / `mise activate` が使う installs) 以外の実行ファイルが優先されていれば、その ※ の行。
/// Windows では PC 全体の PATH (Machine PATH。例: 旧 winget 版の `C:\Program Files\nodejs\node.exe`) がユーザーの PATH (`mise\shims`) より先に評価される。
pub fn shadow_note(ctx: &Ctx, name: &str) -> Option<String> {
    let cmd = command_name(name);
    let found = ctx.sys.which(cmd)?;
    let data = mise_data_dir(ctx);
    let shims = data.join("shims");
    let installs = data.join("installs");
    if is_under_dir(&found, &shims) || is_under_dir(&found, &installs) {
        return None;
    }
    if name == "node" {
        Some(format!(
            "PATH で mise の shims ({}) より先に {} が引かれている (PC 全体の PATH はユーザーの PATH より先に評価される)。旧版 (例: winget の OpenJS.NodeJS.LTS) が優先されているため、winget uninstall --id OpenJS.NodeJS.LTS --exact 等で外してから新しく端末を開くと mise 版の node が使われる (手順は migrations/20261227-win-nodejs-to-mise.md)",
            shims.display(),
            found.display(),
        ))
    } else {
        Some(format!(
            "PATH で mise の shims ({}) より先に {} が引かれている (PC 全体の PATH はユーザーの PATH より先に評価される)。別の {cmd} (winget・MSI 等) を外すか PATH の並びを見直してから新しく端末を開くと mise 版の {name} が使われる",
            shims.display(),
            found.display(),
        ))
    }
}

/// 固定した版より新しい版 (mise の minimum_release_age を過ぎたもの) があれば、その ※ の行。確かめられなければ `!!` の行だけを出す。
fn newer_note(ctx: &mut Ctx, mise: &Path, name: &str, want: &str) -> Option<String> {
    let r = run_mise(
        ctx,
        mise,
        &["latest", name],
        &[LATEST_ENV],
        QUERY_SECS,
        true,
    );
    if let Some(e) = failure(&r, &format!("mise latest {name}"), QUERY_SECS) {
        ctx.say(format!(
            "!! {name} の新しい版があるかを確かめられなかった: {e}"
        ));
        return None;
    }
    let latest = r
        .output
        .iter()
        .map(|l| strip_ansi(l).trim().to_string())
        .rfind(|l| !l.is_empty())
        .unwrap_or_default();
    match compare(&latest, want) {
        Some(Ordering::Greater) => Some(format!(
            "{name} の新しい版 {latest} がある (mise の minimum_release_age を過ぎた版の中の最新) → 上げるなら {TOOLS_FILE} の版を書き換える (win/README.md の「mise で入れる道具」)"
        )),
        Some(_) => None,
        None => {
            ctx.say(format!(
                "!! {name} の新しい版があるかを確かめられなかった: mise latest {name} の出力 \"{latest}\" が版の形でない"
            ));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 手順 mise・mise-shims-path と files の後に、同じくいつも on で流れる
    //! - 本物の `dotfiles-tools.toml` は全部の桁まで書いた版を持ち、manifest が mise の conf.d に置く
    //! - 版の形でない版 (latest・1.27・文字列でない) は読まずに failed
    //! - 入っていなければ、check・dry-run は missing で入れず、apply は `mise install <道具>@<版>` を打って読み直し、ok と ※ を出す
    //! - 入っていれば、どの流し方でも ok で入れない
    //! - mise が PATH に無ければ winget の置き場を見る。どちらにも無ければ check は missing、apply は failed
    //! - install が落ちた・読み直して入っていなければ failed
    //! - グローバルの設定の版が違えば・無ければ ※、PATH で mise の shims/installs 以外の実行ファイルが優先されていれば ※、新しい版があれば ※ (どれも行の種類は変えない)
    //! - mise は `%USERPROFILE%` で、色を付けずに起こす

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::{self, Roots};
    use crate::testutil::TrackedMutex;
    use crate::testutil::{FakeSys, TempDir, stderr_line};
    use std::sync::Arc;

    const APPLY: Mode = Mode::Apply { force: false };
    const DRY_RUN: Mode = Mode::DryRun { force: false };
    const MISE: &str = "C:\\m\\mise.exe";

    struct World {
        t: TempDir,
    }

    /// 偽の mise の様子
    #[derive(Clone)]
    struct Fake {
        /// 入っている `<道具>@<版>`
        installed: Arc<TrackedMutex<Vec<String>>>,
        /// `mise ls --global --json` の出力
        global: String,
        /// `mise latest <道具>` の出力 (道具ごとの指定があればそちら、無ければ既定の `latest`)
        latest: String,
        latest_by_tool: std::collections::BTreeMap<String, String>,
        /// install を 1 で終わらせる
        install_fails: bool,
        /// install が 0 で終わっても入れない
        install_noop: bool,
    }

    impl Fake {
        fn new(installed: &[&str]) -> Self {
            Fake {
                installed: Arc::new(TrackedMutex::new(
                    installed.iter().map(|s| s.to_string()).collect(),
                )),
                global: global_json(
                    "go",
                    "1.27.4",
                    "C:\\h\\.config\\mise\\conf.d\\dotfiles-tools.toml",
                ),
                latest: "1.27.4".to_string(),
                latest_by_tool: std::collections::BTreeMap::new(),
                install_fails: false,
                install_noop: false,
            }
        }
    }

    fn global_json(name: &str, v: &str, src: &str) -> String {
        serde_json::json!({ name: [{
            "version": v,
            "requested_version": v,
            "source": { "type": "mise.toml", "path": src },
            "installed": true,
            "active": true,
        }]})
        .to_string()
    }

    fn done(output: Vec<String>, code: i32) -> RunResult {
        RunResult {
            exit: Exit::Code(code),
            output,
        }
    }

    impl World {
        fn new(tools: &str) -> Self {
            let t = TempDir::new("mise-tools");
            t.write("dotfiles/win/mise/dotfiles-tools.toml", tools);
            World { t }
        }

        fn home(&self) -> PathBuf {
            self.t.path().join("home")
        }

        fn sys(&self, fake: &Fake, on_path: bool) -> FakeSys {
            let f = fake.clone();
            let home = self.home();
            let sys = FakeSys::new(move |c| {
                assert_eq!(
                    c.cwd.as_deref(),
                    Some(home.as_path()),
                    "%USERPROFILE% で起こす"
                );
                assert_eq!(c.env_value("NO_COLOR").as_deref(), Some("1"));
                let args = c.args_lossy();
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                match args.as_slice() {
                    ["where", spec] => {
                        if f.installed.lock().iter().any(|s| s == spec) {
                            let (n, v) = spec.split_once('@').unwrap();
                            done(vec![format!("C:\\d\\installs\\{n}\\{v}")], 0)
                        } else {
                            done(
                                vec![
                                    stderr_line(&format!("mise ERROR {spec} not installed")),
                                    stderr_line(
                                        "mise ERROR Run with --verbose or MISE_VERBOSE=1 for more information",
                                    ),
                                ],
                                1,
                            )
                        }
                    }
                    ["install", spec] => {
                        if f.install_fails {
                            return done(vec![stderr_line("mise ERROR failed to download")], 1);
                        }
                        if !f.install_noop {
                            f.installed.lock().push(spec.to_string());
                        }
                        done(vec![stderr_line(&format!("mise ✓ {spec}"))], 0)
                    }
                    ["ls", "--global", "--json"] => done(vec![f.global.clone()], 0),
                    ["latest", name] => {
                        assert_eq!(
                            c.env_value(LATEST_ENV.0).as_deref(),
                            Some(LATEST_ENV.1),
                            "版の一覧の cache を使わずに引く"
                        );
                        let out = f
                            .latest_by_tool
                            .get(*name)
                            .cloned()
                            .unwrap_or_else(|| f.latest.clone());
                        done(vec![out], 0)
                    }
                    _ => panic!("知らないコマンド: {args:?}"),
                }
            });
            if on_path {
                sys.with_program("mise", MISE)
            } else {
                sys
            }
        }

        fn run(&self, sys: &FakeSys, mode: Mode) -> (Vec<Outcome>, String) {
            let mut out = Vec::new();
            let rows = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("dotfiles"),
                    roots: Roots::from_home(&self.home()),
                    state_dir: self.t.path().join("state"),
                    host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                    sys,
                    out: &mut out,
                };
                MiseTools.run(&mut ctx, mode)
            };
            (rows, String::from_utf8(out).unwrap())
        }
    }

    const GO: &str = "[tools]\ngo = \"1.27.4\"\n";

    fn installs(sys: &FakeSys) -> Vec<String> {
        sys.call_args()
            .into_iter()
            .filter(|a| a.starts_with("install "))
            .collect()
    }

    #[test]
    fn runs_after_mise_files_and_the_shims_path_and_is_always_on() {
        let i = MiseTools.info();
        assert_eq!((i.id, i.order, i.gate), ("mise-tools", 98, Gate::Always));
        assert!(i.ported);
        let ids: Vec<&str> = crate::steps::all().iter().map(|s| s.info().id).collect();
        let at = |id: &str| ids.iter().position(|x| *x == id).unwrap();
        for before in ["files", "mise", "mise-shims-path"] {
            assert!(at(before) < at(ID), "{before} の後");
        }
    }

    #[test]
    fn real_repo_tools_are_pinned_and_deployed_to_the_mise_conf_d() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let tools = read_tools(&repo.join("win").join("mise").join("dotfiles-tools.toml")).unwrap();
        for want in ["bottom", "go", "jq", "node"] {
            assert!(
                tools.iter().any(|(n, _)| n == want),
                "{want} を入れる: {tools:?}"
            );
        }
        let home = Path::new("/mnt/c/Users/u");
        let plan = manifest::load(&repo, &Roots::from_home(home)).unwrap();
        let f = plan
            .files
            .iter()
            .find(|f| f.repo_path == TOOLS_FILE)
            .expect("manifest に win/mise/dotfiles-tools.toml がある");
        assert_eq!(
            f.dst,
            home.join(".config")
                .join("mise")
                .join("conf.d")
                .join("dotfiles-tools.toml")
        );
    }

    #[test]
    fn versions_that_mise_resolves_are_rejected() {
        for (body, want) in [
            ("[tools]\ngo = \"latest\"\n", "全部の桁まで"),
            ("[tools]\ngo = \"1\"\n", "全部の桁まで"),
            ("[tools]\ngo = \"1.27.x\"\n", "全部の桁まで"),
            ("[tools]\ngo = 1.27\n", "文字列でない"),
            ("tools = 1\n", "表でない"),
            ("[tools\n", "TOML として読めない"),
        ] {
            let w = World::new(body);
            let sys = w.sys(&Fake::new(&[]), true);
            let (rows, _) = w.run(&sys, APPLY);
            assert_eq!(rows.len(), 1, "{body}");
            assert_eq!(rows[0].kind, Kind::Failed, "{body} {rows:?}");
            assert!(rows[0].text.contains(want), "{body} {rows:?}");
            assert!(sys.calls().is_empty(), "{body}: mise を打たない");
        }
        // 2 桁でも数字だけなら受ける (道具によって桁の数は違う)
        assert_eq!(parse_version("24.1"), Some(vec![24, 1]));
    }

    #[test]
    fn no_tools_is_ok_without_mise() {
        let w = World::new("# 空\n");
        let sys = w.sys(&Fake::new(&[]), false);
        let (rows, _) = w.run(&sys, APPLY);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert!(sys.calls().is_empty());
    }

    #[test]
    fn installs_a_missing_tool_only_on_apply() {
        let w = World::new(GO);
        let fake = Fake::new(&[]);
        let sys = w.sys(&fake, true);
        let (rows, _) = w.run(&sys, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        assert!(
            rows[0].text.contains("apply で mise install go@1.27.4"),
            "{rows:?}"
        );
        let (rows, _) = w.run(&sys, DRY_RUN);
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        assert!(rows[0].text.starts_with("[dry-run] "), "{rows:?}");
        assert!(installs(&sys).is_empty());
        let (rows, out) = w.run(&sys, APPLY);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert!(
            rows[0].text.contains("go 1.27.4 を mise で入れた"),
            "{rows:?}"
        );
        assert_eq!(rows[0].notes, vec![INSTALLED_NOTE.to_string()]);
        assert!(out.contains("mise install go@1.27.4"), "{out}");
        assert!(
            out.contains("  mise ✓ go@1.27.4"),
            "mise の出力を流す: {out}"
        );
        assert_eq!(installs(&sys), vec!["install go@1.27.4"]);
        // mise latest は where・install の後 (出た日なしで書かれた版の一覧の cache を、出た日つきで書き直す)
        let calls = sys.call_args();
        let last = |p: &str| calls.iter().rposition(|a| a.starts_with(p)).unwrap();
        assert!(
            last("latest ") > last("install ").max(last("where ")),
            "{calls:?}"
        );
        // 入れた後は何もしない
        let (rows, _) = w.run(&sys, APPLY);
        assert_eq!(
            (rows[0].kind, rows[0].notes.len()),
            (Kind::Ok, 0),
            "{rows:?}"
        );
        assert_eq!(installs(&sys).len(), 1);
    }

    #[test]
    fn an_installed_tool_is_ok_in_every_mode() {
        let w = World::new(GO);
        let sys = w.sys(&Fake::new(&["go@1.27.4"]), true);
        for mode in [Mode::Check, DRY_RUN, APPLY] {
            let (rows, _) = w.run(&sys, mode);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].kind, Kind::Ok, "{mode:?} {rows:?}");
            assert!(rows[0].notes.is_empty(), "{rows:?}");
            assert!(
                rows[0].text.contains("C:\\d\\installs\\go\\1.27.4"),
                "{rows:?}"
            );
        }
        assert!(installs(&sys).is_empty());
    }

    #[test]
    fn a_new_pin_counts_as_missing_even_if_an_older_version_is_installed() {
        let w = World::new("[tools]\ngo = \"1.27.5\"\n");
        let sys = w.sys(&Fake::new(&["go@1.27.4"]), true);
        let (rows, _) = w.run(&sys, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        assert!(rows[0].text.contains("go 1.27.5"), "{rows:?}");
    }

    #[test]
    fn finds_mise_in_the_winget_place_when_it_is_not_on_path() {
        let w = World::new(GO);
        let local = Roots::from_home(&w.home()).local_app_data;
        let exe = join_segments(&local, WINGET_MISE_REL);
        let sys = w.sys(&Fake::new(&[]), false);
        // どちらにも無い
        let (rows, _) = w.run(&sys, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Missing, "{rows:?}");
        assert!(
            rows[0].text.contains("手順 mise が mise を入れた後"),
            "{rows:?}"
        );
        let (rows, _) = w.run(&sys, APPLY);
        assert_eq!(rows[0].kind, Kind::Failed, "{rows:?}");
        assert!(rows[0].text.contains("--steps mise-tools"), "{rows:?}");
        assert!(sys.calls().is_empty());
        // winget の置き場にある (同じ apply で手順 mise が入れた直後)
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        let (rows, _) = w.run(&sys, APPLY);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert!(sys.calls().iter().all(|c| c.program == exe));
    }

    #[test]
    fn a_failed_or_silent_install_fails() {
        let w = World::new(GO);
        let mut fake = Fake::new(&[]);
        fake.install_fails = true;
        let sys = w.sys(&fake, true);
        let (rows, _) = w.run(&sys, APPLY);
        assert_eq!(rows[0].kind, Kind::Failed, "{rows:?}");
        assert!(rows[0].text.contains("failed to download"), "{rows:?}");
        let mut fake = Fake::new(&[]);
        fake.install_noop = true;
        let sys = w.sys(&fake, true);
        let (rows, _) = w.run(&sys, APPLY);
        assert_eq!(rows[0].kind, Kind::Failed, "{rows:?}");
        assert!(rows[0].text.contains("読み直すと入っていない"), "{rows:?}");
    }

    #[test]
    fn notes_an_overriding_global_version_and_a_missing_conf_d_file() {
        let w = World::new(GO);
        let mut fake = Fake::new(&["go@1.27.4"]);
        fake.global = global_json("go", "1.26.10", "C:\\h\\.config\\mise\\config.toml");
        let sys = w.sys(&fake, true);
        let (rows, _) = w.run(&sys, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "種類は変えない: {rows:?}");
        assert_eq!(rows[0].notes.len(), 1, "{rows:?}");
        assert!(
            rows[0].notes[0].contains("go が 1.26.10 (C:\\h\\.config\\mise\\config.toml)"),
            "{rows:?}"
        );
        let mut fake = Fake::new(&["go@1.27.4"]);
        fake.global = "{}".to_string();
        let sys = w.sys(&fake, true);
        let (rows, _) = w.run(&sys, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert!(
            rows[0].notes[0].contains("グローバルの設定に go が無い"),
            "{rows:?}"
        );
    }

    #[test]
    fn notes_a_newer_version_past_the_release_age() {
        let w = World::new(GO);
        let mut fake = Fake::new(&["go@1.27.4"]);
        fake.latest = "1.27.10".to_string();
        let sys = w.sys(&fake, true);
        let (rows, _) = w.run(&sys, Mode::Check);
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert_eq!(rows[0].notes.len(), 1, "{rows:?}");
        assert!(
            rows[0].notes[0].contains("新しい版 1.27.10"),
            "数で比べる: {rows:?}"
        );
        // 古い・同じ・読めない版は知らせない (読めなければ !! の行)
        for (latest, warn) in [("1.27.3", false), ("1.27.4", false), ("oops", true)] {
            let mut fake = Fake::new(&["go@1.27.4"]);
            fake.latest = latest.to_string();
            let sys = w.sys(&fake, true);
            let (rows, out) = w.run(&sys, Mode::Check);
            assert!(rows[0].notes.is_empty(), "{latest} {rows:?}");
            assert_eq!(out.contains("!! go の新しい版"), warn, "{latest} {out}");
        }
    }

    #[test]
    fn handles_multiple_tools_independently() {
        let w = World::new("[tools]\nbottom = \"0.15.0\"\ngo = \"1.27.4\"\n");
        let conf_d = "C:\\h\\.config\\mise\\conf.d\\dotfiles-tools.toml";
        let mut fake = Fake::new(&["go@1.27.4"]);
        fake.global = serde_json::json!({
            "bottom": [{
                "version": "0.15.0",
                "requested_version": "0.15.0",
                "source": { "type": "mise.toml", "path": conf_d },
                "installed": true,
                "active": true,
            }],
            "go": [{
                "version": "1.27.4",
                "requested_version": "1.27.4",
                "source": { "type": "mise.toml", "path": conf_d },
                "installed": true,
                "active": true,
            }],
        })
        .to_string();
        fake.latest_by_tool
            .insert("bottom".to_string(), "0.15.0".to_string());
        fake.latest_by_tool
            .insert("go".to_string(), "1.27.5".to_string());

        let sys = w.sys(&fake, true);
        let (rows, _) = w.run(&sys, Mode::Check);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].kind, Kind::Missing, "bottom は未導入: {rows:?}");
        assert!(rows[0].text.contains("bottom 0.15.0"), "{rows:?}");
        assert!(rows[0].notes.is_empty(), "{rows:?}");
        assert_eq!(rows[1].kind, Kind::Ok, "go は導入済み: {rows:?}");
        assert!(rows[1].text.contains("go 1.27.4"), "{rows:?}");
        assert_eq!(rows[1].notes.len(), 1, "go だけ新しい版の ※: {rows:?}");
        assert!(
            rows[1].notes[0].contains("go の新しい版 1.27.5"),
            "{rows:?}"
        );
        assert!(installs(&sys).is_empty());

        let (rows, _) = w.run(&sys, APPLY);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].kind, Kind::Ok, "{rows:?}");
        assert!(
            rows[0].text.contains("bottom 0.15.0 を mise で入れた"),
            "{rows:?}"
        );
        assert_eq!(rows[0].notes, vec![INSTALLED_NOTE.to_string()]);
        assert_eq!(rows[1].kind, Kind::Ok, "{rows:?}");
        assert_eq!(rows[1].notes.len(), 1, "{rows:?}");
        assert_eq!(
            installs(&sys),
            vec!["install bottom@0.15.0"],
            "未導入の bottom だけ入れる"
        );
    }

    #[test]
    fn notes_when_non_mise_executable_shadows_shims_on_path() {
        let w = World::new("[tools]\nbottom = \"0.15.0\"\ngo = \"1.27.5\"\nnode = \"26.15.1\"\n");
        let conf_d = "C:\\h\\.config\\mise\\conf.d\\dotfiles-tools.toml";
        let mut fake = Fake::new(&["bottom@0.15.0", "go@1.27.5", "node@26.15.1"]);
        fake.global = serde_json::json!({
            "bottom": [{
                "version": "0.15.0",
                "requested_version": "0.15.0",
                "source": { "type": "mise.toml", "path": conf_d },
                "installed": true,
                "active": true,
            }],
            "go": [{
                "version": "1.27.5",
                "requested_version": "1.27.5",
                "source": { "type": "mise.toml", "path": conf_d },
                "installed": true,
                "active": true,
            }],
            "node": [{
                "version": "26.15.1",
                "requested_version": "26.15.1",
                "source": { "type": "mise.toml", "path": conf_d },
                "installed": true,
                "active": true,
            }],
        })
        .to_string();
        fake.latest_by_tool
            .insert("bottom".to_string(), "0.15.0".to_string());
        fake.latest_by_tool
            .insert("go".to_string(), "1.27.5".to_string());
        fake.latest_by_tool
            .insert("node".to_string(), "26.15.1".to_string());

        let shims = Roots::from_home(&w.home())
            .local_app_data
            .join("mise")
            .join("shims");
        let installs_dir = Roots::from_home(&w.home())
            .local_app_data
            .join("mise")
            .join("installs");

        // 1. node が旧 winget 版 (Machine PATH) に乗っ取られ、bottom (btm) が別場所、go は shims から引かれる場合
        let sys = w
            .sys(&fake, true)
            .with_program("node", r"C:\Program Files\nodejs\node.exe")
            .with_program("btm", r"C:\tools\btm.exe")
            .with_program("go", &shims.join("go.exe").to_string_lossy());
        for mode in [Mode::Check, APPLY] {
            let (rows, _) = w.run(&sys, mode);
            assert_eq!(rows.len(), 3, "{mode:?} {rows:?}");
            // bottom (btm): 汎用通知 (行の種類は Ok のまま)
            assert_eq!(rows[0].kind, Kind::Ok, "{mode:?} {rows:?}");
            assert_eq!(rows[0].notes.len(), 1, "{mode:?} {rows:?}");
            assert!(
                rows[0].notes[0].contains(r"C:\tools\btm.exe")
                    && rows[0].notes[0].contains("別の btm")
                    && rows[0].notes[0].contains("mise 版の bottom"),
                "{rows:?}"
            );
            // go: shims 配下なので通知なし
            assert_eq!(rows[1].kind, Kind::Ok, "{mode:?} {rows:?}");
            assert!(rows[1].notes.is_empty(), "{mode:?} {rows:?}");
            // node: 旧 winget 版の移行手順 (OpenJS.NodeJS.LTS) を含む通知 (行の種類は Ok のまま)
            assert_eq!(rows[2].kind, Kind::Ok, "{mode:?} {rows:?}");
            assert_eq!(rows[2].notes.len(), 1, "{mode:?} {rows:?}");
            assert!(
                rows[2].notes[0].contains(r"C:\Program Files\nodejs\node.exe")
                    && rows[2].notes[0].contains("winget uninstall --id OpenJS.NodeJS.LTS --exact")
                    && rows[2].notes[0].contains("migrations/20261227-win-nodejs-to-mise.md"),
                "{rows:?}"
            );
        }

        // 2. installs 配下 (mise exec / mise activate) や大文字小文字・区切り違いの shims は乗っ取りとみなさない
        let sys = w
            .sys(&fake, true)
            .with_program(
                "node",
                &installs_dir
                    .join("node")
                    .join("26.15.1")
                    .join("node.exe")
                    .to_string_lossy(),
            )
            .with_program(
                "go",
                &shims
                    .join("GO.EXE")
                    .to_string_lossy()
                    .to_uppercase()
                    .replace('/', "\\"),
            )
            .with_program("btm", &shims.join("btm.exe").to_string_lossy());
        let (rows, _) = w.run(&sys, Mode::Check);
        assert!(
            rows.iter()
                .all(|r| r.kind == Kind::Ok && r.notes.is_empty()),
            "{rows:?}"
        );

        // 3. MISE_DATA_DIR 指定とディレクトリ境界 (shims-old は shims 配下ではない)
        let sys = w
            .sys(&fake, true)
            .with_env("MISE_DATA_DIR", r"D:\custom\mise")
            .with_program("node", r"D:\custom\mise\shims-old\node.exe")
            .with_program("go", r"d:/custom/mise/shims/go.exe");
        let (rows, _) = w.run(&sys, Mode::Check);
        assert!(
            rows[0].notes.is_empty(),
            "PATH に無い btm は通知しない: {rows:?}"
        );
        assert!(
            rows[1].notes.is_empty(),
            "MISE_DATA_DIR の shims 配下の go は通知しない: {rows:?}"
        );
        assert_eq!(
            rows[2].notes.len(),
            1,
            "shims-old は shims 配下ではないので通知する: {rows:?}"
        );
        assert!(
            rows[2].notes[0].contains(r"D:\custom\mise\shims-old\node.exe"),
            "{rows:?}"
        );
    }
}
