# win/nerd-font/Install-NerdFont.ps1 のうち、副作用の無い関数と流れのテスト。Pester は使わない。
# 落とす・レジストリとファイルに触る部分は、実機で -Check と本番を打って確かめる (win/README.md の「Nerd Font」)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -File win/nerd-font/Install-NerdFont.Tests.ps1
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# dot-source すると関数だけを読み、本体は走らない (Install-NerdFont.ps1 の末尾)
. (Join-Path $PSScriptRoot 'Install-NerdFont.ps1')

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

$V = '3.5.1'
$release = (Get-NerdFontReleases)[$V]
$FontDir = 'C:\Users\u\AppData\Local\Microsoft\Windows\Fonts'

# Get-NerdFontReleases: 表の形 (既定の版の行があり、4 つの字体と 64 字の 16 進の SHA-256)
Test-Case '既定の版 (param の -Version) が表にある' 'True' {
    $text = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'Install-NerdFont.ps1') -Raw
    $m = [regex]::Match($text, "\[string\]\`$Version = '([^']+)'")
    $m.Success -and (Get-NerdFontReleases).Contains($m.Groups[1].Value)
}
Test-Case '4 つの字体 (Regular・Bold・Italic・BoldItalic) と名前' 'MesloLGMNerdFont-Regular.ttf=MesloLGM Nerd Font Regular MesloLGMNerdFont-Bold.ttf=MesloLGM Nerd Font Bold MesloLGMNerdFont-Italic.ttf=MesloLGM Nerd Font Italic MesloLGMNerdFont-BoldItalic.ttf=MesloLGM Nerd Font Bold Italic' {
    @($release.Fonts | ForEach-Object { "$($_.File)=$($_.Name)" })
}
Test-Case 'SHA-256 は 64 字の小文字の 16 進' 'True' {
    $all = @($release.Zip) + @($release.Fonts | ForEach-Object { $_.Sha256 })
    @($all | Where-Object { $_ -cnotmatch '^[0-9a-f]{64}$' }).Count -eq 0 -and $all.Count -eq 5
}

