# win/orca/Install-Orca.ps1 のうち、副作用の無い関数のテスト。Pester は使わない。
# winget やレジストリに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「Orca」)。
#
# WSL・Linux から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/orca/Install-Orca.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-Orca.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-Orca.ps1')

$script:Failures = 0

# Actual の scriptblock を走らせ、文字列にして Expected と比べる (Install-T3Code.Tests.ps1 と同じ)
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

$Id = 'StablyAI.Orca'
$Pc = '2b325ec9-0ed1-575f-ad70-e08307aee879'
$V = '1.4.286'

# winget-pkgs の manifests/s/StablyAI/Orca の版を、winget show --versions の形 (新しい順) にしたもの
$show = @(
    'Found Orca [StablyAI.Orca]'
    'Version'
    '-------'
    '1.4.286'
    '1.4.285'
    '1.4.284'
)

# ConvertTo-OrcaVersion
Test-Case 'X.Y.Z の形を読む' $V { ConvertTo-OrcaVersion -Text $V }
Test-Case '前後の空白を落とす' $V { ConvertTo-OrcaVersion -Text "  $V `r" }
Test-Case 'prerelease の版 (- の後ろ付き) は読まない' '' { ConvertTo-OrcaVersion -Text '1.4.287-alpha.1' }
Test-Case '空なら空' '' { ConvertTo-OrcaVersion -Text '' }
Test-Case '$null なら空' '' { ConvertTo-OrcaVersion -Text $null }

# Get-WingetVersionList
Test-Case 'winget show --versions の版の行だけを新しい順に拾う' @('1.4.286', '1.4.285', '1.4.284') { @(Get-WingetVersionList -Lines $show) }

# Select-OrcaUninstallEntry
$byCode = [pscustomobject]@{ KeyName = $Pc; DisplayName = 'Orca 1.4.286'; DisplayVersion = '1.4.286'; InstallLocation = 'C:\Users\a\AppData\Local\Programs\Orca' }
$byNameExact = [pscustomobject]@{ KeyName = 'other1'; DisplayName = 'Orca'; DisplayVersion = '1.4.285'; InstallLocation = $null }
$byNameVer = [pscustomobject]@{ KeyName = 'other2'; DisplayName = 'Orca 1.4.285'; DisplayVersion = '1.4.285'; InstallLocation = $null }
$browser = [pscustomobject]@{ KeyName = 'x1'; DisplayName = 'OrcaSlicer'; DisplayVersion = '2.3.1'; InstallLocation = $null }
$slicer = [pscustomobject]@{ KeyName = 'x3'; DisplayName = 'Orca Slicer'; DisplayVersion = '2.3.1'; InstallLocation = $null }
$helper = [pscustomobject]@{ KeyName = 'x2'; DisplayName = 'OrcaHelper'; DisplayVersion = '9.9.9'; InstallLocation = $null }
Test-Case 'ProductCode のキーを先に選ぶ' '1.4.286' { (Select-OrcaUninstallEntry -Entries @($browser, $byNameExact, $byCode) -ProductCode $Pc).DisplayVersion }
Test-Case '{} で囲んだ ProductCode のキーも選ぶ' '1.4.286' {
    $braced = [pscustomobject]@{ KeyName = "{$($Pc.ToUpperInvariant())}"; DisplayName = 'x'; DisplayVersion = '1.4.286'; InstallLocation = $null }
    (Select-OrcaUninstallEntry -Entries @($braced) -ProductCode $Pc).DisplayVersion
}
Test-Case 'ProductCode のキーが無ければ DisplayName が Orca に一致するもの' '1.4.285' { (Select-OrcaUninstallEntry -Entries @($browser, $helper, $byNameExact) -ProductCode $Pc).DisplayVersion }
Test-Case 'DisplayName が Orca <版> で始まるものも選ぶ' '1.4.285' { (Select-OrcaUninstallEntry -Entries @($browser, $byNameVer) -ProductCode $Pc).DisplayVersion }
Test-Case 'どれも当たらなければ空 (OrcaSlicer・Orca Slicer・OrcaHelper は拾わない)' '' { Select-OrcaUninstallEntry -Entries @($browser, $slicer, $helper) -ProductCode $Pc }
Test-Case '項目が無ければ空' '' { Select-OrcaUninstallEntry -Entries @() -ProductCode $Pc }

# Get-OrcaPlan
$t = [version]$V
Test-Case '入っていなければ install' 'install' { Get-OrcaPlan -Exists $false -Installed $null -Target $t }
Test-Case '版が読めなければ unknown' 'unknown' { Get-OrcaPlan -Exists $true -Installed $null -Target $t }
Test-Case '古ければ upgrade' 'upgrade' { Get-OrcaPlan -Exists $true -Installed ([version]'1.4.285') -Target $t }
Test-Case '新しければ newer (下げない)' 'newer' { Get-OrcaPlan -Exists $true -Installed ([version]'1.4.298') -Target $t }
Test-Case '同じなら none' 'none' { Get-OrcaPlan -Exists $true -Installed $t -Target $t }

