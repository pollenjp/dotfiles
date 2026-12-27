<#
.SYNOPSIS
MesloLGM Nerd Font (Nerd Fonts の Release の Meslo.zip の 4 つの字体) が入っていなければ、このユーザーに入れる。

.DESCRIPTION
dotfiles の win/nerd-font/Install-NerdFont.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-NerdFont から呼ぶ (win/README.md の「Nerd Font」)。runner の手順 nerd-font が、どのホストでも
(minimum でも) 流す。starship のプロンプトの記号を出すための字体で、Windows Terminal の字体 (手順 terminal が書く profiles.defaults.font.face)
にする。

入れるのは MesloLGMNerdFont-Regular・Bold・Italic・BoldItalic.ttf の 4 つ (family は「MesloLGM Nerd Font」。Mono・Propo と L・S の大きさは
入れない)。固定した版 (-Version) の Meslo.zip を GitHub の Release (ryanoasis/nerd-fonts) から落とし、zip と中の 4 つのファイルの SHA-256 が
表 (Get-NerdFontReleases) の値と合うときだけ、このユーザーの字体として入れる:

  - ファイルを %LOCALAPPDATA%\Microsoft\Windows\Fonts\ に置く
  - HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts に「<字体の名前> (TrueType)」= <置いたパス> を書く

どちらもこのユーザーのものなので、管理者の権限は要らない (UAC の確認は出ない)。入れた後、このログオンの間にも使えるように字体を読み込ませ
(AddFontResource)、字体が変わったと知らせる (WM_FONTCHANGE)。読み込ませられなくても、サインインし直せば使える。

入っているかは、4 つの字体の名前ごとに、このユーザーの登録 (HKCU。登録が指すファイルもあること) か、すべてのユーザーの登録 (HKLM。
C:\Windows\Fonts に入れたもの) で見る。版は比べない (入っていれば、ほかの版でも入れ直さない)。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Version
固定する版。表 (Get-NerdFontReleases) にある版。版を上げるときは、表に行を足してここの既定値を変える。

.PARAMETER Check
入っているかを出すだけで、何も変えない。入っていれば終了コード 0、入っていなければ 3、確かめられなければ 2。

.PARAMETER IfMissing
入っていなければ入れる。入っていれば -Check と同じ (runner の手順 nerd-font が使う)。版を比べないので揃えることが他に無く、付けずに打っても
同じことをする。

.PARAMETER FontDir
字体のファイルを置くディレクトリ。既定は %LOCALAPPDATA%\Microsoft\Windows\Fonts (このユーザーの字体の置き場所)。

.PARAMETER WorkDir
zip を落として展開する作業のディレクトリ。既定は %LOCALAPPDATA%\dotfiles\nerd-font (終わったら中身を消す)。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing,
    [string]$FontDir = '',
    [string]$WorkDir = ''
)

$script:NerdFontScriptRoot = $PSScriptRoot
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
# 副作用の無い関数 (Install-NerdFont.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

function Get-NerdFontDefaultVersion {
    Get-WinPinVersion -Name 'nerd-font' -ScriptRoot $script:NerdFontScriptRoot
}

# 版ごとの Meslo.zip と 4 フォントの SHA-256 (win/pins.json の tools.nerd-font.releases から読む)。
function Get-NerdFontReleases {
    $raw = Get-WinPinReleases -Name 'nerd-font' -ScriptRoot $script:NerdFontScriptRoot
    $out = [ordered]@{}
    foreach ($ver in $raw.Keys) {
        $src = $raw[$ver]
        $fonts = @()
        foreach ($f in @($src['fonts'])) {
            $fonts += @{
                File   = [string]$f['file']
                Name   = [string]$f['name']
                Sha256 = [string]$f['sha256']
            }
        }
        $out[$ver] = @{
            Zip   = [string]$src['zip']
            Fonts = $fonts
        }
    }
    $out
}

# 版の Release の Meslo.zip の URL
function Get-NerdFontDownloadUrl {
    param([string]$Version)
    "https://github.com/ryanoasis/nerd-fonts/releases/download/v$Version/Meslo.zip"
}

# 字体の登録の値の名前 (Windows の設定やエクスプローラーで入れたときと同じ形)
function Get-NerdFontValueName {
    param([string]$FullName)
    "$FullName (TrueType)"
}

