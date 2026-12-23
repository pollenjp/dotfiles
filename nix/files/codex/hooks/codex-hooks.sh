# shellcheck shell=bash
#
# Codex CLI の入力と答えの直し方。入口 bash-hooks.sh が `bash-hooks.sh <event> codex` のときに source する (入口が呼ぶ関数は、入口の頭の
# 「Claude Code でないエージェント」)。登録は nix/scripts/bootstrap-codex-hooks.sh (~/.codex/hooks.json)。
#
# ## 入力の直し方
#
#   Bash・shell・exec_command・shell_command   Bash。tool_input.command (配列なら空白でつなぐ) か cmd を command へ。打つ前は、tool_input.workdir
#                                              (コマンドが走る dir。相対なら cwd から) が在る dir なら、それを cwd にする (git push の押す先を
#                                              読む guard が、その dir の repo を見る)。文字列でない・在る dir でなければ cwd のまま (無い dir を
#                                              渡すと、guard は自分の PWD の repo を見て判定が緩む)。打った後は tool_response (文字列なら
#                                              そのまま、object なら stdout・stderr・output・aggregated_output・formatted_output の文字列を改行で
#                                              つなぐ) を tool_response.stdout へ
#   打った後の、コマンドの中の                 Skill (tool_input.skill は <名前>。tool_response.exit_code が 0 でない数なら success を false)。
#   <置き場>/skills/<名前>/SKILL.md            置き場は ~/.codex・$CODEX_HOME・${CODEX_HOME} の字か、${CODEX_HOME:-~/.codex} を展開したパス。
#                                              Codex には Skill tool が無く、暗黙に選んだ skill は一覧のパスの SKILL.md をシェルで開いて読む。
#                                              $<名前> で人が呼んだ skill は本文が直に入り、場面にならない
#   Write・write_file・write_to_file           Write。file_path・path・Path・TargetFile (相対なら cwd から) を file_path へ。打つ前だけ
#   Edit・MultiEdit・NotebookEdit・edit_file・ Edit。同じく file_path へ。打つ前だけ
#   replace_file_content・multi_replace_…
#   apply_patch (と、patch を持つ Write・Edit) Codex のファイル編集の道具。patch の文は tool_input.command に来る (版によって input・patch・
#                                              raw_input の名でも、tool_input そのものの文字列でも来るので、この順に、空でない初めのものを読む)。
#                                              打つ前は「*** Add File: <パス>」「*** Move to:」を Write、「*** Update File:」「*** Delete File:」を
#                                              Edit にして (相対パスは cwd から)、ファイルごとに guard を流す。patch にパスが無ければ file_path・path
#                                              を見る。Codex の matcher は apply_patch を Write・Edit の名でも当てるので、その名で patch が来ても
#                                              同じに読む。打った後は「*** Add File:」ごとに Write (tool_response.type は create)
#   mcp_*・mcp__*・名前に gist を含む道具      mcp__<…> の名前に直し、tool_input はそのまま。打つ前だけ
#   ほか                                       hook を流さない
#
# ## 答え
#
# hookSpecificOutput の 1 行 (何も無ければ無出力。Codex は無出力を「足すものなし」と読む)。Codex は別々の hook の答えを、止めるわけは登録の順で
# 最初の 1 つ、additionalContext は (止めるときも) 全部として読む (codex-rs/hooks/src/events/pre_tool_use.rs) ので、まとめた答えも同じにする。
# 流す hook の並びは、1 本ずつ登録していたときの順と同じ。答えずに終わった hook の名前は systemMessage で会話の画面に出す。

# shellcheck disable=SC2034,SC2154 # 入口 bash-hooks.sh と変数を渡し合う (ファイル全体)

# 念押しの hook が skill の有る無しを見る dir。skillOverrides を書く settings.json は無いので、skill があれば知らせる
dotfiles_agent_config=${CODEX_HOME:-${HOME}/.codex}

