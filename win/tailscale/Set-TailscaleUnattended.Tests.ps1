# win/tailscale/Set-TailscaleUnattended.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# レジストリ・UAC の昇格・tailscale.exe に触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「Tailscale の無人運転」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/tailscale/Set-TailscaleUnattended.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Set-TailscaleUnattended.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Set-TailscaleUnattended.ps1')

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

$Key = 'HKLM:\SOFTWARE\Policies\Tailscale'
$Exe = 'C:\Program Files\Tailscale\tailscale.exe'

# 書く場所と値 (Tailscale の公式の文書の Windows のシステムポリシー)
Test-Case 'ポリシーは HKLM\SOFTWARE\Policies\Tailscale の UnattendedMode で、書く値は always' "$Key UnattendedMode always" { "$(Get-TailscalePolicyKey) $(Get-TailscaleUnattendedName) $(Get-TailscaleUnattendedWant)" }
Test-Case '書いた記録は tailscale-unattended.previous.json' 'tailscale-unattended.previous.json' { Get-TailscaleUnattendedRecordName }
Test-Case '手で打つ形: always は引数なし、unset は -Unattended unset' 'Set-TailscaleUnattended|Set-TailscaleUnattended -Unattended unset' { "$(Get-TailscaleUnattendedCommand -Want always)|$(Get-TailscaleUnattendedCommand -Want unset)" }

# Test-TailscaleUnattendedAlways: dotfiles の書く always か (文字列の値で、大文字小文字は見ない)
Test-Case 'REG_SZ の always は always' 'True' { Test-TailscaleUnattendedAlways -Value 'always' -Kind String }
Test-Case '大文字小文字は見ない' 'True' { Test-TailscaleUnattendedAlways -Value 'Always' -Kind String }
Test-Case 'REG_EXPAND_SZ も文字列として読む' 'True' { Test-TailscaleUnattendedAlways -Value 'always' -Kind ExpandString }
Test-Case '文字列でない値は always にしない (Tailscale は文字列として読めない)' 'False' { Test-TailscaleUnattendedAlways -Value 'always' -Kind MultiString }
Test-Case 'never は always でない' 'False' { Test-TailscaleUnattendedAlways -Value 'never' -Kind String }
Test-Case '値が無ければ always でない' 'False' { Test-TailscaleUnattendedAlways -Value $null -Kind '' }

# Get-TailscaleUnattendedStatus: 状態
Test-Case 'always にする: always があれば Ok' 'Ok' { Get-TailscaleUnattendedStatus -Want always -Value 'always' -Kind String -Recorded $true }
Test-Case 'always にする: dotfiles が書いていない always でも Ok' 'Ok' { Get-TailscaleUnattendedStatus -Want always -Value 'always' -Kind String -Recorded $false }
Test-Case 'always にする: 値が無ければ Write' 'Write' { Get-TailscaleUnattendedStatus -Want always -Value $null -Kind '' -Recorded $false }
Test-Case 'always にする: 記録だけ残っていて値が無くても Write' 'Write' { Get-TailscaleUnattendedStatus -Want always -Value $null -Kind '' -Recorded $true }
Test-Case 'always にする: never があれば書き換えない (Held)' 'Held' { Get-TailscaleUnattendedStatus -Want always -Value 'never' -Kind String -Recorded $false }
Test-Case 'always にする: user-decides も書き換えない (Held)' 'Held' { Get-TailscaleUnattendedStatus -Want always -Value 'user-decides' -Kind String -Recorded $false }
Test-Case 'always にする: 文字列でない always も書き換えない (Held)' 'Held' { Get-TailscaleUnattendedStatus -Want always -Value 'always' -Kind MultiString -Recorded $false }
Test-Case 'unset: 値が無ければ Ok' 'Ok' { Get-TailscaleUnattendedStatus -Want unset -Value $null -Kind '' -Recorded $false }
Test-Case 'unset: 記録だけ残っていて値が無くても Ok' 'Ok' { Get-TailscaleUnattendedStatus -Want unset -Value $null -Kind '' -Recorded $true }
Test-Case 'unset: dotfiles が書いた always が残っていれば Remove' 'Remove' { Get-TailscaleUnattendedStatus -Want unset -Value 'always' -Kind String -Recorded $true }
Test-Case 'unset: 記録の無い always は外さない (Foreign)' 'Foreign' { Get-TailscaleUnattendedStatus -Want unset -Value 'always' -Kind String -Recorded $false }
Test-Case 'unset: 記録があっても、always でなくなった値は外さない (Foreign)' 'Foreign' { Get-TailscaleUnattendedStatus -Want unset -Value 'never' -Kind String -Recorded $true }

