# win/winget-app/Install-WingetApp.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# winget に触る部分は、実機で -Check を打って確かめる (win/README.md の「winget のアプリ」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/winget-app/Install-WingetApp.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-WingetApp.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-WingetApp.ps1')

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

$Id = 'voidtools.Everything'

# Get-WingetAppListArguments・Get-WingetAppInstallArguments: winget の引数 (版も scope も種類も名指ししない。--silent を付けない)
Test-Case '入っているかを見る引数 (source は winget だけ)' "list --id $Id --exact --source winget --accept-source-agreements --disable-interactivity" { (Get-WingetAppListArguments -PackageId $Id) -join ' ' }
Test-Case '入れる引数' "install --id $Id --exact --source winget --accept-source-agreements --accept-package-agreements --disable-interactivity" { (Get-WingetAppInstallArguments -PackageId $Id) -join ' ' }
Test-Case '--silent・--version・--scope・--installer-type は付けない' 'False' {
    $a = @(Get-WingetAppInstallArguments -PackageId $Id)
    ($a -contains '--silent') -or ($a -contains '--version') -or ($a -contains '--scope') -or ($a -contains '--installer-type')
}

# -Source: winget の source に無いアプリ (LINE は Microsoft Store の source の XPFCC4CD725961) は msstore の source を見て、そこから入れる
$StoreId = 'XPFCC4CD725961'
Test-Case '-Source winget は既定と同じ引数' "list --id $Id --exact --source winget --accept-source-agreements --disable-interactivity" { (Get-WingetAppListArguments -PackageId $Id -SourceName 'winget') -join ' ' }
Test-Case '入っているかを見る引数 (msstore の source。source の同意も渡す)' "list --id $StoreId --exact --source msstore --accept-source-agreements --disable-interactivity" { (Get-WingetAppListArguments -PackageId $StoreId -SourceName 'msstore') -join ' ' }
Test-Case '入れる引数 (msstore の source。source とパッケージの同意を渡す)' "install --id $StoreId --exact --source msstore --accept-source-agreements --accept-package-agreements --disable-interactivity" { (Get-WingetAppInstallArguments -PackageId $StoreId -SourceName 'msstore') -join ' ' }
Test-Case 'source は winget と msstore だけを受ける (空も受けない。入口が winget に読み替える)' 'True True False False' {
    "$(Test-WingetAppSourceName -SourceName 'winget') $(Test-WingetAppSourceName -SourceName 'msstore') $(Test-WingetAppSourceName -SourceName 'foo') $(Test-WingetAppSourceName -SourceName '')"
}

# ConvertFrom-WingetListExitCode: winget list の終了コード
Test-Case '0 は入っている' 'Installed' { ConvertFrom-WingetListExitCode -ExitCode 0 }
Test-Case '0x8A150014 は入っていない' 'Missing' { ConvertFrom-WingetListExitCode -ExitCode ([int]0x8A150014) }
Test-Case 'ほかは分からない (source を開けない 0x8A15000F など)' 'Unknown' { ConvertFrom-WingetListExitCode -ExitCode ([int]0x8A15000F) }

# 状態の作り物
function New-State {
    param([string]$Listed = 'Installed', [string]$CommandPath = $null, $Shortcut = $null)
    [pscustomobject]@{ Listed = $Listed; ListError = 'winget list の終了コード 0x8A15000F'; CommandPath = $CommandPath; Shortcut = $Shortcut }
}
# ショートカットの状態の作り物 (Rufus)
$RufusExe = 'C:\Users\u\AppData\Local\Microsoft\WinGet\Packages\Rufus.Rufus_Microsoft.Winget.Source_8wekyb3d8bbwe\rufus.exe'
$RufusLnk = 'C:\Users\u\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Rufus.lnk'
function New-Shortcut {
    param([string]$Status, [string]$Target = $null, [string]$Exe = $RufusExe)
    $exists = $Status -ne 'Missing' -and $Status -ne 'NoExeMissing'
    if ($Status -eq 'NoExeMissing') { $Status = 'NoExe'; $Exe = $null }
    if ($Status -eq 'NoExe') { $Exe = $null }
    [pscustomobject]@{ Path = $RufusLnk; Exists = $exists; Target = $Target; Exe = $Exe; Status = $Status }
}
$installed = New-State -Listed 'Installed'
$missing = New-State -Listed 'Missing'
$unknown = New-State -Listed 'Unknown'
$onPath = New-State -Listed 'Missing' -CommandPath 'C:\tools\op.exe'
$unknownOnPath = New-State -Listed 'Unknown' -CommandPath 'C:\tools\op.exe'

