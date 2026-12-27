<#
.SYNOPSIS
Windows の Google Cloud CLI (gcloud。GCS の google-cloud-sdk-<版>-windows-x86_64-bundled-python.zip) を、dotfiles が固定した版に揃える。

.DESCRIPTION
dotfiles の win/gcloud/Install-Gcloud.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-Gcloud から呼ぶ (win/README.md の「Google Cloud CLI (gcloud)」)。
入れて揃えるのは Windows の runner の手順 gcloud (ホストの値の [tools] windowsGcloud が on のマシンだけ。
既定はグループ almost・all で on、minimum で off)。

GCS (storage.googleapis.com/cloud-sdk-release) に公開されている bundled Python 同梱版 zip
(google-cloud-sdk-<版>-windows-x86_64-bundled-python.zip。ホストの Python は不要) を curl.exe で落とし、
SHA-256 が表 (Get-GcloudReleases) の値と完全一致するときだけ、Path Traversal を検査したうえで
%LOCALAPPDATA%\Programs\google-cloud-sdk へ展開・入れ替えし、その bin (%LOCALAPPDATA%\Programs\google-cloud-sdk\bin) を
ユーザーの PATH の末尾に追加する。SHA-256 が合わなければ何も置かずに止まる。zip の中のシンボリックリンクは、どの PC でも置かない
(管理者の権限か開発者モードが無いと作れないため)。

zip には platform\bundledpython\python.exe・.install\ manifest・properties (disable_usage_reporting = True) が
すべて同梱されており、bin\gcloud.cmd / bin\gcloud.ps1 は相対パスで bundled Python を自動選択するため、
install.bat は実行せず完全オフライン・非対話・UAC なしで配置する。

置き場所の下の exe (platform\bundledpython\python.exe・bin\gcloud-crc32c.exe 等) が動いている間は置き換えられないので、
入れ替え・修復が要るときに動いていれば、何も変えずに止まって知らせる (止めはしない)。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。
Windows PowerShell 5.1 と PowerShell 7 の両方で動く書き方にする。

.PARAMETER Version
固定する版。表 (Get-GcloudReleases) にある版。版を上げるときは、表に行を足してここの既定値を変える (win/README.md の「Google Cloud CLI (gcloud) の新しい版が出たとき」)。

.PARAMETER Check
今の状態と固定した版・展開ファイル・ユーザー PATH との差を出すだけで、何も変えない。
揃っていれば終了コード 0、差があれば 1、入っていなければ 3、引数の誤りや例外なら 2。

.PARAMETER IfMissing
入っていなければ固定した版を入れ、ユーザー PATH に bin を足す。入っていれば -Check と同じで、何も変えない。

.PARAMETER InstallDir
展開するディレクトリ。既定は %LOCALAPPDATA%\Programs\google-cloud-sdk。試すときだけ一時ディレクトリへ向ける
(既定でなければ、ユーザーの PATH には触らない)。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing,
    [string]$InstallDir = ''
)

$script:GcloudScriptRoot = $PSScriptRoot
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

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-Gcloud.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

function Get-GcloudDefaultVersion {
    Get-WinPinVersion -Name 'gcloud' -ScriptRoot $script:GcloudScriptRoot
}

# 版ごとの bundled-python zip の SHA-256 (win/pins.json の tools.gcloud.releases から読む)。
function Get-GcloudReleases {
    Get-WinPinReleaseStringMap -Name 'gcloud' -Field 'zip' -ScriptRoot $script:GcloudScriptRoot
}

# 32 bit の PowerShell から呼ばれても OS の arch を見る (PROCESSOR_ARCHITEW6432 が先)
function Get-GcloudArchitecture {
    param([string]$Architecture, [string]$Architecture6432)
    if ($Architecture6432) { return $Architecture6432 }
    $Architecture
}

# bundled-python zip (windows-x86_64) が動く OS の arch か (AMD64 と、x64 エミュレーションのある ARM64)
function Test-GcloudSupportedArchitecture {
    param([string]$Architecture)
    ($Architecture -eq 'AMD64') -or ($Architecture -eq 'ARM64')
}

# 展開先 (google-cloud-sdk) 直下に無ければならない必須ファイル (\ 区切り)
function Get-GcloudExpectedFiles {
    @(
        'VERSION'
        'properties'
        'bin\gcloud.cmd'
        'bin\gcloud.ps1'
        'bin\bq.cmd'
        'bin\gsutil.cmd'
        'platform\bundledpython\python.exe'
    )
}

# $Root の下の、\ で区切った相対パスのパス (Join-Path でつなぐので Linux の pwsh テストでもそのまま動く)
function Join-GcloudPath {
    param([string]$Root, [string]$Relative)
    $path = $Root
    foreach ($segment in ($Relative -split '\\')) {
        if ($segment) { $path = Join-Path $path $segment }
    }
    $path
}

