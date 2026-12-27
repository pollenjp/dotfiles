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
#   - 13 件を登録する: 入口 bash-hooks.sh を PreToolUse・PostToolUse・PostToolUseFailure の Bash に exec form (args は event の名前・timeout
#     付き) で 1 件ずつ、nix-managed-guard (Edit|Write|NotebookEdit)、docs-guard、gist-guard (MCP)、video-offer-nudge の 2 件 (Bash + if・
#     Write)、run-through-nudge (Skill)、pr-assignee-nudge の 2 件 (Bash + if)、Stop の footer-links-archive (matcher なし・async)・
#     child-watch (matcher なし・exec form・timeout 10)
#   - 2 回目は何も変えない (setup --update のたびに流れる)
#   - 他の道具の hook (matcher Skill のもの・Stop のものも) と settings.json の他のキーを残す
#   - 前の版が Bash に 1 本ずつ登録した hook は、23 件のどの途中の形からでも外れ、登録は新しい HOME と同じ 13 件になる。同じ組に
#     手で足した hook と、手で if や別の matcher を付けて足した同じ script の登録は残す
#   - 入口が今の形でない (timeout が違う・if が付いた・別の matcher にある・2 件ある) なら、今の形の 1 件に置き直す。同じ組のほかの hook は残す
#   - hook が配置されていない (前の世代で入口 bash-hooks.sh だけが無いときも)・settings.json が壊れているときは止まり、ファイルを変えない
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

singles=(nix-managed-guard ssh-agent-notice xref-guard op-reason-guard gist-guard install-iac-guard lang-nudge public-vocab-guard ntn-auth-nudge)
others=(video-offer-nudge run-through-nudge docs-guard pr-assignee-nudge footer-links-archive)

