<#
.SYNOPSIS
Windows の pJPD (pollenjp/pjpd の GitHub の Release の pjpd-windows-x86_64.msi / pjpd-windows-x86_64.zip) を、決めた版に揃える。

.DESCRIPTION
dotfiles の win/pjpd/Install-Pjpd.ps1 を %USERPROFILE%\.config\powershell\ へ配る。PowerShell では Install-Pjpd
(dotfiles.ps1 の関数) と打つ (win/README.md の「pJPD」)。

pJPD (pollenJP Diagram。自作のアプリ) は、回路基板風の直交自動配線とマルチレイヤー管理を備えた構成図エディタのデスクトップアプリ
(pjpd-app.exe・pjpd-open.exe・pjpd.exe・examples\*.pjpdjson・README・ライセンス)。

既定の導入方式 (-Method msi) は、固定した版の Per-User x64 MSI インストーラー (pjpd-windows-x86_64.msi、管理者権限・UAC 不要) を
GitHub の Release から落とし、SHA-256 が表 (Get-PjpdReleases) の Msi と合うときだけ msiexec /i … /qn /norestart で
%LOCALAPPDATA%\Programs\pJPD へ導入する (ADDLOCAL は Core,PathExe,StartMenuShortcut と、-JsonDispatcher が $true (既定) なら
JsonDispatcher を追加)。導入後のディレクトリ全体が表の Tree と合うことを確かめる。置き場所に中身があれば (既存の zip 展開環境からの
移行も、前の MSI 版の入れ替えも)、旧ディレクトリを隣へバックアップ退避してから MSI を入れ、失敗時は入れかけた MSI の登録を外して
バックアップから復元する。登録済みの MSI が新しい MSI の MajorUpgrade で上がれない (同じ版・新しい版・読めない版・別の置き場所)
ときは、先に msiexec /x で外してから入れる (同じ版の /i は入れ直し (再構成) になり、入れたときの MSI を探して 1603 で落ちうる)。

Smart App Control (SAC) などで未署名の MSI 自体が止められる環境では、-Method zip で pjpd-windows-x86_64.zip 展開方式へフォールバック
できる。zip 方式では SHA-256 が表の Zip と合うときだけ隣に展開し、中の pjpd-windows-x86_64 の中身が表の Tree と合えば置き場所と
入れ替える (既に MSI 登録があれば先にアンインストールする)。そのあと、スタートメニューに pJPD.lnk を作成し、置き場所が既定のときだけ
pjpd.exe register (-JsonDispatcher が $true なら --json-dispatcher を追加) を実行して拡張子関連付けを登録する。

入っている版は、置き場所の中身の Tree (全部のファイルの SHA-256 と相対パスから作る値。Get-PjpdTreeHash) を表と突き合わせて決める
(MSI と zip の展開中身 30 ファイルは完全 1:1 のため同じ Tree になる)。MSI 登録は Windows Installer の API (UpgradeCode から。COM を
使えなければ Uninstall の情報) から、Feature の状態は HKCU\Software\pollenjp\pJPD から読む。置き場所を入れ替える必要があるときに
置き場所の pjpd-app.exe または pjpd-open.exe が動いていれば、止めずに安全に中断して知らせる。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Version
固定する版。表 (Get-PjpdReleases) にある版。版を上げるときは、表に行を足してここの既定値を変える (win/README.md の
「pJPD の新しい版を出したとき」)。

.PARAMETER Check
今の状態と固定した版・導入方式・関連付けとの差を出すだけで、何も変えない (ネットワークも使わない)。揃っていれば終了コード 0、
差や移行が要れば 1、入っていなければ 3。

.PARAMETER IfMissing
入っていなければ固定した版を入れる。入っていれば -Check と同じで、何も変えない。

.PARAMETER InstallDir
導入・展開するディレクトリ。既定は %LOCALAPPDATA%\Programs\pJPD。テストや試用時だけ一時ディレクトリへ向ける。
落としたファイルと途中の物は、その隣 (同じ親ディレクトリ) に置く。

.PARAMETER Method
導入方式。msi (既定。Per-User x64 MSI インストーラー) か zip (SAC 等向け zip 展開フォールバック)。Windows の runner は
ホストの値の [pjpd] installMethod から渡す (既定 msi のときは省略)。

.PARAMETER JsonDispatcher
.json ファイルの自動判別ディスパッチャ (pjpd-open.exe / --json-dispatcher) も登録するか。既定は $true。
MSI では ADDLOCAL に JsonDispatcher Feature を含め、zip では pjpd.exe register --json-dispatcher を実行する。
Windows の runner はホストの値の [pjpd] jsonDispatcher が false のときだけ -JsonDispatcher $false を渡す。

.PARAMETER ShortcutDir
zip 方式でスタートメニューショートカット (pJPD.lnk) を置くディレクトリ。既定はスタートメニューのプログラム
(%APPDATA%\Microsoft\Windows\Start Menu\Programs)。-InstallDir が既定でない場合は、-ShortcutDir を明示したときだけ扱う。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing,
    [string]$InstallDir = '',
    [ValidateSet('msi', 'zip')]
    [string]$Method = 'msi',
    [bool]$JsonDispatcher = $true,
    [string]$ShortcutDir = ''
)

$script:PjpdScriptRoot = $PSScriptRoot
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
# 副作用の無い関数 (Install-Pjpd.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

function Get-PjpdDefaultVersion {
    Get-WinPinVersion -Name 'pjpd' -ScriptRoot $script:PjpdScriptRoot
}

# 版ごとの SHA-256 (win/pins.json の tools.pjpd.releases から読む)。
function Get-PjpdReleases {
    $raw = Get-WinPinReleases -Name 'pjpd' -ScriptRoot $script:PjpdScriptRoot
    $out = [ordered]@{}
    foreach ($ver in $raw.Keys) {
        $src = $raw[$ver]
        $entry = @{}
        if ($src.Contains('msi') -and $src['msi']) { $entry['Msi'] = [string]$src['msi'] }
        if ($src.Contains('zip') -and $src['zip']) { $entry['Zip'] = [string]$src['zip'] }
        if ($src.Contains('tree') -and $src['tree']) { $entry['Tree'] = [string]$src['tree'] }
        $out[$ver] = $entry
    }
    $out
}

# 版の Release の MSI または zip の URL (既定は msi)
function Get-PjpdDownloadUrl {
    param(
        [string]$Version,
        [ValidateSet('msi', 'zip')]
        [string]$Method = 'msi'
    )
    $asset = if ($Method -eq 'zip') { 'pjpd-windows-x86_64.zip' } else { 'pjpd-windows-x86_64.msi' }
    "https://github.com/pollenjp/pjpd/releases/download/v$Version/$asset"
}

# pJPD の MSI の UpgradeCode (pjpd の installer/windows/pjpd.wxs。版を上げても変わらない)
function Get-PjpdUpgradeCode { '{9D7E5A8F-8BAC-4036-A4ED-A199916314FC}' }

# 中身の値 (Tree) から表の版を引く。無ければ $null (-eq は大文字小文字を区別しない)
function Find-PjpdVersion {
    param($Releases, [string]$Tree)
    if (-not $Tree) { return $null }
    foreach ($key in $Releases.Keys) {
        if ($Releases[$key].Tree -eq $Tree) { return $key }
    }
    $null
}

# SHA-256 が固定した値と同じか。どちらかが空なら同じと見ない
function Test-PjpdHashMatch {
    param([string]$Expected, [string]$Actual)
    [bool]($Expected -and $Actual -and ($Expected -eq $Actual))
}

