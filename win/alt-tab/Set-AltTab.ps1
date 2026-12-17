<#
.SYNOPSIS
Windows の Alt+Tab に Microsoft Edge のタブを表示しない設定 (MultiTaskingAltTabFilter = 3) に揃える。

.DESCRIPTION
dotfiles の win/alt-tab/Set-AltTab.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の Set-AltTab から呼ぶ
(win/README.md の「Alt+Tab のタブ表示」)。runner の手順 alt-tab がどのホストでも流す (Gate::Always)。

Windows の「設定」→「システム」→「マルチタスク」→「スナップまたは Alt+Tab キーを押したときにアプリのタブを表示する」を
「タブを表示しない」にしたときと同じレジストリ値に揃える:

  - HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced の MultiTaskingAltTabFilter (DWORD) を 3 にする (管理者の権限は要らない)
  - 組織の管理 (グループ ポリシー BrowserAltTabBlowout / MDM の HKCU:\Software\Policies\Microsoft\Windows\Explorer の MultiTaskingAltTabFilter) は書かない。
    値が 4 (タブを表示しない) なら揃っている扱い、1〜3 など別の値なら書かずに ※ の手順で知らせる
  - 書く前の値を %LOCALAPPDATA%\dotfiles\state\alt-tab.previous.json に残す (初めて書くときだけ。戻し方は win/README.md)
  - レジストリの書き換えは、動いているエクスプローラー (explorer.exe) にはすぐ効かないことがある。エクスプローラーは強制終了せず、
    書き換えたときにタスク マネージャーでの再起動かサインアウトし直しを ※ で案内する

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Check
今の値を出すだけで、何も変えない。揃っていれば終了コード 0、差があれば 1 (組織の管理で別の値に決まっていて揃えられないときも 1)、レジストリを読めなければ 2。

