<#
.SYNOPSIS
Windows の Codex CLI (OpenAI のコーディング エージェントの CLI) を、GitHub の release (openai/codex) の package から、dotfiles が
固定した版で入れる・揃える。

.DESCRIPTION
dotfiles の win/codex/Install-Codex.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の Install-Codex から
呼ぶ (win/README.md の「Codex CLI」)。入れて揃えるのは Windows の runner の手順 codex (ホストの値の [tools] windowsCodex が on のマシン
だけ。既定はグループで決まり、all で on)。

版は dotfiles が決める。版と target ごとの sha256 は隣の codex-releases.json (repo の nix/pkgs/codex/releases.json を win/manifest.toml が
配る。Linux と macOS の codex と同じ版にするための 1 か所)。上げ方は win/README.md の「Codex CLI の新しい版が出たとき」。

入れ方:
- 固定した版の release (tag rust-v<版>) の codex-package-<target>.tar.gz (x64 は x86_64-pc-windows-msvc、arm64 は aarch64-pc-windows-msvc) を
  curl.exe で落とし、dotfiles の sha256 と照らしてから System32\tar.exe で展開し、package の形 (codex-package.json の layoutVersion・版・
  target・entrypoint と、公式の install.ps1 が見るファイル)・bin と codex-resources の exe の Authenticode (Valid で、発行先が OpenAI OpCo, LLC
  の全体、発行元が Microsoft ID Verified CS の CA)・codex --version を確かめる。合えば package の形のまま %LOCALAPPDATA%\Programs\codex に
  置き (隣の codex.new に展開し、前の版は codex.old に退けて入れ替える。名前を変える・消すのが一時的に断られたら 30 秒まで打ち直す)、その bin を
  ユーザーの PATH の末尾に足す
- codex は自分の exe の親 (bin) の隣の codex-package.json を読んで package の形と分かると、同梱の rg (codex-path\rg.exe)・helper
  (bin\codex-code-mode-host.exe など)・resources (sandbox の codex-resources\codex-command-runner.exe など) を使う (codex-rs の
  install-context)。名前を替えた写しや .cmd の shim は作らない
- 置き場所は ~/.codex/packages/standalone の下にしない。そこに置くと codex は公式の install.ps1 で入れたものと読み、最新の版へ上げる手
  (公式の install.ps1 を流し直す) を出す。ほかの置き場所の codex は、自分では上がらない
- 前に winget で入れた Codex CLI (OpenAI.Codex の portable。winget の記録 (アプリと機能の行) がある) があれば、新しい置き場所に入れた後に
  外す。前の Install-Codex がユーザーの PATH に足した codex-path の行 (winget の置き場所\codex-path) を先に抜き (winget uninstall は
  置き場所を PATH の文字列から部分一致で抜くので、残すと \codex-path に化ける)、winget の pin を外して winget uninstall を打ち、化けた行
  (\codex-path) が残っていれば抜く。winget 1.30 は、昇格した会話から user スコープの portable を外すのを断るので、昇格した会話では外さずに
  知らせる (UAC は出さない)。winget の記録が無いのに置き場所か WinGet\Links\codex.exe が残っていれば、消し方を知らせる (消さない)

codex.exe などが動いている間は置き換えられないので、入れ替え・外すが要るときに置き場所の exe が動いていれば、何も変えずに止める
(止めはしない)。管理者は要らず、アプリと機能 (ARP) には載らない。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。Windows PowerShell 5.1 と
PowerShell 7 の両方で動く書き方にする (win/README.md の「dotfiles.ps1 を書くときの注意」)。

.PARAMETER Check
今の状態と固定した版との差を出すだけで、何も変えない (署名の合わない exe には --version も打たない)。揃っていれば終了コード 0、差があれば 1、
入っていなければ 3、確かめられない (固定した版のファイルの誤り・思わぬ例外) なら 2。この PC の CPU に合う package が無ければ、入っていなくても 1。

.PARAMETER IfMissing
入っていなければ固定した版を入れる (前に winget で入れたものがあれば外す)。入っていれば -Check と同じで、何も変えない (runner の
dotfiles apply が使う)。

.PARAMETER ReleasesFile
固定した版と sha256 を書いたファイル。既定は script の隣の codex-releases.json (win/manifest.toml が repo の nix/pkgs/codex/releases.json を
配る)。clone の win\codex\ から打ったときは、隣に無ければ clone の nix\pkgs\codex\releases.json を読む。runner は clone のものを渡す。

.PARAMETER InstallDir
package を置くディレクトリ。既定は %LOCALAPPDATA%\Programs\codex。試すときだけ一時ディレクトリへ向ける (既定でなければ、ユーザーの PATH にも、
前に winget で入れた Codex CLI にも触らない)。
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$IfMissing,
    [string]$ReleasesFile = '',
    [string]$InstallDir = ''
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-Codex.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 32 bit の PowerShell から呼ばれても OS の arch を見る (PROCESSOR_ARCHITEW6432 が先)
function Get-CodexArchitecture {
    param([string]$Architecture, [string]$Architecture6432)
    if ($Architecture6432) { return $Architecture6432 }
    $Architecture
}

# arch → package の target (releases.json の sha256 の名前。asset の名前と codex-package.json の target と同じ)。package が無い arch は $null
function Get-CodexTarget {
    param([string]$Architecture)
    if ($Architecture -eq 'AMD64') { return 'x86_64-pc-windows-msvc' }
    if ($Architecture -eq 'ARM64') { return 'aarch64-pc-windows-msvc' }
    $null
}

