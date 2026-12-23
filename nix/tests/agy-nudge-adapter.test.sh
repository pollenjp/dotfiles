#!/usr/bin/env bash
# shellcheck shell=bash
#
# 入口 bash-hooks.sh が hook を 1 本だけ流す形 (前の版の登録が呼ぶ口 nix/files/agy/hooks/agy-nudge-adapter.sh) で、入力と答えの直し方
# (nix/files/agy/hooks/agy-hooks.sh) を確かめる。まとめて流す形は nix/tests/agent-hooks.test.sh。
#
#   bash nix/tests/agy-nudge-adapter.test.sh [<nix/files/agy/hooks のパス> <nix/files/claude/hooks のパス>]
#
# ## 確かめること
#
#   - PostToolUse の run_command が Bash (command・result → tool_response.stdout・error・session_id) に直って nudge に渡る
#   - write_file・write_to_file は Overwrite・Append が無く error が空のときだけ Write (type create)。ほかのツールは nudge を流さない
#   - read_file・view_file が ~/.gemini/config/skills/<名前>/SKILL.md を頭から (StartLine が無いか 1) 読めば Skill (tool_input.skill は
#     <名前>、success は error が空か)。置き場の外・途中から読んだときは流さない
#   - rootConversationId が conversationId と違えば agent_id が付く (subagent の中)
#   - --event PreToolUse で hook_event_name が PreToolUse になる (lang-nudge.sh)
#   - nudge には CLAUDE_CONFIG_DIR=~/.gemini/config と PJP_HOOK_AGENT=agy が渡る
#   - PostToolUse の stdout はいつも {} で、文は <artifactDirectoryPath>/scratch/dotfiles-nudge.jsonl に足す
#   - --inject は控えを injectSteps の systemMessage にして消し (同じ文は 1 回)、2 回目と控えの無いときは {}
#   - artifactDirectoryPath が無い・相対パス・不正 JSON・nudge が落ちたときも {} で exit 0
#   - 本物の pr-assignee-nudge.sh・lang-nudge.sh・run-through-nudge.sh・ntn-auth-nudge.sh と結合し、agy の入力から念押しが届く。調べた
#     だけのコマンド (git grep 'gh pr create') の出力に gh の文と PR の URL があっても、pr-assignee-nudge.sh と video-offer-nudge.sh は黙る

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
agent_hooks=${1:-${here}/../files/agy/hooks}
claude_hooks=${2:-${here}/../files/claude/hooks}

