# win/mupdf/Install-MuPDF.ps1 のうち、副作用の無い関数と一時ディレクトリでの展開フローのテスト。Pester は使わない。
# 実機ネットワークやレジストリに触る部分は、Windows 実機で -Check と一時ディレクトリへの配置で確かめる (win/README.md の「MuPDF (mutool)」)。
#
# WSL・Linux から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/mupdf/Install-MuPDF.Tests.ps1
#
# ## 確かめること
# - BOM 付き UTF-8 で保存され、PowerShell 5.1 非対応構文を使っていないこと
# - 既定の版が表 (Get-MuPDFReleases) にあり、SHA-256 が 64 桁小文字 hex であること
# - ダウンロード URL・版パース・mutool -v 出力パース・メタデータ JSON パース・Path Traversal 検査・プラン判定・方向判定・PATH 判定・終了コード・締めの行の整形
# - 一時ディレクトリで擬似 zip の SHA-256 不一致拒否・Path Traversal 拒否・シンボリックリンク拒否・展開・メタデータ保存・Get-MuPDFState の配列安全性
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$ScriptPath = Join-Path $PSScriptRoot 'Install-MuPDF.ps1'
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
    if ([string]::Equals($e, $a, [System.StringComparison]::Ordinal)) {
        Write-Host "ok   $Name"
    } else {
        Write-Host "FAIL $Name"
        Write-Host "     expected: [$e]"
        Write-Host "     actual:   [$a]"
        $script:Failures++
    }
}

$V = '1.28.5'
$Sha = '13476a53e84f5527983158acb6442c7853b3cdc022f3b24880780dcfba1fcc99'

# BOM & PS 5.1 互換構文
Test-Case 'Install-MuPDF.ps1 は BOM 付き UTF-8' $true {
    $raw = [IO.File]::ReadAllBytes($ScriptPath)
    ($raw.Length -ge 3) -and ($raw[0] -eq 0xEF) -and ($raw[1] -eq 0xBB) -and ($raw[2] -eq 0xBF)
}
Test-Case 'PowerShell 7 にしか無い書き方を使っていない' '' {
    $tokens = $null
    $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$tokens, [ref]$errors)
    $bad = @('QuestionQuestion', 'QuestionQuestionEquals', 'QuestionDot', 'QuestionLBracket', 'Question', 'AndAnd', 'OrOr')
    @($tokens | Where-Object { ("$($_.Kind)" -in $bad) -or ($_.Text -eq '-AsHashtable') } |
            ForEach-Object { "$($_.Extent.StartLineNumber):$($_.Text)" }) -join ' '
}

# Get-MuPDFReleases / Get-MuPDFDownloadUrl
Test-Case '既定版 1.28.5 が表にあり SHA-256 が 64 桁 hex' $true {
    $r = Get-MuPDFReleases
    ((Get-MuPDFDefaultVersion) -ceq $V) -and $r.Contains($V) -and ($r[$V] -cmatch '^[0-9a-f]{64}$')
}
Test-Case '公式ダウンロード URL を組む' "https://mupdf.com/downloads/archive/mupdf-$V-windows.zip" {
    Get-MuPDFDownloadUrl -Version $V
}

# Architecture
Test-Case '32bit PowerShell では PROCESSOR_ARCHITEW6432 を優先' 'AMD64' { Get-MuPDFArchitecture -Architecture 'x86' -Architecture6432 'AMD64' }
Test-Case 'AMD64 は対応' $true { Test-MuPDFSupportedArchitecture -Architecture 'AMD64' }
Test-Case 'ARM64 は対応' $true { Test-MuPDFSupportedArchitecture -Architecture 'ARM64' }
Test-Case 'x86 は非対応' $false { Test-MuPDFSupportedArchitecture -Architecture 'x86' }

# ConvertTo-MuPDFVersion / Get-MuPDFVersionFromOutput
Test-Case 'X.Y.Z を読む' $V { ConvertTo-MuPDFVersion -Text "  $V`r`n" }
Test-Case 'X.Y を読む' '1.28' { ConvertTo-MuPDFVersion -Text '1.28' }
Test-Case '不正な版は空' '' { ConvertTo-MuPDFVersion -Text '1.28.5-rc1' }
Test-Case 'mutool -v の出力から版を読む' $V { Get-MuPDFVersionFromOutput -Lines @('', "mutool version $V") }
Test-Case '版を含まない出力は空' '' { Get-MuPDFVersionFromOutput -Lines @('usage: mutool <command>') }

