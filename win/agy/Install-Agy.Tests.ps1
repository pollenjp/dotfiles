# win/agy/Install-Agy.ps1 のうち、副作用の無い関数と、Windows に触る関数を偽物に差し替えた流れのテスト。
# Pester は使わない。winget やプロセスに触る本物の部分は、実機で -Check と本番を打って確かめる (win/README.md の「Antigravity (agy)」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/agy/Install-Agy.Tests.ps1
#
# ## 確かめること
#
#   - 版の読み取り: X.Y.Z だけを受け、agy --version の素の版を拾う
#   - Get-AgyPlan: 無ければ install、古ければ upgrade、新しければ newer (自己更新。下げない)、読めなければ unknown、同じなら none
#   - 昇格した会話で winget 1.30 以降なら install・upgrade を止め (終了コード 1)、pin を足すだけなら止めない
#   - winget の引数: install は --installer-type portable、upgrade は uninstall → install、download は --installer-type portable
#   - PATH の判定: WinGet\Links の symlink (自パッケージを指す) は links、置き場所は package、他は other、無ければ none
#   - 終了コード: 入っていなければ 3、版 (newer も)・pin・PATH が揃えば 0、ほかは 1
#   - 流れ: -Check は何も打たない、-IfMissing は入っていれば打たず無ければ install → pin、newer は何もしない、upgrade は download → pin remove → uninstall → install → pin add、busy・not-listed・elevated は何も打たない
#   - 入口の版の知らせが読む 2 行 ([string]$Version = '<版>'・$packageId = 'Google.AntigravityCLI') を持つ
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

. (Join-Path $PSScriptRoot 'Install-Agy.ps1')

$script:Failures = 0

function Test-Case {
    param([string]$Name, $Expected, [scriptblock]$Actual)
    try {
        $got = & $Actual
    } catch {
        $got = "ERROR: $($_.Exception.Message)"
    }
    $e = @($Expected | ForEach-Object { "$_" }) -join ' '
    $a = @($got | ForEach-Object { "$_" }) -join ' '
    if ($e -ceq $a) {
        Write-Host "ok   $Name"
    } else {
        Write-Host "FAIL $Name"
        Write-Host "     expected: [$e]"
        Write-Host "     actual:   [$a]"
        $script:Failures++
    }
}

$Id = 'Google.AntigravityCLI'
$V = '1.5.14'
$Older = '1.5.12'
$Newer = '1.5.20'
$Pkg = 'C:\Users\u\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe'
$Links = 'C:\Users\u\AppData\Local\Microsoft\WinGet\Links'

