<#
.SYNOPSIS
このユーザーの言語の一覧の日本語の入力方式 (InputMethodTips) を、Google 日本語入力だけにする (Microsoft IME を外す)。

.DESCRIPTION
dotfiles の win/google-japanese-input/Set-GoogleImeOnly.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の
Set-GoogleImeOnly から呼ぶ (win/README.md の「Microsoft IME を外す」)。runner の手順 google-ime-only が流す (道具の switch windowsGoogleImeOnly。
Google 日本語入力を入れる google-ime-install・設定を置く google-ime の後)。

  - 言語の一覧 (Get-WinUserLanguageList) の日本語 (ja) の InputMethodTips を、Google 日本語入力の 1 つだけにする (Set-WinUserLanguageList)。
    ほかの言語・並び・日本語のほかの値には触らない
  - Google 日本語入力が入っていなければ (TIP が HKLM に登録されていない)、外さない (日本語を打てなくなるため)
  - 言語の一覧に日本語が無ければ、何もしない (日本語を足しはしない)
  - Get-WinUserLanguageList と Set-WinUserLanguageList は Windows PowerShell 5.1 の International の module なので、PowerShell 7 から打った
    ときは System32 の Windows PowerShell に打たせる。このユーザーの設定 (HKCU) なので、管理者の権限は要らない

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Check
今の状態を出すだけで、何も変えない。揃っていれば終了コード 0、差があれば 1、確かめられなければ 2。
#>
[CmdletBinding()]
param(
    [switch]$Check
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Set-GoogleImeOnly.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# Google 日本語入力の TIP (言語 0411・TSF の text service の CLSID・profile の GUID。Mozc の src/win32/base/tsf_profile.cc の値)
function Get-GoogleImeTip {
    '0411:{D5A86FD5-5308-47EA-AD16-9C4EB160EC3C}{773EB24E-CA1D-4B1B-B420-FA985BB0B80D}'
}

# Google 日本語入力が入っているかを見る、TIP の profile の登録の鍵 (HKLM。読むのに管理者の権限は要らない)
function Get-GoogleImeProfileKey {
    'HKLM:\SOFTWARE\Microsoft\CTF\TIP\{D5A86FD5-5308-47EA-AD16-9C4EB160EC3C}\LanguageProfile\0x00000411\{773EB24E-CA1D-4B1B-B420-FA985BB0B80D}'
}

# 表に出す TIP の名前
function Get-ImeTipName {
    param([string]$Tip)
    switch ($Tip.ToUpperInvariant()) {
        '0411:{D5A86FD5-5308-47EA-AD16-9C4EB160EC3C}{773EB24E-CA1D-4B1B-B420-FA985BB0B80D}' { return 'Google 日本語入力' }
        '0411:{03B5835F-F03C-411B-9CE2-AA23E1171E36}{A76C93D9-5523-4E90-AAFA-4DB112F9AC76}' { return 'Microsoft IME' }
        '0411:00000411' { return '日本語のキーボード (IME なし)' }
    }
    $Tip
}

# Get-WinUserLanguageList を 1 つ 1 行にした字 ("<LanguageTag><TAB><TIP>,<TIP>…") を読む
function ConvertFrom-ImeLanguageLines {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        $fields = "$line".TrimEnd("`r").Split("`t")
        if ($fields.Count -lt 2 -or -not $fields[0]) { continue }
        [pscustomobject]@{
            LanguageTag = $fields[0]
            Tips        = @($fields[1].Split(',') | Where-Object { $_ })
        }
    }
}

# 日本語の言語 (LanguageTag が ja か ja-JP) の最初のもの。無ければ $null
function Select-JapaneseLanguage {
    param([object[]]$Languages)
    foreach ($l in @($Languages | Where-Object { $_ })) {
        if ("$($l.LanguageTag)" -match '^(?i)ja(-JP)?$') { return $l }
    }
    $null
}

