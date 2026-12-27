#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/check-codex-version.sh の振る舞いを、偽の curl・gh と使い捨ての releases.json で確かめる。
#
#   bash nix/tests/check-codex-version.test.sh [<script のパス>]
#
# flake の checks (check-codex-version-test) が Nix のサンドボックスで流す。ネットワークには出ない
# (gh は GraphQL の問い合わせに、ケースごとの release の一覧と固定した版の release の fixture から答え、curl は URL のホストとパスで
# fixture を返す)。使うのは bash・coreutils・grep・sed・jq だけ。
#
# ## 確かめること
#
#   - 固定した版の release (rust-v<版>) の 5 つの asset の digest と codex-package_SHA256SUMS の行が固定した値と同じで、新しい版が
#     無ければ exit 0。asset は名前で引き (変数 a0〜a4・sums)、SHA256SUMS は release の downloadUrl から落とす
#   - 固定した版の asset の digest が違う・無い、SHA256SUMS の行が違う・無い、SHA256SUMS の asset が無い、release が無い・prerelease
#     のときは exit 1 で、何が違うかを出す。GitHub Actions の中なら ::error の行にも出す
#   - 固定した版より新しい版が猶予 (7 日) の中なら ※ の行で知らせて exit 0 (GitHub Actions の中なら ::notice の行にも)
#   - 猶予がたった新しい版があれば exit 1 で、いちばん新しい版と、その版の SHA256SUMS の 5 つの target の sha256 (無い target は
#     無いと出す)・release の URL・上げ方の節を出す。SHA256SUMS を落とせなければ sha256 は不明と出す
#   - 数えるのは tag が rust-v<X.Y.Z> の release だけ (alpha などの後ろの付いた tag・頭の違う tag・draft・出た時刻の無いものは
#     数えない)。同じ版は早く出た方の日で数え、版は sort -V で比べる。release の一覧は新しく作った順に 100 件だけを問い合わせる
#   - 見送りの一覧 (releases.json の隣の skipped-versions.txt。「版 理由」。BOM・CRLF・注釈・空行も読む) の版は数えず、猶予が
#     たっていても「見送った」と出して exit 0。固定した版以下の行は消してよいと出す。書き損じの行は gh を呼ばずに exit 2
#   - releases.json が無い・JSON でない・版が X.Y.Z でない・sha256 の target が足りない・形が違う・余分な target があるときは、
#     gh を呼ばずに exit 2 (誤りを並べた文を出す)。猶予の日数が読めなくても exit 2
#   - gh が data の無い失敗を返す・release の一覧の別名だけが落ちる・固定した版の release の別名だけが落ちる・SHA256SUMS を
#     落とせないときは exit 2。知らせることがあれば 1 を優先する
#   - --json は 1 行の JSON (name codex・title・packageId null・固定した版・pinnedFile・skippedFile・pinnedListed null・
#     readmeSection・datesFrom github・datesChecked true・newer は新しい版を古い順に、見送った版は理由つきで、出た日・日数・
#     release の URL つき) を出して exit 0。固定した版の release は問い合わせず、curl も呼ばない。release の一覧が読めなければ、
#     何も出さずに exit 2 (わけは stderr)
#   - --json --offline は curl も gh も呼ばずに、固定した版だけを同じ形の 1 行で出す (newer は null、datesChecked は false)。
#     releases.json や見送りの一覧が読めなければ何も出さずに exit 2。--json の無い --offline は exit 2
#   - --pinned-only は固定した版だけを確かめる: 猶予がたった新しい版があっても、release の一覧が読めなくても exit 0 で、新しい版は
#     問い合わせず何も出さない。照合 (digest・SHA256SUMS・release の有る無し) が合わなければ exit 1、確かめられなければ exit 2、両方なら
#     1。見送りの一覧の書き損じは exit 2 で、固定した版以下の行は消してよいと出す。--json と一緒なら gh を呼ばずに exit 2
#   - 知らない引数・引数が多すぎるときは exit 2、-h は使い方を出して exit 0。gh と curl に stdin を渡さない
#
# ## 本物の curl と gh を見せない
#
# 手元の PATH には本物の curl と gh があり、見えると GitHub へ取りにいく。要るコマンドだけを symlink で並べた PATH で流す。偽物の
# shebang は $BASH から作る (サンドボックスに /usr/bin/env が無い)。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/check-codex-version.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/check-codex-version-test.XXXXXX")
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

# 要るコマンドだけを並べた PATH (curl と gh は入れない)
sys_bin="${work}/sys-bin"
mkdir -p "${sys_bin}"
for c in env grep sed cat cp mkdir mktemp rm dirname jq date sort tail head tr; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
done

# 2026-12-20 00:00 UTC。固定した版 0.177.3 は 2026-12-11 に出た
now=$(date -u -d '2026-12-20T00:00:00Z' +%s)
pinned=0.177.3
targets=(aarch64-apple-darwin aarch64-pc-windows-msvc aarch64-unknown-linux-musl x86_64-pc-windows-msvc x86_64-unknown-linux-musl)
dl=github.com/openai/codex/releases/download

