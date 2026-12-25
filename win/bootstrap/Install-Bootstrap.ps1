<#
.SYNOPSIS
新しい Windows で最初に流す setup。Rust の runner を動かせるところまで (Git for Windows・PowerShell 7 と、dotfiles と公開の skill 置き場
agent-skills の clone。runner の exe は dotfiles 関数が GitHub の Release から落とす) を揃える。-Gh では GitHub CLI とそのログインを、-Rust では runner を手元で build する Visual Studio
Build Tools と rustup を足す。-Private では GitHub CLI とそのログイン・dotfiles-private・agent-skills-private の clone と、Build Tools・rustup を揃える。
-Upgrade は、入っている Git for Windows (と -Gh・-Private では GitHub CLI) が固定した版より古ければ、固定した版に上げる (Windows の runner の
dotfiles apply の手順 bootstrap が流す)。

.DESCRIPTION
dotfiles の win/bootstrap/Install-Bootstrap.ps1。新しい Windows では GitHub の raw の URL からファイルに落として流し、clone した後は
clone の中のものを流す (win/README.md の「bootstrap (新しい Windows で最初に流す)」。経緯は dotfiles-private の
docs/adr/058_win_runner_bootstrap_*・docs/adr/111_win_runner_without_gh_*・docs/adr/117_win_runner_exe_release_*)。manifest では配らない。

形は 4 つ (-Gh と -Rust は組み合わせられる):
  既定 (引数なし)  gh を入れず、ログインもしない (gh にログインできない PC・pollenjp の private な repo を取れない PC でも流せる)。public な
                   dotfiles と agent-skills (公開の skill 置き場。runner の手順 *-agent-skills が配る) だけを匿名の HTTPS で clone し (origin は
                   https://github.com/pollenjp/<名前>.git)、雛形
                   win/templates/host.minimum.toml を %USERPROFILE%\.config\dotfiles\host.toml に写す (あれば上書きしない。dotfiles-private の
                   clone がある PC でも写さない: ホストの値はそこから引く)。Visual Studio Build Tools と rustup は入れない・確かめない (runner は
                   dotfiles 関数が GitHub の Release から落とした exe で動く)
  -Gh              既定の形に、GitHub CLI (gh) の導入と github.com へのログインを足す (社用の GitHub アカウントだけを使う PC など)。private な
                   repo の clone や Build Tools・rustup は入れず、既定どおり雛形 win/templates/host.minimum.toml を写す。ホストの値の道具の
                   switch windowsGh を on にした PC で流す
  -Rust            既定の形に、Visual Studio Build Tools と rustup を足す (runner を手元で build する・agent-selector を作るとき。-Gh と
                   組み合わせると gh の導入・ログインも行う)
  -Private         -Gh と -Rust を含む。gh を入れて github.com にログインし、dotfiles・dotfiles-private・agent-skills-private (旧 claude-skills) を
                   gh の資格情報で clone する (origin は WSL と同じ ssh の URL。public な agent-skills は既定の形と同じく匿名の HTTPS で)。ホストの値は dotfiles-private の win/hosts/ から引くので、雛形は
                   写さない。Build Tools と rustup も入れる (agent-skills-private の道具を cargo で作るため)。ホストの値の道具の switch
                   pjpPrivateRepos (と windowsGh) を on にした PC で流す

すること (この順):
  0. 最初に Smart App Control (SAC) を確かめ、オフでなければ (オン・評価モード) 警告を出して続ける (止めない)。オンだと runner の exe
     (配った exe も cargo の産物も) は止められて動かないので、runner を流す前にオフにする (オフにするのはユーザー)
  1. 前提を見る: winget があるか・管理者の PowerShell でないか・CPU (x64 だけ)・普段のアカウントが管理者か (トークンに BUILTIN\Administrators が
     あるか。UAC で権限を落としていても管理者。PowerShell 7 の入れ方を決める)
  2. Git for Windows → (-Gh・-Private なら GitHub CLI →) PowerShell 7 → (-Rust・-Private なら Visual Studio Build Tools 2022 → rustup) を、下の
     param の固定した版で winget から入れ、pin を足す (winget upgrade --all から外す)。PowerShell 7 は入れ方を問わず
     (MSI・MSIX (Microsoft Store・winget)・PATH のほかの pwsh)、7.6.0 より古くなければ入っているとみなし、版も pin も揃えない。入っていなければ
     7.6 (LTS) の版を winget で入れ、7.6 の線に留める pin (7.6.*) を足す。普段のアカウントが管理者の PC は MSIX (ユーザー単位で入り、UAC は
     出ない)、管理者でない PC は MSI (マシン単位。UAC で管理者の資格情報を入れる。Microsoft Update の更新には入れない)。管理者でない PC は UAC で
     別の管理者のアカウントに昇格し、その側では使う人ごとに登録される MSIX の pwsh を起こせないので、MSIX の pwsh しか無ければ MSI も入れる
     (--force で直に入れる。入っている MSIX があると、winget の install は upgrade に替わって止まる)。Build Tools には C++ のワークロード・MSVC (x64)・
     Windows SDK を入れ、入っている Build Tools に足りないものは Visual Studio Installer で足す。rustup は MSVC の host
     (x86_64-pc-windows-msvc) にし、toolchain は入れず、自己更新を止める (rustup-init が MSVC の有無を見るので、Build Tools を rustup より
     先に入れる)。GNU の host にしないのは、windows-sys 0.61 (windows-link の raw-dylib) の build に MinGW の dlltool と as が要り、GNU の
     toolchain に同梱のものだけでは作れないため
  3. (-Gh・-Private だけ) gh が github.com にログインしていなければ gh auth login を流す (一回限りのコードはクリップボードに入る。ブラウザーで
     認める)。ログインの途中で Ctrl+C を押すと gh は止まるが、この script は止まらずに締めの表まで出し、終了コード 1 で終える
  4. clone する。-Private 以外は dotfiles と agent-skills を資格情報なしの HTTPS で、-Private は dotfiles・dotfiles-private・agent-skills-private を
     gh の資格情報で HTTPS を通す組 (dotfiles の nix/pkgs/git-gh と同じ) を -c で渡して (origin は ssh の URL のまま。public な agent-skills は
     資格情報なしの HTTPS で)、%USERPROFILE%\ghq\github.com\pollenjp\ に clone する。core.autocrlf=false で、WSL が配ったものとバイト列をそろえる。~/.gitconfig は書かない
  5. (-Private 以外) 雛形を手元のホストの値に写す (上の「形は 4 つ」)
  6. 揃え終えたら (終了コード 0)、次に打つコマンド (clone の dotfiles.ps1 を読み込んで dotfiles apply) を出す。-Private 以外は、初めての
     dotfiles apply が runner の exe を GitHub の Release から落とすことも添える。-Check では出さない (runner の手順 bootstrap が毎回 -Check を
     流すので)

引数なし (と -Gh・-Rust・-Private) では、入っている道具の版が固定した版と違っても揃えない。Git for Windows と GitHub CLI が固定した版より古ければ、
-Upgrade で上げるもの (Windows の runner の dotfiles apply の手順 bootstrap が流す) として ⚠ と ※ を出す。新しい版 (下げない) と、Build Tools・rustup の
版のずれは、⚠ と ※ の手順を出すだけ。PowerShell 7 は版を固定した版と比べず、7.6.0 より古いときだけ ⚠ を出す (管理者でない PC で MSIX の pwsh しか
無いときは、入っていないものとして MSI を足す)。※ の上げ方の winget upgrade には --include-pinned を付ける (付けないと、bootstrap が足した pin に
止められる)。あるディレクトリと clone には触らない (確かめるだけ。取得もしない)。

-Upgrade (古い Git・gh を上げる。win/README.md の「古い Git と gh を上げる (-Upgrade)」。経緯は dotfiles-private の docs/adr/161_win_runner_git_gh_upgrade_*):
  - 上げるのは、入っている Git for Windows と、-Gh・-Private では GitHub CLI のうち、入っている版が固定した版より古いものだけ。新しい版は下げず、
    入っていないものは入れない (入れるのは引数なしの bootstrap)。ほかのもの (pin・clone・gh のログイン・ホストの値・ほかの道具) には触らない
  - 道具の入れ先 (C:\Program Files\Git・C:\Program Files\GitHub CLI) の下の exe から動いているプロセス (Git Bash・git・gh など) があれば、その道具は
    上げずに並べる (この script を起こした側 (runner を流す shell が Git Bash など) には印を付ける)。Git の installer にも /SKIPIFINUSE=1 を渡し、
    昇格した側から見て入れ先のファイルが使われていれば、何も変えずに終わらせる
  - 道具ごとに、System32 の Windows PowerShell を UAC で昇格させて winget upgrade --include-pinned を打つ (UAC の確認は道具ごとに 1 回。pin は外さない)。
    断った・出せなかった (SSH の会話など)・昇格した側に winget が無ければ、残りの道具では試さない。UAC の確認は、-Upgrade を始めてから 15 分を
    期限にし、過ぎたら次の道具では聞かない。昇格した側も、期限を過ぎてから押されたら winget を打たない (待つのをやめた後に installer を裏で走らせない)
  - 上げた後に版・pin・再起動を待つ入れ替え (winget の 0x8A150109・入れ先の下の PendingFileRenameOperations) を読み直し、上げる前にあった pin が
    無くなっていれば足し直す。終了コードは 0 = どれも上げた・上げるものが無い、1 = 上げられなかった・再起動を待つものがある、2 = winget が無い・
    思わぬ例外

何も変えずに止めるとき: 管理者の PowerShell (clone と rustup が管理者の持ち物になり、普通の権限の git が dubious ownership で止まる)・
x64 でない CPU。SAC がオフでないときは止めず、最初の警告と表の ⚠ の行で知らせる (終了コードは 1)。
UAC は winget と Visual Studio Installer が道具ごとに出す (管理者の PC の PowerShell 7 (MSIX) と rustup はユーザー単位に入るので出ない。
管理者でない PC の PowerShell 7 は MSI なので出る)。入れたての Windows 11 の winget (v1.11.510) は、昇格していないと machine の scope の source を
開けず、Git の install が 0x80070005 (Failed to open the predefined source) で落ちる。そのときだけ、同じ引数を昇格した winget (System32 の
Windows PowerShell を UAC で昇格させて打つ) で打ち直す (UAC の確認は Git の installer の代わりにそこで 1 回出る)。winget の出力は UTF-8 で読む
(コンソールの既定の CP932 で読むと、進み具合の帯と日本語のメッセージが化ける)。

BOM 付きの UTF-8 で保存すること (Windows PowerShell 5.1 は BOM の無い UTF-8 を CP932 として読む)。新しい Windows には 5.1 しか
無いので、PowerShell 7 にしか無い書き方を使わない (Install-Bootstrap.Tests.ps1 が見る)。

.PARAMETER GitVersion
Git for Windows (winget の Git.Git) の固定する版。版を変えるときはここの既定値を変える (nix/scripts/check-winget-version.sh git が読む)。

.PARAMETER GhVersion
GitHub CLI (winget の GitHub.cli) の固定する版 (check-winget-version.sh gh が読む)。入れるのは -Gh・-Private のときだけ。

.PARAMETER PwshVersion
PowerShell 7 (winget の Microsoft.PowerShell) の、入っていないときに入れる版 (check-winget-version.sh pwsh が読む。管理者の PC は MSIX、
管理者でない PC は MSI で入れる)。7.6 (LTS) の線の版にする: winget の 7.6 の MSIX は package Microsoft.PowerShell-LTS (Microsoft Store の
PowerShell-LTS と同じ) で、7.7 からの MSIX は別の package Microsoft.PowerShell (Store の PowerShell と同じ) なので、7.6 の MSIX の上げ先に
ならない。7.7 からは MSI も無いので、管理者でない PC に入れる MSI も 7.6 の線にしか無い。

.PARAMETER VsBuildToolsVersion
Visual Studio Build Tools 2022 (winget の Microsoft.VisualStudio.2022.BuildTools) の固定する版 (check-winget-version.sh vs-buildtools が読む)。
入れるのは -Rust・-Private のときだけ。

.PARAMETER RustupVersion
rustup (winget の Rustlang.Rustup) の固定する版 (check-winget-version.sh rustup が読む)。toolchain は入れない (Rust の runner の
rust-toolchain.toml が決める)。入れるのは -Rust・-Private のときだけ。

.PARAMETER Gh
GitHub CLI (gh) を入れて github.com にログインする形にする (既定の形に足す。社用の GitHub アカウントだけを使う PC など)。private な repo の
clone や Build Tools・rustup は入れず、既定どおり雛形 win/templates/host.minimum.toml を写す。-Rust と組み合わせると Build Tools・rustup も
入れる。-Private は -Gh と -Rust を含む。ホストの値の道具の switch windowsGh を on (pjpPrivateRepos は off) にした PC で使う (runner の手順
bootstrap も、そのホストでは -Check -Gh を流す)。

.PARAMETER Rust
Visual Studio Build Tools と rustup も入れる形にする (既定の形に足す。-Gh と組み合わせると gh の導入・ログインも行う)。runner を手元で build する
(win/runner に commit していない変更を試す・配った exe を使わない)・agent-selector を作るときに使う。-Private は -Gh と -Rust を含む。
runner の手順 bootstrap は -Rust を付けずに確かめる (-Rust で揃えた PC でも、Build Tools と rustup の行は出ない)。

.PARAMETER Private
gh を入れて github.com にログインし、pollenjp の private な repo (dotfiles-private・agent-skills-private) も clone する形にする。Build Tools と
rustup も入れる (-Gh と -Rust を含む。agent-skills-private の道具を cargo で作るため)。ホストの値の道具の switch pjpPrivateRepos (と windowsGh)
を on にした PC で使う (runner の手順 bootstrap も、そのホストでは -Check -Private を流す)。

.PARAMETER Check
今の状態を出すだけで、何も変えない (SAC の警告は同じく最初に出す)。表に出すのは、その形で入れるものだけ (既定の形の表に gh・Build Tools・
rustup の行は出ない)。終了コードは 0 = 直すことが無い・3 = 入っていない・無いものだけ (流せば揃う)・1 = ほかに直すことがある (-Upgrade で上げる
古い Git・gh も)・2 = winget が無い・思わぬ例外。-Upgrade と一緒に渡すと -Check (何も変えない)。

.PARAMETER Upgrade
入っている Git for Windows と、-Gh・-Private では GitHub CLI が固定した版より古ければ、固定した版に上げる (上の「-Upgrade」)。ほかは何も変えない。
Windows の runner の手順 bootstrap が、-Check で古いものを見つけたときに dotfiles apply で流す (-Gh・-Private は -Check と同じものを付ける)。
#>
[CmdletBinding()]
param(
    [string]$GitVersion = '2.56.1.2',
    [string]$GhVersion = '2.106.1',
    [string]$PwshVersion = '7.6.11.0',
    [string]$VsBuildToolsVersion = '17.14.45',
    [string]$RustupVersion = '1.29.3',
    [switch]$Gh,
    [switch]$Rust,
    [switch]$Private,
    [switch]$Check,
    [switch]$Upgrade
)

# ---------------------------------------------------------------------------
# 副作用の無い関数 (Install-Bootstrap.Tests.ps1 で確かめる)
# ---------------------------------------------------------------------------

# rustup の既定の host。GNU の host は windows-sys 0.61 (windows-link の raw-dylib) の build に MinGW の dlltool と as が要り、toolchain に
# 同梱の dlltool だけでは import library を作れないので、MSVC にする (dotfiles-private の ADR 058)
$script:RustHost = 'x86_64-pc-windows-msvc'

# Rust の道具 (Get-BootstrapPackages の Name)。runner を手元で build する・claude-skills の道具を cargo で作るときに要り、入れる・確かめるのは
# -Rust と -Private (-Rust を含む) のときだけ。既定の形の runner は、dotfiles 関数が GitHub の Release から落とした exe で動く (dotfiles-private の
# ADR 117)
$script:RustToolNames = @('vs-buildtools', 'rustup')

# Build Tools に入れるもの: C++ のワークロード (必須の部品だけ)・MSVC の x64 の build tools・Windows SDK。MSVC と SDK はワークロードの
# 推奨の部品で、ワークロードだけでは入らないので名指しする (rustup 1.29.3 が自分で Visual Studio を入れるときと同じ 2 つ)
$script:VsWorkload = 'Microsoft.VisualStudio.Workload.VCTools'
$script:VsToolsComponent = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'
$script:VsSdkComponent = 'Microsoft.VisualStudio.Component.Windows11SDK.26100'

# PowerShell 7 として認める一番古い版。入れ方 (MSI・MSIX・ほかの形) は問わない。7.4 (LTS) と 7.5 は 2026-11-10 でサポートが終わり、
# dotfiles の PowerShell のテストも 7.6 の線で流す (dotfiles-private の ADR 111)
$script:PwshMinimumVersion = '7.6.0'

# git --version の出力 ("git version 2.56.0.windows.4") を winget の Git.Git の版にする。.windows.1 は 3 つの数 (2.56.0)、
# ほかは 4 つ目に足す (2.56.0.4)。読めなければ $null
function Get-GitVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        $t = "$line".Trim()
        if ($t -match '^git version (\d+\.\d+\.\d+)\.windows\.(\d+)$') {
            if ($Matches[2] -eq '1') { return $Matches[1] }
            return "$($Matches[1]).$($Matches[2])"
        }
        if ($t -match '^git version (\d+\.\d+\.\d+)$') { return $Matches[1] }
    }
    $null
}

# gh --version の 1 行目 ("gh version 2.103.3 (2026-10-26)") から版を拾う。無ければ $null
function Get-GhVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        if ("$line".Trim() -match '^gh version (\d+\.\d+\.\d+)(\s|$)') { return $Matches[1] }
    }
    $null
}

# pwsh --version の出力 ("PowerShell 7.6.10") から版 (3 つの数。7.6.10) を拾う。preview などは読まない。無ければ $null
function Get-PwshVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        if ("$line".Trim() -match '^PowerShell (\d+\.\d+\.\d+)$') { return $Matches[1] }
    }
    $null
}

# PowerShell 7 として認める版か ($script:PwshMinimumVersion より古くない)。読めない版は認めない
function Test-PwshVersionAccepted {
    param([string]$Version, [string]$Minimum = $script:PwshMinimumVersion)
    $v = $null
    $m = $null
    if (-not [version]::TryParse("$Version", [ref]$v)) { return $false }
    if (-not [version]::TryParse("$Minimum", [ref]$m)) { return $false }
    $v -ge $m
}

