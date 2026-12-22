#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/check-winget-version.sh の振る舞いを、偽の gh と手で作った Install-*.ps1 と
# skipped-versions.txt で確かめる。
#
#   bash nix/tests/check-winget-version.test.sh [<script のパス>]
#
# flake の checks (check-winget-version-test) が Nix のサンドボックスで流す。
# CI の `nix flake check` もこれを通る。使うのは bash・jq・coreutils・grep だけ。
#
# ## 確かめること
#
#   - 名前 (openssh・google-japanese-input・ntn・claude-code・tailscale・ghq・fzf・starship・mise・git・gh・pwsh・vs-buildtools・rustup) を最初の引数に取る。名前が無い・知らない名前は、gh を
#     呼ばずに exit 2。名前だけ渡すと、repo の win/<ディレクトリ>/ の ps1 と見送りの一覧を読む
#
#   OpenSSH (出た日は GitHub の release):
#   - winget-pkgs の場所は Install-OpenSSH.ps1 のパッケージ ID から組む
#   - 固定した版が winget-pkgs の最新なら exit 0。版は数として比べる (9.8.3.0 < 10.0.0.0)
#   - 固定した版より新しい版があり、見送りの一覧に無ければ、GitHub に出て 30 日 (猶予) たったら exit 1。
#     release notes の URL を添える。29 日までは exit 0 で、版・出た日・あと何日で知らせるかを 1 行出す。
#     新しい版がいくつかあれば、いちばん早く出た版から数える。出た日が分からない版は待たない
#   - 見送りは版ごと。新しい版がどれも見送り済みなら exit 0。見送った版は猶予の数えにも入れない
#   - 固定した版・パッケージが winget-pkgs に無い、版の形でないディレクトリがある、は猶予を置かずに exit 1
#   - GitHub に出た版が 30 日たっても winget に載らない (パッケージ ID が移ったなど) は exit 1。
#     30 日たつまでと、見送った版は落とさない。最新 release に Win64 の MSI が無いのは猶予を置かずに exit 1
#   - 確かめられなかった (固定した版が読めない・見送りの一覧が壊れている・API の失敗・gh が無い・
#     猶予の日数が読めない) は exit 2。release の一覧だけ取れず、新しい版が出た日が分からないときも exit 2
#   - 猶予の日数は CHECK_WINGET_VERSION_GRACE_DAYS で変えられる
#   - GitHub Actions の中では、落ちるときに ::error の行を、猶予の中の版には ::notice の行を出す
#
#   Google 日本語入力 (出た日は winget-pkgs に載った日):
#   - winget-pkgs の manifests/g/Google/JapaneseIME を見る (.validation のファイルは版として数えない)。
#     GitHub の release は引かない
#   - 新しい版ごとに、その版のディレクトリの history (commit の一覧) を引き、いちばん古い commit (足した commit) の日から
#     数える。30 日たったら exit 1 で manifest の URL を添える。いくつかあれば、いちばん早く載った版から数える
#   - commit の一覧が取れない・一覧でない応答は ⚠ を出さずに exit 2、空なら出た日が分からないので待たずに exit 1
#
#   ntn (出た日は winget-pkgs に載った日):
#   - Install-Ntn.ps1 の形から読み、winget-pkgs の manifests/n/Notion/ntn を見る。GitHub の release は引かない
#   - 新しい版が載って 29 日なら exit 0 で待ち、30 日たったら exit 1 で manifest の URL を添える
#
#   Claude Code (出た日は GitHub の release):
#   - Install-ClaudeCode.ps1 の形から読み、winget-pkgs の manifests/a/Anthropic/ClaudeCode と anthropics/claude-code の
#     release (直近 100 件) を見る。GitHub の最新は v の付かない版で出す
#   - 新しい winget の版が GitHub に出て 30 日たったら exit 1 で release notes の URL を添える
#   - GitHub にある版が winget に無いのは、30 日たつまで ※ で待ち、たったら exit 1
#
#   Tailscale (出た日は winget-pkgs に載った日):
#   - Install-Tailscale.ps1 の形から読み、winget-pkgs の manifests/t/Tailscale/Tailscale を見る。GitHub の release は引かない
#     (Tailscale は winget に載らない GitHub の release も出すので、比べない)。古い 4 つ区切りの版 (0.98.0.0 など) も版として読む
#   - 新しい版が載って 29 日なら exit 0 で待ち、30 日たったら exit 1 で manifest の URL を添える
#   - --json --offline は、パッケージ ID Tailscale.Tailscale と出た日の取り方 winget を出す
#   - 固定した版は X.Y.Z だけを受ける (Install-Tailscale.ps1 の読める形。4 つ区切りなら gh を呼ばずに exit 2)
#
#   ghq・fzf・starship・mise (出た日は winget-pkgs に載った日):
#   - Install-Ghq.ps1・Install-Fzf.ps1・Install-Starship.ps1・Install-Mise.ps1 の形から読み、winget-pkgs の manifests/x/x-motemen/ghq・
#     manifests/j/junegunn/fzf・manifests/s/Starship/Starship・manifests/j/jdx/mise を見る。GitHub の release は引かない (どれも winget に
#     載らない GitHub の release を出すので、比べない)
#   - 新しい版が載って 29 日なら exit 0 で待ち、30 日たったら exit 1 で manifest の URL と手順の節 (ghq・fzf の新しい版が出たとき・starship の
#     新しい版が出たとき・mise の新しい版が出たとき) を添える
#   - --json --offline は、パッケージ ID (x-motemen.ghq・junegunn.fzf・Starship.Starship・jdx.mise) と出た日の取り方 winget と題を出す
#
#   bootstrap の 5 つ (git・gh・pwsh・vs-buildtools・rustup。win/bootstrap/Install-Bootstrap.ps1 の 1 つで持つ):
#   - 名前ごとの param (-GitVersion・-GhVersion・-PwshVersion・-VsBuildToolsVersion・-RustupVersion) と、関数の中の ID の変数 ($gitPackageId など)
#     を読む。文言の -Version・$packageId も、名前ごとの変数の名前で出す。ID の変数が無ければ gh を呼ばずに exit 2
#   - git は git-for-windows/git の release の tag (v<X.Y.Z>.windows.<N>) を、winget の版 (N が 1 なら X.Y.Z、ほかは X.Y.Z.N) に
#     突き合わせる (prerelease の rc は数えない)。gh は cli/cli の release。pwsh・vs-buildtools・rustup は winget-pkgs に載った日で、
#     GitHub の release は引かない
#   - pwsh は 7.6 の線 (series_re) の版だけを読む: winget-pkgs の 7.7 の版 (別の package の MSIX) は新しい版にも版の形の誤りにも数えず、
#     Preview のディレクトリ (Microsoft.PowerShell.Preview) は版として読まない。「winget の版」の行に線のことを添える。7.6 の線の新しい版は
#     ほかの名前と同じく、載って 30 日で exit 1 (manifest の URL と -PwshVersion の既定値を変える手順)
#   - 名前だけ渡すと、repo の win/bootstrap/Install-Bootstrap.ps1 と win/bootstrap/skipped-versions/<名前>.txt を読む
#
#   JSON の口 (--json [--dates]):
#   - 固定した版より新しい winget の版を古い順に、見送った版は理由つきで、JSON 1 つだけを stdout に出して exit 0
#   - --dates が無ければ出た日を引かない (gh は winget-pkgs の一覧の 1 回だけ)。--dates なら、winget-pkgs に載った日
#     (見送っていない版だけ引く) か GitHub の release の日と URL を入れる
#   - 新しい版が無ければ newer は空。release の一覧が取れなければ datesChecked を false にし、datesProblem にわけを
#     入れて exit 0。パッケージが winget-pkgs に無い・gh が無いときは何も出さずに exit 2。--dates だけは exit 2
#   - --json --offline は gh が無くても動き、gh を呼ばずに固定した版とパッケージ ID だけを同じ形で出す (pinnedListed・newer は
#     null、datesChecked は false)。ps1 が読めなければ何も出さずに exit 2。--json の無い --offline・--offline と --dates は exit 2
#
#   GitHub の問い合わせ (gh api graphql):
#   - 版の一覧は winget-pkgs の master の木 (tree=master:<manifest のディレクトリ>) を読み、release で数える名前は同じ問い合わせで
#     release の一覧 (owner・name・first) も読む。新しい版の無い名前は、問い合わせは 1 回だけ
#   - winget-pkgs に載った日は、見送っていない版ごとの history を 6 本ずつの問い合わせに分けて (並べて) 引く。境目の commit (past) は
#     初めの組にだけ入れ、境目より後に足した版は境目より後だけをたどり (since)、境目の木にあった版はその版だけ全部をたどり直す。境目の
#     commit そのものは数えない (境目で消して足し直した版は、足し直した日)
#   - 境目の木にディレクトリが無い (null と NOT_FOUND。gh は終了コード 1) ときは、どの版も境目より後に足したと読む。境目の commit か
#     木を読めない (past の誤り・木の object の誤り・path の無い誤り) ときは、どの版も全部をたどり直す。全部をたどる組は 2 本ずつ。
#     版の history の別名だけが落ちたら、その別名の誤りの文をわけに、その版の出た日を確かめられない (2 つ目の組・たどり直しの組も。
#     release の別名だけが落ちたときと同じ扱い)
#   - 今の木の null は、NOT_FOUND でない誤りか path の無い誤りが付いていれば、パッケージが無いとは言わずに確かめられない (exit 2)
#
# ## 本物の gh を見せない
#
# 手元では PATH に本物の gh があり、見えると本物の GitHub API を呼ぶ。要るコマンドだけを
# symlink で並べた PATH で流す。偽の gh の shebang は
# $BASH から作る (サンドボックスに /usr/bin/env が無い)。偽の gh は、本物の REST の応答 (2026-10-15・16 に取ったもの) と
# 同じ形で書いた作り物から、本物の GraphQL の応答 (2026-12-12 に取ったもの) と同じ形の答えを組む (下の「偽の gh」)。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/check-winget-version.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/check-winget-version-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

pass=0
fail=0
ok() {
  pass=$((pass + 1))
  echo "  ok   $1"
}
ng() {
  fail=$((fail + 1))
  echo "  FAIL $1"
  if [[ -n ${2:-} ]]; then
    echo "       ${2//$'\n'/$'\n'       }"
  fi
}

# 要るコマンドだけを並べた PATH (gh は入れない)
sys_bin="${work}/sys-bin"
mkdir -p "${sys_bin}"
for c in env jq grep sed sort tr cat head tail mktemp rm dirname basename; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
done

