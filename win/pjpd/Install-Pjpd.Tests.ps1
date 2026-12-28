# win/pjpd/Install-Pjpd.ps1 のテスト。Pester は使わない (Install-OpReason.Tests.ps1・Install-LinkPicker.Tests.ps1 と同じ作り)。
# 副作用の無い関数と、ファイルに触る関数 (中身の値・zip の展開・置き場所の入れ替え) を一時ディレクトリで、ネットワークと
# Windows に触る関数 (落とす・msiexec・MSI の登録・ショートカット・HKCU 拡張子関連付け・pjpd.exe・動いているプロセス) を
# 偽物に差し替えた流れで確かめる。ユーザーの実レジストリや実 %LOCALAPPDATA% には一切触れない。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/pjpd/Install-Pjpd.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$ScriptPath = Join-Path $PSScriptRoot 'Install-Pjpd.ps1'

# dot-source すると関数だけを読み、本体は走らない (Install-Pjpd.ps1 の末尾)
. $ScriptPath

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

# 関数を通さずに SHA-256 を出す (テストの値を、確かめる関数に頼らずに作る)
function Get-TestSha256 {
    param([byte[]]$Bytes)
    $sha = [Security.Cryptography.SHA256]::Create()
    try { -join ($sha.ComputeHash($Bytes) | ForEach-Object { $_.ToString('x2') }) } finally { $sha.Dispose() }
}
function Get-TestTextSha256 { param([string]$Text) Get-TestSha256 ([Text.Encoding]::UTF8.GetBytes($Text)) }

# 中身 (相対パスと文字の組) の Tree を、関数を通さずに作る。渡した順 (序数の順に並べて渡す) に行を作る
function Get-TestTree {
    param([object[]]$Files)
    $text = -join ($Files | ForEach-Object { "$(Get-TestTextSha256 $_[1])  $($_[0])`n" })
    Get-TestTextSha256 $text
}

function Write-TestFile {
    param([string]$Path, [string]$Text)
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path) | Out-Null
    [IO.File]::WriteAllBytes($Path, [Text.Encoding]::UTF8.GetBytes($Text))
}

$V = '0.1.0'
$Older = '0.0.9'
$Newer = '0.2.0'
$Dir = 'C:\Users\u\AppData\Local\Programs\pJPD'
$AppExe = "$Dir\pjpd-app.exe"
$OpenExe = "$Dir\pjpd-open.exe"

# ---------------------------------------------------------------------------
# エンコーディング・AST・表と落とす先
# ---------------------------------------------------------------------------

Test-Case 'Install-Pjpd.ps1 は BOM 付きの UTF-8 である' 'True' {
    $b = [IO.File]::ReadAllBytes($ScriptPath)
    ($b.Length -ge 3) -and ($b[0] -eq 0xEF) -and ($b[1] -eq 0xBB) -and ($b[2] -eq 0xBF)
}
Test-Case 'Install-Pjpd.ps1 は PowerShell AST で構文エラーが無い' 0 {
    $errors = $null
    $null = [Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$null, [ref]$errors)
    @($errors).Count
}

# Get-PjpdReleases: 版ごとの Msi・Zip・Tree の SHA-256
Test-Case '0.1.0 の Msi は Release の pjpd-windows-x86_64.msi の SHA-256' '27e1df512ab8f492033beff08ab92d46934f77b6b6ae107d8335e81b550e80de' { (Get-PjpdReleases)['0.1.0'].Msi }
Test-Case '0.1.0 の Zip は Release の pjpd-windows-x86_64.zip の SHA-256' '7f1e90fe57461622e1c17010cf2b756548a82a547e82c2720092d80d0baf2b5c' { (Get-PjpdReleases)['0.1.0'].Zip }
Test-Case '0.1.0 の Tree は Release の展開中身 30 ファイルの Tree SHA-256' 'a0e3db333467c2363aabb5c2648e155438244bc9276fe2446963c4931d1192c5' { (Get-PjpdReleases)['0.1.0'].Tree }
Test-Case '0.1.1 の Msi は Release の pjpd-windows-x86_64.msi の SHA-256' '7f114944704097adf76dc6568dbb88ad6093e8b1ed9f975fffbaa7252c2afb6e' { (Get-PjpdReleases)['0.1.1'].Msi }
Test-Case '0.1.1 の Zip は Release の pjpd-windows-x86_64.zip の SHA-256' '22a1a229f19229dcb448fa7cf74d920c13beac06b836fa2a89f485d7203de594' { (Get-PjpdReleases)['0.1.1'].Zip }
Test-Case '0.1.1 の Tree は Release の展開中身 30 ファイルの Tree SHA-256' 'c5eb775d2db2b7d53ce9c4ead0af57b1957988681ba5f667959e6bdd1587e66f' { (Get-PjpdReleases)['0.1.1'].Tree }
Test-Case '0.3.0 の Msi は Release の pjpd-windows-x86_64.msi の SHA-256' 'ba3aa22d3888eb332afffb2e57392db4b74996a159f490c6fd28ca26a767d3f4' { (Get-PjpdReleases)['0.3.0'].Msi }
Test-Case '0.3.0 の Zip は Release の pjpd-windows-x86_64.zip の SHA-256' 'd64508c17691961ac563d482910747e9138fc7412769c709f86d686e6d8a62f6' { (Get-PjpdReleases)['0.3.0'].Zip }
Test-Case '0.3.0 の Tree は Release の展開中身 36 ファイルの Tree SHA-256' 'd7cc54698714a43fea521c166dbf16555f0503102c3e172bd6c5456c1aaa0bb9' { (Get-PjpdReleases)['0.3.0'].Tree }
Test-Case '表のどの版にも Msi・Zip・Tree がある' 0 { @((Get-PjpdReleases).Values | Where-Object { -not ($_.Msi -and $_.Zip -and $_.Tree) }).Count }
Test-Case '表の値はどれも 64 桁の小文字の 16 進' 0 { @((Get-PjpdReleases).Values | ForEach-Object { $_.Msi; $_.Zip; $_.Tree } | Where-Object { "$_" -cnotmatch '^[0-9a-f]{64}$' }).Count }
Test-Case '表の版はどれも X.Y.Z' 0 { @((Get-PjpdReleases).Keys | Where-Object { "$_" -notmatch '^\d+\.\d+\.\d+$' }).Count }