.PARAMETER StateDir
書く前の値を残すディレクトリ。既定は %LOCALAPPDATA%\dotfiles\state。
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [string]$StateDir = ''
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Set-AltTab.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# ユーザー設定の鍵・値の名前・揃える値 (0=すべてのタブ、1=最新 5 個、2=最新 3 個、3=タブを表示しない)
function Get-AltTabKey { 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' }
function Get-AltTabName { 'MultiTaskingAltTabFilter' }
function Get-AltTabWant { '3' }

# 組織の管理 (グループ ポリシー BrowserAltTabBlowout / MDM) の鍵と値の名前 (読むだけで書かない。1=すべて、2=最新 5 個、3=最新 3 個、4=タブを表示しない)
function Get-AltTabPolicyKey { 'HKCU:\Software\Policies\Microsoft\Windows\Explorer' }
function Get-AltTabPolicyName { 'MultiTaskingAltTabFilter' }

# 状態の表の見出し (runner が見出しとして探す字)
function Get-AltTabHeader { 'Alt+Tab の設定 (Edge のタブを表示しない)' }

# ユーザー設定の値を表に出す字 (無ければ既定の説明)
function Format-AltTabValue {
    param($Value)
    if ($null -eq $Value) { return '値が無い (既定: タブを表示する)' }
    switch ("$Value") {
        '0' { return 'すべてのタブ (0)' }
        '1' { return '最新の 5 個のタブ (1)' }
        '2' { return '最新の 3 個のタブ (2)' }
        '3' { return 'タブを表示しない (3)' }
    }
    "$Value"
}

# 組織の管理の値を表に出す字 (BrowserAltTabBlowout の 1〜4)
function Format-AltTabPolicyValue {
    param($Value)
    switch ("$Value") {
        '1' { return 'すべてのタブ (1)' }
        '2' { return '最新の 5 個のタブ (2)' }
        '3' { return '最新の 3 個のタブ (3)' }
        '4' { return 'タブを表示しない (4)' }
    }
    "$Value"
}

# 状態。Ok (揃っている)・Diff (揃える)・PolicyOk (組織の管理が「タブを表示しない」(4) に決めている)・Policy (組織の管理が別の値に決めていて書けない)。
# $Value はユーザー設定の今の値の字 (無ければ $null)、$PolicyValue は組織の管理の値の字 (無ければ $null)
function Get-AltTabStatus {
    param($Value, $PolicyValue)
    if ($null -ne $PolicyValue) {
        if ("$PolicyValue" -eq '4') { return 'PolicyOk' }
        return 'Policy'
    }
    if ($null -ne $Value -and "$Value" -eq (Get-AltTabWant)) { return 'Ok' }
    'Diff'
}

# 終了コード。揃っていれば (組織の管理が「タブを表示しない」に決めたときも) 0、差がある・組織の管理で書けないときは 1、ほかは 2
function Get-AltTabExitCode {
    param([string]$Status)
    switch ($Status) {
        'Ok' { return 0 }
        'PolicyOk' { return 0 }
        'Diff' { return 1 }
        'Policy' { return 1 }
    }
    2
}

# 状態の表の行 (Text と、直すことがあるかの Warn)
function Format-AltTabState {
    param($Value, $PolicyValue, [string]$Status)
    [pscustomobject]@{ Text = (Get-AltTabHeader); Warn = $false }
    $name = Get-AltTabName
    switch ($Status) {
        'Ok' {
            [pscustomobject]@{ Text = "  $name : $(Format-AltTabValue -Value $Value)"; Warn = $false }
        }
        'PolicyOk' {
            [pscustomobject]@{ Text = "  $name : タブを表示しない (組織の管理で決まっている)"; Warn = $false }
        }
        'Policy' {
            [pscustomobject]@{ Text = "⚠ $name : 組織の管理で決まっている ($(Format-AltTabPolicyValue -Value $PolicyValue)。runner は書かない)"; Warn = $true }
        }
        default {
            $have = Format-AltTabValue -Value $Value
            $want = Format-AltTabValue -Value (Get-AltTabWant)
            [pscustomobject]@{ Text = "⚠ $name : $have → $want にする"; Warn = $true }
        }
    }
}

# 揃える差があるときの締めの行 (runner は「→ Set-AltTab で揃える」の字を読む。runner/src/steps/ensure.rs の command と同じ字)
function Get-AltTabSyncLine {
    '⚠️ Alt+Tab に Edge のタブが表示される設定になっている → Set-AltTab で揃える ⚠️'
}

# 組織の管理で決められていて揃えられないときの締めの行 (runner は「→ ※ の手順で直す」の前を、揃えないわけとして行に出す)
function Get-AltTabManualLine {
    '⚠️ Alt+Tab の設定は組織の管理で決まっている → ※ の手順で直す ⚠️'
}

# 組織の管理で書けないときの ※ の行
function Format-AltTabManualNotes {
    param($PolicyValue, [string]$Status)
    if ($Status -ne 'Policy') { return }
    $k = "$(Get-AltTabPolicyKey)\$(Get-AltTabPolicyName)"
    "※ [段 3: 人] Alt+Tab のタブ表示は、組織の管理 (グループ ポリシーまたは MDM: $k = $PolicyValue) で決まっている (runner は書かない)。外せるなら管理者に聞く"
}

# 書き換えた直後の反映案内 (エクスプローラーは強制終了せず、人による反映を案内する)
function Format-AltTabApplyNote {
    '※ [段 3: 人] 今のサインイン中にすぐ効かせるなら、タスク マネージャーでエクスプローラーを再起動するか、サインアウトしてサインインし直す (スクリプトも runner もエクスプローラーを終了しない)'
}

# 書く前の値を残す JSON (戻すときの値)。値が無かったときは null
function ConvertTo-AltTabPrevious {
    param($Value, [string]$SavedAt)
    $o = [ordered]@{
        MultiTaskingAltTabFilter = $Value
        savedAt                  = $SavedAt
    }
    $o | ConvertTo-Json -Compress
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# レジストリを読めるか (Windows の PowerShell にだけ HKCU: がある)
function Test-AltTabRegistry {
    $null -ne (Get-PSDrive -Name HKCU -ErrorAction SilentlyContinue)
}

# レジストリの値の字 (鍵か値が無ければ $null)
function Get-AltTabRegistryValue {
    param([string]$Path, [string]$Name)
    try {
        $v = (Get-ItemProperty -LiteralPath $Path -Name $Name -ErrorAction Stop).$Name
        if ($null -eq $v) { return $null }
        "$v"
    } catch {
        $null
    }
}

# 今の値を読む (何も変えない)
function Get-AltTabState {
    [pscustomobject]@{
        Value       = Get-AltTabRegistryValue -Path (Get-AltTabKey) -Name (Get-AltTabName)
        PolicyValue = Get-AltTabRegistryValue -Path (Get-AltTabPolicyKey) -Name (Get-AltTabPolicyName)
    }
}

# 値を書く (HKCU のみ。鍵が無ければ作るが、ある鍵は作り直さない。New-Item -Force はある鍵の中の値を消す)
function Set-AltTabValue {
    $path = Get-AltTabKey
    if (-not (Test-Path -LiteralPath $path)) { $null = New-Item -Path $path -Force -ErrorAction Stop }
    $null = New-ItemProperty -LiteralPath $path -Name (Get-AltTabName) -PropertyType DWord -Value ([int](Get-AltTabWant)) -Force -ErrorAction Stop
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-AltTabState {
    param($Value, $PolicyValue, [string]$Status)
    foreach ($row in (Format-AltTabState -Value $Value -PolicyValue $PolicyValue -Status $Status)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Invoke-SetAltTab {
    param([switch]$Check, [string]$StateDir)
    if (-not $StateDir) { $StateDir = "$env:LOCALAPPDATA\dotfiles\state" }
    if (-not (Test-AltTabRegistry)) {
        Write-Host (Get-AltTabHeader)
        Write-Host '⚠️ Alt+Tab の設定 (レジストリ) を読めない → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        Write-Host '※ [段 1: コマンド] Windows の PowerShell で Set-AltTab -Check を打って、答えるかを確かめる'
        return 2
    }
    $state = Get-AltTabState
    $status = Get-AltTabStatus -Value $state.Value -PolicyValue $state.PolicyValue
    Write-AltTabState -Value $state.Value -PolicyValue $state.PolicyValue -Status $status
    if ((Get-AltTabExitCode -Status $status) -eq 0) {
        Write-Host '揃っている'
        return 0
    }
    if ($Check -or $status -ne 'Diff') {
        if ($status -eq 'Diff') {
            Write-Host (Get-AltTabSyncLine) -ForegroundColor Yellow
        } else {
            Write-Host (Get-AltTabManualLine) -ForegroundColor Yellow
        }
        foreach ($n in @(Format-AltTabManualNotes -PolicyValue $state.PolicyValue -Status $status)) { Write-Host $n }
        return 1
    }

    # 書く前の値を残す (初めて書くときだけ。前に残した値は、戻すときの元の値なので上書きしない)
    $previous = Join-Path $StateDir 'alt-tab.previous.json'
    if (-not (Test-Path -LiteralPath $previous)) {
        New-Item -ItemType Directory -Force -Path $StateDir | Out-Null
        Set-Content -LiteralPath $previous -Value (ConvertTo-AltTabPrevious -Value $state.Value -SavedAt ((Get-Date).ToString('o'))) -Encoding utf8
        Write-Host "書く前の値を残した: $previous"
    }

    Write-Host "$(Get-AltTabName) を $(Format-AltTabValue -Value (Get-AltTabWant)) にする ($(Get-AltTabKey) の $(Get-AltTabName))"
    try {
        Set-AltTabValue
    } catch {
        Write-Host "  書けなかった: $($_.Exception.Message)"
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $after = Get-AltTabState
    $afterStatus = Get-AltTabStatus -Value $after.Value -PolicyValue $after.PolicyValue
    Write-AltTabState -Value $after.Value -PolicyValue $after.PolicyValue -Status $afterStatus
    if ((Get-AltTabExitCode -Status $afterStatus) -eq 0) {
        Write-Host (Format-AltTabApplyNote)
        Write-Host '揃えた'
        return 0
    }
    foreach ($n in @(Format-AltTabManualNotes -PolicyValue $after.PolicyValue -Status $afterStatus)) { Write-Host $n }
    Write-Host '揃わなかった。組織の管理 (グループ ポリシー・MDM) で決まっていないかを確かめて、Set-AltTab を打ち直す'
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える (受け止めないと exit まで届かない)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-SetAltTab -Check:$Check -StateDir $StateDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
