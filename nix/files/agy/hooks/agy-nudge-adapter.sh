#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) で、Claude Code 用の念押しの hook (nudge。pr-assignee-nudge.sh・video-offer-nudge.sh・lang-nudge.sh・
# run-through-nudge.sh・ntn-auth-nudge.sh) を使い回すアダプタ。
#
# 使い方:
#   agy-nudge-adapter.sh <nudge スクリプトのパス> [--event PreToolUse]   (PostToolUse に登録する)
#   agy-nudge-adapter.sh --inject                                        (PreInvocation に登録する)
#
# ## なぜ 2 つに分けるか
#
# agy の PostToolUse の出力は overwriteResult (道具の結果の差し替え) だけで、Claude Code の additionalContext に当たる口が無い。
# 文脈に文を差し込めるのは PreInvocation (モデルを呼ぶ直前。道具の結果を返したあとの呼び出しの前にも毎回走る) の injectSteps だけ。
# そこで道具の結果は書き換えず、次の 2 段で渡す (agy の hooks.json の文書の PreInvocation の「Firing cadence and debouncing」の形):
#
#   1. PostToolUse (<nudge>): agy の入力を Claude Code の形へ直して nudge を流し、出た additionalContext を会話ごとの控え
#      (<artifactDirectoryPath>/scratch/dotfiles-nudge.jsonl) に 1 行足す。stdout はいつも {}
#   2. PreInvocation (--inject): 控えがあれば取り出して消し、同じ文を 1 回にまとめて injectSteps の systemMessage で差し込む。
#      控えが無ければ {}
#
# 道具の結果を返したあとには必ずモデルが呼ばれるので、念押しは Claude Code の PostToolUse とほぼ同じ時 (次のモデルの呼び出し) に届く。
#
# - 控えは artifactDirectoryPath (agy が会話ごとに作る dir。subagent は自分の dir) の scratch/ に置くので、会話をまたいで混ざらない
# - 取り出すときは mv で控えの名前を替えてから読んで消す。読んでいる間に足された行は次の控えに入り、次の呼び出しで届く
# - 同じ文が控えに 2 行あれば 1 回だけ差し込む。差し込んだ控えは消すので、同じ念押しを 2 度差し込まない
#
# ## 入力の直し方 (PostToolUse の toolCall → Claude Code の形)
#
#   run_command     Bash。args.CommandLine を tool_input.command、result (agy が渡す道具の出力の文) を tool_response.stdout、error を error へ
#   write_to_file   Write。Overwrite も Append も true でなく error が空なら、新しく作ったとみて tool_response.type を create にする
#                   (agy の write_to_file は、Overwrite が無ければ既にあるファイルに書けず error になる)
#   read_file       Skill。args.Path (view_file は AbsolutePath も見る) が ~/.gemini/config/skills/<名前>/SKILL.md で、頭から読んだとき
#   view_file       (StartLine が無いか 1 以下) だけ、tool_input.skill を <名前>、tool_response.success を「error が空」にする。
#                   agy には Skill tool が無く、skill を使うときは SKILL.md をこの道具で読む (agy 1.5.27 で確かめた。symlink の skill も
#                   置き場のパスのまま来る)。superpowers の skill かどうかは run-through-nudge.sh が決める (PJP_HOOK_AGENT=agy で、素の
#                   名前を superpowers:<名前> と読む)。/<名前> で人が呼んだ skill は本文が直に入り、道具の呼び出しが無いので場面にならない
#   ほか            nudge を流さない
#
# session_id には conversationId を渡す (video-offer-nudge.sh の「このセッションでは作らない」の印)。rootConversationId が
# conversationId と違えば subagent の中なので agent_id を渡す (video-offer-nudge.sh は subagent の中では黙る)。
#
# --event PreToolUse は、Claude Code で PreToolUse に登録する nudge (lang-nudge.sh と、ntn-auth-nudge.sh の打つ前の分) を PostToolUse で
# 流すときに付ける。agy の PreToolUse にも差し込む口が無いので、agy ではコマンドを打った後の知らせになる。
#
# nudge は CLAUDE_CONFIG_DIR=~/.gemini/config で流す (skill の有る無しを agy の skill の置き場 ~/.gemini/config/skills で見る。
# skillOverrides を書く settings.json は無いので、skill があれば知らせる)。PJP_HOOK_AGENT=agy も渡し、nudge の文から Claude Code
# 固有の言い方を外させる。
#
# どんな失敗でも exit 0 で終え、PostToolUse にも PreInvocation にも妥当な JSON ({} か injectSteps) を返す (agy は不正な出力を
# 記録して通すが、ログを汚さない)。

set -u -o pipefail

# 書き手 (agy) を待たせないよう、先に stdin を読み切る
input=$(cat) || {
  printf '{}\n'
  exit 0
}