# Get-NerdFontDownloadUrl・Get-NerdFontValueName・Test-NerdFontHashMatch・Resolve-NerdFontPath
Test-Case 'Release の Meslo.zip の URL' 'https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/Meslo.zip' { Get-NerdFontDownloadUrl -Version $V }
Test-Case '登録の値の名前は「<名前> (TrueType)」' 'MesloLGM Nerd Font Regular (TrueType)' { Get-NerdFontValueName -FullName 'MesloLGM Nerd Font Regular' }
Test-Case 'SHA-256 は大文字小文字を問わずに比べる' 'True False False' {
    (Test-NerdFontHashMatch -Expected 'ab12' -Actual 'AB12'), (Test-NerdFontHashMatch -Expected 'ab12' -Actual 'ab13'), (Test-NerdFontHashMatch -Expected 'ab12' -Actual '')
}
Test-Case '登録の中身がフルパスならそのまま' 'C:\x\a.ttf' { Resolve-NerdFontPath -Data 'C:\x\a.ttf' -FontDir $FontDir }
Test-Case '登録の中身が名前だけなら FontDir の下' "$FontDir\a.ttf" { Resolve-NerdFontPath -Data 'a.ttf' -FontDir "$FontDir\" }

# Get-NerdFontStates: 字体ごとの状態
$regular = Get-NerdFontValueName -FullName 'MesloLGM Nerd Font Regular'
$bold = Get-NerdFontValueName -FullName 'MesloLGM Nerd Font Bold'
$italic = Get-NerdFontValueName -FullName 'MesloLGM Nerd Font Italic'
$boldItalic = Get-NerdFontValueName -FullName 'MesloLGM Nerd Font Bold Italic'
function Get-UserAll { @{ $regular = "$FontDir\MesloLGMNerdFont-Regular.ttf"; $bold = "$FontDir\MesloLGMNerdFont-Bold.ttf"; $italic = "$FontDir\MesloLGMNerdFont-Italic.ttf"; $boldItalic = "$FontDir\MesloLGMNerdFont-BoldItalic.ttf" } }
function Get-States {
    param([hashtable]$User = @{}, [hashtable]$Machine = @{}, [scriptblock]$Exists = { param($p) $true })
    @(Get-NerdFontStates -Fonts $release.Fonts -UserValues $User -MachineValues $Machine -FontDir $FontDir -Exists $Exists)
}
Test-Case 'どの登録も無ければ全部 Missing' 'Missing Missing Missing Missing' { @(Get-States | ForEach-Object { $_.Status }) }
Test-Case 'このユーザーの登録とファイルがあれば User' 'User User User User' { @(Get-States -User (Get-UserAll) | ForEach-Object { $_.Status }) }
Test-Case 'このユーザーの登録があってもファイルが無ければ Broken' 'Broken User User User' {
    @(Get-States -User (Get-UserAll) -Exists { param($p) $p -notlike '*-Regular.ttf' } | ForEach-Object { $_.Status })
}
Test-Case 'すべてのユーザーの登録 (C:\Windows\Fonts) があれば Machine' 'Machine Missing Missing Missing' {
    @(Get-States -Machine @{ $regular = 'MesloLGMNerdFont-Regular.ttf' } | ForEach-Object { $_.Status })
}
Test-Case 'このユーザーの登録が壊れていても、すべてのユーザーの登録があれば Machine' 'Machine' {
    (Get-States -User @{ $regular = 'C:\gone.ttf' } -Machine @{ $regular = 'MesloLGMNerdFont-Regular.ttf' } -Exists { param($p) $false })[0].Status
}

# Get-NerdFontExitCode・Select-NerdFontMissing
Test-Case '全部 User か Machine なら 0' 0 { Get-NerdFontExitCode -States (Get-States -User (Get-UserAll)) }
Test-Case '1 つでも入っていなければ 3' 3 { Get-NerdFontExitCode -States (Get-States -Machine @{ $regular = 'x.ttf' }) }
Test-Case '入れるのは入っていない字体だけ' 'MesloLGMNerdFont-Bold.ttf MesloLGMNerdFont-Italic.ttf MesloLGMNerdFont-BoldItalic.ttf' {
    @(Select-NerdFontMissing -States (Get-States -Machine @{ $regular = 'x.ttf' }) | ForEach-Object { $_.File })
}

# Format-NerdFontState: 状態の表の行
function Get-Rows { param($States) @(Format-NerdFontState -States $States -Version $V) }
Test-Case '見出しは字体の名前と固定した版 (runner が見出しとして探す字)' 'MesloLGM Nerd Font (Nerd Fonts の Meslo.zip。v3.5.1 に固定)' { (Get-Rows (Get-States))[0].Text }
Test-Case '入っていれば 5 行で、⚠ は無い' '5 0' { $r = Get-Rows (Get-States -User (Get-UserAll)); "$($r.Count) $(@($r | Where-Object { $_.Warn }).Count)" }
Test-Case 'このユーザーの行は置いた場所' "  MesloLGM Nerd Font Regular      : このユーザー ($FontDir\MesloLGMNerdFont-Regular.ttf)" { (Get-Rows (Get-States -User (Get-UserAll)))[1].Text }
Test-Case '入っていなければ ⚠ を付けて入れると出す' '⚠ MesloLGM Nerd Font Bold Italic  : 入っていない → このユーザーに入れる (UAC の確認は出ない)' { (Get-Rows (Get-States))[4].Text }
Test-Case 'ファイルが無ければ ⚠ を付けて入れ直すと出す' "⚠ MesloLGM Nerd Font Regular      : 登録はあるがファイルが無い ($FontDir\MesloLGMNerdFont-Regular.ttf) → 入れ直す" {
    (Get-Rows (Get-States -User (Get-UserAll) -Exists { param($p) $false }))[1].Text
}

# 本体の入口: Linux の pwsh にはレジストリが無いので「入っていない」の 3 になる (-Check だけを流す。付けずに流すと本物を落としに行くため)
Test-Case '入口: -Check はレジストリが読めなければ入っていない扱いで、終了コード 3' '3 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-NerdFont.ps1') -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*→ Install-NerdFont で入れる*')"
}
Test-Case '入口: 表に無い版は終了コード 2 で、表の版を出す' '2 True' {
    $pwsh = (Get-Process -Id $PID).Path
    $out = @(& $pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Install-NerdFont.ps1') -Version '0.0.1' -Check 2>&1 | ForEach-Object { "$_" })
    "$LASTEXITCODE $(($out -join "`n") -like '*表にある版 (3.5.1)*')"
}

# ---------------------------------------------------------------------------
# Invoke-InstallNerdFont の流れ。Windows に触る関数を偽物に差し替えて、落とす・確かめる・置くの順と、
# 失敗したときの扱いを確かめる。ここより後ろでは本物の関数は使えない
# ---------------------------------------------------------------------------

$WorkDir = Join-Path ([IO.Path]::GetTempPath()) "nerd-font-test-$PID"
function Get-NerdFontState { param([object[]]$Fonts, [string]$FontDir) $script:States.Dequeue() }
function Invoke-NerdFontDownload { param([string]$Url, [string]$OutFile) $script:Calls.Add("download $Url"); if ($script:DownloadFails) { throw 'offline' } }
function Get-NerdFontFileHash {
    param([string]$Path)
    if ($Path -like '*.zip.download-*') { return $script:ZipHash }
    $leaf = $Path.Split([char[]]@('\', '/'))[-1]
    @($release.Fonts | Where-Object { $_.File -eq $leaf } | ForEach-Object { $_.Sha256 })[0]
}
function Expand-NerdFontEntry { param([string]$Zip, [string]$Entry, [string]$OutDir) $script:Calls.Add("expand $Entry"); "$OutDir\$Entry" }
function Install-NerdFontFile { param([string]$Source, [string]$Destination, [string]$ValueName, [string]$RegistryPath) $script:Calls.Add("install $ValueName") }
function Register-NerdFontSession { param([string[]]$Paths) $script:Calls.Add("session $($Paths.Count)"); $true }

# 1 回ぶんの流れを走らせ、したこと・画面の行・終了コードを返す。$States は Get-NerdFontState が返す順 (入れる前と、入れた後に読み直したもの)
function Invoke-Flow {
    param([object[]]$States, [switch]$Check, [string]$ZipHash = $release.Zip, [switch]$DownloadFails)
    $script:Calls = [System.Collections.Generic.List[string]]::new()
    $script:States = [System.Collections.Generic.Queue[object]]::new()
    foreach ($s in $States) { $script:States.Enqueue($s) }
    $script:ZipHash = $ZipHash
    $script:DownloadFails = [bool]$DownloadFails
    $out = @(Invoke-InstallNerdFont -Version $V -Check:$Check -FontDir $FontDir -WorkDir $WorkDir 6>&1)
    [pscustomobject]@{
        Calls = ($script:Calls -join ', ')
        Text  = (@($out | Where-Object { $_ -isnot [int] } | ForEach-Object { "$_" }) -join "`n")
        Code  = @($out | Where-Object { $_ -is [int] })[-1]
    }
}

