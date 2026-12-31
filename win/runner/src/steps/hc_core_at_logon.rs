//! hc-core-at-logon (order 98): ホストの値の `[herdr] coreAtLogon = true` を書いたホストで、ログオンのときに hc の core を普段の権限で起こす
//! task を 1 つ置く。書いていないホストでは、前にこの手順が置いた task だけを消す (dotfiles-private の docs/adr/199_win_hc_core_at_logon_*)。
//!
//! SSH の会話は、管理者のユーザーなら昇格している。ほかのマシンの hc がつなぎに来ても、hc は、同じユーザーがデスクトップにログオンしている間は、
//! 昇格した会話の中で core を起こさない (昇格した core に herdr-app がつなげないため) ので、core が止まっているとつながらない。断るのは暗黙の
//! 起動だけで、明示の `hc server start` は昇格した会話からも起こす。
//!
//! - 名前: root のフォルダの `hc-core-at-logon-<ユーザーの SID>` (同じ PC のほかのユーザーの task と重ならない)
//! - 動作: `conhost.exe --headless "<公式の置き場所の herdr-core.exe>" server start` (窓を出さない)。`hc server start` と同じもので、core が
//!   もう動いていればつなぐだけで返る。`hc.exe` は同じ exe への hard link だが、入れるときに別の hc が PATH にあると作られない。conhost は中の
//!   終了コードを伝えないので、task の最後の結果は失敗しても 0 (だから表に出さない)
//! - 作業フォルダ: `%USERPROFILE%`。core は、起こした hc の今のフォルダに居つく (書かなければ System32)
//! - trigger: 今のユーザーのログオンだけ。繰り返しは付けない (ユーザーが止めた core を、次のログオンまで起こし直さない)
//! - 権限: Interactive・Limited。昇格した core は herdr-app から使えないので、昇格では起こさない
//! - 優先度: 4。task の優先度は core・hold と、端末の中のプログラムの全部が受け継ぐ。4 なら herdr-app から起こしたときと同じ (優先度は通常・
//!   memory の優先度は 5)。既定の 7 では、優先度が通常以下、I/O が低、memory が 2 になる
//! - 時間の上限は無し・電池でも起こす。task の側から core を止めるきっかけを持たせない
//! - 見分け: 自分が置いた task かは、task の説明にある印 (`MARK`) で見る。印の無い同じ名前の task (手で作ったもの) は、置き直しも消しもしない
//! - apply でするのは task を置く・消すことだけで、core は起こさない・止めない・立て直さない
//! - OpenTofu 層 (`tofu::SUPPORTED_PILOT_STEPS`) にも対応しており、`main.tf` の `pilot_steps` に含めたホストでは手順 `tofu` が受け持つ (`hc_core_at_logon` 変数で on/off)
//! - PowerShell の本文 (`SCRIPT`) は `-EncodedCommand` で渡し、値は env で渡す (引用符と文字コードに頼らない。cc-pages と同じ)

use super::cc_pages::{conhost, task_diff};
use super::ps1::{encoded_command, find_powershell};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok};
use crate::context::{Ctx, join_segments};
use crate::process::{CommandSpec, RunResult};
use crate::report::Kind;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// core の exe の公式の置き場所 (`%LOCALAPPDATA%` からの相対。`/` 区切り)
pub const CORE_EXE: &str = "Programs/herdr-core/herdr-core.exe";
/// task の名前の頭 (後ろにユーザーの SID)
pub const TASK_PREFIX: &str = "hc-core-at-logon-";
/// 自分が置いた task の印 (task の説明に入れる)。変えると、前に置いた task を自分のものと分からなくなる
pub const MARK: &str = "dotfiles の runner の手順 hc-core-at-logon が置く";
// dotfiles-ref.LINT.IfChange(hc-core-at-logon-task-description)
/// task の説明 (`MARK` を含む)
pub const DESCRIPTION: &str = "ログオンのときに hc の core を起こす (dotfiles の runner の手順 hc-core-at-logon が置く。win/README.md の「ログオンのときに hc の core を起こす」)";
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/locals.tf:hc-core-at-logon-task-description)
/// task を読む・置く・消す PowerShell の待ちの上限
const PS_SECS: u64 = 120;

