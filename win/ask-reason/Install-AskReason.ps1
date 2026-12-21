<#
.SYNOPSIS
Windows の ask-reason (pollenjp/ask-reason の GitHub の Release の ask-reason-windows.msi) を、決めた版に揃える。

.DESCRIPTION
dotfiles の win/ask-reason/Install-AskReason.ps1 を %USERPROFILE%\.config\powershell\ へ配る。PowerShell では Install-AskReason
(dotfiles.ps1 の関数) と打つ (win/README.md の「ask-reason」)。

ask-reason (自作の OSS) は、AI のコーディング エージェントが人に何かを求めるコマンド (UAC・ブラウザのサインインなど) を打つ直前に、
理由の窓を出す。Windows の ask-reason.exe は、Windows の Claude Code・Codex・agy の hook (runner の手順 claude-hook・codex-hooks・
agy-hooks が登録する) と、WSL の ask-reason (dotfiles の nix/pkgs/ask-reason。Release の Linux の実行ファイル) が窓を出すのに使う。
WSL の実行ファイルと同じ版にそろえる (WSL の側が渡す依頼の形の版が変わった版どうしでは、窓が出ない)。

固定した版の per-user の MSI (管理者の権限も UAC も要らない) を GitHub の Release から落とし、SHA-256 が表 (Get-AskReasonReleases) の
Msi と合うときだけ msiexec /i … /qn で入れる (Feature は Core・PathExe・StartMenuShortcut。PathExe は置き場所をユーザーの PATH の末尾に足し、
StartMenuShortcut は 0.3.0 からスタートメニューに ask-reason のショートカットを置く)。入った
中身が表の Tree と合うことを確かめる。置き場所に中身があれば (zip を手で置いた中身も、前の版の MSI の中身も)、隣へよけてから入れ、
落ちたら入れかけた MSI の登録を外し、よけた中身を戻す。登録済みの MSI が新しい MSI の MajorUpgrade で上がれないとき (登録の版が
固定した版と同じ・新しい・読めない、または別の置き場所の登録) は、先に msiexec /x で外してから入れる (同じ版の /i は入れ直し
(再構成) になり、入れたときの MSI を探して 1603 で落ちうる。新しい版が入っていれば MajorUpgrade が 1603 で断る)。入っている版と
固定した版が同じで、中身と Feature も揃っていれば、何も打たない。

入っている版は、置き場所の中身の Tree (全部のファイルの SHA-256 と相対パスから作る値。Get-AskReasonTreeHash) を表と突き合わせて
決める (MSI は zip と同じ中身を置くので、同じ Tree になる)。ask-reason.exe は署名が無く Smart App Control に止められうるので、
--version は聞かない (hook に登録してよいかは、runner の hook の手順が --version で確かめる)。MSI の登録は Windows Installer の API
(UpgradeCode から。COM を使えなければ Uninstall の情報) から、置き場所と PathExe・StartMenuShortcut の印は MSI が書く
HKCU\Software\pollenjp\ask-reason から読む。動いている ask-reason.exe (開いている窓・hook の途中) があると置き場所を入れ替えられないので、入れ替えが要るときに
動いていれば、何も変えずに止まって知らせる (止めはしない。窓が人の答えを待っているかもしれないため)。記録と規則
(%LOCALAPPDATA%\ask-reason) には触らない。

Smart App Control (SAC) で未署名の MSI が止められる PC では入れられない (ask-reason.exe も同じく止められるので、zip で置いても
使えない)。そのときは落ちた理由とログの場所を出して、何も変えずに止まる。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Version
固定する版。表 (Get-AskReasonReleases) にあって Msi を持つ版。版を上げるときは、表に行を足してここの既定値を変える
(WSL の nix/pkgs/ask-reason/default.nix の version と同じ版にする)。

.PARAMETER Check
今の状態と固定した版との差を出すだけで、何も変えない (ネットワークも使わない)。揃っていれば終了コード 0、差や移しが要れば 1、
入っていなければ 3。

