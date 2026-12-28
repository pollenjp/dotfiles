//! cc-pages (order 99): 自作の OSS cc-pages (Claude Code の長い応答を HTML のページに書き出し、ローカルの web で見せる。pollenjp/cc-pages) を
//! Windows に入れ、ログオンの task で `cc-pages serve` を常駐させる。Linux の home/modules/cc-pages.nix (systemd の user service と
//! config.toml) と nix/scripts/bootstrap-cc-pages.sh (clone して go build し、daemon を起こす) に当たる (dotfiles-private の
//! docs/superpowers/specs/2026-12-09-win-cc-pages-design.md)。
//!
//! 1. exe: 版と zip の SHA-256 を `win/pins.json` の `tools.cc-pages` に固定する (自作の OSS なので type-clipboard・op-reason と同じく公開からの猶予を
//!    置かず、中身を SHA-256 で固定する。runner が動くときに clone から読む)。この PC の CPU (amd64・arm64) の zip
//!    (`cc-pages-windows-<arch>.zip`) を Release (tag `v<版>`) から落とし、SHA-256 を固定した値と比べ、解いた `cc-pages.exe` の `--version` が
//!    固定した版を名乗るのを確かめてから `%LOCALAPPDATA%\dotfiles\bin\cc-pages.exe` に置く (動いている exe は退けてから置く)。置いた版・zip と
//!    exe の SHA-256 を記録 (`%LOCALAPPDATA%\dotfiles\state\cc-pages.json`) に残し、次からは記録と bin の exe を比べる (check はネットワークに
//!    出ない)。置き場をユーザーの PATH の末尾に足す
//! 2. config.toml: ホストの値の `[ccPages] port` を書いたホストだけ、`%USERPROFILE%\.config\cc-pages\config.toml` に
//!    `addr = "127.0.0.1:<port>"` を書く (Linux の home-manager と同じ中身。serve も new も読む)。書かなければ置かず (cc-pages の既定の 7777)、
//!    前にこの手順が置いたものは消す。置いた記録の無い中身・置いた後で変わった中身は衝突として触らない (`--force` で退避して上書き・消す)
//! 3. task: ログオンの task (root のフォルダの `cc-pages-serve-<ユーザーの SID>`) が `conhost.exe --headless "<bin>\cc-pages.exe" serve` を
//!    起こす (窓を出さない)。trigger は今のユーザーのログオンと、置いた時刻から 1 分ごと (期限なし)。2 つ目を起こさない (IgnoreNew) ので、
//!    serve が動いている間の 1 分ごとの trigger は何もせず、落ちた serve は次の 1 分で起き直る (Task Scheduler の「失敗したら起こし直す」は
//!    0 でない終わり方では効かない。0.6.0 までの op-reason の SSH の中継の task と同じ形)。形が違えば置き直す
//! 4. serve: `http://127.0.0.1:<port>/` が cc-pages の一覧 (`<title>cc-pages</title>`) を返すかと、port で待ち受けている process が置き場の
//!    exe の serve かを見る。exe・config.toml・task を替えたとき、置き場の exe を書いたより前に作られた serve (前の exe の serve。前の apply が
//!    起こし直す前に止まったときも) が動いているとき、動いているのに答えないときは、置き場の exe の `serve` の process を止めて
//!    (Stop-ScheduledTask は conhost しか止めず、子の serve が port を持ったまま残りうる)、task を起こし、答えるまで 30 秒待つ。cc-pages の serve は
//!    待ち受ける前に `~/.claude/projects` の会話の記録を全部読むので、作られて 5 分のうちの serve は起動中とみなして止めず、待ちのうちに答えなくても
//!    動いていれば · にする。port を別のもの (cc-pages でないもの・HTTP で答えないもの・WSL の cc-pages を Windows の localhost に出す wslrelay など)
//!    が持っていれば、起こさずに直し方 (`[ccPages] port`) を出す。config.toml が衝突している間は、待ち受ける port が決まらないので serve に触らない
//!
//! - 版を固定していない (`version` が null。Release が出る前)・この CPU の zip の SHA-256 が無い・Release が無い (HTTP 404) ときは、· で知らせて
//!   続ける (Linux の「取れなければ警告して続ける」。終了コードに数えない)。前にこの手順が置いた exe があれば、その exe で task と serve を揃える
//! - 落とせない (つながらない)・SHA-256 や版が合わない・exe を起こせない (Smart App Control など) ときは ⚠ (置いてある exe はそのまま)
//! - check と dry-run は何も書かず・落とさず・起こさない (task と serve の様子は PowerShell で読む)
//! - 道具の switch `windowsCcPages` を false に戻しても、exe・config.toml・task は消さない (type-clipboard などと同じ。止め方は win/README.md の
//!   「cc-pages」)
//! - status line の 📄top と footer の cc-page の規則の port は、claude-statusline・agy-settings・claude-footer-links が同じホストの値から埋める
//! - PowerShell の本文 (`SCRIPT`) は `-EncodedCommand` で渡し、値は env で渡す (引用符と文字コードに頼らない)。どの動きかは
//!   `DOTFILES_CC_PAGES_ACTION` で選ぶ

use super::claude_accounts::{BIN_DIR_REL, PathState, sync_user_path};
use super::claude_files::replace_file;
use super::deploy::{self, Action, Gone, Problem};
use super::ps1::{encoded_command, find_powershell};
use super::release_bin::{Fetch, LAUNCH_HINT, classify};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::hooks::statusline::CC_PAGES_PORT;
use crate::process::{CommandSpec, Exit, Sys};
use crate::record::Records;
use crate::report::Kind;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// 版と zip の SHA-256 を固定したファイル (dotfiles の clone の中。runner が動くときに読む)
pub const PIN_REL: &str = crate::pins::PINS_REL;
/// Release の download URL の根 (REST API は呼ばない)
pub const BASE_URL: &str = "https://github.com/pollenjp/cc-pages/releases/download";
/// 道具の名前 (exe は `cc-pages.exe`)
pub const TOOL: &str = "cc-pages";
/// 落とした zip と解いた中身を置く場所 (`%LOCALAPPDATA%` からの相対。終わったら消す)
const WORK_REL: &str = "dotfiles/cc-pages";
/// 記録の名前 (`%LOCALAPPDATA%\dotfiles\state\` の中)
pub const RECORD: &str = "cc-pages.json";
/// task のフォルダ (root)
pub const TASK_PATH: &str = "\\";
/// task の名前の頭 (後ろにユーザーの SID。同じ PC のほかのユーザーの task と重ならない)
pub const TASK_PREFIX: &str = "cc-pages-serve-";
/// task の trigger の形 (今のユーザーのログオンと、置いた時刻から 1 分ごと。期限なし)
pub const TASK_TRIGGER: &str = "logon+every PT1M";
/// task の説明
// dotfiles-ref.LINT.IfChange(cc-pages-task-description)
const TASK_DESCRIPTION: &str =
    "cc-pages serve (dotfiles の runner の手順 cc-pages が置く。win/README.md の「cc-pages」)";
// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/locals.tf:cc-pages-task-description)
/// 落とす PowerShell の待ちの上限 (中で zip は 300 秒で切る。release_bin と同じ)
const DOWNLOAD_SECS: u64 = 400;
/// 解く PowerShell の待ちの上限
const EXPAND_SECS: u64 = 120;
/// exe の --version の待ちの上限
const QUICK_SECS: u64 = 30;
/// task と serve を読む・置く・止める PowerShell の待ちの上限
const PS_SECS: u64 = 120;
/// 起こした serve が答えるまで待つ秒 (cc-pages の serve は、待ち受ける前に ~/.claude/projects の会話の記録を全部読むので、大きいと時間がかかる)
const WAIT_SECS: u64 = 30;
/// 作られてからこの秒より若い serve は起動中とみなし、答えなくても止めない (待ち受ける前の読み込みの間)
const YOUNG_SECS: u64 = 300;
/// 消し残した作業の dir (止められた apply の残り) を消す古さ
const STALE_WORK: Duration = Duration::from_secs(600);
/// 記録の鍵 (置いた版・CPU・zip と exe の SHA-256・置いた config.toml の SHA-256)
const KEY_VERSION: &str = "version";
const KEY_ARCH: &str = "arch";
const KEY_ZIP: &str = "zip";
const KEY_EXE: &str = "exe";
const KEY_CONFIG: &str = "config";

/// PowerShell に渡す値の env の名前
const ENV_ACTION: &str = "DOTFILES_CC_PAGES_ACTION";
const ENV_URL: &str = "DOTFILES_CC_PAGES_URL";
const ENV_OUT: &str = "DOTFILES_CC_PAGES_OUT";
const ENV_ZIP: &str = "DOTFILES_CC_PAGES_ZIP";
const ENV_DEST: &str = "DOTFILES_CC_PAGES_DEST";
const ENV_TASK_PATH: &str = "DOTFILES_CC_PAGES_TASK_PATH";
const ENV_TASK_PREFIX: &str = "DOTFILES_CC_PAGES_TASK_PREFIX";
const ENV_EXE: &str = "DOTFILES_CC_PAGES_EXE";
const ENV_PORT: &str = "DOTFILES_CC_PAGES_PORT";
const ENV_EXECUTE: &str = "DOTFILES_CC_PAGES_TASK_EXECUTE";
const ENV_ARGUMENTS: &str = "DOTFILES_CC_PAGES_TASK_ARGUMENTS";
const ENV_DESCRIPTION: &str = "DOTFILES_CC_PAGES_TASK_DESCRIPTION";
const ENV_WAIT: &str = "DOTFILES_CC_PAGES_WAIT";
const ENV_YOUNG: &str = "DOTFILES_CC_PAGES_YOUNG";

