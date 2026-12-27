# dotfiles --self-update の中身 (win/README.md の「clone を進める (dotfiles --self-update)」。dotfiles-private の ADR 104)。
# PowerShell の dotfiles 関数 (win/powershell/dotfiles.ps1) が、配った写しでなく clone の中のこの script を呼ぶ。この script を直した pull は、
# $PROFILE で読んだ関数が古いままでも、次の dotfiles --self-update から効く (今回の分は、pull する前に読み込んだこの script のまま流れる)。
#
#   dotfiles --self-update [--dry-run] [--main] [<runner の引数>…]
#
# 1. dotfiles・dotfiles-private・claude-skills・agent-skills の clone (%USERPROFILE%\ghq\github.com\pollenjp\<名前>。bootstrap が clone する所) を、
#    fetch して fast-forward する。dotfiles 本体が main ブランチ (upstream が origin/main) にいるときは、既定でバイナリ公開済みのポインタブランチ
#    origin/dist/ready を追う (--main を付けると従来どおり origin/main 先端を追う。リモートに dist/ready が無ければ自動で origin/main へフォールバック)。
#    dotfiles-private・agent-skills-private (旧 claude-skills)・agent-skills は従来どおり @{upstream} を追う。remote が GitHub なら gh の資格情報 (HTTPS) で通す (bootstrap の clone と同じ組。nix/pkgs/git-gh)。git にも
#    Git Credential Manager にも対話のプロンプトを出させない (資格情報が無ければ、待たずに落ちて ⚠ になる)
# 2. clone が無い・git の repo でない・未 commit の変更がある・detached HEAD・upstream が無い・fetch が落ちた・fast-forward できないものは、⚠ を
#    出して飛ばし、ほかの clone と runner は続ける (Linux の nix/scripts/setup.sh の --self-update と同じ扱い。未追跡のファイルは数えない)。
#    ただし private な repo (dotfiles-private・claude-skills) の clone が無いのは「このホストでは使わない」の · にし、終了コードを変えない (gh に
#    ログインできない PC は -Private でない bootstrap で dotfiles だけを clone する。dotfiles-private の docs/adr/111_win_runner_without_gh_*)。
#    公開の skill 置き場 agent-skills の clone が無ければ、資格情報なしの HTTPS で clone する (public なので gh も UAC も要らない。どの形の
#    bootstrap も clone するが、足す前に bootstrap を流した PC には無い。進めた dotfiles の runner の手順 *-agent-skills が、同じ apply で配れるように)。
#    gh が無ければ GitHub の remote を資格情報なしの HTTPS で取る (public な dotfiles は取れる。gh があってログインしていなくても、public な repo は
#    資格情報を求められないので gh の helper は呼ばれない)
# 3. 後ろに runner の引数があれば、進めた後に runner に渡す (dotfiles 関数と同じく、進めた後の clone の launcher Invoke-DotfilesRunner.ps1 で
#    起こす。launcher は進めた後の clone の HEAD の runner に合う exe を使い、無ければ落とす。launcher の無い clone では win\runner で cargo run)
# 4. 締めに、進めなかった clone と、dotfiles.ps1 が変わったら新しい PowerShell を開くことを出す (今の PowerShell の関数は古いまま)
#
# --self-update の直後の --dry-run は、fetch して進める commit を出すだけ (fast-forward も runner もしない。fetch は remote-tracking の ref だけを
# 進める)。runner の引数の中の --dry-run (apply --dry-run) は runner のもの (clone は進める)。
#
# 終了コード: runner の終了コード (流さなければ 0)。進めなかった clone があれば、0 と 3 を 1 にする。引数の誤り・runner が無いときは 2。
#
# BOM 付きの UTF-8 で保存すること。Windows PowerShell 5.1 でも動かす (7 にしか無い書き方を使わない。Invoke-DotfilesSelfUpdate.Tests.ps1 が見る)。
# dot-source したとき (テスト) は関数だけを読み、本体は走らせない (末尾)。

# 進める clone (bootstrap の Get-RepoTargets -Private と同じ 4 つ。runner と pjp が読む)。進める順に並べる。
# agent-skills-private が存在すればそれを、無ければ claude-skills を対象にする (Resolve-DotfilesCloneNames)。
function Get-DotfilesCloneNames {
    @('dotfiles', 'dotfiles-private', 'claude-skills', 'agent-skills')
}

# 置き場の状態を見て、3 つ目の private skills repo の名前を解決する (agent-skills-private 優先、無ければ claude-skills)
function Resolve-DotfilesCloneNames {
    param([string]$Root)
    $skillsName = 'claude-skills'
    if ($Root -and (Test-Path -LiteralPath ([IO.Path]::Combine($Root, 'agent-skills-private')) -PathType Container)) {
        $skillsName = 'agent-skills-private'
    }
    @('dotfiles', 'dotfiles-private', $skillsName, 'agent-skills')
}

# private な repo の clone (無ければ「このホストでは使わない」。gh にログインできない PC には無い)
function Get-DotfilesPrivateCloneNames {
    @('dotfiles-private', 'agent-skills-private', 'claude-skills')
}

# clone が無いときに「このホストでは使わない」(·) とする clone の文。private な repo (-Private の bootstrap が clone する)。ほか (dotfiles) は空
# (無いのは ⚠。agent-skills は無ければ clone する: Add-DotfilesAgentSkillsClone)
function Get-DotfilesUnusedCloneMessage {
    param([string]$Name)
    if (@(Get-DotfilesPrivateCloneNames) -ccontains $Name) {
        return 'clone が無い (このホストでは使わない。使うホストは win\bootstrap\Install-Bootstrap.ps1 -Private で clone する)'
    }
    ''
}

# 公開の skill 置き場 agent-skills の URL (bootstrap の Get-RepoTargets と同じ)。環境変数 AGENT_SKILLS_URL があれば、それにする (試験が手元の remote を
# 渡す。Linux の nix/scripts/bootstrap-agent-skills.sh と同じ名前)
function Get-DotfilesAgentSkillsUrl {
    if ($env:AGENT_SKILLS_URL) { return "$env:AGENT_SKILLS_URL" }
    'https://github.com/pollenjp/agent-skills.git'
}