.PARAMETER InstallDir
入れるディレクトリ。既定は %LOCALAPPDATA%\Programs\ask-reason (runner が hook に登録する ask-reason.exe と、WSL の ASK_REASON_EXE の
既定が指す場所)。落としたファイルと途中の物は、その隣 (同じ親ディレクトリ) に置く。既定の置き場所に入っている PC で、ほかの場所へ向けて
-Check を付けずに流すと、登録は同じ UpgradeCode のものを読むので、既定の置き場所の MSI を「別の置き場所の MSI」として外してから入れる
(hook が登録した ask-reason.exe が消え、Claude Code のコマンドが止まる)。ほかの場所へ向けて入れて試すのは、ask-reason の入っていない PC でする。
#>
[CmdletBinding()]
param(
    [string]$Version = '0.4.0',
    [switch]$Check,
    [string]$InstallDir = ''
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-AskReason.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 版ごとの SHA-256 (小文字の 16 進)。
#   Msi   Release に置いた ask-reason-windows.msi.sha256 の中身 (0.2.0 から)
#   Zip   Release に置いた ask-reason-windows.zip.sha256 の中身
#   Tree  zip を展開した ask-reason-windows (と MSI で置いた中身) の値 (Get-AskReasonTreeText の文字列の SHA-256)。入っている版を決めるのに使う
# 版を上げるときは行を足して -Version の既定値を変える。古い版の行は、入っている版を名前で出すために残す (0.1.0 は zip だけ)
function Get-AskReasonReleases {
    [ordered]@{
        '0.1.0' = @{
            Zip  = '99f3bb0f89139945a17fec9dccf7107528e9d8ff4e32d4a9979a734bcc28c004'
            Tree = '1485718238f848e9c606ceb5cfca2ce1df87725224c3dc60e0a922b72758e021'
        }
        '0.2.0' = @{
            Msi  = '0cc82bb54f7ae85d6149cf2019e6b4f2c240cc19a48c874d70bdf644e85d5458'
            Zip  = 'f48e372a64e9e6f21e7469937f18a5d3b156dd3643c08c70cc206198dee7402a'
            Tree = '0d86091e646b33a31ecfbc118648aaf2c8603e7f70f29916b1e41d5e91125673'
        }
        '0.3.0' = @{
            Msi  = 'fdbb33e727069d3fe5198345e067e42ae88655b4c1d5381c89e7406897883a26'
            Zip  = 'f5c4ce8f8e534af0d6c16a8cc6a714b93ff07a632bc920fb92c1b6abd8c2c5dc'
            Tree = '186081520b23b42846eb5f241d6de4fe1370d298c7bef5c7e6f240ba55f08b78'
        }
        '0.4.0' = @{
            Msi  = 'dd9e8952d6e6e2a68828ef4b27a4c118eb03faa237b55065d7b5454c5ea98c1a'
            Zip  = '97c0fc7e1138b89780d17c96a107e4271e684d85f82c3c64657478fae84ff448'
            Tree = '961798c8aec7f6f8e1725c6312ca5a816609781c7ce650f5aa17ac1ffd25fb84'
        }
    }
}

# 版の Release の MSI の URL
function Get-AskReasonDownloadUrl {
    param([string]$Version)
    "https://github.com/pollenjp/ask-reason/releases/download/v$Version/ask-reason-windows.msi"
}

# 中身の値 (Tree) から表の版を引く。無ければ $null (-eq は大文字小文字を区別しない)
function Find-AskReasonVersion {
    param($Releases, [string]$Tree)
    if (-not $Tree) { return $null }
    foreach ($key in $Releases.Keys) {
        if ($Releases[$key].Tree -eq $Tree) { return $key }
    }
    $null
}

# SHA-256 が固定した値と同じか。どちらかが空なら同じと見ない
function Test-AskReasonHashMatch {
    param([string]$Expected, [string]$Actual)
    [bool]($Expected -and $Actual -and ($Expected -eq $Actual))
}

# 中身の一覧 (相対パス → SHA-256) から、Tree の元になる文字列を作る。sha256sum の出力と同じ「<SHA-256>␣␣<相対パス>」の行を、
# 相対パスの序数の順 (ordinal。LC_ALL=C の sort と同じ) に並べ、どの行も LF で終える。相対パスの区切りは /
function Get-AskReasonTreeText {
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
function Get-AskReasonTextHash {
    param([string]$Text)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        -join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($Text)) | ForEach-Object { $_.ToString('x2') })
    } finally {
        $sha.Dispose()
    }
}

# 4 要素の版 (Windows Installer の VersionString。例: 0.2.0.0) を 3 要素 (0.2.0) に揃える。3 要素以下や版でない文字列はそのまま返す
function ConvertTo-AskReasonShortVersion {
    param([string]$Version)
    if (-not $Version) { return '' }
    if ($Version -match '^(\d+\.\d+\.\d+)\.0$') { return $Matches[1] }
    $Version
}

# StrictMode でも、無い欄を読むと $null を返す
function Get-AskReasonField {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    $p = $Object.PSObject.Properties[$Name]
    if ($p) { return $p.Value }
    $null
}

