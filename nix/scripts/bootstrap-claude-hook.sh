#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code のフックを ~/.claude/settings.json へ登録する。
# 冪等。`setup.sh --update` でも毎回走る。
#
# tool: claude (dotfiles.claude.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。~/.local/state/dotfiles/group.json の
#   tools でこの道具が off のホスト (グループ minimum でこの道具を足していないホストなど) では、setup はこの手順を飛ばす。
#
# ## なぜ Nix でやらないのか
#
# フックの定義は settings.json にしか書けない (プラグインを除く)。
# そして settings.json は Claude Code 自身が書き換える
# (権限の「常に許可」を選んだときなど) ため、store 上の read-only ファイルに
# できない。スクリプト本体だけを Nix が配置し、登録はここで行う。
#
# ## 何を登録するか
#
#   PreToolUse・PostToolUse・PostToolUseFailure  Bash  bash-hooks.sh <event> (exec form・timeout 600)
#                Bash の hook の入口。入力を 1 回だけ読んで、隣の hook (nix-managed-guard・ssh-agent-notice・xref-guard・op-reason-guard・
#                gist-guard・install-iac-guard・lang-nudge・public-vocab-guard・ntn-auth-nudge) を並べて流し、答えを 1 つに合わせる (dotfiles-private の
#                ADR 174)。どの hook をどの event で流すかは入口が持つ。0 以外で終わった Bash は PostToolUseFailure にだけ来るので、Post は
#                2 つとも登録する。前の版が 1 本ずつ登録した組は、下の drop_single_entries が外す
#   PreToolUse   Edit|Write|NotebookEdit         nix-managed-guard.sh
#                Nix 管理パスを編集しようとしたら止めて、正しい手順を返す
#   PreToolUse   Write|Edit|MultiEdit|NotebookEdit  docs-guard.sh
#                public な dotfiles の docs/ に書こうとしたら止め、設計の文書の置き場 (dotfiles-private の docs/) を返す (ADR 035)
#   PreToolUse   mcp__.*[Gg]ist.*                gist-guard.sh
#                gist を作る・書き換える MCP の tool を、いつも止める (ADR 047)。MCP の tool 名は mcp__<server>__<tool> なので、gist を名前に
#                含む tool だけで走るよう matcher を絞る (大文字の Gist も拾う)
#   PostToolUse  Bash (if "Bash(gh pr create *)")・Write  video-offer-nudge.sh
#                設計の書き出しと PR の作成を Claude に知らせる (解説動画を作るか聞く)
#   PostToolUse  Skill                           run-through-nudge.sh
#                superpowers の 4 つの skill を読んだ直後に、確認を挟まずに PR まで走り切るよう念を押す (ADR 019)
#   PostToolUse・PostToolUseFailure  Bash (if "Bash(gh pr create *)")  pr-assignee-nudge.sh
#                gh pr create が assignee を指定せずに PR を作ったら、gh の認証ユーザーを Assignees に付けて確かめるよう念を押す (ADR 039)。
#                gh pr create の後ろにつないだコマンドが落ちると PostToolUseFailure にだけ来る
#   Stop         (matcher なし・async)             footer-links-archive.sh
#                会話に出たリンク (footer のバッジと同じ規則で拾う PR・チケット・cc-page) を、cc-pages の会話のトップページに全部残す
#                (footer は 5 個まで)。turn の終わりを遅らせないよう async で走らせる (Claude を止める答えは返さない hook)
#   Stop         (matcher なし)                   pjp hub child-watch stop --agent claude (exec form・timeout 10)
#                ~/h ハブで未片付けの live な子がいるときだけハブ端末ごとに 1 本の切り離し裏監視 (pjp hub child-watch watch) を起こし、
#                リモート子からの逆向き hc 送信切断による完了通知取りこぼしを防ぐ (dotfiles-private の ADR 189)。HC_TERMINAL_ID が無い
#                非 herdr 会話ではファイル I/O・サブプロセス起動なしで即 0 終了 (空 stdout) する
#   PreToolUse          Bash                     op-reason --hook claude (exec form・timeout 10)
#                op-reason (0.10.0 から) の SSH の理由の hook。理由の無いコマンドの頭に Bash の説明を理由として付け、ssh が見える
#                コマンドに理由が無ければ止め、hc exec に --env で理由を渡す (~/.config/op-reason/hook.json の forward)。SSH の
#                中継を使うマシン (home-manager が ~/.local/state/dotfiles/op-reason.json の hook に書く) だけ登録し、ほかでは外す
#                (理由は中継の窓にだけ出る)。command は op-reason.json の hook.command (profile の bin の op-reason) で、args は
#                --hook claude。ほかの hook と違い ~/.claude/hooks/ の script ではないので、下の register でなく
#                sync_op_reason_hook が受け持つ (前に登録した op-reason の hook (command の名前が op-reason、args が --hook claude)
#                は、今の形でなければ外す)
#   PreToolUse          Bash                     ask-reason hook claude (exec form・timeout 90・onFailure block)
#   PostToolUse         Bash                     ask-reason hook claude (exec form・timeout 30)
#   PostToolUseFailure  Bash                     ask-reason hook claude (exec form・timeout 30)
#                ask-reason (エージェントが人に何かを求めるコマンドを打つ直前に、理由の窓を出す) の hook。Pre は規則に当たるコマンドの前に
#                窓を出し (待つ規則なら「続ける」を待つ。理由が無ければ断る)、Post は窓を閉じて記録に終わりを書く。0 以外で終わった
#                Bash は PostToolUseFailure にだけ来るので、Post は 2 つとも登録する。timeout を答えを待つ 60 秒より長くし、onFailure
#                block で、hook が落ちる・時間切れのときもコマンドを止める (ask-reason の README の「Hooks」)。そのため起きない
#                command を登録すると全部の Bash が止まる: ask-reason を入れるマシン (home-manager が ~/.local/state/dotfiles/
#                ask-reason.json の hook.enable に書く) だけ登録する。command は ask-reason.json の hook.command (世代に属さない
#                hook の入口。ask-reason が無ければ何も答えずに 0 で終わる) で、実行できなければ登録しない。下の sync_ask_reason_hook
#                が受け持つ: on のマシンでは ask-reason の hook (command の名前が ask-reason、args が hook claude。手で登録した形も)
#                を今の形 1 つに置き直し (入口が無ければ外す)、off のマシンでは command が hook.command のもの (dotfiles が置いた
#                もの) だけを外す
#
# 既存の設定は保持する。同じ event・matcher・if・command の組が既にあれば足さない (matcher の無い組は
# matcher が空と見る)。前の版が 1 本ずつ登録した Bash の hook だけは外す。
#
# Windows の Claude Code には、Windows の runner の claude-hook (win/runner/src/steps/claude_hook.rs) が、Rust に写した hook だけを同じ
# event・matcher・if で登録する (どれを写したかは win/README.md の「Claude Code の設定」)。Windows では PowerShell の tool が主の shell に
# なるので、コマンドを読む hook は PowerShell の tool にも登録する (matcher の Bash は Bash|PowerShell、if で絞る組は PowerShell(…) の組も足す)。
# 写した hook の行か、入口 bash-hooks.sh の並びを変えたら、そちらの REGISTRATIONS も同じに直す (win-runner の CI が突き合わせる)。

