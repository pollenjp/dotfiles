# win/codex/Install-Codex.ps1 (Codex CLI を GitHub の release の package から固定した版で入れる・揃える) のテスト。
# Pester は使わない。落とす・展開する・署名を読む・PATH とプロセスとレジストリを読む本物の部分は、実機で -Check と、置き場所を一時ディレクトリに
# 向けた本番 (-InstallDir) を打って確かめる (win/README.md の「Codex CLI」)。ここは副作用の無い関数と、流れ (偽物に差し替えて) を確かめる。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/codex/Install-Codex.Tests.ps1
#
# ## 確かめること
#
#   - arch (32 bit の PowerShell では PROCESSOR_ARCHITEW6432) から target を決める (x64 と arm64 だけ)
#   - 固定した版のファイル (codex-releases.json) の版と target の sha256 を読み、書き方の誤りを見る。repo の nix/pkgs/codex/releases.json が
#     Windows の 2 つの target で読める。win/manifest.toml は、その写しを配った ps1 の隣へ、ps1 が読む名前で配る
#   - package の URL・codex-package.json (layoutVersion・entrypoint・target・版)・無ければならないファイル (exec server は execServer のときだけ)
#   - 署名: Valid で、発行先が OpenAI OpCo, LLC の全体、発行元が Microsoft ID Verified CS の CA のときだけ通す。読めないだけなら入れ直さない
#   - codex --version の出力から版を拾う。することを決める (install・repair・change・none) と入れ替えの向き
#   - PATH: 要素の比べ方 (%VAR%・"・末尾の \)・末尾に足す・dotfiles の行と前の Install-Codex の codex-path の行と化けた行 (\codex-path) を抜く
#     (ほかの要素は書き方ごと残す)・PATH で引かれる codex の種類 (ours・winget・other・none)
#   - 前に winget で入れたもの (記録があれば winget、無ければ leftover)・動いているプロセスの見分け
#   - 直すこと (Install-Codex で直るものと ※ の手順のもの)・終了コード・状態の表の行・締めの行 (Windows の runner が読む字)。置き場所が既定で
#     なければ PATH と前の winget のものを見ない
#   - 流れ: -Check と -IfMissing (入っているとき) は何も変えない。入れる・入れ替えるときは package を置き、PATH を足し、前の winget のものを
#     外すか古い PATH の行を抜く。動いている codex・落とせない・直せるものが無いときは止まる。置き場所のファイルが使われていて入れ替えられ
#     なければ、ネットワークでなく、待つ・閉じる直し方を出す
#   - 展開した package の確かめ (codex-package.json・ファイル・署名・版。版が読めなければ待つ時間を延ばして読み直す)
#   - 名前を変える・消すのが一時的に断られたとき (アクセス拒否・共有違反) だけ、上限まで打ち直す。置き場所の入れ替えは、一時ディレクトリの
#     本物のフォルダで流す (何度か拒否されてから通る・上限まで拒否されて前の版を戻す・前の版も戻せない)
#   - script は UAC で昇格しない (RunAs を使わない) し、遠くの script を流さない (irm・iex を使わない)
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-Codex.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-Codex.ps1')

$script:Failures = 0

# Actual の scriptblock を走らせ、文字列にして Expected と比べる。
# 関数が無いなどで例外になったら、その文面を結果として失敗にする。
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

$V = '0.177.3'
$Older = '0.170.0'
$Newer = '0.178.0'
$X64 = 'x86_64-pc-windows-msvc'
$Arm = 'aarch64-pc-windows-msvc'
$Sha = 'ab' * 32
$Local = 'C:\Users\u\AppData\Local'
$L = Get-CodexLocations -InstallDir '' -LocalAppData $Local
$Dir = "$Local\Programs\codex"
$Bin = "$Dir\bin"
$Legacy = "$Local\Microsoft\WinGet\Packages\OpenAI.Codex_Microsoft.Winget.Source_8wekyb3d8bbwe"
$Links = "$Local\Microsoft\WinGet\Links"
$Npm = 'C:\Users\u\AppData\Roaming\npm'
$Publisher = 'CN="OpenAI OpCo, LLC", O="OpenAI OpCo, LLC", L=San Francisco, S=California, C=US'
$Issuer = 'CN=Microsoft ID Verified CS AOC CA 04, O=Microsoft Corporation, C=US'

function New-Sig {
    param([string]$Status = 'Valid', [string]$Subject = $Publisher, [string]$IssuerText = $Issuer)
    [pscustomobject]@{ Status = $Status; Subject = $Subject; Issuer = $IssuerText }
}

# ---------------------------------------------------------------------------
# arch と target
# ---------------------------------------------------------------------------
Test-Case '32 bit の PowerShell からは PROCESSOR_ARCHITEW6432 を見る' 'ARM64 AMD64' { "$(Get-CodexArchitecture -Architecture 'x86' -Architecture6432 'ARM64') $(Get-CodexArchitecture -Architecture 'AMD64' -Architecture6432 '')" }
Test-Case 'target は x64 と arm64 だけ (ほかは $null)' "$X64|$Arm|" { "$(Get-CodexTarget -Architecture 'AMD64')|$(Get-CodexTarget -Architecture 'ARM64')|$(Get-CodexTarget -Architecture 'x86')" }
Test-Case 'Locations: 既定は %LOCALAPPDATA%\Programs\codex で、bin を PATH に足す' "$Dir|$Bin|$Bin\codex.exe|True|$Legacy|$Links|$Links\codex.exe" { "$($L.InstallDir)|$($L.BinDir)|$($L.Exe)|$($L.Default)|$($L.LegacyDir)|$($L.LinksDir)|$($L.LegacyLink)" }
Test-Case 'Locations: 置き場所を名指しすれば既定でない (末尾の \ は落とす。既定と大文字小文字だけ違えば既定)' 'D:\t\codex|False|True' { "$((Get-CodexLocations -InstallDir 'D:\t\codex\' -LocalAppData $Local).InstallDir)|$((Get-CodexLocations -InstallDir 'D:\t\codex' -LocalAppData $Local).Default)|$((Get-CodexLocations -InstallDir "$Local\PROGRAMS\Codex" -LocalAppData $Local).Default)" }

