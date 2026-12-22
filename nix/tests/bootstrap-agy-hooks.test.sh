#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-agy-hooks.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-agy-hooks.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - 新規作成で dotfiles-* の 7 つの guard (public-vocab-guard も)・念押しの hook (PostToolUse の 5 つと PreInvocation の --inject)・compact-guard
#     (PreInvocation と Stop) が ~/.gemini/config/hooks.json に登録される。lang-nudge は PostToolUse に --event PreToolUse 付きで置き、run-through は
#     read_file・view_file の PostToolUse に置き、ntn-auth-nudge は PostToolUse に --event PreToolUse 付きと出力を読むものの 2 件を置く
#   - 2 回目の実行は冪等で書き換えず、バックアップも増えない
#   - 既存の他キー (ユーザー定義 hook) と順序を維持し、古い dotfiles-* キーを掃除し、変更時に退避ファイルを作る
#   - hooks.json が JSON として壊れているときは上書きせず非 0 で終了する
#   - guard スクリプトが欠けているときは非 0 で終了する
#   - op-reason の SSH の理由の hook: ~/.local/state/dotfiles/op-reason.json の hook.enable が true なら、キー dotfiles-op-reason に
#     matcher run_command の `<hook.command> --hook agy` (timeout 10) を置く (2 回目は無変更。ユーザーのキーは残す)。hook.enable が
#     false になれば外す。hook.command が無ければ置かずに知らせる (exit 0)
#   - ask-reason の hook: ~/.local/state/dotfiles/ask-reason.json の hook.enable が true なら、キー dotfiles-ask-reason に matcher
#     run_command の `<hook.command> hook agy` を PreToolUse (timeout 90) と PostToolUse (timeout 30) で置く (2 回目は無変更。ユーザーの
#     キーは残す)。キーの名前の順で dotfiles の hook の最初 (op-reason の hook より前)。dotfiles-op-reason と並べて置ける。
#     hook.enable が false になれば外す。手で登録した ask-reason の hook (README のキー ask-reason) には触らない。hook.command が
#     無ければ置かずに知らせる (exit 0)

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-agy-hooks.sh}

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-agy-hooks-test.XXXXXX")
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

setup_home() {
  local h=$1 f
  mkdir -p "${h}/.gemini/antigravity-cli/hooks"
  for f in agy-pretool-adapter.sh docs-guard.sh xref-guard.sh gist-guard.sh install-iac-guard.sh nix-managed-guard.sh op-reason-guard.sh public-vocab-guard.sh \
    agy-nudge-adapter.sh pr-assignee-nudge.sh video-offer-nudge.sh lang-nudge.sh run-through-nudge.sh ntn-auth-nudge.sh; do
    printf '#!%s\nexit 0\n' "${BASH}" >"${h}/.gemini/antigravity-cli/hooks/${f}"
    chmod +x "${h}/.gemini/antigravity-cli/hooks/${f}"
  done
}

# 1. 新規作成 + 冪等性
h1="${work}/h1"
setup_home "${h1}"
HOME="${h1}" bash "${script}" >/dev/null
rc=$?
hooks1="${h1}/.gemini/config/hooks.json"
keys=$(jq -r 'keys_unsorted | join(",")' "${hooks1}")
if [[ ${rc} == 0 ]] \
  && [[ ${keys} == "dotfiles-docs-guard,dotfiles-xref-guard,dotfiles-gist-guard,dotfiles-install-iac-guard,dotfiles-nix-managed-guard,dotfiles-op-reason-guard,dotfiles-public-vocab-guard,dotfiles-pr-assignee-nudge,dotfiles-video-offer-nudge,dotfiles-lang-nudge,dotfiles-run-through-nudge,dotfiles-ntn-auth-nudge,dotfiles-nudge-inject,dotfiles-compact-guard" ]] \
  && [[ $(jq -r '.["dotfiles-docs-guard"].PreToolUse[0].hooks[0].type' "${hooks1}") == command ]]; then
  ok "新規作成で 7 つの guard・5 つの念押し・compact-guard の dotfiles-* フックが登録される"
else
  ng "新規作成" "rc=${rc} keys=${keys}"
fi
want_cg='{"PreInvocation":[{"type":"command","command":"pjp hub compact-guard pre-invocation","timeout":10}],"Stop":[{"type":"command","command":"pjp hub compact-guard stop","timeout":10}]}'
got_cg=$(jq -c '.["dotfiles-compact-guard"]' "${hooks1}")
if [[ ${got_cg} == "${want_cg}" ]]; then
  ok "dotfiles-compact-guard に PreInvocation と Stop (timeout 10) が登録される"
else
  ng "compact-guard の登録" "got=${got_cg}"
