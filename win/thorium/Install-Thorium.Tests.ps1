# win/thorium/Install-Thorium.ps1 のうち、副作用の無い関数のテスト。Pester は使わない。
# winget やレジストリに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「Thorium Reader」)。
#
# WSL・Linux から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/thorium/Install-Thorium.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-Thorium.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-Thorium.ps1')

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

$Id = 'EDRLab.Thorium'
$Pc = '13998dff-ad91-57f4-b530-aa7ad6d4fea5'
$V = '3.5.1'

# winget-pkgs の manifests/e/EDRLab/Thorium の版を、winget show --versions の形 (新しい順) にしたもの
$show = @(
    'Found Thorium [EDRLab.Thorium]'
    'Version'
    '-------'
    '3.5.1'
    '3.4.0'
    '3.3.0'
)

# ConvertTo-ThoriumVersion
Test-Case 'X.Y.Z の形を読む' $V { ConvertTo-ThoriumVersion -Text $V }
Test-Case '前後の空白を落とす' $V { ConvertTo-ThoriumVersion -Text "  $V `r" }
Test-Case 'prerelease の版 (- の後ろ付き) は読まない' '' { ConvertTo-ThoriumVersion -Text '3.5.2-alpha.1' }
Test-Case '空なら空' '' { ConvertTo-ThoriumVersion -Text '' }
Test-Case '$null なら空' '' { ConvertTo-ThoriumVersion -Text $null }

# Get-WingetVersionList
Test-Case 'winget show --versions の版の行だけを新しい順に拾う' @('3.5.1', '3.4.0', '3.3.0') { @(Get-WingetVersionList -Lines $show) }

# Select-ThoriumUninstallEntry
$byCode = [pscustomobject]@{ KeyName = $Pc; DisplayName = 'Thorium 3.5.1'; DisplayVersion = '3.5.1'; InstallLocation = 'C:\Users\a\AppData\Local\Programs\Thorium' }
$byNameExact = [pscustomobject]@{ KeyName = 'other1'; DisplayName = 'Thorium'; DisplayVersion = '3.4.0'; InstallLocation = $null }
$byNameVer = [pscustomobject]@{ KeyName = 'other2'; DisplayName = 'Thorium 3.4.0'; DisplayVersion = '3.4.0'; InstallLocation = $null }
$byNameReader = [pscustomobject]@{ KeyName = 'other3'; DisplayName = 'Thorium Reader'; DisplayVersion = '3.3.0'; InstallLocation = $null }
$browser = [pscustomobject]@{ KeyName = 'x1'; DisplayName = 'Thorium Browser'; DisplayVersion = '130.0.0'; InstallLocation = $null }
$helper = [pscustomobject]@{ KeyName = 'x2'; DisplayName = 'ThoriumHelper'; DisplayVersion = '9.9.9'; InstallLocation = $null }
Test-Case 'ProductCode のキーを先に選ぶ' '3.5.1' { (Select-ThoriumUninstallEntry -Entries @($browser, $byNameExact, $byCode) -ProductCode $Pc).DisplayVersion }
Test-Case '{} で囲んだ ProductCode のキーも選ぶ' '3.5.1' {
    $braced = [pscustomobject]@{ KeyName = "{$($Pc.ToUpperInvariant())}"; DisplayName = 'x'; DisplayVersion = '3.5.1'; InstallLocation = $null }
    (Select-ThoriumUninstallEntry -Entries @($braced) -ProductCode $Pc).DisplayVersion
}
Test-Case 'ProductCode のキーが無ければ DisplayName が Thorium に一致するもの' '3.4.0' { (Select-ThoriumUninstallEntry -Entries @($browser, $helper, $byNameExact) -ProductCode $Pc).DisplayVersion }
Test-Case 'DisplayName が Thorium <版> で始まるものも選ぶ' '3.4.0' { (Select-ThoriumUninstallEntry -Entries @($browser, $byNameVer) -ProductCode $Pc).DisplayVersion }
Test-Case 'DisplayName が Thorium Reader で始まるものも選ぶ' '3.3.0' { (Select-ThoriumUninstallEntry -Entries @($browser, $byNameReader) -ProductCode $Pc).DisplayVersion }
Test-Case 'どれも当たらなければ空 (Thorium Browser や ThoriumHelper は拾わない)' '' { Select-ThoriumUninstallEntry -Entries @($browser, $helper) -ProductCode $Pc }
Test-Case '項目が無ければ空' '' { Select-ThoriumUninstallEntry -Entries @() -ProductCode $Pc }

