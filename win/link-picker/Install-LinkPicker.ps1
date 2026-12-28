<#
.SYNOPSIS
Windows の link-picker (pollenjp/link-picker の GitHub の Release の link-picker-windows-x64.msi / link-picker-windows-x64.zip) を、決めた版に揃える。

.DESCRIPTION
dotfiles の win/link-picker/Install-LinkPicker.ps1 を %USERPROFILE%\.config\powershell\ へ配る。PowerShell では Install-LinkPicker
(dotfiles.ps1 の関数) と打つ (win/README.md の「link-picker」)。

link-picker (自作の OSS) は、リンクを押すたびに、開くブラウザの profile と仮想デスクトップを選ぶ窓を出す。Windows の既定のブラウザにして使う。

既定の入れ方 (-Method msi) は、固定した版の per-user の MSI (管理者の権限も UAC も要らない) を GitHub の Release から落とし、SHA-256 が
表 (Get-LinkPickerReleases) の Msi と合うときだけ msiexec /i … /qn /norestart で入れる (部品は MSI の既定と同じ Core・Registration・
StartMenuShortcut。-DesktopShortcut・-UserPath で DesktopShortcut・UserPath を足す)。入った link-picker.exe の SHA-256 が表の Exe と合うことを
確かめる。置き場所に中身があれば (link-picker.exe install で置いた exe も、前の MSI の中身も) 隣へよけてから入れ、落ちたら入れかけた MSI の
登録を外し、よけた中身を戻す。登録済みの MSI が新しい MSI の MajorUpgrade で上がれる (登録の版が古い、または同じ版で ProductCode の違う別の
build) ときは、/x せずに /i 1 回で上げる (前の登録とブラウザの登録を外して入れ直すのが 1 つの入れ方の中で済み、落ちれば Windows Installer が
前の登録に戻す。link-picker の MSI は同じ版の別の build も上げる)。上がれないとき (同じ ProductCode・新しい版・読めない版) は、先に msiexec /x で
外してから入れる (同じ build の /i は入れ直し (再構成) になり、入れたときの MSI を探して 1603 で落ちうる。新しい版が入っていれば MajorUpgrade
が下げるのを断る)。

-Method zip は、Windows Installer を使えない PC (管理の決まりで MSI を止めているなど) 向けの逃げ道。固定した版の zip を落とし、SHA-256 が表の
Zip と合うときだけ隣に展開し、中の link-picker.exe が表の Exe と合えば、その exe の install を打つ (自分を <置き場所> に写し、今のユーザーの
ブラウザとして HKCU に登録し、スタートメニューにショートカットを置き、既定のアプリの設定を開く)。install は置き場所を LOCALAPPDATA から決める
ので、置き場所は <フォルダー>\Programs\link-picker の形に限り、install に LOCALAPPDATA として <フォルダー> を渡す。MSI が入っていれば、確かめた後に
先に外す (MSI で入れているとき install は断る)。Smart App Control は未署名の MSI も exe も止めるので、SAC に止められる PC ではどちらの入れ方でも
使えない。

入っている版は、置き場所の link-picker.exe の SHA-256 を表の Exe と突き合わせて決める (MSI と zip は同じ exe を置く。MSI は README とライセンスも
置き、install は exe だけを置くので、中身全体の値では 2 つの入れ方を比べられない)。入っている exe と登録の版が固定した版で、部品も揃っていれば、
何も打たない (ProductCode は問わない。同じ中身の別の build は入れ直さない)。MSI の登録は Windows Installer の API (UpgradeCode から。COM を使え
なければ Uninstall の情報) から、置き場所と部品の印は MSI が書く HKCU\Software\pollenjp\link-picker から読む。動いている link-picker.exe (選ぶ窓・
設定の窓) があると置き場所を入れ替えられないので、入れ替えが要るときに動いていれば、何も変えずに止まって知らせる (人が開いている窓なので止め
ない)。設定と控え (%APPDATA%\link-picker) には触らない。

既定のブラウザは変えない (Windows はアプリに既定のブラウザを替えさせない。選ぶのは人)。入っている exe が固定した版なら、その exe の
--settings check registered=on default-browser=on --json で、この置き場所の exe でブラウザとして登録してあるかと、既定のブラウザ (http・https)
が Link Picker かを確かめ、違えば状態の表と締めの行 (⚠️) に出して終了コード 1 にする (版と部品は揃っているので入れ直さない。runner の手順
link-picker は、締めの行が人の切り替える設定だけなら揃っている扱いにして ⚠ の行を足す)。確かめられなければ (exe が起きないなど) ※ の行で
知らせる (終了コードは変えない)。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Version
固定する版。表 (Get-LinkPickerReleases) にある版。版を上げるときは、表に行を足してここの既定値を変える (win/README.md の
「link-picker の新しい版を出したとき」)。

.PARAMETER Check
今の状態と固定した版・入れ方・部品との差と、登録と既定のブラウザを出すだけで、何も変えない (ネットワークも使わない)。揃っていれば終了コード 0、
差や移しが要るか、登録か既定のブラウザが違えば 1、入っていなければ 3。

.PARAMETER InstallDir
入れるディレクトリ。既定は %LOCALAPPDATA%\Programs\link-picker (link-picker の MSI と install の既定の置き場所)。落としたファイルと途中の物は、
その隣 (同じ親ディレクトリ) に置く。既定の置き場所に入っている PC で、ほかの場所へ向けて -Check を付けずに流すと、登録は同じ UpgradeCode のもの
を読むので、既定の置き場所の MSI を「別の置き場所の MSI」として、ほかの場所へ移して入れる (ブラウザの登録も移る)。ほかの場所へ向けて入れて
試すのは、link-picker の入っていない PC でする。

.PARAMETER Method
入れ方。msi (既定。per-user の MSI) か zip (Windows Installer を使えない PC 向けの、zip の link-picker.exe install)。Windows の runner は
ホストの値の [linkPicker] installMethod から渡す (既定の msi のときは渡さない)。

.PARAMETER DesktopShortcut
MSI で DesktopShortcut (デスクトップの Link Picker のショートカット) も入れる。Windows の runner はホストの値の [linkPicker] desktopShortcut = true
のときに渡す。-Method msi のときだけ。

.PARAMETER UserPath
MSI で UserPath (置き場所をユーザーの PATH の末尾に足す) も入れる。Windows の runner はホストの値の [linkPicker] userPath = true のときに渡す。
-Method msi のときだけ。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [string]$InstallDir = '',
    [ValidateSet('msi', 'zip')]
    [string]$Method = 'msi',
    [switch]$DesktopShortcut,
    [switch]$UserPath
)

$script:LinkPickerScriptRoot = $PSScriptRoot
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
# 副作用の無い関数 (Install-LinkPicker.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

function Get-LinkPickerDefaultVersion {
    Get-WinPinVersion -Name 'link-picker' -ScriptRoot $script:LinkPickerScriptRoot
}

# 版ごとの値 (win/pins.json の tools.link-picker.releases から読む)。
function Get-LinkPickerReleases {
    $raw = Get-WinPinReleases -Name 'link-picker' -ScriptRoot $script:LinkPickerScriptRoot
    $out = [ordered]@{}
    foreach ($ver in $raw.Keys) {
        $src = $raw[$ver]
        $entry = @{}
        if ($src.Contains('msi') -and $src['msi']) { $entry['Msi'] = [string]$src['msi'] }
        if ($src.Contains('zip') -and $src['zip']) { $entry['Zip'] = [string]$src['zip'] }
        if ($src.Contains('exe') -and $src['exe']) { $entry['Exe'] = [string]$src['exe'] }
        if ($src.Contains('product_code') -and $src['product_code']) { $entry['ProductCode'] = [string]$src['product_code'] }
        $out[$ver] = $entry
    }
    $out
}

# 版の Release の MSI か zip の URL
function Get-LinkPickerDownloadUrl {
    param([string]$Version, [string]$Method = 'msi')
    $ext = if ($Method -eq 'zip') { 'zip' } else { 'msi' }
    "https://github.com/pollenjp/link-picker/releases/download/v$Version/link-picker-windows-x64.$ext"
}

