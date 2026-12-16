#!/usr/bin/env bash
# shellcheck shell=bash
# shellcheck disable=SC2016 # 文の中の inline code (`pjp-notion-profile` など) を、引用符の中で文字のまま探す
#
# nix/files/claude/hooks/ntn-auth-nudge.sh の振る舞いを、合成した PreToolUse・PostToolUse・PostToolUseFailure の入力で確かめる。
#
#   bash nix/tests/ntn-auth-nudge.test.sh [<ntn-auth-nudge.sh のパス>]
#
# flake の checks (ntn-auth-nudge-test) が Nix のサンドボックスで流す。使うのは bash・jq・coreutils・findutils だけ。skill の有無は
# CLAUDE_CONFIG_DIR を使い捨ての dir に向けて作り、skillOverrides を書いた settings.json も同じ dir に置く。出し済みの印は
# XDG_STATE_HOME を使い捨ての dir に向けて見る。
#
# ## 確かめること
#
#   - 打つ前 (PreToolUse): 素の ntn (ntn api・pages・パスの付いた …/ntn・ntn login も) で、skill pjp-notion-profile の
#     節「ntn login を頼む前に」を読み、pjp notion-profile ntn・exec で打つよう知らせる。cd・&& でつないだもの・頭の代入・env・
#     timeout・nix develop -c・mise exec -- の後ろも読む。hookEventName は PreToolUse
#   - 打つ前に黙る: 包んだ ntn (pjp notion-profile ntn …・pjp notion-profile exec -- ntn …)・ntn whoami・版と help・引数なしの ntn・
#     command -v ntn・commit の message・heredoc の本文・echo の引数・コメントに書いただけのもの・ntn で始まる別のコマンド (ntnx)
#   - 打った後 (PostToolUse の tool_response の stdout・stderr、PostToolUseFailure の error): ntn の認証の失敗 (Failed to create
#     keychain entry・No auth token (found) for the current workspace) で、ntn login を頼む前に同じ節を読むよう知らせる。
#     コマンドは問わない (中で ntn を呼ぶ道具も)。hookEventName は入力の event。失敗の文の無い出力では黙る
#   - 同じ会話では、打つ前と打った後の文をそれぞれ 1 回だけ出す (session_id ごとの印)。別の session_id では出す。session_id が
#     無い・パスに使えない形なら毎回出す。7 日より古い印は、印を置くときに消す
#   - skill pjp-notion-profile が無い・settings.json の skillOverrides で off・user-invocable-only なら黙る。name-only と
#     壊れた settings.json では知らせる
#   - Bash でない tool・知らせる event でない・壊れた入力・32 KB を超える入力では黙って exit 0

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../files/claude/hooks/ntn-auth-nudge.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/ntn-auth-nudge-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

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

# config_dir <dir 名> <settings.json の中身 (空なら作らない)> <skill を置くか (yes・no)>: 設定 dir を作り、パスを返す
config_dir() {
  local dir="${work}/$1"
  mkdir -p "${dir}/skills"
  if [[ $3 == yes ]]; then
    mkdir -p "${dir}/skills/pjp-notion-profile"
    printf -- '---\nname: pjp-notion-profile\ndescription: x\n---\n' >"${dir}/skills/pjp-notion-profile/SKILL.md"
  fi
  if [[ -n $2 ]]; then
    printf '%s' "$2" >"${dir}/settings.json"
  fi
  printf '%s' "${dir}"
}
cfg=$(config_dir all '' yes)
state="${work}/state"

