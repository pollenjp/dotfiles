# Install-OpenTofu.ps1 の副作用の無い関数と、一時ディレクトリへの展開を確かめる (Windows にもネットワークにも触らない)。
#
#   pwsh -NoProfile -NonInteractive -File win/opentofu/Install-OpenTofu.Tests.ps1
#
# ## 確かめること
# - BOM 付き UTF-8 で保存されていること
# - 既定の版が表 (Get-OpenTofuReleases) にあり、SHA-256 が 64 桁小文字 hex であること
# - ダウンロード URL・メタデータ JSON パース・バージョン出力パース・プラン判定・方向判定・PATH 判定・zip エントリ安全性・終了コード・状態表の整形
# - 一時ディレクトリで偽 zip を使って展開・SHA-256 検証・不一致拒否が正しく動くこと

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$scriptPath = Join-Path $PSScriptRoot 'Install-OpenTofu.ps1'

$script:passed = 0
$script:failed = 0

function Assert-Eq {
    param([string]$Name, $Actual, $Expected)
    if ($Actual -ceq $Expected) {
        $script:passed++
    } else {
        Write-Host "FAIL: $Name" -ForegroundColor Red
        Write-Host "  expected: [$Expected]"
        Write-Host "  actual  : [$Actual]"
        $script:failed++
    }
}

# 1. BOM 付き UTF-8
$rawBytes = [IO.File]::ReadAllBytes($scriptPath)
Assert-Eq 'UTF-8 BOM' ($rawBytes.Length -ge 3 -and $rawBytes[0] -eq 0xEF -and $rawBytes[1] -eq 0xBB -and $rawBytes[2] -eq 0xBF) $true

# dot-source で関数だけ読み込む
. $scriptPath

# 2. 表と既定値
$releases = Get-OpenTofuReleases
Assert-Eq 'default version in table' $releases.Contains('1.13.12') $true
Assert-Eq 'sha256 format' ($releases['1.13.12'] -cmatch '^[0-9a-f]{64}$') $true
Assert-Eq 'download url' (Get-OpenTofuDownloadUrl -Version '1.13.12') 'https://github.com/opentofu/opentofu/releases/download/v1.13.12/tofu_1.13.12_windows_amd64.zip'

# 3. Hash・Meta・Version パース
Assert-Eq 'hash match true' (Test-OpenTofuHashMatch -Expected 'abc' -Actual 'abc') $true
Assert-Eq 'hash match false' (Test-OpenTofuHashMatch -Expected 'abc' -Actual 'def') $false
Assert-Eq 'hash match empty' (Test-OpenTofuHashMatch -Expected '' -Actual '') $false

$meta = ConvertFrom-OpenTofuMeta -Text '{"version":"1.13.12","zipSha256":"AABB"}'
Assert-Eq 'meta version' $meta.Version '1.13.12'
Assert-Eq 'meta sha256 lower' $meta.ZipSha256 'aabb'
Assert-Eq 'meta invalid' (ConvertFrom-OpenTofuMeta -Text 'not-json') $null

Assert-Eq 'version parse OpenTofu' (Get-OpenTofuVersionFromOutput -Lines @('OpenTofu v1.13.12', 'on windows_amd64')) '1.13.12'
Assert-Eq 'version parse empty' (Get-OpenTofuVersionFromOutput -Lines @('no version here')) $null

# 4. Plan・Direction・ExitCode・Blocker
Assert-Eq 'plan install' (Get-OpenTofuPlan -ExeExists $false -Installed $null -Target '1.13.12') 'install'
Assert-Eq 'plan none' (Get-OpenTofuPlan -ExeExists $true -Installed '1.13.12' -Target '1.13.12') 'none'
Assert-Eq 'plan change' (Get-OpenTofuPlan -ExeExists $true -Installed '1.13.11' -Target '1.13.12') 'change'
Assert-Eq 'plan repair hash' (Get-OpenTofuPlan -ExeExists $true -Installed '1.13.12' -Target '1.13.12' -HashMatches $false) 'repair'
Assert-Eq 'plan repair missing' (Get-OpenTofuPlan -ExeExists $true -Installed '1.13.12' -Target '1.13.12' -MissingFiles @('tofu.exe')) 'repair'