/// 手順が流す PowerShell の本文。動きは `DOTFILES_CC_PAGES_ACTION` (download・expand・status・register・stop・start) で選ぶ。出力は
/// `<鍵>=<値>` の行 (stdout)。task の trigger の字は 0.6.0 までの Install-OpReason.ps1 の Get-OpReasonRelayTriggerText と同じ読み方。
/// serve の process は、置き場の exe (と、その退けた写し) の `cc-pages.exe serve` だけを数える (手で打った `cc-pages new` などは数えない)
pub const SCRIPT: &str = r#"# dotfiles の runner の手順 cc-pages が流す (win/runner/src/steps/cc_pages.rs)
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Get-CcPagesTaskName {
    [string]$env:DOTFILES_CC_PAGES_TASK_PREFIX + [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
}

function Get-CcPagesServe {
    $exe = [string]$env:DOTFILES_CC_PAGES_EXE
    @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'cc-pages.exe'" -ErrorAction SilentlyContinue | Where-Object {
        $p = [string]$_.ExecutablePath
        ($p -ne '') -and $p.StartsWith($exe, [StringComparison]::OrdinalIgnoreCase) -and ([string]$_.CommandLine -match '\sserve(\s|$)')
    })
}

function Write-CcPagesServe {
    $young = [int]$env:DOTFILES_CC_PAGES_YOUNG
    $exeTime = $null
    $item = Get-Item -LiteralPath $env:DOTFILES_CC_PAGES_EXE -ErrorAction SilentlyContinue
    if ($item) { $exeTime = $item.LastWriteTime }
    foreach ($p in (Get-CcPagesServe)) {
        Write-Output ('serve.pid=' + $p.ProcessId)
        $created = $p.CreationDate
        if ($null -eq $created) { continue }
        if (((Get-Date) - $created).TotalSeconds -lt $young) { Write-Output ('serve.young=' + $p.ProcessId) }
        if (($null -ne $exeTime) -and ($created -lt $exeTime)) { Write-Output ('serve.old=' + $p.ProcessId) }
    }
}

function Test-CcPagesProbe {
    $uri = 'http://127.0.0.1:' + $env:DOTFILES_CC_PAGES_PORT + '/'
    try {
        $r = Invoke-WebRequest -Uri $uri -UseBasicParsing -TimeoutSec 5
        if (([int]$r.StatusCode -eq 200) -and ([string]$r.Content -match '<title>cc-pages</title>')) { return 'cc-pages' }
        return 'other'
    } catch {
        $resp = $null
        $prop = $_.Exception.PSObject.Properties['Response']
        if ($null -ne $prop) { $resp = $prop.Value }
        if ($null -ne $resp) { return 'other' }
        return 'none'
    }
}

function Write-CcPagesTask {
    $name = Get-CcPagesTaskName
    Write-Output ('task.name=' + $name)
    if (-not (Get-Command Get-ScheduledTask -ErrorAction SilentlyContinue)) { Write-Output 'task=unknown'; return }
    $t = Get-ScheduledTask -TaskPath $env:DOTFILES_CC_PAGES_TASK_PATH -TaskName $name -ErrorAction SilentlyContinue
    if (-not $t) { Write-Output 'task=absent'; return }
    Write-Output 'task=present'
    $me = ([Security.Principal.WindowsIdentity]::GetCurrent().Name -split '\\')[-1]
    $a = @($t.Actions)[0]
    Write-Output ('task.execute=' + $a.Execute)
    Write-Output ('task.arguments=' + $a.Arguments)
    $parts = foreach ($tr in @($t.Triggers)) {
        $kind = $tr.CimClass.CimClassName -replace '^MSFT_Task', '' -replace 'Trigger$', ''
        $text = $kind
        if (($kind -eq 'Logon') -and ((("$($tr.UserId)" -split '\\')[-1]) -eq $me)) { $text = 'logon' }
        $rep = $tr.Repetition
        if ($rep -and "$($rep.Interval)") {
            $every = 'every ' + $rep.Interval
            if ("$($rep.Duration)") { $every += ' for ' + $rep.Duration }
            $text = if ($kind -eq 'Time') { $every } else { $text + ' ' + $every }
        }
        $text
    }
    Write-Output ('task.trigger=' + (@($parts) -join '+'))
    Write-Output ('task.logon=' + $t.Principal.LogonType)
    Write-Output ('task.runlevel=' + $t.Principal.RunLevel)
    $s = $t.Settings
    Write-Output ('task.timelimit=' + $s.ExecutionTimeLimit)
    Write-Output ('task.multiple=' + $s.MultipleInstances)
    Write-Output ('task.batteries=' + ((-not $s.DisallowStartIfOnBatteries) -and (-not $s.StopIfGoingOnBatteries)))
    Write-Output ('task.hidden=' + $s.Hidden)
    Write-Output ('task.priority=' + $s.Priority)
    Write-Output ('task.enabled=' + $s.Enabled)
    $i = Get-ScheduledTaskInfo -TaskPath $env:DOTFILES_CC_PAGES_TASK_PATH -TaskName $name -ErrorAction SilentlyContinue
    if ($i) { Write-Output ('task.lastresult=' + $i.LastTaskResult) }
}

function Write-CcPagesListener {
    if (-not (Get-Command Get-NetTCPConnection -ErrorAction SilentlyContinue)) { return }
    $c = @(Get-NetTCPConnection -LocalPort ([int]$env:DOTFILES_CC_PAGES_PORT) -State Listen -ErrorAction SilentlyContinue) | Select-Object -First 1
    if ($null -eq $c) { return }
    Write-Output ('listen.pid=' + $c.OwningProcess)
    $lp = Get-Process -Id $c.OwningProcess -ErrorAction SilentlyContinue
    if ($lp) { Write-Output ('listen.name=' + $lp.ProcessName) }
}

try {
    switch ([string]$env:DOTFILES_CC_PAGES_ACTION) {
        'download' {
            if ($PSVersionTable.PSVersion.Major -lt 6) {
                [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
            }
            try {
                Invoke-WebRequest -Uri $env:DOTFILES_CC_PAGES_URL -OutFile $env:DOTFILES_CC_PAGES_OUT -UseBasicParsing -TimeoutSec 300
            } catch {
                $err = $_
                $status = 0
                try {
                    $p = $err.Exception.PSObject.Properties['Response']
                    if (($null -ne $p) -and ($null -ne $p.Value)) { $status = [int]$p.Value.StatusCode }
                } catch { $status = 0 }
                Write-Output ('status=' + $status)
                Write-Output ('error=' + $err.Exception.Message)
                exit 1
            }
        }
        'expand' {
            Expand-Archive -LiteralPath $env:DOTFILES_CC_PAGES_ZIP -DestinationPath $env:DOTFILES_CC_PAGES_DEST -Force
        }
        'status' {
            Write-CcPagesTask
            Write-CcPagesServe
            Write-Output ('probe=' + (Test-CcPagesProbe))
            Write-CcPagesListener
        }
        'register' {
            $id = [Security.Principal.WindowsIdentity]::GetCurrent()
            $name = Get-CcPagesTaskName
            $action = New-ScheduledTaskAction -Execute $env:DOTFILES_CC_PAGES_TASK_EXECUTE -Argument $env:DOTFILES_CC_PAGES_TASK_ARGUMENTS
            $triggers = @(
                (New-ScheduledTaskTrigger -AtLogOn -User $id.Name)
                (New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 1))
            )
            $principal = New-ScheduledTaskPrincipal -UserId $id.Name -LogonType Interactive -RunLevel Limited
            $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -Hidden -Priority 5
            Register-ScheduledTask -TaskPath $env:DOTFILES_CC_PAGES_TASK_PATH -TaskName $name -Action $action -Trigger $triggers -Principal $principal -Settings $settings -Description $env:DOTFILES_CC_PAGES_TASK_DESCRIPTION -Force | Out-Null
            Write-Output ('task.name=' + $name)
        }
        'stop' {
            $procs = @(Get-CcPagesServe)
            foreach ($p in $procs) {
                Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue
                Write-Output ('stopped=' + $p.ProcessId)
            }
            $deadline = (Get-Date).AddSeconds(10)
            $left = @()
            do {
                $left = @($procs | Where-Object { Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue })
                if ($left.Count -eq 0) { break }
                Start-Sleep -Milliseconds 200
            } while ((Get-Date) -lt $deadline)
            foreach ($p in $left) { Write-Output ('left=' + $p.ProcessId) }
            if ($left.Count -gt 0) { exit 1 }
        }
        'start' {
            $name = Get-CcPagesTaskName
            # 止めた serve の conhost が残って task が Running のままだと、IgnoreNew で起こすのを退けられる。serve が無いのに Running なら、
            # 解けるのを 5 秒まで待つ
            $linger = (Get-Date).AddSeconds(5)
            while (((Get-Date) -lt $linger) -and (@(Get-CcPagesServe).Count -eq 0)) {
                $t = Get-ScheduledTask -TaskPath $env:DOTFILES_CC_PAGES_TASK_PATH -TaskName $name -ErrorAction SilentlyContinue
                if ((-not $t) -or ([string]$t.State -ne 'Running')) { break }
                Start-Sleep -Milliseconds 200
            }
            Start-ScheduledTask -TaskPath $env:DOTFILES_CC_PAGES_TASK_PATH -TaskName $name
            $started = Get-Date
            $deadline = $started.AddSeconds([int]$env:DOTFILES_CC_PAGES_WAIT)
            $probe = 'none'
            do {
                Start-Sleep -Milliseconds 500
                $probe = Test-CcPagesProbe
                if ($probe -eq 'cc-pages') { break }
                # 起こした serve が落ちた (port の衝突など) なら待たない
                if ((((Get-Date) - $started).TotalSeconds -gt 3) -and (@(Get-CcPagesServe).Count -eq 0)) { break }
            } while ((Get-Date) -lt $deadline)
            Write-Output ('probe=' + $probe)
            $i = Get-ScheduledTaskInfo -TaskPath $env:DOTFILES_CC_PAGES_TASK_PATH -TaskName $name -ErrorAction SilentlyContinue
            if ($i) { Write-Output ('task.lastresult=' + $i.LastTaskResult) }
            Write-CcPagesServe
            Write-CcPagesListener
        }
        default {
            Write-Output ('error=unknown action: ' + $env:DOTFILES_CC_PAGES_ACTION)
            exit 2
        }
    }
    exit 0
} catch {
    Write-Output ('error=' + $_.Exception.Message)
    exit 1
}
"#;

