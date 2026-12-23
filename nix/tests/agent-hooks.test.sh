#!/usr/bin/env bash
# shellcheck shell=bash
#
# hook の入口 bash-hooks.sh を、Antigravity (agy) と Codex CLI の hook として流したときの振る舞いを確かめる (直し方は
# nix/files/agy/hooks/agy-hooks.sh・nix/files/codex/hooks/codex-hooks.sh)。Claude Code の hook としては nix/tests/bash-hooks.test.sh、入力の
# 直し方の細部は nix/tests/{agy,codex}-{pretool,nudge}-adapter.test.sh。
#
#   bash nix/tests/agent-hooks.test.sh [<nix/files のパス>]
#
# flake の checks (agent-hooks-test) が Nix のサンドボックスで流す。使うのは bash・jq・git・coreutils と、あれば ps。
#
# ## 確かめること
#
#   - 道具ごとに、決まった hook だけが決まった event の入力で流れる (下の表)。表の道具は、登録の matcher (scripts/bootstrap-{agy,codex}-hooks.sh)
#     に全部入っている (登録の script が隣にあるときだけ)
#   - agy の打つ前: 並びで最初の「止める」のわけだけを返し、後ろの遅い hook を待たない。止めるものが無ければ allow
#   - 切った hook が起こしたプロセス (孫) がパイプを握って残らない: エージェントと同じく stdout と stderr の両方をパイプで受けても、答えが決まった
#     ときも時間切れのときも、入口はすぐ返り、孫も止まっている
#   - agy の打った後: stdout は {} で、出た文を決まった順で控えに足す。次の PreInvocation が同じ文を 1 回にまとめて差し込み、控えを消す
#   - Codex: 最初の「止める」のわけと、全部の文脈を 1 つの答えにする。何も無ければ無出力。1 つの patch が触るファイルのどれかを止める hook が
#     あれば止める (前のファイルで「止める」以外の答えや壊れた答えが出ても)
#   - 落ちた hook・壊れた答えが混ざっても、ほかの hook の「止める」が返る。答えずに終わった hook の名前は、agy では止めるわけの後ろか控えに、
#     Codex では systemMessage に出す
#   - 本物の hook: まとめて流した答えが、1 本ずつ流した答えを合わせたものと同じ
#   - 何もしないコマンドでは、打つ前も打った後も jq は 1 回。控えの無い PreInvocation では 0 回
#   - 「止める」と答えた hook がある後で jq が落ちても、「止める」を返す
#   - 前の版の登録が呼ぶ口 (アダプタ): 念押しかどうかは、hook の名前でなく口で決まる
#   - 知らない event・エージェントでは黙って 0 で終わる
#
# 時間で決まる所には余裕を持たせる (混んだ機械でも同じ結果になるように)。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
files=${1:-${here}/../files}
work=$(mktemp -d "${TMPDIR:-/tmp}/agent-hooks-test.XXXXXX")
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
  if [[ $2 == "$3" ]]; then ok "$1"; else ng "$1" "得たもの: ${2:0:700}"$'\n'"期待:     ${3:0:700}"; fi
}

