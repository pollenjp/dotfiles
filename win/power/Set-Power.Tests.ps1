# win/power/Set-Power.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# powercfg とレジストリに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「電源とスクリーンセーバー」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/power/Set-Power.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Set-Power.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Set-Power.ps1')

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

# ConvertFrom-PowerQuery: powercfg /q (/qh) の出力の、最後の 2 つの 16 進のうち前 (AC)。言葉は表示言語で変わる
$english = @(
    'Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)',
    '  Subgroup GUID: 7516b95f-f776-4464-8c53-06167f40cc99  (Display)',
    '    Power Setting GUID: 3c0bc021-c8a8-4e07-a973-6b14cbcb2b7e  (Turn off display after)',
    '      Minimum Possible Setting: 0x00000000',
    '      Maximum Possible Setting: 0xffffffff',
    '      Possible Settings increment: 0x00000001',
    '      Possible Settings units: Seconds',
    '    Current AC Power Setting Index: 0x00000258',
    '    Current DC Power Setting Index: 0x0000012c'
)
$japanese = @(
    '電源設定の GUID: 3c0bc021-c8a8-4e07-a973-6b14cbcb2b7e  (次の時間が経過後ディスプレイの電源を切る)',
    '      利用可能な設定の最小値: 0x00000000',
    '      利用可能な設定の最大値: 0xffffffff',
    '      利用可能な設定の増分: 0x00000001',
    '      利用可能な設定の単位: 秒',
    '    現在の AC 電源設定のインデックス: 0x00004650',
    '    現在の DC 電源設定のインデックス: 0x00000000'
)
Test-Case 'AC の値は最後から 2 つ目の 16 進 (英語)' 600 { ConvertFrom-PowerQuery -Lines $english }
Test-Case 'AC の値は最後から 2 つ目の 16 進 (日本語)' 18000 { ConvertFrom-PowerQuery -Lines $japanese }
Test-Case '16 進が 2 つ無ければ読めない' '' { ConvertFrom-PowerQuery -Lines @('Invalid Parameters -- try "/?" for help') }
Test-Case 'GUID の中の 16 進の字は拾わない' 0 { ConvertFrom-PowerQuery -Lines @('GUID: 0xdeadbeefcafe 381b4222', 'AC: 0x00000000', 'DC: 0x00000001') }
Test-Case '隠れた設定で /q が見出しだけを返せば読めない' '' {
    ConvertFrom-PowerQuery -Lines @('Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)', '  Subgroup GUID: 238c9fa8-0aad-41ed-83f4-97be242c8f20  (Sleep)')
}

# Format-PowerMinutes・Format-PowerSeconds
Test-Case '0 はしない' 'しない (0)' { Format-PowerMinutes -Minutes 0 }
Test-Case '60 で割り切れれば時間も' '5 時間 (300 分)' { Format-PowerMinutes -Minutes 300 }
Test-Case '割り切れなければ分だけ' '10 分' { Format-PowerMinutes -Minutes 10 }
Test-Case '秒は分で割り切れれば分の字' '10 分' { Format-PowerSeconds -Seconds 600 }
Test-Case '分で割り切れない秒はそのまま' '90 秒' { Format-PowerSeconds -Seconds 90 }

# Get-PowerDiffs
$items = Get-PowerItems
$want = @{ MonitorOff = 120; Sleep = 300; Hibernate = 0 }
Test-Case '/change の名前' 'monitor-timeout-ac standby-timeout-ac hibernate-timeout-ac' { @($items | ForEach-Object { $_.Change }) }
Test-Case '値ごとに、揃っている・違う・読めない' 'Ok Diff Unknown' {
    @(Get-PowerDiffs -Items $items -Want $want -Have @{ MonitorOff = 7200; Sleep = 600; Hibernate = $null } | ForEach-Object { $_.Status })
}

# 引数の既定 (runner の [power] の既定 (win/runner/src/host.rs の PowerValues::default) と同じにする)
Test-Case '引数の既定は、画面を消すまで 120 分・スリープ 300 分・休止状態にしない・スクリーンセーバーなし' '120 300 0 off' {
    $ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'Set-Power.ps1'), [ref]$null, [ref]$null)
    foreach ($name in @('MonitorOffMinutes', 'SleepMinutes', 'HibernateMinutes', 'ScreenSaver')) {
        @($ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq $name })[0].DefaultValue.Value
    }
}

