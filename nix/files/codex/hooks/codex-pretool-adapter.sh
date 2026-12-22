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
#
# ## 入力の直し方
#
#   Bash・shell・exec_command・shell_command   Bash。tool_input.command (配列なら空白でつなぐ) か cmd を command へ。tool_input.workdir
#                                              (コマンドが走る dir。相対なら cwd から) が在る dir なら、それを cwd にする (git push の
#                                              押す先を読む guard が、その dir の repo を見る)。文字列でない・在る dir でなければ
#                                              cwd のまま (無い dir を渡すと、guard は自分の PWD の repo を見て判定が緩む)
#   Write・write_file・write_to_file           Write。file_path・path・Path・TargetFile (相対なら cwd から) を file_path へ
#   Edit・MultiEdit・NotebookEdit・edit_file・  Edit。同じく file_path へ
#   replace_file_content・multi_replace_file_content
#   apply_patch (と、patch を持つ Write・Edit)  Codex のファイル編集の道具。patch の文は tool_input.command に来る (Codex の hook の
#                                              文書。版によって input・patch・raw_input の名でも、tool_input そのものの文字列でも来るので、
#                                              この順に、空でない初めのものを読む)。「*** Add File: <パス>」「*** Move to:」を Write、「*** Update File:」
#                                              「*** Delete File:」を Edit にして (相対パスは cwd から)、ファイルごとに guard を流す。どれかが
#                                              deny なら、最初の deny を返す。apply_patch で patch にパスが無ければ file_path・path を見る。
#                                              Codex の matcher は apply_patch を Write・Edit の名でも当てるので、その名で patch が来ても
#                                              同じに読む (patch の無い Write・Edit は下の行)
#   mcp_*・mcp__*・名前に gist を含む道具       mcp__<…> の名前に直し、tool_input はそのまま
#   ほか                                       guard を流さない

set -u -o pipefail

# 書き手 (codex) を待たせないよう、先に stdin を読み切る
input=$(cat) || exit 0

guard=${1:-}
[[ -n ${guard} && -f ${guard} && (-x ${guard} || ${guard} == *.sh) ]] || exit 0
command -v jq &>/dev/null || exit 0

# シェルの tool_input.workdir (上の「入力の直し方」)。使えなければ空
shell_cwd=$(jq -r '
  if type != "object" then empty
  else
    (.cwd | strings // "") as $cwd
    | (.tool_input | objects | .workdir | strings // "") as $wd
    | if $wd == "" or ($wd | startswith("/")) then $wd
      elif $cwd == "" then ""
      else ($cwd | sub("/+$"; "")) + "/" + $wd
      end
  end
' <<<"${input}" 2>/dev/null) || shell_cwd=""
[[ -n ${shell_cwd} && -d ${shell_cwd} ]] || shell_cwd=""

# Claude Code の形の入力を 1 行に 1 つ (apply_patch で複数のファイルを触れば複数)
claude_inputs=$(jq -c --arg shell_cwd "${shell_cwd}" '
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
  # apply_patch の patch の対象のファイル ([tool_name, パス])。Add File・Move to は新しく作る (Write)、ほかは今あるファイルを変える (Edit)
  def patch_targets($patch):
    $patch | split("\n")[] | sub("^[ \t]+"; "")
    | (capture("^\\*\\*\\* (?:Add File|Move to):[ \t]*(?<p>.*?)[ \t\r]*$") | ["Write", .p]),
      (capture("^\\*\\*\\* (?:Update File|Delete File):[ \t]*(?<p>.*?)[ \t\r]*$") | ["Edit", .p])
    | select(.[1] != "");
  if (type != "object") then empty
  else
    (.cwd // "") as $cwd
    | (.tool_name // "") as $name
    | (.tool_input // {}) as $ti
    | (if ($ti | type) == "string" then $ti
       elif ($ti | type) == "object" then ([$ti.command, $ti.input, $ti.patch, $ti.raw_input] | map(strings | select(. != "")) | first // "")
       else "" end) as $patch
    | [patch_targets($patch)] as $targets
    | if $name == "apply_patch" or (($name == "Write" or $name == "Edit") and $targets != []) then
        (if $targets != [] then $targets[]
         elif ($ti | type) == "object" then
           ([$ti.file_path, $ti.path] | map(strings | select(. != "")) | first // empty) | ["Edit", .]
         else empty end)
        | {hook_event_name: "PreToolUse", tool_name: .[0], cwd: $cwd,
           tool_input: {file_path: resolve_path(.[1]; $cwd)}}
      elif ($ti | type) != "object" then empty
      elif ($name == "Bash" or $name == "shell" or $name == "exec_command" or $name == "shell_command") then
        {hook_event_name: "PreToolUse", tool_name: "Bash",
         cwd: (if $shell_cwd != "" then $shell_cwd else $cwd end),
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

[[ -n ${claude_inputs} ]] || exit 0

# 1 つの入力を guard に流し、deny ならその理由を出して 0 で返す (deny でなければ 1)
run_guard() {
  local one=$1 guard_out decision
  if [[ ${guard} == *.sh ]]; then
    guard_out=$(printf '%s\n' "${one}" | "${BASH:-bash}" "${guard}" 2>/dev/null) || guard_out=""
  else
    guard_out=$(printf '%s\n' "${one}" | "${guard}" 2>/dev/null) || guard_out=""
  fi
  [[ -n ${guard_out} ]] || return 1
  decision=$(jq -r '.hookSpecificOutput.permissionDecision // empty' <<<"${guard_out}" 2>/dev/null) || decision=""
  [[ ${decision} == deny ]] || return 1
  jq -r '.hookSpecificOutput.permissionDecisionReason // ""' <<<"${guard_out}" 2>/dev/null || true
  return 0
}

while IFS= read -r one; do
  [[ -n ${one} ]] || continue
  if reason=$(run_guard "${one}"); then
    jq -cn --arg r "${reason}" '{
      hookSpecificOutput: {
        hookEventName: "PreToolUse",
        permissionDecision: "deny",
        permissionDecisionReason: $r
      }
    }' || printf '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"blocked by guard"}}\n'
    exit 0
  fi
done <<<"${claude_inputs}"

exit 0
