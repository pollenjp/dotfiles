# win/ask-reason/Install-AskReason.ps1 のテスト。Pester は使わない (Install-OpReason.Tests.ps1 と同じ作り)。
# 副作用の無い関数と、ファイルに触る関数 (中身の値・置き場所の入れ替え) を一時ディレクトリで、ネットワークと Windows に触る関数
# (落とす・msiexec・MSI の登録・動いているプロセス) を偽物に差し替えた流れで確かめる。落とす・msiexec の本物の部分は、実機で
# 置き場所を一時ディレクトリに向けて確かめる (win/README.md の「ask-reason」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell nixpkgs#powershell -c pwsh -NoProfile -File win/ask-reason/Install-AskReason.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$ScriptPath = Join-Path $PSScriptRoot 'Install-AskReason.ps1'

# dot-source すると関数だけを読み、本体は走らない (Install-AskReason.ps1 の末尾)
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

# 中身 (相対パスと文字の組) の Tree を、関数を通さずに作る。並べ替えはせず、渡した順 (序数の順に並べて渡す) に行を作る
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

$Dir = 'C:\Users\u\AppData\Local\Programs\ask-reason'

# ---------------------------------------------------------------------------
# 表と落とす先
# ---------------------------------------------------------------------------

# Get-AskReasonReleases: 版ごとの MSI と zip の SHA-256 (Release の .sha256 の中身) と、zip を展開した中身の値
Test-Case '0.1.0 の Zip は Release の ask-reason-windows.zip.sha256 と同じ値' '99f3bb0f89139945a17fec9dccf7107528e9d8ff4e32d4a9979a734bcc28c004' { (Get-AskReasonReleases)['0.1.0'].Zip }
Test-Case '0.1.0 の Tree は Release の zip を展開した中身の値' '1485718238f848e9c606ceb5cfca2ce1df87725224c3dc60e0a922b72758e021' { (Get-AskReasonReleases)['0.1.0'].Tree }
Test-Case '0.1.0 には MSI が無い (MSI は 0.2.0 から)' 'False' { (Get-AskReasonReleases)['0.1.0'].ContainsKey('Msi') }
Test-Case '0.2.0 の Msi は Release の ask-reason-windows.msi.sha256 と同じ値' '0cc82bb54f7ae85d6149cf2019e6b4f2c240cc19a48c874d70bdf644e85d5458' { (Get-AskReasonReleases)['0.2.0'].Msi }
Test-Case '0.2.0 の Zip は Release の ask-reason-windows.zip.sha256 と同じ値' 'f48e372a64e9e6f21e7469937f18a5d3b156dd3643c08c70cc206198dee7402a' { (Get-AskReasonReleases)['0.2.0'].Zip }
Test-Case '0.2.0 の Tree は Release の zip を展開した中身の値' '0d86091e646b33a31ecfbc118648aaf2c8603e7f70f29916b1e41d5e91125673' { (Get-AskReasonReleases)['0.2.0'].Tree }
Test-Case '0.3.0 の Msi は Release の ask-reason-windows.msi.sha256 と同じ値' 'fdbb33e727069d3fe5198345e067e42ae88655b4c1d5381c89e7406897883a26' { (Get-AskReasonReleases)['0.3.0'].Msi }
Test-Case '0.3.0 の Zip は Release の ask-reason-windows.zip.sha256 と同じ値' 'f5c4ce8f8e534af0d6c16a8cc6a714b93ff07a632bc920fb92c1b6abd8c2c5dc' { (Get-AskReasonReleases)['0.3.0'].Zip }
Test-Case '0.3.0 の Tree は Release の zip を展開した中身の値' '186081520b23b42846eb5f241d6de4fe1370d298c7bef5c7e6f240ba55f08b78' { (Get-AskReasonReleases)['0.3.0'].Tree }
Test-Case '0.4.0 の Msi は Release の ask-reason-windows.msi.sha256 と同じ値' 'dd9e8952d6e6e2a68828ef4b27a4c118eb03faa237b55065d7b5454c5ea98c1a' { (Get-AskReasonReleases)['0.4.0'].Msi }
Test-Case '0.4.0 の Zip は Release の ask-reason-windows.zip.sha256 と同じ値' '97c0fc7e1138b89780d17c96a107e4271e684d85f82c3c64657478fae84ff448' { (Get-AskReasonReleases)['0.4.0'].Zip }
Test-Case '0.4.0 の Tree は Release の zip を展開した中身の値' '961798c8aec7f6f8e1725c6312ca5a816609781c7ce650f5aa17ac1ffd25fb84' { (Get-AskReasonReleases)['0.4.0'].Tree }
Test-Case '表のどの版にも Zip と Tree がある' 0 { @((Get-AskReasonReleases).Values | Where-Object { -not ($_.Zip -and $_.Tree) }).Count }
Test-Case '表の値はどれも 64 桁の小文字の 16 進' 0 { @((Get-AskReasonReleases).Values | ForEach-Object { $_.Zip; $_.Tree; if ($_.ContainsKey('Msi')) { $_.Msi } } | Where-Object { "$_" -cnotmatch '^[0-9a-f]{64}$' }).Count }
Test-Case '表の版はどれも X.Y.Z' 0 { @((Get-AskReasonReleases).Keys | Where-Object { "$_" -notmatch '^\d+\.\d+\.\d+$' }).Count }

# -Version の既定値 (固定した版) が表にあり、Msi を持つ。既定値は param の AST から読む (関数からは見えない)
function Get-DefaultVersion {
    $ast = [Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$null, [ref]$null)
    $param = $ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq 'Version' }
    $param.DefaultValue.Value
}
Test-Case '-Version の既定値は表にある' 'True' { (Get-AskReasonReleases).Contains((Get-DefaultVersion)) }
Test-Case '-Version の既定値は Msi を持つ' 'True' { [bool](Get-AskReasonReleases)[(Get-DefaultVersion)]['Msi'] }
# WSL の実行ファイル (repo の nix/pkgs/ask-reason/default.nix の version) と同じ版にそろえる (WSL の側が渡す依頼の形の版が変わった版どうしでは
# 窓が出ない)
Test-Case '-Version の既定値は、WSL の nix/pkgs/ask-reason/default.nix の version と同じ' 'True' {
    $nix = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../../nix/pkgs/ask-reason/default.nix'))
    $m = [regex]::Match($nix, '(?m)^\s*version = "([^"]+)";')
    $m.Success -and ($m.Groups[1].Value -ceq (Get-DefaultVersion))
}

Test-Case '版の Release の MSI の URL' 'https://github.com/pollenjp/ask-reason/releases/download/v0.3.0/ask-reason-windows.msi' { Get-AskReasonDownloadUrl -Version '0.3.0' }
Test-Case 'UpgradeCode は ask-reason の installer/windows/ask-reason.wxs の値' '{83F3A81F-A213-4ECF-8F08-717DC1EF2128}' { Get-AskReasonUpgradeCode }

# ---------------------------------------------------------------------------
# 版を引く・比べる
# ---------------------------------------------------------------------------