# Get-ScreenSaverStatus
Test-Case 'off で SCRNSAVE.EXE が無ければ揃っている' 'Ok' { Get-ScreenSaverStatus -Mode 'off' -Exe '' -PolicyExe '' -PolicyActive '' }
Test-Case 'off で SCRNSAVE.EXE があればなしにする' 'Diff' { Get-ScreenSaverStatus -Mode 'off' -Exe 'C:\Windows\system32\Mystify.scr' -PolicyExe '' -PolicyActive '' }
Test-Case '方針が SCRNSAVE.EXE を決めていれば書かない' 'Policy' { Get-ScreenSaverStatus -Mode 'off' -Exe 'C:\x.scr' -PolicyExe 'C:\x.scr' -PolicyActive '' }
Test-Case '方針が ScreenSaveActive を 1 にしていれば、ユーザーの値が無くても書けない' 'Policy' { Get-ScreenSaverStatus -Mode 'off' -Exe '' -PolicyExe '' -PolicyActive '1' }
Test-Case '方針が止めていれば (ScreenSaveActive が 0)、ユーザーの値によらず揃っている' 'Ok' { Get-ScreenSaverStatus -Mode 'off' -Exe 'C:\x.scr' -PolicyExe 'C:\x.scr' -PolicyActive '0' }
Test-Case 'keep なら触らない' 'Keep' { Get-ScreenSaverStatus -Mode 'keep' -Exe 'C:\x.scr' -PolicyExe '' -PolicyActive '1' }

# Get-PowerExitCode・Test-PowerFixable
function New-Diffs { param([hashtable]$Have) @(Get-PowerDiffs -Items $items -Want $want -Have $Have) }
$okHave = @{ MonitorOff = 7200; Sleep = 18000; Hibernate = 0 }
Test-Case '全部揃っていれば 0' 0 { Get-PowerExitCode -Diffs (New-Diffs $okHave) -ScreenSaverStatus 'Ok' }
Test-Case '電源の値が違えば 1' 1 { Get-PowerExitCode -Diffs (New-Diffs @{ MonitorOff = 600; Sleep = 18000; Hibernate = 0 }) -ScreenSaverStatus 'Ok' }
Test-Case 'スクリーンセーバーが違えば 1' 1 { Get-PowerExitCode -Diffs (New-Diffs $okHave) -ScreenSaverStatus 'Diff' }
Test-Case '方針で決まったスクリーンセーバーも 1' 1 { Get-PowerExitCode -Diffs (New-Diffs $okHave) -ScreenSaverStatus 'Policy' }
Test-Case 'keep なら、ほかが揃っていれば 0' 0 { Get-PowerExitCode -Diffs (New-Diffs $okHave) -ScreenSaverStatus 'Keep' }
Test-Case '電源の値がどれも読めなければ 2' 2 { Get-PowerExitCode -Diffs (New-Diffs @{ MonitorOff = $null; Sleep = $null; Hibernate = $null }) -ScreenSaverStatus 'Ok' }
Test-Case '方針のスクリーンセーバーだけなら揃えられない' 'False' { Test-PowerFixable -Diffs (New-Diffs $okHave) -ScreenSaverStatus 'Policy' }
$unknownHave = @{ MonitorOff = 7200; Sleep = 18000; Hibernate = $null }
Test-Case '読めない値は 1 (揃っていない)' 1 { Get-PowerExitCode -Diffs (New-Diffs $unknownHave) -ScreenSaverStatus 'Ok' }
Test-Case '読めない値だけなら揃えにいかない (書いても読み直せない)' 'False' { Test-PowerFixable -Diffs (New-Diffs $unknownHave) -ScreenSaverStatus 'Ok' }
Test-Case '読めない値があっても、読めた値の差は揃えにいく' 'True' { Test-PowerFixable -Diffs (New-Diffs @{ MonitorOff = 600; Sleep = 18000; Hibernate = $null }) -ScreenSaverStatus 'Ok' }

