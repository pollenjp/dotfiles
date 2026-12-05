<#
.SYNOPSIS
Windows の既定の文字コード (システム ロケールの ACP・OEMCP・MACCP) を UTF-8 (65001) にする (UAC の確認が 1 回出る。効くのは再起動の後)。

.DESCRIPTION
dotfiles の win/utf8-locale/Set-Utf8Locale.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の Set-Utf8Locale
から呼ぶ (win/README.md の「UTF-8 の既定の文字コード」)。runner の手順 utf8-locale が流す (道具の switch windowsUtf8Locale)。

Windows の「地域」→「管理」→「システム ロケールの変更」の「ベータ: ワールドワイド言語サポートで Unicode UTF-8 を使用」と同じことをする:
HKLM\SYSTEM\CurrentControlSet\Control\Nls\CodePage の ACP・OEMCP・MACCP を 65001 にする。

  - 書くのは HKLM なので、管理者の権限で書く。System32 の Windows PowerShell を UAC で昇格させ (確認が 1 回出る)、その中で 3 つの値を書く。
    普段のアカウントが管理者でない PC では、UAC で管理者の資格情報を入れる (書くのは PC 全体の値なので、どのアカウントで昇格してもよい)
  - 効くのは Windows を再起動した後。この script は再起動しない (「再起動で効く」と出す。runner も再起動しない)
  - 書く前の値を %LOCALAPPDATA%\dotfiles\state\utf8-locale.previous.json に残す (初めて書くときだけ。戻すときの値。win/README.md の戻し方)
  - 3 つの値が 65001 で、今動いている既定の文字コード (GetACP) が 65001 でなければ、再起動を待っている (「再起動で効く」と出して終了コード 0)

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Check
今の値を出すだけで、何も変えない。揃っていれば (再起動を待っているときも) 終了コード 0、差があれば 1、確かめられなければ 2。

.PARAMETER StateDir
書く前の値を残すディレクトリ。既定は %LOCALAPPDATA%\dotfiles\state。
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [string]$StateDir = ''
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Set-Utf8Locale.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 既定の文字コードの値を持つ鍵と、揃える値の名前
function Get-Utf8LocaleKey { 'HKLM:\SYSTEM\CurrentControlSet\Control\Nls\CodePage' }
function Get-Utf8LocaleNames { @('ACP', 'OEMCP', 'MACCP') }

# 状態。Ok (3 つとも 65001 で、今動いているのも 65001)・Pending (3 つとも 65001 だが、今動いているのは違う。再起動を待っている)・Diff (どれかが
# 65001 でない)・Unknown (読めない)。$Values は名前 → 値の字 (読めなければ $null)、$RunningAcp は今の GetACP ($null は分からない)
function Get-Utf8LocaleStatus {
    param([hashtable]$Values, $RunningAcp)
    $names = Get-Utf8LocaleNames
    if (@($names | Where-Object { $null -eq $Values[$_] }).Count -eq $names.Count) { return 'Unknown' }
    if (@($names | Where-Object { "$($Values[$_])" -ne '65001' }).Count -gt 0) { return 'Diff' }
    if ($null -ne $RunningAcp -and [int]$RunningAcp -ne 65001) { return 'Pending' }
    'Ok'
}

# 終了コード
function Get-Utf8LocaleExitCode {
    param([string]$Status)
    switch ($Status) {
        'Ok' { return 0 }
        'Pending' { return 0 }
        'Diff' { return 1 }
    }
    2
}

# 書く前の値を残す JSON (戻すときの値)。値の無いものは null
function ConvertTo-Utf8LocalePrevious {
    param([hashtable]$Values, [string]$SavedAt)
    $o = [ordered]@{}
    foreach ($n in (Get-Utf8LocaleNames)) { $o[$n] = $Values[$n] }
    $o['savedAt'] = $SavedAt
    $o | ConvertTo-Json -Compress
}