# 版の GCS の zip URL
function Get-GcloudDownloadUrl {
    param([string]$Version)
    "https://storage.googleapis.com/cloud-sdk-release/google-cloud-sdk-$Version-windows-x86_64-bundled-python.zip"
}

# 落とした物の SHA-256 が固定した値と同じか。どちらかが空なら同じと見ない
function Test-GcloudHashMatch {
    param([string]$Expected, [string]$Actual)
    [bool]($Expected -and $Actual -and ($Expected.ToLowerInvariant() -ceq $Actual.ToLowerInvariant()))
}

# 版の文字列 ("596.0.0") が X.Y.Z か。正しければトリムした文字列、違えば $null
function ConvertTo-GcloudVersion {
    param([string]$Text)
    if ("$Text" -match '^\s*([0-9]+\.[0-9]+\.[0-9]+)\s*$') {
        return $Matches[1]
    }
    $null
}

# 展開した zip のメタデータ (.dotfiles-version.json) を読む。読めなければ $null
function ConvertFrom-GcloudMeta {
    param([string]$Text)
    if (-not $Text) { return $null }
    try {
        $json = $Text | ConvertFrom-Json -ErrorAction Stop
    } catch {
        return $null
    }
    if ($json -isnot [System.Management.Automation.PSCustomObject]) { return $null }
    $vProp = $json.PSObject.Properties['version']
    $sProp = $json.PSObject.Properties['zipSha256']
    $v = if ($null -ne $vProp) { ConvertTo-GcloudVersion -Text "$($vProp.Value)" } else { $null }
    $s = if ($null -ne $sProp) { "$($sProp.Value)" } else { '' }
    if (-not $v) { return $null }
    [pscustomobject]@{ Version = $v; ZipSha256 = $s.ToLowerInvariant() }
}

# 展開先にある必須ファイルのうち足りないものを返す
function Get-GcloudMissingFiles {
    param([string]$InstallDir)
    @(Get-GcloudExpectedFiles | Where-Object {
            -not (Test-Path -LiteralPath (Join-GcloudPath -Root $InstallDir -Relative $_) -PathType Leaf)
        })
}