fi
hd="${h1}/.gemini/antigravity-cli/hooks"
want_nudge=$(jq -cn --arg a "${hd}/agy-nudge-adapter.sh" --arg d "${hd}" '{
  "dotfiles-pr-assignee-nudge": {PostToolUse: [{matcher: "run_command", hooks: [{type: "command", command: ($a + " " + $d + "/pr-assignee-nudge.sh")}]}]},
  "dotfiles-video-offer-nudge": {PostToolUse: [{matcher: "run_command|write_to_file", hooks: [{type: "command", command: ($a + " " + $d + "/video-offer-nudge.sh")}]}]},
  "dotfiles-lang-nudge": {PostToolUse: [{matcher: "run_command", hooks: [{type: "command", command: ($a + " " + $d + "/lang-nudge.sh --event PreToolUse")}]}]},
  "dotfiles-run-through-nudge": {PostToolUse: [{matcher: "read_file|view_file", hooks: [{type: "command", command: ($a + " " + $d + "/run-through-nudge.sh")}]}]},
  "dotfiles-ntn-auth-nudge": {PostToolUse: [
    {matcher: "run_command", hooks: [{type: "command", command: ($a + " " + $d + "/ntn-auth-nudge.sh --event PreToolUse")}]},
    {matcher: "run_command", hooks: [{type: "command", command: ($a + " " + $d + "/ntn-auth-nudge.sh")}]}
  ]},
  "dotfiles-nudge-inject": {PreInvocation: [{type: "command", command: ($a + " --inject")}]}
}')
got_nudge=$(jq -c '{"dotfiles-pr-assignee-nudge", "dotfiles-video-offer-nudge", "dotfiles-lang-nudge", "dotfiles-run-through-nudge", "dotfiles-ntn-auth-nudge", "dotfiles-nudge-inject"}' "${hooks1}")
if [[ ${got_nudge} == "${want_nudge}" ]]; then
  ok "念押しは PostToolUse にアダプタ経由で置き (lang は --event PreToolUse・run-through は read_file・view_file・ntn-auth は --event PreToolUse と出力を読む 2 件)、PreInvocation に --inject を置く"
else
  ng "念押しの登録" "got=${got_nudge}"
fi

want_vocab=$(jq -cn --arg a "${hd}/agy-pretool-adapter.sh" --arg d "${hd}" \
  '{PreToolUse: [{matcher: "run_command", hooks: [{type: "command", command: ($a + " " + $d + "/public-vocab-guard.sh")}]}]}')
if [[ $(jq -c '.["dotfiles-public-vocab-guard"]' "${hooks1}") == "${want_vocab}" ]]; then
  ok "public-vocab-guard を run_command の PreToolUse にアダプタ経由で置く"
else
  ng "public-vocab-guard の登録" "got=$(jq -c '.["dotfiles-public-vocab-guard"]' "${hooks1}")"
fi

HOME="${h1}" bash "${script}" >/dev/null
baks=$(find "${h1}/.gemini/config" -maxdepth 1 -name 'hooks.json.bak.*' | wc -l)
if [[ ${baks} -eq 0 ]]; then
  ok "2 回目の実行は冪等でバックアップを作らない"
else
  ng "冪等性" "baks=${baks}"
fi

# 2. 既存キーと順序の維持・古い dotfiles-* の掃除・退避ファイル作成
h2="${work}/h2"
setup_home "${h2}"
mkdir -p "${h2}/.gemini/config"
cat >"${h2}/.gemini/config/hooks.json" <<'EOF'
{
  "z-user-hook": {
    "PreToolUse": [{"matcher": "read_file", "hooks": [{"type": "command", "command": "echo z"}]}]
  },
  "dotfiles-obsolete-guard": {
    "PreToolUse": []
  },
  "a-user-hook": {
    "PostToolUse": []
  }
}
EOF
HOME="${h2}" bash "${script}" >/dev/null
hooks2="${h2}/.gemini/config/hooks.json"
first_two=$(jq -r 'keys_unsorted[0:2] | join(",")' "${hooks2}")
has_old=$(jq 'has("dotfiles-obsolete-guard")' "${hooks2}")
baks2=$(find "${h2}/.gemini/config" -maxdepth 1 -name 'hooks.json.bak.*' | wc -l)
if [[ ${first_two} == "z-user-hook,a-user-hook" && ${has_old} == false && ${baks2} -eq 1 ]]; then
  ok "ユーザー定義キーと順序を維持し、古い dotfiles-* を掃除して退避ファイルを作る"
else
  ng "部分管理" "first_two=${first_two} has_old=${has_old} baks2=${baks2}"
fi