/// 置く exe の名前 (Windows は `cc-pages.exe`。ほかの OS の名前は試験のため)
pub fn exe_name() -> String {
    format!("{TOOL}{}", std::env::consts::EXE_SUFFIX)
}

/// 版と zip の SHA-256 の固定 (`win/pins.json` の `tools.cc-pages`)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// 版 (`MAJOR.MINOR.PATCH`。頭に v を付けない)。None は固定していない (Release が出る前)
    pub version: Option<String>,
    /// CPU (`amd64`・`arm64`) → zip の SHA-256 (64 字の小文字の 16 進)。無い CPU は固定していない
    pub sha256: BTreeMap<String, String>,
}

/// 固定できる CPU (zip の名前の `<arch>`)
pub const ARCHES: [&str; 2] = ["amd64", "arm64"];

/// 版の字か (`MAJOR.MINOR.PATCH` に、`-` で始まる pre-release を足してよい。頭に v を付けない)
pub fn version_ok(v: &str) -> bool {
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let nums: Vec<&str> = core.split('.').collect();
    nums.len() == 3
        && nums
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && pre.is_none_or(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        })
}

/// `win/pins.json` の `tools.cc-pages` を読む (`{"tools": {"cc-pages": {"kind": "release", "version": <版 | null>, "releases": {<版>: {"amd64": <64 字 | null>, "arm64": <64 字 | null>}}}}}`。知らないキー・形の違う値は誤り)
pub fn parse_pin(text: &str) -> Result<Pin, String> {
    let root = crate::pins::parse_root(text)?;
    let tools = root
        .get("tools")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "tools が object ({…}) でない".to_string())?;
    let top = tools
        .get(TOOL)
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| format!("tools.{TOOL} が object ({{…}}) でない"))?;
    if let Some(k) = top
        .keys()
        .find(|k| !["kind", "version", "releases"].contains(&k.as_str()))
    {
        return Err(format!(
            "tools.{TOOL} に知らないキーがある: {k} (書けるのは kind・version・releases)"
        ));
    }
    if let Some(kind) = top.get("kind")
        && kind.as_str() != Some("release")
    {
        return Err(format!("tools.{TOOL}.kind は \"release\" で書く"));
    }
    let version = match top.get("version") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) if version_ok(s) => Some(s.clone()),
        Some(_) => {
            return Err(
                "version は MAJOR.MINOR.PATCH の文字列 (頭に v を付けない) か null で書く"
                    .to_string(),
            );
        }
    };
    let mut sha256 = BTreeMap::new();
    match top.get("releases") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Object(rels)) => {
            if let Some(ver) = &version {
                match rels.get(ver) {
                    None | Some(serde_json::Value::Null) => {}
                    Some(serde_json::Value::Object(m)) => {
                        for (k, v) in m {
                            if !ARCHES.contains(&k.as_str()) {
                                return Err(format!(
                                    "releases.{ver} に知らない CPU がある: {k} (書けるのは {})",
                                    ARCHES.join("・")
                                ));
                            }
                            match v {
                                serde_json::Value::Null => {}
                                serde_json::Value::String(s) if crate::pins::is_sha256(s) => {
                                    sha256.insert(k.clone(), s.clone());
                                }
                                _ => {
                                    return Err(format!(
                                        "releases.{ver}.{k} は 64 字の小文字の 16 進 (Release の .sha256 の頭) か null で書く"
                                    ));
                                }
                            }
                        }
                    }
                    Some(_) => {
                        return Err(format!(
                            "releases.{ver} は {{\"amd64\": …, \"arm64\": …}} の形で書く"
                        ));
                    }
                }
            } else if !rels.is_empty() {
                return Err(
                    "version が null なのに releases がある (版と SHA-256 は一緒に書く)"
                        .to_string(),
                );
            }
        }
        Some(_) => {
            return Err("releases は {<版>: {\"amd64\": …, \"arm64\": …}} の形で書く".to_string());
        }
    }
    Ok(Pin { version, sha256 })
}

/// この PC の CPU (zip の名前の `<arch>`)。32 bit のプロセスからでも OS の CPU を見る (`PROCESSOR_ARCHITEW6432` が先。Install-WinGet.ps1・
/// Install-HerdrApp.ps1 と同じ)。amd64・arm64 でなければ、その字を Err で返す
pub fn arch(sys: &dyn Sys) -> Result<&'static str, String> {
    let raw = sys
        .env("PROCESSOR_ARCHITEW6432")
        .filter(|v| !v.is_empty())
        .or_else(|| sys.env("PROCESSOR_ARCHITECTURE"))
        .unwrap_or_default();
    match raw.to_ascii_uppercase().as_str() {
        "AMD64" | "X64" => Ok("amd64"),
        "ARM64" => Ok("arm64"),
        _ => Err(raw),
    }
}

/// Release の zip の名前
pub fn zip_name(arch: &str) -> String {
    format!("{TOOL}-windows-{arch}.zip")
}

/// Release の zip の URL (tag は `v<版>`)
pub fn zip_url(version: &str, arch: &str) -> String {
    format!("{BASE_URL}/v{version}/{}", zip_name(arch))
}

