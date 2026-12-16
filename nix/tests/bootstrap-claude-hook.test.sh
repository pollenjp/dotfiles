#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-claude-hook.sh の振る舞いを、使い捨ての HOME で確かめる。
#
#   bash nix/tests/bootstrap-claude-hook.test.sh [<bootstrap-claude-hook.sh のパス>]
#
# flake の checks (bootstrap-claude-hook-test) が Nix のサンドボックスで流す。使うのは
# bash・jq・coreutils だけ。配置済みの hook は空の実行ファイルで代える。
#
# ## 確かめること
#
#   - PreToolUse の 11 件 (ガード / Bash の ssh-agent-notice / Bash の xref-guard / Write・Edit・MultiEdit・NotebookEdit の
#     docs-guard / Bash の op-reason-guard / Bash と mcp__.*[Gg]ist.* の gist-guard / Bash の install-iac-guard /
#     Bash の lang-nudge / Bash の public-vocab-guard / Bash の ntn-auth-nudge)、PostToolUse の 7 件 (Bash + if / Write / Skill /
#     Bash の ssh-agent-notice / Bash + if の pr-assignee-nudge / Bash の op-reason-guard / Bash の ntn-auth-nudge)、
#     PostToolUseFailure の 4 件 (Bash の ssh-agent-notice / Bash + if の pr-assignee-nudge / Bash の op-reason-guard /
#     Bash の ntn-auth-nudge)、Stop の 1 件 (footer-links-archive。matcher を付けず、async を true に
#     する) を登録する
#   - 2 回目は何も変えない (setup --update のたびに流れる)
#   - 他の道具の hook (matcher Skill のもの・Stop のものも) と settings.json の他のキーを残す
#   - 古い形 (ガードだけ登録済み) には残りを足し、ガードは足さない
#   - 前の形には、足りない分だけを足す (下の「新」は install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつと ntn-auth-nudge の 3 件)
#     - 11 つ前の形 (ガードと解説動画の 2 件が登録済み): Skill の 1 件・ssh-agent-notice の 3 件・xref-guard の 1 件・
#       docs-guard の 1 件・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・新
#     - 10 つ前の形 (ガード・解説動画の 2 件・Skill の 1 件が登録済み): ssh-agent-notice の 3 件・xref-guard の 1 件・
#       docs-guard の 1 件・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・新
#     - 9 つ前の形 (ssh-agent-notice の 3 件まで登録済み): xref-guard の 1 件・docs-guard の 1 件・pr-assignee-nudge の
#       2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・新
#     - 8 つ前の形 (xref-guard まで登録済み): docs-guard の 1 件・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・
#       gist-guard の 2 件・Stop の 1 件・新
#     - 7 つ前の形 (docs-guard まで登録済み): pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・
#       Stop の 1 件・新
#     - 6 つ前の形 (pr-assignee-nudge まで登録済み): op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・新
#     - 5 つ前の形 (op-reason-guard まで登録済み): gist-guard の 2 件・Stop の 1 件・新
#     - 4 つ前の形 (gist-guard まで登録済み): Stop の 1 件・新
#     - 3 つ前の形 (footer-links-archive まで登録済み): 新だけ
#     - 2 つ前の形 (lang-nudge まで登録済み): public-vocab-guard の 1 件・ntn-auth-nudge の 3 件だけ
#     - 1 つ前の形 (public-vocab-guard まで登録済み): ntn-auth-nudge の 3 件だけ
#     前の形の登録は、どの形でも event ごとの先頭にそのまま残す
#   - hook が配置されていない (前の世代で install-iac-guard.sh・lang-nudge.sh・public-vocab-guard.sh が無いときも)・settings.json が
#     壊れているときは止まり、ファイルを変えない
#   - op-reason の SSH の理由の hook: ~/.local/state/dotfiles/op-reason.json の hook.enable が true なら、PreToolUse の matcher Bash に
#     exec form の {type: command, command: <hook.command>, args: [--hook, claude], timeout: 10} を 1 件足す (2 回目は無変更)。
#     op-reason.json が無い・hook.enable が false なら足さない。前に足した op-reason の hook (別のパス・別の timeout も) は今の形に
#     差し替え、hook.enable が false になれば外す (同じ組のほかの hook は残し、外して空になった組は消す)。hook.command が
#     無ければ足さずに知らせる (exit 0)
#   - ask-reason の hook: ~/.local/state/dotfiles/ask-reason.json の hook.enable が true なら、exec form の {type: command,
#     command: <hook.command>, args: [hook, claude]} を、PreToolUse (timeout 90・onFailure block)・PostToolUse・PostToolUseFailure
#     (timeout 30) の matcher Bash に 1 件ずつ、event の末尾の組として足す (2 回目は無変更)。op-reason の hook と並べて置ける。
#     ask-reason.json が無い・hook.enable が false なら足さない。on のときは ask-reason の hook (別のパス・別の timeout・onFailure の
#     無いもの・手で登録した command が ask-reason だけのものも) を今の形に差し替える。hook.enable が false になれば、command が
#     hook.command のもの (dotfiles が置いた 3 件) だけを外し、手で登録した ask-reason の hook は残す (同じ組のほかの hook は残し、
#     外して空になった組は消す)。on で hook.command が無ければ足さずに知らせ、ask-reason の hook を外す (exit 0。onFailure block の
#     hook を残すと全部の Bash が止まる)

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-claude-hook.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-claude-hook-test.XXXXXX")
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

# new_home <名前> <settings.json の中身 (空なら作らない)> <置く hook>
#   置く hook: yes = 14 とも / old = install-iac-guard.sh・lang-nudge.sh・public-vocab-guard.sh の無い前の世代 / no = 置かない
new_home() {
  local h="${work}/$1" hooks=()
  mkdir -p "${h}/.claude/hooks"
  case $3 in
    yes) hooks=(nix-managed-guard.sh video-offer-nudge.sh run-through-nudge.sh ssh-agent-notice.sh xref-guard.sh docs-guard.sh pr-assignee-nudge.sh op-reason-guard.sh gist-guard.sh footer-links-archive.sh install-iac-guard.sh lang-nudge.sh public-vocab-guard.sh ntn-auth-nudge.sh) ;;
    old) hooks=(nix-managed-guard.sh video-offer-nudge.sh run-through-nudge.sh ssh-agent-notice.sh xref-guard.sh docs-guard.sh pr-assignee-nudge.sh op-reason-guard.sh gist-guard.sh footer-links-archive.sh) ;;
  esac
  for f in "${hooks[@]}"; do
    printf '#!/bin/sh\n' >"${h}/.claude/hooks/${f}"
    chmod +x "${h}/.claude/hooks/${f}"
  done
  if [[ -n $2 ]]; then
    printf '%s' "$2" >"${h}/.claude/settings.json"
  fi
  printf '%s' "${h}"
}
run() {
  HOME="$1" bash "${script}" >"$1/out" 2>"$1/err"
  echo $? >"$1/rc"
}

