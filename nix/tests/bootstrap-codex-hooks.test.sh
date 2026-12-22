#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-codex-hooks.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-codex-hooks.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - ~/.codex/hooks/ に adapter と 7 guard と念押しの hook が揃っているとき ~/.codex/hooks.json の PreToolUse へ 7 guard と
#     lang-nudge・ntn-auth-nudge の 9 件、PostToolUse へ pr-assignee-nudge・video-offer-nudge・run-through-nudge・ntn-auth-nudge の
#     4 件を登録する。public-vocab-guard はシェル、docs-guard・nix-managed-guard は apply_patch も matcher に持つ
#   - 前に登録した念押し (codex-nudge-adapter.sh で始まるもの) は PreToolUse・PostToolUse のどちらでも差し替え、ユーザーの
#     PostToolUse は残す
#   - ユーザー定義の PreToolUse エントリや他イベントを壊さずに dotfiles 分だけを差し替える
#   - 既に登録済みなら無変更で退避ファイルも作らない (冪等)
#   - hooks.json が壊れているとき・hook スクリプトが欠けているときはエラー終了する
#   - op-reason の SSH の理由の hook: ~/.local/state/dotfiles/op-reason.json の hook.enable が true なら、matcher Bash に
#     `<hook.command> --hook codex` (timeout 10) を 1 件足す (2 回目は無変更)。パスに空白があれば一重引用符で囲む。前に足した
#     op-reason の hook (別のパスも) は今の形に差し替え、hook.enable が false になれば外す (ユーザーの hook は残す)。
#     hook.command が無ければ足さずに知らせる (exit 0)
#   - ask-reason の hook: ~/.local/state/dotfiles/ask-reason.json の hook.enable が true なら、`<hook.command> hook codex` を
#     PreToolUse (timeout 90) と PostToolUse (timeout 30) の matcher Bash に 1 件ずつ、それぞれの末尾に足す (2 回目は無変更)。
#     op-reason の hook と並べて置ける。パスに空白があれば一重引用符で囲む。手で登録した ask-reason の hook (README の
#     `ask-reason hook codex`・別のパス) には on/off によらず触らない。hook.enable が false になれば dotfiles が足した 2 件 (コマンドが
#     ちょうど `<hook.command> hook codex`) を外す (ユーザーの hook・guard・念押しは残す)。hook.command が無ければ足さずに知らせ、
#     前に足したものは外す (exit 0)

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
  for f in codex-pretool-adapter.sh docs-guard.sh xref-guard.sh gist-guard.sh install-iac-guard.sh nix-managed-guard.sh op-reason-guard.sh public-vocab-guard.sh \
    codex-nudge-adapter.sh pr-assignee-nudge.sh video-offer-nudge.sh lang-nudge.sh run-through-nudge.sh ntn-auth-nudge.sh; do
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
if [[ ${rc} == 0 && ${cnt} == 9 ]]; then
  ok "hooks.json が無いときに 9 件の PreToolUse を登録する"
else
  ng "新規登録" "rc=${rc} cnt=${cnt}"
fi
hd="${h1}/.codex/hooks"
want_post=$(jq -cn --arg a "${hd}/codex-nudge-adapter.sh" --arg d "${hd}" '[
  {matcher: "Bash|shell|exec_command|shell_command", hooks: [{type: "command", command: ($a + " " + $d + "/pr-assignee-nudge.sh")}]},
  {matcher: "Bash|shell|exec_command|shell_command|apply_patch|Write|Edit", hooks: [{type: "command", command: ($a + " " + $d + "/video-offer-nudge.sh")}]},
  {matcher: "Bash|shell|exec_command|shell_command", hooks: [{type: "command", command: ($a + " " + $d + "/run-through-nudge.sh")}]},
  {matcher: "Bash|shell|exec_command|shell_command", hooks: [{type: "command", command: ($a + " " + $d + "/ntn-auth-nudge.sh")}]}
]')
want_pre_nudges=$(jq -cn --arg a "${hd}/codex-nudge-adapter.sh" --arg d "${hd}" '[
  {matcher: "Bash|shell|exec_command|shell_command", hooks: [{type: "command", command: ($a + " " + $d + "/lang-nudge.sh")}]},
  {matcher: "Bash|shell|exec_command|shell_command", hooks: [{type: "command", command: ($a + " " + $d + "/ntn-auth-nudge.sh")}]}
]')
if [[ $(jq -c '.hooks.PostToolUse' "${h1}/.codex/hooks.json") == "${want_post}" ]] \
  && [[ $(jq -c '.hooks.PreToolUse[-2:]' "${h1}/.codex/hooks.json") == "${want_pre_nudges}" ]]; then
  ok "念押しを PostToolUse (pr-assignee・video-offer・run-through・ntn-auth) と PreToolUse (lang・ntn-auth) にアダプタ経由で置く"
