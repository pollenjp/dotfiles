# win/wsl/Install-Wsl.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# wsl.exe・レジストリ・UAC の昇格に触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「WSL」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/wsl/Install-Wsl.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-Wsl.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-Wsl.ps1')

$script:Failures = 0

# Actual の scriptblock を走らせ、文字列にして Expected と比べる。
# 関数が無いなどで例外になったら、その文面を結果として失敗にする。
function Test-Case {
    param([string]$Name, $Expected, [scriptblock]$Actual)
    try {
        $got = & $Actual
    } catch {
        $got = "ERROR: $($_.Exception.Message)"
    }
    $e = @($Expected | ForEach-Object { "$_" }) -join ' '
    $a = @($got | ForEach-Object { "$_" }) -join ' '
    # 文化に依存しない比較 (Ordinal)。-ceq は U+FE0F のような無視できる文字を無視するので、締めの行の ⚠️ を見分けられない
    if ([string]::Equals($e, $a, [System.StringComparison]::Ordinal)) {
        Write-Host "ok   $Name"
    } else {
        Write-Host "FAIL $Name"
        Write-Host "     expected: [$e]"
        Write-Host "     actual:   [$a]"
        $script:Failures++
    }
}

# Test-WslName: runner の host.rs の wsl_name_ok と同じ
Test-Case 'distro の名前に書ける字' 'True True True False False False False' {
    (Test-WslName -Text 'u24'), (Test-WslName -Text 'Ubuntu-24.04'), (Test-WslName -Text 'dev_2.u'), (Test-WslName -Text ''), (Test-WslName -Text 'a b'), (Test-WslName -Text "x'y"), (Test-WslName -Text ('a' * 65))
}

# ConvertFrom-WslVersion: wsl --version の出力 (英語・日本語) の最初の版
Test-Case '英語の出力の版' '2.6.1.0' { ConvertFrom-WslVersion -Lines @('WSL version: 2.6.1.0', 'Kernel version: 6.6.87.2-1', 'Windows version: 10.0.26100.4652') }
Test-Case '日本語の出力の版' '2.4.13.0' { ConvertFrom-WslVersion -Lines @('WSL バージョン: 2.4.13.0', 'カーネル バージョン: 5.15.167.4-1') }
Test-Case '版が無ければ空' '' { ConvertFrom-WslVersion -Lines @('Windows Subsystem for Linux is not installed.') }

# Test-WslNameSupported: --name は 2.4.4 から
Test-Case '--name を使える版' 'False True True False' { (Test-WslNameSupported -Version '2.3.26.0'), (Test-WslNameSupported -Version '2.4.4'), (Test-WslNameSupported -Version '3.0.5.0'), (Test-WslNameSupported -Version '') }

# Get-WslStatus・Get-WslExitCode
function Get-Status { param([string]$Version, [bool]$Registered = $false, [bool]$Pending = $false, [bool]$Marker = $false) Get-WslStatus -WslVersion $Version -Registered $Registered -RebootPending $Pending -Marker $Marker }
Test-Case 'distro があれば揃っている (再起動を待っていても)' 'Ok Ok' { (Get-Status '2.6.1.0' $true), (Get-Status $null $true $true $true) }
Test-Case '入れた印があり再起動を待っていれば待つ (WSL の機能を入れた後)' 'Pending Pending' { (Get-Status $null $false $true $true), (Get-Status '2.6.1.0' $false $true $true) }
Test-Case 'WSL が無く、ほかのわけで再起動を待っていれば、再起動してから入れる' 'RebootFirst' { Get-Status $null $false $true $false }
Test-Case 'WSL があれば、ほかのわけの再起動待ちでは止まらず distro へ進む' 'NoDistro' { Get-Status '2.6.1.0' $false $true $false }
Test-Case '入れた印があっても、再起動が済んでいれば進む' 'NoWsl NoDistro' { (Get-Status $null $false $false $true), (Get-Status '2.6.1.0' $false $false $true) }
Test-Case 'WSL が無ければ入っていない' 'NoWsl' { Get-Status $null }
Test-Case '古い WSL は --name を使えない' 'Old' { Get-Status '2.0.14.0' }
Test-Case 'WSL があり distro が無い' 'NoDistro' { Get-Status '2.6.1.0' }
Test-Case '終了コード (揃っている・待っている・古い・再起動が先・入っていない)' '0 0 1 1 3 3' {
    (Get-WslExitCode -Status 'Ok'), (Get-WslExitCode -Status 'Pending'), (Get-WslExitCode -Status 'Old'), (Get-WslExitCode -Status 'RebootFirst'), (Get-WslExitCode -Status 'NoWsl'), (Get-WslExitCode -Status 'NoDistro')
}

