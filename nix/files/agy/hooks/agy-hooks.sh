# shellcheck shell=bash
#
# Antigravity (agy) の入力と答えの直し方。入口 bash-hooks.sh が `bash-hooks.sh <event> agy` のときに source する (入口が呼ぶ関数は、入口の頭の
# 「Claude Code でないエージェント」)。登録は nix/scripts/bootstrap-agy-hooks.sh (hooks.json のキー dotfiles-hooks)。
#
# ## 入力の直し方 (toolCall → Claude Code の形)
#
#   run_command                       Bash。args.CommandLine を command へ。打つ前は、args.Cwd (コマンドが走る dir。相対なら cwd から) が在る dir なら
#                                     それを cwd にする (git push の押す先を読む guard が、その dir の repo を見る)。文字列でない・在る dir で
#                                     なければ cwd のまま (無い dir を渡すと、guard は自分の PWD の repo を見て判定が緩む)。打った後は result
#                                     (道具の出力の文) を tool_response.stdout、error を error へ
#   write_file・write_to_file         Write。args.Path・args.TargetFile (相対なら cwd から) を file_path へ。打った後は、Overwrite も Append も true で
#                                     なく error が空なら、新しく作ったとみて tool_response.type を create にする (agy は、Overwrite が無ければ
#                                     既にあるファイルに書けない)
#   edit_file                         Edit。同じく args.Path。打つ前だけ
#   replace_file_content・multi_…     Edit。同じく args.TargetFile。打つ前だけ
#   read_file・view_file              Skill。打った後だけ。args.Path (AbsolutePath も見る) が ~/.gemini/config/skills/<名前>/SKILL.md で、頭から
#                                     読んだとき (StartLine が無いか 1 以下) だけ、tool_input.skill を <名前> にする。agy には Skill tool が無く、
#                                     skill を使うときは SKILL.md をこの道具で読む (symlink の skill も置き場のパスのまま来る)。/<名前> で人が
#                                     呼んだ skill は本文が直に入り、道具の呼び出しが無いので場面にならない
#   mcp_*・名前に gist を含む道具     mcp__<…> の名前に直し、args をそのまま渡す。打つ前だけ
#   ほか                              hook を流さない
#
# 打った後の session_id には conversationId を渡す (video-offer-nudge.sh の「このセッションでは作らない」の印)。rootConversationId が
# conversationId と違えば subagent の中なので agent_id も渡す (video-offer-nudge.sh は subagent の中では黙る)。
#
# ## 流す hook
#
# 下の dotfiles_agent_prepare の表。並びは、1 本ずつ登録していたときに agy が流した順 (キーの名前の順) と同じ。lang-nudge と ntn-auth-nudge の
# 打つ前の分は、agy の PreToolUse に文を差し込む口が無いので、打った後に PreToolUse の入力 (hook_event_name だけが違う) で流す
# (コマンドを打った後の知らせになる)。
#
# ## 答え
#
#   PreToolUse     {"decision":"deny","reason":…} か {"decision":"allow"}。agy は止めた hook の後ろを流さないので、上の並びで最初の「止める」の
#                  わけだけを返す (残りの hook は待たずに切る)
#   PostToolUse    いつも {}。agy の PostToolUse の出力は overwriteResult (道具の結果の差し替え) だけで、文脈に文を足す口が無い。出た文は会話ごとの
#                  控え (<artifactDirectoryPath>/scratch/dotfiles-nudge.jsonl) に足し、次の PreInvocation が差し込む
#   PreInvocation  控えがあれば取り出して消し、同じ文を 1 回にまとめて injectSteps の systemMessage で差し込む。無ければ {}。モデルを呼ぶ
#                  たびに流れるので、控えが無ければ jq も起こさずに抜ける
#
# 道具の結果を返したあとには必ずモデルが呼ばれるので、文は Claude Code の PostToolUse とほぼ同じ時に届く。控えは agy が会話ごとに作る dir
# (subagent は自分の dir) に置くので、会話をまたいで混ざらない。取り出すときは mv で名前を替えてから読むので、読んでいる間に足された行は次の
# 呼び出しで届く。
#
# 答えずに終わった hook の名前は、止めるときはわけの後ろに、ほかは控えに書く (PreToolUse・PostToolUse の出力には画面に出す口が無い)。
#
# どんな失敗でも exit 0 で終え、妥当な JSON を返す (agy は不正な出力を記録して通す)。