else
  ng "念押しの登録" "$(jq -c '.hooks' "${h1}/.codex/hooks.json")"
fi

# guard: public-vocab-guard はシェル、docs-guard・nix-managed-guard は apply_patch も拾う
guard_matchers=$(jq -c '[.hooks.PreToolUse[] | {m: .matcher, g: (.hooks[0].command | sub(".* "; "") | sub(".*/"; ""))}
  | select(.g | IN("docs-guard.sh", "nix-managed-guard.sh", "public-vocab-guard.sh"))]' "${h1}/.codex/hooks.json")
want_guard_matchers='[{"m":"apply_patch|Write|Edit|MultiEdit|NotebookEdit|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content","g":"docs-guard.sh"},{"m":"apply_patch|Write|Edit|MultiEdit|NotebookEdit|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content|Bash|shell|exec_command|shell_command","g":"nix-managed-guard.sh"},{"m":"Bash|shell|exec_command|shell_command","g":"public-vocab-guard.sh"}]'
if [[ ${guard_matchers} == "${want_guard_matchers}" ]]; then
  ok "public-vocab-guard をシェルに置き、docs-guard・nix-managed-guard の matcher に apply_patch を入れる"
else
  ng "guard の matcher" "${guard_matchers}"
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
jq -n --arg old "${h2}/.codex/hooks/codex-pretool-adapter.sh ${h2}/.codex/hooks/obsolete.sh" \
  --arg nudge_old "${h2}/.codex/hooks/codex-nudge-adapter.sh ${h2}/.codex/hooks/obsolete-nudge.sh" '{
  hooks: {
    PreToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: "my-custom-hook"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $old}]}
    ],
    PostToolUse: [
      {matcher: "Bash", hooks: [{type: "command", command: "my-post-hook"}]},
      {matcher: "Bash", hooks: [{type: "command", command: $nudge_old}]}
    ],
    Stop: [{matcher: "", hooks: [{type: "command", command: "my-stop-hook"}]}]
  }
}' >"${h2}/.codex/hooks.json"
HOME="${h2}" bash "${script}" >/dev/null 2>&1
rc=$?
bak_cnt=$(find "${h2}/.codex" -name 'hooks.json.bak.*' | wc -l)
if [[ ${rc} == 0 && ${bak_cnt} == 1 ]] \
  && [[ $(jq '.hooks.PreToolUse | length' "${h2}/.codex/hooks.json") == 10 ]] \
  && [[ $(jq -r '.hooks.PreToolUse[0].hooks[0].command' "${h2}/.codex/hooks.json") == "my-custom-hook" ]] \
  && [[ $(jq -r '.hooks.Stop[0].hooks[0].command' "${h2}/.codex/hooks.json") == "my-stop-hook" ]] \
  && [[ $(jq -c '[.hooks.PostToolUse[].hooks[0].command | sub(".*/"; "")]' "${h2}/.codex/hooks.json") == '["my-post-hook","pr-assignee-nudge.sh","video-offer-nudge.sh","run-through-nudge.sh","ntn-auth-nudge.sh"]' ]] \
  && ! grep -qF 'obsolete.sh' "${h2}/.codex/hooks.json" && ! grep -qF 'obsolete-nudge.sh' "${h2}/.codex/hooks.json"; then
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

