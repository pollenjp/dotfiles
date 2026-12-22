# win/glab/Install-Glab.ps1 のうち、副作用の無い関数のテスト。Pester は使わない。
# winget やレジストリに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「GitLab CLI (glab)」)。
#
# WSL・Linux から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/glab/Install-Glab.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-Glab.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-Glab.ps1')

$script:Failures = 0

# Actual の scriptblock を走らせ、文字列にして Expected と比べる
function Test-Case {
    param([string]$Name, $Expected, [scriptblock]$Actual)
    try {
        $got = & $Actual
    } catch {
        $got = "ERROR: $($_.Exception.Message)"
    }
    $e = @($Expected | ForEach-Object { "$_" }) -join ' '
    $a = @($got | ForEach-Object { "$_" }) -join ' '
    if ([string]::Equals($e, $a, [System.StringComparison]::Ordinal)) {
        Write-Host "ok   $Name"
    } else {
        Write-Host "FAIL $Name"
        Write-Host "     expected: [$e]"
        Write-Host "     actual:   [$a]"
        $script:Failures++
    }
}

$Id = 'GLab.GLab'
$Pc = '{679C50AE-F48A-46D1-9493-77F095E9884D}_is1'
$V = '1.140.0'

# winget-pkgs の manifests/g/GLab/GLab の版を、winget show --versions の形 (新しい順) にしたもの
$show = @(
    'Found GLab [GLab.GLab]'
    'Version'
    '-------'
    '1.140.0'
    '1.139.0'
    '1.130.0'
)

# ConvertTo-GlabVersion
Test-Case 'X.Y.Z の形を読む' $V { ConvertTo-GlabVersion -Text $V }
Test-Case '前後の空白を落とす' $V { ConvertTo-GlabVersion -Text "  $V `r" }
Test-Case 'prerelease の版 (- の後ろ付き) は読まない' '' { ConvertTo-GlabVersion -Text '1.141.0-rc.1' }
Test-Case '空なら空' '' { ConvertTo-GlabVersion -Text '' }
Test-Case '$null なら空' '' { ConvertTo-GlabVersion -Text $null }

# Get-WingetVersionList
Test-Case 'winget show --versions の版の行だけを新しい順に拾う' @('1.140.0', '1.139.0', '1.130.0') { @(Get-WingetVersionList -Lines $show) }

# Select-GlabUninstallEntry
$byCode = [pscustomobject]@{ KeyName = $Pc; DisplayName = 'GLab 1.140.0'; DisplayVersion = '1.140.0'; InstallLocation = 'C:\Users\a\AppData\Local\Programs\glab' }
$byNameExact = [pscustomobject]@{ KeyName = 'other1'; DisplayName = 'GLab'; DisplayVersion = '1.139.0'; InstallLocation = $null }
$byNameVer = [pscustomobject]@{ KeyName = 'other2'; DisplayName = 'GLab 1.130.0'; DisplayVersion = '1.130.0'; InstallLocation = $null }
$otherApp = [pscustomobject]@{ KeyName = 'x1'; DisplayName = 'GLabHelper'; DisplayVersion = '9.9.9'; InstallLocation = $null }
Test-Case 'ProductCode のキーを先に選ぶ' '1.140.0' { (Select-GlabUninstallEntry -Entries @($otherApp, $byNameExact, $byCode) -ProductCode $Pc).DisplayVersion }
Test-Case '大文字小文字の違いがあっても ProductCode で選ぶ' '1.140.0' {
    $lower = [pscustomobject]@{ KeyName = $Pc.ToLowerInvariant(); DisplayName = 'x'; DisplayVersion = '1.140.0'; InstallLocation = $null }
    (Select-GlabUninstallEntry -Entries @($lower) -ProductCode $Pc).DisplayVersion
}
Test-Case 'ProductCode のキーが無ければ DisplayName が GLab に一致するもの' '1.139.0' { (Select-GlabUninstallEntry -Entries @($otherApp, $byNameExact) -ProductCode $Pc).DisplayVersion }
Test-Case 'DisplayName が GLab <版> で始まるものも選ぶ' '1.130.0' { (Select-GlabUninstallEntry -Entries @($otherApp, $byNameVer) -ProductCode $Pc).DisplayVersion }
Test-Case 'どれも当たらなければ空 (GLabHelper は拾わない)' '' { Select-GlabUninstallEntry -Entries @($otherApp) -ProductCode $Pc }
Test-Case '項目が無ければ空' '' { Select-GlabUninstallEntry -Entries @() -ProductCode $Pc }

