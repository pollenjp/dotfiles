<#
.SYNOPSIS
Windows の MuPDF (mutool。公式 Windows 配布 zip の mupdf-<版>-windows.zip) を、dotfiles が固定した版に揃える。

.DESCRIPTION
dotfiles の win/mupdf/Install-MuPDF.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-MuPDF から呼ぶ (win/README.md の「MuPDF (mutool)」)。
入れて揃えるのは Windows の runner の手順 mupdf (ホストの値の [tools] windowsMupdf が on のマシンだけ。
既定はグループ almost・all で on、minimum で off)。

MuPDF 公式配布アーカイブ (https://mupdf.com/downloads/archive/mupdf-<版>-windows.zip) を curl.exe で落とし、
SHA-256 が表 (Get-MuPDFReleases) の値と完全一致するときだけ、Path Traversal とシンボリックリンクを検査したうえで
mupdf-<版>-windows/ 配下のファイルを %LOCALAPPDATA%\Programs\mupdf へ展開・入れ替えし、
そのディレクトリをユーザーの PATH の末尾に追加する。SHA-256 が合わなければ何も置かずに止まる。
UAC・常駐プロセスは一切使わない。

置き場所の exe (mutool.exe・mupdf.exe・mupdf-gl.exe) が動いている間は置き換えられないので、
入れ替え・修復が要るときに動いていれば、何も変えずに止まって知らせる (止めはしない)。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。
Windows PowerShell 5.1 と PowerShell 7 の両方で動く書き方にする。

.PARAMETER Version
固定する版。表 (Get-MuPDFReleases) にある版。公開から 7 日以上経過した安定版のみ採用する (win/README.md の「MuPDF (mutool) の新しい版が出たとき」)。

.PARAMETER Check
今の状態と固定した版・展開ファイル・ユーザー PATH との差を出すだけで、何も変えない。
揃っていれば終了コード 0、差があれば 1、入っていなければ 3、引数の誤りや例外なら 2。

.PARAMETER IfMissing
入っていなければ固定した版を入れ、ユーザー PATH に足す。入っていれば -Check と同じで、何も変えない。

.PARAMETER InstallDir
展開するディレクトリ。既定は %LOCALAPPDATA%\Programs\mupdf。試すときだけ一時ディレクトリへ向ける
(既定でなければ、ユーザーの PATH には触らない)。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing,
    [string]$InstallDir = ''
)

$script:MuPDFScriptRoot = $PSScriptRoot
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
# 副作用の無い関数 (Install-MuPDF.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

function Get-MuPDFDefaultVersion {
    Get-WinPinVersion -Name 'mupdf' -ScriptRoot $script:MuPDFScriptRoot
}

# 版ごとの Windows 配布 zip の SHA-256 (win/pins.json の tools.mupdf.releases から読む)。
function Get-MuPDFReleases {
    Get-WinPinReleaseStringMap -Name 'mupdf' -Field 'zip' -ScriptRoot $script:MuPDFScriptRoot
}

# 32 bit の PowerShell から呼ばれても OS の arch を見る (PROCESSOR_ARCHITEW6432 が先)
function Get-MuPDFArchitecture {
    param([string]$Architecture, [string]$Architecture6432)
    if ($Architecture6432) { return $Architecture6432 }
    $Architecture
}

# Windows 配布 zip が動く OS の arch か (AMD64 と、エミュレーションのある ARM64)
function Test-MuPDFSupportedArchitecture {
    param([string]$Architecture)
    ($Architecture -eq 'AMD64') -or ($Architecture -eq 'ARM64')
}

# 展開先 (%LOCALAPPDATA%\Programs\mupdf) 直下に無ければならない必須ファイル
function Get-MuPDFExpectedFiles {
    @(
        'mutool.exe'
    )
}

# $Root の下の、\ で区切った相対パスのパス (Join-Path でつなぐので Linux の pwsh テストでもそのまま動く)
function Join-MuPDFPath {
    param([string]$Root, [string]$Relative)
    $path = $Root
    foreach ($segment in ($Relative -split '[\\/]')) {
        if ($segment) { $path = Join-Path $path $segment }
    }
    $path
}

