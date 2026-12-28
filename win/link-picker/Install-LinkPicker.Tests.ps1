# win/link-picker/Install-LinkPicker.ps1 のテスト。Pester は使わない (Install-AskReason.Tests.ps1 と同じ作り)。
# 副作用の無い関数と、ファイルに触る関数 (exe の SHA-256・zip を展開する・置き場所の入れ替え) を一時ディレクトリで、ネットワークと Windows に
# 触る関数 (落とす・msiexec・MSI の登録・link-picker.exe・動いているプロセス) を偽物に差し替えた流れで確かめる。落とす・msiexec・
# link-picker.exe の本物の部分は、Windows の CI (Test-InstallLinkPicker.ps1。workflow の link-picker-msi) が runner のユーザーに入れて確かめる。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/link-picker/Install-LinkPicker.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$ScriptPath = Join-Path $PSScriptRoot 'Install-LinkPicker.ps1'

# dot-source すると関数だけを読み、本体は走らない (Install-LinkPicker.ps1 の末尾)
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

function Write-TestFile {
    param([string]$Path, [string]$Text)
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path) | Out-Null
    [IO.File]::WriteAllBytes($Path, [Text.Encoding]::UTF8.GetBytes($Text))
}

$Dir = 'C:\Users\u\AppData\Local\Programs\link-picker'

# ---------------------------------------------------------------------------
# 表と落とす先
# ---------------------------------------------------------------------------

# Get-LinkPickerReleases: 版ごとの MSI と zip の SHA-256 (Release の .sha256 の中身)、中の link-picker.exe の SHA-256、MSI の ProductCode
Test-Case '0.1.0 の Msi は Release の link-picker-windows-x64.msi.sha256 と同じ値' 'a6e9931030722cdc32e3ca083f71eb0c699d26a0cd6c889549fb41988df50c73' { (Get-LinkPickerReleases)['0.1.0'].Msi }
Test-Case '0.1.0 の Zip は Release の link-picker-windows-x64.zip.sha256 と同じ値' '13b7ac59320879bd581407676319b6ae96a60e3c95ed46dbc5cfce38d8d6805d' { (Get-LinkPickerReleases)['0.1.0'].Zip }
Test-Case '0.1.0 の Exe は zip と MSI の中の link-picker.exe の値' '110d139eff529229e37f895bb052c81ba0c32185b16cbcd199a5f47f433d01e6' { (Get-LinkPickerReleases)['0.1.0'].Exe }
Test-Case '0.1.0 の ProductCode は Release の MSI の値' '{8EDF0C67-8F9F-4B17-895E-14AC633E5D3E}' { (Get-LinkPickerReleases)['0.1.0'].ProductCode }
Test-Case '0.1.2 の Msi は Release の link-picker-windows-x64.msi.sha256 と同じ値' '508475b89972631b32e4a6afa153211146e328d72936b4b4bb35fc7749ccd491' { (Get-LinkPickerReleases)['0.1.2'].Msi }
Test-Case '0.1.2 の Zip は Release の link-picker-windows-x64.zip.sha256 と同じ値' '152770d86b631173f7e3a40bb6c713110ff2203e2a1980860b35a58628cdac52' { (Get-LinkPickerReleases)['0.1.2'].Zip }
Test-Case '0.1.2 の Exe は zip と MSI の中の link-picker.exe の値' 'ddaf4e86611012d0ca63d67fce720a45c6d5473b0e050f369f8b9e204c4ca2c6' { (Get-LinkPickerReleases)['0.1.2'].Exe }
Test-Case '0.1.2 の ProductCode は Release の MSI の値' '{EA369A20-F47E-4D9A-9C0E-9F398390DB53}' { (Get-LinkPickerReleases)['0.1.2'].ProductCode }
Test-Case '0.1.3 の Msi は Release の link-picker-windows-x64.msi.sha256 と同じ値' '54ac8d87c6e101be1c412e7f39b479f0027fc002d0440d9000d48debe4ebcd86' { (Get-LinkPickerReleases)['0.1.3'].Msi }
Test-Case '0.1.3 の Zip は Release の link-picker-windows-x64.zip.sha256 と同じ値' '5632315d1f2a785a0fe9efa339c0281e706ae665068664640a0d2e32ef1aac21' { (Get-LinkPickerReleases)['0.1.3'].Zip }
Test-Case '0.1.3 の Exe は zip と MSI の中の link-picker.exe の値' '8325e4a468fed577924f903c0aae23b5fa46143821c67a3b77348518f3a13c62' { (Get-LinkPickerReleases)['0.1.3'].Exe }
Test-Case '0.1.3 の ProductCode は Release の MSI の値' '{1BA47C68-6C18-4BCA-8F00-0255DAA8E5B1}' { (Get-LinkPickerReleases)['0.1.3'].ProductCode }
Test-Case '0.1.5 の Msi は Release の link-picker-windows-x64.msi.sha256 と同じ値' '4547392d24384db513970ac7a2e97b9c5b2303f1455c9b79e3db86ac9f0f0ee2' { (Get-LinkPickerReleases)['0.1.5'].Msi }
Test-Case '0.1.5 の Zip は Release の link-picker-windows-x64.zip.sha256 と同じ値' 'e8a330ef1d3ff05c9b6c5de8949fc2bd13b5e0d74bb38baa69c72e8dcae3fade' { (Get-LinkPickerReleases)['0.1.5'].Zip }
Test-Case '0.1.5 の Exe は zip と MSI の中の link-picker.exe の値' 'c1461c38a3b86c25ecb3744bc2cc4d80a72981419ffa240efda5dab1ddef4c99' { (Get-LinkPickerReleases)['0.1.5'].Exe }
Test-Case '0.1.5 の ProductCode は Release の MSI の値' '{3582EBEF-11EF-404F-B516-B2242C1ABD43}' { (Get-LinkPickerReleases)['0.1.5'].ProductCode }
Test-Case '0.1.6 の Msi は Release の link-picker-windows-x64.msi.sha256 と同じ値' '302ca2252bc7bdcf082e724e7c03753b892bcf2eb0c3e6e9239361d047334850' { (Get-LinkPickerReleases)['0.1.6'].Msi }
Test-Case '0.1.6 の Zip は Release の link-picker-windows-x64.zip.sha256 と同じ値' 'de8a2f1f50539b6e981ee6bf5432a7009b983f71258951f9f95547d497f4d8cb' { (Get-LinkPickerReleases)['0.1.6'].Zip }
Test-Case '0.1.6 の Exe は zip と MSI の中の link-picker.exe の値' '1640a7571610b19bb358dbd4cee4e41c26ef8e93ccf756a806a92f12c2c1cea4' { (Get-LinkPickerReleases)['0.1.6'].Exe }
Test-Case '0.1.6 の ProductCode は Release の MSI の値' '{24FD9362-2A7C-4A39-A27E-7862FB77D4B4}' { (Get-LinkPickerReleases)['0.1.6'].ProductCode }
Test-Case '表のどの版にも Msi・Zip・Exe・ProductCode がある' 0 { @((Get-LinkPickerReleases).Values | Where-Object { -not ($_.Msi -and $_.Zip -and $_.Exe -and $_.ProductCode) }).Count }
Test-Case '表の SHA-256 はどれも 64 桁の小文字の 16 進' 0 { @((Get-LinkPickerReleases).Values | ForEach-Object { $_.Msi; $_.Zip; $_.Exe } | Where-Object { "$_" -cnotmatch '^[0-9a-f]{64}$' }).Count }
Test-Case '表の ProductCode はどれも {大文字の GUID}' 0 { @((Get-LinkPickerReleases).Values | Where-Object { "$($_.ProductCode)" -cnotmatch '^\{[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}\}$' }).Count }
Test-Case '表の版はどれも X.Y.Z' 0 { @((Get-LinkPickerReleases).Keys | Where-Object { "$_" -notmatch '^\d+\.\d+\.\d+$' }).Count }

# -Version の既定値 (固定した版) が表にある。既定値は param の AST から読む (関数からは見えない)
function Get-DefaultVersion {
    Get-LinkPickerDefaultVersion
}
Test-Case '-Version の既定値は表にある (今は 0.1.6)' 'True 0.1.6' { (Get-LinkPickerReleases).Contains((Get-DefaultVersion)); Get-DefaultVersion }

Test-Case '版の Release の MSI と zip の URL' 'https://github.com/pollenjp/link-picker/releases/download/v0.1.0/link-picker-windows-x64.msi https://github.com/pollenjp/link-picker/releases/download/v0.1.0/link-picker-windows-x64.zip' {
    Get-LinkPickerDownloadUrl -Version '0.1.0' -Method 'msi'
    Get-LinkPickerDownloadUrl -Version '0.1.0' -Method 'zip'
}
Test-Case 'UpgradeCode は link-picker の installer/windows/link-picker.wxs の値' '{DFF64A84-6A35-4FC2-9346-A654E5EF2BAC}' { Get-LinkPickerUpgradeCode }

# ---------------------------------------------------------------------------
# 版を引く・比べる
# ---------------------------------------------------------------------------

