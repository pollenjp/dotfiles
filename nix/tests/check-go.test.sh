#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/check-go.sh の振る舞いを、使い捨ての git の repo と、偽の mise・go・gofmt・golangci-lint・govulncheck で確かめる。
#
#   bash nix/tests/check-go.test.sh [<script のパス>]
#
# flake の checks (check-go-test) が Nix のサンドボックスで流す。使うのは bash・coreutils・grep・git だけ。
#
# ## 確かめること
#
#   - 今のディレクトリによらず、script のある repo の .github の mise の環境に 1 回だけ入り直す。mise が無ければ、わけを出して exit 1
#   - git が追う go.mod と、まだ追っていない新しい go.mod の module を全部見る。.gitignore で外したものは見ない
#   - module ごとに、そのディレクトリで gofmt・go vet・golangci-lint・govulncheck・go test・Windows 向けの go build を流す。どれも
#     CGO_ENABLED=0 で、build だけに GOOS=windows が付く
#   - どれか 1 つが落ちても (gofmt は、整形していないファイルを出しただけでも) 残りを全部流し、落ちたものを module の名前と並べて exit 1
#   - go.mod が 1 つも無ければ exit 1 (取り違えて、何も見ずに通さない)
#   - script に実行ビットがある (CI の go が直に呼ぶ)

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/check-go.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/check-go-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT
export HOME="${work}/home" GIT_CONFIG_NOSYSTEM=1
mkdir -p "${HOME}"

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

# 偽のコマンド。呼ばれたことを ${LOG} に書き、名前と引数が ${FAIL} で始まれば落ちる。mise は -- の後ろを、-C のディレクトリで流す
bin="${work}/bin"
mkdir -p "${bin}"
fake() {
  printf '#!%s\n%s\n' "${BASH}" "$2" >"${bin}/$1"
  chmod +x "${bin}/$1"
}
# shellcheck disable=SC2016 # 偽のコマンドの中で開く
fake mise 'echo "mise $1 $2 ${3#"${REPO}/"} $4" >>"${LOG}"
cd "$3" && shift 4 && exec "$@"'
# shellcheck disable=SC2016 # 偽のコマンドの中で開く
for c in go gofmt golangci-lint govulncheck; do
  fake "${c}" 'call="${0##*/} $*"
echo "${PWD#"${REPO}/"}: ${call}${GOOS:+ GOOS=${GOOS}}${GOARCH:+ GOARCH=${GOARCH}} CGO_ENABLED=${CGO_ENABLED:-}" >>"${LOG}"
if [[ ${call} == "gofmt -l ." && -n ${UNFORMATTED:-} ]]; then echo "${UNFORMATTED}"; fi
if [[ -n ${FAIL:-} && ${call} == "${FAIL}"* ]]; then exit 3; fi'
done

# $1: ケースの名前。script と .github を持つ git の repo を作り、場所を出す
new_repo() {
  local r="${work}/$1/repo"
  mkdir -p "${r}/nix/scripts" "${r}/.github"
  cp "${script}" "${r}/nix/scripts/check-go.sh"
  git -C "${r}" init -q
  echo "${r}"
}
# $1: repo、残り: go.mod を置く module のディレクトリ
modules() {
  local r=$1 m
  shift
  for m in "$@"; do
    mkdir -p "${r}/${m}"
    echo "module x" >"${r}/${m}/go.mod"
  done
}
# $1: repo、残り: 環境変数の代入。repo の外から流し、<ケース>/out・err・log・rc に残す
run() {
  local r=$1 d
  d=$(dirname "${r}")
  shift
  : >"${d}/log"
  (cd "${work}" && env "PATH=${bin}:${PATH}" "REPO=$(cd "${r}" && pwd -P)" "LOG=${d}/log" "$@" "${BASH}" "${r}/nix/scripts/check-go.sh") \
    >"${d}/out" 2>"${d}/err"
  echo $? >"${d}/rc"
}
show() { echo "rc=$(cat "${work}/$1/rc")"$'\n'"$(cat "${work}/$1/out" "${work}/$1/err" "${work}/$1/log")"; }