# target ごとの固定した sha256 (a・b・c・d・e を 64 個)
sha_of() {
  case $1 in
    aarch64-apple-darwin) printf 'a%.0s' {1..64} ;;
    aarch64-pc-windows-msvc) printf 'b%.0s' {1..64} ;;
    aarch64-unknown-linux-musl) printf 'c%.0s' {1..64} ;;
    x86_64-pc-windows-msvc) printf 'd%.0s' {1..64} ;;
    x86_64-unknown-linux-musl) printf 'e%.0s' {1..64} ;;
  esac
}

# $1 日前 (UTC の ISO 8601)
iso_ago() {
  date -u -d "@$((now - $1 * 86400))" +%Y-%m-%dT%H:%M:%SZ
}

# releases.json を書く。$1: case、$2: 版、残り: 足す jq の式 (.sha256 を直すなど)
write_releases() {
  local d=$1 v=$2 t json e
  shift 2
  json=$(jq -cn --arg v "${v}" '{comment: "作り物", version: $v, sha256: {}}')
  for t in "${targets[@]}"; do
    json=$(jq -c --arg t "${t}" --arg s "$(sha_of "${t}")" '.sha256[$t] = $s' <<<"${json}")
  done
  for e in "$@"; do
    json=$(jq -c "${e}" <<<"${json}")
  done
  printf '%s\n' "${json}" >"${d}/releases.json"
}

# 版 $2 の SHA256SUMS を、ケース $1 の web に置く (5 つの target と、ほかの asset の行)。残り: sed の式 (行を直す)
put_sums() {
  local d=$1 v=$2 t dir e
  shift 2
  dir="${d}/web/${dl}/rust-v${v}"
  mkdir -p "${dir}"
  {
    printf '%s  %s\n' "$(printf 'f%.0s' {1..64})" codex-app-server-package-x86_64-unknown-linux-musl.tar.gz
    for t in "${targets[@]}"; do
      printf '%s  codex-package-%s.tar.gz\n' "$(sha_of "${t}")" "${t}"
    done
  } >"${dir}/codex-package_SHA256SUMS"
  for e in "$@"; do
    sed -i "${e}" "${dir}/codex-package_SHA256SUMS"
  done
}

# 固定した版の release の fixture (asset の名前から digest と downloadUrl)。$1: case、残り: 足す jq の式
put_pinned() {
  local d=$1 t json e
  shift
  json=$(jq -cn --arg tag "rust-v${pinned}" '{tagName: $tag, isDraft: false, isPrerelease: false,
    url: ("https://github.com/openai/codex/releases/tag/" + $tag), assets: {}}')
  for t in "${targets[@]}"; do
    json=$(jq -c --arg n "codex-package-${t}.tar.gz" --arg s "sha256:$(sha_of "${t}")" '.assets[$n] = {digest: $s}' <<<"${json}")
  done
  json=$(jq -c --arg u "https://${dl}/rust-v${pinned}/codex-package_SHA256SUMS" '.assets["codex-package_SHA256SUMS"] = {downloadUrl: $u}' <<<"${json}")
  for e in "$@"; do
    json=$(jq -c "${e}" <<<"${json}")
  done
  printf '%s\n' "${json}" >"${d}/gh/pinned.json"
}

# release の一覧の頭 (新しく作った順の先頭) に 1 つ足す。$1: case、$2: tag、$3: 出てからの日数 (空なら publishedAt が null)、$4: 1 なら draft
add_release() {
  local d=$1 tag=$2 days=$3 draft=${4:-0} at=null
  if [[ -n ${days} ]]; then
    at="\"$(iso_ago "${days}")\""
  fi
  jq -c --arg tag "${tag}" --argjson at "${at}" --argjson draft "$([[ ${draft} == 1 ]] && echo true || echo false)" \
    '[{tagName: $tag, publishedAt: $at, isDraft: $draft, isPrerelease: ($tag | test("-(alpha|beta)")),
      url: ("https://github.com/openai/codex/releases/tag/" + $tag)}] + .' "${d}/gh/releases.json" >"${d}/gh/releases.json.new"
  mv "${d}/gh/releases.json.new" "${d}/gh/releases.json"
}

# 1 ケースぶんの場所を作る。$1: 名前。固定した版は 0.177.3 (8 日前に出た)。release の一覧には固定した版と、その前の版と alpha がある
new_case() {
  local d="${work}/$1"
  mkdir -p "${d}/bin" "${d}/gh" "${d}/web"
  write_releases "${d}" "${pinned}"
  put_pinned "${d}"
  put_sums "${d}" "${pinned}"
  echo '[]' >"${d}/gh/releases.json"
  add_release "${d}" rust-v0.176.0 10
  add_release "${d}" rust-v0.177.0-alpha.3 9
  add_release "${d}" "rust-v${pinned}" 8
  # 偽の curl。引数を記録し、stdin を読み切って curl-stdin に足す (script が </dev/null を付けていれば空)。
  # -o なら <URL のホストとパス> を web から写し、無ければ 22 (curl -f の HTTP エラー)
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
printf '%s\n' "$*" >>"${FAKE_DIR}/curl-calls"
cat >>"${FAKE_DIR}/curl-stdin"
dest='' url=''
while (($#)); do
  case $1 in
    -o)
      dest=$2
      shift 2
      ;;
    --max-time)
      shift 2
      ;;
    -*) shift ;;
    *)
      url=$1
      shift
      ;;
  esac