# new_home <名前> <settings.json の中身 (空なら作らない)> <置く hook>
#   置く hook: yes = 全部 / old = 入口 bash-hooks.sh の無い前の世代 / no = 置かない
new_home() {
  local h="${work}/$1" f hooks=()
  mkdir -p "${h}/.claude/hooks"
  case $3 in
    yes) hooks=("${singles[@]}" "${others[@]}" bash-hooks) ;;
    old) hooks=("${singles[@]}" "${others[@]}") ;;
  esac
  for f in "${hooks[@]}"; do
    printf '#!/bin/sh\n' >"${h}/.claude/hooks/${f}.sh"
    chmod +x "${h}/.claude/hooks/${f}.sh"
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
# entries <HOME>: 登録を、HOME を除いた「event | matcher | if | command と args | timeout | async」の行にして並べる
entries() {
  jq -r --arg home "$1/" '
    .hooks | to_entries[] | .key as $ev | .value[] | (.matcher // "-") as $m | .hooks[]
    | [$ev, $m, .["if"] // "-", ([.command] + (.args // []) | join(" ") | ltrimstr($home)), .timeout // "-", .async // "-"] | join(" | ")
  ' "$1/.claude/settings.json" | sort
}

echo "== bootstrap-claude-hook.sh"

want=$(
  sort <<'EOF'
PreToolUse | Bash | - | .claude/hooks/bash-hooks.sh PreToolUse | 600 | -
PostToolUse | Bash | - | .claude/hooks/bash-hooks.sh PostToolUse | 600 | -
PostToolUseFailure | Bash | - | .claude/hooks/bash-hooks.sh PostToolUseFailure | 600 | -
PreToolUse | Edit|Write|NotebookEdit | - | .claude/hooks/nix-managed-guard.sh | - | -
PreToolUse | Write|Edit|MultiEdit|NotebookEdit | - | .claude/hooks/docs-guard.sh | - | -
PreToolUse | mcp__.*[Gg]ist.* | - | .claude/hooks/gist-guard.sh | - | -
PostToolUse | Bash | Bash(gh pr create *) | .claude/hooks/video-offer-nudge.sh | - | -
PostToolUse | Write | - | .claude/hooks/video-offer-nudge.sh | - | -
PostToolUse | Skill | - | .claude/hooks/run-through-nudge.sh | - | -
PostToolUse | Bash | Bash(gh pr create *) | .claude/hooks/pr-assignee-nudge.sh | - | -
PostToolUseFailure | Bash | Bash(gh pr create *) | .claude/hooks/pr-assignee-nudge.sh | - | -
Stop | - | - | .claude/hooks/footer-links-archive.sh | - | true
Stop | - | - | pjp hub child-watch stop --agent claude | 10 | -
EOF
)

# 1. 空の settings.json → 13 件
h=$(new_home t1 '{}' yes)
run "${h}"
got=$(entries "${h}")
if [[ $(cat "${h}/rc") == 0 && ${got} == "${want}" ]]; then
  ok "空の settings.json に 13 件を登録する"
else
  ng "空の settings.json に 13 件を登録する" "rc=$(cat "${h}/rc") $(diff <(echo "${want}") <(echo "${got}")) $(cat "${h}/err")"
fi

# 2. 2 回目は何も変えない
cp "${h}/.claude/settings.json" "${work}/t1-first.json"
run "${h}"
if [[ $(cat "${h}/rc") == 0 ]] && cmp -s "${h}/.claude/settings.json" "${work}/t1-first.json"; then
  ok "2 回目は settings.json を変えない"
else
  ng "2 回目は settings.json を変えない" "$(diff "${work}/t1-first.json" "${h}/.claude/settings.json")"
fi

# 3. 他の道具の hook (matcher Skill・Stop のものも) と他のキーを残す
other='{"model":"opus","env":{"A":"1"},"hooks":{"PostToolUse":[{"matcher":"*","hooks":[{"type":"command","command":"orca-hook"}]},{"matcher":"Skill","hooks":[{"type":"command","command":"orca-skill"}]}],"Stop":[{"hooks":[{"type":"command","command":"orca-stop"}]}]}}'
h=$(new_home t3 "${other}" yes)
run "${h}"
kept=$(sort <<<$'PostToolUse | * | - | orca-hook | - | -\nPostToolUse | Skill | - | orca-skill | - | -\nStop | - | - | orca-stop | - | -')
got=$(entries "${h}")
if [[ $(cat "${h}/rc") == 0 && $(jq -r '.model + "," + .env.A' "${h}/.claude/settings.json") == "opus,1" ]] \
  && [[ ${got} == "$(sort <<<"${want}"$'\n'"${kept}")" ]] \
  && [[ $(jq -r '.hooks.Stop[0].hooks[0].command' "${h}/.claude/settings.json") == orca-stop ]]; then
  ok "他の道具の hook (matcher Skill のもの・Stop のものも) と他のキーを残す"
else
  ng "他の道具の hook (matcher Skill のもの・Stop のものも) と他のキーを残す" "$(cat "${h}/.claude/settings.json")"
fi

# 4. 前の版の登録 (1 本ずつ。足した順) の途中のどの形からでも、同じ 13 件になる
old_rows=(
  'PreToolUse|Edit,Write,NotebookEdit,Bash||nix-managed-guard' 'PostToolUse|Bash|Bash(gh pr create *)|video-offer-nudge' 'PostToolUse|Write||video-offer-nudge'
  'PostToolUse|Skill||run-through-nudge' 'PreToolUse|Bash||ssh-agent-notice' 'PostToolUse|Bash||ssh-agent-notice' 'PostToolUseFailure|Bash||ssh-agent-notice'
  'PreToolUse|Bash||xref-guard' 'PreToolUse|Write,Edit,MultiEdit,NotebookEdit||docs-guard' 'PostToolUse|Bash|Bash(gh pr create *)|pr-assignee-nudge'
  'PostToolUseFailure|Bash|Bash(gh pr create *)|pr-assignee-nudge' 'PreToolUse|Bash||op-reason-guard' 'PostToolUse|Bash||op-reason-guard'
  'PostToolUseFailure|Bash||op-reason-guard' 'PreToolUse|Bash||gist-guard' 'PreToolUse|mcp__.*[Gg]ist.*||gist-guard' 'Stop|||footer-links-archive'
  'PreToolUse|Bash||install-iac-guard' 'PreToolUse|Bash||lang-nudge' 'PreToolUse|Bash||public-vocab-guard' 'PreToolUse|Bash||ntn-auth-nudge'
  'PostToolUse|Bash||ntn-auth-nudge' 'PostToolUseFailure|Bash||ntn-auth-nudge'
)
# old_settings <HOME> <件数>: 前の版が足した順に、頭から <件数> 件を登録した settings.json を書く
old_settings() {
  printf '%s\n' "${old_rows[@]:0:$2}" | jq -Rn --arg dir "$1/.claude/hooks/" '
    reduce (inputs | split("|")) as [$ev, $m, $if, $name] ({hooks: {}};
      .hooks[$ev] += [(if $m == "" then {} else {matcher: ($m | gsub(","; "|"))} end)
        + {hooks: [{type: "command", command: ($dir + $name + ".sh")}
            + (if $if == "" then {} else {"if": $if} end) + (if $ev == "Stop" then {async: true} else {} end)]}])
  ' >"$1/.claude/settings.json"
}
bad=""
for n in 1 3 7 11 16 "${#old_rows[@]}"; do
  h=$(new_home "t4-${n}" '' yes)
  old_settings "${h}" "${n}"
  [[ $(entries "${h}" | wc -l) -eq ${n} ]] || bad+=" ${n} 件の形を作れない"
  run "${h}"
  [[ $(cat "${h}/rc") == 0 && $(entries "${h}") == "${want}" ]] || bad+=" ${n} 件: $(diff <(echo "${want}") <(entries "${h}"))"
  jq -e 'all(.hooks[][]; (.hooks | length) > 0)' "${h}/.claude/settings.json" >/dev/null || bad+=" ${n} 件: 空の組が残る"
done
if [[ -z ${bad} ]]; then
  ok "前の版の登録 (1 本ずつ) の途中のどの形からでも、同じ 13 件になる"
else
  ng "前の版の登録 (1 本ずつ) の途中のどの形からでも、同じ 13 件になる" "${bad}"
fi
if grep -qF '外しました: 前の版が Bash に 1 本ずつ登録した hook' "${h}/out"; then ok "外したことを知らせる"; else ng "外したことを知らせる" "$(cat "${h}/out")"; fi

# 4b. 手で足した hook は残す (前の版の組に並べて足したもの・同じ script を if や別の matcher で登録したもの・別の場所の同じ名前)
h=$(new_home t4b '' yes)
old_settings "${h}" "${#old_rows[@]}"
jq --arg x "${h}/.claude/hooks/xref-guard.sh" '
  (.hooks.PreToolUse[] | select(.hooks[0].command == $x) | .hooks) += [{type: "command", command: "mine.sh"}]
  | .hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: $x, "if": "Bash(git *)"}]},
      {matcher: "PowerShell", hooks: [{type: "command", command: $x}]}, {matcher: "Bash", hooks: [{type: "command", command: "/opt/xref-guard.sh"}]}]
