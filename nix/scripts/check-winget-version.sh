#!/usr/bin/env bash
# shellcheck shell=bash
#
# Windows で winget の版を固定しているもの (OpenSSH・herdr・Google 日本語入力・ntn・Claude Code・Tailscale・ghq・fzf・starship・Codex CLI と、bootstrap が
# 入れる Git for Windows・GitHub CLI・PowerShell 7・Visual Studio Build Tools・rustup) が、winget の最新に追いついているかを確かめる。
#
#   check-winget-version.sh <名前> [<Install-*.ps1> [<skipped-versions.txt>]]
#   check-winget-version.sh --json [--dates] <名前> [<Install-*.ps1> [<skipped-versions.txt>]]
#   check-winget-version.sh --json --offline <名前> [<Install-*.ps1> [<skipped-versions.txt>]]
#
#   名前                    固定した版を書く ps1 (repo の win/ から)                  出た日 (猶予を数える起点)
#   openssh                 openssh/Install-OpenSSH.ps1                              GitHub (PowerShell/Win32-OpenSSH) の release
#   herdr                   herdr/Install-Herdr.ps1                                  GitHub (herdrdev/herdr) の安定版の release
#   google-japanese-input   google-japanese-input/Install-GoogleJapaneseInput.ps1    winget-pkgs に載った日
#   ntn                     ntn/Install-Ntn.ps1                                      winget-pkgs に載った日
#   claude-code             claude-code/Install-ClaudeCode.ps1                       GitHub (anthropics/claude-code) の release
#   tailscale               tailscale/Install-Tailscale.ps1                          winget-pkgs に載った日
#   ghq                     ghq/Install-Ghq.ps1                                      winget-pkgs に載った日
#   fzf                     fzf/Install-Fzf.ps1                                      winget-pkgs に載った日
#   starship                starship/Install-Starship.ps1                            winget-pkgs に載った日
#   codex                   codex/Install-Codex.ps1                                  winget-pkgs に載った日
#   agy                     agy/Install-Agy.ps1                                      winget-pkgs に載った日
#   thorium                 thorium/Install-Thorium.ps1                              winget-pkgs に載った日
#   git                     bootstrap/Install-Bootstrap.ps1 (-GitVersion)            GitHub (git-for-windows/git) の release
#   gh                      bootstrap/Install-Bootstrap.ps1 (-GhVersion)             GitHub (cli/cli) の release
#   pwsh                    bootstrap/Install-Bootstrap.ps1 (-PwshVersion)           winget-pkgs に載った日 (7.6 の線の版だけを読む)
#   vs-buildtools           bootstrap/Install-Bootstrap.ps1 (-VsBuildToolsVersion)   winget-pkgs に載った日
#   rustup                  bootstrap/Install-Bootstrap.ps1 (-RustupVersion)         winget-pkgs に載った日
#
# ps1 から、-Version の既定値 (固定した版) と $packageId (winget のパッケージ ID) を読む。どちらも
# 書くのはそこ 1 か所だけ。それを winget-pkgs (winget の索引の元) の manifests/<頭文字>/<ID の . を / に>/<版>/
# の並びと比べる。GitHub API で読むので、Windows も winget も要らない。見送りの一覧は ps1 の隣の
# skipped-versions.txt。
# bootstrap の 5 つは 1 つの ps1 (win/bootstrap/Install-Bootstrap.ps1) で持つので、読む param と ID の変数の名前が名前ごとに
# 違い (-GitVersion と $gitPackageId など。下の version_param・id_var)、見送りの一覧は win/bootstrap/skipped-versions/<名前>.txt。
#
# 候補の線 (series_re) を決めた名前は、winget-pkgs の版のうち、その線の版だけを読む (線の外の版は、新しい版にも版の形の誤りにも
# 数えない)。pwsh は 7.6 の線 (^7\.6\.): bootstrap が入れる 7.6 (LTS) は、管理者の PC の MSIX が package Microsoft.PowerShell-LTS で、
# 管理者でない PC は MSI。7.7 からは MSI が無く、MSIX は別の package (Microsoft.PowerShell) なので、どちらの上げ先にもならない
# (dotfiles-private の docs/adr/111_win_runner_without_gh_*)。次の線に移すときは、series_re と固定した版を一緒に上げる。
#
# GitHub Actions の winget-versions (.github/workflows/winget-versions.yml) が週 1 回と PR で、名前ごとの
# job で流し、落ちることで知らせる (TKT-110・TKT-156)。win/ は flake からは見えない (ADR 010) ので、
# flake check ではなく checkout の上で走らせる。手元でも打てる (gh のログインが要る)。
#
# ## 出た日
#
# 新しい版を知らせるまでの猶予は、その版が出た日から数える。どこから取るかは名前ごとに違う。
#
# - openssh: GitHub の release が出た日。tag の形が揃っていない (v9.8.3.0p2-Preview / 10.0.0.0p2-Preview)
#   ので、winget の版とは Win64 の MSI (OpenSSH-Win64-v<版>.msi) の名前で突き合わせる
# - herdr: GitHub の安定版の release (tag が v<X.Y.Z> で、prerelease でないもの) が出た日。winget の版 (X.Y.Z) と、
#   tag の v の後ろで突き合わせる。preview の build (tag が preview-<日付>-<hash> の prerelease) は、winget では
#   別のパッケージ Herdr.Herdr.Preview に載るもので、dotfiles では使わない (2026-11 に安定版の Herdr.Herdr へ移った)
# - google-japanese-input: GitHub の release が無いので、その版のディレクトリを winget-pkgs に足した commit
#   (commits?path=… のいちばん古いもの) の日。manifest の ReleaseDate は版によって無い (2026-10 の時点で
#   10 個のうち 1 個)
# - ntn: Google 日本語入力と同じく、winget-pkgs に足した commit の日 (ntn は GitHub の release を出さず、配布物は
#   ntn.dev に置く)。winget で入れられるようになった日なので、上流の公開の日より遅いか同じ
# - claude-code: GitHub (anthropics/claude-code) の release (tag が v<X.Y.Z> で、prerelease でないもの) が出た日。
#   winget の版 (X.Y.Z) と、tag の v の後ろで突き合わせる。winget には数日遅れて載り、載らない版もある
# - tailscale: winget-pkgs に足した commit の日。Tailscale は GitHub (tailscale/tailscale) に release を出すが、Windows の MSI を
#   出さない版 (1.98.5・1.102.5) は winget に載らない。GitHub と比べると「GitHub に出た版が winget に無い」で落ちうるので比べない
# - ghq・fzf: winget-pkgs に足した commit の日。どちらも GitHub (x-motemen/ghq・junegunn/fzf) に release を出すが、winget に載らない版が
#   ある (ghq は 1.9.x・1.10.0・1.11.x、fzf は 0.65.2・0.66.1) ので、tailscale と同じく GitHub とは比べない
# - starship: winget-pkgs に足した commit の日。GitHub (starship/starship) にも release を出すが、winget に載らない版 (1.10.0・1.20.0 など) が
#   あるので、ghq・fzf と同じく GitHub とは比べない
# - codex: winget-pkgs に足した commit の日。GitHub (openai/codex) にも release を出すが、winget に載らない版 (0.35.0・0.43.0 など) が
#   あるので、ghq・fzf と同じく GitHub とは比べない
# - git: GitHub (git-for-windows/git) の release (prerelease でないもの) が出た日。tag は v<X.Y.Z>.windows.<N> で、winget の
#   Git.Git の版は N が 1 なら X.Y.Z、ほかは X.Y.Z.N (v2.56.0.windows.4 → 2.56.0.4)。rc は prerelease で出る
# - gh: GitHub (cli/cli) の release (tag が v<X.Y.Z> で、prerelease でないもの) が出た日。tag の v の後ろで突き合わせる
# - vs-buildtools・rustup: winget-pkgs に足した commit の日 (Build Tools は GitHub の release が無く、rustup は tag だけで release を
#   出さない)
# - pwsh: winget-pkgs に足した commit の日。GitHub (PowerShell/PowerShell) の release には、読まない線 (7.4・7.5・7.7 など) の版も並ぶので
#   比べない
#
# ## 知らせるもの (exit 1)
#
# 新しい版は、出てから猶予の 30 日がたつまで知らせない。猶予の中は exit 0 で、版・出た日・あと何日で
# 知らせるかを ※ の 1 行に出す (GitHub Actions の中なら ::notice の行にも)。数えるのは、追いついていない版
# (見送った版は除く) のうち、いちばん早く出た版の日から (遅れ始めてから 30 日で知らせる。新しい版が続けて
# 出ても先送りしない)。日数を決めるのは、この下の grace_days の 1 か所だけ (テストは環境変数
# CHECK_WINGET_VERSION_GRACE_DAYS で変える)。
#
# - 固定した版より新しい版が winget にあり、見送りの一覧にも無い。上げるか見送るかの手順は win/README.md の
#   「<名前> の新しい版が出たとき」。出た日が分からない (合う release や commit が無い) ときは待たない
# - GitHub の release の版が、winget のこのパッケージの最新より新しいのに winget に無い (見送った版は除く。
#   openssh・herdr・claude-code・git・gh だけ)。パッケージ ID が移ると、古い ID には新しい版が来ないまま残る (2024-10 に
#   Microsoft.OpenSSH.Preview ができてから、Beta には 9.5.0.0 より新しい版が来なかった)。比べるのは winget に
#   載る側の release だけ (どれも prerelease を除く)。新しいかは版で比べる。google-japanese-input と ntn は比べる
#   相手が無く、ID が移っても気付けない (vs-buildtools・rustup・tailscale・ghq・fzf・starship・codex・pwsh も同じ)
#
# 次は新しい版の知らせではなく、壊れていることの知らせなので、猶予を置かない。
#
# - 固定した版が winget-pkgs に無い (新しいマシンで Install-* が入れられない)
# - パッケージが winget-pkgs に無い (Microsoft.OpenSSH.Beta は 2025-04-09 に全部の版が外された)
# - 版の形でないディレクトリがある (版の付け方が変わると、新しい版を読み落とす)。ID の続く別のパッケージの
#   ディレクトリ (herdr の manifests/h/Herdr/Herdr/Preview は Herdr.Herdr.Preview) は、版ではないので除く
# - GitHub の最新の release から版が読めない (openssh は OpenSSH-Win64-v<版>.msi が無い、herdr は tag が
#   v<X.Y.Z> の形でない)・取った release に winget に載る側のものが無い。出し方や付け方が変わると、版も
#   出た日も引けない
#
# ## JSON の口 (--json)
#
# 固定した版より新しい winget の版を、JSON 1 つで stdout に出す (知らせるか・猶予がたったかは決めない)。
# bootstrap-windows-pin-updates.sh が、setup の知らせ (出た日なし) と、猶予ごとの上げ先の候補 (--dates) に使う。
#
#   {"name", "title", "packageId", "pinned", "pinnedFile", "skippedFile", "pinnedListed", "readmeSection",
#    "datesFrom": "github" | "winget", "datesChecked", "datesProblem": 文字列 | null,
#    "newer": [{"version", "skipped": 理由 | null, "published": "YYYY-MM-DD" | null, "age": 日数 | null, "url": 文字列 | null}]}
#
# newer は固定した版より新しい winget の版を古い順に並べる (見送った版も skipped つきで入れる)。--dates が無ければ
# 出た日を引かない (gh を打つのは winget-pkgs の一覧の 1 回だけ)。--dates なら、上の「出た日」と同じ取り方で引く
# (winget-pkgs に載った日を引くのは、見送っていない版だけ)。出た日の一覧が取れなければ datesProblem にわけを入れて
# exit 0。パッケージが winget-pkgs に無い・確かめられないときは、何も出さずに exit 2。上の出力 (--json の無いとき) は変えない。
#
# --offline (--json と一緒に使う) は、ネットワークを使わずに repo の中のファイル (ps1 と見送りの一覧) だけを読み、同じ形の
# JSON を出す。引かないものは pinnedListed・newer が null、datesChecked が false。gh が無くても動く。ps1 か見送りの一覧が
# 読めなければ、何も出さずに exit 2。bootstrap-windows-pin-updates.sh --list --json (固定した版の一覧) に使う。
#
# 確かめられなかったとき (ps1 が読めない・見送りの一覧が壊れている・API の失敗・gh が無い・猶予の日数が
# 読めない) は exit 2。揃っている扱いにはしない。出た日を引く一覧 (GitHub の release・winget-pkgs の commit)
# だけが取れないときも、新しい版が猶予の中かを決められないので exit 2。知らせることもあれば exit 1 を優先する。
# GitHub Actions の中では、落ちる理由を ::error の行にも出す (実行の画面の先頭に出る。題は名前ごと)。
#
# ## 見送りの一覧
#
# 1 行に 1 つ、「版 理由」を空白で区切って書く。# で始まる行と空行は読まない。理由の無い行と、版が
# その名前の版の形でない行は exit 2。固定した版以下になった行は、消してよいと出すだけで落とさない。
#
# ## 依存
#
# bash・gh (GitHub API。CI では GH_TOKEN)・jq・sort (-V)。GitHub の ubuntu のランナーには
# どれも最初から入っている。