$none = Get-States
$all = Get-States -User (Get-UserAll)
$regularOnly = Get-States -Machine @{ $regular = 'MesloLGMNerdFont-Regular.ttf' }
try {
    Test-Case '-Check は入っていれば 0 で、何も落とさない' '0 []' { $r = Invoke-Flow -States @(, $all) -Check; "$($r.Code) [$($r.Calls)]" }
    Test-Case '-Check は入っていなければ 3 で、何も落とさない' '3 []' { $r = Invoke-Flow -States @(, $none) -Check; "$($r.Code) [$($r.Calls)]" }
    Test-Case '入っていれば何も落とさずに 0' '0 []' { $r = Invoke-Flow -States @(, $all); "$($r.Code) [$($r.Calls)]" }
    Test-Case '入っていなければ落として確かめ、4 つを入れて読み込ませる' "0 [download https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/Meslo.zip, expand MesloLGMNerdFont-Regular.ttf, install $regular, expand MesloLGMNerdFont-Bold.ttf, install $bold, expand MesloLGMNerdFont-Italic.ttf, install $italic, expand MesloLGMNerdFont-BoldItalic.ttf, install $boldItalic, session 4]" {
        $r = Invoke-Flow -States @($none, $all); "$($r.Code) [$($r.Calls)]"
    }
    Test-Case 'すべてのユーザーに入っている字体は入れない' 3 { $r = Invoke-Flow -States @($regularOnly, $all); @($r.Calls -split ', ' | Where-Object { $_ -like 'install *' }).Count }
    Test-Case 'zip の SHA-256 が合わなければ何も入れずに 1' '1 [download https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/Meslo.zip] True' {
        $r = Invoke-Flow -States @($none, $none) -ZipHash ('0' * 64); "$($r.Code) [$($r.Calls)] $($r.Text -like '*SHA-256 が固定した値と合わないので入れない*')"
    }
    Test-Case '落とせなければ何も入れずに 1' '1 True' { $r = Invoke-Flow -States @($none, $none) -DownloadFails; "$($r.Code) $($r.Text -like '*落とせなかった: offline*')" }
    Test-Case '入れても読み直して入っていなければ 1 で、打ち直し方を出す' '1 True' { $r = Invoke-Flow -States @($none, $none); "$($r.Code) $($r.Text -like '*Install-NerdFont を打ち直す*')" }

    # 締めの行 (最後の行)。runner は終了コードと見出しを読む
    function Get-LastLine { param([string]$Text) @($Text -split "`n")[-1] }
    Test-Case '締め: 入っていれば「入っている」' '入っている' { $r = Invoke-Flow -States @(, $all) -Check; Get-LastLine $r.Text }
    Test-Case '締め: 入れて入れば「入った」で、Windows Terminal を開き直すと出す' '入った True' { $r = Invoke-Flow -States @($none, $all); "$(Get-LastLine $r.Text) $($r.Text -like '*Windows Terminal を開き直すと使える*')" }
    Test-Case '締め: -Check で入っていなければ FE0F 付きの ⚠️ で始まり、Install-NerdFont で入れると出す' 'True True' {
        $r = Invoke-Flow -States @(, $none) -Check
        $last = Get-LastLine $r.Text
        "$($last.StartsWith("$([char]0x26A0)$([char]0xFE0F) ", [System.StringComparison]::Ordinal)) $($last.Contains('→ Install-NerdFont で入れる'))"
    }
} finally {
    Remove-Item -LiteralPath $WorkDir -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
