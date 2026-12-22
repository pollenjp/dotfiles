# win/claude-code/Install-ClaudeCode.ps1 (Claude Code を GitHub の release の zip から固定した版で入れる・揃える) のテスト。
# Pester は使わない。落とす・展開する・署名を読む・PATH とプロセスとレジストリと settings.json を読む本物の部分は、実機で -Check と、置き場所を
# 一時ディレクトリに向けた本番 (-InstallDir) を打って確かめる (win/README.md の「Claude Code」)。ここは副作用の無い関数と、流れ (偽物に差し替えて)
# を確かめる。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/claude-code/Install-ClaudeCode.Tests.ps1
#
# ## 確かめること
#
#   - arch (32 bit の PowerShell では PROCESSOR_ARCHITEW6432) から target を決める (x64 と arm64 だけ)。置き場所は %LOCALAPPDATA%\Programs\claude-code
#     で、claude.exe はその直下
#   - 固定した版のファイル (claude-code-releases.json) の版と target の sha256 を読み、書き方の誤りを見る。repo の nix/pkgs/claude-code/releases.json
#     が Windows の 2 つの target で読める。win/manifest.toml は、その写しを配った ps1 の隣へ、ps1 が読む名前で配る
#   - zip の URL
#   - 署名: Valid で、発行先が Anthropic, PBC の頭 (CN・O・L・S・C) とちょうど同じか、その後ろに「, 」で EV の属性が続き、発行元が DigiCert の
#     Code Signing の CA のときだけ通す (CN の重なり・所在地の違い・頭の続きの違いは通さない)。読めないだけなら入れ直さない
#   - claude --version の出力から版を拾う ((Claude Code) の付く X.Y.Z の行だけ)。することを決める (install・repair・change・none) と入れ替えの向き
#   - PATH: 要素の比べ方 (%VAR%・"・末尾の \)・末尾に足す・PATH で引かれる claude の種類 (ours・winget・other・none)
#   - 前に winget で入れたもの (記録があれば winget、無ければ leftover)・動いているプロセスの見分け
#   - 自動更新: DISABLE_AUTOUPDATER か DISABLE_UPDATES が '1'・'true' の所 (settings.json の env・ユーザー・マシンの環境変数) を見る。settings.json が
#     読めなくても止まらない
#   - 直すこと (Install-ClaudeCode で直るものと ※ の手順のもの)・終了コード・状態の表の行・締めの行 (Windows の runner が読む字)。置き場所が
#     既定でなければ PATH・前の winget のもの・自動更新を見ない
#   - 流れ: -Check と -IfMissing (入っているとき) は何も変えない。入れる・入れ替えるときは zip を置き、PATH を足し、前の winget のものを外す。
#     動いている claude・落とせない・直せるものが無いときは止まる。置き場所のファイルが使われていて入れ替えられなければ、ネットワークでなく、
#     待つ・閉じる直し方を出す
#   - 展開した zip の確かめ (claude.exe があるか・署名・版。版が読めなければ待つ時間を延ばして読み直す)
#   - 名前を変える・消すのが一時的に断られたとき (アクセス拒否・共有違反) だけ、上限まで打ち直す。置き場所の入れ替えは、一時ディレクトリの
#     本物のフォルダで流す (何度か拒否されてから通る・上限まで拒否されて前の版を戻す・前の版も戻せない)
#   - script は UAC で昇格しない (RunAs を使わない) し、遠くの script を流さない (irm・iex を使わない)。winget の portable の道具の共通の枠は使わない
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-ClaudeCode.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-ClaudeCode.ps1')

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

$V = '2.1.354'
$Older = '2.1.332'
$Newer = '2.1.360'
$X64 = 'win32-x64'
$Arm = 'win32-arm64'
$Sha = 'ab' * 32
$Local = 'C:\Users\u\AppData\Local'
$UserHome = 'C:\Users\u'
$L = Get-ClaudeCodeLocations -InstallDir '' -LocalAppData $Local -UserProfile $UserHome
$Dir = "$Local\Programs\claude-code"
$Exe = "$Dir\claude.exe"
$Legacy = "$Local\Microsoft\WinGet\Packages\Anthropic.ClaudeCode_Microsoft.Winget.Source_8wekyb3d8bbwe"
$Links = "$Local\Microsoft\WinGet\Links"
$Native = "$UserHome\.local\bin"
$Npm = 'C:\Users\u\AppData\Roaming\npm'
$Settings = "$UserHome\.claude\settings.json"
$Publisher = 'CN="Anthropic, PBC", O="Anthropic, PBC", L=San Francisco, S=California, C=US'
# Windows の Get-AuthenticodeSignature が出す見込みの、EV の証明書の発行先の全体 (Install-ClaudeCode.ps1 の $ClaudeCodePublisher の注釈)
$EvSubject = "$Publisher, SERIALNUMBER=4860621, OID.2.5.4.15=Private Organization, OID.1.3.6.1.4.1.311.60.2.1.2=Delaware, OID.1.3.6.1.4.1.311.60.2.1.3=US"
$Issuer = 'CN=DigiCert Trusted G4 Code Signing RSA4096 SHA384 2021 CA1, O="DigiCert, Inc.", C=US'
$Stopped = "$Settings の env の DISABLE_AUTOUPDATER"

function New-Sig {
    param([string]$Status = 'Valid', [string]$Subject = $EvSubject, [string]$IssuerText = $Issuer)
    [pscustomobject]@{ Status = $Status; Subject = $Subject; Issuer = $IssuerText }
}

# ---------------------------------------------------------------------------
# arch と target・置き場所
# ---------------------------------------------------------------------------
Test-Case '32 bit の PowerShell からは PROCESSOR_ARCHITEW6432 を見る' 'ARM64 AMD64' { "$(Get-ClaudeCodeArchitecture -Architecture 'x86' -Architecture6432 'ARM64') $(Get-ClaudeCodeArchitecture -Architecture 'AMD64' -Architecture6432 '')" }
Test-Case 'target は x64 と arm64 だけ (ほかは $null)' "$X64|$Arm|" { "$(Get-ClaudeCodeTarget -Architecture 'AMD64')|$(Get-ClaudeCodeTarget -Architecture 'ARM64')|$(Get-ClaudeCodeTarget -Architecture 'x86')" }
Test-Case 'Locations: 既定は %LOCALAPPDATA%\Programs\claude-code で、claude.exe はその直下 (そのディレクトリを PATH に足す)' "$Dir|$Exe|True|$Legacy|$Links|$Links\claude.exe|$Settings" { "$($L.InstallDir)|$($L.Exe)|$($L.Default)|$($L.LegacyDir)|$($L.LinksDir)|$($L.LegacyLink)|$($L.Settings)" }
Test-Case 'Locations: 置き場所を名指しすれば既定でない (末尾の \ は落とす。既定と大文字小文字だけ違えば既定)' 'D:\t\claude-code|False|True' { "$((Get-ClaudeCodeLocations -InstallDir 'D:\t\claude-code\' -LocalAppData $Local -UserProfile $UserHome).InstallDir)|$((Get-ClaudeCodeLocations -InstallDir 'D:\t\claude-code' -LocalAppData $Local -UserProfile $UserHome).Default)|$((Get-ClaudeCodeLocations -InstallDir "$Local\PROGRAMS\Claude-Code" -LocalAppData $Local -UserProfile $UserHome).Default)" }
Test-Case 'Locations: native の installer の置き場所 (%USERPROFILE%\.local\bin) にはしない' 'False' { $L.InstallDir.StartsWith("$UserHome\.local", [StringComparison]::OrdinalIgnoreCase) }