# 状態。NoJapanese (日本語が無い。何もしない)・NoGoogle (Google 日本語入力が入っていない。外さない)・Ok (Google 日本語入力だけ)・
# Diff (ほかの入力方式がある・Google 日本語入力が一覧に無い)
function Get-ImeStatus {
    param($Japanese, [bool]$GoogleInstalled)
    if (-not $Japanese) { return 'NoJapanese' }
    $google = Get-GoogleImeTip
    $tips = @($Japanese.Tips)
    if ($tips.Count -eq 1 -and $tips[0] -ieq $google) { return 'Ok' }
    if (-not $GoogleInstalled) { return 'NoGoogle' }
    'Diff'
}

# 終了コード。揃っている・日本語が無いなら 0、差があれば 1
function Get-ImeExitCode {
    param([string]$Status)
    if ($Status -in @('Ok', 'NoJapanese')) { return 0 }
    1
}

# 状態の表の行 (Text と、直すことがあるかの Warn)
function Format-ImeState {
    param($Japanese, [bool]$GoogleInstalled, [string]$Status)
    [pscustomobject]@{ Text = '日本語の入力方式 (Google 日本語入力だけにする)'; Warn = $false }
    $installed = if ($GoogleInstalled) { '入っている' } else { '入っていない' }
    [pscustomobject]@{ Text = "  Google 日本語入力 : $installed"; Warn = (-not $GoogleInstalled) }
    if (-not $Japanese) {
        [pscustomobject]@{ Text = '  言語の一覧の日本語 : 無い (何もしない)'; Warn = $false }
        return
    }
    $google = Get-GoogleImeTip
    $names = @($Japanese.Tips | ForEach-Object { Get-ImeTipName -Tip $_ })
    $shown = if ($names.Count -gt 0) { $names -join '・' } else { '(無い)' }
    [pscustomobject]@{ Text = "  言語の一覧の $($Japanese.LanguageTag) : $shown"; Warn = $false }
    if ($Status -eq 'Diff') {
        foreach ($tip in @($Japanese.Tips | Where-Object { $_ -ine $google })) {
            [pscustomobject]@{ Text = "⚠ $(Get-ImeTipName -Tip $tip) → 外す"; Warn = $true }
        }
        if (@($Japanese.Tips | Where-Object { $_ -ieq $google }).Count -eq 0) {
            [pscustomobject]@{ Text = '⚠ Google 日本語入力 → 足す'; Warn = $true }
        }
    }
}

# Windows PowerShell 5.1 に打たせる本文 (読む)。言語ごとに "<LanguageTag><TAB><TIP>,<TIP>…" の 1 行。
# Get-WinUserLanguageList は List<WinUserLanguage> を展開せず単一オブジェクトのままパイプに流すため、変数に受けて foreach で回す
function Get-ImeReadScript {
    "`$ErrorActionPreference = 'Stop'; `$list = Get-WinUserLanguageList; foreach (`$l in `$list) { '{0}`t{1}' -f `$l.LanguageTag, (@(`$l.InputMethodTips) -join ',') }"
}

