#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/check-claude-code-version.sh の振る舞いを、偽の curl・gh と使い捨ての releases.json・鍵で確かめる。
#
#   bash nix/tests/check-claude-code-version.test.sh [<script のパス>]
#
# flake の checks (check-claude-code-version-test) が Nix のサンドボックスで流す。ネットワークには出ない
# (gh は GraphQL の問い合わせに、ケースごとの release の一覧と固定した版の release の fixture から答え、curl は URL のホストとパスで
# fixture を返す)。SHASUMS256.txt の署名は、試験の中で作った使い捨ての ed25519 の鍵 (A と B) で本物の gpg が書き、script は本物の gpg・
# gpgv で確かめる (A を Anthropic の鍵の代わりにし、指紋を CHECK_CLAUDE_CODE_KEY_FPR で渡す)。使うのは bash・coreutils・grep・sed・awk・
# jq・gpg・gpgv だけ。
#
# ## 確かめること
#
#   - 固定した版の release (v<版>) の 5 つの asset の digest と SHASUMS256.txt の行が固定した値と同じで、SHASUMS256.txt.sig が鍵 A の
#     署名で、新しい版が無ければ exit 0。asset は名前で引き (変数 a0〜a4・sums・sig。Windows は .zip、ほかは .tar.gz)、SHASUMS256.txt と
#     SHASUMS256.txt.sig は release の downloadUrl から落とす
#   - 固定した版の asset の digest が違う・無い、SHASUMS256.txt の行が違う・無い、SHASUMS256.txt の asset が無い、release が無い・
#     prerelease のときは exit 1 で、何が違うかを出す。GitHub Actions の中なら ::error の行にも出す
#   - 署名: SHASUMS256.txt を署名の後で書き換えた (BADSIG)・鍵 B が署名した (NO_PUBKEY)・SHASUMS256.txt.sig の asset が無いときは exit 1。
#     SHASUMS256.txt.sig を落とせないときは exit 2
#   - 鍵: release-key.asc が無い・指紋が CHECK_CLAUDE_CODE_KEY_FPR でない・鍵が 2 つあるときは exit 2 で、署名は確かめずに digest と
#     SHASUMS256.txt の行は照らす。猶予がたった新しい版の sha256 は出さない
#   - 固定した版より新しい版が猶予 (7 日) の中なら ※ の行で知らせて exit 0 (GitHub Actions の中なら ::notice の行にも)
#   - 猶予がたった新しい版があれば exit 1 で、いちばん新しい版と、その版の SHASUMS256.txt の 5 つの platform の sha256 (署名を確かめた
#     ときだけ。無い platform は無いと出す)・release の URL・上げ方の節を出す。その版の署名が合わなければ sha256 は出さず、
#     SHASUMS256.txt を落とせなければ sha256 は不明と出す
#   - 数えるのは tag が v<X.Y.Z> の release だけ (後ろの付いた tag・頭の違う tag・draft・出た時刻の無いものは数えない)。同じ版は
#     早く出た方の日で数え、版は sort -V で比べる。release の一覧は新しく作った順に 100 件だけを問い合わせる
#   - 見送りの一覧 (releases.json の隣の skipped-versions.txt。「版 理由」。BOM・CRLF・注釈・空行も読む) の版は数えず、猶予が
#     たっていても「見送った」と出して exit 0。固定した版以下の行は消してよいと出す。書き損じの行は gh を呼ばずに exit 2
#   - releases.json が無い・JSON でない・版が X.Y.Z でない・sha256 の platform が足りない・形が違う・余分な platform があるときは、
#     gh を呼ばずに exit 2 (誤りを並べた文を出す)。猶予の日数が読めなくても exit 2
#   - gh が data の無い失敗を返す・release の一覧の別名だけが落ちる・固定した版の release の別名だけが落ちる・SHASUMS256.txt を
#     落とせないときは exit 2。知らせることがあれば 1 を優先する
#   - --json は 1 行の JSON (name claude-code・title・packageId null・固定した版・pinnedFile・skippedFile・pinnedListed null・
#     readmeSection・datesFrom github・datesChecked true・newer は新しい版を古い順に、見送った版は理由つきで、出た日・日数・
#     release の URL つき) を出して exit 0。固定した版の release は問い合わせず、curl・gpg・gpgv も要らない。release の一覧が
#     読めなければ、何も出さずに exit 2 (わけは stderr)
#   - --json --offline は curl も gh も呼ばずに、固定した版だけを同じ形の 1 行で出す (newer は null、datesChecked は false)。
#     releases.json や見送りの一覧が読めなければ何も出さずに exit 2。--json の無い --offline は exit 2
#   - 1 回の確かめで gpgv が無ければ、gh を呼ばずに exit 2 (nixpkgs の gnupg を借りて流す形を出す)
#   - --pinned-only は固定した版だけを確かめる: 猶予がたった新しい版があっても、release の一覧が読めなくても exit 0 で、新しい版は
#     問い合わせず何も出さない。照合 (digest・SHASUMS256.txt の行・署名・release の有る無し) が合わなければ exit 1、確かめられなければ (鍵が
#     使えないときも) exit 2、両方なら 1。見送りの一覧の書き損じは exit 2 で、固定した版以下の行は消してよいと出す。--json と一緒なら
#     gh を呼ばずに exit 2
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
script=${1:-${here}/../scripts/check-claude-code-version.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/check-claude-code-version-test.XXXXXX")
# 鍵を作った gpg が起こした gpg-agent を止めてから消す
keys="${work}/keys"
cleanup() {
  GNUPGHOME="${keys}" gpgconf --kill all &>/dev/null </dev/null || true
  rm -rf "${work}"
}
trap cleanup EXIT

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

# 要るコマンドだけを並べた PATH (curl と gh は入れない)。no_gpg_bin は gpg と gpgv も入れない (--json が要らないことを見る)
sys_bin="${work}/sys-bin"
no_gpg_bin="${work}/sys-bin-no-gpg"
mkdir -p "${sys_bin}" "${no_gpg_bin}"
for c in env grep sed awk cat cp mkdir mktemp rm dirname jq date sort tail head tr gpg gpgv; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
  if [[ ${c} != gpg && ${c} != gpgv ]]; then
    ln -s "${p}" "${no_gpg_bin}/${c}"
  fi
done

# 使い捨ての鍵 A (Anthropic の鍵の代わり) と B (ほかの鍵)。ed25519 の署名だけの主鍵 (期限なし・パスフレーズなし)
mkdir -m 700 "${keys}"
gen_key() {
  GNUPGHOME="${keys}" gpg --batch --quiet --pinentry-mode loopback --passphrase '' \
    --quick-gen-key "$1" ed25519 sign never </dev/null 2>"${work}/gen-key.err"
}
# 鍵 $1 (uid の mail) の主鍵の指紋
key_fpr_of() {
  local colons
  colons=$(GNUPGHOME="${keys}" gpg --batch --with-colons --list-keys "$1" 2>/dev/null </dev/null) || return 1
  awk -F: '$1 == "fpr" && !done { print $10; done = 1 }' <<<"${colons}"
}
if ! gen_key 'test-a <a@example.invalid>' || ! gen_key 'test-b <b@example.invalid>'; then
  echo "鍵を作れない: $(cat "${work}/gen-key.err")" >&2
  exit 1
fi
fpr_a=$(key_fpr_of a@example.invalid)
fpr_b=$(key_fpr_of b@example.invalid)
if [[ ! ${fpr_a} =~ ^[0-9A-F]{40}$ || ! ${fpr_b} =~ ^[0-9A-F]{40}$ ]]; then
  echo "鍵の指紋を読めない: A=${fpr_a} B=${fpr_b}" >&2
  exit 1
fi
GNUPGHOME="${keys}" gpg --batch --armor --export "${fpr_a}" >"${work}/key-a.asc" 2>/dev/null </dev/null
GNUPGHOME="${keys}" gpg --batch --armor --export "${fpr_b}" >"${work}/key-b.asc" 2>/dev/null </dev/null
GNUPGHOME="${keys}" gpg --batch --armor --export "${fpr_a}" "${fpr_b}" >"${work}/key-ab.asc" 2>/dev/null </dev/null

# 2026-12-29 00:00 UTC。固定した版 2.1.354 は 8 日前 (2026-12-21) に出た
now=$(date -u -d '2026-12-29T00:00:00Z' +%s)
pinned=2.1.354
targets=(darwin-arm64 linux-arm64 linux-x64 win32-arm64 win32-x64)
dl=github.com/anthropics/claude-code/releases/download

# platform $1 の asset の名前
asset_of() {
  case $1 in
    win32-*) echo "claude-$1.zip" ;;
    *) echo "claude-$1.tar.gz" ;;
  esac
}