/// PowerShell に渡す値の env の名前
const ENV_ACTION: &str = "DOTFILES_HC_LOGON_ACTION";
const ENV_PREFIX: &str = "DOTFILES_HC_LOGON_TASK_PREFIX";
const ENV_MARK: &str = "DOTFILES_HC_LOGON_MARK";
const ENV_EXECUTE: &str = "DOTFILES_HC_LOGON_EXECUTE";
const ENV_ARGUMENTS: &str = "DOTFILES_HC_LOGON_ARGUMENTS";
const ENV_DIRECTORY: &str = "DOTFILES_HC_LOGON_DIRECTORY";
const ENV_DESCRIPTION: &str = "DOTFILES_HC_LOGON_DESCRIPTION";

/// 手順が流す PowerShell の本文。動きは `DOTFILES_HC_LOGON_ACTION` (status・register・remove) で選び、どれも終わりに今の task の様子を
/// `<鍵>=<値>` の行で出す (置いた・消した後の読み直しを兼ねる)。落ちたら `error=<わけ>` を出して 1 で終わる
pub const SCRIPT: &str = r#"# dotfiles の runner の手順 hc-core-at-logon が流す (win/runner/src/steps/hc_core_at_logon.rs)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Get-LogonTriggerText($Trigger) {
    $text = $Trigger.CimClass.CimClassName -replace '^MSFT_Task', '' -replace 'Trigger$', ''
    if (($text -eq 'Logon') -and ((("$($Trigger.UserId)" -split '\\')[-1]) -eq $me)) { $text = 'logon' }
    if (-not $Trigger.Enabled) { $text += ' disabled' }
    if ("$($Trigger.Delay)") { $text += ' delay ' + $Trigger.Delay }
    if ("$($Trigger.EndBoundary)") { $text += ' until ' + $Trigger.EndBoundary }
    if ($Trigger.Repetition -and "$($Trigger.Repetition.Interval)") { $text += ' every ' + $Trigger.Repetition.Interval }
    $text
}

function Write-LogonTask {
    Write-Output ('task.name=' + $name)
    if (-not (Get-Command Get-ScheduledTask -ErrorAction SilentlyContinue)) { Write-Output 'task=unknown'; return }
    # 無いことと、読めなかったこと (権限など) を分ける
    $t = $null
    try { $t = Get-ScheduledTask -TaskPath '\' -TaskName $name -ErrorAction Stop } catch {
        if ([string]$_.CategoryInfo.Category -ne 'ObjectNotFound') { throw }
    }
    if (-not $t) { Write-Output 'task=absent'; return }
    Write-Output 'task=present'
    Write-Output ('task.ours=' + ([string]$t.Description).Contains([string]$env:DOTFILES_HC_LOGON_MARK))
    $actions = @($t.Actions)
    Write-Output ('task.actions=' + $actions.Count)
    Write-Output ('task.execute=' + $actions[0].Execute)
    Write-Output ('task.arguments=' + $actions[0].Arguments)
    Write-Output ('task.directory=' + $actions[0].WorkingDirectory)
    Write-Output ('task.trigger=' + (@($t.Triggers | ForEach-Object { Get-LogonTriggerText $_ }) -join '+'))
    Write-Output ('task.logon=' + $t.Principal.LogonType)
    Write-Output ('task.runlevel=' + $t.Principal.RunLevel)
    $s = $t.Settings
    Write-Output ('task.timelimit=' + $s.ExecutionTimeLimit)
    Write-Output ('task.multiple=' + $s.MultipleInstances)
    Write-Output ('task.batteries=' + ((-not $s.DisallowStartIfOnBatteries) -and (-not $s.StopIfGoingOnBatteries)))
    Write-Output ('task.hidden=' + $s.Hidden)
    Write-Output ('task.priority=' + $s.Priority)
    Write-Output ('task.enabled=' + $s.Enabled)
}