set -eu -o pipefail

settings="${HOME}/.claude/settings.json"
hooks_dir="${HOME}/.claude/hooks"
guard="${hooks_dir}/nix-managed-guard.sh"
nudge="${hooks_dir}/video-offer-nudge.sh"
run_through="${hooks_dir}/run-through-nudge.sh"
docs_guard="${hooks_dir}/docs-guard.sh"
assignee_nudge="${hooks_dir}/pr-assignee-nudge.sh"
gist_guard="${hooks_dir}/gist-guard.sh"
links_archive="${hooks_dir}/footer-links-archive.sh"
bash_hooks="${hooks_dir}/bash-hooks.sh"
# 入口が流す hook (前の版は 1 本ずつ登録した)
bash_singles=(nix-managed-guard ssh-agent-notice xref-guard op-reason-guard gist-guard install-iac-guard lang-nudge public-vocab-guard ntn-auth-nudge)
# 入口の timeout (秒)。Claude Code の既定と同じ値を書いておく。入口の中の hook 1 本の時間切れ (dotfiles_hook_limit) より長くする
entry_timeout=600

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

required=("${bash_hooks}" "${guard}" "${nudge}" "${run_through}" "${docs_guard}" "${assignee_nudge}" "${gist_guard}" "${links_archive}")
for name in "${bash_singles[@]}"; do required+=("${hooks_dir}/${name}.sh"); done
for hook in "${required[@]}"; do
  if [[ ! -x ${hook} ]]; then
    echo "フックが配置されていません: ${hook}" >&2
    echo "先に home-manager switch を実行してください。" >&2
    exit 1
  fi