work=$(mktemp -d "${TMPDIR:-/tmp}/agy-nudge-adapter-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

# 配った形 (入口・直し方・hook が 1 つの dir に並ぶ) にして流す
mkdir "${work}/hooks"
cp "${claude_hooks}"/*.sh "${agent_hooks}"/*.sh "${work}/hooks/"
adapter=${work}/hooks/agy-nudge-adapter.sh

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
brain="${work}/brain/conv-1"
mkdir -p "${brain}"
pending="${brain}/scratch/dotfiles-nudge.jsonl"

# 受け取った入力と環境を記録して、決まった文を返す偽 nudge
fake="${work}/fake-nudge.sh"
cat >"${fake}" <<EOF
#!${BASH}
cat >"${work}/captured.json"
printf '%s\n%s\n' "\${CLAUDE_CONFIG_DIR:-}" "\${PJP_HOOK_AGENT:-}" >"${work}/captured.env"
printf '{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":"念押しの文"}}\n'
EOF
chmod +x "${fake}"

fake_fail="${work}/fake-fail.sh"
printf '#!%s\nexit 1\n' "${BASH}" >"${fake_fail}"
chmod +x "${fake_fail}"

agy_input() { # <tool name> <args JSON> [<追加の JSON>]
  jq -cn --arg name "$1" --argjson args "$2" --argjson extra "${3:-{\}}" --arg dir "${brain}" '{
    hookEventName: "PostToolUse", conversationId: "conv-1", rootConversationId: "conv-1",
    artifactDirectoryPath: $dir, cwd: "/repo",
    toolCall: {id: "call_1", name: $name, args: $args}, result: "", error: ""
  } + $extra'
}

# 1. run_command → Bash
rm -f "${work}/captured.json" "${pending}"
out=$(agy_input run_command '{"CommandLine":"gh pr create -t x"}' '{"result":"Command exited with code 0.\n\nhttps://github.com/o/r/pull/1\n"}' | bash "${adapter}" "${fake}")
rc=$?
want='{"cwd":"/repo","hook_event_name":"PostToolUse","session_id":"conv-1","tool_input":{"command":"gh pr create -t x"},"tool_name":"Bash","tool_response":{"stdout":"Command exited with code 0.\n\nhttps://github.com/o/r/pull/1\n"}}'
if [[ ${rc} == 0 && ${out} == '{}' && $(jq -cS . "${work}/captured.json") == "${want}" ]]; then
  ok "run_command を Bash に直して nudge に渡し、stdout は {}"
else
  ng "run_command の変換" "rc=${rc} out=${out} captured=$(cat "${work}/captured.json" 2>/dev/null)"
fi
if [[ $(sed -n 1p "${work}/captured.env") == "${HOME}/.gemini/config" && $(sed -n 2p "${work}/captured.env") == agy ]]; then
  ok "nudge に CLAUDE_CONFIG_DIR=~/.gemini/config と PJP_HOOK_AGENT=agy が渡る"
else
  ng "nudge の環境" "$(cat "${work}/captured.env")"
fi
if [[ $(jq -c '[.nudge, .toolCallId, .message]' "${pending}") == '["fake-nudge","call_1","念押しの文"]' ]]; then
  ok "文を <artifactDirectoryPath>/scratch/dotfiles-nudge.jsonl に足す"
else
  ng "控え" "$(cat "${pending}" 2>/dev/null)"
fi

# 2. error が渡る
agy_input run_command '{"CommandLine":"gh pr create"}' '{"error":"exit status 1","result":"pull request update failed"}' | bash "${adapter}" "${fake}" >/dev/null
if [[ $(jq -r '.error' "${work}/captured.json") == "exit status 1" ]]; then
  ok "error を Claude Code の error へ渡す"
else
  ng "error" "$(cat "${work}/captured.json")"
fi

# 3. subagent の中なら agent_id
agy_input run_command '{"CommandLine":"ls"}' '{"conversationId":"child","rootConversationId":"conv-1"}' | bash "${adapter}" "${fake}" >/dev/null
if [[ $(jq -c '[.session_id, .agent_id]' "${work}/captured.json") == '["child","child"]' ]]; then
  ok "rootConversationId が conversationId と違えば agent_id を付ける"
else
  ng "agent_id" "$(cat "${work}/captured.json")"
fi

# 4. write_file (Path)・write_to_file (TargetFile)
for pair in write_file:Path write_to_file:TargetFile; do
  tool=${pair%:*} key=${pair#*:}
  rm -f "${work}/captured.json"
  agy_input "${tool}" "{\"${key}\":\"docs/adr/001_x/README.md\"}" | bash "${adapter}" "${fake}" >/dev/null
  if [[ $(jq -c '[.tool_name, .tool_input.file_path, .tool_response.type]' "${work}/captured.json" 2>/dev/null) == '["Write","/repo/docs/adr/001_x/README.md","create"]' ]]; then
    ok "${tool} を Write (type create) に直し、相対パスを cwd から解決する"
  else
    ng "${tool}" "$(cat "${work}/captured.json" 2>/dev/null)"
  fi
  for extra in '{"Overwrite":true}' '{"Append":true}'; do
    rm -f "${work}/captured.json"
    agy_input "${tool}" "$(jq -c --arg k "${key}" '. + {($k): "/a.md"}' <<<"${extra}")" | bash "${adapter}" "${fake}" >/dev/null
    if [[ ! -e "${work}/captured.json" ]]; then
      ok "${tool} の ${extra} は新しく作ったと読まない"
    else
      ng "${tool} ${extra}" "$(cat "${work}/captured.json")"
    fi
  done
  rm -f "${work}/captured.json"
  agy_input "${tool}" "{\"${key}\":\"/a.md\"}" '{"error":"file exists"}' | bash "${adapter}" "${fake}" >/dev/null
  if [[ ! -e "${work}/captured.json" ]]; then
    ok "error のある ${tool} は流さない"
  else
    ng "${tool} error" "$(cat "${work}/captured.json")"
  fi
done
rm -f "${work}/captured.json"
agy_input view_file '{"AbsolutePath":"/a"}' | bash "${adapter}" "${fake}" >/dev/null
if [[ ! -e "${work}/captured.json" ]]; then
  ok "対象外のツール (skill の置き場の外を読む view_file) は nudge を流さない"
else
  ng "対象外のツール" "$(cat "${work}/captured.json")"
fi

# 4b. skill の SKILL.md を読む read_file・view_file → Skill
skill_md="${HOME}/.gemini/config/skills/brainstorming/SKILL.md"
rm -f "${work}/captured.json"
agy_input read_file "$(jq -cn --arg p "${skill_md}" '{Path: $p, StartLine: 1, EndLine: 100}')" | bash "${adapter}" "${fake}" >/dev/null
want='{"cwd":"/repo","hook_event_name":"PostToolUse","session_id":"conv-1","tool_input":{"skill":"brainstorming"},"tool_name":"Skill","tool_response":{"success":true}}'
got=$(jq -cS . "${work}/captured.json" 2>/dev/null)
rm -f "${work}/captured.json"
agy_input view_file "$(jq -cn --arg p "${skill_md}" '{AbsolutePath: $p}')" '{"error":"no such file"}' | bash "${adapter}" "${fake}" >/dev/null
got2=$(jq -c '[.tool_input.skill, .tool_response.success]' "${work}/captured.json" 2>/dev/null)
if [[ ${got} == "${want}" && ${got2} == '["brainstorming",false]' ]]; then
  ok "skill の置き場の <名前>/SKILL.md を読む read_file・view_file を Skill に直す (error があれば success false)"
else
  ng "SKILL.md の read_file" "got=${got} got2=${got2}"
fi
for args in "$(jq -cn --arg p "${skill_md}" '{Path: $p, StartLine: 101, EndLine: 200}')" \
  '{"Path":"/repo/.agents/skills/brainstorming/SKILL.md"}' \
  "$(jq -cn --arg p "${HOME}/.gemini/config/skills/brainstorming/references/x.md" '{Path: $p}')"; do
  rm -f "${work}/captured.json"
  agy_input read_file "${args}" | bash "${adapter}" "${fake}" >/dev/null
  if [[ ! -e "${work}/captured.json" ]]; then
    ok "read_file ${args:0:60}… は流さない"
  else
    ng "read_file ${args}" "$(cat "${work}/captured.json")"
  fi
done

# 5. --event PreToolUse
agy_input run_command '{"CommandLine":"cargo new x"}' | bash "${adapter}" "${fake}" --event PreToolUse >/dev/null
if [[ $(jq -r '.hook_event_name' "${work}/captured.json") == PreToolUse ]]; then
  ok "--event PreToolUse で hook_event_name を PreToolUse にする"
else
  ng "--event" "$(cat "${work}/captured.json")"
fi

# 6. --inject
inject_input=$(jq -cn --arg dir "${brain}" '{hookEventName: "PreInvocation", conversationId: "conv-1", artifactDirectoryPath: $dir, invocationNum: 1}')
lines=$(wc -l <"${pending}")
want_text=$(jq -rs '[.[].message] | unique | join("\n")' "${pending}")
out=$(bash "${adapter}" --inject <<<"${inject_input}")
if ((lines >= 2)) && [[ $(jq -r '.injectSteps[0].systemMessage.systemMessage' <<<"${out}") == "${want_text}" && ${want_text} == 念押しの文 && ! -e ${pending} ]] \
  && [[ $(jq -c 'keys' <<<"${out}") == '["injectSteps"]' ]]; then
  ok "--inject は控えの文を 1 回だけ injectSteps の systemMessage にして控えを消す"
else
  ng "--inject" "out=${out} pending=$(cat "${pending}" 2>/dev/null)"
fi
out=$(bash "${adapter}" --inject <<<"${inject_input}")
if [[ ${out} == '{}' ]]; then
  ok "差し込んだ後の --inject は {} (同じ念押しを 2 度差し込まない)"
else
  ng "--inject の 2 回目" "${out}"
fi
if [[ -z $(find "${brain}/scratch" -name '*.taking.*') ]]; then
  ok "取り出しの一時ファイルを残さない"
else
  ng "一時ファイル" "$(ls "${brain}/scratch")"
fi

# 7. 失敗の形
for case_ in '{"artifactDirectoryPath":"rel/dir","toolCall":{"name":"run_command","args":{"CommandLine":"ls"}}}' 'not json' '{}'; do
  out=$(bash "${adapter}" "${fake}" <<<"${case_}")
  rc=$?
  if [[ ${rc} == 0 && ${out} == '{}' ]]; then
    ok "入力 ${case_:0:30}… は {} で exit 0"
  else
    ng "入力 ${case_}" "rc=${rc} out=${out}"
  fi
done
rm -f "${pending}"
out=$(agy_input run_command '{"CommandLine":"ls"}' | bash "${adapter}" "${fake_fail}")
if [[ ${out} == '{}' && $(jq -r .message "${pending}") == "⚠ 答えずに終わった hook: fake-fail (この検査は流れていない。ほかの hook は流れた)" ]]; then
  ok "nudge が落ちても {} で、控えには落ちた hook の名前だけを書く"
else
  ng "nudge の失敗" "${out}"
fi
out=$(bash "${adapter}" --inject <<<'{"artifactDirectoryPath":"/nonexistent/x"}')
if [[ ${out} == '{}' ]]; then
  ok "--inject で dir が無ければ {}"
else
  ng "--inject で dir が無い" "${out}"
fi

# 8. 本物の nudge と結合
mkdir -p "${HOME}/.gemini/config/skills/pjp-gh-pr-create" "${HOME}/.gemini/config/skills/pjp-rust"
echo x >"${HOME}/.gemini/config/skills/pjp-gh-pr-create/SKILL.md"
echo x >"${HOME}/.gemini/config/skills/pjp-rust/SKILL.md"
rm -f "${pending}"
agy_input run_command '{"CommandLine":"gh pr create -t x -b y"}' '{"result":"Command exited with code 0.\n\nCommand output:\nhttps://github.com/o/r/pull/7\n"}' \
  | bash "${adapter}" "${claude_hooks}/pr-assignee-nudge.sh" >/dev/null
agy_input run_command '{"CommandLine":"cargo new demo"}' | bash "${adapter}" "${claude_hooks}/lang-nudge.sh" --event PreToolUse >/dev/null
text=$(bash "${adapter}" --inject <<<"${inject_input}" | jq -r '.injectSteps[0].systemMessage.systemMessage')
if [[ ${text} == *"[assignee]"*"https://github.com/o/r/pull/7"* && ${text} == *"[言語の skill]"*"\`pjp-rust\` skill を読んでから"* && ${text} != *"Skill tool"* ]]; then
  ok "本物の pr-assignee-nudge.sh・lang-nudge.sh の念押しが、Claude Code 固有の言い方なしで次の PreInvocation に届く"
else
  ng "本物の nudge との結合" "${text}"
fi

# 8a. 調べただけのコマンドの出力に、hook の中身と前の PR の URL がある → 何も控えない
mkdir -p "${HOME}/.gemini/config/skills/pjp-video-explainer-offer"
echo x >"${HOME}/.gemini/config/skills/pjp-video-explainer-offer/SKILL.md"
rm -f "${pending}"
shown=$(jq -cn '{result: "x.sh:9: gh pr create\nx.sh:178: pull request update failed\nhttps://github.com/o/r/pull/7\n"}')
for n in pr-assignee video-offer; do
  agy_input run_command "{\"CommandLine\":\"git grep -n 'gh pr create'\"}" "${shown}" | bash "${adapter}" "${claude_hooks}/${n}-nudge.sh" >/dev/null
done
quiet=$([[ ! -e ${pending} ]] && echo yes)
agy_input run_command '{"CommandLine":"gh pr create --fill"}' "${shown}" | bash "${adapter}" "${claude_hooks}/video-offer-nudge.sh" >/dev/null
if [[ ${quiet} == yes && $(jq -r .message "${pending}" 2>/dev/null) == "[解説動画] PR を作った (https://github.com/o/r/pull/7)"* ]]; then
  ok "gh pr create の字があるだけのコマンドでは、出力に何があっても念押しを控えない (流したときは控える)"
else
  ng "字があるだけのコマンド" "quiet=${quiet} pending=$(cat "${pending}" 2>/dev/null)"
fi

# 8b. 本物の ntn-auth-nudge.sh と結合: --event PreToolUse の登録は素の ntn を、出力を読む登録は error の認証の失敗を拾い、どちらも Skill tool の
#     言い方なしで次の PreInvocation に届く (XDG_STATE_HOME で印の置き場を試験の中に閉じる)
mkdir -p "${HOME}/.gemini/config/skills/pjp-notion-profile"
echo x >"${HOME}/.gemini/config/skills/pjp-notion-profile/SKILL.md"
rm -f "${pending}"
agy_input run_command '{"CommandLine":"ntn api v1/users/me"}' '{"error":"Error: No auth token found for the current workspace"}' \
  | XDG_STATE_HOME="${work}/state" bash "${adapter}" "${claude_hooks}/ntn-auth-nudge.sh" --event PreToolUse >/dev/null
agy_input run_command '{"CommandLine":"ntn api v1/users/me"}' '{"error":"Error: No auth token found for the current workspace"}' \
  | XDG_STATE_HOME="${work}/state" bash "${adapter}" "${claude_hooks}/ntn-auth-nudge.sh" >/dev/null
text=$(bash "${adapter}" --inject <<<"${inject_input}" | jq -r '.injectSteps[0].systemMessage.systemMessage')
if [[ ${text} == *"[Notion の認証] 素の \`ntn\`"*"skill \`pjp-notion-profile\` の節"* && ${text} == *"[Notion の認証] 出力に ntn の認証の失敗"* && ${text} != *"Skill tool"* ]]; then
  ok "本物の ntn-auth-nudge.sh の打つ前と出力の念押しが、Skill tool の言い方なしで次の PreInvocation に届く"
else
  ng "ntn-auth-nudge.sh との結合" "${text}"
fi

# 9. 本物の run-through-nudge.sh と結合
rm -f "${pending}"
agy_input read_file "$(jq -cn --arg p "${HOME}/.gemini/config/skills/writing-plans/SKILL.md" '{Path: $p}')" \
  | bash "${adapter}" "${claude_hooks}/run-through-nudge.sh" >/dev/null
text=$(bash "${adapter}" --inject <<<"${inject_input}" | jq -r '.injectSteps[0].systemMessage.systemMessage')
if [[ ${text} == "[走り切り] superpowers:writing-plans を読んだ。"*"(~/.gemini/AGENTS.md「方針を承認したら PR まで走り切る」)"* ]]; then
  ok "本物の run-through-nudge.sh の念押しが、superpowers の skill を読んだ次の PreInvocation に ~/.gemini/AGENTS.md を指して届く"
else
  ng "run-through-nudge.sh との結合" "${text}"
fi
agy_input read_file "$(jq -cn --arg p "${HOME}/.gemini/config/skills/writing-plans/SKILL.md" '{Path: $p}')" '{"rootConversationId":"conv-0"}' \
  | bash "${adapter}" "${claude_hooks}/run-through-nudge.sh" >/dev/null
if [[ ! -e ${pending} ]]; then
  ok "subagent の中 (rootConversationId が違う) では run-through-nudge.sh は黙る"
else
  ng "subagent の中の run-through" "$(cat "${pending}")"
fi

echo "pass=${pass} fail=${fail}"
((fail == 0))
