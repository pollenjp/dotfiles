#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/files/claude/hooks/video-offer-nudge.sh の振る舞いを、合成した PostToolUse の入力で確かめる。
#
#   bash nix/tests/video-offer-nudge.test.sh [<video-offer-nudge.sh のパス>]
#
# flake の checks (video-offer-nudge-test) が Nix のサンドボックスで流す。使うのは
# bash・jq・coreutils・grep だけ。skill の有無は CLAUDE_CONFIG_DIR を使い捨ての dir に向けて作り、
# skillOverrides を書いた settings.json も同じ dir に置く。HOME も使い捨ての dir に向け、
# dotfiles が置く claude-video-offer.json (~/.local/state/dotfiles/) をそこに作る。
# 「このセッションでは作らない」の印 (XDG_STATE_HOME の pjp-video-offer/off-<session_id>) も
# 使い捨ての dir に作る。
#
# ## 確かめること
#
#   - gh pr create の成功・タグ「設計」の cc-page・spec / ADR の新規作成で知らせる。知らせる文は、
#     解説動画を作るかを聞くことと、その時機 (PR の URL を返すとき・承認やレビューの前) を言う
#   - claude-video-offer.json の autoStart が真偽値の true のときだけ、聞く代わりに解説動画の短尺を
#     裏で作り始めることを言う。false・ファイルが無い・空・壊れている (後ろのゴミを含む)・文字列の "true" では聞く
#   - それ以外 (失敗した PR・既存の PR を返しただけの gh pr create (already exists)・タグの無いページ・
#     上書き・関係ないファイル・ADR の dir の中の textbook や図・ADR の一覧) では黙る
#   - gh pr create を打っていないコマンド (git grep 'gh pr create'・コメント) では、出力に PR の URL があっても黙る
#   - hc の端末の label pjp.role が child の会話 (指揮役の子) では黙る。hub・label なし・hc が落ちた・hc が無いときは知らせる
#   - subagent の中・skill が無いマシン・壊れた入力・「このセッションでは作らない」の印が
#     あるセッションでも黙り、いつも exit 0
#   - settings.json の skillOverrides で skill を Claude が呼べない値 (off・user-invocable-only。
#     symlink の先の settings.json でも) なら黙る。on・name-only・ほかの skill だけの off・
#     壊れた settings.json・object でない skillOverrides では今どおり知らせる

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../files/claude/hooks/video-offer-nudge.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/video-offer-nudge-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

# 試験を流す会話が hc の端末の中でも、その端末を見に行かせない
unset HC_TERMINAL_ID

pass=0
fail=0
ok() {
  pass=$((pass + 1))
  echo "  ok   $1"
}
ng() {
  fail=$((fail + 1))
  echo "  FAIL $1"
  if [[ -n ${2:-} ]]; then
    echo "       ${2//$'\n'/$'\n'       }"
  fi
}

# skill が入っている設定 dir と、入っていない設定 dir
with_skill="${work}/with-skill"
mkdir -p "${with_skill}/skills/pjp-video-explainer-offer"
echo '---' >"${with_skill}/skills/pjp-video-explainer-offer/SKILL.md"
without_skill="${work}/without-skill"
mkdir -p "${without_skill}"

# 「このセッションでは作らない」の印を置く dir (XDG_STATE_HOME)
state="${work}/state"
mkdir -p "${state}"

# dotfiles が claude-video-offer.json を置く HOME
home="${work}/home"
mkdir -p "${home}/.local/state/dotfiles"
# set_state <claude-video-offer.json の中身 (空なら消す)>
set_state() {
  if [[ -n $1 ]]; then
    printf '%s' "$1" >"${home}/.local/state/dotfiles/claude-video-offer.json"
  else
    rm -f "${home}/.local/state/dotfiles/claude-video-offer.json"
  fi
}

# run <設定 dir> <入力> : stdout を ${work}/out に、exit code を ${work}/rc に残す
run() {
  printf '%s' "$2" | HOME="${home}" CLAUDE_CONFIG_DIR="$1" XDG_STATE_HOME="${state}" bash "${script}" >"${work}/out" 2>"${work}/err"
  echo $? >"${work}/rc"
}
context() {
  jq -r '.hookSpecificOutput.additionalContext // empty' "${work}/out" 2>/dev/null
}
silent() {
  [[ ! -s ${work}/out && $(cat "${work}/rc") == 0 ]]
}