echo "== bootstrap-claude-hook.sh"

# notice_registered <settings.json> <ssh-agent-notice.sh のパス>: ssh-agent-notice の 3 件 (if なし) が 1 件ずつあるか
notice_registered() {
  local ev
  for ev in PreToolUse PostToolUse PostToolUseFailure; do
    [[ $(jq --arg ev "${ev}" --arg c "$2" '[.hooks[$ev] // [] | .[] | select(.matcher == "Bash") | .hooks[] | select(.command == $c and (has("if") | not))] | length' "$1") == 1 ]] || return 1
  done
}
# xref_registered <settings.json> <xref-guard.sh のパス>: xref-guard の 1 件 (PreToolUse・Bash・if なし) だけがあるか
xref_registered() {
  [[ $(jq --arg c "$2" '[.hooks[] | .[] | .hooks[] | select(.command == $c)] | length' "$1") == 1 ]] \
    && [[ $(jq --arg c "$2" '[.hooks.PreToolUse // [] | .[] | select(.matcher == "Bash") | .hooks[] | select(.command == $c and (has("if") | not))] | length' "$1") == 1 ]]
}
# docs_registered <settings.json> <docs-guard.sh のパス>: docs-guard の 1 件 (PreToolUse・Write|Edit|MultiEdit|NotebookEdit・if なし) だけがあるか
docs_registered() {
  [[ $(jq --arg c "$2" '[.hooks[] | .[] | .hooks[] | select(.command == $c)] | length' "$1") == 1 ]] \
    && [[ $(jq --arg c "$2" '[.hooks.PreToolUse // [] | .[] | select(.matcher == "Write|Edit|MultiEdit|NotebookEdit") | .hooks[] | select(.command == $c and (has("if") | not))] | length' "$1") == 1 ]]
}
# assignee_registered <settings.json> <pr-assignee-nudge.sh のパス>: pr-assignee-nudge の 2 件 (PostToolUse・
# PostToolUseFailure の Bash + if "Bash(gh pr create *)") だけがあるか
assignee_registered() {
  local ev
  [[ $(jq --arg c "$2" '[.hooks[] | .[] | .hooks[] | select(.command == $c)] | length' "$1") == 2 ]] || return 1
  for ev in PostToolUse PostToolUseFailure; do
    [[ $(jq --arg ev "${ev}" --arg c "$2" '[.hooks[$ev] // [] | .[] | select(.matcher == "Bash") | .hooks[] | select(.command == $c and .["if"] == "Bash(gh pr create *)")] | length' "$1") == 1 ]] || return 1
  done
}
# op_registered <settings.json> <op-reason-guard.sh のパス>: op-reason-guard の 3 件 (PreToolUse・PostToolUse・
# PostToolUseFailure の Bash・if なし) だけがあるか
op_registered() {
  local ev
  [[ $(jq --arg c "$2" '[.hooks[] | .[] | .hooks[] | select(.command == $c)] | length' "$1") == 3 ]] || return 1
  for ev in PreToolUse PostToolUse PostToolUseFailure; do
    [[ $(jq --arg ev "${ev}" --arg c "$2" '[.hooks[$ev] // [] | .[] | select(.matcher == "Bash") | .hooks[] | select(.command == $c and (has("if") | not))] | length' "$1") == 1 ]] || return 1
  done
}
# gist_registered <settings.json> <gist-guard.sh のパス>: gist-guard の 2 件 (PreToolUse の Bash と mcp__.*[Gg]ist.*・
# if なし) だけがあるか
gist_registered() {
  local m
  [[ $(jq --arg c "$2" '[.hooks[] | .[] | .hooks[] | select(.command == $c)] | length' "$1") == 2 ]] || return 1
  for m in Bash 'mcp__.*[Gg]ist.*'; do
    [[ $(jq --arg m "${m}" --arg c "$2" '[.hooks.PreToolUse // [] | .[] | select(.matcher == $m) | .hooks[] | select(.command == $c and (has("if") | not))] | length' "$1") == 1 ]] || return 1
  done
}
# stop_registered <settings.json> <footer-links-archive.sh のパス>: footer-links-archive の 1 件 (Stop・matcher なし・
# async true・if なし) だけがあるか
stop_registered() {
  [[ $(jq --arg c "$2" '[.hooks[] | .[] | .hooks[] | select(.command == $c)] | length' "$1") == 1 ]] \
    && [[ $(jq --arg c "$2" '[.hooks.Stop // [] | .[] | select(has("matcher") | not) | .hooks[] | select(.command == $c and .async == true and (has("if") | not))] | length' "$1") == 1 ]]
}
# pre_bash_registered <settings.json> <hook のパス>: その hook の 1 件 (PreToolUse・Bash・if なし) だけがあるか
pre_bash_registered() {
  [[ $(jq --arg c "$2" '[.hooks[] | .[] | .hooks[] | select(.command == $c)] | length' "$1") == 1 ]] \
    && [[ $(jq --arg c "$2" '[.hooks.PreToolUse // [] | .[] | select(.matcher == "Bash") | .hooks[] | select(.command == $c and (has("if") | not))] | length' "$1") == 1 ]]
}
# ntn_registered <settings.json> <ntn-auth-nudge.sh のパス>: ntn-auth-nudge の 3 件 (PreToolUse・PostToolUse・PostToolUseFailure の
# Bash・if なし) だけがあるか
ntn_registered() {
  local ev
  [[ $(jq --arg c "$2" '[.hooks[] | .[] | .hooks[] | select(.command == $c)] | length' "$1") == 3 ]] || return 1
  for ev in PreToolUse PostToolUse PostToolUseFailure; do
    [[ $(jq --arg ev "${ev}" --arg c "$2" '[.hooks[$ev] // [] | .[] | select(.matcher == "Bash") | .hooks[] | select(.command == $c and (has("if") | not))] | length' "$1") == 1 ]] || return 1
  done
}
# kept <settings.json> <前の settings.json>: 前の形の登録が、event ごとの先頭にそのまま残っているか
kept() {
  jq -e --slurpfile before "$2" '
    .hooks as $now
    | $before[0].hooks | to_entries | all(.value as $v | $now[.key][0:($v | length)] == $v)
  ' "$1" >/dev/null
}

