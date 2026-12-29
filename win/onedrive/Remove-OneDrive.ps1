<#
.SYNOPSIS
Windows の OneDrive を外す (winget の Microsoft.OneDrive を uninstall する)。アカウントをリンクしているとき・フォルダーのバックアップを
使っているときは、ファイルを失わないよう外さずに知らせる。

.DESCRIPTION
dotfiles の win/onedrive/Remove-OneDrive.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の Remove-OneDrive
から呼ぶ (win/README.md の「OneDrive を外す」)。runner の手順 onedrive-removal が流す (道具の switch windowsOneDriveRemoval。既定はグループ all のみ on、almost・minimum では off)。

  - 入っているかは OneDrive.exe の置き場所で見る (このユーザーの %LOCALAPPDATA%\Microsoft\OneDrive・PC 全体の Program Files\Microsoft OneDrive)
  - リンクしているかは HKCU\Software\Microsoft\OneDrive\Accounts の下の UserFolder (同期するフォルダー) で、フォルダーのバックアップ
    (デスクトップ・ドキュメント・画像を OneDrive へ移す) は HKCU の User Shell Folders の 3 つの置き場所が OneDrive のフォルダー (UserFolder・
    HKCU\Environment の OneDrive・OneDriveConsumer・OneDriveCommercial・%USERPROFILE%\OneDrive・%USERPROFILE%\OneDrive - <組織>) の
    下にあるかで見る。どちらかなら外さない: リンクの解除とバックアップを止めるのは OneDrive の画面の手作業 (※ の行に手を出す)
  - 外すのは、このユーザーに入っている OneDrive だけ。このログオンで動いている OneDrive を止めてから winget uninstall --id Microsoft.OneDrive
    (管理者の権限は要らない)。OneDrive のフォルダー (%USERPROFILE%\OneDrive) の中のファイルは消さない
  - PC 全体に入っていれば (Program Files)、外すとほかのユーザーにも効くので外さず、※ の行に手を出す

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Check
今の状態を出すだけで、何も変えない。入っていなければ (揃っていれば) 終了コード 0、入っていれば 1、確かめられなければ 2。
#>
[CmdletBinding()]
param(
    [switch]$Check
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Remove-OneDrive.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# OneDrive.exe の置き場所の候補。Scope は User (このユーザーに入れたもの) か Machine (PC 全体に入れたもの。64 ビット・32 ビットの順)。
# 空の値は飛ばす。区切りは \ で組む
function Get-OneDriveExeCandidate {
    param([string]$LocalAppData, [string]$ProgramFiles, [string]$ProgramFilesX86)
    if ($LocalAppData) { [pscustomobject]@{ Scope = 'User'; Path = "$($LocalAppData.TrimEnd('\'))\Microsoft\OneDrive\OneDrive.exe" } }
    foreach ($root in @($ProgramFiles, $ProgramFilesX86)) {
        if ($root) { [pscustomobject]@{ Scope = 'Machine'; Path = "$($root.TrimEnd('\'))\Microsoft OneDrive\OneDrive.exe" } }
    }
}

# フォルダーのバックアップが移す、User Shell Folders の値の名前 (デスクトップ・ドキュメント・画像)
function Get-OneDriveBackupNames { @('Desktop', 'Personal', 'My Pictures') }

# OneDrive が HKCU\Environment に置く、OneDrive のフォルダーの環境変数の名前 (個人用・職場や学校のアカウント)
function Get-OneDriveEnvironmentNames { @('OneDrive', 'OneDriveConsumer', 'OneDriveCommercial') }

# フォルダーのバックアップで OneDrive の下に移っている置き場所 (値の名前 → 展開したパス)。$Roots は OneDrive のフォルダー (アカウントの
# UserFolder と、HKCU\Environment の OneDrive・OneDriveConsumer・OneDriveCommercial)。ほかに、OneDrive が既定で作る
# %USERPROFILE%\OneDrive と %USERPROFILE%\OneDrive - <組織> (職場・学校のアカウント) の下も見る (リンクを解除した後も、移したフォルダーは
# そこに残る。外さない側に倒す)
function Find-OneDriveBackedUpFolders {
    param([hashtable]$ShellFolders, [string[]]$Roots, [string]$UserProfile)
    $rs = @($Roots | Where-Object { $_ } | ForEach-Object { "$_".TrimEnd('\') })
    $default = $null
    if ($UserProfile) { $default = '^' + [regex]::Escape($UserProfile.TrimEnd('\')) + '\\OneDrive( - [^\\]+)?(\\|$)' }
    foreach ($name in (Get-OneDriveBackupNames)) {
        $path = "$($ShellFolders[$name])"
        if (-not $path) { continue }
        $hit = $false
        foreach ($r in $rs) {
            if ($path -ieq $r -or $path.StartsWith("$r\", [System.StringComparison]::OrdinalIgnoreCase)) { $hit = $true; break }
        }
        if (-not $hit -and $default) { $hit = [regex]::IsMatch($path, $default, 'IgnoreCase') }
        if ($hit) { [pscustomobject]@{ Name = $name; Path = $path } }
    }
}

# バックアップするフォルダー (User Shell Folders の値の名前) を、表に出す字にする
function Get-OneDriveBackupLabel {
    param([string]$Name)
    switch ($Name) {
        'Desktop' { return 'デスクトップ' }
        'Personal' { return 'ドキュメント' }
        'My Pictures' { return 'ピクチャ' }
    }
    $Name
}

# リンク・バックアップがあって外さないわけ (締めの行の → の前。runner は締めの表の ⚠ の行にこの字を出す)
function Get-OneDriveKeepReason {
    param([string[]]$Folders, [object[]]$BackedUp)
    $linked = @($Folders | Where-Object { $_ }).Count -gt 0
    $names = @($BackedUp | ForEach-Object { Get-OneDriveBackupLabel -Name $_.Name }) -join '・'
    if ($linked -and $names) { return "OneDrive にリンクしていて、フォルダー ($names) もバックアップしているので外さない" }
    if ($linked) { return 'OneDrive にリンクしているので外さない' }
    "フォルダー ($names) を OneDrive にバックアップしているので外さない"
}

# 状態。Absent (入っていない)・Unknown (入っているが、リンクを読めない。外さない)・Linked (リンクしているかバックアップを使っている。
# 外さない)・Machine (PC 全体に入っている。外すとほかのユーザーにも効くので外さない)・Remove (このユーザーに入っているものを外す)
function Get-OneDriveStatus {
    param([string]$UserExe, [string]$MachineExe, [string[]]$Folders, [object[]]$BackedUp, [string]$ReadError)
    if (-not $UserExe -and -not $MachineExe) { return 'Absent' }
    if ($ReadError) { return 'Unknown' }
    if (@($Folders | Where-Object { $_ }).Count -gt 0 -or @($BackedUp).Count -gt 0) { return 'Linked' }
    if ($MachineExe) { return 'Machine' }
    'Remove'
}

# 終了コード。入っていなければ 0、リンクを読めなければ 2、入っていれば 1
function Get-OneDriveExitCode {
    param([string]$Status)
    switch ($Status) {
        'Absent' { return 0 }
        'Unknown' { return 2 }
    }
    1
}

# 外す winget の引数
function Get-OneDriveUninstallArguments {
    @('uninstall', '--id', 'Microsoft.OneDrive', '--exact', '--source', 'winget', '--accept-source-agreements', '--disable-interactivity')
}

# 状態の表の行 (Text と、直すことがあるかの Warn)
function Format-OneDriveState {
    param($State, [string]$Status)
    [pscustomobject]@{ Text = 'OneDrive (外す。リンクしていれば外さない)'; Warn = $false }
    if ($Status -eq 'Absent') {
        [pscustomobject]@{ Text = '  入っている場所     : 入っていない'; Warn = $false }
        return
    }
    if ($State.UserExe) { [pscustomobject]@{ Text = "  入っている場所     : $($State.UserExe) (このユーザー)"; Warn = $false } }
    if ($State.MachineExe) { [pscustomobject]@{ Text = "  入っている場所     : $($State.MachineExe) (PC 全体)"; Warn = $false } }
    if ($Status -eq 'Unknown') {
        [pscustomobject]@{ Text = "⚠ リンク             : 読めない ($($State.ReadError)。外さない)"; Warn = $true }
        return
    }
    foreach ($f in @($State.Folders | Where-Object { $_ })) {
        [pscustomobject]@{ Text = "⚠ リンクしている     : $f (同期するフォルダー)"; Warn = $true }
    }
    foreach ($b in @($State.BackedUp)) {
        [pscustomobject]@{ Text = "⚠ バックアップしている : $($b.Name) → $($b.Path)"; Warn = $true }
    }
    if ($Status -eq 'Machine') {
        [pscustomobject]@{ Text = '⚠ PC 全体に入っている : 外すとほかのユーザーにも効くので、runner は外さない'; Warn = $true }
    }
    if ($Status -eq 'Remove') {
        [pscustomobject]@{ Text = '⚠ リンク             : していない → 外す'; Warn = $true }
    }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# winget を打ち、出力の行 (進み具合の表示は除く) と終了コードを返す。winget は管へ UTF-8 で書くので、コンソールの文字コードが UTF-8 でなければ
# 打つ間だけ UTF-8 にする (日本語の Windows の既定は CP932。手で打った窓・UAC で昇格し直した子の窓。そのまま読むと進み具合の帯と日本語の
# メッセージが化ける。runner と WSL の wrapper は UTF-8 にしてから流すので替えない)。本文は Install-OpenSSH.ps1 の Invoke-Winget と同じ
# (Install-OpenSSH.Tests.ps1 が突き合わせる)
function Invoke-Winget {
    param([string[]]$Arguments)
    # 5.1 では Stop のままだと、外部コマンドの stderr の 1 行目で止まる
    $ErrorActionPreference = 'Continue'
    if ($env:DOTFILES_WINGET_CACHE_FILE -and (Test-Path -LiteralPath $env:DOTFILES_WINGET_CACHE_FILE -PathType Leaf)) {
        try {
            $cache = Get-Content -LiteralPath $env:DOTFILES_WINGET_CACHE_FILE -Raw -Encoding UTF8 | ConvertFrom-Json
            if (($Arguments.Count -eq 1) -and ($Arguments[0] -ceq '--version') -and ($null -ne $cache.PSObject.Properties['clientVersion']) -and ($null -ne $cache.clientVersion)) {
                $cv = $cache.clientVersion
                return [pscustomobject]@{ ExitCode = [int]$cv.exitCode; Lines = @($cv.lines | ForEach-Object { "$_" }) }
            }
            if (($Arguments.Count -ge 2) -and ($Arguments[0] -ceq 'pin') -and ($Arguments[1] -ceq 'list') -and ($null -ne $cache.PSObject.Properties['pins']) -and ($null -ne $cache.pins)) {
                $pins = $cache.pins
                return [pscustomobject]@{ ExitCode = [int]$pins.exitCode; Lines = @($pins.lines | ForEach-Object { "$_" }) }
            }
            if (($Arguments.Count -ge 4) -and ($Arguments[0] -ceq 'list') -and ($null -ne $cache.PSObject.Properties['list']) -and ($null -ne $cache.list)) {
                $pkgId = $null
                $srcName = 'winget'
                $exact = $false
                for ($i = 1; $i -lt $Arguments.Count; $i++) {
                    if (($Arguments[$i] -ceq '--id') -and (($i + 1) -lt $Arguments.Count)) { $pkgId = $Arguments[$i + 1]; $i++ }
                    elseif (($Arguments[$i] -ceq '--source') -and (($i + 1) -lt $Arguments.Count)) { $srcName = $Arguments[$i + 1]; $i++ }
                    elseif ($Arguments[$i] -ceq '--exact') { $exact = $true }
                }
                if ($pkgId -and $exact -and ($null -ne $cache.list.PSObject.Properties[$srcName]) -and ($null -ne $cache.list.$srcName)) {
                    $entry = $cache.list.$srcName
                    $tokens = @($entry.tokens | ForEach-Object { "$_" })
                    if ($tokens -ccontains $pkgId) {
                        return [pscustomobject]@{ ExitCode = 0; Lines = @() }
                    }
                    $truncated = ($null -ne $entry.PSObject.Properties['truncated']) -and [bool]$entry.truncated
                    if (-not $truncated) {
                        return [pscustomobject]@{ ExitCode = -1978335212; Lines = @() }
                    }
                }
            }
        } catch {
            # キャッシュが読めない・壊れているときは直接 winget を呼ぶ
        }
    }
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
            try { [Console]::OutputEncoding = $saved } catch { }
        }
    }
    [pscustomobject]@{ ExitCode = $code; Lines = @($lines) }
}

# 今の状態を読む (何も変えない)。アカウントの鍵が無いのはリンクしていない。ほかの読めないわけ (アクセスを断られたなど) は ReadError に入れ、
# 外さない側に倒す
function Get-OneDriveState {
    $userExe = $null
    $machineExe = $null
    foreach ($c in @(Get-OneDriveExeCandidate -LocalAppData $env:LOCALAPPDATA -ProgramFiles $env:ProgramFiles -ProgramFilesX86 ${env:ProgramFiles(x86)})) {
        if (-not (Test-Path -LiteralPath $c.Path -PathType Leaf)) { continue }
        if ($c.Scope -eq 'User' -and -not $userExe) { $userExe = $c.Path }
        if ($c.Scope -eq 'Machine' -and -not $machineExe) { $machineExe = $c.Path }
    }
    $readError = $null
    $folders = @()
    $accounts = 'HKCU:\Software\Microsoft\OneDrive\Accounts'
    if (Test-Path -LiteralPath $accounts) {
        try {
            foreach ($k in @(Get-ChildItem -LiteralPath $accounts -ErrorAction Stop)) {
                $v = "$($k.GetValue('UserFolder'))"
                if ($v) { $folders += $v }
            }
        } catch {
            $readError = "OneDrive のアカウント: $($_.Exception.Message)"
        }
    }
    $shell = @{}
    try {
        $key = Get-Item -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders' -ErrorAction Stop
        foreach ($name in (Get-OneDriveBackupNames)) {
            $raw = $key.GetValue($name, $null, 'DoNotExpandEnvironmentNames')
            if ($raw) { $shell[$name] = [Environment]::ExpandEnvironmentVariables("$raw") }
        }
    } catch {
        if (-not $readError) { $readError = "User Shell Folders: $($_.Exception.Message)" }
    }
    $roots = @($folders)
    try {
        $envKey = Get-Item -LiteralPath 'HKCU:\Environment' -ErrorAction Stop
        foreach ($name in (Get-OneDriveEnvironmentNames)) {
            $raw = $envKey.GetValue($name, $null, 'DoNotExpandEnvironmentNames')
            if ($raw) { $roots += [Environment]::ExpandEnvironmentVariables("$raw") }
        }
    } catch {
        # 読めなくても、同期するフォルダーと既定の置き場所 (%USERPROFILE%\OneDrive・OneDrive - <組織>) で見る
        $roots = @($folders)
    }
    [pscustomobject]@{
        UserExe    = $userExe
        MachineExe = $machineExe
        Folders    = $folders
        BackedUp   = @(Find-OneDriveBackedUpFolders -ShellFolders $shell -Roots $roots -UserProfile $env:USERPROFILE)
        ReadError  = $readError
    }
}

# 状態から Get-OneDriveStatus を引く
function Get-OneDriveStateStatus {
    param($State)
    Get-OneDriveStatus -UserExe $State.UserExe -MachineExe $State.MachineExe -Folders $State.Folders -BackedUp $State.BackedUp -ReadError $State.ReadError
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-OneDriveState {
    param($State, [string]$Status)
    foreach ($row in (Format-OneDriveState -State $State -Status $Status)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# 動いている OneDrive のうち、このログオン (セッション) のものを止める (外す前。リンクしていないときだけ呼ぶ)。ほかのユーザーのセッションの
# OneDrive には触らない
function Stop-OneDrive {
    $session = (Get-Process -Id $PID).SessionId
    Get-Process -Name 'OneDrive' -ErrorAction SilentlyContinue |
        Where-Object { $_.SessionId -eq $session } |
        Stop-Process -Force -ErrorAction SilentlyContinue
}

function Invoke-RemoveOneDrive {
    param([switch]$Check)
    $state = Get-OneDriveState
    $status = Get-OneDriveStateStatus -State $state
    Write-OneDriveState -State $state -Status $status
    if ($status -eq 'Absent') {
        Write-Host '揃っている (OneDrive は入っていない)'
        return 0
    }
    if ($status -eq 'Unknown') {
        Write-Host '⚠️ OneDrive にリンクしているかを読めないので外さない → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        Write-Host '※ [段 2: 画面] タスクトレイの OneDrive → 設定 →「アカウント」でリンクしているかを見て、していなければ Windows の「設定」→「アプリ」から Microsoft OneDrive を外す'
        return 2
    }
    if ($status -eq 'Linked') {
        Write-Host "⚠️ $(Get-OneDriveKeepReason -Folders $state.Folders -BackedUp $state.BackedUp) → ※ の手順で直す ⚠️" -ForegroundColor Yellow
        Write-Host '※ [段 1: コマンド] OneDrive のファイルを残したいなら、先に OneDrive の外へ写す (リンクを解除しても、%USERPROFILE%\OneDrive に落としてあるファイルは残る)'
        Write-Host '※ [段 2: 画面] フォルダーのバックアップを止める: タスクトレイの OneDrive → 設定 → 「同期とバックアップ」→「バックアップを管理」で、デスクトップ・ドキュメント・画像を止める'
        Write-Host '※ [段 2: 画面] リンクを解除する: タスクトレイの OneDrive → 設定 → 「アカウント」→「この PC からリンクを解除」。終わったら dotfiles apply --steps onedrive-removal (Remove-OneDrive) を流し直す'
        Write-Host '※ [段 1: コマンド] OneDrive をこのまま使うなら、ホストの値の [tools] に windowsOneDriveRemoval = false を書くと、runner はこの手順を流さなくなる'
        return 1
    }
    if ($status -eq 'Machine') {
        Write-Host '⚠️ OneDrive が PC 全体に入っている (外すとほかのユーザーにも効くので、runner は外さない) → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        Write-Host '※ [段 2: 画面] この PC のほかのユーザーが OneDrive を使っていなければ、Windows の「設定」→「アプリ」→「インストールされているアプリ」の Microsoft OneDrive から外す (UAC の確認が出る)'
        Write-Host '※ [段 1: コマンド] 残すなら、ホストの値の [tools] に windowsOneDriveRemoval = false を書くと、runner はこの手順を流さなくなる'
        return 1
    }
    if ($Check) {
        Write-Host '⚠️ OneDrive が入っている → Remove-OneDrive で揃える (外す) ⚠️' -ForegroundColor Yellow
        return 1
    }

    if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
        Write-Host 'winget が見つからない。Microsoft Store の「アプリ インストーラー」を入れる'
        return 2
    }
    Stop-OneDrive
    $arguments = @(Get-OneDriveUninstallArguments)
    Write-Host "winget $($arguments -join ' ')"
    $result = Invoke-Winget -Arguments $arguments
    $result.Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
    if ($result.ExitCode -ne 0) {
        Write-Host ('winget が失敗した (終了コード 0x{0:X8})' -f $result.ExitCode)
    }

    # 外れたかを読み直して確かめる (OneDriveSetup の後片付けを少し待つ)
    Write-Host ''
    $after = $null
    for ($i = 0; $i -lt 10; $i++) {
        $after = Get-OneDriveState
        if (-not $after.UserExe) { break }
        Start-Sleep -Seconds 1
    }
    $afterStatus = Get-OneDriveStateStatus -State $after
    Write-OneDriveState -State $after -Status $afterStatus
    if ($afterStatus -eq 'Absent') {
        Write-Host '揃えた (OneDrive を外した。%USERPROFILE%\OneDrive の中のファイルは消していない)'
        return 0
    }
    Write-Host '外れなかった。上の出力を見て、Remove-OneDrive を打ち直す (Windows の「設定」→「アプリ」→「インストールされているアプリ」の Microsoft OneDrive から外してもよい)'
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで届かず、
# -Command から呼んだとき外側の exit $LASTEXITCODE が中の winget の 0 を返して成功に見える
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-RemoveOneDrive -Check:$Check)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