$T = [ordered]@{
    '0.1.0' = @{ Zip = 'a' * 64; Tree = 'b' * 64 }
    '0.2.0' = @{ Msi = 'c' * 64; Zip = 'd' * 64; Tree = 'e' * 64 }
}
Test-Case '中身の値から版を引く' '0.2.0' { Find-AskReasonVersion -Releases $T -Tree ('e' * 64) }
Test-Case '中身の値は大文字でも引ける' '0.1.0' { Find-AskReasonVersion -Releases $T -Tree ('B' * 64) }
Test-Case '表に無い中身なら空' '' { Find-AskReasonVersion -Releases $T -Tree ('f' * 64) }
Test-Case '中身の値が空なら空' '' { Find-AskReasonVersion -Releases $T -Tree '' }
Test-Case 'SHA-256 が同じなら真 (大文字小文字は問わない)' 'True True' { Test-AskReasonHashMatch -Expected ('a' * 64) -Actual ('a' * 64); Test-AskReasonHashMatch -Expected ('a' * 64) -Actual ('A' * 64) }
Test-Case 'SHA-256 が違う・どちらかが空なら偽' 'False False False' {
    Test-AskReasonHashMatch -Expected ('a' * 64) -Actual ('b' * 64)
    Test-AskReasonHashMatch -Expected '' -Actual ('a' * 64)
    Test-AskReasonHashMatch -Expected ('a' * 64) -Actual ''
}
Test-Case '4 要素の版を 3 要素に揃える (ほかはそのまま)' '0.2.0 0.2.1 0.2.0.1 abc' {
    ConvertTo-AskReasonShortVersion -Version '0.2.0.0'
    ConvertTo-AskReasonShortVersion -Version '0.2.1'
    ConvertTo-AskReasonShortVersion -Version '0.2.0.1'
    ConvertTo-AskReasonShortVersion -Version 'abc'
}
Test-Case '入れ替えの向き (0.10.0 は 0.9.0 より新しい・読めない版は unknown)' 'up down same unknown unknown' {
    Get-AskReasonDirection -Installed '0.9.0' -Target '0.10.0'
    Get-AskReasonDirection -Installed '0.3.0' -Target '0.2.0'
    Get-AskReasonDirection -Installed '0.2.0' -Target '0.2.0'
    Get-AskReasonDirection -Installed '' -Target '0.2.0'
    Get-AskReasonDirection -Installed 'x' -Target '0.2.0'
}
Test-Case 'MajorUpgrade で上がれるのは登録の版が古いときだけ (同じ版・新しい版・読めない版は外してから入れる)' 'True True False False False False' {
    Test-AskReasonMsiUpgradable -Registered '0.1.0' -Target '0.2.0'
    Test-AskReasonMsiUpgradable -Registered '0.1.0.0' -Target '0.2.0'
    Test-AskReasonMsiUpgradable -Registered '0.2.0.0' -Target '0.2.0'
    Test-AskReasonMsiUpgradable -Registered '0.3.0' -Target '0.2.0'
    Test-AskReasonMsiUpgradable -Registered '' -Target '0.2.0'
    Test-AskReasonMsiUpgradable -Registered 'x' -Target '0.2.0'
}

# ---------------------------------------------------------------------------
# MSI の引数・登録
# ---------------------------------------------------------------------------