# platform ごとの固定した sha256 (a・b・c・d・e を 64 個)
sha_of() {
  case $1 in
    darwin-arm64) printf 'a%.0s' {1..64} ;;
    linux-arm64) printf 'b%.0s' {1..64} ;;
    linux-x64) printf 'c%.0s' {1..64} ;;
    win32-arm64) printf 'd%.0s' {1..64} ;;
    win32-x64) printf 'e%.0s' {1..64} ;;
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

# 版 $2 の SHASUMS256.txt の場所 (ケース $1 の web の下)
sums_path() {
  echo "$1/web/${dl}/v$2/SHASUMS256.txt"
}

# 版 $2 の SHASUMS256.txt に、鍵 $3 (指紋) で署名を書き直す (armor の detach の署名。Anthropic の .sig も armor)
sign_sums() {
  local f
  f=$(sums_path "$1" "$2")
  GNUPGHOME="${keys}" gpg --batch --yes --quiet --pinentry-mode loopback --passphrase '' --local-user "$3!" \
    --armor --detach-sign --output "${f}.sig" "${f}" </dev/null
}

# 版 $2 の SHASUMS256.txt を、ケース $1 の web に置き、鍵 A で署名する (5 つの platform と、ほかの asset の行)。残り: sed の式
# (署名の前に行を直す)
put_sums() {
  local d=$1 v=$2 t f e
  shift 2
  f=$(sums_path "${d}" "${v}")
  mkdir -p "$(dirname "${f}")"
  {
    printf '%s  %s\n' "$(printf 'f%.0s' {1..64})" claude-linux-x64-musl.tar.gz
    for t in "${targets[@]}"; do
      printf '%s  %s\n' "$(sha_of "${t}")" "$(asset_of "${t}")"
    done
  } >"${f}"
  for e in "$@"; do
    sed -i "${e}" "${f}"
  done
  sign_sums "${d}" "${v}" "${fpr_a}"
}

# 固定した版の release の fixture (asset の名前から digest と downloadUrl)。$1: case、残り: 足す jq の式
put_pinned() {
  local d=$1 t json e
  shift
  json=$(jq -cn --arg tag "v${pinned}" '{tagName: $tag, isDraft: false, isPrerelease: false,
    url: ("https://github.com/anthropics/claude-code/releases/tag/" + $tag), assets: {}}')
  for t in "${targets[@]}"; do
    json=$(jq -c --arg n "$(asset_of "${t}")" --arg s "sha256:$(sha_of "${t}")" '.assets[$n] = {digest: $s}' <<<"${json}")
  done
  json=$(jq -c --arg u "https://${dl}/v${pinned}/SHASUMS256.txt" '.assets["SHASUMS256.txt"] = {downloadUrl: $u}' <<<"${json}")
  json=$(jq -c --arg u "https://${dl}/v${pinned}/SHASUMS256.txt.sig" '.assets["SHASUMS256.txt.sig"] = {downloadUrl: $u}' <<<"${json}")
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
      url: ("https://github.com/anthropics/claude-code/releases/tag/" + $tag)}] + .' "${d}/gh/releases.json" >"${d}/gh/releases.json.new"
  mv "${d}/gh/releases.json.new" "${d}/gh/releases.json"
}

