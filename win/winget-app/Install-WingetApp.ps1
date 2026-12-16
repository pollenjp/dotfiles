<#
.SYNOPSIS
winget のアプリ (版を固定しないもの) が入っていなければ入れる。

.DESCRIPTION
dotfiles の win/winget-app/Install-WingetApp.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-WingetApp から呼ぶ (win/README.md の「winget のアプリ」)。runner はアプリごとに -Id・-Name
(と -Source・-Command・-Shortcut) を渡して呼ぶ。

版は固定しない。どのアプリも自分で上がる (アプリの自動更新) か、winget upgrade で上げるので、winget pin も足さない。

見る source は -Source (既定は winget。winget-pkgs の source)。winget の source に無く、Microsoft Store の source にだけあるアプリ (LINE の
XPFCC4CD725961) は -Source msstore を渡す。msstore の source は、使う前に source の同意 (Terms of Transaction。この PC の地域の 2 文字を Store に
送る) を、入れる前にパッケージの同意 (Microsoft Store のライセンス条項とアプリの使用許諾) を求めるので、list には --accept-source-agreements を、
install には --accept-package-agreements も渡して同意する (winget の source にも同じ引数を渡す)。msstore の source が使えない PC (winget source list に
無い・組織の方針で止めている) では winget list が答えないので、確かめられない扱い (終了コード 2) になり、入れにいかない。

入っているかは 2 つで見て、どちらかで見つかれば何もしない (winget 以外で入れたものも数える):

  - winget list --id <Id> --exact --source <Source> が見つける (winget が「アプリと機能」の一覧・MSIX を manifest と突き合わせる。winget が
    入れたものは、入れたときの記録でも突き合わせる)
  - -Command を渡したときは、そのコマンドが PATH で引ける (1Password CLI の op など。手で置いたものも数える)

winget list が答えられない (winget が無い・ほかの終了コード) うえ、コマンドでも見つからなければ、入っているか分からないので入れにいかない
(終了コード 2)。

-Shortcut を渡したときは、このユーザーのスタートメニュー (%APPDATA%\Microsoft\Windows\Start Menu\Programs\<Shortcut>.lnk) にショートカットも
置く (winget の portable は exe を置いて PATH に足すだけで、スタートメニューのショートカットを作らない。スタートメニューの検索は PATH を見ない)。
ショートカットが無い・指す先が今の exe と違う (winget upgrade で置き場所が変わったなど) ときは、入っていても終了コード 1 で
「→ <手で打つ形> で揃える」を出し、付けずに打てば作り直す (runner は引数なしで流す)。指す先は、winget の置き場所
(%LOCALAPPDATA%\Microsoft\WinGet\Packages\<Id>_<source>\ の下の <Command>.exe) の exe そのもの。置き場所の名前に版は入らないので
winget upgrade でも変わらない。WinGet\Links の別名は指さない (開発者モードでない Windows では winget が symlink を作れず、Links は空のまま
置き場所を PATH に足す)。置き場所に無ければ、PATH (このプロセスの PATH と、ユーザー・PC 全体の PATH) で引いた <Command>.exe を、symlink なら
その先へたどって指す。アイコンは exe のもの (IconLocation に exe を書く)。このユーザーのフォルダーに置くので、UAC は出ない。

入れるのは winget install --id <Id> --exact --source <Source>。版・scope・インストーラーの種類は名指ししない (winget が選ぶ)。--silent を
付けないので、machine スコープのインストーラーは UAC の確認と進み具合の小さな窓を出す (per-machine の MSI は、管理者でない PowerShell
から quiet で流すと UAC が出ずに落ちる。Install-Tailscale.ps1 と同じ)。user スコープのインストーラー・portable・MSIX は UAC を出さない。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Id
winget のパッケージの ID (voidtools.Everything など)。

.PARAMETER Name
状態の表と締めの行に出す名前。省くと Id。

.PARAMETER Source
winget の source。winget (既定) か msstore (Microsoft Store。LINE の XPFCC4CD725961 など、winget の source に無いアプリ)。ほかの名前は
受けない (終了コード 2)。既定でないときは、状態の表に source の行を足し、手で打つ形にも -Source を添える。