$T = [ordered]@{
    '0.1.0' = @{ Msi = 'a' * 64; Zip = 'b' * 64; Exe = 'c' * 64; ProductCode = '{00000000-0000-0000-0000-000000000001}' }
    '0.2.0' = @{ Msi = 'd' * 64; Zip = 'e' * 64; Exe = 'f' * 64; ProductCode = '{00000000-0000-0000-0000-000000000002}' }
}
Test-Case 'exe の値から版を引く (大文字でも引ける)' '0.2.0 0.1.0' { Find-LinkPickerVersion -Releases $T -Exe ('f' * 64); Find-LinkPickerVersion -Releases $T -Exe ('C' * 64) }
Test-Case '表に無い exe・空の値なら空' '' { "$(Find-LinkPickerVersion -Releases $T -Exe ('9' * 64))$(Find-LinkPickerVersion -Releases $T -Exe '')" }
Test-Case 'SHA-256 が同じなら真 (大文字小文字は問わない)' 'True True' { Test-LinkPickerHashMatch -Expected ('a' * 64) -Actual ('a' * 64); Test-LinkPickerHashMatch -Expected ('a' * 64) -Actual ('A' * 64) }
Test-Case 'SHA-256 が違う・どちらかが空なら偽' 'False False False' {
    Test-LinkPickerHashMatch -Expected ('a' * 64) -Actual ('b' * 64)
    Test-LinkPickerHashMatch -Expected '' -Actual ('a' * 64)
    Test-LinkPickerHashMatch -Expected ('a' * 64) -Actual ''
}
Test-Case '4 要素の版を 3 要素に揃える (ほかはそのまま)' '0.1.0 0.1.1 0.1.0.1 abc' {
    ConvertTo-LinkPickerShortVersion -Version '0.1.0.0'
    ConvertTo-LinkPickerShortVersion -Version '0.1.1'
    ConvertTo-LinkPickerShortVersion -Version '0.1.0.1'
    ConvertTo-LinkPickerShortVersion -Version 'abc'
}
Test-Case '入れ替えの向き (0.10.0 は 0.9.0 より新しい・読めない版は unknown)' 'up down same unknown unknown' {
    Get-LinkPickerDirection -Installed '0.9.0' -Target '0.10.0'
    Get-LinkPickerDirection -Installed '0.3.0' -Target '0.2.0'
    Get-LinkPickerDirection -Installed '0.2.0' -Target '0.2.0'
    Get-LinkPickerDirection -Installed '' -Target '0.2.0'
    Get-LinkPickerDirection -Installed 'x' -Target '0.2.0'
}
$PC = '{8EDF0C67-8F9F-4B17-895E-14AC633E5D3E}'
Test-Case 'MajorUpgrade で上がれるのは、登録の版が古いときと、同じ版で ProductCode が違う (別の build の) とき' 'True True True' {
    Test-LinkPickerMsiUpgradable -Registered '0.0.9' -RegisteredCode '{A}' -Target '0.1.0' -TargetCode $PC
    Test-LinkPickerMsiUpgradable -Registered '0.0.9.0' -RegisteredCode $PC -Target '0.1.0' -TargetCode $PC
    Test-LinkPickerMsiUpgradable -Registered '0.1.0' -RegisteredCode '{11111111-2222-3333-4444-555555555555}' -Target '0.1.0' -TargetCode $PC
}
Test-Case '同じ build (ProductCode が同じ。大文字小文字は問わない)・新しい版・読めない版・ProductCode が分からない同じ版は外してから入れる' 'False False False False False False' {
    Test-LinkPickerMsiUpgradable -Registered '0.1.0' -RegisteredCode $PC -Target '0.1.0' -TargetCode $PC
    Test-LinkPickerMsiUpgradable -Registered '0.1.0.0' -RegisteredCode $PC.ToLowerInvariant() -Target '0.1.0' -TargetCode $PC
    Test-LinkPickerMsiUpgradable -Registered '0.2.0' -RegisteredCode '{A}' -Target '0.1.0' -TargetCode $PC
    Test-LinkPickerMsiUpgradable -Registered '' -RegisteredCode '{A}' -Target '0.1.0' -TargetCode $PC
    Test-LinkPickerMsiUpgradable -Registered 'x' -RegisteredCode '{A}' -Target '0.1.0' -TargetCode $PC
    Test-LinkPickerMsiUpgradable -Registered '0.1.0' -RegisteredCode '' -Target '0.1.0' -TargetCode $PC
}

# ---------------------------------------------------------------------------
# MSI の部品・引数・登録
# ---------------------------------------------------------------------------

