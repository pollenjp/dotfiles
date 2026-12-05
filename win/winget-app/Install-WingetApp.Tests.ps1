# win/winget-app/Install-WingetApp.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# winget に触る部分は、実機で -Check を打って確かめる (win/README.md の「winget のアプリ」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/winget-app/Install-WingetApp.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-WingetApp.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-WingetApp.ps1')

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
    # 文化に依存しない比較 (Ordinal)。-ceq は U+FE0F のような無視できる文字を無視するので、締めの行の ⚠️ を見分けられない
    if ([string]::Equals($e, $a, [System.StringComparison]::Ordinal)) {
        Write-Host "ok   $Name"
    } else {
        Write-Host "FAIL $Name"
        Write-Host "     expected: [$e]"
        Write-Host "     actual:   [$a]"
        $script:Failures++
    }
}

$Id = 'voidtools.Everything'

# Get-WingetAppListArguments・Get-WingetAppInstallArguments: winget の引数 (版も scope も種類も名指ししない。--silent を付けない)
Test-Case '入っているかを見る引数 (source は winget だけ)' "list --id $Id --exact --source winget --accept-source-agreements --disable-interactivity" { (Get-WingetAppListArguments -PackageId $Id) -join ' ' }
Test-Case '入れる引数' "install --id $Id --exact --source winget --accept-source-agreements --accept-package-agreements --disable-interactivity" { (Get-WingetAppInstallArguments -PackageId $Id) -join ' ' }
Test-Case '--silent・--version・--scope・--installer-type は付けない' 'False' {
    $a = @(Get-WingetAppInstallArguments -PackageId $Id)
    ($a -contains '--silent') -or ($a -contains '--version') -or ($a -contains '--scope') -or ($a -contains '--installer-type')
}

# ConvertFrom-WingetListExitCode: winget list の終了コード
Test-Case '0 は入っている' 'Installed' { ConvertFrom-WingetListExitCode -ExitCode 0 }
Test-Case '0x8A150014 は入っていない' 'Missing' { ConvertFrom-WingetListExitCode -ExitCode ([int]0x8A150014) }
Test-Case 'ほかは分からない (source を開けない 0x8A15000F など)' 'Unknown' { ConvertFrom-WingetListExitCode -ExitCode ([int]0x8A15000F) }

# 状態の作り物
function New-State {
    param([string]$Listed = 'Installed', [string]$CommandPath = $null)
    [pscustomobject]@{ Listed = $Listed; ListError = 'winget list の終了コード 0x8A15000F'; CommandPath = $CommandPath }
}
$installed = New-State -Listed 'Installed'
$missing = New-State -Listed 'Missing'
$unknown = New-State -Listed 'Unknown'
$onPath = New-State -Listed 'Missing' -CommandPath 'C:\tools\op.exe'
$unknownOnPath = New-State -Listed 'Unknown' -CommandPath 'C:\tools\op.exe'

# Format-WingetAppCommand: 手で打つ形 (締めの行と打ち直し方。runner は「→ <この形> で入れる」を読む)
Test-Case '手で打つ形は ID だけ' "Install-WingetApp -Id $Id" { Format-WingetAppCommand -PackageId $Id -CommandName '' }
Test-Case 'コマンドを渡せば -Command も添える' 'Install-WingetApp -Id AgileBits.1Password.CLI -Command op' { Format-WingetAppCommand -PackageId 'AgileBits.1Password.CLI' -CommandName 'op' }

# Get-WingetAppExitCode: 終了コード
Test-Case 'winget の一覧にあれば 0' 0 { Get-WingetAppExitCode -State $installed }
Test-Case 'winget の一覧に無ければ 3' 3 { Get-WingetAppExitCode -State $missing }
Test-Case 'winget が答えなければ 2 (入れにいかない)' 2 { Get-WingetAppExitCode -State $unknown }
Test-Case '一覧に無くても PATH でコマンドが引ければ 0 (手で置いたもの)' 0 { Get-WingetAppExitCode -State $onPath }
Test-Case 'winget が答えなくても PATH でコマンドが引ければ 0' 0 { Get-WingetAppExitCode -State $unknownOnPath }

