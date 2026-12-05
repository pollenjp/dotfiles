# win/utf8-locale/Set-Utf8Locale.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# レジストリと UAC の昇格に触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「UTF-8 の既定の文字コード」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/utf8-locale/Set-Utf8Locale.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Set-Utf8Locale.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Set-Utf8Locale.ps1')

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

$ja = @{ ACP = '932'; OEMCP = '932'; MACCP = '10001' }
$utf8 = @{ ACP = '65001'; OEMCP = '65001'; MACCP = '65001' }
$none = @{ ACP = $null; OEMCP = $null; MACCP = $null }

# Get-Utf8LocaleKey・Get-Utf8LocaleNames
Test-Case '鍵と値の名前 (「ベータ: Unicode UTF-8 を使用」と同じ 3 つ)' 'HKLM:\SYSTEM\CurrentControlSet\Control\Nls\CodePage ACP OEMCP MACCP' { @(Get-Utf8LocaleKey) + @(Get-Utf8LocaleNames) }

# Get-Utf8LocaleStatus・Get-Utf8LocaleExitCode
Test-Case '3 つとも 65001 で、動いているのも 65001 なら揃っている' 'Ok' { Get-Utf8LocaleStatus -Values $utf8 -RunningAcp 65001 }
Test-Case '動いている ACP が分からなければ、値だけで揃っている' 'Ok' { Get-Utf8LocaleStatus -Values $utf8 -RunningAcp $null }
Test-Case '3 つとも 65001 でも、動いているのが 932 なら再起動を待っている' 'Pending' { Get-Utf8LocaleStatus -Values $utf8 -RunningAcp 932 }
Test-Case '日本語の既定 (932・932・10001) は差がある' 'Diff' { Get-Utf8LocaleStatus -Values $ja -RunningAcp 932 }
Test-Case '1 つでも違えば差がある' 'Diff' { Get-Utf8LocaleStatus -Values @{ ACP = '65001'; OEMCP = '932'; MACCP = '65001' } -RunningAcp 65001 }
Test-Case 'どれも読めなければ分からない' 'Unknown' { Get-Utf8LocaleStatus -Values $none -RunningAcp $null }
Test-Case '終了コード (揃っている・再起動待ち・差・分からない)' '0 0 1 2' { (Get-Utf8LocaleExitCode -Status 'Ok'), (Get-Utf8LocaleExitCode -Status 'Pending'), (Get-Utf8LocaleExitCode -Status 'Diff'), (Get-Utf8LocaleExitCode -Status 'Unknown') }

# ConvertTo-Utf8LocalePrevious: 書く前の値 (戻すときの値)
Test-Case '書く前の値の JSON' '{"ACP":"932","OEMCP":"932","MACCP":"10001","savedAt":"2026-12-05T00:00:00+09:00"}' { ConvertTo-Utf8LocalePrevious -Values $ja -SavedAt '2026-12-05T00:00:00+09:00' }

# Get-Utf8LocaleWriteScript: 昇格した側の本文
$write = Get-Utf8LocaleWriteScript
Test-Case '書く本文は 3 つの値を 65001 にし、PowerShell として読める' '0 True' {
    $errors = $null
    $null = [System.Management.Automation.Language.Parser]::ParseInput($write, [ref]$null, [ref]$errors)
    "$(@($errors).Count) $($write.Contains("foreach (`$n in @('ACP', 'OEMCP', 'MACCP')) { Set-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\Nls\CodePage' -Name `$n -Value '65001' }"))"
}

# Format-Utf8LocaleState: 状態の表の行
function Get-Rows { param([hashtable]$Values, $Running) @(Format-Utf8LocaleState -Values $Values -RunningAcp $Running -Status (Get-Utf8LocaleStatus -Values $Values -RunningAcp $Running)) }
Test-Case '見出し (runner が見出しとして探す字)' '既定の文字コード (システム ロケール。UTF-8 (65001) にする)' { (Get-Rows $utf8 65001)[0].Text }
Test-Case '揃っていれば 5 行で、⚠ は無い' '5 0' { $r = Get-Rows $utf8 65001; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case '違う値は 65001 にすると出す' '⚠ ACP   : 932 → 65001 にする (UAC の確認が出る)' { (Get-Rows $ja 932)[1].Text }
Test-Case '再起動を待っているときは、動いている ACP に ⚠' '⚠ 今動いている ACP : 932' { (Get-Rows $utf8 932)[4].Text }
Test-Case '動いている ACP が分からなければ、そう出す' '  今動いている ACP : 分からない' { (Get-Rows $utf8 $null)[4].Text }

# 本体の入口: Linux の pwsh にはレジストリが無いので、読めずに終了コード 2
Test-Case '入口: -Check は読めなければ終了コード 2' '2 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Set-Utf8Locale.ps1') -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*既定の文字コードを読めない*')"
}