Test-Case 'MSI の部品: 既定は MSI の既定と同じ 3 つで、選べば DesktopShortcut・UserPath を足す' 'Core,Registration,StartMenuShortcut Core,Registration,StartMenuShortcut,DesktopShortcut Core,Registration,StartMenuShortcut,UserPath Core,Registration,StartMenuShortcut,DesktopShortcut,UserPath' {
    (Get-LinkPickerMsiFeatures) -join ','
    (Get-LinkPickerMsiFeatures -DesktopShortcut $true) -join ','
    (Get-LinkPickerMsiFeatures -UserPath $true) -join ','
    (Get-LinkPickerMsiFeatures -DesktopShortcut $true -UserPath $true) -join ','
}
Test-Case 'msiexec の引数: 窓を出さずに置き場所と部品を渡し、空白を含むパスは二重引用符で囲む' '/i "C:\t d\a.msi" /qn /norestart INSTALLFOLDER="C:\Users\u v\Programs\link-picker" ADDLOCAL=Core,Registration,StartMenuShortcut,UserPath /l*v "C:\t d\a.log"' {
    (Get-LinkPickerMsiArguments -MsiPath 'C:\t d\a.msi' -InstallDir 'C:\Users\u v\Programs\link-picker\' -UserPath $true -LogPath 'C:\t d\a.log') -join ' '
}
Test-Case 'msiexec の引数: ログを渡さなければ /l*v を付けない' '/i "a.msi" /qn /norestart INSTALLFOLDER="C:\p" ADDLOCAL=Core,Registration,StartMenuShortcut' {
    (Get-LinkPickerMsiArguments -MsiPath 'a.msi' -InstallDir 'C:\p') -join ' '
}
Test-Case 'MSI の登録の置き場所の一致 (末尾の区切りと大文字小文字は問わない・空は一致しない)' 'True True False False' {
    Test-LinkPickerMsiPathMatch -RegisteredDir "$Dir\" -InstallDir $Dir
    Test-LinkPickerMsiPathMatch -RegisteredDir $Dir.ToUpperInvariant() -InstallDir $Dir
    Test-LinkPickerMsiPathMatch -RegisteredDir 'C:\other\link-picker' -InstallDir $Dir
    Test-LinkPickerMsiPathMatch -RegisteredDir '' -InstallDir $Dir
}

$GuidA = '{11111111-2222-3333-4444-555555555555}'
function New-UninstallProps {
    param([string]$Name = 'Link Picker', [string]$Publisher = 'pollenjp', $Wi = 1, [string]$Uninstall = '', [string]$Ver = '0.1.0')
    [pscustomobject]@{ DisplayName = $Name; Publisher = $Publisher; WindowsInstaller = $Wi; UninstallString = $Uninstall; DisplayVersion = $Ver }
}
Test-Case 'Uninstall の情報: キーの名前が {GUID} ならそれを ProductCode にする' "$GuidA 0.1.0" {
    $e = ConvertFrom-LinkPickerUninstallEntry -KeyName $GuidA.ToLowerInvariant() -Props (New-UninstallProps)
    "$($e.ProductCode) $($e.Version)"
}
Test-Case 'Uninstall の情報: 詰めた GUID のキーなら UninstallString から取る' $GuidA {
    (ConvertFrom-LinkPickerUninstallEntry -KeyName 'ABCDEF' -Props (New-UninstallProps -Uninstall "MsiExec.exe /X$GuidA")).ProductCode
}
Test-Case 'Uninstall の情報: ほかの製品・MSI でない・ProductCode の取れないものは $null' 'True True True True' {
    $null -eq (ConvertFrom-LinkPickerUninstallEntry -KeyName $GuidA -Props (New-UninstallProps -Name 'link-picker'))
    $null -eq (ConvertFrom-LinkPickerUninstallEntry -KeyName $GuidA -Props (New-UninstallProps -Publisher 'someone'))
    $null -eq (ConvertFrom-LinkPickerUninstallEntry -KeyName $GuidA -Props (New-UninstallProps -Wi 0))
    $null -eq (ConvertFrom-LinkPickerUninstallEntry -KeyName 'ABCDEF' -Props (New-UninstallProps))
}
Test-Case 'MSI の登録: 製品と HKCU\Software\pollenjp\link-picker の印から作る (置き場所の末尾の区切りは落とす)' "$GuidA 0.1.0 $Dir True True False True" {
    $r = ConvertTo-LinkPickerMsiRegistration -Product ([pscustomobject]@{ ProductCode = $GuidA; Version = '0.1.0' }) -App ([pscustomobject]@{ InstallDir = "$Dir\"; Registration = 1; StartMenuShortcut = 1; UserPath = 1 })
    "$($r.ProductCode) $($r.Version) $($r.InstallDir) $($r.Registration) $($r.StartMenuShortcut) $($r.DesktopShortcut) $($r.UserPath)"
}
Test-Case 'MSI の登録: 印が無ければ部品は入っていない・置き場所は空・製品が無ければ $null' 'False False True True' {
    $r = ConvertTo-LinkPickerMsiRegistration -Product ([pscustomobject]@{ ProductCode = $GuidA; Version = '0.1.0' }) -App $null
    $r.Registration
    $r.StartMenuShortcut
    $null -eq $r.InstallDir
    $null -eq (ConvertTo-LinkPickerMsiRegistration -Product $null -App $null)
}
Test-Case 'Windows でなければ (Linux の pwsh) MSI の登録を読まない ($null)' 'True' {
    function Test-LinkPickerWindows { $false }
    $null -eq (Get-LinkPickerMsiRegistration)
}

function New-MsiReg {
    param([string]$Ver = '0.1.0', [string]$RegDir = $Dir, [string]$Code = $PC, [bool]$Registration = $true, [bool]$StartMenu = $true, [bool]$Desktop = $false, [bool]$PathEntry = $false)
    [pscustomobject]@{ ProductCode = $Code; Version = $Ver; InstallDir = $RegDir; Registration = $Registration; StartMenuShortcut = $StartMenu; DesktopShortcut = $Desktop; UserPath = $PathEntry }
}
Test-Case '部品の一致: 登録とスタートメニューがあり、デスクトップと PATH が望みどおりなら真' 'True True False False False False' {
    Test-LinkPickerMsiFeaturesMatch -MsiReg (New-MsiReg)
    Test-LinkPickerMsiFeaturesMatch -MsiReg (New-MsiReg -Desktop $true -PathEntry $true) -DesktopShortcut $true -UserPath $true
    Test-LinkPickerMsiFeaturesMatch -MsiReg (New-MsiReg -Registration $false)
    Test-LinkPickerMsiFeaturesMatch -MsiReg (New-MsiReg -StartMenu $false)
    Test-LinkPickerMsiFeaturesMatch -MsiReg (New-MsiReg -Desktop $true)
    Test-LinkPickerMsiFeaturesMatch -MsiReg (New-MsiReg) -UserPath $true
}

# ---------------------------------------------------------------------------
# することと終了コード
# ---------------------------------------------------------------------------

$R = '0.1.0'
Test-Case 'msi: 置き場所の exe も登録も無ければ install' 'install' { Get-LinkPickerPlan -Exists $false -Installed '' -Target $R }
Test-Case 'msi: exe があって登録が無ければ migrate (zip の install で置いたものなど)' 'migrate migrate' {
    Get-LinkPickerPlan -Exists $true -Installed '' -Target $R
    Get-LinkPickerPlan -Exists $true -Installed $R -Target $R
}
Test-Case 'msi: 登録だけ・exe が表と違う・登録の版が違う・部品が違う・別の置き場所の登録は change' 'change change change change change change' {
    Get-LinkPickerPlan -Exists $false -Installed '' -Target $R -MsiReg (New-MsiReg)
    Get-LinkPickerPlan -Exists $true -Installed '' -Target $R -MsiReg (New-MsiReg)
    Get-LinkPickerPlan -Exists $true -Installed $R -Target $R -MsiReg (New-MsiReg -Ver '0.0.9')
    Get-LinkPickerPlan -Exists $true -Installed $R -Target $R -MsiReg (New-MsiReg) -UserPath $true
    Get-LinkPickerPlan -Exists $false -Installed '' -Target $R -OtherMsiReg (New-MsiReg -RegDir 'C:\other\link-picker')
    Get-LinkPickerPlan -Exists $true -Installed $R -Target $R -OtherMsiReg (New-MsiReg -RegDir 'C:\other\link-picker')
}
Test-Case 'msi: exe と登録の版が固定した版で部品も揃えば none (ProductCode は問わない。同じ中身の別の build は入れ直さない)' 'none none' {
    Get-LinkPickerPlan -Exists $true -Installed $R -Target $R -MsiReg (New-MsiReg)
    Get-LinkPickerPlan -Exists $true -Installed $R -Target $R -MsiReg (New-MsiReg -Code $GuidA)
}
Test-Case 'zip: 入っていなければ install・MSI の登録があれば change (切り替え)・exe が違えば change・揃えば none' 'install change change change none' {
    Get-LinkPickerPlan -Method 'zip' -Exists $false -Installed '' -Target $R
    Get-LinkPickerPlan -Method 'zip' -Exists $true -Installed $R -Target $R -MsiReg (New-MsiReg)
    Get-LinkPickerPlan -Method 'zip' -Exists $false -Installed '' -Target $R -OtherMsiReg (New-MsiReg -RegDir 'C:\other\link-picker')
    Get-LinkPickerPlan -Method 'zip' -Exists $true -Installed '' -Target $R
    Get-LinkPickerPlan -Method 'zip' -Exists $true -Installed $R -Target $R
}
Test-Case '終了コード: install は 3・none は 0 (確かめられないだけなら 0)・登録か既定のブラウザが違えば 1・ほかは 1' '3 0 0 0 1 1 1' {
    Get-LinkPickerExitCode -State ([pscustomobject]@{ Plan = 'install' })
    Get-LinkPickerExitCode -State ([pscustomobject]@{ Plan = 'none' })
    Get-LinkPickerExitCode -State ([pscustomobject]@{ Plan = 'none' }) -Shell ([pscustomobject]@{ Status = 'same' })
    Get-LinkPickerExitCode -State ([pscustomobject]@{ Plan = 'none' }) -Shell ([pscustomobject]@{ Status = 'unknown' })
    Get-LinkPickerExitCode -State ([pscustomobject]@{ Plan = 'none' }) -Shell ([pscustomobject]@{ Status = 'different' })
    Get-LinkPickerExitCode -State ([pscustomobject]@{ Plan = 'change' })
    Get-LinkPickerExitCode -State ([pscustomobject]@{ Plan = 'migrate' })
}
Test-Case '置き場所の link-picker.exe は邪魔・ほかの場所は邪魔でない・パスが読めなければ邪魔' 'True False False True' {
    Test-LinkPickerBusyPath -Path "$Dir\link-picker.exe" -InstallDir $Dir
    Test-LinkPickerBusyPath -Path 'C:\other\link-picker.exe' -InstallDir $Dir
    Test-LinkPickerBusyPath -Path "$Dir-old\link-picker.exe" -InstallDir $Dir
    Test-LinkPickerBusyPath -Path '' -InstallDir $Dir
}
Test-Case '前の実行の途中の物の名前 (download・new・old・msi)' 'True True True True False False' {
    Test-LinkPickerLeftoverName -Name 'link-picker.download-12.msi' -Leaf 'link-picker'
    Test-LinkPickerLeftoverName -Name 'link-picker.new-12' -Leaf 'link-picker'
    Test-LinkPickerLeftoverName -Name 'link-picker.old-12' -Leaf 'link-picker'
    Test-LinkPickerLeftoverName -Name 'link-picker.msi-12.log' -Leaf 'link-picker'
    Test-LinkPickerLeftoverName -Name 'link-picker' -Leaf 'link-picker'
    Test-LinkPickerLeftoverName -Name 'ask-reason.old-12' -Leaf 'link-picker'
}
Test-Case 'zip の置き場所は <フォルダー>\Programs\link-picker の形 (大文字小文字は問わない)' 'True True False False' {
    Test-LinkPickerZipInstallDir -InstallDir (Join-Path (Join-Path 'root' 'Programs') 'link-picker')
    Test-LinkPickerZipInstallDir -InstallDir (Join-Path (Join-Path 'root' 'programs') 'Link-Picker')
    Test-LinkPickerZipInstallDir -InstallDir (Join-Path (Join-Path 'root' 'Apps') 'link-picker')
    Test-LinkPickerZipInstallDir -InstallDir (Join-Path (Join-Path 'root' 'Programs') 'lp')
}

# ---------------------------------------------------------------------------
# link-picker.exe --settings check (登録と既定のブラウザ)
# ---------------------------------------------------------------------------

Test-Case 'link-picker.exe に渡す --settings check の引数' '--settings check registered=on default-browser=on --json' { (Get-LinkPickerSettingsArguments) -join ' ' }

# link-picker の --settings check --json の 1 行 (src/settings/cli.rs の形)
function New-ShellJson {
    param([string]$Reg = 'on', [string]$RegState = 'ok', $RegDetail = @{}, [string]$Def = 'on', [string]$DefState = 'ok', $DefDetail = @{})
    $items = @(
        [ordered]@{ name = 'registered'; kind = 'system'; value = $Reg; default = $null; state = $RegState; detail = $RegDetail; where = 'HKCU\Software\Clients\StartMenuInternet\LinkPicker'; wanted = 'on'; same = ($Reg -eq 'on') }
        [ordered]@{ name = 'default-browser'; kind = 'system'; value = $Def; default = $null; state = $DefState; detail = $DefDetail; where = 'http・https'; wanted = 'on'; same = ($Def -eq 'on') }
    )
    $same = ($Reg -eq 'on') -and ($Def -eq 'on')
    [ordered]@{ v = 1; same = $same; settings = $items } | ConvertTo-Json -Depth 5 -Compress
}
function Get-Shell { param($Code, [string[]]$Lines = @(), [string]$Failure = '') ConvertFrom-LinkPickerShellCheck -Code $Code -Lines $Lines -Failure $Failure }
Test-Case 'check が 0 で same なら same (登録も既定のブラウザも on)' 'same True True' {
    $s = Get-Shell -Code 0 -Lines @('', (New-ShellJson))
    "$($s.Status) $($s.Registered) $($s.Default)"
}
Test-Case 'check が 1 で既定のブラウザが off なら different (登録は on)' 'different True False' {
    $s = Get-Shell -Code 1 -Lines @(New-ShellJson -Def 'off' -DefState 'not-default' -DefDetail @{ http = 'MSEdgeHTM'; https = 'MSEdgeHTM' })
    "$($s.Status) $($s.Registered) $($s.Default)"
}
Test-Case 'check が 1 で登録が off なら different (登録も既定のブラウザも off)' 'different False False' {
    $s = Get-Shell -Code 1 -Lines @(New-ShellJson -Reg 'off' -RegState 'missing' -Def 'off' -DefState 'not-default')
    "$($s.Status) $($s.Registered) $($s.Default)"
}
Test-Case 'exe を起こせない・JSON が読めない・2 (読めない値)・終了コードと JSON が食い違うなら unknown で、わけを持つ' 'unknown unknown unknown unknown' {
    $a = Get-Shell -Code $null -Failure 'blocked by policy'
    $b = Get-Shell -Code 1 -Lines @('not json')
    $c = Get-Shell -Code 2 -Lines @(New-ShellJson -Def 'off' -DefState 'unreadable' -DefDetail @{ error = 'access denied' })
    $d = Get-Shell -Code 0 -Lines @(New-ShellJson -Def 'off' -DefState 'not-default')
    foreach ($s in @($a, $b, $c, $d)) { if ($s.Why) { $s.Status } else { 'no-why' } }
}
Test-Case 'unknown のわけ: 起こせない・読めない値の error を添える' $true {
    $a = Get-Shell -Code $null -Failure 'blocked by policy'
    $c = Get-Shell -Code 2 -Lines @(New-ShellJson -Def 'off' -DefState 'unreadable' -DefDetail @{ error = 'access denied' })
    ($a.Why -like '*link-picker.exe を起こせなかった: blocked by policy*') -and ($c.Why -like '*default-browser: access denied*')
}

$S_same = Get-Shell -Code 0 -Lines @(New-ShellJson)
$S_def = Get-Shell -Code 1 -Lines @(New-ShellJson -Def 'off' -DefState 'not-default' -DefDetail @{ http = 'MSEdgeHTM'; https = $null })
$S_reg = Get-Shell -Code 1 -Lines @(New-ShellJson -Reg 'off' -RegState 'other-exe' -RegDetail @{ exe = 'C:\old\link-picker.exe' } -Def 'off' -DefState 'not-default' -DefDetail @{ http = $null; https = $null })
$S_unk = Get-Shell -Code $null -Failure 'blocked by policy'
Test-Case '登録と既定のブラウザの行: 揃っていれば ⚠ の無い 2 行' '  登録             : この置き場所の link-picker.exe で登録してある |  既定のブラウザ   : Link Picker (http・https)' {
    (@(Format-LinkPickerShellState -Shell $S_same) | ForEach-Object { $_.Text }) -join ' |'
}
Test-Case '既定のブラウザでなければ ⚠ の行に今の既定を添える' '⚠ 既定のブラウザ   : Link Picker でない (http: MSEdgeHTM・https: なし)' {
    @(Format-LinkPickerShellState -Shell $S_def)[1].Text
}
Test-Case 'ほかの exe で登録してあれば ⚠ の行にその exe を出す' '⚠ 登録             : ほかの link-picker.exe で登録してある (C:\old\link-picker.exe)' {
    @(Format-LinkPickerShellState -Shell $S_reg)[0].Text
}
Test-Case '確かめられなければ、わけの行と ※ の行 (runner の知らせの印) を出す' $true {
    $rows = @(Format-LinkPickerShellState -Shell $S_unk)
    ($rows[0].Text -like '  登録と既定のブラウザ : 確かめられない (link-picker.exe を起こせなかった: blocked by policy)') -and
    ($rows[1].Text -like '※ link-picker.exe で登録と既定のブラウザを確かめられない*') -and -not ($rows | Where-Object { $_.Warn })
}
Test-Case '締めの行: 揃っていれば無し・既定のブラウザでなければ 1 行・登録が無ければ 2 行 (どれも ⚠️ で始まり、runner の印を含む)' '0 1 2' {
    @(Get-LinkPickerShellVerdicts -Shell $S_same).Count
    @(Get-LinkPickerShellVerdicts -Shell $S_def).Count
    @(Get-LinkPickerShellVerdicts -Shell $S_reg).Count
}
Test-Case '締めの行の字' '⚠️ link-picker がこの置き場所の exe でブラウザとして登録されていない → link-picker の設定の窓の「登録し直す」を押す ⚠️ | ⚠️ Link Picker が既定のブラウザでない → 設定 → アプリ → 既定のアプリ で Link Picker を選ぶ ⚠️' {
    @(Get-LinkPickerShellVerdicts -Shell $S_reg) -join ' | '
}
Test-Case '確かめられないだけなら締めの行は無い (知らせの ※ の行だけ)' 0 { @(Get-LinkPickerShellVerdicts -Shell $S_unk).Count }

# ---------------------------------------------------------------------------
# 状態の表
# ---------------------------------------------------------------------------

function New-State {
    param([hashtable]$Values)
    $s = @{ DirExists = $true; Exists = $true; ExeHash = 'x'; Installed = '0.1.0'; MsiReg = (New-MsiReg); OtherMsiReg = $null; Plan = 'none'; Direction = 'same'; BusyCount = 0; Method = 'msi'; DesktopShortcut = $false; UserPath = $false }
    foreach ($k in $Values.Keys) { $s[$k] = $Values[$k] }
    [pscustomobject]$s
}
function Get-Rows { param($State) @(Format-LinkPickerState -State $State -Target '0.1.0' -InstallDir $Dir) }
Test-Case '揃っていれば ⚠ の無い 4 行で、見出しに置き場所を出す' "link-picker (GitHub の Release、$Dir) |  導入方式         : msi (登録・スタートメニュー) |  入っている版     : 0.1.0 |  固定した版       : 0.1.0 → そのまま" {
    (Get-Rows (New-State @{})) | ForEach-Object { $_.Text } | Join-String -Separator ' |'
}
Test-Case '選んだ部品は導入方式の字に出す・zip は install の道' '  導入方式         : msi (登録・スタートメニュー・デスクトップ・PATH) |  導入方式         : zip (link-picker.exe install)' {
    $a = (Get-Rows (New-State @{ MsiReg = (New-MsiReg -Desktop $true -PathEntry $true); DesktopShortcut = $true; UserPath = $true }))[1].Text
    $b = (Get-Rows (New-State @{ MsiReg = $null; Method = 'zip' }))[1].Text
    "$a |$b"
}
Test-Case '入っていなければ固定した版の行が ⚠ で「入れる」' '  入っている版     : 入っていない ⚠ 固定した版       : 0.1.0 → 入れる' {
    $rows = Get-Rows (New-State @{ DirExists = $false; Exists = $false; ExeHash = $null; Installed = $null; MsiReg = $null; Plan = 'install'; Direction = 'unknown' })
    $rows[2].Text; $rows[3].Text
}
Test-Case '同じ版の別の build (exe が表と違い、登録の版は固定した版) は「入れ替える (同じ版の別の build を、固定した build に)」' '  入っている版     : 不明 (link-picker.exe が表のどの版とも合わない) ⚠ 固定した版       : 0.1.0 → 入れ替える (同じ版の別の build を、固定した build に)' {
    $rows = Get-Rows (New-State @{ Installed = $null; MsiReg = (New-MsiReg -Code $GuidA); Plan = 'change'; Direction = 'unknown' })
    $rows[2].Text; $rows[3].Text
}
Test-Case '古い版は ⚠ で「入れ替える (上げる)」、新しい版は「入れ替える (下げる)」' '⚠ 固定した版       : 0.1.0 → 入れ替える (上げる) ⚠ 固定した版       : 0.1.0 → 入れ替える (下げる)' {
    (Get-Rows (New-State @{ Installed = '0.0.9'; MsiReg = (New-MsiReg -Ver '0.0.9'); Plan = 'change'; Direction = 'up' }))[3].Text
    (Get-Rows (New-State @{ Installed = '0.2.0'; MsiReg = (New-MsiReg -Ver '0.2.0'); Plan = 'change'; Direction = 'down' }))[3].Text
}
Test-Case 'MSI の登録の無い中身は導入方式が ⚠ (よけてから入れる)・同じ版なら版の行は「そのまま (MSI で入れ直す)」' '⚠ 導入方式         : MSI の登録が無い (zip などで置いた中身) → msi (登録・スタートメニュー) (よけてから入れる) |  固定した版       : 0.1.0 → そのまま (MSI で入れ直す)' {
    $rows = Get-Rows (New-State @{ MsiReg = $null; Plan = 'migrate' })
    "$($rows[1].Text) |$($rows[3].Text)"
}
Test-Case '部品が違えば導入方式が ⚠ で、版は「そのまま (部品を変える)」' '⚠ 導入方式         : msi (登録・スタートメニュー・PATH) → msi (登録・スタートメニュー) (部品を変える) |  固定した版       : 0.1.0 → そのまま (部品を変える)' {
    $rows = Get-Rows (New-State @{ MsiReg = (New-MsiReg -PathEntry $true); Plan = 'change' })
    "$($rows[1].Text) |$($rows[3].Text)"
}
Test-Case 'zip を選んで MSI が入っていれば導入方式が ⚠ (MSI を外して切り替える)' '⚠ 導入方式         : msi → zip (link-picker.exe install) (MSI を外して切り替える) |  固定した版       : 0.1.0 → そのまま (zip に切り替える)' {
    $rows = Get-Rows (New-State @{ Method = 'zip'; Plan = 'change' })
    "$($rows[1].Text) |$($rows[3].Text)"
}
Test-Case '別の置き場所の MSI の登録は ⚠ の行で出す' '⚠ 別の置き場所の MSI : C:\other\link-picker (この置き場所へ移す)' {
    (Get-Rows (New-State @{ MsiReg = $null; OtherMsiReg = (New-MsiReg -RegDir 'C:\other\link-picker'); Exists = $false; Installed = $null; ExeHash = $null; Plan = 'change' }))[4].Text
}
Test-Case '読めない exe・登録だけ' '  入っている版     : 不明 (link-picker.exe を読めない) |  入っている版     : 不明 (置き場所に link-picker.exe が無く、MSI の登録 (0.1.0) だけがある)' {
    @(
        (Get-Rows (New-State @{ Installed = $null; ExeHash = $null; Plan = 'change'; Direction = 'unknown' }))[2].Text,
        (Get-Rows (New-State @{ Exists = $false; Installed = $null; ExeHash = $null; Plan = 'change'; Direction = 'unknown' }))[2].Text
    ) -join ' |'
}
Test-Case '入れ替えが要るときに動いている link-picker.exe があれば ※ で添える (揃っていれば添えない)' 'True True' {
    @((Get-Rows (New-State @{ Installed = '0.0.9'; Plan = 'change'; Direction = 'up'; BusyCount = 2 })) | Where-Object { $_.Text -like '※ link-picker.exe が 2 個動いている*' }).Count -eq 1
    @((Get-Rows (New-State @{ BusyCount = 2 })) | Where-Object { $_.Text -like '※*' }).Count -eq 0
}
Test-Case '直すことがある行だけ Warn が真' 'False False False True' {
    (Get-Rows (New-State @{ Installed = '0.0.9'; MsiReg = (New-MsiReg -Ver '0.0.9'); Plan = 'change'; Direction = 'up' })) | ForEach-Object { $_.Warn }
}

# ---------------------------------------------------------------------------
# ファイルに触る関数 (一時ディレクトリ)
# ---------------------------------------------------------------------------

$work = Join-Path ([IO.Path]::GetTempPath()) "install-link-picker-tests-$PID"
Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $work | Out-Null

$sample = Join-Path $work 'sample.bin'
Write-TestFile $sample 'fake link-picker.exe 0.1.0'
Test-Case 'ファイルの SHA-256 を小文字で出す' (Get-TestTextSha256 'fake link-picker.exe 0.1.0') { Get-LinkPickerFileHash -Path $sample }
Test-Case '無いファイルなら空' '' { Get-LinkPickerFileHash -Path (Join-Path $work 'nothing.bin') }
# PowerShell 7 から起こした Windows PowerShell 5.1 は PSModulePath を継いで 7 の Microsoft.PowerShell.Utility を読み、Get-FileHash が見つからない
Test-Case 'Get-FileHash が見つからない PowerShell でも SHA-256 を出す' (Get-TestTextSha256 'fake link-picker.exe 0.1.0') {
    function Get-FileHash { throw "The term 'Get-FileHash' is not recognized as the name of a cmdlet" }
    Get-LinkPickerFileHash -Path $sample
}

# ---------------------------------------------------------------------------
# Invoke-InstallLinkPicker の流れ。落とす・msiexec・MSI の登録・link-picker.exe・動いているプロセスを偽物に差し替え、置き場所は一時
# ディレクトリに向ける (MSI と zip と exe の SHA-256・zip の展開・置き場所の入れ替えは本物のファイルで確かめる)。ここより後ろでは、
# 差し替えた関数の本物は使えない
# ---------------------------------------------------------------------------

Add-Type -AssemblyName System.IO.Compression.FileSystem
# 作り物の版: exe の中身・MSI のバイト列・Release と同じ形の zip (link-picker-windows-x64/ の 1 フォルダー)・ProductCode
function New-Fixture {
    param([string]$Tag, [string]$Code)
    $root = Join-Path $work "fixture-$Tag"
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    $content = Join-Path $root 'link-picker-windows-x64'
    $exeText = "fake link-picker.exe $Tag"
    Write-TestFile (Join-Path $content 'link-picker.exe') $exeText
    Write-TestFile (Join-Path $content 'README.md') "readme $Tag"
    Write-TestFile (Join-Path $content 'README.ja.md') "readme ja $Tag"
    Write-TestFile (Join-Path $content 'LICENSE') 'MIT'
    $zip = Join-Path $root 'link-picker-windows-x64.zip'
    [IO.Compression.ZipFile]::CreateFromDirectory($content, $zip, [IO.Compression.CompressionLevel]::Optimal, $true)
    $zipBytes = [IO.File]::ReadAllBytes($zip)
    $msiBytes = [Text.Encoding]::UTF8.GetBytes("fake msi payload $Tag")
    [pscustomobject]@{
        Tag = $Tag; Code = $Code; Content = $content; Exe = (Get-TestTextSha256 $exeText); ExeText = $exeText
        MsiBytes = $msiBytes; Msi = (Get-TestSha256 $msiBytes); ZipBytes = $zipBytes; Zip = (Get-TestSha256 $zipBytes)
    }
}
$Old = '0.0.9'
$V = '0.1.0'
$New = '0.2.0'
$Fix = @{
    Old = New-Fixture -Tag $Old -Code '{00000000-0000-0000-0000-000000000009}'
    V   = New-Fixture -Tag $V -Code '{00000000-0000-0000-0000-000000000010}'
    New = New-Fixture -Tag $New -Code '{00000000-0000-0000-0000-000000000020}'
    # 同じ版の別の build (PR の CI が作った MSI など): 版は V、exe の中身と ProductCode が違う
    Ci  = New-Fixture -Tag "$V-ci" -Code '{00000000-0000-0000-0000-0000000000C1}'
    Bad = New-Fixture -Tag 'tampered' -Code '{00000000-0000-0000-0000-0000000000BD}'
}
$ByVersion = @{ $Old = $Fix.Old; $V = $Fix.V; $New = $Fix.New }

$FlowRoot = Join-Path $work 'local'
$FlowParent = Join-Path $FlowRoot 'Programs'
$FlowInstallDir = Join-Path $FlowParent 'link-picker'
$FlowExe = Join-Path $FlowInstallDir 'link-picker.exe'

# 表は作り物の版の値にする (本物の値で落とせるファイルはテストに無い)
function Get-LinkPickerReleases {
    $t = [ordered]@{}
    foreach ($k in @($script:Old, $script:V, $script:New)) {
        $f = $script:ByVersion[$k]
        $t[$k] = @{ Msi = $f.Msi; Zip = $f.Zip; Exe = $f.Exe; ProductCode = $f.Code }
    }
    $t
}
function Get-LinkPickerMsiRegistration { $script:MsiReg }
# msiexec の偽物。/x は登録と、登録の置き場所を消す ($script:MsiUninstallFailCode が 0 でなければ、その終了コードで何もしない)。/i は
# Windows Installer と同じく、同じ ProductCode の登録 (入れ直しになり、消えた MSI を探して 1603) と新しい版の登録 (MajorUpgrade が下げるのを
# 断る) には 1603 を返し、ほかの登録は MajorUpgrade で外してから、$script:InstallFixture の中身を INSTALLFOLDER に置いて登録を作る
# ($script:MsiFailCode・MsiFailMsg で落ちる。落ちたら何も変えない (Windows Installer の巻き戻し))。どちらも呼ばれた順を $script:Calls に、
# 引数を $script:MsiCalls に控える
function Invoke-LinkPickerMsiExec {
    param([string[]]$Arguments)
    $joined = $Arguments -join ' '
    $script:MsiCalls.Add($joined)
    for ($i = 0; $i -lt $Arguments.Count - 1; $i++) {
        if ($Arguments[$i] -eq '/l*v') { Write-TestFile $Arguments[$i + 1].Trim('"') "fake msi log: $joined" }
    }
    if ($Arguments[0] -eq '/x') {
        $script:Calls.Add("MsiUninstall $($Arguments[1])")
        if ($script:MsiUninstallFailCode -ne 0) {
            return [pscustomobject]@{ Code = $script:MsiUninstallFailCode; Failure = '' }
        }
        $regDir = "$(Get-LinkPickerField $script:MsiReg 'InstallDir')"
        $script:MsiReg = $null
        if ($regDir -and (Test-Path -LiteralPath $regDir)) {
            Remove-Item -LiteralPath $regDir -Recurse -Force -ErrorAction SilentlyContinue
        }
        return [pscustomobject]@{ Code = 0; Failure = '' }
    }
    $script:Calls.Add('MsiInstall')
    if ($script:MsiFailMsg) { return [pscustomobject]@{ Code = $null; Failure = $script:MsiFailMsg } }
    if ($script:MsiFailCode -ne 0) { return [pscustomobject]@{ Code = $script:MsiFailCode; Failure = '' } }
    $f = $script:InstallFixture
    if ($script:MsiReg) {
        if ("$($script:MsiReg.ProductCode)" -eq $f.Code) { $script:Calls.Add('SameProduct'); return [pscustomobject]@{ Code = 1603; Failure = '' } }
        if ([version](ConvertTo-LinkPickerShortVersion -Version "$($script:MsiReg.Version)") -gt [version]$f.Tag) { $script:Calls.Add('Downgrade'); return [pscustomobject]@{ Code = 1603; Failure = '' } }
        $script:Calls.Add('MajorUpgrade')
        $oldDir = "$($script:MsiReg.InstallDir)"
        if ($oldDir -and (Test-Path -LiteralPath $oldDir)) { Remove-Item -LiteralPath $oldDir -Recurse -Force }
    }
    $targetDir = $null
    $addLocal = @()
    foreach ($a in $Arguments) {
        if ($a -match '^INSTALLFOLDER=(.+)$') { $targetDir = $Matches[1].Trim('"') }
        if ($a -match '^ADDLOCAL=(.+)$') { $addLocal = $Matches[1] -split ',' }
    }
    $src = if ($script:MsiBadExe) { $script:Fix.Bad.Content } else { $f.Content }
    if (Test-Path -LiteralPath $targetDir) { Remove-Item -LiteralPath $targetDir -Recurse -Force }
    Copy-Item -LiteralPath $src -Destination $targetDir -Recurse
    $script:MsiReg = [pscustomobject]@{
        ProductCode       = $f.Code
        Version           = $f.Tag
        InstallDir        = $targetDir
        Registration      = ($addLocal -contains 'Registration')
        StartMenuShortcut = ($addLocal -contains 'StartMenuShortcut')
        DesktopShortcut   = ($addLocal -contains 'DesktopShortcut')
        UserPath          = ($addLocal -contains 'UserPath')
    }
    [pscustomobject]@{ Code = 0; Failure = '' }
}
# 落とす: 頼まれた URL を控え、MSI なら $script:ServeMsi、zip なら $script:ServeZip を書く ($script:DownloadError があれば例外)
function Invoke-LinkPickerDownload {
    param([string]$Url, [string]$OutFile)
    $script:Downloads.Add($Url)
    $script:Calls.Add('Download')
    if ($script:DownloadError) { throw $script:DownloadError }
    $bytes = if ($Url.EndsWith('.zip')) { $script:ServeZip } else { $script:ServeMsi }
    [IO.File]::WriteAllBytes($OutFile, $bytes)
}
# link-picker.exe の偽物: install は、渡された LOCALAPPDATA の Programs\link-picker に自分 (展開した exe) を写す (MSI の登録があれば、本物と
# 同じく何もせずに断る)。--settings check は $script:Shell の形の JSON を返す (fail は起こせない)
function Invoke-LinkPickerExe {
    param([string]$Exe, [string[]]$Arguments, [hashtable]$Environment = @{})
    if ($Arguments[0] -eq 'install') {
        $script:Calls.Add('ExeInstall')
        $script:InstallEnv = "$($Environment['LOCALAPPDATA'])"
        if ($script:MsiReg) { return [pscustomobject]@{ Code = 1; Lines = @('left to the MSI'); Failure = '' } }
        if ($script:InstallFailCode -ne 0) { return [pscustomobject]@{ Code = $script:InstallFailCode; Lines = @('cannot copy'); Failure = '' } }
        $dir = Join-Path (Join-Path $Environment['LOCALAPPDATA'] 'Programs') 'link-picker'
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        Copy-Item -LiteralPath $Exe -Destination (Join-Path $dir 'link-picker.exe') -Force
        return [pscustomobject]@{ Code = 0; Lines = @("copied: $dir"); Failure = '' }
    }
    $script:Calls.Add('ExeCheck')
    switch ($script:Shell) {
        'fail' { return [pscustomobject]@{ Code = $null; Lines = @(); Failure = 'blocked by policy' } }
        'default-off' { return [pscustomobject]@{ Code = 1; Lines = @(New-ShellJson -Def 'off' -DefState 'not-default' -DefDetail @{ http = 'MSEdgeHTM'; https = 'MSEdgeHTM' }); Failure = '' } }
        'unregistered' { return [pscustomobject]@{ Code = 1; Lines = @(New-ShellJson -Reg 'off' -RegState 'missing' -Def 'off' -DefState 'not-default'); Failure = '' } }
        default { return [pscustomobject]@{ Code = 0; Lines = @(New-ShellJson); Failure = '' } }
    }
}
function Get-LinkPickerBusyProcess { param([string]$InstallDir) @($script:Busy) }

# 流れを 1 つ流す。Have は置き場所に置く中身 (Old・V・New・Ci・Bad。空なら置かない)、ExeOnly なら exe だけを置く (zip の install の形)、
# MsiReg は今の登録、Busy は動いている link-picker.exe の数、Shell は link-picker.exe --settings check の答え。結果は終了コード・出力・
# 落とした URL・置き場所の exe の中身・隣に残った物・呼ばれた順・msiexec の引数・終わった後の登録・install に渡した LOCALAPPDATA
function Invoke-Flow {
    param(
        [string]$Version = $V,
        [string]$Have = '',
        [switch]$ExeOnly,
        $MsiReg = $null,
        [switch]$Check,
        [string]$Method = 'msi',
        [switch]$DesktopShortcut,
        [switch]$UserPath,
        [int]$Busy = 0,
        [byte[]]$ServeMsi,
        [byte[]]$ServeZip,
        [int]$MsiFailCode = 0,
        [string]$MsiFailMsg = '',
        [switch]$MsiBadExe,
        [int]$MsiUninstallFailCode = 0,
        [int]$InstallFailCode = 0,
        [string]$DownloadError = '',
        [string]$Shell = 'same',
        [string]$InstallDir = $FlowInstallDir
    )
    Remove-Item -LiteralPath $FlowRoot -Recurse -Force -ErrorAction SilentlyContinue
    if ($Have) {
        New-Item -ItemType Directory -Force -Path $FlowParent | Out-Null
        if ($ExeOnly) {
            New-Item -ItemType Directory -Force -Path $FlowInstallDir | Out-Null
            Copy-Item -LiteralPath (Join-Path $Fix[$Have].Content 'link-picker.exe') -Destination $FlowExe
        } else {
            Copy-Item -LiteralPath $Fix[$Have].Content -Destination $FlowInstallDir -Recurse
        }
    }
    $script:MsiReg = $MsiReg
    $script:Busy = @(for ($i = 0; $i -lt $Busy; $i++) { [pscustomobject]@{ Id = 1000 + $i; Path = $FlowExe } })
    $script:InstallFixture = $script:ByVersion[$Version]
    $script:ServeMsi = if ($PSBoundParameters.ContainsKey('ServeMsi')) { $ServeMsi } elseif ($script:InstallFixture) { $script:InstallFixture.MsiBytes } else { [byte[]]@() }
    $script:ServeZip = if ($PSBoundParameters.ContainsKey('ServeZip')) { $ServeZip } elseif ($script:InstallFixture) { $script:InstallFixture.ZipBytes } else { [byte[]]@() }
    $script:MsiFailCode = $MsiFailCode
    $script:MsiFailMsg = $MsiFailMsg
    $script:MsiBadExe = [bool]$MsiBadExe
    $script:MsiUninstallFailCode = $MsiUninstallFailCode
    $script:InstallFailCode = $InstallFailCode
    $script:DownloadError = $DownloadError
    $script:Shell = $Shell
    $script:InstallEnv = ''
    $script:Downloads = [Collections.Generic.List[string]]::new()
    $script:Calls = [Collections.Generic.List[string]]::new()
    $script:MsiCalls = [Collections.Generic.List[string]]::new()
    $out = @(Invoke-InstallLinkPicker -Version $Version -Check:$Check -InstallDir $InstallDir -Method $Method -DesktopShortcut:$DesktopShortcut -UserPath:$UserPath 6>&1)
    $leftover = @()
    if (Test-Path -LiteralPath $FlowParent) {
        $leftover = @(Get-ChildItem -LiteralPath $FlowParent -Force | Where-Object { $_.Name -ne 'link-picker' } | ForEach-Object { $_.Name } | Sort-Object)
    }
    [pscustomobject]@{
        Code         = @($out | Where-Object { $_ -is [int] })[-1]
        Text         = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Downloads    = ($script:Downloads -join ' ')
        Exe          = $(if (Test-Path -LiteralPath $FlowExe) { [IO.File]::ReadAllText($FlowExe) } else { 'none' })
        Files        = $(if (Test-Path -LiteralPath $FlowInstallDir) { [string[]]$names = @(Get-ChildItem -LiteralPath $FlowInstallDir -File | ForEach-Object { $_.Name }); [Array]::Sort($names, [StringComparer]::Ordinal); $names -join ',' } else { 'none' })
        ParentExists = (Test-Path -LiteralPath $FlowParent)
        Leftover     = ($leftover -join ' ')
        Outputs      = @($out | Where-Object { $_ -isnot [System.Management.Automation.InformationRecord] }).Count
        Calls        = ($script:Calls -join ' ')
        MsiCalls     = ($script:MsiCalls -join ' | ')
        MsiRegAfter  = $script:MsiReg
        InstallEnv   = $script:InstallEnv
    }
}

$msiUrl = "https://github.com/pollenjp/link-picker/releases/download/v$V/link-picker-windows-x64.msi"
$zipUrl = "https://github.com/pollenjp/link-picker/releases/download/v$V/link-picker-windows-x64.zip"
$exeV = "fake link-picker.exe $V"
$exeOld = "fake link-picker.exe $Old"
$exeCi = "fake link-picker.exe $V-ci"
function New-FlowReg {
    param([string]$Key = 'V', [bool]$Desktop = $false, [bool]$PathEntry = $false, [bool]$StartMenu = $true, [string]$RegDir = $FlowInstallDir)
    $f = $Fix[$Key]
    $ver = if ($Key -eq 'Ci') { $V } else { $f.Tag }
    New-MsiReg -Ver $ver -RegDir $RegDir -Code $f.Code -Desktop $Desktop -PathEntry $PathEntry -StartMenu $StartMenu
}
$regV = New-FlowReg
$regOld = New-FlowReg -Key Old
$regNew = New-FlowReg -Key New
$regCi = New-FlowReg -Key Ci
$regOther = New-FlowReg -Key Old -RegDir (Join-Path $work 'other-dir/link-picker')

# 版を確かめる (何も見ない)
Test-Case '表に無い版は何も見ずに 2' $true {
    $r = Invoke-Flow -Version '9.9.9'
    ($r.Code -eq 2) -and ($r.Calls -eq '') -and ($r.Text -like '*表 (Get-LinkPickerReleases) に無い*')
}
Test-Case 'zip の置き場所が <フォルダー>\Programs\link-picker の形でなければ、何も見ずに 2' $true {
    $r = Invoke-Flow -Method zip -InstallDir (Join-Path $work 'apps/lp')
    ($r.Code -eq 2) -and ($r.Calls -eq '') -and ($r.Text -like '*Programs*link-picker の形*')
}

# -Check: 何も落とさず、何も変えない
Test-Case '-Check は入っていなければ 3 で、何も落とさず、置き場所も作らず、入れ方を出す' $true {
    $r = Invoke-Flow -Check
    ($r.Code -eq 3) -and ($r.Downloads -eq '') -and ($r.Calls -eq '') -and -not $r.ParentExists -and
    ($r.Text -like "*link-picker (GitHub の Release、$FlowInstallDir)*") -and ($r.Text -like '*⚠️ link-picker が入っていない → Install-LinkPicker で入れる ⚠️*')
}
Test-Case '-Check は揃っていて既定のブラウザなら 0 で「揃っている」(link-picker.exe --settings check だけを打つ)' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV -Check
    ($r.Code -eq 0) -and ($r.Calls -eq 'ExeCheck') -and ($r.Text -like '*既定のブラウザ   : Link Picker (http・https)*') -and ($r.Text -like '*揃っている*')
}
Test-Case '-Check は揃っていても既定のブラウザでなければ 1 で、締めの行は既定のブラウザの 1 行だけ' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV -Check -Shell 'default-off'
    $verdicts = @($r.Text -split "`n" | Where-Object { $_.StartsWith('⚠️', [StringComparison]::Ordinal) })
    ($r.Code -eq 1) -and ($verdicts.Count -eq 1) -and ($verdicts[0] -like '*Link Picker が既定のブラウザでない*')
}
Test-Case '-Check は確かめられないだけなら 0 で、※ の行 (runner の知らせの印) を出す' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV -Check -Shell 'fail'
    ($r.Code -eq 0) -and ($r.Text -like '*※ link-picker.exe で登録と既定のブラウザを確かめられない*') -and -not ($r.Text -like '*⚠️*')
}
Test-Case '-Check は入れ替えが要るときは link-picker.exe を打たない (入れ替える前の exe の --settings を当てにしない)' $true {
    $r = Invoke-Flow -Have Ci -MsiReg $regCi -Check
    ($r.Code -eq 1) -and ($r.Calls -eq '') -and ($r.Text -like '*⚠️ 固定した版と揃っていない → Install-LinkPicker で揃える ⚠️*')
}
Test-Case '-Check の締めは、MSI の登録の無い中身なら MSI に移す・zip を選んでいれば -Method zip を付けた揃え方' $true {
    $a = Invoke-Flow -Have V -ExeOnly -Check
    $b = Invoke-Flow -Have V -MsiReg $regV -Check -Method zip
    $c = Invoke-Flow -Have V -MsiReg $regV -Check -DesktopShortcut -UserPath
    ($a.Code -eq 1) -and ($a.Text -like '*⚠️ MSI の登録の無い中身を MSI に移す → Install-LinkPicker で揃える ⚠️*') -and
    ($b.Code -eq 1) -and ($b.Text -like '*→ Install-LinkPicker -Method zip で揃える ⚠️*') -and
    ($c.Code -eq 1) -and ($c.Text -like '*→ Install-LinkPicker -DesktopShortcut -UserPath で揃える ⚠️*')
}