# 1 ケースぶんの場所を作る。$1: 名前。固定した版は 2.1.354 (8 日前に出た)。release の一覧には固定した版と、その前の版と、後ろの
# 付いた tag がある。release-key.asc (releases.json の隣) は鍵 A
new_case() {
  local d="${work}/$1"
  mkdir -p "${d}/bin" "${d}/gh" "${d}/web"
  write_releases "${d}" "${pinned}"
  cp "${work}/key-a.asc" "${d}/release-key.asc"
  put_pinned "${d}"
  put_sums "${d}" "${pinned}"
  echo '[]' >"${d}/gh/releases.json"
  add_release "${d}" v2.1.352 10
  add_release "${d}" v2.1.353-beta.1 9
  add_release "${d}" "v${pinned}" 8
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
  #   pinned     <case>/gh/pinned.json の release。変数 a<番号>・sums・sig の名前の asset を、その別名の nodes に入れる (無い asset は空)。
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
      [[ ${k} =~ ^(a[0-9]+|sums|sig)$ ]] || continue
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

# $1: case、残り: script の引数 (既定は releases.json)。環境変数は呼び出し側で付ける (RUN_SYS_BIN で並べるコマンドを替えられる)。
# stdin には字を流す (script が gh と curl に渡していないかを見る)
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
  env PATH="${d}/bin:${RUN_SYS_BIN:-${sys_bin}}" FAKE_DIR="${d}" CHECK_CLAUDE_CODE_NOW="${now}" \
    CHECK_CLAUDE_CODE_KEY_FPR="${KEY_FPR:-${fpr_a}}" "${BASH}" "${script}" "${args[@]}" \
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

echo "== check-claude-code-version.sh: ${script}"

# 1. 揃っている: 5 つの digest と SHASUMS256.txt の行が同じで、署名は鍵 A、新しい版は無い。asset は名前で引き、SHASUMS256.txt と
#    署名は downloadUrl から落とす。gh と curl に stdin を渡さない
d=$(new_case c1)
run "${d}"
if [[ $(rc "${d}") == 0 ]] && [[ $(grep -c '^同じ: 2.1.354 の claude-' "${d}/out") == 5 ]] \
  && seen "${d}" -xF "署名: 2.1.354 の SHASUMS256.txt は Anthropic の鍵 (${fpr_a}) の署名で確かめた" \
  && seen "${d}" -F '新しい版は無い: 2.1.354 が最新' && seen "${d}" -F '固定した版の asset と SHASUMS256.txt (署名) は変わっておらず' \
  && grep -qF 'a0=claude-darwin-arm64.tar.gz' "${d}/gh-calls" && grep -qF 'a3=claude-win32-arm64.zip' "${d}/gh-calls" \
  && grep -qF 'a4=claude-win32-x64.zip' "${d}/gh-calls" && grep -qF 'sums=SHASUMS256.txt' "${d}/gh-calls" \
  && grep -qF 'sig=SHASUMS256.txt.sig' "${d}/gh-calls" \
  && grep -qF 'tag=v2.1.354' "${d}/gh-calls" && grep -qF 'first=100' "${d}/gh-calls" \
  && grep -qF '| pinned releases' "${d}/gh-calls" && [[ $(grep -c '' "${d}/gh-calls") == 1 ]] \
  && grep -q "https://${dl}/v2\.1\.354/SHASUMS256\.txt\$" "${d}/curl-calls" \
  && grep -q "https://${dl}/v2\.1\.354/SHASUMS256\.txt\.sig\$" "${d}/curl-calls"; then
  ok "揃っていれば exit 0 (asset は名前で引き、SHASUMS256.txt と署名は downloadUrl から落として鍵で確かめる。gh は 1 回)"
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
put_pinned "${d}" '.assets["claude-win32-x64.zip"].digest = "sha256:0123"' 'del(.assets["claude-darwin-arm64.tar.gz"])'
GITHUB_ACTIONS=true run "${d}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '2.1.354 の claude-win32-x64.zip の digest (sha256:0123) が、固定した値' \
  && seen "${d}" -F 'claude-darwin-arm64.tar.gz が無いか、digest が無い' \
  && seen "${d}" -F '::error title=Claude Code の固定した版::' \
  && [[ $(grep -c '^同じ: ' "${d}/out") == 3 ]]; then
  ok "固定した版の asset の digest が違う・無いときは exit 1 (::error の行も)"
else
  ng "digest の違い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 3. SHASUMS256.txt の行が違う・無い (署名は合う): exit 1。SHASUMS256.txt の asset が無い: exit 1 で curl を呼ばない
d=$(new_case c3)
put_sums "${d}" "${pinned}" "s/^c\{64\}  claude-linux-x64.tar.gz/$(printf '9%.0s' {1..64})  claude-linux-x64.tar.gz/" \
  '/claude-win32-x64.zip/d'
run "${d}"
d2=$(new_case c3b)
put_pinned "${d2}" 'del(.assets["SHASUMS256.txt"])'
run "${d2}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F "SHASUMS256.txt の claude-linux-x64.tar.gz の行 ($(printf '9%.0s' {1..64})) が、固定した値" \
  && seen "${d}" -F 'SHASUMS256.txt の claude-win32-x64.zip の行 (無い) が、固定した値' \
  && ! seen "${d}" -F 'claude-darwin-arm64.tar.gz の行' && seen "${d}" -F '署名: 2.1.354 の SHASUMS256.txt は' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F 'v2.1.354 に SHASUMS256.txt が無い' && ! curl_called "${d2}"; then
  ok "SHASUMS256.txt の行が違う・無い、SHASUMS256.txt の asset が無いときは exit 1"
else
  ng "SHASUMS256.txt の違い" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 4. 固定した版の release が無い・prerelease: exit 1
d=$(new_case c4)
rm "${d}/gh/pinned.json"
run "${d}"
d2=$(new_case c4b)
put_pinned "${d2}" '.isPrerelease = true'
run "${d2}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '固定した版の release v2.1.354 が GitHub に無い' && ! curl_called "${d}" \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F 'v2.1.354 が prerelease になっている'; then
  ok "固定した版の release が無い・prerelease なら exit 1"
else
  ng "固定した版の release" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 5. 署名: 署名の後で SHASUMS256.txt を書き換えた (BADSIG)・鍵 B が署名した (NO_PUBKEY)・SHASUMS256.txt.sig の asset が無い: exit 1。
#    SHASUMS256.txt.sig を落とせない: exit 2
d=$(new_case c5)
sed -i '1s/^f/0/' "$(sums_path "${d}" "${pinned}")"
GITHUB_ACTIONS=true run "${d}"
d2=$(new_case c5b)
sign_sums "${d2}" "${pinned}" "${fpr_b}"
run "${d2}"
d3=$(new_case c5c)
put_pinned "${d3}" 'del(.assets["SHASUMS256.txt.sig"])'
run "${d3}"
d4=$(new_case c5d)
rm "$(sums_path "${d4}" "${pinned}").sig"
run "${d4}"
if [[ $(rc "${d}") == 1 ]] \
  && seen "${d}" -F "!! 2.1.354 の SHASUMS256.txt を Anthropic の鍵 (${fpr_a}) の署名で確かめられない: 署名が合わない (BADSIG)。公開の後で" \
  && seen "${d}" -F '::error title=Claude Code の固定した版::2.1.354 の SHASUMS256.txt を' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F "の署名で確かめられない: Anthropic の鍵の署名でない (NO_PUBKEY ${fpr_b:24:16})" \
  && [[ $(rc "${d3}") == 1 ]] && seen "${d3}" -F '固定した版の release v2.1.354 に SHASUMS256.txt.sig が無い (SHASUMS256.txt の署名を確かめられない。' \
  && [[ $(grep -c '^同じ: ' "${d3}/out") == 5 ]] \
  && [[ $(rc "${d4}") == 2 ]] && seen "${d4}" -F "!! 確かめられなかった: 2.1.354 の SHASUMS256.txt.sig を落とせない: https://${dl}/v2.1.354/SHASUMS256.txt.sig" \
  && ! seen "${d4}" -F '署名: '; then
  ok "署名が合わない (BADSIG)・ほかの鍵の署名・.sig の asset が無いときは exit 1、.sig を落とせなければ exit 2"
else
  ng "署名" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}") / $(outerr "${d4}")"