# Format-WingetAppState: 状態の表の行
function Get-Rows { param($State, [string]$CommandName = '') @(Format-WingetAppState -State $State -DisplayName 'Everything' -PackageId $Id -CommandName $CommandName) }
Test-Case '見出しは名前と ID (runner が見出しとして探す字)' "Everything (winget の $Id。版は固定しない)" { (Get-Rows $installed)[0].Text }
Test-Case '入っていれば 3 行で、⚠ は無い' '3 0' { $r = Get-Rows $installed; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case 'winget の一覧の行' '  winget の一覧   : ある' { (Get-Rows $installed)[1].Text }
Test-Case '入っていなければ ⚠ を付けて入れると出す' '⚠ 入っている     : いいえ → winget で入れる (machine スコープのものは UAC の確認が出る)' { (Get-Rows $missing)[2].Text }
Test-Case '確かめられなければ、そのわけを出す' '  winget の一覧   : 確かめられない (winget list の終了コード 0x8A15000F)' { (Get-Rows $unknown)[1].Text }
Test-Case '確かめられなければ ⚠ を付けて入れにいかないと出す' '⚠ 入っている     : 確かめられない (winget が答えない。入れにいかない)' { (Get-Rows $unknown)[2].Text }
Test-Case 'コマンドを渡せば PATH の行を足す' '4 1' { $r = Get-Rows $missing -CommandName 'op'; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case 'PATH の行は引けた場所' '  PATH の op : C:\tools\op.exe' { (Get-Rows $onPath -CommandName 'op')[2].Text }
Test-Case 'PATH で引けなければ「引けない」' '  PATH の op : 引けない' { (Get-Rows $missing -CommandName 'op')[2].Text }

# 本体の入口: Linux の pwsh には winget が無いので「確かめられない」の 2 になる (入れにいかない)。子の PATH は空にする
# (WSL の PATH には Windows の winget.exe があり、名前が違っても本物を呼ばないように)
foreach ($flag in @('-Check', '-IfMissing')) {
    Test-Case "入口: $flag は winget が無ければ終了コード 2 で、入れにいかない" '2 True False' {
        $pwsh = (Get-Process -Id $PID).Path
        $savedPath = $env:PATH
        try {
            $env:PATH = ''
            $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-WingetApp.ps1') -Id $Id -Name 'Everything' $flag 2>&1 | ForEach-Object { "$_" })
            $code = $LASTEXITCODE
        } finally {
            $env:PATH = $savedPath
        }
        $text = $out -join "`n"
        "$code $($text -like '*確かめられない*') $($text -like '*winget install*')"
    }
}
Test-Case '入口: -Id が無ければ終了コード 2 で、渡し方を出す' '2 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-WingetApp.ps1') -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*-Id に winget のパッケージの ID を渡す*')"
}

# ---------------------------------------------------------------------------
# Invoke-InstallWingetApp の流れ。winget に触る関数を偽物に差し替えて、打つ winget と、
# 失敗したときの扱いを確かめる。ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

function Invoke-Winget {
    param([string[]]$Arguments)
    $script:Calls.Add($Arguments[0])
    $script:LastArgs = $Arguments -join ' '
    [pscustomobject]@{ ExitCode = $script:WingetCode; Lines = @() }
}
function Get-WingetAppState { param([string]$PackageId, [string]$CommandName) $script:Asked.Add("$PackageId|$CommandName"); $script:States.Dequeue() }