# Get-GlabPlan
$t = [version]$V
Test-Case 'machine スコープがあれば machine' 'machine' { Get-GlabPlan -MachineExists $true -UserExists $false -Installed $null -Target $t }
Test-Case 'machine と user の両方あっても machine' 'machine' { Get-GlabPlan -MachineExists $true -UserExists $true -Installed $t -Target $t }
Test-Case '入っていなければ install' 'install' { Get-GlabPlan -MachineExists $false -UserExists $false -Installed $null -Target $t }
Test-Case '版が読めなければ unknown' 'unknown' { Get-GlabPlan -MachineExists $false -UserExists $true -Installed $null -Target $t }
Test-Case '古ければ upgrade' 'upgrade' { Get-GlabPlan -MachineExists $false -UserExists $true -Installed ([version]'1.139.0') -Target $t }
Test-Case '新しければ downgrade (固定した版に揃える)' 'downgrade' { Get-GlabPlan -MachineExists $false -UserExists $true -Installed ([version]'1.141.0') -Target $t }
Test-Case '同じなら none' 'none' { Get-GlabPlan -MachineExists $false -UserExists $true -Installed $t -Target $t }

# Test-WingetPinned
Test-Case 'pin list に Id の列があれば true' $true { Test-WingetPinned -Lines @('Name Id        Version', 'GLab GLab.GLab 1.140.0') -PackageId $Id }
Test-Case 'pin list に Id が無ければ false' $false { Test-WingetPinned -Lines @('pin が見つかりませんでした') -PackageId $Id }