empty_and_exit() {
  printf '{}\n'
  exit 0
}

command -v jq &>/dev/null || empty_and_exit

pending_name="dotfiles-nudge.jsonl"

# 会話の dir (artifactDirectoryPath)。絶対パスの dir でなければ空
artifact_dir=$(jq -r '(.artifactDirectoryPath // "") | strings' <<<"${input}" 2>/dev/null) || artifact_dir=""
[[ ${artifact_dir} == /* && -d ${artifact_dir} ]] || artifact_dir=""

if [[ ${1:-} == --inject ]]; then
  [[ -n ${artifact_dir} ]] || empty_and_exit
  pending="${artifact_dir}/scratch/${pending_name}"
  [[ -f ${pending} ]] || empty_and_exit
  taking="${pending}.taking.$$"
  mv -f "${pending}" "${taking}" 2>/dev/null || empty_and_exit
  text=$(jq -rs '[.[] | objects | .message | strings | select(length > 0)] | reduce .[] as $m ([]; if index([$m]) then . else . + [$m] end) | join("\n")' "${taking}" 2>/dev/null) || text=""
  rm -f "${taking}"
  [[ -n ${text} ]] || empty_and_exit
  jq -cn --arg t "${text}" '{injectSteps: [{systemMessage: {systemMessage: $t}}]}' || printf '{}\n'
  exit 0
fi

nudge=${1:-}
event=PostToolUse
if [[ ${2:-} == --event && -n ${3:-} ]]; then
  event=$3
fi
[[ -n ${nudge} && -f ${nudge} ]] || empty_and_exit
[[ -n ${artifact_dir} ]] || empty_and_exit

claude_input=$(jq -c --arg ev "${event}" --arg skills "${HOME}/.gemini/config/skills/" '
  def resolve_path($p; $cwd):
    if ($p | type) != "string" or $p == "" then ""
    elif ($p | startswith("/")) then $p
    elif ($cwd | type) == "string" and $cwd != "" then (($cwd | sub("/+$"; "")) + "/" + $p)
    else $p
    end;
  if (type != "object") or ((.toolCall | type) != "object") then empty
  else
    (.cwd // "") as $cwd
    | (.toolCall.name // "") as $name
    | (.toolCall.args // {}) as $args
    | ((.conversationId // "") | strings) as $conv
    | ((.rootConversationId // "") | strings) as $root
    | ((.error // "") | strings) as $err
    | {hook_event_name: $ev, cwd: $cwd, session_id: $conv}
      + (if $root != "" and $conv != "" and $root != $conv then {agent_id: $conv} else {} end)
      + (if $name == "run_command" then
          {tool_name: "Bash",
           tool_input: {command: (($args.CommandLine // "") | strings)},
           tool_response: {stdout: ((.result // "") | strings)}}
          + (if $err != "" then {error: $err} else {} end)
        elif $name == "write_to_file" and $err == "" and ($args.Overwrite != true) and ($args.Append != true) then
          {tool_name: "Write",
           tool_input: {file_path: resolve_path(($args.TargetFile // ""); $cwd)},
           tool_response: {type: "create"}}
        elif ($name == "read_file" or $name == "view_file")
          and (((($args.StartLine // 1) | tonumber?) // 1) <= 1) then
          ([($args.Path // $args.AbsolutePath // "") | strings | select(startswith($skills)) | ltrimstr($skills)
            | capture("^(?<n>[A-Za-z0-9._-]+)/SKILL\\.md$")? | .n][0]) as $skill
          | if $skill == null then {tool_name: ""}
            else {tool_name: "Skill", tool_input: {skill: $skill}, tool_response: {success: ($err == "")}}
            end
        else {tool_name: ""}
        end)
    | select(.tool_name != "")
  end
' <<<"${input}" 2>/dev/null) || empty_and_exit
[[ -n ${claude_input} ]] || empty_and_exit

out=$(printf '%s\n' "${claude_input}" | CLAUDE_CONFIG_DIR="${HOME}/.gemini/config" PJP_HOOK_AGENT=agy "${BASH:-bash}" "${nudge}" 2>/dev/null) || out=""
[[ -n ${out} ]] || empty_and_exit
message=$(jq -r '.hookSpecificOutput.additionalContext // empty | strings' <<<"${out}" 2>/dev/null) || message=""
[[ -n ${message} ]] || empty_and_exit

mkdir -p "${artifact_dir}/scratch" 2>/dev/null || empty_and_exit
tool_id=$(jq -r '(.toolCall.id // "") | strings' <<<"${input}" 2>/dev/null) || tool_id=""
jq -cn --arg m "${message}" --arg id "${tool_id}" --arg n "$(basename -- "${nudge}" .sh)" \
  '{nudge: $n, toolCallId: $id, message: $m}' >>"${artifact_dir}/scratch/${pending_name}" 2>/dev/null || true
empty_and_exit