# 1 回ぶんの流れを走らせ、打った winget・画面の行・終了コードを返す。
# $States は Get-WingetAppState が返す順 (入れる前と、入れた後に読み直したもの)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [int]$WingetCode = 0, [string]$CommandName = '')
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:Asked = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:WingetCode = $WingetCode
    $out = @(Invoke-InstallWingetApp -PackageId $Id -DisplayName 'Everything' -CommandName $CommandName -Check:$Check 6>&1)
    [pscustomobject]@{
        Calls = ($script:Calls -join ' ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}

Test-Case '-Check は入っていれば 0 で、winget install を打たない' '0 []' { $r = Invoke-Flow -States @($installed) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case '-Check は入っていなければ 3 で、winget install を打たない' '3 []' { $r = Invoke-Flow -States @($missing) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case '入っていれば何も打たずに 0 (winget 以外で入れたものも入れ直さない)' '0 []' { $r = Invoke-Flow -States @($installed); "$($r.Code) [$($r.Calls)]" }
Test-Case 'PATH でコマンドが引ければ何も打たずに 0' '0 []' { $r = Invoke-Flow -States @($onPath) -CommandName 'op'; "$($r.Code) [$($r.Calls)]" }
Test-Case '確かめられなければ何も打たずに 2' '2 []' { $r = Invoke-Flow -States @($unknown); "$($r.Code) [$($r.Calls)]" }
Test-Case '入っていなければ install して 0 (UAC を先に知らせる)' '0 [install] True' { $r = Invoke-Flow -States @($missing, $installed); "$($r.Code) [$($r.Calls)] $($r.Text -like '*UAC の確認が出る*')" }
Test-Case 'install が落ちて入らなければ 1 で、打ち直し方を出す' '1 [install] True' { $r = Invoke-Flow -States @($missing, $missing) -WingetCode 1; "$($r.Code) [$($r.Calls)] $($r.Text -like '*Install-WingetApp -Id voidtools.Everything を打ち直す*')" }
Test-Case 'install には ID の引数をそのまま渡す' (@(Get-WingetAppInstallArguments -PackageId $Id) -join ' ') { $script:LastArgs = $null; $null = Invoke-Flow -States @($missing, $installed); $script:LastArgs }
Test-Case '読むのは渡した ID とコマンド (入れる前と後の 2 回)' "$Id|op $Id|op" { $null = Invoke-Flow -States @($missing, $installed) -CommandName 'op'; $script:Asked -join ' ' }
Test-Case 'コマンドを渡したときの打ち直し方には -Command も添える' 'True' { $r = Invoke-Flow -States @($missing, $missing) -WingetCode 1 -CommandName 'op'; $r.Text -like "*Install-WingetApp -Id $Id -Command op を打ち直す*" }

# 締めの行 (最後の行)。runner は「→ Install-WingetApp -Id <ID> で入れる」を読む
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }
Test-Case '締め: 入っていれば「入っている」' '入っている' { $r = Invoke-Flow -States @($installed) -Check; Get-LastLine $r.Text }
Test-Case '締め: 入れて入れば「入った」' '入った' { $r = Invoke-Flow -States @($missing, $installed); Get-LastLine $r.Text }
Test-Case '締め: -Check で入っていなければ FE0F 付きの ⚠️ で始まり、Install-WingetApp -Id <ID> で入れると出す' 'True True' {
    $r = Invoke-Flow -States @($missing) -Check
    $last = Get-LastLine $r.Text
    "$($last.StartsWith("$([char]0x26A0)$([char]0xFE0F) ", [System.StringComparison]::Ordinal)) $($last.Contains("→ Install-WingetApp -Id $Id で入れる"))"
}
Test-Case '締め: 確かめられなければ「→ ※ の手順で直す」と ※ の行' 'True True' {
    $r = Invoke-Flow -States @($unknown) -Check
    $lines = @($r.Text -split "`n")
    "$(@($lines | Where-Object { $_.Contains('→ ※ の手順で直す') }).Count -eq 1) $($lines[-1].StartsWith('※ '))"
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
