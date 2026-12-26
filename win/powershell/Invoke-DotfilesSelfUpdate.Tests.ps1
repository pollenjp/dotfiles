# win/powershell/Invoke-DotfilesSelfUpdate.ps1 (dotfiles --self-update の中身) のテスト。Pester は使わない (win/README.md の「PowerShell のテスト」)。
# 副作用の無い関数は dot-source して確かめ、clone を進める流れは、一時の HOME に作った本物の git の repo (remote は手元の bare の repo) で、子の pwsh に
# script か dotfiles 関数を流して確かめる (cargo は偽物の関数。本物の cargo もホームの clone も GitHub も触らない)。git の設定は一時の空のファイルにし
# (GIT_CONFIG_GLOBAL・GIT_CONFIG_NOSYSTEM)、手元の署名などの設定を読まない。git が PATH に無ければ、git を使う試験を飛ばす。
#
# WSL から流す (Linux の pwsh で動かすので、Windows 側には触らない):
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/powershell/Invoke-DotfilesSelfUpdate.Tests.ps1
#
# ## 確かめること
#
#   - ファイル: BOM 付きの UTF-8 で、PowerShell 7 にしか無い書き方を使わない (Windows PowerShell 5.1 の dotfiles 関数からも呼ぶ)
#   - 引数: --self-update の直後の --dry-run・--main・-h・--help を読み、- で始まらない最初の引数から後ろを runner の引数にする (runner の引数の中の
#     --dry-run は runner のもの)。知らない option は誤り (大文字小文字を区別する)
#   - dist/ready ポインタ: dotfiles 本体が main (upstream origin/main) のときは既定で origin/dist/ready を追い、--main を付けると origin/main 先端を追う。
#     リモートに dist/ready が無ければ自動で origin/main へフォールバックし案内を 1 行出す。ローカル main が origin/dist/ready より先行しているだけなら
#     ⚠ にせず「最新 (dist/ready より N commit 先行)」で正常通過させる (分岐しているときは ⚠)。dotfiles 以外の repo と main 以外のブランチは @{upstream} のまま
#   - GitHub の URL (ssh・ssh://・https) だけを gh の資格情報で通し、組は nix/lib/git-via-gh.nix と同じ (前に github.com の helper を空にする 1 組)
#   - 公開の agent-skills の clone が無ければ、資格情報なしの HTTPS で clone する (--dry-run では clone すると出すだけ。git が無い・clone が落ちたら ⚠)
#   - 4 つの clone を fetch して fast-forward し、進めた commit を新しい順に出す。最新なら最新と出す。未追跡のファイルは数えない
#   - clone が無い・git の repo でない・未 commit の変更 (作業ツリー・index)・detached HEAD・upstream が無い・fetch が落ちた・fast-forward できない
#     (分かれた・進めると上書きされる未追跡のファイル) ものは ⚠ を出して進めず、ほかの clone は続け、終了コードは 1
#   - private な repo (dotfiles-private・claude-skills) の clone が無いのは「このホストでは使わない」の · (色なし) で、終了コードを変えず、締めの
#     ⚠️ の行にも runner の後の繰り返しにも出さない。dotfiles の clone が無いのは今までどおり ⚠
#   - 見出しは gh の有無で替える (gh が無ければ、GitHub の remote は資格情報なしの HTTPS で取ると出す)
#   - --dry-run は fetch だけして (remote-tracking の ref は進む)、進める commit を出し、HEAD も runner も動かさない
#   - runner の引数があれば、進めた後に dotfiles 関数と同じ場所 (win\runner) で同じ引数の cargo を打ち (clone に launcher があれば launcher を通して。
#     launcher の中は Invoke-DotfilesRunner.Tests.ps1)、終了コードは runner のもの (⚠ があれば
#     0 と 3 を 1 に)。⚠ は runner の出力の後にもう一度出す。runner が無ければ 2
#   - dotfiles.ps1 が変わったら、締めに新しい PowerShell を開くよう出す (配った写しが古い・無ければ、配ってから)。変わらなければ出さない
#   - 引数の誤りと --help では、何も fetch しない
#   - git に渡す環境変数 (GIT_TERMINAL_PROMPT・GCM_INTERACTIVE) と、今いる場所を戻す
#   - pwsh 7.4 からの $PSNativeCommandUseErrorActionPreference を $true にした PowerShell でも、出す行と終了コードは変わらない
#   - GitHub の remote の fetch には gh の資格情報の組を、どの git にもプロンプトを出させない環境変数を渡す (Linux だけ。git を包む偽物で、
#     打った引数と環境変数を見る)
#
# BOM 付きの UTF-8 で保存すること (win/README.md の「dotfiles.ps1 を書くときの注意」)。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$Script = Join-Path $PSScriptRoot 'Invoke-DotfilesSelfUpdate.ps1'
$dotfiles = Join-Path $PSScriptRoot 'dotfiles.ps1'
$launcherScript = Join-Path $PSScriptRoot 'Invoke-DotfilesRunner.ps1'

# dot-source すると関数だけを読み、本体は走らない (Invoke-DotfilesSelfUpdate.ps1 の末尾)
. $Script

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

# ---------------------------------------------------------------------------
# ファイルそのもの
# ---------------------------------------------------------------------------

# Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読み、日本語の文字列が壊れる。BOM が 2 つ重なると、2 つ目が文字として残る
Test-Case 'BOM 付きの UTF-8 で保存してある (BOM は 1 つだけ)' 'EF BB BF 23 20' {
    $bytes = [IO.File]::ReadAllBytes($Script)
    ($bytes[0..4] | ForEach-Object { '{0:X2}' -f $_ }) -join ' '
}

# dotfiles 関数は Windows PowerShell 5.1 でも読まれ、そこから呼ばれる。7 にしか無い書き方は 5.1 で構文エラーになり、何も動かない
Test-Case 'PowerShell 7 にしか無い書き方 (??・?.・三項演算子・&&・||・-AsHashtable) を使っていない' '' {
    $tokens = $null
    $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($Script, [ref]$tokens, [ref]$errors)
    $bad = @('QuestionQuestion', 'QuestionQuestionEquals', 'QuestionDot', 'QuestionLBracket', 'AndAnd', 'OrOr', 'QuestionMark')
    @($tokens | Where-Object { ("$($_.Kind)" -in $bad) -or ($_.Text -eq '-AsHashtable') } |
            ForEach-Object { "$($_.Text)@$($_.Extent.StartLineNumber)" }) -join ' '
}

Test-Case 'Join-Path に 3 つ目の引数を渡していない (5.1 は 2 つまで)' '' {
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($Script, [ref]$null, [ref]$null)
    @($ast.FindAll({
                param($n)
                ($n -is [System.Management.Automation.Language.CommandAst]) -and ($n.GetCommandName() -eq 'Join-Path') -and
                ($n.CommandElements.Count -gt 3)
            }, $true) | ForEach-Object { $_.Extent.StartLineNumber }) -join ' '
}

# ---------------------------------------------------------------------------
# 引数 (ConvertFrom-DotfilesSelfUpdateArgs)
# ---------------------------------------------------------------------------

function Format-Parsed {
    param([object[]]$Arguments)
    $p = ConvertFrom-DotfilesSelfUpdateArgs -Arguments $Arguments
    "dry=$($p.DryRun) main=$($p.UseMain) help=$($p.Help) runner=[$(@($p.RunnerArgs) -join '|')] error=[$($p.Error)]"
}

Test-Case '引数: 何も無ければ更新だけ' 'dry=False main=False help=False runner=[] error=[]' { Format-Parsed @() }
Test-Case '引数: --dry-run' 'dry=True main=False help=False runner=[] error=[]' { Format-Parsed @('--dry-run') }
Test-Case '引数: --main' 'dry=False main=True help=False runner=[] error=[]' { Format-Parsed @('--main') }
Test-Case '引数: --main と runner の引数' 'dry=False main=True help=False runner=[apply] error=[]' { Format-Parsed @('--main', 'apply') }
Test-Case '引数: --dry-run と --main の併用' 'dry=True main=True help=False runner=[apply] error=[]' { Format-Parsed @('--dry-run', '--main', 'apply') }
Test-Case '引数: - で始まらない最初の引数から後ろを runner の引数にする' 'dry=False main=False help=False runner=[apply] error=[]' { Format-Parsed @('apply') }
Test-Case '引数: runner の引数の中の --dry-run は runner のもの (更新は dry-run にしない)' 'dry=False main=False help=False runner=[apply|--dry-run] error=[]' {
    Format-Parsed @('apply', '--dry-run')
}
Test-Case '引数: --dry-run の後ろの runner の引数' 'dry=True main=False help=False runner=[check|--steps|files,ntn] error=[]' { Format-Parsed @('--dry-run', 'check', '--steps', 'files,ntn') }
Test-Case '引数: runner の引数の中の - で始まる引数もそのまま' 'dry=False main=False help=False runner=[import|--|-x] error=[]' { Format-Parsed @('import', '--', '-x') }
# script を直に呼んで --steps files,ntn と打つと、PowerShell が files,ntn を配列にする。dotfiles 関数と同じく , でつなぐ (空白でつながない)
Test-Case '引数: 配列の引数は , でつなぐ' 'dry=False main=False help=False runner=[check|--steps|files,ntn] error=[]' { Format-Parsed @('check', '--steps', @('files', 'ntn')) }
Test-Case '引数: --self-update の重ねは読み捨てる' 'dry=False main=False help=False runner=[list] error=[]' { Format-Parsed @('--self-update', 'list') }
Test-Case '引数: -h' 'dry=False main=False help=True runner=[] error=[]' { Format-Parsed @('-h') }
Test-Case '引数: --help' 'dry=False main=False help=True runner=[] error=[]' { Format-Parsed @('--help') }
Test-Case '引数: runner のコマンドより前の runner の option は誤り' 'dry=False main=False help=False runner=[apply] error=[知らない option です: --force]' { Format-Parsed @('--force', 'apply') }
Test-Case '引数: 大文字小文字を区別する' 'dry=False main=False help=False runner=[] error=[知らない option です: --Dry-Run]' { Format-Parsed @('--Dry-Run') }
Test-Case '引数: --Main は大文字小文字を区別し誤り' 'dry=False main=False help=False runner=[] error=[知らない option です: --Main]' { Format-Parsed @('--Main') }

