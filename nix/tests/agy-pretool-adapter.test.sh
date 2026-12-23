#!/usr/bin/env bash
# shellcheck shell=bash
#
# 入口 bash-hooks.sh が hook を 1 本だけ流す形 (前の版の登録が呼ぶ口 nix/files/agy/hooks/agy-pretool-adapter.sh) で、入力と答えの直し方
# (nix/files/agy/hooks/agy-hooks.sh) を確かめる。まとめて流す形は nix/tests/agent-hooks.test.sh。
#
#   bash nix/tests/agy-pretool-adapter.test.sh [<nix/files/agy/hooks のパス> <nix/files/claude/hooks のパス>]
#
# ## 確かめること
#
#   - write_file / edit_file の args.Path と write_to_file / replace_file_content / multi_replace_file_content の
#     args.TargetFile が Claude の Write / Edit の tool_input.file_path へ変換される
#   - 相対パスが stdin の cwd 基準で解決されて guard へ渡る
#   - run_command の args.CommandLine が Bash の tool_input.command へ変換され、args.Cwd (相対なら cwd から) が在る dir なら cwd になる
#     (文字列でない・在る dir でなければ stdin の cwd のまま、guard を流す)
#   - MCP ツール名 (mcp_github_create_gist 等) が mcp__<...> へ正規化され、本物の gist-guard.sh と結合して deny を返す
#   - guard が permissionDecision: "deny" を返すと {"decision":"deny","reason":...} へ変換される
#   - guard が沈黙・許可・失敗したとき、対象外ツール・不正 JSON のときは {"decision":"allow"} を返して exit 0 する
#   - 本物の docs-guard.sh と結合し、public な dotfiles の docs/ 配下への write_file が deny になる

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
agent_hooks=${1:-${here}/../files/agy/hooks}
claude_hooks=${2:-${here}/../files/claude/hooks}

