#!/usr/bin/env bash
# shellcheck shell=bash
#
# 入口 bash-hooks.sh が hook を 1 本だけ流す形 (前の版の登録が呼ぶ口 nix/files/codex/hooks/codex-pretool-adapter.sh) で、入力と答えの直し方
# (nix/files/codex/hooks/codex-hooks.sh) を確かめる。まとめて流す形は nix/tests/agent-hooks.test.sh。
#
#   bash nix/tests/codex-pretool-adapter.test.sh [<nix/files/codex/hooks のパス> <nix/files/claude/hooks のパス>]
#
# ## 確かめること
#
#   - Bash / shell / exec_command / shell_command の command / cmd (文字列・配列) が Bash の tool_input.command へ変換される
#   - Write / write_file と Edit / MultiEdit / NotebookEdit / edit_file の相対パスが cwd 基準で解決されて渡る
#   - MCP ツール名 (mcp_github_create_gist 等) が mcp__<...> へ正規化され、本物の gist-guard.sh と結合して deny を返す
#   - guard が permissionDecision: "deny" を返すと snake_case の hookSpecificOutput 1 行 JSON へ変換される
#   - guard が沈黙・許可・失敗したとき、対象外ツール・不正 JSON のときは無出力で exit 0 する
#   - 本物の docs-guard.sh と結合し、public な dotfiles の docs/ 配下への Write が deny になる
#   - apply_patch の patch (tool_input.command・input・文字列の tool_input) の Add File・Move to を Write、Update File・Delete File を
#     Edit にして、ファイルごとに guard を流し、どれかが deny ならその deny を返す。Write・Edit の名で来た patch も同じに読む。対象の無い patch は guard を呼ばない。本物の docs-guard.sh と
#     結合し、apply_patch で docs/ に作るのを deny する
#   - シェルの tool_input.workdir が在る dir なら、それを cwd にする (文字列でない・在る dir でなければ cwd のまま、guard を流す)
#   - apply_patch の command が空文字なら、次の欄 (input など) の patch を読む

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
agent_hooks=${1:-${here}/../files/codex/hooks}
claude_hooks=${2:-${here}/../files/claude/hooks}

