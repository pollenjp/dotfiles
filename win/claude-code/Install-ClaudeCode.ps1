<#
.SYNOPSIS
Windows の Claude Code を、GitHub の release (anthropics/claude-code) の zip から、dotfiles が固定した版で入れる・揃える。

.DESCRIPTION
dotfiles の win/claude-code/Install-ClaudeCode.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の Install-ClaudeCode
から呼ぶ (win/README.md の「Claude Code」)。入れて揃えるのは Windows の runner の手順 claude-code (ホストの値の [tools] windowsClaudeCode が on の
マシンだけ。既定はグループで決まり、all で on)。

版は dotfiles が決める。版と target ごとの sha256 は隣の claude-code-releases.json (repo の nix/pkgs/claude-code/releases.json を win/manifest.toml が
配る。Linux と macOS の claude と同じ版にするための 1 か所)。上げ方は win/README.md の「Claude Code の新しい版が出たとき」。winget の
Anthropic.ClaudeCode は GitHub の release より数日遅れて載り、載らない版もあるので使わない。

入れ方:
- 固定した版の release (tag v<版>) の claude-<target>.zip (x64 は win32-x64、arm64 は win32-arm64。中身は claude.exe 1 つ) を curl.exe で落とし、
  dotfiles の sha256 と照らしてから System32\tar.exe で展開し、claude.exe の Authenticode (Valid で、発行先が Anthropic, PBC (CN・O・L・S・C の全体。
  EV の証明書なので後ろに SERIALNUMBER などが続く)、発行元が DigiCert の Code Signing の CA)・claude --version を確かめる。合えば
  %LOCALAPPDATA%\Programs\claude-code に置き (隣の claude-code.new に展開し、前の版は claude-code.old に退けて入れ替える。名前を変える・消すのが
  一時的に断られたら 30 秒まで打ち直す)、そのディレクトリをユーザーの PATH の末尾に足す
- sha256 は、repo の CI (nix/scripts/check-claude-code-version.sh) が release の SHASUMS256.txt (Anthropic の鍵で署名した SHASUMS256.txt.sig を
  確かめたもの) と GitHub の asset の digest で照らした値
- 置き場所は native の installer の置き場所 (%USERPROFILE%\.local\bin・%USERPROFILE%\.local\share\claude) にしない。claude は winget などの
  package manager の置き場所でなければ、どこに置いても自分を native と読み、自動更新で %USERPROFILE%\.local の下に新しい版を入れて、固定した版
  から外れうる。dotfiles は settings.json の env の DISABLE_AUTOUPDATER=1 で止める (runner の手順 claude-env が書く)。止まっていなければ ※ の
  手順で直すものとして知らせる (DISABLE_UPDATES でも止まっているとみなす)
- 前に winget で入れた Claude Code (Anthropic.ClaudeCode の portable。前の Install-ClaudeCode が固定した版で入れ、pin を足した。winget の記録
  (アプリと機能の行) がある) があれば、新しい置き場所に入れた後に、winget の pin を外して winget uninstall で外す。winget 1.30 は、昇格した会話
  から user スコープの portable を外すのを断るので、昇格した会話では外さずに知らせる (UAC は出さない)。winget の記録が無いのに置き場所か
  WinGet\Links\claude.exe が残っていれば、消し方を知らせる (消さない)。前の Install-ClaudeCode はユーザーの PATH に何も足していない (winget が
  足した WinGet\Links は、ほかの portable の道具と共有なので触らない)

claude.exe が動いている間は置き換えられないので、入れ替え・外すが要るときに置き場所 (前の winget の置き場所も) の claude.exe が動いていれば
(Windows で Claude Code の会話を開いていれば)、何も変えずに止める (止めはしない)。WSL の claude は別のもの (Linux の home-manager が同じ版で
入れる) で、ここでは見ない。管理者は要らず、アプリと機能 (ARP) には載らない。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。Windows PowerShell 5.1 と
PowerShell 7 の両方で動く書き方にする (win/README.md の「dotfiles.ps1 を書くときの注意」)。

.PARAMETER Check
今の状態と固定した版との差を出すだけで、何も変えない (署名の合わない exe には --version も打たない)。揃っていれば終了コード 0、差があれば 1、
入っていなければ 3、確かめられない (固定した版のファイルの誤り・思わぬ例外) なら 2。この PC の CPU に合う zip が無ければ、入っていなくても 1。

.PARAMETER IfMissing
入っていなければ固定した版を入れる (前に winget で入れたものがあれば外す)。入っていれば -Check と同じで、何も変えない (runner の
dotfiles apply が使う)。

.PARAMETER ReleasesFile
固定した版と sha256 を書いたファイル。既定は script の隣の claude-code-releases.json (win/manifest.toml が repo の nix/pkgs/claude-code/releases.json を
配る)。clone の win\claude-code\ から打ったときは、隣に無ければ clone の nix\pkgs\claude-code\releases.json を読む。runner は clone のものを渡す。

.PARAMETER InstallDir
claude.exe を置くディレクトリ。既定は %LOCALAPPDATA%\Programs\claude-code。試すときだけ一時ディレクトリへ向ける (既定でなければ、ユーザーの
PATH にも、前に winget で入れた Claude Code にも、自動更新の設定にも触らない・見ない)。
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$IfMissing,
    [string]$ReleasesFile = '',
    [string]$InstallDir = ''
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-ClaudeCode.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 32 bit の PowerShell から呼ばれても OS の arch を見る (PROCESSOR_ARCHITEW6432 が先)
function Get-ClaudeCodeArchitecture {
    param([string]$Architecture, [string]$Architecture6432)
    if ($Architecture6432) { return $Architecture6432 }
    $Architecture
}

# arch → zip の target (releases.json の sha256 の名前。asset の名前 claude-<target>.zip の <target> と同じ)。zip が無い arch は $null
function Get-ClaudeCodeTarget {
    param([string]$Architecture)
    if ($Architecture -eq 'AMD64') { return 'win32-x64' }
    if ($Architecture -eq 'ARM64') { return 'win32-arm64' }
    $null
}

# 固定した版のファイル (claude-code-releases.json) の中身を、版 (Version) と target ごとの sha256 (Sha256) にする。書き方の誤りは
# Test-ClaudeCodePins が見る。JSON でなければ例外
function ConvertFrom-ClaudeCodeReleases {
    param([string]$Text)
    $json = $Text | ConvertFrom-Json -ErrorAction Stop
    $version = $null
    $sha = [ordered]@{}
    if ($null -ne $json) {
        $v = $json.PSObject.Properties['version']
        if ($null -ne $v) { $version = $v.Value }
        $s = $json.PSObject.Properties['sha256']
        if (($null -ne $s) -and ($s.Value -is [System.Management.Automation.PSCustomObject])) {
            foreach ($p in $s.Value.PSObject.Properties) { $sha[$p.Name] = $p.Value }
        }
    }
    [pscustomobject]@{ Version = $version; Sha256 = $sha }
}

