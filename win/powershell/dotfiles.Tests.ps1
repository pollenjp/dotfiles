# win/powershell/dotfiles.ps1 の runner の関数 (dotfiles・ConvertTo-DotfilesRunnerArgs) と、略語の展開 (略語の表・判定の関数・
# PSReadLine の割り当て) と、Vi モード (EditMode・挿入モードの bash に似たキー・モードの印) のテスト。Pester は使わない。
# dotfiles 関数は cargo を打つので、HOME を一時ディレクトリにした子の pwsh で、cargo を関数の偽物に替えて流す (本物の cargo も
# ホームの clone も触らない)。略語と Vi モードの割り当ても子の pwsh で確かめる (このテストの PowerShell の PSReadLine には触らない)。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない。ghq と fzf も渡すと、cdrepo を本物の ghq・fzf でも流す):
#   nix shell nixpkgs#powershell nixpkgs#ghq nixpkgs#fzf -c pwsh -NoProfile -File win/powershell/dotfiles.Tests.ps1
#
# ## 確かめること
#
#   - 始まりの場所: 対話の起動 (引数なしか、-NoLogo・-NoExit・-Login・-Interactive などの値を取らないスイッチだけ) で、ConsoleHost・
#     標準入力を受けていない・今の場所が FileSystem の System32 (大文字小文字と末尾の区切りを問わない) のときだけ $HOME へ移す。
#     -Command・-c・-File・-f・-EncodedCommand・-ec・script のパス・-NonInteractive では移さない。子の pwsh -Command で読んでも移らない
#   - PowerShell が配列にした `--steps files,ntn` (`--steps=files,ntn` も) を、runner には , でつないだ 1 つの引数で渡す
#   - clone に launcher (win/powershell/Invoke-DotfilesRunner.ps1) があれば、clone と引数を渡して呼び、$LASTEXITCODE は launcher のもの
#     (cargo は自分で打たない。今いる場所は動かない)
#   - launcher の無い古い clone では、dotfiles は win/runner に入って cargo run --quiet --release --locked -- <引数> を打ち、終わったら元の場所に戻る
#   - clone に runner が無ければ、知らせて $LASTEXITCODE を 2 にする (cargo は打たない)
#   - dotfiles --self-update は、clone の中の Invoke-DotfilesSelfUpdate.ps1 に後ろの引数を 1 つずつの文字列で (配列は , でつないで) 渡し、
#     $LASTEXITCODE はその終了コードにする (cargo は自分で打たない)。script が無ければ知らせて 2。--self-update が最初の引数でなければ runner に渡す
#     (script の中身は Invoke-DotfilesSelfUpdate.Tests.ps1)
#   - 略語は、カーソルの直前で終わる語がコマンドの位置 (行頭・| ; && || の後・( $( @( { の中・= の右・2 行目・文字列の中の $( ))
#     にあり、表にあるときだけ広げる。引数・パラメーター・引用符の中・& と . の後・長い語・長い略語の途中・大文字小文字の違い・
#     ` を挟んだ語・変数・コメント・--% の後・function の名前・ハッシュテーブルのキー・switch の節・enum と class のメンバー・
#     リダイレクトの先・カーソルが語の後ろの空白の後や後ろの語の上・カーソルが行の外・空の行では広げない
#   - 中身の頭がキーワードの略語 (e の exit) は、広げた後もキーワードとして読まれる所 (文の頭) でだけ広げ、| && || の後と ( の中
#     (exit がコマンドの名前として読まれる) では広げない
#   - 略語の表は大文字小文字を区別し、中身は e・c・cs … codex-selector の function と同じ (function は「表の中身 @args」、
#     e は exit)。1 つのコマンドに @args を渡すだけの function はどれも表にある
#   - PSReadLine を読み込んでいない PowerShell (script・CI) で読んでも PSReadLine を読み込まない。読み込んだ PowerShell では EditMode を
#     Vi にし、挿入モードの Space ; | & ) を「広げてから字を入れる」、Enter を「広げてから実行する」、Ctrl+Spacebar・Ctrl+@・Shift+Spacebar を
#     「広げずに空白を入れる」に割り当て (Shift+Spacebar は Spacebar と別のキー)、> と < には割り当てない
#   - 挿入モードの Alt+f・Alt+b・Ctrl+w・Alt+d・Ctrl+a・Ctrl+e・Ctrl+k・Ctrl+u を ForwardWord・BackwardWord・UnixWordRubout・KillWord・
#     BeginningOfLine・EndOfLine・KillLine・BackwardKillInput (2.2.0 より前の PSReadLine は BackwardKillLine) に割り当てる。Vi の既定から
#     替わるのは、このキーと略語のキーだけ (コマンドモードは替えない)。WordDelimiters は替えない
#   - モードの印: コマンドモードに入るとカーソルをブロックに、挿入モードに入ると縦棒にする列を書く。端末に向いた PowerShell で読むと縦棒にし
#     (Linux で script の擬似端末の下で見る)、出力をパイプで受けるなら何も書かない。先に置かれた handler (starship の init) を包まず、
#     読み直しても handler は入れ子にならない
#   - cdrepo: ghq か fzf が無ければ、fish・bash の cdrepo と同じ文を出して $LASTEXITCODE を 1 にし、移らない (ghq が無ければ fzf も確かめない)。
#     ghq list を fzf に渡し、fzf には fish・bash の cdrepo と同じ引数 (-1 +m) を渡す。fzf が 0 で選んだ行を返したときだけ ghq root の下の
#     その repo へ移る (ghq list の / 区切りのまま)。fzf が 0 でない (選ばずに抜けた 130)・空を返した・ghq root が落ちたら移らない。
#     ghq と fzf を呼ぶ間だけ [Console]::OutputEncoding と global の $OutputEncoding を BOM の無い UTF-8 にし、終わったらどちらも元に戻す
#     (移らずに抜けるときも)。ghq と fzf が PATH にあれば、本物でも 1 回流す (ASCII でない名前の repo が 1 つの ghq の root で、
#     fzf -1 が選ぶ画面を出さずに返す形)
#   - ssh の Host の一覧: <家>/.ssh/config から Include を辿る (相対パスは入れ子の中でも <家>/.ssh から、~ と絶対パス、1 行に並べた語、
#     どの段のワイルドカードも広げてパスの順に読む。glob と同じく * は名前の頭の . に当てない)。Match の中の Include も辿り、輪になる
#     Include で止まらず、16 段より深くは辿らない。Include の 1 語を広げるところで落ちても (5.1 の .NET の使えない字)、ほかの行は読む。
#     Host の行の名前を出てくる順に出し、* ? ! を含む名前・- で始まる名前・空白を含む名前・空の名前は出さず、同じ名前は最初の 1 つにする
#     (大文字小文字だけ違う名前は別に出す。ssh は Host の照合で大文字小文字を区別する)。名前を見つけたファイルも持つ。キーワードの
#     大文字小文字・= の形・"…" の囲み・行末のコメントを読む。config が無い・読めない (ディレクトリ)・家が空 (今の場所の .ssh/config を
#     読まない) なら何も出さず、落ちない
#   - ssh・scp・sftp の Host の補完の候補: 打ちかけの語 (user@ の後ろ。引用符で始めた語は引用符を外す) で大文字小文字を問わずに前方一致で
#     絞り、打った字と大文字小文字まで合う名前を先に、その中は名前の順 (大文字小文字を問わない。同じなら序数) に並べ、user@ を残す。
#     ssh は宛先 (オプションの後の最初の語) と -J の値、sftp は 1 つ目のオペランドと -J の値に、名前だけを出す。scp はどのオペランドにも
#     host: の形と手元のファイルの補完を並べ (語の : / \ の後ろに @ があっても user@ と読まない)、-J の値には名前だけを出す。値を取る
#     オプションの値 (-p 22・-vp 22・-p22 の形)・ssh の宛先より後ろ (コマンド)・sftp の 2 つ目のオペランド・打ちかけのオプションには
#     何も出さない (PowerShell のファイルの補完に任せる)。OpenSSH の BSD の getopt のとおり、scp・sftp は最初のオペランドの後ろを
#     オペランドとして、ssh は宛先の後ろでもう一度オプションとして読む (-- の後なら読まない)。値を取るオプションはコマンドごとに違う
#     (ssh の -s はフラグ、sftp の -s は値を取る。scp の -p はフラグ)。PowerShell の引数として打てない字を含む名前は '…' で囲む。
#     一覧の字は user@ と囲みを除いた字 (scp は host:)、説明は名前を見つけたファイル
#   - ssh・scp・sftp (ssh.exe も) の Tab の補完: dotfiles.ps1 を読んだ子の pwsh の TabExpansion2 で、%USERPROFILE% (無ければ $HOME) の
#     .ssh の Host が出る (引用符で始めた語にも)。オプションの値ではファイルの補完に落ちる。.ssh が無ければファイルの補完に落ちる。
#     読み込んだ後に足した Host も出る (読み込むときに読まず、Tab のときに読む)
#   - dotfiles.ps1 は BOM 付きの UTF-8 で、PowerShell 7 にしか無い書き方 (??・?.・三項演算子・&&・||・-AsHashtable・Join-Path の 3 つ目の
#     引数) を使わない (Windows PowerShell 5.1 も読む)。Join-Path の検査は、位置の 3 つ目の引数と -AdditionalChildPath を見つけ、名前を
#     付けた引数とスイッチは数えない
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$dotfiles = Join-Path $PSScriptRoot 'dotfiles.ps1'
. $dotfiles

$script:Failures = 0

# Actual の scriptblock を走らせ、文字列にして Expected と比べる (今の win/*/*.Tests.ps1 と同じ形)
function Test-Case {
    param([string]$Name, $Expected, [scriptblock]$Actual)
    try {
        $got = & $Actual
    } catch {
        $got = "ERROR: $($_.Exception.Message)"
    }
    $e = @($Expected | ForEach-Object { "$_" }) -join ' '
    $a = @($got | ForEach-Object { "$_" }) -join ' '
    if ([string]::Equals($e, $a, [System.StringComparison]::Ordinal)) {
        Write-Host "ok   $Name"
    } else {
        Write-Host "FAIL $Name"
        Write-Host "     expected: [$e]"
        Write-Host "     actual:   [$a]"
        $script:Failures++
    }
}

Test-Case '配列は , でつなぐ' 'check|--steps|files,ntn' { (ConvertTo-DotfilesRunnerArgs -Arguments @('check', '--steps', @('files', 'ntn'))) -join '|' }
Test-Case '--steps= の形の配列も , でつなぐ' 'check|--steps=files,ntn' { (ConvertTo-DotfilesRunnerArgs -Arguments @('check', @('--steps=files', 'ntn'))) -join '|' }
Test-Case '配列でない引数はそのまま' 'apply|--dry-run' { (ConvertTo-DotfilesRunnerArgs -Arguments @('apply', '--dry-run')) -join '|' }
Test-Case '引数が無ければ何も渡さない' 0 { @(ConvertTo-DotfilesRunnerArgs -Arguments @()).Count }

# 始まりの場所: 対話の起動で System32 にいれば $HOME へ移す。判定 (Get-DotfilesStartLocation) は引数で受けるので、ここで直に確かめる
$startRoot = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-tests-" + [Guid]::NewGuid())
$startHome = Join-Path $startRoot 'home'
$startSys = Join-Path $startRoot 'Windows'
$startSys32 = Join-Path $startSys 'System32'
$null = New-Item -ItemType Directory -Force -Path $startHome, $startSys32
function Get-StartCase {
    param(
        [string]$Location = $startSys32,
        [string[]]$Arguments = @(),
        [string]$HostName = 'ConsoleHost',
        [string]$Provider = 'FileSystem',
        [bool]$InputRedirected = $false,
        [string]$HomeDir = $startHome
    )
    $got = Get-DotfilesStartLocation -Location $Location -Provider $Provider -SystemRoot $startSys -Arguments $Arguments `
        -HostName $HostName -InputRedirected $InputRedirected -HomeDir $HomeDir
    if ($got) { "move=$got" } else { 'stay' }
}
try {
    Test-Case '始まりの場所: 引数なしで System32 なら $HOME へ' "move=$startHome" { Get-StartCase }
    Test-Case '始まりの場所: 大文字小文字と末尾の区切りを問わない' "move=$startHome" { Get-StartCase -Location ($startSys32.ToUpperInvariant() + [IO.Path]::DirectorySeparatorChar) }
    Test-Case '始まりの場所: -NoLogo・/NoExit・--login・-Interactive は対話' "move=$startHome" { Get-StartCase -Arguments @('-NoLogo', '/NoExit', '--login', '-Interactive') }
    Test-Case '始まりの場所: -Command は移さない' 'stay' { Get-StartCase -Arguments @('-NoLogo', '-Command', 'Get-Date') }
    Test-Case '始まりの場所: -c は移さない' 'stay' { Get-StartCase -Arguments @('-c', 'Get-Date') }
    Test-Case '始まりの場所: -File は移さない' 'stay' { Get-StartCase -Arguments @('-File', 'hook.ps1') }
    Test-Case '始まりの場所: -f は移さない' 'stay' { Get-StartCase -Arguments @('-f', 'hook.ps1') }
    Test-Case '始まりの場所: -EncodedCommand・-ec は移さない' 'stay stay' { Get-StartCase -Arguments @('-EncodedCommand', 'ZQBjAGgAbwA='); Get-StartCase -Arguments @('-ec', 'ZQBjAGgAbwA=') }
    Test-Case '始まりの場所: script のパス (位置の引数) は移さない' 'stay' { Get-StartCase -Arguments @('hook.ps1') }
    Test-Case '始まりの場所: -NonInteractive は移さない' 'stay' { Get-StartCase -Arguments @('-NonInteractive') }
    Test-Case '始まりの場所: -NoExit -Command も移さない (知らない引数を含む)' 'stay' { Get-StartCase -Arguments @('-NoExit', '-Command', 'Get-Date') }
    Test-Case '始まりの場所: 標準入力を受けていれば移さない' 'stay' { Get-StartCase -InputRedirected $true }
    Test-Case '始まりの場所: ConsoleHost でなければ移さない' 'stay' { Get-StartCase -HostName 'Visual Studio Code Host' }
    Test-Case '始まりの場所: FileSystem でなければ移さない' 'stay' { Get-StartCase -Provider 'Registry' }
    Test-Case '始まりの場所: System32 でなければ移さない' 'stay' { Get-StartCase -Location $startSys }
    Test-Case '始まりの場所: System32 の下は移さない' 'stay' { Get-StartCase -Location (Join-Path $startSys32 'drivers') }
    Test-Case '始まりの場所: $HOME が無ければ移さない' 'stay' { Get-StartCase -HomeDir (Join-Path $startRoot 'missing') }

    # 子の PowerShell (pwsh -Command) で System32 にいて dotfiles.ps1 を読んでも移らない (hook が pwsh -Command で profile を読む形)。
    # Windows は本物の System32 から読む (SystemRoot を替えると Windows PowerShell 5.1 が起動できない)。SystemRoot の無い Linux の pwsh では、
    # 子の SystemRoot を一時ディレクトリにし、その System32 から読む
    $pwshExe = (Get-Process -Id $PID).Path
    $savedSystemRoot = $env:SystemRoot
    try {
        $childSys32 = $startSys32
        if ($env:SystemRoot -and (Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32') -PathType Container)) {
            $childSys32 = (Get-Item -LiteralPath (Join-Path $env:SystemRoot 'System32')).FullName
        } else {
            $env:SystemRoot = $startSys
        }
        # 5.1 は外のコマンドへの引数の " を落とすので、子のコマンドに " を使わない
        $childCmd = "Set-Location -LiteralPath '$childSys32'; . '$dotfiles'; 'after=' + (Get-Location).ProviderPath"
        Test-Case '始まりの場所: pwsh -Command で読んでも移らない' "after=$childSys32" {
            & $pwshExe -NoProfile -NoLogo -NonInteractive -Command $childCmd 2>&1 | ForEach-Object { "$_" } | Where-Object { $_ -clike 'after=*' }
        }
    } finally {
        $env:SystemRoot = $savedSystemRoot
    }
} finally {
    Remove-Item -LiteralPath $startRoot -Recurse -Force -ErrorAction SilentlyContinue
}

# HOME を一時ディレクトリにした子の pwsh で dotfiles を打つ。cargo は打たれた場所と引数を出す偽物の関数。
# Windows PowerShell 5.1 は $HOME を HOMEDRIVE と HOMEPATH から引くので、Windows ではその 2 つも一時ディレクトリにする。子の $HOME が一時ディレクトリで
# なければ、何も流さずに止める (dotfiles は $HOME の下の clone を使い、--self-update はその clone を進めるので、本物の clone に触らない)
function Invoke-Child {
    param([string]$TempHome, [string]$Command)
    $child = Join-Path $TempHome 'child.ps1'
    $body = @(
        'param([string]$Dotfiles, [string]$ExpectedHome)'
        'if ($HOME -ne $ExpectedHome) { "home-mismatch=$HOME"; exit 99 }'
        '. $Dotfiles'
        'function cargo { "cwd=$((Get-Location).Path)"; "args=$($args -join ''|'')" }'
        "Set-Location -LiteralPath `$HOME"
        $Command
        '"after=$((Get-Location).Path)"'
        '"code=$LASTEXITCODE"'
    ) -join "`n"
    Set-Content -LiteralPath $child -Value $body -Encoding utf8
    $saved = @{ HOME = $env:HOME; USERPROFILE = $env:USERPROFILE; HOMEDRIVE = $env:HOMEDRIVE; HOMEPATH = $env:HOMEPATH }
    try {
        $env:HOME = $TempHome
        $env:USERPROFILE = $TempHome
        if ([IO.Path]::DirectorySeparatorChar -eq '\') {
            $drive = ([IO.Path]::GetPathRoot($TempHome)).TrimEnd('\')
            $env:HOMEDRIVE = $drive
            $env:HOMEPATH = $TempHome.Substring($drive.Length)
        }
        $pwsh = (Get-Process -Id $PID).Path
        & $pwsh -NoProfile -NonInteractive -File $child -Dotfiles $dotfiles -ExpectedHome $TempHome 2>&1 | ForEach-Object { "$_" }
    } finally {
        $env:HOME = $saved.HOME
        $env:USERPROFILE = $saved.USERPROFILE
        $env:HOMEDRIVE = $saved.HOMEDRIVE
        $env:HOMEPATH = $saved.HOMEPATH
    }
}

