//! pin-updates (order 97): Windows に固定した版で入れているものに、固定した版より新しく、出てから猶予の日数 (`GRACE_DAYS`。7 日) 以上たった版
//! (見送っていないもの) が出ていないかを GitHub で確かめ、あれば名前ごとに 1 行と、上げるかを決める頼み方を知らせる。猶予の中の版と出た日の
//! 分からない版は知らせない (依存の更新の skill の候補 (`nix/scripts/windows-pin-updates.sh --candidates`) が、出た日の分からない版を選ばない
//! のと同じ)。もとは WSL の setup の手順 (今は無い) を写したもの (確かめる名前・新しい版の判定・見送り・知らせる文・keys.json の注意・確かめられ
//! ないときの文をそろえる)。新しい版の一覧と出た日は、WSL の `check-winget-version.sh --json --dates` (`winget.rs`)・
//! `check-herdr-app-version.sh --json` (`herdr.rs`)・`check-codex-version.sh --json` (`codex.rs`)・`check-claude-code-version.sh --json`
//! (`claude_code.rs`。codex と中身を共通にした `release_pins.rs`) と同じ判定で、GitHub は GraphQL の 1 回の
//! 問い合わせにまとめて読む (`github.rs`)。移し方は
//! dotfiles-private の docs/adr/060_win_runner_core_* の spec §8 の 6、猶予と GraphQL は docs/adr/157_win_pin_updates_grace_*。
//!
//! - 確かめる名前は WSL と同じ順 (`NAMES`)。on/off は、同じものを入れる手順と同じ道具の switch (ntn は windowsNtn、claude-code は windowsClaudeCode、
//!   herdr-app・herdr-core は windowsHerdr、openssh は windowsOpenssh、tailscale は windowsTailscale、codex は windowsCodex、agy は windowsAgy)。bootstrap の 5 つ (git・gh・pwsh・vs-buildtools・rustup) と、runner の手順 ghq・fzf・
//!   starship・mise が入れる ghq・fzf・starship・mise は、WSL と同じく Windows の ghq に dotfiles の clone がある (`%USERPROFILE%\ghq\github.com\pollenjp\dotfiles\.git`。
//!   bootstrap を流した) ときだけ
//! - 出た日 (猶予を数える起点) は名前ごとに WSL と同じ所から取る: winget-pkgs に載った日 (猶予の境目の commit の木に版のディレクトリがあるか)・
//!   GitHub の release が出た日 (openssh・git・gh)・herdr-app と herdr-core は版ごとの Windows の成果物の Last-Modified。
//!   codex と claude-code は版の一覧も出た日も GitHub の release (openai/codex の tag `rust-v<X.Y.Z>`・anthropics/claude-code の tag `v<X.Y.Z>`。
//!   新しく作った順の 100 件) から取る
//! - GitHub は Windows の gh で読む (`gh api graphql`。HTTP の crate を足さない)。gh を起こすたびに Windows で数秒かかるので、全部の名前を 1 回の
//!   問い合わせにまとめる (`github.rs`)。herdr-app・herdr-core は、版ごとの Windows の成果物が releases.herdr.dev にあるかと出た日を HEAD で見る
//!   (無い版は数えない)。gh では読めない所なので、WSL と同じ引数の curl (PATH で最初に見つかるもの。Windows はふつう System32 の curl.exe。
//!   Install-HerdrApp.ps1 も同じ探し方で、同じ取得元を落とす) を打つ
//! - 待つ上限は、GitHub への問い合わせが 60 秒、herdr-app と herdr-core の tag の続きと HEAD が 2 つで 60 秒 (WSL の名前ごとの `timeout 60`)。
//!   gh が無い・ログインしていない (`gh auth token` の終了コード。token は写しに取らず、流す口は受けた行を捨てる) ときは、名前を確かめずに知らせる
//! - 行: 見送っていない新しい版のうち、出てから猶予の日数以上たった版があれば · (知らせるだけ。終了コードに数えない。ps1 の手順が winget の
//!   新しい版を ✔ の行の ※ で出すのと同じく、直すことではない)、無ければ ✔。gh が無い・ログインしていない → manual、確かめられなかった名前が
//!   ある (出た日を確かめられなかった版がある名前も) → failed (WSL はどれも警告して exit 0。runner には setup を止めることが無いので、前の手順と
//!   同じく ⚠ の行にした)
//! - 出力 (手順の見出しの下) は WSL の script の出力と同じ形 (`!!` の行と字下げした続き)。違うのは、猶予の日数を見出しと「無い」の行に書くこと・
//!   gh が無いときの直し方 (WSL は home-manager switch、runner は bootstrap)・確かめられなかったときの「setup は続けます。」を書かないこと・
//!   releases.json の誤りの文のパス (runner の clone の Windows のパス)・runner にしか無い失敗の文 (見送りの一覧が読めない・GraphQL の応答・
//!   gh や curl を起こせない・curl が無い)
//! - 空白の読み方 (見送りの一覧の注釈と空行・ps1 の行頭と `=` の前後・わけの行頭) は、WSL の setup が流れる C.UTF-8 の bash の `[[:space:]]` と同じ
//!   (`is_space`。全角の空白なども数える)
//! - 依存の更新の skill が読む JSON の口 (`--list --json`・`--candidates --json`) と、人が読む `--candidates` は写さない
//!   (`nix/scripts/windows-pin-updates.sh` にある)。読む側は Linux の会話から repo の root で打つ
//! - Windows にも記録の置き場にも何も書かない。check・dry-run・apply は同じことをする (GitHub を読んで知らせるだけ)
//! - on/off は道具の switch `windowsGh` (gh の導入とログインを使うホスト。任意のアカウントで動く。dotfiles-private の
//!   docs/adr/111_win_runner_without_gh_*)。gh にログインできない PC (客先の PC など) では流さない (↷)