# pwsh を探す場所。新しい窓の PATH (レジストリのマシン → ユーザーの Path。runner と herdr はこの PATH の pwsh を起こす) のディレクトリごとの
# pwsh.exe を順に並べ、その後ろに MSI の既定の置き場所と MSIX の実行エイリアス (PATH から外れていても見つけるため) を足す。同じパス
# (大文字小文字は問わない) は 1 つにする。OnPath は PATH のディレクトリから組んだものか。Windows のパスは字でつなぐ (Join-Path は、
# テストを流す Linux の pwsh で C: のドライブを探しに行く)
function Get-PwshCandidates {
    param([string]$PathValue, [string]$MsiPath, [string]$AliasPath)
    # @{} の鍵は大文字小文字を区別しない
    $seen = @{}
    foreach ($entry in ("$PathValue" -split ';')) {
        $dir = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"')).TrimEnd('\')
        if (-not $dir) { continue }
        $path = "$dir\pwsh.exe"
        if ($seen.ContainsKey($path)) { continue }
        $seen[$path] = $true
        [pscustomobject]@{ Path = $path; OnPath = $true }
    }
    foreach ($path in @($MsiPath, $AliasPath)) {
        if ((-not $path) -or $seen.ContainsKey($path)) { continue }
        $seen[$path] = $true
        [pscustomobject]@{ Path = $path; OnPath = $false }
    }
}

# pwsh の入れ方。WindowsApps の下 (MSIX の実行エイリアス・実体) は msix、MSI の既定の置き場所は msi、ほかは other
function Get-PwshInstallKind {
    param([string]$Path, [string]$MsiPath)
    if ("$Path" -match '\\WindowsApps\\') { return 'msix' }
    if ($MsiPath -and ("$Path" -eq $MsiPath)) { return 'msi' }
    'other'
}

# 表の行に出す PowerShell 7 の入れ方 (MSIX・MSI。ほかの形はパス)
function Format-PwshInstallKind {
    param([string]$Kind, [string]$Path)
    switch ($Kind) {
        'msix' { return 'MSIX' }
        'msi' { return 'MSI' }
    }
    $Path
}

# bootstrap が入れた PowerShell 7 に足す pin の版 (固定した版の線。7.6.10.0 → 7.6.*)。winget upgrade --all は、この線の中でだけ上げ、
# 7.7 (MSI が無く、MSIX は別の package) へは上げない。読めなければ $null (pin を足さない)
function Get-PwshPinVersion {
    param([string]$Version)
    if ("$Version" -match '^(\d+)\.(\d+)\.') { return "$($Matches[1]).$($Matches[2]).*" }
    $null
}

# トークンのグループの SID。WindowsIdentity の Claims のうち、種類が有効なグループ (groupsid) か deny-only のグループ (denyonlysid) のものの
# 値を、並びのまま返す。種類の名前空間は種類ごとに違う (groupsid は http://schemas.microsoft.com/ws/2008/06/identity/claims/、denyonlysid は
# http://schemas.xmlsoap.org/ws/2005/05/identity/claims/) ので、最後の語で見る。WindowsIdentity.Groups は deny-only のグループを除く
# (UAC で権限を落とした管理者の BUILTIN\Administrators が入らない) ので使わない
function Select-TokenGroupSids {
    param([object[]]$Claims)
    foreach ($claim in @($Claims | Where-Object { $null -ne $_ })) {
        if ("$($claim.Type)" -match '/(groupsid|denyonlysid)$') { "$($claim.Value)" }
    }
}

# 普段のアカウントが管理者か (トークンのグループの SID の並びに BUILTIN\Administrators (S-1-5-32-544) があるか)。UAC で権限を落とした
# 管理者のトークンでも deny-only のグループで入るので、管理者とみなす。管理者でない PC (UAC で別の管理者のアカウントの資格情報を入れて
# 昇格する) には、PowerShell 7 を MSI で入れる
function Test-AdministratorsSid {
    param([string[]]$Sids)
    @($Sids) -contains 'S-1-5-32-544'
}

# PowerShell 7 を入れるか。入っていないときと、普段のアカウントが管理者でない PC で MSIX でない pwsh (PATH のディレクトリ・MSI の置き場所) が
# 無いとき (MSI を入れる。UAC で別の管理者のアカウントに昇格した側では、使う人ごとに登録される MSIX の pwsh を起こせないため)
function Test-PwshInstallNeeded {
    param($Package, [bool]$AccountAdmin)
    if (-not $Package.Exists) { return $true }
    (-not $AccountAdmin) -and (-not $Package.NonMsix)
}

# PowerShell 7 の MSI を --force で直に入れるか。pwsh がもう入っている (管理者でない PC で MSIX しか無い) ときだけ。winget の install は、
# 入っている package (MSIX も Microsoft.PowerShell に結ばれる) が見つかると upgrade に替わり、--version が入っている版より新しくなければ止まり、
# 新しくても入れ方 (MSIX → MSI) を替えない (winget-cli の InstallCommand.cpp・UpdateFlow.cpp。winget install --help の文: 既定では入っているかを
# 見て upgrade を試み、--force で直に入れる)。入っていない PC には付けない (--force は安全に関わらない問題も越えて続ける意味も持つ)
function Test-PwshForceInstall {
    param($Package, [bool]$AccountAdmin)
    [bool]$Package.Exists -and (Test-PwshInstallNeeded -Package $Package -AccountAdmin $AccountAdmin)
}

# PowerShell 7 の MSI に渡す property (winget の --custom。msiexec の引数の後ろに足される)。Microsoft Update の更新に入れない (どちらも
# 既定は 1。ENABLE_MU=1 は Microsoft Update を自動更新に使う側へ入れる)。版の線は winget の pin で留め、Windows Update の設定にも触らない
# (管理者でない PC は、管理する人が更新の設定を決めていることが多い)
function Get-PwshMsiCustomArgument {
    'USE_MU=0 ENABLE_MU=0'
}

# rustup --version の出力から rustup の版 ("rustup 1.29.3 (…)") を拾う。info の行や rustc の行は読まない。無ければ $null
function Get-RustupVersionFromOutput {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        if ("$line".Trim() -match '^rustup (\d+\.\d+\.\d+)(\s|$)') { return $Matches[1] }
    }
    $null
}

# JSON から作ったオブジェクトの項目を読む (無ければ $null。Set-StrictMode の下でも止まらない)
function Get-JsonProperty {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    $p = $Object.PSObject.Properties[$Name]
    if ($p) { return $p.Value }
    $null
}

# vswhere -format json -include packages の出力から、Build Tools (productId) でメジャーの合うもの (catalog の productDisplayVersion が
# "<Major>." で始まる) を 1 つ選び、置き場所・版・入っているワークロードと部品の ID を返す。無ければ $null。
# 5.1 の ConvertFrom-Json は配列を 1 つの値として返すので、パイプでほどいてから見る
function Get-VsBuildToolsInstance {
    param([string]$Json, [int]$Major)
    if (-not "$Json".Trim()) { return $null }
    $parsed = ConvertFrom-Json -InputObject $Json
    foreach ($i in @($parsed | ForEach-Object { $_ })) {
        if ("$(Get-JsonProperty $i 'productId')" -ne 'Microsoft.VisualStudio.Product.BuildTools') { continue }
        $display = "$(Get-JsonProperty (Get-JsonProperty $i 'catalog') 'productDisplayVersion')"
        if (-not $display.StartsWith("$Major.")) { continue }
        $ids = @(@(Get-JsonProperty $i 'packages') | Where-Object { $_ } | ForEach-Object { "$(Get-JsonProperty $_ 'id')" })
        return [pscustomobject]@{ Path = "$(Get-JsonProperty $i 'installationPath')"; Version = $display; Packages = $ids }
    }
    $null
}

# Build Tools に入れるもの (C++ のワークロード・MSVC・Windows SDK)
function Get-VsRequiredComponents {
    @($script:VsWorkload, $script:VsToolsComponent, $script:VsSdkComponent)
}

# 入っているもののうち、足りないもの。Windows SDK は 10 か 11 の SDK のどれかがあれば足りたことにする (rustup と同じ考え。
# ワークロードの必須の部品の Windows10SDK (UCRT) は版の付かない ID なので、SDK とは数えない)
function Get-VsMissingComponents {
    param([string[]]$Installed)
    $have = @($Installed | Where-Object { $_ })
    if ($have -notcontains $script:VsWorkload) { $script:VsWorkload }
    if ($have -notcontains $script:VsToolsComponent) { $script:VsToolsComponent }
    if (@($have | Where-Object { $_ -match '^Microsoft\.VisualStudio\.Component\.Windows1[01]SDK\.' }).Count -eq 0) { $script:VsSdkComponent }
}

# winget install の --custom に渡す、Build Tools の installer の引数 (英語の言語パック・再起動しない・入れるもの)
function Get-VsInstallCustomArgument {
    param([string[]]$Components)
    $parts = @('--norestart', '--addProductLang', 'En-us')
    foreach ($c in $Components) { $parts += @('--add', $c) }
    $parts -join ' '
}

# 入っている Build Tools に足りないものを足す Visual Studio Installer (setup.exe) の引数。進み具合の窓を出し (--passive)、再起動しない。
# Start-Process の -ArgumentList は値を引用符で囲まないので、空白を含む置き場は二重引用符で囲んだ 1 つの文字列にする
function Get-VsModifyArgumentList {
    param([string]$InstallPath, [string[]]$Components)
    $parts = @('modify', '--installPath', ('"{0}"' -f $InstallPath))
    foreach ($c in $Components) { $parts += @('--add', $c) }
    $parts += @('--passive', '--norestart')
    $parts -join ' '
}

# Smart App Control の状態。レジストリの VerifiedAndReputablePolicyState (0 = オフ・1 = オン・2 = 評価モード) を先に、読めなければ
# Defender の SmartAppControlState (Off・On・Eval) を読む。どちらも無ければ、この Windows には無い (unavailable)
function Get-SmartAppControlState {
    param($PolicyState, $DefenderState)
    if (($null -ne $PolicyState) -and ("$PolicyState" -ne '')) {
        switch ([int]$PolicyState) {
            0 { return 'off' }
            1 { return 'on' }
            2 { return 'eval' }
        }
    }
    switch ("$DefenderState".Trim().ToLowerInvariant()) {
        'off' { return 'off' }
        'on' { return 'on' }
        'eval' { return 'eval' }
    }
    'unavailable'
}

# rustup の settings.toml の中身に auto_self_update = "disable" があるか (check-only は止めたことにしない)
function Test-RustupSelfUpdateDisabled {
    param([string]$SettingsText)
    foreach ($line in ("$SettingsText" -split "`r?`n")) {
        if ($line -match '^\s*auto_self_update\s*=\s*"disable"\s*$') { return $true }
    }
    $false
}

# rustup show の出力の "Default host: x86_64-pc-windows-msvc" から、rustup が今使う既定の host を拾う。無ければ $null。
# settings.toml は読まない (キーの名前が rustup の版で変わり (default_host_triple → default_host_tuple)、書いていなければ rustup の
# build の host が使われる)
function Get-RustupDefaultHost {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        if ("$line".Trim() -match '^Default host:\s*(\S+)$') { return $Matches[1] }
    }
    $null
}

# winget pin list の出力に、その Id を列に持つ行があるか。
# 見出しや「pin が無い」の文言は表示言語で変わるので、Id の一致だけを見る
function Test-WingetPinned {
    param([string[]]$Lines, [string]$PackageId)
    foreach ($line in $Lines) {
        if (($line -split '\s+') -ccontains $PackageId) { return $true }
    }
    $false
}

# winget install が「取り消された」(UAC で「はい」を押さなかった・installer の窓を閉じた) で落ちたか。winget の「取り消した」
# (0x8A15010C。MSI の 1602 は winget がこれにする) か、出力のインストーラーの終了コードが 1602 (取り消し)・1223 (UAC を断った) か。
# exe の installer の終了コードは、winget が 0x8A150006 にして「Installer failed with exit code: 1602」(日本語なら
# 「インストーラーが終了コードで失敗しました: 1602」) と出す。コロンの直後の数だけを見る (URL の中の数を拾わない)。昇格した winget
# (Invoke-ElevatedWinget) を UAC で断ったときは、ERROR_CANCELLED (1223) を終了コードにする (Get-ElevationFailureCode)
function Test-WingetCancelled {
    param([int]$ExitCode, [string[]]$Lines)
    if ($ExitCode -eq 0) { return $false }
    if (($ExitCode -eq -1978334964) -or ($ExitCode -eq 1223)) { return $true }
    foreach ($line in $Lines) {
        if ("$line".Trim() -match '[:：]\s*(1602|1223)$') { return $true }
    }
    $false
}

# 昇格していない winget が、machine の scope の source を開けずに落ちたか。入れたての Windows 11 の winget (v1.11.510) は、--scope machine の
# install (と list) を「Failed to open the predefined source」「0x80070005 : Access is denied」で落とす (昇格した winget は開ける)。終了コード
# 0x80070005 か、その英語の行で見る
function Test-WingetAccessDenied {
    param([int]$ExitCode, [string[]]$Lines)
    if ($ExitCode -eq 0) { return $false }
    if ($ExitCode -eq -2147024891) { return $true }
    foreach ($line in $Lines) {
        if ("$line" -match 'Failed to open the predefined source') { return $true }
    }
    $false
}

# 昇格した winget を起こせなかったとき (Start-Process -Verb RunAs の例外) の終了コード。UAC で断った (Win32Exception の ERROR_CANCELLED。
# Start-Process は InvalidOperationException に包む) なら 1223 (Test-WingetCancelled が取り消しと読む)、ほか (UAC を出せない SSH の会話など。
# 流し直しても直らない) は -1
function Get-ElevationFailureCode {
    param([Exception]$Exception)
    $e = $Exception
    while ($null -ne $e) {
        if (($e -is [System.ComponentModel.Win32Exception]) -and ($e.NativeErrorCode -eq 1223)) { return 1223 }
        $e = $e.InnerException
    }
    -1
}

# winget の出力の行から、進み具合の表示 (回る棒・帯 █▒) を除く。帯の字は UTF-8 で読んだときだけ除ける (CP932 で読むと「笆遺毎」に化ける。
# Invoke-Winget が UTF-8 で読む)
function Select-WingetOutputLines {
    param([string[]]$Lines)
    foreach ($line in $Lines) {
        $s = "$line"
        if (($s -notmatch '^\s*[-\\|/]?\s*$') -and ($s -notmatch '[\u2588\u2592]')) { $s }
    }
}

# PowerShell の一重引用符の文字列にする (中の ' を重ねる。全角の引用符も PowerShell は ' と読むので重ねる。Install-ClaudeDesktop.ps1 と同じ)
function ConvertTo-PsLiteral {
    param([string]$Text)
    $quotes = @([char]0x27, [char]0x2018, [char]0x2019, [char]0x201A, [char]0x201B)
    $sb = New-Object System.Text.StringBuilder
    foreach ($c in "$Text".ToCharArray()) {
        [void]$sb.Append($c)
        if ($quotes -contains $c) { [void]$sb.Append($c) }
    }
    "'" + $sb.ToString() + "'"
}

# PowerShell の本文を -EncodedCommand に渡す形 (UTF-16LE の base64) にする
function ConvertTo-EncodedCommand {
    param([string]$Script)
    [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Script))
}

# 昇格した Windows PowerShell に渡す本文 (Windows PowerShell 5.1 の書き方だけ)。昇格した側のアカウントの winget を引き (実行エイリアス
# %LOCALAPPDATA%\Microsoft\WindowsApps\winget.exe、無ければ PATH の winget の .exe だけ。関数・alias・.cmd・.ps1 は管理者の権限で流さない)、
# 引数を渡して打ち、出力 (stderr も) を UTF-8 で読んで $LogPath に UTF-8 で書き、winget の終了コードで終わる (Start-Process -Verb RunAs は
# 昇格した process の出力を受け取れない)。winget が無ければ、そのアカウントを $LogPath に書いて 2 で終わる (UAC で別の管理者のアカウントに
# 昇格すると、そのアカウントに winget が登録されていないことがある)。起こせなければ、わけを書いて 2 で終わる ($LASTEXITCODE を先に 2 に
# しておく。起こせないまま exit $LASTEXITCODE に届くと 0 で終わり、入ったように見える)。
# $NotAfter (UTC の往復の形の字。ToString('o')) を渡すと、昇格した側は始めに今の時刻と比べ、過ぎていれば winget を打たずに、わけを $LogPath に
# 書いて 124 で終わる (GNU の timeout と同じ時間切れの数。Windows の 1460 (ERROR_TIMEOUT) は、Linux で流す試験では 8 bit に切れる)。UAC の確認は
# 押されるまで残るので、呼んだ側 (runner など) が待つのをやめた後に押されても、installer を裏で走らせないため
function Get-ElevatedWingetScript {
    param([string[]]$Arguments, [string]$LogPath, [string]$NotAfter)
    $quotedArgs = @($Arguments | ForEach-Object { ConvertTo-PsLiteral -Text $_ }) -join ' '
    $log = ConvertTo-PsLiteral -Text $LogPath
    $deadline = @()
    if ($NotAfter) {
        $limit = ConvertTo-PsLiteral -Text $NotAfter
        $deadline = @(
            "`$notAfter = [DateTime]::Parse($limit, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::RoundtripKind)"
            'if ([DateTime]::UtcNow -gt $notAfter.ToUniversalTime()) {'
            "    ('UAC の確認を待ちきれなかった (' + $limit + ' までに「はい」が押されなかった) ので winget を打たない') | Out-File -LiteralPath $log -Encoding utf8"
            '    exit 124'
            '}'
        )
    }
    @(
        "`$ErrorActionPreference = 'Continue'"
        '$global:LASTEXITCODE = 2'
        'try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false } catch { }'
    ) + $deadline + @(
        '$w = $null'
        'if ($env:LOCALAPPDATA) {'
        "    `$alias = Join-Path `$env:LOCALAPPDATA 'Microsoft\WindowsApps\winget.exe'"
        '    if (Test-Path -LiteralPath $alias) { $w = $alias }'
        '}'
        'if (-not $w) {'
        '    $found = @(Get-Command -Name winget -CommandType Application -ErrorAction SilentlyContinue | Where-Object { "$($_.Source)" -like ''*.exe'' })'
        '    if ($found.Count -gt 0) { $w = $found[0].Source }'
        '}'
        'if (-not $w) {'
        "    ('winget が見つからない (昇格した側のアカウント: ' + `$env:USERNAME + ')') | Out-File -LiteralPath $log -Encoding utf8"
        '    exit 2'
        '}'
        'try {'
        "    & `$w $quotedArgs 2>&1 | ForEach-Object { `"`$_`" } | Out-File -LiteralPath $log -Encoding utf8"
        '} catch {'
        "    ('winget を起こせなかった: ' + `$_.Exception.Message) | Out-File -LiteralPath $log -Encoding utf8 -Append"
        '    $global:LASTEXITCODE = 2'
        '}'
        'exit $LASTEXITCODE'
    ) -join "`n"
}