done
src="${FAKE_DIR}/web/${url#https://}"
[[ -f ${src} ]] || exit 22
cp "${src}" "${dest}"
EOF
  } >"${d}/bin/curl"
  # 偽の gh。gh api graphql の問い合わせを読み、本物と同じ形の答えを返す。問い合わせごとに、変数と欄 (pinned・releases) を 1 行にして
  # gh-calls に足し、stdin を読み切って gh-stdin に足す。
  #   releases   <case>/gh/releases.json (新しく作った順の release の一覧) の先頭から変数 first 件。無ければ別名が null と NOT_FOUND の誤り
  #   pinned     <case>/gh/pinned.json の release。変数 a<番号>・sums の名前の asset を、その別名の nodes に入れる (無い asset は空)。
  #              pinned.json が無ければ release が null (errors なし)。FAKE_GH_FAIL_PINNED があれば別名が null と誤り。
  #              FAKE_GH_FAIL_RELEASE があれば release だけが null と誤り (GitHub の一部だけの失敗)
  #   FAKE_GH_FAIL があれば、data の無い失敗 (stderr に gh: HTTP 502、終了コード 1)
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
[[ $1 == api && $2 == graphql ]] || { echo "偽の gh: api graphql 以外は知らない: $*" >&2; exit 99; }
cat >>"${FAKE_DIR}/gh-stdin"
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
parts=''
if [[ ${query} == *' pinned: repository(owner: $owner, name: $name)'* ]]; then
  parts+='pinned '
fi
if [[ ${query} == *' releases: repository(owner: $owner, name: $name) { releases(first: $first, orderBy: {field: CREATED_AT, direction: DESC})'* ]]; then
  parts+='releases'
fi
printf 'graphql %s | %s\n' "${logged[*]}" "${parts% }" >>"${FAKE_DIR}/gh-calls"
if [[ -n ${FAKE_GH_FAIL-} ]]; then
  echo 'gh: HTTP 502' >&2
  exit 1
fi
data='{}'
errors='[]'
if [[ ${parts} == *pinned* ]]; then
  if [[ -n ${FAKE_GH_FAIL_PINNED-} ]]; then
    data=$(jq -c '.pinned = null' <<<"${data}")
    errors=$(jq -c '. + [{path: ["pinned", "release"], message: "Something went wrong while executing your query."}]' <<<"${errors}")
  elif [[ -n ${FAKE_GH_FAIL_RELEASE-} ]]; then
    data=$(jq -c '.pinned = {release: null}' <<<"${data}")
    errors=$(jq -c '. + [{path: ["pinned", "release"], message: "Something went wrong while executing your query."}]' <<<"${errors}")
  elif [[ -f ${FAKE_DIR}/gh/pinned.json ]]; then
    rel=$(jq -c '{tagName, isDraft, isPrerelease, url}' "${FAKE_DIR}/gh/pinned.json")
    for k in "${!var[@]}"; do
      [[ ${k} =~ ^(a[0-9]+|sums)$ ]] || continue
      rel=$(jq -c --arg k "${k}" --arg n "${var[${k}]}" --slurpfile p "${FAKE_DIR}/gh/pinned.json" \
        '.[$k] = {nodes: [($p[0].assets[$n] // empty) | {name: $n} + .]}' <<<"${rel}")
    done
    data=$(jq -c --argjson r "${rel}" '.pinned = {release: $r}' <<<"${data}")
  else
    data=$(jq -c '.pinned = {release: null}' <<<"${data}")
  fi
fi
if [[ ${parts} == *releases* ]]; then
  if [[ -f ${FAKE_DIR}/gh/releases.json ]]; then
    data=$(jq -c --argjson first "${var[first]}" --slurpfile r "${FAKE_DIR}/gh/releases.json" \
      '.releases = {releases: {nodes: $r[0][0:$first]}}' <<<"${data}")
  else
    data=$(jq -c '.releases = null' <<<"${data}")
    errors=$(jq -c --arg r "${var[owner]}/${var[name]}" '. + [{path: ["releases"], type: "NOT_FOUND",
      message: ("Could not resolve to a Repository with the name '"'"'" + $r + "'"'"'.")}]' <<<"${errors}")
  fi
fi
jq -cn --argjson d "${data}" --argjson e "${errors}" '{data: $d} + (if ($e | length) > 0 then {errors: $e} else {} end)'
if [[ ${errors} != '[]' ]]; then
  jq -r '"gh: " + .[0].message' <<<"${errors}" >&2
  exit 1
fi
exit 0
EOF
  } >"${d}/bin/gh"
  chmod +x "${d}/bin/curl" "${d}/bin/gh"
  echo "${d}"
}

# $1: case、残り: script の引数 (既定は releases.json)。環境変数は呼び出し側で付ける。stdin には字を流す (script が gh と curl に
# 渡していないかを見る)
# 引数にファイルのパス (- で始まらないもの) が無ければ、その場の releases.json を足す (script の既定は repo の中のパスで、試験の場所
# (nix の store の写し) には無い)
run() {
  local d=$1
  shift
  local args=("$@") a path=0
  for a in "${args[@]}"; do
    [[ ${a} == -* ]] || path=1
  done
  if ((! path)); then
    args+=("${d}/releases.json")
  fi
  env PATH="${d}/bin:${sys_bin}" FAKE_DIR="${d}" CHECK_CODEX_NOW="${now}" "${BASH}" "${script}" "${args[@]}" \
    >"${d}/out" 2>"${d}/err" <<<'stdin-leak'
  echo $? >"${d}/rc"
}