mod claude_code;
mod codex;
mod cua_driver;
mod gcloud;
mod github;
mod herdr;
mod release_pins;
mod winget;

#[cfg(test)]
mod tests;

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_checked};
use crate::context::{Ctx, ghq_owner_dir};
use crate::host::WINDOWS_GH;
use crate::process::{CommandSpec, Exit};
use crate::report::Kind;
use std::cmp::Ordering;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// 確かめる名前 (WSL の `all_names` と同じ順)
pub const NAMES: &[&str] = &[
    "openssh",
    "google-japanese-input",
    "ntn",
    "claude-code",
    "tailscale",
    "ghq",
    "fzf",
    "starship",
    "mise",
    "codex",
    "agy",
    "thorium",
    "orca",
    "glab",
    "aws-cli",
    "gcloud",
    "cua-driver",
    "git",
    "gh",
    "pwsh",
    "vs-buildtools",
    "rustup",
    "herdr-app",
    "herdr-core",
];

/// Codex CLI の名前 (`NAMES` の 1 つ。版は winget でなく、GitHub の release と nix/pkgs/codex/releases.json から読む)
const CODEX: &str = "codex";
/// Claude Code の名前 (`NAMES` の 1 つ。版は winget でなく、GitHub の release と nix/pkgs/claude-code/releases.json から読む)
const CLAUDE_CODE: &str = "claude-code";
/// Cua Driver の名前 (`NAMES` の 1 つ。版は winget でなく、trycua/cua の GitHub の release (`cua-driver-rs-v<X.Y.Z>`) と Install-CuaDriver.ps1 から読む)
const CUA_DRIVER: &str = "cua-driver";
/// Google Cloud CLI (gcloud) の名前 (`NAMES` の 1 つ。版は winget でなく、GCS JSON API と Install-Gcloud.ps1 から読む)
const GCLOUD: &str = "gcloud";

/// 待つ上限 (WSL の名前ごとの `timeout 60`)。GitHub への 1 回の問い合わせと、herdr-app・herdr-core の tag の続きと HEAD (2 つで 1 回) に使う
pub const LIMIT_SECS: u64 = 60;
/// 知らせるまでの猶予 (出てからの日数)。出てからこの日数以上たった版だけを知らせる (ユーザーの指示。依存の更新の skill の候補の猶予
/// 1・3・7 日のうち、いちばん長いものと同じ。WSL の `check-winget-version.sh` の `age >= 猶予` と同じく、日数は出た時刻からの 24 時間の数)
pub const GRACE_DAYS: u64 = 7;
/// `gh auth token` を待つ上限 (WSL は上限を置かない。手元の資格情報を読むだけなので、claude-env と同じ 30 秒)
const AUTH_SECS: u64 = 30;

/// 知らせる版があるときの見出し (WSL の字に猶予の日数を足したもの。日数は `GRACE_DAYS` と同じ字。試験が比べる)
pub const HEADING: &str = "Windows に固定した版より新しく、出てから 7 日以上たった版があります → コーディングエージェントに「dotfiles の Windows に固定した版を上げて」と頼み、上げるか (どの版か) を決める";
/// herdr-app に見送っていない新しい版があるときに、続きの行の末尾に添える keys.json の注意 (WSL と同じ字。dotfiles-private の
/// docs/adr/075_win_herdr_app_keys_upgrade_notice_*)
pub const KEYS_NOTE: [&str; 2] = [
    "※ herdr-app を上げるなら、新しい既定のキーも足す (dotfiles がキーを書き足した keys.json には、herdr-app を上げても新しい既定のキーが足されない)",
    "  → 上げる版までの更新ノート (What's new。中身は herdrdev/herdr-app の CHANGELOG.md) で keys.json に触れた項 (「if you edited keys.json, add …」など) を探し、Windows で効くキーを win/herdr-app/keys.json に足す (dotfiles のキーと重なる既定のキーは、その既定の値を keys.defaults.json に書く。win/README.md の「固定した版を上げる」)",
];
/// gh が見つからないとき (WSL の「home-manager switch の後に流し直す」は Windows では bootstrap)
pub const NO_GH: &str = "Windows に固定した版より新しい版があるかを確かめられませんでした (gh が見つからない。gh は -Gh または -Private の bootstrap (win/bootstrap/Install-Bootstrap.ps1 -Gh) が入れる。入れた後に流し直す)。";
/// gh がログインしていないとき (WSL と同じ字)
pub const NOT_LOGGED_IN: &str = "Windows に固定した版より新しい版があるかを確かめられませんでした (gh にログインしていない。gh auth login の後に流し直す)。";
/// 知らせる版が無いとき (WSL の字に猶予の日数を足したもの。後ろに確かめた名前と「)。」)
pub const NONE_PREFIX: &str = "Windows に固定した版より新しく、出てから 7 日以上たった版は無い (見送った版・出た日の分からない版を除く。確かめたもの: ";
/// 確かめられなかった名前があるとき (WSL と同じ字。後ろに名前とわけ。WSL の末尾の「setup は続けます。」は書かない)
pub const FAILED_PREFIX: &str =
    "Windows に固定した版より新しい版があるかを確かめられなかったもの: ";