$withRunner = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-tests-" + [Guid]::NewGuid())
$runnerDir = [IO.Path]::Combine($withRunner, 'ghq', 'github.com', 'pollenjp', 'dotfiles', 'win', 'runner')
$null = New-Item -ItemType Directory -Force -Path $runnerDir
Set-Content -LiteralPath (Join-Path $runnerDir 'Cargo.toml') -Value '' -Encoding utf8
$withoutRunner = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-tests-" + [Guid]::NewGuid())
$null = New-Item -ItemType Directory -Force -Path $withoutRunner
try {
    $out = @(Invoke-Child -TempHome $withRunner -Command 'dotfiles check --steps files,ntn')
    Test-Case '子の pwsh の $HOME は一時ディレクトリ (本物の clone に触らない)' $false { [bool]($out | Where-Object { $_ -like 'home-mismatch=*' }) }
    Test-Case 'win/runner に入って cargo を打つ' "cwd=$runnerDir" { $out | Where-Object { $_ -like 'cwd=*' } }
    Test-Case 'cargo run --quiet --release --locked -- に引数を , でつないで渡す' 'args=run|--quiet|--release|--locked|--|check|--steps|files,ntn' { $out | Where-Object { $_ -like 'args=*' } }
    Test-Case '終わったら元の場所に戻る' "after=$withRunner" { $out | Where-Object { $_ -like 'after=*' } }

    $out = @(Invoke-Child -TempHome $withRunner -Command 'dotfiles check --steps=files,ntn')
    Test-Case '--steps= の形も 1 つの引数で渡す' 'args=run|--quiet|--release|--locked|--|check|--steps=files,ntn' { $out | Where-Object { $_ -like 'args=*' } }

    $out = @(Invoke-Child -TempHome $withoutRunner -Command 'dotfiles check')
    Test-Case 'runner が無ければ cargo を打たない' 0 { @($out | Where-Object { $_ -like 'args=*' }).Count }
    Test-Case 'runner が無ければ知らせる' $true { [bool]($out | Where-Object { $_ -like '*dotfiles の runner がありません*' }) }
    Test-Case 'runner が無ければ $LASTEXITCODE は 2' 'code=2' { $out | Where-Object { $_ -like 'code=*' } }

    # dotfiles --self-update は、clone の中の Invoke-DotfilesSelfUpdate.ps1 を呼ぶだけ (中身は Invoke-DotfilesSelfUpdate.Tests.ps1 が確かめる)。
    # ここでは、引数と終了コードを控える偽の script を clone に置き、渡し方を見る
    $out = @(Invoke-Child -TempHome $withoutRunner -Command 'dotfiles --self-update apply')
    Test-Case '--self-update: clone に script が無ければ知らせて、cargo を打たない' 'True 0' {
        "$([bool]($out | Where-Object { $_ -like '*--self-update の中身がありません*' })) $(@($out | Where-Object { $_ -like 'args=*' }).Count)"
    }
    Test-Case '--self-update: clone に script が無ければ $LASTEXITCODE は 2' 'code=2' { $out | Where-Object { $_ -like 'code=*' } }

    $selfUpdateDir = [IO.Path]::Combine($withRunner, 'ghq', 'github.com', 'pollenjp', 'dotfiles', 'win', 'powershell')
    $null = New-Item -ItemType Directory -Force -Path $selfUpdateDir
    Set-Content -LiteralPath (Join-Path $selfUpdateDir 'Invoke-DotfilesSelfUpdate.ps1') -Encoding utf8 -Value @(
        '"self-update-args=$($args -join ''|'')"'
        '"self-update-types=$(@($args | ForEach-Object { $_.GetType().Name }) -join '','')"'
        'exit 5'
    )
    $out = @(Invoke-Child -TempHome $withRunner -Command 'dotfiles --self-update --dry-run check --steps files,ntn')
    Test-Case '--self-update: 後ろの引数を clone の中の script に渡す (配列は , でつなぐ)' 'self-update-args=--dry-run|check|--steps|files,ntn' { $out | Where-Object { $_ -like 'self-update-args=*' } }
    Test-Case '--self-update: script には 1 つずつの文字列で渡す' 'self-update-types=String,String,String,String' { $out | Where-Object { $_ -like 'self-update-types=*' } }
    Test-Case '--self-update: cargo は自分で打たない' 0 { @($out | Where-Object { $_ -like 'args=*' }).Count }
    Test-Case '--self-update: $LASTEXITCODE は script の終了コード' 'code=5' { $out | Where-Object { $_ -like 'code=*' } }
    Test-Case '--self-update: 今いる場所は動かない' "after=$withRunner" { $out | Where-Object { $_ -like 'after=*' } }
    $out = @(Invoke-Child -TempHome $withRunner -Command 'dotfiles --self-update')
    Test-Case '--self-update だけなら、script に何も渡さない' 'self-update-args=' { $out | Where-Object { $_ -like 'self-update-args=*' } }
    # --self-update は最初の引数のときだけ。ほかの位置なら runner の引数のまま渡す (runner が知らない option として断る)
    $out = @(Invoke-Child -TempHome $withRunner -Command 'dotfiles apply --self-update')
    Test-Case '--self-update が最初の引数でなければ、runner の引数のまま' 'args=run|--quiet|--release|--locked|--|apply|--self-update' { $out | Where-Object { $_ -like 'args=*' } }

    # clone に launcher (Invoke-DotfilesRunner.ps1) があれば、clone と引数を渡して呼ぶだけ (中身は Invoke-DotfilesRunner.Tests.ps1 が確かめる)。
    # ここでは、引数と終了コードを控える偽の launcher を clone に置き、渡し方を見る
    $launcherClone = [IO.Path]::Combine($withRunner, 'ghq', 'github.com', 'pollenjp', 'dotfiles')
    Set-Content -LiteralPath ([IO.Path]::Combine($launcherClone, 'win', 'powershell', 'Invoke-DotfilesRunner.ps1')) -Encoding utf8 -Value @(
        '"launcher-args=$($args -join ''|'')"'
        'exit 4'
    )
    $out = @(Invoke-Child -TempHome $withRunner -Command 'dotfiles check --steps files,ntn')
    Test-Case 'launcher: clone に launcher があれば、clone と引数 (配列は , でつなぐ) を渡す' "launcher-args=$launcherClone|check|--steps|files,ntn" { $out | Where-Object { $_ -like 'launcher-args=*' } }
    Test-Case 'launcher: cargo は自分で打たない' 0 { @($out | Where-Object { $_ -like 'args=*' }).Count }
    Test-Case 'launcher: $LASTEXITCODE は launcher の終了コード' 'code=4' { $out | Where-Object { $_ -like 'code=*' } }
    Test-Case 'launcher: 今いる場所は動かない' "after=$withRunner" { $out | Where-Object { $_ -like 'after=*' } }
} finally {
    Remove-Item -LiteralPath $withRunner -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $withoutRunner -Recurse -Force -ErrorAction SilentlyContinue
}

# cdrepo を子の pwsh で打つ。$Fakes は cdrepo の前に置く文 (偽の ghq・fzf の function)。PATH は $PathValue (省けば空のディレクトリ。
# 本物の ghq・fzf を見せない)。$GhqRoot があれば、子の環境変数 GHQ_ROOT にする (本物の ghq の root)。子は一時ディレクトリから
# cdrepo を打ち、移った先・$LASTEXITCODE・偽の fzf が受けた引数と入力と、呼ばれたときの文字コード・偽の ghq を呼んだ引数・cdrepo の前と後の
# [Console]::OutputEncoding と global の $OutputEncoding を出す。偽物の中の $Root は、repo を並べた一時の ghq の root ($CdrepoRoot。
# github.com/a/b と github.com/c/d がある)。$Latin1 なら、cdrepo の前に [Console]::OutputEncoding を ISO-8859-1 に、$OutputEncoding を ASCII に
# しておき、最後に戻す (Linux の pwsh の既定はどちらも UTF-8 で、戻したかが見分けられないため。Windows ではコンソールの文字コードが親と共有
# なので使わない)
function Invoke-CdrepoChild {
    param([string]$Fakes = '', [string]$PathValue = '', [string]$GhqRoot = '', [switch]$Latin1)
    if (-not $PathValue) { $PathValue = $cdrepoEmptyPath }
    $child = Join-Path $cdrepoDir 'child.ps1'
    $body = @(
        'param([string]$Dotfiles, [string]$Start, [string]$Root, [string]$PathValue, [string]$GhqRoot)'
        '. $Dotfiles'
        '$env:PATH = $PathValue'
        'if ($GhqRoot) { $env:GHQ_ROOT = $GhqRoot }'
        '$global:FzfArgs = $null'
        '$global:FzfInput = @()'
        '$global:GhqCalls = @()'
        '$global:FzfEnc = $null'
        $Fakes
        'Set-Location -LiteralPath $Start'
        '$savedEnc = $null'
        $(if ($Latin1) { '$savedEnc = [Console]::OutputEncoding; [Console]::OutputEncoding = [Text.Encoding]::GetEncoding(28591); $global:OutputEncoding = [Text.Encoding]::ASCII' } else { '' })
        '"enc-before=$([Console]::OutputEncoding.WebName) $($global:OutputEncoding.WebName)"'
        '$global:LASTEXITCODE = 0'
        'cdrepo'
        '"code=$LASTEXITCODE"'
        '"enc-after=$([Console]::OutputEncoding.WebName) $($global:OutputEncoding.WebName)"'
        'if ($null -ne $savedEnc) { [Console]::OutputEncoding = $savedEnc }'
        '"pwd=$((Get-Location).Path)"'
        '"fzf-args=$global:FzfArgs"'
        '"fzf-input=$(@($global:FzfInput) -join ''|'')"'
        '"fzf-enc=$global:FzfEnc"'
        '"ghq-calls=$(@($global:GhqCalls) -join ''|'')"'
    ) -join "`n"
    Set-Content -LiteralPath $child -Value $body -Encoding utf8
    # Windows PowerShell 5.1 は外のコマンドに空の文字列の引数を渡さない (-GhqRoot '' の '' が落ち、値の無い -GhqRoot で子が落ちる) ので、
    # 空なら渡さない。5.1 では Stop のままだと、子の stderr の 1 行目で止まる
    $ErrorActionPreference = 'Continue'
    $childArgs = @('-NoProfile', '-NonInteractive', '-File', $child, '-Dotfiles', $dotfiles, '-Start', $cdrepoDir, '-Root', $CdrepoRoot, '-PathValue', $PathValue)
    if ($GhqRoot) { $childArgs += @('-GhqRoot', $GhqRoot) }
    $pwsh = (Get-Process -Id $PID).Path
    & $pwsh @childArgs 2>&1 | ForEach-Object { "$_" }
}

# 子の出力から「<名前>=…」の行の値を取る
function Get-ChildValue {
    param([string[]]$Lines, [string]$Name)
    $line = @($Lines | Where-Object { $_.StartsWith("$Name=", [System.StringComparison]::Ordinal) })
    if ($line.Count -eq 0) { return "(${Name}= の行が無い)" }
    $line[0].Substring($Name.Length + 1)
}