fi

# 6. 鍵: release-key.asc の指紋が渡した指紋でない・無い・鍵が 2 つ: exit 2 で、署名は確かめずに digest と行は照らす
d=$(new_case c6)
cp "${work}/key-b.asc" "${d}/release-key.asc"
GITHUB_ACTIONS=true run "${d}"
d2=$(new_case c6b)
rm "${d2}/release-key.asc"
run "${d2}"
d3=$(new_case c6c)
cp "${work}/key-ab.asc" "${d3}/release-key.asc"
run "${d3}"
d4=$(new_case c6d)
echo 'not a key' >"${d4}/release-key.asc"
run "${d4}"
if [[ $(rc "${d}") == 2 ]] \
  && seen "${d}" -F "!! 確かめられなかった: 署名の鍵 ${d}/release-key.asc の主鍵の指紋が ${fpr_a} だけでない (${fpr_b})。SHASUMS256.txt の署名を確かめられない" \
  && seen "${d}" -F '::error title=Claude Code の固定した版::確かめられなかった: 署名の鍵' \
  && [[ $(grep -c '^同じ: ' "${d}/out") == 5 ]] && ! seen "${d}" -F '署名: ' \
  && [[ $(rc "${d2}") == 2 ]] && seen "${d2}" -F "署名の鍵 ${d2}/release-key.asc が無い" \
  && [[ $(rc "${d3}") == 2 ]] && seen "${d3}" -F "の主鍵の指紋が ${fpr_a} だけでない (${fpr_a} ${fpr_b})" \
  && [[ $(rc "${d4}") == 2 ]] && seen "${d4}" -F "署名の鍵 ${d4}/release-key.asc を読めない (OpenPGP の公開鍵でない)"; then
  ok "鍵の指紋が違う・無い・2 つ・鍵でないときは exit 2 (digest と行は照らす)"
else
  ng "鍵" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}") / $(outerr "${d4}")"
fi

# 7. 新しい版が猶予の中 (6 日): ※ の行で知らせて exit 0 (GitHub Actions の中なら ::notice の行にも)
d=$(new_case c7)
add_release "${d}" v2.1.355 6
GITHUB_ACTIONS=true run "${d}"
if [[ $(rc "${d}") == 0 ]] && seen "${d}" -F '※ 新しい版 2.1.355 (公開 2026-12-23, 6 日前。あと 1 日) は猶予の中 (固定した版 2.1.354)' \
  && seen "${d}" -F '::notice title=Claude Code の固定した版::' && ! seen "${d}" -F '::error'; then
  ok "新しい版が猶予の中なら ※ の行と ::notice で知らせて exit 0"
else
  ng "猶予の中" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 8. 猶予がたった新しい版: exit 1 で、いちばん新しい版の 5 つの sha256 (署名を確かめた。無い platform は無い)・release の URL・上げ方を