# Test-PowerSettled: 揃えた後に揃ったか (読めない値は数えない)
Test-Case '揃えた後、読めない値は数えない' 'True' { Test-PowerSettled -Diffs (New-Diffs $unknownHave) -ScreenSaverStatus 'Ok' }
Test-Case '揃えた後、差が残れば揃っていない' 'False' { Test-PowerSettled -Diffs (New-Diffs @{ MonitorOff = 600; Sleep = 18000; Hibernate = 0 }) -ScreenSaverStatus 'Ok' }
Test-Case '揃えた後、方針のスクリーンセーバーは揃っていない' 'False' { Test-PowerSettled -Diffs (New-Diffs $okHave) -ScreenSaverStatus 'Policy' }
Test-Case '揃えた後、keep は揃っている' 'True' { Test-PowerSettled -Diffs (New-Diffs $okHave) -ScreenSaverStatus 'Keep' }

# Format-PowerState: 状態の表の行
function Get-Rows { param($Diffs, [string]$Saver = 'Ok', [string]$Exe = '') @(Format-PowerState -Diffs $Diffs -ScreenSaverStatus $Saver -Exe $Exe) }
Test-Case '見出し (runner が見出しとして探す字)' '電源とスクリーンセーバー (電源につないだとき。ホストの値の [power])' { (Get-Rows (New-Diffs $okHave))[0].Text }
Test-Case '揃っていれば 5 行で、⚠ は無い' '5 0' { $r = Get-Rows (New-Diffs $okHave); "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case '違う値は今の値と揃える値' '⚠ 画面を消すまで  : 10 分 → 2 時間 (120 分) にする' { (Get-Rows (New-Diffs @{ MonitorOff = 600; Sleep = 18000; Hibernate = 0 }))[1].Text }
Test-Case 'しないのは「しない」' '  休止状態まで   : しない (0)' { (Get-Rows (New-Diffs $okHave))[3].Text }
Test-Case 'スクリーンセーバーをなしにする行' '⚠ スクリーンセーバー : C:\x.scr → なしにする' { (Get-Rows (New-Diffs $okHave) -Saver 'Diff' -Exe 'C:\x.scr')[4].Text }
Test-Case '方針で決まったスクリーンセーバーの行' '⚠ スクリーンセーバー : グループ ポリシーで決まっている (runner は書かない)' { (Get-Rows (New-Diffs $okHave) -Saver 'Policy')[4].Text }
Test-Case '読めない値の行 (揃えない)' '⚠ 休止状態まで   : 読めない (ホストの値は しない (0)。runner は揃えない)' { (Get-Rows (New-Diffs $unknownHave))[3].Text }

# 本体の入口: Linux の pwsh には powercfg が無いので「読めない」の 2 になる
Test-Case '入口: -Check は電源の値を読めなければ終了コード 2' '2 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Set-Power.ps1') -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*電源の値を読めない*')"
}
Test-Case '入口: 範囲の外の分は終了コード 2' '2' {
    $pwsh = (Get-Process -Id $PID).Path
    $null = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Set-Power.ps1') -SleepMinutes 10081 -Check 2>&1)
    "$LASTEXITCODE"
}

# ---------------------------------------------------------------------------
# Invoke-SetPower の流れ。powercfg とレジストリを偽物に差し替えて、打つものと、揃わないときの扱いを確かめる。
# ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

function Get-PowerState { param([object[]]$Items) $script:States.Dequeue() }
function Invoke-PowerCfg { param([string[]]$Arguments) $script:Calls.Add($Arguments -join ' '); [pscustomobject]@{ ExitCode = 0; Lines = @() } }
function Set-ScreenSaverNone { $script:Calls.Add('screensaver none') }

function New-State {
    param([hashtable]$Have = $okHave, [string]$Exe = '', [string]$PolicyExe = '', [string]$PolicyActive = '')
    [pscustomobject]@{ Have = $Have; Exe = $Exe; PolicyExe = $PolicyExe; PolicyActive = $PolicyActive }
}