try {
    [Console]::OutputEncoding = [Text.Encoding]::UTF8
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    $me = ($id.Name -split '\\')[-1]
    $name = [string]$env:DOTFILES_HC_LOGON_TASK_PREFIX + $id.User.Value
    switch ([string]$env:DOTFILES_HC_LOGON_ACTION) {
        'status' { }
        'register' {
            $task = @{
                Action      = New-ScheduledTaskAction -Execute $env:DOTFILES_HC_LOGON_EXECUTE -Argument $env:DOTFILES_HC_LOGON_ARGUMENTS -WorkingDirectory $env:DOTFILES_HC_LOGON_DIRECTORY
                Trigger     = New-ScheduledTaskTrigger -AtLogOn -User $id.Name
                Principal   = New-ScheduledTaskPrincipal -UserId $id.Name -LogonType Interactive -RunLevel Limited
                Settings    = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -Hidden -Priority 4
                Description = $env:DOTFILES_HC_LOGON_DESCRIPTION
            }
            Register-ScheduledTask -TaskPath '\' -TaskName $name @task -Force -ErrorAction Stop | Out-Null
        }
        'remove' { Unregister-ScheduledTask -TaskPath '\' -TaskName $name -Confirm:$false -ErrorAction Stop }
        default { throw ('unknown action: ' + $env:DOTFILES_HC_LOGON_ACTION) }
    }
    Write-LogonTask
    exit 0
} catch {
    Write-Output ('error=' + $_.Exception.Message)
    exit 1
}
"#;

/// task を置けない・消せないときに添える行
const DENIED_NOTE: &str = "昇格した会話 (管理者の PowerShell・SSH) で置いた task は、普段の権限では替えられない・消せないことがある → 管理者の PowerShell で dotfiles apply --steps hc-core-at-logon を打つ";
/// task を置いた後に添える行 (この手順は core を起こさない)
const START_NOTE: &str = "効くのは次のログオンから。今すぐ起こすなら、デスクトップの普段の (管理者でない) 端末で hc server start を打つ (もう動いていれば何も変わらない。SSH の会話では打たない: 昇格した core が起き、herdr-app がつなげなくなる)";
/// task を消した後に添える行 (この手順は core を止めない)
const KEEP_NOTE: &str =
    "動いている core は止めていない (止めるなら hc server stop。中の端末も終わる)";

/// task の動作の引数 (`--headless "<herdr-core.exe>" server start`)。conhost は `--headless` の後ろを、起こすコマンド行として C ランタイムの規則で
/// 読むので、その規則で組む (exe はいつも引用符で囲む)
pub fn task_arguments(core: &Path) -> Result<String, String> {
    winquote::msvcrt::join(&core.to_string_lossy(), ["server", "start"])
        .map(|line| format!("--headless {line}"))
        .map_err(|e| format!("task の引数を組めない ({e}): {}", core.display()))
}

/// 置きたい task の形 (`SCRIPT` の `task.<欄>` と比べる)
pub fn want_task(execute: &Path, arguments: &str, directory: &Path) -> Vec<(&'static str, String)> {
    vec![
        ("actions", "1".to_string()),
        ("execute", execute.to_string_lossy().into_owned()),
        ("arguments", arguments.to_string()),
        ("directory", directory.to_string_lossy().into_owned()),
        ("trigger", "logon".to_string()),
        ("logon", "Interactive".to_string()),
        ("runlevel", "Limited".to_string()),
        ("timelimit", "PT0S".to_string()),
        ("multiple", "IgnoreNew".to_string()),
        ("batteries", "True".to_string()),
        ("hidden", "True".to_string()),
        ("priority", "4".to_string()),
        ("enabled", "True".to_string()),
    ]
}

/// task の様子
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    Absent,
    /// `MARK` の無い、同じ名前の task
    Foreign,
    /// この手順が置いた task の欄 (`task.<欄>` の `<欄>`) → 値
    Ours(BTreeMap<String, String>),
}