# Format-WingetAppCommand: 手で打つ形 (締めの行と打ち直し方。runner は「→ <この形> で入れる」を読む)
Test-Case '手で打つ形は ID だけ' "Install-WingetApp -Id $Id" { Format-WingetAppCommand -PackageId $Id -CommandName '' }
Test-Case 'コマンドを渡せば -Command も添える' 'Install-WingetApp -Id AgileBits.1Password.CLI -Command op' { Format-WingetAppCommand -PackageId 'AgileBits.1Password.CLI' -CommandName 'op' }
Test-Case 'ショートカットを渡せば -Shortcut も添える' 'Install-WingetApp -Id Rufus.Rufus -Command rufus -Shortcut Rufus' { Format-WingetAppCommand -PackageId 'Rufus.Rufus' -CommandName 'rufus' -ShortcutName 'Rufus' }
Test-Case 'msstore の source なら -Source も添える' "Install-WingetApp -Id $StoreId -Source msstore" { Format-WingetAppCommand -PackageId $StoreId -SourceName 'msstore' -CommandName '' }
Test-Case '既定の winget の source は添えない' "Install-WingetApp -Id $Id" { Format-WingetAppCommand -PackageId $Id -SourceName 'winget' -CommandName '' }
Test-Case '-Source は -Id の直後 (-Command・-Shortcut より前)' 'Install-WingetApp -Id X.Y -Source msstore -Command x -Shortcut X' { Format-WingetAppCommand -PackageId 'X.Y' -SourceName 'msstore' -CommandName 'x' -ShortcutName 'X' }

# Test-WingetAppSamePath: 大文字小文字と末尾の \ を見分けない。空は同じとみない
Test-Case '同じパス (大文字小文字は見ない)' 'True' { Test-WingetAppSamePath -Left 'C:\Apps\Rufus.EXE' -Right 'c:\apps\rufus.exe' }
Test-Case '違うパス' 'False' { Test-WingetAppSamePath -Left 'C:\Old\rufus.exe' -Right 'C:\New\rufus.exe' }
Test-Case '空は同じとみない' 'False' { Test-WingetAppSamePath -Left '' -Right '' }

# Get-WingetAppShortcutStatus: ショートカットの状態
Test-Case 'exe を指していれば Ok' 'Ok' { Get-WingetAppShortcutStatus -ExePath $RufusExe -LinkExists $true -LinkTarget $RufusExe.ToUpperInvariant() }
Test-Case 'ショートカットが無ければ Missing' 'Missing' { Get-WingetAppShortcutStatus -ExePath $RufusExe -LinkExists $false -LinkTarget $null }
Test-Case '指す先が違えば Stale (upgrade で置き場所が変わったなど)' 'Stale' { Get-WingetAppShortcutStatus -ExePath $RufusExe -LinkExists $true -LinkTarget 'C:\Users\u\AppData\Local\Microsoft\WinGet\Links\rufus.exe' }
Test-Case '指す先が読めなければ Stale (書き直す)' 'Stale' { Get-WingetAppShortcutStatus -ExePath $RufusExe -LinkExists $true -LinkTarget $null }
Test-Case 'exe が見つからなければ NoExe (ショートカットがあっても)' 'NoExe' { Get-WingetAppShortcutStatus -ExePath $null -LinkExists $true -LinkTarget $RufusExe }

# Get-WingetAppPackageRoots: winget が portable を置く場所の根
Test-Case 'portable の置き場所の根は、このユーザーと PC 全体の WinGet\Packages' "$(Join-Path (Join-Path (Join-Path 'L' 'Microsoft') 'WinGet') 'Packages') $(Join-Path (Join-Path 'P' 'WinGet') 'Packages')" { Get-WingetAppPackageRoots -LocalAppData 'L' -ProgramFiles 'P' }
Test-Case 'ProgramFiles が無ければ、このユーザーの分だけ' 1 { @(Get-WingetAppPackageRoots -LocalAppData 'L' -ProgramFiles '').Count }