# 偽の ghq (list は 2 つの repo を出し、root は一時の ghq の root を出す。$RootCode で root の終了コードを替える) と偽の fzf ($Pick を出し、
# $FzfCode を $LASTEXITCODE にする。受けた引数と入力と、呼ばれたときの [Console]::OutputEncoding・$OutputEncoding・BOM の長さを控える)。
# function は終了コードを持たないので、$LASTEXITCODE を自分で書く
function New-CdrepoFakes {
    param([string]$Pick = 'github.com/a/b', [int]$FzfCode = 0, [int]$RootCode = 0, [switch]$NoFzf)
    $ghq = @"
function ghq {
    `$global:GhqCalls += (`$args -join ' ')
    if (`$args[0] -eq 'list') { 'github.com/a/b'; 'github.com/c/d'; `$global:LASTEXITCODE = 0 }
    if (`$args[0] -eq 'root') { if ($RootCode -eq 0) { `$Root }; `$global:LASTEXITCODE = $RootCode }
}
"@
    $fzf = @"
function fzf {
    `$global:FzfArgs = `$args -join ' '
    `$global:FzfInput = @(`$input)
    `$global:FzfEnc = "`$([Console]::OutputEncoding.WebName) `$(`$OutputEncoding.WebName) `$(`$OutputEncoding.GetPreamble().Length)"
    if ('$Pick') { '$Pick' }
    `$global:LASTEXITCODE = $FzfCode
}
"@
    if ($NoFzf) { return $ghq }
    "$ghq`n$fzf"
}

$cdrepoDir = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-tests-" + [Guid]::NewGuid())
$cdrepoEmptyPath = Join-Path $cdrepoDir 'empty-path'
$CdrepoRoot = Join-Path $cdrepoDir 'ghq-root'
$cdrepoRepo = Join-Path (Join-Path (Join-Path $CdrepoRoot 'github.com') 'a') 'b'
$null = New-Item -ItemType Directory -Force -Path $cdrepoEmptyPath
$null = New-Item -ItemType Directory -Force -Path $cdrepoRepo
$null = New-Item -ItemType Directory -Force -Path (Join-Path (Join-Path (Join-Path $CdrepoRoot 'github.com') 'c') 'd')
try {
    # ghq が無ければ、fish・bash と同じ文を出して止まる (fzf があるかは見ない)
    $noGhq = @(Invoke-CdrepoChild)
    Test-Case 'cdrepo: ghq が無ければ「ghq is not installed」を出す' 'ghq is not installed' { $noGhq | Where-Object { $_ -like '* is not installed' } }
    Test-Case 'cdrepo: ghq が無ければ $LASTEXITCODE は 1 で、移らない' "1 $cdrepoDir" { "$(Get-ChildValue $noGhq 'code') $(Get-ChildValue $noGhq 'pwd')" }

    # fzf が無ければ、fish・bash と同じ文を出して止まる (ghq list も打たない)
    $noFzf = @(Invoke-CdrepoChild -Fakes (New-CdrepoFakes -NoFzf))
    Test-Case 'cdrepo: fzf が無ければ「fzf is not installed」を出す' 'fzf is not installed' { $noFzf | Where-Object { $_ -like '* is not installed' } }
    Test-Case 'cdrepo: fzf が無ければ $LASTEXITCODE は 1 で、ghq も打たずに移らない' "1 $cdrepoDir []" { "$(Get-ChildValue $noFzf 'code') $(Get-ChildValue $noFzf 'pwd') [$(Get-ChildValue $noFzf 'ghq-calls')]" }

    # 選んだら ghq root の下のその repo へ移る
    $picked = @(Invoke-CdrepoChild -Fakes (New-CdrepoFakes))
    Test-Case 'cdrepo: fzf に -1 +m を渡す' '-1 +m' { Get-ChildValue $picked 'fzf-args' }
    Test-Case 'cdrepo: fzf に ghq list の行を渡す' 'github.com/a/b|github.com/c/d' { Get-ChildValue $picked 'fzf-input' }
    Test-Case 'cdrepo: 選んだら ghq root の下のその repo へ移る' $cdrepoRepo { Get-ChildValue $picked 'pwd' }
    Test-Case 'cdrepo: ghq は list と root を打つ' 'list|root' { Get-ChildValue $picked 'ghq-calls' }
    Test-Case 'cdrepo: 移った後の $LASTEXITCODE は 0' '0' { Get-ChildValue $picked 'code' }
    # ghq と fzf (Go) は UTF-8 で書き・読むので、呼ぶ間だけ BOM の無い UTF-8 にし、[Console]::OutputEncoding は終わったら戻す
    Test-Case 'cdrepo: ghq と fzf を呼ぶ間は [Console]::OutputEncoding と $OutputEncoding を BOM の無い UTF-8 にする' 'utf-8 utf-8 0' { Get-ChildValue $picked 'fzf-enc' }
    Test-Case 'cdrepo: 終わったら [Console]::OutputEncoding と global の $OutputEncoding を元に戻す' (Get-ChildValue $picked 'enc-before') { Get-ChildValue $picked 'enc-after' }

    # 選ばずに抜けた・何も返さなかった・ghq root が落ちたなら移らない
    $cancelled = @(Invoke-CdrepoChild -Fakes (New-CdrepoFakes -Pick '' -FzfCode 130))
    Test-Case 'cdrepo: fzf を選ばずに抜けたら (130) 移らず、ghq root も打たない' "130 $cdrepoDir list" { "$(Get-ChildValue $cancelled 'code') $(Get-ChildValue $cancelled 'pwd') $(Get-ChildValue $cancelled 'ghq-calls')" }
    $failed = @(Invoke-CdrepoChild -Fakes (New-CdrepoFakes -FzfCode 2))
    Test-Case 'cdrepo: fzf が 0 でなければ、行を返しても移らない' "2 $cdrepoDir" { "$(Get-ChildValue $failed 'code') $(Get-ChildValue $failed 'pwd')" }
    $empty = @(Invoke-CdrepoChild -Fakes (New-CdrepoFakes -Pick ''))
    Test-Case 'cdrepo: fzf が 0 でも空を返したら移らない' "0 $cdrepoDir list" { "$(Get-ChildValue $empty 'code') $(Get-ChildValue $empty 'pwd') $(Get-ChildValue $empty 'ghq-calls')" }
    $noRoot = @(Invoke-CdrepoChild -Fakes (New-CdrepoFakes -RootCode 1))
    Test-Case 'cdrepo: ghq root が落ちたら移らない' "1 $cdrepoDir" { "$(Get-ChildValue $noRoot 'code') $(Get-ChildValue $noRoot 'pwd')" }
    Test-Case 'cdrepo: 移らずに抜けるときも [Console]::OutputEncoding と global の $OutputEncoding を元に戻す' (Get-ChildValue $cancelled 'enc-before') { Get-ChildValue $cancelled 'enc-after' }
    # Linux の pwsh の既定はどちらも UTF-8 なので、ISO-8859-1 と ASCII にしておいて戻したかを見分ける (Windows はコンソールの文字コードが親と
    # 共有なので流さない。Windows の既定 (CP932・5.1 の ASCII) からは、上の 2 つが戻したかを見る)
    if ($PSVersionTable.PSVersion.Major -ge 6 -and $IsLinux) {
        $latin1 = @(Invoke-CdrepoChild -Fakes (New-CdrepoFakes) -Latin1)
        Test-Case 'cdrepo: 前の文字コードが UTF-8 でなくても、呼ぶ間は UTF-8 にして元 (ISO-8859-1・ASCII) に戻す' 'iso-8859-1 us-ascii | utf-8 utf-8 0 | iso-8859-1 us-ascii' {
            "$(Get-ChildValue $latin1 'enc-before') | $(Get-ChildValue $latin1 'fzf-enc') | $(Get-ChildValue $latin1 'enc-after')"
        }
    } else {
        Write-Host 'skip cdrepo: 文字コードを ISO-8859-1・ASCII にしてから戻したかを見る (Linux の pwsh だけで流す)'
    }

    # Linux の cdrepo (fish の function と bash の function) と、知らせる文と fzf の引数を突き合わせる (どちらかを直したら、もう一方も直す)
    $modules = Join-Path (Join-Path (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'nix') 'home') 'modules'
    $fish = (Get-Content -Raw -LiteralPath (Join-Path $modules 'fish.nix')) -replace "`r`n", "`n"
    $bash = (Get-Content -Raw -LiteralPath (Join-Path $modules 'bash.nix')) -replace "`r`n", "`n"
    $fishBody = if ($fish -match "(?s)\bcdrepo = \{.*?body = ''(?<b>.*?)'';") { $Matches['b'] } else { '' }
    $bashBody = if ($bash -match '(?s)\bcdrepo\(\) \{(?<b>.*?)\n[ \t]*\}[ \t]*\n') { $Matches['b'] } else { '' }
    $psMessages = @($noGhq + $noFzf | Where-Object { $_ -like '* is not installed' })
    Test-Case 'cdrepo: 知らせる文は fish.nix の cdrepo と同じ' (@([regex]::Matches($fishBody, 'echo "([^"]*)"') | ForEach-Object { $_.Groups[1].Value }) -join '|') { $psMessages -join '|' }
    Test-Case 'cdrepo: 知らせる文は bash.nix の cdrepo と同じ' (@([regex]::Matches($bashBody, 'echo "([^"]*)"') | ForEach-Object { $_.Groups[1].Value }) -join '|') { $psMessages -join '|' }
    Test-Case 'cdrepo: fzf の引数は fish.nix の cdrepo (ghq list | fzf …) と同じ' $(if ($fishBody -match 'ghq list \| fzf (?<a>[^)\n]*)\)') { $Matches['a'] } else { '(fish.nix に ghq list | fzf が無い)' }) { Get-ChildValue $picked 'fzf-args' }
    Test-Case 'cdrepo: fzf の引数は bash.nix の cdrepo (fzf … <<<) と同じ' $(if ($bashBody -match 'fzf (?<a>[^<\n]*?) *<<<') { $Matches['a'] } else { '(bash.nix に fzf … <<< が無い)' }) { Get-ChildValue $picked 'fzf-args' }

    # 本物の ghq と fzf が PATH にあれば、本物でも 1 回流す。repo が 1 つの ghq の root (GHQ_ROOT) なら、fzf -1 は選ぶ画面を出さずに
    # その行を返す (端末を開かないので、CI でも手元の端末でも止まらない)。ネイティブのコマンドのパイプと $LASTEXITCODE の扱いと、ASCII でない
    # repo の名前 (Windows では文字コードを UTF-8 にしないと化ける) を見る
    $realGhq = Get-Command -Name ghq -CommandType Application -ErrorAction SilentlyContinue
    $realFzf = Get-Command -Name fzf -CommandType Application -ErrorAction SilentlyContinue
    if ($realGhq -and $realFzf) {
        $realRoot = Join-Path $cdrepoDir 'real-root'
        $realRepo = Join-Path (Join-Path (Join-Path $realRoot 'github.com') 'x') '日本語'
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $realRepo '.git')
        $real = @(Invoke-CdrepoChild -PathValue $env:PATH -GhqRoot $realRoot)
        Test-Case 'cdrepo: 本物の ghq と fzf でも、repo が 1 つならそこへ移る (ASCII でない名前の repo)' "0 $realRepo" { "$(Get-ChildValue $real 'code') $(Get-ChildValue $real 'pwd')" }
    } else {
        Write-Host 'skip cdrepo: 本物の ghq と fzf で流す (ghq か fzf が PATH に無い)'
    }
} finally {
    Remove-Item -LiteralPath $cdrepoDir -Recurse -Force -ErrorAction SilentlyContinue
}

# agent-selector の呼び口 (function agent-selector) を子の pwsh で打つ。agent-selector.exe の代わりに偽の selector (受けた引数を控え、先頭が
# --emit-line <FILE> なら FILE に $Line を書いて (0 で終わらないときも書く) $Code で終わる .ps1) を Get-DotfilesAgentSelectorExe の差し替えで
# 呼ばせる。history に入れる Add-DotfilesAgentSelectorHistory は、入れた行を控える偽物に差し替える (非対話の PowerShell では PSReadLine の
# history を使えない。本物は対話の pwsh で確かめた)。打たれる行は、受けた引数を控えて $LASTEXITCODE を 7 にする function fake-agent を呼ぶ。
# $Passing は global の $PSNativeCommandArgumentPassing にする値 (5.1 には無い変数なので、7.3 の既定の Windows を置いてから流す)。
# 子は agent-selector claude -c 'a b' を打ち、$LASTEXITCODE・history に入れた行 (CR は \r、LF は \n にして | でつなぐ)・その数・
# 偽の selector と fake-agent が受けた引数 (| でつなぐ)・一時ファイルが消えたかを出す
function Invoke-AgentSelectorChild {
    param([string]$Line = '', [int]$Code = 0, [switch]$NoPSReadLine, [string]$Passing = 'Windows', [switch]$NoExe)
    $log = Join-Path $agentSelectorDir ("log-" + [Guid]::NewGuid())
    $null = New-Item -ItemType Directory -Force -Path $log
    $child = Join-Path $agentSelectorDir 'child.ps1'
    $body = @(
        'param([string]$Dotfiles, [string]$Fake, [string]$Log)'
        $(if ($NoPSReadLine) { '' } else { 'Import-Module PSReadLine' })
        ". `$Dotfiles"
        "`$global:PSNativeCommandArgumentPassing = '$Passing'"
        $(if ($NoExe) { 'function Get-DotfilesAgentSelectorExe { }' } else { 'function Get-DotfilesAgentSelectorExe { $Fake }' })
        '$global:Added = @()'
        'function Add-DotfilesAgentSelectorHistory { param([string]$Line) $global:Added += $Line }'
        'function fake-agent { [IO.File]::WriteAllText((Join-Path $Log ''agent-args''), ($args -join "`0"), [Text.UTF8Encoding]::new($false)); $global:LASTEXITCODE = 7 }'
        '$global:LASTEXITCODE = 0'
        'try { agent-selector claude -c ''a b'' } catch { "error=$($_.Exception.Message)" }'
        '"code=$LASTEXITCODE"'
        '"added=$(@($global:Added | ForEach-Object { $_.Replace("`r", ''\r'').Replace("`n", ''\n'') }) -join ''|'')"'
        '"added-count=$(@($global:Added).Count)"'
    ) -join "`n"
    Set-Content -LiteralPath $child -Value $body -Encoding utf8
    $saved = @{ FAKE_LOG = $env:FAKE_LOG; FAKE_LINE = $env:FAKE_LINE; FAKE_CODE = $env:FAKE_CODE }
    try {
        $env:FAKE_LOG = $log
        $env:FAKE_LINE = $Line
        $env:FAKE_CODE = "$Code"
        $ErrorActionPreference = 'Continue'
        $pwsh = (Get-Process -Id $PID).Path
        & $pwsh -NoProfile -NonInteractive -File $child -Dotfiles $dotfiles -Fake $agentSelectorFake -Log $log 2>&1 | ForEach-Object { "$_" }
    } finally {
        $env:FAKE_LOG = $saved.FAKE_LOG
        $env:FAKE_LINE = $saved.FAKE_LINE
        $env:FAKE_CODE = $saved.FAKE_CODE
    }
    foreach ($name in 'selector-args', 'agent-args') {
        $path = Join-Path $log $name
        if (Test-Path -LiteralPath $path) {
            $items = [IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false)).Split([char]0)
            "${name}=$(@($items | ForEach-Object { $_.Replace("`r", '\r').Replace("`n", '\n') }) -join '|')"
            if ($name -eq 'selector-args' -and $items.Count -ge 2 -and $items[0] -eq '--emit-line') {
                "tmp-left=$(Test-Path -LiteralPath $items[1])"
            }
        } else {
            "${name}=(無い)"
        }
    }
}

