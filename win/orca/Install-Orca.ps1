<#
.SYNOPSIS
Windows の Orca (stablyai/orca の desktop app。winget の StablyAI.Orca) を、決めた版で入れる。

.DESCRIPTION
dotfiles の win/orca/Install-Orca.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-Orca から呼ぶ (win/README.md の「Orca」)。

winget の StablyAI.Orca は nullsoft (NSIS) の installer (electron-builder の one-click・per-user の既定。orca-windows-setup.exe) で、
このユーザーの %LOCALAPPDATA%\Programs\ の下に入る。manifest は Scope を書いていない (installer は user スコープしか持たない) ので、
--scope は付けずに --silent で流す。管理者の権限は要らず、UAC の確認は出ない。

固定した版は、新しく入れるときの版。入れた後は Orca が自分で上げる (Settings の Updates。既定の「Check」は新しい版を知らせ、押すと上げる)。
dotfiles の 7 日の猶予に合わせる Orca の Settings の「Update delay」(7 days) は、runner の手順 orca-update-delay が Orca の閉じているときに書く
(win/README.md の「Orca の Update delay」。dotfiles-private の ADR 160)。

runner (手順 orca。ホストの値の [tools] windowsOrca = true のマシンだけ) は入っていないときだけ -IfMissing で入れ、上げはしない。
入っている版の方が固定した版より新しくても下げず、揃っている扱いにする (固定した版は、新しく入れるときの版)。
古いときは知らせ、上げるのは人がこのスクリプトを打つ。

入っている版は、winget の manifest の ProductCode (2b325ec9-0ed1-575f-ad70-e08307aee879) の HKCU の Uninstall キーの DisplayVersion で読む
(winget list の表は表示言語で列が変わるので読まない)。そのキーが無ければ、HKCU の Uninstall のうち DisplayName が Orca に一致または
Orca <版> で始まるものを見る (Orca Slicer 等の別アプリは拾わない)。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Version
固定する版。winget show --id StablyAI.Orca --versions に出る値。版を変えるときはここの既定値を変える (win/README.md の「Orca の新しい版が出たとき」)。

.PARAMETER Check
今の状態と固定した版との差を出すだけで、何も変えない。揃っていれば (入っている版の方が新しいときも) 終了コード 0、
差があれば 1、入っていなければ 3、確かめられなければ 2。

.PARAMETER IfMissing
入っていなければ固定した版を入れて pin を足す。入っていれば -Check と同じで、上げはしない (runner が使う)。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing
)

$script:OrcaScriptRoot = $PSScriptRoot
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

function Get-OrcaDefaultVersion { Get-WinPinVersion -Name 'orca' -ScriptRoot $script:OrcaScriptRoot }
function Get-OrcaPackageId { Get-WinPinPackageId -Name 'orca' -ScriptRoot $script:OrcaScriptRoot }

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-Orca.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 版の文字列 ("1.4.286") を [version] にする。数字を . でつないだ 3 個の形でなければ $null
# (winget の StablyAI.Orca の版と、Uninstall キーの DisplayVersion はどちらも X.Y.Z)
function ConvertTo-OrcaVersion {
    param([string]$Text)
    $v = $null
    if (("$Text" -match '^\s*(\d+\.\d+\.\d+)\s*$') -and [version]::TryParse($Matches[1], [ref]$v)) {
        return $v
    }
    $null
}

# winget show --versions の出力から、版の行だけを上から順 (= 新しい順) に拾う (Install-T3Code.ps1 と同じ)。
# 呼ぶ側は @() で包む (1 つも無いと $null にほどける)
function Get-WingetVersionList {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        if ("$line" -match '^\s*(\d+(\.\d+)+(-[0-9A-Za-z][0-9A-Za-z.-]*)?)\s*$') { $Matches[1] }
    }
}

# HKCU の Uninstall の項目 (KeyName・DisplayName・DisplayVersion・InstallLocation の組) から Orca のものを 1 つ選ぶ。
# ProductCode のキーがあればそれ、無ければ DisplayName が Orca に一致するか Orca <数字> で始まるもの (最初のもの)。
# Orca Slicer 等の別アプリは拾わない。無ければ $null
function Select-OrcaUninstallEntry {
    param([object[]]$Entries, [string]$ProductCode)
    $entries = @($Entries | Where-Object { $_ })
    foreach ($e in $entries) {
        if ("$($e.KeyName)" -ieq $ProductCode -or "$($e.KeyName)" -ieq "{$ProductCode}") { return $e }
    }
    foreach ($e in $entries) {
        if ("$($e.DisplayName)" -match '^Orca(\s+\d|\s*$)') { return $e }
    }
    $null
}

