<#
.SYNOPSIS
Windows の OpenTofu (opentofu/opentofu の GitHub Release の tofu_<版>_windows_amd64.zip) を、dotfiles が固定した版に揃える。

.DESCRIPTION
dotfiles の win/opentofu/Install-OpenTofu.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-OpenTofu から呼ぶ (win/README.md の「OpenTofu」)。
入れて揃えるのは Windows の runner の手順 opentofu (ホスト別 main.tf があるホストまたは --steps opentofu 指定時)。

固定した版の zip (tofu_<版>_windows_amd64.zip) を GitHub Release から落とし、
SHA-256 が表 (Get-OpenTofuReleases) の値と合うときだけ tofu.exe を
%LOCALAPPDATA%\Programs\opentofu に展開し、そのディレクトリをユーザーの PATH の末尾に追加する。
SHA-256 が合わなければ何も置かずに止まる。UAC は出さない。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。
Windows PowerShell 5.1 と PowerShell 7 の両方で動く書き方にする。

.PARAMETER Version
固定する版。表 (Get-OpenTofuReleases) にある版。公開から 7 日以上経過した安定版のみ採用する。

.PARAMETER Check
今の状態と固定した版・展開ファイル・ユーザー PATH との差を出すだけで、何も変えない。
揃っていれば終了コード 0、差があれば 1、入っていなければ 3、引数の誤りや例外なら 2。

.PARAMETER IfMissing
入っていなければ固定した版を入れ、ユーザー PATH に足す。入っていれば -Check と同じで、何も変えない。

.PARAMETER InstallDir
展開するディレクトリ。既定は %LOCALAPPDATA%\Programs\opentofu。試すときだけ一時ディレクトリへ向ける
(既定でなければ、ユーザーの PATH には触らない)。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing,
    [string]$InstallDir = ''
)

$script:OpenTofuScriptRoot = $PSScriptRoot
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
# 副作用の無い関数 (Install-OpenTofu.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

function Get-OpenTofuDefaultVersion {
    Get-WinPinVersion -Name 'opentofu' -ScriptRoot $script:OpenTofuScriptRoot
}

# 版ごとの windows_amd64.zip の SHA-256 (win/pins.json の tools.opentofu.releases から読む)。
function Get-OpenTofuReleases {
    Get-WinPinReleaseStringMap -Name 'opentofu' -Field 'windows_amd64' -ScriptRoot $script:OpenTofuScriptRoot
}

# zip から展開・配置する必須ファイル
function Get-OpenTofuExpectedFiles {
    @(
        'tofu.exe'
    )
}

# 版の Release の zip URL
function Get-OpenTofuDownloadUrl {
    param([string]$Version)
    "https://github.com/opentofu/opentofu/releases/download/v$Version/tofu_${Version}_windows_amd64.zip"
}

# 落とした物の SHA-256 が固定した値と同じか。どちらかが空なら同じと見ない
function Test-OpenTofuHashMatch {
    param([string]$Expected, [string]$Actual)
    [bool]($Expected -and $Actual -and ($Expected -eq $Actual))
}

# 展開した zip のメタデータ (.dotfiles-version.json) を読む。読めなければ $null
function ConvertFrom-OpenTofuMeta {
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
    $v = if ($null -ne $vProp) { "$($vProp.Value)" } else { '' }
    $s = if ($null -ne $sProp) { "$($sProp.Value)" } else { '' }
    if (-not $v) { return $null }
    [pscustomobject]@{ Version = $v; ZipSha256 = $s.ToLowerInvariant() }
}

# tofu.exe version の出力から X.Y.Z を拾う。無ければ $null
function Get-OpenTofuVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in @($Lines)) {
        if ("$line" -match 'OpenTofu\s+v([0-9]+\.[0-9]+\.[0-9]+)(?![0-9.])') {
            return $Matches[1]
        }
        if ("$line" -match '(?:^|[\s v])([0-9]+\.[0-9]+\.[0-9]+)(?![0-9.])') {
            return $Matches[1]
        }
    }
    $null
}

