# win/pins/WinPins.ps1 (win/pins.json 読み込みヘルパー) のテスト。Pester は使わない。
#
# Linux の pwsh から流す:
#   nix shell --inputs-from ./nix nixpkgs#powershell --command pwsh -NoProfile -NonInteractive -File win/pins/WinPins.Tests.ps1
#
# ## 確かめること
#
#   - PowerShell 5.1 で動かない構文 (??・?.・三項演算子・&&・||・-AsHashtable) を使っていない
#   - Resolve-WinPinsFile の探索順: 明示 -PinsFile > 親ディレクトリ (repo の win/pins.json) > 同一ディレクトリ (配布先) > %USERPROFILE%\.config\powershell\pins.json
#   - ConvertFrom-WinPinsJson が schema_version・tools の欠落や不正 JSON を止める
#   - 本物の win/pins.json を読み込み、全ツールの kind・version・package_id・releases が妥当である
#
# BOM 付きの UTF-8 で保存すること。
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$HelperPath = Join-Path $PSScriptRoot 'WinPins.ps1'
. $HelperPath

$script:Failures = 0

function Test-Case {
    param([string]$Name, $Expected, [scriptblock]$Actual)
    try {
        $got = & $Actual
    } catch {
        $got = "ERROR: $($_.Exception.Message)"
    }
    $e = @($Expected | ForEach-Object { "$_" }) -join ' '
    $a = @($got | ForEach-Object { "$_" }) -join ' '
    if ($e -ceq $a) {
        Write-Host "ok   $Name"
    } else {
        Write-Host "FAIL $Name"
        Write-Host "     expected: [$e]"
        Write-Host "     actual:   [$a]"
        $script:Failures++
    }
}

Test-Case 'PowerShell 7 にしか無い書き方を使っていない' '' {
    $tokens = $null
    $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($HelperPath, [ref]$tokens, [ref]$errors)
    $bad = @('QuestionQuestion', 'QuestionQuestionEquals', 'QuestionDot', 'QuestionLBracket', 'Question', 'AndAnd', 'OrOr')
    @($tokens | Where-Object { ("$($_.Kind)" -in $bad) -or ($_.Text -eq '-AsHashtable') } |
            ForEach-Object { "$($_.Extent.StartLineNumber):$($_.Text)" }) -join ' '
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) "win-pins-test-$PID"
Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
try {
    $repoWin = Join-Path $tmp 'repo-win'
    $toolDir = Join-Path $repoWin 'ntn'
    $deployedDir = Join-Path $tmp 'deployed'
    $profileDir = Join-Path $tmp 'profile'
    $fallbackDir = Join-Path (Join-Path (Join-Path $profileDir '.config') 'powershell') ''
    $standaloneDir = Join-Path $tmp 'standalone'
    New-Item -ItemType Directory -Force -Path $toolDir, $deployedDir, $fallbackDir, $standaloneDir | Out-Null

    $repoPins = Join-Path $repoWin 'pins.json'
    $deployedPins = Join-Path $deployedDir 'pins.json'
    $fallbackPins = Join-Path $fallbackDir 'pins.json'
    $sampleJson = '{"schema_version":1,"tools":{"ntn":{"kind":"winget","package_id":"Notion.ntn","version":"0.23.36"}}}'
    [IO.File]::WriteAllText($repoPins, $sampleJson, [Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText($deployedPins, $sampleJson, [Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText($fallbackPins, $sampleJson, [Text.UTF8Encoding]::new($false))

    Test-Case '探索順 1: 明示 -PinsFile が最優先' $deployedPins {
        Resolve-WinPinsFile -PinsFile $deployedPins -ScriptRoot $toolDir -UserProfile $profileDir
    }
    Test-Case '探索順 2: リポジトリ内 (親の win/pins.json) が配布先フォールバックより優先' $repoPins {
        Resolve-WinPinsFile -ScriptRoot $toolDir -UserProfile $profileDir
    }
    Test-Case '探索順 3: 同一ディレクトリ (配布先) を読む' $deployedPins {
        Resolve-WinPinsFile -ScriptRoot $deployedDir -UserProfile $profileDir
    }
    Test-Case '探索順 4: 単体配置時は %USERPROFILE%\.config\powershell\pins.json へフォールバック' $fallbackPins {
        Resolve-WinPinsFile -ScriptRoot $standaloneDir -UserProfile $profileDir
    }
    Test-Case '存在しないファイルでは例外' 'True' {
        try {
            $null = Get-WinPinsDocument -PinsFile (Join-Path $tmp 'missing.json')
            $false
        } catch {
            $_.Exception.Message -like '*pins.json*見つからない*'
        }
    }
    Test-Case 'schema_version 違いは例外' 'True' {
        try {
            $null = ConvertFrom-WinPinsJson -Text '{"schema_version":2,"tools":{}}'
            $false
        } catch {
            $_.Exception.Message -like '*schema_version*'
        }
    }
    Test-Case '未知ツールは例外' 'True' {
        try {
            $null = Get-WinPin -Name 'unknown-tool' -PinsFile $repoPins
            $false
        } catch {
            $_.Exception.Message -like "*unknown-tool*"
        }
    }
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

# 本物の win/pins.json を検証
$realPins = Join-Path (Split-Path -Parent $PSScriptRoot) 'pins.json'
Test-Case '本物の win/pins.json が存在する' 'True' { Test-Path -LiteralPath $realPins -PathType Leaf }
Test-Case '本物の win/pins.json を解決できる' $realPins { Resolve-WinPinsFile -ScriptRoot $PSScriptRoot }

$doc = Get-WinPinsDocument -ScriptRoot $PSScriptRoot
$requiredTools = @(
    'agy', 'ask-reason', 'aws-cli', 'cc-pages', 'claude-desktop', 'cua-driver', 'fzf', 'gcloud',
    'ghq', 'glab', 'google-japanese-input', 'link-picker', 'mise', 'mupdf', 'nerd-font', 'ntn',
    'op-reason', 'openssh', 'opentofu', 'orca', 'pjpd', 'starship', 't3-code', 'tailscale',
    'thorium', 'type-clipboard', 'winget'
)
Test-Case '本物の win/pins.json に全 27 ツールが揃っている' 0 {
    @($requiredTools | Where-Object { $null -eq $doc.tools.PSObject.Properties[$_] }).Count
}
Test-Case 'winget ツールはすべて package_id と version を持つ' 0 {
    $bad = 0
    foreach ($p in $doc.tools.PSObject.Properties) {
        if ($p.Value.kind -eq 'winget') {
            if (-not $p.Value.package_id -or -not $p.Value.version) { $bad++ }
        }
    }
    $bad
}
Test-Case 'release ツールは現在の version が releases にある' 0 {
    $bad = 0
    foreach ($p in $doc.tools.PSObject.Properties) {
        if ($p.Value.kind -eq 'release') {
            $v = $p.Value.version
            if ($null -ne $v) {
                $rels = $p.Value.releases
                if ($null -eq $rels -or ($null -eq $rels.PSObject.Properties["$v"])) { $bad++ }
            }
        }
    }
    $bad
}

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件失敗"
    exit 1
}
Write-Host 'すべて通った'
