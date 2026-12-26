#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の guard フック・念押しの hook (nudge)・op-reason の SSH の理由の hook・ask-reason の hook を
# ~/.gemini/config/hooks.json の dotfiles-* キーへ登録する。
#
# tool: agy (dotfiles.agy.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。dotfiles.agy.enable が
#   off のホストでは setup.sh がこの手順を飛ばす。
#
# ## なぜ部分管理するか
#
# ~/.gemini/config/hooks.json にはユーザー自身や拡張機能が追加した hook も置かれる。
# dotfiles の hook は、トップレベルキーを dotfiles-* の名前空間に閉じ込めて部分管理し、それ以外のキーと順序を一切変えない。以前 dotfiles が
# 作った dotfiles-* キーで現在の定義から外れたもの (1 本ずつ登録した前の版の形も) は掃除する。
#
# 変更があるときだけ既存の hooks.json を hooks.json.bak.<YYYYMMDD-HHMMSS> へ退避してから
# 原子的に書き換える。JSON が壊れているときは上書きせずエラー終了する。
#
# ## guard と念押しの hook (キー dotfiles-hooks)
#
# agy は合う hook を 1 本ずつ順に起こすので、1 本ずつ登録すると、コマンドを 1 回打つたびに hook の数だけ待つ (dotfiles-private の ADR 176)。
# event ごとに 1 件だけ登録し、入口 bash-hooks.sh (`bash-hooks.sh <event> agy`) が入力を 1 回だけ直し、道具に合う hook を並べて流す。どの道具で
# どの hook を流すかは入口の隣の agy-hooks.sh が持ち、ここの matcher はその道具を全部並べる。
#
#   PreToolUse     7 つの guard (docs・gist・install-iac・nix-managed・op-reason・public-vocab・xref)
#   PostToolUse    念押し (pr-assignee・video-offer・lang・run-through・ntn-auth)。agy の PostToolUse には文脈に文を差し込む口が無いので、
#                  会話ごとの控えに書くだけにする
#   PreInvocation  控えを、次のモデルの呼び出しの前に injectSteps の systemMessage で差し込む
#
# timeout は、入口が hook 1 本を切る時間 (dotfiles_hook_limit) より長くする (agy の既定は 30 秒で、切れると guard が全部外れて通る)。
#
# キーの名前の順で dotfiles-ask-reason より後、dotfiles-op-reason より前に流れる。guard は、op-reason の hook が頭に理由の export を足す前の
# コマンドを見る (nix-managed-guard は引用符の中の字も読むので、足した要約の字で誤って止めうる)。
#
# ## op-reason の SSH の理由の hook (op-reason --hook agy。0.10.0 から)
#
# SSH の中継を使うマシン (home-manager が ~/.local/state/dotfiles/op-reason.json の hook に書く) だけ、キー dotfiles-op-reason に
# matcher run_command の `<op-reason> --hook agy` (timeout 10) を置く。理由の無いコマンドの頭に agy のコマンドの要約 (toolSummary) を
# 理由として付け、ssh が見えるコマンドに理由が無ければ止め、hc exec に --env で理由を渡す (~/.config/op-reason/hook.json の
# forward)。<op-reason> は op-reason.json の hook.command (profile の bin の op-reason)。ほかのマシンでは置かない (上の掃除で外れる)。
# agy は hook をキーの名前の順に流し、止めた呼び出しでは後ろの hook を呼ばない。dotfiles-op-reason は dotfiles-hooks の後ろに流れるので、
# guard が止めたコマンドでは流れない。
#
# ## ask-reason の hook (ask-reason hook agy)
#
# ask-reason を入れるマシン (home-manager が ~/.local/state/dotfiles/ask-reason.json の hook.enable に書く) だけ、キー dotfiles-ask-reason に
# matcher run_command の `<ask-reason> hook agy` を PreToolUse (timeout 90) と PostToolUse (timeout 30) に置く。Pre は規則に当たる
# コマンドの前に理由の窓を出し (待つ規則なら「続ける」を待つ。理由が無ければ断る。agy のコマンドの要約 (toolSummary) を理由にできる)、
# Post は窓を閉じる。timeout は答えを待つ 60 秒より長くする (ask-reason の README の「Hooks」)。<ask-reason> は ask-reason.json の
# hook.command (世代に属さない hook の入口。ask-reason が無ければ何も答えずに 0 で終わる)。ほかのマシンでは置かない (上の掃除で外れる)。キーの名前の順で、dotfiles の guard と
# dotfiles-op-reason より前に流れる: ask-reason は、op-reason の hook が頭に理由の export を足す前のコマンドを見る (ask-reason は、
# 「続ける」の後に同じコマンドが OPREASON_ の変数だけを頭に足して打ち直されたら、前の窓を引き継ぐ。その照合は書き換える前の
# コマンドを先に見た前提で組まれている。ask-reason の README の「Hooks」)。後ろの guard が止めたコマンドにも窓は出る (Post が来ないので、
# 窓はエージェントが終わるか 10 分で閉じる)。

set -eu -o pipefail

hooks_json="${HOME}/.gemini/config/hooks.json"
hooks_dir="${HOME}/.gemini/antigravity-cli/hooks"
entry="${hooks_dir}/bash-hooks.sh"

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

