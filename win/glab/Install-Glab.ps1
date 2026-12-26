<#
.SYNOPSIS
Windows の GitLab CLI (glab。winget の GLab.GLab) を、決めた版に揃える。

.DESCRIPTION
dotfiles の win/glab/Install-Glab.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-Glab から呼ぶ (win/README.md の「GitLab CLI (glab)」)。

winget の GLab.GLab は Inno Setup の installer で、user スコープ (/CURRENTUSER、%LocalAppData%\Programs\glab) と
machine スコープ (/ALLUSERS、%ProgramFiles%\glab) がある。
ここでは user スコープ (--scope user --silent) で入れるため、管理者の権限は要らず、UAC の確認は出ない。

glab は常駐しない CLI ツールなので、runner (手順 glab。ホストの値の [tools] windowsGlab = true のマシンだけ) は
入っていないときの導入だけでなく、版のずれや pin 無しも揃える (Policy::Sync)。
ただし machine スコープ (HKLM) の GLab が既に入っているときは二重インストールを避けるため手を出さず、
machine スコープを外す手順を案内する。また glab.exe が実行中のときは入れ替えずに終わらせるよう案内する。

入っている版は、winget の manifest の ProductCode ({679C50AE-F48A-46D1-9493-77F095E9884D}_is1) の
Uninstall キーの DisplayVersion で読む (winget list の表は表示言語で列が変わるので読まない)。
そのキーが無ければ、DisplayName が GLab に一致または GLab <空白> で始まるものを見る。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Version
固定する版。winget show --id GLab.GLab --versions に出る値。版を変えるときはここの既定値を変える (win/README.md の「GitLab CLI (glab) の新しい版が出たとき」)。

.PARAMETER Check
今の状態と固定した版との差を出すだけで、何も変えない。揃っていれば終了コード 0、
差があれば 1、入っていなければ 3、確かめられなければ 2。

.PARAMETER IfMissing
入っていなければ固定した版を入れて pin を足す。入っていれば -Check と同じで、入れ替えはしない。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing
)

$script:GlabScriptRoot = $PSScriptRoot
$winPinsHelper = @(
    (Join-Path (Join-Path (Split-Path -Parent $PSScriptRoot) 'pins') 'WinPins.ps1'),
    (Join-Path $PSScriptRoot 'WinPins.ps1')
) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
if (-not $winPinsHelper) {
    $missing = "固定版の読み込みヘルパー (WinPins.ps1) が $PSScriptRoot に無い。dotfiles apply で配り直す"
    if ($MyInvocation.InvocationName -eq '.') { throw $missing }
    Write-Host $missing -ForegroundColor Red
    exit 2
}
. $winPinsHelper

function Get-GlabDefaultVersion { Get-WinPinVersion -Name 'glab' -ScriptRoot $script:GlabScriptRoot }
function Get-GlabPackageId { Get-WinPinPackageId -Name 'glab' -ScriptRoot $script:GlabScriptRoot }

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-Glab.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 版の文字列 ("1.140.0") を [version] にする。数字を . でつないだ 3 個の形でなければ $null
# (winget の GLab.GLab の版と、Uninstall キーの DisplayVersion はどちらも X.Y.Z)
function ConvertTo-GlabVersion {
    param([string]$Text)
    $v = $null
    if (("$Text" -match '^\s*(\d+\.\d+\.\d+)\s*$') -and [version]::TryParse($Matches[1], [ref]$v)) {
        return $v
    }
    $null
}

# winget show --versions の出力から、版の行だけを上から順 (= 新しい順) に拾う。
# 呼ぶ側は @() で包む (1 つも無いと $null にほどける)
function Get-WingetVersionList {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        if ("$line" -match '^\s*(\d+(\.\d+)+(-[0-9A-Za-z][0-9A-Za-z.-]*)?)\s*$') { $Matches[1] }
    }
}