bash_input() {
  jq -cn --arg cmd "$1" --arg out "$2" \
    '{session_id: "s", hook_event_name: "PostToolUse", tool_name: "Bash", tool_input: {command: $cmd}, tool_response: {stdout: $out, stderr: "", interrupted: false, isImage: false}}'
}
write_input() {
  jq -cn --arg path "$1" --arg type "$2" \
    '{session_id: "s", hook_event_name: "PostToolUse", tool_name: "Write", tool_input: {file_path: $path, content: "x"}, tool_response: {filePath: $path, type: $type}}'
}
# new_page <dir 名> <page.json の中身 (空なら作らない)> : cc-pages のページ dir を作り、パスを返す
new_page() {
  local dir="${work}/cc-pages/sessions/20261010-abcdef12/$1"
  mkdir -p "${dir}"
  if [[ -n $2 ]]; then
    printf '%s' "$2" >"${dir}/page.json"
  fi
  printf '%s' "${dir}"
}

echo "== video-offer-nudge.sh"

# 1. gh pr create が成功 → pr の文と URL。既定 (claude-video-offer.json が無い) は作るかを聞く時機を言う
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/pollenjp/claude-skills/pull/71')"
c=$(context)
if [[ ${c} == "[解説動画] PR を作った (https://github.com/pollenjp/claude-skills/pull/71)。"* && ${c} == *"PR の URL を返すときに解説動画を作るかを聞く"* ]]; then
  ok "gh pr create の成功で知らせる"
else
  ng "gh pr create の成功で知らせる" "out=$(cat "${work}/out")"
fi

# 2. cd x && gh pr create → pr の文
run "${with_skill}" "$(bash_input 'cd /r && gh pr create --draft --title t --body b' 'https://github.com/o/r/pull/3')"
if [[ $(context) == "[解説動画] PR を作った (https://github.com/o/r/pull/3)。"* ]]; then
  ok "つないだコマンドの gh pr create でも知らせる"
else
  ng "つないだコマンドの gh pr create でも知らせる" "out=$(cat "${work}/out")"
fi

# 3. URL の前後に案内の行がある stdout → URL を拾う
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' $'Creating pull request for feat/x into main in o/r\n\nhttps://github.com/o/r/pull/9\nWarning: 1 uncommitted change')"
if [[ $(context) == "[解説動画] PR を作った (https://github.com/o/r/pull/9)。"* ]]; then
  ok "案内の行に挟まれた URL を拾う"
else
  ng "案内の行に挟まれた URL を拾う" "out=$(cat "${work}/out")"
fi

# 4. GitHub Enterprise のホスト
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://ghe.example.co.jp/org/repo/pull/7')"
if [[ $(context) == "[解説動画] PR を作った (https://ghe.example.co.jp/org/repo/pull/7)。"* ]]; then
  ok "GitHub Enterprise のホストの URL も拾う"
else
  ng "GitHub Enterprise のホストの URL も拾う" "out=$(cat "${work}/out")"
fi

# 5. gh pr create が失敗 (URL が無い) → 黙る。already exists の文は 22 で見るので、ここでは使わない
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b 2>&1 | tail -2' 'pull request create failed: GraphQL: No commits between main and feat/x (createPullRequest)')"
if silent; then ok "URL の無い gh pr create では黙る"; else ng "URL の無い gh pr create では黙る" "out=$(cat "${work}/out")"; fi

# 6. タグ「設計」の cc-page を新規作成 (dir に日本語と空白) → design-page の文と dir
page=$(new_page '0002-通知の流し方 案-b-の設計' '{"title":"通知の流し方 (案 B) の設計","tags":["設計","TKT-1"]}')
run "${with_skill}" "$(write_input "${page}/index.html" create)"
if [[ $(context) == "[解説動画] タグ「設計」の cc-page を作った (${page})。"* && $(context) == *"承認を聞く前に解説動画を作るかを聞く"* ]]; then
  ok "タグ「設計」の cc-page の新規作成で知らせる (日本語と空白の dir)"
else
  ng "タグ「設計」の cc-page の新規作成で知らせる" "out=$(cat "${work}/out")"
fi