' "${h}/.claude/settings.json" >"${work}/t4b.json"
cp "${work}/t4b.json" "${h}/.claude/settings.json"
run "${h}"
mine=$'PreToolUse | Bash | - | mine.sh | - | -\nPreToolUse | Bash | Bash(git *) | .claude/hooks/xref-guard.sh | - | -\nPreToolUse | PowerShell | - | .claude/hooks/xref-guard.sh | - | -\nPreToolUse | Bash | - | /opt/xref-guard.sh | - | -'
if [[ $(cat "${h}/rc") == 0 && $(entries "${h}") == "$(sort <<<"${want}"$'\n'"${mine}")" ]]; then
  ok "手で足した hook (同じ組・if や別の matcher・別の場所) は残す"
else
  ng "手で足した hook (同じ組・if や別の matcher・別の場所) は残す" "$(diff <(sort <<<"${want}"$'\n'"${mine}") <(entries "${h}"))"
fi

# 4c. 入口が今の形でない (timeout が違う・if が付いた 2 件目・別の matcher) → 今の形の 1 件に置き直し、同じ組のほかの hook は残す
h=$(new_home t4c '' yes)
jq -n --arg c "${h}/.claude/hooks/bash-hooks.sh" '
  def e($ev; $t): {type: "command", command: $c, args: [$ev], timeout: $t};
  {hooks: {
    PreToolUse: [{matcher: "Bash", hooks: [e("PreToolUse"; 60), {type: "command", command: "mine.sh"}]}, {matcher: "Bash", hooks: [e("PreToolUse"; 600) + {"if": "Bash(git *)"}]}],
    PostToolUse: [{matcher: "*", hooks: [e("PostToolUse"; 600)]}],
    PostToolUseFailure: [{matcher: "Bash", hooks: [e("PostToolUseFailure"; 600)]}]}}