# Get-TailscaleUnattendedExitCode: 終了コード
Test-Case '終了コード: Ok と Foreign は 0、Write・Remove・Held は 1' '0 0 1 1 1' { @('Ok', 'Foreign', 'Write', 'Remove', 'Held') | ForEach-Object { Get-TailscaleUnattendedExitCode -Status $_ } }

# Format-TailscaleUnattendedValue・Format-TailscaleForceDaemon: 表に出す字
Test-Case '値が無ければ「無い」' '無い' { Format-TailscaleUnattendedValue -Value $null -Kind '' }
Test-Case '文字列の値はそのまま' 'never' { Format-TailscaleUnattendedValue -Value 'never' -Kind String }
Test-Case '文字列でない値は種類を添える' '1 (種類 DWord)' { Format-TailscaleUnattendedValue -Value '1' -Kind DWord }
Test-Case '今の無人運転: on・off・分からない' 'on|off|分からない (tailscale debug prefs を読めない)' { "$(Format-TailscaleForceDaemon -ForceDaemon $true)|$(Format-TailscaleForceDaemon -ForceDaemon $false)|$(Format-TailscaleForceDaemon -ForceDaemon $null)" }

# Format-TailscaleUnattendedState: 状態の表の行
function Get-Rows {
    param([string]$Want = 'always', $Value = $null, [string]$Kind = '', [bool]$Recorded = $false, $ForceDaemon = $false)
    $status = Get-TailscaleUnattendedStatus -Want $Want -Value $Value -Kind $Kind -Recorded $Recorded
    @(Format-TailscaleUnattendedState -Want $Want -Value $Value -Kind $Kind -Recorded $Recorded -Status $status -ForceDaemon $ForceDaemon)
}
Test-Case '見出しは runner が探す字で始まる (runner/src/steps/ensure.rs の header)' 'True' { (Get-Rows)[0].Text.StartsWith('Tailscale の無人運転のポリシー (HKLM') }
Test-Case '表は見出しと 4 行' 5 { (Get-Rows).Count }
Test-Case 'ホストの値の行 (always にする)' '  ホストの値      : always にする' { (Get-Rows)[1].Text }
Test-Case 'ホストの値の行 (unset)' '  ホストの値      : 書かない (dotfiles が書いた always は外す)' { (Get-Rows -Want unset)[1].Text }
Test-Case '値が無くて always にするなら ⚠' '⚠ ポリシー        : 無い → always にする (UAC の確認が出る) True' { $r = (Get-Rows)[2]; "$($r.Text) $($r.Warn)" }
Test-Case 'always があれば ⚠ にしない' '  ポリシー        : always False' { $r = (Get-Rows -Value 'always' -Kind String)[2]; "$($r.Text) $($r.Warn)" }
Test-Case 'dotfiles が書いた always を外すなら ⚠' '⚠ ポリシー        : always → 外す (dotfiles が書いた値。UAC の確認が出る) True' { $r = (Get-Rows -Want unset -Value 'always' -Kind String -Recorded $true)[2]; "$($r.Text) $($r.Warn)" }
Test-Case 'dotfiles が書いていない値は、always にするとき ⚠ で書き換えない' '⚠ ポリシー        : never (dotfiles が書いた値ではないので、書き換えない) True' { $r = (Get-Rows -Value 'never' -Kind String)[2]; "$($r.Text) $($r.Warn)" }
Test-Case 'dotfiles が書いていない値は、unset でも外さない (⚠ にしない)' '  ポリシー        : always (dotfiles が書いた値ではないので、外さない) False' { $r = (Get-Rows -Want unset -Value 'always' -Kind String)[2]; "$($r.Text) $($r.Warn)" }
Test-Case '記録の行' '  dotfiles の記録 : あり (dotfiles が書いた)|  dotfiles の記録 : 無い' { "$((Get-Rows -Value 'always' -Kind String -Recorded $true)[3].Text)|$((Get-Rows)[3].Text)" }
Test-Case '今の無人運転の行は ⚠ にしない (終了コードに数えない)' '  今の無人運転    : off (tailscale debug prefs の ForceDaemon) False' { $r = (Get-Rows -Value 'always' -Kind String)[4]; "$($r.Text) $($r.Warn)" }