rc() { cat "$1/rc"; }
outerr() { cat "$1/out" "$1/err"; }
# 判定の grep -q はパイプで受けず、ファイルを直に読む (pjp-shell-traps の SIGPIPE と pipefail)
seen() {
  local d=$1
  shift
  grep -q "$@" "${d}/out" "${d}/err"
}
gh_called() { [[ -s $1/gh-calls ]]; }
curl_called() { [[ -s $1/curl-calls ]]; }

echo "== check-codex-version.sh: ${script}"

# 1. 揃っている: 5 つの digest と SHA256SUMS の行が同じで、新しい版は無い。asset は名前で引き、SHA256SUMS は downloadUrl から落とす。
#    gh と curl に stdin を渡さない
d=$(new_case c1)
run "${d}"
if [[ $(rc "${d}") == 0 ]] && [[ $(grep -c '^同じ: 0.177.3 の codex-package-' "${d}/out") == 5 ]] \
  && seen "${d}" -F '新しい版は無い: 0.177.3 が最新' && seen "${d}" -F '固定した版の asset は変わっておらず' \
  && grep -qF 'a0=codex-package-aarch64-apple-darwin.tar.gz' "${d}/gh-calls" \
  && grep -qF 'a4=codex-package-x86_64-unknown-linux-musl.tar.gz' "${d}/gh-calls" \
  && grep -qF 'tag=rust-v0.177.3' "${d}/gh-calls" && grep -qF 'first=100' "${d}/gh-calls" \
  && grep -qF '| pinned releases' "${d}/gh-calls" && [[ $(grep -c '' "${d}/gh-calls") == 1 ]] \
  && grep -qF "https://${dl}/rust-v0.177.3/codex-package_SHA256SUMS" "${d}/curl-calls"; then
  ok "揃っていれば exit 0 (asset は名前で引き、SHA256SUMS は downloadUrl から落とす。gh は 1 回)"
else
  ng "揃っている" "rc=$(rc "${d}") gh=$(cat "${d}/gh-calls" 2>/dev/null) curl=$(cat "${d}/curl-calls" 2>/dev/null) $(outerr "${d}")"
fi
if [[ -e ${d}/gh-stdin && ! -s ${d}/gh-stdin && -e ${d}/curl-stdin && ! -s ${d}/curl-stdin ]]; then
  ok "gh と curl に stdin を渡さない"
else
  ng "gh か curl に stdin を渡した" "gh: $(cat "${d}/gh-stdin" 2>/dev/null) curl: $(cat "${d}/curl-stdin" 2>/dev/null)"
fi

# 2. 固定した版の asset の digest が違う・無い: exit 1 (GitHub Actions の中なら ::error の行にも)
d=$(new_case c2)
put_pinned "${d}" '.assets["codex-package-x86_64-pc-windows-msvc.tar.gz"].digest = "sha256:0123"' \
  'del(.assets["codex-package-aarch64-apple-darwin.tar.gz"])'
GITHUB_ACTIONS=true run "${d}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '0.177.3 の codex-package-x86_64-pc-windows-msvc.tar.gz の digest (sha256:0123) が、固定した値' \
  && seen "${d}" -F 'codex-package-aarch64-apple-darwin.tar.gz が無いか、digest が無い' \
  && seen "${d}" -F '::error title=Codex CLI の固定した版::' \
  && [[ $(grep -c '^同じ: ' "${d}/out") == 3 ]]; then
  ok "固定した版の asset の digest が違う・無いときは exit 1 (::error の行も)"
else
  ng "digest の違い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 3. SHA256SUMS の行が違う・無い: exit 1。SHA256SUMS の asset が無い: exit 1
d=$(new_case c3)
put_sums "${d}" "${pinned}" "s/^c\{64\}  codex-package-aarch64-unknown-linux-musl/$(printf '9%.0s' {1..64})  codex-package-aarch64-unknown-linux-musl/" \
  '/codex-package-x86_64-unknown-linux-musl/d'
run "${d}"
d2=$(new_case c3b)
put_pinned "${d2}" 'del(.assets["codex-package_SHA256SUMS"])'
run "${d2}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F "codex-package_SHA256SUMS の codex-package-aarch64-unknown-linux-musl.tar.gz の行 ($(printf '9%.0s' {1..64})) が、固定した値" \
  && seen "${d}" -F 'codex-package_SHA256SUMS の codex-package-x86_64-unknown-linux-musl.tar.gz の行 (無い) が、固定した値' \
  && ! seen "${d}" -F 'codex-package-aarch64-apple-darwin.tar.gz の行' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F 'rust-v0.177.3 に codex-package_SHA256SUMS が無い' && ! curl_called "${d2}"; then
  ok "SHA256SUMS の行が違う・無い、SHA256SUMS の asset が無いときは exit 1"
else
  ng "SHA256SUMS の違い" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 4. 固定した版の release が無い・prerelease: exit 1
