#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の guard フックを ~/.gemini/config/hooks.json の dotfiles-* キーへ登録する。
#
# tool: agy (dotfiles.agy.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。dotfiles.agy.enable が
#   off のホストでは setup.sh がこの手順を飛ばす。
#
# ## なぜ部分管理するか
#
# ~/.gemini/config/hooks.json にはユーザー自身や拡張機能が追加した hook も置かれる。
# dotfiles が管理する 6 つの guard は、トップレベルキーを dotfiles-* の名前空間に閉じ込めて
# 部分管理し、それ以外のキーと順序を一切変えない。以前 dotfiles が作った dotfiles-* キーで
# 現在の定義から外れたものは掃除する。
#
# 変更があるときだけ既存の hooks.json を hooks.json.bak.<YYYYMMDD-HHMMSS> へ退避してから
# 原子的に書き換える。JSON が壊れているときは上書きせずエラー終了する。

set -eu -o pipefail

hooks_json="${HOME}/.gemini/config/hooks.json"
hooks_dir="${HOME}/.gemini/antigravity-cli/hooks"
adapter="${hooks_dir}/agy-pretool-adapter.sh"

guards=(
  docs-guard.sh
  xref-guard.sh
  gist-guard.sh
  install-iac-guard.sh
  nix-managed-guard.sh
  op-reason-guard.sh
)

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

for f in "${adapter}" "${guards[@]/#/${hooks_dir}/}"; do
  if [[ ! -x ${f} ]]; then
    echo "フックが配置されていません: ${f}" >&2
    echo "先に home-manager switch を実行してください。" >&2
    exit 1
  fi
done

mkdir -p "$(dirname "${hooks_json}")"

had_file=0
if [[ -f ${hooks_json} ]]; then
  had_file=1
  if ! jq -e 'type == "object"' "${hooks_json}" >/dev/null 2>&1; then
    echo "${hooks_json} が JSON オブジェクトとして壊れています。手で直してください。" >&2
    exit 1
  fi
fi

# 引数に空白が含まれても sh -c で安全に呼べるコマンド文字列を作る
shell_cmd() {
  local a out=""
  for a in "$@"; do
    if [[ -n ${out} ]]; then
      out+=" "
    fi
    if [[ ${a} =~ ^[A-Za-z0-9_./:-]+$ ]]; then
      out+="${a}"
    else
      out+="'$(printf '%s' "${a}" | sed "s/'/'\\\\''/g")'"
    fi
  done
  printf '%s' "${out}"
}

cmd_docs=$(shell_cmd "${adapter}" "${hooks_dir}/docs-guard.sh")
cmd_xref=$(shell_cmd "${adapter}" "${hooks_dir}/xref-guard.sh")
cmd_gist=$(shell_cmd "${adapter}" "${hooks_dir}/gist-guard.sh")
cmd_iac=$(shell_cmd "${adapter}" "${hooks_dir}/install-iac-guard.sh")
cmd_nix=$(shell_cmd "${adapter}" "${hooks_dir}/nix-managed-guard.sh")
cmd_op=$(shell_cmd "${adapter}" "${hooks_dir}/op-reason-guard.sh")

managed_json=$(jq -n \
  --arg cmd_docs "${cmd_docs}" \
  --arg cmd_xref "${cmd_xref}" \
  --arg cmd_gist "${cmd_gist}" \
  --arg cmd_iac "${cmd_iac}" \
  --arg cmd_nix "${cmd_nix}" \
  --arg cmd_op "${cmd_op}" \
  '{
    "dotfiles-docs-guard": {
      "PreToolUse": [
        {
          "matcher": "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
          "hooks": [{"type": "command", "command": $cmd_docs}]
        }
      ]
    },
    "dotfiles-xref-guard": {
      "PreToolUse": [
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_xref}]
        }
      ]
    },
    "dotfiles-gist-guard": {
      "PreToolUse": [
        {
          "matcher": "run_command|mcp_.*[Gg]ist.*|.*gist.*",
          "hooks": [{"type": "command", "command": $cmd_gist}]
        }
      ]
    },
    "dotfiles-install-iac-guard": {
      "PreToolUse": [
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_iac}]
        }
      ]
    },
    "dotfiles-nix-managed-guard": {
      "PreToolUse": [
        {
          "matcher": "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content|run_command",
          "hooks": [{"type": "command", "command": $cmd_nix}]
        }
      ]
    },
    "dotfiles-op-reason-guard": {
      "PreToolUse": [
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_op}]
        }
      ]
    }
  }')

tmp=$(mktemp "${hooks_json}.XXXXXX")
trap 'rm -f "${tmp}"' EXIT

if [[ ${had_file} == 1 ]]; then
  jq --argjson managed "${managed_json}" '
    (to_entries | map(select(.key | startswith("dotfiles-") | not)) | from_entries) + $managed
  ' "${hooks_json}" >"${tmp}"

  if [[ $(jq -S . "${hooks_json}") == "$(jq -S . "${tmp}")" ]]; then
    echo "登録済みです: ${hooks_json} の dotfiles-* フック"
    exit 0
  fi

  bak="${hooks_json}.bak.$(date +%Y%m%d-%H%M%S)"
  cp -p "${hooks_json}" "${bak}"
  echo "既存のフック定義を退避しました: ${bak}"
else
  printf '%s\n' "${managed_json}" >"${tmp}"
fi

mv "${tmp}" "${hooks_json}"
echo "登録しました: ${hooks_json} の dotfiles-* フック (6 件)"