# 7. タグに「設計」を含むもの (「設計案」) も当てる。「設計」の無いページでは黙る
page=$(new_page '0003-x' '{"tags":["設計案"]}')
run "${with_skill}" "$(write_input "${page}/index.html" create)"
r1=$(context)
page=$(new_page '0004-y' '{"tags":["調査"]}')
run "${with_skill}" "$(write_input "${page}/index.html" create)"
if [[ ${r1} == "[解説動画] タグ「設計」の cc-page を作った"* ]] && silent; then
  ok "「設計」を含むタグで知らせ、含まないタグでは黙る"
else
  ng "「設計」を含むタグで知らせ、含まないタグでは黙る" "r1=${r1} out=$(cat "${work}/out")"
fi

# 8. page.json が無い → 黙る
page=$(new_page '0005-z' '')
run "${with_skill}" "$(write_input "${page}/index.html" create)"
if silent; then ok "page.json が無いページでは黙る"; else ng "page.json が無いページでは黙る" "out=$(cat "${work}/out")"; fi

# 9. page.json が壊れている・tags が配列でない → 黙る
page=$(new_page '0006-w' '{"tags": ')
run "${with_skill}" "$(write_input "${page}/index.html" create)"
s1=$(silent && echo yes)
page=$(new_page '0007-v' '{"tags":"設計"}')
run "${with_skill}" "$(write_input "${page}/index.html" create)"
if [[ ${s1} == yes ]] && silent; then ok "壊れた page.json・配列でない tags では黙る"; else ng "壊れた page.json・配列でない tags では黙る" "out=$(cat "${work}/out")"; fi

# 10. 同じ index.html の上書き (type: update) → 黙る
page=$(new_page '0008-u' '{"tags":["設計"]}')
run "${with_skill}" "$(write_input "${page}/index.html" update)"
if silent; then ok "上書きでは黙る"; else ng "上書きでは黙る" "out=$(cat "${work}/out")"; fi

# 11. tool_response に type が無い → 黙る
run "${with_skill}" "$(jq -cn --arg p "${page}/index.html" '{tool_name: "Write", tool_input: {file_path: $p}, tool_response: {filePath: $p}}')"
if silent; then ok "type の無い Write では黙る"; else ng "type の無い Write では黙る" "out=$(cat "${work}/out")"; fi

# 12. spec と ADR の新規作成 → design-doc の文
run "${with_skill}" "$(write_input /r/docs/superpowers/specs/2026-10-10-x-design.md create)"
r1=$(context)
run "${with_skill}" "$(write_input /r/docs/adr/010_x/README.md create)"
r2=$(context)
if [[ ${r1} == "[解説動画] 設計の文書を作った (/r/docs/superpowers/specs/2026-10-10-x-design.md)。"* && ${r1} == *"レビューや承認を頼む前に解説動画を作るかを聞く"* && ${r2} == "[解説動画] 設計の文書を作った (/r/docs/adr/010_x/README.md)。"* ]]; then
  ok "spec と ADR の新規作成で知らせる"
else
  ng "spec と ADR の新規作成で知らせる" "r1=${r1} r2=${r2}"
fi

# 13. 関係ないファイルの新規作成 → 黙る
run "${with_skill}" "$(write_input /r/src/main.py create)"
if silent; then ok "関係ないファイルでは黙る"; else ng "関係ないファイルでは黙る" "out=$(cat "${work}/out")"; fi

# 14. subagent の中 (agent_id がある) → 黙る
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/5' | jq -c '. + {agent_id: "agent-1", agent_type: "general-purpose"}')"
if silent; then ok "subagent の中では黙る"; else ng "subagent の中では黙る" "out=$(cat "${work}/out")"; fi

# 15. skill が無いマシン → 黙る
run "${without_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/5')"
if silent; then ok "skill が無いマシンでは黙る"; else ng "skill が無いマシンでは黙る" "out=$(cat "${work}/out")"; fi

# 16. 壊れた入力 → 黙って exit 0
run "${with_skill}" '{"tool_name": "Bash", '
if silent; then ok "壊れた入力でも黙って exit 0"; else ng "壊れた入力でも黙って exit 0" "rc=$(cat "${work}/rc") out=$(cat "${work}/out")"; fi

# 17. 1 ファイルの ADR (docs/adr/<名前>.md) の新規作成 → design-doc の文
run "${with_skill}" "$(write_input /r/docs/adr/0011-use-x.md create)"
if [[ $(context) == "[解説動画] 設計の文書を作った (/r/docs/adr/0011-use-x.md)。"* ]]; then
  ok "1 ファイルの ADR の新規作成で知らせる"
else
  ng "1 ファイルの ADR の新規作成で知らせる" "out=$(cat "${work}/out")"