/// `--version` の出力が版 `version` を名乗るか (頭に v が付いてもよい。前が数字・`.` でなく、後ろが英数字・`.`・`-`・`+` でない所に現れる。
/// 0.1.0 を固定したときに 10.1.0・0.1.0-rc.1・0.1.01 を通さない)
pub fn names_version(output: &str, version: &str) -> bool {
    let mut from = 0;
    while let Some(i) = output[from..].find(version) {
        let at = from + i;
        let before = output[..at].chars().next_back();
        let after = output[at + version.len()..].chars().next();
        let before_ok = before.is_none_or(|c| !(c.is_ascii_digit() || c == '.'));
        let after_ok =
            after.is_none_or(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')));
        if before_ok && after_ok {
            return true;
        }
        from = at + version.len().max(1);
    }
    false
}

/// config.toml の置き場 (cc-pages は XDG_CONFIG_HOME を見ず、いつもホームの `.config\cc-pages\config.toml` を読む)
pub fn config_path(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .user_profile
        .join(".config")
        .join(TOOL)
        .join("config.toml")
}

/// config.toml の中身 (Linux の home/modules/cc-pages.nix と同じ字。改行は LF)
pub fn config_text(port: u16) -> String {
    format!("addr = \"127.0.0.1:{port}\"\n")
}

/// task が起こす conhost.exe (`%SystemRoot%\System32\conhost.exe`。無ければ `C:\Windows`)
pub fn conhost(sys: &dyn Sys) -> PathBuf {
    let root = sys
        .env("SystemRoot")
        .filter(|v| !v.is_empty())
        .or_else(|| sys.env("windir").filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "C:\\Windows".to_string());
    PathBuf::from(root).join("System32").join("conhost.exe")
}

/// task の動作の引数 (`--headless <exe> serve`)。conhost は自分の引数を C ランタイムの規則で読み、`--headless` の後ろを起こすコマンド行に
/// 組み直すので、exe と `serve` は C ランタイム向けに組む (winquote の msvcrt。exe はいつも引用符で囲む)
pub fn task_arguments(exe: &Path) -> Result<String, String> {
    winquote::msvcrt::join(&exe.to_string_lossy(), ["serve"])
        .map(|line| format!("--headless {line}"))
        .map_err(|e| format!("task の引数を組めない ({e}): {}", exe.display()))
}

/// 置きたい task の形 (status の `task.<欄>` と比べる。execute は大文字小文字を問わない)
pub fn want_task(execute: &str, arguments: &str) -> Vec<(&'static str, String)> {
    vec![
        ("execute", execute.to_string()),
        ("arguments", arguments.to_string()),
        ("trigger", TASK_TRIGGER.to_string()),
        ("logon", "Interactive".to_string()),
        ("runlevel", "Limited".to_string()),
        ("timelimit", "PT0S".to_string()),
        ("multiple", "IgnoreNew".to_string()),
        ("batteries", "True".to_string()),
        ("hidden", "True".to_string()),
        ("priority", "5".to_string()),
        ("enabled", "True".to_string()),
    ]
}

/// 今の task の形と置きたい形の、違う欄の名前 (欄の順)
pub fn task_diff(have: &BTreeMap<String, String>, want: &[(&'static str, String)]) -> Vec<String> {
    want.iter()
        .filter(|(k, w)| {
            let h = have.get(*k).map(String::as_str).unwrap_or("");
            if *k == "execute" {
                !h.eq_ignore_ascii_case(w)
            } else {
                h != w
            }
        })
        .map(|(k, _)| k.to_string())
        .collect()
}

/// task の様子
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskSeen {
    /// ScheduledTasks の module が無く、読めない
    Unknown,
    Absent,
    /// 欄 (`task.<欄>` の `<欄>`) → 値
    Present(BTreeMap<String, String>),
}

/// `http://127.0.0.1:<port>/` の答え
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// cc-pages の一覧を返した
    CcPages,
    /// 何かが答えたが cc-pages でない
    Other,
    /// 何も答えない
    None,
}

/// status (と start) の PowerShell の出力を読んだもの
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub task_name: String,
    pub task: TaskSeen,
    pub serve: Vec<String>,
    /// serve の process のうち、作られて間もない (起動中とみなす) もの
    pub young: Vec<String>,
    /// serve の process のうち、置き場の exe を書いたより前に作られたもの (前の exe の serve。退けた写しで動いている)
    pub old: Vec<String>,
    pub probe: Probe,
    /// port で待ち受けている process (pid・名前)
    pub listen: Option<(String, String)>,
    pub last_result: Option<String>,
}

/// PowerShell の出力 (`<鍵>=<値>` の行) を読む
pub fn parse_status(lines: &[String]) -> Status {
    let mut fields = BTreeMap::new();
    let mut task = TaskSeen::Unknown;
    let mut seen_task = false;
    let mut serve = Vec::new();
    let mut young = Vec::new();
    let mut old = Vec::new();
    let mut probe = Probe::None;
    let mut task_name = String::new();
    let (mut listen_pid, mut listen_name) = (None, String::new());
    let mut last_result = None;
    for l in lines {
        let Some((k, v)) = l.trim_end_matches('\r').split_once('=') else {
            continue;
        };
        match k {
            "task.name" => task_name = v.to_string(),
            "task" => {
                seen_task = true;
                task = match v {
                    "absent" => TaskSeen::Absent,
                    "present" => TaskSeen::Present(BTreeMap::new()),
                    _ => TaskSeen::Unknown,
                };
            }
            "task.lastresult" => last_result = Some(v.to_string()),
            "serve.pid" => serve.push(v.to_string()),
            "serve.young" => young.push(v.to_string()),
            "serve.old" => old.push(v.to_string()),
            "probe" => {
                probe = match v {
                    "cc-pages" => Probe::CcPages,
                    "other" => Probe::Other,
                    _ => Probe::None,
                }
            }
            "listen.pid" => listen_pid = Some(v.to_string()),
            "listen.name" => listen_name = v.to_string(),
            _ => {
                if let Some(f) = k.strip_prefix("task.") {
                    fields.insert(f.to_string(), v.to_string());
                }
            }
        }
    }
    if let TaskSeen::Present(m) = &mut task {
        *m = fields;
    }
    if !seen_task {
        task = TaskSeen::Unknown;
    }
    Status {
        task_name,
        task,
        serve,
        young,
        old,
        probe,
        listen: listen_pid.map(|p| (p, listen_name)),
        last_result,
    }
}

/// task の最後の結果の字 (10 進で出るので 16 進も添える。0x800710E0 は「動いているので新しいのを起こさなかった」で失敗ではない)
fn last_result_text(r: &str) -> String {
    match r.trim().parse::<i64>() {
        Ok(n) => format!("{n} (0x{:08X})", n as u32),
        Err(_) => r.to_string(),
    }
}

/// 行の一部 (exe・config.toml・task・serve・PATH ごとの文と種類と添える行)
#[derive(Debug)]
struct Part {
    text: String,
    kind: Kind,
    notes: Vec<String>,
}

impl Part {
    fn new(kind: Kind, text: impl Into<String>) -> Part {
        Part {
            text: text.into(),
            kind,
            notes: Vec::new(),
        }
    }

    fn note(mut self, n: impl Into<String>) -> Part {
        self.notes.push(n.into());
        self
    }
}

/// 締めの行の種類の重さ (重い方を行の種類にする)
fn weight(k: Kind) -> u8 {
    match k {
        Kind::Ok | Kind::Off => 0,
        Kind::Info => 1,
        Kind::Missing => 2,
        Kind::Fix => 3,
        Kind::Manual => 4,
        Kind::Failed => 5,
        Kind::Blocker => 6,
    }
}

/// 落とした zip と解いた中身の dir を、成否によらず消す
struct WorkDir(PathBuf);

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 止められた apply が残した作業の dir (`download-*`) のうち、古いものを消す
fn sweep_stale_work(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("download-") {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > STALE_WORK);
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// 落として確かめた結果
enum Got {
    Exe {
        bytes: Vec<u8>,
        sha: String,
    },
    /// Release が無い (HTTP 404)
    NotFound,
    Failed(Part),
}

/// exe の様子 (行の一部と、この apply で置いたか)
struct ExeState {
    part: Part,
    placed: bool,
    /// 固定した版 (固定していなければ None)
    version: Option<String>,
}

pub struct CcPages;

impl Step for CcPages {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "cc-pages",
            order: 99,
            title: "cc-pages を Release から入れ (dotfiles\\bin)、config.toml に port を書き、ログオンの task で cc-pages serve を常駐させる",
            gate: Gate::Tool("windowsCcPages"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let bin = join_segments(&ctx.roots.local_app_data, BIN_DIR_REL);
        let exe = bin.join(exe_name());
        let port = ctx.host.cc_pages_port;
        let shown_port = port.unwrap_or(CC_PAGES_PORT);
        let record_path = ctx.state_dir.join(RECORD);
        let mut rec = match Records::load_with(
            &record_path,
            "消してから流し直すと、置いてある cc-pages.exe は落とし直し、config.toml は置いた記録の無いものとして扱う (中身が違えば衝突)",
        ) {
            Ok(r) => r,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![Outcome::new(Kind::Failed, format!("cc-pages: {e}"))];
            }
        };
        let shell = find_powershell(ctx);

        ctx.say(format!("==> {}", exe.display()));
        let ex = exe_phase(ctx, mode, shell.as_deref(), &exe, &mut rec);
        ctx.say("");
        let cfg_path = config_path(ctx);
        ctx.say(format!("==> {}", cfg_path.display()));
        let (cfg, cfg_changed, cfg_rec_dirty) = config_phase(ctx, mode, port, &mut rec);
        if mode.writes()
            && let Err(e) = rec.save_if_changed()
        {
            ctx.say(format!(
                "!! 記録を書けない (次の apply で同じことをし直す): {} ({e})",
                record_path.display()
            ));
        }

        // exe があれば PATH・task・serve を揃える (この手順が置いて確かめた exe だけを常駐させる)
        let usable = placed_by_us(&exe, &rec);
        let will_place = !mode.writes()
            && matches!(ex.part.kind, Kind::Missing | Kind::Fix)
            && ex.version.is_some();
        // config.toml が衝突している (手で書いた addr が違う) 間は、serve がどの port で待ち受けるか分からないので、serve には触らない
        let hold_serve = cfg.kind == Kind::Manual;
        let mut parts: Vec<(&str, Part)> = vec![("exe", ex.part), ("config.toml", cfg)];
        if usable || will_place {
            ctx.say("");
            parts.push(("PATH", path_phase(ctx, mode, &bin)));
        }
        if usable {
            ctx.say("");
            ctx.say(format!("==> task と serve (http://localhost:{shown_port})"));
            // 起こし直すわけ (置いた exe より前に起こした serve が残っていれば、serve_phase が足す。前の apply が起こし直す前に落ちた・止め
            // られたときも、次の apply で起こし直す)
            let mut reasons = Vec::new();
            if ex.placed {
                reasons.push("exe を置き直した");
            }
            if cfg_changed {
                reasons.push("config.toml を替えた");
            }
            let s = serve_phase(
                ctx,
                mode,
                ServeIn {
                    shell: shell.as_deref(),
                    exe: &exe,
                    port: shown_port,
                    reasons: &reasons,
                    hold: hold_serve,
                },
            );
            parts.push(("task", s.task));
            parts.push(("serve", s.serve));
        } else {
            parts.push((
                "task・serve",
                Part::new(Kind::Info, "exe を置いてから揃える"),
            ));
        }
        let mut out = vec![summary(mode, ex.version.as_deref(), parts)];
        if !mode.writes() && out[0].kind == Kind::Ok && (cfg_rec_dirty || rec.would_save()) {
            out.push(super::record_update_outcome());
        }
        out
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        skip_if_all_ok_with_record(force, check_outcomes, &ctx.state_dir.join(RECORD))
    }
}

/// bin の exe が、この手順が置いて確かめた exe (記録の SHA-256 と同じ) か
fn placed_by_us(exe: &Path, rec: &Records) -> bool {
    match (fsutil::sha256_file(exe), rec.get(KEY_EXE)) {
        (Ok(have), Some(want)) => have == want,
        _ => false,
    }
}

/// 行の一部を 1 つの締めの行にする (種類は重い方。check・dry-run で apply が要るなら末尾に案内)
fn summary(mode: Mode, version: Option<&str>, parts: Vec<(&str, Part)>) -> Outcome {
    let kind = parts
        .iter()
        .map(|(_, p)| p.kind)
        .max_by_key(|k| weight(*k))
        .unwrap_or(Kind::Ok);
    let head = match version {
        Some(v) => format!("cc-pages v{v}"),
        None => "cc-pages (版を固定していない)".to_string(),
    };
    let body: Vec<String> = parts
        .iter()
        .map(|(label, p)| format!("{label}: {}", p.text))
        .collect();
    let mut text = format!("{head}: {}", body.join(" / "));
    if !mode.writes() && matches!(kind, Kind::Missing | Kind::Fix) {
        text.push_str(" → dotfiles apply で揃える");
    }
    if matches!(mode, Mode::DryRun { .. }) {
        text = format!("[dry-run] {text}");
    }
    let mut o = Outcome::new(kind, text);
    for (_, p) in parts {
        for n in p.notes {
            o = o.note(n);
        }
    }
    o
}

/// 固定した版の exe を置く (check・dry-run は様子を出すだけ)
fn exe_phase(
    ctx: &mut Ctx,
    mode: Mode,
    shell: Option<&Path>,
    exe: &Path,
    rec: &mut Records,
) -> ExeState {
    let pin_path = ctx.repo_path(PIN_REL);
    let pin = match std::fs::read_to_string(&pin_path)
        .map_err(|e| format!("読めない ({e})"))
        .and_then(|t| parse_pin(&t))
    {
        Ok(p) => p,
        Err(e) => {
            let why = format!("{} が {e}", pin_path.display());
            ctx.say(format!("!! {why}"));
            return ExeState {
                part: Part::new(Kind::Failed, why)
                    .note("clone が古ければ dotfiles --self-update apply で進める"),
                placed: false,
                version: None,
            };
        }
    };
    let have = fsutil::sha256_file(exe).ok();
    let kept = |rec: &Records| -> Option<String> {
        let h = have.as_deref()?;
        (rec.get(KEY_EXE) == Some(h)).then(|| rec.get(KEY_VERSION).unwrap_or("?").to_string())
    };
    let Some(version) = pin.version.clone() else {
        let mut part = Part::new(
            Kind::Info,
            format!(
                "版をまだ固定していない ({PIN_REL} の version が null。cc-pages の Release が出たら版と SHA-256 を書く)"
            ),
        );
        if let Some(v) = kept(rec) {
            part.text.push_str(&format!("。置いてある v{v} のまま"));
        }
        ctx.say(format!("· {}", part.text));
        return ExeState {
            part,
            placed: false,
            version: None,
        };
    };
    ctx.say(format!("固定した版: v{version} ({})", pin_path.display()));
    let arch = match arch(ctx.sys) {
        Ok(a) => a,
        Err(raw) => {
            let text =
                format!("この PC の CPU ({raw}) 向けの cc-pages の zip は無い (amd64・arm64 だけ)");
            ctx.say(format!("· {text}"));
            return ExeState {
                part: Part::new(Kind::Info, text),
                placed: false,
                version: Some(version),
            };
        }
    };
    let Some(want_zip) = pin.sha256.get(arch).cloned() else {
        let text = format!(
            "この CPU ({arch}) の zip の SHA-256 を {PIN_REL} に固定していない (Release に {} が出たら書く)",
            zip_name(arch)
        );
        ctx.say(format!("· {text}"));
        return ExeState {
            part: Part::new(Kind::Info, text),
            placed: false,
            version: Some(version),
        };
    };
    // 今の様子: 記録どおり (固定した版・CPU・zip を置いた exe のまま) か
    let recorded_same = rec.get(KEY_VERSION) == Some(version.as_str())
        && rec.get(KEY_ARCH) == Some(arch)
        && rec.get(KEY_ZIP) == Some(want_zip.as_str());
    let state: Result<(), (Kind, String)> = match &have {
        None => Err((Kind::Missing, "無い".to_string())),
        Some(h) if rec.get(KEY_EXE) != Some(h.as_str()) => Err((
            Kind::Fix,
            if rec.get(KEY_EXE).is_some() {
                "置いた記録と違う (手で替えた・ほかから置いた)".to_string()
            } else {
                "置いた記録が無い (dotfiles の外で置いた)".to_string()
            },
        )),
        Some(_) if !recorded_same => Err((
            Kind::Fix,
            format!(
                "固定した版でない (置いてあるのは v{})",
                rec.get(KEY_VERSION).unwrap_or("?")
            ),
        )),
        Some(_) => Ok(()),
    };
    let (kind, why) = match state {
        Ok(()) => {
            ctx.say(format!(
                "記録どおり: {} (v{version}・{arch})",
                exe.display()
            ));
            return ExeState {
                part: Part::new(Kind::Ok, format!("v{version} (記録どおり)")),
                placed: false,
                version: Some(version),
            };
        }
        Err(v) => v,
    };
    let url = zip_url(&version, arch);
    match mode {
        Mode::Check => {
            ctx.say(format!(
                "{why} → Release v{version} から落として置く (apply で): {}",
                exe.display()
            ));
            ExeState {
                part: Part::new(kind, format!("{why} → Release v{version} から置く")),
                placed: false,
                version: Some(version),
            }
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] 落とす: {url}"));
            ctx.say(format!(
                "[dry-run] SHA-256 ({want_zip}) を確かめて解き、cc-pages.exe --version が v{version} を名乗るのを確かめて置く: {}",
                exe.display()
            ));
            ExeState {
                part: Part::new(kind, format!("{why} → Release v{version} から置く")),
                placed: false,
                version: Some(version),
            }
        }
        Mode::Apply { .. } => {
            let Some(shell) = shell else {
                let text = "PowerShell が見つからない (pwsh・powershell) ので落とせない";
                ctx.say(format!("!! {text}"));
                return ExeState {
                    part: Part::new(Kind::Failed, text),
                    placed: false,
                    version: Some(version),
                };
            };
            match acquire(ctx, shell, &url, arch, &want_zip, &version) {
                Got::Exe { bytes, sha } => {
                    if let Err(e) = replace_file(&bytes, exe) {
                        let text = format!("{} を書けない ({e})", exe.display());
                        ctx.say(format!("!! {text}"));
                        return ExeState {
                            part: Part::new(Kind::Failed, text).note(
                                "置き場の権限を確かめて dotfiles apply --steps cc-pages を打ち直す",
                            ),
                            placed: false,
                            version: Some(version),
                        };
                    }
                    rec.set(KEY_VERSION, &version);
                    rec.set(KEY_ARCH, arch);
                    rec.set(KEY_ZIP, &want_zip);
                    rec.set(KEY_EXE, &sha);
                    ctx.say(format!(
                        "置きました: {} (v{version}・{arch})",
                        exe.display()
                    ));
                    ExeState {
                        part: Part::new(Kind::Ok, format!("Release v{version} から置いた")),
                        placed: true,
                        version: Some(version),
                    }
                }
                Got::NotFound => {
                    let mut text = format!(
                        "Release v{version} の {} が無い (HTTP 404。cc-pages の Release が出るまで待つ)",
                        zip_name(arch)
                    );
                    if let Some(v) = kept(rec) {
                        text.push_str(&format!("。置いてある v{v} のまま"));
                    }
                    ctx.say(format!("· {text}"));
                    ExeState {
                        part: Part::new(Kind::Info, text),
                        placed: false,
                        version: Some(version),
                    }
                }
                Got::Failed(part) => {
                    ctx.say(format!("!! {}", part.text));
                    ExeState {
                        part,
                        placed: false,
                        version: Some(version),
                    }
                }
            }
        }
    }
}