set -eu -o pipefail

# 新しい版を知らせるまでの猶予 (出てからの日数)。決めるのはここ 1 か所だけ (3 つの名前で同じ)。
# テストは CHECK_WINGET_VERSION_GRACE_DAYS で変える (空なら既定)
grace_days=${CHECK_WINGET_VERSION_GRACE_DAYS:-30}

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
repo_dir=$(dirname "$(dirname "${script_dir}")")

usage() {
  cat <<'EOS'
Windows で winget の版を固定しているものが、winget の最新に追いついているかを確かめる。

使い方:
  check-winget-version.sh <名前> [<Install-*.ps1> [<skipped-versions.txt>]]
  check-winget-version.sh --json [--dates] <名前> [<Install-*.ps1> [<skipped-versions.txt>]]
  check-winget-version.sh --json --offline <名前> [<Install-*.ps1> [<skipped-versions.txt>]]

  名前: openssh・herdr・google-japanese-input・ntn・claude-code・tailscale・ghq・fzf・starship・codex・agy・thorium・git・gh・pwsh・vs-buildtools・rustup
  ps1 と見送りの一覧の既定は、repo の win/<名前>/ の Install-*.ps1 と skipped-versions.txt。git・gh・pwsh・vs-buildtools・rustup は
  win/bootstrap/Install-Bootstrap.ps1 と win/bootstrap/skipped-versions/<名前>.txt。

  --json:     固定した版より新しい winget の版を JSON で出す (知らせるかは決めない。--dates で出た日も引く)
  --offline:  --json で、ネットワークを使わずに固定した版とパッケージ ID だけを出す (newer は null)

終了コード: 0 = 知らせることは無い (--json は出せた)、1 = 知らせることがある、2 = 確かめられなかった
EOS
}

