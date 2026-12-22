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
# dotfiles が管理する 7 つの guard と念押しの hook は、トップレベルキーを dotfiles-* の名前空間に閉じ込めて
# 部分管理し、それ以外のキーと順序を一切変えない。以前 dotfiles が作った dotfiles-* キーで
# 現在の定義から外れたものは掃除する。
#
# 変更があるときだけ既存の hooks.json を hooks.json.bak.<YYYYMMDD-HHMMSS> へ退避してから
# 原子的に書き換える。JSON が壊れているときは上書きせずエラー終了する。
#
# ## 念押しの hook (nudge)
#
# Claude Code の PostToolUse・PreToolUse の念押し (pr-assignee-nudge.sh・video-offer-nudge.sh・lang-nudge.sh) を、
# agy-nudge-adapter.sh を挟んで PostToolUse に置く (キー dotfiles-pr-assignee-nudge・dotfiles-video-offer-nudge・dotfiles-lang-nudge)。
# agy の PostToolUse には文脈に文を差し込む口が無いので、アダプタは文を会話ごとの控えに書くだけにし、キー dotfiles-nudge-inject の
# PreInvocation (agy-nudge-adapter.sh --inject) が次のモデルの呼び出しの前に injectSteps の systemMessage で差し込む。
# lang-nudge.sh は Claude Code では PreToolUse だが、agy の PreToolUse にも差し込む口が無いので PostToolUse に置き (--event PreToolUse)、
# コマンドを打った後の知らせになる。run-through-nudge.sh (superpowers の skill を読んだ直後) は、agy に Skill tool が無いので、
# skill の SKILL.md を読む read_file・view_file に置く (キー dotfiles-run-through-nudge。アダプタが ~/.gemini/config/skills/<名前>/SKILL.md を
# 読んだものを Skill に直す。superpowers の skill は home-manager が nix/pkgs/superpowers から張る)。ntn-auth-nudge.sh (素の ntn を打つ前と、
# 出力に ntn の認証の失敗が出た後) は、キー dotfiles-ntn-auth-nudge の PostToolUse (run_command) に 2 件置く: 打つ前の知らせは lang と同じく
# --event PreToolUse を付けてコマンドを打った後の知らせにし、もう 1 件は出力を読む (agy は 0 以外で終わったコマンドも PostToolUse に渡し、
# 出力の失敗は error に来るので、Claude Code の PostToolUseFailure に当たる event は要らない)。
#
# ## op-reason の SSH の理由の hook (op-reason --hook agy。0.10.0 から)
#
# SSH の中継を使うマシン (home-manager が ~/.local/state/dotfiles/op-reason.json の hook に書く) だけ、キー dotfiles-op-reason に
# matcher run_command の `<op-reason> --hook agy` (timeout 10) を置く。理由の無いコマンドの頭に agy のコマンドの要約 (toolSummary) を
# 理由として付け、ssh が見えるコマンドに理由が無ければ止め、hc exec に --env で理由を渡す (~/.config/op-reason/hook.json の
# forward)。<op-reason> は op-reason.json の hook.command (profile の bin の op-reason)。ほかのマシンでは置かない (上の掃除で外れる)。
# agy は hook をキーの名前の順に流し、止めた呼び出しでは後ろの hook を呼ばない。dotfiles-op-reason は dotfiles-op-reason-guard と
# dotfiles-xref-guard より前に流れる (agy が書き換えたコマンドを後ろの hook に渡すなら、それらが読む。頭に足すのは export の 1 文だけで、
# 引用符の中の要約は guard が読まないので、判定は変わらない)。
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
adapter="${hooks_dir}/agy-pretool-adapter.sh"
nudge_adapter="${hooks_dir}/agy-nudge-adapter.sh"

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
cmd_vocab=$(shell_cmd "${adapter}" "${hooks_dir}/public-vocab-guard.sh")
cmd_pr_assignee=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/pr-assignee-nudge.sh")
cmd_video_offer=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/video-offer-nudge.sh")
cmd_lang=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/lang-nudge.sh" --event PreToolUse)
cmd_run_through=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/run-through-nudge.sh")
cmd_ntn_pre=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/ntn-auth-nudge.sh" --event PreToolUse)
cmd_ntn_post=$(shell_cmd "${nudge_adapter}" "${hooks_dir}/ntn-auth-nudge.sh")
cmd_inject=$(shell_cmd "${nudge_adapter}" --inject)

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

managed_json=$(jq -n \
  --arg cmd_docs "${cmd_docs}" \
  --arg cmd_xref "${cmd_xref}" \
  --arg cmd_gist "${cmd_gist}" \
  --arg cmd_iac "${cmd_iac}" \
  --arg cmd_nix "${cmd_nix}" \
  --arg cmd_op "${cmd_op}" \
  --arg cmd_vocab "${cmd_vocab}" \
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
  --arg cmd_pr_assignee "${cmd_pr_assignee}" \
  --arg cmd_video_offer "${cmd_video_offer}" \
  --arg cmd_lang "${cmd_lang}" \
  --arg cmd_run_through "${cmd_run_through}" \
  --arg cmd_ntn_pre "${cmd_ntn_pre}" \
  --arg cmd_ntn_post "${cmd_ntn_post}" \
  --arg cmd_inject "${cmd_inject}" \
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
    },
    "dotfiles-public-vocab-guard": {
      "PreToolUse": [
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_vocab}]
        }
      ]
    },
    "dotfiles-pr-assignee-nudge": {
      "PostToolUse": [
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_pr_assignee}]
        }
      ]
    },
    "dotfiles-video-offer-nudge": {
      "PostToolUse": [
        {
          "matcher": "run_command|write_to_file",
          "hooks": [{"type": "command", "command": $cmd_video_offer}]
        }
      ]
    },
    "dotfiles-lang-nudge": {
      "PostToolUse": [
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_lang}]
        }
      ]
    },
    "dotfiles-run-through-nudge": {
      "PostToolUse": [
        {
          "matcher": "read_file|view_file",
          "hooks": [{"type": "command", "command": $cmd_run_through}]
        }
      ]
    },
    "dotfiles-ntn-auth-nudge": {
      "PostToolUse": [
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_ntn_pre}]
        },
        {
          "matcher": "run_command",
          "hooks": [{"type": "command", "command": $cmd_ntn_post}]
        }
      ]
    },
    "dotfiles-nudge-inject": {
      "PreInvocation": [
        {"type": "command", "command": $cmd_inject}
      ]
    },
    ($compact_guard_key): {
      "PreInvocation": [
        {"type": "command", "command": $cmd_compact_pre, "timeout": $compact_guard_timeout}
      ],
      "Stop": [
        {"type": "command", "command": $cmd_compact_stop, "timeout": $compact_guard_timeout}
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
