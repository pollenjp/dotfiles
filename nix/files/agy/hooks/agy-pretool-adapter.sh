#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の PreToolUse フックから、既存の Claude Code 用 guard スクリプトを呼び出すアダプタ。
#
# 使い方:
#   agy-pretool-adapter.sh <guard スクリプトのパス>
#
# Antigravity の PreToolUse は stdin に camelCase の JSON を渡し、stdout に
# {"decision":"deny","reason":"..."} または {"decision":"allow"} を期待する (終了コード 0)。
# このスクリプトは stdin を Claude Code の PreToolUse 形式 (snake_case) へ変換して既存の guard へ渡し、
# guard が permissionDecision == "deny" を返したときだけ deny に変換して返す。
# guard が沈黙・許可・失敗したとき、または入力が不正・jq が無いときは allow を返して exit 0 で終える。

set -u -o pipefail

# 書き手 (agy) を待たせないよう、先に stdin を読み切る
input=$(cat) || {
  printf '{"decision":"allow"}\n'
  exit 0
}

allow_and_exit() {
  printf '{"decision":"allow"}\n'
  exit 0
}

guard=${1:-}
[[ -n ${guard} && -f ${guard} && (-x ${guard} || ${guard} == *.sh) ]] || allow_and_exit
command -v jq &>/dev/null || allow_and_exit

# run_command の args.Cwd (コマンドが走る dir。相対なら stdin の cwd 基準)。文字列でない・在る dir でなければ空にし、stdin の cwd を使う
# (無い dir を渡すと、guard は自分の PWD の repo を見て判定が緩む)
shell_cwd=$(jq -r '
  if type != "object" then empty
  else
    (.cwd | strings // "") as $cwd
    | (.toolCall | objects | .args | objects | .Cwd | strings // "") as $wd
    | if $wd == "" or ($wd | startswith("/")) then $wd
      elif $cwd == "" then ""
      else ($cwd | sub("/+$"; "")) + "/" + $wd
      end
  end
' <<<"${input}" 2>/dev/null) || shell_cwd=""
[[ -n ${shell_cwd} && -d ${shell_cwd} ]] || shell_cwd=""

# Antigravity の PreToolUse 入力 (camelCase) を Claude Code の PreToolUse 入力 (snake_case) へ変換する。
# - write_file / edit_file は args.Path を、write_to_file / replace_file_content / multi_replace_file_content は
#   args.TargetFile を取り出し、相対パスなら stdin の cwd 基準で解決して Write / Edit の file_path に渡す。
# - run_command は args.CommandLine を Bash の command に渡す。args.Cwd が在る dir なら、それを cwd にする
#   (git push の押す先を読む guard が、その dir の repo を見る)。
# - MCP ツール (mcp_* または名前に gist を含むツール) は gist-guard.sh が認識する mcp__<...> の形へ正規化して渡す。
# - 対象外のツール名は空文字を返して guard を呼ばずに allow する。
claude_input=$(jq -c --arg shell_cwd "${shell_cwd}" '
  def resolve_path($p; $cwd):
    if ($p | type) != "string" or $p == "" then ""
    elif ($p | startswith("/")) then $p
    elif ($cwd | type) == "string" and $cwd != "" then (($cwd | sub("/+$"; "")) + "/" + $p)
    else $p
    end;
  def norm_mcp($n):
    if ($n | startswith("mcp__")) then $n
    elif ($n | startswith("mcp_")) then "mcp__" + ($n | ltrimstr("mcp_"))
    else "mcp__" + $n
    end;
  if (type != "object") or ((.toolCall | type) != "object") then empty
  else
    (.cwd // "") as $cwd
    | (.toolCall.name // "") as $name
    | (.toolCall.args // {}) as $args
    | if $name == "write_file" then
        {hook_event_name: "PreToolUse", tool_name: "Write", cwd: $cwd,
         tool_input: {file_path: resolve_path(($args.Path // ""); $cwd)}}
      elif $name == "edit_file" then
        {hook_event_name: "PreToolUse", tool_name: "Edit", cwd: $cwd,
         tool_input: {file_path: resolve_path(($args.Path // ""); $cwd)}}
      elif $name == "write_to_file" then
        {hook_event_name: "PreToolUse", tool_name: "Write", cwd: $cwd,
         tool_input: {file_path: resolve_path(($args.TargetFile // ""); $cwd)}}
      elif ($name == "replace_file_content" or $name == "multi_replace_file_content") then
        {hook_event_name: "PreToolUse", tool_name: "Edit", cwd: $cwd,
         tool_input: {file_path: resolve_path(($args.TargetFile // ""); $cwd)}}
      elif $name == "run_command" then
        {hook_event_name: "PreToolUse", tool_name: "Bash",
         cwd: (if $shell_cwd != "" then $shell_cwd else $cwd end),
         tool_input: {command: ($args.CommandLine // "")}}
      elif (($name | startswith("mcp_")) or ($name | test("gist"; "i"))) then
        {hook_event_name: "PreToolUse", tool_name: norm_mcp($name), cwd: $cwd,
         tool_input: $args}
      else
        empty
      end
  end
' <<<"${input}" 2>/dev/null) || allow_and_exit

[[ -n ${claude_input} ]] || allow_and_exit

if [[ ${guard} == *.sh ]]; then
  guard_out=$(printf '%s\n' "${claude_input}" | "${BASH:-bash}" "${guard}" 2>/dev/null) || guard_out=""
else
  guard_out=$(printf '%s\n' "${claude_input}" | "${guard}" 2>/dev/null) || guard_out=""
fi
[[ -n ${guard_out} ]] || allow_and_exit

decision=$(jq -r '.hookSpecificOutput.permissionDecision // empty' <<<"${guard_out}" 2>/dev/null) || decision=""
if [[ ${decision} == deny ]]; then
  reason=$(jq -r '.hookSpecificOutput.permissionDecisionReason // ""' <<<"${guard_out}" 2>/dev/null) || reason=""
  jq -cn --arg r "${reason}" '{decision: "deny", reason: $r}' || printf '{"decision":"deny","reason":"blocked by guard"}\n'
  exit 0
fi

allow_and_exit