/// SSH の会話の中で gh がログインしていないと読んだときに添える (確かめていない見込み)
const SSH_NOTE: &str = "SSH の会話の中 (SSH_CONNECTION・SSH_CLIENT がある) では、鍵で入った会話が Windows の資格情報マネージャーを読めず、gh がログインしていないように見えることがある (確かめていない)。デスクトップの端末で流す";

/// 名前ごとの on/off。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameGate {
    /// いつも確かめる
    Always,
    /// 道具の switch が true なら (同じものを入れる手順と同じ switch)
    Tool(&'static str),
    /// Windows の ghq に dotfiles の clone がある (bootstrap を流した) なら (bootstrap の 5 つと、bootstrap の clone の runner が入れる ghq・fzf・starship・mise)
    Bootstrapped,
}

/// 名前の on/off の決め方。
pub fn name_gate(name: &str) -> NameGate {
    match name {
        "ntn" => NameGate::Tool("windowsNtn"),
        "claude-code" => NameGate::Tool("windowsClaudeCode"),
        "herdr-app" | "herdr-core" => NameGate::Tool("windowsHerdr"),
        "openssh" => NameGate::Tool("windowsOpenssh"),
        "tailscale" => NameGate::Tool("windowsTailscale"),
        "codex" => NameGate::Tool("windowsCodex"),
        "agy" => NameGate::Tool("windowsAgy"),
        "thorium" => NameGate::Tool("windowsThorium"),
        "orca" => NameGate::Tool("windowsOrca"),
        "glab" => NameGate::Tool("windowsGlab"),
        "aws-cli" => NameGate::Tool("windowsAwsCli"),
        "gcloud" => NameGate::Tool("windowsGcloud"),
        "cua-driver" => NameGate::Tool("windowsCuaDriver"),
        "git" | "gh" | "pwsh" | "vs-buildtools" | "rustup" | "ghq" | "fzf" | "starship"
        | "mise" => NameGate::Bootstrapped,
        _ => NameGate::Always,
    }
}

/// 出てからの日数 (猶予がたったか)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    /// 出てから猶予の日数 (`GRACE_DAYS`) 以上たった (知らせる)
    Ripe,
    /// 出てから猶予の日数がたっていない
    Young,
    /// 出た日が分からない (合う release が無い) か、引いていない (見送った版)
    Unknown,
}

/// 固定した版より新しい版の 1 つ (WSL の `--json --dates` の newer の 1 つのうち、setup が使うもの)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newer {
    pub version: String,
    /// 見送った理由 (見送りの一覧にあれば)
    pub skipped: Option<String>,
    /// 出てからの日数 (見送っていない版だけを引く)
    pub age: Age,
}

/// 1 つの名前を確かめた結果 (WSL の `--json` の 1 行のうち、setup が使うもの)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub title: String,
    pub pinned: String,
    /// 固定した版より新しい版 (古い順。見送った版も理由つきで入れる)
    pub newer: Vec<Newer>,
}

impl Found {
    /// 知らせる 1 行 (WSL の setup の jq の式と同じ形: 見送っていない版のうち猶予がたった版が 3 つまでは並べ、4 つ以上は頭と末尾と個数)。
    /// 無ければ None。
    pub fn line(&self) -> Option<String> {
        let n: Vec<&str> = self
            .newer
            .iter()
            .filter(|x| x.skipped.is_none() && x.age == Age::Ripe)
            .map(|x| x.version.as_str())
            .collect();
        match n.len() {
            0 => None,
            1..=3 => Some(format!(
                "{}: {} → {}",
                self.title,
                self.pinned,
                n.join("・")
            )),
            k => Some(format!(
                "{}: {} → {}・…・{} (新しい版 {k} 個)",
                self.title,
                self.pinned,
                n[0],
                n[k - 1]
            )),
        }
    }
}

/// 確かめられなかったときに WSL の口が stderr に出す行 (呼ぶ側はここから `reason_of` でわけを作る)。
pub type Trouble = Vec<String>;

pub struct PinUpdates;

impl Step for PinUpdates {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "pin-updates",
            order: 97,
            title: "固定した版より新しく、出てから 7 日以上たった版が出ていないかを知らせる",
            // GitHub は gh (ログイン) で読む。windowsGh (gh のログインを使うホスト) が off なら流さない (ADR 111)
            gate: Gate::Tool(WINDOWS_GH),
            ported: true,
        }
    }

    /// check・dry-run・apply は同じ (GitHub を読んで知らせるだけで、何も書かない)
    fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
        notify(ctx)
    }

    /// 2 フェーズ apply: apply も check と同じこと (GitHub を読んで知らせるだけ) をするので、Phase 1 の行をそのまま使う。確かめられなかった
    /// (failed。オフライン・GitHub が答えない) ときも Phase 2 で問い合わせ直さない (上限の 60 秒の待ちが倍になる)
    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_checked(check_outcomes)
    }

    /// gh を上げる bootstrap が変えたら、確かめ直す (gh が無い・ログインしていないときの行が変わる)
    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["bootstrap"]
    }
}

