# win/gcloud/Install-Gcloud.ps1 のうち、副作用の無い関数と一時ディレクトリでの展開フローのテスト。Pester は使わない。
# 実機ネットワークやレジストリに触る部分は、Windows 実機で -Check と一時ディレクトリへの配置で確かめる (win/README.md の「Google Cloud CLI (gcloud)」)。
#
# WSL・Linux から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/gcloud/Install-Gcloud.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

. (Join-Path $PSScriptRoot 'Install-Gcloud.ps1')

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

$V = '596.0.0'
$Sha = 'd3ec9c13944f990fc63069251175f5a431141152255ba3deac224dc1d9019bc7'

# Get-GcloudReleases / Get-GcloudDownloadUrl
Test-Case '既定版 596.0.0 が表にあり SHA-256 が 64 桁 hex' $true {
    $r = Get-GcloudReleases
    $r.Contains($V) -and ($r[$V] -cmatch '^[0-9a-f]{64}$')
}
Test-Case 'GCS のダウンロード URL を組む' "https://storage.googleapis.com/cloud-sdk-release/google-cloud-sdk-$V-windows-x86_64-bundled-python.zip" {
    Get-GcloudDownloadUrl -Version $V
}

# Architecture
Test-Case '32bit PowerShell では PROCESSOR_ARCHITEW6432 を優先' 'AMD64' { Get-GcloudArchitecture -Architecture 'x86' -Architecture6432 'AMD64' }
Test-Case 'AMD64 は対応' $true { Test-GcloudSupportedArchitecture -Architecture 'AMD64' }
Test-Case 'ARM64 は対応 (x64 エミュレーション)' $true { Test-GcloudSupportedArchitecture -Architecture 'ARM64' }
Test-Case 'x86 は非対応' $false { Test-GcloudSupportedArchitecture -Architecture 'x86' }

# ConvertTo-GcloudVersion
Test-Case 'X.Y.Z を読む' $V { ConvertTo-GcloudVersion -Text "  $V`r`n" }
Test-Case '不正な版は空' '' { ConvertTo-GcloudVersion -Text '596.0.0-alpha' }

# Test-GcloudHashMatch
Test-Case 'SHA-256 一致 (大文字小文字吸収)' $true { Test-GcloudHashMatch -Expected $Sha -Actual $Sha.ToUpperInvariant() }
Test-Case 'SHA-256 不一致' $false { Test-GcloudHashMatch -Expected $Sha -Actual ('0' * 64) }
Test-Case '空文字は不一致' $false { Test-GcloudHashMatch -Expected $Sha -Actual '' }

