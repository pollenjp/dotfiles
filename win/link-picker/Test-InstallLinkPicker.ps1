#Requires -Version 7
# win/link-picker/Install-LinkPicker.ps1 を、GitHub の Windows の runner で本当に流す試験 (workflow の link-picker-msi)。固定した版の MSI と zip を
# Release から落とし、runner のユーザーに本当に入れて、次を確かめてから外す:
#   1. 入っていなければ -Check は 3。入れると、固定した build の MSI・exe・部品の印・ブラウザの登録・スタートメニューが揃い、既定のブラウザ
#      でない (runner の PC) ので 1 と締めの行
#   2. 揃っていれば、もう一度流しても msiexec を打たない
#   3. 同じ版で中身の同じ別の build (ProductCode だけ替えた MSI) は入れ直さない
#   4. 同じ版の別の build (ProductCode を替えた MSI を入れ、exe を変えた形。PR の CI の MSI を入れた PC) は、/x せずに /i 1 回で固定した build に上げる
#   5. 部品を足す・戻す (同じ build なので /x してから /i)
#   6. 新しい版 (ProductVersion を上げた MSI) から下げる (/x してから /i)
#   7. 開いている link-picker の窓 (設定の窓) があれば、入れ替えずに止まる
#   8. zip (link-picker.exe install) に切り替える (MSI を外してから install)・もう一度流しても何もしない・MSI に戻す (よけてから入れる)
#   9. 入れ方の流れでは、設定と控え (%APPDATA%\link-picker) と、http・https の既定 (UserChoice) は変わらない
#
# Install-LinkPicker.ps1 は、runner と同じ形 (-Command で、出力を UTF-8 にし、$LASTEXITCODE を返す) で、-Shell の PowerShell (pwsh か、
# pwsh の無い PC で runner が使う Windows PowerShell 5.1) で流す。この script は PowerShell 7 で流す。本物のユーザーの登録・スタートメニュー・
# デスクトップ・PATH を変えるので、CI (GitHub の runner) だけで流し、link-picker の跡がある PC では始めない。Linux の pwsh で流す試験
# (win/*/*.Tests.ps1) と分けるため、名前を *.Tests.ps1 にしない。
#
#   pwsh -File win/link-picker/Test-InstallLinkPicker.ps1 -Shell pwsh
param(
    [ValidateSet('pwsh', 'powershell')]
    [string]$Shell = 'pwsh'
)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) {
    throw 'Test-InstallLinkPicker.ps1 は CI (GitHub の runner) でだけ流す: このユーザーに link-picker を入れ、登録・スタートメニュー・PATH を変える'
}

$Script = Join-Path $PSScriptRoot 'Install-LinkPicker.ps1'
# 表と URL は Install-LinkPicker.ps1 から読む (dot-source すると関数だけを読み、本体は走らない)。固定した版は -Version の既定値 (param の AST)。
# dot-source は ps1 の param もこの scope の変数にする ([switch]$Check・[ValidateSet] の $Method など。型が付くので、同じ名前 (大文字小文字は
# 問わない) に別の値を入れると止まる)。この script では、その名前の変数を使わない
. $Script
$Version = ([Management.Automation.Language.Parser]::ParseFile($Script, [ref]$null, [ref]$null).ParamBlock.Parameters |
        Where-Object { $_.Name.VariablePath.UserPath -eq 'Version' }).DefaultValue.Value
$Rel = (Get-LinkPickerReleases)[$Version]
$UpgradeCode = Get-LinkPickerUpgradeCode

$Dir = Join-Path $env:LOCALAPPDATA 'Programs\link-picker'
$Exe = Join-Path $Dir 'link-picker.exe'
$StateDir = Join-Path $env:APPDATA 'link-picker'
$StartLnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Link Picker.lnk'
$DesktopLnk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Link Picker.lnk'
$Marker = 'HKCU:\Software\pollenjp\link-picker'
$ClientKey = 'HKCU:\Software\Clients\StartMenuInternet\LinkPicker'
$ClassKey = 'HKCU:\Software\Classes\LinkPickerURL'
$AppsKey = 'HKCU:\Software\RegisteredApplications'
$NotDefault = '⚠️ Link Picker が既定のブラウザでない'

