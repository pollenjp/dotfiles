<#
.SYNOPSIS
Windows の 1Password のデスクトップアプリ (winget の AgileBits.1Password の MSIX) が入っていなければ入れる。

.DESCRIPTION
dotfiles の win/1password/Install-1Password.ps1 を %USERPROFILE%\.config\powershell\ へ配り、
PowerShell では dotfiles.ps1 の Install-1Password から呼ぶ (win/README.md の「1Password」)。

版は固定しない。1Password は自分で上がる (アプリの自動更新) ので、winget pin も足さない。

入っているかは 2 つの形で見て、どちらかがあれば「入っている」とみる (winget 以外で入れた 1Password も数える):

  - MSIX: Get-AppxPackage -Name Agilebits.1Password の PackageFamilyName が Agilebits.1Password_amwd9z03whsfe のもの (1Password の
    配布ページの msixbundle・winget の MSIX)。PowerShell 7 の Appx は読めないことがあるので、PowerShell 7 から打ったときは Windows
    PowerShell 5.1 に読ませる (Install-ClaudeDesktop.ps1 と同じ)
  - exe: 1Password.exe が %LOCALAPPDATA%\1Password\app\8\ (旧来の exe の installer。user スコープ) か %ProgramFiles%\1Password\app\8\
    (machine スコープの MSI) にある

MSIX が読めず (Get-AppxPackage を打てない)、exe も無ければ、入っているか分からないので入れにいかない (終了コード 2)。

入れるのは winget の AgileBits.1Password の MSIX (--installer-type msix で名指しする。manifest は MSIX と machine スコープの MSI を並べる)。
MSIX は打ったユーザーに入り、管理者の権限は要らないので UAC の確認は出ない (Claude Desktop の MSIX は、Cowork の常駐を Windows のサービスと
して登録するために管理者の権限で入れるが、1Password の MSIX はサービスを持たない)。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Check
入っているかを出すだけで、何も変えない。入っていれば終了コード 0、入っていなければ 3、確かめられなければ 2。

.PARAMETER IfMissing
入っていなければ入れる。入っていれば -Check と同じ (runner の手順 1password が使う)。
版を固定しないので揃えることが他に無く、付けずに打っても同じことをする。
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$IfMissing
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-1Password.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 1Password.exe の置き場所の候補 (旧来の exe の user スコープ、machine スコープの MSI の順)。空の値は飛ばす。
# 区切りは \ で組む (Linux の pwsh で流すテストでも同じ文字列になるよう、Join-Path は使わない)
function Get-OnePasswordExeCandidate {
    param([string]$LocalAppData, [string]$ProgramFiles)
    foreach ($root in @($LocalAppData, $ProgramFiles)) {
        if ($root) { "$($root.TrimEnd('\'))\1Password\app\8\1Password.exe" }
    }
}

# 候補を前から見て、最初にあったもの。無ければ $null。
# $Exists はファイルがあるかを答える scriptblock (テストでは偽物を渡す)
function Find-OnePasswordExe {
    param([string[]]$Candidates, [scriptblock]$Exists)
    foreach ($candidate in $Candidates) {
        if (& $Exists $candidate) { return $candidate }
    }
    $null
}

# Get-AppxPackage の結果を 1 つ 1 行にした字 ("<Name><TAB><PackageFamilyName><TAB><Version><TAB><InstallLocation>") を読む。
# 欄の足りない行は飛ばす (Install-ClaudeDesktop.ps1 の ConvertFrom-ClaudeAppxLines と同じ形)
function ConvertFrom-OnePasswordAppxLines {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        $fields = "$line".TrimEnd("`r").Split("`t")
        if ($fields.Count -lt 4) { continue }
        [pscustomobject]@{
            Name              = $fields[0]
            PackageFamilyName = $fields[1]
            Version           = $fields[2]
            InstallLocation   = $fields[3]
        }
    }
}