/// このホストで確かめる名前 (`NAMES` の並び)。
pub fn selected(ctx: &Ctx) -> Vec<&'static str> {
    let bootstrapped = ghq_owner_dir(&ctx.roots.user_profile)
        .join("dotfiles")
        .join(".git")
        .exists();
    NAMES
        .iter()
        .copied()
        .filter(|n| match name_gate(n) {
            NameGate::Always => true,
            NameGate::Tool(key) => ctx.host.tool(key),
            NameGate::Bootstrapped => bootstrapped,
        })
        .collect()
}

/// WSL の `warn` と同じ形で出す (1 行目の頭に `!! `、続きの行は 3 つの空白で字下げ)。
fn warn(ctx: &mut Ctx, lines: &[String]) {
    if let Some((first, rest)) = lines.split_first() {
        ctx.say(format!("!! {first}"));
        for l in rest {
            ctx.say(format!("   {l}"));
        }
    }
}

/// gh が github.com にログインしているか (WSL と同じく `gh auth token` の終了コードで見る。手元の資格情報を読むだけ)。token (stdout) は写しに
/// 取らず (`stderr_only`)、流す口は受けた行を捨てる。
fn logged_in(ctx: &Ctx, gh: &Path) -> bool {
    if let Some(cache) = ctx.sys.cache() {
        return cache.gh_auth_ok(ctx.sys, gh);
    }
    let spec = CommandSpec::new(gh)
        .arg("auth")
        .arg("token")
        .stderr_only()
        .timeout(Duration::from_secs(AUTH_SECS));
    ctx.sys.run(&spec, &mut |_| {}).code() == Some(0)
}

/// 新しい版を確かめて知らせる (WSL の setup の手順の本体)。
pub fn notify(ctx: &mut Ctx) -> Vec<Outcome> {
    let names = selected(ctx);
    let Some(gh) = ctx.sys.which("gh") else {
        warn(ctx, &[NO_GH.to_string()]);
        return vec![
            Outcome::new(
                Kind::Manual,
                "固定した版より新しい版があるかを確かめられない (gh が見つからない)",
            )
            .note("gh は bootstrap が入れる (win/bootstrap/Install-Bootstrap.ps1 -Gh または -Private を流す)。入れた後に dotfiles check --steps pin-updates で確かめる"),
        ];
    };
    if !logged_in(ctx, &gh) {
        warn(ctx, &[NOT_LOGGED_IN.to_string()]);
        let mut o = Outcome::new(
            Kind::Manual,
            "固定した版より新しい版があるかを確かめられない (gh にログインしていない)",
        )
        .note("gh auth login の後に dotfiles check --steps pin-updates で確かめる");
        if ctx.in_ssh() {
            o = o.note(SSH_NOTE);
        }
        return vec![o];
    }
    let curl = ctx.sys.which("curl");
    let cutoff = now_secs() - (GRACE_DAYS * 86_400) as i64;
    let results = check_all(ctx, &gh, curl.as_deref(), &names, cutoff);
    let mut newer_lines = Vec::new();
    let mut failed: Vec<(&str, String)> = Vec::new();
    let mut herdr_app_newer = false;
    for (name, result) in &results {
        match result {
            Ok(found) => {
                if let Some(line) = found.line() {
                    newer_lines.push(line);
                    if *name == "herdr-app" {
                        herdr_app_newer = true;
                    }
                }
            }
            Err(trouble) => failed.push((name, reason_of(trouble))),
        }
    }

    let mut outcomes = Vec::new();
    if !newer_lines.is_empty() {
        let mut lines = vec![HEADING.to_string()];
        lines.extend(newer_lines.iter().cloned());
        let mut notes = newer_lines;
        // keys.json の注意は、警告のまとめが長い警告の間を省いても残る末尾に置く (WSL と同じ)
        if herdr_app_newer {
            lines.extend(KEYS_NOTE.iter().map(|s| s.to_string()));
            notes.push(KEYS_NOTE[0].trim_start_matches("※ ").to_string());
            notes.push(KEYS_NOTE[1].trim_start().to_string());
        }
        warn(ctx, &lines);
        let mut o = Outcome::new(Kind::Info, HEADING);
        o.notes = notes;
        outcomes.push(o);
    } else if failed.is_empty() {
        ctx.say(format!("{NONE_PREFIX}{})。", names.join("・")));
        outcomes.push(Outcome::new(
            Kind::Ok,
            format!(
                "固定した版より新しく、出てから {GRACE_DAYS} 日以上たった版は無い (見送った版・出た日の分からない版を除く。{} 個を確かめた)",
                names.len()
            ),
        ));
    }
    if !failed.is_empty() {
        let which: Vec<&str> = failed.iter().map(|(n, _)| *n).collect();
        warn(
            ctx,
            &[format!(
                "{FAILED_PREFIX}{} ({})。",
                which.join("・"),
                failed[0].1
            )],
        );
        let mut o = Outcome::new(
            Kind::Failed,
            format!(
                "固定した版より新しい版があるかを確かめられなかったもの: {}",
                which.join("・")
            ),
        );
        for (n, why) in &failed {
            o = o.note(format!("{n}: {why}"));
        }
        outcomes
            .push(o.note("直したら・時間をおいて dotfiles check --steps pin-updates で確かめ直す"));
    }
    outcomes
}