# Find-WingetAppExe: 一時ディレクトリに winget の置き場所と PATH を作って探す
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("winget-app-test-" + [guid]::NewGuid().ToString('N'))
$pkgRoot = Join-Path $tmp 'Packages'
$pathDir = Join-Path $tmp 'bin'
$linksDir = Join-Path $tmp 'Links'
$realDir = Join-Path $tmp 'real'
foreach ($d in @($pkgRoot, $pathDir, $linksDir, $realDir)) { New-Item -ItemType Directory -Path $d -Force | Out-Null }
function New-File { param([string]$Path) New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force | Out-Null; Set-Content -LiteralPath $Path -Value 'x' }
try {
    $rufusDir = Join-Path $pkgRoot 'Rufus.Rufus_Microsoft.Winget.Source_8wekyb3d8bbwe'
    New-File (Join-Path $rufusDir 'rufus.exe')
    New-File (Join-Path (Join-Path $rufusDir 'sub') 'rufus.exe')
    New-File (Join-Path (Join-Path $pkgRoot 'Rufus.RufusOther_Microsoft.Winget.Source_8wekyb3d8bbwe') 'rufus.exe')
    $ghqDir = Join-Path $pkgRoot 'x-motemen.ghq_Microsoft.Winget.Source_8wekyb3d8bbwe'
    New-File (Join-Path (Join-Path $ghqDir 'ghq_windows_amd64') 'ghq.exe')
    New-File (Join-Path $pathDir 'op.exe')
    New-File (Join-Path $realDir 'fzf.exe')
    New-Item -ItemType SymbolicLink -Path (Join-Path $linksDir 'fzf.exe') -Target (Join-Path $realDir 'fzf.exe') | Out-Null
    New-Item -ItemType SymbolicLink -Path (Join-Path $linksDir 'gone.exe') -Target (Join-Path $realDir 'gone.exe') | Out-Null

    Test-Case 'winget の置き場所の exe (浅いものを先に。ID の頭が同じ別のパッケージは見ない)' (Join-Path $rufusDir 'rufus.exe') { Find-WingetAppExe -PackageId 'Rufus.Rufus' -CommandName 'rufus' -PackageRoots @($pkgRoot) -PathDirs @() }
    Test-Case '置き場所の下のディレクトリにある exe も探す' (Join-Path (Join-Path $ghqDir 'ghq_windows_amd64') 'ghq.exe') { Find-WingetAppExe -PackageId 'x-motemen.ghq' -CommandName 'ghq' -PackageRoots @($pkgRoot) -PathDirs @() }
    Test-Case '置き場所が PATH より先' (Join-Path $rufusDir 'rufus.exe') {
        New-File (Join-Path $pathDir 'rufus.exe')
        Find-WingetAppExe -PackageId 'Rufus.Rufus' -CommandName 'rufus' -PackageRoots @($pkgRoot) -PathDirs @($pathDir)
    }
    Test-Case '置き場所に無ければ PATH の exe' (Join-Path $pathDir 'op.exe') { Find-WingetAppExe -PackageId 'AgileBits.1Password.CLI' -CommandName 'op' -PackageRoots @($pkgRoot, (Join-Path $tmp 'none')) -PathDirs @('', $linksDir, $pathDir) }
    Test-Case 'PATH の symlink (WinGet\Links) はその先をたどる' (Join-Path $realDir 'fzf.exe') { Find-WingetAppExe -PackageId 'junegunn.fzf' -CommandName 'fzf' -PackageRoots @($pkgRoot) -PathDirs @($linksDir) }
    Test-Case '先の無い symlink は見ない' '' { "$(Find-WingetAppExe -PackageId 'x.gone' -CommandName 'gone' -PackageRoots @($pkgRoot) -PathDirs @($linksDir))" }
    Test-Case 'どこにも無ければ $null' 'True' { $null -eq (Find-WingetAppExe -PackageId 'Rufus.Rufus' -CommandName 'nothing' -PackageRoots @($pkgRoot) -PathDirs @($pathDir)) }
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

# Get-WingetAppExitCode: 終了コード
Test-Case 'winget の一覧にあれば 0' 0 { Get-WingetAppExitCode -State $installed }
Test-Case 'winget の一覧に無ければ 3' 3 { Get-WingetAppExitCode -State $missing }
Test-Case 'winget が答えなければ 2 (入れにいかない)' 2 { Get-WingetAppExitCode -State $unknown }
Test-Case '一覧に無くても PATH でコマンドが引ければ 0 (手で置いたもの)' 0 { Get-WingetAppExitCode -State $onPath }
Test-Case 'winget が答えなくても PATH でコマンドが引ければ 0' 0 { Get-WingetAppExitCode -State $unknownOnPath }
$scOk = New-State -Listed 'Installed' -Shortcut (New-Shortcut -Status 'Ok' -Target $RufusExe)
$scMissing = New-State -Listed 'Installed' -Shortcut (New-Shortcut -Status 'Missing')
$scStale = New-State -Listed 'Installed' -Shortcut (New-Shortcut -Status 'Stale' -Target 'C:\Old\rufus.exe')
$scNoExe = New-State -Listed 'Installed' -Shortcut (New-Shortcut -Status 'NoExeMissing')
$scAppMissing = New-State -Listed 'Missing' -Shortcut (New-Shortcut -Status 'NoExeMissing')
Test-Case '入っていてショートカットが exe を指せば 0' 0 { Get-WingetAppExitCode -State $scOk }
Test-Case '入っていてショートカットが無ければ 1 (揃える)' 1 { Get-WingetAppExitCode -State $scMissing }
Test-Case '入っていてショートカットの指す先が違えば 1' 1 { Get-WingetAppExitCode -State $scStale }
Test-Case '入っていて exe が見つからなければ 1 (※ の手順)' 1 { Get-WingetAppExitCode -State $scNoExe }
Test-Case '入っていなければ、ショートカットによらず 3 (入れる)' 3 { Get-WingetAppExitCode -State $scAppMissing }

# Format-WingetAppState: 状態の表の行
function Get-Rows { param($State, [string]$CommandName = '') @(Format-WingetAppState -State $State -DisplayName 'Everything' -PackageId $Id -CommandName $CommandName) }
Test-Case '見出しは名前と ID (runner が見出しとして探す字)' "Everything (winget の $Id。版は固定しない)" { (Get-Rows $installed)[0].Text }
Test-Case '入っていれば 3 行で、⚠ は無い' '3 0' { $r = Get-Rows $installed; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case 'winget の一覧の行' '  winget の一覧   : ある' { (Get-Rows $installed)[1].Text }
Test-Case '入っていなければ ⚠ を付けて入れると出す' '⚠ 入っている     : いいえ → winget で入れる (machine スコープのものは UAC の確認が出る)' { (Get-Rows $missing)[2].Text }
Test-Case '確かめられなければ、そのわけを出す' '  winget の一覧   : 確かめられない (winget list の終了コード 0x8A15000F)' { (Get-Rows $unknown)[1].Text }
Test-Case '確かめられなければ ⚠ を付けて入れにいかないと出す' '⚠ 入っている     : 確かめられない (winget が答えない。入れにいかない)' { (Get-Rows $unknown)[2].Text }
Test-Case 'コマンドを渡せば PATH の行を足す' '4 1' { $r = Get-Rows $missing -CommandName 'op'; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case 'PATH の行は引けた場所' '  PATH の op : C:\tools\op.exe' { (Get-Rows $onPath -CommandName 'op')[2].Text }
Test-Case 'PATH で引けなければ「引けない」' '  PATH の op : 引けない' { (Get-Rows $missing -CommandName 'op')[2].Text }
Test-Case 'ショートカットを見るときは 3 行 (置き場所・指す先・今の exe) を足し、揃っていれば ⚠ は無い' '7 0' { $r = Get-Rows $scOk -CommandName 'rufus'; "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case 'ショートカットの置き場所の行' "  スタートメニュー : $RufusLnk" { (Get-Rows $scOk -CommandName 'rufus')[3].Text }
Test-Case 'ショートカットが無ければ指す先は「無い」' '    指す先       : 無い' { (Get-Rows $scMissing -CommandName 'rufus')[4].Text }
Test-Case '今の exe の行' "    今の exe     : $RufusExe" { (Get-Rows $scMissing -CommandName 'rufus')[5].Text }
Test-Case 'exe が見つからなければ「見つからない」' '    今の exe     : 見つからない' { (Get-Rows $scNoExe -CommandName 'rufus')[5].Text }
Test-Case 'ショートカットが無ければ、入っている行の後ろに ⚠ を付けて作ると出す' '  入っている     : はい (版はアプリか winget upgrade で上げる)|⚠ ショートカット : 無い → 作る (このユーザーのフォルダー。UAC は出ない)|1' {
    $r = Get-Rows $scMissing -CommandName 'rufus'
    "$($r[6].Text)|$($r[7].Text)|$(@($r | Where-Object { $_.Warn }).Count)"
}
Test-Case '指す先が違えば作り直すと出す' '⚠ ショートカット : 指す先が今の exe と違う → 作り直す' { (Get-Rows $scStale -CommandName 'rufus')[7].Text }
Test-Case 'exe が見つからなければ作れないと出す' '⚠ ショートカット : exe が見つからないので作れない' { (Get-Rows $scNoExe -CommandName 'rufus')[7].Text }
function Get-StoreRows { param($State) @(Format-WingetAppState -State $State -DisplayName 'LINE' -PackageId $StoreId -CommandName '' -SourceName 'msstore') }
Test-Case 'msstore の source でも見出しの字は同じ (runner が見出しとして探す字)' "LINE (winget の $StoreId。版は固定しない)" { (Get-StoreRows $missing)[0].Text }
Test-Case 'msstore の source なら、見出しの次に source の行を足す' '  source         : msstore (Microsoft Store)' { (Get-StoreRows $missing)[1].Text }
Test-Case 'msstore の source の行の後ろは、winget の一覧の行と入っているかの行' '4 1 True' {
    $r = Get-StoreRows $missing
    "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count) $($r[2].Text -eq '  winget の一覧   : 無い')"
}
Test-Case '既定の winget の source では source の行を出さない' '0' { @(Get-Rows $installed | Where-Object { $_.Text -like '*source*' }).Count }

# Format-WingetAppUnverifiedNote: 確かめられないときの ※ の行 (その source を名指しした winget list を出す)
Test-Case '確かめられないときの ※ の行は、その source の winget list を打つ形を出す' 'True True' {
    $n = Format-WingetAppUnverifiedNote -PackageId $Id -SourceName 'winget'
    "$($n.StartsWith('※ ')) $($n.Contains("winget list --id $Id --exact --source winget を打って"))"
}
Test-Case 'msstore の source なら、source が使えない PC のことも添える' 'True True' {
    $n = Format-WingetAppUnverifiedNote -PackageId $StoreId -SourceName 'msstore'
    "$($n.Contains("winget list --id $StoreId --exact --source msstore を打って")) $($n.Contains('winget source list'))"
}
Test-Case '既定の winget の source では source の話を添えない' 'False' { (Format-WingetAppUnverifiedNote -PackageId $Id -SourceName 'winget').Contains('winget source list') }

# Format-WingetAppShortcutClosing: 締めの行 (runner は「→ <手で打つ形> で揃える」を読む。exe が無ければ「→ ※ の手順で直す」と ※ の行)
$rufusSelf = 'Install-WingetApp -Id Rufus.Rufus -Command rufus -Shortcut Rufus'
function Get-Closing { param($State) @(Format-WingetAppShortcutClosing -Shortcut $State.Shortcut -DisplayName 'Rufus' -Self $rufusSelf -PackageId 'Rufus.Rufus' -CommandName 'rufus') }
Test-Case '締め: ショートカットが無ければ「→ <手で打つ形> で揃える」' "⚠️ Rufus のスタートメニューのショートカットが無い → $rufusSelf で揃える ⚠️" { Get-Closing $scMissing }
Test-Case '締め: 指す先が違っても「で揃える」' 'True' { @(Get-Closing $scStale)[0].Contains("→ $rufusSelf で揃える") }
Test-Case '締め: exe が無ければ「→ ※ の手順で直す」と段の印の付いた ※ の行' 'True True 2' {
    $c = @(Get-Closing $scNoExe)
    "$($c[0].Contains('→ ※ の手順で直す')) $($c[1].StartsWith('※ [段 1: コマンド] ')) $($c.Count)"
}

# 本体の入口: Linux の pwsh には winget が無いので「確かめられない」の 2 になる (入れにいかない)。子の PATH は空にする
# (WSL の PATH には Windows の winget.exe があり、名前が違っても本物を呼ばないように)
foreach ($flag in @('-Check', '-IfMissing')) {
    Test-Case "入口: $flag は winget が無ければ終了コード 2 で、入れにいかない" '2 True False' {
        $pwsh = (Get-Process -Id $PID).Path
        $savedPath = $env:PATH
        try {
            $env:PATH = ''
            $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-WingetApp.ps1') -Id $Id -Name 'Everything' $flag 2>&1 | ForEach-Object { "$_" })
            $code = $LASTEXITCODE
        } finally {
            $env:PATH = $savedPath
        }
        $text = $out -join "`n"
        "$code $($text -like '*確かめられない*') $($text -like '*winget install*')"
    }
}
Test-Case '入口: -Shortcut だけで -Command が無ければ終了コード 2 で、渡し方を出す' '2 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-WingetApp.ps1') -Id 'Rufus.Rufus' -Shortcut 'Rufus' -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*-Shortcut には -Command も渡す*')"
}
Test-Case '入口: -Id が無ければ終了コード 2 で、渡し方を出す' '2 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-WingetApp.ps1') -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*-Id に winget のパッケージの ID を渡す*')"
}
Test-Case '入口: -Source に知らない名前を渡せば終了コード 2 で、渡し方を出す (winget を打たない)' '2 True False' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-WingetApp.ps1') -Id $StoreId -Source 'store' -Check 2>&1 | ForEach-Object { "$_" })
    $text = $out -join "`n"
    "$LASTEXITCODE $($text -like '*-Source には winget か msstore を渡す*') $($text -like '*winget の一覧*')"
}
Test-Case '入口: -Source msstore も、winget が無ければ終了コード 2 で入れにいかない' '2 True False' {
    $pwsh = (Get-Process -Id $PID).Path
    $savedPath = $env:PATH
    try {
        $env:PATH = ''
        $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-WingetApp.ps1') -Id $StoreId -Name 'LINE' -Source 'msstore' -IfMissing 2>&1 | ForEach-Object { "$_" })
        $code = $LASTEXITCODE
    } finally {
        $env:PATH = $savedPath
    }
    $text = $out -join "`n"
    "$code $($text -like '*source         : msstore*') $($text -like '*winget install*')"
}