# param の既定値を AST から確認
function Get-ParamDefault {
    param([string]$Name)
    $ast = [Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$null, [ref]$null)
    $param = $ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq $Name }
    $param.DefaultValue.Extent.Text
}
Test-Case 'win/pins.json の固定版は 0.3.0 で表にある' 'True 0.3.0' {
    $val = Get-PjpdDefaultVersion
    (Get-PjpdReleases).Contains($val)
    $val
}
Test-Case '-Method の既定値は msi' "'msi'" { Get-ParamDefault 'Method' }
Test-Case '-JsonDispatcher の既定値は $true' '$true' { Get-ParamDefault 'JsonDispatcher' }

# Get-PjpdDownloadUrl / Get-PjpdUpgradeCode
Test-Case '落とす先 (既定 msi) は pjpd-windows-x86_64.msi' 'https://github.com/pollenjp/pjpd/releases/download/v0.1.0/pjpd-windows-x86_64.msi' { Get-PjpdDownloadUrl -Version '0.1.0' }
Test-Case '落とす先 (zip) は pjpd-windows-x86_64.zip' 'https://github.com/pollenjp/pjpd/releases/download/v0.1.0/pjpd-windows-x86_64.zip' { Get-PjpdDownloadUrl -Version '0.1.0' -Method 'zip' }
Test-Case 'UpgradeCode は pjpd.wxs の値' '{9D7E5A8F-8BAC-4036-A4ED-A199916314FC}' { Get-PjpdUpgradeCode }

# ---------------------------------------------------------------------------
# Tree ハッシュ・版引き・比較
# ---------------------------------------------------------------------------

$H1 = '1' * 64
$H2 = '2' * 64
$H3 = '3' * 64
$H4 = '4' * 64

Test-Case 'TreeText は相対パスの序数の順で LF 終端' "$H2  README.md`n$H3  examples/a.pjpdjson`n$H1  pjpd-app.exe`n$H4  pjpd.exe`n" {
    Get-PjpdTreeText -Entries @{ 'pjpd-app.exe' = $H1; 'README.md' = $H2; 'examples/a.pjpdjson' = $H3; 'pjpd.exe' = $H4 }
}
Test-Case 'TreeText の並びは序数の順 (B が a より先・. が / より先・小文字化)' "$H2  B`n$H1  a.b`n$H3  a/b`n$('ab' * 32)  x`n" {
    Get-PjpdTreeText -Entries @{ 'a/b' = $H3; 'a.b' = $H1; 'B' = $H2; 'x' = ('AB' * 32) }
}
Test-Case 'TreeText: 空なら空文字列' '' { Get-PjpdTreeText -Entries @{} }
Test-Case 'TextHash: abc と空の SHA-256' 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855' {
    Get-PjpdTextHash -Text 'abc'
    Get-PjpdTextHash -Text ''
}

$TreeOld = 'a' * 64
$TreeV = 'b' * 64
$FindTable = [ordered]@{ $Older = @{ Msi = $H1; Zip = $H2; Tree = $TreeOld }; $V = @{ Msi = $H3; Zip = $H4; Tree = $TreeV } }

Test-Case 'Find-PjpdVersion: Tree から版を引く (大文字可・Zip ハッシュでは引かない・不明は空)' "$V $Older $V " {
    Find-PjpdVersion -Releases $FindTable -Tree $TreeV
    Find-PjpdVersion -Releases $FindTable -Tree $TreeOld
    Find-PjpdVersion -Releases $FindTable -Tree $TreeV.ToUpperInvariant()
    "$(Find-PjpdVersion -Releases $FindTable -Tree $H4)$(Find-PjpdVersion -Releases $FindTable -Tree '')"
}
Test-Case 'Test-PjpdHashMatch: 一致・大小無視・不一致・空' 'True True False False False' {
    Test-PjpdHashMatch -Expected $H1 -Actual $H1
    Test-PjpdHashMatch -Expected $TreeV -Actual $TreeV.ToUpperInvariant()
    Test-PjpdHashMatch -Expected $H1 -Actual $H2
    Test-PjpdHashMatch -Expected $H1 -Actual ''
    Test-PjpdHashMatch -Expected '' -Actual ''
}
Test-Case 'ConvertTo-PjpdShortVersion: 末尾 .0 を 3 要素に揃える' '0.1.0 0.1.0 0.1.0.1 abc ' {
    ConvertTo-PjpdShortVersion -Version '0.1.0.0'
    ConvertTo-PjpdShortVersion -Version '0.1.0'
    ConvertTo-PjpdShortVersion -Version '0.1.0.1'
    ConvertTo-PjpdShortVersion -Version 'abc'
    ConvertTo-PjpdShortVersion -Version ''
}
Test-Case 'Get-PjpdDirection: 0.10.0 > 0.9.0 を含め向きを返す' 'up down same unknown unknown up' {
    Get-PjpdDirection -Installed $Older -Target $V
    Get-PjpdDirection -Installed $Newer -Target $V
    Get-PjpdDirection -Installed $V -Target $V
    Get-PjpdDirection -Installed '' -Target $V
    Get-PjpdDirection -Installed '0.1.0-rc1' -Target $V
    Get-PjpdDirection -Installed '0.9.0' -Target '0.10.0'
}

# ---------------------------------------------------------------------------
# MSI ヘルパー・登録・Feature・引数
# ---------------------------------------------------------------------------

