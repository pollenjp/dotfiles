<#
.SYNOPSIS
WSL と distro (既定は Ubuntu-24.04 を u24 の名前で) が入っていなければ入れる。WSL の機能を入れるときだけ UAC の確認が出て、効くのは再起動の後
(この script は再起動しない)。distro の初めてのユーザーを作るのは対話なので、入れるところまでで止める。

.DESCRIPTION
dotfiles の win/wsl/Install-Wsl.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の Install-Wsl から呼ぶ
(win/README.md の「WSL」)。runner の手順 wsl が、ホストの値の [wsl] (distribution・name) を渡して流す (道具の switch windowsWsl)。

  1. WSL が入っていなければ (%ProgramFiles%\WSL\wsl.exe が無い)、System32 の wsl.exe を UAC で昇格させて wsl --install --no-distribution を
     流す (Virtual Machine Platform と WSL を入れる。確認が 1 回出る)。入れた印 (%LOCALAPPDATA%\dotfiles\state\wsl-install.pending) を置き、
     Windows の再起動を待っている間 (印があり、Component Based Servicing の RebootPending がある) は「再起動で効く」と出して止まる (再起動は
     しない。再起動の後にもう一度流すと印を外して 2 へ進む)。WSL が無いのに、ほかのわけ (Windows Update など) で再起動を待っていれば、入れずに
     再起動してから流し直すよう知らせる
     確かめるとき (-Check) は System32 の wsl.exe を打たない (WSL が無いと、入れるかを聞いてキーを待つことがある)
  2. その名前の distro が無ければ (HKCU の Lxss の DistributionName)、昇格せずに wsl --install --distribution <distro> --name <名前> --no-launch で
     入れる (このユーザーに登録する。--name は WSL 2.4.4 から。古ければ wsl --update を案内する)
  3. 初めてのユーザーを作るのは、wsl -d <名前> を開いたときの対話 (手作業。次にすることとして出す)

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Distribution
wsl --install --distribution に渡す名前 (wsl --list --online の名前)。既定は Ubuntu-24.04。

.PARAMETER Name
登録する distro の名前 (wsl --install --name)。既定は u24。

.PARAMETER Check
入っているかを出すだけで、何も変えない (System32 の wsl.exe も打たない)。入っていれば (入れた後の再起動を待っているときも) 終了コード 0、
入っていなければ 3、直せない差 (WSL が古い・WSL が無く、ほかの更新が再起動を待っている) があれば 1、確かめられなければ 2。

.PARAMETER IfMissing
入っていなければ入れる。入っていれば -Check と同じ (runner の手順 wsl が使う)。付けずに打っても同じことをする。
#>
[CmdletBinding()]
param(
    [string]$Distribution = 'Ubuntu-24.04',
    [string]$Name = 'u24',
    [switch]$Check,
    [switch]$IfMissing
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-Wsl.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# distro の名前に書ける字か (英数字と . _ - だけの 1〜64 字。runner の host.rs の wsl_name_ok と同じ)
function Test-WslName {
    param([string]$Text)
    ($Text.Length -ge 1) -and ($Text.Length -le 64) -and ($Text -cmatch '^[A-Za-z0-9._-]+$')
}

# wsl --version の出力から WSL の版を読む (最初の 2〜4 組の数)。読めなければ $null。行の言葉は表示言語で変わるので、数の形だけを見る
function ConvertFrom-WslVersion {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        $m = [regex]::Match("$line", '\b(\d+\.\d+\.\d+(?:\.\d+)?)\b')
        if ($m.Success) { return $m.Groups[1].Value }
    }
    $null
}

# wsl --install --name を使える版か (2.4.4 から)
function Test-WslNameSupported {
    param([string]$Version)
    if (-not $Version) { return $false }
    try { [version]$Version -ge [version]'2.4.4' } catch { $false }
}

