#!/usr/bin/env bash
# shellcheck shell=bash
#
# 入口 bash-hooks.sh が hook を 1 本だけ流す形 (前の版の登録が呼ぶ口 nix/files/codex/hooks/codex-nudge-adapter.sh) で、入力と答えの直し方
# (nix/files/codex/hooks/codex-hooks.sh) を確かめる。まとめて流す形は nix/tests/agent-hooks.test.sh。
#
#   bash nix/tests/codex-nudge-adapter.test.sh [<nix/files/codex/hooks のパス> <nix/files/claude/hooks のパス>]
#
# ## 確かめること
#
#   - Bash・shell・exec_command・shell_command が Bash に直る (command の配列・cmd も)。PostToolUse では tool_response
#     (文字列・stdout などを持つ object) が tool_response.stdout に入り、PreToolUse では tool_response を付けない
#   - apply_patch の patch の「*** Add File:」ごとに Write (type create・cwd から解決) にして流し、文をつなぐ。PreToolUse では流さない
#   - nudge の additionalContext を、入力の event 名の hookSpecificOutput で返す。nudge が黙れば何も出さない
#   - nudge には CLAUDE_CONFIG_DIR=${CODEX_HOME:-~/.codex} と PJP_HOOK_AGENT=codex が渡る
#   - 対象外のツール・不正 JSON では何も出さずに exit 0。落ちた nudge は名前を systemMessage で知らせる
#   - PostToolUse のシェルのコマンドが Codex の skill の置き場の <名前>/SKILL.md を読めば、名前ごとに Skill (success は exit_code が 0 か)
#     も流す (~/.codex・$CODEX_HOME・展開した CODEX_HOME の字。ほかの置き場・PreToolUse では流さない)
#   - 本物の pr-assignee-nudge.sh・video-offer-nudge.sh・lang-nudge.sh・run-through-nudge.sh・ntn-auth-nudge.sh と結合し、Codex の入力から念押しが返る。
#     調べただけのコマンド (git grep 'gh pr create') の出力に gh の文と PR の URL があっても、前の 2 つは黙る

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
agent_hooks=${1:-${here}/../files/codex/hooks}
claude_hooks=${2:-${here}/../files/claude/hooks}