d=$(new_case c4)
rm "${d}/gh/pinned.json"
run "${d}"
d2=$(new_case c4b)
put_pinned "${d2}" '.isPrerelease = true'
run "${d2}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '固定した版の release rust-v0.177.3 が GitHub に無い' && ! curl_called "${d}" \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F 'rust-v0.177.3 が prerelease になっている'; then
  ok "固定した版の release が無い・prerelease なら exit 1"
else
  ng "固定した版の release" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 5. 新しい版が猶予の中 (6 日): ※ の行で知らせて exit 0 (GitHub Actions の中なら ::notice の行にも)
d=$(new_case c5)
add_release "${d}" rust-v0.177.4 6
GITHUB_ACTIONS=true run "${d}"
if [[ $(rc "${d}") == 0 ]] && seen "${d}" -F '※ 新しい版 0.177.4 (公開 2026-12-14, 6 日前。あと 1 日) は猶予の中 (固定した版 0.177.3)' \
  && seen "${d}" -F '::notice title=Codex CLI の固定した版::' && ! seen "${d}" -F '::error'; then
  ok "新しい版が猶予の中なら ※ の行と ::notice で知らせて exit 0"
else
  ng "猶予の中" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 6. 猶予がたった新しい版: exit 1 で、いちばん新しい版の 5 つの sha256 (無い target は無い)・release の URL・上げ方を出す。
#    猶予の中の版は ※ に残す。SHA256SUMS を落とせなければ不明と出す
d=$(new_case c6)
add_release "${d}" rust-v0.178.0 12
add_release "${d}" rust-v0.178.1 9
add_release "${d}" rust-v0.179.0 2
put_sums "${d}" 0.178.1 '/codex-package-aarch64-apple-darwin/d'
GITHUB_ACTIONS=true run "${d}"
d2=$(new_case c6b)
add_release "${d2}" rust-v0.178.0 12
run "${d2}"
if [[ $(rc "${d}") == 1 ]] \
  && seen "${d}" -F "!! 新しい版 0.178.1 が公開から 9 日たった (公開 2026-12-11・猶予 7 日)。sha256 aarch64-apple-darwin 無い (この版には上げられない)・aarch64-pc-windows-msvc $(sha_of aarch64-pc-windows-msvc)・" \
  && seen "${d}" -F "x86_64-unknown-linux-musl $(sha_of x86_64-unknown-linux-musl)。release: https://github.com/openai/codex/releases/tag/rust-v0.178.1。上げ方は win/README.md の「Codex CLI の新しい版が出たとき」" \
  && seen "${d}" -F '※ 新しい版 0.179.0 (公開 2026-12-18, 2 日前。あと 5 日) は猶予の中' \
  && seen "${d}" -F '::error title=Codex CLI の固定した版::新しい版 0.178.1' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F '新しい版 0.178.0 が公開から 12 日たった' && seen "${d2}" -F 'sha256 不明 (codex-package_SHA256SUMS を落とせない)'; then
  ok "猶予がたった新しい版は exit 1 で、いちばん新しい版の sha256 (無い target は無い)・URL・上げ方を出す (落とせなければ不明)"
else
  ng "猶予がたった" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 7. 数えない release: alpha (後ろの付いた tag)・頭の違う tag・draft・出た時刻の無いもの。同じ版は早く出た方の日。版は sort -V で比べる
d=$(new_case c7)
add_release "${d}" rust-v0.178.0-alpha.1 20
add_release "${d}" v0.180.0 20
add_release "${d}" codex-v0.181.0 20
add_release "${d}" rust-v0.182.0 '' 1
add_release "${d}" rust-v0.183.0 ''
add_release "${d}" rust-v0.177.10 3
add_release "${d}" rust-v0.177.10 30
run "${d}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '新しい版 0.177.10 が公開から 30 日たった' \
  && ! seen "${d}" -F '0.178.0' && ! seen "${d}" -F '0.180.0' && ! seen "${d}" -F '0.181.0' && ! seen "${d}" -F '0.182.0' \
  && ! seen "${d}" -F '0.183.0'; then
  ok "alpha・頭の違う tag・draft・出た時刻の無い release は数えず、同じ版は早く出た方の日で、版は sort -V で比べる"
else
  ng "数えない release" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 8. 見送りの一覧: 見送った版は猶予がたっていても数えずに「見送った」と出す。BOM・CRLF・注釈・空行も読み、同じ版は初めの行。
#    固定した版以下の行は消してよいと出す
d=$(new_case c8)
add_release "${d}" rust-v0.178.0 20
printf '\xef\xbb\xbf# 注釈\r\n\r\n0.178.0 試したら sandbox が動かなかった\r\n0.178.0 二つ目\r\n0.170.0 前に見送った\r\n' >"${d}/skipped-versions.txt"
run "${d}"
if [[ $(rc "${d}") == 0 ]] && seen "${d}" -xF '  0.178.0 は見送った (試したら sandbox が動かなかった)' \
  && seen "${d}" -F '※ 見送りの一覧 (' && seen "${d}" -F 'の 0.170.0 は固定した版 (0.177.3) 以下なので、消してよい' \
  && ! seen "${d}" -F '新しい版 0.178.0 が公開から'; then
  ok "見送った版は数えずに「見送った」と出し (BOM・CRLF・注釈・初めの行)、固定した版以下の行は消してよいと出す"
else
  ng "見送りの一覧" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 9. 見送りの一覧の書き損じ: gh を呼ばずに exit 2 (書き方を添える)