# Get-ThoriumPlan
$t = [version]$V
Test-Case '入っていなければ install' 'install' { Get-ThoriumPlan -Exists $false -Installed $null -Target $t }
Test-Case '版が読めなければ unknown' 'unknown' { Get-ThoriumPlan -Exists $true -Installed $null -Target $t }
Test-Case '古ければ upgrade' 'upgrade' { Get-ThoriumPlan -Exists $true -Installed ([version]'3.4.0') -Target $t }
Test-Case '新しければ newer (下げない)' 'newer' { Get-ThoriumPlan -Exists $true -Installed ([version]'3.6.0') -Target $t }
Test-Case '同じなら none' 'none' { Get-ThoriumPlan -Exists $true -Installed $t -Target $t }

# Test-WingetPinned
Test-Case 'pin list に Id の列があれば true' $true { Test-WingetPinned -Lines @('Name    Id             Version', 'Thorium EDRLab.Thorium 3.5.1') -PackageId $Id }
Test-Case 'pin list に Id が無ければ false' $false { Test-WingetPinned -Lines @('pin が見つかりませんでした') -PackageId $Id }

# Get-WingetCommands
Test-Case 'install は版と user スコープを名指しし、--silent で流す' 'install --id EDRLab.Thorium --exact --source winget --version 3.5.1 --scope user --silent --accept-source-agreements --accept-package-agreements --disable-interactivity' {
    @(Get-WingetCommands -Plan 'install' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'upgrade は --include-pinned も付ける' 'upgrade --id EDRLab.Thorium --exact --source winget --version 3.5.1 --scope user --silent --accept-source-agreements --accept-package-agreements --disable-interactivity --include-pinned' {
    @(Get-WingetCommands -Plan 'upgrade' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'none・newer では何も打たない' 0 { @(Get-WingetCommands -Plan 'none' -PackageId $Id -Version $V).Count }

# Get-ThoriumExitCode
Test-Case '入っていなければ 3' 3 { Get-ThoriumExitCode -State ([pscustomobject]@{ Plan = 'install'; Pinned = $false }) }
Test-Case '同じで pin があれば 0' 0 { Get-ThoriumExitCode -State ([pscustomobject]@{ Plan = 'none'; Pinned = $true }) }
Test-Case '新しくて pin があれば 0' 0 { Get-ThoriumExitCode -State ([pscustomobject]@{ Plan = 'newer'; Pinned = $true }) }
Test-Case '同じでも pin が無ければ 1' 1 { Get-ThoriumExitCode -State ([pscustomobject]@{ Plan = 'none'; Pinned = $false }) }
Test-Case '古ければ 1' 1 { Get-ThoriumExitCode -State ([pscustomobject]@{ Plan = 'upgrade'; Pinned = $true }) }

# Get-ThoriumApplyBlocker
Test-Case '版が読めなければ unknown' 'unknown' { Get-ThoriumApplyBlocker -Plan 'unknown' -Versions @($V) -Target $V }
Test-Case '入れるのに固定した版が winget に無ければ not-listed' 'not-listed' { Get-ThoriumApplyBlocker -Plan 'install' -Versions @('3.6.0') -Target $V }
Test-Case '版の一覧が読めなければ止めない' '' { Get-ThoriumApplyBlocker -Plan 'install' -Versions @() -Target $V }
Test-Case 'newer は止めない' '' { Get-ThoriumApplyBlocker -Plan 'newer' -Versions @('3.6.0') -Target $V }

# Format-ThoriumState
$state = [pscustomobject]@{ Plan = 'none'; Installed = $t; Location = 'C:\Users\a\AppData\Local\Programs\Thorium'; Latest = '3.5.1'; Pinned = $false; Versions = @('3.5.1', '3.4.0') }
Test-Case '状態の表: 見出しと、pin が無い行だけ ⚠' @(
    'Thorium Reader (winget の EDRLab.Thorium)'
    '  入っている版    : 3.5.1 (C:\Users\a\AppData\Local\Programs\Thorium)'
    '  固定した版      : 3.5.1 → そのまま'
    '  winget の最新版 : 3.5.1'
    '⚠ winget pin      : 無し → 足す'
) { (Format-ThoriumState -State $state -Target $V).Text }
$newer = [pscustomobject]@{ Plan = 'newer'; Installed = [version]'3.6.0'; Location = $null; Latest = '3.6.0'; Pinned = $true; Versions = @('3.6.0', '3.5.1') }
Test-Case '状態の表: 新しい版が入っていれば ※ を 2 行 (winget の新しい版・下げない)' 2 {
    @((Format-ThoriumState -State $newer -Target $V) | Where-Object { $_.Text.StartsWith('※') }).Count
}
$missing = [pscustomobject]@{ Plan = 'install'; Installed = $null; Location = $null; Latest = '3.6.0'; Pinned = $false; Versions = @('3.6.0') }
Test-Case '状態の表: 入れるのに固定した版が無ければ ⚠ の行' $true {
    @((Format-ThoriumState -State $missing -Target $V) | Where-Object { $_.Warn -and $_.Text.Contains('winget show --versions に無い') }).Count -eq 1
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件が失敗した"
    exit 1
}
Write-Host '全部通った'