# 偽の gh。gh api graphql の問い合わせを読み、REST の形で書いた作り物 (下の contents_json・releases_json・commits_json などが作る。
# 本物の REST の応答 (2026-10-15・16 に取ったもの) と同じ形) から、本物の GraphQL の応答 (2026-12-12 に取ったもの) と同じ形の答えを
# 組む。問い合わせごとに、変数と問い合わせた欄 (now・releases・history の past と h<番号>。since つきは h<番号>(since)) を 1 行にして
# FAKE_GH_LOG に足す。
#   now (winget-pkgs の今の木)      FAKE_GH_CONTENTS (contents の一覧)・FAKE_GH_CONTENTS_ERR・FAKE_GH_CONTENTS_RC。RC が 0 でなく、
#                                   ERR に HTTP 404 があれば null (木に無いパス。errors は付けない)、ほかは data の無い失敗 (stdout は
#                                   FAKE_GH_CONTENTS、stderr は ERR)。一覧でなければ、そのまま返す (JSON でない応答)
#   releases (release の一覧)       FAKE_GH_RELEASES (新しい順)・FAKE_GH_RELEASES_ERR・FAKE_GH_RELEASES_RC (別名だけの失敗。releases が
#                                   null で、errors の文が ERR)。first 件だけ返し、問い合わせに releaseAssets があれば asset の名前も
#   history の h<番号> (版の履歴)   FAKE_GH_COMMITS_DIR/<版> (commit の一覧。新しい順。無ければ空)・FAKE_GH_COMMITS_ERR・
#                                   FAKE_GH_COMMITS_RC (data の無い失敗)。since があれば until より前の commit を除く。一覧でなければ、
#                                   そのまま返す。FAKE_GH_BROKEN_VERSION の版は、別名だけの失敗 (null と、文が FAKE_GH_BROKEN_MSG の誤り)
#   history の past (境目の commit) oid は b0b0…、時刻は until。木は FAKE_GH_CONTENTS の版のディレクトリのうち、いちばん古い commit
#                                   (境目の commit を除く) が until 以前のもの (commit の一覧の無い版も)。1 つも無ければ null と
#                                   NOT_FOUND の誤り (本物の file(path:) と同じ)。FAKE_GH_PAST_ERR があれば past が null で、errors の
#                                   文が FAKE_GH_PAST_ERR。FAKE_GH_PAST_DIR_ERR があれば木の object が null で、その文の誤り。commit の
#                                   一覧の sha が b0b0… の commit は、境目の commit (時刻は until。その版のディレクトリを境目で消した
#                                   commit) として答える
#   どの問い合わせにも              FAKE_GH_NOW_ERR があれば now が null で、その文の誤り (type なし)。FAKE_GH_PATHLESS_ERR があれば、
#                                   path の無い誤り (時間切れなど) を足す (gh は終了コード 1)
fake_bin="${work}/fake-bin"
mkdir -p "${fake_bin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
[[ $1 == api && $2 == graphql ]] || { echo "偽の gh: api graphql 以外は知らない: $*" >&2; exit 99; }
shift 2
query=''
declare -A var=()
logged=()
while (($#)); do
  case $1 in
    -f | -F)
      if [[ ${2%%=*} == query ]]; then
        query=${2#*=}
      else
        var[${2%%=*}]=${2#*=}
        logged+=("$2")
      fi
      shift 2
      ;;
    *)
      echo "偽の gh: 知らない引数: $1" >&2
      exit 99
      ;;
  esac
done
past_oid=b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0
asked=()
if [[ ${query} == *'now: object(expression: $tree)'* ]]; then
  asked+=(now)
fi
if [[ ${query} == *' releases: repository(owner: $owner, name: $name)'* ]]; then
  asked+=(releases)
fi
if [[ ${query} == *' past: history(until: $until, first: 1)'* ]]; then
  asked+=(past)
fi
hist=()
while IFS= read -r h; do
  [[ -n ${h} ]] || continue
  hist+=("${h}")
  if [[ ${h} == *since* ]]; then
    asked+=("${h%%:*}(since)")
  else
    asked+=("${h%%:*}")
  fi
done < <(grep -oE 'h[0-9]+: history\(path: \$p[0-9]+, first: 100(, since: \$until)?\)' <<<"${query}")
printf 'graphql %s | %s\n' "${logged[*]}" "${asked[*]}" >>"${FAKE_GH_LOG}"

data='{}'
errors='[]'
stderr=''
# 落ちた所を errors に足す。$1: path (JSON)、$2: 文、$3: type (省いてよい)
fail() {
  errors=$(jq -c --argjson p "$1" --arg m "$2" --arg t "${3-}" \
    '. + [{path: $p, message: $m} + (if $t == "" then {} else {type: $t} end)]' <<<"${errors}")
  stderr=${stderr:-"gh: $2"}
}
# 版 $1 の commit の一覧 (REST の形。無ければ空の一覧)
commits_of() {
  if [[ -n ${FAKE_GH_COMMITS_DIR-} && -f ${FAKE_GH_COMMITS_DIR}/$1 ]]; then
    cat "${FAKE_GH_COMMITS_DIR}/$1"
  else
    echo '[]'
  fi
}

if [[ " ${asked[*]} " == *' now '* ]]; then
  if [[ -n ${FAKE_GH_NOW_ERR-} ]]; then
    data=$(jq -c '.winget.now = null' <<<"${data}")
    fail '["winget","now"]' "${FAKE_GH_NOW_ERR}"
  elif [[ ${FAKE_GH_CONTENTS_RC:-0} != 0 && ${FAKE_GH_CONTENTS_ERR-} == *'HTTP 404'* ]]; then
    data=$(jq -c '.winget.now = null' <<<"${data}")
  elif [[ ${FAKE_GH_CONTENTS_RC:-0} != 0 ]]; then
    [[ -z ${FAKE_GH_CONTENTS-} ]] || printf '%s\n' "${FAKE_GH_CONTENTS}"
    [[ -z ${FAKE_GH_CONTENTS_ERR-} ]] || printf '%s\n' "${FAKE_GH_CONTENTS_ERR}" >&2
    exit "${FAKE_GH_CONTENTS_RC}"
  elif ! jq -e 'type == "array"' <<<"${FAKE_GH_CONTENTS-}" &>/dev/null; then
    printf '%s\n' "${FAKE_GH_CONTENTS-}"
    exit 0
  else
    data=$(jq -c --argjson c "${FAKE_GH_CONTENTS}" \
      '.winget.now = {entries: [$c[] | {name, type: (if .type == "dir" then "tree" else "blob" end)}]}' <<<"${data}")
  fi
fi

if [[ " ${asked[*]} " == *' releases '* ]]; then
  if [[ ${FAKE_GH_RELEASES_RC:-0} != 0 ]]; then
    data=$(jq -c '.releases = null' <<<"${data}")
    fail '["releases"]' "${FAKE_GH_RELEASES_ERR-}"
  elif ! jq -e 'type == "array"' <<<"${FAKE_GH_RELEASES-}" &>/dev/null; then
    data=$(jq -c --arg r "${FAKE_GH_RELEASES-}" '.releases = {releases: {nodes: $r}}' <<<"${data}")
  else
    assets=false
    if [[ ${query} == *'releaseAssets(first: 100) { nodes { name } }'* ]]; then
      assets=true
    fi
    data=$(jq -c --argjson r "${FAKE_GH_RELEASES}" --argjson n "${var[first]}" --argjson assets "${assets}" '
      .releases = {releases: {nodes: [$r[0:$n][]
        | {tagName: .tag_name, publishedAt: .published_at, isDraft: .draft, isPrerelease: .prerelease, url: .html_url}
          + (if $assets then {releaseAssets: {nodes: [.assets[]? | {name}]}} else {} end)]}}' <<<"${data}")
  fi
fi

if ((${#hist[@]})) || [[ " ${asked[*]} " == *' past '* ]]; then
  if [[ ${FAKE_GH_COMMITS_RC:-0} != 0 ]]; then
    [[ -z ${FAKE_GH_COMMITS_ERR-} ]] || printf '%s\n' "${FAKE_GH_COMMITS_ERR}" >&2
    exit "${FAKE_GH_COMMITS_RC}"
  fi
  object='{}'
  if [[ " ${asked[*]} " == *' past '* ]]; then
    if [[ -n ${FAKE_GH_PAST_ERR-} ]]; then
      object=$(jq -c '.past = null' <<<"${object}")
      fail '["winget","object","past"]' "${FAKE_GH_PAST_ERR}"
    else
      entries='[]'
      if [[ ${FAKE_GH_CONTENTS_RC:-0} == 0 ]] && jq -e 'type == "array"' <<<"${FAKE_GH_CONTENTS-}" &>/dev/null; then
        while IFS= read -r n; do
          first=$(commits_of "${n}" | jq -r --arg b "${past_oid}" '
            [if type == "array" then .[] else empty end | select(.sha != $b)] | if length > 0 then last.commit.committer.date else "" end' 2>/dev/null)
          if [[ -z ${first} ]] \
            || jq -en --arg a "${first}" --arg u "${var[until]}" '($a | fromdateiso8601) <= ($u | fromdateiso8601)' >/dev/null; then
            entries=$(jq -c --arg n "${n}" '. + [{name: $n, type: "tree"}]' <<<"${entries}")
          fi
        done < <(jq -r '.[] | select(.type == "dir") | .name' <<<"${FAKE_GH_CONTENTS}")
      fi
      if [[ -n ${FAKE_GH_PAST_DIR_ERR-} ]]; then
        object=$(jq -c --arg oid "${past_oid}" --arg u "${var[until]}" \
          '.past = {nodes: [{oid: $oid, committedDate: $u, dir: {object: null}}]}' <<<"${object}")
        fail '["winget","object","past","nodes",0,"dir","object"]' "${FAKE_GH_PAST_DIR_ERR}"
      elif [[ ${entries} == '[]' ]]; then
        object=$(jq -c --arg oid "${past_oid}" --arg u "${var[until]}" \
          '.past = {nodes: [{oid: $oid, committedDate: $u, dir: null}]}' <<<"${object}")
        fail '["winget","object","past","nodes",0,"dir"]' "Could not resolve file for path '${var[dir]}'." NOT_FOUND
      else
        object=$(jq -c --arg oid "${past_oid}" --arg u "${var[until]}" --argjson e "${entries}" \
          '.past = {nodes: [{oid: $oid, committedDate: $u, dir: {object: {entries: $e}}}]}' <<<"${object}")
      fi
    fi
  fi
  for h in "${hist[@]}"; do
    alias=${h%%:*}
    path=${var[p${alias#h}]}
    v=${path##*/}
    since=''
    if [[ ${h} == *since* ]]; then
      since=${var[until]}
    fi
    if [[ ${v} == "${FAKE_GH_BROKEN_VERSION-}" ]]; then
      object=$(jq -c --arg a "${alias}" '.[$a] = null' <<<"${object}")
      fail "[\"winget\",\"object\",\"${alias}\"]" "${FAKE_GH_BROKEN_MSG-}"
      continue
    fi
    c=$(commits_of "${v}")
    if ! jq -e 'type == "array"' <<<"${c}" &>/dev/null; then
      printf '%s\n' "${c}"
      exit 0
    fi
    nodes=$(jq -c --arg b "${past_oid}" --arg u "${var[until]-}" --arg since "${since}" '
      [.[] | {oid: .sha, committedDate: (if .sha == $b and $u != "" then $u else .commit.committer.date end)}
        | select($since == "" or ((.committedDate | fromdateiso8601) >= ($since | fromdateiso8601)))]' <<<"${c}")
    object=$(jq -c --arg a "${alias}" --argjson n "${nodes}" '.[$a] = {nodes: $n}' <<<"${object}")
  done
  data=$(jq -c --argjson o "${object}" '.winget.object = $o' <<<"${data}")
fi

if [[ -n ${FAKE_GH_PATHLESS_ERR-} ]]; then
  errors=$(jq -c --arg m "${FAKE_GH_PATHLESS_ERR}" '. + [{message: $m}]' <<<"${errors}")
  stderr=${stderr:-"gh: ${FAKE_GH_PATHLESS_ERR}"}
fi
jq -cn --argjson d "${data}" --argjson e "${errors}" '{data: $d} + (if ($e | length) > 0 then {errors: $e} else {} end)'
if [[ ${errors} != '[]' ]]; then
  printf '%s\n' "${stderr}" >&2
  exit 1
fi
exit 0
EOF
} >"${fake_bin}/gh"
chmod +x "${fake_bin}/gh"

# 今つくっているケースのパッケージ (節ごとに変える)。new_case・contents_json・run が読む
pkg=openssh

# パッケージごとの winget-pkgs の manifest のディレクトリと、ps1 の名前 (script はディレクトリを ps1 の
# パッケージ ID から組むので、ここでは本物の値をそのまま書く)
manifest_dir_of() {
  case $1 in
    openssh) echo manifests/m/Microsoft/OpenSSH/Preview ;;
    google-japanese-input) echo manifests/g/Google/JapaneseIME ;;
    ntn) echo manifests/n/Notion/ntn ;;
    claude-code) echo manifests/a/Anthropic/ClaudeCode ;;
    tailscale) echo manifests/t/Tailscale/Tailscale ;;
    ghq) echo manifests/x/x-motemen/ghq ;;
    fzf) echo manifests/j/junegunn/fzf ;;
    starship) echo manifests/s/Starship/Starship ;;
    mise) echo manifests/j/jdx/mise ;;
    agy) echo manifests/g/Google/AntigravityCLI ;;
    thorium) echo manifests/e/EDRLab/Thorium ;;
    orca) echo manifests/s/StablyAI/Orca ;;
    glab) echo manifests/g/GLab/GLab ;;
    git) echo manifests/g/Git/Git ;;
    gh) echo manifests/g/GitHub/cli ;;
    vs-buildtools) echo manifests/m/Microsoft/VisualStudio/2022/BuildTools ;;
    rustup) echo manifests/r/Rustlang/Rustup ;;
    pwsh) echo manifests/m/Microsoft/PowerShell ;;
  esac
}
ps1_of() {
  case $1 in
    openssh) echo Install-OpenSSH.ps1 ;;
    google-japanese-input) echo Install-GoogleJapaneseInput.ps1 ;;
    ntn) echo Install-Ntn.ps1 ;;
    claude-code) echo Install-ClaudeCode.ps1 ;;
    tailscale) echo Install-Tailscale.ps1 ;;
    ghq) echo Install-Ghq.ps1 ;;
    fzf) echo Install-Fzf.ps1 ;;
    starship) echo Install-Starship.ps1 ;;
    mise) echo Install-Mise.ps1 ;;
    agy) echo Install-Agy.ps1 ;;
    thorium) echo Install-Thorium.ps1 ;;
    orca) echo Install-Orca.ps1 ;;
    glab) echo Install-Glab.ps1 ;;
    git | gh | pwsh | vs-buildtools | rustup) echo Install-Bootstrap.ps1 ;;
  esac
}

# pkg の winget-pkgs の manifest のディレクトリの一覧 (contents API の応答)。
# 引数は版 (ディレクトリ)。file: で始めるとファイルの項目にする
contents_json() {
  local e base='https://api.github.com/repos/microsoft/winget-pkgs' dir
  dir=$(manifest_dir_of "${pkg}")
  for e in "$@"; do
    if [[ ${e} == file:* ]]; then
      jq -n --arg n "${e#file:}" --arg base "${base}" --arg dir "${dir}" '{
        _links: {
          git: ($base + "/git/blobs/0000000000000000000000000000000000000000"),
          html: ("https://github.com/microsoft/winget-pkgs/blob/master/" + $dir + "/" + $n),
          self: ($base + "/contents/" + $dir + "/" + $n + "?ref=master")
        },
        download_url: ("https://raw.githubusercontent.com/microsoft/winget-pkgs/master/" + $dir + "/" + $n),
        git_url: ($base + "/git/blobs/0000000000000000000000000000000000000000"),
        html_url: ("https://github.com/microsoft/winget-pkgs/blob/master/" + $dir + "/" + $n),
        name: $n,
        path: ($dir + "/" + $n),
        sha: "0000000000000000000000000000000000000000",
        size: 123,
        type: "file",
        url: ($base + "/contents/" + $dir + "/" + $n + "?ref=master")
      }'
      continue
    fi
    jq -n --arg v "${e}" --arg base "${base}" --arg dir "${dir}" '{
      _links: {
        git: ($base + "/git/trees/0000000000000000000000000000000000000000"),
        html: ("https://github.com/microsoft/winget-pkgs/tree/master/" + $dir + "/" + $v),
        self: ($base + "/contents/" + $dir + "/" + $v + "?ref=master")
      },
      download_url: null,
      git_url: ($base + "/git/trees/0000000000000000000000000000000000000000"),
      html_url: ("https://github.com/microsoft/winget-pkgs/tree/master/" + $dir + "/" + $v),
      name: $v,
      path: ($dir + "/" + $v),
      sha: "0000000000000000000000000000000000000000",
      size: 0,
      type: "dir",
      url: ($base + "/contents/" + $dir + "/" + $v + "?ref=master")
    }'
  done | jq -s '.'
}

# Win32-OpenSSH の releases (新しい順)。引数は「tag|winget の版|公開日時」で、4 つめに |pre を足すと
# prerelease にする。MSI の名前に winget の版が入る。版が空なら Win64 の MSI を持たない release にする
releases_json() {
  local e tag v at pre
  for e in "$@"; do
    IFS='|' read -r tag v at pre <<<"${e}"
    jq -n --arg tag "${tag}" --arg v "${v}" --arg at "${at}" --arg pre "${pre}" '{
      url: "https://api.github.com/repos/PowerShell/Win32-OpenSSH/releases/1",
      html_url: ("https://github.com/PowerShell/Win32-OpenSSH/releases/tag/" + $tag),
      id: 1,
      tag_name: $tag,
      name: $tag,
      draft: false,
      prerelease: ($pre == "pre"),
      created_at: $at,
      published_at: $at,
      assets: ([
        { name: "OpenSSH-ARM64-v\($v).msi", size: 6295552,
          browser_download_url: "https://github.com/PowerShell/Win32-OpenSSH/releases/download/\($tag)/OpenSSH-ARM64-v\($v).msi",
          digest: "sha256:7a17d0e22d004fb47ca4bfd8fef926fa305de4ebf70a6f3c7a29c39aabef0023" },
        { name: "OpenSSH-Win64-v\($v).msi", size: 6586368,
          browser_download_url: "https://github.com/PowerShell/Win32-OpenSSH/releases/download/\($tag)/OpenSSH-Win64-v\($v).msi",
          digest: "sha256:ddec9c53864280759cf9f74791cefd387100e3946aa849a1c138a4ed1b96b7d9" }
      ] | if $v == "" then [] else . end) + [
        { name: "OpenSSH-Win64.zip", size: 5704583,
          browser_download_url: "https://github.com/PowerShell/Win32-OpenSSH/releases/download/\($tag)/OpenSSH-Win64.zip",
          digest: "sha256:23f50f3458c4c5d0b12217c6a5ddfde0137210a30fa870e98b29827f7b43aba5" }
      ]
    }'
  done | jq -s '.'
}

# anthropics/claude-code の releases (新しい順)。引数は「tag|公開日時」(3 つめに |pre を足すと prerelease にする)。
# 本物は版ごとに 1 つ出し、成果物は付けない (配布物は downloads.claude.ai)
claude_releases_json() {
  local e tag at pre
  for e in "$@"; do
    IFS='|' read -r tag at pre <<<"${e}"
    jq -n --arg tag "${tag}" --arg at "${at}" --arg pre "${pre}" '{
      url: "https://api.github.com/repos/anthropics/claude-code/releases/262000000",
      html_url: ("https://github.com/anthropics/claude-code/releases/tag/" + $tag),
      id: 262000000,
      tag_name: $tag,
      target_commitish: "main",
      name: $tag,
      draft: false,
      prerelease: ($pre == "pre"),
      created_at: $at,
      published_at: $at,
      assets: [],
      body: "## What'"'"'s changed\n\n- Bug fixes"
    }'
  done | jq -s '.'
}

# git-for-windows/git・cli/cli の releases (新しい順)。$1: repo (owner/name)、残り: 「tag|公開日時」(3 つめに |pre を足すと
# prerelease にする)。成果物は読まないので付けない
plain_releases_json() {
  local repo=$1 e tag at pre
  shift
  for e in "$@"; do
    IFS='|' read -r tag at pre <<<"${e}"
    jq -n --arg repo "${repo}" --arg tag "${tag}" --arg at "${at}" --arg pre "${pre}" '{
      url: ("https://api.github.com/repos/" + $repo + "/releases/1"),
      html_url: ("https://github.com/" + $repo + "/releases/tag/" + $tag),
      id: 1,
      tag_name: $tag,
      name: $tag,
      draft: false,
      prerelease: ($pre == "pre"),
      created_at: $at,
      published_at: $at,
      assets: []
    }'
  done | jq -s '.'
}

# winget-pkgs の commits?path=… の応答 (新しい順)。$1: 版 (commit の文面に入る)、残り: commit の日時
commits_json() {
  local v=$1 at
  shift
  for at in "$@"; do
    jq -n --arg v "${v}" --arg at "${at}" '{
      sha: "db251aa80450d385a0abeb14309da3363c220126",
      node_id: "C_kwDOC8Ivn9oAKGRiMjUxYWE4MDQ1MGQzODVhMGFiZWIxNDMwOWRhMzM2M2MyMjAxMjY",
      commit: {
        author: { name: "spectopo", email: "175387142+spectopo@users.noreply.github.com", date: $at },
        committer: { name: "GitHub", email: "noreply@github.com", date: $at },
        message: ("New version: Google.JapaneseIME version " + $v + " (#409753)"),
        tree: {
          sha: "bab6f9cf627169696570c7036fe6e22f3f2e0ff7",
          url: "https://api.github.com/repos/microsoft/winget-pkgs/git/trees/bab6f9cf627169696570c7036fe6e22f3f2e0ff7"
        },
        url: "https://api.github.com/repos/microsoft/winget-pkgs/git/commits/db251aa80450d385a0abeb14309da3363c220126",
        comment_count: 0,
        verification: { verified: true, reason: "valid", signature: null, payload: null, verified_at: $at }
      },
      url: "https://api.github.com/repos/microsoft/winget-pkgs/commits/db251aa80450d385a0abeb14309da3363c220126",
      html_url: "https://github.com/microsoft/winget-pkgs/commit/db251aa80450d385a0abeb14309da3363c220126",
      comments_url: "https://api.github.com/repos/microsoft/winget-pkgs/commits/db251aa80450d385a0abeb14309da3363c220126/comments",
      author: { login: "spectopo", id: 175387142, node_id: "U_kgDOCnQyBg", type: "User", user_view_type: "public", site_admin: false },
      committer: { login: "web-flow", id: 19864447, node_id: "MDQ6VXNlcjE5ODY0NDQ3", type: "User", user_view_type: "public", site_admin: false },
      parents: [ {
        sha: "bcae2a61a18c3ac5cebc05e518db2908c9723a5d",
        url: "https://api.github.com/repos/microsoft/winget-pkgs/commits/bcae2a61a18c3ac5cebc05e518db2908c9723a5d",
        html_url: "https://github.com/microsoft/winget-pkgs/commit/bcae2a61a18c3ac5cebc05e518db2908c9723a5d"
      } ]
    }'
  done | jq -s '.'
}