# MSI で入れる
Test-Case '入れる: SHA-256 を確かめて ADDLOCAL の 3 部品で msiexec /i … /qn を打ち、exe を確かめ、既定のブラウザも見て 0' $true {
    $r = Invoke-Flow
    ($r.Code -eq 0) -and ($r.Downloads -eq $msiUrl) -and ($r.Calls -eq 'Download MsiInstall ExeCheck') -and
    ($r.Exe -eq $exeV) -and ($r.Files -eq 'LICENSE,README.ja.md,README.md,link-picker.exe') -and ($r.Leftover -eq '') -and
    ($r.MsiCalls -like "/i `"*link-picker.download-$PID.msi`" /qn /norestart INSTALLFOLDER=`"$FlowInstallDir`" ADDLOCAL=Core,Registration,StartMenuShortcut /l*v *") -and
    ($r.MsiRegAfter.ProductCode -eq $Fix.V.Code) -and ($r.Text -like '*揃った*')
}
Test-Case '入れた後に既定のブラウザでなければ、入れたうえで 1 と既定のブラウザの締めの行 (runner は入った扱いにして ⚠ を足す)' $true {
    $r = Invoke-Flow -Shell 'default-off'
    $verdicts = @($r.Text -split "`n" | Where-Object { $_.StartsWith('⚠️', [StringComparison]::Ordinal) })
    ($r.Code -eq 1) -and ($r.Exe -eq $exeV) -and ($verdicts.Count -eq 1) -and ($verdicts[0] -like '*Link Picker が既定のブラウザでない*')
}
Test-Case '揃っていれば何もしない (落とさない・msiexec を打たない)' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV
    ($r.Code -eq 0) -and ($r.Calls -eq 'ExeCheck') -and ($r.Exe -eq $exeV) -and ($r.Text -like '*揃っている。何もしない*')
}
Test-Case '揃っていて既定のブラウザでないだけなら、入れ直さずに 1 と締めの行' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV -Shell 'default-off'
    ($r.Code -eq 1) -and ($r.Calls -eq 'ExeCheck') -and ($r.Text -like '*⚠️ Link Picker が既定のブラウザでない*')
}
Test-Case '同じ中身の別の build (ProductCode だけ違う) は入れ直さない' $true {
    $r = Invoke-Flow -Have V -MsiReg (New-MsiReg -Ver $V -RegDir $FlowInstallDir -Code $Fix.Ci.Code)
    ($r.Code -eq 0) -and ($r.Calls -eq 'ExeCheck') -and ($r.MsiRegAfter.ProductCode -eq $Fix.Ci.Code)
}
Test-Case '同じ版の別の build (exe が違う): /x せずに /i 1 回 (MajorUpgrade) で固定した build に上げる' $true {
    $r = Invoke-Flow -Have Ci -MsiReg $regCi
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall MajorUpgrade ExeCheck') -and ($r.Exe -eq $exeV) -and
    ($r.MsiRegAfter.ProductCode -eq $Fix.V.Code) -and ($r.Leftover -eq '') -and -not ($r.MsiCalls -like '*/x*')
}
Test-Case '古い版の MSI から上げる: /x せずに /i (MajorUpgrade)' $true {
    $r = Invoke-Flow -Have Old -MsiReg $regOld
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall MajorUpgrade ExeCheck') -and ($r.Exe -eq $exeV) -and ($r.MsiRegAfter.Version -eq $V)
}
Test-Case '新しい版の MSI から下げる: 先に /x で外してから /i' $true {
    $r = Invoke-Flow -Have New -MsiReg $regNew
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regNew.ProductCode) MsiInstall ExeCheck") -and
    ($r.Exe -eq $exeV) -and ($r.Text -like "*登録の版 ($New) から上げられないので、先に外す*")
}
Test-Case '同じ build で部品を変える: /x で外してから選んだ部品で /i (同じ ProductCode の /i は入れ直しになるため)' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV -DesktopShortcut -UserPath
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode) MsiInstall ExeCheck") -and
    ($r.MsiCalls -like '*ADDLOCAL=Core,Registration,StartMenuShortcut,DesktopShortcut,UserPath*') -and
    $r.MsiRegAfter.DesktopShortcut -and $r.MsiRegAfter.UserPath -and ($r.Text -like '*同じ build の MSI は入れ直せない*')
}
Test-Case '同じ build でスタートメニューの部品が外れていれば、/x してから 3 部品で入れ直す' $true {
    $r = Invoke-Flow -Have V -MsiReg (New-FlowReg -StartMenu $false)
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode) MsiInstall ExeCheck") -and $r.MsiRegAfter.StartMenuShortcut
}
Test-Case '同じ build の登録で exe が表と違う: /x で外してから /i' $true {
    $r = Invoke-Flow -Have Bad -MsiReg $regV
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode) MsiInstall ExeCheck") -and ($r.Exe -eq $exeV)
}
Test-Case '別の置き場所の古い版の登録: /x せずに、この置き場所へ /i (MajorUpgrade が前の置き場所を外す)' $true {
    $r = Invoke-Flow -MsiReg $regOther
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall MajorUpgrade ExeCheck') -and ($r.MsiRegAfter.InstallDir -eq $FlowInstallDir) -and ($r.Exe -eq $exeV)
}
Test-Case '別の置き場所の同じ build の登録: /x で外してから、この置き場所へ /i' $true {
    $other = New-FlowReg -RegDir (Join-Path $work 'other-dir/link-picker')
    $r = Invoke-Flow -MsiReg $other
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($other.ProductCode) MsiInstall ExeCheck") -and ($r.MsiRegAfter.InstallDir -eq $FlowInstallDir)
}
Test-Case 'MSI の登録の無い exe (zip の install で置いたもの): よけて MSI を入れ、よけた物を消して 0' $true {
    $r = Invoke-Flow -Have Old -ExeOnly
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall ExeCheck') -and ($r.Exe -eq $exeV) -and ($r.Leftover -eq '') -and
    ($r.Text -like '*前の中身をよけた*')
}
Test-Case 'MSI の SHA-256 が合わなければ msiexec を打たずに 1 で、何も変えない' $true {
    $r = Invoke-Flow -Have Ci -MsiReg $regCi -ServeMsi ([Text.Encoding]::UTF8.GetBytes('tampered msi'))
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download') -and ($r.Exe -eq $exeCi) -and ($r.Leftover -eq '') -and
    ($r.Text -like '*MSI の SHA-256 が固定した値と合わない*') -and ($r.MsiRegAfter.ProductCode -eq $Fix.Ci.Code)
}
Test-Case '落とせなければ 1 で、何も変えない' $true {
    $r = Invoke-Flow -Have Old -MsiReg $regOld -DownloadError 'no network'
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download') -and ($r.Exe -eq $exeOld) -and ($r.Leftover -eq '') -and ($r.Text -like '*落とせなかった: no network*')
}
Test-Case '入れ替えが要るときに link-picker.exe が動いていれば、落とさずに 1 で、窓を閉じるよう PID を出す' $true {
    $r = Invoke-Flow -Have Ci -MsiReg $regCi -Busy 1
    ($r.Code -eq 1) -and ($r.Calls -eq '') -and ($r.Exe -eq $exeCi) -and ($r.Text -like '*1000*') -and ($r.Text -like '*窓*閉じて*')
}
Test-Case '揃っていれば link-picker.exe が動いていても何もしない' $true { $r = Invoke-Flow -Have V -MsiReg $regV -Busy 2; ($r.Code -eq 0) -and ($r.Calls -eq 'ExeCheck') }
Test-Case 'msiexec が落ちた (1625): 前の中身に戻し、ログを残し、Smart App Control と zip の案内を出す' $true {
    $r = Invoke-Flow -Have Ci -MsiReg $regCi -MsiFailCode 1625
    ($r.Code -eq 1) -and ($r.Exe -eq $exeCi) -and ($r.MsiRegAfter.ProductCode -eq $Fix.Ci.Code) -and
    ($r.Text -like '*MSI を入れられなかった (終了コード 1625)*') -and ($r.Text -like '*Smart App Control*') -and
    ($r.Text -like '*installMethod = "zip"*') -and ($r.Text -like '*前の中身に戻した*') -and ($r.Leftover -eq "link-picker.msi-$PID.log")
}
Test-Case '入れた exe が固定した値と合わない: 入れかけた MSI を /x で外し、前の中身に戻して 1' $true {
    $r = Invoke-Flow -Have Old -ExeOnly -MsiBadExe
    ($r.Code -eq 1) -and ($r.Exe -eq $exeOld) -and ($null -eq $r.MsiRegAfter) -and
    ($r.Calls -eq "Download MsiInstall MsiUninstall $($Fix.V.Code)") -and ($r.Text -like '*MSI で入れた link-picker.exe が固定した値と合わない*')
}
Test-Case '/x の後に /i が落ちた: 前の中身に戻し、先に外した MSI は戻せないこと (ブラウザの登録が無い形) と打ち直し方を出す' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV -DesktopShortcut -MsiFailCode 1618
    ($r.Code -eq 1) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode) MsiInstall") -and ($r.Exe -eq $exeV) -and
    ($null -eq $r.MsiRegAfter) -and ($r.Text -like '*前の中身に戻した*') -and
    ($r.Text -like "*⚠️ 先に外した MSI ($($regV.ProductCode)) は戻せない*") -and ($r.Text -like '*Install-LinkPicker -DesktopShortcut を打ち直す*')
}
Test-Case 'MajorUpgrade の /i が落ちた (/x していない): 先に外した MSI の知らせは出さない (Windows Installer が前の登録に戻す)' $true {
    $r = Invoke-Flow -Have Ci -MsiReg $regCi -MsiFailCode 1603
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download MsiInstall') -and ($r.MsiRegAfter.ProductCode -eq $Fix.Ci.Code) -and -not ($r.Text -like '*先に外した MSI*')
}
Test-Case '/x で外せない: /i を打たずに前の中身に戻して 1 (登録はそのまま)' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV -DesktopShortcut -MsiUninstallFailCode 1603
    ($r.Code -eq 1) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode)") -and ($r.Exe -eq $exeV) -and
    ($r.MsiRegAfter.ProductCode -eq $regV.ProductCode) -and ($r.Text -like '*MSI を外せなかった (終了コード 1603)*')
}
Test-Case '前の中身をよけられない (ファイルを開いている): /x も /i も打たずに 1' $true {
    function Move-LinkPickerDirectory { param([string]$Source, [string]$Destination) throw 'The process cannot access the file' }
    try {
        $r = Invoke-Flow -Have Ci -MsiReg $regCi
    } finally {
        function Move-LinkPickerDirectory { param([string]$Source, [string]$Destination) [IO.Directory]::Move($Source, $Destination) }
    }
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download') -and ($r.Exe -eq $exeCi) -and ($r.Text -like '*前の中身をよけられなかった*')
}