# 配った形: 入口・直し方・hook が 1 つの dir に並ぶ
real=${work}/real
mkdir "${real}"
cp "${files}"/{claude,agy,codex}/hooks/*.sh "${real}/"

export HOME=${work}/home XDG_STATE_HOME=${work}/home/state GIT_CONFIG_GLOBAL=/dev/null
unset HC_TERMINAL_ID CLAUDE_CONFIG_DIR CODEX_HOME SSH_AUTH_SOCK PJP_PR_ASSIGNEE
for config in .gemini/config .codex; do
  for s in pjp-{notion-profile,rust,dep-release-age,gh-pr-create,video-explainer-offer} brainstorming; do
    mkdir -p "${HOME}/${config}/skills/${s}"
    : >"${HOME}/${config}/skills/${s}/SKILL.md"
  done
done
repo=${work}/repo
dotfiles=${work}/dotfiles
git init -q "${repo}"
git -C "${repo}" remote add origin git@github.com:example/sample.git
git init -q "${dotfiles}"
git -C "${dotfiles}" remote add origin https://github.com/pollenjp/dotfiles.git
mkdir "${dotfiles}/docs"
art=${work}/art
mkdir "${art}"
pending=${art}/scratch/dotfiles-nudge.jsonl

# agy <event> <道具> <args の JSON> [<足す JSON>]・codex <event> <道具> <tool_input の JSON> [<足す JSON>]: hook の入力
agy() {
  jq -cn --arg ev "$1" --arg name "$2" --argjson args "$3" --argjson more "${4:-{\}}" --arg dir "${art}" --arg cwd "${repo}" '{
    hookEventName: $ev, conversationId: "c1", rootConversationId: "c1", artifactDirectoryPath: $dir, cwd: $cwd,
    toolCall: {id: "call_1", name: $name, args: $args}} + $more'
}
codex() {
  jq -cn --arg ev "$1" --arg name "$2" --argjson ti "$3" --argjson more "${4:-{\}}" --arg cwd "${repo}" \
    '{hook_event_name: $ev, session_id: "s1", cwd: $cwd, tool_name: $name, tool_input: $ti} + $more'
}
# entry <dir> <event> <エージェント> <入力>: エージェントと同じく、stdout と stderr の両方を (呼ぶ側の $(…) の) パイプで受ける
entry() { bash "$1/bash-hooks.sh" "$2" "$3" <<<"$4" 2>&1; }

# fakes <dir> [<hook の名前=中身>…]: 入口と、中身を渡した hook を置く (ほかは黙る hook)
hooks=(docs-guard gist-guard install-iac-guard nix-managed-guard op-reason-guard public-vocab-guard xref-guard
  lang-nudge ntn-auth-nudge pr-assignee-nudge run-through-nudge video-offer-nudge)
fakes() {
  local dir=$1 h pair
  shift
  rm -rf "${dir}"
  mkdir -p "${dir}"
  cp "${real}"/{bash,agy,codex}-hooks.sh "${dir}/"
  for h in "${hooks[@]}"; do echo 'exit 0' >"${dir}/${h}.sh"; done
  for pair in "$@"; do printf '%s\n' "${pair#*=}" >"${dir}/${pair%%=*}.sh"; done
}
# 答えを出す hook の中身: deny <わけ>・say <文>
deny() { printf 'jq -cn %q' "{hookSpecificOutput: {hookEventName: \"PreToolUse\", permissionDecision: \"deny\", permissionDecisionReason: \"$1\"}}"; }
say() { printf 'jq -cn %q' "{hookSpecificOutput: {hookEventName: \"x\", additionalContext: \"$1\"}}"; }
# jq を使わずに止める hook の中身
printf -v plain_deny 'echo %q' '{"hookSpecificOutput": {"permissionDecision": "deny", "permissionDecisionReason": "plain"}}'
# 遅い外のコマンドを $(…) の中で待つ hook の中身 (hook の下の subshell の、さらに下に sleep が残る)。秒数の端数 (この試験の PID) で見分ける
slow="x=\$(sleep 120.$$ || true)"
# 残っている、上の sleep の数 (入口が下のプロセスをたどる ps が無ければ、止められないので見ない)
leftover() {
  if command -v ps >/dev/null; then
    pgrep -f "^sleep 120[.]$$\$" | wc -l | tr -d ' '
  else
    echo 0
  fi
}

echo "== 道具ごとに流れる hook"

# 流れた hook が、自分の名前・入力の event・道具を書く
# shellcheck disable=SC2016 # 式は、書き出した hook の中で展開する
fakes "${work}/f"
for h in "${hooks[@]}"; do
  # shellcheck disable=SC2016 # 同じく hook の中で展開する
  printf 'printf "%%s:%%s:%%s\\n" %q "$(field .hook_event_name)" "$(field .tool_name)" >>%q\n' "${h}" "${work}/ran" >"${work}/f/${h}.sh"
done
# runs <エージェント> <event> <道具> <入力の JSON> <流れる hook (名前:event:道具。順は問わない)>…
# shellcheck disable=SC2034 # runs と、登録の matcher の確かめが nameref で使う
tools_agy_PreToolUse=() tools_agy_PostToolUse=() tools_codex_PreToolUse=() tools_codex_PostToolUse=()
runs() {
  local agent=$1 ev=$2 tool=$3 in=$4 got want
  local -n seen=tools_${agent}_${ev}
  shift 4
  seen+=("${tool}")
  rm -f "${work}/ran"
  entry "${work}/f" "${ev}" "${agent}" "${in}" >/dev/null
  got=$(sort "${work}/ran" 2>/dev/null | tr '\n' ' ')
  want=$(printf '%s\n' "$@" | sort | tr '\n' ' ')
  [[ $# -gt 0 ]] || want=""
  is "${agent} の ${ev} の ${tool}" "${got}" "${want}"
}
cmd='{"CommandLine":"ls"}'
runs agy PreToolUse run_command "$(agy PreToolUse run_command "${cmd}")" \
  {gist-guard,install-iac-guard,nix-managed-guard,op-reason-guard,public-vocab-guard,xref-guard}:PreToolUse:Bash
for t in write_file:Path:Write edit_file:Path:Edit write_to_file:TargetFile:Write replace_file_content:TargetFile:Edit multi_replace_file_content:TargetFile:Edit; do
  IFS=: read -r tool key as <<<"${t}"
  runs agy PreToolUse "${tool}" "$(agy PreToolUse "${tool}" "{\"${key}\":\"a.md\"}")" {docs-guard,nix-managed-guard}:"PreToolUse:${as}"
done
runs agy PreToolUse mcp_x_create_gist "$(agy PreToolUse mcp_x_create_gist '{}')" gist-guard:PreToolUse:mcp__x_create_gist
runs agy PostToolUse run_command "$(agy PostToolUse run_command "${cmd}")" \
  {lang-nudge,ntn-auth-nudge}:PreToolUse:Bash {ntn-auth-nudge,pr-assignee-nudge,video-offer-nudge}:PostToolUse:Bash
runs agy PostToolUse write_to_file "$(agy PostToolUse write_to_file '{"TargetFile":"a.md"}')" video-offer-nudge:PostToolUse:Write
runs agy PostToolUse write_file "$(agy PostToolUse write_file '{"Path":"a.md"}')" video-offer-nudge:PostToolUse:Write
for t in read_file:Path view_file:AbsolutePath; do
  runs agy PostToolUse "${t%:*}" "$(agy PostToolUse "${t%:*}" "{\"${t#*:}\":\"${HOME}/.gemini/config/skills/brainstorming/SKILL.md\"}")" run-through-nudge:PostToolUse:Skill
done
for tool in Bash shell exec_command shell_command; do
  runs codex PreToolUse "${tool}" "$(codex PreToolUse "${tool}" '{"command":"ls"}')" \
    {xref-guard,gist-guard,install-iac-guard,nix-managed-guard,op-reason-guard,public-vocab-guard,lang-nudge,ntn-auth-nudge}:PreToolUse:Bash
  runs codex PostToolUse "${tool}" "$(codex PostToolUse "${tool}" '{"command":"cat ~/.codex/skills/brainstorming/SKILL.md"}')" \
    {pr-assignee-nudge,video-offer-nudge,ntn-auth-nudge}:PostToolUse:Bash run-through-nudge:PostToolUse:Skill
done
for t in Write:Write write_file:Write write_to_file:Write Edit:Edit MultiEdit:Edit NotebookEdit:Edit edit_file:Edit replace_file_content:Edit multi_replace_file_content:Edit; do
  runs codex PreToolUse "${t%:*}" "$(codex PreToolUse "${t%:*}" '{"path":"a.md"}')" {docs-guard,nix-managed-guard}:"PreToolUse:${t#*:}"
done
patch='{"command":"*** Begin Patch\n*** Add File: a.md\n+x\n*** Update File: b.md\n*** End Patch"}'
runs codex PreToolUse apply_patch "$(codex PreToolUse apply_patch "${patch}")" {docs-guard,nix-managed-guard}:PreToolUse:{Write,Edit}
runs codex PostToolUse apply_patch "$(codex PostToolUse apply_patch "${patch}")" video-offer-nudge:PostToolUse:Write
runs codex PreToolUse mcp__x__create_gist "$(codex PreToolUse mcp__x__create_gist '{}')" gist-guard:PreToolUse:mcp__x__create_gist
runs codex PostToolUse update_plan "$(codex PostToolUse update_plan '{}')"
unset 'tools_codex_PostToolUse[-1]'

# 登録の matcher は、上の表の道具を全部拾う
for agent in agy codex; do
  script=${files}/../scripts/bootstrap-${agent}-hooks.sh
  [[ -f ${script} ]] || continue
  eval "$(grep -E "^(shell|pre|post)_matcher=" "${script}")"
  for ev in PreToolUse PostToolUse; do
    # shellcheck disable=SC2178 # nameref
    declare -n seen=tools_${agent}_${ev}
    # shellcheck disable=SC2154 # 上の eval が入れる
    [[ ${ev} == PreToolUse ]] && matcher=${pre_matcher} || matcher=${post_matcher}
    missed=$(printf '%s\n' "${seen[@]}" | grep -vxE "${matcher}")
    is "${agent} の ${ev} の登録の matcher は、流す hook のある道具を全部拾う" "${missed}" ""
  done
done

echo "== agy の答え"

in=$(agy PreToolUse run_command "${cmd}")
fakes "${work}/f"
is "止めるものが無ければ allow" "$(entry "${work}/f" PreToolUse agy "${in}")" '{"decision":"allow"}'
fakes "${work}/f" "install-iac-guard=$(deny first)" "xref-guard=$(deny second)"
is "最初の「止める」のわけだけを返す" "$(entry "${work}/f" PreToolUse agy "${in}")" '{"decision":"deny","reason":"first"}'
fakes "${work}/f" "gist-guard=sleep 1; $(deny quick)" "public-vocab-guard=${slow}" "xref-guard=${slow}"
t0=${SECONDS}
is "止めると決まれば、後ろの遅い hook を待たない" "$(entry "${work}/f" PreToolUse agy "${in}") $((SECONDS - t0 < 60))" '{"decision":"deny","reason":"quick"} 1'
is "切った hook が起こしたプロセスも止まっている" "$(leftover)" 0
fakes "${work}/f" "gist-guard=${slow}" "xref-guard=${plain_deny}"
sed -i.bak 's/^dotfiles_hook_limit=.*/dotfiles_hook_limit=8/' "${work}/f/bash-hooks.sh"
t0=${SECONDS}
is "時間切れの hook があっても「止める」を返し、残ったプロセスを待たない" \
  "$(entry "${work}/f" PreToolUse agy "${in}" | jq -r '.decision, .reason') $((SECONDS - t0 < 60))" \
  $'deny\nplain\n\n⚠ 答えずに終わった hook: gist-guard (この検査は流れていない。ほかの hook は流れた) 1'