# shellcheck disable=SC2034,SC2154 # 入口 bash-hooks.sh と変数を渡し合う (ファイル全体)

# 念押しの hook が skill の有る無しを見る dir。skillOverrides を書く settings.json は無いので、skill があれば知らせる
dotfiles_agent_config=${HOME}/.gemini/config
dotfiles_agy_pending=scratch/dotfiles-nudge.jsonl
dotfiles_agy_dir=""
dotfiles_agy_call=""
dotfiles_agy_answer='{}'

# 直した入力と控える欄を bash の代入 (@sh で quote したもの) にして出す。shell_dir と shell_in は、run_command の args.Cwd と、それを cwd に
# した入力 (cwd と違うときだけ。在る dir かは bash で見る)
# shellcheck disable=SC2016 # jq の式
dotfiles_agy_jq='
  def text: if type == "string" then . elif . == null or . == false then "" else tojson end;
  def resolve($cwd):
    if type != "string" or . == "" then ""
    elif startswith("/") or $cwd == "" then .
    else ($cwd | sub("/+$"; "")) + "/" + .
    end;
  def norm_mcp:
    if startswith("mcp__") then . elif startswith("mcp_") then "mcp__" + ltrimstr("mcp_") else "mcp__" + . end;
  def emit:
    @sh "dotfiles_in+=(\(tojson)) dotfiles_in_event+=(\(.hook_event_name)) dotfiles_in_tool+=(\(.tool_name)) dotfiles_in_cwd+=(\(.cwd))",
    (.tool_input | @sh "dotfiles_in_path+=(\(.file_path // .notebook_path | text)) dotfiles_in_command+=(\(.command | text))");
  def before($name; $args; $cwd):
    {hook_event_name: "PreToolUse", cwd: $cwd}
    | if $name == "run_command" then .tool_name = "Bash" | .tool_input = {command: ($args.CommandLine // "")}
      elif $name == "write_file" then .tool_name = "Write" | .tool_input = {file_path: ($args.Path | resolve($cwd))}
      elif $name == "edit_file" then .tool_name = "Edit" | .tool_input = {file_path: ($args.Path | resolve($cwd))}
      elif $name == "write_to_file" then .tool_name = "Write" | .tool_input = {file_path: ($args.TargetFile | resolve($cwd))}
      elif $name == "replace_file_content" or $name == "multi_replace_file_content" then
        .tool_name = "Edit" | .tool_input = {file_path: ($args.TargetFile | resolve($cwd))}
      elif ($name | startswith("mcp_")) or ($name | test("gist"; "i")) then .tool_name = ($name | norm_mcp) | .tool_input = $args
      else empty
      end;
  def after($name; $args; $cwd; $err):
    {hook_event_name: "PostToolUse", cwd: $cwd, session_id: (.conversationId | strings // "")}
      + ((.rootConversationId | strings // "") as $root | (.conversationId | strings // "") as $conv
         | if $root != "" and $conv != "" and $root != $conv then {agent_id: $conv} else {} end)
      + {result: (.result | strings // "")}
    | if $name == "run_command" then
        .tool_name = "Bash" | .tool_input = {command: ($args.CommandLine | strings // "")} | .tool_response = {stdout: .result}
        | if $err != "" then .error = $err else . end
      elif ($name == "write_file" or $name == "write_to_file") and $err == "" and $args.Overwrite != true and $args.Append != true then
        .tool_name = "Write" | .tool_response = {type: "create"}
        | .tool_input = {file_path: ((if $name == "write_file" then $args.Path else $args.TargetFile end) | resolve($cwd))}
      elif ($name == "read_file" or $name == "view_file") and (((($args.StartLine // 1) | tonumber?) // 1) <= 1) then
        ([($args.Path // $args.AbsolutePath // "") | strings | select(startswith($skills)) | ltrimstr($skills)
          | capture("^(?<n>[A-Za-z0-9._-]+)/SKILL\\.md$")? | .n][0]) as $skill
        | if $skill == null then empty
          else .tool_name = "Skill" | .tool_input = {skill: $skill} | .tool_response = {success: ($err == "")}
          end
      else empty
      end
    | del(.result);
  select(type == "object" and (.toolCall | type) == "object")
  | (.cwd | strings // "") as $cwd
  | (.toolCall.name | strings // "") as $name
  | (.toolCall.args | objects // {}) as $args
  | @sh "dotfiles_agy_dir=\(.artifactDirectoryPath | strings // "") dotfiles_agy_call=\(.toolCall.id | strings // "")",
    (if $ev == "PreToolUse" then
       before($name; $args; $cwd)
       | emit,
         (($args.Cwd | resolve($cwd)) as $dir
          | select(.tool_name == "Bash" and ($dir | startswith("/")) and $dir != $cwd)
          | .cwd = $dir | @sh "dotfiles_agy_shell_dir=\($dir) dotfiles_agy_shell_in=\(tojson)")
     else after($name; $args; $cwd; (.error | strings // "")) | emit
     end)
'

# することが無いときの答えを出して終える
dotfiles_agy_quit() {
  printf '%s\n' "${dotfiles_agy_answer}"
  exit 0
}

# 控えを取り出して差し込む (PreInvocation)
dotfiles_agy_inject() {
  local dir="" taking text re='"artifactDirectoryPath"[[:space:]]*:[[:space:]]*"([^"\\]*)"'
  if [[ ${dotfiles_hook_input} =~ ${re} ]]; then
    dir=${BASH_REMATCH[1]}
  elif [[ ${dotfiles_hook_input} == *artifactDirectoryPath* ]]; then
    dir=$(jq -r '.artifactDirectoryPath | strings' <<<"${dotfiles_hook_input}" 2>/dev/null) || dir=""
  fi
  [[ ${dir} == /* && -f ${dir}/${dotfiles_agy_pending} ]] || dotfiles_agy_quit
  taking=${dir}/${dotfiles_agy_pending}.taking.$$
  mv -f "${dir}/${dotfiles_agy_pending}" "${taking}" 2>/dev/null || dotfiles_agy_quit
  text=$(jq -rs '[.[] | objects | .message | strings | select(length > 0)] | reduce .[] as $m ([]; if index([$m]) then . else . + [$m] end) | join("\n")' "${taking}" 2>/dev/null) || text=""
  rm -f "${taking}"
  [[ -n ${text} ]] || dotfiles_agy_quit
  jq -cn --arg t "${text}" '{injectSteps: [{systemMessage: {systemMessage: $t}}]}' || dotfiles_agy_quit
  exit 0
}

# 引数は、前の版の登録の形のときだけ来る: <hook のパス> [--event PreToolUse] (打つ前の口は guard、打った後の口は念押し)
dotfiles_agent_prepare() {
  local code of=0 dotfiles_agy_shell_dir="" dotfiles_agy_shell_in=""
  local after='"hook_event_name":"PostToolUse"' before='"hook_event_name":"PreToolUse"'
  [[ ${dotfiles_hook_event} != PreInvocation ]] || dotfiles_agy_inject
  [[ ${dotfiles_hook_event} != PreToolUse ]] || dotfiles_agy_answer='{"decision":"allow"}'
  code=$(jq -r --arg ev "${dotfiles_hook_event}" --arg skills "${dotfiles_agent_config}/skills/" "${dotfiles_agy_jq}" <<<"${dotfiles_hook_input}" 2>/dev/null) \
    || dotfiles_agy_quit
  eval "${code}"
  [[ ${dotfiles_agy_dir} == /* && -d ${dotfiles_agy_dir} ]] || dotfiles_agy_dir=""
  ((${#dotfiles_in[@]} > 0)) || dotfiles_agy_quit
  if [[ ${dotfiles_hook_event} == PreToolUse ]]; then
    if [[ -n ${dotfiles_agy_shell_dir} && -d ${dotfiles_agy_shell_dir} ]]; then
      dotfiles_in[0]=${dotfiles_agy_shell_in}
      dotfiles_in_cwd[0]=${dotfiles_agy_shell_dir}
    fi
  else
    # 文を控える所が無ければ、念押しを流さない
    [[ -n ${dotfiles_agy_dir} ]] || dotfiles_agy_quit
    # 打つ前の入力で流す念押しの分 (1 番)
    dotfiles_in+=("${dotfiles_in[0]/"${after}"/"${before}"}")
    dotfiles_in_event+=(PreToolUse)
    dotfiles_in_tool+=("${dotfiles_in_tool[0]}")
    dotfiles_in_cwd+=("${dotfiles_in_cwd[0]}")
    dotfiles_in_path+=("${dotfiles_in_path[0]}")
    dotfiles_in_command+=("${dotfiles_in_command[0]}")
  fi
  if (($# > 0)); then
    [[ -f $1 ]] || dotfiles_agy_quit
    dotfiles_hook_kind=guard
    [[ ${dotfiles_hook_event} == PreToolUse ]] || dotfiles_hook_kind=nudge
    [[ ${2-} != --event || ${3-} != PreToolUse || ${dotfiles_hook_event} == PreToolUse ]] || of=1
    dotfiles_hook_names=("$1")
    dotfiles_hook_of=("${of}")
    return
  fi
  case ${dotfiles_hook_event}:${dotfiles_in_tool[0]} in
    PreToolUse:Bash)
      dotfiles_hook_names=(gist-guard install-iac-guard nix-managed-guard op-reason-guard public-vocab-guard xref-guard)
      dotfiles_hook_of=(0 0 0 0 0 0)
      ;;
    PreToolUse:Write | PreToolUse:Edit) dotfiles_hook_names=(docs-guard nix-managed-guard) dotfiles_hook_of=(0 0) ;;
    PreToolUse:*) dotfiles_hook_names=(gist-guard) dotfiles_hook_of=(0) ;;
    PostToolUse:Bash)
      dotfiles_hook_names=(lang-nudge ntn-auth-nudge ntn-auth-nudge pr-assignee-nudge video-offer-nudge)
      dotfiles_hook_of=(1 1 0 0 0)
      ;;
    PostToolUse:Write) dotfiles_hook_names=(video-offer-nudge) dotfiles_hook_of=(0) ;;
    PostToolUse:Skill) dotfiles_hook_names=(run-through-nudge) dotfiles_hook_of=(0) ;;
  esac
}

# PreToolUse で「止める」が出たか。出たら、答えを agy の形で控える
dotfiles_agent_enough() {
  local deny
  [[ ${dotfiles_hook_event} == PreToolUse ]] || return 1
  deny=$(jq -c 'select(.hookSpecificOutput.permissionDecision == "deny")
    | {decision: "deny", reason: ((.hookSpecificOutput.permissionDecisionReason // "") | tostring | sub("\n+$"; ""))}' <<<"$1" 2>/dev/null) || {
    # 直せなくても、「止める」と書いてある答えは止める
    [[ $1 =~ \"permissionDecision\"[[:space:]]*:[[:space:]]*\"deny\" ]] || return 1
    deny='{"decision":"deny","reason":"blocked by guard"}'
  }
  [[ -n ${deny} ]] || return 1
  dotfiles_agy_answer=${deny}
}

# 文を 1 つ控えに足す: <hook の名前> <文>
dotfiles_agy_keep() {
  [[ -n ${dotfiles_agy_dir} ]] && mkdir -p "${dotfiles_agy_dir}/scratch" 2>/dev/null || return 0
  jq -cn --arg n "$1" --arg id "${dotfiles_agy_call}" --arg m "$2" '{nudge: $n, toolCallId: $id, message: $m}' \
    >>"${dotfiles_agy_dir}/${dotfiles_agy_pending}" 2>/dev/null || true
}

dotfiles_agent_answer() {
  local i message
  if [[ ${dotfiles_hook_event} == PostToolUse ]]; then
    for i in "${!answers[@]}"; do
      message=$(jq -r '.hookSpecificOutput.additionalContext // empty | strings' <<<"${answers[i]}" 2>/dev/null) || message=""
      [[ -z ${message} ]] || dotfiles_agy_keep "$(basename -- "${answered[i]}" .sh)" "${message}"
    done
  fi
  if [[ -n ${notice} && ${dotfiles_agy_answer} == '{"decision":"deny"'* ]]; then
    # 知らせを足せなくても、「止める」は落とさない
    message=$(jq -c --arg m "${notice}" '.reason += "\n\n" + $m' <<<"${dotfiles_agy_answer}" 2>/dev/null) || message=""
    dotfiles_agy_answer=${message:-${dotfiles_agy_answer}}
  elif [[ -n ${notice} ]]; then
    dotfiles_agy_keep bash-hooks "${notice}"
  fi
  printf '%s\n' "${dotfiles_agy_answer}"
}
