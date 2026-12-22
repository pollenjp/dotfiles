#!/usr/bin/env bash
# shellcheck shell=bash
#
# Codex CLI の guard フック・念押しの hook (nudge)・op-reason の SSH の理由の hook・ask-reason の hook を ~/.codex/hooks.json の
# hooks.PreToolUse・hooks.PostToolUse へ部分管理で登録する。
#
# tool: codex (dotfiles.codex.enable)
# order: 50
#
# ^ setup.sh が読む道具の名前と実行順。dotfiles.codex.enable が off のホストでは setup.sh が飛ばす。
#
# ## なぜ部分管理するか
#
# ~/.codex/hooks.json にはユーザー自身が追加した PreToolUse や他イベントのフックも置かれる。
# dotfiles が管理する 7 つの guard は、コマンドが `~/.codex/hooks/codex-pretool-adapter.sh` で始まる
# エントリだけを差し替え・掃除し、ユーザー定義のエントリや他イベントには一切触れない。念押しの hook は、コマンドが
# `~/.codex/hooks/codex-nudge-adapter.sh` で始まるエントリを、PreToolUse と PostToolUse の両方で同じく差し替え・掃除する。
# 変更があるときだけ hooks.json.bak.<YYYYMMDD-HHMMSS> へ退避してから原子的に書き換える。
# JSON が壊れているときは上書きせずエラー終了する。
#
# ## 念押しの hook (nudge)
#
# Claude Code の念押し (pr-assignee-nudge.sh・video-offer-nudge.sh・lang-nudge.sh・ntn-auth-nudge.sh) を、codex-nudge-adapter.sh を挟んで
# Claude Code と同じ event に置く: PostToolUse に pr-assignee (matcher はシェル) と video-offer (シェルと apply_patch)、PreToolUse に
# lang (シェル)、ntn-auth は PreToolUse と PostToolUse の両方 (シェル。Codex は 0 以外で終わったコマンドも PostToolUse に渡すので、
# Claude Code の PostToolUseFailure に当たる event は要らない)。Codex は PreToolUse・PostToolUse の additionalContext を文脈に足すので、
# Claude Code と同じ時に届く。
# run-through-nudge.sh (superpowers の skill を読んだ直後) は PostToolUse のシェルに置く。Codex に Skill tool は無く、skill は一覧のパスの
# SKILL.md をシェルで開いて読むので、アダプタがコマンドの中の ~/.codex/skills/<名前>/SKILL.md を Skill に直す (superpowers の skill は
# home-manager が nix/pkgs/superpowers から張る)。
#
# ## guard の matcher
#
# Codex のシェルの道具は Bash の名で来る (古い版の shell・exec_command・shell_command も並べる)。ファイルの編集は apply_patch で来るので、
# ファイルの書き先を見る guard (docs-guard・nix-managed-guard) の matcher にも入れる (codex-pretool-adapter.sh が patch の
# 「*** Add File:」などを Write・Edit に直し、ファイルごとに guard を流す)。
#
# ## op-reason の SSH の理由の hook (op-reason --hook codex。0.10.0 から)
#
# SSH の中継を使うマシン (home-manager が ~/.local/state/dotfiles/op-reason.json の hook に書く) だけ、matcher Bash に
# `<op-reason> --hook codex` (timeout 10) を足す。ssh が見えるコマンドに理由 (OPREASON_SSH_REASON) が無ければ止め、hc exec に
# --env で理由を渡す (~/.config/op-reason/hook.json の forward)。Codex の呼び出しには説明の欄が無いので、説明を理由にはしない。
# <op-reason> は op-reason.json の hook.command (profile の bin の op-reason。版を上げても変わらない)。コマンドが
# `…/op-reason --hook codex` のエントリも dotfiles の管理として差し替え・掃除し、ほかのマシンでは外す。
# Codex は hook ごとに中身の hash で信頼を覚えるので、足したとき (と中身を変えたとき) は Codex の /hooks で信頼し直す。
#
# ## ask-reason の hook (ask-reason hook codex)
#
# ask-reason を入れるマシン (home-manager が ~/.local/state/dotfiles/ask-reason.json の hook.enable に書く) だけ、matcher Bash の
# `<ask-reason> hook codex` を PreToolUse (timeout 90) と PostToolUse (timeout 30) に 1 件ずつ足す。Pre は規則に当たるコマンドの前に
# 理由の窓を出し (待つ規則なら「続ける」を待つ。理由が無ければ断る。Codex の呼び出しには説明の欄が無いので、理由はコマンドの
# ASK_REASON だけ)、Post は窓を閉じる。timeout は答えを待つ 60 秒より長くする (ask-reason の README の「Hooks」。Codex は落ちた hook の
# コマンドを止めない)。どちらも managed の末尾 (guard・op-reason の hook・念押しの後ろ) に置く。<ask-reason> は ask-reason.json の
# hook.command (世代に属さない hook の入口。ask-reason が無ければ何も答えずに 0 で終わる)。コマンドがちょうど `<入口> hook codex` の
# エントリを dotfiles の管理として差し替え・掃除し、入口が無いマシン・off のマシンでは外す (on/off によらず、手で登録した
# `ask-reason hook codex` などには触らない)。足したときは、op-reason の hook と同じく Codex の /hooks で信頼し直す。