# 6. op-reason の hook (op-reason.json の hook.enable)
# op_state <HOME> <hook.enable> <hook.command>: op-reason.json を置く
op_state() {
  mkdir -p "$1/.local/state/dotfiles"
  jq -cn --argjson e "$2" --arg c "$3" \
    '{enable: true, exe: null, sshRelay: {enable: $e, mode: "per-call"}, hook: {enable: $e, command: (if $e then $c else null end)}}' \
    >"$1/.local/state/dotfiles/op-reason.json"
}
# fake_op <パス>: 実行できる偽の op-reason を置く
fake_op() {
  mkdir -p "${1%/*}"
  printf '#!%s\nexit 0\n' "${BASH}" >"$1"
  chmod +x "$1"
}
h5="${work}/h5"
setup_hooks "${h5}"
op="${h5}/profile/bin/op-reason"
fake_op "${op}"
op_state "${h5}" true "${op}"
jq -n '{hooks: {PreToolUse: [{matcher: "Bash", hooks: [{type: "command", command: "my-custom-hook"}]}]}}' >"${h5}/.codex/hooks.json"
HOME="${h5}" bash "${script}" >"${h5}/out" 2>&1
rc=$?
want_op="${op} --hook codex"
if [[ ${rc} == 0 ]] \
  && [[ $(jq '.hooks.PreToolUse | length' "${h5}/.codex/hooks.json") == 11 ]] \
  && [[ $(jq -c --arg c "${want_op}" '[.hooks.PreToolUse[] | select(.matcher == "Bash") | .hooks[] | select(.command == $c)]' "${h5}/.codex/hooks.json") == "$(jq -cn --arg c "${want_op}" '[{type: "command", command: $c, timeout: 10}]')" ]] \
  && grep -qF '/hooks' "${h5}/out"; then
  ok "op-reason.json の hook.enable が true なら、matcher Bash に <hook.command> --hook codex (timeout 10) を足し、/hooks の信頼し直しを知らせる"
else
  ng "op-reason の hook を足す" "rc=${rc} out=$(cat "${h5}/out") json=$(cat "${h5}/.codex/hooks.json")"
fi
cp "${h5}/.codex/hooks.json" "${work}/h5-first.json"
HOME="${h5}" bash "${script}" >/dev/null 2>&1
if cmp -s "${h5}/.codex/hooks.json" "${work}/h5-first.json"; then
  ok "op-reason の hook を足した後の 2 回目は無変更"
else
  ng "op-reason の hook の冪等" "$(diff "${work}/h5-first.json" "${h5}/.codex/hooks.json")"
fi

# 別のパス (空白入りの profile) へ移る: 前の op-reason の hook は差し替わり、1 件だけになる。パスは一重引用符で囲む
op2="${h5}/my profile/bin/op-reason"
fake_op "${op2}"
op_state "${h5}" true "${op2}"
HOME="${h5}" bash "${script}" >/dev/null 2>&1
want_op2="'${op2}' --hook codex"
if [[ $(jq '[.hooks.PreToolUse[] | .hooks[] | select(.command | test("op-reason.? --hook codex$"))] | length' "${h5}/.codex/hooks.json") == 1 ]] \
  && [[ $(jq --arg c "${want_op2}" '[.hooks.PreToolUse[] | .hooks[] | select(.command == $c)] | length' "${h5}/.codex/hooks.json") == 1 ]]; then
  ok "別のパスの op-reason の hook は今の形に差し替わる (空白のあるパスは一重引用符で囲む)"
else
  ng "op-reason の hook の差し替え" "$(cat "${h5}/.codex/hooks.json")"
fi

# hook.enable が false になれば外す (ユーザーの hook と 7 guard は残る)
op_state "${h5}" false ""
HOME="${h5}" bash "${script}" >/dev/null 2>&1
if [[ $(jq '.hooks.PreToolUse | length' "${h5}/.codex/hooks.json") == 10 ]] \
  && ! grep -qF -- '--hook codex' "${h5}/.codex/hooks.json" \
  && [[ $(jq -r '.hooks.PreToolUse[0].hooks[0].command' "${h5}/.codex/hooks.json") == "my-custom-hook" ]]; then
  ok "hook.enable が false になれば op-reason の hook を外し、ユーザーの hook と 7 guard は残す"
else
  ng "op-reason の hook を外す" "$(cat "${h5}/.codex/hooks.json")"
fi

# hook.command が無い (switch の前): 足さずに知らせ、exit 0
h6="${work}/h6"
setup_hooks "${h6}"
op_state "${h6}" true "${h6}/profile/bin/op-reason"
HOME="${h6}" bash "${script}" >"${h6}/out" 2>&1
rc=$?
if [[ ${rc} == 0 ]] && [[ $(jq '.hooks.PreToolUse | length' "${h6}/.codex/hooks.json") == 9 ]] \
  && grep -qF 'op-reason の hook を登録しません' "${h6}/out"; then
  ok "hook.command が無ければ op-reason の hook を足さずに知らせ、exit 0"