# 1. 空の settings.json → 23 件登録 (PreToolUse の 11 件・PostToolUse の 7 件・PostToolUseFailure の 4 件・Stop の 1 件)
h=$(new_home t1 '{}' yes)
run "${h}"
nudge="${h}/.claude/hooks/video-offer-nudge.sh"
guard="${h}/.claude/hooks/nix-managed-guard.sh"
run_through="${h}/.claude/hooks/run-through-nudge.sh"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq --arg c "${guard}" '[.hooks.PreToolUse[] | select(.matcher == "Edit|Write|NotebookEdit|Bash") | .hooks[] | select(.command == $c)] | length' "${h}/.claude/settings.json") == 1 ]] \
  && [[ $(jq --arg c "${nudge}" '[.hooks.PostToolUse[] | select(.matcher == "Bash") | .hooks[] | select(.command == $c and .["if"] == "Bash(gh pr create *)")] | length' "${h}/.claude/settings.json") == 1 ]] \
  && [[ $(jq --arg c "${nudge}" '[.hooks.PostToolUse[] | select(.matcher == "Write") | .hooks[] | select(.command == $c and (has("if") | not))] | length' "${h}/.claude/settings.json") == 1 ]] \
  && [[ $(jq --arg c "${run_through}" '[.hooks.PostToolUse[] | select(.matcher == "Skill") | .hooks[] | select(.command == $c and (has("if") | not))] | length' "${h}/.claude/settings.json") == 1 ]] \
  && notice_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/ssh-agent-notice.sh" \
  && xref_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/xref-guard.sh" \
  && docs_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/docs-guard.sh" \
  && assignee_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/pr-assignee-nudge.sh" \
  && op_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/op-reason-guard.sh" \
  && gist_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/gist-guard.sh" \
  && stop_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${h}/.claude/settings.json" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${h}/.claude/settings.json") == 23 ]]; then
  ok "空の settings.json に、PreToolUse の 11 件・PostToolUse の 7 件・PostToolUseFailure の 4 件・Stop の 1 件を登録する"
else
  ng "空の settings.json に、PreToolUse の 11 件・PostToolUse の 7 件・PostToolUseFailure の 4 件・Stop の 1 件を登録する" "rc=$(cat "${h}/rc") $(cat "${h}/.claude/settings.json" 2>/dev/null) $(cat "${h}/err")"
fi

# 2. 2 回目は何も変えない
cp "${h}/.claude/settings.json" "${work}/t1-first.json"
run "${h}"
if [[ $(cat "${h}/rc") == 0 ]] && cmp -s "${h}/.claude/settings.json" "${work}/t1-first.json"; then
  ok "2 回目は settings.json を変えない"
else
  ng "2 回目は settings.json を変えない" "$(diff "${work}/t1-first.json" "${h}/.claude/settings.json")"
fi

# 3. 他の道具の hook (matcher Skill のものも) と他のキーを残す
other='{"model":"opus","env":{"A":"1"},"hooks":{"PostToolUse":[{"matcher":"*","hooks":[{"type":"command","command":"orca-hook"}]},{"matcher":"Skill","hooks":[{"type":"command","command":"orca-skill"}]}],"Stop":[{"hooks":[{"type":"command","command":"orca-stop"}]}]}}'
h=$(new_home t3 "${other}" yes)
run "${h}"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq -r '.model + "," + .env.A' "${h}/.claude/settings.json") == "opus,1" ]] \
  && [[ $(jq '[.hooks.PostToolUse[] | .hooks[] | select(.command == "orca-hook")] | length' "${h}/.claude/settings.json") == 1 ]] \
  && [[ $(jq '[.hooks.PostToolUse[] | select(.matcher == "Skill") | .hooks[] | select(.command == "orca-skill")] | length' "${h}/.claude/settings.json") == 1 ]] \
  && [[ $(jq '[.hooks.Stop[] | .hooks[] | select(.command == "orca-stop")] | length' "${h}/.claude/settings.json") == 1 ]] \
  && [[ $(jq '.hooks.Stop | length' "${h}/.claude/settings.json") == 2 ]] \
  && [[ $(jq -r '.hooks.Stop[0].hooks[0].command' "${h}/.claude/settings.json") == orca-stop ]] \
  && [[ $(jq '.hooks.PostToolUse | length' "${h}/.claude/settings.json") == 9 ]]; then
  ok "他の道具の hook (matcher Skill のもの・Stop のものも) と他のキーを残す"
else
  ng "他の道具の hook (matcher Skill のもの・Stop のものも) と他のキーを残す" "$(cat "${h}/.claude/settings.json")"
fi

# 4. ガードだけ登録済み (古い形) → 残りを足し、ガードは足さない
h=$(new_home t4 '' yes)
jq -n --arg c "${h}/.claude/hooks/nix-managed-guard.sh" \
  '{hooks: {PreToolUse: [{matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $c}]}]}}' \
  >"${h}/.claude/settings.json"
run "${h}"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '.hooks.PreToolUse | length' "${h}/.claude/settings.json") == 11 ]] \
  && [[ $(jq '.hooks.PostToolUse | length' "${h}/.claude/settings.json") == 7 ]] \
  && [[ $(jq '.hooks.PostToolUseFailure | length' "${h}/.claude/settings.json") == 4 ]] \
  && [[ $(jq '.hooks.Stop | length' "${h}/.claude/settings.json") == 1 ]]; then
  ok "ガードだけ登録済みなら残りを足し、ガードは足さない"
else
  ng "ガードだけ登録済みなら残りを足し、ガードは足さない" "$(cat "${h}/.claude/settings.json")"
fi