# 猶予 (30 日) の境目を確かめる日時。ago N は、出てからの日数が N になる日時。ちょうど N 日前にすると、
# script が日数を数えるまでの間に時計が 1 秒戻るだけで N - 1 日になる (手元で 8 本並べて流したとき、
# 40 日が 39 日になって落ちた)。半日ずらし、どちらへ時計がずれても日数が変わらないようにする
ago() { date -u -d "-$1 day -12 hour" +%Y-%m-%dT%H:%M:%SZ; }
at29=$(ago 29)
# ago と同じ日数で、6 時間早く出た日時 (同じ日の build の前後を作る)
ago_earlier() { date -u -d "-$1 day -18 hour" +%Y-%m-%dT%H:%M:%SZ; }

# 今の winget-pkgs と GitHub の releases (2026-10-15) と、その上に 10.1.0.0 / 10.2.0.0 が出た後。
# 本物の contents API は名前の文字列順に並べて返す
winget_now=$(contents_json 10.0.0.0 9.5.0.0 9.8.0.0 9.8.1.0 9.8.2.0 9.8.3.0)
winget_101=$(contents_json 10.0.0.0 10.1.0.0 9.5.0.0 9.8.0.0 9.8.1.0 9.8.2.0 9.8.3.0)
winget_102=$(contents_json 10.0.0.0 10.1.0.0 10.2.0.0 9.5.0.0 9.8.0.0 9.8.1.0 9.8.2.0 9.8.3.0)
rel_100='10.0.0.0p2-Preview|10.0.0.0|2025-10-27T18:58:57Z'
rel_983='v9.8.3.0p2-Preview|9.8.3.0|2025-04-18T17:51:11Z'
rel_101='v10.1.0.0p1-Preview|10.1.0.0|2026-03-02T18:00:00Z'
rel_102='v10.2.0.0p1-Preview|10.2.0.0|2026-06-01T18:00:00Z'
releases_now=$(releases_json "${rel_100}" "${rel_983}")
releases_101=$(releases_json "${rel_101}" "${rel_100}" "${rel_983}")
releases_102=$(releases_json "${rel_102}" "${rel_101}" "${rel_100}")
# rel <版> <公開日時> は releases_json の 1 件
rel() { printf 'v%sp1-Preview|%s|%s' "$1" "$1" "$2"; }
# 昨日出た 10.1.0.0 (まだ winget に載っていなくてよい)・Win64 の MSI を持たない 10.1.0.0
releases_101_recent=$(releases_json "$(rel 10.1.0.0 "$(ago 1)")" "${rel_100}" "${rel_983}")
releases_101_nomsi=$(releases_json 'v10.1.0.0p1-Preview||2026-03-02T18:00:00Z' "${rel_100}" "${rel_983}")
not_found='{"message":"Not Found","documentation_url":"https://docs.github.com/rest/repos/contents#get-repository-content","status":"404"}'

# Install-OpenSSH.ps1 の形。$1: 書き先、$2: 固定した版 (空なら -Version の行を書かない)、
# $3: パッケージ ID (- なら $packageId の行を書かない)
write_openssh_ps1() {
  {
    printf '\xef\xbb\xbf<#\n.SYNOPSIS\nWin32-OpenSSH を、決めた版に揃える。\n#>\n'
    printf '[CmdletBinding()]\nparam(\n'
    if [[ -n $2 ]]; then
      printf "    [string]\$Version = '%s',\n" "$2"
    fi
    # shellcheck disable=SC2016 # PowerShell の $Check などを文字のまま書く
    printf '    [switch]$Check,\n    [switch]$Force,\n    [string]$LogPath\n)\n\n'
    # shellcheck disable=SC2016
    printf 'function Invoke-InstallOpenSsh {\n    param([string]$Version, [switch]$Check, [switch]$Force, [string]$LogPath)\n'
    if [[ $3 != - ]]; then
      printf "    \$packageId = '%s'\n" "$3"
    fi
    # shellcheck disable=SC2016
    printf '    $installDir = Join-Path $env:ProgramFiles '"'"'OpenSSH'"'"'\n}\n'
  } >"$1"
}

# Install-GoogleJapaneseInput.ps1 の形。引数は write_openssh_ps1 と同じ
write_gime_ps1() {
  {
    printf '\xef\xbb\xbf<#\n.SYNOPSIS\nWindows の Google 日本語入力 (winget の Google.JapaneseIME) を、決めた版に揃える。\n#>\n'
    printf '[CmdletBinding()]\nparam(\n'
    if [[ -n $2 ]]; then
      printf "    [string]\$Version = '%s',\n" "$2"
    fi
    # shellcheck disable=SC2016
    printf '    [switch]$Check,\n    [switch]$IfMissing\n)\n\n'
    # shellcheck disable=SC2016
    printf 'function Invoke-InstallGoogleJapaneseInput {\n    param([string]$Version, [switch]$Check, [switch]$IfMissing)\n'
    if [[ $3 != - ]]; then
      printf "    \$packageId = '%s'\n" "$3"
    fi
    # shellcheck disable=SC2016
    printf '    $target = ConvertTo-GoogleImeVersion -Text $Version\n}\n'
  } >"$1"
}

# Install-Ntn.ps1 の形 ($packageId は関数の中)。引数は write_openssh_ps1 と同じ
write_ntn_ps1() {
  {
    printf '\xef\xbb\xbf<#\n.SYNOPSIS\nWindows の ntn (Notion の CLI。winget の Notion.ntn) を、決めた版に揃える。\n#>\n'
    printf '[CmdletBinding()]\nparam(\n'
    if [[ -n $2 ]]; then
      printf "    [string]\$Version = '%s',\n" "$2"
    fi
    # shellcheck disable=SC2016
    printf '    [switch]$Check,\n    [switch]$IfMissing\n)\n\n'
    # shellcheck disable=SC2016
    printf 'function Get-WingetCommands {\n    param([string]$Plan, [string]$PackageId, [string]$Version)\n}\n\n'
    # shellcheck disable=SC2016
    printf 'function Invoke-InstallNtn {\n    param([string]$Version, [switch]$Check, [switch]$IfMissing)\n'
    if [[ $3 != - ]]; then
      printf "    \$packageId = '%s'\n" "$3"
    fi
    printf '}\n'
  } >"$1"
}

# Install-ClaudeCode.ps1 の形 ($packageId は関数の中)。引数は write_openssh_ps1 と同じ
write_claude_code_ps1() {
  {
    printf '\xef\xbb\xbf<#\n.SYNOPSIS\nWindows の Claude Code (winget の Anthropic.ClaudeCode) を、決めた版に揃える。\n#>\n'
    printf '[CmdletBinding()]\nparam(\n'
    if [[ -n $2 ]]; then
      printf "    [string]\$Version = '%s',\n" "$2"
    fi
    # shellcheck disable=SC2016
    printf '    [switch]$Check,\n    [switch]$IfMissing\n)\n\n'
    # shellcheck disable=SC2016
    printf 'function Invoke-InstallClaudeCode {\n    param([string]$Version, [switch]$Check, [switch]$IfMissing)\n'
    if [[ $3 != - ]]; then
      printf "    \$packageId = '%s'\n" "$3"
    fi
    printf '}\n'
  } >"$1"
}

# Install-Tailscale.ps1 の形 ($packageId は関数の中)。引数は write_openssh_ps1 と同じ
write_tailscale_ps1() {
  {
    printf '\xef\xbb\xbf<#\n.SYNOPSIS\nWindows の Tailscale (winget の Tailscale.Tailscale) を、決めた版で入れる。\n#>\n'
    printf '[CmdletBinding()]\nparam(\n'
    if [[ -n $2 ]]; then
      printf "    [string]\$Version = '%s',\n" "$2"
    fi
    # shellcheck disable=SC2016
    printf '    [switch]$Check,\n    [switch]$IfMissing\n)\n\n'
    # shellcheck disable=SC2016
    printf 'function Invoke-InstallTailscale {\n    param([string]$Version, [switch]$Check, [switch]$IfMissing)\n'
    if [[ $3 != - ]]; then
      printf "    \$packageId = '%s'\n" "$3"
    fi
    printf '}\n'
  } >"$1"
}

# Install-Ghq.ps1・Install-Fzf.ps1 の形 (Install-Ntn.ps1 と同じ作り。$packageId は関数の中)。$1・$2・$3 は write_openssh_ps1 と同じ。
# $4: 道具の名前 (Ghq・Fzf。関数の名前の後ろ)
write_portable_ps1() {
  {
    printf '\xef\xbb\xbf<#\n.SYNOPSIS\nWindows の %s を、決めた版に揃える。\n#>\n' "$4"
    printf '[CmdletBinding()]\nparam(\n'
    if [[ -n $2 ]]; then
      printf "    [string]\$Version = '%s',\n" "$2"
    fi
    # shellcheck disable=SC2016
    printf '    [switch]$Check,\n    [switch]$IfMissing\n)\n\n'
    # shellcheck disable=SC2016
    printf 'function Get-WingetCommands {\n    param([string]$Plan, [string]$PackageId, [string]$Version)\n}\n\n'
    printf 'function Invoke-Install%s {\n' "$4"
    # shellcheck disable=SC2016
    printf '    param([string]$Version, [switch]$Check, [switch]$IfMissing)\n'
    if [[ $3 != - ]]; then
      printf "    \$packageId = '%s'\n" "$3"
    fi
    printf '}\n'
  } >"$1"
}

# win/bootstrap/Install-Bootstrap.ps1 の形 (param に 5 つの版が並び、ID の変数は関数の中に 5 つ並ぶ)。$1: 書き先、
# $2: 今の pkg の固定した版 (空ならその param の行を書かない)、$3: 今の pkg のパッケージ ID (- ならその変数の行を書かない)。
# ほかの道具の行は本物の値で書く
write_bootstrap_ps1() {
  local name var ver id line
  {
    printf '\xef\xbb\xbf<#\n.SYNOPSIS\n新しい Windows で最初に流す setup。\n#>\n'
    printf '[CmdletBinding()]\nparam(\n'
    for line in 'git|GitVersion|2.56.0.4' 'gh|GhVersion|2.103.3' 'pwsh|PwshVersion|7.6.10.0' 'vs-buildtools|VsBuildToolsVersion|17.14.44' 'rustup|RustupVersion|1.29.3'; do
      IFS='|' read -r name var ver <<<"${line}"
      if [[ ${name} == "${pkg}" ]]; then
        [[ -n $2 ]] || continue
        ver=$2
      fi
      printf "    [string]\$%s = '%s',\n" "${var}" "${ver}"
    done
    # shellcheck disable=SC2016 # PowerShell の $Check などを文字のまま書く
    printf '    [switch]$Check\n)\n\n'
    # shellcheck disable=SC2016
    printf 'function Get-WingetInstallArguments {\n    param([string]$PackageId, [string]$Version, [string[]]$Extra)\n}\n\n'
    # shellcheck disable=SC2016
    printf 'function Get-BootstrapPackages {\n    param([string]$GitVersion, [string]$GhVersion, [string]$VsBuildToolsVersion, [string]$RustupVersion, [string]$Arch)\n'
    for line in 'git|gitPackageId|Git.Git' 'gh|ghPackageId|GitHub.cli' 'pwsh|pwshPackageId|Microsoft.PowerShell' 'vs-buildtools|vsBuildToolsPackageId|Microsoft.VisualStudio.2022.BuildTools' 'rustup|rustupPackageId|Rustlang.Rustup'; do
      IFS='|' read -r name var id <<<"${line}"
      if [[ ${name} == "${pkg}" ]]; then
        [[ $3 != - ]] || continue
        id=$3
      fi
      printf "    \$%s = '%s'\n" "${var}" "${id}"
    done
    printf '}\n'
  } >"$1"
}

# 1 ケースぶんのディレクトリを作る。パッケージは今の pkg で、ps1 は本物と同じく BOM 付き。
#   $1: 名前、$2: 固定した版 (空なら -Version の行を書かない)、$3: 見送りの一覧の中身 (- なら作らない)、
#   $4: パッケージ ID (省くと pkg の本物の ID、- なら $packageId の行を書かない)
new_case() {
  local d="${work}/$1" id=${4:-}
  mkdir -p "${d}"
  printf '%s\n' "${pkg}" >"${d}/pkg"
  case ${pkg} in
    openssh) write_openssh_ps1 "${d}/Install-OpenSSH.ps1" "$2" "${id:-Microsoft.OpenSSH.Preview}" ;;
    google-japanese-input) write_gime_ps1 "${d}/Install-GoogleJapaneseInput.ps1" "$2" "${id:-Google.JapaneseIME}" ;;
    ntn) write_ntn_ps1 "${d}/Install-Ntn.ps1" "$2" "${id:-Notion.ntn}" ;;
    claude-code) write_claude_code_ps1 "${d}/Install-ClaudeCode.ps1" "$2" "${id:-Anthropic.ClaudeCode}" ;;
    tailscale) write_tailscale_ps1 "${d}/Install-Tailscale.ps1" "$2" "${id:-Tailscale.Tailscale}" ;;
    ghq) write_portable_ps1 "${d}/Install-Ghq.ps1" "$2" "${id:-x-motemen.ghq}" Ghq ;;
    fzf) write_portable_ps1 "${d}/Install-Fzf.ps1" "$2" "${id:-junegunn.fzf}" Fzf ;;
    starship) write_portable_ps1 "${d}/Install-Starship.ps1" "$2" "${id:-Starship.Starship}" Starship ;;
    mise) write_portable_ps1 "${d}/Install-Mise.ps1" "$2" "${id:-jdx.mise}" Mise ;;
    agy) write_portable_ps1 "${d}/Install-Agy.ps1" "$2" "${id:-Google.AntigravityCLI}" Agy ;;
    thorium) write_portable_ps1 "${d}/Install-Thorium.ps1" "$2" "${id:-EDRLab.Thorium}" Thorium ;;
    orca) write_portable_ps1 "${d}/Install-Orca.ps1" "$2" "${id:-StablyAI.Orca}" Orca ;;
    glab) write_portable_ps1 "${d}/Install-Glab.ps1" "$2" "${id:-GLab.GLab}" Glab ;;
    git) write_bootstrap_ps1 "${d}/Install-Bootstrap.ps1" "$2" "${id:-Git.Git}" ;;
    gh) write_bootstrap_ps1 "${d}/Install-Bootstrap.ps1" "$2" "${id:-GitHub.cli}" ;;
    vs-buildtools) write_bootstrap_ps1 "${d}/Install-Bootstrap.ps1" "$2" "${id:-Microsoft.VisualStudio.2022.BuildTools}" ;;
    rustup) write_bootstrap_ps1 "${d}/Install-Bootstrap.ps1" "$2" "${id:-Rustlang.Rustup}" ;;
    pwsh) write_bootstrap_ps1 "${d}/Install-Bootstrap.ps1" "$2" "${id:-Microsoft.PowerShell}" ;;
  esac
  if [[ $3 != - ]]; then
    printf '%s\n' "$3" >"${d}/skipped-versions.txt"
  fi
  : >"${d}/gh-calls"
  echo "${d}"
}

# Google 日本語入力の版 $2 のディレクトリの commit の一覧を、ケース $1 の偽の gh に持たせる。
# 残り: commit の日時 (新しい順。最後がその版を足した commit)
put_commits() {
  local d=$1 v=$2
  shift 2
  mkdir -p "${d}/commits"
  commits_json "${v}" "$@" >"${d}/commits/${v}"
}

