<#
.SYNOPSIS
Windows の Antigravity (agy。winget の Google.AntigravityCLI) を、決めた版で入れる。

.DESCRIPTION
dotfiles の win/agy/Install-Agy.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-Agy から呼ぶ (win/README.md の「Antigravity (agy)」)。

winget の Google.AntigravityCLI は user スコープの portable パッケージで、
%LOCALAPPDATA%\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\
に入る。管理者の権限は要らず、UAC の確認は出ない。winget 1.30 以降は昇格した PowerShell からの
user スコープの portable の install・uninstall を断る (0x8A15007D) ため、昇格した会話では
winget を打たずに知らせる。

runner (手順 agy。ホストの値の [tools] windowsAgy = true のマシンだけ) は入っていないときだけ -IfMissing で入れ、
上げはしない。Antigravity (agy) は自動更新を止める設定を持たず、置き場の agy.exe を自分で新しい版に置き換える
(元の cli_windows_x64.exe / cli_windows_arm64.exe は入れたときの版のまま残る)。そのため、入っている版は
agy.exe を先に見て、入っている版の方が新しくても下げずに揃っている扱いにする (固定した版は、新しく入れるときの版)。
古いときは知らせ、上げるのは人がこのスクリプトを打つ。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Version
固定する版。winget show --id Google.AntigravityCLI --versions に出る値。版を変えるときはここの既定値を変える
(win/README.md の「Antigravity (agy) の新しい版が出たとき」)。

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

$script:AgyScriptRoot = $PSScriptRoot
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

function Get-AgyDefaultVersion { Get-WinPinVersion -Name 'agy' -ScriptRoot $script:AgyScriptRoot }
function Get-AgyPackageId { Get-WinPinPackageId -Name 'agy' -ScriptRoot $script:AgyScriptRoot }

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-Agy.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 版の文字列 ("1.5.14") を [version] にする。数字を . でつないだ 3 個の形でなければ $null
function ConvertTo-AgyVersion {
    param([string]$Text)
    $v = $null
    if (("$Text" -match '^\s*(\d+\.\d+\.\d+)\s*$') -and [version]::TryParse($Matches[1], [ref]$v)) {
        return $v
    }
    $null
}

# agy --version の出力の行から版を拾う。無ければ $null
function Get-AgyVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        $v = ConvertTo-AgyVersion -Text ("$line" -replace "`r$", '')
        if ($null -ne $v) { return $v }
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

# winget --version の出力 ("v1.30.310" など) から winget の版を読む。無ければ $null
function Get-WingetClientVersion {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        $v = $null
        if (("$line" -match '^\s*v?(\d+\.\d+\.\d+)\b') -and [version]::TryParse($Matches[1], [ref]$v)) {
            return $v
        }
    }
    $null
}

# 昇格した会話で winget 1.30 以降なら 'elevated' (user スコープの portable を断る)、ほかは 'direct'
function Get-AgyWingetRoute {
    param([bool]$Elevated, [version]$WingetVersion)
    if ($Elevated -and ($null -ne $WingetVersion) -and ($WingetVersion -ge [version]'1.30.0')) {
        return 'elevated'
    }
    'direct'
}