# 固定した版と、この PC の target の sha256 の書き方が正しいか。誤りがあれば理由、無ければ $null (\A・\z と [0-9] にするのは、$ が末尾の改行の
# 前でも合い、\d が全角などの数字にも合うため)。target が無ければ (zip の無い arch) 版だけを見る
function Test-ClaudeCodePins {
    param($Pins, [string]$Target)
    if ("$($Pins.Version)" -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+\z') { return "version が版の形 (例 2.1.354) でない: $($Pins.Version)" }
    if (-not $Target) { return $null }
    $sha = if ($Pins.Sha256.Contains($Target)) { $Pins.Sha256[$Target] } else { $null }
    if ("$sha" -cnotmatch '\A[0-9a-f]{64}\z') { return "sha256 の $Target が 64 桁の小文字の hex でない: $sha" }
    $null
}

# 固定した版の release の zip の URL
function Get-ClaudeCodeZipUrl {
    param([string]$Version, [string]$Target)
    "https://github.com/anthropics/claude-code/releases/download/v$Version/claude-$Target.zip"
}

# Anthropic の exe の署名の発行先の頭 (CN・O・L・S・C)。2026-12-22 に 2.1.354 の claude.exe を Linux の osslsigncode と openssl で読んだもの
# (Windows の Get-AuthenticodeSignature ではまだ見ていない。win/README.md の「Claude Code」の確かめ方で見る)。証明書は DigiCert の EV のコード署名
# のもので、ASN.1 の並びは jurisdictionC・jurisdictionST・businessCategory・serialNumber・C・ST・L・O・CN。Windows の Subject は並びを逆にして
# 出すので、この頭の後ろに EV の属性 (`, SERIALNUMBER=4860621, OID.2.5.4.15=Private Organization, OID.1.3.6.1.4.1.311.60.2.1.2=Delaware,
# OID.1.3.6.1.4.1.311.60.2.1.3=US` の見込み) が続く。変わったら入れずに止まる (win/README.md の「Claude Code の新しい版が出たとき」)
$ClaudeCodePublisher = 'CN="Anthropic, PBC", O="Anthropic, PBC", L=San Francisco, S=California, C=US'

# 発行先が Anthropic か: 上の頭とちょうど同じか、頭の直後が「, 」(EV の属性が続く)。名前の一部だけを見ると、CN の重なり
# (CN="Anthropic, PBC", CN=…) や、所在地の違う同じ名前の組織の証明書を通してしまう (Install-Codex.ps1 の Test-CodexSignature と同じ見方)
function Test-ClaudeCodePublisher {
    param([string]$Subject)
    ($Subject -ceq $ClaudeCodePublisher) -or $Subject.StartsWith("$ClaudeCodePublisher, ", [StringComparison]::Ordinal)
}

# exe の署名 (Status・Subject・Issuer) が Anthropic の正しい署名か。違えば理由、合えば $null。証明書は年ごとに替わりうるので指紋ではなく、
# 発行先 (Test-ClaudeCodePublisher) と、発行元の形 (DigiCert Trusted G4 Code Signing RSA4096 SHA384 <年> CA<番号>。2.1.354 は 2021 CA1) で照らす
function Test-ClaudeCodeSignature {
    param($Signature)
    if ($null -eq $Signature) { return '署名を確かめられない (Get-AuthenticodeSignature が使えない)' }
    if ("$($Signature.Status)" -ne 'Valid') { return "署名が Valid でない ($($Signature.Status))" }
    if (-not (Test-ClaudeCodePublisher -Subject "$($Signature.Subject)")) { return "発行先が Anthropic ($ClaudeCodePublisher) でない ($($Signature.Subject))" }
    if ("$($Signature.Issuer)" -cnotmatch '\ACN=DigiCert Trusted G4 Code Signing RSA4096 SHA384 [0-9]{4} CA[0-9], O="DigiCert, Inc\.", C=US\z') {
        return "発行元が DigiCert の Code Signing の CA でない ($($Signature.Issuer))"
    }
    $null
}

# 署名を読めて、しかも合わないか (読めないだけなら $false)。合わない exe は動かさず (--version も打たない)、版によらず入れ直す
function Test-ClaudeCodeSignatureRejected {
    param($Signature)
    ($null -ne $Signature) -and [bool](Test-ClaudeCodeSignature -Signature $Signature)
}

# claude --version の出力 ("2.1.354 (Claude Code)") から版を拾う。(Claude Code) の付かない数字だけの行は版と読まない。無ければ $null
function Get-ClaudeCodeVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        if ("$line" -match '^\s*(?<v>[0-9]+\.[0-9]+\.[0-9]+)\s+\(Claude Code\)\s*$') { return $Matches['v'] }
    }
    $null
}

# 版の大小 (-1・0・1)。比べられなければ $null
function Compare-ClaudeCodeVersion {
    param([string]$A, [string]$B)
    $va = $null
    $vb = $null
    if (-not [version]::TryParse("$A", [ref]$va) -or -not [version]::TryParse("$B", [ref]$vb)) { return $null }
    [Math]::Sign($va.CompareTo($vb))
}

# することを決める。install (入っていない) / repair (署名が合わない・版が読めない) / change (版が固定と違う) / none
function Get-ClaudeCodePlan {
    param($State, [string]$Version)
    if (-not $State.ExeExists) { return 'install' }
    if ($State.Rejected -or (-not $State.Installed)) { return 'repair' }
    if ($State.Installed -cne $Version) { return 'change' }
    'none'
}

# 入れ替えの向き (up・down)。比べられない・同じなら $null
function Get-ClaudeCodeDirection {
    param([string]$Installed, [string]$Version)
    $c = Compare-ClaudeCodeVersion -A $Installed -B $Version
    if ($null -eq $c) { return $null }
    if ($c -lt 0) { return 'up' }
    if ($c -gt 0) { return 'down' }
    $null
}