# $1: ケースのディレクトリ、$2: 1 なら偽の gh を PATH に置かない、残り: script の引数 (そのまま渡す)。
# 環境変数 (FAKE_GH_*・GITHUB_ACTIONS_FOR_TEST・GRACE_DAYS_FOR_TEST・SCRIPT_FOR_TEST) は呼び出し側で付ける。
run_args() {
  local d=$1 nogh=$2
  shift 2
  local path="${fake_bin}:${sys_bin}"
  if [[ ${nogh} == 1 ]]; then
    path="${sys_bin}"
  fi
  env PATH="${path}" FAKE_GH_LOG="${d}/gh-calls" FAKE_GH_COMMITS_DIR="${d}/commits" \
    GITHUB_ACTIONS="${GITHUB_ACTIONS_FOR_TEST-}" CHECK_WINGET_VERSION_GRACE_DAYS="${GRACE_DAYS_FOR_TEST-}" \
    "${BASH}" "${SCRIPT_FOR_TEST:-${script}}" "$@" >"${d}/out" 2>"${d}/err"
  echo $? >"${d}/rc"
}

# run_args と同じだが、script の引数を渡さなければ、ケースのパッケージの名前・ps1・skipped-versions.txt を渡す
run() {
  local d=$1 nogh=$2 p
  shift 2
  if (($# == 0)); then
    p=$(<"${d}/pkg")
    set -- "${p}" "${d}/$(ps1_of "${p}")" "${d}/skipped-versions.txt"
  fi
  run_args "${d}" "${nogh}" "$@"
}

rc() { cat "$1/rc"; }
outerr() { cat "$1/out" "$1/err"; }
calls() { cat "$1/gh-calls"; }
gh_called() { [[ -s $1/gh-calls ]]; }

# 判定の grep -q はパイプで受けず、ファイルを直に読む。outerr を grep -q へパイプでつなぐと、grep が
# out で合って先に抜けたあと cat が err を書こうとして SIGPIPE (141) で終わり、pipefail で「合わない」
# に見える (CI の混んだランナーで実際に落ちた)。$1: ケースのディレクトリ、残り: grep の引数
seen() {
  local d=$1
  shift
  grep -q "$@" "${d}/out" "${d}/err"
}
seen_out() {
  local d=$1
  shift
  grep -q "$@" "${d}/out"
}
called() {
  local d=$1
  shift
  grep -q "$@" "${d}/gh-calls"
}

echo "== check-winget-version.sh: ${script}"

echo "-- openssh"
pkg=openssh

# 1. 固定した版が winget-pkgs の最新: exit 0、⚠ は出さない。9.8.3.0 を 10.0.0.0 より新しいと読まない
d=$(new_case t1 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_now}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F '10.0.0.0'; then
  ok "固定した版が最新なら exit 0 で ⚠ を出さない (9.8.3.0 は 10.0.0.0 より古いと読む)"
else
  ng "最新" "rc=$(rc "${d}") $(outerr "${d}")"
fi
if called "${d}" -F 'tree=master:manifests/m/Microsoft/OpenSSH/Preview '; then
  ok "Microsoft.OpenSSH.Preview なら winget-pkgs の manifests/m/Microsoft/OpenSSH/Preview を読む"
else
  ng "読む場所が違う" "calls=$(calls "${d}")"
fi

# 2. winget-pkgs の場所は Install-OpenSSH.ps1 のパッケージ ID から組む (ID を移したら、見る場所も移る)
d=$(new_case t2 10.0.0.0 - Microsoft.OpenSSH.Beta)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_now}" run "${d}" 0
if called "${d}" -F 'tree=master:manifests/m/Microsoft/OpenSSH/Beta '; then
  ok "winget-pkgs の場所は Install-OpenSSH.ps1 のパッケージ ID から組む"
else
  ng "パッケージ ID から組んでいない" "calls=$(calls "${d}") $(outerr "${d}")"
fi

# 3. 固定した版より新しい版があり、GitHub に出て 30 日を過ぎた: exit 1。版・release notes の URL・
#    見送りの一覧の場所を出す
d=$(new_case t3 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES="${releases_101}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.1\.0\.0' \
  && seen "${d}" -F 'https://github.com/PowerShell/Win32-OpenSSH/releases/tag/v10.1.0.0p1-Preview' \
  && seen "${d}" -F 'skipped-versions.txt'; then
  ok "新しい版が 30 日を過ぎていれば exit 1 で、版・release notes の URL・見送りの一覧の場所を出す"
else
  ng "新しい版がある" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 3b. 猶予の境目: GitHub に出て 29 日の新しい版は、まだ知らせない (exit 0)。版・出た日・あと何日で
#     知らせるかを 1 行に出す。新しい版が無いとは言わない。GitHub Actions の外では :: の行を出さない
d=$(new_case t3b 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.1.0.0 "${at29}")" "${rel_100}" "${rel_983}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && ! seen "${d}" '^::' \
  && seen "${d}" "10\\.1\\.0\\.0.*${at29:0:10}.*あと 1 日" \
  && ! seen "${d}" '見送っていないものは winget にも GitHub にも無い'; then
  ok "GitHub に出て 29 日の新しい版は exit 0 で待ち、版・出た日・あと 1 日を 1 行に出す"
else
  ng "29 日の新しい版" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 3c. 猶予の境目: GitHub に出て 30 日たった新しい版は知らせる (exit 1)
d=$(new_case t3c 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.1.0.0 "$(ago 30)")" "${rel_100}" "${rel_983}") run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.1\.0\.0'; then
  ok "GitHub に出て 30 日たった新しい版は exit 1 で知らせる"
else
  ng "30 日の新しい版" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 3d. 新しい版がいくつかあるときは、いちばん早く出た版から数える (25 日前の 10.1.0.0 から数えて、あと 5 日。
#     5 日前の 10.2.0.0 から数えると、あと 25 日になってしまう)
d=$(new_case t3d 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_102}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.2.0.0 "$(ago 5)")" "$(rel 10.1.0.0 "$(ago 25)")" "${rel_100}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' \
  && seen "${d}" '10\.1\.0\.0.*あと 5 日' && seen "${d}" '10\.2\.0\.0.*あと 5 日'; then
  ok "新しい版がいくつかあるときは、いちばん早く出た版から数える (あと 5 日)"
else
  ng "いくつかの新しい版 (待つ)" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 3e. いちばん早い版が 30 日を過ぎたら、あとから出た版がまだ新しくても知らせる。どちらの版も出す
d=$(new_case t3e 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_102}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.2.0.0 "$(ago 5)")" "$(rel 10.1.0.0 "$(ago 31)")" "${rel_100}") run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.1\.0\.0' && seen "${d}" '⚠.*10\.2\.0\.0'; then
  ok "いちばん早い版が 30 日を過ぎたら、あとから出た版が新しくても exit 1 で両方を知らせる"
else
  ng "いくつかの新しい版 (知らせる)" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 3f. 見送った版は数えない: 40 日前の 10.1.0.0 を見送ったら、5 日前の 10.2.0.0 から数えて、あと 25 日
d=$(new_case t3f 10.0.0.0 '10.1.0.0 1Password の agent に繋がらない')
FAKE_GH_CONTENTS="${winget_102}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.2.0.0 "$(ago 5)")" "$(rel 10.1.0.0 "$(ago 40)")" "${rel_100}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" '10\.2\.0\.0.*あと 25 日'; then
  ok "見送った版は数えず、見送っていない版のうちいちばん早く出たものから数える (あと 25 日)"
else
  ng "見送った版を数えた" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 4. 新しい版を見送った: exit 0 で、見送った理由を出す。ps1 が CRLF でも読める
d=$(new_case t4 10.0.0.0 $'# 見送った版\n\n10.1.0.0  1Password の agent に繋がらない (TKT-999)')
sed -i 's/$/\r/' "${d}/Install-OpenSSH.ps1"
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES="${releases_101}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' \
  && seen "${d}" -F '1Password の agent に繋がらない (TKT-999)'; then
  ok "新しい版が見送りの一覧にあれば exit 0 で、見送った理由を出す (ps1 が CRLF でも読む)"
else
  ng "見送った" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 5. 見送りの一覧が BOM 付き・CRLF でも読める (win/ の ps1 は BOM 付きで保存する決まりなので取り違えやすい)
d=$(new_case t5 10.0.0.0 -)
printf '\xef\xbb\xbf# 見送った版\r\n10.1.0.0 MSI が ssh-agent を自動に戻す\r\n' >"${d}/skipped-versions.txt"
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES="${releases_101}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && seen "${d}" 'MSI が ssh-agent を自動に戻す)$'; then
  ok "見送りの一覧が BOM 付き・CRLF でも読み、理由に CR を残さない"
else
  ng "BOM 付き・CRLF の見送りの一覧" "rc=$(rc "${d}") $(outerr "${d}" | od -c | head -20)"
fi

# 6. 見送りは版ごと: 10.2.0.0 だけ見送っても、10.1.0.0 は知らせる
d=$(new_case t6 10.0.0.0 '10.2.0.0 MSI が ssh-agent を消す')
FAKE_GH_CONTENTS="${winget_102}" FAKE_GH_RELEASES="${releases_102}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.1\.0\.0' && ! seen "${d}" '⚠.*10\.2\.0\.0'; then
  ok "見送りは版ごと (10.2.0.0 を見送っても、見送っていない 10.1.0.0 は知らせる)"
else
  ng "見送りは版ごと" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 7. 新しい版の release が GitHub に見つからない: 出た日が分からないので待たずに知らせ (exit 1)、
#    releases の一覧の URL を代わりに出す
d=$(new_case t7 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES="${releases_now}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*出た日が分からない' \
  && seen "${d}" '10\.1\.0\.0.*https://github\.com/PowerShell/Win32-OpenSSH/releases$'; then
  ok "新しい版の release が見つからなければ、出た日が分からないので待たずに exit 1 で、releases の一覧の URL を出す"
else
  ng "release が見つからない" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 8. release の一覧が取れず、新しい版が GitHub に出た日が分からない: 猶予の中かを決められないので exit 2
#    (API の失敗は新しい版の知らせではないので、⚠ で「上げるか見送るか」を迫らない)
d=$(new_case t8 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES_ERR='gh: HTTP 502' FAKE_GH_RELEASES_RC=1 run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && ! seen "${d}" '⚠' \
  && seen "${d}" '10\.1\.0\.0' && seen "${d}" -F 'gh: HTTP 502'; then
  ok "release の一覧が取れず、新しい版が出た日が分からなければ、⚠ を出さずに exit 2"
else
  ng "新しい版があって release の一覧が取れない" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 8b. release の一覧が取れず、winget の版では知らせることも無い: GitHub と比べられなかったので exit 2
d=$(new_case t8b 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES_ERR='gh: HTTP 502' FAKE_GH_RELEASES_RC=1 run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -F 'gh: HTTP 502'; then
  ok "release の一覧が取れず、ほかに知らせることも無ければ、gh のエラーを見せて exit 2"
else
  ng "release の一覧だけ取れない" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 9. 固定した版が winget-pkgs に無い (新しいマシンで入れられない): exit 1
d=$(new_case t9 10.0.0.0 -)
FAKE_GH_CONTENTS=$(contents_json 9.5.0.0 9.8.3.0) FAKE_GH_RELEASES=$(releases_json "${rel_983}") run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.0\.0\.0'; then
  ok "固定した版が winget-pkgs に無ければ exit 1"
else
  ng "固定した版が無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 10. パッケージごと winget-pkgs に無い (404。Microsoft.OpenSSH.Beta は 2025-04 に丸ごと外された): exit 1
d=$(new_case t10 10.0.0.0 -)
FAKE_GH_CONTENTS="${not_found}" FAKE_GH_CONTENTS_ERR='gh: Not Found (HTTP 404)' FAKE_GH_CONTENTS_RC=1 run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*Microsoft\.OpenSSH\.Preview' \
  && seen "${d}" -F '(manifests/m/Microsoft/OpenSSH/Preview が無い)'; then
  ok "パッケージが winget-pkgs に無ければ (404) exit 1"
else
  ng "パッケージが無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 11. 版の形でないディレクトリがある (版の付け方が変わったなど): exit 1。ファイルの項目は版として扱わない
d=$(new_case t11 10.0.0.0 -)
FAKE_GH_CONTENTS=$(contents_json 10.0.0.0 10.1.0.0p1 9.8.3.0 file:README.md) FAKE_GH_RELEASES="${releases_now}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.1\.0\.0p1' && ! seen "${d}" '⚠.*README'; then
  ok "版の形でないディレクトリがあれば exit 1 (ファイルの項目は数えない)"
else
  ng "版の形でないディレクトリ" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 12. GitHub の最新 release が、出て 30 日を過ぎても winget に載らない (パッケージ ID が移ったなど): exit 1
#     (2024-10 に Microsoft.OpenSSH.Preview ができた後、Beta には新しい版が来なくなった)
d=$(new_case t12 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_101}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.1\.0\.0'; then
  ok "GitHub の最新 release が 30 日を過ぎても winget に無ければ exit 1"
else
  ng "GitHub の最新が winget に無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 13. GitHub に出て 30 日たっていない版は、winget にまだ無くても落とさず、あと何日で知らせるかを出す
#     (これまで載るまで 5 時間〜4 日)
d=$(new_case t13 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_101_recent}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" '10\.1\.0\.0.*あと 29 日' \
  && ! seen "${d}" '見送っていないものは winget にも GitHub にも無い'; then
  ok "GitHub に出て 1 日の版は、winget に無くても落とさず、あと 29 日で知らせると出す"
else
  ng "30 日たっていない" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 13b. 猶予の境目: GitHub に出て 29 日の版は、winget に無くてもまだ落とさない
d=$(new_case t13b 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.1.0.0 "${at29}")" "${rel_100}" "${rel_983}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" "10\\.1\\.0\\.0.*${at29:0:10}.*あと 1 日"; then
  ok "GitHub に出て 29 日の版は、winget に無くても exit 0 で待ち、出た日とあと 1 日を出す"
else
  ng "GitHub だけにある 29 日の版" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 13c. 猶予の境目: GitHub に出て 30 日たっても winget に無ければ落とす
d=$(new_case t13c 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.1.0.0 "$(ago 30)")" "${rel_100}" "${rel_983}") run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.1\.0\.0'; then
  ok "GitHub に出て 30 日たっても winget に無ければ exit 1"
else
  ng "GitHub だけにある 30 日の版" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 13d. GitHub にだけある版がいくつかあるときも、いちばん早く出た版から数える (31 日前の 10.1.0.0 で知らせる。
#      いちばん新しい 10.2.0.0 だけを見ると、出て 5 日なので黙ってしまう)
d=$(new_case t13d 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.2.0.0 "$(ago 5)")" "$(rel 10.1.0.0 "$(ago 31)")" "${rel_100}") run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*10\.1\.0\.0'; then
  ok "GitHub にだけある版がいくつかあるときも、いちばん早く出た版から数える"
else
  ng "GitHub だけにある版がいくつか" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 13e. GitHub の prerelease は、winget に載らなくても数えない (40 日前の prerelease だけなら落とさない)
d=$(new_case t13e 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.1.0.0 "$(ago 40)")|pre" "${rel_100}" "${rel_983}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && ! seen "${d}" '10\.1\.0\.0'; then
  ok "GitHub の prerelease は、winget に無くても数えない"
else
  ng "prerelease を数えた" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 14. GitHub の最新 release を見送ってあれば、winget に無くても落とさない
d=$(new_case t14 10.0.0.0 '10.1.0.0 1Password の agent に繋がらない')
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_101}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠'; then
  ok "見送った版は、GitHub にあって winget に無くても落とさない"
else
  ng "見送った版が GitHub だけにある" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 15. GitHub の最新 release に Win64 の MSI (OpenSSH-Win64-v<版>.msi) が無い (名前が変わった): exit 1
d=$(new_case t15 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_101_nomsi}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*v10\.1\.0\.0p1-Preview'; then
  ok "GitHub の最新 release に Win64 の MSI が無ければ exit 1"
else
  ng "MSI が無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 16. API が失敗した (404 以外): 確かめられなかったので exit 2 (揃っている扱いにしない)
d=$(new_case t16 10.0.0.0 -)
FAKE_GH_CONTENTS_ERR='error connecting to api.github.com' FAKE_GH_CONTENTS_RC=1 run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -F 'error connecting to api.github.com'; then
  ok "API が 404 以外で失敗したら、gh のエラーを見せて exit 2"
else
  ng "API の失敗" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 17. 応答が JSON の一覧でない: exit 2
d=$(new_case t17 10.0.0.0 -)
FAKE_GH_CONTENTS='<html>rate limited</html>' run "${d}" 0
if [[ $(rc "${d}") == 2 ]]; then
  ok "応答が JSON の一覧でなければ exit 2"
else
  ng "JSON でない" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 18. 固定した版が読めない: gh を呼ばずに exit 2
d=$(new_case t18 '' -)
FAKE_GH_CONTENTS="${winget_now}" run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}"; then
  ok "Install-OpenSSH.ps1 から固定した版が読めなければ、gh を呼ばずに exit 2"
else
  ng "固定した版が読めない" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# 19. パッケージ ID が読めない: gh を呼ばずに exit 2
d=$(new_case t19 10.0.0.0 - -)
FAKE_GH_CONTENTS="${winget_now}" run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}"; then
  ok "Install-OpenSSH.ps1 からパッケージ ID が読めなければ、gh を呼ばずに exit 2"
else
  ng "パッケージ ID が読めない" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# 20. Install-OpenSSH.ps1 が無い: 行が無いとは言わず、ファイルが読めないと言って exit 2
d=$(new_case t20 10.0.0.0 -)
run "${d}" 0 openssh "${d}/no-such.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -F "${d}/no-such.ps1" && ! seen "${d}" '行がありません'; then
  ok "Install-OpenSSH.ps1 が無ければ、行が無いとは言わずに exit 2"
else
  ng "Install-OpenSSH.ps1 が無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 21. 見送りの一覧に理由の無い行がある: exit 2 (版と理由を 1 行に書く決まり)
d=$(new_case t21 10.0.0.0 '10.1.0.0')
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES="${releases_101}" run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -F 'skipped-versions.txt'; then
  ok "見送りの一覧に理由の無い行があれば、ファイルの場所を出して exit 2"
else
  ng "見送りの一覧が壊れている" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 22. 固定した版以下の見送りが残っている: 落とさず、消してよいと出す
d=$(new_case t22 10.0.0.0 '9.8.3.0 試した時期の 1Password と合わない')
FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_now}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && seen "${d}" '9\.8\.3\.0.*消して'; then
  ok "固定した版以下の見送りは落とさず、消してよいと出す"
else
  ng "古い見送り" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 23. GitHub Actions の中では、落ちるとき (exit 1 も 2 も) だけ ::error の行を出す (stdout)
d=$(new_case t23 10.0.0.0 -)
GITHUB_ACTIONS_FOR_TEST=true FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES="${releases_101}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen_out "${d}" '^::error.*10\.1\.0\.0'; then
  ok "GitHub Actions の中で新しい版があれば、::error の行を出す"
else
  ng "::error が出ない" "rc=$(rc "${d}") $(outerr "${d}")"
fi
d=$(new_case t23b 10.0.0.0 -)
GITHUB_ACTIONS_FOR_TEST=true FAKE_GH_CONTENTS_ERR='error connecting to api.github.com' FAKE_GH_CONTENTS_RC=1 run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && seen_out "${d}" '^::error'; then
  ok "GitHub Actions の中では、確かめられなかったとき (exit 2) も ::error の行を出す"
else
  ng "exit 2 で ::error が出ない" "rc=$(rc "${d}") $(outerr "${d}")"
fi
d=$(new_case t23c 10.0.0.0 -)
GITHUB_ACTIONS_FOR_TEST=true FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_now}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '^::error'; then
  ok "GitHub Actions の中でも、知らせることが無ければ ::error を出さない"