# 固定した版のファイル (codex-releases.json) の中身を、版 (Version) と target ごとの sha256 (Sha256) にする。書き方の誤りは Test-CodexPins が
# 見る。JSON でなければ例外
function ConvertFrom-CodexReleases {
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
# 前でも合い、\d が全角などの数字にも合うため)。target が無ければ (package の無い arch) 版だけを見る
function Test-CodexPins {
    param($Pins, [string]$Target)
    if ("$($Pins.Version)" -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+\z') { return "version が版の形 (例 0.177.3) でない: $($Pins.Version)" }
    if (-not $Target) { return $null }
    $sha = if ($Pins.Sha256.Contains($Target)) { $Pins.Sha256[$Target] } else { $null }
    if ("$sha" -cnotmatch '\A[0-9a-f]{64}\z') { return "sha256 の $Target が 64 桁の小文字の hex でない: $sha" }
    $null
}

# 固定した版の release の package の URL
function Get-CodexPackageUrl {
    param([string]$Version, [string]$Target)
    "https://github.com/openai/codex/releases/download/rust-v$Version/codex-package-$Target.tar.gz"
}

# package の codex-package.json の中身 (LayoutVersion・Version・Target・Entrypoint・ExecServer)。無い・読めなければ $null
function ConvertFrom-CodexPackageManifest {
    param([string]$Text)
    if (-not $Text) { return $null }
    try {
        $json = $Text | ConvertFrom-Json -ErrorAction Stop
    } catch {
        return $null
    }
    # [pscustomobject] は PSObject の別名で、包まれた数や配列にも当たるので、JSON の表 (PSCustomObject) の型そのもので見る
    if ($json -isnot [System.Management.Automation.PSCustomObject]) { return $null }
    $values = @{}
    foreach ($name in @('layoutVersion', 'version', 'target', 'entrypoint', 'execServer')) {
        $p = $json.PSObject.Properties[$name]
        $values[$name] = if ($null -ne $p) { $p.Value } else { $null }
    }
    [pscustomobject]@{
        LayoutVersion = $values['layoutVersion']
        Version       = $values['version']
        Target        = $values['target']
        Entrypoint    = $values['entrypoint']
        ExecServer    = $values['execServer']
    }
}

# codex-package.json が、この PC の target の package の形か。$Version があれば版も比べる。違えば理由、合えば $null
function Test-CodexPackageManifest {
    param($Manifest, [string]$Version, [string]$Target)
    if ($null -eq $Manifest) { return 'codex-package.json が無いか読めない' }
    if ("$($Manifest.LayoutVersion)" -ne '1') { return "codex-package.json の layoutVersion が 1 でない ($($Manifest.LayoutVersion))" }
    if ("$($Manifest.Entrypoint)" -cne 'bin/codex.exe') { return "codex-package.json の entrypoint が bin/codex.exe でない ($($Manifest.Entrypoint))" }
    if ("$($Manifest.Target)" -cne $Target) { return "codex-package.json の target が $Target でない ($($Manifest.Target))" }
    if ($Version -and ("$($Manifest.Version)" -cne $Version)) { return "codex-package.json の版が $Version でない ($($Manifest.Version))" }
    $null
}

# package の置き場所からの、無ければならないファイル (公式の install.ps1 の Test-PackageContentsAreComplete と同じ。exec server は
# codex-package.json が execServer を書くときだけ)
function Get-CodexPackageFiles {
    param($Manifest)
    $files = @(
        'codex-package.json'
        'bin\codex.exe'
        'bin\codex-code-mode-host.exe'
        'codex-path\rg.exe'
        'codex-resources\codex-command-runner.exe'
        'codex-resources\codex-windows-sandbox-setup.exe'
    )
    if (($null -ne $Manifest) -and $Manifest.ExecServer) { $files += 'bin\codex-exec-server.exe' }
    $files
}

# $Root の下の、\ で区切った相対パス (Get-CodexPackageFiles の形) のパス。ファイルを読む所で使う (Join-Path でつなぐので、Linux の pwsh で
# 流す試験でも本物のディレクトリを指す)
function Join-CodexPath {
    param([string]$Root, [string]$Relative)
    $path = $Root
    foreach ($segment in ($Relative -split '\\')) {
        if ($segment) { $path = Join-Path $path $segment }
    }
    $path
}

# 置き場所 $Dir の package の codex-package.json を読む。無い・読めなければ $null
function Read-CodexPackageManifest {
    param([string]$Dir)
    $path = Join-Path $Dir 'codex-package.json'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return $null }
    ConvertFrom-CodexPackageManifest -Text ([IO.File]::ReadAllText((Convert-Path -LiteralPath $path)))
}

# 置き場所 $Dir の package に無い、無ければならないファイル (\ で区切った相対パス)
function Get-CodexMissingFiles {
    param([string]$Dir, $Manifest)
    @(Get-CodexPackageFiles -Manifest $Manifest | Where-Object { -not (Test-Path -LiteralPath (Join-CodexPath -Root $Dir -Relative $_) -PathType Leaf) })
}

# 入っている package の形の誤り (codex-package.json・無いファイル)。$Installed は codex --version の版 (読めなければ版は比べない)。
# 合えば $null
function Get-CodexPackageProblem {
    param($Manifest, [string]$Installed, [string]$Target, [string[]]$Missing)
    $reason = Test-CodexPackageManifest -Manifest $Manifest -Version $Installed -Target $Target
    if ($reason) { return $reason }
    $absent = @($Missing | Where-Object { $_ })
    if ($absent.Count -gt 0) { return "package に $($absent -join '・') が無い" }
    $null
}

# OpenAI の exe の署名の発行先 (2026-12-14 に 0.177.3 の bin と codex-resources の exe で見たもの)。変わったら入れずに止まる
# (win/README.md の「Codex CLI の新しい版が出たとき」)
$CodexPublisher = 'CN="OpenAI OpCo, LLC", O="OpenAI OpCo, LLC", L=San Francisco, S=California, C=US'

# exe の署名 (Status・Subject・Issuer) が OpenAI の正しい署名か。違えば理由、合えば $null。証明書は版ごとに替わりうるので指紋ではなく、発行先の
# 全体 (上の値) と、発行元の形 (Microsoft ID Verified CS <3 字> CA <2 桁>。Azure Artifact Signing の中間 CA) で照らす。名前の一部だけを
# 見ると、CN の重なりや、所在地の違う同じ名前の組織の証明書を通してしまう (Install-HerdrApp.ps1 の Test-HerdrAppSignature と同じ見方)
function Test-CodexSignature {
    param($Signature)
    if ($null -eq $Signature) { return '署名を確かめられない (Get-AuthenticodeSignature が使えない)' }
    if ("$($Signature.Status)" -ne 'Valid') { return "署名が Valid でない ($($Signature.Status))" }
    if ("$($Signature.Subject)" -cne $CodexPublisher) { return "発行先が OpenAI ($CodexPublisher) でない ($($Signature.Subject))" }
    if ("$($Signature.Issuer)" -cnotmatch '\ACN=Microsoft ID Verified CS [A-Z]{3} CA [0-9]{2}, O=Microsoft Corporation, C=US\z') {
        return "発行元が Microsoft ID Verified CS の CA でない ($($Signature.Issuer))"
    }
    $null
}

# 署名を読めて、しかも合わないか (読めないだけなら $false)。合わない exe は動かさず (--version も打たない)、版によらず入れ直す
function Test-CodexSignatureRejected {
    param($Signature)
    ($null -ne $Signature) -and [bool](Test-CodexSignature -Signature $Signature)
}

# codex --version の出力 ("codex-cli 0.177.3") から版を拾う。無ければ $null
function Get-CodexVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        if ("$line" -match '^\s*codex(-cli)?\s+v?([0-9]+\.[0-9]+\.[0-9]+)(?![0-9.])') { return $Matches[2] }
    }
    $null
}

# 版の大小 (-1・0・1)。比べられなければ $null
function Compare-CodexVersion {
    param([string]$A, [string]$B)
    $va = $null
    $vb = $null
    if (-not [version]::TryParse("$A", [ref]$va) -or -not [version]::TryParse("$B", [ref]$vb)) { return $null }
    [Math]::Sign($va.CompareTo($vb))
}

# することを決める。install (入っていない) / repair (署名が合わない・版が読めない・package の形が違う) / change (版が固定と違う) / none
function Get-CodexPlan {
    param($State, [string]$Version)
    if (-not $State.ExeExists) { return 'install' }
    if ($State.Rejected -or (-not $State.Installed) -or $State.PackageProblem) { return 'repair' }
    if ($State.Installed -cne $Version) { return 'change' }
    'none'
}

# 入れ替えの向き (up・down)。比べられない・同じなら $null
function Get-CodexDirection {
    param([string]$Installed, [string]$Version)
    $c = Compare-CodexVersion -A $Installed -B $Version
    if ($null -eq $c) { return $null }
    if ($c -lt 0) { return 'up' }
    if ($c -gt 0) { return 'down' }
    $null
}

