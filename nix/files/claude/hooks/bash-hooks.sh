#!/usr/bin/env bash
# shellcheck shell=bash
#
# tool の hook の入口。stdin の入力を 1 回だけ読み、隣の hook を並べて流し、答えを 1 つに合わせて返す。
#
#   bash-hooks.sh PreToolUse | PostToolUse | PostToolUseFailure           Claude Code の Bash の tool
#   bash-hooks.sh PreToolUse | PostToolUse | PreInvocation agy            Antigravity (隣の agy-hooks.sh)
#   bash-hooks.sh PreToolUse | PostToolUse codex                          Codex CLI (隣の codex-hooks.sh)
#
# hook を 1 本ずつ登録すると、tool を 1 回使うたびに hook の数だけ bash・cat・jq が起きる (dotfiles-private の ADR 174)。
# 判定は隣の hook (<名前>.sh) が持ち、ここには書かない。hook は 1 本でも動く (試験は 1 本ずつも流す)。
#
# ## Claude Code でないエージェント
#
# hook はどれも Claude Code の入力を読み、Claude Code の形で答える。隣の <エージェント>-hooks.sh が、入力の直し方・流す hook・答えの形を持つ:
#
#   dotfiles_agent_prepare [<引数>…]  直した入力を dotfiles_in (と、控える欄の dotfiles_in_*) に、流す hook を dotfiles_hook_names に、その hook に
#                                     流す入力の番号を dotfiles_hook_of に並べる (することが無ければ、自分で答えて exit)
#   dotfiles_agent_enough <答え>      その答えで決まったなら 0 (残りの hook を待たずに切る)
#   dotfiles_agent_answer             answers (answered が同じ順の hook の名前) と、答えずに終わった hook を知らせる文 notice (無ければ空) から、
#                                     エージェントの形の答えを出す
#   dotfiles_agent_config             念押しの hook に渡す CLAUDE_CONFIG_DIR (skill の有る無しを見る所)
#
# 1 本ずつ登録した前の版の形 (<エージェント>-pretool-adapter.sh などの口) は、流す hook をパスで渡す (`bash-hooks.sh PreToolUse agy <パス>`)。
# 念押しかどうかは、名前でなく渡した口で決まる (dotfiles_hook_kind)。
#
# ## hook との約束
#
#   - hook は subshell で source する (引数なし・stdin は空・stderr は捨てる)。1 本が落ちても (構文の誤り・未定義の変数・kill・壊れた出力) ほかは流れる
#   - hook は答えを JSON で stdout に出し、止めるときも permissionDecision で返す。終了コードは見ない (終了コード 2 では止まらない)
#   - 入力は変数 dotfiles_hook_input、欄は関数 field で渡す。hook は、どちらも無ければ自分で stdin と jq で読む
#   - 打つ前 (Claude Code でなければ、いつも) は、コマンド・cwd などの欄を jq 1 回で読んで控える。控えていない欄は field がその都度 jq で読む
#   - 早く抜ける条件は、それぞれの hook の頭に置く (ここに写さない)
#   - 0 以外の終了コードで終わった・答えずに消えた・時間切れの hook は、名前を会話の画面に出す (systemMessage)。入口はいつも 0 で終わるので、
#     出さないと、守りが壊れても誰も気づかない。hook は EXIT の trap を持たない (入口が終了コードを知るのに使う)
#
# ## 時間切れ
#
# Claude Code は時間切れになった hook の出力を捨ててコマンドを通す。入口が時間切れになると全部の守りが一緒に外れるので、hook ごとに
# dotfiles_hook_limit 秒で切り、答えの出たものだけを返す。hook は並べて流すので、入口は dotfiles_hook_limit 秒と少しで返る。
#
# エージェントは、入口が終わるだけでなく、渡した stdout と stderr のパイプが閉じるのも待つ。切った hook が起こした git や gh がパイプを握って残ると、
# 入口が答えを出して終わっても、外側の時間切れまで待たれて「止める」ごと捨てられる。そこで、hook にはどちらのパイプも渡さず、切るときは下の
# プロセスごと止める
#
# ## 答えの合わせ方 (Claude Code が別々の hook の答えを合わせるのと同じ。ADR 174。ほかのエージェントは <エージェント>-hooks.sh)
#
#   permissionDecision   deny > defer > ask > allow で、一番強いもの。わけは、その答えを出した hook の分だけを空行でつなぐ
#   additionalContext    全部を改行でつなぐ
#   systemMessage        全部を改行でつなぐ
#   ほかの欄             登録の順で先のもの
#
# 答えが 1 つなら、そのまま返す。いつも終了コード 0 で終える (止めるのは JSON の permissionDecision)。