# zip (link-picker.exe install) で入れる
Test-Case 'zip: SHA-256 を確かめて展開し、展開した exe の install を LOCALAPPDATA を渡して打ち、置いた exe を確かめて 0' $true {
    $r = Invoke-Flow -Method zip
    ($r.Code -eq 0) -and ($r.Downloads -eq $zipUrl) -and ($r.Calls -eq 'Download ExeInstall ExeCheck') -and
    ($r.InstallEnv -eq $FlowRoot) -and ($r.Exe -eq $exeV) -and ($r.Files -eq 'link-picker.exe') -and ($r.Leftover -eq '') -and
    ($null -eq $r.MsiRegAfter) -and ($r.Text -like '*入れた (zip)*')
}
Test-Case 'zip: 揃っていれば何もしない' $true { $r = Invoke-Flow -Method zip -Have V -ExeOnly; ($r.Code -eq 0) -and ($r.Calls -eq 'ExeCheck') }
Test-Case 'zip: MSI から切り替える: 確かめた後に MSI を /x で外してから install' $true {
    $r = Invoke-Flow -Method zip -Have V -MsiReg $regV
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode) ExeInstall ExeCheck") -and ($null -eq $r.MsiRegAfter) -and ($r.Exe -eq $exeV)
}
Test-Case 'zip: zip の SHA-256 が合わなければ、MSI を外さずに 1' $true {
    $r = Invoke-Flow -Method zip -Have V -MsiReg $regV -ServeZip ([Text.Encoding]::UTF8.GetBytes('tampered zip'))
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download') -and ($r.MsiRegAfter.ProductCode -eq $regV.ProductCode) -and ($r.Leftover -eq '') -and
    ($r.Text -like '*zip の SHA-256 が固定した値と合わない*')
}
Test-Case 'zip: 展開した exe が固定した値と合わなければ、MSI を外さずに 1' $true {
    # V の zip の値だけを、中の exe の違う zip の値にする (zip は合うが、展開した exe が合わない)
    function Get-LinkPickerReleases {
        $t = [ordered]@{}
        foreach ($k in @($script:Old, $script:V, $script:New)) { $f = $script:ByVersion[$k]; $t[$k] = @{ Msi = $f.Msi; Zip = $f.Zip; Exe = $f.Exe; ProductCode = $f.Code } }
        $t[$script:V].Zip = $script:Fix.Bad.Zip
        $t
    }
    $r = Invoke-Flow -Method zip -Have V -MsiReg $regV -ServeZip $Fix.Bad.ZipBytes
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download') -and ($r.MsiRegAfter.ProductCode -eq $regV.ProductCode) -and ($r.Leftover -eq '') -and
    ($r.Text -like '*展開した link-picker.exe が固定した値と合わない*')
}
Test-Case 'zip: 古い exe から上げる: install で上書きする' $true {
    $r = Invoke-Flow -Method zip -Have Old -ExeOnly
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download ExeInstall ExeCheck') -and ($r.Exe -eq $exeV) -and ($r.Leftover -eq '')
}
Test-Case 'zip: install が落ちたら 1 で、出力を出す (MSI を外した後なら、外したことと打ち直し方も)' $true {
    $r = Invoke-Flow -Method zip -Have V -MsiReg $regV -InstallFailCode 1
    ($r.Code -eq 1) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode) ExeInstall") -and
    ($r.Text -like '*link-picker.exe install が落ちた (終了コード 1)*') -and ($r.Text -like '*cannot copy*') -and
    ($r.Text -like '*MSI は外した*') -and ($r.Text -like '*Install-LinkPicker -Method zip*')
}

