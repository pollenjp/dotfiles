# win/cua-driver/Install-CuaDriver.ps1 のテスト。Pester は使わない (win/ のほかの *.Tests.ps1 と同じ作り)。
# 副作用の無い関数と、ダウンロード・zip 展開・プロセス・PATH を偽物に差し替えた流れを確かめる。
#
# Linux の pwsh から流す:
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/cua-driver/Install-CuaDriver.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$ScriptPath = Join-Path $PSScriptRoot 'Install-CuaDriver.ps1'
. $ScriptPath

$script:Failures = 0

function Test-Case {
    param([string]$Name, $Expected, [scriptblock]$Actual)
    try {
        $got = & $Actual
    } catch {
        $got = "ERROR: $($_.Exception.Message)"
    }
    $e = @($Expected | ForEach-Object { "$_" }) -join ' '
    $a = @($got | ForEach-Object { "$_" }) -join ' '
    if ($e -ceq $a) {
        Write-Host "ok   $Name"
    } else {
        Write-Host "FAIL $Name"
        Write-Host "     expected: [$e]"
        Write-Host "     actual:   [$a]"
        $script:Failures++
    }
}

$V = '0.73.7'
$Older = '0.73.0'
$Newer = '0.74.0'
$Dir = 'C:\Users\u\AppData\Local\Programs\cua-driver'
$ShaV = '6c631eabe1504c613d16567a2df245c441a7f37f11ca7818416e5085f9b2d8c3'

# ---------------------------------------------------------------------------
# 表・URL・必須ファイル
# ---------------------------------------------------------------------------

Test-Case '0.73.7 は公式 SHA256SUMS と同じ値' $ShaV { (Get-CuaDriverReleases)['0.73.7'] }
Test-Case '表の値はどれも 64 桁の小文字 16 進' 0 { @((Get-CuaDriverReleases).Values | Where-Object { "$_" -cnotmatch '^[0-9a-f]{64}$' }).Count }
Test-Case '表の版はどれも X.Y.Z' 0 { @((Get-CuaDriverReleases).Keys | Where-Object { "$_" -notmatch '^\d+\.\d+\.\d+$' }).Count }
Test-Case '-Version の既定値は表にある' 'True' {
    $ast = [Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$null, [ref]$null)
    $param = $ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq 'Version' }
    (Get-CuaDriverReleases).Contains($param.DefaultValue.Value)
}
Test-Case '落とす先 URL は cua-driver-rs-v<版> の windows-x86_64-binary.zip' "https://github.com/trycua/cua/releases/download/cua-driver-rs-v$V/cua-driver-rs-$V-windows-x86_64-binary.zip" {
    Get-CuaDriverDownloadUrl -Version $V
}
Test-Case '必須ファイルは 6 件' 6 { (Get-CuaDriverExpectedFiles).Count }

# ---------------------------------------------------------------------------
# ハッシュ・メタ・版・plan
# ---------------------------------------------------------------------------

Test-Case 'ハッシュ一致は True' 'True' { Test-CuaDriverHashMatch -Expected $ShaV -Actual $ShaV }
Test-Case 'ハッシュ大文字小文字違いも True' 'True' { Test-CuaDriverHashMatch -Expected $ShaV -Actual $ShaV.ToUpperInvariant() }
Test-Case 'ハッシュ不一致は False' 'False' { Test-CuaDriverHashMatch -Expected $ShaV -Actual ('0' * 64) }
Test-Case '空ハッシュは False' 'False' { Test-CuaDriverHashMatch -Expected '' -Actual '' }