# 状態。Ok (その名前の distro がある)・NoWsl (WSL が入っていない)・Pending (この script が WSL の機能を入れ、Windows の再起動を待っている)・
# RebootFirst (WSL が無く、ほかのわけで Windows が再起動を待っている。再起動してから入れる)・Old (WSL が古く --name を使えない)・
# NoDistro (WSL はあるが distro が無い)。$Marker は、この script が WSL の機能を入れた印があるか (関係の無い再起動待ちと見分ける)
function Get-WslStatus {
    param([string]$WslVersion, [bool]$Registered, [bool]$RebootPending, [bool]$Marker)
    if ($Registered) { return 'Ok' }
    if ($RebootPending -and $Marker) { return 'Pending' }
    if (-not $WslVersion) {
        if ($RebootPending) { return 'RebootFirst' }
        return 'NoWsl'
    }
    if (-not (Test-WslNameSupported -Version $WslVersion)) { return 'Old' }
    'NoDistro'
}

# 終了コード
function Get-WslExitCode {
    param([string]$Status)
    switch ($Status) {
        'Ok' { return 0 }
        'Pending' { return 0 }
        'Old' { return 1 }
        'RebootFirst' { return 1 }
    }
    3
}

# この script が WSL の機能を入れ、再起動を待っている印の置き場所 (%LOCALAPPDATA%\dotfiles\state\wsl-install.pending)。無ければ空
function Get-WslMarkerPath {
    param([string]$LocalAppData)
    if (-not $LocalAppData) { return '' }
    "$($LocalAppData.TrimEnd('\'))\dotfiles\state\wsl-install.pending"
}

# WSL の本体 (WSL 2 からは %ProgramFiles%\WSL に入る)。32 ビットの PowerShell からでも 64 ビットの Program Files を見る。無ければ空
function Get-WslPackageExe {
    param([string]$ProgramW6432, [string]$ProgramFiles)
    $root = if ($ProgramW6432) { $ProgramW6432 } else { $ProgramFiles }
    if (-not $root) { return '' }
    "$($root.TrimEnd('\'))\WSL\wsl.exe"
}

# WSL の機能を入れる引数 (UAC で昇格した wsl.exe に渡す)
function Get-WslEnableArguments { @('--install', '--no-distribution') }

# distro を入れる引数 (昇格せずに。初めてのユーザーを作る対話を出さないよう --no-launch)
function Get-WslInstallArguments {
    param([string]$Distribution, [string]$Name)
    @('--install', '--distribution', $Distribution, '--name', $Name, '--no-launch')
}