Test-Case 'StartMenuShortcut を持つのは 0.3.0 以降 (版を省いたときは真)' 'True True True True False False False' {
    Test-AskReasonSupportsStartMenuShortcut
    Test-AskReasonSupportsStartMenuShortcut -Version '0.3.0'
    Test-AskReasonSupportsStartMenuShortcut -Version '0.3.0.0'
    Test-AskReasonSupportsStartMenuShortcut -Version '0.10.0'
    Test-AskReasonSupportsStartMenuShortcut -Version '0.2.0'
    Test-AskReasonSupportsStartMenuShortcut -Version '0.2.0.0'
    Test-AskReasonSupportsStartMenuShortcut -Version '0.1.0'
}
Test-Case 'MSI の既定 Feature は Core・PathExe・StartMenuShortcut (0.2.0 は Core・PathExe)' 'Core,PathExe,StartMenuShortcut Core,PathExe,StartMenuShortcut Core,PathExe' {
    (Get-AskReasonMsiFeatures) -join ','
    (Get-AskReasonMsiFeatures -Version '0.3.0') -join ','
    (Get-AskReasonMsiFeatures -Version '0.2.0') -join ','
}
Test-Case 'msiexec の引数: 窓を出さずに置き場所と Feature を渡し、空白を含むパスは二重引用符で囲む' '/i "C:\t d\a.msi" /qn /norestart INSTALLFOLDER="C:\Users\u v\Programs\ask-reason" ADDLOCAL=Core,PathExe,StartMenuShortcut /l*v "C:\t d\a.log"' {
    (Get-AskReasonMsiArguments -MsiPath 'C:\t d\a.msi' -InstallDir 'C:\Users\u v\Programs\ask-reason\' -LogPath 'C:\t d\a.log' -Version '0.3.0') -join ' '
}
Test-Case 'msiexec の引数: ログを渡さなければ /l*v を付けない (0.2.0 は StartMenuShortcut を含めない)' '/i "a.msi" /qn /norestart INSTALLFOLDER="C:\p" ADDLOCAL=Core,PathExe,StartMenuShortcut | /i "a.msi" /qn /norestart INSTALLFOLDER="C:\p" ADDLOCAL=Core,PathExe' {
    @(
        ((Get-AskReasonMsiArguments -MsiPath 'a.msi' -InstallDir 'C:\p') -join ' '),
        ((Get-AskReasonMsiArguments -MsiPath 'a.msi' -InstallDir 'C:\p' -Version '0.2.0') -join ' ')
    ) -join ' | '
}
Test-Case 'MSI の登録の置き場所の一致 (末尾の区切りと大文字小文字は問わない・空は一致しない)' 'True True False False' {
    Test-AskReasonMsiPathMatch -RegisteredDir "$Dir\" -InstallDir $Dir
    Test-AskReasonMsiPathMatch -RegisteredDir $Dir.ToUpperInvariant() -InstallDir $Dir
    Test-AskReasonMsiPathMatch -RegisteredDir 'C:\other\ask-reason' -InstallDir $Dir
    Test-AskReasonMsiPathMatch -RegisteredDir '' -InstallDir $Dir
}

$GuidA = '{11111111-2222-3333-4444-555555555555}'
function New-UninstallProps {
    param([string]$Name = 'ask-reason', [string]$Publisher = 'pollenjp', $Wi = 1, [string]$Uninstall = '', [string]$Ver = '0.2.0.0')
    [pscustomobject]@{ DisplayName = $Name; Publisher = $Publisher; WindowsInstaller = $Wi; UninstallString = $Uninstall; DisplayVersion = $Ver }
}
Test-Case 'Uninstall の情報: キーの名前が {GUID} ならそれを ProductCode にする' "$GuidA 0.2.0.0" {
    $e = ConvertFrom-AskReasonUninstallEntry -KeyName $GuidA.ToLowerInvariant() -Props (New-UninstallProps)
    "$($e.ProductCode) $($e.Version)"
}
Test-Case 'Uninstall の情報: 詰めた GUID のキーなら UninstallString から取る' $GuidA {
    (ConvertFrom-AskReasonUninstallEntry -KeyName 'ABCDEF' -Props (New-UninstallProps -Uninstall "MsiExec.exe /X$GuidA")).ProductCode
}
Test-Case 'Uninstall の情報: ほかの製品・MSI でない・ProductCode の取れないものは $null' 'True True True True' {
    $null -eq (ConvertFrom-AskReasonUninstallEntry -KeyName $GuidA -Props (New-UninstallProps -Name 'op-reason'))
    $null -eq (ConvertFrom-AskReasonUninstallEntry -KeyName $GuidA -Props (New-UninstallProps -Publisher 'someone'))
    $null -eq (ConvertFrom-AskReasonUninstallEntry -KeyName $GuidA -Props (New-UninstallProps -Wi 0))
    $null -eq (ConvertFrom-AskReasonUninstallEntry -KeyName 'ABCDEF' -Props (New-UninstallProps))
}
Test-Case 'MSI の登録: 製品と HKCU\Software\pollenjp\ask-reason の値から作る (置き場所の末尾の区切りは落とす)' "$GuidA 0.3.0.0 $Dir True True" {
    $r = ConvertTo-AskReasonMsiRegistration -Product ([pscustomobject]@{ ProductCode = $GuidA; Version = '0.3.0.0' }) -App ([pscustomobject]@{ InstallDir = "$Dir\"; PathExe = 1; StartMenuShortcut = 1 })
    "$($r.ProductCode) $($r.Version) $($r.InstallDir) $($r.PathExe) $($r.StartMenuShortcut)"
}
Test-Case 'MSI の登録: PathExe・StartMenuShortcut の印が無ければ偽・HKCU の値が無ければ置き場所は空' 'False False True' {
    $r = ConvertTo-AskReasonMsiRegistration -Product ([pscustomobject]@{ ProductCode = $GuidA; Version = '0.3.0.0' }) -App $null
    $r.PathExe
    $r.StartMenuShortcut
    $null -eq $r.InstallDir
}
Test-Case 'MSI の登録: 製品が無ければ $null' 'True' { $null -eq (ConvertTo-AskReasonMsiRegistration -Product $null -App $null) }
Test-Case 'Windows でなければ (Linux の pwsh) MSI の登録を読まない ($null)' 'True' {
    function Test-AskReasonWindows { $false }
    $null -eq (Get-AskReasonMsiRegistration)
}

# ---------------------------------------------------------------------------
# することと終了コード
# ---------------------------------------------------------------------------

function New-MsiReg {
    param([string]$Ver = '0.3.0.0', [string]$RegDir = $Dir, [bool]$PathExe = $true, [bool]$StartMenuShortcut = $true, [string]$Code = '')
    $c = if ($Code) { $Code } else { "{MSI-$(ConvertTo-AskReasonShortVersion -Version $Ver)}" }
    [pscustomobject]@{ ProductCode = $c; Version = $Ver; InstallDir = $RegDir; PathExe = $PathExe; StartMenuShortcut = $StartMenuShortcut }
}
Test-Case '置き場所も登録も無ければ install' 'install' { Get-AskReasonPlan -Exists $false -Installed '' -Target '0.3.0' }
Test-Case '置き場所があって登録が無ければ migrate (zip などで置いた中身)' 'migrate migrate' {
    Get-AskReasonPlan -Exists $true -Installed '0.1.0' -Target '0.3.0'
    Get-AskReasonPlan -Exists $true -Installed '0.3.0' -Target '0.3.0'
}
Test-Case '登録だけが残っていれば change' 'change' { Get-AskReasonPlan -Exists $false -Installed '' -Target '0.3.0' -MsiReg (New-MsiReg) }
Test-Case '中身が固定した版と違えば change (表に無い中身も)' 'change change' {
    Get-AskReasonPlan -Exists $true -Installed '0.2.0' -Target '0.3.0' -MsiReg (New-MsiReg)
    Get-AskReasonPlan -Exists $true -Installed '' -Target '0.3.0' -MsiReg (New-MsiReg)
}
Test-Case '登録の版が違えば change' 'change' { Get-AskReasonPlan -Exists $true -Installed '0.3.0' -Target '0.3.0' -MsiReg (New-MsiReg -Ver '0.4.0.0') }
Test-Case 'PathExe または StartMenuShortcut が外れていれば change' 'change change' {
    Get-AskReasonPlan -Exists $true -Installed '0.3.0' -Target '0.3.0' -MsiReg (New-MsiReg -PathExe $false)
    Get-AskReasonPlan -Exists $true -Installed '0.3.0' -Target '0.3.0' -MsiReg (New-MsiReg -StartMenuShortcut $false)
}
Test-Case '0.2.0 では StartMenuShortcut が無くても PathExe があれば none' 'none' {
    Get-AskReasonPlan -Exists $true -Installed '0.2.0' -Target '0.2.0' -MsiReg (New-MsiReg -Ver '0.2.0.0' -StartMenuShortcut $false)
}
Test-Case '中身と登録の版が固定した版で PathExe・StartMenuShortcut もあれば none (同じ版は入れない)' 'none' { Get-AskReasonPlan -Exists $true -Installed '0.3.0' -Target '0.3.0' -MsiReg (New-MsiReg) }
Test-Case '終了コード: install は 3・none は 0・ほかは 1' '3 0 1 1' {
    Get-AskReasonExitCode -State ([pscustomobject]@{ Plan = 'install' })
    Get-AskReasonExitCode -State ([pscustomobject]@{ Plan = 'none' })
    Get-AskReasonExitCode -State ([pscustomobject]@{ Plan = 'change' })
    Get-AskReasonExitCode -State ([pscustomobject]@{ Plan = 'migrate' })
}
Test-Case '置き場所の ask-reason.exe は邪魔・ほかの場所は邪魔でない・パスが読めなければ邪魔' 'True False False True' {
    Test-AskReasonBusyPath -Path "$Dir\ask-reason.exe" -InstallDir $Dir
    Test-AskReasonBusyPath -Path 'C:\other\ask-reason.exe' -InstallDir $Dir
    Test-AskReasonBusyPath -Path "$Dir-old\ask-reason.exe" -InstallDir $Dir
    Test-AskReasonBusyPath -Path '' -InstallDir $Dir
}
Test-Case '前の実行の途中の物の名前 (download・old・msi)' 'True True True False False' {
    Test-AskReasonLeftoverName -Name 'ask-reason.download-12.msi' -Leaf 'ask-reason'
    Test-AskReasonLeftoverName -Name 'ask-reason.old-12' -Leaf 'ask-reason'
    Test-AskReasonLeftoverName -Name 'ask-reason.msi-12.log' -Leaf 'ask-reason'
    Test-AskReasonLeftoverName -Name 'ask-reason' -Leaf 'ask-reason'
    Test-AskReasonLeftoverName -Name 'op-reason.old-12' -Leaf 'ask-reason'
}

# ---------------------------------------------------------------------------
# 状態の表
# ---------------------------------------------------------------------------

function New-State {
    param([hashtable]$Values)
    $s = @{ Exists = $true; Tree = 'x'; Installed = '0.3.0'; MsiReg = (New-MsiReg); OtherMsiReg = $null; Plan = 'none'; Direction = 'same'; BusyCount = 0 }
    foreach ($k in $Values.Keys) { $s[$k] = $Values[$k] }
    [pscustomobject]$s
}
function Get-Rows { param($State, [string]$Target = '0.3.0') @(Format-AskReasonState -State $State -Target $Target -InstallDir $Dir) }
Test-Case '揃っていれば ⚠ の無い 4 行で、見出しに置き場所を出す' "ask-reason (GitHub の Release、$Dir) |  導入方式         : msi (PATH・スタートメニュー) |  入っている版     : 0.3.0 |  固定した版       : 0.3.0 → そのまま" {
    (@((Get-Rows (New-State @{})) | ForEach-Object { $_.Text })) -join ' |'
}
Test-Case '入っていなければ固定した版の行が ⚠ で「入れる」' '  入っている版     : 入っていない ⚠ 固定した版       : 0.3.0 → 入れる' {
    $rows = Get-Rows (New-State @{ Exists = $false; Tree = $null; Installed = $null; MsiReg = $null; Plan = 'install'; Direction = 'unknown' })
    $rows[2].Text; $rows[3].Text
}
Test-Case '古い版は ⚠ で「入れ替える (上げる)」、新しい版は「入れ替える (下げる)」' '⚠ 固定した版       : 0.3.0 → 入れ替える (上げる) ⚠ 固定した版       : 0.3.0 → 入れ替える (下げる)' {
    (Get-Rows (New-State @{ Installed = '0.2.0'; MsiReg = (New-MsiReg -Ver '0.2.0.0' -StartMenuShortcut $false); Plan = 'change'; Direction = 'up' }))[3].Text
    (Get-Rows (New-State @{ Installed = '0.4.0'; MsiReg = (New-MsiReg -Ver '0.4.0.0'); Plan = 'change'; Direction = 'down' }))[3].Text
}
Test-Case 'MSI の登録の無い中身は導入方式が ⚠ (よけてから入れる)' '⚠ 導入方式         : MSI の登録が無い (zip などで置いた中身) → msi (PATH・スタートメニュー) (よけてから入れる)' {
    (Get-Rows (New-State @{ MsiReg = $null; Plan = 'migrate' }))[1].Text
}
Test-Case '同じ版の zip の中身を MSI に移すときは、版の行は ⚠ でなく「そのまま (MSI で入れ直す)」' '  固定した版       : 0.3.0 → そのまま (MSI で入れ直す)' {
    (Get-Rows (New-State @{ MsiReg = $null; Plan = 'migrate' }))[3].Text
}
Test-Case 'StartMenuShortcut が外れていれば導入方式が ⚠ で、版は「そのまま (スタートメニューを足す)」' '⚠ 導入方式         : msi (PATH) → msi (PATH・スタートメニュー) |   固定した版       : 0.3.0 → そのまま (スタートメニューを足す)' {
    $rows = Get-Rows (New-State @{ MsiReg = (New-MsiReg -StartMenuShortcut $false); Plan = 'change' })
    "$($rows[1].Text) | $($rows[3].Text)"
}
Test-Case 'PathExe が外れていれば導入方式が ⚠ で、版は「そのまま (PATH を足す)」' '⚠ 導入方式         : msi (スタートメニュー) → msi (PATH・スタートメニュー) |   固定した版       : 0.3.0 → そのまま (PATH を足す)' {
    $rows = Get-Rows (New-State @{ MsiReg = (New-MsiReg -PathExe $false); Plan = 'change' })
    "$($rows[1].Text) | $($rows[3].Text)"
}
Test-Case 'PathExe と StartMenuShortcut の両方が外れていれば両方足す案内を出す' '⚠ 導入方式         : msi (PATH・スタートメニューなし) → msi (PATH・スタートメニュー) |   固定した版       : 0.3.0 → そのまま (PATH・スタートメニューを足す)' {
    $rows = Get-Rows (New-State @{ MsiReg = (New-MsiReg -PathExe $false -StartMenuShortcut $false); Plan = 'change' })
    "$($rows[1].Text) | $($rows[3].Text)"
}
Test-Case '0.2.0 指定時は「msi (PATH に足す)」として扱い、PathExe 欠けも従来どおり出す' '  導入方式         : msi (PATH に足す) | ⚠ 導入方式         : msi (PATH に足していない) → msi (PATH に足す)' {
    $r1 = Get-Rows (New-State @{ Installed = '0.2.0'; MsiReg = (New-MsiReg -Ver '0.2.0.0' -StartMenuShortcut $false); Plan = 'none' }) -Target '0.2.0'
    $r2 = Get-Rows (New-State @{ Installed = '0.2.0'; MsiReg = (New-MsiReg -Ver '0.2.0.0' -PathExe $false -StartMenuShortcut $false); Plan = 'change' }) -Target '0.2.0'
    "$($r1[1].Text) | $($r2[1].Text)"
}
Test-Case '表のどの版とも合わない中身・読めない中身・登録だけ' '  入っている版     : 不明 (中身が表のどの版とも合わない) |  入っている版     : 不明 (中身を読めない) |  入っている版     : 不明 (置き場所が無く、MSI の登録 (0.3.0) だけがある)' {
    @(
        (Get-Rows (New-State @{ Installed = $null; Tree = 'zzz'; Plan = 'change'; Direction = 'unknown' }))[2].Text,
        (Get-Rows (New-State @{ Installed = $null; Tree = $null; Plan = 'change'; Direction = 'unknown' }))[2].Text,
        (Get-Rows (New-State @{ Exists = $false; Installed = $null; Tree = $null; Plan = 'change'; Direction = 'unknown' }))[2].Text
    ) -join ' |'
}
Test-Case '別の置き場所の MSI の登録は ⚠ の行で出す' "⚠ 別の置き場所の MSI : C:\other\ask-reason (外してから入れる)" {
    (Get-Rows (New-State @{ MsiReg = $null; OtherMsiReg = (New-MsiReg -RegDir 'C:\other\ask-reason'); Exists = $false; Installed = $null; Tree = $null; Plan = 'install' }))[4].Text
}
Test-Case '入れ替えが要るときに動いている ask-reason.exe があれば ※ で添える (揃っていれば添えない)' 'True False' {
    @((Get-Rows (New-State @{ Installed = '0.2.0'; Plan = 'change'; Direction = 'up'; BusyCount = 2 })) | Where-Object { $_.Text -like '※ ask-reason.exe が 2 個動いている*' }).Count -eq 1
    @((Get-Rows (New-State @{ BusyCount = 2 })) | Where-Object { $_.Text -like '※*' }).Count -eq 1
}
Test-Case '直すことがある行だけ Warn が真' 'False False False True' {
    (Get-Rows (New-State @{ Installed = '0.2.0'; MsiReg = (New-MsiReg -Ver '0.2.0.0'); Plan = 'change'; Direction = 'up' })) | ForEach-Object { $_.Warn }
}

# ---------------------------------------------------------------------------
# ファイルに触る関数 (一時ディレクトリ)
# ---------------------------------------------------------------------------

$work = Join-Path ([IO.Path]::GetTempPath()) "install-ask-reason-tests-$PID"
Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $work | Out-Null

$sample = Join-Path $work 'sample.bin'
Write-TestFile $sample 'fake ask-reason.exe 0.2.0'
Test-Case 'ファイルの SHA-256 を小文字で出す' (Get-TestTextSha256 'fake ask-reason.exe 0.2.0') { Get-AskReasonFileHash -Path $sample }
Test-Case '無いファイルなら空' '' { Get-AskReasonFileHash -Path (Join-Path $work 'nothing.bin') }
# PowerShell 7 から起こした Windows PowerShell 5.1 は PSModulePath を継いで 7 の Microsoft.PowerShell.Utility を読み、
# Get-FileHash (5.1 では script の関数) が見つからない (type-clipboard で 2026-11-10 に踏んだ)。その形を偽の関数で作る
Test-Case 'Get-FileHash が見つからない PowerShell でも SHA-256 を出す' (Get-TestTextSha256 'fake ask-reason.exe 0.2.0') {
    function Get-FileHash { throw "The term 'Get-FileHash' is not recognized as the name of a cmdlet" }
    Get-AskReasonFileHash -Path $sample
}

$tree = Join-Path $work 'tree'
Write-TestFile (Join-Path $tree 'ask-reason.exe') 'exe'
Write-TestFile (Join-Path $tree 'SKILL.md') 'skill'
Write-TestFile (Join-Path $tree 'README.md') 'readme'
Write-TestFile (Join-Path $tree 'sub/LICENSE-MIT') 'mit'
$treeWant = Get-TestTree @(@('README.md', 'readme'), @('SKILL.md', 'skill'), @('ask-reason.exe', 'exe'), @('sub/LICENSE-MIT', 'mit'))
Test-Case '中身の値は、相対パスの序数の順の sha256sum の行の SHA-256' $treeWant { Get-AskReasonTreeHash -Dir $tree }
Test-Case '置き場所の末尾に区切りがあっても同じ値' $treeWant { Get-AskReasonTreeHash -Dir "$tree/" }
Test-Case '置き場所が無ければ空' '' { Get-AskReasonTreeHash -Dir (Join-Path $work 'no-such-dir') }
Test-Case '中のファイルが 1 つ変われば値が変わる' 'True' {
    $t2 = Join-Path $work 'tree-changed'
    Copy-Item -LiteralPath $tree -Destination $t2 -Recurse
    Write-TestFile (Join-Path $t2 'ask-reason.exe') 'exe2'
    (Get-AskReasonTreeHash -Dir $t2) -ne $treeWant
}
# Release の zip の中身 (ask-reason-windows/) の値は、win/README.md の「ask-reason の新しい版を出したとき」の sha256sum の行と同じ作り
Test-Case 'Tree の元の文字列は sha256sum の出力と同じ形 (2 つの空白・LF・序数の順)' "$('1' * 64)  B`n$('2' * 64)  a`n" {
    Get-AskReasonTreeText -Entries @{ 'a' = ('2' * 64); 'B' = ('1' * 64) }
}

# ---------------------------------------------------------------------------
# Invoke-InstallAskReason の流れ。落とす・msiexec・MSI の登録・動いているプロセスを偽物に差し替え、置き場所は一時ディレクトリに向ける
# (MSI の SHA-256・中身の値・置き場所の入れ替えは本物のファイルで確かめる)。ここより後ろでは、差し替えた関数の本物は使えない
# ---------------------------------------------------------------------------

# 作り物の中身 (ask-reason-windows/ の 1 フォルダー) と MSI のバイト列。中身の値は関数を通さずに作る (並びは序数の順で渡す)
function New-Fixture {
    param([string]$Tag)
    $content = Join-Path $work "fixture-$Tag/ask-reason-windows"
    Remove-Item -LiteralPath (Split-Path -Parent $content) -Recurse -Force -ErrorAction SilentlyContinue
    $files = @(
        @('README.md', "readme $Tag"),
        @('SKILL.md', "skill $Tag"),
        @('ask-reason.exe', "fake ask-reason.exe $Tag")
    )
    foreach ($f in $files) { Write-TestFile (Join-Path $content $f[0]) $f[1] }
    $msiBytes = [Text.Encoding]::UTF8.GetBytes("fake msi payload $Tag")
    [pscustomobject]@{ Tag = $Tag; Content = $content; Tree = (Get-TestTree $files); MsiBytes = $msiBytes; Msi = (Get-TestSha256 $msiBytes) }
}
$Old = '0.1.0'
$Prev = '0.2.0'
$V = '0.3.0'
$New = '0.4.0'
$Fix = @{
    Old  = New-Fixture -Tag $Old
    Prev = New-Fixture -Tag $Prev
    V    = New-Fixture -Tag $V
    New  = New-Fixture -Tag $New
    Bad  = New-Fixture -Tag 'tampered'
}
$ByVersion = @{ $Old = $Fix.Old; $Prev = $Fix.Prev; $V = $Fix.V; $New = $Fix.New }

$FlowParent = Join-Path $work 'Programs'
$FlowInstallDir = Join-Path $FlowParent 'ask-reason'
$FlowExe = Join-Path $FlowInstallDir 'ask-reason.exe'

# 表は作り物の中身と MSI の値にする (本物の値で落とせるファイルはテストに無い)。0.1.0 は MSI の無い版
function Get-AskReasonReleases {
    [ordered]@{
        $Old  = @{ Zip = ('a' * 64); Tree = $Fix.Old.Tree }
        $Prev = @{ Msi = $Fix.Prev.Msi; Zip = ('b' * 64); Tree = $Fix.Prev.Tree }
        $V    = @{ Msi = $Fix.V.Msi; Zip = ('c' * 64); Tree = $Fix.V.Tree }
        $New  = @{ Msi = $Fix.New.Msi; Zip = ('d' * 64); Tree = $Fix.New.Tree }
    }
}
function Get-AskReasonMsiRegistration { $script:MsiReg }
# msiexec の偽物: /x は登録と置き場所を消す ($script:MsiUninstallFailCode が 0 でなければ、その終了コードで何もしない)。/i は
# $script:InstallFixture の中身を INSTALLFOLDER に置き、登録を作る ($script:MsiFailCode・MsiFailMsg で落ちる。$script:MsiBadTree なら
# 違う中身を置く)。どちらも呼ばれた順を $script:Calls に、引数を $script:MsiCalls に控える
function Invoke-AskReasonMsiExec {
    param([string[]]$Arguments)
    $joined = $Arguments -join ' '
    $script:MsiCalls.Add($joined)
    # /l*v のログを書く (落ちたときに残し、通ったときに消すのを確かめるため)
    for ($i = 0; $i -lt $Arguments.Count - 1; $i++) {
        if ($Arguments[$i] -eq '/l*v') { Write-TestFile $Arguments[$i + 1].Trim('"') "fake msi log: $joined" }
    }
    if ($Arguments[0] -eq '/x') {
        $script:Calls.Add("MsiUninstall $($Arguments[1])")
        if ($script:MsiUninstallFailCode -ne 0) {
            return [pscustomobject]@{ Code = $script:MsiUninstallFailCode; Failure = '' }
        }
        $regDir = "$(Get-AskReasonField $script:MsiReg 'InstallDir')"
        $script:MsiReg = $null
        if ($regDir -and (Test-Path -LiteralPath $regDir)) {
            Remove-Item -LiteralPath $regDir -Recurse -Force -ErrorAction SilentlyContinue
        }
        return [pscustomobject]@{ Code = 0; Failure = '' }
    }
    $script:Calls.Add('MsiInstall')
    if ($script:MsiFailMsg) { return [pscustomobject]@{ Code = $null; Failure = $script:MsiFailMsg } }
    if ($script:MsiFailCode -ne 0) { return [pscustomobject]@{ Code = $script:MsiFailCode; Failure = '' } }
    $targetDir = $null
    $addLocal = @()
    foreach ($a in $Arguments) {
        if ($a -match '^INSTALLFOLDER=(.+)$') { $targetDir = $Matches[1].Trim('"') }
        if ($a -match '^ADDLOCAL=(.+)$') { $addLocal = $Matches[1] -split ',' }
    }
    $src = if ($script:MsiBadTree) { $Fix.Bad.Content } else { $script:InstallFixture.Content }
    if (Test-Path -LiteralPath $targetDir) { Remove-Item -LiteralPath $targetDir -Recurse -Force }
    Copy-Item -LiteralPath $src -Destination $targetDir -Recurse
    $script:MsiReg = [pscustomobject]@{
        ProductCode       = "{MSI-$($script:InstallFixture.Tag)}"
        Version           = "$($script:InstallFixture.Tag).0"
        InstallDir        = $targetDir
        PathExe           = ($addLocal -contains 'PathExe')
        StartMenuShortcut = ($addLocal -contains 'StartMenuShortcut')
    }
    [pscustomobject]@{ Code = 0; Failure = '' }
}
# 落とす: 頼まれた URL を控え、$script:Serve の中身を書く ($script:DownloadError があれば例外)
function Invoke-AskReasonDownload {
    param([string]$Url, [string]$OutFile)
    $script:Downloads.Add($Url)
    $script:Calls.Add('Download')
    if ($script:DownloadError) { throw $script:DownloadError }
    [IO.File]::WriteAllBytes($OutFile, $script:Serve)
}
function Get-AskReasonBusyProcess { param([string]$InstallDir) @($script:Busy) }

# 流れを 1 つ流す。Have は置き場所に置く中身 (Old・V・New・Bad。空なら置かない)、MsiReg は今の登録、Busy は動いている ask-reason.exe の数。
# 結果は終了コード・出力・落とした URL・置き場所の ask-reason.exe の中身・中身の値・隣に残った物・呼ばれた順・終わった後の登録
function Invoke-Flow {
    param(
        [string]$Version = $V,
        [string]$Have = '',
        $MsiReg = $null,
        [switch]$Check,
        [int]$Busy = 0,
        [byte[]]$Serve,
        [int]$MsiFailCode = 0,
        [string]$MsiFailMsg = '',
        [switch]$MsiBadTree,
        [int]$MsiUninstallFailCode = 0,
        [string]$DownloadError = '',
        [string]$InstallDir = $FlowInstallDir,
        # 入っている中身 (-Have) の時刻を何分前にするか (0 なら写した時刻のまま)
        [int]$HaveAgeMinutes = 0
    )
    Remove-Item -LiteralPath $FlowParent -Recurse -Force -ErrorAction SilentlyContinue
    if ($Have) {
        New-Item -ItemType Directory -Force -Path $FlowParent | Out-Null
        Copy-Item -LiteralPath $Fix[$Have].Content -Destination $FlowInstallDir -Recurse
        if ($HaveAgeMinutes) {
            (Get-Item -LiteralPath $FlowInstallDir).LastWriteTime = (Get-Date).AddMinutes(-$HaveAgeMinutes)
        }
    }
    $script:MsiReg = $MsiReg
    $script:Busy = @(for ($i = 0; $i -lt $Busy; $i++) { [pscustomobject]@{ Id = 1000 + $i; Path = $FlowExe } })
    $script:InstallFixture = $ByVersion[$Version]
    $script:Serve = if ($PSBoundParameters.ContainsKey('Serve')) { $Serve } elseif ($script:InstallFixture) { $script:InstallFixture.MsiBytes } else { [byte[]]@() }
    $script:MsiFailCode = $MsiFailCode
    $script:MsiFailMsg = $MsiFailMsg
    $script:MsiBadTree = [bool]$MsiBadTree
    $script:MsiUninstallFailCode = $MsiUninstallFailCode
    $script:DownloadError = $DownloadError
    $script:Downloads = [Collections.Generic.List[string]]::new()
    $script:Calls = [Collections.Generic.List[string]]::new()
    $script:MsiCalls = [Collections.Generic.List[string]]::new()
    $out = @(Invoke-InstallAskReason -Version $Version -Check:$Check -InstallDir $InstallDir 6>&1)
    $leftover = @()
    if (Test-Path -LiteralPath $FlowParent) {
        $leftover = @(Get-ChildItem -LiteralPath $FlowParent -Force | Where-Object { $_.Name -ne 'ask-reason' } | ForEach-Object { $_.Name } | Sort-Object)
    }
    [pscustomobject]@{
        Code         = @($out | Where-Object { $_ -is [int] })[-1]
        Text         = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Downloads    = ($script:Downloads -join ' ')
        Exe          = $(if (Test-Path -LiteralPath $FlowExe) { [IO.File]::ReadAllText($FlowExe) } else { 'none' })
        Tree         = $(if (Test-Path -LiteralPath $FlowInstallDir) { Get-AskReasonTreeHash -Dir $FlowInstallDir } else { 'none' })
        ParentExists = (Test-Path -LiteralPath $FlowParent)
        Leftover     = ($leftover -join ' ')
        # パイプラインに出たもの (Write-Host の行を除く) の数。終了コードの 1 つだけのはず
        Outputs      = @($out | Where-Object { $_ -isnot [System.Management.Automation.InformationRecord] }).Count
        Calls        = ($script:Calls -join ' ')
        MsiCalls     = ($script:MsiCalls -join ' | ')
        MsiRegAfter  = $script:MsiReg
    }
}

$url = 'https://github.com/pollenjp/ask-reason/releases/download/v0.3.0/ask-reason-windows.msi'
$exeV = "fake ask-reason.exe $V"
$exePrev = "fake ask-reason.exe $Prev"
$exeOld = "fake ask-reason.exe $Old"
$exeNew = "fake ask-reason.exe $New"
$regV = New-MsiReg -Ver "$V.0" -RegDir $FlowInstallDir
$regVNoPath = New-MsiReg -Ver "$V.0" -RegDir $FlowInstallDir -PathExe $false
$regVNoShortcut = New-MsiReg -Ver "$V.0" -RegDir $FlowInstallDir -StartMenuShortcut $false
$regPrev = New-MsiReg -Ver "$Prev.0" -RegDir $FlowInstallDir -StartMenuShortcut $false
$regOld = New-MsiReg -Ver "$Old.0" -RegDir $FlowInstallDir -StartMenuShortcut $false
$regNew = New-MsiReg -Ver "$New.0" -RegDir $FlowInstallDir
$regOther = New-MsiReg -Ver "$V.0" -RegDir (Join-Path $work 'other-dir/ask-reason') -Code '{OTHER-MSI}'

# 版を確かめる (何も見ない)
Test-Case '表に無い版は何も見ずに 2' $true {
    $r = Invoke-Flow -Version '9.9.9'
    ($r.Code -eq 2) -and ($r.Calls -eq '') -and ($r.Text -like '*表 (Get-AskReasonReleases) に無い*')
}
Test-Case 'MSI の無い版 (0.1.0) は何も見ずに 2' $true {
    $r = Invoke-Flow -Version $Old
    ($r.Code -eq 2) -and ($r.Calls -eq '') -and ($r.Text -like '*MSI が無い*')
}

# -Check: 何も落とさず、何も変えない
Test-Case '-Check は入っていなければ 3 で、何も落とさず、置き場所も作らない' '3 [] none False' { $r = Invoke-Flow -Check; "$($r.Code) [$($r.Downloads)] $($r.Exe) $($r.ParentExists)" }
Test-Case '-Check の締めは、入っていなければ入れ方を出す' $true { (Invoke-Flow -Check).Text -like '*⚠️ ask-reason が入っていない → Install-AskReason で入れる ⚠️*' }
Test-Case '-Check は揃っていれば 0 で「揃っている」' $true { $r = Invoke-Flow -Have V -MsiReg $regV -Check; ($r.Code -eq 0) -and ($r.Calls -eq '') -and ($r.Text -like '*揃っている*') }
Test-Case '-Check は古い版なら 1 で、入れ替えない' "1 [] $exeOld" { $r = Invoke-Flow -Have Old -MsiReg $regOld -Check; "$($r.Code) [$($r.Downloads)] $($r.Exe)" }
Test-Case '-Check の締めは、差があれば揃え方を出す' $true { (Invoke-Flow -Have Old -MsiReg $regOld -Check).Text -like '*⚠️ 固定した版と揃っていない → Install-AskReason で揃える ⚠️*' }
Test-Case '-Check は MSI の登録の無い中身なら 1 で、MSI に移す締めを出す' $true {
    $r = Invoke-Flow -Have Old -Check
    ($r.Code -eq 1) -and ($r.Calls -eq '') -and ($r.Text -like '*⚠️ MSI の登録の無い中身を MSI に移す → Install-AskReason で揃える ⚠️*')
}
Test-Case '-Check は表のどの版でもない中身なら 1' '1 []' { $r = Invoke-Flow -Have Bad -MsiReg $regV -Check; "$($r.Code) [$($r.Downloads)]" }
Test-Case '-Check は別の置き場所の登録があっても、置き場所が無ければ 3 (入っていない)' '3 1' {
    "$((Invoke-Flow -MsiReg $regOther -Check).Code) $((Invoke-Flow -Have Old -MsiReg $regOther -Check).Code)"
}

# 入れる
Test-Case '入れる: SHA-256 を確かめて msiexec /i … /qn を打ち、中身の値を確かめて 0 (途中の物とログも消す)' $true {
    $r = Invoke-Flow
    ($r.Code -eq 0) -and ($r.Downloads -eq $url) -and ($r.Calls -eq 'Download MsiInstall') -and
    ($r.Exe -eq $exeV) -and ($r.Tree -eq $Fix.V.Tree) -and ($r.Leftover -eq '') -and
    ($r.MsiCalls -like "/i `"*ask-reason.download-$PID.msi`" /qn /norestart INSTALLFOLDER=`"$FlowInstallDir`" ADDLOCAL=Core,PathExe,StartMenuShortcut /l*v *") -and
    ($r.MsiRegAfter.Version -eq "$V.0") -and ($r.MsiRegAfter.PathExe -eq $true) -and ($r.MsiRegAfter.StartMenuShortcut -eq $true) -and ($r.Text -like '*揃った*')
}
Test-Case '古い版 (0.2.0) を指定して入れる: StartMenuShortcut を渡さず Core,PathExe で揃う' $true {
    $r = Invoke-Flow -Version $Prev
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall') -and
    ($r.Exe -eq $exePrev) -and ($r.MsiCalls -like '*ADDLOCAL=Core,PathExe /l*v*') -and
    ($r.MsiRegAfter.Version -eq "$Prev.0") -and ($r.MsiRegAfter.PathExe -eq $true) -and ($r.MsiRegAfter.StartMenuShortcut -eq $false) -and ($r.Text -like '*揃った*')
}
Test-Case '揃っていれば何もしない (落とさない・msiexec を打たない)' $true {
    $r = Invoke-Flow -Have V -MsiReg $regV
    ($r.Code -eq 0) -and ($r.Calls -eq '') -and ($r.Exe -eq $exeV) -and ($r.Text -like '*揃っている。何もしない*')
}
Test-Case 'MSI の SHA-256 が合わなければ msiexec を打たずに 1 で、何も変えない' $true {
    $r = Invoke-Flow -Serve ([Text.Encoding]::UTF8.GetBytes('tampered msi'))
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download') -and ($r.Exe -eq 'none') -and ($r.Leftover -eq '') -and
    ($r.Text -like '*MSI の SHA-256 が固定した値と合わない*') -and -not $r.ParentExists
}
Test-Case '落とせなければ 1 で、何も変えない (前の中身もそのまま)' $true {
    $r = Invoke-Flow -Have Old -MsiReg $regOld -DownloadError 'no network'
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download') -and ($r.Exe -eq $exeOld) -and ($r.Leftover -eq '') -and ($r.Text -like '*落とせなかった: no network*')
}
Test-Case '置き場所を相対パスで渡しても、今の場所から解いた所に入れる' $true {
    Push-Location $work
    try {
        $r = Invoke-Flow -InstallDir 'Programs/ask-reason'
    } finally {
        Pop-Location
    }
    ($r.Code -eq 0) -and ($r.Exe -eq $exeV) -and ($r.MsiCalls -like "*INSTALLFOLDER=`"$FlowInstallDir`"*")
}

# 上げる・下げる・同じ版
Test-Case '古い版の MSI (0.2.0) から上げる: MajorUpgrade に任せ、/x せずに /i で StartMenuShortcut も揃う' $true {
    $r = Invoke-Flow -Have Prev -MsiReg $regPrev
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall') -and ($r.Exe -eq $exeV) -and
    ($r.MsiRegAfter.Version -eq "$V.0") -and ($r.MsiRegAfter.PathExe -eq $true) -and ($r.MsiRegAfter.StartMenuShortcut -eq $true) -and ($r.Leftover -eq '')
}
Test-Case '新しい版の MSI から下げる: 先に /x で外してから /i (MajorUpgrade は下げるのを 1603 で断る)' $true {
    $r = Invoke-Flow -Have New -MsiReg $regNew
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regNew.ProductCode) MsiInstall") -and
    ($r.Exe -eq $exeV) -and ($r.MsiRegAfter.Version -eq "$V.0") -and ($r.Text -like "*登録の版 ($New) から上げられないので、先に外す*")
}
Test-Case '同じ版で PathExe が外れている: よけて /x で外してから PathExe・StartMenuShortcut を付けて /i (同じ版の /i は入れ直しになるため)' $true {
    $r = Invoke-Flow -Have V -MsiReg $regVNoPath
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regVNoPath.ProductCode) MsiInstall") -and
    ($r.MsiCalls -like '*ADDLOCAL=Core,PathExe,StartMenuShortcut*') -and ($r.MsiRegAfter.PathExe -eq $true) -and ($r.MsiRegAfter.StartMenuShortcut -eq $true) -and ($r.Leftover -eq '') -and
    ($r.Text -like '*同じ版の MSI は入れ直せない*')
}
Test-Case '同じ版で StartMenuShortcut が外れている: よけて /x で外してから StartMenuShortcut を付けて /i' $true {
    $r = Invoke-Flow -Have V -MsiReg $regVNoShortcut
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regVNoShortcut.ProductCode) MsiInstall") -and
    ($r.MsiCalls -like '*ADDLOCAL=Core,PathExe,StartMenuShortcut*') -and ($r.MsiRegAfter.PathExe -eq $true) -and ($r.MsiRegAfter.StartMenuShortcut -eq $true) -and ($r.Leftover -eq '') -and
    ($r.Text -like '*同じ版の MSI は入れ直せない*')
}
Test-Case '同じ版の登録があり、中身が表のどの版とも合わない: よけて /x で外してから /i で 0' $true {
    $r = Invoke-Flow -Have Bad -MsiReg $regV
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode) MsiInstall") -and ($r.Exe -eq $exeV) -and ($r.Tree -eq $Fix.V.Tree)
}
Test-Case '同じ版の登録だけが残り、置き場所が無い: /x で外してから /i で 0' $true {
    $r = Invoke-Flow -MsiReg $regV
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode) MsiInstall") -and ($r.Exe -eq $exeV) -and ($r.Leftover -eq '')
}
Test-Case '/x が 1605 (もう登録が無い) なら外せたとみなして /i へ進む' $true {
    $r = Invoke-Flow -Have V -MsiReg $regVNoPath -MsiUninstallFailCode 1605
    ($r.Code -eq 0) -and ($r.Calls -eq "Download MsiUninstall $($regVNoPath.ProductCode) MsiInstall") -and ($r.MsiRegAfter.PathExe -eq $true)
}
Test-Case '同じ版の登録を /x で外せない: /i を打たずに前の中身に戻して 1 (登録はそのまま・/x のわけを出す)' $true {
    $r = Invoke-Flow -Have Bad -MsiReg $regV -MsiUninstallFailCode 1603
    ($r.Code -eq 1) -and ($r.Calls -eq "Download MsiUninstall $($regV.ProductCode)") -and
    ($r.Tree -eq $Fix.Bad.Tree) -and ($r.MsiRegAfter.ProductCode -eq $regV.ProductCode) -and
    ($r.Text -like '*MSI を外せなかった (終了コード 1603)*') -and ($r.Text -like '*前の中身に戻した*') -and
    ($r.Leftover -eq "ask-reason.msi-$PID-uninstall.log")
}
Test-Case '別の置き場所の登録: /x で外してから既定の置き場所に /i' $true {
    $r = Invoke-Flow -MsiReg $regOther
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiUninstall {OTHER-MSI} MsiInstall') -and ($r.Exe -eq $exeV) -and ($r.MsiRegAfter.InstallDir -eq $FlowInstallDir)
}
Test-Case '置き場所の分からない登録 (HKCU\Software\pollenjp\ask-reason が無い) も、別の登録として /x で外してから /i' $true {
    $r = Invoke-Flow -Have Old -MsiReg (New-MsiReg -Ver "$V.0" -RegDir '' -Code '{NO-DIR}')
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiUninstall {NO-DIR} MsiInstall') -and ($r.MsiRegAfter.ProductCode -eq "{MSI-$V}")
}

# MSI の登録の無い中身 (zip を手で置いたものなど) を MSI に移す
Test-Case 'MSI の登録の無い古い中身: よけて MSI を入れ、よけた物を消して 0' $true {
    $r = Invoke-Flow -Have Old
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall') -and ($r.Exe -eq $exeV) -and ($r.Tree -eq $Fix.V.Tree) -and
    ($r.Leftover -eq '') -and ($r.MsiRegAfter.Version -eq "$V.0") -and ($r.Text -like '*前の中身をよけた*') -and ($r.Text -like '*揃った*')
}
Test-Case '同じ版の中身でも、MSI の登録が無ければ MSI で入れ直す' $true {
    $r = Invoke-Flow -Have V
    ($r.Code -eq 0) -and ($r.Calls -eq 'Download MsiInstall') -and ($r.MsiRegAfter.Version -eq "$V.0") -and ($r.Leftover -eq '')
}

# 動いている ask-reason.exe があれば止まる
Test-Case '入れ替えが要るときに ask-reason.exe が動いていれば、落とさずに 1 で、PID を出す' $true {
    $r = Invoke-Flow -Have Old -MsiReg $regOld -Busy 1
    ($r.Code -eq 1) -and ($r.Calls -eq '') -and ($r.Exe -eq $exeOld) -and ($r.MsiRegAfter.ProductCode -eq $regOld.ProductCode) -and ($r.Text -like '*1000*')
}
Test-Case '揃っていれば ask-reason.exe が動いていても何もしないで 0' '0 []' { $r = Invoke-Flow -Have V -MsiReg $regV -Busy 2; "$($r.Code) [$($r.Calls)]" }
Test-Case '入っていないときは ask-reason.exe が動いていても (別の場所のもの) 入れる' 0 { (Invoke-Flow -Busy 1).Code }

# 落ちたら戻す
Test-Case 'msiexec が落ちた (1625): 前の中身に戻し、ログを残して Smart App Control のときの案内を出す' $true {
    $r = Invoke-Flow -Have Old -MsiFailCode 1625
    ($r.Code -eq 1) -and ($r.Exe -eq $exeOld) -and ($r.Tree -eq $Fix.Old.Tree) -and ($null -eq $r.MsiRegAfter) -and
    ($r.Text -like '*MSI を入れられなかった (終了コード 1625)*') -and ($r.Text -like '*Smart App Control*') -and
    ($r.Text -like '*windowsAskReason*') -and ($r.Text -like '*前の中身に戻した*') -and
    ($r.Leftover -eq "ask-reason.msi-$PID.log")
}
Test-Case 'msiexec を起こせない: 前の中身に戻して 1' $true {
    $r = Invoke-Flow -Have Old -MsiFailMsg 'Access is denied.'
    ($r.Code -eq 1) -and ($r.Exe -eq $exeOld) -and ($r.Text -like '*msiexec を起こせなかった: Access is denied.*') -and ($r.Text -like '*前の中身に戻した*')
}
Test-Case '入れた中身が Tree と合わない: 入れかけた MSI を /x で外し、前の中身に戻して 1' $true {
    $r = Invoke-Flow -Have Old -MsiBadTree
    ($r.Code -eq 1) -and ($r.Exe -eq $exeOld) -and ($r.Tree -eq $Fix.Old.Tree) -and ($null -eq $r.MsiRegAfter) -and
    ($r.Calls -eq "Download MsiInstall MsiUninstall {MSI-$V}") -and ($r.Text -like '*MSI で入れた中身が固定した値 (Tree) と合わない*')
}
Test-Case '入れかけた MSI を /x で外せない: 前の中身に戻し、登録が残ったことと外し方を出す' $true {
    $r = Invoke-Flow -Have Old -MsiBadTree -MsiUninstallFailCode 1603
    ($r.Code -eq 1) -and ($r.Exe -eq $exeOld) -and ($r.MsiRegAfter.ProductCode -eq "{MSI-$V}") -and
    ($r.Text -like "*入れかけた MSI の登録 ({MSI-$V}) が残った*") -and ($r.Text -like "*msiexec /x {MSI-$V} /qn /norestart*")
}
Test-Case '置き場所が無いところで Tree が合わない: 入れかけた MSI を外し、親のディレクトリも残さない' $true {
    $r = Invoke-Flow -MsiBadTree
    ($r.Code -eq 1) -and ($r.Calls -eq "Download MsiInstall MsiUninstall {MSI-$V}") -and ($null -eq $r.MsiRegAfter) -and ($r.Exe -eq 'none')
}
Test-Case 'MajorUpgrade の /i が落ちた: 前の版の登録は外さず (Windows Installer が戻す)、前の中身に戻して 1' $true {
    $r = Invoke-Flow -Have Old -MsiReg $regOld -MsiFailCode 1603
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download MsiInstall') -and ($r.Exe -eq $exeOld) -and ($r.MsiRegAfter.ProductCode -eq $regOld.ProductCode)
}
Test-Case '前の中身に戻すのも落ちたら、よけた物を消さずに残して場所を出す' $true {
    function Move-AskReasonDirectory {
        param([string]$Source, [string]$Destination)
        if ($Destination -eq $FlowInstallDir) { throw 'Access denied on restore' }
        [IO.Directory]::Move($Source, $Destination)
    }
    try {
        $r = Invoke-Flow -Have Old -MsiFailCode 1625
    } finally {
        function Move-AskReasonDirectory { param([string]$Source, [string]$Destination) [IO.Directory]::Move($Source, $Destination) }
    }
    ($r.Code -eq 1) -and ($r.Exe -eq 'none') -and ($r.Leftover -like "*ask-reason.old-$PID*") -and
    ($r.Text -like '*前の中身を戻せなかった*') -and ($r.Text -like "*ask-reason.old-$PID*")
}
Test-Case 'よけた前の中身の時刻は今にする (名前を変えても時刻は残るので、並んで流れたほかの実行が 10 分の決まりで消さない)' $true {
    function Move-AskReasonDirectory {
        param([string]$Source, [string]$Destination)
        if ($Destination -eq $FlowInstallDir) { throw 'Access denied on restore' }
        [IO.Directory]::Move($Source, $Destination)
    }
    try {
        $r = Invoke-Flow -Have Old -MsiFailCode 1625 -HaveAgeMinutes 30
    } finally {
        function Move-AskReasonDirectory { param([string]$Source, [string]$Destination) [IO.Directory]::Move($Source, $Destination) }
    }
    $kept = Join-Path $FlowParent "ask-reason.old-$PID"
    ($r.Code -eq 1) -and (Test-Path -LiteralPath $kept) -and ((Get-Item -LiteralPath $kept).LastWriteTime -gt (Get-Date).AddMinutes(-5))
}
Test-Case '前の中身をよけられない (ファイルを開いている): /x も /i も打たずに 1' $true {
    function Move-AskReasonDirectory { param([string]$Source, [string]$Destination) throw 'The process cannot access the file' }
    try {
        $r = Invoke-Flow -Have Old -MsiReg $regOld
    } finally {
        function Move-AskReasonDirectory { param([string]$Source, [string]$Destination) [IO.Directory]::Move($Source, $Destination) }
    }
    ($r.Code -eq 1) -and ($r.Calls -eq 'Download') -and ($r.Exe -eq $exeOld) -and ($r.Text -like '*前の中身をよけられなかった*')
}
Test-Case '前の実行が残した 10 分より古い途中の物は消し、新しいものは残す' 'ask-reason.old-new' {
    Remove-Item -LiteralPath $FlowParent -Recurse -Force -ErrorAction SilentlyContinue
    $stale = Join-Path $FlowParent 'ask-reason.old-stale'
    $fresh = Join-Path $FlowParent 'ask-reason.old-new'
    Write-TestFile (Join-Path $stale 'x') 'x'
    Write-TestFile (Join-Path $fresh 'x') 'x'
    (Get-Item -LiteralPath $stale).LastWriteTime = (Get-Date).AddMinutes(-30)
    $script:MsiReg = $null
    $script:Busy = @()
    $script:InstallFixture = $Fix.V
    $script:Serve = $Fix.V.MsiBytes
    $script:MsiFailCode = 0
    $script:MsiFailMsg = ''
    $script:MsiBadTree = $false
    $script:MsiUninstallFailCode = 0
    $script:DownloadError = ''
    $script:Downloads = [Collections.Generic.List[string]]::new()
    $script:Calls = [Collections.Generic.List[string]]::new()
    $script:MsiCalls = [Collections.Generic.List[string]]::new()
    [void]@(Invoke-InstallAskReason -Version $V -InstallDir $FlowInstallDir 6>&1)
    (@(Get-ChildItem -LiteralPath $FlowParent -Force | Where-Object { $_.Name -ne 'ask-reason' } | ForEach-Object { $_.Name } | Sort-Object)) -join ' '
}

Test-Case 'どの流れでも、パイプラインに出すのは終了コードの 1 つだけ' '1 1 1 1 1 1' {
    @(
        (Invoke-Flow -Check).Outputs,
        (Invoke-Flow).Outputs,
        (Invoke-Flow -Have Old).Outputs,
        (Invoke-Flow -Have Old -MsiFailCode 1625).Outputs,
        (Invoke-Flow -Have New -MsiReg $regNew).Outputs,
        (Invoke-Flow -Have Old -MsiReg $regOld -Busy 1).Outputs
    )
}

Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