# ---------------------------------------------------------------------------
# 固定した版のファイル
# ---------------------------------------------------------------------------
$goodJson = "{`"comment`": `"c`", `"version`": `"$V`", `"sha256`": {`"$X64`": `"$Sha`", `"$Arm`": `"$('cd' * 32)`", `"linux-x64`": `"$('ef' * 32)`"}}"
$P = ConvertFrom-ClaudeCodeReleases -Text $goodJson
Test-Case '版と target ごとの sha256 を読む' "$V|$Sha|$('cd' * 32)|$X64,$Arm,linux-x64" { "$($P.Version)|$($P.Sha256[$X64])|$($P.Sha256[$Arm])|$(@($P.Sha256.Keys) -join ',')" }
Test-Case '正しい書き方なら誤りは無い' '' { "$(Test-ClaudeCodePins -Pins $P -Target $X64)" }
Test-Case '版の形でなければ誤り' 'version が版の形 (例 2.1.354) でない: 2.1' { Test-ClaudeCodePins -Pins (ConvertFrom-ClaudeCodeReleases -Text "{`"version`": `"2.1`", `"sha256`": {`"$X64`": `"$Sha`"}}") -Target $X64 }
Test-Case '版の後ろに続きがあれば誤り' 'version が版の形 (例 2.1.354) でない: 2.1.354-beta' { Test-ClaudeCodePins -Pins (ConvertFrom-ClaudeCodeReleases -Text "{`"version`": `"2.1.354-beta`", `"sha256`": {`"$X64`": `"$Sha`"}}") -Target $X64 }
Test-Case 'この PC の target の sha256 が無ければ誤り' "sha256 の $Arm が 64 桁の小文字の hex でない: " { Test-ClaudeCodePins -Pins (ConvertFrom-ClaudeCodeReleases -Text "{`"version`": `"$V`", `"sha256`": {`"$X64`": `"$Sha`"}}") -Target $Arm }
Test-Case '大文字の hex は誤り' "sha256 の $X64 が 64 桁の小文字の hex でない: $($Sha.ToUpper())" { Test-ClaudeCodePins -Pins (ConvertFrom-ClaudeCodeReleases -Text "{`"version`": `"$V`", `"sha256`": {`"$X64`": `"$($Sha.ToUpper())`"}}") -Target $X64 }
Test-Case 'sha256 が表でなければ、どの target も無い' "sha256 の $X64 が 64 桁の小文字の hex でない: " { Test-ClaudeCodePins -Pins (ConvertFrom-ClaudeCodeReleases -Text "{`"version`": `"$V`", `"sha256`": `"$Sha`"}") -Target $X64 }
Test-Case 'target が無ければ (zip の無い arch) 版だけを見る' 'True' { $pins = ConvertFrom-ClaudeCodeReleases -Text ('{"version": "' + $V + '"}'); $null -eq (Test-ClaudeCodePins -Pins $pins -Target '') }
Test-Case 'JSON でなければ例外 (本体は確かめられないとして 2 で終える)' 'throw' { try { $null = ConvertFrom-ClaudeCodeReleases -Text 'not json'; 'no' } catch { 'throw' } }
Test-Case 'repo の nix/pkgs/claude-code/releases.json は、Windows の 2 つの target で読める' 'ok' {
    $file = Join-Path (Join-Path (Join-Path (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'nix') 'pkgs') 'claude-code') 'releases.json'
    $pins = ConvertFrom-ClaudeCodeReleases -Text ([IO.File]::ReadAllText($file))
    $bad = "$(Test-ClaudeCodePins -Pins $pins -Target $X64)$(Test-ClaudeCodePins -Pins $pins -Target $Arm)"
    if ($bad) { $bad } else { 'ok' }
}
Test-Case 'zip の URL は release (tag v<版>) の claude-<target>.zip' "https://github.com/anthropics/claude-code/releases/download/v$V/claude-$X64.zip" { Get-ClaudeCodeZipUrl -Version $V -Target $X64 }
Test-Case '固定した版のファイルは -ReleasesFile が先' 'C:\x\r.json' { Resolve-ClaudeCodeReleasesFile -ReleasesFile 'C:\x\r.json' -ScriptRoot $PSScriptRoot }
Test-Case 'win/manifest.toml は repo の releases.json を、配った Install-ClaudeCode.ps1 の隣へ、ps1 が読む名前で配る' 'True True' {
    $manifest = [IO.File]::ReadAllText((Join-Path (Split-Path -Parent $PSScriptRoot) 'manifest.toml'))
    $dstOf = {
        param([string]$Src)
        $m = [regex]::Match($manifest, '(?m)^src = "' + [regex]::Escape($Src) + '"\r?\ndst = "(?<dst>[^"]+)"')
        if ($m.Success) { $m.Groups['dst'].Value } else { '' }
    }
    $releases = & $dstOf 'pkgs/claude-code/releases.json'
    $ps1 = & $dstOf 'claude-code/Install-ClaudeCode.ps1'
    $cut = { param([string]$Path) $i = $Path.LastIndexOf('/'); if ($i -ge 0) { $Path.Substring(0, $i) } else { '' } }
    "$($releases.EndsWith("/$ClaudeCodeReleasesFileName")) $(($releases -ne '') -and ((& $cut $releases) -eq (& $cut $ps1)))"
}
Test-Case 'clone の win\claude-code\ から打てば、隣に無いので clone の nix/pkgs/claude-code/releases.json を読む' 'True' { (Resolve-ClaudeCodeReleasesFile -ReleasesFile '' -ScriptRoot $PSScriptRoot) -eq (Join-Path (Join-Path (Join-Path (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'nix') 'pkgs') 'claude-code') 'releases.json') }

# ---------------------------------------------------------------------------
# 署名
# ---------------------------------------------------------------------------
Test-Case '署名: EV の発行先の全体と、頭だけの発行先は通す (CA の年と番号は問わない)' 'True True True' {
    "$($null -eq (Test-ClaudeCodeSignature -Signature (New-Sig))) $($null -eq (Test-ClaudeCodeSignature -Signature (New-Sig -Subject $Publisher))) $($null -eq (Test-ClaudeCodeSignature -Signature (New-Sig -IssuerText 'CN=DigiCert Trusted G4 Code Signing RSA4096 SHA384 2025 CA2, O="DigiCert, Inc.", C=US')))"
}
Test-Case '署名: 読めなければ確かめられない (入れ直さない)' '署名を確かめられない (Get-AuthenticodeSignature が使えない) False' { "$(Test-ClaudeCodeSignature -Signature $null) $(Test-ClaudeCodeSignatureRejected -Signature $null)" }
Test-Case '署名: Valid でなければ通さない (入れ直す)' '署名が Valid でない (NotSigned) True' { "$(Test-ClaudeCodeSignature -Signature (New-Sig -Status 'NotSigned')) $(Test-ClaudeCodeSignatureRejected -Signature (New-Sig -Status 'NotSigned'))" }
Test-Case '署名: 発行先の一部だけが合っても通さない (CN の重なり)' "発行先が Anthropic ($Publisher) でない (CN=`"Anthropic, PBC`", CN=evil)" { Test-ClaudeCodeSignature -Signature (New-Sig -Subject 'CN="Anthropic, PBC", CN=evil') }
Test-Case '署名: 頭の直後が「, 」でなければ通さない (C=USX)' "発行先が Anthropic ($Publisher) でない ($($Publisher)X)" { Test-ClaudeCodeSignature -Signature (New-Sig -Subject "$($Publisher)X") }
Test-Case '署名: 所在地の違う同じ名前の組織は通さない' 'True' { [bool](Test-ClaudeCodeSignature -Signature (New-Sig -Subject 'CN="Anthropic, PBC", O="Anthropic, PBC", L=Wilmington, S=Delaware, C=US')) }
Test-Case '署名: 大文字小文字の違う発行先は通さない' 'True' { [bool](Test-ClaudeCodeSignature -Signature (New-Sig -Subject $Publisher.ToUpper())) }
Test-Case '署名: 発行元が DigiCert の Code Signing の CA でなければ通さない' '発行元が DigiCert の Code Signing の CA でない (CN=Microsoft ID Verified CS AOC CA 04, O=Microsoft Corporation, C=US)|True' {
    "$(Test-ClaudeCodeSignature -Signature (New-Sig -IssuerText 'CN=Microsoft ID Verified CS AOC CA 04, O=Microsoft Corporation, C=US'))|$([bool](Test-ClaudeCodeSignature -Signature (New-Sig -IssuerText 'CN=DigiCert Global G2 TLS RSA SHA256 2020 CA1, O=DigiCert Inc, C=US')))"
}

# ---------------------------------------------------------------------------
# 版と、することを決める
# ---------------------------------------------------------------------------
Test-Case 'claude --version の出力から版を拾う' "$V $V" { "$(Get-ClaudeCodeVersionFromOutput -Lines @('', "$V (Claude Code)")) $(Get-ClaudeCodeVersionFromOutput -Lines @("  $V (Claude Code)  "))" }
Test-Case '(Claude Code) の付かない行・X.Y.Z でない版は読まない ($null)' 'True' { $null -eq (Get-ClaudeCodeVersionFromOutput -Lines @($V, '2.1 (Claude Code)', '2.1.354.1 (Claude Code)', 'error: x')) }
Test-Case '入れ替えの向き' 'up down  ' { "$(Get-ClaudeCodeDirection -Installed $Older -Version $V) $(Get-ClaudeCodeDirection -Installed $Newer -Version $V) $(Get-ClaudeCodeDirection -Installed $V -Version $V) $(Get-ClaudeCodeDirection -Installed 'x' -Version $V)" }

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
        Plan            = 'none'
        Direction       = $null
        Busy            = @()
        PathListed      = $true
        PathResolved    = $Exe
        PathKind        = 'ours'
        Legacy          = $null
        LegacyLeftovers = @()
        LegacyBusy      = @()
        Elevated        = $false
        Winget          = $true
        AutoUpdateStop  = $Stopped
    }
    foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
    [pscustomobject]$s
}
$missing = @{ ExeExists = $false; Signature = $null; Installed = $null; Plan = 'install'; PathListed = $false; PathResolved = $null; PathKind = 'none' }