/// 今の UNIX 秒
fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// UNIX 秒を UTC の ISO 8601 (`2026-12-04T06:44:31Z`。GraphQL の GitTimestamp と GitHub の時刻の形) にする
pub fn iso_utc(secs: i64) -> String {
    let f =
        crate::fsutil::utc_fields(SystemTime::UNIX_EPOCH + Duration::from_secs(secs.max(0) as u64));
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        f[0], f[1], f[2], f[3], f[4], f[5]
    )
}

/// 名前ごとに確かめる (並びは `names` と同じ)。repo のファイルを読み、読めた名前の GitHub の読み物を 1 回の問い合わせにまとめ、名前ごとに
/// 新しい版と出てからの日数を決める。`cutoff` は猶予の境目 (UNIX 秒。これ以前に出た版は猶予がたった)。
pub fn check_all(
    ctx: &Ctx,
    gh: &Path,
    curl: Option<&Path>,
    names: &[&'static str],
    cutoff: i64,
) -> Vec<(&'static str, Result<Found, Trouble>)> {
    let limit = Duration::from_secs(LIMIT_SECS);
    // repo のファイル (ネットワークを使わない)
    let wingets: Vec<(&winget::WingetSpec, Result<winget::Local, Trouble>)> = names
        .iter()
        .filter_map(|n| winget::SPECS.iter().find(|s| s.name == *n))
        .map(|s| (s, winget::read_local(ctx, s)))
        .collect();
    let herdr_local = names
        .iter()
        .any(|n| herdr::COMPONENTS.iter().any(|(c, _, _)| c == n))
        .then(|| herdr::read_local(ctx));
    let codex_local = names.contains(&CODEX).then(|| codex::read_local(ctx));
    let claude_code_local = names
        .contains(&CLAUDE_CODE)
        .then(|| claude_code::read_local(ctx));
    let cua_driver_local = names
        .contains(&CUA_DRIVER)
        .then(|| cua_driver::read_local(ctx));
    let gcloud_local = names.contains(&GCLOUD).then(|| gcloud::read_local(ctx));
    // GitHub の読み物を 1 回にまとめる
    let mut ask = github::Ask::default();
    for (spec, local) in &wingets {
        let Ok(local) = local else { continue };
        ask.winget.push(github::WingetAsk {
            name: spec.name,
            dir: winget::manifest_dir(&local.id),
            old: spec.dates == winget::Dates::Winget,
        });
        if let winget::Dates::Release { repo, first, key } = spec.dates {
            ask.releases.push(github::ReleaseAsk {
                name: spec.name,
                repo,
                first,
                assets: key.needs_assets(),
            });
        }
    }
    if let Some(Ok(_)) = &herdr_local {
        for (name, _, repo) in herdr::COMPONENTS {
            ask.tags.push(github::TagAsk { name, repo });
        }
    }
    if let Some(Ok(_)) = &codex_local {
        ask.releases.push(github::ReleaseAsk {
            name: CODEX,
            repo: codex::REPO,
            first: codex::FIRST,
            assets: false,
        });
    }
    if let Some(Ok(_)) = &claude_code_local {
        ask.releases.push(github::ReleaseAsk {
            name: CLAUDE_CODE,
            repo: claude_code::REPO,
            first: claude_code::FIRST,
            assets: false,
        });
    }
    if let Some(Ok(_)) = &cua_driver_local {
        ask.releases.push(github::ReleaseAsk {
            name: CUA_DRIVER,
            repo: cua_driver::REPO,
            first: cua_driver::FIRST,
            assets: false,
        });
    }
    let reply = if ask.is_empty() {
        github::Reply::empty()
    } else {
        github::fetch(
            ctx,
            gh,
            &github::query(&ask, &iso_utc(cutoff)),
            Instant::now() + limit,
        )
    };
    // herdr-app と herdr-core は、tag の続きと HEAD を 2 つで 1 つの上限の中で読む (WSL も check-herdr-app-version.sh を 1 回だけ呼ぶ)
    let mut herdr_found: Vec<(&str, Result<Found, Trouble>)> = Vec::new();
    if let Some(local) = &herdr_local {
        let deadline = Instant::now() + limit;
        for (name, kind, repo) in herdr::COMPONENTS {
            let r = local.clone().and_then(|local| {
                let ask = github::TagAsk { name, repo };
                let mut page = reply.tags(name, repo)?;
                let mut tags = std::mem::take(&mut page.names);
                while let Some(after) = page.next.take() {
                    page = github::more_tags(ctx, gh, &ask, &after, deadline)?;
                    tags.append(&mut page.names);
                }
                herdr::component(ctx, curl, &local, (name, kind), &tags, cutoff, deadline)
            });
            herdr_found.push((name, r));
        }
    }
    let gcloud_found = gcloud_local.as_ref().map(|local| {
        let deadline = Instant::now() + limit;
        local
            .clone()
            .and_then(|local| gcloud::fetch(ctx, curl, &local, cutoff, deadline))
    });
    names
        .iter()
        .map(|name| {
            let result = if let Some((_, r)) = herdr_found.iter().find(|(n, _)| n == name) {
                r.clone()
            } else if let (true, Some(r)) = (*name == GCLOUD, &gcloud_found) {
                r.clone()
            } else if let (true, Some(local)) = (*name == CODEX, &codex_local) {
                local.clone().and_then(|local| {
                    Ok(codex::found(
                        &local,
                        &reply.releases(CODEX, codex::REPO)?,
                        cutoff,
                    ))
                })
            } else if let (true, Some(local)) = (*name == CLAUDE_CODE, &claude_code_local) {
                local.clone().and_then(|local| {
                    Ok(claude_code::found(
                        &local,
                        &reply.releases(CLAUDE_CODE, claude_code::REPO)?,
                        cutoff,
                    ))
                })
            } else if let (true, Some(local)) = (*name == CUA_DRIVER, &cua_driver_local) {
                local.clone().and_then(|local| {
                    Ok(cua_driver::found(
                        &local,
                        &reply.releases(CUA_DRIVER, cua_driver::REPO)?,
                        cutoff,
                    ))
                })
            } else if let Some((spec, local)) = wingets.iter().find(|(s, _)| s.name == *name) {
                local
                    .clone()
                    .and_then(|local| winget_found(spec, &local, &reply, cutoff))
            } else {
                Err(vec![format!("!! 知らない名前です: {name}")])
            };
            (*name, result)
        })
        .collect()
}

/// winget の 1 つの名前の新しい版と、見送っていない版の出てからの日数 (WSL の `check-winget-version.sh --json --dates`。出た日を引くのは、
/// 見送っていない新しい版があるときだけ)
fn winget_found(
    spec: &winget::WingetSpec,
    local: &winget::Local,
    reply: &github::Reply,
    cutoff: i64,
) -> Result<Found, Trouble> {
    let dir = winget::manifest_dir(&local.id);
    let mut newer = winget::newer(spec, local, reply.winget_now(spec.name, &dir)?)?;
    if newer.iter().any(|n| n.skipped.is_none()) {
        let age: Box<dyn Fn(&str) -> Age> = match spec.dates {
            winget::Dates::Winget => {
                let old = reply.winget_old(spec.name, &dir)?;
                Box::new(move |v| {
                    if old.contains(v) {
                        Age::Ripe
                    } else {
                        Age::Young
                    }
                })
            }
            winget::Dates::Release { repo, key, .. } => {
                let rows = release_rows(key, &reply.releases(spec.name, repo)?);
                Box::new(move |v| match rows.iter().find(|(k, _)| k == v) {
                    Some((_, at)) if *at <= cutoff => Age::Ripe,
                    Some(_) => Age::Young,
                    None => Age::Unknown,
                })
            }
        };
        for n in newer.iter_mut().filter(|n| n.skipped.is_none()) {
            n.age = age(&n.version);
        }
    }
    Ok(winget::found(spec, local, newer))
}

/// release の一覧から、winget の版の形の鍵と出た時刻 (UNIX 秒) を、出た順 (古い順) に (WSL の date_rows: draft と出た時刻の無い release、
/// 鍵の読めない release は除く。同じ鍵が 2 つあれば、早く出た方が先。WSL は読めない時刻があると一覧ごと読めないとするが、GitHub はいつも
/// ISO 8601 で返すので、runner はその release だけを除く)
pub fn release_rows(key: winget::ReleaseKey, releases: &[github::Release]) -> Vec<(String, i64)> {
    let mut rows: Vec<(String, i64)> = releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let at = crate::token_audit::parse_iso(r.published.as_deref()?)?;
            Some((key.key(&r.tag, &r.assets)?, at))
        })
        .collect();
    rows.sort_by_key(|(_, at)| *at);
    rows
}

