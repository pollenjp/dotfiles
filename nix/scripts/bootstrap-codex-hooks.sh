#!/usr/bin/env bash
# shellcheck shell=bash
#
# Codex CLI の guard フックを ~/.codex/hooks.json の hooks.PreToolUse へ部分管理で登録する。
#
# tool: codex (dotfiles.codex.enable)
# order: 50
#
# ^ setup.sh が読む道具の名前と実行順。dotfiles.codex.enable が off のホストでは setup.sh が飛ばす。
#
# ## なぜ部分管理するか
#
# ~/.codex/hooks.json にはユーザー自身が追加した PreToolUse や他イベントのフックも置かれる。
# dotfiles が管理する 6 つの guard は、コマンドが `~/.codex/hooks/codex-pretool-adapter.sh` で始まる
# エントリだけを差し替え・掃除し、ユーザー定義のエントリや他イベントには一切触れない。
# 変更があるときだけ hooks.json.bak.<YYYYMMDD-HHMMSS> へ退避してから原子的に書き換える。
# JSON が壊れているときは上書きせずエラー終了する。

set -eu -o pipefail

hooks_json="${HOME}/.codex/hooks.json"
hooks_dir="${HOME}/.codex/hooks"
adapter="${hooks_dir}/codex-pretool-adapter.sh"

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

adapter_prefix=$(shell_cmd "${adapter}")
cmd_docs=$(shell_cmd "${adapter}" "${hooks_dir}/docs-guard.sh")
cmd_xref=$(shell_cmd "${adapter}" "${hooks_dir}/xref-guard.sh")
cmd_gist=$(shell_cmd "${adapter}" "${hooks_dir}/gist-guard.sh")
cmd_iac=$(shell_cmd "${adapter}" "${hooks_dir}/install-iac-guard.sh")
cmd_nix=$(shell_cmd "${adapter}" "${hooks_dir}/nix-managed-guard.sh")
cmd_op=$(shell_cmd "${adapter}" "${hooks_dir}/op-reason-guard.sh")

managed_entries=$(jq -n \
  --arg cmd_docs "${cmd_docs}" \
  --arg cmd_xref "${cmd_xref}" \
  --arg cmd_gist "${cmd_gist}" \
  --arg cmd_iac "${cmd_iac}" \
  --arg cmd_nix "${cmd_nix}" \
  --arg cmd_op "${cmd_op}" \
  '[
    {
      "matcher": "Write|Edit|MultiEdit|NotebookEdit|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
      "hooks": [{"type": "command", "command": $cmd_docs}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_xref}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command|mcp__.*[Gg]ist.*|mcp_.*[Gg]ist.*|.*gist.*",
      "hooks": [{"type": "command", "command": $cmd_gist}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_iac}]
    },
    {
      "matcher": "Write|Edit|MultiEdit|NotebookEdit|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content|Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_nix}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_op}]
    }
  ]')

tmp=$(mktemp "${hooks_json}.XXXXXX")
trap 'rm -f "${tmp}"' EXIT

# shellcheck disable=SC2016 # jq の式の $ は jq の変数
merge_filter='
  def is_mine: ((.command // "") | (. == $prefix or startswith($prefix + " ")));
  .hooks = ((.hooks // {}) | if type == "object" then . else error("hooks must be object") end)
  | .hooks.PreToolUse = (
      [
        (.hooks.PreToolUse // [])[]
        | .hooks = [(.hooks // [])[] | select(is_mine | not)]
        | select((.hooks | length) > 0)
      ]
      + $managed
    )
'

if [[ ${had_file} == 1 ]]; then
  if ! jq --arg prefix "${adapter_prefix}" --argjson managed "${managed_entries}" "${merge_filter}" "${hooks_json}" >"${tmp}" 2>/dev/null; then
    echo "${hooks_json} の hooks.PreToolUse の形が不正です。手で直してください。" >&2
    exit 1
  fi

  if [[ $(jq -S . "${hooks_json}") == "$(jq -S . "${tmp}")" ]]; then
    echo "登録済みです: ${hooks_json} の dotfiles フック"
    exit 0
  fi

  bak="${hooks_json}.bak.$(date +%Y%m%d-%H%M%S)"
  cp -p "${hooks_json}" "${bak}"
  echo "既存のフック定義を退避しました: ${bak}"
else
  jq -n --argjson managed "${managed_entries}" '{hooks: {PreToolUse: $managed}}' >"${tmp}"
fi

mv -f "${tmp}" "${hooks_json}"
echo "登録しました: ${hooks_json} の dotfiles フック (6 件)"
