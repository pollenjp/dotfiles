<#
.SYNOPSIS
Windows の Tailscale を無人運転 (Run unattended) にするシステムポリシー (HKLM\SOFTWARE\Policies\Tailscale の UnattendedMode = always) を書く・外す。

.DESCRIPTION
dotfiles の win/tailscale/Set-TailscaleUnattended.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の
Set-TailscaleUnattended から呼ぶ (win/README.md の「Tailscale の無人運転」)。runner の手順 tailscale-unattended が、ホストの値の
[tailscale] unattended (true なら -Unattended always、書かなければ・false なら -Unattended unset) を渡して流す (道具の switch windowsTailscale)。

無人運転は、tailscaled の prefs の ForceDaemon。on なら、Windows を起こしてからログオンする前も、ログオフした後も、on にしたユーザーの端末として
tailnet につながったままになる (off なら、ログオンしたユーザーのタスクトレイの Tailscale がつなぐまでつながらない)。ポリシー UnattendedMode は
tailscaled 自身が ForceDaemon に当てる (always で on に決まり、タスクトレイのメニューから「Run unattended」が消える。never で off に決まる。
user-decides と値が無いときは、今の ForceDaemon を変えない)。ForceDaemon が on になると、Windows の Tailscale はそのときのプロファイルを覚え、
次に Windows を起こしたときからログオンの前につなぐ。

  - 書くのは HKLM\SOFTWARE\Policies\Tailscale の UnattendedMode (文字列 REG_SZ) だけ。管理者の権限で動いていれば (昇格した端末・管理者の
    SSH の会話) 直に書き、ほかは System32 の Windows PowerShell を UAC で昇格させて書く (確認が 1 回出る)。管理者でない SSH の会話では
    UAC を出せないので、揃えずに ※ の手順で知らせる
  - 書くのは値が無いときだけ。ほかの値 (never・user-decides など。組織の管理 (グループ ポリシー・MDM) か手で書いたもの) があれば、書き換えずに
    ※ の手順で知らせる
  - 書いたら、書いた記録 (書く前の値。書くのは値が無いときだけなので、いつも null) を %LOCALAPPDATA%\dotfiles\state\tailscale-unattended.previous.json
    に残す。-Unattended unset では、記録があって値が always のままのときだけ値を外し、記録も消す (dotfiles が書いた値だけを外す。記録の無い値は
    外さない。記録はユーザーごとなので、同じ PC のほかのユーザーが書いた値も外さない)
  - 書いた・外した後は tailscale syspolicy reload で Tailscale に読み直させる (Windows の Tailscale は、手で書いたレジストリの値を、グループ
    ポリシーの更新を知らされるまで読まない。1.106 以降は reload が tailscaled にも届く)。Tailscale のサービスは再起動しない (Tailscale 越しの
    接続は切れない)
  - 今の無人運転 (tailscale debug prefs の ForceDaemon) は表に出すだけで、終了コードには数えない (tailnet にログインしていない・Tailscale が
    動いていないなど、ポリシーを書いても on にならないことがある)
  - ポリシーを外しても、ForceDaemon は on のまま残る (値が無いときは今の値を変えない)。無人運転を切るのは、外した後にタスクトレイの
    「Run unattended」で人がする (ポリシーを外すと、また選べる)

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Unattended
always (ポリシーを always にする。既定) か unset (dotfiles が書いた always を外す。dotfiles が書いていない値には触らない)。runner は、ホストの値の
[tailscale] unattended から渡す。

.PARAMETER Check
今の値を出すだけで、何も変えない。揃っていれば終了コード 0、差があれば 1 (dotfiles が書いていない値があって書き換えないときも 1)、レジストリを読めなければ 2。

