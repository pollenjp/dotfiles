#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の PostToolUse・PostToolUseFailure フック。gh pr create が assignee を指定せずに PR を作ったとき、
# 「gh の認証ユーザーを Assignees に付けて確かめよ」と Claude の文脈へ 1 文を差し込む (ADR 039)。
#
# PR を作るたびに gh の認証ユーザー (@me) を Assignees に付ける決まりと、付け方・確かめ方の正本は skill
# (public な agent-skills の pjp-gh-pr-create) の側。ここは skill が読まれずに PR が出来た瞬間を見つけて知らせるだけで、PR はもう
# 出来ているので止めない。
#
# ## 知らせる場面
#
#   指定なし     gh pr create が PR を作った (出力に PR の URL がある) のに、その gh pr create に assignee の指定
#                (--assignee・--assignee=…・-a・-a=…・-a… と、-d・-e・-f・-w と束ねた -da など) が無い
#   @me のみ     ホストの既定 Assignee (PJP_PR_ASSIGNEE → ~/.local/state/dotfiles/pr-assignee.json の .assignee → 既定 @me) が
#                @me 以外のときに、gh pr create が --assignee @me (-a @me 等) だけを指定して作った
#   作ったあとで落ちた
#                出力に gh の「pull request update failed」がある。PR は出来ていて、assignee などを付ける段で
#                落ちた (gh は URL を出してから exit 1)。指定があっても、作り直さずに確かめるよう知らせる
#
# ## 黙る場面
#
#   - 指定して作り、作ったあとの段でも落ちていない
#   - 既存の PR を返しただけ (出力に「a pull request for branch … already exists」)
#   - 出力に PR の URL が無い (作れなかった・--web・--dry-run)
#   - gh pr create を打っていないコマンド (下の runs_create)。git grep 'gh pr create' や、この script を開いただけのコマンドの出力に、PR の URL と
#     gh の文があっても黙る
#   - skill を Claude が呼べないマシン: skill が無い・user の settings.json (${CLAUDE_CONFIG_DIR:-~/.claude}/settings.json)
#     の skillOverrides で pjp-gh-pr-create を off か user-invocable-only にした。付けたくないマシンは skill を止めれば
#     この hook も黙る
#   - 想定外の入力。tool の流れを止めないよう、何があっても exit 0 で終える
#
# subagent の中でも知らせる (subagent も PR を出す。video-offer-nudge.sh と違って、受け取るのは PR を作った本人)。
#
# ## コマンドの読み方
#
# 近似で読む (xref-guard.sh・ssh-agent-notice.sh の lexer ほど細かく読まない)。heredoc の本文を外し、'…'・"…" を
# 中身ごと外し、\ の行の継ぎをつなぎ、; & | 改行で分けて、gh pr create の後ろの語に指定があるかを見る。本文や
# タイトルに --assignee・-a と書いても指定と数えない。引用符の中にだけ gh pr create があるとき (bash -c '…') は、
# 外した引用符の中を読み直す。読み違えたときは知らせる側に倒れることが多い (余分な知らせは gh pr view 1 回で済む)。
#
# ## 登録
#
# scripts/bootstrap-claude-hook.sh が settings.json の hooks の PostToolUse と PostToolUseFailure に 1 件ずつ足す
# (どちらも matcher Bash + if "Bash(gh pr create *)")。0 以外で終わった Bash (gh pr create の後ろにつないだ
# コマンドが落ちた・作ったあとの段で落ちた) には PostToolUse が来ず、PostToolUseFailure が来る (出力は入力の
# error に入る。ssh-agent-notice.sh と同じ)。
#
# Codex CLI と Antigravity でも、入口 bash-hooks.sh (隣の codex-hooks.sh・agy-hooks.sh) が入力の形を直してこの script を流す (CLAUDE_CONFIG_DIR を
# そのエージェントの skill の置き場の親にする)。
#
# Windows の Claude Code では、同じふるまいを Rust に写した win/runner/src/hooks/pr_assignee_nudge.rs が動く (Git Bash に jq が
# 無いため)。ここ (コマンドの読み方の jq の式も) を直したら、そちらも同じに直す (win-runner の CI が、同じ入力でこの script と突き合わせる)。

set -u -o pipefail

# 黙って抜ける場合も、先に stdin を読み切る (書き手の Claude Code を待たせない)。入口 bash-hooks.sh から読まれたときは、入口が読んだ入力を使う
input=${dotfiles_hook_input-$(cat)} || exit 0
# gh pr create の字が無ければ、jq を起こさずに抜ける (Codex CLI と Antigravity では、どのコマンドの後にも流れる)
[[ ${input} == *gh* && ${input} == *pr* ]] || exit 0
command -v jq &>/dev/null || exit 0