$agentSelectorDir = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-tests-" + [Guid]::NewGuid())
$null = New-Item -ItemType Directory -Force -Path $agentSelectorDir
$agentSelectorFake = Join-Path $agentSelectorDir 'fake-agent-selector.ps1'
Set-Content -LiteralPath $agentSelectorFake -Encoding utf8 -Value @(
    '[IO.File]::WriteAllText((Join-Path $env:FAKE_LOG ''selector-args''), ($args -join "`0"), [Text.UTF8Encoding]::new($false))'
    'if ($args.Count -ge 2 -and $args[0] -eq ''--emit-line'') { [IO.File]::WriteAllText($args[1], $env:FAKE_LINE, [Text.UTF8Encoding]::new($false)) }'
    'exit ([int]$env:FAKE_CODE)'
)
try {
    # 選んだ 1 行を history に入れてから打つ。打ったコマンドの $LASTEXITCODE が残り、一時ファイルは消す
    $picked = @(Invoke-AgentSelectorChild -Line "fake-agent --effort max 'a b'")
    Test-Case 'agent-selector: selector に --emit-line <一時ファイル> と受けた引数を渡す' '--emit-line|claude|-c|a b' {
        $parts = (Get-ChildValue $picked 'selector-args') -split '\|'
        if ($parts.Count -ge 2) { @($parts[0]) + $parts[2..($parts.Count - 1)] -join '|' } else { $parts -join '|' }
    }
    Test-Case 'agent-selector: 書かれた 1 行を打ち、打ったコマンドは 1 行のとおりの引数を受ける' '--effort|max|a b' { Get-ChildValue $picked 'agent-args' }
    Test-Case 'agent-selector: $LASTEXITCODE は打ったコマンドのもの' '7' { Get-ChildValue $picked 'code' }
    Test-Case 'agent-selector: 1 行を history に入れる' "fake-agent --effort max 'a b'" { Get-ChildValue $picked 'added' }
    Test-Case 'agent-selector: 一時ファイルを消す' 'False' { Get-ChildValue $picked 'tmp-left' }

    # 改行 (LF) を含む行は history に入れる (PSReadLine は行末の ` で継いで 1 項目のまま読み戻す)。CR を含む行は入れずに打つ (読み戻すときに割れる)
    $lf = @(Invoke-AgentSelectorChild -Line "fake-agent 'a`nb' c")
    Test-Case 'agent-selector: 改行を含む行は history に入れて打つ' "1 fake-agent 'a\nb' c | a\nb|c" { "$(Get-ChildValue $lf 'added-count') $(Get-ChildValue $lf 'added') | $(Get-ChildValue $lf 'agent-args')" }
    $cr = @(Invoke-AgentSelectorChild -Line "fake-agent 'a`rb'")
    Test-Case 'agent-selector: CR を含む行は history に入れずに打つ' '0 | a\rb | 7' { "$(Get-ChildValue $cr 'added-count') | $(Get-ChildValue $cr 'agent-args') | $(Get-ChildValue $cr 'code')" }

    # selector が 0 でなければ (やめた 130・端末でない 2)、ファイルに行があっても何も打たず history にも入れない。0 でも 1 行が空なら何も打たない
    foreach ($code in 130, 2) {
        $failed = @(Invoke-AgentSelectorChild -Line 'fake-agent x' -Code $code)
        Test-Case "agent-selector: selector が $code なら何も打たず history に入れない" "(無い) 0 $code False" {
            "$(Get-ChildValue $failed 'agent-args') $(Get-ChildValue $failed 'added-count') $(Get-ChildValue $failed 'code') $(Get-ChildValue $failed 'tmp-left')"
        }
    }
    $empty = @(Invoke-AgentSelectorChild -Line '')
    Test-Case 'agent-selector: 0 でも 1 行が空なら何も打たない' '(無い) 0 0' { "$(Get-ChildValue $empty 'agent-args') $(Get-ChildValue $empty 'added-count') $(Get-ChildValue $empty 'code')" }

    # PSReadLine を読み込んでいない PowerShell・引数を Legacy の形で渡す PowerShell (5.1・$PSNativeCommandArgumentPassing が Legacy) では、
    # --emit-line を付けずに selector を呼ぶだけ (selector が起こす)。$LASTEXITCODE は selector のもの
    $noReadLine = @(Invoke-AgentSelectorChild -Line 'fake-agent x' -Code 5 -NoPSReadLine)
    Test-Case 'agent-selector: PSReadLine が無ければ --emit-line を付けずに selector を呼ぶ' 'claude|-c|a b 5 (無い)' {
        "$(Get-ChildValue $noReadLine 'selector-args') $(Get-ChildValue $noReadLine 'code') $(Get-ChildValue $noReadLine 'agent-args')"
    }
    $legacy = @(Invoke-AgentSelectorChild -Line 'fake-agent x' -Code 5 -Passing 'Legacy')
    Test-Case 'agent-selector: Legacy の渡し方なら --emit-line を付けずに selector を呼ぶ' 'claude|-c|a b 5 (無い)' {
        "$(Get-ChildValue $legacy 'selector-args') $(Get-ChildValue $legacy 'code') $(Get-ChildValue $legacy 'agent-args')"
    }

    # agent-selector.exe が PATH に無ければ、知らせて $LASTEXITCODE を 127 にする
    $noExe = @(Invoke-AgentSelectorChild -NoExe)
    Test-Case 'agent-selector: agent-selector.exe が無ければ知らせて $LASTEXITCODE は 127' 'True 127' {
        "$([bool]($noExe | Where-Object { $_ -like '*agent-selector.exe がありません*' })) $(Get-ChildValue $noExe 'code')"
    }

    # 本物の Add-DotfilesAgentSelectorHistory は、PSReadLine が history を用意していない PowerShell (非対話) でも落ちない (入れずに抜ける)
    $realAddChild = Join-Path $agentSelectorDir 'real-add.ps1'
    Set-Content -LiteralPath $realAddChild -Encoding utf8 -Value @(
        'param([string]$Dotfiles)'
        'Import-Module PSReadLine'
        '. $Dotfiles'
        'Add-DotfilesAgentSelectorHistory -Line ''x'''
        '"ok=$?"'
    )
    $realAdd = @(& {
            $ErrorActionPreference = 'Continue'
            $pwsh = (Get-Process -Id $PID).Path
            & $pwsh -NoProfile -NonInteractive -File $realAddChild -Dotfiles $dotfiles 2>&1 | ForEach-Object { "$_" }
        })
    Test-Case 'agent-selector: PSReadLine が history を用意していなくても、history に入れる関数は落ちない' 'ok=True' { $realAdd | Where-Object { $_ -like 'ok=*' } }

    # c・a・x などが呼ぶ agent-selector は、PATH の agent-selector.exe でなく function を引く
    Test-Case 'agent-selector: c・a・x などが呼ぶ agent-selector は function' 'Function' { (Get-Command -Name agent-selector).CommandType.ToString() }
} finally {
    Remove-Item -LiteralPath $agentSelectorDir -Recurse -Force -ErrorAction SilentlyContinue
}

# 略語の判定 (Get-DotfilesAbbrExpansion) のテストの表。本物の表 ($DotfilesAbbr) とは別にし、本物の中身を変えても判定のテストは
# 変わらないようにする。A と a は大文字小文字だけが違う略語 (A は判定のテストのためだけに置く。fish.nix の abbr の H (head) のように、
# 大文字の略語も持てる)
$abbr = [System.Collections.Generic.Dictionary[string, string]]::new([System.StringComparer]::Ordinal)
$abbr.Add('cs', 'agent-selector claude')
$abbr.Add('agy-selector', 'agent-selector agy')
$abbr.Add('a', 'agent-selector agy')
$abbr.Add('A', 'head')
$abbr.Add('e', 'exit')
$abbr.Add('c', 'claude')

# 行 $Line とカーソル $Cursor (省けば行末) で判定し、「置き換える位置+長さ=中身」の字にする (広げないなら「なし」)
function Format-AbbrExpansion {
    param([string]$Line, [int]$Cursor = -1, $Table = $abbr)
    if ($Cursor -lt 0) { $Cursor = $Line.Length }
    $x = Get-DotfilesAbbrExpansion -Line $Line -Cursor $Cursor -Table $Table
    if ($null -eq $x) { 'なし' } else { '{0}+{1}={2}' -f $x.Start, $x.Length, $x.Text }
}

# コマンドの位置で、表にあれば広げる
$cs = 'agent-selector claude'
Test-Case '略語: 行頭' "0+2=$cs" { Format-AbbrExpansion 'cs' }
Test-Case '略語: 先頭の空白の後' "2+2=$cs" { Format-AbbrExpansion '  cs' }
Test-Case '略語: | の後' "16+2=$cs" { Format-AbbrExpansion 'Get-ChildItem | cs' }
Test-Case '略語: ; の後' "4+2=$cs" { Format-AbbrExpansion 'ls; cs' }
if ($PSVersionTable.PSVersion.Major -ge 7) {
    Test-Case '略語: && の後' "6+2=$cs" { Format-AbbrExpansion 'ls && cs' }
    Test-Case '略語: || の後' "6+2=$cs" { Format-AbbrExpansion 'ls || cs' }
} else {
    Write-Host 'skip 略語: && と || の後 (PowerShell 7 からの書き方)'
}
Test-Case '略語: 閉じていない { の中' "13+2=$cs" { Format-AbbrExpansion 'if ($true) { cs' }
Test-Case '略語: 閉じていない $( の中' "2+2=$cs" { Format-AbbrExpansion '$(cs' }
Test-Case '略語: 閉じていない @( の中' "2+2=$cs" { Format-AbbrExpansion '@(cs' }
Test-Case '略語: 閉じていない ( の中' "1+2=$cs" { Format-AbbrExpansion '(cs' }
Test-Case '略語: 引数の ( の中' "10+2=$cs" { Format-AbbrExpansion 'ls -Path (cs' }
Test-Case '略語: 型の変換の後の ( の中' "7+2=$cs" { Format-AbbrExpansion '[void](cs' }
Test-Case '略語: 代入の右' "5+2=$cs" { Format-AbbrExpansion '$x = cs' }
Test-Case '略語: 2 行目' "3+2=$cs" { Format-AbbrExpansion "ls`ncs" }
Test-Case '略語: ForEach-Object の { の中' "9+2=$cs" { Format-AbbrExpansion 'ls | % { cs' }
Test-Case '略語: foreach の本体' "23+2=$cs" { Format-AbbrExpansion 'foreach ($i in 1..2) { cs' }
Test-Case '略語: function の本体' "13+2=$cs" { Format-AbbrExpansion 'function f { cs' }
Test-Case '略語: 文字列の中の $( の中 (構文ではコマンドの位置)' "3+2=$cs" { Format-AbbrExpansion '"$(cs' }
Test-Case '略語: カーソルが語の直後なら、後ろに語があっても広げる' "0+2=$cs" { Format-AbbrExpansion 'cs foo' -Cursor 2 }
Test-Case '略語: | の後の別の略語' '7+12=agent-selector agy' { Format-AbbrExpansion '1..3 | agy-selector' }
Test-Case '略語: 1 字の略語 (c)' '0+1=claude' { Format-AbbrExpansion 'c' }
Test-Case '略語: 1 字の略語 (e)' '0+1=exit' { Format-AbbrExpansion 'e' }
Test-Case '略語: 1 字の略語 (a)' '0+1=agent-selector agy' { Format-AbbrExpansion 'a' }
Test-Case '略語: 大文字小文字だけが違う略語 (A) は別に引く' '0+1=head' { Format-AbbrExpansion 'A' }

# コマンドの位置でない・表に無いなら広げない
Test-Case '略語: 引数では広げない' 'なし' { Format-AbbrExpansion 'git cs' }
Test-Case '略語: 語の後の引数では広げない' 'なし' { Format-AbbrExpansion 'x cs' }
Test-Case '略語: パラメーターの形では広げない' 'なし' { Format-AbbrExpansion 'foo -cs' }
Test-Case '略語: 一重引用符の中では広げない' 'なし' { Format-AbbrExpansion "'cs'" }
Test-Case '略語: 二重引用符の中では広げない' 'なし' { Format-AbbrExpansion '"cs"' }
Test-Case '略語: & の後では広げない' 'なし' { Format-AbbrExpansion '& cs' }
Test-Case '略語: . の後では広げない' 'なし' { Format-AbbrExpansion '. cs' }
Test-Case '略語: 長い語では広げない' 'なし' { Format-AbbrExpansion 'csx' }
Test-Case '略語: 長い語の途中 (csx の cs まで) では広げない' 'なし' { Format-AbbrExpansion 'csx' -Cursor 2 }
Test-Case '略語: 長い略語の途中 (agy-selector の a まで) では広げない' 'なし' { Format-AbbrExpansion 'agy-selector' -Cursor 1 }
Test-Case '略語: 大文字小文字が違えば広げない (CS)' 'なし' { Format-AbbrExpansion 'CS' }
Test-Case '略語: 大文字小文字が違えば広げない (Cs)' 'なし' { Format-AbbrExpansion 'Cs' }
Test-Case '略語: ` を挟んだ語では広げない (打った字のまま表と比べる。`agy-selector の値は agy-selector)' 'なし' { Format-AbbrExpansion '`agy-selector' }
Test-Case '略語: 空の行では広げない' 'なし' { Format-AbbrExpansion '' }
Test-Case '略語: カーソルが行の外 (行の長さより後) なら広げない' 'なし' { Format-AbbrExpansion 'cs' -Cursor 3 }
Test-Case '略語: 変数では広げない' 'なし' { Format-AbbrExpansion 'echo $cs' }
Test-Case '略語: コメントでは広げない' 'なし' { Format-AbbrExpansion '# cs' }
Test-Case '略語: カーソルが語の後ろの空白の後なら広げない' 'なし' { Format-AbbrExpansion 'cs ' }
Test-Case '略語: カーソルが後ろの語の上なら広げない' 'なし' { Format-AbbrExpansion 'cs foo' -Cursor 6 }
Test-Case '略語: --% の後では広げない' 'なし' { Format-AbbrExpansion 'cmd --% cs' }
Test-Case '略語: function の名前では広げない' 'なし' { Format-AbbrExpansion 'function cs' }
Test-Case '略語: ハッシュテーブルのキーでは広げない' 'なし' { Format-AbbrExpansion '@{ c' }
Test-Case '略語: ハッシュテーブルの 2 つ目のキーでは広げない' 'なし' { Format-AbbrExpansion '@{ c = 1; e' }
Test-Case '略語: switch の節では広げない' 'なし' { Format-AbbrExpansion 'switch ($x) { e' }
Test-Case '略語: enum のメンバーでは広げない' 'なし' { Format-AbbrExpansion 'enum E { e' }
Test-Case '略語: class のプロパティでは広げない' 'なし' { Format-AbbrExpansion 'class X { [int] c' }
Test-Case '略語: リダイレクトの先では広げない' 'なし' { Format-AbbrExpansion 'ls > cs' }