fi

# 18. ADR の一覧 (docs/adr/README.md) の新規作成 → 黙る
run "${with_skill}" "$(write_input /r/docs/adr/README.md create)"
if silent; then ok "ADR の一覧の新規作成では黙る"; else ng "ADR の一覧の新規作成では黙る" "out=$(cat "${work}/out")"; fi

# 19. ADR の dir の中の textbook の章 → 黙る
run "${with_skill}" "$(write_input /r/docs/adr/010_x/textbook/01-intro.md create)"
if silent; then ok "ADR の dir の中の textbook では黙る"; else ng "ADR の dir の中の textbook では黙る" "out=$(cat "${work}/out")"; fi

# 20. ADR の dir の中の図 → 黙る
run "${with_skill}" "$(write_input /r/docs/adr/010_x/plantuml/flow.puml create)"
if silent; then ok "ADR の dir の中の図では黙る"; else ng "ADR の dir の中の図では黙る" "out=$(cat "${work}/out")"; fi

# 21. このセッションに「作らない」の印がある → 黙る。別のセッションの印では黙らない
mkdir -p "${state}/pjp-video-offer"
touch "${state}/pjp-video-offer/off-s"
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/8')"
s1=$(silent && echo yes)
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/8' | jq -c '.session_id = "other"')"
if [[ ${s1} == yes && $(context) == "[解説動画] PR を作った (https://github.com/o/r/pull/8)。"* ]]; then
  ok "「作らない」の印があるセッションでは黙り、別のセッションでは知らせる"
else
  ng "「作らない」の印があるセッションでは黙り、別のセッションでは知らせる" "s1=${s1} out=$(cat "${work}/out")"
fi
rm -f "${state}/pjp-video-offer/off-s"

# 22. 既存の PR を返しただけの gh pr create → 黙る。gh は "already exists" と既存の PR の URL を出して
#     exit 1 になるが、2>&1 | tail でつなぐと exit code が tail の 0 になり、成功として hook に届く。
#     gh のその文でない "already exists" (ほかの警告) だけなら、作った PR として知らせる
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b 2>&1 | tail -2' $'a pull request for branch "feat/x" into branch "main" already exists:\nhttps://github.com/o/r/pull/12')"
s1=$(silent && echo yes)
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b 2>&1 | tail -2' $'warning: tag v1 already exists\nhttps://github.com/o/r/pull/13')"
if [[ ${s1} == yes && $(context) == "[解説動画] PR を作った (https://github.com/o/r/pull/13)。"* ]]; then
  ok "既存の PR (already exists) を返しただけの gh pr create では黙り、ほかの文の already exists では知らせる"
else
  ng "既存の PR (already exists) を返しただけの gh pr create では黙り、ほかの文の already exists では知らせる" "s1=${s1} out=$(cat "${work}/out")"
fi

# config_with_settings <dir 名> <settings.json の中身 (空なら作らない)> : skill を入れた設定 dir を作り、パスを返す
config_with_settings() {
  local dir="${work}/$1"
  mkdir -p "${dir}/skills/pjp-video-explainer-offer"
  echo '---' >"${dir}/skills/pjp-video-explainer-offer/SKILL.md"
  if [[ -n $2 ]]; then
    printf '%s' "$2" >"${dir}/settings.json"
  fi
  printf '%s' "${dir}"
}

# 23. settings.json の skillOverrides で off → PR の作成でも設計の文書でも黙る
#     (聞くことも止めたいマシンが手で書く値)
cfg=$(config_with_settings off '{"skillOverrides":{"pjp-dev-tracker":"on","pjp-video-explainer-offer":"off"}}')
run "${cfg}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/20')"
s1=$(silent && echo yes)
run "${cfg}" "$(write_input /r/docs/adr/012_y/README.md create)"
if [[ ${s1} == yes ]] && silent; then
  ok "skillOverrides で off なら、PR の作成でも設計の文書でも黙る"
else
  ng "skillOverrides で off なら、PR の作成でも設計の文書でも黙る" "s1=${s1} out=$(cat "${work}/out")"
fi

# 24. user-invocable-only (Claude の一覧に出ず、ユーザーの / からだけ呼べる) → 黙る
cfg=$(config_with_settings user-only '{"skillOverrides":{"pjp-video-explainer-offer":"user-invocable-only"}}')
run "${cfg}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/21')"
if silent; then ok "skillOverrides で user-invocable-only なら黙る"; else ng "skillOverrides で user-invocable-only なら黙る" "out=$(cat "${work}/out")"; fi