for f in "${entry}" "${hooks_dir}/agy-hooks.sh" "${guards[@]/#/${hooks_dir}/}" "${nudges[@]/#/${hooks_dir}/}"; do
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

cmd_entry=$(shell_cmd "${entry}")
# 入口が流す道具 (agy-hooks.sh の表と同じ) と、登録の timeout (秒。scripts/bootstrap-claude-hook.sh の entry_timeout と同じ)
pre_matcher='run_command|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content|mcp_.*[Gg]ist.*|.*gist.*'
post_matcher='run_command|write_file|write_to_file|read_file|view_file'
entry_timeout=600

# op-reason の hook (SSH の中継を使うマシンだけ。op-reason.json の hook)。空なら置かない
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
  cmd_op_hook=$(shell_cmd "${op_hook}" --hook agy)
fi

# ask-reason の hook (ask-reason を入れるマシンだけ。ask-reason.json の hook)。enable は on か、command は dotfiles が置く hook の入口
# (on/off によらない)。登録しないときは置かない (前に置いたものは掃除で外れる)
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
  cmd_ask_hook=$(shell_cmd "${ask_hook}" hook agy)
fi
# ask-reason の hook のキー (dotfiles-* の名前空間。キーの名前の順で、dotfiles の guard と dotfiles-op-reason より前に流れる)・matcher と
# timeout (秒。前は窓が答えを待つ 60 秒より長く、後は窓を閉じるだけ)
# dotfiles-ref.LINT.IfChange(ask-reason-key)
ask_key=dotfiles-ask-reason
ask_matcher=run_command
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/agy_hooks.rs:ask-reason-key)
# dotfiles-ref.LINT.IfChange(ask-reason-timeouts)
ask_pre_timeout=90
ask_post_timeout=30
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/ask_reason_hook.rs:timeouts)
# dotfiles-ref.LINT.IfChange(compact-guard-key)
compact_guard_key=dotfiles-compact-guard
compact_guard_timeout=10
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/agy_hooks.rs:compact-guard-key)
cmd_compact_pre="pjp hub compact-guard pre-invocation"
cmd_compact_stop="pjp hub compact-guard stop"
# dotfiles-ref.LINT.IfChange(child-watch-key)
child_watch_key=dotfiles-child-watch
child_watch_timeout=10
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/agy_hooks.rs:child-watch-key)
cmd_child_watch_stop="pjp hub child-watch stop"

managed_json=$(jq -n \
  --arg cmd_entry "${cmd_entry}" \
  --arg pre_matcher "${pre_matcher}" \
  --arg post_matcher "${post_matcher}" \
  --argjson entry_timeout "${entry_timeout}" \
  --arg cmd_op_hook "${cmd_op_hook}" \
  --arg cmd_ask_hook "${cmd_ask_hook}" \
  --arg ask_key "${ask_key}" \
  --arg ask_matcher "${ask_matcher}" \
  --argjson ask_pre_timeout "${ask_pre_timeout}" \
  --argjson ask_post_timeout "${ask_post_timeout}" \
  --arg compact_guard_key "${compact_guard_key}" \
  --argjson compact_guard_timeout "${compact_guard_timeout}" \
  --arg cmd_compact_pre "${cmd_compact_pre}" \
  --arg cmd_compact_stop "${cmd_compact_stop}" \
  --arg child_watch_key "${child_watch_key}" \
  --argjson child_watch_timeout "${child_watch_timeout}" \
  --arg cmd_child_watch_stop "${cmd_child_watch_stop}" \
  '{
    "dotfiles-hooks": {
      "PreToolUse": [
        {
          "matcher": $pre_matcher,
          "hooks": [{"type": "command", "command": ($cmd_entry + " PreToolUse agy"), "timeout": $entry_timeout}]
        }
      ],
      "PostToolUse": [
        {
          "matcher": $post_matcher,
          "hooks": [{"type": "command", "command": ($cmd_entry + " PostToolUse agy"), "timeout": $entry_timeout}]
        }
      ],
      "PreInvocation": [
        {"type": "command", "command": ($cmd_entry + " PreInvocation agy")}
      ]
    },
    ($compact_guard_key): {
      "PreInvocation": [
        {"type": "command", "command": $cmd_compact_pre, "timeout": $compact_guard_timeout}
      ],
      "Stop": [
        {"type": "command", "command": $cmd_compact_stop, "timeout": $compact_guard_timeout}
      ]
    },
    ($child_watch_key): {
      "Stop": [
        {"type": "command", "command": $cmd_child_watch_stop, "timeout": $child_watch_timeout}
      ]
    }
  }
  + (if $cmd_op_hook == "" then {} else {
    "dotfiles-op-reason": {
      "PreToolUse": [
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_op_hook, "timeout": 10}]
        }
      ]
    }
  } end)
  + (if $cmd_ask_hook == "" then {} else {
    ($ask_key): {
      "PreToolUse": [
        {
          "matcher": $ask_matcher,
          "hooks": [{"type": "command", "command": $cmd_ask_hook, "timeout": $ask_pre_timeout}]
        }
      ],
      "PostToolUse": [
        {
          "matcher": $ask_matcher,
          "hooks": [{"type": "command", "command": $cmd_ask_hook, "timeout": $ask_post_timeout}]
        }
      ]
    }
  } end)')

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
echo "登録しました: ${hooks_json} の dotfiles-* フック ($(jq length <<<"${managed_json}") 件)"
