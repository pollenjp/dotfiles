<#
.SYNOPSIS
Windows の電源 (電源につないだときの、画面を消す・スリープ・休止状態までの時間) とスクリーンセーバーを、渡した値に揃える。

.DESCRIPTION
dotfiles の win/power/Set-Power.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の Set-Power から呼ぶ
(win/README.md の「電源とスクリーンセーバー」)。runner の手順 power が、ホストの値の [power] の値を渡して流す (道具の switch windowsPower)。

  - 電源: 今の電源プラン (SCHEME_CURRENT) の、電源につないだとき (AC) の値だけを見て、powercfg /change で書く。バッテリーのとき (DC) の値と
    ほかの電源プランには触らない。管理者の権限は要らない。読むのは powercfg /q で、値が出なければ /qh (隠れた設定も出す。休止状態までの
    時間は PC によって隠れている)。それでも読めない値は揃えにいかず、※ の手順で知らせる (書いても読み直せず、毎回落ちるのを避ける)
  - スクリーンセーバー: -ScreenSaver off なら、このユーザーの設定 (HKCU\Control Panel\Desktop の SCRNSAVE.EXE) を消して「なし」にする
    (Windows の設定で「(なし)」を選んだときと同じ)。keep なら触らない。グループ ポリシー (HKCU\Software\Policies\…) が止めていれば
    (ScreenSaveActive が 0) 揃っている扱い、決めていれば (SCRNSAVE.EXE があるか ScreenSaveActive が 1) 書かずに知らせる

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER MonitorOffMinutes
電源につないだとき、画面を消すまでの分 (0 は消さない)。既定は 120 分 (2 時間)。

.PARAMETER SleepMinutes
電源につないだとき、スリープするまでの分 (0 はしない)。既定は 300 分。

.PARAMETER HibernateMinutes
電源につないだとき、休止状態にするまでの分 (0 はしない)。既定は 0 (しない)。

.PARAMETER ScreenSaver
off (なしにする。既定) か keep (触らない)。

