#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/files/claude/hooks/bash-hooks.sh (Claude Code の Bash の tool の hook の入口) の振る舞いを確かめる。
#
#   bash nix/tests/bash-hooks.test.sh [<nix/files/claude/hooks のパス>]
#
# flake の checks (bash-hooks-test) が Nix のサンドボックスで、hooks/ を丸ごと渡して流す。使うのは bash・jq・git・coreutils だけ。
#
# ## 確かめること
#
#   - 本物の hook: 同じ入力を 1 本ずつ流した答えと、入口の答えが合う (答えが 1 つならそのまま。2 つ以上なら、一番強い
#     permissionDecision と、その答えのわけ・additionalContext・systemMessage が 1 つも落ちない)
#   - 偽の hook: 遅い (時間切れ)・落ちる (構文の誤り・未定義の変数・自分を kill)・壊れた JSON・大きい出力の hook が混ざっても、ほかの hook の
#     「止める」が返る。どの並びでも同じ。落ちた・切った hook の名前を画面に出し、0 で終わった hook の名前は出さない。遅い hook が何本あっても、
#     待つのは時間切れ 1 回分。遅いのは hook が起こした外のコマンドで (hook の下の subshell の、さらに下のプロセス)、入口は切るときにそれも止める。
#     stdout と stderr は、Claude Code と同じくどちらもパイプで受ける (残ったプロセスが握ると、入口が終わっても閉じない)
#   - 大きい入力 (2 MB)・壊れた入力・event の違う呼び方でも 0 で終わる
#   - 合わせ方: deny > defer > ask > allow。わけは勝った答えの分だけ。updatedInput は先の答えのもの
#   - 軽いコマンドでは、打つ前に jq を 1 回、打った後は 0 回しか起こさない (hook ごとの早く抜ける条件が jq より前にある)
#   - 入口が並べる hook は全部 hooks/ にあり、終了コード 2 を使わない (入口は終了コードを見ない)
#   - hook 1 本の時間切れは、登録の timeout (scripts/bootstrap-claude-hook.sh) より短い (登録の script が隣にあるときだけ)
#
# 混んだ機械でも同じ結果になるよう、時間で決まる所には余裕を持たせる。時間切れを短くするのは、時間切れを見る場面だけにする

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
hooks=${1:-${here}/../files/claude/hooks}
work=$(mktemp -d "${TMPDIR:-/tmp}/bash-hooks-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

pass=0
fail=0
failed=()
ok() {
  pass=$((pass + 1))
  echo "  ok   $1"
}
ng() {
  fail=$((fail + 1))
  failed+=("$1")
  echo "  FAIL $1"
  if [[ -n ${2:-} ]]; then
    echo "       ${2//$'\n'/$'\n'       }"
  fi
}
# is <名前> <得たもの> <期待>
is() {
  if [[ $2 == "$3" ]]; then ok "$1"; else ng "$1" "得たもの: ${2:0:600}"$'\n'"期待:     ${3:0:600}"; fi
}

pre=(nix-managed-guard ssh-agent-notice xref-guard op-reason-guard gist-guard install-iac-guard lang-nudge public-vocab-guard ntn-auth-nudge)
post=(ssh-agent-notice op-reason-guard ntn-auth-nudge)

# 使い捨ての HOME: op の wrapper と SSH の中継のあるマシンと同じ状態にし、念押しが名指しする skill も置く
home=${work}/home
mkdir -p "${home}/.local/state/dotfiles" "${home}/.claude/skills"/pjp-{notion-profile,rust,go,node,python,ansible,dep-release-age}
for s in "${home}"/.claude/skills/*/; do : >"${s}SKILL.md"; done
echo '{"enable": true, "exe": null, "hook": {"enable": false}, "sshRelay": {"enable": false}}' >"${home}/.local/state/dotfiles/op-reason.json"
echo '{"extraCommands": ["deploy-tool push"]}' >"${home}/.local/state/dotfiles/ssh-agent-notice.json"
repo=${work}/repo
git init -q "${repo}"
git -C "${repo}" remote add origin git@github.com:example/sample.git

# input <event> <コマンド> [<出力>]: hook の入力
input() {
  jq -cn --arg ev "$1" --arg c "$2" --arg o "${3-}" --arg cwd "${repo}" '
    {session_id: "s1", cwd: $cwd, hook_event_name: $ev, tool_name: "Bash", tool_input: {command: $c, description: "d"}}
    + (if $ev == "PostToolUse" then {tool_response: {stdout: $o, stderr: ""}} elif $ev == "PostToolUseFailure" then {error: $o} else {} end)'
}
# fresh: 念押しの「この会話では済んだ」印を消す (1 本ずつ流した後に入口を流すので、印が残ると答えが変わる)
fresh() { rm -rf "${home}/state"; }
in_home() {
  env -u HC_TERMINAL_ID -u CLAUDE_CONFIG_DIR -u SSH_AUTH_SOCK HOME="${home}" XDG_STATE_HOME="${home}/state" GIT_CONFIG_GLOBAL=/dev/null "$@"
}

# 偽の hook を流す入口の、hook 1 本の時間切れ (秒)。答えればすぐ返るので、混んだ機械でも切られない長さにする
fake_limit=300
# fakes <dir> <hook の名前=中身>…: 入口と、中身を渡した hook を置く (ほかは黙る hook)
fakes() {
  local dir=$1 h pair
  shift
  rm -rf "${dir}"
  mkdir -p "${dir}"
  sed "s/^dotfiles_hook_limit=.*/dotfiles_hook_limit=${fake_limit}/" "${hooks}/bash-hooks.sh" >"${dir}/bash-hooks.sh"
  for h in "${pre[@]}"; do echo 'exit 0' >"${dir}/${h}.sh"; done
  for pair in "$@"; do printf '%s\n' "${pair#*=}" >"${dir}/${pair%%=*}.sh"; done
}
# answer <decision> <reason> [<ほかの欄>]: 答えを出す hook の中身
# shellcheck disable=SC2016 # 式は、書き出した hook の中で展開する
answer() { printf 'input=${dotfiles_hook_input-$(cat)}\njq -cn %q\nexit 0' "{hookSpecificOutput: ({hookEventName: \"PreToolUse\", permissionDecision: \"$1\", permissionDecisionReason: \"$2\"} + ${3:-{\}})}"; }
run_fakes() { bash "$1/bash-hooks.sh" PreToolUse <<<"${2:-$(input PreToolUse 'ls')}" 2>&1; }
decision() { jq -r '"\(.hookSpecificOutput.permissionDecision // "-") \(.hookSpecificOutput.permissionDecisionReason // "-")"' <<<"$1" 2>/dev/null; }