# 25. on と name-only (Claude が自分で呼べる) → 知らせる
cfg=$(config_with_settings on '{"skillOverrides":{"pjp-video-explainer-offer":"on"}}')
run "${cfg}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/22')"
r1=$(context)
cfg=$(config_with_settings name-only '{"skillOverrides":{"pjp-video-explainer-offer":"name-only"}}')
run "${cfg}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/23')"
if [[ ${r1} == "[解説動画] PR を作った (https://github.com/o/r/pull/22)。"* && $(context) == "[解説動画] PR を作った (https://github.com/o/r/pull/23)。"* ]]; then
  ok "skillOverrides で on・name-only なら知らせる"
else
  ng "skillOverrides で on・name-only なら知らせる" "r1=${r1} out=$(cat "${work}/out")"
fi

# 26. ほかの skill だけ off → 知らせる
cfg=$(config_with_settings other-off '{"skillOverrides":{"pjp-dev-tracker":"off"}}')
run "${cfg}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/24')"
if [[ $(context) == "[解説動画] PR を作った (https://github.com/o/r/pull/24)。"* ]]; then
  ok "ほかの skill だけ off なら知らせる"
else
  ng "ほかの skill だけ off なら知らせる" "out=$(cat "${work}/out")"
fi

# 27. 壊れた settings.json・object でない skillOverrides → 今どおり知らせ、exit 0
cfg=$(config_with_settings broken '{"skillOverrides": ')
run "${cfg}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/25')"
r1=$(context)
rc1=$(cat "${work}/rc")
cfg=$(config_with_settings not-object '{"skillOverrides":"off"}')
run "${cfg}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/26')"
if [[ ${r1} == "[解説動画] PR を作った (https://github.com/o/r/pull/25)。"* && ${rc1} == 0 && $(context) == "[解説動画] PR を作った (https://github.com/o/r/pull/26)。"* && $(cat "${work}/rc") == 0 ]]; then
  ok "壊れた settings.json・object でない skillOverrides では知らせ、exit 0"
else
  ng "壊れた settings.json・object でない skillOverrides では知らせ、exit 0" "r1=${r1} rc1=${rc1} out=$(cat "${work}/out")"
fi

# 28. settings.json が symlink (claude-<名前> の dir は ~/.claude/settings.json を指す) → 先の off を読んで黙る
cfg=$(config_with_settings linked '')
ln -s "${work}/off/settings.json" "${cfg}/settings.json"
run "${cfg}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/27')"
if silent; then ok "symlink の先の settings.json で off なら黙る"; else ng "symlink の先の settings.json で off なら黙る" "out=$(cat "${work}/out")"; fi

# 29. autoStart が true → 3 つの場面とも、聞く代わりに短尺を裏で作り始めることを言う
set_state '{"autoStart":true}'
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/30')"
r1=$(context)
page=$(new_page '0009-t' '{"tags":["設計"]}')
run "${with_skill}" "$(write_input "${page}/index.html" create)"
r2=$(context)
run "${with_skill}" "$(write_input /r/docs/superpowers/specs/2026-10-18-t-design.md create)"
r3=$(context)
set_state ''
if [[ ${r1} == "[解説動画] PR を作った (https://github.com/o/r/pull/30)。"*"PR の URL を返すときに解説動画の短尺を裏で作り始めること。"*
  && ${r2} == *"承認を聞く前に解説動画の短尺を裏で作り始めること。"*
  && ${r3} == *"レビューや承認を頼む前に解説動画の短尺を裏で作り始めること。"*
  && ${r1}${r2}${r3} != *"作るかを聞く"* ]]; then
  ok "autoStart が true なら、3 つの場面とも短尺を作り始めることを言う"
else
  ng "autoStart が true なら、3 つの場面とも短尺を作り始めることを言う" "r1=${r1} r2=${r2} r3=${r3}"
fi

# 30. autoStart が false → 聞く
set_state '{"autoStart":false}'
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/31')"
set_state ''
if [[ $(context) == *"PR の URL を返すときに解説動画を作るかを聞くこと。"* ]]; then
  ok "autoStart が false なら作るかを聞く"
else
  ng "autoStart が false なら作るかを聞く" "out=$(cat "${work}/out")"
fi