is "時間切れの hook が起こしたプロセスも止まっている" "$(leftover)" 0
rm -rf "${art:?}/scratch"
fakes "${work}/f" "gist-guard=exit 3" "nix-managed-guard=echo '{broken'" "xref-guard=$(deny stop)"
is "落ちた hook・壊れた答えが前にあっても止め、名前をわけの後ろに書く" "$(entry "${work}/f" PreToolUse agy "${in}" | jq -r '.decision, .reason')" \
  $'deny\nstop\n\n⚠ 答えずに終わった hook: gist-guard (この検査は流れていない。ほかの hook は流れた)'
is "名前をわけに書いたら、控えには書かない" "$(cat "${pending}" 2>/dev/null)" ""
fakes "${work}/f" "gist-guard=exit 3"
is "落ちた hook だけなら allow" "$(entry "${work}/f" PreToolUse agy "${in}")" '{"decision":"allow"}'
is "そのときは名前を控えに書く" "$(jq -r .message "${pending}")" "⚠ 答えずに終わった hook: gist-guard (この検査は流れていない。ほかの hook は流れた)"

rm -rf "${art:?}/scratch"
post=$(agy PostToolUse run_command "${cmd}")
fakes "${work}/f" "lang-nudge=$(say l)" "ntn-auth-nudge=$(say n)" "pr-assignee-nudge=$(say p)" "video-offer-nudge=$(say v)"
is "打った後の stdout は {}" "$(entry "${work}/f" PostToolUse agy "${post}")" '{}'
is "出た文を、決まった順で控えに足す" "$(jq -c '[.nudge, .toolCallId, .message]' "${pending}" | tr '\n' ' ')" \
  '["lang-nudge","call_1","l"] ["ntn-auth-nudge","call_1","n"] ["ntn-auth-nudge","call_1","n"] ["pr-assignee-nudge","call_1","p"] ["video-offer-nudge","call_1","v"] '
