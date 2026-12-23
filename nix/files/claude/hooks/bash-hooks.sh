#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の Bash の tool の hook の入口。stdin の入力を 1 回だけ読み、隣の hook を並べて流し、答えを 1 つに合わせて返す。
#
#   bash-hooks.sh PreToolUse | PostToolUse | PostToolUseFailure
#
# hook を 1 本ずつ登録すると、Bash を 1 回打つたびに hook の数だけ bash・cat・jq が起きる (dotfiles-private の ADR 174)。
# 判定は隣の hook (<名前>.sh) が持ち、ここには書かない。hook は 1 本でも動く (Codex と Antigravity のアダプタと試験は 1 本ずつ流す)。
#
# ## hook との約束
#
#   - hook は subshell で source する (引数なし・stdin は空)。1 本が落ちても (構文の誤り・未定義の変数・kill・壊れた出力) ほかは流れる
#   - hook は答えを JSON で stdout に出し、止めるときも permissionDecision で返す。終了コードは見ない (終了コード 2 では止まらない)
#   - 入力は変数 dotfiles_hook_input、欄は関数 field で渡す。hook は、どちらも無ければ自分で stdin と jq で読む
#   - 打つ前は、コマンド・cwd などの欄を jq 1 回で読んで控える。控えていない欄は field がその都度 jq で読む
#   - 早く抜ける条件は、それぞれの hook の頭に置く (ここに写さない)
#   - 0 以外の終了コードで終わった・答えずに消えた・時間切れの hook は、名前を会話の画面に出す (systemMessage)。入口はいつも 0 で終わるので、
#     出さないと、守りが壊れても誰も気づかない。hook は EXIT の trap を持たない (入口が終了コードを知るのに使う)
#
# ## 時間切れ
#
# Claude Code は時間切れになった hook の出力を捨ててコマンドを通す。入口が時間切れになると全部の守りが一緒に外れるので、hook ごとに
# dotfiles_hook_limit 秒で切り、答えの出たものだけを返す。hook は並べて流すので、入口は dotfiles_hook_limit 秒と少しで返る
#
# ## 答えの合わせ方 (Claude Code が別々の hook の答えを合わせるのと同じ。ADR 174)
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
dotfiles_hook_dir=${BASH_SOURCE[0]%/*}
[[ ${dotfiles_hook_dir} != "${BASH_SOURCE[0]}" ]] || dotfiles_hook_dir=.
# hook 1 本の時間切れ (秒)。登録の timeout (600。scripts/bootstrap-claude-hook.sh) より短くする
dotfiles_hook_limit=540

case ${dotfiles_hook_event} in
  PreToolUse)
    dotfiles_hook_names=(nix-managed-guard ssh-agent-notice xref-guard op-reason-guard gist-guard install-iac-guard lang-nudge
      public-vocab-guard ntn-auth-nudge)
    ;;
  PostToolUse | PostToolUseFailure) dotfiles_hook_names=(ssh-agent-notice op-reason-guard ntn-auth-nudge) ;;
  *)
    echo "bash-hooks: event を渡してください (PreToolUse・PostToolUse・PostToolUseFailure)" >&2
    exit 0
    ;;
esac

# 控えた欄。鍵は field に渡す jq の path。event は登録の引数で分かる。tool の名前は、JSON の文字列の中では " が \" になるので、この形は鍵にだけ当たる
declare -A dotfiles_hook_fields=(['.hook_event_name']=${dotfiles_hook_event})
if [[ ${dotfiles_hook_input} =~ \"tool_name\"[[:space:]]*:[[:space:]]*\"Bash\" ]]; then
  dotfiles_hook_fields['.tool_name']=Bash
fi
if [[ ${dotfiles_hook_event} == PreToolUse ]] \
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

dotfiles_hook_fds=()
dotfiles_hook_pids=()
for dotfiles_hook_name in "${dotfiles_hook_names[@]}"; do
  exec {dotfiles_hook_fd}< <(
    trap 'printf "\036%s" "$?"' EXIT
    set --
    # shellcheck source=/dev/null
    . "${dotfiles_hook_dir}/${dotfiles_hook_name}.sh" </dev/null
  )
  dotfiles_hook_fds+=("${dotfiles_hook_fd}")
  dotfiles_hook_pids+=("$!")
done

# 答えを登録の順に集める。出力の終わりには RS (\036) と終了コードが付き、無ければ途中で消えたか時間切れ。時間切れの後も、もう
# 終わっている hook の答えは pipe に残っているので 1 秒だけ待って読む
answers=()
failed=()
for i in "${!dotfiles_hook_fds[@]}"; do
  left=$((dotfiles_hook_limit - SECONDS))
  ((left > 0)) || left=1
  answer=""
  IFS= read -r -d '' -t "${left}" -u "${dotfiles_hook_fds[i]}" answer
  if (($? > 128)); then
    pkill -P "${dotfiles_hook_pids[i]}" 2>/dev/null
    kill "${dotfiles_hook_pids[i]}" 2>/dev/null
  fi
  [[ ${answer} == *$'\036'0 ]] || failed+=("${dotfiles_hook_names[i]}")
  answer=${answer%$'\036'*}
  [[ -z ${answer//[[:space:]]/} ]] || answers+=("${answer}")
done

if ((${#failed[@]} > 0)); then
  printf -v names '%s・' "${failed[@]}"
  answers+=("{\"systemMessage\":\"⚠ 答えずに終わった hook: ${names%・} (この検査は流れていない。ほかの hook は流れた)\"}"$'\n')
fi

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