# 直した入力と控える欄を bash の代入 (@sh で quote したもの) にして出す。shell_dir と shell_in は、シェルの tool_input.workdir と、それを cwd に
# した入力 (cwd と違うときだけ。在る dir かは bash で見る)
# shellcheck disable=SC2016 # jq の式
dotfiles_codex_jq='
  def text: if type == "string" then . elif . == null or . == false then "" else tojson end;
  def resolve($cwd):
    if type != "string" or . == "" then ""
    elif startswith("/") or $cwd == "" then .
    else ($cwd | sub("/+$"; "")) + "/" + .
    end;
  def norm_mcp:
    if startswith("mcp__") then . elif startswith("mcp_") then "mcp__" + ltrimstr("mcp_") else "mcp__" + . end;
  def norm_cmd:
    (.command // .cmd // "") | if type == "array" then map(tostring) | join(" ") elif type == "string" then . else "" end;
  def response:
    if type == "string" then .
    elif type == "object" then [.stdout, .stderr, .output, .aggregated_output, .formatted_output] | map(strings) | join("\n")
    else ""
    end;
  def is_shell: IN("Bash", "shell", "exec_command", "shell_command");
  def patch_text:
    if type == "string" then . elif type == "object" then [.command, .input, .patch, .raw_input] | map(strings | select(. != "")) | first // "" else "" end;
  # apply_patch の patch の対象のファイル ([tool_name, パス])。Add File・Move to は新しく作る (Write)、ほかは今あるファイルを変える (Edit)
  def patch_targets:
    split("\n")[] | sub("^[ \t]+"; "")
    | (capture("^\\*\\*\\* (?:Add File|Move to):[ \t]*(?<p>.*?)[ \t\r]*$") | ["Write", .p]),
      (capture("^\\*\\*\\* (?:Update File|Delete File):[ \t]*(?<p>.*?)[ \t\r]*$") | ["Edit", .p])
    | select(.[1] != "");
  # コマンドの中で読む Codex の skill の SKILL.md の <名前> (重なりは 1 つ)
  def skill_reads:
    . as $cmd
    | [$cmd | match("[/\\\\]skills[/\\\\](?<n>[A-Za-z0-9._-]+)[/\\\\]SKILL\\.md"; "g")
       | . as $m | ($cmd[0:$m.offset]) as $before
       | select(($before | test("(\\.codex|CODEX_HOME\\}?)$")) or ($home != "" and ($before | endswith($home))))
       | $m.captures[0].string] | unique;
  def emit:
    @sh "dotfiles_in+=(\(tojson)) dotfiles_in_event+=(\(.hook_event_name)) dotfiles_in_tool+=(\(.tool_name)) dotfiles_in_cwd+=(\(.cwd))",
    (.tool_input | @sh "dotfiles_in_path+=(\(.file_path // .notebook_path | text)) dotfiles_in_command+=(\(.command | text))");
  select(type == "object")
  | (.cwd | strings // "") as $cwd
  | (.tool_name | strings // "") as $name
  | (.tool_input // {}) as $ti
  | {hook_event_name: $ev, cwd: $cwd, session_id: (.session_id | strings // "")} as $base
  | if $ev == "PreToolUse" then
      [$ti | patch_text | patch_targets] as $targets
      | if $name == "apply_patch" or (($name == "Write" or $name == "Edit") and $targets != []) then
          (if $targets != [] then $targets[]
           elif ($ti | type) == "object" then ([$ti.file_path, $ti.path] | map(strings | select(. != "")) | first // empty) | ["Edit", .]
           else empty
           end) as [$tool, $path]
          | $base + {tool_name: $tool, tool_input: {file_path: ($path | resolve($cwd))}} | emit
        elif ($ti | type) != "object" then empty
        elif $name | is_shell then
          $base + {tool_name: "Bash", tool_input: {command: ($ti | norm_cmd)}}
          | emit,
            (($ti.workdir | resolve($cwd)) as $dir
             | select(($dir | startswith("/")) and $dir != $cwd)
             | .cwd = $dir | @sh "dotfiles_codex_shell_dir=\($dir) dotfiles_codex_shell_in=\(tojson)")
        elif $name | IN("Write", "write_file", "write_to_file") then
          $base + {tool_name: "Write", tool_input: {file_path: (($ti.file_path // $ti.path // $ti.Path // $ti.TargetFile // "") | resolve($cwd))}} | emit
        elif $name | IN("Edit", "MultiEdit", "NotebookEdit", "edit_file", "replace_file_content", "multi_replace_file_content") then
          $base + {tool_name: "Edit",
                   tool_input: {file_path: (($ti.file_path // $ti.notebook_path // $ti.path // $ti.Path // $ti.TargetFile // "") | resolve($cwd))}} | emit
        elif ($name | startswith("mcp_")) or ($name | test("gist"; "i")) then
          $base + {tool_name: ($name | norm_mcp), tool_input: $ti} | emit
        else empty
        end
    elif ($ti | type) != "object" then empty
    elif $name | is_shell then
      ($ti | norm_cmd) as $cmd
      | (.tool_response | if type == "object" and (.exit_code | type) == "number" then .exit_code == 0 else true end) as $ok
      | ($base + {tool_name: "Bash", tool_input: {command: $cmd}, tool_response: {stdout: (.tool_response | response)}}),
        ($cmd | skill_reads[] | $base + {tool_name: "Skill", tool_input: {skill: .}, tool_response: {success: $ok}})
      | emit
    elif $name | IN("apply_patch", "Write", "Edit") then
      (($ti.command // $ti.input // $ti.patch // "") | strings)
      | split("\n")[] | capture("^\\*\\*\\* Add File: (?<p>.+?)\\s*$")? | .p
      | $base + {tool_name: "Write", tool_input: {file_path: resolve($cwd)}, tool_response: {type: "create"}} | emit
    else empty
    end
'

# 引数は、前の版の登録の形のときだけ来る: <hook のパス> (打つ前の口は guard。打った後の口は念押しで、打つ前にも登録していたので event を入力から読む)
dotfiles_agent_prepare() {
  local code all dotfiles_codex_shell_dir="" dotfiles_codex_shell_in=""
  if (($# > 0)) && [[ ${dotfiles_hook_event} == PreToolUse ]]; then
    dotfiles_hook_kind=guard
  elif (($# > 0)); then
    dotfiles_hook_kind=nudge
    [[ ! ${dotfiles_hook_input} =~ \"hook_event_name\"[[:space:]]*:[[:space:]]*\"(PreToolUse|PostToolUse)\" ]] || dotfiles_hook_event=${BASH_REMATCH[1]}
  fi
  code=$(jq -r --arg ev "${dotfiles_hook_event}" --arg home "${dotfiles_agent_config%/}" "${dotfiles_codex_jq}" <<<"${dotfiles_hook_input}" 2>/dev/null) || exit 0
  eval "${code}"
  ((${#dotfiles_in[@]} > 0)) || exit 0
  if [[ -n ${dotfiles_codex_shell_dir} && -d ${dotfiles_codex_shell_dir} ]]; then
    dotfiles_in[0]=${dotfiles_codex_shell_in}
    dotfiles_in_cwd[0]=${dotfiles_codex_shell_dir}
  fi
  all=${!dotfiles_in[*]}
  if (($# > 0)); then
    [[ -f $1 ]] || exit 0
    # 打つ前の念押しが見るのはシェルのコマンドだけ
    [[ ${dotfiles_hook_event}:${dotfiles_hook_kind} != PreToolUse:nudge || ${dotfiles_in_tool[0]} == Bash ]] || exit 0
    dotfiles_hook_names=("$1")
    dotfiles_hook_of=("${all}")
    return
  fi
  case ${dotfiles_hook_event}:${dotfiles_in_tool[0]} in
    PreToolUse:Bash)
      dotfiles_hook_names=(xref-guard gist-guard install-iac-guard nix-managed-guard op-reason-guard public-vocab-guard lang-nudge ntn-auth-nudge)
      dotfiles_hook_of=(0 0 0 0 0 0 0 0)
      ;;
    PreToolUse:Write | PreToolUse:Edit) dotfiles_hook_names=(docs-guard nix-managed-guard) dotfiles_hook_of=("${all}" "${all}") ;;
    PreToolUse:*) dotfiles_hook_names=(gist-guard) dotfiles_hook_of=(0) ;;
    PostToolUse:Bash)
      dotfiles_hook_names=(pr-assignee-nudge video-offer-nudge)
      dotfiles_hook_of=(0 0)
      # 1 番からは Skill (コマンドが読んだ SKILL.md ごと)
      if [[ ${all} == *' '* ]]; then
        dotfiles_hook_names+=(run-through-nudge)
        dotfiles_hook_of+=("${all#* }")
      fi
      dotfiles_hook_names+=(ntn-auth-nudge)
      dotfiles_hook_of+=(0)
      ;;
    PostToolUse:Write) dotfiles_hook_names=(video-offer-nudge) dotfiles_hook_of=("${all}") ;;
  esac
}

dotfiles_agent_enough() { return 1; }

dotfiles_agent_answer() {
  local answer out valid=""
  # 読めない答えは除く (1 つの壊れた答えで、ほかの「止める」を落とさない)
  for answer in "${answers[@]}"; do
    valid+=$(jq -c 'objects' <<<"${answer}" 2>/dev/null)$'\n' || true
  done
  [[ -n ${valid//$'\n'/}${notice} ]] || return 0
  out=$(jq -sc --arg event "${dotfiles_hook_event}" --arg notice "${notice}" '
    [.[].hookSpecificOutput | objects] as $all
    | [$all[] | select(.permissionDecision == "deny") | (.permissionDecisionReason // "") | tostring | sub("\n+$"; "")] as $deny
    | ([$all[] | .additionalContext | strings | sub("\n+$"; "") | select(. != "")] | join("\n")) as $context
    | (if $event == "PreToolUse" and $deny != [] then {permissionDecision: "deny", permissionDecisionReason: $deny[0]} else {} end) as $decision
    | (if $context != "" then {additionalContext: $context} else {} end) as $more
    | (if $notice != "" then {systemMessage: $notice} else {} end)
      + (if $decision + $more != {} then {hookSpecificOutput: ({hookEventName: $event} + $decision + $more)} else {} end)
    | select(. != {})' <<<"${valid}" 2>/dev/null) || {
    # 合わせられなくても、最初の「止める」は落とさない
    out=""
    while IFS= read -r answer; do
      [[ ${answer} != *'"permissionDecision":"deny"'* ]] || {
        out=${answer}
        break
      }
    done <<<"${valid}"
  }
  [[ -z ${out} ]] || printf '%s\n' "${out}"
}