#    出す。猶予の中の版は ※ に残す。SHASUMS256.txt を落とせなければ不明、その版の署名が合わなければ sha256 は出さない
d=$(new_case c8)
add_release "${d}" v2.1.356 12
add_release "${d}" v2.1.357 9
add_release "${d}" v2.1.360 2
put_sums "${d}" 2.1.357 '/claude-darwin-arm64.tar.gz/d'
GITHUB_ACTIONS=true run "${d}"
d2=$(new_case c8b)
add_release "${d2}" v2.1.356 12
run "${d2}"
d3=$(new_case c8c)
add_release "${d3}" v2.1.356 12
put_sums "${d3}" 2.1.356
sign_sums "${d3}" 2.1.356 "${fpr_b}"
run "${d3}"
if [[ $(rc "${d}") == 1 ]] \
  && seen "${d}" -F "!! 新しい版 2.1.357 が公開から 9 日たった (公開 2026-12-20・猶予 7 日)。sha256 darwin-arm64 無い (この版には上げられない)・linux-arm64 $(sha_of linux-arm64)・" \
  && seen "${d}" -F "win32-x64 $(sha_of win32-x64) (SHASUMS256.txt の署名を Anthropic の鍵で確かめた)。release: https://github.com/anthropics/claude-code/releases/tag/v2.1.357。上げ方は win/README.md の「Claude Code の新しい版が出たとき」" \
  && seen "${d}" -F '※ 新しい版 2.1.360 (公開 2026-12-27, 2 日前。あと 5 日) は猶予の中' \
  && seen "${d}" -F '::error title=Claude Code の固定した版::新しい版 2.1.357' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F '新しい版 2.1.356 が公開から 12 日たった' \
  && seen "${d2}" -F 'sha256 不明 (SHASUMS256.txt か SHASUMS256.txt.sig を落とせない)' \
  && [[ $(rc "${d3}") == 1 ]] \
  && seen "${d3}" -F "sha256 は出さない (SHASUMS256.txt を Anthropic の鍵の署名で確かめられない: Anthropic の鍵の署名でない (NO_PUBKEY ${fpr_b:24:16}))" \
  && ! seen "${d3}" -F "$(sha_of linux-x64)"; then
  ok "猶予がたった新しい版は exit 1 で、署名を確かめた sha256 (無い platform は無い)・URL・上げ方を出す (落とせなければ不明、署名が合わなければ出さない)"
else
  ng "猶予がたった" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}")"
fi

# 9. 鍵が使えないときは、猶予がたった新しい版の sha256 を出さない
d=$(new_case c9)
add_release "${d}" v2.1.356 12
put_sums "${d}" 2.1.356
cp "${work}/key-b.asc" "${d}/release-key.asc"
run "${d}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '新しい版 2.1.356 が公開から 12 日たった' \
  && seen "${d}" -F "sha256 は出さない (SHASUMS256.txt の署名を確かめられない: 署名の鍵 ${d}/release-key.asc の主鍵の指紋が" \
  && ! seen "${d}" -F "$(sha_of linux-x64)"; then
  ok "鍵が使えなければ、猶予がたった新しい版の sha256 は出さない (exit 1 を優先)"
else
  ng "鍵が使えないときの新しい版" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 10. 数えない release: 後ろの付いた tag・頭の違う tag・draft・出た時刻の無いもの。同じ版は早く出た方の日。版は sort -V で比べる
d=$(new_case c10)
add_release "${d}" v2.1.356-beta.1 20
add_release "${d}" rust-v2.1.380 20
add_release "${d}" 2.1.381 20
add_release "${d}" v2.1.382 '' 1
add_release "${d}" v2.1.383 ''
add_release "${d}" v2.1.354.1 20
add_release "${d}" v2.1.1000 3
add_release "${d}" v2.1.1000 30
run "${d}"
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '新しい版 2.1.1000 が公開から 30 日たった' \
  && ! seen "${d}" -F '2.1.356' && ! seen "${d}" -F '2.1.380' && ! seen "${d}" -F '2.1.381' && ! seen "${d}" -F '2.1.382' \
  && ! seen "${d}" -F '2.1.383' && ! seen "${d}" -F '2.1.354.1'; then
  ok "後ろの付いた tag・頭の違う tag・draft・出た時刻の無い release は数えず、同じ版は早く出た方の日で、版は sort -V で比べる"
else
  ng "数えない release" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 11. 見送りの一覧: 見送った版は猶予がたっていても数えずに「見送った」と出す。BOM・CRLF・注釈・空行も読み、同じ版は初めの行。
#     固定した版以下の行は消してよいと出す
d=$(new_case c11)
add_release "${d}" v2.1.356 20
printf '\xef\xbb\xbf# 注釈\r\n\r\n2.1.356 試したら PowerShell tool が起動しなかった\r\n2.1.356 二つ目\r\n2.1.340 前に見送った\r\n' >"${d}/skipped-versions.txt"
run "${d}"
if [[ $(rc "${d}") == 0 ]] && seen "${d}" -xF '  2.1.356 は見送った (試したら PowerShell tool が起動しなかった)' \
  && seen "${d}" -F '※ 見送りの一覧 (' && seen "${d}" -F 'の 2.1.340 は固定した版 (2.1.354) 以下なので、消してよい' \
  && ! seen "${d}" -F '新しい版 2.1.356 が公開から'; then
  ok "見送った版は数えずに「見送った」と出し (BOM・CRLF・注釈・初めの行)、固定した版以下の行は消してよいと出す"
else
  ng "見送りの一覧" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 12. 見送りの一覧の書き損じ: gh を呼ばずに exit 2 (書き方を添える)
d=$(new_case c12)
printf '2.1 速すぎた\n' >"${d}/skipped-versions.txt"
run "${d}"
d2=$(new_case c12b)
printf '2.1.356\n' >"${d2}/skipped-versions.txt"
run "${d2}" --json "${d2}/releases.json"
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F '!! 見送りの一覧の 1 行目が読めません (' \
  && seen "${d}" -F '   1 行に「版 理由」を空白で区切って書く。版は Claude Code の版の形 (例: 2.1.360 試したら設定が読めなかった)。' \
  && [[ $(rc "${d2}") == 2 ]] && ! gh_called "${d2}" && [[ ! -s ${d2}/out ]]; then
  ok "見送りの一覧の書き損じは gh を呼ばずに exit 2 (--json でも何も出さない)"
else
  ng "見送りの一覧の書き損じ" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 13. releases.json の誤り: 無い・JSON でない・版の形でない・platform が足りない・sha256 の形でない・余分な platform。gh を呼ばずに exit 2
d=$(new_case c13)
rm "${d}/releases.json"
run "${d}"
d2=$(new_case c13b)
echo 'not json' >"${d2}/releases.json"
run "${d2}"
d3=$(new_case c13c)
write_releases "${d3}" 2.1 'del(.sha256["darwin-arm64"])' '.sha256["win32-x64"] = "ABC"' '.sha256["linux-x64-musl"] = "x"'
run "${d3}"
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F "!! releases.json が読めません (無い・JSON でない): ${d}/releases.json" \
  && [[ $(rc "${d2}") == 2 ]] && ! gh_called "${d2}" && seen "${d2}" -F 'releases.json が読めません' \
  && [[ $(rc "${d3}") == 2 ]] && ! gh_called "${d3}" \
  && seen "${d3}" -F "!! releases.json から固定した版と sha256 を読めません (version=2.1 sha256.darwin-arm64= sha256.win32-x64=ABC sha256.linux-x64-musl=(知らない target)): ${d3}/releases.json"; then
  ok "releases.json が無い・JSON でない・版や sha256 の形でない・platform が足りない・余分な platform は gh を呼ばずに exit 2"
else
  ng "releases.json の誤り" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d3}")"