# PATH の 1 つの要素が $Dir を指すか。前後の空白と " を落とし、%VAR% を展開し、末尾の \ を落としてから、大文字小文字を区別せずに比べる
# (Install-HerdrApp.ps1 と同じ)
function Test-CodexPathEntry {
    param([string]$Entry, [string]$Dir)
    $value = [Environment]::ExpandEnvironmentVariables($Entry.Trim().Trim('"')).TrimEnd('\')
    if (-not $value) { return $false }
    $value -ieq $Dir.TrimEnd('\')
}

# PATH の値 (; 区切り) に、$Dir を指す要素がいくつあるか
function Get-CodexPathEntryCount {
    param([string]$Raw, [string]$Dir)
    @(($Raw -split ';') | Where-Object { Test-CodexPathEntry -Entry $_ -Dir $Dir }).Count
}

# $Dir を末尾に足した PATH の生の値 (末尾の ; を落として ;<Dir>)。既にあれば変えない (Install-HerdrApp.ps1 と同じ)
function Get-CodexPathValueWithEntry {
    param([string]$Raw, [string]$Dir)
    if ((Get-CodexPathEntryCount -Raw $Raw -Dir $Dir) -gt 0) { return $Raw }
    if ($Raw) { return "$($Raw.TrimEnd(';'));$Dir" }
    $Dir
}

# PATH の 1 つの要素が、winget uninstall が置き場所の部分だけを抜いて化けた codex-path の行 (\codex-path) か。前の Install-Codex が足した
# 置き場所\codex-path の行から winget が置き場所を部分一致で抜くと残る。ドライブの直下を指すので、PATH に残さない
function Test-CodexMangledPathEntry {
    param([string]$Entry)
    $Entry.Trim().Trim('"').TrimEnd('\') -ieq '\codex-path'
}

# PATH の値 (; 区切り) にある、化けた codex-path の行の数
function Get-CodexMangledPathCount {
    param([string]$Raw)
    @(($Raw -split ';') | Where-Object { Test-CodexMangledPathEntry -Entry $_ }).Count
}

# $Dirs を指す要素と、化けた codex-path の行を外した PATH の生の値。ほかの要素 (%VAR% の書き方・空の要素・末尾の ;) はそのまま残す
function Get-CodexPathValueWithoutEntries {
    param([string]$Raw, [string[]]$Dirs)
    $kept = foreach ($entry in ($Raw -split ';')) {
        $drop = Test-CodexMangledPathEntry -Entry $entry
        foreach ($dir in @($Dirs | Where-Object { $_ })) {
            if (Test-CodexPathEntry -Entry $entry -Dir $dir) { $drop = $true }
        }
        if (-not $drop) { $entry }
    }
    @($kept) -join ';'
}

# PATH (; 区切り) の前から、codex と打って引かれるもの (codex.exe・.cmd・.bat・.ps1) を探す。無ければ $null。$Exists はファイルがあるかを
# 答える scriptblock (試験は偽物を渡す)。パスは \ でつなぐ (Linux の pwsh で流す試験でも Windows の形で組む)
function Resolve-CodexOnPath {
    param([string]$PathValue, [scriptblock]$Exists)
    foreach ($entry in ($PathValue -split ';')) {
        $dir = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"')).TrimEnd('\')
        if (-not $dir) { continue }
        foreach ($name in @('codex.exe', 'codex.cmd', 'codex.bat', 'codex.ps1')) {
            $candidate = "$dir\$name"
            if (& $Exists $candidate) { return $candidate }
        }
    }
    $null
}

# PATH で引かれる codex の種類。ours (dotfiles の置き場所の bin) / winget (前に winget で入れたもの。WinGet\Links の codex.exe か、winget の
# 置き場所の下) / other (ほか。npm の codex.cmd など) / none (見つからない)
function Get-CodexPathKind {
    param([string]$Resolved, [string]$BinDir, [string]$LegacyDir, [string]$LinksDir)
    if (-not $Resolved) { return 'none' }
    $cut = $Resolved.LastIndexOf('\')
    $dir = if ($cut -gt 0) { $Resolved.Substring(0, $cut) } else { '' }
    if ($dir -ieq $BinDir.TrimEnd('\')) { return 'ours' }
    if ($dir -ieq $LinksDir.TrimEnd('\')) { return 'winget' }
    if ($Resolved.StartsWith($LegacyDir.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) { return 'winget' }
    'other'
}

# 前に winget で入れた Codex CLI の形。winget (winget の記録 (アプリと機能の行) がある。winget uninstall で外せる) / leftover (記録は無いが、
# 置き場所か WinGet\Links\codex.exe が残っている) / $null (無い)
function Get-CodexLegacyKind {
    param([bool]$Arp, [bool]$PackageDir, [bool]$Link)
    if ($Arp) { return 'winget' }
    if ($PackageDir -or $Link) { return 'leftover' }
    $null
}

# プロセスの実行ファイルが、どれかのディレクトリの下にあるか、どれかのファイルそのものか (大文字小文字を区別しない)
function Test-CodexBusyEntry {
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

# 直すこと。Sync は Install-Codex で直るもの (version・path・legacy・old-path)、Manual は人が ※ の手順で直すもの (arch・other・elevated・
# no-winget・leftover)。置き場所が既定でなければ (試すとき)、ユーザーの PATH と前の winget のものは見ない
function Get-CodexProblems {
    param($State)
    $sync = @()
    $manual = @()
    if (-not $State.Target) { $manual += 'arch' }
    if ($State.Plan -in @('change', 'repair')) { $sync += 'version' }
    if ($State.Default) {
        if (($State.Plan -ne 'install') -and (-not $State.PathListed)) { $sync += 'path' }
        $migrate = $false
        switch ($State.Legacy) {
            'winget' {
                if ($State.Elevated) { $manual += 'elevated' }
                elseif (-not $State.Winget) { $manual += 'no-winget' }
                else { $sync += 'legacy'; $migrate = $true }
            }
            'leftover' { $manual += 'leftover' }
        }
        # 前の Install-Codex の codex-path の行は、winget で外すときに一緒に抜く (外せないときに抜くと、残った codex が同梱の rg を引けない)
        if ((-not $migrate) -and ($State.Legacy -ne 'winget') -and (($State.LegacyPath + $State.MangledPath) -gt 0)) { $sync += 'old-path' }
    }
    if ($State.Default -and ($State.PathKind -eq 'other')) { $manual += 'other' }
    [pscustomobject]@{ Sync = $sync; Manual = $manual }
}

# 終了コード: 0 揃っている / 1 差がある (この PC の CPU に合う package が無ければ、入っていなくても 1) / 3 入っていない
function Get-CodexExitCode {
    param($State, $Problems)
    if (-not $State.Target) { return 1 }
    if ($State.Plan -eq 'install') { return 3 }
    if ((@($Problems.Sync).Count -gt 0) -or (@($Problems.Manual).Count -gt 0)) { return 1 }
    0
}

# 揃える前に止める理由。無ければ $null。busy: 入れ替えるのに、置き場所の exe が動いている (置き換えられない)
function Get-CodexApplyBlocker {
    param($State)
    if (($State.Plan -in @('change', 'repair')) -and (@($State.Busy).Count -gt 0)) { return 'busy' }
    $null
}

# 署名の行の字
function Format-CodexSignatureText {
    param($State)
    if ($State.Rejected) { return "$(Test-CodexSignature -Signature $State.Signature) → 入れ直す (動かさない)" }
    if ($null -eq $State.Signature) { return '確かめられない (Get-AuthenticodeSignature が使えない)' }
    'OpenAI OpCo, LLC (Valid。発行元は Microsoft ID Verified CS の CA)'
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。直すことがある行だけ先頭に ⚠ を付け、ほかは 2 字下げる。ずれそのものではないこと
# (動いている codex) と、人が直すことの直し方は ※ で添える。見出しの「Codex CLI (GitHub の release」は Windows の runner が読む
function Format-CodexState {
    param($State, $Pins, $Locations)
    $direction = switch ($State.Direction) { 'up' { ' (上げる)' } 'down' { ' (下げる)' } default { '' } }
    $planText = switch ($State.Plan) {
        'install' { '入れる' }
        'change' { "入れ替える$direction" }
        'repair' { '入れ直す' }
        default { 'そのまま' }
    }
    $targetText = if ($State.Target) { $State.Target } else { "この PC の CPU ($($State.Architecture)) の package は無い" }
    $installedText = if (-not $State.ExeExists) { '入っていない' }
    elseif ($State.Rejected) { '不明 (署名が合わないので codex --version を打たない)' }
    elseif ($State.Installed) { "$($State.Installed) (codex --version)" }
    else { '不明 (codex --version が読めない)' }
    $rows = @(
        @{ Text = "Codex CLI (GitHub の release の package、$($Locations.InstallDir))"; Warn = $false; Indent = $false }
        @{ Text = "入っている版     : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版       : $($Pins.Version) ($targetText) → $planText"; Warn = ($State.Plan -ne 'none'); Indent = $true }
    )
    if ($State.ExeExists) {
        $rows += @{ Text = "署名             : $(Format-CodexSignatureText -State $State)"; Warn = [bool]$State.Rejected; Indent = $true }
        $packageText = if ($State.PackageProblem) { "$($State.PackageProblem) → 入れ直す" } else { 'codex-package.json と同梱の rg・helper がある' }
        $rows += @{ Text = "package の形     : $packageText"; Warn = [bool]$State.PackageProblem; Indent = $true }
    }
    if ($State.Default) {
        $pathText = if ($State.PathListed) { "$($Locations.BinDir) あり" } else { "$($Locations.BinDir) 無し → 足す" }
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
    $rows += @{ Text = "PATH の codex    : $resolvedText"; Warn = ($State.Default -and ($State.PathKind -eq 'other')); Indent = $true }
    if ($State.Default) {
        $legacyText = switch ($State.Legacy) {
            'winget' {
                if ($State.Elevated) { '入っている (OpenAI.Codex の portable) → 外す (昇格した会話では winget が外さない)' }
                elseif (-not $State.Winget) { '入っている (OpenAI.Codex の portable) → 外す (winget が見つからない)' }
                else { '入っている (OpenAI.Codex の portable) → pin を外して winget uninstall で外す' }
            }
            'leftover' { "winget の記録は無いが残っている ($(@($State.LegacyLeftovers) -join '・'))" }
            default { '無い' }
        }
        $rows += @{ Text = "winget の codex  : $legacyText"; Warn = [bool]$State.Legacy; Indent = $true }
        if (($State.LegacyPath + $State.MangledPath) -gt 0) {
            $parts = @()
            if ($State.LegacyPath -gt 0) { $parts += "$($Locations.LegacyDir)\codex-path が $($State.LegacyPath) 行" }
            if ($State.MangledPath -gt 0) { $parts += "\codex-path (化けた行) が $($State.MangledPath) 行" }
            $rows += @{ Text = "古い PATH の行   : $($parts -join '・') → 取り除く (前の Install-Codex が足したもの)"; Warn = $true; Indent = $true }
        }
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
        & $note "codex.exe など置き場所の exe が $(@($State.Busy).Count) 個動いている。入れ替えるには、動いている codex (ほかの端末の会話など) を終わらせてから Install-Codex を打ち直す (このスクリプトは止めない)"
    }
    if ((@($State.LegacyBusy).Count -gt 0) -and ($State.Legacy -eq 'winget')) {
        & $note "前に winget で入れた codex が $(@($State.LegacyBusy).Count) 個動いている。外すには、終わらせてから Install-Codex を打ち直す"
    }
    $problems = Get-CodexProblems -State $State
    foreach ($m in @($problems.Manual)) {
        switch ($m) {
            'arch' { & $note "Codex CLI の Windows の package は x64 と arm64 だけ。この PC ($($State.Architecture)) には入れない" }
            'other' {
                $cut = "$($State.PathResolved)".LastIndexOf('\')
                $dir = if ($cut -gt 0) { "$($State.PathResolved)".Substring(0, $cut) } else { "$($State.PathResolved)" }
                & $note "PATH のずれは Install-Codex では直らない。$dir の codex を外す (npm の @openai/codex なら npm uninstall -g @openai/codex) か、$dir をユーザーの PATH から外す (win/README.md の「Codex CLI」)"
            }
            'elevated' { & $note '昇格していない PowerShell (デスクトップの普通の端末) で Install-Codex を打ち直す (winget 1.30 は、昇格した会話から user スコープの portable を外すのを断る。win/README.md の「Codex CLI」)' }
            'no-winget' { & $note 'winget を入れて (dotfiles apply の手順 winget)、Install-Codex を打ち直すか、アプリと機能から Codex CLI (OpenAI.Codex) を外す' }
            'leftover' { & $note "winget の記録の無い残りなので、Install-Codex は消さない。中身を見て、要らなければ消す ($(@($State.LegacyLeftovers) -join '・'))" }
        }
    }
}

# 締めの行 (Windows の runner が「→ Install-Codex で入れる」「→ Install-Codex で揃える」「→ ※ の手順で直す」と、人が直す行の字を読む)。
# 揃っていれば何も返さない
function Format-CodexVerdict {
    param($State, $Problems)
    if (-not $State.Target) {
        "⚠️ この PC の CPU ($($State.Architecture)) に合う Codex CLI の package が無い → ※ の手順で直す ⚠️"
        return
    }
    if ($State.Plan -eq 'install') { '⚠️ Codex CLI が入っていない → Install-Codex で入れる ⚠️' }
    elseif (@($Problems.Sync).Count -gt 0) { '⚠️ Codex CLI が固定した版・置き場所と揃っていない → Install-Codex で揃える ⚠️' }
    foreach ($m in @($Problems.Manual)) {
        switch ($m) {
            'other' { '⚠️ PATH で dotfiles の codex より先に別の codex が引かれる → ※ の手順で直す ⚠️' }
            'elevated' { '⚠️ 昇格した PowerShell では winget が前の Codex CLI (OpenAI.Codex) を外せない → ※ の手順で直す ⚠️' }
            'no-winget' { '⚠️ winget が見つからず、前に winget で入れた Codex CLI (OpenAI.Codex) を外せない → ※ の手順で直す ⚠️' }
            'leftover' { '⚠️ 前に winget で入れた Codex CLI の残りがある → ※ の手順で直す ⚠️' }
        }
    }
}

# 置き場所 (既定は %LOCALAPPDATA%\Programs\codex) と、前に winget で入れたものの場所。パスは \ でつなぐ
function Get-CodexLocations {
    param([string]$InstallDir, [string]$LocalAppData)
    $default = "$($LocalAppData.TrimEnd('\'))\Programs\codex"
    $dir = if ($InstallDir) { $InstallDir.TrimEnd('\') } else { $default }
    $winget = "$($LocalAppData.TrimEnd('\'))\Microsoft\WinGet"
    [pscustomobject]@{
        InstallDir = $dir
        BinDir     = "$dir\bin"
        Exe        = "$dir\bin\codex.exe"
        Default    = ($dir -ieq $default)
        LegacyDir  = "$winget\Packages\OpenAI.Codex_Microsoft.Winget.Source_8wekyb3d8bbwe"
        LinksDir   = "$winget\Links"
        LegacyLink = "$winget\Links\codex.exe"
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (実機で -Check と、置き場所を一時ディレクトリに向けた本番を打って確かめる。
# 流れは Install-Codex.Tests.ps1 が偽物に差し替えて確かめる)
# ---------------------------------------------------------------------------

# winget の記録 (アプリと機能の行。winget の portable は HKCU の Uninstall の下に <パッケージ ID>_<ソース> で書く)
$CodexLegacyArpKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenAI.Codex_Microsoft.Winget.Source_8wekyb3d8bbwe'

function Invoke-CodexNative {
    param([string]$FilePath, [string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    $lines = @(& $FilePath @Arguments 2>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $lines }
}

# winget を打つ (出力の文字を UTF-8 で読み、進み具合の行を落とす)。終了コードと行を返す
function Invoke-CodexWinget {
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
function Test-CodexElevated {
    try {
        if (-not ('DotfilesCodex.TokenInfo' -as [type])) {
            Add-Type -Namespace DotfilesCodex -Name TokenInfo -MemberDefinition @'
[DllImport("advapi32.dll", SetLastError = true)]
public static extern bool GetTokenInformation(IntPtr token, int infoClass, out int info, int length, out int returnLength);
'@
        }
        $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
        $type = 0
        $returned = 0
        # 18 は TokenElevationType。1 = Default、2 = Full (UAC で昇格した)、3 = Limited
        if ([DotfilesCodex.TokenInfo]::GetTokenInformation($identity.Token, 18, [ref]$type, 4, [ref]$returned)) { return ($type -eq 2) }
    } catch {
        $null = $_
    }
    $false
}

# <exe> --version を打って版を読む。止まっても打ち切る。読めなければ $null
function Get-CodexExeVersion {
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
        Get-CodexVersionFromOutput -Lines ($stdout.Result -split "`r?`n")
    } catch {
        $null
    }
}

# exe の Authenticode の署名 (Status・Subject・Issuer)。読めなければ $null。PowerShell 7 から起こした Windows PowerShell 5.1 などで、
# PSModulePath が 7 の場所を指していると Get-AuthenticodeSignature のモジュールを読めないので、5.1 の場所から読み直す
function Get-CodexSignature {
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
function Get-CodexFileSha256 {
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
function Get-CodexUserPathRaw {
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
# 知らせる (Install-HerdrApp.ps1 と同じ)
function Set-CodexUserPathRaw {
    param([string]$Value, $Kind)
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $key.SetValue('Path', $Value, $Kind)
    } finally {
        $key.Close()
    }
    [Environment]::SetEnvironmentVariable('DOTFILES_CODEX_PATH_REFRESH', '1', 'User')
    [Environment]::SetEnvironmentVariable('DOTFILES_CODEX_PATH_REFRESH', $null, 'User')
}

# $Dir をユーザーの PATH の末尾に足す (無いときだけ)。今のプロセスの PATH にも足す
function Add-CodexUserPath {
    param([string]$Dir)
    $user = Get-CodexUserPathRaw
    if ((Get-CodexPathEntryCount -Raw $user.Raw -Dir $Dir) -eq 0) {
        Set-CodexUserPathRaw -Value (Get-CodexPathValueWithEntry -Raw $user.Raw -Dir $Dir) -Kind $user.Kind
        Write-Host "ユーザーの PATH に $Dir を足した (新しく開くシェルから codex と打てる)"
    }
    $env:Path = Get-CodexPathValueWithEntry -Raw $env:Path -Dir $Dir
}

# $Dirs を指す行と、化けた codex-path の行 (\codex-path) をユーザーの PATH から外す。今のプロセスの PATH からも外す。外した数を返す
function Remove-CodexUserPathEntries {
    param([string[]]$Dirs)
    $user = Get-CodexUserPathRaw
    $new = Get-CodexPathValueWithoutEntries -Raw $user.Raw -Dirs $Dirs
    $removed = @($user.Raw -split ';').Count - @($new -split ';').Count
    if ($new -cne $user.Raw) {
        Set-CodexUserPathRaw -Value $new -Kind $user.Kind
        Write-Host "ユーザーの PATH から、前の Install-Codex が足した codex-path の行 (と化けた行) を $removed 行外した"
    }
    $env:Path = Get-CodexPathValueWithoutEntries -Raw $env:Path -Dirs $Dirs
    $removed
}

# machine と user の PATH (新しく開くシェルの PATH の並び)
function Get-CodexMachineUserPath {
    @([Environment]::GetEnvironmentVariable('Path', 'Machine'), [Environment]::GetEnvironmentVariable('Path', 'User')) -join ';'
}

# 置き場所の下 (か、名指しのファイル) から起動して動いているプロセス。Win32_Process で見る (Process.Path は、32 bit の PowerShell から見た
# 64 bit のプロセスや、管理者で動くプロセスでは読めない)。読めなければ例外 (何も変えずに止まる)
function Get-CodexBusyProcess {
    param([string[]]$Dirs, [string[]]$Files = @())
    foreach ($p in @(Get-CimInstance Win32_Process -ErrorAction Stop)) {
        if (Test-CodexBusyEntry -Path $p.ExecutablePath -Dirs $Dirs -Files $Files) {
            [pscustomobject]@{ Id = $p.ProcessId; Name = $p.Name; Path = $p.ExecutablePath }
        }
    }
}

# ファイルかディレクトリを中身ごと消す。リンク (junction・symlink) はリンクだけを消し、先はたどらない。読み取り専用のファイルも消す
# (Install-HerdrApp.ps1 の Remove-HerdrAppTree と同じ)
function Remove-CodexTree {
    param([IO.FileSystemInfo]$Item)
    $isLink = [bool]($Item.Attributes -band [IO.FileAttributes]::ReparsePoint)
    if (($Item -is [IO.DirectoryInfo]) -and -not $isLink) {
        foreach ($child in @($Item.EnumerateFileSystemInfos())) { Remove-CodexTree -Item $child }
    }
    if ($Item.Attributes -band [IO.FileAttributes]::ReadOnly) {
        $Item.Attributes = $Item.Attributes -band (-bnot [IO.FileAttributes]::ReadOnly)
    }
    $Item.Delete()
}

# 名前を変える・消すのが、一時的に使われていて断られたときに打ち直す間隔と上限 (ミリ秒)。展開した codex.exe に --version を打った直後は、
# その exe を Windows (Defender などのウイルス対策と見られる) が調べている間、exe のあるフォルダの名前を変えられない (アクセス拒否)。別の
# Windows の PC では、--version の直後から約 2〜2.4 秒で通った。上限はその 10 倍より長く取る。長くするほど、本当に使われ続けているとき
# (動いている codex・置き場所を開いたエクスプローラーなど) に止まるまで長く待つ
function Get-CodexIoRetryPolicy { [pscustomobject]@{ IntervalMs = 250; LimitMs = 30000 } }

# 打ち直す前に待つ (試験は差し替える)
function Wait-CodexIoRetry {
    param([int]$Milliseconds)
    Start-Sleep -Milliseconds $Milliseconds
}

# 例外か、その内側の例外が、一時的に使われていて断られた IO の失敗か: UnauthorizedAccessException か、Win32 のエラー番号が 5
# (ERROR_ACCESS_DENIED)・32 (ERROR_SHARING_VIOLATION)・33 (ERROR_LOCK_VIOLATION) の IOException。.NET の Directory.Move は、フォルダの
# アクセス拒否を IOException (HResult 0x80070005) で投げる。PowerShell は .NET のメソッドの例外を MethodInvocationException で包むので、
# 内側までたどる。置き先がある (183)・見つからない (2・3) などは打ち直しても変わらないので $false
function Test-CodexTransientIoError {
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
function Get-CodexInnerMessage {
    param([Exception]$Exception)
    $e = $Exception
    while ($null -ne $e.InnerException) { $e = $e.InnerException }
    $e.Message
}

# 置き場所のファイルが使われていて、名前を変えられない・消せないときの例外。本体はこの印を見て、ネットワークではなく、待つ・閉じる
# 直し方を出す
function New-CodexLockedError {
    param([string]$Message)
    $e = New-Object System.Exception $Message
    $e.Data['CodexLocked'] = $true
    $e
}

# 例外か、その内側の例外に、New-CodexLockedError の印があるか
function Test-CodexLockedError {
    param([Exception]$Exception)
    for ($e = $Exception; $null -ne $e; $e = $e.InnerException) {
        if ($e.Data.Contains('CodexLocked')) { return $true }
    }
    $false
}

# $Action を打ち、一時的に使われていて断られたら (Test-CodexTransientIoError)、間隔を置いて打ち直す。ほかの失敗はそのまま投げる。待った
# 時間の和か経った時間が上限を越えたら、New-CodexLockedError を投げる。$What は何をするか (「<パス> の名前を codex に変える」の形。知らせる
# 文に使う)。$Action は呼ぶ側の変数を読む (GetNewClosure にすると、試験が差し替えた関数を引けない)。$Action の中ではこの関数の変数も
# 見えて、変数の名前は大文字小文字を区別しないので、この関数の変数は頭に ioRetry を付け、呼ぶ側の変数 ($Path など) とかち合わないようにする
function Invoke-CodexIoRetry {
    param([scriptblock]$Action, [string]$What)
    $ioRetryPolicy = Get-CodexIoRetryPolicy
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
            if (-not (Test-CodexTransientIoError -Exception $ioRetryError.Exception)) { throw }
            $ioRetryDenied++
            if (($ioRetryWaited -ge $ioRetryPolicy.LimitMs) -or ($ioRetryWatch.ElapsedMilliseconds -ge $ioRetryPolicy.LimitMs)) {
                throw (New-CodexLockedError -Message "$($What)ことが $ioRetryLimitSec 秒のあいだ $ioRetryDenied 回断られた: $(Get-CodexInnerMessage -Exception $ioRetryError.Exception)")
            }
            if ($ioRetryDenied -eq 1) { Write-Host "    $($What)ことが断られた (ファイルがまだ使われている。走らせたばかりの exe はウイルス対策が調べていることがある)。$ioRetryLimitSec 秒まで打ち直す" }
            Wait-CodexIoRetry -Milliseconds $ioRetryPolicy.IntervalMs
            $ioRetryWaited += $ioRetryPolicy.IntervalMs
        }
    }
}

# フォルダの名前を変える 1 回 (同じ親の下で。試験は差し替える)
function Move-CodexDirectoryOnce {
    param([string]$Path, [string]$Destination)
    [IO.Directory]::Move($Path, $Destination)
}

# フォルダの名前を変える。一時的に断られたら打ち直す (Invoke-CodexIoRetry)
function Move-CodexDirectory {
    param([string]$Path, [string]$Destination)
    Invoke-CodexIoRetry -What "$Path の名前を $(Split-Path -Leaf $Destination) に変える" -Action { Move-CodexDirectoryOnce -Path $Path -Destination $Destination }
}

# ファイルかディレクトリを消す (リンクの先はたどらない。一時的に断られたら打ち直す)。消せなければ理由を出して $false
function Remove-CodexItem {
    param([string]$Path)
    try {
        Invoke-CodexIoRetry -What "$Path を消す" -Action { Remove-CodexTree -Item (Get-Item -LiteralPath $Path -Force -ErrorAction Stop) }
        $true
    } catch {
        Write-Host "  $(Get-CodexInnerMessage -Exception $_.Exception)"
        $false
    }
}

# 今の状態を読む (何も変えない。管理者は要らない)
function Get-CodexState {
    param($Locations, $Pins, [string]$Target, [string]$Architecture)
    $exists = Test-Path -LiteralPath $Locations.Exe -PathType Leaf
    $signature = $null
    $rejected = $false
    $installed = $null
    $packageProblem = $null
    $busy = @()
    if ($exists) {
        $signature = Get-CodexSignature -Path $Locations.Exe
        $rejected = Test-CodexSignatureRejected -Signature $signature
        if (-not $rejected) { $installed = Get-CodexExeVersion -Exe $Locations.Exe -TimeoutMs 30000 }
        $manifest = Read-CodexPackageManifest -Dir $Locations.InstallDir
        $missing = @(Get-CodexMissingFiles -Dir $Locations.InstallDir -Manifest $manifest)
        $packageProblem = Get-CodexPackageProblem -Manifest $manifest -Installed $installed -Target $Target -Missing $missing
        $busy = @(Get-CodexBusyProcess -Dirs @($Locations.InstallDir))
    }
    $legacy = $null
    $legacyLeftovers = @()
    $legacyBusy = @()
    $legacyPath = 0
    $mangled = 0
    $pathListed = $false
    $elevated = $false
    $winget = $false
    if ($Locations.Default) {
        $user = Get-CodexUserPathRaw
        $pathListed = (Get-CodexPathEntryCount -Raw $user.Raw -Dir $Locations.BinDir) -gt 0
        $legacyPath = Get-CodexPathEntryCount -Raw $user.Raw -Dir "$($Locations.LegacyDir)\codex-path"
        $mangled = Get-CodexMangledPathCount -Raw $user.Raw
        $hasDir = Test-Path -LiteralPath $Locations.LegacyDir -PathType Container
        $hasLink = Test-Path -LiteralPath $Locations.LegacyLink
        $legacy = Get-CodexLegacyKind -Arp (Test-Path -LiteralPath $CodexLegacyArpKey) -PackageDir $hasDir -Link $hasLink
        if ($hasDir) { $legacyLeftovers += $Locations.LegacyDir }
        if ($hasLink) { $legacyLeftovers += $Locations.LegacyLink }
        if ($legacy -eq 'winget') {
            $legacyBusy = @(Get-CodexBusyProcess -Dirs @($Locations.LegacyDir) -Files @($Locations.LegacyLink))
            $elevated = Test-CodexElevated
            $winget = [bool](Get-Command winget -ErrorAction SilentlyContinue)
        }
    }
    $resolved = Resolve-CodexOnPath -PathValue (Get-CodexMachineUserPath) -Exists { param($p) Test-Path -LiteralPath $p -PathType Leaf }
    $state = [pscustomobject]@{
        Architecture    = $Architecture
        Target          = $Target
        Default         = $Locations.Default
        ExeExists       = $exists
        Signature       = $signature
        Rejected        = $rejected
        Installed       = $installed
        PackageProblem  = $packageProblem
        Plan            = $null
        Direction       = $null
        Busy            = $busy
        PathListed      = $pathListed
        PathResolved    = $resolved
        PathKind        = Get-CodexPathKind -Resolved $resolved -BinDir $Locations.BinDir -LegacyDir $Locations.LegacyDir -LinksDir $Locations.LinksDir
        Legacy          = $legacy
        LegacyLeftovers = $legacyLeftovers
        LegacyBusy      = $legacyBusy
        LegacyPath      = $legacyPath
        MangledPath     = $mangled
        Elevated        = $elevated
        Winget          = $winget
    }
    $state.Plan = Get-CodexPlan -State $state -Version $Pins.Version
    if ($state.Plan -eq 'change') { $state.Direction = Get-CodexDirection -Installed $installed -Version $Pins.Version }
    $state
}

# 状態の表と締めの行を出す
function Write-CodexState {
    param($State, $Pins, $Locations)
    foreach ($row in @(Format-CodexState -State $State -Pins $Pins -Locations $Locations)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
    foreach ($line in @(Format-CodexVerdict -State $State -Problems (Get-CodexProblems -State $State))) {
        Write-Host $line -ForegroundColor Yellow
    }
}

# 落として入れられるか (curl.exe と System32\tar.exe)。入れられなければ理由、入れられれば $null
function Get-CodexDownloadBlocker {
    param([string]$Tar)
    if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue) -or -not (Test-Path -LiteralPath $Tar -PathType Leaf)) {
        return 'curl.exe と System32\tar.exe が要る (Windows 10 1803 以降)'
    }
    $null
}

# curl.exe で落とす。落とせなければ例外。つながらない (30 秒)・転送が止まった (60 秒のあいだ 1 KB/s を下回る) ときは打ち切る
# (Install-HerdrApp.ps1 と同じ)
function Save-CodexDownload {
    param([string]$Url, [string]$OutFile)
    $result = Invoke-CodexNative -FilePath 'curl.exe' -Arguments @('-fsSL', '--connect-timeout', '30', '--speed-limit', '1024', '--speed-time', '60', $Url, '-o', $OutFile)
    if ($result.ExitCode -ne 0) { throw "$Url を落とせない (curl.exe の終了コード $($result.ExitCode)) $($result.Lines -join ' ')" }
}

# 落としたファイルの sha256 を dotfiles の値と比べる。違えば例外
function Assert-CodexSha256 {
    param([string]$Path, [string]$Expected)
    $got = Get-CodexFileSha256 -Path $Path
    if ($got -ne $Expected) { throw "落とした package の sha256 が $got で、dotfiles の値 $Expected と違う。入れない (release の asset が差し替えられたか、releases.json の書き誤り)" }
}

# 展開した package の exe の版を読むときに待つ時間 (ミリ秒) の並び。入れたばかりの exe は、初めて起こすときに Windows の走査 (Defender など)
# で遅れる・起こせないことがあるので、読めなければ待つ時間を延ばして読み直す
function Get-CodexVersionTimeouts { @(10000, 30000, 60000) }

# 読み直す前に待つ (試験は差し替える)
function Wait-CodexRetry { Start-Sleep -Seconds 3 }

# 展開した package ($Dir) が、固定した版のこの PC の target の package か。違えば例外: codex-package.json・無ければならないファイル・bin と
# codex-resources の exe の署名・codex --version (読めなければ待つ時間を延ばして読み直す)
function Assert-CodexPackage {
    param([string]$Dir, [string]$Version, [string]$Target)
    $manifest = Read-CodexPackageManifest -Dir $Dir
    $reason = Test-CodexPackageManifest -Manifest $manifest -Version $Version -Target $Target
    if ($reason) { throw "落とした package の $reason。入れない" }
    $missing = @(Get-CodexMissingFiles -Dir $Dir -Manifest $manifest)
    if ($missing.Count -gt 0) { throw "落とした package に $($missing -join '・') が無い。入れない" }
    foreach ($exe in @(Get-ChildItem -LiteralPath (Join-Path $Dir 'bin'), (Join-Path $Dir 'codex-resources') -Filter '*.exe' -File)) {
        $why = Test-CodexSignature -Signature (Get-CodexSignature -Path $exe.FullName)
        if ($why) { throw "落とした $($exe.Name) の $why。入れない" }
    }
    $exePath = Join-CodexPath -Root $Dir -Relative 'bin\codex.exe'
    $timeouts = @(Get-CodexVersionTimeouts)
    $got = $null
    for ($i = 0; $i -lt $timeouts.Count; $i++) {
        $got = Get-CodexExeVersion -Exe $exePath -TimeoutMs $timeouts[$i]
        if ($got) { break }
        if ($i -lt ($timeouts.Count - 1)) {
            Write-Host '    落とした codex.exe の版をまだ読めない (入れたばかりの exe は、初めて起こすときに遅れることがある)。読み直す'
            Wait-CodexRetry
        }
    }
    if (-not $got) { throw "落とした codex.exe の版を読めない (codex.exe --version が $([int]($timeouts[-1] / 1000)) 秒までに答えない・起こせない)。入れない" }
    if ($got -cne $Version) { throw "落とした codex.exe の版が $got で、固定した版 $Version と違う。入れない" }
}

# 固定した版を入れる (入れ替え・入れ直しも同じ): package の tar.gz を落とす → dotfiles の sha256 → 隣の <置き場所>.new に System32\tar.exe で
# 展開 → package を確かめる → 前の版を <置き場所>.old に退けて入れ替え、.old を消す。入れ替えに失敗したら前の版を戻す
function Install-CodexPackage {
    param($Pins, [string]$Target, $Locations, [string]$Tar)
    $dir = $Locations.InstallDir
    $staging = "$dir.new"
    $old = "$dir.old"
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "install-codex-$PID"
    New-Item -ItemType Directory -Force $tmp | Out-Null
    try {
        $url = Get-CodexPackageUrl -Version $Pins.Version -Target $Target
        Write-Host "Codex CLI $($Pins.Version) を落とす: $url"
        $archive = Join-Path $tmp "codex-package-$Target.tar.gz"
        Save-CodexDownload -Url $url -OutFile $archive
        Assert-CodexSha256 -Path $archive -Expected $Pins.Sha256[$Target]
        New-Item -ItemType Directory -Force (Split-Path $dir) | Out-Null
        if ((Test-Path -LiteralPath $staging) -and -not (Remove-CodexItem -Path $staging)) { throw (New-CodexLockedError -Message "前の展開の残り $staging を消せない") }
        New-Item -ItemType Directory -Force $staging | Out-Null
        $untar = Invoke-CodexNative -FilePath $Tar -Arguments @('-xzf', $archive, '-C', $staging)
        if ($untar.ExitCode -ne 0) { throw "落とした tar.gz を展開できない (tar.exe の終了コード $($untar.ExitCode)) $($untar.Lines -join ' ')" }
        Assert-CodexPackage -Dir $staging -Version $Pins.Version -Target $Target
        if ((Test-Path -LiteralPath $old) -and -not (Remove-CodexItem -Path $old)) { throw (New-CodexLockedError -Message "前の入れ替えの残り $old を消せない (動いている codex があれば終わらせる)") }
        # 名前を変える 2 か所は、一時的に断られたら打ち直す (展開した codex.exe と、入っている codex.exe は、どちらも --version を打った直後)
        $hadDir = Test-Path -LiteralPath $dir
        $moved = $false
        try {
            if ($hadDir) {
                Move-CodexDirectory -Path $dir -Destination $old
                $moved = $true
            }
            Move-CodexDirectory -Path $staging -Destination $dir
        } catch {
            $err = $_
            $now = if ($hadDir) { '前の版のまま' } else { '入れていない' }
            if ($moved -and -not (Test-Path -LiteralPath $dir)) {
                try {
                    Move-CodexDirectory -Path $old -Destination $dir
                } catch {
                    $now = "前の版を $old から戻せなかった (Install-Codex を打ち直すと入れ直す)"
                }
            }
            $message = "置き場所 $dir を入れ替えられない ($(Get-CodexInnerMessage -Exception $err.Exception))。$now"
            if (Test-CodexLockedError -Exception $err.Exception) { throw (New-CodexLockedError -Message $message) }
            throw $message
        }
        if (Test-Path -LiteralPath $old) { $null = Remove-CodexItem -Path $old }
        Write-Host "Codex CLI $($Pins.Version) を $dir に置いた (sha256・package の形・署名・版を確かめた)"
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $staging) { $null = Remove-CodexItem -Path $staging }
    }
}

# 前に winget で入れた Codex CLI を外す: 前の Install-Codex の codex-path の行を抜く → pin を外す → winget uninstall → 化けた行を抜く。
# 外せたら $true
function Remove-CodexLegacyWinget {
    param($Locations, $State)
    if (@($State.LegacyBusy).Count -gt 0) {
        Write-Host "前に winget で入れた codex が動いている ($(@($State.LegacyBusy | ForEach-Object { "PID $($_.Id)" }) -join '・'))。外すには、終わらせてから Install-Codex を打ち直す" -ForegroundColor Yellow
        return $false
    }
    $null = Remove-CodexUserPathEntries -Dirs @("$($Locations.LegacyDir)\codex-path")
    $pin = Invoke-CodexWinget -Arguments @('pin', 'remove', '--id', 'OpenAI.Codex', '--exact', '--accept-source-agreements', '--disable-interactivity')
    if ($pin.ExitCode -eq 0) { Write-Host 'winget の OpenAI.Codex の pin を外した' }
    $uninstall = Invoke-CodexWinget -Arguments @('uninstall', '--id', 'OpenAI.Codex', '--exact', '--source', 'winget', '--silent', '--accept-source-agreements', '--disable-interactivity')
    $ok = $uninstall.ExitCode -eq 0
    if ($ok) {
        Write-Host '前に winget で入れた Codex CLI (OpenAI.Codex) を外した'
    } else {
        $code = if ($null -eq $uninstall.ExitCode) { '?' } else { '0x{0:X8}' -f [int32]$uninstall.ExitCode }
        Write-Host "前に winget で入れた Codex CLI (OpenAI.Codex) を外せなかった (winget の終了コード $code)" -ForegroundColor Yellow
        foreach ($line in @($uninstall.Lines | Select-Object -Last 5)) { Write-Host "  $line" }
    }
    $null = Remove-CodexUserPathEntries -Dirs @()
    $ok
}

# 本体 (終了コードを返す)
function Invoke-InstallCodex {
    param([switch]$Check, [switch]$IfMissing, $Pins, $Locations)
    $arch = Get-CodexArchitecture -Architecture $env:PROCESSOR_ARCHITECTURE -Architecture6432 $env:PROCESSOR_ARCHITEW6432
    $target = Get-CodexTarget -Architecture $arch
    $bad = Test-CodexPins -Pins $Pins -Target $target
    if ($bad) {
        Write-Host "固定した版の書き方が誤っている: $bad"
        return 2
    }
    $state = Get-CodexState -Locations $Locations -Pins $Pins -Target $target -Architecture $arch
    Write-CodexState -State $state -Pins $Pins -Locations $Locations
    $problems = Get-CodexProblems -State $state
    $code = Get-CodexExitCode -State $state -Problems $problems
    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        if ($code -eq 0) { Write-Host '揃っている (固定した版・ユーザーの PATH)' }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }
    if ((-not $target) -or (($state.Plan -ne 'install') -and (@($problems.Sync).Count -eq 0))) {
        Write-Host 'Install-Codex で直せるものは無い (上の ※ の行の手順で直す)'
        return 1
    }
    if ((Get-CodexApplyBlocker -State $state) -eq 'busy') {
        Write-Host '置き場所の exe が動いていて入れ替えられない。動いている codex (ほかの端末の会話など) を終わらせてから打ち直す (このスクリプトは止めない):' -ForegroundColor Yellow
        foreach ($p in @($state.Busy)) { Write-Host "  $($p.Id)  $($p.Path)" }
        return 1
    }

    if ($state.Plan -ne 'none') {
        # ここのパスは Join-Path で組まない (C: も SystemRoot も無い Linux の pwsh で流す試験でも組めるように)
        $tar = "$env:SystemRoot\System32\tar.exe"
        $blocker = Get-CodexDownloadBlocker -Tar $tar
        if ($blocker) {
            Write-Host "入れられない: $blocker"
            return 1
        }
        try {
            Install-CodexPackage -Pins $Pins -Target $target -Locations $Locations -Tar $tar
        } catch {
            Write-Host "Codex CLI を入れられなかった: $($_.Exception.Message)" -ForegroundColor Yellow
            if (Test-CodexLockedError -Exception $_.Exception) {
                Write-Host '置き場所のファイルが使われていて、名前を変えられない・消せない (ウイルス対策が入れたばかりの exe を調べている・codex が動いている・エクスプローラーなどが置き場所を開いている)。しばらく待って Install-Codex を打ち直す。続くなら、codex と置き場所を開いているものを閉じてから打ち直す (dotfiles apply でも、もう一度入れにいく)'
            } else {
                Write-Host 'ネットワークを確かめて Install-Codex を打ち直す (dotfiles apply でも、もう一度入れにいく)'
            }
            return 1
        }
    }
    if ($Locations.Default) {
        Add-CodexUserPath -Dir $Locations.BinDir
        if (@($problems.Sync) -contains 'legacy') { $null = Remove-CodexLegacyWinget -Locations $Locations -State $state }
        elseif (@($problems.Sync) -contains 'old-path') { $null = Remove-CodexUserPathEntries -Dirs @("$($Locations.LegacyDir)\codex-path") }
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $again = Get-CodexState -Locations $Locations -Pins $Pins -Target $target -Architecture $arch
    Write-CodexState -State $again -Pins $Pins -Locations $Locations
    if ((Get-CodexExitCode -State $again -Problems (Get-CodexProblems -State $again)) -eq 0) {
        Write-Host '揃った (新しく開く PowerShell から codex と打てる。herdr-app の中の端末なら herdr-app を開き直してから)'
        return 0
    }
    Write-Host '⚠️ まだ揃っていないものがある (上の ⚠ と ※ の行) ⚠️' -ForegroundColor Yellow
    1
}

# 配った写しの名前 (win/manifest.toml が repo の nix/pkgs/codex/releases.json をこの名前で、この ps1 の隣へ配る。試験が manifest と比べる)
$CodexReleasesFileName = 'codex-releases.json'

# 固定した版のファイル。-ReleasesFile が無ければ、隣の codex-releases.json (配った写し)、無ければ clone の nix\pkgs\codex\releases.json
# (clone の win\codex\ から打ったとき)
function Resolve-CodexReleasesFile {
    param([string]$ReleasesFile, [string]$ScriptRoot)
    if ($ReleasesFile) { return $ReleasesFile }
    $sibling = Join-Path $ScriptRoot $CodexReleasesFileName
    if (Test-Path -LiteralPath $sibling -PathType Leaf) { return $sibling }
    $repo = Split-Path -Parent (Split-Path -Parent $ScriptRoot)
    $clone = Join-Path (Join-Path (Join-Path (Join-Path $repo 'nix') 'pkgs') 'codex') 'releases.json'
    if (Test-Path -LiteralPath $clone -PathType Leaf) { return $clone }
    $sibling
}

# dot-source されたとき (試験) は関数だけを読み、本体は走らせない。思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで
# 届かず、-Command から呼んだとき外側の exit $LASTEXITCODE が中の curl.exe などの 0 を返して成功に見える
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        $file = Resolve-CodexReleasesFile -ReleasesFile $ReleasesFile -ScriptRoot $PSScriptRoot
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {
            Write-Host "固定した版のファイル $file が無い (dotfiles apply で配る。repo では nix/pkgs/codex/releases.json)" -ForegroundColor Red
            exit 2
        }
        # 相対パスは PowerShell の今の場所で解く (.NET の ReadAllText はプロセスの作業ディレクトリで解くので、cd の後にずれる)
        $file = Convert-Path -LiteralPath $file
        $pins = ConvertFrom-CodexReleases -Text ([IO.File]::ReadAllText($file))
        $dir = if ($InstallDir) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir) } else { '' }
        $locations = Get-CodexLocations -InstallDir $dir -LocalAppData $env:LOCALAPPDATA
        exit (Invoke-InstallCodex -Check:$Check -IfMissing:$IfMissing -Pins $pins -Locations $locations)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