# Get-WingetCommands
Test-Case 'install は版と user スコープを名指しし、--silent で流す' 'install --id GLab.GLab --exact --source winget --version 1.140.0 --scope user --silent --accept-source-agreements --accept-package-agreements --disable-interactivity' {
    @(Get-WingetCommands -Plan 'install' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'upgrade は --include-pinned も付ける' 'upgrade --id GLab.GLab --exact --source winget --version 1.140.0 --scope user --silent --accept-source-agreements --accept-package-agreements --disable-interactivity --include-pinned' {
    @(Get-WingetCommands -Plan 'upgrade' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'downgrade は user スコープを uninstall してから版を名指しして install する' @(
    'uninstall --id GLab.GLab --exact --scope user --silent --accept-source-agreements --disable-interactivity'
    'install --id GLab.GLab --exact --source winget --version 1.140.0 --scope user --silent --accept-source-agreements --accept-package-agreements --disable-interactivity'
) {
    @(Get-WingetCommands -Plan 'downgrade' -PackageId $Id -Version $V) | ForEach-Object { $_ -join ' ' }
}
Test-Case 'none・machine・unknown では何も打たない' 0 {
    @(Get-WingetCommands -Plan 'none' -PackageId $Id -Version $V).Count +
    @(Get-WingetCommands -Plan 'machine' -PackageId $Id -Version $V).Count +
    @(Get-WingetCommands -Plan 'unknown' -PackageId $Id -Version $V).Count
}

# Get-GlabExitCode
Test-Case 'machine スコープなら 1' 1 { Get-GlabExitCode -State ([pscustomobject]@{ Plan = 'machine'; Pinned = $false }) }
Test-Case '入っていなければ 3' 3 { Get-GlabExitCode -State ([pscustomobject]@{ Plan = 'install'; Pinned = $false }) }
Test-Case '同じで pin があれば 0' 0 { Get-GlabExitCode -State ([pscustomobject]@{ Plan = 'none'; Pinned = $true }) }
Test-Case '同じでも pin が無ければ 1' 1 { Get-GlabExitCode -State ([pscustomobject]@{ Plan = 'none'; Pinned = $false }) }
Test-Case '古ければ 1' 1 { Get-GlabExitCode -State ([pscustomobject]@{ Plan = 'upgrade'; Pinned = $true }) }
Test-Case '新しければ 1' 1 { Get-GlabExitCode -State ([pscustomobject]@{ Plan = 'downgrade'; Pinned = $true }) }

# Get-GlabApplyBlocker
Test-Case 'machine スコープなら machine' 'machine' { Get-GlabApplyBlocker -Plan 'machine' -Versions @($V) -Target $V -RunningCount 0 }
Test-Case '版が読めなければ unknown' 'unknown' { Get-GlabApplyBlocker -Plan 'unknown' -Versions @($V) -Target $V -RunningCount 0 }
Test-Case '入れるのに固定した版が winget に無ければ not-listed' 'not-listed' { Get-GlabApplyBlocker -Plan 'install' -Versions @('1.141.0') -Target $V -RunningCount 0 }
Test-Case '版の一覧が読めなければ止めない' '' { Get-GlabApplyBlocker -Plan 'install' -Versions @() -Target $V -RunningCount 0 }
Test-Case '入れ替えで glab.exe が動いていれば running' 'running' { Get-GlabApplyBlocker -Plan 'upgrade' -Versions @($V) -Target $V -RunningCount 1 }
Test-Case 'install 時は glab.exe の数では止めない' '' { Get-GlabApplyBlocker -Plan 'install' -Versions @($V) -Target $V -RunningCount 1 }
Test-Case 'none (pin 足しだけ) は glab.exe が動いていても止めない' '' { Get-GlabApplyBlocker -Plan 'none' -Versions @($V) -Target $V -RunningCount 1 }

# Format-GlabState
$state = [pscustomobject]@{
    Plan = 'none'; Installed = $t; Location = 'C:\Users\a\AppData\Local\Programs\glab'
    MachineVersion = $null; MachineLocation = $null
    Latest = '1.140.0'; Pinned = $false; Versions = @('1.140.0', '1.139.0'); RunningCount = 0
}
Test-Case '状態の表: 見出しと、pin が無い行だけ ⚠' @(
    'glab (winget の GLab.GLab)'
    '  入っている版    : 1.140.0 (C:\Users\a\AppData\Local\Programs\glab)'
    '  固定した版      : 1.140.0 → そのまま'
    '  winget の最新版 : 1.140.0'
    '⚠ winget pin      : 無し → 足す'
) { (Format-GlabState -State $state -Target $V).Text }

$machine = [pscustomobject]@{
    Plan = 'machine'; Installed = $null; Location = $null
    MachineVersion = [version]'1.140.0'; MachineLocation = 'C:\Program Files\glab'
    Latest = '1.140.0'; Pinned = $false; Versions = @('1.140.0'); RunningCount = 0
}
Test-Case '状態の表: machine スコープのときは ⚠ の案内行が出る' $true {
    @((Format-GlabState -State $machine -Target $V) | Where-Object { $_.Warn -and $_.Text.Contains('machine スコープの glab が入っている') }).Count -eq 1
}

$running = [pscustomobject]@{
    Plan = 'upgrade'; Installed = [version]'1.139.0'; Location = $null
    MachineVersion = $null; MachineLocation = $null
    Latest = '1.140.0'; Pinned = $true; Versions = @('1.140.0', '1.139.0'); RunningCount = 2
}
Test-Case '状態の表: 入れ替え時に動いていると ⚠ の案内行が出る' $true {
    @((Format-GlabState -State $running -Target $V) | Where-Object { $_.Warn -and $_.Text.Contains('glab.exe が 2 個動いている') }).Count -eq 1
}

$missing = [pscustomobject]@{
    Plan = 'install'; Installed = $null; Location = $null
    MachineVersion = $null; MachineLocation = $null
    Latest = '1.141.0'; Pinned = $false; Versions = @('1.141.0'); RunningCount = 0
}
Test-Case '状態の表: 入れるのに固定した版が無ければ ⚠ の行' $true {
    @((Format-GlabState -State $missing -Target $V) | Where-Object { $_.Warn -and $_.Text.Contains('winget show --versions に無い') }).Count -eq 1
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件が失敗した"
    exit 1
}
Write-Host '全部通った'
