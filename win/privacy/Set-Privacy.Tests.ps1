# win/privacy/Set-Privacy.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# レジストリと UAC の昇格に触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「プライバシーの設定」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/privacy/Set-Privacy.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Set-Privacy.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Set-Privacy.ps1')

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

$items = @(Get-PrivacyItems)
function Find-PrivacyItem { param([string]$Key) @($script:items | Where-Object { $_.Key -eq $Key })[0] }

# OOBE で全部「はい」にした PC (共有する側) と、揃えた後 (共有しない側)
$shared = @{ Location = 'Allow'; LocationService = '1'; FindMyDevice = '1'; DiagnosticData = '3'; InkingTyping = '1'; TailoredExperiences = '1'; AdvertisingId = '1'; OnlineSpeech = '1' }
$off = @{ Location = 'Deny'; LocationService = '0'; FindMyDevice = '0'; DiagnosticData = '1'; InkingTyping = '0'; TailoredExperiences = '0'; AdvertisingId = '0'; OnlineSpeech = '0' }
function New-State {
    param([hashtable]$Values, [hashtable]$Policies = @{}, [hashtable]$Change = @{})
    $v = $Values.Clone()
    foreach ($k in $Change.Keys) { $v[$k] = $Change[$k] }
    [pscustomobject]@{ Values = $v; PolicyValues = $Policies }
}
$gpTelemetry = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection\AllowTelemetry'
$mdmLocation = 'HKLM:\SOFTWARE\Microsoft\PolicyManager\current\device\System\AllowLocation'
$gpLocation = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\LocationAndSensors\DisableLocation'
$gpFindMyDevice = 'HKLM:\SOFTWARE\Policies\Microsoft\FindMyDevice\AllowFindMyDevice'
$mdmFindMyDevice = 'HKLM:\SOFTWARE\Microsoft\PolicyManager\current\device\Experience\AllowFindMyDevice'
$mdmTelemetry = 'HKLM:\SOFTWARE\Microsoft\PolicyManager\current\device\System\AllowTelemetry'

