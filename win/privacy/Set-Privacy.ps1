<#
.SYNOPSIS
Windows のプライバシーの設定 (新しい PC のセットアップ (OOBE) の「デバイスのプライバシー設定の選択」で選ぶもの) を、共有しない側 (off) に揃える。

.DESCRIPTION
dotfiles の win/privacy/Set-Privacy.ps1 を %USERPROFILE%\.config\powershell\ へ配り、PowerShell では dotfiles.ps1 の Set-Privacy から呼ぶ
(win/README.md の「プライバシーの設定」)。runner の手順 privacy-user (-Scope User) と privacy-machine (-Scope Machine) が流す (道具の switch windowsPrivacy)。

揃える値は Get-PrivacyItems の表で、どれも Windows の「設定」のトグルが書く値と同じ場所 (OOBE で何を選んでも、ここで揃う):

  - このユーザー (HKCU。-Scope User): 手書き入力とタイピングの改善・エクスペリエンスのカスタマイズ・広告 ID・オンライン音声認識。管理者の権限は要らない
  - PC 全体 (HKLM。-Scope Machine): 位置情報 (位置情報サービスの許可の値)・デバイスの検索・診断データ (必須の診断データだけ)。管理者の権限で動いていれば
    (昇格した端末・管理者の SSH の会話) 直に書き、ほかは System32 の Windows PowerShell を UAC で昇格させて書く (確認が 1 回出る)。管理者でない
    SSH の会話では UAC を出せないので、揃えずに ※ の手順で知らせる
  - 位置情報サービスのトグル (「設定」の「位置情報サービス」) は読むだけで書かない (書いても Windows が戻す)。on なら ⚠ と ※ の手順 (「設定」の
    画面で切る) で知らせ、揃えたとは出さない

  - 組織の管理 (グループ ポリシー・MDM) の値は書かない。PC 全体の値は、組織の管理が共有しない側に決めていれば揃っている扱い、共有する側に決めて
    いれば書かずに ※ の手順で知らせる (書いても組織の管理が勝つので、流すたびに書きにいかない)。このユーザーの 4 つは、組織の管理が共有する側に
    決めることが無い (off に決めるか、ユーザーに任せるだけ) ので、見ない
  - 書く前の値を %LOCALAPPDATA%\dotfiles\state\privacy.previous.json に残す (初めて書くときだけ。書く 7 つ全部。戻し方は win/README.md)

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Scope
User (このユーザーの値だけ)・Machine (PC 全体の値だけ。書くときは UAC の確認が出る)・All (両方。既定)。

.PARAMETER Check
今の値を出すだけで、何も変えない。揃っていれば終了コード 0、差があれば 1 (組織の管理で決まっていて揃えられないもの・画面で切る位置情報サービスのトグルが on のときも 1)、レジストリを読めなければ 2。