# Uninstall の項目 (KeyName・DisplayName・DisplayVersion・InstallLocation の組) から GLab のものを 1 つ選ぶ。
# ProductCode のキーがあればそれ、無ければ DisplayName が GLab に一致するか GLab <空白> で始まるもの (最初のもの)。
# 別アプリは拾わない。無ければ $null
function Select-GlabUninstallEntry {
    param([object[]]$Entries, [string]$ProductCode)
    $entries = @($Entries | Where-Object { $_ })
    $bareCode = $ProductCode -replace '[{}]', ''
    foreach ($e in $entries) {
        $k = "$($e.KeyName)"
        if (($k -ieq $ProductCode) -or ($k -ieq $bareCode) -or ($k -ieq "{$bareCode}")) { return $e }
    }
    foreach ($e in $entries) {
        if ("$($e.DisplayName)" -match '^GLab(\s|$)') { return $e }
    }
    $null
}

# machine スコープ・user スコープの有無・入っている版・固定した版から、することを決める
#   machine:   machine スコープ (HKLM) に入っている (手を出さない)
#   install:   入っていない
#   upgrade:   古い (winget upgrade で上げる)
#   downgrade: 新しい (winget uninstall → install で固定した版に揃える)
#   unknown:   版が読めない
#   none:      同じ
function Get-GlabPlan {
    param([bool]$MachineExists, [bool]$UserExists, [version]$Installed, [version]$Target)
    if ($MachineExists) { return 'machine' }
    if (-not $UserExists) { return 'install' }
    if ($null -eq $Installed) { return 'unknown' }
    if ($Installed -lt $Target) { return 'upgrade' }
    if ($Installed -gt $Target) { return 'downgrade' }
    'none'
}

# winget pin list の出力に、その Id を列に持つ行があるか
function Test-WingetPinned {
    param([string[]]$Lines, [string]$PackageId)
    foreach ($line in $Lines) {
        if (($line -split '\s+') -ccontains $PackageId) { return $true }
    }
    $false
}

# plan ごとに打つ winget の引数 (配列の配列)。どれも user スコープの Inno Setup installer を選ぶ (--scope user --silent。UAC は出ない)。
# upgrade には --include-pinned を付ける (この script が足した pin に止められないよう)。
# downgrade は winget upgrade が下げを受け付けないため、user スコープを外してから固定した版を入れ直す
function Get-WingetCommands {
    param([string]$Plan, [string]$PackageId, [string]$Version)
    $common = @('--id', $PackageId, '--exact', '--source', 'winget', '--version', $Version, '--scope', 'user', '--silent')
    $tail = @('--accept-source-agreements', '--accept-package-agreements', '--disable-interactivity')
    $uninstall = @('uninstall', '--id', $PackageId, '--exact', '--scope', 'user', '--silent', '--accept-source-agreements', '--disable-interactivity')
    switch ($Plan) {
        'install' { , (@('install') + $common + $tail) }
        'upgrade' { , (@('upgrade') + $common + $tail + @('--include-pinned')) }
        'downgrade' {
            @($uninstall)
            @('install') + $common + $tail
        }
    }
}

# 終了コード。machine スコープなら 1 (runner が入れにいかない)、入っていなければ 3、版と pin が揃っていれば 0、ほかは 1
function Get-GlabExitCode {
    param($State)
    if ($State.Plan -eq 'machine') { return 1 }
    if ($State.Plan -eq 'install') { return 3 }
    if (($State.Plan -eq 'none') -and $State.Pinned) { return 0 }
    1
}