Test-Case 'plan: 入っていなければ install' 'install' { Get-ClaudeCodePlan -State (New-State $missing) -Version $V }
Test-Case 'plan: 揃っていれば none' 'none' { Get-ClaudeCodePlan -State (New-State) -Version $V }
Test-Case 'plan: 版が違えば change (上げも下げも)' 'change change' { "$(Get-ClaudeCodePlan -State (New-State @{ Installed = $Older }) -Version $V) $(Get-ClaudeCodePlan -State (New-State @{ Installed = $Newer }) -Version $V)" }
Test-Case 'plan: 署名が合わない・版が読めなければ repair' 'repair repair' { "$(Get-ClaudeCodePlan -State (New-State @{ Rejected = $true; Installed = $null }) -Version $V) $(Get-ClaudeCodePlan -State (New-State @{ Installed = $null }) -Version $V)" }

# ---------------------------------------------------------------------------
# PATH
# ---------------------------------------------------------------------------
Test-Case 'PATH の要素: " と前後の空白と末尾の \ を落とし、大文字小文字を区別せずに比べる' 'True True False False' {
    $quoted = ' "' + $Dir.ToUpper() + '\" '
    @(
        (Test-ClaudeCodePathEntry -Entry $quoted -Dir $Dir)
        (Test-ClaudeCodePathEntry -Entry ($Dir + '\') -Dir ($Dir + '\'))
        (Test-ClaudeCodePathEntry -Entry ($Dir + '\x') -Dir $Dir)
        (Test-ClaudeCodePathEntry -Entry '' -Dir $Dir)
    )
}
Test-Case 'PATH の要素: %VAR% を展開して比べる' 'True' {
    $saved = [Environment]::GetEnvironmentVariable('CLAUDE_CODE_TEST_LOCAL')
    [Environment]::SetEnvironmentVariable('CLAUDE_CODE_TEST_LOCAL', $Local)
    try { Test-ClaudeCodePathEntry -Entry '%CLAUDE_CODE_TEST_LOCAL%\Programs\claude-code' -Dir $Dir } finally { [Environment]::SetEnvironmentVariable('CLAUDE_CODE_TEST_LOCAL', $saved) }
}
Test-Case 'PATH に足す: 末尾の ; を落として末尾に足す。既にあれば変えない。空なら置くだけ' "C:\a;$Dir|C:\a;$Dir|$Dir" { "$(Get-ClaudeCodePathValueWithEntry -Raw 'C:\a;' -Dir $Dir)|$(Get-ClaudeCodePathValueWithEntry -Raw "C:\a;$Dir" -Dir $Dir)|$(Get-ClaudeCodePathValueWithEntry -Raw '' -Dir $Dir)" }
Test-Case 'PATH の要素の数を数える' '2 0' { "$(Get-ClaudeCodePathEntryCount -Raw "$Dir;C:\a;$Dir\" -Dir $Dir) $(Get-ClaudeCodePathEntryCount -Raw 'C:\a' -Dir $Dir)" }

$files = @("$Npm\claude.cmd", $Exe, "$Links\claude.exe", "$Native\claude.exe")
$exists = { param($p) $files -contains $p }
Test-Case 'PATH の前から claude を引く (.exe・.cmd・.bat・.ps1。" と末尾の \ を落とす)' "$Npm\claude.cmd|$Exe|" {
    $first = Resolve-ClaudeCodeOnPath -PathValue ('C:\a;' + $Npm + ';' + $Dir) -Exists $exists
    $quoted = Resolve-ClaudeCodeOnPath -PathValue ('"' + $Dir + '\";' + $Npm) -Exists $exists
    $none = Resolve-ClaudeCodeOnPath -PathValue 'C:\a;;' -Exists $exists
    "$first|$quoted|$none"
}
Test-Case 'PATH の claude の種類: ours・winget (Links と置き場所の下)・other (native の installer・npm)・none' 'ours winget winget other other none' {
    @($Exe, "$Links\claude.exe", "$Legacy\claude.exe", "$Native\claude.exe", "$Npm\claude.cmd", $null) | ForEach-Object { Get-ClaudeCodePathKind -Resolved $_ -InstallDir $Dir -LegacyDir $Legacy -LinksDir $Links }
}
Test-Case '前に winget で入れたもの: 記録があれば winget、記録が無くて残っていれば leftover、無ければ $null' 'winget winget leftover leftover True' { "$(Get-ClaudeCodeLegacyKind -Arp $true -PackageDir $false -Link $false) $(Get-ClaudeCodeLegacyKind -Arp $true -PackageDir $true -Link $true) $(Get-ClaudeCodeLegacyKind -Arp $false -PackageDir $true -Link $false) $(Get-ClaudeCodeLegacyKind -Arp $false -PackageDir $false -Link $true) $($null -eq (Get-ClaudeCodeLegacyKind -Arp $false -PackageDir $false -Link $false))" }
Test-Case '動いているプロセス: 置き場所の下と名指しのファイル (大文字小文字を区別しない)。隣の名前は当てない' 'True True False False' { "$(Test-ClaudeCodeBusyEntry -Path "$($Dir.ToUpper())\claude.exe" -Dirs @($Dir)) $(Test-ClaudeCodeBusyEntry -Path "$Links\claude.exe" -Dirs @($Legacy) -Files @("$Links\claude.exe")) $(Test-ClaudeCodeBusyEntry -Path "$Dir.old\claude.exe" -Dirs @($Dir)) $(Test-ClaudeCodeBusyEntry -Path '' -Dirs @($Dir))" }

# ---------------------------------------------------------------------------
# 自動更新
# ---------------------------------------------------------------------------
Test-Case '自動更新を止める値: 1・true (前後の空白と大文字小文字を問わない)。ほかは止めない' 'True True True False False False False False' {
    @('1', ' TRUE ', 'true', '0', 'false', '', $null, 'yes') | ForEach-Object { Test-ClaudeCodeTruthy -Value $_ }
}
$envOf = { param([string]$Name, [string]$Value) $t = @{ DISABLE_AUTOUPDATER = $null; DISABLE_UPDATES = $null }; if ($Name) { $t[$Name] = $Value }; $t }
Test-Case '自動更新: settings.json の env・ユーザー・マシンの環境変数のどこかで止めていれば、その所を返す' "$Stopped|ユーザーの環境変数 DISABLE_AUTOUPDATER|マシンの環境変数 DISABLE_AUTOUPDATER|$Settings の env の DISABLE_UPDATES" {
    $none = & $envOf
    @(
        (Get-ClaudeCodeAutoUpdateStop -SettingsEnv (& $envOf 'DISABLE_AUTOUPDATER' '1') -UserEnv $none -MachineEnv $none -SettingsPath $Settings)
        (Get-ClaudeCodeAutoUpdateStop -SettingsEnv $null -UserEnv (& $envOf 'DISABLE_AUTOUPDATER' 'true') -MachineEnv $none -SettingsPath $Settings)
        (Get-ClaudeCodeAutoUpdateStop -SettingsEnv $none -UserEnv $none -MachineEnv (& $envOf 'DISABLE_AUTOUPDATER' '1') -SettingsPath $Settings)
        (Get-ClaudeCodeAutoUpdateStop -SettingsEnv (& $envOf 'DISABLE_UPDATES' '1') -UserEnv $null -MachineEnv $null -SettingsPath $Settings)
    ) -join '|'
}
Test-Case '自動更新: どこも止めていなければ $null (0 は止めない)。settings.json を先に見せる' "True True $Stopped" {
    $none = & $envOf
    $a = $null -eq (Get-ClaudeCodeAutoUpdateStop -SettingsEnv (& $envOf 'DISABLE_AUTOUPDATER' '0') -UserEnv $none -MachineEnv $none -SettingsPath $Settings)
    $b = $null -eq (Get-ClaudeCodeAutoUpdateStop -SettingsEnv $null -UserEnv $null -MachineEnv $null -SettingsPath $Settings)
    $c = Get-ClaudeCodeAutoUpdateStop -SettingsEnv (& $envOf 'DISABLE_AUTOUPDATER' '1') -UserEnv (& $envOf 'DISABLE_AUTOUPDATER' '1') -MachineEnv $none -SettingsPath $Settings
    "$a $b $c"
}
Test-Case 'settings.json の env を読む (数の値も字にする。ほかの名前は読まない)' '1|True|1' {
    $t = ConvertFrom-ClaudeCodeSettingsEnv -Text '{"theme": "dark", "env": {"DISABLE_AUTOUPDATER": "1", "OTHER": "x"}}'
    $n = ConvertFrom-ClaudeCodeSettingsEnv -Text '{"env": {"DISABLE_UPDATES": 1}}'
    "$($t['DISABLE_AUTOUPDATER'])|$($null -eq $t['DISABLE_UPDATES'])|$($n['DISABLE_UPDATES'])"
}
Test-Case 'settings.json が JSON でない・表でない・env が無い・env が表でなければ $null' 'True True True True True' {
    @('{x', '[1]', '{}', '{"env": "x"}', '') | ForEach-Object { $null -eq (ConvertFrom-ClaudeCodeSettingsEnv -Text $_) }
}
$AutoRoot = Join-Path ([IO.Path]::GetTempPath()) "install-claude-code-auto-test-$PID"
New-Item -ItemType Directory -Force $AutoRoot | Out-Null
Test-Case 'settings.json を読んで止めている所を返す。無い・壊れていても止まらずに $null (Linux の pwsh ではユーザー・マシンの環境変数は読めない)' 'True|True|True' {
    $good = Join-Path $AutoRoot 'good.json'
    $broken = Join-Path $AutoRoot 'broken.json'
    [IO.File]::WriteAllText($good, '{"env": {"DISABLE_AUTOUPDATER": "1"}}')
    [IO.File]::WriteAllText($broken, '{"env": ')
    $a = (Read-ClaudeCodeAutoUpdateStop -SettingsPath $good) -eq "$good の env の DISABLE_AUTOUPDATER"
    $b = $null -eq (Read-ClaudeCodeAutoUpdateStop -SettingsPath $broken)
    $c = $null -eq (Read-ClaudeCodeAutoUpdateStop -SettingsPath (Join-Path $AutoRoot 'missing.json'))
    "$a|$b|$c"
}
Remove-Item -LiteralPath $AutoRoot -Recurse -Force -ErrorAction SilentlyContinue

# ---------------------------------------------------------------------------
# 直すこと・終了コード・表・締めの行
# ---------------------------------------------------------------------------
function Get-Summary {
    param($State)
    $p = Get-ClaudeCodeProblems -State $State
    "$(Get-ClaudeCodeExitCode -State $State -Problems $p) sync=$(@($p.Sync) -join ',') manual=$(@($p.Manual) -join ',')"
}
Test-Case '揃っていれば 0' '0 sync= manual=' { Get-Summary (New-State) }
Test-Case '入っていなければ 3 (PATH の行は数えない)' '3 sync= manual=' { Get-Summary (New-State $missing) }
Test-Case '版が違えば 1 (揃える)' '1 sync=version manual=' { Get-Summary (New-State @{ Installed = $Older; Plan = 'change'; Direction = 'up' }) }
Test-Case 'ユーザーの PATH に置き場所が無ければ 1 (揃える)' '1 sync=path manual=' { Get-Summary (New-State @{ PathListed = $false; PathKind = 'none'; PathResolved = $null }) }
Test-Case '前に winget で入れたものがあれば、外す (揃える)' '1 sync=legacy manual=' { Get-Summary (New-State @{ Legacy = 'winget'; PathKind = 'winget'; PathResolved = "$Links\claude.exe" }) }
Test-Case '昇格した会話では、前の winget のものを外せない (※)' '1 sync= manual=elevated' { Get-Summary (New-State @{ Legacy = 'winget'; Elevated = $true }) }
Test-Case 'winget が無ければ、前の winget のものを外せない (※)' '1 sync= manual=no-winget' { Get-Summary (New-State @{ Legacy = 'winget'; Winget = $false }) }
Test-Case 'winget の記録の無い残りは消さない (※)' '1 sync= manual=leftover' { Get-Summary (New-State @{ Legacy = 'leftover'; LegacyLeftovers = @($Legacy) }) }
Test-Case 'PATH でほかの claude が先なら ※ (入っていなければ 3 のまま)' '1 sync= manual=other / 3 sync= manual=other' { "$(Get-Summary (New-State @{ PathKind = 'other'; PathResolved = "$Native\claude.exe" })) / $(Get-Summary (New-State ($missing + @{}) | ForEach-Object { $_.PathKind = 'other'; $_.PathResolved = "$Native\claude.exe"; $_ }))" }
Test-Case '自動更新が止まっていなければ ※ (入っていなければ 3 のまま)' '1 sync= manual=autoupdate / 3 sync= manual=autoupdate' { "$(Get-Summary (New-State @{ AutoUpdateStop = $null })) / $(Get-Summary (New-State ($missing + @{ AutoUpdateStop = $null })))" }
Test-Case 'zip の無い CPU なら、入っていなくても 1 (※)' '1 sync= manual=arch' { Get-Summary (New-State ($missing + @{}) | ForEach-Object { $_.Target = $null; $_.Architecture = 'x86'; $_ }) }
Test-Case '置き場所が既定でなければ、PATH・前の winget のもの・ほかの claude・自動更新を見ない' '0 sync= manual=' { Get-Summary (New-State @{ Default = $false; PathListed = $false; Legacy = 'winget'; PathKind = 'other'; PathResolved = "$Native\claude.exe"; AutoUpdateStop = $null }) }
Test-Case '入れ替えるのに置き場所の claude.exe が動いていれば止める (入れるとき・揃っているときは止めない)' 'busy  ' {
    $busy = @([pscustomobject]@{ Id = 1; Name = 'claude.exe'; Path = $Exe })
    "$(Get-ClaudeCodeApplyBlocker -State (New-State @{ Plan = 'change'; Busy = $busy })) $(Get-ClaudeCodeApplyBlocker -State (New-State @{ Plan = 'none'; Busy = $busy })) $(Get-ClaudeCodeApplyBlocker -State (New-State @{ Plan = 'change' }))"
}

function Get-Rows { param($State) @(Format-ClaudeCodeState -State $State -Pins $P -Locations $L | ForEach-Object { $_.Text }) }
function Get-Verdict { param($State) @(Format-ClaudeCodeVerdict -State $State -Problems (Get-ClaudeCodeProblems -State $State)) -join "`n" }

Test-Case '表: 見出し (runner が読む) と、揃っているときの行' "Claude Code (GitHub の release の zip、$Dir)|  入っている版     : $V (claude --version)|  固定した版       : $V ($X64) → そのまま|  署名             : Anthropic, PBC (Valid。発行元は DigiCert の Code Signing の CA)|  ユーザーの PATH  : $Dir あり|  PATH の claude   : $Exe|  winget の claude : 無い|  自動更新         : 止めてある ($Stopped)" { (Get-Rows (New-State)) -join '|' }
Test-Case '表: 入っていなければ、署名の行は出さない' "  入っている版     : 入っていない|⚠ 固定した版       : $V ($X64) → 入れる|  ユーザーの PATH  : $Dir 無し → 足す|  PATH の claude   : 見つからない" { (Get-Rows (New-State $missing))[1..4] -join '|' }
Test-Case '表: 上げる・下げる' "⚠ 固定した版       : $V ($X64) → 入れ替える (上げる)|⚠ 固定した版       : $V ($X64) → 入れ替える (下げる)" { "$((Get-Rows (New-State @{ Installed = $Older; Plan = 'change'; Direction = 'up' }))[2])|$((Get-Rows (New-State @{ Installed = $Newer; Plan = 'change'; Direction = 'down' }))[2])" }
Test-Case '表: 署名が合わなければ、版を読まずに入れ直す' "  入っている版     : 不明 (署名が合わないので claude --version を打たない)|⚠ 固定した版       : $V ($X64) → 入れ直す|⚠ 署名             : 署名が Valid でない (HashMismatch) → 入れ直す (動かさない)" {
    $s = New-State @{ Signature = (New-Sig -Status 'HashMismatch'); Rejected = $true; Installed = $null; Plan = 'repair' }
    (Get-Rows $s)[1..3] -join '|'
}
Test-Case '表: 版が読めなければ不明と出して入れ直す' '  入っている版     : 不明 (claude --version が読めない)' { (Get-Rows (New-State @{ Installed = $null; Plan = 'repair' }))[1] }
Test-Case '表: 前の winget のもの' "⚠ winget の claude : 入っている (Anthropic.ClaudeCode の portable) → pin を外して winget uninstall で外す|  PATH の claude   : $Links\claude.exe (前に winget で入れたもの)" { $r = Get-Rows (New-State @{ Legacy = 'winget'; PathKind = 'winget'; PathResolved = "$Links\claude.exe" }); "$($r[6])|$($r[5])" }
Test-Case '表: 昇格した会話では外さないと出し、※ で打ち直し方を添える' '⚠ winget の claude : 入っている (Anthropic.ClaudeCode の portable) → 外す (昇格した会話では winget が外さない)|※ 昇格していない PowerShell (デスクトップの普通の端末) で Install-ClaudeCode を打ち直す (winget 1.30 は、昇格した会話から user スコープの portable を外すのを断る。win/README.md の「Claude Code」)' { $r = Get-Rows (New-State @{ Legacy = 'winget'; Elevated = $true }); "$($r[6])|$($r[-1])" }
Test-Case '表: winget の記録の無い残りは、場所を並べて ※ で消し方を添える' "⚠ winget の claude : winget の記録は無いが残っている ($Legacy・$Links\claude.exe)|※ winget の記録の無い残りなので、Install-ClaudeCode は消さない。中身を見て、要らなければ消す ($Legacy・$Links\claude.exe)" { $r = Get-Rows (New-State @{ Legacy = 'leftover'; LegacyLeftovers = @($Legacy, "$Links\claude.exe") }); "$($r[6])|$($r[-1])" }
Test-Case '表: PATH でほかの claude が先なら ⚠ と、外し方の ※ (native の installer と npm)' "⚠ PATH の claude   : $Native\claude.exe (dotfiles のものではない)|※ PATH のずれは Install-ClaudeCode では直らない。$Native の claude を外す (native の installer・claude install・claude update が入れたものなら %USERPROFILE%\.local\bin\claude.exe と %USERPROFILE%\.local\share\claude を消す。npm の @anthropic-ai/claude-code なら npm uninstall -g @anthropic-ai/claude-code) か、$Native をユーザーの PATH から外す (win/README.md の「Claude Code」)" {
    $r = Get-Rows (New-State @{ PathKind = 'other'; PathResolved = "$Native\claude.exe" })
    "$($r[5])|$($r[-1])"
}
Test-Case '表: 自動更新が止まっていなければ ⚠ と、止め方の ※' "⚠ 自動更新         : 止まっていない (DISABLE_AUTOUPDATER が無い) → dotfiles apply --steps claude-env で止める|※ Claude Code は置き場所によらず自分を native と読み、自動更新で %USERPROFILE%\.local\bin と %USERPROFILE%\.local\share\claude に新しい版を入れて、固定した版から外れうる。dotfiles apply --steps claude-env を流して止める ($Settings の env に DISABLE_AUTOUPDATER=1 を書く。win/README.md の「Claude Code」)" {
    $r = Get-Rows (New-State @{ AutoUpdateStop = $null })
    "$($r[7])|$($r[-1])"
}
Test-Case '表: 入れ替えるのに動いていれば ※ で知らせる' '※ 置き場所の claude.exe が 1 個動いている。入れ替えるには、Windows で開いている Claude Code の会話 (ほかの端末の会話も) を閉じてから Install-ClaudeCode を打ち直す (このスクリプトは止めない)' { (Get-Rows (New-State @{ Installed = $Older; Plan = 'change'; Busy = @([pscustomobject]@{ Id = 1 }) }))[-1] }
Test-Case '表: 前の winget のものが動いていれば ※ で知らせる' '※ 前に winget で入れた claude が 2 個動いている。外すには、Windows で開いている Claude Code の会話を閉じてから Install-ClaudeCode を打ち直す' { (Get-Rows (New-State @{ Legacy = 'winget'; LegacyBusy = @([pscustomobject]@{ Id = 1 }, [pscustomobject]@{ Id = 2 }) }))[-1] }
Test-Case '表: 置き場所が既定でなければ、PATH に触らないと出し、前の winget のものと自動更新の行は出さない' "  ユーザーの PATH  : 触らない (置き場所が既定でない)|  PATH の claude   : 見つからない" { (Get-Rows (New-State @{ Default = $false; PathKind = 'none'; PathResolved = $null; Legacy = 'winget'; AutoUpdateStop = $null }))[-2..-1] -join '|' }
Test-Case '表: zip の無い CPU なら、固定した版の行に出し、※ で入れないと添える' '⚠ 固定した版       : 2.1.354 (この PC の CPU (x86) の zip は無い) → 入れる|※ Claude Code の Windows の zip は x64 と arm64 だけ。この PC (x86) には入れない' { $r = Get-Rows (New-State ($missing + @{}) | ForEach-Object { $_.Target = $null; $_.Architecture = 'x86'; $_ }); "$($r[2])|$($r[-1])" }

Test-Case '締めの行: 揃っていれば何も出さない' '' { Get-Verdict (New-State) }
Test-Case '締めの行: 入っていなければ Install-ClaudeCode で入れる' '⚠️ Claude Code が入っていない → Install-ClaudeCode で入れる ⚠️' { Get-Verdict (New-State $missing) }
Test-Case '締めの行: Install-ClaudeCode で直るものがあれば Install-ClaudeCode で揃える' '⚠️ Claude Code が固定した版・置き場所と揃っていない → Install-ClaudeCode で揃える ⚠️' { Get-Verdict (New-State @{ Legacy = 'winget' }) }
Test-Case '締めの行: 人が直すものは ※ の手順で直す (揃える行と並べる)' "⚠️ Claude Code が固定した版・置き場所と揃っていない → Install-ClaudeCode で揃える ⚠️`n⚠️ PATH で dotfiles の claude より先に別の claude が引かれる → ※ の手順で直す ⚠️" { Get-Verdict (New-State @{ Installed = $Older; Plan = 'change'; PathKind = 'other'; PathResolved = "$Native\claude.exe" }) }
Test-Case '締めの行: 昇格・winget が無い・記録の無い残り・自動更新' "⚠️ 昇格した PowerShell では winget が前の Claude Code (Anthropic.ClaudeCode) を外せない → ※ の手順で直す ⚠️|⚠️ winget が見つからず、前に winget で入れた Claude Code (Anthropic.ClaudeCode) を外せない → ※ の手順で直す ⚠️|⚠️ 前に winget で入れた Claude Code の残りがある → ※ の手順で直す ⚠️|⚠️ Claude Code の自動更新が止まっていない → ※ の手順で直す ⚠️" { "$(Get-Verdict (New-State @{ Legacy = 'winget'; Elevated = $true }))|$(Get-Verdict (New-State @{ Legacy = 'winget'; Winget = $false }))|$(Get-Verdict (New-State @{ Legacy = 'leftover'; LegacyLeftovers = @($Legacy) }))|$(Get-Verdict (New-State @{ AutoUpdateStop = $null }))" }
Test-Case '締めの行: 入っていなくて自動更新も止まっていなければ、入れる行の後に ※ の行' "⚠️ Claude Code が入っていない → Install-ClaudeCode で入れる ⚠️`n⚠️ Claude Code の自動更新が止まっていない → ※ の手順で直す ⚠️" { Get-Verdict (New-State ($missing + @{ AutoUpdateStop = $null })) }
Test-Case '締めの行: zip の無い CPU なら ※ だけ' '⚠️ この PC の CPU (x86) に合う Claude Code の zip が無い → ※ の手順で直す ⚠️' { Get-Verdict (New-State ($missing + @{}) | ForEach-Object { $_.Target = $null; $_.Architecture = 'x86'; $_ }) }

# ---------------------------------------------------------------------------
# 流れ (Invoke-InstallClaudeCode)。状態を読む・入れる・PATH・前の winget のものを外す口を偽物にして、呼んだものと終了コードを見る
# ---------------------------------------------------------------------------
# 本物の Install-ClaudeCodeZip は、下の「置き場所の入れ替え」で戻して使う
$RealInstallClaudeCodeZip = ${function:Install-ClaudeCodeZip}
function Get-ClaudeCodeState { $script:Calls.Add('state'); $script:States.Dequeue() }
function Write-ClaudeCodeState { }
function Get-ClaudeCodeDownloadBlocker { $script:Blocker }
function Install-ClaudeCodeZip {
    $script:Calls.Add('install')
    if ($script:InstallLocked) { throw (New-ClaudeCodeLockedError -Message '置き場所 D:\t\claude-code を入れ替えられない (D:\t\claude-code.new の名前を claude-code に変えることが 30 秒のあいだ 121 回断られた: Access denied)。前の版のまま') }
    if ($script:InstallFails) { throw 'curl.exe の終了コード 6' }
}
function Add-ClaudeCodeUserPath { $script:Calls.Add('path') }
function Remove-ClaudeCodeLegacyWinget { $script:Calls.Add('legacy'); $true }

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
        $text = @(Invoke-InstallClaudeCode -Check:$Check -IfMissing:$IfMissing -Pins $P -Locations $Locations 6>&1 | ForEach-Object { "$_" })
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
Test-Case '-IfMissing は入っていなければ入れ、PATH を足して、読み直す' '0 state install path state True' { $r = Invoke-Flow -States @($installState, $okState) -IfMissing; "$($r.Code) $($r.Calls) $($r.Text -like '*揃った (新しく開く PowerShell から claude と打てる。herdr-app の中の端末なら herdr-app を開き直してから)*')" }
Test-Case '揃える: 版が違えば入れ替えて PATH を確かめる' '0 state install path state' { $r = Invoke-Flow -States @($changeState, $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 揃っていれば何もしない' '0 state' { $r = Invoke-Flow -States @($okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: PATH だけなら入れずに足す' '0 state path state' { $r = Invoke-Flow -States @((New-State @{ PathListed = $false }), $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 前の winget のものがあれば、PATH を確かめてから外す' '0 state path legacy state' { $r = Invoke-Flow -States @((New-State @{ Legacy = 'winget' }), $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 入っていなくて前の winget のものがあれば、入れてから外す' '0 state install path legacy state' { $r = Invoke-Flow -States @((New-State ($missing + @{ Legacy = 'winget' })), $okState); "$($r.Code) $($r.Calls)" }
Test-Case '揃える: 昇格した会話では前の winget のものに触らず、直せるものが無いと出す' '1 state True' { $r = Invoke-Flow -States @((New-State @{ Legacy = 'winget'; Elevated = $true })); "$($r.Code) $($r.Calls) $($r.Text -like '*Install-ClaudeCode で直せるものは無い*')" }
Test-Case '揃える: 自動更新が止まっていないだけなら、直せるものが無いと出す (claude-env の手順で直す)' '1 state True' { $r = Invoke-Flow -States @((New-State @{ AutoUpdateStop = $null })); "$($r.Code) $($r.Calls) $($r.Text -like '*Install-ClaudeCode で直せるものは無い*')" }
Test-Case '揃える: 入れ替えるのに動いていれば、何も変えずに止める' '1 state True' { $r = Invoke-Flow -States @((New-State @{ Installed = $Older; Plan = 'change'; Busy = @([pscustomobject]@{ Id = 7; Path = $Exe }) })); "$($r.Code) $($r.Calls) $($r.Text -like '*7  C:\Users\u\AppData\Local\Programs\claude-code\claude.exe*')" }
Test-Case '揃える: curl.exe か tar.exe が無ければ入れない' '1 state True' { $r = Invoke-Flow -States @($installState) -Blocker 'curl.exe と System32\tar.exe が要る'; "$($r.Code) $($r.Calls) $($r.Text -like '*入れられない: curl.exe*')" }
Test-Case '揃える: 落とせなければ止め、打ち直し方を出す (PATH にも触らない)' '1 state install True' { $r = Invoke-Flow -States @($installState) -InstallFails; "$($r.Code) $($r.Calls) $($r.Text -like '*ネットワークを確かめて Install-ClaudeCode を打ち直す*')" }
Test-Case '揃える: 置き場所のファイルが使われていて入れ替えられなければ、ネットワークでなく、待つ・閉じる直し方を出す' '1 state install True False' {
    $r = Invoke-Flow -States @($changeState) -InstallLocked
    "$($r.Code) $($r.Calls) $($r.Text -like '*しばらく待って Install-ClaudeCode を打ち直す。続くなら、Claude Code の会話と置き場所を開いているものを閉じてから打ち直す*') $($r.Text -like '*ネットワーク*')"
}
Test-Case '揃える: 読み直してまだ揃っていなければ 1' '1 state install path state True' { $r = Invoke-Flow -States @($installState, (New-State @{ PathKind = 'other'; PathResolved = "$Native\claude.exe" })); "$($r.Code) $($r.Calls) $($r.Text -like '*まだ揃っていないものがある*')" }
Test-Case '揃える: 置き場所が既定でなければ PATH と前の winget のものに触らない' '0 state install state' {
    $t = Get-ClaudeCodeLocations -InstallDir 'D:\t\claude-code' -LocalAppData $Local -UserProfile $UserHome
    $r = Invoke-Flow -States @((New-State ($missing + @{ Default = $false; Legacy = 'winget' })), (New-State @{ Default = $false })) -Locations $t
    "$($r.Code) $($r.Calls)"
}

# ---------------------------------------------------------------------------
# 展開した zip の確かめ (Assert-ClaudeCodeExe)。一時ディレクトリに claude.exe を作り、署名と版の口を偽物にする
# ---------------------------------------------------------------------------
function Get-ClaudeCodeSignature { param([string]$Path) if ($script:BadSig) { New-Sig -Status 'NotSigned' } else { New-Sig } }
function Get-ClaudeCodeExeVersion { param([string]$Exe, [int]$TimeoutMs) $script:Timeouts.Add("$TimeoutMs"); if ($script:Reads.Count -gt 0) { $script:Reads.Dequeue() } else { $null } }
function Wait-ClaudeCodeRetry { $script:Waits++ }

$Unzipped = Join-Path ([IO.Path]::GetTempPath()) "install-claude-code-test-$PID"
function Invoke-Assert {
    param([object[]]$Reads, [switch]$NoExe, [switch]$BadSig)
    if (Test-Path -LiteralPath $Unzipped) { Remove-Item -LiteralPath $Unzipped -Recurse -Force }
    New-Item -ItemType Directory -Force $Unzipped | Out-Null
    if (-not $NoExe) { [IO.File]::WriteAllText((Join-Path $Unzipped 'claude.exe'), 'x') }
    $script:Timeouts = [System.Collections.Generic.List[string]]::new()
    $script:Waits = 0
    $script:BadSig = [bool]$BadSig
    $script:Reads = [System.Collections.Generic.Queue[object]]::new()
    foreach ($r in $Reads) { $script:Reads.Enqueue($r) }
    $result = try { $null = Assert-ClaudeCodeExe -Dir $Unzipped -Version $V 6>&1; 'ok' } catch { $_.Exception.Message }
    "$result | $($script:Timeouts -join ',') | $($script:Waits)"
}
Test-Case '展開した zip: claude.exe と署名と版が合えば通す (版を 1 回で読めれば読み直さない)' 'ok | 10000 | 0' { Invoke-Assert -Reads @($V) }
Test-Case '展開した zip: 版を初めは読めず、読み直して読めれば通す (待つ時間を延ばす)' 'ok | 10000,30000 | 1' { Invoke-Assert -Reads @($null, $V) }
Test-Case '展開した zip: 3 回とも版を読めなければ入れない' '落とした claude.exe の版を読めない (claude.exe --version が 60 秒までに答えない・起こせない)。入れない | 10000,30000,60000 | 2' { Invoke-Assert -Reads @($null, $null, $null) }
Test-Case '展開した zip: 違う版は読み直さずに入れない' "落とした claude.exe の版が $Newer で、固定した版 $V と違う。入れない | 10000 | 0" { Invoke-Assert -Reads @($Newer) }
Test-Case '展開した zip: claude.exe が無ければ、署名も版も見ずに入れない' '落とした zip に claude.exe が無い。入れない |  | 0' { Invoke-Assert -Reads @($V) -NoExe }
Test-Case '展開した zip: claude.exe の署名が合わなければ、版を見ずに入れない' '落とした claude.exe の 署名が Valid でない (NotSigned)。入れない |  | 0' { Invoke-Assert -Reads @($V) -BadSig }
Remove-Item -LiteralPath $Unzipped -Recurse -Force -ErrorAction SilentlyContinue

# ---------------------------------------------------------------------------
# 名前を変える・消すのが一時的に断られたときの打ち直し (Invoke-ClaudeCodeIoRetry)。待つ口を偽物にして、打った回数と待った回数を見る
# ---------------------------------------------------------------------------
function Wait-ClaudeCodeIoRetry { param([int]$Milliseconds) $script:IoWaits++ }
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
        Invoke-ClaudeCodeIoRetry -What 'x の名前を y に変える' -Action { $script:Tries++; if ($script:Tries -le $script:FailTimes) { throw $script:FailWith } } 6>&1 | Out-Null
        'ok'
    } catch {
        "$(Test-ClaudeCodeLockedError -Exception $_.Exception) $($_.Exception.Message)"
    }
    "$result | $($script:Tries) | $($script:IoWaits)"
}
Test-Case '打ち直し: 断られるのは、アクセス拒否・共有違反・UnauthorizedAccess (.NET のメソッドの包みの内側も)' 'True True True True' {
    "$(Test-ClaudeCodeTransientIoError -Exception $Denied) $(Test-ClaudeCodeTransientIoError -Exception $Sharing) $(Test-ClaudeCodeTransientIoError -Exception ([UnauthorizedAccessException]::new('x'))) $(Test-ClaudeCodeTransientIoError -Exception ([Management.Automation.MethodInvocationException]::new('Exception calling "Move"', $Denied)))"
}
Test-Case '打ち直し: 置き先がある・見つからない・IO でない失敗は打ち直さない' 'False False False' {
    "$(Test-ClaudeCodeTransientIoError -Exception $AlreadyExists) $(Test-ClaudeCodeTransientIoError -Exception ([IO.DirectoryNotFoundException]::new('x'))) $(Test-ClaudeCodeTransientIoError -Exception ([Management.Automation.RuntimeException]::new('x')))"
}
Test-Case '打ち直し: 1 回で通れば待たない' 'ok | 1 | 0' { Invoke-Retry -Fail 0 }
Test-Case '打ち直し: 何度か断られてから通れば、断られた回数だけ待って通る' 'ok | 4 | 3' { Invoke-Retry -Fail 3 }
Test-Case '打ち直し: 共有違反も打ち直す' 'ok | 3 | 2' { Invoke-Retry -Fail 2 -Exception $Sharing }
Test-Case '打ち直し: 上限 (250 ms ずつ 30 秒) まで断られれば、ロックの印を付けて止める' 'True x の名前を y に変えることが 30 秒のあいだ 121 回断られた: Access to the path is denied. | 121 | 120' { Invoke-Retry -Fail 1000 }
Test-Case '打ち直し: 一時的でない失敗は打ち直さず、ロックの印も付けない' 'False Cannot create a file when that file already exists. | 1 | 0' { Invoke-Retry -Fail 1000 -Exception $AlreadyExists }

# ---------------------------------------------------------------------------
# 置き場所の入れ替え (Install-ClaudeCodeZip)。一時ディレクトリの本物のフォルダで流し、落とす・照らす・展開する・確かめる口と、名前を変える 1 回
# (Move-ClaudeCodeDirectoryOnce) を偽物にする。名前を変える 1 回は、元のフォルダの名前ごとに決めた回数だけアクセス拒否で断る
# ---------------------------------------------------------------------------
${function:Install-ClaudeCodeZip} = $RealInstallClaudeCodeZip
function Save-ClaudeCodeDownload { param([string]$Url, [string]$OutFile) $script:Downloaded = $Url; [IO.File]::WriteAllText($OutFile, 'zip') }
function Assert-ClaudeCodeSha256 { param([string]$Path, [string]$Expected) $script:Expected = $Expected }
function Assert-ClaudeCodeExe { }
function Invoke-ClaudeCodeNative {
    param([string]$FilePath, [string[]]$Arguments)
    $script:TarArgs = "$($Arguments[0]) $(Split-Path -Leaf $Arguments[1]) $($Arguments[2])"
    [IO.File]::WriteAllText((Join-Path $Arguments[3] 'marker'), 'new')
    [pscustomobject]@{ ExitCode = 0; Lines = @() }
}
function Move-ClaudeCodeDirectoryOnce {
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

$SwapRoot = Join-Path ([IO.Path]::GetTempPath()) "install-claude-code-swap-test-$PID"
function Invoke-Swap {
    param([hashtable]$Deny = @{}, [switch]$NoPrevious)
    if (Test-Path -LiteralPath $SwapRoot) { Remove-Item -LiteralPath $SwapRoot -Recurse -Force }
    $dir = Join-Path $SwapRoot 'claude-code'
    if (-not $NoPrevious) {
        New-Item -ItemType Directory -Force $dir | Out-Null
        [IO.File]::WriteAllText((Join-Path $dir 'marker'), 'old')
    }
    $script:DenyMoves = @{} + $Deny
    $script:MoveCalls = [System.Collections.Generic.List[string]]::new()
    $script:IoWaits = 0
    $locations = Get-ClaudeCodeLocations -InstallDir $dir -LocalAppData $Local -UserProfile $UserHome
    $result = try {
        Install-ClaudeCodeZip -Pins $P -Target $X64 -Locations $locations -Tar 'tar.exe' 6>&1 | Out-Null
        'ok'
    } catch {
        "$(Test-ClaudeCodeLockedError -Exception $_.Exception) $($_.Exception.Message.Replace($SwapRoot, '<root>'))"
    }
    $marker = Join-Path $dir 'marker'
    $now = if (Test-Path -LiteralPath $marker) { [IO.File]::ReadAllText($marker) } else { '-' }
    $oldMarker = Join-Path "$dir.old" 'marker'
    $oldNow = if (Test-Path -LiteralPath $oldMarker) { [IO.File]::ReadAllText($oldMarker) } else { '-' }
    "$result | claude-code=$now claude-code.old=$oldNow claude-code.new=$(Test-Path -LiteralPath "$dir.new") | waits=$($script:IoWaits)"
}
Test-Case '入れ替え: 固定した版の zip を落とし、この PC の target の sha256 と照らし、tar.exe -xf で展開する' "https://github.com/anthropics/claude-code/releases/download/v$V/claude-$X64.zip|$Sha|-xf claude-$X64.zip -C" {
    $null = Invoke-Swap
    "$script:Downloaded|$script:Expected|$script:TarArgs"
}
Test-Case '入れ替え: 断られなければ、前の版を退けて入れ、退けたものを消す' 'ok | claude-code=new claude-code.old=- claude-code.new=False | waits=0' { Invoke-Swap }
Test-Case '入れ替え: claude-code.new の名前を変えるのが何度か拒否されてから通れば、入れる (--version の直後の走査)' 'ok | claude-code=new claude-code.old=- claude-code.new=False | waits=3' { Invoke-Swap -Deny @{ 'claude-code.new' = 3 } }
Test-Case '入れ替え: 前の版を退けるのが何度か拒否されてから通れば、入れる' 'ok | claude-code=new claude-code.old=- claude-code.new=False | waits=2' { Invoke-Swap -Deny @{ 'claude-code' = 2 } }
Test-Case '入れ替え: claude-code.new が上限まで拒否されれば、前の版を戻し、ロックの印を付けて止める' 'True 置き場所 <root>/claude-code を入れ替えられない (<root>/claude-code.new の名前を claude-code に変えることが 30 秒のあいだ 121 回断られた: Access to the path is denied.)。前の版のまま | claude-code=old claude-code.old=- claude-code.new=False | waits=120' {
    (Invoke-Swap -Deny @{ 'claude-code.new' = 1000 }).Replace('\', '/')
}
Test-Case '入れ替え: 入っていなくて claude-code.new が上限まで拒否されれば、入れていないと出す' 'True 置き場所 <root>/claude-code を入れ替えられない (<root>/claude-code.new の名前を claude-code に変えることが 30 秒のあいだ 121 回断られた: Access to the path is denied.)。入れていない | claude-code=- claude-code.old=- claude-code.new=False | waits=120' {
    (Invoke-Swap -Deny @{ 'claude-code.new' = 1000 } -NoPrevious).Replace('\', '/')
}
Test-Case '入れ替え: 前の版も戻せなければ、そう出す (claude-code.old に残る)' 'True …。前の版を <root>/claude-code.old から戻せなかった (Install-ClaudeCode を打ち直すと入れ直す) | claude-code=- claude-code.old=old claude-code.new=False | waits=240' {
    $r = (Invoke-Swap -Deny @{ 'claude-code.new' = 1000; 'claude-code.old' = 1000 }).Replace('\', '/')
    $r -replace '^True 置き場所 .*?\)。', 'True …。'
}
Remove-Item -LiteralPath $SwapRoot -Recurse -Force -ErrorAction SilentlyContinue

# ---------------------------------------------------------------------------
# script の字
# ---------------------------------------------------------------------------
$scriptText = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'Install-ClaudeCode.ps1') -Raw
Test-Case 'UAC で昇格しない (RunAs を使わない) し、遠くの script を流さない (irm・iex・Invoke-Expression を使わない)' 'False False False' { "$($scriptText -match 'RunAs') $($scriptText -match '\b(irm|iex)\b') $($scriptText -match 'Invoke-Expression')" }
Test-Case 'winget の portable の道具の共通の枠 (WingetPortable.ps1) を使わない (dot-source しない・Start-WingetPortable を呼ばない)' 'False False' { "$($scriptText -match '(?m)^\s*\.\s+\$frame') $($scriptText -match 'Start-WingetPortable')" }
Test-Case 'Claude Code に winget upgrade を打たせる CLAUDE_CODE_PACKAGE_MANAGER_AUTO_UPDATE はもう見ない (winget で入れないので効かない)' 'False' { $scriptText -match 'CLAUDE_CODE_PACKAGE_MANAGER_AUTO_UPDATE' }

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