# Windows PowerShell 5.1 に打たせる本文 (書く)。$Tag の言語の InputMethodTips を Google 日本語入力だけにする (同じ一覧を書き戻すので、
# ほかの言語と並びは変わらない)。言語が無ければ終了コード 3
function Get-ImeWriteScript {
    param([string]$Tag)
    $google = Get-GoogleImeTip
    @"
`$ErrorActionPreference = 'Stop'
`$list = Get-WinUserLanguageList
`$ja = `$list | Where-Object { `$_.LanguageTag -eq '$Tag' } | Select-Object -First 1
if (-not `$ja) { exit 3 }
`$ja.InputMethodTips.Clear()
`$ja.InputMethodTips.Add('$google')
Set-WinUserLanguageList -LanguageList `$list -Force
exit 0
"@
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# PowerShell の本文を -EncodedCommand に渡す形 (UTF-16LE の base64) にする
function ConvertTo-EncodedCommand {
    param([string]$Script)
    [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Script))
}

# 本文を Windows PowerShell 5.1 で流す (Windows PowerShell から打ったときもそのまま子に打たせる。言語の一覧の cmdlet は 5.1 の module)。
# 出力の行と終了コードを返す。打てなければ例外
function Invoke-WindowsPowerShell {
    param([string]$Script)
    $shell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
    if (-not (Test-Path -LiteralPath $shell -PathType Leaf)) { throw "Windows PowerShell が無い: $shell" }
    $ErrorActionPreference = 'Continue'
    $out = @(& $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand (ConvertTo-EncodedCommand -Script $Script) 2>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $out }
}

# 今の状態を読む (何も変えない)。言語の一覧を読めなければ ReadError にわけを入れる
function Get-ImeState {
    $languages = @()
    $readError = $null
    try {
        $r = Invoke-WindowsPowerShell -Script (Get-ImeReadScript)
        if ($r.ExitCode -ne 0) { throw "終了コード $($r.ExitCode): $($r.Lines -join ' / ')" }
        $languages = @(ConvertFrom-ImeLanguageLines -Lines $r.Lines)
    } catch {
        $readError = $_.Exception.Message
    }
    [pscustomobject]@{
        Japanese        = Select-JapaneseLanguage -Languages $languages
        GoogleInstalled = [bool](Test-Path -LiteralPath (Get-GoogleImeProfileKey))
        ReadError       = $readError
    }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-ImeState {
    param($State, [string]$Status)
    foreach ($row in (Format-ImeState -Japanese $State.Japanese -GoogleInstalled $State.GoogleInstalled -Status $Status)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Invoke-SetGoogleImeOnly {
    param([switch]$Check)
    $state = Get-ImeState
    if ($state.ReadError) {
        Write-Host '日本語の入力方式 (Google 日本語入力だけにする)'
        Write-Host "⚠ 言語の一覧 : 読めない ($($state.ReadError))" -ForegroundColor Yellow
        Write-Host '⚠️ 言語の一覧を読めない → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        Write-Host '※ Windows PowerShell で Get-WinUserLanguageList を打って、答えるかを確かめる'
        return 2
    }
    $status = Get-ImeStatus -Japanese $state.Japanese -GoogleInstalled $state.GoogleInstalled
    Write-ImeState -State $state -Status $status
    switch ($status) {
        'Ok' { Write-Host '揃っている'; return 0 }
        'NoJapanese' { Write-Host '揃っている (言語の一覧に日本語が無いので、何もしない)'; return 0 }
        'NoGoogle' {
            Write-Host '⚠️ Google 日本語入力が入っていないので、ほかの入力方式を外さない → ※ の手順で直す ⚠️' -ForegroundColor Yellow
            Write-Host '※ Google 日本語入力を入れてから流し直す (dotfiles apply --steps google-ime-install。Install-GoogleJapaneseInput)'
            return 1
        }
    }
    if ($Check) {
        Write-Host '⚠️ 日本語の入力方式に Google 日本語入力でないものがある → Set-GoogleImeOnly で揃える ⚠️' -ForegroundColor Yellow
        return 1
    }

    Write-Host "Set-WinUserLanguageList で、$($state.Japanese.LanguageTag) の入力方式を Google 日本語入力だけにする (Windows PowerShell で)"
    try {
        $r = Invoke-WindowsPowerShell -Script (Get-ImeWriteScript -Tag $state.Japanese.LanguageTag)
        if ($r.ExitCode -ne 0) {
            Write-Host "  書けなかった (終了コード $($r.ExitCode)): $($r.Lines -join ' / ')"
        }
    } catch {
        Write-Host "  書けなかった: $($_.Exception.Message)"
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $after = Get-ImeState
    if (-not $after.ReadError) {
        $afterStatus = Get-ImeStatus -Japanese $after.Japanese -GoogleInstalled $after.GoogleInstalled
        Write-ImeState -State $after -Status $afterStatus
        if ($afterStatus -eq 'Ok') {
            Write-Host '開いているアプリには、開き直すまで前の入力方式が残ることがある'
            Write-Host '揃えた'
            return 0
        }
    }
    Write-Host '揃わなかった。上の出力を見て、Set-GoogleImeOnly を打ち直す (Windows の「設定」→「時刻と言語」→「言語と地域」→ 日本語 →「言語のオプション」で、Microsoft IME を手で削除してもよい)'
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える (受け止めないと exit まで届かない)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-SetGoogleImeOnly -Check:$Check)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