/// PowerShell で `SCRIPT` の動き `action` を流すコマンド (PSModulePath は外す。PowerShell 7 から起こした 5.1 が 7 の module を読まないように)
fn ps(shell: &Path, action: &str, secs: u64) -> CommandSpec {
    encoded_command(shell.to_path_buf(), SCRIPT, Duration::from_secs(secs))
        .env_remove("PSModulePath")
        .env(ENV_ACTION, action)
        .stdout_only()
}

/// PowerShell の出力の `error=` の行 (無ければ終わり方と出力)
fn ps_error(r: &crate::process::RunResult) -> String {
    r.output
        .iter()
        .find_map(|l| l.trim().strip_prefix("error=").map(str::to_string))
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| format!("{:?}: {}", r.exit, r.output.join(" / ")))
}

/// 固定した版の zip を落とし、SHA-256・解いた exe・`--version` を確かめる
fn acquire(
    ctx: &mut Ctx,
    shell: &Path,
    url: &str,
    arch: &str,
    want_zip: &str,
    version: &str,
) -> Got {
    let root = join_segments(&ctx.roots.local_app_data, WORK_REL);
    sweep_stale_work(&root);
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let work = root.join(format!("download-{}-{nanos}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&work) {
        return Got::Failed(Part::new(
            Kind::Failed,
            format!("落とす場所を作れない: {} ({e})", work.display()),
        ));
    }
    let _cleanup = WorkDir(work.clone());
    let name = zip_name(arch);
    let zip = work.join(&name);
    ctx.say(format!("+ 落とす: {url}"));
    let r = ctx.sys.run(
        &ps(shell, "download", DOWNLOAD_SECS)
            .env(ENV_URL, url)
            .env(ENV_OUT, &zip),
        &mut |_| {},
    );
    match classify(&r) {
        Fetch::Done => {}
        Fetch::NotFound => return Got::NotFound,
        Fetch::Failed(why) => {
            return Got::Failed(
                Part::new(
                    Kind::Failed,
                    format!("Release v{version} の {name} を落とせない ({why})"),
                )
                .note("github.com に届くか (ネットワーク・プロキシ) を確かめて dotfiles apply を打ち直す。置いてある exe はそのまま"),
            );
        }
    }
    let have = match fsutil::sha256_file(&zip) {
        Ok(h) => h,
        Err(e) => {
            return Got::Failed(Part::new(
                Kind::Failed,
                format!("落とした {name} が読めない ({e})"),
            ));
        }
    };
    if have != want_zip {
        return Got::Failed(
            Part::new(
                Kind::Failed,
                format!(
                    "落とした {name} の SHA-256 ({have}) が {PIN_REL} の値 ({want_zip}) と合わない。使わずに止めた"
                ),
            )
            .note(format!(
                "Release が差し替えられたか、{PIN_REL} の値の写し違い → Release の {name}.sha256 と見比べる。置いてある exe はそのまま"
            )),
        );
    }
    let dest = work.join("x");
    ctx.say(format!("SHA-256 が合う。解く: {}", dest.display()));
    let r = ctx.sys.run(
        &ps(shell, "expand", EXPAND_SECS)
            .env(ENV_ZIP, &zip)
            .env(ENV_DEST, &dest),
        &mut |_| {},
    );
    if r.code() != Some(0) {
        return Got::Failed(Part::new(
            Kind::Failed,
            format!("Release の {name} を解けない ({})", ps_error(&r)),
        ));
    }
    let new_exe = dest.join(exe_name());
    if !new_exe.is_file() {
        return Got::Failed(Part::new(
            Kind::Failed,
            format!("Release の {name} の直下に {} が無い", exe_name()),
        ));
    }
    let r = ctx.sys.run(
        &CommandSpec::new(&new_exe)
            .arg("--version")
            .stdout_only()
            .timeout(Duration::from_secs(QUICK_SECS)),
        &mut |_| {},
    );
    let out = r.output.join("\n");
    match &r.exit {
        Exit::Code(0) => {}
        Exit::SpawnFailed(e) => {
            return Got::Failed(
                Part::new(
                    Kind::Failed,
                    format!("{} を起こせない ({e})", new_exe.display()),
                )
                .note(LAUNCH_HINT),
            );
        }
        other => {
            return Got::Failed(
                Part::new(
                    Kind::Failed,
                    format!(
                        "{} --version が 0 で終わらない ({other:?}: {out})",
                        new_exe.display()
                    ),
                )
                .note(LAUNCH_HINT),
            );
        }
    }
    if !names_version(&out, version) {
        return Got::Failed(Part::new(
            Kind::Failed,
            format!(
                "Release v{version} の cc-pages.exe --version が v{version} を名乗らない (出力: {out})。使わずに止めた"
            ),
        ));
    }
    match std::fs::read(&new_exe) {
        Ok(bytes) => {
            let sha = fsutil::sha256_bytes(&bytes);
            ctx.say(format!("確かめた: {out}"));
            Got::Exe { bytes, sha }
        }
        Err(e) => Got::Failed(Part::new(
            Kind::Failed,
            format!("{} が読めない ({e})", new_exe.display()),
        )),
    }
}

/// config.toml を揃える (行の一部・この apply で替えたか・Check で記録だけ更新が必要か)
fn config_phase(
    ctx: &mut Ctx,
    mode: Mode,
    port: Option<u16>,
    rec: &mut Records,
) -> (Part, bool, bool) {
    let path = config_path(ctx);
    let shown = path.display().to_string();
    let bad = |e: Problem| match e {
        Problem::Directory => format!("{shown} がディレクトリ"),
        Problem::Unreadable(e) => format!("{shown} が読めない ({e})"),
    };
    let Some(port) = port else {
        // port を書かないホスト: 置かない。前にこの手順が置いたもの (記録と同じ中身) は消す
        let Some(recorded) = rec.get(KEY_CONFIG).map(str::to_string) else {
            return (unmanaged_config(ctx, &path), false, false);
        };
        return match deploy::judge_gone(&path, Some(recorded.as_str()), mode.force()) {
            Err(e) => (Part::new(Kind::Failed, bad(e)), false, false),
            Ok(Gone::Missing) => {
                if mode.writes() {
                    rec.remove(KEY_CONFIG);
                }
                (
                    Part::new(Kind::Ok, "置かない (port は既定の 7777)"),
                    false,
                    !mode.writes(),
                )
            }
            Ok(g @ (Gone::Remove | Gone::Force)) => match mode {
                Mode::Check => {
                    ctx.say(format!(
                        "前に置いた config.toml を消す (apply で。port を外した): {shown}"
                    ));
                    (
                        Part::new(Kind::Fix, "前に置いたものを消す (port を外した)"),
                        false,
                        false,
                    )
                }
                Mode::DryRun { .. } => {
                    let how = if g == Gone::Force {
                        "退避して消す"
                    } else {
                        "消す"
                    };
                    ctx.say(format!("[dry-run] {how}: {shown}"));
                    (
                        Part::new(Kind::Fix, "前に置いたものを消す (port を外した)"),
                        false,
                        false,
                    )
                }
                Mode::Apply { .. } => match deploy::remove(&path, g == Gone::Force) {
                    Ok(bak) => {
                        if let Some(b) = bak {
                            ctx.say(format!("退避しました: {}", b.display()));
                        }
                        rec.remove(KEY_CONFIG);
                        ctx.say(format!("消しました: {shown}"));
                        (
                            Part::new(Kind::Ok, "前に置いたものを消した (port は既定の 7777)"),
                            true,
                            false,
                        )
                    }
                    Err(e) => (
                        Part::new(Kind::Failed, format!("{shown} を消せない ({e})")),
                        false,
                        false,
                    ),
                },
            },
            Ok(Gone::Conflict) => {
                ctx.say(format!(
                    "!! 前に置いた後で変わった config.toml は消さない: {shown}"
                ));
                (
                    Part::new(
                        Kind::Manual,
                        "前に置いた後で変わっている (port を外したが消さない)",
                    )
                    .note(deploy::conflict_note("cc-pages", "中身を確かめて手で消す")),
                    false,
                    false,
                )
            }
        };
    };
    let want = config_text(port);
    let want_sha = fsutil::sha256_bytes(want.as_bytes());
    let addr = format!("addr = 127.0.0.1:{port}");
    let action = match deploy::judge(
        &path,
        &want_sha,
        rec.get(KEY_CONFIG),
        mode.force(),
        &deploy::never,
    ) {
        Ok(a) => a,
        Err(e) => return (Part::new(Kind::Failed, bad(e)), false, false),
    };
    match action {
        Action::Same => {
            let rec_diff = rec.get(KEY_CONFIG) != Some(want_sha.as_str());
            if mode.writes() {
                rec.set(KEY_CONFIG, &want_sha);
            }
            ctx.say(format!("同じ: {shown} ({addr})"));
            (
                Part::new(Kind::Ok, format!("{addr} (同じ)")),
                false,
                !mode.writes() && rec_diff,
            )
        }
        Action::Conflict => {
            ctx.say(format!(
                "!! 置いた記録の無い中身 (手で書いた・前に置いた後で変えた) なので書かない: {shown}"
            ));
            deploy::show_diff_bytes(ctx, &path, want.as_bytes(), "config.toml");
            (
                Part::new(
                    Kind::Manual,
                    format!("置いた記録の無い中身なので書かない ({addr} にしたい)"),
                )
                .note(deploy::conflict_note(
                    "cc-pages",
                    "手で書いた addr を残すならホストの値の [ccPages] port を合わせる",
                )),
                false,
                false,
            )
        }
        Action::Copy | Action::Update | Action::Replace | Action::Force => {
            let (kind, what) = match action {
                Action::Copy => (Kind::Missing, "無い"),
                Action::Force => (Kind::Fix, "置いた記録の無い中身 (--force で退避して上書き)"),
                _ => (Kind::Fix, "前に置いた中身と違う (port を替えた)"),
            };
            match mode {
                Mode::Check => {
                    ctx.say(format!("{what} → {addr} を書く (apply で): {shown}"));
                    (
                        Part::new(kind, format!("{what} → {addr} を書く")),
                        false,
                        false,
                    )
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!("[dry-run] {addr} を書く ({what}): {shown}"));
                    (
                        Part::new(kind, format!("{what} → {addr} を書く")),
                        false,
                        false,
                    )
                }
                Mode::Apply { .. } => {
                    match deploy::write(&path, want.as_bytes(), action == Action::Force) {
                        Ok(bak) => {
                            if let Some(b) = bak {
                                ctx.say(format!("退避しました: {}", b.display()));
                            }
                            rec.set(KEY_CONFIG, &want_sha);
                            ctx.say(format!("書きました: {shown} ({addr})"));
                            (Part::new(Kind::Ok, format!("{addr} を書いた")), true, false)
                        }
                        Err(e) => (
                            Part::new(Kind::Failed, format!("{shown} を書けない ({e})")),
                            false,
                            false,
                        ),
                    }
                }
            }
        }
    }
}