# ---------------------------------------------------------------------------
# gh の資格情報 (Test-DotfilesGitHubUrl・Get-DotfilesGitHubConfigArguments)
# ---------------------------------------------------------------------------

Test-Case 'GitHub の URL: ssh' 'True' { Test-DotfilesGitHubUrl -Url 'git@github.com:pollenjp/dotfiles.git' }
Test-Case 'GitHub の URL: ssh://' 'True' { Test-DotfilesGitHubUrl -Url 'ssh://git@github.com/pollenjp/dotfiles.git' }
Test-Case 'GitHub の URL: https' 'True' { Test-DotfilesGitHubUrl -Url 'https://github.com/pollenjp/dotfiles.git' }
Test-Case 'GitHub の URL: 大文字小文字は問わない' 'True' { Test-DotfilesGitHubUrl -Url 'https://GitHub.com/pollenjp/dotfiles' }
Test-Case 'GitHub の URL: 手元のパスは違う' 'False' { Test-DotfilesGitHubUrl -Url '/tmp/remotes/dotfiles.git' }
Test-Case 'GitHub の URL: ほかのホストは違う' 'False' { Test-DotfilesGitHubUrl -Url 'git@gitlab.com:pollenjp/dotfiles.git' }
Test-Case 'GitHub の URL: github.com で始まる別のホストは違う' 'False' { Test-DotfilesGitHubUrl -Url 'https://github.com.example.invalid/pollenjp/dotfiles' }
Test-Case 'GitHub の URL: 空は違う' 'False' { Test-DotfilesGitHubUrl -Url '' }

Test-Case 'gh の組: github.com の helper を空にしてから gh を足し、GitHub の ssh の URL を https に読み替える (gh のパスは / にして一重引用符で囲む)' (
    "-c|credential.https://github.com.helper=|-c|credential.https://github.com.helper=!'C:/Program Files/GitHub CLI/gh.exe' auth git-credential|" +
    '-c|url.https://github.com/.insteadOf=git@github.com:|-c|url.https://github.com/.insteadOf=ssh://git@github.com/') {
    (Get-DotfilesGitHubConfigArguments -GhPath 'C:\Program Files\GitHub CLI\gh.exe') -join '|'
}
Test-Case 'gh の組: gh が無ければ helper を空にするだけ (Git Credential Manager を呼ばない)' (
    '-c|credential.https://github.com.helper=|-c|url.https://github.com/.insteadOf=git@github.com:|-c|url.https://github.com/.insteadOf=ssh://git@github.com/') {
    (Get-DotfilesGitHubConfigArguments -GhPath '') -join '|'
}

# Linux の git gh と Claude の env の組 (nix/lib/git-via-gh.nix) と同じか (あちらを直したら、こちらも直す)
$gitViaGh = [IO.File]::ReadAllText([IO.Path]::Combine((Split-Path -Parent (Split-Path -Parent $PSScriptRoot)), 'nix', 'lib', 'git-via-gh.nix'))
$gitViaGhPairs = @([regex]::Matches($gitViaGh, 'k = "([^"]+)";\s*v = "([^"]*)";') | ForEach-Object { "$($_.Groups[1].Value)=$($_.Groups[2].Value)" })
Test-Case 'gh の組: nix/lib/git-via-gh.nix と同じ組 (前に足す、helper を空にする 1 組と、gh のパスの引用符を除く)' (($gitViaGhPairs | Sort-Object) -join ' ') {
    $ours = @(Get-DotfilesGitHubConfigArguments -GhPath 'gh') | Where-Object { ($_ -ne '-c') -and ($_ -ne 'credential.https://github.com.helper=') } |
        ForEach-Object { $_ -replace "!'gh' ", '!gh ' }
    ($ours | Sort-Object) -join ' '
}

# ---------------------------------------------------------------------------
# PS 5.1 向けのコマンドライン組み立て (ConvertTo-DotfilesCommandLine)
# ---------------------------------------------------------------------------