inv=$(jq -cn --arg dir "${art}" '{hookEventName: "PreInvocation", artifactDirectoryPath: $dir, invocationNum: 1, lastUserInput: "\"artifactDirectoryPath\":\"/etc\""}')
is "PreInvocation が、同じ文を 1 回にまとめて差し込む" "$(entry "${work}/f" PreInvocation agy "${inv}")" '{"injectSteps":[{"systemMessage":{"systemMessage":"l\nn\np\nv"}}]}'
is "差し込んだ控えは消え、次は {}" "$(entry "${work}/f" PreInvocation agy "${inv}") $(ls "${art}/scratch")" '{} '

# 頭の何回かだけ本物を起こし、その後は落ちる jq
mkdir -p "${work}/fail"
# shellcheck disable=SC2016 # 式は、書き出した script の中で展開する
printf '#!%s\necho x >>%q\n(($(wc -l <%q) <= JQ_WORKS)) || exit 5\nexec %q "$@"\n' \
  "$(command -v bash)" "${work}/fail/calls" "${work}/fail/calls" "$(command -v jq)" >"${work}/fail/jq"
chmod +x "${work}/fail/jq"
# broken_jq <動く回数> <event> <エージェント> <入力>
broken_jq() {
  : >"${work}/fail/calls"
  JQ_WORKS=$1 PATH="${work}/fail:${PATH}" entry "${work}/f" "$2" "$3" "$4"
}
fakes "${work}/f" "gist-guard=exit 3" "xref-guard=${plain_deny}"
is "名前を足す jq が落ちても、「止める」を返す" "$(broken_jq 2 PreToolUse agy "${in}")" '{"decision":"deny","reason":"plain"}'
is "答えを直す jq が落ちても、「止める」を返す" "$(broken_jq 1 PreToolUse agy "${in}")" '{"decision":"deny","reason":"blocked by guard"}'