.PARAMETER StateDir
書いた記録を残すディレクトリ。既定は %LOCALAPPDATA%\dotfiles\state。
#>
[CmdletBinding()]
param(
    [ValidateSet('always', 'unset')][string]$Unattended = 'always',
    [switch]$Check,
    [string]$StateDir = ''
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Set-TailscaleUnattended.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# ポリシーの鍵と値の名前と、書く値。Tailscale の Windows のシステムポリシーは HKLM\SOFTWARE\Policies\Tailscale の値で、UnattendedMode は
# 文字列 (always・never・user-decides) の PC 全体の設定 (Tailscale の公式の文書の「Windows MDM」・「MDM keys」)
function Get-TailscalePolicyKey { 'HKLM:\SOFTWARE\Policies\Tailscale' }
function Get-TailscaleUnattendedName { 'UnattendedMode' }
function Get-TailscaleUnattendedWant { 'always' }

# 書いた記録のファイルの名前 (StateDir の下)
function Get-TailscaleUnattendedRecordName { 'tailscale-unattended.previous.json' }

# 手で打つ形 (締めの行と ※ の行に出す。runner/src/steps/ensure.rs の command は -Unattended の無い形)
function Get-TailscaleUnattendedCommand {
    param([string]$Want)
    if ($Want -eq 'unset') { return 'Set-TailscaleUnattended -Unattended unset' }
    'Set-TailscaleUnattended'
}

# 状態の表の見出し (runner が見出しとして探す字)
function Get-TailscaleUnattendedHeader {
    'Tailscale の無人運転のポリシー (HKLM\SOFTWARE\Policies\Tailscale の UnattendedMode。書く・外すときは UAC の確認が出る)'
}

# 値が dotfiles の書く always か。文字列の値 (REG_SZ・REG_EXPAND_SZ。Tailscale は文字列として読む) で、大文字小文字は見ない
function Test-TailscaleUnattendedAlways {
    param($Value, [string]$Kind)
    ($null -ne $Value) -and (@('String', 'ExpandString') -contains $Kind) -and ("$Value" -ieq (Get-TailscaleUnattendedWant))
}

# 状態。$Want は always (ポリシーを always にする) か unset (dotfiles が書いた always を外す)、$Value は今の値の字 ($null は値が無い)、$Kind は値の
# 種類 (String など)、$Recorded は dotfiles が書いた記録があるか
#   Ok       揃っている (always がある / unset で、値が無い)
#   Foreign  unset で、dotfiles が書いていない値がある (外さない。揃っている扱い)
#   Write    always にするのに値が無い (書く)
#   Remove   unset で、dotfiles が書いた always が残っている (外す)
#   Held     always にするのに、dotfiles が書いていない別の値がある (組織の管理か手で書いた値。書き換えずに知らせる)
function Get-TailscaleUnattendedStatus {
    param([string]$Want, $Value, [string]$Kind, [bool]$Recorded)
    $always = Test-TailscaleUnattendedAlways -Value $Value -Kind $Kind
    if ($Want -eq 'always') {
        if ($always) { return 'Ok' }
        if ($null -eq $Value) { return 'Write' }
        return 'Held'
    }
    if ($null -eq $Value) { return 'Ok' }
    if ($always -and $Recorded) { return 'Remove' }
    'Foreign'
}

# 終了コード。揃っていれば (dotfiles が書いていない値を外さないときも) 0、ほかは 1
function Get-TailscaleUnattendedExitCode {
    param([string]$Status)
    if (@('Ok', 'Foreign') -contains $Status) { return 0 }
    1
}

# 値を表に出す字 (無ければ「無い」。文字列でない値は種類を添える)
function Format-TailscaleUnattendedValue {
    param($Value, [string]$Kind)
    if ($null -eq $Value) { return '無い' }
    if (@('String', 'ExpandString') -contains $Kind) { return "$Value" }
    "$Value (種類 $Kind)"
}

# 今の無人運転 (tailscale debug prefs の ForceDaemon) を表に出す字。$ForceDaemon は $true・$false・$null (読めない)
function Format-TailscaleForceDaemon {
    param($ForceDaemon)
    if ($null -eq $ForceDaemon) { return '分からない (tailscale debug prefs を読めない)' }
    if ($ForceDaemon) { return 'on' }
    'off'
}

# 状態の表の行 (Text と、直すことがあるかの Warn)。ラベルは表示の幅 (全角を 2 として 16) で揃える
function Format-TailscaleUnattendedState {
    param([string]$Want, $Value, [string]$Kind, [bool]$Recorded, [string]$Status, $ForceDaemon)
    [pscustomobject]@{ Text = (Get-TailscaleUnattendedHeader); Warn = $false }
    $wantText = if ($Want -eq 'always') { 'always にする' } else { '書かない (dotfiles が書いた always は外す)' }
    [pscustomobject]@{ Text = "  ホストの値      : $wantText"; Warn = $false }
    $have = Format-TailscaleUnattendedValue -Value $Value -Kind $Kind
    switch ($Status) {
        'Write' { [pscustomobject]@{ Text = "⚠ ポリシー        : $have → always にする (UAC の確認が出る)"; Warn = $true } }
        'Remove' { [pscustomobject]@{ Text = "⚠ ポリシー        : $have → 外す (dotfiles が書いた値。UAC の確認が出る)"; Warn = $true } }
        'Held' { [pscustomobject]@{ Text = "⚠ ポリシー        : $have (dotfiles が書いた値ではないので、書き換えない)"; Warn = $true } }
        'Foreign' { [pscustomobject]@{ Text = "  ポリシー        : $have (dotfiles が書いた値ではないので、外さない)"; Warn = $false } }
        default { [pscustomobject]@{ Text = "  ポリシー        : $have"; Warn = $false } }
    }
    $recordText = if ($Recorded) { 'あり (dotfiles が書いた)' } else { '無い' }
    [pscustomobject]@{ Text = "  dotfiles の記録 : $recordText"; Warn = $false }
    [pscustomobject]@{ Text = "  今の無人運転    : $(Format-TailscaleForceDaemon -ForceDaemon $ForceDaemon) (tailscale debug prefs の ForceDaemon)"; Warn = $false }
}

# 揃える差があるときの締めの行 (runner は「→ Set-TailscaleUnattended で揃える」の字を読む。runner/src/steps/ensure.rs の command と同じ字)
function Get-TailscaleUnattendedSyncLine {
    param([string]$Status)
    if ($Status -eq 'Remove') {
        return '⚠️ dotfiles が書いた Tailscale の無人運転のポリシーが残っている (ホストの値は書かない) → Set-TailscaleUnattended で揃える (-Unattended unset で外す。UAC の確認が出る) ⚠️'
    }
    '⚠️ Tailscale の無人運転のポリシーが無い → Set-TailscaleUnattended で揃える (UAC の確認が出る) ⚠️'
}

# 揃えられないときの締めの行 (runner は「→ ※ の手順で直す」の前を、揃えないわけとして行に出す)。Held は dotfiles が書いていない値、ほかは
# 管理者でない SSH の会話 (UAC を出せない)
function Get-TailscaleUnattendedManualLine {
    param([string]$Status, $Value, [string]$Kind)
    if ($Status -eq 'Held') {
        return "⚠️ Tailscale の無人運転のポリシーに、dotfiles が書いていない値 ($(Format-TailscaleUnattendedValue -Value $Value -Kind $Kind)) がある → ※ の手順で直す ⚠️"
    }
    '⚠️ Tailscale の無人運転のポリシーを揃えるには UAC の確認が要るが、管理者でない SSH の会話では出せない → ※ の手順で直す ⚠️'
}

# 揃えられないときの ※ の行 (人がする直し方。頭に段の印)
function Format-TailscaleUnattendedNotes {
    param([string]$Status, [string]$Want, $Value, [string]$Kind)
    $key = Get-TailscalePolicyKey
    $name = Get-TailscaleUnattendedName
    if ($Status -eq 'Held') {
        "※ [段 3: 人] $key の $name が $(Format-TailscaleUnattendedValue -Value $Value -Kind $Kind) になっている (組織の管理 (グループ ポリシー・MDM) か、手で書いた値。dotfiles は書き換えない)。組織の管理なら管理者に聞く。手で書いた値なら、管理者の PowerShell で Remove-ItemProperty -LiteralPath '$key' -Name $name を打ってから、dotfiles apply --steps tailscale-unattended を流す"
        return
    }
    if (@('Write', 'Remove') -contains $Status) {
        "※ [段 1: コマンド] デスクトップの端末で $(Get-TailscaleUnattendedCommand -Want $Want) を打つか、dotfiles apply --steps tailscale-unattended を流す (UAC の確認で「はい」を押す)"
    }
}

# 揃えた後の ※ の行 (Tailscale の無人運転が、ホストの値とまだ違うとき)。$ForceDaemon は揃えた後に読んだもの
#   always にしたのに off・分からない: ログインしていない・Tailscale が動いていない・1.106 より前の Tailscale (reload を tailscaled に届けない)
#   外したのに on: 外しても ForceDaemon は残るので、切るならタスクトレイで外す
function Format-TailscaleUnattendedAfterNotes {
    param([string]$Status, $ForceDaemon)
    if (($Status -eq 'Write') -and ($ForceDaemon -ne $true)) {
        '※ [段 3: 人] ポリシーは書いたが、Tailscale はまだ無人運転になっていない (tailnet にログインしていない・Tailscale が動いていない・1.106 より前の Tailscale は tailscale syspolicy reload を tailscaled に届けない)。ログインしてあれば、次にサインインし直すか Windows を再起動した後に on になる。確かめは tailscale debug prefs の ForceDaemon'
        return
    }
    if (($Status -eq 'Remove') -and ($ForceDaemon -eq $true)) {
        '※ [段 2: 画面] ポリシーは外したが、無人運転そのもの (ForceDaemon) は on のまま残る。切るなら、タスクトレイの Tailscale のメニューで「Run unattended」を外す (ポリシーを外したので、また選べる)'
    }
}

# 管理者でない SSH の会話では UAC を出せない (Win32-OpenSSH の会話はデスクトップの無いセッション 0 で動く)。管理者の権限で動いていれば直に書く
function Test-TailscaleUnattendedCanWrite {
    param([bool]$Elevated, [bool]$Ssh)
    $Elevated -or -not $Ssh
}

# 書いた記録の JSON (書く前の値。書くのは値が無いときだけなので、いつも null)
function ConvertTo-TailscaleUnattendedRecord {
    param([string]$SavedAt)
    [ordered]@{ (Get-TailscaleUnattendedName) = $null; savedAt = $SavedAt } | ConvertTo-Json -Compress
}

# 昇格した Windows PowerShell に打たせる本文 (Write は always を書き、Remove は値を外す。落ちたら終了コード 1)。鍵が無ければ作るが、ある鍵は
# 作り直さない (New-Item -Force は、ある鍵を作り直して中の値を消す)
function Get-TailscaleUnattendedWriteScript {
    param([string]$Status)
    $key = Get-TailscalePolicyKey
    $name = Get-TailscaleUnattendedName
    $body = if ($Status -eq 'Remove') {
        "    Remove-ItemProperty -LiteralPath '$key' -Name '$name'"
    } else {
        @(
            "    if (-not (Test-Path -LiteralPath '$key')) { `$null = New-Item -Path '$key' -Force }"
            "    `$null = New-ItemProperty -LiteralPath '$key' -Name '$name' -PropertyType String -Value '$(Get-TailscaleUnattendedWant)' -Force"
        ) -join "`n"
    }
    @"
`$ErrorActionPreference = 'Stop'
try {
$body
    exit 0
} catch {
    exit 1
}
"@
}

# tailscale debug prefs の出力 (prefs の JSON) から ForceDaemon を読む。true なら $true、無い・false なら $false (Tailscale は false を JSON から
# 省く)、JSON の object として読めなければ $null
function ConvertFrom-TailscalePrefsForceDaemon {
    param([string]$Text)
    if (-not "$Text".Trim()) { return $null }
    try {
        $prefs = ConvertFrom-Json -InputObject $Text -ErrorAction Stop
    } catch {
        return $null
    }
    # [pscustomobject] は型の名前としては PSObject (どの値にも当たる) なので、JSON の object の型で見る
    if ($prefs -isnot [System.Management.Automation.PSCustomObject]) { return $null }
    $p = $prefs.PSObject.Properties['ForceDaemon']
    if ($null -eq $p) { return $false }
    $p.Value -eq $true
}

# tailscale.exe を探す場所: Program Files の候補ごとに Tailscale\tailscale.exe と、PATH で引いたもの。空の値と、大文字小文字だけが違う重複は除く
# (64 ビットの PowerShell では ProgramW6432 と ProgramFiles が同じ)。区切りは \ で組む (Linux の pwsh で流すテストでも同じ文字列になるよう、
# Join-Path は使わない)
function Get-TailscaleUnattendedExeCandidates {
    param([string[]]$Roots, [string]$OnPath)
    $seen = @{}
    $paths = @(foreach ($root in $Roots) {
            if (-not $root) { continue }
            "$($root.TrimEnd('\'))\Tailscale\tailscale.exe"
        })
    if ($OnPath) { $paths += $OnPath }
    foreach ($p in $paths) {
        $k = $p.ToLowerInvariant()
        if ($seen.ContainsKey($k)) { continue }
        $seen[$k] = $true
        $p
    }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# レジストリを読めるか (Windows の PowerShell にだけ HKLM: がある)
function Test-TailscaleUnattendedRegistry {
    $null -ne (Get-PSDrive -Name HKLM -ErrorAction SilentlyContinue)
}

# 今の値 (Value は値の字か $null、Kind は値の種類の名前か $null)。鍵か値が無ければ両方 $null
function Get-TailscaleUnattendedValue {
    $name = Get-TailscaleUnattendedName
    $item = Get-Item -LiteralPath (Get-TailscalePolicyKey) -ErrorAction SilentlyContinue
    if ($null -eq $item) { return [pscustomobject]@{ Value = $null; Kind = $null } }
    $raw = $item.GetValue($name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    if ($null -eq $raw) { return [pscustomobject]@{ Value = $null; Kind = $null } }
    $text = if ($raw -is [array]) { @($raw | ForEach-Object { "$_" }) -join ' ' } else { "$raw" }
    [pscustomobject]@{ Value = $text; Kind = "$($item.GetValueKind($name))" }
}

# 今の値と、dotfiles が書いた記録があるか
function Get-TailscaleUnattendedState {
    param([string]$Record)
    $v = Get-TailscaleUnattendedValue
    [pscustomobject]@{ Value = $v.Value; Kind = $v.Kind; Recorded = (Test-Path -LiteralPath $Record -PathType Leaf) }
}

# 管理者の権限で動いているときに直に書く (Write は always を書き、Remove は値を外す)。鍵が無ければ作る。ある鍵は作り直さない
function Set-TailscaleUnattendedValue {
    param([string]$Status)
    $key = Get-TailscalePolicyKey
    $name = Get-TailscaleUnattendedName
    if ($Status -eq 'Remove') {
        Remove-ItemProperty -LiteralPath $key -Name $name -ErrorAction Stop
        return
    }
    if (-not (Test-Path -LiteralPath $key)) { $null = New-Item -Path $key -Force -ErrorAction Stop }
    $null = New-ItemProperty -LiteralPath $key -Name $name -PropertyType String -Value (Get-TailscaleUnattendedWant) -Force -ErrorAction Stop
}

# このプロセスが管理者の権限で動いているか (昇格した端末・管理者の SSH の会話)。分からなければ $false
function Test-TailscaleUnattendedElevated {
    try {
        $id = [Security.Principal.WindowsIdentity]::GetCurrent()
        ([Security.Principal.WindowsPrincipal]::new($id)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    } catch {
        $false
    }
}

# SSH の会話の中か (sshd が SSH_CONNECTION・SSH_CLIENT を渡す。runner の in_ssh と同じ見方)
function Test-TailscaleUnattendedSsh {
    [bool]("$env:SSH_CONNECTION" -or "$env:SSH_CLIENT")
}

# PowerShell の本文を -EncodedCommand に渡す形 (UTF-16LE の base64) にする
function ConvertTo-TailscaleUnattendedEncodedCommand {
    param([string]$Script)
    [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Script))
}

# 本文を、UAC で昇格した System32 の Windows PowerShell で流して終わるのを待つ。終了コードを返す (UAC で断った・出せなければ例外)
function Invoke-TailscaleUnattendedElevated {
    param([string]$Script)
    $shell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
    $arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-EncodedCommand', (ConvertTo-TailscaleUnattendedEncodedCommand -Script $Script))
    $p = Start-Process -FilePath $shell -ArgumentList $arguments -Verb RunAs -Wait -PassThru -ErrorAction Stop
    $p.ExitCode
}

# tailscale.exe (Program Files と PATH。最初に見つかったもの)。無ければ $null
function Get-TailscaleExePath {
    $onPath = $null
    $cmd = Get-Command tailscale.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cmd) { $onPath = $cmd.Path }
    foreach ($exe in @(Get-TailscaleUnattendedExeCandidates -Roots @($env:ProgramW6432, $env:ProgramFiles) -OnPath $onPath)) {
        if (Test-Path -LiteralPath $exe -PathType Leaf) { return $exe }
    }
    $null
}

# tailscale.exe を打ち、終了コードと出力の行を返す。-StdoutOnly なら stderr の行 (版の食い違いの警告など) を捨てる (JSON を読むとき)
function Invoke-TailscaleCli {
    param([string]$Exe, [string[]]$Arguments, [switch]$StdoutOnly)
    # 5.1 では Stop のままだと、外部コマンドの stderr の 1 行目で止まる
    $ErrorActionPreference = 'Continue'
    try {
        if ($StdoutOnly) {
            $lines = @(& $Exe @Arguments 2>$null | ForEach-Object { "$_" })
        } else {
            $lines = @(& $Exe @Arguments 2>&1 | ForEach-Object { "$_" })
        }
        [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $lines }
    } catch {
        [pscustomobject]@{ ExitCode = -1; Lines = @("$($_.Exception.Message)") }
    }
}

# 今の無人運転 (tailscale debug prefs の ForceDaemon)。$true・$false、読めなければ (tailscale.exe が無い・Tailscale が動いていない) $null
function Get-TailscaleForceDaemon {
    param([string]$Exe)
    if (-not $Exe) { return $null }
    $r = Invoke-TailscaleCli -Exe $Exe -Arguments @('debug', 'prefs') -StdoutOnly
    if ($r.ExitCode -ne 0) { return $null }
    ConvertFrom-TailscalePrefsForceDaemon -Text ($r.Lines -join "`n")
}

# 書いた後、Tailscale が ForceDaemon を on にするのを待つ (tailscaled はポリシーの変更を裏で当てる)。$Seconds 秒まで 1 秒ごとに読む
function Wait-TailscaleForceDaemon {
    param([string]$Exe, [int]$Seconds = 10)
    $fd = Get-TailscaleForceDaemon -Exe $Exe
    for ($i = 0; ($i -lt $Seconds) -and ($fd -ne $true); $i++) {
        Start-Sleep -Seconds 1
        $fd = Get-TailscaleForceDaemon -Exe $Exe
    }
    $fd
}

# Tailscale にポリシーを読み直させる (tailscale syspolicy reload。読む権限だけで通る)。読み直させたら $true
function Invoke-TailscaleUnattendedReload {
    param([string]$Exe)
    if (-not $Exe) {
        Write-Host '  tailscale.exe が見つからないので、読み直させない (Tailscale は、入れて起きたときにポリシーを読む)'
        return $false
    }
    $r = Invoke-TailscaleCli -Exe $Exe -Arguments @('syspolicy', 'reload')
    if ($r.ExitCode -eq 0) {
        Write-Host '  tailscale syspolicy reload で Tailscale にポリシーを読み直させた (Tailscale のサービスは再起動しない。接続は切れない):'
        $r.Lines | Where-Object { "$_".Trim() } | Select-Object -First 20 | ForEach-Object { Write-Host "    $_" }
        return $true
    }
    Write-Host "  tailscale syspolicy reload が落ちた (終了コード $($r.ExitCode)。Tailscale が動いていない?)。Tailscale は次に起きたときにポリシーを読む"
    $r.Lines | Select-Object -Last 3 | ForEach-Object { Write-Host "    $_" }
    $false
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-TailscaleUnattendedState {
    param([string]$Want, $State, [string]$Status, $ForceDaemon)
    foreach ($row in (Format-TailscaleUnattendedState -Want $Want -Value $State.Value -Kind $State.Kind -Recorded $State.Recorded -Status $Status -ForceDaemon $ForceDaemon)) {
        if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
    }
}

function Invoke-SetTailscaleUnattended {
    param([string]$Unattended, [switch]$Check, [string]$StateDir)
    if (-not $StateDir) { $StateDir = "$env:LOCALAPPDATA\dotfiles\state" }
    $record = Join-Path $StateDir (Get-TailscaleUnattendedRecordName)
    if (-not (Test-TailscaleUnattendedRegistry)) {
        Write-Host (Get-TailscaleUnattendedHeader)
        Write-Host '⚠️ Tailscale のポリシー (レジストリ) を読めない → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        Write-Host '※ [段 1: コマンド] Windows の PowerShell で Set-TailscaleUnattended -Check を打って、答えるかを確かめる'
        return 2
    }
    $exe = Get-TailscaleExePath
    $state = Get-TailscaleUnattendedState -Record $record
    $status = Get-TailscaleUnattendedStatus -Want $Unattended -Value $state.Value -Kind $state.Kind -Recorded $state.Recorded
    Write-TailscaleUnattendedState -Want $Unattended -State $state -Status $status -ForceDaemon (Get-TailscaleForceDaemon -Exe $exe)
    if ((Get-TailscaleUnattendedExitCode -Status $status) -eq 0) {
        # 外すときに、記録だけが残っている (dotfiles が書いた always が、もう無いか書き換わった) なら記録を消す (-Check では消さない)
        if (($Unattended -eq 'unset') -and $state.Recorded -and -not $Check) {
            Remove-Item -LiteralPath $record -Force -ErrorAction SilentlyContinue
            Write-Host "dotfiles が書いた値はもう無いので、書いた記録を消した: $record"
        }
        Write-Host '揃っている'
        return 0
    }
    if ($status -eq 'Held') {
        Write-Host (Get-TailscaleUnattendedManualLine -Status $status -Value $state.Value -Kind $state.Kind) -ForegroundColor Yellow
        foreach ($n in @(Format-TailscaleUnattendedNotes -Status $status -Want $Unattended -Value $state.Value -Kind $state.Kind)) { Write-Host $n }
        return 1
    }
    $elevated = Test-TailscaleUnattendedElevated
    if (-not (Test-TailscaleUnattendedCanWrite -Elevated $elevated -Ssh (Test-TailscaleUnattendedSsh))) {
        Write-Host (Get-TailscaleUnattendedManualLine -Status $status) -ForegroundColor Yellow
        foreach ($n in @(Format-TailscaleUnattendedNotes -Status $status -Want $Unattended)) { Write-Host $n }
        return 1
    }
    if ($Check) {
        Write-Host (Get-TailscaleUnattendedSyncLine -Status $status) -ForegroundColor Yellow
        return 1
    }

    if ($status -eq 'Write') {
        Write-Host "Tailscale の無人運転のポリシーを always にする ($(Get-TailscalePolicyKey) の $(Get-TailscaleUnattendedName))"
    } else {
        Write-Host "dotfiles が書いた Tailscale の無人運転のポリシーを外す ($(Get-TailscalePolicyKey) の $(Get-TailscaleUnattendedName))"
    }
    if ($elevated) {
        try {
            Set-TailscaleUnattendedValue -Status $status
        } catch {
            Write-Host "  書けなかった: $($_.Exception.Message)"
        }
    } else {
        Write-Host 'UAC で管理者の Windows PowerShell を起動して書く。Windows のデスクトップに UAC の確認が出たら「はい」を押す'
        try {
            $code = Invoke-TailscaleUnattendedElevated -Script (Get-TailscaleUnattendedWriteScript -Status $status)
            if ($code -ne 0) { Write-Host "  管理者の PowerShell で書けなかった (終了コード $code)" }
        } catch {
            Write-Host "  管理者で起動できなかった (UAC で断った?): $($_.Exception.Message)"
        }
    }

    # 書けたかを読み直し、書いた記録を残す・消す。記録は書けたことを確かめてから残す (UAC で断ったときに、書いていない値の記録を残さない)
    $written = Get-TailscaleUnattendedValue
    $done = if ($status -eq 'Write') { Test-TailscaleUnattendedAlways -Value $written.Value -Kind $written.Kind } else { $null -eq $written.Value }
    if ($done -and ($status -eq 'Write')) {
        try {
            New-Item -ItemType Directory -Force -Path $StateDir -ErrorAction Stop | Out-Null
            Set-Content -LiteralPath $record -Value (ConvertTo-TailscaleUnattendedRecord -SavedAt ((Get-Date).ToString('o'))) -Encoding utf8 -ErrorAction Stop
            Write-Host "書いた記録を残した: $record"
        } catch {
            Write-Host "※ [段 3: 人] 書いた記録を残せなかった ($record): $($_.Exception.Message)。ホストの値の [tailscale] unattended を false に戻しても、この値は dotfiles が外さない (外すなら管理者の PowerShell で Remove-ItemProperty -LiteralPath '$(Get-TailscalePolicyKey)' -Name $(Get-TailscaleUnattendedName))"
        }
    }
    if ($done -and ($status -eq 'Remove')) {
        Remove-Item -LiteralPath $record -Force -ErrorAction SilentlyContinue
        Write-Host "書いた記録を消した: $record"
    }
    $forceDaemon = $null
    if ($done -and (Invoke-TailscaleUnattendedReload -Exe $exe) -and ($status -eq 'Write')) {
        $forceDaemon = Wait-TailscaleForceDaemon -Exe $exe
    } else {
        $forceDaemon = Get-TailscaleForceDaemon -Exe $exe
    }

    Write-Host ''
    $after = Get-TailscaleUnattendedState -Record $record
    $afterStatus = Get-TailscaleUnattendedStatus -Want $Unattended -Value $after.Value -Kind $after.Kind -Recorded $after.Recorded
    Write-TailscaleUnattendedState -Want $Unattended -State $after -Status $afterStatus -ForceDaemon $forceDaemon
    if ((Get-TailscaleUnattendedExitCode -Status $afterStatus) -eq 0) {
        foreach ($n in @(Format-TailscaleUnattendedAfterNotes -Status $status -ForceDaemon $forceDaemon)) { Write-Host $n }
        Write-Host '揃えた'
        return 0
    }
    Write-Host "揃わなかった。UAC の確認で「はい」を押したかを確かめて、$(Get-TailscaleUnattendedCommand -Want $Unattended) を打ち直す"
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える (受け止めないと exit まで届かない)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-SetTailscaleUnattended -Unattended $Unattended -Check:$Check -StateDir $StateDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