done

mkdir -p "$(dirname "${settings}")"
[[ -f ${settings} ]] || echo '{}' >"${settings}"

if ! jq -e . "${settings}" >/dev/null 2>&1; then
  echo "${settings} が JSON として壊れています。手で直してください。" >&2
  exit 1
fi

changed=0

# register <event> <matcher (空なら付けない)> <if (空なら付けない)> <command> [async]
#   5 つ目に async を渡すと、hook を async: true (裏で走らせ、turn を待たせない) で足す
register() {
  local event=$1 matcher=$2 cond=$3 cmd=$4 async=${5:-} tmp
  if jq -e --arg ev "${event}" --arg m "${matcher}" --arg cond "${cond}" --arg c "${cmd}" '
      [.hooks[$ev] // [] | .[] | select((.matcher // "") == $m) | .hooks // [] | .[]
        | select(.command == $c and ((.["if"] // "") == $cond))]
      | length > 0
    ' "${settings}" >/dev/null; then
    echo "登録済みです: ${event}${matcher:+ ${matcher}}${cond:+ (${cond})} -> ${cmd}"
    return 0
  fi
  tmp=$(mktemp "${settings}.XXXXXX")
  jq --arg ev "${event}" --arg m "${matcher}" --arg cond "${cond}" --arg c "${cmd}" --arg async "${async}" '
    .hooks //= {}
    | .hooks[$ev] //= []
    | .hooks[$ev] += [
        (if $m == "" then {} else {matcher: $m} end)
        + {hooks: [{type: "command", command: $c}
            + (if $cond == "" then {} else {"if": $cond} end)
            + (if $async == "" then {} else {async: true} end)]}
      ]
  ' "${settings}" >"${tmp}"
  mv "${tmp}" "${settings}"
  echo "登録しました: ${event}${matcher:+ ${matcher}}${cond:+ (${cond})}${async:+ [async]} -> ${cmd}"
  changed=1
}

# register_entry <event>: 入口を matcher Bash に exec form (shell を挟まない) で 1 件だけ置く。前に置いた入口 (同じ command と args) が今の形で
# なければ (timeout が違う・if が付いた・別の matcher にある・2 件ある)、1 回の書き換えで置き直す (間に守りの無い settings.json を作らない)
register_entry() {
  local event=$1 tmp
  # shellcheck disable=SC2016 # jq の式の $ は jq の変数
  local filter='
    def entry: {type: "command", command: $c, args: [$ev], timeout: $timeout};
    def is_entry: .command == $c and .args == [$ev];'
  local -a args=(--arg ev "${event}" --arg c "${bash_hooks}" --argjson timeout "${entry_timeout}")
  if jq -e "${args[@]}" "${filter}"'
      [.hooks[$ev] // [] | .[] | .matcher as $m | .hooks // [] | .[] | select(is_entry) | [$m, .]] == [["Bash", entry]]
    ' "${settings}" >/dev/null; then
    echo "登録済みです: ${event} Bash -> ${bash_hooks} ${event}"
    return 0
  fi
  tmp=$(mktemp "${settings}.XXXXXX")
  jq "${args[@]}" "${filter}"'
    .hooks //= {}
    | .hooks[$ev] = [
        .hooks[$ev] // [] | .[]
        | if (.hooks | type) == "array" and any(.hooks[]; is_entry) then
            .hooks |= map(select(is_entry | not)) | select((.hooks | length) > 0)
          else . end
      ] + [{matcher: "Bash", hooks: [entry]}]
  ' "${settings}" >"${tmp}"
  mv "${tmp}" "${settings}"
  echo "登録しました: ${event} Bash -> ${bash_hooks} ${event} (exec form・timeout ${entry_timeout})"
  changed=1
}

# drop_single_entries: 前の版が Bash に 1 本ずつ登録した組 (if なし) を外す (入口と二重に走らせない)。外して空になった組は消し、ほかの hook と、
# 手で足した組 (別の matcher・別のパス) は残す。入口を置いた後に呼ぶ (間に守りの無い settings.json を作らない)
drop_single_entries() {
  local tmp
  tmp=$(mktemp "${settings}.XXXXXX")
  jq --arg dir "${hooks_dir}/" --arg names "${bash_singles[*]}" '
    ($names | split(" ") | map($dir + . + ".sh")) as $singles
    | def ours($m): (.command as $c | $singles | index($c)) != null and has("if") == false
        and ($m == "Bash" or ($m == "Edit|Write|NotebookEdit|Bash" and .command == $dir + "nix-managed-guard.sh"));
    reduce ("PreToolUse", "PostToolUse", "PostToolUseFailure") as $ev (.;
      if (.hooks[$ev] | type) != "array" then . else
        .hooks[$ev] |= [
          .[]
          | (.matcher // "") as $m
          | if (.hooks | type) == "array" and any(.hooks[]; ours($m)) then
              .hooks |= map(select(ours($m) | not)) | select((.hooks | length) > 0)
            else . end
        ]
      end)
  ' "${settings}" >"${tmp}"
  if [[ $(jq -S . "${settings}") == "$(jq -S . "${tmp}")" ]]; then
    rm -f "${tmp}"
    return 0
  fi
  mv "${tmp}" "${settings}"
  echo "外しました: 前の版が Bash に 1 本ずつ登録した hook (入口 ${bash_hooks} がまとめて流す)"
  changed=1
}

register_entry PreToolUse
register_entry PostToolUse
register_entry PostToolUseFailure
register PreToolUse "Edit|Write|NotebookEdit" "" "${guard}"
drop_single_entries
register PreToolUse "Write|Edit|MultiEdit|NotebookEdit" "" "${docs_guard}"
register PreToolUse "mcp__.*[Gg]ist.*" "" "${gist_guard}"
register PostToolUse "Bash" "Bash(gh pr create *)" "${nudge}"
register PostToolUse "Write" "" "${nudge}"
register PostToolUse "Skill" "" "${run_through}"
register PostToolUse "Bash" "Bash(gh pr create *)" "${assignee_nudge}"
register PostToolUseFailure "Bash" "Bash(gh pr create *)" "${assignee_nudge}"
register Stop "" "" "${links_archive}" async

# dotfiles-ref.LINT.IfChange(claude-child-watch)
child_watch_timeout=10
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/claude_hook.rs:claude-child-watch)

# sync_child_watch_hook: ~/h ハブ向けの子完了通知監視の Stop hook を exec form
# ({type: command, command: "pjp", args: ["hub", "child-watch", "stop", "--agent", "claude"], timeout: 10}) で 1 件だけ置く。
# 前に置いた child-watch の登録 (別のパス・別の timeout・引数の形違い) があれば今の形に差し替え、ほかの Stop hook は残す
sync_child_watch_hook() {
  local tmp
  # shellcheck disable=SC2016 # jq の式の $ は jq の変数
  local filter='
    def wanted: {type: "command", command: "pjp", args: ["hub", "child-watch", "stop", "--agent", "claude"], timeout: $timeout};
    def is_cw: ((.command // "") | type) == "string"
      and (
        ((((.command // "") | split("/") | last) == "pjp") and ((.args // [])[0:2] == ["hub", "child-watch"]))
        or ((((.command // "") | split("/") | last) == "pjp-hub") and ((.args // [])[0:1] == ["child-watch"]))
        or ((.command // "") | startswith("pjp hub child-watch stop"))
      );
    def is_wanted($m): $m == "" and . == wanted;
    .hooks //= {}
    | .hooks.Stop //= []
    | .hooks.Stop |= [
        .[]
        | (.matcher // "") as $m
        | if (.hooks | type) == "array" and any(.hooks[]; is_cw and (is_wanted($m) | not)) then
            .hooks |= map(select((is_cw | not) or is_wanted($m)))
            | select((.hooks | length) > 0)
          else
            .
          end
      ]
    | if any(.hooks.Stop[]; (.matcher // "") as $m | (.hooks // []) | any(.[]; is_wanted($m))) then
        .
      else
        .hooks.Stop += [{hooks: [wanted]}]
      end
  '
  tmp=$(mktemp "${settings}.XXXXXX")
  if ! jq --argjson timeout "${child_watch_timeout}" "${filter}" "${settings}" >"${tmp}"; then
    rm -f "${tmp}"
    echo "${settings} の hooks.Stop の形が不正で、child-watch の hook を登録できません。手で直してください。" >&2
    exit 1
  fi
  if [[ $(jq -S . "${settings}") == "$(jq -S . "${tmp}")" ]]; then
    rm -f "${tmp}"
    echo "登録済みです: Stop -> pjp hub child-watch stop --agent claude"
    return 0
  fi
  mv "${tmp}" "${settings}"
  echo "登録しました: Stop -> pjp hub child-watch stop --agent claude (exec form・timeout ${child_watch_timeout})"
  changed=1
}
sync_child_watch_hook

# sync_op_reason_hook <command (空なら外すだけ)>: op-reason の SSH の理由の hook を、PreToolUse の matcher Bash に exec form
# ({type: command, command: <command>, args: ["--hook", "claude"], timeout: 10}) で 1 件だけ置く。前に登録した op-reason の hook
# (command の名前が op-reason で args が --hook claude の組。別のパス・別の timeout のものも) は、今の形でなければ外し、外して空に
# なった組は消す。ほかの hook と組は残す
sync_op_reason_hook() {
  local want=$1 tmp
  # shellcheck disable=SC2016 # jq の式の $ は jq の変数
  local filter='
    def is_op_hook: ((.command // "") | type) == "string"
      and ((.command // "") | split("/") | last) == "op-reason"
      and .args == ["--hook", "claude"];
    def is_wanted($m): $cmd != "" and $m == "Bash" and . == {type: "command", command: $cmd, args: ["--hook", "claude"], timeout: 10};
    .hooks //= {}
    | .hooks.PreToolUse //= []
    | .hooks.PreToolUse |= [
        .[]
        | (.matcher // "") as $m
        | if (.hooks | type) == "array" and any(.hooks[]; is_op_hook and (is_wanted($m) | not)) then
            .hooks |= map(select((is_op_hook | not) or is_wanted($m)))
            | select((.hooks | length) > 0)
          else
            .
          end
      ]
    | if $cmd == "" or any(.hooks.PreToolUse[]; (.matcher // "") as $m | (.hooks // []) | any(.[]; is_wanted($m))) then
        .
      else
        .hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: $cmd, args: ["--hook", "claude"], timeout: 10}]}]
      end
  '
  tmp=$(mktemp "${settings}.XXXXXX")
  if ! jq --arg cmd "${want}" "${filter}" "${settings}" >"${tmp}"; then
    rm -f "${tmp}"
    echo "${settings} の hooks.PreToolUse の形が不正で、op-reason の hook を登録できません。手で直してください。" >&2
    exit 1
  fi
  if [[ $(jq -S . "${settings}") == "$(jq -S . "${tmp}")" ]]; then
    rm -f "${tmp}"
    if [[ -n ${want} ]]; then
      echo "登録済みです: PreToolUse Bash -> ${want} --hook claude"
    fi
    return 0
  fi
  mv "${tmp}" "${settings}"
  if [[ -n ${want} ]]; then
    echo "登録しました: PreToolUse Bash -> ${want} --hook claude (exec form・timeout 10)"
  else
    echo "外しました: op-reason の hook (op-reason --hook claude。SSH の中継を使わないマシン)"
  fi
  changed=1
}

op_reason_state="${HOME}/.local/state/dotfiles/op-reason.json"
op_hook=""
if [[ -f ${op_reason_state} ]]; then
  op_hook=$(jq -r 'if (.hook | type) == "object" and .hook.enable == true then (.hook.command // "") else "" end' "${op_reason_state}" 2>/dev/null) || op_hook=""
fi
if [[ -n ${op_hook} && ! -x ${op_hook} ]]; then
  echo "op-reason の hook を登録しません: ${op_hook} がありません (先に home-manager switch を実行してください)" >&2
  op_hook=""
fi
sync_op_reason_hook "${op_hook}"

# sync_ask_reason_hook <登録する command (空なら登録しない)> <on なら true> <dotfiles が置く command>: ask-reason の hook を、PreToolUse・
# PostToolUse・PostToolUseFailure の matcher Bash に exec form で 1 件ずつ置く (PreToolUse は {type: command, command: <command>,
# args: ["hook", "claude"], timeout: 90, onFailure: "block"}、Post の 2 つは timeout 30 で onFailure を書かない)。揃える相手は、on なら
# ask-reason の hook (command の名前が ask-reason で args が hook claude の組。別のパス・別の timeout・手で登録した形も)、off なら command が
# dotfiles の置くもの (3 つめの引数) の hook だけ。相手のうち今の形でないものは外し、外して空になった組は消す。ほかの hook と組は残す。
# 外すだけのときは、無い event を作らない
sync_ask_reason_hook() {
  local want=$1 own=$2 mine=$3 tmp
  # shellcheck disable=SC2016 # jq の式の $ は jq の変数
  local filter='
    def is_ask_hook: ((.command // "") | type) == "string"
      and ((.command // "") | split("/") | last) == "ask-reason"
      and .args == ["hook", "claude"]
      and ($own or ($mine != "" and .command == $mine));
    def wanted($ev): if $ev == "PreToolUse"
      then {type: "command", command: $cmd, args: ["hook", "claude"], timeout: 90, onFailure: "block"}
      else {type: "command", command: $cmd, args: ["hook", "claude"], timeout: 30}
      end;
    def is_wanted($ev; $m): $cmd != "" and $m == "Bash" and . == wanted($ev);
    def sync($ev):
      if $cmd == "" and (.hooks[$ev] == null) then
        .
      else
        .hooks[$ev] //= []
        | .hooks[$ev] |= [
            .[]
            | (.matcher // "") as $m
            | if (.hooks | type) == "array" and any(.hooks[]; is_ask_hook and (is_wanted($ev; $m) | not)) then
                .hooks |= map(select((is_ask_hook | not) or is_wanted($ev; $m)))
                | select((.hooks | length) > 0)
              else
                .
              end
          ]
        | if $cmd == "" or any(.hooks[$ev][]; (.matcher // "") as $m | (.hooks // []) | any(.[]; is_wanted($ev; $m))) then
            .
          else
            .hooks[$ev] += [{matcher: "Bash", hooks: [wanted($ev)]}]
          end
      end;
    .hooks //= {}
    | sync("PreToolUse")
    | sync("PostToolUse")
    | sync("PostToolUseFailure")
  '
  tmp=$(mktemp "${settings}.XXXXXX")
  if ! jq --arg cmd "${want}" --argjson own "${own}" --arg mine "${mine}" "${filter}" "${settings}" >"${tmp}"; then
    rm -f "${tmp}"
    echo "${settings} の hooks の形が不正で、ask-reason の hook を登録できません。手で直してください。" >&2
    exit 1
  fi
  if [[ $(jq -S . "${settings}") == "$(jq -S . "${tmp}")" ]]; then
    rm -f "${tmp}"
    if [[ -n ${want} ]]; then
      echo "登録済みです: PreToolUse・PostToolUse・PostToolUseFailure Bash -> ${want} hook claude"
    fi
    return 0
  fi
  mv "${tmp}" "${settings}"
  if [[ -n ${want} ]]; then
    echo "登録しました: PreToolUse・PostToolUse・PostToolUseFailure Bash -> ${want} hook claude (exec form。PreToolUse は timeout 90・onFailure block)"
  else
    echo "外しました: ask-reason の hook (ask-reason hook claude。ask-reason を入れないマシンか、hook の入口が無い)"
  fi
  changed=1
}

# ask-reason.json の hook: enable (on か) と command (dotfiles が置く hook の入口。on/off によらない)
ask_reason_state="${HOME}/.local/state/dotfiles/ask-reason.json"
ask_on=false
ask_mine=""
if [[ -f ${ask_reason_state} ]]; then
  ask_on=$(jq -r '(.hook | type) == "object" and .hook.enable == true' "${ask_reason_state}" 2>/dev/null) || ask_on=false
  ask_mine=$(jq -r 'if (.hook | type) == "object" then (.hook.command // "") else "" end' "${ask_reason_state}" 2>/dev/null) || ask_mine=""
fi
[[ ${ask_on} == true ]] || ask_on=false
ask_hook=""
if [[ ${ask_on} == true ]]; then
  if [[ -n ${ask_mine} && -x ${ask_mine} ]]; then
    ask_hook=${ask_mine}
  else
    # onFailure block の hook を、起きない command で残すと全部の Bash が止まるので、前に登録したものも外す
    echo "ask-reason の hook を登録しません (前に登録したものは外します): hook の入口 ${ask_mine:-(ask-reason.json に無い)} がありません (先に home-manager switch を実行してください)" >&2
  fi
fi
sync_ask_reason_hook "${ask_hook}" "${ask_on}" "${ask_mine}"

if [[ ${changed} == 1 ]]; then
  echo
  echo "--- ${settings} の hooks ---"
  jq '.hooks' "${settings}"
  echo
  echo "Claude Code を再起動すると有効になります。"
fi