# 3. 壊れた JSON は上書きせず非 0 で失敗
h3="${work}/h3"
setup_home "${h3}"
mkdir -p "${h3}/.gemini/config"
printf '{broken json\n' >"${h3}/.gemini/config/hooks.json"
if HOME="${h3}" bash "${script}" >/dev/null 2>&1; then
  ng "壊れた JSON" "0 で終了した"
elif [[ $(cat "${h3}/.gemini/config/hooks.json") == "{broken json" ]]; then
  ok "壊れた JSON は上書きせず非 0 で終了する"
else
  ng "壊れた JSON の内容" "$(cat "${h3}/.gemini/config/hooks.json")"
fi

# 4. guard が欠けていれば非 0 で終了
h4="${work}/h4"
mkdir -p "${h4}"
if HOME="${h4}" bash "${script}" >/dev/null 2>&1; then
  ng "guard 欠落" "0 で終了した"
else
  ok "guard 未配置なら非 0 で終了する"
fi

# 5. op-reason の hook (op-reason.json の hook.enable)
op_state() {
  mkdir -p "$1/.local/state/dotfiles"
  jq -cn --argjson e "$2" --arg c "$3" \
    '{enable: true, exe: null, sshRelay: {enable: $e, mode: "per-call"}, hook: {enable: $e, command: (if $e then $c else null end)}}' \
    >"$1/.local/state/dotfiles/op-reason.json"
}
h5="${work}/h5"
setup_home "${h5}"
op="${h5}/profile/bin/op-reason"
mkdir -p "${op%/*}"
printf '#!%s\nexit 0\n' "${BASH}" >"${op}"
chmod +x "${op}"
op_state "${h5}" true "${op}"
mkdir -p "${h5}/.gemini/config"
jq -n '{"z-user-hook": {PreToolUse: []}}' >"${h5}/.gemini/config/hooks.json"
HOME="${h5}" bash "${script}" >/dev/null 2>&1
rc=$?
hooks5="${h5}/.gemini/config/hooks.json"
want=$(jq -cn --arg c "${op} --hook agy" '{PreToolUse: [{matcher: "run_command", hooks: [{type: "command", command: $c, timeout: 10}]}]}')
if [[ ${rc} == 0 ]] && [[ $(jq -c '.["dotfiles-op-reason"]' "${hooks5}") == "${want}" ]] \
  && [[ $(jq -r 'keys_unsorted[0]' "${hooks5}") == z-user-hook ]] \
  && [[ $(jq 'keys | length' "${hooks5}") == 16 ]]; then
  ok "hook.enable が true なら、dotfiles-op-reason に run_command の <hook.command> --hook agy (timeout 10) を置き、ユーザーのキーを残す"
else
  ng "op-reason の hook を置く" "rc=${rc} $(cat "${hooks5}")"
fi
cp "${hooks5}" "${work}/h5-first.json"
HOME="${h5}" bash "${script}" >/dev/null 2>&1
if cmp -s "${hooks5}" "${work}/h5-first.json"; then
  ok "op-reason の hook を置いた後の 2 回目は無変更"
else
  ng "op-reason の hook の冪等" "$(diff "${work}/h5-first.json" "${hooks5}")"
fi
op_state "${h5}" false ""
HOME="${h5}" bash "${script}" >/dev/null 2>&1
if [[ $(jq 'has("dotfiles-op-reason")' "${hooks5}") == false ]] && [[ $(jq 'keys | length' "${hooks5}") == 15 ]]; then
  ok "hook.enable が false になれば dotfiles-op-reason を外す"
else
  ng "op-reason の hook を外す" "$(cat "${hooks5}")"
fi
h6="${work}/h6"
setup_home "${h6}"
op_state "${h6}" true "${h6}/profile/bin/op-reason"
HOME="${h6}" bash "${script}" >"${h6}/out" 2>&1
rc=$?
if [[ ${rc} == 0 ]] && [[ $(jq 'has("dotfiles-op-reason")' "${h6}/.gemini/config/hooks.json") == false ]] \
  && grep -qF 'op-reason の hook を登録しません' "${h6}/out"; then
  ok "hook.command が無ければ dotfiles-op-reason を置かずに知らせ、exit 0"
else
  ng "hook.command が無い" "rc=${rc} out=$(cat "${h6}/out")"
fi

# 6. ask-reason の hook (ask-reason.json の hook.enable)
ask_state() {
  mkdir -p "$1/.local/state/dotfiles"
  jq -cn --argjson e "$2" --arg c "$3" \
    '{enable: $e, hook: {enable: $e, command: $c}}' \
    >"$1/.local/state/dotfiles/ask-reason.json"
}
h7="${work}/h7"
setup_home "${h7}"
ask="${h7}/.local/share/dotfiles/hooks/ask-reason"
mkdir -p "${ask%/*}"
printf '#!%s\nexit 0\n' "${BASH}" >"${ask}"
chmod +x "${ask}"
ask_state "${h7}" true "${ask}"
mkdir -p "${h7}/.gemini/config"
jq -n '{"z-user-hook": {PreToolUse: []}, "ask-reason": {PreToolUse: [{matcher: "run_command", hooks: [{type: "command", command: "ask-reason hook agy", timeout: 90}]}]}}' \
  >"${h7}/.gemini/config/hooks.json"