else
  ng "揃っているのに ::error" "rc=$(rc "${d}") $(outerr "${d}")"
fi
d=$(new_case t23d 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES="${releases_101}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && ! seen "${d}" '^::error'; then
  ok "GitHub Actions の外では、新しい版があっても ::error を出さない"
else
  ng "外で ::error" "rc=$(rc "${d}") $(outerr "${d}")"
fi
# 23e. 猶予の中の版は ::notice の行で出す (落とさないので ::error は出さない)。summary は :: の行を除いて
#      写すので、※ の行も残す
d=$(new_case t23e 10.0.0.0 -)
GITHUB_ACTIONS_FOR_TEST=true FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.1.0.0 "$(ago 10)")" "${rel_100}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && seen_out "${d}" '^::notice.*10\.1\.0\.0.*あと 20 日' \
  && seen_out "${d}" '^  ※.*10\.1\.0\.0.*あと 20 日' && ! seen "${d}" '^::error'; then
  ok "GitHub Actions の中では、猶予の中の版を ::notice の行と ※ の行で出し、::error は出さない"
else
  ng "猶予の中の ::notice" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 24. gh が無い: exit 2
d=$(new_case t24 10.0.0.0 -)
run "${d}" 1
if [[ $(rc "${d}") == 2 ]] && seen "${d}" 'gh'; then
  ok "gh が無ければ exit 2"
else
  ng "gh が無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 25. 知らない引数: gh を呼ばずに exit 2
d=$(new_case t25 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" run "${d}" 0 openssh --bogus
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}"; then
  ok "知らない引数は、gh を呼ばずに exit 2"
else
  ng "知らない引数" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# 26. 猶予の日数は CHECK_WINGET_VERSION_GRACE_DAYS で変えられる (60 日なら、出て 40 日の版はまだ待つ)