Test-Case 'CommandLine: 空白・引用符が無い引数はそのまま並べる' '-C C:\repo fetch --quiet origin refs/heads/main' {
    ConvertTo-DotfilesCommandLine -Arguments @('-C', 'C:\repo', 'fetch', '--quiet', 'origin', 'refs/heads/main')
}
Test-Case 'CommandLine: 空白を含むパスと空文字を二重引用符で囲む' '"C:\Program Files\Git" ""' {
    ConvertTo-DotfilesCommandLine -Arguments @('C:\Program Files\Git', '')
}
Test-Case 'CommandLine: 末尾のバックスラッシュと内部の二重引用符を CommandLineToArgvW 規則でエスケープする' '"a \"b\" c\\" "C:\my dir\\"' {
    ConvertTo-DotfilesCommandLine -Arguments @('a "b" c\', 'C:\my dir\')
}

# ---------------------------------------------------------------------------
# 出す行 (Format-DotfilesCloneResult・Get-DotfilesProfileNotice)
# ---------------------------------------------------------------------------

function New-Result {
    param([string]$State, [int]$Count = 0, [string[]]$Log = @(), [string]$Message = '', [string[]]$Detail = @(), [int]$Ahead = 0, [string]$Branch = 'main', [string]$TargetLabel = '', [string]$Notice = '')
    [pscustomobject]@{
        Name = 'dotfiles'; Directory = 'x'; State = $State; Branch = $Branch; Before = '1111111aaaa'; After = '2222222bbbb'; Count = $Count; Ahead = $Ahead
        Log = $Log; Message = $Message; Detail = $Detail; WatchChanged = $false; TargetLabel = $TargetLabel; Notice = $Notice
    }
}

$fifteen = @(1..15 | ForEach-Object { "c$_ subject $_" })
Test-Case '結果の行: 進めた commit は 15 まで出し、残りの数を出す' (@('✔ dotfiles (main): 17 commit 進めた (1111111 → 2222222)') + @($fifteen | ForEach-Object { "    $_" }) + @('    … ほか 2 commit') -join '|') {
    @(Format-DotfilesCloneResult -Result (New-Result -State 'updated' -Count 17 -Log $fifteen) | ForEach-Object { $_.Text }) -join '|'
}
Test-Case '結果の行: 進めたら緑' 'Green' { @(Format-DotfilesCloneResult -Result (New-Result -State 'updated' -Count 1 -Log @('a x')))[0].Color }
Test-Case '結果の行: --dry-run は進められる数を出す (色なし)' '· dotfiles (main): 1 commit 進められる (1111111 → 2222222。--dry-run なので進めない)|    a x|' {
    $l = @(Format-DotfilesCloneResult -Result (New-Result -State 'would-update' -Count 1 -Log @('a x')))
    "$(@($l | ForEach-Object { $_.Text }) -join '|')|$($l[0].Color)"
}
Test-Case '結果の行: 最新 (push していない commit があれば添える)' '✔ dotfiles (main): 最新 (push していない commit が 2)' {
    @(Format-DotfilesCloneResult -Result (New-Result -State 'current' -Ahead 2))[0].Text
}
Test-Case '結果の行: 最新 (dist/ready より先行しているときは先行 commit 数を添える)' '✔ dotfiles (main): 最新 (dist/ready より 2 commit 先行)' {
    @(Format-DotfilesCloneResult -Result (New-Result -State 'current' -Ahead 2 -TargetLabel 'dist/ready'))[0].Text
}
Test-Case '結果の行: ⚠ は黄で、下に git の出力の終わりを出す' '⚠ dotfiles (main): fetch に失敗した → x|    git: fatal: a|    git: fatal: b|Yellow' {
    $l = @(Format-DotfilesCloneResult -Result (New-Result -State 'skipped' -Message 'fetch に失敗した → x' -Detail @('fatal: a', 'fatal: b')))
    "$(@($l | ForEach-Object { $_.Text }) -join '|')|$($l[0].Color)"
}
Test-Case '結果の行: branch が分かる前の ⚠ は名前だけ' '⚠ dotfiles: clone が無い' { @(Format-DotfilesCloneResult -Result (New-Result -State 'skipped' -Message 'clone が無い' -Branch ''))[0].Text }
Test-Case '結果の行: 使わない clone は · で、色なし' '· claude-skills: clone が無い (このホストでは使わない)|' {
    $line = @(Format-DotfilesCloneResult -Result ([pscustomobject]@{
                Name = 'claude-skills'; Directory = 'x'; State = 'unused'; Branch = ''; Before = ''; After = ''; Count = 0; Ahead = 0
                Log = @(); Message = 'clone が無い (このホストでは使わない)'; Detail = @(); WatchChanged = $false
            }))[0]
    "$($line.Text)|$($line.Color)"
}

# Update-DotfilesClone: private な repo の clone が無いのは使わない (unused)、dotfiles の clone が無いのは ⚠ (skipped)
$noDir = Join-Path ([IO.Path]::GetTempPath()) ('self-update-none-' + [guid]::NewGuid())
Test-Case 'clone が無い: dotfiles-private と agent-skills-private と claude-skills は使わない clone (unused)' 'unused unused unused' {
    "$((Update-DotfilesClone -Name 'dotfiles-private' -Directory $noDir -Git 'git' -GhPath '').State) $((Update-DotfilesClone -Name 'agent-skills-private' -Directory $noDir -Git 'git' -GhPath '').State) $((Update-DotfilesClone -Name 'claude-skills' -Directory $noDir -Git 'git' -GhPath '').State)"
}
# agent-skills の clone が無ければ clone する。ここでは --dry-run と git が無いときだけ見る (clone するのは下の「clone を進める流れ」で手元の remote から)
$savedAgentSkillsUrl = $env:AGENT_SKILLS_URL
$env:AGENT_SKILLS_URL = ''
try {
    Test-Case 'clone が無い: agent-skills は --dry-run なら clone すると出すだけ (would-clone。既定の URL は資格情報なしの HTTPS)' 'would-clone|clone が無い (https://github.com/pollenjp/agent-skills.git を資格情報なしの HTTPS で clone する。--dry-run なので clone しない)|False' {
        $r = Update-DotfilesClone -Name 'agent-skills' -Directory $noDir -Git 'git' -GhPath '' -DryRun
        "$($r.State)|$($r.Message)|$(Test-Path -LiteralPath $noDir)"
    }
    Test-Case 'clone が無い: agent-skills は git が無ければ ⚠ (skipped)' 'skipped|clone が無く、git も見つからない → win\bootstrap\Install-Bootstrap.ps1 で Git for Windows を入れる' {
        $r = Update-DotfilesClone -Name 'agent-skills' -Directory $noDir -Git '' -GhPath ''
        "$($r.State)|$($r.Message)"
    }
} finally {
    $env:AGENT_SKILLS_URL = $savedAgentSkillsUrl
}
Test-Case '結果の行: clone した clone は ✔ で緑、--dry-run の clone するは · で色なし' '✔ agent-skills: clone した (u)|Green|· agent-skills: clone が無い (u)|' {
    $make = { param($State, $Message) [pscustomobject]@{ Name = 'agent-skills'; Directory = 'x'; State = $State; Branch = ''; Before = ''; After = ''; Count = 0; Ahead = 0; Log = @(); Message = $Message; Detail = @(); WatchChanged = $false } }
    $done = @(Format-DotfilesCloneResult -Result (& $make 'cloned' 'clone した (u)'))[0]
    $would = @(Format-DotfilesCloneResult -Result (& $make 'would-clone' 'clone が無い (u)'))[0]
    "$($done.Text)|$($done.Color)|$($would.Text)|$($would.Color)"
}
# Resolve-DotfilesCloneNames: agent-skills-private があればそれを、無ければ claude-skills を選ぶ
$resolveRoot = Join-Path ([IO.Path]::GetTempPath()) ('self-update-resolve-' + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Force -Path $resolveRoot
try {
    Test-Case 'clone 名の解決: 何も無ければ claude-skills (agent-skills は最後)' 'dotfiles dotfiles-private claude-skills agent-skills' { (Resolve-DotfilesCloneNames -Root $resolveRoot) -join ' ' }
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $resolveRoot 'agent-skills-private')
    Test-Case 'clone 名の解決: agent-skills-private があればそれを優先' 'dotfiles dotfiles-private agent-skills-private agent-skills' { (Resolve-DotfilesCloneNames -Root $resolveRoot) -join ' ' }
} finally {
    Remove-Item -LiteralPath $resolveRoot -Recurse -Force -ErrorAction SilentlyContinue
}
Test-Case 'clone が無い: 使わない clone の文は -Private の bootstrap を指す' 'clone が無い (このホストでは使わない。使うホストは win\bootstrap\Install-Bootstrap.ps1 -Private で clone する)' {
    (Update-DotfilesClone -Name 'claude-skills' -Directory $noDir -Git 'git' -GhPath '').Message
}
Test-Case 'clone が無い: dotfiles は ⚠ (skipped) のまま' 'skipped' { (Update-DotfilesClone -Name 'dotfiles' -Directory $noDir -Git 'git' -GhPath '').State }

# Get-DotfilesSelfUpdateHeading: gh の有無で見出しを替える
Test-Case '見出し: gh があれば gh の資格情報で通す' '==> dotfiles --self-update: clone を進める (fetch して fast-forward。GitHub の remote は gh の資格情報で HTTPS を通す)' { Get-DotfilesSelfUpdateHeading -HaveGh $true }
Test-Case '見出し: gh が無ければ資格情報なしの HTTPS で取る' '==> dotfiles --self-update: clone を進める (fetch して fast-forward。gh が無いので、GitHub の remote は資格情報なしの HTTPS で取る。public な repo だけ取れる)' { Get-DotfilesSelfUpdateHeading -HaveGh $false }

$noticeDir = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-self-update-tests-" + [Guid]::NewGuid())
$null = New-Item -ItemType Directory -Force -Path $noticeDir
try {
    $newPs1 = Join-Path $noticeDir 'clone.ps1'
    $samePs1 = Join-Path $noticeDir 'same.ps1'
    $oldPs1 = Join-Path $noticeDir 'old.ps1'
    [IO.File]::WriteAllText($newPs1, "# v2`n")
    [IO.File]::WriteAllText($samePs1, "# v2`n")
    [IO.File]::WriteAllText($oldPs1, "# v1`n")
    $deploy = 'dotfiles apply で配ってから'
    Test-Case 'dotfiles.ps1: 配った写しが clone と同じなら、新しい PowerShell を開く' '※ dotfiles.ps1 が変わった (配った写しも新しい)。新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)' {
        Get-DotfilesProfileNotice -DryRun $false -CloneFile $newPs1 -DeployedFile $samePs1
    }
    Test-Case 'dotfiles.ps1: 配った写しが古ければ、配ってから新しい PowerShell を開く' "※ dotfiles.ps1 が変わった。配った写し ($oldPs1) はまだ古いので、$deploy、新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)" {
        Get-DotfilesProfileNotice -DryRun $false -CloneFile $newPs1 -DeployedFile $oldPs1
    }
    $missingPs1 = Join-Path $noticeDir 'missing.ps1'
    Test-Case 'dotfiles.ps1: 配った写しが無ければ、配ってから' "※ dotfiles.ps1 が変わった。配った写し ($missingPs1) はまだ古いので、$deploy、新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)" {
        Get-DotfilesProfileNotice -DryRun $false -CloneFile $newPs1 -DeployedFile $missingPs1
    }
    Test-Case 'dotfiles.ps1: --dry-run なら、進めると変わると出す' "※ 進めると dotfiles.ps1 も変わる。進めた後は、配った写し ($samePs1) を $deploy、新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)" {
        Get-DotfilesProfileNotice -DryRun $true -CloneFile $newPs1 -DeployedFile $samePs1
    }
} finally {
    Remove-Item -LiteralPath $noticeDir -Recurse -Force -ErrorAction SilentlyContinue
}

# ---------------------------------------------------------------------------
# clone を進める流れ (本物の git の repo で、子の pwsh に流す)
# ---------------------------------------------------------------------------

$names = @(Get-DotfilesCloneNames)
$realGit = @(Get-Command -Name git -CommandType Application -ErrorAction SilentlyContinue)
if ($realGit.Count -eq 0) {
    Write-Host 'skip clone を進める流れ (git が PATH に無い)'
} else {
    # 手元の git の設定 (署名・Git Credential Manager・autocrlf など) を読まない。子の pwsh にも、この環境変数のまま渡る
    $gitHome = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-self-update-tests-" + [Guid]::NewGuid())
    $null = New-Item -ItemType Directory -Force -Path $gitHome
    [IO.File]::WriteAllText((Join-Path $gitHome 'gitconfig'), '')
    $env:GIT_CONFIG_GLOBAL = Join-Path $gitHome 'gitconfig'
    $env:GIT_CONFIG_NOSYSTEM = '1'
    $env:GIT_AUTHOR_NAME = 'test'
    $env:GIT_AUTHOR_EMAIL = 'test@example.invalid'
    $env:GIT_COMMITTER_NAME = 'test'
    $env:GIT_COMMITTER_EMAIL = 'test@example.invalid'

    # git を打つ (落ちたら止める)
    function Invoke-TestGit {
        param([string[]]$Arguments)
        $ErrorActionPreference = 'Continue'
        $out = @(& git @Arguments 2>&1 | ForEach-Object { "$_" })
        if ($LASTEXITCODE -ne 0) { throw "git $($Arguments -join ' '): $($out -join ' / ')" }
        $out
    }

    function Write-TestFile {
        param([string]$Path, [string]$Text)
        $null = New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path)
        [IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding $false))
    }

    # 一時の HOME に、4 つの repo の remote (bare) と、それを clone した ghq の clone を作る。seed は remote に commit を足すための作業場。
    # dotfiles には runner の Cargo.toml (-NoRunner なら無し)・dotfiles.ps1・この script の写し (dotfiles 関数が clone の中から呼ぶ) を置く
    function New-Fixture {
        param([switch]$NoRunner, [switch]$WithLauncher, [switch]$NoDistReady)
        $root = Join-Path ([IO.Path]::GetTempPath()) ("dotfiles-self-update-tests-" + [Guid]::NewGuid())
        $fx = [pscustomobject]@{
            Root    = $root
            Home    = Join-Path $root 'home'
            Remotes = Join-Path $root 'remotes'
            Seeds   = Join-Path $root 'seeds'
            Clones  = [IO.Path]::Combine($root, 'home', 'ghq', 'github.com', 'pollenjp')
            HasDistReady = (-not $NoDistReady)
        }
        foreach ($n in $names) {
            $bare = Join-Path $fx.Remotes "$n.git"
            $seed = Join-Path $fx.Seeds $n
            $null = Invoke-TestGit @('init', '--quiet', '--bare', '--initial-branch=main', $bare)
            $null = Invoke-TestGit @('init', '--quiet', '--initial-branch=main', $seed)
            Write-TestFile (Join-Path $seed 'README.md') "$n v1`n"
            if ($n -eq 'dotfiles') {
                if (-not $NoRunner) { Write-TestFile ([IO.Path]::Combine($seed, 'win', 'runner', 'Cargo.toml')) "[package]`n" }
                Write-TestFile ([IO.Path]::Combine($seed, 'win', 'powershell', 'dotfiles.ps1')) "# v1`n"
                Copy-Item -LiteralPath $Script -Destination ([IO.Path]::Combine($seed, 'win', 'powershell', 'Invoke-DotfilesSelfUpdate.ps1'))
                if ($WithLauncher) { Copy-Item -LiteralPath $launcherScript -Destination ([IO.Path]::Combine($seed, 'win', 'powershell', 'Invoke-DotfilesRunner.ps1')) }
            }
            $null = Invoke-TestGit @('-C', $seed, 'add', '--all')
            $null = Invoke-TestGit @('-C', $seed, 'commit', '--quiet', '-m', "$n 1")
            $null = Invoke-TestGit @('-C', $seed, 'remote', 'add', 'origin', $bare)
            $null = Invoke-TestGit @('-C', $seed, 'push', '--quiet', '-u', 'origin', 'main')
            if (($n -eq 'dotfiles') -and (-not $NoDistReady)) {
                $null = Invoke-TestGit @('-C', $seed, 'push', '--quiet', 'origin', 'HEAD:refs/heads/dist/ready')
            }
            $null = Invoke-TestGit @('clone', '--quiet', $bare, (Join-Path $fx.Clones $n))
        }
        $fx
    }

    # remote に commit を 1 つ足す (seed で書いて push)。dotfiles で HasDistReady が真かつ -NoAdvanceReady でなければ dist/ready も進める。足した commit の SHA を返す
    function Add-RemoteCommit {
        param($Fixture, [string]$Name, [string]$Path, [string]$Text, [string]$Message, [switch]$NoAdvanceReady)
        $seed = Join-Path $Fixture.Seeds $Name
        Write-TestFile (Join-Path $seed $Path) $Text
        $null = Invoke-TestGit @('-C', $seed, 'add', '--all')
        $null = Invoke-TestGit @('-C', $seed, 'commit', '--quiet', '-m', $Message)
        $null = Invoke-TestGit @('-C', $seed, 'push', '--quiet', 'origin', 'main')
        if (($Name -eq 'dotfiles') -and $Fixture.HasDistReady -and (-not $NoAdvanceReady)) {
            $null = Invoke-TestGit @('-C', $seed, 'push', '--quiet', 'origin', 'HEAD:refs/heads/dist/ready')
        }
        @(Invoke-TestGit @('-C', $seed, 'rev-parse', 'HEAD'))[0]
    }

    function Get-Rev {
        param([string]$Directory, [string]$Rev = 'HEAD')
        @(Invoke-TestGit @('-C', $Directory, 'rev-parse', $Rev))[0]
    }

    # git log の %h (進めた commit の行の頭)
    function Get-Abbrev {
        param($Fixture, [string]$Name, [string]$Sha)
        @(Invoke-TestGit @('-C', (Join-Path $Fixture.Seeds $Name), 'log', '--format=%h', '-n', '1', $Sha))[0]
    }

    function Get-Short { param([string]$Sha) $Sha.Substring(0, 7) }

    function Remove-Fixture { param($Fixture) Remove-Item -LiteralPath $Fixture.Root -Recurse -Force -ErrorAction SilentlyContinue }

    # 子の pwsh で $Command を流す (HOME・USERPROFILE は fixture の home、NO_COLOR は 1)。cargo は、打たれた場所と引数を出して
    # -CargoExit を終了コードにする偽物の関数。$Command の中では $Script が script のパス、$Dotfiles が dotfiles.ps1 のパス。git に渡す
    # 環境変数は印の値にしておき、戻したかを見る。-PathPrefix は PATH の前に足すディレクトリ (git を包む偽物)。
    # Windows PowerShell 5.1 は $HOME を HOMEDRIVE と HOMEPATH から引くので、Windows ではその 2 つも fixture の home にする。子の $HOME が fixture の
    # home でなければ、何も流さずに止める (script は $HOME の下の clone を進めるので、本物の clone に触らない)
    function Invoke-SelfUpdateChild {
        param($Fixture, [string]$Command, [int]$CargoExit = 0, [string]$PathPrefix = '', [string]$RunnerMode = '')
        $child = Join-Path $Fixture.Root 'child.ps1'
        $body = @(
            'param([string]$Script, [string]$Dotfiles, [string]$PathPrefix, [string]$ExpectedHome)'
            'if ($HOME -ne $ExpectedHome) { "home-mismatch=$HOME"; exit 99 }'
            'if ($PathPrefix) { $env:PATH = $PathPrefix + [IO.Path]::PathSeparator + $env:PATH }'
            'function cargo { "cargo-cwd=$((Get-Location).Path)"; "cargo-args=$($args -join ''|'')"; $global:LASTEXITCODE = [int]$env:FAKE_CARGO_EXIT }'
            '$env:GIT_TERMINAL_PROMPT = ''sentinel-prompt'''
            '$env:GCM_INTERACTIVE = ''sentinel-gcm'''
            'Set-Location -LiteralPath $HOME'
            '$global:LASTEXITCODE = 0'
            $Command
            '"code=$LASTEXITCODE"'
            '"after=$((Get-Location).Path)"'
            '"env-after=$env:GIT_TERMINAL_PROMPT $env:GCM_INTERACTIVE"'
        ) -join "`n"
        Set-Content -LiteralPath $child -Value $body -Encoding utf8
        $saved = @{
            HOME = $env:HOME; USERPROFILE = $env:USERPROFILE; HOMEDRIVE = $env:HOMEDRIVE; HOMEPATH = $env:HOMEPATH
            NO_COLOR = $env:NO_COLOR; FAKE_CARGO_EXIT = $env:FAKE_CARGO_EXIT; DOTFILES_RUNNER = $env:DOTFILES_RUNNER
        }
        # Windows PowerShell 5.1 は外のコマンドに空の文字列の引数を渡さないので、空の -PathPrefix は渡さない。Stop のままだと、子の stderr の
        # 1 行目で止まる
        $ErrorActionPreference = 'Continue'
        try {
            $env:HOME = $Fixture.Home
            $env:USERPROFILE = $Fixture.Home
            if ([IO.Path]::DirectorySeparatorChar -eq '\') {
                $drive = ([IO.Path]::GetPathRoot($Fixture.Home)).TrimEnd('\')
                $env:HOMEDRIVE = $drive
                $env:HOMEPATH = $Fixture.Home.Substring($drive.Length)
            }
            $env:NO_COLOR = '1'
            $env:FAKE_CARGO_EXIT = "$CargoExit"
            $env:DOTFILES_RUNNER = $RunnerMode
            $childArgs = @('-NoProfile', '-NonInteractive', '-File', $child, '-Script', $Script, '-Dotfiles', $dotfiles, '-ExpectedHome', $Fixture.Home)
            if ($PathPrefix) { $childArgs += @('-PathPrefix', $PathPrefix) }
            $pwsh = (Get-Process -Id $PID).Path
            & $pwsh @childArgs 2>&1 | ForEach-Object { "$_" }
        } finally {
            $env:HOME = $saved.HOME
            $env:USERPROFILE = $saved.USERPROFILE
            $env:HOMEDRIVE = $saved.HOMEDRIVE
            $env:HOMEPATH = $saved.HOMEPATH
            $env:NO_COLOR = $saved.NO_COLOR
            $env:FAKE_CARGO_EXIT = $saved.FAKE_CARGO_EXIT
            $env:DOTFILES_RUNNER = $saved.DOTFILES_RUNNER
        }
    }

    # 子の出力から「<名前>=…」の行の値を取る
    function Get-ChildValue {
        param([string[]]$Lines, [string]$Name)
        $line = @($Lines | Where-Object { $_.StartsWith("$Name=", [System.StringComparison]::Ordinal) })
        if ($line.Count -eq 0) { return "(${Name}= の行が無い)" }
        $line[0].Substring($Name.Length + 1)
    }

    # 子の出力から、clone の結果の行 (頭の印 ✔・·・⚠ の後ろが <名前>) と、その下の字下げした行を、初めの 1 組だけ取る
    function Get-CloneLines {
        param([string[]]$Lines, [string]$Name)
        $found = @()
        $in = $false
        foreach ($l in $Lines) {
            if ($l -match '^(✔|·|⚠) ([^\s:]+)[ :]') {
                if ($in) { break }
                $in = ($Matches[2] -ceq $Name)
                if ($in) { $found += $l }
                continue
            }
            if ($in) {
                if ($l.StartsWith('    ', [System.StringComparison]::Ordinal)) { $found += $l } else { break }
            }
        }
        $found -join '|'
    }

    # 行の場所 (無ければ -1)
    function Get-LineIndex {
        param([string[]]$Lines, [string]$Pattern, [int]$From = 0)
        for ($i = $From; $i -lt $Lines.Count; $i++) { if ($Lines[$i] -clike $Pattern) { return $i } }
        -1
    }

    # 子の pwsh は同じ PATH を継ぐので、見出しは gh の有無で決まる
    $heading = Get-DotfilesSelfUpdateHeading -HaveGh ([bool](Find-DotfilesApplication -Name 'gh'))

    # --- 4 つとも遅れている: 進め、進めた commit を出す。dotfiles.ps1 が変わり、配った写しが無いので、配ってから新しい PowerShell を開く
    $fx = New-Fixture
    try {
        $start = @{}
        foreach ($n in $names) { $start[$n] = Get-Rev (Join-Path $fx.Clones $n) }
        $d1 = Add-RemoteCommit $fx 'dotfiles' 'win/powershell/dotfiles.ps1' "# v2`n" 'dotfiles 2: dotfiles.ps1 を直す'
        $d2 = Add-RemoteCommit $fx 'dotfiles' 'docs.txt' "docs`n" 'dotfiles 3'
        $p1 = Add-RemoteCommit $fx 'dotfiles-private' 'README.md' "v2`n" 'private 2'
        $c1 = Add-RemoteCommit $fx 'claude-skills' 'README.md' "v2`n" 'skills 2'
        $a1 = Add-RemoteCommit $fx 'agent-skills' 'README.md' "v2`n" 'agent-skills 2'
        Write-TestFile (Join-Path (Join-Path $fx.Clones 'dotfiles-private') 'untracked.txt') "x`n"
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case '子の pwsh の $HOME は一時の HOME (本物の clone に触らない)' '(home-mismatch= の行が無い)' { Get-ChildValue $out 'home-mismatch' }
        Test-Case '進める: 見出し' $heading { $out | Where-Object { $_ -clike '==> *' } }
        Test-Case '進める: dotfiles を 2 commit 進め、進めた commit を新しい順に出す' (@(
                "✔ dotfiles (main): 2 commit 進めた ($(Get-Short $start['dotfiles']) → $(Get-Short $d2))"
                "    $(Get-Abbrev $fx 'dotfiles' $d2) dotfiles 3"
                "    $(Get-Abbrev $fx 'dotfiles' $d1) dotfiles 2: dotfiles.ps1 を直す"
            ) -join '|') { Get-CloneLines $out 'dotfiles' }
        Test-Case '進める: 未追跡のファイルがあっても進める (数えない)' "✔ dotfiles-private (main): 1 commit 進めた ($(Get-Short $start['dotfiles-private']) → $(Get-Short $p1))|    $(Get-Abbrev $fx 'dotfiles-private' $p1) private 2" {
            Get-CloneLines $out 'dotfiles-private'
        }
        Test-Case '進める: 4 つの clone の HEAD が remote の main になる' "$d2 $p1 $c1 $a1" { @($names | ForEach-Object { Get-Rev (Join-Path $fx.Clones $_) }) -join ' ' }
        $deployed = [IO.Path]::Combine($fx.Home, '.config', 'powershell', 'dotfiles.ps1')
        Test-Case '進める: dotfiles.ps1 が変わり、配った写しが無ければ、配ってから新しい PowerShell を開くと締めに出す' "※ dotfiles.ps1 が変わった。配った写し ($deployed) はまだ古いので、dotfiles apply で配ってから、新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)" {
            $out | Where-Object { $_ -clike '※ *' }
        }
        Test-Case '進める: 締めの行は最後の行' $true { (Get-LineIndex $out '※ *') -eq ((Get-LineIndex $out 'code=*') - 1) }
        Test-Case '進める: runner の引数が無ければ cargo を打たない' 0 { @($out | Where-Object { $_ -like 'cargo-*' }).Count }
        Test-Case '進める: 終了コードは 0' '0' { Get-ChildValue $out 'code' }
        Test-Case '進める: git に渡した環境変数を戻す' 'sentinel-prompt sentinel-gcm' { Get-ChildValue $out 'env-after' }
        Test-Case '進める: 今いる場所は動かない' $fx.Home { Get-ChildValue $out 'after' }

        # もう一度流すと、どれも最新。dotfiles.ps1 は変わらないので締めの行を出さない
        $again = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case '進める: 最新なら最新と出す' '✔ dotfiles (main): 最新|✔ dotfiles-private (main): 最新|✔ claude-skills (main): 最新|✔ agent-skills (main): 最新' {
            @($names | ForEach-Object { Get-CloneLines $again $_ }) -join '|'
        }
        Test-Case '進める: dotfiles.ps1 が変わらなければ締めの行を出さない' 0 { @($again | Where-Object { $_ -clike '※ *' }).Count }
        Test-Case '進める: 最新でも終了コードは 0' '0' { Get-ChildValue $again 'code' }
    } finally {
        Remove-Fixture $fx
    }

    # --- 進めないもの (1): 未 commit の変更 (作業ツリー)・detached HEAD。ほかの clone は続ける
    $fx = New-Fixture
    try {
        $private = Join-Path $fx.Clones 'dotfiles-private'
        $skills = Join-Path $fx.Clones 'claude-skills'
        $startPrivate = Get-Rev $private
        $startSkills = Get-Rev $skills
        $null = Add-RemoteCommit $fx 'dotfiles-private' 'README.md' "v2`n" 'private 2'
        $null = Add-RemoteCommit $fx 'claude-skills' 'README.md' "v2`n" 'skills 2'
        Write-TestFile (Join-Path $private 'README.md') "local`n"
        $null = Invoke-TestGit @('-C', $skills, 'switch', '--quiet', '--detach')
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case '進めない: 遅れていない clone は最新' '✔ dotfiles (main): 最新' { Get-CloneLines $out 'dotfiles' }
        Test-Case '進めない: 未 commit の変更 (作業ツリー) があれば進めない' "⚠ dotfiles-private (main): 未 commit の変更があるので進めない → git -C '$private' status で見て、commit するか退けてから打ち直す" {
            Get-CloneLines $out 'dotfiles-private'
        }
        Test-Case '進めない: detached HEAD なら進めない' "⚠ claude-skills: detached HEAD なので進めない → branch に switch してから打ち直す (git -C '$skills' switch main など)" {
            Get-CloneLines $out 'claude-skills'
        }
        Test-Case '進めない: 進めなかった clone の HEAD は動かない' "$startPrivate $startSkills" { "$(Get-Rev $private) $(Get-Rev $skills)" }
        # ⚠️ (U+26A0 U+FE0F) の行は Ordinal で見る (-clike は文化に沿って比べ、U+FE0F を無視して ⚠ の行にも当たる)
        Test-Case '進めない: 締めに、進めなかった clone を出す' '⚠️ 進めなかった clone がある (dotfiles-private・claude-skills) → ⚠ の行のとおりに直して、dotfiles --self-update を打ち直す ⚠️' {
            $out | Where-Object { $_.StartsWith('⚠️ ', [System.StringComparison]::Ordinal) }
        }
        Test-Case '進めない: runner を流さなければ ⚠ を繰り返さない' 0 { @($out | Where-Object { $_ -clike '==> 進めなかった clone*' }).Count }
        Test-Case '進めない: 終了コードは 1' '1' { Get-ChildValue $out 'code' }
    } finally {
        Remove-Fixture $fx
    }

    # --- 進めないもの (2): upstream が無い・未 commit の変更 (index)・分かれた
    $fx = New-Fixture
    try {
        $dot = Join-Path $fx.Clones 'dotfiles'
        $private = Join-Path $fx.Clones 'dotfiles-private'
        $skills = Join-Path $fx.Clones 'claude-skills'
        foreach ($n in $names) { $null = Add-RemoteCommit $fx $n 'more.txt' "more`n" "$n 2" }
        $null = Invoke-TestGit @('-C', $dot, 'switch', '--quiet', '-c', 'local-only')
        Write-TestFile (Join-Path $private 'README.md') "staged`n"
        $null = Invoke-TestGit @('-C', $private, 'add', 'README.md')
        $null = Invoke-TestGit @('-C', $skills, 'commit', '--quiet', '--allow-empty', '-m', 'local')
        $startSkills = Get-Rev $skills
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case '進めない: upstream が無ければ進めない' "⚠ dotfiles (local-only): upstream が無いので進めない → git -C '$dot' branch --set-upstream-to=origin/local-only で付けるか、upstream のある branch に switch する" {
            Get-CloneLines $out 'dotfiles'
        }
        Test-Case '進めない: 未 commit の変更 (index) があれば進めない' "⚠ dotfiles-private (main): 未 commit の変更があるので進めない → git -C '$private' status で見て、commit するか退けてから打ち直す" {
            Get-CloneLines $out 'dotfiles-private'
        }
        Test-Case '進めない: 分かれていれば (fast-forward できなければ) 進めない' '⚠ claude-skills (main): fast-forward できない (ローカルにだけ 1 commit・upstream にだけ 1 commit) → merge か rebase を自分で' {
            Get-CloneLines $out 'claude-skills'
        }
        Test-Case '進めない: 分かれた clone の HEAD は動かない' $startSkills { Get-Rev $skills }
        Test-Case '進めない: 3 つとも進めなければ終了コードは 1' '1' { Get-ChildValue $out 'code' }
    } finally {
        Remove-Fixture $fx
    }

    # --- 進めないもの (3): fetch が落ちた・進めると上書きされる未追跡のファイル・clone が無い
    $fx = New-Fixture
    try {
        $dot = Join-Path $fx.Clones 'dotfiles'
        $private = Join-Path $fx.Clones 'dotfiles-private'
        $skills = Join-Path $fx.Clones 'claude-skills'
        $missingRemote = Join-Path $fx.Remotes 'missing.git'
        $null = Invoke-TestGit @('-C', $dot, 'remote', 'set-url', 'origin', $missingRemote)
        $startPrivate = Get-Rev $private
        $p1 = Add-RemoteCommit $fx 'dotfiles-private' 'new.txt' "remote`n" 'private 2'
        Write-TestFile (Join-Path $private 'new.txt') "local`n"
        Remove-Item -LiteralPath $skills -Recurse -Force
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case '進めない: fetch が落ちたら進めない (手元の remote なら、オフラインの案内)' '⚠ dotfiles (main): fetch に失敗した → オフラインなら、つながってから打ち直す' {
            @(Get-CloneLines $out 'dotfiles') -split '\|' | Select-Object -First 1
        }
        Test-Case '進めない: fetch が落ちたら、下に git の出力の終わりを出す' $true { [bool](@((Get-CloneLines $out 'dotfiles') -split '\|') | Where-Object { $_ -clike '    git: *' }) }
        Test-Case '進めない: 進めると上書きされる未追跡のファイルがあれば進めない' "⚠ dotfiles-private (main): fast-forward できなかった (進めると上書きされる未追跡のファイルがあるなど) → git -C '$private' merge --ff-only origin/main を打って見る" {
            @(Get-CloneLines $out 'dotfiles-private') -split '\|' | Select-Object -First 1
        }
        Test-Case '進めない: fast-forward できなかった clone の HEAD は動かないが、fetch はしてある' "$startPrivate $p1" { "$(Get-Rev $private) $(Get-Rev $private 'origin/main')" }
        Test-Case '進めない: private な repo の clone が無いのは、このホストでは使わない (·)' '· claude-skills: clone が無い (このホストでは使わない。使うホストは win\bootstrap\Install-Bootstrap.ps1 -Private で clone する)' { Get-CloneLines $out 'claude-skills' }
        Test-Case '進めない: 締めの ⚠️ の行に、使わない clone は入れない' '⚠️ 進めなかった clone がある (dotfiles・dotfiles-private) → ⚠ の行のとおりに直して、dotfiles --self-update を打ち直す ⚠️' { $out | Where-Object { $_ -clike '⚠️ 進めなかった*' } }
        Test-Case '進めない: 終了コードは 1' '1' { Get-ChildValue $out 'code' }

        # pwsh 7.4 からの $PSNativeCommandUseErrorActionPreference を $true にした PowerShell (profile で置ける) でも、git の 0 でない終了コードで
        # 止めず (Stop と組むと例外になる)、出す行 (⚠ の下の git の出力の終わりも) と終了コードは変わらない
        $psVersion = $PSVersionTable.PSVersion
        if (($psVersion.Major -gt 7) -or (($psVersion.Major -eq 7) -and ($psVersion.Minor -ge 4))) {
            $resultLines = { param($Lines) @($Lines | Where-Object { $_ -match '^(✔|·|⚠)|^    ' }) -join '|' }
            $strict = @(Invoke-SelfUpdateChild -Fixture $fx -Command '$PSNativeCommandUseErrorActionPreference = $true; & $Script')
            Test-Case '進めない: $PSNativeCommandUseErrorActionPreference が $true でも、出す行は変わらない' (& $resultLines $out) { & $resultLines $strict }
            Test-Case '進めない: $PSNativeCommandUseErrorActionPreference が $true でも、終了コードは 1' '1' { Get-ChildValue $strict 'code' }
        } else {
            Write-Host 'skip 進めない: $PSNativeCommandUseErrorActionPreference が $true のとき (pwsh 7.4 から)'
        }
    } finally {
        Remove-Fixture $fx
    }

    # --- gh にログインできない PC の形: dotfiles だけがあり、private な repo の clone は無い。· で知らせ、終了コードは runner のもの (runner の後に
    # 繰り返さない)。dotfiles の clone が無いのは ⚠ で 1
    $fx = New-Fixture
    try {
        Remove-Item -LiteralPath (Join-Path $fx.Clones 'dotfiles-private') -Recurse -Force
        Remove-Item -LiteralPath (Join-Path $fx.Clones 'claude-skills') -Recurse -Force
        $d1 = Add-RemoteCommit $fx 'dotfiles' 'docs.txt' "docs`n" 'dotfiles 2'
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script apply')
        Test-Case '使わない clone: dotfiles は進める' $true { [bool](@((Get-CloneLines $out 'dotfiles') -split '\|') | Where-Object { $_ -clike '✔ dotfiles (main): 1 commit 進めた *' }) }
        Test-Case '使わない clone: dotfiles-private と claude-skills は · で知らせる' '2' { @($out | Where-Object { $_ -clike '· dotfiles-private: clone が無い (このホストでは使わない。*' -or $_ -clike '· claude-skills: clone が無い (このホストでは使わない。*' }).Count }
        Test-Case '使わない clone: 締めの ⚠️ の行も、runner の後の繰り返しも出さない' '0 0' {
            $verdict = @($out | Where-Object { $_ -clike '⚠️*' }).Count
            $again = @($out | Where-Object { $_ -clike '==> 進めなかった clone*' }).Count
            "$verdict $again"
        }
        Test-Case '使わない clone: 終了コードは runner のもの (0)' '0' { Get-ChildValue $out 'code' }
        Remove-Item -LiteralPath (Join-Path $fx.Clones 'dotfiles') -Recurse -Force
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case '使わない clone: dotfiles の clone が無いのは ⚠ で 1' '1 1' {
            $missing = @($out | Where-Object { $_ -clike '⚠ dotfiles: clone が無い *' }).Count
            $code = Get-ChildValue $out 'code'
            "$missing $code"
        }
    } finally {
        Remove-Fixture $fx
    }

    # --- agent-skills の clone が無い PC (この手順を足す前に bootstrap を流した PC): 資格情報なしで clone してから runner を流す
    $fx = New-Fixture
    $savedAgentSkillsUrl = $env:AGENT_SKILLS_URL
    try {
        $agentSkills = Join-Path $fx.Clones 'agent-skills'
        $agentBare = Join-Path $fx.Remotes 'agent-skills.git'
        Remove-Item -LiteralPath $agentSkills -Recurse -Force
        $a1 = Add-RemoteCommit $fx 'agent-skills' 'README.md' "v2`n" 'agent-skills 2'
        $env:AGENT_SKILLS_URL = $agentBare
        $dry = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script --dry-run')
        Test-Case 'agent-skills の clone が無い: --dry-run は clone すると出すだけ' "· agent-skills: clone が無い ($agentBare を資格情報なしの HTTPS で clone する。--dry-run なので clone しない)|False" {
            "$(Get-CloneLines $dry 'agent-skills')|$(Test-Path -LiteralPath $agentSkills)"
        }
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script apply')
        Test-Case 'agent-skills の clone が無い: clone して ✔ を出す' "✔ agent-skills: clone した ($agentBare)" { Get-CloneLines $out 'agent-skills' }
        Test-Case 'agent-skills の clone が無い: clone の HEAD は remote の main で、core.autocrlf は false' "$a1 false" {
            "$(Get-Rev $agentSkills) $(@(Invoke-TestGit @('-C', $agentSkills, 'config', '--get', 'core.autocrlf'))[0])"
        }
        Test-Case 'agent-skills の clone が無い: clone してから runner を流し、終了コードは runner のもの (0)' '0 True' {
            "$(Get-ChildValue $out 'code') $((Get-LineIndex $out '✔ agent-skills*') -lt (Get-LineIndex $out 'cargo-cwd=*'))"
        }
    } finally {
        $env:AGENT_SKILLS_URL = $savedAgentSkillsUrl
        Remove-Fixture $fx
    }

    # --- --dry-run: fetch だけして進める commit を出し、HEAD も runner も動かさない。git の repo でない・push していない commit も見る
    $fx = New-Fixture
    try {
        $dot = Join-Path $fx.Clones 'dotfiles'
        $private = Join-Path $fx.Clones 'dotfiles-private'
        $skills = Join-Path $fx.Clones 'claude-skills'
        $startDot = Get-Rev $dot
        $d1 = Add-RemoteCommit $fx 'dotfiles' 'win/powershell/dotfiles.ps1' "# v2`n" 'dotfiles 2'
        Remove-Item -LiteralPath $private -Recurse -Force
        $null = New-Item -ItemType Directory -Force -Path $private
        $null = Invoke-TestGit @('-C', $skills, 'commit', '--quiet', '--allow-empty', '-m', 'local')
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script --dry-run apply')
        Test-Case '--dry-run: 見出し' '==> dotfiles --self-update --dry-run: clone の進める commit を出す (fetch だけ。fast-forward も runner もしない)' { $out | Where-Object { $_ -clike '==> *' } }
        Test-Case '--dry-run: 進められる commit を出す' "· dotfiles (main): 1 commit 進められる ($(Get-Short $startDot) → $(Get-Short $d1)。--dry-run なので進めない)|    $(Get-Abbrev $fx 'dotfiles' $d1) dotfiles 2" {
            Get-CloneLines $out 'dotfiles'
        }
        Test-Case '--dry-run: HEAD は動かさないが、fetch はする (remote-tracking の ref は進む)' "$startDot $d1" { "$(Get-Rev $dot) $(Get-Rev $dot 'origin/dist/ready')" }
        Test-Case '--dry-run: git の repo でなければ進めない' "⚠ dotfiles-private: git の repo でない ($private) → 退けてから win\bootstrap\Install-Bootstrap.ps1 で clone し直す" { Get-CloneLines $out 'dotfiles-private' }
        Test-Case '--dry-run: push していない commit だけなら最新' '✔ claude-skills (main): 最新 (push していない commit が 1)' { Get-CloneLines $out 'claude-skills' }
        Test-Case '--dry-run: runner は流さない' '· --dry-run なので runner は流さない (進めてから流すなら、--dry-run を外す: dotfiles --self-update apply)|0' {
            "$($out | Where-Object { $_ -clike '· --dry-run *' })|$(@($out | Where-Object { $_ -like 'cargo-*' }).Count)"
        }
        $deployed = [IO.Path]::Combine($fx.Home, '.config', 'powershell', 'dotfiles.ps1')
        Test-Case '--dry-run: dotfiles.ps1 が変わるなら、進めると変わると出す' "※ 進めると dotfiles.ps1 も変わる。進めた後は、配った写し ($deployed) を dotfiles apply で配ってから、新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)" {
            $out | Where-Object { $_ -clike '※ *' }
        }
        Test-Case '--dry-run: 進めない clone があれば終了コードは 1' '1' { Get-ChildValue $out 'code' }
    } finally {
        Remove-Fixture $fx
    }

    # --- dotfiles 関数から: 進めた後に runner に渡す (dotfiles 関数と同じ場所と引数)。配った写しが新しければ、新しい PowerShell を開くだけ
    $fx = New-Fixture
    try {
        $d1 = Add-RemoteCommit $fx 'dotfiles' 'win/powershell/dotfiles.ps1' "# v2`n" 'dotfiles 2'
        Write-TestFile ([IO.Path]::Combine($fx.Home, '.config', 'powershell', 'dotfiles.ps1')) "# v2`n"
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '. $Dotfiles; dotfiles --self-update check --steps files,ntn' -CargoExit 3)
        $runnerDir = [IO.Path]::Combine($fx.Clones, 'dotfiles', 'win', 'runner')
        # 文字列の中の $( ) に、( の数の合わない引用符の字を書かない (PowerShell が $( ) の閉じを見失う)
        $dotAdvanced = @((Get-CloneLines $out 'dotfiles') -split '\|')[0] -clike '✔ dotfiles (main): 1 commit 進めた (*'
        Test-Case 'dotfiles 関数: 進めてから runner に渡す' "True|$runnerDir|run|--quiet|--release|--locked|--|check|--steps|files,ntn" {
            "$dotAdvanced|$(Get-ChildValue $out 'cargo-cwd')|$(Get-ChildValue $out 'cargo-args')"
        }
        Test-Case 'dotfiles 関数: runner は clone を進めた後に流す' $true { (Get-LineIndex $out '✔ claude-skills*') -lt (Get-LineIndex $out 'cargo-cwd=*') }
        Test-Case 'dotfiles 関数: 終了コードは runner のもの' '3' { Get-ChildValue $out 'code' }
        Test-Case 'dotfiles 関数: 配った写しが clone と同じなら、新しい PowerShell を開くだけ' '※ dotfiles.ps1 が変わった (配った写しも新しい)。新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)' {
            $out | Where-Object { $_ -clike '※ *' }
        }
        Test-Case 'dotfiles 関数: 締めの行は runner の出力の後' $true { (Get-LineIndex $out 'cargo-args=*') -lt (Get-LineIndex $out '※ *') }
        Test-Case 'dotfiles 関数: 今いる場所と、git に渡した環境変数を戻す' "$($fx.Home)|sentinel-prompt sentinel-gcm" { "$(Get-ChildValue $out 'after')|$(Get-ChildValue $out 'env-after')" }

        # --self-update なしの dotfiles 関数と同じ場所で、同じ引数を runner に渡す (script の末尾の cargo の行と dotfiles 関数の突き合わせ)
        $plain = @(Invoke-SelfUpdateChild -Fixture $fx -Command '. $Dotfiles; dotfiles check --steps files,ntn')
        Test-Case 'dotfiles 関数: --self-update の runner は、--self-update なしと同じ場所・同じ引数で打つ' "$(Get-ChildValue $plain 'cargo-cwd')|$(Get-ChildValue $plain 'cargo-args')" {
            "$(Get-ChildValue $out 'cargo-cwd')|$(Get-ChildValue $out 'cargo-args')"
        }
    } finally {
        Remove-Fixture $fx
    }

    # --- launcher (Invoke-DotfilesRunner.ps1) のある clone では、進めた後の clone の launcher を通して runner を起こす。DOTFILES_RUNNER=cargo なので、
    #     launcher は win\runner で同じ cargo を打つ (Release から落とす流れは Invoke-DotfilesRunner.Tests.ps1 と CI の通しの試験)
    $fx = New-Fixture -WithLauncher
    try {
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '. $Dotfiles; dotfiles --self-update check --steps files,ntn' -CargoExit 3 -RunnerMode 'cargo')
        $runnerDir = [IO.Path]::Combine($fx.Clones, 'dotfiles', 'win', 'runner')
        Test-Case 'launcher: --self-update の runner は、進めた後の clone の launcher が起こす (cargo のモードでは同じ cargo)' "$runnerDir|run|--quiet|--release|--locked|--|check|--steps|files,ntn|3" {
            "$(Get-ChildValue $out 'cargo-cwd')|$(Get-ChildValue $out 'cargo-args')|$(Get-ChildValue $out 'code')"
        }
        Test-Case 'launcher: cargo のモードで build することを 1 行知らせる' $true { [bool]($out | Where-Object { $_ -like '· $env:DOTFILES_RUNNER が cargo なので*' }) }
        $plain = @(Invoke-SelfUpdateChild -Fixture $fx -Command '. $Dotfiles; dotfiles check --steps files,ntn' -RunnerMode 'cargo')
        Test-Case 'launcher: --self-update なしの dotfiles 関数も、同じ launcher で同じ cargo を打つ' "$(Get-ChildValue $out 'cargo-cwd')|$(Get-ChildValue $out 'cargo-args')" {
            "$(Get-ChildValue $plain 'cargo-cwd')|$(Get-ChildValue $plain 'cargo-args')"
        }
    } finally {
        Remove-Fixture $fx
    }

    # --- 進めない clone があって runner を流したら、runner の出力の後に ⚠ をもう一度出し、終了コードの 0 と 3 を 1 にする (2 はそのまま)
    $fx = New-Fixture
    try {
        $private = Join-Path $fx.Clones 'dotfiles-private'
        Write-TestFile (Join-Path $private 'README.md') "local`n"
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script list' -CargoExit 0)
        $warn = "⚠ dotfiles-private (main): 未 commit の変更があるので進めない → git -C '$private' status で見て、commit するか退けてから打ち直す"
        $first = Get-LineIndex $out $warn
        $repeat = Get-LineIndex $out '==> 進めなかった clone (上の ⚠ と同じ)'
        Test-Case 'runner と ⚠: runner は進めない clone があっても流す' 'list' { Get-ChildValue $out 'cargo-args' | ForEach-Object { ($_ -split '\|')[-1] } }
        Test-Case 'runner と ⚠: ⚠ を runner の出力の後にもう一度出す' $true {
            ($first -ge 0) -and ($first -lt (Get-LineIndex $out 'cargo-cwd=*')) -and ($repeat -gt (Get-LineIndex $out 'cargo-args=*')) -and ($out[$repeat + 1] -ceq $warn)
        }
        Test-Case 'runner と ⚠: runner が 0 でも、進めない clone があれば 1' '1' { Get-ChildValue $out 'code' }
        $three = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script list' -CargoExit 3)
        Test-Case 'runner と ⚠: runner が 3 でも、進めない clone があれば 1' '1' { Get-ChildValue $three 'code' }
        $two = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script list' -CargoExit 2)
        Test-Case 'runner と ⚠: runner が 2 ならそのまま' '2' { Get-ChildValue $two 'code' }
    } finally {
        Remove-Fixture $fx
    }

    # --- runner が無ければ、進めた後に知らせて 2
    $fx = New-Fixture -NoRunner
    try {
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script apply')
        $runnerDir = [IO.Path]::Combine($fx.Clones, 'dotfiles', 'win', 'runner')
        Test-Case 'runner が無い: 知らせて cargo を打たない' "dotfiles の runner がありません: $runnerDir (先に win\bootstrap\Install-Bootstrap.ps1 で clone する)|0" {
            "$($out | Where-Object { $_ -clike 'dotfiles の runner がありません*' })|$(@($out | Where-Object { $_ -like 'cargo-*' }).Count)"
        }
        Test-Case 'runner が無い: 終了コードは 2' '2' { Get-ChildValue $out 'code' }
    } finally {
        Remove-Fixture $fx
    }

    # --- 引数の誤りと --help: 何も fetch しない
    $fx = New-Fixture
    try {
        $dot = Join-Path $fx.Clones 'dotfiles'
        $startTracking = Get-Rev $dot 'origin/main'
        $null = Add-RemoteCommit $fx 'dotfiles' 'more.txt' "more`n" 'dotfiles 2'
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script --force apply')
        Test-Case '引数の誤り: 誤りと使い方を出す' 'dotfiles --self-update: 知らない option です: --force|使い方: dotfiles --self-update [--dry-run] [--main] [<runner の引数>…]' {
            "$($out | Where-Object { $_ -clike 'dotfiles --self-update: *' })|$($out | Where-Object { $_ -clike '使い方: *' })"
        }
        Test-Case '引数の誤り: 何も fetch せず、runner も流さない' "$startTracking|0" { "$(Get-Rev $dot 'origin/main')|$(@($out | Where-Object { $_ -like 'cargo-*' }).Count)" }
        Test-Case '引数の誤り: 終了コードは 2' '2' { Get-ChildValue $out 'code' }
        $help = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script --help')
        Test-Case '--help: 使い方を出し、何も fetch しない' "使い方: dotfiles --self-update [--dry-run] [--main] [<runner の引数>…]|0|$startTracking" {
            "$($help | Where-Object { $_ -clike '使い方: *' })|$(@($help | Where-Object { $_ -clike '==> *' }).Count)|$(Get-Rev $dot 'origin/main')"
        }
        Test-Case '--help: 終了コードは 0' '0' { Get-ChildValue $help 'code' }
    } finally {
        Remove-Fixture $fx
    }

    # --- dist/ready ポインタ運用: 既定は origin/dist/ready 追従、--main で origin/main 先端追従、先行時は正常通過、分岐時は ⚠
    $fx = New-Fixture
    try {
        $dot = Join-Path $fx.Clones 'dotfiles'
        $dReady = Add-RemoteCommit $fx 'dotfiles' 'ready.txt' "ready`n" 'dotfiles 2 (ready)'
        $dMainOnly = Add-RemoteCommit $fx 'dotfiles' 'unbuilt.txt' "unbuilt`n" 'dotfiles 3 (main only)' -NoAdvanceReady
        # 既定では origin/dist/ready (dReady) までだけ進み、dMainOnly には進まない
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case 'dist/ready: 既定では origin/dist/ready まで進み、未準備の origin/main 先端は踏まない' "$dReady 0" {
            "$(Get-Rev $dot) $(Get-ChildValue $out 'code')"
        }
        # --main を付けると origin/main 先端 (dMainOnly) まで進む
        $outMain = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script --main')
        Test-Case 'dist/ready: --main で origin/main 先端まで進む' "$dMainOnly 0" {
            "$(Get-Rev $dot) $(Get-ChildValue $outMain 'code')"
        }
        # ローカル main が origin/dist/ready より 1 commit 先行している状態で既定の --self-update を実行 → ⚠ にせず正常通過
        $outAhead = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case 'dist/ready: ローカル main が origin/dist/ready より先行していても ⚠ にせず最新 (先行) で正常通過' '✔ dotfiles (main): 最新 (dist/ready より 1 commit 先行)|0' {
            "$(Get-CloneLines $outAhead 'dotfiles')|$(Get-ChildValue $outAhead 'code')"
        }
        # ローカルに別 commit を積んで origin/dist/ready も別方向へ進んだ (分岐) → 従来どおり ⚠ で終了コード 1
        $null = Invoke-TestGit @('-C', $dot, 'reset', '--hard', '--quiet', $dReady)
        $null = Invoke-TestGit @('-C', $dot, 'commit', '--quiet', '--allow-empty', '-m', 'local diverged')
        $null = Invoke-TestGit @('-C', (Join-Path $fx.Seeds 'dotfiles'), 'push', '--quiet', 'origin', 'HEAD:refs/heads/dist/ready')
        $outDiv = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case 'dist/ready: 本当に分岐しているとき (ahead > 0 && behind > 0) は ⚠ で終了コード 1' '⚠ dotfiles (main): fast-forward できない (ローカルにだけ 1 commit・dist/ready にだけ 1 commit) → merge か rebase を自分で|1' {
            "$(Get-CloneLines $outDiv 'dotfiles')|$(Get-ChildValue $outDiv 'code')"
        }
    } finally {
        Remove-Fixture $fx
    }

    # --- リモートに dist/ready が無い場合: 自動で origin/main へフォールバックし、案内を 1 行出す
    $fx = New-Fixture -NoDistReady
    try {
        $dot = Join-Path $fx.Clones 'dotfiles'
        $d1 = Add-RemoteCommit $fx 'dotfiles' 'fallback.txt' "fb`n" 'dotfiles 2 (no dist/ready)'
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case 'dist/ready 無し: 自動で origin/main へフォールバックして進める' "$d1 0" {
            "$(Get-Rev $dot) $(Get-ChildValue $out 'code')"
        }
        Test-Case 'dist/ready 無し: フォールバック案内を 1 行出す' $true {
            [bool]($out | Where-Object { $_ -clike '*リモートに dist/ready が無いため origin/main へフォールバックした*' })
        }
    } finally {
        Remove-Fixture $fx
    }

    # --- dotfiles が main 以外のブランチにいるときは @{upstream} を追う (dist/ready ではない)
    $fx = New-Fixture
    try {
        $dot = Join-Path $fx.Clones 'dotfiles'
        $seed = Join-Path $fx.Seeds 'dotfiles'
        $null = Invoke-TestGit @('-C', $seed, 'switch', '--quiet', '-c', 'feat/sample')
        Write-TestFile (Join-Path $seed 'feat.txt') "v1`n"
        $null = Invoke-TestGit @('-C', $seed, 'add', 'feat.txt')
        $null = Invoke-TestGit @('-C', $seed, 'commit', '--quiet', '-m', 'feat 1')
        $null = Invoke-TestGit @('-C', $seed, 'push', '--quiet', '-u', 'origin', 'feat/sample')
        $null = Invoke-TestGit @('-C', $dot, 'fetch', '--quiet', 'origin', 'feat/sample')
        $null = Invoke-TestGit @('-C', $dot, 'switch', '--quiet', '-t', 'origin/feat/sample')
        Write-TestFile (Join-Path $seed 'feat.txt') "v2`n"
        $null = Invoke-TestGit @('-C', $seed, 'add', 'feat.txt')
        $null = Invoke-TestGit @('-C', $seed, 'commit', '--quiet', '-m', 'feat 2')
        $null = Invoke-TestGit @('-C', $seed, 'push', '--quiet', 'origin', 'feat/sample')
        $featTip = @(Invoke-TestGit @('-C', $seed, 'rev-parse', 'HEAD'))[0]
        $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script')
        Test-Case 'main 以外のブランチ: dist/ready ではなく @{upstream} を追う' "$featTip 0" {
            "$(Get-Rev $dot) $(Get-ChildValue $out 'code')"
        }
    } finally {
        Remove-Fixture $fx
    }

    # --- GitHub の remote は gh の資格情報で通す (Linux だけ: git を包む偽物が、打った引数と環境変数を控える)。dotfiles の origin を GitHub の
    # ssh の URL にし、clone の設定の insteadOf (長い接頭辞の方が勝つ) で手元の bare の repo へ向ける (GitHub には出ない)
    if ($PSVersionTable.PSVersion.Major -ge 6 -and $IsLinux) {
        $fx = New-Fixture
        try {
            $bin = Join-Path $fx.Root 'bin'
            $log = Join-Path $fx.Root 'git.log'
            $gitPath = $realGit[0].Path
            Write-TestFile (Join-Path $bin 'git') ("#!/bin/sh`nprintf '%s\n' ""`$*"" >> '$log'`nprintf 'env %s %s\n' ""`$GIT_TERMINAL_PROMPT"" ""`$GCM_INTERACTIVE"" >> '$log'`nexec '$gitPath' ""`$@""`n")
            Write-TestFile (Join-Path $bin 'gh') "#!/bin/sh`nexit 1`n"
            & chmod '+x' (Join-Path $bin 'git') (Join-Path $bin 'gh')
            $dot = Join-Path $fx.Clones 'dotfiles'
            $private = Join-Path $fx.Clones 'dotfiles-private'
            $null = Invoke-TestGit @('-C', $dot, 'remote', 'set-url', 'origin', 'git@github.com:pollenjp/dotfiles.git')
            $null = Invoke-TestGit @('-C', $dot, 'config', "url.$($fx.Remotes)/.insteadOf", 'git@github.com:pollenjp/')
            $d1 = Add-RemoteCommit $fx 'dotfiles' 'more.txt' "more`n" 'dotfiles 2'
            $out = @(Invoke-SelfUpdateChild -Fixture $fx -Command '& $Script' -PathPrefix $bin)
            $calls = @(Get-Content -LiteralPath $log)
            Test-Case 'gh の資格情報: GitHub の remote の fetch に gh の組を渡す' "-c credential.https://github.com.helper= -c credential.https://github.com.helper=!'$bin/gh' auth git-credential -c url.https://github.com/.insteadOf=git@github.com: -c url.https://github.com/.insteadOf=ssh://git@github.com/ -C $dot fetch --quiet origin +refs/heads/dist/ready:refs/remotes/origin/dist/ready" {
                $calls | Where-Object { $_ -clike "* -C $dot fetch *" }
            }
            Test-Case 'gh の資格情報: 手元の remote の fetch には gh の組を渡さない' "-C $private fetch --quiet origin refs/heads/main" { $calls | Where-Object { $_ -clike "* -C $private fetch *" -or $_ -clike "-C $private fetch *" } }
            Test-Case 'gh の資格情報: どの git にもプロンプトを出させない環境変数を渡す' 'env 0 never' { $calls | Where-Object { $_ -clike 'env *' } | Sort-Object -Unique }
            Test-Case 'gh の資格情報: GitHub の remote の clone も進める' $d1 { Get-Rev $dot }
            Test-Case 'gh の資格情報: 終了コードは 0' '0' { Get-ChildValue $out 'code' }
        } finally {
            Remove-Fixture $fx
        }
    } else {
        Write-Host 'skip gh の資格情報: GitHub の remote の fetch に渡す引数と環境変数 (git を包む偽物の sh を使うので Linux の pwsh だけで流す)'
    }

    Remove-Item -LiteralPath $gitHome -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