HOME="${h7}" bash "${script}" >/dev/null 2>&1
rc=$?
hooks7="${h7}/.gemini/config/hooks.json"
want_ask=$(jq -cn --arg c "${ask} hook agy" '{
  PreToolUse: [{matcher: "run_command", hooks: [{type: "command", command: $c, timeout: 90}]}],
  PostToolUse: [{matcher: "run_command", hooks: [{type: "command", command: $c, timeout: 30}]}]
}')
# agy はキーの名前の順に流す: dotfiles-ask-reason は dotfiles の guard と dotfiles-op-reason より前
first_dotfiles=$(jq -r '[keys[] | select(startswith("dotfiles-"))][0]' "${hooks7}")
if [[ ${rc} == 0 ]] && [[ $(jq -c '.["dotfiles-ask-reason"]' "${hooks7}") == "${want_ask}" ]] \
  && [[ $(jq -r 'keys_unsorted[0]' "${hooks7}") == z-user-hook ]] \
  && [[ $(jq 'keys | length' "${hooks7}") == 17 ]] \
  && [[ $(jq -c '.["ask-reason"].PreToolUse[0].hooks[0].command' "${hooks7}") == '"ask-reason hook agy"' ]] \
  && [[ ${first_dotfiles} == dotfiles-ask-reason ]]; then
  ok "hook.enable が true なら、dotfiles-ask-reason に run_command の <hook.command> hook agy を PreToolUse (timeout 90)・PostToolUse (timeout 30) で置き、ユーザーのキー (手で登録した ask-reason も) を残す (名前の順で dotfiles の hook の最初)"
else
  ng "ask-reason の hook を置く" "rc=${rc} first=${first_dotfiles} $(cat "${hooks7}")"
fi
cp "${hooks7}" "${work}/h7-first.json"
HOME="${h7}" bash "${script}" >/dev/null 2>&1
if cmp -s "${hooks7}" "${work}/h7-first.json"; then
  ok "ask-reason の hook を置いた後の 2 回目は無変更"
else
  ng "ask-reason の hook の冪等" "$(diff "${work}/h7-first.json" "${hooks7}")"
fi
# op-reason の hook と並べて置ける
op="${h7}/profile/bin/op-reason"
mkdir -p "${op%/*}"
printf '#!%s\nexit 0\n' "${BASH}" >"${op}"
chmod +x "${op}"
op_state "${h7}" true "${op}"
HOME="${h7}" bash "${script}" >/dev/null 2>&1
if [[ $(jq -c '.["dotfiles-ask-reason"]' "${hooks7}") == "${want_ask}" ]] && [[ $(jq 'has("dotfiles-op-reason")' "${hooks7}") == true ]] \
  && [[ $(jq 'keys | length' "${hooks7}") == 18 ]]; then
  ok "dotfiles-ask-reason と dotfiles-op-reason は並べて置ける"
else
  ng "ask-reason と op-reason を並べる" "$(cat "${hooks7}")"
fi
op_state "${h7}" false ""
ask_state "${h7}" false "${ask}"
HOME="${h7}" bash "${script}" >/dev/null 2>&1
if [[ $(jq 'has("dotfiles-ask-reason")' "${hooks7}") == false ]] && [[ $(jq 'keys | length' "${hooks7}") == 16 ]] \
  && [[ $(jq 'has("ask-reason")' "${hooks7}") == true ]]; then
  ok "hook.enable が false になれば dotfiles-ask-reason を外す (手で登録した ask-reason のキーは残す)"
else
  ng "ask-reason の hook を外す" "$(cat "${hooks7}")"
fi
h8="${work}/h8"
setup_home "${h8}"
ask_state "${h8}" true "${h8}/.local/share/dotfiles/hooks/ask-reason"
HOME="${h8}" bash "${script}" >"${h8}/out" 2>&1
rc=$?
if [[ ${rc} == 0 ]] && [[ $(jq 'has("dotfiles-ask-reason")' "${h8}/.gemini/config/hooks.json") == false ]] \
  && grep -qF 'ask-reason の hook を登録しません' "${h8}/out"; then
  ok "hook.command が無ければ dotfiles-ask-reason を置かずに知らせ、exit 0"
else
  ng "hook.command が無い (ask-reason)" "rc=${rc} out=$(cat "${h8}/out")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