# 4b. ガードと解説動画の 2 件が登録済み (11 つ前の形) → Skill の 1 件・ssh-agent-notice の 3 件・xref-guard の 1 件・
#     docs-guard の 1 件・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・
#     install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足す
h=$(new_home t4b '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  '{hooks: {
    PreToolUse: [{matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]}],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]}
    ]
  }}' >"${h}/.claude/settings.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '.hooks.PreToolUse | length' "${s}") == 11 ]] \
  && [[ $(jq '.hooks.PostToolUse | length' "${s}") == 7 ]] \
  && [[ $(jq '[.hooks.PostToolUse[] | select(.matcher == "Bash")] | length' "${s}") == 5 ]] \
  && [[ $(jq '[.hooks.PostToolUse[] | select(.matcher == "Write")] | length' "${s}") == 1 ]] \
  && [[ $(jq --arg c "${h}/.claude/hooks/run-through-nudge.sh" '[.hooks.PostToolUse[] | select(.matcher == "Skill") | .hooks[] | select(.command == $c)] | length' "${s}") == 1 ]] \
  && notice_registered "${s}" "${h}/.claude/hooks/ssh-agent-notice.sh" \
  && xref_registered "${s}" "${h}/.claude/hooks/xref-guard.sh" \
  && docs_registered "${s}" "${h}/.claude/hooks/docs-guard.sh" \
  && assignee_registered "${s}" "${h}/.claude/hooks/pr-assignee-nudge.sh" \
  && op_registered "${s}" "${h}/.claude/hooks/op-reason-guard.sh" \
  && gist_registered "${s}" "${h}/.claude/hooks/gist-guard.sh" \
  && stop_registered "${s}" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]]; then
  ok "ガードと解説動画が登録済みなら Skill の 1 件・ssh-agent-notice の 3 件・xref-guard と docs-guard の 1 件ずつ・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "ガードと解説動画が登録済みなら Skill の 1 件・ssh-agent-notice の 3 件・xref-guard と docs-guard の 1 件ずつ・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4c. ガード・解説動画の 2 件・Skill の 1 件が登録済み (10 つ前の形) → ssh-agent-notice の 3 件・xref-guard の 1 件・
#     docs-guard の 1 件・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・
#     install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足す
h=$(new_home t4c '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  --arg r "${h}/.claude/hooks/run-through-nudge.sh" \
  '{hooks: {
    PreToolUse: [{matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]}],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]},
      {matcher: "Skill", hooks: [{type: "command", command: $r}]}
    ]
  }}' >"${h}/.claude/settings.json"
cp "${h}/.claude/settings.json" "${work}/t4c-before.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && notice_registered "${s}" "${h}/.claude/hooks/ssh-agent-notice.sh" \
  && xref_registered "${s}" "${h}/.claude/hooks/xref-guard.sh" \
  && docs_registered "${s}" "${h}/.claude/hooks/docs-guard.sh" \
  && assignee_registered "${s}" "${h}/.claude/hooks/pr-assignee-nudge.sh" \
  && op_registered "${s}" "${h}/.claude/hooks/op-reason-guard.sh" \
  && gist_registered "${s}" "${h}/.claude/hooks/gist-guard.sh" \
  && stop_registered "${s}" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && kept "${s}" "${work}/t4c-before.json"; then
  ok "ガード・解説動画・Skill が登録済みなら ssh-agent-notice の 3 件・xref-guard と docs-guard の 1 件ずつ・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "ガード・解説動画・Skill が登録済みなら ssh-agent-notice の 3 件・xref-guard と docs-guard の 1 件ずつ・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4d. ssh-agent-notice の 3 件まで登録済み (9 つ前の形) → xref-guard と docs-guard の 1 件ずつ・pr-assignee-nudge の 2 件・
#     op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足し、
#     前の 7 件は変えない
h=$(new_home t4d '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  --arg r "${h}/.claude/hooks/run-through-nudge.sh" --arg a "${h}/.claude/hooks/ssh-agent-notice.sh" \
  '{hooks: {
    PreToolUse: [
      {matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]}
    ],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]},
      {matcher: "Skill", hooks: [{type: "command", command: $r}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]}
    ],
    PostToolUseFailure: [{matcher: "Bash", hooks: [{type: "command", command: $a}]}]
  }}' >"${h}/.claude/settings.json"
cp "${h}/.claude/settings.json" "${work}/t4d-before.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && xref_registered "${s}" "${h}/.claude/hooks/xref-guard.sh" \
  && docs_registered "${s}" "${h}/.claude/hooks/docs-guard.sh" \
  && assignee_registered "${s}" "${h}/.claude/hooks/pr-assignee-nudge.sh" \
  && op_registered "${s}" "${h}/.claude/hooks/op-reason-guard.sh" \
  && gist_registered "${s}" "${h}/.claude/hooks/gist-guard.sh" \
  && stop_registered "${s}" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && kept "${s}" "${work}/t4d-before.json"; then
  ok "ssh-agent-notice まで登録済みなら xref-guard と docs-guard の 1 件ずつ・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "ssh-agent-notice まで登録済みなら xref-guard と docs-guard の 1 件ずつ・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4e. xref-guard まで登録済み (8 つ前の形) → docs-guard の 1 件・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・
#     gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足し、前の 8 件は変えない
h=$(new_home t4e '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  --arg r "${h}/.claude/hooks/run-through-nudge.sh" --arg a "${h}/.claude/hooks/ssh-agent-notice.sh" \
  --arg x "${h}/.claude/hooks/xref-guard.sh" \
  '{hooks: {
    PreToolUse: [
      {matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $x}]}
    ],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]},
      {matcher: "Skill", hooks: [{type: "command", command: $r}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]}
    ],
    PostToolUseFailure: [{matcher: "Bash", hooks: [{type: "command", command: $a}]}]
  }}' >"${h}/.claude/settings.json"
cp "${h}/.claude/settings.json" "${work}/t4e-before.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && docs_registered "${s}" "${h}/.claude/hooks/docs-guard.sh" \
  && assignee_registered "${s}" "${h}/.claude/hooks/pr-assignee-nudge.sh" \
  && op_registered "${s}" "${h}/.claude/hooks/op-reason-guard.sh" \
  && gist_registered "${s}" "${h}/.claude/hooks/gist-guard.sh" \
  && stop_registered "${s}" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && kept "${s}" "${work}/t4e-before.json"; then
  ok "xref-guard まで登録済みなら docs-guard の 1 件・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "xref-guard まで登録済みなら docs-guard の 1 件・pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4f. docs-guard まで登録済み (7 つ前の形) → pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・
#     Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足し、前の 9 件は変えない
h=$(new_home t4f '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  --arg r "${h}/.claude/hooks/run-through-nudge.sh" --arg a "${h}/.claude/hooks/ssh-agent-notice.sh" \
  --arg x "${h}/.claude/hooks/xref-guard.sh" --arg d "${h}/.claude/hooks/docs-guard.sh" \
  '{hooks: {
    PreToolUse: [
      {matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $x}]},
      {matcher: "Write|Edit|MultiEdit|NotebookEdit", hooks: [{type: "command", command: $d}]}
    ],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]},
      {matcher: "Skill", hooks: [{type: "command", command: $r}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]}
    ],
    PostToolUseFailure: [{matcher: "Bash", hooks: [{type: "command", command: $a}]}]
  }}' >"${h}/.claude/settings.json"
