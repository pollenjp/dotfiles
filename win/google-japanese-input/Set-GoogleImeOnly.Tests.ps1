# win/google-japanese-input/Set-GoogleImeOnly.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# 言語の一覧とレジストリに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「Microsoft IME を外す」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/google-japanese-input/Set-GoogleImeOnly.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Set-GoogleImeOnly.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Set-GoogleImeOnly.ps1')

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

$google = '0411:{D5A86FD5-5308-47EA-AD16-9C4EB160EC3C}{773EB24E-CA1D-4B1B-B420-FA985BB0B80D}'
$msime = '0411:{03B5835F-F03C-411B-9CE2-AA23E1171E36}{A76C93D9-5523-4E90-AAFA-4DB112F9AC76}'

# Get-GoogleImeTip・Get-GoogleImeProfileKey・Get-ImeTipName
Test-Case 'Google 日本語入力の TIP (Mozc の tsf_profile.cc の GUID)' $google { Get-GoogleImeTip }
Test-Case 'TIP の profile の鍵は HKLM の CTF の下' 'HKLM:\SOFTWARE\Microsoft\CTF\TIP\{D5A86FD5-5308-47EA-AD16-9C4EB160EC3C}\LanguageProfile\0x00000411\{773EB24E-CA1D-4B1B-B420-FA985BB0B80D}' { Get-GoogleImeProfileKey }
Test-Case 'TIP の名前 (大文字小文字は問わない)' 'Google 日本語入力 Microsoft IME 日本語のキーボード (IME なし) 0411:{X}{Y}' {
    (Get-ImeTipName -Tip $google.ToLowerInvariant()), (Get-ImeTipName -Tip $msime), (Get-ImeTipName -Tip '0411:00000411'), (Get-ImeTipName -Tip '0411:{X}{Y}')
}

# ConvertFrom-ImeLanguageLines・Select-JapaneseLanguage
$lines = @("en-US`t0409:00000409", "ja`t$google,$msime", '', "fr-FR`t")
Test-Case '言語ごとに TIP を読む (空の行は飛ばす)' 'en-US=0409:00000409 ja=2 fr-FR=0' {
    @(ConvertFrom-ImeLanguageLines -Lines $lines | ForEach-Object { if ($_.LanguageTag -eq 'ja') { "ja=$($_.Tips.Count)" } elseif ($_.Tips.Count -eq 0) { "$($_.LanguageTag)=0" } else { "$($_.LanguageTag)=$($_.Tips -join ',')" } })
}
Test-Case 'CRLF の行も読む' $msime { @(ConvertFrom-ImeLanguageLines -Lines @("ja`t$msime`r"))[0].Tips[0] }
Test-Case '日本語は ja' 'ja' { (Select-JapaneseLanguage -Languages @(ConvertFrom-ImeLanguageLines -Lines $lines)).LanguageTag }
Test-Case '日本語は ja-JP でもよい' 'ja-JP' { (Select-JapaneseLanguage -Languages @(ConvertFrom-ImeLanguageLines -Lines @("ja-JP`t$google"))).LanguageTag }
Test-Case '日本語が無ければ空' '' { Select-JapaneseLanguage -Languages @(ConvertFrom-ImeLanguageLines -Lines @("en-US`t0409:00000409")) }