fi

# 14. 確かめられない: data の無い失敗・release の一覧だけが落ちる・固定した版の release だけが落ちる・SHASUMS256.txt を落とせない。
#     知らせることがあれば 1 を優先する
d=$(new_case c14)
FAKE_GH_FAIL=1 run "${d}"
d2=$(new_case c14b)
rm "${d2}/gh/releases.json"
run "${d2}"
d3=$(new_case c14c)
add_release "${d3}" v2.1.356 20
FAKE_GH_FAIL_PINNED=1 run "${d3}"
d4=$(new_case c14d)
rm "$(sums_path "${d4}" "${pinned}")"
run "${d4}"
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -xF '!! GitHub を読めませんでした (gh api graphql):' && seen "${d}" -xF '   gh: HTTP 502' \
  && [[ $(rc "${d2}") == 2 ]] && [[ $(grep -c '^同じ: ' "${d2}/out") == 5 ]] \
  && seen "${d2}" -F "!! 確かめられなかった: GitHub の anthropics/claude-code の release の一覧を読めない (gh api graphql: Could not resolve to a Repository with the name 'anthropics/claude-code'.)" \
  && [[ $(rc "${d3}") == 1 ]] && seen "${d3}" -F 'release v2.1.354 を読めない (gh api graphql: Something went wrong while executing your query.)' \
  && seen "${d3}" -F '新しい版 2.1.356 が公開から 20 日たった' \
  && [[ $(rc "${d4}") == 2 ]] && seen "${d4}" -F '2.1.354 の SHASUMS256.txt を落とせない'; then
  ok "data の無い失敗・release の一覧や固定した版の release の失敗・SHASUMS256.txt を落とせないときは exit 2 (知らせることがあれば 1)"
else
  ng "確かめられない" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}")"
fi

# 15. 猶予の日数が読めない: exit 2。1 回の確かめで gpgv が無い: gh を呼ばずに exit 2
d=$(new_case c15)
CHECK_CLAUDE_CODE_GRACE_DAYS=07 run "${d}"
d2=$(new_case c15b)
RUN_SYS_BIN=${no_gpg_bin} run "${d2}"
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F '猶予の日数が読めません (CHECK_CLAUDE_CODE_GRACE_DAYS=07)' \
  && [[ $(rc "${d2}") == 2 ]] && ! gh_called "${d2}" && seen "${d2}" -F 'gpg が見つかりません' \
  && seen "${d2}" -F 'nix shell --inputs-from ./nix nixpkgs#gnupg --command nix/scripts/check-claude-code-version.sh'; then
  ok "猶予の日数が読めない・1 回の確かめで gpg が無いときは exit 2"
else
  ng "猶予の日数と gpg" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 16. --json: 新しい版を古い順に (見送った版は理由つき)、出た日・日数・release の URL つきで 1 行に出す。固定した版の release は
#     問い合わせず、curl も呼ばない。gpg・gpgv が無くても動く
d=$(new_case c16)
add_release "${d}" v2.1.356 12
add_release "${d}" v2.1.355 9
add_release "${d}" v2.1.358-beta.2 3
add_release "${d}" v2.1.357 2
printf '2.1.356 試したら PowerShell tool が起動しなかった\n' >"${d}/skipped-versions.txt"
RUN_SYS_BIN=${no_gpg_bin} run "${d}" --json --dates "${d}/releases.json"
if [[ $(rc "${d}") == 0 ]] && [[ $(grep -c '' "${d}/out") == 1 ]] && jq -e --arg rf "${d}/releases.json" --arg sf "${d}/skipped-versions.txt" '
    .name == "claude-code" and .title == "Claude Code" and .packageId == null and .pinned == "2.1.354"
    and .pinnedFile == $rf and .skippedFile == $sf and .pinnedListed == null
    and .readmeSection == "Claude Code の新しい版が出たとき" and .datesFrom == "github" and .datesChecked == true
    and .datesProblem == null
    and .newer == [
      {version: "2.1.355", skipped: null, published: "2026-12-20", age: 9, url: "https://github.com/anthropics/claude-code/releases/tag/v2.1.355"},
      {version: "2.1.356", skipped: "試したら PowerShell tool が起動しなかった", published: "2026-12-17", age: 12,
        url: "https://github.com/anthropics/claude-code/releases/tag/v2.1.356"},
      {version: "2.1.357", skipped: null, published: "2026-12-27", age: 2, url: "https://github.com/anthropics/claude-code/releases/tag/v2.1.357"}]' \
  "${d}/out" >/dev/null \
  && grep -qF '| releases' "${d}/gh-calls" && ! grep -qF 'pinned' "${d}/gh-calls" && ! curl_called "${d}"; then
  ok "--json は新しい版を古い順に (見送った版は理由つき) 1 行で出し、固定した版の release は問い合わせず curl も gpg も要らない"