# run <設定 dir> <入力>: stdout を ${work}/out に、exit code を ${work}/rc に残す
run() {
  printf '%s' "$2" | HOME="${work}/home" CLAUDE_CONFIG_DIR="$1" XDG_STATE_HOME="${state}" bash "${script}" >"${work}/out" 2>"${work}/err"
  echo $? >"${work}/rc"
}
# 入力の session_id は、印に当たらないよう 1 回ごとに替える (印を見る試験は sid を決めて渡す)。pre などは $(…) の中で呼ぶので、
# 数はファイルに持つ
next_sid() {
  local n
  n=$(($(cat "${work}/sid" 2>/dev/null || echo 0) + 1))
  echo "${n}" >"${work}/sid"
  sid="s${n}"
}
# pre <コマンド> [<event>] [<tool>]: PreToolUse の入力
pre() {
  next_sid
  jq -cn --arg c "$1" --arg ev "${2:-PreToolUse}" --arg t "${3:-Bash}" --arg sid "${sid}" \
    '{session_id: $sid, hook_event_name: $ev, tool_name: $t, tool_input: {command: $c, description: "d"}, cwd: "/tmp"}'
}
# post <stdout> [<stderr>]: PostToolUse の入力 (コマンドは中で ntn を呼ぶ別の道具)
post() {
  next_sid
  jq -cn --arg o "$1" --arg e "${2:-}" --arg sid "${sid}" \
    '{session_id: $sid, hook_event_name: "PostToolUse", tool_name: "Bash", tool_input: {command: "./tools/check.sh"},
      tool_response: {stdout: $o, stderr: $e, interrupted: false}, cwd: "/tmp"}'
}
# failure <error>: PostToolUseFailure の入力
failure() {
  next_sid
  jq -cn --arg e "$1" --arg sid "${sid}" \
    '{session_id: $sid, hook_event_name: "PostToolUseFailure", tool_name: "Bash", tool_input: {command: "./tools/check.sh"},
      error: $e, cwd: "/tmp"}'
}
context() {
  jq -r '.hookSpecificOutput.additionalContext // empty' "${work}/out" 2>/dev/null
}
event_of() {
  jq -r '.hookSpecificOutput.hookEventName // empty' "${work}/out" 2>/dev/null
}
silent() {
  [[ ! -s ${work}/out && $(cat "${work}/rc") == 0 ]]
}
detail() {
  echo "rc=$(cat "${work}/rc") out=$(cat "${work}/out") err=$(cat "${work}/err")"
}
show() {
  local s=${1//$'\n'/⏎}
  printf '%s' "${s:0:80}"
}
said_pre() {
  local c
  c=$(context)
  [[ $(cat "${work}/rc") == 0 && $(event_of) == PreToolUse ]] || return 1
  [[ ${c} == *'素の `ntn`'* && ${c} == *'`pjp-notion-profile`'* && ${c} == *'「ntn login を頼む前に」'* ]] || return 1
  [[ ${c} == *'`pjp notion-profile ntn …`'* && ${c} == *'`pjp notion-profile exec -- …`'* ]]
}
said_post() {
  local c
  c=$(context)
  [[ $(cat "${work}/rc") == 0 && $(event_of) == "$1" ]] || return 1
  [[ ${c} == *'ntn の認証の失敗'* && ${c} == *'`pjp-notion-profile`'* && ${c} == *'「ntn login を頼む前に」'* ]] || return 1
  [[ ${c} == *'ユーザーに ntn login を頼む前に'* ]]
}
# expect_pre <コマンド>: 素の ntn を知らせる
expect_pre() {
  run "${cfg}" "$(pre "$1")"
  if said_pre; then
    ok "知らせる (打つ前): $(show "$1")"
  else
    ng "知らせる (打つ前): $(show "$1")" "$(detail)"
  fi
}
# expect_silent <コマンド>: 打つ前に黙る
expect_silent() {
  run "${cfg}" "$(pre "$1")"
  if silent; then
    ok "黙る: $(show "$1")"
  else
    ng "黙る: $(show "$1")" "$(detail)"
  fi
}

echo "== ntn-auth-nudge.sh"

echo "-- 打つ前: 素の ntn"
expect_pre 'ntn api v1/users/me'
expect_pre 'ntn pages get 0123abcd'
expect_pre 'ntn login'
expect_pre '/usr/local/bin/ntn datasources resolve 0123'
expect_pre 'cd ~/src/app && ntn api v1/search -d @q.json </dev/null'
expect_pre 'NOTION_WORKSPACE_ID=w1 ntn api v1/users/me'
expect_pre 'env NOTION_DEBUG=1 ntn api v1/users/me'
expect_pre 'timeout 30 ntn api v1/users/me'
expect_pre 'nix develop .#notion --command ntn api v1/users/me'
expect_pre 'mise exec -- ntn api v1/users/me'
expect_pre 'jq -n "{}" | ntn api v1/pages -d @-'
expect_pre "ntn api v1/pages -d @- <<'EOF'
{\"parent\": {}}
EOF"
expect_pre 'ntn --workspace w1 api v1/users/me'

echo "-- 打つ前: 黙る"
expect_silent 'pjp notion-profile ntn api v1/users/me'
expect_silent 'pjp notion-profile ntn --cwd ~/src/app pages get 0123'
expect_silent 'pjp notion-profile exec -- ntn api v1/users/me'
expect_silent 'pjp notion-profile exec -- ./tools/sync.sh'
expect_silent 'ntn whoami'
expect_silent 'ntn --version'
expect_silent 'ntn -V'
expect_silent 'ntn --help'
expect_silent 'ntn help'
expect_silent 'ntn'
expect_silent 'command -v ntn'
expect_silent 'command -V ntn && echo ok'
expect_silent 'which ntn'
expect_silent 'git commit -m "ntn api を pjp notion-profile ntn で包む"'
expect_silent "echo 'ntn api v1/users/me'"
expect_silent 'echo ntn api'
expect_silent "cat <<'EOF' >notes.md
ntn api v1/users/me
EOF"
expect_silent '# ntn api v1/users/me'
expect_silent 'ntnx api v1/users/me'
expect_silent 'rg -n ntn README.md'
expect_silent 'ls -la'

# 32 KB を超える入力は読まない
big=$(printf '%040000d' 0)
run "${cfg}" "$(pre "cat <<'EOF' >big.txt
${big}
EOF
ntn api v1/users/me")"
if silent; then ok "32 KB を超える入力は読まずに黙る"; else ng "32 KB を超える入力は読まずに黙る" "$(detail)"; fi

echo "-- 打った後: ntn の認証の失敗"
run "${cfg}" "$(post '' 'Error: Failed to create keychain entry: Platform secure storage failure')"
if said_post PostToolUse; then ok "PostToolUse の stderr の Failed to create keychain entry で知らせる"; else ng "PostToolUse の stderr" "$(detail)"; fi
run "${cfg}" "$(post 'error: No auth token found for the current workspace. Run ntn login.' '')"
if said_post PostToolUse; then ok "PostToolUse の stdout の No auth token found for the current workspace で知らせる"; else ng "PostToolUse の stdout" "$(detail)"; fi
run "${cfg}" "$(failure 'Exit code 1
check: ntn failed: No auth token for the current workspace')"
if said_post PostToolUseFailure; then ok "PostToolUseFailure の error の No auth token for the current workspace で知らせる"; else ng "PostToolUseFailure の error" "$(detail)"; fi
run "${cfg}" "$(post 'all checks passed' '')"
if silent; then ok "失敗の文の無い出力では黙る"; else ng "失敗の文の無い出力では黙る" "$(detail)"; fi
run "${cfg}" "$(failure 'Exit code 1
gh: To get started with GitHub CLI, please run: gh auth login')"
if silent; then ok "ほかの道具の認証の失敗では黙る"; else ng "ほかの道具の認証の失敗では黙る" "$(detail)"; fi
next_sid
run "${cfg}" "$(jq -cn --arg sid "${sid}" '{session_id: $sid, hook_event_name: "PostToolUse", tool_name: "Bash", tool_input: {command: "x"},
  tool_response: "Failed to create keychain entry"}')"
if said_post PostToolUse; then ok "tool_response が文字列でも読む"; else ng "tool_response が文字列" "$(detail)"; fi

echo "-- 同じ会話で 1 回だけ"
rm -rf "${state}"
in_pre=$(jq -cn '{session_id: "sess-a", hook_event_name: "PreToolUse", tool_name: "Bash", tool_input: {command: "ntn api v1/users/me"}}')
run "${cfg}" "${in_pre}"
first_ok=0
said_pre && first_ok=1
run "${cfg}" "${in_pre}"
if ((first_ok)) && silent && [[ -e ${state}/pjp-ntn-auth-nudge/pre-sess-a ]]; then
  ok "打つ前の文は同じ session_id で 1 回だけ出し、印を置く"
else
  ng "打つ前の文は同じ session_id で 1 回だけ" "first=${first_ok} $(detail) $(ls -R "${state}" 2>&1)"
fi
in_post=$(jq -cn '{session_id: "sess-a", hook_event_name: "PostToolUseFailure", tool_name: "Bash", tool_input: {command: "x"}, error: "Failed to create keychain entry"}')
run "${cfg}" "${in_post}"
first_ok=0
said_post PostToolUseFailure && first_ok=1
run "${cfg}" "${in_post}"
if ((first_ok)) && silent; then
  ok "打った後の文は打つ前と別に数え、同じ session_id で 1 回だけ出す"
else
  ng "打った後の文は同じ session_id で 1 回だけ" "first=${first_ok} $(detail)"
fi
run "${cfg}" "${in_pre/sess-a/sess-b}"
if said_pre; then ok "別の session_id では出す"; else ng "別の session_id では出す" "$(detail)"; fi
s=""
for in in '{"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": "ntn api x"}}' \
  '{"session_id": "../x", "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": "ntn api x"}}'; do
  for _ in 1 2; do
    run "${cfg}" "${in}"
    said_pre || s+="[${in}] $(detail) "
  done
done
if [[ -z ${s} ]]; then ok "session_id が無い・パスに使えない形なら毎回出す"; else ng "session_id が無い・パスに使えない形" "${s}"; fi
touch -d '10 days ago' "${state}/pjp-ntn-auth-nudge/pre-sess-a"
run "${cfg}" "${in_pre/sess-a/sess-c}"
if said_pre && [[ ! -e ${state}/pjp-ntn-auth-nudge/pre-sess-a && -e ${state}/pjp-ntn-auth-nudge/pre-sess-c ]]; then
  ok "7 日より古い印は、印を置くときに消す"
else
  ng "7 日より古い印を消す" "$(detail) $(ls "${state}/pjp-ntn-auth-nudge")"
fi

echo "-- skill の有無と skillOverrides"
none=$(config_dir none '' no)
run "${none}" "$(pre 'ntn api v1/users/me')"
if silent; then ok "skill pjp-notion-profile が無ければ黙る (打つ前)"; else ng "skill が無ければ黙る (打つ前)" "$(detail)"; fi
run "${none}" "$(post '' 'Failed to create keychain entry')"
if silent; then ok "skill pjp-notion-profile が無ければ黙る (打った後)"; else ng "skill が無ければ黙る (打った後)" "$(detail)"; fi

s=""
for v in off user-invocable-only; do
  d=$(config_dir "ov-${v}" "{\"skillOverrides\":{\"pjp-notion-profile\":\"${v}\"}}" yes)
  run "${d}" "$(pre 'ntn api v1/users/me')"
  silent || s+="[${v}] $(detail) "
done
if [[ -z ${s} ]]; then
  ok "skillOverrides で off・user-invocable-only なら黙る"
else
  ng "skillOverrides で off・user-invocable-only" "${s}"
fi

s=""
k=0
for v in '{"skillOverrides":{"pjp-notion-profile":"name-only"}}' '{"skillOverrides":' '{"skillOverrides":{"pjp-rust":"off"}}'; do
  k=$((k + 1))
  d=$(config_dir "ov-shown-${k}" "${v}" yes)
  run "${d}" "$(pre 'ntn api v1/users/me')"
  said_pre || s+="[${v}] $(detail) "
done
if [[ -z ${s} ]]; then
  ok "name-only・壊れた settings.json・ほかの skill の off では知らせる"
else
  ng "name-only・壊れた settings.json・ほかの skill の off では知らせる" "${s}"
fi

echo "-- そのほか"
run "${cfg}" "$(pre 'ntn api v1/users/me' Stop)"
if silent; then ok "知らせる event でなければ黙る"; else ng "知らせる event でなければ黙る" "$(detail)"; fi
run "${cfg}" "$(pre 'ntn api v1/users/me' PreToolUse Write)"
if silent; then ok "Bash でない tool では黙る"; else ng "Bash でない tool では黙る" "$(detail)"; fi
run "${cfg}" '{"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": "ntn api'
if silent; then ok "壊れた入力では黙る"; else ng "壊れた入力では黙る" "$(detail)"; fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
