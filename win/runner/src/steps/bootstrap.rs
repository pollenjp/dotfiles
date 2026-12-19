//! bootstrap (order 5): `win/bootstrap/Install-Bootstrap.ps1 -Check` を流し、runner の前提 (Git for Windows・PowerShell 7・clone・
//! Smart App Control と、`-Gh` の形では gh とそのログイン、`-Private` の形ではさらに dotfiles-private・agent-skills-private・Build Tools・rustup)
//! を runner の出力にも出す (dotfiles-private の docs/adr/058_win_runner_bootstrap_* §2 H)。
//!
//! `-Check` が、入っている Git for Windows・GitHub CLI が固定した版より古いと出したら (締めの行の「→ -Upgrade で上げる」)、apply で
//! `Install-Bootstrap.ps1 -Upgrade` を流して上げる (道具ごとに UAC の確認が出る。使っているプロセスがあれば ps1 が上げずに並べる。下げない・入れない。
//! dotfiles-private の docs/adr/161_win_runner_git_gh_upgrade_*)。SSH の会話では UAC の確認を出せないので上げずに知らせる。
//! ほかの差は確かめるだけで、apply でも引数なしの bootstrap は流さない (gh のログインと、道具を入れる UAC を runner の中で待たない。揃えるのは人が
//! bootstrap を流す)。
//! どのホストでも on。道具の switch `pjpPrivateRepos` (pollenjp の private な repo を使うホスト) が on なら `-Private` を付けて、
//! gh とそのログイン・dotfiles-private・agent-skills-private の clone と、Build Tools・rustup (agent-skills-private の道具を cargo で作る) も確かめる。
//! `pjpPrivateRepos` が off で `windowsGh` が on なら `-Gh` を付けて、gh とそのログイン・public な dotfiles と agent-skills の clone と手元のホストの値を確かめる。
//! 両方 off なら gh を使わない既定の形 (public な dotfiles と agent-skills の clone と、手元のホストの値 `%USERPROFILE%\.config\dotfiles\host.toml`。Build Tools と
//! rustup は見ない: runner は配った exe で動けるので、`-Rust` は付けない) を確かめる (win/README.md の
//! 「bootstrap (新しい Windows で最初に流す)」・dotfiles-private の docs/adr/111_win_runner_without_gh_*・docs/adr/117_win_runner_exe_release_*。
//! 前は claudePrivateSkills のホストだけ on だった: ADR 094)。
//! SAC は bootstrap の行で見せ、runner で重ねて読まない (オンなら runner の exe はそもそも動かない)。

use super::ps1::{UAC_LEFT, find_powershell, powershell_command, run_streaming};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, WingetNeeds, changed_unless_same};
use crate::cache::WINGET_CACHE_ENV;
use crate::context::Ctx;
use crate::host::{PJP_PRIVATE_REPOS, WINDOWS_GH};
use crate::process::{Exit, RunResult};
use crate::report::Kind;
use std::path::PathBuf;
use std::time::Duration;

pub const SCRIPT: &str = "win/bootstrap/Install-Bootstrap.ps1";
/// 状態の表の見出し (bootstrap の行の形は「<題> : <文>」)
const HEADER: &str = "Git for Windows : ";
/// dotfiles の clone が origin の既定の branch より古いときの、bootstrap の行の印 (Install-Bootstrap.ps1 の Format-CloneStaleness の behind)。
/// bootstrap は終了コードに数えないので、0 でも見る
const BEHIND_MARK: &str = "(origin の既定の branch より古い clone)";
/// そのときの行 (· 知らせるだけ。終了コードに数えない)
const BEHIND_TEXT: &str = "dotfiles の clone が origin の既定の branch より古い → dotfiles --self-update で進める (runner は clone を進めない)";
const CHECK_SECS: u64 = 120;
/// `-Upgrade` を待つ長さ。ps1 の UAC の確認の期限 (`$script:UpgradeUacSeconds`。-Upgrade を始めてから 900 秒。過ぎたら聞かず、昇格した側も
/// winget を打たない) に、期限の間際に押した installer (Git は約 70 MB) を落として入れる間を足した長さ。時間切れで止めるのは直の子の
/// PowerShell とその子孫のうち昇格していないものだけで、UAC で昇格した winget は止まらずに続く (`process` の時間切れは、権限の無い昇格した
/// 子孫を止められない)。期限より短くすると、待つのをやめた後に押された installer が、後の手順の git と重なって走りうる
const UPGRADE_SECS: u64 = 1800;
/// `-Check` の締めの行のうち、固定した版より古い Git・gh を `-Upgrade` で上げる行の印 (Install-Bootstrap.ps1 の Format-BootstrapVerdict)
const UPGRADE_MARK: &str = "→ -Upgrade で上げる";
/// `-Check` の状態の表の、`-Upgrade` で上げる道具の行の印 (Get-BootstrapRows。行の頭「⚠ <題> : 」から上げる道具の題を拾う)
const UPGRADE_ROW_MARK: &str = "→ 上げる (-Upgrade";
/// `-Check` の状態の表の、道具の版が読めなかった行の印 (Get-BootstrapRows)
const UNREADABLE_VERSION_MARK: &str = "入っているが版が読めない";
/// `-Upgrade` 対象の道具の題 (Install-Bootstrap.ps1 の Get-BootstrapPackages の Title)
const UPGRADE_TOOL_TITLES: [&str; 2] = ["Git for Windows", "GitHub CLI"];
/// `-Upgrade` 対象 (Git for Windows・GitHub CLI) の版が読めず `-Upgrade` 要否を判定できなかったときに
/// `Outcome.notes` へ添える注記の接頭辞
pub(super) const UNREADABLE_UPGRADE_VERSION_NOTE: &str =
    "版が読めないため -Upgrade の要否を判定できなかった: ";