# 昇格した側で winget が見つからないときの行 (Install-OpenSSH.ps1・Install-Sshd.ps1 と同じ字)
function Format-WingetMissingNote {
    param([string]$Account)
    "winget が見つからない (昇格した側のアカウント: $Account)"
    '※ UAC で別の管理者のアカウントの資格情報を入れたなら、そのアカウントには winget (App Installer) が登録されていないことがある (winget は Windows にサインインしたときに使う人ごとに登録され、この PC に一度もサインインしていないアカウントには無い)。そのアカウントでこの PC に一度サインインするか、そのアカウントの管理者の PowerShell (Windows PowerShell を「管理者として実行」で開き、UAC でそのアカウントの資格情報を入れる) で Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe を打ってから、流し直す。普段のアカウントのまま昇格したなら、Microsoft Store の「アプリ インストーラー」を入れる (更新する)'
}

# 固定した版で入れる winget install の引数。道具ごとの引数 (scope・installer の種類・--custom) を後ろに足す。-Silent $false なら
# --silent を付けず、winget の既定 (進み具合の小さな窓が出る形。MSI なら /passive) で流す
function Get-WingetInstallArguments {
    param([string]$PackageId, [string]$Version, [bool]$Silent = $true, [string[]]$Extra)
    $silentArgs = @()
    if ($Silent) { $silentArgs = @('--silent') }
    @('install', '--id', $PackageId, '--exact', '--source', 'winget') + $silentArgs + @('--accept-source-agreements',
        '--disable-interactivity', '--version', $Version, '--accept-package-agreements') + @($Extra | Where-Object { $_ })
}

# winget pin add の引数。-Version を渡すと、その版の範囲 (7.6.* など) に留める pin (gating) にする。渡さなければ pin (pinning)
function Get-WingetPinAddArguments {
    param([string]$PackageId, [string]$Version)
    $versionArgs = @()
    if ($Version) { $versionArgs = @('--version', $Version) }
    @('pin', 'add', '--id', $PackageId, '--exact') + $versionArgs + @('--accept-source-agreements', '--disable-interactivity')
}

# -Upgrade が上げる道具 (Get-BootstrapPackages の Name)。ほかの道具 (PowerShell 7・Build Tools・rustup) の版のずれは、⚠ と ※ で知らせるだけ
$script:UpgradeToolNames = @('git', 'gh')

# -Upgrade の UAC の確認の期限 (秒。-Upgrade を始めてから)。過ぎたら次の道具では聞かず、昇格した側も期限を過ぎてから押されたら winget を打たない
# (Get-ElevatedWingetScript の -NotAfter)。Windows の runner が -Upgrade を待つ長さは、これに installer を落として入れる間を足した長さより短く
# できない (期限の内に押した installer を、runner が待つのをやめた後に走らせないため。runner の試験がこの行を読んで確かめる)
$script:UpgradeUacSeconds = 900

# 入っている版と固定した版を [version] で比べる (older = 入っている版が古い・same・newer・unknown = どちらかが読めない)。Git の .windows.1 は
# 3 つの数 (2.56.1)、ほかは 4 つ目に足した版 (2.56.1.2。Get-GitVersionFromOutput) で、[version] は欠けた 4 つ目を -1 と読むので、2.56.1 は 2.56.1.2 より古い
function Compare-BootstrapVersion {
    param([string]$Installed, [string]$Target)
    $i = $null
    $t = $null
    if (-not [version]::TryParse("$Installed", [ref]$i)) { return 'unknown' }
    if (-not [version]::TryParse("$Target", [ref]$t)) { return 'unknown' }
    if ($i -lt $t) { return 'older' }
    if ($i -gt $t) { return 'newer' }
    'same'
}

# -Upgrade が上げるか: 上げる道具 ($script:UpgradeToolNames) で、入っていて、入っている版が固定した版より古い (下げない・入れない)
function Test-BootstrapUpgradable {
    param($Package)
    ($script:UpgradeToolNames -contains $Package.Name) -and [bool]$Package.Exists -and
    ((Compare-BootstrapVersion -Installed $Package.Installed -Target $Package.Target) -eq 'older')
}

# 固定した版へ上げる winget upgrade の引数。bootstrap が足した pin (Pinning) は外さず、--include-pinned で越える (付けないと 0x8A150068 で
# 止められる。dotfiles-private の ADR 063)。昇格した側で打つので --silent でよい (gh の per-machine の MSI も)。道具ごとの引数を後ろに足す
function Get-WingetUpgradeArguments {
    param([string]$PackageId, [string]$Version, [string[]]$Extra)
    @('upgrade', '--id', $PackageId, '--exact', '--source', 'winget', '--silent', '--accept-source-agreements', '--disable-interactivity',
        '--version', $Version, '--accept-package-agreements', '--include-pinned') + @($Extra | Where-Object { $_ })
}