echo "== Codex の答え"

in=$(codex PreToolUse Bash '{"command":"ls"}')
fakes "${work}/f"
is "何も無ければ無出力" "$(entry "${work}/f" PreToolUse codex "${in}")" ""
fakes "${work}/f" "gist-guard=$(deny first)" "public-vocab-guard=$(deny second)" "xref-guard=exit 3" "nix-managed-guard=echo '{broken'" \
  "lang-nudge=$(say l)" "ntn-auth-nudge=$(say n)"
is "最初の「止める」のわけ・全部の文脈・落ちた hook の名前を 1 つの答えにする" "$(entry "${work}/f" PreToolUse codex "${in}")" \
  '{"systemMessage":"⚠ 答えずに終わった hook: xref-guard (この検査は流れていない。ほかの hook は流れた)","hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"first","additionalContext":"l\nn"}}'
fakes "${work}/f" "pr-assignee-nudge=$(say p)" "ntn-auth-nudge=$(say n)"
is "打った後は文脈だけ" "$(entry "${work}/f" PostToolUse codex "$(codex PostToolUse Bash '{"command":"ls"}')")" \
  '{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":"p\nn"}}'
# shellcheck disable=SC2016 # 式は、書き出した hook の中で展開する
fakes "${work}/f" "nix-managed-guard=[[ \$(field '.tool_input.file_path // .tool_input.notebook_path') != */b.md ]] || $(deny b)"
is "patch の 2 つ目のファイルだけを止める hook でも止める" "$(entry "${work}/f" PreToolUse codex "$(codex PreToolUse apply_patch "${patch}")" | jq -r .hookSpecificOutput.permissionDecisionReason)" b
# 1 つ目のファイルに「止める」以外の答えを出しても、2 つ目のファイルを見る
for first in '{"hookSpecificOutput":{"permissionDecision":"allow"}}' '{"systemMessage":"x"}' '{broken' '[1]'; do
  # shellcheck disable=SC2016 # 式は、書き出した hook の中で展開する
  printf -v body 'case $(field ".tool_input.file_path // .tool_input.notebook_path") in */a.md) echo %q ;; *) %s ;; esac' "${first}" "${plain_deny}"
  fakes "${work}/f" "docs-guard=${body}"
  is "1 つ目のファイルの答えが ${first} でも、2 つ目を止める" \
    "$(entry "${work}/f" PreToolUse codex "$(codex PreToolUse apply_patch "${patch}")" | jq -r .hookSpecificOutput.permissionDecisionReason)" plain