# agent-skills の clone が無いとき、資格情報なしの HTTPS で clone する (bootstrap の既定の形の clone と同じ組: github.com の credential helper を空にし、
# core.autocrlf=false を repo に書く)。結果の State は cloned (clone した)・would-clone (--dry-run。clone しない)・skipped (⚠。git が無い・clone が落ちた)
function Add-DotfilesAgentSkillsClone {
    param($Result, [string]$Directory, [string]$Git, [switch]$DryRun)
    $url = Get-DotfilesAgentSkillsUrl
    if (-not $Git) {
        $Result.Message = 'clone が無く、git も見つからない → win\bootstrap\Install-Bootstrap.ps1 で Git for Windows を入れる'
        return $Result
    }
    if ($DryRun) {
        $Result.State = 'would-clone'
        $Result.Message = "clone が無い ($url を資格情報なしの HTTPS で clone する。--dry-run なので clone しない)"
        return $Result
    }
    $parent = Split-Path -Parent $Directory
    $null = New-Item -ItemType Directory -Force -Path $parent
    $run = Invoke-DotfilesGit -Git $Git -Directory $parent -Arguments @('clone', '--quiet', '-c', 'core.autocrlf=false', $url, $Directory) -ConfigArguments @('-c', 'credential.https://github.com.helper=')
    if ($run.ExitCode -ne 0) {
        $Result.Message = "clone が無く、git clone が落ちた (終了コード $($run.ExitCode)) → github.com につながるか確かめて、dotfiles --self-update を打ち直す"
        $Result.Detail = @(Select-DotfilesTail -Lines $run.Lines)
        return $Result
    }
    $Result.State = 'cloned'
    $Result.Message = "clone した ($url)"
    $Result
}

# 使い方 (--help と、引数の誤りで出す)
function Get-DotfilesSelfUpdateUsage {
    @(
        '使い方: dotfiles --self-update [--dry-run] [--main] [<runner の引数>…]'
        '  dotfiles・dotfiles-private・claude-skills・agent-skills の clone を fetch して fast-forward し、runner の引数があれば、その後に runner に渡す'
        '  (dotfiles --self-update apply・dotfiles --self-update check --steps files,ntn など)'
        '  dotfiles 本体が main ブランチにいるときは既定で origin/dist/ready (バイナリ公開済みポインタ) を追う (無ければ origin/main へフォールバック)'
        '  --dry-run   fetch して、進める commit を出すだけ (fast-forward も runner もしない。--self-update の直後に書く)'
        '  --main      dotfiles 本体の追従先を origin/dist/ready でなく origin/main 先端にする (--self-update の直後に書く)'
        '  -h, --help  この使い方を出す'
        '  win/README.md の「clone を進める (dotfiles --self-update)」'
    ) -join "`n"
}

# dotfiles --self-update の後ろの引数を読む。頭に並んだ --self-update の option (--dry-run・--main・-h・--help。--self-update の重ねは読み捨てる) を読み、
# - で始まらない最初の引数から後ろを runner の引数にする (runner の引数の中の --dry-run は runner のもの)。知らない option は Error に入れる
# (runner の option も、--self-update の直後には書けない。runner のコマンドの後ろに書く)。配列の引数 (この script を直に呼んで
# --steps files,ntn と打つと、PowerShell が files,ntn を配列にする) は、dotfiles 関数の ConvertTo-DotfilesRunnerArgs と同じく , でつなぐ
function ConvertFrom-DotfilesSelfUpdateArgs {
    param([object[]]$Arguments)
    $dryRun = $false
    $useMain = $false
    $help = $false
    $errorText = ''
    $runnerArgs = @()
    $all = @(foreach ($x in @($Arguments)) {
            if ($null -eq $x) { continue }
            if ($x -is [array]) { (@($x) | ForEach-Object { "$_" }) -join ',' } else { "$x" }
        })
    for ($i = 0; $i -lt $all.Count; $i++) {
        $a = $all[$i]
        if (-not $a.StartsWith('-', [System.StringComparison]::Ordinal)) {
            $runnerArgs = @($all[$i..($all.Count - 1)])
            break
        }
        switch -CaseSensitive ($a) {
            '--dry-run' { $dryRun = $true }
            '--main' { $useMain = $true }
            '--self-update' { }
            '-h' { $help = $true }
            '--help' { $help = $true }
            default { if (-not $errorText) { $errorText = "知らない option です: $a" } }
        }
    }
    [pscustomobject]@{ DryRun = $dryRun; UseMain = $useMain; Help = $help; RunnerArgs = $runnerArgs; Error = $errorText }
}