/// 確かめられなかったわけを 1 行にする (WSL の `reason_of`: 行ごとに頭の `!! ` と空白を落とし、空でない最初の 2 行を「 / 」でつなぐ)。
pub fn reason_of(lines: &[String]) -> String {
    lines
        .iter()
        .map(|l| l.strip_prefix("!! ").unwrap_or(l))
        .map(|l| l.trim_start_matches(is_space))
        .filter(|l| !l.is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join(" / ")
}

/// WSL の口が確かめられなかったときに stderr へ出す行 (`cannot_check`: 1 つめの引数を `!! ` で、残りを 3 つの空白で字下げして行ごとに)。
pub fn cannot_check(first: &str, rest: &[&str]) -> Trouble {
    let mut lines = vec![format!("!! {first}")];
    for r in rest {
        for l in r.split('\n') {
            lines.push(format!("   {l}"));
        }
    }
    lines
}

/// 待つ上限を過ぎたとき (WSL は `timeout` が口を止め、それまでに stderr に出た行があればそれを、無ければ「60 秒で返らなかった」をわけにする)。
pub fn timed_out(err: &[String]) -> Trouble {
    if err.is_empty() {
        vec![format!("{LIMIT_SECS} 秒で返らなかった")]
    } else {
        err.to_vec()
    }
}

/// 待つ上限までの残り (過ぎていれば None)
pub fn remaining(deadline: Instant) -> Option<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
}