cp "${h}/.claude/settings.json" "${work}/t4f-before.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && assignee_registered "${s}" "${h}/.claude/hooks/pr-assignee-nudge.sh" \
  && op_registered "${s}" "${h}/.claude/hooks/op-reason-guard.sh" \
  && gist_registered "${s}" "${h}/.claude/hooks/gist-guard.sh" \
  && stop_registered "${s}" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && kept "${s}" "${work}/t4f-before.json"; then
  ok "docs-guard まで登録済みなら pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "docs-guard まで登録済みなら pr-assignee-nudge の 2 件・op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4g. pr-assignee-nudge まで登録済み (6 つ前の形) → op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・
#     install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足し、前の 11 件は変えない
h=$(new_home t4g '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  --arg r "${h}/.claude/hooks/run-through-nudge.sh" --arg a "${h}/.claude/hooks/ssh-agent-notice.sh" \
  --arg x "${h}/.claude/hooks/xref-guard.sh" --arg d "${h}/.claude/hooks/docs-guard.sh" \
  --arg p "${h}/.claude/hooks/pr-assignee-nudge.sh" \
  '{hooks: {
    PreToolUse: [
      {matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $x}]},
      {matcher: "Write|Edit|MultiEdit|NotebookEdit", hooks: [{type: "command", command: $d}]}
    ],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]},
      {matcher: "Skill", hooks: [{type: "command", command: $r}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $p, "if": "Bash(gh pr create *)"}]}
    ],
    PostToolUseFailure: [
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $p, "if": "Bash(gh pr create *)"}]}
    ]
  }}' >"${h}/.claude/settings.json"
cp "${h}/.claude/settings.json" "${work}/t4g-before.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && op_registered "${s}" "${h}/.claude/hooks/op-reason-guard.sh" \
  && gist_registered "${s}" "${h}/.claude/hooks/gist-guard.sh" \
  && stop_registered "${s}" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && kept "${s}" "${work}/t4g-before.json"; then
  ok "pr-assignee-nudge まで登録済みなら op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "pr-assignee-nudge まで登録済みなら op-reason-guard の 3 件・gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4h. op-reason-guard まで登録済み (5 つ前の形) → gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・
#     public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足し、前の 14 件は変えない
h=$(new_home t4h '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  --arg r "${h}/.claude/hooks/run-through-nudge.sh" --arg a "${h}/.claude/hooks/ssh-agent-notice.sh" \
  --arg x "${h}/.claude/hooks/xref-guard.sh" --arg d "${h}/.claude/hooks/docs-guard.sh" \
  --arg p "${h}/.claude/hooks/pr-assignee-nudge.sh" --arg o "${h}/.claude/hooks/op-reason-guard.sh" \
  '{hooks: {
    PreToolUse: [
      {matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $x}]},
      {matcher: "Write|Edit|MultiEdit|NotebookEdit", hooks: [{type: "command", command: $d}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]}
    ],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]},
      {matcher: "Skill", hooks: [{type: "command", command: $r}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $p, "if": "Bash(gh pr create *)"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]}
    ],
    PostToolUseFailure: [
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $p, "if": "Bash(gh pr create *)"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]}
    ]
  }}' >"${h}/.claude/settings.json"
cp "${h}/.claude/settings.json" "${work}/t4h-before.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && gist_registered "${s}" "${h}/.claude/hooks/gist-guard.sh" \
  && stop_registered "${s}" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && kept "${s}" "${work}/t4h-before.json"; then
  ok "op-reason-guard まで登録済みなら gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "op-reason-guard まで登録済みなら gist-guard の 2 件・Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4i. gist-guard まで登録済み (4 つ前の形) → Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足し、
#     前の 16 件は変えない
h=$(new_home t4i '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  --arg r "${h}/.claude/hooks/run-through-nudge.sh" --arg a "${h}/.claude/hooks/ssh-agent-notice.sh" \
  --arg x "${h}/.claude/hooks/xref-guard.sh" --arg d "${h}/.claude/hooks/docs-guard.sh" \
  --arg p "${h}/.claude/hooks/pr-assignee-nudge.sh" --arg o "${h}/.claude/hooks/op-reason-guard.sh" \
  --arg t "${h}/.claude/hooks/gist-guard.sh" \
  '{hooks: {
    PreToolUse: [
      {matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $x}]},
      {matcher: "Write|Edit|MultiEdit|NotebookEdit", hooks: [{type: "command", command: $d}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]},
      {matcher: "Bash", hooks: [{type: "command", command: $t}]},
      {matcher: "mcp__.*[Gg]ist.*", hooks: [{type: "command", command: $t}]}
    ],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]},
      {matcher: "Skill", hooks: [{type: "command", command: $r}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $p, "if": "Bash(gh pr create *)"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]}
    ],
    PostToolUseFailure: [
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $p, "if": "Bash(gh pr create *)"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]}
    ]
  }}' >"${h}/.claude/settings.json"
cp "${h}/.claude/settings.json" "${work}/t4i-before.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && stop_registered "${s}" "${h}/.claude/hooks/footer-links-archive.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && kept "${s}" "${work}/t4i-before.json"; then
  ok "gist-guard まで登録済みなら Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "gist-guard まで登録済みなら Stop の 1 件・install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4j. footer-links-archive まで登録済み (3 つ前の形) → install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけ足し、前の 17 件は
#     変えない
h=$(new_home t4j '' yes)
jq -n --arg g "${h}/.claude/hooks/nix-managed-guard.sh" --arg n "${h}/.claude/hooks/video-offer-nudge.sh" \
  --arg r "${h}/.claude/hooks/run-through-nudge.sh" --arg a "${h}/.claude/hooks/ssh-agent-notice.sh" \
  --arg x "${h}/.claude/hooks/xref-guard.sh" --arg d "${h}/.claude/hooks/docs-guard.sh" \
  --arg p "${h}/.claude/hooks/pr-assignee-nudge.sh" --arg o "${h}/.claude/hooks/op-reason-guard.sh" \
  --arg t "${h}/.claude/hooks/gist-guard.sh" --arg f "${h}/.claude/hooks/footer-links-archive.sh" \
  '{hooks: {
    PreToolUse: [
      {matcher: "Edit|Write|NotebookEdit|Bash", hooks: [{type: "command", command: $g}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $x}]},
      {matcher: "Write|Edit|MultiEdit|NotebookEdit", hooks: [{type: "command", command: $d}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]},
      {matcher: "Bash", hooks: [{type: "command", command: $t}]},
      {matcher: "mcp__.*[Gg]ist.*", hooks: [{type: "command", command: $t}]}
    ],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: $n, "if": "Bash(gh pr create *)"}]},
      {matcher: "Write", hooks: [{type: "command", command: $n}]},
      {matcher: "Skill", hooks: [{type: "command", command: $r}]},
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $p, "if": "Bash(gh pr create *)"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]}
    ],
    PostToolUseFailure: [
      {matcher: "Bash", hooks: [{type: "command", command: $a}]},
      {matcher: "Bash", hooks: [{type: "command", command: $p, "if": "Bash(gh pr create *)"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $o}]}
    ],
    Stop: [{hooks: [{type: "command", command: $f, async: true}]}]
  }}' >"${h}/.claude/settings.json"