/// `-Check` の締めの行のうち、runner の直さない差 (止める理由・引数なしの bootstrap で揃える・直す・※ の手順で直す) の印 (Format-BootstrapVerdict)。
/// どれも無く、上げる行だけなら「bootstrap の差がある」を出さない
const OTHER_MARKS: [&str; 4] = [
    "止める理由があるので何も変えていない",
    "→ 引数なしで流すと揃える",
    "→ 引数なしで流すと直す",
    "→ ※ の手順で直す",
];
/// `-Upgrade` の、上げるものが無かった行 (`-Check` の後に、ほかで上がった)
const NOTHING_MARK: &str = "上げるものは無い";
/// `-Upgrade` の道具ごとの結果の行のうち、上げた行の終わり (行の頭「  <題> : 」から上げた道具の題を拾う。Format-UpgradeResultLine)
const UPGRADED_MARK: &str = "(上げた)";
/// `-Upgrade` の締めの行の印と、当たったときの締めの表の行 (Install-Bootstrap.ps1 の Format-UpgradeVerdict。当たったものを上から全部出す)
const UPGRADE_FIXES: &[(&str, Kind, &str, &str)] = &[
    (
        "を使っているプロセスがあるので上げなかった",
        Kind::Manual,
        "使っているプロセスがあるので上げなかった (上の出力に並んだプロセス)",
        "[段 3: 人] 上の出力に並んだプロセス (Git Bash・Windows の Claude Code の会話が打つ git など) を閉じてから dotfiles apply --steps bootstrap を流し直す (Git Bash の中から流したなら、PowerShell の窓で流し直す)",
    ),
    (
        "UAC の確認で「はい」を押さなかったので",
        Kind::Manual,
        "UAC の確認で「はい」を押さなかったので上げなかった",
        "[段 1: コマンド] dotfiles apply --steps bootstrap を流し直し、Windows のデスクトップの UAC の確認で「はい」を押す",
    ),
    (
        "UAC の確認を待ちきれなかったので",
        Kind::Manual,
        "UAC の確認を待ちきれなかったので上げなかった (-Upgrade を始めてから 15 分のうちに「はい」が押されなかった)",
        "[段 1: コマンド] dotfiles apply --steps bootstrap を流し直し、Windows のデスクトップに UAC の確認が出たらすぐ「はい」を押す",
    ),
    (
        "UAC の確認を出せなかった",
        Kind::Manual,
        "UAC の確認を出せなかったので上げなかった",
        "[段 1: コマンド] デスクトップの PowerShell で dotfiles apply --steps bootstrap を流し直す (SSH の会話などでは UAC の確認を出せない)",
    ),
    (
        "昇格した側のアカウントに winget が無いので",
        Kind::Manual,
        "UAC で昇格した側のアカウントに winget が無いので上げなかった",
        "[段 3: 人] 上の出力の ※ の手順で、UAC で資格情報を入れるアカウントに winget を登録してから dotfiles apply --steps bootstrap を流し直す",
    ),
    (
        "が上がっていない",
        Kind::Manual,
        "winget は終わったが版が変わらない (使われているファイルがあると、installer は何も変えずに終わることがある)",
        "[段 3: 人] Git・gh を使っているもの (Git Bash・エディタ・git の画面・裏で git や gh を打つ道具) を閉じてから dotfiles apply --steps bootstrap を流し直す",
    ),
    (
        "を上げられなかった",
        Kind::Failed,
        "上げられなかった (上の winget の出力を見る)",
        "直してから dotfiles apply --steps bootstrap を流し直す (手で上げるなら win/README.md の「版のずれを手で揃える」)",
    ),
    (
        "は Windows を再起動すると揃う",
        Kind::Manual,
        "入れ替えが Windows の再起動を待っている (再起動するまで、一部のファイルが古いまま)",
        "[段 3: 人] Windows を再起動する (使われていたファイルの入れ替えが再起動を待っている)",
    ),
];
/// SSH の会話の中 (`Ctx::in_ssh`) で、上げないときの ※ (Win32-OpenSSH の会話はセッション 0 で、UAC の確認を出せない)
const SSH_FIX: &str = "[段 1: コマンド] デスクトップの PowerShell で dotfiles apply --steps bootstrap を流す (道具ごとに UAC の確認が出る)";
/// 時間切れのときの ※ (期限の内に押した昇格した winget は止まらずに続く)
const UPGRADE_TIMEOUT_NOTE: &str = "時間切れで止めたのは runner の起こした PowerShell (と、その昇格していない子) だけで、UAC の確認を -Upgrade を始めてから 15 分のうちに押していれば、昇格した winget が裏で続いていることがある (15 分を過ぎてから押しても winget は打たない)。少し待ってから dotfiles check --steps bootstrap で確かめる";

pub struct Bootstrap;

