# win/alt-tab/Set-AltTab.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# レジストリに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「Alt+Tab のタブ表示」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/alt-tab/Set-AltTab.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Set-AltTab.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Set-AltTab.ps1')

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

# 鍵・値の名前・揃える値
Test-Case 'ユーザー設定の鍵・値の名前・揃える値' 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced MultiTaskingAltTabFilter 3' {
    (Get-AltTabKey), (Get-AltTabName), (Get-AltTabWant)
}
Test-Case '組織の管理の鍵・値の名前 (書く先の鍵は Policies でない)' 'HKCU:\Software\Policies\Microsoft\Windows\Explorer MultiTaskingAltTabFilter False' {
    (Get-AltTabPolicyKey), (Get-AltTabPolicyName), ((Get-AltTabKey) -match '^HK(LM|CU):\\Software\\Policies\\')
}

# Format-AltTabValue・Format-AltTabPolicyValue
Test-Case 'ユーザー設定の値の表示 (0〜3・無し・未知の値)' 'すべてのタブ (0)|最新の 5 個のタブ (1)|最新の 3 個のタブ (2)|タブを表示しない (3)|値が無い (既定: タブを表示する)|9' {
    (Format-AltTabValue -Value '0'), (Format-AltTabValue -Value '1'), (Format-AltTabValue -Value '2'), (Format-AltTabValue -Value '3'), (Format-AltTabValue -Value $null), (Format-AltTabValue -Value '9') -join '|'
}
Test-Case '組織の管理の値の表示 (1〜4・未知の値)' 'すべてのタブ (1)|最新の 5 個のタブ (2)|最新の 3 個のタブ (3)|タブを表示しない (4)|9' {
    (Format-AltTabPolicyValue -Value '1'), (Format-AltTabPolicyValue -Value '2'), (Format-AltTabPolicyValue -Value '3'), (Format-AltTabPolicyValue -Value '4'), (Format-AltTabPolicyValue -Value '9') -join '|'
}

# Get-AltTabStatus・Get-AltTabExitCode
Test-Case 'ユーザー設定のみ: 3 は Ok、0・1・2・無しは Diff' 'Ok Diff Diff Diff Diff' {
    (Get-AltTabStatus -Value '3' -PolicyValue $null), (Get-AltTabStatus -Value '0' -PolicyValue $null), (Get-AltTabStatus -Value '1' -PolicyValue $null), (Get-AltTabStatus -Value '2' -PolicyValue $null), (Get-AltTabStatus -Value $null -PolicyValue $null)
}
Test-Case '組織の管理: 4 はユーザー設定によらず PolicyOk、1〜3 はユーザー設定が 3 でも Policy' 'PolicyOk Policy Policy Policy' {
    (Get-AltTabStatus -Value '0' -PolicyValue '4'), (Get-AltTabStatus -Value '3' -PolicyValue '1'), (Get-AltTabStatus -Value '3' -PolicyValue '2'), (Get-AltTabStatus -Value '3' -PolicyValue '3')
}
Test-Case '終了コード (Ok・PolicyOk・Diff・Policy・不明)' '0 0 1 1 2' {
    (Get-AltTabExitCode -Status 'Ok'), (Get-AltTabExitCode -Status 'PolicyOk'), (Get-AltTabExitCode -Status 'Diff'), (Get-AltTabExitCode -Status 'Policy'), (Get-AltTabExitCode -Status 'Unknown')
}

# Format-AltTabState: 状態の表の行
Test-Case '見出し (runner が見出しとして探す字)' 'Alt+Tab の設定 (Edge のタブを表示しない)' { (Format-AltTabState -Value '3' -PolicyValue $null -Status 'Ok')[0].Text }
Test-Case '揃っているときは 2 行で ⚠ は無い' '2 0   MultiTaskingAltTabFilter : タブを表示しない (3)' {
    $r = @(Format-AltTabState -Value '3' -PolicyValue $null -Status 'Ok')
    "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count) $($r[1].Text)"
}
Test-Case '差があるときは ⚠ で変換先を出す' 'True ⚠ MultiTaskingAltTabFilter : 最新の 5 個のタブ (1) → タブを表示しない (3) にする' {
    $r = @(Format-AltTabState -Value '1' -PolicyValue $null -Status 'Diff')
    "$($r[1].Warn) $($r[1].Text)"
}
Test-Case '値が無いときも ⚠ で既定から変えると出す' 'True ⚠ MultiTaskingAltTabFilter : 値が無い (既定: タブを表示する) → タブを表示しない (3) にする' {
    $r = @(Format-AltTabState -Value $null -PolicyValue $null -Status 'Diff')
    "$($r[1].Warn) $($r[1].Text)"
}
Test-Case '組織の管理が 4 (タブを表示しない) なら ⚠ なし' 'False   MultiTaskingAltTabFilter : タブを表示しない (組織の管理で決まっている)' {
    $r = @(Format-AltTabState -Value '0' -PolicyValue '4' -Status 'PolicyOk')
    "$($r[1].Warn) $($r[1].Text)"
}
Test-Case '組織の管理が別の値なら ⚠ で書かないと出す' 'True ⚠ MultiTaskingAltTabFilter : 組織の管理で決まっている (最新の 3 個のタブ (3)。runner は書かない)' {
    $r = @(Format-AltTabState -Value '3' -PolicyValue '3' -Status 'Policy')
    "$($r[1].Warn) $($r[1].Text)"
}