# 中身の頭がキーワード (e の exit) の略語は、広げた後の行でもキーワードとして読まれる所 (文の頭) でだけ広げる。| の後と ( の中
# (7 では && || の後も) では exit がコマンドの名前として読まれ、exit というコマンドは無いので落ちる (function の e なら抜ける)
Test-Case '略語: ; の後の e は広げる (exit は文の頭)' '4+1=exit' { Format-AbbrExpansion 'ls; e' }
Test-Case '略語: 代入の右の e は広げる' '5+1=exit' { Format-AbbrExpansion '$x = e' }
Test-Case '略語: 閉じていない $( の中の e は広げる' '2+1=exit' { Format-AbbrExpansion '$(e' }
Test-Case '略語: 閉じていない @( の中の e は広げる' '2+1=exit' { Format-AbbrExpansion '@(e' }
Test-Case '略語: 閉じていない { の中の e は広げる' '13+1=exit' { Format-AbbrExpansion 'if ($true) { e' }
Test-Case '略語: | の後の e は広げない (exit がコマンドの名前になる)' 'なし' { Format-AbbrExpansion 'ls | e' }
Test-Case '略語: 閉じていない ( の中の e は広げない' 'なし' { Format-AbbrExpansion '(e' }
Test-Case '略語: 文字列の中の $( の | の後の e は広げない' 'なし' { Format-AbbrExpansion '"$(ls | e' }
if ($PSVersionTable.PSVersion.Major -ge 7) {
    Test-Case '略語: && の後の e は広げない' 'なし' { Format-AbbrExpansion 'ls && e' }
    Test-Case '略語: || の後の e は広げない' 'なし' { Format-AbbrExpansion 'ls || e' }
} else {
    Write-Host 'skip 略語: && と || の後の e (PowerShell 7 からの書き方)'
}

# 本物の表は大文字小文字を区別する (fish の abbr のように、大文字小文字だけが違う略語を別に持てる。区別しない表 (@{} など) では
# cs があると CS もあることになり、大文字小文字だけが違う略語を両方は足せない)
Test-Case '略語: 本物の表は大文字小文字を区別する (CS は cs と別の名前)' $false { $DotfilesAbbr.ContainsKey('CS') }

# 本物の表と、e・c・cs … codex-selector・git fetch 系の function が食い違わない (広げてから打っても、略語のまま打っても、同じ中身が動く)。
# ループの変数を $name にしない (Test-Case の中で Actual を流すと、$name は Test-Case の引数 $Name を指す)
foreach ($abbrName in @($DotfilesAbbr.Keys)) {
    $text = $DotfilesAbbr[$abbrName]
    switch -CaseSensitive ($abbrName) {
        'e' { Test-Case '略語の表: e は function e の中身' $text { (Get-Command -Name e -CommandType Function).ScriptBlock.ToString().Trim() } }
        { $_ -cin @('gcl', 'gf', 'gfp', 'gfp-base', 'gfp-gh', 'gpul', 'gpull') } {
            Test-Case "略語の表: git fetch 系 function $abbrName が定義されている" $true { [bool](Get-Command -Name $abbrName -CommandType Function -ErrorAction SilentlyContinue) }
        }
        default { Test-Case "略語の表: function $abbrName の中身は「表の中身 @args」" "$text @args" { (Get-Command -Name $abbrName -CommandType Function).ScriptBlock.ToString().Trim() } }
    }
}
# 1 つのコマンドに @args を渡すだけの function (& で script を呼ぶ Install-* などを除く) は、どれも表にある (略語を足すときに表を忘れない)
Test-Case '略語の表: @args を渡すだけの function はどれも表にある' '' {
    @(Get-Command -CommandType Function | Where-Object {
            $_.ScriptBlock.File -eq $dotfiles -and $_.Definition.Trim() -match '^[^&\s][^\r\n]* @args$' -and -not $DotfilesAbbr.ContainsKey($_.Name)
        } | ForEach-Object Name) -join ' '
}
# agent-selector の短縮形と *-selector 別名 (as は /usr/bin/as と衝突するため作らない)
Test-Case '略語の表: agent-selector の短縮形と別名が揃っている' 'c=agent-selector claude|cs=agent-selector claude|claude-selector=agent-selector claude|a=agent-selector agy|agy-selector=agent-selector agy|x=agent-selector codex|codex-selector=agent-selector codex|has_as=False' {
    $pairs = @('c', 'cs', 'claude-selector', 'a', 'agy-selector', 'x', 'codex-selector') | ForEach-Object { "$_=$($DotfilesAbbr[$_])" }
    ($pairs + "has_as=$($DotfilesAbbr.ContainsKey('as'))") -join '|'
}

# git fetch 系略語と Test-DotfilesGitViaGh / Get-DotfilesGfpExpansion のテスト
Test-Case 'gfp 展開: PS 7+ は && で連結する' 'git gh fetch --prune && git gh pull | git fetch --prune && git pull' {
    "$(Get-DotfilesGfpExpansion -GitCommand 'git gh' -PSMajor 7) | $(Get-DotfilesGfpExpansion -GitCommand 'git' -PSMajor 7)"
}
Test-Case 'gfp 展開: PS 5.1 は ; if ($?) { ... } で連結する' 'git gh fetch --prune; if ($?) { git gh pull } | git fetch --prune; if ($?) { git pull }' {
    "$(Get-DotfilesGfpExpansion -GitCommand 'git gh' -PSMajor 5) | $(Get-DotfilesGfpExpansion -GitCommand 'git' -PSMajor 5)"
}

$gitViaGhDir = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-git-via-gh-" + [Guid]::NewGuid())
$null = New-Item -ItemType Directory -Force -Path $gitViaGhDir
try {
    function New-GitViaGhHome {
        param([string]$Name, [string]$JsonContent = $null)
        $h = Join-Path $gitViaGhDir $Name
        $null = New-Item -ItemType Directory -Force -Path $h
        if ($null -ne $JsonContent) {
            $stateDir = [IO.Path]::Combine($h, '.local', 'state', 'dotfiles')
            $null = New-Item -ItemType Directory -Force -Path $stateDir
            [IO.File]::WriteAllText((Join-Path $stateDir 'git-via-gh.json'), $JsonContent, [System.Text.UTF8Encoding]::new($false))
        }
        $h
    }
    $hTrue = New-GitViaGhHome 'on' '{"enable":true}'
    $hFalse = New-GitViaGhHome 'off' '{"enable":false}'
    $hStr = New-GitViaGhHome 'str' '{"enable":"true"}'
    $hBad = New-GitViaGhHome 'bad' '{broken'
    $hEmpty = New-GitViaGhHome 'empty' '{}'
    $hMissing = New-GitViaGhHome 'missing'

    Test-Case 'Test-DotfilesGitViaGh: enable が真偽値 true のときだけ True' 'True False False False False False' {
        "$(Test-DotfilesGitViaGh -HomeDir $hTrue) $(Test-DotfilesGitViaGh -HomeDir $hFalse) $(Test-DotfilesGitViaGh -HomeDir $hStr) $(Test-DotfilesGitViaGh -HomeDir $hBad) $(Test-DotfilesGitViaGh -HomeDir $hEmpty) $(Test-DotfilesGitViaGh -HomeDir $hMissing)"
    }

    function Invoke-GitAbbrChild {
        param([string]$HomeDir)
        $child = Join-Path $gitViaGhDir ("child-" + [Guid]::NewGuid() + '.ps1')
        Set-Content -LiteralPath $child -Encoding utf8 -Value @'
param([string]$Dotfiles)
. $Dotfiles
foreach ($k in 'gcl', 'gf', 'gfp', 'gfp-base', 'gfp-gh', 'gpul', 'gpull') {
    "abbr:$k=$($DotfilesAbbr[$k])"
}
$global:GitLog = @()
$global:FailFetch = $false
function git {
    $global:GitLog += ($args -join ' ')
    if ($global:FailFetch -and ($args -contains 'fetch')) {
        $global:LASTEXITCODE = 1
        return
    }
    $global:LASTEXITCODE = 0
}
$global:GitLog = @(); gcl https://example.com/r.git; "fn:gcl=$($global:GitLog -join ';')"
$global:GitLog = @(); gf origin; "fn:gf=$($global:GitLog -join ';')"
$global:GitLog = @(); gfp --rebase; "fn:gfp=$($global:GitLog -join ';')"
$global:GitLog = @(); gfp-base --rebase; "fn:gfp-base=$($global:GitLog -join ';')"
$global:GitLog = @(); gfp-gh --rebase; "fn:gfp-gh=$($global:GitLog -join ';')"
$global:GitLog = @(); gpul origin main; "fn:gpul=$($global:GitLog -join ';')"
$global:GitLog = @(); gpull origin main; "fn:gpull=$($global:GitLog -join ';')"
$global:FailFetch = $true
$global:GitLog = @(); gfp-gh; "fn:gfp-gh-fail=$($global:GitLog -join ';')"
$global:GitLog = @(); gfp-base; "fn:gfp-base-fail=$($global:GitLog -join ';')"
'@
        $saved = @{ HOME = $env:HOME; USERPROFILE = $env:USERPROFILE }
        try {
            $env:HOME = $HomeDir
            $env:USERPROFILE = $HomeDir
            $ErrorActionPreference = 'Continue'
            $pwsh = (Get-Process -Id $PID).Path
            & $pwsh -NoProfile -NonInteractive -File $child -Dotfiles $dotfiles 2>&1 | ForEach-Object { "$_" }
        } finally {
            $env:HOME = $saved.HOME
            $env:USERPROFILE = $saved.USERPROFILE
        }
    }

    $gfpGhWant = Get-DotfilesGfpExpansion -GitCommand 'git gh'
    $gfpBaseWant = Get-DotfilesGfpExpansion -GitCommand 'git'

    $onOut = @(Invoke-GitAbbrChild -HomeDir $hTrue)
    Test-Case 'git fetch 略語 (enable=true): 展開表が git gh を使う (gfp-base は git 固定)' "git gh clone --recurse-submodules|git gh fetch --prune|$gfpGhWant|$gfpBaseWant|$gfpGhWant|git gh pull|git gh pull" {
        (@('gcl', 'gf', 'gfp', 'gfp-base', 'gfp-gh', 'gpul', 'gpull') | ForEach-Object { Get-ChildValue $onOut "abbr:$_" }) -join '|'
    }
    Test-Case 'git fetch 関数 (enable=true): 各関数が正しい git 引数を呼ぶ' 'gh clone --recurse-submodules https://example.com/r.git|gh fetch --prune origin|gh fetch --prune;gh pull --rebase|fetch --prune;pull --rebase|gh fetch --prune;gh pull --rebase|gh pull origin main|gh pull origin main' {
        (@('gcl', 'gf', 'gfp', 'gfp-base', 'gfp-gh', 'gpul', 'gpull') | ForEach-Object { Get-ChildValue $onOut "fn:$_" }) -join '|'
    }
    Test-Case 'git fetch 関数: fetch 失敗時は後続の pull を実行しない' 'gh fetch --prune|fetch --prune' {
        "$(Get-ChildValue $onOut 'fn:gfp-gh-fail')|$(Get-ChildValue $onOut 'fn:gfp-base-fail')"
    }

    $offOut = @(Invoke-GitAbbrChild -HomeDir $hFalse)
    Test-Case 'git fetch 略語 (enable=false): 展開表が素の git を使う (gfp-gh は git gh 固定)' "git clone --recurse-submodules|git fetch --prune|$gfpBaseWant|$gfpBaseWant|$gfpGhWant|git pull|git pull" {
        (@('gcl', 'gf', 'gfp', 'gfp-base', 'gfp-gh', 'gpul', 'gpull') | ForEach-Object { Get-ChildValue $offOut "abbr:$_" }) -join '|'
    }
    Test-Case 'git fetch 関数 (enable=false): 各関数が素の git を呼ぶ (gfp-gh は git gh 固定)' 'clone --recurse-submodules https://example.com/r.git|fetch --prune origin|fetch --prune;pull --rebase|fetch --prune;pull --rebase|gh fetch --prune;gh pull --rebase|pull origin main|pull origin main' {
        (@('gcl', 'gf', 'gfp', 'gfp-base', 'gfp-gh', 'gpul', 'gpull') | ForEach-Object { Get-ChildValue $offOut "fn:$_" }) -join '|'
    }

    $missOut = @(Invoke-GitAbbrChild -HomeDir $hMissing)
    Test-Case 'git fetch 略語 (状態ファイルなし): 素の git を使う' "git fetch --prune|$gfpBaseWant|$gfpGhWant" {
        "$(Get-ChildValue $missOut 'abbr:gf')|$(Get-ChildValue $missOut 'abbr:gfp')|$(Get-ChildValue $missOut 'abbr:gfp-gh')"
    }

    # Linux の fish.nix / bash.nix と 7 つの略語名が揃っていること
    $modules = Join-Path (Join-Path (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'nix') 'home') 'modules'
    foreach ($nixFile in 'fish.nix', 'bash.nix') {
        $nixText = (Get-Content -Raw -LiteralPath (Join-Path $modules $nixFile)) -replace "`r`n", "`n"
        Test-Case "git fetch 略語: 7 つの名前が $nixFile にも定義されている" '' {
            @('gcl', 'gf', 'gfp', 'gfp-base', 'gfp-gh', 'gpul', 'gpull' | Where-Object {
                    $nixText -notmatch ("(?m)^\s*" + [regex]::Escape($_) + '\s*=')
                }) -join ' '
        }
    }
} finally {
    Remove-Item -LiteralPath $gitViaGhDir -Recurse -Force -ErrorAction SilentlyContinue
}