Test-Case 'Test-PjpdMsiPathMatch: 末尾区切りと大小無視・空は False' 'True True False False' {
    Test-PjpdMsiPathMatch -RegisteredDir "$Dir\" -InstallDir $Dir
    Test-PjpdMsiPathMatch -RegisteredDir $Dir.ToUpperInvariant() -InstallDir $Dir
    Test-PjpdMsiPathMatch -RegisteredDir 'C:\Other\pJPD' -InstallDir $Dir
    Test-PjpdMsiPathMatch -RegisteredDir '' -InstallDir $Dir
}
Test-Case 'Get-PjpdMsiFeatures: JsonDispatcher の ON/OFF で Feature が変わる' 'Core,PathExe,StartMenuShortcut,JsonDispatcher Core,PathExe,StartMenuShortcut' {
    (Get-PjpdMsiFeatures -JsonDispatcher $true) -join ','
    (Get-PjpdMsiFeatures -JsonDispatcher $false) -join ','
}
Test-Case 'Get-PjpdMsiArguments: 既定 (JsonDispatcher=$true) とログ付き' '/i "C:\t d\a.msi" /qn /norestart INSTALLFOLDER="C:\Users\u\AppData\Local\Programs\pJPD" ADDLOCAL=Core,PathExe,StartMenuShortcut,JsonDispatcher /l*v "C:\t d\a.log"' {
    (Get-PjpdMsiArguments -MsiPath 'C:\t d\a.msi' -InstallDir "$Dir\" -JsonDispatcher $true -LogPath 'C:\t d\a.log') -join ' '
}
Test-Case 'Get-PjpdMsiArguments: JsonDispatcher=$false・ログなし' '/i "C:\t\a.msi" /qn /norestart INSTALLFOLDER="C:\Users\u\AppData\Local\Programs\pJPD" ADDLOCAL=Core,PathExe,StartMenuShortcut' {
    (Get-PjpdMsiArguments -MsiPath 'C:\t\a.msi' -InstallDir $Dir -JsonDispatcher $false) -join ' '
}
Test-Case 'Test-PjpdMsiUpgradable: 登録版が古いときだけ True' 'True True False False False False' {
    Test-PjpdMsiUpgradable -Registered '0.0.9' -Target '0.1.0'
    Test-PjpdMsiUpgradable -Registered '0.9.0.0' -Target '0.10.0'
    Test-PjpdMsiUpgradable -Registered '0.1.0' -Target '0.1.0'
    Test-PjpdMsiUpgradable -Registered '0.1.0.0' -Target '0.1.0'
    Test-PjpdMsiUpgradable -Registered '0.2.0' -Target '0.1.0'
    Test-PjpdMsiUpgradable -Registered '' -Target '0.1.0'
}

$GuidA = '{11111111-2222-3333-4444-555555555555}'
Test-Case 'ConvertFrom-PjpdUninstallEntry: {GUID} キーと UninstallString の両方から読む' "$GuidA 0.1.0 $GuidA" {
    $e1 = ConvertFrom-PjpdUninstallEntry -KeyName $GuidA.ToLowerInvariant() -Props ([pscustomobject]@{ WindowsInstaller = 1; Publisher = 'pollenjp'; DisplayName = 'pJPD'; DisplayVersion = '0.1.0' })
    $e2 = ConvertFrom-PjpdUninstallEntry -KeyName 'PACKEDGUID' -Props ([pscustomobject]@{ WindowsInstaller = 1; Publisher = 'pollenjp'; DisplayName = 'pJPD'; DisplayVersion = '0.1.0'; UninstallString = "MsiExec.exe /X$GuidA" })
    "$($e1.ProductCode) $($e1.Version) $($e2.ProductCode)"
}
Test-Case 'ConvertFrom-PjpdUninstallEntry: 他製品・非 MSI・GUID 無し・null は $null' 'True True True True True' {
    $null -eq (ConvertFrom-PjpdUninstallEntry -KeyName $GuidA -Props ([pscustomobject]@{ WindowsInstaller = 1; Publisher = 'other'; DisplayName = 'pJPD' }))
    $null -eq (ConvertFrom-PjpdUninstallEntry -KeyName $GuidA -Props ([pscustomobject]@{ WindowsInstaller = 1; Publisher = 'pollenjp'; DisplayName = 'pjpd' }))
    $null -eq (ConvertFrom-PjpdUninstallEntry -KeyName $GuidA -Props ([pscustomobject]@{ WindowsInstaller = 0; Publisher = 'pollenjp'; DisplayName = 'pJPD' }))
    $null -eq (ConvertFrom-PjpdUninstallEntry -KeyName 'PACKEDGUID' -Props ([pscustomobject]@{ WindowsInstaller = 1; Publisher = 'pollenjp'; DisplayName = 'pJPD' }))
    $null -eq (ConvertFrom-PjpdUninstallEntry -KeyName $GuidA -Props $null)
}
Test-Case 'ConvertTo-PjpdMsiRegistration: HKCU\Software\pollenjp\pJPD の全 Feature 印を読む' "$GuidA 0.1.0 $Dir True True True True False" {
    $r = ConvertTo-PjpdMsiRegistration -Product ([pscustomobject]@{ ProductCode = $GuidA; Version = '0.1.0' }) -App ([pscustomobject]@{ InstallDir = "$Dir\"; Core = 1; JsonDispatcher = 1; PathExe = 1; StartMenuShortcut = 1; DesktopShortcut = 0 })
    "$($r.ProductCode) $($r.Version) $($r.InstallDir) $($r.Core) $($r.JsonDispatcher) $($r.PathExe) $($r.StartMenuShortcut) $($r.DesktopShortcut)"
}
Test-Case 'ConvertTo-PjpdMsiRegistration: App が無ければ InstallDir は $null・Product が無ければ $null' 'True False True' {
    $r = ConvertTo-PjpdMsiRegistration -Product ([pscustomobject]@{ ProductCode = $GuidA; Version = '0.1.0' }) -App $null
    $null -eq $r.InstallDir
    $r.JsonDispatcher
    $null -eq (ConvertTo-PjpdMsiRegistration -Product $null -App $null)
}

function New-MsiReg {
    param([string]$Ver = $V, [string]$RegDir = $Dir, [bool]$PathExe = $true, [bool]$StartMenu = $true, [bool]$JsonDisp = $true, [string]$Code = $GuidA)
    [pscustomobject]@{ ProductCode = $Code; Version = $Ver; InstallDir = $RegDir; Core = $true; PathExe = $PathExe; StartMenuShortcut = $StartMenu; JsonDispatcher = $JsonDisp; DesktopShortcut = $false }
}

Test-Case 'Test-PjpdMsiFeaturesMatch: PathExe・StartMenuShortcut・JsonDispatcher の一致判定' 'True True False False False False' {
    Test-PjpdMsiFeaturesMatch -MsiReg (New-MsiReg -JsonDisp $true) -JsonDispatcher $true
    Test-PjpdMsiFeaturesMatch -MsiReg (New-MsiReg -JsonDisp $false) -JsonDispatcher $false
    Test-PjpdMsiFeaturesMatch -MsiReg (New-MsiReg -JsonDisp $false) -JsonDispatcher $true
    Test-PjpdMsiFeaturesMatch -MsiReg (New-MsiReg -JsonDisp $true) -JsonDispatcher $false
    Test-PjpdMsiFeaturesMatch -MsiReg (New-MsiReg -PathExe $false) -JsonDispatcher $true
    Test-PjpdMsiFeaturesMatch -MsiReg (New-MsiReg -StartMenu $false) -JsonDispatcher $true
}

# ---------------------------------------------------------------------------
# zip 関連付け・ショートカット・Plan・Busy・ExitCode・Format
# ---------------------------------------------------------------------------

Test-Case 'Get-PjpdRegisterArguments: JsonDispatcher の ON/OFF' 'register --json-dispatcher / register' {
    "$(Get-PjpdRegisterArguments -JsonDispatcher $true) / $(Get-PjpdRegisterArguments -JsonDispatcher $false)"
}
Test-Case 'Get-PjpdShortcutKind: ok / missing / other' 'ok ok missing other other' {
    Get-PjpdShortcutKind -Exists $true -LinkTarget $AppExe -Exe $AppExe
    Get-PjpdShortcutKind -Exists $true -LinkTarget $AppExe.ToUpperInvariant() -Exe $AppExe
    Get-PjpdShortcutKind -Exists $false -LinkTarget '' -Exe $AppExe
    Get-PjpdShortcutKind -Exists $true -LinkTarget 'C:\other\pjpd-app.exe' -Exe $AppExe
    Get-PjpdShortcutKind -Exists $true -LinkTarget '' -Exe $AppExe
}
Test-Case 'Test-PjpdRegistrationMatch: .pjpdjson と --json-dispatcher の検証' 'True True True False False False False' {
    $regBoth = [pscustomobject]@{ PjpdJsonProgId = 'pJPD.Diagram'; DiagramCommand = "`"$AppExe`" `"%1`""; DispatcherCommand = "`"$OpenExe`" `"%1`"" }
    $regCoreOnly = [pscustomobject]@{ PjpdJsonProgId = 'pJPD.Diagram'; DiagramCommand = "`"$AppExe`" `"%1`""; DispatcherCommand = '' }
    $regOtherDir = [pscustomobject]@{ PjpdJsonProgId = 'pJPD.Diagram'; DiagramCommand = '"C:\other\pjpd-app.exe" "%1"'; DispatcherCommand = '"C:\other\pjpd-open.exe" "%1"' }
    $regSlash = [pscustomobject]@{ PjpdJsonProgId = 'pJPD.Diagram'; DiagramCommand = '"/tmp/pJPD/pjpd-app.exe" "%1"'; DispatcherCommand = '"/tmp/pJPD/pjpd-open.exe" "%1"' }
    Test-PjpdRegistrationMatch -Registration $regBoth -InstallDir $Dir -JsonDispatcher $true
    Test-PjpdRegistrationMatch -Registration $regCoreOnly -InstallDir $Dir -JsonDispatcher $false
    Test-PjpdRegistrationMatch -Registration $regSlash -InstallDir '/tmp/pJPD' -JsonDispatcher $true
    Test-PjpdRegistrationMatch -Registration $regCoreOnly -InstallDir $Dir -JsonDispatcher $true
    Test-PjpdRegistrationMatch -Registration $regOtherDir -InstallDir $Dir -JsonDispatcher $true
    Test-PjpdRegistrationMatch -Registration ([pscustomobject]@{ PjpdJsonProgId = ''; DiagramCommand = "`"$AppExe`""; DispatcherCommand = "`"$OpenExe`"" }) -InstallDir $Dir -JsonDispatcher $true
    Test-PjpdRegistrationMatch -Registration $null -InstallDir $Dir -JsonDispatcher $true
}

# Get-PjpdPlan 全マトリクス
Test-Case 'Plan (msi): install / migrate / none / 4 要素版一致 / change 各種' 'install migrate none none change change change change change' {
    Get-PjpdPlan -Exists $false -Installed '' -Target $V -Method 'msi'
    Get-PjpdPlan -Exists $true -Installed $V -Target $V -Method 'msi'
    Get-PjpdPlan -Exists $true -Installed $V -Target $V -Method 'msi' -MsiReg (New-MsiReg) -JsonDispatcher $true
    Get-PjpdPlan -Exists $true -Installed $V -Target $V -Method 'msi' -MsiReg (New-MsiReg -Ver "$V.0") -JsonDispatcher $true
    Get-PjpdPlan -Exists $true -Installed $Older -Target $V -Method 'msi' -MsiReg (New-MsiReg) -JsonDispatcher $true
    Get-PjpdPlan -Exists $true -Installed $V -Target $V -Method 'msi' -MsiReg (New-MsiReg -Ver $Older) -JsonDispatcher $true
    Get-PjpdPlan -Exists $true -Installed $V -Target $V -Method 'msi' -MsiReg (New-MsiReg -JsonDisp $false) -JsonDispatcher $true
    Get-PjpdPlan -Exists $false -Installed '' -Target $V -Method 'msi' -MsiReg (New-MsiReg) -JsonDispatcher $true
    Get-PjpdPlan -Exists $true -Installed $V -Target $V -Method 'msi' -OtherMsiReg (New-MsiReg -RegDir 'C:\other\pJPD') -JsonDispatcher $true
}
Test-Case 'Plan (zip): install / none / change (版ズレ・MSI あり・他所 MSI あり)' 'install none change change change' {
    Get-PjpdPlan -Exists $false -Installed '' -Target $V -Method 'zip'
    Get-PjpdPlan -Exists $true -Installed $V -Target $V -Method 'zip'
    Get-PjpdPlan -Exists $true -Installed $Older -Target $V -Method 'zip'
    Get-PjpdPlan -Exists $true -Installed $V -Target $V -Method 'zip' -MsiReg (New-MsiReg)
    Get-PjpdPlan -Exists $false -Installed '' -Target $V -Method 'zip' -OtherMsiReg (New-MsiReg -RegDir 'C:\other\pJPD')
}

# Test-PjpdBusyPath・Test-PjpdLeftoverName
Test-Case 'Test-PjpdBusyPath: 置き場所の pjpd-app.exe・pjpd-open.exe・パス不明は True、他所と前方一致名は False' 'True True True False False' {
    Test-PjpdBusyPath -Path $AppExe -InstallDir $Dir
    Test-PjpdBusyPath -Path $OpenExe.ToUpperInvariant() -InstallDir "$Dir\"
    Test-PjpdBusyPath -Path '' -InstallDir $Dir
    Test-PjpdBusyPath -Path 'C:\Downloads\pjpd-app.exe' -InstallDir $Dir
    Test-PjpdBusyPath -Path 'C:\Users\u\AppData\Local\Programs\pJPD-dev\pjpd-app.exe' -InstallDir $Dir
}
Test-Case 'Test-PjpdLeftoverName: download・new・old・msi は True、本体と別名は False' 'True True True True False False' {
    Test-PjpdLeftoverName -Name 'pJPD.download-123.msi' -Leaf 'pJPD'
    Test-PjpdLeftoverName -Name 'pJPD.new-123' -Leaf 'pJPD'
    Test-PjpdLeftoverName -Name 'pJPD.old-123' -Leaf 'pJPD'
    Test-PjpdLeftoverName -Name 'pJPD.msi-123.log' -Leaf 'pJPD'
    Test-PjpdLeftoverName -Name 'pJPD' -Leaf 'pJPD'
    Test-PjpdLeftoverName -Name 'pJPD-dev.old-1' -Leaf 'pJPD'
}

# Get-PjpdExitCode・Get-PjpdFixCommand
function New-State {
    param([hashtable]$Change = @{})
    $s = [ordered]@{
        Exists = $true; Tree = $TreeV; Installed = $V; Method = 'msi'; JsonDispatcher = $true
        MsiReg = (New-MsiReg); OtherMsiReg = $null; Plan = 'none'; Direction = 'same'; BusyCount = 0
        ShortcutInScope = $false; ShortcutKind = 'ok'; ShortcutTarget = $AppExe
        RegistrationInScope = $false; RegistrationMatch = $true
    }
    foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
    [pscustomobject]$s
}
Test-Case 'Get-PjpdExitCode: install=3・none=0・change/migrate=1・zip のショートカット/関連付け不一致=1' '3 0 1 1 0 1 1' {
    Get-PjpdExitCode -State (New-State @{ Plan = 'install'; Exists = $false; MsiReg = $null })
    Get-PjpdExitCode -State (New-State)
    Get-PjpdExitCode -State (New-State @{ Plan = 'change' })
    Get-PjpdExitCode -State (New-State @{ Plan = 'migrate'; MsiReg = $null })
    Get-PjpdExitCode -State (New-State @{ Method = 'zip'; MsiReg = $null; ShortcutInScope = $true; ShortcutKind = 'ok'; RegistrationInScope = $true; RegistrationMatch = $true })
    Get-PjpdExitCode -State (New-State @{ Method = 'zip'; MsiReg = $null; ShortcutInScope = $true; ShortcutKind = 'missing' })
    Get-PjpdExitCode -State (New-State @{ Method = 'zip'; MsiReg = $null; RegistrationInScope = $true; RegistrationMatch = $false })
}
Test-Case 'Get-PjpdFixCommand: 既定と違う引数だけ添える' 'Install-Pjpd | Install-Pjpd -Method zip | Install-Pjpd -JsonDispatcher $false | Install-Pjpd -Method zip -JsonDispatcher $false' {
    @(
        (Get-PjpdFixCommand -Method 'msi' -JsonDispatcher $true),
        (Get-PjpdFixCommand -Method 'zip' -JsonDispatcher $true),
        (Get-PjpdFixCommand -Method 'msi' -JsonDispatcher $false),
        (Get-PjpdFixCommand -Method 'zip' -JsonDispatcher $false)
    ) -join ' | '
}

# Format-PjpdState
function Get-Rows { param($State) @(Format-PjpdState -State $State -Target $V -InstallDir $Dir) }
Test-Case 'Format: 揃っていれば ⚠ 無しの 4 行で見出しは pJPD (GitHub の Release、...)' "0 4 pJPD (GitHub の Release、$Dir)" {
    $rows = Get-Rows (New-State)
    @($rows | Where-Object { $_.Warn }).Count
    $rows.Count
    $rows[0].Text
}
Test-Case 'Format: 揃っている MSI (JsonDispatcher=$true) の導入方式' '  導入方式         : msi (PATH・スタートメニュー・.json ディスパッチャ)' { (Get-Rows (New-State))[1].Text }
Test-Case 'Format: 未導入は ⚠ 入れる' "⚠ 固定した版       : $V → 入れる" { (Get-Rows (New-State @{ Exists = $false; Installed = $null; MsiReg = $null; Plan = 'install'; Direction = 'unknown' }))[3].Text }
Test-Case 'Format: zip から MSI への移行は ⚠ 自動移行' '⚠ 導入方式         : zip → msi (PATH・スタートメニュー・.json ディスパッチャ) (自動移行)' { (Get-Rows (New-State @{ MsiReg = $null; Plan = 'migrate' }))[1].Text }
Test-Case 'Format: JsonDispatcher の Feature 変更は ⚠ Feature 変更' '⚠ 導入方式         : msi (PATH・スタートメニュー) → msi (PATH・スタートメニュー・.json ディスパッチャ) (Feature 変更)' {
    (Get-Rows (New-State @{ MsiReg = (New-MsiReg -JsonDisp $false); Plan = 'change' }))[1].Text
}
Test-Case 'Format: 入れ替え時に動いているプロセスがあれば ※ で知らせる' '※ pjpd-app.exe / pjpd-open.exe が 2 個動いている。入れ替えるには、pJPD の窓を閉じてから打ち直す (このスクリプトは止めない)' {
    (Get-Rows (New-State @{ Installed = $Older; Plan = 'change'; Direction = 'up'; BusyCount = 2 }))[-1].Text
}
Test-Case 'Format: zip モードでショートカットと関連付けが行に出る' '⚠ スタートメニュー : 無し → 作る | ⚠ 拡張子関連付け   : 未登録または不一致 → pjpd.exe register で揃える (.pjpdjson と .json ディスパッチャ)' {
    $rows = Get-Rows (New-State @{ Method = 'zip'; MsiReg = $null; ShortcutInScope = $true; ShortcutKind = 'missing'; RegistrationInScope = $true; RegistrationMatch = $false })
    "$($rows[4].Text) | $($rows[5].Text)"
}

# ---------------------------------------------------------------------------
# 一時ディレクトリでの IO (本物のファイル・Tree ハッシュ・zip 展開)
# ---------------------------------------------------------------------------

$work = Join-Path ([IO.Path]::GetTempPath()) "install-pjpd-tests-$PID"
New-Item -ItemType Directory -Force -Path $work | Out-Null

try {
    $treeDir = Join-Path $work 'tree-sample'
    Write-TestFile -Path (Join-Path $treeDir 'README.md') -Text "readme`n"
    Write-TestFile -Path (Join-Path $treeDir 'examples/a.pjpdjson') -Text "{}`n"
    Write-TestFile -Path (Join-Path $treeDir 'pjpd-app.exe') -Text "app-v1"
    $wantTree = Get-TestTree @(
        @('README.md', "readme`n"),
        @('examples/a.pjpdjson', "{}`n"),
        @('pjpd-app.exe', 'app-v1')
    )
    Test-Case 'Get-PjpdTreeHash: 実ディレクトリの Tree ハッシュを正しく算出する' $wantTree { Get-PjpdTreeHash -Dir $treeDir }
    Test-Case 'Get-PjpdTreeHash: 存在しないディレクトリは $null' 'True' { $null -eq (Get-PjpdTreeHash -Dir (Join-Path $work 'missing')) }

    # ---------------------------------------------------------------------------
    # Invoke-InstallPjpd の流れテスト (副作用関数を偽物に差し替え。実レジストリ・実 LOCALAPPDATA には一切触れない)
    # ---------------------------------------------------------------------------

    $FilesV1 = @(
        @('README.md', "pjpd 0.1.0`n"),
        @('examples/demo.pjpdjson', "{}`n"),
        @('pjpd-app.exe', 'app-0.1.0'),
        @('pjpd-open.exe', 'open-0.1.0'),
        @('pjpd.exe', 'cli-0.1.0')
    )
    $FilesOld = @(
        @('README.md', "pjpd 0.0.9`n"),
        @('examples/demo.pjpdjson', "{}`n"),
        @('pjpd-app.exe', 'app-0.0.9'),
        @('pjpd-open.exe', 'open-0.0.9'),
        @('pjpd.exe', 'cli-0.0.9')
    )
    $TreeV1 = Get-TestTree $FilesV1
    $TreeOldF = Get-TestTree $FilesOld

    # 偽の zip を本物の ZipFile で作る
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    function New-FakeZip {
        param([string]$ZipFile, [object[]]$Files, [string]$RootName = 'pjpd-windows-x86_64')
        $src = Join-Path $work ("zipsrc-" + [Guid]::NewGuid().ToString('N'))
        foreach ($f in $Files) {
            Write-TestFile -Path (Join-Path (Join-Path $src $RootName) $f[0]) -Text $f[1]
        }
        [IO.Compression.ZipFile]::CreateFromDirectory($src, $ZipFile)
        Remove-Item -LiteralPath $src -Recurse -Force
        Get-TestSha256 ([IO.File]::ReadAllBytes($ZipFile))
    }

    $ZipV1Path = Join-Path $work 'fake-v1.zip'
    $ZipV1Hash = New-FakeZip -ZipFile $ZipV1Path -Files $FilesV1
    $ZipBadContentPath = Join-Path $work 'fake-bad-tree.zip'
    $ZipBadContentHash = New-FakeZip -ZipFile $ZipBadContentPath -Files $FilesOld
    $MsiV1Bytes = [Text.Encoding]::UTF8.GetBytes('fake-msi-0.1.0')
    $MsiV1Hash = Get-TestSha256 $MsiV1Bytes
    $MsiBadBytes = [Text.Encoding]::UTF8.GetBytes('tampered-msi')

    $FlowLocal = Join-Path $work 'fake-local'
    $FlowDir = Join-Path $FlowLocal 'Programs\pJPD'
    $FlowShortcutDir = Join-Path $work 'fake-startmenu'
    $FlowLnk = Join-Path $FlowShortcutDir 'pJPD.lnk'

    $script:MockReleases = [ordered]@{
        '0.0.9' = @{ Msi = ('9' * 64); Zip = ('8' * 64); Tree = $TreeOldF }
        '0.1.0' = @{ Msi = $MsiV1Hash; Zip = $ZipV1Hash; Tree = $TreeV1 }
    }
    $script:MockMsiReg = $null
    $script:MockBusy = @()
    $script:MockReg = $null
    $script:MockIsDefaultDir = $true
    $script:MockIsWindows = $true
    $script:MockMsiExitCode = 0
    $script:MockMsiPostFiles = $FilesV1
    $script:MockMsiPostReg = $null
    $script:MockDownloadMode = 'ok'
    $script:MockCliExitCode = 0
    $script:MsiCalls = [System.Collections.Generic.List[string]]::new()
    $script:CliCalls = [System.Collections.Generic.List[string]]::new()
    $script:DownloadCalls = [System.Collections.Generic.List[string]]::new()
    $script:ShortcutWrites = 0

    function Get-PjpdReleases { $script:MockReleases }
    function Test-PjpdWindows { $script:MockIsWindows }
    function Test-PjpdDefaultInstallDir { param([string]$InstallDir) $script:MockIsDefaultDir }
    function Get-PjpdMsiRegistration { $script:MockMsiReg }
    function Get-PjpdBusyProcess { param([string]$InstallDir) @($script:MockBusy) }
    function Get-PjpdRegistration { $script:MockReg }
    function Get-PjpdShortcutTarget { param([string]$Path) [IO.File]::ReadAllText($Path) }
    function New-PjpdShortcut {
        param([string]$Path, [string]$Target)
        $script:ShortcutWrites++
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path) | Out-Null
        [IO.File]::WriteAllText($Path, $Target)
    }
    function Invoke-PjpdDownload {
        param([string]$Url, [string]$OutFile)
        $script:DownloadCalls.Add($Url)
        if ($script:MockDownloadMode -eq 'throw') { throw 'network down' }
        if ($Url.EndsWith('.msi')) {
            if ($script:MockDownloadMode -eq 'bad-hash') {
                [IO.File]::WriteAllBytes($OutFile, $MsiBadBytes)
            } else {
                [IO.File]::WriteAllBytes($OutFile, $MsiV1Bytes)
            }
        } else {
            if ($script:MockDownloadMode -eq 'bad-hash') {
                [IO.File]::WriteAllBytes($OutFile, $MsiBadBytes)
            } elseif ($script:MockDownloadMode -eq 'bad-tree') {
                [IO.File]::Copy($ZipBadContentPath, $OutFile, $true)
            } else {
                [IO.File]::Copy($ZipV1Path, $OutFile, $true)
            }
        }
    }
    function Invoke-PjpdMsiExec {
        param([string[]]$Arguments)
        $joined = $Arguments -join ' '
        $script:MsiCalls.Add($joined)
        if ($Arguments[0] -eq '/x') {
            $script:MockMsiReg = $null
            return [pscustomobject]@{ Code = 0; Failure = '' }
        }
        if ($script:MockMsiExitCode -ne 0) {
            return [pscustomobject]@{ Code = $script:MockMsiExitCode; Failure = '' }
        }
        foreach ($f in $script:MockMsiPostFiles) {
            Write-TestFile -Path (Join-Path $FlowDir $f[0]) -Text $f[1]
        }
        $script:MockMsiReg = $script:MockMsiPostReg
        [pscustomobject]@{ Code = 0; Failure = '' }
    }
    function Invoke-PjpdCli {
        param([string]$Exe, [string[]]$Arguments)
        $script:CliCalls.Add("$Exe|$($Arguments -join ' ')")
        if ($script:MockCliExitCode -eq 0) {
            $hasDisp = ($Arguments -contains '--json-dispatcher')
            $script:MockReg = [pscustomobject]@{
                PjpdJsonProgId    = 'pJPD.Diagram'
                DiagramCommand    = "`"$(Join-Path $FlowDir 'pjpd-app.exe')`" `"%1`""
                DispatcherCommand = $(if ($hasDisp) { "`"$(Join-Path $FlowDir 'pjpd-open.exe')`" `"%1`"" } else { '' })
            }
        }
        [pscustomobject]@{ Code = $script:MockCliExitCode; Lines = @('registered'); Failure = '' }
    }

    function Reset-Flow {
        Remove-Item -LiteralPath $FlowLocal, $FlowShortcutDir -Recurse -Force -ErrorAction SilentlyContinue
        $script:MockMsiReg = $null
        $script:MockBusy = @()
        $script:MockReg = $null
        $script:MockIsDefaultDir = $true
        $script:MockIsWindows = $true
        $script:MockMsiExitCode = 0
        $script:MockMsiPostFiles = $FilesV1
        $script:MockMsiPostReg = [pscustomobject]@{
            ProductCode = $GuidA; Version = '0.1.0'; InstallDir = $FlowDir
            Core = $true; PathExe = $true; StartMenuShortcut = $true; JsonDispatcher = $true; DesktopShortcut = $false
        }
        $script:MockDownloadMode = 'ok'
        $script:MockCliExitCode = 0
        $script:MsiCalls.Clear()
        $script:CliCalls.Clear()
        $script:DownloadCalls.Clear()
        $script:ShortcutWrites = 0
    }

    # 1. 未導入の -Check は 3 (ネットワーク不使用)
    Reset-Flow
    Test-Case '流れ (MSI): 未導入の -Check は終了コード 3 で落とさない' '3 0' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -Check -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $($script:DownloadCalls.Count)"
    }

    # 2. MSI 新規導入 (既定 JsonDispatcher=$true -> ADDLOCAL に JsonDispatcher を含む)
    Reset-Flow
    Test-Case '流れ (MSI): 新規導入で ADDLOCAL に JsonDispatcher が入り終了コード 0' '0 1 True' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $($script:MsiCalls.Count) $($script:MsiCalls[0] -like '*ADDLOCAL=Core,PathExe,StartMenuShortcut,JsonDispatcher*')"
    }

    # 3. MSI 新規導入 (JsonDispatcher=$false -> ADDLOCAL に JsonDispatcher を含まない)
    Reset-Flow
    $script:MockMsiPostReg.JsonDispatcher = $false
    Test-Case '流れ (MSI): JsonDispatcher=$false では ADDLOCAL に JsonDispatcher を含まない' '0 True' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $false
        "$code $($script:MsiCalls[0] -like '*ADDLOCAL=Core,PathExe,StartMenuShortcut *')"
    }

    # 4. MSI 揃っていれば -Check も本番も 0 で何も打たない
    Reset-Flow
    foreach ($f in $FilesV1) { Write-TestFile -Path (Join-Path $FlowDir $f[0]) -Text $f[1] }
    $script:MockMsiReg = $script:MockMsiPostReg
    Test-Case '流れ (MSI): 揃っていれば何も打たずに 0' '0 0 0' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $($script:DownloadCalls.Count) $($script:MsiCalls.Count)"
    }

    # 5. MSI -IfMissing は既導入 (版ズレ) なら -Check と同じく何も変えず 1
    Reset-Flow
    foreach ($f in $FilesOld) { Write-TestFile -Path (Join-Path $FlowDir $f[0]) -Text $f[1] }
    $script:MockMsiReg = [pscustomobject]@{ ProductCode = $GuidA; Version = '0.0.9'; InstallDir = $FlowDir; Core = $true; PathExe = $true; StartMenuShortcut = $true; JsonDispatcher = $true; DesktopShortcut = $false }
    Test-Case '流れ (MSI): -IfMissing は既導入の版ズレで何も変えず 1' '1 0 0' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -IfMissing -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $($script:DownloadCalls.Count) $($script:MsiCalls.Count)"
    }

    # 6. MSI 古い版からのアップグレードは /x せず /i のみ (MajorUpgrade)
    Reset-Flow
    foreach ($f in $FilesOld) { Write-TestFile -Path (Join-Path $FlowDir $f[0]) -Text $f[1] }
    $script:MockMsiReg = [pscustomobject]@{ ProductCode = $GuidA; Version = '0.0.9'; InstallDir = $FlowDir; Core = $true; PathExe = $true; StartMenuShortcut = $true; JsonDispatcher = $true; DesktopShortcut = $false }
    Test-Case '流れ (MSI): 古い版からは /x せず MajorUpgrade (/i) 1 回で上げる' '0 1 True' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $($script:MsiCalls.Count) $($script:MsiCalls[0].StartsWith('/i '))"
    }

    # 7. MSI 同版の Feature 変更 (JsonDispatcher: false -> true) は先に /x してから /i
    Reset-Flow
    foreach ($f in $FilesV1) { Write-TestFile -Path (Join-Path $FlowDir $f[0]) -Text $f[1] }
    $script:MockMsiReg = [pscustomobject]@{ ProductCode = $GuidA; Version = '0.1.0'; InstallDir = $FlowDir; Core = $true; PathExe = $true; StartMenuShortcut = $true; JsonDispatcher = $false; DesktopShortcut = $false }
    Test-Case '流れ (MSI): 同版の Feature 変更は先に /x してから /i で入れる' '0 2 True True' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $($script:MsiCalls.Count) $($script:MsiCalls[0].StartsWith('/x ')) $($script:MsiCalls[1].StartsWith('/i '))"
    }

    # 8. MSI 失敗時のバックアップロールバック (旧 zip 中身が復元される)
    Reset-Flow
    foreach ($f in $FilesOld) { Write-TestFile -Path (Join-Path $FlowDir $f[0]) -Text $f[1] }
    $script:MockMsiExitCode = 1603
    Test-Case '流れ (MSI): 失敗時はバックアップから旧中身をロールバック復元する' "1 $TreeOldF" {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $(Get-PjpdTreeHash -Dir $FlowDir)"
    }

    # 9. MSI SHA-256 不一致では何も変えず 1
    Reset-Flow
    $script:MockDownloadMode = 'bad-hash'
    Test-Case '流れ (MSI): SHA-256 不一致では導入せず 1' '1 0 False' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $($script:MsiCalls.Count) $(Test-Path -LiteralPath $FlowDir)"
    }

    # 10. 入れ替え時に pjpd-app.exe / pjpd-open.exe が動いていれば止めずに中断 (1)
    Reset-Flow
    foreach ($f in $FilesOld) { Write-TestFile -Path (Join-Path $FlowDir $f[0]) -Text $f[1] }
    $script:MockBusy = @([pscustomobject]@{ Id = 9999; Path = (Join-Path $FlowDir 'pjpd-app.exe') })
    Test-Case '流れ (MSI): 入れ替え時に動いているプロセスがあれば落とさず中断 (1)' "1 0 $TreeOldF" {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'msi' -JsonDispatcher $true
        "$code $($script:DownloadCalls.Count) $(Get-PjpdTreeHash -Dir $FlowDir)"
    }

    # 11. ZIP 新規導入 (既定置き場所): Tree 検証 → 配置 → ショートカット → pjpd.exe register --json-dispatcher
    Reset-Flow
    Test-Case '流れ (zip): 新規導入で展開・ショートカット・pjpd.exe register --json-dispatcher が走り 0' "0 $TreeV1 1 1 True" {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'zip' -JsonDispatcher $true -ShortcutDir $FlowShortcutDir
        "$code $(Get-PjpdTreeHash -Dir $FlowDir) $($script:ShortcutWrites) $($script:CliCalls.Count) $($script:CliCalls[0] -like '*|register --json-dispatcher')"
    }

    # 12. ZIP 新規導入 (JsonDispatcher=$false): pjpd.exe register (--json-dispatcher なし)
    Reset-Flow
    Test-Case '流れ (zip): JsonDispatcher=$false では pjpd.exe register のみ実行し 0' '0 1 True' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'zip' -JsonDispatcher $false -ShortcutDir $FlowShortcutDir
        "$code $($script:CliCalls.Count) $($script:CliCalls[0].EndsWith('|register'))"
    }

    # 13. ZIP 既定でない置き場所では pjpd.exe register を呼ばない
    Reset-Flow
    $script:MockIsDefaultDir = $false
    Test-Case '流れ (zip): 既定でない置き場所では pjpd.exe register を実行しない' "0 $TreeV1 0 1" {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'zip' -JsonDispatcher $true -ShortcutDir $FlowShortcutDir
        "$code $(Get-PjpdTreeHash -Dir $FlowDir) $($script:CliCalls.Count) $($script:ShortcutWrites)"
    }

    # 14. MSI から ZIP への切り替え: 展開検証後に既存 MSI を /x してから置き換え
    Reset-Flow
    foreach ($f in $FilesV1) { Write-TestFile -Path (Join-Path $FlowDir $f[0]) -Text $f[1] }
    $script:MockMsiReg = $script:MockMsiPostReg
    Test-Case '流れ (zip): MSI から zip 切替で既存 MSI を /x してから配置し 0' '0 1 True 1' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'zip' -JsonDispatcher $true -ShortcutDir $FlowShortcutDir
        "$code $($script:MsiCalls.Count) $($script:MsiCalls[0].StartsWith('/x ')) $($script:CliCalls.Count)"
    }

    # 15. ZIP Tree 不一致では何も置かず 1
    Reset-Flow
    $script:MockReleases['0.1.0'].Zip = $ZipBadContentHash
    $script:MockDownloadMode = 'bad-tree'
    Test-Case '流れ (zip): 展開中身の Tree 不一致では置かずに 1' '1 False 0' {
        $code = Invoke-InstallPjpd -Version '0.1.0' -InstallDir $FlowDir -Method 'zip' -JsonDispatcher $true -ShortcutDir $FlowShortcutDir
        "$code $(Test-Path -LiteralPath $FlowDir) $($script:CliCalls.Count)"
    }

    # 16. 未知の版は終了コード 2
    Reset-Flow
    Test-Case '流れ: 表に無い版は終了コード 2' 2 {
        Invoke-InstallPjpd -Version '9.9.9' -Check -InstallDir $FlowDir
    }
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) failed"
    exit 1
}
Write-Host 'all passed'
exit 0
