<#
.SYNOPSIS
Windows の Cua Driver (trycua/cua の GitHub の Release の cua-driver-rs-v<版>) を、dotfiles が固定した版に揃える。

.DESCRIPTION
dotfiles の win/cua-driver/Install-CuaDriver.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-CuaDriver から呼ぶ (win/README.md の「Cua Driver」)。
入れて揃えるのは Windows の runner の手順 cua-driver (ホストの値の [tools] windowsCuaDriver が on のマシンだけ。
既定はグループ all のみ on、almost・minimum では off)。

固定した版の binary zip (cua-driver-rs-<版>-windows-x86_64-binary.zip) を GitHub の Release から落とし、
SHA-256 が表 (Get-CuaDriverReleases) の値と合うときだけ 6 ファイル (cua-driver.exe・cua-driver-uia.exe・
cua-cursor-theme.exe・cua_driver_sdk.dll・cua_driver_node_runtime.node・cua_driver_abi.h) を
%LOCALAPPDATA%\Programs\cua-driver に展開し、そのディレクトリをユーザーの PATH の末尾に追加する。
SHA-256 が合わなければ何も置かずに止まる。

UAC・常駐タスク (autostart enable)・AGPL 拡張 (cua-perception) は一切導入しない。
cua-driver.exe 等が動いている間は置き換えられないので、入れ替え・修復が要るときに動いていれば、
何も変えずに止まって知らせる (止めはしない)。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。
Windows PowerShell 5.1 と PowerShell 7 の両方で動く書き方にする。

.PARAMETER Version
固定する版。表 (Get-CuaDriverReleases) にある版。版を上げるときは、表に行を足してここの既定値を変える。

.PARAMETER Check
今の状態と固定した版・展開ファイル・ユーザー PATH との差を出すだけで、何も変えない。
揃っていれば終了コード 0、差があれば 1、入っていなければ 3、引数の誤りや例外なら 2。

.PARAMETER IfMissing
入っていなければ固定した版を入れ、ユーザー PATH に足す。入っていれば -Check と同じで、何も変えない。

.PARAMETER InstallDir
展開するディレクトリ。既定は %LOCALAPPDATA%\Programs\cua-driver。試すときだけ一時ディレクトリへ向ける
(既定でなければ、ユーザーの PATH には触らない)。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing,
    [string]$InstallDir = ''
)

$script:CuaDriverScriptRoot = $PSScriptRoot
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
# 副作用の無い関数 (Install-CuaDriver.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

function Get-CuaDriverDefaultVersion {
    Get-WinPinVersion -Name 'cua-driver' -ScriptRoot $script:CuaDriverScriptRoot
}

# 版ごとの binary zip の SHA-256 (win/pins.json の tools.cua-driver.releases から読む)。
function Get-CuaDriverReleases {
    Get-WinPinReleaseStringMap -Name 'cua-driver' -Field 'zip' -ScriptRoot $script:CuaDriverScriptRoot
}

# zip 直下に展開される必須 6 ファイル
function Get-CuaDriverExpectedFiles {
    @(
        'cua-driver.exe'
        'cua-driver-uia.exe'
        'cua-cursor-theme.exe'
        'cua_driver_sdk.dll'
        'cua_driver_node_runtime.node'
        'cua_driver_abi.h'
    )
}

# 版の Release の zip URL
function Get-CuaDriverDownloadUrl {
    param([string]$Version)
    "https://github.com/trycua/cua/releases/download/cua-driver-rs-v$Version/cua-driver-rs-$Version-windows-x86_64-binary.zip"
}

# 落とした物の SHA-256 が固定した値と同じか。どちらかが空なら同じと見ない
function Test-CuaDriverHashMatch {
    param([string]$Expected, [string]$Actual)
    [bool]($Expected -and $Actual -and ($Expected -eq $Actual))
}

# 展開した zip のメタデータ (.dotfiles-version.json) を読む。読めなければ $null
function ConvertFrom-CuaDriverMeta {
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

# cua-driver.exe --version の出力から X.Y.Z を拾う。無ければ $null
function Get-CuaDriverVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in @($Lines)) {
        if ("$line" -match '(?:^|[\s v])([0-9]+\.[0-9]+\.[0-9]+)(?![0-9.])') {
            return $Matches[1]
        }
    }
    $null
}

# 展開先にある 6 ファイルのうち足りないものを返す
function Get-CuaDriverMissingFiles {
    param([string]$InstallDir)
    @(Get-CuaDriverExpectedFiles | Where-Object {
            -not (Test-Path -LiteralPath (Join-Path $InstallDir $_) -PathType Leaf)
        })
}