# MSI に戻す
Test-Case 'zip で置いた exe から MSI に戻す (migrate)' $true {
    $r = Invoke-Flow -Have V -ExeOnly
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall ExeCheck') -and ($r.MsiRegAfter.ProductCode -eq $Fix.V.Code) -and
    ($r.Files -eq 'LICENSE,README.ja.md,README.md,link-picker.exe')
}

Test-Case '前の実行が残した 10 分より古い途中の物は消し、新しいものは残す' 'link-picker.old-new' {
    Remove-Item -LiteralPath $FlowRoot -Recurse -Force -ErrorAction SilentlyContinue
    $stale = Join-Path $FlowParent 'link-picker.old-stale'
    $fresh = Join-Path $FlowParent 'link-picker.old-new'
    Write-TestFile (Join-Path $stale 'x') 'x'
    Write-TestFile (Join-Path $fresh 'x') 'x'
    (Get-Item -LiteralPath $stale).LastWriteTime = (Get-Date).AddMinutes(-30)
    $script:MsiReg = $null
    $script:Busy = @()
    $script:InstallFixture = $Fix.V
    $script:ServeMsi = $Fix.V.MsiBytes
    $script:ServeZip = $Fix.V.ZipBytes
    $script:MsiFailCode = 0
    $script:MsiFailMsg = ''
    $script:MsiBadExe = $false
    $script:MsiUninstallFailCode = 0
    $script:InstallFailCode = 0
    $script:DownloadError = ''
    $script:Shell = 'same'
    $script:Downloads = [Collections.Generic.List[string]]::new()
    $script:Calls = [Collections.Generic.List[string]]::new()
    $script:MsiCalls = [Collections.Generic.List[string]]::new()
    [void]@(Invoke-InstallLinkPicker -Version $V -InstallDir $FlowInstallDir 6>&1)
    (@(Get-ChildItem -LiteralPath $FlowParent -Force | Where-Object { $_.Name -ne 'link-picker' } | ForEach-Object { $_.Name } | Sort-Object)) -join ' '
}

Test-Case 'どの流れでも、パイプラインに出すのは終了コードの 1 つだけ' '1 1 1 1 1 1 1' {
    @(
        (Invoke-Flow -Check).Outputs,
        (Invoke-Flow).Outputs,
        (Invoke-Flow -Have Ci -MsiReg $regCi).Outputs,
        (Invoke-Flow -Have Ci -MsiReg $regCi -MsiFailCode 1625).Outputs,
        (Invoke-Flow -Have New -MsiReg $regNew).Outputs,
        (Invoke-Flow -Method zip -Have V -MsiReg $regV).Outputs,
        (Invoke-Flow -Have V -MsiReg $regV -Shell 'default-off').Outputs
    )
}

Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