cp "${h}/.claude/settings.json" "${work}/t4j-before.json"
run "${h}"
s="${h}/.claude/settings.json"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/install-iac-guard.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/lang-nudge.sh" \
  && pre_bash_registered "${s}" "${h}/.claude/hooks/public-vocab-guard.sh" \
  && ntn_registered "${s}" "${h}/.claude/hooks/ntn-auth-nudge.sh" \
  && kept "${s}" "${work}/t4j-before.json"; then
  ok "footer-links-archive まで登録済みなら install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す"
else
  ng "footer-links-archive まで登録済みなら install-iac-guard・lang-nudge・public-vocab-guard の 1 件ずつ・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4k. lang-nudge まで登録済み (2 つ前の形) → public-vocab-guard の 1 件・ntn-auth-nudge の 3 件だけ足し、前の 19 件は変えない
h=$(new_home t4k '{}' yes)
run "${h}"
s="${h}/.claude/settings.json"
v="${h}/.claude/hooks/public-vocab-guard.sh"
nn="${h}/.claude/hooks/ntn-auth-nudge.sh"
jq --arg v "${v}" --arg n "${nn}" '.hooks |= with_entries(.value |= map(select(any(.hooks[]; .command == $v or .command == $n) | not)))' \
  "${s}" >"${work}/t4k-before.json"
cp "${work}/t4k-before.json" "${s}"
run "${h}"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${work}/t4k-before.json") == 19 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && pre_bash_registered "${s}" "${v}" \
  && ntn_registered "${s}" "${nn}" \
  && kept "${s}" "${work}/t4k-before.json"; then
  ok "lang-nudge まで登録済みなら public-vocab-guard の 1 件・ntn-auth-nudge の 3 件だけを足す"
else
  ng "lang-nudge まで登録済みなら public-vocab-guard の 1 件・ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 4l. public-vocab-guard まで登録済み (1 つ前の形) → ntn-auth-nudge の 3 件だけ足し、前の 20 件は変えない