set -eu -o pipefail

hooks_json="${HOME}/.codex/hooks.json"
hooks_dir="${HOME}/.codex/hooks"
adapter="${hooks_dir}/codex-pretool-adapter.sh"
nudge_adapter="${hooks_dir}/codex-nudge-adapter.sh"

guards=(
  docs-guard.sh
  xref-guard.sh
  gist-guard.sh
  install-iac-guard.sh
  nix-managed-guard.sh
  op-reason-guard.sh
  public-vocab-guard.sh
)

nudges=(
  pr-assignee-nudge.sh
  video-offer-nudge.sh
  lang-nudge.sh
  run-through-nudge.sh
  ntn-auth-nudge.sh
)

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

for f in "${adapter}" "${nudge_adapter}" "${guards[@]/#/${hooks_dir}/}" "${nudges[@]/#/${hooks_dir}/}"; do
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
nudge_prefix=$(shell_cmd "${nudge_adapter}")

# op-reason の hook (SSH の中継を使うマシンだけ。op-reason.json の hook)。空なら足さない (前に足したものは掃除で外れる)
op_reason_state="${HOME}/.local/state/dotfiles/op-reason.json"
op_hook=""
if [[ -f ${op_reason_state} ]]; then
  op_hook=$(jq -r 'if (.hook | type) == "object" and .hook.enable == true then (.hook.command // "") else "" end' "${op_reason_state}" 2>/dev/null) || op_hook=""
fi
if [[ -n ${op_hook} && ! -x ${op_hook} ]]; then
  echo "op-reason の hook を登録しません: ${op_hook} がありません (先に home-manager switch を実行してください)" >&2
  op_hook=""
fi
cmd_op_hook=""
if [[ -n ${op_hook} ]]; then
  cmd_op_hook=$(shell_cmd "${op_hook}" --hook codex)
fi
# ask-reason の hook (ask-reason を入れるマシンだけ。ask-reason.json の hook)。enable は on か、command は dotfiles が置く hook の入口
# (on/off によらない)。登録しないときは足さない (前に足したもの (コマンドが <入口> hook codex) は掃除で外れる)
ask_reason_state="${HOME}/.local/state/dotfiles/ask-reason.json"
ask_on=false
ask_mine=""
if [[ -f ${ask_reason_state} ]]; then
  ask_on=$(jq -r '(.hook | type) == "object" and .hook.enable == true' "${ask_reason_state}" 2>/dev/null) || ask_on=false
  ask_mine=$(jq -r 'if (.hook | type) == "object" then (.hook.command // "") else "" end' "${ask_reason_state}" 2>/dev/null) || ask_mine=""
fi
ask_hook=""
if [[ ${ask_on} == true ]]; then
  if [[ -n ${ask_mine} && -x ${ask_mine} ]]; then
    ask_hook=${ask_mine}
  else
    echo "ask-reason の hook を登録しません (前に登録したものは外します): hook の入口 ${ask_mine:-(ask-reason.json に無い)} がありません (先に home-manager switch を実行してください)" >&2
  fi
fi
cmd_ask_hook=""
if [[ -n ${ask_hook} ]]; then
  cmd_ask_hook=$(shell_cmd "${ask_hook}" hook codex)
fi
# 前に足した ask-reason の hook のコマンド (`<入口> hook codex`。パスに空白などがあれば '<入口>' hook codex)。空なら何にも当てない
cmd_ask_mine=""
if [[ -n ${ask_mine} ]]; then
  cmd_ask_mine=$(shell_cmd "${ask_mine}" hook codex)
fi
# ask-reason の hook の組の matcher (Codex はシェルのコマンドを Bash の名で渡す) と timeout (秒。前は窓が答えを待つ 60 秒より長く、
# 後は窓を閉じるだけ)
# dotfiles-ref.LINT.IfChange(ask-reason-matcher)
ask_matcher=Bash
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/codex_hooks.rs:ask-reason-matcher)
# dotfiles-ref.LINT.IfChange(ask-reason-timeouts)
ask_pre_timeout=90
ask_post_timeout=30
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/ask_reason_hook.rs:timeouts)
cmd_docs=$(shell_cmd "${adapter}" "${hooks_dir}/docs-guard.sh")
cmd_xref=$(shell_cmd "${adapter}" "${hooks_dir}/xref-guard.sh")
cmd_gist=$(shell_cmd "${adapter}" "${hooks_dir}/gist-guard.sh")
cmd_iac=$(shell_cmd "${adapter}" "${hooks_dir}/install-iac-guard.sh")
cmd_nix=$(shell_cmd "${adapter}" "${hooks_dir}/nix-managed-guard.sh")
cmd_op=$(shell_cmd "${adapter}" "${hooks_dir}/op-reason-guard.sh")
cmd_vocab=$(shell_cmd "${adapter}" "${hooks_dir}/public-vocab-guard.sh")
cmd_lang=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/lang-nudge.sh")
cmd_pr_assignee=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/pr-assignee-nudge.sh")
cmd_video_offer=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/video-offer-nudge.sh")
cmd_run_through=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/run-through-nudge.sh")
cmd_ntn=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/ntn-auth-nudge.sh")