d=$(new_case c9)
printf '0.178 速すぎた\n' >"${d}/skipped-versions.txt"
run "${d}"
d2=$(new_case c9b)
printf '0.178.0\n' >"${d2}/skipped-versions.txt"
run "${d2}" --json "${d2}/releases.json"
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F '!! 見送りの一覧の 1 行目が読めません (' \
  && seen "${d}" -F '   1 行に「版 理由」を空白で区切って書く。版は Codex CLI の版の形 (例: 0.171.0 試したら設定が読めなかった)。' \
  && [[ $(rc "${d2}") == 2 ]] && ! gh_called "${d2}" && [[ ! -s ${d2}/out ]]; then
  ok "見送りの一覧の書き損じは gh を呼ばずに exit 2 (--json でも何も出さない)"
else
  ng "見送りの一覧の書き損じ" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 10. releases.json の誤り: 無い・JSON でない・版の形でない・target が足りない・sha256 の形でない・余分な target。gh を呼ばずに exit 2
d=$(new_case c10)
rm "${d}/releases.json"
run "${d}"
d2=$(new_case c10b)
echo 'not json' >"${d2}/releases.json"
run "${d2}"
d3=$(new_case c10c)
write_releases "${d3}" 0.177 'del(.sha256["aarch64-apple-darwin"])' '.sha256["x86_64-pc-windows-msvc"] = "ABC"' '.sha256["riscv64-linux"] = "x"'
run "${d3}"
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F "!! releases.json が読めません (無い・JSON でない): ${d}/releases.json" \
  && [[ $(rc "${d2}") == 2 ]] && ! gh_called "${d2}" && seen "${d2}" -F 'releases.json が読めません' \
  && [[ $(rc "${d3}") == 2 ]] && ! gh_called "${d3}" \
  && seen "${d3}" -F "!! releases.json から固定した版と sha256 を読めません (version=0.177 sha256.aarch64-apple-darwin= sha256.x86_64-pc-windows-msvc=ABC sha256.riscv64-linux=(知らない target)): ${d3}/releases.json"; then
  ok "releases.json が無い・JSON でない・版や sha256 の形でない・target が足りない・余分な target は gh を呼ばずに exit 2"
else
  ng "releases.json の誤り" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d3}")"
fi

# 11. 確かめられない: data の無い失敗・release の一覧だけが落ちる・固定した版の release だけが落ちる・SHA256SUMS を落とせない。
#     知らせることがあれば 1 を優先する
d=$(new_case c11)
FAKE_GH_FAIL=1 run "${d}"
d2=$(new_case c11b)
rm "${d2}/gh/releases.json"
run "${d2}"
d3=$(new_case c11c)
add_release "${d3}" rust-v0.178.0 20
FAKE_GH_FAIL_PINNED=1 run "${d3}"
d4=$(new_case c11d)
rm "${d4}/web/${dl}/rust-v${pinned}/codex-package_SHA256SUMS"
run "${d4}"
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -xF '!! GitHub を読めませんでした (gh api graphql):' && seen "${d}" -xF '   gh: HTTP 502' \
  && [[ $(rc "${d2}") == 2 ]] && [[ $(grep -c '^同じ: ' "${d2}/out") == 5 ]] \
  && seen "${d2}" -F "!! 確かめられなかった: GitHub の openai/codex の release の一覧を読めない (gh api graphql: Could not resolve to a Repository with the name 'openai/codex'.)" \
  && [[ $(rc "${d3}") == 1 ]] && seen "${d3}" -F 'release rust-v0.177.3 を読めない (gh api graphql: Something went wrong while executing your query.)' \
  && seen "${d3}" -F '新しい版 0.178.0 が公開から 20 日たった' \
  && [[ $(rc "${d4}") == 2 ]] && seen "${d4}" -F '0.177.3 の codex-package_SHA256SUMS を落とせない'; then
  ok "data の無い失敗・release の一覧や固定した版の release の失敗・SHA256SUMS を落とせないときは exit 2 (知らせることがあれば 1)"
else
  ng "確かめられない" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}")"
fi

# 12. 猶予の日数が読めない: exit 2
d=$(new_case c12)
CHECK_CODEX_GRACE_DAYS=07 run "${d}"
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F '猶予の日数が読めません (CHECK_CODEX_GRACE_DAYS=07)'; then
  ok "猶予の日数が読めなければ exit 2"
else
  ng "猶予の日数" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 13. --json: 新しい版を古い順に (見送った版は理由つき)、出た日・日数・release の URL つきで 1 行に出す。固定した版の release は