/// `SCRIPT` の出力を読む (task の名前と様子)。task を読めなければ、わけを Err で返す
pub fn parse_status(lines: &[String]) -> Result<(String, Seen), String> {
    let mut fields: BTreeMap<String, String> = lines
        .iter()
        .filter_map(|l| l.trim_end_matches('\r').split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let name = fields.remove("task.name").unwrap_or_default();
    let seen = match fields.remove("task").as_deref() {
        Some("absent") => Seen::Absent,
        Some("present") if fields.get("task.ours").is_some_and(|v| v == "True") => Seen::Ours(
            fields
                .into_iter()
                .filter_map(|(k, v)| Some((k.strip_prefix("task.")?.to_string(), v)))
                .collect(),
        ),
        Some("present") => Seen::Foreign,
        Some("unknown") => return Err("ScheduledTasks の module が無い".to_string()),
        _ => return Err(format!("task の様子の行が無い: {}", lines.join(" / "))),
    };
    Ok((name, seen))
}

/// `SCRIPT` の動き `action` を、名前の頭が `prefix` の task に流すコマンド (PSModulePath は外す。PowerShell 7 から起こした 5.1 が 7 の module を
/// 読まないように)
fn script(shell: PathBuf, action: &str, prefix: &str) -> CommandSpec {
    encoded_command(shell, SCRIPT, Duration::from_secs(PS_SECS))
        .env_remove("PSModulePath")
        .env(ENV_ACTION, action)
        .env(ENV_PREFIX, prefix)
        .env(ENV_MARK, MARK)
        .stdout_only()
}

/// `script` を流した結果から、終わった後の task の名前と様子を読む
fn read_result(r: &RunResult) -> Result<(String, Seen), String> {
    if r.code() == Some(0) {
        return parse_status(&r.output);
    }
    Err(r
        .output
        .iter()
        .find_map(|l| l.trim().strip_prefix("error=").map(str::to_string))
        .unwrap_or_else(|| format!("{:?}: {}", r.exit, r.output.join(" / "))))
}

/// この手順の task に、値 `env` を渡して `action` を流す
fn run_script(ctx: &Ctx, action: &str, env: &[(&str, &OsStr)]) -> Result<(String, Seen), String> {
    let shell = find_powershell(ctx)
        .ok_or_else(|| "PowerShell が見つからない (pwsh・powershell)".to_string())?;
    let spec = env
        .iter()
        .fold(script(shell, action, TASK_PREFIX), |s, (k, v)| {
            s.env(*k, *v)
        });
    read_result(&ctx.sys.run(&spec, &mut |_| {}))
}

pub struct HcCoreAtLogon;

impl Step for HcCoreAtLogon {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "hc-core-at-logon",
            // herdr-core.exe を入れる手順 herdr-app (97) の後
            order: 98,
            title: "ログオンのときに hc の core を普段の権限で起こす task を置く ([herdr] coreAtLogon を書いたホストだけ。外したら消す)",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let mut o = if ctx.host.herdr.core_at_logon {
            place(ctx, mode)
        } else {
            clear(ctx, mode)
        };
        if matches!(mode, Mode::DryRun { .. }) {
            o.text = format!("[dry-run] {}", o.text);
        }
        ctx.say(&o.text);
        vec![o]
    }

    /// 使わないホストの info (task を読めなかった) でも流す。読み直して残っていれば消すため
    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_all_ok(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["herdr-app"]
    }
}

