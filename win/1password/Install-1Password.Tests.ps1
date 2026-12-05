# win/1password/Install-1Password.ps1 のうち、副作用の無い関数のテスト。Pester は使わない。
# winget・Get-AppxPackage・ファイルに触る部分は、実機で -Check を打って確かめる (win/README.md の「1Password」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/1password/Install-1Password.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-1Password.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-1Password.ps1')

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

$Id = 'AgileBits.1Password'
$Family = 'Agilebits.1Password_amwd9z03whsfe'
$User = 'C:\Users\u\AppData\Local\1Password\app\8\1Password.exe'
$Machine = 'C:\Program Files\1Password\app\8\1Password.exe'
$Location = 'C:\Program Files\WindowsApps\Agilebits.1Password_8.12.48.25_x64__amwd9z03whsfe'

# Get-OnePasswordExeCandidate: 置き場所の候補 (旧来の exe の user スコープ、machine スコープの MSI の順)
Test-Case 'user スコープ、machine スコープの順' "$User $Machine" { Get-OnePasswordExeCandidate -LocalAppData 'C:\Users\u\AppData\Local' -ProgramFiles 'C:\Program Files' }
Test-Case '末尾の \ は落とす' "$User $Machine" { Get-OnePasswordExeCandidate -LocalAppData 'C:\Users\u\AppData\Local\' -ProgramFiles 'C:\Program Files\' }
Test-Case '空の値は飛ばす' $Machine { Get-OnePasswordExeCandidate -LocalAppData $null -ProgramFiles 'C:\Program Files' }

# Find-OnePasswordExe: 候補を前から見て、最初にあったもの
Test-Case 'user スコープにあればそれ' $User { Find-OnePasswordExe -Candidates @($User, $Machine) -Exists { param($p) $p -eq $User } }
Test-Case 'machine スコープにだけあればそれ' $Machine { Find-OnePasswordExe -Candidates @($User, $Machine) -Exists { param($p) $p -eq $Machine } }
Test-Case 'どちらにも無ければ空' '' { Find-OnePasswordExe -Candidates @($User, $Machine) -Exists { param($p) $false } }

# ConvertFrom-OnePasswordAppxLines・Select-OnePasswordAppxEntry: Get-AppxPackage の行を読み、発行元の合う MSIX を選ぶ
$line = "Agilebits.1Password`t$Family`t8.12.48.25`t$Location"
Test-Case 'Get-AppxPackage の行を読む' "Agilebits.1Password|$Family|8.12.48.25|$Location" { $e = @(ConvertFrom-OnePasswordAppxLines -Lines @($line)); "$($e[0].Name)|$($e[0].PackageFamilyName)|$($e[0].Version)|$($e[0].InstallLocation)" }
Test-Case '欄の足りない行と空の行は飛ばす' 1 { @(ConvertFrom-OnePasswordAppxLines -Lines @('', 'a`tb', $line)).Count }
Test-Case 'CRLF の行も読む' '8.12.48.25' { @(ConvertFrom-OnePasswordAppxLines -Lines @("$line`r"))[0].Version }
Test-Case 'PackageFamilyName が合えば選ぶ (大文字小文字は問わない)' '8.12.48.25' { (Select-OnePasswordAppxEntry -Entries @(ConvertFrom-OnePasswordAppxLines -Lines @($line)) -FamilyName $Family.ToLowerInvariant()).Version }
Test-Case '発行元の違う同じ名前の MSIX は選ばない' '' { Select-OnePasswordAppxEntry -Entries @(ConvertFrom-OnePasswordAppxLines -Lines @("Agilebits.1Password`tAgilebits.1Password_other`t1.0.0.0`tC:\x")) -FamilyName $Family }
Test-Case '行が無ければ空' '' { Select-OnePasswordAppxEntry -Entries @() -FamilyName $Family }

# Get-OnePasswordInstallArguments: 入れる winget の引数 (MSIX を名指しし、版も scope も名指ししない)
Test-Case 'MSIX を名指しして入れる引数' "install --id $Id --exact --source winget --installer-type msix --accept-source-agreements --accept-package-agreements --disable-interactivity" { (Get-OnePasswordInstallArguments -PackageId $Id) -join ' ' }
Test-Case '--version・--scope は付けない' 'False' { $a = @(Get-OnePasswordInstallArguments -PackageId $Id); ($a -contains '--version') -or ($a -contains '--scope') }

# 状態の作り物
$msix = [pscustomobject]@{ Msix = (Select-OnePasswordAppxEntry -Entries @(ConvertFrom-OnePasswordAppxLines -Lines @($line)) -FamilyName $Family); Exe = $null; ExeVersion = $null; AppxError = $null }
$exe = [pscustomobject]@{ Msix = $null; Exe = $User; ExeVersion = '8.10.0'; AppxError = $null }
$exeNoAppx = [pscustomobject]@{ Msix = $null; Exe = $User; ExeVersion = '8.10.0'; AppxError = 'boom' }
$missing = [pscustomobject]@{ Msix = $null; Exe = $null; ExeVersion = $null; AppxError = $null }
$unknown = [pscustomobject]@{ Msix = $null; Exe = $null; ExeVersion = $null; AppxError = 'boom' }

# Get-OnePasswordExitCode: 終了コード
Test-Case 'MSIX が入っていれば 0' 0 { Get-OnePasswordExitCode -State $msix }
Test-Case 'exe が入っていれば 0' 0 { Get-OnePasswordExitCode -State $exe }
Test-Case 'MSIX を読めなくても exe があれば 0' 0 { Get-OnePasswordExitCode -State $exeNoAppx }
Test-Case '入っていなければ 3' 3 { Get-OnePasswordExitCode -State $missing }
Test-Case 'exe が無く MSIX を読めなければ 2 (入れにいかない)' 2 { Get-OnePasswordExitCode -State $unknown }

# Format-OnePasswordState: 状態の表の行
function Get-Rows { param($State) @(Format-OnePasswordState -State $State) }
Test-Case '見出しはパッケージ名 (runner が見出しとして探す字)' '1Password (winget の AgileBits.1Password の MSIX。版は固定しない)' { (Get-Rows $msix)[0].Text }
Test-Case 'MSIX なら形・場所・版の 4 行で、⚠ は無い' '4 0' { $r = Get-Rows $msix; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case 'MSIX の形' "  入っている形   : MSIX ($Family)" { (Get-Rows $msix)[1].Text }
Test-Case 'MSIX の場所' "  入っている場所 : $Location" { (Get-Rows $msix)[2].Text }
Test-Case 'MSIX の版' '  入っている版   : 8.12.48.25 (1Password が自分で上げる)' { (Get-Rows $msix)[3].Text }
Test-Case 'exe なら形・場所・版の 4 行で、⚠ は無い' '4 0' { $r = Get-Rows $exe; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case 'exe の形' '  入っている形   : exe (MSIX でない入れ方。そのまま使う)' { (Get-Rows $exe)[1].Text }
Test-Case 'exe の場所' "  入っている場所 : $User" { (Get-Rows $exe)[2].Text }
Test-Case 'exe の版が読めなければ不明' '  入っている版   : 不明 (1Password.exe の ProductVersion が読めない) (1Password が自分で上げる)' { (Get-Rows ([pscustomobject]@{ Msix = $null; Exe = $User; ExeVersion = ''; AppxError = $null }))[3].Text }
Test-Case '入っていなければ 2 行で、⚠ を付ける' '2 1' { $r = Get-Rows $missing; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case '入っていなければ入れると出す' '⚠ 入っている場所 : 入っていない → MSIX をこのユーザーに入れる (UAC の確認は出ない)' { (Get-Rows $missing)[1].Text }
Test-Case '確かめられなければ、そのわけを出す' '⚠ 入っている場所 : 確かめられない (1Password.exe は無く、Get-AppxPackage を打てなかった: boom)' { (Get-Rows $unknown)[1].Text }

# 本体の入口: Linux の pwsh では Get-AppxPackage を打てず (Windows PowerShell が無い)、%LOCALAPPDATA% も %ProgramFiles% も無いので、
# 「確かめられない」の 2 になる (入れにいかない)。子の PATH は空にする (WSL の PATH には Windows の winget.exe があり、本物を呼ばないように)
foreach ($flag in @('-Check', '-IfMissing')) {
    Test-Case "入口: $flag は確かめられなければ終了コード 2 で、入れにいかない" '2 True False' {
        $pwsh = (Get-Process -Id $PID).Path
        $savedPath = $env:PATH
        try {
            $env:PATH = ''
            $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-1Password.ps1') $flag 2>&1 | ForEach-Object { "$_" })
            $code = $LASTEXITCODE
        } finally {
            $env:PATH = $savedPath
        }
        $text = $out -join "`n"
        "$code $($text -like '*確かめられない*') $($text -like '*winget install*')"
    }
}

# ---------------------------------------------------------------------------
# Invoke-InstallOnePassword の流れ。Windows に触る関数を偽物に差し替えて、打つ winget と、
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
function Get-OnePasswordState { param([string]$FamilyName) $script:Families.Add($FamilyName); $script:States.Dequeue() }

# 1 回ぶんの流れを走らせ、打った winget・画面の行・終了コードを返す。
# $States は Get-OnePasswordState が返す順 (入れる前と、入れた後に読み直したもの)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [int]$WingetCode = 0)
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:Families = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:WingetCode = $WingetCode
    $out = @(Invoke-InstallOnePassword -Check:$Check 6>&1)
    [pscustomobject]@{
        Calls = ($script:Calls -join ' ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}

Test-Case '-Check は入っていれば 0 で、winget を打たない' '0 []' { $r = Invoke-Flow -States @($msix) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case '-Check は入っていなければ 3 で、winget を打たない' '3 []' { $r = Invoke-Flow -States @($missing) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case 'MSIX が入っていれば何も打たずに 0' '0 []' { $r = Invoke-Flow -States @($msix); "$($r.Code) [$($r.Calls)]" }
Test-Case 'exe が入っていれば何も打たずに 0 (MSIX を足さない)' '0 []' { $r = Invoke-Flow -States @($exe); "$($r.Code) [$($r.Calls)]" }
Test-Case '確かめられなければ何も打たずに 2' '2 []' { $r = Invoke-Flow -States @($unknown); "$($r.Code) [$($r.Calls)]" }
Test-Case '入っていなければ install して 0 (サインインは手でする、と出す)' '0 [install] True' { $r = Invoke-Flow -States @($missing, $msix); "$($r.Code) [$($r.Calls)] $($r.Text -like '*サインインは手でする*')" }
Test-Case 'install が落ちて入らなければ 1 で、打ち直し方を出す' '1 [install] True' { $r = Invoke-Flow -States @($missing, $missing) -WingetCode 1; "$($r.Code) [$($r.Calls)] $($r.Text -like '*Install-1Password を打ち直す*')" }
Test-Case '読むのは 1Password の PackageFamilyName' $Family { $null = Invoke-Flow -States @($msix) -Check; $script:Families[0] }
Test-Case 'winget が無ければ 2' '2 []' {
    Remove-Item -LiteralPath function:winget
    try {
        $r = Invoke-Flow -States @($missing)
    } finally {
        function script:winget { }
    }
    "$($r.Code) [$($r.Calls)]"
}

# 締めの行 (最後の行)。runner は「→ Install-1Password で入れる」を読む
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }
Test-Case '締め: 入っていれば「入っている」' '入っている' { $r = Invoke-Flow -States @($msix) -Check; Get-LastLine $r.Text }
Test-Case '締め: 入れて入れば「入った」' '入った' { $r = Invoke-Flow -States @($missing, $msix); Get-LastLine $r.Text }
Test-Case '締め: -Check で入っていなければ FE0F 付きの ⚠️ で始まり、Install-1Password で入れると出す' 'True True' {
    $r = Invoke-Flow -States @($missing) -Check
    $last = Get-LastLine $r.Text
    "$($last.StartsWith("$([char]0x26A0)$([char]0xFE0F) ", [System.StringComparison]::Ordinal)) $($last.Contains('→ Install-1Password で入れる'))"
}
Test-Case 'install には AgileBits.1Password の MSIX の引数をそのまま渡す' (@(Get-OnePasswordInstallArguments -PackageId 'AgileBits.1Password') -join ' ') { $script:LastArgs = $null; $null = Invoke-Flow -States @($missing, $msix); $script:LastArgs }

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