# 版の公式ダウンロード URL
function Get-MuPDFDownloadUrl {
    param([string]$Version)
    "https://mupdf.com/downloads/archive/mupdf-$Version-windows.zip"
}

# zip 内のトップレベルディレクトリ名
function Get-MuPDFZipRootDir {
    param([string]$Version)
    "mupdf-$Version-windows"
}

# 落とした物の SHA-256 が固定した値と同じか。どちらかが空なら同じと見ない
function Test-MuPDFHashMatch {
    param([string]$Expected, [string]$Actual)
    [bool]($Expected -and $Actual -and ($Expected.ToLowerInvariant() -ceq $Actual.ToLowerInvariant()))
}

# 版の文字列 ("1.28.5") が X.Y.Z か X.Y か。正しければトリムした文字列、違えば $null
function ConvertTo-MuPDFVersion {
    param([string]$Text)
    if ("$Text" -match '^\s*([0-9]+\.[0-9]+(?:\.[0-9]+)?)\s*$') {
        return $Matches[1]
    }
    $null
}

# mutool.exe -v の出力 (stderr に "mutool version 1.28.5") から版を拾う。無ければ $null
function Get-MuPDFVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in @($Lines)) {
        if ("$line" -match 'mutool\s+version\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?)(?![0-9.])') {
            return $Matches[1]
        }
    }
    $null
}

# 展開した zip のメタデータ (.dotfiles-version.json) を読む。読めなければ $null
function ConvertFrom-MuPDFMeta {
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
    $v = if ($null -ne $vProp) { ConvertTo-MuPDFVersion -Text "$($vProp.Value)" } else { $null }
    $s = if ($null -ne $sProp) { "$($sProp.Value)" } else { '' }
    if (-not $v) { return $null }
    [pscustomobject]@{ Version = $v; ZipSha256 = $s.ToLowerInvariant() }
}

# 展開先にある必須ファイルのうち足りないものを返す
function Get-MuPDFMissingFiles {
    param([string]$InstallDir)
    @(Get-MuPDFExpectedFiles | Where-Object {
            -not (Test-Path -LiteralPath (Join-MuPDFPath -Root $InstallDir -Relative $_) -PathType Leaf)
        })
}