# remote の URL (設定ファイルの値。insteadOf を当てる前) が GitHub か (ssh・ssh://・https。大文字小文字は問わない)。GitHub なら gh の資格情報で通す
function Test-DotfilesGitHubUrl {
    param([string]$Url)
    $u = "$Url".Trim()
    foreach ($prefix in @('git@github.com:', 'ssh://git@github.com/', 'https://github.com/')) {
        if ($u.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    $false
}

# GitHub の remote を fetch するときの git の -c の組 (bootstrap の Get-GitCloneArguments・nix/pkgs/git-gh と同じ組)。github.com の credential helper を
# 空にしてから gh を足し (Git for Windows の system の設定の Git Credential Manager を呼ばない)、GitHub の ssh の URL を https に読み替える (origin の
# URL も git の設定ファイルも書き換えない)。gh のパスは、git が helper を流す sh が読めるよう / にして一重引用符で囲む。gh が無ければ helper は
# 足さない (公開の repo は資格情報なしで取れる。private な repo は落ちて ⚠ になる)
function Get-DotfilesGitHubConfigArguments {
    param([string]$GhPath)
    $result = @('-c', 'credential.https://github.com.helper=')
    if ($GhPath) {
        $gh = $GhPath -replace '\\', '/'
        $result += @('-c', "credential.https://github.com.helper=!'$gh' auth git-credential")
    }
    $result + @('-c', 'url.https://github.com/.insteadOf=git@github.com:', '-c', 'url.https://github.com/.insteadOf=ssh://git@github.com/')
}

# PATH にある実行ファイルのパス (無ければ空)
function Find-DotfilesApplication {
    param([string]$Name)
    $found = @(Get-Command -Name $Name -CommandType Application -ErrorAction SilentlyContinue)
    if ($found.Count -eq 0) { return '' }
    "$($found[0].Path)"
}

# git を打ち、出力の行 (stdout と stderr) と終了コードを返す。git にも Git Credential Manager にも対話のプロンプトを出させない
# (GIT_TERMINAL_PROMPT=0・GCM_INTERACTIVE=never。bootstrap の clone と同じ)。git は UTF-8 で書く (commit の題の日本語) ので、読むあいだだけコンソールの
# 文字コードを UTF-8 にする (日本語の Windows の既定は CP932)。どれも今の PowerShell (dotfiles 関数を打った PowerShell) の値なので、終わったら戻す
# (Ctrl+C で止めたときも)
function Invoke-DotfilesGit {
    param([string]$Git, [string]$Directory, [string[]]$Arguments, [string[]]$ConfigArguments)
    # 5.1 では Stop のままだと、git の stderr の 1 行目で止まる
    $ErrorActionPreference = 'Continue'
    $savedPrompt = $env:GIT_TERMINAL_PROMPT
    $savedGcm = $env:GCM_INTERACTIVE
    $savedEncoding = $null
    $lines = @()
    $code = -1
    try {
        $env:GIT_TERMINAL_PROMPT = '0'
        $env:GCM_INTERACTIVE = 'never'
        try {
            $savedEncoding = [Console]::OutputEncoding
            [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
        } catch {
            $savedEncoding = $null
        }
        $all = @()
        if ($ConfigArguments) { $all += $ConfigArguments }
        $all += @('-C', $Directory)
        $all += $Arguments
        try {
            $lines = @(& $Git @all 2>&1 | ForEach-Object { "$_" })
            $code = $LASTEXITCODE
        } catch {
            $lines = @("$($_.Exception.Message)")
            $code = -1
        }
    } finally {
        $env:GIT_TERMINAL_PROMPT = $savedPrompt
        $env:GCM_INTERACTIVE = $savedGcm
        if ($null -ne $savedEncoding) {
            try { [Console]::OutputEncoding = $savedEncoding } catch { }
        }
    }
    [pscustomobject]@{ ExitCode = $code; Lines = $lines }
}

# Windows PowerShell 5.1 (.NET Framework) 向けに引数配列を CommandLineToArgvW 準拠の 1 本のコマンドライン文字列へ組む
function ConvertTo-DotfilesCommandLine {
    param([string[]]$Arguments)
    $quoted = foreach ($arg in @($Arguments)) {
        $s = if ($null -eq $arg) { '' } else { "$arg" }
        if (($s.Length -gt 0) -and ($s -notmatch '[\s"]')) {
            $s
        } else {
            $sb = New-Object System.Text.StringBuilder
            [void]$sb.Append('"')
            $backslashes = 0
            for ($i = 0; $i -lt $s.Length; $i++) {
                $ch = $s[$i]
                if ($ch -eq '\') {
                    $backslashes++
                } elseif ($ch -eq '"') {
                    [void]$sb.Append('\', ($backslashes * 2 + 1))
                    [void]$sb.Append('"')
                    $backslashes = 0
                } else {
                    if ($backslashes -gt 0) {
                        [void]$sb.Append('\', $backslashes)
                        $backslashes = 0
                    }
                    [void]$sb.Append($ch)
                }
            }
            if ($backslashes -gt 0) {
                [void]$sb.Append('\', ($backslashes * 2))
            }
            [void]$sb.Append('"')
            $sb.ToString()
        }
    }
    @($quoted) -join ' '
}

# git を非同期で起動する (4 repo の fetch を Windows PowerShell 5.1 互換のまま並列化するため)。
# PS 7 (.NET Core) は ArgumentList を、Windows PowerShell 5.1 (.NET Framework) は ConvertTo-DotfilesCommandLine の Arguments を使う。
# 対話抑止の環境変数 (GIT_TERMINAL_PROMPT=0・GCM_INTERACTIVE=never) と UTF-8 出力は子プロセスの ProcessStartInfo に直接渡す
function Start-DotfilesGitAsync {
    param([string]$Git, [string]$Directory, [string[]]$Arguments, [string[]]$ConfigArguments)
    $all = @()
    if ($ConfigArguments) { $all += $ConfigArguments }
    $all += @('-C', $Directory)
    $all += $Arguments
    try {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $Git
        $psi.UseShellExecute = $false
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $psi.CreateNoWindow = $true
        $utf8 = New-Object System.Text.UTF8Encoding $false
        $psi.StandardOutputEncoding = $utf8
        $psi.StandardErrorEncoding = $utf8
        $psi.EnvironmentVariables['GIT_TERMINAL_PROMPT'] = '0'
        $psi.EnvironmentVariables['GCM_INTERACTIVE'] = 'never'
        if ($null -ne $psi.PSObject.Properties['ArgumentList']) {
            foreach ($a in $all) { [void]$psi.ArgumentList.Add("$a") }
        } else {
            $psi.Arguments = ConvertTo-DotfilesCommandLine -Arguments $all
        }
        $proc = [System.Diagnostics.Process]::Start($psi)
        if ($null -eq $proc) {
            return [pscustomobject]@{ Process = $null; OutTask = $null; ErrTask = $null; StartError = 'プロセスを起こせなかった' }
        }
        $outTask = $proc.StandardOutput.ReadToEndAsync()
        $errTask = $proc.StandardError.ReadToEndAsync()
        [pscustomobject]@{ Process = $proc; OutTask = $outTask; ErrTask = $errTask; StartError = '' }
    } catch {
        [pscustomobject]@{ Process = $null; OutTask = $null; ErrTask = $null; StartError = "$($_.Exception.Message)" }
    }
}

# Start-DotfilesGitAsync で起こした git の終了を待ち、終了コードと stdout/stderr の行を返す
function Wait-DotfilesGitAsync {
    param($Handle)
    if ($null -eq $Handle.Process) {
        return [pscustomobject]@{ ExitCode = -1; Lines = @($Handle.StartError) }
    }
    try {
        $Handle.Process.WaitForExit()
        $stdout = $Handle.OutTask.GetAwaiter().GetResult()
        $stderr = $Handle.ErrTask.GetAwaiter().GetResult()
        $code = $Handle.Process.ExitCode
        $lines = @()
        foreach ($text in @($stdout, $stderr)) {
            if ($text) {
                $split = @($text -split "`r?`n")
                if (($split.Count -gt 0) -and ($split[$split.Count - 1] -eq '')) {
                    $split = if ($split.Count -eq 1) { @() } else { @($split[0..($split.Count - 2)]) }
                }
                $lines += $split
            }
        }
        [pscustomobject]@{ ExitCode = $code; Lines = @($lines) }
    } catch {
        [pscustomobject]@{ ExitCode = -1; Lines = @("$($_.Exception.Message)") }
    } finally {
        try { $Handle.Process.Dispose() } catch { }
    }
}

# 途中で止まったときに、残っている非同期 git プロセスを終了して破棄する
function Stop-DotfilesGitHandles {
    param([object[]]$Handles)
    foreach ($h in @($Handles)) {
        if (($null -ne $h) -and ($null -ne $h.Process)) {
            try {
                if (-not $h.Process.HasExited) { $h.Process.Kill() }
            } catch { }
            try { $h.Process.Dispose() } catch { }
        }
    }
}

# 行の並びの 1 行目 (前後の空白を除く。無ければ空)
function Get-DotfilesFirstLine {
    param([string[]]$Lines)
    $all = @($Lines)
    if ($all.Count -eq 0) { return '' }
    "$($all[0])".Trim()
}

# git の出力の終わりの何行か (⚠ の行の下に出す)
function Select-DotfilesTail {
    param([string[]]$Lines, [int]$Count = 3)
    @(@($Lines) | Where-Object { "$_".Trim() } | Select-Object -Last $Count)
}

# git の設定の値 (無ければ空)
function Get-DotfilesGitConfigValue {
    param([string]$Git, [string]$Directory, [string]$Key)
    $c = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments @('config', '--get', $Key)
    if ($c.ExitCode -ne 0) { return '' }
    Get-DotfilesFirstLine -Lines $c.Lines
}

# commit の SHA (引けなければ空)
function Get-DotfilesRevision {
    param([string]$Git, [string]$Directory, [string]$Rev)
    $c = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments @('rev-parse', '--verify', '--quiet', $Rev)
    if ($c.ExitCode -ne 0) { return '' }
    Get-DotfilesFirstLine -Lines $c.Lines
}

# 範囲の commit の数 (数えられなければ -1)
function Get-DotfilesCommitCount {
    param([string]$Git, [string]$Directory, [string]$Range)
    $c = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments @('rev-list', '--count', $Range)
    $n = 0
    if (($c.ExitCode -ne 0) -or -not [int]::TryParse((Get-DotfilesFirstLine -Lines $c.Lines), [ref]$n)) { return -1 }
    $n
}

# git が思わぬ形で落ちたときの結果 (⚠ の行に、打った git のコマンドと終了コード。下に git の出力の終わり)
function Set-DotfilesCloneFailure {
    param($Result, [string]$What, $Run)
    $Result.State = 'skipped'
    $Result.Message = "git $What が落ちた (終了コード $($Run.ExitCode))"
    $Result.Detail = @(Select-DotfilesTail -Lines $Run.Lines)
    $Result
}

# clone の fetch 前のローカル確認 (存在・.git・branch・未 commit の変更・detached・upstream・remote URL)。
# fetch できる状態なら Ready = $true と fetch に使う値 (Remote・Merge・Config・At・UseReadyPointer・FetchSpec) を返す。進められない・unused・cloned なら Ready = $false
function Test-DotfilesCloneReady {
    param([string]$Name, [string]$Directory, [string]$Git, [string]$GhPath, [switch]$DryRun, [switch]$UseMain)
    $r = [pscustomobject]@{
        Name = $Name; Directory = $Directory; State = 'skipped'; Branch = ''; Before = ''; After = ''; Count = 0; Ahead = 0
        Log = @(); Message = ''; Detail = @(); WatchChanged = $false; TargetLabel = ''; Notice = ''
    }
    $done = {
        param($Res)
        [pscustomobject]@{ Result = $Res; Ready = $false; At = ''; Remote = ''; Merge = ''; Config = @(); UseReadyPointer = $false; FetchSpec = '' }
    }
    if (-not (Test-Path -LiteralPath $Directory -PathType Container)) {
        if ($Name -ceq 'agent-skills') {
            return (& $done (Add-DotfilesAgentSkillsClone -Result $r -Directory $Directory -Git $Git -DryRun:$DryRun))
        }
        $unused = Get-DotfilesUnusedCloneMessage -Name $Name
        if ($unused) {
            $r.State = 'unused'
            $r.Message = $unused
            return (& $done $r)
        }
        $r.Message = "clone が無い ($Directory) → win\bootstrap\Install-Bootstrap.ps1 で clone する"
        return (& $done $r)
    }
    if (-not (Test-Path -LiteralPath (Join-Path $Directory '.git'))) {
        $r.Message = "git の repo でない ($Directory) → 退けてから win\bootstrap\Install-Bootstrap.ps1 で clone し直す"
        return (& $done $r)
    }
    if (-not $Git) {
        $r.Message = 'git が見つからない → win\bootstrap\Install-Bootstrap.ps1 で Git for Windows を入れる'
        return (& $done $r)
    }
    # 直し方の行に出す git -C '<clone>' (PowerShell にそのまま打てる形)
    $at = "git -C '$($Directory -replace "'", "''")'"

    # 今の branch (行の頭に出す。detached HEAD なら空。detached の ⚠ は、未 commit の変更を見た後に出す: setup.sh と同じ順)
    $b = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments @('symbolic-ref', '--short', '-q', 'HEAD')
    if (($b.ExitCode -ne 0) -and ($b.ExitCode -ne 1)) { return (& $done (Set-DotfilesCloneFailure -Result $r -What 'symbolic-ref' -Run $b)) }
    $branch = ''
    if ($b.ExitCode -eq 0) { $branch = Get-DotfilesFirstLine -Lines $b.Lines }
    $r.Branch = $branch

    # 未 commit の変更 (作業ツリーと index。未追跡のファイルは数えない: 進めると上書きされるなら merge が断り、下の ⚠ になる)
    foreach ($cached in @($false, $true)) {
        $diffArgs = @('diff', '--quiet')
        if ($cached) { $diffArgs = @('diff', '--cached', '--quiet') }
        $d = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments $diffArgs
        if ($d.ExitCode -eq 1) {
            $r.Message = "未 commit の変更があるので進めない → $at status で見て、commit するか退けてから打ち直す"
            return (& $done $r)
        }
        if ($d.ExitCode -ne 0) { return (& $done (Set-DotfilesCloneFailure -Result $r -What ($diffArgs -join ' ') -Run $d)) }
    }

    # branch と upstream
    if (-not $branch) {
        $r.Message = "detached HEAD なので進めない → branch に switch してから打ち直す ($at switch main など)"
        return (& $done $r)
    }
    $remote = Get-DotfilesGitConfigValue -Git $Git -Directory $Directory -Key "branch.$branch.remote"
    $merge = Get-DotfilesGitConfigValue -Git $Git -Directory $Directory -Key "branch.$branch.merge"
    if ((-not $remote) -or (-not $merge)) {
        $r.Message = "upstream が無いので進めない → $at branch --set-upstream-to=origin/$branch で付けるか、upstream のある branch に switch する"
        return (& $done $r)
    }

    # fetch (dotfiles 本体かつ main ブランチで --main 無指定なら dist/ready ポインタ、それ以外は upstream の branch)。GitHub なら gh の資格情報で通す
    $url = Get-DotfilesGitConfigValue -Git $Git -Directory $Directory -Key "remote.$remote.url"
    $config = @()
    if (Test-DotfilesGitHubUrl -Url $url) { $config = @(Get-DotfilesGitHubConfigArguments -GhPath $GhPath) }
    $useReady = ($Name -ceq 'dotfiles') -and ($branch -ceq 'main') -and ($merge -ceq 'refs/heads/main') -and (-not $UseMain)
    $fetchSpec = $merge
    if ($useReady) { $fetchSpec = "+refs/heads/dist/ready:refs/remotes/$remote/dist/ready" }
    [pscustomobject]@{ Result = $r; Ready = $true; At = $at; Remote = $remote; Merge = $merge; Config = $config; UseReadyPointer = $useReady; FetchSpec = $fetchSpec }
}

# fetch 後の処理 (dist/ready または upstream の差分確認・ログ取得・fast-forward)。
function Complete-DotfilesClone {
    param($Prep, $FetchRun, [string]$Git, [string]$GhPath, [switch]$DryRun, [string]$WatchPath = '')
    $r = $Prep.Result
    $Directory = $r.Directory
    $at = $Prep.At
    $remote = $Prep.Remote
    $merge = $Prep.Merge
    $config = @($Prep.Config)
    $useReady = [bool]$Prep.UseReadyPointer
    $f = $FetchRun
    if ($useReady -and ($f.ExitCode -ne 0)) {
        # リモートに dist/ready ブランチが無い場合 (初回移行前・テスト環境など) は origin/main へフォールバックする
        $fallbackFetch = Invoke-DotfilesGit -Git $Git -Directory $Directory -ConfigArguments $config -Arguments @('fetch', '--quiet', $remote, $merge)
        if ($fallbackFetch.ExitCode -eq 0) {
            $useReady = $false
            $r.Notice = "リモートに dist/ready が無いため $remote/$($r.Branch) へフォールバックした"
            $f = $fallbackFetch
        } else {
            $f = $fallbackFetch
        }
    }
    if ($f.ExitCode -ne 0) {
        $hint = 'オフラインなら、つながってから打ち直す'
        if ($config.Count -gt 0) {
            if ($GhPath) {
                $hint = 'gh の資格情報 (HTTPS) で通している。gh auth status で、この repo を読めるアカウントでログインしているかを確かめる'
            } else {
                $hint = 'gh が見つからない (GitHub の private な repo は gh の資格情報で通す) → win\bootstrap\Install-Bootstrap.ps1 で gh を入れてログインする'
            }
        }
        $r.Message = "fetch に失敗した → $hint"
        $r.Detail = @(Select-DotfilesTail -Lines $f.Lines)
        return $r
    }
    $targetRef = ''
    if ($useReady) {
        $targetRef = "refs/remotes/$remote/dist/ready"
        $r.TargetLabel = 'dist/ready'
    } else {
        $u = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments @('rev-parse', '--symbolic-full-name', '@{upstream}')
        if ($u.ExitCode -eq 0) { $targetRef = Get-DotfilesFirstLine -Lines $u.Lines }
        if (-not $targetRef) {
            $r.Message = "upstream ($remote の $merge) を引けない → $at branch -vv で見る"
            $r.Detail = @(Select-DotfilesTail -Lines $u.Lines)
            return $r
        }
    }
    $head = Get-DotfilesRevision -Git $Git -Directory $Directory -Rev 'HEAD'
    $target = Get-DotfilesRevision -Git $Git -Directory $Directory -Rev $targetRef
    $behind = -1
    $ahead = -1
    if ($head -and $target) {
        $behind = Get-DotfilesCommitCount -Git $Git -Directory $Directory -Range "$head..$target"
        $ahead = Get-DotfilesCommitCount -Git $Git -Directory $Directory -Range "$target..$head"
    }
    if (($behind -lt 0) -or ($ahead -lt 0)) {
        $r.Message = "HEAD と比較先 ($targetRef) の差を数えられない → $at status で見る"
        return $r
    }
    $r.Before = $head
    $r.Ahead = $ahead
    if ($behind -eq 0) {
        $r.State = 'current'
        $r.After = $head
        return $r
    }
    if ($ahead -gt 0) {
        $targetName = 'upstream'
        if ($useReady) { $targetName = 'dist/ready' }
        $r.Message = "fast-forward できない (ローカルにだけ $ahead commit・$targetName にだけ $behind commit) → merge か rebase を自分で"
        return $r
    }

    # 進める commit (新しい順に 15 まで) と、見張るファイルが変わるか
    $r.Count = $behind
    $log = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments @('log', '--format=%h %s', '-n', '15', "$head..$target")
    if ($log.ExitCode -eq 0) { $r.Log = @($log.Lines) }
    if ($WatchPath) {
        $w = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments @('diff', '--quiet', $head, $target, '--', $WatchPath)
        $r.WatchChanged = ($w.ExitCode -eq 1)
    }
    if ($DryRun) {
        $r.State = 'would-update'
        $r.After = $target
        return $r
    }
    # 数えた commit まで進める (fetch し直さない)
    $m = Invoke-DotfilesGit -Git $Git -Directory $Directory -Arguments @('merge', '--ff-only', '--quiet', $target)
    if ($m.ExitCode -ne 0) {
        $short = $targetRef -replace '^refs/remotes/', ''
        $r.Message = "fast-forward できなかった (進めると上書きされる未追跡のファイルがあるなど) → $at merge --ff-only $short を打って見る"
        $r.Detail = @(Select-DotfilesTail -Lines $m.Lines -Count 5)
        $r.WatchChanged = $false
        return $r
    }
    $r.State = 'updated'
    $r.After = $target
    $r
}

# clone を 1 つ進める (-DryRun なら fetch して、進める commit を数えるだけ)。結果の State は updated (進めた)・current (最新)・would-update
# (--dry-run で、進められる)・cloned / would-clone (agent-skills の clone が無く、clone した / --dry-run で clone する)・unused (private な repo の clone が無い。
# このホストでは使わない · で、終了コードに数えない)・skipped (⚠。Message に、
# わけと直し方)。-WatchPath のファイルが進める commit で変わるなら WatchChanged
# (dotfiles の clone の win/powershell/dotfiles.ps1)。順と飛ばす条件は Linux の setup.sh の pull_repo と同じ
function Update-DotfilesClone {
    param([string]$Name, [string]$Directory, [string]$Git, [string]$GhPath, [switch]$DryRun, [switch]$UseMain, [string]$WatchPath = '')
    $prep = Test-DotfilesCloneReady -Name $Name -Directory $Directory -Git $Git -GhPath $GhPath -DryRun:$DryRun -UseMain:$UseMain
    if (-not $prep.Ready) { return $prep.Result }
    $f = Invoke-DotfilesGit -Git $Git -Directory $Directory -ConfigArguments $prep.Config -Arguments @('fetch', '--quiet', $prep.Remote, $prep.FetchSpec)
    Complete-DotfilesClone -Prep $prep -FetchRun $f -Git $Git -GhPath $GhPath -DryRun:$DryRun -WatchPath $WatchPath
}

# SHA の頭 7 字
function Get-DotfilesShortSha {
    param([string]$Sha)
    if ($Sha.Length -gt 7) { return $Sha.Substring(0, 7) }
    $Sha
}

# 出す行 1 つ (Color は Write-Host の色。空なら付けない)
function New-DotfilesLine {
    param([string]$Text, [string]$Color = '')
    [pscustomobject]@{ Text = $Text; Color = $Color }
}

# clone 1 つの結果の行。頭の印は runner の締めの表と同じ (✔ 揃っている・· 知らせるだけ (使わない clone も)・⚠ 直すことがある)。進める commit は下に 1 行ずつ
function Format-DotfilesCloneResult {
    param($Result)
    $label = $Result.Name
    if ($Result.Branch) { $label = "$($Result.Name) ($($Result.Branch))" }
    $range = "$(Get-DotfilesShortSha $Result.Before) → $(Get-DotfilesShortSha $Result.After)"
    $lines = @()
    switch ($Result.State) {
        'updated' { $lines += New-DotfilesLine "✔ $($label): $($Result.Count) commit 進めた ($range)" 'Green' }
        'would-update' { $lines += New-DotfilesLine "· $($label): $($Result.Count) commit 進められる ($range。--dry-run なので進めない)" }
        'current' {
            $text = "✔ $($label): 最新"
            if ($Result.Ahead -gt 0) {
                $targetLabel = ''
                if ($null -ne $Result.PSObject.Properties['TargetLabel']) { $targetLabel = "$($Result.TargetLabel)" }
                if ($targetLabel -ceq 'dist/ready') {
                    $text = "$text (dist/ready より $($Result.Ahead) commit 先行)"
                } else {
                    $text = "$text (push していない commit が $($Result.Ahead))"
                }
            }
            $lines += New-DotfilesLine $text 'Green'
        }
        'unused' { $lines += New-DotfilesLine "· $($label): $($Result.Message)" }
        'cloned' { $lines += New-DotfilesLine "✔ $($label): $($Result.Message)" 'Green' }
        'would-clone' { $lines += New-DotfilesLine "· $($label): $($Result.Message)" }
        default { $lines += New-DotfilesLine "⚠ $($label): $($Result.Message)" 'Yellow' }
    }
    if (($null -ne $Result.PSObject.Properties['Notice']) -and $Result.Notice) {
        $lines += New-DotfilesLine "    ※ $($Result.Notice)"
    }
    if (($Result.State -eq 'updated') -or ($Result.State -eq 'would-update')) {
        foreach ($l in @($Result.Log)) { $lines += New-DotfilesLine "    $l" }
        $rest = $Result.Count - @($Result.Log).Count
        if ($rest -gt 0) { $lines += New-DotfilesLine "    … ほか $rest commit" }
    }
    foreach ($l in @($Result.Detail)) { $lines += New-DotfilesLine "    git: $l" }
    $lines
}

# 1 行を出す。色は、環境変数 NO_COLOR が空のときだけ付ける (runner と同じ)
function Write-DotfilesLine {
    param([string]$Text, [string]$Color = '')
    if ($Color -and -not $env:NO_COLOR) {
        Write-Host $Text -ForegroundColor $Color
    } else {
        Write-Host $Text
    }
}

# 2 つのファイルが同じ中身か (どちらかが無ければ違う)
function Test-DotfilesSameFile {
    param([string]$Path, [string]$Other)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    if (-not (Test-Path -LiteralPath $Other -PathType Leaf)) { return $false }
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -eq (Get-FileHash -LiteralPath $Other -Algorithm SHA256).Hash
}

# dotfiles.ps1 が変わったときの締めの行。今の PowerShell の関数 (dotfiles・略語・Vi モードの割り当てなど) は、開いたときに配った写し
# (%USERPROFILE%\.config\powershell\dotfiles.ps1) から読んだものなので、写しを新しくしてから新しい PowerShell を開く。写しを配るのは
# dotfiles apply (files)
function Get-DotfilesProfileNotice {
    param([bool]$DryRun, [string]$CloneFile, [string]$DeployedFile)
    $deploy = 'dotfiles apply で配ってから'
    if ($DryRun) {
        return "※ 進めると dotfiles.ps1 も変わる。進めた後は、配った写し ($DeployedFile) を $deploy、新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)"
    }
    if (Test-DotfilesSameFile -Path $CloneFile -Other $DeployedFile) {
        return '※ dotfiles.ps1 が変わった (配った写しも新しい)。新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)'
    }
    "※ dotfiles.ps1 が変わった。配った写し ($DeployedFile) はまだ古いので、$deploy、新しい PowerShell を開く (今の PowerShell の dotfiles 関数などは古いまま)"
}

# 進めるときの見出し。gh が無ければ、GitHub の remote は資格情報なしの HTTPS で取る (public な repo だけ取れる)
function Get-DotfilesSelfUpdateHeading {
    param([bool]$HaveGh)
    if ($HaveGh) {
        return '==> dotfiles --self-update: clone を進める (fetch して fast-forward。GitHub の remote は gh の資格情報で HTTPS を通す)'
    }
    '==> dotfiles --self-update: clone を進める (fetch して fast-forward。gh が無いので、GitHub の remote は資格情報なしの HTTPS で取る。public な repo だけ取れる)'
}

# 引数を読み、clone を進めて、行を出す。runner を流すかと、締めに使うものを返す (ExitCode が $null でなければ、引数の誤りか --help で、
# そこで終わる)。runner は呼び出し元 (末尾) が流す: ここで流すと、この関数の戻り値を受けるために PowerShell が cargo の出力をパイプで受け、
# runner が端末を見られない (色が付かない・出力が戻り値に混ざる)
function Invoke-DotfilesSelfUpdate {
    param([object[]]$Arguments)
    $state = [pscustomobject]@{
        ExitCode = $null; DryRun = $false; Results = @(); Runner = ''; RunnerArgs = @(); RunnerMissing = $false
        DotfilesDir = ''; DeployedProfile = ''
    }
    $parsed = ConvertFrom-DotfilesSelfUpdateArgs -Arguments $Arguments
    if ($parsed.Error) {
        Write-DotfilesLine "dotfiles --self-update: $($parsed.Error)" 'Red'
        Write-Host (Get-DotfilesSelfUpdateUsage)
        $state.ExitCode = 2
        return $state
    }
    if ($parsed.Help) {
        Write-Host (Get-DotfilesSelfUpdateUsage)
        $state.ExitCode = 0
        return $state
    }
    $state.DryRun = $parsed.DryRun
    $state.RunnerArgs = @($parsed.RunnerArgs)
    $useMain = $parsed.UseMain
    $root = [IO.Path]::Combine($HOME, 'ghq', 'github.com', 'pollenjp')
    $state.DotfilesDir = [IO.Path]::Combine($root, 'dotfiles')
    $state.DeployedProfile = [IO.Path]::Combine($HOME, '.config', 'powershell', 'dotfiles.ps1')
    $git = Find-DotfilesApplication -Name 'git'
    $gh = Find-DotfilesApplication -Name 'gh'
    if ($state.DryRun) {
        Write-DotfilesLine '==> dotfiles --self-update --dry-run: clone の進める commit を出す (fetch だけ。fast-forward も runner もしない)'
    } else {
        Write-DotfilesLine (Get-DotfilesSelfUpdateHeading -HaveGh ([bool]$gh))
    }
    # 1. ローカル事前確認 (存在・dirty・detached・upstream) を 4 repo 分実施
    $entries = @()
    foreach ($name in @(Resolve-DotfilesCloneNames -Root $root)) {
        $watch = ''
        if ($name -ceq 'dotfiles') { $watch = 'win/powershell/dotfiles.ps1' }
        $dir = [IO.Path]::Combine($root, $name)
        $prep = Test-DotfilesCloneReady -Name $name -Directory $dir -Git $git -GhPath $gh -DryRun:$state.DryRun -UseMain:$useMain
        $entries += [pscustomobject]@{ Name = $name; Watch = $watch; Prep = $prep; Handle = $null; FetchRun = $null }
    }
    # 2. fetch 可能な clone の git fetch をすべて非同期で並列起動し、完了を待つ
    $handles = @()
    try {
        foreach ($entry in $entries) {
            if ($entry.Prep.Ready) {
                $h = Start-DotfilesGitAsync -Git $git -Directory $entry.Prep.Result.Directory -ConfigArguments $entry.Prep.Config -Arguments @('fetch', '--quiet', $entry.Prep.Remote, $entry.Prep.FetchSpec)
                $entry.Handle = $h
                $handles += $h
            }
        }
        foreach ($entry in $entries) {
            if ($entry.Prep.Ready) {
                $entry.FetchRun = Wait-DotfilesGitAsync -Handle $entry.Handle
                $entry.Handle = $null
            }
        }
    } finally {
        Stop-DotfilesGitHandles -Handles $handles
    }
    # 3. 規定の repo 順で fast-forward と結果出力を行う
    $results = @()
    foreach ($entry in $entries) {
        if ($entry.Prep.Ready) {
            $r = Complete-DotfilesClone -Prep $entry.Prep -FetchRun $entry.FetchRun -Git $git -GhPath $gh -DryRun:$state.DryRun -WatchPath $entry.Watch
        } else {
            $r = $entry.Prep.Result
        }
        foreach ($line in @(Format-DotfilesCloneResult -Result $r)) { Write-DotfilesLine $line.Text $line.Color }
        $results += $r
    }
    $state.Results = $results
    if ($state.RunnerArgs.Count -gt 0) {
        if ($state.DryRun) {
            Write-DotfilesLine "· --dry-run なので runner は流さない (進めてから流すなら、--dry-run を外す: dotfiles --self-update $($state.RunnerArgs -join ' '))"
        } else {
            $runner = [IO.Path]::Combine($state.DotfilesDir, 'win', 'runner')
            if (Test-Path -LiteralPath ([IO.Path]::Combine($runner, 'Cargo.toml')) -PathType Leaf) {
                $state.Runner = $runner
            } else {
                Write-DotfilesLine "dotfiles の runner がありません: $runner (先に win\bootstrap\Install-Bootstrap.ps1 で clone する)" 'Yellow'
                $state.RunnerMissing = $true
            }
        }
    }
    $state
}

# 締め: 進めなかった clone (runner を流したら、その出力の後にもう一度) と、dotfiles.ps1 が変わったことを出し、終了コードを返す
function Complete-DotfilesSelfUpdate {
    param($State, $RunnerCode)
    $code = 0
    if ($State.RunnerMissing) {
        $code = 2
    } elseif ($null -ne $RunnerCode) {
        $code = [int]$RunnerCode
    }
    $skipped = @($State.Results | Where-Object { $_.State -eq 'skipped' })
    if ($skipped.Count -gt 0) {
        if ($State.Runner) {
            Write-Host ''
            Write-DotfilesLine '==> 進めなかった clone (上の ⚠ と同じ)'
            foreach ($r in $skipped) {
                $first = @(Format-DotfilesCloneResult -Result $r)[0]
                Write-DotfilesLine $first.Text $first.Color
            }
        }
        $names = @($skipped | ForEach-Object { $_.Name }) -join '・'
        Write-DotfilesLine "⚠️ 進めなかった clone がある ($names) → ⚠ の行のとおりに直して、dotfiles --self-update を打ち直す ⚠️" 'Yellow'
        if (($code -eq 0) -or ($code -eq 3)) { $code = 1 }
    }
    $dotfiles = @($State.Results | Where-Object { $_.Name -ceq 'dotfiles' })
    if (($dotfiles.Count -gt 0) -and $dotfiles[0].WatchChanged) {
        $clonePs1 = [IO.Path]::Combine($State.DotfilesDir, 'win', 'powershell', 'dotfiles.ps1')
        Write-DotfilesLine (Get-DotfilesProfileNotice -DryRun $State.DryRun -CloneFile $clonePs1 -DeployedFile $State.DeployedProfile) 'Yellow'
    }
    $code
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# runner はここ (script の上の段) で流す。関数の中で流して戻り値を受けると、PowerShell が cargo の出力をパイプで受けてしまう (Invoke-DotfilesSelfUpdate)。
# 思わぬ例外は受け止めて終了コード 2 で終える。Ctrl+C で止めると catch を通らずに finally だけが流れるので、止めたことを出して終了コード 1 で終える
# (bootstrap と同じ。git に渡した環境変数とコンソールの文字コードは Invoke-DotfilesGit の finally が戻し、今いる場所は下の finally が戻す)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    # 外のコマンド (git・cargo) の終了コードは自分で読む。pwsh 7.4 からの $PSNativeCommandUseErrorActionPreference を profile で $true にしていると、
    # 0 でない終了コードが誤りの行になって git の出力に混ざり、Stop と組んだ cargo では例外になって締めが飛ぶ。この script の段で $false にする
    # (この script の関数にも効く。5.1 には無い変数で、置いても何も起きない)
    $PSNativeCommandUseErrorActionPreference = $false
    Set-StrictMode -Version Latest
    $exitCode = $null
    try {
        $state = Invoke-DotfilesSelfUpdate -Arguments @($args)
        if ($null -ne $state.ExitCode) {
            $exitCode = $state.ExitCode
        } else {
            $runnerCode = $null
            if ($state.Runner) {
                Write-Host ''
                # dotfiles 関数 (dotfiles.ps1) と同じ打ち方: 進めた後の clone の launcher に clone と引数を渡す。launcher の無い clone では、
                # win\runner に入ってから cargo run を打ち、'--' は引用符で囲む (理由は dotfiles 関数の注意)。
                # Invoke-DotfilesSelfUpdate.Tests.ps1 が、dotfiles 関数と同じものを同じ引数で打つかを突き合わせる
                $runnerArgs = @($state.RunnerArgs)
                $launcher = [IO.Path]::Combine($state.DotfilesDir, 'win', 'powershell', 'Invoke-DotfilesRunner.ps1')
                if (Test-Path -LiteralPath $launcher -PathType Leaf) {
                    & $launcher $state.DotfilesDir @runnerArgs
                    $runnerCode = $LASTEXITCODE
                } else {
                    Push-Location -LiteralPath $state.Runner
                    try {
                        cargo run --quiet --release --locked '--' @runnerArgs
                        $runnerCode = $LASTEXITCODE
                    } finally {
                        Pop-Location
                    }
                }
            }
            $exitCode = Complete-DotfilesSelfUpdate -State $state -RunnerCode $runnerCode
        }
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        $exitCode = 2
    } finally {
        if ($null -eq $exitCode) {
            Write-Host ''
            Write-Host '⚠️ 途中で止めた (Ctrl+C)。clone を進めきれていないことがあるので、dotfiles --self-update を打ち直す ⚠️' -ForegroundColor Yellow
            exit 1
        }
    }
    exit $exitCode
}