# 締めの行と ※ の行
Test-Case '書く締めの行は、runner が読む「→ Set-TailscaleUnattended で揃える」を含み、FE0F 付きの ⚠️ で始まる' 'True True' {
    $l = Get-TailscaleUnattendedSyncLine -Status Write
    "$($l.Contains('→ Set-TailscaleUnattended で揃える (UAC の確認が出る)')) $($l.StartsWith("$([char]0x26A0)$([char]0xFE0F) ", [System.StringComparison]::Ordinal))"
}
Test-Case '外す締めの行も「→ Set-TailscaleUnattended で揃える」を含み、手で打つなら -Unattended unset と添える' 'True True' {
    $l = Get-TailscaleUnattendedSyncLine -Status Remove
    "$($l.Contains('→ Set-TailscaleUnattended で揃える')) $($l.Contains('-Unattended unset で外す'))"
}
Test-Case 'dotfiles が書いていない値の締めの行は、値を出して ※ の手順で直すと言う' '⚠️ Tailscale の無人運転のポリシーに、dotfiles が書いていない値 (never) がある → ※ の手順で直す ⚠️' { Get-TailscaleUnattendedManualLine -Status Held -Value 'never' -Kind String }
Test-Case '管理者でない SSH の会話の締めの行は、UAC を出せないと言う' 'True True' {
    $l = Get-TailscaleUnattendedManualLine -Status Write
    "$($l.Contains('管理者でない SSH の会話では出せない')) $($l.Contains('→ ※ の手順で直す'))"
}
Test-Case 'dotfiles が書いていない値の ※ は段 3 で、消し方と流し直し方を出す' 'True True True' {
    $n = @(Format-TailscaleUnattendedNotes -Status Held -Want always -Value 'never' -Kind String)
    "$($n.Count -eq 1) $($n[0].StartsWith('※ [段 3: 人] ')) $($n[0].Contains("Remove-ItemProperty -LiteralPath '$Key' -Name UnattendedMode"))"
}
Test-Case '管理者でない SSH の会話の ※ は段 1 で、打つ形は外すときだけ -Unattended unset' 'True True True' {
    $w = @(Format-TailscaleUnattendedNotes -Status Write -Want always)[0]
    $r = @(Format-TailscaleUnattendedNotes -Status Remove -Want unset)[0]
    "$($w.StartsWith('※ [段 1: コマンド] デスクトップの端末で Set-TailscaleUnattended を打つか、')) $($r.Contains('Set-TailscaleUnattended -Unattended unset を打つか')) $($w.Contains('dotfiles apply --steps tailscale-unattended'))"
}
Test-Case '揃っていれば ※ を出さない' 0 { @(Format-TailscaleUnattendedNotes -Status Ok -Want always).Count }
Test-Case '書いた後に無人運転にならなければ段 3 の ※、なれば出さない' 'True True 0' {
    $off = @(Format-TailscaleUnattendedAfterNotes -Status Write -ForceDaemon $false)
    $unknown = @(Format-TailscaleUnattendedAfterNotes -Status Write -ForceDaemon $null)
    "$($off[0].StartsWith('※ [段 3: 人] ポリシーは書いたが')) $($unknown.Count -eq 1) $(@(Format-TailscaleUnattendedAfterNotes -Status Write -ForceDaemon $true).Count)"
}
Test-Case '外した後に無人運転が on のままなら、タスクトレイで切る段 2 の ※、off なら出さない' 'True 0' {
    $on = @(Format-TailscaleUnattendedAfterNotes -Status Remove -ForceDaemon $true)
    "$($on[0].StartsWith('※ [段 2: 画面] ポリシーは外したが')) $(@(Format-TailscaleUnattendedAfterNotes -Status Remove -ForceDaemon $false).Count)"
}