# することを決める: install (cua-driver.exe が無い) / repair (ファイル欠損・版が読めない・SHA-256 不一致) / change (版が違う) / none
function Get-CuaDriverPlan {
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
function Get-CuaDriverDirection {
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
function ConvertTo-CuaDriverNormalizedPathEntry {
    param([string]$Entry)
    $t = "$Entry".Trim().Trim('"').TrimEnd('\', '/')
    $t.ToLowerInvariant()
}

# ユーザーの PATH の生の値に $Dir が何個入っているか (%VAR% は展開せずに展開済みと生の両方で比べる)
function Get-CuaDriverPathEntryCount {
    param([string]$Raw, [string]$Dir)
    $want = ConvertTo-CuaDriverNormalizedPathEntry -Entry $Dir
    if (-not $want) { return 0 }
    $count = 0
    foreach ($part in ($Raw -split ';')) {
        if (-not "$part".Trim()) { continue }
        $expanded = [Environment]::ExpandEnvironmentVariables($part)
        if ((ConvertTo-CuaDriverNormalizedPathEntry -Entry $part) -eq $want -or
            (ConvertTo-CuaDriverNormalizedPathEntry -Entry $expanded) -eq $want) {
            $count++
        }
    }
    $count
}

# ユーザーの PATH の末尾に $Dir を足した文字列 (既にあればそのまま)
function Get-CuaDriverPathValueWithEntry {
    param([string]$Raw, [string]$Dir)
    if ((Get-CuaDriverPathEntryCount -Raw $Raw -Dir $Dir) -gt 0) { return $Raw }
    $trimmed = $Raw.TrimEnd(';')
    if (-not $trimmed) { return $Dir }
    "$trimmed;$Dir"
}

# zip のエントリ名が安全な直下ファイル名か (Path Traversal 防止)
function Test-CuaDriverSafeZipEntryName {
    param([string]$Name)
    if (-not $Name) { return $false }
    if ($Name.Contains('/') -or $Name.Contains('\') -or $Name.Contains('..') -or $Name.Contains(':')) { return $false }
    $true
}

# 動いているプロセスが置き場所の exe の入れ替えの邪魔になるか。パスが読めないときは念のため邪魔と見る
function Test-CuaDriverBusyPath {
    param([string]$Path, [string]$InstallDir)
    if (-not $Path) { return $true }
    $Path.StartsWith($InstallDir.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)
}

# 終了コード。入っていなければ 3、版・ファイル・PATH がすべて揃っていれば 0、ほかは 1
function Get-CuaDriverExitCode {
    param($State)
    if ($State.Plan -eq 'install') { return 3 }
    if (($State.Plan -eq 'none') -and $State.PathOk) { return 0 }
    1
}

# 揃える前に止める理由。入れ替え・修復が要るのに動いているプロセスがあれば 'busy'
function Get-CuaDriverApplyBlocker {
    param([string]$Plan, [int]$BusyCount)
    if (($Plan -in @('change', 'repair')) -and ($BusyCount -gt 0)) { return 'busy' }
    $null
}

# 状態の表の行
function Format-CuaDriverState {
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
    elseif ($missing.Count -eq 0) { '6 ファイル揃っている' }
    else { "足りない: $($missing -join '・')" }
    $pathText = if ($State.PathSkipped) { '対象外 (一時ディレクトリ)' }
    elseif ($State.PathOk) { 'あり' }
    else { '無し → 追加する' }

    $rows = @(
        @{ Text = "Cua Driver (GitHub の Release、$InstallDir)"; Warn = $false; Indent = $false }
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
        [pscustomobject]@{ Text = "※ cua-driver 関連プロセスが $($State.BusyCount) 個動いている。入れ替えるには、使用中のエージェントやセッションを終えてから打ち直す (このスクリプトは止めない)"; Warn = $false }
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (テストでは差し替える)
# ---------------------------------------------------------------------------

function Get-CuaDriverFileHash {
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

function Invoke-CuaDriverDownload {
    param([string]$Url, [string]$OutFile)
    $ProgressPreference = 'SilentlyContinue'
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }
    Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing -TimeoutSec 300 -ErrorAction Stop
}

function Get-CuaDriverExeVersion {
    param([string]$Exe, [int]$TimeoutMs = 10000)
    if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { return $null }
    try {
        $info = New-Object Diagnostics.ProcessStartInfo
        $info.FileName = $Exe
        $info.Arguments = '--version'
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
        Get-CuaDriverVersionFromOutput -Lines ($stdout.Result -split "`r?`n")
    } catch {
        $null
    }
}

function Get-CuaDriverUserPathRaw {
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

function Set-CuaDriverUserPathRaw {
    param([string]$Value, $Kind)
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $key.SetValue('Path', $Value, $Kind)
    } finally {
        $key.Close()
    }
    [Environment]::SetEnvironmentVariable('DOTFILES_CUADRIVER_PATH_REFRESH', '1', 'User')
    [Environment]::SetEnvironmentVariable('DOTFILES_CUADRIVER_PATH_REFRESH', $null, 'User')
}

function Add-CuaDriverUserPath {
    param([string]$Dir)
    $user = Get-CuaDriverUserPathRaw
    if ((Get-CuaDriverPathEntryCount -Raw $user.Raw -Dir $Dir) -eq 0) {
        Set-CuaDriverUserPathRaw -Value (Get-CuaDriverPathValueWithEntry -Raw $user.Raw -Dir $Dir) -Kind $user.Kind
        Write-Host "ユーザーの PATH に $Dir を足した (新しい端末から cua-driver と打てる)"
    }
    $env:Path = Get-CuaDriverPathValueWithEntry -Raw $env:Path -Dir $Dir
}

function Get-CuaDriverBusyProcess {
    param([string]$InstallDir)
    $names = @('cua-driver', 'cua-driver-uia', 'cua-cursor-theme')
    $busy = @()
    foreach ($n in $names) {
        $busy += @(Get-Process -Name $n -ErrorAction SilentlyContinue | Where-Object {
                $path = $null
                try { $path = $_.Path } catch { $path = $null }
                Test-CuaDriverBusyPath -Path $path -InstallDir $InstallDir
            })
    }
    $busy
}

function Expand-CuaDriverZip {
    param([string]$ZipPath, [string]$DestDir)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    New-Item -ItemType Directory -Force -Path $DestDir | Out-Null
    $archive = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        foreach ($entry in $archive.Entries) {
            if (-not $entry.Name) { continue }
            if (-not (Test-CuaDriverSafeZipEntryName -Name $entry.FullName)) {
                throw "zip に想定外のパスがある: $($entry.FullName)"
            }
            $outPath = Join-Path $DestDir $entry.FullName
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $outPath, $true)
        }
    } finally {
        $archive.Dispose()
    }
}

function Write-CuaDriverMeta {
    param([string]$InstallDir, [string]$Version, [string]$ZipSha256)
    $metaPath = Join-Path $InstallDir '.dotfiles-version.json'
    $json = "{`"version`":`"$Version`",`"zipSha256`":`"$($ZipSha256.ToLowerInvariant())`"}`n"
    [IO.File]::WriteAllText($metaPath, $json, [Text.UTF8Encoding]::new($false))
}

function Read-CuaDriverMeta {
    param([string]$InstallDir)
    $metaPath = Join-Path $InstallDir '.dotfiles-version.json'
    if (-not (Test-Path -LiteralPath $metaPath -PathType Leaf)) { return $null }
    try {
        ConvertFrom-CuaDriverMeta -Text ([IO.File]::ReadAllText($metaPath))
    } catch {
        $null
    }
}

function Get-CuaDriverState {
    param([string]$InstallDir, [string]$Target, $Releases, [bool]$ManagePath)
    $exe = Join-Path $InstallDir 'cua-driver.exe'
    $exeExists = Test-Path -LiteralPath $exe -PathType Leaf
    $missing = if ($exeExists) { @(Get-CuaDriverMissingFiles -InstallDir $InstallDir | Where-Object { $_ }) } else { @(Get-CuaDriverExpectedFiles) }
    $meta = if ($exeExists) { Read-CuaDriverMeta -InstallDir $InstallDir } else { $null }
    $installed = $null
    $hashMatches = $true
    if ($exeExists) {
        if ($null -ne $meta) {
            $installed = $meta.Version
            if ($Releases.Contains($Target)) {
                $hashMatches = Test-CuaDriverHashMatch -Expected $Releases[$Target] -Actual $meta.ZipSha256
            }
        } else {
            $installed = Get-CuaDriverExeVersion -Exe $exe
        }
    }
    $pathOk = $true
    if ($ManagePath) {
        $user = Get-CuaDriverUserPathRaw
        $pathOk = ((Get-CuaDriverPathEntryCount -Raw $user.Raw -Dir $InstallDir) -gt 0)
    }
    $plan = Get-CuaDriverPlan -ExeExists $exeExists -Installed $installed -Target $Target -MissingFiles $missing -HashMatches $hashMatches
    [pscustomobject]@{
        ExeExists    = $exeExists
        Installed    = $installed
        HashMatches  = $hashMatches
        MissingFiles = $missing
        Plan         = $plan
        Direction    = Get-CuaDriverDirection -Installed $installed -Target $Target
        PathOk       = $pathOk
        PathSkipped  = (-not $ManagePath)
        BusyCount    = @(Get-CuaDriverBusyProcess -InstallDir $InstallDir).Count
    }
}

function Write-CuaDriverState {
    param($State, [string]$Target, [string]$InstallDir)
    foreach ($row in (Format-CuaDriverState -State $State -Target $Target -InstallDir $InstallDir)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Save-CuaDriverPackage {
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
            Invoke-CuaDriverDownload -Url $Url -OutFile $zipFile
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと上の URL を確かめて打ち直す'
            return $false
        }
        $actual = Get-CuaDriverFileHash -Path $zipFile
        if (-not $actual) {
            Write-Host '落とした zip を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-CuaDriverHashMatch -Expected $Expected -Actual $actual)) {
            Write-Host 'SHA-256 が固定した値と合わないので展開しない (何も変えていない)'
            Write-Host "  固定した値 : $Expected"
            Write-Host "  落とした物 : $actual"
            Write-Host 'Release の zip が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        try {
            Expand-CuaDriverZip -ZipPath $zipFile -DestDir $stageDir
        } catch {
            Write-Host "展開できなかった: $($_.Exception.Message)"
            return $false
        }
        $missing = @(Get-CuaDriverMissingFiles -InstallDir $stageDir | Where-Object { $_ })
        if ($missing.Count -gt 0) {
            Write-Host "zip の中身に必要なファイルが足りない ($($missing -join '・'))。何も変えていない"
            return $false
        }
        Write-CuaDriverMeta -InstallDir $stageDir -Version $Version -ZipSha256 $Expected

        if (Test-Path -LiteralPath $InstallDir) {
            try {
                [IO.Directory]::Move($InstallDir, $oldDir)
                $swappedOld = $true
            } catch {
                Write-Host "既存の置き場所を退避できなかった: $($_.Exception.Message)"
                Write-Host 'cua-driver.exe が動いていれば、終えてから打ち直す (何も変えていない)'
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
        Write-Host "展開した: $InstallDir (6 ファイル)"
        return $true
    } finally {
        Remove-Item -LiteralPath $zipFile -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $stageDir -Recurse -Force -ErrorAction SilentlyContinue
        if ($swappedOld -and (Test-Path -LiteralPath $InstallDir)) {
            Remove-Item -LiteralPath $oldDir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

function Invoke-InstallCuaDriver {
    param([string]$Version, [switch]$Check, [switch]$IfMissing, [string]$InstallDir)
    if (-not $Version) { $Version = Get-CuaDriverDefaultVersion }
    $releases = Get-CuaDriverReleases
    if (-not $releases.Contains($Version)) {
        Write-Host "版 $Version の SHA-256 が Install-CuaDriver.ps1 の表 (Get-CuaDriverReleases) に無い。表にある版: $(@($releases.Keys) -join ', ')"
        return 2
    }
    $managePath = (-not $InstallDir)
    if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\cua-driver' }
    $InstallDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir)

    $state = Get-CuaDriverState -InstallDir $InstallDir -Target $Version -Releases $releases -ManagePath $managePath
    Write-CuaDriverState -State $state -Target $Version -InstallDir $InstallDir
    $code = Get-CuaDriverExitCode -State $state

    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        switch ($code) {
            0 { Write-Host '揃っている' }
            3 { Write-Host '⚠️ Cua Driver が入っていない → Install-CuaDriver で入れる ⚠️' -ForegroundColor Yellow }
            default { Write-Host '⚠️ 固定した版と揃っていない → Install-CuaDriver で揃える ⚠️' -ForegroundColor Yellow }
        }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }

    if ((Get-CuaDriverApplyBlocker -Plan $state.Plan -BusyCount $state.BusyCount) -eq 'busy') {
        Write-Host 'cua-driver.exe 関連プロセスが動いていて置き換えられない。使用中のセッションを終えてから打ち直す (このスクリプトは止めない):'
        foreach ($p in @(Get-CuaDriverBusyProcess -InstallDir $InstallDir)) {
            Write-Host "  $($p.Id)  $($p.Path)"
        }
        return 1
    }

    if ($state.Plan -ne 'none') {
        $saved = Save-CuaDriverPackage -Url (Get-CuaDriverDownloadUrl -Version $Version) -Expected $releases[$Version] -Version $Version -InstallDir $InstallDir
        if (-not $saved) { return 1 }
    }
    if ($managePath -and (-not $state.PathOk)) {
        try {
            Add-CuaDriverUserPath -Dir $InstallDir
        } catch {
            Write-Host "ユーザーの PATH へ追加できなかった: $($_.Exception.Message)"
        }
    }

    Write-Host ''
    $after = Get-CuaDriverState -InstallDir $InstallDir -Target $Version -Releases $releases -ManagePath $managePath
    Write-CuaDriverState -State $after -Target $Version -InstallDir $InstallDir
    if ((Get-CuaDriverExitCode -State $after) -eq 0) {
        Write-Host '揃った'
        return 0
    }
    return 1
}

if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallCuaDriver -Version $Version -Check:$Check -IfMissing:$IfMissing -InstallDir $InstallDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