work=$(mktemp -d "${TMPDIR:-/tmp}/agy-pretool-adapter-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

# 配った形 (入口・直し方・hook が 1 つの dir に並ぶ) にして流す
mkdir "${work}/hooks"
cp "${claude_hooks}"/*.sh "${agent_hooks}"/*.sh "${work}/hooks/"
adapter=${work}/hooks/agy-pretool-adapter.sh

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

# 受け取った入力を記録して deny を返す偽 guard
fake_deny="${work}/fake-deny.sh"
cat >"${fake_deny}" <<EOF
#!${BASH}
cat >"${work}/captured.json"
printf '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"テスト拒否理由"}}\n'
EOF
chmod +x "${fake_deny}"

# 受け取った入力を記録して沈黙 (許可) する偽 guard
fake_allow="${work}/fake-allow.sh"
cat >"${fake_allow}" <<EOF
#!${BASH}
cat >"${work}/captured.json"
EOF
chmod +x "${fake_allow}"

# 常に exit 1 で落ちる偽 guard
fake_fail="${work}/fake-fail.sh"
cat >"${fake_fail}" <<EOF
#!${BASH}
exit 1
EOF
chmod +x "${fake_fail}"

# 1. write_file + 相対パス -> Write + cwd 解決 + deny 変換
rm -f "${work}/captured.json"
out=$(printf '%s\n' '{"cwd":"/repo/app","toolCall":{"name":"write_file","args":{"Path":"docs/a.md"}}}' | bash "${adapter}" "${fake_deny}")
rc=$?
if [[ ${rc} == 0 ]] \
  && [[ $(jq -r '.decision' <<<"${out}") == deny ]] \
  && [[ $(jq -r '.reason' <<<"${out}") == "テスト拒否理由" ]] \
  && [[ $(jq -r '.tool_name' "${work}/captured.json") == Write ]] \
  && [[ $(jq -r '.tool_input.file_path' "${work}/captured.json") == "/repo/app/docs/a.md" ]]; then
  ok "write_file の相対パスが cwd 基準で Write に変換され deny を返す"
else
  ng "write_file 相対パス" "rc=${rc} out=${out} cap=$(cat "${work}/captured.json" 2>/dev/null)"
fi

# 2. edit_file + 絶対パス -> Edit
rm -f "${work}/captured.json"
out=$(printf '%s\n' '{"cwd":"/repo/app","toolCall":{"name":"edit_file","args":{"Path":"/abs/file.txt"}}}' | bash "${adapter}" "${fake_allow}")
rc=$?
if [[ ${rc} == 0 ]] \
  && [[ $(jq -r '.decision' <<<"${out}") == allow ]] \
  && [[ $(jq -r '.tool_name' "${work}/captured.json") == Edit ]] \
  && [[ $(jq -r '.tool_input.file_path' "${work}/captured.json") == "/abs/file.txt" ]]; then
  ok "edit_file の絶対パスが Edit に変換され沈黙 guard で allow を返す"
else
  ng "edit_file 絶対パス" "rc=${rc} out=${out} cap=$(cat "${work}/captured.json" 2>/dev/null)"
fi

# 3. write_to_file / replace_file_content / multi_replace_file_content -> TargetFile 変換
for pair in "write_to_file:Write" "replace_file_content:Edit" "multi_replace_file_content:Edit"; do
  agy_tool=${pair%%:*}
  want_tool=${pair##*:}
  rm -f "${work}/captured.json"
  out=$(printf '{"cwd":"/w","toolCall":{"name":"%s","args":{"TargetFile":"sub/f.md"}}}\n' "${agy_tool}" | bash "${adapter}" "${fake_allow}")
  if [[ $(jq -r '.decision' <<<"${out}") == allow ]] \
    && [[ $(jq -r '.tool_name' "${work}/captured.json") == "${want_tool}" ]] \
    && [[ $(jq -r '.tool_input.file_path' "${work}/captured.json") == "/w/sub/f.md" ]]; then
    ok "${agy_tool} の TargetFile が ${want_tool} へ変換される"
  else
    ng "${agy_tool}" "out=${out} cap=$(cat "${work}/captured.json" 2>/dev/null)"
  fi
done

# 4. run_command -> Bash + CommandLine
rm -f "${work}/captured.json"
out=$(printf '%s\n' '{"cwd":"/w","toolCall":{"name":"run_command","args":{"CommandLine":"git status"}}}' | bash "${adapter}" "${fake_allow}")
if [[ $(jq -r '.decision' <<<"${out}") == allow ]] \
  && [[ $(jq -r '.tool_name' "${work}/captured.json") == Bash ]] \
  && [[ $(jq -r '.tool_input.command' "${work}/captured.json") == "git status" ]]; then
  ok "run_command が Bash と command へ変換される"
else
  ng "run_command" "out=${out} cap=$(cat "${work}/captured.json" 2>/dev/null)"
fi

# run_command の args.Cwd が在る dir なら、それを cwd にする (相対なら stdin の cwd から)。文字列でない・在る dir でなければ stdin の cwd のまま
mkdir -p "${work}/w/sub" "${work}/other"
for row in "$(jq -cn --arg p "${work}/other" '$p') ${work}/other" "\"sub\" ${work}/w/sub" "\"none\" ${work}/w" "\"/none/dir\" ${work}/w" \
  "\"~/x\" ${work}/w" "\"\" ${work}/w" "null ${work}/w" "5 ${work}/w" "[\"sub\"] ${work}/w"; do
  given=${row%% *}
  want=${row#* }
  rm -f "${work}/captured.json"
  jq -cn --arg cwd "${work}/w" --argjson wd "${given}" '{cwd:$cwd,toolCall:{name:"run_command",args:{CommandLine:"git push",Cwd:$wd}}}' \
    | bash "${adapter}" "${fake_allow}" >/dev/null
  if [[ $(jq -r '.cwd + " " + .tool_input.command' "${work}/captured.json" 2>/dev/null) == "${want} git push" ]]; then
    ok "run_command の Cwd ${given//${work}/<work>} で、cwd を ${want//${work}/<work>} にして渡す"
  else
    ng "run_command の Cwd ${given}" "cap=$(cat "${work}/captured.json" 2>/dev/null)"
  fi
done

# 5. 対象外ツール・不正 JSON・guard 異常終了は allow で exit 0
rm -f "${work}/captured.json"
out=$(printf '%s\n' '{"cwd":"/w","toolCall":{"name":"read_file","args":{"Path":"a.txt"}}}' | bash "${adapter}" "${fake_deny}")
if [[ $(jq -r '.decision' <<<"${out}") == allow && ! -e ${work}/captured.json ]]; then
  ok "対象外ツールは guard を呼ばず allow を返す"
else
  ng "対象外ツール" "out=${out}"
fi

out=$(printf 'not json\n' | bash "${adapter}" "${fake_deny}")
if [[ $(jq -r '.decision' <<<"${out}") == allow ]]; then
  ok "不正 JSON は allow を返す"
else
  ng "不正 JSON" "out=${out}"
fi

out=$(printf '%s\n' '{"cwd":"/w","toolCall":{"name":"run_command","args":{"CommandLine":"echo hi"}}}' | bash "${adapter}" "${fake_fail}")
if [[ $(jq -r '.decision' <<<"${out}") == allow ]]; then
  ok "guard が非 0 終了しても allow を返す"
else
  ng "guard 失敗" "out=${out}"
fi

# 6. 本物の gist-guard.sh と結合 (MCP gist ツールと gh gist create)
gist_guard="${claude_hooks}/gist-guard.sh"
out=$(printf '%s\n' '{"cwd":"/w","toolCall":{"name":"mcp_github_create_gist","args":{"description":"x"}}}' | bash "${adapter}" "${gist_guard}")
if [[ $(jq -r '.decision' <<<"${out}") == deny ]]; then
  ok "本物の gist-guard.sh と結合し mcp_github_create_gist を deny する"
else
  ng "本物 gist-guard MCP" "out=${out}"
fi

out=$(printf '%s\n' '{"cwd":"/w","toolCall":{"name":"run_command","args":{"CommandLine":"gh gist create a.txt"}}}' | bash "${adapter}" "${gist_guard}")
if [[ $(jq -r '.decision' <<<"${out}") == deny ]]; then
  ok "本物の gist-guard.sh と結合し run_command の gh gist create を deny する"
else
  ng "本物 gist-guard run_command" "out=${out}"
fi

# 7. 本物の docs-guard.sh と結合 (dotfiles repo の docs/ への書き込みを deny)
docs_guard="${claude_hooks}/docs-guard.sh"
fake_dotfiles="${work}/dotfiles"
mkdir -p "${fake_dotfiles}/docs"
git -C "${fake_dotfiles}" init -q
git -C "${fake_dotfiles}" remote add origin "https://github.com/pollenjp/dotfiles.git"
out=$(printf '{"cwd":"%s","toolCall":{"name":"write_file","args":{"Path":"docs/plan.md"}}}\n' "${fake_dotfiles}" | bash "${adapter}" "${docs_guard}")
if [[ $(jq -r '.decision' <<<"${out}") == deny ]]; then
  ok "本物の docs-guard.sh と結合し dotfiles/docs/ への write_file を deny する"
else
  ng "本物 docs-guard" "out=${out}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