Assert-Eq 'direction up' (Get-OpenTofuDirection -Installed '1.13.11' -Target '1.13.12') 'up'
Assert-Eq 'direction down' (Get-OpenTofuDirection -Installed '1.13.13' -Target '1.13.12') 'down'
Assert-Eq 'direction same' (Get-OpenTofuDirection -Installed '1.13.12' -Target '1.13.12') 'same'

Assert-Eq 'exit 3 install' (Get-OpenTofuExitCode -State ([pscustomobject]@{ Plan = 'install'; PathOk = $false })) 3
Assert-Eq 'exit 0 ok' (Get-OpenTofuExitCode -State ([pscustomobject]@{ Plan = 'none'; PathOk = $true })) 0
Assert-Eq 'exit 1 path missing' (Get-OpenTofuExitCode -State ([pscustomobject]@{ Plan = 'none'; PathOk = $false })) 1
Assert-Eq 'blocker busy' (Get-OpenTofuApplyBlocker -Plan 'change' -BusyCount 1) 'busy'
Assert-Eq 'blocker none' (Get-OpenTofuApplyBlocker -Plan 'install' -BusyCount 1) $null

# 5. PATH と zip エントリ安全性
Assert-Eq 'path count 0' (Get-OpenTofuPathEntryCount -Raw 'C:\Windows;C:\Tools' -Dir 'C:\Users\u\AppData\Local\Programs\opentofu') 0
Assert-Eq 'path count 1' (Get-OpenTofuPathEntryCount -Raw 'C:\Windows;c:\users\u\appdata\local\programs\opentofu\' -Dir 'C:\Users\u\AppData\Local\Programs\opentofu') 1
Assert-Eq 'path append' (Get-OpenTofuPathValueWithEntry -Raw 'C:\Windows;' -Dir 'C:\Tofu') 'C:\Windows;C:\Tofu'

Assert-Eq 'safe zip name ok' (Test-OpenTofuSafeZipEntryName -Name 'tofu.exe') $true
Assert-Eq 'safe zip name slash' (Test-OpenTofuSafeZipEntryName -Name 'sub/tofu.exe') $false
Assert-Eq 'safe zip name dotdot' (Test-OpenTofuSafeZipEntryName -Name '../tofu.exe') $false

# 6. 一時ディレクトリで偽 zip を使って展開・ハッシュ検証
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("opentofu-test-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
try {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zipSrcDir = Join-Path $tmp 'src'
    New-Item -ItemType Directory -Force -Path $zipSrcDir | Out-Null
    [IO.File]::WriteAllText((Join-Path $zipSrcDir 'tofu.exe'), 'fake-tofu-binary', [Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText((Join-Path $zipSrcDir 'LICENSE'), 'MPL-2.0', [Text.UTF8Encoding]::new($false))
    $zipPath = Join-Path $tmp 'tofu.zip'
    [System.IO.Compression.ZipFile]::CreateFromDirectory($zipSrcDir, $zipPath)
    $zipHash = Get-OpenTofuFileHash -Path $zipPath

    $installDir = Join-Path $tmp 'install'
    # Download を差し替えてローカル zip をコピーする
    function Invoke-OpenTofuDownload {
        param([string]$Url, [string]$OutFile)
        Copy-Item -LiteralPath $zipPath -Destination $OutFile -Force
    }

    # 不一致ハッシュは拒否
    $badOk = Save-OpenTofuPackage -Url 'https://example.invalid/tofu.zip' -Expected ('0' * 64) -Version '1.13.12' -InstallDir $installDir
    Assert-Eq 'reject bad hash' $badOk $false
    Assert-Eq 'no dir created on bad hash' (Test-Path -LiteralPath $installDir) $false

    # 一致ハッシュは展開成功 (tofu.exe のみ展開・LICENSE は不要なので残さない)
    $goodOk = Save-OpenTofuPackage -Url 'https://example.invalid/tofu.zip' -Expected $zipHash -Version '1.13.12' -InstallDir $installDir
    Assert-Eq 'accept good hash' $goodOk $true
    Assert-Eq 'tofu.exe extracted' (Test-Path -LiteralPath (Join-Path $installDir 'tofu.exe') -PathType Leaf) $true
    Assert-Eq 'meta written' (Read-OpenTofuMeta -InstallDir $installDir).Version '1.13.12'
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "Install-OpenTofu.Tests.ps1: passed=$script:passed failed=$script:failed"
if ($script:failed -gt 0) { exit 1 }
exit 0
