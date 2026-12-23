# win/aws-cli/Install-AwsCli.ps1 のうち、副作用の無い関数のテスト。Pester は使わない。
# winget やレジストリに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「AWS CLI」)。
#
# WSL・Linux から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/aws-cli/Install-AwsCli.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-AwsCli.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-AwsCli.ps1')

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

$Id = 'Amazon.AWSCLI'
$V = '2.44.1'

# winget-pkgs の manifests/a/Amazon/AWSCLI の版を、winget show --versions の形 (新しい順) にしたもの
$show = @(
    'Found AWS Command Line Interface [Amazon.AWSCLI]'
    'Version'
    '-------'
    '2.44.7'
    '2.44.1'
    '2.43.7'
)

# ConvertTo-AwsCliVersion
Test-Case 'X.Y.Z の形を読む' $V { ConvertTo-AwsCliVersion -Text $V }
Test-Case 'MSI の DisplayVersion (X.Y.Z.0) を 3 桁に揃えて読む' $V { ConvertTo-AwsCliVersion -Text '2.44.1.0' }
Test-Case '2.44.1 と 2.44.1.0 は [version] として等しい' $true {
    (ConvertTo-AwsCliVersion -Text '2.44.1') -eq (ConvertTo-AwsCliVersion -Text '2.44.1.0')
}
Test-Case '前後の空白を落とす' $V { ConvertTo-AwsCliVersion -Text "  $V.0 `r" }
Test-Case '4 桁目が 0 以外の版は読まない' '' { ConvertTo-AwsCliVersion -Text '2.44.1.5' }
Test-Case 'prerelease の版 (- の後ろ付き) は読まない' '' { ConvertTo-AwsCliVersion -Text '2.44.0-credsd-preview' }
Test-Case '空なら空' '' { ConvertTo-AwsCliVersion -Text '' }
Test-Case '$null なら空' '' { ConvertTo-AwsCliVersion -Text $null }

# Get-WingetVersionList
Test-Case 'winget show --versions の版の行だけを新しい順に拾う' @('2.44.7', '2.44.1', '2.43.7') { @(Get-WingetVersionList -Lines $show) }

# ConvertTo-AwsCliUninstallEntry
Test-Case 'UserData 相当の詰めた GUID の KeyName と InstallProperties から項目を作る' '21D171710EBE5AB49985618534297701|AWS Command Line Interface v2 (User)|2.44.1.0|' {
    $e = ConvertTo-AwsCliUninstallEntry -KeyName '21D171710EBE5AB49985618534297701' -Props ([pscustomobject]@{
            DisplayName     = 'AWS Command Line Interface v2 (User)'
            DisplayVersion  = '2.44.1.0'
            InstallLocation = ''
        })
    "$($e.KeyName)|$($e.DisplayName)|$($e.DisplayVersion)|$($e.InstallLocation)"
}
Test-Case 'Props が $null なら空' '' { ConvertTo-AwsCliUninstallEntry -KeyName 'x' -Props $null }

