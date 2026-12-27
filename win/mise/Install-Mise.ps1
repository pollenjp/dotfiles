<#
.SYNOPSIS
Windows の mise (言語のランタイムと道具の版を mise.toml で決めて入れる CLI。winget の jdx.mise) を、決めた版に揃える。

.DESCRIPTION
%USERPROFILE%\.config\powershell\ へ配った写しも、clone の中のこのファイルも同じに動く (win/README.md の「mise」)。

中身は winget の portable の道具の共通の枠 (win/winget/WingetPortable.ps1。win/README.md の「winget の portable の道具」) で、ここは mise の表だけを
持つ。常駐も UAC も無いので、版のずれも揃える。

mise は zip の中の portable のパッケージで、管理者無しで %LOCALAPPDATA%\Microsoft\WinGet\Packages の下に入る (mise.exe と、shims の型の
mise-shim.exe は zip の中の mise\bin の下。arm64 も同じ形)。manifest は依存に VCRedist (Microsoft.VCRedist.2015+.x64。machine スコープで、
入っていなければ UAC の確認が出る) を書くが、mise.exe・mise-shim.exe は VC++ のランタイム (vcruntime140.dll) を読まない (Windows に入っている
UCRT だけを読む) ので、--skip-dependencies で入れない。依存を入れないので、--installer-type portable で portable を名指ししてよい。

mise の版は winget を通さずに上げない (mise self-update は使わない。上げても、揃える手順が固定した版に戻す)。mise は shims
(%LOCALAPPDATA%\mise\shims の <道具>.exe。mise-shim.exe の写し) を、版が変わった後の最初の mise install・mise reshim で作り直す。前の版の
shims も PATH の mise を呼ぶので、作り直す前も動く。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。

.PARAMETER Version
固定する版。省略時は win/pins.json (配布先は %USERPROFILE%\.config\powershell\pins.json) の tools.mise.version を読む。

.PARAMETER Check
今の状態と固定した版との差を出すだけで、何も変えない。揃っていれば終了コード 0、差があれば 1、入っていなければ 3
(昇格した PowerShell で winget を打てないときは、入っていなくても 1)。

.PARAMETER IfMissing
入っていなければ固定した版を入れて pin を足す。入っていれば -Check と同じで、入れ替えはしない。
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [switch]$Check,
    [switch]$IfMissing
)

$script:MiseScriptRoot = $PSScriptRoot

$winPinsHelper = @(
    (Join-Path (Join-Path (Split-Path -Parent $PSScriptRoot) 'pins') 'WinPins.ps1'),
    (Join-Path $PSScriptRoot 'WinPins.ps1')
) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
if (-not $winPinsHelper) {
    $missing = "固定版の読み込みヘルパー (WinPins.ps1) が $PSScriptRoot に無い。dotfiles apply で配り直す"
    if ($MyInvocation.InvocationName -eq '.') { throw $missing }
    Write-Host $missing -ForegroundColor Red
    exit 2
}
. $winPinsHelper

# 共通の枠。配った写し (%USERPROFILE%\.config\powershell) なら隣に、clone なら win\winget\ にある
$frame = @((Join-Path $PSScriptRoot 'WingetPortable.ps1'), (Join-Path (Join-Path (Split-Path -Parent $PSScriptRoot) 'winget') 'WingetPortable.ps1')) |
    Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
if (-not $frame) {
    $missing = "winget の portable の道具の共通の枠 (WingetPortable.ps1) が $PSScriptRoot に無い。dotfiles apply で配り直す"
    if ($MyInvocation.InvocationName -eq '.') { throw $missing }
    Write-Host $missing -ForegroundColor Red
    exit 2
}
. $frame

function Get-MiseDefaultVersion {
    Get-WinPinVersion -Name 'mise' -ScriptRoot $script:MiseScriptRoot
}

$packageId = Get-WinPinPackageId -Name 'mise' -ScriptRoot $script:MiseScriptRoot

# mise の表 (key は WingetPortable.ps1 の頭の「道具の表」)
function Get-MiseTool {
    @{
        Name             = 'mise'
        Command          = 'Install-Mise'
        PackageId        = $packageId
        CommandName      = 'mise'
        Readme           = 'mise'
        # mise.exe --version の出力 ("<版> windows-x64 (<日付>)")
        VersionPattern   = '^\s*v?(?<v>\d+(\.\d+)+)(\s|$)'
        # manifest の RelativeFilePath。無ければ置き場所の下を探す (zip の中の形が変わっても読めるように)
        ExePath          = 'mise\bin\mise.exe'
        ExeSearch        = $true
        # manifest の依存 (VCRedist) は入れない (頭の説明)
        InstallArguments = @('--skip-dependencies')
        BusyFix          = '動いている mise (mise install・mise exec と、shims から起こした道具の下で動く mise) を終わらせる'
    }
}

# dot-source されたとき (試験) は関数だけを読み、本体は走らせない
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    if (-not $Version) { $Version = Get-MiseDefaultVersion }
    exit (Start-WingetPortable -Tool (Get-MiseTool) -Version $Version -Check:$Check -IfMissing:$IfMissing)
}
