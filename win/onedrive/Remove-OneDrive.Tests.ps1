# win/onedrive/Remove-OneDrive.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# winget・レジストリ・ファイルに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「OneDrive を外す」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/onedrive/Remove-OneDrive.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Remove-OneDrive.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Remove-OneDrive.ps1')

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

$UserExe = 'C:\Users\u\AppData\Local\Microsoft\OneDrive\OneDrive.exe'
$MachineExe = 'C:\Program Files\Microsoft OneDrive\OneDrive.exe'
$Folder = 'C:\Users\u\OneDrive'

# Get-OneDriveExeCandidate: このユーザー、PC 全体 (64 ビット・32 ビット) の順
Test-Case '置き場所の候補' "User:$UserExe Machine:$MachineExe Machine:C:\Program Files (x86)\Microsoft OneDrive\OneDrive.exe" {
    @(Get-OneDriveExeCandidate -LocalAppData 'C:\Users\u\AppData\Local\' -ProgramFiles 'C:\Program Files' -ProgramFilesX86 'C:\Program Files (x86)' | ForEach-Object { "$($_.Scope):$($_.Path)" })
}
Test-Case '空の値は飛ばす' "User:$UserExe" { @(Get-OneDriveExeCandidate -LocalAppData 'C:\Users\u\AppData\Local' -ProgramFiles '' -ProgramFilesX86 $null | ForEach-Object { "$($_.Scope):$($_.Path)" }) }

# Find-OneDriveBackedUpFolders: フォルダーのバックアップで OneDrive の下に移った置き場所
function Get-Backed { param([hashtable]$Shell, [string[]]$Roots = @($Folder)) @(Find-OneDriveBackedUpFolders -ShellFolders $Shell -Roots $Roots -UserProfile 'C:\Users\u' | ForEach-Object { $_.Name }) }
$moved = @{ Desktop = "$Folder\Desktop"; Personal = "$Folder\ドキュメント"; 'My Pictures' = 'C:\Users\u\Pictures' }
Test-Case '同期するフォルダーの下に移ったものを拾う' 'Desktop Personal' { Get-Backed $moved }
Test-Case '大文字小文字は問わない' 'Desktop' { Get-Backed @{ Desktop = 'c:\users\u\onedrive\desktop' } }
Test-Case 'アカウントが無くても %USERPROFILE%\OneDrive の下を見る' 'Desktop Personal' { Get-Backed $moved -Roots @() }
Test-Case '職場・学校のアカウントの既定 (%USERPROFILE%\OneDrive - <組織>) の下も見る' 'Desktop' { Get-Backed @{ Desktop = 'C:\Users\u\OneDrive - Contoso\Desktop' } -Roots @() }
Test-Case 'HKCU\Environment の OneDrive のフォルダー (よそに置いたもの) の下も見る' 'Personal' { Get-Backed @{ Personal = 'D:\Sync\Docs' } -Roots @('D:\Sync\') }
Test-Case '似た名前のフォルダー (OneDrive2・OneDriveX) は拾わない' '' { Get-Backed @{ Desktop = 'C:\Users\u\OneDrive2\Desktop'; Personal = 'C:\Users\u\OneDriveX' } }
Test-Case '移っていなければ空' '' { Get-Backed @{ Desktop = 'C:\Users\u\Desktop'; Personal = 'C:\Users\u\Documents' } }

# Get-OneDriveStatus・Get-OneDriveExitCode
$backed = @([pscustomobject]@{ Name = 'Desktop'; Path = "$Folder\Desktop" })
Test-Case '入っていなければ Absent' 'Absent' { Get-OneDriveStatus -UserExe '' -MachineExe '' -Folders @($Folder) -BackedUp @() -ReadError '' }
Test-Case 'リンクしていれば外さない' 'Linked' { Get-OneDriveStatus -UserExe $UserExe -MachineExe '' -Folders @($Folder) -BackedUp @() -ReadError '' }
Test-Case 'バックアップしていれば外さない' 'Linked' { Get-OneDriveStatus -UserExe $UserExe -MachineExe '' -Folders @() -BackedUp $backed -ReadError '' }
Test-Case '外さないわけ (リンクだけ・バックアップだけ・両方)' 'OneDrive にリンクしているので外さない|フォルダー (デスクトップ・ドキュメント) を OneDrive にバックアップしているので外さない|OneDrive にリンクしていて、フォルダー (デスクトップ・ドキュメント・ピクチャ) もバックアップしているので外さない' {
    $two = @([pscustomobject]@{ Name = 'Desktop'; Path = 'x' }, [pscustomobject]@{ Name = 'Personal'; Path = 'y' })
    $three = $two + @([pscustomobject]@{ Name = 'My Pictures'; Path = 'z' })
    (Get-OneDriveKeepReason -Folders @($Folder) -BackedUp @()), (Get-OneDriveKeepReason -Folders @() -BackedUp $two), (Get-OneDriveKeepReason -Folders @($Folder) -BackedUp $three) -join '|'
}
Test-Case 'リンクを読めなければ外さない' 'Unknown' { Get-OneDriveStatus -UserExe $UserExe -MachineExe '' -Folders @() -BackedUp @() -ReadError 'denied' }
Test-Case 'このユーザーに入っていて、リンクしていなければ外す' 'Remove' { Get-OneDriveStatus -UserExe $UserExe -MachineExe '' -Folders @() -BackedUp @() -ReadError '' }
Test-Case 'PC 全体に入っていれば外さない (ほかのユーザーにも効く)' 'Machine' { Get-OneDriveStatus -UserExe '' -MachineExe $MachineExe -Folders @() -BackedUp @() -ReadError '' }
Test-Case 'このユーザーと PC 全体の両方なら外さない' 'Machine' { Get-OneDriveStatus -UserExe $UserExe -MachineExe $MachineExe -Folders @() -BackedUp @() -ReadError '' }
Test-Case 'PC 全体でもリンクしていれば、リンクを先に知らせる' 'Linked' { Get-OneDriveStatus -UserExe '' -MachineExe $MachineExe -Folders @($Folder) -BackedUp @() -ReadError '' }
Test-Case '終了コード (入っていない・読めない・リンク・PC 全体・外す)' '0 2 1 1 1' {
    (Get-OneDriveExitCode -Status 'Absent'), (Get-OneDriveExitCode -Status 'Unknown'), (Get-OneDriveExitCode -Status 'Linked'), (Get-OneDriveExitCode -Status 'Machine'), (Get-OneDriveExitCode -Status 'Remove')
}

# Get-OneDriveUninstallArguments
Test-Case '外す winget の引数' 'uninstall --id Microsoft.OneDrive --exact --source winget --accept-source-agreements --disable-interactivity' { (Get-OneDriveUninstallArguments) -join ' ' }

# Format-OneDriveState: 状態の表の行
function New-State {
    param([string]$UserExe = $UserExe, [string]$MachineExe = '', [string[]]$Folders = @(), [object[]]$BackedUp = @(), [string]$ReadError = $null)
    [pscustomobject]@{ UserExe = $UserExe; MachineExe = $MachineExe; Folders = $Folders; BackedUp = $BackedUp; ReadError = $ReadError }
}
function Get-Rows { param($State) @(Format-OneDriveState -State $State -Status (Get-OneDriveStateStatus -State $State)) }
Test-Case '見出し (runner が見出しとして探す字)' 'OneDrive (外す。リンクしていれば外さない)' { (Get-Rows (New-State -UserExe ''))[0].Text }
Test-Case '入っていなければ 2 行で、⚠ は無い' '2 0' { $r = Get-Rows (New-State -UserExe ''); "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case '入っている場所に、このユーザーか PC 全体かを添える' "  入っている場所     : $UserExe (このユーザー)   入っている場所     : $MachineExe (PC 全体)" {
    @((Get-Rows (New-State -MachineExe $MachineExe))[1..2] | ForEach-Object { $_.Text })
}
Test-Case 'PC 全体なら外さないと出す' '⚠ PC 全体に入っている : 外すとほかのユーザーにも効くので、runner は外さない' { (Get-Rows (New-State -UserExe '' -MachineExe $MachineExe))[2].Text }
Test-Case 'リンクとバックアップを ⚠ で出す' "⚠ リンクしている     : $Folder (同期するフォルダー) ⚠ バックアップしている : Desktop → $Folder\Desktop" {
    @((Get-Rows (New-State -Folders @($Folder) -BackedUp $backed))[2..3] | ForEach-Object { $_.Text })
}
Test-Case '外すときは外すと出す' '⚠ リンク             : していない → 外す' { (Get-Rows (New-State))[2].Text }
Test-Case '読めなければ外さないと出す' '⚠ リンク             : 読めない (denied。外さない)' { (Get-Rows (New-State -ReadError 'denied'))[2].Text }

# 本体の入口: Linux の pwsh には OneDrive.exe が無いので「入っていない」の 0
Test-Case '入口: -Check は入っていなければ終了コード 0' '0 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Remove-OneDrive.ps1') -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*OneDrive は入っていない*')"
}

# ---------------------------------------------------------------------------
# Invoke-RemoveOneDrive の流れ。winget と状態を偽物に差し替えて、外すときだけ winget を打つことを確かめる。
# ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

function winget { }
function Invoke-Winget { param([string[]]$Arguments) $script:Calls.Add($Arguments -join ' '); [pscustomobject]@{ ExitCode = $script:WingetCode; Lines = @() } }
function Get-OneDriveState { if ($script:States.Count -gt 1) { $script:States.Dequeue() } else { $script:States.Peek() } }
function Stop-OneDrive { $script:Calls.Add('stop') }
function Start-Sleep { param([int]$Seconds) }

# 1 回ぶんの流れを走らせ、打ったもの・画面の行・終了コードを返す。$States は Get-OneDriveState が返す順 (最後のものを返し続ける)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [int]$WingetCode = 0)
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:WingetCode = $WingetCode
    $out = @(Invoke-RemoveOneDrive -Check:$Check 6>&1)
    [pscustomobject]@{
        Calls = ($script:Calls -join ', ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}

$absent = New-State -UserExe ''
Test-Case '入っていなければ何も打たずに 0' '0 []' { $r = Invoke-Flow -States @($absent); "$($r.Code) [$($r.Calls)]" }
Test-Case '-Check は入っていれば 1 で、何も打たず、Remove-OneDrive で揃えると出す' '1 [] True' {
    $r = Invoke-Flow -States @((New-State)) -Check
    "$($r.Code) [$($r.Calls)] $($r.Text.Contains('→ Remove-OneDrive で揃える'))"
}
Test-Case 'リンクしていれば、外すときも何も打たずに 1 で、※ の手順を出す' '1 [] True True' {
    $r = Invoke-Flow -States @((New-State -Folders @($Folder)))
    "$($r.Code) [$($r.Calls)] $($r.Text.Contains('→ ※ の手順で直す')) $($r.Text.Contains('この PC からリンクを解除'))"
}
Test-Case 'リンクを読めなければ何も打たずに 2' '2 []' { $r = Invoke-Flow -States @((New-State -ReadError 'denied')); "$($r.Code) [$($r.Calls)]" }
Test-Case 'PC 全体に入っていれば、外すときも何も打たずに 1 で、※ の手順を出す' '1 [] True True' {
    $r = Invoke-Flow -States @((New-State -UserExe '' -MachineExe $MachineExe))
    "$($r.Code) [$($r.Calls)] $($r.Text.Contains('→ ※ の手順で直す')) $($r.Text.Contains('windowsOneDriveRemoval = false'))"
}
Test-Case '外すときに UAC の確認が出るとは言わない (このユーザーのものだけを外す)' 'False' { $r = Invoke-Flow -States @((New-State), $absent); $r.Text.Contains('UAC') }
Test-Case '外すときは OneDrive を止めてから winget uninstall を打ち、消えたら 0' '0 [stop, uninstall --id Microsoft.OneDrive --exact --source winget --accept-source-agreements --disable-interactivity] True' {
    $r = Invoke-Flow -States @((New-State), $absent)
    "$($r.Code) [$($r.Calls)] $($r.Text -like '*中のファイルは消していない*')"
}
Test-Case '外しても消えなければ 1 で、打ち直し方を出す' '1 True' { $r = Invoke-Flow -States @((New-State), (New-State)) -WingetCode 1; "$($r.Code) $($r.Text -like '*Remove-OneDrive を打ち直す*')" }
Test-Case 'winget が無ければ 2' '2 []' {
    Remove-Item -LiteralPath function:winget
    try {
        $r = Invoke-Flow -States @((New-State))
    } finally {
        function script:winget { }
    }
    "$($r.Code) [$($r.Calls)]"
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
