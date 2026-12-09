<#
.SYNOPSIS
winget のアプリ (版を固定しないもの) が入っていなければ入れる。

.DESCRIPTION
dotfiles の win/winget-app/Install-WingetApp.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-WingetApp から呼ぶ (win/README.md の「winget のアプリ」)。runner の手順 (everything・7zip・
notion-app・discord・obs-studio・slack・screentogif・voicemeeter・rufus・nodejs・op-cli) は、アプリごとに -Id・-Name (と -Command) を渡して呼ぶ。

版は固定しない。どのアプリも自分で上がる (アプリの自動更新) か、winget upgrade で上げるので、winget pin も足さない。

入っているかは 2 つで見て、どちらかで見つかれば何もしない (winget 以外で入れたものも数える):

  - winget list --id <Id> --exact --source winget が見つける (winget が「アプリと機能」の一覧・MSIX を manifest と突き合わせる)
  - -Command を渡したときは、そのコマンドが PATH で引ける (1Password CLI の op など。手で置いたものも数える)

winget list が答えられない (winget が無い・ほかの終了コード) うえ、コマンドでも見つからなければ、入っているか分からないので入れにいかない
(終了コード 2)。

入れるのは winget install --id <Id> --exact --source winget。版・scope・インストーラーの種類は名指ししない (winget が選ぶ)。--silent を
付けないので、machine スコープのインストーラーは UAC の確認と進み具合の小さな窓を出す (per-machine の MSI は、管理者でない PowerShell
から quiet で流すと UAC が出ずに落ちる。Install-Tailscale.ps1 と同じ)。user スコープのインストーラー・portable・MSIX は UAC を出さない。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Id
winget のパッケージの ID (voidtools.Everything など)。

.PARAMETER Name
状態の表と締めの行に出す名前。省くと Id。

.PARAMETER Command
PATH で引くコマンドの名前 (op など)。引ければ、winget の一覧に無くても入っているとみる。

.PARAMETER Check
入っているかを出すだけで、何も変えない。入っていれば終了コード 0、入っていなければ 3、確かめられなければ 2。

