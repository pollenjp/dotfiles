# dotfiles の win/powershell/dotfiles.ps1 から配る、PowerShell の共有設定。
# $PROFILE から dot-source で読む (読み込み方は win/README.md の「PowerShell」)。
#
# BOM 付きの UTF-8 で保存すること。Windows PowerShell 5.1 は BOM の無い UTF-8 を
# CP932 として読み、日本語コメントの次の行を黙って読み飛ばすことがある。

# 始まりの場所。対話の PowerShell が System32 ($env:SystemRoot\System32) で起動したら $HOME へ移す (win/README.md の
# 「始まりの場所」)。スタートメニュー・タスクバーの「PowerShell LTS」(MSIX) から開くと、Windows が起こした pwsh を既定のターミナル
# (Windows Terminal) のタブに引き渡すだけなので、Windows Terminal の profile の startingDirectory が効かず System32 のまま始まる
# (starship もそこを走査して「Scanning current directory timed out」を出す)。
#
# 移すのは対話の起動だけ。コマンドラインの引数 (起動した exe の後ろ) が、下の表の値を取らないスイッチだけ (引数なしも) のときに
# 対話とみなす。-Command・-c・-File・-f・-EncodedCommand・script のパス・-NonInteractive・知らない引数が 1 つでもあれば移さない。標準入力を
# 受けている (echo … | pwsh のように、コマンドを標準入力から読む) ときも移さない
# (hook・道具・runner・CI は pwsh -Command / -File で profile を読み、作業ディレクトリに頼る。[Environment]::UserInteractive は
# pwsh -Command でも True なので使えない)。ほかに、host が ConsoleHost (VS Code の拡張の host などは除く) で、今の場所が FileSystem の
# System32 (大文字小文字と末尾の \ を問わない) のときだけ。starship の init ($PROFILE でこの script より前) は prompt の関数を置くだけで
# 走査しない。走査は profile を読み終えた後の最初の prompt なので、ここで移せば System32 を走査しない。
$DotfilesInteractiveStartSwitches = @('-nologo', '-noexit', '-login', '-l', '-interactive', '-i', '-sta', '-mta', '-noprofileloadtime')

# 引数 (起動した exe・dll の後ろ) が対話の起動か。/NoLogo・--nologo のように / や -- で始まる形も - の形に寄せて比べる
function Test-DotfilesInteractiveStartArgs {
    param([string[]]$Arguments)
    foreach ($arg in @($Arguments)) {
        $name = "$arg".ToLowerInvariant()
        if ($name.StartsWith('--')) { $name = $name.Substring(1) }
        elseif ($name.StartsWith('/')) { $name = '-' + $name.Substring(1) }
        if ($DotfilesInteractiveStartSwitches -notcontains $name) { return $false }
    }
    return $true
}

