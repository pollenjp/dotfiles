#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-agy-keybindings.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-agy-keybindings.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - 新規作成で prompt.submit_alternate = ["ctrl+enter", "alt+m"] だけが書かれる
#   - 2 回目の実行は冪等でバックアップが増えない
#   - 既存ファイルの他キーと順序を維持したまま prompt.submit_alternate だけを追加・更新し、変更時に退避ファイルを作る
#   - 既存の prompt.submit_alternate が異なる値や異なる配列順のときは更新し、退避ファイルを作る
#   - keybindings.json が壊れた JSON や JSON オブジェクト以外のときは上書きせず非 0 で終了する

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-agy-keybindings.sh}

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-agy-keybindings-test.XXXXXX")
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

# 1. 新規作成 + 冪等性
h1="${work}/h1"
mkdir -p "${h1}"
HOME="${h1}" bash "${script}" >/dev/null
rc=$?
k1="${h1}/.gemini/antigravity-cli/keybindings.json"
if [[ ${rc} == 0 ]] \
  && [[ $(jq -r 'keys_unsorted | join(",")' "${k1}") == "prompt.submit_alternate" ]] \
  && [[ $(jq -c '.["prompt.submit_alternate"]' "${k1}") == '["ctrl+enter","alt+m"]' ]]; then
  ok "新規作成で prompt.submit_alternate だけが書かれる"
else
  ng "新規作成" "rc=${rc} body=$(cat "${k1}" 2>/dev/null)"
fi

HOME="${h1}" bash "${script}" >/dev/null
rc2=$?
baks1=$(find "${h1}/.gemini/antigravity-cli" -maxdepth 1 -name 'keybindings.json.bak.*' | wc -l)
if [[ ${rc2} == 0 && ${baks1} -eq 0 ]]; then
  ok "2 回目は冪等で退避ファイルを作らない"
else
  ng "冪等性" "rc2=${rc2} baks1=${baks1}"
fi

# 2. 既存キーと順序維持 + バックアップ作成
h2="${work}/h2"
mkdir -p "${h2}/.gemini/antigravity-cli"
cat >"${h2}/.gemini/antigravity-cli/keybindings.json" <<'EOF'
{
  "z.action": "ctrl+z",
  "a.action": ["ctrl+a", "alt+a"]
}
EOF
HOME="${h2}" bash "${script}" >/dev/null
rc=$?
k2="${h2}/.gemini/antigravity-cli/keybindings.json"
keys2=$(jq -r 'keys_unsorted | join(",")' "${k2}")
baks2=$(find "${h2}/.gemini/antigravity-cli" -maxdepth 1 -name 'keybindings.json.bak.*' | wc -l)
if [[ ${rc} == 0 ]] \
  && [[ ${keys2} == "z.action,a.action,prompt.submit_alternate" ]] \
  && [[ $(jq -r '.["z.action"]' "${k2}") == "ctrl+z" ]] \
  && [[ $(jq -c '.["a.action"]' "${k2}") == '["ctrl+a","alt+a"]' ]] \
  && [[ $(jq -c '.["prompt.submit_alternate"]' "${k2}") == '["ctrl+enter","alt+m"]' ]] \
  && [[ ${baks2} -eq 1 ]]; then
  ok "既存キーと順序を維持して prompt.submit_alternate だけを追加し、退避ファイルを作る"
else
  ng "既存追加" "rc=${rc} keys2=${keys2} baks2=${baks2} body=$(cat "${k2}")"
fi

# 3. 既存の prompt.submit_alternate が異なる値・配列順のときは元の位置で更新し退避する
h3="${work}/h3"
mkdir -p "${h3}/.gemini/antigravity-cli"
cat >"${h3}/.gemini/antigravity-cli/keybindings.json" <<'EOF'
{
  "first.action": "ctrl+1",
  "prompt.submit_alternate": ["alt+m", "ctrl+enter"],
  "last.action": "ctrl+2"
}
EOF
HOME="${h3}" bash "${script}" >/dev/null
rc=$?
k3="${h3}/.gemini/antigravity-cli/keybindings.json"
keys3=$(jq -r 'keys_unsorted | join(",")' "${k3}")
baks3=$(find "${h3}/.gemini/antigravity-cli" -maxdepth 1 -name 'keybindings.json.bak.*' | wc -l)
if [[ ${rc} == 0 ]] \
  && [[ ${keys3} == "first.action,prompt.submit_alternate,last.action" ]] \
  && [[ $(jq -c '.["prompt.submit_alternate"]' "${k3}") == '["ctrl+enter","alt+m"]' ]] \
  && [[ ${baks3} -eq 1 ]]; then
  ok "既存の prompt.submit_alternate を元の位置で更新し退避ファイルを作る"
else
  ng "既存更新" "rc=${rc} keys3=${keys3} baks3=${baks3} body=$(cat "${k3}")"
fi

# 4. 壊れた JSON と JSON オブジェクト以外は上書きせず非 0
h4="${work}/h4"
mkdir -p "${h4}/.gemini/antigravity-cli"
printf 'not json\n' >"${h4}/.gemini/antigravity-cli/keybindings.json"
if HOME="${h4}" bash "${script}" >/dev/null 2>&1; then
  ng "壊れた JSON" "0 で終了した"
elif [[ $(cat "${h4}/.gemini/antigravity-cli/keybindings.json") == "not json" ]]; then
  ok "壊れた JSON は上書きせず非 0 で終了する"
else
  ng "壊れた JSON の内容" "$(cat "${h4}/.gemini/antigravity-cli/keybindings.json")"
fi

h5="${work}/h5"
mkdir -p "${h5}/.gemini/antigravity-cli"
printf '["ctrl+enter"]\n' >"${h5}/.gemini/antigravity-cli/keybindings.json"
if HOME="${h5}" bash "${script}" >/dev/null 2>&1; then
  ng "配列 JSON" "0 で終了した"
elif [[ $(cat "${h5}/.gemini/antigravity-cli/keybindings.json") == '["ctrl+enter"]' ]]; then
  ok "JSON オブジェクト以外は上書きせず非 0 で終了する"
else
  ng "配列 JSON の内容" "$(cat "${h5}/.gemini/antigravity-cli/keybindings.json")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