deny=$(answer deny guard-stop)

# 遅い hook の場面。15 秒で切る (ふつうに答える hook には十分長く、遅い hook の 120 秒よりずっと短い)。待つ間にほかの場面を流せるよう裏で
# 流し、答えは最後に見る
slow_limit=15
slow="x=\$(sleep 120.$$ || true); echo late" # 秒数の端数 (この試験の PID) で見分ける
# slow_scene <場面> <hook の名前=中身>…: 答えを <dir>/answer に、終了コードとかかった秒数を <dir>/end に書く
slow_scene() {
  local dir=${work}/slow-$1 t0=${SECONDS} got rc
  shift
  fake_limit=${slow_limit}
  fakes "${dir}" "$@"
  got=$(run_fakes "${dir}")
  rc=$?
  printf '%s\n' "${got}" >"${dir}/answer"
  echo "${rc} $((SECONDS - t0))" >"${dir}/end"
}
slow_scene before "nix-managed-guard=${slow}" "gist-guard=${deny}" &
slow_scene after "ntn-auth-nudge=${slow}" "gist-guard=${deny}" &
slow_scene three "nix-managed-guard=${slow}" "ssh-agent-notice=${slow}" "xref-guard=${slow}" "gist-guard=${deny}" &

echo "== 1 本ずつ流した答えとの突き合わせ"