set -u -o pipefail

dotfiles_hook_input=$(cat) || exit 0
dotfiles_hook_event=${1-}
dotfiles_hook_agent=${2:-claude}
dotfiles_hook_dir=${BASH_SOURCE[0]%/*}
[[ ${dotfiles_hook_dir} != "${BASH_SOURCE[0]}" ]] || dotfiles_hook_dir=.
# hook 1 本の時間切れ (秒)。登録の timeout (600。scripts/bootstrap-claude-hook.sh) より短くする
dotfiles_hook_limit=540

declare -A dotfiles_hook_fields=()
dotfiles_hook_names=()
dotfiles_hook_of=()
dotfiles_hook_kind=""
dotfiles_in=() dotfiles_in_event=() dotfiles_in_tool=() dotfiles_in_cwd=() dotfiles_in_path=() dotfiles_in_command=()
case ${dotfiles_hook_agent}:${dotfiles_hook_event} in
  claude:PreToolUse)
    dotfiles_hook_names=(nix-managed-guard ssh-agent-notice xref-guard op-reason-guard gist-guard install-iac-guard lang-nudge
      public-vocab-guard ntn-auth-nudge)
    ;;
  claude:PostToolUse | claude:PostToolUseFailure) dotfiles_hook_names=(ssh-agent-notice op-reason-guard ntn-auth-nudge) ;;
  agy:PreToolUse | agy:PostToolUse | agy:PreInvocation | codex:PreToolUse | codex:PostToolUse)
    # shellcheck source=/dev/null
    . "${dotfiles_hook_dir}/${dotfiles_hook_agent}-hooks.sh" || exit 0
    dotfiles_agent_prepare "${@:3}"
    ;;
  *)
    echo "bash-hooks: event を渡してください (PreToolUse・PostToolUse・PostToolUseFailure。Claude Code でなければ、その後ろに agy か codex)" >&2
    exit 0
    ;;
esac

# 控えた欄。鍵は field に渡す jq の path。event は登録の引数で分かる。tool の名前は、JSON の文字列の中では " が \" になるので、この形は鍵にだけ当たる
if [[ ${dotfiles_hook_agent} == claude ]]; then
  dotfiles_hook_fields['.hook_event_name']=${dotfiles_hook_event}
  if [[ ${dotfiles_hook_input} =~ \"tool_name\"[[:space:]]*:[[:space:]]*\"Bash\" ]]; then
    dotfiles_hook_fields['.tool_name']=Bash
  fi
fi
if [[ ${dotfiles_hook_agent}:${dotfiles_hook_event} == claude:PreToolUse ]] \
  && dotfiles_hook_out=$(jq -r '
    def f(p): (try p catch null) // "";
    [f(.tool_name), f(.cwd), f(.tool_input.file_path // .tool_input.notebook_path), f(.tool_input.command)]
    | if all(.[]; type == "string") and all(.[:3][]; contains("\n") | not) then .[], "." else empty end
  ' <<<"${dotfiles_hook_input}" 2>/dev/null) && [[ -n ${dotfiles_hook_out} ]]; then
  for dotfiles_hook_key in .tool_name .cwd '.tool_input.file_path // .tool_input.notebook_path'; do
    dotfiles_hook_fields[${dotfiles_hook_key}]=${dotfiles_hook_out%%$'\n'*}
    dotfiles_hook_out=${dotfiles_hook_out#*$'\n'}
  done
  dotfiles_hook_fields['.tool_input.command']=${dotfiles_hook_out%$'\n'.}
fi

# shellcheck disable=SC2329 # 下で source する隣の hook が呼ぶ
field() {
  if [[ -n ${dotfiles_hook_fields[$1]+x} ]]; then
    printf '%s\n' "${dotfiles_hook_fields[$1]}"
  else
    jq -r "$1 // empty" <<<"${dotfiles_hook_input}" 2>/dev/null || true
  fi
}

# 念押しの hook か (番号)
dotfiles_is_nudge() {
  case ${dotfiles_hook_kind:-${dotfiles_hook_names[$1]}} in
    nudge | *-nudge) return 0 ;;
    *) return 1 ;;
  esac
}

# 直した入力の 1 つ (番号) を、これから source する hook の入力と欄にする。念押しには、エージェントの名前と設定の dir も渡す
dotfiles_agent_use() {
  dotfiles_hook_input=${dotfiles_in[$1]}
  dotfiles_hook_fields=(
    ['.hook_event_name']=${dotfiles_in_event[$1]}
    ['.tool_name']=${dotfiles_in_tool[$1]}
    ['.cwd']=${dotfiles_in_cwd[$1]}
    ['.tool_input.file_path // .tool_input.notebook_path']=${dotfiles_in_path[$1]}
    ['.tool_input.command']=${dotfiles_in_command[$1]}
  )
  if dotfiles_is_nudge "${dotfiles_hook_i}"; then
    # shellcheck disable=SC2154 # 隣の <エージェント>-hooks.sh が入れる
    export CLAUDE_CONFIG_DIR=${dotfiles_agent_config} PJP_HOOK_AGENT=${dotfiles_hook_agent}
  fi
  # パスで渡された hook は、入力を stdin からも読める
  [[ ${dotfiles_hook_names[dotfiles_hook_i]} != */* ]] || exec <<<"${dotfiles_hook_input}"
}