# 2 つの SHA-256 が同じか (大文字小文字は問わない。空は合わない)
function Test-NerdFontHashMatch {
    param([string]$Expected, [string]$Actual)
    [bool]$Expected -and [bool]$Actual -and ($Expected -ieq $Actual)
}

# 登録の値が指すファイルのパス。このユーザーの登録はふつうフルパスで、名前だけなら FontDir の下
function Resolve-NerdFontPath {
    param([string]$Data, [string]$FontDir)
    if ("$Data" -match '^[A-Za-z]:\\|^\\\\') { return $Data }
    "$($FontDir.TrimEnd('\'))\$Data"
}

# 字体ごとの状態。User (このユーザーの登録と、そのファイルがある)・Machine (すべてのユーザーの登録がある)・Broken (このユーザーの登録は
# あるが、ファイルが無い)・Missing (どちらの登録も無い)。$UserValues・$MachineValues は登録の値の名前 → 中身、$Exists はファイルが
# あるかを答える scriptblock (テストでは偽物を渡す)
function Get-NerdFontStates {
    param([object[]]$Fonts, [hashtable]$UserValues, [hashtable]$MachineValues, [string]$FontDir, [scriptblock]$Exists)
    foreach ($font in $Fonts) {
        $valueName = Get-NerdFontValueName -FullName $font.Name
        $status = 'Missing'
        $path = $null
        if ($UserValues.ContainsKey($valueName)) {
            $path = Resolve-NerdFontPath -Data $UserValues[$valueName] -FontDir $FontDir
            $status = if (& $Exists $path) { 'User' } else { 'Broken' }
        }
        if ($status -ne 'User' -and $MachineValues.ContainsKey($valueName)) {
            $status = 'Machine'
            $path = $MachineValues[$valueName]
        }
        [pscustomobject]@{ Font = $font; ValueName = $valueName; Status = $status; Path = $path }
    }
}

# 終了コード。4 つともこのユーザーかすべてのユーザーに入っていれば 0、入っていないものがあれば 3
function Get-NerdFontExitCode {
    param([object[]]$States)
    if (@($States | Where-Object { $_.Status -notin @('User', 'Machine') }).Count -eq 0) { return 0 }
    3
}