h=$(new_home t4l '{}' yes)
run "${h}"
s="${h}/.claude/settings.json"
nn="${h}/.claude/hooks/ntn-auth-nudge.sh"
jq --arg n "${nn}" '.hooks |= with_entries(.value |= map(select(any(.hooks[]; .command == $n) | not)))' "${s}" >"${work}/t4l-before.json"
cp "${work}/t4l-before.json" "${s}"
run "${h}"
if [[ $(cat "${h}/rc") == 0 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${work}/t4l-before.json") == 20 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 23 ]] \
  && ntn_registered "${s}" "${nn}" \
  && kept "${s}" "${work}/t4l-before.json"; then
  ok "public-vocab-guard まで登録済みなら ntn-auth-nudge の 3 件だけを足す"
else
  ng "public-vocab-guard まで登録済みなら ntn-auth-nudge の 3 件だけを足す" "rc=$(cat "${h}/rc") $(cat "${s}")"
fi

# 5. hook が配置されていない → 止まり、settings.json を変えない
h=$(new_home t5 '{}' no)
run "${h}"
if [[ $(cat "${h}/rc") != 0 ]] && [[ $(cat "${h}/.claude/settings.json") == '{}' ]] && grep -q 'home-manager switch' "${h}/err"; then
  ok "hook が無ければ止まり、switch を促す"
else
  ng "hook が無ければ止まり、switch を促す" "rc=$(cat "${h}/rc") err=$(cat "${h}/err")"
fi

# 5b. install-iac-guard.sh・lang-nudge.sh・public-vocab-guard.sh が配置されていない (前の世代の switch) → 止まり、settings.json を変えない
h=$(new_home t5b '{}' old)
run "${h}"
if [[ $(cat "${h}/rc") != 0 ]] && [[ $(cat "${h}/.claude/settings.json") == '{}' ]] \
  && grep -q 'install-iac-guard.sh' "${h}/err" && grep -q 'home-manager switch' "${h}/err"; then
  ok "前の世代 (install-iac-guard.sh・lang-nudge.sh・public-vocab-guard.sh が無い) でも止まり、switch を促す"
else
  ng "前の世代 (install-iac-guard.sh・lang-nudge.sh・public-vocab-guard.sh が無い) でも止まり、switch を促す" "rc=$(cat "${h}/rc") err=$(cat "${h}/err")"
fi

# 6. settings.json が壊れている → 止まり、ファイルを変えない
h=$(new_home t6 '{"hooks": ' yes)
run "${h}"
if [[ $(cat "${h}/rc") != 0 ]] && [[ $(cat "${h}/.claude/settings.json") == '{"hooks": ' ]]; then
  ok "壊れた settings.json では止まり、ファイルを変えない"
else
  ng "壊れた settings.json では止まり、ファイルを変えない" "rc=$(cat "${h}/rc")"
fi

# 7. op-reason の SSH の理由の hook (op-reason.json の hook.enable)
# op_state <HOME> <hook.enable> <hook.command>: op-reason.json を置く
op_state() {
  mkdir -p "$1/.local/state/dotfiles"
  jq -cn --argjson e "$2" --arg c "$3" \
    '{enable: true, exe: null, sshRelay: {enable: $e, mode: "per-call"}, hook: {enable: $e, command: (if $e then $c else null end)}}' \
    >"$1/.local/state/dotfiles/op-reason.json"
}
# op_hooks <settings.json>: op-reason の hook (command の名前が op-reason、args が --hook claude) を、組の matcher と一緒に並べる
op_hooks() {
  jq -c '[.hooks.PreToolUse // [] | .[] | (.matcher // "") as $m | .hooks[]? | select((.command | split("/") | last) == "op-reason" and .args == ["--hook", "claude"]) | {m: $m, h: .}]' "$1"
}
h=$(new_home t7 '{}' yes)
op="${h}/profile/bin/op-reason"
mkdir -p "${op%/*}"
printf '#!/bin/sh\n' >"${op}"
chmod +x "${op}"
op_state "${h}" true "${op}"
run "${h}"
s="${h}/.claude/settings.json"
want=$(jq -cn --arg c "${op}" '[{m: "Bash", h: {type: "command", command: $c, args: ["--hook", "claude"], timeout: 10}}]')
if [[ $(cat "${h}/rc") == 0 && $(op_hooks "${s}") == "${want}" ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 24 ]]; then
  ok "hook.enable が true なら、PreToolUse の Bash に op-reason --hook claude を exec form (timeout 10) で 1 件足す"
else
  ng "op-reason の hook を足す" "rc=$(cat "${h}/rc") $(op_hooks "${s}") err=$(cat "${h}/err")"
fi
cp "${s}" "${work}/t7-first.json"
run "${h}"
if [[ $(cat "${h}/rc") == 0 ]] && cmp -s "${s}" "${work}/t7-first.json"; then
  ok "op-reason の hook を足した後の 2 回目は settings.json を変えない"
else
  ng "op-reason の hook の冪等" "$(diff "${work}/t7-first.json" "${s}")"
fi

# 前に足した op-reason の hook (別のパス・別の timeout) と同じ組のほかの hook: op-reason の分は今の形に差し替わり、ほかの hook は残る
jq --arg c "/old/bin/op-reason" '.hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: "mine.sh"}, {type: "command", command: $c, args: ["--hook", "claude"], timeout: 5}]}]' \
  "${work}/t7-first.json" >"${s}"
run "${h}"
if [[ $(cat "${h}/rc") == 0 && $(op_hooks "${s}") == "${want}" ]] \
  && [[ $(jq '[.hooks.PreToolUse[] | .hooks[] | select(.command == "mine.sh")] | length' "${s}") == 1 ]]; then
  ok "前に足した op-reason の hook (別のパス・別の timeout) は今の形の 1 件に差し替わり、同じ組のほかの hook は残る"
else
  ng "op-reason の hook の差し替え" "$(op_hooks "${s}")"
fi

# hook.enable が false になれば外す (外して空になった組は消す。ほかの登録は残る)
op_state "${h}" false ""
run "${h}"
if [[ $(cat "${h}/rc") == 0 && $(op_hooks "${s}") == '[]' ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 24 ]] \
  && [[ $(jq '[.hooks.PreToolUse[] | select((.hooks | length) == 0)] | length' "${s}") == 0 ]] \
  && grep -qF '外しました' "${h}/out"; then
  ok "hook.enable が false になれば op-reason の hook を外し、空になった組を消す (ほかの登録は残る)"
else
  ng "op-reason の hook を外す" "rc=$(cat "${h}/rc") $(op_hooks "${s}") $(jq -c '.hooks.PreToolUse' "${s}")"
fi

# op-reason.json が無いマシン (op-reason を入れないマシン) と hook.enable が false のマシンでは足さない (23 件のまま)
h=$(new_home t7b '{}' yes)
op_state "${h}" false ""
run "${h}"
if [[ $(cat "${h}/rc") == 0 && $(op_hooks "${h}/.claude/settings.json") == '[]' ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${h}/.claude/settings.json") == 23 ]]; then
  ok "hook.enable が false なら op-reason の hook を足さない"
else
  ng "hook.enable が false" "rc=$(cat "${h}/rc") $(op_hooks "${h}/.claude/settings.json")"
fi

# hook.command が無い (switch の前): 足さずに知らせ、exit 0
h=$(new_home t7c '{}' yes)
op_state "${h}" true "${h}/profile/bin/op-reason"
run "${h}"
if [[ $(cat "${h}/rc") == 0 && $(op_hooks "${h}/.claude/settings.json") == '[]' ]] \
  && grep -qF 'op-reason の hook を登録しません' "${h}/err"; then
  ok "hook.command が無ければ op-reason の hook を足さずに知らせ、exit 0"
else
  ng "hook.command が無い" "rc=$(cat "${h}/rc") err=$(cat "${h}/err")"
fi

# 8. ask-reason の hook (ask-reason.json の hook.enable)
# ask_state <HOME> <hook.enable> <hook.command>: ask-reason.json を置く (command は on/off によらず書く。module と同じ)
ask_state() {
  mkdir -p "$1/.local/state/dotfiles"
  jq -cn --argjson e "$2" --arg c "$3" \
    '{enable: $e, hook: {enable: $e, command: $c}}' \
    >"$1/.local/state/dotfiles/ask-reason.json"
}
# ask_hooks <settings.json>: ask-reason の hook (command の名前が ask-reason、args が hook claude) を、event と組の matcher と一緒に並べる
ask_hooks() {
  jq -c '[.hooks | to_entries[] | .key as $ev | .value[] | (.matcher // "") as $m | .hooks[]?
    | select(((.command // "") | split("/") | last) == "ask-reason" and .args == ["hook", "claude"]) | {ev: $ev, m: $m, h: .}]' "$1"
}
h=$(new_home t8 '{}' yes)
ask="${h}/.local/share/dotfiles/hooks/ask-reason"
mkdir -p "${ask%/*}"
printf '#!/bin/sh\n' >"${ask}"
chmod +x "${ask}"
ask_state "${h}" true "${ask}"
run "${h}"
s="${h}/.claude/settings.json"
ask_want=$(jq -cn --arg c "${ask}" '[
  {ev: "PreToolUse", m: "Bash", h: {type: "command", command: $c, args: ["hook", "claude"], timeout: 90, onFailure: "block"}},
  {ev: "PostToolUse", m: "Bash", h: {type: "command", command: $c, args: ["hook", "claude"], timeout: 30}},
  {ev: "PostToolUseFailure", m: "Bash", h: {type: "command", command: $c, args: ["hook", "claude"], timeout: 30}}
]')
if [[ $(cat "${h}/rc") == 0 && $(ask_hooks "${s}") == "${ask_want}" ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 26 ]] \
  && [[ $(jq -c '[.hooks.PreToolUse[-1], .hooks.PostToolUse[-1], .hooks.PostToolUseFailure[-1]] | map(.hooks | length)' "${s}") == '[1,1,1]' ]]; then
  ok "hook.enable が true なら、ask-reason hook claude を PreToolUse (timeout 90・onFailure block)・PostToolUse・PostToolUseFailure (timeout 30) の Bash に 1 件ずつ、event の末尾の組として足す"
else
  ng "ask-reason の hook を足す" "rc=$(cat "${h}/rc") $(ask_hooks "${s}") err=$(cat "${h}/err")"
fi
cp "${s}" "${work}/t8-first.json"
run "${h}"
if [[ $(cat "${h}/rc") == 0 ]] && cmp -s "${s}" "${work}/t8-first.json" && grep -qF '登録済みです: PreToolUse・PostToolUse・PostToolUseFailure Bash' "${h}/out"; then
  ok "ask-reason の hook を足した後の 2 回目は settings.json を変えない"
else
  ng "ask-reason の hook の冪等" "$(diff "${work}/t8-first.json" "${s}")"
fi

# 前に足した ask-reason の hook (別のパス・onFailure の無いもの・別の timeout) と、手で登録した ask-reason の README の形 (command が
# ask-reason だけ)、同じ組のほかの hook: on なら ask-reason の分は今の形 1 つに差し替わり、ほかの hook は残る
jq --arg c "/old/bin/ask-reason" '
  .hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: "mine.sh"}, {type: "command", command: $c, args: ["hook", "claude"], timeout: 90}]}]
  | .hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: "ask-reason", args: ["hook", "claude"], timeout: 90, onFailure: "block"}]}]
  | .hooks.PostToolUse += [{matcher: "Bash", hooks: [{type: "command", command: $c, args: ["hook", "claude"], timeout: 5}]}]