/// port を書かないホストで、この手順が置いていない config.toml (手で書いたもの) があれば、addr が既定の 7777 と違わないかを見る (触らない)
fn unmanaged_config(ctx: &mut Ctx, path: &Path) -> Part {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Part::new(Kind::Ok, "置かない (port は既定の 7777)");
    };
    let addr = text
        .parse::<toml::Table>()
        .ok()
        .and_then(|t| t.get("addr").and_then(|v| v.as_str()).map(str::to_string));
    // 比べるのは port だけ (`0.0.0.0:7777` のように bind 先だけを替えた addr は、リンクの port が合うので知らせない)
    let port_of = |a: &str| a.rsplit_once(':').map(|(_, p)| p.to_string());
    match addr {
        Some(a) if port_of(&a) != Some(CC_PAGES_PORT.to_string()) => {
            ctx.say(format!(
                "!! 手で書いた config.toml の addr ({a}) が、status line と footer の規則の port ({CC_PAGES_PORT}) と違う: {}",
                path.display()
            ));
            Part::new(
                Kind::Manual,
                format!("手で書いた addr ({a}) が status line と footer の port ({CC_PAGES_PORT}) と違う"),
            )
            .note("ホストの値の [ccPages] port にその port を書く (dotfiles が config.toml を持つ。手で書いたものは退けてから apply)")
        }
        _ => {
            ctx.say(format!(
                "手で書いた config.toml がある (dotfiles は触らない): {}",
                path.display()
            ));
            Part::new(Kind::Ok, "置かない (手で書いたものがあり、触らない)")
        }
    }
}