# 状態の表の行 (Text と、直すことがあるかの Warn)
function Format-WslState {
    param([string]$Distribution, [string]$Name, [string]$WslVersion, [bool]$Registered, [bool]$RebootPending, [string]$Status)
    [pscustomobject]@{ Text = "WSL (distro $Distribution を $Name の名前で)"; Warn = $false }
    $ver = if ($WslVersion) { $WslVersion } else { '入っていない (%ProgramFiles%\WSL に無い)' }
    [pscustomobject]@{ Text = "  WSL の版        : $ver"; Warn = (-not $WslVersion -and $Status -ne 'Ok') }
    if ($Status -eq 'Pending') {
        [pscustomobject]@{ Text = '⚠ Windows の再起動 : 待っている (入れた WSL の機能は再起動の後に使える)'; Warn = $true }
    } elseif ($RebootPending -and $Status -ne 'Ok') {
        [pscustomobject]@{ Text = '⚠ Windows の再起動 : 待っている (WSL の機能を入れる前の、ほかの更新)'; Warn = $true }
    }
    switch ($Status) {
        'Ok' { [pscustomobject]@{ Text = "  distro $Name     : 入っている"; Warn = $false } }
        'Old' { [pscustomobject]@{ Text = "⚠ distro $Name     : 入っていない (WSL が古く、--name を使えない。2.4.4 から)"; Warn = $true } }
        'NoWsl' { [pscustomobject]@{ Text = "⚠ distro $Name     : 入っていない → WSL の機能を入れてから (UAC の確認が出る。効くのは再起動の後)"; Warn = $true } }
        'RebootFirst' { [pscustomobject]@{ Text = "⚠ distro $Name     : 入っていない → Windows を再起動してから WSL の機能を入れる"; Warn = $true } }
        'Pending' { [pscustomobject]@{ Text = "⚠ distro $Name     : 入っていない → 再起動の後に $Distribution を入れる"; Warn = $true } }
        default { [pscustomobject]@{ Text = "⚠ distro $Name     : 入っていない → $Distribution を入れる"; Warn = $true } }
    }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# System32 の wsl.exe (32 ビットの PowerShell から打っても 64 ビットのものを引けるよう Sysnative も見る)
function Get-WslExe {
    if ($env:SystemRoot) {
        $sysnative = "$($env:SystemRoot.TrimEnd('\'))\Sysnative\wsl.exe"
        if (Test-Path -LiteralPath $sysnative -PathType Leaf) { return $sysnative }
    }
    "$([Environment]::SystemDirectory)\wsl.exe"
}

# wsl.exe を打ち、出力の行と終了コードを返す。WSL_UTF8=1 で UTF-8 で書かせ、コンソールの文字コードが UTF-8 でなければ打つ間だけ UTF-8 にする。
# $Exe を渡さなければ System32 の wsl.exe
function Invoke-Wsl {
    param([string[]]$Arguments, [string]$Exe)
    $ErrorActionPreference = 'Continue'
    $exe = if ($Exe) { $Exe } else { Get-WslExe }
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        return [pscustomobject]@{ ExitCode = 9009; Lines = @("wsl.exe が無い: $exe") }
    }
    $savedUtf8 = $env:WSL_UTF8
    $saved = $null
    try {
        $env:WSL_UTF8 = '1'
        if ([Console]::OutputEncoding.CodePage -ne 65001) {
            $current = [Console]::OutputEncoding
            [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
            $saved = $current
        }
    } catch {
        $saved = $null
    }
    try {
        $lines = @(& $exe @Arguments 2>&1 | ForEach-Object { "$_" } | Where-Object { $_ -notmatch '^\s*$' })
        $code = $LASTEXITCODE
    } finally {
        $env:WSL_UTF8 = $savedUtf8
        if ($null -ne $saved) {
            try { [Console]::OutputEncoding = $saved } catch { }
        }
    }
    [pscustomobject]@{ ExitCode = $code; Lines = $lines }
}

# このユーザーに登録した distro の名前 (HKCU の Lxss の DistributionName)。読めなければ空
function Get-WslRegisteredNames {
    try {
        @(Get-ChildItem -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Lxss' -ErrorAction Stop |
                ForEach-Object { "$($_.GetValue('DistributionName'))" } | Where-Object { $_ })
    } catch {
        @()
    }
}

# Windows の再起動を待っているか (機能を入れた後・Windows Update の後など。Component Based Servicing の RebootPending)
function Test-WslRebootPending {
    Test-Path -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending'
}

# 入っている WSL の版。%ProgramFiles%\WSL\wsl.exe が無ければ $null (入っていない)。System32 の wsl.exe は、WSL が無いと入れるかを聞いて
# キーを待つ (60 秒) ことがあるので、版を読むのには使わない。--version で読めなければ、wsl.exe のファイルの版を見る
function Get-WslVersion {
    $exe = Get-WslPackageExe -ProgramW6432 $env:ProgramW6432 -ProgramFiles $env:ProgramFiles
    if (-not $exe -or -not (Test-Path -LiteralPath $exe -PathType Leaf)) { return $null }
    try {
        $r = Invoke-Wsl -Arguments @('--version') -Exe $exe
        if ($r.ExitCode -eq 0) {
            $v = ConvertFrom-WslVersion -Lines $r.Lines
            if ($v) { return $v }
        }
    } catch {
        # 下のファイルの版で読む
        $null = $_
    }
    try {
        $info = (Get-Item -LiteralPath $exe -ErrorAction Stop).VersionInfo
        ConvertFrom-WslVersion -Lines @("$($info.ProductVersion)", "$($info.FileVersion)")
    } catch {
        $null
    }
}

# この script が WSL の機能を入れた印があるか・置く・外す
function Test-WslMarker {
    $path = Get-WslMarkerPath -LocalAppData $env:LOCALAPPDATA
    [bool]($path -and (Test-Path -LiteralPath $path -PathType Leaf))
}

function Set-WslMarker {
    $path = Get-WslMarkerPath -LocalAppData $env:LOCALAPPDATA
    if (-not $path) { return }
    $dir = Split-Path -Parent $path
    if (-not (Test-Path -LiteralPath $dir)) { $null = New-Item -ItemType Directory -Path $dir -Force }
    Set-Content -LiteralPath $path -Value ((Get-Date).ToString('o')) -Encoding ascii
}

function Remove-WslMarker {
    $path = Get-WslMarkerPath -LocalAppData $env:LOCALAPPDATA
    if ($path -and (Test-Path -LiteralPath $path)) { Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue }
}

# 今の状態を読む (何も変えない)
function Get-WslState {
    param([string]$Name)
    [pscustomobject]@{
        Version       = Get-WslVersion
        Registered    = [bool](@(Get-WslRegisteredNames | Where-Object { $_ -ieq $Name }).Count -gt 0)
        RebootPending = [bool](Test-WslRebootPending)
        Marker        = [bool](Test-WslMarker)
    }
}

# 状態から Get-WslStatus を引く
function Get-WslStateStatus {
    param($State)
    Get-WslStatus -WslVersion $State.Version -Registered $State.Registered -RebootPending $State.RebootPending -Marker $State.Marker
}

# wsl.exe を UAC で昇格させて流し、終わるのを待つ。終了コードを返す (UAC で断った・出せなければ例外)
function Invoke-WslElevated {
    param([string[]]$Arguments)
    $p = Start-Process -FilePath (Get-WslExe) -ArgumentList $Arguments -Verb RunAs -Wait -PassThru -ErrorAction Stop
    $p.ExitCode
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-WslState {
    param([string]$Distribution, [string]$Name, $State, [string]$Status)
    foreach ($row in (Format-WslState -Distribution $Distribution -Name $Name -WslVersion $State.Version -Registered $State.Registered -RebootPending $State.RebootPending -Status $Status)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# 再起動で効くと知らせる行 (runner はこの字の「再起動で効く」を読む)
function Write-WslReboot {
    param([string]$Name)
    Write-Host "再起動で効く: WSL の機能は、Windows を再起動すると使える。再起動の後に dotfiles apply (Install-Wsl) をもう一度流すと $Name を入れる (この script も runner も再起動しない)"
}

# 入れた後に次にすること (初めてのユーザーを作るのは対話なので手作業)
function Write-WslNext {
    param([string]$Name)
    Write-Host "次にすること: wsl -d $Name を開き、Linux のユーザー名とパスワードを決める (初めてだけの対話。runner はしない)。WSL の中の dotfiles は、その中で dotfiles の nix/README.md の手順で入れる"
}

function Invoke-InstallWsl {
    param([string]$Distribution, [string]$Name, [switch]$Check)
    if (-not (Test-WslName -Text $Distribution) -or -not (Test-WslName -Text $Name)) {
        Write-Host "distro と名前は英数字と . _ - だけの 1〜64 字で渡す: $Distribution / $Name"
        return 2
    }
    $state = Get-WslState -Name $Name
    if (-not $Check -and $state.Marker -and -not $state.RebootPending) {
        # 入れた後の再起動が済んだ。印を外して distro へ進む (-Check は何も変えないので外さない)
        Remove-WslMarker
        $state = Get-WslState -Name $Name
    }
    $status = Get-WslStateStatus -State $state
    Write-WslState -Distribution $Distribution -Name $Name -State $state -Status $status
    switch ($status) {
        'Ok' { Write-Host '入っている'; return 0 }
        'Pending' { Write-WslReboot -Name $Name; Write-Host '揃っている (再起動を待っている)'; return 0 }
        'Old' {
            Write-Host "⚠️ WSL が古い ($($state.Version)) → ※ の手順で直す ⚠️" -ForegroundColor Yellow
            Write-Host '※ [段 1: コマンド] PowerShell で wsl --update を打って WSL を上げてから、流し直す'
            return 1
        }
        'RebootFirst' {
            Write-Host '⚠️ Windows が再起動を待っている (WSL を入れる前の、ほかの更新) → ※ の手順で直す ⚠️' -ForegroundColor Yellow
            Write-Host '※ [段 3: 人] Windows を再起動してから、dotfiles apply (Install-Wsl) を流し直す (WSL の機能を入れるのは、ほかの再起動待ちが済んでから)'
            return 1
        }
    }
    if ($Check) {
        $what = if ($status -eq 'NoWsl') { 'WSL' } else { "distro $Name" }
        Write-Host "⚠️ $what が入っていない → Install-Wsl で入れる ⚠️" -ForegroundColor Yellow
        return 3
    }

    if ($status -eq 'NoWsl') {
        $arguments = @(Get-WslEnableArguments)
        Write-Host "UAC で管理者の wsl.exe を起動して、wsl $($arguments -join ' ') を流す (Virtual Machine Platform と WSL を入れる)。Windows のデスクトップに UAC の確認が出たら「はい」を押す"
        try {
            $code = Invoke-WslElevated -Arguments $arguments
            if ($code -eq 0) {
                # 入れた印 (この後の再起動待ちを、関係の無い再起動待ちと見分ける)
                Set-WslMarker
            } else {
                Write-Host "  wsl.exe が終了コード $code で終わった"
            }
        } catch {
            Write-Host "  管理者で起動できなかった (UAC で断った?): $($_.Exception.Message)"
        }
        $state = Get-WslState -Name $Name
        $status = Get-WslStateStatus -State $state
        Write-Host ''
        Write-WslState -Distribution $Distribution -Name $Name -State $state -Status $status
        if ($status -eq 'Pending') {
            Write-WslReboot -Name $Name
            Write-Host '入った (WSL の機能。distro は再起動の後)'
            return 0
        }
        if ($status -ne 'NoDistro') {
            Write-Host '入らなかった。UAC の確認で「はい」を押したかを確かめて、Install-Wsl を打ち直す'
            return 1
        }
        # 再起動の要らない PC (Virtual Machine Platform が初めから on) は、印を外して続けて distro を入れる
        if ($state.Marker) { Remove-WslMarker }
    }

    $arguments = @(Get-WslInstallArguments -Distribution $Distribution -Name $Name)
    Write-Host "wsl $($arguments -join ' ') (distro を落として、このユーザーに入れる。数分かかる)"
    $r = Invoke-Wsl -Arguments $arguments
    $r.Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
    if ($r.ExitCode -ne 0) { Write-Host ('wsl.exe が失敗した (終了コード 0x{0:X8})' -f $r.ExitCode) }

    Write-Host ''
    $after = Get-WslState -Name $Name
    $afterStatus = Get-WslStateStatus -State $after
    Write-WslState -Distribution $Distribution -Name $Name -State $after -Status $afterStatus
    if ($afterStatus -eq 'Ok') {
        Write-WslNext -Name $Name
        Write-Host '入った'
        return 0
    }
    Write-Host "入らなかった。上の出力を見て、Install-Wsl を打ち直す (wsl --list --online に $Distribution があるかも確かめる)"
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える (受け止めないと exit まで届かない)
# -IfMissing は付けなくても同じなので、本体には渡さない (runner がほかの手順と同じ形で呼ぶために受け取る)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallWsl -Distribution $Distribution -Name $Name -Check:$Check)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