.PARAMETER Check
今の値と渡した値の差を出すだけで、何も変えない。揃っていれば終了コード 0、差があれば 1、確かめられなければ 2。
#>
[CmdletBinding()]
param(
    [int]$MonitorOffMinutes = 120,
    [int]$SleepMinutes = 300,
    [int]$HibernateMinutes = 0,
    [ValidateSet('off', 'keep')][string]$ScreenSaver = 'off',
    [switch]$Check
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Set-Power.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 揃える電源の値。powercfg の /q・/qh の別名 (サブグループと設定) と /change の名前
function Get-PowerItems {
    @(
        @{ Key = 'MonitorOff'; Label = '画面を消すまで'; Sub = 'SUB_VIDEO'; Setting = 'VIDEOIDLE'; Change = 'monitor-timeout-ac' }
        @{ Key = 'Sleep'; Label = 'スリープまで'; Sub = 'SUB_SLEEP'; Setting = 'STANDBYIDLE'; Change = 'standby-timeout-ac' }
        @{ Key = 'Hibernate'; Label = '休止状態まで'; Sub = 'SUB_SLEEP'; Setting = 'HIBERNATEIDLE'; Change = 'hibernate-timeout-ac' }
    )
}

# powercfg /q (か /qh) <プラン> <サブグループ> <設定> の出力から、AC の値 (秒) を読む。出力の言葉は Windows の表示言語で変わるので、行の順だけを
# 頼りにする: 最後の 2 つの 16 進 (0x…) が「現在の AC 電源設定のインデックス」と「現在の DC 電源設定のインデックス」の順。読めなければ $null
function ConvertFrom-PowerQuery {
    param([string[]]$Lines)
    $hex = @(foreach ($line in $Lines) {
            foreach ($m in [regex]::Matches("$line", '0x([0-9a-fA-F]{1,8})\b')) { $m.Groups[1].Value }
        })
    if ($hex.Count -lt 2) { return $null }
    [Convert]::ToInt64($hex[$hex.Count - 2], 16)
}

# 分を表に出す字 (0 は「しない」。60 で割り切れれば時間も添える)
function Format-PowerMinutes {
    param([int]$Minutes)
    if ($Minutes -eq 0) { return 'しない (0)' }
    if ($Minutes % 60 -eq 0) { return "$($Minutes / 60) 時間 ($Minutes 分)" }
    "$Minutes 分"
}

# 秒を表に出す字 (分で割り切れなければ秒で)
function Format-PowerSeconds {
    param([long]$Seconds)
    if ($Seconds % 60 -eq 0) { return Format-PowerMinutes -Minutes ([int]($Seconds / 60)) }
    "$Seconds 秒"
}

# 電源の値ごとの差。$Want は Key → 分、$Have は Key → 秒 ($null は読めなかった)
function Get-PowerDiffs {
    param([object[]]$Items, [hashtable]$Want, [hashtable]$Have)
    foreach ($item in $Items) {
        $wantMinutes = [int]$Want[$item.Key]
        $haveSeconds = $Have[$item.Key]
        $status = if ($null -eq $haveSeconds) { 'Unknown' } elseif ([long]$haveSeconds -eq [long]$wantMinutes * 60) { 'Ok' } else { 'Diff' }
        [pscustomobject]@{ Item = $item; Want = $wantMinutes; Have = $haveSeconds; Status = $status }
    }
}

# スクリーンセーバーの状態。$Exe は SCRNSAVE.EXE の値 (無ければ空)、$PolicyExe・$PolicyActive はグループ ポリシーの SCRNSAVE.EXE・
# ScreenSaveActive の値 (無ければ空)。Ok (揃っている)・Diff (なしにする)・Policy (方針が決めていて書けない)・Keep (触らない)。
# 方針が止めている (ScreenSaveActive が 0) なら、ユーザーの値によらず揃っている。方針がスクリーンセーバーを決めている (SCRNSAVE.EXE が
# あるか ScreenSaveActive が 1) なら、ユーザーの値によらず書けない
function Get-ScreenSaverStatus {
    param([string]$Mode, [string]$Exe, [string]$PolicyExe, [string]$PolicyActive)
    if ($Mode -eq 'keep') { return 'Keep' }
    if ($PolicyActive -eq '0') { return 'Ok' }
    if ($PolicyExe -or $PolicyActive -eq '1') { return 'Policy' }
    if (-not $Exe) { return 'Ok' }
    'Diff'
}

# 終了コード。全部揃っていれば 0、差があれば 1 (読めない値・方針で決まったスクリーンセーバーも 1)、電源の値がどれも読めなければ 2
# (powercfg が動かない)
function Get-PowerExitCode {
    param([object[]]$Diffs, [string]$ScreenSaverStatus)
    if (@($Diffs | Where-Object { $_.Status -ne 'Unknown' }).Count -eq 0) { return 2 }
    if (@($Diffs | Where-Object { $_.Status -ne 'Ok' }).Count -gt 0) { return 1 }
    if ($ScreenSaverStatus -in @('Diff', 'Policy')) { return 1 }
    0
}

# runner が揃えられる差があるか (読めた電源の値の差か、方針で決まっていないスクリーンセーバー)。読めない値は揃える理由にしない
# (書いても読み直せず、揃えるたびに落ちるため。※ の手順で知らせる)
function Test-PowerFixable {
    param([object[]]$Diffs, [string]$ScreenSaverStatus)
    (@($Diffs | Where-Object { $_.Status -eq 'Diff' }).Count -gt 0) -or ($ScreenSaverStatus -eq 'Diff')
}

# 揃えた後に揃ったか (読めた電源の値に差が無く、スクリーンセーバーが揃っている)。読めない値は数えない (-Check が ※ で知らせる)
function Test-PowerSettled {
    param([object[]]$Diffs, [string]$ScreenSaverStatus)
    (@($Diffs | Where-Object { $_.Status -eq 'Diff' }).Count -eq 0) -and ($ScreenSaverStatus -in @('Ok', 'Keep'))
}

# 状態の表の行 (Text と、直すことがあるかの Warn)
function Format-PowerState {
    param([object[]]$Diffs, [string]$ScreenSaverStatus, [string]$Exe)
    [pscustomobject]@{ Text = '電源とスクリーンセーバー (電源につないだとき。ホストの値の [power])'; Warn = $false }
    foreach ($d in $Diffs) {
        $label = $d.Item.Label.PadRight(8)
        $want = Format-PowerMinutes -Minutes $d.Want
        switch ($d.Status) {
            'Ok' { [pscustomobject]@{ Text = "  $label : $want"; Warn = $false } }
            'Unknown' { [pscustomobject]@{ Text = "⚠ $label : 読めない (ホストの値は $want。runner は揃えない)"; Warn = $true } }
            default { [pscustomobject]@{ Text = "⚠ $label : $(Format-PowerSeconds -Seconds $d.Have) → $want にする"; Warn = $true } }
        }
    }
    $label = 'スクリーンセーバー'.PadRight(8)
    switch ($ScreenSaverStatus) {
        'Ok' { [pscustomobject]@{ Text = "  $label : なし"; Warn = $false } }
        'Keep' { [pscustomobject]@{ Text = "  $label : 触らない (ホストの値の [power] screenSaver = true)"; Warn = $false } }
        'Policy' { [pscustomobject]@{ Text = "⚠ $label : グループ ポリシーで決まっている (runner は書かない)"; Warn = $true } }
        default { [pscustomobject]@{ Text = "⚠ $label : $Exe → なしにする"; Warn = $true } }
    }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# powercfg を打ち、出力の行と終了コードを返す
function Invoke-PowerCfg {
    param([string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    $exe = Join-Path ([Environment]::SystemDirectory) 'powercfg.exe'
    $lines = @(& $exe @Arguments 2>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $lines }
}

# 今の電源プランの AC の値 (秒)。/q で値が出なければ (隠れた設定)、/qh で読み直す。どちらでも読めなければ $null
function Get-PowerAcSeconds {
    param($Item)
    foreach ($query in @('/q', '/qh')) {
        try {
            $r = Invoke-PowerCfg -Arguments @($query, 'SCHEME_CURRENT', $Item.Sub, $Item.Setting)
        } catch {
            continue
        }
        if ($r.ExitCode -ne 0) { continue }
        $seconds = ConvertFrom-PowerQuery -Lines $r.Lines
        if ($null -ne $seconds) { return $seconds }
    }
    $null
}

# レジストリの値 (無ければ空)
function Get-PowerRegistryValue {
    param([string]$Path, [string]$Name)
    try {
        "$((Get-ItemProperty -LiteralPath $Path -Name $Name -ErrorAction Stop).$Name)"
    } catch {
        ''
    }
}

# 今の状態を読む (何も変えない)
function Get-PowerState {
    param([object[]]$Items)
    $have = @{}
    foreach ($item in $Items) { $have[$item.Key] = Get-PowerAcSeconds -Item $item }
    $policyKey = 'HKCU:\Software\Policies\Microsoft\Windows\Control Panel\Desktop'
    [pscustomobject]@{
        Have         = $have
        Exe          = Get-PowerRegistryValue -Path 'HKCU:\Control Panel\Desktop' -Name 'SCRNSAVE.EXE'
        PolicyExe    = Get-PowerRegistryValue -Path $policyKey -Name 'SCRNSAVE.EXE'
        PolicyActive = Get-PowerRegistryValue -Path $policyKey -Name 'ScreenSaveActive'
    }
}

# スクリーンセーバーをなしにする (SCRNSAVE.EXE を消し、ScreenSaveActive を 0 に)。このログオンの間にも効くよう、SystemParametersInfo でも
# 知らせる (できなくても、次のサインインから効く)
function Set-ScreenSaverNone {
    Remove-ItemProperty -LiteralPath 'HKCU:\Control Panel\Desktop' -Name 'SCRNSAVE.EXE' -ErrorAction Stop
    Set-ItemProperty -LiteralPath 'HKCU:\Control Panel\Desktop' -Name 'ScreenSaveActive' -Value '0' -ErrorAction Stop
    try {
        if (-not ('DotfilesPower.Native' -as [type])) {
            Add-Type -Namespace DotfilesPower -Name Native -ErrorAction Stop -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true)]
public static extern bool SystemParametersInfo(uint uiAction, uint uiParam, IntPtr pvParam, uint fWinIni);
'@
        }
        # SPI_SETSCREENSAVEACTIVE (0x0011) を FALSE に。SPIF_SENDCHANGE (0x02) で知らせる (ファイルは上で書いた)
        [void][DotfilesPower.Native]::SystemParametersInfo(0x0011, 0, [IntPtr]::Zero, 0x02)
    } catch {
        Write-Host '※ [段 3: 人] このログオンの間にはスクリーンセーバーを止めると知らせられなかった。次にサインインしたときから効く (すぐ効かせるなら、サインインし直す)'
    }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-PowerState {
    param([object[]]$Diffs, [string]$ScreenSaverStatus, [string]$Exe)
    foreach ($row in (Format-PowerState -Diffs $Diffs -ScreenSaverStatus $ScreenSaverStatus -Exe $Exe)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# runner が揃えない差の ※ の行 (読めない値・方針で決まったスクリーンセーバー)
function Write-PowerManualNotes {
    param([object[]]$Diffs, [string]$ScreenSaverStatus)
    foreach ($d in @($Diffs | Where-Object { $_.Status -eq 'Unknown' })) {
        Write-Host "※ [段 1: コマンド] $($d.Item.Label)の値を読めない。PowerShell で powercfg /qh SCHEME_CURRENT $($d.Item.Sub) $($d.Item.Setting) を打って確かめ、要るなら powercfg /change $($d.Item.Change) $($d.Want) を手で打つ"
    }
    if ($ScreenSaverStatus -eq 'Policy') {
        Write-Host '※ [段 3: 人] スクリーンセーバーは方針 (グループ ポリシー・組織の管理) で決まっている。外せるなら管理者に聞く (runner は書かない)'
    }
}

function Invoke-SetPower {
    param([hashtable]$Want, [string]$ScreenSaverMode, [switch]$Check)
    $items = Get-PowerItems
    foreach ($item in $items) {
        $minutes = [int]$Want[$item.Key]
        if ($minutes -lt 0 -or $minutes -gt 10080) {
            Write-Host "$($item.Label) の分は 0〜10080 で渡す: $minutes"
            return 2
        }
    }
    $state = Get-PowerState -Items $items
    $diffs = @(Get-PowerDiffs -Items $items -Want $Want -Have $state.Have)
    $saver = Get-ScreenSaverStatus -Mode $ScreenSaverMode -Exe $state.Exe -PolicyExe $state.PolicyExe -PolicyActive $state.PolicyActive
    Write-PowerState -Diffs $diffs -ScreenSaverStatus $saver -Exe $state.Exe
    $code = Get-PowerExitCode -Diffs $diffs -ScreenSaverStatus $saver
    if ($code -eq 0) {
        Write-Host '揃っている'
        return 0
    }
    if ($code -eq 2) {
        Write-Host '⚠️ 電源の値を読めない → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        Write-Host '※ [段 1: コマンド] PowerShell で powercfg /q SCHEME_CURRENT SUB_VIDEO VIDEOIDLE を打って、答えるかを確かめる'
        return 2
    }
    $fixable = Test-PowerFixable -Diffs $diffs -ScreenSaverStatus $saver
    if ($Check -or -not $fixable) {
        if ($fixable) {
            Write-Host '⚠️ 電源の設定がホストの値と違う → Set-Power で揃える ⚠️' -ForegroundColor Yellow
        } else {
            Write-Host '⚠️ 電源の設定に、揃えられない差がある → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        }
        Write-PowerManualNotes -Diffs $diffs -ScreenSaverStatus $saver
        return 1
    }

    foreach ($d in @($diffs | Where-Object { $_.Status -eq 'Diff' })) {
        $arguments = @('/change', $d.Item.Change, "$($d.Want)")
        Write-Host "powercfg $($arguments -join ' ')"
        $r = Invoke-PowerCfg -Arguments $arguments
        if ($r.ExitCode -ne 0) {
            Write-Host "  powercfg が失敗した (終了コード $($r.ExitCode)): $($r.Lines -join ' / ')"
        }
    }
    if ($saver -eq 'Diff') {
        Write-Host 'スクリーンセーバーをなしにする (HKCU\Control Panel\Desktop の SCRNSAVE.EXE を消す)'
        try {
            Set-ScreenSaverNone
        } catch {
            Write-Host "  書けなかった: $($_.Exception.Message)"
        }
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $after = Get-PowerState -Items $items
    $afterDiffs = @(Get-PowerDiffs -Items $items -Want $Want -Have $after.Have)
    $afterSaver = Get-ScreenSaverStatus -Mode $ScreenSaverMode -Exe $after.Exe -PolicyExe $after.PolicyExe -PolicyActive $after.PolicyActive
    Write-PowerState -Diffs $afterDiffs -ScreenSaverStatus $afterSaver -Exe $after.Exe
    if (Test-PowerSettled -Diffs $afterDiffs -ScreenSaverStatus $afterSaver) {
        Write-Host '揃えた'
        return 0
    }
    Write-PowerManualNotes -Diffs $afterDiffs -ScreenSaverStatus $afterSaver
    Write-Host '揃わなかった。電源の設定が組織の管理 (グループ ポリシー・MDM) で決まっていないかを確かめて、Set-Power を打ち直す'
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える (受け止めないと exit まで届かない)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        $want = @{ MonitorOff = $MonitorOffMinutes; Sleep = $SleepMinutes; Hibernate = $HibernateMinutes }
        exit (Invoke-SetPower -Want $want -ScreenSaverMode $ScreenSaver -Check:$Check)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