# Get-PrivacyItems: 表
Test-Case '8 つ。PC 全体は位置情報 (許可の値と、読むだけの画面のトグル)・デバイスの検索・診断データ' 'Location LocationService FindMyDevice DiagnosticData' { @($items | Where-Object { $_.Scope -eq 'Machine' } | ForEach-Object { $_.Key }) }
Test-Case 'このユーザーは手書き入力とタイピング・エクスペリエンスのカスタマイズ・広告 ID・オンライン音声認識' 'InkingTyping TailoredExperiences AdvertisingId OnlineSpeech' {
    @($items | Where-Object { $_.Scope -eq 'User' } | ForEach-Object { $_.Key })
}
Test-Case 'このユーザーのものは HKCU、PC 全体のものは HKLM にある' 'True' {
    @($items | Where-Object { ($_.Scope -eq 'User' -and -not $_.Path.StartsWith('HKCU:\')) -or ($_.Scope -eq 'Machine' -and -not $_.Path.StartsWith('HKLM:\')) }).Count -eq 0
}
Test-Case '組織の管理の鍵 (HKLM\SOFTWARE\Policies・PolicyManager) には書かない' '0' {
    @($items | Where-Object { $_.Path -match '^HK(LM|CU):\\Software\\Policies\\' -or $_.Path -match 'PolicyManager' }).Count
}
Test-Case '揃える値は揃っているとみる値に入り、型は DWord か String' 'True' {
    @($items | Where-Object { (@($_.Ok) -notcontains $_.Want) -or ($_.Type -notin @('DWord', 'String')) }).Count -eq 0
}
Test-Case 'このユーザーの 4 つは組織の管理を見ない (共有する側に決めることが無い)' '0' { @($items | Where-Object { $_.Scope -eq 'User' } | ForEach-Object { @($_.Policies).Count } | Measure-Object -Sum).Sum }
Test-Case '「設定」が書く値の場所' 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\Value HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Sensor\Overrides\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}\SensorPermissionState HKLM:\SOFTWARE\Microsoft\MdmCommon\SettingValues\LocationSyncEnabled HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection\AllowTelemetry HKCU:\Software\Microsoft\Input\TIPC\Enabled HKCU:\Software\Microsoft\Windows\CurrentVersion\Privacy\TailoredExperiencesWithDiagnosticDataEnabled HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo\Enabled HKCU:\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy\HasAccepted' {
    @($items | ForEach-Object { "$($_.Path)\$($_.Name)" })
}

# 位置情報サービスのトグル (SensorPermissionState): 位置情報と同じ組織の管理を見る
$locationService = Find-PrivacyItem 'LocationService'
Test-Case '読むだけの値 (Screen を持つ) は位置情報サービスのトグルだけ' 'LocationService' { @($items | Where-Object { $_.ContainsKey('Screen') } | ForEach-Object { $_.Key }) }
Test-Case '位置情報サービスのトグル: 0 で揃っている・1 と値が無いのは書かずに画面で直す (Screen)' 'Ok Screen Screen' {
    (Get-PrivacyItemStatus -Item $locationService -Value '0' -PolicyValues @{}), (Get-PrivacyItemStatus -Item $locationService -Value '1' -PolicyValues @{}), (Get-PrivacyItemStatus -Item $locationService -Value $null -PolicyValues @{})
}
Test-Case '位置情報サービスのトグル: グループ ポリシーが止めていれば揃っている扱い・MDM が on に決めていれば書けない' 'PolicyOk Policy' {
    (Get-PrivacyItemStatus -Item $locationService -Value '1' -PolicyValues @{ $gpLocation = '1' }), (Get-PrivacyItemStatus -Item $locationService -Value '0' -PolicyValues @{ $mdmLocation = '2' })
}

# Get-PrivacyScopes・Get-PrivacyCommand
Test-Case '範囲 (All は両方)' 'User Machine | User | Machine' { "$(Get-PrivacyScopes -Scope 'All') | $(Get-PrivacyScopes -Scope 'User') | $(Get-PrivacyScopes -Scope 'Machine')" }
Test-Case '手で打つ形 (runner の command と同じ字)' 'Set-Privacy -Scope User|Set-Privacy -Scope Machine|Set-Privacy' { (Get-PrivacyCommand -Scope 'User'), (Get-PrivacyCommand -Scope 'Machine'), (Get-PrivacyCommand -Scope 'All') -join '|' }

# Get-PrivacyItemStatus
$location = Find-PrivacyItem 'Location'
$diag = Find-PrivacyItem 'DiagnosticData'
$find = Find-PrivacyItem 'FindMyDevice'
$ad = Find-PrivacyItem 'AdvertisingId'
Test-Case '位置情報: Deny は揃っている・Allow と値が無いのは揃える' 'Ok Diff Diff' {
    (Get-PrivacyItemStatus -Item $location -Value 'Deny' -PolicyValues @{}), (Get-PrivacyItemStatus -Item $location -Value 'Allow' -PolicyValues @{}), (Get-PrivacyItemStatus -Item $location -Value $null -PolicyValues @{})
}
Test-Case '位置情報: グループ ポリシーが止めていれば、値によらず揃っている扱い' 'PolicyOk' { Get-PrivacyItemStatus -Item $location -Value 'Allow' -PolicyValues @{ $gpLocation = '1' } }
Test-Case '位置情報: MDM の AllowLocation は 0 で揃っている扱い・1 はユーザーに任せる・2 は書けない' 'PolicyOk Diff Policy' {
    (Get-PrivacyItemStatus -Item $location -Value 'Allow' -PolicyValues @{ $mdmLocation = '0' }), (Get-PrivacyItemStatus -Item $location -Value 'Allow' -PolicyValues @{ $mdmLocation = '1' }), (Get-PrivacyItemStatus -Item $location -Value 'Deny' -PolicyValues @{ $mdmLocation = '2' })
}
Test-Case '共有する側に決めた値は、共有しない側に決めた値より強い' 'Policy' { Get-PrivacyItemStatus -Item $location -Value 'Deny' -PolicyValues @{ $gpLocation = '1'; $mdmLocation = '2' } }
Test-Case '診断データ: 0・1 は揃っている・3 と値が無いのは揃える' 'Ok Ok Diff Diff' {
    (Get-PrivacyItemStatus -Item $diag -Value '0' -PolicyValues @{}), (Get-PrivacyItemStatus -Item $diag -Value '1' -PolicyValues @{}), (Get-PrivacyItemStatus -Item $diag -Value '3' -PolicyValues @{}), (Get-PrivacyItemStatus -Item $diag -Value $null -PolicyValues @{})
}
Test-Case '診断データ: 組織の管理の AllowTelemetry は上限 (0・1 は揃っている扱い・2・3 は「設定」の値で決める)' 'PolicyOk PolicyOk Diff Ok' {
    (Get-PrivacyItemStatus -Item $diag -Value '3' -PolicyValues @{ $gpTelemetry = '1' }), (Get-PrivacyItemStatus -Item $diag -Value '3' -PolicyValues @{ $mdmTelemetry = '0' }), (Get-PrivacyItemStatus -Item $diag -Value '3' -PolicyValues @{ $gpTelemetry = '3'; $mdmTelemetry = '3' }), (Get-PrivacyItemStatus -Item $diag -Value '1' -PolicyValues @{ $gpTelemetry = '3' })
}
Test-Case 'デバイスの検索: グループ ポリシーと MDM の 1 は書けない・0 は揃っている扱い' 'Policy Policy PolicyOk PolicyOk' {
    (Get-PrivacyItemStatus -Item $find -Value '0' -PolicyValues @{ $gpFindMyDevice = '1' }), (Get-PrivacyItemStatus -Item $find -Value '0' -PolicyValues @{ $mdmFindMyDevice = '1' }), (Get-PrivacyItemStatus -Item $find -Value '1' -PolicyValues @{ $gpFindMyDevice = '0' }), (Get-PrivacyItemStatus -Item $find -Value '1' -PolicyValues @{ $mdmFindMyDevice = '0' })
}
Test-Case '広告 ID: 値だけで決まる' 'Ok Diff' { (Get-PrivacyItemStatus -Item $ad -Value '0' -PolicyValues @{}), (Get-PrivacyItemStatus -Item $ad -Value '1' -PolicyValues @{}) }

# Get-PrivacyExitCode
Test-Case '終了コード (揃っている・組織の管理で揃っている・差・書けない)' '0 1 1' {
    (Get-PrivacyExitCode -Statuses @('Ok', 'PolicyOk')), (Get-PrivacyExitCode -Statuses @('Ok', 'Diff')), (Get-PrivacyExitCode -Statuses @('Policy'))
}

# Format-PrivacyState: 状態の表の行
function Get-Rows {
    param([string]$Scope, $State)
    $st = Get-PrivacyStatuses -Items $script:items -State $State
    @(Format-PrivacyState -Scope $Scope -Items $script:items -Values $State.Values -Statuses $st)
}
$sharedRowsM = Get-Rows 'Machine' (New-State $shared)
$sharedRowsU = Get-Rows 'User' (New-State $shared)
Test-Case '見出し (runner が見出しとして探す字)' 'プライバシーの設定 (このユーザー。共有しない側に揃える)|プライバシーの設定 (PC 全体。共有しない側に揃える。書くときは UAC の確認が出る)' { $sharedRowsU[0].Text, $sharedRowsM[0].Text -join '|' }
Test-Case '行の数は見出しと値の数 (このユーザー 4・PC 全体 4)' '5 5' { $sharedRowsU.Count, $sharedRowsM.Count }
Test-Case 'PC 全体の差は UAC の確認が出ると添える' '⚠ 位置情報 (位置情報サービス) : on → off にする (UAC の確認が出る)' { $sharedRowsM[1].Text }
Test-Case '位置情報サービスのトグルは、書かずに「設定」の画面で off にすると出す (UAC を添えない)' '⚠ 位置情報 (位置情報サービスのトグル) : on → 「設定」の画面で off にする (runner は書かない)' { $sharedRowsM[2].Text }
Test-Case '診断データは値の意味を出す' '⚠ 診断データ : オプションも送る (3) → 必須だけ (1) にする (UAC の確認が出る)' { $sharedRowsM[4].Text }
Test-Case 'このユーザーの差は UAC を添えない' '⚠ 広告 ID : on → off にする' { $sharedRowsU[3].Text }
Test-Case '値が無ければそう出す' '⚠ 手書き入力とタイピングの改善 : 値が無い → off にする' { (Get-Rows 'User' (New-State $shared -Change @{ InkingTyping = $null }))[1].Text }
Test-Case '揃っていれば ⚠ は無い' '0 0   位置情報 (位置情報サービスのトグル) : off|  デバイスの検索 : off|  診断データ : 必須だけ (1)' {
    $m = Get-Rows 'Machine' (New-State $off)
    $u = Get-Rows 'User' (New-State $off)
    @($m | Where-Object { $_.Warn }).Count, @($u | Where-Object { $_.Warn }).Count, ($m[2].Text, $m[3].Text, $m[4].Text -join '|')
}
Test-Case '組織の管理が決めていれば、そう出す (共有しない側・共有する側)' '  位置情報 (位置情報サービス) : 共有しない (組織の管理で決まっている)|  位置情報 (位置情報サービスのトグル) : 共有しない (組織の管理で決まっている)|⚠ デバイスの検索 : 組織の管理で共有する側に決まっている (runner は書かない)' {
    $r = Get-Rows 'Machine' (New-State $off -Policies @{ $gpLocation = '1'; $gpFindMyDevice = '1' })
    $r[1].Text, $r[2].Text, $r[3].Text -join '|'
}

# Get-PrivacySyncLine: 締めの行 (runner は「→ <command> で揃える」を読む)
Test-Case '締めの行は範囲ごとの手で打つ形を持つ' 'True True True' {
    (Get-PrivacySyncLine -Scope 'User').Contains('→ Set-Privacy -Scope User で揃える'), (Get-PrivacySyncLine -Scope 'Machine').Contains('→ Set-Privacy -Scope Machine で揃える'), (Get-PrivacySyncLine -Scope 'All').Contains('→ Set-Privacy で揃える')
}

# Format-PrivacyManualNotes: 書けないものの ※ の行
Test-Case '組織の管理が共有する側に決めていれば、どの値かを ※ で出す (グループ ポリシー)' '※ [段 3: 人] デバイスの検索は、組織の管理 (グループ ポリシーか MDM: HKLM:\SOFTWARE\Policies\Microsoft\FindMyDevice\AllowFindMyDevice = 1) が共有する側に決めている (runner は書かない)。外せるなら管理者に聞く' {
    $s = New-State $off -Policies @{ $gpFindMyDevice = '1'; $gpLocation = '1'; $gpTelemetry = '3' }
    @(Format-PrivacyManualNotes -Items $items -Statuses (Get-PrivacyStatuses -Items $items -State $s) -PolicyValues $s.PolicyValues)
}
Test-Case '組織の管理が共有する側に決めていれば、どの値かを ※ で出す (MDM。位置情報の 2 つの値とも)' '※ [段 3: 人] 位置情報 (位置情報サービス)は、組織の管理 (グループ ポリシーか MDM: HKLM:\SOFTWARE\Microsoft\PolicyManager\current\device\System\AllowLocation = 2) が共有する側に決めている (runner は書かない)。外せるなら管理者に聞く ※ [段 3: 人] 位置情報 (位置情報サービスのトグル)は、組織の管理 (グループ ポリシーか MDM: HKLM:\SOFTWARE\Microsoft\PolicyManager\current\device\System\AllowLocation = 2) が共有する側に決めている (runner は書かない)。外せるなら管理者に聞く' {
    $s = New-State $off -Policies @{ $mdmLocation = '2' }
    @(Format-PrivacyManualNotes -Items $items -Statuses (Get-PrivacyStatuses -Items $items -State $s) -PolicyValues $s.PolicyValues)
}

Test-Case '画面でだけ直せる値が off でなければ、画面の手順を ※ で出す' '※ [段 2: 画面] 位置情報サービスのトグルは、「設定」→「プライバシーとセキュリティ」→「位置情報」で「位置情報サービス」をオフにし、確認の窓で「オフにする」を押す (runner がアプリへの許可を止めた後は、「プライバシーとセキュリティ」の一覧の「位置情報」の行とホームの「推奨の設定」が、トグルがオンでも「オフ」と出る。一覧に「オフ」と出ていても、位置情報の画面のトグルを見る。runner はトグルを直さない。値を書いても Windows が戻す)' {
    $s = New-State $off -Change @{ LocationService = '1' }
    @(Format-PrivacyManualNotes -Items $items -Statuses (Get-PrivacyStatuses -Items $items -State $s) -PolicyValues $s.PolicyValues)
}

# Get-PrivacyManualLine: 揃えられる差が無いときの締めの行 (runner は → の前を、揃えないわけとして行に出す)
Test-Case '残っているのが画面のトグルだけなら、どの値かを締めの行に出す' '⚠️ 位置情報 (位置情報サービスのトグル)は、「設定」の画面でだけ off にできる → ※ の手順で直す ⚠️' {
    Get-PrivacyManualLine -Items $items -Statuses (Get-PrivacyStatuses -Items $items -State (New-State $off -Change @{ LocationService = '1' }))
}
Test-Case '組織の管理で書けないものも残れば、まとめた締めの行' '⚠️ プライバシーの設定に、ここでは揃えられないものがある → ※ の手順で直す ⚠️' {
    Get-PrivacyManualLine -Items $items -Statuses (Get-PrivacyStatuses -Items $items -State (New-State $off -Policies @{ $gpFindMyDevice = '1' } -Change @{ LocationService = '1'; FindMyDevice = '1' }))
}

# Test-PrivacyCanWriteMachine・Format-PrivacySshNote: 管理者でない SSH の会話
Test-Case 'PC 全体の値を書けるのは、管理者の権限で動いているか、SSH の会話でないとき' 'True True False True' {
    (Test-PrivacyCanWriteMachine -Elevated $true -Ssh $true), (Test-PrivacyCanWriteMachine -Elevated $false -Ssh $false), (Test-PrivacyCanWriteMachine -Elevated $false -Ssh $true), (Test-PrivacyCanWriteMachine -Elevated $true -Ssh $false)
}
Test-Case 'SSH の会話の ※ は、差のある PC 全体の値を並べ、このユーザーの値だけなら出さない' '※ [段 1: コマンド] PC 全体の値 (位置情報 (位置情報サービス)・診断データ) は UAC の確認が要るが、管理者でない SSH の会話では出せない。デスクトップの端末で Set-Privacy -Scope Machine を打つか、dotfiles apply --steps privacy-machine を流す|0' {
    $note = Format-PrivacySshNote -Items @($location, $diag, $ad)
    $none = @(Format-PrivacySshNote -Items @($ad))
    "$note|$($none.Count)"
}

# ConvertTo-PrivacyPrevious: 書く前の値 (戻すときの値)
Test-Case '書く前の値の JSON (書く 7 つ全部。読むだけの画面のトグルは残さない。無い値は null)' '{"Location":"Allow","FindMyDevice":"1","DiagnosticData":"3","InkingTyping":null,"TailoredExperiences":"1","AdvertisingId":"1","OnlineSpeech":"1","savedAt":"2026-12-05T00:00:00+09:00"}' {
    ConvertTo-PrivacyPrevious -Items $items -Values (New-State $shared -Change @{ InkingTyping = $null }).Values -SavedAt '2026-12-05T00:00:00+09:00'
}

# Get-PrivacyWriteScript: 昇格した側の本文
$write = Get-PrivacyWriteScript -Items @($location, $diag)
Test-Case '書く本文は、値ごとに落ちたことを受け止め (残りも書く)、どれかが落ちたら終了コード 1' '2 2 True' {
    $lines = @($write -split "`n")
    "$(@($lines | Where-Object { $_ -eq 'try {' }).Count) $(@($lines | Where-Object { $_.Trim() -eq '$failed++' }).Count) $($write.Contains('if ($failed -gt 0) { exit 1 }'))"
}
Test-Case '書く本文は PowerShell として読め、渡した値だけを書く' '0 True True False' {
    $errors = $null
    $null = [System.Management.Automation.Language.Parser]::ParseInput($write, [ref]$null, [ref]$errors)
    "$(@($errors).Count) $($write.Contains("New-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location' -Name 'Value' -PropertyType String -Value 'Deny' -Force")) $($write.Contains("New-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection' -Name 'AllowTelemetry' -PropertyType DWord -Value 1 -Force")) $($write.Contains('LocationSyncEnabled'))"
}
Test-Case '鍵は無いときだけ作る (New-Item -Force は、ある鍵の中の値を消す)' 'True' {
    @($write -split "`n" | Where-Object { $_.Contains('New-Item ') -and -not $_.TrimStart().StartsWith('if (-not (Test-Path -LiteralPath') }).Count -eq 0
}

# 本体の入口: Linux の pwsh にはレジストリが無いので、読めずに終了コード 2
Test-Case '入口: -Check は読めなければ終了コード 2 で、範囲の見出しを出す' '2 True True False' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Set-Privacy.ps1') -Scope User -Check 2>&1 | ForEach-Object { "$_" })
    $text = $out -join "`n"
    # 閉じない括弧を含む字は、"…" の $(…) の中に書かない (PowerShell が $(…) の終わりを見失う)
    $code = $LASTEXITCODE
    $unreadable = $text.Contains('(レジストリ) を読めない')
    $userHeader = $text.Contains('プライバシーの設定 (このユーザー')
    $machineHeader = $text.Contains('プライバシーの設定 (PC 全体')
    "$code $unreadable $userHeader $machineHeader"
}

# ---------------------------------------------------------------------------
# Invoke-SetPrivacy の流れ。レジストリと書き込みと昇格を偽物に差し替えて、書く値・昇格する回数・書く前の値・組織の管理の扱いを確かめる。
# ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

$StateDir = Join-Path ([IO.Path]::GetTempPath()) "privacy-test-$PID"
function Test-PrivacyRegistry { $true }
function Get-PrivacyState { param([object[]]$Items) $script:States.Dequeue() }
function Set-PrivacyValue { param([hashtable]$Item) $script:Writes += @($Item.Key) }
function Test-PrivacyElevated { $script:IsElevated }
function Test-PrivacySsh { $script:IsSsh }
function Invoke-PrivacyElevated {
    param([string]$Script)
    $script:Elevated++
    $script:ElevatedScript = $Script
    if ($script:Declined) { throw 'The operation was canceled by the user' }
    0
}

# 1 回ぶんの流れを走らせ、直に書いた値・UAC で昇格した回数と本文・画面の行・終了コードを返す。$States は Get-PrivacyState が返す順
# (書く前と、書いた後に読み直したもの)。-Elevated は管理者の権限で動いている会話、-Ssh は SSH の会話
function Invoke-Flow {
    param([object[]]$States, [string]$Scope = 'All', [switch]$Check, [switch]$Declined, [switch]$Elevated, [switch]$Ssh)
    $script:Elevated = 0
    $script:ElevatedScript = ''
    $script:Writes = @()
    $script:Declined = [bool]$Declined
    $script:IsElevated = [bool]$Elevated
    $script:IsSsh = [bool]$Ssh
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $out = @(Invoke-SetPrivacy -Scope $Scope -Check:$Check -StateDir $StateDir 6>&1)
    [pscustomobject]@{
        Writes     = ($script:Writes -join ' ')
        Elevated   = $script:Elevated
        Script     = $script:ElevatedScript
        Text       = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code       = @($out | Where-Object { $_ -is [int] })[-1]
        Left       = $script:States.Count
    }
}
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }
$previousFile = Join-Path $StateDir 'privacy.previous.json'

