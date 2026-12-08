#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/claude-cloud/bootstrap-claude-cloud.sh の振る舞いを、使い捨ての HOME で確かめる。
#
#   bash nix/tests/bootstrap-claude-cloud.test.sh [<nix/scripts/claude-cloud のパス> [<nix/files/claude のパス>
#     [<nix/scripts/bootstrap-claude-skill-overrides.sh のパス> [<nix/files/agents のパス> [<nix/scripts/agent-render.sh のパス>]]]]]
#
# flake の checks (bootstrap-claude-cloud-test) が Nix のサンドボックスで流す。使うのは bash・jq・coreutils・awk だけ。
# script は自分の在る checkout を dotfiles とみなすので、渡された一式を使い捨ての checkout (空白を含む「dot files」)
# の nix/ の下へ写し、そこの script を流す。共通指示・hook・skill と、skillOverrides・agent-render の script は本物を使い、
# agent-skills-private / claude-skills と agent-skills は偽物を作る。
#
# ## 確かめること
#
#   - dotfiles と agent-skills-private / claude-skills・agent-skills の skill と、dotfiles と private の rule は agent-render.sh で
#     claude 向けに展開して実体出力し、agent は symlink を張る。README.md は配らない。@SKILL_DIR@ が正本ディレクトリ絶対パスへ展開される
#   - mod を兼ねる skill (.claude-plugin/plugin.json がある) と skip-skills.txt の名前 (dotfiles の pjp-dotfiles-register-host・
#     claude-skills の pjp-cc-page) と pjp-targets に claude を含まない skill は配らない
#   - pjp-dev-tracker と CLAUDE.md の「## タスク管理」の節は --dev-tracker のときだけ。外して流し直すと削除する
#   - dotfiles と private に同じ名前があれば dotfiles を配り、agent-skills は dotfiles・private と同じ名前を配らず、警告に名前と
#     どちらにあったかを出す
#   - 未管理の実体とほかを指す symlink は上書きせず警告する。切れた symlink は実体展開に置き換える。agent-skills の中を指す
#     symlink は、配らない名前なら外す
#   - 流し直すと、repo から消えた管理対象 skill を外し、足した skill を配る。ほかを指す symlink と未管理の実体は残す
#   - CLAUDE.md は CLAUDE.cloud.md + 空行 + INSTRUCTIONS.md (claude 展開) で始まる。nix-managed-guard.sh に触れない
#   - claude-notion.json に --notion-profile の値を書く (無ければ profile は null)。claude-iac-guard.json は既定で
#     {"enable":true}、--no-iac-guard なら {"enable":false}
#   - 同じ option で流し直すと CLAUDE.md・claude-notion.json・claude-iac-guard.json を書き直さない (inode が変わらない)
#   - private checkout が無ければ dotfiles と agent-skills の分を配り (agent-skills が private に譲っていた名前も配る)、警告して 0 で終わる。
#     agent-skills の checkout が無ければ dotfiles と private の分を配り、警告して 0 で終わる
#   - private checkout の場所は --claude-skills > AGENT_SKILLS_PRIVATE_DIR > CLAUDE_SKILLS_DIR > 隣の agent-skills-private > 隣の claude-skills。
#     agent-skills の checkout の場所は --agent-skills > AGENT_SKILLS_DIR > 隣の agent-skills。既定から決まらなかった場所は SessionStart にも渡す
#   - --quiet は stdout に何も出さない
#   - ~/.claude/CLAUDE.md が /nix/store を指す symlink (home-manager のマシン)・共通指示の条件ブロック構文エラー・
#     知らない引数のときは、何も書かずに 1 で終わる。--help は 0
#   - xref-guard・run-through-nudge・video-offer-nudge・docs-guard・gist-guard・install-iac-guard・lang-nudge を
#     ~/.claude/hooks/ へ張り、settings.json に「bash <パス>」で 9 件登録する
#   - SessionStart に自分を --quiet と同じ option (--no-iac-guard も) で 1 件だけ登録し、option を変えて流し直すと
#     置き換える。手で足した hook とほかのキーは残し、同じ option なら settings.json を書き直さない
#   - settings.json が壊れていれば触らずに警告し、ほかは進めて 0 で終わる
#   - settings.json の skillOverrides に、入口 (pjp-pack-<pack>) のある pack の skill の name-only と、
#     claude.ai から同期された skill の user-invocable-only を書く
#   - nix/scripts/bootstrap-claude-skill-overrides.sh が無ければ、何も書かずに 1 で終わる

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
cloud_src=${1:-${here}/../scripts/claude-cloud}
files_src=${2:-${here}/../files/claude}
overrides_src=${3:-${here}/../scripts/bootstrap-claude-skill-overrides.sh}
agents_src=${4:-${here}/../files/agents}
render_src=${5:-${here}/../scripts/agent-render.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-claude-cloud-test.XXXXXX")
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

# new_dotfiles <dir>: 使い捨ての dotfiles の checkout を作る (store から写したものは読み取り専用なので書けるようにする)
new_dotfiles() {
  mkdir -p "$1/nix/scripts" "$1/nix/files"
  cp -R "${cloud_src}" "$1/nix/scripts/claude-cloud"
  cp -R "${files_src}" "$1/nix/files/claude"
  cp -R "${agents_src}" "$1/nix/files/agents"
  cp "${overrides_src}" "$1/nix/scripts/bootstrap-claude-skill-overrides.sh"
  cp "${render_src}" "$1/nix/scripts/agent-render.sh"
  chmod -R u+w "$1"
}

# new_skills <dir> <skill の名前…>: 偽の private skills を作る
new_skills() {
  local d=$1 s
  shift
  mkdir -p "${d}/skills" "${d}/agents" "${d}/commands" "${d}/rules"
  for s in "$@"; do
    mkdir -p "${d}/skills/${s}"
    printf -- '---\nname: %s\ndescription: x\n---\n\npath: @SKILL_DIR@/scripts/run.sh\n' "${s}" >"${d}/skills/${s}/SKILL.md"
  done
  printf '# skills\n' >"${d}/skills/README.md"
  printf '# agents\n' >"${d}/agents/README.md"
  printf -- '---\nname: pjp-fake-agent\ndescription: x\n---\n' >"${d}/agents/pjp-fake-agent.md"
  printf '# commands\n' >"${d}/commands/README.md"
  printf -- '---\npaths:\n  - "**/*.rs"\n---\n# rust\n<!-- @agent: claude -->\nclaude-rule\n<!-- @end -->\n' >"${d}/rules/pjp-fake-rule.md"
  printf '# rules\n' >"${d}/rules/README.md"
}

dot="${work}/dot files"
new_dotfiles "${dot}"
dot_p=$(cd -- "${dot}" && pwd -P)
script="${dot}/nix/scripts/claude-cloud/bootstrap-claude-cloud.sh"
instructions_md="${dot}/nix/files/agents/INSTRUCTIONS.md"
cloud_md="${dot}/nix/scripts/claude-cloud/CLAUDE.cloud.md"
tracker_md="${dot}/nix/files/agents/INSTRUCTIONS.dev-tracker.md"
agent_render="${dot}/nix/scripts/agent-render.sh"

# dotfiles の checkout の隣 (既定の場所) に、偽の claude-skills を置く
sk="${work}/claude-skills"
new_skills "${sk}" pjp-fake-one pjp-fake-mod pjp-cc-page pjp-dev-tracker pjp-secrets pjp-fake-shared
mkdir -p "${sk}/skills/pjp-fake-mod/.claude-plugin"
printf '{"name":"pjp-fake-mod"}\n' >"${sk}/skills/pjp-fake-mod/.claude-plugin/plugin.json"
mkdir -p "${sk}/skills/pjp-agy-only"
printf -- '---\nname: pjp-agy-only\ndescription: agy only\nmetadata:\n  pjp-targets: agy\n---\n' >"${sk}/skills/pjp-agy-only/SKILL.md"
sk_p=$(cd -- "${sk}" && pwd -P)

# new_agent_skills <dir> <skill の名前…>: 偽の agent-skills を作る (skills/ だけ。本文に印 agent-skills-copy を入れる)
new_agent_skills() {
  local d=$1 s
  shift
  mkdir -p "${d}/skills"
  for s in "$@"; do
    mkdir -p "${d}/skills/${s}"
    printf -- '---\nname: %s\ndescription: x\n---\n\nagent-skills-copy @SKILL_DIR@/scripts/run.sh\n' "${s}" >"${d}/skills/${s}/SKILL.md"
  done
  printf '# skills\n' >"${d}/skills/README.md"
}

# dotfiles の checkout の隣 (既定の場所) に、偽の agent-skills を置く。pjp-dotfiles-apply-all は dotfiles と、pjp-fake-shared は
# private と同じ名前
as="${work}/agent-skills"
new_agent_skills "${as}" pjp-fake-pub pjp-fake-shared pjp-dotfiles-apply-all
mkdir -p "${as}/skills/pjp-fake-diagram"
printf -- '---\nname: pjp-fake-diagram\ndescription: x\nmetadata:\n  pjp-pack: diagram\n---\n' >"${as}/skills/pjp-fake-diagram/SKILL.md"
as_p=$(cd -- "${as}" && pwd -P)

# case_home <名前>: そのケースの HOME を作って出す
case_home() {
  mkdir -p "${work}/$1/home"
  printf '%s' "${work}/$1/home"
}
case_env=()
run_script=${script}
run_case() {
  local c="${work}/$1"
  shift
  mkdir -p "${c}/home"
  env -u CLAUDE_SKILLS_DIR -u AGENT_SKILLS_PRIVATE_DIR -u AGENT_SKILLS_DIR "${case_env[@]}" HOME="${c}/home" bash "${run_script}" "$@" >"${c}/out" 2>"${c}/err"
  echo $? >"${c}/rc"
}
rc_of() { cat "${work}/$1/rc"; }
err_of() { cat "${work}/$1/err"; }
link_to() {
  [[ -L $1 && $(readlink -- "$1") == "$2" ]]
}
untouched() {
  [[ -z $(find "$1" -mindepth 1 -print -quit) ]]
}

echo "== bootstrap-claude-cloud.sh"

# 1. 初回: dotfiles と private と agent-skills の中身を配る
h=$(case_home t1)
run_case t1 --notion-profile personal --claude-skills "${sk}"
if [[ $(rc_of t1) == 0 ]] \
  && [[ -f ${h}/.claude/skills/pjp-hc-hub/SKILL.md && ! -L ${h}/.claude/skills/pjp-hc-hub ]] \
  && grep -q -F "${dot_p}/nix/files/claude/skills/pjp-hc-hub" "${h}/.claude/skills/pjp-hc-hub/SKILL.md" \
  && [[ -f ${h}/.claude/skills/pjp-fake-one/SKILL.md && ! -L ${h}/.claude/skills/pjp-fake-one ]] \
  && grep -q -F "${sk_p}/skills/pjp-fake-one/scripts/run.sh" "${h}/.claude/skills/pjp-fake-one/SKILL.md" \
  && [[ -f ${h}/.claude/skills/pjp-fake-pub/SKILL.md && ! -L ${h}/.claude/skills/pjp-fake-pub ]] \
  && grep -q -F "agent-skills-copy ${as_p}/skills/pjp-fake-pub/scripts/run.sh" "${h}/.claude/skills/pjp-fake-pub/SKILL.md" \
  && link_to "${h}/.claude/agents/pjp-fake-agent.md" "${sk_p}/agents/pjp-fake-agent.md" \
  && [[ ! -e ${h}/.claude/skills/README.md && ! -e ${h}/.claude/agents/README.md && ! -e ${h}/.claude/commands/README.md ]]; then
  ok "dotfiles と private と agent-skills の skill を実体展開 (@SKILL_DIR@ 展開)・agent を symlink し、README.md は配らない"
else
  ng "dotfiles と private と agent-skills の skill・agent" "rc=$(rc_of t1) $(ls -la "${h}/.claude/skills" 2>&1) $(err_of t1)"
fi

if [[ -f ${h}/.claude/rules/pjp-fake-rule.md && ! -L ${h}/.claude/rules/pjp-fake-rule.md ]] \
  && grep -q -F 'claude-rule' "${h}/.claude/rules/pjp-fake-rule.md" \
  && ! grep -q -F '@agent:' "${h}/.claude/rules/pjp-fake-rule.md" \
  && [[ ! -e ${h}/.claude/rules/README.md ]]; then
  ok "private の rule を展開して ~/.claude/rules/ へ実体出力し、README.md は配らない"
else
  ng "private の rule" "$(ls -la "${h}/.claude/rules" 2>&1)"
fi

if [[ $(rc_of t1) == 0 && -f ${h}/.claude/skills/pjp-fake-one/SKILL.md ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-fake-mod && ! -L ${h}/.claude/skills/pjp-fake-mod ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-cc-page && ! -L ${h}/.claude/skills/pjp-cc-page ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-agy-only && ! -L ${h}/.claude/skills/pjp-agy-only ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-dotfiles-register-host && ! -L ${h}/.claude/skills/pjp-dotfiles-register-host ]]; then
  ok "mod・skip-skills.txt・pjp-targets 対象外の skill は配らない"
else
  ng "除外 skill" "$(ls -la "${h}/.claude/skills" 2>&1)"
fi

if [[ -f ${h}/.claude/skills/pjp-secrets/SKILL.md ]] \
  && ! grep -q -F "${sk_p}/skills/pjp-secrets" "${h}/.claude/skills/pjp-secrets/SKILL.md" \
  && grep -q -F 'skills/pjp-secrets は dotfiles にもあるので、agent-skills-private の方は配りません' "${work}/t1/err"; then
  ok "dotfiles と private の同じ名前は dotfiles を配り、警告に名前を出す"
else
  ng "重複 skill" "$(err_of t1)"
fi
if [[ -f ${h}/.claude/skills/pjp-dotfiles-apply-all/SKILL.md ]] \
  && ! grep -q -F 'agent-skills-copy' "${h}/.claude/skills/pjp-dotfiles-apply-all/SKILL.md" \
  && grep -q -F "${sk_p}/skills/pjp-fake-shared/scripts/run.sh" "${h}/.claude/skills/pjp-fake-shared/SKILL.md" \
  && grep -q -F 'skills/pjp-dotfiles-apply-all は dotfiles にもあるので、agent-skills の方は配りません' "${work}/t1/err" \
  && grep -q -F 'skills/pjp-fake-shared は agent-skills-private にもあるので、agent-skills の方は配りません' "${work}/t1/err"; then
  ok "agent-skills は dotfiles・private と同じ名前を配らず、警告に名前とどちらにあったかを出す"
else
  ng "agent-skills の重複" "$(err_of t1)"
fi

if [[ -f ${h}/.claude/CLAUDE.md ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-dev-tracker && ! -L ${h}/.claude/skills/pjp-dev-tracker ]] \
  && ! grep -q '^## タスク管理' "${h}/.claude/CLAUDE.md"; then
  ok "--dev-tracker が無ければ pjp-dev-tracker も「タスク管理」の節も入れない"
else
  ng "--dev-tracker が無ければ pjp-dev-tracker も「タスク管理」の節も入れない"
fi

{
  cat "${cloud_md}"
  printf '\n'
  bash "${agent_render}" render --agent claude "${instructions_md}"
} >"${work}/t1-want.md"
if cmp -s "${h}/.claude/CLAUDE.md" "${work}/t1-want.md" \
  && grep -q '^## 応答の言語' "${h}/.claude/CLAUDE.md" \
  && ! grep -q -F 'nix-managed-guard.sh' "${h}/.claude/CLAUDE.md"; then
  ok "CLAUDE.md は cloud の冒頭のあとに INSTRUCTIONS.md (claude 展開) を続け、nix-managed-guard.sh に触れない"
else
  ng "CLAUDE.md" "$(diff "${work}/t1-want.md" "${h}/.claude/CLAUDE.md" 2>&1 | head -20)"
fi

if [[ $(jq -c -S . "${h}/.local/state/dotfiles/notion.json" 2>&1) == '{"override":{},"profile":"personal","routes":{}}' ]]; then
  ok "notion.json に --notion-profile の値を書く"
else
  ng "notion.json に --notion-profile の値を書く" "$(cat "${h}/.local/state/dotfiles/notion.json" 2>&1)"
fi
if [[ $(cat "${h}/.local/state/dotfiles/iac-guard.json" 2>&1) == '{"enable":true}' ]]; then
  ok "iac-guard.json は既定で enable が true (IaC の guard を効かせる)"
else
  ng "iac-guard.json は既定で enable が true" "$(cat "${h}/.local/state/dotfiles/iac-guard.json" 2>&1)"
fi

# 2. 同じ option で流し直す → CLAUDE.md・notion.json・iac-guard.json を書き直さない
ino_md=$(stat -c %i "${h}/.claude/CLAUDE.md")
ino_notion=$(stat -c %i "${h}/.local/state/dotfiles/notion.json")
ino_iac=$(stat -c %i "${h}/.local/state/dotfiles/iac-guard.json")
run_case t1 --notion-profile personal --claude-skills "${sk}"
if [[ $(rc_of t1) == 0 ]] \
  && [[ $(stat -c %i "${h}/.claude/CLAUDE.md") == "${ino_md}" ]] \
  && [[ $(stat -c %i "${h}/.local/state/dotfiles/notion.json") == "${ino_notion}" ]] \
  && [[ $(stat -c %i "${h}/.local/state/dotfiles/iac-guard.json") == "${ino_iac}" ]]; then
  ok "同じ option で流し直すと CLAUDE.md・notion.json・iac-guard.json を書き直さない"
else
  ng "同じ option で流し直すと書き直さない" "rc=$(rc_of t1) $(err_of t1)"
fi

# 3. --dev-tracker のときだけ入れ、外して流し直すと外す
h=$(case_home t3)
run_case t3 --dev-tracker --claude-skills "${sk}"
{
  cat "${work}/t1-want.md"
  printf '\n'
  bash "${agent_render}" render --agent claude "${tracker_md}"
} >"${work}/t3-want.md"
if [[ $(rc_of t3) == 0 ]] \
  && [[ -f ${h}/.claude/skills/pjp-dev-tracker/SKILL.md ]] \
  && cmp -s "${h}/.claude/CLAUDE.md" "${work}/t3-want.md"; then
  ok "--dev-tracker なら pjp-dev-tracker を配り、CLAUDE.md の末尾に「タスク管理」の節を足す"
else
  ng "--dev-tracker あり" "rc=$(rc_of t3) $(diff "${work}/t3-want.md" "${h}/.claude/CLAUDE.md" 2>&1 | head -10)"
fi
if [[ $(jq -r '.profile' "${h}/.local/state/dotfiles/notion.json" 2>&1) == null ]]; then
  ok "--notion-profile が無ければ notion.json の profile は null"
else
  ng "--notion-profile が無ければ null" "$(cat "${h}/.local/state/dotfiles/notion.json" 2>&1)"
fi
run_case t3 --claude-skills "${sk}"
if [[ $(rc_of t3) == 0 ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-dev-tracker && ! -L ${h}/.claude/skills/pjp-dev-tracker ]] \
  && cmp -s "${h}/.claude/CLAUDE.md" "${work}/t1-want.md"; then
  ok "--dev-tracker を外して流し直すと pjp-dev-tracker と「タスク管理」の節を外す"
else
  ng "--dev-tracker を外す" "rc=$(rc_of t3) $(ls -la "${h}/.claude/skills" 2>&1)"
fi

# 4. 未管理の実体・ほかを指す symlink は残して警告し、切れた symlink は実体展開へ置き換える
h=$(case_home t4)
mkdir -p "${h}/.claude/skills/pjp-fake-one" "${work}/elsewhere/pjp-secrets"
printf 'mine\n' >"${h}/.claude/skills/pjp-fake-one/SKILL.md"
ln -s "${work}/elsewhere/pjp-secrets" "${h}/.claude/skills/pjp-secrets"
ln -s "${work}/gone/pjp-hc-child" "${h}/.claude/skills/pjp-hc-child"
ln -s "${as_p}/skills/pjp-old-pub" "${h}/.claude/skills/pjp-old-pub"
run_case t4 --claude-skills "${sk}"
if [[ $(rc_of t4) == 0 ]] \
  && [[ ! -L ${h}/.claude/skills/pjp-fake-one && $(cat "${h}/.claude/skills/pjp-fake-one/SKILL.md") == mine ]] \
  && link_to "${h}/.claude/skills/pjp-secrets" "${work}/elsewhere/pjp-secrets" \
  && grep -q -F 'pjp-fake-one' "${work}/t4/err" && grep -q -F 'pjp-secrets' "${work}/t4/err"; then
  ok "未管理の実体とほかを指す symlink は上書きせず警告する"
else
  ng "未管理実体とほか symlink 保護" "rc=$(rc_of t4) $(err_of t4)"
fi
if [[ -f ${h}/.claude/skills/pjp-hc-child/SKILL.md && ! -L ${h}/.claude/skills/pjp-hc-child ]]; then
  ok "切れた symlink は実体展開へ置き換える"
else
  ng "切れた symlink" "$(ls -la "${h}/.claude/skills/pjp-hc-child" 2>&1)"
fi
if [[ ! -e ${h}/.claude/skills/pjp-old-pub && ! -L ${h}/.claude/skills/pjp-old-pub ]]; then
  ok "agent-skills の中を指す symlink は、配らない名前なら外す"
else
  ng "agent-skills を指す symlink" "$(ls -la "${h}/.claude/skills" 2>&1)"
fi

# 5. 流し直すと、消えた skill を外し、足した skill を配る。ほかを指す symlink と未管理実体は残す
sk5="${work}/skills-t5"
new_skills "${sk5}" pjp-fake-one pjp-fake-two
h=$(case_home t5)
run_case t5 --claude-skills "${sk5}"
mkdir -p "${h}/.claude/skills/real-dir" "${work}/elsewhere/other-tool"
ln -s "${work}/elsewhere/other-tool" "${h}/.claude/skills/other-tool"
rm -rf "${sk5}/skills/pjp-fake-two"
mkdir -p "${sk5}/skills/pjp-fake-three"
printf -- '---\nname: pjp-fake-three\ndescription: x\n---\n' >"${sk5}/skills/pjp-fake-three/SKILL.md"
run_case t5 --claude-skills "${sk5}"
if [[ $(rc_of t5) == 0 ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-fake-two && ! -L ${h}/.claude/skills/pjp-fake-two ]] \
  && [[ -f ${h}/.claude/skills/pjp-fake-three/SKILL.md ]] \
  && [[ -f ${h}/.claude/skills/pjp-fake-one/SKILL.md ]] \
  && link_to "${h}/.claude/skills/other-tool" "${work}/elsewhere/other-tool" \
  && [[ -d ${h}/.claude/skills/real-dir && ! -L ${h}/.claude/skills/real-dir ]]; then
  ok "流し直すと消えた skill を外して足した skill を配り、ほかの symlink と未管理実体は残す"
else
  ng "再実行の増減と保護" "rc=$(rc_of t5) $(ls -la "${h}/.claude/skills" 2>&1)"
fi

# 6. private checkout が無い → dotfiles と agent-skills の分を配り、警告して 0
h=$(case_home t6)
run_case t6 --claude-skills "${work}/no-such-skills"
if [[ $(rc_of t6) == 0 ]] \
  && [[ -f ${h}/.claude/skills/pjp-hc-hub/SKILL.md && -f ${h}/.claude/skills/pjp-fake-pub/SKILL.md ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-fake-one ]] \
  && grep -q -F "${as_p}/skills/pjp-fake-shared/scripts/run.sh" "${h}/.claude/skills/pjp-fake-shared/SKILL.md" \
  && grep -q -F "${work}/no-such-skills" "${work}/t6/err"; then
  ok "private checkout が無ければ dotfiles と agent-skills の分を配り、警告して 0 で終わる"
else
  ng "private checkout なし" "rc=$(rc_of t6) $(err_of t6)"
fi
h=$(case_home t6b)
run_case t6b --claude-skills "${sk}" --agent-skills "${work}/no-such-agent-skills"
if [[ $(rc_of t6b) == 0 ]] \
  && [[ -f ${h}/.claude/skills/pjp-hc-hub/SKILL.md && -f ${h}/.claude/skills/pjp-fake-one/SKILL.md ]] \
  && [[ ! -e ${h}/.claude/skills/pjp-fake-pub ]] \
  && grep -q -F "agent-skills の checkout がありません: ${work}/no-such-agent-skills" "${work}/t6b/err"; then
  ok "agent-skills の checkout が無ければ dotfiles と private の分を配り、警告して 0 で終わる"
else
  ng "agent-skills の checkout なし" "rc=$(rc_of t6b) $(err_of t6b)"
fi

# 7. private checkout の場所の決まり方 (agent-skills-private 優先・新旧両対応)
new_skills "${work}/env-skills" pjp-fake-env
new_skills "${work}/env-new-skills" pjp-fake-new-env
new_skills "${work}/arg-skills" pjp-fake-arg
h=$(case_home t7a)
run_case t7a
if [[ $(rc_of t7a) == 0 ]] && [[ -f ${h}/.claude/skills/pjp-fake-one/SKILL.md ]]; then
  ok "引数も環境変数も無ければ、dotfiles の隣の claude-skills を使う"
else
  ng "隣の claude-skills" "rc=$(rc_of t7a) $(err_of t7a)"
fi
h=$(case_home t7b)
case_env=(CLAUDE_SKILLS_DIR="${work}/env-skills")
run_case t7b
if [[ $(rc_of t7b) == 0 ]] && [[ -f ${h}/.claude/skills/pjp-fake-env/SKILL.md && ! -e ${h}/.claude/skills/pjp-fake-one ]]; then
  ok "CLAUDE_SKILLS_DIR を使う"
else
  ng "CLAUDE_SKILLS_DIR" "rc=$(rc_of t7b) $(ls "${h}/.claude/skills" 2>&1)"
fi
h=$(case_home t7b2)
case_env=(AGENT_SKILLS_PRIVATE_DIR="${work}/env-new-skills" CLAUDE_SKILLS_DIR="${work}/env-skills")
run_case t7b2
if [[ $(rc_of t7b2) == 0 ]] && [[ -f ${h}/.claude/skills/pjp-fake-new-env/SKILL.md && ! -e ${h}/.claude/skills/pjp-fake-env ]]; then
  ok "AGENT_SKILLS_PRIVATE_DIR は CLAUDE_SKILLS_DIR より先に効く"
else
  ng "AGENT_SKILLS_PRIVATE_DIR 優先" "rc=$(rc_of t7b2) $(ls "${h}/.claude/skills" 2>&1)"
fi
h=$(case_home t7c)
run_case t7c --claude-skills "${work}/arg-skills"
case_env=()
if [[ $(rc_of t7c) == 0 ]] && [[ -f ${h}/.claude/skills/pjp-fake-arg/SKILL.md && ! -e ${h}/.claude/skills/pjp-fake-new-env ]]; then
  ok "--claude-skills は環境変数より先に効く"
else
  ng "--claude-skills 優先" "rc=$(rc_of t7c) $(ls "${h}/.claude/skills" 2>&1)"
fi

new_agent_skills "${work}/env-agent-skills" pjp-fake-pub-env
new_agent_skills "${work}/arg-agent-skills" pjp-fake-pub-arg
h=$(case_home t7d)
case_env=(AGENT_SKILLS_DIR="${work}/env-agent-skills")
run_case t7d --claude-skills "${sk}"
if [[ $(rc_of t7d) == 0 ]] && [[ -f ${h}/.claude/skills/pjp-fake-pub-env/SKILL.md && ! -e ${h}/.claude/skills/pjp-fake-pub ]] \
  && jq -e --arg c "--agent-skills ${work}/env-agent-skills" '[.hooks.SessionStart[].hooks[].command | select(contains($c))] | length == 1' \
    "${h}/.claude/settings.json" >/dev/null; then
  ok "AGENT_SKILLS_DIR を使い、SessionStart に --agent-skills で渡す"
else
  ng "AGENT_SKILLS_DIR" "rc=$(rc_of t7d) $(ls "${h}/.claude/skills" 2>&1) $(jq -c '.hooks.SessionStart' "${h}/.claude/settings.json" 2>&1)"
fi
h=$(case_home t7e)
run_case t7e --claude-skills "${sk}" --agent-skills "${work}/arg-agent-skills"
case_env=()
if [[ $(rc_of t7e) == 0 ]] && [[ -f ${h}/.claude/skills/pjp-fake-pub-arg/SKILL.md && ! -e ${h}/.claude/skills/pjp-fake-pub-env ]]; then
  ok "--agent-skills は AGENT_SKILLS_DIR より先に効く"
else
  ng "--agent-skills 優先" "rc=$(rc_of t7e) $(ls "${h}/.claude/skills" 2>&1)"
fi

# 8. --quiet は stdout に何も出さない
case_home t8 >/dev/null
run_case t8 --quiet --claude-skills "${sk}"
if [[ $(rc_of t8) == 0 && ! -s ${work}/t8/out ]]; then
  ok "--quiet は stdout に何も出さない"
else
  ng "--quiet" "rc=$(rc_of t8) out=$(cat "${work}/t8/out")"
fi

# 9. ~/.claude/CLAUDE.md が /nix/store を指す symlink (home-manager のマシン) → 何も書かずに 1
h=$(case_home t9)
mkdir -p "${h}/.claude"
ln -s /nix/store/00000000000000000000000000000000-home-manager-files/.claude/CLAUDE.md "${h}/.claude/CLAUDE.md"
run_case t9 --claude-skills "${sk}"
if [[ $(rc_of t9) == 1 ]] \
  && [[ -z $(find "${h}" -mindepth 1 ! -path "${h}/.claude" ! -path "${h}/.claude/CLAUDE.md" -print -quit) ]] \
  && [[ $(readlink "${h}/.claude/CLAUDE.md") == /nix/store/* ]]; then
  ok "HOME の .claude/CLAUDE.md が /nix/store を指す symlink なら、何も書かずに 1 で終わる"
else
  ng "home-manager ガード" "rc=$(rc_of t9) $(find "${h}" 2>&1)"
fi

# 10. 共通指示の条件ブロック構文が壊れている → 何も書かずに 1
broken="${work}/broken dot"
new_dotfiles "${broken}"
printf '<!-- @agent: claude -->\nunclosed\n' >"${broken}/nix/files/agents/INSTRUCTIONS.md"
h=$(case_home t10)
run_script="${broken}/nix/scripts/claude-cloud/bootstrap-claude-cloud.sh"
run_case t10 --claude-skills "${sk}"
run_script=${script}
if [[ $(rc_of t10) == 1 ]] && untouched "${h}"; then
  ok "共通指示の条件ブロック構文が壊れていれば、何も書かずに 1 で終わる"
else
  ng "共通指示の構文エラー" "rc=$(rc_of t10) $(find "${h}" 2>&1)"
fi

# 11. 知らない引数 → 何も書かずに 1。--help は 0
h=$(case_home t11)
run_case t11 --bogus
if [[ $(rc_of t11) == 1 ]] && untouched "${h}"; then
  ok "知らない引数は、何も書かずに 1 で終わる"
else
  ng "知らない引数" "rc=$(rc_of t11) $(err_of t11)"
fi
h=$(case_home t12)
run_case t12 --help
if [[ $(rc_of t12) == 0 ]] && grep -q -F 'bootstrap-claude-cloud.sh' "${work}/t12/out" && untouched "${h}"; then
  ok "--help は使い方を出して 0 で終わる"
else
  ng "--help" "rc=$(rc_of t12) $(cat "${work}/t12/out")"
fi

# ---- hook ----

self_cmd="bash $(printf %q "${dot_p}/nix/scripts/claude-cloud/bootstrap-claude-cloud.sh")"
hook_count() {
  jq --arg ev "$2" --arg m "$3" --arg cond "$4" --arg c "$5" \
    '[.hooks[$ev] // [] | .[] | select(.matcher == $m) | .hooks // [] | .[] | select(.command == $c and ((.["if"] // "") == $cond))] | length' "$1"
}
hook_cmd() {
  printf 'bash %q' "$1/.claude/hooks/$2.sh"
}

# 13. 7 つの hook を張って登録し、SessionStart に自分を --quiet で登録する
h=$(case_home t13)
run_case t13 --notion-profile personal
settings="${h}/.claude/settings.json"
if [[ $(rc_of t13) == 0 ]] \
  && link_to "${h}/.claude/hooks/xref-guard.sh" "${dot_p}/nix/files/claude/hooks/xref-guard.sh" \
  && link_to "${h}/.claude/hooks/run-through-nudge.sh" "${dot_p}/nix/files/claude/hooks/run-through-nudge.sh" \
  && link_to "${h}/.claude/hooks/video-offer-nudge.sh" "${dot_p}/nix/files/claude/hooks/video-offer-nudge.sh" \
  && link_to "${h}/.claude/hooks/docs-guard.sh" "${dot_p}/nix/files/claude/hooks/docs-guard.sh" \
  && link_to "${h}/.claude/hooks/gist-guard.sh" "${dot_p}/nix/files/claude/hooks/gist-guard.sh" \
  && link_to "${h}/.claude/hooks/install-iac-guard.sh" "${dot_p}/nix/files/claude/hooks/install-iac-guard.sh" \
  && link_to "${h}/.claude/hooks/lang-nudge.sh" "${dot_p}/nix/files/claude/hooks/lang-nudge.sh" \
  && [[ ! -e ${h}/.claude/hooks/nix-managed-guard.sh && ! -e ${h}/.claude/hooks/ssh-agent-notice.sh ]]; then
  ok "7 つの hook を張り、nix-managed-guard・ssh-agent-notice は張らない"
else
  ng "7 つの hook" "rc=$(rc_of t13) $(ls -la "${h}/.claude/hooks" 2>&1) $(err_of t13)"
fi
if [[ $(hook_count "${settings}" PreToolUse Bash '' "$(hook_cmd "${h}" xref-guard)") == 1 ]] \
  && [[ $(hook_count "${settings}" PostToolUse Skill '' "$(hook_cmd "${h}" run-through-nudge)") == 1 ]] \
  && [[ $(hook_count "${settings}" PostToolUse Bash 'Bash(gh pr create *)' "$(hook_cmd "${h}" video-offer-nudge)") == 1 ]] \
  && [[ $(hook_count "${settings}" PostToolUse Write '' "$(hook_cmd "${h}" video-offer-nudge)") == 1 ]] \
  && [[ $(hook_count "${settings}" PreToolUse 'Write|Edit|MultiEdit|NotebookEdit' '' "$(hook_cmd "${h}" docs-guard)") == 1 ]] \
  && [[ $(hook_count "${settings}" PreToolUse Bash '' "$(hook_cmd "${h}" gist-guard)") == 1 ]] \
  && [[ $(hook_count "${settings}" PreToolUse 'mcp__.*[Gg]ist.*' '' "$(hook_cmd "${h}" gist-guard)") == 1 ]] \
  && [[ $(hook_count "${settings}" PreToolUse Bash '' "$(hook_cmd "${h}" install-iac-guard)") == 1 ]] \
  && [[ $(hook_count "${settings}" PreToolUse Bash '' "$(hook_cmd "${h}" lang-nudge)") == 1 ]] \
  && [[ $(hook_count "${settings}" SessionStart 'startup|resume' '' "${self_cmd} --quiet --notion-profile personal") == 1 ]] \
  && [[ $(jq '[.hooks[] | .[] | .hooks[]] | length' "${settings}") == 10 ]]; then
  ok "settings.json に 9 件の hook と、SessionStart の自分の 1 件を登録する"
else
  ng "settings.json hooks" "$(cat "${settings}" 2>&1)"
fi

# 14. 同じ option で流し直す → settings.json を書き直さない
ino_settings=$(stat -c %i "${settings}" 2>/dev/null)
run_case t13 --notion-profile personal
if [[ $(rc_of t13) == 0 && -n ${ino_settings} && $(stat -c %i "${settings}") == "${ino_settings}" ]]; then
  ok "同じ option で流し直すと settings.json を書き直さない"
else
  ng "settings.json 再実行" "rc=$(rc_of t13) $(err_of t13)"
fi

# 15. option を変えて流し直す
jq '.model = "opus"
  | .hooks.SessionStart += [{matcher: "startup", hooks: [{type: "command", command: "other-start"}]}]
  | .hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: "other-pre"}]}]' \
  "${settings}" >"${work}/t13-settings.json"
cp "${work}/t13-settings.json" "${settings}"
run_case t13 --notion-profile work --dev-tracker --no-iac-guard
if [[ $(rc_of t13) == 0 ]] \
  && [[ $(hook_count "${settings}" SessionStart 'startup|resume' '' "${self_cmd} --quiet --notion-profile work --dev-tracker --no-iac-guard") == 1 ]] \
  && [[ $(jq --arg s "${self_cmd}" '[.hooks.SessionStart[] | .hooks[] | select(.command | startswith($s))] | length' "${settings}") == 1 ]] \
  && [[ $(hook_count "${settings}" SessionStart startup '' other-start) == 1 ]] \
  && [[ $(hook_count "${settings}" PreToolUse Bash '' other-pre) == 1 ]] \
  && [[ $(hook_count "${settings}" PreToolUse Bash '' "$(hook_cmd "${h}" xref-guard)") == 1 ]] \
  && [[ $(jq -r '.model' "${settings}") == opus ]]; then
  ok "option を変えて流し直すと SessionStart の自分の登録を置き換え、手で足した hook とほかのキーは残す"
else
  ng "option 変更" "$(cat "${settings}" 2>&1)"
fi
if [[ $(cat "${h}/.local/state/dotfiles/iac-guard.json" 2>&1) == '{"enable":false}' ]]; then
  ok "--no-iac-guard なら iac-guard.json の enable を false にする"
else
  ng "--no-iac-guard" "$(cat "${h}/.local/state/dotfiles/iac-guard.json" 2>&1)"
fi

# 16. settings.json が壊れている → そのファイルは変えずに警告し、ほかは進めて 0
h=$(case_home t16)
mkdir -p "${h}/.claude"
printf '{"hooks": ' >"${h}/.claude/settings.json"
run_case t16 --claude-skills "${sk}"
if [[ $(rc_of t16) == 0 ]] \
  && [[ $(cat "${h}/.claude/settings.json") == '{"hooks": ' ]] \
  && grep -q -F 'settings.json' "${work}/t16/err" \
  && [[ -f ${h}/.claude/CLAUDE.md && -f ${h}/.claude/skills/pjp-fake-one/SKILL.md ]]; then
  ok "settings.json が壊れていれば触らずに警告し、skill と CLAUDE.md は書いて 0 で終わる"
else
  ng "壊れた settings.json" "rc=$(rc_of t16) $(err_of t16)"
fi

# ---- skillOverrides ----

sk_pack="${work}/pack-skills"
new_skills "${sk_pack}" pjp-fake-one pjp-pack-diagram pjp-pack-machine
mkdir -p "${sk_pack}/skills/pjp-fake-multi"
printf -- '---\nname: pjp-fake-multi\ndescription: x\nmetadata:\n  pjp-pack: video diagram\n---\n' \
  >"${sk_pack}/skills/pjp-fake-multi/SKILL.md"
h=$(case_home t17)
mkdir -p "${h}/.claude/skills/synced/b1/pdf"
printf -- '---\nname: pdf\ndescription: x\n---\n' >"${h}/.claude/skills/synced/b1/pdf/SKILL.md"
run_case t17 --claude-skills "${sk_pack}"
settings="${h}/.claude/settings.json"
if [[ $(rc_of t17) == 0 ]] \
  && [[ $(jq -r '.skillOverrides["pjp-fake-diagram"]' "${settings}") == name-only ]] \
  && [[ $(jq -r '.skillOverrides["pjp-dotfiles-apply-all"]' "${settings}") == name-only ]] \
  && [[ $(jq -r '.skillOverrides["pjp-fake-multi"]' "${settings}") == name-only ]] \
  && [[ $(jq -r '.skillOverrides["anthropic-skills:pdf"]' "${settings}") == user-invocable-only ]] \
  && [[ $(jq '.skillOverrides | has("pjp-dotfiles-register-host") or has("pjp-secrets") or has("pjp-pack-diagram")' "${settings}") == false ]] \
  && ! grep -q -F '生成ファイル' "${work}/t17/err"; then
  ok "入口のある pack の skill を name-only に、同期された skill を user-invocable-only にし、張らない skill・常駐の skill には書かない"
else
  ng "skillOverrides を書く" "rc=$(rc_of t17) $(jq -c '.skillOverrides' "${settings}" 2>&1) $(err_of t17)"
fi
jq '.skillOverrides["anthropic-skills:pdf"] = "on"' "${settings}" >"${work}/t17-settings.json"
cp "${work}/t17-settings.json" "${settings}"
rm -rf "${h}/.claude/skills/synced/b1/pdf"
run_case t17 --quiet --claude-skills "${sk_pack}"
if [[ $(rc_of t17) == 0 && ! -s ${work}/t17/out ]] \
  && [[ $(jq -r '.skillOverrides["anthropic-skills:pdf"]' "${settings}") == on ]] \
  && [[ $(jq -r '.skillOverrides["pjp-fake-diagram"]' "${settings}") == name-only ]]; then
  ok "--quiet なら skillOverrides の分も stdout に出さない (手で書いた値は残す)"
else
  ng "--quiet の skillOverrides" "rc=$(rc_of t17) out=$(cat "${work}/t17/out") $(jq -c '.skillOverrides' "${settings}" 2>&1)"
fi

# 18. bootstrap-claude-skill-overrides.sh が無い → 何も書かずに 1
dot2="${work}/dot-no-overrides"
new_dotfiles "${dot2}"
rm -f "${dot2}/nix/scripts/bootstrap-claude-skill-overrides.sh"
h=$(case_home t18)
run_script="${dot2}/nix/scripts/claude-cloud/bootstrap-claude-cloud.sh"
run_case t18 --claude-skills "${sk}"
run_script=${script}
if [[ $(rc_of t18) == 1 ]] && grep -q -F 'bootstrap-claude-skill-overrides.sh' "${work}/t18/err" && untouched "${h}"; then
  ok "bootstrap-claude-skill-overrides.sh が無ければ、何も書かずに 1 で終わる"
else
  ng "bootstrap-claude-skill-overrides.sh が無い" "rc=$(rc_of t18) $(err_of t18) $(find "${h}" 2>&1)"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