/// 打った結果 (stdout と stderr を分けたもの)。
pub struct Split {
    pub exit: Exit,
    pub out: Vec<String>,
    pub err: Vec<String>,
}

/// コマンドを打ち、stdout と stderr を分けて受ける (gh api は失敗したときも stdout に応答の本文を、stderr にわけを書く)。stdout だけを写しに取り、
/// 流す口で受けた全部の行から写しの行を順に除いたものを stderr とする (流す口には届いた順に全部が来る)。同じ字の行が stdout と stderr の両方に
/// あると、stderr の中の並びが入れ替わりうる (中身は変わらない)。gh・curl の stdout (JSON・ヘッダ) と stderr (わけ) は同じ字にならない。
pub fn run_split(ctx: &Ctx, spec: CommandSpec) -> Split {
    let mut all = Vec::new();
    let r = ctx
        .sys
        .run(&spec.stdout_only(), &mut |l| all.push(l.to_string()));
    let mut err = Vec::new();
    let mut j = 0;
    for l in all {
        if j < r.output.len() && r.output[j] == l {
            j += 1;
        } else {
            err.push(l);
        }
    }
    Split {
        exit: r.exit,
        out: r.output,
        err,
    }
}

/// bash の `[[:space:]]` (WSL の script の正規表現・注釈の行・`reason_of` の空白)。WSL の setup が流れる C.UTF-8 の glibc の space の字: ASCII の空白
/// (タブ〜CR と空白) と U+1680・U+2000〜U+2006・U+2008〜U+200A・U+2028・U+2029・U+205F・U+3000 (全角の空白)。改行しない空白 (U+00A0・U+2007・
/// U+202F) と U+0085 は入らない (C.UTF-8 の bash で確かめた。試験も比べる)
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r'
            | ' '
            | '\u{1680}'
            | '\u{2000}'..='\u{2006}'
            | '\u{2008}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// bash の `while IFS= read -r line || [[ -n ${line} ]]` が読む行 (改行で区切る。最後の改行の後ろの空は読まない。CR は残す)
pub fn read_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

/// bash の `read -r a b … <<<"${line}"` (既定の IFS の空白はスペースとタブ): 前後の空白を落とし、空白で区切った頭の `n - 1` 個と、残り (間の空白は
/// 残す) を返す。
pub fn read_fields(line: &str, n: usize) -> Vec<&str> {
    let ifs = |c: char| c == ' ' || c == '\t';
    let mut rest = line.trim_matches(ifs);
    let mut fields = Vec::with_capacity(n);
    while fields.len() + 1 < n {
        match rest.find(ifs) {
            Some(i) => {
                fields.push(&rest[..i]);
                rest = rest[i..].trim_start_matches(ifs);
            }
            None => {
                fields.push(rest);
                rest = "";
            }
        }
    }
    fields.push(rest);
    fields
}

/// 見送りの一覧 (「版 理由」。WSL の check-winget-version.sh・check-codex-version.sh と同じく BOM 付き・CRLF でも読み、`#` で始まる行と空行は
/// 読まない)。`rel` は repo からの相対、`title` と `example` は書き損じの文に出す題と版の例、`parts` は版の形。無ければ空。並びはファイルの行の
/// 順 (同じ版の行が 2 つあれば、呼ぶ側は初めの行の理由を使う)。書き損じの行は WSL と同じ文を返す。
pub fn read_version_skips(
    ctx: &Ctx,
    rel: &str,
    title: &str,
    example: &str,
    parts: (usize, usize),
) -> Result<Vec<(String, String)>, Trouble> {
    let path = ctx.repo_path(rel);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = match std::fs::read(&path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        // ファイルはあるが読めない (WSL は bash のリダイレクトの誤りで口が落ちる。文は bash のものなので、runner の文にする)
        Err(e) => {
            return Err(cannot_check(
                &format!("見送りの一覧が読めません ({rel}): {e}"),
                &[],
            ));
        }
    };
    let mut out = Vec::new();
    for (i, raw) in read_lines(&text).into_iter().enumerate() {
        let n = i + 1;
        let line = if n == 1 {
            raw.strip_prefix('\u{feff}').unwrap_or(raw)
        } else {
            raw
        };
        let line = line.strip_suffix('\r').unwrap_or(line);
        let t = line.trim_start_matches(is_space);
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let f = read_fields(line, 2);
        let (v, reason) = (f[0], f[1]);
        if !version_form(v, parts) || reason.is_empty() {
            return Err(cannot_check(
                &format!("見送りの一覧の {n} 行目が読めません ({rel}): {line}"),
                &[&format!(
                    "1 行に「版 理由」を空白で区切って書く。版は {title} の版の形 (例: {example} 試したら設定が読めなかった)。"
                )],
            ));
        }
        out.push((v.to_string(), reason.to_string()));
    }
    Ok(out)
}