# ---------------------------------------------------------------------------
# Invoke-InstallWingetApp の流れ。winget に触る関数を偽物に差し替えて、打つ winget と、
# 失敗したときの扱いを確かめる。ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

function Invoke-Winget {
    param([string[]]$Arguments)
    $script:Calls.Add($Arguments[0])
    $script:LastArgs = $Arguments -join ' '
    [pscustomobject]@{ ExitCode = $script:WingetCode; Lines = @() }
}
function Get-WingetAppState {
    param([string]$PackageId, [string]$CommandName, [string]$ShortcutName = '', [string]$SourceName = 'winget')
    $script:Asked.Add("$PackageId|$CommandName")
    $script:AskedSources.Add($SourceName)
    $script:States.Dequeue()
}
function Set-WingetAppShortcut {
    param([string]$LinkPath, [string]$ExePath, [string]$Description)
    $script:Calls.Add('shortcut')
    $script:LastShortcut = "$LinkPath|$ExePath|$Description"
}

# 1 回ぶんの流れを走らせ、打った winget・画面の行・終了コードを返す。
# $States は Get-WingetAppState が返す順 (入れる前と、入れた後に読み直したもの)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [int]$WingetCode = 0, [string]$CommandName = '', [string]$ShortcutName = '', [string]$DisplayName = 'Everything', [string]$PackageId = $Id, [string]$SourceName = 'winget')
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:Asked = [System.Collections.Generic.List[string]]::new()
    $script:AskedSources = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:WingetCode = $WingetCode
    $out = @(Invoke-InstallWingetApp -PackageId $PackageId -SourceName $SourceName -DisplayName $DisplayName -CommandName $CommandName -ShortcutName $ShortcutName -Check:$Check 6>&1)
    [pscustomobject]@{
        Calls = ($script:Calls -join ' ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}

Test-Case '-Check は入っていれば 0 で、winget install を打たない' '0 []' { $r = Invoke-Flow -States @($installed) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case '-Check は入っていなければ 3 で、winget install を打たない' '3 []' { $r = Invoke-Flow -States @($missing) -Check; "$($r.Code) [$($r.Calls)]" }
Test-Case '入っていれば何も打たずに 0 (winget 以外で入れたものも入れ直さない)' '0 []' { $r = Invoke-Flow -States @($installed); "$($r.Code) [$($r.Calls)]" }
Test-Case 'PATH でコマンドが引ければ何も打たずに 0' '0 []' { $r = Invoke-Flow -States @($onPath) -CommandName 'op'; "$($r.Code) [$($r.Calls)]" }
Test-Case '確かめられなければ何も打たずに 2' '2 []' { $r = Invoke-Flow -States @($unknown); "$($r.Code) [$($r.Calls)]" }
Test-Case '入っていなければ install して 0 (UAC を先に知らせる)' '0 [install] True' { $r = Invoke-Flow -States @($missing, $installed); "$($r.Code) [$($r.Calls)] $($r.Text -like '*UAC の確認が出る*')" }
Test-Case 'install が落ちて入らなければ 1 で、打ち直し方を出す' '1 [install] True' { $r = Invoke-Flow -States @($missing, $missing) -WingetCode 1; "$($r.Code) [$($r.Calls)] $($r.Text -like '*Install-WingetApp -Id voidtools.Everything を打ち直す*')" }
Test-Case 'install には ID の引数をそのまま渡す' (@(Get-WingetAppInstallArguments -PackageId $Id) -join ' ') { $script:LastArgs = $null; $null = Invoke-Flow -States @($missing, $installed); $script:LastArgs }
Test-Case '読むのは渡した ID とコマンド (入れる前と後の 2 回)' "$Id|op $Id|op" { $null = Invoke-Flow -States @($missing, $installed) -CommandName 'op'; $script:Asked -join ' ' }
Test-Case 'コマンドを渡したときの打ち直し方には -Command も添える' 'True' { $r = Invoke-Flow -States @($missing, $missing) -WingetCode 1 -CommandName 'op'; $r.Text -like "*Install-WingetApp -Id $Id -Command op を打ち直す*" }

# 締めの行 (最後の行)。runner は「→ Install-WingetApp -Id <ID> で入れる」を読む
function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }

# スタートメニューのショートカット (Rufus)
function Invoke-RufusFlow { param([object[]]$States, [switch]$Check, [int]$WingetCode = 0) Invoke-Flow -States $States -Check:$Check -WingetCode $WingetCode -CommandName 'rufus' -ShortcutName 'Rufus' -DisplayName 'Rufus' -PackageId 'Rufus.Rufus' }
Test-Case 'ショートカット: 揃っていれば何も打たずに 0' '0 []' { $r = Invoke-RufusFlow -States @($scOk); "$($r.Code) [$($r.Calls)]" }
Test-Case 'ショートカット: -Check で無ければ 1 で、書かずに「→ <手で打つ形> で揃える」で締める' "1 [] ⚠️ Rufus のスタートメニューのショートカットが無い → $rufusSelf で揃える ⚠️" {
    $r = Invoke-RufusFlow -States @($scMissing) -Check
    "$($r.Code) [$($r.Calls)] $(Get-LastLine $r.Text)"
}
Test-Case 'ショートカット: 付けずに打てば、winget を打たずに exe へ向けて書き、読み直して 0' "0 [shortcut] $RufusLnk|$RufusExe|Rufus True" {
    $r = Invoke-RufusFlow -States @($scStale, $scOk)
    "$($r.Code) [$($r.Calls)] $script:LastShortcut $((Get-LastLine $r.Text).StartsWith('ショートカットを作った'))"
}
Test-Case 'ショートカット: 書いても揃わなければ 1 で、打ち直し方を出す' '1 [shortcut] True' {
    $r = Invoke-RufusFlow -States @($scMissing, $scMissing)
    "$($r.Code) [$($r.Calls)] $($r.Text -like "*$rufusSelf を打ち直す*")"
}
Test-Case 'ショートカット: exe が見つからなければ書かずに 1 で、※ の行で締める' '1 [] True' {
    $r = Invoke-RufusFlow -States @($scNoExe)
    "$($r.Code) [$($r.Calls)] $((Get-LastLine $r.Text).StartsWith('※ [段 1: コマンド] '))"
}
Test-Case 'ショートカット: 入っていなければ入れてから書き、0 で「入った」' '0 [install shortcut] 入った' {
    $r = Invoke-RufusFlow -States @($scAppMissing, $scMissing, $scOk)
    "$($r.Code) [$($r.Calls)] $(Get-LastLine $r.Text)"
}
Test-Case 'ショートカット: -Check で入っていなければ 3 で、-Shortcut も添えた形で入れると出す' "3 [] True" {
    $r = Invoke-RufusFlow -States @($scAppMissing) -Check
    "$($r.Code) [$($r.Calls)] $((Get-LastLine $r.Text).Contains("→ $rufusSelf で入れる"))"
}
Test-Case '締め: 入っていれば「入っている」' '入っている' { $r = Invoke-Flow -States @($installed) -Check; Get-LastLine $r.Text }
Test-Case '締め: 入れて入れば「入った」' '入った' { $r = Invoke-Flow -States @($missing, $installed); Get-LastLine $r.Text }
Test-Case '締め: -Check で入っていなければ FE0F 付きの ⚠️ で始まり、Install-WingetApp -Id <ID> で入れると出す' 'True True' {
    $r = Invoke-Flow -States @($missing) -Check
    $last = Get-LastLine $r.Text
    "$($last.StartsWith("$([char]0x26A0)$([char]0xFE0F) ", [System.StringComparison]::Ordinal)) $($last.Contains("→ Install-WingetApp -Id $Id で入れる"))"
}
Test-Case '締め: 確かめられなければ「→ ※ の手順で直す」と ※ の行' 'True True' {
    $r = Invoke-Flow -States @($unknown) -Check
    $lines = @($r.Text -split "`n")
    "$(@($lines | Where-Object { $_.Contains('→ ※ の手順で直す') }).Count -eq 1) $($lines[-1].StartsWith('※ '))"
}

# msstore の source のアプリ (LINE)。読むときも入れるときも、渡した source を使う
function Invoke-StoreFlow { param([object[]]$States, [switch]$Check, [int]$WingetCode = 0) Invoke-Flow -States $States -Check:$Check -WingetCode $WingetCode -DisplayName 'LINE' -PackageId $StoreId -SourceName 'msstore' }
Test-Case 'msstore: 入っていなければ msstore の source から入れて 0' "0 [install] install --id $StoreId --exact --source msstore --accept-source-agreements --accept-package-agreements --disable-interactivity" {
    $script:LastArgs = $null
    $r = Invoke-StoreFlow -States @($missing, $installed)
    "$($r.Code) [$($r.Calls)] $script:LastArgs"
}
Test-Case 'msstore: 読むときも source を渡す (入れる前と後の 2 回)' 'msstore msstore' { $null = Invoke-StoreFlow -States @($missing, $installed); $script:AskedSources -join ' ' }
Test-Case 'msstore: 入っていれば何も打たずに 0' '0 []' { $r = Invoke-StoreFlow -States @($installed); "$($r.Code) [$($r.Calls)]" }
Test-Case 'msstore: -Check で入っていなければ 3 で、-Source も添えた形で入れると出す' '3 True' {
    $r = Invoke-StoreFlow -States @($missing) -Check
    "$($r.Code) $((Get-LastLine $r.Text).Contains("→ Install-WingetApp -Id $StoreId -Source msstore で入れる"))"
}
Test-Case 'msstore: 入らなければ 1 で、-Source も添えた打ち直し方を出す' '1 True' {
    $r = Invoke-StoreFlow -States @($missing, $missing) -WingetCode 1
    "$($r.Code) $($r.Text -like "*Install-WingetApp -Id $StoreId -Source msstore を打ち直す*")"
}
Test-Case 'msstore: 確かめられなければ 2 で、※ の行に msstore の winget list を出す' '2 True' {
    $r = Invoke-StoreFlow -States @($unknown) -Check
    "$($r.Code) $((Get-LastLine $r.Text).Contains("winget list --id $StoreId --exact --source msstore"))"
}
Test-Case '入口: -Source を空で渡せば winget の source として読む' '0 winget' { $r = Invoke-Flow -States @($installed) -SourceName ''; "$($r.Code) $($script:AskedSources -join ' ')" }
Test-Case '入口: -Source の大文字小文字は見ず、小文字にして使う (手で打つ形も)' 'msstore True' {
    $r = Invoke-Flow -States @($missing) -Check -SourceName 'MSStore' -PackageId $StoreId -DisplayName 'LINE'
    "$($script:AskedSources -join ' ') $((Get-LastLine $r.Text).Contains("→ Install-WingetApp -Id $StoreId -Source msstore で入れる"))"
}
Test-Case '入口: 知らない source は読まずに 2 で、渡し方を出す' '2 [] 0 True' {
    $r = Invoke-Flow -States @($installed) -SourceName 'store'
    "$($r.Code) [$($r.Calls)] $($script:AskedSources.Count) $($r.Text -like '*-Source には winget か msstore を渡す*')"
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