d=$(new_case t26 10.0.0.0 -)
GRACE_DAYS_FOR_TEST=60 FAKE_GH_CONTENTS="${winget_101}" FAKE_GH_RELEASES=$(releases_json "$(rel 10.1.0.0 "$(ago 40)")" "${rel_100}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && seen "${d}" '10\.1\.0\.0.*あと 20 日'; then
  ok "猶予の日数は CHECK_WINGET_VERSION_GRACE_DAYS で変えられる (60 日なら、出て 40 日の版はあと 20 日)"
else
  ng "猶予の日数を変える" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 27. 猶予の日数が読めない: gh を呼ばずに exit 2 (030 は bash の算術で 8 進数になるので受けない)
i=0
for g in '1か月' '-1' '030'; do
  i=$((i + 1))
  d=$(new_case "t27-${i}" 10.0.0.0 -)
  GRACE_DAYS_FOR_TEST=${g} FAKE_GH_CONTENTS="${winget_now}" FAKE_GH_RELEASES="${releases_now}" run "${d}" 0
  if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F 'CHECK_WINGET_VERSION_GRACE_DAYS'; then
    ok "猶予の日数が ${g} なら、gh を呼ばずに exit 2"
  else
    ng "猶予の日数 ${g}" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
  fi
done

echo "-- google-japanese-input"
pkg=google-japanese-input

# 今の winget-pkgs (2026-10-16) と、その上に 3.35.6300.0・3.35.6310.0 が載った後。.validation の
# ファイルがあり、名前の文字列順で返る
gime_winget_now=$(contents_json file:.validation 3.33.6130.0 3.34.6230.0 3.34.6260.0)
gime_winget_next=$(contents_json file:.validation 3.33.6130.0 3.34.6230.0 3.34.6260.0 3.35.6300.0)
gime_winget_next2=$(contents_json file:.validation 3.33.6130.0 3.34.6230.0 3.34.6260.0 3.35.6300.0 3.35.6310.0)
g_tree=https://github.com/microsoft/winget-pkgs/tree/master/manifests/g/Google/JapaneseIME

# g1. 固定した版が winget の最新: exit 0。manifests/g/Google/JapaneseIME を見て、.validation は版として
#     数えない。GitHub の release も、新しい版が無いので commit の一覧も引かない
d=$(new_case g1 3.34.6260.0 -)
FAKE_GH_CONTENTS="${gime_winget_now}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' \
  && called "${d}" -F 'tree=master:manifests/g/Google/JapaneseIME ' \
  && ! called "${d}" -F 'releases' && ! called "${d}" -E ' h[0-9]+'; then
  ok "Google 日本語入力: 固定した版が最新なら exit 0 (.validation は数えず、GitHub の release を引かない)"
else
  ng "Google 日本語入力: 最新" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# g2. 新しい版が winget に載って 10 日: exit 0 で待つ。載った日は、その版のディレクトリの commit の一覧から取る
at10=$(ago 10)
d=$(new_case g2 3.34.6260.0 -)
put_commits "${d}" 3.35.6300.0 "${at10}"
FAKE_GH_CONTENTS="${gime_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" "3\\.35\\.6300\\.0.*${at10:0:10}.*あと 20 日" \
  && called "${d}" -F 'p0=manifests/g/Google/JapaneseIME/3.35.6300.0 '; then
  ok "Google 日本語入力: 新しい版が winget に載って 10 日なら exit 0 で待つ (載った日は commit の一覧から)"
else
  ng "Google 日本語入力: 猶予の中" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# g3. 新しい版が winget に載って 31 日: exit 1。版・manifest の URL・見送りの一覧の場所を出す
d=$(new_case g3 3.34.6260.0 -)
put_commits "${d}" 3.35.6300.0 "$(ago 31)"
FAKE_GH_CONTENTS="${gime_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*3\.35\.6300\.0' && seen "${d}" -F "${g_tree}/3.35.6300.0" \
  && seen "${d}" -F 'skipped-versions.txt'; then
  ok "Google 日本語入力: 新しい版が winget に載って 31 日なら exit 1 で、manifest の URL と見送りの一覧の場所を出す"
else
  ng "Google 日本語入力: 猶予を過ぎた" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# g4. その版のディレクトリに commit がいくつかある (足した後に直された): いちばん古い commit (足した日) から
#     数える (31 日前に足し、2 日前に直した版は知らせる)
d=$(new_case g4 3.34.6260.0 -)
put_commits "${d}" 3.35.6300.0 "$(ago 2)" "$(ago 31)"
FAKE_GH_CONTENTS="${gime_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*3\.35\.6300\.0'; then
  ok "Google 日本語入力: commit がいくつかあれば、いちばん古い commit の日から数える"
else
  ng "Google 日本語入力: いちばん古い commit" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# g5. 新しい版がいくつかあるときは、いちばん早く載った版から数える (25 日前の 3.35.6300.0 から数えて、あと 5 日)
d=$(new_case g5 3.34.6260.0 -)
put_commits "${d}" 3.35.6300.0 "$(ago 25)"
put_commits "${d}" 3.35.6310.0 "$(ago 5)"
FAKE_GH_CONTENTS="${gime_winget_next2}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' \
  && seen "${d}" '3\.35\.6300\.0.*あと 5 日' && seen "${d}" '3\.35\.6310\.0.*あと 5 日'; then
  ok "Google 日本語入力: 新しい版がいくつかあるときは、いちばん早く載った版から数える (あと 5 日)"
else
  ng "Google 日本語入力: いくつかの新しい版" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# g6. commit の一覧が取れない: 載った日が分からず猶予の中かを決められないので、⚠ を出さずに exit 2
d=$(new_case g6 3.34.6260.0 -)
FAKE_GH_CONTENTS="${gime_winget_next}" FAKE_GH_COMMITS_ERR='gh: HTTP 502' FAKE_GH_COMMITS_RC=1 run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && ! seen "${d}" '⚠' && seen "${d}" '3\.35\.6300\.0' && seen "${d}" -F 'gh: HTTP 502'; then
  ok "Google 日本語入力: commit の一覧が取れなければ、⚠ を出さずに exit 2"
else
  ng "Google 日本語入力: commit の一覧が取れない" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# g7. commit の一覧が空: 載った日が分からないので待たずに exit 1
d=$(new_case g7 3.34.6260.0 -)
FAKE_GH_CONTENTS="${gime_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*出た日が分からない'; then
  ok "Google 日本語入力: commit の一覧が空なら、出た日が分からないので待たずに exit 1"
else
  ng "Google 日本語入力: commit が無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# g8. commit の一覧の応答が一覧でない: 確かめられなかったので、⚠ を出さずに exit 2
d=$(new_case g8 3.34.6260.0 -)
mkdir -p "${d}/commits"
printf '%s\n' '<html>rate limited</html>' >"${d}/commits/3.35.6300.0"
FAKE_GH_CONTENTS="${gime_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && ! seen "${d}" '⚠' && seen "${d}" -F '一覧ではない'; then
  ok "Google 日本語入力: commit の一覧の応答が一覧でなければ、⚠ を出さずに exit 2"
else
  ng "Google 日本語入力: commit の一覧が読めない" "rc=$(rc "${d}") $(outerr "${d}")"
fi

echo "-- ntn"
pkg=ntn

# 2026-11-14 の winget-pkgs の manifests/n/Notion/ntn の新しい方 (0.23.24 は無い)
n_pin=0.23.28
ntn_winget_now=$(contents_json 0.23.25 0.23.26 0.23.27 "${n_pin}")
ntn_winget_next=$(contents_json 0.23.25 0.23.26 0.23.27 "${n_pin}" 0.23.29)

# nt1. 固定した版が winget の最新: exit 0。Install-Ntn.ps1 の形から読み、manifests/n/Notion/ntn を見る。GitHub の release は
#      引かない (ntn は出さない)
d=$(new_case nt1 "${n_pin}" -)
FAKE_GH_CONTENTS="${ntn_winget_now}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F 'Windows の ntn (winget の Notion.ntn)' \
  && called "${d}" -F 'tree=master:manifests/n/Notion/ntn ' && ! called "${d}" -F 'releases'; then
  ok "ntn: 固定した版が最新なら exit 0 (manifests/n/Notion/ntn を見て、GitHub の release は引かない)"
else
  ng "ntn: 最新" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# nt2. 新しい版が winget-pkgs に載って 29 日: exit 0 で、版・載った日・あと 1 日を 1 行に出す
d=$(new_case nt2 "${n_pin}" -)
put_commits "${d}" 0.23.29 "${at29}"
FAKE_GH_CONTENTS="${ntn_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" "0\\.23\\.29.*winget に載ったのは.*${at29:0:10}.*あと 1 日" \
  && called "${d}" -F 'p0=manifests/n/Notion/ntn/0.23.29 '; then
  ok "ntn: 新しい版が載って 29 日なら exit 0 で待ち、載った日とあと 1 日を出す"
else
  ng "ntn: 猶予の中" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# nt3. 新しい版が載って 31 日: exit 1 で、manifest の URL と見送りの一覧の場所を出す
d=$(new_case nt3 "${n_pin}" -)
put_commits "${d}" 0.23.29 "$(ago 31)"
FAKE_GH_CONTENTS="${ntn_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠ 固定した版 0\.23\.28 より新しい版が winget にある: 0\.23\.29' \
  && seen "${d}" -F 'https://github.com/microsoft/winget-pkgs/tree/master/manifests/n/Notion/ntn/0.23.29' \
  && seen "${d}" -F 'ntn の新しい版が出たとき' && seen "${d}" -F 'skipped-versions.txt'; then
  ok "ntn: 新しい版が載って 31 日なら exit 1 で、manifest の URL と見送りの一覧の場所を出す"
else
  ng "ntn: 猶予がたった" "rc=$(rc "${d}") $(outerr "${d}")"
fi

echo "-- tailscale"
pkg=tailscale

# 2026-11-17 の winget-pkgs の manifests/t/Tailscale/Tailscale の古い 4 つ区切りの版 (2020 年ごろ) と新しい方 (1.104.3 は無い)
t_pin=1.104.5
ts_winget_now=$(contents_json 0.98.0.0 0.99.0.0 1.0.4.0 1.104.1 1.104.2 1.104.4 "${t_pin}")
ts_winget_next=$(contents_json 0.98.0.0 0.99.0.0 1.0.4.0 1.104.1 1.104.2 1.104.4 "${t_pin}" 1.104.6)

# ts1. 固定した版が winget の最新: exit 0。Install-Tailscale.ps1 の形から読み、manifests/t/Tailscale/Tailscale を見る。
#      GitHub の release は引かない (winget に載らない GitHub の release があるので比べない)。古い 4 つ区切りの版
#      (0.98.0.0・0.99.0.0・1.0.4.0) も版として読み、「版の形でないディレクトリ」にしない
d=$(new_case ts1 "${t_pin}" -)
FAKE_GH_CONTENTS="${ts_winget_now}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F 'Windows の Tailscale (winget の Tailscale.Tailscale)' \
  && called "${d}" -F 'tree=master:manifests/t/Tailscale/Tailscale ' && ! called "${d}" -F 'releases'; then
  ok "tailscale: 固定した版が最新なら exit 0 (manifests/t/Tailscale/Tailscale を見て、GitHub の release は引かない)"
else
  ng "tailscale: 最新" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# ts2. 新しい版が winget-pkgs に載って 29 日: exit 0 で、版・載った日・あと 1 日を 1 行に出す
d=$(new_case ts2 "${t_pin}" -)
put_commits "${d}" 1.104.6 "${at29}"
FAKE_GH_CONTENTS="${ts_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" "1\\.104\\.6.*winget に載ったのは.*${at29:0:10}.*あと 1 日" \
  && called "${d}" -F 'p0=manifests/t/Tailscale/Tailscale/1.104.6 '; then
  ok "tailscale: 新しい版が載って 29 日なら exit 0 で待ち、載った日とあと 1 日を出す"
else
  ng "tailscale: 猶予の中" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# ts3. 新しい版が載って 31 日: exit 1 で、manifest の URL と手順の節と見送りの一覧の場所を出す
d=$(new_case ts3 "${t_pin}" -)
put_commits "${d}" 1.104.6 "$(ago 31)"
FAKE_GH_CONTENTS="${ts_winget_next}" run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠ 固定した版 1\.104\.5 より新しい版が winget にある: 1\.104\.6' \
  && seen "${d}" -F 'https://github.com/microsoft/winget-pkgs/tree/master/manifests/t/Tailscale/Tailscale/1.104.6' \
  && seen "${d}" -F 'Tailscale の新しい版が出たとき' && seen "${d}" -F 'skipped-versions.txt'; then
  ok "tailscale: 新しい版が載って 31 日なら exit 1 で、manifest の URL と手順の節と見送りの一覧の場所を出す"
else
  ng "tailscale: 猶予がたった" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# ts4. --json --offline: gh を呼ばずに、パッケージ ID・固定した版・出た日の取り方 (winget)・手順の節を出す
d=$(new_case ts4 "${t_pin}" -)
run_args "${d}" 1 --json --offline tailscale "${d}/Install-Tailscale.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && ! gh_called "${d}" \
  && jq -e '.name == "tailscale" and .title == "Windows の Tailscale" and .packageId == "Tailscale.Tailscale"
    and .pinned == "1.104.5" and .datesFrom == "winget" and .readmeSection == "Tailscale の新しい版が出たとき"' "${d}/out" >/dev/null; then
  ok "tailscale: --json --offline は gh を呼ばずに、ID・固定した版・出た日の取り方 (winget)・手順の節を出す"
else
  ng "tailscale: --json --offline" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# ts5. 固定した版は X.Y.Z だけ (Install-Tailscale.ps1 が読む形)。winget-pkgs の古い 4 つ区切りの版を固定した版に書くと、
#      gh を呼ばずに exit 2 (CI で通って setup で ps1 が止まる、を防ぐ)
d=$(new_case ts5 1.0.4.0 -)
FAKE_GH_CONTENTS="${ts_winget_now}" run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F "固定した版が読めません" && seen "${d}" -F "'1.0.4.0'"; then
  ok "tailscale: 固定した版が X.Y.Z でなければ (古い 4 つ区切りの版でも)、gh を呼ばずに exit 2"
else
  ng "tailscale: 4 つ区切りの固定した版" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

echo "-- ghq・fzf・starship・mise"

# 名前|固定した版|新しい版|manifest のディレクトリ (manifests/ の後ろ)|パッケージ ID|固定した版より古い版 (空白区切り)|手順の節|題。2026-11-23 の
# winget-pkgs の manifests/x/x-motemen/ghq (1.9.x・1.10.0・1.11.x は無い) と manifests/j/junegunn/fzf の新しい方、2026-11-25 の
# manifests/s/Starship/Starship の新しい方、2026-12-14 の manifests/j/jdx/mise の一部
for spec in \
  'ghq|1.12.0|1.12.1|x/x-motemen/ghq|x-motemen.ghq|1.7.1 1.8.0 1.10.1|ghq・fzf の新しい版が出たとき|Windows の ghq' \
  'fzf|0.75.0|0.76.0|j/junegunn/fzf|junegunn.fzf|0.74.3 0.74.4 0.74.5|ghq・fzf の新しい版が出たとき|Windows の fzf' \
  'starship|1.27.0|1.28.0|s/Starship/Starship|Starship.Starship|1.25.0 1.25.1 1.26.0|starship の新しい版が出たとき|Windows の starship' \
  'mise|2026.12.0|2026.12.4|j/jdx/mise|jdx.mise|2026.11.14 2026.11.15|mise の新しい版が出たとき|Windows の mise' \
  'agy|1.5.14|1.5.20|g/Google/AntigravityCLI|Google.AntigravityCLI|1.5.12 1.5.13|Antigravity (agy) の新しい版が出たとき|Windows の Antigravity (agy)' \
  'thorium|3.5.1|3.6.0|e/EDRLab/Thorium|EDRLab.Thorium|3.3.0 3.4.0|Thorium Reader の新しい版が出たとき|Windows の Thorium Reader' \
  'orca|1.4.286|1.4.287|s/StablyAI/Orca|StablyAI.Orca|1.4.284 1.4.285|Orca の新しい版が出たとき|Windows の Orca' \
  'glab|1.140.0|1.141.0|g/GLab/GLab|GLab.GLab|1.138.0 1.139.0|GitLab CLI (glab) の新しい版が出たとき|Windows の GitLab CLI (glab)'; do
  IFS='|' read -r pkg p_pin p_next p_dir p_id p_old p_section p_title <<<"${spec}"
  read -r -a p_olds <<<"${p_old}"
  p_winget_now=$(contents_json "${p_olds[@]}" "${p_pin}")
  p_winget_next=$(contents_json "${p_olds[@]}" "${p_pin}" "${p_next}")

  # pf1. 固定した版が winget の最新: exit 0。ps1 の形から読み、manifests/<ディレクトリ> を見る。GitHub の release は引かない
  #      (どちらも winget に載らない GitHub の release を出すので、比べない)
  d=$(new_case "pf1-${pkg}" "${p_pin}" -)
  FAKE_GH_CONTENTS="${p_winget_now}" run "${d}" 0
  if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F "${p_title} (winget の ${p_id})" \
    && called "${d}" -F "tree=master:manifests/${p_dir} " && ! called "${d}" -F 'releases'; then
    ok "${pkg}: 固定した版が最新なら exit 0 (manifests/${p_dir} を見て、GitHub の release は引かない)"
  else
    ng "${pkg}: 最新" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
  fi

  # pf2. 新しい版が winget-pkgs に載って 29 日: exit 0 で、版・載った日・あと 1 日を 1 行に出す
  d=$(new_case "pf2-${pkg}" "${p_pin}" -)
  put_commits "${d}" "${p_next}" "${at29}"
  FAKE_GH_CONTENTS="${p_winget_next}" run "${d}" 0
  if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" "${p_next//./\\.}.*winget に載ったのは.*${at29:0:10}.*あと 1 日" \
    && called "${d}" -F "p0=manifests/${p_dir}/${p_next} "; then
    ok "${pkg}: 新しい版が載って 29 日なら exit 0 で待ち、載った日とあと 1 日を出す"
  else
    ng "${pkg}: 猶予の中" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
  fi

  # pf3. 新しい版が載って 31 日: exit 1 で、manifest の URL と手順の節と見送りの一覧の場所を出す
  d=$(new_case "pf3-${pkg}" "${p_pin}" -)
  put_commits "${d}" "${p_next}" "$(ago 31)"
  FAKE_GH_CONTENTS="${p_winget_next}" run "${d}" 0
  if [[ $(rc "${d}") == 1 ]] && seen "${d}" "⚠ 固定した版 ${p_pin//./\\.} より新しい版が winget にある: ${p_next//./\\.}" \
    && seen "${d}" -F "https://github.com/microsoft/winget-pkgs/tree/master/manifests/${p_dir}/${p_next}" \
    && seen "${d}" -F "${p_section}" && seen "${d}" -F 'skipped-versions.txt'; then
    ok "${pkg}: 新しい版が載って 31 日なら exit 1 で、manifest の URL と手順の節と見送りの一覧の場所を出す"
  else
    ng "${pkg}: 猶予がたった" "rc=$(rc "${d}") $(outerr "${d}")"
  fi

  # pf4. --json --offline: gh を呼ばずに、パッケージ ID・固定した版・出た日の取り方 (winget)・手順の節を出す
  d=$(new_case "pf4-${pkg}" "${p_pin}" -)
  run_args "${d}" 1 --json --offline "${pkg}" "${d}/$(ps1_of "${pkg}")" "${d}/skipped-versions.txt"
  if [[ $(rc "${d}") == 0 ]] && ! gh_called "${d}" \
    && jq -e --arg name "${pkg}" --arg id "${p_id}" --arg pin "${p_pin}" --arg section "${p_section}" --arg title "${p_title}" \
      '.name == $name and .title == $title and .packageId == $id and .pinned == $pin
      and .datesFrom == "winget" and .readmeSection == $section' "${d}/out" >/dev/null; then
    ok "${pkg}: --json --offline は gh を呼ばずに、ID・固定した版・出た日の取り方 (winget)・手順の節を出す"
  else
    ng "${pkg}: --json --offline" "rc=$(rc "${d}") $(outerr "${d}")"
  fi
done

echo "-- claude-code"
pkg=claude-code

# 2026-11-14 の winget-pkgs (manifests/a/Anthropic/ClaudeCode の新しい方。2.1.313・2.1.315 は無い) と GitHub の release
c_pin=2.1.318
cc_winget_now=$(contents_json 2.1.314 2.1.316 2.1.317 "${c_pin}")
cc_winget_next=$(contents_json 2.1.314 2.1.316 2.1.317 "${c_pin}" 2.1.321)
# 固定した版 (winget の最新) の release を 40 日前に出たことにした 1 件
c_pin_rel="v2.1.318|$(ago 40)"

# cc1. 固定した版が winget の最新で、GitHub の最新も同じ: exit 0。manifests/a/Anthropic/ClaudeCode と
#      anthropics/claude-code の release (直近 100 件) を見る。GitHub の最新は v の付かない版で出す
d=$(new_case cc1 "${c_pin}" -)
FAKE_GH_CONTENTS="${cc_winget_now}" FAKE_GH_RELEASES=$(claude_releases_json "${c_pin_rel}" "v2.1.317|$(ago 41)") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F 'Windows の Claude Code (winget の Anthropic.ClaudeCode)' \
  && called "${d}" -F 'tree=master:manifests/a/Anthropic/ClaudeCode ' \
  && called "${d}" -F 'owner=anthropics name=claude-code first=100 ' \
  && seen_out "${d}" -E '^  GitHub の最新 : 2\.1\.318 \(v2\.1\.318、出て 40 日\)$'; then
  ok "claude-code: 固定した版が最新なら exit 0 (anthropics/claude-code の release を 100 件読み、GitHub の最新は v の付かない版で出す)"
else
  ng "claude-code: 最新" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# cc2. 新しい winget の版 2.1.321 が GitHub に出て 31 日: exit 1 で release notes の URL を出す
d=$(new_case cc2 "${c_pin}" -)
FAKE_GH_CONTENTS="${cc_winget_next}" FAKE_GH_RELEASES=$(claude_releases_json "v2.1.321|$(ago 31)" "${c_pin_rel}") run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠ 固定した版 2\.1\.318 より新しい版が winget にある: 2\.1\.321' \
  && seen "${d}" -F 'https://github.com/anthropics/claude-code/releases/tag/v2.1.321' \
  && seen "${d}" -F 'Claude Code の新しい版が出たとき'; then
  ok "claude-code: 新しい winget の版が GitHub に出て 31 日なら exit 1 で release notes の URL を出す"
else
  ng "claude-code: 猶予がたった" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# cc3. GitHub にある 2.1.325 が winget に無い: 29 日なら ※ で待ち、31 日なら exit 1 (パッケージ ID が移ったかもしれない)
d=$(new_case cc3 "${c_pin}" -)
FAKE_GH_CONTENTS="${cc_winget_now}" FAKE_GH_RELEASES=$(claude_releases_json "v2.1.325|${at29}" "${c_pin_rel}") run "${d}" 0
d2=$(new_case cc3b "${c_pin}" -)
FAKE_GH_CONTENTS="${cc_winget_now}" FAKE_GH_RELEASES=$(claude_releases_json "v2.1.325|$(ago 31)" "${c_pin_rel}") run "${d2}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" 'GitHub の 2\.1\.325 が winget の Anthropic\.ClaudeCode にまだ無い.*あと 1 日' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F 'winget search ClaudeCode'; then
  ok "claude-code: GitHub にあって winget に無い版は、29 日なら ※ で待ち、31 日なら exit 1"
else
  ng "claude-code: winget に無い版" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

echo "-- bootstrap (git・gh・vs-buildtools・rustup)"

# 2026-11-15 の winget-pkgs と GitHub の release (win/bootstrap/Install-Bootstrap.ps1 の固定した版のまわり)
pkg=git
git_winget_now=$(contents_json 2.55.0.5 2.56.0 2.56.0.2 2.56.0.3 2.56.0.4)
git_winget_next=$(contents_json 2.55.0.5 2.56.0 2.56.0.2 2.56.0.3 2.56.0.4 2.56.1)
# 固定した版 (winget の最新) の release を 40 日前に出たことにした 1 件と、その前の rc (prerelease)
git_pin_rel="v2.56.0.windows.4|$(ago 40)"
git_rc_rel="v2.56.0-rc2.windows.1|$(ago 60)|pre"

# bg1. git: 固定した版が winget の最新で、GitHub の最新も同じ: exit 0。Install-Bootstrap.ps1 の -GitVersion と $gitPackageId を
#      読み、manifests/g/Git/Git と git-for-windows/git の release を見る。GitHub の最新は winget の版の形 (tag の .windows.4 を
#      4 つ目の数に) で出す
d=$(new_case bg1 2.56.0.4 -)
FAKE_GH_CONTENTS="${git_winget_now}" FAKE_GH_RELEASES=$(plain_releases_json git-for-windows/git "${git_pin_rel}" "${git_rc_rel}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F 'Windows の Git for Windows (winget の Git.Git)' \
  && seen "${d}" -F 'Install-Bootstrap.ps1 の -GitVersion の既定値' \
  && called "${d}" -F 'tree=master:manifests/g/Git/Git ' \
  && called "${d}" -F 'owner=git-for-windows name=git first=' \
  && seen_out "${d}" -E '^  GitHub の最新 : 2\.56\.0\.4 \(v2\.56\.0\.windows\.4、出て 40 日\)$'; then
  ok "git: 固定した版が最新なら exit 0 (-GitVersion と \$gitPackageId を読み、tag の .windows.N を winget の版にして突き合わせる)"
else
  ng "git: 最新" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# bg2. git: 新しい winget の版 2.56.1 (tag は v2.56.1.windows.1。.windows.1 は 3 つの数) が出て 31 日: exit 1 で release notes の
#      URL と、上げるなら -GitVersion を変えると出す
d=$(new_case bg2 2.56.0.4 -)
FAKE_GH_CONTENTS="${git_winget_next}" FAKE_GH_RELEASES=$(plain_releases_json git-for-windows/git "v2.56.1.windows.1|$(ago 31)" "${git_pin_rel}") run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠ 固定した版 2\.56\.0\.4 より新しい版が winget にある: 2\.56\.1' \
  && seen "${d}" -F 'https://github.com/git-for-windows/git/releases/tag/v2.56.1.windows.1' \
  && seen "${d}" -F 'Install-Bootstrap.ps1 の -GitVersion の既定値を変える' \
  && seen "${d}" -F 'bootstrap の固定した版の新しい版が出たとき'; then
  ok "git: 新しい winget の版が出て 31 日なら exit 1 で、release notes の URL と -GitVersion を変える手順を出す"
else
  ng "git: 猶予がたった" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# bg3. git: GitHub の v2.56.1.windows.1 がまだ winget に無い: 29 日なら ※ で待つ (鍵は 2.56.1)
d=$(new_case bg3 2.56.0.4 -)
FAKE_GH_CONTENTS="${git_winget_now}" FAKE_GH_RELEASES=$(plain_releases_json git-for-windows/git "v2.56.1.windows.1|${at29}" "${git_pin_rel}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" 'GitHub の 2\.56\.1 が winget の Git\.Git にまだ無い.*あと 1 日'; then
  ok "git: GitHub にあって winget に無い版は、29 日なら ※ で待つ"
else
  ng "git: winget に無い版" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# bgh1. gh: 固定した版が winget の最新: exit 0。cli/cli の release を見る
pkg=gh
gh_pin_rel="v2.103.3|$(ago 40)"
d=$(new_case bgh1 2.103.3 -)
FAKE_GH_CONTENTS=$(contents_json 2.103.1 2.103.2 2.103.3) FAKE_GH_RELEASES=$(plain_releases_json cli/cli "${gh_pin_rel}") run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F 'Windows の GitHub CLI (winget の GitHub.cli)' \
  && called "${d}" -F 'tree=master:manifests/g/GitHub/cli ' \
  && called "${d}" -F 'owner=cli name=cli first=' \
  && seen_out "${d}" -E '^  GitHub の最新 : 2\.103\.3 \(v2\.103\.3、出て 40 日\)$'; then
  ok "gh: 固定した版が最新なら exit 0 (cli/cli の release を見る)"
else
  ng "gh: 最新" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# bgh2. gh: 新しい 2.104.0 が出て 31 日: exit 1 で、上げるなら -GhVersion を変えると出す
d=$(new_case bgh2 2.103.3 -)
FAKE_GH_CONTENTS=$(contents_json 2.103.3 2.104.0) FAKE_GH_RELEASES=$(plain_releases_json cli/cli "v2.104.0|$(ago 31)" "${gh_pin_rel}") run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠ 固定した版 2\.103\.3 より新しい版が winget にある: 2\.104\.0' \
  && seen "${d}" -F 'https://github.com/cli/cli/releases/tag/v2.104.0' && seen "${d}" -F 'の -GhVersion の既定値を変える'; then
  ok "gh: 新しい版が出て 31 日なら exit 1 で、-GhVersion を変える手順を出す"
else
  ng "gh: 猶予がたった" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# bvs1. vs-buildtools: 新しい版が winget-pkgs に載って 29 日なら exit 0 で待つ。manifests/m/Microsoft/VisualStudio/2022/BuildTools を
#       見て、GitHub の release は引かない
pkg=vs-buildtools
d=$(new_case bvs1 17.14.44 -)
put_commits "${d}" 17.14.45 "${at29}"
FAKE_GH_CONTENTS=$(contents_json 17.14.42 17.14.43 17.14.44 17.14.45) run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F 'Windows の Visual Studio Build Tools 2022 (winget の Microsoft.VisualStudio.2022.BuildTools)' \
  && seen "${d}" "17\\.14\\.45.*winget に載ったのは.*${at29:0:10}.*あと 1 日" \
  && called "${d}" -F 'tree=master:manifests/m/Microsoft/VisualStudio/2022/BuildTools ' \
  && ! called "${d}" -F 'releases'; then
  ok "vs-buildtools: 新しい版が載って 29 日なら exit 0 で待つ (winget-pkgs に載った日で数え、GitHub は引かない)"
else
  ng "vs-buildtools: 猶予の中" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# bvs2. vs-buildtools: 固定した版が winget-pkgs に無い: 猶予を置かずに exit 1 で、-VsBuildToolsVersion を変えると出す
d=$(new_case bvs2 17.14.99 -)
FAKE_GH_CONTENTS=$(contents_json 17.14.43 17.14.44) run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '固定した版 17.14.99 が winget-pkgs に無い。新しいマシンで Install-Bootstrap が入れられない' \
  && seen "${d}" -F -- '-VsBuildToolsVersion の既定値を変える'; then
  ok "vs-buildtools: 固定した版が winget に無ければ exit 1 で、-VsBuildToolsVersion を選び直すと出す"
else
  ng "vs-buildtools: 固定した版が無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# bru1. rustup: 新しい版が載って 31 日: exit 1 で manifest の URL を出す
pkg=rustup
d=$(new_case bru1 1.29.3 -)
put_commits "${d}" 1.29.4 "$(ago 31)"
FAKE_GH_CONTENTS=$(contents_json 1.29.2 1.29.3 1.29.4) run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠ 固定した版 1\.29\.3 より新しい版が winget にある: 1\.29\.4' \
  && seen "${d}" -F 'https://github.com/microsoft/winget-pkgs/tree/master/manifests/r/Rustlang/Rustup/1.29.4' \
  && seen "${d}" -F 'の -RustupVersion の既定値を変える'; then
  ok "rustup: 新しい版が載って 31 日なら exit 1 で、manifest の URL と -RustupVersion を変える手順を出す"
else
  ng "rustup: 猶予がたった" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# bru2. rustup: $rustupPackageId の行が無い: gh を呼ばずに exit 2 で、読む変数の名前を出す
d=$(new_case bru2 1.29.3 - -)
FAKE_GH_CONTENTS=$(contents_json 1.29.3) run "${d}" 0
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F "\$rustupPackageId = '<ID>' の行がありません"; then
  ok "rustup: パッケージ ID の変数が無ければ、gh を呼ばずに exit 2 (読む変数の名前を出す)"
else
  ng "rustup: ID が無い" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# bpw1. pwsh: 7.6 の線の版だけを読む。winget-pkgs の 7.7 の版 (別の package の MSIX) と Preview のディレクトリがあっても、固定した版が 7.6 の線の
#       最新なら exit 0 で ⚠ を出さない。manifests/m/Microsoft/PowerShell を見て、GitHub の release は引かない
pkg=pwsh
d=$(new_case bpw1 7.6.10.0 -)
put_commits "${d}" 7.7.0.0 "$(ago 40)"
FAKE_GH_CONTENTS=$(contents_json 7.6.9.0 7.6.10.0 7.7.0.0 Preview) run "${d}" 0
if [[ $(rc "${d}") == 0 ]] && ! seen "${d}" '⚠' && seen "${d}" -F 'Windows の PowerShell 7 (winget の Microsoft.PowerShell)' \
  && seen "${d}" -F '7.6 の線だけを読む (7.7 は別の package の MSIX)' && ! seen "${d}" -F '7.7.0.0' \
  && called "${d}" -F 'tree=master:manifests/m/Microsoft/PowerShell ' \
  && ! called "${d}" -F 'releases' && ! called "${d}" -E ' h[0-9]+'; then
  ok "pwsh: 7.6 の線の版だけを読み、7.7 の版と Preview のディレクトリは数えない (GitHub も、7.7 の版の載った日も引かない)"
else
  ng "pwsh: 7.6 の線" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# bpw2. pwsh: 7.6 の線の新しい版が載って 31 日: exit 1 で manifest の URL と -PwshVersion を変える手順を出す
d=$(new_case bpw2 7.6.10.0 -)
put_commits "${d}" 7.6.11.0 "$(ago 31)"
FAKE_GH_CONTENTS=$(contents_json 7.6.10.0 7.6.11.0 7.7.0.0 7.7.1.0 Preview) run "${d}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠ 固定した版 7\.6\.10\.0 より新しい版が winget にある: 7\.6\.11\.0' \
  && ! seen "${d}" -F '7.7.1.0' \
  && seen "${d}" -F 'https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/Microsoft/PowerShell/7.6.11.0' \
  && seen "${d}" -F 'の -PwshVersion の既定値を変える'; then
  ok "pwsh: 7.6 の線の新しい版が載って 31 日なら exit 1 で、manifest の URL と -PwshVersion を変える手順を出す (7.7 の線は出さない)"
else
  ng "pwsh: 猶予がたった" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# bj1. --json --offline: 5 つとも、固定した版・ID・ps1・見送りの一覧の場所を同じ形で出す (gh を呼ばない)
okj=1
for spec in 'git|2.56.0.4|Git.Git|github' 'gh|2.103.3|GitHub.cli|github' 'pwsh|7.6.10.0|Microsoft.PowerShell|winget' 'vs-buildtools|17.14.44|Microsoft.VisualStudio.2022.BuildTools|winget' 'rustup|1.29.3|Rustlang.Rustup|winget'; do
  IFS='|' read -r pkg pinned id from <<<"${spec}"
  d=$(new_case "bj1-${pkg}" "${pinned}" -)
  run_args "${d}" 1 --json --offline "${pkg}" "${d}/Install-Bootstrap.ps1" "${d}/skipped-versions.txt"
  if ! [[ $(rc "${d}") == 0 ]] || ! jq -e --arg name "${pkg}" --arg pinned "${pinned}" --arg id "${id}" --arg from "${from}" \
    --arg ps1 "${d}/Install-Bootstrap.ps1" '.name == $name and .pinned == $pinned and .packageId == $id and .pinnedFile == $ps1
      and .datesFrom == $from and .readmeSection == "bootstrap の固定した版の新しい版が出たとき" and .newer == null' "${d}/out" >/dev/null; then
    okj=0
    ng "--json --offline (${pkg})" "rc=$(rc "${d}") $(outerr "${d}")"
  fi
done
if ((okj)); then
  ok "--json --offline: bootstrap の 5 つも、固定した版・ID・ps1・出た日の取り方を出す"
fi

echo "-- --json"

# j1. --json (出た日なし): 新しい版を古い順に、見送った版は理由つきで出す。gh は winget-pkgs の一覧の 1 回だけ
pkg=ntn
d=$(new_case j1 "${n_pin}" '0.23.30 試したら ntn api が落ちた')
FAKE_GH_CONTENTS=$(contents_json 0.23.27 "${n_pin}" 0.23.29 0.23.30) run_args "${d}" 0 --json ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 && $(grep -c '' "${d}/out") == 1 ]] \
  && jq -e '.name == "ntn" and .pinned == "0.23.28" and .pinnedListed == true and .datesChecked == false
    and .datesFrom == "winget" and .readmeSection == "ntn の新しい版が出たとき"
    and ([.newer[].version] == ["0.23.29", "0.23.30"])
    and .newer[0].skipped == null and .newer[1].skipped == "試したら ntn api が落ちた"
    and .newer[0].published == null and .newer[0].age == null' "${d}/out" >/dev/null \
  && [[ $(grep -c '' "${d}/gh-calls") == 1 ]]; then
  ok "--json: 新しい版を古い順に、見送った版は理由つきで JSON 1 行に出し、gh は一覧の 1 回だけ"
else
  ng "--json" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# j2. --json --dates (winget-pkgs に載った日): 見送っていない版だけ commit の一覧を引き、出た日・日数・URL を入れる
d=$(new_case j2 "${n_pin}" '0.23.30 試したら ntn api が落ちた')
put_commits "${d}" 0.23.29 "$(ago 3)"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29 0.23.30) run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e --arg day "$(ago 3)" '.datesChecked == true and .datesProblem == null
    and .newer[0].version == "0.23.29" and .newer[0].published == $day[0:10] and .newer[0].age == 3
    and .newer[0].url == "https://github.com/microsoft/winget-pkgs/tree/master/manifests/n/Notion/ntn/0.23.29"
    and .newer[1].published == null' "${d}/out" >/dev/null \
  && called "${d}" -F 'p0=manifests/n/Notion/ntn/0.23.29 ' && ! called "${d}" -F 'manifests/n/Notion/ntn/0.23.30'; then
  ok "--json --dates: 見送っていない版だけ winget-pkgs に載った日を引き、出た日・日数・URL を入れる"
else
  ng "--json --dates (winget)" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# j3. --json --dates (GitHub の release): release の日と URL を入れる。新しい版が無ければ newer は空
pkg=claude-code
d=$(new_case j3 "${c_pin}" -)
FAKE_GH_CONTENTS="${cc_winget_next}" FAKE_GH_RELEASES=$(claude_releases_json "v2.1.321|$(ago 5)" "${c_pin_rel}") \
  run_args "${d}" 0 --json --dates claude-code "${d}/Install-ClaudeCode.ps1" "${d}/skipped-versions.txt"
d2=$(new_case j3b "${c_pin}" -)
FAKE_GH_CONTENTS="${cc_winget_now}" run_args "${d2}" 0 --json claude-code "${d2}/Install-ClaudeCode.ps1" "${d2}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e '.datesFrom == "github" and .datesChecked == true and .newer[0].version == "2.1.321"
    and .newer[0].age == 5 and .newer[0].url == "https://github.com/anthropics/claude-code/releases/tag/v2.1.321"' "${d}/out" >/dev/null \
  && [[ $(rc "${d2}") == 0 ]] && jq -e '.newer == [] and .pinnedListed == true' "${d2}/out" >/dev/null; then
  ok "--json --dates: GitHub の release の日と URL を入れ、新しい版が無ければ newer は空"
else
  ng "--json --dates (github)" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# j4. release の一覧が取れない: exit 0 で datesChecked を false にし、datesProblem にわけを入れる
d=$(new_case j4 "${c_pin}" -)
FAKE_GH_CONTENTS="${cc_winget_next}" FAKE_GH_RELEASES_RC=1 FAKE_GH_RELEASES_ERR='HTTP 403: API rate limit exceeded' \
  run_args "${d}" 0 --json --dates claude-code "${d}/Install-ClaudeCode.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e '.datesChecked == false and (.datesProblem | test("rate limit"))
    and .newer[0].version == "2.1.321" and .newer[0].published == null' "${d}/out" >/dev/null; then
  ok "--json --dates: release の一覧が取れなければ、exit 0 で datesChecked を false にし、わけを datesProblem に入れる"
else
  ng "--json --dates の失敗" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# j5. gh が無い・パッケージが winget-pkgs に無い: 何も出さずに exit 2。--dates だけは exit 2
pkg=ntn
d=$(new_case j5 "${n_pin}" -)
run_args "${d}" 1 --json ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
d2=$(new_case j5b "${n_pin}" -)
FAKE_GH_CONTENTS_RC=1 FAKE_GH_CONTENTS_ERR="gh: Not Found (HTTP 404)" FAKE_GH_CONTENTS="${not_found}" \
  run_args "${d2}" 0 --json ntn "${d2}/Install-Ntn.ps1" "${d2}/skipped-versions.txt"
d3=$(new_case j5c "${n_pin}" -)
run_args "${d3}" 0 --dates ntn "${d3}/Install-Ntn.ps1"
if [[ $(rc "${d}") == 2 && ! -s ${d}/out && $(rc "${d2}") == 2 && ! -s ${d2}/out ]] && seen "${d2}" -F 'winget-pkgs に無い' \
  && [[ $(rc "${d3}") == 2 ]] && ! gh_called "${d3}" && seen "${d3}" -F -- '--dates は --json と一緒に'; then
  ok "--json: gh が無い・パッケージが無いときは何も出さずに exit 2。--dates だけは exit 2"
else
  ng "--json の確かめられないとき" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}")"
