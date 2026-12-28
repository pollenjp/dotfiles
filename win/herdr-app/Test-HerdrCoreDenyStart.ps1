<#
.SYNOPSIS
hc (herdr-core) が、状態のフォルダに書けない会話からは core を起こせず、動いている core にはつなげる作りのままかを確かめる。

.DESCRIPTION
runner の手順 hc-core-deny-ssh-start (win/runner/src/steps/hc_core_deny_ssh_start.rs) は、hc の状態のフォルダに、SSH の会話からの書き込みを断る
権限を付けて、SSH からの core の起動だけを断る。hc がこのフォルダに書かずに core を起こすようになると、黙って効かなくなるので、固定した版を変える PR の
CI (.github/workflows/herdr-app-installers.yml) が流す。手元の Windows でも流せる。

SSH の会話の代わりに、今のユーザーからの書き込みを断つ (見たいのは、書けないときの hc の動きで、断る相手にはよらない)。hc は専用の HC_SESSION と一時フォルダの
状態・設定で動かし、今の core・状態・設定には触らない。

終了コード: 0 = 作りのまま、1 = 変わった、2 = 確かめられなかった。

.PARAMETER Exe
確かめる herdr-core.exe。書かなければ、固定した版 (nix/pkgs/herdr-core/releases.json) を一時フォルダに落とす (sha256・署名・版も確かめる)。
#>
param([string]$Exe = '')

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# 落とす・外のコマンドを打つ関数を借りる (dot-source では本体は走らない)
$target = $Exe
. (Join-Path $PSScriptRoot 'Install-HerdrApp.ps1')

# dotfiles-ref.LINT.IfChange(hc-deny-rights)
$rights = ':(OI)(CI)(WD,AD)'
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/hc_core_deny_ssh_start.rs:hc-deny-rights)

$system = [Environment]::SystemDirectory
$root = Join-Path ([IO.Path]::GetTempPath()) "herdr-core-deny-start-$PID"
$me = '*' + [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$script:Failures = 0

function Invoke-Hc {
    param([string[]]$Arguments)
    $ErrorActionPreference = 'Continue' # 5.1 では Stop のままだと、外のコマンドの stderr の 1 行目で止まる
    # 入力を閉じて流す (connect は、つながると入力が終わるまで待つ)
    $lines = @($null | & $target @Arguments 2>&1 | ForEach-Object { "$_" })
    [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $lines }
}
function Set-Deny {
    param([switch]$Remove)
    $change = if ($Remove) { @('/remove:d', $me) } else { @('/deny', "$me$rights") }
    $r = Invoke-HerdrAppNative -FilePath (Join-Path $system 'icacls.exe') -Arguments (@($state) + $change + '/Q')
    if ($r.ExitCode -ne 0) { throw "icacls が失敗した: $($r.Lines -join ' ')" }
}
function Assert-Fact {
    param([string]$Name, [bool]$Ok, $Result)
    if ($Ok) { Write-Host "ok   $Name"; return }
    $script:Failures++
    Write-Host "FAIL $Name"
    Write-Host "     終了コード $($Result.ExitCode): $($Result.Lines -join ' ')"
    if ($env:GITHUB_ACTIONS) { Write-Host "::error::hc の作りが変わった: $Name" }
}

$saved = @{}
try {
    if (-not $target) {
        $pins = ConvertFrom-HerdrAppReleases -Text ([IO.File]::ReadAllText((Join-Path $PSScriptRoot '../../nix/pkgs/herdr-core/releases.json')))
        Install-HerdrCorePackage -Pins $pins -CoreDir (Join-Path $root 'core') -Releases 'https://releases.herdr.dev' -Tar (Join-Path $system 'tar.exe')
        $target = Join-Path $root 'core\herdr-core.exe'
    }
    # hc の置き場を変える環境変数 (SSH_* は、つなぎに来た会話の中で流しても、書けないことだけで断られるかを見るために外す)
    foreach ($name in 'HC_SESSION', 'HC_SOCKET', 'XDG_STATE_HOME', 'XDG_CONFIG_HOME', 'SSH_CONNECTION', 'SSH_CLIENT', 'SSH_TTY') {
        $saved[$name] = [Environment]::GetEnvironmentVariable($name)
        [Environment]::SetEnvironmentVariable($name, $null)
    }
    $env:HC_SESSION = "deny-start-$PID"
    $env:XDG_STATE_HOME = Join-Path $root 'state'
    $env:XDG_CONFIG_HOME = Join-Path $root 'config'
    $state = Join-Path $env:XDG_STATE_HOME "herdr-core\$env:HC_SESSION"
    New-Item -ItemType Directory -Force $state | Out-Null
    Write-Host "$((Invoke-Hc '--version').Lines -join ' ') ($target)"

    Set-Deny
    # connect は、ほかの PC の hc が SSH の会話で打つもの
    foreach ($command in @('connect'), @('ls'), @('server', 'start')) {
        $r = Invoke-Hc $command
        Assert-Fact "状態のフォルダに書けない会話の hc $command は、落ちる" ($r.ExitCode -ne 0) $r
        $r = Invoke-Hc 'server', 'status'
        Assert-Fact "hc $command の後に、core が動いていない" ($r.ExitCode -ne 0) $r
    }

    Set-Deny -Remove
    $r = Invoke-Hc 'server', 'start', '--json'
    if ($r.ExitCode -ne 0) { throw "書ける会話から core を起こせない: $($r.Lines -join ' ')" }
    $core = ($r.Lines -join '' | ConvertFrom-Json).pid
    # 断つ相手が今のユーザーなので、core 自身も書けなくなる。ここでは、つながることだけを見る
    Set-Deny
    $r = Invoke-Hc 'server', 'status', '--json'
    Assert-Fact '動いている core には、書けない会話からもつながる' (($r.ExitCode -eq 0) -and (($r.Lines -join '' | ConvertFrom-Json).pid -eq $core)) $r
    Set-Deny -Remove
} catch {
    Write-Host "確かめられなかった: $($_.Exception.Message)" -ForegroundColor Red
    Write-Host $_.ScriptStackTrace
    exit 2
} finally {
    # 起こした core だけを止める (専用の HC_SESSION。無ければ何もしない)
    if ($env:HC_SESSION -eq "deny-start-$PID") { $null = Invoke-Hc 'server', 'stop' }
    foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
    # 止まった core の exe は、少しの間つかまれていることがある
    for ($i = 0; ($i -lt 20) -and (Test-Path -LiteralPath $root); $i++) {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $root) { Start-Sleep -Milliseconds 250 }
    }
}
if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) 件合わない。SSH からの起動を断つ手順 hc-core-deny-ssh-start が効かなくなる (win/README.md の「SSH からは hc の core を起こせないようにする」)"
    exit 1
}
Write-Host '作りのまま'
# 書かないと、後始末の hc server stop の終了コードが、GitHub の shell: pwsh の結果になる
exit 0