# 中身の一覧 (相対パス → SHA-256) から、Tree の元になる文字列を作る。sha256sum の出力と同じ「<SHA-256>␣␣<相対パス>」の行を、
# 相対パスの序数の順 (ordinal。LC_ALL=C の sort と同じ) に並べ、どの行も LF で終える。相対パスの区切りは /
function Get-PjpdTreeText {
    param([hashtable]$Entries)
    [string[]]$paths = @($Entries.Keys)
    [Array]::Sort($paths, [StringComparer]::Ordinal)
    $sb = [Text.StringBuilder]::new()
    foreach ($p in $paths) {
        [void]$sb.Append("$($Entries[$p].ToLowerInvariant())  $p`n")
    }
    $sb.ToString()
}

# 文字列の UTF-8 (BOM なし) の SHA-256 (小文字の 16 進)
function Get-PjpdTextHash {
    param([string]$Text)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        -join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($Text)) | ForEach-Object { $_.ToString('x2') })
    } finally {
        $sha.Dispose()
    }
}

# StrictMode でも、無い欄を読むと $null を返す
function Get-PjpdField {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    $p = $Object.PSObject.Properties[$Name]
    if ($p) { return $p.Value }
    $null
}

# 4 要素の MSI DisplayVersion (例: 0.1.0.0) を 3 要素 (0.1.0) に揃える。3 要素以下や非バージョン文字列はそのまま返す
function ConvertTo-PjpdShortVersion {
    param([string]$Version)
    if (-not $Version) { return '' }
    if ($Version -match '^(\d+\.\d+\.\d+)\.0$') { return $Matches[1] }
    $Version
}