# MSI の登録の置き場所が、目当ての置き場所と同じか (末尾の区切りと大文字小文字を問わない)。登録の置き場所が空なら同じと見ない
function Test-AskReasonMsiPathMatch {
    param([string]$RegisteredDir, [string]$InstallDir)
    if ((-not $RegisteredDir) -or (-not $InstallDir)) { return $false }
    [string]::Equals($RegisteredDir.TrimEnd('\', '/'), $InstallDir.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)
}

# 指定した版の MSI が StartMenuShortcut Feature を持つか (0.3.0 から)。版を省いたときは既定 (最新) として真
function Test-AskReasonSupportsStartMenuShortcut {
    param([string]$Version = '')
    if (-not $Version) { return $true }
    $v = $null
    if (-not [version]::TryParse((ConvertTo-AskReasonShortVersion -Version $Version), [ref]$v)) { return $true }
    $v -ge [version]'0.3.0'
}

# msiexec に ADDLOCAL で渡す Feature (ask-reason の installer/windows/ask-reason.wxs の Feature の Id)。
# PathExe は置き場所をユーザーの PATH の末尾に足す (新しい端末から ask-reason と打て、WSL も wsl --shutdown の後に PATH で見つける)。
# StartMenuShortcut (0.3.0 から) はスタートメニューに ask-reason (設定の窓) のショートカットを置く
function Get-AskReasonMsiFeatures {
    param([string]$Version = '')
    if (Test-AskReasonSupportsStartMenuShortcut -Version $Version) {
        return @('Core', 'PathExe', 'StartMenuShortcut')
    }
    @('Core', 'PathExe')
}

# 現在の MSI 登録の Feature 状態が、望む Feature (PathExe=on、0.3.0 以降は StartMenuShortcut=on も) と一致するか
function Test-AskReasonMsiFeaturesMatch {
    param($MsiReg, [string]$Target = '')
    if (-not $MsiReg) { return $false }
    if (-not [bool](Get-AskReasonField $MsiReg 'PathExe')) { return $false }
    if ((Test-AskReasonSupportsStartMenuShortcut -Version $Target) -and (-not [bool](Get-AskReasonField $MsiReg 'StartMenuShortcut'))) { return $false }
    $true
}

# msiexec.exe に渡す、窓を出さずに入れる引数 (Start-Process -ArgumentList は要素を空白でつなぐだけなので、空白を含みうるパスは
# 二重引用符で囲む)
function Get-AskReasonMsiArguments {
    param(
        [string]$MsiPath,
        [string]$InstallDir,
        [string]$LogPath = '',
        [string]$Version = ''
    )
    $dir = $InstallDir.TrimEnd('\', '/')
    $list = @(
        '/i',
        "`"$MsiPath`"",
        '/qn',
        '/norestart',
        "INSTALLFOLDER=`"$dir`"",
        "ADDLOCAL=$((Get-AskReasonMsiFeatures -Version $Version) -join ',')"
    )
    if ($LogPath) {
        $list += '/l*v'
        $list += "`"$LogPath`""
    }
    $list
}

# 置き場所の中身があるか・入っている版・固定した版・この置き場所の MSI の登録 (無ければ $null) から、することを決める
#   install  入っていない (終了コード 3)
#   migrate  置き場所に中身があるが、MSI の登録が無い (zip を手で置いたものなど。よけてから MSI で入れる。終了コード 1)
#   change   版が違う・中身が表のどの版とも合わない・登録の版が違う・望む Feature が外れている・登録だけが残っている (終了コード 1)
#   none     揃っている (終了コード 0)
function Get-AskReasonPlan {
    param(
        [bool]$Exists,
        [string]$Installed,
        [string]$Target,
        $MsiReg = $null
    )
    if (-not $Exists -and -not $MsiReg) { return 'install' }
    if ($Exists -and -not $MsiReg) { return 'migrate' }
    if (-not $Exists) { return 'change' }
    if ($Installed -cne $Target) { return 'change' }
    if ((ConvertTo-AskReasonShortVersion -Version "$(Get-AskReasonField $MsiReg 'Version')") -cne $Target) { return 'change' }
    if (-not (Test-AskReasonMsiFeaturesMatch -MsiReg $MsiReg -Target $Target)) { return 'change' }
    'none'
}

# 入れ替えの向き。版は X.Y.Z なので [version] で比べる (0.10.0 は 0.9.0 より新しい)
function Get-AskReasonDirection {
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

# 動いている ask-reason.exe が、置き場所を入れ替える邪魔になるか。
# パスが読めない (管理者として動いているなど) ときは、置き場所のものかもしれないので邪魔と見る
function Test-AskReasonBusyPath {
    param([string]$Path, [string]$InstallDir)
    if (-not $Path) { return $true }
    $Path.StartsWith($InstallDir.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)
}

# 終了コード。入っていなければ 3、揃っていれば 0、ほかは 1
function Get-AskReasonExitCode {
    param($State)
    switch ($State.Plan) {
        'install' { 3 }
        'none' { 0 }
        default { 1 }
    }
}

# 前の実行が残した途中の物か (置き場所の隣の <置き場所の名前>.download-*・.old-*・.msi-*)
function Test-AskReasonLeftoverName {
    param([string]$Name, [string]$Leaf)
    foreach ($kind in 'download', 'old', 'msi') {
        if ($Name.StartsWith("$Leaf.$kind-", [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    $false
}

# 登録してある版から、新しい MSI の /i が MajorUpgrade で上がれるか (登録の版が固定した版より古いときだけ)。
# 同じ版は /i が入れ直し (再構成) になりうる (同じ ProductCode なら、入れたときの MSI を探して落ちる)。新しい版は MajorUpgrade が
# 下げるのを断る (1603)。読めない版も上がれないとみなす (どれも先に /x で外す)
function Test-AskReasonMsiUpgradable {
    param([string]$Registered, [string]$Target)
    $r = $null
    $t = $null
    if (-not [version]::TryParse((ConvertTo-AskReasonShortVersion -Version $Registered), [ref]$r)) { return $false }
    if (-not [version]::TryParse($Target, [ref]$t)) { return $false }
    $r -lt $t
}

# Uninstall の情報 (キーの名前と値) が ask-reason の MSI のものなら、ProductCode と版を返す (違えば $null)。
# ProductCode は、キーの名前が {GUID} ならそれ、ほか (UserData の InstallProperties のキーは詰めた GUID) は UninstallString
# (MsiExec.exe /X{GUID} か /I{GUID}) から取る
function ConvertFrom-AskReasonUninstallEntry {
    param([string]$KeyName, $Props)
    if (-not $Props) { return $null }
    if ((Get-AskReasonField $Props 'WindowsInstaller') -ne 1) { return $null }
    if ("$(Get-AskReasonField $Props 'Publisher')" -cne 'pollenjp') { return $null }
    if ("$(Get-AskReasonField $Props 'DisplayName')" -cne 'ask-reason') { return $null }
    $guid = '\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}'
    $code = ''
    if ($KeyName -match "^$guid$") {
        $code = $KeyName
    } elseif ("$(Get-AskReasonField $Props 'UninstallString')" -match $guid) {
        $code = $Matches[0]
    }
    if (-not $code) { return $null }
    [pscustomobject]@{ ProductCode = $code.ToUpperInvariant(); Version = "$(Get-AskReasonField $Props 'DisplayVersion')" }
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。直すことがある行だけ先頭に ⚠ を付け、ほかは 2 字下げる。
# ずれそのものではないこと (動いている ask-reason.exe がある) は ※ で添える
function Format-AskReasonState {
    param($State, [string]$Target, [string]$InstallDir)
    $msiReg = Get-AskReasonField $State 'MsiReg'
    $needShortcut = Test-AskReasonSupportsStartMenuShortcut -Version $Target
    $want = if ($needShortcut) { 'msi (PATH・スタートメニュー)' } else { 'msi (PATH に足す)' }
    $methodWarn = $false
    $methodText = $want
    $missingFeatures = @()
    if ($State.Plan -eq 'migrate') {
        $methodWarn = $true
        $methodText = "MSI の登録が無い (zip などで置いた中身) → $want (よけてから入れる)"
    } elseif ($msiReg -and (-not (Test-AskReasonMsiFeaturesMatch -MsiReg $msiReg -Target $Target))) {
        $methodWarn = $true
        $hasPath = [bool](Get-AskReasonField $msiReg 'PathExe')
        $hasShortcut = [bool](Get-AskReasonField $msiReg 'StartMenuShortcut')
        if (-not $hasPath) { $missingFeatures += 'PATH' }
        if ($needShortcut -and (-not $hasShortcut)) { $missingFeatures += 'スタートメニュー' }
        $curParts = @()
        if ($hasPath) { $curParts += 'PATH' }
        if ($needShortcut -and $hasShortcut) { $curParts += 'スタートメニュー' }
        $curText = if ($curParts.Count -gt 0) {
            "msi ($($curParts -join '・'))"
        } elseif ($needShortcut) {
            'msi (PATH・スタートメニューなし)'
        } else {
            'msi (PATH に足していない)'
        }
        $methodText = "$curText → $want"
    }

    $regVer = ConvertTo-AskReasonShortVersion -Version "$(Get-AskReasonField $msiReg 'Version')"
    $versionSame = ($State.Exists -and ($State.Installed -ceq $Target) -and ((-not $msiReg) -or ($regVer -ceq $Target)))
    $direction = switch ($State.Direction) {
        'up' { ' (上げる)' }
        'down' { ' (下げる)' }
        default { '' }
    }
    $planText = switch ($State.Plan) {
        'install' { '入れる' }
        'migrate' { if ($versionSame) { 'そのまま (MSI で入れ直す)' } else { "入れ替える$direction" } }
        'change' {
            if ($versionSame) {
                $joined = $missingFeatures -join '・'
                if ($joined -eq 'PATH') {
                    'そのまま (PATH を足す)'
                } elseif ($joined) {
                    "そのまま (${joined}を足す)"
                } else {
                    'そのまま'
                }
            } else {
                "入れ替える$direction"
            }
        }
        default { 'そのまま' }
    }
    $versionWarn = ($State.Plan -eq 'install') -or (($State.Plan -in 'change', 'migrate') -and (-not $versionSame))
    $installedText = if ($State.Plan -eq 'install') { '入っていない' }
    elseif (-not $State.Exists) { "不明 (置き場所が無く、MSI の登録 ($regVer) だけがある)" }
    elseif ($State.Installed) { $State.Installed }
    elseif (-not $State.Tree) { '不明 (中身を読めない)' }
    else { '不明 (中身が表のどの版とも合わない)' }
    $rows = @(
        @{ Text = "ask-reason (GitHub の Release、$InstallDir)"; Warn = $false; Indent = $false }
        @{ Text = "導入方式         : $methodText"; Warn = $methodWarn; Indent = $true }
        @{ Text = "入っている版     : $installedText"; Warn = $false; Indent = $true }
        @{ Text = "固定した版       : $Target → $planText"; Warn = $versionWarn; Indent = $true }
    )
    $otherReg = Get-AskReasonField $State 'OtherMsiReg'
    if ($otherReg) {
        $rows += @{ Text = "別の置き場所の MSI : $(Get-AskReasonField $otherReg 'InstallDir') (外してから入れる)"; Warn = $true; Indent = $true }
    }
    foreach ($row in $rows) {
        $prefix = if (-not $row.Indent) { '' } elseif ($row.Warn) { '⚠ ' } else { '  ' }
        [pscustomobject]@{ Text = "$prefix$($row.Text)"; Warn = [bool]$row.Warn }
    }
    if (($State.Plan -in 'change', 'migrate') -and ($State.BusyCount -gt 0)) {
        [pscustomobject]@{ Text = "※ ask-reason.exe が $($State.BusyCount) 個動いている (開いている窓か、hook の途中)。入れ替えるには、窓を閉じるか、そのコマンドが終わってから打ち直す (このスクリプトは止めない)"; Warn = $false }
    }
}

# ---------------------------------------------------------------------------
# ファイル・ネットワーク・Windows に触る関数 (テストでは偽物に差し替えるか、一時ディレクトリで確かめる。実機で入れて試すのは、
# ask-reason の入っていない PC で。上の -InstallDir の説明のとおり、入っている PC でほかの場所へ向けると既定の置き場所の MSI を外す)
# ---------------------------------------------------------------------------

# ファイルの SHA-256 (小文字の 16 進)。読めなければ $null。
# Get-FileHash は使わない。Windows PowerShell 5.1 では script の関数で、PowerShell 7 から起こした 5.1 は
# PSModulePath を継いで 7 の Microsoft.PowerShell.Utility を読み、Get-FileHash が見つからなくなる
function Get-AskReasonFileHash {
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
# (区切りは /) から Get-AskReasonTreeText の文字列を作り、その SHA-256 を返す。ディレクトリが無い・読めないファイルがあれば $null
function Get-AskReasonTreeHash {
    param([string]$Dir)
    if (-not (Test-Path -LiteralPath $Dir -PathType Container)) { return $null }
    $root = [IO.Path]::GetFullPath($Dir).TrimEnd('\', '/')
    $entries = @{}
    try {
        foreach ($file in [IO.Directory]::EnumerateFiles($root, '*', [IO.SearchOption]::AllDirectories)) {
            $hash = Get-AskReasonFileHash -Path $file
            if (-not $hash) { return $null }
            $entries[$file.Substring($root.Length + 1).Replace('\', '/')] = $hash
        }
    } catch {
        return $null
    }
    Get-AskReasonTextHash -Text (Get-AskReasonTreeText -Entries $entries)
}

# URL の中身を OutFile に落とす。落とせなければ例外
function Invoke-AskReasonDownload {
    param([string]$Url, [string]$OutFile)
    # 進み具合の表示は Windows PowerShell 5.1 で落とすのを大きく遅くする
    $ProgressPreference = 'SilentlyContinue'
    # 5.1 (.NET Framework) は既定で TLS 1.2 を使わないことがあり、GitHub に断られる
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }
    Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing -TimeoutSec 120 -ErrorAction Stop
}

# ディレクトリの名前を変える (同じ親ディレクトリの中なので移すだけ)。中のファイルを開いているプロセスがあると例外
function Move-AskReasonDirectory {
    param([string]$Source, [string]$Destination)
    [IO.Directory]::Move($Source, $Destination)
}

# 置き場所を入れ替える邪魔になる、動いている ask-reason.exe (窓のプロセス・hook・run)
function Get-AskReasonBusyProcess {
    param([string]$InstallDir)
    @(Get-Process -Name 'ask-reason' -ErrorAction SilentlyContinue | Where-Object {
            $path = $null
            try { $path = $_.Path } catch { $path = $null }
            Test-AskReasonBusyPath -Path $path -InstallDir $InstallDir
        })
}

# ask-reason の MSI の UpgradeCode (ask-reason の installer/windows/ask-reason.wxs。版を上げても変わらない。ProductCode は build ごとに変わる)
function Get-AskReasonUpgradeCode { '{83F3A81F-A213-4ECF-8F08-717DC1EF2128}' }

# Windows か (Linux の pwsh のテストでは COM も HKCU も無い)。Windows PowerShell 5.1 には $IsWindows が無いので OSVersion で見る
function Test-AskReasonWindows { [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT }

# Windows Installer の API (COM の WindowsInstaller.Installer) で、UpgradeCode に結ばれた製品 (ProductCode と版) を並べる。
# msiexec と同じ登録を読む。PowerShell 7 の COM の遅延束縛は WindowsInstaller.Installer のメソッドを見つけられないことがあるので、
# InvokeMember で呼ぶ (RelatedProducts・ProductInfo・Count・Item はどれも引数つきのプロパティ)。COM を使えなければ例外
function Get-AskReasonMsiRelatedProducts {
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
function Get-AskReasonMsiProductFromRegistry {
    $roots = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall'
    )
    foreach ($root in $roots) {
        if (-not (Test-Path -LiteralPath $root)) { continue }
        foreach ($key in @(Get-ChildItem -LiteralPath $root -ErrorAction SilentlyContinue)) {
            $p = Get-ItemProperty -LiteralPath $key.PSPath -ErrorAction SilentlyContinue
            $entry = ConvertFrom-AskReasonUninstallEntry -KeyName $key.PSChildName -Props $p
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
        $entry = ConvertFrom-AskReasonUninstallEntry -KeyName $key.PSChildName -Props $p
        if ($entry) { return $entry }
    }
    $null
}

# Windows Installer に登録された ask-reason の製品 (ProductCode と版) を返す (無ければ $null)。per-user の MSI の登録は HKCU の Uninstall
# キーに出るとは限らないので (op-reason の MSI で踏んだ)、msiexec と同じ登録を UpgradeCode から API で引き、COM を使えないときだけ
# レジストリを探す
function Get-AskReasonMsiProduct {
    if (-not (Test-AskReasonWindows)) { return $null }
    $products = $null
    try {
        $products = @(Get-AskReasonMsiRelatedProducts -UpgradeCode (Get-AskReasonUpgradeCode))
    } catch {
        $products = $null
    }
    if ($null -eq $products) { return Get-AskReasonMsiProductFromRegistry }
    if ($products.Count -eq 0) { return $null }
    $products[0]
}

# ask-reason の MSI が書く HKCU\Software\pollenjp\ask-reason (InstallDir と、PathExe・StartMenuShortcut の Feature の印) を読む。無ければ $null
function Get-AskReasonAppKey {
    if (-not (Test-AskReasonWindows)) { return $null }
    $appKey = 'HKCU:\Software\pollenjp\ask-reason'
    if (-not (Test-Path -LiteralPath $appKey)) { return $null }
    Get-ItemProperty -LiteralPath $appKey -ErrorAction SilentlyContinue
}

# 製品 (ProductCode と版) と HKCU\Software\pollenjp\ask-reason の値から、MSI の登録の形にする
function ConvertTo-AskReasonMsiRegistration {
    param($Product, $App)
    if (-not $Product) { return $null }
    $rawDir = "$(Get-AskReasonField $App 'InstallDir')"
    $installDir = if ($rawDir) { $rawDir.TrimEnd('\', '/') } else { $null }
    [pscustomobject]@{
        ProductCode       = "$($Product.ProductCode)"
        Version           = "$($Product.Version)"
        InstallDir        = $installDir
        PathExe           = ((Get-AskReasonField $App 'PathExe') -eq 1)
        StartMenuShortcut = ((Get-AskReasonField $App 'StartMenuShortcut') -eq 1)
    }
}

# Windows Installer (per-user の MSI) の登録を読む。登録が無い・Windows でない (Linux の pwsh のテスト) なら $null
function Get-AskReasonMsiRegistration {
    $product = Get-AskReasonMsiProduct
    if (-not $product) { return $null }
    ConvertTo-AskReasonMsiRegistration -Product $product -App (Get-AskReasonAppKey)
}

# msiexec.exe を打って終了コードを返す。起こせなければ Code は $null で Failure にわけ
function Invoke-AskReasonMsiExec {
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
function Remove-AskReasonMsiProduct {
    param([string]$ProductCode, [string]$Why, [string]$LogPath = '')
    $arguments = @('/x', $ProductCode, '/qn', '/norestart')
    if ($LogPath) {
        $arguments += '/l*v'
        $arguments += "`"$LogPath`""
    }
    Write-Host "${Why}: msiexec $($arguments -join ' ')"
    $r = Invoke-AskReasonMsiExec -Arguments $arguments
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
function Get-AskReasonState {
    param(
        [string]$InstallDir,
        [string]$Target,
        $Releases
    )
    $exists = Test-Path -LiteralPath $InstallDir -PathType Container
    $tree = $null
    if ($exists) { $tree = Get-AskReasonTreeHash -Dir $InstallDir }
    $installed = Find-AskReasonVersion -Releases $Releases -Tree $tree
    $rawMsiReg = Get-AskReasonMsiRegistration
    $msiReg = $null
    $otherMsiReg = $null
    if ($rawMsiReg) {
        if (Test-AskReasonMsiPathMatch -RegisteredDir "$(Get-AskReasonField $rawMsiReg 'InstallDir')" -InstallDir $InstallDir) {
            $msiReg = $rawMsiReg
        } else {
            $otherMsiReg = $rawMsiReg
        }
    }
    [pscustomobject]@{
        Exists      = $exists
        Tree        = $tree
        Installed   = $installed
        MsiReg      = $msiReg
        OtherMsiReg = $otherMsiReg
        Plan        = Get-AskReasonPlan -Exists $exists -Installed $installed -Target $Target -MsiReg $msiReg
        Direction   = Get-AskReasonDirection -Installed $installed -Target $Target
        BusyCount   = @(Get-AskReasonBusyProcess -InstallDir $InstallDir).Count
    }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-AskReasonState {
    param($State, [string]$Target, [string]$InstallDir)
    foreach ($row in (Format-AskReasonState -State $State -Target $Target -InstallDir $InstallDir)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# 固定した版の MSI を落として確かめ、置き場所に入れる。入れられたら $true。
# 入れられないときは、わけを出して $false を返し、置き場所を前の中身に戻す (落とした物は消す。入れかけた MSI の登録は外す)
function Save-AskReasonMsi {
    param(
        [string]$Url,
        [string]$ExpectedMsi,
        [string]$ExpectedTree,
        [string]$InstallDir,
        $State,
        [string]$Target
    )
    $parent = Split-Path -Parent $InstallDir
    $leaf = Split-Path -Leaf $InstallDir
    $createdParent = $false
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
        $createdParent = $true
    }
    Get-ChildItem -LiteralPath $parent -Force -ErrorAction SilentlyContinue |
        Where-Object { (Test-AskReasonLeftoverName -Name $_.Name -Leaf $leaf) -and ($_.LastWriteTime -lt (Get-Date).AddMinutes(-10)) } |
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    $download = Join-Path $parent "$leaf.download-$PID.msi"
    $log = Join-Path $parent "$leaf.msi-$PID.log"
    $uninstallLog = Join-Path $parent "$leaf.msi-$PID-uninstall.log"
    $undoLog = Join-Path $parent "$leaf.msi-$PID-undo.log"
    $old = Join-Path $parent "$leaf.old-$PID"
    # KeptCode: 前からあって外していない登録 (MajorUpgrade で上げる前の版。/i が落ちれば Windows Installer が戻す)。
    # 落ちたときに外すのは、それと違う登録 (この実行が入れかけたもの) だけ
    $before = if ($State.MsiReg) { $State.MsiReg } else { $State.OtherMsiReg }
    $tx = @{ KeepOld = $false; KeepLogs = @(); BackedUp = $false; KeptCode = $(if ($before) { "$($before.ProductCode)" } else { '' }) }
    $undo = {
        $now = Get-AskReasonMsiRegistration
        if ($now -and ("$($now.ProductCode)" -ne $tx.KeptCode)) {
            if (-not (Remove-AskReasonMsiProduct -ProductCode $now.ProductCode -Why '入れかけた MSI を外す' -LogPath $undoLog)) {
                $tx.KeepLogs += $undoLog
                Write-Host "⚠️ 入れかけた MSI の登録 ($($now.ProductCode)) が残った。登録だけが残ると、置き場所の中身と食い違う ⚠️" -ForegroundColor Yellow
                Write-Host "  外すには: msiexec /x $($now.ProductCode) /qn /norestart (外した後に Install-AskReason を打ち直す)"
            }
        }
        if (-not $tx.BackedUp) { return }
        if (Test-Path -LiteralPath $InstallDir) {
            Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
        }
        try {
            Move-AskReasonDirectory -Source $old -Destination $InstallDir
            $tx.BackedUp = $false
            Write-Host '前の中身に戻した'
        } catch {
            $tx.KeepOld = $true
            Write-Host "前の中身を戻せなかった: $($_.Exception.Message)"
            Write-Host "前の中身は $old に残してある (中の ask-reason.exe を、手で $InstallDir へ戻せる)"
        }
    }
    try {
        Write-Host "落とす: $Url"
        try {
            Invoke-AskReasonDownload -Url $Url -OutFile $download
        } catch {
            Write-Host "落とせなかった: $($_.Exception.Message)"
            Write-Host '何も変えていない。ネットワークと、上の URL (Release の版と MSI の名前) を確かめて打ち直す'
            return $false
        }
        $actual = Get-AskReasonFileHash -Path $download
        if (-not $actual) {
            Write-Host '落とした物を読めなかった (何も変えていない)。打ち直す'
            return $false
        }
        if (-not (Test-AskReasonHashMatch -Expected $ExpectedMsi -Actual $actual)) {
            Write-Host 'MSI の SHA-256 が固定した値と合わないので入れない (何も変えていない)'
            Write-Host "  固定した値 : $ExpectedMsi"
            Write-Host "  落とした物 : $actual"
            Write-Host 'Release の MSI が差し替えられたか、表の値の書き誤り。どちらかを確かめるまで入れない'
            return $false
        }
        # 今の中身 (zip で置いた中身も MSI の中身も) をよける。/x と /i が置き場所を消しても、落ちたら戻せるように。よけた物の時刻は今に
        # する (名前を変えても時刻は前のままなので、並んで流れたほかの実行が「10 分より古い途中の物」と見て消さないように)
        if ($State.Exists) {
            try {
                Move-AskReasonDirectory -Source $InstallDir -Destination $old
                $tx.BackedUp = $true
                try { (Get-Item -LiteralPath $old -Force).LastWriteTime = Get-Date } catch { }
                Write-Host "前の中身をよけた: $old"
            } catch {
                Write-Host "前の中身をよけられなかった: $($_.Exception.Message)"
                Write-Host 'ask-reason.exe (窓・hook) が動いていれば、終わってから打ち直す (何も変えていない)'
                return $false
            }
        }
        # 新しい MSI の /i で上がれない登録は先に外す
        $uninstall = $null
        if ($State.OtherMsiReg) {
            $uninstall = @{ Code = "$($State.OtherMsiReg.ProductCode)"; Why = '別の置き場所の MSI の登録を外す' }
        } elseif ($State.MsiReg -and -not (Test-AskReasonMsiUpgradable -Registered "$(Get-AskReasonField $State.MsiReg 'Version')" -Target $Target)) {
            $regVer = ConvertTo-AskReasonShortVersion -Version "$(Get-AskReasonField $State.MsiReg 'Version')"
            $why = if ($regVer -ceq $Target) { '同じ版の MSI は入れ直せない (入れたときの MSI を探す) ので、先に外す' } else { "登録の版 ($regVer) から上げられないので、先に外す" }
            $uninstall = @{ Code = "$($State.MsiReg.ProductCode)"; Why = $why }
        }
        if ($uninstall) {
            if (-not (Remove-AskReasonMsiProduct -ProductCode $uninstall.Code -Why $uninstall.Why -LogPath $uninstallLog)) {
                $tx.KeepLogs += $uninstallLog
                . $undo
                return $false
            }
            $tx.KeptCode = ''
        }
        $msiArgs = Get-AskReasonMsiArguments -MsiPath $download -InstallDir $InstallDir -LogPath $log -Version $Target
        Write-Host "MSI を入れる: msiexec $($msiArgs -join ' ')"
        $mr = Invoke-AskReasonMsiExec -Arguments $msiArgs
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
            Write-Host '  Smart App Control が未署名の MSI を止めたなら、この PC では ask-reason を使えない (ask-reason.exe も同じく止められる)。'
            Write-Host '  そのときは、このホストの値の [tools] の windowsAskReason を外す (runner は hook も登録しない)'
            . $undo
            return $false
        }
        $tree = Get-AskReasonTreeHash -Dir $InstallDir
        if (-not (Test-AskReasonHashMatch -Expected $ExpectedTree -Actual $tree)) {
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
        if ($createdParent -and -not (Get-ChildItem -LiteralPath $parent -Force -ErrorAction SilentlyContinue)) {
            Remove-Item -LiteralPath $parent -Force -ErrorAction SilentlyContinue
        }
    }
}

function Invoke-InstallAskReason {
    param(
        [string]$Version,
        [switch]$Check,
        [string]$InstallDir
    )
    $releases = Get-AskReasonReleases
    if (-not $releases.Contains($Version)) {
        Write-Host "版 $Version の SHA-256 が Install-AskReason.ps1 の表 (Get-AskReasonReleases) に無い。表にある版: $(@($releases.Keys) -join ', ')"
        return 2
    }
    if (-not ($releases[$Version].ContainsKey('Msi') -and $releases[$Version]['Msi'])) {
        Write-Host "版 $Version には MSI が無い (MSI は 0.2.0 から)。表で Msi を持つ版を渡す"
        return 2
    }
    # dotfiles-ref.LINT.IfChange(install-dir)
    if (-not $InstallDir) { $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\ask-reason' }
    # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/ask_reason_hook.rs:install-dir, nix/home/modules/ask-reason.nix:install-dir)
    # 相対パスで渡されても、今の場所 (PowerShell の location) から解いた絶対パスにする。
    # [IO.File] などの .NET はプロセスの作業ディレクトリで解くので、相対のまま渡すと別の所を見る
    $InstallDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir).TrimEnd('\', '/')

    $state = Get-AskReasonState -InstallDir $InstallDir -Target $Version -Releases $releases
    Write-AskReasonState -State $state -Target $Version -InstallDir $InstallDir
    $code = Get-AskReasonExitCode -State $state

    # -Check は何も変えない
    if ($Check) {
        switch ($code) {
            0 { Write-Host '揃っている' }
            3 { Write-Host '⚠️ ask-reason が入っていない → Install-AskReason で入れる ⚠️' -ForegroundColor Yellow }
            default {
                if ($state.Plan -eq 'migrate') {
                    Write-Host '⚠️ MSI の登録の無い中身を MSI に移す → Install-AskReason で揃える ⚠️' -ForegroundColor Yellow
                } else {
                    Write-Host '⚠️ 固定した版と揃っていない → Install-AskReason で揃える ⚠️' -ForegroundColor Yellow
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
        $busy = @(Get-AskReasonBusyProcess -InstallDir $InstallDir)
        if ($busy.Count -gt 0) {
            Write-Host 'ask-reason.exe が動いていて置き場所を入れ替えられない。窓を閉じるか、そのコマンドが終わってから打ち直す (このスクリプトは止めない):'
            foreach ($p in $busy) {
                Write-Host "  $($p.Id)  $($p.Path)"
            }
            return 1
        }
    }
    $saved = Save-AskReasonMsi -Url (Get-AskReasonDownloadUrl -Version $Version) -ExpectedMsi $releases[$Version]['Msi'] -ExpectedTree $releases[$Version].Tree -InstallDir $InstallDir -State $state -Target $Version
    if (-not $saved) { return 1 }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $after = Get-AskReasonState -InstallDir $InstallDir -Target $Version -Releases $releases
    Write-AskReasonState -State $after -Target $Version -InstallDir $InstallDir
    if ((Get-AskReasonExitCode -State $after) -eq 0) {
        Write-Host '揃った'
        return 0
    }
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで届かず、
# -Command から呼んだとき外側の exit $LASTEXITCODE が中の外部コマンドの 0 を返して成功に見える
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallAskReason -Version $Version -Check:$Check -InstallDir $InstallDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