# 揃える前に止める理由。無ければ $null
#   machine:    machine スコープ (HKLM) の GLab が入っている
#   unknown:    版が読めないので比べられない
#   not-listed: 入れる・入れ替えるのに、固定した版が winget に無い (版の一覧が読めたときだけ判断する)
#   running:    入れ替えるのに glab.exe が動いている
function Get-GlabApplyBlocker {
    param([string]$Plan, [string[]]$Versions, [string]$Target, [int]$RunningCount = 0)
    if ($Plan -eq 'machine') { return 'machine' }
    if ($Plan -eq 'unknown') { return 'unknown' }
    $known = @($Versions | Where-Object { $_ })
    if ((@('install', 'upgrade', 'downgrade') -contains $Plan) -and ($known.Count -gt 0) -and ($known -cnotcontains $Target)) { return 'not-listed' }
    if ((@('upgrade', 'downgrade') -contains $Plan) -and ($RunningCount -gt 0)) { return 'running' }
    $null
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。直すことがある行だけ先頭に ⚠ を付け、ほかは 2 字下げる。ずれではないこと
# (winget に新しい版がある) は ※ で添える
function Format-GlabState {
    param($State, [string]$Target)
    $planText = switch ($State.Plan) {
        'machine' { '入れない (machine スコープが入っている)' }
        'install' { '入れる' }
        'upgrade' { '上げる' }
        'downgrade' { '下げる (固定した版に揃える)' }
        'unknown' { '比べられない' }
        default { 'そのまま' }
    }
    $where = if ($State.Location) { " ($($State.Location))" } else { '' }
    $installedText = if ($State.Plan -eq 'machine') {
        $mv = if ($null -ne $State.MachineVersion) { "$($State.MachineVersion)" } else { '版不明' }
        $mw = if ($State.MachineLocation) { " ($($State.MachineLocation))" } else { '' }
        "machine スコープ: $mv$mw"
    } elseif ($State.Plan -eq 'install') {
        '入っていない'
    } elseif ($null -ne $State.Installed) {
        "$($State.Installed)$where"
    } else {
        "不明 (DisplayVersion が読めない$where)"
    }
    $latestText = if ($State.Latest) { $State.Latest } else { '不明 (winget show が失敗)' }
    $pinText = if ($State.Pinned) { 'あり' } else { '無し → 足す' }
    $rows = @(
        @{ Text = 'glab (winget の GLab.GLab)'; Warn = $false; Indent = $false }
        @{ Text = "入っている版    : $installedText"; Warn = ($State.Plan -eq 'machine'); Indent = $true }
        @{ Text = "固定した版      : $Target → $planText"; Warn = ($State.Plan -ne 'none'); Indent = $true }
        @{ Text = "winget の最新版 : $latestText"; Warn = $false; Indent = $true }
        @{ Text = "winget pin      : $pinText"; Warn = (-not $State.Pinned); Indent = $true }
    )
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    if ($State.Plan -eq 'machine') {
        [pscustomobject]@{ Text = '⚠ machine スコープの glab が入っている (user スコープと二重にしないため入れない)。winget uninstall --id GLab.GLab --exact --scope machine で外してから入れ直す'; Warn = $true }
    }
    if ((@('upgrade', 'downgrade') -contains $State.Plan) -and ($State.RunningCount -gt 0)) {
        [pscustomobject]@{ Text = "⚠ glab.exe が $($State.RunningCount) 個動いている。入れ替えるには、動いている glab を終わらせる"; Warn = $true }
    }
    $versions = @($State.Versions | Where-Object { $_ })
    if (($versions.Count -gt 0) -and ($versions -cnotcontains $Target)) {
        if (@('install', 'upgrade', 'downgrade') -contains $State.Plan) {
            [pscustomobject]@{ Text = '⚠ 固定した版が winget show --versions に無い (書き間違いか、winget から消えた) ので入れられない'; Warn = $true }
        } else {
            [pscustomobject]@{ Text = '※ 固定した版が winget から消えている。新しいマシンには入れられないので、-Version を winget にある版へ変える'; Warn = $false }
        }
    } elseif (($versions.Count -gt 0) -and ($versions[0] -cne $Target)) {
        [pscustomobject]@{ Text = "※ winget に固定した版より新しい $($versions[0]) がある。上げるなら Install-Glab.ps1 の -Version の既定値を変える"; Warn = $false }
    }
    if ($State.Plan -eq 'unknown') {
        [pscustomobject]@{ Text = '※ 版が読めないので比べられない。winget list --id GLab.GLab で入っている版を確かめる'; Warn = $false }
    }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# winget を打ち、出力の行 (進み具合の表示は除く) と終了コードを返す。本文は Install-OpenSSH.ps1 の Invoke-Winget と同じ
# (Install-OpenSSH.Tests.ps1 が突き合わせる)
function Invoke-Winget {
    param([string[]]$Arguments)
    # 5.1 では Stop のままだと、外部コマンドの stderr の 1 行目で止まる
    $ErrorActionPreference = 'Continue'
    if ($env:DOTFILES_WINGET_CACHE_FILE -and (Test-Path -LiteralPath $env:DOTFILES_WINGET_CACHE_FILE -PathType Leaf)) {
        try {
            $cache = Get-Content -LiteralPath $env:DOTFILES_WINGET_CACHE_FILE -Raw -Encoding UTF8 | ConvertFrom-Json
            if (($Arguments.Count -eq 1) -and ($Arguments[0] -ceq '--version') -and ($null -ne $cache.PSObject.Properties['clientVersion']) -and ($null -ne $cache.clientVersion)) {
                $cv = $cache.clientVersion
                return [pscustomobject]@{ ExitCode = [int]$cv.exitCode; Lines = @($cv.lines | ForEach-Object { "$_" }) }
            }
            if (($Arguments.Count -ge 2) -and ($Arguments[0] -ceq 'pin') -and ($Arguments[1] -ceq 'list') -and ($null -ne $cache.PSObject.Properties['pins']) -and ($null -ne $cache.pins)) {
                $pins = $cache.pins
                return [pscustomobject]@{ ExitCode = [int]$pins.exitCode; Lines = @($pins.lines | ForEach-Object { "$_" }) }
            }
            if (($Arguments.Count -ge 4) -and ($Arguments[0] -ceq 'list') -and ($null -ne $cache.PSObject.Properties['list']) -and ($null -ne $cache.list)) {
                $pkgId = $null
                $srcName = 'winget'
                $exact = $false
                for ($i = 1; $i -lt $Arguments.Count; $i++) {
                    if (($Arguments[$i] -ceq '--id') -and (($i + 1) -lt $Arguments.Count)) { $pkgId = $Arguments[$i + 1]; $i++ }
                    elseif (($Arguments[$i] -ceq '--source') -and (($i + 1) -lt $Arguments.Count)) { $srcName = $Arguments[$i + 1]; $i++ }
                    elseif ($Arguments[$i] -ceq '--exact') { $exact = $true }
                }
                if ($pkgId -and $exact -and ($null -ne $cache.list.PSObject.Properties[$srcName]) -and ($null -ne $cache.list.$srcName)) {
                    $entry = $cache.list.$srcName
                    $tokens = @($entry.tokens | ForEach-Object { "$_" })
                    if ($tokens -ccontains $pkgId) {
                        return [pscustomobject]@{ ExitCode = 0; Lines = @() }
                    }
                    $truncated = ($null -ne $entry.PSObject.Properties['truncated']) -and [bool]$entry.truncated
                    if (-not $truncated) {
                        return [pscustomobject]@{ ExitCode = -1978335212; Lines = @() }
                    }
                }
            }
        } catch {
            # キャッシュが読めない・壊れているときは直接 winget を呼ぶ
        }
    }
    $saved = $null
    try {
        if ([Console]::OutputEncoding.CodePage -ne 65001) {
            $current = [Console]::OutputEncoding
            [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
            $saved = $current
        }
    } catch {
        $saved = $null
    }
    try {
        $lines = & winget @Arguments 2>&1 | ForEach-Object { "$_" } |
            Where-Object { $_ -notmatch '^\s*[-\\|/]?\s*$' -and $_ -notmatch '[\u2588\u2592]' }
        $code = $LASTEXITCODE
    } finally {
        if ($null -ne $saved) {
            try { [Console]::OutputEncoding = $saved } catch { }
        }
    }
    [pscustomobject]@{ ExitCode = $code; Lines = @($lines) }
}

# 指定した Uninstall レジストリキーの下の項目を読む (KeyName・DisplayName・DisplayVersion・InstallLocation)
function Get-GlabUninstallEntries {
    param([string[]]$Roots)
    foreach ($root in $Roots) {
        if (-not (Test-Path -LiteralPath $root)) { continue }
        foreach ($key in @(Get-ChildItem -LiteralPath $root -ErrorAction SilentlyContinue)) {
            $p = Get-ItemProperty -LiteralPath $key.PSPath -ErrorAction SilentlyContinue
            if (-not $p) { continue }
            $names = @($p.PSObject.Properties.Name)
            [pscustomobject]@{
                KeyName         = $key.PSChildName
                DisplayName     = if ($names -contains 'DisplayName') { [string]$p.DisplayName } else { $null }
                DisplayVersion  = if ($names -contains 'DisplayVersion') { [string]$p.DisplayVersion } else { $null }
                InstallLocation = if ($names -contains 'InstallLocation') { [string]$p.InstallLocation } else { $null }
            }
        }
    }
}

# 動いている glab.exe の数
function Get-GlabRunningCount {
    @(Get-Process -Name 'glab' -ErrorAction SilentlyContinue).Count
}

# 今の状態を読む (何も変えない)
function Get-GlabState {
    param([string]$PackageId, [string]$ProductCode, [version]$Target)
    $machineRoots = @(
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
    )
    $userRoots = @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall')
    $machineEntry = Select-GlabUninstallEntry -Entries @(Get-GlabUninstallEntries -Roots $machineRoots) -ProductCode $ProductCode
    $userEntry = Select-GlabUninstallEntry -Entries @(Get-GlabUninstallEntries -Roots $userRoots) -ProductCode $ProductCode
    $pins = Invoke-Winget -Arguments @('pin', 'list', '--id', $PackageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
    $show = Invoke-Winget -Arguments @('show', '--id', $PackageId, '--exact', '--versions', '--source', 'winget', '--accept-source-agreements', '--disable-interactivity')
    # @() で包む。関数が返す空の配列は呼び出し側で $null にほどける
    $versions = @(Get-WingetVersionList -Lines $show.Lines)
    $latest = $null
    if ($versions.Count -gt 0) { $latest = $versions[0] }
    $machineExists = $null -ne $machineEntry
    $userExists = $null -ne $userEntry
    $installed = $null
    $location = $null
    if ($userExists) {
        $installed = ConvertTo-GlabVersion -Text $userEntry.DisplayVersion
        $location = $userEntry.InstallLocation
    }
    $machineVersion = $null
    $machineLocation = $null
    if ($machineExists) {
        $machineVersion = ConvertTo-GlabVersion -Text $machineEntry.DisplayVersion
        $machineLocation = $machineEntry.InstallLocation
    }
    [pscustomobject]@{
        MachineExists   = $machineExists
        MachineVersion  = $machineVersion
        MachineLocation = $machineLocation
        Exists          = $userExists
        Location        = $location
        Installed       = $installed
        Plan            = Get-GlabPlan -MachineExists $machineExists -UserExists $userExists -Installed $installed -Target $Target
        Pinned          = Test-WingetPinned -Lines $pins.Lines -PackageId $PackageId
        Versions        = $versions
        Latest          = $latest
        RunningCount    = Get-GlabRunningCount
    }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-GlabState {
    param($State, [string]$Target)
    foreach ($row in (Format-GlabState -State $State -Target $Target)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Invoke-InstallGlab {
    param([string]$Version, [switch]$Check, [switch]$IfMissing)
    if (-not $Version) { $Version = Get-GlabDefaultVersion }
    $packageId = Get-GlabPackageId
    $productCode = '{679C50AE-F48A-46D1-9493-77F095E9884D}_is1'
    # 書き間違えた -Version は、winget を打つ前にここで例外になる (終了コード 2)
    $target = ConvertTo-GlabVersion -Text $Version
    if (-not $target) { throw "-Version の形が違う: $Version" }

    if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
        Write-Host 'winget が見つからない。Microsoft Store の「アプリ インストーラー」を入れる'
        return 2
    }

    $state = Get-GlabState -PackageId $packageId -ProductCode $productCode -Target $target
    Write-GlabState -State $state -Target $Version
    $code = Get-GlabExitCode -State $state
    $blocker = Get-GlabApplyBlocker -Plan $state.Plan -Versions $state.Versions -Target $Version -RunningCount $state.RunningCount

    # -Check は何も変えない。-IfMissing は入っていないときだけ入れ、入っていれば -Check と同じ
    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        if ($code -eq 0) {
            Write-Host '揃っている'
        } elseif ($state.Plan -eq 'machine') {
            Write-Host '⚠️ machine スコープの glab が入っている → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        } elseif ($blocker -eq 'not-listed') {
            Write-Host "⚠️ 固定した版 $Version が winget に無い → ※ の手順で直す (Install-Glab.ps1 の -Version を winget show --id $packageId --versions にある版へ変える) ⚠️" -ForegroundColor Yellow
        } elseif ($code -eq 3) {
            Write-Host '⚠️ glab が入っていない → Install-Glab で入れる ⚠️' -ForegroundColor Yellow
        } elseif ($state.Plan -eq 'unknown') {
            Write-Host "⚠️ 入っている版が読めない → ※ の手順で直す (winget list --id $packageId で入っている版を確かめる) ⚠️" -ForegroundColor Yellow
        } elseif ($state.Plan -eq 'none') {
            Write-Host '⚠️ winget pin が無い → Install-Glab で揃える ⚠️' -ForegroundColor Yellow
        } elseif ($state.Plan -eq 'upgrade') {
            Write-Host '⚠️ 固定した版より古い → Install-Glab で揃える ⚠️' -ForegroundColor Yellow
        } else {
            Write-Host '⚠️ 固定した版より新しい → Install-Glab で揃える ⚠️' -ForegroundColor Yellow
        }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }

    if ($blocker -eq 'machine') {
        Write-Host "machine スコープの glab が入っているため何もしない。PowerShell で winget uninstall --id $packageId --exact --scope machine を打って外してから入れ直す"
        return 1
    }
    if ($blocker -eq 'unknown') {
        Write-Host "glab の版が読めないので、何もしない。winget list --id $packageId で入っている版を確かめる"
        return 1
    }
    if ($blocker -eq 'not-listed') {
        Write-Host "固定した版 $Version が winget に無いので入れられない。-Version を winget show --id $packageId --versions にある版へ変える"
        return 1
    }
    if ($blocker -eq 'running') {
        Write-Host "glab.exe が $($state.RunningCount) 個動いているので入れ替えない。動いている glab を終わらせてから、Install-Glab を打ち直す"
        return 1
    }

    if ((@('upgrade', 'downgrade') -contains $state.Plan) -and $state.Pinned) {
        $unpin = Invoke-Winget -Arguments @('pin', 'remove', '--id', $packageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
        if ($unpin.ExitCode -ne 0) { Write-Host ('winget pin remove が失敗した (終了コード 0x{0:X8})' -f $unpin.ExitCode) }
    }
    foreach ($arguments in @(Get-WingetCommands -Plan $state.Plan -PackageId $packageId -Version $Version)) {
        Write-Host "winget $($arguments -join ' ')"
        $result = Invoke-Winget -Arguments $arguments
        $result.Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
        if ($result.ExitCode -ne 0) {
            Write-Host ('winget が失敗した (終了コード 0x{0:X8})。動いている glab があれば終わらせてから、Install-Glab を打ち直す' -f $result.ExitCode)
            break
        }
    }
    # 入っていれば pin を足す (入れ替えた後は、上で外したので足し直しになる)
    $pins = Invoke-Winget -Arguments @('pin', 'list', '--id', $packageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
    $installedNow = $null -ne (Select-GlabUninstallEntry -Entries @(Get-GlabUninstallEntries -Roots @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall')) -ProductCode $productCode)
    if ($installedNow -and -not (Test-WingetPinned -Lines $pins.Lines -PackageId $packageId)) {
        $pin = Invoke-Winget -Arguments @('pin', 'add', '--id', $packageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
        if ($pin.ExitCode -eq 0) { Write-Host 'winget pin を足した (winget upgrade --all から外れる)' }
        else { Write-Host ('winget pin add が失敗した (終了コード 0x{0:X8})' -f $pin.ExitCode) }
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $after = Get-GlabState -PackageId $packageId -ProductCode $productCode -Target $target
    Write-GlabState -State $after -Target $Version
    if ((Get-GlabExitCode -State $after) -eq 0) {
        Write-Host '揃った'
        return 0
    }
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで届かず、
# -Command から呼んだとき外側の exit $LASTEXITCODE が中の winget の 0 を返して成功に見える
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallGlab -Version $Version -Check:$Check -IfMissing:$IfMissing)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