# 入れる字体 (このユーザーにもすべてのユーザーにも入っていないもの)
function Select-NerdFontMissing {
    param([object[]]$States)
    @($States | Where-Object { $_.Status -notin @('User', 'Machine') } | ForEach-Object { $_.Font })
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。入っていない字体の行は ⚠ を付ける
function Format-NerdFontState {
    param([object[]]$States, [string]$Version)
    [pscustomobject]@{ Text = "MesloLGM Nerd Font (Nerd Fonts の Meslo.zip。v$Version に固定)"; Warn = $false }
    foreach ($s in $States) {
        $label = $s.Font.Name.PadRight(31)
        switch ($s.Status) {
            'User' { [pscustomobject]@{ Text = "  $label : このユーザー ($($s.Path))"; Warn = $false } }
            'Machine' { [pscustomobject]@{ Text = "  $label : すべてのユーザー ($($s.Path))"; Warn = $false } }
            'Broken' { [pscustomobject]@{ Text = "⚠ $label : 登録はあるがファイルが無い ($($s.Path)) → 入れ直す"; Warn = $true } }
            default { [pscustomobject]@{ Text = "⚠ $label : 入っていない → このユーザーに入れる (UAC の確認は出ない)"; Warn = $true } }
        }
    }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# 字体の登録の値 (名前 → 中身)。読めなければ (鍵が無い・Linux の pwsh) 空
function Get-NerdFontRegistryValues {
    param([string]$Path)
    $values = @{}
    try {
        $item = Get-Item -LiteralPath $Path -ErrorAction Stop
        foreach ($name in $item.GetValueNames()) {
            if ($name) { $values[$name] = "$($item.GetValue($name))" }
        }
    } catch {
        $values = @{}
    }
    $values
}

# ファイルの SHA-256 (小文字の 16 進)。読めなければ $null
function Get-NerdFontFileHash {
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

# URL の中身を OutFile に落とす。落とせなければ例外
function Invoke-NerdFontDownload {
    param([string]$Url, [string]$OutFile)
    # 進み具合の表示は Windows PowerShell 5.1 で落とすのを大きく遅くする
    $ProgressPreference = 'SilentlyContinue'
    # 5.1 (.NET Framework) は既定で TLS 1.2 を使わないことがあり、GitHub に断られる
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }
    Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing -TimeoutSec 600 -ErrorAction Stop
}

# zip の中の名前のファイルを OutDir に取り出す (ほかのファイルは取り出さない)。取り出したパスを返す。無ければ例外
function Expand-NerdFontEntry {
    param([string]$Zip, [string]$Entry, [string]$OutDir)
    Add-Type -AssemblyName System.IO.Compression.FileSystem -ErrorAction SilentlyContinue
    $archive = [IO.Compression.ZipFile]::OpenRead($Zip)
    try {
        $found = $archive.Entries | Where-Object { $_.FullName -ceq $Entry } | Select-Object -First 1
        if (-not $found) { throw "zip に $Entry が無い" }
        $out = Join-Path $OutDir $Entry
        [IO.Compression.ZipFileExtensions]::ExtractToFile($found, $out, $true)
        $out
    } finally {
        $archive.Dispose()
    }
}

# 字体のファイルを FontDir に置き、このユーザーの登録を書く
function Install-NerdFontFile {
    param([string]$Source, [string]$Destination, [string]$ValueName, [string]$RegistryPath)
    $dir = Split-Path -Parent $Destination
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
    Copy-Item -LiteralPath $Source -Destination $Destination -Force -ErrorAction Stop
    if (-not (Test-Path -LiteralPath $RegistryPath)) {
        New-Item -Path $RegistryPath -Force | Out-Null
    }
    New-ItemProperty -LiteralPath $RegistryPath -Name $ValueName -Value $Destination -PropertyType String -Force -ErrorAction Stop | Out-Null
}

# このログオンの間にも使えるように字体を読み込ませ、字体が変わったと窓に知らせる。できなければ $false (サインインし直せば使える)
function Register-NerdFontSession {
    param([string[]]$Paths)
    try {
        if (-not ('DotfilesNerdFont.Native' -as [type])) {
            Add-Type -Namespace DotfilesNerdFont -Name Native -ErrorAction Stop -MemberDefinition @'
[DllImport("gdi32.dll", CharSet = CharSet.Unicode)]
public static extern int AddFontResource(string lpFileName);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, IntPtr lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@
        }
        $all = $true
        foreach ($p in $Paths) {
            if ([DotfilesNerdFont.Native]::AddFontResource($p) -eq 0) { $all = $false }
        }
        $result = [UIntPtr]::Zero
        # HWND_BROADCAST・WM_FONTCHANGE・SMTO_ABORTIFHUNG (応答しない窓は待たない)
        [void][DotfilesNerdFont.Native]::SendMessageTimeout([IntPtr]0xffff, 0x001D, [UIntPtr]::Zero, [IntPtr]::Zero, 2, 1000, [ref]$result)
        $all
    } catch {
        $false
    }
}

# 今の状態を読む (何も変えない)
function Get-NerdFontState {
    param([object[]]$Fonts, [string]$FontDir)
    $user = Get-NerdFontRegistryValues -Path 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts'
    $machine = Get-NerdFontRegistryValues -Path 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts'
    @(Get-NerdFontStates -Fonts $Fonts -UserValues $user -MachineValues $machine -FontDir $FontDir -Exists { param($p) Test-Path -LiteralPath $p -PathType Leaf })
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-NerdFontState {
    param([object[]]$States, [string]$Version)
    foreach ($row in (Format-NerdFontState -States $States -Version $Version)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# 落として確かめ、入っていない字体を入れる。全部入れられたら $true
function Install-NerdFontMissing {
    param($Release, [object[]]$Missing, [string]$Version, [string]$FontDir, [string]$WorkDir)
    if (-not (Test-Path -LiteralPath $WorkDir -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
    }
    $zip = Join-Path $WorkDir "Meslo-$Version.zip.download-$PID"
    $extract = Join-Path $WorkDir "extract-$PID"
    try {
        $url = Get-NerdFontDownloadUrl -Version $Version
        Write-Host "落とす: $url (約 116 MB)"
        try {
            Invoke-NerdFontDownload -Url $url -OutFile $zip
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと、上の URL (Release の版) を確かめて打ち直す'
            return $false
        }
        $actual = Get-NerdFontFileHash -Path $zip
        if (-not (Test-NerdFontHashMatch -Expected $Release.Zip -Actual $actual)) {
            Write-Host 'Meslo.zip の SHA-256 が固定した値と合わないので入れない (何も変えていない)'
            Write-Host "  固定した値 : $($Release.Zip)"
            Write-Host "  落とした物 : $actual"
            Write-Host 'Release の zip が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        New-Item -ItemType Directory -Force -Path $extract | Out-Null
        $placed = @()
        foreach ($font in $Missing) {
            $file = Expand-NerdFontEntry -Zip $zip -Entry $font.File -OutDir $extract
            $hash = Get-NerdFontFileHash -Path $file
            if (-not (Test-NerdFontHashMatch -Expected $font.Sha256 -Actual $hash)) {
                Write-Host "$($font.File) の SHA-256 が固定した値と合わないので入れない ($hash)"
                return $false
            }
            $destination = "$($FontDir.TrimEnd('\'))\$($font.File)"
            Install-NerdFontFile -Source $file -Destination $destination -ValueName (Get-NerdFontValueName -FullName $font.Name) -RegistryPath 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts'
            Write-Host "入れた: $($font.Name) ($destination)"
            $placed += $destination
        }
        if (-not (Register-NerdFontSession -Paths $placed)) {
            Write-Host '※ このログオンの間に字体を読み込ませられなかった。サインインし直すと使える'
        }
        return $true
    } finally {
        Remove-Item -LiteralPath $zip -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $extract -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Invoke-InstallNerdFont {
    param([string]$Version, [switch]$Check, [string]$FontDir, [string]$WorkDir)
    if (-not $Version) { $Version = Get-NerdFontDefaultVersion }
    $release = (Get-NerdFontReleases)[$Version]
    if (-not $release) {
        Write-Host "MesloLGM Nerd Font (Nerd Fonts の Meslo.zip。v$Version に固定)"
        Write-Host "⚠️ 版 $Version が表 (Get-NerdFontReleases) に無い → ※ の手順で直す ⚠️" -ForegroundColor Yellow
        Write-Host "※ -Version を表にある版 ($(@((Get-NerdFontReleases).Keys) -join '・')) にするか、表に行を足す"
        return 2
    }
    if (-not $FontDir) { $FontDir = "$env:LOCALAPPDATA\Microsoft\Windows\Fonts" }
    if (-not $WorkDir) { $WorkDir = "$env:LOCALAPPDATA\dotfiles\nerd-font" }

    $states = @(Get-NerdFontState -Fonts $release.Fonts -FontDir $FontDir)
    Write-NerdFontState -States $states -Version $Version
    $code = Get-NerdFontExitCode -States $states

    # 入っていれば何もしない (-Check でも、付けなくても)。-Check は入っていなくても何も変えない
    if ($code -eq 0) {
        Write-Host '入っている'
        return 0
    }
    if ($Check) {
        Write-Host '⚠️ MesloLGM Nerd Font が入っていない → Install-NerdFont で入れる (UAC の確認は出ない) ⚠️' -ForegroundColor Yellow
        return $code
    }

    $missing = @(Select-NerdFontMissing -States $states)
    $done = Install-NerdFontMissing -Release $release -Missing $missing -Version $Version -FontDir $FontDir -WorkDir $WorkDir

    # 入ったかを読み直して確かめる
    Write-Host ''
    $after = @(Get-NerdFontState -Fonts $release.Fonts -FontDir $FontDir)
    Write-NerdFontState -States $after -Version $Version
    if ($done -and ((Get-NerdFontExitCode -States $after) -eq 0)) {
        Write-Host 'Windows Terminal を開き直すと使える (字体の設定は dotfiles apply の手順 terminal が書く)'
        Write-Host '入った'
        return 0
    }
    Write-Host '入らなかった。上の出力を見て、Install-NerdFont を打ち直す (dotfiles apply でも、もう一度入れにいく)'
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで届かず、
# -Command から呼んだとき外側の exit $LASTEXITCODE が 0 を返して成功に見える。
# -IfMissing は付けなくても同じなので、本体には渡さない (runner がほかの手順と同じ形で呼ぶために受け取る)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallNerdFont -Version $Version -Check:$Check -FontDir $FontDir -WorkDir $WorkDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