# 展開先にある必須ファイルのうち足りないものを返す
function Get-OpenTofuMissingFiles {
    param([string]$InstallDir)
    @(Get-OpenTofuExpectedFiles | Where-Object {
            -not (Test-Path -LiteralPath (Join-Path $InstallDir $_) -PathType Leaf)
        })
}

# することを決める: install / repair / change / none
function Get-OpenTofuPlan {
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
function Get-OpenTofuDirection {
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

# PATH の 1 要素を比べるための正規化
function ConvertTo-OpenTofuNormalizedPathEntry {
    param([string]$Entry)
    $t = "$Entry".Trim().Trim('"').TrimEnd('\', '/')
    $t.ToLowerInvariant()
}

# ユーザーの PATH の生の値に $Dir が何個入っているか
function Get-OpenTofuPathEntryCount {
    param([string]$Raw, [string]$Dir)
    $want = ConvertTo-OpenTofuNormalizedPathEntry -Entry $Dir
    if (-not $want) { return 0 }
    $count = 0
    foreach ($part in ($Raw -split ';')) {
        if (-not "$part".Trim()) { continue }
        $expanded = [Environment]::ExpandEnvironmentVariables($part)
        if ((ConvertTo-OpenTofuNormalizedPathEntry -Entry $part) -eq $want -or
            (ConvertTo-OpenTofuNormalizedPathEntry -Entry $expanded) -eq $want) {
            $count++
        }
    }
    $count
}

# ユーザーの PATH の末尾に $Dir を足した文字列 (既にあればそのまま)
function Get-OpenTofuPathValueWithEntry {
    param([string]$Raw, [string]$Dir)
    if ((Get-OpenTofuPathEntryCount -Raw $Raw -Dir $Dir) -gt 0) { return $Raw }
    $trimmed = $Raw.TrimEnd(';')
    if (-not $trimmed) { return $Dir }
    "$trimmed;$Dir"
}

# zip のエントリ名が安全な直下ファイル名か (Path Traversal 防止)
function Test-OpenTofuSafeZipEntryName {
    param([string]$Name)
    if (-not $Name) { return $false }
    if ($Name.Contains('/') -or $Name.Contains('\') -or $Name.Contains('..') -or $Name.Contains(':')) { return $false }
    $true
}

# 動いているプロセスが置き場所の tofu.exe の入れ替えの邪魔になるか
function Test-OpenTofuBusyPath {
    param([string]$Path, [string]$InstallDir)
    if (-not $Path) { return $true }
    $Path.StartsWith($InstallDir.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)
}

# 終了コード。入っていなければ 3、版・ファイル・PATH がすべて揃っていれば 0、ほかは 1
function Get-OpenTofuExitCode {
    param($State)
    if ($State.Plan -eq 'install') { return 3 }
    if (($State.Plan -eq 'none') -and $State.PathOk) { return 0 }
    1
}

# 揃える前に止める理由
function Get-OpenTofuApplyBlocker {
    param([string]$Plan, [int]$BusyCount)
    if (($Plan -in @('change', 'repair')) -and ($BusyCount -gt 0)) { return 'busy' }
    $null
}

# 状態の表の行
function Format-OpenTofuState {
    param($State, [string]$Target, [string]$InstallDir)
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
    elseif ($missing.Count -eq 0) { 'tofu.exe 揃っている' }
    else { "足りない: $($missing -join '・')" }
    $pathText = if ($State.PathSkipped) { '対象外 (一時ディレクトリ)' }
    elseif ($State.PathOk) { 'あり' }
    else { '無し → 追加する' }

    $rows = @(
        @{ Text = "OpenTofu (GitHub の Release、$InstallDir)"; Warn = $false; Indent = $false }
        @{ Text = "入っている版     : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版       : $Target → $planText"; Warn = ($State.Plan -ne 'none'); Indent = $true }
        @{ Text = "展開ファイル     : $filesText"; Warn = (($State.Plan -ne 'install') -and ($missing.Count -gt 0)); Indent = $true }
        @{ Text = "ユーザー PATH    : $pathText"; Warn = ((-not $State.PathSkipped) -and (-not $State.PathOk)); Indent = $true }
    )
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    if (($State.Plan -in @('change', 'repair')) -and ($State.BusyCount -gt 0)) {
        [pscustomobject]@{ Text = "※ tofu.exe プロセスが $($State.BusyCount) 個動いている。入れ替えるには、実行中の OpenTofu を終えてから打ち直す (このスクリプトは止めない)"; Warn = $false }
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (テストでは差し替える)
# ---------------------------------------------------------------------------

function Get-OpenTofuFileHash {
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

function Invoke-OpenTofuDownload {
    param([string]$Url, [string]$OutFile)
    $ProgressPreference = 'SilentlyContinue'
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }
    Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing -TimeoutSec 300 -ErrorAction Stop
}

function Get-OpenTofuExeVersion {
    param([string]$Exe, [int]$TimeoutMs = 10000)
    if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { return $null }
    try {
        $info = New-Object Diagnostics.ProcessStartInfo
        $info.FileName = $Exe
        $info.Arguments = 'version'
        $info.UseShellExecute = $false
        $info.CreateNoWindow = $true
        $info.RedirectStandardOutput = $true
        $info.RedirectStandardError = $true
        $process = [Diagnostics.Process]::Start($info)
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $null = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit($TimeoutMs)) {
            try { $process.Kill() } catch { $null = $_ }
            return $null
        }
        Get-OpenTofuVersionFromOutput -Lines ($stdout.Result -split "`r?`n")
    } catch {
        $null
    }
}

function Get-OpenTofuUserPathRaw {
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

function Set-OpenTofuUserPathRaw {
    param([string]$Value, $Kind)
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $key.SetValue('Path', $Value, $Kind)
    } finally {
        $key.Close()
    }
    [Environment]::SetEnvironmentVariable('DOTFILES_OPENTOFU_PATH_REFRESH', '1', 'User')
    [Environment]::SetEnvironmentVariable('DOTFILES_OPENTOFU_PATH_REFRESH', $null, 'User')
}

function Add-OpenTofuUserPath {
    param([string]$Dir)
    $user = Get-OpenTofuUserPathRaw
    if ((Get-OpenTofuPathEntryCount -Raw $user.Raw -Dir $Dir) -eq 0) {
        Set-OpenTofuUserPathRaw -Value (Get-OpenTofuPathValueWithEntry -Raw $user.Raw -Dir $Dir) -Kind $user.Kind
        Write-Host "ユーザーの PATH に $Dir を足した (新しい端末から tofu と打てる)"
    }
    $env:Path = Get-OpenTofuPathValueWithEntry -Raw $env:Path -Dir $Dir
}

function Get-OpenTofuBusyProcess {
    param([string]$InstallDir)
    @(Get-Process -Name 'tofu' -ErrorAction SilentlyContinue | Where-Object {
            $path = $null
            try { $path = $_.Path } catch { $path = $null }
            Test-OpenTofuBusyPath -Path $path -InstallDir $InstallDir
        })
}

function Expand-OpenTofuZip {
    param([string]$ZipPath, [string]$DestDir)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    New-Item -ItemType Directory -Force -Path $DestDir | Out-Null
    $wanted = @(Get-OpenTofuExpectedFiles)
    $archive = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        foreach ($entry in $archive.Entries) {
            if (-not $entry.Name) { continue }
            if (-not (Test-OpenTofuSafeZipEntryName -Name $entry.FullName)) {
                throw "zip に想定外のパスがある: $($entry.FullName)"
            }
            if ($wanted -contains $entry.FullName) {
                $outPath = Join-Path $DestDir $entry.FullName
                [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $outPath, $true)
            }
        }
    } finally {
        $archive.Dispose()
    }
}

function Write-OpenTofuMeta {
    param([string]$InstallDir, [string]$Version, [string]$ZipSha256)
    $metaPath = Join-Path $InstallDir '.dotfiles-version.json'
    $json = "{`"version`":`"$Version`",`"zipSha256`":`"$($ZipSha256.ToLowerInvariant())`"}`n"
    [IO.File]::WriteAllText($metaPath, $json, [Text.UTF8Encoding]::new($false))
}

function Read-OpenTofuMeta {
    param([string]$InstallDir)
    $metaPath = Join-Path $InstallDir '.dotfiles-version.json'
    if (-not (Test-Path -LiteralPath $metaPath -PathType Leaf)) { return $null }
    try {
        ConvertFrom-OpenTofuMeta -Text ([IO.File]::ReadAllText($metaPath))
    } catch {
        $null
    }
}

function Get-OpenTofuState {
    param([string]$InstallDir, [string]$Target, $Releases, [bool]$ManagePath)
    $exe = Join-Path $InstallDir 'tofu.exe'
    $exeExists = Test-Path -LiteralPath $exe -PathType Leaf
    $missing = if ($exeExists) { @(Get-OpenTofuMissingFiles -InstallDir $InstallDir | Where-Object { $_ }) } else { @(Get-OpenTofuExpectedFiles) }
    $meta = if ($exeExists) { Read-OpenTofuMeta -InstallDir $InstallDir } else { $null }
    $installed = $null
    $hashMatches = $true
    if ($exeExists) {
        if ($null -ne $meta) {
            $installed = $meta.Version
            if ($Releases.Contains($Target)) {
                $hashMatches = Test-OpenTofuHashMatch -Expected $Releases[$Target] -Actual $meta.ZipSha256
            }
        } else {
            $installed = Get-OpenTofuExeVersion -Exe $exe
        }
    }
    $pathOk = $true
    if ($ManagePath) {
        $user = Get-OpenTofuUserPathRaw
        $pathOk = ((Get-OpenTofuPathEntryCount -Raw $user.Raw -Dir $InstallDir) -gt 0)
    }
    $plan = Get-OpenTofuPlan -ExeExists $exeExists -Installed $installed -Target $Target -MissingFiles $missing -HashMatches $hashMatches
    [pscustomobject]@{
        ExeExists    = $exeExists
        Installed    = $installed
        HashMatches  = $hashMatches
        MissingFiles = $missing
        Plan         = $plan
        Direction    = Get-OpenTofuDirection -Installed $installed -Target $Target
        PathOk       = $pathOk
        PathSkipped  = (-not $ManagePath)
        BusyCount    = @(Get-OpenTofuBusyProcess -InstallDir $InstallDir).Count
    }
}

function Write-OpenTofuState {
    param($State, [string]$Target, [string]$InstallDir)
    foreach ($row in (Format-OpenTofuState -State $State -Target $Target -InstallDir $InstallDir)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Save-OpenTofuPackage {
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
            Invoke-OpenTofuDownload -Url $Url -OutFile $zipFile
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと上の URL を確かめて打ち直す'
            return $false
        }
        $actual = Get-OpenTofuFileHash -Path $zipFile
        if (-not $actual) {
            Write-Host '落とした zip を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-OpenTofuHashMatch -Expected $Expected -Actual $actual)) {
            Write-Host 'SHA-256 が固定した値と合わないので展開しない (何も変えていない)'
            Write-Host "  固定した値 : $Expected"
            Write-Host "  落とした物 : $actual"
            Write-Host 'Release の zip が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        try {
            Expand-OpenTofuZip -ZipPath $zipFile -DestDir $stageDir
        } catch {
            Write-Host "展開できなかった: $($_.Exception.Message)"
            return $false
        }
        $missing = @(Get-OpenTofuMissingFiles -InstallDir $stageDir | Where-Object { $_ })
        if ($missing.Count -gt 0) {
            Write-Host "zip の中身に必要なファイルが足りない ($($missing -join '・'))。何も変えていない"
            return $false
        }
        Write-OpenTofuMeta -InstallDir $stageDir -Version $Version -ZipSha256 $Expected

        if (Test-Path -LiteralPath $InstallDir) {
            try {
                [IO.Directory]::Move($InstallDir, $oldDir)
                $swappedOld = $true
            } catch {
                Write-Host "既存の置き場所を退避できなかった: $($_.Exception.Message)"
                Write-Host 'tofu.exe が動いていれば、終えてから打ち直す (何も変えていない)'
                return $false
            }
        }
        try {
            [IO.Directory]::Move($stageDir, $InstallDir)
        } catch {
            Write-Host "展開したディレクトリを置けなかった: $($_.Exception.Message)"
            if ($swappedOld -and (Test-Path -LiteralPath $oldDir) -and (-not (Test-Path -LiteralPath $InstallDir))) {
                try { [IO.Directory]::Move($oldDir, $InstallDir) } catch { $null = $_ }
            }
            return $false
        }
        Write-Host "展開した: $InstallDir (tofu.exe)"
        return $true
    } finally {
        Remove-Item -LiteralPath $zipFile -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $stageDir -Recurse -Force -ErrorAction SilentlyContinue
        if ($swappedOld -and (Test-Path -LiteralPath $InstallDir)) {
            Remove-Item -LiteralPath $oldDir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

function Invoke-InstallOpenTofu {
    param([string]$Version, [switch]$Check, [switch]$IfMissing, [string]$InstallDir)
    if (-not $Version) { $Version = Get-OpenTofuDefaultVersion }
    $releases = Get-OpenTofuReleases
    if (-not $releases.Contains($Version)) {
        Write-Host "版 $Version の SHA-256 が Install-OpenTofu.ps1 の表 (Get-OpenTofuReleases) に無い。表にある版: $(@($releases.Keys) -join ', ')"
        return 2
    }
    $managePath = (-not $InstallDir)
    if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\opentofu' }
    $InstallDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir)

    $state = Get-OpenTofuState -InstallDir $InstallDir -Target $Version -Releases $releases -ManagePath $managePath
    Write-OpenTofuState -State $state -Target $Version -InstallDir $InstallDir
    $code = Get-OpenTofuExitCode -State $state

    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        switch ($code) {
            0 { Write-Host '揃っている' }
            3 { Write-Host '⚠️ OpenTofu が入っていない → Install-OpenTofu で入れる ⚠️' -ForegroundColor Yellow }
            default { Write-Host '⚠️ 固定した版と揃っていない → Install-OpenTofu で揃える ⚠️' -ForegroundColor Yellow }
        }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }

    if ((Get-OpenTofuApplyBlocker -Plan $state.Plan -BusyCount $state.BusyCount) -eq 'busy') {
        Write-Host 'tofu.exe プロセスが動いていて置き換えられない。実行中の OpenTofu を終えてから打ち直す (このスクリプトは止めない):'
        foreach ($p in @(Get-OpenTofuBusyProcess -InstallDir $InstallDir)) {
            Write-Host "  $($p.Id)  $($p.Path)"
        }
        return 1
    }

    if ($state.Plan -ne 'none') {
        $saved = Save-OpenTofuPackage -Url (Get-OpenTofuDownloadUrl -Version $Version) -Expected $releases[$Version] -Version $Version -InstallDir $InstallDir
        if (-not $saved) { return 1 }
    }
    if ($managePath -and (-not $state.PathOk)) {
        try {
            Add-OpenTofuUserPath -Dir $InstallDir
        } catch {
            Write-Host "ユーザーの PATH へ追加できなかった: $($_.Exception.Message)"
        }
    }

    Write-Host ''
    $after = Get-OpenTofuState -InstallDir $InstallDir -Target $Version -Releases $releases -ManagePath $managePath
    Write-OpenTofuState -State $after -Target $Version -InstallDir $InstallDir
    if ((Get-OpenTofuExitCode -State $after) -eq 0) {
        Write-Host '揃った'
        return 0
    }
    return 1
}

if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallOpenTofu -Version $Version -Check:$Check -IfMissing:$IfMissing -InstallDir $InstallDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