# 入っているか・入っている版・固定した版から、することを決める
#   install: 入っていない / upgrade: 古い / newer: 新しい (下げない) / unknown: 版が読めない / none: 同じ
function Get-OrcaPlan {
    param([bool]$Exists, [version]$Installed, [version]$Target)
    if (-not $Exists) { return 'install' }
    if ($null -eq $Installed) { return 'unknown' }
    if ($Installed -lt $Target) { return 'upgrade' }
    if ($Installed -gt $Target) { return 'newer' }
    'none'
}

# winget pin list の出力に、その Id を列に持つ行があるか (Install-T3Code.ps1 と同じ)
function Test-WingetPinned {
    param([string[]]$Lines, [string]$PackageId)
    foreach ($line in $Lines) {
        if (($line -split '\s+') -ccontains $PackageId) { return $true }
    }
    $false
}

# plan ごとに打つ winget の引数 (配列の配列)。どちらも版を名指しする。manifest が Scope を書いていない (installer は per-user だけ) ので
# --scope は付けない (付けると、winget の版によっては Scope の無い installer を選ばない)。per-user の NSIS は UAC を出さないので --silent で流す。upgrade には --include-pinned を付ける (この script が足した pin に止められないよう。
# Install-T3Code.ps1 と同じ)。install は --include-pinned を受け付けない
function Get-WingetCommands {
    param([string]$Plan, [string]$PackageId, [string]$Version)
    $common = @('--id', $PackageId, '--exact', '--source', 'winget', '--version', $Version, '--silent')
    $tail = @('--accept-source-agreements', '--accept-package-agreements', '--disable-interactivity')
    switch ($Plan) {
        'install' { , (@('install') + $common + $tail) }
        'upgrade' { , (@('upgrade') + $common + $tail + @('--include-pinned')) }
    }
}

# 終了コード。入っていなければ 3、版 (入っている版の方が新しいときも) と pin が揃っていれば 0、ほかは 1
function Get-OrcaExitCode {
    param($State)
    if ($State.Plan -eq 'install') { return 3 }
    if ((@('none', 'newer') -contains $State.Plan) -and $State.Pinned) { return 0 }
    1
}