else
  ng "--json" "rc=$(rc "${d}") gh=$(cat "${d}/gh-calls" 2>/dev/null) $(outerr "${d}")"
fi

# 17. --json で release の一覧が読めない: 何も出さずに exit 2 (わけは stderr に、別名の誤りの文)
d=$(new_case c17)
rm "${d}/gh/releases.json"
run "${d}" --json
if [[ $(rc "${d}") == 2 ]] && [[ ! -s ${d}/out ]] \
  && seen "${d}" -xF '!! GitHub の anthropics/claude-code の release の一覧を読めませんでした (gh api graphql):' \
  && seen "${d}" -xF "   Could not resolve to a Repository with the name 'anthropics/claude-code'."; then
  ok "--json で release の一覧が読めなければ、何も出さずに exit 2"
else
  ng "--json の失敗" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 18. --json --offline: curl も gh も呼ばずに固定した版だけを出す。releases.json が読めなければ何も出さずに exit 2。--json の無い
#     --offline は exit 2
d=$(new_case c18)
RUN_SYS_BIN=${no_gpg_bin} run "${d}" --json --offline
d2=$(new_case c18b)
echo '{}' >"${d2}/releases.json"
run "${d2}" --json --offline
d3=$(new_case c18c)
run "${d3}" --offline
if [[ $(rc "${d}") == 0 ]] && ! gh_called "${d}" && ! curl_called "${d}" && jq -e '.name == "claude-code" and .pinned == "2.1.354"
    and .newer == null and .datesChecked == false and .pinnedListed == null and .packageId == null' "${d}/out" >/dev/null \
  && [[ $(rc "${d2}") == 2 ]] && [[ ! -s ${d2}/out ]] && [[ $(rc "${d3}") == 2 ]] && ! gh_called "${d3}"; then
  ok "--json --offline は gh も curl も呼ばずに固定した版だけを出す (読めなければ exit 2)。--json の無い --offline は exit 2"
else
  ng "--json --offline" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}") / $(outerr "${d2}")"
fi

# 19. 引数: 知らない引数・引数が多すぎるときは exit 2、-h は使い方を出して exit 0
d=$(new_case c19)
run "${d}" --bogus
d2=$(new_case c19b)
run "${d2}" a b c
d3=$(new_case c19c)
run "${d3}" -h
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -F '不明な引数です: --bogus' && [[ $(rc "${d2}") == 2 ]] \
  && [[ $(rc "${d3}") == 0 ]] && seen "${d3}" -F '使い方:' && ! gh_called "${d}" && ! gh_called "${d3}"; then
  ok "知らない引数・多すぎる引数は exit 2、-h は使い方を出して exit 0"
else
  ng "引数" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}")"
fi

# 20. --pinned-only: 猶予がたった新しい版・猶予の中の版があっても exit 0 で、新しい版のことは何も出さない。GitHub には固定した版の
#     release だけを問い合わせる (欄は pinned だけで、一覧の件数の変数 first も無い) ので、release の一覧が読めなくても確かめられる。
#     ファイルの引数の後ろに置いても効く
d=$(new_case c20)
add_release "${d}" v2.1.356 20
add_release "${d}" v2.1.360 2
GITHUB_ACTIONS=true run "${d}" --pinned-only
d2=$(new_case c20b)
rm "${d2}/gh/releases.json"
run "${d2}" "${d2}/releases.json" --pinned-only
if [[ $(rc "${d}") == 0 ]] && [[ $(grep -c '^同じ: 2.1.354 の claude-' "${d}/out") == 5 ]] \
  && seen "${d}" -xF "署名: 2.1.354 の SHASUMS256.txt は Anthropic の鍵 (${fpr_a}) の署名で確かめた" \
  && seen "${d}" -xF '固定した版の asset と SHASUMS256.txt (署名) は変わっていない (--pinned-only: 新しい版は見ていない)。' \
  && ! seen "${d}" -F '2.1.356' && ! seen "${d}" -F '2.1.360' && ! seen "${d}" '^::' \
  && [[ $(grep -c '' "${d}/gh-calls") == 1 ]] && grep -q ' | pinned$' "${d}/gh-calls" && ! grep -qF 'first=' "${d}/gh-calls" \
  && [[ $(rc "${d2}") == 0 ]] && [[ $(grep -c '^同じ: ' "${d2}/out") == 5 ]]; then
  ok "--pinned-only は、猶予がたった新しい版があっても release の一覧が読めなくても exit 0 (固定した版の release だけを問い合わせる)"
else
  ng "--pinned-only" "rc=$(rc "${d}")/$(rc "${d2}") gh=$(cat "${d}/gh-calls" 2>/dev/null) $(outerr "${d}") / $(outerr "${d2}")"
fi