.PARAMETER IfMissing
入っていなければ入れる。入っていれば -Check と同じ (runner の手順が使う)。
版を固定しないので揃えることが他に無く、付けずに打っても同じことをする。
#>
[CmdletBinding()]
param(
    [string]$Id = '',
    [string]$Name = '',
    [string]$Command = '',
    [switch]$Check,
    [switch]$IfMissing
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-WingetApp.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 入っているかを見る winget の引数。source を winget に絞る (msstore の source の同意と取得を挟まない)
function Get-WingetAppListArguments {
    param([string]$PackageId)
    @('list', '--id', $PackageId, '--exact', '--source', 'winget', '--accept-source-agreements', '--disable-interactivity')
}

# 入れる winget の引数。版・scope・インストーラーの種類は名指ししない (そのときの最新を、winget が選ぶ形で入れる)。--silent は付けない
# (machine スコープのインストーラーに UAC を出させるため。上の説明)
function Get-WingetAppInstallArguments {
    param([string]$PackageId)
    @('install', '--id', $PackageId, '--exact', '--source', 'winget',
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

# 終了コード。winget の一覧にあるか PATH でコマンドが引ければ 0、どちらでも見つからず winget が答えなかったら 2 (確かめられない)、
# 入っていなければ 3
function Get-WingetAppExitCode {
    param($State)
    if ($State.Listed -eq 'Installed' -or $State.CommandPath) { return 0 }
    if ($State.Listed -eq 'Missing') { return 3 }
    2
}

# 手で打つ形 (Install-WingetApp -Id <ID> [-Command <コマンド>])。締めの行と打ち直し方に出す
function Format-WingetAppCommand {
    param([string]$PackageId, [string]$CommandName)
    $text = "Install-WingetApp -Id $PackageId"
    if ($CommandName) { $text += " -Command $CommandName" }
    $text
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。入っていない・確かめられないときは ⚠ を付ける
function Format-WingetAppState {
    param($State, [string]$DisplayName, [string]$PackageId, [string]$CommandName)
    [pscustomobject]@{ Text = "$DisplayName (winget の $PackageId。版は固定しない)"; Warn = $false }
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
    if ($code -eq 3) {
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

# 今の状態を読む (何も変えない)。winget が無ければ winget の一覧は確かめられない扱い
function Get-WingetAppState {
    param([string]$PackageId, [string]$CommandName)
    $listed = 'Unknown'
    $listError = 'winget が見つからない'
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        $result = Invoke-Winget -Arguments @(Get-WingetAppListArguments -PackageId $PackageId)
        $listed = ConvertFrom-WingetListExitCode -ExitCode $result.ExitCode
        $listError = 'winget list の終了コード 0x{0:X8}' -f $result.ExitCode
    }
    $commandPath = $null
    if ($CommandName) {
        $found = Get-Command $CommandName -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found) { $commandPath = $found.Source }
    }
    [pscustomobject]@{ Listed = $listed; ListError = $listError; CommandPath = $commandPath }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-WingetAppState {
    param($State, [string]$DisplayName, [string]$PackageId, [string]$CommandName)
    foreach ($row in (Format-WingetAppState -State $State -DisplayName $DisplayName -PackageId $PackageId -CommandName $CommandName)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Invoke-InstallWingetApp {
    param([string]$PackageId, [string]$DisplayName, [string]$CommandName, [switch]$Check)
    if (-not $PackageId) {
        Write-Host '-Id に winget のパッケージの ID を渡す (例: Install-WingetApp -Id voidtools.Everything -Check)'
        return 2
    }
    if (-not $DisplayName) { $DisplayName = $PackageId }
    # 締めの行と打ち直し方に出す、手で打つ形 (runner は「→ <この形> で入れる」を読む)
    $self = Format-WingetAppCommand -PackageId $PackageId -CommandName $CommandName

    $state = Get-WingetAppState -PackageId $PackageId -CommandName $CommandName
    Write-WingetAppState -State $state -DisplayName $DisplayName -PackageId $PackageId -CommandName $CommandName
    $code = Get-WingetAppExitCode -State $state

    # 入っていれば何もしない (-Check でも、付けなくても)。-Check は入っていなくても何も変えない
    if ($code -eq 0) {
        Write-Host '入っている'
        return 0
    }
    # 確かめられなければ、入れにいかない (入っているのに、もう 1 つ入れるのを避ける)
    if ($code -eq 2) {
        Write-Host "⚠️ $DisplayName が入っているか確かめられない → ※ の手順で直す ⚠️" -ForegroundColor Yellow
        Write-Host "※ winget が無ければ Microsoft Store の「アプリ インストーラー」を入れる。あれば winget list --id $PackageId --exact を打って、答えを確かめる"
        return 2
    }
    if ($Check) {
        Write-Host "⚠️ $DisplayName が入っていない → $self で入れる ⚠️" -ForegroundColor Yellow
        return $code
    }

    $arguments = @(Get-WingetAppInstallArguments -PackageId $PackageId)
    Write-Host 'machine スコープのインストーラーなら、Windows のデスクトップに UAC の確認が出る。「はい」を押す'
    Write-Host "winget $($arguments -join ' ')"
    $result = Invoke-Winget -Arguments $arguments
    $result.Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
    if ($result.ExitCode -ne 0) {
        Write-Host ('winget が失敗した (終了コード 0x{0:X8})。UAC で「いいえ」を押したなら、{1} を打ち直す' -f $result.ExitCode, $self)
    }

    # 入ったかを読み直して確かめる
    Write-Host ''
    $after = Get-WingetAppState -PackageId $PackageId -CommandName $CommandName
    Write-WingetAppState -State $after -DisplayName $DisplayName -PackageId $PackageId -CommandName $CommandName
    if ((Get-WingetAppExitCode -State $after) -eq 0) {
        Write-Host '入った'
        return 0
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
        exit (Invoke-InstallWingetApp -PackageId $Id -DisplayName $Name -CommandName $Command -Check:$Check)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