try {
    Test-Case '-Check は揃っていれば 0 で、何も書かない' '0 0  揃っている' { $r = Invoke-Flow -States @((New-State $off)) -Check; "$($r.Code) $($r.Elevated) $($r.Writes) $(Get-LastLine $r.Text)" }
    Test-Case '-Check は差があれば 1 で、何も書かず、Set-Privacy で揃えると出し、画面のトグルの手順を ※ で添える' '1 0  True True' {
        $r = Invoke-Flow -States @((New-State $shared)) -Check
        "$($r.Code) $($r.Elevated) $($r.Writes) $($r.Text.Contains('→ Set-Privacy で揃える')) $((Get-LastLine $r.Text).StartsWith('※ [段 2: 画面] 位置情報サービスのトグルは、'))"
    }
    Test-Case '-Check は、画面のトグルだけが on なら 1 で、何も書かず、どの値かと ※ の手順で直すと出す' '1 0  True True' {
        $r = Invoke-Flow -States @((New-State $off -Change @{ LocationService = '1' })) -Scope Machine -Check
        "$($r.Code) $($r.Elevated) $($r.Writes) $($r.Text.Contains('(位置情報サービスのトグル)は、「設定」の画面でだけ off にできる → ※ の手順で直す')) $((Get-LastLine $r.Text).StartsWith('※ [段 2: 画面] 位置情報サービスのトグルは、'))"
    }
    Test-Case '揃える流れでも、画面のトグルだけなら書かず・昇格せず・読み直さずに 1' '1  0 0' {
        $r = Invoke-Flow -States @((New-State $off -Change @{ LocationService = '1' })) -Scope Machine
        "$($r.Code) $($r.Writes) $($r.Elevated) $($r.Left)"
    }
    Test-Case '-Scope User の -Check は、このユーザーの表だけを出し、Set-Privacy -Scope User で揃えると出す' '1 True True False' {
        $r = Invoke-Flow -States @((New-State $shared)) -Scope User -Check
        $userHeader = $r.Text.Contains('プライバシーの設定 (このユーザー')
        $machineHeader = $r.Text.Contains('プライバシーの設定 (PC 全体')
        "$($r.Code) $((Get-LastLine $r.Text).Contains('→ Set-Privacy -Scope User で揃える')) $userHeader $machineHeader"
    }
    Test-Case '-Scope User の -Check は、PC 全体に差があっても、このユーザーが揃っていれば 0' '0' { (Invoke-Flow -States @((New-State $off -Change @{ Location = 'Allow' })) -Scope User -Check).Code }
    Test-Case '-Scope User で揃えるときは、このユーザーの 4 つを書き、昇格しない' '0 InkingTyping TailoredExperiences AdvertisingId OnlineSpeech 0 揃えた' {
        $r = Invoke-Flow -States @((New-State $shared), (New-State $off)) -Scope User
        "$($r.Code) $($r.Writes) $($r.Elevated) $(Get-LastLine $r.Text)"
    }
    Test-Case '書く前の値を、書く 7 つ全部残す' 'True' { (Get-Content -LiteralPath $previousFile -Raw).StartsWith('{"Location":"Allow","FindMyDevice":"1","DiagnosticData":"3","InkingTyping":"1",') }
    Test-Case '前に残した値は上書きしない (戻すときの元の値)' 'True' {
        Set-Content -LiteralPath $previousFile -Value '{"Location":"Allow","savedAt":"before"}' -Encoding utf8
        $null = Invoke-Flow -States @((New-State $off -Change @{ DiagnosticData = '3' }), (New-State $off)) -Scope Machine
        (Get-Content -LiteralPath $previousFile -Raw).Trim() -eq '{"Location":"Allow","savedAt":"before"}'
    }
    Test-Case '-Scope Machine で揃えるときは、PC 全体の書ける 3 つを 1 回の昇格で書き (画面のトグルは書かない)、このユーザーの値は書かず、残った手を出す' '0  1 True False True True False 書ける値は揃えた (※ の手順ですることが残っている)' {
        # 画面のトグルは書かないので、読み直しても on のまま
        $r = Invoke-Flow -States @((New-State $shared), (New-State $off -Change @{ LocationService = '1' })) -Scope Machine
        "$($r.Code) $($r.Writes) $($r.Elevated) $($r.Script.Contains('ConsentStore\location')) $($r.Script.Contains('SensorPermissionState')) $($r.Script.Contains('LocationSyncEnabled')) $($r.Script.Contains('AllowTelemetry')) $($r.Script.Contains('TIPC')) $(Get-LastLine $r.Text)"
    }
    Test-Case 'All で揃えるときは、このユーザーの値を書いてから 1 回だけ昇格する' '0 4 1' {
        $r = Invoke-Flow -States @((New-State $shared), (New-State $off))
        "$($r.Code) $(@($r.Writes -split ' ').Count) $($r.Elevated)"
    }
    Test-Case 'PC 全体が揃っていれば昇格しない' '0 1 0' {
        $r = Invoke-Flow -States @((New-State $off -Change @{ AdvertisingId = '1' }), (New-State $off))
        "$($r.Code) $(@($r.Writes -split ' ').Count) $($r.Elevated)"
    }
    Test-Case '差のある値だけを書く' 'False True' {
        $r = Invoke-Flow -States @((New-State $off -Change @{ DiagnosticData = '3' }), (New-State $off)) -Scope Machine
        "$($r.Script.Contains('ConsentStore\location')) $($r.Script.Contains('AllowTelemetry'))"
    }

    # 組織の管理
    $blocked = New-State $off -Policies @{ $gpFindMyDevice = '1' } -Change @{ FindMyDevice = '1' }
    Test-Case '組織の管理が共有する側に決めたものだけなら、-Check は 1 で ※ の手順で直すと出し、どの値かを ※ で出す' '1 True True' {
        $r = Invoke-Flow -States @($blocked) -Scope Machine -Check
        "$($r.Code) $($r.Text.Contains('→ ※ の手順で直す')) $((Get-LastLine $r.Text).StartsWith('※ [段 3: 人] デバイスの検索は、組織の管理'))"
    }
    Test-Case '揃える流れでも書きにいかず (昇格しない・読み直さない)、1 で知らせる' '1 0 0 True' {
        $r = Invoke-Flow -States @($blocked) -Scope Machine
        "$($r.Code) $($r.Elevated) $($r.Left) $($r.Text.Contains('→ ※ の手順で直す'))"
    }
    Test-Case '書けるものがあれば、それだけを書いて 0 で、書けないものは ※ で知らせる' '0 1 True False True 書ける値は揃えた (※ の手順ですることが残っている)' {
        $before = New-State $off -Policies @{ $gpFindMyDevice = '1' } -Change @{ FindMyDevice = '1'; Location = 'Allow' }
        $after = New-State $off -Policies @{ $gpFindMyDevice = '1' } -Change @{ FindMyDevice = '1' }
        $r = Invoke-Flow -States @($before, $after) -Scope Machine
        "$($r.Code) $($r.Elevated) $($r.Script.Contains('ConsentStore\location')) $($r.Script.Contains('LocationSyncEnabled')) $($r.Text.Contains('※ [段 3: 人] デバイスの検索は、組織の管理')) $(Get-LastLine $r.Text)"
    }
    Test-Case '診断データの組織の管理が上限 3 なら、「設定」の値を書いて下げる' '0 1 True' {
        $r = Invoke-Flow -States @((New-State $off -Policies @{ $gpTelemetry = '3' } -Change @{ DiagnosticData = '3' }), (New-State $off -Policies @{ $gpTelemetry = '3' })) -Scope Machine
        "$($r.Code) $($r.Elevated) $($r.Script.Contains('AllowTelemetry'))"
    }
    Test-Case '組織の管理が共有しない側に決めていれば、値によらず揃っている (昇格しない)' '0 0' {
        $r = Invoke-Flow -States @((New-State $off -Policies @{ $gpLocation = '1' } -Change @{ Location = 'Allow' })) -Scope Machine
        "$($r.Code) $($r.Elevated)"
    }

    # 管理者の権限で動いている会話と、SSH の会話
    Test-Case '管理者の権限で動いていれば、PC 全体の値も直に書き (画面のトグルは書かない)、UAC で昇格しない' '0 Location FindMyDevice DiagnosticData 0 揃えた' {
        $r = Invoke-Flow -States @((New-State $shared), (New-State $off)) -Scope Machine -Elevated
        "$($r.Code) $($r.Writes) $($r.Elevated) $(Get-LastLine $r.Text)"
    }
    Test-Case '管理者の SSH の会話でも、PC 全体の値を直に書く' '0 3 0' {
        $r = Invoke-Flow -States @((New-State $shared), (New-State $off)) -Scope Machine -Elevated -Ssh
        "$($r.Code) $(@($r.Writes -split ' ').Count) $($r.Elevated)"
    }
    Test-Case '管理者でない SSH の会話では、PC 全体の差を揃えにいかず、-Check は ※ の手順で直すと出す' '1 True True' {
        $r = Invoke-Flow -States @((New-State $shared)) -Scope Machine -Check -Ssh
        "$($r.Code) $($r.Text.Contains('→ ※ の手順で直す')) $((Get-LastLine $r.Text).StartsWith('※ [段 1: コマンド] PC 全体の値 (位置情報 (位置情報サービス)・デバイスの検索・診断データ) は UAC の確認が要るが'))"
    }
    Test-Case '管理者でない SSH の会話の揃える流れも、昇格せず・書かず・読み直さずに 1' '1  0 0' {
        $r = Invoke-Flow -States @((New-State $shared)) -Scope Machine -Ssh
        "$($r.Code) $($r.Writes) $($r.Elevated) $($r.Left)"
    }
    Test-Case 'SSH の会話でも、このユーザーの値は揃える' '0 InkingTyping TailoredExperiences AdvertisingId OnlineSpeech 0' {
        $r = Invoke-Flow -States @((New-State $shared), (New-State $off)) -Scope User -Ssh
        "$($r.Code) $($r.Writes) $($r.Elevated)"
    }
    Test-Case 'All の管理者でない SSH の会話は、このユーザーの値だけを書いて 0 で、PC 全体は ※ で知らせる' '0 4 0 True 書ける値は揃えた (※ の手順ですることが残っている)' {
        $after = New-State $shared -Change @{ InkingTyping = '0'; TailoredExperiences = '0'; AdvertisingId = '0'; OnlineSpeech = '0' }
        $r = Invoke-Flow -States @((New-State $shared), $after) -Ssh
        "$($r.Code) $(@($r.Writes -split ' ').Count) $($r.Elevated) $($r.Text.Contains('※ [段 1: コマンド] PC 全体の値')) $(Get-LastLine $r.Text)"
    }

    Test-Case 'UAC で断ったら、書けずに 1 で、打ち直し方を出す' '1 1 True True' {
        $r = Invoke-Flow -States @((New-State $shared), (New-State $shared)) -Scope Machine -Declined
        "$($r.Code) $($r.Elevated) $($r.Text -like '*UAC で断った*') $((Get-LastLine $r.Text).Contains('Set-Privacy -Scope Machine を打ち直す'))"
    }
} finally {
    Remove-Item -LiteralPath $StateDir -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
