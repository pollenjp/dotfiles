#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-agy-settings.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-agy-settings.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - 新規作成で statusLine と trustedWorkspaces (pjp mq 専用ワーカーディレクトリ) だけが書かれ、不要な既定キーは書き足されない。パーミッションは 0600 になる
#   - 既存ファイルの他キー・既存 trustedWorkspaces エントリ・順序を維持したまま statusLine と trustedWorkspaces を更新し、変更時に退避ファイルを作る
#   - 2 回目の実行は冪等でバックアップが増えない
#   - trustedWorkspaces が配列以外 (文字列・object・null) や settings.json が壊れているときは上書きせず非 0 で終了する
#   - XDG_STATE_HOME が絶対パスならそちら、相対パスなら既定 (~/.local/state/pjp/mq/worker) が trustedWorkspaces に入る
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

# 1. 新規作成 (statusLine + trustedWorkspaces・0600) + 冪等性
h1="${work}/h1"
setup_home "${h1}"
env -u XDG_STATE_HOME HOME="${h1}" bash "${script}" >/dev/null
rc=$?
s1="${h1}/.gemini/antigravity-cli/settings.json"
want_cmd="${h1}/.gemini/antigravity-cli/statusline-command.sh"
want_dir="${h1}/.local/state/pjp/mq/worker"
if [[ ${rc} == 0 ]] \
  && [[ $(jq -r 'keys_unsorted | join(",")' "${s1}") == "statusLine,trustedWorkspaces" ]] \
  && [[ $(jq -r '.statusLine.type' "${s1}") == "command" ]] \
  && [[ $(jq -r '.statusLine.command' "${s1}") == "${want_cmd}" ]] \
  && [[ $(jq -c '.trustedWorkspaces' "${s1}") == "[\"${want_dir}\"]" ]] \
  && [[ $(mode_of "${s1}") == "600" ]]; then
  ok "新規作成で statusLine と trustedWorkspaces が 0600 で書かれる"
else
  ng "新規作成" "rc=${rc} mode=$(mode_of "${s1}" 2>/dev/null) body=$(cat "${s1}" 2>/dev/null)"
fi

env -u XDG_STATE_HOME HOME="${h1}" bash "${script}" >/dev/null
baks1=$(find "${h1}/.gemini/antigravity-cli" -maxdepth 1 -name 'settings.json.bak.*' | wc -l)
if [[ ${baks1} -eq 0 ]]; then
  ok "2 回目は冪等で退避ファイルを作らない"
else
  ng "冪等性" "baks1=${baks1}"
fi

# 2. 既存キーと順序維持 + 既存 trustedWorkspaces 保持追記 + バックアップ作成
h2="${work}/h2"
setup_home "${h2}"
cat >"${h2}/.gemini/antigravity-cli/settings.json" <<'EOF'
{
  "zKey": "keep",
  "trustedWorkspaces": [
    "/home/example/repo"
  ],
  "model": "Gemini 4 Carbon (High)",
  "aKey": 123
}
EOF
chmod 644 "${h2}/.gemini/antigravity-cli/settings.json"
env -u XDG_STATE_HOME HOME="${h2}" bash "${script}" >/dev/null
s2="${h2}/.gemini/antigravity-cli/settings.json"
keys2=$(jq -r 'keys_unsorted | join(",")' "${s2}")
baks2=$(find "${h2}/.gemini/antigravity-cli" -maxdepth 1 -name 'settings.json.bak.*' | wc -l)
want_dir2="${h2}/.local/state/pjp/mq/worker"
if [[ ${keys2} == "zKey,trustedWorkspaces,model,aKey,statusLine" ]] \
  && [[ $(jq -r '.model' "${s2}") == "Gemini 4 Carbon (High)" ]] \
  && [[ $(jq -c '.trustedWorkspaces' "${s2}") == "[\"/home/example/repo\",\"${want_dir2}\"]" ]] \
  && [[ $(mode_of "${s2}") == "600" ]] \
  && [[ ${baks2} -eq 1 ]]; then
  ok "既存キー・既存 trustedWorkspaces・順序を維持して追記し、0600 と退避を行う"