' "${work}/t8-first.json" >"${s}"
run "${h}"
if [[ $(cat "${h}/rc") == 0 && $(ask_hooks "${s}") == "${ask_want}" ]] \
  && [[ $(jq '[.hooks.PreToolUse[] | .hooks[] | select(.command == "mine.sh")] | length' "${s}") == 1 ]] \
  && [[ $(jq '[.hooks[] | .[] | select((.hooks | length) == 0)] | length' "${s}") == 0 ]]; then
  ok "on なら前に足した ask-reason の hook (別のパス・別の timeout・onFailure の無いもの) と手で登録した README の形は今の形に差し替わり、同じ組のほかの hook は残り、空になった組は消える"
else
  ng "ask-reason の hook の差し替え" "$(ask_hooks "${s}")"
fi

# op-reason の hook と並べて置ける (どちらも足し、互いに外さない)
op="${h}/profile/bin/op-reason"
mkdir -p "${op%/*}"
printf '#!/bin/sh\n' >"${op}"
chmod +x "${op}"
op_state "${h}" true "${op}"
run "${h}"
if [[ $(cat "${h}/rc") == 0 && $(ask_hooks "${s}") == "${ask_want}" ]] \
  && [[ $(op_hooks "${s}") == "$(jq -cn --arg c "${op}" '[{m: "Bash", h: {type: "command", command: $c, args: ["--hook", "claude"], timeout: 10}}]')" ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 28 ]]; then
  ok "op-reason の hook と ask-reason の hook は並べて置ける (互いに外さない)"
else
  ng "op-reason と ask-reason を並べる" "$(op_hooks "${s}") $(ask_hooks "${s}")"
fi
op_state "${h}" false ""

# hook.enable が false になれば dotfiles が置いた 3 件 (command が hook.command) を外す (外して空になった組は消す。ほかの登録は残る)。
# 手で登録した ask-reason の hook (README の形・別のパス) には触らない
jq '.hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: "ask-reason", args: ["hook", "claude"], timeout: 90, onFailure: "block"}]}]
  | .hooks.PostToolUse += [{matcher: "Bash", hooks: [{type: "command", command: "/usr/local/bin/ask-reason", args: ["hook", "claude"], timeout: 30}]}]' \
  "${s}" >"${work}/t8-manual.json"
cp "${work}/t8-manual.json" "${s}"
ask_state "${h}" false "${ask}"
run "${h}"
manual_want='[{"ev":"PreToolUse","m":"Bash","h":{"type":"command","command":"ask-reason","args":["hook","claude"],"timeout":90,"onFailure":"block"}},{"ev":"PostToolUse","m":"Bash","h":{"type":"command","command":"/usr/local/bin/ask-reason","args":["hook","claude"],"timeout":30}}]'
if [[ $(cat "${h}/rc") == 0 && $(ask_hooks "${s}") == "${manual_want}" ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 26 ]] \
  && [[ $(jq '[.hooks[] | .[] | select((.hooks | length) == 0)] | length' "${s}") == 0 ]] \
  && grep -qF '外しました: ask-reason の hook' "${h}/out"; then
  ok "hook.enable が false になれば dotfiles が置いた ask-reason の hook (command が hook.command) を 3 件とも外し、空になった組を消す (手で登録した ask-reason の hook とほかの登録は残る)"
else
  ng "ask-reason の hook を外す" "rc=$(cat "${h}/rc") $(ask_hooks "${s}") $(jq -c '.hooks.PostToolUse' "${s}")"
fi

# ask-reason.json が無いマシンと hook.enable が false のマシンでは足さない (23 件のまま)
h=$(new_home t8b '{}' yes)
run "${h}"
nofile=$(ask_hooks "${h}/.claude/settings.json")
h2=$(new_home t8c '{}' yes)
ask_state "${h2}" false "${h2}/.local/share/dotfiles/hooks/ask-reason"
run "${h2}"
if [[ $(cat "${h}/rc") == 0 && ${nofile} == '[]' && $(cat "${h2}/rc") == 0 && $(ask_hooks "${h2}/.claude/settings.json") == '[]' ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${h2}/.claude/settings.json") == 23 ]]; then
  ok "ask-reason.json が無い・hook.enable が false なら ask-reason の hook を足さない"
else
  ng "ask-reason を入れないマシン" "rc=$(cat "${h}/rc") ${nofile} $(ask_hooks "${h2}/.claude/settings.json")"
fi

# on で hook.command (入口) が無い (switch の前・入口を手で消した後): 足さずに知らせ、ask-reason の hook (手で登録した形も) を外して exit 0
# (onFailure block の hook を、起きない command で残すと全部の Bash が止まる)
h=$(new_home t8d '{}' yes)
ask="${h}/.local/share/dotfiles/hooks/ask-reason"
mkdir -p "${ask%/*}"
printf '#!/bin/sh\n' >"${ask}"
chmod +x "${ask}"
ask_state "${h}" true "${ask}"
run "${h}"
first=$(ask_hooks "${h}/.claude/settings.json")
jq '.hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: "ask-reason", args: ["hook", "claude"], timeout: 90, onFailure: "block"}]}]' \
  "${h}/.claude/settings.json" >"${work}/t8d.json"
cp "${work}/t8d.json" "${h}/.claude/settings.json"
rm -f "${ask}"
run "${h}"
if [[ $(cat "${h}/rc") == 0 && ${first} != '[]' && $(ask_hooks "${h}/.claude/settings.json") == '[]' ]] \
  && grep -qF 'ask-reason の hook を登録しません' "${h}/err"; then
  ok "on で hook.command が無ければ ask-reason の hook を足さずに知らせ、前に足したものと手で登録したものを外して exit 0"
else
  ng "hook.command が無い (ask-reason)" "rc=$(cat "${h}/rc") first=${first} err=$(cat "${h}/err")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