# ---------------------------------------------------------------------------
# 固定した版のファイル
# ---------------------------------------------------------------------------
$goodJson = "{`"comment`": `"c`", `"version`": `"$V`", `"sha256`": {`"$X64`": `"$Sha`", `"$Arm`": `"$('cd' * 32)`"}}"
$P = ConvertFrom-CodexReleases -Text $goodJson
Test-Case '版と target ごとの sha256 を読む' "$V|$Sha|$('cd' * 32)|$X64,$Arm" { "$($P.Version)|$($P.Sha256[$X64])|$($P.Sha256[$Arm])|$(@($P.Sha256.Keys) -join ',')" }
Test-Case '正しい書き方なら誤りは無い' '' { "$(Test-CodexPins -Pins $P -Target $X64)" }
Test-Case '版の形でなければ誤り' 'version が版の形 (例 0.177.3) でない: 0.177' { Test-CodexPins -Pins (ConvertFrom-CodexReleases -Text "{`"version`": `"0.177`", `"sha256`": {`"$X64`": `"$Sha`"}}") -Target $X64 }
Test-Case '版の後ろに改行や続きがあれば誤り' 'version が版の形 (例 0.177.3) でない: 0.177.3-alpha.1' { Test-CodexPins -Pins (ConvertFrom-CodexReleases -Text "{`"version`": `"0.177.3-alpha.1`", `"sha256`": {`"$X64`": `"$Sha`"}}") -Target $X64 }
Test-Case 'この PC の target の sha256 が無ければ誤り' "sha256 の $Arm が 64 桁の小文字の hex でない: " { Test-CodexPins -Pins (ConvertFrom-CodexReleases -Text "{`"version`": `"$V`", `"sha256`": {`"$X64`": `"$Sha`"}}") -Target $Arm }
Test-Case '大文字の hex は誤り' "sha256 の $X64 が 64 桁の小文字の hex でない: $($Sha.ToUpper())" { Test-CodexPins -Pins (ConvertFrom-CodexReleases -Text "{`"version`": `"$V`", `"sha256`": {`"$X64`": `"$($Sha.ToUpper())`"}}") -Target $X64 }
Test-Case 'sha256 が表でなければ、どの target も無い' "sha256 の $X64 が 64 桁の小文字の hex でない: " { Test-CodexPins -Pins (ConvertFrom-CodexReleases -Text "{`"version`": `"$V`", `"sha256`": `"$Sha`"}") -Target $X64 }
Test-Case 'target が無ければ (package の無い arch) 版だけを見る' 'True' { $pins = ConvertFrom-CodexReleases -Text ('{"version": "' + $V + '"}'); $null -eq (Test-CodexPins -Pins $pins -Target '') }
Test-Case 'JSON でなければ例外 (本体は確かめられないとして 2 で終える)' 'throw' { try { $null = ConvertFrom-CodexReleases -Text 'not json'; 'no' } catch { 'throw' } }
Test-Case 'repo の nix/pkgs/codex/releases.json は、Windows の 2 つの target で読める' 'ok' {
    $file = Join-Path (Join-Path (Join-Path (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'nix') 'pkgs') 'codex') 'releases.json'
    $pins = ConvertFrom-CodexReleases -Text ([IO.File]::ReadAllText($file))
    $bad = "$(Test-CodexPins -Pins $pins -Target $X64)$(Test-CodexPins -Pins $pins -Target $Arm)"
    if ($bad) { $bad } else { 'ok' }
}
Test-Case 'package の URL は release の codex-package-<target>.tar.gz' "https://github.com/openai/codex/releases/download/rust-v$V/codex-package-$X64.tar.gz" { Get-CodexPackageUrl -Version $V -Target $X64 }
Test-Case '固定した版のファイルは -ReleasesFile が先' 'C:\x\r.json' { Resolve-CodexReleasesFile -ReleasesFile 'C:\x\r.json' -ScriptRoot $PSScriptRoot }
Test-Case 'win/manifest.toml は repo の releases.json を、配った Install-Codex.ps1 の隣へ、ps1 が読む名前で配る' 'True True' {
    $manifest = [IO.File]::ReadAllText((Join-Path (Split-Path -Parent $PSScriptRoot) 'manifest.toml'))
    $dstOf = {
        param([string]$Src)
        $m = [regex]::Match($manifest, '(?m)^src = "' + [regex]::Escape($Src) + '"\r?\ndst = "(?<dst>[^"]+)"')
        if ($m.Success) { $m.Groups['dst'].Value } else { '' }
    }
    $releases = & $dstOf 'pkgs/codex/releases.json'
    $ps1 = & $dstOf 'codex/Install-Codex.ps1'
    $cut = { param([string]$Path) $i = $Path.LastIndexOf('/'); if ($i -ge 0) { $Path.Substring(0, $i) } else { '' } }
    "$($releases.EndsWith("/$CodexReleasesFileName")) $(($releases -ne '') -and ((& $cut $releases) -eq (& $cut $ps1)))"
}
Test-Case 'clone の win\codex\ から打てば、隣に無いので clone の nix/pkgs/codex/releases.json を読む' 'True' { (Resolve-CodexReleasesFile -ReleasesFile '' -ScriptRoot $PSScriptRoot) -eq (Join-Path (Join-Path (Join-Path (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'nix') 'pkgs') 'codex') 'releases.json') }

# ---------------------------------------------------------------------------
# package の形
# ---------------------------------------------------------------------------
$manifestText = "{`"layoutVersion`": 1, `"version`": `"$V`", `"target`": `"$X64`", `"variant`": `"codex`", `"entrypoint`": `"bin/codex.exe`", `"execServer`": `"bin/codex-exec-server.exe`", `"resourcesDir`": `"codex-resources`", `"pathDir`": `"codex-path`"}"
$M = ConvertFrom-CodexPackageManifest -Text $manifestText
Test-Case 'codex-package.json を読む' "1|$V|$X64|bin/codex.exe|bin/codex-exec-server.exe" { "$($M.LayoutVersion)|$($M.Version)|$($M.Target)|$($M.Entrypoint)|$($M.ExecServer)" }
Test-Case 'codex-package.json が無い・JSON でない・表でなければ $null' 'True True True' { "$($null -eq (ConvertFrom-CodexPackageManifest -Text '')) $($null -eq (ConvertFrom-CodexPackageManifest -Text '{x')) $($null -eq (ConvertFrom-CodexPackageManifest -Text '[1]'))" }
Test-Case 'この PC の target の固定した版の package なら誤りは無い' '' { "$(Test-CodexPackageManifest -Manifest $M -Version $V -Target $X64)" }
Test-Case '版を渡さなければ版は比べない' '' { "$(Test-CodexPackageManifest -Manifest $M -Version '' -Target $X64)" }
Test-Case 'codex-package.json が無ければ誤り' 'codex-package.json が無いか読めない' { Test-CodexPackageManifest -Manifest $null -Version $V -Target $X64 }
Test-Case 'layoutVersion が 1 でなければ誤り' 'codex-package.json の layoutVersion が 1 でない (2)' { Test-CodexPackageManifest -Manifest (ConvertFrom-CodexPackageManifest -Text $manifestText.Replace('"layoutVersion": 1', '"layoutVersion": 2')) -Version $V -Target $X64 }
Test-Case 'entrypoint が bin/codex.exe でなければ誤り (winget の zip の形など)' 'codex-package.json の entrypoint が bin/codex.exe でない (codex-x86_64-pc-windows-msvc.exe)' { Test-CodexPackageManifest -Manifest (ConvertFrom-CodexPackageManifest -Text $manifestText.Replace('bin/codex.exe', 'codex-x86_64-pc-windows-msvc.exe')) -Version $V -Target $X64 }
Test-Case 'target が違えば誤り' "codex-package.json の target が $Arm でない ($X64)" { Test-CodexPackageManifest -Manifest $M -Version $V -Target $Arm }
Test-Case '版が違えば誤り' "codex-package.json の版が $Newer でない ($V)" { Test-CodexPackageManifest -Manifest $M -Version $Newer -Target $X64 }
Test-Case '無ければならないファイル (公式の install.ps1 と同じ。exec server は execServer のときだけ)' 'codex-package.json bin\codex.exe bin\codex-code-mode-host.exe codex-path\rg.exe codex-resources\codex-command-runner.exe codex-resources\codex-windows-sandbox-setup.exe bin\codex-exec-server.exe | 6 6' { "$(Get-CodexPackageFiles -Manifest $M) | $(@(Get-CodexPackageFiles -Manifest (ConvertFrom-CodexPackageManifest -Text $manifestText.Replace('"execServer": "bin/codex-exec-server.exe", ', ''))).Count) $(@(Get-CodexPackageFiles -Manifest $null).Count)" }
Test-Case '入っている package の誤り: 無いファイルを並べる' 'package に codex-path\rg.exe・bin\codex-exec-server.exe が無い' { Get-CodexPackageProblem -Manifest $M -Installed $V -Target $X64 -Missing @('codex-path\rg.exe', 'bin\codex-exec-server.exe') }
Test-Case '入っている package の誤り: codex-package.json の版が codex --version と違う' "codex-package.json の版が $Newer でない ($V)" { Get-CodexPackageProblem -Manifest $M -Installed $Newer -Target $X64 -Missing @() }
Test-Case '入っている package の誤り: 合えば $null' 'True' { $null -eq (Get-CodexPackageProblem -Manifest $M -Installed $V -Target $X64 -Missing @()) }

# ---------------------------------------------------------------------------
# 署名
# ---------------------------------------------------------------------------
Test-Case '署名: OpenAI の Valid な署名なら通す (CA の番号は問わない)' 'True True' { "$($null -eq (Test-CodexSignature -Signature (New-Sig))) $($null -eq (Test-CodexSignature -Signature (New-Sig -IssuerText 'CN=Microsoft ID Verified CS EOC CA 01, O=Microsoft Corporation, C=US')))" }
Test-Case '署名: 読めなければ確かめられない (入れ直さない)' '署名を確かめられない (Get-AuthenticodeSignature が使えない) False' { "$(Test-CodexSignature -Signature $null) $(Test-CodexSignatureRejected -Signature $null)" }
Test-Case '署名: Valid でなければ通さない (入れ直す)' '署名が Valid でない (NotSigned) True' { "$(Test-CodexSignature -Signature (New-Sig -Status 'NotSigned')) $(Test-CodexSignatureRejected -Signature (New-Sig -Status 'NotSigned'))" }
Test-Case '署名: 発行先の一部だけが合っても通さない (CN の重なり)' "発行先が OpenAI ($Publisher) でない (CN=`"OpenAI OpCo, LLC`", CN=evil)" { Test-CodexSignature -Signature (New-Sig -Subject 'CN="OpenAI OpCo, LLC", CN=evil') }
Test-Case '署名: 発行元が Microsoft ID Verified CS の CA でなければ通さない' '発行元が Microsoft ID Verified CS の CA でない (CN=Evil CA, O=Microsoft Corporation, C=US)' { Test-CodexSignature -Signature (New-Sig -IssuerText 'CN=Evil CA, O=Microsoft Corporation, C=US') }

# ---------------------------------------------------------------------------
# 版と、することを決める
# ---------------------------------------------------------------------------
Test-Case 'codex --version の出力から版を拾う' "$V $V $V" { "$(Get-CodexVersionFromOutput -Lines @('', "codex-cli $V")) $(Get-CodexVersionFromOutput -Lines @("codex v$V (abc)")) $(Get-CodexVersionFromOutput -Lines @("codex-cli $V-alpha.2"))" }
Test-Case '版の行が無ければ $null' 'True' { $null -eq (Get-CodexVersionFromOutput -Lines @('error: x', 'codex-cli')) }
Test-Case '入れ替えの向き' 'up down  ' { "$(Get-CodexDirection -Installed $Older -Version $V) $(Get-CodexDirection -Installed $Newer -Version $V) $(Get-CodexDirection -Installed $V -Version $V) $(Get-CodexDirection -Installed 'x' -Version $V)" }

function New-State {
    param([hashtable]$Change = @{})
    $s = [ordered]@{
        Architecture    = 'AMD64'
        Target          = $X64
        Default         = $true
        ExeExists       = $true
        Signature       = (New-Sig)
        Rejected        = $false
        Installed       = $V
        PackageProblem  = $null
        Plan            = 'none'
        Direction       = $null
        Busy            = @()
        PathListed      = $true
        PathResolved    = "$Bin\codex.exe"
        PathKind        = 'ours'
        Legacy          = $null
        LegacyLeftovers = @()
        LegacyBusy      = @()
        LegacyPath      = 0
        MangledPath     = 0
        Elevated        = $false
        Winget          = $true
    }
    foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
    [pscustomobject]$s
}
$missing = @{ ExeExists = $false; Signature = $null; Installed = $null; Plan = 'install'; PathListed = $false; PathResolved = $null; PathKind = 'none' }

Test-Case 'plan: 入っていなければ install' 'install' { Get-CodexPlan -State (New-State $missing) -Version $V }
Test-Case 'plan: 揃っていれば none' 'none' { Get-CodexPlan -State (New-State) -Version $V }
Test-Case 'plan: 版が違えば change (上げも下げも)' 'change change' { "$(Get-CodexPlan -State (New-State @{ Installed = $Older }) -Version $V) $(Get-CodexPlan -State (New-State @{ Installed = $Newer }) -Version $V)" }
Test-Case 'plan: 署名が合わない・版が読めない・package の形が違えば repair' 'repair repair repair' { "$(Get-CodexPlan -State (New-State @{ Rejected = $true; Installed = $null }) -Version $V) $(Get-CodexPlan -State (New-State @{ Installed = $null }) -Version $V) $(Get-CodexPlan -State (New-State @{ PackageProblem = 'x' }) -Version $V)" }

# ---------------------------------------------------------------------------
# PATH
# ---------------------------------------------------------------------------
Test-Case 'PATH の要素: " と前後の空白と末尾の \ を落とし、大文字小文字を区別せずに比べる' 'True True False False' {
    $quoted = ' "' + $Bin.ToUpper() + '\" '
    @(
        (Test-CodexPathEntry -Entry $quoted -Dir $Bin)
        (Test-CodexPathEntry -Entry ($Bin + '\') -Dir ($Bin + '\'))
        (Test-CodexPathEntry -Entry ($Bin + '\x') -Dir $Bin)
        (Test-CodexPathEntry -Entry '' -Dir $Bin)
    )
}
Test-Case 'PATH の要素: %VAR% を展開して比べる' 'True' {
    $saved = [Environment]::GetEnvironmentVariable('CODEX_TEST_LOCAL')
    [Environment]::SetEnvironmentVariable('CODEX_TEST_LOCAL', $Local)
    try { Test-CodexPathEntry -Entry '%CODEX_TEST_LOCAL%\Programs\codex\bin' -Dir $Bin } finally { [Environment]::SetEnvironmentVariable('CODEX_TEST_LOCAL', $saved) }
}
Test-Case 'PATH に足す: 末尾の ; を落として末尾に足す。既にあれば変えない。空なら置くだけ' "C:\a;$Bin|C:\a;$Bin|$Bin" { "$(Get-CodexPathValueWithEntry -Raw 'C:\a;' -Dir $Bin)|$(Get-CodexPathValueWithEntry -Raw "C:\a;$Bin" -Dir $Bin)|$(Get-CodexPathValueWithEntry -Raw '' -Dir $Bin)" }
Test-Case '化けた codex-path の行 (\codex-path) を数える (前後の空白・"・末尾の \ も)' '2' { Get-CodexMangledPathCount -Raw "C:\a;\codex-path; `"\codex-path\`";D:\codex-path" }
Test-Case '前の Install-Codex の codex-path の行と化けた行を抜き、ほかは書き方ごと残す' "%USERPROFILE%\bin;;C:\a;D:\codex-path;" { Get-CodexPathValueWithoutEntries -Raw "%USERPROFILE%\bin;$Legacy\codex-path;;C:\a;\codex-path;D:\codex-path;" -Dirs @("$Legacy\codex-path") }
Test-Case '抜く行を渡さなければ化けた行だけを抜く' 'C:\a' { Get-CodexPathValueWithoutEntries -Raw 'C:\a;\codex-path' -Dirs @() }
Test-Case 'PATH の要素の数を数える' '2 0' { "$(Get-CodexPathEntryCount -Raw "$Legacy\codex-path;C:\a;$Legacy\codex-path\" -Dir "$Legacy\codex-path") $(Get-CodexPathEntryCount -Raw 'C:\a' -Dir $Bin)" }

$files = @("$Npm\codex.cmd", "$Bin\codex.exe", "$Links\codex.exe")
$exists = { param($p) $files -contains $p }
Test-Case 'PATH の前から codex を引く (.exe・.cmd・.bat・.ps1。" と末尾の \ を落とす)' "$Npm\codex.cmd|$Bin\codex.exe|" {
    $first = Resolve-CodexOnPath -PathValue ('C:\a;' + $Npm + ';' + $Bin) -Exists $exists
    $quoted = Resolve-CodexOnPath -PathValue ('"' + $Bin + '\";' + $Npm) -Exists $exists
    $none = Resolve-CodexOnPath -PathValue 'C:\a;;' -Exists $exists
    "$first|$quoted|$none"
}
Test-Case 'PATH の codex の種類: ours・winget (Links と置き場所の下)・other・none' 'ours winget winget other none' {
    @("$Bin\codex.exe", "$Links\codex.exe", "$Legacy\codex.exe", "$Npm\codex.cmd", $null) | ForEach-Object { Get-CodexPathKind -Resolved $_ -BinDir $Bin -LegacyDir $Legacy -LinksDir $Links }
}
Test-Case '前に winget で入れたもの: 記録があれば winget、記録が無くて残っていれば leftover、無ければ $null' 'winget winget leftover leftover True' { "$(Get-CodexLegacyKind -Arp $true -PackageDir $false -Link $false) $(Get-CodexLegacyKind -Arp $true -PackageDir $true -Link $true) $(Get-CodexLegacyKind -Arp $false -PackageDir $true -Link $false) $(Get-CodexLegacyKind -Arp $false -PackageDir $false -Link $true) $($null -eq (Get-CodexLegacyKind -Arp $false -PackageDir $false -Link $false))" }
Test-Case '動いているプロセス: 置き場所の下と名指しのファイル (大文字小文字を区別しない)。隣の名前は当てない' 'True True False False' { "$(Test-CodexBusyEntry -Path "$($Dir.ToUpper())\codex-path\rg.exe" -Dirs @($Dir)) $(Test-CodexBusyEntry -Path "$Links\codex.exe" -Dirs @($Legacy) -Files @("$Links\codex.exe")) $(Test-CodexBusyEntry -Path "$Dir.old\bin\codex.exe" -Dirs @($Dir)) $(Test-CodexBusyEntry -Path '' -Dirs @($Dir))" }

# ---------------------------------------------------------------------------
# 直すこと・終了コード・表・締めの行
# ---------------------------------------------------------------------------
function Get-Summary {
    param($State)
    $p = Get-CodexProblems -State $State
    "$(Get-CodexExitCode -State $State -Problems $p) sync=$(@($p.Sync) -join ',') manual=$(@($p.Manual) -join ',')"
}
Test-Case '揃っていれば 0' '0 sync= manual=' { Get-Summary (New-State) }
Test-Case '入っていなければ 3 (PATH の行は数えない)' '3 sync= manual=' { Get-Summary (New-State $missing) }
Test-Case '版が違えば 1 (揃える)' '1 sync=version manual=' { Get-Summary (New-State @{ Installed = $Older; Plan = 'change'; Direction = 'up' }) }
Test-Case 'ユーザーの PATH に bin が無ければ 1 (揃える)' '1 sync=path manual=' { Get-Summary (New-State @{ PathListed = $false; PathKind = 'none'; PathResolved = $null }) }
Test-Case '前に winget で入れたものがあれば、外す (揃える)' '1 sync=legacy manual=' { Get-Summary (New-State @{ Legacy = 'winget'; LegacyPath = 1; MangledPath = 1 }) }
Test-Case '昇格した会話では、前の winget のものを外せない (※)' '1 sync= manual=elevated' { Get-Summary (New-State @{ Legacy = 'winget'; Elevated = $true; LegacyPath = 1 }) }
Test-Case 'winget が無ければ、前の winget のものを外せない (※)' '1 sync= manual=no-winget' { Get-Summary (New-State @{ Legacy = 'winget'; Winget = $false }) }
Test-Case 'winget の記録の無い残りは消さない (※)。古い PATH の行は抜く' '1 sync=old-path manual=leftover' { Get-Summary (New-State @{ Legacy = 'leftover'; LegacyLeftovers = @($Legacy); MangledPath = 1 }) }
Test-Case '古い PATH の行だけが残っていれば抜く (揃える)' '1 sync=old-path manual=' { Get-Summary (New-State @{ LegacyPath = 2 }) }
Test-Case 'PATH でほかの codex が先なら ※ (入っていなければ 3 のまま)' '1 sync= manual=other / 3 sync= manual=other' { "$(Get-Summary (New-State @{ PathKind = 'other'; PathResolved = "$Npm\codex.cmd" })) / $(Get-Summary (New-State ($missing + @{}) | ForEach-Object { $_.PathKind = 'other'; $_.PathResolved = "$Npm\codex.cmd"; $_ }))" }
Test-Case 'package の無い CPU なら、入っていなくても 1 (※)' '1 sync= manual=arch' { Get-Summary (New-State ($missing + @{}) | ForEach-Object { $_.Target = $null; $_.Architecture = 'x86'; $_ }) }
Test-Case '置き場所が既定でなければ、PATH・前の winget のもの・ほかの codex を見ない' '0 sync= manual=' { Get-Summary (New-State @{ Default = $false; PathListed = $false; Legacy = 'winget'; LegacyPath = 1; PathKind = 'other'; PathResolved = "$Npm\codex.cmd" }) }
Test-Case '入れ替えるのに置き場所の exe が動いていれば止める (入れるとき・揃っているときは止めない)' 'busy  ' {
    $busy = @([pscustomobject]@{ Id = 1; Name = 'codex.exe'; Path = "$Bin\codex.exe" })
    "$(Get-CodexApplyBlocker -State (New-State @{ Plan = 'change'; Busy = $busy })) $(Get-CodexApplyBlocker -State (New-State @{ Plan = 'none'; Busy = $busy })) $(Get-CodexApplyBlocker -State (New-State @{ Plan = 'change' }))"
}

function Get-Rows { param($State) @(Format-CodexState -State $State -Pins $P -Locations $L | ForEach-Object { $_.Text }) }
function Get-Verdict { param($State) @(Format-CodexVerdict -State $State -Problems (Get-CodexProblems -State $State)) -join "`n" }

Test-Case '表: 見出し (runner が読む) と、揃っているときの行' "Codex CLI (GitHub の release の package、$Dir)|  入っている版     : $V (codex --version)|  固定した版       : $V ($X64) → そのまま|  署名             : OpenAI OpCo, LLC (Valid。発行元は Microsoft ID Verified CS の CA)|  package の形     : codex-package.json と同梱の rg・helper がある|  ユーザーの PATH  : $Bin あり|  PATH の codex    : $Bin\codex.exe|  winget の codex  : 無い" { (Get-Rows (New-State)) -join '|' }
Test-Case '表: 入っていなければ、署名と package の行は出さない' "  入っている版     : 入っていない|⚠ 固定した版       : $V ($X64) → 入れる|  ユーザーの PATH  : $Bin 無し → 足す|  PATH の codex    : 見つからない" { (Get-Rows (New-State $missing))[1..4] -join '|' }
Test-Case '表: 上げる・下げる' "⚠ 固定した版       : $V ($X64) → 入れ替える (上げる)|⚠ 固定した版       : $V ($X64) → 入れ替える (下げる)" { "$((Get-Rows (New-State @{ Installed = $Older; Plan = 'change'; Direction = 'up' }))[2])|$((Get-Rows (New-State @{ Installed = $Newer; Plan = 'change'; Direction = 'down' }))[2])" }
Test-Case '表: 署名が合わなければ、版を読まずに入れ直す' "  入っている版     : 不明 (署名が合わないので codex --version を打たない)|⚠ 固定した版       : $V ($X64) → 入れ直す|⚠ 署名             : 署名が Valid でない (HashMismatch) → 入れ直す (動かさない)" {
    $s = New-State @{ Signature = (New-Sig -Status 'HashMismatch'); Rejected = $true; Installed = $null; Plan = 'repair' }
    (Get-Rows $s)[1..3] -join '|'
}
Test-Case '表: package の形が違えば入れ直す' '⚠ package の形     : package に codex-path\rg.exe が無い → 入れ直す' { (Get-Rows (New-State @{ PackageProblem = 'package に codex-path\rg.exe が無い'; Plan = 'repair' }))[4] }
Test-Case '表: 前の winget のものと古い PATH の行' "⚠ winget の codex  : 入っている (OpenAI.Codex の portable) → pin を外して winget uninstall で外す|⚠ 古い PATH の行   : $Legacy\codex-path が 1 行・\codex-path (化けた行) が 2 行 → 取り除く (前の Install-Codex が足したもの)" { (Get-Rows (New-State @{ Legacy = 'winget'; LegacyPath = 1; MangledPath = 2; PathKind = 'winget'; PathResolved = "$Links\codex.exe" }))[-2..-1] -join '|' }
Test-Case '表: 昇格した会話では外さないと出し、※ で打ち直し方を添える' '⚠ winget の codex  : 入っている (OpenAI.Codex の portable) → 外す (昇格した会話では winget が外さない)|※ 昇格していない PowerShell (デスクトップの普通の端末) で Install-Codex を打ち直す (winget 1.30 は、昇格した会話から user スコープの portable を外すのを断る。win/README.md の「Codex CLI」)' { (Get-Rows (New-State @{ Legacy = 'winget'; Elevated = $true }))[-2..-1] -join '|' }
Test-Case '表: PATH でほかの codex が先なら ⚠ と、外し方の ※' "⚠ PATH の codex    : $Npm\codex.cmd (dotfiles のものではない)|※ PATH のずれは Install-Codex では直らない。$Npm の codex を外す (npm の @openai/codex なら npm uninstall -g @openai/codex) か、$Npm をユーザーの PATH から外す (win/README.md の「Codex CLI」)" {
    $r = Get-Rows (New-State @{ PathKind = 'other'; PathResolved = "$Npm\codex.cmd" })
    "$($r[6])|$($r[-1])"
}
Test-Case '表: 入れ替えるのに動いていれば ※ で知らせる' '※ codex.exe など置き場所の exe が 1 個動いている。入れ替えるには、動いている codex (ほかの端末の会話など) を終わらせてから Install-Codex を打ち直す (このスクリプトは止めない)' { (Get-Rows (New-State @{ Installed = $Older; Plan = 'change'; Busy = @([pscustomobject]@{ Id = 1 }) }))[-1] }
Test-Case '表: 置き場所が既定でなければ、PATH に触らないと出し、前の winget のものの行は出さない' "  ユーザーの PATH  : 触らない (置き場所が既定でない)|  PATH の codex    : 見つからない" { (Get-Rows (New-State @{ Default = $false; PathKind = 'none'; PathResolved = $null; Legacy = 'winget' }))[-2..-1] -join '|' }

Test-Case '締めの行: 揃っていれば何も出さない' '' { Get-Verdict (New-State) }
Test-Case '締めの行: 入っていなければ Install-Codex で入れる' '⚠️ Codex CLI が入っていない → Install-Codex で入れる ⚠️' { Get-Verdict (New-State $missing) }
Test-Case '締めの行: Install-Codex で直るものがあれば Install-Codex で揃える' '⚠️ Codex CLI が固定した版・置き場所と揃っていない → Install-Codex で揃える ⚠️' { Get-Verdict (New-State @{ Legacy = 'winget' }) }
Test-Case '締めの行: 人が直すものは ※ の手順で直す (揃える行と並べる)' "⚠️ Codex CLI が固定した版・置き場所と揃っていない → Install-Codex で揃える ⚠️`n⚠️ PATH で dotfiles の codex より先に別の codex が引かれる → ※ の手順で直す ⚠️" { Get-Verdict (New-State @{ Installed = $Older; Plan = 'change'; PathKind = 'other'; PathResolved = "$Npm\codex.cmd" }) }
Test-Case '締めの行: 昇格・winget が無い・記録の無い残り' "⚠️ 昇格した PowerShell では winget が前の Codex CLI (OpenAI.Codex) を外せない → ※ の手順で直す ⚠️|⚠️ winget が見つからず、前に winget で入れた Codex CLI (OpenAI.Codex) を外せない → ※ の手順で直す ⚠️|⚠️ 前に winget で入れた Codex CLI の残りがある → ※ の手順で直す ⚠️" { "$(Get-Verdict (New-State @{ Legacy = 'winget'; Elevated = $true }))|$(Get-Verdict (New-State @{ Legacy = 'winget'; Winget = $false }))|$(Get-Verdict (New-State @{ Legacy = 'leftover'; LegacyLeftovers = @($Legacy) }))" }
Test-Case '締めの行: package の無い CPU なら ※ だけ' '⚠️ この PC の CPU (x86) に合う Codex CLI の package が無い → ※ の手順で直す ⚠️' { Get-Verdict (New-State ($missing + @{}) | ForEach-Object { $_.Target = $null; $_.Architecture = 'x86'; $_ }) }

# ---------------------------------------------------------------------------
# 流れ (Invoke-InstallCodex)。状態を読む・入れる・PATH・前の winget のものを外す口を偽物にして、呼んだものと終了コードを見る
# ---------------------------------------------------------------------------
# 本物の Install-CodexPackage は、下の「置き場所の入れ替え」で戻して使う
$RealInstallCodexPackage = ${function:Install-CodexPackage}
function Get-CodexState { $script:Calls.Add('state'); $script:States.Dequeue() }
function Write-CodexState { }
function Get-CodexDownloadBlocker { $script:Blocker }
function Install-CodexPackage {
    $script:Calls.Add('install')
    if ($script:InstallLocked) { throw (New-CodexLockedError -Message '置き場所 D:\t\codex を入れ替えられない (D:\t\codex.new の名前を codex に変えることが 30 秒のあいだ 121 回断られた: Access denied)。前の版のまま') }
    if ($script:InstallFails) { throw 'curl.exe の終了コード 6' }
}
function Add-CodexUserPath { $script:Calls.Add('path') }
function Remove-CodexLegacyWinget { $script:Calls.Add('legacy'); $true }
function Remove-CodexUserPathEntries { $script:Calls.Add('old-path'); 0 }

function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [switch]$IfMissing, [switch]$InstallFails, [switch]$InstallLocked, [string]$Blocker, $Locations = $L)
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:InstallFails = [bool]$InstallFails
    $script:InstallLocked = [bool]$InstallLocked
    $script:Blocker = if ($Blocker) { $Blocker } else { $null }
    $savedArch = $env:PROCESSOR_ARCHITECTURE
    $savedArch6432 = $env:PROCESSOR_ARCHITEW6432
    $env:PROCESSOR_ARCHITECTURE = 'AMD64'
    $env:PROCESSOR_ARCHITEW6432 = $null
    try {
        $text = @(Invoke-InstallCodex -Check:$Check -IfMissing:$IfMissing -Pins $P -Locations $Locations 6>&1 | ForEach-Object { "$_" })
    } finally {
        $env:PROCESSOR_ARCHITECTURE = $savedArch
        $env:PROCESSOR_ARCHITEW6432 = $savedArch6432
    }
    # 終了コードは出力の最後の値 (Write-Host の行は情報の流れから混ざる)
    [pscustomobject]@{ Code = $text[-1]; Calls = ($script:Calls -join ' '); Text = ($text -join "`n") }
}
$okState = New-State
$installState = New-State $missing
$changeState = New-State @{ Installed = $Older; Plan = 'change'; Direction = 'up' }

Test-Case '-Check は何も変えずに終了コードを返す' '3 state' { $r = Invoke-Flow -States @($installState) -Check; "$($r.Code) $($r.Calls)" }
Test-Case '-Check は揃っていれば 0 と「揃っている」' '0 state True' { $r = Invoke-Flow -States @($okState) -Check; "$($r.Code) $($r.Calls) $($r.Text -like '*揃っている (固定した版・ユーザーの PATH)*')" }
Test-Case '-IfMissing は入っていれば入れ替えない (-Check と同じ)' '1 state' { $r = Invoke-Flow -States @($changeState) -IfMissing; "$($r.Code) $($r.Calls)" }
Test-Case '-IfMissing は入っていなければ入れ、PATH を足して、読み直す' '0 state install path state' { $r = Invoke-Flow -States @($installState, $okState) -IfMissing; "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 版が違えば入れ替えて PATH を確かめる' '0 state install path state' { $r = Invoke-Flow -States @($changeState, $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 揃っていれば何もしない' '0 state' { $r = Invoke-Flow -States @($okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: PATH だけなら入れずに足す' '0 state path state' { $r = Invoke-Flow -States @((New-State @{ PathListed = $false }), $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 前の winget のものがあれば、入れた後に外す' '0 state path legacy state' { $r = Invoke-Flow -States @((New-State @{ Legacy = 'winget'; LegacyPath = 1 }), $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 入っていなくて前の winget のものがあれば、入れてから外す' '0 state install path legacy state' { $r = Invoke-Flow -States @((New-State ($missing + @{ Legacy = 'winget' })), $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 古い PATH の行だけなら抜く' '0 state path old-path state' { $r = Invoke-Flow -States @((New-State @{ MangledPath = 1 }), $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 昇格した会話では前の winget のものに触らず、直せるものが無いと出す' '1 state True' { $r = Invoke-Flow -States @((New-State @{ Legacy = 'winget'; Elevated = $true })); "$($r.Code) $($r.Calls) $($r.Text -like '*Install-Codex で直せるものは無い*')" }
Test-Case '揃える: 入れ替えるのに動いていれば、何も変えずに止める' '1 state True' { $r = Invoke-Flow -States @((New-State @{ Installed = $Older; Plan = 'change'; Busy = @([pscustomobject]@{ Id = 7; Path = "$Bin\codex.exe" }) })); "$($r.Code) $($r.Calls) $($r.Text -like '*7  C:\Users\u\AppData\Local\Programs\codex\bin\codex.exe*')" }
Test-Case '揃える: curl.exe か tar.exe が無ければ入れない' '1 state True' { $r = Invoke-Flow -States @($installState) -Blocker 'curl.exe と System32\tar.exe が要る'; "$($r.Code) $($r.Calls) $($r.Text -like '*入れられない: curl.exe*')" }
Test-Case '揃える: 落とせなければ止め、打ち直し方を出す (PATH にも触らない)' '1 state install True' { $r = Invoke-Flow -States @($installState) -InstallFails; "$($r.Code) $($r.Calls) $($r.Text -like '*ネットワークを確かめて Install-Codex を打ち直す*')" }
Test-Case '揃える: 置き場所のファイルが使われていて入れ替えられなければ、ネットワークでなく、待つ・閉じる直し方を出す' '1 state install True False' {
    $r = Invoke-Flow -States @($changeState) -InstallLocked
    "$($r.Code) $($r.Calls) $($r.Text -like '*しばらく待って Install-Codex を打ち直す。続くなら、codex と置き場所を開いているものを閉じてから打ち直す*') $($r.Text -like '*ネットワーク*')"
}
Test-Case '揃える: 読み直してまだ揃っていなければ 1' '1 state install path state' { $r = Invoke-Flow -States @($installState, (New-State @{ PathKind = 'other'; PathResolved = "$Npm\codex.cmd" })); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 置き場所が既定でなければ PATH と前の winget のものに触らない' '0 state install state' {
    $t = Get-CodexLocations -InstallDir 'D:\t\codex' -LocalAppData $Local
    $r = Invoke-Flow -States @((New-State ($missing + @{ Default = $false; Legacy = 'winget' })), (New-State @{ Default = $false })) -Locations $t
    "$($r.Code) $($r.Calls)"
}

# ---------------------------------------------------------------------------
# 展開した package の確かめ (Assert-CodexPackage)。一時ディレクトリに package の形を作り、署名と版の口を偽物にする
# ---------------------------------------------------------------------------
function Get-CodexSignature { param([string]$Path) if ($script:BadSig -and $Path.EndsWith($script:BadSig)) { New-Sig -Status 'NotSigned' } else { New-Sig } }
function Get-CodexExeVersion { param([string]$Exe, [int]$TimeoutMs) $script:Timeouts.Add("$TimeoutMs"); if ($script:Reads.Count -gt 0) { $script:Reads.Dequeue() } else { $null } }
function Wait-CodexRetry { $script:Waits++ }

$Pkg = Join-Path ([IO.Path]::GetTempPath()) "install-codex-test-$PID"
function New-Package {
    param([string]$Manifest = $manifestText, [string[]]$Skip = @())
    if (Test-Path -LiteralPath $Pkg) { Remove-Item -LiteralPath $Pkg -Recurse -Force }
    foreach ($rel in @('bin\codex.exe', 'bin\codex-code-mode-host.exe', 'bin\codex-exec-server.exe', 'codex-path\rg.exe', 'codex-resources\codex-command-runner.exe', 'codex-resources\codex-windows-sandbox-setup.exe')) {
        if ($Skip -contains $rel) { continue }
        $path = Join-CodexPath -Root $Pkg -Relative $rel
        New-Item -ItemType Directory -Force (Split-Path -Parent $path) | Out-Null
        [IO.File]::WriteAllText($path, 'x')
    }
    [IO.File]::WriteAllText((Join-Path $Pkg 'codex-package.json'), $Manifest)
}
function Invoke-Assert {
    param([object[]]$Reads, [string]$Manifest = $manifestText, [string[]]$Skip = @(), [string]$BadSig = '')
    New-Package -Manifest $Manifest -Skip $Skip
    $script:Timeouts = [System.Collections.Generic.List[string]]::new()
    $script:Waits = 0
    $script:BadSig = $BadSig
    $script:Reads = [System.Collections.Generic.Queue[object]]::new()
    foreach ($r in $Reads) { $script:Reads.Enqueue($r) }
    $result = try { $null = Assert-CodexPackage -Dir $Pkg -Version $V -Target $X64 6>&1; 'ok' } catch { $_.Exception.Message }
    "$result | $($script:Timeouts -join ',') | $($script:Waits)"
}
Test-Case '展開した package: 形と署名と版が合えば通す (版を 1 回で読めれば読み直さない)' 'ok | 10000 | 0' { Invoke-Assert -Reads @($V) }
Test-Case '展開した package: 版を初めは読めず、読み直して読めれば通す (待つ時間を延ばす)' 'ok | 10000,30000 | 1' { Invoke-Assert -Reads @($null, $V) }
Test-Case '展開した package: 3 回とも版を読めなければ入れない' '落とした codex.exe の版を読めない (codex.exe --version が 60 秒までに答えない・起こせない)。入れない | 10000,30000,60000 | 2' { Invoke-Assert -Reads @($null, $null, $null) }
Test-Case '展開した package: 違う版は読み直さずに入れない' "落とした codex.exe の版が $Newer で、固定した版 $V と違う。入れない | 10000 | 0" { Invoke-Assert -Reads @($Newer) }
Test-Case '展開した package: codex-package.json の target が違えば、署名も版も見ずに入れない' "落とした package の codex-package.json の target が $X64 でない ($Arm)。入れない |  | 0" { Invoke-Assert -Reads @($V) -Manifest $manifestText.Replace($X64, $Arm) }
Test-Case '展開した package: 無ければならないファイルが無ければ入れない' '落とした package に codex-path\rg.exe が無い。入れない |  | 0' { Invoke-Assert -Reads @($V) -Skip @('codex-path\rg.exe') }
Test-Case '展開した package: codex-resources の exe の署名が合わなければ入れない' '落とした codex-command-runner.exe の 署名が Valid でない (NotSigned)。入れない |  | 0' { Invoke-Assert -Reads @($V) -BadSig 'codex-command-runner.exe' }
Remove-Item -LiteralPath $Pkg -Recurse -Force -ErrorAction SilentlyContinue
Test-Case '\ で区切った相対パスを、その OS の区切りでつなぐ' 'True' { (Join-CodexPath -Root 'r' -Relative 'bin\codex.exe') -eq (Join-Path (Join-Path 'r' 'bin') 'codex.exe') }

# ---------------------------------------------------------------------------
# 名前を変える・消すのが一時的に断られたときの打ち直し (Invoke-CodexIoRetry)。待つ口を偽物にして、打った回数と待った回数を見る
# ---------------------------------------------------------------------------
function Wait-CodexIoRetry { param([int]$Milliseconds) $script:IoWaits++ }
$Denied = [IO.IOException]::new('Access to the path is denied.', -2147024891)        # 0x80070005 (ERROR_ACCESS_DENIED。Directory.Move がフォルダで投げる形)
$Sharing = [IO.IOException]::new('The process cannot access the file.', -2147024864)  # 0x80070020 (ERROR_SHARING_VIOLATION)
$AlreadyExists = [IO.IOException]::new('Cannot create a file when that file already exists.', -2147024713)  # 0x800700B7

function Invoke-Retry {
    param([int]$Fail, $Exception = $Denied)
    $script:IoWaits = 0
    $script:Tries = 0
    $script:FailTimes = $Fail
    $script:FailWith = $Exception
    $result = try {
        Invoke-CodexIoRetry -What 'x の名前を y に変える' -Action { $script:Tries++; if ($script:Tries -le $script:FailTimes) { throw $script:FailWith } } 6>&1 | Out-Null
        'ok'
    } catch {
        "$(Test-CodexLockedError -Exception $_.Exception) $($_.Exception.Message)"
    }
    "$result | $($script:Tries) | $($script:IoWaits)"
}
Test-Case '打ち直し: 断られるのは、アクセス拒否・共有違反・UnauthorizedAccess (.NET のメソッドの包みの内側も)' 'True True True True' {
    "$(Test-CodexTransientIoError -Exception $Denied) $(Test-CodexTransientIoError -Exception $Sharing) $(Test-CodexTransientIoError -Exception ([UnauthorizedAccessException]::new('x'))) $(Test-CodexTransientIoError -Exception ([Management.Automation.MethodInvocationException]::new('Exception calling "Move"', $Denied)))"
}
Test-Case '打ち直し: 置き先がある・見つからない・IO でない失敗は打ち直さない' 'False False False' {
    "$(Test-CodexTransientIoError -Exception $AlreadyExists) $(Test-CodexTransientIoError -Exception ([IO.DirectoryNotFoundException]::new('x'))) $(Test-CodexTransientIoError -Exception ([Management.Automation.RuntimeException]::new('x')))"
}
Test-Case '打ち直し: 1 回で通れば待たない' 'ok | 1 | 0' { Invoke-Retry -Fail 0 }
Test-Case '打ち直し: 何度か断られてから通れば、断られた回数だけ待って通る' 'ok | 4 | 3' { Invoke-Retry -Fail 3 }
Test-Case '打ち直し: 共有違反も打ち直す' 'ok | 3 | 2' { Invoke-Retry -Fail 2 -Exception $Sharing }
Test-Case '打ち直し: 上限 (250 ms ずつ 30 秒) まで断られれば、ロックの印を付けて止める' 'True x の名前を y に変えることが 30 秒のあいだ 121 回断られた: Access to the path is denied. | 121 | 120' { Invoke-Retry -Fail 1000 }
Test-Case '打ち直し: 一時的でない失敗は打ち直さず、ロックの印も付けない' 'False Cannot create a file when that file already exists. | 1 | 0' { Invoke-Retry -Fail 1000 -Exception $AlreadyExists }

# ---------------------------------------------------------------------------
# 置き場所の入れ替え (Install-CodexPackage)。一時ディレクトリの本物のフォルダで流し、落とす・照らす・展開する・確かめる口と、名前を変える 1 回
# (Move-CodexDirectoryOnce) を偽物にする。名前を変える 1 回は、元のフォルダの名前ごとに決めた回数だけアクセス拒否で断る
# ---------------------------------------------------------------------------
${function:Install-CodexPackage} = $RealInstallCodexPackage
function Save-CodexDownload { param([string]$Url, [string]$OutFile) [IO.File]::WriteAllText($OutFile, 'tgz') }
function Assert-CodexSha256 { }
function Assert-CodexPackage { }
function Invoke-CodexNative {
    param([string]$FilePath, [string[]]$Arguments)
    [IO.File]::WriteAllText((Join-Path $Arguments[3] 'marker'), 'new')
    [pscustomobject]@{ ExitCode = 0; Lines = @() }
}
function Move-CodexDirectoryOnce {
    param([string]$Path, [string]$Destination)
    $leaf = Split-Path -Leaf $Path
    $script:MoveCalls.Add($leaf)
    if ($script:DenyMoves.ContainsKey($leaf) -and ($script:DenyMoves[$leaf] -gt 0)) {
        $script:DenyMoves[$leaf]--
        # $script: で読む (素の名前は、呼ぶ側の関数の同じ名前の変数を先に引く。変数の名前は大文字小文字を区別しない)
        throw $script:Denied
    }
    [IO.Directory]::Move($Path, $Destination)
}

$SwapRoot = Join-Path ([IO.Path]::GetTempPath()) "install-codex-swap-test-$PID"
function Invoke-Swap {
    param([hashtable]$Deny = @{}, [switch]$NoPrevious)
    if (Test-Path -LiteralPath $SwapRoot) { Remove-Item -LiteralPath $SwapRoot -Recurse -Force }
    $dir = Join-Path $SwapRoot 'codex'
    if (-not $NoPrevious) {
        New-Item -ItemType Directory -Force $dir | Out-Null
        [IO.File]::WriteAllText((Join-Path $dir 'marker'), 'old')
    }
    $script:DenyMoves = @{} + $Deny
    $script:MoveCalls = [System.Collections.Generic.List[string]]::new()
    $script:IoWaits = 0
    $locations = Get-CodexLocations -InstallDir $dir -LocalAppData $Local
    $result = try {
        Install-CodexPackage -Pins $P -Target $X64 -Locations $locations -Tar 'tar.exe' 6>&1 | Out-Null
        'ok'
    } catch {
        "$(Test-CodexLockedError -Exception $_.Exception) $($_.Exception.Message.Replace($SwapRoot, '<root>'))"
    }
    $marker = Join-Path $dir 'marker'
    $now = if (Test-Path -LiteralPath $marker) { [IO.File]::ReadAllText($marker) } else { '-' }
    $oldMarker = Join-Path "$dir.old" 'marker'
    $oldNow = if (Test-Path -LiteralPath $oldMarker) { [IO.File]::ReadAllText($oldMarker) } else { '-' }
    "$result | codex=$now codex.old=$oldNow codex.new=$(Test-Path -LiteralPath "$dir.new") | waits=$($script:IoWaits)"
}
Test-Case '入れ替え: 断られなければ、前の版を退けて入れ、退けたものを消す' 'ok | codex=new codex.old=- codex.new=False | waits=0' { Invoke-Swap }
Test-Case '入れ替え: codex.new の名前を変えるのが何度か拒否されてから通れば、入れる (--version の直後の走査)' 'ok | codex=new codex.old=- codex.new=False | waits=3' { Invoke-Swap -Deny @{ 'codex.new' = 3 } }
Test-Case '入れ替え: 前の版を退けるのが何度か拒否されてから通れば、入れる' 'ok | codex=new codex.old=- codex.new=False | waits=2' { Invoke-Swap -Deny @{ 'codex' = 2 } }
Test-Case '入れ替え: codex.new が上限まで拒否されれば、前の版を戻し、ロックの印を付けて止める' 'True 置き場所 <root>/codex を入れ替えられない (<root>/codex.new の名前を codex に変えることが 30 秒のあいだ 121 回断られた: Access to the path is denied.)。前の版のまま | codex=old codex.old=- codex.new=False | waits=120' {
    (Invoke-Swap -Deny @{ 'codex.new' = 1000 }).Replace('\', '/')
}
Test-Case '入れ替え: 入っていなくて codex.new が上限まで拒否されれば、入れていないと出す' 'True 置き場所 <root>/codex を入れ替えられない (<root>/codex.new の名前を codex に変えることが 30 秒のあいだ 121 回断られた: Access to the path is denied.)。入れていない | codex=- codex.old=- codex.new=False | waits=120' {
    (Invoke-Swap -Deny @{ 'codex.new' = 1000 } -NoPrevious).Replace('\', '/')
}
Test-Case '入れ替え: 前の版も戻せなければ、そう出す (codex.old に残る)' 'True …。前の版を <root>/codex.old から戻せなかった (Install-Codex を打ち直すと入れ直す) | codex=- codex.old=old codex.new=False | waits=240' {
    $r = (Invoke-Swap -Deny @{ 'codex.new' = 1000; 'codex.old' = 1000 }).Replace('\', '/')
    $r -replace '^True 置き場所 .*?\)。', 'True …。'
}
Remove-Item -LiteralPath $SwapRoot -Recurse -Force -ErrorAction SilentlyContinue

# ---------------------------------------------------------------------------
# script の字
# ---------------------------------------------------------------------------
$scriptText = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'Install-Codex.ps1') -Raw
Test-Case 'UAC で昇格しない (RunAs を使わない) し、遠くの script を流さない (irm・iex・Invoke-Expression を使わない)' 'False False False' { "$($scriptText -match 'RunAs') $($scriptText -match '\b(irm|iex)\b') $($scriptText -match 'Invoke-Expression')" }

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