# MSI 登録の InstallDir が目標の InstallDir と一致するか (末尾区切りと大文字小文字を無視)。
# 登録側の InstallDir が空なら一致とみなさない
function Test-PjpdMsiPathMatch {
    param([string]$RegisteredDir, [string]$InstallDir)
    if ((-not $RegisteredDir) -or (-not $InstallDir)) { return $false }
    [string]::Equals(
        $RegisteredDir.TrimEnd('\', '/').Replace('/', '\'),
        $InstallDir.TrimEnd('\', '/').Replace('/', '\'),
        [StringComparison]::OrdinalIgnoreCase
    )
}

# MSI 導入時に ADDLOCAL に渡す Feature の一覧 (pjpd.wxs の Feature ID)
function Get-PjpdMsiFeatures {
    param([bool]$JsonDispatcher = $true)
    $features = @('Core', 'PathExe', 'StartMenuShortcut')
    if ($JsonDispatcher) { $features += 'JsonDispatcher' }
    $features
}

# 現在の MSI 登録の Feature 状態が、望む Feature (PathExe=on, StartMenuShortcut=on, JsonDispatcher=$JsonDispatcher) と一致するか
function Test-PjpdMsiFeaturesMatch {
    param($MsiReg, [bool]$JsonDispatcher = $true)
    if (-not $MsiReg) { return $false }
    [bool](
        [bool](Get-PjpdField $MsiReg 'PathExe') -and
        [bool](Get-PjpdField $MsiReg 'StartMenuShortcut') -and
        ([bool](Get-PjpdField $MsiReg 'JsonDispatcher') -eq $JsonDispatcher)
    )
}

# msiexec.exe に渡すサイレント導入引数 (Start-Process -ArgumentList は要素を空白で結合するだけなので、空白を含みうるパスは二重引用符で囲む)
function Get-PjpdMsiArguments {
    param(
        [string]$MsiPath,
        [string]$InstallDir,
        [bool]$JsonDispatcher = $true,
        [string]$LogPath = ''
    )
    $dir = $InstallDir.TrimEnd('\', '/')
    $features = Get-PjpdMsiFeatures -JsonDispatcher $JsonDispatcher
    $list = @(
        '/i',
        "`"$MsiPath`"",
        '/qn',
        '/norestart',
        "INSTALLFOLDER=`"$dir`"",
        "ADDLOCAL=$($features -join ',')"
    )
    if ($LogPath) {
        $list += '/l*v'
        $list += "`"$LogPath`""
    }
    $list
}

# 登録してある版から、新しい MSI の /i が MajorUpgrade で上がれるか (登録の版が固定した版より古いときだけ)。
# 同じ版は /i が入れ直し (再構成) になり、元の MSI を探して 1603 で落ちうる。
# 新しい版は MajorUpgrade が下げるのを断る。読めない版も上がれないとみなす (どれも先に /x で外す)
function Test-PjpdMsiUpgradable {
    param([string]$Registered, [string]$Target)
    $r = $null
    $t = $null
    if (-not [version]::TryParse((ConvertTo-PjpdShortVersion -Version $Registered), [ref]$r)) { return $false }
    if (-not [version]::TryParse($Target, [ref]$t)) { return $false }
    $r -lt $t
}

# Uninstall の情報 (キーの名前と値) が pJPD の MSI のものなら、ProductCode と版を返す (違えば $null)。
# ProductCode は、キーの名前が {GUID} ならそれ、ほか (UserData の InstallProperties のキーは詰めた GUID) は UninstallString
# (MsiExec.exe /X{GUID} か /I{GUID}) から取る
function ConvertFrom-PjpdUninstallEntry {
    param([string]$KeyName, $Props)
    if (-not $Props) { return $null }
    if ((Get-PjpdField $Props 'WindowsInstaller') -ne 1) { return $null }
    if ("$(Get-PjpdField $Props 'Publisher')" -cne 'pollenjp') { return $null }
    if ("$(Get-PjpdField $Props 'DisplayName')" -cne 'pJPD') { return $null }
    $guid = '\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}'
    $code = ''
    if ($KeyName -match "^$guid$") {
        $code = $KeyName
    } elseif ("$(Get-PjpdField $Props 'UninstallString')" -match $guid) {
        $code = $Matches[0]
    }
    if (-not $code) { return $null }
    [pscustomobject]@{ ProductCode = $code.ToUpperInvariant(); Version = "$(Get-PjpdField $Props 'DisplayVersion')" }
}

# 製品 (ProductCode と版) と HKCU\Software\pollenjp\pJPD の値から、MSI 登録の形にする
function ConvertTo-PjpdMsiRegistration {
    param($Product, $App)
    if (-not $Product) { return $null }
    $rawDir = "$(Get-PjpdField $App 'InstallDir')"
    $installDir = if ($rawDir) { $rawDir.TrimEnd('\', '/') } else { $null }
    [pscustomobject]@{
        ProductCode       = "$($Product.ProductCode)"
        Version           = "$($Product.Version)"
        InstallDir        = $installDir
        Core              = ((Get-PjpdField $App 'Core') -eq 1)
        JsonDispatcher    = ((Get-PjpdField $App 'JsonDispatcher') -eq 1)
        PathExe           = ((Get-PjpdField $App 'PathExe') -eq 1)
        StartMenuShortcut = ((Get-PjpdField $App 'StartMenuShortcut') -eq 1)
        DesktopShortcut   = ((Get-PjpdField $App 'DesktopShortcut') -eq 1)
    }
}

# zip 方式で pjpd.exe に渡す register 引数
function Get-PjpdRegisterArguments {
    param([bool]$JsonDispatcher = $true)
    if ($JsonDispatcher) { return @('register', '--json-dispatcher') }
    @('register')
}

# スタートメニューのショートカットが exe を指しているか。'ok' / 'missing' / 'other'
function Get-PjpdShortcutKind {
    param([bool]$Exists, [string]$LinkTarget, [string]$Exe)
    if (-not $Exists) { return 'missing' }
    if ($LinkTarget -and [string]::Equals($LinkTarget.Replace('/', '\'), $Exe.Replace('/', '\'), [StringComparison]::OrdinalIgnoreCase)) { return 'ok' }
    'other'
}

# HKCU の拡張子関連付けが、この置き場所と JsonDispatcher の望みに合っているか (zip 方式で既定の置き場所のときだけ見る)。
# Linux 上の pwsh テストでもドライブ文字付きパス (C:\...) を安全に比べられるよう Join-Path を使わず区切りを揃えて照合する
function Test-PjpdRegistrationMatch {
    param($Registration, [string]$InstallDir, [bool]$JsonDispatcher = $true)
    if ((-not $Registration) -or (-not $InstallDir)) { return $false }
    if ("$(Get-PjpdField $Registration 'PjpdJsonProgId')" -cne 'pJPD.Diagram') { return $false }
    $base = $InstallDir.TrimEnd('\', '/').Replace('/', '\')
    $appExe = "$base\pjpd-app.exe"
    $diagramCmd = "$(Get-PjpdField $Registration 'DiagramCommand')".Replace('/', '\')
    if ($diagramCmd.IndexOf($appExe, [StringComparison]::OrdinalIgnoreCase) -lt 0) { return $false }
    if ($JsonDispatcher) {
        $openExe = "$base\pjpd-open.exe"
        $dispCmd = "$(Get-PjpdField $Registration 'DispatcherCommand')".Replace('/', '\')
        if ($dispCmd.IndexOf($openExe, [StringComparison]::OrdinalIgnoreCase) -lt 0) { return $false }
    }
    $true
}

# 入っているか・入っている版・固定した版・導入方式・MSI 登録から、することを決める。
#   install  未導入 (終了コード 3)
#   migrate  Method=msi で既存ディレクトリがあるが MSI 未登録 (zip からの自動移行。終了コード 1)
#   change   版ズレ・中身不一致・MSI Feature 不一致・MSI→zip 切替・登録のみ残存・別置き場所の登録 (終了コード 1)
#   none     本体と導入方式は揃っている
function Get-PjpdPlan {
    param(
        [bool]$Exists,
        [string]$Installed,
        [string]$Target,
        [ValidateSet('msi', 'zip')]
        [string]$Method = 'msi',
        $MsiReg = $null,
        $OtherMsiReg = $null,
        [bool]$JsonDispatcher = $true
    )
    $anyReg = [bool]($MsiReg -or $OtherMsiReg)
    if ($Method -eq 'zip') {
        if ((-not $Exists) -and (-not $anyReg)) { return 'install' }
        if ($anyReg) { return 'change' }
        if ($Installed -cne $Target) { return 'change' }
        return 'none'
    }
    if ((-not $Exists) -and (-not $anyReg)) { return 'install' }
    if ($Exists -and (-not $anyReg)) { return 'migrate' }
    if ($OtherMsiReg) { return 'change' }
    if (-not $Exists) { return 'change' }
    if ($Installed -cne $Target) { return 'change' }
    $regVer = ConvertTo-PjpdShortVersion -Version "$(Get-PjpdField $MsiReg 'Version')"
    if ($regVer -cne $Target) { return 'change' }
    if (-not (Test-PjpdMsiFeaturesMatch -MsiReg $MsiReg -JsonDispatcher $JsonDispatcher)) { return 'change' }
    'none'
}

# 入れ替えの向き。版は X.Y.Z なので [version] で比べる (0.10.0 は 0.9.0 より新しい)
function Get-PjpdDirection {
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

# 動いている pjpd-app.exe / pjpd-open.exe が、置き場所を入れ替える邪魔になるか。
# パスが読めない (管理者として動いているなど) ときは、置き場所のものかもしれないので邪魔と見る
function Test-PjpdBusyPath {
    param([string]$Path, [string]$InstallDir)
    if (-not $Path) { return $true }
    $normPath = $Path.Replace('/', '\')
    $normDir = $InstallDir.TrimEnd('\', '/').Replace('/', '\')
    $normPath.StartsWith("$normDir\", [StringComparison]::OrdinalIgnoreCase)
}

# 前の実行が残した途中の物か (置き場所の隣の <置き場所の名前>.download-*・.new-*・.old-*・.msi-*)
function Test-PjpdLeftoverName {
    param([string]$Name, [string]$Leaf)
    foreach ($kind in 'download', 'new', 'old', 'msi') {
        if ($Name.StartsWith("$Leaf.$kind-", [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    $false
}

# 終了コード。入っていなければ 3、版・導入方式・(zip ならショートカットと関連付けも) 揃っていれば 0、ほかは 1
function Get-PjpdExitCode {
    param($State)
    if ($State.Plan -eq 'install') { return 3 }
    if ($State.Plan -ne 'none') { return 1 }
    if ("$(Get-PjpdField $State 'Method')" -eq 'zip') {
        if ([bool](Get-PjpdField $State 'ShortcutInScope') -and ("$(Get-PjpdField $State 'ShortcutKind')" -ne 'ok')) { return 1 }
        if ([bool](Get-PjpdField $State 'RegistrationInScope') -and (-not [bool](Get-PjpdField $State 'RegistrationMatch'))) { return 1 }
    }
    0
}

# 手で打つ直し方のコマンド (既定と違う引数だけ添える)
function Get-PjpdFixCommand {
    param([string]$Method = 'msi', [bool]$JsonDispatcher = $true)
    $parts = @('Install-Pjpd')
    if ($Method -eq 'zip') { $parts += '-Method zip' }
    if (-not $JsonDispatcher) { $parts += '-JsonDispatcher $false' }
    $parts -join ' '
}

# 部品の字 (状態の表の導入方式に出す)
function Get-PjpdMsiPartsText {
    param([bool]$PathExe, [bool]$StartMenuShortcut, [bool]$JsonDispatcher)
    $parts = @()
    if ($PathExe) { $parts += 'PATH' }
    if ($StartMenuShortcut) { $parts += 'スタートメニュー' }
    if ($JsonDispatcher) { $parts += '.json ディスパッチャ' }
    if ($parts.Count -eq 0) { return '部品なし' }
    $parts -join '・'
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。直すことがある行だけ先頭に ⚠ を付け、
# ほかは 2 字下げる。ずれそのものではないこと (動いている pjpd-app.exe / pjpd-open.exe がある) は ※ で添える
function Format-PjpdState {
    param($State, [string]$Target, [string]$InstallDir)
    $method = if (Get-PjpdField $State 'Method') { "$($State.Method)" } else { 'msi' }
    $jsonDisp = if ($null -ne (Get-PjpdField $State 'JsonDispatcher')) { [bool]$State.JsonDispatcher } else { $true }
    $msiReg = Get-PjpdField $State 'MsiReg'
    $otherReg = Get-PjpdField $State 'OtherMsiReg'
    $anyReg = if ($msiReg) { $msiReg } else { $otherReg }
    $featuresMatch = (-not $msiReg) -or (Test-PjpdMsiFeaturesMatch -MsiReg $msiReg -JsonDispatcher $jsonDisp)

    $wantMethodText = if ($method -eq 'zip') {
        if ($jsonDisp) { 'zip (SAC フォールバック・.json ディスパッチャ)' } else { 'zip (SAC フォールバック)' }
    } else {
        "msi ($(Get-PjpdMsiPartsText -PathExe $true -StartMenuShortcut $true -JsonDispatcher $jsonDisp))"
    }
    $methodWarn = $false
    $methodText = if ($State.Plan -eq 'install') {
        $wantMethodText
    } elseif ($State.Plan -eq 'migrate') {
        $methodWarn = $true
        "zip → $wantMethodText (自動移行)"
    } elseif (($method -eq 'zip') -and $anyReg) {
        $methodWarn = $true
        "msi → $wantMethodText (切り替え)"
    } elseif (($method -eq 'msi') -and $msiReg -and (-not $featuresMatch)) {
        $methodWarn = $true
        $curFeat = Get-PjpdMsiPartsText -PathExe ([bool]$msiReg.PathExe) -StartMenuShortcut ([bool]$msiReg.StartMenuShortcut) -JsonDispatcher ([bool]$msiReg.JsonDispatcher)
        "msi ($curFeat) → $wantMethodText (Feature 変更)"
    } else {
        $wantMethodText
    }

    $regVer = ConvertTo-PjpdShortVersion -Version "$(Get-PjpdField $msiReg 'Version')"
    $versionSame = ($State.Exists -and ($State.Installed -ceq $Target) -and ((-not $msiReg) -or ($regVer -ceq $Target)))
    $direction = switch ($State.Direction) {
        'up' { ' (上げる)' }
        'down' { ' (下げる)' }
        default { '' }
    }
    $sameText = if (($method -eq 'zip') -and $anyReg) { 'そのまま (zip に切り替える)' }
    elseif ($otherReg) { 'そのまま (この置き場所に入れ直す)' }
    elseif (-not $featuresMatch) { 'そのまま (Feature を変える)' }
    else { 'そのまま (入れ直す)' }
    $planText = switch ($State.Plan) {
        'install' { '入れる' }
        'migrate' { if ($versionSame) { 'そのまま (MSI へ移行)' } else { "入れ替える$direction" } }
        'change' { if ($versionSame) { $sameText } else { "入れ替える$direction" } }
        default { 'そのまま' }
    }
    $versionWarn = ($State.Plan -eq 'install') -or (($State.Plan -in 'change', 'migrate') -and (-not $versionSame))
    $installedText = if ($State.Plan -eq 'install') { '入っていない' }
    elseif (-not $State.Exists) { if ($msiReg) { "不明 (置き場所が無く、MSI の登録 ($regVer) だけがある)" } else { '入っていない' } }
    elseif ($State.Installed) { $State.Installed }
    elseif (-not $State.Tree) { '不明 (中身を読めない)' }
    else { '不明 (中身が表のどの版とも合わない)' }

    $rows = @(
        @{ Text = "pJPD (GitHub の Release、$InstallDir)"; Warn = $false; Indent = $false }
        @{ Text = "導入方式         : $methodText"; Warn = $methodWarn; Indent = $true }
        @{ Text = "入っている版     : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版       : $Target → $planText"; Warn = $versionWarn; Indent = $true }
    )
    if ($otherReg) {
        $otherDir = "$(Get-PjpdField $otherReg 'InstallDir')"
        if (-not $otherDir) { $otherDir = '(置き場所が分からない)' }
        $rows += @{ Text = "別の置き場所の MSI : $otherDir (この置き場所へ移す)"; Warn = $true; Indent = $true }
    }
    if (($method -eq 'zip') -and [bool](Get-PjpdField $State 'ShortcutInScope')) {
        $sk = "$(Get-PjpdField $State 'ShortcutKind')"
        $st = "$(Get-PjpdField $State 'ShortcutTarget')"
        $shortcutText = switch ($sk) {
            'ok' { 'あり' }
            'missing' { '無し → 作る' }
            default { if ($st) { "$st を指している → 作り直す" } else { '中身が読めない → 作り直す' } }
        }
        $rows += @{ Text = "スタートメニュー : $shortcutText"; Warn = ($sk -ne 'ok'); Indent = $true }
    }
    if (($method -eq 'zip') -and [bool](Get-PjpdField $State 'RegistrationInScope')) {
        $regOk = [bool](Get-PjpdField $State 'RegistrationMatch')
        $regLabel = if ($jsonDisp) { '.pjpdjson と .json ディスパッチャ' } else { '.pjpdjson' }
        $regText = if ($regOk) { "登録済み ($regLabel)" } else { "未登録または不一致 → pjpd.exe register で揃える ($regLabel)" }
        $rows += @{ Text = "拡張子関連付け   : $regText"; Warn = (-not $regOk); Indent = $true }
    }
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    if (($State.Plan -in 'change', 'migrate') -and ($State.BusyCount -gt 0)) {
        [pscustomobject]@{ Text = "※ pjpd-app.exe / pjpd-open.exe が $($State.BusyCount) 個動いている。入れ替えるには、pJPD の窓を閉じてから打ち直す (このスクリプトは止めない)"; Warn = $false }
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (テストでは偽物に差し替えるか、一時ディレクトリで確かめる)
# ---------------------------------------------------------------------------

# ファイルの SHA-256 (小文字の 16 進)。読めなければ $null。
# Get-FileHash は使わない (PowerShell 7 から起こした 5.1 で見つからなくなることがある)
function Get-PjpdFileHash {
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

# ディレクトリの中身の値 (Tree)。中の全部のファイル (下のディレクトリのものも) の SHA-256 と、ディレクトリからの相対パス
# (区切りは /) から Get-PjpdTreeText の文字列を作り、その SHA-256 を返す。ディレクトリが無い・読めないファイルがあれば $null
function Get-PjpdTreeHash {
    param([string]$Dir)
    if (-not (Test-Path -LiteralPath $Dir -PathType Container)) { return $null }
    $root = [IO.Path]::GetFullPath($Dir).TrimEnd('\', '/')
    $entries = @{}
    try {
        foreach ($file in [IO.Directory]::EnumerateFiles($root, '*', [IO.SearchOption]::AllDirectories)) {
            $hash = Get-PjpdFileHash -Path $file
            if (-not $hash) { return $null }
            $entries[$file.Substring($root.Length + 1).Replace('\', '/')] = $hash
        }
    } catch {
        return $null
    }
    Get-PjpdTextHash -Text (Get-PjpdTreeText -Entries $entries)
}

# URL の中身を OutFile に落とす。落とせなければ例外
function Invoke-PjpdDownload {
    param([string]$Url, [string]$OutFile)
    $ProgressPreference = 'SilentlyContinue'
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }
    Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing -TimeoutSec 120 -ErrorAction Stop
}

# zip を Destination に展開する。展開できなければ例外 (Expand-Archive は使わない)
function Expand-PjpdZip {
    param([string]$ZipPath, [string]$Destination)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($ZipPath, $Destination)
}

# ディレクトリの名前を変える (同じ親ディレクトリの中なので移すだけ)。中のファイルを開いているプロセスがあると例外
function Move-PjpdDirectory {
    param([string]$Source, [string]$Destination)
    [IO.Directory]::Move($Source, $Destination)
}

# 置き場所を入れ替える邪魔になる、動いている pjpd-app.exe / pjpd-open.exe
function Get-PjpdBusyProcess {
    param([string]$InstallDir)
    @(Get-Process -Name 'pjpd-app', 'pjpd-open' -ErrorAction SilentlyContinue | Where-Object {
            $path = $null
            try { $path = $_.Path } catch { $path = $null }
            Test-PjpdBusyPath -Path $path -InstallDir $InstallDir
        })
}

# Windows か (Linux の pwsh のテストでは COM も HKCU も無い)。Windows PowerShell 5.1 には $IsWindows が無いので OSVersion で見る
function Test-PjpdWindows { [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT }

# 既定の置き場所 (%LOCALAPPDATA%\Programs\pJPD)。LOCALAPPDATA が無ければ $null
function Get-PjpdDefaultInstallDir {
    if (-not $env:LOCALAPPDATA) { return $null }
    Join-Path $env:LOCALAPPDATA 'Programs\pJPD'
}

# 置き場所が既定か (大文字小文字と末尾の区切りを問わない)。一時の置き場所で試すときに、本物の拡張子関連付けやスタートメニューに触らないため
function Test-PjpdDefaultInstallDir {
    param([string]$InstallDir)
    $default = Get-PjpdDefaultInstallDir
    if (-not $default) { return $false }
    $resolved = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($default).TrimEnd('\', '/')
    [string]::Equals($resolved, $InstallDir.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)
}

# Windows Installer の API (COM の WindowsInstaller.Installer) で、UpgradeCode に結ばれた製品 (ProductCode と版) を並べる
function Get-PjpdMsiRelatedProducts {
    param([string]$UpgradeCode)
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $get = [Reflection.BindingFlags]::GetProperty
    $type = $installer.GetType()
    $list = $type.InvokeMember('RelatedProducts', $get, $null, $installer, @($UpgradeCode))
    $count = [int]$list.GetType().InvokeMember('Count', $get, $null, $list, $null)
    for ($i = 0; $i -lt $count; $i++) {
        $code = "$($list.GetType().InvokeMember('Item', $get, $null, $list, @($i)))"
        $ver = ''
        try { $ver = "$($type.InvokeMember('ProductInfo', $get, $null, $installer, @($code, 'VersionString')))" } catch { $ver = '' }
        [pscustomobject]@{ ProductCode = $code; Version = $ver }
    }
}

# COM を使えないときの控え: Uninstall の情報を、per-user の MSI が置きうる所から探す
function Get-PjpdMsiProductFromRegistry {
    $roots = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall'
    )
    foreach ($root in $roots) {
        if (-not (Test-Path -LiteralPath $root)) { continue }
        foreach ($key in @(Get-ChildItem -LiteralPath $root -ErrorAction SilentlyContinue)) {
            $p = Get-ItemProperty -LiteralPath $key.PSPath -ErrorAction SilentlyContinue
            $entry = ConvertFrom-PjpdUninstallEntry -KeyName $key.PSChildName -Props $p
            if ($entry) { return $entry }
        }
    }
    $sid = try { [Security.Principal.WindowsIdentity]::GetCurrent().User.Value } catch { '' }
    if (-not $sid) { return $null }
    $products = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\$sid\Products"
    if (-not (Test-Path -LiteralPath $products)) { return $null }
    foreach ($key in @(Get-ChildItem -LiteralPath $products -ErrorAction SilentlyContinue)) {
        $propsKey = Join-Path $key.PSPath 'InstallProperties'
        if (-not (Test-Path -LiteralPath $propsKey)) { continue }
        $p = Get-ItemProperty -LiteralPath $propsKey -ErrorAction SilentlyContinue
        $entry = ConvertFrom-PjpdUninstallEntry -KeyName $key.PSChildName -Props $p
        if ($entry) { return $entry }
    }
    $null
}

# Windows Installer に登録された pJPD の製品 (ProductCode と版) を返す (無ければ $null)
function Get-PjpdMsiProduct {
    if (-not (Test-PjpdWindows)) { return $null }
    $products = $null
    try {
        $products = @(Get-PjpdMsiRelatedProducts -UpgradeCode (Get-PjpdUpgradeCode))
    } catch {
        $products = $null
    }
    if ($null -eq $products) { return Get-PjpdMsiProductFromRegistry }
    if ($products.Count -eq 0) { return $null }
    $products[0]
}

# pJPD の MSI が書く HKCU\Software\pollenjp\pJPD (InstallDir と Feature ごとの印) を読む。無ければ $null
function Get-PjpdAppKey {
    if (-not (Test-PjpdWindows)) { return $null }
    $appKey = 'HKCU:\Software\pollenjp\pJPD'
    if (-not (Test-Path -LiteralPath $appKey)) { return $null }
    Get-ItemProperty -LiteralPath $appKey -ErrorAction SilentlyContinue
}

# Windows Installer (Per-User MSI) の登録状態を読む。未登録または Windows でない環境では $null
function Get-PjpdMsiRegistration {
    $product = Get-PjpdMsiProduct
    if (-not $product) { return $null }
    ConvertTo-PjpdMsiRegistration -Product $product -App (Get-PjpdAppKey)
}

# msiexec.exe を実行して終了コードを返す。起こせなければ Code は $null で Failure にわけ
function Invoke-PjpdMsiExec {
    param([string[]]$Arguments)
    try {
        $p = Start-Process -FilePath 'msiexec.exe' -ArgumentList $Arguments -Wait -PassThru -NoNewWindow -ErrorAction Stop
        [pscustomobject]@{ Code = [int]$p.ExitCode; Failure = '' }
    } catch {
        [pscustomobject]@{ Code = $null; Failure = $_.Exception.Message }
    }
}

# 登録した製品を msiexec /x で外す。外せたら (登録が無かった 1605 も) $true。外せなければ、わけを出して $false
function Remove-PjpdMsiProduct {
    param([string]$ProductCode, [string]$Why, [string]$LogPath = '')
    $arguments = @('/x', $ProductCode, '/qn', '/norestart')
    if ($LogPath) {
        $arguments += '/l*v'
        $arguments += "`"$LogPath`""
    }
    Write-Host "${Why}: msiexec $($arguments -join ' ')"
    $r = Invoke-PjpdMsiExec -Arguments $arguments
    if ($r.Code -in 0, 3010, 1605) { return $true }
    if ($null -eq $r.Code) {
        Write-Host "msiexec を起こせなかった: $($r.Failure)"
    } else {
        Write-Host "MSI を外せなかった (終了コード $($r.Code))"
    }
    if ($LogPath -and (Test-Path -LiteralPath $LogPath -PathType Leaf)) { Write-Host "  ログ: $LogPath" }
    $false
}

# ショートカットが指す先。読めなければ空 (WScript.Shell の COM。Windows だけ)
function Get-PjpdShortcutTarget {
    param([string]$Path)
    if (-not (Test-PjpdWindows)) { return '' }
    $shell = New-Object -ComObject WScript.Shell
    try {
        "$($shell.CreateShortcut($Path).TargetPath)"
    } finally {
        [void][Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
    }
}

# pjpd-app.exe を指すスタートメニューショートカットを作る (あれば上書きする)
function New-PjpdShortcut {
    param([string]$Path, [string]$Target)
    $dir = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    $shell = New-Object -ComObject WScript.Shell
    try {
        $link = $shell.CreateShortcut($Path)
        $link.TargetPath = $Target
        $link.WorkingDirectory = Split-Path -Parent $Target
        $link.Description = 'pJPD Architecture Diagram Editor'
        $link.Save()
    } finally {
        [void][Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
    }
}

# HKCU の拡張子関連付けを読む (Windows でなければ $null)
function Get-PjpdRegistration {
    if (-not (Test-PjpdWindows)) { return $null }
    $readDefault = {
        param([string]$RegPath)
        if (-not (Test-Path -LiteralPath $RegPath)) { return '' }
        $p = Get-ItemProperty -LiteralPath $RegPath -ErrorAction SilentlyContinue
        "$(Get-PjpdField $p '(default)')"
    }
    [pscustomobject]@{
        PjpdJsonProgId    = (& $readDefault 'HKCU:\Software\Classes\.pjpdjson')
        DiagramCommand    = (& $readDefault 'HKCU:\Software\Classes\pJPD.Diagram\shell\open\command')
        DispatcherCommand = (& $readDefault 'HKCU:\Software\Classes\pJPD.JsonDispatcher\shell\open\command')
    }
}

# pjpd.exe を打ち、終了コードと出力の行を返す。起こせなければ Code は $null で Failure にわけ
function Invoke-PjpdCli {
    param([string]$Exe, [string[]]$Arguments)
    if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
        return [pscustomobject]@{ Code = $null; Lines = @(); Failure = "$Exe が無い" }
    }
    $ErrorActionPreference = 'Continue'
    $savedEncoding = $null
    try {
        $savedEncoding = [Console]::OutputEncoding
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    } catch {
        $savedEncoding = $null
    }
    try {
        $lines = @(& $Exe @Arguments 2>&1 | ForEach-Object { "$_" })
        [pscustomobject]@{ Code = $LASTEXITCODE; Lines = $lines; Failure = '' }
    } catch {
        [pscustomobject]@{ Code = $null; Lines = @(); Failure = $_.Exception.Message }
    } finally {
        if ($savedEncoding) {
            try { [Console]::OutputEncoding = $savedEncoding } catch { $savedEncoding = $null }
        }
    }
}

# 今の状態を読む (何も変えない。管理者は要らない)
function Get-PjpdState {
    param(
        [string]$InstallDir,
        [string]$Target,
        $Releases,
        [ValidateSet('msi', 'zip')]
        [string]$Method = 'msi',
        [bool]$JsonDispatcher = $true,
        [string]$ShortcutPath = '',
        [bool]$ShortcutInScope = $false,
        [bool]$RegistrationInScope = $false
    )
    $exists = Test-Path -LiteralPath $InstallDir -PathType Container
    $tree = $null
    if ($exists) { $tree = Get-PjpdTreeHash -Dir $InstallDir }
    $installed = Find-PjpdVersion -Releases $Releases -Tree $tree
    $rawMsiReg = Get-PjpdMsiRegistration
    $msiReg = $null
    $otherMsiReg = $null
    if ($rawMsiReg) {
        if (Test-PjpdMsiPathMatch -RegisteredDir "$(Get-PjpdField $rawMsiReg 'InstallDir')" -InstallDir $InstallDir) {
            $msiReg = $rawMsiReg
        } else {
            $otherMsiReg = $rawMsiReg
        }
    }
    $shortcutKind = 'ok'
    $shortcutTarget = $null
    if (($Method -eq 'zip') -and $ShortcutInScope -and $ShortcutPath) {
        $linkExists = Test-Path -LiteralPath $ShortcutPath -PathType Leaf
        if ($linkExists) { $shortcutTarget = Get-PjpdShortcutTarget -Path $ShortcutPath }
        $shortcutKind = Get-PjpdShortcutKind -Exists $linkExists -LinkTarget "$shortcutTarget" -Exe (Join-Path $InstallDir 'pjpd-app.exe')
    }
    $regMatch = $true
    if (($Method -eq 'zip') -and $RegistrationInScope) {
        $reg = Get-PjpdRegistration
        $regMatch = Test-PjpdRegistrationMatch -Registration $reg -InstallDir $InstallDir -JsonDispatcher $JsonDispatcher
    }
    [pscustomobject]@{
        Exists              = $exists
        Tree                = $tree
        Installed           = $installed
        Method              = $Method
        JsonDispatcher      = $JsonDispatcher
        MsiReg              = $msiReg
        OtherMsiReg         = $otherMsiReg
        Plan                = Get-PjpdPlan -Exists $exists -Installed $installed -Target $Target -Method $Method -MsiReg $msiReg -OtherMsiReg $otherMsiReg -JsonDispatcher $JsonDispatcher
        Direction           = Get-PjpdDirection -Installed $installed -Target $Target
        BusyCount           = @(Get-PjpdBusyProcess -InstallDir $InstallDir).Count
        ShortcutInScope     = $ShortcutInScope
        ShortcutKind        = $shortcutKind
        ShortcutTarget      = $shortcutTarget
        RegistrationInScope = $RegistrationInScope
        RegistrationMatch   = $regMatch
    }
}

# 状態の表の行を出す。直すことがある行 (⚠) は黄色にする
function Write-PjpdRows {
    param($Rows)
    foreach ($row in $Rows) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# 置き場所の隣の作業場所を用意する (親が無ければ作る。止められた前の実行が残した 10 分より古い途中の物を消す)
function Initialize-PjpdWorkArea {
    param([string]$InstallDir)
    $parent = Split-Path -Parent $InstallDir
    $leaf = Split-Path -Leaf $InstallDir
    $created = $false
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
        $created = $true
    }
    Get-ChildItem -LiteralPath $parent -Force -ErrorAction SilentlyContinue |
        Where-Object { (Test-PjpdLeftoverName -Name $_.Name -Leaf $leaf) -and ($_.LastWriteTime -lt (Get-Date).AddMinutes(-10)) } |
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    [pscustomobject]@{ Parent = $parent; Leaf = $leaf; CreatedParent = $created }
}

function Close-PjpdWorkArea {
    param($Area)
    if ($Area.CreatedParent -and -not (Get-ChildItem -LiteralPath $Area.Parent -Force -ErrorAction SilentlyContinue)) {
        Remove-Item -LiteralPath $Area.Parent -Force -ErrorAction SilentlyContinue
    }
}

# 固定した版の MSI を落として SHA-256 を確かめ、msiexec /i … /qn で導入する。置けたら $true。
# 置き場所があれば (zip 版でも MSI 版でも)、msiexec の前に隣の .old-<PID> へ退避し、失敗したら入れかけた MSI の登録を外して戻す。
# 登録が残っていて新しい MSI の /i が MajorUpgrade で上がれない (同じ版・新しい版・読めない版・別の置き場所) ときは、先に /x で外す
function Save-PjpdMsi {
    param(
        [string]$Url,
        [string]$ExpectedMsi,
        [string]$ExpectedTree,
        [string]$InstallDir,
        [bool]$JsonDispatcher,
        $State,
        [string]$Target
    )
    $area = Initialize-PjpdWorkArea -InstallDir $InstallDir
    $parent = $area.Parent
    $leaf = $area.Leaf
    $download = Join-Path $parent "$leaf.download-$PID.msi"
    $log = Join-Path $parent "$leaf.msi-$PID.log"
    $uninstallLog = Join-Path $parent "$leaf.msi-$PID-uninstall.log"
    $undoLog = Join-Path $parent "$leaf.msi-$PID-undo.log"
    $old = Join-Path $parent "$leaf.old-$PID"
    $before = if ($State.MsiReg) { $State.MsiReg } else { $State.OtherMsiReg }
    $tx = @{ KeepOld = $false; KeepLogs = @(); BackedUp = $false; KeptCode = $(if ($before) { "$($before.ProductCode)" } else { '' }) }
    $undo = {
        $now = Get-PjpdMsiRegistration
        if ($now -and ("$($now.ProductCode)" -ne $tx.KeptCode)) {
            if (-not (Remove-PjpdMsiProduct -ProductCode $now.ProductCode -Why '入れかけた MSI を外す' -LogPath $undoLog)) {
                $tx.KeepLogs += $undoLog
                Write-Host "⚠️ 入れかけた MSI の登録 ($($now.ProductCode)) が残った。登録だけが残ると、置き場所の中身と食い違う ⚠️" -ForegroundColor Yellow
                Write-Host "  外すには: msiexec /x $($now.ProductCode) /qn /norestart (外した後に Install-Pjpd を打ち直す)"
            }
        }
        if (-not $tx.BackedUp) { return }
        if (Test-Path -LiteralPath $InstallDir) {
            Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
        }
        try {
            Move-PjpdDirectory -Source $old -Destination $InstallDir
            $tx.BackedUp = $false
            Write-Host '前の中身に戻した (ロールバック完了)'
        } catch {
            $tx.KeepOld = $true
            Write-Host "前の中身を戻せなかった: $($_.Exception.Message)"
            Write-Host "前の中身は $old に残してある。Install-Pjpd -Method zip を打ち直せば zip 版に戻せる"
        }
    }
    try {
        Write-Host "落とす: $Url"
        try {
            Invoke-PjpdDownload -Url $Url -OutFile $download
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと、上の URL (Release の版と MSI の名前) を確かめて打ち直す'
            return $false
        }
        $actual = Get-PjpdFileHash -Path $download
        if (-not $actual) {
            Write-Host '落とした物を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-PjpdHashMatch -Expected $ExpectedMsi -Actual $actual)) {
            Write-Host 'MSI の SHA-256 が固定した値と合わないので入れない (何も変えていない)'
            Write-Host "  固定した値 : $ExpectedMsi"
            Write-Host "  落とした物 : $actual"
            Write-Host 'Release の MSI が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        if ($State.Exists) {
            $what = if ($State.MsiReg) { '前の中身 (MSI 版)' } else { '旧 zip 環境' }
            try {
                Move-PjpdDirectory -Source $InstallDir -Destination $old
                $tx.BackedUp = $true
                try { (Get-Item -LiteralPath $old -Force).LastWriteTime = Get-Date } catch { }
                Write-Host "${what}をバックアップ退避した: $old"
            } catch {
                Write-Host "${what}を退避できなかった: $($_.Exception.Message)"
                Write-Host 'pJPD (pjpd-app.exe / pjpd-open.exe) が動いていれば、窓を閉じてから打ち直す (何も変えていない)'
                return $false
            }
        }
        $uninstall = $null
        if ($State.OtherMsiReg) {
            $uninstall = @{ Code = "$($State.OtherMsiReg.ProductCode)"; Why = '別の置き場所の MSI の登録を外す' }
        } elseif ($State.MsiReg -and -not (Test-PjpdMsiUpgradable -Registered "$(Get-PjpdField $State.MsiReg 'Version')" -Target $Target)) {
            $regVer = ConvertTo-PjpdShortVersion -Version "$(Get-PjpdField $State.MsiReg 'Version')"
            $why = if ($regVer -ceq $Target) { '同じ版の MSI は入れ直せない (元の MSI を探す) ので、先に外す' } else { "登録の版 ($regVer) から上げられないので、先に外す" }
            $uninstall = @{ Code = "$($State.MsiReg.ProductCode)"; Why = $why }
        }
        if ($uninstall) {
            if (-not (Remove-PjpdMsiProduct -ProductCode $uninstall.Code -Why $uninstall.Why -LogPath $uninstallLog)) {
                $tx.KeepLogs += $uninstallLog
                . $undo
                return $false
            }
            $tx.KeptCode = ''
        }
        $msiArgs = Get-PjpdMsiArguments -MsiPath $download -InstallDir $InstallDir -JsonDispatcher $JsonDispatcher -LogPath $log
        Write-Host "MSI を入れる: msiexec $($msiArgs -join ' ')"
        $mr = Invoke-PjpdMsiExec -Arguments $msiArgs
        if ($mr.Code -notin 0, 3010) {
            if ($null -eq $mr.Code) {
                Write-Host "msiexec を起こせなかった: $($mr.Failure)"
            } else {
                Write-Host "MSI の導入が失敗した (終了コード $($mr.Code))"
            }
            if (Test-Path -LiteralPath $log -PathType Leaf) {
                $tx.KeepLogs += $log
                Write-Host "  ログ: $log"
            }
            Write-Host '  Smart App Control に未署名の MSI が止められた場合は、zip フォールバックで導入できる:'
            Write-Host '    PowerShell: Install-Pjpd -Method zip'
            Write-Host '    ホスト設定: [pjpd] に installMethod = "zip" を書いて dotfiles apply --steps pjpd'
            . $undo
            return $false
        }
        $tree = Get-PjpdTreeHash -Dir $InstallDir
        if (-not (Test-PjpdHashMatch -Expected $ExpectedTree -Actual $tree)) {
            Write-Host 'MSI で入れた中身が固定した値 (Tree) と合わない'
            Write-Host "  固定した値 : $ExpectedTree"
            Write-Host "  入った物   : $(if ($tree) { $tree } else { '(置き場所が無いか、読めない)' })"
            if (Test-Path -LiteralPath $log -PathType Leaf) {
                $tx.KeepLogs += $log
                Write-Host "  ログ: $log"
            }
            . $undo
            return $false
        }
        Write-Host "入れた (MSI): $InstallDir"
        return $true
    } finally {
        Remove-Item -LiteralPath $download -Force -ErrorAction SilentlyContinue
        foreach ($l in @($log, $uninstallLog, $undoLog)) {
            if ($tx.KeepLogs -notcontains $l) { Remove-Item -LiteralPath $l -Force -ErrorAction SilentlyContinue }
        }
        if (-not $tx.KeepOld) { Remove-Item -LiteralPath $old -Recurse -Force -ErrorAction SilentlyContinue }
        Close-PjpdWorkArea -Area $area
    }
}

# 固定した版の zip を落として確かめ、展開した中身 (pjpd-windows-x86_64) で置き場所を入れ替える。置けたら $true。
# UninstallProductCode が渡された場合 (MSI から zip へ切り替える場合) は、展開中身を検証した後に既存 MSI を外してから置き場所を入れ替える
function Save-PjpdZip {
    param(
        [string]$Url,
        [string]$ExpectedZip,
        [string]$ExpectedTree,
        [string]$InstallDir,
        [string]$UninstallProductCode = ''
    )
    $area = Initialize-PjpdWorkArea -InstallDir $InstallDir
    $parent = $area.Parent
    $leaf = $area.Leaf
    $download = Join-Path $parent "$leaf.download-$PID.zip"
    $staging = Join-Path $parent "$leaf.new-$PID"
    $old = Join-Path $parent "$leaf.old-$PID"
    $uninstallLog = Join-Path $parent "$leaf.msi-$PID-uninstall.log"
    $keepOld = $false
    $keepLog = $false
    try {
        Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "落とす: $Url"
        try {
            Invoke-PjpdDownload -Url $Url -OutFile $download
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと、上の URL (Release の版と zip の名前) を確かめて打ち直す'
            return $false
        }
        $actual = Get-PjpdFileHash -Path $download
        if (-not $actual) {
            Write-Host '落とした物を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-PjpdHashMatch -Expected $ExpectedZip -Actual $actual)) {
            Write-Host 'zip の SHA-256 が固定した値と合わないので置かない (何も変えていない)'
            Write-Host "  固定した値 : $ExpectedZip"
            Write-Host "  落とした物 : $actual"
            Write-Host 'Release の zip が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        try {
            Expand-PjpdZip -ZipPath $download -Destination $staging
        } catch {
            Write-Host "展開できなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。打ち直す'
            return $false
        }
        # zip の中は pjpd-windows-x86_64 の 1 フォルダー (pjpd の Release の .github/scripts/windows-dist.ps1)
        $content = Join-Path $staging 'pjpd-windows-x86_64'
        $tree = Get-PjpdTreeHash -Dir $content
        if (-not (Test-PjpdHashMatch -Expected $ExpectedTree -Actual $tree)) {
            Write-Host '展開した中身が固定した値 (Tree) と合わないので置かない (何も変えていない)'
            Write-Host "  固定した値 : $ExpectedTree"
            Write-Host "  展開した物 : $(if ($tree) { $tree } else { '(pjpd-windows-x86_64 のフォルダーが無いか、読めない)' })"
            Write-Host 'zip の中の並びが変わったか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        if ($UninstallProductCode) {
            if (-not (Remove-PjpdMsiProduct -ProductCode $UninstallProductCode -Why 'MSI から zip へ切り替えるため、既存の MSI を外す' -LogPath $uninstallLog)) {
                $keepLog = $true
                Write-Host '置き場所は何も変えていない'
                return $false
            }
        }
        $hadOld = $false
        if (Test-Path -LiteralPath $InstallDir -PathType Container) {
            try {
                Move-PjpdDirectory -Source $InstallDir -Destination $old
                $hadOld = $true
                try { (Get-Item -LiteralPath $old -Force).LastWriteTime = Get-Date } catch { }
            } catch {
                Write-Host "前の中身をよけられなかった: $($_.Exception.Message)"
                Write-Host 'pJPD (pjpd-app.exe / pjpd-open.exe) が動いていれば、窓を閉じてから打ち直す (何も変えていない)'
                return $false
            }
        }
        try {
            Move-PjpdDirectory -Source $content -Destination $InstallDir
        } catch {
            Write-Host "置き場所へ移せなかった: $($_.Exception.Message)"
            if ($hadOld) {
                try {
                    Move-PjpdDirectory -Source $old -Destination $InstallDir
                    Write-Host '前の中身に戻した'
                } catch {
                    $keepOld = $true
                    Write-Host "前の中身を戻せなかった: $($_.Exception.Message)"
                    Write-Host "前の中身は $old に残してある。Install-Pjpd -Method zip を打ち直せば入る"
                }
            }
            return $false
        }
        Write-Host "置いた (zip): $InstallDir"
        return $true
    } finally {
        Remove-Item -LiteralPath $download -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
        if (-not $keepLog) { Remove-Item -LiteralPath $uninstallLog -Force -ErrorAction SilentlyContinue }
        if (-not $keepOld) { Remove-Item -LiteralPath $old -Recurse -Force -ErrorAction SilentlyContinue }
        Close-PjpdWorkArea -Area $area
    }
}

function Invoke-InstallPjpd {
    param(
        [string]$Version,
        [switch]$Check,
        [switch]$IfMissing,
        [string]$InstallDir,
        [ValidateSet('msi', 'zip')]
        [string]$Method = 'msi',
        [bool]$JsonDispatcher = $true,
        [string]$ShortcutDir = ''
    )
    if (-not $Version) { $Version = Get-PjpdDefaultVersion }
    $releases = Get-PjpdReleases
    if (-not $releases.Contains($Version)) {
        Write-Host "版 $Version の SHA-256 が Install-Pjpd.ps1 の表 (Get-PjpdReleases) に無い。表にある版: $(@($releases.Keys) -join ', ')"
        return 2
    }
    $rel = $releases[$Version]
    if (($Method -eq 'msi') -and -not ($rel['Msi'] -and $rel['Tree'])) {
        Write-Host "版 $Version には MSI の値 (Msi・Tree) が無い。zip で入れるには -Method zip を渡す"
        return 2
    }
    if (($Method -eq 'zip') -and -not ($rel['Zip'] -and $rel['Tree'])) {
        Write-Host "版 $Version には zip の値 (Zip・Tree) が無い"
        return 2
    }
    if (-not $InstallDir) {
        $defaultDir = Get-PjpdDefaultInstallDir
        if (-not $defaultDir) { throw '環境変数 LOCALAPPDATA が無い (-InstallDir で置き場所を渡す)' }
        $InstallDir = $defaultDir
    }
    # 相対パスで渡されても、今の場所 (PowerShell の location) から解いた絶対パスにする
    $InstallDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir).TrimEnd('\', '/')
    $isDefaultDir = Test-PjpdDefaultInstallDir -InstallDir $InstallDir

    # zip 方式のスタートメニューショートカットは、-ShortcutDir が明示されたか、既定の置き場所 (かつ APPDATA がある) のときだけ扱う
    $shortcutInScope = $false
    $shortcutPath = ''
    if ($Method -eq 'zip') {
        if ($ShortcutDir) {
            $resolvedShortcutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ShortcutDir).TrimEnd('\', '/')
            $shortcutPath = Join-Path $resolvedShortcutDir 'pJPD.lnk'
            $shortcutInScope = $true
        } elseif ($isDefaultDir -and $env:APPDATA) {
            $resolvedShortcutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath((Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs')).TrimEnd('\', '/')
            $shortcutPath = Join-Path $resolvedShortcutDir 'pJPD.lnk'
            $shortcutInScope = $true
        }
    }
    # zip 方式の拡張子関連付け (pjpd.exe register) は、既定の置き場所かつ Windows のときだけ扱う (一時ディレクトリでの試用で HKCU を汚さない)
    $registrationInScope = [bool](($Method -eq 'zip') -and $isDefaultDir -and (Test-PjpdWindows))

    $fixCommand = Get-PjpdFixCommand -Method $Method -JsonDispatcher $JsonDispatcher
    $state = Get-PjpdState -InstallDir $InstallDir -Target $Version -Releases $releases -Method $Method -JsonDispatcher $JsonDispatcher -ShortcutPath $shortcutPath -ShortcutInScope $shortcutInScope -RegistrationInScope $registrationInScope
    Write-PjpdRows -Rows (Format-PjpdState -State $state -Target $Version -InstallDir $InstallDir)
    $code = Get-PjpdExitCode -State $state

    # -Check は何も変えない。-IfMissing は入っていないときだけ入れ、入っていれば -Check と同じ
    if ($Check -or ($IfMissing -and ($state.Plan -ne 'install'))) {
        switch ($code) {
            0 { Write-Host '揃っている' }
            3 { Write-Host "⚠️ pJPD が入っていない → $fixCommand で入れる ⚠️" -ForegroundColor Yellow }
            default {
                if ($state.Plan -eq 'migrate') {
                    Write-Host "⚠️ MSI の登録の無い中身を MSI に移す → $fixCommand で揃える ⚠️" -ForegroundColor Yellow
                } else {
                    Write-Host "⚠️ 固定した版と揃っていない → $fixCommand で揃える ⚠️" -ForegroundColor Yellow
                }
            }
        }
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        return 0
    }

    if ($state.Plan -in 'change', 'migrate') {
        $busy = @(Get-PjpdBusyProcess -InstallDir $InstallDir)
        if ($busy.Count -gt 0) {
            Write-Host 'pjpd-app.exe / pjpd-open.exe が動いていて置き場所を入れ替えられない。pJPD の窓を閉じてから打ち直す (このスクリプトは止めない):'
            foreach ($p in $busy) {
                Write-Host "  $($p.Id)  $($p.Path)"
            }
            return 1
        }
    }

    if ($state.Plan -ne 'none') {
        if ($Method -eq 'msi') {
            $saved = Save-PjpdMsi -Url (Get-PjpdDownloadUrl -Version $Version -Method 'msi') -ExpectedMsi $rel['Msi'] -ExpectedTree $rel['Tree'] -InstallDir $InstallDir -JsonDispatcher $JsonDispatcher -State $state -Target $Version
        } else {
            $reg = if ($state.MsiReg) { $state.MsiReg } else { $state.OtherMsiReg }
            $uninstallCode = if ($reg) { "$($reg.ProductCode)" } else { '' }
            $saved = Save-PjpdZip -Url (Get-PjpdDownloadUrl -Version $Version -Method 'zip') -ExpectedZip $rel['Zip'] -ExpectedTree $rel['Tree'] -InstallDir $InstallDir -UninstallProductCode $uninstallCode
        }
        if (-not $saved) { return 1 }
    }

    # zip 方式: スタートメニューショートカット作成と、既定の置き場所のときだけ pjpd.exe register
    if ($Method -eq 'zip') {
        if ($shortcutInScope -and (($state.Plan -ne 'none') -or ($state.ShortcutKind -ne 'ok'))) {
            $appExe = Join-Path $InstallDir 'pjpd-app.exe'
            try {
                New-PjpdShortcut -Path $shortcutPath -Target $appExe
                Write-Host "ショートカットを置いた: $shortcutPath"
            } catch {
                Write-Host "ショートカットを置けなかった: $($_.Exception.Message)"
                return 1
            }
        }
        if ($registrationInScope -and (($state.Plan -ne 'none') -or (-not $state.RegistrationMatch))) {
            $cliExe = Join-Path $InstallDir 'pjpd.exe'
            $regArgs = Get-PjpdRegisterArguments -JsonDispatcher $JsonDispatcher
            Write-Host "拡張子関連付けを登録する: pjpd.exe $($regArgs -join ' ')"
            $rr = Invoke-PjpdCli -Exe $cliExe -Arguments $regArgs
            foreach ($l in @($rr.Lines)) { Write-Host "  $l" }
            if ($rr.Code -ne 0) {
                if ($null -eq $rr.Code) {
                    Write-Host "pjpd.exe を起こせなかった: $($rr.Failure)"
                } else {
                    Write-Host "pjpd.exe register が失敗した (終了コード $($rr.Code))"
                }
                return 1
            }
        }
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $after = Get-PjpdState -InstallDir $InstallDir -Target $Version -Releases $releases -Method $Method -JsonDispatcher $JsonDispatcher -ShortcutPath $shortcutPath -ShortcutInScope $shortcutInScope -RegistrationInScope $registrationInScope
    Write-PjpdRows -Rows (Format-PjpdState -State $after -Target $Version -InstallDir $InstallDir)
    if ((Get-PjpdExitCode -State $after) -eq 0) {
        Write-Host '揃った'
        return 0
    }
    Write-Host '揃わなかった (上の表を見る)'
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで届かず、
# -Command から呼んだとき外側の exit $LASTEXITCODE が中の外部コマンドの 0 を返して成功に見える
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallPjpd -Version $Version -Check:$Check -IfMissing:$IfMissing -InstallDir $InstallDir -Method $Method -JsonDispatcher $JsonDispatcher -ShortcutDir $ShortcutDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