# parity <名前> <event> <コマンド> [<出力>]
parity() {
  local name=$1 ev=$2 in one got want h
  local -a list=("${pre[@]}") singles=() pids=()
  [[ ${ev} == PreToolUse ]] || list=("${post[@]}")
  in=$(input "${ev}" "$3" "${4-}")
  # 1 本ずつは互いに独立なので並べて流す (印の置き場は hook ごとに名前が違う)
  fresh
  rm -f "${work}"/one.*
  for h in "${list[@]}"; do
    in_home bash "${hooks}/${h}.sh" <<<"${in}" >"${work}/one.${h}" 2>/dev/null &
    pids+=("$!")
  done
  wait "${pids[@]}"
  for h in "${list[@]}"; do
    one=$(<"${work}/one.${h}")
    [[ -z ${one} ]] || singles+=("${one}")
  done
  fresh
  got=$(in_home bash "${hooks}/bash-hooks.sh" "${ev}" <<<"${in}" 2>/dev/null)
  if ((${#singles[@]} < 2)); then
    is "${name} (答え ${#singles[@]} つ)" "${got}" "${singles[0]-}"
    return
  fi
  want=$(printf '%s\n' "${singles[@]}" | jq -sc '
    ([.[].hookSpecificOutput.permissionDecision // empty]) as $d
    | (if any($d[]; . == "deny") then "deny" else ($d[0] // "") end) as $top
    | {decision: $top,
       parts: ([.[] | select(.hookSpecificOutput.permissionDecision == $top) | .hookSpecificOutput.permissionDecisionReason // empty]
               + [.[].hookSpecificOutput.additionalContext // empty] + [.[].systemMessage // empty])}')
  if jq -e --argjson want "${want}" '
      ((.hookSpecificOutput.permissionDecision // "") == $want.decision)
      and (([.hookSpecificOutput.permissionDecisionReason, .hookSpecificOutput.additionalContext, .systemMessage] | map(strings) | join("\n")) as $all
        | all($want.parts[]; . as $p | $all | contains($p)))' <<<"${got}" >/dev/null 2>&1; then
    ok "${name} (答え ${#singles[@]} つを合わせる)"
  else
    ng "${name} (答え ${#singles[@]} つを合わせる)" "得たもの: ${got:0:900}"$'\n'"期待: ${want:0:900}"
  fi
}

parity "軽いコマンド" PreToolUse 'ls -la'
parity "リダイレクトだけ" PreToolUse 'echo a >/dev/null 2>&1'
parity "空のコマンド" PreToolUse ''
parity "末尾に改行のあるコマンド" PreToolUse $'gh gist create a.txt\n\n'
parity "gist を作る" PreToolUse 'gh gist create a.txt'
parity "venv の外の install" PreToolUse 'pip install foo'
parity "op.exe の直打ち" PreToolUse 'op.exe read op://x/y/z'
parity "ssh の接続" PreToolUse 'ssh host uptime'
parity "一覧に足した道具" PreToolUse 'deploy-tool push now'
parity "素の ntn" PreToolUse 'ntn api v1/users'
parity "依存を足す" PreToolUse 'cargo add serde'
parity "止める答えが 3 つ" PreToolUse 'op.exe read x; gh gist create a.txt; pip install foo'
parity "止める答えと知らせ" PreToolUse 'ssh host true; cargo add serde; gh gist create a.txt; ntn api x'
parity "文脈が 2 つ" PreToolUse 'cargo add serde; ntn api x'
parity "打った後: 何も無い" PostToolUse 'ls' 'agent-skills'
parity "打った後: ntn の認証の失敗" PostToolUse 'pjp ticket list' 'Failed to create keychain entry'
parity "打った後: SSH の断り" PostToolUseFailure 'git fetch' $'sign_and_send_pubkey: signing failed for ED25519 "k" from agent: agent refused operation\r\n'
parity "打った後: 知らせが 2 つ" PostToolUseFailure 'git fetch; ntn api x' $'sign_and_send_pubkey: signing failed: agent refused operation\nNo auth token found for the current workspace'

echo "== 偽の hook を混ぜる"

# shellcheck disable=SC2016 # 式は、書き出した hook の中で展開する
declare -A bad=(
  ['構文の誤り']='if then ((('
  ['未定義の変数']='set -u; echo "${no_such_variable_x}"'
  ['自分を kill']='kill -9 "${BASHPID}"'
  ['壊れた JSON']='echo "{not json"'
  ['JSON だが object でない']='echo "[1,2]"'
  ['大きい出力']='head -c 100000 /dev/zero | tr "\\0" x' # pipe に収まらない (64 KB を超える)
  ['0 でない終了コード']='exit 1'
  ['set -e で落ちる']='set -eu; false; echo never'
)
for kind in "${!bad[@]}"; do
  # 止める hook の前にも後ろにも置く
  for order in "nix-managed-guard gist-guard" "ntn-auth-nudge gist-guard"; do
    read -r bad_at deny_at <<<"${order}"
    fakes "${work}/f" "${bad_at}=${bad[${kind}]}" "${deny_at}=${deny}"
    got=$(run_fakes "${work}/f")
    rc=$?
    is "${kind}の hook が ${bad_at} にあっても止める" "${rc} $(decision "${got}")" "0 deny guard-stop"
    want="⚠ 答えずに終わった hook: ${bad_at} (この検査は流れていない。ほかの hook は流れた)"
    case ${kind} in '壊れた JSON' | 'JSON だが object でない' | '大きい出力') want="" ;; esac
    is "${kind}の hook の名前を画面に出す (0 で終わったものは出さない)" "$(jq -r '.systemMessage // ""' <<<"${got}")" "${want}"
  done
done

fakes "${work}/f" "xref-guard=exit 3"
is "落ちた hook だけなら、止めずに名前だけを出す" "$(run_fakes "${work}/f")" \
  '{"systemMessage":"⚠ 答えずに終わった hook: xref-guard (この検査は流れていない。ほかの hook は流れた)"}'

fakes "${work}/f" "nix-managed-guard=${bad['壊れた JSON']}" "ssh-agent-notice=${bad['構文の誤り']}" "xref-guard=${bad['自分を kill']}" \
  "op-reason-guard=${bad['大きい出力']}" "gist-guard=${deny}" "install-iac-guard=$(answer deny second-stop)"
is "落ちる hook ばかりでも、止める答え 2 つのわけが両方残る" "$(decision "$(run_fakes "${work}/f")")" $'deny guard-stop\n\nsecond-stop'

echo "== 合わせ方"

fakes "${work}/f" "nix-managed-guard=$(answer allow a1)" "ssh-agent-notice=$(answer ask q1)" "xref-guard=$(answer defer f1)" "gist-guard=$(answer deny d1)"
is "deny が一番強い (わけは deny の分だけ)" "$(decision "$(run_fakes "${work}/f")")" "deny d1"
fakes "${work}/f" "nix-managed-guard=$(answer allow a1)" "ssh-agent-notice=$(answer ask q1)" "xref-guard=$(answer defer f1)"
is "deny が無ければ defer" "$(decision "$(run_fakes "${work}/f")")" "defer f1"
fakes "${work}/f" "nix-managed-guard=$(answer allow a1)" "ssh-agent-notice=$(answer ask q1)"
is "defer も無ければ ask" "$(decision "$(run_fakes "${work}/f")")" "ask q1"
fakes "${work}/f" "xref-guard=$(answer allow a1 '{updatedInput: {command: "first"}, additionalContext: "c1"}')" \
  "gist-guard=$(answer allow a2 '{updatedInput: {command: "second"}, additionalContext: "c2"}')"
is "updatedInput は先の答え、文脈は両方" \
  "$(run_fakes "${work}/f" | jq -c '.hookSpecificOutput | [.updatedInput.command, .additionalContext]')" '["first","c1\nc2"]'
fakes "${work}/f" "ssh-agent-notice=echo '{\"systemMessage\":\"m1\"}'" "ntn-auth-nudge=echo '{\"systemMessage\":\"m2\"}'"
is "画面の知らせだけなら hookSpecificOutput を足さない" "$(run_fakes "${work}/f")" '{"systemMessage":"m1\nm2"}'

echo "== 入力と呼び方"

big=$(head -c 2000000 /dev/zero | tr '\0' a)
got=$(printf '%s' "${big}" | jq -Rsc --arg cwd "${repo}" '{session_id: "s1", cwd: $cwd, hook_event_name: "PreToolUse", tool_name: "Bash", tool_input: {command: ("gh gist create a.txt # " + .)}}' \
  | in_home bash "${hooks}/bash-hooks.sh" PreToolUse 2>/dev/null)
is "2 MB のコマンドでも止める" "$? $(jq -r .hookSpecificOutput.permissionDecision <<<"${got}")" "0 deny"
for bad_in in '' '{' '[]' '"x"' '{"tool_name":"Bash","tool_input":"x"}' '{"tool_name":"Bash","tool_input":{"command":["a"]}}'; do
  got=$(printf '%s' "${bad_in}" | in_home bash "${hooks}/bash-hooks.sh" PreToolUse 2>/dev/null)
  is "壊れた入力 ${bad_in:0:50} で黙る" "$? ${got}" "0 "
done
got=$(input PreToolUse 'gh gist create a' | in_home bash "${hooks}/bash-hooks.sh" 2>/dev/null)
is "event を渡さなければ何もしない" "$? ${got}" "0 "
got=$(cd "${hooks}" && input PreToolUse 'gh gist create a' | in_home bash bash-hooks.sh PreToolUse 2>/dev/null)
is "/ の無いパスで起こしても隣の hook を流す" "$(jq -r .hookSpecificOutput.permissionDecision <<<"${got}")" "deny"

echo "== 起こす数"

# PATH の頭に、起きた回数を数えてから本物を起こす jq を置く
mkdir -p "${work}/bin"
real_jq=$(command -v jq)
printf '#!%s\necho x >>%q\nexec %q "$@"\n' "$(command -v bash)" "${work}/jq-calls" "${real_jq}" >"${work}/bin/jq"
chmod +x "${work}/bin/jq"
jq_calls() {
  local in
  in=$(input "$1" "$2" "${3-}")
  : >"${work}/jq-calls"
  in_home env PATH="${work}/bin:${PATH}" bash "${hooks}/bash-hooks.sh" "$1" <<<"${in}" >/dev/null 2>&1
  wc -l <"${work}/jq-calls" | tr -d ' '
}
echo '{"enable": false, "hook": {"enable": false}}' >"${home}/.local/state/dotfiles/op-reason.json"
echo '{"extraCommands": []}' >"${home}/.local/state/dotfiles/ssh-agent-notice.json"
is "打つ前の軽いコマンドで jq は 1 回" "$(jq_calls PreToolUse 'ls -la')" 1
is "打った後の軽いコマンドで jq は 0 回" "$(jq_calls PostToolUse 'ls -la' 'a b c')" 0

echo "== 並べる hook"

for ev in PreToolUse PostToolUse; do
  names=$(sed -n "/^  claude:${ev}/,/;;/p" "${hooks}/bash-hooks.sh" | tr '\n' ' ' | sed 's/.*names=(\([^)]*\)).*/\1/')
  read -r -a listed <<<"${names}"
  want=("${pre[@]}")
  [[ ${ev} == PreToolUse ]] || want=("${post[@]}")
  is "${ev} で並べる hook" "${listed[*]}" "${want[*]}"
done
for h in "${pre[@]}"; do
  [[ -f ${hooks}/${h}.sh ]] || ng "${h}.sh がある"
  if grep -qE '^[[:space:]]*trap .*EXIT' "${hooks}/${h}.sh"; then ng "${h}.sh は EXIT の trap を持たない"; fi
  if grep -vE '^[[:space:]]*#' "${hooks}/${h}.sh" | grep -E '(^|[;&|{ ])exit 2([; }]|$)' >"${work}/exit2"; then ng "${h}.sh は終了コード 2 を使わない" "$(<"${work}/exit2")"; fi
done
bootstrap=${hooks}/../../../scripts/bootstrap-claude-hook.sh
if [[ -f ${bootstrap} ]]; then
  limit=$(sed -n 's/^dotfiles_hook_limit=//p' "${hooks}/bash-hooks.sh")
  outer=$(sed -n 's/^entry_timeout=//p' "${bootstrap}")
  if ((limit + ${#pre[@]} < outer)); then ok "hook 1 本の時間切れ (${limit}) は登録の timeout (${outer}) より短い"; else ng "hook 1 本の時間切れは登録の timeout より短い" "${limit} / ${outer}"; fi
fi

echo "== 遅い hook (時間切れ)"

wait
# slow_result <場面> <名前> <切った hook の名前>
slow_result() {
  local dir=${work}/slow-$1 rc sec got
  read -r rc sec <"${dir}/end"
  got=$(<"${dir}/answer")
  is "$2止める" "${rc} $(decision "${got}")" "0 deny guard-stop"
  is "$2切った hook の名前を画面に出す" "$(jq -r '.systemMessage // ""' <<<"${got}")" \
    "⚠ 答えずに終わった hook: $3 (この検査は流れていない。ほかの hook は流れた)"
  # 1 本ずつ切ると 3 本で 45 秒、切らずに待つと 120 秒かかる
  if ((sec < 40)); then ok "$2時間切れ 1 回分で返る"; else ng "$2時間切れ 1 回分で返る" "${sec} 秒 (時間切れは ${slow_limit} 秒)"; fi
}
slow_result before "遅い hook が前にあっても、" nix-managed-guard
slow_result after "遅い hook が後ろにあっても、" ntn-auth-nudge
slow_result three "遅い hook が 3 本あっても、" nix-managed-guard・ssh-agent-notice・xref-guard
if command -v ps >/dev/null; then
  is "切った hook が起こしたプロセスも止まっている" "$(pgrep -f "^sleep 120[.]$$\$" | wc -l | tr -d ' ')" 0
fi

echo
# CI の画面には log の末尾しか出ないので、落ちた項目の名前をもう一度並べる
((fail == 0)) || printf '  FAIL %s\n' "${failed[@]}"
echo "pass=${pass} fail=${fail}"
((fail == 0))