# Test-TailscaleUnattendedCanWrite: 管理者でない SSH の会話だけは書けない
Test-Case '書けるか: 管理者・デスクトップの会話は書け、管理者でない SSH の会話は書けない' 'True True True False' {
    "$(Test-TailscaleUnattendedCanWrite -Elevated $true -Ssh $true) $(Test-TailscaleUnattendedCanWrite -Elevated $true -Ssh $false) $(Test-TailscaleUnattendedCanWrite -Elevated $false -Ssh $false) $(Test-TailscaleUnattendedCanWrite -Elevated $false -Ssh $true)"
}

# ConvertTo-TailscaleUnattendedRecord: 書いた記録 (書く前の値はいつも無い)
Test-Case '書いた記録は、書く前の値 (null) と日時' '{"UnattendedMode":null,"savedAt":"2026-12-15T10:00:00+09:00"}' { ConvertTo-TailscaleUnattendedRecord -SavedAt '2026-12-15T10:00:00+09:00' }

# Get-TailscaleUnattendedWriteScript: 昇格した側の本文
$writeScript = Get-TailscaleUnattendedWriteScript -Status Write
$removeScript = Get-TailscaleUnattendedWriteScript -Status Remove
Test-Case '書く本文は PowerShell として読め、文字列の always を書く' '0 True' {
    $errors = $null
    $null = [System.Management.Automation.Language.Parser]::ParseInput($writeScript, [ref]$null, [ref]$errors)
    "$(@($errors).Count) $($writeScript.Contains("New-ItemProperty -LiteralPath '$Key' -Name 'UnattendedMode' -PropertyType String -Value 'always' -Force"))"
}
Test-Case '鍵は無いときだけ作る (New-Item -Force は、ある鍵の中の値を消す)' 'True' {
    @($writeScript -split "`n" | Where-Object { $_.Contains('New-Item ') -and -not $_.TrimStart().StartsWith('if (-not (Test-Path -LiteralPath') }).Count -eq 0
}
Test-Case '外す本文は PowerShell として読め、値だけを外す (鍵を作らない・消さない)' '0 True False False' {
    $errors = $null
    $null = [System.Management.Automation.Language.Parser]::ParseInput($removeScript, [ref]$null, [ref]$errors)
    "$(@($errors).Count) $($removeScript.Contains("Remove-ItemProperty -LiteralPath '$Key' -Name 'UnattendedMode'")) $($removeScript.Contains('New-Item')) $($removeScript.Contains('Remove-Item '))"
}
Test-Case '本文は落ちたら終了コード 1' 'True True' { "$($writeScript.Contains('exit 1')) $($removeScript.Contains('exit 1'))" }

# ConvertFrom-TailscalePrefsForceDaemon: tailscale debug prefs の JSON (1.106.4 の Windows の出力の形。false の ForceDaemon は省かれる)
$prefsOff = @'
{
	"ControlURL": "https://controlplane.tailscale.com",
	"RouteAll": false,
	"WantRunning": true,
	"LoggedOut": false,
	"ShieldsUp": false,
	"Hostname": "",
	"AutoUpdate": {
		"Check": true,
		"Apply": true
	}
}
'@
$prefsOn = $prefsOff.Replace('"WantRunning": true,', '"WantRunning": true,' + "`n`t" + '"ForceDaemon": true,')
Test-Case 'ForceDaemon が無ければ off' 'False' { ConvertFrom-TailscalePrefsForceDaemon -Text $prefsOff }
Test-Case 'ForceDaemon が true なら on' 'True' { ConvertFrom-TailscalePrefsForceDaemon -Text $prefsOn }
Test-Case 'ForceDaemon が false でも off' 'False' { ConvertFrom-TailscalePrefsForceDaemon -Text '{"ForceDaemon": false}' }
Test-Case '空なら分からない' '' { ConvertFrom-TailscalePrefsForceDaemon -Text '' }
Test-Case 'JSON でなければ分からない' '' { ConvertFrom-TailscalePrefsForceDaemon -Text 'failed to connect to local Tailscale service' }
Test-Case 'JSON の object でなければ分からない (配列・文字列)' '|' { "$(ConvertFrom-TailscalePrefsForceDaemon -Text '[1, 2]')|$(ConvertFrom-TailscalePrefsForceDaemon -Text '"text"')" }