# Select-AwsCliUserEntry / Select-AwsCliMachineEntry
$userV2 = [pscustomobject]@{ KeyName = '{17171D12-EBE0-4BA5-9958-165843927710}'; DisplayName = 'AWS Command Line Interface v2 (User)'; DisplayVersion = '2.44.1.0'; InstallLocation = 'C:\Users\a\AppData\Local\Programs\Amazon\AWSCLIV2\' }
$userV2Packed = [pscustomobject]@{ KeyName = '21D171710EBE5AB49985618534297701'; DisplayName = 'AWS Command Line Interface v2 (User)'; DisplayVersion = '2.44.1.0'; InstallLocation = '' }
$machineV2 = [pscustomobject]@{ KeyName = '{0E5A1B8D-1746-4A5D-8D52-451EE5310D8C}'; DisplayName = 'AWS Command Line Interface v2'; DisplayVersion = '2.44.1.0'; InstallLocation = 'C:\Program Files\Amazon\AWSCLIV2\' }
$legacyV1 = [pscustomobject]@{ KeyName = '{11111111-2222-3333-4444-555555555555}'; DisplayName = 'AWS Command Line Interface'; DisplayVersion = '1.30.0'; InstallLocation = $null }
$otherApp = [pscustomobject]@{ KeyName = 'x1'; DisplayName = 'AWS Command Line Interface Helper'; DisplayVersion = '9.9.9'; InstallLocation = $null }
$otherUserApp = [pscustomobject]@{ KeyName = 'x2'; DisplayName = 'AWS Command Line Interface v2 (User) Helper'; DisplayVersion = '9.9.9'; InstallLocation = $null }

Test-Case 'user 用: (User) のみを選ぶ (machine v2 / v1 が混ざっていても (User) を選ぶ)' '2.44.1.0' { (Select-AwsCliUserEntry -Entries @($otherApp, $machineV2, $legacyV1, $userV2)).DisplayVersion }
Test-Case 'user 用: UserData 相当の詰めた GUID の KeyName でも DisplayVersion を拾える' '2.44.1.0' { (Select-AwsCliUserEntry -Entries @($otherApp, $userV2Packed)).DisplayVersion }
Test-Case 'user 用: machine スコープの v2 / v1 は拾わない' '' { Select-AwsCliUserEntry -Entries @($otherApp, $machineV2, $legacyV1, $otherUserApp) }
Test-Case 'user 用: 項目が無ければ空' '' { Select-AwsCliUserEntry -Entries @() }

Test-Case 'machine 用: HKLM 相当の一覧に (User) があっても machine スコープとして拾わない' '' { Select-AwsCliMachineEntry -Entries @($otherApp, $userV2, $userV2Packed) }
Test-Case 'machine 用: AWS Command Line Interface v2 を選ぶ' '2.44.1.0' { (Select-AwsCliMachineEntry -Entries @($otherApp, $userV2, $machineV2)).DisplayVersion }
Test-Case 'machine 用: v1 の AWS Command Line Interface も検知対象として選ぶ ((User) は拾わない)' '1.30.0' { (Select-AwsCliMachineEntry -Entries @($otherApp, $userV2, $legacyV1)).DisplayVersion }
Test-Case 'machine 用: v2 と v1 が両方あるときは v2 を優先する' '2.44.1.0' { (Select-AwsCliMachineEntry -Entries @($legacyV1, $machineV2)).DisplayVersion }
Test-Case 'machine 用: 別アプリ (Helper) は拾わない' '' { Select-AwsCliMachineEntry -Entries @($otherApp, $otherUserApp) }
Test-Case 'machine 用: 項目が無ければ空' '' { Select-AwsCliMachineEntry -Entries @() }

# Resolve-AwsCliUserEntry
Test-Case 'user 解決: HKCU に (User) があればそれを返す' '2.44.1.0' {
    (Resolve-AwsCliUserEntry -HkcuEntries @($userV2) -UserDataAvailable $false).DisplayVersion
}
Test-Case 'user 解決: HKCU が空でも現在ユーザー SID の UserData (詰めた GUID) から (User) を拾う' '2.44.1.0' {
    (Resolve-AwsCliUserEntry -HkcuEntries @() -UserDataAvailable $true -UserDataEntries @($otherApp, $userV2Packed)).DisplayVersion
}
Test-Case 'user 解決: UserData が読めて空なら、HKLM に他ユーザーの (User) があってもフォールバックしない' '' {
    Resolve-AwsCliUserEntry -HkcuEntries @() -UserDataAvailable $true -UserDataEntries @() -FallbackHklmEntries @($userV2) -UserBinaryExists $true
}
Test-Case 'user 解決: UserData が読めないときは、aws.exe があれば HKLM から (User) を拾う (machine v2 は拾わない)' '2.44.1.0' {
    (Resolve-AwsCliUserEntry -HkcuEntries @() -UserDataAvailable $false -FallbackHklmEntries @($machineV2, $userV2) -UserBinaryExists $true).DisplayVersion
}
Test-Case 'user 解決: UserData が読めず aws.exe も無ければ、HKLM に (User) があっても拾わない' '' {
    Resolve-AwsCliUserEntry -HkcuEntries @() -UserDataAvailable $false -FallbackHklmEntries @($userV2) -UserBinaryExists $false
}

# Get-AwsCliPlan
$t = [version]$V
Test-Case 'machine スコープがあれば machine' 'machine' { Get-AwsCliPlan -MachineExists $true -UserExists $false -Installed $null -Target $t }
Test-Case 'machine と user の両方あっても machine' 'machine' { Get-AwsCliPlan -MachineExists $true -UserExists $true -Installed $t -Target $t }
Test-Case '入っていなければ install' 'install' { Get-AwsCliPlan -MachineExists $false -UserExists $false -Installed $null -Target $t }
Test-Case '版が読めなければ unknown' 'unknown' { Get-AwsCliPlan -MachineExists $false -UserExists $true -Installed $null -Target $t }
Test-Case '古ければ upgrade' 'upgrade' { Get-AwsCliPlan -MachineExists $false -UserExists $true -Installed ([version]'2.43.7') -Target $t }
Test-Case '新しければ downgrade (固定した版に揃える)' 'downgrade' { Get-AwsCliPlan -MachineExists $false -UserExists $true -Installed ([version]'2.44.7') -Target $t }
Test-Case '同じなら none' 'none' { Get-AwsCliPlan -MachineExists $false -UserExists $true -Installed $t -Target $t }

# Test-WingetPinned
Test-Case 'pin list に Id の列があれば true' $true { Test-WingetPinned -Lines @('Name Id            Version', 'AWS  Amazon.AWSCLI 2.44.1') -PackageId $Id }
Test-Case 'pin list に Id が無ければ false' $false { Test-WingetPinned -Lines @('pin が見つかりませんでした') -PackageId $Id }

# Get-WingetCommands
Test-Case 'install は版と user スコープを名指しし、--silent で流す' 'install --id Amazon.AWSCLI --exact --source winget --version 2.44.1 --scope user --silent --accept-source-agreements --accept-package-agreements --disable-interactivity' {
    @(Get-WingetCommands -Plan 'install' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'upgrade は --include-pinned も付ける' 'upgrade --id Amazon.AWSCLI --exact --source winget --version 2.44.1 --scope user --silent --accept-source-agreements --accept-package-agreements --disable-interactivity --include-pinned' {
    @(Get-WingetCommands -Plan 'upgrade' -PackageId $Id -Version $V)[0] -join ' '
}
Test-Case 'downgrade は user スコープを uninstall してから版を名指しして install する' @(
    'uninstall --id Amazon.AWSCLI --exact --scope user --silent --accept-source-agreements --disable-interactivity'
    'install --id Amazon.AWSCLI --exact --source winget --version 2.44.1 --scope user --silent --accept-source-agreements --accept-package-agreements --disable-interactivity'
) {
    @(Get-WingetCommands -Plan 'downgrade' -PackageId $Id -Version $V) | ForEach-Object { $_ -join ' ' }
}
Test-Case 'none・machine・unknown では何も打たない' 0 {
    @(Get-WingetCommands -Plan 'none' -PackageId $Id -Version $V).Count +
    @(Get-WingetCommands -Plan 'machine' -PackageId $Id -Version $V).Count +
    @(Get-WingetCommands -Plan 'unknown' -PackageId $Id -Version $V).Count
}

# Get-AwsCliExitCode
Test-Case 'machine スコープなら 1' 1 { Get-AwsCliExitCode -State ([pscustomobject]@{ Plan = 'machine'; Pinned = $false }) }
Test-Case '入っていなければ 3' 3 { Get-AwsCliExitCode -State ([pscustomobject]@{ Plan = 'install'; Pinned = $false }) }
Test-Case '同じで pin があれば 0' 0 { Get-AwsCliExitCode -State ([pscustomobject]@{ Plan = 'none'; Pinned = $true }) }
Test-Case '同じでも pin が無ければ 1' 1 { Get-AwsCliExitCode -State ([pscustomobject]@{ Plan = 'none'; Pinned = $false }) }
Test-Case '古ければ 1' 1 { Get-AwsCliExitCode -State ([pscustomobject]@{ Plan = 'upgrade'; Pinned = $true }) }
Test-Case '新しければ 1' 1 { Get-AwsCliExitCode -State ([pscustomobject]@{ Plan = 'downgrade'; Pinned = $true }) }

# Get-AwsCliApplyBlocker
Test-Case 'machine スコープなら machine' 'machine' { Get-AwsCliApplyBlocker -Plan 'machine' -Versions @($V) -Target $V -RunningCount 0 }
Test-Case '版が読めなければ unknown' 'unknown' { Get-AwsCliApplyBlocker -Plan 'unknown' -Versions @($V) -Target $V -RunningCount 0 }
Test-Case '入れるのに固定した版が winget に無ければ not-listed' 'not-listed' { Get-AwsCliApplyBlocker -Plan 'install' -Versions @('2.44.7') -Target $V -RunningCount 0 }
Test-Case '版の一覧が読めなければ止めない' '' { Get-AwsCliApplyBlocker -Plan 'install' -Versions @() -Target $V -RunningCount 0 }
Test-Case '入れ替えで aws.exe が動いていれば running' 'running' { Get-AwsCliApplyBlocker -Plan 'upgrade' -Versions @($V) -Target $V -RunningCount 1 }
Test-Case 'install 時は aws.exe の数では止めない' '' { Get-AwsCliApplyBlocker -Plan 'install' -Versions @($V) -Target $V -RunningCount 1 }
Test-Case 'none (pin 足しだけ) は aws.exe が動いていても止めない' '' { Get-AwsCliApplyBlocker -Plan 'none' -Versions @($V) -Target $V -RunningCount 1 }

# Format-AwsCliState
$state = [pscustomobject]@{
    Plan = 'none'; Installed = $t; Location = 'C:\Users\a\AppData\Local\Programs\Amazon\AWSCLIV2'
    MachineVersion = $null; MachineLocation = $null
    Latest = '2.44.1'; Pinned = $false; Versions = @('2.44.1', '2.43.7'); RunningCount = 0
}
Test-Case '状態の表: 見出しと、pin が無い行だけ ⚠' @(
    'aws-cli (winget の Amazon.AWSCLI)'
    '  入っている版    : 2.44.1 (C:\Users\a\AppData\Local\Programs\Amazon\AWSCLIV2)'
    '  固定した版      : 2.44.1 → そのまま'
    '  winget の最新版 : 2.44.1'
    '⚠ winget pin      : 無し → 足す'
) { (Format-AwsCliState -State $state -Target $V).Text }

$machine = [pscustomobject]@{
    Plan = 'machine'; Installed = $null; Location = $null
    MachineVersion = [version]'2.44.1'; MachineLocation = 'C:\Program Files\Amazon\AWSCLIV2'
    Latest = '2.44.1'; Pinned = $false; Versions = @('2.44.1'); RunningCount = 0
}
Test-Case '状態の表: machine スコープのときは ⚠ の案内行が出る' $true {
    @((Format-AwsCliState -State $machine -Target $V) | Where-Object { $_.Warn -and $_.Text.Contains('machine スコープの AWS CLI が入っている') }).Count -eq 1
}

$running = [pscustomobject]@{
    Plan = 'upgrade'; Installed = [version]'2.43.7'; Location = $null
    MachineVersion = $null; MachineLocation = $null
    Latest = '2.44.1'; Pinned = $true; Versions = @('2.44.1', '2.43.7'); RunningCount = 2
}
Test-Case '状態の表: 入れ替え時に動いていると ⚠ の案内行が出る' $true {
    @((Format-AwsCliState -State $running -Target $V) | Where-Object { $_.Warn -and $_.Text.Contains('aws.exe が 2 個動いている') }).Count -eq 1
}

$missing = [pscustomobject]@{
    Plan = 'install'; Installed = $null; Location = $null
    MachineVersion = $null; MachineLocation = $null
    Latest = '2.44.7'; Pinned = $false; Versions = @('2.44.7'); RunningCount = 0
}
Test-Case '状態の表: 入れるのに固定した版が無ければ ⚠ の行' $true {
    @((Format-AwsCliState -State $missing -Target $V) | Where-Object { $_.Warn -and $_.Text.Contains('winget show --versions に無い') }).Count -eq 1
}

# Invoke-InstallAwsCli: 導入後の winget pin add 前の存在確認に共通化した Get-AwsCliUserEntry を使う
Test-Case '導入後の pin 追加: Get-AwsCliUserEntry が user 登録を返せば winget pin add を打つ' '0|install|pin add' {
    $wingetCalls = [System.Collections.Generic.List[string]]::new()
    $states = [System.Collections.Generic.Queue[object]]::new()
    $states.Enqueue([pscustomobject]@{
            MachineExists = $false; MachineVersion = $null; MachineLocation = $null
            Exists = $false; Location = $null; Installed = $null
            Plan = 'install'; Pinned = $false; Versions = @($V); Latest = $V; RunningCount = 0
        })
    $states.Enqueue([pscustomobject]@{
            MachineExists = $false; MachineVersion = $null; MachineLocation = $null
            Exists = $true; Location = ''; Installed = $t
            Plan = 'none'; Pinned = $true; Versions = @($V); Latest = $V; RunningCount = 0
        })
    function Get-Command { param($Name, $ErrorAction) [pscustomobject]@{ Name = 'winget' } }
    function Get-AwsCliState { param($PackageId, $Target) $states.Dequeue() }
    function Get-AwsCliUserEntry { $userV2Packed }
    function Invoke-Winget {
        param([string[]]$Arguments)
        if ($Arguments[0] -eq 'pin') {
            $wingetCalls.Add("pin $($Arguments[1])")
            return [pscustomobject]@{ ExitCode = 0; Lines = @('There are no pins configured.') }
        }
        $wingetCalls.Add($Arguments[0])
        [pscustomobject]@{ ExitCode = 0; Lines = @() }
    }
    function Write-Host { param($Object, $ForegroundColor) }
    $code = Invoke-InstallAwsCli -Version $V
    $installCalled = @($wingetCalls | Where-Object { $_ -eq 'install' }) -join ','
    $pinAddCalled = @($wingetCalls | Where-Object { $_ -eq 'pin add' }) -join ','
    "$code|$installCalled|$pinAddCalled"
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件が失敗した"
    exit 1
}
Write-Host '全部通った'