args=()
json=0
with_dates=0
offline=0
for arg in "$@"; do
  case ${arg} in
    -h | --help)
      usage
      exit 0
      ;;
    --json) json=1 ;;
    --dates) with_dates=1 ;;
    --offline) offline=1 ;;
    -*)
      echo "不明な引数です: ${arg}" >&2
      usage >&2
      exit 2
      ;;
    *) args+=("${arg}") ;;
  esac
done
if ((${#args[@]} < 1 || ${#args[@]} > 3)); then
  usage >&2
  exit 2
fi
if ((with_dates && ! json)); then
  echo "--dates は --json と一緒に使います。" >&2
  usage >&2
  exit 2
fi
if ((offline && ! json)); then
  echo "--offline は --json と一緒に使います。" >&2
  usage >&2
  exit 2
fi
if ((offline && with_dates)); then
  echo "--offline と --dates は一緒に使えません (出た日はネットワークで引く)。" >&2
  usage >&2
  exit 2
fi
name=${args[0]}

# 名前ごとに違うもの。dates_from は出た日の取り方 (github: GitHub の release / winget: winget-pkgs の commit)。
# github のときは、release から winget の版に突き合わせる鍵 (release_key。winget の版と同じ形の文字列で、読めなければ "")
# と、winget に載る側の release か (release_channel) を jq の式で持つ。nested_dirs は、winget-pkgs の manifest の
# ディレクトリに並ぶ、ID の続く別のパッケージのディレクトリ (版ではないので、版の形を見るときに除く)
release_key=''
release_channel=''
releases_repo=''
releases_per_page=30
nested_dirs=()
channel_desc=''
key_missing=''
moved_example=''
# 固定した版に許す形 (空なら version_re。winget-pkgs の版より狭くしたい名前だけが書く)
pinned_version_re=''
# 候補の線 (空ならどの版も読む)。決めた名前は、winget-pkgs の版のうち、これに合う版だけを読む (series_desc は「winget の版」の行に添える文)
series_re=''
series_desc=''
# ps1 の中の、固定した版の param の名前と、パッケージ ID の変数の名前 (bootstrap の 5 つは名前ごとに違う)。ps1 と見送りの一覧の
# 既定の場所は、repo の win/ からのパス
version_param=Version
id_var=packageId
ps1_rel=''
skipped_rel=''
case ${name} in
  openssh)
    title='Windows の OpenSSH'
    ps1_name=Install-OpenSSH.ps1
    version_re='^[0-9]+(\.[0-9]+){1,3}$'
    version_example=10.1.0.0
    readme_section='OpenSSH の新しい版が出たとき'
    search_word=OpenSSH
    upgrade_before='入れずに試してから、'
    upgrade_after=''
    dates_from=github
    releases_repo=PowerShell/Win32-OpenSSH
    release_key='[.assets[]?.name | capture("^OpenSSH-Win64-v(?<v>[0-9]+(\\.[0-9]+){1,3})\\.msi$").v] | first // ""'
    # prerelease は winget に載らない
    release_channel='.prerelease | not'
    channel_desc='prerelease でない release'
    key_missing='に OpenSSH-Win64-v<版>.msi が無い'
    moved_example='Beta から Preview へ移った前例がある'
    ;;
  herdr)
    title='Windows の herdr'
    ps1_name=Install-Herdr.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=0.9.5
    readme_section='herdr の新しい版が出たとき'
    search_word=herdr
    upgrade_before='変更点を読み、'
    upgrade_after=''
    dates_from=github
    releases_repo=herdrdev/herdr
    # 安定版の間に preview の build が週に何度か挟まるので、30 件では安定版を 1 か月ほどしか遡れない
    releases_per_page=100
    # 鍵は tag の v の後ろ (winget の版と同じ X.Y.Z の形)。GitHub の最新の行にもこの形で出し、claude-skills の
    # pjp-dep-update (scripts/winget.py) がそれを winget の版と突き合わせる
    release_key='(.tag_name // "" | capture("^v(?<k>[0-9]+\\.[0-9]+\\.[0-9]+)$").k) // ""'
    # winget の Herdr.Herdr に載るのは安定版 (GitHub では prerelease でない release) だけ。preview の build
    # (prerelease) は別のパッケージ Herdr.Herdr.Preview に載る
    release_channel='.prerelease | not'
    # manifests/h/Herdr/Herdr には、版と並んで Herdr.Herdr.Preview のディレクトリ (Preview) がある
    nested_dirs=(Preview)
    channel_desc='安定版 (prerelease でない release)'
    key_missing='の tag が v<X.Y.Z> の形でない'
    moved_example='安定版が winget に載らなくなった・別の ID へ移った、など'
    ;;
  google-japanese-input)
    title='Google 日本語入力'
    ps1_name=Install-GoogleJapaneseInput.ps1
    version_re='^[0-9]+(\.[0-9]+){1,3}$'
    version_example=3.35.6300.0
    readme_section='Google 日本語入力の新しい版が出たとき'
    search_word=JapaneseIME
    upgrade_before=''
    upgrade_after='。この PC で上げて設定を読み書きできるかを確かめてから commit する'
    dates_from=winget
    ;;
  ntn)
    title='Windows の ntn'
    ps1_name=Install-Ntn.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=0.23.28
    readme_section='ntn の新しい版が出たとき'
    search_word=ntn
    upgrade_before=''
    upgrade_after=''
    # ntn は GitHub の release を出さない (配布物は ntn.dev)。winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  claude-code)
    title='Windows の Claude Code'
    ps1_name=Install-ClaudeCode.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=2.1.318
    readme_section='Claude Code の新しい版が出たとき'
    search_word=ClaudeCode
    upgrade_before='変更点を読み、'
    upgrade_after=''
    dates_from=github
    releases_repo=anthropics/claude-code
    # 1 日に 1 つほど出るので、30 件では 1 か月ほどしか遡れない
    releases_per_page=100
    # 鍵は tag の v の後ろ (winget の版と同じ X.Y.Z の形)。herdr と同じく、GitHub の最新の行にもこの形で出す
    release_key='(.tag_name // "" | capture("^v(?<k>[0-9]+\\.[0-9]+\\.[0-9]+)$").k) // ""'
    release_channel='.prerelease | not'
    channel_desc='prerelease でない release'
    key_missing='の tag が v<X.Y.Z> の形でない'
    moved_example='winget に載らなくなった・別の ID へ移った、など'
    ;;
  tailscale)
    title='Windows の Tailscale'
    ps1_name=Install-Tailscale.ps1
    # 今の版は X.Y.Z だが、manifests/t/Tailscale/Tailscale には 2020 年ごろの 4 つ区切りの版 (0.98.0.0・0.99.0.0・1.0.4.0) が残る。
    # 固定した版は Install-Tailscale.ps1 が読める X.Y.Z だけにする
    version_re='^[0-9]+\.[0-9]+\.[0-9]+(\.[0-9]+)?$'
    pinned_version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=1.104.5
    readme_section='Tailscale の新しい版が出たとき'
    search_word=Tailscale
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # GitHub (tailscale/tailscale) の release には winget に載らない版 (Windows の MSI を出さない 1.98.5・1.102.5) があるので比べず、
    # winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  ghq)
    title='Windows の ghq'
    ps1_name=Install-Ghq.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=1.12.0
    readme_section='ghq・fzf の新しい版が出たとき'
    search_word=ghq
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # GitHub (x-motemen/ghq) の release の多く (1.9.x・1.10.0・1.11.x) は winget に載っていないので比べず、winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  fzf)
    title='Windows の fzf'
    ps1_name=Install-Fzf.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=0.75.0
    readme_section='ghq・fzf の新しい版が出たとき'
    search_word=fzf
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # GitHub (junegunn/fzf) の release にも winget に載らない版 (0.65.2・0.66.1) があるので比べず、winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  starship)
    title='Windows の starship'
    ps1_name=Install-Starship.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=1.27.0
    readme_section='starship の新しい版が出たとき'
    search_word=starship
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # GitHub (starship/starship) の release にも winget に載らない版 (1.10.0・1.20.0 など) があるので比べず、winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  codex)
    title='Windows の Codex CLI'
    ps1_name=Install-Codex.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=0.170.0
    readme_section='Codex CLI の新しい版が出たとき'
    search_word=codex
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # GitHub (openai/codex) の release にも winget に載らない版 (0.35.0・0.43.0 など) があるので比べず、winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  agy)
    title='Windows の Antigravity (agy)'
    ps1_name=Install-Agy.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=1.5.14
    readme_section='Antigravity (agy) の新しい版が出たとき'
    search_word=AntigravityCLI
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # Antigravity CLI は GitHub の release を出さないため、winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  thorium)
    title='Windows の Thorium Reader'
    ps1_name=Install-Thorium.ps1
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=3.5.1
    readme_section='Thorium Reader の新しい版が出たとき'
    search_word=Thorium
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # GitHub (edrlab/thorium-reader) の release には winget に載らない版 (3.5.0・3.1.1 等) があるので比べず、winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  git)
    title='Windows の Git for Windows'
    ps1_name=Install-Bootstrap.ps1
    ps1_rel=bootstrap/Install-Bootstrap.ps1
    skipped_rel=bootstrap/skipped-versions/git.txt
    version_param=GitVersion
    id_var=gitPackageId
    # winget の Git.Git の版は 3 つか 4 つの数 (.windows.1 は 3 つ)
    version_re='^[0-9]+\.[0-9]+\.[0-9]+(\.[0-9]+)?$'
    version_example=2.56.0.4
    readme_section='bootstrap の固定した版の新しい版が出たとき'
    search_word=Git.Git
    upgrade_before='変更点を読み、'
    upgrade_after=''
    dates_from=github
    releases_repo=git-for-windows/git
    # 鍵は tag の v<X.Y.Z>.windows.<N> を winget の版の形にしたもの (N が 1 なら X.Y.Z、ほかは X.Y.Z.N)
    release_key='(.tag_name // "" | capture("^v(?<v>[0-9]+\\.[0-9]+\\.[0-9]+)\\.windows\\.(?<n>[0-9]+)$") | if .n == "1" then .v else .v + "." + .n end) // ""'
    # rc は prerelease で出て、winget には載らない
    release_channel='.prerelease | not'
    channel_desc='prerelease でない release'
    key_missing='の tag が v<X.Y.Z>.windows.<N> の形でない'
    moved_example='winget に載らなくなった・別の ID へ移った、など'
    ;;
  gh)
    title='Windows の GitHub CLI'
    ps1_name=Install-Bootstrap.ps1
    ps1_rel=bootstrap/Install-Bootstrap.ps1
    skipped_rel=bootstrap/skipped-versions/gh.txt
    version_param=GhVersion
    id_var=ghPackageId
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=2.103.3
    readme_section='bootstrap の固定した版の新しい版が出たとき'
    search_word=GitHub.cli
    upgrade_before='変更点を読み、'
    upgrade_after=''
    dates_from=github
    releases_repo=cli/cli
    release_key='(.tag_name // "" | capture("^v(?<k>[0-9]+\\.[0-9]+\\.[0-9]+)$").k) // ""'
    release_channel='.prerelease | not'
    channel_desc='prerelease でない release'
    key_missing='の tag が v<X.Y.Z> の形でない'
    moved_example='winget に載らなくなった・別の ID へ移った、など'
    ;;
  pwsh)
    title='Windows の PowerShell 7'
    ps1_name=Install-Bootstrap.ps1
    ps1_rel=bootstrap/Install-Bootstrap.ps1
    skipped_rel=bootstrap/skipped-versions/pwsh.txt
    version_param=PwshVersion
    id_var=pwshPackageId
    # winget の Microsoft.PowerShell の版は 4 つの数 (7.6.10.0)
    version_re='^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=7.6.10.0
    readme_section='bootstrap の固定した版の新しい版が出たとき'
    search_word=PowerShell
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # manifests/m/Microsoft/PowerShell には、版と並んで Microsoft.PowerShell.Preview のディレクトリ (Preview) がある
    nested_dirs=(Preview)
    # bootstrap が入れる 7.6 (LTS) は、管理者の PC の MSIX (Microsoft.PowerShell-LTS) も管理者でない PC の MSI も、7.7 (MSI が無く、MSIX は
    # 別の package の Microsoft.PowerShell) へ上がらないので、7.6 の線の版だけを読む
    series_re='^7\.6\.'
    series_desc='7.6 の線だけを読む (7.7 は別の package の MSIX)'
    # GitHub の release には読まない線の版も並ぶので比べず、winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  vs-buildtools)
    title='Windows の Visual Studio Build Tools 2022'
    ps1_name=Install-Bootstrap.ps1
    ps1_rel=bootstrap/Install-Bootstrap.ps1
    skipped_rel=bootstrap/skipped-versions/vs-buildtools.txt
    version_param=VsBuildToolsVersion
    id_var=vsBuildToolsPackageId
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=17.14.44
    readme_section='bootstrap の固定した版の新しい版が出たとき'
    search_word=BuildTools
    upgrade_before=''
    upgrade_after=''
    # Build Tools は GitHub の release を出さない。winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  rustup)
    title='Windows の rustup'
    ps1_name=Install-Bootstrap.ps1
    ps1_rel=bootstrap/Install-Bootstrap.ps1
    skipped_rel=bootstrap/skipped-versions/rustup.txt
    version_param=RustupVersion
    id_var=rustupPackageId
    version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
    version_example=1.29.3
    readme_section='bootstrap の固定した版の新しい版が出たとき'
    search_word=Rustup
    upgrade_before='変更点を読み、'
    upgrade_after=''
    # rustup は tag だけで GitHub の release を出さない。winget-pkgs に載った日から数える
    dates_from=winget
    ;;
  *)
    echo "知らない名前です: ${name} (openssh・herdr・google-japanese-input・ntn・claude-code・tailscale・ghq・fzf・starship・codex・agy・thorium・git・gh・pwsh・vs-buildtools・rustup のどれか)" >&2
    usage >&2
    exit 2
    ;;
