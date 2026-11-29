#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の statusLine を ~/.gemini/antigravity-cli/settings.json へ登録する。
#
# tool: agy (dotfiles.agy.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。dotfiles.agy.enable が
#   off のホストでは setup.sh がこの手順を飛ばす。
#
# ## なぜ部分管理するか
#
# ~/.gemini/antigravity-cli/settings.json は agy 自身がモデル選択や認証設定などを書き込むため、
# Nix store 上の read-only ファイルにはしない。このスクリプトは statusLine だけを更新し、
# 既存の他キーと順序を保ち、不要な既定キーは書き足さない。
#
# 変更があるときだけ settings.json.bak.<YYYYMMDD-HHMMSS> へ退避してから原子的に書き換え、
# パーミッションを 0600 に揃える。

set -eu -o pipefail

settings="${HOME}/.gemini/antigravity-cli/settings.json"
statusline="${HOME}/.gemini/antigravity-cli/statusline-command.sh"

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

if [[ ! -x ${statusline} ]]; then
  echo "statusLine スクリプトが配置されていません: ${statusline}" >&2
  echo "先に home-manager switch を実行してください。" >&2
  exit 1
fi

mkdir -p "$(dirname "${settings}")"

had_file=0
if [[ -f ${settings} ]]; then
  had_file=1
  if ! jq -e 'type == "object"' "${settings}" >/dev/null 2>&1; then
    echo "${settings} が JSON オブジェクトとして壊れています。手で直してください。" >&2
    exit 1
  fi
fi

tmp=$(mktemp "${settings}.XXXXXX")
trap 'rm -f "${tmp}"' EXIT

if [[ ${had_file} == 1 ]]; then
  jq --arg cmd "${statusline}" '
    .statusLine = {
      type: "command",
      command: $cmd
    }
  ' "${settings}" >"${tmp}"

  if [[ $(jq -S . "${settings}") == "$(jq -S . "${tmp}")" ]]; then
    chmod 600 "${settings}"
    echo "登録済みです: ${settings} の statusLine"
    exit 0
  fi

  bak="${settings}.bak.$(date +%Y%m%d-%H%M%S)"
  cp -p "${settings}" "${bak}"
  chmod 600 "${bak}"
  echo "既存の設定を退避しました: ${bak}"
else
  jq -n --arg cmd "${statusline}" '{
    statusLine: {
      type: "command",
      command: $cmd
    }
  }' >"${tmp}"
fi

chmod 600 "${tmp}"
mv "${tmp}" "${settings}"
echo "登録しました: ${settings} の statusLine -> ${statusline}"