/// 置き場をユーザーの PATH の末尾に足す
fn path_phase(ctx: &mut Ctx, mode: Mode, bin: &Path) -> Part {
    match sync_user_path(ctx, mode, bin) {
        Ok(PathState::Listed) => Part::new(Kind::Ok, "入っている"),
        Ok(PathState::ToAdd) => Part::new(Kind::Missing, "足す").note(format!(
            "置き場 {} をユーザーの PATH の末尾に足す (値の型と、ほかの要素の %VAR% の書き方は変えない)",
            bin.display()
        )),
        Ok(PathState::Added) => Part::new(Kind::Ok, "足した").note(
            "PATH は新しい端末から効く。herdr-app とその中の端末・動いている Claude Code には効かない (status line の 📄top も出ない) ので、herdr-app を上げ直す",
        ),
        Err(e) => {
            ctx.say(format!("!! {e}"));
            Part::new(Kind::Failed, "確かめられない").note(e)
        }
    }
}

/// task と serve の様子を読む
fn read_status(ctx: &mut Ctx, shell: &Path, exe: &Path, port: u16) -> Result<Status, String> {
    let r = ctx.sys.run(
        &ps(shell, "status", PS_SECS)
            .env(ENV_TASK_PATH, TASK_PATH)
            .env(ENV_TASK_PREFIX, TASK_PREFIX)
            .env(ENV_EXE, exe)
            .env(ENV_PORT, port.to_string())
            .env(ENV_YOUNG, YOUNG_SECS.to_string()),
        &mut |_| {},
    );
    if r.code() != Some(0) {
        return Err(format!("task と serve の様子を読めない ({})", ps_error(&r)));
    }
    Ok(parse_status(&r.output))
}

/// `http://127.0.0.1:<port>/` に答えたのが、置き場の exe の serve か
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 置き場の exe の serve が答える
    Ours,
    /// 別のものが port を持つ (cc-pages でないもの・WSL の cc-pages を出す wslrelay・ほかの場所の cc-pages・HTTP で答えないもの)
    Taken,
    /// 何も答えない (置き場の exe の serve が待ち受けていて答えないときも)
    None,
}

/// status の出力から、答えたのが置き場の exe の serve かを決める。port で待ち受けている process (`Get-NetTCPConnection`) が読めれば、
/// その pid が serve の process かで決める (一覧の字が変わった版の cc-pages でも自分の serve と分かり、HTTP で答えないものが port を持つのも
/// 別のものと分かる)。読めなければ答えの字で決める (cc-pages の一覧が返り、serve が動いていれば自分のもの)
pub fn answer(st: &Status) -> Answer {
    match &st.listen {
        Some((pid, _)) if !st.serve.contains(pid) => Answer::Taken,
        Some(_) => {
            if st.probe == Probe::None {
                Answer::None
            } else {
                Answer::Ours
            }
        }
        None => match st.probe {
            Probe::None => Answer::None,
            Probe::Other => Answer::Taken,
            Probe::CcPages => {
                if st.serve.is_empty() {
                    Answer::Taken
                } else {
                    Answer::Ours
                }
            }
        },
    }
}

/// port を別のものが持っているときの行
fn taken(port: u16, st: &Status) -> Part {
    let who = match &st.listen {
        Some((pid, name)) if !name.is_empty() => format!("{name} (pid {pid})"),
        Some((pid, _)) => format!("pid {pid}"),
        None => "別のもの".to_string(),
    };
    let text = if st.probe == Probe::CcPages {
        format!("port {port} で、この手順の serve でない cc-pages ({who}) が答えている")
    } else {
        format!("port {port} を cc-pages でないもの ({who}) が使っている")
    };
    let mut p = Part::new(Kind::Manual, text)
    .note(
        "ホストの値に [ccPages] port = <空いている port> を書き、dotfiles apply を打ち直す (status line と footer の規則も同じ port になる)",
    );
    if st
        .listen
        .as_ref()
        .is_some_and(|(_, n)| n.eq_ignore_ascii_case("wslrelay"))
    {
        p = p.note("wslrelay は WSL の中で待ち受けている port を Windows の localhost に出すもの。WSL の cc-pages と同じ port にしない");
    }
    p
}

/// serve_phase に渡すもの
struct ServeIn<'a> {
    shell: Option<&'a Path>,
    exe: &'a Path,
    port: u16,
    /// この apply で起こし直すわけ (exe を置き直した・config.toml を替えた)
    reasons: &'a [&'a str],
    /// config.toml が衝突している (serve には触らない)
    hold: bool,
}

/// serve_phase の結果 (締めの行の task と serve の一部)
struct ServeOut {
    task: Part,
    serve: Part,
}

impl ServeOut {
    fn new(task: Part, serve: Part) -> ServeOut {
        ServeOut { task, serve }
    }
}