$script:Pass = 0
$script:Fail = 0
function Check([string]$Name, [bool]$Condition, [string]$Detail = '') {
    if ($Condition) {
        $script:Pass++
        Write-Host "  ok   $Name"
    } else {
        $script:Fail++
        Write-Host "  FAIL $Name"
        if ($Detail) { Write-Host ('       ' + ($Detail -replace "`n", "`n       ")) }
    }
}

# msi.dll: 入っている product と、MSI の file の Property の表・PackageCode を書き換える (同じ版の別の build と、新しい版の MSI を作る)
if (-not ('LinkPickerRunnerTest' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class LinkPickerRunnerTest {
  [DllImport("msi.dll", CharSet = CharSet.Unicode)]
  static extern uint MsiEnumRelatedProductsW(string upgradeCode, uint reserved, uint index, StringBuilder productCode);
  [DllImport("msi.dll", CharSet = CharSet.Unicode)]
  static extern uint MsiGetProductInfoW(string product, string property, StringBuilder value, ref uint length);
  [DllImport("msi.dll", CharSet = CharSet.Unicode)]
  static extern uint MsiOpenDatabaseW(string path, IntPtr persist, out IntPtr db);
  [DllImport("msi.dll", CharSet = CharSet.Unicode)]
  static extern uint MsiDatabaseOpenViewW(IntPtr db, string query, out IntPtr view);
  [DllImport("msi.dll")]
  static extern uint MsiViewExecute(IntPtr view, IntPtr record);
  [DllImport("msi.dll")]
  static extern uint MsiViewFetch(IntPtr view, out IntPtr record);
  [DllImport("msi.dll", CharSet = CharSet.Unicode)]
  static extern uint MsiRecordGetStringW(IntPtr record, uint field, StringBuilder value, ref uint length);
  [DllImport("msi.dll")]
  static extern IntPtr MsiCreateRecord(uint count);
  [DllImport("msi.dll", CharSet = CharSet.Unicode)]
  static extern uint MsiRecordSetStringW(IntPtr record, uint field, string value);
  [DllImport("msi.dll")]
  static extern uint MsiDatabaseCommit(IntPtr db);
  [DllImport("msi.dll", CharSet = CharSet.Unicode)]
  static extern uint MsiGetSummaryInformationW(IntPtr db, string path, uint updateCount, out IntPtr summary);
  [DllImport("msi.dll", CharSet = CharSet.Unicode)]
  static extern uint MsiSummaryInfoSetPropertyW(IntPtr summary, uint property, uint dataType, int intValue, IntPtr fileTime, string value);
  [DllImport("msi.dll")]
  static extern uint MsiSummaryInfoPersist(IntPtr summary);
  [DllImport("msi.dll")]
  static extern uint MsiCloseHandle(IntPtr handle);

  // この UpgradeCode で入っている product の ProductCode ({GUID})
  public static string[] RelatedProducts(string upgradeCode) {
    var list = new List<string>();
    for (uint i = 0; ; i++) {
      var code = new StringBuilder(39);
      uint r = MsiEnumRelatedProductsW(upgradeCode, 0, i, code);
      if (r == 259) break; // ERROR_NO_MORE_ITEMS
      if (r != 0) throw new InvalidOperationException("MsiEnumRelatedProductsW: " + r);
      list.Add(code.ToString());
    }
    return list.ToArray();
  }

  // 入っている product の値 (VersionString など。無ければ null)
  public static string ProductInfo(string productCode, string property) {
    uint length = 0;
    uint r = MsiGetProductInfoW(productCode, property, null, ref length);
    if (r == 1605 || r == 1608) return null;
    if (r != 0 && r != 234) throw new InvalidOperationException("MsiGetProductInfoW: " + r);
    var value = new StringBuilder((int)length + 1);
    length = (uint)value.Capacity;
    r = MsiGetProductInfoW(productCode, property, value, ref length);
    if (r != 0) throw new InvalidOperationException("MsiGetProductInfoW: " + r);
    return value.ToString();
  }

  static void Check(uint r, string what) { if (r != 0) throw new InvalidOperationException(what + ": " + r); }

  // MSI の file の Property の表の値 (無ければ null)
  public static string GetProperty(string msiPath, string property) {
    IntPtr db = IntPtr.Zero, view = IntPtr.Zero, record = IntPtr.Zero;
    try {
      Check(MsiOpenDatabaseW(msiPath, IntPtr.Zero, out db), "MsiOpenDatabaseW"); // MSIDBOPEN_READONLY
      Check(MsiDatabaseOpenViewW(db, "SELECT `Value` FROM `Property` WHERE `Property` = '" + property.Replace("'", "''") + "'", out view), "MsiDatabaseOpenViewW");
      Check(MsiViewExecute(view, IntPtr.Zero), "MsiViewExecute");
      uint r = MsiViewFetch(view, out record);
      if (r == 259) return null; // ERROR_NO_MORE_ITEMS
      Check(r, "MsiViewFetch");
      uint length = 0;
      r = MsiRecordGetStringW(record, 1, new StringBuilder(1), ref length);
      if (r != 0 && r != 234) Check(r, "MsiRecordGetStringW"); // 234: ERROR_MORE_DATA
      var value = new StringBuilder((int)length + 1);
      length = (uint)value.Capacity;
      Check(MsiRecordGetStringW(record, 1, value, ref length), "MsiRecordGetStringW");
      return value.ToString();
    } finally {
      if (record != IntPtr.Zero) MsiCloseHandle(record);
      if (view != IntPtr.Zero) MsiCloseHandle(view);
      if (db != IntPtr.Zero) MsiCloseHandle(db);
    }
  }

  // MSI の file の Property の表の値を替え、PackageCode (summary の PID_REVNUMBER) も替える (同じ PackageCode の別の中身を Windows Installer が
  // 同じ package と取り違えないように)。productVersion が空なら版は替えない (PowerShell は .NET の string の引数に $null を "" で渡す)
  public static void Rewrite(string msiPath, string productCode, string productVersion, string packageCode) {
    IntPtr db = IntPtr.Zero;
    Check(MsiOpenDatabaseW(msiPath, new IntPtr(1), out db), "MsiOpenDatabaseW"); // MSIDBOPEN_TRANSACT
    try {
      SetProperty(db, "ProductCode", productCode);
      if (!string.IsNullOrEmpty(productVersion)) SetProperty(db, "ProductVersion", productVersion);
      IntPtr summary = IntPtr.Zero;
      Check(MsiGetSummaryInformationW(db, null, 1, out summary), "MsiGetSummaryInformationW");
      try {
        Check(MsiSummaryInfoSetPropertyW(summary, 9, 30, 0, IntPtr.Zero, packageCode), "MsiSummaryInfoSetPropertyW"); // PID_REVNUMBER, VT_LPSTR
        Check(MsiSummaryInfoPersist(summary), "MsiSummaryInfoPersist");
      } finally { MsiCloseHandle(summary); }
      Check(MsiDatabaseCommit(db), "MsiDatabaseCommit");
    } finally { MsiCloseHandle(db); }
  }

  static void SetProperty(IntPtr db, string name, string value) {
    IntPtr view = IntPtr.Zero;
    IntPtr record = MsiCreateRecord(2);
    try {
      Check(MsiDatabaseOpenViewW(db, "UPDATE `Property` SET `Value` = ? WHERE `Property` = ?", out view), "MsiDatabaseOpenViewW");
      Check(MsiRecordSetStringW(record, 1, value), "MsiRecordSetStringW");
      Check(MsiRecordSetStringW(record, 2, name), "MsiRecordSetStringW");
      Check(MsiViewExecute(view, record), "MsiViewExecute");
    } finally {
      if (view != IntPtr.Zero) MsiCloseHandle(view);
      MsiCloseHandle(record);
    }
  }
}
'@
}

function Get-Products { , [LinkPickerRunnerTest]::RelatedProducts($UpgradeCode) }
function Get-ProductVersion([string]$Code) { [LinkPickerRunnerTest]::ProductInfo($Code, 'VersionString') }
function Get-MarkerNames {
    $key = Get-Item -LiteralPath $Marker -ErrorAction SilentlyContinue
    if (-not $key) { return '' }
    (@($key.GetValueNames()) | Sort-Object) -join ','
}
function Get-ExeHash {
    if (-not (Test-Path -LiteralPath $Exe)) { return '(none)' }
    (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Get-UserPathRaw { [Environment]::GetEnvironmentVariable('Path', 'User') }
function Get-PathCount([string]$Folder) {
    $want = $Folder.Trim().TrimEnd('\').ToLowerInvariant()
    @("$(Get-UserPathRaw)" -split ';' | Where-Object { $_.Trim().TrimEnd('\').ToLowerInvariant() -eq $want }).Count
}
# http・https の既定の選択 (UserChoice と、新しい Windows の UserChoiceLatest) の値の写し。入れ方の流れは、これを書かない (既定のブラウザを替えない)
function Get-UserChoice {
    $parts = foreach ($proto in 'http', 'https') {
        foreach ($name in 'UserChoice', 'UserChoiceLatest') {
            $key = Get-Item -LiteralPath "HKCU:\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\$proto\$name" -ErrorAction SilentlyContinue
            $values = if ($key) { (@($key.GetValueNames() | Sort-Object | ForEach-Object { "$($_)=$($key.GetValue($_))" })) -join ';' } else { '(none)' }
            "$proto/$name[$values]"
        }
    }
    $parts -join ' '
}
function Test-Registered {
    (Test-Path -LiteralPath $ClientKey) -and (Test-Path -LiteralPath $ClassKey) -and
    ($null -ne (Get-Item -LiteralPath $AppsKey -ErrorAction SilentlyContinue).GetValue('LinkPicker', $null))
}

# dotfiles-ref.LINT.IfChange(runner-command)
# Install-LinkPicker.ps1 を runner の手順と同じ形で流す (-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command。出力を UTF-8 にし、
# $LASTEXITCODE を 2 にしておいて、ps1 の終了コードを返す)
function Invoke-Target {
    param([string[]]$Arguments = @())
    $shellExe = if ($Shell -eq 'pwsh') { (Get-Command pwsh).Source } else { Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe' }
    $argText = -join @($Arguments | ForEach-Object { " $_" })
    $command = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; `$global:LASTEXITCODE = 2; & '$($Script.Replace("'", "''"))'$argText; exit `$LASTEXITCODE"
    $saved = [Console]::OutputEncoding
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    try {
        $lines = @(& $shellExe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command $command 2>&1 | ForEach-Object { "$_" })
        $code = $LASTEXITCODE
    } finally {
        [Console]::OutputEncoding = $saved
    }
    foreach ($l in $lines) { Write-Host "    | $l" }
    [pscustomobject]@{ Code = $code; Text = ($lines -join "`n") }
}
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/ps1.rs:runner-command)

# 試験が自分で打つ msiexec (作った MSI を入れる)。/l*v のログを取り、0 でも 3010 でもなければ末尾を出す
function Invoke-MsiExec([string]$Arguments, [string]$Name) {
    $log = Join-Path $LogDir "$Name.log"
    $code = (Start-Process -FilePath 'msiexec.exe' -ArgumentList "$Arguments /norestart /l*v `"$log`"" -Wait -PassThru -NoNewWindow).ExitCode
    if (($code -ne 0) -and ($code -ne 3010) -and (Test-Path -LiteralPath $log)) {
        Write-Host "  msiexec $Arguments が $code で終わった。$log の末尾:"
        Get-Content -LiteralPath $log -Tail 30 | ForEach-Object { Write-Host "    $_" }
    }
    $code
}

# 始める前に: link-picker の跡が無いこと (この試験は、それを入れて外す)
$traces = @($Dir, $StateDir, $StartLnk, $DesktopLnk, $Marker, $ClientKey, $ClassKey | Where-Object { Test-Path -LiteralPath $_ })
if ((Get-Products).Count) { $traces += 'an installed Link Picker' }
if ($traces.Count) { throw "link-picker の跡があるので始めない: $($traces -join ', ')" }

# %TEMP% は runner で 8.3 の短い名前なので、長い名前の %LOCALAPPDATA%\Temp の下に作る
$work = Join-Path $env:LOCALAPPDATA ('Temp\lp-runner-test-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
$LogDir = Join-Path $work 'logs'
New-Item -ItemType Directory -Force -Path $work, $LogDir | Out-Null
$origUserPath = Get-UserPathRaw
$choiceBefore = Get-UserChoice
Write-Host "http・https の既定 (始め): $choiceBefore"
$picker = $null
try {
    # 設定と控え (どの流れでも変わらないか)
    New-Item -ItemType Directory -Force -Path $StateDir | Out-Null
    Set-Content -LiteralPath (Join-Path $StateDir 'settings.json') -Value '{"v":1,"lang":"en"}' -Encoding utf8NoBOM
    Set-Content -LiteralPath (Join-Path $StateDir 'state.json') -Value '{"version":1,"last":null}' -Encoding utf8NoBOM
    $stateHash = { @(Get-ChildItem -LiteralPath $StateDir -File | Sort-Object Name | ForEach-Object { "$($_.Name)=$((Get-FileHash -LiteralPath $_.FullName).Hash)" }) -join ',' }
    $stateBefore = & $stateHash

    # 同じ版の別の build (ProductCode と PackageCode を替えた MSI) と、次の版 (ProductVersion も上げた MSI) を、固定した MSI から作る
    $msi = Join-Path $work 'link-picker-windows-x64.msi'
    Invoke-WebRequest -Uri (Get-LinkPickerDownloadUrl -Version $Version -Method 'msi') -OutFile $msi -UseBasicParsing
    $msiHash = (Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($msiHash -ne $Rel.Msi) { throw "Release の MSI が表の SHA-256 と違う: $msiHash" }
    $rebuild = Join-Path $work 'rebuild.msi'
    $next = Join-Path $work 'next.msi'
    Copy-Item -LiteralPath $msi -Destination $rebuild
    Copy-Item -LiteralPath $msi -Destination $next
    $rebuildCode = '{' + [guid]::NewGuid().ToString().ToUpperInvariant() + '}'
    $nextCode = '{' + [guid]::NewGuid().ToString().ToUpperInvariant() + '}'
    $nextVersion = ([version]$Version | ForEach-Object { "$($_.Major).$($_.Minor).$($_.Build + 1)" })
    [LinkPickerRunnerTest]::Rewrite($rebuild, $rebuildCode, $null, '{' + [guid]::NewGuid().ToString().ToUpperInvariant() + '}')
    [LinkPickerRunnerTest]::Rewrite($next, $nextCode, $nextVersion, '{' + [guid]::NewGuid().ToString().ToUpperInvariant() + '}')
    # 作った MSI の値を読み直す (書き換えが崩れていれば、ここで止める)
    foreach ($made in @(@($rebuild, $rebuildCode, $Version), @($next, $nextCode, $nextVersion))) {
        $got = @('ProductCode', 'ProductVersion', 'UpgradeCode' | ForEach-Object { [LinkPickerRunnerTest]::GetProperty($made[0], $_) }) -join ' '
        if ($got -ne "$($made[1]) $($made[2]) $UpgradeCode") { throw "作った MSI の値が違う ($($made[0])): $got" }
    }

    Write-Host "## 1. 入っていなければ -Check は 3。入れると固定した build が揃い、既定のブラウザでないので 1 ($Shell)"
    $r = Invoke-Target @('-Check')
    Check '-Check は 3' ($r.Code -eq 3) "code=$($r.Code)"
    Check '-Check は何も入れない' ((Get-Products).Count -eq 0 -and -not (Test-Path -LiteralPath $Dir))
    $r = Invoke-Target
    Check '入れると 1 (既定のブラウザでない)' ($r.Code -eq 1) "code=$($r.Code)"
    Check '締めの行は既定のブラウザの 1 行だけ' (@($r.Text -split "`n" | Where-Object { $_.StartsWith('⚠️', [StringComparison]::Ordinal) }).Count -eq 1 -and $r.Text.Contains($NotDefault))
    $products = Get-Products
    Check '固定した build の product が 1 つ' ($products.Count -eq 1 -and $products[0] -eq $Rel.ProductCode -and (Get-ProductVersion $products[0]) -eq $Version) "products=$($products -join ', ')"
    Check 'exe は表の Exe' ((Get-ExeHash) -eq $Rel.Exe) "exe=$(Get-ExeHash)"
    Check '部品の印は InstallDir・Registration・StartMenuShortcut' ((Get-MarkerNames) -eq 'InstallDir,Registration,StartMenuShortcut') "markers=$(Get-MarkerNames)"
    Check 'ブラウザとして登録し、スタートメニューに置き、デスクトップと PATH には置かない' ((Test-Registered) -and (Test-Path -LiteralPath $StartLnk) -and -not (Test-Path -LiteralPath $DesktopLnk) -and (Get-PathCount $Dir) -eq 0)
    $registered = Invoke-LinkPickerExe -Exe $Exe -Arguments @('--settings', 'check', 'registered=on')
    Check '入った exe: --settings check registered=on' ($registered.Code -eq 0) "code=$($registered.Code) $($registered.Lines -join ' ')"

    Write-Host '## 2. 揃っていれば、もう一度流しても msiexec を打たない'
    $r = Invoke-Target
    Check '1 で、msiexec を打たない' ($r.Code -eq 1 -and -not $r.Text.Contains('msiexec') -and $r.Text.Contains('版と部品は揃っている')) "code=$($r.Code)"
    Check 'product はそのまま' ((Get-Products) -join ',' -eq $Rel.ProductCode)

    Write-Host '## 3. 同じ版で中身の同じ別の build は入れ直さない'
    $rc = Invoke-MsiExec "/i `"$rebuild`" /qn" 'rebuild'
    Check '別の build の MSI は同じ版を上げる (0)' ($rc -eq 0) "exit=$rc"
    Check 'product は別の build' ((Get-Products) -join ',' -eq $rebuildCode) "products=$((Get-Products) -join ', ')"
    $r = Invoke-Target
    Check '1 で、msiexec を打たない (ProductCode は問わない)' ($r.Code -eq 1 -and -not $r.Text.Contains('msiexec')) "code=$($r.Code)"
    Check 'product は別の build のまま' ((Get-Products) -join ',' -eq $rebuildCode)

    Write-Host '## 4. 同じ版の別の build (exe が違う) は、/x せずに /i 1 回で固定した build に上げる'
    $stream = [IO.File]::Open($Exe, [IO.FileMode]::Append)
    try { $stream.WriteByte(0) } finally { $stream.Dispose() }
    $r = Invoke-Target @('-Check')
    Check '-Check は 1 (同じ版の別の build を、固定した build に)' ($r.Code -eq 1 -and $r.Text.Contains('同じ版の別の build を、固定した build に')) "code=$($r.Code)"
    $r = Invoke-Target
    Check '入れ替えて 1 (既定のブラウザでない)' ($r.Code -eq 1 -and $r.Text.Contains('MSI を入れる: msiexec /i')) "code=$($r.Code)"
    Check '/x は打たない (MajorUpgrade)' (-not $r.Text.Contains('msiexec /x'))
    Check 'product は固定した build' ((Get-Products) -join ',' -eq $Rel.ProductCode) "products=$((Get-Products) -join ', ')"
    Check 'exe は表の Exe・登録とスタートメニューもある' ((Get-ExeHash) -eq $Rel.Exe -and (Test-Registered) -and (Test-Path -LiteralPath $StartLnk))

    Write-Host '## 5. 部品を足す・戻す (同じ build なので /x してから /i)'
    $r = Invoke-Target @('-DesktopShortcut', '-UserPath')
    Check '部品を足して 1' ($r.Code -eq 1 -and $r.Text.Contains('同じ build の MSI は入れ直せない') -and $r.Text.Contains('msiexec /x')) "code=$($r.Code)"
    Check '部品の印にデスクトップと PATH が足された' ((Get-MarkerNames) -eq 'DesktopShortcut,InstallDir,Registration,StartMenuShortcut,UserPath') "markers=$(Get-MarkerNames)"
    Check 'デスクトップのショートカットと PATH の項目がある' ((Test-Path -LiteralPath $DesktopLnk) -and (Get-PathCount $Dir) -eq 1) "PATH=$(Get-UserPathRaw)"
    $r = Invoke-Target
    Check '部品を戻して 1' ($r.Code -eq 1 -and $r.Text.Contains('msiexec /x')) "code=$($r.Code)"
    Check '部品の印・デスクトップ・PATH が戻った' ((Get-MarkerNames) -eq 'InstallDir,Registration,StartMenuShortcut' -and -not (Test-Path -LiteralPath $DesktopLnk) -and (Get-PathCount $Dir) -eq 0) "markers=$(Get-MarkerNames) PATH=$(Get-UserPathRaw)"

    Write-Host '## 6. 新しい版から下げる (/x してから /i)'
    $rc = Invoke-MsiExec "/i `"$next`" /qn" 'next'
    Check '次の版の MSI は上げる (0)' ($rc -eq 0) "exit=$rc"
    Check 'product は次の版' ((Get-Products) -join ',' -eq $nextCode -and (Get-ProductVersion $nextCode) -eq $nextVersion)
    $r = Invoke-Target
    Check '下げて 1' ($r.Code -eq 1 -and $r.Text.Contains("登録の版 ($nextVersion) から上げられないので、先に外す")) "code=$($r.Code)"
    Check 'product は固定した build' ((Get-Products) -join ',' -eq $Rel.ProductCode) "products=$((Get-Products) -join ', ')"

    Check 'MSI の流れで、設定と控え (%APPDATA%\link-picker) は変わらない' ((& $stateHash) -eq $stateBefore) (& $stateHash)
    Check 'MSI の流れで、http・https の既定 (UserChoice) は変わらない' ((Get-UserChoice) -eq $choiceBefore) (Get-UserChoice)

    Write-Host '## 7. 開いている link-picker の窓 (設定の窓) があれば、入れ替えずに止まる'
    $picker = Start-Process -FilePath $Exe -ArgumentList '--settings' -PassThru
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline) {
        $p = Get-Process -Id $picker.Id -ErrorAction SilentlyContinue
        if ((-not $p) -or ($p.MainWindowHandle -ne [IntPtr]::Zero)) { break }
        Start-Sleep -Milliseconds 300
    }
    Check '設定の窓が開いている' ($null -ne (Get-Process -Id $picker.Id -ErrorAction SilentlyContinue))
    $r = Invoke-Target @('-DesktopShortcut')
    Check '止まって 1' ($r.Code -eq 1 -and $r.Text.Contains('link-picker.exe が動いていて置き場所を入れ替えられない')) "code=$($r.Code)"
    Check '何も変えていない' ((Get-MarkerNames) -eq 'InstallDir,Registration,StartMenuShortcut' -and (Get-ExeHash) -eq $Rel.Exe -and -not $r.Text.Contains('msiexec'))
    Stop-Process -Id $picker.Id -Force -ErrorAction SilentlyContinue
    Wait-Process -Id $picker.Id -Timeout 30 -ErrorAction SilentlyContinue
    $picker = $null
    # 設定の窓は、この試験が開いたもの (控えを書いても、入れ方の流れのせいではない)
    $stateBefore = & $stateHash

    Write-Host '## 8. zip (link-picker.exe install) に切り替え、MSI に戻す'
    $r = Invoke-Target @('-Method', 'zip')
    Check 'zip に切り替えて 1 (既定のブラウザでない)' ($r.Code -eq 1 -and $r.Text.Contains('MSI から zip へ切り替えるため、MSI を外す') -and $r.Text.Contains('link-picker.exe install を打つ')) "code=$($r.Code)"
    Get-Process -Name 'SystemSettings' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Check 'MSI は無く、exe は表の Exe・印のキーは無い' ((Get-Products).Count -eq 0 -and (Get-ExeHash) -eq $Rel.Exe -and -not (Test-Path -LiteralPath $Marker)) "products=$((Get-Products) -join ', ')"
    Check 'install がブラウザとして登録し、スタートメニューに置いた' ((Test-Registered) -and (Test-Path -LiteralPath $StartLnk))
    $r = Invoke-Target @('-Method', 'zip')
    Check 'もう一度流しても何もしない (1。既定のブラウザでない)' ($r.Code -eq 1 -and -not $r.Text.Contains('install を打つ') -and -not $r.Text.Contains('msiexec')) "code=$($r.Code)"
    $r = Invoke-Target
    Check 'MSI に戻して 1' ($r.Code -eq 1 -and $r.Text.Contains('前の中身をよけた') -and $r.Text.Contains('MSI を入れる: msiexec /i')) "code=$($r.Code)"
    Check 'product は固定した build・印と登録がある' ((Get-Products) -join ',' -eq $Rel.ProductCode -and (Get-MarkerNames) -eq 'InstallDir,Registration,StartMenuShortcut' -and (Test-Registered))
    $r = Invoke-Target @('-Check')
    Check '-Check は 1 (既定のブラウザでないだけ)' ($r.Code -eq 1 -and $r.Text.Contains($NotDefault) -and -not $r.Text.Contains('揃っていない')) "code=$($r.Code)"

    Check 'zip の流れで、設定と控え (%APPDATA%\link-picker) は変わらない' ((& $stateHash) -eq $stateBefore) (& $stateHash)
    Check 'zip の流れで、http・https の既定 (UserChoice) は変わらない' ((Get-UserChoice) -eq $choiceBefore) (Get-UserChoice)
} catch {
    $script:Fail++
    Write-Host "  FAIL 例外で止まった: $($_.Exception.Message)"
    Write-Host $_.ScriptStackTrace
} finally {
    # 落ちたら、Install-LinkPicker.ps1 が落ちたときに残したログ (置き場所の隣の link-picker.msi-*.log) の末尾を出す
    if ($script:Fail -gt 0) {
        foreach ($l in @(Get-ChildItem -LiteralPath (Split-Path -Parent $Dir) -Filter 'link-picker.msi-*.log' -ErrorAction SilentlyContinue)) {
            Write-Host "## $($l.FullName) の末尾"
            Get-Content -LiteralPath $l.FullName -Tail 40 | ForEach-Object { Write-Host "    $_" }
        }
    }
    # 途中で落ちても、入れたものを外し、PATH と置いたものを戻す
    if ($picker) { Stop-Process -Id $picker.Id -Force -ErrorAction SilentlyContinue }
    Get-Process -Name 'link-picker', 'SystemSettings' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    foreach ($product in (Get-Products)) {
        Start-Process -FilePath 'msiexec.exe' -ArgumentList "/x $product /qn /norestart" -Wait -NoNewWindow
    }
    Remove-Item -LiteralPath $ClientKey, $ClassKey, $Marker -Recurse -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty -LiteralPath $AppsKey -Name 'LinkPicker' -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $StartLnk, $DesktopLnk -Force -ErrorAction SilentlyContinue
    [Environment]::SetEnvironmentVariable('Path', $origUserPath, 'User')
    Remove-Item -LiteralPath $Dir, $StateDir, $work -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ''
Write-Host "pass=$($script:Pass) fail=$($script:Fail)"
if ($script:Fail -gt 0) { exit 1 }
exit 0