config="${CLAUDE_CONFIG_DIR:-${HOME}/.claude}"
[[ -f ${config}/skills/pjp-gh-pr-create/SKILL.md ]] || exit 0
# skill を Claude が呼べない値なら黙る。無い・読めない・壊れている・知らない値なら知らせる
if [[ -f ${config}/settings.json ]]; then
  case $(jq -r '.skillOverrides["pjp-gh-pr-create"] // empty' "${config}/settings.json" 2>/dev/null) in
    off | user-invocable-only) exit 0 ;;
  esac
fi

# 入力の 1 項目を取り出す。無い・壊れている → 空文字
declare -F field >/dev/null || field() {
  jq -r "$1 // empty" <<<"${input}" 2>/dev/null || true
}

event=$(field '.hook_event_name')
case ${event} in
  PostToolUse | PostToolUseFailure) ;;
  *) exit 0 ;;
esac
[[ $(field '.tool_name') == Bash ]] || exit 0
# gh pr create (new) を打ったコマンドか。頭か ; & | ( ` 改行の後ろに、VAR=値・env・bash -lc・pwsh -Command を挟んで gh pr create があるかを見る
# (引用符の中の字に当たることもあるが、余分な知らせが 1 回出るだけ)。登録の if だけに頼らない: if は $VAR や $( ) のあるコマンドでは字が
# 合わなくても hook を起こし、Codex CLI と Antigravity の登録には if が無い。video-offer-nudge.sh も同じ式を持つ
# shellcheck disable=SC2016 # jq に渡す正規表現 (\x27 は ')
runs_create='(^|[;&|(`\n])\s*(env\s+|\w+=("[^"]*"|\x27[^\x27]*\x27|[^\s"\x27])*\s+|\S*(sh|powershell)(\.exe)?(\s+-\w+)+\s+["\x27]?)*gh(\.exe)?\s+pr\s+(create|new)(?![\w-])'
jq -e --arg re "${runs_create}" '.tool_input.command | test($re)' <<<"${input}" &>/dev/null || exit 0

# 出力。PostToolUse は tool_response の stdout・stderr、PostToolUseFailure は error に入る
out=$(jq -r '[(.tool_response | objects | .stdout, .stderr), .error] | map(strings) | join("\n")' <<<"${input}" 2>/dev/null) || exit 0
# 既存の PR を返しただけなら、作ったのではない (gh の文: a pull request for branch "x" into branch "y" already exists:)
[[ ${out} != *"a pull request for branch"*"already exists"* ]] || exit 0
pr_url=$(
  grep -oE 'https://[^[:space:]/]+/[^[:space:]/]+/[^[:space:]/]+/pull/[0-9]+' <<<"${out}" \
    | tail -n 1
)
[[ -n ${pr_url} ]] || exit 0

# 期待する Assignee の解決順: 環境変数 PJP_PR_ASSIGNEE (空でない) → ~/.local/state/dotfiles/pr-assignee.json の .assignee (非空文字列) → 既定 @me
expected=${PJP_PR_ASSIGNEE-}
if [[ -z ${expected} && -n ${HOME-} && -r ${HOME}/.local/state/dotfiles/pr-assignee.json ]]; then
  expected=$(jq -r 'if (type == "object") and (.assignee | type == "string") and (.assignee | length > 0) then .assignee else empty end' "${HOME}/.local/state/dotfiles/pr-assignee.json" 2>/dev/null || true)
fi
[[ -n ${expected} ]] || expected='@me'