# Get-TailscaleUnattendedExeCandidates: tailscale.exe を探す場所
Test-Case '64 ビットの Program Files (同じ値は 1 つにする)' $Exe { Get-TailscaleUnattendedExeCandidates -Roots @('C:\Program Files', 'C:\Program Files') }
Test-Case '空の値は飛ばし、末尾の \ は落とす' $Exe { Get-TailscaleUnattendedExeCandidates -Roots @($null, '', 'C:\Program Files\') }
Test-Case 'PATH で引いたものを後ろに足す (大文字小文字だけ違う重複は足さない)' "$Exe D:\Apps\Tailscale\tailscale.exe" {
    @(Get-TailscaleUnattendedExeCandidates -Roots @('C:\Program Files') -OnPath 'c:\program files\tailscale\TAILSCALE.EXE') + @(Get-TailscaleUnattendedExeCandidates -Roots @() -OnPath 'D:\Apps\Tailscale\tailscale.exe')
}

# 本体の入口: Linux の pwsh にはレジストリが無いので、読めずに終了コード 2。Windows では本物のレジストリと tailscale.exe を読むので流さない
if ($null -eq (Get-PSDrive -Name HKLM -ErrorAction SilentlyContinue)) {
    Test-Case '入口: -Check はレジストリを読めなければ終了コード 2 で、見出しを出す' '2 True True' {
        $pwsh = (Get-Process -Id $PID).Path
        $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Set-TailscaleUnattended.ps1') -Unattended unset -Check 2>&1 | ForEach-Object { "$_" })
        $text = $out -join "`n"
        # 閉じない括弧を含む字は、"…" の $(…) の中に書かない (PowerShell が $(…) の終わりを見失う)
        $code = $LASTEXITCODE
        $unreadable = $text.Contains('(レジストリ) を読めない')
        $header = $text.Contains('Tailscale の無人運転のポリシー (HKLM')
        "$code $unreadable $header"
    }
} else {
    Write-Host 'skip 入口 (Windows では本物のレジストリを読むので、Linux の pwsh で流す)'
}

# ---------------------------------------------------------------------------
# Invoke-SetTailscaleUnattended の流れ。レジストリ・書き込み・昇格・tailscale.exe を偽物に差し替えて、書く・外す値、昇格する回数、書いた記録、
# Tailscale に読み直させるか、無人運転を待つかを確かめる。ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

$StateDir = Join-Path ([IO.Path]::GetTempPath()) "tailscale-unattended-test-$PID"
$record = Join-Path $StateDir 'tailscale-unattended.previous.json'

# 偽のレジストリ (UnattendedMode の値と種類)。書き込みと昇格は、これを書き換える
function Set-FakePolicy {
    param([string]$Status)
    if ($Status -eq 'Remove') {
        $script:RegValue = $null
        $script:RegKind = $null
    } else {
        $script:RegValue = 'always'
        $script:RegKind = 'String'
    }
}
function Test-TailscaleUnattendedRegistry { $true }
function Get-TailscaleUnattendedValue { [pscustomobject]@{ Value = $script:RegValue; Kind = $script:RegKind } }
function Set-TailscaleUnattendedValue { param([string]$Status) $script:Direct += @($Status); Set-FakePolicy -Status $Status }
function Test-TailscaleUnattendedElevated { $script:IsElevated }
function Test-TailscaleUnattendedSsh { $script:IsSsh }
function Invoke-TailscaleUnattendedElevated {
    param([string]$Script)
    $script:Uac++
    $script:UacScript = $Script
    if ($script:Declined) { throw 'The operation was canceled by the user' }
    if ($Script.Contains('Remove-ItemProperty')) { Set-FakePolicy -Status Remove } else { Set-FakePolicy -Status Write }
    0
}
function Get-TailscaleExePath { $script:ExePath }
function Start-Sleep { param([int]$Seconds) $script:Slept += $Seconds }
# 偽の tailscale.exe。syspolicy reload で tailscaled がポリシーを当てる (always なら ForceDaemon が on。値が無ければ今の値のまま)
function Invoke-TailscaleCli {
    param([string]$Exe, [string[]]$Arguments, [switch]$StdoutOnly)
    $verb = $Arguments -join ' '
    $script:Cli.Add($verb)
    if ($verb -eq 'syspolicy reload') {
        if ($script:ReloadCode -ne 0) { return [pscustomobject]@{ ExitCode = $script:ReloadCode; Lines = @('failed to connect to local Tailscale service') } }
        if ($script:Applies -and ("$($script:RegValue)" -eq 'always')) { $script:ForceDaemonNow = $true }
        return [pscustomobject]@{ ExitCode = 0; Lines = @('Name            Origin            Value   Error', 'UnattendedMode  Platform Policy   always') }
    }
    if ($verb -eq 'debug prefs') {
        if ($script:DaemonDown) { return [pscustomobject]@{ ExitCode = 1; Lines = @() } }
        $json = if ($script:ForceDaemonNow) { $prefsOn } else { $prefsOff }
        return [pscustomobject]@{ ExitCode = 0; Lines = @($json -split "`n") }
    }
    [pscustomobject]@{ ExitCode = 1; Lines = @() }
}

# 1 回ぶんの流れを走らせ、昇格した回数と本文・直に書いたもの・tailscale.exe に打ったもの・画面の行・終了コード・書いた後の値と記録を返す。
# -Value・-Kind は書く前の値、-Recorded は書いた記録があるか、-Elevated は管理者の権限で動いている会話、-Ssh は SSH の会話、-NoExe は
# tailscale.exe が無い、-ReloadCode は syspolicy reload の終了コード、-NotApplied は reload しても tailscaled が当てない (1.106 より前)、
# -DaemonDown は Tailscale が動いていない、-ForceDaemon は書く前から無人運転が on
function Invoke-Flow {
    param(
        [string]$Want = 'always', $Value = $null, [string]$Kind = 'String', [switch]$Recorded, [switch]$Check, [switch]$Declined,
        [switch]$Elevated, [switch]$Ssh, [switch]$NoExe, [int]$ReloadCode = 0, [switch]$NotApplied, [switch]$DaemonDown, [switch]$ForceDaemon
    )
    $script:RegValue = $Value
    $script:RegKind = if ($null -eq $Value) { $null } else { $Kind }
    $script:Uac = 0
    $script:UacScript = ''
    $script:Direct = @()
    $script:Declined = [bool]$Declined
    $script:IsElevated = [bool]$Elevated
    $script:IsSsh = [bool]$Ssh
    $script:ExePath = if ($NoExe) { $null } else { $Exe }
    $script:ReloadCode = $ReloadCode
    $script:Applies = -not $NotApplied
    $script:DaemonDown = [bool]$DaemonDown
    $script:ForceDaemonNow = [bool]$ForceDaemon
    $script:Slept = 0
    $script:Cli = [System.Collections.Generic.List[string]]::new()
    Remove-Item -LiteralPath $record -Force -ErrorAction SilentlyContinue
    if ($Recorded) {
        New-Item -ItemType Directory -Force -Path $StateDir | Out-Null
        Set-Content -LiteralPath $record -Value '{"UnattendedMode":null,"savedAt":"before"}' -Encoding utf8
    }
    $out = @(Invoke-SetTailscaleUnattended -Unattended $Want -Check:$Check -StateDir $StateDir 6>&1)
    [pscustomobject]@{
        Code     = @($out | Where-Object { $_ -is [int] })[-1]
        Text     = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Uac      = $script:Uac
        Script   = $script:UacScript
        Direct   = ($script:Direct -join ' ')
        Cli      = ($script:Cli -join ',')
        Policy   = "$($script:RegValue)"
        Recorded = (Test-Path -LiteralPath $record -PathType Leaf)
        Slept    = $script:Slept
    }
}
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }

try {
    # -Check は何も変えない
    Test-Case '-Check: 値が無ければ 1 で、書かず・昇格せず・読み直させず、Set-TailscaleUnattended で揃えると出す' '1 0 debug prefs  False True' {
        $r = Invoke-Flow -Check
        "$($r.Code) $($r.Uac) $($r.Cli) $($r.Policy) $($r.Recorded) $((Get-LastLine $r.Text).Contains('→ Set-TailscaleUnattended で揃える'))"
    }
    Test-Case '-Check: always があれば 0' '0 揃っている' { $r = Invoke-Flow -Value 'always' -Check; "$($r.Code) $(Get-LastLine $r.Text)" }
    Test-Case '-Check: unset で値が無ければ 0' '0 揃っている' { $r = Invoke-Flow -Want unset -Check; "$($r.Code) $(Get-LastLine $r.Text)" }
    Test-Case '-Check: unset で dotfiles が書いた always があれば 1 で、外すと出す (外さない)' '1 0 always True True' {
        $r = Invoke-Flow -Want unset -Value 'always' -Recorded -Check
        "$($r.Code) $($r.Uac) $($r.Policy) $($r.Recorded) $((Get-LastLine $r.Text).Contains('-Unattended unset で外す'))"
    }
    Test-Case '-Check: unset で記録の無い always は 0 (外さない)' '0 True' {
        $r = Invoke-Flow -Want unset -Value 'always' -Check
        "$($r.Code) $($r.Text.Contains('(dotfiles が書いた値ではないので、外さない)'))"
    }
    Test-Case '-Check: 記録だけが残っていても、-Check は記録を消さない' '0 True' { $r = Invoke-Flow -Want unset -Recorded -Check; "$($r.Code) $($r.Recorded)" }
    Test-Case '-Check: 今の無人運転を表に出す (Tailscale が動いていなければ分からない)' 'True True' {
        $on = Invoke-Flow -Value 'always' -ForceDaemon -Check
        $down = Invoke-Flow -Value 'always' -DaemonDown -Check
        "$($on.Text.Contains('今の無人運転    : on')) $($down.Text.Contains('今の無人運転    : 分からない'))"
    }

    # 書く
    Test-Case '書く: 管理者でない会話は UAC で 1 回昇格して書き、記録を残し、読み直させて、無人運転になるのを見て揃えた' '0 1  always True debug prefs,syspolicy reload,debug prefs 0 揃えた' {
        $r = Invoke-Flow
        "$($r.Code) $($r.Uac) $($r.Direct) $($r.Policy) $($r.Recorded) $($r.Cli) $($r.Slept) $(Get-LastLine $r.Text)"
    }
    Test-Case '書く: 昇格した本文は always を書くもの' 'True False' { $r = Invoke-Flow; "$($r.Script.Contains("-Value 'always'")) $($r.Script.Contains('Remove-ItemProperty'))" }
    Test-Case '書く: 記録は書く前の値 (無い) と日時' 'True' { $null = Invoke-Flow; (Get-Content -LiteralPath $record -Raw).StartsWith('{"UnattendedMode":null,"savedAt":"') }
    Test-Case '書く: 書いた後の表で、無人運転が on と出す' 'True' { (Invoke-Flow).Text.Contains('今の無人運転    : on') }
    Test-Case '書く: 管理者の権限で動いていれば、昇格せずに直に書く' '0 0 Write always True' {
        $r = Invoke-Flow -Elevated
        "$($r.Code) $($r.Uac) $($r.Direct) $($r.Policy) $($r.Recorded)"
    }
    Test-Case '書く: 管理者の SSH の会話も直に書く' '0 0 Write' { $r = Invoke-Flow -Elevated -Ssh; "$($r.Code) $($r.Uac) $($r.Direct)" }
    Test-Case '書く: 管理者でない SSH の会話では、書かず・昇格せずに 1 で、デスクトップの端末で打つよう ※ を出す' '1 0  False True True' {
        $r = Invoke-Flow -Ssh
        "$($r.Code) $($r.Uac) $($r.Policy) $($r.Recorded) $($r.Text.Contains('管理者でない SSH の会話では出せない → ※ の手順で直す')) $((Get-LastLine $r.Text).StartsWith('※ [段 1: コマンド] デスクトップの端末で Set-TailscaleUnattended を打つか、'))"
    }
    Test-Case '書く: UAC で断ったら、記録を残さず・読み直させずに 1' '1 1  False debug prefs,debug prefs True' {
        $r = Invoke-Flow -Declined
        "$($r.Code) $($r.Uac) $($r.Policy) $($r.Recorded) $($r.Cli) $((Get-LastLine $r.Text).StartsWith('揃わなかった。UAC の確認で「はい」を押したかを確かめて、Set-TailscaleUnattended を打ち直す'))"
    }
    Test-Case '書く: dotfiles が書いていない値 (never) は、揃える流れでも書き換えず・昇格せずに 1 で、段 3 の ※ を出す' '1 0 never False True' {
        $r = Invoke-Flow -Value 'never'
        "$($r.Code) $($r.Uac) $($r.Policy) $($r.Recorded) $((Get-LastLine $r.Text).StartsWith('※ [段 3: 人] '))"
    }
    Test-Case '書く: tailscaled が当てなければ 10 秒まで待ち、揃えたうえで段 3 の ※ を出す (1.106 より前の Tailscale・ログインしていない)' '0 10 True 揃えた' {
        $r = Invoke-Flow -NotApplied
        "$($r.Code) $($r.Slept) $($r.Text.Contains('※ [段 3: 人] ポリシーは書いたが、Tailscale はまだ無人運転になっていない')) $(Get-LastLine $r.Text)"
    }
    Test-Case '書く: reload が落ちたら待たずに揃え、段 3 の ※ を出す' '0 0 True True' {
        $r = Invoke-Flow -ReloadCode 1
        # 閉じない括弧を含む字は、"…" の $(…) の中に書かない (PowerShell が $(…) の終わりを見失う)
        $failed = $r.Text.Contains('tailscale syspolicy reload が落ちた (終了コード 1')
        "$($r.Code) $($r.Slept) $failed $($r.Text.Contains('※ [段 3: 人] ポリシーは書いたが'))"
    }
    Test-Case '書く: tailscale.exe が無くても書いて揃え (読み直させない)、記録を残す' '0 always True  True' {
        $r = Invoke-Flow -NoExe
        "$($r.Code) $($r.Policy) $($r.Recorded) $($r.Cli) $($r.Text.Contains('tailscale.exe が見つからないので、読み直させない'))"
    }

    # 外す
    Test-Case '外す: dotfiles が書いた always を UAC で外し、記録を消して読み直させる' '0 1  False debug prefs,syspolicy reload,debug prefs 0 揃えた' {
        $r = Invoke-Flow -Want unset -Value 'always' -Recorded
        "$($r.Code) $($r.Uac) $($r.Policy) $($r.Recorded) $($r.Cli) $($r.Slept) $(Get-LastLine $r.Text)"
    }
    Test-Case '外す: 昇格した本文は値を外すもの' 'True False' { $r = Invoke-Flow -Want unset -Value 'always' -Recorded; "$($r.Script.Contains('Remove-ItemProperty')) $($r.Script.Contains('New-ItemProperty'))" }
    Test-Case '外す: 管理者の権限で動いていれば直に外す' '0 0 Remove' { $r = Invoke-Flow -Want unset -Value 'always' -Recorded -Elevated; "$($r.Code) $($r.Uac) $($r.Direct)" }
    Test-Case '外す: 無人運転が on のまま残れば、タスクトレイで切る段 2 の ※ を出す' '0 True' {
        $r = Invoke-Flow -Want unset -Value 'always' -Recorded -ForceDaemon
        "$($r.Code) $($r.Text.Contains('※ [段 2: 画面] ポリシーは外したが、無人運転そのもの (ForceDaemon) は on のまま残る'))"
    }
    Test-Case '外す: 記録の無い always は外さず、昇格もしない' '0 0 always' { $r = Invoke-Flow -Want unset -Value 'always'; "$($r.Code) $($r.Uac) $($r.Policy)" }
    Test-Case '外す: 記録だけが残っていれば (値はもう無い)、揃える流れで記録を消す' '0 0 False True' {
        $r = Invoke-Flow -Want unset -Recorded
        "$($r.Code) $($r.Uac) $($r.Recorded) $($r.Text.Contains('書いた記録を消した'))"
    }
    Test-Case '外す: UAC で断ったら、記録を残して 1 (次の apply で外し直す)' '1 always True' {
        $r = Invoke-Flow -Want unset -Value 'always' -Recorded -Declined
        "$($r.Code) $($r.Policy) $($r.Recorded)"
    }
} finally {
    Remove-Item -LiteralPath $StateDir -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