Test-Case 'メタ JSON を読める' "$V $ShaV" {
    $m = ConvertFrom-CuaDriverMeta -Text "{`"version`":`"$V`",`"zipSha256`":`"$($ShaV.ToUpperInvariant())`"}"
    "$($m.Version) $($m.ZipSha256)"
}
Test-Case '壊れたメタ JSON は空' '' { ConvertFrom-CuaDriverMeta -Text '{bad' }

Test-Case 'cua-driver --version から版を拾える' $V { Get-CuaDriverVersionFromOutput -Lines @("cua-driver $V") }
Test-Case 'v 付きでも拾える' $V { Get-CuaDriverVersionFromOutput -Lines @("cua-driver-rs v$V") }
Test-Case '版の無い出力は空' '' { Get-CuaDriverVersionFromOutput -Lines @('unknown') }

Test-Case '未導入なら install' 'install' { Get-CuaDriverPlan -ExeExists $false -Installed $null -Target $V -MissingFiles @('cua-driver.exe') }
Test-Case '揃っていれば none' 'none' { Get-CuaDriverPlan -ExeExists $true -Installed $V -Target $V -MissingFiles @() -HashMatches $true }
Test-Case '版が違えば change' 'change' { Get-CuaDriverPlan -ExeExists $true -Installed $Older -Target $V -MissingFiles @() -HashMatches $true }
Test-Case 'ファイル欠損なら repair' 'repair' { Get-CuaDriverPlan -ExeExists $true -Installed $V -Target $V -MissingFiles @('cua_driver_sdk.dll') -HashMatches $true }
Test-Case 'SHA-256 不一致なら repair' 'repair' { Get-CuaDriverPlan -ExeExists $true -Installed $V -Target $V -MissingFiles @() -HashMatches $false }
Test-Case '版不明なら repair' 'repair' { Get-CuaDriverPlan -ExeExists $true -Installed $null -Target $V -MissingFiles @() -HashMatches $true }

Test-Case '向き up' 'up' { Get-CuaDriverDirection -Installed $Older -Target $V }
Test-Case '向き down' 'down' { Get-CuaDriverDirection -Installed $Newer -Target $V }
Test-Case '向き same' 'same' { Get-CuaDriverDirection -Installed $V -Target $V }
Test-Case '向き unknown' 'unknown' { Get-CuaDriverDirection -Installed '' -Target $V }

# ---------------------------------------------------------------------------
# PATH・zip エントリ・プロセス・終了コード
# ---------------------------------------------------------------------------

Test-Case 'PATH に無ければ 0' 0 { Get-CuaDriverPathEntryCount -Raw 'C:\Windows;C:\Tools' -Dir $Dir }
Test-Case 'PATH に末尾 \ 付き大文字違いがあれば 1' 1 { Get-CuaDriverPathEntryCount -Raw "C:\Windows;$($Dir.ToUpperInvariant())\" -Dir $Dir }
Test-Case 'PATH に無ければ末尾に足す' "C:\Tools;$Dir" { Get-CuaDriverPathValueWithEntry -Raw 'C:\Tools;' -Dir $Dir }
Test-Case 'PATH に既にあれば二重に足さない' "C:\Tools;$Dir" { Get-CuaDriverPathValueWithEntry -Raw "C:\Tools;$Dir" -Dir $Dir }

Test-Case '安全な直下 zip エントリは True' 'True' { Test-CuaDriverSafeZipEntryName -Name 'cua-driver.exe' }
Test-Case 'Path Traversal (..) は False' 'False' { Test-CuaDriverSafeZipEntryName -Name '..\evil.exe' }
Test-Case 'サブディレクトリ付きエントリは False' 'False' { Test-CuaDriverSafeZipEntryName -Name 'sub/cua-driver.exe' }

Test-Case '置き場所のプロセスは busy' 'True' { Test-CuaDriverBusyPath -Path "$Dir\cua-driver.exe" -InstallDir $Dir }
Test-Case '別ディレクトリのプロセスは busy でない' 'False' { Test-CuaDriverBusyPath -Path 'C:\Other\cua-driver.exe' -InstallDir $Dir }
Test-Case 'パス不明は安全側で busy' 'True' { Test-CuaDriverBusyPath -Path $null -InstallDir $Dir }

function New-State {
    param([hashtable]$Change = @{})
    $s = [ordered]@{
        ExeExists = $true; Installed = $V; HashMatches = $true; MissingFiles = @()
        Plan = 'none'; Direction = 'same'; PathOk = $true; PathSkipped = $false; BusyCount = 0
    }
    foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
    [pscustomobject]$s
}

Test-Case '揃っていれば 0' 0 { Get-CuaDriverExitCode -State (New-State) }
Test-Case '未導入は 3' 3 { Get-CuaDriverExitCode -State (New-State @{ ExeExists = $false; Plan = 'install' }) }
Test-Case '版違いは 1' 1 { Get-CuaDriverExitCode -State (New-State @{ Plan = 'change'; Installed = $Older }) }
Test-Case 'PATH 欠けは 1' 1 { Get-CuaDriverExitCode -State (New-State @{ PathOk = $false }) }
Test-Case 'change で busy > 0 なら busy' 'busy' { Get-CuaDriverApplyBlocker -Plan 'change' -BusyCount 1 }
Test-Case 'repair で busy > 0 なら busy' 'busy' { Get-CuaDriverApplyBlocker -Plan 'repair' -BusyCount 1 }
Test-Case 'install なら busy を返さない' '' { Get-CuaDriverApplyBlocker -Plan 'install' -BusyCount 1 }

# ---------------------------------------------------------------------------
# 一時ディレクトリでの実ファイル展開フロー (ダウンロードとプロセスは偽物)
# ---------------------------------------------------------------------------

$tmpRoot = Join-Path ([IO.Path]::GetTempPath()) "cua-driver-test-$([Guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Force -Path $tmpRoot | Out-Null
try {
    $targetDir = Join-Path $tmpRoot 'cua-driver'
    $srcDir = Join-Path $tmpRoot 'zip-src'
    New-Item -ItemType Directory -Force -Path $srcDir | Out-Null
    foreach ($f in (Get-CuaDriverExpectedFiles)) {
        [IO.File]::WriteAllText((Join-Path $srcDir $f), "dummy-$f")
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $fakeZip = Join-Path $tmpRoot 'fake.zip'
    [System.IO.Compression.ZipFile]::CreateFromDirectory($srcDir, $fakeZip)
    $fakeSha = Get-CuaDriverFileHash -Path $fakeZip

    function Get-CuaDriverReleases { [ordered]@{ '0.73.7' = $fakeSha } }
    function Get-CuaDriverBusyProcess { param([string]$InstallDir) @() }
    function Invoke-CuaDriverDownload {
        param([string]$Url, [string]$OutFile)
        Copy-Item -LiteralPath $fakeZip -Destination $OutFile -Force
    }

    Test-Case '未導入時の -Check は 3' 3 {
        Invoke-InstallCuaDriver -Version $V -Check -InstallDir $targetDir
    }
    Test-Case '展開導入は 0 で 6 ファイルが揃う' '0 0' {
        $rc = Invoke-InstallCuaDriver -Version $V -InstallDir $targetDir
        $miss = @(Get-CuaDriverMissingFiles -InstallDir $targetDir).Count
        "$rc $miss"
    }
    Test-Case '導入後の -Check は 0' 0 {
        Invoke-InstallCuaDriver -Version $V -Check -InstallDir $targetDir
    }
    Test-Case '表に無い版は 2' 2 {
        Invoke-InstallCuaDriver -Version '9.9.9' -Check -InstallDir $targetDir
    }

    # busy 時に上書きせず 1 で止まる
    Remove-Item -LiteralPath (Join-Path $targetDir 'cua_driver_sdk.dll') -Force
    function Get-CuaDriverBusyProcess { param([string]$InstallDir) @([pscustomobject]@{ Id = 1234; Path = (Join-Path $InstallDir 'cua-driver.exe') }) }
    Test-Case '起動中プロセスがあれば修復せず 1 で止まり欠損ファイルも作らない' '1 False' {
        $rc = Invoke-InstallCuaDriver -Version $V -InstallDir $targetDir
        $exists = Test-Path -LiteralPath (Join-Path $targetDir 'cua_driver_sdk.dll')
        "$rc $exists"
    }
} finally {
    Remove-Item -LiteralPath $tmpRoot -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "`n$($script:Failures) failed" -ForegroundColor Red
    exit 1
}
Write-Host "`nall passed"
exit 0