# 移す先 ($HOME) を返す。移さないなら何も返さない
function Get-DotfilesStartLocation {
    param(
        [string]$Location,
        [string]$Provider,
        [string]$SystemRoot,
        [string[]]$Arguments,
        [string]$HostName,
        [bool]$InputRedirected,
        [string]$HomeDir
    )
    if ($HostName -ne 'ConsoleHost' -or $Provider -ne 'FileSystem' -or $InputRedirected) { return }
    if (-not $SystemRoot -or -not $Location -or -not $HomeDir) { return }
    $system32 = (Join-Path $SystemRoot 'System32').TrimEnd('\', '/')
    if (-not [string]::Equals($Location.TrimEnd('\', '/'), $system32, [System.StringComparison]::OrdinalIgnoreCase)) { return }
    if (-not (Test-DotfilesInteractiveStartArgs -Arguments $Arguments)) { return }
    if (-not (Test-Path -LiteralPath $HomeDir -PathType Container)) { return }
    $HomeDir
}

function Invoke-DotfilesStartLocation {
    try {
        $target = Get-DotfilesStartLocation -Location $PWD.ProviderPath -Provider $PWD.Provider.Name -SystemRoot $env:SystemRoot `
            -Arguments @([Environment]::GetCommandLineArgs() | Select-Object -Skip 1) -HostName $Host.Name -InputRedirected ([Console]::IsInputRedirected) -HomeDir $HOME
        if ($target) { Set-Location -LiteralPath $target }
    } catch {
        # 始まりの場所で profile の残りを止めない
    }
}
Invoke-DotfilesStartLocation

# e でシェルを抜ける。WSL の fish の abbr (nix/home/modules/fish.nix) と bash の alias
# (nix/home/modules/bash.nix) の e と同じ。下の略語の表 ($DotfilesAbbr) にも同じ中身で置く。
# exit はコマンドではなくキーワードなので、Set-Alias では指せない (e を打つと
# 「The term 'exit' is not recognized」になる)。function にすれば、プロンプトで打った
# e の中の exit がセッションを終わらせる。
function e { exit }

# Claude Code・Antigravity (agy)・Codex CLI。単一バイナリ agent-selector.exe (runner の手順 agent-selector が
# nix/pkgs/agent-selector から作って %LOCALAPPDATA%\dotfiles\bin に置く) を、短縮形・別名から呼び分ける。
# 組み立てるコマンド行をいつも見せ、コマンド / アカウント・effort・モデル・権限等を矢印キーで選んで起こす。
# effort と model の既定は値を明示する (claude は high と claude-opus-5-5、codex は high と gpt-6.2-astra、agy は gemini-4-neon-high
# だけ。nix/pkgs/agent-selector/src/choice.rs)。後ろの引数はそのまま透過する。
# WSL の fish の abbr (nix/home/modules/fish.nix)・bash の alias (nix/home/modules/bash.nix)・下の略語の表 ($DotfilesAbbr) と
# 名前・中身をそろえる (`as` は /usr/bin/as と衝突するため作らない)。herdr-app の prefix の mod
# (win/herdr-app/mods/pjp-prefix/main.js の CLAUDE) は画面を挟まず、selector の既定と同じ引数で直に claude を起こす。
function c { agent-selector claude @args }
function cs { agent-selector claude @args }
function claude-selector { agent-selector claude @args }

function a { agent-selector agy @args }
function agy-selector { agent-selector agy @args }

function x { agent-selector codex @args }
function codex-selector { agent-selector codex @args }

# agent-selector の呼び口。PSReadLine のある対話の PowerShell で、選んだコマンド行を history に入れてから打つ (上矢印で打ち直せる)。
# 上の c・a・x などはどれも agent-selector <claude|agy|codex> を呼び、PowerShell は PATH の agent-selector.exe より先にこの function を引く。
#
#   1. agent-selector.exe に --emit-line <一時ファイル> を付けて呼ぶ。selector は起こさず、組み立てた 1 行 (PowerShell の書き方) を
#      書いて 0 で終わる
#   2. 0 で 1 行があれば PSReadLine の history に入れ (Add-DotfilesAgentSelectorHistory)、Invoke-Expression で打つ
#      ($LASTEXITCODE は打ったコマンドのもの)
#
# - やめた (130)・端末でない (2) など 0 でなければ、何も打たない ($LASTEXITCODE は selector のもの)。0 でもファイルが空 (使い方を出した・
#   1 行に書き表せない引数があって selector が今どおり起こした) なら何も打たない
# - CR を含む行は history に入れずに打つ (PSReadLine は history のファイルを読み戻すときに CR で行を割り、次の PowerShell で 2 項目になる)。
#   改行 (LF) は行末の ` で継いで 1 項目のまま読み戻すので入れる
# - 呼んだ行 (c や、略語を広げた agent-selector claude) も history に残る (PSReadLine に、history の項目を消す口が無い)
# - PSReadLine を読み込んでいない PowerShell (script・CI) と、外のコマンドへ引数を Legacy の形で渡す PowerShell (5.1・7.3 より前・
#   $PSNativeCommandArgumentPassing が Legacy) では、今どおり selector が起こす (Legacy では 1 行の中の " が消え、打ち直すと selector が
#   渡したのと違う引数になる)
#
# fish・bash の同じ function は nix/pkgs/agent-selector/shell/ (どれも同じ流れ。突き合わせは win/runner/tests/claude_parity.rs、振る舞いの
# 試験は win/powershell/dotfiles.Tests.ps1)。
function agent-selector {
    $exe = Get-DotfilesAgentSelectorExe
    if (-not $exe) {
        Write-Error 'agent-selector: PATH に agent-selector.exe がありません (dotfiles apply --steps agent-selector で置く)'
        $global:LASTEXITCODE = 127
        return
    }
    $passing = Get-Variable -Name PSNativeCommandArgumentPassing -ValueOnly -ErrorAction SilentlyContinue
    if (-not (Get-Module -Name PSReadLine) -or "$passing" -notin @('Standard', 'Windows')) {
        & $exe @args
        return
    }
    $file = [System.IO.Path]::GetTempFileName()
    try {
        & $exe --emit-line $file @args
        if ($LASTEXITCODE -ne 0) { return }
        $line = [System.IO.File]::ReadAllText($file, [System.Text.UTF8Encoding]::new($false))
    } finally {
        Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
    }
    if (-not $line) { return }
    if (-not $line.Contains("`r")) {
        Add-DotfilesAgentSelectorHistory -Line $line
    }
    Invoke-Expression $line
}

# agent-selector.exe の在りか (PATH の Application。function agent-selector を引かないように型を絞る)。無ければ何も返さない
function Get-DotfilesAgentSelectorExe {
    $found = @(Get-Command -Name agent-selector -CommandType Application -ErrorAction SilentlyContinue)
    if ($found.Count -gt 0) { $found[0].Source }
}

# PSReadLine の history に 1 行を入れる (history のファイルにも書く)。PSReadLine がまだ history を用意していない PowerShell (ReadLine を
# 一度も動かしていない) では例外になるので、入れずに抜ける (行は打つ)
function Add-DotfilesAgentSelectorHistory {
    param([string]$Line)
    try {
        [Microsoft.PowerShell.PSConsoleReadLine]::AddToHistory($Line)
    } catch {
        Write-Verbose "agent-selector: history に入れられませんでした ($($_.Exception.Message))"
    }
}

# 略語の展開 (WSL の fish の abbr に似せる)。上の e・c・cs … codex-selector を、打った所 (入力行の中) で中身に広げてから実行する。
# 何をどこで広げるか・キー・fish との違いは win/README.md の「略語を広げる」。
#
# 表の中身は上の function とそろえる (function の本体は「表の中身 @args」、e は exit。
# win/powershell/dotfiles.Tests.ps1 が突き合わせる)。function は消さない (script や PSReadLine の無い所でも今どおり動かす)。
# 大文字小文字を区別する (fish の abbr と同じ。@{} は区別しないので、Dictionary を Ordinal で作る)。
$DotfilesAbbr = [System.Collections.Generic.Dictionary[string, string]]::new([System.StringComparer]::Ordinal)
$DotfilesAbbr.Add('e', 'exit')
$DotfilesAbbr.Add('c', 'agent-selector claude')
$DotfilesAbbr.Add('cs', 'agent-selector claude')
$DotfilesAbbr.Add('claude-selector', 'agent-selector claude')
$DotfilesAbbr.Add('a', 'agent-selector agy')
$DotfilesAbbr.Add('agy-selector', 'agent-selector agy')
$DotfilesAbbr.Add('x', 'agent-selector codex')
$DotfilesAbbr.Add('codex-selector', 'agent-selector codex')

# 入力行 $Line のカーソル $Cursor の直前で終わる語が、コマンドの名前の位置にあり表 $Table にあれば、置き換える所 (Start・Length) と
# 中身 (Text) を返す (広げないなら何も返さない)。コマンドの位置かは構文で見る: 行を PowerShell の Parser で読み、名前がカーソルの
# 位置で終わるコマンド (CommandAst) を探す。& と . で呼ぶ形 (& hr・. hr) は広げない。名前は打った字のまま表と比べるので、引用符で
# 囲んだ名前は広がらない。引数・変数・コメントはコマンドの名前でないので広げない。PSReadLine には触れない (dotfiles.Tests.ps1 が確かめる)。
function Get-DotfilesAbbrExpansion {
    param(
        [Parameter(Mandatory)][AllowEmptyString()][string]$Line,
        [Parameter(Mandatory)][int]$Cursor,
        [Parameter(Mandatory)][System.Collections.Generic.Dictionary[string, string]]$Table
    )
    # カーソルの前が表の語で終わらなければ、構文を読まずに返す (カーソルで終わる名前が表の語になることはない)。貼り付けた長い行で、
    # 広げるきっかけのキーのたびに行全体を読まないため
    if ($Cursor -lt 1 -or $Cursor -gt $Line.Length) { return }
    $before = $Line.Substring(0, $Cursor)
    $endsWithAbbr = $false
    foreach ($abbr in $Table.Keys) {
        if ($before.EndsWith($abbr, [System.StringComparison]::Ordinal)) { $endsWithAbbr = $true; break }
    }
    if (-not $endsWithAbbr) { return }
    $tokens = $null
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($Line, [ref]$tokens, [ref]$errors)
    $command = $ast.Find({
            param($node)
            ($node -is [System.Management.Automation.Language.CommandAst]) -and
            ($node.InvocationOperator -eq [System.Management.Automation.Language.TokenKind]::Unknown) -and
            ($node.CommandElements[0].Extent.EndOffset -eq $Cursor)
        }, $true)
    if ($null -eq $command) { return }
    $name = $command.CommandElements[0].Extent
    $text = $null
    if (-not $Table.TryGetValue($name.Text, [ref]$text)) { return }
    # 中身の頭がキーワード (e の exit) なら、広げた後の行でもキーワードとして読まれるときだけ広げる。| の後と ( の中 (7 では && || の
    # 後も) では、キーワードがコマンドの名前として読まれ (exit というコマンドは無いので落ちる)、function (e) を呼ぶときと動きが変わる。
    # 文字列の中の $( ) のトークンは、文字列のトークンの NestedTokens にある
    $afterTokens = $null
    $null = [System.Management.Automation.Language.Parser]::ParseInput($Line.Substring(0, $name.StartOffset) + $text + $Line.Substring($name.EndOffset), [ref]$afterTokens, [ref]$errors)
    $all = [System.Collections.Generic.List[System.Management.Automation.Language.Token]]::new($afterTokens)
    for ($i = 0; $i -lt $all.Count; $i++) {
        if ($all[$i] -is [System.Management.Automation.Language.StringExpandableToken] -and $all[$i].NestedTokens) { $all.AddRange($all[$i].NestedTokens) }
        if ($all[$i].Extent.StartOffset -eq $name.StartOffset -and
            [System.Management.Automation.Language.TokenTraits]::HasTrait($all[$i].Kind, [System.Management.Automation.Language.TokenFlags]::Keyword) -and
            -not ($all[$i].TokenFlags -band [System.Management.Automation.Language.TokenFlags]::Keyword)) { return }
    }
    [pscustomobject]@{ Start = $name.StartOffset; Length = $name.Text.Length; Text = $text }
}

# PSReadLine の入力行で、カーソルの直前の略語を広げる (下の割り当てから呼ぶ)。字を選んでいる間は広げない。
# 置き換えは 1 回の Undo (Ctrl+Z) で戻る。
function Invoke-DotfilesAbbrExpansion {
    $line = $null
    $cursor = $null
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
    $selectionStart = $null
    $selectionLength = $null
    [Microsoft.PowerShell.PSConsoleReadLine]::GetSelectionState([ref]$selectionStart, [ref]$selectionLength)
    if ($selectionLength -gt 0) { return }
    $expansion = Get-DotfilesAbbrExpansion -Line $line -Cursor $cursor -Table $DotfilesAbbr
    if ($null -ne $expansion) {
        [Microsoft.PowerShell.PSConsoleReadLine]::Replace($expansion.Start, $expansion.Length, $expansion.Text)
    }
}

# Vi モードの今のモードを、カーソルの形で示す (下の割り当てから呼ぶ)。コマンドモードはブロック、挿入モードは縦棒 (どちらも点滅しない)。
# カーソルの形を替える列 (DECSCUSR: ESC [ N SP q) を端末へ書く。$Mode は PSReadLine の ViMode (Command・Insert) か、その名前
function Set-DotfilesViModeCursor {
    param([Parameter(Mandatory)]$Mode)
    if ("$Mode" -eq 'Command') { [Console]::Write("$([char]27)[2 q") } else { [Console]::Write("$([char]27)[6 q") }
}

# 割り当ては、PSReadLine を読み込んだ PowerShell でだけする。script・CI (-File・-NonInteractive) の PowerShell はふつう PSReadLine を
# 読み込まないので、割り当てずに抜ける (Get-Module は読み込まないが、Set-PSReadLineKeyHandler は打つと PSReadLine を読み込む)。
# ただし $PROFILE でこの前に読む starship の init は Set-PSReadLineOption を打って PSReadLine を読み込むので、-NoProfile の無い script の
# PowerShell でも、starship が PATH にあれば割り当てる (プロンプトが無いので効かない。カーソルの形は、出力をパイプで受けていなければ書く)。
# 広げるところで落ちても、打ったキーの字を入れる・実行するところは流す (Space や Enter を打てなくしない)。
if (Get-Module -Name PSReadLine) {
    # 入力行を Vi の流儀で編集する (win/README.md の「Vi モード」)。挿入モードで始まり、Esc でコマンドモードに入り、i・a などで挿入モードに
    # 戻る。EditMode を替えると PSReadLine はそのモードの既定の割り当てに戻すので、下の割り当てより前に置く。EditMode が Vi の間の
    # Set-PSReadLineKeyHandler は、-ViMode を付けなければ挿入モードに割り当てる (下の割り当てはどれも挿入モード。コマンドモードは Vi の既定のまま)
    Set-PSReadLineOption -EditMode Vi

    # 今のモードをカーソルの形で示す (Set-DotfilesViModeCursor)。PSReadLine はモードが替わるたびに handler を呼ぶ。-ViModeIndicator Cursor は、
    # 5.1 の PSReadLine 2.0.0 ではカーソルの形を替える列を書かず (コンソールの API でカーソルの大きさを替えるだけ)、ConPTY を通る端末 (herdr-app・
    # Windows Terminal) では形が替わらないので、handler で自分で書く。
    # handler はプロンプトも描き直す (InvokePrompt)。starship の init ($PROFILE で dotfiles.ps1 より先に読む) は、モードが替わるたびにプロンプトを
    # 描き直す handler (starship はコマンドモードでプロンプトの記号を ❮ に替える) を置くが、ここで置き換えるので、同じく描き直す。先の handler を
    # 包まずに置き換えるので、$PROFILE を読み直しても handler は入れ子にならない。出力がパイプなら描き直さない (描く画面が無い)。
    # 最初のプロンプトは挿入モードだが、PSReadLine はモードが替わるまで handler を呼ばないので、読んだときに挿入モードの形にしておく (出力をパイプで
    # 受ける PowerShell には書かない。プロンプトはまだ無いので描き直さない)。
    # プロンプトの色で示すなら、この 2 つの命令を Set-PSReadLineOption -ViModeIndicator Prompt の 1 行に替える (PSReadLine が描き直す。
    # dotfiles.Tests.ps1 のモードの印の試験 (ViModeIndicator・handler・読んだときの縦棒) も直す)
    Set-PSReadLineOption -ViModeIndicator Script -ViModeChangeHandler {
        param($mode)
        Set-DotfilesViModeCursor $mode
        if (-not [Console]::IsOutputRedirected) { [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt() }
    }
    if (-not [Console]::IsOutputRedirected) { Set-DotfilesViModeCursor Insert }

    # Space ; | & ) は、広げてから打った字を入れる。fish の abbr は > と < でも広げるが、PowerShell では > が前の語にくっつき
    # (Write-Output x> $null は x> を出す)、広げると最後の語が変わる。< は PowerShell で使えない。どちらも割り当てない
    Set-PSReadLineKeyHandler -Chord 'Spacebar', ';', '|', '&', ')' -BriefDescription DotfilesAbbrExpandAndInsert -Description '略語を広げてから字を入れる (dotfiles.ps1)' -ScriptBlock {
        param($key, $arg)
        try { Invoke-DotfilesAbbrExpansion } catch { }
        [Microsoft.PowerShell.PSConsoleReadLine]::SelfInsert($key, $arg)
    }
    # Enter は、広げてから実行する
    Set-PSReadLineKeyHandler -Chord Enter -BriefDescription DotfilesAbbrExpandAndAcceptLine -Description '略語を広げてから実行する (dotfiles.ps1)' -ScriptBlock {
        param($key, $arg)
        try { Invoke-DotfilesAbbrExpansion } catch { }
        [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine($key, $arg)
    }
    # Ctrl+Space と Shift+Space は、広げずに空白を入れる (Ctrl+Space は fish の ctrl-space と同じ)。
    # Ctrl+Space は、端末が NUL の字で送ると (herdr-app・hc の端末・WSL から開いたとき) Ctrl+@ として届くので、Ctrl+Spacebar と Ctrl+@ の両方に
    # 割り当てる。PSReadLine の Ctrl+Space の補完 (Vi モードの既定は PossibleCompletions) は使えなくなる。
    # Shift+Space は、IME の切り替えに Ctrl+Space を割り当てた PC (Ctrl+Space を IME が先に取り、PowerShell に届かない) で使う。Windows Terminal・
    # conhost は Shift+Space を Shift 付きの Space のキーで送るので、ここに当たる (割り当てが無くても PSReadLine は字だけを入れて広げないが、
    # 割り当ててキーの一覧 (Get-PSReadLineKeyHandler) に出し、PSReadLine のその振る舞いに頼らない)。herdr-app・hc の端末は Shift+Space をただの
    # 空白の字で送るので、Shift の無い Space として届き、Space と同じに広がる。
    # 空白は Space のキーとして入れる (Space と同じく、選んだ字を置き換え、数引数の数だけ入れる)
    Set-PSReadLineKeyHandler -Chord 'Ctrl+Spacebar', 'Ctrl+@', 'Shift+Spacebar' -BriefDescription DotfilesAbbrInsertSpace -Description '略語を広げずに空白を入れる (dotfiles.ps1)' -ScriptBlock {
        param($key, $arg)
        [Microsoft.PowerShell.PSConsoleReadLine]::SelfInsert([System.ConsoleKeyInfo]::new(' ', [System.ConsoleKey]::Spacebar, $false, $false, $false), $arg)
    }

    # bash (readline) でよく使う行の中の移動と消し方を、挿入モードで bash と同じ動きにする (win/README.md の「bash に似たキー」)。
    # PSReadLine の Emacs モードと同じ関数に割り当てる。Vi の挿入モードの既定では、Ctrl+u (BackwardDeleteInput。5.1 の 2.0.0 は BackwardDeleteLine)
    # のほかは割り当てが無い。
    # - Alt+f・Alt+b: 語の終わりへ・語の頭へ (bash の forward-word・backward-word)
    # - Ctrl+w: 前の空白まで消す (unix-word-rubout。cd foo/bar なら foo/bar を丸ごと)
    # - Alt+d: 語の終わりまで消す (kill-word)
    # - Ctrl+a・Ctrl+e: 行の頭へ・行の終わりへ (beginning-of-line・end-of-line)
    # - Ctrl+k: カーソルから入力の終わりまで消す (kill-line)
    # - Ctrl+u: 入力の頭からカーソルまで消す (unix-line-discard)。Vi の既定の BackwardDeleteInput も同じ所を消すが、消した字を Vi のレジスタに入れる。
    #   ほかの消すキーとそろえて kill ring に入れる関数にする。その関数は PSReadLine 2.2.0 からは BackwardKillInput で、5.1 の 2.0.0 では
    #   BackwardKillLine (2.2.0 からの BackwardKillLine は今の行の頭までを消す別の関数) なので、BackwardKillInput が有るかで選ぶ
    # 消した字はどれも kill ring に入る (bash と同じ。Vi モードには kill ring から貼るキーが無い。win/README.md)。
    # herdr-app の端末は Ctrl+←・Ctrl+→・Ctrl+Backspace を ESC b・ESC f・^W で送り (herdr-app の既定の keys.json の terminal の節)、PowerShell には
    # Alt+b・Alt+f・Ctrl+w として届くので、herdr-app ではこの割り当てがそのキーにも効く。語の区切り (WordDelimiters) はほかのキーにも効くので替えない
    Set-PSReadLineKeyHandler -Chord 'Alt+f' -Function ForwardWord
    Set-PSReadLineKeyHandler -Chord 'Alt+b' -Function BackwardWord
    Set-PSReadLineKeyHandler -Chord 'Ctrl+w' -Function UnixWordRubout
    Set-PSReadLineKeyHandler -Chord 'Alt+d' -Function KillWord
    Set-PSReadLineKeyHandler -Chord 'Ctrl+a' -Function BeginningOfLine
    Set-PSReadLineKeyHandler -Chord 'Ctrl+e' -Function EndOfLine
    Set-PSReadLineKeyHandler -Chord 'Ctrl+k' -Function KillLine
    if ([Microsoft.PowerShell.PSConsoleReadLine].GetMethod('BackwardKillInput')) {
        Set-PSReadLineKeyHandler -Chord 'Ctrl+u' -Function BackwardKillInput
    } else {
        Set-PSReadLineKeyHandler -Chord 'Ctrl+u' -Function BackwardKillLine
    }
}

# Windows の OpenSSH (winget の Microsoft.OpenSSH.Preview) を、dotfiles で固定した版に揃える。
# 中身は同じ場所へ配る Install-OpenSSH.ps1 (win/README.md の「OpenSSH」)。-Check なら確かめるだけ。
# @args で引数をそのまま渡す (-Check / -Version / -Force もスクリプトの引数として効く)。
function Install-OpenSSH { & "$HOME\.config\powershell\Install-OpenSSH.ps1" @args }

# Windows の herdr-app (herdr の desktop app) と herdr-core を、dotfiles が固定した版で、公式の install.ps1 と同じ置き場所に入れる。
# 中身は同じ場所へ配る Install-HerdrApp.ps1 (win/README.md の「herdr-app」)。-Check なら固定どおりかを確かめるだけ。
# 自己更新の取得元は、固定した版だけを載せた手元のフィードに替える。-Uninstall で外す (設定は残す。app と core を止めてから打つ)。
function Install-HerdrApp { & "$HOME\.config\powershell\Install-HerdrApp.ps1" @args }

# Windows の Google 日本語入力 (winget の Google.JapaneseIME) を、dotfiles で固定した版に揃える。
# 中身は同じ場所へ配る Install-GoogleJapaneseInput.ps1 (win/README.md の「Google 日本語入力を入れる」)。-Check なら確かめるだけ。
# 入れる・上げるときは Windows に UAC の確認が出る。上げる前に、日本語入力を使っているアプリをできるだけ閉じる。
function Install-GoogleJapaneseInput { & "$HOME\.config\powershell\Install-GoogleJapaneseInput.ps1" @args }

# Windows の PowerToys (winget の Microsoft.PowerToys) が入っていなければ、user スコープで入れる。
# 中身は同じ場所へ配る Install-PowerToys.ps1 (win/README.md の「PowerToys を入れる」)。-Check なら確かめるだけ。
# 版は固定しない (PowerToys が自分で新しい版を知らせる)。
function Install-PowerToys { & "$HOME\.config\powershell\Install-PowerToys.ps1" @args }

# ssh の Host と port の組を選んで、port forwarding (ssh -NT -L …) をいまの PowerShell の中で張る。
# 中身は同じ場所へ配る Start-PortForward.ps1 (win/README.md の「port forwarding (pf)」)。PowerShell 7 だけで動く。
# pf <Host> で Host を選ぶ画面を飛ばす。張った後は Ctrl+C で止める。WSL・Linux の版は無い。
function pf { & "$HOME\.config\powershell\Start-PortForward.ps1" @args }

# Windows の type-clipboard (クリップボードの文字を選んだ窓へキー入力として打ち込む自作のアプリ) を、dotfiles で固定した版に揃える。
# 中身は同じ場所へ配る Install-TypeClipboard.ps1 (win/README.md の「type-clipboard」)。-Check なら確かめるだけ。
# GitHub の Release から落とし、SHA-256 が合うときだけ置く。入れ替えが要るときは、先に type-clipboard の窓を閉じる (動いていると止まる)。
function Install-TypeClipboard { & "$HOME\.config\powershell\Install-TypeClipboard.ps1" @args }

# Windows の op-reason (WSL の op の Windows の部品。1Password CLI の wrapper の自作の OSS) を、dotfiles で固定した版に揃える。
# 中身は同じ場所へ配る Install-OpReason.ps1 (win/README.md の「op-reason」)。-Check なら確かめるだけ。
# GitHub の Release の zip を、SHA-256 が合うときだけ %LOCALAPPDATA%\Programs\op-reason に展開する。op の呼び出しの途中
# (op-reason.exe が動いている) なら止まるので、終わってから打ち直す。setup --update (受け持ちを runner に切り替えたホストは
# dotfiles apply) でも揃える。-SshRelay per-call|show-only|off で SSH の中継も揃える (op-reason 0.7.0 の op-reason.exe --settings で
# op-reason 自身の task と中継を揃え、0.6.0 までの task は 1 回だけ消して移す。runner はホストの値から渡す。動いているのが中継だけなら、
# 止めて入れ替えて起こし直す。win/README.md の「SSH の中継」)。
function Install-OpReason { & "$HOME\.config\powershell\Install-OpReason.ps1" @args }

# Windows の ntn (Notion の CLI。winget の Notion.ntn) を、dotfiles で固定した版に揃える。
# 中身は同じ場所へ配る Install-Ntn.ps1 (win/README.md の「ntn」)。-Check なら確かめるだけ。
# 入れ替えが要るときは、動いている ntn を先に終わらせる (動いていると止まる)。setup --update でも揃える。
function Install-Ntn { & "$HOME\.config\powershell\Install-Ntn.ps1" @args }

# Windows の Claude Code (winget の Anthropic.ClaudeCode) を、dotfiles で固定した版に揃える。
# 中身は同じ場所へ配る Install-ClaudeCode.ps1 (win/README.md の「Claude Code」)。-Check なら確かめるだけ。
# 入れ替えが要るときは、Windows で開いている Claude Code の会話を先に閉じる (動いていると止まる)。setup --update でも揃える。
function Install-ClaudeCode { & "$HOME\.config\powershell\Install-ClaudeCode.ps1" @args }

# Windows の ghq (winget の x-motemen.ghq) を、dotfiles で固定した版に揃える。下の cdrepo が使う。
# 中身は同じ場所へ配る Install-Ghq.ps1 (win/README.md の「ghq・fzf」)。-Check なら確かめるだけ。
# 入れ替えが要るときは、動いている ghq を先に終わらせる (動いていると止まる)。dotfiles apply (runner の手順 ghq) でも揃える。
function Install-Ghq { & "$HOME\.config\powershell\Install-Ghq.ps1" @args }

# Windows の fzf (winget の junegunn.fzf の portable) を、dotfiles で固定した版に揃える。下の cdrepo が使う。
# 中身は同じ場所へ配る Install-Fzf.ps1 (win/README.md の「ghq・fzf」)。-Check なら確かめるだけ。
# 入れ替えが要るときは、動いている fzf を先に終わらせる (動いていると止まる)。MSI の fzf が入っていれば、外し方を出して何も入れない。
# dotfiles apply (runner の手順 fzf) でも揃える。
function Install-Fzf { & "$HOME\.config\powershell\Install-Fzf.ps1" @args }

# Windows の starship (winget の Starship.Starship の portable) を、dotfiles で固定した版に揃える。$PROFILE の init の 1 行 (runner の手順
# starship-init が足す) が起こすプロンプト。中身は同じ場所へ配る Install-Starship.ps1 (win/README.md の「starship」)。-Check なら確かめるだけ。
# 入れ替えが要るときは、動いている starship を先に終わらせる (動いていると止まる)。MSI の starship が入っていれば、外し方を出して何も入れない。
# dotfiles apply (runner の手順 starship) でも揃える。
function Install-Starship { & "$HOME\.config\powershell\Install-Starship.ps1" @args }

# Windows の winget (アプリ インストーラー) を、dotfiles で固定した版以上に揃える (下げない)。中身は同じ場所へ配る Install-WinGet.ps1
# (win/README.md の「winget」)。-Check なら確かめるだけ。GitHub の microsoft/winget-cli の Release の msixbundle と依存を固定した sha256 で
# 確かめ、Add-AppxPackage でこのユーザーに入れる (UAC を出さない。動いている winget は終わる)。dotfiles apply (runner の手順 winget) でも揃える。
function Install-WinGet { & "$HOME\.config\powershell\Install-WinGet.ps1" @args }

# Windows の Codex CLI (winget の OpenAI.Codex の portable) を、dotfiles で固定した版に揃える。中身は同じ場所へ配る Install-Codex.ps1
# (win/README.md の「Codex CLI」)。-Check なら確かめるだけ。winget は昇格せずに打つ (UAC を出さない)。codex と打てる形は、winget が
# WinGet\Links に置く symlink か、開発者モードが off のときに winget 1.30 が置き場所に置く codex.exe の hardlink のどちらでもよく、どちらも
# 無い形で入っていれば入れ直す。入れ替えが要るときは、動いている codex を先に終わらせる (動いていると止まる)。dotfiles apply (runner の手順 codex。ホストの値の [tools] windowsCodex が on のマシンだけ) でも揃える。
function Install-Codex { & "$HOME\.config\powershell\Install-Codex.ps1" @args }

# Windows の Antigravity (agy。winget の Google.AntigravityCLI の portable) を、dotfiles で固定した版で入れる。中身は同じ場所へ配る
# Install-Agy.ps1 (win/README.md の「Antigravity (agy)」)。-Check なら確かめるだけ。winget は昇格せずに打つ (UAC を出さない)。
# agy は自動更新で上がるため、入っている版の方が新しくても下げない。dotfiles apply (runner の手順 agy。ホストの値の [tools] windowsAgy が
# on のマシンだけ) は入っていないときだけ入れる。
function Install-Agy { & "$HOME\.config\powershell\Install-Agy.ps1" @args }

# ghq の repo を fzf で選び、その repo へ移る。WSL の fish の function と bash の function の cdrepo (nix/home/modules/fish.nix・bash.nix) と
# 同じ動きにそろえる: ghq・fzf が無ければ同じ文で知らせて止まり、ghq list を fzf -1 +m (候補が 1 つならそのまま選ぶ。選べるのは 1 つ) で
# 選び、fzf が 0 で返ったときだけ ghq root の下のその repo へ移る (Esc・Ctrl+C で選ばずに抜けたら移らない)。ghq と fzf は Install-Ghq・
# Install-Fzf (runner の手順 ghq・fzf) が winget で入れる (win/README.md の「cdrepo」)。
# PowerShell の function は終了ステータスを返せない (return 1 は 1 を出力に流す) ので、止めたときは dotfiles 関数と同じく $LASTEXITCODE を
# 1 にする (fish・bash の return 1 に当たる)。fzf で抜けたときの $LASTEXITCODE は fzf のもの (選ばずに抜けると 130)。
# 知らせる文と fzf の引数は、dotfiles.Tests.ps1 が fish.nix・bash.nix の cdrepo と突き合わせる
function cdrepo {
    if (-not (Get-Command -Name ghq -ErrorAction SilentlyContinue)) {
        Write-Host 'ghq is not installed'
        $global:LASTEXITCODE = 1
        return
    }
    if (-not (Get-Command -Name fzf -ErrorAction SilentlyContinue)) {
        Write-Host 'fzf is not installed'
        $global:LASTEXITCODE = 1
        return
    }
    # ghq と fzf (Go) は UTF-8 で書き・読む。PowerShell は外のコマンドの出力を [Console]::OutputEncoding (日本語の Windows の既定は CP932) で
    # 読み、外のコマンドどうしのパイプは $OutputEncoding (5.1 の既定は ASCII) で書き直すので、ASCII でない repo のパスや ghq の root が化けて
    # 移れない。呼ぶ間だけどちらも BOM の無い UTF-8 にし、終わったら戻す (BOM 付きの UTF-8 だと、fzf の入力の頭に BOM が付く)。
    # $OutputEncoding は global を替える: 5.1 は外のコマンドに渡す文字コードを、関数の中で替えた $OutputEncoding からは読まない (5.1 と 7 で
    # 確かめた)。コンソールの無い host で [Console]::OutputEncoding を替えられなければ、替えずに流す
    $utf8 = New-Object System.Text.UTF8Encoding $false
    $pipeEncoding = $global:OutputEncoding
    $consoleEncoding = $null
    try {
        $global:OutputEncoding = $utf8
        try {
            $consoleEncoding = [Console]::OutputEncoding
            [Console]::OutputEncoding = $utf8
        } catch {
            $consoleEncoding = $null
        }
        $repo = ghq list | fzf -1 +m
        if (($LASTEXITCODE -ne 0) -or (-not $repo)) { return }
        $root = ghq root
        if (($LASTEXITCODE -ne 0) -or (-not $root)) { return }
    } finally {
        $global:OutputEncoding = $pipeEncoding
        if ($null -ne $consoleEncoding) {
            try { [Console]::OutputEncoding = $consoleEncoding } catch { }
        }
    }
    # ghq list は / で区切って出す。Windows の Set-Location は \ にそろえる (5.1 と 7 で確かめた)
    Set-Location -LiteralPath (Join-Path "$root" "$repo")
}

# Windows の Tailscale (winget の Tailscale.Tailscale。machine スコープの MSI) を、dotfiles で固定した版で入れる。
# 中身は同じ場所へ配る Install-Tailscale.ps1 (win/README.md の「Tailscale」)。-Check なら確かめるだけ。
# 入れる・上げるときは Windows に UAC の確認が出る (上げる間、Tailscale の接続が少しの間切れる)。入っている版の方が新しければ下げない
# (Tailscale が自分で上がる)。tailnet へのログインは、入れた後にタスクトレイの Tailscale のアイコンから手でする。
function Install-Tailscale { & "$HOME\.config\powershell\Install-Tailscale.ps1" @args }

# Windows の T3 Code (winget の T3Tools.T3Code) を固定した版で入れる。中身は同じ場所へ配る Install-T3Code.ps1 (win/README.md の
# 「T3 Code」)。-Check なら確かめるだけ。user スコープなので UAC の確認は出ない。上げるときは T3 Code を閉じてから打つ。
function Install-T3Code { & "$HOME\.config\powershell\Install-T3Code.ps1" @args }

# Windows の Thorium Reader (winget の EDRLab.Thorium) を固定した版で入れる。中身は同じ場所へ配る Install-Thorium.ps1 (win/README.md の
# 「Thorium Reader」)。-Check なら確かめるだけ。user スコープなので UAC の確認は出ない。上げるときは Thorium Reader を閉じてから打つ。
function Install-Thorium { & "$HOME\.config\powershell\Install-Thorium.ps1" @args }

# Windows の Google Chrome (winget の Google.Chrome) が入っていなければ入れる。中身は同じ場所へ配る Install-Chrome.ps1 (win/README.md の
# 「Google Chrome」)。-Check なら確かめるだけ。版は固定しない (Chrome が自分で上げる)。入れるときは Windows に UAC の確認が 1 回出る。
function Install-Chrome { & "$HOME\.config\powershell\Install-Chrome.ps1" @args }

# Windows の 1Password のデスクトップアプリ (winget の AgileBits.1Password の MSIX) が入っていなければ入れる。中身は同じ場所へ配る
# Install-1Password.ps1 (win/README.md の「1Password」)。-Check なら確かめるだけ。版は固定しない (1Password が自分で上げる)。UAC の確認は出ない。
function Install-1Password { & "$HOME\.config\powershell\Install-1Password.ps1" @args }

# Windows の Claude Desktop (winget の Anthropic.Claude の MSIX) を固定した版で入れる。中身は同じ場所へ配る Install-ClaudeDesktop.ps1
# (win/README.md の「Claude Desktop」)。-Check なら確かめるだけ。入れる・上げるときは Windows に UAC の確認が 1 回出る (管理者の権限で
# 入れないと Cowork が使えない)。上げるときは Claude を終えてから打つ。
function Install-ClaudeDesktop { & "$HOME\.config\powershell\Install-ClaudeDesktop.ps1" @args }

# Windows に sshd (OpenSSH Server) を入れ、Tailscale と localhost からだけ、鍵でだけ SSH で入れる形に揃える。
# 中身は同じ場所へ配る Install-Sshd.ps1 (win/README.md の「sshd」)。-Check なら確かめるだけ。揃えるときは Windows に UAC の確認が
# 1 回出る (sshd を起こし直すと、つないでいる SSH が切れることがある)。鍵は setup が置く写し (%LOCALAPPDATA%\dotfiles\sshd\authorized_keys)
# どおりに置く (受け持ちが WSL のホストは WSL の setup が、runner のホストは dotfiles apply の手順 sshd が置く)。iPhone の Herdr のアプリや hc からつなぐときは、この PC で Herdr を開いたままにしておく。
function Install-Sshd { & "$HOME\.config\powershell\Install-Sshd.ps1" @args }

# winget のアプリ (版を固定しないもの) が入っていなければ入れる。中身は同じ場所へ配る Install-WingetApp.ps1 (win/README.md の
# 「winget のアプリ」)。-Id に winget の ID を渡す (Install-WingetApp -Id voidtools.Everything -Check)。-Check なら確かめるだけ。machine
# スコープのインストーラーは、入れるときに Windows に UAC の確認が出る。
function Install-WingetApp { & "$HOME\.config\powershell\Install-WingetApp.ps1" @args }

# MesloLGM Nerd Font (Nerd Fonts の Release の Meslo.zip の 4 つ) が入っていなければ、このユーザーに入れる。中身は同じ場所へ配る
# Install-NerdFont.ps1 (win/README.md の「Nerd Font」)。-Check なら確かめるだけ。zip と中の字体の SHA-256 は固定。UAC の確認は出ない。
function Install-NerdFont { & "$HOME\.config\powershell\Install-NerdFont.ps1" @args }

# 電源 (電源につないだときの画面を消す・スリープ・休止状態) とスクリーンセーバーを揃える。中身は同じ場所へ配る Set-Power.ps1
# (win/README.md の「電源とスクリーンセーバー」)。-Check なら確かめるだけ。値の既定は画面を消すまで 120 分・スリープ 300 分・
# 休止状態にしない・スクリーンセーバーなし (runner はホストの値の [power] を渡す)。
function Set-Power { & "$HOME\.config\powershell\Set-Power.ps1" @args }

# 日本語の入力方式を Google 日本語入力だけにする (Microsoft IME を外す)。中身は同じ場所へ配る Set-GoogleImeOnly.ps1 (win/README.md の
# 「Microsoft IME を外す」)。-Check なら確かめるだけ。Google 日本語入力が入っていなければ外さない。
function Set-GoogleImeOnly { & "$HOME\.config\powershell\Set-GoogleImeOnly.ps1" @args }

# 既定の文字コード (システム ロケールの ACP・OEMCP・MACCP) を UTF-8 にする。中身は同じ場所へ配る Set-Utf8Locale.ps1 (win/README.md の
# 「UTF-8 の既定の文字コード」)。-Check なら確かめるだけ。UAC の確認が 1 回出て、効くのは再起動の後 (再起動はしない)。
function Set-Utf8Locale { & "$HOME\.config\powershell\Set-Utf8Locale.ps1" @args }

# このユーザーに入った OneDrive を外す (リンクしている・PC 全体に入っていれば外さない)。中身は同じ場所へ配る Remove-OneDrive.ps1
# (win/README.md の「OneDrive を外す」)。-Check なら確かめるだけ。
function Remove-OneDrive { & "$HOME\.config\powershell\Remove-OneDrive.ps1" @args }

# WSL と distro (既定は Ubuntu-24.04 を u24 の名前で) が入っていなければ入れる。中身は同じ場所へ配る Install-Wsl.ps1 (win/README.md の
# 「WSL」)。-Check なら確かめるだけ。WSL の機能は UAC の確認が出て、効くのは再起動の後 (再起動はしない)。初めてのユーザーは wsl -d <名前> で手で作る。
function Install-Wsl { & "$HOME\.config\powershell\Install-Wsl.ps1" @args }

# プライバシーの設定 (新しい PC のセットアップの「デバイスのプライバシー設定の選択」で選ぶもの) を共有しない側に揃える。中身は同じ場所へ配る
# Set-Privacy.ps1 (win/README.md の「プライバシーの設定」)。-Check なら確かめるだけ。-Scope User・Machine で片方だけ (PC 全体の値は UAC の確認が 1 回出る)。
function Set-Privacy { & "$HOME\.config\powershell\Set-Privacy.ps1" @args }

# Windows 側の runner (dotfiles の win/runner/。Rust)。dotfiles check で手順を順に確かめ (何も書かない)、dotfiles apply で揃え
# (このホストの受け持ちが runner のときだけ。dotfiles-private の win/hosts/<ユーザー>@<PC>.toml の [runner] enable = true)、
# dotfiles list で手順と on/off を見る (win/README.md の「runner」)。bootstrap が clone した dotfiles の中の launcher
# (win\powershell\Invoke-DotfilesRunner.ps1) に clone と引数を渡し、launcher が clone の HEAD の runner に合う exe を GitHub の Release から落として
# 起こす (合う exe が無ければ cargo で build する。win/README.md の「runner の exe (Release)」)。launcher は配った写しでなく clone のものを呼ぶ
# (pull した直しが、この関数が古いままでも効く)。launcher の無い古い clone では、今までどおり runner を cargo run で build して起こす。cargo は
# win\runner に入ってから打つ: rustup は rust-toolchain.toml を今のディレクトリから探し、bootstrap は既定の toolchain を入れていないので、
# --manifest-path だけでは toolchain が決まらずに落ちる。--locked で Cargo.lock のまま build する。
#
# dotfiles --self-update [--dry-run] [<runner の引数>…] は、dotfiles・dotfiles-private・claude-skills の clone を gh の資格情報で fetch して
# fast-forward し、runner の引数があればその後に runner に渡す (Linux の ~/dotfiles/setup --self-update に当たる。win/README.md の「clone を進める
# (dotfiles --self-update)」)。中身は clone の中の win\powershell\Invoke-DotfilesSelfUpdate.ps1 で、ここはそれを呼ぶだけにする (配った写しでなく
# clone のものを呼ぶので、$PROFILE で読んだこの関数が古いままでも、pull した更新の処理が次の呼び出しから効く。runner の流し方を直すときは、
# その script の末尾の runner の行も直す)。--self-update は最初の引数に書く。
function dotfiles {
    $clone = [IO.Path]::Combine($HOME, 'ghq', 'github.com', 'pollenjp', 'dotfiles')
    $runnerArgs = @(ConvertTo-DotfilesRunnerArgs -Arguments $args)
    if (($runnerArgs.Count -gt 0) -and ($runnerArgs[0] -ceq '--self-update')) {
        $selfUpdate = [IO.Path]::Combine($clone, 'win', 'powershell', 'Invoke-DotfilesSelfUpdate.ps1')
        if (-not (Test-Path -LiteralPath $selfUpdate -PathType Leaf)) {
            Write-Host "dotfiles の clone に --self-update の中身がありません: $selfUpdate (clone が無ければ win\bootstrap\Install-Bootstrap.ps1 で clone する。clone が古ければ、win/README.md の「clone を進める」の手で一度だけ手で pull する)" -ForegroundColor Yellow
            $global:LASTEXITCODE = 2
            return
        }
        # 変数に入れてから @ で広げる (& $selfUpdate @(…) は配列を 1 つの引数で渡し、script の側で空白でつながった 1 つの字になる)
        $selfUpdateArgs = @($runnerArgs | Select-Object -Skip 1)
        & $selfUpdate @selfUpdateArgs
        return
    }
    # 出力を受けずに流す (runner が端末を見て色を付ける)。終了コードは launcher のもの ($LASTEXITCODE)
    $launcher = [IO.Path]::Combine($clone, 'win', 'powershell', 'Invoke-DotfilesRunner.ps1')
    if (Test-Path -LiteralPath $launcher -PathType Leaf) {
        & $launcher $clone @runnerArgs
        return
    }
    $runner = [IO.Path]::Combine($clone, 'win', 'runner')
    if (-not (Test-Path -LiteralPath (Join-Path $runner 'Cargo.toml'))) {
        Write-Host "dotfiles の runner がありません: $runner (先に win\bootstrap\Install-Bootstrap.ps1 で clone する)" -ForegroundColor Yellow
        $global:LASTEXITCODE = 2
        return
    }
    Push-Location -LiteralPath $runner
    try {
        # '--' は引用符で囲む。素の -- は PowerShell が引数の終わりの印として読み、版や呼び先によっては cargo に届かない
        # (届かないと、runner への --steps などを cargo が自分の引数として読んで落ちる)
        cargo run --quiet --release --locked '--' @runnerArgs
    } finally {
        Pop-Location
    }
}

# dotfiles 関数が runner (--self-update なら、その script) に渡す引数。PowerShell は `--steps files,ntn` の `files,ntn` を配列にし
# (`--steps=files,ntn` も `--steps=files` と `ntn` の配列にする)、関数の @args はそれを別々の引数に広げるので、配列は , でつなぎ直して
# 1 つの引数にする (runner は `--steps a,b` の形で受ける)。
function ConvertTo-DotfilesRunnerArgs {
    param([object[]]$Arguments)
    foreach ($a in $Arguments) {
        if ($a -is [array]) { ($a | ForEach-Object { "$_" }) -join ',' } else { "$a" }
    }
}