# 版の読み取り
Test-Case 'X.Y.Z を [version] にする' '1.5.14' { "$(ConvertTo-AgyVersion -Text '1.5.14')" }
Test-Case '前後の空白を許し、3 つ組でない字は空' '1.5.14|True|True' {
    "$(ConvertTo-AgyVersion -Text '  1.5.14  ')|$($null -eq (ConvertTo-AgyVersion -Text '1.5'))|$($null -eq (ConvertTo-AgyVersion -Text 'v1.5.14'))"
}
Test-Case 'agy --version の出力から素の版を拾う' '1.5.20' { "$(Get-AgyVersionFromOutput -Lines @("1.5.20`r"))" }

# Get-AgyPlan
Test-Case '入っていなければ install' 'install' { Get-AgyPlan -Exists $false -Installed $null -Target ([version]$V) }
Test-Case '版が読めなければ unknown' 'unknown' { Get-AgyPlan -Exists $true -Installed $null -Target ([version]$V) }
Test-Case '古ければ upgrade' 'upgrade' { Get-AgyPlan -Exists $true -Installed ([version]$Older) -Target ([version]$V) }
Test-Case '新しければ newer (下げない)' 'newer' { Get-AgyPlan -Exists $true -Installed ([version]$Newer) -Target ([version]$V) }
Test-Case '同じなら none' 'none' { Get-AgyPlan -Exists $true -Installed ([version]$V) -Target ([version]$V) }

# winget の版と昇格
Test-Case '昇格 + winget 1.30 以降は elevated、1.29 と非昇格は direct' 'elevated direct direct' {
    "$(Get-AgyWingetRoute -Elevated $true -WingetVersion ([version]'1.30.310')) $(Get-AgyWingetRoute -Elevated $true -WingetVersion ([version]'1.29.380')) $(Get-AgyWingetRoute -Elevated $false -WingetVersion ([version]'1.30.310'))"
}

# winget の引数
Test-Case 'install は portable を名指しする' "install --id $Id --exact --source winget --silent --accept-source-agreements --disable-interactivity --version $V --installer-type portable --accept-package-agreements" {
    @(Get-WingetCommands -Plan 'install' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'upgrade は uninstall → install' 'uninstall install' {
    @(Get-WingetCommands -Plan 'upgrade' -PackageId $Id -Version $V | ForEach-Object { $_[0] }) -join ' '
}
Test-Case 'newer・none は winget を打たない' '0 0' {
    "$(@(Get-WingetCommands -Plan 'newer' -PackageId $Id -Version $V).Count) $(@(Get-WingetCommands -Plan 'none' -PackageId $Id -Version $V).Count)"
}

# PATH の判定
Test-Case '置き場所の agy.exe は package、Links の自パッケージ symlink は links、他パッケージは other、無ければ none' 'package links other none' {
    "$(Get-AgyPathKind -Resolved "$Pkg\agy.exe" -PackageDir $Pkg -LinksDir $Links -LinkTarget $null) $(Get-AgyPathKind -Resolved "$Links\agy.exe" -PackageDir $Pkg -LinksDir $Links -LinkTarget "$Pkg\cli_windows_x64.exe") $(Get-AgyPathKind -Resolved "$Links\agy.exe" -PackageDir $Pkg -LinksDir $Links -LinkTarget 'C:\Other\agy.exe') $(Get-AgyPathKind -Resolved $null -PackageDir $Pkg -LinksDir $Links -LinkTarget $null)"
}

function New-State {
    param([hashtable]$Change = @{})
    $s = [ordered]@{
        Exists = $true; Exe = "$Pkg\agy.exe"; Installed = [version]$V; Plan = 'none'; Pinned = $true
        Versions = @($Newer, $V, $Older); Latest = $Newer; PathResolved = "$Pkg\agy.exe"; PathLinkTarget = $null
        PathKind = 'package'; BusyCount = 0; WingetVersion = [version]'1.30.310'; Elevated = $false; Route = 'direct'
    }
    foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
    [pscustomobject]$s
}

# 終了コード
Test-Case '揃っていれば 0、newer (自己更新) も 0' '0 0' {
    "$(Get-AgyExitCode -State (New-State)) $(Get-AgyExitCode -State (New-State @{ Installed = [version]$Newer; Plan = 'newer' }))"
}
Test-Case '入っていなければ 3、昇格で止めるときは 1' '3 1' {
    $miss = @{ Exists = $false; Exe = $null; Installed = $null; Plan = 'install'; Pinned = $false; PathResolved = $null; PathKind = 'none' }
    $missElev = $miss.Clone(); $missElev.Elevated = $true; $missElev.Route = 'elevated'
    "$(Get-AgyExitCode -State (New-State $miss)) $(Get-AgyExitCode -State (New-State $missElev))"
}
Test-Case 'pin なし・古い・PATH ずれは 1' '1 1 1' {
    "$(Get-AgyExitCode -State (New-State @{ Pinned = $false })) $(Get-AgyExitCode -State (New-State @{ Installed = [version]$Older; Plan = 'upgrade' })) $(Get-AgyExitCode -State (New-State @{ PathKind = 'other'; PathResolved = 'C:\X\agy.exe' }))"
}

# 状態の表と締めの行
Test-Case 'newer (自己更新) は ⚠ 無しで、下げないと出す' '0 True' {
    $s = New-State @{ Installed = [version]$Newer; Plan = 'newer' }
    $rows = @(Format-AgyState -State $s -Target $V -PackageDir $Pkg)
    $verdict = Format-AgyVerdict -State $s -Target $V -PackageId $Id
    "$(@($rows | Where-Object { $_.Warn }).Count) $($verdict -eq '揃っている (入っている版の方が新しい。下げない)')"
}
Test-Case '入口は check-winget-version.sh が読む 2 行を持つ' 'True True' {
    $text = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'Install-Agy.ps1') -Raw
    "$($text -match '(?m)^\s*\[string\]\$Version\s*=\s*''(\d+\.\d+\.\d+)''') $($text -match '(?m)^\s*\$packageId\s*=\s*''Google\.AntigravityCLI''')"
}

# ---------------------------------------------------------------------------
# Invoke-InstallAgy の流れ (Windows に触る関数を偽物に差し替え)
# ---------------------------------------------------------------------------
function winget { }
function Invoke-Winget {
    param([string[]]$Arguments)
    $verb = if ($Arguments[0] -eq 'pin') { "pin $($Arguments[1])" } else { $Arguments[0] }
    $script:Calls.Add($verb)
    $code = if ($script:Fail.ContainsKey($verb)) { $script:Fail[$verb] } else { 0 }
    if (($code -eq 0) -and ($verb -eq 'install')) { $script:ExePresent = $true }
    if (($code -eq 0) -and ($verb -eq 'uninstall')) { $script:ExePresent = $false }
    $lines = if (($verb -eq 'pin list') -and $script:PinListed) { @("Antigravity $Id $V winget Pinning") } else { @() }
    [pscustomobject]@{ ExitCode = $code; Lines = $lines }
}
function Get-AgyState { param($PackageId, $PackageDir, $LinksDir, $Target) $script:States.Dequeue() }
function Find-AgyExe { param($PackageDir, $LinksDir) if ($script:ExePresent) { "$PackageDir\agy.exe" } else { $null } }

function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [switch]$IfMissing, [hashtable]$Fail = @{}, [switch]$ExePresent, [switch]$PinListed)
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:Fail = $Fail
    $script:ExePresent = [bool]$ExePresent
    $script:PinListed = [bool]$PinListed
    $savedLocal = $env:LOCALAPPDATA
    $env:LOCALAPPDATA = 'C:\Users\u\AppData\Local'
    try {
        $out = @(Invoke-InstallAgy -Version $V -Check:$Check -IfMissing:$IfMissing 6>&1)
    } finally {
        $env:LOCALAPPDATA = $savedLocal
    }
    [pscustomobject]@{
        Calls = ($script:Calls -join ' ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}

$synced = New-State
$newerState = New-State @{ Installed = [version]$Newer; Plan = 'newer' }
$olderState = New-State @{ Installed = [version]$Older; Plan = 'upgrade'; Pinned = $true }
$missingState = New-State @{ Exists = $false; Exe = $null; Installed = $null; Plan = 'install'; Pinned = $false; PathResolved = $null; PathKind = 'none' }

Test-Case '-Check で newer (自己更新) なら 0 で何も打たない' '0 []' { $r = Invoke-Flow -States @($newerState) -Check -ExePresent; "$($r.Code) [$($r.Calls)]" }
Test-Case '-IfMissing は入っていれば (古くても) 何も打たない' '1 []' { $r = Invoke-Flow -States @($olderState) -IfMissing -ExePresent; "$($r.Code) [$($r.Calls)]" }
Test-Case '-IfMissing は入っていなければ install → pin add' '0 [install pin list pin add]' { $r = Invoke-Flow -States @($missingState, $synced) -IfMissing; "$($r.Code) [$($r.Calls)]" }
Test-Case 'newer (自己更新) は引数なしでも何も打たず 0' '0 []' { $r = Invoke-Flow -States @($newerState) -ExePresent; "$($r.Code) [$($r.Calls)]" }
Test-Case '古い版を上げるときは download → pin remove → uninstall → install → pin add' '0 [download pin remove uninstall install pin list pin add]' { $r = Invoke-Flow -States @($olderState, $synced) -ExePresent; "$($r.Code) [$($r.Calls)]" }
Test-Case '動いている agy があれば何も打たずに止まる' '1 []' { $r = Invoke-Flow -States @((New-State @{ Installed = [version]$Older; Plan = 'upgrade'; BusyCount = 1 })) -ExePresent; "$($r.Code) [$($r.Calls)]" }
Test-Case '昇格した会話で入っていなければ何も打たずに 1' '1 []' { $r = Invoke-Flow -States @((New-State @{ Exists = $false; Exe = $null; Installed = $null; Plan = 'install'; Pinned = $false; PathResolved = $null; PathKind = 'none'; Elevated = $true; Route = 'elevated' })) -IfMissing; "$($r.Code) [$($r.Calls)]" }
Test-Case 'download が落ちたら何も変えずに止まる' '1 [download]' { $r = Invoke-Flow -States @($olderState) -ExePresent -Fail @{ download = 1 }; "$($r.Code) [$($r.Calls)]" }

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