/// task と serve を揃える
fn serve_phase(ctx: &mut Ctx, mode: Mode, inp: ServeIn) -> ServeOut {
    let ServeIn {
        shell,
        exe,
        port,
        reasons,
        hold,
    } = inp;
    let url = format!("http://localhost:{port}");
    let failed = |ctx: &mut Ctx, text: String| {
        ctx.say(format!("!! {text}"));
        ServeOut::new(
            Part::new(Kind::Failed, text),
            Part::new(Kind::Failed, "確かめられない"),
        )
    };
    let Some(shell) = shell else {
        return failed(
            ctx,
            "PowerShell が見つからない (pwsh・powershell) ので確かめられない".to_string(),
        );
    };
    let execute = conhost(ctx.sys);
    let arguments = match task_arguments(exe) {
        Ok(a) => a,
        Err(e) => return failed(ctx, e),
    };
    let st = match read_status(ctx, shell, exe, port) {
        Ok(s) => s,
        Err(e) => return failed(ctx, e),
    };
    let want = want_task(&execute.to_string_lossy(), &arguments);
    let name = if st.task_name.is_empty() {
        format!("{TASK_PREFIX}<SID>")
    } else {
        st.task_name.clone()
    };
    // task の様子: None は揃っている、Some は置く・置き直すわけ
    let todo: Option<(Kind, String)> = match &st.task {
        TaskSeen::Unknown => {
            return failed(
                ctx,
                "ScheduledTasks の module が無く、task を読めない (Windows の PowerShell の module)"
                    .to_string(),
            );
        }
        TaskSeen::Absent => Some((Kind::Missing, "無い".to_string())),
        TaskSeen::Present(have) => {
            let diff = task_diff(have, &want);
            (!diff.is_empty()).then(|| (Kind::Fix, format!("形が違う ({})", diff.join("・"))))
        }
    };
    let ans = answer(&st);
    let running = !st.serve.is_empty();
    // 前の exe の serve (置き場の exe を書いたより前に作られた) は、若くても起動中とみなさない
    let starting = st.young.iter().any(|p| !st.old.contains(p));
    let pids = st.serve.join("・");
    let mut reasons: Vec<String> = reasons.iter().map(|s| s.to_string()).collect();
    if !st.old.is_empty() && !reasons.iter().any(|r| r == "exe を置き直した") {
        reasons.push(format!(
            "置いた exe より前に起こした serve (pid {}) が動いている",
            st.old.join("・")
        ));
    }
    ctx.say(format!(
        "task: {name} ({})",
        match &todo {
            None => "揃っている".to_string(),
            Some((_, why)) => why.clone(),
        }
    ));
    ctx.say(format!(
        "serve: {} (process: {})",
        match (ans, st.probe) {
            (Answer::Ours, _) => format!("{url} で答える"),
            (Answer::Taken, Probe::CcPages) => {
                format!("{url} で、この手順の serve でない cc-pages が答える")
            }
            (Answer::Taken, _) => format!("{url} を別のものが使っている"),
            (Answer::None, _) => format!("{url} で答えない"),
        },
        if running { pids.as_str() } else { "無い" }
    ));
    let starting_part = || {
        Part::new(
            Kind::Info,
            format!(
                "起動中 (pid {pids}。待ち受ける前に会話の記録を読んでいる) → 少し後で dotfiles check --steps cc-pages"
            ),
        )
    };
    let hold_part = || {
        Part::new(
            Kind::Info,
            "config.toml が揃っていないので触らない (待ち受ける port が決まらない)",
        )
    };
    match mode {
        Mode::Check | Mode::DryRun { .. } => {
            let dry = matches!(mode, Mode::DryRun { .. });
            let task = match &todo {
                None => Part::new(Kind::Ok, "揃っている"),
                Some((k, why)) => {
                    if dry {
                        ctx.say(format!(
                            "[dry-run] task を置く: {name} ({} {arguments})",
                            execute.display()
                        ));
                    }
                    Part::new(*k, format!("{why} → 置く"))
                }
            };
            let serve = if ans == Answer::Taken {
                taken(port, &st)
            } else if hold {
                hold_part()
            } else if ans == Answer::Ours && reasons.is_empty() {
                Part::new(Kind::Ok, format!("{url} で答える"))
            } else if ans == Answer::Ours {
                if dry {
                    ctx.say(format!(
                        "[dry-run] serve を止めて起こし直す ({})",
                        reasons.join("・")
                    ));
                }
                Part::new(Kind::Fix, format!("{} → 起こし直す", reasons.join("・")))
            } else if running && starting {
                starting_part()
            } else {
                if dry {
                    ctx.say(format!("[dry-run] task を起こし、{url} が答えるのを待つ"));
                }
                if running {
                    Part::new(
                        Kind::Fix,
                        format!("動いているが答えない (pid {pids}) → 起こし直す"),
                    )
                } else {
                    Part::new(Kind::Missing, "動いていない → 起こす")
                }
            };
            ServeOut::new(task, serve)
        }
        Mode::Apply { .. } => {
            let mut task = Part::new(Kind::Ok, "揃っている");
            let mut registered = false;
            if let Some((_, why)) = &todo {
                let r = ctx.sys.run(
                    &ps(shell, "register", PS_SECS)
                        .env(ENV_TASK_PATH, TASK_PATH)
                        .env(ENV_TASK_PREFIX, TASK_PREFIX)
                        .env(ENV_EXECUTE, &execute)
                        .env(ENV_ARGUMENTS, &arguments)
                        .env(ENV_DESCRIPTION, TASK_DESCRIPTION),
                    &mut |_| {},
                );
                if r.code() != Some(0) {
                    let text = format!("task を置けない ({})", ps_error(&r));
                    ctx.say(format!("!! {text}"));
                    return ServeOut::new(
                        Part::new(Kind::Failed, text),
                        Part::new(Kind::Failed, "起こせない (task が無い)"),
                    );
                }
                ctx.say(format!("task を置きました: {name} ({why})"));
                task = Part::new(Kind::Ok, format!("置いた ({why})"));
                registered = true;
            }
            if ans == Answer::Taken {
                ctx.say(format!(
                    "!! port {port} を別のものが使っているので、serve を起こさない"
                ));
                return ServeOut::new(task, taken(port, &st));
            }
            if hold {
                ctx.say("!! config.toml が揃っていないので、serve には触らない");
                return ServeOut::new(task, hold_part());
            }
            let mut why = reasons.clone();
            if registered {
                why.push("task を置き直した".to_string());
            }
            if running && ans == Answer::None && !starting {
                why.push("動いているが答えない".to_string());
            }
            if running && why.is_empty() {
                return ServeOut::new(
                    task,
                    if ans == Answer::Ours {
                        Part::new(Kind::Ok, format!("{url} で答える"))
                    } else {
                        starting_part()
                    },
                );
            }
            if running {
                ctx.say(format!("serve を止める (pid {pids}。{})", why.join("・")));
                let r = ctx
                    .sys
                    .run(&ps(shell, "stop", PS_SECS).env(ENV_EXE, exe), &mut |_| {});
                if r.code() != Some(0) {
                    let text = format!("serve を止められない ({})", ps_error(&r));
                    ctx.say(format!("!! {text}"));
                    return ServeOut::new(
                        task,
                        Part::new(Kind::Failed, text)
                            .note("動いている cc-pages.exe serve をタスク マネージャーで終えてから dotfiles apply --steps cc-pages を打ち直す"),
                    );
                }
                sweep_moved_exe(exe);
            }
            ctx.say(format!(
                "task を起こし、{url} が答えるのを待つ (最大 {WAIT_SECS} 秒)"
            ));
            let r = ctx.sys.run(
                &ps(shell, "start", PS_SECS)
                    .env(ENV_TASK_PATH, TASK_PATH)
                    .env(ENV_TASK_PREFIX, TASK_PREFIX)
                    .env(ENV_EXE, exe)
                    .env(ENV_PORT, port.to_string())
                    .env(ENV_WAIT, WAIT_SECS.to_string())
                    .env(ENV_YOUNG, YOUNG_SECS.to_string()),
                &mut |_| {},
            );
            if r.code() != Some(0) {
                let text = format!("task を起こせない ({})", ps_error(&r));
                ctx.say(format!("!! {text}"));
                return ServeOut::new(task, Part::new(Kind::Failed, text));
            }
            let after = parse_status(&r.output);
            let did = if running {
                "起こし直した"
            } else {
                "起こした"
            };
            let serve = match answer(&after) {
                Answer::Ours => {
                    ctx.say(format!("{did}: {url} が答える"));
                    Part::new(Kind::Ok, format!("{did} ({url} で答える)"))
                }
                Answer::Taken => taken(port, &after),
                Answer::None if !after.serve.is_empty() => {
                    let text = format!(
                        "{did} (pid {}。{WAIT_SECS} 秒のうちには答えなかった。待ち受ける前に会話の記録を読んでいる) → 少し後で dotfiles check --steps cc-pages",
                        after.serve.join("・")
                    );
                    ctx.say(format!("· {text}"));
                    Part::new(Kind::Info, text)
                }
                Answer::None => {
                    let result = after
                        .last_result
                        .as_deref()
                        .map(last_result_text)
                        .unwrap_or_else(|| "読めない".to_string());
                    let text = format!(
                        "task を起こしたが serve が動いていない ({url} が答えない。task の最後の結果 {result})"
                    );
                    ctx.say(format!("!! {text}"));
                    Part::new(Kind::Failed, text)
                        .note(format!(
                            "手で起こして誤りを見る: & '{}' serve (port の衝突・config.toml の誤りなら、ここに出る)",
                            super::ps1::ps_quote(&exe.to_string_lossy())
                        ))
                        .note(LAUNCH_HINT)
                }
            };
            ServeOut::new(task, serve)
        }
    }
}

/// 動いていて消せずに退けた exe の写し (`cc-pages.exe.old-*`) を、serve を止めた後に消す (消せなければ次に置くときに消す)
fn sweep_moved_exe(exe: &Path) {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name()) else {
        return;
    };
    let prefix = format!("{}.old-", name.to_string_lossy());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests;