.PARAMETER StateDir
書く前の値を残すディレクトリ。既定は %LOCALAPPDATA%\dotfiles\state。
#>
[CmdletBinding()]
param(
    [ValidateSet('User', 'Machine', 'All')][string]$Scope = 'All',
    [switch]$Check,
    [string]$StateDir = ''
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Set-Privacy.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# 揃える値の表。Scope は User (HKCU) か Machine (HKLM)、Path・Name・Type は「設定」のトグルが書く値、Want は揃える値の字、Ok は揃っているとみる
# 値の字 (Want を含む)、Show は値の字 → 表に出す字。Policies は組織の管理の値 (Ok はその値なら共有しない側に、Block は共有する側に決まっている)。
# 方針の鍵 (HKLM\SOFTWARE\Policies・PolicyManager) には書かない。Screen を持つ値は読むだけで書かず、差があれば Screen の字 (「設定」の画面で直す
# 手順) を ※ の行で出す
function Get-PrivacyItems {
    $mdm = 'HKLM:\SOFTWARE\Microsoft\PolicyManager\current\device'
    $toggle = @{ '0' = 'off'; '1' = 'on' }
    @(
        @{
            Key = 'Location'; Scope = 'Machine'; Label = '位置情報 (位置情報サービス)'
            Path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location'; Name = 'Value'; Type = 'String'
            Want = 'Deny'; Ok = @('Deny'); Show = @{ 'Allow' = 'on'; 'Deny' = 'off' }
            Policies = @(
                # グループ ポリシーの「位置情報をオフにする」(1 で止める)
                @{ Path = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\LocationAndSensors'; Name = 'DisableLocation'; Ok = @('1'); Block = @() }
                # MDM の System/AllowLocation (0 で止める・1 はユーザーに任せる・2 で on に決める)
                @{ Path = "$mdm\System"; Name = 'AllowLocation'; Ok = @('0'); Block = @('2') }
            )
        }
        @{
            Key = 'LocationService'; Scope = 'Machine'; Label = '位置情報 (位置情報サービスのトグル)'
            # 「設定」→「プライバシーとセキュリティ」→「位置情報」の「位置情報サービス」のトグルの値 (1 で on・0 で off)。画面で切ると、この値と上の
            # ConsentStore の値が書かれる。読むだけで書かない: この値を 0 に書いてもトグルは on のままで、位置情報のサービスを起こし直すか再起動すると
            # 1 に戻る (トグルの状態はレジストリの外にあり、サービスがそこから書き直す。Windows 11 の VM で確かめた)。上の ConsentStore の値 (Deny) は
            # 書けば効く (アプリに位置情報を渡さない)
            Path = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Sensor\Overrides\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}'; Name = 'SensorPermissionState'; Type = 'DWord'
            Want = '0'; Ok = @('0'); Show = $toggle
            Screen = '位置情報サービスのトグルは、「設定」→「プライバシーとセキュリティ」→「位置情報」で「位置情報サービス」をオフにし、確認の窓で「オフにする」を押す (runner がアプリへの許可を止めた後は、「プライバシーとセキュリティ」の一覧の「位置情報」の行とホームの「推奨の設定」が、トグルがオンでも「オフ」と出る。一覧に「オフ」と出ていても、位置情報の画面のトグルを見る。runner はトグルを直さない。値を書いても Windows が戻す)'
            Policies = @(
                # 上の位置情報と同じ組織の管理 (グループ ポリシーの「位置情報をオフにする」・MDM の System/AllowLocation)
                @{ Path = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\LocationAndSensors'; Name = 'DisableLocation'; Ok = @('1'); Block = @() }
                @{ Path = "$mdm\System"; Name = 'AllowLocation'; Ok = @('0'); Block = @('2') }
            )
        }
        @{
            Key = 'FindMyDevice'; Scope = 'Machine'; Label = 'デバイスの検索'
            Path = 'HKLM:\SOFTWARE\Microsoft\MdmCommon\SettingValues'; Name = 'LocationSyncEnabled'; Type = 'DWord'
            Want = '0'; Ok = @('0'); Show = $toggle
            Policies = @(
                # グループ ポリシーの「デバイスの検索をオンまたはオフにする」(0 で止める・1 で on に決める)
                @{ Path = 'HKLM:\SOFTWARE\Policies\Microsoft\FindMyDevice'; Name = 'AllowFindMyDevice'; Ok = @('0'); Block = @('1') }
                # MDM の Experience/AllowFindMyDevice (グループ ポリシーと同じ値に当たる。0 で止める・1 で on に決める)
                @{ Path = "$mdm\Experience"; Name = 'AllowFindMyDevice'; Ok = @('0'); Block = @('1') }
            )
        }
        @{
            Key = 'DiagnosticData'; Scope = 'Machine'; Label = '診断データ'
            # 「設定」が書く値 (グループ ポリシーの鍵 HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection とは別の場所)。1 は必須の診断データだけ、
            # 3 はオプションの診断データも送る。0 (セキュリティだけ) は Enterprise・Education にだけある値で、ほかの版では 1 と同じに扱われる
            Path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection'; Name = 'AllowTelemetry'; Type = 'DWord'
            Want = '1'; Ok = @('0', '1'); Show = @{ '0' = 'セキュリティだけ (0)'; '1' = '必須だけ (1)'; '2' = '拡張 (2)'; '3' = 'オプションも送る (3)' }
            Policies = @(
                # グループ ポリシーの「診断データを許可する」と MDM の System/AllowTelemetry は上限 (ユーザーは「設定」の値で下げられる)。0・1 なら
                # 必須までに決まっている。2・3 は共有する側に決めるのではないので、「設定」の値を書いて下げる
                @{ Path = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection'; Name = 'AllowTelemetry'; Ok = @('0', '1'); Block = @() }
                @{ Path = "$mdm\System"; Name = 'AllowTelemetry'; Ok = @('0', '1'); Block = @() }
            )
        }
        @{
            Key = 'InkingTyping'; Scope = 'User'; Label = '手書き入力とタイピングの改善'
            Path = 'HKCU:\Software\Microsoft\Input\TIPC'; Name = 'Enabled'; Type = 'DWord'
            Want = '0'; Ok = @('0'); Show = $toggle; Policies = @()
        }
        @{
            Key = 'TailoredExperiences'; Scope = 'User'; Label = 'エクスペリエンスのカスタマイズ'
            Path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Privacy'; Name = 'TailoredExperiencesWithDiagnosticDataEnabled'; Type = 'DWord'
            Want = '0'; Ok = @('0'); Show = $toggle; Policies = @()
        }
        @{
            Key = 'AdvertisingId'; Scope = 'User'; Label = '広告 ID'
            Path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo'; Name = 'Enabled'; Type = 'DWord'
            Want = '0'; Ok = @('0'); Show = $toggle; Policies = @()
        }
        @{
            Key = 'OnlineSpeech'; Scope = 'User'; Label = 'オンライン音声認識'
            Path = 'HKCU:\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy'; Name = 'HasAccepted'; Type = 'DWord'
            Want = '0'; Ok = @('0'); Show = $toggle; Policies = @()
        }
    )
}

# -Scope の値から、見る範囲 (User・Machine の並び)
function Get-PrivacyScopes {
    param([string]$Scope)
    if ($Scope -eq 'All') { return @('User', 'Machine') }
    @($Scope)
}

# 手で打つ形 (runner の手順の command と同じ字)
function Get-PrivacyCommand {
    param([string]$Scope)
    switch ($Scope) {
        'User' { return 'Set-Privacy -Scope User' }
        'Machine' { return 'Set-Privacy -Scope Machine' }
    }
    'Set-Privacy'
}

# 状態の表の見出し (runner が見出しとして探す字)
function Get-PrivacyHeader {
    param([string]$Scope)
    if ($Scope -eq 'User') { return 'プライバシーの設定 (このユーザー。共有しない側に揃える)' }
    'プライバシーの設定 (PC 全体。共有しない側に揃える。書くときは UAC の確認が出る)'
}

# 1 つの値の状態。Ok (揃っている)・Diff (揃える)・Screen (差があるが、読むだけの値なので書かずに画面で直す)・PolicyOk (組織の管理が共有しない側に
# 決めている)・Policy (組織の管理が共有する側に決めていて書けない)。$Value は今の値の字 (無ければ $null)、$PolicyValues は「<鍵>\<名前>」→ 値の字 (あるものだけ)。共有する側に決めた値は、共有しない側に
# 決めた値より強く見る (書かずに知らせる側に倒す)
function Get-PrivacyItemStatus {
    param([hashtable]$Item, $Value, [hashtable]$PolicyValues)
    $found = @(foreach ($p in @($Item.Policies)) {
            $v = $PolicyValues["$($p.Path)\$($p.Name)"]
            if ($null -ne $v) { [pscustomobject]@{ Policy = $p; Value = "$v" } }
        })
    if (@($found | Where-Object { @($_.Policy.Block) -contains $_.Value }).Count -gt 0) { return 'Policy' }
    if (@($found | Where-Object { @($_.Policy.Ok) -contains $_.Value }).Count -gt 0) { return 'PolicyOk' }
    if ($null -ne $Value -and @($Item.Ok) -contains "$Value") { return 'Ok' }
    if ($Item.ContainsKey('Screen')) { return 'Screen' }
    'Diff'
}

# 値ごとの状態 (Key → 状態)。$State は Get-PrivacyState の形 (Values と PolicyValues)
function Get-PrivacyStatuses {
    param([object[]]$Items, $State)
    $statuses = @{}
    foreach ($item in $Items) {
        $statuses[$item.Key] = Get-PrivacyItemStatus -Item $item -Value $State.Values[$item.Key] -PolicyValues $State.PolicyValues
    }
    $statuses
}

# 終了コード。全部揃っていれば (組織の管理が共有しない側に決めたものも) 0、ほかは 1
function Get-PrivacyExitCode {
    param([string[]]$Statuses)
    if (@($Statuses | Where-Object { $_ -notin @('Ok', 'PolicyOk') }).Count -gt 0) { return 1 }
    0
}

# 値を表に出す字 (無ければ「値が無い」)
function Format-PrivacyValue {
    param([hashtable]$Item, $Value)
    if ($null -eq $Value) { return '値が無い' }
    $shown = $Item.Show["$Value"]
    if ($shown) { return $shown }
    "$Value"
}

# 1 つの範囲 (User か Machine) の状態の表の行 (Text と、直すことがあるかの Warn)
function Format-PrivacyState {
    param([string]$Scope, [object[]]$Items, [hashtable]$Values, [hashtable]$Statuses)
    [pscustomobject]@{ Text = (Get-PrivacyHeader -Scope $Scope); Warn = $false }
    foreach ($item in @($Items | Where-Object { $_.Scope -eq $Scope })) {
        $label = $item.Label
        switch ($Statuses[$item.Key]) {
            'Ok' { [pscustomobject]@{ Text = "  $label : $(Format-PrivacyValue -Item $item -Value $Values[$item.Key])"; Warn = $false } }
            'PolicyOk' { [pscustomobject]@{ Text = "  $label : 共有しない (組織の管理で決まっている)"; Warn = $false } }
            'Policy' { [pscustomobject]@{ Text = "⚠ $label : 組織の管理で共有する側に決まっている (runner は書かない)"; Warn = $true } }
            'Screen' { [pscustomobject]@{ Text = "⚠ $label : $(Format-PrivacyValue -Item $item -Value $Values[$item.Key]) → 「設定」の画面で off にする (runner は書かない)"; Warn = $true } }
            default {
                $uac = if ($item.Scope -eq 'Machine') { ' (UAC の確認が出る)' } else { '' }
                $have = Format-PrivacyValue -Item $item -Value $Values[$item.Key]
                $want = Format-PrivacyValue -Item $item -Value $item.Want
                [pscustomobject]@{ Text = "⚠ $label : $have → $want にする$uac"; Warn = $true }
            }
        }
    }
}

# 揃える差があるときの締めの行 (runner は「→ <command> で揃える」の字を読む。runner/src/steps/ensure.rs の command と同じ字)
function Get-PrivacySyncLine {
    param([string]$Scope)
    switch ($Scope) {
        'User' { return '⚠️ このユーザーのプライバシーの設定に、共有する側のものがある → Set-Privacy -Scope User で揃える ⚠️' }
        'Machine' { return '⚠️ PC 全体のプライバシーの設定に、共有する側のものがある → Set-Privacy -Scope Machine で揃える (UAC の確認が出る) ⚠️' }
    }
    '⚠️ プライバシーの設定に、共有する側のものがある → Set-Privacy で揃える (PC 全体のものは UAC の確認が出る) ⚠️'
}

# 揃えられる差が無く、揃っていないものが残るときの締めの行 (runner は「→ ※ の手順で直す」の前を、揃えないわけとして行に出す)。残っているのが
# 画面でだけ直せる値だけなら、どの値かを出す
function Get-PrivacyManualLine {
    param([object[]]$Items, [hashtable]$Statuses)
    $left = @($Items | Where-Object { $Statuses[$_.Key] -notin @('Ok', 'PolicyOk') })
    $screen = @($left | Where-Object { $Statuses[$_.Key] -eq 'Screen' })
    if ($left.Count -gt 0 -and $screen.Count -eq $left.Count) {
        return "⚠️ $(@($screen | ForEach-Object { $_.Label }) -join '・')は、「設定」の画面でだけ off にできる → ※ の手順で直す ⚠️"
    }
    '⚠️ プライバシーの設定に、ここでは揃えられないものがある → ※ の手順で直す ⚠️'
}

# 組織の管理が共有する側に決めている値と、画面でだけ直せる値の ※ の行
function Format-PrivacyManualNotes {
    param([object[]]$Items, [hashtable]$Statuses, [hashtable]$PolicyValues)
    foreach ($item in $Items) {
        if ($Statuses[$item.Key] -eq 'Screen') {
            "※ [段 2: 画面] $($item.Screen)"
            continue
        }
        if ($Statuses[$item.Key] -ne 'Policy') { continue }
        $set = @(foreach ($p in @($item.Policies)) {
                $k = "$($p.Path)\$($p.Name)"
                $v = $PolicyValues[$k]
                if ($null -ne $v -and @($p.Block) -contains "$v") { "$k = $v" }
            }) -join '・'
        "※ [段 3: 人] $($item.Label)は、組織の管理 (グループ ポリシーか MDM: $set) が共有する側に決めている (runner は書かない)。外せるなら管理者に聞く"
    }
}

# PC 全体の値をこの会話で書けるか。管理者の権限で動いていれば直に書き、そうでなければ UAC で昇格させる。管理者でない SSH の会話では
# UAC を出せない (Win32-OpenSSH の会話はデスクトップの無いセッション 0 で動く)
function Test-PrivacyCanWriteMachine {
    param([bool]$Elevated, [bool]$Ssh)
    $Elevated -or -not $Ssh
}

# 管理者でない SSH の会話で、PC 全体の値に差があるときの ※ の行
function Format-PrivacySshNote {
    param([object[]]$Items)
    $labels = @($Items | Where-Object { $_.Scope -eq 'Machine' } | ForEach-Object { $_.Label }) -join '・'
    if (-not $labels) { return }
    "※ [段 1: コマンド] PC 全体の値 ($labels) は UAC の確認が要るが、管理者でない SSH の会話では出せない。デスクトップの端末で Set-Privacy -Scope Machine を打つか、dotfiles apply --steps privacy-machine を流す"
}

# 書く前の値を残す JSON (戻すときの値)。値の無いものは null。読むだけの値 (Screen を持つもの) は書かないので残さない
function ConvertTo-PrivacyPrevious {
    param([object[]]$Items, [hashtable]$Values, [string]$SavedAt)
    $o = [ordered]@{}
    foreach ($item in @($Items | Where-Object { -not $_.ContainsKey('Screen') })) { $o[$item.Key] = $Values[$item.Key] }
    $o['savedAt'] = $SavedAt
    $o | ConvertTo-Json -Compress
}

# 昇格した Windows PowerShell に打たせる本文 (PC 全体の値を書く。どれかが落ちたら終了コード 1 で、落ちても残りの値は書く)。鍵が無ければ作るが、
# ある鍵は作り直さない (New-Item -Force は、ある鍵を作り直して中の値を消す)。Windows PowerShell 5.1 で読める字だけで書く
function Get-PrivacyWriteScript {
    param([object[]]$Items)
    $lines = foreach ($item in $Items) {
        $value = if ($item.Type -eq 'String') { "'$($item.Want)'" } else { "$([int]$item.Want)" }
        'try {'
        "    if (-not (Test-Path -LiteralPath '$($item.Path)')) { `$null = New-Item -Path '$($item.Path)' -Force }"
        "    `$null = New-ItemProperty -LiteralPath '$($item.Path)' -Name '$($item.Name)' -PropertyType $($item.Type) -Value $value -Force"
        '} catch {'
        '    $failed++'
        '}'
    }
    @"
`$ErrorActionPreference = 'Stop'
`$failed = 0
$($lines -join "`n")
if (`$failed -gt 0) { exit 1 }
exit 0
"@
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる)
# ---------------------------------------------------------------------------

# レジストリを読めるか (Windows の PowerShell にだけ HKCU: と HKLM: がある)
function Test-PrivacyRegistry {
    ($null -ne (Get-PSDrive -Name HKCU -ErrorAction SilentlyContinue)) -and ($null -ne (Get-PSDrive -Name HKLM -ErrorAction SilentlyContinue))
}

# レジストリの値の字 (鍵か値が無ければ $null)
function Get-PrivacyRegistryValue {
    param([string]$Path, [string]$Name)
    try {
        $v = (Get-ItemProperty -LiteralPath $Path -Name $Name -ErrorAction Stop).$Name
        if ($null -eq $v) { return $null }
        "$v"
    } catch {
        $null
    }
}

# 今の値を読む (何も変えない)。Values は Key → 値の字、PolicyValues は「<鍵>\<名前>」→ 値の字 (あるものだけ)
function Get-PrivacyState {
    param([object[]]$Items)
    $values = @{}
    $policies = @{}
    foreach ($item in $Items) {
        $values[$item.Key] = Get-PrivacyRegistryValue -Path $item.Path -Name $item.Name
        foreach ($p in @($item.Policies)) {
            $v = Get-PrivacyRegistryValue -Path $p.Path -Name $p.Name
            if ($null -ne $v) { $policies["$($p.Path)\$($p.Name)"] = $v }
        }
    }
    [pscustomobject]@{ Values = $values; PolicyValues = $policies }
}

# 値を書く (このユーザーの値と、管理者の権限で動いているときの PC 全体の値)。鍵が無ければ作る。ある鍵は作り直さない
function Set-PrivacyValue {
    param([hashtable]$Item)
    if (-not (Test-Path -LiteralPath $Item.Path)) { $null = New-Item -Path $Item.Path -Force -ErrorAction Stop }
    $value = if ($Item.Type -eq 'String') { "$($Item.Want)" } else { [int]$Item.Want }
    $null = New-ItemProperty -LiteralPath $Item.Path -Name $Item.Name -PropertyType $Item.Type -Value $value -Force -ErrorAction Stop
}

# このプロセスが管理者の権限で動いているか (昇格した端末・管理者の SSH の会話)。分からなければ $false
function Test-PrivacyElevated {
    try {
        $id = [Security.Principal.WindowsIdentity]::GetCurrent()
        ([Security.Principal.WindowsPrincipal]::new($id)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    } catch {
        $false
    }
}

# SSH の会話の中か (sshd が SSH_CONNECTION・SSH_CLIENT を渡す。runner の in_ssh と同じ見方)
function Test-PrivacySsh {
    [bool]("$env:SSH_CONNECTION" -or "$env:SSH_CLIENT")
}

# PowerShell の本文を -EncodedCommand に渡す形 (UTF-16LE の base64) にする
function ConvertTo-PrivacyEncodedCommand {
    param([string]$Script)
    [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Script))
}

# 本文を、UAC で昇格した System32 の Windows PowerShell で流して終わるのを待つ。終了コードを返す (UAC で断った・出せなければ例外)
function Invoke-PrivacyElevated {
    param([string]$Script)
    $shell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
    $arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-EncodedCommand', (ConvertTo-PrivacyEncodedCommand -Script $Script))
    $p = Start-Process -FilePath $shell -ArgumentList $arguments -Verb RunAs -Wait -PassThru -ErrorAction Stop
    $p.ExitCode
}

# 状態の表を出す (範囲ごと)。直すことがある行 (⚠) は黄色にする
function Write-PrivacyState {
    param([string[]]$Scopes, [object[]]$Items, [hashtable]$Values, [hashtable]$Statuses)
    foreach ($s in $Scopes) {
        foreach ($row in (Format-PrivacyState -Scope $s -Items $Items -Values $Values -Statuses $Statuses)) {
            if ($row.Warn) { Write-Host $row.Text -ForegroundColor Yellow } else { Write-Host $row.Text }
        }
    }
}

function Invoke-SetPrivacy {
    param([string]$Scope, [switch]$Check, [string]$StateDir)
    if (-not $StateDir) { $StateDir = "$env:LOCALAPPDATA\dotfiles\state" }
    $scopes = Get-PrivacyScopes -Scope $Scope
    $all = Get-PrivacyItems
    $items = @($all | Where-Object { $scopes -contains $_.Scope })
    $self = Get-PrivacyCommand -Scope $Scope
    if (-not (Test-PrivacyRegistry)) {
        foreach ($s in $scopes) { Write-Host (Get-PrivacyHeader -Scope $s) }
        Write-Host '⚠️ プライバシーの設定 (レジストリ) を読めない → ※ の手順で直す ⚠️' -ForegroundColor Yellow
        Write-Host "※ [段 1: コマンド] Windows の PowerShell で $self -Check を打って、答えるかを確かめる"
        return 2
    }
    # 書く前の値を残すときに書く 7 つ全部を残すので、読むのはいつも全部
    $state = Get-PrivacyState -Items $all
    $statuses = Get-PrivacyStatuses -Items $items -State $state
    Write-PrivacyState -Scopes $scopes -Items $items -Values $state.Values -Statuses $statuses
    if ((Get-PrivacyExitCode -Statuses @($items | ForEach-Object { $statuses[$_.Key] })) -eq 0) {
        Write-Host '揃っている'
        return 0
    }
    $elevated = Test-PrivacyElevated
    $canMachine = Test-PrivacyCanWriteMachine -Elevated $elevated -Ssh (Test-PrivacySsh)
    $diff = @($items | Where-Object { $statuses[$_.Key] -eq 'Diff' })
    # この会話で揃えられる差 (管理者でない SSH の会話では、PC 全体の値を除く)
    $fixable = @($diff | Where-Object { $_.Scope -eq 'User' -or $canMachine })
    if ($Check -or $fixable.Count -eq 0) {
        if ($fixable.Count -gt 0) {
            Write-Host (Get-PrivacySyncLine -Scope $Scope) -ForegroundColor Yellow
        } else {
            Write-Host (Get-PrivacyManualLine -Items $items -Statuses $statuses) -ForegroundColor Yellow
        }
        foreach ($n in @(Format-PrivacyManualNotes -Items $items -Statuses $statuses -PolicyValues $state.PolicyValues)) { Write-Host $n }
        if (-not $canMachine) { foreach ($n in @(Format-PrivacySshNote -Items $diff)) { Write-Host $n } }
        return 1
    }

    # 書く前の値を残す (初めて書くときだけ。前に残した値は、戻すときの元の値なので上書きしない)
    $previous = Join-Path $StateDir 'privacy.previous.json'
    if (-not (Test-Path -LiteralPath $previous)) {
        New-Item -ItemType Directory -Force -Path $StateDir | Out-Null
        Set-Content -LiteralPath $previous -Value (ConvertTo-PrivacyPrevious -Items $all -Values $state.Values -SavedAt ((Get-Date).ToString('o'))) -Encoding utf8
        Write-Host "書く前の値を残した: $previous"
    }

    # このユーザーの値と、管理者の権限で動いているときの PC 全体の値は、直に書く
    $machine = @($fixable | Where-Object { $_.Scope -eq 'Machine' })
    $direct = @($fixable | Where-Object { $_.Scope -eq 'User' -or $elevated })
    foreach ($item in $direct) {
        Write-Host "$($item.Label) を $(Format-PrivacyValue -Item $item -Value $item.Want) にする ($($item.Path) の $($item.Name))"
        try {
            Set-PrivacyValue -Item $item
        } catch {
            Write-Host "  書けなかった: $($_.Exception.Message)"
        }
    }
    if ($machine.Count -gt 0 -and -not $elevated) {
        $labels = @($machine | ForEach-Object { $_.Label }) -join '・'
        Write-Host "UAC で管理者の Windows PowerShell を起動して、$labels を書く。Windows のデスクトップに UAC の確認が出たら「はい」を押す"
        try {
            $code = Invoke-PrivacyElevated -Script (Get-PrivacyWriteScript -Items $machine)
            if ($code -ne 0) { Write-Host "  管理者の PowerShell で書けない値があった (終了コード $code)" }
        } catch {
            Write-Host "  管理者で起動できなかった (UAC で断った?): $($_.Exception.Message)"
        }
    }

    # 揃ったかを読み直して確かめる。組織の管理で決まっていて揃えられないもの・画面でだけ直せる値と、管理者でない SSH の会話の PC 全体の値は
    # 数えない (※ で知らせる)
    Write-Host ''
    $after = Get-PrivacyState -Items $all
    $afterStatuses = Get-PrivacyStatuses -Items $items -State $after
    Write-PrivacyState -Scopes $scopes -Items $items -Values $after.Values -Statuses $afterStatuses
    foreach ($n in @(Format-PrivacyManualNotes -Items $items -Statuses $afterStatuses -PolicyValues $after.PolicyValues)) { Write-Host $n }
    $left = @($items | Where-Object { $afterStatuses[$_.Key] -eq 'Diff' })
    if (-not $canMachine) { foreach ($n in @(Format-PrivacySshNote -Items $left)) { Write-Host $n } }
    if (@($left | Where-Object { $_.Scope -eq 'User' -or $canMachine }).Count -eq 0) {
        # 数えないものが残れば (※ の行を出した)、揃えたのは書ける値だけと出す
        if ((Get-PrivacyExitCode -Statuses @($items | ForEach-Object { $afterStatuses[$_.Key] })) -ne 0) {
            Write-Host '書ける値は揃えた (※ の手順ですることが残っている)'
        } else {
            Write-Host '揃えた'
        }
        return 0
    }
    Write-Host "揃わなかった。PC 全体の値なら UAC の確認で「はい」を押したかを確かめて、$self を打ち直す"
    return 1
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える (受け止めないと exit まで届かない)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    try {
        exit (Invoke-SetPrivacy -Scope $Scope -Check:$Check -StateDir $StateDir)
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        exit 2
    }
}
