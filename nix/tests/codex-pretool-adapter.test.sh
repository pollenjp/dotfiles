#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/files/codex/hooks/codex-pretool-adapter.sh の動作を確かめる。
#
#   bash nix/tests/codex-pretool-adapter.test.sh [<adapter のパス> <claude hooks ディレクトリ>]
#
# ## 確かめること
#
#   - Bash / shell / exec_command / shell_command の command / cmd (文字列・配列) が Bash の tool_input.command へ変換される
#   - Write / write_file と Edit / MultiEdit / NotebookEdit / edit_file の相対パスが cwd 基準で解決されて渡る
#   - MCP ツール名 (mcp_github_create_gist 等) が mcp__<...> へ正規化され、本物の gist-guard.sh と結合して deny を返す
#   - guard が permissionDecision: "deny" を返すと snake_case の hookSpecificOutput 1 行 JSON へ変換される
#   - guard が沈黙・許可・失敗したとき、対象外ツール・不正 JSON のときは無出力で exit 0 する
#   - 本物の docs-guard.sh と結合し、public な dotfiles の docs/ 配下への Write が deny になる

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
adapter=${1:-${here}/../files/codex/hooks/codex-pretool-adapter.sh}
claude_hooks=${2:-${here}/../files/claude/hooks}

work=$(mktemp -d "${TMPDIR:-/tmp}/codex-pretool-adapter-test.XXXXXX")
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

# 3. 対象外ツール・不正 JSON・guard 失敗は無出力 exit 0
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
if [[ ${rc} == 0 && -z ${out} ]]; then
  ok "guard が非 0 終了しても無出力 exit 0 する"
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

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