# zip のエントリ名が安全な mupdf-<Version>-windows/ 配下の相対パスか (Path Traversal 防止)
function Test-MuPDFSafeZipEntryName {
    param([string]$Name, [string]$Version)
    if (-not $Name -or -not $Version) { return $false }
    if ($Name.Contains(':') -or $Name.StartsWith('/') -or $Name.StartsWith('\')) { return $false }
    $normalized = $Name -replace '\\', '/'
    $segments = @($normalized -split '/')
    $expectedRoot = Get-MuPDFZipRootDir -Version $Version
    if ($segments[0] -cne $expectedRoot) { return $false }
    foreach ($seg in $segments) {
        if (($seg -eq '..') -or ($seg -eq '.')) { return $false }
    }
    $true
}

# 検証済みエントリ名から先頭の mupdf-<Version>-windows/ を外した相対パスを返す (ルート自身なら空文字)
function Get-MuPDFRelativeEntryPath {
    param([string]$Name, [string]$Version)
    $normalized = ($Name -replace '\\', '/').TrimEnd('/')
    $prefix = (Get-MuPDFZipRootDir -Version $Version) + '/'
    if ($normalized -ceq (Get-MuPDFZipRootDir -Version $Version)) { return '' }
    if ($normalized.StartsWith($prefix, [StringComparison]::Ordinal)) {
        return $normalized.Substring($prefix.Length)
    }
    ''
}

# することを決める: install (mutool.exe が無い) / repair (ファイル欠損・版が読めない・SHA-256 不一致) / change (版が違う) / none
function Get-MuPDFPlan {
    param(
        [bool]$ExeExists,
        [string]$Installed,
        [string]$Target,
        [string[]]$MissingFiles = @(),
        [bool]$HashMatches = $true
    )
    if (-not $ExeExists) { return 'install' }
    $absent = @($MissingFiles | Where-Object { $_ })
    if (($absent.Count -gt 0) -or (-not $Installed) -or (-not $HashMatches)) { return 'repair' }
    if ($Installed -cne $Target) { return 'change' }
    'none'
}

# 入れ替えの向き (up / down / same / unknown)
function Get-MuPDFDirection {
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
function ConvertTo-MuPDFNormalizedPathEntry {
    param([string]$Entry)
    $t = "$Entry".Trim().Trim('"').TrimEnd('\', '/')
    $t.ToLowerInvariant()
}

# ユーザーの PATH の生の値に $Dir が何個入っているか (%VAR% は展開せずに展開済みと生の両方で比べる)
function Get-MuPDFPathEntryCount {
    param([string]$Raw, [string]$Dir)
    $want = ConvertTo-MuPDFNormalizedPathEntry -Entry $Dir
    if (-not $want) { return 0 }
    $count = 0
    foreach ($part in ($Raw -split ';')) {
        if (-not "$part".Trim()) { continue }
        $expanded = [Environment]::ExpandEnvironmentVariables($part)
        if ((ConvertTo-MuPDFNormalizedPathEntry -Entry $part) -eq $want -or
            (ConvertTo-MuPDFNormalizedPathEntry -Entry $expanded) -eq $want) {
            $count++
        }
    }
    $count
}

# ユーザーの PATH の末尾に $Dir を足した文字列 (既にあればそのまま)
function Get-MuPDFPathValueWithEntry {
    param([string]$Raw, [string]$Dir)
    if ((Get-MuPDFPathEntryCount -Raw $Raw -Dir $Dir) -gt 0) { return $Raw }
    $trimmed = $Raw.TrimEnd(';')
    if (-not $trimmed) { return $Dir }
    "$trimmed;$Dir"
}

# PATH (; 区切り) の前から、mutool と打って引かれるもの (mutool.exe・.cmd・.bat) を探す。無ければ $null
function Resolve-MuPDFOnPath {
    param([string]$PathValue, [scriptblock]$Exists)
    foreach ($entry in ($PathValue -split ';')) {
        $dir = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"')).TrimEnd('\')
        if (-not $dir) { continue }
        foreach ($name in @('mutool.exe', 'mutool.cmd', 'mutool.bat')) {
            $candidate = "$dir\$name"
            if (& $Exists $candidate) { return $candidate }
        }
    }
    $null
}

# PATH で引かれる mutool の種類: ours (dotfiles の置き場所) / other (別の mutool) / none (見つからない)
function Get-MuPDFPathKind {
    param([string]$Resolved, [string]$InstallDir)
    if (-not $Resolved) { return 'none' }
    $cut = $Resolved.LastIndexOf('\')
    $dir = if ($cut -gt 0) { $Resolved.Substring(0, $cut) } else { '' }
    if ($dir -ieq $InstallDir.TrimEnd('\')) { return 'ours' }
    'other'
}

# 動いているプロセスが置き場所の下の exe であれば邪魔と見る
function Test-MuPDFBusyPath {
    param([string]$Path, [string]$InstallDir)
    if (-not $Path) { return $false }
    $Path.StartsWith($InstallDir.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)
}

# 置き場所 (既定は %LOCALAPPDATA%\Programs\mupdf) と exe のパス
function Get-MuPDFLocations {
    param([string]$InstallDir, [string]$LocalAppData)
    $default = "$($LocalAppData.TrimEnd('\'))\Programs\mupdf"
    $dir = if ($InstallDir) { $InstallDir.TrimEnd('\') } else { $default }
    [pscustomobject]@{
        InstallDir = $dir
        Exe        = "$dir\mutool.exe"
        Default    = ($dir -ieq $default)
    }
}

# 直すこと。Sync は Install-MuPDF で直るもの (version・path)、Manual は人が ※ の手順で直すもの (arch・other)
function Get-MuPDFProblems {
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
function Get-MuPDFExitCode {
    param($State, $Problems)
    if (-not $State.ArchSupported) { return 1 }
    if ($State.Plan -eq 'install') { return 3 }
    if ((@($Problems.Sync).Count -gt 0) -or (@($Problems.Manual).Count -gt 0)) { return 1 }
    0
}

# 揃える前に止める理由。入れ替え・修復が要るのに置き場所の下のプロセスが動いていれば 'busy'
function Get-MuPDFApplyBlocker {
    param([string]$Plan, [int]$BusyCount)
    if (($Plan -in @('change', 'repair')) -and ($BusyCount -gt 0)) { return 'busy' }
    $null
}

# 状態の表の行
function Format-MuPDFState {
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
    else { '不明 (版を読めない)' }
    $missing = @($State.MissingFiles | Where-Object { $_ })
    $filesText = if ($State.Plan -eq 'install') { '未配置' }
    elseif ($missing.Count -eq 0) { 'mutool.exe 揃っている' }
    else { "足りない: $($missing -join '・')" }
    $pathText = if (-not $State.Default) { '対象外 (一時ディレクトリ)' }
    elseif ($State.PathOk) { "$($Locations.InstallDir) あり" }
    else { "$($Locations.InstallDir) 無し → 追加する" }
    $resolvedText = switch ($State.PathKind) {
        'ours' { $State.PathResolved }
        'other' { "$($State.PathResolved) (dotfiles のものではない)" }
        default { '見つからない' }
    }

    $rows = @(
        @{ Text = "MuPDF (mutool、$($Locations.InstallDir))"; Warn = $false; Indent = $false }
        @{ Text = "入っている版     : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版       : $Target → $planText"; Warn = ($State.Plan -ne 'none'); Indent = $true }
        @{ Text = "展開ファイル     : $filesText"; Warn = (($State.Plan -ne 'install') -and ($missing.Count -gt 0)); Indent = $true }
        @{ Text = "ユーザー PATH    : $pathText"; Warn = ($State.Default -and ($State.Plan -ne 'install') -and (-not $State.PathOk)); Indent = $true }
        @{ Text = "PATH の mutool   : $resolvedText"; Warn = ($State.Default -and ($State.PathKind -eq 'other')); Indent = $true }
    )
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    if (($State.Plan -in @('change', 'repair')) -and ($State.BusyCount -gt 0)) {
        [pscustomobject]@{ Text = "※ MuPDF 置き場所のプロセスが $($State.BusyCount) 個動いている。入れ替えるには、動いている mutool / mupdf を終えてから打ち直す (このスクリプトは止めない)"; Warn = $false }
    }
    $problems = Get-MuPDFProblems -State $State
    foreach ($m in @($problems.Manual)) {
        switch ($m) {
            'arch' {
                [pscustomobject]@{ Text = "※ MuPDF の Windows 配布 zip は AMD64 / ARM64 向け。この PC ($($State.Architecture)) には入れない"; Warn = $false }
            }
            'other' {
                $cut = "$($State.PathResolved)".LastIndexOf('\')
                $dir = if ($cut -gt 0) { "$($State.PathResolved)".Substring(0, $cut) } else { "$($State.PathResolved)" }
                [pscustomobject]@{ Text = "※ PATH のずれは Install-MuPDF では直らない。$dir の mutool を外すか、その dir を PATH から外す (win/README.md の「MuPDF (mutool)」)"; Warn = $false }
            }
        }
    }
}

# 締めの行 (Windows の runner が「→ Install-MuPDF で入れる」「→ Install-MuPDF で揃える」「→ ※ の手順で直す」を読む)。揃っていれば何も返さない
function Format-MuPDFVerdict {
    param($State, $Problems)
    if (-not $State.ArchSupported) {
        "⚠️ この PC の CPU ($($State.Architecture)) には MuPDF (mutool) を入れられない → ※ の手順で直す ⚠️"
        return
    }
    if ($State.Plan -eq 'install') { '⚠️ MuPDF (mutool) が入っていない → Install-MuPDF で入れる ⚠️' }
    elseif (@($Problems.Sync).Count -gt 0) { '⚠️ MuPDF (mutool) が固定した版・置き場所と揃っていない → Install-MuPDF で揃える ⚠️' }
    if (@($Problems.Manual) -contains 'other') {
        '⚠️ PATH で dotfiles の mutool より先に別の mutool が引かれる → ※ の手順で直す ⚠️'
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (テストでは差し替える)
# ---------------------------------------------------------------------------

function Invoke-MuPDFNative {
    param([string]$FilePath, [string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    $lines = @(& $FilePath @Arguments 2>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $lines }
}

function Get-MuPDFFileHash {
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

# curl.exe で落とす (Install-Gcloud.ps1 と同じタイムアウト・低速打ち切り)。落とせなければ例外
function Save-MuPDFDownload {
    param([string]$Url, [string]$OutFile)
    if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue)) {
        throw 'curl.exe が見つからない (Windows 10 1803 以降が必要)'
    }
    $result = Invoke-MuPDFNative -FilePath 'curl.exe' -Arguments @('-fsSL', '--connect-timeout', '30', '--speed-limit', '1024', '--speed-time', '60', $Url, '-o', $OutFile)
    if ($result.ExitCode -ne 0) {
        throw "$Url を落とせない (curl.exe の終了コード $($result.ExitCode)) $($result.Lines -join ' ')"
    }
}

# zip の全エントリに Path Traversal・mupdf-<Version>-windows/ 外への飛び出し・シンボリックリンクが無いことを検査し、
# 先頭の mupdf-<Version>-windows/ を外して $DestDir 直下へ展開する
function Expand-MuPDFZip {
    param([string]$ZipPath, [string]$DestDir, [string]$Version)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    New-Item -ItemType Directory -Force -Path $DestDir | Out-Null
    $destFull = [IO.Path]::GetFullPath($DestDir).TrimEnd([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar) + [IO.Path]::DirectorySeparatorChar
    $archive = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        if ($archive.Entries.Count -eq 0) { throw 'zip が空' }
        foreach ($entry in $archive.Entries) {
            if (-not (Test-MuPDFSafeZipEntryName -Name $entry.FullName -Version $Version)) {
                throw "zip に想定外のパスがある: $($entry.FullName)"
            }
            if ((($entry.ExternalAttributes -shr 16) -band 0xF000) -eq 0xA000) {
                throw "zip にシンボリックリンクが含まれている: $($entry.FullName)"
            }
        }
        foreach ($entry in $archive.Entries) {
            if (-not $entry.Name) { continue }
            $rel = Get-MuPDFRelativeEntryPath -Name $entry.FullName -Version $Version
            if (-not $rel) { continue }
            $outPath = Join-MuPDFPath -Root $DestDir -Relative $rel
            $outFull = [IO.Path]::GetFullPath($outPath)
            if (-not $outFull.StartsWith($destFull, [StringComparison]::OrdinalIgnoreCase)) {
                throw "zip の展開先が対象ディレクトリ外を指している: $($entry.FullName)"
            }
            $outParent = Split-Path -Parent $outFull
            if ($outParent -and (-not (Test-Path -LiteralPath $outParent -PathType Container))) {
                New-Item -ItemType Directory -Force -Path $outParent | Out-Null
            }
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $outFull, $true)
        }
    } finally {
        $archive.Dispose()
    }
}

function Get-MuPDFExeVersion {
    param([string]$Exe, [int]$TimeoutMs = 10000)
    if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { return $null }
    try {
        $info = New-Object Diagnostics.ProcessStartInfo
        $info.FileName = $Exe
        $info.Arguments = '-v'
        $info.UseShellExecute = $false
        $info.CreateNoWindow = $true
        $info.RedirectStandardOutput = $true
        $info.RedirectStandardError = $true
        $process = [Diagnostics.Process]::Start($info)
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit($TimeoutMs)) {
            try { $process.Kill() } catch { $null = $_ }
            return $null
        }
        $lines = @($stdout.Result -split "`r?`n") + @($stderr.Result -split "`r?`n")
        Get-MuPDFVersionFromOutput -Lines $lines
    } catch {
        $null
    }
}

function Write-MuPDFMeta {
    param([string]$InstallDir, [string]$Version, [string]$ZipSha256)
    $metaPath = Join-Path $InstallDir '.dotfiles-version.json'
    $json = "{`"version`":`"$Version`",`"zipSha256`":`"$($ZipSha256.ToLowerInvariant())`"}`n"
    [IO.File]::WriteAllText($metaPath, $json, [Text.UTF8Encoding]::new($false))
}

function Read-MuPDFMeta {
    param([string]$InstallDir)
    $metaPath = Join-Path $InstallDir '.dotfiles-version.json'
    if (-not (Test-Path -LiteralPath $metaPath -PathType Leaf)) { return $null }
    try {
        ConvertFrom-MuPDFMeta -Text ([IO.File]::ReadAllText($metaPath))
    } catch {
        $null
    }
}

function Get-MuPDFUserPathRaw {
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

function Set-MuPDFUserPathRaw {
    param([string]$Value, $Kind)
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $key.SetValue('Path', $Value, $Kind)
    } finally {
        $key.Close()
    }
    [Environment]::SetEnvironmentVariable('DOTFILES_MUPDF_PATH_REFRESH', '1', 'User')
    [Environment]::SetEnvironmentVariable('DOTFILES_MUPDF_PATH_REFRESH', $null, 'User')
}

function Add-MuPDFUserPath {
    param([string]$Dir)
    $user = Get-MuPDFUserPathRaw
    if ((Get-MuPDFPathEntryCount -Raw $user.Raw -Dir $Dir) -eq 0) {
        Set-MuPDFUserPathRaw -Value (Get-MuPDFPathValueWithEntry -Raw $user.Raw -Dir $Dir) -Kind $user.Kind
        Write-Host "ユーザーの PATH に $Dir を足した (新しい端末から mutool と打てる)"
    }
    $env:Path = Get-MuPDFPathValueWithEntry -Raw $env:Path -Dir $Dir
}

function Get-MuPDFMachineUserPath {
    @([Environment]::GetEnvironmentVariable('Path', 'Machine'), [Environment]::GetEnvironmentVariable('Path', 'User')) -join ';'
}

function Get-MuPDFBusyProcess {
    param([string]$InstallDir)
    $names = @('mutool', 'mupdf', 'mupdf-gl')
    foreach ($n in $names) {
        foreach ($p in @(Get-Process -Name $n -ErrorAction SilentlyContinue)) {
            $path = $null
            try { $path = $p.Path } catch { $path = $null }
            if (Test-MuPDFBusyPath -Path $path -InstallDir $InstallDir) {
                [pscustomobject]@{ Id = $p.Id; Name = $p.ProcessName; Path = $path }
            }
        }
    }
}

function Get-MuPDFIoRetryPolicy { [pscustomobject]@{ IntervalMs = 250; LimitMs = 30000 } }

function Wait-MuPDFIoRetry {
    param([int]$Milliseconds)
    Start-Sleep -Milliseconds $Milliseconds
}

function Test-MuPDFTransientIoError {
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

function Move-MuPDFDirectoryOnce {
    param([string]$Path, [string]$Destination)
    [IO.Directory]::Move($Path, $Destination)
}

function Move-MuPDFDirectory {
    param([string]$Path, [string]$Destination)
    $policy = Get-MuPDFIoRetryPolicy
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $waited = 0
    while ($true) {
        try {
            Move-MuPDFDirectoryOnce -Path $Path -Destination $Destination
            return
        } catch {
            if (-not (Test-MuPDFTransientIoError -Exception $_.Exception)) { throw }
            if (($waited -ge $policy.LimitMs) -or ($watch.ElapsedMilliseconds -ge $policy.LimitMs)) { throw }
            Wait-MuPDFIoRetry -Milliseconds $policy.IntervalMs
            $waited += $policy.IntervalMs
        }
    }
}

function Remove-MuPDFDirectory {
    param([string]$Path)
    $target = if ($Path -match '^[A-Za-z]:\\') { "\\?\$Path" } else { $Path }
    Remove-Item -LiteralPath $target -Recurse -Force -ErrorAction SilentlyContinue
}

function Get-MuPDFState {
    param($Locations, [string]$Target, $Releases, [string]$Architecture)
    $archSupported = Test-MuPDFSupportedArchitecture -Architecture $Architecture
    $exeExists = Test-Path -LiteralPath $Locations.Exe -PathType Leaf
    # if の式は中の @( ) をほどいて返すので、式の外側を @( ) で包んで配列のままにする
    $missing = @(if ($exeExists) { Get-MuPDFMissingFiles -InstallDir $Locations.InstallDir | Where-Object { $_ } } else { Get-MuPDFExpectedFiles })
    $meta = if ($exeExists) { Read-MuPDFMeta -InstallDir $Locations.InstallDir } else { $null }
    $installed = $null
    $hashMatches = $true
    if ($exeExists) {
        if ($null -eq $meta) {
            # メタデータが無ければ SHA-256 検証済みの配置と確認できないので入れ直す
            $installed = Get-MuPDFExeVersion -Exe $Locations.Exe
            $hashMatches = $false
        } else {
            $installed = $meta.Version
            if ($Releases.Contains($Target)) {
                $hashMatches = Test-MuPDFHashMatch -Expected $Releases[$Target] -Actual $meta.ZipSha256
            }
        }
    }
    $pathOk = $true
    $resolved = $null
    $pathKind = 'none'
    if ($Locations.Default) {
        $user = Get-MuPDFUserPathRaw
        $pathOk = ((Get-MuPDFPathEntryCount -Raw $user.Raw -Dir $Locations.InstallDir) -gt 0)
        $resolved = Resolve-MuPDFOnPath -PathValue (Get-MuPDFMachineUserPath) -Exists { param($p) Test-Path -LiteralPath $p -PathType Leaf }
        $pathKind = Get-MuPDFPathKind -Resolved $resolved -InstallDir $Locations.InstallDir
    }
    $busy = @(if ($exeExists) { Get-MuPDFBusyProcess -InstallDir $Locations.InstallDir })
    $plan = Get-MuPDFPlan -ExeExists $exeExists -Installed $installed -Target $Target -MissingFiles $missing -HashMatches $hashMatches
    [pscustomobject]@{
        Architecture  = $Architecture
        ArchSupported = $archSupported
        Default       = $Locations.Default
        ExeExists     = $exeExists
        Installed     = $installed
        HashMatches   = $hashMatches
        MissingFiles  = $missing
        Plan          = $plan
        Direction     = Get-MuPDFDirection -Installed $installed -Target $Target
        PathOk        = $pathOk
        PathResolved  = $resolved
        PathKind      = $pathKind
        Busy          = $busy
        BusyCount     = $busy.Count
    }
}

function Write-MuPDFState {
    param($State, [string]$Target, $Locations)
    foreach ($row in (Format-MuPDFState -State $State -Target $Target -Locations $Locations)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
    foreach ($line in @(Format-MuPDFVerdict -State $State -Problems (Get-MuPDFProblems -State $State))) {
        Write-Host $line -ForegroundColor Yellow
    }
}

function Save-MuPDFPackage {
    param([string]$Url, [string]$Expected, [string]$Version, [string]$InstallDir)
    $parent = Split-Path -Parent $InstallDir
    $leaf = Split-Path -Leaf $InstallDir
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    $zipFile = Join-Path $parent "$leaf.download-$PID.zip"
    $stageDir = Join-Path $parent "$leaf.new-$PID"
    $oldDir = Join-Path $parent "$leaf.old-$PID"
    $swappedOld = $false
    try {
        Write-Host "落とす: $Url"
        try {
            Save-MuPDFDownload -Url $Url -OutFile $zipFile
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと上の URL を確かめて打ち直す'
            return $false
        }
        $actual = Get-MuPDFFileHash -Path $zipFile
        if (-not $actual) {
            Write-Host '落とした zip を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-MuPDFHashMatch -Expected $Expected -Actual $actual)) {
            Write-Host 'SHA-256 が固定した値と合わないので展開しない (何も変えていない)'
            Write-Host "  固定した値 : $Expected"
            Write-Host "  落とした物 : $actual"
            Write-Host '配布 zip が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        try {
            Expand-MuPDFZip -ZipPath $zipFile -DestDir $stageDir -Version $Version
        } catch {
            Write-Host "展開できなかった: $($_.Exception.Message)"
            return $false
        }
        $missing = @(Get-MuPDFMissingFiles -InstallDir $stageDir | Where-Object { $_ })
        if ($missing.Count -gt 0) {
            Write-Host "zip の中身に必要なファイルが足りない ($($missing -join '・'))。何も変えていない"
            return $false
        }
        Write-MuPDFMeta -InstallDir $stageDir -Version $Version -ZipSha256 $Expected

        if (Test-Path -LiteralPath $InstallDir) {
            try {
                Move-MuPDFDirectory -Path $InstallDir -Destination $oldDir
                $swappedOld = $true
            } catch {
                Write-Host "既存の置き場所を退避できなかった: $($_.Exception.Message)"
                Write-Host 'mutool.exe・mupdf.exe が動いていれば、終えてから打ち直す (何も変えていない)'
                return $false
            }
        }
        try {
            Move-MuPDFDirectory -Path $stageDir -Destination $InstallDir
        } catch {
            Write-Host "展開したディレクトリを置けなかった: $($_.Exception.Message)"
            if ($swappedOld -and (Test-Path -LiteralPath $oldDir) -and (-not (Test-Path -LiteralPath $InstallDir))) {
                try { Move-MuPDFDirectory -Path $oldDir -Destination $InstallDir } catch { $null = $_ }
            }
            return $false
        }
        Write-Host "展開した: $InstallDir (版 $Version、SHA-256 検証済み)"
        return $true
    } finally {
        Remove-Item -LiteralPath $zipFile -Force -ErrorAction SilentlyContinue
        Remove-MuPDFDirectory -Path $stageDir
        if ($swappedOld -and (Test-Path -LiteralPath $InstallDir)) {
            Remove-MuPDFDirectory -Path $oldDir
        }
    }
}

function Invoke-InstallMuPDF {
    param([string]$Version, [switch]$Check, [switch]$IfMissing, [string]$InstallDir)
    if (-not $Version) { $Version = Get-MuPDFDefaultVersion }
    $releases = Get-MuPDFReleases
    if (-not $releases.Contains($Version)) {
        Write-Host "版 $Version の SHA-256 が Install-MuPDF.ps1 の表 (Get-MuPDFReleases) に無い。表にある版: $(@($releases.Keys) -join ', ')"
        return 2
    }
    $arch = Get-MuPDFArchitecture -Architecture $env:PROCESSOR_ARCHITECTURE -Architecture6432 $env:PROCESSOR_ARCHITEW6432
    $resolvedDir = if ($InstallDir) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir) } else { '' }
    $locations = Get-MuPDFLocations -InstallDir $resolvedDir -LocalAppData $env:LOCALAPPDATA

    $state = Get-MuPDFState -Locations $locations -Target $Version -Releases $releases -Architecture $arch
    Write-MuPDFState -State $state -Target $Version -Locations $locations
    $problems = Get-MuPDFProblems -State $state
    $code = Get-MuPDFExitCode -State $state -Problems $problems

    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        if ($code -eq 0) { Write-Host '揃っている' }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }
    if ((-not $state.ArchSupported) -or (($state.Plan -ne 'install') -and (@($problems.Sync).Count -eq 0))) {
        Write-Host 'Install-MuPDF で直せるものは無い (上の ※ の行の手順で直す)'
        return 1
    }

    if ((Get-MuPDFApplyBlocker -Plan $state.Plan -BusyCount $state.BusyCount) -eq 'busy') {
        Write-Host 'MuPDF 置き場所のプロセスが動いていて置き換えられない。動いている mutool / mupdf を終えてから打ち直す (このスクリプトは止めない):'
        foreach ($p in @($state.Busy)) {
            Write-Host "  $($p.Id)  $($p.Path)"
        }
        return 1
    }

    if ($state.Plan -ne 'none') {
        $saved = Save-MuPDFPackage -Url (Get-MuPDFDownloadUrl -Version $Version) -Expected $releases[$Version] -Version $Version -InstallDir $locations.InstallDir
        if (-not $saved) { return 1 }
    }
    if ($locations.Default -and (-not $state.PathOk)) {
        try {
            Add-MuPDFUserPath -Dir $locations.InstallDir
        } catch {
            Write-Host "ユーザーの PATH へ追加できなかった: $($_.Exception.Message)"
        }
    }

    Write-Host ''
    $after = Get-MuPDFState -Locations $locations -Target $Version -Releases $releases -Architecture $arch
    Write-MuPDFState -State $after -Target $Version -Locations $locations
    if ((Get-MuPDFExitCode -State $after -Problems (Get-MuPDFProblems -State $after)) -eq 0) {
        Write-Host '揃った'
        return 0
    }
    return 1
}

if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallMuPDF -Version $Version -Check:$Check -IfMissing:$IfMissing -InstallDir $InstallDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