# 1Password の MSIX (PackageFamilyName が一致するもの。名前が同じでも発行元の違うものは数えない) の最初のもの。無ければ $null
function Select-OnePasswordAppxEntry {
    param([object[]]$Entries, [string]$FamilyName)
    foreach ($e in @($Entries | Where-Object { $_ })) {
        if ("$($e.PackageFamilyName)" -ieq $FamilyName) { return $e }
    }
    $null
}

# 入れる winget の引数。MSIX を名指しし (付けないと winget が machine スコープの MSI を選ぶことがある)、版は名指ししない
function Get-OnePasswordInstallArguments {
    param([string]$PackageId)
    @('install', '--id', $PackageId, '--exact', '--source', 'winget', '--installer-type', 'msix',
        '--accept-source-agreements', '--accept-package-agreements', '--disable-interactivity')
}

# 終了コード。MSIX か exe があれば 0、どちらも無く MSIX を読めなかったら 2 (確かめられない)、入っていなければ 3
function Get-OnePasswordExitCode {
    param($State)
    if ($State.Msix -or $State.Exe) { return 0 }
    if ($State.AppxError) { return 2 }
    3
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。入っていない・確かめられないときは ⚠ を付ける
function Format-OnePasswordState {
    param($State)
    [pscustomobject]@{ Text = '1Password (winget の AgileBits.1Password の MSIX。版は固定しない)'; Warn = $false }
    if ($State.Msix) {
        $versionText = if ($State.Msix.Version) { $State.Msix.Version } else { '不明 (Get-AppxPackage の Version が読めない)' }
        [pscustomobject]@{ Text = "  入っている形   : MSIX ($($State.Msix.PackageFamilyName))"; Warn = $false }
        [pscustomobject]@{ Text = "  入っている場所 : $($State.Msix.InstallLocation)"; Warn = $false }
        [pscustomobject]@{ Text = "  入っている版   : $versionText (1Password が自分で上げる)"; Warn = $false }
    } elseif ($State.Exe) {
        $versionText = if ($State.ExeVersion) { $State.ExeVersion } else { '不明 (1Password.exe の ProductVersion が読めない)' }
        [pscustomobject]@{ Text = '  入っている形   : exe (MSIX でない入れ方。そのまま使う)'; Warn = $false }
        [pscustomobject]@{ Text = "  入っている場所 : $($State.Exe)"; Warn = $false }
        [pscustomobject]@{ Text = "  入っている版   : $versionText (1Password が自分で上げる)"; Warn = $false }
    } elseif ($State.AppxError) {
        [pscustomobject]@{ Text = "⚠ 入っている場所 : 確かめられない (1Password.exe は無く、Get-AppxPackage を打てなかった: $($State.AppxError))"; Warn = $true }
    } else {
        [pscustomobject]@{ Text = '⚠ 入っている場所 : 入っていない → MSIX をこのユーザーに入れる (UAC の確認は出ない)'; Warn = $true }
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

# PowerShell の本文を -EncodedCommand に渡す形 (UTF-16LE の base64) にする
function ConvertTo-EncodedCommand {
    param([string]$Script)
    [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Script))
}

# このユーザーに入っている 1Password の MSIX を、1 つ 1 行の字 (ConvertFrom-OnePasswordAppxLines が読む形) で返す。Windows PowerShell 5.1 なら
# そのまま Get-AppxPackage を打ち、PowerShell 7 なら System32 の Windows PowerShell に打たせる (PowerShell 7 の Appx は読めないことがある。
# Install-ClaudeDesktop.ps1 の Get-ClaudeAppxLines と同じ形)。打てなければ例外 (入っているか分からないまま入れにいかない)
function Get-OnePasswordAppxLines {
    if ($PSVersionTable.PSEdition -eq 'Desktop') {
        return @(Get-AppxPackage -Name Agilebits.1Password -ErrorAction Stop | ForEach-Object { "{0}`t{1}`t{2}`t{3}" -f $_.Name, $_.PackageFamilyName, $_.Version, $_.InstallLocation })
    }
    # 欄はどれも ASCII (名前・PackageFamilyName・版・C:\Program Files\WindowsApps の下の置き場所) なので、出力の文字コードはそろえない
    $shell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
    $text = "`$ErrorActionPreference = 'Stop'; Get-AppxPackage -Name Agilebits.1Password | ForEach-Object { '{0}`t{1}`t{2}`t{3}' -f `$_.Name, `$_.PackageFamilyName, `$_.Version, `$_.InstallLocation }"
    $ErrorActionPreference = 'Continue'
    $out = @(& $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand (ConvertTo-EncodedCommand -Script $text) 2>&1 | ForEach-Object { "$_" })
    if ($LASTEXITCODE -ne 0) {
        throw "Windows PowerShell で Get-AppxPackage を打てなかった (終了コード $LASTEXITCODE): $($out -join ' / ')"
    }
    $out
}

# 今の状態を読む (何も変えない。winget も使わない)
function Get-OnePasswordState {
    param([string]$FamilyName)
    $msix = $null
    $appxError = $null
    try {
        $msix = Select-OnePasswordAppxEntry -Entries @(ConvertFrom-OnePasswordAppxLines -Lines @(Get-OnePasswordAppxLines)) -FamilyName $FamilyName
    } catch {
        $appxError = $_.Exception.Message
    }
    $candidates = @(Get-OnePasswordExeCandidate -LocalAppData $env:LOCALAPPDATA -ProgramFiles $env:ProgramFiles)
    $exe = Find-OnePasswordExe -Candidates $candidates -Exists { param($p) Test-Path -LiteralPath $p -PathType Leaf }
    $exeVersion = $null
    if ($exe) { $exeVersion = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion }
    [pscustomobject]@{ Msix = $msix; Exe = $exe; ExeVersion = $exeVersion; AppxError = $appxError }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-OnePasswordState {
    param($State)
    foreach ($row in (Format-OnePasswordState -State $State)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Invoke-InstallOnePassword {
    param([switch]$Check)
    $packageId = 'AgileBits.1Password'
    $familyName = 'Agilebits.1Password_amwd9z03whsfe'

    $state = Get-OnePasswordState -FamilyName $familyName
    Write-OnePasswordState -State $state
    $code = Get-OnePasswordExitCode -State $state

    # 入っていれば何もしない (-Check でも、付けなくても)。-Check は入っていなくても何も変えない
    if ($code -eq 0) {
        Write-Host '入っている'
        return 0
    }
    # 確かめられなければ、入れにいかない (MSIX が入っているのに、もう 1 つ入れるのを避ける)
    if ($code -eq 2) {
        Write-Host '⚠️ 1Password が入っているか確かめられない → Windows PowerShell で Get-AppxPackage -Name Agilebits.1Password を打って確かめる ⚠️' -ForegroundColor Yellow
        return 2
    }
    if ($Check) {
        Write-Host '⚠️ 1Password が入っていない → Install-1Password で入れる (UAC の確認は出ない) ⚠️' -ForegroundColor Yellow
        return $code
    }

    if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
        Write-Host 'winget が見つからない。Microsoft Store の「アプリ インストーラー」を入れる'
        return 2
    }
    $arguments = @(Get-OnePasswordInstallArguments -PackageId $packageId)
    Write-Host "winget $($arguments -join ' ')"
    $result = Invoke-Winget -Arguments $arguments
    $result.Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
    if ($result.ExitCode -ne 0) {
        Write-Host ('winget が失敗した (終了コード 0x{0:X8})' -f $result.ExitCode)
    }

    # 入ったかを読み直して確かめる
    Write-Host ''
    $after = Get-OnePasswordState -FamilyName $familyName
    Write-OnePasswordState -State $after
    if ((Get-OnePasswordExitCode -State $after) -eq 0) {
        Write-Host 'サインインは手でする (1Password を開いて、アカウントにサインインする。dotfiles はサインインに触らない)'
        Write-Host '入った'
        return 0
    }
    Write-Host '入らなかった。ネットワークを確かめて Install-1Password を打ち直す (dotfiles apply でも、もう一度入れにいく)'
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
        exit (Invoke-InstallOnePassword -Check:$Check)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