# 21. --pinned-only でも照合は減らない: digest の違い・SHASUMS256.txt の行が無い・署名が合わない・release が無いは exit 1 (::error の行も)
d=$(new_case c21)
put_pinned "${d}" '.assets["claude-win32-x64.zip"].digest = "sha256:0123"'
GITHUB_ACTIONS=true run "${d}" --pinned-only
d2=$(new_case c21b)
put_sums "${d2}" "${pinned}" '/claude-win32-x64.zip/d'
run "${d2}" --pinned-only
d3=$(new_case c21c)
sign_sums "${d3}" "${pinned}" "${fpr_b}"
run "${d3}" --pinned-only
d4=$(new_case c21d)
rm "${d4}/gh/pinned.json"
run "${d4}" --pinned-only
if [[ $(rc "${d}") == 1 ]] && seen "${d}" -F '::error title=Claude Code の固定した版::2.1.354 の claude-win32-x64.zip の digest (sha256:0123) が、固定した値' \
  && [[ $(rc "${d2}") == 1 ]] && seen "${d2}" -F 'SHASUMS256.txt の claude-win32-x64.zip の行 (無い) が、固定した値' \
  && [[ $(rc "${d3}") == 1 ]] && seen "${d3}" -F "の署名で確かめられない: Anthropic の鍵の署名でない (NO_PUBKEY ${fpr_b:24:16})" \
  && [[ $(rc "${d4}") == 1 ]] && seen "${d4}" -F '固定した版の release v2.1.354 が GitHub に無い'; then
  ok "--pinned-only でも、digest の違い・SHASUMS256.txt の行が無い・署名が合わない・release が無いは exit 1"
else
  ng "--pinned-only の照合" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}") / $(outerr "${d4}")"
fi

# 22. --pinned-only で確かめられない: data の無い失敗・固定した版の release の失敗 (release だけが null で誤りの付いた応答も)・SHASUMS256.txt を
#     落とせない・鍵が違うときは exit 2。合わないのと両方なら exit 1 で、どちらも出す
d=$(new_case c22)
FAKE_GH_FAIL=1 run "${d}" --pinned-only
d2=$(new_case c22b)
FAKE_GH_FAIL_PINNED=1 run "${d2}" --pinned-only
d3=$(new_case c22c)
rm "$(sums_path "${d3}" "${pinned}")"
run "${d3}" --pinned-only
d4=$(new_case c22d)
cp "${work}/key-b.asc" "${d4}/release-key.asc"
run "${d4}" --pinned-only
d5=$(new_case c22e)
put_pinned "${d5}" '.assets["claude-win32-x64.zip"].digest = "sha256:0123"'
rm "$(sums_path "${d5}" "${pinned}")"
run "${d5}" --pinned-only
d6=$(new_case c22f)
FAKE_GH_FAIL_RELEASE=1 run "${d6}" --pinned-only
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -xF '!! GitHub を読めませんでした (gh api graphql):' \
  && [[ $(rc "${d2}") == 2 ]] && seen "${d2}" -F 'release v2.1.354 を読めない' \
  && [[ $(rc "${d3}") == 2 ]] && seen "${d3}" -F '2.1.354 の SHASUMS256.txt を落とせない' \
  && ! seen "${d3}" -F '固定した版の asset と SHASUMS256.txt (署名) は変わっていない' \
  && [[ $(rc "${d4}") == 2 ]] && seen "${d4}" -F "の主鍵の指紋が ${fpr_a} だけでない (${fpr_b})" && [[ $(grep -c '^同じ: ' "${d4}/out") == 5 ]] \
  && [[ $(rc "${d5}") == 1 ]] && seen "${d5}" -F 'の digest (sha256:0123) が' && seen "${d5}" -F 'SHASUMS256.txt を落とせない' \
  && [[ $(rc "${d6}") == 2 ]] && seen "${d6}" -F 'release v2.1.354 を読めない (gh api graphql: Something went wrong while executing your query.)' \
  && ! seen "${d6}" -F 'GitHub に無い'; then
  ok "--pinned-only で確かめられなければ (鍵が違うときも) exit 2 (release だけが null で誤りの付いた応答も。合わないのと両方なら 1 で、どちらも出す)"
else
  ng "--pinned-only で確かめられない" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}")/$(rc "${d5}")/$(rc "${d6}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}") / $(outerr "${d4}") / $(outerr "${d5}") / $(outerr "${d6}")"
fi

# 23. --pinned-only と見送りの一覧・--json: 書き損じは gh を呼ばずに exit 2。固定した版以下の行は消してよいと出すだけ。--json と一緒なら
#     gh を呼ばずに exit 2
d=$(new_case c23)
printf '2.1.356\n' >"${d}/skipped-versions.txt"
run "${d}" --pinned-only
d2=$(new_case c23b)
printf '2.1.340 前に見送った\n2.1.356 試したら PowerShell tool が起動しなかった\n' >"${d2}/skipped-versions.txt"
run "${d2}" --pinned-only
d3=$(new_case c23c)
run "${d3}" --pinned-only --json
if [[ $(rc "${d}") == 2 ]] && ! gh_called "${d}" && seen "${d}" -F '!! 見送りの一覧の 1 行目が読めません (' \
  && [[ $(rc "${d2}") == 0 ]] && seen "${d2}" -F 'の 2.1.340 は固定した版 (2.1.354) 以下なので、消してよい' && ! seen "${d2}" -F '2.1.356' \
  && [[ $(rc "${d3}") == 2 ]] && ! gh_called "${d3}" && [[ ! -s ${d3}/out ]] && seen "${d3}" -F -- '--pinned-only は --json と一緒に使えません'; then
  ok "--pinned-only: 見送りの一覧の書き損じは exit 2、固定した版以下の行は消してよいと出す。--json と一緒なら exit 2"
else
  ng "--pinned-only と見送りの一覧・--json" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}") / $(outerr "${d2}") / $(outerr "${d3}")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