else
  ng "既存更新" "keys2=${keys2} mode=$(mode_of "${s2}") baks2=${baks2} body=$(cat "${s2}")"
fi

# 2 回目で重複せず退避も増えない
env -u XDG_STATE_HOME HOME="${h2}" bash "${script}" >/dev/null
baks2_again=$(find "${h2}/.gemini/antigravity-cli" -maxdepth 1 -name 'settings.json.bak.*' | wc -l)
if [[ ${baks2_again} -eq 1 ]] \
  && [[ $(jq -c '.trustedWorkspaces' "${s2}") == "[\"/home/example/repo\",\"${want_dir2}\"]" ]]; then
  ok "既存 trustedWorkspaces 更新後の 2 回目は重複せず退避も増えない"
else
  ng "既存 trustedWorkspaces 冪等性" "baks2_again=${baks2_again} body=$(cat "${s2}")"
fi

# 2b. XDG_STATE_HOME (絶対パス / 相対パスフォールバック)
h5="${work}/h5"
setup_home "${h5}"
custom_state="${work}/xdg-state-h5"
env HOME="${h5}" XDG_STATE_HOME="${custom_state}" bash "${script}" >/dev/null
s5="${h5}/.gemini/antigravity-cli/settings.json"
if [[ $(jq -c '.trustedWorkspaces' "${s5}") == "[\"${custom_state}/pjp/mq/worker\"]" ]]; then
  ok "XDG_STATE_HOME が絶対パスのときは <XDG_STATE_HOME>/pjp/mq/worker を登録する"
else
  ng "XDG_STATE_HOME 絶対パス" "body=$(cat "${s5}")"
fi
env HOME="${h5}" XDG_STATE_HOME="relative/state" bash "${script}" >/dev/null
if [[ $(jq -c '.trustedWorkspaces' "${s5}") == "[\"${custom_state}/pjp/mq/worker\",\"${h5}/.local/state/pjp/mq/worker\"]" ]]; then
  ok "XDG_STATE_HOME が相対パスのときは既定 ~/.local/state/pjp/mq/worker へフォールバックする"
else
  ng "XDG_STATE_HOME 相対パス" "body=$(cat "${s5}")"
fi

# 3. 壊れた JSON と trustedWorkspaces 非配列は上書きせず非 0
h3="${work}/h3"
setup_home "${h3}"
printf 'not json\n' >"${h3}/.gemini/antigravity-cli/settings.json"
if env -u XDG_STATE_HOME HOME="${h3}" bash "${script}" >/dev/null 2>&1; then
  ng "壊れた JSON" "0 で終了した"
elif [[ $(cat "${h3}/.gemini/antigravity-cli/settings.json") == "not json" ]]; then
  ok "壊れた JSON は上書きせず非 0 で終了する"
else
  ng "壊れた JSON の内容" "$(cat "${h3}/.gemini/antigravity-cli/settings.json")"
fi

for bad_tw in '{"trustedWorkspaces":"oops"}' '{"trustedWorkspaces":{}}' '{"trustedWorkspaces":null}'; do
  printf '%s\n' "${bad_tw}" >"${h3}/.gemini/antigravity-cli/settings.json"
  if env -u XDG_STATE_HOME HOME="${h3}" bash "${script}" >/dev/null 2>&1; then
    ng "trustedWorkspaces 非配列 (${bad_tw})" "0 で終了した"
  elif [[ $(cat "${h3}/.gemini/antigravity-cli/settings.json") == "${bad_tw}" ]]; then
    ok "trustedWorkspaces 非配列 (${bad_tw}) は上書きせず非 0 で終了する"
  else
    ng "trustedWorkspaces 非配列の内容 (${bad_tw})" "$(cat "${h3}/.gemini/antigravity-cli/settings.json")"
  fi
done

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