work=$(mktemp -d "${TMPDIR:-/tmp}/codex-nudge-adapter-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

# 配った形 (入口・直し方・hook が 1 つの dir に並ぶ) にして流す
mkdir "${work}/hooks"
cp "${claude_hooks}"/*.sh "${agent_hooks}"/*.sh "${work}/hooks/"
adapter=${work}/hooks/codex-nudge-adapter.sh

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

export HOME="${work}/home"
mkdir -p "${HOME}"
# 試験を流す会話が hc の端末の中でも、その端末を見に行かせない
unset HC_TERMINAL_ID
unset CODEX_HOME

# 受け取った入力を 1 行ずつ足して記録し、file_path か command を含む文を返す偽 nudge
fake="${work}/fake-nudge.sh"
cat >"${fake}" <<EOF
#!${BASH}
in=\$(cat)
printf '%s\n' "\${in}" >>"${work}/captured.jsonl"
printf '%s\n%s\n' "\${CLAUDE_CONFIG_DIR:-}" "\${PJP_HOOK_AGENT:-}" >"${work}/captured.env"
jq -c '{hookSpecificOutput: {hookEventName: "X", additionalContext: ("seen " + (.tool_input.file_path // .tool_input.command))}}' <<<"\${in}"
EOF
chmod +x "${fake}"
fake_quiet="${work}/fake-quiet.sh"
printf '#!%s\ncat >/dev/null\n' "${BASH}" >"${fake_quiet}"
fake_fail="${work}/fake-fail.sh"
printf '#!%s\nexit 1\n' "${BASH}" >"${fake_fail}"
chmod +x "${fake_quiet}" "${fake_fail}"

run() { # <nudge> <入力の JSON>
  rm -f "${work}/captured.jsonl"
  bash "${adapter}" "$1" <<<"$2"
}

# 1. Bash の PostToolUse (tool_response が文字列)
out=$(run "${fake}" '{"hook_event_name":"PostToolUse","session_id":"s1","cwd":"/repo","tool_name":"Bash","tool_input":{"command":"gh pr create"},"tool_response":"https://github.com/o/r/pull/1\n"}')
rc=$?
want='{"cwd":"/repo","hook_event_name":"PostToolUse","session_id":"s1","tool_input":{"command":"gh pr create"},"tool_name":"Bash","tool_response":{"stdout":"https://github.com/o/r/pull/1\n"}}'
if [[ ${rc} == 0 && $(jq -cS . "${work}/captured.jsonl") == "${want}" ]] \
  && [[ $(jq -c . <<<"${out}") == '{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":"seen gh pr create"}}' ]]; then
  ok "Bash の PostToolUse を直して流し、文を PostToolUse の hookSpecificOutput で返す"
else
  ng "Bash の PostToolUse" "rc=${rc} out=${out} captured=$(cat "${work}/captured.jsonl" 2>/dev/null)"
fi
if [[ $(sed -n 1p "${work}/captured.env") == "${HOME}/.codex" && $(sed -n 2p "${work}/captured.env") == codex ]]; then
  ok "nudge に CLAUDE_CONFIG_DIR=~/.codex と PJP_HOOK_AGENT=codex が渡る"
else
  ng "nudge の環境" "$(cat "${work}/captured.env")"
fi
CODEX_HOME="${work}/ch" bash "${adapter}" "${fake}" <<<'{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"ls"}}' >/dev/null
if [[ $(sed -n 1p "${work}/captured.env") == "${work}/ch" ]]; then
  ok "CODEX_HOME があればそれを CLAUDE_CONFIG_DIR にする"
else
  ng "CODEX_HOME" "$(cat "${work}/captured.env")"
fi

# 2. ほかのシェルの名前・tool_response の object・command の配列
out=$(run "${fake}" '{"hook_event_name":"PostToolUse","tool_name":"exec_command","tool_input":{"cmd":["gh","pr","create"]},"tool_response":{"stdout":"a","stderr":"b","exit_code":0}}')
if [[ $(jq -c '[.tool_name, .tool_input.command, .tool_response.stdout]' "${work}/captured.jsonl") == '["Bash","gh pr create","a\nb"]' ]]; then
  ok "exec_command の cmd の配列と tool_response の stdout・stderr を直す"
else
  ng "exec_command" "$(cat "${work}/captured.jsonl")"
fi
out=$(run "${fake}" '{"hook_event_name":"PostToolUse","tool_name":"shell","tool_input":{"command":"x"},"tool_response":{"aggregated_output":"agg"}}')
if [[ $(jq -r '.tool_response.stdout' "${work}/captured.jsonl") == agg ]]; then
  ok "tool_response の aggregated_output も stdout に入れる"
else
  ng "aggregated_output" "$(cat "${work}/captured.jsonl")"
fi

# 3. PreToolUse には tool_response を付けない
out=$(run "${fake}" '{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"cargo new x"}}')
if [[ $(jq -c 'has("tool_response")' "${work}/captured.jsonl") == false && $(jq -r '.hookSpecificOutput.hookEventName' <<<"${out}") == PreToolUse ]]; then
  ok "PreToolUse は tool_response を付けず、PreToolUse の hookSpecificOutput で返す"
else
  ng "PreToolUse" "out=${out} captured=$(cat "${work}/captured.jsonl")"
fi

# 4. apply_patch
patch=$'*** Begin Patch\n*** Add File: docs/adr/001_x/README.md\n+# x\n*** Update File: a.txt\n@@\n-a\n+b\n*** Add File: /abs/docs/superpowers/specs/2026-12-09-x-design.md\n+y\n*** End Patch'
in=$(jq -cn --arg p "${patch}" '{hook_event_name: "PostToolUse", cwd: "/repo", tool_name: "apply_patch", tool_input: {command: $p}, tool_response: "Success"}')
out=$(run "${fake}" "${in}")
if [[ $(jq -sc 'map([.tool_name, .tool_input.file_path, .tool_response.type])' "${work}/captured.jsonl") == '[["Write","/repo/docs/adr/001_x/README.md","create"],["Write","/abs/docs/superpowers/specs/2026-12-09-x-design.md","create"]]' ]] \
  && [[ $(jq -r '.hookSpecificOutput.additionalContext' <<<"${out}") == $'seen /repo/docs/adr/001_x/README.md\nseen /abs/docs/superpowers/specs/2026-12-09-x-design.md' ]]; then
  ok "apply_patch の Add File ごとに Write (create) にして流し、文をつなぐ (Update File は流さない)"
else
  ng "apply_patch" "out=${out} captured=$(cat "${work}/captured.jsonl" 2>/dev/null)"
fi
in=$(jq -cn --arg p "${patch}" '{hook_event_name: "PreToolUse", tool_name: "apply_patch", tool_input: {command: $p}}')
out=$(run "${fake}" "${in}")
if [[ -z ${out} && ! -e "${work}/captured.jsonl" ]]; then
  ok "PreToolUse の apply_patch は流さない"
else
  ng "PreToolUse の apply_patch" "${out}"
fi

# 5. 黙る・失敗
for nudge in "${fake_quiet}" "${fake_fail}"; do
  want=""
  [[ ${nudge} == "${fake_quiet}" ]] || want="⚠ 答えずに終わった hook: fake-fail (この検査は流れていない。ほかの hook は流れた)"
  out=$(run "${nudge}" '{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"ls"},"tool_response":"x"}')
  rc=$?
  if [[ ${rc} == 0 && $(jq -r 'if keys == ["systemMessage"] then .systemMessage else . end' <<<"${out}") == "${want}" ]]; then
    ok "nudge が $(basename "${nudge}" .sh) なら ${want:-何も出さず} exit 0"
  else
    ng "nudge $(basename "${nudge}")" "rc=${rc} out=${out}"
  fi
done
for case_ in '{"hook_event_name":"PostToolUse","tool_name":"update_plan","tool_input":{}}' '{"hook_event_name":"Stop"}' 'not json'; do
  out=$(run "${fake}" "${case_}")
  rc=$?
  if [[ ${rc} == 0 && -z ${out} && ! -e "${work}/captured.jsonl" ]]; then
    ok "入力 ${case_:0:40}… は流さずに exit 0"
  else
    ng "入力 ${case_}" "rc=${rc} out=${out}"
  fi
done

# 6. 本物の nudge と結合
for s in pjp-gh-pr-create pjp-video-explainer-offer pjp-rust; do
  mkdir -p "${HOME}/.codex/skills/${s}"
  echo x >"${HOME}/.codex/skills/${s}/SKILL.md"
done
out=$(bash "${adapter}" "${claude_hooks}/pr-assignee-nudge.sh" <<<'{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"gh pr create -t x -b y"},"tool_response":"https://github.com/o/r/pull/9\n"}')
if [[ $(jq -r '.hookSpecificOutput.additionalContext' <<<"${out}") == "[assignee]"*"https://github.com/o/r/pull/9"* ]]; then
  ok "本物の pr-assignee-nudge.sh の念押しが返る"
else
  ng "pr-assignee-nudge.sh との結合" "${out}"
fi
in=$(jq -cn '{hook_event_name: "PostToolUse", session_id: "s", tool_name: "shell", tool_input: {command: ["bash", "-lc", "git grep -n \u0027gh pr create\u0027"]}, tool_response: "x.sh:178: pull request update failed\nhttps://github.com/o/r/pull/9\n"}')
out=$(for n in pr-assignee video-offer; do bash "${adapter}" "${claude_hooks}/${n}-nudge.sh" <<<"${in}"; done)
if [[ -z ${out} ]]; then
  ok "gh pr create の字があるだけのコマンドでは、出力に何があっても黙る"
else
  ng "字があるだけのコマンド" "${out}"
fi
in=$(jq -cn --arg p $'*** Begin Patch\n*** Add File: docs/superpowers/specs/2026-12-09-x-design.md\n+x\n*** End Patch' '{hook_event_name: "PostToolUse", session_id: "s", cwd: "/repo", tool_name: "apply_patch", tool_input: {command: $p}, tool_response: "ok"}')
out=$(bash "${adapter}" "${claude_hooks}/video-offer-nudge.sh" <<<"${in}")
if [[ $(jq -r '.hookSpecificOutput.additionalContext' <<<"${out}") == "[解説動画] 設計の文書を作った (/repo/docs/superpowers/specs/2026-12-09-x-design.md)"* ]]; then
  ok "本物の video-offer-nudge.sh が apply_patch で作った spec に念押しを返す"
else
  ng "video-offer-nudge.sh との結合" "${out}"
fi
out=$(bash "${adapter}" "${claude_hooks}/lang-nudge.sh" <<<'{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"cargo new demo"}}')
msg=$(jq -r '.hookSpecificOutput.additionalContext' <<<"${out}")
if [[ ${msg} == "[言語の skill] Rust の作業は、\`pjp-rust\` skill を読んでから"* && ${msg} != *"Skill tool"* && ${msg} != *CLAUDE.md* ]]; then
  ok "本物の lang-nudge.sh が PreToolUse で、Claude Code 固有の言い方なしの念押しを返す"
else
  ng "lang-nudge.sh との結合" "${out}"
fi

# 7. SKILL.md を読むコマンド → Skill も流す
# shellcheck disable=SC2016 # Codex のコマンドの字 ($CODEX_HOME は展開しない)
cmd='sed -n 1,200p ~/.codex/skills/writing-plans/SKILL.md && cat "$CODEX_HOME/skills/brainstorming/SKILL.md" ~/.codex/skills/brainstorming/SKILL.md; cat /repo/.agents/skills/other/SKILL.md'
in=$(jq -cn --arg c "${cmd}" '{hook_event_name: "PostToolUse", session_id: "s", cwd: "/repo", tool_name: "exec_command", tool_input: {cmd: $c}, tool_response: {exit_code: 0, stdout: "x"}}')
run "${fake}" "${in}" >/dev/null
got=$(jq -c 'select(.tool_name == "Skill") | [.tool_input.skill, .tool_response.success]' "${work}/captured.jsonl" 2>/dev/null | paste -sd' ')
bashes=$(jq -c 'select(.tool_name == "Bash")' "${work}/captured.jsonl" 2>/dev/null | wc -l)
if [[ ${got} == '["brainstorming",true] ["writing-plans",true]' && ${bashes} == 1 ]]; then
  ok "\~/.codex・\$CODEX_HOME の skill の SKILL.md を読むコマンドで、名前ごとに 1 つ Skill を流す (ほかの置き場は流さない)"
else
  ng "SKILL.md を読むコマンドの Skill" "got=${got} bashes=${bashes} captured=$(cat "${work}/captured.jsonl" 2>/dev/null)"
fi
in=$(jq -cn '{hook_event_name: "PostToolUse", tool_name: "Bash", tool_input: {command: "cat ~/.codex/skills/brainstorming/SKILL.md"}, tool_response: {exit_code: 1, stderr: "No such file"}}')
run "${fake}" "${in}" >/dev/null
got=$(jq -c 'select(.tool_name == "Skill") | .tool_response.success' "${work}/captured.jsonl" 2>/dev/null)
in=$(jq -cn '{hook_event_name: "PreToolUse", tool_name: "Bash", tool_input: {command: "cat ~/.codex/skills/brainstorming/SKILL.md"}}')
run "${fake}" "${in}" >/dev/null
pre=$(jq -c 'select(.tool_name == "Skill")' "${work}/captured.jsonl" 2>/dev/null)
if [[ ${got} == false && -z ${pre} ]]; then
  ok "exit_code が 0 でなければ success false、PreToolUse では Skill を流さない"
else
  ng "失敗と PreToolUse の Skill" "got=${got} pre=${pre}"
fi
custom="${work}/codex-home"
in=$(jq -cn --arg c "cat ${custom}/skills/using-git-worktrees/SKILL.md" '{hook_event_name: "PostToolUse", tool_name: "Bash", tool_input: {command: $c}, tool_response: "x"}')
rm -f "${work}/captured.jsonl"
CODEX_HOME=${custom} bash "${adapter}" "${fake}" <<<"${in}" >/dev/null
got=$(jq -r 'select(.tool_name == "Skill") | .tool_input.skill' "${work}/captured.jsonl" 2>/dev/null)
if [[ ${got} == using-git-worktrees ]]; then
  ok "CODEX_HOME を展開したパスの SKILL.md も拾う"
else
  ng "展開した CODEX_HOME" "got=${got}"
fi

# 7b. 本物の ntn-auth-nudge.sh と結合: 打つ前 (PreToolUse) と、0 以外で終わったコマンドの出力の認証の失敗 (PostToolUse) に、Skill tool の
#     言い方なしの念押しを返す (XDG_STATE_HOME で印の置き場を試験の中に閉じる)
mkdir -p "${HOME}/.codex/skills/pjp-notion-profile"
echo x >"${HOME}/.codex/skills/pjp-notion-profile/SKILL.md"
out=$(XDG_STATE_HOME="${work}/state" bash "${adapter}" "${claude_hooks}/ntn-auth-nudge.sh" <<<'{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","tool_input":{"command":"ntn api v1/users/me"}}')
msg=$(jq -r '.hookSpecificOutput.additionalContext' <<<"${out}")
if [[ $(jq -r '.hookSpecificOutput.hookEventName' <<<"${out}") == PreToolUse && ${msg} == "[Notion の認証] 素の \`ntn\`"*"skill \`pjp-notion-profile\` の節"* && ${msg} != *"Skill tool"* ]]; then
  ok "本物の ntn-auth-nudge.sh が PreToolUse の素の ntn に、Skill tool の言い方なしの念押しを返す"
else
  ng "ntn-auth-nudge.sh との結合 (PreToolUse)" "${out}"
fi
in=$(jq -cn '{hook_event_name: "PostToolUse", session_id: "s1", tool_name: "Bash", tool_input: {command: "pjp ticket list"}, tool_response: {exit_code: 1, stderr: "Error: No auth token found for the current workspace"}}')
out=$(XDG_STATE_HOME="${work}/state" bash "${adapter}" "${claude_hooks}/ntn-auth-nudge.sh" <<<"${in}")
msg=$(jq -r '.hookSpecificOutput.additionalContext' <<<"${out}")
if [[ $(jq -r '.hookSpecificOutput.hookEventName' <<<"${out}") == PostToolUse && ${msg} == "[Notion の認証] 出力に ntn の認証の失敗"* && ${msg} != *"Skill tool"* ]]; then
  ok "本物の ntn-auth-nudge.sh が PostToolUse の出力の認証の失敗に念押しを返す"
else
  ng "ntn-auth-nudge.sh との結合 (PostToolUse)" "${out}"
fi

# 8. 本物の run-through-nudge.sh と結合
in=$(jq -cn --arg c "sed -n '1,250p' ${HOME}/.codex/skills/brainstorming/SKILL.md" '{hook_event_name: "PostToolUse", session_id: "s", tool_name: "Bash", tool_input: {command: $c}, tool_response: "---\nname: brainstorming\n"}')
out=$(bash "${adapter}" "${claude_hooks}/run-through-nudge.sh" <<<"${in}")
msg=$(jq -r '.hookSpecificOutput.additionalContext' <<<"${out}")
if [[ $(jq -r '.hookSpecificOutput.hookEventName' <<<"${out}") == PostToolUse
  && ${msg} == "[走り切り] superpowers:brainstorming を読んだ。"*"(~/.codex/AGENTS.md「方針を承認したら PR まで走り切る」)"* ]]; then
  ok "本物の run-through-nudge.sh が superpowers の skill の SKILL.md を読んだ後に、~/.codex/AGENTS.md を指す念押しを返す"
else
  ng "run-through-nudge.sh との結合" "${out}"
fi
out=$(bash "${adapter}" "${claude_hooks}/run-through-nudge.sh" <<<'{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"cat ~/.codex/skills/test-driven-development/SKILL.md"},"tool_response":"x"}')
if [[ -z ${out} ]]; then
  ok "run-through-nudge.sh は 4 つ以外の skill では黙る"
else
  ng "4 つ以外の skill" "${out}"
fi

echo "pass=${pass} fail=${fail}"
((fail == 0))