# 昇格した Windows PowerShell に打たせる本文 (3 つの値を 65001 にする。落ちたら終了コード 1)
function Get-Utf8LocaleWriteScript {
    $key = Get-Utf8LocaleKey
    $names = (Get-Utf8LocaleNames | ForEach-Object { "'$_'" }) -join ', '
    @"
`$ErrorActionPreference = 'Stop'
try {
    foreach (`$n in @($names)) { Set-ItemProperty -LiteralPath '$key' -Name `$n -Value '65001' }
    exit 0
} catch {
    exit 1
}
"@
}

# 状態の表の行 (Text と、直すことがあるかの Warn)
function Format-Utf8LocaleState {
    param([hashtable]$Values, $RunningAcp, [string]$Status)
    [pscustomobject]@{ Text = '既定の文字コード (システム ロケール。UTF-8 (65001) にする)'; Warn = $false }
    foreach ($n in (Get-Utf8LocaleNames)) {
        $v = $Values[$n]
        if ($null -eq $v) {
            [pscustomobject]@{ Text = "⚠ $($n.PadRight(5)) : 読めない"; Warn = $true }
        } elseif ("$v" -eq '65001') {
            [pscustomobject]@{ Text = "  $($n.PadRight(5)) : 65001"; Warn = $false }
        } else {
            [pscustomobject]@{ Text = "⚠ $($n.PadRight(5)) : $v → 65001 にする (UAC の確認が出る)"; Warn = $true }
        }
    }
    $running = if ($null -eq $RunningAcp) { '分からない' } else { "$RunningAcp" }
    $warn = $Status -eq 'Pending'
    $mark = if ($warn) { '⚠' } else { ' ' }
    [pscustomobject]@{ Text = "$mark 今動いている ACP : $running"; Warn = $warn }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# 3 つの値 (名前 → 値の字。読めなければ $null)
function Get-Utf8LocaleValues {
    $values = @{}
    foreach ($n in (Get-Utf8LocaleNames)) {
        try {
            $values[$n] = "$((Get-ItemProperty -LiteralPath (Get-Utf8LocaleKey) -Name $n -ErrorAction Stop).$n)"
        } catch {
            $values[$n] = $null
        }
    }
    $values
}

# 今動いている既定の文字コード (GetACP)。分からなければ $null
function Get-Utf8LocaleRunningAcp {
    try {
        if (-not ('DotfilesUtf8.Native' -as [type])) {
            Add-Type -Namespace DotfilesUtf8 -Name Native -ErrorAction Stop -MemberDefinition @'
[DllImport("kernel32.dll")]
public static extern uint GetACP();
'@
        }
        [int][DotfilesUtf8.Native]::GetACP()
    } catch {
        $null
    }
}

# PowerShell の本文を -EncodedCommand に渡す形 (UTF-16LE の base64) にする
function ConvertTo-EncodedCommand {
    param([string]$Script)
    [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Script))
}

# 本文を、UAC で昇格した System32 の Windows PowerShell で流して終わるのを待つ。終了コードを返す (UAC で断った・出せなければ例外)
function Invoke-Utf8LocaleElevated {
    param([string]$Script)
    $shell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
    $arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-EncodedCommand', (ConvertTo-EncodedCommand -Script $Script))
    $p = Start-Process -FilePath $shell -ArgumentList $arguments -Verb RunAs -Wait -PassThru -ErrorAction Stop
    $p.ExitCode
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-Utf8LocaleState {
    param([hashtable]$Values, $RunningAcp, [string]$Status)
    foreach ($row in (Format-Utf8LocaleState -Values $Values -RunningAcp $RunningAcp -Status $Status)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# 再起動で効くと知らせる行 (runner はこの字の「再起動で効く」を読む)
function Write-Utf8LocaleReboot {
    Write-Host '再起動で効く: 既定の文字コードは、Windows を再起動すると UTF-8 になる (この script も runner も再起動しない)'
}

# UTF-8 にした後の Windows PowerShell 5.1 の言語の知らせ (5.1 のコンソールのホストは、コンソールの文字コードで出せない言語を英語に替える。
# 日本語は CP932 のコンソールでしか出せないと見るので、既定の文字コードが 65001 になると英語になる)
function Write-Utf8LocaleConsoleNote {
    Write-Host 'Windows PowerShell 5.1 のメッセージと UI カルチャは英語になる (コンソールの文字コードが 65001 になるため。画面・PowerShell 7・日付と時刻の形式は日本語のまま。win/README.md の「UTF-8 の既定の文字コード」)'
}

function Invoke-SetUtf8Locale {
    param([switch]$Check, [string]$StateDir)
    if (-not $StateDir) { $StateDir = "$env:LOCALAPPDATA\dotfiles\state" }
    $values = Get-Utf8LocaleValues
    $running = Get-Utf8LocaleRunningAcp
    $status = Get-Utf8LocaleStatus -Values $values -RunningAcp $running
    Write-Utf8LocaleState -Values $values -RunningAcp $running -Status $status
    switch ($status) {
        'Ok' { Write-Host '揃っている'; return 0 }
        'Pending' { Write-Utf8LocaleReboot; Write-Host '揃っている (再起動を待っている)'; return 0 }
        'Unknown' {
            Write-Host '⚠️ 既定の文字コードを読めない → ※ の手順で直す ⚠️' -ForegroundColor Yellow
            Write-Host "※ Get-ItemProperty '$(Get-Utf8LocaleKey)' を打って、答えるかを確かめる"
            return 2
        }
    }
    if ($Check) {
        Write-Host '⚠️ 既定の文字コードが UTF-8 でない → Set-Utf8Locale で揃える (UAC の確認が出て、効くのは再起動の後) ⚠️' -ForegroundColor Yellow
        return 1
    }

    # 書く前の値を残す (初めて書くときだけ。前に残した値は、戻すときの元の値なので上書きしない)
    $previous = Join-Path $StateDir 'utf8-locale.previous.json'
    if (-not (Test-Path -LiteralPath $previous)) {
        New-Item -ItemType Directory -Force -Path $StateDir | Out-Null
        Set-Content -LiteralPath $previous -Value (ConvertTo-Utf8LocalePrevious -Values $values -SavedAt ((Get-Date).ToString('o'))) -Encoding utf8
        Write-Host "書く前の値を残した: $previous"
    }
    Write-Host 'UAC で管理者の Windows PowerShell を起動して、ACP・OEMCP・MACCP を 65001 にする。Windows のデスクトップに UAC の確認が出たら「はい」を押す'
    try {
        $code = Invoke-Utf8LocaleElevated -Script (Get-Utf8LocaleWriteScript)
        if ($code -ne 0) { Write-Host "  管理者の PowerShell が落ちた (終了コード $code)" }
    } catch {
        Write-Host "  管理者で起動できなかった (UAC で断った?): $($_.Exception.Message)"
    }

    # 書けたかを読み直して確かめる
    Write-Host ''
    $after = Get-Utf8LocaleValues
    $afterStatus = Get-Utf8LocaleStatus -Values $after -RunningAcp $running
    Write-Utf8LocaleState -Values $after -RunningAcp $running -Status $afterStatus
    if ($afterStatus -in @('Ok', 'Pending')) {
        if ($afterStatus -eq 'Pending') { Write-Utf8LocaleReboot }
        Write-Utf8LocaleConsoleNote
        Write-Host '揃えた'
        return 0
    }
    Write-Host '揃わなかった。UAC の確認で「はい」を押したかを確かめて、Set-Utf8Locale を打ち直す'
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える (受け止めないと exit まで届かない)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-SetUtf8Locale -Check:$Check -StateDir $StateDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