# 子の pwsh で $Body を流す ($Dotfiles に dotfiles.ps1 のパスが入る)。このテストの PowerShell の PSReadLine には触らない
function Invoke-AbbrChild {
    param([string]$Body)
    $dir = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-tests-" + [Guid]::NewGuid())
    $null = New-Item -ItemType Directory -Force -Path $dir
    try {
        $child = Join-Path $dir 'child.ps1'
        Set-Content -LiteralPath $child -Value "param([string]`$Dotfiles)`n$Body" -Encoding utf8
        $pwsh = (Get-Process -Id $PID).Path
        & $pwsh -NoProfile -NonInteractive -File $child -Dotfiles $dotfiles 2>&1 | ForEach-Object { "$_" }
    } finally {
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# script・CI のように PSReadLine を読み込んでいない PowerShell で読んでも、PSReadLine を読み込まない (割り当てをしない)
Test-Case '略語の割り当て: PSReadLine を読み込んでいなければ、読み込まない' 'psreadline=False' {
    Invoke-AbbrChild -Body ". `$Dotfiles`n`"psreadline=`$([bool](Get-Module -Name PSReadLine))`""
}

# 読んだ先 (パイプ) に何も書かない (モードの印のカーソルの形の列は、端末に向いた PowerShell でだけ書く)。PSReadLine の警告も出さない
Test-Case 'Vi モード: 出力をパイプで受けるなら、読んでも何も書かない' 'end' {
    Invoke-AbbrChild -Body "Import-Module PSReadLine`n. `$Dotfiles`n'end'"
}

# 端末に向いた PowerShell (出力がパイプでない) では、読んだときにカーソルを挿入モードの形 (縦棒) にする (最初のプロンプトは挿入モードだが、
# PSReadLine はモードが替わるまで handler を呼ばない)。子の pwsh を script (util-linux) の擬似端末の下で起こし、書いた列を見る。script -c の
# 無い所 (Windows・macOS) では飛ばす。5.1 には $IsLinux が無い (StrictMode では読むと落ちる) ので、先に版を見る
if ($PSVersionTable.PSVersion.Major -ge 6 -and $IsLinux -and (Get-Command -Name script -CommandType Application -ErrorAction SilentlyContinue)) {
    $ttyDir = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-tests-" + [Guid]::NewGuid())
    $null = New-Item -ItemType Directory -Force -Path $ttyDir
    try {
        $ttyChild = Join-Path $ttyDir 'child.ps1'
        Set-Content -LiteralPath $ttyChild -Value "param([string]`$Dotfiles)`nImport-Module PSReadLine`n. `$Dotfiles`n'end'" -Encoding utf8
        $ttyPwsh = (Get-Process -Id $PID).Path
        $ttyOut = @(& script -qec "'$ttyPwsh' -NoProfile -NonInteractive -File '$ttyChild' -Dotfiles '$dotfiles'" /dev/null) -join "`n"
    } finally {
        Remove-Item -LiteralPath $ttyDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Test-Case 'Vi モード: 端末に向いた PowerShell で読むと、カーソルを縦棒 (挿入モード) にする' 'ESC[6 q' {
        @([regex]::Matches($ttyOut, "$([char]27)\[\d* q") | ForEach-Object { $_.Value.Replace([string][char]27, 'ESC') }) -join ' '
    }
} else {
    Write-Host 'skip Vi モード: 端末に向いた PowerShell で読むとカーソルを縦棒にする (擬似端末を作る script -c が無い)'
}

# PSReadLine を読み込んだ PowerShell で、dotfiles.ps1 を読む前と後の割り当てを「キー=関数」で出す。読む前は Vi モードの既定 (EditMode を
# Vi にした直後)。dotfiles.ps1 は Windows の既定の EditMode (Windows) から読む (Linux の pwsh の既定は Emacs)。コマンドモードの割り当ては、
# キーが <> で囲まれて出る (<Ctrl+w>・<d,w> など)。モードの印 (ViModeChangeHandler) が書く字は、[Console]::Out を差し替えて受ける。
# 5.1 の PSReadLine 2.0.0 の Get-PSReadLineKeyHandler には -Chord が無いので、-Bound の全部を出す
$viOut = @(Invoke-AbbrChild -Body @'
Import-Module PSReadLine
"PSReadLine=$((Get-Module -Name PSReadLine).Version)"
Set-PSReadLineOption -EditMode Vi
Get-PSReadLineKeyHandler -Bound | ForEach-Object { "before:$($_.Key)=$($_.Function)" }
Set-PSReadLineOption -EditMode Windows
$delimiters = (Get-PSReadLineOption).WordDelimiters
. $Dotfiles
$option = Get-PSReadLineOption
"EditMode=$($option.EditMode)"
"WordDelimiters=$($option.WordDelimiters -ceq $delimiters)"
"ViModeIndicator=$($option.ViModeIndicator)"
Get-PSReadLineKeyHandler -Bound | ForEach-Object { "after:$($_.Key)=$($_.Function)" }
foreach ($mode in 'Command', 'Insert') {
    $writer = [System.IO.StringWriter]::new()
    $saved = [Console]::Out
    [Console]::SetOut($writer)
    try { & $option.ViModeChangeHandler ([Microsoft.PowerShell.ViMode]$mode) } finally { [Console]::SetOut($saved) }
    "cursor:$mode=$($writer.ToString().Replace([string][char]27, 'ESC'))"
}
'@)
$viBefore = @($viOut | Where-Object { $_ -clike 'before:*' } | ForEach-Object { $_.Substring('before:'.Length) })
$viAfter = @($viOut | Where-Object { $_ -clike 'after:*' } | ForEach-Object { $_.Substring('after:'.Length) })
$psReadLineVersion = [version](@($viOut | Where-Object { $_ -clike 'PSReadLine=*' })[0].Substring('PSReadLine='.Length))

Test-Case 'Vi モード: EditMode を Vi にする' 'EditMode=Vi' { $viOut | Where-Object { $_ -clike 'EditMode=*' } }

# bash に似たキー: 挿入モードの 8 つを、bash (readline) の forward-word・backward-word・unix-word-rubout・kill-word・beginning-of-line・
# end-of-line・kill-line・unix-line-discard に当たる関数 (PSReadLine の Emacs モードと同じ関数) にする。Ctrl+u は、入力の頭まで消して
# kill ring に入れる関数の名前が版で違う (2.2.0 から BackwardKillInput。5.1 の 2.0.0 と 2.1 は BackwardKillLine)。キーは大文字小文字を区別して
# 選ぶ (Alt+F は Alt+Shift+f で別のキー)
$ctrlU = if ($psReadLineVersion -lt [version]'2.2.0') { 'BackwardKillLine' } else { 'BackwardKillInput' }
$wantedViKeys = @(
    'Alt+f=ForwardWord'
    'Alt+b=BackwardWord'
    'Ctrl+w=UnixWordRubout'
    'Alt+d=KillWord'
    'Ctrl+a=BeginningOfLine'
    'Ctrl+e=EndOfLine'
    'Ctrl+k=KillLine'
    "Ctrl+u=$ctrlU"
) | Sort-Object
Test-Case "Vi モード: 挿入モードの Alt+f Alt+b Ctrl+w Alt+d Ctrl+a Ctrl+e Ctrl+k Ctrl+u を bash と同じ動きの関数に割り当てる (Ctrl+u は $ctrlU)" $wantedViKeys {
    $viAfter | Where-Object { ($_ -split '=', 2)[0] -cin 'Alt+f', 'Alt+b', 'Ctrl+w', 'Alt+d', 'Ctrl+a', 'Ctrl+e', 'Ctrl+k', 'Ctrl+u' } | Sort-Object
}

# 略語: 挿入モードで、広げるキー・実行するキー・広げずに空白を入れるキーを割り当てる (> と < には割り当てない。コマンドモードには割り当てない)
$wanted = @(
    'Spacebar=DotfilesAbbrExpandAndInsert'
    ';=DotfilesAbbrExpandAndInsert'
    '|=DotfilesAbbrExpandAndInsert'
    '&=DotfilesAbbrExpandAndInsert'
    ')=DotfilesAbbrExpandAndInsert'
    'Enter=DotfilesAbbrExpandAndAcceptLine'
    'Ctrl+Spacebar=DotfilesAbbrInsertSpace'
    'Ctrl+@=DotfilesAbbrInsertSpace'
    'Shift+Spacebar=DotfilesAbbrInsertSpace'
) | Sort-Object
Test-Case '略語の割り当て: 挿入モードの Space ; | & ) Enter Ctrl+Spacebar Ctrl+@ Shift+Spacebar に割り当てる' $wanted {
    $viAfter | Where-Object { $_ -clike '*=DotfilesAbbr*' } | Sort-Object
}

# Vi の既定から割り当てが替わるのは、挿入モードの bash に似たキーと略語のキーだけ。コマンドモードの割り当て (<> で囲まれたキー) と、
# 挿入モードのほかのキー (Esc・Tab・Ctrl+v など) は Vi の既定のまま
$wantedChangedKeys = @(
    'Alt+f', 'Alt+b', 'Ctrl+w', 'Alt+d', 'Ctrl+a', 'Ctrl+e', 'Ctrl+k', 'Ctrl+u'
    'Spacebar', ';', '|', '&', ')', 'Enter', 'Ctrl+Spacebar', 'Ctrl+@', 'Shift+Spacebar'
) | Sort-Object -CaseSensitive
Test-Case 'Vi モード: Vi の既定から替わるのは、挿入モードの bash に似たキーと略語のキーだけ' $wantedChangedKeys {
    Compare-Object -CaseSensitive $viBefore $viAfter | ForEach-Object { ($_.InputObject -split '=', 2)[0] } | Sort-Object -Unique -CaseSensitive
}

# 語の区切り (WordDelimiters) はほかのキー (Ctrl+←→・コマンドモードの w・b など) にも効くので替えない
Test-Case 'Vi モード: WordDelimiters は替えない' 'WordDelimiters=True' { $viOut | Where-Object { $_ -clike 'WordDelimiters=*' } }

# 今のモードを、カーソルの形で示す (コマンドモードはブロック、挿入モードは縦棒)。PSReadLine はモードが替わるたびに ViModeChangeHandler を
# 呼び、handler はカーソルの形を替える列 (DECSCUSR: ESC [ 2 SP q がブロック、ESC [ 6 SP q が縦棒。どちらも点滅しない) を書く
Test-Case 'Vi モード: モードの印は ViModeChangeHandler で書く (Script)' 'ViModeIndicator=Script' { $viOut | Where-Object { $_ -clike 'ViModeIndicator=*' } }
Test-Case 'Vi モード: コマンドモードに入るとカーソルをブロックにする' 'cursor:Command=ESC[2 q' { $viOut | Where-Object { $_ -clike 'cursor:Command=*' } }
Test-Case 'Vi モード: 挿入モードに入るとカーソルを縦棒にする' 'cursor:Insert=ESC[6 q' { $viOut | Where-Object { $_ -clike 'cursor:Insert=*' } }

# starship の init は、$PROFILE で dotfiles.ps1 より先に ViModeChangeHandler (プロンプトを描き直す) を置き、$PROFILE を読み直すと、そのときの
# handler を包んだ handler を置く。dotfiles.ps1 は先の handler を包まずに置き換える (プロンプトは自分で描き直す。出力がパイプの子では描き直さない)
# ので、読み直しても handler は入れ子にならない (モードが替わるたびに、カーソルの形を書くのも描き直すのも 1 回)
$reloadOut = @(Invoke-AbbrChild -Body @'
Import-Module PSReadLine
Set-PSReadLineOption -ViModeIndicator Script -ViModeChangeHandler { [Console]::Write('previous') }
. $Dotfiles
& {
    $inner = (Get-PSReadLineOption).ViModeChangeHandler
    Set-PSReadLineOption -ViModeChangeHandler { [Console]::Write('wrapper'); & $inner @args }.GetNewClosure()
}
. $Dotfiles
$writer = [System.IO.StringWriter]::new()
$saved = [Console]::Out
[Console]::SetOut($writer)
try { & (Get-PSReadLineOption).ViModeChangeHandler ([Microsoft.PowerShell.ViMode]::Command) } finally { [Console]::SetOut($saved) }
"cursor=$($writer.ToString().Replace([string][char]27, 'ESC'))"
'@)
Test-Case 'Vi モード: 先に置かれた handler (starship の init) を包まず、読み直しても入れ子にならない' 'cursor=ESC[2 q' { $reloadOut | Where-Object { $_ -clike 'cursor=*' } }

# ssh・scp・sftp の Host の補完。一時の家の .ssh に設定を置き、Host の一覧 (Get-DotfilesSshConfigHost)・候補 (Get-DotfilesSshCompletion)・
# 子の pwsh の Tab の補完 (TabExpansion2) を見る
$sshRoot = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-tests-" + [Guid]::NewGuid())

# 一時の家を作り、.ssh の下にファイルを置く。$Files は .ssh からの相対パス (区切りは /) → 中身の行。家のパスを返す
function New-SshHome {
    param([hashtable]$Files = @{})
    $dir = Join-Path $sshRoot ([Guid]::NewGuid().ToString())
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $dir '.ssh')
    foreach ($rel in $Files.Keys) {
        $path = [IO.Path]::Combine($dir, '.ssh', $rel)
        $null = New-Item -ItemType Directory -Force -Path ([IO.Path]::GetDirectoryName($path))
        Set-Content -LiteralPath $path -Value $Files[$rel] -Encoding utf8
    }
    $dir
}

# Host の一覧の名前を、出てきた順に空白でつなぐ
function Format-SshHost {
    param([string]$HomeDir)
    @(Get-DotfilesSshConfigHost -HomeDir $HomeDir | ForEach-Object { $_.Name }) -join ' '
}

# 補完の候補の字 (CompletionText) を空白でつなぐ。$Arguments はカーソルの語より前の引数、$Word はカーソルの語
function Format-SshCompletion {
    param([string]$Command, [string[]]$Arguments = @(), [string]$Word = '', [string]$HomeDir = $sshComp)
    @(Get-DotfilesSshCompletion -Command $Command -Arguments $Arguments -WordToComplete $Word -HomeDir $HomeDir | ForEach-Object { $_.CompletionText }) -join ' '
}

# dotfiles.ps1 を読んだ子の pwsh で、TabExpansion2 の候補を見る。子の HOME と USERPROFILE を $HomeDir・$UserProfile に (空なら消す)、
# 今の場所を $Start にする。$Body の中の Show-Tab '<行>' は、行末にカーソルを置いたときの候補の字を「<行>=<字> <字>…」で出す
function Invoke-SshTabChild {
    param([string]$HomeDir, [string]$UserProfile, [string]$Start, [string]$Body)
    $child = Join-Path $sshRoot ("child-" + [Guid]::NewGuid() + '.ps1')
    Set-Content -LiteralPath $child -Encoding utf8 -Value @(
        'param([string]$Dotfiles, [string]$Start)'
        '. $Dotfiles'
        'Set-Location -LiteralPath $Start'
        'function Show-Tab { param([string]$Line) $r = TabExpansion2 -inputScript $Line -cursorColumn $Line.Length; "$Line=$(@($r.CompletionMatches | ForEach-Object { $_.CompletionText }) -join '' '')" }'
        $Body
    )
    $saved = @{ HOME = $env:HOME; USERPROFILE = $env:USERPROFILE }
    try {
        $env:HOME = $HomeDir
        $env:USERPROFILE = $UserProfile
        # 5.1 では Stop のままだと、子の stderr の 1 行目で止まる
        $ErrorActionPreference = 'Continue'
        $pwsh = (Get-Process -Id $PID).Path
        & $pwsh -NoProfile -NonInteractive -File $child -Dotfiles $dotfiles -Start $Start 2>&1 | ForEach-Object { "$_" }
    } finally {
        $env:HOME = $saved.HOME
        $env:USERPROFILE = $saved.USERPROFILE
    }
}

$sep = [IO.Path]::DirectorySeparatorChar
try {
    # Host の一覧: config から Include を辿る。config.d のファイルは名前の逆の順に作る (ディレクトリを読む順は FS で違い、作った順に返す
    # FS (Linux の tmpfs) もある。並べ替えなければ落ちるように)
    $sshCase = New-SshHome @{ 'config' = @('# dotfiles が置く config と同じ形', 'Include config.d/*.ssh_config') }
    $null = New-Item -ItemType Directory -Force -Path ([IO.Path]::Combine($sshCase, '.ssh', 'config.d'))
    foreach ($sshFile in '50-e', '40-d', '30-c', '20-b', '10-a') {
        Set-Content -LiteralPath ([IO.Path]::Combine($sshCase, '.ssh', 'config.d', "$sshFile.ssh_config")) -Value @("Host $($sshFile.Substring(3))-host", '    HostName 192.0.2.1') -Encoding utf8
    }
    Test-Case 'ssh の Host: config の Include の glob を <家>/.ssh から辿り、ファイルの名前の順に読む' 'a-host b-host c-host d-host e-host' { Format-SshHost $sshCase }
    Test-Case 'ssh の Host: 名前を見つけたファイル (File) を持つ' ([IO.Path]::Combine($sshCase, '.ssh', 'config.d', '10-a.ssh_config')) {
        @(Get-DotfilesSshConfigHost -HomeDir $sshCase | Select-Object -First 1 | ForEach-Object { $_.File }) -join ' '
    }

    $sshCase = New-SshHome @{ 'config' = @('Host one two *.example.com ?x !three -dash four') }
    Test-Case 'ssh の Host: 1 行の名前をみな出し、* ? ! を含む名前と - で始まる名前は出さない' 'one two four' { Format-SshHost $sshCase }
    $sshCase = New-SshHome @{ 'config' = @('Host "spaced name" plain') }
    Test-Case 'ssh の Host: 空白を含む名前 ("…" で囲んだもの) は出さない' 'plain' { Format-SshHost $sshCase }
    # 空の名前は出さない (補完の候補 (CompletionResult) は空の一覧の字で作れず、ほかの名前も出なくなる)
    $sshCase = New-SshHome @{ 'config' = @('Host "" real') }
    Test-Case 'ssh の Host: 空の名前 ("") は出さない' 'real' { Format-SshHost $sshCase }
    # ssh は Host の照合で大文字小文字を区別する (ssh -G pjp-fox は Host Pjp-Fox に当たらない) ので、大文字小文字だけ違う名前は別の名前
    $sshCase = New-SshHome @{ 'config' = @('Host Pjp-Fox', 'Host pjp-fox other', 'Host OTHER', 'Host pjp-fox') }
    Test-Case 'ssh の Host: 同じ名前は最初の 1 つにし、大文字小文字だけ違う名前は別に出す' 'Pjp-Fox pjp-fox other OTHER' { Format-SshHost $sshCase }
    $sshCase = New-SshHome @{ 'config' = @('HOST upper', 'Host=eq', '  host "quoted" # comment', '# Host commented', 'Host after # trailing', 'HostName not-a-host') }
    Test-Case 'ssh の Host: キーワードの大文字小文字・= の形・"…" の囲み・行末のコメントを読み、コメントの行と HostName は読まない' 'upper eq quoted after' { Format-SshHost $sshCase }

    $sshCase = New-SshHome @{
        'config'          = @('Include sub/nested.conf')
        'sub/nested.conf' = @('Host nested', 'Include second.conf')
        'second.conf'     = @('Host second')
        'sub/second.conf' = @('Host wrong-base')
    }
    Test-Case 'ssh の Host: 入れ子の Include の相対パスも <家>/.ssh から (Include したファイルの場所からではない)' 'nested second' { Format-SshHost $sshCase }

    $sshCase = New-SshHome @{ 'tilde.conf' = @('Host tilde') }
    $sshOutside = Join-Path $sshCase 'elsewhere'
    $null = New-Item -ItemType Directory -Force -Path $sshOutside
    Set-Content -LiteralPath (Join-Path $sshOutside 'outside.conf') -Value 'Host outside' -Encoding utf8
    Set-Content -LiteralPath ([IO.Path]::Combine($sshCase, '.ssh', 'config')) -Encoding utf8 -Value @(
        "Include ~/.ssh/tilde.conf `"$(Join-Path $sshOutside 'outside.conf')`" missing.conf"
    )
    Test-Case 'ssh の Host: Include の ~/ と絶対パス ("…" で囲んだもの)・1 行に並べた語を読み、無いファイルは飛ばす' 'tilde outside' { Format-SshHost $sshCase }

    # Include の 1 語を広げるところで落ちても、ほかの行は読む。Windows PowerShell 5.1 (.NET Framework) の [IO.Path]::Combine は " < > | を含む
    # パスで例外を投げる (Linux の pwsh の .NET は投げないので、広げる関数を、その語で投げるものに差し替えて見る)
    $sshCase = New-SshHome @{ 'config' = @('Include bad.conf', 'Include good.conf', 'Host top'); 'good.conf' = @('Host good'); 'bad.conf' = @('Host bad') }
    Test-Case 'ssh の Host: Include の 1 語を広げるところで落ちても、ほかの行は読む' 'good top' {
        & {
            function Resolve-DotfilesSshInclude {
                param([string]$Pattern, [string]$HomeDir)
                if ($Pattern -eq 'bad.conf') { throw 'Illegal characters in path.' }
                [IO.Path]::Combine($HomeDir, '.ssh', $Pattern)
            }
            Format-SshHost $sshCase
        }
    }

    $sshCase = New-SshHome @{
        'config'      = @('Include loop-a.conf', 'Include config', 'Host top')
        'loop-a.conf' = @('Host loop-a', 'Include loop-b.conf')
        'loop-b.conf' = @('Host loop-b', 'Include loop-a.conf')
    }
    Test-Case 'ssh の Host: 輪になる Include (互いに・自分を Include する) で止まらない' 'loop-a loop-b top' { Format-SshHost $sshCase }

    $sshCase = New-SshHome @{
        'config'     = @('Match host x exec "true"', '    Include match.conf', 'Host after-match')
        'match.conf' = @('Host matched')
    }
    Test-Case 'ssh の Host: Match の中の Include も辿り、Match の行の語は出さない' 'matched after-match' { Format-SshHost $sshCase }

    $sshCase = New-SshHome @{
        'config'                      = @('Include config.d/*.ssh_config dirs/*/host.conf')
        'config.d/a.ssh_config'       = @('Host shown')
        'config.d/.hidden.ssh_config' = @('Host hidden')
        'config.d/b.conf'             = @('Host not-matched')
        'dirs/y/host.conf'            = @('Host dir-y')
        'dirs/x/host.conf'            = @('Host dir-x')
        'dirs/.z/host.conf'           = @('Host dir-hidden')
    }
    Test-Case 'ssh の Host: ディレクトリの段のワイルドカードも広げてパスの順に読み、* は名前の頭の . に当てない' 'shown dir-x dir-y' { Format-SshHost $sshCase }

    # config (0 段) → chain-1.conf (1 段) → … → chain-16.conf (16 段) は読み、chain-17.conf (17 段) は読まない
    $sshChain = @{ 'config' = @('Include chain-1.conf') }
    foreach ($i in 1..17) { $sshChain["chain-$i.conf"] = @("Host c$i", "Include chain-$($i + 1).conf") }
    $sshCase = New-SshHome $sshChain
    Test-Case 'ssh の Host: Include は 16 段まで辿る (OpenSSH と同じ)' 'c1 c2 c3 c4 c5 c6 c7 c8 c9 c10 c11 c12 c13 c14 c15 c16' { Format-SshHost $sshCase }

    $sshNoSsh = Join-Path $sshRoot ([Guid]::NewGuid().ToString())
    $null = New-Item -ItemType Directory -Force -Path $sshNoSsh
    Test-Case 'ssh の Host: .ssh が無ければ何も出さない' '' { Format-SshHost $sshNoSsh }
    $sshCase = New-SshHome @{}
    $null = New-Item -ItemType Directory -Force -Path ([IO.Path]::Combine($sshCase, '.ssh', 'config'))
    Test-Case 'ssh の Host: config が読めない (ディレクトリ) なら何も出さない' '' { Format-SshHost $sshCase }
    # 家が空なら、今の場所からの相対パス (.ssh/config) を読まない。.NET のパスの関数は、PowerShell の今の場所でなく process の今の場所
    # ([Environment]::CurrentDirectory) から解くので、そちらも移す
    $sshCase = New-SshHome @{ 'config' = @('Host relative') }
    $sshSavedCwd = [Environment]::CurrentDirectory
    Push-Location -LiteralPath $sshCase
    try {
        [Environment]::CurrentDirectory = $sshCase
        Test-Case 'ssh の Host: 家が空なら何も出さない (今の場所の .ssh/config を読まない)' '' { Format-SshHost '' }
    } finally {
        [Environment]::CurrentDirectory = $sshSavedCwd
        Pop-Location
    }

    # 補完の候補。名前の順 (大文字小文字を問わない) は pjp-fox pjp-lynx pjp-otter PJP-Raiden web。scp が並べるファイルの補完が混ざらないよう、
    # 空のディレクトリで流す
    $sshComp = New-SshHome @{
        'config'                = @('Include config.d/*.ssh_config')
        'config.d/a.ssh_config' = @('Host web pjp-lynx', 'Host pjp-fox', 'Host pjp-otter')
        'config.d/b.ssh_config' = @('Host PJP-Raiden')
    }
    $sshEmptyCwd = Join-Path $sshRoot 'empty-cwd'
    $null = New-Item -ItemType Directory -Force -Path $sshEmptyCwd
    Push-Location -LiteralPath $sshEmptyCwd
    try {
        Test-Case 'ssh の補完: 宛先の空の語には、Host をみな名前の順 (大文字小文字を問わない) に出す' 'pjp-fox pjp-lynx pjp-otter PJP-Raiden web' { Format-SshCompletion ssh }
        Test-Case 'ssh の補完: 打ちかけの語で、大文字小文字を問わずに前方一致で絞る' 'pjp-fox pjp-lynx pjp-otter PJP-Raiden | pjp-lynx' { "$(Format-SshCompletion ssh -Word 'pj') | $(Format-SshCompletion ssh -Word 'PJP-L')" }
        Test-Case 'ssh の補完: 当たる Host が無ければ何も出さない (ファイルの補完に任せる)' '' { Format-SshCompletion ssh -Word 'zzz' }
        Test-Case 'ssh の補完: user@ の後ろで絞り、user@ を残す (最後の @ で切る)' 'me@pjp-fox me@pjp-lynx me@pjp-otter me@PJP-Raiden | a@b@web' {
            "$(Format-SshCompletion ssh -Word 'me@pj') | $(Format-SshCompletion ssh -Word 'a@b@w')"
        }
        Test-Case 'ssh の補完: 値を取るオプションとその値の後の語は宛先' 'pjp-fox pjp-lynx pjp-otter PJP-Raiden' { Format-SshCompletion ssh -Arguments '-p', '22', '-l', 'me' -Word 'pj' }
        Test-Case 'ssh の補完: 値を取るオプション (-p・-i・-F・-o・-l) の値には出さない' '||||' {
            @('-p', '-i', '-F', '-o', '-l' | ForEach-Object { Format-SshCompletion ssh -Arguments $_ -Word 'w' }) -join '|'
        }
        Test-Case 'ssh の補完: まとめたフラグの最後が値を取るオプション (-vp) なら、次の語はその値' '' { Format-SshCompletion ssh -Arguments '-vp' -Word 'w' }
        Test-Case 'ssh の補完: 値をくっつけたオプション (-p22・-vp22) の次の語は宛先' 'web | web' { "$(Format-SshCompletion ssh -Arguments '-p22' -Word 'w') | $(Format-SshCompletion ssh -Arguments '-vp22' -Word 'w')" }
        Test-Case 'ssh の補完: ssh の -s (サブシステム) は値を取らない' 'web' { Format-SshCompletion ssh -Arguments '-s' -Word 'w' }
        Test-Case 'ssh の補完: -J の値 (踏み台) にも Host を出す' 'pjp-fox pjp-lynx pjp-otter PJP-Raiden | web' { "$(Format-SshCompletion ssh -Arguments '-J' -Word 'pj') | $(Format-SshCompletion ssh -Arguments '-vJ' -Word 'w')" }
        Test-Case 'ssh の補完: 宛先の後ろ (コマンド) には出さない' '' { Format-SshCompletion ssh -Arguments 'pjp-fox' -Word 'w' }
        Test-Case 'ssh の補完: 宛先の後ろもオプションとして読む (ssh <宛先> -J の値に出す)' 'web' { Format-SshCompletion ssh -Arguments 'pjp-fox', '-J' -Word 'w' }
        Test-Case 'ssh の補完: コマンドが始まった後の -J はコマンドの引数 (出さない)' '' { Format-SshCompletion ssh -Arguments 'pjp-fox', 'ls', '-J' -Word 'w' }
        Test-Case 'ssh の補完: -- の後の語は宛先' 'web' { Format-SshCompletion ssh -Arguments '--' -Word 'w' }
        Test-Case 'ssh の補完: -- の後の宛先の後ろはコマンド (-J も読まない)' '' { Format-SshCompletion ssh -Arguments '--', 'pjp-fox', '-J' -Word 'w' }
        Test-Case 'ssh の補完: 打ちかけのオプション (-lme@pj) には出さない' '' { Format-SshCompletion ssh -Word '-lme@pj' }

        Test-Case 'scp の補完: オペランドには host: の形で出す' 'pjp-fox: pjp-lynx: pjp-otter: PJP-Raiden:' { Format-SshCompletion scp -Word 'pj' }
        Test-Case 'scp の補完: 2 つ目のオペランド (送り先) にも出す' 'web:' { Format-SshCompletion scp -Arguments 'local.txt' -Word 'w' }
        Test-Case 'scp の補完: user@ を残して host: の形で出す' 'me@web:' { Format-SshCompletion scp -Word 'me@w' }
        Test-Case 'scp の補完: 値を取るオプション (-P) の後のオペランドに出し、値には出さない' 'web: | ' { "$(Format-SshCompletion scp -Arguments '-P', '22' -Word 'w') | $(Format-SshCompletion scp -Arguments '-P' -Word 'w')" }
        Test-Case 'scp の補完: scp の -p (時刻を残す) は値を取らない' 'web:' { Format-SshCompletion scp -Arguments '-p' -Word 'w' }
        Test-Case 'scp の補完: -J の値には名前だけ (host: にしない)' 'web' { Format-SshCompletion scp -Arguments '-J' -Word 'w' }
        Test-Case 'scp の補完: : / \ の後ろに @ がある語 (遠くのパス・手元のパス) には出さない' '||' {
            @('web:/x@w', 'dir/a@w', 'dir\a@w' | ForEach-Object { Format-SshCompletion scp -Word $_ }) -join '|'
        }
        Test-Case 'scp の補完: 最初のオペランドの後ろは、- で始まる語もオペランド (-i の次にも出す)' 'web:' { Format-SshCompletion scp -Arguments 'a.txt', '-i' -Word 'w' }

        Test-Case 'sftp の補完: 宛先には名前だけ出す' 'web' { Format-SshCompletion sftp -Word 'w' }
        Test-Case 'sftp の補完: 値を取るオプション (-P・-b) の後の宛先に出し、値には出さない' 'web | ' { "$(Format-SshCompletion sftp -Arguments '-P', '22', '-b', 'batch.txt' -Word 'w') | $(Format-SshCompletion sftp -Arguments '-b' -Word 'w')" }
        Test-Case 'sftp の補完: sftp の -s (サブシステム) は値を取る' '' { Format-SshCompletion sftp -Arguments '-s' -Word 'w' }
        Test-Case 'sftp の補完: 2 つ目のオペランド (手元のファイル) には出さない' '' { Format-SshCompletion sftp -Arguments 'web' -Word 'w' }
        Test-Case 'sftp の補完: -J の値にも出す' 'web' { Format-SshCompletion sftp -Arguments '-J' -Word 'w' }

        # 大文字小文字だけ違う名前はどちらも出し、打った字と大文字小文字まで合う名前を先に出す (正しく打った web を Web に替えない)。
        # 合うものどうしは名前の順 (大文字小文字を問わない。同じなら序数で、大文字が先)
        $sshCaseHome = New-SshHome @{ 'config' = @('Host Web', 'Host web') }
        Test-Case 'ssh の補完: 大文字小文字だけ違う名前はどちらも出し、打った字と大文字小文字まで合う名前を先に出す' 'web Web | Web web | Web web' {
            "$(Format-SshCompletion ssh -Word 'web' -HomeDir $sshCaseHome) | $(Format-SshCompletion ssh -Word 'We' -HomeDir $sshCaseHome) | $(Format-SshCompletion ssh -HomeDir $sshCaseHome)"
        }

        # 引用符で始めた語 (PowerShell 7 は閉じる引用符まで足して渡す) は、引用符を外して絞る。候補は囲みの要るときだけ囲む
        Test-Case 'ssh の補完: 引用符で始めた語も、引用符を外して絞る' "pjp-fox pjp-lynx pjp-otter PJP-Raiden | me@web: | web" {
            "$(Format-SshCompletion ssh -Word "'pj'") | $(Format-SshCompletion scp -Word '"me@w') | $(Format-SshCompletion sftp -Word "'w")"
        }

        $sshOdd = New-SshHome @{ 'config' = @("Host a;b it's") }
        Test-Case 'ssh の補完: PowerShell の引数として打てない字を含む名前は ''…'' で囲む' "'a;b' 'it''s'" { Format-SshCompletion ssh -HomeDir $sshOdd }
        Test-Case 'ssh の補完: 一覧の字 (ListItemText) は user@ と囲みを除き、scp は host: の形' 'a;b | web:' {
            "$(@(Get-DotfilesSshCompletion -Command ssh -WordToComplete 'me@a' -HomeDir $sshOdd | ForEach-Object { $_.ListItemText }) -join ' ') | $(@(Get-DotfilesSshCompletion -Command scp -WordToComplete 'me@w' -HomeDir $sshComp | ForEach-Object { $_.ListItemText }) -join ' ')"
        }
        Test-Case 'ssh の補完: 説明 (ToolTip) は名前を見つけたファイル' ([IO.Path]::Combine($sshComp, '.ssh', 'config.d', 'b.ssh_config')) {
            @(Get-DotfilesSshCompletion -Command ssh -WordToComplete 'PJP-R' -HomeDir $sshComp | ForEach-Object { $_.ToolTip }) -join ' '
        }
    } finally {
        Pop-Location
    }

    # scp は、Host の候補の後ろに手元のファイルの補完を並べる (オペランドは手元のファイルでもよい)
    $sshFileCwd = Join-Path $sshRoot 'file-cwd'
    $null = New-Item -ItemType Directory -Force -Path $sshFileCwd
    Set-Content -LiteralPath (Join-Path $sshFileCwd 'web.key') -Value '' -Encoding utf8
    Push-Location -LiteralPath $sshFileCwd
    try {
        Test-Case 'scp の補完: Host (host:) の後ろに手元のファイルの補完を並べる' "web: .${sep}web.key" { Format-SshCompletion scp -Word 'w' }
        Test-Case 'ssh の補完: ssh の宛先には手元のファイルを並べない' 'web' { Format-SshCompletion ssh -Word 'w' }
    } finally {
        Pop-Location
    }

    # 子の pwsh の Tab の補完 (dotfiles.ps1 が登録した completer)。オプションの値ではファイルの補完に落ちる
    $sshTabOut = @(Invoke-SshTabChild -HomeDir $sshComp -UserProfile $sshComp -Start $sshFileCwd -Body @'
Show-Tab 'ssh pj'
Show-Tab 'ssh.exe pj'
Show-Tab 'scp me@w'
Show-Tab 'scp w'
Show-Tab 'sftp -P 22 w'
Show-Tab 'ssh -i w'
Show-Tab "ssh 'pj"
'@)
    Test-Case 'ssh の Tab: ssh の後に Host が出る' 'ssh pj=pjp-fox pjp-lynx pjp-otter PJP-Raiden' { $sshTabOut | Where-Object { $_ -like 'ssh pj=*' } }
    Test-Case 'ssh の Tab: ssh.exe の後にも Host が出る' 'ssh.exe pj=pjp-fox pjp-lynx pjp-otter PJP-Raiden' { $sshTabOut | Where-Object { $_ -like 'ssh.exe pj=*' } }
    Test-Case 'ssh の Tab: scp の後に user@host: が出る' 'scp me@w=me@web:' { $sshTabOut | Where-Object { $_ -like 'scp me@w=*' } }
    Test-Case 'ssh の Tab: scp は host: の後ろに手元のファイルを並べる' "scp w=web: .${sep}web.key" { $sshTabOut | Where-Object { $_ -like 'scp w=*' } }
    Test-Case 'ssh の Tab: sftp の値を取るオプションの後に Host が出る' 'sftp -P 22 w=web' { $sshTabOut | Where-Object { $_ -like 'sftp -P 22 w=*' } }
    Test-Case 'ssh の Tab: -i の値はファイルの補完に落ちる (Host は出ない)' "ssh -i w=.${sep}web.key" { $sshTabOut | Where-Object { $_ -like 'ssh -i w=*' } }
    Test-Case "ssh の Tab: 引用符で始めた語 (ssh 'pj) にも Host が出る" "ssh 'pj=pjp-fox pjp-lynx pjp-otter PJP-Raiden" { $sshTabOut | Where-Object { $_ -like "ssh 'pj=*" } }
    Test-Case 'ssh の Tab: 誤りを出さない' '' { @($sshTabOut | Where-Object { $_ -notlike '*=*' }) -join ' | ' }

    # 読み込んだ後に足した Host も出る (読み込むときに読まず、Tab のときに読む)
    $sshLazy = New-SshHome @{ 'config' = @('Include config.d/*.ssh_config'); 'config.d/a.ssh_config' = @('Host pjp-old') }
    $sshLazyOut = @(Invoke-SshTabChild -HomeDir $sshLazy -UserProfile $sshLazy -Start $sshEmptyCwd -Body @'
Set-Content -LiteralPath ([IO.Path]::Combine($env:USERPROFILE, '.ssh', 'config.d', 'b.ssh_config')) -Value 'Host pjp-new' -Encoding utf8
Show-Tab 'ssh pjp-'
'@)
    Test-Case 'ssh の Tab: 読み込んだ後に足した Host も出る (Tab のときに読む)' 'ssh pjp-=pjp-new pjp-old' { $sshLazyOut -join ' | ' }

    # Windows の OpenSSH は %USERPROFILE%\.ssh を読む (Windows PowerShell 5.1 の $HOME は HOMEDRIVE・HOMEPATH から引き、%USERPROFILE% と違うことがある)
    $sshFromHome = New-SshHome @{ 'config' = @('Host from-home') }
    $sshFromProfile = New-SshHome @{ 'config' = @('Host from-profile') }
    $sshPrefOut = @(Invoke-SshTabChild -HomeDir $sshFromHome -UserProfile $sshFromProfile -Start $sshEmptyCwd -Body "Show-Tab 'ssh from-'")
    Test-Case 'ssh の Tab: $HOME と違っても %USERPROFILE% の .ssh を読む' 'ssh from-=from-profile' { $sshPrefOut -join ' | ' }
    if ($sep -ne '\') {
        $sshNoProfileOut = @(Invoke-SshTabChild -HomeDir $sshFromHome -UserProfile '' -Start $sshEmptyCwd -Body "Show-Tab 'ssh from-'")
        Test-Case 'ssh の Tab: USERPROFILE が無ければ $HOME の .ssh を読む (Linux の pwsh)' 'ssh from-=from-home' { $sshNoProfileOut -join ' | ' }
    } else {
        Write-Host 'skip ssh の Tab: USERPROFILE が無ければ $HOME の .ssh を読む (Windows では USERPROFILE を消さない)'
    }

    # .ssh が無ければ、何も出さずにファイルの補完に落ちる (誤りも出さない)
    $sshNoSshOut = @(Invoke-SshTabChild -HomeDir $sshNoSsh -UserProfile $sshNoSsh -Start $sshFileCwd -Body "Show-Tab 'ssh w'")
    Test-Case 'ssh の Tab: .ssh が無ければファイルの補完に落ちる' "ssh w=.${sep}web.key" { $sshNoSshOut -join ' | ' }
} finally {
    Remove-Item -LiteralPath $sshRoot -Recurse -Force -ErrorAction SilentlyContinue
}

# dotfiles.ps1 は Windows PowerShell 5.1 も読む ($PROFILE から dot-source する)。5.1 は BOM の無い UTF-8 を CP932 として読み、日本語のコメントの
# 次の行を黙って読み飛ばすことがある。7 にしか無い書き方のうち ??・?.・三項演算子・&&・|| は 5.1 で構文エラーになり、profile のどこも動かない。
# -AsHashtable と Join-Path の 3 つ目の引数は、5.1 ではその文が引数の誤りで落ちる
Test-Case 'dotfiles.ps1: BOM 付きの UTF-8 で保存してある (BOM は 1 つだけ)' 'EF BB BF 23 20' {
    $bytes = [IO.File]::ReadAllBytes($dotfiles)
    ($bytes[0..4] | ForEach-Object { '{0:X2}' -f $_ }) -join ' '
}
Test-Case 'dotfiles.ps1: PowerShell 7 にしか無い書き方 (??・?.・三項演算子・&&・||・-AsHashtable) を使っていない' '' {
    $tokens = $null
    $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($dotfiles, [ref]$tokens, [ref]$errors)
    $bad = @('QuestionQuestion', 'QuestionQuestionEquals', 'QuestionDot', 'QuestionLBracket', 'AndAnd', 'OrOr', 'QuestionMark')
    @($tokens | Where-Object { ("$($_.Kind)" -in $bad) -or ($_.Text -eq '-AsHashtable') } |
            ForEach-Object { "$($_.Text)@$($_.Extent.StartLineNumber)" }) -join ' '
}
# Join-Path に 3 つ目の引数 (位置で 3 つ目、か -AdditionalChildPath) を渡している行の番号。5.1 の Join-Path は -Path と -ChildPath の 2 つまで。
# 名前を付けた引数 (-Path $a -ChildPath $b) とスイッチ (-Resolve) は位置の引数に数えない
function Get-JoinPathThirdArgumentLine {
    param([string]$Script)
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($Script, [ref]$null, [ref]$null)
    @($ast.FindAll({
                param($n)
                ($n -is [System.Management.Automation.Language.CommandAst]) -and ($n.GetCommandName() -eq 'Join-Path')
            }, $true) | Where-Object {
            $positional = 0
            $value = $false
            $additional = $false
            foreach ($element in @($_.CommandElements | Select-Object -Skip 1)) {
                if ($value) {
                    $value = $false
                    continue
                }
                if ($element -is [System.Management.Automation.Language.CommandParameterAst]) {
                    # -AdditionalChildPath は略した形 (-a・-add など) も同じ
                    if ($element.ParameterName -and 'AdditionalChildPath'.StartsWith($element.ParameterName, [System.StringComparison]::OrdinalIgnoreCase)) { $additional = $true }
                    # 値を取る引数 (-Path・-ChildPath・-Credential など) は、-Path:x の形でなければ次の語が値。スイッチは値を取らない
                    if ($null -eq $element.Argument -and $element.ParameterName -notin 'Resolve', 'Verbose', 'Debug') { $value = $true }
                    continue
                }
                $positional++
            }
            $additional -or ($positional -gt 2)
        } | ForEach-Object { $_.Extent.StartLineNumber }) -join ' '
}
Test-Case 'Join-Path の 3 つ目の引数の検査: 位置の 3 つ目と -AdditionalChildPath を見つけ、名前を付けた引数とスイッチは数えない' '2 3 |' {
    $flagged = Get-JoinPathThirdArgumentLine -Script ("Join-Path `$a `$b`nJoin-Path `$a `$b `$c`nJoin-Path `$a `$b -AdditionalChildPath `$c")
    $clean = Get-JoinPathThirdArgumentLine -Script ("Join-Path -Path `$a -ChildPath `$b`nJoin-Path `$a `$b -Resolve`nJoin-Path -Resolve `$a `$b`nJoin-Path -Path:`$a `$b")
    "$flagged |$clean"
}
Test-Case 'dotfiles.ps1: Join-Path に 3 つ目の引数を渡していない (5.1 は 2 つまで)' '' {
    Get-JoinPathThirdArgumentLine -Script ([IO.File]::ReadAllText($dotfiles))
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