# gh pr create の assignee の指定を見る (上の「コマンドの読み方」):
#   no_create  = gh pr create が無い (heredoc の本文にだけ書いたものなど)
#   missing    = assignee の指定が無い gh pr create がある
#   only_at_me = どの gh pr create にも指定があり、@me だけを指定したものがある
#   ok         = どの gh pr create にも @me 以外の指定がある
read -r -d '' parse <<'JQ' || true
# heredoc の本文 (<<EOF・<<'EOF'・<<"EOF"・<<-EOF の次の行から、終わりの印の行まで) を外す。1 行に heredoc が
# 2 つあれば前の 1 つだけ。<<< (here-string) は heredoc と読まない
def strip_heredocs:
  reduce (split("\n")[]) as $line ({out: [], end: null, tabs: false};
    if .end != null then
      if (if .tabs then ($line | sub("^\t+"; "")) else $line end) == .end then .end = null else . end
    else
      .out += [$line]
      | (first($line | match("(?:^|[^<])<<(-?)[ \t]*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\\2")) // null) as $m
      | if $m == null then . else .end = $m.captures[2].string | .tabs = ($m.captures[0].string == "-") end
    end)
  | .out | join("\n");
# '…'・"…" を中身ごと 1 語 (Q) にする。ただし中身がちょうど "@me" の引用符は @me として残す。
# 左から先に始まる方を取るので、"it's" の ' では切れない
def strip_quotes:
  gsub("'(?<s1>[^']*)'|\"(?<s2>(?:[^\"\\\\]|\\\\[\\s\\S])*)\"";
    if (.s1 == "@me" or .s2 == "@me") then "@me" else "Q" end);
# \ の行の継ぎをつなぎ、; & | 改行で単純コマンドの並びに分ける (2>&1 の & でも切れるので、その後ろの語は読まない)
def simple_commands: gsub("\\\\\n"; " ") | [splits("[;&|\n]")];
def create_args: capture("(?:^|[\\s/(`])gh(?:\\.exe)?\\s+pr\\s+(?:create|new)(?<a>(?:\\s.*)?)$").a;
def assignee_values:
  ([splits("\\s+")] | map(select(length > 0))) as $w
  | reduce range(0; $w | length) as $i ({vals: [], skip: false};
      if .skip then .skip = false
      else
        ($w[$i]) as $tok
        | if $tok == "--assignee" then
            .vals += [if ($i + 1) < ($w | length) then $w[$i + 1] else "" end]
            | .skip = true
          elif ($tok | startswith("--assignee=")) then
            .vals += [$tok[11:]]
          elif ($tok | test("^-[defw]*a")) then
            ($tok | sub("^-[defw]*a"; "")) as $rest
            | if $rest == "" then
                .vals += [if ($i + 1) < ($w | length) then $w[$i + 1] else "" end]
                | .skip = true
              elif ($rest | startswith("=")) then
                .vals += [$rest[1:]]
              else
                .vals += [$rest]
              end
          else .
          end
      end)
  | .vals;
def cmd_status:
  assignee_values as $v
  | if ($v | length) == 0 then "missing"
    elif ($v | all(.[]; . == "@me")) then "only_at_me"
    else "other"
    end;
.tool_input.command
| strip_heredocs
| if test("gh(?:\\.exe)?\\s+pr\\s+(?:create|new)") | not then "no_create"
  else
    [strip_quotes | simple_commands[] | create_args | cmd_status] as $found
    | if $found == [] then
        # 引用符の中にだけある (bash -c '…')。最初の gh pr create の後ろを、引用符を外して次の区切りまで読む
        [capture("gh(?:\\.exe)?\\s+pr\\s+(?:create|new)(?<a>[^;&|\n]*)").a | gsub("['\"]"; "") | cmd_status]
      else $found end
    | if any(.[]; . == "missing") then "missing"
      elif any(.[]; . == "only_at_me") then "only_at_me"
      else "ok"
      end
  end
JQ
# コマンドは入力の JSON から読む (--arg で渡すと、128 KB を超える 1 つの引数で exec が落ちる)
state=$(jq -r "${parse}" <<<"${input}" 2>/dev/null) || exit 0

if [[ ${out} == *"pull request update failed"* ]]; then
  msg="[assignee] gh pr create は PR を作ったあとの段で落ちた (pull request update failed) が、PR は出来ている (${pr_url})。作り直さず、pjp-gh-pr-create skill を読み、gh pr view ${pr_url} で Assignees を確かめ、空なら gh pr edit ${pr_url} --add-assignee ${expected} で付けること。"
elif [[ ${state} == missing ]]; then
  if [[ ${expected} == '@me' ]]; then
    msg="[assignee] assignee を指定せずに PR を作った (${pr_url}) ので、Assignees が空かもしれない。pjp-gh-pr-create skill を読み、gh pr edit ${pr_url} --add-assignee @me で gh の認証ユーザーを付け、gh pr view で確かめること。"
  else
    msg="[assignee] assignee を指定せずに PR を作った (${pr_url}) ので、Assignees が空かもしれない。pjp-gh-pr-create skill を読み、gh pr edit ${pr_url} --add-assignee ${expected} でこのホストの既定 Assignee (${expected}) を付け、gh pr view で確かめること。"
  fi
elif [[ ${state} == only_at_me && ${expected} != '@me' ]]; then
  msg="[assignee] --assignee @me で PR を作った (${pr_url}) が、このホストの既定 Assignee は ${expected} です。意図した指定でなければ gh pr edit ${pr_url} --add-assignee ${expected} で追加し gh pr view で確かめること。"
else
  exit 0
fi

jq -cn --arg ev "${event}" --arg msg "${msg}" '{hookSpecificOutput: {hookEventName: $ev, additionalContext: $msg}}' || true
exit 0
