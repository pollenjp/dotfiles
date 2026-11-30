#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-codex-hooks.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-codex-hooks.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - ~/.codex/hooks/ に adapter と 6 guard が揃っているとき ~/.codex/hooks.json へ 6 件登録する
#   - ユーザー定義の PreToolUse エントリや他イベントを壊さずに dotfiles 分だけを差し替える
#   - 既に登録済みなら無変更で退避ファイルも作らない (冪等)
#   - hooks.json が壊れているとき・hook スクリプトが欠けているときはエラー終了する

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-codex-hooks.sh}

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-codex-hooks-test.XXXXXX")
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

setup_hooks() {
  local h=$1 f
  mkdir -p "${h}/.codex/hooks"
  for f in codex-pretool-adapter.sh docs-guard.sh xref-guard.sh gist-guard.sh install-iac-guard.sh nix-managed-guard.sh op-reason-guard.sh; do
    printf '#!%s\nexit 0\n' "${BASH}" >"${h}/.codex/hooks/${f}"
    chmod +x "${h}/.codex/hooks/${f}"
  done
}

# 1. 新規登録
h1="${work}/h1"
setup_hooks "${h1}"
HOME="${h1}" bash "${script}" >/dev/null 2>&1
rc=$?
cnt=$(jq '.hooks.PreToolUse | length' "${h1}/.codex/hooks.json" 2>/dev/null || echo 0)
if [[ ${rc} == 0 && ${cnt} == 6 ]]; then
  ok "hooks.json が無いときに 6 件の PreToolUse を登録する"
else
  ng "新規登録" "rc=${rc} cnt=${cnt}"
fi

# 2. 冪等性
HOME="${h1}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt=$(find "${h1}/.codex" -name 'hooks.json.bak.*' | wc -l)
if [[ ${rc} == 0 && ${bak_cnt} == 0 ]]; then
  ok "既に登録済みなら無変更で退避ファイルも作らない"
else
  ng "冪等性" "rc=${rc} bak=${bak_cnt}"
fi

# 3. ユーザー定義と他イベント保持 + 古い管理エントリ差し替え + 退避
h2="${work}/h2"
setup_hooks "${h2}"
jq -n --arg old "${h2}/.codex/hooks/codex-pretool-adapter.sh ${h2}/.codex/hooks/obsolete.sh" '{
  hooks: {
    PreToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: "my-custom-hook"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $old}]}
    ],
    Stop: [{matcher: "", hooks: [{type: "command", command: "my-stop-hook"}]}]
  }
}' >"${h2}/.codex/hooks.json"
HOME="${h2}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt=$(find "${h2}/.codex" -name 'hooks.json.bak.*' | wc -l)
if [[ ${rc} == 0 && ${bak_cnt} == 1 ]] \
  && [[ $(jq '.hooks.PreToolUse | length' "${h2}/.codex/hooks.json") == 7 ]] \
  && [[ $(jq -r '.hooks.PreToolUse[0].hooks[0].command' "${h2}/.codex/hooks.json") == "my-custom-hook" ]] \
  && [[ $(jq -r '.hooks.Stop[0].hooks[0].command' "${h2}/.codex/hooks.json") == "my-stop-hook" ]] \
  && ! grep -qF 'obsolete.sh' "${h2}/.codex/hooks.json"; then
  ok "ユーザー定義・他イベントを保持し、古い管理エントリを掃除して退避ファイルを作る"
else
  ng "部分管理" "rc=${rc} bak=${bak_cnt} json=$(cat "${h2}/.codex/hooks.json")"
fi

# 4. 壊れた JSON は上書きせず exit 1
h3="${work}/h3"
setup_hooks "${h3}"
printf '{broken\n' >"${h3}/.codex/hooks.json"
HOME="${h3}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} != 0 && $(cat "${h3}/.codex/hooks.json") == '{broken' ]]; then
  ok "壊れた JSON は上書きせずエラー終了する"
else
  ng "壊れた JSON" "rc=${rc}"
fi

# 5. hook スクリプト不足時は exit 1
h4="${work}/h4"
mkdir -p "${h4}/.codex/hooks"
HOME="${h4}" bash "${script}" >/dev/null 2>&1
rc=$?
if [[ ${rc} != 0 ]]; then
  ok "hook スクリプトが未配置ならエラー終了する"
else
  ng "hook 未配置" "rc=${rc}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