# PATH の 1 つの要素が $Dir を指すか。前後の空白と " を落とし、%VAR% を展開し、末尾の \ を落としてから、大文字小文字を区別せずに比べる
# (Install-Codex.ps1 と同じ)
function Test-ClaudeCodePathEntry {
    param([string]$Entry, [string]$Dir)
    $value = [Environment]::ExpandEnvironmentVariables($Entry.Trim().Trim('"')).TrimEnd('\')
    if (-not $value) { return $false }
    $value -ieq $Dir.TrimEnd('\')
}

# PATH の値 (; 区切り) に、$Dir を指す要素がいくつあるか
function Get-ClaudeCodePathEntryCount {
    param([string]$Raw, [string]$Dir)
    @(($Raw -split ';') | Where-Object { Test-ClaudeCodePathEntry -Entry $_ -Dir $Dir }).Count
}

# $Dir を末尾に足した PATH の生の値 (末尾の ; を落として ;<Dir>)。既にあれば変えない (Install-Codex.ps1 と同じ)
function Get-ClaudeCodePathValueWithEntry {
    param([string]$Raw, [string]$Dir)
    if ((Get-ClaudeCodePathEntryCount -Raw $Raw -Dir $Dir) -gt 0) { return $Raw }
    if ($Raw) { return "$($Raw.TrimEnd(';'));$Dir" }
    $Dir
}

# PATH (; 区切り) の前から、claude と打って引かれるもの (claude.exe・.cmd・.bat・.ps1) を探す。無ければ $null。$Exists はファイルがあるかを
# 答える scriptblock (試験は偽物を渡す)。パスは \ でつなぐ (Linux の pwsh で流す試験でも Windows の形で組む)
function Resolve-ClaudeCodeOnPath {
    param([string]$PathValue, [scriptblock]$Exists)
    foreach ($entry in ($PathValue -split ';')) {
        $dir = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"')).TrimEnd('\')
        if (-not $dir) { continue }
        foreach ($name in @('claude.exe', 'claude.cmd', 'claude.bat', 'claude.ps1')) {
            $candidate = "$dir\$name"
            if (& $Exists $candidate) { return $candidate }
        }
    }
    $null
}

# PATH で引かれる claude の種類。ours (dotfiles の置き場所) / winget (前に winget で入れたもの。WinGet\Links の claude.exe か、winget の置き場所の
# 下) / other (ほか。native の installer の %USERPROFILE%\.local\bin\claude.exe・npm の claude.cmd など) / none (見つからない)
function Get-ClaudeCodePathKind {
    param([string]$Resolved, [string]$InstallDir, [string]$LegacyDir, [string]$LinksDir)
    if (-not $Resolved) { return 'none' }
    $cut = $Resolved.LastIndexOf('\')
    $dir = if ($cut -gt 0) { $Resolved.Substring(0, $cut) } else { '' }
    if ($dir -ieq $InstallDir.TrimEnd('\')) { return 'ours' }
    if ($dir -ieq $LinksDir.TrimEnd('\')) { return 'winget' }
    if ($Resolved.StartsWith($LegacyDir.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) { return 'winget' }
    'other'
}

# 前に winget で入れた Claude Code の形。winget (winget の記録 (アプリと機能の行) がある。winget uninstall で外せる) / leftover (記録は無いが、
# 置き場所か WinGet\Links\claude.exe が残っている) / $null (無い)
function Get-ClaudeCodeLegacyKind {
    param([bool]$Arp, [bool]$PackageDir, [bool]$Link)
    if ($Arp) { return 'winget' }
    if ($PackageDir -or $Link) { return 'leftover' }
    $null
}

# プロセスの実行ファイルが、どれかのディレクトリの下にあるか、どれかのファイルそのものか (大文字小文字を区別しない)
function Test-ClaudeCodeBusyEntry {
    param([string]$Path, [string[]]$Dirs, [string[]]$Files = @())
    if (-not $Path) { return $false }
    foreach ($dir in @($Dirs | Where-Object { $_ })) {
        if ($Path.StartsWith($dir.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    foreach ($file in @($Files | Where-Object { $_ })) {
        if ($Path -ieq $file) { return $true }
    }
    $false
}

# 自動更新を止める環境変数の名前 (DISABLE_AUTOUPDATER は自動更新だけ、DISABLE_UPDATES は claude update・claude install も止める。どちらかで足りる)
$ClaudeCodeAutoUpdateNames = @('DISABLE_AUTOUPDATER', 'DISABLE_UPDATES')

# 値が自動更新を止める値か ('1'・'true'。前後の空白と大文字小文字を問わない)
function Test-ClaudeCodeTruthy {
    param([string]$Value)
    "$Value".Trim().ToLowerInvariant() -in @('1', 'true')
}

# 自動更新を止めている所 (無ければ $null)。$SettingsEnv は settings.json の env、$UserEnv・$MachineEnv はユーザー・マシンの環境変数の、名前 →
# 値の表 (読めなければ $null)。名前ごとに settings.json (dotfiles の runner の手順 claude-env が書く所)・ユーザー・マシンの順に見る
function Get-ClaudeCodeAutoUpdateStop {
    param($SettingsEnv, $UserEnv, $MachineEnv, [string]$SettingsPath)
    foreach ($name in $ClaudeCodeAutoUpdateNames) {
        if (($null -ne $SettingsEnv) -and (Test-ClaudeCodeTruthy -Value $SettingsEnv[$name])) { return "$SettingsPath の env の $name" }
        if (($null -ne $UserEnv) -and (Test-ClaudeCodeTruthy -Value $UserEnv[$name])) { return "ユーザーの環境変数 $name" }
        if (($null -ne $MachineEnv) -and (Test-ClaudeCodeTruthy -Value $MachineEnv[$name])) { return "マシンの環境変数 $name" }
    }
    $null
}

# settings.json の中身から、env の自動更新を止める名前の値の表を作る。JSON でない・表でない・env が表でなければ $null
function ConvertFrom-ClaudeCodeSettingsEnv {
    param([string]$Text)
    if (-not $Text) { return $null }
    try {
        $json = $Text | ConvertFrom-Json -ErrorAction Stop
    } catch {
        return $null
    }
    if ($json -isnot [System.Management.Automation.PSCustomObject]) { return $null }
    $envProp = $json.PSObject.Properties['env']
    if (($null -eq $envProp) -or ($envProp.Value -isnot [System.Management.Automation.PSCustomObject])) { return $null }
    $table = @{}
    foreach ($name in $ClaudeCodeAutoUpdateNames) {
        $p = $envProp.Value.PSObject.Properties[$name]
        $table[$name] = if ($null -ne $p) { "$($p.Value)" } else { $null }
    }
    $table
}

# 直すこと。Sync は Install-ClaudeCode で直るもの (version・path・legacy)、Manual は人が ※ の手順で直すもの (arch・other・elevated・no-winget・
# leftover・autoupdate)。置き場所が既定でなければ (試すとき)、ユーザーの PATH・前の winget のもの・自動更新は見ない
function Get-ClaudeCodeProblems {
    param($State)
    $sync = @()
    $manual = @()
    if (-not $State.Target) { $manual += 'arch' }
    if ($State.Plan -in @('change', 'repair')) { $sync += 'version' }
    if ($State.Default) {
        if (($State.Plan -ne 'install') -and (-not $State.PathListed)) { $sync += 'path' }
        switch ($State.Legacy) {
            'winget' {
                if ($State.Elevated) { $manual += 'elevated' }
                elseif (-not $State.Winget) { $manual += 'no-winget' }
                else { $sync += 'legacy' }
            }
            'leftover' { $manual += 'leftover' }
        }
        if ($State.PathKind -eq 'other') { $manual += 'other' }
        if (-not $State.AutoUpdateStop) { $manual += 'autoupdate' }
    }
    [pscustomobject]@{ Sync = $sync; Manual = $manual }
}

# 終了コード: 0 揃っている / 1 差がある (この PC の CPU に合う zip が無ければ、入っていなくても 1) / 3 入っていない
function Get-ClaudeCodeExitCode {
    param($State, $Problems)
    if (-not $State.Target) { return 1 }
    if ($State.Plan -eq 'install') { return 3 }
    if ((@($Problems.Sync).Count -gt 0) -or (@($Problems.Manual).Count -gt 0)) { return 1 }
    0
}

# 揃える前に止める理由。無ければ $null。busy: 入れ替えるのに、置き場所の claude.exe が動いている (置き換えられない)
function Get-ClaudeCodeApplyBlocker {
    param($State)
    if (($State.Plan -in @('change', 'repair')) -and (@($State.Busy).Count -gt 0)) { return 'busy' }
    $null
}

# 署名の行の字
function Format-ClaudeCodeSignatureText {
    param($State)
    if ($State.Rejected) { return "$(Test-ClaudeCodeSignature -Signature $State.Signature) → 入れ直す (動かさない)" }
    if ($null -eq $State.Signature) { return '確かめられない (Get-AuthenticodeSignature が使えない)' }
    'Anthropic, PBC (Valid。発行元は DigiCert の Code Signing の CA)'
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。直すことがある行だけ先頭に ⚠ を付け、ほかは 2 字下げる。ずれそのものではないこと
# (動いている claude) と、人が直すことの直し方は ※ で添える。見出しの「Claude Code (GitHub の release の zip」は Windows の runner が読む
function Format-ClaudeCodeState {
    param($State, $Pins, $Locations)
    $direction = switch ($State.Direction) { 'up' { ' (上げる)' } 'down' { ' (下げる)' } default { '' } }
    $planText = switch ($State.Plan) {
        'install' { '入れる' }
        'change' { "入れ替える$direction" }
        'repair' { '入れ直す' }
        default { 'そのまま' }
    }
    $targetText = if ($State.Target) { $State.Target } else { "この PC の CPU ($($State.Architecture)) の zip は無い" }
    $installedText = if (-not $State.ExeExists) { '入っていない' }
    elseif ($State.Rejected) { '不明 (署名が合わないので claude --version を打たない)' }
    elseif ($State.Installed) { "$($State.Installed) (claude --version)" }
    else { '不明 (claude --version が読めない)' }
    $rows = @(
        @{ Text = "Claude Code (GitHub の release の zip、$($Locations.InstallDir))"; Warn = $false; Indent = $false }
        @{ Text = "入っている版     : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版       : $($Pins.Version) ($targetText) → $planText"; Warn = ($State.Plan -ne 'none'); Indent = $true }
    )
    if ($State.ExeExists) {
        $rows += @{ Text = "署名             : $(Format-ClaudeCodeSignatureText -State $State)"; Warn = [bool]$State.Rejected; Indent = $true }
    }
    if ($State.Default) {
        $pathText = if ($State.PathListed) { "$($Locations.InstallDir) あり" } else { "$($Locations.InstallDir) 無し → 足す" }
        $rows += @{ Text = "ユーザーの PATH  : $pathText"; Warn = (($State.Plan -ne 'install') -and (-not $State.PathListed)); Indent = $true }
    } else {
        $rows += @{ Text = 'ユーザーの PATH  : 触らない (置き場所が既定でない)'; Warn = $false; Indent = $true }
    }
    $resolvedText = switch ($State.PathKind) {
        'ours' { $State.PathResolved }
        'winget' { "$($State.PathResolved) (前に winget で入れたもの)" }
        'other' { "$($State.PathResolved) (dotfiles のものではない)" }
        default { '見つからない' }
    }
    $rows += @{ Text = "PATH の claude   : $resolvedText"; Warn = ($State.Default -and ($State.PathKind -eq 'other')); Indent = $true }
    if ($State.Default) {
        $legacyText = switch ($State.Legacy) {
            'winget' {
                if ($State.Elevated) { '入っている (Anthropic.ClaudeCode の portable) → 外す (昇格した会話では winget が外さない)' }
                elseif (-not $State.Winget) { '入っている (Anthropic.ClaudeCode の portable) → 外す (winget が見つからない)' }
                else { '入っている (Anthropic.ClaudeCode の portable) → pin を外して winget uninstall で外す' }
            }
            'leftover' { "winget の記録は無いが残っている ($(@($State.LegacyLeftovers) -join '・'))" }
            default { '無い' }
        }
        $rows += @{ Text = "winget の claude : $legacyText"; Warn = [bool]$State.Legacy; Indent = $true }
        $autoText = if ($State.AutoUpdateStop) { "止めてある ($($State.AutoUpdateStop))" } else { '止まっていない (DISABLE_AUTOUPDATER が無い) → dotfiles apply --steps claude-env で止める' }
        $rows += @{ Text = "自動更新         : $autoText"; Warn = (-not $State.AutoUpdateStop); Indent = $true }
    }
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    $note = {
        param([string]$Text)
        [pscustomobject]@{ Text = "※ $Text"; Warn = $false }
    }
    if ((@($State.Busy).Count -gt 0) -and ($State.Plan -in @('change', 'repair'))) {
        & $note "置き場所の claude.exe が $(@($State.Busy).Count) 個動いている。入れ替えるには、Windows で開いている Claude Code の会話 (ほかの端末の会話も) を閉じてから Install-ClaudeCode を打ち直す (このスクリプトは止めない)"
    }
    if ((@($State.LegacyBusy).Count -gt 0) -and ($State.Legacy -eq 'winget')) {
        & $note "前に winget で入れた claude が $(@($State.LegacyBusy).Count) 個動いている。外すには、Windows で開いている Claude Code の会話を閉じてから Install-ClaudeCode を打ち直す"
    }
    $problems = Get-ClaudeCodeProblems -State $State
    foreach ($m in @($problems.Manual)) {
        switch ($m) {
            'arch' { & $note "Claude Code の Windows の zip は x64 と arm64 だけ。この PC ($($State.Architecture)) には入れない" }
            'other' {
                $cut = "$($State.PathResolved)".LastIndexOf('\')
                $dir = if ($cut -gt 0) { "$($State.PathResolved)".Substring(0, $cut) } else { "$($State.PathResolved)" }
                & $note "PATH のずれは Install-ClaudeCode では直らない。$dir の claude を外す (native の installer・claude install・claude update が入れたものなら %USERPROFILE%\.local\bin\claude.exe と %USERPROFILE%\.local\share\claude を消す。npm の @anthropic-ai/claude-code なら npm uninstall -g @anthropic-ai/claude-code) か、$dir をユーザーの PATH から外す (win/README.md の「Claude Code」)"
            }
            'elevated' { & $note '昇格していない PowerShell (デスクトップの普通の端末) で Install-ClaudeCode を打ち直す (winget 1.30 は、昇格した会話から user スコープの portable を外すのを断る。win/README.md の「Claude Code」)' }
            'no-winget' { & $note 'winget を入れて (dotfiles apply の手順 winget)、Install-ClaudeCode を打ち直すか、アプリと機能から Claude Code (Anthropic.ClaudeCode) を外す' }
            'leftover' { & $note "winget の記録の無い残りなので、Install-ClaudeCode は消さない。中身を見て、要らなければ消す ($(@($State.LegacyLeftovers) -join '・'))" }
            'autoupdate' { & $note "Claude Code は置き場所によらず自分を native と読み、自動更新で %USERPROFILE%\.local\bin と %USERPROFILE%\.local\share\claude に新しい版を入れて、固定した版から外れうる。dotfiles apply --steps claude-env を流して止める ($($Locations.Settings) の env に DISABLE_AUTOUPDATER=1 を書く。win/README.md の「Claude Code」)" }
        }
    }
}

# 締めの行 (Windows の runner が「→ Install-ClaudeCode で入れる」「→ Install-ClaudeCode で揃える」「→ ※ の手順で直す」と、人が直す行の字を
# 読む)。揃っていれば何も返さない
function Format-ClaudeCodeVerdict {
    param($State, $Problems)
    if (-not $State.Target) {
        "⚠️ この PC の CPU ($($State.Architecture)) に合う Claude Code の zip が無い → ※ の手順で直す ⚠️"
        return
    }
    if ($State.Plan -eq 'install') { '⚠️ Claude Code が入っていない → Install-ClaudeCode で入れる ⚠️' }
    elseif (@($Problems.Sync).Count -gt 0) { '⚠️ Claude Code が固定した版・置き場所と揃っていない → Install-ClaudeCode で揃える ⚠️' }
    foreach ($m in @($Problems.Manual)) {
        switch ($m) {
            'other' { '⚠️ PATH で dotfiles の claude より先に別の claude が引かれる → ※ の手順で直す ⚠️' }
            'elevated' { '⚠️ 昇格した PowerShell では winget が前の Claude Code (Anthropic.ClaudeCode) を外せない → ※ の手順で直す ⚠️' }
            'no-winget' { '⚠️ winget が見つからず、前に winget で入れた Claude Code (Anthropic.ClaudeCode) を外せない → ※ の手順で直す ⚠️' }
            'leftover' { '⚠️ 前に winget で入れた Claude Code の残りがある → ※ の手順で直す ⚠️' }
            'autoupdate' { '⚠️ Claude Code の自動更新が止まっていない → ※ の手順で直す ⚠️' }
        }
    }
}

# 置き場所 (既定は %LOCALAPPDATA%\Programs\claude-code。claude.exe はその直下で、そのディレクトリを PATH に足す)・前に winget で入れたものの
# 場所・自動更新の設定を読む settings.json。パスは \ でつなぐ
function Get-ClaudeCodeLocations {
    param([string]$InstallDir, [string]$LocalAppData, [string]$UserProfile)
    $default = "$($LocalAppData.TrimEnd('\'))\Programs\claude-code"
    $dir = if ($InstallDir) { $InstallDir.TrimEnd('\') } else { $default }
    $winget = "$($LocalAppData.TrimEnd('\'))\Microsoft\WinGet"
    [pscustomobject]@{
        InstallDir = $dir
        Exe        = "$dir\claude.exe"
        Default    = ($dir -ieq $default)
        LegacyDir  = "$winget\Packages\Anthropic.ClaudeCode_Microsoft.Winget.Source_8wekyb3d8bbwe"
        LinksDir   = "$winget\Links"
        LegacyLink = "$winget\Links\claude.exe"
        Settings   = "$($UserProfile.TrimEnd('\'))\.claude\settings.json"
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (実機で -Check と、置き場所を一時ディレクトリに向けた本番を打って確かめる。
# 流れは Install-ClaudeCode.Tests.ps1 が偽物に差し替えて確かめる)
# ---------------------------------------------------------------------------

# winget の記録 (アプリと機能の行。winget の portable は HKCU の Uninstall の下に <パッケージ ID>_<ソース> で書く)
$ClaudeCodeLegacyArpKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Anthropic.ClaudeCode_Microsoft.Winget.Source_8wekyb3d8bbwe'

function Invoke-ClaudeCodeNative {
    param([string]$FilePath, [string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    $lines = @(& $FilePath @Arguments 2>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $lines }
}

# winget を打つ (出力の文字を UTF-8 で読み、進み具合の行を落とす)。終了コードと行を返す
function Invoke-ClaudeCodeWinget {
    param([string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    $saved = $null
    try {
        if ([Console]::OutputEncoding.CodePage -ne 65001) {
            $current = [Console]::OutputEncoding
            [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
            $saved = $current
        }
    } catch {
        $saved = $null
    }
    try {
        $lines = & winget @Arguments 2>&1 | ForEach-Object { "$_" } |
            Where-Object { $_ -notmatch '^\s*[-\\|/]?\s*$' -and $_ -notmatch '[\u2588\u2592]' }
        $code = $LASTEXITCODE
    } finally {
        if ($null -ne $saved) {
            try { [Console]::OutputEncoding = $saved } catch { $null = $_ }
        }
    }
    [pscustomobject]@{ ExitCode = $code; Lines = @($lines) }
}

# 今の PowerShell が UAC で昇格した token (TokenElevationTypeFull) で動いているか (win/winget/WingetPortable.ps1 の Test-WingetElevated と
# 同じ見方。winget 1.30 が user スコープの portable を断る条件)。読めなければ昇格していないとする
function Test-ClaudeCodeElevated {
    try {
        if (-not ('DotfilesClaudeCode.TokenInfo' -as [type])) {
            Add-Type -Namespace DotfilesClaudeCode -Name TokenInfo -MemberDefinition @'
[DllImport("advapi32.dll", SetLastError = true)]
public static extern bool GetTokenInformation(IntPtr token, int infoClass, out int info, int length, out int returnLength);
'@
        }
        $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
        $type = 0
        $returned = 0
        # 18 は TokenElevationType。1 = Default、2 = Full (UAC で昇格した)、3 = Limited
        if ([DotfilesClaudeCode.TokenInfo]::GetTokenInformation($identity.Token, 18, [ref]$type, 4, [ref]$returned)) { return ($type -eq 2) }
    } catch {
        $null = $_
    }
    $false
}

# <exe> --version を打って版を読む。止まっても打ち切る。読めなければ $null
function Get-ClaudeCodeExeVersion {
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
        Get-ClaudeCodeVersionFromOutput -Lines ($stdout.Result -split "`r?`n")
    } catch {
        $null
    }
}

# exe の Authenticode の署名 (Status・Subject・Issuer)。読めなければ $null。PowerShell 7 から起こした Windows PowerShell 5.1 などで、
# PSModulePath が 7 の場所を指していると Get-AuthenticodeSignature のモジュールを読めないので、5.1 の場所から読み直す
function Get-ClaudeCodeSignature {
    param([string]$Path)
    $sig = $null
    try {
        $sig = Get-AuthenticodeSignature -LiteralPath $Path -ErrorAction Stop
    } catch {
        try {
            Import-Module (Join-Path $PSHOME 'Modules\Microsoft.PowerShell.Security\Microsoft.PowerShell.Security.psd1') -ErrorAction Stop
            $sig = Get-AuthenticodeSignature -LiteralPath $Path -ErrorAction Stop
        } catch {
            return $null
        }
    }
    $cert = $sig.SignerCertificate
    $subject = if ($cert) { $cert.Subject } else { $null }
    $issuer = if ($cert) { $cert.Issuer } else { $null }
    [pscustomobject]@{ Status = "$($sig.Status)"; Subject = $subject; Issuer = $issuer }
}

# ファイルの sha256 (小文字の hex)。.NET で求める (Get-FileHash は PowerShell 7 から起こした 5.1 で見つからなくなる)
function Get-ClaudeCodeFileSha256 {
    param([string]$Path)
    $stream = [IO.File]::OpenRead($Path)
    try {
        $sha = [Security.Cryptography.SHA256]::Create()
        try {
            -join ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString('x2') })
        } finally {
            $sha.Dispose()
        }
    } finally {
        $stream.Close()
    }
}

# ユーザーの PATH の生の値 (%VAR% を展開しない) と値の型。無ければ '' と ExpandString
function Get-ClaudeCodeUserPathRaw {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $false)
    if ($null -eq $key) { return [pscustomobject]@{ Raw = ''; Kind = [Microsoft.Win32.RegistryValueKind]::ExpandString } }
    try {
        if ($key.GetValueNames() -contains 'Path') {
            return [pscustomobject]@{ Raw = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); Kind = $key.GetValueKind('Path') }
        }
        [pscustomobject]@{ Raw = ''; Kind = [Microsoft.Win32.RegistryValueKind]::ExpandString }
    } finally {
        $key.Close()
    }
}

# ユーザーの PATH を書き直す。値の型 (REG_EXPAND_SZ など) を保ち、user 変数を書いて消して、動いているプログラムに環境変数が変わったことを
# 知らせる (Install-Codex.ps1 と同じ)
function Set-ClaudeCodeUserPathRaw {
    param([string]$Value, $Kind)
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $key.SetValue('Path', $Value, $Kind)
    } finally {
        $key.Close()
    }
    [Environment]::SetEnvironmentVariable('DOTFILES_CLAUDE_CODE_PATH_REFRESH', '1', 'User')
    [Environment]::SetEnvironmentVariable('DOTFILES_CLAUDE_CODE_PATH_REFRESH', $null, 'User')
}

# $Dir をユーザーの PATH の末尾に足す (無いときだけ)。今のプロセスの PATH にも足す
function Add-ClaudeCodeUserPath {
    param([string]$Dir)
    $user = Get-ClaudeCodeUserPathRaw
    if ((Get-ClaudeCodePathEntryCount -Raw $user.Raw -Dir $Dir) -eq 0) {
        Set-ClaudeCodeUserPathRaw -Value (Get-ClaudeCodePathValueWithEntry -Raw $user.Raw -Dir $Dir) -Kind $user.Kind
        Write-Host "ユーザーの PATH に $Dir を足した (新しく開くシェルから claude と打てる)"
    }
    $env:Path = Get-ClaudeCodePathValueWithEntry -Raw $env:Path -Dir $Dir
}

# machine と user の PATH (新しく開くシェルの PATH の並び)
function Get-ClaudeCodeMachineUserPath {
    @([Environment]::GetEnvironmentVariable('Path', 'Machine'), [Environment]::GetEnvironmentVariable('Path', 'User')) -join ';'
}

# 自動更新を止めている所を読む (settings.json の env・ユーザーとマシンの環境変数)。settings.json が無い・読めなければ、その所は見ない
function Read-ClaudeCodeAutoUpdateStop {
    param([string]$SettingsPath)
    $settingsEnv = $null
    if (Test-Path -LiteralPath $SettingsPath -PathType Leaf) {
        try {
            $settingsEnv = ConvertFrom-ClaudeCodeSettingsEnv -Text ([IO.File]::ReadAllText((Convert-Path -LiteralPath $SettingsPath)))
        } catch {
            $settingsEnv = $null
        }
    }
    $userEnv = @{}
    $machineEnv = @{}
    foreach ($name in $ClaudeCodeAutoUpdateNames) {
        $userEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'User')
        $machineEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'Machine')
    }
    Get-ClaudeCodeAutoUpdateStop -SettingsEnv $settingsEnv -UserEnv $userEnv -MachineEnv $machineEnv -SettingsPath $SettingsPath
}

# 置き場所の下 (か、名指しのファイル) から起動して動いているプロセス。Win32_Process で見る (Process.Path は、32 bit の PowerShell から見た
# 64 bit のプロセスや、管理者で動くプロセスでは読めない)。読めなければ例外 (何も変えずに止まる)
function Get-ClaudeCodeBusyProcess {
    param([string[]]$Dirs, [string[]]$Files = @())
    foreach ($p in @(Get-CimInstance Win32_Process -ErrorAction Stop)) {
        if (Test-ClaudeCodeBusyEntry -Path $p.ExecutablePath -Dirs $Dirs -Files $Files) {
            [pscustomobject]@{ Id = $p.ProcessId; Name = $p.Name; Path = $p.ExecutablePath }
        }
    }
}

# ファイルかディレクトリを中身ごと消す。リンク (junction・symlink) はリンクだけを消し、先はたどらない。読み取り専用のファイルも消す
# (Install-Codex.ps1 の Remove-CodexTree と同じ)
function Remove-ClaudeCodeTree {
    param([IO.FileSystemInfo]$Item)
    $isLink = [bool]($Item.Attributes -band [IO.FileAttributes]::ReparsePoint)
    if (($Item -is [IO.DirectoryInfo]) -and -not $isLink) {
        foreach ($child in @($Item.EnumerateFileSystemInfos())) { Remove-ClaudeCodeTree -Item $child }
    }
    if ($Item.Attributes -band [IO.FileAttributes]::ReadOnly) {
        $Item.Attributes = $Item.Attributes -band (-bnot [IO.FileAttributes]::ReadOnly)
    }
    $Item.Delete()
}

# 名前を変える・消すのが、一時的に使われていて断られたときに打ち直す間隔と上限 (ミリ秒)。展開した exe に --version を打った直後は、その exe を
# Windows (Defender などのウイルス対策と見られる) が調べている間、exe のあるフォルダの名前を変えられない (アクセス拒否。Install-Codex.ps1 で
# 当たった。別の Windows の PC では、--version の直後から約 2〜2.4 秒で通った)。上限はその 10 倍より長く取る。長くするほど、本当に使われ続けて
# いるとき (動いている claude・置き場所を開いたエクスプローラーなど) に止まるまで長く待つ
function Get-ClaudeCodeIoRetryPolicy { [pscustomobject]@{ IntervalMs = 250; LimitMs = 30000 } }

# 打ち直す前に待つ (試験は差し替える)
function Wait-ClaudeCodeIoRetry {
    param([int]$Milliseconds)
    Start-Sleep -Milliseconds $Milliseconds
}

# 例外か、その内側の例外が、一時的に使われていて断られた IO の失敗か: UnauthorizedAccessException か、Win32 のエラー番号が 5
# (ERROR_ACCESS_DENIED)・32 (ERROR_SHARING_VIOLATION)・33 (ERROR_LOCK_VIOLATION) の IOException。.NET の Directory.Move は、フォルダの
# アクセス拒否を IOException (HResult 0x80070005) で投げる。PowerShell は .NET のメソッドの例外を MethodInvocationException で包むので、
# 内側までたどる。置き先がある (183)・見つからない (2・3) などは打ち直しても変わらないので $false
function Test-ClaudeCodeTransientIoError {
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

# 例外の一番内側の文 (MethodInvocationException の「"Move" を "2" 個の引数で呼び出し中に…」の包みを落とす)
function Get-ClaudeCodeInnerMessage {
    param([Exception]$Exception)
    $e = $Exception
    while ($null -ne $e.InnerException) { $e = $e.InnerException }
    $e.Message
}

# 置き場所のファイルが使われていて、名前を変えられない・消せないときの例外。本体はこの印を見て、ネットワークではなく、待つ・閉じる
# 直し方を出す
function New-ClaudeCodeLockedError {
    param([string]$Message)
    $e = New-Object System.Exception $Message
    $e.Data['ClaudeCodeLocked'] = $true
    $e
}

# 例外か、その内側の例外に、New-ClaudeCodeLockedError の印があるか
function Test-ClaudeCodeLockedError {
    param([Exception]$Exception)
    for ($e = $Exception; $null -ne $e; $e = $e.InnerException) {
        if ($e.Data.Contains('ClaudeCodeLocked')) { return $true }
    }
    $false
}

# $Action を打ち、一時的に使われていて断られたら (Test-ClaudeCodeTransientIoError)、間隔を置いて打ち直す。ほかの失敗はそのまま投げる。待った
# 時間の和か経った時間が上限を越えたら、New-ClaudeCodeLockedError を投げる。$What は何をするか (「<パス> の名前を claude-code に変える」の形。
# 知らせる文に使う)。$Action は呼ぶ側の変数を読む (GetNewClosure にすると、試験が差し替えた関数を引けない)。$Action の中ではこの関数の変数も
# 見えて、変数の名前は大文字小文字を区別しないので、この関数の変数は頭に ioRetry を付け、呼ぶ側の変数 ($Path など) とかち合わないようにする
function Invoke-ClaudeCodeIoRetry {
    param([scriptblock]$Action, [string]$What)
    $ioRetryPolicy = Get-ClaudeCodeIoRetryPolicy
    $ioRetryLimitSec = [int]($ioRetryPolicy.LimitMs / 1000)
    $ioRetryWatch = [Diagnostics.Stopwatch]::StartNew()
    $ioRetryWaited = 0
    $ioRetryDenied = 0
    while ($true) {
        try {
            & $Action
            return
        } catch {
            $ioRetryError = $_
            if (-not (Test-ClaudeCodeTransientIoError -Exception $ioRetryError.Exception)) { throw }
            $ioRetryDenied++
            if (($ioRetryWaited -ge $ioRetryPolicy.LimitMs) -or ($ioRetryWatch.ElapsedMilliseconds -ge $ioRetryPolicy.LimitMs)) {
                throw (New-ClaudeCodeLockedError -Message "$($What)ことが $ioRetryLimitSec 秒のあいだ $ioRetryDenied 回断られた: $(Get-ClaudeCodeInnerMessage -Exception $ioRetryError.Exception)")
            }
            if ($ioRetryDenied -eq 1) { Write-Host "    $($What)ことが断られた (ファイルがまだ使われている。走らせたばかりの exe はウイルス対策が調べていることがある)。$ioRetryLimitSec 秒まで打ち直す" }
            Wait-ClaudeCodeIoRetry -Milliseconds $ioRetryPolicy.IntervalMs
            $ioRetryWaited += $ioRetryPolicy.IntervalMs
        }
    }
}

# フォルダの名前を変える 1 回 (同じ親の下で。試験は差し替える)
function Move-ClaudeCodeDirectoryOnce {
    param([string]$Path, [string]$Destination)
    [IO.Directory]::Move($Path, $Destination)
}

# フォルダの名前を変える。一時的に断られたら打ち直す (Invoke-ClaudeCodeIoRetry)
function Move-ClaudeCodeDirectory {
    param([string]$Path, [string]$Destination)
    Invoke-ClaudeCodeIoRetry -What "$Path の名前を $(Split-Path -Leaf $Destination) に変える" -Action { Move-ClaudeCodeDirectoryOnce -Path $Path -Destination $Destination }
}

# ファイルかディレクトリを消す (リンクの先はたどらない。一時的に断られたら打ち直す)。消せなければ理由を出して $false
function Remove-ClaudeCodeItem {
    param([string]$Path)
    try {
        Invoke-ClaudeCodeIoRetry -What "$Path を消す" -Action { Remove-ClaudeCodeTree -Item (Get-Item -LiteralPath $Path -Force -ErrorAction Stop) }
        $true
    } catch {
        Write-Host "  $(Get-ClaudeCodeInnerMessage -Exception $_.Exception)"
        $false
    }
}

# 今の状態を読む (何も変えない。管理者は要らない)
function Get-ClaudeCodeState {
    param($Locations, $Pins, [string]$Target, [string]$Architecture)
    $exists = Test-Path -LiteralPath $Locations.Exe -PathType Leaf
    $signature = $null
    $rejected = $false
    $installed = $null
    $busy = @()
    if ($exists) {
        $signature = Get-ClaudeCodeSignature -Path $Locations.Exe
        $rejected = Test-ClaudeCodeSignatureRejected -Signature $signature
        if (-not $rejected) { $installed = Get-ClaudeCodeExeVersion -Exe $Locations.Exe -TimeoutMs 30000 }
        $busy = @(Get-ClaudeCodeBusyProcess -Dirs @($Locations.InstallDir))
    }
    $legacy = $null
    $legacyLeftovers = @()
    $legacyBusy = @()
    $pathListed = $false
    $elevated = $false
    $winget = $false
    $autoUpdateStop = $null
    if ($Locations.Default) {
        $user = Get-ClaudeCodeUserPathRaw
        $pathListed = (Get-ClaudeCodePathEntryCount -Raw $user.Raw -Dir $Locations.InstallDir) -gt 0
        $hasDir = Test-Path -LiteralPath $Locations.LegacyDir -PathType Container
        $hasLink = Test-Path -LiteralPath $Locations.LegacyLink
        $legacy = Get-ClaudeCodeLegacyKind -Arp (Test-Path -LiteralPath $ClaudeCodeLegacyArpKey) -PackageDir $hasDir -Link $hasLink
        if ($hasDir) { $legacyLeftovers += $Locations.LegacyDir }
        if ($hasLink) { $legacyLeftovers += $Locations.LegacyLink }
        if ($legacy -eq 'winget') {
            $legacyBusy = @(Get-ClaudeCodeBusyProcess -Dirs @($Locations.LegacyDir) -Files @($Locations.LegacyLink))
            $elevated = Test-ClaudeCodeElevated
            $winget = [bool](Get-Command winget -ErrorAction SilentlyContinue)
        }
        $autoUpdateStop = Read-ClaudeCodeAutoUpdateStop -SettingsPath $Locations.Settings
    }
    $resolved = Resolve-ClaudeCodeOnPath -PathValue (Get-ClaudeCodeMachineUserPath) -Exists { param($p) Test-Path -LiteralPath $p -PathType Leaf }
    $state = [pscustomobject]@{
        Architecture    = $Architecture
        Target          = $Target
        Default         = $Locations.Default
        ExeExists       = $exists
        Signature       = $signature
        Rejected        = $rejected
        Installed       = $installed
        Plan            = $null
        Direction       = $null
        Busy            = $busy
        PathListed      = $pathListed
        PathResolved    = $resolved
        PathKind        = Get-ClaudeCodePathKind -Resolved $resolved -InstallDir $Locations.InstallDir -LegacyDir $Locations.LegacyDir -LinksDir $Locations.LinksDir
        Legacy          = $legacy
        LegacyLeftovers = $legacyLeftovers
        LegacyBusy      = $legacyBusy
        Elevated        = $elevated
        Winget          = $winget
        AutoUpdateStop  = $autoUpdateStop
    }
    $state.Plan = Get-ClaudeCodePlan -State $state -Version $Pins.Version
    if ($state.Plan -eq 'change') { $state.Direction = Get-ClaudeCodeDirection -Installed $installed -Version $Pins.Version }
    $state
}

# 状態の表と締めの行を出す
function Write-ClaudeCodeState {
    param($State, $Pins, $Locations)
    foreach ($row in @(Format-ClaudeCodeState -State $State -Pins $Pins -Locations $Locations)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
    foreach ($line in @(Format-ClaudeCodeVerdict -State $State -Problems (Get-ClaudeCodeProblems -State $State))) {
        Write-Host $line -ForegroundColor Yellow
    }
}

# 落として入れられるか (curl.exe と System32\tar.exe)。入れられなければ理由、入れられれば $null
function Get-ClaudeCodeDownloadBlocker {
    param([string]$Tar)
    if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue) -or -not (Test-Path -LiteralPath $Tar -PathType Leaf)) {
        return 'curl.exe と System32\tar.exe が要る (Windows 10 1803 以降)'
    }
    $null
}

# curl.exe で落とす。落とせなければ例外。つながらない (30 秒)・転送が止まった (60 秒のあいだ 1 KB/s を下回る) ときは打ち切る
# (Install-Codex.ps1 と同じ)
function Save-ClaudeCodeDownload {
    param([string]$Url, [string]$OutFile)
    $result = Invoke-ClaudeCodeNative -FilePath 'curl.exe' -Arguments @('-fsSL', '--connect-timeout', '30', '--speed-limit', '1024', '--speed-time', '60', $Url, '-o', $OutFile)
    if ($result.ExitCode -ne 0) { throw "$Url を落とせない (curl.exe の終了コード $($result.ExitCode)) $($result.Lines -join ' ')" }
}

# 落としたファイルの sha256 を dotfiles の値と比べる。違えば例外
function Assert-ClaudeCodeSha256 {
    param([string]$Path, [string]$Expected)
    $got = Get-ClaudeCodeFileSha256 -Path $Path
    if ($got -ne $Expected) { throw "落とした zip の sha256 が $got で、dotfiles の値 $Expected と違う。入れない (release の asset が差し替えられたか、releases.json の書き誤り)" }
}

# 展開した exe の版を読むときに待つ時間 (ミリ秒) の並び。入れたばかりの exe は、初めて起こすときに Windows の走査 (Defender など) で遅れる・
# 起こせないことがあるので、読めなければ待つ時間を延ばして読み直す (claude.exe は約 330 MB で、走査に時間がかかる)
function Get-ClaudeCodeVersionTimeouts { @(10000, 30000, 60000) }

# 読み直す前に待つ (試験は差し替える)
function Wait-ClaudeCodeRetry { Start-Sleep -Seconds 3 }

# 展開した zip ($Dir) の claude.exe が、固定した版の Anthropic の claude.exe か。違えば例外: claude.exe があるか・署名・claude --version
# (読めなければ待つ時間を延ばして読み直す)
function Assert-ClaudeCodeExe {
    param([string]$Dir, [string]$Version)
    $exePath = Join-Path $Dir 'claude.exe'
    if (-not (Test-Path -LiteralPath $exePath -PathType Leaf)) { throw '落とした zip に claude.exe が無い。入れない' }
    $why = Test-ClaudeCodeSignature -Signature (Get-ClaudeCodeSignature -Path $exePath)
    if ($why) { throw "落とした claude.exe の $why。入れない" }
    $timeouts = @(Get-ClaudeCodeVersionTimeouts)
    $got = $null
    for ($i = 0; $i -lt $timeouts.Count; $i++) {
        $got = Get-ClaudeCodeExeVersion -Exe $exePath -TimeoutMs $timeouts[$i]
        if ($got) { break }
        if ($i -lt ($timeouts.Count - 1)) {
            Write-Host '    落とした claude.exe の版をまだ読めない (入れたばかりの exe は、初めて起こすときに遅れることがある)。読み直す'
            Wait-ClaudeCodeRetry
        }
    }
    if (-not $got) { throw "落とした claude.exe の版を読めない (claude.exe --version が $([int]($timeouts[-1] / 1000)) 秒までに答えない・起こせない)。入れない" }
    if ($got -cne $Version) { throw "落とした claude.exe の版が $got で、固定した版 $Version と違う。入れない" }
}

# 固定した版を入れる (入れ替え・入れ直しも同じ): zip を落とす → dotfiles の sha256 → 隣の <置き場所>.new に System32\tar.exe で展開 →
# claude.exe を確かめる → 前の版を <置き場所>.old に退けて入れ替え、.old を消す。入れ替えに失敗したら前の版を戻す
function Install-ClaudeCodeZip {
    param($Pins, [string]$Target, $Locations, [string]$Tar)
    $dir = $Locations.InstallDir
    $staging = "$dir.new"
    $old = "$dir.old"
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "install-claude-code-$PID"
    New-Item -ItemType Directory -Force $tmp | Out-Null
    try {
        $url = Get-ClaudeCodeZipUrl -Version $Pins.Version -Target $Target
        Write-Host "Claude Code $($Pins.Version) を落とす: $url"
        $archive = Join-Path $tmp "claude-$Target.zip"
        Save-ClaudeCodeDownload -Url $url -OutFile $archive
        Assert-ClaudeCodeSha256 -Path $archive -Expected $Pins.Sha256[$Target]
        New-Item -ItemType Directory -Force (Split-Path $dir) | Out-Null
        if ((Test-Path -LiteralPath $staging) -and -not (Remove-ClaudeCodeItem -Path $staging)) { throw (New-ClaudeCodeLockedError -Message "前の展開の残り $staging を消せない") }
        New-Item -ItemType Directory -Force $staging | Out-Null
        $unzip = Invoke-ClaudeCodeNative -FilePath $Tar -Arguments @('-xf', $archive, '-C', $staging)
        if ($unzip.ExitCode -ne 0) { throw "落とした zip を展開できない (tar.exe の終了コード $($unzip.ExitCode)) $($unzip.Lines -join ' ')" }
        Assert-ClaudeCodeExe -Dir $staging -Version $Pins.Version
        if ((Test-Path -LiteralPath $old) -and -not (Remove-ClaudeCodeItem -Path $old)) { throw (New-ClaudeCodeLockedError -Message "前の入れ替えの残り $old を消せない (動いている claude があれば終わらせる)") }
        # 名前を変える 2 か所は、一時的に断られたら打ち直す (展開した claude.exe と、入っている claude.exe は、どちらも --version を打った直後)
        $hadDir = Test-Path -LiteralPath $dir
        $moved = $false
        try {
            if ($hadDir) {
                Move-ClaudeCodeDirectory -Path $dir -Destination $old
                $moved = $true
            }
            Move-ClaudeCodeDirectory -Path $staging -Destination $dir
        } catch {
            $err = $_
            $now = if ($hadDir) { '前の版のまま' } else { '入れていない' }
            if ($moved -and -not (Test-Path -LiteralPath $dir)) {
                try {
                    Move-ClaudeCodeDirectory -Path $old -Destination $dir
                } catch {
                    $now = "前の版を $old から戻せなかった (Install-ClaudeCode を打ち直すと入れ直す)"
                }
            }
            $message = "置き場所 $dir を入れ替えられない ($(Get-ClaudeCodeInnerMessage -Exception $err.Exception))。$now"
            if (Test-ClaudeCodeLockedError -Exception $err.Exception) { throw (New-ClaudeCodeLockedError -Message $message) }
            throw $message
        }
        if (Test-Path -LiteralPath $old) { $null = Remove-ClaudeCodeItem -Path $old }
        Write-Host "Claude Code $($Pins.Version) を $dir に置いた (sha256・署名・版を確かめた)"
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $staging) { $null = Remove-ClaudeCodeItem -Path $staging }
    }
}

# 前に winget で入れた Claude Code を外す: pin を外す → winget uninstall。外せたら $true。前の Install-ClaudeCode はユーザーの PATH に何も
# 足していないので、PATH は触らない (winget が足した WinGet\Links はほかの portable の道具と共有。置き場所を PATH に足した形なら winget が抜く)
function Remove-ClaudeCodeLegacyWinget {
    param($Locations, $State)
    if (@($State.LegacyBusy).Count -gt 0) {
        Write-Host "前に winget で入れた claude が動いている ($(@($State.LegacyBusy | ForEach-Object { "PID $($_.Id)" }) -join '・'))。外すには、Windows で開いている Claude Code の会話を閉じてから Install-ClaudeCode を打ち直す" -ForegroundColor Yellow
        return $false
    }
    $pin = Invoke-ClaudeCodeWinget -Arguments @('pin', 'remove', '--id', 'Anthropic.ClaudeCode', '--exact', '--accept-source-agreements', '--disable-interactivity')
    if ($pin.ExitCode -eq 0) { Write-Host 'winget の Anthropic.ClaudeCode の pin を外した' }
    $uninstall = Invoke-ClaudeCodeWinget -Arguments @('uninstall', '--id', 'Anthropic.ClaudeCode', '--exact', '--source', 'winget', '--silent', '--accept-source-agreements', '--disable-interactivity')
    $ok = $uninstall.ExitCode -eq 0
    if ($ok) {
        Write-Host '前に winget で入れた Claude Code (Anthropic.ClaudeCode) を外した'
    } else {
        $code = if ($null -eq $uninstall.ExitCode) { '?' } else { '0x{0:X8}' -f [int32]$uninstall.ExitCode }
        Write-Host "前に winget で入れた Claude Code (Anthropic.ClaudeCode) を外せなかった (winget の終了コード $code)" -ForegroundColor Yellow
        foreach ($line in @($uninstall.Lines | Select-Object -Last 5)) { Write-Host "  $line" }
    }
    $ok
}

# 本体 (終了コードを返す)
function Invoke-InstallClaudeCode {
    param([switch]$Check, [switch]$IfMissing, $Pins, $Locations)
    $arch = Get-ClaudeCodeArchitecture -Architecture $env:PROCESSOR_ARCHITECTURE -Architecture6432 $env:PROCESSOR_ARCHITEW6432
    $target = Get-ClaudeCodeTarget -Architecture $arch
    $bad = Test-ClaudeCodePins -Pins $Pins -Target $target
    if ($bad) {
        Write-Host "固定した版の書き方が誤っている: $bad"
        return 2
    }
    $state = Get-ClaudeCodeState -Locations $Locations -Pins $Pins -Target $target -Architecture $arch
    Write-ClaudeCodeState -State $state -Pins $Pins -Locations $Locations
    $problems = Get-ClaudeCodeProblems -State $state
    $code = Get-ClaudeCodeExitCode -State $state -Problems $problems
    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        if ($code -eq 0) { Write-Host '揃っている (固定した版・ユーザーの PATH)' }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }
    if ((-not $target) -or (($state.Plan -ne 'install') -and (@($problems.Sync).Count -eq 0))) {
        Write-Host 'Install-ClaudeCode で直せるものは無い (上の ※ の行の手順で直す)'
        return 1
    }
    if ((Get-ClaudeCodeApplyBlocker -State $state) -eq 'busy') {
        Write-Host '置き場所の claude.exe が動いていて入れ替えられない。Windows で開いている Claude Code の会話 (ほかの端末の会話も) を閉じてから打ち直す (このスクリプトは止めない):' -ForegroundColor Yellow
        foreach ($p in @($state.Busy)) { Write-Host "  $($p.Id)  $($p.Path)" }
        return 1
    }

    if ($state.Plan -ne 'none') {
        # ここのパスは Join-Path で組まない (C: も SystemRoot も無い Linux の pwsh で流す試験でも組めるように)
        $tar = "$env:SystemRoot\System32\tar.exe"
        $blocker = Get-ClaudeCodeDownloadBlocker -Tar $tar
        if ($blocker) {
            Write-Host "入れられない: $blocker"
            return 1
        }
        try {
            Install-ClaudeCodeZip -Pins $Pins -Target $target -Locations $Locations -Tar $tar
        } catch {
            Write-Host "Claude Code を入れられなかった: $($_.Exception.Message)" -ForegroundColor Yellow
            if (Test-ClaudeCodeLockedError -Exception $_.Exception) {
                Write-Host '置き場所のファイルが使われていて、名前を変えられない・消せない (ウイルス対策が入れたばかりの exe を調べている・claude が動いている・エクスプローラーなどが置き場所を開いている)。しばらく待って Install-ClaudeCode を打ち直す。続くなら、Claude Code の会話と置き場所を開いているものを閉じてから打ち直す (dotfiles apply でも、もう一度入れにいく)'
            } else {
                Write-Host 'ネットワークを確かめて Install-ClaudeCode を打ち直す (dotfiles apply でも、もう一度入れにいく)'
            }
            return 1
        }
    }
    if ($Locations.Default) {
        Add-ClaudeCodeUserPath -Dir $Locations.InstallDir
        if (@($problems.Sync) -contains 'legacy') { $null = Remove-ClaudeCodeLegacyWinget -Locations $Locations -State $state }
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $again = Get-ClaudeCodeState -Locations $Locations -Pins $Pins -Target $target -Architecture $arch
    Write-ClaudeCodeState -State $again -Pins $Pins -Locations $Locations
    if ((Get-ClaudeCodeExitCode -State $again -Problems (Get-ClaudeCodeProblems -State $again)) -eq 0) {
        Write-Host '揃った (新しく開く PowerShell から claude と打てる。herdr-app の中の端末なら herdr-app を開き直してから)'
        return 0
    }
    Write-Host '⚠️ まだ揃っていないものがある (上の ⚠ と ※ の行) ⚠️' -ForegroundColor Yellow
    1
}

# 配った写しの名前 (win/manifest.toml が repo の nix/pkgs/claude-code/releases.json をこの名前で、この ps1 の隣へ配る。試験が manifest と比べる)
$ClaudeCodeReleasesFileName = 'claude-code-releases.json'

# 固定した版のファイル。-ReleasesFile が無ければ、隣の claude-code-releases.json (配った写し)、無ければ clone の nix\pkgs\claude-code\releases.json
# (clone の win\claude-code\ から打ったとき)
function Resolve-ClaudeCodeReleasesFile {
    param([string]$ReleasesFile, [string]$ScriptRoot)
    if ($ReleasesFile) { return $ReleasesFile }
    $sibling = Join-Path $ScriptRoot $ClaudeCodeReleasesFileName
    if (Test-Path -LiteralPath $sibling -PathType Leaf) { return $sibling }
    $repo = Split-Path -Parent (Split-Path -Parent $ScriptRoot)
    $clone = Join-Path (Join-Path (Join-Path (Join-Path $repo 'nix') 'pkgs') 'claude-code') 'releases.json'
    if (Test-Path -LiteralPath $clone -PathType Leaf) { return $clone }
    $sibling
}

# dot-source されたとき (試験) は関数だけを読み、本体は走らせない。思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで
# 届かず、-Command から呼んだとき外側の exit $LASTEXITCODE が中の curl.exe などの 0 を返して成功に見える
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        $file = Resolve-ClaudeCodeReleasesFile -ReleasesFile $ReleasesFile -ScriptRoot $PSScriptRoot
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {
            Write-Host "固定した版のファイル $file が無い (dotfiles apply で配る。repo では nix/pkgs/claude-code/releases.json)" -ForegroundColor Red
            exit 2
        }
        # 相対パスは PowerShell の今の場所で解く (.NET の ReadAllText はプロセスの作業ディレクトリで解くので、cd の後にずれる)
        $file = Convert-Path -LiteralPath $file
        $pins = ConvertFrom-ClaudeCodeReleases -Text ([IO.File]::ReadAllText($file))
        $dir = if ($InstallDir) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir) } else { '' }
        $locations = Get-ClaudeCodeLocations -InstallDir $dir -LocalAppData $env:LOCALAPPDATA -UserProfile $env:USERPROFILE
        exit (Invoke-InstallClaudeCode -Check:$Check -IfMissing:$IfMissing -Pins $pins -Locations $locations)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