# 31. 壊れた claude-video-offer.json・文字列の "true" → 作り始めず、聞く
set_state '{"autoStart": '
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/32')"
r1=$(context)
set_state '{"autoStart":"true"}'
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/33')"
set_state ''
if [[ ${r1} == *"PR の URL を返すときに解説動画を作るかを聞くこと。"* && $(context) == *"PR の URL を返すときに解説動画を作るかを聞くこと。"* ]]; then
  ok "壊れた claude-video-offer.json・文字列の true では作るかを聞く"
else
  ng "壊れた claude-video-offer.json・文字列の true では作るかを聞く" "r1=${r1} out=$(cat "${work}/out")"
fi

# 32. 空の claude-video-offer.json・true の後ろにゴミがあるもの → 作り始めず、聞く
set_state ''
: >"${home}/.local/state/dotfiles/claude-video-offer.json"
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/34')"
r1=$(context)
set_state '{"autoStart":true} x'
run "${with_skill}" "$(bash_input 'gh pr create --title t --body b' 'https://github.com/o/r/pull/35')"
set_state ''
if [[ ${r1} == *"PR の URL を返すときに解説動画を作るかを聞くこと。"* && $(context) == *"PR の URL を返すときに解説動画を作るかを聞くこと。"* ]]; then
  ok "空の claude-video-offer.json・true の後ろにゴミがあるものでは作るかを聞く"
else
  ng "空の claude-video-offer.json・true の後ろにゴミがあるものでは作るかを聞く" "r1=${r1} out=$(cat "${work}/out")"
fi

# 33. gh pr create を打っていないコマンド (出力に前の PR の URL がある) → 黙る。"$( )" の中や、その後ろで作る形 → 知らせる
s=""
for c in "git grep -n 'gh pr create' -- nix" 'gh pr view 3 # gh pr create の前' "bash -c \"rg 'gh pr create'\""; do
  run "${with_skill}" "$(bash_input "${c}" 'https://github.com/o/r/pull/3')"
  silent || s+="[${c}] $(cat "${work}/out") "
done
# shellcheck disable=SC2016 # hook に渡すコマンドの $( ) を文字のまま書く
for c in "bash -lc 'cd r && gh pr create --fill'" 'url="$( (gh pr create --fill) )"' 'msg="$(echo x)"; gh pr create -t "my title"'; do
  run "${with_skill}" "$(bash_input "${c}" 'https://github.com/o/r/pull/36')"
  [[ $(context) == *"(https://github.com/o/r/pull/36)"* ]] || s+="[${c}] $(cat "${work}/out") "
done
if [[ -z ${s} ]]; then
  ok "gh pr create を打っていないコマンドでは黙り、\"\$( )\" や bash -c の中で打てば知らせる"
else
  ng "gh pr create を打っていないコマンドでは黙り、\"\$( )\" や bash -c の中で打てば知らせる" "${s}"
fi

# 34. 指揮役の子の会話 (hc の端末の label pjp.role が child) → 黙る。子と分からないとき → 知らせる
mkdir -p "${work}/bin"
printf '#!%s\n[[ $* == "get t9 --json" ]] || exit 9\ncat "%s"\n' "${BASH}" "${work}/hc.json" >"${work}/bin/hc"
chmod +x "${work}/bin/hc"
as_terminal() { # <hc get の答え (空なら hc が落ちる)>: 端末 t9 の会話として gh pr create を流したあとの hook を流す
  rm -f "${work}/hc.json"
  [[ -z $1 ]] || printf '%s' "$1" >"${work}/hc.json"
  HC_TERMINAL_ID=t9 PATH="${work}/bin:${PATH}" run "${with_skill}" "$(bash_input 'gh pr create --fill' 'https://github.com/o/r/pull/37')"
}
as_terminal '{"parent":"t1","labels":{"pjp.role":"child"}}'
s=""
silent || s+="[child] $(cat "${work}/out") "
for a in '{"labels":{"pjp.role":"hub"}}' '{"parent":"t1","labels":{}}' '{broken' ''; do
  as_terminal "${a}"
  [[ $(context) == *"(https://github.com/o/r/pull/37)"* ]] || s+="[${a}] $(cat "${work}/out") "
done
if [[ -z ${s} ]]; then
  ok "指揮役の子の会話では黙り、子と分からなければ知らせる"
else
  ng "指揮役の子の会話では黙り、子と分からなければ知らせる" "${s}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