work=$(mktemp -d "${TMPDIR:-/tmp}/codex-pretool-adapter-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

# 配った形 (入口・直し方・hook が 1 つの dir に並ぶ) にして流す
mkdir "${work}/hooks"
cp "${claude_hooks}"/*.sh "${agent_hooks}"/*.sh "${work}/hooks/"
adapter=${work}/hooks/codex-pretool-adapter.sh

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

fake_deny="${work}/fake-deny.sh"
cat >"${fake_deny}" <<EOF
#!${BASH}
cat >"${work}/captured.json"
printf '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"テスト拒否理由"}}\n'
EOF
chmod +x "${fake_deny}"

fake_allow="${work}/fake-allow.sh"
cat >"${fake_allow}" <<EOF
#!${BASH}
cat >"${work}/captured.json"
EOF
chmod +x "${fake_allow}"

fake_fail="${work}/fake-fail.sh"
cat >"${fake_fail}" <<EOF
#!${BASH}
exit 1
EOF
chmod +x "${fake_fail}"

# 1. Write + 相対パス -> cwd 解決 + deny 1 行 JSON
rm -f "${work}/captured.json"
out=$(printf '%s\n' '{"cwd":"/repo/app","tool_name":"Write","tool_input":{"file_path":"docs/a.md"}}' | bash "${adapter}" "${fake_deny}")
rc=$?
if [[ ${rc} == 0 ]] \
  && [[ $(jq -r '.hookSpecificOutput.permissionDecision' <<<"${out}") == deny ]] \
  && [[ $(jq -r '.hookSpecificOutput.permissionDecisionReason' <<<"${out}") == "テスト拒否理由" ]] \
  && [[ $(jq -r '.tool_name' "${work}/captured.json") == Write ]] \
  && [[ $(jq -r '.tool_input.file_path' "${work}/captured.json") == "/repo/app/docs/a.md" ]]; then
  ok "Write の相対パスが cwd 基準で解決され deny の hookSpecificOutput JSON を返す"
else
  ng "Write 相対パス" "rc=${rc} out=${out} cap=$(cat "${work}/captured.json" 2>/dev/null)"
fi

# 2. Bash / shell / exec_command / shell_command -> Bash + command
for pair in \
  'Bash:{"command":"git status"}' \
  'shell:{"cmd":["git","status"]}' \
  'exec_command:{"cmd":"git status"}' \
  'shell_command:{"command":"git status"}'; do
  tname=${pair%%:*}
  tinput=${pair#*:}
  rm -f "${work}/captured.json"
  out=$(printf '{"cwd":"/w","tool_name":"%s","tool_input":%s}\n' "${tname}" "${tinput}" | bash "${adapter}" "${fake_allow}")
  rc=$?
  if [[ ${rc} == 0 && -z ${out} ]] \
    && [[ $(jq -r '.tool_name' "${work}/captured.json") == Bash ]] \
    && [[ $(jq -r '.tool_input.command' "${work}/captured.json") == "git status" ]]; then
    ok "${tname} が Bash と command へ正規化され、沈黙 guard で無出力 exit 0 する"
  else
    ng "${tname}" "rc=${rc} out=${out} cap=$(cat "${work}/captured.json" 2>/dev/null)"
  fi
done

# 3. 対象外ツール・不正 JSON は無出力 exit 0。落ちた guard は止めずに名前だけを画面に出す
rm -f "${work}/captured.json"
out=$(printf '%s\n' '{"cwd":"/w","tool_name":"Read","tool_input":{"file_path":"a.txt"}}' | bash "${adapter}" "${fake_deny}")
rc=$?
if [[ ${rc} == 0 && -z ${out} && ! -e ${work}/captured.json ]]; then
  ok "対象外ツールは guard を呼ばず無出力 exit 0 する"
else
  ng "対象外ツール" "rc=${rc} out=${out}"
fi

out=$(printf 'not json\n' | bash "${adapter}" "${fake_deny}")
rc=$?
if [[ ${rc} == 0 && -z ${out} ]]; then
  ok "不正 JSON は無出力 exit 0 する"
else
  ng "不正 JSON" "rc=${rc} out=${out}"
fi

out=$(printf '%s\n' '{"cwd":"/w","tool_name":"Bash","tool_input":{"command":"echo hi"}}' | bash "${adapter}" "${fake_fail}")
rc=$?
if [[ ${rc} == 0 && $(jq -r '.systemMessage, .hookSpecificOutput' <<<"${out}") == "⚠ 答えずに終わった hook: fake-fail (この検査は流れていない。ほかの hook は流れた)"$'\nnull' ]]; then
  ok "guard が非 0 終了しても止めず、名前を systemMessage で知らせて exit 0 する"
else
  ng "guard 失敗" "rc=${rc} out=${out}"
fi

# 4. 本物の gist-guard.sh と結合
gist_guard="${claude_hooks}/gist-guard.sh"
out=$(printf '%s\n' '{"cwd":"/w","tool_name":"mcp_github_create_gist","tool_input":{"description":"x"}}' | bash "${adapter}" "${gist_guard}")
if [[ $(jq -r '.hookSpecificOutput.permissionDecision' <<<"${out}") == deny ]]; then
  ok "本物の gist-guard.sh と結合し mcp_github_create_gist を deny する"
else
  ng "本物 gist-guard MCP" "out=${out}"
fi

out=$(printf '%s\n' '{"cwd":"/w","tool_name":"exec_command","tool_input":{"cmd":"gh gist create a.txt"}}' | bash "${adapter}" "${gist_guard}")
if [[ $(jq -r '.hookSpecificOutput.permissionDecision' <<<"${out}") == deny ]]; then
  ok "本物の gist-guard.sh と結合し exec_command の gh gist create を deny する"
else
  ng "本物 gist-guard exec_command" "out=${out}"
fi

# 5. 本物の docs-guard.sh と結合
docs_guard="${claude_hooks}/docs-guard.sh"
fake_dotfiles="${work}/dotfiles"
mkdir -p "${fake_dotfiles}/docs"
git -C "${fake_dotfiles}" init -q
git -C "${fake_dotfiles}" remote add origin "https://github.com/pollenjp/dotfiles.git"
out=$(printf '{"cwd":"%s","tool_name":"Write","tool_input":{"file_path":"docs/plan.md"}}\n' "${fake_dotfiles}" | bash "${adapter}" "${docs_guard}")
if [[ $(jq -r '.hookSpecificOutput.permissionDecision' <<<"${out}") == deny ]]; then
  ok "本物の docs-guard.sh と結合し dotfiles/docs/ への Write を deny する"
else
  ng "本物 docs-guard" "out=${out}"
fi

# 6. apply_patch: patch の対象のファイルごとに guard を流す (Add File・Move to は Write、Update・Delete は Edit)
fake_log="${work}/fake-log.sh"
cat >"${fake_log}" <<EOS
#!${BASH}
jq -c '[.tool_name, .tool_input.file_path, .cwd]' >>"${work}/calls.jsonl"
EOS
chmod +x "${fake_log}"
patch=$'*** Begin Patch\n*** Add File: notes/new.md\n+hi\n*** Update File: src/a.rs\n*** Move to: src/b.rs\n@@\n-x\n+y\n*** Delete File: /abs/old.txt\n*** End Patch\n'
rm -f "${work}/calls.jsonl"
out=$(jq -cn --arg p "${patch}" '{cwd:"/repo",tool_name:"apply_patch",tool_input:{command:$p}}' | bash "${adapter}" "${fake_log}")
rc=$?
want='["Write","/repo/notes/new.md","/repo"]
["Edit","/repo/src/a.rs","/repo"]
["Write","/repo/src/b.rs","/repo"]
["Edit","/abs/old.txt","/repo"]'
if [[ ${rc} == 0 && -z ${out} && $(cat "${work}/calls.jsonl" 2>/dev/null) == "${want}" ]]; then
  ok "apply_patch の Add File・Move to を Write、Update・Delete を Edit にしてファイルごとに guard を流す"
else
  ng "apply_patch のファイルごと" "rc=${rc} out=${out} calls=$(cat "${work}/calls.jsonl" 2>/dev/null)"
fi

# tool_input が文字列の apply_patch も読む。2 つ目のファイルで deny なら、その deny を返す
fake_deny_b="${work}/fake-deny-b.sh"
cat >"${fake_deny_b}" <<'EOS'
#!/usr/bin/env bash
if jq -e '.tool_input.file_path | endswith("/b.md")' >/dev/null; then
  printf '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"b を止めた"}}\n'
fi
EOS
chmod +x "${fake_deny_b}"
patch=$'*** Begin Patch\n*** Add File: a.md\n+a\n*** Add File: b.md\n+b\n*** End Patch\n'
out=$(jq -cn --arg p "${patch}" '{cwd:"/w",tool_name:"apply_patch",tool_input:$p}' | bash "${adapter}" "${fake_deny_b}")
if [[ $(jq -r '.hookSpecificOutput.permissionDecision' <<<"${out}") == deny ]] \
  && [[ $(jq -r '.hookSpecificOutput.permissionDecisionReason' <<<"${out}") == "b を止めた" ]]; then
  ok "文字列の apply_patch も読み、どれかのファイルが deny ならその deny を返す"
else
  ng "apply_patch の deny" "out=${out}"
fi

# Write・Edit の名で patch が来ても、patch の対象のファイルごとに流す (Codex の matcher は apply_patch を Write・Edit の名でも当てる)
rm -f "${work}/calls.jsonl"
patch=$'*** Begin Patch\n*** Update File: docs/x.md\n@@\n-a\n+b\n*** End Patch\n'
out=$(jq -cn --arg p "${patch}" '{cwd:"/w",tool_name:"Edit",tool_input:{command:$p}}' | bash "${adapter}" "${fake_log}")
if [[ -z ${out} && $(cat "${work}/calls.jsonl" 2>/dev/null) == '["Edit","/w/docs/x.md","/w"]' ]]; then
  ok "Edit の名で来た patch (tool_input.command) も対象のファイルごとに guard を流す"
else
  ng "Edit の名の patch" "out=${out} calls=$(cat "${work}/calls.jsonl" 2>/dev/null)"
fi

# command が空文字なら、次の欄の patch を読む
rm -f "${work}/calls.jsonl"
out=$(jq -cn --arg p "${patch}" '{cwd:"/w",tool_name:"apply_patch",tool_input:{command:"",input:$p}}' | bash "${adapter}" "${fake_log}")
if [[ -z ${out} && $(cat "${work}/calls.jsonl" 2>/dev/null) == '["Edit","/w/docs/x.md","/w"]' ]]; then
  ok "command が空文字の apply_patch は input の patch を読む"
else
  ng "空の command" "out=${out} calls=$(cat "${work}/calls.jsonl" 2>/dev/null)"
fi

# patch にパスが無ければ guard を呼ばない
rm -f "${work}/calls.jsonl"
out=$(jq -cn '{cwd:"/w",tool_name:"apply_patch",tool_input:{input:"*** Begin Patch\n*** End Patch\n"}}' | bash "${adapter}" "${fake_log}")
if [[ -z ${out} && ! -e ${work}/calls.jsonl ]]; then
  ok "対象のファイルの無い apply_patch は guard を呼ばない"
else
  ng "空の apply_patch" "out=${out}"
fi

# 本物の docs-guard.sh と結合: apply_patch で dotfiles/docs/ に作ろうとしたら deny
patch=$'*** Begin Patch\n*** Add File: docs/plan.md\n+x\n*** End Patch\n'
out=$(jq -cn --arg c "${fake_dotfiles}" --arg p "${patch}" '{cwd:$c,tool_name:"apply_patch",tool_input:{command:$p}}' | bash "${adapter}" "${docs_guard}")
if [[ $(jq -r '.hookSpecificOutput.permissionDecision' <<<"${out}") == deny ]]; then
  ok "本物の docs-guard.sh と結合し apply_patch の dotfiles/docs/ への Add File を deny する"
else
  ng "本物 docs-guard apply_patch" "out=${out}"
fi

# 7. シェルの tool_input.workdir が在る dir なら、それを cwd にする (相対なら cwd から)。文字列でない・在る dir でなければ cwd のまま
mkdir -p "${work}/w/sub" "${work}/other"
for row in "$(jq -cn --arg p "${work}/other" '$p') ${work}/other" "\"sub\" ${work}/w/sub" "\"none\" ${work}/w" "\"/none/dir\" ${work}/w" \
  "\"~/x\" ${work}/w" "\"\" ${work}/w" "null ${work}/w" "5 ${work}/w" "[\"sub\"] ${work}/w"; do
  given=${row%% *}
  want=${row#* }
  rm -f "${work}/captured.json"
  jq -cn --arg cwd "${work}/w" --argjson wd "${given}" '{cwd:$cwd,tool_name:"Bash",tool_input:{command:"git push",workdir:$wd}}' \
    | bash "${adapter}" "${fake_allow}" >/dev/null
  if [[ $(jq -r '.cwd + " " + .tool_input.command' "${work}/captured.json" 2>/dev/null) == "${want} git push" ]]; then
    ok "シェルの workdir ${given//${work}/<work>} で、cwd を ${want//${work}/<work>} にして渡す"
  else
    ng "シェルの workdir ${given}" "cap=$(cat "${work}/captured.json" 2>/dev/null)"
  fi
done

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