# 1 回ぶんの流れを走らせ、打ったもの・画面の行・終了コードを返す。$States は Get-PowerState が返す順 (揃える前と、揃えた後に読み直したもの)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [string]$Mode = 'off')
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $out = @(Invoke-SetPower -Want $want -ScreenSaverMode $Mode -Check:$Check 6>&1)
    [pscustomobject]@{
        Calls = ($script:Calls -join ', ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }

$drift = New-State -Have @{ MonitorOff = 600; Sleep = 1800; Hibernate = 0 } -Exe 'C:\x.scr'
Test-Case '-Check は揃っていれば 0 で、何も打たない' '0 [] 揃っている' { $r = Invoke-Flow -States @((New-State)) -Check; "$($r.Code) [$($r.Calls)] $(Get-LastLine $r.Text)" }
Test-Case '-Check は差があれば 1 で、何も打たず、Set-Power で揃えると出す' '1 [] True' {
    $r = Invoke-Flow -States @($drift) -Check
    "$($r.Code) [$($r.Calls)] $($r.Text.Contains('⚠️ 電源の設定がホストの値と違う → Set-Power で揃える ⚠️'))"
}
Test-Case '揃えるときは違う値だけを powercfg /change で書き、スクリーンセーバーをなしにする' '0 [/change monitor-timeout-ac 120, /change standby-timeout-ac 300, screensaver none] 揃えた' {
    $r = Invoke-Flow -States @($drift, (New-State)); "$($r.Code) [$($r.Calls)] $(Get-LastLine $r.Text)"
}
Test-Case 'keep ならスクリーンセーバーに触らない' '0 []' { $r = Invoke-Flow -States @((New-State -Exe 'C:\x.scr')) -Mode 'keep'; "$($r.Code) [$($r.Calls)]" }
Test-Case '方針で決まったスクリーンセーバーだけなら、-Check は ※ の手順で直すと出す (揃えない)' '1 True True' {
    $r = Invoke-Flow -States @((New-State -Exe 'C:\x.scr' -PolicyExe 'C:\x.scr')) -Check
    "$($r.Code) $($r.Text.Contains('→ ※ の手順で直す')) $($r.Text.Contains('※ [段 3: 人] スクリーンセーバーは方針'))"
}
Test-Case '方針で決まったスクリーンセーバーだけなら、揃えるときも何も打たない' '1 [] True' {
    $r = Invoke-Flow -States @((New-State -Exe 'C:\x.scr' -PolicyExe 'C:\x.scr')); "$($r.Code) [$($r.Calls)] $($r.Text.Contains('→ ※ の手順で直す'))"
}
$unknownOnly = New-State -Have $unknownHave
Test-Case '読めない値だけなら、-Check は ※ の手順で直すと出す (Set-Power で揃えるとは出さない)' '1 False True True' {
    $r = Invoke-Flow -States @($unknownOnly) -Check
    "$($r.Code) $($r.Text.Contains('→ Set-Power で揃える')) $($r.Text.Contains('→ ※ の手順で直す')) $($r.Text.Contains('※ [段 1: コマンド] 休止状態までの値を読めない。PowerShell で powercfg /qh SCHEME_CURRENT SUB_SLEEP HIBERNATEIDLE'))"
}
Test-Case '読めない値だけなら、揃えるときも何も打たない (毎回落ちない)' '1 []' { $r = Invoke-Flow -States @($unknownOnly); "$($r.Code) [$($r.Calls)]" }
Test-Case '読めない値と読めた値の差があれば、読めた値だけを書き、読めない値は数えずに揃えたとする' '0 [/change monitor-timeout-ac 120] 揃えた' {
    $mixed = New-State -Have @{ MonitorOff = 600; Sleep = 18000; Hibernate = $null }
    $r = Invoke-Flow -States @($mixed, $unknownOnly); "$($r.Code) [$($r.Calls)] $(Get-LastLine $r.Text)"
}
Test-Case '揃えても読み直して揃っていなければ 1 で、組織の管理を確かめると出す' '1 True' {
    $r = Invoke-Flow -States @($drift, $drift); "$($r.Code) $($r.Text -like '*組織の管理*')"
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