# Test-MuPDFHashMatch
Test-Case 'SHA-256 一致 (大文字小文字吸収)' $true { Test-MuPDFHashMatch -Expected $Sha -Actual $Sha.ToUpperInvariant() }
Test-Case 'SHA-256 不一致' $false { Test-MuPDFHashMatch -Expected $Sha -Actual ('0' * 64) }
Test-Case '空文字は不一致' $false { Test-MuPDFHashMatch -Expected $Sha -Actual '' }

# ConvertFrom-MuPDFMeta
Test-Case 'メタデータ JSON を読む' "$V|$Sha" {
    $m = ConvertFrom-MuPDFMeta -Text "{`"version`":`"$V`",`"zipSha256`":`"$Sha`"}"
    "$($m.Version)|$($m.ZipSha256)"
}
Test-Case '壊れた JSON は空' '' { ConvertFrom-MuPDFMeta -Text '{broken' }
Test-Case 'version の無い JSON は空' '' { ConvertFrom-MuPDFMeta -Text '{"zipSha256":"abc"}' }

# Test-MuPDFSafeZipEntryName / Get-MuPDFRelativeEntryPath
Test-Case 'mupdf-<版>-windows/ 配下の通常エントリは許可' $true { Test-MuPDFSafeZipEntryName -Name "mupdf-$V-windows/mutool.exe" -Version $V }
Test-Case 'mupdf-<版>-windows/ ルート自身も許可' $true { Test-MuPDFSafeZipEntryName -Name "mupdf-$V-windows/" -Version $V }
Test-Case '別ルート配下のエントリは拒否' $false { Test-MuPDFSafeZipEntryName -Name 'other/mutool.exe' -Version $V }
Test-Case 'Path Traversal (..) は拒否' $false { Test-MuPDFSafeZipEntryName -Name "mupdf-$V-windows/../../evil.exe" -Version $V }
Test-Case '絶対パスは拒否' $false { Test-MuPDFSafeZipEntryName -Name "/mupdf-$V-windows/mutool.exe" -Version $V }
Test-Case 'ドライブ文字は拒否' $false { Test-MuPDFSafeZipEntryName -Name "mupdf-$V-windows/C:/evil.exe" -Version $V }
Test-Case '先頭の mupdf-<版>-windows/ を外した相対パスを返す' 'mutool.exe' { Get-MuPDFRelativeEntryPath -Name "mupdf-$V-windows/mutool.exe" -Version $V }
Test-Case 'ルート自身の相対パスは空' '' { Get-MuPDFRelativeEntryPath -Name "mupdf-$V-windows/" -Version $V }

# Get-MuPDFPlan / Get-MuPDFDirection
Test-Case 'mutool.exe が無ければ install' 'install' { Get-MuPDFPlan -ExeExists $false -Installed $null -Target $V }
Test-Case 'ファイル欠損があれば repair' 'repair' { Get-MuPDFPlan -ExeExists $true -Installed $V -Target $V -MissingFiles @('mutool.exe') -HashMatches $true }
Test-Case 'SHA-256 不一致なら repair' 'repair' { Get-MuPDFPlan -ExeExists $true -Installed $V -Target $V -MissingFiles @() -HashMatches $false }
Test-Case '版が読めなければ repair' 'repair' { Get-MuPDFPlan -ExeExists $true -Installed $null -Target $V -MissingFiles @() -HashMatches $true }
Test-Case '版が違えば change' 'change' { Get-MuPDFPlan -ExeExists $true -Installed '1.28.0' -Target $V -MissingFiles @() -HashMatches $true }
Test-Case 'すべて揃っていれば none' 'none' { Get-MuPDFPlan -ExeExists $true -Installed $V -Target $V -MissingFiles @() -HashMatches $true }
Test-Case '向き: 上げ' 'up' { Get-MuPDFDirection -Installed '1.28.0' -Target '1.28.5' }
Test-Case '向き: 下げ' 'down' { Get-MuPDFDirection -Installed '1.29.0' -Target '1.28.5' }
Test-Case '向き: 同じ' 'same' { Get-MuPDFDirection -Installed '1.28.5' -Target '1.28.5' }

# PATH helpers
$installDirSample = 'C:\Users\alice\AppData\Local\Programs\mupdf'
Test-Case 'PATH に置き場所が無ければ末尾に追加' "C:\Windows\System32;$installDirSample" {
    Get-MuPDFPathValueWithEntry -Raw 'C:\Windows\System32;' -Dir $installDirSample
}
Test-Case 'PATH に置き場所が既にあれば冪等 (大文字小文字・末尾 \ 無視)' "C:\Windows;$installDirSample\" {
    Get-MuPDFPathValueWithEntry -Raw "C:\Windows;$installDirSample\" -Dir $installDirSample
}
Test-Case 'PATH で dotfiles の mutool.exe が先に引かれれば ours' 'ours' {
    $resolved = Resolve-MuPDFOnPath -PathValue "$installDirSample;C:\Other\bin" -Exists { param($p) $p -ieq "$installDirSample\mutool.exe" }
    Get-MuPDFPathKind -Resolved $resolved -InstallDir $installDirSample
}
Test-Case 'PATH で別の mutool.exe が先に引かれれば other' 'other' {
    $other = 'C:\Tools\mupdf'
    $resolved = Resolve-MuPDFOnPath -PathValue "$other;$installDirSample" -Exists { param($p) ($p -ieq "$other\mutool.exe") -or ($p -ieq "$installDirSample\mutool.exe") }
    Get-MuPDFPathKind -Resolved $resolved -InstallDir $installDirSample
}

# Test-MuPDFBusyPath
Test-Case '置き場所配下の mutool.exe は busy' $true {
    Test-MuPDFBusyPath -Path "$installDirSample\mutool.exe" -InstallDir $installDirSample
}
Test-Case '別の mutool.exe は busy でない' $false {
    Test-MuPDFBusyPath -Path 'C:\Other\mutool.exe' -InstallDir $installDirSample
}
Test-Case '空パスは busy でない' $false {
    Test-MuPDFBusyPath -Path '' -InstallDir $installDirSample
}

# Get-MuPDFProblems / Get-MuPDFExitCode / Format-MuPDFVerdict
$locs = Get-MuPDFLocations -InstallDir '' -LocalAppData 'C:\Users\alice\AppData\Local'
$okState = [pscustomobject]@{
    Architecture = 'AMD64'; ArchSupported = $true; Default = $true; ExeExists = $true
    Installed = $V; HashMatches = $true; MissingFiles = @(); Plan = 'none'; Direction = 'same'
    PathOk = $true; PathResolved = "$($locs.InstallDir)\mutool.exe"; PathKind = 'ours'; Busy = @(); BusyCount = 0
}
Test-Case '揃っていれば終了コード 0' 0 { Get-MuPDFExitCode -State $okState -Problems (Get-MuPDFProblems -State $okState) }
Test-Case '揃っていれば締めの行は空' 0 { @(Format-MuPDFVerdict -State $okState -Problems (Get-MuPDFProblems -State $okState)).Count }

$installState = [pscustomobject]@{
    Architecture = 'AMD64'; ArchSupported = $true; Default = $true; ExeExists = $false
    Installed = $null; HashMatches = $true; MissingFiles = @(Get-MuPDFExpectedFiles); Plan = 'install'; Direction = 'unknown'
    PathOk = $false; PathResolved = $null; PathKind = 'none'; Busy = @(); BusyCount = 0
}
Test-Case '未導入は終了コード 3' 3 { Get-MuPDFExitCode -State $installState -Problems (Get-MuPDFProblems -State $installState) }
Test-Case '未導入の締めの行' '⚠️ MuPDF (mutool) が入っていない → Install-MuPDF で入れる ⚠️' {
    @(Format-MuPDFVerdict -State $installState -Problems (Get-MuPDFProblems -State $installState))
}

$driftState = [pscustomobject]@{
    Architecture = 'AMD64'; ArchSupported = $true; Default = $true; ExeExists = $true
    Installed = '1.28.0'; HashMatches = $true; MissingFiles = @(); Plan = 'change'; Direction = 'up'
    PathOk = $true; PathResolved = "$($locs.InstallDir)\mutool.exe"; PathKind = 'ours'; Busy = @(); BusyCount = 0
}
Test-Case '版ずれの終了コード 1 と締めの行' '1|⚠️ MuPDF (mutool) が固定した版・置き場所と揃っていない → Install-MuPDF で揃える ⚠️' {
    $p = Get-MuPDFProblems -State $driftState
    "$(Get-MuPDFExitCode -State $driftState -Problems $p)|$(@(Format-MuPDFVerdict -State $driftState -Problems $p) -join ',')"
}

$otherPathState = [pscustomobject]@{
    Architecture = 'AMD64'; ArchSupported = $true; Default = $true; ExeExists = $true
    Installed = $V; HashMatches = $true; MissingFiles = @(); Plan = 'none'; Direction = 'same'
    PathOk = $true; PathResolved = 'C:\Other\mutool.exe'; PathKind = 'other'; Busy = @(); BusyCount = 0
}
Test-Case '別 mutool が PATH で先にあると終了コード 1 と ※ の手順' '1|⚠️ PATH で dotfiles の mutool より先に別の mutool が引かれる → ※ の手順で直す ⚠️' {
    $p = Get-MuPDFProblems -State $otherPathState
    "$(Get-MuPDFExitCode -State $otherPathState -Problems $p)|$(@(Format-MuPDFVerdict -State $otherPathState -Problems $p) -join ',')"
}

# 一時ディレクトリで擬似 zip の SHA-256 検証 → Path Traversal / symlink 拒否 → 展開 → 再検証の通しテスト (ネットワーク不使用)
$tmpRoot = Join-Path ([IO.Path]::GetTempPath()) ("mupdf-test-" + [guid]::NewGuid().ToString('N'))
try {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $srcDir = Join-Path $tmpRoot 'src'
    $pkgRoot = Join-Path $srcDir "mupdf-$V-windows"
    New-Item -ItemType Directory -Force -Path $pkgRoot | Out-Null
    foreach ($name in @('mutool.exe', 'mupdf.exe', 'COPYING.txt', 'README.txt')) {
        [IO.File]::WriteAllText((Join-Path $pkgRoot $name), "stub-$name", [Text.UTF8Encoding]::new($false))
    }
    $zipPath = Join-Path $tmpRoot 'fake.zip'
    [System.IO.Compression.ZipFile]::CreateFromDirectory($srcDir, $zipPath)
    $fakeSha = Get-MuPDFFileHash -Path $zipPath

    $installTarget = Join-Path $tmpRoot 'installed\mupdf'
    function Save-MuPDFDownload {
        param([string]$Url, [string]$OutFile)
        Copy-Item -LiteralPath $zipPath -Destination $OutFile -Force
    }

    Test-Case 'SHA-256 不一致なら展開せず false を返す' $false {
        Save-MuPDFPackage -Url 'https://example.invalid/mupdf.zip' -Expected ('0' * 64) -Version $V -InstallDir $installTarget
    }
    Test-Case 'SHA-256 不一致後に配置先が作られていない' $false {
        Test-Path -LiteralPath $installTarget
    }
    Test-Case 'SHA-256 一致なら展開してメタデータを書く' $true {
        Save-MuPDFPackage -Url 'https://example.invalid/mupdf.zip' -Expected $fakeSha -Version $V -InstallDir $installTarget
    }
    Test-Case '展開後に mutool.exe と COPYING.txt が直下にある' 'True|True' {
        "$(Test-Path -LiteralPath (Join-Path $installTarget 'mutool.exe') -PathType Leaf)|$(Test-Path -LiteralPath (Join-Path $installTarget 'COPYING.txt') -PathType Leaf)"
    }
    Test-Case '展開後の必須ファイル欠損は 0 件' 0 {
        @(Get-MuPDFMissingFiles -InstallDir $installTarget).Count
    }
    Test-Case '展開後のメタデータが一致' "$V|$fakeSha" {
        $m = Read-MuPDFMeta -InstallDir $installTarget
        "$($m.Version)|$($m.ZipSha256)"
    }

    # Path Traversal zip は展開前に拒否
    $evilZip = Join-Path $tmpRoot 'evil.zip'
    $archive = [System.IO.Compression.ZipFile]::Open($evilZip, 'Create')
    try {
        $e = $archive.CreateEntry("mupdf-$V-windows/../escape.exe")
        $w = [IO.StreamWriter]::new($e.Open())
        try { $w.Write('bad') } finally { $w.Dispose() }
    } finally {
        $archive.Dispose()
    }
    $evilSha = Get-MuPDFFileHash -Path $evilZip
    $zipPath = $evilZip
    $evilTarget = Join-Path $tmpRoot 'evil-out\mupdf'
    Test-Case 'Path Traversal を含む zip は拒否' $false {
        Save-MuPDFPackage -Url 'https://example.invalid/evil.zip' -Expected $evilSha -Version $V -InstallDir $evilTarget
    }
    Test-Case 'Path Traversal 拒否後に配置先が作られていない' $false {
        Test-Path -LiteralPath $evilTarget
    }

    # シンボリックリンクを含む zip は展開前に拒否
    $symZip = Join-Path $tmpRoot 'sym.zip'
    $archive = [System.IO.Compression.ZipFile]::Open($symZip, 'Create')
    try {
        $e = $archive.CreateEntry("mupdf-$V-windows/mutool.exe")
        $e.ExternalAttributes = 0xA1FF -shl 16
        $w = [IO.StreamWriter]::new($e.Open())
        try { $w.Write('../target') } finally { $w.Dispose() }
    } finally {
        $archive.Dispose()
    }
    $symSha = Get-MuPDFFileHash -Path $symZip
    $zipPath = $symZip
    $symTarget = Join-Path $tmpRoot 'sym-out\mupdf'
    Test-Case 'シンボリックリンクを含む zip は拒否' $false {
        Save-MuPDFPackage -Url 'https://example.invalid/sym.zip' -Expected $symSha -Version $V -InstallDir $symTarget
    }

    # Get-MuPDFState の配列安全性 (0 件 / 1 件でも .Count が例外にならない)
    $script:BusyStub = @()
    function Get-MuPDFBusyProcess {
        param([string]$InstallDir)
        $script:BusyStub
    }
    function Get-StateSummary {
        param([string]$InstallDir)
        $stateLocs = Get-MuPDFLocations -InstallDir $InstallDir -LocalAppData $tmpRoot
        $s = Get-MuPDFState -Locations $stateLocs -Target $V -Releases @{ $V = $fakeSha } -Architecture 'AMD64'
        $code = Get-MuPDFExitCode -State $s -Problems (Get-MuPDFProblems -State $s)
        "plan=$($s.Plan) busy=$($s.BusyCount)/$($s.Busy.Count) missing=$($s.MissingFiles.Count) code=$code"
    }
    Test-Case '入っていなければ、動いているプロセスは 0 件で install' "plan=install busy=0/0 missing=$(@(Get-MuPDFExpectedFiles).Count) code=3" {
        Get-StateSummary -InstallDir (Join-Path $tmpRoot 'absent')
    }
    Test-Case '入っていて、動いているプロセスも足りないファイルも無ければ、0 件のまま揃っている' 'plan=none busy=0/0 missing=0 code=0' {
        Get-StateSummary -InstallDir $installTarget
    }
    Remove-Item -LiteralPath (Join-Path $installTarget '.dotfiles-version.json') -Force
    $script:BusyStub = @([pscustomobject]@{ Id = 1000; Name = 'mutool'; Path = 'stub' })
    function Get-MuPDFExeVersion {
        param([string]$Exe, [int]$TimeoutMs = 10000)
        $V
    }
    Test-Case 'メタデータ欠損かつ動いているプロセス 1 件なら、1 件と数えて repair' 'plan=repair busy=1/1 missing=0 code=1' {
        Get-StateSummary -InstallDir $installTarget
    }
} finally {
    Remove-Item -LiteralPath $tmpRoot -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件が失敗した"
    exit 1
}
Write-Host '全部通った'