else
  ng "hook.command が無い" "rc=${rc} out=$(cat "${h6}/out")"
fi

# 7. ask-reason の hook (ask-reason.json の hook.enable)
# ask_state <HOME> <hook.enable> <hook.command>: ask-reason.json を置く
ask_state() {
  mkdir -p "$1/.local/state/dotfiles"
  jq -cn --argjson e "$2" --arg c "$3" \
    '{enable: $e, hook: {enable: $e, command: $c}}' \
    >"$1/.local/state/dotfiles/ask-reason.json"
}
# ask_entries <hooks.json>: ask-reason の hook (コマンドが …ask-reason hook codex。手で登録したものも) を、event と組の matcher と一緒に並べる
ask_entries() {
  jq -c '[.hooks | to_entries[] | .key as $ev | .value[] | .matcher as $m | .hooks[]
    | select((.command // "") | test("ask-reason.? hook codex$")) | {ev: $ev, m: $m, h: .}]' "$1"
}
h7="${work}/h7"
setup_hooks "${h7}"
ask="${h7}/.local/share/dotfiles/hooks/ask-reason"
fake_op "${ask}"
ask_state "${h7}" true "${ask}"
jq -n '{hooks: {PreToolUse: [{matcher: "Bash", hooks: [{type: "command", command: "my-custom-hook"}]}], PostToolUse: [{matcher: "Bash", hooks: [{type: "command", command: "my-post-hook"}]}]}}' \
  >"${h7}/.codex/hooks.json"
HOME="${h7}" bash "${script}" >"${h7}/out" 2>&1
rc=$?
want_ask=$(jq -cn --arg c "${ask} hook codex" '[
  {ev: "PreToolUse", m: "Bash", h: {type: "command", command: $c, timeout: 90}},
  {ev: "PostToolUse", m: "Bash", h: {type: "command", command: $c, timeout: 30}}
]')
if [[ ${rc} == 0 && $(ask_entries "${h7}/.codex/hooks.json") == "${want_ask}" ]] \
  && [[ $(jq '.hooks.PreToolUse | length' "${h7}/.codex/hooks.json") == 11 ]] \
  && [[ $(jq '.hooks.PostToolUse | length' "${h7}/.codex/hooks.json") == 6 ]] \
  && [[ $(jq -r '.hooks.PreToolUse[-1].hooks[0].command, .hooks.PostToolUse[-1].hooks[0].command' "${h7}/.codex/hooks.json") == "${ask} hook codex"$'\n'"${ask} hook codex" ]] \
  && [[ $(jq -r '.hooks.PreToolUse[0].hooks[0].command, .hooks.PostToolUse[0].hooks[0].command' "${h7}/.codex/hooks.json") == $'my-custom-hook\nmy-post-hook' ]] \
  && grep -qF '/hooks' "${h7}/out"; then
  ok "ask-reason.json の hook.enable が true なら、<hook.command> hook codex を PreToolUse (timeout 90) と PostToolUse (timeout 30) の matcher Bash の末尾に 1 件ずつ足す (ユーザーの hook は残す)"
else
  ng "ask-reason の hook を足す" "rc=${rc} $(ask_entries "${h7}/.codex/hooks.json") out=$(cat "${h7}/out")"
fi
cp "${h7}/.codex/hooks.json" "${work}/h7-first.json"
HOME="${h7}" bash "${script}" >/dev/null 2>&1
if cmp -s "${h7}/.codex/hooks.json" "${work}/h7-first.json"; then
  ok "ask-reason の hook を足した後の 2 回目は無変更"
else
  ng "ask-reason の hook の冪等" "$(diff "${work}/h7-first.json" "${h7}/.codex/hooks.json")"
fi

# op-reason の hook と並べて置ける。手で登録した ask-reason の hook (README の形・別のパス) は on でも残る (dotfiles の分だけが末尾に 1 件ずつ)
op="${h7}/profile/bin/op-reason"
fake_op "${op}"
op_state "${h7}" true "${op}"
jq '.hooks.PreToolUse = [{matcher: "Bash", hooks: [{type: "command", command: "ask-reason hook codex", timeout: 90}]}] + .hooks.PreToolUse
  | .hooks.PostToolUse = [{matcher: "Bash", hooks: [{type: "command", command: "/usr/local/bin/ask-reason hook codex", timeout: 30}]}] + .hooks.PostToolUse' \
  "${work}/h7-first.json" >"${h7}/.codex/hooks.json"
HOME="${h7}" bash "${script}" >/dev/null 2>&1
manual_ask='[{"ev":"PreToolUse","m":"Bash","h":{"type":"command","command":"ask-reason hook codex","timeout":90}},{"ev":"PostToolUse","m":"Bash","h":{"type":"command","command":"/usr/local/bin/ask-reason hook codex","timeout":30}}]'
want_both=$(jq -cn --argjson manual "${manual_ask}" --argjson mine "${want_ask}" '[$manual[0], $mine[0], $manual[1], $mine[1]]')
if [[ $(ask_entries "${h7}/.codex/hooks.json") == "${want_both}" ]] \
  && [[ $(jq --arg c "${op} --hook codex" '[.hooks.PreToolUse[] | .hooks[] | select(.command == $c)] | length' "${h7}/.codex/hooks.json") == 1 ]] \
  && [[ $(jq -r '.hooks.PreToolUse[-1].hooks[0].command, .hooks.PostToolUse[-1].hooks[0].command' "${h7}/.codex/hooks.json") == "${ask} hook codex"$'\n'"${ask} hook codex" ]]; then
  ok "ask-reason の hook は op-reason の hook と並べて置け、手で登録した ask-reason の hook (README の形・別のパス) は on でも残る"
else
  ng "ask-reason の hook と手で登録したもの" "$(cat "${h7}/.codex/hooks.json")"
fi
op_state "${h7}" false ""

# hook.enable が false になれば dotfiles が足した 2 件を外す (手で登録した ask-reason の hook・ユーザーの hook・7 guard・念押しは残る)
ask_state "${h7}" false "${ask}"
HOME="${h7}" bash "${script}" >/dev/null 2>&1
if [[ $(ask_entries "${h7}/.codex/hooks.json") == "${manual_ask}" ]] \
  && [[ $(jq '.hooks.PreToolUse | length' "${h7}/.codex/hooks.json") == 11 ]] \
  && [[ $(jq '.hooks.PostToolUse | length' "${h7}/.codex/hooks.json") == 6 ]] \
  && [[ $(jq -r '.hooks.PreToolUse[1].hooks[0].command' "${h7}/.codex/hooks.json") == "my-custom-hook" ]]; then
  ok "hook.enable が false になれば dotfiles が足した ask-reason の hook を 2 件とも外し、手で登録した ask-reason の hook・ユーザーの hook・guard・念押しは残す"
else
  ng "ask-reason の hook を外す" "$(cat "${h7}/.codex/hooks.json")"
fi

# hook.command (入口) のパスに空白があれば一重引用符で囲む。入口が無くなれば (switch の前・手で消した後) 足さずに知らせ、前に足したものは
# 外して exit 0
h8="${work}/h8"
setup_hooks "${h8}"
ask3="${h8}/my home/.local/share/dotfiles/hooks/ask-reason"
fake_op "${ask3}"
ask_state "${h8}" true "${ask3}"
HOME="${h8}" bash "${script}" >/dev/null 2>&1
quoted=$(ask_entries "${h8}/.codex/hooks.json")
want_quoted=$(jq -cn --arg c "'${ask3}' hook codex" '[
  {ev: "PreToolUse", m: "Bash", h: {type: "command", command: $c, timeout: 90}},
  {ev: "PostToolUse", m: "Bash", h: {type: "command", command: $c, timeout: 30}}
]')
rm -f "${ask3}"
HOME="${h8}" bash "${script}" >"${h8}/out" 2>&1
rc=$?
if [[ ${quoted} == "${want_quoted}" ]] \
  && [[ ${rc} == 0 && $(ask_entries "${h8}/.codex/hooks.json") == '[]' ]] \
  && grep -qF 'ask-reason の hook を登録しません' "${h8}/out"; then
  ok "空白のある入口のパスは一重引用符で囲み、入口が無くなれば ask-reason の hook を足さずに知らせ、前に足したものを外して exit 0"
else
  ng "空白のある入口・入口が無い (ask-reason)" "rc=${rc} quoted=${quoted} out=$(cat "${h8}/out")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