done
fakes "${work}/f" "gist-guard=exit 3" "xref-guard=${plain_deny}"
is "答えを合わせる jq が落ちても、「止める」を返す" "$(broken_jq 2 PreToolUse codex "${in}")" \
  '{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"plain"}}'

echo "== 1 本ずつ流した答えとの突き合わせ (本物の hook)"

for command in 'ls -la' 'gh gist create a.txt' 'op.exe read x; gh gist create a.txt; pip install foo' 'cargo add serde; ntn api x' 'gh pr create -t x'; do
  # agy の打つ前: 並びで最初の「止める」
  in=$(agy PreToolUse run_command "$(jq -cn --arg c "${command}" '{CommandLine: $c}')")
  want='{"decision":"allow"}'
  for h in gist-guard install-iac-guard nix-managed-guard op-reason-guard public-vocab-guard xref-guard; do
    one=$(bash "${real}/agy-pretool-adapter.sh" "${real}/${h}.sh" <<<"${in}")
    [[ ${one} == '{"decision":"allow"}' ]] || {
      want=${one}
      break
    }
  done
  is "agy の打つ前: ${command}" "$(entry "${real}" PreToolUse agy "${in}")" "${want}"
  # agy の打った後: 控えの中身
  in=$(agy PostToolUse run_command "$(jq -cn --arg c "${command}" '{CommandLine: $c}')" '{"result":"https://github.com/o/r/pull/1\nNo auth token found"}')
  rm -rf "${art:?}/scratch" "${XDG_STATE_HOME}"
  for h in lang-nudge:PreToolUse ntn-auth-nudge:PreToolUse ntn-auth-nudge:PostToolUse pr-assignee-nudge:PostToolUse video-offer-nudge:PostToolUse; do
    bash "${real}/agy-nudge-adapter.sh" "${real}/${h%:*}.sh" --event "${h#*:}" <<<"${in}" >/dev/null
  done
  want=$(cat "${pending}" 2>/dev/null)
  rm -rf "${art:?}/scratch" "${XDG_STATE_HOME}"
  entry "${real}" PostToolUse agy "${in}" >/dev/null
  is "agy の打った後: ${command}" "$(cat "${pending}" 2>/dev/null)" "${want}"
  # Codex の打つ前: 最初の「止める」と、全部の文脈
  in=$(codex PreToolUse Bash "$(jq -cn --arg c "${command}" '{command: $c}')")
  rm -rf "${XDG_STATE_HOME}"
  want=$({
    for h in xref-guard gist-guard install-iac-guard nix-managed-guard op-reason-guard public-vocab-guard; do bash "${real}/codex-pretool-adapter.sh" "${real}/${h}.sh" <<<"${in}"; done
    for h in lang-nudge ntn-auth-nudge; do bash "${real}/codex-nudge-adapter.sh" "${real}/${h}.sh" <<<"${in}"; done
  } | jq -sc '[.[].hookSpecificOutput] | [([.[].permissionDecisionReason // empty] | first), ([.[].additionalContext // empty] | join("\n"))]')
  rm -rf "${XDG_STATE_HOME}"
  is "Codex の打つ前: ${command}" "$(entry "${real}" PreToolUse codex "${in}" | jq -sc '(.[0].hookSpecificOutput // {}) | [.permissionDecisionReason, .additionalContext // ""]')" "${want}"
done
is "agy の public な dotfiles の docs/ への書き込みは止まる" \
  "$(entry "${real}" PreToolUse agy "$(agy PreToolUse write_to_file "$(jq -cn --arg p "${dotfiles}/docs/a.md" '{TargetFile: $p}')")" | jq -r .decision)" deny
is "Codex の apply_patch でも止まる" \
  "$(entry "${real}" PreToolUse codex "$(codex PreToolUse apply_patch '{"command":"*** Begin Patch\n*** Add File: docs/a.md\n+x\n*** End Patch"}' "$(jq -cn --arg d "${dotfiles}" '{cwd: $d}')")" | jq -r .hookSpecificOutput.permissionDecision)" deny

echo "== 起こす数"