dotfiles_hook_fds=()
dotfiles_hook_pids=()
for dotfiles_hook_i in "${!dotfiles_hook_names[@]}"; do
  exec {dotfiles_hook_fd}< <(
    trap 'printf "\036%s" "$?"' EXIT
    exec </dev/null 2>/dev/null
    dotfiles_hook_file=${dotfiles_hook_names[dotfiles_hook_i]}
    [[ ${dotfiles_hook_file} == */* ]] || dotfiles_hook_file=${dotfiles_hook_dir}/${dotfiles_hook_file}.sh
    # shellcheck disable=SC2086 # 番号の並び
    set -- ${dotfiles_hook_of[dotfiles_hook_i]-}
    if (($# > 1)); then
      # 1 回で何枚ものファイルを書く道具。1 枚ずつ順に流し、止める答えが出れば残りには流さない
      dotfiles_hook_code=0
      for dotfiles_hook_j; do
        dotfiles_hook_out=$(
          dotfiles_agent_use "${dotfiles_hook_j}"
          set --
          # shellcheck source=/dev/null
          . "${dotfiles_hook_file}"
        ) || dotfiles_hook_code=$?
        [[ -n ${dotfiles_hook_out//[[:space:]]/} ]] || continue
        # 読めない答えは除く (1 枚の壊れた答えで、残りの「止める」まで読めなくしない)
        dotfiles_hook_out=$(jq -c 'objects' <<<"${dotfiles_hook_out}")
        [[ -n ${dotfiles_hook_out} ]] || continue
        printf '%s\n' "${dotfiles_hook_out}"
        [[ ${dotfiles_hook_out} != *'"permissionDecision":"deny"'* ]] || break
      done
      exit "${dotfiles_hook_code}"
    fi
    (($# == 0)) || dotfiles_agent_use "$1"
    set --
    # shellcheck source=/dev/null
    . "${dotfiles_hook_file}"
  )
  dotfiles_hook_fds+=("${dotfiles_hook_fd}")
  dotfiles_hook_pids+=("$!")
done

# 渡した PID を、下のプロセスごと止める
dotfiles_hook_stop() {
  local i all=" $* " grew=1
  local -a table
  # shellcheck disable=SC2207 # 数の並び (PID と親の PID の組)
  table=($(ps -A -o pid= -o ppid= 2>/dev/null))
  while ((grew)); do
    grew=0
    for ((i = 0; i + 1 < ${#table[@]}; i += 2)); do
      [[ ${all} == *" ${table[i + 1]} "* && ${all} != *" ${table[i]} "* ]] || continue
      all+="${table[i]} "
      grew=1
    done
  done
  # shellcheck disable=SC2086 # PID の並び
  kill ${all} 2>/dev/null
}

# 答えを登録の順に集める。出力の終わりには RS (\036) と終了コードが付き、無ければ途中で消えたか時間切れ。時間切れの後も、もう
# 終わっている hook の答えは pipe に残っているので 1 秒だけ待って読む
answers=()
answered=()
failed=()
stop=()
enough=0
for i in "${!dotfiles_hook_fds[@]}"; do
  if ((enough)); then
    stop+=("${dotfiles_hook_pids[i]}")
    continue
  fi
  left=$((dotfiles_hook_limit - SECONDS))
  ((left > 0)) || left=1
  answer=""
  IFS= read -r -d '' -t "${left}" -u "${dotfiles_hook_fds[i]}" answer
  (($? <= 128)) || stop+=("${dotfiles_hook_pids[i]}")
  [[ ${answer} == *$'\036'0 ]] || failed+=("${dotfiles_hook_names[i]}")
  answer=${answer%$'\036'*}
  [[ -n ${answer//[[:space:]]/} ]] || continue
  answers+=("${answer}")
  answered+=("${dotfiles_hook_names[i]}")
  [[ ${dotfiles_hook_agent} == claude ]] || ! dotfiles_agent_enough "${answer}" || enough=1
done
((${#stop[@]} == 0)) || dotfiles_hook_stop "${stop[@]}"

# 答えずに終わった hook を知らせる文 (パスで渡された hook も名前だけにする)
notice=""
if ((${#failed[@]} > 0)); then
  printf -v names '%s・' "${failed[@]##*/}"
  names=${names//.sh・/・}
  notice="⚠ 答えずに終わった hook: ${names%・} (この検査は流れていない。ほかの hook は流れた)"
fi

if [[ ${dotfiles_hook_agent} != claude ]]; then
  dotfiles_agent_answer
  exit 0
fi

[[ -z ${notice} ]] || answers+=("{\"systemMessage\":\"${notice}\"}"$'\n')

case ${#answers[@]} in
  0) exit 0 ;;
  1)
    printf '%s' "${answers[0]}"
    exit 0
    ;;
esac

# 読めない答え (JSON の object でない) は除く
valid=()
for answer in "${answers[@]}"; do
  if one=$(jq -c 'objects' <<<"${answer}" 2>/dev/null) && [[ -n ${one} ]]; then
    valid+=("${one}")
  fi
done
((${#valid[@]} > 0)) || exit 0
printf '%s\n' "${valid[@]}" | jq -sc --arg event "${dotfiles_hook_event}" '
  def texts(f): [.[] | f | strings | select(. != "")];
  def put($key; $values; $sep): if $values == [] then . else .[$key] = ($values | join($sep)) end;
  texts(.hookSpecificOutput.permissionDecision) as $decisions
  | (["deny", "defer", "ask", "allow"] | map(select(IN($decisions[]))) | first) as $decision
  | texts(select(.hookSpecificOutput.permissionDecision == $decision) | .hookSpecificOutput.permissionDecisionReason) as $reasons
  | texts(.hookSpecificOutput.additionalContext) as $contexts
  | texts(.systemMessage) as $messages
  | (map(.hookSpecificOutput | objects) | reduce .[] as $one ({}; $one + .)) as $specific
  | reduce .[] as $one ({}; $one + .)
  | put("systemMessage"; $messages; "\n")
  | if $specific == {} then . else
      .hookSpecificOutput = ($specific | .hookEventName = $event
        | if $decision == null then . else .permissionDecision = $decision | del(.permissionDecisionReason) end
        | put("permissionDecisionReason"; $reasons; "\n\n")
        | put("additionalContext"; $contexts; "\n"))
    end
' || {
  # 合わせられなければ、止める答えを先に、無ければ先頭の答えを返す
  for one in "${valid[@]}"; do
    if [[ ${one} == *'"permissionDecision":"deny"'* ]]; then
      printf '%s\n' "${one}"
      exit 0
    fi
  done
  printf '%s\n' "${valid[0]}"
}
exit 0
