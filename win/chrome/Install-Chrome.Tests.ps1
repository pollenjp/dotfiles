# win/chrome/Install-Chrome.ps1 のうち、副作用の無い関数のテスト。Pester は使わない。
# winget やファイルに触る部分は、実機で -Check を打って確かめる (win/README.md の「Google Chrome」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/chrome/Install-Chrome.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-Chrome.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-Chrome.ps1')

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

$Id = 'Google.Chrome'
$Machine = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
$Machine32 = 'C:\Program Files (x86)\Google\Chrome\Application\chrome.exe'
$User = 'C:\Users\u\AppData\Local\Google\Chrome\Application\chrome.exe'

# Get-ChromeExeCandidate: 置き場所の候補 (machine スコープ (64 ビット・32 ビット)、user スコープの順)
Test-Case 'machine (64 ビット)・machine (32 ビット)・user の順' "$Machine $Machine32 $User" { Get-ChromeExeCandidate -ProgramFiles 'C:\Program Files' -ProgramFilesX86 'C:\Program Files (x86)' -LocalAppData 'C:\Users\u\AppData\Local' }
Test-Case '末尾の \ は落とす' "$Machine $Machine32 $User" { Get-ChromeExeCandidate -ProgramFiles 'C:\Program Files\' -ProgramFilesX86 'C:\Program Files (x86)\' -LocalAppData 'C:\Users\u\AppData\Local\' }
Test-Case '空の値は飛ばす' "$Machine $User" { Get-ChromeExeCandidate -ProgramFiles 'C:\Program Files' -ProgramFilesX86 $null -LocalAppData 'C:\Users\u\AppData\Local' }

# Find-ChromeExe: 候補を前から見て、最初にあったもの
$all = @($Machine, $Machine32, $User)
Test-Case 'machine スコープにあればそれ (指揮役の PC の形)' $Machine { Find-ChromeExe -Candidates $all -Exists { param($p) $p -eq $Machine } }
Test-Case '32 ビットの machine スコープにだけあればそれ' $Machine32 { Find-ChromeExe -Candidates $all -Exists { param($p) $p -eq $Machine32 } }
Test-Case 'user スコープにだけあればそれ (winget 以外で入れた Chrome)' $User { Find-ChromeExe -Candidates $all -Exists { param($p) $p -eq $User } }
Test-Case 'どこにもあれば先の machine スコープ' $Machine { Find-ChromeExe -Candidates $all -Exists { param($p) $true } }
Test-Case 'どこにも無ければ空' '' { Find-ChromeExe -Candidates $all -Exists { param($p) $false } }

# Get-ChromeInstallArguments: 入れる winget の引数 (版も scope も名指ししない。--silent を付けない)
Test-Case '入れる引数' "install --id $Id --exact --source winget --accept-source-agreements --accept-package-agreements --disable-interactivity" { (Get-ChromeInstallArguments -PackageId $Id) -join ' ' }
Test-Case '--silent・--version・--scope は付けない' 'False' { $a = @(Get-ChromeInstallArguments -PackageId $Id); ($a -contains '--silent') -or ($a -contains '--version') -or ($a -contains '--scope') }

# Get-ChromeExitCode: 終了コード
$installed = [pscustomobject]@{ Exe = $Machine; Version = '158.0.8127.108' }
$missing = [pscustomobject]@{ Exe = $null; Version = $null }
Test-Case '入っていれば 0' 0 { Get-ChromeExitCode -State $installed }
Test-Case '入っていなければ 3' 3 { Get-ChromeExitCode -State $missing }

# Format-ChromeState: 状態の表の行
function Get-Rows { param($State) @(Format-ChromeState -State $State) }
Test-Case '見出しはパッケージ名 (runner が見出しとして探す字)' 'Google Chrome (winget の Google.Chrome。版は固定しない)' { (Get-Rows $installed)[0].Text }
Test-Case '入っていれば場所と版の 3 行で、⚠ は無い' '3 0' { $r = Get-Rows $installed; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case '入っている場所' "  入っている場所 : $Machine" { (Get-Rows $installed)[1].Text }
Test-Case '入っている版' '  入っている版   : 158.0.8127.108 (Chrome が自分で上げる)' { (Get-Rows $installed)[2].Text }
Test-Case '版が読めなければ不明' '  入っている版   : 不明 (chrome.exe の ProductVersion が読めない) (Chrome が自分で上げる)' { (Get-Rows ([pscustomobject]@{ Exe = $Machine; Version = '' }))[2].Text }
Test-Case '入っていなければ 2 行で、⚠ を付ける' '2 1' { $r = Get-Rows $missing; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case '入っていなければ入れると出す' '⚠ 入っている場所 : 入っていない → machine スコープで入れる (UAC の確認が出る)' { (Get-Rows $missing)[1].Text }

# 本体の入口: Linux の pwsh には %ProgramFiles% も %LOCALAPPDATA% も無いので「入っていない」の 3 になる。
# -Check だけを流す (付けずに流すと winget を探しに行くため)。子の PATH は空にする
# (WSL の PATH には Windows の winget.exe があり、名前が違っても本物を呼ばないように)
Test-Case '入口: -Check は入っていなければ終了コード 3' '3 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $savedPath = $env:PATH
    try {
        $env:PATH = ''
        $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-Chrome.ps1') -Check 2>&1 | ForEach-Object { "$_" })
        $code = $LASTEXITCODE
    } finally {
        $env:PATH = $savedPath
    }
    "$code $(($out -join "`n") -like '*入っていない*')"
}

Test-Case '入口: -IfMissing は winget が無ければ終了コード 2' '2 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $savedPath = $env:PATH
    try {
        $env:PATH = ''
        $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-Chrome.ps1') -IfMissing 2>&1 | ForEach-Object { "$_" })
        $code = $LASTEXITCODE
    } finally {
        $env:PATH = $savedPath
    }
    "$code $(($out -join "`n") -like '*winget が見つからない*')"
}

# ---------------------------------------------------------------------------
# Invoke-InstallChrome の流れ。Windows に触る関数を偽物に差し替えて、打つ winget と、
# 失敗したときの扱いを確かめる。ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

# Get-Command winget を通すためだけの関数 (呼ばれるのは下の Invoke-Winget)
function winget { }
function Invoke-Winget {
    param([string[]]$Arguments)
    $script:Calls.Add($Arguments[0])
    $script:LastArgs = $Arguments -join ' '
    [pscustomobject]@{ ExitCode = $script:WingetCode; Lines = @() }
}
function Get-ChromeState { $script:States.Dequeue() }

# 1 回ぶんの流れを走らせ、打った winget・画面の行・終了コードを返す。
# $States は Get-ChromeState が返す順 (入れる前と、入れた後に読み直したもの)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [int]$WingetCode = 0)
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:WingetCode = $WingetCode
    $out = @(Invoke-InstallChrome -Check:$Check 6>&1)
    [pscustomobject]@{
        Calls = ($script:Calls -join ' ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}

Test-Case '-Check は入っていれば 0 で、winget を打たない' '0 []' { $r = Invoke-Flow -States @($installed) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case '-Check は入っていなければ 3 で、winget を打たない' '3 []' { $r = Invoke-Flow -States @($missing) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case '入っていれば何も打たずに 0 (winget 以外で入れた Chrome も上げない・入れ直さない)' '0 []' { $r = Invoke-Flow -States @($installed); "$($r.Code) [$($r.Calls)]" }
Test-Case '入っていなければ install して 0 (UAC を先に知らせる)' '0 [install] True' { $r = Invoke-Flow -States @($missing, $installed); "$($r.Code) [$($r.Calls)] $($r.Text -like '*UAC の確認が出る*')" }
Test-Case 'install が落ちて入らなければ 1 で、打ち直し方を出す' '1 [install] True' { $r = Invoke-Flow -States @($missing, $missing) -WingetCode 1; "$($r.Code) [$($r.Calls)] $($r.Text -like '*Install-Chrome を打ち直す*')" }
Test-Case 'winget が無ければ 2' '2 []' {
    Remove-Item -LiteralPath function:winget
    try {
        $r = Invoke-Flow -States @($missing)
    } finally {
        function script:winget { }
    }
    "$($r.Code) [$($r.Calls)]"
}

# 締めの行 (最後の行)。runner は「→ Install-Chrome で入れる」を読む
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }
Test-Case '締め: 入っていれば「入っている」' '入っている' { $r = Invoke-Flow -States @($installed) -Check; Get-LastLine $r.Text }
Test-Case '締め: 入れて入れば「入った」' '入った' { $r = Invoke-Flow -States @($missing, $installed); Get-LastLine $r.Text }
Test-Case '締め: -Check で入っていなければ FE0F 付きの ⚠️ で始まり、Install-Chrome で入れると出す' 'True True' {
    $r = Invoke-Flow -States @($missing) -Check
    $last = Get-LastLine $r.Text
    "$($last.StartsWith("$([char]0x26A0)$([char]0xFE0F) ", [System.StringComparison]::Ordinal)) $($last.Contains('→ Install-Chrome で入れる'))"
}
Test-Case 'install には Google.Chrome の引数をそのまま渡す' (@(Get-ChromeInstallArguments -PackageId 'Google.Chrome') -join ' ') { $script:LastArgs = $null; $null = Invoke-Flow -States @($missing, $installed); $script:LastArgs }

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