#     問い合わせず、curl も呼ばない
d=$(new_case c13)
add_release "${d}" rust-v0.178.0 12
add_release "${d}" rust-v0.177.10 9
add_release "${d}" rust-v0.179.0-alpha.2 3
add_release "${d}" rust-v0.178.1 2
printf '0.178.0 試したら sandbox が動かなかった\n' >"${d}/skipped-versions.txt"
run "${d}" --json --dates "${d}/releases.json"
if [[ $(rc "${d}") == 0 ]] && [[ $(grep -c '' "${d}/out") == 1 ]] && jq -e --arg rf "${d}/releases.json" --arg sf "${d}/skipped-versions.txt" '
    .name == "codex" and .title == "Codex CLI" and .packageId == null and .pinned == "0.177.3"
    and .pinnedFile == $rf and .skippedFile == $sf and .pinnedListed == null
    and .readmeSection == "Codex CLI の新しい版が出たとき" and .datesFrom == "github" and .datesChecked == true
    and .datesProblem == null
    and .newer == [
      {version: "0.177.10", skipped: null, published: "2026-12-11", age: 9, url: "https://github.com/openai/codex/releases/tag/rust-v0.177.10"},
      {version: "0.178.0", skipped: "試したら sandbox が動かなかった", published: "2026-12-08", age: 12,
        url: "https://github.com/openai/codex/releases/tag/rust-v0.178.0"},
      {version: "0.178.1", skipped: null, published: "2026-12-18", age: 2, url: "https://github.com/openai/codex/releases/tag/rust-v0.178.1"}]' \
  "${d}/out" >/dev/null \
  && grep -qF '| releases' "${d}/gh-calls" && ! grep -qF 'pinned' "${d}/gh-calls" && ! curl_called "${d}"; then
  ok "--json は新しい版を古い順に (見送った版は理由つき) 1 行で出し、固定した版の release は問い合わせず curl も呼ばない"
else
  ng "--json" "rc=$(rc "${d}") gh=$(cat "${d}/gh-calls" 2>/dev/null) $(outerr "${d}")"
fi

# 14. --json で release の一覧が読めない: 何も出さずに exit 2 (わけは stderr に、別名の誤りの文)
d=$(new_case c14)
rm "${d}/gh/releases.json"
run "${d}" --json
if [[ $(rc "${d}") == 2 ]] && [[ ! -s ${d}/out ]] \
  && seen "${d}" -xF '!! GitHub の openai/codex の release の一覧を読めませんでした (gh api graphql):' \
  && seen "${d}" -xF "   Could not resolve to a Repository with the name 'openai/codex'."; then
  ok "--json で release の一覧が読めなければ、何も出さずに exit 2"
else
  ng "--json の失敗" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 15. --json --offline: curl も gh も呼ばずに固定した版だけを出す。releases.json が読めなければ何も出さずに exit 2。--json の無い
#     --offline は exit 2
d=$(new_case c15)
run "${d}" --json --offline
d2=$(new_case c15b)
echo '{}' >"${d2}/releases.json"
run "${d2}" --json --offline
d3=$(new_case c15c)
run "${d3}" --offline
if [[ $(rc "${d}") == 0 ]] && ! gh_called "${d}" && ! curl_called "${d}" && jq -e '.name == "codex" and .pinned == "0.177.3"
    and .newer == null and .datesChecked == false and .pinnedListed == null and .packageId == null' "${d}/out" >/dev/null \
  && [[ $(rc "${d2}") == 2 ]] && [[ ! -s ${d2}/out ]] && [[ $(rc "${d3}") == 2 ]] && ! gh_called "${d3}"; then
  ok "--json --offline は gh も curl も呼ばずに固定した版だけを出す (読めなければ exit 2)。--json の無い --offline は exit 2"
else
  ng "--json --offline" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 16. 引数: 知らない引数・引数が多すぎるときは exit 2、-h は使い方を出して exit 0
d=$(new_case c16)
run "${d}" --bogus
d2=$(new_case c16b)
run "${d2}" a b c
d3=$(new_case c16c)
run "${d3}" -h
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -F '不明な引数です: --bogus' && [[ $(rc "${d2}") == 2 ]] \
  && [[ $(rc "${d3}") == 0 ]] && seen "${d3}" -F '使い方:' && ! gh_called "${d}" && ! gh_called "${d3}"; then
  ok "知らない引数・多すぎる引数は exit 2、-h は使い方を出して exit 0"
else
  ng "引数" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}")"
fi

# 17. --pinned-only: 猶予がたった新しい版・猶予の中の版があっても exit 0 で、新しい版のことは何も出さない。GitHub には固定した版の
#     release だけを問い合わせる (欄は pinned だけで、一覧の件数の変数 first も無い) ので、release の一覧が読めなくても確かめられる。
#     ファイルの引数の後ろに置いても効く
d=$(new_case c17)
add_release "${d}" rust-v0.178.0 20
add_release "${d}" rust-v0.179.0 2
GITHUB_ACTIONS=true run "${d}" --pinned-only
d2=$(new_case c17b)
rm "${d2}/gh/releases.json"
run "${d2}" "${d2}/releases.json" --pinned-only
if [[ $(rc "${d}") == 0 ]] && [[ $(grep -c '^同じ: 0.177.3 の codex-package-' "${d}/out") == 5 ]] \
  && seen "${d}" -xF '固定した版の asset は変わっていない (--pinned-only: 新しい版は見ていない)。' \
  && ! seen "${d}" -F '0.178.0' && ! seen "${d}" -F '0.179.0' && ! seen "${d}" '^::' \
  && [[ $(grep -c '' "${d}/gh-calls") == 1 ]] && grep -q ' | pinned$' "${d}/gh-calls" && ! grep -qF 'first=' "${d}/gh-calls" \
  && [[ $(rc "${d2}") == 0 ]] && [[ $(grep -c '^同じ: ' "${d2}/out") == 5 ]]; then
  ok "--pinned-only は、猶予がたった新しい版があっても release の一覧が読めなくても exit 0 (固定した版の release だけを問い合わせる)"