impl Step for Bootstrap {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "bootstrap",
            order: 5,
            title: "bootstrap の道具と clone を確かめ、固定した版より古い Git for Windows・GitHub CLI を上げる (Install-Bootstrap.ps1 -Check と -Upgrade。pjpPrivateRepos のホストは -Private、windowsGh のみは -Gh も。ほかを揃えるのは人)",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let script = ctx.repo_path(SCRIPT);
        if !script.is_file() {
            return vec![Outcome::new(
                Kind::Failed,
                format!("{SCRIPT} が clone に無い"),
            )];
        }
        // pollenjp の private な repo を使うホストは -Private、gh のログインだけを使うホストは -Gh、ほかは既定の形を確かめる (-Upgrade にも同じものを
        // 付ける。gh を上げるのは -Gh・-Private の形だけ)
        let flag = if ctx.host.tool(PJP_PRIVATE_REPOS) {
            " -Private"
        } else if ctx.host.tool(WINDOWS_GH) {
            " -Gh"
        } else {
            ""
        };
        let script = script.to_string_lossy().into_owned();
        let rerun = format!(
            "揃えるには、普通の (管理者でない) PowerShell で: powershell -NoProfile -ExecutionPolicy Bypass -File '{}'{flag}",
            super::ps1::ps_quote(&script)
        );
        let Some(shell) = find_powershell(ctx) else {
            return vec![Outcome::new(
                Kind::Failed,
                "PowerShell が見つからない (pwsh・powershell)",
            )];
        };
        let mut spec = powershell_command(
            shell.clone(),
            &script,
            &format!(" -Check{flag}"),
            Duration::from_secs(CHECK_SECS),
        );
        if !mode.writes()
            && let Some(path) = ctx.sys.cache().and_then(|c| c.winget_cache_path(ctx.sys))
        {
            spec = spec.env(WINGET_CACHE_ENV, path.as_os_str());
        }
        let r = run_streaming(ctx, &spec);
        let header = r.output.iter().any(|l| l.contains(HEADER));
        let has = |m: &str| r.output.iter().any(|l| l.contains(m));
        match (&r.exit, header) {
            (Exit::Code(0), _) if has(BEHIND_MARK) => {
                vec![Outcome::new(Kind::Info, BEHIND_TEXT)]
            }
            (Exit::Code(0), _) => vec![Outcome::new(Kind::Ok, "揃っている")],
            (Exit::Code(code @ (1 | 3)), true) => {
                let tools = upgrade_tools(&r.output);
                let upgrade = has(UPGRADE_MARK) && !tools.is_empty();
                // 人が直す差 (入っていないものだけの 3 も)。上げる行だけなら出さない
                let others = *code == 3 || !upgrade || OTHER_MARKS.iter().any(|m| has(m));
                let behind = has(BEHIND_MARK);
                let mut out = Vec::new();
                if upgrade {
                    out.extend(upgrade_outcomes(
                        ctx,
                        mode,
                        shell,
                        &script,
                        flag,
                        &tools.join("・"),
                    ));
                }
                if others {
                    let mut outcome = Outcome::new(
                        Kind::Manual,
                        "bootstrap の差がある → Install-Bootstrap.ps1 を引数なしで流す (runner は流さない)",
                    )
                    .note(rerun);
                    let unreadable = unreadable_upgrade_tools(&r.output);
                    if !unreadable.is_empty() {
                        outcome = outcome.note(format!(
                            "{UNREADABLE_UPGRADE_VERSION_NOTE}{}",
                            unreadable.join("・")
                        ));
                    }
                    out.push(outcome);
                } else if behind {
                    out.push(Outcome::new(Kind::Info, BEHIND_TEXT));
                }
                out
            }
            (Exit::TimedOut, _) => vec![Outcome::new(
                Kind::Failed,
                format!("Install-Bootstrap.ps1 -Check が {CHECK_SECS} 秒たっても終わらなかった"),
            )],
            (exit, _) => vec![Outcome::new(
                Kind::Failed,
                format!("Install-Bootstrap.ps1 -Check で確かめられなかった ({exit:?})"),
            )],
        }
    }

    fn winget_needs(&self) -> WingetNeeds {
        WingetNeeds {
            pins: true,
            ..WingetNeeds::default()
        }
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        // 継続的な Manual (固定版より新しい Git/gh・Smart App Control 評価モード・pwsh が PATH に無い・
        // clone の origin/autocrlf 等) は Apply でも書き込まないため Skip とし、下流手順への直列連鎖を防ぐ。
        // ただし Phase 1 で -Upgrade 対象 (Git/gh) の版が読めず -Upgrade 判定ができなかった Manual だけは
        // 一時失敗の恐れがあるため Phase 2 で再確認する。
        let has_unreadable_upgrade = check_outcomes.iter().any(|o| {
            o.kind == Kind::Manual
                && o.notes
                    .iter()
                    .any(|n| n.starts_with(UNREADABLE_UPGRADE_VERSION_NOTE))
        });
        if has_unreadable_upgrade {
            ApplyDecision::Run
        } else {
            super::skip_if_no_action(check_outcomes)
        }
    }

    /// 書くのは -Check が -Upgrade で上げると出したとき (`upgrade_outcomes` の apply) だけで、そのときの行は「上げた」や上げなかったわけに
    /// 変わる。版が読めずに Phase 2 で流した (`apply_decision` の Run) が、同じ行のままなら何も上げていない (下流の手順に確かめ直させない)。
    /// 上げなかったわけの行でも変えたとみる (-Upgrade は道具の 1 つでも上げなければ 1 で終わり、ほかの道具を上げた行は締めの表に出ない)
    fn apply_changed(&self, checked: &[Outcome], applied: &[Outcome]) -> bool {
        changed_unless_same(checked, applied)
    }
}

/// `-Check` の状態の表のうち、`-Upgrade` で上げる行 (`UPGRADE_ROW_MARK`) の道具の題 (行の頭「⚠ <題> : 」の題)。並びは表の順
fn upgrade_tools(lines: &[String]) -> Vec<String> {
    titles(lines, |l| l.contains(UPGRADE_ROW_MARK))
}

/// `-Check` の状態の表のうち、`-Upgrade` 対象道具 (Git for Windows・GitHub CLI) の版が読めなかった行の題。並びは表の順
fn unreadable_upgrade_tools(lines: &[String]) -> Vec<String> {
    titles(lines, |l| l.contains(UNREADABLE_VERSION_MARK))
        .into_iter()
        .filter(|t| UPGRADE_TOOL_TITLES.contains(&t.as_str()))
        .collect()
}

/// `-Upgrade` の道具ごとの結果の行のうち、上げた行 (`UPGRADED_MARK` で終わる) の道具の題。並びは出力の順
fn upgraded_tools(lines: &[String]) -> Vec<String> {
    titles(lines, |l| l.trim_end().ends_with(UPGRADED_MARK))
}

/// `keep` に当たる行の、頭の「⚠ <題> : 」か「  <題> : 」の題
fn titles(lines: &[String], keep: impl Fn(&str) -> bool) -> Vec<String> {
    lines
        .iter()
        .filter(|l| keep(l))
        .filter_map(|l| {
            let t = l.trim_start();
            let t = t.strip_prefix("⚠ ").unwrap_or(t);
            t.split_once(" : ")
                .map(|(title, _)| title.trim().to_string())
        })
        .filter(|t| !t.is_empty())
        .collect()
}

/// 固定した版より古い Git・gh (`tools`) を上げる行。check と dry-run は上げると出すだけ、apply は `-Upgrade` を流す。SSH の会話では上げない
fn upgrade_outcomes(
    ctx: &mut Ctx,
    mode: Mode,
    shell: PathBuf,
    script: &str,
    flag: &str,
    tools: &str,
) -> Vec<Outcome> {
    let shown = format!("Install-Bootstrap.ps1 -Upgrade{flag}");
    if ctx.in_ssh() {
        return vec![
            Outcome::new(
                Kind::Manual,
                format!("固定した版より古い {tools} → SSH の会話では UAC の確認を出せないので、runner は上げない"),
            )
            .note(SSH_FIX),
        ];
    }
    let pending = Outcome::new(
        Kind::Fix,
        format!(
            "固定した版より古い {tools} → apply で上げる ({shown}。道具ごとに UAC の確認が出る)"
        ),
    );
    match mode {
        Mode::Check => vec![pending],
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] {shown} を流す (上げる)"));
            vec![pending]
        }
        Mode::Apply { .. } => {
            ctx.say(format!(
                "{tools} が固定した版より古いので、上げます ({shown}。{UPGRADE_SECS} 秒まで待ちます)。"
            ));
            ctx.say(
                "Windows のデスクトップに UAC の確認が出ます (道具ごとに 1 回)。出たら「はい」を押してください。",
            );
            let spec = powershell_command(
                shell,
                script,
                &format!(" -Upgrade{flag}"),
                Duration::from_secs(UPGRADE_SECS),
            );
            let r = run_streaming(ctx, &spec);
            upgraded(ctx, &r, tools)
        }
    }
}