# 入っているか・入っている版・固定した版から、することを決める
#   install: 入っていない / upgrade: 古い / newer: 新しい (自己更新で上がった。下げない) / unknown: 版が読めない / none: 同じ
function Get-AgyPlan {
    param([bool]$Exists, [version]$Installed, [version]$Target)
    if (-not $Exists) { return 'install' }
    if ($null -eq $Installed) { return 'unknown' }
    if ($Installed -lt $Target) { return 'upgrade' }
    if ($Installed -gt $Target) { return 'newer' }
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

# \ で区切ったパスの親 (末尾の \ は飛ばす)。\ が無ければ $null
function Get-AgyParent {
    param([string]$Path)
    if (-not $Path) { return $null }
    $p = $Path.TrimEnd('\', '/')
    $i = $p.LastIndexOfAny(@('\', '/'))
    if ($i -le 0) { return $null }
    $p.Substring(0, $i)
}

# Path が Root の下にあるか (大文字小文字を区別しない。同じパス・頭が同じだけの別のディレクトリは偽)
function Test-AgyUnder {
    param([string]$Path, [string]$Root)
    if ((-not $Path) -or (-not $Root)) { return $false }
    $p = $Path.Replace('/', '\').TrimEnd('\')
    $r = $Root.Replace('/', '\').TrimEnd('\')
    $p.StartsWith("$r\", [System.StringComparison]::OrdinalIgnoreCase)
}

# PATH の値から最初に存在する候補を返す。無ければ $null
function Resolve-AgyOnPath {
    param([string]$PathValue, [string[]]$Names, [scriptblock]$Exists)
    if (-not $PathValue) { return $null }
    foreach ($raw in ($PathValue -split ';')) {
        $dir = $raw.Trim().Trim('"').TrimEnd('\', '/')
        if (-not $dir) { continue }
        foreach ($name in $Names) {
            $candidate = "$dir\$name"
            if (& $Exists $candidate) { return $candidate }
        }
    }
    $null
}

# PATH で引かれる agy の種類: links (WinGet\Links の symlink)・package (置き場所)・other (ほか)・none (見つからない)
function Get-AgyPathKind {
    param([string]$Resolved, [string]$PackageDir, [string]$LinksDir, [string]$LinkTarget)
    if (-not $Resolved) { return 'none' }
    $parent = Get-AgyParent -Path $Resolved
    if (-not $parent) { return 'other' }
    $pNorm = $parent.Replace('/', '\').TrimEnd('\')
    $lNorm = $LinksDir.Replace('/', '\').TrimEnd('\')
    $pkgNorm = $PackageDir.Replace('/', '\').TrimEnd('\')
    if ($pNorm.Equals($lNorm, [System.StringComparison]::OrdinalIgnoreCase)) {
        if ($LinkTarget -and (-not (Test-AgyUnder -Path $LinkTarget -Root $PackageDir))) {
            return 'other'
        }
        return 'links'
    }
    if ($pNorm.Equals($pkgNorm, [System.StringComparison]::OrdinalIgnoreCase)) {
        return 'package'
    }
    'other'
}

# 昇格した会話の見張りに当たるか (install・upgrade のときだけ。pin を足すだけなら当たらない)
function Test-AgyElevatedHold {
    param($State)
    ($State.Route -eq 'elevated') -and (@('install', 'upgrade') -contains $State.Plan)
}

# PATH のずれがあるか (入っていて links でも package でもない)
function Test-AgyPathDrift {
    param($State)
    $State.Exists -and (@('links', 'package') -notcontains $State.PathKind)
}

# plan ごとに打つ winget の引数 (配列の配列)。portable は upgrade を使わず uninstall → install で入れ替える
function Get-WingetCommands {
    param([string]$Plan, [string]$PackageId, [string]$Version)
    $common = @('--id', $PackageId, '--exact', '--source', 'winget', '--silent', '--accept-source-agreements', '--disable-interactivity')
    $put = $common + @('--version', $Version, '--installer-type', 'portable', '--accept-package-agreements')
    switch ($Plan) {
        'install' { , (@('install') + $put) }
        'upgrade' {
            , (@('uninstall') + $common)
            , (@('install') + $put)
        }
    }
}

# 取得だけを確かめる winget download の引数
function Get-WingetDownloadArguments {
    param([string]$PackageId, [string]$Version, [string]$Directory)
    @(
        'download', '--id', $PackageId, '--exact', '--source', 'winget',
        '--version', $Version, '--installer-type', 'portable',
        '--download-directory', $Directory, '--skip-dependencies',
        '--accept-package-agreements', '--accept-source-agreements', '--disable-interactivity'
    )
}

# 終了コード。昇格した会話で止めるときは 1 (入っていなくても 3 にしない)、入っていなければ 3、
# 版 (入っている版の方が新しいときも)・pin・PATH が揃っていれば 0、ほかは 1
function Get-AgyExitCode {
    param($State)
    if (Test-AgyElevatedHold -State $State) { return 1 }
    if ($State.Plan -eq 'install') { return 3 }
    if ((@('none', 'newer') -contains $State.Plan) -and $State.Pinned -and (-not (Test-AgyPathDrift -State $State))) {
        return 0
    }
    1
}

# 揃える前に止める理由。無ければ $null
#   elevated:   昇格した会話で winget 1.30 以降
#   unknown:    版が読めないので比べられない
#   not-listed: 入れる・上げるのに、固定した版が winget に無い (版の一覧が読めたときだけ判断する)
#   busy:       入れ替えるのに agy が動いている
function Get-AgyApplyBlocker {
    param($State, [string]$Target)
    if (Test-AgyElevatedHold -State $State) { return 'elevated' }
    if ($State.Plan -eq 'unknown') { return 'unknown' }
    $known = @($State.Versions | Where-Object { $_ })
    if ((@('install', 'upgrade') -contains $State.Plan) -and ($known.Count -gt 0) -and ($known -cnotcontains $Target)) {
        return 'not-listed'
    }
    if (($State.Plan -eq 'upgrade') -and ($State.BusyCount -gt 0)) { return 'busy' }
    $null
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。直すことがある行だけ先頭に ⚠ を付け、ほかは 2 字下げる
function Format-AgyState {
    param($State, [string]$Target, [string]$PackageDir)
    $planText = switch ($State.Plan) {
        'install' { '入れる' }
        'upgrade' { '入れ替える (上げる)' }
        'newer' { '入っている版の方が新しい (下げない)' }
        'unknown' { '比べられない' }
        default { 'そのまま' }
    }
    $installedText = if ($State.Plan -eq 'install') {
        '入っていない'
    } elseif ($null -ne $State.Installed) {
        "$($State.Installed)"
    } else {
        '不明 (agy.exe --version が読めない)'
    }
    $latestText = if ($State.Latest) { $State.Latest } else { '不明 (winget show が失敗)' }
    $pinText = if ($State.Pinned) { 'あり' } else { '無し → 足す' }
    $pathText = switch ($State.PathKind) {
        'links' { 'winget の portable のもの (WinGet\Links の symlink)' }
        'package' { 'winget の portable のもの (置き場所)' }
        'other' {
            if ($State.PathLinkTarget) {
                "$($State.PathResolved) → $($State.PathLinkTarget) (winget の portable のものではない)"
            } else {
                "$($State.PathResolved) (winget の portable のものではない)"
            }
        }
        default { '見つからない' }
    }
    $pathWarn = Test-AgyPathDrift -State $State
    $rows = @(
        @{ Text = "Antigravity (agy) (winget の Google.AntigravityCLI、$PackageDir)"; Warn = $false; Indent = $false }
        @{ Text = "入っている版    : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版      : $Target → $planText"; Warn = (@('none', 'newer') -notcontains $State.Plan); Indent = $true }
        @{ Text = "winget の最新版 : $latestText"; Warn = $false; Indent = $true }
        @{ Text = "winget pin      : $pinText"; Warn = (-not $State.Pinned); Indent = $true }
        @{ Text = "PATH の agy     : $pathText"; Warn = $pathWarn; Indent = $true }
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
        [pscustomobject]@{ Text = "※ winget に固定した版より新しい $($versions[0]) がある。上げるなら Install-Agy.ps1 の -Version の既定値を変える (入っている agy は、自動更新で自分で上がる)"; Warn = $false }
    }
    if ($State.Plan -eq 'newer') {
        [pscustomobject]@{ Text = '※ 入っている版の方が新しい (agy の自動更新で上がった?)。下げない。固定した版は、新しく入れるときの版'; Warn = $false }
    }
    if ($State.Plan -eq 'unknown') {
        [pscustomobject]@{ Text = '※ 版が読めないので比べられない。winget list --id Google.AntigravityCLI で入っている版を確かめる'; Warn = $false }
    }
    if (Test-AgyElevatedHold -State $State) {
        [pscustomobject]@{ Text = "⚠ 昇格した PowerShell では winget が Antigravity (agy) を入れない (winget $($State.WingetVersion) は、昇格した会話から user スコープの portable を入れる・外すのを断る)。Install-Agy は winget を打たない"; Warn = $true }
        [pscustomobject]@{ Text = '※ 昇格していない PowerShell (デスクトップの普通の端末) で Install-Agy を打ち直す (win/README.md の「Antigravity (agy)」)'; Warn = $false }
    }
    if (($State.Plan -eq 'upgrade') -and ($State.BusyCount -gt 0)) {
        [pscustomobject]@{ Text = "※ agy.exe が $($State.BusyCount) 個動いている。入れ替えるには、動いている agy を終わらせる"; Warn = $false }
    }
    if ($pathWarn) {
        if ($State.PathKind -eq 'other') {
            $dir = Get-AgyParent -Path $State.PathResolved
            $leaf = Split-Path -Leaf $State.PathResolved
            if ($State.PathLinkTarget) {
                [pscustomobject]@{ Text = "※ PATH のずれは Install-Agy では直らない。$dir の $leaf は $($State.PathLinkTarget) を指す (ほかのパッケージの symlink)。指す先を入れたパッケージを winget uninstall で外すか、その symlink を消す (win/README.md の「Antigravity (agy)」)"; Warn = $false }
            } else {
                [pscustomobject]@{ Text = "※ PATH のずれは Install-Agy では直らない。$dir の $leaf を消すか、$dir をユーザーの PATH から外す (win/README.md の「Antigravity (agy)」)"; Warn = $false }
            }
        } else {
            [pscustomobject]@{ Text = '※ agy の置き場所がユーザーの PATH に無い。PATH に足すか、winget uninstall --id Google.AntigravityCLI の後に Install-Agy で入れ直す'; Warn = $false }
        }
    }
}

# 締めの 1 行
function Format-AgyVerdict {
    param($State, [string]$Target, [string]$PackageId)
    $code = Get-AgyExitCode -State $State
    $blocker = Get-AgyApplyBlocker -State $State -Target $Target
    if (($code -eq 0) -and ($State.Plan -eq 'newer')) {
        return '揃っている (入っている版の方が新しい。下げない)'
    }
    if ($code -eq 0) {
        return '揃っている'
    }
    if ($blocker -eq 'elevated') {
        return '⚠️ 昇格した PowerShell では winget が Antigravity (agy) を入れない → ※ の手順で直す ⚠️'
    }
    if ($blocker -eq 'not-listed') {
        return "⚠️ 固定した版 $Target が winget に無い → Install-Agy.ps1 の -Version を winget show --id $PackageId --versions にある版へ変える ⚠️"
    }
    if ($code -eq 3) {
        return '⚠️ Antigravity (agy) が入っていない → Install-Agy で入れる ⚠️'
    }
    if ($State.Plan -eq 'unknown') {
        return "⚠️ 入っている版が読めない → winget list --id $PackageId で入っている版を確かめる ⚠️"
    }
    if ($State.Plan -eq 'upgrade') {
        return '⚠️ 固定した版より古い → Install-Agy で揃える (動いている agy を終わらせてから) ⚠️'
    }
    if (-not $State.Pinned) {
        return '⚠️ winget pin が無い → Install-Agy で足す ⚠️'
    }
    if ($State.PathKind -eq 'other') {
        return '⚠️ PATH の agy が winget の portable のものではない → ※ の手順で直す ⚠️'
    }
    '⚠️ agy が PATH に見つからない → ※ の手順で直す ⚠️'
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

# 昇格した会話か (Linux の pwsh では偽)
function Test-AgyElevated {
    if (-not $IsWindows -and ($PSVersionTable.PSVersion.Major -ge 6)) { return $false }
    try {
        $id = [Security.Principal.WindowsIdentity]::GetCurrent()
        $p = New-Object Security.Principal.WindowsPrincipal $id
        $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    } catch {
        $false
    }
}

# パッケージ置き場の exe を探す。自己更新で置き換わる agy.exe を先に見る (cli_windows_x64.exe 等は入れたときの版のまま残る)
function Find-AgyExe {
    param([string]$PackageDir, [string]$LinksDir)
    foreach ($name in @('agy.exe', 'cli_windows_x64.exe', 'cli_windows_arm64.exe')) {
        $p = Join-Path $PackageDir $name
        if (Test-Path -LiteralPath $p -PathType Leaf) { return $p }
    }
    $link = Join-Path $LinksDir 'agy.exe'
    if (Test-Path -LiteralPath $link -PathType Leaf) {
        $target = Get-AgyLinkTarget -Path $link
        if ($target -and (Test-AgyUnder -Path $target -Root $PackageDir)) { return $link }
    }
    $null
}

# symlink の指す先を読む (symlink でなければ $null)
function Get-AgyLinkTarget {
    param([string]$Path)
    try {
        $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
        if ($item.LinkType -eq 'SymbolicLink') {
            $t = @($item.Target | Where-Object { $_ })
            if ($t.Count -gt 0) { return [string]$t[0] }
        }
    } catch { }
    $null
}

# exe --version を打って出力の行を返す
function Invoke-AgyVersion {
    param([string]$Exe)
    $ErrorActionPreference = 'Continue'
    try {
        $lines = & $Exe --version 2>&1 | ForEach-Object { "$_" }
        @($lines)
    } catch {
        @()
    }
}

# 置き場の下で動いている agy のプロセスを拾う
function Get-AgyBusyProcess {
    param([string]$PackageDir)
    try {
        @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
                $p = $null
                try { $p = $_.Path } catch { }
                $p -and (Test-AgyUnder -Path $p -Root $PackageDir)
            })
    } catch {
        @()
    }
}

# 今の状態を読む (何も変えない)
function Get-AgyState {
    param([string]$PackageId, [string]$PackageDir, [string]$LinksDir, [version]$Target)
    $exe = Find-AgyExe -PackageDir $PackageDir -LinksDir $LinksDir
    $exists = $null -ne $exe
    $installed = $null
    if ($exists) {
        $installed = Get-AgyVersionFromOutput -Lines @(Invoke-AgyVersion -Exe $exe)
    }
    $pins = Invoke-Winget -Arguments @('pin', 'list', '--id', $PackageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
    $show = Invoke-Winget -Arguments @('show', '--id', $PackageId, '--exact', '--versions', '--source', 'winget', '--accept-source-agreements', '--disable-interactivity')
    $wg = Invoke-Winget -Arguments @('--version')
    $versions = @(Get-WingetVersionList -Lines $show.Lines)
    $latest = if ($versions.Count -gt 0) { $versions[0] } else { $null }
    $wingetVersion = Get-WingetClientVersion -Lines $wg.Lines
    $elevated = Test-AgyElevated
    $resolved = Resolve-AgyOnPath -PathValue $env:PATH -Names @('agy.exe', 'agy.cmd', 'agy.bat') -Exists { param($p) Test-Path -LiteralPath $p -PathType Leaf }
    $linkTarget = if ($resolved) { Get-AgyLinkTarget -Path $resolved } else { $null }
    $pathKind = Get-AgyPathKind -Resolved $resolved -PackageDir $PackageDir -LinksDir $LinksDir -LinkTarget $linkTarget
    $busy = @(Get-AgyBusyProcess -PackageDir $PackageDir)
    [pscustomobject]@{
        Exists         = $exists
        Exe            = $exe
        Installed      = $installed
        Plan           = Get-AgyPlan -Exists $exists -Installed $installed -Target $Target
        Pinned         = Test-WingetPinned -Lines $pins.Lines -PackageId $PackageId
        Versions       = $versions
        Latest         = $latest
        PathResolved   = $resolved
        PathLinkTarget = $linkTarget
        PathKind       = $pathKind
        BusyCount      = $busy.Count
        WingetVersion  = $wingetVersion
        Elevated       = $elevated
        Route          = Get-AgyWingetRoute -Elevated $elevated -WingetVersion $wingetVersion
    }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-AgyState {
    param($State, [string]$Target, [string]$PackageDir)
    foreach ($row in (Format-AgyState -State $State -Target $Target -PackageDir $PackageDir)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Invoke-InstallAgy {
    param([string]$Version, [switch]$Check, [switch]$IfMissing)
    if (-not $Version) { $Version = Get-AgyDefaultVersion }
    $packageId = Get-AgyPackageId
    $target = ConvertTo-AgyVersion -Text $Version
    if (-not $target) { throw "-Version の形が違う: $Version" }

    if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
        Write-Host 'winget が見つからない。Install-WinGet で入れる (win/README.md の「winget」)'
        return 2
    }

    if (-not $env:LOCALAPPDATA) { throw 'LOCALAPPDATA が無い' }
    $packageDir = [IO.Path]::Combine($env:LOCALAPPDATA, 'Microsoft', 'WinGet', 'Packages', "${packageId}_Microsoft.Winget.Source_8wekyb3d8bbwe")
    $linksDir = [IO.Path]::Combine($env:LOCALAPPDATA, 'Microsoft', 'WinGet', 'Links')

    $state = Get-AgyState -PackageId $packageId -PackageDir $packageDir -LinksDir $linksDir -Target $target
    Write-AgyState -State $state -Target $Version -PackageDir $packageDir
    $code = Get-AgyExitCode -State $state
    $blocker = Get-AgyApplyBlocker -State $state -Target $Version

    # -Check は何も変えない。-IfMissing は入っていないときだけ入れ、入っていれば -Check と同じ
    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        $verdict = Format-AgyVerdict -State $state -Target $Version -PackageId $packageId
        if ($code -eq 0) { Write-Host $verdict } else { Write-Host $verdict -ForegroundColor Yellow }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }

    if ($blocker -eq 'elevated') {
        Write-Host '昇格した PowerShell では winget が Antigravity (agy) を入れない。昇格していない PowerShell で Install-Agy を打ち直す'
        return 1
    }
    if ($blocker -eq 'unknown') {
        Write-Host "Antigravity (agy) の版が読めないので、何もしない。winget list --id $packageId で入っている版を確かめる"
        return 1
    }
    if ($blocker -eq 'not-listed') {
        Write-Host "固定した版 $Version が winget に無いので入れられない。-Version を winget show --id $packageId --versions にある版へ変える"
        return 1
    }
    if ($blocker -eq 'busy') {
        Write-Host 'agy が動いているので入れ替えない。動いている agy を終わらせてから、Install-Agy を打ち直す'
        return 1
    }

    # PATH のずれだけ (版も pin も揃っている) なら winget を打たない
    if ((@('none', 'newer') -contains $state.Plan) -and $state.Pinned) {
        Write-Host 'PATH のずれは Install-Agy では直らない → ※ の手順で直す'
        return 1
    }

    if ($state.Plan -eq 'upgrade') {
        # 入れ替える前に取得できるか確かめる (落とせないまま uninstall しない)
        $dlDir = Join-Path ([IO.Path]::GetTempPath()) ("install-agy-dl-$PID-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
        New-Item -ItemType Directory -Force -Path $dlDir | Out-Null
        try {
            $dlArgs = Get-WingetDownloadArguments -PackageId $packageId -Version $Version -Directory $dlDir
            Write-Host "winget $($dlArgs -join ' ')"
            $dl = Invoke-Winget -Arguments $dlArgs
            if ($dl.ExitCode -ne 0) {
                $dl.Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
                Write-Host ('winget download が失敗した (終了コード 0x{0:X8})。何も変えていない' -f $dl.ExitCode)
                return 1
            }
        } finally {
            Remove-Item -LiteralPath $dlDir -Recurse -Force -ErrorAction SilentlyContinue
        }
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
            if ($result.ExitCode -eq -1978335107) {
                Write-Host '昇格した会話から user スコープの portable を扱うのを winget が断った (0x8A15007D)。昇格していない PowerShell で Install-Agy を打ち直す'
            } else {
                Write-Host ('winget が失敗した (終了コード 0x{0:X8})。動いている agy があれば終わらせてから、Install-Agy を打ち直す' -f $result.ExitCode)
            }
            break
        }
    }

    # 入っていれば pin を足す (上げた後は、上で外したので足し直しになる)
    $pins = Invoke-Winget -Arguments @('pin', 'list', '--id', $packageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
    $installedNow = $null -ne (Find-AgyExe -PackageDir $packageDir -LinksDir $linksDir)
    if ($installedNow -and -not (Test-WingetPinned -Lines $pins.Lines -PackageId $packageId)) {
        $pin = Invoke-Winget -Arguments @('pin', 'add', '--id', $packageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
        if ($pin.ExitCode -eq 0) { Write-Host 'winget pin を足した (winget upgrade --all から外れる。agy の自動更新は止めない)' }
        else { Write-Host ('winget pin add が失敗した (終了コード 0x{0:X8})' -f $pin.ExitCode) }
    }

    Write-Host ''
    $after = Get-AgyState -PackageId $packageId -PackageDir $packageDir -LinksDir $linksDir -Target $target
    Write-AgyState -State $after -Target $Version -PackageDir $packageDir
    if ((Get-AgyExitCode -State $after) -eq 0) {
        if ($state.Plan -eq 'install') {
            Write-Host '新しい PowerShell から agy と打てる。ログインは agy を起こして手でする (win/README.md の「Antigravity (agy)」)'
        }
        Write-Host '揃った'
        return 0
    }
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallAgy -Version $Version -Check:$Check -IfMissing:$IfMissing)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