/// 版の形 (`.` で区切った数の欄が `min` 個から `max` 個。WSL の `^[0-9]+(\.[0-9]+){1,3}$` は 2〜4、`^[0-9]+\.[0-9]+\.[0-9]+$` は 3)
pub fn version_form(v: &str, (min, max): (usize, usize)) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    (min..=max).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// WSL の `newer_than`: `a` が `b` と違い、`sort -V` で後ろに来るか。
pub fn newer_than(a: &str, b: &str) -> bool {
    a != b && version_cmp(a, b) == Ordering::Greater
}

/// GNU の `sort -V` の比べ方: gnulib の filevercmp で比べ、同じなら sort の最後の比べ方 (バイト列) で比べる。並べるのは版の形の正規表現を通った
/// 数と `.` だけの字で、その範囲では coreutils の版によらず同じ (`.` で始まる名前と、英字や `~` の拡張子の扱いは、新しい filevercmp に合わせた。
/// 古い coreutils の sort とは違う)
pub fn version_cmp(a: &str, b: &str) -> Ordering {
    match filevercmp(a.as_bytes(), b.as_bytes()) {
        Ordering::Equal => a.as_bytes().cmp(b.as_bytes()),
        o => o,
    }
}

/// gnulib の filevercmp (coreutils の `sort -V`・`ls -v`)。
fn filevercmp(a: &[u8], b: &[u8]) -> Ordering {
    if a.is_empty() {
        return if b.is_empty() {
            Ordering::Equal
        } else {
            Ordering::Less
        };
    }
    if b.is_empty() {
        return Ordering::Greater;
    }
    // 頭の "." は "." → ".." → ほかの "." で始まるもの → ほかの順
    if a[0] == b'.' {
        if b[0] != b'.' {
            return Ordering::Less;
        }
        let (adot, bdot) = (a.len() == 1, b.len() == 1);
        if adot {
            return if bdot {
                Ordering::Equal
            } else {
                Ordering::Less
            };
        }
        if bdot {
            return Ordering::Greater;
        }
        let adotdot = a[1] == b'.' && a.len() == 2;
        let bdotdot = b[1] == b'.' && b.len() == 2;
        if adotdot {
            return if bdotdot {
                Ordering::Equal
            } else {
                Ordering::Less
            };
        }
        if bdotdot {
            return Ordering::Greater;
        }
    } else if b[0] == b'.' {
        return Ordering::Greater;
    }
    let ap = file_prefixlen(a);
    let bp = file_prefixlen(b);
    let one_pass_only = ap == a.len() && bp == b.len();
    let r = verrevcmp(&a[..ap], &b[..bp]);
    if r != 0 || one_pass_only {
        r.cmp(&0)
    } else {
        verrevcmp(a, b).cmp(&0)
    }
}

/// 末尾の拡張子 (`(\.[A-Za-z~][A-Za-z0-9~]*)*$`) を除いた長さ。
fn file_prefixlen(s: &[u8]) -> usize {
    let n = s.len();
    let mut prefixlen = 0;
    let mut i = 0;
    loop {
        if i == n {
            return prefixlen;
        }
        i += 1;
        prefixlen = i;
        while i + 1 < n && s[i] == b'.' && (s[i + 1].is_ascii_alphabetic() || s[i + 1] == b'~') {
            i += 2;
            while i < n && (s[i].is_ascii_alphanumeric() || s[i] == b'~') {
                i += 1;
            }
        }
    }
}

/// 版の字の並べ方での 1 字の重み (終わりは `~` のほかの全部より前)。
fn order(s: &[u8], pos: usize) -> i32 {
    if pos >= s.len() {
        return -1;
    }
    let c = s[pos];
    if c.is_ascii_digit() {
        0
    } else if c.is_ascii_alphabetic() {
        i32::from(c)
    } else if c == b'~' {
        -2
    } else {
        i32::from(c) + 256
    }
}

/// dpkg の verrevcmp (数でない所は字の重みで、数の所は頭の 0 を落として値で比べる)。
fn verrevcmp(s1: &[u8], s2: &[u8]) -> i32 {
    let (mut p1, mut p2) = (0, 0);
    while p1 < s1.len() || p2 < s2.len() {
        let mut first_diff = 0;
        while (p1 < s1.len() && !s1[p1].is_ascii_digit())
            || (p2 < s2.len() && !s2[p2].is_ascii_digit())
        {
            let c1 = order(s1, p1);
            let c2 = order(s2, p2);
            if c1 != c2 {
                return c1 - c2;
            }
            p1 += 1;
            p2 += 1;
        }
        while p1 < s1.len() && s1[p1] == b'0' {
            p1 += 1;
        }
        while p2 < s2.len() && s2[p2] == b'0' {
            p2 += 1;
        }
        while p1 < s1.len() && p2 < s2.len() && s1[p1].is_ascii_digit() && s2[p2].is_ascii_digit() {
            if first_diff == 0 {
                first_diff = i32::from(s1[p1]) - i32::from(s2[p2]);
            }
            p1 += 1;
            p2 += 1;
        }
        if p1 < s1.len() && s1[p1].is_ascii_digit() {
            return 1;
        }
        if p2 < s2.len() && s2[p2].is_ascii_digit() {
            return -1;
        }
        if first_diff != 0 {
            return first_diff;
        }
    }
    0
}