# Get-ImeStatus・Get-ImeExitCode
function New-Ja { param([string[]]$Tips) [pscustomobject]@{ LanguageTag = 'ja'; Tips = @($Tips) } }
Test-Case 'Google 日本語入力だけなら揃っている' 'Ok' { Get-ImeStatus -Japanese (New-Ja @($google)) -GoogleInstalled $true }
Test-Case 'Google 日本語入力だけなら、登録を読めなくても揃っている' 'Ok' { Get-ImeStatus -Japanese (New-Ja @($google)) -GoogleInstalled $false }
Test-Case 'Microsoft IME もあれば差がある' 'Diff' { Get-ImeStatus -Japanese (New-Ja @($google, $msime)) -GoogleInstalled $true }
Test-Case 'Google 日本語入力が一覧に無ければ差がある (入っていれば足す)' 'Diff' { Get-ImeStatus -Japanese (New-Ja @($msime)) -GoogleInstalled $true }
Test-Case 'Google 日本語入力が入っていなければ外さない' 'NoGoogle' { Get-ImeStatus -Japanese (New-Ja @($msime)) -GoogleInstalled $false }
Test-Case '日本語が無ければ何もしない' 'NoJapanese' { Get-ImeStatus -Japanese $null -GoogleInstalled $true }
Test-Case '終了コード (揃っている・日本語が無い・差・入っていない)' '0 0 1 1' { (Get-ImeExitCode -Status 'Ok'), (Get-ImeExitCode -Status 'NoJapanese'), (Get-ImeExitCode -Status 'Diff'), (Get-ImeExitCode -Status 'NoGoogle') }