# Get-WslMarkerPath・Get-WslPackageExe: 置き場所 (区切りは \ で組む)
Test-Case '入れた印の置き場所' 'C:\Users\u\AppData\Local\dotfiles\state\wsl-install.pending' { Get-WslMarkerPath -LocalAppData 'C:\Users\u\AppData\Local\' }
Test-Case 'LOCALAPPDATA が無ければ空' '' { Get-WslMarkerPath -LocalAppData '' }
Test-Case 'WSL の本体は 64 ビットの Program Files を見る' 'C:\Program Files\WSL\wsl.exe C:\Program Files\WSL\wsl.exe' {
    (Get-WslPackageExe -ProgramW6432 'C:\Program Files' -ProgramFiles 'C:\Program Files (x86)'), (Get-WslPackageExe -ProgramW6432 '' -ProgramFiles 'C:\Program Files\')
}

# 引数
Test-Case 'WSL の機能を入れる引数 (昇格した wsl.exe)' '--install --no-distribution' { (Get-WslEnableArguments) -join ' ' }
Test-Case 'distro を入れる引数 (初めての対話を出さない)' '--install --distribution Ubuntu-24.04 --name u24 --no-launch' { (Get-WslInstallArguments -Distribution 'Ubuntu-24.04' -Name 'u24') -join ' ' }

# Format-WslState: 状態の表の行
function Get-Rows {
    param([string]$Version, [bool]$Registered, [bool]$Pending, [bool]$Marker = $false)
    @(Format-WslState -Distribution 'Ubuntu-24.04' -Name 'u24' -WslVersion $Version -Registered $Registered -RebootPending $Pending -Status (Get-Status $Version $Registered $Pending $Marker))
}
Test-Case '見出し (runner が見出しとして探す字)' 'WSL (distro Ubuntu-24.04 を u24 の名前で)' { (Get-Rows '2.6.1.0' $true $false)[0].Text }
Test-Case '揃っていれば 3 行で、⚠ は無い' '3 0' { $r = Get-Rows '2.6.1.0' $true $false; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case '揃っていれば、ほかのわけの再起動待ちは出さない' '3' { (Get-Rows '2.6.1.0' $true $true).Count }
Test-Case 'WSL が無ければ、入っていない場所を出す' '  WSL の版        : 入っていない (%ProgramFiles%\WSL に無い)' { (Get-Rows $null $false $false)[1].Text }
Test-Case '入っていなければ distro を入れると出す' '⚠ distro u24     : 入っていない → Ubuntu-24.04 を入れる' { (Get-Rows '2.6.1.0' $false $false)[2].Text }
Test-Case '入れた後の再起動を待っていれば、その行を足す' '⚠ Windows の再起動 : 待っている (入れた WSL の機能は再起動の後に使える) ⚠ distro u24     : 入っていない → 再起動の後に Ubuntu-24.04 を入れる' {
    @((Get-Rows $null $false $true $true)[2..3] | ForEach-Object { $_.Text })
}
Test-Case 'ほかのわけの再起動待ちなら、再起動してから入れると出す' '⚠ Windows の再起動 : 待っている (WSL の機能を入れる前の、ほかの更新) ⚠ distro u24     : 入っていない → Windows を再起動してから WSL の機能を入れる' {
    @((Get-Rows $null $false $true)[2..3] | ForEach-Object { $_.Text })
}

# 本体の入口: Linux の pwsh には wsl.exe もレジストリも無いので「入っていない」の 3 (-Check だけ)。名前の誤りは 2
Test-Case '入口: -Check は WSL が無ければ終了コード 3' '3 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-Wsl.ps1') -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*→ Install-Wsl で入れる*')"
}
Test-Case '入口: 書けない名前は終了コード 2' '2' {
    $pwsh = (Get-Process -Id $PID).Path
    $null = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-Wsl.ps1') -Name 'a b' -Check 2>&1)
    "$LASTEXITCODE"
}

# ---------------------------------------------------------------------------
# Invoke-InstallWsl の流れ。wsl.exe・レジストリ・昇格を偽物に差し替えて、昇格するか・打つ引数・再起動の知らせを確かめる。
# ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

function Get-WslState { param([string]$Name) $script:States.Dequeue() }
function Invoke-WslElevated { param([string[]]$Arguments) $script:Calls.Add("elevated $($Arguments -join ' ')"); if ($script:Declined) { throw 'The operation was canceled by the user' } $script:ElevatedCode }
function Invoke-Wsl { param([string[]]$Arguments, [string]$Exe) $script:Calls.Add("wsl $($Arguments -join ' ')"); [pscustomobject]@{ ExitCode = 0; Lines = @() } }
function Set-WslMarker { $script:Calls.Add('marker set') }
function Remove-WslMarker { $script:Calls.Add('marker remove') }

function New-State {
    param([string]$Version = '2.6.1.0', [bool]$Registered = $false, [bool]$Pending = $false, [bool]$Marker = $false)
    [pscustomobject]@{ Version = $Version; Registered = $Registered; RebootPending = $Pending; Marker = $Marker }
}

# 1 回ぶんの流れを走らせ、打ったもの・画面の行・終了コードを返す。$States は Get-WslState が返す順
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [switch]$Declined, [int]$ElevatedCode = 0)
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:Declined = [bool]$Declined
    $script:ElevatedCode = $ElevatedCode
    $out = @(Invoke-InstallWsl -Distribution 'Ubuntu-24.04' -Name 'u24' -Check:$Check 6>&1)
    [pscustomobject]@{
        Calls = ($script:Calls -join ', ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }

$ok = New-State -Registered $true
$noWsl = New-State -Version $null
$pending = New-State -Version $null -Pending $true -Marker $true
$noDistro = New-State
Test-Case '-Check は入っていれば 0 で、何も打たない' '0 [] 入っている' { $r = Invoke-Flow -States @($ok) -Check; "$($r.Code) [$($r.Calls)] $(Get-LastLine $r.Text)" }
Test-Case '-Check は WSL が無ければ 3 で、何も打たず、Install-Wsl で入れると出す' '3 [] True' {
    $r = Invoke-Flow -States @($noWsl) -Check; "$($r.Code) [$($r.Calls)] $((Get-LastLine $r.Text).Contains('→ Install-Wsl で入れる'))"
}
Test-Case '入れた後の再起動を待っていれば 0 で、何も打たず「再起動で効く」と出す' '0 [] True' { $r = Invoke-Flow -States @($pending); "$($r.Code) [$($r.Calls)] $($r.Text.Contains('再起動で効く'))" }
Test-Case 'WSL が無く、ほかのわけで再起動を待っていれば、何も打たずに 1 で、再起動してから流し直すと出す' '1 [] True True' {
    $r = Invoke-Flow -States @((New-State -Version $null -Pending $true))
    "$($r.Code) [$($r.Calls)] $($r.Text.Contains('→ ※ の手順で直す')) $($r.Text.Contains('※ [段 3: 人] Windows を再起動してから'))"
}
Test-Case 'WSL が無ければ、昇格した wsl.exe で WSL の機能だけを入れ、印を置き、再起動を待つなら「再起動で効く」と出して 0 (distro は入れない・再起動しない)' '0 [elevated --install --no-distribution, marker set] True' {
    $r = Invoke-Flow -States @($noWsl, $pending); "$($r.Code) [$($r.Calls)] $($r.Text.Contains('再起動で効く'))"
}
Test-Case '昇格した wsl.exe が失敗したら印を置かない' '1 [elevated --install --no-distribution] True' {
    $r = Invoke-Flow -States @($noWsl, $noWsl) -ElevatedCode 1; "$($r.Code) [$($r.Calls)] $($r.Text -like '*終了コード 1 で終わった*')"
}
Test-Case '再起動の要らない PC は、印を外して続けて distro を昇格せずに入れ、次にすることを出す' '0 [elevated --install --no-distribution, marker set, marker remove, wsl --install --distribution Ubuntu-24.04 --name u24 --no-launch] True' {
    $r = Invoke-Flow -States @($noWsl, (New-State -Marker $true), $ok); "$($r.Code) [$($r.Calls)] $($r.Text.Contains('次にすること: wsl -d u24 を開き'))"
}
Test-Case '再起動の後は、印を外して distro を入れる' '0 [marker remove, wsl --install --distribution Ubuntu-24.04 --name u24 --no-launch] 入った' {
    $r = Invoke-Flow -States @((New-State -Marker $true), $noDistro, $ok); "$($r.Code) [$($r.Calls)] $(Get-LastLine $r.Text)"
}
Test-Case '-Check は再起動の後でも印を外さない (何も変えない)' '3 []' { $r = Invoke-Flow -States @((New-State -Marker $true)) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case 'distro が無ければ昇格せずに入れる' '0 [wsl --install --distribution Ubuntu-24.04 --name u24 --no-launch] 入った' { $r = Invoke-Flow -States @($noDistro, $ok); "$($r.Code) [$($r.Calls)] $(Get-LastLine $r.Text)" }
Test-Case 'UAC で断ったら、入らずに 1' '1 True' { $r = Invoke-Flow -States @($noWsl, $noWsl) -Declined; "$($r.Code) $($r.Text -like '*UAC で断った*')" }
Test-Case '古い WSL は何も打たずに 1 で、wsl --update を案内する' '1 [] True' {
    $r = Invoke-Flow -States @((New-State -Version '2.0.14.0')); "$($r.Code) [$($r.Calls)] $($r.Text.Contains('※ [段 1: コマンド] PowerShell で wsl --update'))"
}
Test-Case 'distro を入れても入っていなければ 1 で、打ち直し方を出す' '1 True' { $r = Invoke-Flow -States @($noDistro, $noDistro); "$($r.Code) $($r.Text -like '*Install-Wsl を打ち直す*')" }

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
