<#
.SYNOPSIS
Windows 固定版・SHA-256 の正本 (win/pins.json) を読む共通ヘルパー。

.DESCRIPTION
各 Install-*.ps1 が dot-source して固定版・パッケージ ID・リリース SHA-256 を読む。
PowerShell 5.1 と PowerShell 7 の両方・Set-StrictMode -Version Latest で動く書き方にする
(ConvertFrom-Json -AsHashtable・??・?.・三項演算子・&&・|| は使わない)。

探索順 (Resolve-WinPinsFile):
  1. 明示指定 (-PinsFile)
  2. リポジトリ内: <ScriptRoot の親>\pins.json (win\<tool>\Install-*.ps1 実行時の win\pins.json)
  3. 同一ディレクトリ: <ScriptRoot>\pins.json (%USERPROFILE%\.config\powershell\ 配備時・テスト時)
  4. 配布先フォールバック: %USERPROFILE%\.config\powershell\pins.json

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。
#>

$script:WinPinsHelperDir = $PSScriptRoot

function Resolve-WinPinsFile {
    param(
        [string]$PinsFile = '',
        [string]$ScriptRoot = '',
        [string]$UserProfile = ''
    )
    if ($PinsFile) { return $PinsFile }

    $base = if ($ScriptRoot) { $ScriptRoot } else { $script:WinPinsHelperDir }
    $candidates = @()
    if ($base) {
        $parent = Split-Path -Parent $base
        if ($parent) {
            $candidates += (Join-Path $parent 'pins.json')
        }
        $candidates += (Join-Path $base 'pins.json')
    }

    $profileDir = if ($UserProfile) { $UserProfile } else { $env:USERPROFILE }
    if ($profileDir) {
        $candidates += (Join-Path (Join-Path (Join-Path $profileDir '.config') 'powershell') 'pins.json')
    }

    foreach ($path in $candidates) {
        if ($path -and (Test-Path -LiteralPath $path -PathType Leaf)) {
            return $path
        }
    }
    if ($candidates.Count -gt 0) { return $candidates[0] }
    'pins.json'
}

function ConvertFrom-WinPinsObject {
    param($Value)
    if ($null -eq $Value) { return $null }
    if ($Value -is [System.Management.Automation.PSCustomObject]) {
        $map = [ordered]@{}
        foreach ($prop in $Value.PSObject.Properties) {
            $map[$prop.Name] = ConvertFrom-WinPinsObject -Value $prop.Value
        }
        return $map
    }
    if (($Value -is [System.Collections.IEnumerable]) -and -not ($Value -is [string])) {
        $list = @()
        foreach ($item in $Value) {
            $list += ,(ConvertFrom-WinPinsObject -Value $item)
        }
        return ,$list
    }
    $Value
}

function ConvertFrom-WinPinsJson {
    param([string]$Text)
    if (-not $Text) { throw 'pins.json が空です' }
    $doc = $Text | ConvertFrom-Json -ErrorAction Stop
    if ($null -eq $doc -or ($doc -isnot [System.Management.Automation.PSCustomObject])) {
        throw 'pins.json のルートが JSON オブジェクトではありません'
    }
    $sv = $doc.PSObject.Properties['schema_version']
    if ($null -eq $sv -or ([int]$sv.Value -ne 1)) {
        $got = if ($null -ne $sv) { "$($sv.Value)" } else { '(なし)' }
        throw "pins.json の schema_version が未対応です: $got (期待値: 1)"
    }
    $tools = $doc.PSObject.Properties['tools']
    if ($null -eq $tools -or ($tools.Value -isnot [System.Management.Automation.PSCustomObject])) {
        throw 'pins.json に tools オブジェクトがありません'
    }
    $doc
}

function Get-WinPinsDocument {
    param(
        [string]$PinsFile = '',
        [string]$ScriptRoot = '',
        [string]$UserProfile = ''
    )
    $resolved = Resolve-WinPinsFile -PinsFile $PinsFile -ScriptRoot $ScriptRoot -UserProfile $UserProfile
    if (-not (Test-Path -LiteralPath $resolved -PathType Leaf)) {
        throw "固定版の正本ファイル (pins.json) が見つからない: $resolved (dotfiles apply --steps files で配り直す)"
    }
    $full = Convert-Path -LiteralPath $resolved
    $text = [IO.File]::ReadAllText($full, [Text.Encoding]::UTF8)
    ConvertFrom-WinPinsJson -Text $text
}

function Get-WinPin {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [string]$PinsFile = '',
        [string]$ScriptRoot = '',
        [string]$UserProfile = ''
    )
    $doc = Get-WinPinsDocument -PinsFile $PinsFile -ScriptRoot $ScriptRoot -UserProfile $UserProfile
    $prop = $doc.tools.PSObject.Properties[$Name]
    if ($null -eq $prop -or ($prop.Value -isnot [System.Management.Automation.PSCustomObject])) {
        throw "pins.json にツール '$Name' の定義がありません"
    }
    $prop.Value
}

function Get-WinPinVersion {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [string]$PinsFile = '',
        [string]$ScriptRoot = '',
        [string]$UserProfile = ''
    )
    $tool = Get-WinPin -Name $Name -PinsFile $PinsFile -ScriptRoot $ScriptRoot -UserProfile $UserProfile
    $prop = $tool.PSObject.Properties['version']
    if ($null -eq $prop -or [string]::IsNullOrWhiteSpace("$($prop.Value)")) {
        throw "pins.json の tools.$Name.version がありません"
    }
    [string]$prop.Value
}

function Get-WinPinPackageId {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [string]$PinsFile = '',
        [string]$ScriptRoot = '',
        [string]$UserProfile = ''
    )
    $tool = Get-WinPin -Name $Name -PinsFile $PinsFile -ScriptRoot $ScriptRoot -UserProfile $UserProfile
    $prop = $tool.PSObject.Properties['package_id']
    if ($null -eq $prop -or [string]::IsNullOrWhiteSpace("$($prop.Value)")) {
        throw "pins.json の tools.$Name.package_id がありません"
    }
    [string]$prop.Value
}

function Get-WinPinReleases {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [string]$PinsFile = '',
        [string]$ScriptRoot = '',
        [string]$UserProfile = ''
    )
    $tool = Get-WinPin -Name $Name -PinsFile $PinsFile -ScriptRoot $ScriptRoot -UserProfile $UserProfile
    $prop = $tool.PSObject.Properties['releases']
    if ($null -eq $prop -or ($prop.Value -isnot [System.Management.Automation.PSCustomObject])) {
        throw "pins.json の tools.$Name.releases がありません"
    }
    ConvertFrom-WinPinsObject -Value $prop.Value
}

function Get-WinPinReleaseStringMap {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [Parameter(Mandatory = $true)]
        [string]$Field,
        [string]$PinsFile = '',
        [string]$ScriptRoot = '',
        [string]$UserProfile = ''
    )
    $releases = Get-WinPinReleases -Name $Name -PinsFile $PinsFile -ScriptRoot $ScriptRoot -UserProfile $UserProfile
    $out = [ordered]@{}
    foreach ($ver in $releases.Keys) {
        $entry = $releases[$ver]
        if (($entry -is [System.Collections.IDictionary]) -and $entry.Contains($Field) -and $entry[$Field]) {
            $out[$ver] = [string]$entry[$Field]
        }
    }
    $out
}