# link-picker の MSI の UpgradeCode (link-picker の installer/windows/link-picker.wxs。版を上げても変わらない。ProductCode は build ごとに変わる)
function Get-LinkPickerUpgradeCode { '{DFF64A84-6A35-4FC2-9346-A654E5EF2BAC}' }

# exe の値から表の版を引く。無ければ $null (-eq は大文字小文字を区別しない)
function Find-LinkPickerVersion {
    param($Releases, [string]$Exe)
    if (-not $Exe) { return $null }
    foreach ($key in $Releases.Keys) {
        if ($Releases[$key].Exe -eq $Exe) { return $key }
    }
    $null
}

# SHA-256 が固定した値と同じか。どちらかが空なら同じと見ない
function Test-LinkPickerHashMatch {
    param([string]$Expected, [string]$Actual)
    [bool]($Expected -and $Actual -and ($Expected -eq $Actual))
}

# 4 要素の版 (Windows Installer の VersionString。例: 0.1.0.0) を 3 要素 (0.1.0) に揃える。3 要素以下や版でない文字列はそのまま返す
function ConvertTo-LinkPickerShortVersion {
    param([string]$Version)
    if (-not $Version) { return '' }
    if ($Version -match '^(\d+\.\d+\.\d+)\.0$') { return $Matches[1] }
    $Version
}

# StrictMode でも、無い欄を読むと $null を返す
function Get-LinkPickerField {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    $p = $Object.PSObject.Properties[$Name]
    if ($p) { return $p.Value }
    $null
}