fi

# j6. --json --offline: gh が無くても、gh を呼ばずに固定した版とパッケージ ID だけを出す。ps1 が読めなければ何も出さずに
#     exit 2。--json の無い --offline・--offline と --dates は exit 2
d=$(new_case j6 "${n_pin}" '0.23.30 試したら ntn api が落ちた')
run_args "${d}" 1 --json --offline ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
d2=$(new_case j6b "" -)
run_args "${d2}" 1 --json --offline ntn "${d2}/Install-Ntn.ps1" "${d2}/skipped-versions.txt"
d3=$(new_case j6c "${n_pin}" -)
run_args "${d3}" 0 --offline ntn "${d3}/Install-Ntn.ps1"
d4=$(new_case j6d "${n_pin}" -)
run_args "${d4}" 0 --json --offline --dates ntn "${d4}/Install-Ntn.ps1"
if [[ $(rc "${d}") == 0 && $(grep -c '' "${d}/out") == 1 ]] \
  && jq -e --arg ps1 "${d}/Install-Ntn.ps1" --arg skip "${d}/skipped-versions.txt" '. == {name: "ntn", title: "Windows の ntn",
    packageId: "Notion.ntn", pinned: "0.23.28", pinnedFile: $ps1, skippedFile: $skip, pinnedListed: null,
    readmeSection: "ntn の新しい版が出たとき", datesFrom: "winget", datesChecked: false, datesProblem: null, newer: null}' "${d}/out" >/dev/null \
  && [[ $(rc "${d2}") == 2 && ! -s ${d2}/out ]] && seen "${d2}" -F '固定した版が読めません' \
  && [[ $(rc "${d3}") == 2 && $(rc "${d4}") == 2 ]] && ! gh_called "${d3}" && ! gh_called "${d4}" \
  && seen "${d3}" -F -- '--offline は --json と一緒に' && seen "${d4}" -F -- '--offline と --dates は一緒に使えません'; then
  ok "--json --offline: gh が無くても固定した版と ID だけを出し、ps1 が読めなければ exit 2。--offline だけ・--dates と一緒は exit 2"
else
  ng "--json --offline" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}") / $(outerr "${d4}")"
fi

echo "-- GitHub の問い合わせ (GraphQL)"
pkg=ntn
past_sha=b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0

# q1. 見送っていない新しい版が 6 つを超えると、版ごとの history を 6 本ずつの問い合わせに分けて (並べて) 打つ。境目の commit (past) は
#     初めの組にだけ入れ、境目より後に足した版は境目より後だけをたどる (since)。どの版の出た日も入る
d=$(new_case q1 "${n_pin}" -)
q_versions=(0.23.29 0.23.30 0.23.31 0.23.32 0.23.33 0.23.34 0.23.35 0.23.36)
for i in "${!q_versions[@]}"; do
  put_commits "${d}" "${q_versions[i]}" "$(ago $((i + 1)))"