/// `[herdr] coreAtLogon = true` のホスト: task を置く・形が違えば置き直す
fn place(ctx: &mut Ctx, mode: Mode) -> Outcome {
    const WHAT: &str = "ログオンのときに hc の core を起こす task ";
    let core = join_segments(&ctx.roots.local_app_data, CORE_EXE);
    if !core.is_file() {
        return Outcome::new(
            Kind::Manual,
            format!(
                "{} が無いので、{WHAT}を置かない → herdr-app の手順 (Install-HerdrApp.ps1) で入れる",
                core.display()
            ),
        );
    }
    let failed = |what: &str, why: String| Outcome::new(Kind::Failed, format!("{what} ({why})"));
    let execute = conhost(ctx.sys);
    let arguments = match task_arguments(&core) {
        Ok(a) => a,
        Err(e) => return failed("task を置けない", e),
    };
    let directory = ctx.roots.user_profile.clone();
    let want = want_task(&execute, &arguments, &directory);
    let (name, seen) = match run_script(ctx, "status", &[]) {
        Ok(s) => s,
        Err(e) => return failed("ログオンの task を読めない", e),
    };
    let (kind, state, todo, done) = match seen {
        Seen::Foreign => {
            return Outcome::new(
                Kind::Manual,
                format!(
                    "同じ名前の task ({name}) がこの手順の置いたものでない (説明に印が無い) ので触らない"
                ),
            )
            .note(format!(
                "要らなければ手で消してから dotfiles apply --steps hc-core-at-logon を打つ: Unregister-ScheduledTask -TaskPath '\\' -TaskName '{name}'"
            ));
        }
        Seen::Absent => (Kind::Missing, "が無い".to_string(), "置く", "置いた"),
        Seen::Ours(have) => {
            let diff = task_diff(&have, &want);
            if diff.is_empty() {
                return Outcome::new(Kind::Ok, format!("{WHAT}がある"));
            }
            let state = format!("の形が違う ({})", diff.join("・"));
            (Kind::Fix, state, "置き直す", "置き直した")
        }
    };
    ctx.say(format!(
        "task {name} {state} → {todo}: {} {arguments}",
        execute.display()
    ));
    if !mode.writes() {
        return Outcome::new(kind, format!("{WHAT}{state} → dotfiles apply で{todo}"));
    }
    let values: [(&str, &OsStr); 4] = [
        (ENV_EXECUTE, execute.as_ref()),
        (ENV_ARGUMENTS, arguments.as_ref()),
        (ENV_DIRECTORY, directory.as_ref()),
        (ENV_DESCRIPTION, DESCRIPTION.as_ref()),
    ];
    let placed = run_script(ctx, "register", &values);
    match placed {
        Err(e) => failed("ログオンの task を置けない", e).note(DENIED_NOTE),
        Ok((_, Seen::Ours(have))) if task_diff(&have, &want).is_empty() => {
            Outcome::new(Kind::Ok, format!("{WHAT}を{done}")).note(START_NOTE)
        }
        Ok((_, seen)) => failed(
            "ログオンの task を置いたが、読み直すと形が違う",
            match seen {
                Seen::Ours(have) => task_diff(&have, &want).join("・"),
                other => format!("{other:?}"),
            },
        ),
    }
}

/// `[herdr] coreAtLogon` を書いていないホスト: 前にこの手順が置いた task だけを消す
fn clear(ctx: &mut Ctx, mode: Mode) -> Outcome {
    const UNUSED: &str = "使わない ([herdr] coreAtLogon が true でない)";
    let (name, seen) = match run_script(ctx, "status", &[]) {
        Ok(s) => s,
        // 使ったことの無い PC でも通るので、読めないだけでは直すことに数えない
        Err(e) => {
            return Outcome::new(
                Kind::Info,
                format!(
                    "{UNUSED}。task を読めず、前に置いた task が残っていないかは分からない ({e})"
                ),
            );
        }
    };
    match seen {
        Seen::Absent => return Outcome::new(Kind::Ok, UNUSED),
        Seen::Foreign => {
            return Outcome::new(
                Kind::Info,
                format!(
                    "{UNUSED}。同じ名前の task ({name}) はこの手順の置いたものでない (説明に印が無い) ので触らない"
                ),
            );
        }
        Seen::Ours(_) => {}
    }
    ctx.say(format!("task {name} (前にこの手順が置いた) → 消す"));
    if !mode.writes() {
        return Outcome::new(
            Kind::Fix,
            format!(
                "{UNUSED} のに、前に置いたログオンの task が残っている → dotfiles apply で消す"
            ),
        );
    }
    match run_script(ctx, "remove", &[]) {
        Ok((_, Seen::Absent)) => Outcome::new(
            Kind::Ok,
            format!("{UNUSED} ので、前に置いたログオンの task を消した"),
        )
        .note(KEEP_NOTE),
        Ok(_) => Outcome::new(
            Kind::Failed,
            format!("前に置いたログオンの task ({name}) を消したが、まだ残っている"),
        ),
        Err(e) => Outcome::new(
            Kind::Failed,
            format!("前に置いたログオンの task ({name}) を消せない ({e})"),
        )
        .note(DENIED_NOTE),
    }
}

#[cfg(test)]
mod tests;