# MSI の登録の置き場所が、目当ての置き場所と同じか (末尾の区切りと大文字小文字を問わない)。登録の置き場所が空なら同じと見ない
function Test-LinkPickerMsiPathMatch {
    param([string]$RegisteredDir, [string]$InstallDir)
    if ((-not $RegisteredDir) -or (-not $InstallDir)) { return $false }
    [string]::Equals($RegisteredDir.TrimEnd('\', '/'), $InstallDir.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)
}

# msiexec に ADDLOCAL で渡す部品 (link-picker の installer/windows/link-picker.wxs の Feature の Id)。MSI の既定と同じ 3 つに、選んだ任意の
# 部品を足す。ADDLOCAL は書いた部品だけを入れる (上げるときも、前に選んだ部品を引き継がない) ので、いつも全部を書く
function Get-LinkPickerMsiFeatures {
    param([bool]$DesktopShortcut = $false, [bool]$UserPath = $false)
    $features = @('Core', 'Registration', 'StartMenuShortcut')
    if ($DesktopShortcut) { $features += 'DesktopShortcut' }
    if ($UserPath) { $features += 'UserPath' }
    $features
}

# 登録の部品の印が、望む部品 (Registration と StartMenuShortcut は入る。DesktopShortcut・UserPath は選んだとおり) と同じか
function Test-LinkPickerMsiFeaturesMatch {
    param($MsiReg, [bool]$DesktopShortcut = $false, [bool]$UserPath = $false)
    if (-not $MsiReg) { return $false }
    [bool](
        [bool](Get-LinkPickerField $MsiReg 'Registration') -and
        [bool](Get-LinkPickerField $MsiReg 'StartMenuShortcut') -and
        ([bool](Get-LinkPickerField $MsiReg 'DesktopShortcut') -eq $DesktopShortcut) -and
        ([bool](Get-LinkPickerField $MsiReg 'UserPath') -eq $UserPath)
    )
}

# msiexec.exe に渡す、窓を出さずに入れる引数 (Start-Process -ArgumentList は要素を空白でつなぐだけなので、空白を含みうるパスは二重引用符で
# 囲む)。/norestart: 黙って入れるとき、使っているファイルがあると PC を再起動しうる
function Get-LinkPickerMsiArguments {
    param(
        [string]$MsiPath,
        [string]$InstallDir,
        [bool]$DesktopShortcut = $false,
        [bool]$UserPath = $false,
        [string]$LogPath = ''
    )
    $dir = $InstallDir.TrimEnd('\', '/')
    $list = @(
        '/i',
        "`"$MsiPath`"",
        '/qn',
        '/norestart',
        "INSTALLFOLDER=`"$dir`"",
        "ADDLOCAL=$((Get-LinkPickerMsiFeatures -DesktopShortcut $DesktopShortcut -UserPath $UserPath) -join ',')"
    )
    if ($LogPath) {
        $list += '/l*v'
        $list += "`"$LogPath`""
    }
    $list
}

# 置き場所の exe があるか・入っている版・固定した版・入れ方・この置き場所の MSI の登録・別の置き場所の登録・望む部品から、することを決める
#   install  入っていない (終了コード 3)
#   migrate  msi で、置き場所に exe があるが MSI の登録が無い (zip の install で置いたものなど。よけてから MSI で入れる。終了コード 1)
#   change   版が違う・exe が表のどの版とも合わない・登録の版が違う・部品が違う・登録だけが残っている・別の置き場所の登録がある・zip を選んだのに
#            MSI の登録がある (終了コード 1)
#   none     揃っている (終了コード 0)。登録の ProductCode は問わない (同じ中身の別の build は入れ直さない)
function Get-LinkPickerPlan {
    param(
        [bool]$Exists,
        [string]$Installed,
        [string]$Target,
        [string]$Method = 'msi',
        $MsiReg = $null,
        $OtherMsiReg = $null,
        [bool]$DesktopShortcut = $false,
        [bool]$UserPath = $false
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
    if ((ConvertTo-LinkPickerShortVersion -Version "$(Get-LinkPickerField $MsiReg 'Version')") -cne $Target) { return 'change' }
    if (-not (Test-LinkPickerMsiFeaturesMatch -MsiReg $MsiReg -DesktopShortcut $DesktopShortcut -UserPath $UserPath)) { return 'change' }
    'none'
}

# 入れ替えの向き。版は X.Y.Z なので [version] で比べる (0.10.0 は 0.9.0 より新しい)
function Get-LinkPickerDirection {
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

# 登録してある版と ProductCode から、新しい MSI の /i が MajorUpgrade で上がれるか。登録の版が固定した版より古いときと、同じ版で ProductCode が
# 違う (別の build。link-picker の MSI は AllowSameVersionUpgrades) ときだけ。同じ ProductCode の /i は入れ直し (再構成) になり、入れたときの
# MSI を探して落ちうる。新しい版は MajorUpgrade が下げるのを断る (1603)。読めない版・ProductCode の分からない同じ版も上がれないとみなす (どれも
# 先に /x で外す)
function Test-LinkPickerMsiUpgradable {
    param([string]$Registered, [string]$RegisteredCode, [string]$Target, [string]$TargetCode)
    $r = $null
    $t = $null
    if (-not [version]::TryParse((ConvertTo-LinkPickerShortVersion -Version $Registered), [ref]$r)) { return $false }
    if (-not [version]::TryParse($Target, [ref]$t)) { return $false }
    if ($r -lt $t) { return $true }
    if ($r -gt $t) { return $false }
    [bool]($RegisteredCode -and $TargetCode -and -not [string]::Equals($RegisteredCode, $TargetCode, [StringComparison]::OrdinalIgnoreCase))
}

# 動いている link-picker.exe が、置き場所を入れ替える邪魔になるか。
# パスが読めない (管理者として動いているなど) ときは、置き場所のものかもしれないので邪魔と見る
function Test-LinkPickerBusyPath {
    param([string]$Path, [string]$InstallDir)
    if (-not $Path) { return $true }
    $Path.StartsWith($InstallDir.TrimEnd('\', '/') + '\', [StringComparison]::OrdinalIgnoreCase)
}

# 終了コード。入っていなければ 3、版・入れ方・部品が揃い、登録と既定のブラウザも違わなければ 0 (確かめられないだけなら 0)、ほかは 1
function Get-LinkPickerExitCode {
    param($State, $Shell = $null)
    if ($State.Plan -eq 'install') { return 3 }
    if ($State.Plan -ne 'none') { return 1 }
    if ($Shell -and ($Shell.Status -eq 'different')) { return 1 }
    0
}

# 前の実行が残した途中の物か (置き場所の隣の <置き場所の名前>.download-*・.new-*・.old-*・.msi-*)
function Test-LinkPickerLeftoverName {
    param([string]$Name, [string]$Leaf)
    foreach ($kind in 'download', 'new', 'old', 'msi') {
        if ($Name.StartsWith("$Leaf.$kind-", [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    $false
}

# zip の入れ方の置き場所か (<フォルダー>\Programs\link-picker の形。link-picker.exe install は置き場所を LOCALAPPDATA\Programs\link-picker に
# 決めるので、<フォルダー> を LOCALAPPDATA として渡す)
function Test-LinkPickerZipInstallDir {
    param([string]$InstallDir)
    $dir = $InstallDir.TrimEnd('\', '/')
    $parent = Split-Path -Parent $dir
    if (-not $parent) { return $false }
    [bool](((Split-Path -Leaf $dir) -eq 'link-picker') -and ((Split-Path -Leaf $parent) -eq 'Programs') -and (Split-Path -Parent $parent))
}

# Uninstall の情報 (キーの名前と値) が link-picker の MSI のものなら、ProductCode と版を返す (違えば $null)。
# ProductCode は、キーの名前が {GUID} ならそれ、ほか (UserData の InstallProperties のキーは詰めた GUID) は UninstallString
# (MsiExec.exe /X{GUID} か /I{GUID}) から取る
function ConvertFrom-LinkPickerUninstallEntry {
    param([string]$KeyName, $Props)
    if (-not $Props) { return $null }
    if ((Get-LinkPickerField $Props 'WindowsInstaller') -ne 1) { return $null }
    if ("$(Get-LinkPickerField $Props 'Publisher')" -cne 'pollenjp') { return $null }
    if ("$(Get-LinkPickerField $Props 'DisplayName')" -cne 'Link Picker') { return $null }
    $guid = '\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}'
    $code = ''
    if ($KeyName -match "^$guid$") {
        $code = $KeyName
    } elseif ("$(Get-LinkPickerField $Props 'UninstallString')" -match $guid) {
        $code = $Matches[0]
    }
    if (-not $code) { return $null }
    [pscustomobject]@{ ProductCode = $code.ToUpperInvariant(); Version = "$(Get-LinkPickerField $Props 'DisplayVersion')" }
}

# 製品 (ProductCode と版) と HKCU\Software\pollenjp\link-picker の値 (MSI が部品ごとに置く印) から、MSI の登録の形にする
function ConvertTo-LinkPickerMsiRegistration {
    param($Product, $App)
    if (-not $Product) { return $null }
    $rawDir = "$(Get-LinkPickerField $App 'InstallDir')"
    $installDir = if ($rawDir) { $rawDir.TrimEnd('\', '/') } else { $null }
    [pscustomobject]@{
        ProductCode       = "$($Product.ProductCode)"
        Version           = "$($Product.Version)"
        InstallDir        = $installDir
        Registration      = ((Get-LinkPickerField $App 'Registration') -eq 1)
        StartMenuShortcut = ((Get-LinkPickerField $App 'StartMenuShortcut') -eq 1)
        DesktopShortcut   = ((Get-LinkPickerField $App 'DesktopShortcut') -eq 1)
        UserPath          = ((Get-LinkPickerField $App 'UserPath') -eq 1)
    }
}

# link-picker.exe に渡す --settings の引数: この置き場所の exe でブラウザとして登録してあるかと、既定のブラウザ (http・https) が Link Picker かを
# 比べる (JSON。終了コードは 0 同じ・1 違う・2 読めない。link-picker の README の「コマンドで設定する」)
function Get-LinkPickerSettingsArguments { @('--settings', 'check', 'registered=on', 'default-browser=on', '--json') }

# link-picker.exe --settings の --json の出力の行から、settings の欄のある JSON の object (1 行)。無ければ $null
function ConvertFrom-LinkPickerSettingsJson {
    param([string[]]$Lines = @())
    foreach ($line in @($Lines)) {
        $t = "$line".Trim()
        if (-not $t.StartsWith('{')) { continue }
        $json = $null
        try { $json = ConvertFrom-Json -InputObject $t -ErrorAction Stop } catch { $json = $null }
        if ($json -and $json.PSObject.Properties['settings']) { return $json }
    }
    $null
}

# link-picker.exe --settings check registered=on default-browser=on --json の終了コード (Code) と出力の行 (Lines) から、登録と既定のブラウザを読む。
# Code が $null なら link-picker.exe を起こせなかった (Failure にわけ)。
#   Status           same (0 で JSON の same も true)・different (1 で false)・unknown (2・起こせない・JSON を読めない・食い違う)
#   Registered       この置き場所の exe でブラウザとして登録してあるか (unknown なら $null)。RegisteredState・RegisteredExe はその state と detail.exe
#   Default          既定のブラウザ (http・https) が Link Picker か (unknown なら $null)。DefaultHttp・DefaultHttps は今の既定 (detail)
#   Why              unknown のわけ (読めなかった設定の error も添える)
function ConvertFrom-LinkPickerShellCheck {
    param($Code, [string[]]$Lines = @(), [string]$Failure = '')
    $out = [pscustomobject]@{ Status = 'unknown'; Registered = $null; RegisteredState = ''; RegisteredExe = ''; Default = $null; DefaultHttp = ''; DefaultHttps = ''; Why = '' }
    if ($null -eq $Code) {
        $out.Why = "link-picker.exe を起こせなかった: $Failure"
        return $out
    }
    $json = ConvertFrom-LinkPickerSettingsJson -Lines $Lines
    if (-not $json) {
        $out.Why = "link-picker.exe --settings check が終了コード $Code で終わり、JSON を読めなかった"
        return $out
    }
    $items = @($json.settings)
    $reg = @($items | Where-Object { "$(Get-LinkPickerField $_ 'name')" -eq 'registered' }) | Select-Object -First 1
    $def = @($items | Where-Object { "$(Get-LinkPickerField $_ 'name')" -eq 'default-browser' }) | Select-Object -First 1
    if ((-not $reg) -or (-not $def)) {
        $out.Why = 'link-picker.exe --settings check の JSON に registered か default-browser が無い'
        return $out
    }
    $registered = ("$(Get-LinkPickerField $reg 'value')" -eq 'on')
    $default = ("$(Get-LinkPickerField $def 'value')" -eq 'on')
    $same = [bool](Get-LinkPickerField $json 'same')
    if ((($Code -eq 0) -and $same -and $registered -and $default) -or (($Code -eq 1) -and (-not $same) -and -not ($registered -and $default))) {
        $out.Status = if ($Code -eq 0) { 'same' } else { 'different' }
        $out.Registered = $registered
        $out.RegisteredState = "$(Get-LinkPickerField $reg 'state')"
        $out.RegisteredExe = "$(Get-LinkPickerField (Get-LinkPickerField $reg 'detail') 'exe')"
        $out.Default = $default
        $out.DefaultHttp = "$(Get-LinkPickerField (Get-LinkPickerField $def 'detail') 'http')"
        $out.DefaultHttps = "$(Get-LinkPickerField (Get-LinkPickerField $def 'detail') 'https')"
        return $out
    }
    $why = "link-picker.exe --settings check が終了コード $Code で終わった"
    $bad = @($items | Where-Object { "$(Get-LinkPickerField $_ 'state')" -eq 'unreadable' } | ForEach-Object { "$(Get-LinkPickerField $_ 'name'): $(Get-LinkPickerField (Get-LinkPickerField $_ 'detail') 'error')" })
    if ($bad.Count -gt 0) { $why += " (読めない: $($bad -join '・'))" }
    $out.Why = $why
    $out
}

# 部品の字 (状態の表の導入方式に出す)
function Get-LinkPickerPartsText {
    param([bool]$Registration, [bool]$StartMenuShortcut, [bool]$DesktopShortcut, [bool]$UserPath)
    $parts = @()
    if ($Registration) { $parts += '登録' }
    if ($StartMenuShortcut) { $parts += 'スタートメニュー' }
    if ($DesktopShortcut) { $parts += 'デスクトップ' }
    if ($UserPath) { $parts += 'PATH' }
    if ($parts.Count -eq 0) { return '部品なし' }
    $parts -join '・'
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。直すことがある行だけ先頭に ⚠ を付け、ほかは 2 字下げる。
# ずれそのものではないこと (動いている link-picker.exe がある) は ※ で添える
function Format-LinkPickerState {
    param($State, [string]$Target, [string]$InstallDir)
    $method = if (Get-LinkPickerField $State 'Method') { "$($State.Method)" } else { 'msi' }
    $wantDesktop = [bool](Get-LinkPickerField $State 'DesktopShortcut')
    $wantPath = [bool](Get-LinkPickerField $State 'UserPath')
    $msiReg = Get-LinkPickerField $State 'MsiReg'
    $otherReg = Get-LinkPickerField $State 'OtherMsiReg'
    $anyReg = if ($msiReg) { $msiReg } else { $otherReg }
    $want = if ($method -eq 'zip') {
        'zip (link-picker.exe install)'
    } else {
        "msi ($(Get-LinkPickerPartsText -Registration $true -StartMenuShortcut $true -DesktopShortcut $wantDesktop -UserPath $wantPath))"
    }
    $featuresMatch = (-not $msiReg) -or (Test-LinkPickerMsiFeaturesMatch -MsiReg $msiReg -DesktopShortcut $wantDesktop -UserPath $wantPath)
    $methodWarn = $false
    $methodText = $want
    if ($State.Plan -eq 'migrate') {
        $methodWarn = $true
        $methodText = "MSI の登録が無い (zip などで置いた中身) → $want (よけてから入れる)"
    } elseif (($method -eq 'zip') -and $anyReg) {
        $methodWarn = $true
        $methodText = "msi → $want (MSI を外して切り替える)"
    } elseif (($method -eq 'msi') -and $msiReg -and (-not $featuresMatch)) {
        $methodWarn = $true
        $current = Get-LinkPickerPartsText -Registration ([bool]$msiReg.Registration) -StartMenuShortcut ([bool]$msiReg.StartMenuShortcut) -DesktopShortcut ([bool]$msiReg.DesktopShortcut) -UserPath ([bool]$msiReg.UserPath)
        $methodText = "msi ($current) → $want (部品を変える)"
    }

    $regVer = ConvertTo-LinkPickerShortVersion -Version "$(Get-LinkPickerField $msiReg 'Version')"
    $versionSame = ($State.Exists -and ($State.Installed -ceq $Target) -and ((-not $msiReg) -or ($regVer -ceq $Target)))
    $direction = switch ($State.Direction) {
        'up' { ' (上げる)' }
        'down' { ' (下げる)' }
        default { '' }
    }
    $sameText = if (($method -eq 'zip') -and $anyReg) { 'そのまま (zip に切り替える)' }
    elseif ($otherReg) { 'そのまま (この置き場所に入れ直す)' }
    elseif (-not $featuresMatch) { 'そのまま (部品を変える)' }
    else { 'そのまま (入れ直す)' }
    $planText = switch ($State.Plan) {
        'install' { '入れる' }
        'migrate' { if ($versionSame) { 'そのまま (MSI で入れ直す)' } else { "入れ替える$direction" } }
        'change' {
            if ($versionSame) { $sameText }
            elseif ((-not $State.Installed) -and $State.Exists -and $msiReg -and ($regVer -ceq $Target)) { '入れ替える (同じ版の別の build を、固定した build に)' }
            else { "入れ替える$direction" }
        }
        default { 'そのまま' }
    }
    $versionWarn = ($State.Plan -eq 'install') -or (($State.Plan -in 'change', 'migrate') -and (-not $versionSame))
    $installedText = if ($State.Plan -eq 'install') { '入っていない' }
    elseif (-not $State.Exists) { if ($msiReg) { "不明 (置き場所に link-picker.exe が無く、MSI の登録 ($regVer) だけがある)" } else { '入っていない' } }
    elseif ($State.Installed) { $State.Installed }
    elseif (-not $State.ExeHash) { '不明 (link-picker.exe を読めない)' }
    else { '不明 (link-picker.exe が表のどの版とも合わない)' }
    $rows = @(
        @{ Text = "link-picker (GitHub の Release、$InstallDir)"; Warn = $false; Indent = $false }
        @{ Text = "導入方式         : $methodText"; Warn = $methodWarn; Indent = $true }
        @{ Text = "入っている版     : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版       : $Target → $planText"; Warn = $versionWarn; Indent = $true }
    )
    if ($otherReg) {
        $otherDir = "$(Get-LinkPickerField $otherReg 'InstallDir')"
        if (-not $otherDir) { $otherDir = '(置き場所が分からない)' }
        $rows += @{ Text = "別の置き場所の MSI : $otherDir (この置き場所へ移す)"; Warn = $true; Indent = $true }
    }
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    if (($State.Plan -in 'change', 'migrate') -and ($State.BusyCount -gt 0)) {
        [pscustomobject]@{ Text = "※ link-picker.exe が $($State.BusyCount) 個動いている (選ぶ窓か設定の窓)。入れ替えるには、窓を閉じてから打ち直す (このスクリプトは止めない)"; Warn = $false }
    }
}

# 登録と既定のブラウザの行 (状態の表の続き)。確かめられなければ、わけの行と、runner が知らせの行にする ※ の行
function Format-LinkPickerShellState {
    param($Shell)
    if (-not $Shell) { return }
    if ($Shell.Status -eq 'unknown') {
        [pscustomobject]@{ Text = "  登録と既定のブラウザ : 確かめられない ($($Shell.Why))"; Warn = $false }
        [pscustomobject]@{ Text = '※ link-picker.exe で登録と既定のブラウザを確かめられない (exe が起きない・答えを読めない)。Smart App Control に止められていれば、この PC では link-picker を使えない'; Warn = $false }
        return
    }
    $regText = if ($Shell.Registered) {
        'この置き場所の link-picker.exe で登録してある'
    } else {
        switch ($Shell.RegisteredState) {
            'missing' { '無い' }
            'other-exe' { "ほかの link-picker.exe で登録してある ($($Shell.RegisteredExe))" }
            'partial' { '一部が欠けている' }
            default { "合わない ($($Shell.RegisteredState))" }
        }
    }
    $defText = if ($Shell.Default) {
        'Link Picker (http・https)'
    } else {
        $http = if ($Shell.DefaultHttp) { $Shell.DefaultHttp } else { 'なし' }
        $https = if ($Shell.DefaultHttps) { $Shell.DefaultHttps } else { 'なし' }
        "Link Picker でない (http: $http・https: $https)"
    }
    foreach ($row in @(
            @{ Text = "登録             : $regText"; Warn = (-not $Shell.Registered) }
            @{ Text = "既定のブラウザ   : $defText"; Warn = (-not $Shell.Default) }
        )) {
        $prefix = if ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
}

# 登録か既定のブラウザが違うときの締めの行 (⚠️ で始まる)。runner の手順 link-picker は、この行の印 (「…登録されていない」「…既定のブラウザでない」)
# を人の切り替える設定として読み、版と部品が揃っていれば入れ直さない
function Get-LinkPickerShellVerdicts {
    param($Shell)
    if ((-not $Shell) -or ($Shell.Status -ne 'different')) { return }
    if (-not $Shell.Registered) {
        '⚠️ link-picker がこの置き場所の exe でブラウザとして登録されていない → link-picker の設定の窓の「登録し直す」を押す ⚠️'
    }
    if (-not $Shell.Default) {
        '⚠️ Link Picker が既定のブラウザでない → 設定 → アプリ → 既定のアプリ で Link Picker を選ぶ ⚠️'
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (テストでは偽物に差し替えるか、一時ディレクトリで確かめる。本物で入れて試すのは Windows の CI
# (Test-InstallLinkPicker.ps1) か、link-picker の入っていない PC で。上の -InstallDir の説明のとおり、入っている PC でほかの場所へ向けると、
# 既定の置き場所の MSI を移す)
# ---------------------------------------------------------------------------

# ファイルの SHA-256 (小文字の 16 進)。読めなければ $null。
# Get-FileHash は使わない。Windows PowerShell 5.1 では script の関数で、PowerShell 7 から起こした 5.1 は
# PSModulePath を継いで 7 の Microsoft.PowerShell.Utility を読み、Get-FileHash が見つからなくなる
function Get-LinkPickerFileHash {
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
function Invoke-LinkPickerDownload {
    param([string]$Url, [string]$OutFile)
    # 進み具合の表示は Windows PowerShell 5.1 で落とすのを大きく遅くする
    $ProgressPreference = 'SilentlyContinue'
    # 5.1 (.NET Framework) は既定で TLS 1.2 を使わないことがあり、GitHub に断られる
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }
    Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing -TimeoutSec 120 -ErrorAction Stop
}

# zip を Destination に展開する。展開できなければ例外
function Expand-LinkPickerZip {
    param([string]$ZipPath, [string]$Destination)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($ZipPath, $Destination)
}

# ディレクトリの名前を変える (同じ親ディレクトリの中なので移すだけ)。中のファイルを開いているプロセスがあると例外
function Move-LinkPickerDirectory {
    param([string]$Source, [string]$Destination)
    [IO.Directory]::Move($Source, $Destination)
}

# 置き場所を入れ替える邪魔になる、動いている link-picker.exe (選ぶ窓・設定の窓)
function Get-LinkPickerBusyProcess {
    param([string]$InstallDir)
    @(Get-Process -Name 'link-picker' -ErrorAction SilentlyContinue | Where-Object {
            $path = $null
            try { $path = $_.Path } catch { $path = $null }
            Test-LinkPickerBusyPath -Path $path -InstallDir $InstallDir
        })
}

# link-picker.exe を打ち、終了コードと出力の行を返す。起こせなければ Code は $null で Failure にわけ (exe が無い・Smart App Control に止められた)。
# link-picker は GUI の exe なので、出力をパイプで受けて終わるのを待つ (受けないと PowerShell は待たない)。Environment の環境変数は打つ間だけ
# 替える (zip の install に LOCALAPPDATA を渡す)。打つ間だけ [Console]::OutputEncoding を UTF-8 にし、ErrorActionPreference を Continue にする
# (Windows PowerShell 5.1 は、2>&1 で受けた stderr の行を Stop のときに例外にする)
function Invoke-LinkPickerExe {
    param([string]$Exe, [string[]]$Arguments, [hashtable]$Environment = @{})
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
    $savedEnv = @{}
    try {
        foreach ($k in @($Environment.Keys)) {
            $savedEnv[$k] = [Environment]::GetEnvironmentVariable($k)
            [Environment]::SetEnvironmentVariable($k, [string]$Environment[$k])
        }
        $lines = @(& $Exe @Arguments 2>&1 | ForEach-Object { "$_" })
        [pscustomobject]@{ Code = $LASTEXITCODE; Lines = $lines; Failure = '' }
    } catch {
        [pscustomobject]@{ Code = $null; Lines = @(); Failure = $_.Exception.Message }
    } finally {
        foreach ($k in @($savedEnv.Keys)) { [Environment]::SetEnvironmentVariable($k, $savedEnv[$k]) }
        if ($savedEncoding) {
            try { [Console]::OutputEncoding = $savedEncoding } catch { $savedEncoding = $null }
        }
    }
}

# 置き場所の link-picker.exe で、登録と既定のブラウザを確かめる (ConvertFrom-LinkPickerShellCheck の形)
function Get-LinkPickerShell {
    param([string]$Exe)
    $r = Invoke-LinkPickerExe -Exe $Exe -Arguments (Get-LinkPickerSettingsArguments)
    ConvertFrom-LinkPickerShellCheck -Code $r.Code -Lines $r.Lines -Failure $r.Failure
}

# Windows か (Linux の pwsh のテストでは COM も HKCU も無い)。Windows PowerShell 5.1 には $IsWindows が無いので OSVersion で見る
function Test-LinkPickerWindows { [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT }

# Windows Installer の API (COM の WindowsInstaller.Installer) で、UpgradeCode に結ばれた製品 (ProductCode と版) を並べる。
# msiexec と同じ登録を読む。PowerShell 7 の COM の遅延束縛は WindowsInstaller.Installer のメソッドを見つけられないことがあるので、
# InvokeMember で呼ぶ (RelatedProducts・ProductInfo・Count・Item はどれも引数つきのプロパティ)。COM を使えなければ例外
function Get-LinkPickerMsiRelatedProducts {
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

# COM を使えないときの控え: Uninstall の情報を、per-user の MSI が置きうる所 (HKCU と HKLM の Uninstall、今のユーザーの
# Installer\UserData\<SID>\Products\*\InstallProperties) から探す
function Get-LinkPickerMsiProductFromRegistry {
    $roots = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall'
    )
    foreach ($root in $roots) {
        if (-not (Test-Path -LiteralPath $root)) { continue }
        foreach ($key in @(Get-ChildItem -LiteralPath $root -ErrorAction SilentlyContinue)) {
            $p = Get-ItemProperty -LiteralPath $key.PSPath -ErrorAction SilentlyContinue
            $entry = ConvertFrom-LinkPickerUninstallEntry -KeyName $key.PSChildName -Props $p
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
        $entry = ConvertFrom-LinkPickerUninstallEntry -KeyName $key.PSChildName -Props $p
        if ($entry) { return $entry }
    }
    $null
}

# Windows Installer に登録された link-picker の製品 (ProductCode と版) を返す (無ければ $null)。per-user の MSI の登録は HKCU の Uninstall
# キーに出るとは限らないので、msiexec と同じ登録を UpgradeCode から API で引き、COM を使えないときだけレジストリを探す
function Get-LinkPickerMsiProduct {
    if (-not (Test-LinkPickerWindows)) { return $null }
    $products = $null
    try {
        $products = @(Get-LinkPickerMsiRelatedProducts -UpgradeCode (Get-LinkPickerUpgradeCode))
    } catch {
        $products = $null
    }
    if ($null -eq $products) { return Get-LinkPickerMsiProductFromRegistry }
    if ($products.Count -eq 0) { return $null }
    $products[0]
}

# link-picker の MSI が書く HKCU\Software\pollenjp\link-picker (InstallDir と、部品ごとの印) を読む。無ければ $null
function Get-LinkPickerAppKey {
    if (-not (Test-LinkPickerWindows)) { return $null }
    $appKey = 'HKCU:\Software\pollenjp\link-picker'
    if (-not (Test-Path -LiteralPath $appKey)) { return $null }
    Get-ItemProperty -LiteralPath $appKey -ErrorAction SilentlyContinue
}

# Windows Installer (per-user の MSI) の登録を読む。登録が無い・Windows でない (Linux の pwsh のテスト) なら $null
function Get-LinkPickerMsiRegistration {
    $product = Get-LinkPickerMsiProduct
    if (-not $product) { return $null }
    ConvertTo-LinkPickerMsiRegistration -Product $product -App (Get-LinkPickerAppKey)
}

# msiexec.exe を打って終了コードを返す。起こせなければ Code は $null で Failure にわけ
function Invoke-LinkPickerMsiExec {
    param([string[]]$Arguments)
    try {
        $p = Start-Process -FilePath 'msiexec.exe' -ArgumentList $Arguments -Wait -PassThru -NoNewWindow -ErrorAction Stop
        [pscustomobject]@{ Code = [int]$p.ExitCode; Failure = '' }
    } catch {
        [pscustomobject]@{ Code = $null; Failure = $_.Exception.Message }
    }
}

# 登録した製品を msiexec /x で外す (Windows Installer の手元の控え (C:\Windows\Installer の .msi) で外すので、入れたときの MSI は要らない)。
# 外せたら (登録が無かった 1605 も) $true。外せなければ、わけを出して $false
function Remove-LinkPickerMsiProduct {
    param([string]$ProductCode, [string]$Why, [string]$LogPath = '')
    $arguments = @('/x', $ProductCode, '/qn', '/norestart')
    if ($LogPath) {
        $arguments += '/l*v'
        $arguments += "`"$LogPath`""
    }
    Write-Host "${Why}: msiexec $($arguments -join ' ')"
    $r = Invoke-LinkPickerMsiExec -Arguments $arguments
    if ($r.Code -in 0, 3010, 1605) { return $true }
    if ($null -eq $r.Code) {
        Write-Host "msiexec を起こせなかった: $($r.Failure)"
    } else {
        Write-Host "MSI を外せなかった (終了コード $($r.Code))"
    }
    if ($LogPath -and (Test-Path -LiteralPath $LogPath -PathType Leaf)) { Write-Host "  ログ: $LogPath" }
    $false
}

# 今の状態を読む (何も変えない。管理者は要らない)
function Get-LinkPickerState {
    param(
        [string]$InstallDir,
        [string]$Target,
        $Releases,
        [string]$Method = 'msi',
        [bool]$DesktopShortcut = $false,
        [bool]$UserPath = $false
    )
    $exe = Join-Path $InstallDir 'link-picker.exe'
    $exists = Test-Path -LiteralPath $exe -PathType Leaf
    $hash = $null
    if ($exists) { $hash = Get-LinkPickerFileHash -Path $exe }
    $installed = Find-LinkPickerVersion -Releases $Releases -Exe $hash
    $rawMsiReg = Get-LinkPickerMsiRegistration
    $msiReg = $null
    $otherMsiReg = $null
    if ($rawMsiReg) {
        if (Test-LinkPickerMsiPathMatch -RegisteredDir "$(Get-LinkPickerField $rawMsiReg 'InstallDir')" -InstallDir $InstallDir) {
            $msiReg = $rawMsiReg
        } else {
            $otherMsiReg = $rawMsiReg
        }
    }
    [pscustomobject]@{
        DirExists       = (Test-Path -LiteralPath $InstallDir -PathType Container)
        Exists          = $exists
        ExeHash         = $hash
        Installed       = $installed
        MsiReg          = $msiReg
        OtherMsiReg     = $otherMsiReg
        Plan            = Get-LinkPickerPlan -Exists $exists -Installed $installed -Target $Target -Method $Method -MsiReg $msiReg -OtherMsiReg $otherMsiReg -DesktopShortcut $DesktopShortcut -UserPath $UserPath
        Direction       = Get-LinkPickerDirection -Installed $installed -Target $Target
        BusyCount       = @(Get-LinkPickerBusyProcess -InstallDir $InstallDir).Count
        Method          = $Method
        DesktopShortcut = $DesktopShortcut
        UserPath        = $UserPath
    }
}

# 状態の表の行を出す。直すことがある行 (⚠) は黄色にする
function Write-LinkPickerRows {
    param($Rows)
    foreach ($row in @($Rows)) {
        if ($null -eq $row) { continue }
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# 置き場所の隣の作業場所を用意する (親が無ければ作る。止められた前の実行が残した 10 分より古い途中の物を消す。同時に走っている実行の物は
# 消さない)。作った親は、終わったときに空なら消す
function Initialize-LinkPickerWorkArea {
    param([string]$InstallDir)
    $parent = Split-Path -Parent $InstallDir
    $leaf = Split-Path -Leaf $InstallDir
    $created = $false
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
        $created = $true
    }
    Get-ChildItem -LiteralPath $parent -Force -ErrorAction SilentlyContinue |
        Where-Object { (Test-LinkPickerLeftoverName -Name $_.Name -Leaf $leaf) -and ($_.LastWriteTime -lt (Get-Date).AddMinutes(-10)) } |
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    [pscustomobject]@{ Parent = $parent; Leaf = $leaf; CreatedParent = $created }
}

function Close-LinkPickerWorkArea {
    param($Area)
    if ($Area.CreatedParent -and -not (Get-ChildItem -LiteralPath $Area.Parent -Force -ErrorAction SilentlyContinue)) {
        Remove-Item -LiteralPath $Area.Parent -Force -ErrorAction SilentlyContinue
    }
}

# 固定した版の MSI を落として確かめ、置き場所に入れる。入れられたら $true。
# 入れられないときは、わけを出して $false を返し、置き場所を前の中身に戻す (落とした物は消す。入れかけた MSI の登録は外す)。先に /x で外した
# 登録は戻せない (入れたときの MSI が無い) ので、戻した後もブラウザとして登録されていない形になることと、打ち直すコマンド (FixCommand) を出す
function Save-LinkPickerMsi {
    param(
        [string]$Url,
        [string]$ExpectedMsi,
        [string]$ExpectedExe,
        [string]$TargetCode,
        [string]$InstallDir,
        $State,
        [string]$Target,
        [bool]$DesktopShortcut = $false,
        [bool]$UserPath = $false,
        [string]$FixCommand = 'Install-LinkPicker'
    )
    $area = Initialize-LinkPickerWorkArea -InstallDir $InstallDir
    $parent = $area.Parent
    $leaf = $area.Leaf
    $download = Join-Path $parent "$leaf.download-$PID.msi"
    $log = Join-Path $parent "$leaf.msi-$PID.log"
    $uninstallLog = Join-Path $parent "$leaf.msi-$PID-uninstall.log"
    $undoLog = Join-Path $parent "$leaf.msi-$PID-undo.log"
    $old = Join-Path $parent "$leaf.old-$PID"
    # KeptCode: 前からあって外していない登録 (MajorUpgrade で上げる前の登録。/i が落ちれば Windows Installer が戻す)。
    # 落ちたときに外すのは、それと違う登録 (この実行が入れかけたもの) だけ
    $before = if ($State.MsiReg) { $State.MsiReg } else { $State.OtherMsiReg }
    # Removed: この実行が先に /x で外した登録の ProductCode (落ちても戻せない)
    $tx = @{ KeepOld = $false; KeepLogs = @(); BackedUp = $false; KeptCode = $(if ($before) { "$($before.ProductCode)" } else { '' }); Removed = '' }
    $undo = {
        $now = Get-LinkPickerMsiRegistration
        if ($now -and ("$($now.ProductCode)" -ne $tx.KeptCode)) {
            if (-not (Remove-LinkPickerMsiProduct -ProductCode $now.ProductCode -Why '入れかけた MSI を外す' -LogPath $undoLog)) {
                $tx.KeepLogs += $undoLog
                Write-Host "⚠️ 入れかけた MSI の登録 ($($now.ProductCode)) が残った。登録だけが残ると、置き場所の中身と食い違う ⚠️" -ForegroundColor Yellow
                Write-Host "  外すには: msiexec /x $($now.ProductCode) /qn /norestart (外した後に Install-LinkPicker を打ち直す)"
            }
        }
        if ($tx.BackedUp) {
            if (Test-Path -LiteralPath $InstallDir) {
                Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
            }
            try {
                Move-LinkPickerDirectory -Source $old -Destination $InstallDir
                $tx.BackedUp = $false
                Write-Host '前の中身に戻した'
            } catch {
                $tx.KeepOld = $true
                Write-Host "前の中身を戻せなかった: $($_.Exception.Message)"
                Write-Host "前の中身は $old に残してある (中の link-picker.exe を、手で $InstallDir へ戻せる)"
            }
        }
        if ($tx.Removed) {
            Write-Host "⚠️ 先に外した MSI ($($tx.Removed)) は戻せない。今は MSI の登録もブラウザとしての登録も無いので、既定のブラウザにしていればリンクが開かない ⚠️" -ForegroundColor Yellow
            Write-Host "  わけを直して $FixCommand を打ち直す (dotfiles apply --steps link-picker でもよい)。急ぐなら、置き場所の link-picker.exe の設定の窓 ($InstallDir\link-picker.exe --settings) で「登録し直す」を押す"
        }
    }
    try {
        Write-Host "落とす: $Url"
        try {
            Invoke-LinkPickerDownload -Url $Url -OutFile $download
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと、上の URL (Release の版と MSI の名前) を確かめて打ち直す'
            return $false
        }
        $actual = Get-LinkPickerFileHash -Path $download
        if (-not $actual) {
            Write-Host '落とした物を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-LinkPickerHashMatch -Expected $ExpectedMsi -Actual $actual)) {
            Write-Host 'MSI の SHA-256 が固定した値と合わないので入れない (何も変えていない)'
            Write-Host "  固定した値 : $ExpectedMsi"
            Write-Host "  落とした物 : $actual"
            Write-Host 'Release の MSI が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        # 今の中身 (install で置いた exe も MSI の中身も) をよける。/x と /i が置き場所を消しても、落ちたら戻せるように。よけた物の時刻は今に
        # する (名前を変えても時刻は前のままなので、並んで流れたほかの実行が「10 分より古い途中の物」と見て消さないように)
        if (Test-Path -LiteralPath $InstallDir -PathType Container) {
            try {
                Move-LinkPickerDirectory -Source $InstallDir -Destination $old
                $tx.BackedUp = $true
                try { (Get-Item -LiteralPath $old -Force).LastWriteTime = Get-Date } catch { }
                Write-Host "前の中身をよけた: $old"
            } catch {
                Write-Host "前の中身をよけられなかった: $($_.Exception.Message)"
                Write-Host 'link-picker の窓 (選ぶ窓・設定の窓) が開いていれば、閉じてから打ち直す (何も変えていない)'
                return $false
            }
        }
        # 新しい MSI の /i で上がれない登録 (同じ build・新しい版・読めない版) は先に外す。上がれる登録 (古い版・同じ版の別の build) は
        # MajorUpgrade に任せる (前の登録を外して入れるのが 1 つの入れ方の中で済み、落ちれば Windows Installer が前の登録に戻す)
        if ($before -and -not (Test-LinkPickerMsiUpgradable -Registered "$(Get-LinkPickerField $before 'Version')" -RegisteredCode "$(Get-LinkPickerField $before 'ProductCode')" -Target $Target -TargetCode $TargetCode)) {
            $regVer = ConvertTo-LinkPickerShortVersion -Version "$(Get-LinkPickerField $before 'Version')"
            $why = if ($State.OtherMsiReg) {
                '別の置き場所の MSI の登録を外す'
            } elseif (($regVer -ceq $Target) -and [string]::Equals("$($before.ProductCode)", $TargetCode, [StringComparison]::OrdinalIgnoreCase)) {
                '同じ build の MSI は入れ直せない (入れたときの MSI を探す) ので、先に外す'
            } else {
                "登録の版 ($regVer) から上げられないので、先に外す"
            }
            if (-not (Remove-LinkPickerMsiProduct -ProductCode "$($before.ProductCode)" -Why $why -LogPath $uninstallLog)) {
                $tx.KeepLogs += $uninstallLog
                . $undo
                return $false
            }
            $tx.KeptCode = ''
            $tx.Removed = "$($before.ProductCode)"
        }
        $msiArgs = Get-LinkPickerMsiArguments -MsiPath $download -InstallDir $InstallDir -DesktopShortcut $DesktopShortcut -UserPath $UserPath -LogPath $log
        Write-Host "MSI を入れる: msiexec $($msiArgs -join ' ')"
        $mr = Invoke-LinkPickerMsiExec -Arguments $msiArgs
        if ($mr.Code -notin 0, 3010) {
            if ($null -eq $mr.Code) {
                Write-Host "msiexec を起こせなかった: $($mr.Failure)"
            } else {
                Write-Host "MSI を入れられなかった (終了コード $($mr.Code))"
            }
            if (Test-Path -LiteralPath $log -PathType Leaf) {
                $tx.KeepLogs += $log
                Write-Host "  ログ: $log"
            }
            Write-Host '  Smart App Control が未署名の MSI を止めたなら、link-picker.exe も止められるので、この PC では link-picker を使えない (ホストの値の [tools] の windowsLinkPicker を外す)'
            Write-Host '  Windows Installer を使えない PC (管理の決まりで MSI を止めているなど) なら、ホストの値の [linkPicker] に installMethod = "zip" を書いて dotfiles apply --steps link-picker を流す (PowerShell なら Install-LinkPicker -Method zip)'
            . $undo
            return $false
        }
        $hash = Get-LinkPickerFileHash -Path (Join-Path $InstallDir 'link-picker.exe')
        if (-not (Test-LinkPickerHashMatch -Expected $ExpectedExe -Actual $hash)) {
            Write-Host 'MSI で入れた link-picker.exe が固定した値と合わない'
            Write-Host "  固定した値 : $ExpectedExe"
            Write-Host "  入った物   : $(if ($hash) { $hash } else { '(link-picker.exe が無いか、読めない)' })"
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
        Close-LinkPickerWorkArea -Area $area
    }
}

# 固定した版の zip を落として確かめ、展開した link-picker.exe の install で置き場所に入れる。入れられたら $true。
# 入れられないときは、わけを出して $false を返す (落とした物と展開した物は消す)。MSI の登録があれば (MSI から zip へ切り替える)、確かめた後・
# install の前に /x で外す (MSI で入れているとき install は断る)。外した後に install が落ちたら、外したことと打ち直し方を出す
function Save-LinkPickerZip {
    param(
        [string]$Url,
        [string]$ExpectedZip,
        [string]$ExpectedExe,
        [string]$InstallDir,
        $State
    )
    $area = Initialize-LinkPickerWorkArea -InstallDir $InstallDir
    $parent = $area.Parent
    $leaf = $area.Leaf
    $download = Join-Path $parent "$leaf.download-$PID.zip"
    $staging = Join-Path $parent "$leaf.new-$PID"
    $uninstallLog = Join-Path $parent "$leaf.msi-$PID-uninstall.log"
    $keepLog = $false
    try {
        Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "落とす: $Url"
        try {
            Invoke-LinkPickerDownload -Url $Url -OutFile $download
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと、上の URL (Release の版と zip の名前) を確かめて打ち直す'
            return $false
        }
        $actual = Get-LinkPickerFileHash -Path $download
        if (-not $actual) {
            Write-Host '落とした物を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-LinkPickerHashMatch -Expected $ExpectedZip -Actual $actual)) {
            Write-Host 'zip の SHA-256 が固定した値と合わないので入れない (何も変えていない)'
            Write-Host "  固定した値 : $ExpectedZip"
            Write-Host "  落とした物 : $actual"
            Write-Host 'Release の zip が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        try {
            Expand-LinkPickerZip -ZipPath $download -Destination $staging
        } catch {
            Write-Host "展開できなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。打ち直す'
            return $false
        }
        # zip の中は link-picker-windows-x64 の 1 フォルダー (link-picker の Release の .github/scripts/windows-dist.ps1)
        $stagedExe = Join-Path (Join-Path $staging 'link-picker-windows-x64') 'link-picker.exe'
        $stagedHash = Get-LinkPickerFileHash -Path $stagedExe
        if (-not (Test-LinkPickerHashMatch -Expected $ExpectedExe -Actual $stagedHash)) {
            Write-Host '展開した link-picker.exe が固定した値と合わないので入れない (何も変えていない)'
            Write-Host "  固定した値 : $ExpectedExe"
            Write-Host "  展開した物 : $(if ($stagedHash) { $stagedHash } else { '(link-picker-windows-x64\link-picker.exe が無いか、読めない)' })"
            Write-Host 'zip の中の並びが変わったか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        $reg = if ($State.MsiReg) { $State.MsiReg } else { $State.OtherMsiReg }
        $removedMsi = $false
        if ($reg) {
            if (-not (Remove-LinkPickerMsiProduct -ProductCode "$($reg.ProductCode)" -Why 'MSI から zip へ切り替えるため、MSI を外す' -LogPath $uninstallLog)) {
                $keepLog = $true
                Write-Host '置き場所は何も変えていない'
                return $false
            }
            $removedMsi = $true
        }
        $root = Split-Path -Parent (Split-Path -Parent $InstallDir)
        Write-Host "link-picker.exe install を打つ (LOCALAPPDATA=$root。登録し、スタートメニューにショートカットを置き、既定のアプリの設定を開く)"
        $r = Invoke-LinkPickerExe -Exe $stagedExe -Arguments @('install') -Environment @{ LOCALAPPDATA = $root }
        foreach ($l in @($r.Lines)) { Write-Host "  $l" }
        if ($r.Code -ne 0) {
            if ($null -eq $r.Code) {
                Write-Host "link-picker.exe を起こせなかった: $($r.Failure)"
            } else {
                Write-Host "link-picker.exe install が落ちた (終了コード $($r.Code))"
            }
            if ($removedMsi) {
                Write-Host '  MSI は外したので、今は link-picker が入っていない。上のわけを直して Install-LinkPicker -Method zip を打ち直す'
            }
            Write-Host '  Smart App Control が link-picker.exe を止めたなら、この PC では link-picker を使えない (ホストの値の [tools] の windowsLinkPicker を外す)'
            return $false
        }
        $hash = Get-LinkPickerFileHash -Path (Join-Path $InstallDir 'link-picker.exe')
        if (-not (Test-LinkPickerHashMatch -Expected $ExpectedExe -Actual $hash)) {
            Write-Host 'link-picker.exe install で置いた exe が固定した値と合わない'
            Write-Host "  固定した値 : $ExpectedExe"
            Write-Host "  置いた物   : $(if ($hash) { $hash } else { '(link-picker.exe が無いか、読めない)' })"
            return $false
        }
        Write-Host "入れた (zip): $InstallDir"
        return $true
    } finally {
        Remove-Item -LiteralPath $download -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
        if (-not $keepLog) { Remove-Item -LiteralPath $uninstallLog -Force -ErrorAction SilentlyContinue }
        Close-LinkPickerWorkArea -Area $area
    }
}

function Invoke-InstallLinkPicker {
    param(
        [string]$Version,
        [switch]$Check,
        [string]$InstallDir,
        [string]$Method = 'msi',
        [switch]$DesktopShortcut,
        [switch]$UserPath
    )
    if (-not $Version) { $Version = Get-LinkPickerDefaultVersion }
    $releases = Get-LinkPickerReleases
    if (-not $releases.Contains($Version)) {
        Write-Host "版 $Version の SHA-256 が Install-LinkPicker.ps1 の表 (Get-LinkPickerReleases) に無い。表にある版: $(@($releases.Keys) -join ', ')"
        return 2
    }
    $rel = $releases[$Version]
    if (($Method -eq 'msi') -and -not ($rel['Msi'] -and $rel['ProductCode'] -and $rel['Exe'])) {
        Write-Host "版 $Version には MSI の値 (Msi・ProductCode・Exe) が無い。zip で入れるには -Method zip を渡す"
        return 2
    }
    if (($Method -eq 'zip') -and -not ($rel['Zip'] -and $rel['Exe'])) {
        Write-Host "版 $Version には zip の値 (Zip・Exe) が無い"
        return 2
    }
    if (($Method -eq 'zip') -and ($DesktopShortcut -or $UserPath)) {
        Write-Host '-DesktopShortcut・-UserPath は -Method msi のときだけ (zip の link-picker.exe install は、デスクトップのショートカットも PATH の項目も置かない)'
        return 2
    }
    if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\link-picker' }
    # 相対パスで渡されても、今の場所 (PowerShell の location) から解いた絶対パスにする。
    # [IO.File] などの .NET はプロセスの作業ディレクトリで解くので、相対のまま渡すと別の所を見る
    $InstallDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir).TrimEnd('\', '/')
    if (($Method -eq 'zip') -and -not (Test-LinkPickerZipInstallDir -InstallDir $InstallDir)) {
        Write-Host "zip で入れる置き場所は <フォルダー>\Programs\link-picker の形にする (link-picker.exe install は置き場所を LOCALAPPDATA から決める): $InstallDir"
        return 2
    }
    $exe = Join-Path $InstallDir 'link-picker.exe'
    $fixParts = @('Install-LinkPicker')
    if ($Method -eq 'zip') { $fixParts += '-Method zip' }
    if ($DesktopShortcut) { $fixParts += '-DesktopShortcut' }
    if ($UserPath) { $fixParts += '-UserPath' }
    $fixCommand = $fixParts -join ' '

    $state = Get-LinkPickerState -InstallDir $InstallDir -Target $Version -Releases $releases -Method $Method -DesktopShortcut ([bool]$DesktopShortcut) -UserPath ([bool]$UserPath)
    Write-LinkPickerRows -Rows (Format-LinkPickerState -State $state -Target $Version -InstallDir $InstallDir)
    # 登録と既定のブラウザは、入っている exe が固定した版のときだけ、その exe に聞く (入れ替える前の exe の --settings を当てにしない)
    $shell = $null
    if ($state.Plan -eq 'none') {
        $shell = Get-LinkPickerShell -Exe $exe
        Write-LinkPickerRows -Rows (Format-LinkPickerShellState -Shell $shell)
    }
    $code = Get-LinkPickerExitCode -State $state -Shell $shell
    $verdicts = @(Get-LinkPickerShellVerdicts -Shell $shell)

    # -Check は何も変えない (link-picker.exe --settings check を打つだけ)
    if ($Check) {
        switch ($code) {
            0 { Write-Host '揃っている' }
            3 { Write-Host "⚠️ link-picker が入っていない → $fixCommand で入れる ⚠️" -ForegroundColor Yellow }
            default {
                if ($state.Plan -eq 'none') {
                    foreach ($verdict in $verdicts) { Write-Host $verdict -ForegroundColor Yellow }
                } elseif ($state.Plan -eq 'migrate') {
                    Write-Host "⚠️ MSI の登録の無い中身を MSI に移す → $fixCommand で揃える ⚠️" -ForegroundColor Yellow
                } else {
                    Write-Host "⚠️ 固定した版と揃っていない → $fixCommand で揃える ⚠️" -ForegroundColor Yellow
                }
            }
        }
        return $code
    }
    if ($state.Plan -eq 'none') {
        if ($code -eq 0) {
            Write-Host '揃っている。何もしない'
            return 0
        }
        Write-Host '版と部品は揃っている (入れ直さない)。登録か既定のブラウザは人が直す:'
        foreach ($verdict in $verdicts) { Write-Host $verdict -ForegroundColor Yellow }
        return $code
    }
    if ($state.Plan -in 'change', 'migrate') {
        $busy = @(Get-LinkPickerBusyProcess -InstallDir $InstallDir)
        if ($busy.Count -gt 0) {
            Write-Host 'link-picker.exe が動いていて置き場所を入れ替えられない。link-picker の窓 (選ぶ窓・設定の窓) を閉じてから打ち直す (このスクリプトは止めない):'
            foreach ($p in $busy) {
                Write-Host "  $($p.Id)  $($p.Path)"
            }
            return 1
        }
    }
    if ($Method -eq 'msi') {
        $saved = Save-LinkPickerMsi -Url (Get-LinkPickerDownloadUrl -Version $Version -Method 'msi') -ExpectedMsi $rel['Msi'] -ExpectedExe $rel['Exe'] -TargetCode $rel['ProductCode'] -InstallDir $InstallDir -State $state -Target $Version -DesktopShortcut ([bool]$DesktopShortcut) -UserPath ([bool]$UserPath) -FixCommand $fixCommand
    } else {
        $saved = Save-LinkPickerZip -Url (Get-LinkPickerDownloadUrl -Version $Version -Method 'zip') -ExpectedZip $rel['Zip'] -ExpectedExe $rel['Exe'] -InstallDir $InstallDir -State $state
    }
    if (-not $saved) { return 1 }

    # 揃ったかを読み直して確かめ、入った exe で登録と既定のブラウザも見る
    Write-Host ''
    $after = Get-LinkPickerState -InstallDir $InstallDir -Target $Version -Releases $releases -Method $Method -DesktopShortcut ([bool]$DesktopShortcut) -UserPath ([bool]$UserPath)
    Write-LinkPickerRows -Rows (Format-LinkPickerState -State $after -Target $Version -InstallDir $InstallDir)
    if ($after.Plan -ne 'none') {
        Write-Host '揃わなかった (上の表を見る)'
        return 1
    }
    $shellAfter = Get-LinkPickerShell -Exe $exe
    Write-LinkPickerRows -Rows (Format-LinkPickerShellState -Shell $shellAfter)
    $codeAfter = Get-LinkPickerExitCode -State $after -Shell $shellAfter
    if ($codeAfter -eq 0) {
        Write-Host '揃った'
        return 0
    }
    Write-Host '揃った (版と部品)。登録か既定のブラウザは人が直す:'
    foreach ($verdict in @(Get-LinkPickerShellVerdicts -Shell $shellAfter)) { Write-Host $verdict -ForegroundColor Yellow }
    return $codeAfter
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで届かず、
# -Command から呼んだとき外側の exit $LASTEXITCODE が中の外部コマンドの 0 を返して成功に見える
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallLinkPicker -Version $Version -Check:$Check -InstallDir $InstallDir -Method $Method -DesktopShortcut:$DesktopShortcut -UserPath:$UserPath)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