# ConvertFrom-GcloudMeta
Test-Case 'メタデータ JSON を読む' "$V|$Sha" {
    $m = ConvertFrom-GcloudMeta -Text "{`"version`":`"$V`",`"zipSha256`":`"$Sha`"}"
    "$($m.Version)|$($m.ZipSha256)"
}
Test-Case '壊れた JSON は空' '' { ConvertFrom-GcloudMeta -Text '{broken' }
Test-Case 'version の無い JSON は空' '' { ConvertFrom-GcloudMeta -Text '{"zipSha256":"abc"}' }

# Test-GcloudSafeZipEntryName
Test-Case 'google-cloud-sdk/ 配下の通常エントリは許可' $true { Test-GcloudSafeZipEntryName -Name 'google-cloud-sdk/bin/gcloud.cmd' }
Test-Case 'google-cloud-sdk/ ルート外のエントリは拒否' $false { Test-GcloudSafeZipEntryName -Name 'other/bin/gcloud.cmd' }
Test-Case 'Path Traversal (..) は拒否' $false { Test-GcloudSafeZipEntryName -Name 'google-cloud-sdk/../../evil.exe' }
Test-Case '絶対パスは拒否' $false { Test-GcloudSafeZipEntryName -Name '/google-cloud-sdk/bin/gcloud.cmd' }
Test-Case 'ドライブ文字は拒否' $false { Test-GcloudSafeZipEntryName -Name 'google-cloud-sdk/C:/evil.exe' }

# Get-GcloudPlan / Get-GcloudDirection
Test-Case 'gcloud.cmd が無ければ install' 'install' { Get-GcloudPlan -CmdExists $false -Installed $null -Target $V }
Test-Case 'ファイル欠損があれば repair' 'repair' { Get-GcloudPlan -CmdExists $true -Installed $V -Target $V -MissingFiles @('bin\bq.cmd') -HashMatches $true }
Test-Case 'SHA-256 不一致なら repair' 'repair' { Get-GcloudPlan -CmdExists $true -Installed $V -Target $V -MissingFiles @() -HashMatches $false }
Test-Case '版が読めなければ repair' 'repair' { Get-GcloudPlan -CmdExists $true -Installed $null -Target $V -MissingFiles @() -HashMatches $true }
Test-Case '版が違えば change' 'change' { Get-GcloudPlan -CmdExists $true -Installed '595.0.0' -Target $V -MissingFiles @() -HashMatches $true }
Test-Case 'すべて揃っていれば none' 'none' { Get-GcloudPlan -CmdExists $true -Installed $V -Target $V -MissingFiles @() -HashMatches $true }
Test-Case '向き: 上げ' 'up' { Get-GcloudDirection -Installed '595.0.0' -Target '596.0.0' }
Test-Case '向き: 下げ' 'down' { Get-GcloudDirection -Installed '597.0.0' -Target '596.0.0' }
Test-Case '向き: 同じ' 'same' { Get-GcloudDirection -Installed '596.0.0' -Target '596.0.0' }

# PATH helpers
$binDir = 'C:\Users\alice\AppData\Local\Programs\google-cloud-sdk\bin'
Test-Case 'PATH に bin が無ければ末尾に追加' "C:\Windows\System32;$binDir" {
    Get-GcloudPathValueWithEntry -Raw 'C:\Windows\System32;' -Dir $binDir
}
Test-Case 'PATH に bin が既にあれば冪等 (大文字小文字・末尾 \ 無視)' "C:\Windows;$binDir\" {
    Get-GcloudPathValueWithEntry -Raw "C:\Windows;$binDir\" -Dir $binDir
}
Test-Case 'PATH で dotfiles の gcloud.cmd が先に引かれれば ours' 'ours' {
    $resolved = Resolve-GcloudOnPath -PathValue "$binDir;C:\Other\bin" -Exists { param($p) $p -ieq "$binDir\gcloud.cmd" }
    Get-GcloudPathKind -Resolved $resolved -BinDir $binDir
}
Test-Case 'PATH で公式インストーラの gcloud.cmd が先に引かれれば other' 'other' {
    $other = 'C:\Users\alice\AppData\Local\Google\Cloud SDK\google-cloud-sdk\bin'
    $resolved = Resolve-GcloudOnPath -PathValue "$other;$binDir" -Exists { param($p) ($p -ieq "$other\gcloud.cmd") -or ($p -ieq "$binDir\gcloud.cmd") }
    Get-GcloudPathKind -Resolved $resolved -BinDir $binDir
}

# Test-GcloudBusyPath
Test-Case '置き場所配下の python.exe は busy' $true {
    Test-GcloudBusyPath -Path 'C:\Users\alice\AppData\Local\Programs\google-cloud-sdk\platform\bundledpython\python.exe' -InstallDir 'C:\Users\alice\AppData\Local\Programs\google-cloud-sdk'
}
Test-Case '別の python.exe は busy でない' $false {
    Test-GcloudBusyPath -Path 'C:\Python312\python.exe' -InstallDir 'C:\Users\alice\AppData\Local\Programs\google-cloud-sdk'
}
Test-Case '空パスは busy でない' $false {
    Test-GcloudBusyPath -Path '' -InstallDir 'C:\Users\alice\AppData\Local\Programs\google-cloud-sdk'
}

# Get-GcloudProblems / Get-GcloudExitCode / Format-GcloudVerdict
$locs = Get-GcloudLocations -InstallDir '' -LocalAppData 'C:\Users\alice\AppData\Local'
$okState = [pscustomobject]@{
    Architecture = 'AMD64'; ArchSupported = $true; Default = $true; CmdExists = $true
    Installed = $V; HashMatches = $true; MissingFiles = @(); Plan = 'none'; Direction = 'same'
    PathOk = $true; PathResolved = "$($locs.BinDir)\gcloud.cmd"; PathKind = 'ours'; Busy = @(); BusyCount = 0
}
Test-Case '揃っていれば終了コード 0' 0 { Get-GcloudExitCode -State $okState -Problems (Get-GcloudProblems -State $okState) }
Test-Case '揃っていれば締めの行は空' 0 { @(Format-GcloudVerdict -State $okState -Problems (Get-GcloudProblems -State $okState)).Count }

$installState = [pscustomobject]@{
    Architecture = 'AMD64'; ArchSupported = $true; Default = $true; CmdExists = $false
    Installed = $null; HashMatches = $true; MissingFiles = @(Get-GcloudExpectedFiles); Plan = 'install'; Direction = 'unknown'
    PathOk = $false; PathResolved = $null; PathKind = 'none'; Busy = @(); BusyCount = 0
}
Test-Case '未導入は終了コード 3' 3 { Get-GcloudExitCode -State $installState -Problems (Get-GcloudProblems -State $installState) }
Test-Case '未導入の締めの行' '⚠️ Google Cloud CLI (gcloud) が入っていない → Install-Gcloud で入れる ⚠️' {
    @(Format-GcloudVerdict -State $installState -Problems (Get-GcloudProblems -State $installState))
}

$otherPathState = [pscustomobject]@{
    Architecture = 'AMD64'; ArchSupported = $true; Default = $true; CmdExists = $true
    Installed = $V; HashMatches = $true; MissingFiles = @(); Plan = 'none'; Direction = 'same'
    PathOk = $true; PathResolved = 'C:\Other\gcloud.cmd'; PathKind = 'other'; Busy = @(); BusyCount = 0
}
Test-Case '別 gcloud が PATH で先にあると終了コード 1 と ※ の手順' '1|⚠️ PATH で dotfiles の gcloud より先に別の gcloud が引かれる → ※ の手順で直す ⚠️' {
    $p = Get-GcloudProblems -State $otherPathState
    "$(Get-GcloudExitCode -State $otherPathState -Problems $p)|$(@(Format-GcloudVerdict -State $otherPathState -Problems $p) -join ',')"
}

# 一時ディレクトリで擬似 zip の SHA-256 検証 → 展開 → 再検証の通しテスト (ネットワーク不使用)
$tmpRoot = Join-Path ([IO.Path]::GetTempPath()) ("gcloud-test-" + [guid]::NewGuid().ToString('N'))
try {
    $srcDir = Join-Path $tmpRoot 'src'
    $sdkRoot = Join-Path $srcDir 'google-cloud-sdk'
    foreach ($rel in (Get-GcloudExpectedFiles)) {
        $p = Join-GcloudPath -Root $sdkRoot -Relative $rel
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $p) | Out-Null
        $content = if ($rel -eq 'VERSION') { "$V`n" } else { 'stub' }
        [IO.File]::WriteAllText($p, $content, [Text.UTF8Encoding]::new($false))
    }
    $zipPath = Join-Path $tmpRoot 'fake.zip'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory($srcDir, $zipPath)
    $fakeSha = Get-GcloudFileHash -Path $zipPath

    $installTarget = Join-Path $tmpRoot 'installed\google-cloud-sdk'
    function Save-GcloudDownload {
        param([string]$Url, [string]$OutFile)
        Copy-Item -LiteralPath $zipPath -Destination $OutFile -Force
    }

    Test-Case 'SHA-256 不一致なら展開せず false を返す' $false {
        Save-GcloudPackage -Url 'https://example.invalid/gcloud.zip' -Expected ('0' * 64) -Version $V -InstallDir $installTarget
    }
    Test-Case 'SHA-256 不一致後に配置先が作られていない' $false {
        Test-Path -LiteralPath $installTarget
    }
    Test-Case 'SHA-256 一致なら展開してメタデータを書く' $true {
        Save-GcloudPackage -Url 'https://example.invalid/gcloud.zip' -Expected $fakeSha -Version $V -InstallDir $installTarget
    }
    Test-Case '展開後の必須ファイル欠損は 0 件' 0 {
        @(Get-GcloudMissingFiles -InstallDir $installTarget).Count
    }
    Test-Case '展開後の VERSION とメタデータが一致' "$V|$fakeSha" {
        $m = Read-GcloudMeta -InstallDir $installTarget
        "$(Read-GcloudVersionFile -InstallDir $installTarget)|$($m.ZipSha256)"
    }

    # シンボリックリンクの項目が混ざった zip (本物と同じ形: どの項目にも Unix のモードが付き、リンクの項目の中身は行き先の文字)。
    # そのまま展開すると、リンクを作れないアカウントでは tar.exe が落ち、作れるアカウント (管理者。CI の Windows の runner も) ではリンクができ、
    # .NET では行き先の文字だけのファイルができる。どれも、置いたものの一覧が違って落ちる
    $files = [ordered]@{}
    foreach ($rel in (Get-GcloudExpectedFiles)) {
        $files[$rel.Replace('\', '/')] = if ($rel -eq 'VERSION') { "$V`n" } else { 'stub' }
    }
    foreach ($rel in @('lib/sample/README.rst', 'lib/sample/docs/a.rst', 'lib/sample/certs/expired/ca/a.crt')) { $files[$rel] = 'stub' }
    $links = [ordered]@{
        'lib/sample/docs/index.rst' = '../README.rst'
        'lib/sample/certs/valid/ca' = '../expired/ca'
        # [ ] は tar.exe の模様の字。逃がさずに渡すと、このリンクでなく隣の a.rst に当たる
        'lib/sample/docs/[a].rst'   = '../README.rst'
    }
    $linkZip = Join-Path $tmpRoot 'links.zip'
    $archive = [System.IO.Compression.ZipFile]::Open($linkZip, 'Create')
    try {
        foreach ($set in @(@{ Items = $files; Mode = 0x81A4 }, @{ Items = $links; Mode = 0xA1FF })) {
            foreach ($rel in $set.Items.Keys) {
                $entry = $archive.CreateEntry("google-cloud-sdk/$rel")
                $entry.ExternalAttributes = $set.Mode -shl 16
                $writer = [IO.StreamWriter]::new($entry.Open())
                try { $writer.Write($set.Items[$rel]) } finally { $writer.Dispose() }
            }
        }
    } finally {
        $archive.Dispose()
    }
    # tar.exe がリンクと見るのは、作った OS が Unix (3) の項目だけ。Windows の .NET は別の値を書くので、中央ディレクトリの見出しを順に直す
    $bytes = [IO.File]::ReadAllBytes($linkZip)
    $at = [BitConverter]::ToInt32($bytes, $bytes.Length - 6)
    while ([BitConverter]::ToUInt32($bytes, $at) -eq 0x02014b50) {
        $bytes[$at + 5] = 3
        $at += 46 + [BitConverter]::ToUInt16($bytes, $at + 28) + [BitConverter]::ToUInt16($bytes, $at + 30) + [BitConverter]::ToUInt16($bytes, $at + 32)
    }
    [IO.File]::WriteAllBytes($linkZip, $bytes)
    $linkSha = Get-GcloudFileHash -Path $linkZip

    # リンクの混ざった zip を $Name へ入れ、置いたもの (ふつうのディレクトリは除く) の一覧を返す
    function Get-PlacedTree {
        param([string]$Name)
        $zipPath = $linkZip
        $dir = Join-Path $tmpRoot $Name
        if (-not (Save-GcloudPackage -Url 'https://example.invalid/links.zip' -Expected $linkSha -Version $V -InstallDir $dir)) { return '入らなかった' }
        Get-ChildItem -LiteralPath $dir -Recurse -Force | ForEach-Object {
            $isLink = [bool]($_.Attributes -band [IO.FileAttributes]::ReparsePoint)
            $rel = $_.FullName.Substring($dir.Length + 1).Replace('\', '/')
            if ($isLink) { "$rel(リンク)" } elseif (-not $_.PSIsContainer) { $rel }
        } | Sort-Object
    }
    $expectedTree = @(@($files.Keys) + '.dotfiles-version.json' | Sort-Object)
    Test-Case 'リンクの項目は置かず、ほかの項目は全部置く' $expectedTree { Get-PlacedTree -Name 'links' }
    $systemRoot = $env:SystemRoot
    $env:SystemRoot = ''
    try {
        Test-Case 'tar.exe の無い環境 (.NET で展開) でも、置くものは同じ' $expectedTree { Get-PlacedTree -Name 'links-dotnet' }
    } finally {
        $env:SystemRoot = $systemRoot
    }
    Test-Case '置かなかったリンクの数を 1 行で知らせる' 1 {
        @(Expand-GcloudZip -ZipPath $linkZip -ExtractRoot (Join-Path $tmpRoot 'notice') 6>&1 | Where-Object { "$_" -like '*シンボリックリンク 3 個*' }).Count
    }
    Test-Case 'リンクの無い zip では何も知らせない' 0 {
        @(Expand-GcloudZip -ZipPath $zipPath -ExtractRoot (Join-Path $tmpRoot 'no-notice') 6>&1).Count
    }

    # 入れ替えた前の中身は、隣に残さない。Windows PowerShell 5.1 は、260 字を超えるパスを \\?\ 無しでは作れず、消すときもそこで止まる
    Test-Case '入れ替えた前の中身は、260 字を超えるパスが混ざっていても残らない' $true {
        $dir = Join-Path $tmpRoot 'links'
        $deep = Join-Path (Join-Path (Join-Path $dir ('d' * 100)) ('d' * 100)) ('d' * 100)
        if ($env:SystemRoot) { $deep = "\\?\$deep" }
        [IO.Directory]::CreateDirectory($deep) | Out-Null
        Save-GcloudPackage -Url 'https://example.invalid/gcloud.zip' -Expected $fakeSha -Version $V -InstallDir $dir
        Get-ChildItem -LiteralPath $tmpRoot -Force | Where-Object { $_.PSIsContainer -and ($_.Name -like 'links.*') } | ForEach-Object { $_.Name }
    }

    # Get-GcloudState の Busy と MissingFiles は、0 件でも 1 件でも配列。StrictMode では $null の .Count が例外になり、1 件の中身だけの
    # .Count も、文字列と Windows PowerShell 5.1 の pscustomobject で例外になる。置き場所が既定でないので、ユーザーの PATH は読まない
    $script:BusyStub = @()
    function Get-GcloudBusyProcess {
        param([string]$InstallDir)
        $script:BusyStub
    }
    function Get-StateSummary {
        param([string]$InstallDir)
        $stateLocs = Get-GcloudLocations -InstallDir $InstallDir -LocalAppData $tmpRoot
        $s = Get-GcloudState -Locations $stateLocs -Target $V -Releases @{ $V = $fakeSha } -Architecture 'AMD64'
        $code = Get-GcloudExitCode -State $s -Problems (Get-GcloudProblems -State $s)
        "plan=$($s.Plan) busy=$($s.BusyCount)/$($s.Busy.Count) missing=$($s.MissingFiles.Count) code=$code"
    }
    Test-Case '入っていなければ、動いているプロセスは 0 件で install' "plan=install busy=0/0 missing=$(@(Get-GcloudExpectedFiles).Count) code=3" {
        Get-StateSummary -InstallDir (Join-Path $tmpRoot 'absent')
    }
    Test-Case '入っていて、動いているプロセスも足りないファイルも無ければ、0 件のまま揃っている' 'plan=none busy=0/0 missing=0 code=0' {
        Get-StateSummary -InstallDir $installTarget
    }
    Remove-Item -LiteralPath (Join-GcloudPath -Root $installTarget -Relative 'bin\bq.cmd') -Force
    $script:BusyStub = @([pscustomobject]@{ Id = 1000; Name = 'python.exe'; Path = 'stub' })
    Test-Case '動いているプロセスと足りないファイルが 1 件ずつなら、1 件と数えて repair' 'plan=repair busy=1/1 missing=1 code=1' {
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