esac
if [[ ${dates_from} == github ]]; then
  born_ta='GitHub に出た'
  born_te='GitHub に出て'
  undated_why='に合う GitHub の release が無く'
  notes_word='release notes'
  sources_word='winget にも GitHub にも'
else
  born_ta='winget に載った'
  born_te='winget に載って'
  undated_why='を足した winget-pkgs の commit が見つからず'
  notes_word='manifest'
  sources_word='winget に'
fi
install_cmd=${ps1_name%.ps1}

ps1=${args[1]:-${repo_dir}/win/${ps1_rel:-${name}/${ps1_name}}}
skipped_file=${args[2]:-${repo_dir}/win/${skipped_rel:-${name}/skipped-versions.txt}}
# 出力では、repo の中のファイルを repo からのパスで見せる (CI ではランナーの長いパスになるため)
ps1_label=${ps1#"${repo_dir}/"}
skipped_label=${skipped_file#"${repo_dir}/"}

# GitHub Actions の中なら、実行の画面の先頭に出る ::<$1> の行 (error か notice) を出す (workflow command)。
# 本文の % と改行は、GitHub の決まりどおりに書き換える
annotate() {
  local level=$1 m=$2
  if [[ ${GITHUB_ACTIONS-} != true ]]; then
    return 0
  fi
  m=${m//'%'/'%25'}
  m=${m//$'\r'/'%0D'}
  m=${m//$'\n'/'%0A'}
  echo "::${level} title=${title}::${m}"
}

# 確かめられなかった: 1 つめの引数を見出しに、残りを字下げして stderr へ出し、exit 2
cannot_check() {
  local first=$1
  shift
  echo "!! ${first}" >&2
  if (($#)); then
    printf '%s\n' "$@" | sed 's/^/   /' >&2
  fi
  annotate error "確かめられなかった: ${first}"
  exit 2
}

# $1 が $2 より新しいか。sort -V で数として比べる (文字列の大小だと 9.8.3.0 > 10.0.0.0 になる)
newer_than() {
  [[ $1 != "$2" && $(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1) == "$1" ]]
}

# 030 のような 0 始まりは、bash の算術で 8 進数として読まれるので受けない
if [[ ! ${grace_days} =~ ^(0|[1-9][0-9]*)$ ]]; then
  cannot_check "猶予の日数が読めません (CHECK_WINGET_VERSION_GRACE_DAYS=${grace_days})。0 か、0 で始まらない整数 (日数) を渡す。"
fi

# --offline はネットワークに出ないので、gh は要らない
needed=(gh jq)
if ((offline)); then
  needed=(jq)
fi
for c in "${needed[@]}"; do
  if ! command -v "${c}" &>/dev/null; then
    cannot_check "${c} が見つかりません (CI なら GitHub の ubuntu のランナーに入っている。手元なら home-manager switch)。"
  fi
done

# ps1 から、固定した版 (param の [string]$<version_param> = '<版>') とパッケージ ID ($<id_var> = '<ID>') を読む
if [[ ! -r ${ps1} ]]; then
  cannot_check "${ps1_name} が読めません: ${ps1_label}"
fi
pinned=""
pinned_line=0
package_id=""
pinned_re="^[[:space:]]*\\[string\\][\$]${version_param}[[:space:]]*=[[:space:]]*'([^']*)'"
id_re="^[[:space:]]*[\$]${id_var}[[:space:]]*=[[:space:]]*'([A-Za-z0-9][A-Za-z0-9.-]*)'"
while IFS= read -r line || [[ -n ${line} ]]; do
  if ((! pinned_line)) && [[ ${line} =~ ${pinned_re} ]]; then
    pinned=${BASH_REMATCH[1]}
    pinned_line=1
  elif [[ -z ${package_id} && ${line} =~ ${id_re} ]]; then
    package_id=${BASH_REMATCH[1]}
  fi
done <"${ps1}"
if ((! pinned_line)); then
  cannot_check "固定した版が読めません: ${ps1_label} に [string]\$${version_param} = '<版>' の行がありません。"
fi
pinned_form=${pinned_version_re:-${version_re}}
if [[ ! ${pinned} =~ ${pinned_form} ]]; then
  cannot_check "固定した版が読めません: ${ps1_label} の -${version_param} の既定値 '${pinned}' が ${title} の版の形ではありません (例: ${version_example})。"
fi
if [[ -z ${package_id} ]]; then
  cannot_check "パッケージ ID が読めません: ${ps1_label} に \$${id_var} = '<ID>' の行がありません。"
fi
# winget-pkgs の置き場所: manifests/<ID の頭文字 (小文字)>/<ID の . を / にしたもの>
initial=${package_id:0:1}
manifest_dir="manifests/${initial,,}/${package_id//.//}"
contents_api="repos/microsoft/winget-pkgs/contents/${manifest_dir}"
tree_url="https://github.com/microsoft/winget-pkgs/tree/master/${manifest_dir}"

# 見送りの一覧 (無ければ空)。win/ の ps1 と同じく BOM 付き・CRLF で保存されても読む
skipped_versions=()
skipped_reasons=()
if [[ -f ${skipped_file} ]]; then
  n=0
  while IFS= read -r line || [[ -n ${line} ]]; do
    n=$((n + 1))
    if ((n == 1)); then
      line=${line#$'\xef\xbb\xbf'}
    fi
    line=${line%$'\r'}
    if [[ ${line} =~ ^[[:space:]]*(#|$) ]]; then
      continue
    fi
    read -r v reason <<<"${line}"
    if [[ ! ${v} =~ ${version_re} || -z ${reason} ]]; then
      cannot_check "見送りの一覧の ${n} 行目が読めません (${skipped_label}): ${line}" \
        "1 行に「版 理由」を空白で区切って書く。版は ${title} の版の形 (例: ${version_example} 試したら設定が読めなかった)。"
    fi
    skipped_versions+=("${v}")
    skipped_reasons+=("${reason}")
  done <"${skipped_file}"
fi

# --json --offline: repo の中のファイルから読めたものだけを JSON で出して終わる (ネットワークに出ない)
if ((offline)); then
  jq -cn --arg name "${name}" --arg title "${title}" --arg id "${package_id}" --arg pinned "${pinned}" \
    --arg ps1 "${ps1_label}" --arg skipped "${skipped_label}" --arg section "${readme_section}" --arg from "${dates_from}" '{
      name: $name, title: $title, packageId: $id, pinned: $pinned, pinnedFile: $ps1, skippedFile: $skipped,
      pinnedListed: null, readmeSection: $section, datesFrom: $from, datesChecked: false, datesProblem: null, newer: null
    }'
  exit 0
fi

# 版 $1 (winget の版か、GitHub の release の鍵) を見送っていれば、理由を出して 0 を返す
skip_reason() {
  local i
  for i in "${!skipped_versions[@]}"; do
    if [[ ${skipped_versions[i]} == "$1" ]]; then
      printf '%s' "${skipped_reasons[i]}"
      return 0
    fi
  done
  return 1
}

# winget の版 $1 の出た日の行 (date_rows の 1 行) を出す。いくつかあれば、いちばん早く出たもの。
# 無ければ 1 を返す
dated() {
  local row
  while IFS= read -r row; do
    if [[ -n ${row} && ${row%%$'\x1f'*} == "$1" ]]; then
      printf '%s\n' "${row}"
      return 0
    fi
  done <<<"${date_rows}"
  return 1
}

# 出た日の分からない版に、release notes などの代わりに添える URL
fallback_url() {
  if [[ ${dates_from} == github ]]; then
    echo "https://github.com/${releases_repo}/releases"
  else
    echo "${tree_url}/$1"
  fi
}

# 猶予の中の版の、出た日とあと何日で知らせるか。$1: 追いついていない版の数、$2: いちばん早く出た版、
# $3: その版が出た日、$4: 出てからの日数
grace_left() {
  local who=""
  if (($1 > 1)); then
    who="、いちばん早い $2 が"
  fi
  echo "${born_ta}のは${who} $3 ($4 日前)。あと $((grace_days - $4)) 日で知らせる (猶予 ${grace_days} 日)"
}

# 猶予がたった版の、出てからの日数。引数は grace_left の $1・$2・$4
grace_over() {
  local who=""
  if (($1 > 1)); then
    who="いちばん早い $2 が "
  fi
  echo "${who}${born_te} $3 日たった。猶予は ${grace_days} 日"
}

# 猶予の中の版を、※ の 1 行で出す。GitHub Actions の中なら、同じ文を ::notice の行にも出す
wait_note() {
  echo "  ※ $1"
  annotate notice "$1"
}

tmp=$(mktemp -d "${TMPDIR:-/tmp}/check-winget-version.XXXXXX")
trap 'rm -rf "${tmp}"' EXIT

# 出た日を引く。date_rows は、出た日の分かる版 (release の鍵。winget の版と同じ形) を出た順 (古い順) に 1 行ずつ、
# 鍵・出た時刻 (epoch)・出た日・出てからの日数・winget に載る側か (1 / 0)・URL。空の欄が詰まらないよう、区切りは
# 空白でない \x1f にする。winget-pkgs に載った日を引くのは unskipped (見送っていない新しい版) だけ。
# 結果は dates_ok・dates_problem・date_rows・latest (github のときだけ) に入れる (--json の口とふだんの出力で使う)
fetch_dates() {
  dates_ok=0
  dates_problem=""
  date_rows=""
  latest=""
  if [[ ${dates_from} == github ]]; then
    # GitHub の releases。新しい版が出た日と release notes の URL を引くのと、winget に載るのが止まって
    # いないかを見る。latest は、下書きを除き winget に載る側でいちばん新しく出た release の tag・鍵・
    # 出てからの日数・URL
    releases_api="repos/${releases_repo}/releases?per_page=${releases_per_page}"
    jq_defs="def key: ${release_key}; def channel: ${release_channel};"
    if gh api "${releases_api}" >"${tmp}/releases.json" 2>"${tmp}/releases.err"; then
      # latest は、winget に載る側の release が取った中に 1 つも無ければ空 (読めないのとは分けて知らせる)
      if date_rows=$(jq -r "${jq_defs}"'
          if type == "array" then . else error("release の一覧ではない") end
          | [.[] | select((.draft | not) and .published_at != null)
            | { k: (key), at: (.published_at | fromdateiso8601), day: .published_at[0:10],
                ch: (channel), url: .html_url }
            | select(.k != "") ]
          | sort_by(.at)[]
          | [ .k, (.at | tostring), .day, ((now - .at) / 86400 | floor | tostring),
              (if .ch then "1" else "0" end), .url ]
          | join("\u001f")' "${tmp}/releases.json" 2>/dev/null) \
        && latest=$(jq -r "${jq_defs}"'
          [.[] | select((.draft | not) and channel)] | max_by(.published_at) // empty
          | [ .tag_name, key, ((now - (.published_at | fromdateiso8601)) / 86400 | floor | tostring), .html_url ]
          | join("\u001f")' "${tmp}/releases.json" 2>/dev/null); then
        dates_ok=1
      else
        dates_problem="GitHub の release の一覧が読めない (${releases_api} の応答が release の一覧ではない)"
      fi
    else
      dates_problem="GitHub の release の一覧が取れない ($(head -n 1 "${tmp}/releases.err"))"
    fi
  elif ((${#unskipped[@]})); then
    # winget-pkgs に載った日。新しい版ごとに、その版のディレクトリの commit の一覧 (新しい順) を引き、
    # いちばん古い commit (その版を足した commit) の日を取る。URL は manifest のディレクトリ
    dates_ok=1
    for v in "${unskipped[@]}"; do
      commits_api="repos/microsoft/winget-pkgs/commits?path=${manifest_dir}/${v}&per_page=100"
      if ! gh api "${commits_api}" >"${tmp}/commits.json" 2>"${tmp}/commits.err"; then
        dates_ok=0
        dates_problem="winget-pkgs の commit の一覧が取れない ($(head -n 1 "${tmp}/commits.err"))"
        break
      fi
      if ! row=$(jq -r --arg v "${v}" --arg url "${tree_url}/${v}" '
          if type == "array" then . else error("commit の一覧ではない") end
          | last // empty
          | (.commit.committer.date | fromdateiso8601) as $at
          | [ $v, ($at | tostring), .commit.committer.date[0:10], ((now - $at) / 86400 | floor | tostring), "1", $url ]
          | join("\u001f")' "${tmp}/commits.json" 2>/dev/null); then
        dates_ok=0
        dates_problem="winget-pkgs の commit の一覧が読めない (${commits_api} の応答が commit の一覧ではない)"
        break
      fi
      if [[ -n ${row} ]]; then
        date_rows+=${row}$'\n'
      fi
    done
  fi
}

# winget-pkgs の版の一覧。404 はパッケージごと外されたとき (知らせる)。ほかの失敗は確かめられない。
# gone_why は、パッケージが無いと知らせるときに添える、無いと読んだわけ
gone=0
gone_why="${manifest_dir} が無い"
versions=""
odd=""
if ! gh api "${contents_api}" >"${tmp}/contents.json" 2>"${tmp}/contents.err"; then
  if ! grep -q 'HTTP 404' "${tmp}/contents.err"; then
    cannot_check "winget-pkgs の ${manifest_dir} を読めませんでした (gh api ${contents_api}):" \
      "$(cat "${tmp}/contents.err")"
  fi
  gone=1
else
  # ディレクトリはある (中に版のディレクトリが無ければ、パッケージが無いのと同じ)
  gone_why="${manifest_dir} に版のディレクトリが無い"
  if ! names=$(jq -r 'if type == "array" then .[] | select(.type == "dir") | .name else error("ディレクトリの一覧ではない") end' \
    "${tmp}/contents.json" 2>/dev/null); then
    cannot_check "winget-pkgs の応答が読めませんでした (ディレクトリの一覧ではない):" \
      "$(head -c 300 "${tmp}/contents.json")"
  fi
  # ID の続く別のパッケージのディレクトリは、版でもこのパッケージの中身でもないので除く
  for nested in "${nested_dirs[@]}"; do
    names=$(grep -vxF -- "${nested}" <<<"${names}" || true)
  done
  if [[ -z ${names} ]]; then
    gone=1
  fi
  versions=$(grep -E "${version_re}" <<<"${names}" | sort -V -r || true)
  odd=$(grep -vE "${version_re}" <<<"${names}" || true)
  # 候補の線を決めた名前は、その線の版だけを読む (線の外の版は、新しい版にも版の形の誤りにも数えない)
  if [[ -n ${series_re} ]]; then
    versions=$(grep -E "${series_re}" <<<"${versions}" || true)
  fi
fi

# --json: 固定した版より新しい winget の版を JSON で出して終わる (ふだんの出力はしない)
if ((json)); then
  if ((gone)); then
    cannot_check "${package_id} が winget-pkgs に無い (${gone_why})。新しい版を出せない"
  fi
  newer_all=()
  unskipped=()
  while IFS= read -r v; do
    if [[ -n ${v} ]] && newer_than "${v}" "${pinned}"; then
      newer_all=("${v}" "${newer_all[@]}")
      if ! skip_reason "${v}" >/dev/null; then
        unskipped+=("${v}")
      fi
    fi
  done <<<"${versions}"
  dates_ok=0
  dates_problem=""
  date_rows=""
  latest=""
  if ((with_dates)); then
    fetch_dates
    # winget-pkgs に載った日は、新しい版が無ければ引かない (引くものが無いので、引けたことにする)
    if [[ ${dates_from} == winget && ${#unskipped[@]} == 0 ]]; then
      dates_ok=1
    fi
  fi
  : >"${tmp}/newer.jsonl"
  for v in "${newer_all[@]}"; do
    reason=$(skip_reason "${v}") || reason=""
    day=""
    age=""
    url=""
    if ((with_dates && dates_ok)) && row=$(dated "${v}"); then
      IFS=$'\x1f' read -r _ _ day age _ url <<<"${row}"
    fi
    jq -cn --arg v "${v}" --arg reason "${reason}" --arg day "${day}" --arg age "${age}" --arg url "${url}" '{
      version: $v,
      skipped: (if $reason == "" then null else $reason end),
      published: (if $day == "" then null else $day end),
      age: (if $age == "" then null else ($age | tonumber) end),
      url: (if $url == "" then null else $url end)
    }' >>"${tmp}/newer.jsonl"
  done
  listed=false
  if grep -qxF "${pinned}" <<<"${versions}"; then
    listed=true
  fi
  checked=false
  if ((with_dates && dates_ok)); then
    checked=true
  fi
  jq -cn --slurpfile newer "${tmp}/newer.jsonl" --arg name "${name}" --arg title "${title}" --arg id "${package_id}" \
    --arg pinned "${pinned}" --arg ps1 "${ps1_label}" --arg skipped "${skipped_label}" --argjson listed "${listed}" \
    --arg section "${readme_section}" --arg from "${dates_from}" --argjson checked "${checked}" --arg problem "${dates_problem}" '{
      name: $name, title: $title, packageId: $id, pinned: $pinned, pinnedFile: $ps1, skippedFile: $skipped,
      pinnedListed: $listed, readmeSection: $section, datesFrom: $from, datesChecked: $checked,
      datesProblem: (if $problem == "" then null else $problem end), newer: $newer
    }'
  exit 0
fi

findings=()
echo "${title} (winget の ${package_id})"
echo "  固定した版    : ${pinned} (${ps1_label} の -${version_param} の既定値)"

if ((gone)); then
  echo "⚠ ${package_id} が winget-pkgs に無い (${gone_why})。winget で入れられない"
  echo "    winget search ${search_word} で今のパッケージ ID を探し、${ps1_label} の \$${id_var} を直す"
  findings+=("${package_id} が winget-pkgs に無い")
  annotate error "${findings[-1]}"
  exit 1
fi

# winget の版 (新しい順)。固定した版が winget にあれば、それより古い版は数だけにする (版は上げるたびに
# 溜まっていく)。無ければ、選び直せるよう全部を出す
pinned_listed=0
if grep -qxF "${pinned}" <<<"${versions}"; then
  pinned_listed=1
  shown=()
  older=0
  while IFS= read -r v; do
    if [[ ${v} == "${pinned}" ]] || newer_than "${v}" "${pinned}"; then
      shown+=("${v}")
    else
      older=$((older + 1))
    fi
  done <<<"${versions}"
  list="${shown[*]}"
  if ((older)); then
    list+=" (ほかに古い版が ${older} 個)"
  fi
else
  list=$(tr '\n' ' ' <<<"${versions}")
  list=${list% }
fi
if [[ -n ${series_desc} ]]; then
  list+=" (${series_desc})"
fi
echo "  winget の版   : ${list}"
winget_latest=$(head -n 1 <<<"${versions}")

if [[ -n ${odd} ]]; then
  echo "⚠ 版の形でないディレクトリが winget-pkgs の ${manifest_dir} にある: $(tr '\n' ' ' <<<"${odd}")"
  echo "    版の付け方が変わったなら、新しい版を読み落とす。この script の版の読み方を直す"
  findings+=("版の形でないディレクトリが winget-pkgs にある: $(tr '\n' ' ' <<<"${odd}")")
fi

if ((! pinned_listed)); then
  echo "⚠ 固定した版 ${pinned} が winget-pkgs に無い。新しいマシンで ${install_cmd} が入れられない"
  echo "    winget の版から選び直し、-${version_param} の既定値を変える (win/README.md の「${readme_section}」)"
  findings+=("固定した版 ${pinned} が winget-pkgs に無い")
fi

unskipped=()
if [[ -n ${versions} ]]; then
  while IFS= read -r v; do
    if newer_than "${v}" "${pinned}"; then
      if reason=$(skip_reason "${v}"); then
        echo "  ${v} は見送った (${reason})"
      else
        unskipped+=("${v}")
      fi
    fi
  done <<<"${versions}"
fi

fetch_dates

# 固定した版より新しく、見送っていない版。出てから猶予の日数がたつまでは待つ。数えるのは
# いちばん早く出た版から (遅れ始めてから数える)。出た日が分からない版があれば待たない
waiting=0
if ((${#unskipped[@]})); then
  if ((dates_ok)); then
    first_v=""
    first_at=""
    first_day=""
    first_age=0
    undated=()
    for v in "${unskipped[@]}"; do
      if row=$(dated "${v}"); then
        IFS=$'\x1f' read -r _ at day age _ _ <<<"${row}"
        if [[ -z ${first_at} ]] || ((at < first_at)); then
          first_v=${v}
          first_at=${at}
          first_day=${day}
          first_age=${age}
        fi
      else
        undated+=("${v}")
      fi
    done
    if ((${#undated[@]} == 0 && first_age < grace_days)); then
      waiting=1
      wait_note "固定した版 ${pinned} より新しい ${unskipped[*]} が winget にある。$(grace_left "${#unskipped[@]}" "${first_v}" "${first_day}" "${first_age}")"
    else
      if ((${#undated[@]})); then
        why="${undated[*]} ${undated_why}、出た日が分からないので待たない"
      else
        why=$(grace_over "${#unskipped[@]}" "${first_v}" "${first_age}")
      fi
      echo "⚠ 固定した版 ${pinned} より新しい版が winget にある: ${unskipped[*]} (${why})"
      for v in "${unskipped[@]}"; do
        url=""
        if row=$(dated "${v}"); then
          url=${row##*$'\x1f'}
        fi
        echo "    ${v} の ${notes_word}: ${url:-$(fallback_url "${v}")}"
      done
      echo "⚠ 上げるか見送るかを決める (win/README.md の「${readme_section}」):"
      echo "    上げる: ${upgrade_before}${ps1_label} の -${version_param} の既定値を変える${upgrade_after}"
      echo "    見送る: ${skipped_label} に「版 理由」を 1 行足す"
      findings+=("固定した版 ${pinned} より新しい ${unskipped[*]} が winget にある (上げるか見送るかを決める)")
    fi
  else
    echo "  ※ 固定した版 ${pinned} より新しい ${unskipped[*]} が winget にあるが、${born_ta}日が分からず、待つか知らせるかを決められない"
  fi
fi

# GitHub と比べる (openssh・herdr・claude-code)。winget に載る側の release で、winget のこのパッケージの最新より新しいのに
# winget に無い版 (見送った版は除く) を、猶予がたったら知らせる
if [[ ${dates_from} == github ]]; then
  if ((dates_ok)) && [[ -z ${latest} ]]; then
    echo "⚠ GitHub の直近 ${releases_per_page} 件の release に ${channel_desc} が無い。出し方や付け方が変わったなら、この script の読み方を直す"
    echo "    https://github.com/${releases_repo}/releases"
    findings+=("GitHub の直近 ${releases_per_page} 件の release に ${channel_desc} が無い")
  elif ((dates_ok)); then
    IFS=$'\x1f' read -r gh_tag gh_key gh_age gh_url <<<"${latest}"
    echo "  GitHub の最新 : ${gh_key:-?} (${gh_tag}、出て ${gh_age} 日)"
    if [[ -z ${gh_key} ]]; then
      echo "⚠ GitHub の最新 release ${gh_tag} ${key_missing}。付け方が変わったなら、この script の読み方を直す"
      echo "    ${gh_url}"
      findings+=("GitHub の最新 release ${gh_tag} ${key_missing}")
    elif [[ -n ${winget_latest} ]]; then
      # date_rows は出た順なので、最初に見つかった行がいちばん早く出た版
      ahead=()
      ahead_row=""
      while IFS= read -r row; do
        if [[ -z ${row} ]]; then
          continue
        fi
        IFS=$'\x1f' read -r k _ _ _ ch _ <<<"${row}"
        if [[ ${ch} == 1 && " ${ahead[*]-} " != *" ${k} "* ]] && newer_than "${k}" "${winget_latest}" \
          && ! grep -qxF "${k}" <<<"${versions}" && ! skip_reason "${k}" >/dev/null; then
          ahead+=("${k}")
          if [[ -z ${ahead_row} ]]; then
            ahead_row=${row}
          fi
        fi
      done <<<"${date_rows}"
      if ((${#ahead[@]})); then
        IFS=$'\x1f' read -r first_v _ first_day first_age _ first_url <<<"${ahead_row}"
        if ((first_age < grace_days)); then
          waiting=1
          wait_note "GitHub の ${ahead[*]} が winget の ${package_id} にまだ無い。$(grace_left "${#ahead[@]}" "${first_v}" "${first_day}" "${first_age}")"
        else
          why=$(grace_over "${#ahead[@]}" "${first_v}" "${first_age}")
          echo "⚠ GitHub の ${ahead[*]} が winget の ${package_id} に無い (${why})"
          echo "    パッケージ ID が移ったかもしれない (${moved_example})。winget search ${search_word} で確かめる"
          echo "    ${first_url}"
          findings+=("GitHub の ${ahead[*]} が winget の ${package_id} に無い (${why})")
        fi
      fi
    fi
  else
    echo "  ※ ${dates_problem}"
  fi
fi

for i in "${!skipped_versions[@]}"; do
  if ! newer_than "${skipped_versions[i]}" "${pinned}"; then
    echo "  ※ 見送りの一覧の ${skipped_versions[i]} は固定した版 (${pinned}) 以下なので、消してよい"
  fi
done

if ((${#findings[@]})); then
  for f in "${findings[@]}"; do
    annotate error "${f}"
  done
  exit 1
fi
if [[ -n ${dates_problem} ]]; then
  if ((${#unskipped[@]})); then
    cannot_check "${dates_problem}" "固定した版より新しい ${unskipped[*]} が ${born_ta}日が分からず、猶予の中かを決められなかった。"
  fi
  cannot_check "${dates_problem}" "winget の版では知らせることは無いが、GitHub の最新 release と比べられなかった。"
fi
if ((waiting)); then
  echo "知らせることは無い (新しい版は猶予の中。上げるか見送るかは、知らせる前に決めてもよい)。"
else
  echo "固定した版 ${pinned} より新しい版で、見送っていないものは ${sources_word}無い。"
fi
exit 0