# Test-WingetPinned
Test-Case 'pin list に Id の列があれば true' $true { Test-WingetPinned -Lines @('Name    Id             Version', 'Orca StablyAI.Orca 1.4.286') -PackageId $Id }
Test-Case 'pin list に Id が無ければ false' $false { Test-WingetPinned -Lines @('pin が見つかりませんでした') -PackageId $Id }

# Get-WingetCommands
Test-Case 'install は版を名指しし、--scope を付けずに --silent で流す' 'install --id StablyAI.Orca --exact --source winget --version 1.4.286 --silent --accept-source-agreements --accept-package-agreements --disable-interactivity' {
    @(Get-WingetCommands -Plan 'install' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'upgrade は --include-pinned も付ける' 'upgrade --id StablyAI.Orca --exact --source winget --version 1.4.286 --silent --accept-source-agreements --accept-package-agreements --disable-interactivity --include-pinned' {
    @(Get-WingetCommands -Plan 'upgrade' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'none・newer では何も打たない' 0 { @(Get-WingetCommands -Plan 'none' -PackageId $Id -Version $V).Count }

# Get-OrcaExitCode
Test-Case '入っていなければ 3' 3 { Get-OrcaExitCode -State ([pscustomobject]@{ Plan = 'install'; Pinned = $false }) }
Test-Case '同じで pin があれば 0' 0 { Get-OrcaExitCode -State ([pscustomobject]@{ Plan = 'none'; Pinned = $true }) }
Test-Case '新しくて pin があれば 0' 0 { Get-OrcaExitCode -State ([pscustomobject]@{ Plan = 'newer'; Pinned = $true }) }
Test-Case '同じでも pin が無ければ 1' 1 { Get-OrcaExitCode -State ([pscustomobject]@{ Plan = 'none'; Pinned = $false }) }
Test-Case '古ければ 1' 1 { Get-OrcaExitCode -State ([pscustomobject]@{ Plan = 'upgrade'; Pinned = $true }) }

# Get-OrcaApplyBlocker
Test-Case '版が読めなければ unknown' 'unknown' { Get-OrcaApplyBlocker -Plan 'unknown' -Versions @($V) -Target $V }
Test-Case '入れるのに固定した版が winget に無ければ not-listed' 'not-listed' { Get-OrcaApplyBlocker -Plan 'install' -Versions @('1.4.298') -Target $V }
Test-Case '版の一覧が読めなければ止めない' '' { Get-OrcaApplyBlocker -Plan 'install' -Versions @() -Target $V }
Test-Case 'newer は止めない' '' { Get-OrcaApplyBlocker -Plan 'newer' -Versions @('1.4.298') -Target $V }

# Format-OrcaState
$state = [pscustomobject]@{ Plan = 'none'; Installed = $t; Location = 'C:\Users\a\AppData\Local\Programs\Orca'; Latest = '1.4.286'; Pinned = $false; Versions = @('1.4.286', '1.4.285') }
Test-Case '状態の表: 見出しと、pin が無い行だけ ⚠' @(
    'Orca (winget の StablyAI.Orca)'
    '  入っている版    : 1.4.286 (C:\Users\a\AppData\Local\Programs\Orca)'
    '  固定した版      : 1.4.286 → そのまま'
    '  winget の最新版 : 1.4.286'
    '⚠ winget pin      : 無し → 足す'
) { (Format-OrcaState -State $state -Target $V).Text }
$newer = [pscustomobject]@{ Plan = 'newer'; Installed = [version]'1.4.298'; Location = $null; Latest = '1.4.298'; Pinned = $true; Versions = @('1.4.298', '1.4.286') }
Test-Case '状態の表: 新しい版が入っていれば ※ を 2 行 (winget の新しい版・下げない)' 2 {
    @((Format-OrcaState -State $newer -Target $V) | Where-Object { $_.Text.StartsWith('※') }).Count
}
$missing = [pscustomobject]@{ Plan = 'install'; Installed = $null; Location = $null; Latest = '1.4.298'; Pinned = $false; Versions = @('1.4.298') }
Test-Case '状態の表: 入れるのに固定した版が無ければ ⚠ の行' $true {
    @((Format-OrcaState -State $missing -Target $V) | Where-Object { $_.Warn -and $_.Text.Contains('winget show --versions に無い') }).Count -eq 1
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件が失敗した"
    exit 1
}
Write-Host '全部通った'