# zip のエントリ名が安全な google-cloud-sdk/ 配下の相対パスか (Path Traversal 防止)
function Test-GcloudSafeZipEntryName {
    param([string]$Name)
    if (-not $Name) { return $false }
    if ($Name.Contains(':') -or $Name.StartsWith('/') -or $Name.StartsWith('\')) { return $false }
    $normalized = $Name -replace '\\', '/'
    $segments = $normalized -split '/'
    if ($segments[0] -cne 'google-cloud-sdk') { return $false }
    foreach ($seg in $segments) {
        if ($seg -eq '..') { return $false }
    }
    $true
}

# tar.exe の --exclude に渡す模様。その名前のエントリだけに当たるよう、頭を ^、末尾を $ で留め、模様の字は \ で逃がす
function ConvertTo-GcloudTarExclude {
    param([string]$Name)
    '^' + ($Name -replace '[\\*?\[\]]', '\$0') + '$'
}

# することを決める: install (gcloud.cmd が無い) / repair (ファイル欠損・版が読めない・VERSION とメタデータ不一致・SHA-256 不一致) / change (版が違う) / none
function Get-GcloudPlan {
    param(
        [bool]$CmdExists,
        [string]$Installed,
        [string]$Target,
        [string[]]$MissingFiles = @(),
        [bool]$HashMatches = $true
    )
    if (-not $CmdExists) { return 'install' }
    $absent = @($MissingFiles | Where-Object { $_ })
    if (($absent.Count -gt 0) -or (-not $Installed) -or (-not $HashMatches)) { return 'repair' }
    if ($Installed -cne $Target) { return 'change' }
    'none'
}

# 入れ替えの向き (up / down / same / unknown)
function Get-GcloudDirection {
    param([string]$Installed, [string]$Target)
    $i = $null
    $t = $null
    if ((-not $Installed) -or (-not [version]::TryParse($Installed, [ref]$i)) -or (-not [version]::TryParse($Target, [ref]$t))) {
        return 'unknown'
    }
    if ($t -gt $i) { return 'up' }
    if ($t -lt $i) { return 'down' }
    'same'
}

# PATH の 1 要素を比べるための正規化 (末尾の \ を落とし、大文字小文字を区別しない)
function ConvertTo-GcloudNormalizedPathEntry {
    param([string]$Entry)
    $t = "$Entry".Trim().Trim('"').TrimEnd('\', '/')
    $t.ToLowerInvariant()
}

# ユーザーの PATH の生の値に $Dir が何個入っているか (%VAR% は展開せずに展開済みと生の両方で比べる)
function Get-GcloudPathEntryCount {
    param([string]$Raw, [string]$Dir)
    $want = ConvertTo-GcloudNormalizedPathEntry -Entry $Dir
    if (-not $want) { return 0 }
    $count = 0
    foreach ($part in ($Raw -split ';')) {
        if (-not "$part".Trim()) { continue }
        $expanded = [Environment]::ExpandEnvironmentVariables($part)
        if ((ConvertTo-GcloudNormalizedPathEntry -Entry $part) -eq $want -or
            (ConvertTo-GcloudNormalizedPathEntry -Entry $expanded) -eq $want) {
            $count++
        }
    }
    $count
}

# ユーザーの PATH の末尾に $Dir を足した文字列 (既にあればそのまま)
function Get-GcloudPathValueWithEntry {
    param([string]$Raw, [string]$Dir)
    if ((Get-GcloudPathEntryCount -Raw $Raw -Dir $Dir) -gt 0) { return $Raw }
    $trimmed = $Raw.TrimEnd(';')
    if (-not $trimmed) { return $Dir }
    "$trimmed;$Dir"
}

# PATH (; 区切り) の前から、gcloud と打って引かれるもの (gcloud.cmd・.ps1・.exe・.bat) を探す。無ければ $null
function Resolve-GcloudOnPath {
    param([string]$PathValue, [scriptblock]$Exists)
    foreach ($entry in ($PathValue -split ';')) {
        $dir = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"')).TrimEnd('\')
        if (-not $dir) { continue }
        foreach ($name in @('gcloud.cmd', 'gcloud.ps1', 'gcloud.exe', 'gcloud.bat')) {
            $candidate = "$dir\$name"
            if (& $Exists $candidate) { return $candidate }
        }
    }
    $null
}

# PATH で引かれる gcloud の種類: ours (dotfiles の bin) / other (公式インストーラなど別の gcloud) / none (見つからない)
function Get-GcloudPathKind {
    param([string]$Resolved, [string]$BinDir)
    if (-not $Resolved) { return 'none' }
    $cut = $Resolved.LastIndexOf('\')
    $dir = if ($cut -gt 0) { $Resolved.Substring(0, $cut) } else { '' }
    if ($dir -ieq $BinDir.TrimEnd('\')) { return 'ours' }
    'other'
}

# 動いているプロセスが置き場所の下の exe であれば邪魔と見る
function Test-GcloudBusyPath {
    param([string]$Path, [string]$InstallDir)
    if (-not $Path) { return $false }
    $Path.StartsWith($InstallDir.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)
}

# 置き場所 (既定は %LOCALAPPDATA%\Programs\google-cloud-sdk) と bin のパス
function Get-GcloudLocations {
    param([string]$InstallDir, [string]$LocalAppData)
    $default = "$($LocalAppData.TrimEnd('\'))\Programs\google-cloud-sdk"
    $dir = if ($InstallDir) { $InstallDir.TrimEnd('\') } else { $default }
    [pscustomobject]@{
        InstallDir = $dir
        BinDir     = "$dir\bin"
        Cmd        = "$dir\bin\gcloud.cmd"
        Default    = ($dir -ieq $default)
    }
}

# 直すこと。Sync は Install-Gcloud で直るもの (version・path)、Manual は人が ※ の手順で直すもの (arch・other)
function Get-GcloudProblems {
    param($State)
    $sync = @()
    $manual = @()
    if (-not $State.ArchSupported) { $manual += 'arch' }
    if ($State.Plan -in @('change', 'repair')) { $sync += 'version' }
    if ($State.Default) {
        if (($State.Plan -ne 'install') -and (-not $State.PathOk)) { $sync += 'path' }
        if ($State.PathKind -eq 'other') { $manual += 'other' }
    }
    [pscustomobject]@{ Sync = $sync; Manual = $manual }
}

# 終了コード。arch 非対応なら 1、入っていなければ 3、Sync・Manual が両方空なら 0、ほかは 1
function Get-GcloudExitCode {
    param($State, $Problems)
    if (-not $State.ArchSupported) { return 1 }
    if ($State.Plan -eq 'install') { return 3 }
    if ((@($Problems.Sync).Count -gt 0) -or (@($Problems.Manual).Count -gt 0)) { return 1 }
    0
}

# 揃える前に止める理由。入れ替え・修復が要るのに置き場所の下のプロセスが動いていれば 'busy'
function Get-GcloudApplyBlocker {
    param([string]$Plan, [int]$BusyCount)
    if (($Plan -in @('change', 'repair')) -and ($BusyCount -gt 0)) { return 'busy' }
    $null
}

# 状態の表の行
function Format-GcloudState {
    param($State, [string]$Target, $Locations)
    $direction = if ($State.Direction -eq 'up') { ' (上げる)' } elseif ($State.Direction -eq 'down') { ' (下げる)' } else { '' }
    $planText = switch ($State.Plan) {
        'install' { '入れる' }
        'change' { "入れ替える$direction" }
        'repair' { '入れ直す (ファイル欠損・版または SHA-256 不一致)' }
        default { 'そのまま' }
    }
    $installedText = if ($State.Plan -eq 'install') { '入っていない' }
    elseif ($State.Installed) { $State.Installed }
    else { '不明 (VERSION が読めない)' }
    $missing = @($State.MissingFiles | Where-Object { $_ })
    $filesText = if ($State.Plan -eq 'install') { '未配置' }
    elseif ($missing.Count -eq 0) { '必須ファイル・bundled Python 揃っている' }
    else { "足りない: $($missing -join '・')" }
    $pathText = if (-not $State.Default) { '対象外 (一時ディレクトリ)' }
    elseif ($State.PathOk) { "$($Locations.BinDir) あり" }
    else { "$($Locations.BinDir) 無し → 追加する" }
    $resolvedText = switch ($State.PathKind) {
        'ours' { $State.PathResolved }
        'other' { "$($State.PathResolved) (dotfiles のものではない)" }
        default { '見つからない' }
    }

    $rows = @(
        @{ Text = "Google Cloud CLI (gcloud、$($Locations.InstallDir))"; Warn = $false; Indent = $false }
        @{ Text = "入っている版     : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版       : $Target → $planText"; Warn = ($State.Plan -ne 'none'); Indent = $true }
        @{ Text = "展開ファイル     : $filesText"; Warn = (($State.Plan -ne 'install') -and ($missing.Count -gt 0)); Indent = $true }
        @{ Text = "ユーザー PATH    : $pathText"; Warn = ($State.Default -and ($State.Plan -ne 'install') -and (-not $State.PathOk)); Indent = $true }
        @{ Text = "PATH の gcloud   : $resolvedText"; Warn = ($State.Default -and ($State.PathKind -eq 'other')); Indent = $true }
    )
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    if (($State.Plan -in @('change', 'repair')) -and ($State.BusyCount -gt 0)) {
        [pscustomobject]@{ Text = "※ gcloud 置き場所のプロセスが $($State.BusyCount) 個動いている。入れ替えるには、動いている gcloud / gsutil / bq を終えてから打ち直す (このスクリプトは止めない)"; Warn = $false }
    }
    $problems = Get-GcloudProblems -State $State
    foreach ($m in @($problems.Manual)) {
        switch ($m) {
            'arch' {
                [pscustomobject]@{ Text = "※ Google Cloud CLI の Windows bundled-python zip は x64 (AMD64 / ARM64) 向け。この PC ($($State.Architecture)) には入れない"; Warn = $false }
            }
            'other' {
                $cut = "$($State.PathResolved)".LastIndexOf('\')
                $dir = if ($cut -gt 0) { "$($State.PathResolved)".Substring(0, $cut) } else { "$($State.PathResolved)" }
                [pscustomobject]@{ Text = "※ PATH のずれは Install-Gcloud では直らない。$dir の gcloud (公式インストーラなど) を外すか、その dir を PATH から外す (win/README.md の「Google Cloud CLI (gcloud)」)"; Warn = $false }
            }
        }
    }
}

# 締めの行 (Windows の runner が「→ Install-Gcloud で入れる」「→ Install-Gcloud で揃える」「→ ※ の手順で直す」を読む)。揃っていれば何も返さない
function Format-GcloudVerdict {
    param($State, $Problems)
    if (-not $State.ArchSupported) {
        "⚠️ この PC の CPU ($($State.Architecture)) には Google Cloud CLI (gcloud) を入れられない → ※ の手順で直す ⚠️"
        return
    }
    if ($State.Plan -eq 'install') { '⚠️ Google Cloud CLI (gcloud) が入っていない → Install-Gcloud で入れる ⚠️' }
    elseif (@($Problems.Sync).Count -gt 0) { '⚠️ Google Cloud CLI (gcloud) が固定した版・置き場所と揃っていない → Install-Gcloud で揃える ⚠️' }
    if (@($Problems.Manual) -contains 'other') {
        '⚠️ PATH で dotfiles の gcloud より先に別の gcloud が引かれる → ※ の手順で直す ⚠️'
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (テストでは差し替える)
# ---------------------------------------------------------------------------

function Invoke-GcloudNative {
    param([string]$FilePath, [string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    $lines = @(& $FilePath @Arguments 2>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $lines }
}

function Get-GcloudFileHash {
    param([string]$Path)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $stream = [IO.File]::OpenRead($Path)
        try {
            -join ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString('x2') })
        } finally {
            $stream.Dispose()
        }
    } catch {
        $null
    } finally {
        $sha.Dispose()
    }
}

# curl.exe で落とす (Install-Codex.ps1 と同じタイムアウト・低速打ち切り)。落とせなければ例外
function Save-GcloudDownload {
    param([string]$Url, [string]$OutFile)
    if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue)) {
        throw 'curl.exe が見つからない (Windows 10 1803 以降が必要)'
    }
    $result = Invoke-GcloudNative -FilePath 'curl.exe' -Arguments @('-fsSL', '--connect-timeout', '30', '--speed-limit', '1024', '--speed-time', '60', $Url, '-o', $OutFile)
    if ($result.ExitCode -ne 0) {
        throw "$Url を落とせない (curl.exe の終了コード $($result.ExitCode)) $($result.Lines -join ' ')"
    }
}

# zip の全エントリに Path Traversal・google-cloud-sdk/ 外への飛び出しが無いことを展開前に検査し、シンボリックリンクのエントリの名前を返す
function Assert-GcloudZipEntriesSafe {
    param([string]$ZipPath)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        if ($archive.Entries.Count -eq 0) { throw 'zip が空' }
        foreach ($entry in $archive.Entries) {
            if (-not (Test-GcloudSafeZipEntryName -Name $entry.FullName)) {
                throw "zip に想定外のパスがある: $($entry.FullName)"
            }
            # 外部属性の上 16 bit は Unix のモードで、その上 4 bit (種類) の 0xA000 がシンボリックリンク
            if ((($entry.ExternalAttributes -shr 16) -band 0xF000) -eq 0xA000) { $entry.FullName }
        }
    } finally {
        $archive.Dispose()
    }
}

# zip を $ExtractRoot へ展開する (展開後に $ExtractRoot\google-cloud-sdk ができる)。
# Windows では 34,000 ファイル超を高速展開するため System32\tar.exe を優先し、無い環境では .NET の ZipFile を使う。
# シンボリックリンクは、作るのに管理者の権限か開発者モードが要り、tar.exe は 1 つでも作れないと終了コード 1 を返す。権限の有る無しで
# 結果が変わらないよう、作れる PC でも置かない
function Expand-GcloudZip {
    param([string]$ZipPath, [string]$ExtractRoot)
    $links = @(Assert-GcloudZipEntriesSafe -ZipPath $ZipPath)
    if ($links.Count -gt 0) {
        Write-Host "zip の中のシンボリックリンク $($links.Count) 個は置かない (管理者の権限か開発者モードが無いと作れないため。どの PC でも同じ)"
    }
    New-Item -ItemType Directory -Force -Path $ExtractRoot | Out-Null
    $tar = if ($env:SystemRoot) { Join-Path $env:SystemRoot 'System32\tar.exe' } else { '' }
    if ($tar -and (Test-Path -LiteralPath $tar -PathType Leaf)) {
        $excludes = @($links | ForEach-Object { '--exclude'; ConvertTo-GcloudTarExclude -Name $_ })
        $res = Invoke-GcloudNative -FilePath $tar -Arguments (@('-xf', $ZipPath, '-C', $ExtractRoot) + $excludes)
        if ($res.ExitCode -ne 0) {
            throw "zip を展開できなかった (tar.exe の終了コード $($res.ExitCode)) $($res.Lines -join ' ')"
        }
        return
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::ExtractToDirectory($ZipPath, $ExtractRoot)
    # .NET はリンクを作らず、行き先の文字だけのファイルを置く。消して、tar.exe で展開したときと同じ中身にする
    foreach ($name in $links) {
        Remove-Item -LiteralPath (Join-GcloudPath -Root $ExtractRoot -Relative ($name -replace '/', '\')) -Force
    }
}

function Read-GcloudVersionFile {
    param([string]$InstallDir)
    $verPath = Join-Path $InstallDir 'VERSION'
    if (-not (Test-Path -LiteralPath $verPath -PathType Leaf)) { return $null }
    try {
        ConvertTo-GcloudVersion -Text ([IO.File]::ReadAllText($verPath))
    } catch {
        $null
    }
}

function Write-GcloudMeta {
    param([string]$InstallDir, [string]$Version, [string]$ZipSha256)
    $metaPath = Join-Path $InstallDir '.dotfiles-version.json'
    $json = "{`"version`":`"$Version`",`"zipSha256`":`"$($ZipSha256.ToLowerInvariant())`"}`n"
    [IO.File]::WriteAllText($metaPath, $json, [Text.UTF8Encoding]::new($false))
}

function Read-GcloudMeta {
    param([string]$InstallDir)
    $metaPath = Join-Path $InstallDir '.dotfiles-version.json'
    if (-not (Test-Path -LiteralPath $metaPath -PathType Leaf)) { return $null }
    try {
        ConvertFrom-GcloudMeta -Text ([IO.File]::ReadAllText($metaPath))
    } catch {
        $null
    }
}

function Get-GcloudUserPathRaw {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $false)
    if ($null -eq $key) { return [pscustomobject]@{ Raw = ''; Kind = [Microsoft.Win32.RegistryValueKind]::ExpandString } }
    try {
        if ($key.GetValueNames() -contains 'Path') {
            return [pscustomobject]@{
                Raw  = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
                Kind = $key.GetValueKind('Path')
            }
        }
        [pscustomobject]@{ Raw = ''; Kind = [Microsoft.Win32.RegistryValueKind]::ExpandString }
    } finally {
        $key.Close()
    }
}

function Set-GcloudUserPathRaw {
    param([string]$Value, $Kind)
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $key.SetValue('Path', $Value, $Kind)
    } finally {
        $key.Close()
    }
    [Environment]::SetEnvironmentVariable('DOTFILES_GCLOUD_PATH_REFRESH', '1', 'User')
    [Environment]::SetEnvironmentVariable('DOTFILES_GCLOUD_PATH_REFRESH', $null, 'User')
}

function Add-GcloudUserPath {
    param([string]$Dir)
    $user = Get-GcloudUserPathRaw
    if ((Get-GcloudPathEntryCount -Raw $user.Raw -Dir $Dir) -eq 0) {
        Set-GcloudUserPathRaw -Value (Get-GcloudPathValueWithEntry -Raw $user.Raw -Dir $Dir) -Kind $user.Kind
        Write-Host "ユーザーの PATH に $Dir を足した (新しい端末から gcloud と打てる)"
    }
    $env:Path = Get-GcloudPathValueWithEntry -Raw $env:Path -Dir $Dir
}

function Get-GcloudMachineUserPath {
    @([Environment]::GetEnvironmentVariable('Path', 'Machine'), [Environment]::GetEnvironmentVariable('Path', 'User')) -join ';'
}

function Get-GcloudBusyProcess {
    param([string]$InstallDir)
    try {
        foreach ($p in @(Get-CimInstance Win32_Process -ErrorAction Stop)) {
            if (Test-GcloudBusyPath -Path $p.ExecutablePath -InstallDir $InstallDir) {
                [pscustomobject]@{ Id = $p.ProcessId; Name = $p.Name; Path = $p.ExecutablePath }
            }
        }
    } catch {
        # Linux の pwsh や WMI が無い環境では空
    }
}

function Get-GcloudIoRetryPolicy { [pscustomobject]@{ IntervalMs = 250; LimitMs = 30000 } }

function Wait-GcloudIoRetry {
    param([int]$Milliseconds)
    Start-Sleep -Milliseconds $Milliseconds
}

function Test-GcloudTransientIoError {
    param([Exception]$Exception)
    for ($e = $Exception; $null -ne $e; $e = $e.InnerException) {
        if ($e -is [UnauthorizedAccessException]) { return $true }
        if ($e -is [IO.IOException]) {
            $hr = $e.HResult
            return ((($hr -shr 16) -band 0x1FFF) -eq 7) -and (($hr -band 0xFFFF) -in @(5, 32, 33))
        }
    }
    $false
}

function Move-GcloudDirectoryOnce {
    param([string]$Path, [string]$Destination)
    [IO.Directory]::Move($Path, $Destination)
}

function Move-GcloudDirectory {
    param([string]$Path, [string]$Destination)
    $policy = Get-GcloudIoRetryPolicy
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $waited = 0
    while ($true) {
        try {
            Move-GcloudDirectoryOnce -Path $Path -Destination $Destination
            return
        } catch {
            if (-not (Test-GcloudTransientIoError -Exception $_.Exception)) { throw }
            if (($waited -ge $policy.LimitMs) -or ($watch.ElapsedMilliseconds -ge $policy.LimitMs)) { throw }
            Wait-GcloudIoRetry -Milliseconds $policy.IntervalMs
            $waited += $policy.IntervalMs
        }
    }
}

# ディレクトリを丸ごと消す (消せなくても例外にしない)。Windows PowerShell 5.1 は、260 字を超えるパスに当たると残りを置いたまま止まるので、
# 長いパスも通る \\?\ を付けて渡す (付けられるのはドライブのパスだけ)
function Remove-GcloudDirectory {
    param([string]$Path)
    $target = if ($Path -match '^[A-Za-z]:\\') { "\\?\$Path" } else { $Path }
    Remove-Item -LiteralPath $target -Recurse -Force -ErrorAction SilentlyContinue
}

function Get-GcloudState {
    param($Locations, [string]$Target, $Releases, [string]$Architecture)
    $archSupported = Test-GcloudSupportedArchitecture -Architecture $Architecture
    $cmdExists = Test-Path -LiteralPath $Locations.Cmd -PathType Leaf
    # if の式は中の @( ) をほどいて返す (0 件は $null、1 件は中身だけ) ので、式の外側を @( ) で包んで配列のままにする ($busy も同じ)
    $missing = @(if ($cmdExists) { Get-GcloudMissingFiles -InstallDir $Locations.InstallDir | Where-Object { $_ } } else { Get-GcloudExpectedFiles })
    $verFile = if ($cmdExists) { Read-GcloudVersionFile -InstallDir $Locations.InstallDir } else { $null }
    $meta = if ($cmdExists) { Read-GcloudMeta -InstallDir $Locations.InstallDir } else { $null }
    $installed = $verFile
    $hashMatches = $true
    if ($cmdExists) {
        if ($null -eq $meta) {
            # メタデータが無ければ SHA-256 検証済みの配置と確認できないので入れ直す
            $hashMatches = $false
        } else {
            if ($verFile -and ($meta.Version -cne $verFile)) {
                $hashMatches = $false
            }
            if ($Releases.Contains($Target)) {
                $hashMatches = $hashMatches -and (Test-GcloudHashMatch -Expected $Releases[$Target] -Actual $meta.ZipSha256)
            }
        }
    }
    $pathOk = $true
    $resolved = $null
    $pathKind = 'none'
    if ($Locations.Default) {
        $user = Get-GcloudUserPathRaw
        $pathOk = ((Get-GcloudPathEntryCount -Raw $user.Raw -Dir $Locations.BinDir) -gt 0)
        $resolved = Resolve-GcloudOnPath -PathValue (Get-GcloudMachineUserPath) -Exists { param($p) Test-Path -LiteralPath $p -PathType Leaf }
        $pathKind = Get-GcloudPathKind -Resolved $resolved -BinDir $Locations.BinDir
    }
    $busy = @(if ($cmdExists) { Get-GcloudBusyProcess -InstallDir $Locations.InstallDir })
    $plan = Get-GcloudPlan -CmdExists $cmdExists -Installed $installed -Target $Target -MissingFiles $missing -HashMatches $hashMatches
    [pscustomobject]@{
        Architecture  = $Architecture
        ArchSupported = $archSupported
        Default       = $Locations.Default
        CmdExists     = $cmdExists
        Installed     = $installed
        HashMatches   = $hashMatches
        MissingFiles  = $missing
        Plan          = $plan
        Direction     = Get-GcloudDirection -Installed $installed -Target $Target
        PathOk        = $pathOk
        PathResolved  = $resolved
        PathKind      = $pathKind
        Busy          = $busy
        BusyCount     = $busy.Count
    }
}

function Write-GcloudState {
    param($State, [string]$Target, $Locations)
    foreach ($row in (Format-GcloudState -State $State -Target $Target -Locations $Locations)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
    foreach ($line in @(Format-GcloudVerdict -State $State -Problems (Get-GcloudProblems -State $State))) {
        Write-Host $line -ForegroundColor Yellow
    }
}

function Save-GcloudPackage {
    param([string]$Url, [string]$Expected, [string]$Version, [string]$InstallDir)
    $parent = Split-Path -Parent $InstallDir
    $leaf = Split-Path -Leaf $InstallDir
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    $zipFile = Join-Path $parent "$leaf.download-$PID.zip"
    $extractRoot = Join-Path $parent "$leaf.extract-$PID"
    $oldDir = Join-Path $parent "$leaf.old-$PID"
    $swappedOld = $false
    try {
        Write-Host "落とす: $Url"
        try {
            Save-GcloudDownload -Url $Url -OutFile $zipFile
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと上の URL を確かめて打ち直す'
            return $false
        }
        $actual = Get-GcloudFileHash -Path $zipFile
        if (-not $actual) {
            Write-Host '落とした zip を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-GcloudHashMatch -Expected $Expected -Actual $actual)) {
            Write-Host 'SHA-256 が固定した値と合わないので展開しない (何も変えていない)'
            Write-Host "  固定した値 : $Expected"
            Write-Host "  落とした物 : $actual"
            Write-Host '配布 zip が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        try {
            Expand-GcloudZip -ZipPath $zipFile -ExtractRoot $extractRoot
        } catch {
            Write-Host "展開できなかった: $($_.Exception.Message)"
            return $false
        }
        $stageDir = Join-Path $extractRoot 'google-cloud-sdk'
        if (-not (Test-Path -LiteralPath $stageDir -PathType Container)) {
            Write-Host 'zip の直下に google-cloud-sdk ディレクトリが無い。何も変えていない'
            return $false
        }
        $missing = @(Get-GcloudMissingFiles -InstallDir $stageDir | Where-Object { $_ })
        if ($missing.Count -gt 0) {
            Write-Host "zip の中身に必要なファイルが足りない ($($missing -join '・'))。何も変えていない"
            return $false
        }
        $gotVersion = Read-GcloudVersionFile -InstallDir $stageDir
        if ($gotVersion -cne $Version) {
            Write-Host "zip の中の VERSION ($gotVersion) が固定した版 ($Version) と違う。何も変えていない"
            return $false
        }
        Write-GcloudMeta -InstallDir $stageDir -Version $Version -ZipSha256 $Expected

        if (Test-Path -LiteralPath $InstallDir) {
            try {
                Move-GcloudDirectory -Path $InstallDir -Destination $oldDir
                $swappedOld = $true
            } catch {
                Write-Host "既存の置き場所を退避できなかった: $($_.Exception.Message)"
                Write-Host 'gcloud 関連プロセスが動いていれば、終えてから打ち直す (何も変えていない)'
                return $false
            }
        }
        try {
            Move-GcloudDirectory -Path $stageDir -Destination $InstallDir
        } catch {
            Write-Host "展開したディレクトリを置けなかった: $($_.Exception.Message)"
            if ($swappedOld -and (Test-Path -LiteralPath $oldDir) -and (-not (Test-Path -LiteralPath $InstallDir))) {
                try { Move-GcloudDirectory -Path $oldDir -Destination $InstallDir } catch { $null = $_ }
            }
            return $false
        }
        Write-Host "展開した: $InstallDir (版 $Version、SHA-256 検証済み)"
        return $true
    } finally {
        Remove-Item -LiteralPath $zipFile -Force -ErrorAction SilentlyContinue
        Remove-GcloudDirectory -Path $extractRoot
        if ($swappedOld -and (Test-Path -LiteralPath $InstallDir)) {
            Remove-GcloudDirectory -Path $oldDir
        }
    }
}

function Invoke-InstallGcloud {
    param([string]$Version, [switch]$Check, [switch]$IfMissing, [string]$InstallDir)
    if (-not $Version) { $Version = Get-GcloudDefaultVersion }
    $releases = Get-GcloudReleases
    if (-not $releases.Contains($Version)) {
        Write-Host "版 $Version の SHA-256 が Install-Gcloud.ps1 の表 (Get-GcloudReleases) に無い。表にある版: $(@($releases.Keys) -join ', ')"
        return 2
    }
    $arch = Get-GcloudArchitecture -Architecture $env:PROCESSOR_ARCHITECTURE -Architecture6432 $env:PROCESSOR_ARCHITEW6432
    $resolvedDir = if ($InstallDir) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir) } else { '' }
    $locations = Get-GcloudLocations -InstallDir $resolvedDir -LocalAppData $env:LOCALAPPDATA

    $state = Get-GcloudState -Locations $locations -Target $Version -Releases $releases -Architecture $arch
    Write-GcloudState -State $state -Target $Version -Locations $locations
    $problems = Get-GcloudProblems -State $state
    $code = Get-GcloudExitCode -State $state -Problems $problems

    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        if ($code -eq 0) { Write-Host '揃っている' }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }
    if ((-not $state.ArchSupported) -or (($state.Plan -ne 'install') -and (@($problems.Sync).Count -eq 0))) {
        Write-Host 'Install-Gcloud で直せるものは無い (上の ※ の行の手順で直す)'
        return 1
    }

    if ((Get-GcloudApplyBlocker -Plan $state.Plan -BusyCount $state.BusyCount) -eq 'busy') {
        Write-Host 'gcloud 置き場所のプロセスが動いていて置き換えられない。動いている gcloud / gsutil / bq を終えてから打ち直す (このスクリプトは止めない):'
        foreach ($p in @($state.Busy)) {
            Write-Host "  $($p.Id)  $($p.Path)"
        }
        return 1
    }

    if ($state.Plan -ne 'none') {
        $saved = Save-GcloudPackage -Url (Get-GcloudDownloadUrl -Version $Version) -Expected $releases[$Version] -Version $Version -InstallDir $locations.InstallDir
        if (-not $saved) { return 1 }
    }
    if ($locations.Default -and (-not $state.PathOk)) {
        try {
            Add-GcloudUserPath -Dir $locations.BinDir
        } catch {
            Write-Host "ユーザーの PATH へ追加できなかった: $($_.Exception.Message)"
        }
    }

    Write-Host ''
    $after = Get-GcloudState -Locations $locations -Target $Version -Releases $releases -Architecture $arch
    Write-GcloudState -State $after -Target $Version -Locations $locations
    if ((Get-GcloudExitCode -State $after -Problems (Get-GcloudProblems -State $after)) -eq 0) {
        Write-Host '揃った'
        return 0
    }
    return 1
}

if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallGcloud -Version $Version -Check:$Check -IfMissing:$IfMissing -InstallDir $InstallDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