# 締めの行・※ の行・書く前の JSON
Test-Case '差があるときの締めの行は → Set-AltTab で揃える を持つ' 'True' { (Get-AltTabSyncLine).Contains('→ Set-AltTab で揃える') }
Test-Case '組織の管理の締めの行は → ※ の手順で直す を持つ' 'True' { (Get-AltTabManualLine).Contains('→ ※ の手順で直す') }
Test-Case '組織の管理の ※ の行は段 3 で鍵と値を出し、Policy 以外では出さない' '※ [段 3: 人] Alt+Tab のタブ表示は、組織の管理 (グループ ポリシーまたは MDM: HKCU:\Software\Policies\Microsoft\Windows\Explorer\MultiTaskingAltTabFilter = 2) で決まっている (runner は書かない)。外せるなら管理者に聞く|0' {
    $note = Format-AltTabManualNotes -PolicyValue '2' -Status 'Policy'
    $none = @(Format-AltTabManualNotes -PolicyValue '4' -Status 'PolicyOk')
    "$note|$($none.Count)"
}
Test-Case '反映案内の ※ の行は段 3 で、再起動で効くの印を含まない' 'True False' {
    $n = Format-AltTabApplyNote
    "$($n.StartsWith('※ [段 3: 人] ')) $($n.Contains('再起動で効く'))"
}
Test-Case '書く前の値の JSON (値あり・値なし)' '{"MultiTaskingAltTabFilter":"1","savedAt":"2026-12-17T00:00:00+09:00"}|{"MultiTaskingAltTabFilter":null,"savedAt":"2026-12-17T00:00:00+09:00"}' {
    (ConvertTo-AltTabPrevious -Value '1' -SavedAt '2026-12-17T00:00:00+09:00'), (ConvertTo-AltTabPrevious -Value $null -SavedAt '2026-12-17T00:00:00+09:00') -join '|'
}

# 本体の入口: Linux の pwsh にはレジストリが無いので終了コード 2、Windows では読み取りだけで 0 または 1
if (-not (Test-AltTabRegistry)) {
    Test-Case '入口 (Linux): -Check は読めなければ終了コード 2 で見出しを出す' '2 True True' {
        $pwsh = (Get-Process -Id $PID).Path
        $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Set-AltTab.ps1') -Check 2>&1 | ForEach-Object { "$_" })
        $text = $out -join "`n"
        $code = $LASTEXITCODE
        $unreadable = $text.Contains('(レジストリ) を読めない')
        $header = $text.Contains('Alt+Tab の設定 (Edge のタブを表示しない)')
        "$code $unreadable $header"
    }
} else {
    Test-Case '入口 (Windows): -Check は見出しを出して 0 または 1 で終わる' 'True True' {
        $pwsh = (Get-Process -Id $PID).Path
        $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Set-AltTab.ps1') -Check 2>&1 | ForEach-Object { "$_" })
        $text = $out -join "`n"
        $code = $LASTEXITCODE
        $okCode = $code -in @(0, 1)
        $header = $text.Contains('Alt+Tab の設定 (Edge のタブを表示しない)')
        "$okCode $header"
    }
}

# ---------------------------------------------------------------------------
# Invoke-SetAltTab の流れ。レジストリと書き込みを偽物に差し替えて確かめる。
# ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

$StateDir = Join-Path ([IO.Path]::GetTempPath()) "alt-tab-test-$PID"
function Test-AltTabRegistry { $script:HasRegistry }
function Get-AltTabState { $script:States.Dequeue() }
function Set-AltTabValue {
    $script:Writes++
    if ($script:WriteError) { throw $script:WriteError }
}

function New-AltTabState {
    param($Value = $null, $PolicyValue = $null)
    [pscustomobject]@{ Value = $Value; PolicyValue = $PolicyValue }
}