.PARAMETER Command
PATH で引くコマンドの名前 (op など)。引ければ、winget の一覧に無くても入っているとみる。

.PARAMETER Shortcut
このユーザーのスタートメニューに置くショートカットの名前 (Rufus なら Rufus.lnk)。-Command も渡す (exe の名前を <Command>.exe とみる)。
portable の GUI アプリ向け (インストーラーで入るアプリは、インストーラーがショートカットを作る)。

.PARAMETER Check
入っているかを出すだけで、何も変えない。入っていれば終了コード 0、入っていなければ 3、確かめられなければ 2。-Shortcut を渡したときは、入っているが
ショートカットが無い・指す先が違えば 1 (付けずに打てば作る)。

.PARAMETER IfMissing
入っていなければ入れる。入っていれば -Check と同じ (runner の手順が使う)。
版を固定しないので揃えることが他に無く、付けずに打っても同じことをする。
#>
[CmdletBinding()]
param(
    [string]$Id = '',
    [string]$Name = '',
    [string]$Source = 'winget',
    [string]$Command = '',
    [string]$Shortcut = '',
    [switch]$Check,
    [switch]$IfMissing
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-WingetApp.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 受ける source の名前 (winget と msstore だけ)
function Test-WingetAppSourceName {
    param([string]$SourceName)
    $SourceName -in @('winget', 'msstore')
}

# 入っているかを見る winget の引数。source を 1 つに絞る (既定の winget なら、msstore の source の同意と取得を挟まない)。msstore の source の
# 同意 (Terms of Transaction) は --accept-source-agreements で済ませる
function Get-WingetAppListArguments {
    param([string]$PackageId, [string]$SourceName = 'winget')
    @('list', '--id', $PackageId, '--exact', '--source', $SourceName, '--accept-source-agreements', '--disable-interactivity')
}

# 入れる winget の引数。版・scope・インストーラーの種類は名指ししない (そのときの最新を、winget が選ぶ形で入れる)。--silent は付けない
# (machine スコープのインストーラーに UAC を出させるため。上の説明)。パッケージの同意 (msstore なら Microsoft Store のライセンス条項と
# アプリの使用許諾) は --accept-package-agreements で済ませる
function Get-WingetAppInstallArguments {
    param([string]$PackageId, [string]$SourceName = 'winget')
    @('install', '--id', $PackageId, '--exact', '--source', $SourceName,
        '--accept-source-agreements', '--accept-package-agreements', '--disable-interactivity')
}

# winget list の終了コードを読む。0 は入っている、0x8A150014 (APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND。符号付きで -1978335212) は
# 入っていない、ほかは分からない
function ConvertFrom-WingetListExitCode {
    param([int]$ExitCode)
    if ($ExitCode -eq 0) { return 'Installed' }
    if ($ExitCode -eq -1978335212) { return 'Missing' }
    'Unknown'
}

# 2 つのパスが同じか (Windows のパスは大文字小文字を見分けない。末尾の \ は落とす)
function Test-WingetAppSamePath {
    param([string]$Left, [string]$Right)
    if (-not $Left -or -not $Right) { return $false }
    [string]::Equals($Left.TrimEnd('\', '/'), $Right.TrimEnd('\', '/'), [System.StringComparison]::OrdinalIgnoreCase)
}

# スタートメニューのショートカットの状態。Ok (今の exe を指す)・Missing (無い)・Stale (指す先が今の exe と違う)・NoExe (exe が見つからない。作れない)
function Get-WingetAppShortcutStatus {
    param([string]$ExePath, [bool]$LinkExists, [string]$LinkTarget)
    if (-not $ExePath) { return 'NoExe' }
    if (-not $LinkExists) { return 'Missing' }
    if (Test-WingetAppSamePath -Left $LinkTarget -Right $ExePath) { return 'Ok' }
    'Stale'
}

# winget が portable を置く場所の根 (このユーザーの分と PC 全体の分)。この下の <Id>_<source> に入る
function Get-WingetAppPackageRoots {
    param([string]$LocalAppData, [string]$ProgramFiles)
    $roots = @()
    if ($LocalAppData) { $roots += (Join-Path (Join-Path (Join-Path $LocalAppData 'Microsoft') 'WinGet') 'Packages') }
    if ($ProgramFiles) { $roots += (Join-Path (Join-Path $ProgramFiles 'WinGet') 'Packages') }
    $roots
}

# ショートカットが指す exe を探す。先に winget の置き場所 (<根>\<Id>_* の下の <Command>.exe。浅いものから)、無ければ PATH の
# ディレクトリの <Command>.exe (symlink ならその先)。見つからなければ $null
function Find-WingetAppExe {
    param([string]$PackageId, [string]$CommandName, [string[]]$PackageRoots, [string[]]$PathDirs)
    $exeName = "$CommandName.exe"
    foreach ($root in @($PackageRoots)) {
        if (-not $root -or -not (Test-Path -LiteralPath $root -PathType Container)) { continue }
        $dirs = @(Get-ChildItem -LiteralPath $root -Directory -Force -ErrorAction SilentlyContinue |
                Where-Object { $_.Name.StartsWith("$($PackageId)_", [System.StringComparison]::OrdinalIgnoreCase) } |
                Sort-Object Name)
        foreach ($dir in $dirs) {
            $found = @(Get-ChildItem -LiteralPath $dir.FullName -Recurse -File -Force -ErrorAction SilentlyContinue |
                    Where-Object { [string]::Equals($_.Name, $exeName, [System.StringComparison]::OrdinalIgnoreCase) } |
                    Sort-Object @{ Expression = { ($_.FullName -split '[\\/]').Count } }, FullName)
            if ($found.Count -gt 0) { return $found[0].FullName }
        }
    }
    foreach ($dir in @($PathDirs)) {
        if (-not $dir) { continue }
        $candidate = Join-Path $dir $exeName
        if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) { continue }
        $item = Get-Item -LiteralPath $candidate -Force
        if ($item.LinkType -eq 'SymbolicLink' -and @($item.Target).Count -gt 0) {
            $target = "$(@($item.Target)[0])"
            if (-not [System.IO.Path]::IsPathRooted($target)) { $target = Join-Path $dir $target }
            if (Test-Path -LiteralPath $target -PathType Leaf) { return (Get-Item -LiteralPath $target -Force).FullName }
            continue
        }
        return $item.FullName
    }
    $null
}

# 終了コード。winget の一覧にあるか PATH でコマンドが引ければ 0、どちらでも見つからず winget が答えなかったら 2 (確かめられない)、
# 入っていなければ 3。入っていても、-Shortcut を渡してショートカットが今の exe を指していなければ 1 (揃える。exe が見つからなければ ※ の手順)
function Get-WingetAppExitCode {
    param($State)
    if ($State.Listed -eq 'Installed' -or $State.CommandPath) {
        if ($State.Shortcut -and $State.Shortcut.Status -ne 'Ok') { return 1 }
        return 0
    }
    if ($State.Listed -eq 'Missing') { return 3 }
    2
}

# 手で打つ形 (Install-WingetApp -Id <ID> [-Source <source>] [-Command <コマンド>] [-Shortcut <名前>])。締めの行と打ち直し方に出す。
# -Source は既定 (winget) でないときだけ添える
function Format-WingetAppCommand {
    param([string]$PackageId, [string]$CommandName, [string]$ShortcutName = '', [string]$SourceName = 'winget')
    $text = "Install-WingetApp -Id $PackageId"
    if ($SourceName -and $SourceName -ne 'winget') { $text += " -Source $SourceName" }
    if ($CommandName) { $text += " -Command $CommandName" }
    if ($ShortcutName) { $text += " -Shortcut $ShortcutName" }
    $text
}

# 確かめられない (終了コード 2) ときの ※ の行。その source を名指しした winget list を打つ形を出す。msstore は、source が使えない PC のことも添える
function Format-WingetAppUnverifiedNote {
    param([string]$PackageId, [string]$SourceName = 'winget')
    $note = "※ winget が無ければ Microsoft Store の「アプリ インストーラー」を入れる。あれば winget list --id $PackageId --exact --source $SourceName を打って、答えを確かめる"
    if ($SourceName -eq 'msstore') {
        $note += ' (msstore の source が winget source list に無い・組織の方針で Microsoft Store の source を止めている PC では入れられない。そのホストではホストの値の [tools] でこのアプリの switch を off にする)'
    }
    $note
}

# ショートカットの締めの行 (終了コード 1 のとき)。作れるなら「→ <手で打つ形> で揃える」、exe が見つからなければ「→ ※ の手順で直す」と ※ の行
function Format-WingetAppShortcutClosing {
    param($Shortcut, [string]$DisplayName, [string]$Self, [string]$PackageId, [string]$CommandName)
    switch ($Shortcut.Status) {
        'Missing' { @("⚠️ $DisplayName のスタートメニューのショートカットが無い → $Self で揃える ⚠️") }
        'Stale' { @("⚠️ $DisplayName のスタートメニューのショートカットの指す先が今の exe と違う → $Self で揃える ⚠️") }
        default {
            @("⚠️ $DisplayName の $CommandName.exe が見つからず、スタートメニューのショートカットを作れない → ※ の手順で直す ⚠️",
                "※ [段 1: コマンド] winget list --id $PackageId --exact で入っているかを見る。winget の置き場所 (%LOCALAPPDATA%\Microsoft\WinGet\Packages\$($PackageId)_*) に $CommandName.exe が無ければ、winget uninstall --id $PackageId --exact で外してから dotfiles apply を流し直す")
        }
    }
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。入っていない・確かめられないときは ⚠ を付ける。既定 (winget) でない source は、見出しの
# 次に source の行を足す (見出しの字は変えない。runner が見出しとして探す)
function Format-WingetAppState {
    param($State, [string]$DisplayName, [string]$PackageId, [string]$CommandName, [string]$SourceName = 'winget')
    [pscustomobject]@{ Text = "$DisplayName (winget の $PackageId。版は固定しない)"; Warn = $false }
    if ($SourceName -and $SourceName -ne 'winget') {
        $label = if ($SourceName -eq 'msstore') { 'msstore (Microsoft Store)' } else { $SourceName }
        [pscustomobject]@{ Text = "  source         : $label"; Warn = $false }
    }
    $listed = switch ($State.Listed) {
        'Installed' { 'ある' }
        'Missing' { '無い' }
        default { "確かめられない ($($State.ListError))" }
    }
    $code = Get-WingetAppExitCode -State $State
    [pscustomobject]@{ Text = "  winget の一覧   : $listed"; Warn = $false }
    if ($CommandName) {
        $where = if ($State.CommandPath) { $State.CommandPath } else { '引けない' }
        [pscustomobject]@{ Text = "  PATH の $CommandName : $where"; Warn = $false }
    }
    $sc = $State.Shortcut
    if ($sc) {
        $target = if (-not $sc.Exists) { '無い' } elseif ($sc.Target) { $sc.Target } else { '(読めない)' }
        $exe = if ($sc.Exe) { $sc.Exe } else { '見つからない' }
        [pscustomobject]@{ Text = "  スタートメニュー : $($sc.Path)"; Warn = $false }
        [pscustomobject]@{ Text = "    指す先       : $target"; Warn = $false }
        [pscustomobject]@{ Text = "    今の exe     : $exe"; Warn = $false }
    }
    if ($code -eq 1) {
        [pscustomobject]@{ Text = '  入っている     : はい (版はアプリか winget upgrade で上げる)'; Warn = $false }
        $why = switch ($sc.Status) {
            'Missing' { '無い → 作る (このユーザーのフォルダー。UAC は出ない)' }
            'Stale' { '指す先が今の exe と違う → 作り直す' }
            default { 'exe が見つからないので作れない' }
        }
        [pscustomobject]@{ Text = "⚠ ショートカット : $why"; Warn = $true }
    } elseif ($code -eq 3) {
        [pscustomobject]@{ Text = '⚠ 入っている     : いいえ → winget で入れる (machine スコープのものは UAC の確認が出る)'; Warn = $true }
    } elseif ($code -eq 2) {
        [pscustomobject]@{ Text = '⚠ 入っている     : 確かめられない (winget が答えない。入れにいかない)'; Warn = $true }
    } else {
        [pscustomobject]@{ Text = '  入っている     : はい (版はアプリか winget upgrade で上げる)'; Warn = $false }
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

# このユーザーのスタートメニューのプログラムのフォルダー (%APPDATA%\Microsoft\Windows\Start Menu\Programs)
function Get-WingetAppProgramsDir {
    [Environment]::GetFolderPath([Environment+SpecialFolder]::Programs)
}

# PATH のディレクトリ。このプロセスの PATH に、ユーザーと PC 全体の PATH (レジストリの今の値) を足す (このプロセスより後に winget が足したものも引く)
function Get-WingetAppPathDirs {
    $all = @($env:PATH)
    foreach ($scope in @('User', 'Machine')) {
        try { $all += [Environment]::GetEnvironmentVariable('PATH', $scope) } catch { }
    }
    @($all | Where-Object { $_ } | ForEach-Object { $_ -split ';' } | Where-Object { $_ } |
            ForEach-Object { [Environment]::ExpandEnvironmentVariables($_) } | Select-Object -Unique)
}

# ショートカット (.lnk) の指す先を読む。読めなければ $null
function Get-WingetAppShortcutTarget {
    param([string]$LinkPath)
    try {
        $shell = New-Object -ComObject WScript.Shell
        $shell.CreateShortcut($LinkPath).TargetPath
    } catch {
        $null
    }
}

# ショートカットを書く (あれば書き直す)。指す先・作業フォルダー・アイコンは exe
function Set-WingetAppShortcut {
    param([string]$LinkPath, [string]$ExePath, [string]$Description)
    $dir = Split-Path -Parent $LinkPath
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($LinkPath)
    $link.TargetPath = $ExePath
    $link.WorkingDirectory = Split-Path -Parent $ExePath
    $link.IconLocation = "$ExePath,0"
    $link.Description = $Description
    $link.Save()
}

# ショートカットの状態を読む (何も変えない)
function Get-WingetAppShortcutState {
    param([string]$PackageId, [string]$CommandName, [string]$ShortcutName)
    $linkPath = Join-Path (Get-WingetAppProgramsDir) "$ShortcutName.lnk"
    $roots = Get-WingetAppPackageRoots -LocalAppData $env:LOCALAPPDATA -ProgramFiles $env:ProgramFiles
    $exe = Find-WingetAppExe -PackageId $PackageId -CommandName $CommandName -PackageRoots $roots -PathDirs (Get-WingetAppPathDirs)
    $exists = Test-Path -LiteralPath $linkPath -PathType Leaf
    $target = if ($exists) { Get-WingetAppShortcutTarget -LinkPath $linkPath } else { $null }
    [pscustomobject]@{
        Path = $linkPath; Exists = $exists; Target = $target; Exe = $exe
        Status = (Get-WingetAppShortcutStatus -ExePath $exe -LinkExists $exists -LinkTarget $target)
    }
}

# 今の状態を読む (何も変えない)。winget が無ければ winget の一覧は確かめられない扱い
function Get-WingetAppState {
    param([string]$PackageId, [string]$CommandName, [string]$ShortcutName = '', [string]$SourceName = 'winget')
    $listed = 'Unknown'
    $listError = 'winget が見つからない'
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        $result = Invoke-Winget -Arguments @(Get-WingetAppListArguments -PackageId $PackageId -SourceName $SourceName)
        $listed = ConvertFrom-WingetListExitCode -ExitCode $result.ExitCode
        $listError = 'winget list の終了コード 0x{0:X8}' -f $result.ExitCode
    }
    $commandPath = $null
    if ($CommandName) {
        $found = Get-Command $CommandName -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found) { $commandPath = $found.Source }
    }
    $shortcut = $null
    if ($ShortcutName) { $shortcut = Get-WingetAppShortcutState -PackageId $PackageId -CommandName $CommandName -ShortcutName $ShortcutName }
    [pscustomobject]@{ Listed = $listed; ListError = $listError; CommandPath = $commandPath; Shortcut = $shortcut }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-WingetAppState {
    param($State, [string]$DisplayName, [string]$PackageId, [string]$CommandName, [string]$SourceName = 'winget')
    foreach ($row in (Format-WingetAppState -State $State -DisplayName $DisplayName -PackageId $PackageId -CommandName $CommandName -SourceName $SourceName)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

# ショートカットを今の exe に向けて書き、読み直して確かめる。揃えば 0、揃わなければ 1
function Repair-WingetAppShortcut {
    param($State, [string]$PackageId, [string]$DisplayName, [string]$CommandName, [string]$ShortcutName, [string]$Self, [string]$SourceName = 'winget')
    $sc = $State.Shortcut
    Write-Host "スタートメニューに $($sc.Path) を書く (指す先: $($sc.Exe))"
    try {
        Set-WingetAppShortcut -LinkPath $sc.Path -ExePath $sc.Exe -Description $DisplayName
    } catch {
        Write-Host "ショートカットを書けなかった: $($_.Exception.Message)"
    }
    Write-Host ''
    $again = Get-WingetAppState -PackageId $PackageId -CommandName $CommandName -ShortcutName $ShortcutName -SourceName $SourceName
    Write-WingetAppState -State $again -DisplayName $DisplayName -PackageId $PackageId -CommandName $CommandName -SourceName $SourceName
    if ((Get-WingetAppExitCode -State $again) -eq 0) {
        Write-Host 'ショートカットを作った (スタートメニューで名前を検索すると出る)'
        return 0
    }
    Write-Host "ショートカットを作れなかった。上の行を見て、$Self を打ち直す (dotfiles apply でも、もう一度作りにいく)"
    return 1
}

function Invoke-InstallWingetApp {
    param([string]$PackageId, [string]$DisplayName, [string]$CommandName, [string]$ShortcutName = '', [string]$SourceName = 'winget', [switch]$Check)
    if (-not $PackageId) {
        Write-Host '-Id に winget のパッケージの ID を渡す (例: Install-WingetApp -Id voidtools.Everything -Check)'
        return 2
    }
    if (-not $SourceName) { $SourceName = 'winget' }
    if (-not (Test-WingetAppSourceName -SourceName $SourceName)) {
        Write-Host "-Source には winget か msstore を渡す (省くと winget。例: Install-WingetApp -Id XPFCC4CD725961 -Source msstore -Check)。渡されたのは $SourceName"
        return 2
    }
    # 大文字小文字は見ない (-in と同じ)。手で打つ形と winget の引数は小文字にそろえる
    $SourceName = $SourceName.ToLowerInvariant()
    if ($ShortcutName -and -not $CommandName) {
        Write-Host '-Shortcut には -Command も渡す (exe の名前を <Command>.exe とみる。例: Install-WingetApp -Id Rufus.Rufus -Command rufus -Shortcut Rufus)'
        return 2
    }
    if (-not $DisplayName) { $DisplayName = $PackageId }
    # 締めの行と打ち直し方に出す、手で打つ形 (runner は「→ <この形> で入れる」「→ <この形> で揃える」を読む)
    $self = Format-WingetAppCommand -PackageId $PackageId -CommandName $CommandName -ShortcutName $ShortcutName -SourceName $SourceName

    $state = Get-WingetAppState -PackageId $PackageId -CommandName $CommandName -ShortcutName $ShortcutName -SourceName $SourceName
    Write-WingetAppState -State $state -DisplayName $DisplayName -PackageId $PackageId -CommandName $CommandName -SourceName $SourceName
    $code = Get-WingetAppExitCode -State $state

    # 入っていれば何もしない (-Check でも、付けなくても)。-Check は入っていなくても何も変えない
    if ($code -eq 0) {
        Write-Host '入っている'
        return 0
    }
    # 確かめられなければ、入れにいかない (入っているのに、もう 1 つ入れるのを避ける)
    if ($code -eq 2) {
        Write-Host "⚠️ $DisplayName が入っているか確かめられない → ※ の手順で直す ⚠️" -ForegroundColor Yellow
        Write-Host (Format-WingetAppUnverifiedNote -PackageId $PackageId -SourceName $SourceName)
        return 2
    }
    # 入っているが、スタートメニューのショートカットが無い・指す先が違う。-Check と exe が見つからないときは締めの行だけ、ほかは書き直す
    if ($code -eq 1) {
        if ($Check -or $state.Shortcut.Status -eq 'NoExe') {
            $closing = @(Format-WingetAppShortcutClosing -Shortcut $state.Shortcut -DisplayName $DisplayName -Self $self -PackageId $PackageId -CommandName $CommandName)
            Write-Host $closing[0] -ForegroundColor Yellow
            $closing | Select-Object -Skip 1 | ForEach-Object { Write-Host $_ }
            return 1
        }
        return (Repair-WingetAppShortcut -State $state -PackageId $PackageId -DisplayName $DisplayName -CommandName $CommandName -ShortcutName $ShortcutName -Self $self -SourceName $SourceName)
    }
    if ($Check) {
        Write-Host "⚠️ $DisplayName が入っていない → $self で入れる ⚠️" -ForegroundColor Yellow
        return $code
    }

    $arguments = @(Get-WingetAppInstallArguments -PackageId $PackageId -SourceName $SourceName)
    Write-Host 'machine スコープのインストーラーなら、Windows のデスクトップに UAC の確認が出る。「はい」を押す'
    Write-Host "winget $($arguments -join ' ')"
    $result = Invoke-Winget -Arguments $arguments
    $result.Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
    if ($result.ExitCode -ne 0) {
        Write-Host ('winget が失敗した (終了コード 0x{0:X8})。UAC で「いいえ」を押したなら、{1} を打ち直す' -f $result.ExitCode, $self)
    }

    # 入ったかを読み直して確かめる
    Write-Host ''
    $after = Get-WingetAppState -PackageId $PackageId -CommandName $CommandName -ShortcutName $ShortcutName -SourceName $SourceName
    Write-WingetAppState -State $after -DisplayName $DisplayName -PackageId $PackageId -CommandName $CommandName -SourceName $SourceName
    $afterCode = Get-WingetAppExitCode -State $after
    if ($afterCode -eq 0) {
        Write-Host '入った'
        return 0
    }
    # 入ったが、ショートカットがまだ無い (-Shortcut を渡したとき)
    if ($afterCode -eq 1) {
        if ($after.Shortcut.Status -eq 'NoExe') {
            $closing = @(Format-WingetAppShortcutClosing -Shortcut $after.Shortcut -DisplayName $DisplayName -Self $self -PackageId $PackageId -CommandName $CommandName)
            Write-Host $closing[0] -ForegroundColor Yellow
            $closing | Select-Object -Skip 1 | ForEach-Object { Write-Host $_ }
            return 1
        }
        $fixed = Repair-WingetAppShortcut -State $after -PackageId $PackageId -DisplayName $DisplayName -CommandName $CommandName -ShortcutName $ShortcutName -Self $self -SourceName $SourceName
        if ($fixed -eq 0) { Write-Host '入った' }
        return $fixed
    }
    Write-Host "入らなかった。UAC の確認で「はい」を押したか・ネットワークを確かめて、$self を打ち直す (dotfiles apply でも、もう一度入れにいく)"
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで届かず、
# -Command から呼んだとき外側の exit $LASTEXITCODE が中の winget の 0 を返して成功に見える。
# -IfMissing は付けなくても同じなので、本体には渡さない (runner がほかの手順と同じ形で呼ぶために受け取る)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-InstallWingetApp -PackageId $Id -DisplayName $Name -CommandName $Command -ShortcutName $Shortcut -SourceName $Source -Check:$Check)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