done
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" "${q_versions[@]}") \
  run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e '.datesChecked == true and ([.newer[].age] == [1, 2, 3, 4, 5, 6, 7, 8])' "${d}/out" >/dev/null \
  && [[ $(grep -c ' h[0-9]' "${d}/gh-calls") == 2 ]] \
  && called "${d}" -F '| past h0(since) h1(since) h2(since) h3(since) h4(since) h5(since)' \
  && called "${d}" -F '| h6(since) h7(since)'; then
  ok "版ごとの history は 6 本ずつの問い合わせに分け、境目の commit は初めの組にだけ入れ、境目より後に足した版は境目より後だけをたどる"
else
  ng "history の組" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# q2. 境目の木にあった版 (境目より前に足した版) は、その版だけ history を全部たどり直し、いちばん古い commit の日を取る
d=$(new_case q2 "${n_pin}" -)
put_commits "${d}" 0.23.29 "$(ago 120)"
put_commits "${d}" 0.23.30 "$(ago 3)"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29 0.23.30) \
  run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e '.datesProblem == null and ([.newer[].age] == [120, 3])' "${d}/out" >/dev/null \
  && called "${d}" -F '| past h0(since) h1(since)' && called "${d}" -xF 'graphql p1=manifests/n/Notion/ntn/0.23.29 | h1' \
  && [[ $(grep -c ' h[0-9]' "${d}/gh-calls") == 2 ]]; then
  ok "境目の木にあった版は、その版だけ history を全部たどり直す"
else
  ng "境目より前に足した版" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# q3. 境目の木に manifest のディレクトリが無い (パッケージごと境目より後に載った): 本物と同じく null と NOT_FOUND の誤りで返り、gh は
#     終了コード 1 だが、どの版も境目より後に足したと読み、たどり直さない
d=$(new_case q3 "${n_pin}" -)
put_commits "${d}" 0.23.29 "$(ago 3)"
put_commits "${d}" 0.23.30 "$(ago 2)"
FAKE_GH_CONTENTS=$(contents_json 0.23.29 0.23.30) \
  run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e '.datesChecked == true and .datesProblem == null and .pinnedListed == false
    and ([.newer[].age] == [3, 2])' "${d}/out" >/dev/null \
  && [[ $(grep -c '' "${d}/gh-calls") == 2 ]]; then
  ok "境目の木にディレクトリが無い (null と NOT_FOUND) ときは、どの版も境目より後に足したと読み、たどり直さない"
else
  ng "境目の木にディレクトリが無い" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# q4. 境目の commit だけが落ちた (past が null と、NOT_FOUND でない誤り): どの版も history を全部たどり直す
d=$(new_case q4 "${n_pin}" -)
put_commits "${d}" 0.23.29 "$(ago 4)"
put_commits "${d}" 0.23.30 "$(ago 3)"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29 0.23.30) FAKE_GH_PAST_ERR='Something went wrong while executing your query.' \
  run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e '.datesProblem == null and ([.newer[].age] == [4, 3])' "${d}/out" >/dev/null \
  && called "${d}" -xF 'graphql p0=manifests/n/Notion/ntn/0.23.30 p1=manifests/n/Notion/ntn/0.23.29 | h0 h1'; then
  ok "境目の commit が読めなければ、どの版も history を全部たどり直す"
else
  ng "境目の commit が読めない" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# q5. since は境目の時刻を含むので、境目の commit そのもの (ここでは境目で版のディレクトリを消した commit) は数えない。境目より後に
#     足し直した版は、足し直した commit の日 (5 日前) から数える
d=$(new_case q5 "${n_pin}" -)
mkdir -p "${d}/commits"
commits_json 0.23.29 "$(ago 5)" "$(ago 200)" | jq --arg b "${past_sha}" '.[1].sha = $b' >"${d}/commits/0.23.29"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29) \
  run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e '[.newer[].age] == [5]' "${d}/out" >/dev/null \
  && [[ $(grep -c ' h[0-9]' "${d}/gh-calls") == 1 ]]; then
  ok "境目の commit そのものは数えず、境目より後に足し直した版は足し直した日から数える"
else
  ng "境目の commit" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# q6. 版の history の別名だけが落ちた (null と誤り。gh は終了コード 1): その版の出た日を確かめられない。--json は datesProblem に
#     わけを入れて exit 0、ふだんは ⚠ を出さずに exit 2
d=$(new_case q6 "${n_pin}" -)
put_commits "${d}" 0.23.29 "$(ago 4)"
put_commits "${d}" 0.23.30 "$(ago 3)"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29 0.23.30) FAKE_GH_BROKEN_VERSION=0.23.30 FAKE_GH_BROKEN_MSG='Something went wrong while executing your query.' \
  run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
d2=$(new_case q6b "${n_pin}" -)
put_commits "${d2}" 0.23.29 "$(ago 4)"
put_commits "${d2}" 0.23.30 "$(ago 3)"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29 0.23.30) FAKE_GH_BROKEN_VERSION=0.23.30 FAKE_GH_BROKEN_MSG='Something went wrong while executing your query.' \
  run "${d2}" 0
if [[ $(rc "${d}") == 0 ]] && jq -e '.datesChecked == false
    and .datesProblem == "winget-pkgs の commit の一覧が取れない (Something went wrong while executing your query.)"' "${d}/out" >/dev/null \
  && [[ $(rc "${d2}") == 2 ]] && ! seen "${d2}" '⚠' && seen "${d2}" -F 'Something went wrong while executing your query.'; then
  ok "版の history の別名だけが落ちたら、その版の出た日を確かめられない (--json は datesProblem、ふだんは exit 2)"
else
  ng "history の別名の失敗" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# q7. 新しい版の無い名前は、問い合わせは版の一覧の 1 回だけ (境目も history も引かない)
d=$(new_case q7 "${n_pin}" -)
FAKE_GH_CONTENTS="${ntn_winget_now}" run "${d}" 0
if [[ $(rc "${d}") == 0 && $(grep -c '' "${d}/gh-calls") == 1 ]] && called "${d}" -F '| now'; then
  ok "新しい版の無い名前は、問い合わせは版の一覧の 1 回だけ"
else
  ng "新しい版の無い名前" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# q8. 境目の木を読めない (ディレクトリの項目はあるが、中の object が誤りで null): どの版も全部をたどり直す。境目より後だけを
#     たどると、200 日前に足して 10 日前に直した版を、10 日前に載ったと読んでしまう
timeout_msg='Something went wrong while executing your query. This may be the result of a timeout, or it could be a GitHub bug.'
d=$(new_case q8 "${n_pin}" -)
put_commits "${d}" 0.23.29 "$(ago 10)" "$(ago 200)"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29) FAKE_GH_PAST_DIR_ERR="${timeout_msg}" run "${d}" 0
d2=$(new_case q8b "${n_pin}" -)
put_commits "${d2}" 0.23.29 "$(ago 10)" "$(ago 200)"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29) FAKE_GH_PATHLESS_ERR="${timeout_msg}" run "${d2}" 0
if [[ $(rc "${d}") == 1 ]] && seen "${d}" '⚠.*0\.23\.29.*200 日たった' && called "${d}" -xF 'graphql p0=manifests/n/Notion/ntn/0.23.29 | h0' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" '⚠.*0\.23\.29.*200 日たった' && called "${d2}" -xF 'graphql p0=manifests/n/Notion/ntn/0.23.29 | h0'; then
  ok "境目の木を読めない (木の object の誤り・path の無い誤り) ときは、どの版も全部をたどり直す"
else
  ng "境目の木を読めない" "rc=$(rc "${d}")/$(rc "${d2}") calls=$(calls "${d}") / $(calls "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# q9. 今の木が null でも、NOT_FOUND でない誤りか path の無い誤りが付いていれば、パッケージが無いとは言わずに確かめられない (exit 2)
d=$(new_case q9 "${n_pin}" -)
FAKE_GH_CONTENTS="${ntn_winget_now}" FAKE_GH_NOW_ERR="${timeout_msg}" run "${d}" 0
d2=$(new_case q9b "${n_pin}" -)
FAKE_GH_CONTENTS="${not_found}" FAKE_GH_CONTENTS_ERR='gh: Not Found (HTTP 404)' FAKE_GH_CONTENTS_RC=1 FAKE_GH_PATHLESS_ERR="${timeout_msg}" run "${d2}" 0
if [[ $(rc "${d}") == 2 && $(rc "${d2}") == 2 ]] && ! seen "${d}" -F 'winget-pkgs に無い' && ! seen "${d2}" -F 'winget-pkgs に無い' \
  && seen "${d}" -F "${timeout_msg}" && seen "${d2}" -F "${timeout_msg}"; then
  ok "今の木の null に NOT_FOUND でない誤りか path の無い誤りが付いていれば、パッケージが無いとは言わずに exit 2"
else
  ng "今の木の null と誤り" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# q10. 版の history の別名だけが落ちたときのわけは、その別名の誤りの文 (同じ応答の境目の NOT_FOUND の誤りではない)。2 つ目の組・
#      たどり直しの組の別名が落ちても、その版の出た日を確かめられない
d=$(new_case q10 "${n_pin}" -)
for i in "${!q_versions[@]}"; do
  put_commits "${d}" "${q_versions[i]}" "$(ago $((i + 1)))"
done
# 境目の木にディレクトリが無い (どの版も 8 日以内) ので、組の 0 番の応答に境目の NOT_FOUND の誤りが入る。0.23.35 は unskipped の 2 つ目 (h1)
FAKE_GH_CONTENTS=$(contents_json "${q_versions[@]}") FAKE_GH_BROKEN_VERSION=0.23.35 FAKE_GH_BROKEN_MSG='その版の history だけが落ちた' \
  run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
d2=$(new_case q10b "${n_pin}" -)
for i in "${!q_versions[@]}"; do
  put_commits "${d2}" "${q_versions[i]}" "$(ago $((i + 1)))"
done
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" "${q_versions[@]}") FAKE_GH_BROKEN_VERSION=0.23.30 FAKE_GH_BROKEN_MSG='2 つ目の組の版が落ちた' \
  run_args "${d2}" 0 --json --dates ntn "${d2}/Install-Ntn.ps1" "${d2}/skipped-versions.txt"
d3=$(new_case q10c "${n_pin}" -)
put_commits "${d3}" 0.23.29 "$(ago 120)"
put_commits "${d3}" 0.23.30 "$(ago 3)"
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" 0.23.29 0.23.30) FAKE_GH_BROKEN_VERSION=0.23.29 FAKE_GH_BROKEN_MSG='たどり直しの版が落ちた' run "${d3}" 0
if [[ $(rc "${d}") == 0 ]] && jq -e '.datesChecked == false
    and .datesProblem == "winget-pkgs の commit の一覧が取れない (その版の history だけが落ちた)"' "${d}/out" >/dev/null \
  && [[ $(rc "${d2}") == 0 ]] && jq -e '.datesChecked == false
    and .datesProblem == "winget-pkgs の commit の一覧が取れない (2 つ目の組の版が落ちた)"' "${d2}/out" >/dev/null \
  && [[ $(rc "${d3}") == 2 ]] && ! seen "${d3}" '⚠' && seen "${d3}" -F 'たどり直しの版が落ちた'; then
  ok "版の history の別名だけが落ちたら、その別名の誤りの文をわけに、その版の出た日を確かめられない (2 つ目の組・たどり直しの組も)"
else
  ng "history の別名の失敗のわけ" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}")"
fi

# q11. 全部をたどり直す組は 2 本ずつ (1 本 1.3 秒ほどかかり、GitHub は 1 回の問い合わせを 10 秒で打ち切る)
d=$(new_case q11 "${n_pin}" -)
for i in 0 1 2 3 4; do
  put_commits "${d}" "${q_versions[i]}" "$(ago $((100 + i)))"
done
FAKE_GH_CONTENTS=$(contents_json "${n_pin}" "${q_versions[@]:0:5}") \
  run_args "${d}" 0 --json --dates ntn "${d}/Install-Ntn.ps1" "${d}/skipped-versions.txt"
if [[ $(rc "${d}") == 0 ]] && jq -e '[.newer[].age] == [100, 101, 102, 103, 104]' "${d}/out" >/dev/null \
  && [[ $(grep -cE '\| h[0-9]+( h[0-9]+)?$' "${d}/gh-calls") == 3 ]]; then
  ok "全部をたどり直す組は 2 本ずつに分ける"
else
  ng "たどり直しの組" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

echo "-- 名前"

# n1. 名前が無い: 使い方 (名前の一覧) を出し、gh を呼ばずに exit 2
pkg=openssh
d=$(new_case n1 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" run_args "${d}" 0
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F 'google-japanese-input'; then
  ok "名前が無ければ、名前の一覧を出して gh を呼ばずに exit 2"
else
  ng "名前が無い" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# n2. 知らない名前: gh を呼ばずに exit 2
d=$(new_case n2 10.0.0.0 -)
FAKE_GH_CONTENTS="${winget_now}" run_args "${d}" 0 vscode "${d}/Install-OpenSSH.ps1"
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F 'vscode'; then
  ok "知らない名前なら、gh を呼ばずに exit 2"
else
  ng "知らない名前" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
fi

# n3. 名前だけ渡すと、repo (script の 2 つ上) の win/<ディレクトリ>/ の ps1 と skipped-versions.txt を読む。
#     固定した版より新しい版を見送りの一覧に書いておき、その一覧を読んだことも確かめる
repo="${work}/repo"
mkdir -p "${repo}/nix/scripts"
cp "${script}" "${repo}/nix/scripts/check-winget-version.sh"
for spec in \
  'openssh|win/openssh|10.0.0.0|10.1.0.0' \
  'google-japanese-input|win/google-japanese-input|3.34.6260.0|3.35.6300.0' \
  'ntn|win/ntn|0.23.28|0.23.29' \
  'claude-code|win/claude-code|2.1.318|2.1.321' \
  'tailscale|win/tailscale|1.104.5|1.104.6' \
  'ghq|win/ghq|1.12.0|1.12.1' \
  'fzf|win/fzf|0.75.0|0.76.0' \
  'starship|win/starship|1.27.0|1.28.0' \
  'mise|win/mise|2026.12.0|2026.12.4' \
  'agy|win/agy|1.5.14|1.5.20' \
  'thorium|win/thorium|3.5.1|3.6.0' \
  'orca|win/orca|1.4.286|1.4.287' \
  'glab|win/glab|1.140.0|1.141.0' \
  'git|win/bootstrap|2.56.0.4|2.56.1' \
  'gh|win/bootstrap|2.103.3|2.104.0' \
  'pwsh|win/bootstrap|7.6.10.0|7.6.11.0' \
  'vs-buildtools|win/bootstrap|17.14.44|17.14.45' \
  'rustup|win/bootstrap|1.29.3|1.29.4'; do
  IFS='|' read -r pkg dir pinned newer <<<"${spec}"
  d=$(new_case "n3-${pkg}" "${pinned}" "${newer} 試したら設定が読めなかった")
  mkdir -p "${repo}/${dir}"
  if [[ ${dir} == win/bootstrap ]]; then
    # bootstrap の 5 つは ps1 を 1 つで持ち、見送りの一覧は名前ごとに skipped-versions/<名前>.txt
    mkdir -p "${repo}/${dir}/skipped-versions"
    cp "${d}/Install-Bootstrap.ps1" "${repo}/${dir}/"
    cp "${d}/skipped-versions.txt" "${repo}/${dir}/skipped-versions/${pkg}.txt"
  else
    cp "${d}/$(ps1_of "${pkg}")" "${d}/skipped-versions.txt" "${repo}/${dir}/"
  fi
  case ${pkg} in
    openssh) releases=${releases_now} ;;
    claude-code) releases=$(claude_releases_json 'v2.1.318|2026-11-04T00:01:03Z') ;;
    git) releases=$(plain_releases_json git-for-windows/git 'v2.56.0.windows.4|2026-10-26T07:05:26Z') ;;
    gh) releases=$(plain_releases_json cli/cli 'v2.103.3|2026-10-26T19:20:08Z') ;;
    *) releases='' ;;
  esac
  contents=$(contents_json "${pinned}" "${newer}")
  SCRIPT_FOR_TEST="${repo}/nix/scripts/check-winget-version.sh" FAKE_GH_CONTENTS="${contents}" \
    FAKE_GH_RELEASES="${releases}" run_args "${d}" 0 "${pkg}"
  if [[ $(rc "${d}") == 0 ]] && seen "${d}" -F "${dir}/$(ps1_of "${pkg}")" && seen "${d}" -F "${newer} は見送った"; then
    ok "${pkg}: 名前だけ渡すと、repo の ${dir}/ の ps1 と見送りの一覧を読む"
  else
    ng "${pkg}: 既定の場所" "rc=$(rc "${d}") calls=$(calls "${d}") $(outerr "${d}")"
  fi
done

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