# 揃える前に止める理由。無ければ $null
#   unknown:    版が読めないので比べられない
#   not-listed: 入れる・上げるのに、固定した版が winget に無い (版の一覧が読めたときだけ判断する)
function Get-OrcaApplyBlocker {
    param([string]$Plan, [string[]]$Versions, [string]$Target)
    if ($Plan -eq 'unknown') { return 'unknown' }
    $known = @($Versions | Where-Object { $_ })
    if ((@('install', 'upgrade') -contains $Plan) -and ($known.Count -gt 0) -and ($known -cnotcontains $Target)) { return 'not-listed' }
    $null
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。直すことがある行だけ先頭に ⚠ を付け、ほかは 2 字下げる。ずれではないこと
# (入っている版の方が新しい・winget に新しい版がある) は ※ で添える
function Format-OrcaState {
    param($State, [string]$Target)
    $planText = switch ($State.Plan) {
        'install' { '入れる' }
        'upgrade' { '上げる' }
        'newer' { '入っている版の方が新しい (下げない)' }
        'unknown' { '比べられない' }
        default { 'そのまま' }
    }
    $where = if ($State.Location) { " ($($State.Location))" } else { '' }
    $installedText = if ($State.Plan -eq 'install') { '入っていない' } elseif ($null -ne $State.Installed) { "$($State.Installed)$where" } else { "不明 (DisplayVersion が読めない$where)" }
    $latestText = if ($State.Latest) { $State.Latest } else { '不明 (winget show が失敗)' }
    $pinText = if ($State.Pinned) { 'あり' } else { '無し → 足す' }
    $rows = @(
        @{ Text = 'Orca (winget の StablyAI.Orca)'; Warn = $false; Indent = $false }
        @{ Text = "入っている版    : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版      : $Target → $planText"; Warn = (@('none', 'newer') -notcontains $State.Plan); Indent = $true }
        @{ Text = "winget の最新版 : $latestText"; Warn = $false; Indent = $true }
        @{ Text = "winget pin      : $pinText"; Warn = (-not $State.Pinned); Indent = $true }
    )
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    $versions = @($State.Versions | Where-Object { $_ })
    if (($versions.Count -gt 0) -and ($versions -cnotcontains $Target)) {
        if (@('install', 'upgrade') -contains $State.Plan) {
            [pscustomobject]@{ Text = '⚠ 固定した版が winget show --versions に無い (書き間違いか、winget から消えた) ので入れられない'; Warn = $true }
        } else {
            [pscustomobject]@{ Text = '※ 固定した版が winget から消えている。新しいマシンには入れられないので、-Version を winget にある版へ変える'; Warn = $false }
        }
    } elseif (($versions.Count -gt 0) -and ($versions[0] -cne $Target)) {
        [pscustomobject]@{ Text = "※ winget に固定した版より新しい $($versions[0]) がある。上げるなら Install-Orca.ps1 の -Version の既定値を変える"; Warn = $false }
    }
    if ($State.Plan -eq 'newer') {
        [pscustomobject]@{ Text = '※ 入っている版の方が新しい。下げない。固定した版は、新しく入れるときの版'; Warn = $false }
    }
    if ($State.Plan -eq 'unknown') {
        [pscustomobject]@{ Text = '※ 版が読めないので比べられない。winget list --id StablyAI.Orca で入っている版を確かめる'; Warn = $false }
    }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# winget を打ち、出力の行 (進み具合の表示は除く) と終了コードを返す。winget は管へ UTF-8 で書くので、コンソールの文字コードが UTF-8 でなければ
# 打つ間だけ UTF-8 にする (日本語の Windows の既定は CP932。手で打った窓・UAC で昇格し直した子の窓。そのまま読むと進み具合の帯と日本語の
# メッセージが化ける。runner と WSL の wrapper は UTF-8 にしてから流すので替えない)。本文は Install-OpenSSH.ps1 の Invoke-Winget と同じ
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

# HKCU の Uninstall の項目を読む (KeyName・DisplayName・DisplayVersion・InstallLocation)
function Get-OrcaUninstallEntries {
    $root = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
    if (-not (Test-Path -LiteralPath $root)) { return }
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

# 今の状態を読む (何も変えない)
function Get-OrcaState {
    param([string]$PackageId, [string]$ProductCode, [version]$Target)
    $entry = Select-OrcaUninstallEntry -Entries @(Get-OrcaUninstallEntries) -ProductCode $ProductCode
    $pins = Invoke-Winget -Arguments @('pin', 'list', '--id', $PackageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
    $show = Invoke-Winget -Arguments @('show', '--id', $PackageId, '--exact', '--versions', '--source', 'winget', '--accept-source-agreements', '--disable-interactivity')
    # @() で包む。関数が返す空の配列は呼び出し側で $null にほどける
    $versions = @(Get-WingetVersionList -Lines $show.Lines)
    $latest = $null
    if ($versions.Count -gt 0) { $latest = $versions[0] }
    $exists = $null -ne $entry
    $installed = $null
    $location = $null
    if ($exists) {
        $installed = ConvertTo-OrcaVersion -Text $entry.DisplayVersion
        $location = $entry.InstallLocation
    }
    [pscustomobject]@{
        Exists    = $exists
        Location  = $location
        Installed = $installed
        Plan      = Get-OrcaPlan -Exists $exists -Installed $installed -Target $Target
        Pinned    = Test-WingetPinned -Lines $pins.Lines -PackageId $PackageId
        Versions  = $versions
        Latest    = $latest
    }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-OrcaState {
    param($State, [string]$Target)
    foreach ($row in (Format-OrcaState -State $State -Target $Target)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Invoke-InstallOrca {
    param([string]$Version, [switch]$Check, [switch]$IfMissing)
    if (-not $Version) { $Version = Get-OrcaDefaultVersion }
    $packageId = Get-OrcaPackageId
    $productCode = '2b325ec9-0ed1-575f-ad70-e08307aee879'
    # 書き間違えた -Version は、winget を打つ前にここで例外になる (終了コード 2)
    $target = ConvertTo-OrcaVersion -Text $Version
    if (-not $target) { throw "-Version の形が違う: $Version" }

    if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
        Write-Host 'winget が見つからない。Microsoft Store の「アプリ インストーラー」を入れる'
        return 2
    }

    $state = Get-OrcaState -PackageId $packageId -ProductCode $productCode -Target $target
    Write-OrcaState -State $state -Target $Version
    $code = Get-OrcaExitCode -State $state
    $blocker = Get-OrcaApplyBlocker -Plan $state.Plan -Versions $state.Versions -Target $Version

    # -Check は何も変えない。-IfMissing は入っていないときだけ入れ、入っていれば -Check と同じ
    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        if (($code -eq 0) -and ($state.Plan -eq 'newer')) {
            Write-Host '揃っている (入っている版の方が新しい。下げない)'
        } elseif ($code -eq 0) {
            Write-Host '揃っている'
        } elseif ($blocker -eq 'not-listed') {
            Write-Host "⚠️ 固定した版 $Version が winget に無い → Install-Orca.ps1 の -Version を winget show --id $packageId --versions にある版へ変える ⚠️" -ForegroundColor Yellow
        } elseif ($code -eq 3) {
            Write-Host '⚠️ Orca が入っていない → Install-Orca で入れる ⚠️' -ForegroundColor Yellow
        } elseif ($state.Plan -eq 'unknown') {
            Write-Host "⚠️ 入っている版が読めない → winget list --id $packageId で入っている版を確かめる ⚠️" -ForegroundColor Yellow
        } elseif (@('none', 'newer') -contains $state.Plan) {
            Write-Host '⚠️ winget pin が無い → Install-Orca で足す ⚠️' -ForegroundColor Yellow
        } else {
            Write-Host '⚠️ 固定した版より古い → Install-Orca で揃える (Orca を閉じてから) ⚠️' -ForegroundColor Yellow
        }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }

    if ($blocker -eq 'unknown') {
        Write-Host "Orca の版が読めないので、何もしない。winget list --id $packageId で入っている版を確かめる"
        return 1
    }
    if ($blocker -eq 'not-listed') {
        Write-Host "固定した版 $Version が winget に無いので入れられない。-Version を winget show --id $packageId --versions にある版へ変える"
        return 1
    }

    if ($state.Plan -eq 'upgrade') {
        Write-Host '上げる前に Orca を閉じる (動いている app は入れ替えられない。Orca の中で動いている agent の terminal も止まる)'
        if ($state.Pinned) {
            $unpin = Invoke-Winget -Arguments @('pin', 'remove', '--id', $packageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
            if ($unpin.ExitCode -ne 0) { Write-Host ('winget pin remove が失敗した (終了コード 0x{0:X8})' -f $unpin.ExitCode) }
        }
    }
    foreach ($arguments in @(Get-WingetCommands -Plan $state.Plan -PackageId $packageId -Version $Version)) {
        Write-Host "winget $($arguments -join ' ')"
        $result = Invoke-Winget -Arguments $arguments
        $result.Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
        if ($result.ExitCode -ne 0) {
            Write-Host ('winget が失敗した (終了コード 0x{0:X8})。Orca が動いていれば閉じてから、Install-Orca を打ち直す' -f $result.ExitCode)
            break
        }
    }
    # 入っていれば pin を足す (上げた後は、上で外したので足し直しになる)
    $pins = Invoke-Winget -Arguments @('pin', 'list', '--id', $packageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
    $installedNow = $null -ne (Select-OrcaUninstallEntry -Entries @(Get-OrcaUninstallEntries) -ProductCode $productCode)
    if ($installedNow -and -not (Test-WingetPinned -Lines $pins.Lines -PackageId $packageId)) {
        $pin = Invoke-Winget -Arguments @('pin', 'add', '--id', $packageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
        if ($pin.ExitCode -eq 0) { Write-Host 'winget pin を足した (winget upgrade --all から外れる)' }
        else { Write-Host ('winget pin add が失敗した (終了コード 0x{0:X8})' -f $pin.ExitCode) }
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $after = Get-OrcaState -PackageId $packageId -ProductCode $productCode -Target $target
    Write-OrcaState -State $after -Target $Version
    if ((Get-OrcaExitCode -State $after) -eq 0) {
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
        exit (Invoke-InstallOrca -Version $Version -Check:$Check -IfMissing:$IfMissing)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