# $Path が $Root の下か (大文字小文字を区別しない。Windows のパスと同じ。Root と名前の前の方が同じだけの隣のディレクトリは下でない)
function Test-PathUnder {
    param([string]$Path, [string]$Root)
    $r = "$Root".TrimEnd('\')
    if ((-not $Path) -or (-not $r)) { return $false }
    "$Path".StartsWith($r + '\', [StringComparison]::OrdinalIgnoreCase)
}

# 道具の入れ先 ($Root) の下の exe から動いているプロセス (Get-RunningProcesses の形: Id・ParentId・Name・Path)。パスの読めないもの (別のユーザー・
# 昇格したプロセス) は数えない (Git の installer が /SKIPIFINUSE=1 で、昇格した側から入れ先のファイルを見る)
function Select-BusyProcesses {
    param([object[]]$Processes, [string]$Root)
    foreach ($p in @($Processes | Where-Object { $null -ne $_ })) {
        if (Test-PathUnder -Path $p.Path -Root $Root) { $p }
    }
}

# このプロセス ($Id) から親を辿った PID の並び (このプロセスは含まない)。表に無い PID・親の分からないところ・輪 (親の PID の使い回し) で止まる。
# runner の中なら、runner と、runner を起こした shell (Git Bash なら Git の入れ先の bash.exe) とその親が並ぶ
function Get-ProcessAncestorIds {
    param([object[]]$Processes, [int]$Id)
    $parents = @{}
    foreach ($p in @($Processes | Where-Object { $null -ne $_ })) {
        if ($null -ne $p.ParentId) { $parents[[int]$p.Id] = [int]$p.ParentId }
    }
    $seen = @{}
    $seen[$Id] = $true
    $current = $Id
    while ($parents.ContainsKey($current)) {
        $next = $parents[$current]
        if ($seen.ContainsKey($next)) { break }
        $seen[$next] = $true
        $next
        $current = $next
    }
}

# 道具を使っているプロセスの行 (上げないわけ)。PID・exe の名前・パスを並べ、この script を起こした側 ($AncestorIds) に印を付ける。閉じてから流し直す
# ※ と、起こした側が当たっていれば、PowerShell の窓で流し直す ※ を足す (Git Bash の中から流すと、その bash.exe が Git の入れ先のファイルを使う)
function Format-BusyProcessLines {
    param([string]$Title, [object[]]$Processes, [int[]]$AncestorIds)
    $list = @($Processes | Where-Object { $null -ne $_ })
    "⚠ $Title : $($list.Count) 個のプロセスが使っている → 上げない"
    $ancestor = $false
    foreach ($p in $list) {
        $leaf = @("$($p.Path)" -split '\\')[-1]
        $mark = ''
        if (@($AncestorIds) -contains [int]$p.Id) {
            $mark = ' ← この dotfiles を起こした側'
            $ancestor = $true
        }
        "    $($p.Id) $leaf ($($p.Path))$mark"
    }
    "※ $Title のファイルを使っているプロセス (Git Bash・Windows の Claude Code の会話が打つ git・エディタの git など) は入れ替えられない。閉じてから dotfiles apply --steps bootstrap を流し直す"
    if ($ancestor) {
        "※ この dotfiles は $Title のプロセス (Git Bash など) の中から流している。PowerShell の窓 (Windows Terminal の PowerShell・herdr-app の端末など) で流し直す"
    }
}

# Windows の再起動を待つファイルの入れ替え (レジストリの PendingFileRenameOperations。元と先の組で、先の頭の ! は上書き。パスの頭は \??\) に、
# 入れ先 ($Root) の下のものがあるか。installer は使われていて入れ替えられなかったファイルを、再起動の時に入れ替える (Git の installer は
# restartreplace、MSI は Windows Installer が)。あれば、再起動するまで古いファイルと新しいファイルが混ざる
function Test-PendingRenameUnder {
    param([string[]]$Entries, [string]$Root)
    foreach ($e in @($Entries | Where-Object { $_ })) {
        $path = "$e".TrimStart('!')
        if ($path.StartsWith('\??\')) { $path = $path.Substring(4) }
        if (Test-PathUnder -Path $path -Root $Root) { return $true }
    }
    $false
}

# 昇格した winget の結果と、上げた後に読み直した版から、道具ごとの結果を決める。late (UAC の確認が期限を過ぎてから押され、昇格した側が winget を
# 打たずに 124 で終わった)・no-uac (UAC の確認を出せなかった。Invoke-ElevatedWinget が「UAC: …」の行と -1 を返す)・declined (UAC の確認・installer
# を取り消した。Test-WingetCancelled)・no-winget (昇格した側のアカウントに winget が無い)・reboot (再起動を待つ入れ替えがある。winget の 0x8A150109
# か、入れ先の下の PendingFileRenameOperations。exe そのものの入れ替えが待っていると読み直した版は古いままなので、版によらずこれにする)・
# upgraded (上げた)・unchanged (winget は 0 で終わったが版が変わらない。Git の installer は /SKIPIFINUSE=1 で、使われているファイルがあれば
# 何も変えずに 0 で終わる)・failed (ほか)
function Get-UpgradeOutcome {
    param([int]$ExitCode, [string[]]$Lines, [string]$Installed, [string]$Target, [bool]$Reboot)
    $lines = @($Lines | Where-Object { $null -ne $_ } | ForEach-Object { "$_" })
    if (($ExitCode -eq 124) -and (@($lines | Where-Object { $_ -like 'UAC の確認を待ちきれなかった*' }).Count -gt 0)) { return 'late' }
    if (($ExitCode -eq -1) -and (@($lines | Where-Object { $_ -like 'UAC: *' }).Count -gt 0)) { return 'no-uac' }
    if (Test-WingetCancelled -ExitCode $ExitCode -Lines $lines) { return 'declined' }
    if (@($lines | Where-Object { $_ -like 'winget が見つからない (昇格した側のアカウント: *' }).Count -gt 0) { return 'no-winget' }
    if ($Reboot -or ($ExitCode -eq -1978334967)) { return 'reboot' }
    if ((Compare-BootstrapVersion -Installed $Installed -Target $Target) -eq 'same') { return 'upgraded' }
    if ($ExitCode -eq 0) { return 'unchanged' }
    'failed'
}

# 道具ごとの結果の行 (Result は Title・Outcome・Before (上げる前の版)・After (読み直した版)・Target・ExitCode)。上げたものは 2 字下げ、ほかは ⚠
function Format-UpgradeResultLine {
    param($Result)
    $r = $Result
    $after = "$($r.After)"
    if (-not $after) { $after = '版が読めない' }
    switch ($r.Outcome) {
        'upgraded' { return "  $($r.Title) : $($r.Before) → $($r.After) (上げた)" }
        'reboot' {
            if ((Compare-BootstrapVersion -Installed $r.After -Target $r.Target) -eq 'same') {
                return "⚠ $($r.Title) : $($r.Before) → $($r.After) (上げたが、Windows を再起動するまで一部のファイルが古いまま)"
            }
            return "⚠ $($r.Title) : $after のまま (入れ替えが Windows の再起動を待っている)"
        }
        'busy' { return "⚠ $($r.Title) : $($r.Before) のまま (使っているプロセスがあるので上げない)" }
        'declined' { return "⚠ $($r.Title) : $($r.Before) のまま (UAC の確認で「はい」を押さなかった)" }
        'skipped' { return "⚠ $($r.Title) : $($r.Before) のまま (前の道具の UAC の確認を断ったので、聞かない)" }
        'late' { return "⚠ $($r.Title) : $($r.Before) のまま (UAC の確認を待ちきれなかった)" }
        'no-uac' { return "⚠ $($r.Title) : $($r.Before) のまま (UAC の確認を出せなかった)" }
        'no-winget' { return "⚠ $($r.Title) : $($r.Before) のまま (昇格した側のアカウントに winget が無い)" }
        'unchanged' { return "⚠ $($r.Title) : $after のまま (winget は終わったが、版が変わらない)" }
    }
    "⚠ $($r.Title) : $(if ($r.After) { "$($r.After) のまま" } else { $after }) (winget が失敗した。終了コード $('0x{0:X8}' -f $r.ExitCode))"
}

# -Upgrade の締めの行 (⚠️ で始めて ⚠️ で終える)。結果の種類ごとに 1 行で、同じ種類の道具は ・ でつなぐ (断った後に聞かなかった道具は、断った行に
# 入れる)。どれも上げたら何も返さない。行の字は、ほかの program が直し方を選ぶ印でもある (変えると、この ps1 の字を読んで確かめる runner の試験が落ちる)
function Format-UpgradeVerdict {
    param([object[]]$Results)
    $results = @($Results | Where-Object { $null -ne $_ })
    $titles = {
        param([string[]]$Outcomes)
        (@($results | Where-Object { $Outcomes -contains $_.Outcome } | ForEach-Object { $_.Title })) -join '・'
    }
    $t = & $titles @('busy')
    if ($t) { "⚠️ $t を使っているプロセスがあるので上げなかった → ※ の手順で閉じてから流し直す ⚠️" }
    $t = & $titles @('declined', 'skipped')
    if ($t) { "⚠️ UAC の確認で「はい」を押さなかったので $t を上げなかった → 流し直して「はい」を押す ⚠️" }
    $t = & $titles @('late')
    if ($t) { "⚠️ UAC の確認を待ちきれなかったので $t を上げなかった ($([int]($script:UpgradeUacSeconds / 60)) 分のうちに「はい」が押されなかった) → 流し直して、出たらすぐ「はい」を押す ⚠️" }
    $t = & $titles @('no-uac')
    if ($t) { "⚠️ UAC の確認を出せなかった (SSH の会話など) ので $t を上げなかった → デスクトップの PowerShell で流し直す ⚠️" }
    $t = & $titles @('no-winget')
    if ($t) { "⚠️ 昇格した側のアカウントに winget が無いので $t を上げなかった → ※ の手順で登録してから流し直す ⚠️" }
    $t = & $titles @('unchanged')
    if ($t) { "⚠️ $t が上がっていない (winget は終わったが版が変わらない。installer は、使われているファイルがあると何も変えずに終わることがある (Git の /SKIPIFINUSE=1)) → 使っているものを閉じてから流し直す ⚠️" }
    $t = & $titles @('failed')
    if ($t) { "⚠️ $t を上げられなかった → 上の winget の出力を見て直してから流し直す ⚠️" }
    $t = & $titles @('reboot')
    if ($t) { "⚠️ $t は Windows を再起動すると揃う (使われていたファイルの入れ替えが再起動を待っている) ⚠️" }
}

# -Upgrade の終了コード。どれも上げた (上げるものが無いときも) なら 0、ほかは 1
function Get-UpgradeExitCode {
    param([object[]]$Results)
    if (@($Results | Where-Object { ($null -ne $_) -and ($_.Outcome -ne 'upgraded') }).Count -gt 0) { return 1 }
    0
}

# 流れを選ぶ。-Check は何も変えない (-Upgrade と一緒でも)。-Upgrade だけなら古い Git・gh を上げる流れ、どちらも無ければ揃える流れ
function Get-BootstrapMode {
    param([bool]$Upgrade, [bool]$Check)
    if ($Check) { return 'check' }
    if ($Upgrade) { return 'upgrade' }
    'install'
}

# rustup-init に渡す引数 (winget の --custom。rustup-init の -y -q の後ろに足される)。MSVC の host にし、toolchain は入れない
function Get-RustupInitArgument {
    "--default-host $script:RustHost --default-toolchain none"
}

# 入れる道具。並びは入れる順 (rustup-init が MSVC の有無を見るので、Build Tools を rustup より先に)。gh は -Gh か -Private (-Gh を含む) の
# ときだけ、Rust の道具 (Build Tools・rustup。$script:RustToolNames) は -Rust か -Private (-Rust を含む) のときだけ。
# AccountAdmin は普段のアカウントが管理者か (PowerShell 7 の入れ方を決める。Test-AccountAdmin)
function Get-BootstrapPackages {
    param([string]$GitVersion, [string]$GhVersion, [string]$PwshVersion, [string]$VsBuildToolsVersion, [string]$RustupVersion, [switch]$Private, [switch]$Gh, [switch]$Rust, [bool]$AccountAdmin)
    # パッケージ ID は 1 行ずつの変数に書く (nix/scripts/check-winget-version.sh がこの行を読む)
    $gitPackageId = 'Git.Git'
    $ghPackageId = 'GitHub.cli'
    $pwshPackageId = 'Microsoft.PowerShell'
    $vsBuildToolsPackageId = 'Microsoft.VisualStudio.2022.BuildTools'
    $rustupPackageId = 'Rustlang.Rustup'
    $vsCustom = Get-VsInstallCustomArgument -Components @(Get-VsRequiredComponents)
    # Git は machine の scope (C:\Program Files\Git。インストーラーの選択肢は既定のまま)、gh は MSI (C:\Program Files\GitHub CLI。
    # zip の portable もある)、PowerShell 7 は普段のアカウントが管理者の PC なら MSIX (ユーザー単位。7.6 の winget の版は MSI もあるので、
    # msix を名指しする)、管理者でない PC なら MSI (マシン単位。UAC で別の管理者のアカウントに昇格した側でも起こせる。Microsoft Update の
    # 更新には入れない)、rustup は MSVC の host で toolchain を入れない (版は Rust の runner の rust-toolchain.toml が決める)。
    # Silent: gh の MSI は per-machine なので、管理者でない PowerShell から quiet (--silent → /quiet) で流すと UAC が出ずに落ちる
    # (Error 1925)。--silent を付けず、winget の既定 (/passive) で UAC を出させる (管理者でない PC の PowerShell 7 の MSI も同じ)。
    # Build Tools も --silent を付けず (--passive)、数 GB を落とす 10 分以上の間、進み具合の窓を出す (UAC は installer が自分で出す)。
    # Git の installer は自分で昇格し、管理者の PC の PowerShell 7 (MSIX) と rustup は user に入るので --silent でよい
    $pwshSilent = $true
    $pwshArgs = @('--installer-type', 'msix')
    if (-not $AccountAdmin) {
        $pwshSilent = $false
        $pwshArgs = @('--installer-type', 'wix', '--custom', (Get-PwshMsiCustomArgument))
    }
    # RetryElevated: 昇格していない winget が machine の scope の source を開けずに落ちたら (Test-WingetAccessDenied。入れたての Windows 11 の
    # winget v1.11.510)、同じ引数を昇格した winget で打ち直す。--scope machine で入れる Git だけ (ほかは scope を名指ししない)
    # UpgradeArgs: -Upgrade の winget upgrade に足す引数 (上げるのは $script:UpgradeToolNames だけ)。Git の installer は /SKIPIFINUSE=1 で、入れ先のファイルを
    # 使うプロセスがあれば何も変えずに終わる (無いと、silent では Restart Manager の見るもの (msys-2.0.dll・zlib1.dll など) しか見ず、ほかの使われている
    # ファイルは再起動の時に入れ替える。git-for-windows/build-extra の installer/install.iss)。gh は MSI を名指しする (manifest には zip の portable もある)
    $all = @(
        [pscustomobject]@{ Name = 'git'; Title = 'Git for Windows'; PackageId = $gitPackageId; Version = $GitVersion; Silent = $true; Args = @('--scope', 'machine'); RetryElevated = $true; UpgradeArgs = @('--custom', '/SKIPIFINUSE=1') }
        [pscustomobject]@{ Name = 'gh'; Title = 'GitHub CLI'; PackageId = $ghPackageId; Version = $GhVersion; Silent = $false; Args = @('--installer-type', 'wix'); RetryElevated = $false; UpgradeArgs = @('--installer-type', 'wix') }
        [pscustomobject]@{ Name = 'pwsh'; Title = 'PowerShell 7'; PackageId = $pwshPackageId; Version = $PwshVersion; Silent = $pwshSilent; Args = $pwshArgs; RetryElevated = $false; UpgradeArgs = @() }
        [pscustomobject]@{ Name = 'vs-buildtools'; Title = 'Visual Studio Build Tools 2022'; PackageId = $vsBuildToolsPackageId; Version = $VsBuildToolsVersion; Silent = $false; Args = @('--custom', $vsCustom); RetryElevated = $false; UpgradeArgs = @() }
        [pscustomobject]@{ Name = 'rustup'; Title = 'rustup'; PackageId = $rustupPackageId; Version = $RustupVersion; Silent = $true; Args = @('--custom', (Get-RustupInitArgument)); RetryElevated = $false; UpgradeArgs = @() }
    )
    $withGh = [bool]($Private -or $Gh)
    $withRust = [bool]($Private -or $Rust)
    $all | Where-Object { ($withGh -or ($_.Name -ne 'gh')) -and ($withRust -or ($script:RustToolNames -notcontains $_.Name)) }
}

# clone する repo と置き場 (ghq の既定の root の下。後で ghq を入れても ghq root は同じ所を指す)。既定の形は public な dotfiles と agent-skills を
# 資格情報なしの HTTPS の URL で、-Private は dotfiles と private な 2 つを WSL と同じ ssh の URL で (public な agent-skills は既定の形と同じ)。
# private skills repo は、既に agent-skills-private が存在すればそれを対象とし、無ければ claude-skills を使う
# (新規 clone 時は agent-skills-private を先に試し、失敗したら claude-skills へ fallback する)
function Get-RepoTargets {
    param([string]$GhqRoot, [switch]$Private)
    $root = $GhqRoot.TrimEnd('\')
    if (-not $Private) {
        [pscustomobject]@{ Name = 'dotfiles'; Url = 'https://github.com/pollenjp/dotfiles.git'; Directory = "$root\github.com\pollenjp\dotfiles" }
    } else {
        $skillsName = 'claude-skills'
        if (Test-Path -LiteralPath ([IO.Path]::Combine($root, 'github.com', 'pollenjp', 'agent-skills-private')) -PathType Container) {
            $skillsName = 'agent-skills-private'
        }
        foreach ($name in @('dotfiles', 'dotfiles-private', $skillsName)) {
            [pscustomobject]@{ Name = $name; Url = "git@github.com:pollenjp/$name.git"; Directory = "$root\github.com\pollenjp\$name" }
        }
    }
    [pscustomobject]@{ Name = $script:AgentSkillsName; Url = 'https://github.com/pollenjp/agent-skills.git'; Directory = "$root\github.com\pollenjp\agent-skills" }
}

# 公開の skill 置き場 agent-skills の clone の名前。public なので、どの形でも資格情報なしの HTTPS で clone する (origin も HTTPS の URL。Linux の
# nix/scripts/bootstrap-agent-skills.sh と同じ)
$script:AgentSkillsName = 'agent-skills'

# origin (設定ファイルの値) が、その repo の GitHub の URL (ssh・ssh://・https。.git の有無と大文字小文字は問わない) か
function Test-RepoOrigin {
    param([string]$Url, [string]$Owner, [string]$Repo)
    $u = "$Url".Trim()
    if (-not $u) { return $false }
    foreach ($form in @("git@github.com:$Owner/$Repo", "ssh://git@github.com/$Owner/$Repo", "https://github.com/$Owner/$Repo")) {
        # -eq は大文字小文字を区別しない (GitHub の owner と repo の名前と同じ)
        if (($u -eq $form) -or ($u -eq "$form.git")) { return $true }
    }
    $false
}

# clone の git の引数。github.com の credential helper を空にしてから gh を足し、GitHub の ssh の URL を https に読み替える組を -c で
# 渡す (dotfiles の nix/pkgs/git-gh と同じ組。~/.gitconfig は書かない。origin の URL は ssh のまま)。gh のパスは、git が helper を流す
# sh が読めるよう / にして一重引用符で囲む。clone -c core.autocrlf=false は、その repo の設定に残る
function Get-GitCloneArguments {
    param([string]$GhPath, [string]$Url, [string]$Directory)
    $gh = $GhPath -replace '\\', '/'
    @('-c', 'credential.https://github.com.helper=',
        '-c', "credential.https://github.com.helper=!'$gh' auth git-credential",
        '-c', 'url.https://github.com/.insteadOf=git@github.com:',
        'clone', '-c', 'core.autocrlf=false', $Url, $Directory)
}

# dotfiles の clone の中の launcher (win/README.md の「runner の exe (Release)」)。これが無い clone は launcher より前のもので、その clone の
# dotfiles 関数は runner を cargo run で build して起こす (既定の形の PC には Build Tools が無いので、link.exe が無くて落ちる)
$script:DotfilesLauncher = 'win\powershell\Invoke-DotfilesRunner.ps1'
# clone を進める script (dotfiles --self-update の中身。gh があれば gh の資格情報、無ければ資格情報なしの HTTPS で取る)
$script:DotfilesSelfUpdate = 'win\powershell\Invoke-DotfilesSelfUpdate.ps1'
# origin の既定の branch の先頭を読む先 (dotfiles は public なので、どの形でも資格情報なしの HTTPS で読める)
$script:DotfilesPublicUrl = 'https://github.com/pollenjp/dotfiles.git'

# dotfiles の clone が古いか。bootstrap は既にある clone を進めないので、前に bootstrap を流した PC には古い clone が残る。no-launcher は launcher が
# 無い (古い dotfiles 関数が cargo run を打つ)、behind は origin の既定の branch の先頭 (RemoteHead) を HEAD が含まない (HasRemoteHead が $false。
# 遅れているか、分かれている)。どちらでもない・先頭を読めなかった (RemoteHead が空) なら空
function Get-CloneStaleness {
    param([bool]$LauncherExists, [string]$RemoteHead, $HasRemoteHead)
    if (-not $LauncherExists) { return 'no-launcher' }
    if ($RemoteHead -and ($HasRemoteHead -eq $false)) { return 'behind' }
    ''
}

# 古い clone の行の文 (状態の表の dotfiles の行に添える)
function Format-CloneStaleness {
    param([string]$Stale)
    switch ($Stale) {
        'no-launcher' { 'runner の launcher (win\powershell\Invoke-DotfilesRunner.ps1) が無い古い clone' }
        'behind' { 'origin の既定の branch より古い clone' }
        default { '' }
    }
}

# 古い clone を進めるコマンド。clone に --self-update の script があればそれ (既定の形も -Private も、clone の作り方に合う資格情報で取る)、
# 無ければ git pull --ff-only
function Format-ClonePullCommand {
    param([string]$DotfilesDir, [bool]$SelfUpdateExists)
    $dir = $DotfilesDir.TrimEnd('\')
    if ($SelfUpdateExists) { return "& '$("$dir\$script:DotfilesSelfUpdate" -replace "'", "''")'" }
    "git -C '$($dir -replace "'", "''")' pull --ff-only"
}

# 既定の形の clone の git の引数。github.com の credential helper を空にし (Git Credential Manager を呼ばない。public な repo は資格情報を
# 求められない)、HTTPS の URL のまま clone する。clone -c core.autocrlf=false は、その repo の設定に残る
function Get-GitAnonymousCloneArguments {
    param([string]$Url, [string]$Directory)
    @('-c', 'credential.https://github.com.helper=', 'clone', '-c', 'core.autocrlf=false', $Url, $Directory)
}

# 揃え終えたときに出す、次に打つコマンド (runner の dotfiles 関数を clone から読み込み、dotfiles apply を流す)。dotfiles apply の手順
# powershell-profile が $PROFILE に読み込みの 1 行を足すので、2 回目からは新しい PowerShell で dotfiles を打てる。HostFile は手元の
# ホストの値の置き場、HostFileExists はそれがあるか。既定の形 (と -Rust) は、初めての dotfiles apply が runner の exe を GitHub の Release から
# 落とすことも添える (届かない PC (プロキシの内側など) で、先に分かるように)
function Format-BootstrapNextSteps {
    param([string]$DotfilesDir, [switch]$Private, [string]$HostFile, [bool]$HostFileExists, [string]$Stale, [string]$PullCommand)
    # Windows のパスは字でつなぐ (Join-Path は、テストを流す Linux の pwsh で C: のドライブを探しに行く)
    $ps1 = "$($DotfilesDir.TrimEnd('\'))\win\powershell\dotfiles.ps1" -replace "'", "''"
    ''
    '次に打つ (PowerShell 7 の新しい窓で。この窓は PATH が古い):'
    # 古い clone は先に進める (dotfiles.ps1 を読み込む前に。古い dotfiles 関数を読むと、launcher の無い clone では cargo run を打つ)
    if ($Stale -and $PullCommand) {
        "  $PullCommand"
    }
    "  . '$ps1'"
    '  dotfiles apply'
    if ($Private) {
        'ホストの値は dotfiles-private の win\hosts\<ユーザー>@<PC>.toml。無ければ dotfiles check が ⚠ を出し、apply は止まる (先に書く。書き方は dotfiles の win\README.md の「ホストの値」)'
        if ($HostFileExists) {
            "※ 手元のホストの値 ($HostFile) もある。dotfiles-private の win\hosts\ のファイルもあると、dotfiles apply は止まる (どちらを使うか決まらない)。dotfiles-private の値を使うなら、手元の host.toml を退ける"
        }
    } else {
        '初めての dotfiles apply は、runner の exe を GitHub の Release から落とす (github.com と release-assets.githubusercontent.com に届くこと)'
        "ホストの値は $HostFile (minimum の雛形を写したもの)。使う道具は [tools] に 1 行ずつ足す (書き方は dotfiles の win\README.md の「ホストの値」)"
    }
    if ($Stale -and $PullCommand) {
        "※ dotfiles の clone が古い ($(Format-CloneStaleness -Stale $Stale))。bootstrap は既にある clone を進めないので、頭の 1 行で進めてから読み込む"
    }
}

# gh auth login の引数。ブラウザーで認める。--git-protocol ssh は、gh に ~/.gitconfig の credential helper を書かせないため
# (https を選ぶと、書くかを聞いてくる)。ssh の鍵は作らない・上げない。一回限りのコードは gh がクリップボードに入れる (--clipboard。
# 手で写そうとして Ctrl+C を押すと、gh が止まる)。--scopes workflow は、.github/workflows/ を変える commit を push できるように
# (無いと GitHub が push を拒み、後から gh auth refresh -h github.com -s workflow で足すことになる)
function Get-GhLoginArguments {
    @('auth', 'login', '--hostname', 'github.com', '--web', '--clipboard', '--git-protocol', 'ssh', '--skip-ssh-key', '--scopes', 'workflow')
}

# 状態の表の 1 行。Kind は直すことの種類 ('' = 直すことが無い、missing = 入っていない・無い (流せば入れる・作る)、fix = 足りない
# (流せば足す)、upgrade = 固定した版より古い Git・gh (-Upgrade で上げる。runner の dotfiles apply の手順 bootstrap が流す)、manual = bootstrap では
# 直らない、blocker = 止める理由、notice = 知らせるだけ (⚠ を付けるが、終了コードと締めの行に数えない。古い clone))。Note は表の後ろに出す ※ の行
function New-BootstrapRow {
    param([string]$Label, [string]$Text, [string]$Kind, [string]$Note)
    [pscustomobject]@{ Label = $Label; Text = $Text; Kind = $Kind; Note = $Note }
}

# PowerShell 7 の行。入れ方を問わず、$script:PwshMinimumVersion より古くなければ揃っている (固定した版と比べず、pin も見ない。Microsoft
# Store が上げる MSIX もあるため)。PATH の外でだけ見つかったときは、runner と herdr が起こせないので直すことにする。
# 普段のアカウントが管理者でない PC (AccountAdmin が $false) は、入れるのが MSI で、MSIX でない pwsh (PATH のディレクトリ・MSI の置き場所) が
# 無ければ入っていないもの (流せば MSI を足す) にする (Test-PwshInstallNeeded)
function Get-PwshRow {
    param($Package, [bool]$AccountAdmin)
    $msiNote = '※ 普段のアカウントが管理者でない PC では、UAC で別の管理者のアカウントの資格情報を入れて昇格する。MSIX の PowerShell 7 は使う人ごとに登録されるので、昇格した側 (そのアカウント) では起こせず、Install-OpenSSH・Install-Sshd が自分を昇格し直せない。MSI はマシン単位に入り、どのアカウントからも起こせる (win/README.md の「PowerShell 7 の MSIX の限り」)'
    if (-not $Package.Exists) {
        if (-not $AccountAdmin) {
            return New-BootstrapRow $Package.Title "入っていない → $($Package.Target) を winget の MSI で入れる (管理者でない PC。マシン単位に入り、UAC で管理者の資格情報を入れる)" 'missing' $msiNote
        }
        return New-BootstrapRow $Package.Title "入っていない → $($Package.Target) を winget の MSIX で入れる (ユーザー単位。UAC は出ない)" 'missing' ''
    }
    $how = Format-PwshInstallKind -Kind $Package.Kind -Path $Package.Path
    if (Test-PwshInstallNeeded -Package $Package -AccountAdmin $AccountAdmin) {
        # 管理者でない PC で MSIX しか無い。古い・PATH の外でも、MSI を足せばマシンの PATH の MSI が先に当たる
        $found = "$($Package.Installed)"
        if (-not $found) { $found = '版が読めない' }
        return New-BootstrapRow $Package.Title "$found ($how) → 管理者でない PC なので、MSI の $($Package.Target) も入れる (UAC で管理者の資格情報を入れる)" 'missing' $msiNote
    }
    # 外してから流し直すときに入る形 (管理者の PC は MSIX、管理者でない PC は MSI)
    $reinstall = 'winget の MSIX'
    if (-not $AccountAdmin) { $reinstall = 'winget の MSI' }
    if (-not $Package.Installed) {
        return New-BootstrapRow $Package.Title "入っているが版が読めない ($how)" 'manual' "※ PowerShell 7 ($($Package.Path)) の版が読めない。--version で確かめる ($script:PwshMinimumVersion より古くなければ、入れ方は問わない)"
    }
    if (-not (Test-PwshVersionAccepted -Version $Package.Installed)) {
        return New-BootstrapRow $Package.Title "$($Package.Installed) ($how) → $script:PwshMinimumVersion より古い" 'manual' "※ PowerShell 7 ($($Package.Path)) が古い。入れた形のまま上げる (MSI は winget upgrade --id $($Package.PackageId) --exact --version $($Package.Target) --include-pinned --installer-type wix で、UAC が出る。Microsoft Store の MSIX は Store のライブラリで更新する) か、外してから流し直す ($reinstall で $($Package.Target) を入れる)"
    }
    if (-not $Package.OnPath) {
        return New-BootstrapRow $Package.Title "$($Package.Installed) ($how) → PATH に無い" 'manual' "※ PowerShell 7 ($($Package.Path)) のディレクトリが PATH に無い (runner と herdr は PATH の pwsh を起こす)。ユーザーの環境変数 Path に足す"
    }
    New-BootstrapRow $Package.Title "$($Package.Installed) ($how)" '' ''
}

# 状態から表の行を作る。状態の形は Get-BootstrapState (テストでは New-State) が返すもの。gh の行は gh を入れる形 (状態の Gh。-Gh・-Private) の
# ときだけ、Build Tools と rustup の行は Rust の道具を入れる形 (状態の Rust。-Rust・-Private) のときだけ出す (既定の形の表には出さず、終了コードにも数えない)
function Get-BootstrapRows {
    param($State)
    $withGh = [bool]($State.Private -or ($State.PSObject.Properties['Gh'] -and $State.Gh))
    $sacNote = '※ Smart App Control は、Windows セキュリティ → アプリとブラウザーの制御 → スマート アプリ コントロールの設定 でオフにする (Windows によっては、戻すのに再インストールが要る)'
    # SAC がオフでなくても止めない (ユーザーの決まり。最初の警告と、この行の ⚠ で知らせる)
    switch ($State.Sac) {
        'on' { New-BootstrapRow 'Smart App Control' 'オン → オフにする (runner の exe (配った exe も cargo の産物も) が止められて動かない)' 'manual' $sacNote }
        'eval' { New-BootstrapRow 'Smart App Control' '評価モード → オフにする (今は止めないが、いつオンに変わるか分からない)' 'manual' $sacNote }
        'off' { New-BootstrapRow 'Smart App Control' 'オフ' '' '' }
        default { New-BootstrapRow 'Smart App Control' 'この Windows には無い' '' '' }
    }
    if ($State.Elevated) {
        New-BootstrapRow '管理者の権限' '有り → 普通の (管理者でない) PowerShell で流し直す (clone と rustup が管理者の持ち物になる)' 'blocker' ''
    } else {
        New-BootstrapRow '管理者の権限' '無し (普通の PowerShell)' '' ''
    }
    if ($State.Arch -eq 'AMD64') {
        New-BootstrapRow 'CPU' 'x64' '' ''
    } else {
        New-BootstrapRow 'CPU' "$($State.Arch) → 対象外 (x64 だけ。Rust は MSVC の host $script:RustHost を使う)" 'blocker' ''
    }
    foreach ($p in @($State.Packages)) {
        if ((-not $withGh) -and ($p.Name -eq 'gh')) { continue }
        if ((-not $State.Rust) -and ($script:RustToolNames -contains $p.Name)) { continue }
        if ($p.Name -eq 'pwsh') {
            Get-PwshRow -Package $p -AccountAdmin ([bool]$State.AccountAdmin)
            continue
        }
        if (-not $p.Exists) {
            New-BootstrapRow $p.Title "入っていない → $($p.Target) を入れる" 'missing' ''
            continue
        }
        $hostText = ''
        if ($p.Name -eq 'rustup') {
            if ($p.DefaultHost) { $hostText = " (既定の host は $($p.DefaultHost))" } else { $hostText = ' (既定の host が読めない)' }
        }
        if (-not $p.Installed) {
            New-BootstrapRow $p.Title "入っているが版が読めない (固定した版は $($p.Target))" 'manual' "※ $($p.Title) の版が読めない。winget uninstall --id $($p.PackageId) の後に流し直すと、固定した版で入れ直す"
        } elseif ($p.Installed -cne $p.Target) {
            # 版を名指しした winget upgrade は、--include-pinned が無いと bootstrap が足した pin (Pinning) に止められる (0x8A150068)。
            # rustup は winget upgrade でも rustup-init が走るので、MSVC の host と toolchain を入れない引数をもう一度渡す
            $extra = ''
            if ($p.Name -eq 'rustup') { $extra = " --custom `"$(Get-RustupInitArgument)`"" }
            $upgradeCommand = "winget upgrade --id $($p.PackageId) --exact --version $($p.Target) --include-pinned$extra"
            if (Test-BootstrapUpgradable -Package $p) {
                # 古い Git・gh は -Upgrade で上げる (runner の dotfiles apply の手順 bootstrap が流す)
                New-BootstrapRow $p.Title "$($p.Installed) (固定した版は $($p.Target)) → 上げる (-Upgrade。dotfiles apply の手順 bootstrap が流す)" 'upgrade' "※ $($p.Title) を固定した版に上げるのは -Upgrade (dotfiles apply の手順 bootstrap が流す。UAC の確認が出る。$($p.Title) を使っているプロセスがあれば上げない)。手で上げるなら $upgradeCommand"
            } elseif ((Compare-BootstrapVersion -Installed $p.Installed -Target $p.Target) -eq 'newer') {
                New-BootstrapRow $p.Title "$($p.Installed) (固定した版は $($p.Target))" 'manual' "※ $($p.Title) は固定した版より新しい。bootstrap も runner も下げない。下げるなら winget uninstall --id $($p.PackageId) の後に流し直す (固定した版で入れ直す)"
            } else {
                New-BootstrapRow $p.Title "$($p.Installed) (固定した版は $($p.Target))" 'manual' "※ $($p.Title) を固定した版に揃えるのは bootstrap ではしない。上げるなら $upgradeCommand、下げるなら winget uninstall --id $($p.PackageId) の後に流し直す"
            }
        } else {
            New-BootstrapRow $p.Title "$($p.Installed)$hostText" '' ''
        }
        if (-not $p.Pinned) { New-BootstrapRow "$($p.Title) の pin" '無し → 足す (winget upgrade --all から外す)' 'fix' '' }
        $lacking = @($p.MissingComponents | Where-Object { $_ })
        if ($lacking.Count -gt 0) { New-BootstrapRow 'Build Tools の部品' "足りない: $($lacking -join '・') → Visual Studio Installer で足す (UAC)" 'fix' '' }
        if ($p.Name -eq 'rustup') {
            if (-not $p.SelfUpdateDisabled) { New-BootstrapRow 'rustup の自己更新' '有効 → 止める (rustup set auto-self-update disable)' 'fix' '' }
            if ("$($p.DefaultHost)" -ne $script:RustHost) {
                $current = "$($p.DefaultHost)"
                if (-not $current) { $current = '読めない' }
                New-BootstrapRow 'rustup の既定の host' "$current → $script:RustHost にする (rustup set default-host $script:RustHost)" 'fix' ''
            }
        }
    }
    # gh のログインは -Gh・-Private の形だけ (既定の形と -Rust だけは gh を使わない)
    if ($withGh) {
        if ($null -eq $State.GhLoggedIn) {
            New-BootstrapRow 'gh のログイン' 'gh を入れた後にログインする (ブラウザーで認める)' 'missing' ''
        } elseif (-not $State.GhLoggedIn) {
            New-BootstrapRow 'gh のログイン' 'していない → gh auth login で github.com にログインする (ブラウザーで認める)' 'fix' ''
        } else {
            New-BootstrapRow 'gh のログイン' 'github.com にログインしている' '' ''
        }
    }
    foreach ($r in @($State.Repos)) {
        switch ($r.State) {
            'missing' { New-BootstrapRow $r.Name "無い → $($r.Directory) に clone する" 'missing' '' }
            'unknown' { New-BootstrapRow $r.Name "$($r.Directory) はあるが、git が無いので確かめられない (Git for Windows を入れた後に確かめる)" 'missing' '' }
            'not-git' { New-BootstrapRow $r.Name "$($r.Directory) は git の repo ではない" 'manual' "※ $($r.Directory) を退けて (名前を変えるか消して) 流し直すと clone する" }
            'other-origin' { New-BootstrapRow $r.Name "origin が $($r.Origin) ($($r.Url) ではない)" 'manual' "※ $($r.Directory) は別の repo の clone。退けて流し直すと clone する" }
            'autocrlf' { New-BootstrapRow $r.Name "core.autocrlf が $($r.AutoCrlf) (false でないと、WSL が配ったものとバイト列がずれる)" 'manual' "※ $($r.Directory) を退けて流し直すと、core.autocrlf=false で clone し直す" }
            default {
                $stale = ''
                if ($r.PSObject.Properties['Stale']) { $stale = "$($r.Stale)" }
                if ($stale) {
                    New-BootstrapRow $r.Name "$($r.Directory) ($(Format-CloneStaleness -Stale $stale))" 'notice' "※ $($r.Name) の clone が古い。bootstrap は既にある clone を進めない (前に bootstrap を流した PC に残る)。dotfiles apply の前に進める (揃ったときに出す、次に打つコマンドの頭の 1 行)"
                } else {
                    New-BootstrapRow $r.Name $r.Directory '' ''
                }
            }
        }
    }
    # 手元のホストの値 (既定の形だけ。-Private はホストの値を dotfiles-private から引く)
    if ((-not $State.Private) -and $State.HostFile) {
        if ($State.HostFile.Exists) {
            New-BootstrapRow 'ホストの値 (手元)' $State.HostFile.Path '' ''
        } elseif ($State.HostFile.PrivateClone) {
            New-BootstrapRow 'ホストの値 (手元)' '写さない (dotfiles-private の clone がある。ホストの値はそこから引く)' '' ''
        } else {
            New-BootstrapRow 'ホストの値 (手元)' "無い → 雛形 (win\templates\host.minimum.toml) を $($State.HostFile.Path) に写す" 'missing' ''
        }
    }
}

# 最初に出す SAC の警告 (オフでなければ出す。bootstrap は止めずに続ける)。オフ・この Windows に無いときは何も返さない
function Format-SacWarning {
    param([string]$Sac)
    $where = '   オフにする場所: Windows セキュリティ → アプリとブラウザーの制御 → スマート アプリ コントロールの設定 (Windows によっては、戻すのに再インストールが要る)'
    switch ($Sac) {
        'on' {
            '⚠️ Smart App Control がオンになっている。runner の exe (配った exe も cargo の産物も) は止められて動かないので、Rust の runner を流す前にオフにする (bootstrap はこのまま続ける)'
            $where
        }
        'eval' {
            '⚠️ Smart App Control が評価モードになっている。いつオンに変わるか分からず、オンになると runner の exe (配った exe も cargo の産物も) が止められるので、オフにしておく (bootstrap はこのまま続ける)'
            $where
        }
    }
}

# 残った直すことが、-Upgrade で上げる古い Git・gh (upgrade) だけか (知らせるだけの notice は数えない)。そのとき引数なしの bootstrap は、終了コードは
# 1 のまま、次に打つコマンド (dotfiles apply。手順 bootstrap が上げる) も出す
function Test-BootstrapOnlyUpgradeLeft {
    param([object[]]$Rows)
    $kinds = @($Rows | Where-Object { $_.Kind -and ($_.Kind -ne 'notice') } | ForEach-Object { $_.Kind })
    ($kinds.Count -gt 0) -and (@($kinds | Where-Object { $_ -ne 'upgrade' }).Count -eq 0)
}

# 終了コード。直すことが無ければ 0、入っていない・無いものだけなら 3 (流せば揃う)、ほかは 1
function Get-BootstrapExitCode {
    param([object[]]$Rows)
    # notice (知らせるだけ。古い clone) は数えない
    $kinds = @($Rows | Where-Object { $_.Kind -and ($_.Kind -ne 'notice') } | ForEach-Object { $_.Kind })
    if ($kinds.Count -eq 0) { return 0 }
    if (@($kinds | Where-Object { $_ -ne 'missing' }).Count -eq 0) { return 3 }
    1
}

# 表の文字の行。直すことがある行だけ先頭に ⚠ を付け、ほかは 2 字下げる。※ の行は表の後ろにまとめる
function Format-BootstrapRows {
    param([object[]]$Rows)
    foreach ($r in $Rows) {
        $prefix = '  '
        if ($r.Kind) { $prefix = '⚠ ' }
        "$prefix$($r.Label) : $($r.Text)"
    }
    foreach ($r in $Rows) {
        if ($r.Note) { $r.Note }
    }
}

# 締めの行 (⚠️ で始めて ⚠️ で終える)。直すことが無ければ何も返さない。止める理由があれば、それだけを返す。
# 行は種類ごとに分ける (今の Install-*.ps1 の「入っていない → 入れる」と「揃っていない → 揃える」と同じ)。入っていない・無い (missing)
# だけなら終了コード 3、足りない・ずれている (fix。流せば直る)・-Upgrade で上げる古い Git・gh (upgrade)・bootstrap では直らない差 (manual) が
# あれば 1 なので、その行も並べる。「→」の後ろの字は、ほかの program が -Upgrade を流すか・人の直す差が残るかを決める印でもある (変えると、この
# ps1 の字を読んで確かめる runner の試験が落ちる)
function Format-BootstrapVerdict {
    param([object[]]$Rows)
    $kinds = @($Rows | Where-Object { $_.Kind } | ForEach-Object { $_.Kind })
    if ($kinds -contains 'blocker') {
        '⚠️ 止める理由があるので何も変えていない → ⚠ の行と ※ の手順で直してから流し直す ⚠️'
        return
    }
    if ($kinds -contains 'missing') { '⚠️ 入っていない・無いものがある → 引数なしで流すと揃える ⚠️' }
    if ($kinds -contains 'fix') { '⚠️ 足りないもの・ずれているものがある → 引数なしで流すと直す ⚠️' }
    if ($kinds -contains 'upgrade') { '⚠️ 固定した版より古いものがある → -Upgrade で上げる (dotfiles apply の手順 bootstrap が流す。UAC の確認が出る) ⚠️' }
    if ($kinds -contains 'manual') { '⚠️ bootstrap では直らない差がある → ※ の手順で直す ⚠️' }
}

# ---------------------------------------------------------------------------
# Windows に触る関数 (実機で -Check と本番を打って確かめる。テストでは偽物に差し替える)
# ---------------------------------------------------------------------------

function Test-WingetAvailable {
    [bool](Get-Command winget -ErrorAction SilentlyContinue)
}

# CPU。32 ビットの PowerShell でも OS の CPU を返す (AMD64・ARM64 など)
function Get-OsArchitecture {
    $a = $env:PROCESSOR_ARCHITEW6432
    if (-not $a) { $a = $env:PROCESSOR_ARCHITECTURE }
    "$a".ToUpperInvariant()
}

# 道具の置き場所。Git・gh は machine の scope の既定の置き場所 (GitRoot・GhRoot はその入れ先のディレクトリ。installer はこの下のファイルを入れ替える)、
# PowerShell 7 は MSI の既定の置き場所と MSIX の実行エイリアス (どちらも
# PATH の pwsh の後ろに見る。Get-PwshCandidates)、rustup は CARGO_HOME (無ければ %USERPROFILE%\.cargo) の下、vswhere と Visual Studio
# Installer は Program Files (x86) の下。手元のホストの値は %USERPROFILE%\.config\dotfiles\host.toml。
# 32 ビットの PowerShell では ProgramFiles が (x86) を指すので、64 ビットの方 (ProgramW6432) を先に見る
function Get-BootstrapPaths {
    $cargoHome = $env:CARGO_HOME
    if (-not $cargoHome) { $cargoHome = Join-Path $env:USERPROFILE '.cargo' }
    $rustupHome = $env:RUSTUP_HOME
    if (-not $rustupHome) { $rustupHome = Join-Path $env:USERPROFILE '.rustup' }
    $localAppData = $env:LOCALAPPDATA
    if (-not $localAppData) { $localAppData = Join-Path $env:USERPROFILE 'AppData\Local' }
    $programFiles = $env:ProgramW6432
    if (-not $programFiles) { $programFiles = $env:ProgramFiles }
    $programFilesX86 = ${env:ProgramFiles(x86)}
    if (-not $programFilesX86) { $programFilesX86 = $programFiles }
    $installer = Join-Path $programFilesX86 'Microsoft Visual Studio\Installer'
    [pscustomobject]@{
        Git            = Join-Path $programFiles 'Git\cmd\git.exe'
        Gh             = Join-Path $programFiles 'GitHub CLI\gh.exe'
        GitRoot        = Join-Path $programFiles 'Git'
        GhRoot         = Join-Path $programFiles 'GitHub CLI'
        Pwsh           = Join-Path $programFiles 'PowerShell\7\pwsh.exe'
        PwshAlias      = Join-Path $localAppData 'Microsoft\WindowsApps\pwsh.exe'
        Rustup         = Join-Path $cargoHome 'bin\rustup.exe'
        RustupSettings = Join-Path $rustupHome 'settings.toml'
        VsWhere        = Join-Path $installer 'vswhere.exe'
        VsSetup        = Join-Path $installer 'setup.exe'
        GhqRoot        = Join-Path $env:USERPROFILE 'ghq'
        HostFile       = Join-Path $env:USERPROFILE '.config\dotfiles\host.toml'
    }
}

# winget を打ち、出力の行 (進み具合の表示は除く) と終了コードを返す。winget は管へ UTF-8 で書くので、UTF-8 で読む (Invoke-Native -Utf8)。
# bootstrap は Windows PowerShell 5.1 の窓で流し、日本語の Windows のコンソールの既定は CP932 なので、そのまま読むと進み具合の帯 (█▒) が
# 「笆遺毎」に化けて除けず、日本語のメッセージ (取り消しの「…: 1602」も) も化ける
function Invoke-Winget {
    param([string[]]$Arguments)
    if ($env:DOTFILES_WINGET_CACHE_FILE -and (Test-Path -LiteralPath $env:DOTFILES_WINGET_CACHE_FILE -PathType Leaf)) {
        try {
            $cache = Get-Content -LiteralPath $env:DOTFILES_WINGET_CACHE_FILE -Raw -Encoding UTF8 | ConvertFrom-Json
            if (($Arguments.Count -ge 2) -and ($Arguments[0] -ceq 'pin') -and ($Arguments[1] -ceq 'list') -and ($null -ne $cache.PSObject.Properties['pins']) -and ($null -ne $cache.pins)) {
                $pins = $cache.pins
                return [pscustomobject]@{ ExitCode = [int]$pins.exitCode; Lines = @($pins.lines | ForEach-Object { "$_" }) }
            }
        } catch {
            # キャッシュが読めない・壊れているときは直接 winget を呼ぶ
        }
    }
    $r = Invoke-Native -FilePath 'winget' -Arguments $Arguments -Utf8
    [pscustomobject]@{ ExitCode = $r.ExitCode; Lines = @(Select-WingetOutputLines -Lines $r.Lines) }
}

# 昇格した winget で打つ (UAC の確認が 1 回出る。確認なしで昇格する設定の PC では出ない)。System32 の Windows PowerShell (同じユーザーが
# 差し替えられないもの) を Start-Process -Verb RunAs で昇格させ、Get-ElevatedWingetScript の本文を -EncodedCommand で渡す。昇格した側は
# 出力を一時ファイルに書き、winget の終了コードで終わる。こちらはその終了コードと、ファイルの行 (進み具合の表示は除く) を返す。UAC を断った・
# 起こせなかったときは、UAC で断ったなら終了コードを 1223 (ERROR_CANCELLED。取り消し)、ほか (UAC を出せない SSH の会話など) なら -1 にする
# (Get-ElevationFailureCode。Install-ClaudeDesktop.ps1 の Invoke-ElevatedWinget と同じ形で、取り消しと言うのは断ったときだけにした)。
# 待つのは昇格した PowerShell だけ (-Wait は付けず、handle を掴んで WaitForExit。5.1 の -Wait は子孫のプロセスまで待つ。Invoke-VsModify と同じ)。
# $NotAfter は昇格した側の期限 (Get-ElevatedWingetScript)
function Invoke-ElevatedWinget {
    param([string[]]$Arguments, [string]$NotAfter)
    $log = Join-Path ([IO.Path]::GetTempPath()) ('dotfiles-bootstrap-winget-{0}.log' -f [guid]::NewGuid().ToString('N'))
    $shell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
    $encoded = ConvertTo-EncodedCommand -Script (Get-ElevatedWingetScript -Arguments $Arguments -LogPath $log -NotAfter $NotAfter)
    try {
        $p = Start-Process -FilePath $shell -ArgumentList @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-EncodedCommand', $encoded) -Verb RunAs -WindowStyle Hidden -PassThru -ErrorAction Stop
        $null = $p.Handle
        $p.WaitForExit()
    } catch {
        return [pscustomobject]@{ ExitCode = (Get-ElevationFailureCode -Exception $_.Exception); Lines = @("UAC: $($_.Exception.Message)") }
    }
    $lines = @()
    if (Test-Path -LiteralPath $log) {
        $lines = @(Select-WingetOutputLines -Lines @(Get-Content -LiteralPath $log -Encoding UTF8))
        Remove-Item -LiteralPath $log -Force -ErrorAction SilentlyContinue
    }
    [pscustomobject]@{ ExitCode = $p.ExitCode; Lines = $lines }
}

# exe を打ち、出力の行と終了コードを返す。起動できなければ終了コード -1。-Utf8 は、UTF-8 で書く exe (winget・vswhere -utf8) の出力を
# 読むあいだだけ、コンソールの文字コードを UTF-8 にする (日本語の Windows の既定は CP932)。もう UTF-8 なら替えない。コンソールの無い host で
# 替えられなければ、替えずに読む
function Invoke-Native {
    param([string]$FilePath, [string[]]$Arguments, [switch]$Utf8)
    $ErrorActionPreference = 'Continue'
    $saved = $null
    if ($Utf8) {
        try {
            if ([Console]::OutputEncoding.CodePage -ne 65001) {
                $current = [Console]::OutputEncoding
                [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
                $saved = $current
            }
        } catch {
            $saved = $null
        }
    }
    try {
        $lines = @(& $FilePath @Arguments 2>&1 | ForEach-Object { "$_" })
        $code = $LASTEXITCODE
    } catch {
        $lines = @("$($_.Exception.Message)")
        $code = -1
    } finally {
        if ($null -ne $saved) {
            try { [Console]::OutputEncoding = $saved } catch { }
        }
    }
    [pscustomobject]@{ ExitCode = $code; Lines = $lines }
}

# rustup を打つ。cwd に rust-toolchain.toml があっても toolchain を入れさせない (RUSTUP_AUTO_INSTALL=0)。rustup 1.29.3 は
# --version・show でも、入っていない active toolchain を入れにいく (-Check は何も変えない・bootstrap は toolchain を入れない)。
# rustup はどれもこれで打つ
function Invoke-Rustup {
    param([string]$RustupPath, [string[]]$Arguments)
    $saved = $env:RUSTUP_AUTO_INSTALL
    $env:RUSTUP_AUTO_INSTALL = '0'
    try {
        Invoke-Native -FilePath $RustupPath -Arguments $Arguments
    } finally {
        $env:RUSTUP_AUTO_INSTALL = $saved
    }
}

# clone を流す。git にも Git Credential Manager にも対話のプロンプトを出させない (取れなければ落ちて、締めの行で知らせる)
function Invoke-GitClone {
    param([string]$GitPath, [string[]]$Arguments)
    $savedPrompt = $env:GIT_TERMINAL_PROMPT
    $savedGcm = $env:GCM_INTERACTIVE
    $env:GIT_TERMINAL_PROMPT = '0'
    $env:GCM_INTERACTIVE = 'never'
    try {
        Invoke-Native -FilePath $GitPath -Arguments $Arguments
    } finally {
        $env:GIT_TERMINAL_PROMPT = $savedPrompt
        $env:GCM_INTERACTIVE = $savedGcm
    }
}

# 動いているプロセスの表 (Id・ParentId・Name・Path)。パスは Get-Process の Path (読めないプロセスは $null。別のユーザー・昇格したプロセスなど)、
# 親は Win32_Process の ParentProcessId (読めなければ $null。親を辿れないだけで、使っているかは見られる)
function Get-RunningProcesses {
    $parents = @{}
    try {
        foreach ($c in @(Get-CimInstance -ClassName Win32_Process -Property ProcessId, ParentProcessId -ErrorAction Stop)) {
            $parents[[int]$c.ProcessId] = [int]$c.ParentProcessId
        }
    } catch {
        $parents = @{}
    }
    foreach ($p in @(Get-Process -ErrorAction SilentlyContinue)) {
        $path = $null
        try { $path = $p.Path } catch { $path = $null }
        $parent = $null
        if ($parents.ContainsKey([int]$p.Id)) { $parent = $parents[[int]$p.Id] }
        [pscustomobject]@{ Id = [int]$p.Id; ParentId = $parent; Name = $p.ProcessName; Path = $path }
    }
}

# この PowerShell のプロセスの PID (試験は差し替える)
function Get-CurrentProcessId { $PID }

# 今の時刻 (UTC。試験は差し替える)
function Get-UtcNow { [DateTime]::UtcNow }

# Windows の再起動を待つファイルの入れ替え (HKLM の Session Manager の PendingFileRenameOperations。管理者でなくても読める)。無い・読めなければ空
function Get-PendingRenameEntries {
    try {
        $item = Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name 'PendingFileRenameOperations' -ErrorAction Stop
        return @($item.PendingFileRenameOperations | Where-Object { $_ })
    } catch {
        return @()
    }
}

# 新しい窓の PATH (レジストリのマシン → ユーザーの Path を ; でつないだもの)
function Get-RegistryPathValue {
    (@([Environment]::GetEnvironmentVariable('Path', 'Machine'), [Environment]::GetEnvironmentVariable('Path', 'User')) | Where-Object { $_ }) -join ';'
}

# PATH をレジストリ (マシン → ユーザー) から読み直す。winget で入れた道具を、このプロセスと、ここから起こす git などから引けるように
function Update-ProcessPath {
    $env:Path = Get-RegistryPathValue
}

# 入っている Build Tools に部品を足す (Visual Studio Installer。UAC が出る)。終了コードを返す (3010 は再起動待ちで、足せている)。
# -Wait は使わない (5.1 の -Wait は子孫のプロセスまで待つ)。handle を先に掴んでから WaitForExit で setup.exe だけを待つ
function Invoke-VsModify {
    param([string]$VsSetup, [string]$InstallPath, [string[]]$Components)
    $argumentList = Get-VsModifyArgumentList -InstallPath $InstallPath -Components $Components
    try {
        $p = Start-Process -FilePath $VsSetup -ArgumentList $argumentList -Verb RunAs -PassThru
        $null = $p.Handle
        $p.WaitForExit()
        return $p.ExitCode
    } catch {
        Write-Host "Visual Studio Installer を起動できなかった (UAC を断った・見つからない): $($_.Exception.Message)"
        return -1
    }
}

# この PowerShell のプロセスだけ、Ctrl+C と Ctrl+Break を受け止めて何もしない (-Ignore $true) か、元に戻す (-Ignore $false)。
# kernel32 の SetConsoleCtrlHandler に handler を足す・外す (CTRL_C_EVENT = 0 と CTRL_BREAK_EVENT = 1 だけを受け止め、窓を閉じる・
# サインアウト・シャットダウンは既定の動きのまま)。Ctrl+C は同じコンソールのプロセスのどれにも届くので、足しておくと子の gh は
# 止まり、この script は止まらずに続きを流せる (足さないと、gh と一緒に script も黙って止まり、終了コードが 0 に見える)。
# 足せない・外せないとき (Add-Type が使えない Windows など) は $false
function Set-ConsoleBreakIgnored {
    param([bool]$Ignore)
    try {
        if (-not ('DotfilesBootstrap.ConsoleBreak' -as [type])) {
            # Windows PowerShell 5.1 の Add-Type は C# 5 で読むので、それより新しい書き方を使わない
            Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

namespace DotfilesBootstrap
{
    public static class ConsoleBreak
    {
        private delegate bool HandlerRoutine(uint ctrlType);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool SetConsoleCtrlHandler(HandlerRoutine handler, bool add);

        private static readonly HandlerRoutine Handler = IgnoreBreak;

        private static bool IgnoreBreak(uint ctrlType)
        {
            return ctrlType == 0 || ctrlType == 1;
        }

        public static bool Set(bool ignore)
        {
            return SetConsoleCtrlHandler(Handler, ignore);
        }
    }
}
'@
        }
        return [bool]([DotfilesBootstrap.ConsoleBreak]::Set($Ignore))
    } catch {
        return $false
    }
}

# gh auth login を、このコンソールで対話で流す (一回限りのコードが出て、ブラウザーで認める)。終了コードを返す。
# & で呼ぶと関数の出力として stdout を受けることになり、gh が端末でないと見て対話をやめうるので、Start-Process でコンソールをそのまま渡す。
# -Wait は使わない (5.1 の -Wait は子孫のプロセスまで待つので、gh が開いたブラウザーを閉じるまで返らない)。handle を先に掴んでから
# WaitForExit で gh だけを待つ (掴まないと、終わった後に ExitCode が読めない)。
# 待つあいだは Ctrl+C を受け止める (Set-ConsoleBreakIgnored)。押すと gh だけが止まり (0 以外の終了コード)、続きの読み直しと締めの表を流せる
function Invoke-GhLogin {
    param([string]$GhPath)
    $ignored = Set-ConsoleBreakIgnored -Ignore $true
    try {
        $p = Start-Process -FilePath $GhPath -ArgumentList ((Get-GhLoginArguments) -join ' ') -NoNewWindow -PassThru
        $null = $p.Handle
        $p.WaitForExit()
        return $p.ExitCode
    } catch {
        Write-Host "gh を起動できなかった: $($_.Exception.Message)"
        return -1
    } finally {
        if ($ignored) { $null = Set-ConsoleBreakIgnored -Ignore $false }
    }
}

# 雛形 (clone の win\templates\host.minimum.toml) を手元のホストの値に写す (親のディレクトリを作る)。copied (写した)・no-template (clone に
# 雛形が無い。古い clone)・failed (写せなかった) を返す
function Copy-HostTemplate {
    param([string]$Template, [string]$Destination)
    if (-not (Test-Path -LiteralPath $Template -PathType Leaf)) { return 'no-template' }
    try {
        $parent = Split-Path -Parent $Destination
        if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
        Copy-Item -LiteralPath $Template -Destination $Destination -ErrorAction Stop
        return 'copied'
    } catch {
        Write-Host "雛形を写せなかった ($Destination): $($_.Exception.Message)"
        return 'failed'
    }
}

# clone の置き場の親ディレクトリを作る (%USERPROFILE%\ghq\github.com\pollenjp)
function New-CloneParent {
    param([string]$Directory)
    $parent = Split-Path -Parent $Directory
    if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
}

# 管理者として動いているか (UAC で昇格したプロセス)
function Test-Elevated {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

# 普段のアカウントが管理者か。今のトークンのグループの SID (WindowsIdentity の Claims。UAC で権限を落としたトークンでも、BUILTIN\Administrators は
# deny-only のグループで入る) から決める (Test-AdministratorsSid)。読めなければ (Windows でない・例外) 管理者でないとみなす (MSI はどちらの PC
# でも動く)
function Test-AccountAdmin {
    $sids = @()
    try {
        $sids = @(Select-TokenGroupSids -Claims @([Security.Principal.WindowsIdentity]::GetCurrent().Claims))
    } catch {
        $sids = @()
    }
    Test-AdministratorsSid -Sids $sids
}

# Smart App Control の値を、レジストリと Defender から読む (どちらも管理者は要らない。読めなければ $null)
function Get-SmartAppControlRaw {
    $policy = $null
    try {
        $item = Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy' -Name 'VerifiedAndReputablePolicyState' -ErrorAction Stop
        $policy = $item.VerifiedAndReputablePolicyState
    } catch {
        $policy = $null
    }
    $defender = $null
    if ($null -eq $policy) {
        try {
            $mp = Get-MpComputerStatus -ErrorAction Stop
            $prop = $mp.PSObject.Properties['SmartAppControlState']
            if ($prop) { $defender = "$($prop.Value)" }
        } catch {
            $defender = $null
        }
    }
    [pscustomobject]@{ PolicyState = $policy; DefenderState = $defender }
}

# 今の Smart App Control の状態 (off・on・eval・unavailable)
function Get-BootstrapSac {
    $raw = Get-SmartAppControlRaw
    Get-SmartAppControlState -PolicyState $raw.PolicyState -DefenderState $raw.DefenderState
}

# vswhere で Build Tools を読む (JSON の文字列。vswhere が無い・落ちたら空)
function Read-VsWhere {
    param([string]$VsWhere)
    if (-not (Test-Path -LiteralPath $VsWhere -PathType Leaf)) { return '' }
    $r = Invoke-Native -FilePath $VsWhere -Arguments @('-products', 'Microsoft.VisualStudio.Product.BuildTools', '-format', 'json', '-include', 'packages', '-utf8') -Utf8
    if ($r.ExitCode -ne 0) { return '' }
    $r.Lines -join "`n"
}

# git の設定の値を 1 つ読む (無ければ空)。core.autocrlf は system の設定 (Git for Windows の既定は true) も込みで読む
function Get-GitConfigValue {
    param([string]$GitPath, [string]$Directory, [string]$Key)
    $r = Invoke-Native -FilePath $GitPath -Arguments @('-C', $Directory, 'config', '--get', $Key)
    if ($r.ExitCode -ne 0) { return '' }
    "$(@($r.Lines)[0])".Trim()
}

# origin の既定の branch の先頭の commit を、取得せずに読む (git ls-remote。clone の ref も作業ツリーも変えない)。dotfiles は public なので、
# github.com の credential helper を空にした資格情報なしの HTTPS で読み、プロンプトも出させない。遅い・つながらないときは 20 秒ほどで諦める
# (http.lowSpeedTime)。読めなければ空
function Get-RemoteHead {
    param([string]$GitPath, [string]$Url)
    $savedPrompt = $env:GIT_TERMINAL_PROMPT
    $savedGcm = $env:GCM_INTERACTIVE
    $env:GIT_TERMINAL_PROMPT = '0'
    $env:GCM_INTERACTIVE = 'never'
    try {
        $r = Invoke-Native -FilePath $GitPath -Arguments @('-c', 'credential.https://github.com.helper=', '-c', 'http.lowSpeedLimit=1', '-c', 'http.lowSpeedTime=20', 'ls-remote', $Url, 'HEAD')
    } finally {
        $env:GIT_TERMINAL_PROMPT = $savedPrompt
        $env:GCM_INTERACTIVE = $savedGcm
    }
    if ($r.ExitCode -ne 0) { return '' }
    $line = @($r.Lines | Where-Object { "$_" -match '^[0-9a-f]{40}\s+HEAD$' })
    if ($line.Count -eq 0) { return '' }
    ("$($line[0])" -split '\s+')[0]
}

# clone の HEAD がその commit を含むか (git merge-base --is-ancestor。commit が手元に無い・含まないなら $false)
function Test-HeadContains {
    param([string]$GitPath, [string]$Directory, [string]$Commit)
    (Invoke-Native -FilePath $GitPath -Arguments @('-C', $Directory, 'merge-base', '--is-ancestor', $Commit, 'HEAD')).ExitCode -eq 0
}

# clone の置き場の状態 (missing・unknown・not-git・other-origin・autocrlf・ok)。あるものには触らない。dotfiles の clone が ok なら、古いか
# (Stale。Get-CloneStaleness) も読む
function Get-RepoState {
    param($Target, [string]$GitPath, [bool]$HaveGit)
    $dir = $Target.Directory
    $state = 'ok'
    $origin = $null
    $crlf = $null
    if (-not (Test-Path -LiteralPath $dir)) {
        $state = 'missing'
    } elseif (-not $HaveGit) {
        $state = 'unknown'
    } elseif (-not (Test-Path -LiteralPath (Join-Path $dir '.git'))) {
        $state = 'not-git'
    } else {
        # origin は設定ファイルの値を読む (git remote get-url は insteadOf を当てた後の URL を返す)
        $origin = Get-GitConfigValue -GitPath $GitPath -Directory $dir -Key 'remote.origin.url'
        $crlf = Get-GitConfigValue -GitPath $GitPath -Directory $dir -Key 'core.autocrlf'
        $originOk = Test-RepoOrigin -Url $origin -Owner 'pollenjp' -Repo $Target.Name
        if ((-not $originOk) -and ($Target.Name -in @('agent-skills-private', 'claude-skills'))) {
            $altRepo = if ($Target.Name -eq 'agent-skills-private') { 'claude-skills' } else { 'agent-skills-private' }
            $originOk = Test-RepoOrigin -Url $origin -Owner 'pollenjp' -Repo $altRepo
        }
        if (-not $originOk) {
            $state = 'other-origin'
        } elseif ($crlf -in @('true', 'yes', 'on', '1')) {
            # 取り出すときに LF を CRLF にするのは true だけ (input は取り出しを変えない。空は git の既定の false)
            $state = 'autocrlf'
        }
    }
    $stale = ''
    $selfUpdate = $false
    if (($state -eq 'ok') -and ($Target.Name -eq 'dotfiles')) {
        $launcher = Test-Path -LiteralPath (Join-Path $dir $script:DotfilesLauncher) -PathType Leaf
        $selfUpdate = Test-Path -LiteralPath (Join-Path $dir $script:DotfilesSelfUpdate) -PathType Leaf
        $remote = ''
        $has = $null
        if ($launcher) {
            $remote = Get-RemoteHead -GitPath $GitPath -Url $script:DotfilesPublicUrl
            if ($remote) { $has = Test-HeadContains -GitPath $GitPath -Directory $dir -Commit $remote }
        }
        $stale = Get-CloneStaleness -LauncherExists $launcher -RemoteHead $remote -HasRemoteHead $has
    }
    [pscustomobject]@{ Name = $Target.Name; Url = $Target.Url; Directory = $dir; State = $state; Origin = $origin; AutoCrlf = $crlf; Stale = $stale; SelfUpdate = $selfUpdate }
}

# 道具 1 つの状態を読む (何も変えない。管理者は要らない)。入っているか・入っている版・pin (PowerShell 7 は見ない) と、道具ごとのもの (PowerShell 7 の
# 見つかった所と入れ方、Build Tools の置き場所と足りないもの、rustup の自己更新と既定の host)
function Get-PackageState {
    param($Package, $Paths)
    $p = $Package
    $exists = $false
    $installed = $null
    $installPath = $null
    $lacking = @()
    $selfUpdateDisabled = $true
    $defaultHost = $null
    $foundPath = $null
    $onPath = $false
    $kind = $null
    $nonMsix = $false
    switch ($p.Name) {
        'git' {
            $exists = Test-Path -LiteralPath $Paths.Git -PathType Leaf
            if ($exists) { $installed = Get-GitVersionFromOutput -Lines (Invoke-Native -FilePath $Paths.Git -Arguments @('--version')).Lines }
        }
        'gh' {
            $exists = Test-Path -LiteralPath $Paths.Gh -PathType Leaf
            if ($exists) { $installed = Get-GhVersionFromOutput -Lines (Invoke-Native -FilePath $Paths.Gh -Arguments @('--version')).Lines }
        }
        'pwsh' {
            # 入れ方を問わず、新しい窓の PATH で先に当たる pwsh を読む (PATH に無ければ、MSI の置き場所・MSIX の実行エイリアス)。
            # 後ろの候補も見て、MSIX でない pwsh (PATH のほかの形・MSI) があるかを控える (管理者でない PC は、無ければ MSI を足す)
            foreach ($c in @(Get-PwshCandidates -PathValue (Get-RegistryPathValue) -MsiPath $Paths.Pwsh -AliasPath $Paths.PwshAlias)) {
                if (-not (Test-Path -LiteralPath $c.Path -PathType Leaf)) { continue }
                $candidateKind = Get-PwshInstallKind -Path $c.Path -MsiPath $Paths.Pwsh
                if (-not $exists) {
                    $exists = $true
                    $foundPath = $c.Path
                    $onPath = $c.OnPath
                    $kind = $candidateKind
                    $installed = Get-PwshVersionFromOutput -Lines (Invoke-Native -FilePath $c.Path -Arguments @('--version')).Lines
                }
                if ($candidateKind -ne 'msix') {
                    $nonMsix = $true
                    break
                }
            }
        }
        'vs-buildtools' {
            $instance = Get-VsBuildToolsInstance -Json (Read-VsWhere -VsWhere $Paths.VsWhere) -Major 17
            if ($instance) {
                $exists = $true
                $installed = $instance.Version
                $installPath = $instance.Path
                $lacking = @(Get-VsMissingComponents -Installed $instance.Packages)
            }
        }
        'rustup' {
            $exists = Test-Path -LiteralPath $Paths.Rustup -PathType Leaf
            if ($exists) {
                $installed = Get-RustupVersionFromOutput -Lines (Invoke-Rustup -RustupPath $Paths.Rustup -Arguments @('--version')).Lines
                $settings = $null
                if (Test-Path -LiteralPath $Paths.RustupSettings -PathType Leaf) { $settings = Get-Content -LiteralPath $Paths.RustupSettings -Raw }
                $selfUpdateDisabled = Test-RustupSelfUpdateDisabled -SettingsText $settings
                # 既定の host は、rustup が今使う値 (rustup show の Default host) を読む
                $defaultHost = Get-RustupDefaultHost -Lines (Invoke-Rustup -RustupPath $Paths.Rustup -Arguments @('show')).Lines
            }
        }
    }
    # PowerShell 7 の pin は見ない (入れ方を問わず認める。bootstrap が入れたときだけ、入れた直後に足す)
    $pinned = $false
    if ($exists -and ($p.Name -ne 'pwsh')) {
        $pins = Invoke-Winget -Arguments @('pin', 'list', '--id', $p.PackageId, '--exact', '--accept-source-agreements', '--disable-interactivity')
        $pinned = Test-WingetPinned -Lines $pins.Lines -PackageId $p.PackageId
    }
    [pscustomobject]@{
        Name = $p.Name; Title = $p.Title; PackageId = $p.PackageId; Target = $p.Version; Exists = [bool]$exists; Installed = $installed
        Pinned = $pinned; InstallPath = $installPath; MissingComponents = $lacking; SelfUpdateDisabled = [bool]$selfUpdateDisabled
        DefaultHost = $defaultHost; Path = $foundPath; OnPath = [bool]$onPath; Kind = $kind; NonMsix = [bool]$nonMsix
    }
}

# 今の状態を読む (何も変えない。管理者は要らない)。-Gh・-Private なら gh のログインを、-Private 以外は手元のホストの値を読む。読む道具は Packages の
# ものだけ (既定の形は gh・Build Tools・rustup を読まない)。状態の Gh は gh を入れる形か (-Gh か -Private)、Rust は Rust の道具を入れる形か (-Rust か -Private)。
# AccountAdmin は普段のアカウントが管理者か (Test-AccountAdmin で 1 回読んだもの。状態に持たせ、PowerShell 7 の行を決める)
function Get-BootstrapState {
    param([object[]]$Packages, $Paths, [string]$Arch, [switch]$Private, [switch]$Gh, [switch]$Rust, [bool]$AccountAdmin)
    $states = foreach ($p in $Packages) { Get-PackageState -Package $p -Paths $Paths }
    $states = @($states)
    $git = @($states | Where-Object { $_.Name -eq 'git' })[0]
    # gh のログインは -Gh・-Private の形だけ読む。gh が無ければ $null (入れた後にログインする)。gh auth status は token を GitHub に確かめる
    # (0 = ログインしている)
    $withGh = [bool]($Private -or $Gh)
    $loggedIn = $null
    if ($withGh) {
        $ghPkg = @($states | Where-Object { $_.Name -eq 'gh' })[0]
        if ($ghPkg.Exists) { $loggedIn = ((Invoke-Native -FilePath $Paths.Gh -Arguments @('auth', 'status', '--hostname', 'github.com')).ExitCode -eq 0) }
    }
    # 手元のホストの値と、dotfiles-private の clone があるか (-Private 以外は、どちらも無ければ雛形を写す。-Private は、手元の値があれば締めで知らせる)
    $hostFile = [pscustomobject]@{
        Path         = $Paths.HostFile
        Exists       = [bool](Test-Path -LiteralPath $Paths.HostFile)
        PrivateClone = [bool](Test-Path -LiteralPath (Join-Path $Paths.GhqRoot 'github.com\pollenjp\dotfiles-private'))
    }
    $repos = foreach ($t in @(Get-RepoTargets -GhqRoot $Paths.GhqRoot -Private:$Private)) { Get-RepoState -Target $t -GitPath $Paths.Git -HaveGit $git.Exists }
    [pscustomobject]@{
        Elevated     = [bool](Test-Elevated)
        AccountAdmin = [bool]$AccountAdmin
        Arch         = $Arch
        Sac          = Get-BootstrapSac
        Private      = [bool]$Private
        Gh           = $withGh
        Rust         = [bool]($Private -or $Rust)
        Packages     = $states
        GhLoggedIn   = $loggedIn
        Repos        = @($repos)
        HostFile     = $hostFile
    }
}

# 状態の表を出す。直すことがある行 (⚠) は黄色にする
function Write-BootstrapRows {
    param([object[]]$Rows)
    foreach ($line in @(Format-BootstrapRows -Rows $Rows)) {
        if ($line.StartsWith('⚠')) { Write-Host $line -ForegroundColor Yellow } else { Write-Host $line }
    }
}

# 締めの行を黄色で出す。直すことが無ければ何も出さない
function Write-BootstrapVerdict {
    param([object[]]$Rows)
    foreach ($line in @(Format-BootstrapVerdict -Rows $Rows)) { Write-Host $line -ForegroundColor Yellow }
}

# winget の出力の終わりの数行を字下げして出す
function Write-Tail {
    param([string[]]$Lines)
    $Lines | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
}

# 揃え終えたときの、次に打つコマンドを出す (dotfiles の clone の場所と、手元のホストの値は状態から引く)
function Write-BootstrapNextSteps {
    param($State)
    $dotfiles = @($State.Repos | Where-Object { $_.Name -eq 'dotfiles' })[0]
    $pull = ''
    if ($dotfiles.Stale) { $pull = Format-ClonePullCommand -DotfilesDir $dotfiles.Directory -SelfUpdateExists $dotfiles.SelfUpdate }
    foreach ($line in @(Format-BootstrapNextSteps -DotfilesDir $dotfiles.Directory -Private:$State.Private -HostFile $State.HostFile.Path -HostFileExists $State.HostFile.Exists -Stale $dotfiles.Stale -PullCommand $pull)) {
        Write-Host $line
    }
}

function Invoke-InstallBootstrap {
    param([string]$GitVersion, [string]$GhVersion, [string]$PwshVersion, [string]$VsBuildToolsVersion, [string]$RustupVersion, [switch]$Gh, [switch]$Rust, [switch]$Private, [switch]$Check)
    # 最初に SAC を確かめ、オフでなければ警告して続ける (止めない。オフにするのはユーザー)
    $sacWarning = @(Format-SacWarning -Sac (Get-BootstrapSac))
    if ($sacWarning.Count -gt 0) {
        foreach ($line in $sacWarning) { Write-Host $line -ForegroundColor Yellow }
        Write-Host ''
    }
    if (-not (Test-WingetAvailable)) {
        Write-Host 'winget が見つからない。Microsoft Store の「アプリ インストーラー」を入れる (更新する) と使えるようになる'
        return 2
    }
    $arch = Get-OsArchitecture
    # 普段のアカウントが管理者か (1 回だけ読む)。PowerShell 7 の入れ方 (管理者の PC は MSIX、管理者でない PC は MSI) と表の行を決める
    $accountAdmin = [bool](Test-AccountAdmin)
    $withGh = [bool]($Private -or $Gh)
    $packages = @(Get-BootstrapPackages -GitVersion $GitVersion -GhVersion $GhVersion -PwshVersion $PwshVersion -VsBuildToolsVersion $VsBuildToolsVersion -RustupVersion $RustupVersion -Private:$Private -Gh:$Gh -Rust:$Rust -AccountAdmin $accountAdmin)
    $paths = Get-BootstrapPaths
    if ($Private) {
        Write-Host 'Windows の bootstrap (dotfiles の win/bootstrap/Install-Bootstrap.ps1 -Private。gh で github.com にログインし、dotfiles・dotfiles-private・claude-skills と、public な agent-skills を clone する)'
    } elseif ($Gh -and $Rust) {
        Write-Host 'Windows の bootstrap (dotfiles の win/bootstrap/Install-Bootstrap.ps1 -Gh -Rust。gh で github.com にログインし、public な dotfiles と agent-skills だけを clone し、runner を手元で build する Visual Studio Build Tools と rustup も入れる。pollenjp の private な repo も使う PC は -Private)'
    } elseif ($Gh) {
        Write-Host 'Windows の bootstrap (dotfiles の win/bootstrap/Install-Bootstrap.ps1 -Gh。gh で github.com にログインし、public な dotfiles と agent-skills だけを clone する。pollenjp の private な repo も使う PC は -Private)'
    } elseif ($Rust) {
        Write-Host 'Windows の bootstrap (dotfiles の win/bootstrap/Install-Bootstrap.ps1 -Rust。gh を使わず、public な dotfiles と agent-skills だけを clone し、runner を手元で build する Visual Studio Build Tools と rustup も入れる。gh だけ使う PC は -Gh、pollenjp の private な repo も使う PC は -Private)'
    } else {
        Write-Host 'Windows の bootstrap (dotfiles の win/bootstrap/Install-Bootstrap.ps1。gh を使わず、public な dotfiles と agent-skills だけを clone する。gh だけ使う PC は -Gh、pollenjp の private な repo も使う PC は -Private)'
    }

    $state = Get-BootstrapState -Packages $packages -Paths $paths -Arch $arch -Private:$Private -Gh:$Gh -Rust:$Rust -AccountAdmin $accountAdmin
    $rows = @(Get-BootstrapRows -State $state)
    Write-BootstrapRows -Rows $rows
    $code = Get-BootstrapExitCode -Rows $rows

    # -Check は何も変えない
    if ($Check) {
        if ($code -eq 0) { Write-Host '揃っている' }
        Write-BootstrapVerdict -Rows $rows
        return $code
    }
    if ($code -eq 0) {
        Write-Host '揃っている。何もしない'
        Write-BootstrapNextSteps -State $state
        return 0
    }
    # 止める理由 (管理者の PowerShell・x64 でない CPU) があれば、何も変えない
    if (@($rows | Where-Object { $_.Kind -eq 'blocker' }).Count -gt 0) {
        Write-BootstrapVerdict -Rows $rows
        return 1
    }

    # 1. 入っていない道具を、固定した版で入れる (入れた順に PATH を読み直す)。PowerShell 7 は、管理者でない PC で MSIX しか無ければ MSI も入れる
    foreach ($p in $packages) {
        $s = @($state.Packages | Where-Object { $_.Name -eq $p.Name })[0]
        if ($p.Name -eq 'pwsh') {
            if (-not (Test-PwshInstallNeeded -Package $s -AccountAdmin $accountAdmin)) { continue }
        } elseif ($s.Exists) {
            continue
        }
        $extra = @($p.Args)
        # MSIX しか無い管理者でない PC で MSI を足すときは、入っている MSIX に引かれて upgrade に替わらないよう、直に入れる
        if (($p.Name -eq 'pwsh') -and (Test-PwshForceInstall -Package $s -AccountAdmin $accountAdmin)) { $extra += '--force' }
        $arguments = @(Get-WingetInstallArguments -PackageId $p.PackageId -Version $p.Version -Silent $p.Silent -Extra $extra)
        Write-Host ''
        Write-Host "winget $($arguments -join ' ')"
        if ($p.Name -eq 'vs-buildtools') { Write-Host '  (Build Tools は数 GB を落として入れるので、10 分以上かかることがある。UAC と進み具合の窓が出る)' }
        if (($p.Name -eq 'pwsh') -and (-not $accountAdmin)) { Write-Host '  (管理者でない PC なので、PowerShell 7 は MSI (マシン単位) で入れる。UAC で管理者の資格情報を入れる)' }
        $result = Invoke-Winget -Arguments $arguments
        # 入れたての Windows 11 の winget (v1.11.510) は、昇格していないと machine の scope の source を開けずに落ちる (0x80070005)。Git
        # (machine の scope) だけ、同じ引数を昇格した winget で打ち直す。今動いている PC (新しい winget) は普通に入るので、昇格しない
        if ($p.RetryElevated -and (Test-WingetAccessDenied -ExitCode $result.ExitCode -Lines $result.Lines)) {
            Write-Tail -Lines $result.Lines
            Write-Host ('昇格していない winget が machine の scope を読めなかった (終了コード 0x{0:X8})。昇格した winget で入れ直す (UAC の確認が 1 回出る。出たら「はい」を押す。昇格した側の進み具合は出ず、終わるまで数分かかることがある)' -f $result.ExitCode)
            $result = Invoke-ElevatedWinget -Arguments $arguments
            # UAC で別の管理者のアカウントに昇格し、そのアカウントに winget が無かった: そのアカウントと登録の手を出す
            $missing = @($result.Lines | Where-Object { "$_" -match '^winget が見つからない \(昇格した側のアカウント: (.*)\)$' })
            if ($missing.Count -gt 0) {
                $account = $missing[0] -replace '^winget が見つからない \(昇格した側のアカウント: (.*)\)$', '$1'
                foreach ($line in @(Format-WingetMissingNote -Account $account)) { Write-Host "  $line" -ForegroundColor Yellow }
                $result = [pscustomobject]@{ ExitCode = $result.ExitCode; Lines = @($result.Lines | Where-Object { "$_" -notin $missing }) }
            }
        }
        Write-Tail -Lines $result.Lines
        if ($result.ExitCode -ne 0) {
            # 再起動待ち (Build Tools の 3010 など) でも 0 以外で返る。入ったかは読み直して決める
            Write-Host ('winget が 0 以外で終わった (終了コード 0x{0:X8})。入ったかは読み直して確かめる' -f $result.ExitCode)
            if (Test-WingetCancelled -ExitCode $result.ExitCode -Lines $result.Lines) {
                Write-Host "$($p.Title) のインストーラーが取り消された (UAC で「はい」を押さなかった・窓を閉じた)。流し直すと、もう一度入れる" -ForegroundColor Yellow
            }
        }
        # PowerShell 7 は、入れたときだけ固定した版の線に留める pin (gating) を足す (MSIX も MSI も。ほかの形で入っていた PowerShell 7 には
        # 足さない。線の中の新しい版は winget upgrade --all でも Microsoft Store でも上がってよい)。MSIX と MSI が並んで入っていても、--id を
        # 渡した pin add は入っているものを探さず、available の package (ID と source) に付けるので、1 つに決められずに落ちることは無い
        # (winget-cli の PinCommand.cpp)
        if (($p.Name -eq 'pwsh') -and ($result.ExitCode -eq 0)) {
            $pinVersion = Get-PwshPinVersion -Version $p.Version
            if ($pinVersion) {
                $pin = Invoke-Winget -Arguments (Get-WingetPinAddArguments -PackageId $p.PackageId -Version $pinVersion)
                if ($pin.ExitCode -eq 0) { Write-Host "$($p.Title): winget pin を足した ($pinVersion に留める。winget upgrade --all は 7.7 へ上げない)" }
                else { Write-Host ('{0}: winget pin add が失敗した (終了コード 0x{1:X8})' -f $p.Title, $pin.ExitCode) }
            }
        }
        Update-ProcessPath
    }

    # 2. 読み直して、入っている道具に pin・Build Tools の足りないもの・rustup の自己更新の止めと既定の host を足す (PowerShell 7 の pin は
    # 1 で入れたときだけ)。gh に触るのは -Gh・-Private のときだけ、Build Tools と rustup に触るのは -Rust・-Private のときだけ
    $state = Get-BootstrapState -Packages $packages -Paths $paths -Arch $arch -Private:$Private -Gh:$Gh -Rust:$Rust -AccountAdmin $accountAdmin
    $stateWithGh = [bool]($state.Private -or ($state.PSObject.Properties['Gh'] -and $state.Gh))
    foreach ($s in @($state.Packages)) {
        if (-not $s.Exists) { continue }
        if ((-not $stateWithGh) -and ($s.Name -eq 'gh')) { continue }
        if ((-not $state.Rust) -and ($script:RustToolNames -contains $s.Name)) { continue }
        if ((-not $s.Pinned) -and ($s.Name -ne 'pwsh')) {
            $pin = Invoke-Winget -Arguments (Get-WingetPinAddArguments -PackageId $s.PackageId)
            if ($pin.ExitCode -eq 0) { Write-Host "$($s.Title): winget pin を足した (winget upgrade --all から外れる)" }
            else { Write-Host ('{0}: winget pin add が失敗した (終了コード 0x{1:X8})' -f $s.Title, $pin.ExitCode) }
        }
        $lacking = @($s.MissingComponents | Where-Object { $_ })
        if ($lacking.Count -gt 0) {
            Write-Host "Build Tools に足りないものを足す (Visual Studio Installer。UAC と進み具合の窓が出る): $($lacking -join ' ')"
            $vs = Invoke-VsModify -VsSetup $paths.VsSetup -InstallPath $s.InstallPath -Components $lacking
            if (($vs -ne 0) -and ($vs -ne 3010)) { Write-Host "Visual Studio Installer が失敗した (終了コード $vs)" }
        }
        if ($s.Name -ne 'rustup') { continue }
        if (-not $s.SelfUpdateDisabled) {
            $r = Invoke-Rustup -RustupPath $paths.Rustup -Arguments @('set', 'auto-self-update', 'disable')
            if ($r.ExitCode -eq 0) { Write-Host 'rustup: 自己更新を止めた (rustup update が rustup 自身を上げない)' }
            else { Write-Host "rustup: 自己更新を止められなかった (終了コード $($r.ExitCode))" }
        }
        if ("$($s.DefaultHost)" -ne $script:RustHost) {
            $r = Invoke-Rustup -RustupPath $paths.Rustup -Arguments @('set', 'default-host', $script:RustHost)
            if ($r.ExitCode -eq 0) { Write-Host "rustup: 既定の host を $script:RustHost にした" }
            else { Write-Host "rustup: 既定の host を変えられなかった (終了コード $($r.ExitCode))" }
        }
    }

    # 3. (-Gh・-Private だけ) gh が github.com にログインしていなければ、ログインする (ブラウザーで認める)。したら読み直す。
    # 途中で止めても (Ctrl+C)、ここで止まらずに読み直しと締めの表まで流し、終了コード 1 で終える
    if ($withGh) {
        $ghPkg = @($state.Packages | Where-Object { $_.Name -eq 'gh' })[0]
        if ($ghPkg.Exists -and ($state.GhLoggedIn -eq $false)) {
            Write-Host ''
            Write-Host 'gh を github.com にログインさせる。一回限りのコードはクリップボードに入るので、Enter で開いたブラウザーに貼り付けて認める (Ctrl+C は押さない。gh が止まる)'
            $login = Invoke-GhLogin -GhPath $paths.Gh
            if ($login -ne 0) {
                if ($Private) {
                    Write-Host ('gh のログインが終わらなかった (止めた・失敗した。終了コード 0x{0:X8})。clone はしない。流し直すと、ログインからやり直す' -f $login) -ForegroundColor Yellow
                } else {
                    Write-Host ('gh のログインが終わらなかった (止めた・失敗した。終了コード 0x{0:X8})。流し直すと、ログインからやり直す' -f $login) -ForegroundColor Yellow
                }
            }
            $state = Get-BootstrapState -Packages $packages -Paths $paths -Arch $arch -Private:$Private -Gh:$Gh -Rust:$Rust -AccountAdmin $accountAdmin
        }
    }

    # 4. 無い repo を clone する。-Private は gh の資格情報で HTTPS を通し (origin は ssh の URL のまま)、既定の形と public な agent-skills は
    # 資格情報なしの HTTPS で
    $missingRepos = @($state.Repos | Where-Object { $_.State -eq 'missing' })
    if ($missingRepos.Count -gt 0) {
        $git = @($state.Packages | Where-Object { $_.Name -eq 'git' })[0]
        $ready = $git.Exists
        if ($Private) {
            $ghPkg = @($state.Packages | Where-Object { $_.Name -eq 'gh' })[0]
            $ready = $git.Exists -and $ghPkg.Exists -and ($state.GhLoggedIn -eq $true)
        }
        if (-not $ready) {
            Write-Host ''
            if ($Private) {
                Write-Host 'Git for Windows か gh が入っていない・gh が github.com にログインしていないので、clone しない'
            } else {
                Write-Host 'Git for Windows が入っていないので、clone しない'
            }
        } else {
            foreach ($r in $missingRepos) {
                New-CloneParent -Directory $r.Directory
                Write-Host ''
                $cloned = $false
                if ($Private -and ($r.Name -eq 'claude-skills')) {
                    # 新規 -Private clone 時は新名 agent-skills-private を先に試し、まだ GitHub に無ければ claude-skills に fallback する
                    $newDir = "$($paths.GhqRoot.TrimEnd('\'))\github.com\pollenjp\agent-skills-private"
                    $newUrl = 'git@github.com:pollenjp/agent-skills-private.git'
                    Write-Host "clone: $newUrl → $newDir"
                    $tryArgs = @(Get-GitCloneArguments -GhPath $paths.Gh -Url $newUrl -Directory $newDir)
                    $tryResult = Invoke-GitClone -GitPath $paths.Git -Arguments $tryArgs
                    if ($tryResult.ExitCode -eq 0) {
                        $cloned = $true
                    } else {
                        if (Test-Path -LiteralPath $newDir) { Remove-Item -LiteralPath $newDir -Recurse -Force -ErrorAction SilentlyContinue }
                        Write-Host "agent-skills-private の clone に失敗したため claude-skills に fallback する"
                    }
                }
                if (-not $cloned) {
                    Write-Host "clone: $($r.Url) → $($r.Directory)"
                    $withGhCredential = $Private -and ($r.Name -ne $script:AgentSkillsName)
                    if ($withGhCredential) {
                        $cloneArgs = @(Get-GitCloneArguments -GhPath $paths.Gh -Url $r.Url -Directory $r.Directory)
                    } else {
                        $cloneArgs = @(Get-GitAnonymousCloneArguments -Url $r.Url -Directory $r.Directory)
                    }
                    $result = Invoke-GitClone -GitPath $paths.Git -Arguments $cloneArgs
                    if ($result.ExitCode -ne 0) {
                        Write-Tail -Lines $result.Lines
                        if ($withGhCredential) {
                            Write-Host "clone が失敗した (終了コード $($result.ExitCode))。gh auth status で、この repo を読めるアカウントか確かめる"
                        } else {
                            Write-Host "clone が失敗した (終了コード $($result.ExitCode))。github.com につながるか確かめる (プロキシの内側なら、git の http.proxy)"
                        }
                    }
                }
            }
        }
    }

    # 5. (-Private 以外) 手元のホストの値が無く、dotfiles-private の clone も無ければ、clone の雛形を写す (あれば上書きしない)
    if (-not $Private) {
        $state = Get-BootstrapState -Packages $packages -Paths $paths -Arch $arch -Private:$Private -Gh:$Gh -Rust:$Rust -AccountAdmin $accountAdmin
        $dotfiles = @($state.Repos | Where-Object { $_.Name -eq 'dotfiles' })[0]
        if ((-not $state.HostFile.Exists) -and (-not $state.HostFile.PrivateClone) -and ($dotfiles.State -eq 'ok')) {
            $template = "$($dotfiles.Directory.TrimEnd('\'))\win\templates\host.minimum.toml"
            Write-Host ''
            switch (Copy-HostTemplate -Template $template -Destination $state.HostFile.Path) {
                'copied' { Write-Host "ホストの値の雛形を写した: $template → $($state.HostFile.Path) (設定グループ minimum。使う道具は [tools] に足す)" }
                'no-template' { Write-Host "dotfiles の clone に雛形が無い ($template)。clone が古いなら進めてから流し直す" -ForegroundColor Yellow }
            }
        }
    }

    # 揃ったかを読み直して確かめる
    Write-Host ''
    $after = Get-BootstrapState -Packages $packages -Paths $paths -Arch $arch -Private:$Private -Gh:$Gh -Rust:$Rust -AccountAdmin $accountAdmin
    $rows = @(Get-BootstrapRows -State $after)
    Write-BootstrapRows -Rows $rows
    if ((Get-BootstrapExitCode -Rows $rows) -eq 0) {
        Write-Host '揃った'
        Write-BootstrapNextSteps -State $after
        return 0
    }
    Write-BootstrapVerdict -Rows $rows
    # 残ったのが古い Git・gh だけなら、dotfiles apply (手順 bootstrap) が上げるので、その起こし方も出す
    if (Test-BootstrapOnlyUpgradeLeft -Rows $rows) { Write-BootstrapNextSteps -State $after }
    return 1
}

# -Upgrade: 入っている Git for Windows (と -Gh・-Private では GitHub CLI) が固定した版より古ければ、固定した版に上げる (頭の「-Upgrade」)。
# 道具ごとに: 状態を読み、古くなければ行を出して次へ。入れ先の下の exe から動いているプロセスがあれば上げずに並べ、前の道具で UAC を断った・
# 待ちきれなかった・出せなかった・昇格した側に winget が無かったなら試さない。UAC の確認の期限 ($script:UpgradeUacSeconds) を過ぎていれば聞かない。
# ほかは昇格した winget で upgrade を打ち (UAC の確認が 1 回出る)、読み直して結果を決め、上げる前にあった pin が無くなっていれば足し直す。終わりに
# 道具ごとの結果の行と締めの行を出す。終了コードは 0 = どれも上げた・上げるものが無い、1 = ほかに直すことがある、2 = winget が無い
function Invoke-UpgradeBootstrap {
    param([string]$GitVersion, [string]$GhVersion, [string]$PwshVersion, [string]$VsBuildToolsVersion, [string]$RustupVersion, [switch]$Gh, [switch]$Private)
    Write-Host 'Git for Windows・GitHub CLI を固定した版に上げる (dotfiles の win/bootstrap/Install-Bootstrap.ps1 -Upgrade。入っている版が古いときだけ上げ、下げない・入れない)'
    if (-not (Test-WingetAvailable)) {
        Write-Host 'winget が見つからない。Microsoft Store の「アプリ インストーラー」を入れる (更新する) と使えるようになる'
        return 2
    }
    # 止める理由 (bootstrap の表と同じ。管理者の PowerShell・x64 でない CPU) があれば、何も変えない
    if (Test-Elevated) {
        Write-Host '⚠️ 管理者の PowerShell なので何も変えていない → 普通の (管理者でない) PowerShell で流し直す (上げるときは、道具ごとに UAC の確認が出る) ⚠️' -ForegroundColor Yellow
        return 1
    }
    $arch = Get-OsArchitecture
    if ($arch -ne 'AMD64') {
        Write-Host "⚠️ CPU が $arch なので何も変えていない (x64 だけ) ⚠️" -ForegroundColor Yellow
        return 1
    }
    $paths = Get-BootstrapPaths
    $withGh = [bool]($Private -or $Gh)
    # 上げる道具だけ (gh は -Gh・-Private のときだけ。Get-BootstrapPackages が決める)
    $packages = @(Get-BootstrapPackages -GitVersion $GitVersion -GhVersion $GhVersion -PwshVersion $PwshVersion -VsBuildToolsVersion $VsBuildToolsVersion -RustupVersion $RustupVersion -Gh:$withGh -AccountAdmin $true |
            Where-Object { $script:UpgradeToolNames -contains $_.Name })
    $results = @()
    # UAC の確認の期限 (この後の昇格した側にも渡す)
    $notAfter = (Get-UtcNow).AddSeconds($script:UpgradeUacSeconds)
    # 前の道具で UAC の確認を断った・待ちきれなかった・出せなかった・昇格した側に winget が無かったら、残りの道具では試さない (同じことが起き、
    # UAC の確認を重ねて出す)
    $stop = ''
    foreach ($p in $packages) {
        $before = Get-PackageState -Package $p -Paths $paths
        if (-not (Test-BootstrapUpgradable -Package $before)) {
            if (-not $before.Exists) {
                Write-Host "  $($p.Title) : 入っていない (-Upgrade は入れない。入れるのは引数なしの bootstrap)"
            } else {
                switch (Compare-BootstrapVersion -Installed $before.Installed -Target $p.Version) {
                    'same' { Write-Host "  $($p.Title) : $($before.Installed) (固定した版と同じ)" }
                    'newer' { Write-Host "  $($p.Title) : $($before.Installed) (固定した版 $($p.Version) より新しい。下げない)" }
                    default { Write-Host "  $($p.Title) : 版が読めない (比べられないので上げない)" }
                }
            }
            continue
        }
        Write-Host ''
        Write-Host "$($p.Title) : $($before.Installed) → $($p.Version) に上げる"
        $root = $paths.GitRoot
        if ($p.Name -eq 'gh') { $root = $paths.GhRoot }
        $result = [pscustomobject]@{ Title = $p.Title; Outcome = ''; Before = $before.Installed; After = $before.Installed; Target = $p.Version; ExitCode = 0 }
        $processes = @(Get-RunningProcesses)
        $busy = @(Select-BusyProcesses -Processes $processes -Root $root)
        if ($busy.Count -gt 0) {
            $ancestors = @(Get-ProcessAncestorIds -Processes $processes -Id (Get-CurrentProcessId))
            foreach ($line in @(Format-BusyProcessLines -Title $p.Title -Processes $busy -AncestorIds $ancestors)) {
                if ($line.StartsWith('⚠')) { Write-Host $line -ForegroundColor Yellow } else { Write-Host $line }
            }
            $result.Outcome = 'busy'
            $results += $result
            continue
        }
        # 期限を過ぎていれば、もう UAC の確認を出さない (待ちきれなかった)
        if ((-not $stop) -and ((Get-UtcNow) -gt $notAfter)) { $stop = 'late' }
        if ($stop) {
            # 断った後の道具は「聞かない」、待ちきれなかった・出せなかった・winget が無かった後の道具は同じわけにする
            $result.Outcome = $stop
            if ($stop -eq 'declined') { $result.Outcome = 'skipped' }
            $results += $result
            continue
        }
        $arguments = @(Get-WingetUpgradeArguments -PackageId $p.PackageId -Version $p.Version -Extra @($p.UpgradeArgs))
        Write-Host 'Windows のデスクトップに UAC の確認が出る (System32 の Windows PowerShell が、winget で管理者の権限で上げる)。出たら「はい」を押す'
        Write-Host "winget $($arguments -join ' ') (管理者の権限で。winget の出力は、終わってからまとめて出す。数分かかることがある)"
        $r = Invoke-ElevatedWinget -Arguments $arguments -NotAfter $notAfter.ToString('o')
        # 昇格した側のアカウントに winget が無かった: そのアカウントと登録の手を出す (bootstrap の Git の入れ方と同じ)
        $missing = @($r.Lines | Where-Object { "$_" -match '^winget が見つからない \(昇格した側のアカウント: (.*)\)$' })
        if ($missing.Count -gt 0) {
            $account = $missing[0] -replace '^winget が見つからない \(昇格した側のアカウント: (.*)\)$', '$1'
            foreach ($line in @(Format-WingetMissingNote -Account $account)) { Write-Host "  $line" -ForegroundColor Yellow }
        } else {
            Write-Tail -Lines $r.Lines
        }
        $after = Get-PackageState -Package $p -Paths $paths
        $reboot = Test-PendingRenameUnder -Entries @(Get-PendingRenameEntries) -Root $root
        $result.Outcome = Get-UpgradeOutcome -ExitCode $r.ExitCode -Lines $r.Lines -Installed $after.Installed -Target $p.Version -Reboot $reboot
        $result.After = $after.Installed
        $result.ExitCode = $r.ExitCode
        if (@('declined', 'late', 'no-uac', 'no-winget') -contains $result.Outcome) { $stop = $result.Outcome }
        # pin は付いたまま残す (--include-pinned で越え、外さない)。上げる前にあった pin が無くなっていれば足し直す (pin は管理者の権限が要らない)。
        # 前から無かった pin は足さない (足すのは引数なしの bootstrap)
        if ($before.Pinned -and $after.Exists -and (-not $after.Pinned)) {
            $pin = Invoke-Winget -Arguments (Get-WingetPinAddArguments -PackageId $p.PackageId)
            if ($pin.ExitCode -eq 0) { Write-Host "$($p.Title): winget pin を足し直した (winget upgrade --all から外れる)" }
            else { Write-Host ('{0}: winget pin add が失敗した (終了コード 0x{1:X8})' -f $p.Title, $pin.ExitCode) }
        }
        $results += $result
    }
    Write-Host ''
    if ($results.Count -eq 0) {
        Write-Host '上げるものは無い (固定した版より古い Git for Windows・GitHub CLI は無い)'
        return 0
    }
    foreach ($r in $results) {
        $line = Format-UpgradeResultLine -Result $r
        if ($line.StartsWith('⚠')) { Write-Host $line -ForegroundColor Yellow } else { Write-Host $line }
    }
    foreach ($line in @(Format-UpgradeVerdict -Results $results)) { Write-Host $line -ForegroundColor Yellow }
    Get-UpgradeExitCode -Results $results
}

# dot-source されたとき (テスト) は関数だけを読み、本体は走らせない。
# 思わぬ例外は受け止めて終了コード 2 で終える。受け止めないと exit まで届かず、
# -Command から呼んだとき外側の exit $LASTEXITCODE が中の winget の 0 を返して成功に見える。
# Ctrl+C で止めると catch を通らずに finally だけが流れ、そのままだと何も出さずに終了コード 0 で終わる (Windows PowerShell 5.1 の
# -File)。finally で止めたことを出し、終了コード 1 で終える (finally の exit は、Ctrl+C の止めより先に効く)
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    $exitCode = $null
    try {
        if ((Get-BootstrapMode -Upgrade $Upgrade -Check $Check) -eq 'upgrade') {
            $exitCode = Invoke-UpgradeBootstrap -GitVersion $GitVersion -GhVersion $GhVersion -PwshVersion $PwshVersion -VsBuildToolsVersion $VsBuildToolsVersion -RustupVersion $RustupVersion -Gh:$Gh -Private:$Private
        } else {
            $exitCode = Invoke-InstallBootstrap -GitVersion $GitVersion -GhVersion $GhVersion -PwshVersion $PwshVersion -VsBuildToolsVersion $VsBuildToolsVersion -RustupVersion $RustupVersion -Gh:$Gh -Rust:$Rust -Private:$Private -Check:$Check
        }
    } catch {
        Write-Host "エラーで止まった: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
        $exitCode = 2
    } finally {
        if ($null -eq $exitCode) {
            # 止めている最中の finally でも Write-Host は画面に出る (5.1 で確かめた)
            Write-Host ''
            Write-Host '⚠️ 途中で止めた (Ctrl+C)。終わっていないので、流し直す ⚠️' -ForegroundColor Yellow
            exit 1
        }
    }
    exit $exitCode
}