else
  ng "--pinned-only" "rc=$(rc "${d}")/$(rc "${d2}") gh=$(cat "${d}/gh-calls" 2>/dev/null) $(outerr "${d}") / $(outerr "${d2}")"
fi

# 18. --pinned-only でも照合は減らない: digest の違い・SHA256SUMS の行が無い・release が無いは exit 1 (::error の行も)
d=$(new_case c18)
put_pinned "${d}" '.assets["codex-package-x86_64-pc-windows-msvc.tar.gz"].digest = "sha256:0123"'
GITHUB_ACTIONS=true run "${d}" --pinned-only
d2=$(new_case c18b)
put_sums "${d2}" "${pinned}" '/codex-package-x86_64-unknown-linux-musl/d'
run "${d2}" --pinned-only
d3=$(new_case c18c)
rm "${d3}/gh/pinned.json"
run "${d3}" --pinned-only
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '::error title=Codex CLI の固定した版::0.177.3 の codex-package-x86_64-pc-windows-msvc.tar.gz の digest (sha256:0123) が、固定した値' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F 'codex-package_SHA256SUMS の codex-package-x86_64-unknown-linux-musl.tar.gz の行 (無い) が、固定した値' \
  && [[ $(rc "${d3}") == 1 ]] && seen "${d3}" -F '固定した版の release rust-v0.177.3 が GitHub に無い'; then
  ok "--pinned-only でも、digest の違い・SHA256SUMS の行が無い・release が無いは exit 1"
else
  ng "--pinned-only の照合" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}")"
fi

# 19. --pinned-only で確かめられない: data の無い失敗・固定した版の release の失敗 (release だけが null で誤りの付いた応答も)・SHA256SUMS を
#     落とせないときは exit 2。合わないのと両方なら exit 1 で、どちらも出す
d=$(new_case c19)
FAKE_GH_FAIL=1 run "${d}" --pinned-only
d2=$(new_case c19b)
FAKE_GH_FAIL_PINNED=1 run "${d2}" --pinned-only
d3=$(new_case c19c)
rm "${d3}/web/${dl}/rust-v${pinned}/codex-package_SHA256SUMS"
run "${d3}" --pinned-only
d4=$(new_case c19d)
put_pinned "${d4}" '.assets["codex-package-x86_64-pc-windows-msvc.tar.gz"].digest = "sha256:0123"'
rm "${d4}/web/${dl}/rust-v${pinned}/codex-package_SHA256SUMS"
run "${d4}" --pinned-only
d5=$(new_case c19e)
FAKE_GH_FAIL_RELEASE=1 run "${d5}" --pinned-only
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -xF '!! GitHub を読めませんでした (gh api graphql):' \
  && [[ $(rc "${d2}") == 2 ]] && seen "${d2}" -F 'release rust-v0.177.3 を読めない' \
  && [[ $(rc "${d3}") == 2 ]] && seen "${d3}" -F '0.177.3 の codex-package_SHA256SUMS を落とせない' \
  && ! seen "${d3}" -F '固定した版の asset は変わっていない' \
  && [[ $(rc "${d4}") == 1 ]] && seen "${d4}" -F 'の digest (sha256:0123) が' && seen "${d4}" -F 'codex-package_SHA256SUMS を落とせない' \
  && [[ $(rc "${d5}") == 2 ]] && seen "${d5}" -F 'release rust-v0.177.3 を読めない (gh api graphql: Something went wrong while executing your query.)' \
  && ! seen "${d5}" -F 'GitHub に無い'; then
  ok "--pinned-only で確かめられなければ exit 2 (release だけが null で誤りの付いた応答も。合わないのと両方なら 1 で、どちらも出す)"
else
  ng "--pinned-only で確かめられない" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}")/$(rc "${d5}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}") / $(outerr "${d4}") / $(outerr "${d5}")"
fi

# 20. --pinned-only と見送りの一覧・--json: 書き損じは gh を呼ばずに exit 2。固定した版以下の行は消してよいと出すだけ。--json と一緒なら
#     gh を呼ばずに exit 2
d=$(new_case c20)
printf '0.178.0\n' >"${d}/skipped-versions.txt"
run "${d}" --pinned-only
d2=$(new_case c20b)
printf '0.170.0 前に見送った\n0.178.0 試したら sandbox が動かなかった\n' >"${d2}/skipped-versions.txt"
run "${d2}" --pinned-only
d3=$(new_case c20c)
run "${d3}" --pinned-only --json
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F '!! 見送りの一覧の 1 行目が読めません (' \
  && [[ $(rc "${d2}") == 0 ]] && seen "${d2}" -F 'の 0.170.0 は固定した版 (0.177.3) 以下なので、消してよい' && ! seen "${d2}" -F '0.178.0' \
  && [[ $(rc "${d3}") == 2 ]] && ! gh_called "${d3}" && [[ ! -s ${d3}/out ]] && seen "${d3}" -F -- '--pinned-only は --json と一緒に使えません'; then
  ok "--pinned-only: 見送りの一覧の書き損じは exit 2、固定した版以下の行は消してよいと出す。--json と一緒なら exit 2"
else
  ng "--pinned-only と見送りの一覧・--json" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