# Format-ImeState: 状態の表の行
function Get-Rows { param($Japanese, [bool]$Installed = $true) @(Format-ImeState -Japanese $Japanese -GoogleInstalled $Installed -Status (Get-ImeStatus -Japanese $Japanese -GoogleInstalled $Installed)) }
Test-Case '見出し (runner が見出しとして探す字)' '日本語の入力方式 (Google 日本語入力だけにする)' { (Get-Rows (New-Ja @($google)))[0].Text }
Test-Case '揃っていれば 3 行で、⚠ は無い' '3 0' { $r = Get-Rows (New-Ja @($google)); "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case '一覧の行は名前で' '  言語の一覧の ja : Google 日本語入力・Microsoft IME' { (Get-Rows (New-Ja @($google, $msime)))[2].Text }
Test-Case '外すものに ⚠ を付ける' '⚠ Microsoft IME → 外す' { (Get-Rows (New-Ja @($google, $msime)))[3].Text }
Test-Case '一覧に無い Google 日本語入力は足すと出す' '⚠ Microsoft IME → 外す ⚠ Google 日本語入力 → 足す' { @((Get-Rows (New-Ja @($msime)))[3..4] | ForEach-Object { $_.Text }) }
Test-Case '入っていなければ ⚠ を付ける (外すとは出さない)' '3 1' { $r = Get-Rows (New-Ja @($msime)) -Installed $false; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }

# Get-ImeWriteScript: 書く本文 (同じ一覧を書き戻し、日本語の TIP を Google 日本語入力だけにする)
$write = Get-ImeWriteScript -Tag 'ja'
Test-Case '書く本文は、日本語の一覧を空にして Google 日本語入力を足し、一覧ごと書き戻す' 'True True True True' {
    $write.Contains("Where-Object { `$_.LanguageTag -eq 'ja' }"), $write.Contains('.InputMethodTips.Clear()'), $write.Contains(".InputMethodTips.Add('$google')"), $write.Contains('Set-WinUserLanguageList -LanguageList $list -Force')
}
Test-Case '書く本文は PowerShell として読める' 0 {
    $errors = $null
    $null = [System.Management.Automation.Language.Parser]::ParseInput($write, [ref]$null, [ref]$errors)
    @($errors).Count
}
Test-Case '読む本文は PowerShell として読める' 0 {
    $errors = $null
    $null = [System.Management.Automation.Language.Parser]::ParseInput((Get-ImeReadScript), [ref]$null, [ref]$errors)
    @($errors).Count
}
Test-Case '読む本文は List を単一オブジェクトで返す複数言語 (ja・en-US) を 1 言語 1 行で出し、日本語の差を拾える' "2 ja`t$msime,$google en-US`t0409:00000409 ja Diff" {
    function Get-WinUserLanguageList {
        $l = [System.Collections.Generic.List[object]]::new()
        $l.Add([pscustomobject]@{ LanguageTag = 'ja'; InputMethodTips = [System.Collections.Generic.List[string]]@($msime, $google) })
        $l.Add([pscustomobject]@{ LanguageTag = 'en-US'; InputMethodTips = [System.Collections.Generic.List[string]]@('0409:00000409') })
        Write-Output -NoEnumerate $l
    }
    $got = @(& ([scriptblock]::Create((Get-ImeReadScript))))
    $ja = Select-JapaneseLanguage -Languages @(ConvertFrom-ImeLanguageLines -Lines $got)
    $st = Get-ImeStatus -Japanese $ja -GoogleInstalled $true
    "$($got.Count) $($got -join ' ') $($ja.LanguageTag) $st"
}
Test-Case '読む本文は単一言語と空の List でも正しく扱う' "1 ja`t$google 0" {
    function Get-WinUserLanguageList {
        $l = [System.Collections.Generic.List[object]]::new()
        $l.Add([pscustomobject]@{ LanguageTag = 'ja'; InputMethodTips = [System.Collections.Generic.List[string]]@($google) })
        Write-Output -NoEnumerate $l
    }
    $one = @(& ([scriptblock]::Create((Get-ImeReadScript))))
    function Get-WinUserLanguageList {
        $l = [System.Collections.Generic.List[object]]::new()
        Write-Output -NoEnumerate $l
    }
    $empty = @(& ([scriptblock]::Create((Get-ImeReadScript))))
    "$($one.Count) $($one -join ' ') $($empty.Count)"
}
Test-Case '書く本文は List を単一オブジェクトで返す複数言語から ja だけを書き換え、他言語と並びを保つ' "0 2|ja=$google;en-US=0409:00000409" {
    $pwsh = (Get-Process -Id $PID).Path
    $harness = @"
function Get-WinUserLanguageList {
    `$l = [System.Collections.Generic.List[object]]::new()
    `$jaTips = [System.Collections.Generic.List[string]]::new()
    `$jaTips.Add('$msime')
    `$jaTips.Add('$google')
    `$enTips = [System.Collections.Generic.List[string]]::new()
    `$enTips.Add('0409:00000409')
    `$l.Add([pscustomobject]@{ LanguageTag = 'ja'; InputMethodTips = `$jaTips })
    `$l.Add([pscustomobject]@{ LanguageTag = 'en-US'; InputMethodTips = `$enTips })
    Write-Output -NoEnumerate `$l
}
function Set-WinUserLanguageList {
    param(`$LanguageList, [switch]`$Force)
    `$pairs = @(foreach (`$x in `$LanguageList) { "`$(`$x.LanguageTag)=`$(`$x.InputMethodTips -join ',')" }) -join ';'
    Write-Output "`$(`$LanguageList.Count)|`$pairs"
}
$write
"@
    $b64 = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($harness))
    $out = @(& $pwsh -NoProfile -NonInteractive -EncodedCommand $b64 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $($out -join ' ')"
}
Test-Case '書く本文は対象の言語が無ければ書き戻さずに終了コード 3' '3 ' {
    $pwsh = (Get-Process -Id $PID).Path
    $missing = Get-ImeWriteScript -Tag 'fr-FR'
    $harness = @"
function Get-WinUserLanguageList {
    `$l = [System.Collections.Generic.List[object]]::new()
    `$l.Add([pscustomobject]@{ LanguageTag = 'en-US'; InputMethodTips = [System.Collections.Generic.List[string]]@('0409:00000409') })
    Write-Output -NoEnumerate `$l
}
function Set-WinUserLanguageList { param(`$LanguageList, [switch]`$Force) Write-Output 'CALLED' }
$missing
"@
    $b64 = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($harness))
    $out = @(& $pwsh -NoProfile -NonInteractive -EncodedCommand $b64 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $($out -join ' ')"
}

# 本体の入口: Linux の pwsh には Windows PowerShell が無いので、言語の一覧を読めず終了コード 2。
# Windows では本物の Windows PowerShell が実機の一覧を読むため飛ばす (5.1 には $IsWindows が無いので先に版を見る)
if ($PSVersionTable.PSVersion.Major -ge 6 -and -not $IsWindows) {
    Test-Case '入口: -Check は言語の一覧を読めなければ終了コード 2' '2 True' {
        $pwsh = (Get-Process -Id $PID).Path
        $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Set-GoogleImeOnly.ps1') -Check 2>&1 | ForEach-Object { "$_" })
        "$LASTEXITCODE $(($out -join "`n") -like '*言語の一覧を読めない*')"
    }
} else {
    Write-Host 'skip 入口: -Check は言語の一覧を読めなければ終了コード 2 (Windows では実機の Windows PowerShell が一覧を読むため)'
}