# PATH の頭に、起きた回数を数えてから本物を起こす jq を置く
mkdir -p "${work}/bin"
printf '#!%s\necho x >>%q\nexec %q "$@"\n' "$(command -v bash)" "${work}/jq-calls" "$(command -v jq)" >"${work}/bin/jq"
chmod +x "${work}/bin/jq"
jq_calls() { # <event> <エージェント> <入力>
  : >"${work}/jq-calls"
  PATH="${work}/bin:${PATH}" entry "${real}" "$1" "$2" "$3" >/dev/null
  wc -l <"${work}/jq-calls" | tr -d ' '
}
rm -rf "${art:?}/scratch"
is "agy の打つ前" "$(jq_calls PreToolUse agy "$(agy PreToolUse run_command '{"CommandLine":"ls -la","Cwd":"'"${repo}"'"}')")" 1
is "agy の打った後" "$(jq_calls PostToolUse agy "$(agy PostToolUse run_command '{"CommandLine":"ls -la"}' '{"result":"a b c"}')")" 1
is "agy の控えの無い PreInvocation" "$(jq_calls PreInvocation agy "${inv}")" 0
is "Codex の打つ前" "$(jq_calls PreToolUse codex "$(codex PreToolUse Bash '{"command":"ls -la"}')")" 1
is "Codex の打った後" "$(jq_calls PostToolUse codex "$(codex PostToolUse Bash '{"command":"ls -la"}' '{"tool_response":"a b c"}')")" 1

echo "== 前の版の登録が呼ぶ口"

# 念押しでない名前の hook (渡された設定の dir・エージェントの名前・ファイルを文にする) と、念押しの名前の guard
# shellcheck disable=SC2016 # 式は、書き出した hook の中で展開する
printf 'jq -cn --arg c "${CLAUDE_CONFIG_DIR-} ${PJP_HOOK_AGENT-} $(field .tool_input.file_path)" %q\n' \
  '{hookSpecificOutput: {hookEventName: "x", additionalContext: $c}}' >"${work}/plain.sh"
# shellcheck disable=SC2016
printf 'jq -cn --arg c "${CLAUDE_CONFIG_DIR-none}" %q\n' \
  '{hookSpecificOutput: {permissionDecision: "deny", permissionDecisionReason: $c}}' >"${work}/plain-nudge.sh"
rm -rf "${art:?}/scratch"
bash "${real}/agy-nudge-adapter.sh" "${work}/plain.sh" <<<"$(agy PostToolUse run_command "${cmd}")" >/dev/null
is "agy の念押しの口は、名前によらず設定の dir を渡す" "$(jq -r .message "${pending}")" "${HOME}/.gemini/config agy "
two='{"command":"*** Begin Patch\n*** Add File: /a.md\n+x\n*** Add File: /b.md\n+x\n*** End Patch"}'
is "Codex の念押しの口は、名前によらず設定の dir を渡し、全部のファイルに流す" \
  "$(bash "${real}/codex-nudge-adapter.sh" "${work}/plain.sh" <<<"$(codex PostToolUse apply_patch "${two}")" | jq -r .hookSpecificOutput.additionalContext)" \
  "${HOME}/.codex codex /a.md"$'\n'"${HOME}/.codex codex /b.md"
is "guard の口は、名前によらず設定の dir を渡さない" \
  "$(bash "${real}/agy-pretool-adapter.sh" "${work}/plain-nudge.sh" <<<"$(agy PreToolUse run_command "${cmd}")" | jq -r .reason)" none

echo "== 呼び方"

for args in 'PreToolUse nope' 'PreInvocation codex' 'Stop agy'; do
  # shellcheck disable=SC2086 # 引数の並び
  is "${args} では黙って 0 で終わる" "$(bash "${real}/bash-hooks.sh" ${args} <<<"${in}" 2>/dev/null) $?" " 0"
done
for bad in '' '{' '[]' '{"toolCall":null}'; do
  is "壊れた入力 ${bad} では allow・{}・無出力" \
    "$(entry "${real}" PreToolUse agy "${bad}") $(entry "${real}" PostToolUse agy "${bad}") $(entry "${real}" PreInvocation agy "${bad}") $(entry "${real}" PreToolUse codex "${bad}")" \
    '{"decision":"allow"} {} {} '
done

echo
# CI の画面には log の末尾しか出ないので、落ちた項目の名前をもう一度並べる
((fail == 0)) || printf '  FAIL %s\n' "${failed[@]}"
echo "pass=${pass} fail=${fail}"
((fail == 0))