managed_entries=$(jq -n \
  --arg cmd_docs "${cmd_docs}" \
  --arg cmd_xref "${cmd_xref}" \
  --arg cmd_gist "${cmd_gist}" \
  --arg cmd_iac "${cmd_iac}" \
  --arg cmd_nix "${cmd_nix}" \
  --arg cmd_op "${cmd_op}" \
  --arg cmd_vocab "${cmd_vocab}" \
  --arg cmd_op_hook "${cmd_op_hook}" \
  --arg cmd_ask_hook "${cmd_ask_hook}" \
  --arg ask_matcher "${ask_matcher}" \
  --argjson ask_timeout "${ask_pre_timeout}" \
  --arg cmd_lang "${cmd_lang}" \
  --arg cmd_ntn "${cmd_ntn}" \
  '[
    {
      "matcher": "apply_patch|Write|Edit|MultiEdit|NotebookEdit|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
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
      "matcher": "apply_patch|Write|Edit|MultiEdit|NotebookEdit|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content|Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_nix}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_op}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_vocab}]
    }
  ]
  + (if $cmd_op_hook == "" then [] else [
    {
      "matcher": "Bash",
      "hooks": [{"type": "command", "command": $cmd_op_hook, "timeout": 10}]
    }
  ] end)
  + [
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_lang}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_ntn}]
    }
  ]
  + (if $cmd_ask_hook == "" then [] else [
    {
      "matcher": $ask_matcher,
      "hooks": [{"type": "command", "command": $cmd_ask_hook, "timeout": $ask_timeout}]
    }
  ] end)')

managed_post_entries=$(jq -n \
  --arg cmd_pr_assignee "${cmd_pr_assignee}" \
  --arg cmd_video_offer "${cmd_video_offer}" \
  --arg cmd_run_through "${cmd_run_through}" \
  --arg cmd_ntn "${cmd_ntn}" \
  --arg cmd_ask_hook "${cmd_ask_hook}" \
  --arg ask_matcher "${ask_matcher}" \
  --argjson ask_timeout "${ask_post_timeout}" \
  '[
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_pr_assignee}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command|apply_patch|Write|Edit",
      "hooks": [{"type": "command", "command": $cmd_video_offer}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_run_through}]
    },
    {
      "matcher": "Bash|shell|exec_command|shell_command",
      "hooks": [{"type": "command", "command": $cmd_ntn}]
    }
  ]
  + (if $cmd_ask_hook == "" then [] else [
    {
      "matcher": $ask_matcher,
      "hooks": [{"type": "command", "command": $cmd_ask_hook, "timeout": $ask_timeout}]
    }
  ] end)')

tmp=$(mktemp "${hooks_json}.XXXXXX")
trap 'rm -f "${tmp}"' EXIT

# 前に足した op-reason の hook のコマンド (`<パス>/op-reason --hook codex`。パスに空白などがあれば '<パス>/op-reason' --hook codex)
op_hook_re="(^|/)op-reason'? --hook codex\$"

# shellcheck disable=SC2016 # jq の式の $ は jq の変数
merge_filter='
  def is_mine: ((.command // "") | (. == $prefix or startswith($prefix + " ")
    or . == $nudge_prefix or startswith($nudge_prefix + " ") or test($op_hook_re)
    or ($cmd_ask_mine != "" and . == $cmd_ask_mine)));
  def kept($groups): [
    ($groups // [])[]
    | .hooks = [(.hooks // [])[] | select(is_mine | not)]
    | select((.hooks | length) > 0)
  ];
  .hooks = ((.hooks // {}) | if type == "object" then . else error("hooks must be object") end)
  | .hooks.PreToolUse = (kept(.hooks.PreToolUse) + $managed)
  | .hooks.PostToolUse = (kept(.hooks.PostToolUse) + $managed_post)
'

if [[ ${had_file} == 1 ]]; then
  if ! jq --arg prefix "${adapter_prefix}" --arg nudge_prefix "${nudge_prefix}" --arg op_hook_re "${op_hook_re}" \
    --arg cmd_ask_mine "${cmd_ask_mine}" \
    --argjson managed "${managed_entries}" --argjson managed_post "${managed_post_entries}" \
    "${merge_filter}" "${hooks_json}" >"${tmp}" 2>/dev/null; then
    echo "${hooks_json} の hooks.PreToolUse・hooks.PostToolUse の形が不正です。手で直してください。" >&2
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
  jq -n --argjson managed "${managed_entries}" --argjson managed_post "${managed_post_entries}" \
    '{hooks: {PreToolUse: $managed, PostToolUse: $managed_post}}' >"${tmp}"
fi

mv -f "${tmp}" "${hooks_json}"
echo "登録しました: ${hooks_json} の dotfiles フック ($(($(jq length <<<"${managed_entries}") + $(jq length <<<"${managed_post_entries}"))) 件)"
echo "足した・中身を変えた hook は、Codex の /hooks で信頼すると動きます。"