# ---------------------------------------------------------------------------
# Invoke-SetGoogleImeOnly の流れ。Windows PowerShell と言語の一覧を偽物に差し替えて、書く本文と、揃わないときの扱いを確かめる。
# ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

function Get-ImeState { $script:States.Dequeue() }
function Invoke-WindowsPowerShell { param([string]$Script) $script:Calls.Add($Script); [pscustomobject]@{ ExitCode = $script:WriteCode; Lines = @() } }

function New-State { param($Japanese, [bool]$Installed = $true, [string]$ReadError = $null) [pscustomobject]@{ Japanese = $Japanese; GoogleInstalled = $Installed; ReadError = $ReadError } }

# 1 回ぶんの流れを走らせ、打った本文の数・画面の行・終了コードを返す。$States は Get-ImeState が返す順 (揃える前と、揃えた後に読み直したもの)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [int]$WriteCode = 0)
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:WriteCode = $WriteCode
    $out = @(Invoke-SetGoogleImeOnly -Check:$Check 6>&1)
    [pscustomobject]@{
        Calls = $script:Calls.Count
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }

$both = New-State -Japanese (New-Ja @($google, $msime))
$only = New-State -Japanese (New-Ja @($google))
Test-Case '-Check は揃っていれば 0 で、何も書かない' '0 0 揃っている' { $r = Invoke-Flow -States @($only) -Check; "$($r.Code) $($r.Calls) $(Get-LastLine $r.Text)" }
Test-Case '-Check は差があれば 1 で、何も書かず、Set-GoogleImeOnly で揃えると出す' '1 0 True' {
    $r = Invoke-Flow -States @($both) -Check
    "$($r.Code) $($r.Calls) $((Get-LastLine $r.Text).Contains('→ Set-GoogleImeOnly で揃える'))"
}
Test-Case 'Google 日本語入力が入っていなければ、書かずに ※ の手順で直すと出す (揃えるときも)' '1 0 True True' {
    $r = Invoke-Flow -States @((New-State -Japanese (New-Ja @($msime)) -Installed $false))
    "$($r.Code) $($r.Calls) $($r.Text.Contains('→ ※ の手順で直す')) $($r.Text.Contains('※ Google 日本語入力を入れてから'))"
}
Test-Case '日本語が無ければ何も書かずに 0' '0 0' { $r = Invoke-Flow -States @((New-State -Japanese $null)); "$($r.Code) $($r.Calls)" }
Test-Case '言語の一覧を読めなければ 2' '2 0' { $r = Invoke-Flow -States @((New-State -Japanese $null -ReadError 'boom')) -Check; "$($r.Code) $($r.Calls)" }
Test-Case '揃えるときは書く本文を 1 回打ち、読み直して揃っていれば 0' '0 1 揃えた' { $r = Invoke-Flow -States @($both, $only); "$($r.Code) $($r.Calls) $(Get-LastLine $r.Text)" }
Test-Case '書いても読み直して揃っていなければ 1 で、打ち直し方を出す' '1 True' { $r = Invoke-Flow -States @($both, $both) -WriteCode 1; "$($r.Code) $($r.Text -like '*Set-GoogleImeOnly を打ち直す*')" }

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
