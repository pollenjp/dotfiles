#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-agy-hooks.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-agy-hooks.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - 新規作成で dotfiles-* の 6 つの guard が ~/.gemini/config/hooks.json に登録される
#   - 2 回目の実行は冪等で書き換えず、バックアップも増えない
#   - 既存の他キー (ユーザー定義 hook) と順序を維持し、古い dotfiles-* キーを掃除し、変更時に退避ファイルを作る
#   - hooks.json が JSON として壊れているときは上書きせず非 0 で終了する
#   - guard スクリプトが欠けているときは非 0 で終了する

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-agy-hooks.sh}

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-agy-hooks-test.XXXXXX")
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
  local h=$1 f
  mkdir -p "${h}/.gemini/antigravity-cli/hooks"
  for f in agy-pretool-adapter.sh docs-guard.sh xref-guard.sh gist-guard.sh install-iac-guard.sh nix-managed-guard.sh op-reason-guard.sh; do
    printf '#!%s\nexit 0\n' "${BASH}" >"${h}/.gemini/antigravity-cli/hooks/${f}"
    chmod +x "${h}/.gemini/antigravity-cli/hooks/${f}"
  done
}

# 1. 新規作成 + 冪等性
h1="${work}/h1"
setup_home "${h1}"
HOME="${h1}" bash "${script}" >/dev/null
rc=$?
hooks1="${h1}/.gemini/config/hooks.json"
keys=$(jq -r 'keys_unsorted | join(",")' "${hooks1}")
if [[ ${rc} == 0 ]] \
  && [[ ${keys} == "dotfiles-docs-guard,dotfiles-xref-guard,dotfiles-gist-guard,dotfiles-install-iac-guard,dotfiles-nix-managed-guard,dotfiles-op-reason-guard" ]] \
  && [[ $(jq -r '.["dotfiles-docs-guard"].PreToolUse[0].hooks[0].type' "${hooks1}") == command ]]; then
  ok "新規作成で 6 つの dotfiles-* フックが登録される"
else
  ng "新規作成" "rc=${rc} keys=${keys}"
fi

HOME="${h1}" bash "${script}" >/dev/null
baks=$(find "${h1}/.gemini/config" -maxdepth 1 -name 'hooks.json.bak.*' | wc -l)
if [[ ${baks} -eq 0 ]]; then
  ok "2 回目の実行は冪等でバックアップを作らない"
else
  ng "冪等性" "baks=${baks}"
fi

# 2. 既存キーと順序の維持・古い dotfiles-* の掃除・退避ファイル作成
h2="${work}/h2"
setup_home "${h2}"
mkdir -p "${h2}/.gemini/config"
cat >"${h2}/.gemini/config/hooks.json" <<'EOF'
{
  "z-user-hook": {
    "PreToolUse": [{"matcher": "read_file", "hooks": [{"type": "command", "command": "echo z"}]}]
  },
  "dotfiles-obsolete-guard": {
    "PreToolUse": []
  },
  "a-user-hook": {
    "PostToolUse": []
  }
}
EOF
HOME="${h2}" bash "${script}" >/dev/null
hooks2="${h2}/.gemini/config/hooks.json"
first_two=$(jq -r 'keys_unsorted[0:2] | join(",")' "${hooks2}")
has_old=$(jq 'has("dotfiles-obsolete-guard")' "${hooks2}")
baks2=$(find "${h2}/.gemini/config" -maxdepth 1 -name 'hooks.json.bak.*' | wc -l)
if [[ ${first_two} == "z-user-hook,a-user-hook" && ${has_old} == false && ${baks2} -eq 1 ]]; then
  ok "ユーザー定義キーと順序を維持し、古い dotfiles-* を掃除して退避ファイルを作る"
else
  ng "部分管理" "first_two=${first_two} has_old=${has_old} baks2=${baks2}"
fi

# 3. 壊れた JSON は上書きせず非 0 で失敗
h3="${work}/h3"
setup_home "${h3}"
mkdir -p "${h3}/.gemini/config"
printf '{broken json\n' >"${h3}/.gemini/config/hooks.json"
if HOME="${h3}" bash "${script}" >/dev/null 2>&1; then
  ng "壊れた JSON" "0 で終了した"
elif [[ $(cat "${h3}/.gemini/config/hooks.json") == "{broken json" ]]; then
  ok "壊れた JSON は上書きせず非 0 で終了する"
else
  ng "壊れた JSON の内容" "$(cat "${h3}/.gemini/config/hooks.json")"
fi

# 4. guard が欠けていれば非 0 で終了
h4="${work}/h4"
mkdir -p "${h4}"
if HOME="${h4}" bash "${script}" >/dev/null 2>&1; then
  ng "guard 欠落" "0 で終了した"
else
  ok "guard 未配置なら非 0 で終了する"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