# $1: module。その module で流れるはずの行
calls_of() {
  local c
  for c in "gofmt -l ." "go vet ./..." "golangci-lint run" "govulncheck ./..." "go test ./..."; do
    echo "$1: ${c} CGO_ENABLED=0"
  done
  echo "$1: go build -o /dev/null ./... GOOS=windows GOARCH=amd64 CGO_ENABLED=0"
}

echo "== check-go.sh: ${script}"

# 1. 追う module と新しい module を全部見て、外したものは見ない
r=$(new_repo t1)
modules "${r}" a "b/with space" new ignored
echo ignored >"${r}/.gitignore"
git -C "${r}" add a b .gitignore
run "${r}"
want=$(
  echo "mise exec -C .github --"
  calls_of new # git は、追っていないものを先に出す
  calls_of a
  calls_of "b/with space"
)
if [[ $(cat "${work}/t1/rc") == 0 && $(cat "${work}/t1/log") == "${want}" ]] && grep -q 'OK: Go の module 3 個' "${work}/t1/out"; then
  ok "追う go.mod と新しい go.mod の module を全部、mise の環境で 1 回ずつ確かめる"
else
  ng "全部の module" "$(show t1)"$'\n'"want"$'\n'"${want}"
fi

# 2. 1 つ落ちても残りを流し、落ちたものを並べて exit 1
r=$(new_repo t2)
modules "${r}" a b
for f in "gofmt|gofmt" "go vet|go vet" "golangci-lint|golangci-lint" "govulncheck|govulncheck" "go test|go test" "go build|go build (Windows)"; do
  run "${r}" "FAIL=${f%%|*}"
  want=$(
    echo "mise exec -C .github --"
    calls_of a
    calls_of b
  )
  want_err="!! 落ちたもの:"$'\n'"   a: ${f#*|}"$'\n'"   b: ${f#*|}"
  if [[ $(cat "${work}/t2/rc") == 1 && $(cat "${work}/t2/log") == "${want}" && $(cat "${work}/t2/err") == "${want_err}" ]]; then
    ok "落ちても残りを流し、落ちたものを並べて exit 1: ${f%%|*}"
  else
    ng "落ちたとき: ${f%%|*}" "$(show t2)"
  fi
done

# 3. gofmt は終了コード 0 でも、整形していないファイルを出したら落とす
run "${r}" "UNFORMATTED=main.go"
if [[ $(cat "${work}/t2/rc") == 1 ]] && grep -qx 'main.go' "${work}/t2/err" && grep -qx '   a: gofmt' "${work}/t2/err"; then
  ok "整形していないファイルを出して exit 1"
else
  ng "整形していないファイル" "$(show t2)"
fi

# 4. go.mod が 1 つも無い
r=$(new_repo t4)
run "${r}"
if [[ $(cat "${work}/t4/rc") == 1 ]] && grep -q 'go.mod が 1 つも見つかりません' "${work}/t4/err"; then
  ok "go.mod が 1 つも無ければ exit 1"
else
  ng "go.mod が無い" "$(show t4)"
fi

# 5. mise が無い (要るコマンドだけを並べた PATH で流す)
r=$(new_repo t5)
modules "${r}" a
mkdir -p "${work}/t5/bin"
for c in git dirname; do
  ln -s "$(command -v "${c}")" "${work}/t5/bin/${c}"
done
run "${r}" "PATH=${work}/t5/bin"
if [[ $(cat "${work}/t5/rc") == 1 && ! -s ${work}/t5/log ]] && grep -q 'mise がありません' "${work}/t5/err"; then
  ok "mise が無ければ、わけを出して exit 1"
else
  ng "mise が無い" "$(show t5)"
fi

# 6. 実行ビット
if [[ -x ${script} ]]; then
  ok "script に実行ビットがある"
else
  ng "script に実行ビットが無い (CI の go が直に呼べない)" "${script}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