# ---------------------------------------------------------------------------
# Invoke-SetUtf8Locale の流れ。レジストリと昇格を偽物に差し替えて、昇格する回数・書く前の値・再起動の知らせを確かめる。
# ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

$StateDir = Join-Path ([IO.Path]::GetTempPath()) "utf8-locale-test-$PID"
function Get-Utf8LocaleValues { $script:States.Dequeue() }
function Get-Utf8LocaleRunningAcp { $script:Running }
function Invoke-Utf8LocaleElevated { param([string]$Script) $script:Elevated++; if ($script:Declined) { throw 'The operation was canceled by the user' } 0 }

# 1 回ぶんの流れを走らせ、昇格した回数・画面の行・終了コードを返す。$States は Get-Utf8LocaleValues が返す順 (書く前と、書いた後に読み直したもの)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, $Running = 932, [switch]$Declined)
    $script:Elevated = 0
    $script:Running = $Running
    $script:Declined = [bool]$Declined
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $out = @(Invoke-SetUtf8Locale -Check:$Check -StateDir $StateDir 6>&1)
    [pscustomobject]@{
        Elevated = $script:Elevated
        Text     = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code     = @($out | Where-Object { $_ -is [int] })[-1]
    }
}
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }

try {
    Test-Case '-Check は揃っていれば 0 で、昇格しない' '0 0 揃っている' { $r = Invoke-Flow -States @($utf8) -Check -Running 65001; "$($r.Code) $($r.Elevated) $(Get-LastLine $r.Text)" }
    Test-Case '-Check は再起動を待っていれば 0 で、「再起動で効く」と出す' '0 0 True' { $r = Invoke-Flow -States @($utf8) -Check; "$($r.Code) $($r.Elevated) $($r.Text.Contains('再起動で効く'))" }
    Test-Case '-Check は差があれば 1 で、昇格せず、Set-Utf8Locale で揃えると出す' '1 0 True' {
        $r = Invoke-Flow -States @($ja) -Check
        "$($r.Code) $($r.Elevated) $((Get-LastLine $r.Text).Contains('→ Set-Utf8Locale で揃える'))"
    }
    Test-Case '揃えるときは 1 回だけ昇格し、書けたら再起動で効くと出して 0 (再起動はしない)' '0 1 True 揃えた' {
        $r = Invoke-Flow -States @($ja, $utf8); "$($r.Code) $($r.Elevated) $($r.Text.Contains('再起動で効く')) $(Get-LastLine $r.Text)"
    }
    Test-Case '揃えたら、Windows PowerShell 5.1 のメッセージが英語になることを知らせる (※ の行にはしない)' 'True False' {
        $r = Invoke-Flow -States @($ja, $utf8)
        "$($r.Text.Contains('Windows PowerShell 5.1 のメッセージと UI カルチャは英語になる')) $($r.Text.Contains('※ Windows PowerShell'))"
    }
    Test-Case '書く前の値を残す' 'True' {
        (Get-Content -LiteralPath (Join-Path $StateDir 'utf8-locale.previous.json') -Raw).StartsWith('{"ACP":"932","OEMCP":"932","MACCP":"10001","savedAt":')
    }
    Test-Case '前に残した値は上書きしない (戻すときの元の値)' 'True' {
        $null = Invoke-Flow -States @(@{ ACP = '65001'; OEMCP = '932'; MACCP = '65001' }, $utf8)
        (Get-Content -LiteralPath (Join-Path $StateDir 'utf8-locale.previous.json') -Raw).Contains('"OEMCP":"932","MACCP":"10001"')
    }
    Test-Case 'UAC で断ったら、書けずに 1 で、打ち直し方を出す' '1 1 True True' {
        $r = Invoke-Flow -States @($ja, $ja) -Declined
        "$($r.Code) $($r.Elevated) $($r.Text -like '*UAC で断った*') $($r.Text -like '*Set-Utf8Locale を打ち直す*')"
    }
    Test-Case '読めなければ昇格せずに 2' '2 0' { $r = Invoke-Flow -States @($none) -Check; "$($r.Code) $($r.Elevated)" }
} finally {
    Remove-Item -LiteralPath $StateDir -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