/// `-Upgrade` の終了コードと締めの行から、締めの表の行を決める
fn upgraded(ctx: &mut Ctx, r: &RunResult, tools: &str) -> Vec<Outcome> {
    let has = |m: &str| r.output.iter().any(|l| l.contains(m));
    match &r.exit {
        Exit::TimedOut => vec![
            Outcome::new(
                Kind::Failed,
                format!("上げられなかった ({UPGRADE_SECS} 秒待っても終わらない)"),
            )
            .note(UAC_LEFT)
            .note(UPGRADE_TIMEOUT_NOTE),
        ],
        Exit::Code(0) if has(NOTHING_MARK) => {
            vec![Outcome::new(Kind::Ok, "揃っている (上げるものは無かった)")]
        }
        Exit::Code(0) => {
            // 上げた道具は -Upgrade の結果の行から拾う (-Check の後に、ほかで上がったものを数えない)。拾えなければ -Check の題
            let done = upgraded_tools(&r.output);
            let done = if done.is_empty() {
                tools.to_string()
            } else {
                done.join("・")
            };
            ctx.say(format!("Windows の {done} を固定した版に上げました。"));
            vec![Outcome::new(Kind::Ok, format!("上げた ({done})"))]
        }
        Exit::Code(1) => {
            let found: Vec<Outcome> = UPGRADE_FIXES
                .iter()
                .filter(|(mark, ..)| has(mark))
                .map(|(_, kind, text, note)| Outcome::new(*kind, *text).note(*note))
                .collect();
            if found.is_empty() {
                vec![Outcome::new(
                    Kind::Failed,
                    "上げられなかった (終了コード 1。上の出力を見る)",
                )]
            } else {
                found
            }
        }
        exit => vec![Outcome::new(
            Kind::Failed,
            format!("Install-Bootstrap.ps1 -Upgrade で上げられなかった ({exit:?}。上の出力を見る)"),
        )],
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - -Check を打ち、0 は揃っている、1・3 は人が bootstrap を流す差、見出しが無い・2 は確かめられなかった
    //! - 0 でも、dotfiles の clone が origin の既定の branch より古いという行があれば、--self-update で進めるよう · で知らせる
    //! - どのホストでも on (ホストの値が無いときも)。pjpPrivateRepos のホスト (all の既定と、[tools] に書いた minimum) は -Check -Private を打ち、
    //!   ※ の流し直しのコマンドにも -Private を付ける。windowsGh のみ true のホストは -Check -Gh と -Gh。ほかは -Check だけ
    //! - -Check が古い Git・gh を -Upgrade で上げると出したら (締めの行と、上げる道具の行): check と dry-run は上げると出すだけ (-Check だけを打つ)、
    //!   apply は UAC の確認を先に知らせて -Upgrade (-Check と同じ -Private・-Gh) を打つ。ほかの差もあれば、人が bootstrap を流す行も出す。上げる行だけで
    //!   clone が古ければ · も出す。SSH の会話では上げない
    //! - -Upgrade の結果: 0 は上げた (上げるものが無かったなら揃っている)、1 は締めの行の印ごとの行 (印が無ければ落ちた)、時間切れは UAC の確認が
    //!   残っている見込みと、昇格した winget が裏で続く見込みを添える
    //! - runner が読む字 (見出し・古い clone の印・上げる行と締めの行の印・版が読めない印・-Upgrade の締めの行の印) は、Install-Bootstrap.ps1 のコメントでない行にある
    //! - 2 フェーズ apply の判定 (`apply_decision`): 継続的な Manual (固定版より新しい Git/gh・SAC 評価モード・pwsh が PATH に無い・clone の origin/autocrlf 等) は Skip とし、`-Upgrade` 対象 (Git/gh) の版が読めない Manual だけは Phase 2 で再確認 (`Run`) する

    use super::*;
    use crate::host::{Groups, HostValues, parse};
    use crate::manifest::Roots;
    use crate::process::CommandSpec;
    use crate::testutil::{FakeSys, TempDir, ps1_code};
    use std::path::Path;

    fn run(code: i32, lines: &[&str], mode: Mode) -> (Vec<Outcome>, Vec<String>) {
        run_on(
            HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            code,
            lines,
            mode,
        )
    }

    fn run_on(
        host: HostValues,
        code: i32,
        lines: &[&str],
        mode: Mode,
    ) -> (Vec<Outcome>, Vec<String>) {
        let t = TempDir::new("bootstrap");
        t.write(SCRIPT, "# ps1\n");
        let lines: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
        let sys = FakeSys::new(move |_| RunResult {
            exit: Exit::Code(code),
            output: lines.clone(),
        })
        .with_program("pwsh", "pwsh");
        let mut out = Vec::new();
        let o = {
            let mut ctx = Ctx {
                repo: t.path().to_path_buf(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: t.path().join("s"),
                host,
                sys: &sys,
                out: &mut out,
            };
            Bootstrap.run(&mut ctx, mode)
        };
        (o, sys.call_args())
    }

    #[test]
    fn only_checks() {
        let (o, calls) = run(
            0,
            &["  Git for Windows : 2.56.0.4"],
            Mode::Apply { force: false },
        );
        assert_eq!(o[0].kind, Kind::Ok);
        assert_eq!(calls.len(), 1);
        assert!(calls[0].contains("Install-Bootstrap.ps1' -Check;"));
    }

    /// dotfiles の clone が origin の既定の branch より古ければ、0 でも · で知らせる (終了コードに数えない)
    #[test]
    fn a_behind_clone_is_noted_without_failing() {
        let (o, _) = run(
            0,
            &[
                "  Git for Windows : 2.56.0.4",
                "⚠ dotfiles : C:\\Users\\u\\ghq\\github.com\\pollenjp\\dotfiles (origin の既定の branch より古い clone)",
            ],
            Mode::Check,
        );
        assert_eq!(o, vec![Outcome::new(Kind::Info, BEHIND_TEXT)]);
    }

    #[test]
    fn differences_are_manual() {
        for code in [1, 3] {
            let (o, _) = run(
                code,
                &["⚠ Git for Windows : 入っていない → 2.56.0.4 を入れる"],
                Mode::Check,
            );
            assert_eq!(o[0].kind, Kind::Manual);
            assert!(o[0].notes[0].contains("Install-Bootstrap.ps1"));
        }
    }

    #[test]
    fn failures() {
        let (o, _) = run(1, &["何か"], Mode::Check);
        assert_eq!(o[0].kind, Kind::Failed);
        let (o, _) = run(2, &["  Git for Windows : x"], Mode::Check);
        assert_eq!(o[0].kind, Kind::Failed);
    }

    /// どのホストでも on。pjpPrivateRepos のホストは -Check -Private、windowsGh のみのホストは -Check -Gh、ほかは -Check だけを打ち、
    /// 流し直しのコマンドにも同じ switch を付ける
    #[test]
    fn always_on_and_passes_flag_for_pjp_private_repos_and_windows_gh() {
        let g = Groups::embedded().unwrap();
        let host = |toml: &str| parse(toml, Path::new("h"), g.clone()).unwrap();
        assert_eq!(Bootstrap.info().gate, Gate::Always);
        for toml in ["", "group = \"minimum\"", "group = \"all\""] {
            assert_eq!(
                Bootstrap.info().gate.off_reason(&host(toml)),
                None,
                "{toml}"
            );
        }
        let missing = HostValues::missing(Path::new("h.toml"), g.clone());
        assert_eq!(Bootstrap.info().gate.off_reason(&missing), None);
        let gap = ["⚠ Git for Windows : 入っていない → 2.56.0.4 を入れる"];
        // pjpPrivateRepos のホスト (all の既定・[tools] に書いた minimum) は -Private の形を確かめる
        for toml in [
            "group = \"all\"",
            "[tools]\npjpPrivateRepos = true\nwindowsGh = true",
        ] {
            let (o, calls) = run_on(host(toml), 3, &gap, Mode::Check);
            assert_eq!(calls.len(), 1);
            assert!(
                calls[0].contains("Install-Bootstrap.ps1' -Check -Private;"),
                "{toml}: {}",
                calls[0]
            );
            assert!(
                o[0].notes[0].ends_with("Install-Bootstrap.ps1' -Private"),
                "{:?}",
                o[0].notes
            );
        }
        // windowsGh のみ true のホストは -Gh の形を確かめる
        let (o, calls) = run_on(host("[tools]\nwindowsGh = true"), 3, &gap, Mode::Check);
        assert_eq!(calls.len(), 1);
        assert!(
            calls[0].contains("Install-Bootstrap.ps1' -Check -Gh;"),
            "{}",
            calls[0]
        );
        assert!(
            o[0].notes[0].ends_with("Install-Bootstrap.ps1' -Gh"),
            "{:?}",
            o[0].notes
        );
        // ほか (道具を足していない minimum・ホストの値が無い) は gh を使わない既定の形
        for h in [host("group = \"minimum\""), missing] {
            let (o, calls) = run_on(h, 3, &gap, Mode::Check);
            assert!(
                calls[0].contains("Install-Bootstrap.ps1' -Check;"),
                "{}",
                calls[0]
            );
            assert!(
                o[0].notes[0].ends_with("Install-Bootstrap.ps1'"),
                "{:?}",
                o[0].notes
            );
        }
    }

    /// -Check の出力: 入っている Git と gh が固定した版より古い (Install-Bootstrap.ps1 の Get-BootstrapRows・Format-BootstrapVerdict の字)
    const OLD_TOOLS: [&str; 5] = [
        "⚠ Git for Windows : 2.56.1 (固定した版は 2.56.1.2) → 上げる (-Upgrade。dotfiles apply の手順 bootstrap が流す)",
        "⚠ GitHub CLI : 2.105.0 (固定した版は 2.106.1) → 上げる (-Upgrade。dotfiles apply の手順 bootstrap が流す)",
        "  PowerShell 7 : 7.6.10 (MSIX)",
        "※ Git for Windows を固定した版に上げるのは -Upgrade (dotfiles apply の手順 bootstrap が流す。UAC の確認が出る。Git for Windows を使っているプロセスがあれば上げない)。手で上げるなら winget upgrade --id Git.Git --exact --version 2.56.1.2 --include-pinned",
        "⚠️ 固定した版より古いものがある → -Upgrade で上げる (dotfiles apply の手順 bootstrap が流す。UAC の確認が出る) ⚠️",
    ];
    /// 足りないもの (pin) の締めの行 (人が引数なしの bootstrap を流す差)
    const FIX_VERDICT: &str = "⚠️ 足りないもの・ずれているものがある → 引数なしで流すと直す ⚠️";
    const PRIVATE: &str = "[tools]\npjpPrivateRepos = true\nwindowsGh = true";

    /// -Check に `check` (終了コードと行)、-Upgrade に `upgrade` (結果と行) を返す偽物で流す。`ssh` は SSH の会話の中 (SSH_CONNECTION がある) か
    fn run_upgrade(
        host_text: &str,
        ssh: bool,
        check: (i32, Vec<String>),
        upgrade: (Exit, Vec<String>),
        mode: Mode,
    ) -> (Vec<Outcome>, Vec<CommandSpec>, String) {
        let t = TempDir::new("bootstrap-upgrade");
        t.write(SCRIPT, "# ps1\n");
        let mut sys = FakeSys::new(move |spec| {
            if spec.args_lossy().join(" ").contains(" -Upgrade") {
                RunResult {
                    exit: upgrade.0.clone(),
                    output: upgrade.1.clone(),
                }
            } else {
                RunResult {
                    exit: Exit::Code(check.0),
                    output: check.1.clone(),
                }
            }
        })
        .with_program("pwsh", "pwsh");
        if ssh {
            sys = sys.with_env("SSH_CONNECTION", "100.64.0.2 50000 100.64.0.1 22");
        }
        let host = parse(host_text, Path::new("h"), Groups::embedded().unwrap()).unwrap();
        let mut out = Vec::new();
        let o = {
            let mut ctx = Ctx {
                repo: t.path().to_path_buf(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: t.path().join("s"),
                host,
                sys: &sys,
                out: &mut out,
            };
            Bootstrap.run(&mut ctx, mode)
        };
        let calls = sys.calls();
        (o, calls, String::from_utf8(out).unwrap())
    }

    fn lines(extra: &[&str]) -> Vec<String> {
        OLD_TOOLS
            .iter()
            .chain(extra.iter())
            .map(|s| s.to_string())
            .collect()
    }

    fn joined(c: &CommandSpec) -> String {
        c.args_lossy().join(" ")
    }

    /// 古い Git・gh は、check と dry-run では上げると出すだけ (-Check だけを打つ)、apply では UAC の確認を先に知らせて -Upgrade を打つ
    #[test]
    fn old_git_and_gh_are_upgraded_on_apply() {
        let ok = (
            Exit::Code(0),
            vec![
                "  Git for Windows : 2.56.1 → 2.56.1.2 (上げた)".to_string(),
                "  GitHub CLI : 2.105.0 → 2.106.1 (上げた)".to_string(),
            ],
        );
        let pending = "固定した版より古い Git for Windows・GitHub CLI → apply で上げる (Install-Bootstrap.ps1 -Upgrade -Private。道具ごとに UAC の確認が出る)";
        let (o, calls, _) = run_upgrade(PRIVATE, false, (1, lines(&[])), ok.clone(), Mode::Check);
        assert_eq!(o, vec![Outcome::new(Kind::Fix, pending)]);
        assert_eq!(calls.len(), 1);
        let (o, calls, said) = run_upgrade(
            PRIVATE,
            false,
            (1, lines(&[])),
            ok.clone(),
            Mode::DryRun { force: false },
        );
        assert_eq!(o, vec![Outcome::new(Kind::Fix, pending)]);
        assert_eq!(calls.len(), 1);
        assert!(
            said.contains("[dry-run] Install-Bootstrap.ps1 -Upgrade -Private を流す (上げる)"),
            "{said}"
        );
        let (o, calls, said) = run_upgrade(
            PRIVATE,
            false,
            (1, lines(&[])),
            ok,
            Mode::Apply { force: false },
        );
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Ok,
                "上げた (Git for Windows・GitHub CLI)"
            )]
        );
        assert_eq!(calls.len(), 2);
        assert!(joined(&calls[0]).contains("Install-Bootstrap.ps1' -Check -Private;"));
        assert!(
            joined(&calls[1]).contains("Install-Bootstrap.ps1' -Upgrade -Private;"),
            "{}",
            joined(&calls[1])
        );
        assert_eq!(calls[1].timeout, Some(Duration::from_secs(UPGRADE_SECS)));
        // UAC の確認を先に知らせる (-Upgrade の出力より前)
        let notice = said
            .find("Windows のデスクトップに UAC の確認が出ます (道具ごとに 1 回)")
            .expect(&said);
        assert!(notice < said.find("(上げた)").unwrap(), "{said}");
        assert!(
            said.contains("Windows の Git for Windows・GitHub CLI を固定した版に上げました。"),
            "{said}"
        );
    }

    /// -Upgrade に付けるものは -Check と同じ (gh を上げるのは -Gh・-Private の形だけ。既定の形は Git だけ)
    #[test]
    fn upgrade_follows_the_host_form() {
        for (host, flag) in [
            ("[tools]\nwindowsGh = true", " -Gh"),
            ("group = \"minimum\"", ""),
            ("group = \"all\"", " -Private"),
        ] {
            let (_, calls, _) = run_upgrade(
                host,
                false,
                (1, lines(&[])),
                (Exit::Code(0), vec![]),
                Mode::Apply { force: false },
            );
            assert!(
                joined(&calls[1]).contains(&format!("Install-Bootstrap.ps1' -Upgrade{flag};")),
                "{host}: {}",
                joined(&calls[1])
            );
        }
    }

    /// 上げる行のほかに人の直す差もあれば、上げた行と、人が bootstrap を流す行を両方出す。上げる行だけで clone が古ければ · も出す
    #[test]
    fn upgrade_with_other_differences_and_behind_clone() {
        let (o, _, _) = run_upgrade(
            PRIVATE,
            false,
            (1, lines(&[FIX_VERDICT])),
            (Exit::Code(0), vec![]),
            Mode::Apply { force: false },
        );
        assert_eq!(
            o.iter().map(|x| x.kind).collect::<Vec<_>>(),
            vec![Kind::Ok, Kind::Manual]
        );
        assert!(o[1].text.contains("bootstrap の差がある"), "{:?}", o[1]);
        let (o, _, _) = run_upgrade(
            PRIVATE,
            false,
            (1, lines(&[FIX_VERDICT])),
            (Exit::Code(0), vec![]),
            Mode::Check,
        );
        assert_eq!(
            o.iter().map(|x| x.kind).collect::<Vec<_>>(),
            vec![Kind::Fix, Kind::Manual]
        );
        let behind = "⚠ dotfiles : C:\\Users\\u\\ghq\\github.com\\pollenjp\\dotfiles (origin の既定の branch より古い clone)";
        let (o, _, _) = run_upgrade(
            PRIVATE,
            false,
            (1, lines(&[behind])),
            (Exit::Code(0), vec![]),
            Mode::Apply { force: false },
        );
        assert_eq!(
            o,
            vec![
                Outcome::new(Kind::Ok, "上げた (Git for Windows・GitHub CLI)"),
                Outcome::new(Kind::Info, BEHIND_TEXT),
            ]
        );
        // 締めの行が上げる印でも、上げる道具の行が読めなければ、人が bootstrap を流す差として出す (上げない)
        let (o, calls, _) = run_upgrade(
            PRIVATE,
            false,
            (
                1,
                vec![
                    "  Git for Windows : 2.56.1.2".to_string(),
                    OLD_TOOLS[4].to_string(),
                ],
            ),
            (Exit::Code(0), vec![]),
            Mode::Apply { force: false },
        );
        assert_eq!(calls.len(), 1);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Manual);
    }

    /// SSH の会話では UAC の確認を出せないので、apply でも -Upgrade を打たず、デスクトップで流すよう知らせる
    #[test]
    fn ssh_session_does_not_upgrade() {
        for mode in [Mode::Check, Mode::Apply { force: false }] {
            let (o, calls, _) = run_upgrade(
                PRIVATE,
                true,
                (1, lines(&[])),
                (Exit::Code(0), vec![]),
                mode,
            );
            assert_eq!(calls.len(), 1, "{mode:?}");
            assert_eq!(
                o,
                vec![
                    Outcome::new(
                        Kind::Manual,
                        "固定した版より古い Git for Windows・GitHub CLI → SSH の会話では UAC の確認を出せないので、runner は上げない"
                    )
                    .note(SSH_FIX)
                ],
                "{mode:?}"
            );
        }
    }

    /// -Upgrade の結果: 1 は締めの行の印ごとの行 (当たったものを全部)、印が無ければ落ちた。ほかの終了コード・時間切れは落ちた。上げるものが
    /// 無ければ揃っている
    #[test]
    fn upgrade_results() {
        let apply = |exit: Exit, out: &[&str]| {
            run_upgrade(
                PRIVATE,
                false,
                (1, lines(&[])),
                (exit, out.iter().map(|s| s.to_string()).collect()),
                Mode::Apply { force: false },
            )
            .0
        };
        for (mark, kind, text, note) in UPGRADE_FIXES {
            let line = format!("⚠️ X {mark} ⚠️");
            let o = apply(Exit::Code(1), &[line.as_str()]);
            assert_eq!(o, vec![Outcome::new(*kind, *text).note(*note)], "{mark}");
        }
        // 2 つの印 (使っているプロセス・再起動) は 2 行
        let o = apply(
            Exit::Code(1),
            &[
                "⚠️ Git for Windows を使っているプロセスがあるので上げなかった → ※ の手順で閉じてから流し直す ⚠️",
                "⚠️ GitHub CLI は Windows を再起動すると揃う (使われていたファイルの入れ替えが再起動を待っている) ⚠️",
            ],
        );
        assert_eq!(
            o.iter().map(|x| x.kind).collect::<Vec<_>>(),
            vec![Kind::Manual, Kind::Manual]
        );
        let o = apply(Exit::Code(1), &["何か"]);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Failed,
                "上げられなかった (終了コード 1。上の出力を見る)"
            )]
        );
        let o = apply(Exit::Code(2), &["エラーで止まった: x"]);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(o[0].text.contains("Code(2)"), "{:?}", o[0]);
        let o = apply(Exit::TimedOut, &[]);
        assert_eq!(o[0].kind, Kind::Failed);
        assert_eq!(o[0].notes, vec![UAC_LEFT, UPGRADE_TIMEOUT_NOTE]);
        let o = apply(
            Exit::Code(0),
            &["上げるものは無い (固定した版より古い Git for Windows・GitHub CLI は無い)"],
        );
        assert_eq!(
            o,
            vec![Outcome::new(Kind::Ok, "揃っている (上げるものは無かった)")]
        );
    }

    /// 上げる道具の題は、上げる行の頭「⚠ <題> : 」から表の順に拾う。上げた道具の題は、-Upgrade の結果の行のうち「(上げた)」で終わる行から拾う
    #[test]
    fn upgrade_tools_reads_titles() {
        assert_eq!(
            upgrade_tools(&lines(&[])),
            vec!["Git for Windows".to_string(), "GitHub CLI".to_string()]
        );
        assert!(upgrade_tools(&["  Git for Windows : 2.56.1.2".to_string()]).is_empty());
        let out: Vec<String> = [
            "Git for Windows : 2.56.1 → 2.56.1.2 に上げる",
            "  Git for Windows : 2.56.1 → 2.56.1.2 (上げた)",
            "⚠ GitHub CLI : 2.105.0 のまま (使っているプロセスがあるので上げない)",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(upgraded_tools(&out), vec!["Git for Windows".to_string()]);
    }

    /// 上げたと言うのは -Upgrade の結果の行で上げた道具だけ (-Check の後に、ほかで上がった道具は数えない)。結果の行が無ければ -Check の題
    #[test]
    fn ok_names_only_what_was_upgraded() {
        let (o, _, said) = run_upgrade(
            PRIVATE,
            false,
            (1, lines(&[])),
            (
                Exit::Code(0),
                vec![
                    "  Git for Windows : 2.56.1 → 2.56.1.2 (上げた)".to_string(),
                    "  GitHub CLI : 2.106.1 (固定した版と同じ)".to_string(),
                ],
            ),
            Mode::Apply { force: false },
        );
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "上げた (Git for Windows)")]);
        assert!(
            said.contains("Windows の Git for Windows を固定した版に上げました。"),
            "{said}"
        );
    }

    /// runner が `-Upgrade` を待つ長さは、ps1 の UAC の確認の期限 (`$script:UpgradeUacSeconds`) に、期限の間際に押した installer を落として
    /// 入れる間 (10 分) を足した長さより短くない (短いと、待つのをやめた後に installer が裏で走り、後の手順の git と重なりうる)
    #[test]
    fn upgrade_wait_outlasts_the_uac_deadline() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let text = ps1_code(&std::fs::read_to_string(repo.join(SCRIPT)).unwrap());
        let deadline: u64 = text
            .lines()
            .find_map(|l| {
                l.trim()
                    .strip_prefix("$script:UpgradeUacSeconds = ")
                    .and_then(|v| v.trim().parse().ok())
            })
            .expect("Install-Bootstrap.ps1 に $script:UpgradeUacSeconds = <秒> の行が無い");
        assert!(
            UPGRADE_SECS >= deadline + 600,
            "UPGRADE_SECS ({UPGRADE_SECS}) < 期限 ({deadline}) + 600"
        );
    }

    /// 2 フェーズ apply の `apply_decision`: 継続的な Manual (固定版より新しい Git/gh・SAC 評価モード・
    /// pwsh が PATH に無い・pwsh や rustup の版未取得・clone の origin/autocrlf 等) は Skip にし、
    /// `-Upgrade` 対象 (Git for Windows・GitHub CLI) の版が読めなかった Manual だけ Run にする
    #[test]
    fn apply_decision_skips_persistent_manual_but_runs_unreadable_upgrade_version() {
        let host = HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap());
        let check_and_decide = |code: i32, lines: &[&str]| {
            let (outcomes, _) = run_on(host.clone(), code, lines, Mode::Check);
            let t = TempDir::new("bootstrap-decision");
            let sys = FakeSys::new(|_| unreachable!());
            let mut out = Vec::new();
            let ctx = Ctx {
                repo: t.path().to_path_buf(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: t.path().join("s"),
                host: host.clone(),
                sys: &sys,
                out: &mut out,
            };
            let decision = Bootstrap.apply_decision(&ctx, false, &outcomes);
            (outcomes, decision)
        };

        // 継続的な Manual はいずれも Skip (Phase 2 の不要な再実行と下流手順への直列連鎖を防ぐ)
        let persistent_cases: &[(&str, i32, &[&str])] = &[
            (
                "Git が固定版より新しい",
                1,
                &[
                    "  Smart App Control : オフ",
                    "⚠ Git for Windows : 2.57.0 (固定した版は 2.56.1.2)",
                    "⚠️ bootstrap では直らない差がある → ※ の手順で直す ⚠️",
                ],
            ),
            (
                "Smart App Control が評価モード",
                1,
                &[
                    "⚠ Smart App Control : 評価モード → オフにする (今は止めないが、いつオンに変わるか分からない)",
                    "  Git for Windows : 2.56.1.2",
                    "⚠️ bootstrap では直らない差がある → ※ の手順で直す ⚠️",
                ],
            ),
            (
                "pwsh が PATH に無い",
                1,
                &[
                    "  Git for Windows : 2.56.1.2",
                    "⚠ PowerShell 7 : 7.6.10 (MSI) → PATH に無い",
                    "⚠️ bootstrap では直らない差がある → ※ の手順で直す ⚠️",
                ],
            ),
            (
                "pwsh の版が読めない (-Upgrade 対象外)",
                1,
                &[
                    "  Git for Windows : 2.56.1.2",
                    "⚠ PowerShell 7 : 入っているが版が読めない (MSI)",
                    "⚠️ bootstrap では直らない差がある → ※ の手順で直す ⚠️",
                ],
            ),
            (
                "clone の origin 違い",
                1,
                &[
                    "  Git for Windows : 2.56.1.2",
                    "⚠ dotfiles : origin が https://example.com/other.git (https://github.com/pollenjp/dotfiles.git ではない)",
                    "⚠️ bootstrap では直らない差がある → ※ の手順で直す ⚠️",
                ],
            ),
            (
                "未導入ツールのみの終了コード 3",
                3,
                &[
                    "⚠ Git for Windows : 入っていない → 2.56.1.2 を入れる",
                    "⚠️ 入っていない・無いものがある → 引数なしで流すと揃える ⚠️",
                ],
            ),
        ];
        for (label, code, lines) in persistent_cases {
            let (outcomes, decision) = check_and_decide(*code, lines);
            assert_eq!(outcomes.len(), 1, "{label}: {outcomes:?}");
            assert_eq!(outcomes[0].kind, Kind::Manual, "{label}");
            assert_eq!(
                decision,
                ApplyDecision::Skip,
                "{label}: 継続的 Manual は Skip であるべき ({outcomes:?})"
            );
        }

        // -Upgrade 対象 (Git for Windows・GitHub CLI) の版が読めなかった Manual は Run
        for (tool, lines) in [
            (
                "Git for Windows",
                &[
                    "⚠ Git for Windows : 入っているが版が読めない (固定した版は 2.56.1.2)",
                    "⚠️ bootstrap では直らない差がある → ※ の手順で直す ⚠️",
                ][..],
            ),
            (
                "GitHub CLI",
                &[
                    "  Git for Windows : 2.56.1.2",
                    "⚠ GitHub CLI : 入っているが版が読めない (固定した版は 2.106.1)",
                    "⚠️ bootstrap では直らない差がある → ※ の手順で直す ⚠️",
                ][..],
            ),
        ] {
            let (outcomes, decision) = check_and_decide(1, lines);
            assert_eq!(outcomes.len(), 1, "{tool}: {outcomes:?}");
            assert_eq!(outcomes[0].kind, Kind::Manual, "{tool}");
            assert!(
                outcomes[0]
                    .notes
                    .iter()
                    .any(|n| n.starts_with(UNREADABLE_UPGRADE_VERSION_NOTE) && n.contains(tool)),
                "{tool}: 版未取得の注記が無い ({outcomes:?})"
            );
            assert_eq!(
                decision,
                ApplyDecision::Run,
                "{tool}: 版未取得 Manual は Phase 2 で再確認すべき"
            );
        }
    }

    /// runner が読む字は、Install-Bootstrap.ps1 のコメントでない行にある (字を変えたら両方を直す)。見出し (「<題> : 」) と古い clone の印
    /// (「(<文>)」) は ps1 が組むので、組む元の字を見る
    #[test]
    fn script_carries_the_phrases_the_runner_reads() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let text = ps1_code(&std::fs::read_to_string(repo.join(SCRIPT)).unwrap());
        let title = HEADER.strip_suffix(" : ").unwrap();
        let behind = BEHIND_MARK
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap();
        let title_field = format!("Title = '{title}'");
        let upgrade_title_fields: Vec<String> = UPGRADE_TOOL_TITLES
            .iter()
            .map(|t| format!("Title = '{t}'"))
            .collect();
        let mut phrases = vec![
            title_field.as_str(),
            "$($r.Label) : $($r.Text)",
            behind,
            "$($r.Directory) ($(Format-CloneStaleness -Stale $stale))",
            UPGRADE_MARK,
            UPGRADE_ROW_MARK,
            UNREADABLE_VERSION_MARK,
            NOTHING_MARK,
            UPGRADED_MARK,
        ];
        phrases.extend(upgrade_title_fields.iter().map(String::as_str));
        phrases.extend(OTHER_MARKS);
        phrases.extend(UPGRADE_FIXES.iter().map(|(mark, ..)| *mark));
        for p in phrases {
            assert!(text.contains(p), "{SCRIPT} に「{p}」が無い");
        }
    }
}