' >"${h}/.claude/settings.json"
run "${h}"
mine='PreToolUse | Bash | - | mine.sh | - | -'
if [[ $(cat "${h}/rc") == 0 && $(entries "${h}") == "$(sort <<<"${want}"$'\n'"${mine}")" ]] \
  && grep -qF '登録済みです: PostToolUseFailure Bash' "${h}/out"; then
  ok "入口が今の形でなければ 1 件に置き直し、同じ組のほかの hook は残す"
else
  ng "入口が今の形でなければ 1 件に置き直し、同じ組のほかの hook は残す" "$(diff <(sort <<<"${want}"$'\n'"${mine}") <(entries "${h}")) $(cat "${h}/out")"
fi

# 5. hook が配置されていない → 止まり、settings.json を変えない
h=$(new_home t5 '{}' no)
run "${h}"
if [[ $(cat "${h}/rc") != 0 ]] && [[ $(cat "${h}/.claude/settings.json") == '{}' ]] && grep -q 'home-manager switch' "${h}/err"; then
  ok "hook が無ければ止まり、switch を促す"
else
  ng "hook が無ければ止まり、switch を促す" "rc=$(cat "${h}/rc") err=$(cat "${h}/err")"
fi

# 5b. 入口 bash-hooks.sh だけが配置されていない (前の世代の switch) → 止まり、settings.json を変えない
h=$(new_home t5b '{}' old)
run "${h}"
if [[ $(cat "${h}/rc") != 0 ]] && [[ $(cat "${h}/.claude/settings.json") == '{}' ]] \
  && grep -q 'bash-hooks.sh' "${h}/err" && grep -q 'home-manager switch' "${h}/err"; then
  ok "前の世代 (入口 bash-hooks.sh が無い) でも止まり、switch を促す"
else
  ng "前の世代 (入口 bash-hooks.sh が無い) でも止まり、switch を促す" "rc=$(cat "${h}/rc") err=$(cat "${h}/err")"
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
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 14 ]]; then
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
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 14 ]] \
  && [[ $(jq '[.hooks.PreToolUse[] | select((.hooks | length) == 0)] | length' "${s}") == 0 ]] \
  && grep -qF '外しました' "${h}/out"; then
  ok "hook.enable が false になれば op-reason の hook を外し、空になった組を消す (ほかの登録は残る)"
else
  ng "op-reason の hook を外す" "rc=$(cat "${h}/rc") $(op_hooks "${s}") $(jq -c '.hooks.PreToolUse' "${s}")"
fi

# op-reason.json が無いマシン (op-reason を入れないマシン) と hook.enable が false のマシンでは足さない (13 件のまま)
h=$(new_home t7b '{}' yes)
op_state "${h}" false ""
run "${h}"
if [[ $(cat "${h}/rc") == 0 && $(op_hooks "${h}/.claude/settings.json") == '[]' ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${h}/.claude/settings.json") == 13 ]]; then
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
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 16 ]] \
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
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 18 ]]; then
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
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${s}") == 16 ]] \
  && [[ $(jq '[.hooks[] | .[] | select((.hooks | length) == 0)] | length' "${s}") == 0 ]] \
  && grep -qF '外しました: ask-reason の hook' "${h}/out"; then
  ok "hook.enable が false になれば dotfiles が置いた ask-reason の hook (command が hook.command) を 3 件とも外し、空になった組を消す (手で登録した ask-reason の hook とほかの登録は残る)"
else
  ng "ask-reason の hook を外す" "rc=$(cat "${h}/rc") $(ask_hooks "${s}") $(jq -c '.hooks.PostToolUse' "${s}")"
fi

# ask-reason.json が無いマシンと hook.enable が false のマシンでは足さない (13 件のまま)
h=$(new_home t8b '{}' yes)
run "${h}"
nofile=$(ask_hooks "${h}/.claude/settings.json")
h2=$(new_home t8c '{}' yes)
ask_state "${h2}" false "${h2}/.local/share/dotfiles/hooks/ask-reason"
run "${h2}"
if [[ $(cat "${h}/rc") == 0 && ${nofile} == '[]' && $(cat "${h2}/rc") == 0 && $(ask_hooks "${h2}/.claude/settings.json") == '[]' ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${h2}/.claude/settings.json") == 13 ]]; then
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
