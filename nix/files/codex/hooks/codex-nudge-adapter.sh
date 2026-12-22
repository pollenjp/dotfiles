#!/usr/bin/env bash
# shellcheck shell=bash
#
# Codex CLI の PreToolUse・PostToolUse から、Claude Code 用の念押しの hook (nudge。pr-assignee-nudge.sh・video-offer-nudge.sh・
# lang-nudge.sh・run-through-nudge.sh・ntn-auth-nudge.sh) を使い回すアダプタ。
#
# 使い方:
#   codex-nudge-adapter.sh <nudge スクリプトのパス>
#
# Codex の PreToolUse・PostToolUse は、Claude Code と同じく hookSpecificOutput.additionalContext で文脈に文を差し込める (どちらも
# 止めずに足すだけ)。入力も snake_case で、hook_event_name・tool_name・tool_input・tool_response・session_id・cwd が来る。
# ここは Codex のツール名と引数・出力の形を nudge が読む Claude Code の形へ直し、nudge の additionalContext をそのまま返す。
#
# ## 入力の直し方
#
#   Bash・shell・exec_command・shell_command   Bash。tool_input.command (配列なら空白でつなぐ) か cmd を command へ、tool_response
#                                              (文字列ならそのまま、object なら stdout・stderr・output・aggregated_output・
#                                              formatted_output の文字列をつなぐ) を tool_response.stdout へ
#                                              PostToolUse では、コマンドの中の「<Codex の skill の置き場>/skills/<名前>/SKILL.md」
#                                              (置き場は ~/.codex・$CODEX_HOME・${CODEX_HOME} の字か、${CODEX_HOME:-~/.codex} を展開したパス) ごとに
#                                              Skill (tool_input.skill は <名前>。tool_response.exit_code が 0 でない数なら success を false) も足す。
#                                              Codex には Skill tool が無く、暗黙に選んだ skill は一覧のパスの SKILL.md をシェルで開いて読む。
#                                              superpowers の skill かどうかは run-through-nudge.sh が決める (PJP_HOOK_AGENT=codex で、素の
#                                              名前を superpowers:<名前> と読む)。$<名前> で人が呼んだ skill は本文が直に入り、場面にならない
#   apply_patch・Write・Edit                   PostToolUse だけ。tool_input.command の patch の「*** Add File: <パス>」ごとに Write
#                                              (tool_response.type は create。相対パスは cwd から) にして nudge を流し、出た文をつなぐ
#   ほか                                       nudge を流さない
#
# nudge は CLAUDE_CONFIG_DIR=${CODEX_HOME:-~/.codex} で流す (skill の有る無しを Codex の skill の置き場 ~/.codex/skills で見る。
# skillOverrides を書く settings.json は無いので、skill があれば知らせる)。PJP_HOOK_AGENT=codex も渡し、nudge の文から Claude Code
# 固有の言い方を外させる。
#
# 想定外の入力・nudge の失敗では何も出さずに exit 0 (Codex は無出力を「足すものなし」と読む)。

set -u -o pipefail

# 書き手 (codex) を待たせないよう、先に stdin を読み切る
input=$(cat) || exit 0

nudge=${1:-}
[[ -n ${nudge} && -f ${nudge} ]] || exit 0
command -v jq &>/dev/null || exit 0

# Claude Code の形の入力を 1 行に 1 つ (apply_patch で複数のファイルを作れば複数)
codex_home=${CODEX_HOME:-${HOME}/.codex}
claude_inputs=$(jq -c --arg home "${codex_home%/}" '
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
  def norm_resp($r):
    if ($r | type) == "string" then $r
    elif ($r | type) == "object" then
      [$r.stdout, $r.stderr, $r.output, $r.aggregated_output, $r.formatted_output] | map(strings) | join("\n")
    else ""
    end;
  # コマンドの中で読む Codex の skill の SKILL.md の <名前> (重なりは 1 つ)
  def skill_reads($cmd):
    [$cmd | match("[/\\\\]skills[/\\\\](?<n>[A-Za-z0-9._-]+)[/\\\\]SKILL\\.md"; "g")
     | . as $m | ($cmd[0:$m.offset]) as $before
     | select(($before | test("(\\.codex|CODEX_HOME\\}?)$")) or ($home != "" and ($before | endswith($home))))
     | $m.captures[0].string] | unique;
  if (type != "object") then empty
  else
    (.cwd // "") as $cwd
    | (.hook_event_name // "") as $ev
    | (.tool_name // "") as $name
    | (.tool_input // {}) as $ti
    | {hook_event_name: $ev, cwd: $cwd, session_id: ((.session_id // "") | strings)} as $base
    | if ($ev != "PreToolUse" and $ev != "PostToolUse") or ($ti | type) != "object" then empty
      elif ($name == "Bash" or $name == "shell" or $name == "exec_command" or $name == "shell_command") then
        norm_cmd($ti) as $cmd
        | ($base + {tool_name: "Bash", tool_input: {command: $cmd}}
           + (if $ev == "PostToolUse" then {tool_response: {stdout: norm_resp(.tool_response)}} else {} end)),
          (if $ev == "PostToolUse" then
             (.tool_response | if type == "object" and (.exit_code | type) == "number" then .exit_code == 0 else true end) as $ok
             | skill_reads($cmd)[]
             | $base + {tool_name: "Skill", tool_input: {skill: .}, tool_response: {success: $ok}}
           else empty end)
      elif $ev == "PostToolUse" and ($name == "apply_patch" or $name == "Write" or $name == "Edit") then
        (($ti.command // $ti.input // $ti.patch // "") | strings) as $patch
        | $patch | split("\n")[] | capture("^\\*\\*\\* Add File: (?<p>.+?)\\s*$")? | .p
        | $base + {tool_name: "Write", tool_input: {file_path: resolve_path(.; $cwd)}, tool_response: {type: "create"}}
      else
        empty
      end
  end
' <<<"${input}" 2>/dev/null) || exit 0
[[ -n ${claude_inputs} ]] || exit 0

event=$(jq -r '.hook_event_name // empty' <<<"${input}" 2>/dev/null) || exit 0
messages=()
while IFS= read -r one; do
  [[ -n ${one} ]] || continue
  out=$(printf '%s\n' "${one}" | CLAUDE_CONFIG_DIR="${CODEX_HOME:-${HOME}/.codex}" PJP_HOOK_AGENT=codex "${BASH:-bash}" "${nudge}" 2>/dev/null) || out=""
  [[ -n ${out} ]] || continue
  m=$(jq -r '.hookSpecificOutput.additionalContext // empty | strings' <<<"${out}" 2>/dev/null) || m=""
  [[ -n ${m} ]] && messages+=("${m}")
done <<<"${claude_inputs}"
((${#messages[@]} > 0)) || exit 0

jq -cn --arg ev "${event}" --arg msg "$(printf '%s\n' "${messages[@]}")" \
  '{hookSpecificOutput: {hookEventName: $ev, additionalContext: ($msg | rtrimstr("\n"))}}' || true
exit 0
