#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-agy-settings.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-agy-settings.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - 新規作成で statusLine だけが書かれ、不要な既定キーは書き足されない。パーミッションは 0600 になる
#   - 既存ファイルの他キーと順序を維持したまま statusLine だけを更新し、変更時に退避ファイルを作る
#   - 2 回目の実行は冪等でバックアップが増えない
#   - settings.json が壊れているときは上書きせず非 0 で終了する
#   - statusline-command.sh が未配置のときは非 0 で終了する

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-agy-settings.sh}

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-agy-settings-test.XXXXXX")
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

setup_home() {
  local h=$1
  mkdir -p "${h}/.gemini/antigravity-cli"
  printf '#!%s\necho ok\n' "${BASH}" >"${h}/.gemini/antigravity-cli/statusline-command.sh"
  chmod +x "${h}/.gemini/antigravity-cli/statusline-command.sh"
}

mode_of() {
  stat -c '%a' "$1" 2>/dev/null || stat -f '%Lp' "$1"
}

# 1. 新規作成 (statusLine のみ・0600) + 冪等性
h1="${work}/h1"
setup_home "${h1}"
HOME="${h1}" bash "${script}" >/dev/null
rc=$?
s1="${h1}/.gemini/antigravity-cli/settings.json"
want_cmd="${h1}/.gemini/antigravity-cli/statusline-command.sh"
if [[ ${rc} == 0 ]] \
  && [[ $(jq -r 'keys_unsorted | join(",")' "${s1}") == "statusLine" ]] \
  && [[ $(jq -r '.statusLine.type' "${s1}") == "command" ]] \
  && [[ $(jq -r '.statusLine.command' "${s1}") == "${want_cmd}" ]] \
  && [[ $(mode_of "${s1}") == "600" ]]; then
  ok "新規作成で statusLine だけが 0600 で書かれる"
else
  ng "新規作成" "rc=${rc} mode=$(mode_of "${s1}" 2>/dev/null) body=$(cat "${s1}" 2>/dev/null)"
fi

HOME="${h1}" bash "${script}" >/dev/null
baks1=$(find "${h1}/.gemini/antigravity-cli" -maxdepth 1 -name 'settings.json.bak.*' | wc -l)
if [[ ${baks1} -eq 0 ]]; then
  ok "2 回目は冪等で退避ファイルを作らない"
else
  ng "冪等性" "baks1=${baks1}"
fi

# 2. 既存キーと順序維持 + バックアップ作成
h2="${work}/h2"
setup_home "${h2}"
cat >"${h2}/.gemini/antigravity-cli/settings.json" <<'EOF'
{
  "zKey": "keep",
  "model": "Gemini 4 Carbon (High)",
  "aKey": 123
}
EOF
chmod 644 "${h2}/.gemini/antigravity-cli/settings.json"
HOME="${h2}" bash "${script}" >/dev/null
s2="${h2}/.gemini/antigravity-cli/settings.json"
keys2=$(jq -r 'keys_unsorted | join(",")' "${s2}")
baks2=$(find "${h2}/.gemini/antigravity-cli" -maxdepth 1 -name 'settings.json.bak.*' | wc -l)
if [[ ${keys2} == "zKey,model,aKey,statusLine" ]] \
  && [[ $(jq -r '.model' "${s2}") == "Gemini 4 Carbon (High)" ]] \
  && [[ $(mode_of "${s2}") == "600" ]] \
  && [[ ${baks2} -eq 1 ]]; then
  ok "既存キーと順序を維持して statusLine だけを追加し、0600 と退避を行う"
else
  ng "既存更新" "keys2=${keys2} mode=$(mode_of "${s2}") baks2=${baks2}"
fi

# 3. 壊れた JSON は上書きせず非 0
h3="${work}/h3"
setup_home "${h3}"
printf 'not json\n' >"${h3}/.gemini/antigravity-cli/settings.json"
if HOME="${h3}" bash "${script}" >/dev/null 2>&1; then
  ng "壊れた JSON" "0 で終了した"
elif [[ $(cat "${h3}/.gemini/antigravity-cli/settings.json") == "not json" ]]; then
  ok "壊れた JSON は上書きせず非 0 で終了する"
else
  ng "壊れた JSON の内容" "$(cat "${h3}/.gemini/antigravity-cli/settings.json")"
fi

# 4. statusline-command.sh 未配置は非 0
h4="${work}/h4"
mkdir -p "${h4}"
if HOME="${h4}" bash "${script}" >/dev/null 2>&1; then
  ng "statusline 未配置" "0 で終了した"
else
  ok "statusline-command.sh 未配置は非 0 で終了する"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