function Invoke-Flow {
    param([object[]]$States = @(), [switch]$Check, [bool]$HasRegistry = $true, [string]$WriteError = '')
    $script:HasRegistry = $HasRegistry
    $script:Writes = 0
    $script:WriteError = $WriteError
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $out = @(Invoke-SetAltTab -Check:$Check -StateDir $StateDir 6>&1)
    [pscustomobject]@{
        Writes = $script:Writes
        Text   = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code   = @($out | Where-Object { $_ -is [int] })[-1]
        Left   = $script:States.Count
    }
}
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }
$previousFile = Join-Path $StateDir 'alt-tab.previous.json'

try {
    Test-Case 'レジストリを読めなければ 2 で、見出しと段 1 の ※ を出す' '2 0 True True' {
        $r = Invoke-Flow -HasRegistry $false -Check
        "$($r.Code) $($r.Writes) $($r.Text.Contains('(レジストリ) を読めない')) $((Get-LastLine $r.Text).StartsWith('※ [段 1: コマンド] '))"
    }
    Test-Case '-Check は 3 なら 0 で何も書かない' '0 0 揃っている' {
        $r = Invoke-Flow -States @((New-AltTabState -Value '3')) -Check
        "$($r.Code) $($r.Writes) $(Get-LastLine $r.Text)"
    }
    Test-Case '-Check は組織の管理が 4 なら 0 で何も書かない' '0 0 揃っている' {
        $r = Invoke-Flow -States @((New-AltTabState -Value '0' -PolicyValue '4')) -Check
        "$($r.Code) $($r.Writes) $(Get-LastLine $r.Text)"
    }
    Test-Case '-Check は差があれば 1 で何も書かず、→ Set-AltTab で揃える を出し ※ を出さない' '1 0 True False' {
        $r = Invoke-Flow -States @((New-AltTabState -Value '1')) -Check
        "$($r.Code) $($r.Writes) $((Get-LastLine $r.Text).Contains('→ Set-AltTab で揃える')) $($r.Text.Contains('※ '))"
    }
    Test-Case '-Check は組織の管理が別の値なら 1 で → ※ の手順で直す と段 3 の ※ を出す' '1 0 True True' {
        $r = Invoke-Flow -States @((New-AltTabState -Value '3' -PolicyValue '2')) -Check
        "$($r.Code) $($r.Writes) $($r.Text.Contains('→ ※ の手順で直す')) $((Get-LastLine $r.Text).StartsWith('※ [段 3: 人] Alt+Tab のタブ表示は、組織の管理'))"
    }
    Test-Case '揃える流れでも、組織の管理が別の値なら書かずに 1 (読み直さない)' '1 0 0' {
        $r = Invoke-Flow -States @((New-AltTabState -Value '1' -PolicyValue '2'))
        "$($r.Code) $($r.Writes) $($r.Left)"
    }
    Test-Case '揃える流れは書いて読み直し、0 で反映案内の ※ と揃えたを出す' '0 1 True 揃えた' {
        $r = Invoke-Flow -States @((New-AltTabState -Value '1'), (New-AltTabState -Value '3'))
        "$($r.Code) $($r.Writes) $($r.Text.Contains('※ [段 3: 人] 今のサインイン中にすぐ効かせるなら、')) $(Get-LastLine $r.Text)"
    }
    Test-Case '初めて書くときの前の値を alt-tab.previous.json に残す' 'True' {
        (Get-Content -LiteralPath $previousFile -Raw).StartsWith('{"MultiTaskingAltTabFilter":"1","savedAt":')
    }
    Test-Case '前に残した値は上書きしない (戻すときの元の値)' 'True' {
        $null = Invoke-Flow -States @((New-AltTabState -Value '2'), (New-AltTabState -Value '3'))
        (Get-Content -LiteralPath $previousFile -Raw).StartsWith('{"MultiTaskingAltTabFilter":"1","savedAt":')
    }
    Test-Case '初回の前の値が無いときは null で残す' 'True' {
        Remove-Item -LiteralPath $previousFile -Force
        $null = Invoke-Flow -States @((New-AltTabState -Value $null), (New-AltTabState -Value '3'))
        (Get-Content -LiteralPath $previousFile -Raw).StartsWith('{"MultiTaskingAltTabFilter":null,"savedAt":')
    }
    Test-Case '書き込みに失敗して読み直しでも差が残れば 1 で打ち直し方を出す' '1 1 True True' {
        $r = Invoke-Flow -States @((New-AltTabState -Value '1'), (New-AltTabState -Value '1')) -WriteError 'access denied'
        "$($r.Code) $($r.Writes) $($r.Text.Contains('書けなかった: access denied')) $((Get-LastLine $r.Text).Contains('Set-AltTab を打ち直す'))"
    }
} finally {
    Remove-Item -LiteralPath $StateDir -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
