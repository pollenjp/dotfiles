#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) のキーバインドを ~/.gemini/antigravity-cli/keybindings.json へ部分管理で登録する。
#
# tool: agy (dotfiles.agy.enable)
# order: 50
#
# ^ setup.sh が読む道具の名前と実行順 (設定グループ。nix/README.md「設定グループ」)。dotfiles.agy.enable が
#   off のホストでは setup.sh がこの手順を飛ばす。
#
# ## なぜ部分管理するか
#
# ~/.gemini/antigravity-cli/keybindings.json はユーザーが /keybindings などで個別に編集するため、
# Nix store 上の read-only ファイルにはしない。このスクリプトは処理中の即時送信を Claude Code と揃える
# `prompt.submit_alternate = ["ctrl+enter", "alt+m"]` だけを更新し、既存の他キーと順序を保つ。
#
# 変更があるときだけ keybindings.json.bak.<YYYYMMDD-HHMMSS> へ退避してから原子的に書き換える。
# JSON オブジェクトとして壊れているときは上書きせずエラー終了する。

set -eu -o pipefail

keybindings="${HOME}/.gemini/antigravity-cli/keybindings.json"

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

mkdir -p "$(dirname "${keybindings}")"

had_file=0
if [[ -f ${keybindings} ]]; then
  had_file=1
  if ! jq -e 'type == "object"' "${keybindings}" >/dev/null 2>&1; then
    echo "${keybindings} が JSON オブジェクトとして壊れています。手で直してください。" >&2
    exit 1
  fi
fi

tmp=$(mktemp "${keybindings}.XXXXXX")
trap 'rm -f "${tmp}"' EXIT

if [[ ${had_file} == 1 ]]; then
  jq '.["prompt.submit_alternate"] = ["ctrl+enter", "alt+m"]' "${keybindings}" >"${tmp}"

  if [[ $(jq -S . "${keybindings}") == "$(jq -S . "${tmp}")" ]]; then
    echo "登録済みです: ${keybindings} の prompt.submit_alternate"
    exit 0
  fi

  bak="${keybindings}.bak.$(date +%Y%m%d-%H%M%S)"
  cp -p "${keybindings}" "${bak}"
  echo "既存のキーバインド設定を退避しました: ${bak}"
else
  jq -n '{"prompt.submit_alternate": ["ctrl+enter", "alt+m"]}' >"${tmp}"
fi

mv -f "${tmp}" "${keybindings}"
echo "登録しました: ${keybindings} の prompt.submit_alternate"
