#!/usr/bin/env bash
# shellcheck shell=bash
#
# Codex CLI の PreToolUse フックから、既存の Claude Code 用 guard スクリプトを呼び出すアダプタ。
#
# 使い方:
#   codex-pretool-adapter.sh <guard スクリプトのパス>
#
# Codex CLI の PreToolUse は stdin に snake_case の JSON を渡し、拒否するときだけ stdout に
# {"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"..."}}
# を返す (終了コード 0)。許可・無介入のときは無出力で exit 0。
# 既存の guard スクリプトが期待する Claude Code のツール名・引数形へ正規化して渡し、
# permissionDecision == "deny" のときだけ 1 行 JSON を出力する。

set -u -o pipefail

# 書き手 (codex) を待たせないよう、先に stdin を読み切る
input=$(cat) || exit 0

guard=${1:-}
[[ -n ${guard} && -f ${guard} && (-x ${guard} || ${guard} == *.sh) ]] || exit 0
command -v jq &>/dev/null || exit 0

claude_input=$(jq -c '
  def resolve_path($p; $cwd):
    if ($p | type) != "string" or $p == "" then ""
    elif ($p | startswith("/")) then $p
    elif ($cwd | type) == "string" and $cwd != "" then (($cwd | sub("/+$"; "")) + "/" + $p)
    else $p
    end;
  def norm_cmd($ti):
    ($ti.command // $ti.cmd // "") as $c
    | if ($c | type) == "array" then ($c | map(tostring) | join(" "))
      elif ($c | type) == "string" then $c
      else ""
      end;
  def norm_mcp($n):
    if ($n | startswith("mcp__")) then $n
    elif ($n | startswith("mcp_")) then "mcp__" + ($n | ltrimstr("mcp_"))
    else "mcp__" + $n
    end;
  if (type != "object") then empty
  else
    (.cwd // "") as $cwd
    | (.tool_name // "") as $name
    | (.tool_input // {}) as $ti
    | if ($ti | type) != "object" then empty
      elif ($name == "Bash" or $name == "shell" or $name == "exec_command" or $name == "shell_command") then
        {hook_event_name: "PreToolUse", tool_name: "Bash", cwd: $cwd,
         tool_input: {command: norm_cmd($ti)}}
      elif ($name == "Write" or $name == "write_file" or $name == "write_to_file") then
        {hook_event_name: "PreToolUse", tool_name: "Write", cwd: $cwd,
         tool_input: {file_path: resolve_path(($ti.file_path // $ti.path // $ti.Path // $ti.TargetFile // ""); $cwd)}}
      elif ($name == "Edit" or $name == "MultiEdit" or $name == "NotebookEdit"
            or $name == "edit_file" or $name == "replace_file_content" or $name == "multi_replace_file_content") then
        {hook_event_name: "PreToolUse", tool_name: "Edit", cwd: $cwd,
         tool_input: {file_path: resolve_path(($ti.file_path // $ti.notebook_path // $ti.path // $ti.Path // $ti.TargetFile // ""); $cwd)}}
      elif (($name | startswith("mcp__")) or ($name | startswith("mcp_")) or ($name | test("gist"; "i"))) then
        {hook_event_name: "PreToolUse", tool_name: norm_mcp($name), cwd: $cwd,
         tool_input: $ti}
      else
        empty
      end
  end
' <<<"${input}" 2>/dev/null) || exit 0

[[ -n ${claude_input} ]] || exit 0

if [[ ${guard} == *.sh ]]; then
  guard_out=$(printf '%s\n' "${claude_input}" | "${BASH:-bash}" "${guard}" 2>/dev/null) || guard_out=""
else
  guard_out=$(printf '%s\n' "${claude_input}" | "${guard}" 2>/dev/null) || guard_out=""
fi
[[ -n ${guard_out} ]] || exit 0

decision=$(jq -r '.hookSpecificOutput.permissionDecision // empty' <<<"${guard_out}" 2>/dev/null) || decision=""
if [[ ${decision} == deny ]]; then
  reason=$(jq -r '.hookSpecificOutput.permissionDecisionReason // ""' <<<"${guard_out}" 2>/dev/null) || reason=""
  jq -cn --arg r "${reason}" '{
    hookSpecificOutput: {
      hookEventName: "PreToolUse",
      permissionDecision: "deny",
      permissionDecisionReason: $r
    }
  }' || printf '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"blocked by guard"}}\n'
fi

exit 0
