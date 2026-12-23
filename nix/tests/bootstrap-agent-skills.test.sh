#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-agent-skills.sh の取得・3 エージェント向けの実体展開・名前の衝突・片付けを、使い捨ての HOME と
# 手元の bare repo (AGENT_SKILLS_URL) で確かめる。
#
#   bash nix/tests/bootstrap-agent-skills.test.sh [<nix/scripts のパス>]
#
# ## 確かめること
#
#   - clone が無ければ ghq root の下へ clone し、~/.local/state/dotfiles/agent-skills-dir に場所を書き、claude・agy・codex の
#     置き場所へ実体展開する (@SKILL_DIR@ は clone の skill のパス・条件ブロックはエージェントごと・references も展開)。
#     metadata.pjp-targets に無いエージェントと、agy・codex の無効 skill (disabledSkills) には出さない
#   - dotfiles (DOTFILES_SKILLS_DIR) か agent-skills-private (agent-skills-private-dir) に同じ名前がある skill・
#     .claude-plugin/plugin.json を持つ skill は、どのエージェントにも出さず、stderr と setup のまとめ (DOTFILES_SETUP_WARNINGS) で知らせる。
#     ただし agent-skills-private の SKILL.md に metadata.pjp-public-export: true があれば (export-public の両持ち)、どのエージェントにも出さず、
#     ⚠ (stderr・まとめ) を出さずに stdout に 1 行知らせる (印が無ければ従来どおり ⚠)
#   - 2 回目は fetch して fast-forward し (clone の未追跡のファイルは数えない)、増えた skill を出し、clone から消えた skill を片付ける。記録に無いもの
#     (手で置いた skill) には触らない
#   - agy の置き場に入口 (pjp-pack-<pack>) がある pack の skill は、agy でだけ印を足して一覧から外し、入口の中に一覧に戻すための SKILL.md を
#     置く。clone から消えたら、入口の中のものも消す。配った後に、手で置いたものも入れた一覧の大きさを出し、上限に近ければ知らせる
#   - group.json で off のエージェントの置き場所 (~/.gemini・~/.codex) は作らない
#   - 置き先が空のディレクトリなら使い、記録に無い中身のある実体・別の symlink・Nix 管理 (store を指す SKILL.md) は飛ばして知らせる。
#     記録にある名前でも、Nix 管理になっていれば片付けない。手で張った clone への symlink は、出さない名前なら外す
#   - clone に skills/ が無い (agent-skills の main がまだ skill を持たない) ときは exit 0 で知らせ、前に出したものと記録を残す
#   - clone を取れない (取得元が無い) ときは exit 0 で知らせ、前に出したものを消さない。未 commit の変更・分岐した履歴は
#     取得を飛ばして知らせ、手元の clone のまま出す
#   - --dry-run は clone も配置も記録もせず、走るコマンドを見せるだけ (取得は HTTPS に読み替えて打つ)。--status は配ったものを出す
#   - --dir に相対パスを渡しても、控え (agent-skills-dir) には実体の絶対パスを書く
#   - --fetch-only (setup の --self-update が使う) は、clone が無ければ clone し、あれば fetch して fast-forward するだけで、配らず控えも
#     書かない。jq の無い PATH でも動く。未 commit の変更があれば進めずに知らせ (setup のまとめにも)、--dry-run なら clone しない。
#     --no-pull・--status とは組めない
#   - macOS の /bin/bash (3.2) でも動く書き方 (連想配列・mapfile・名前参照・大文字小文字変換を使わない)

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
scripts_arg=${1:-${here}/../scripts}
if [[ -d ${scripts_arg} ]]; then
  script="${scripts_arg}/bootstrap-agent-skills.sh"
  agent_render="${scripts_arg}/agent-render.sh"
else
  script="${scripts_arg}"
  agent_render="${here}/../scripts/agent-render.sh"
fi
# 試験の中で cd するので、絶対パスにする
script="$(cd -- "$(dirname -- "${script}")" && pwd -P)/$(basename -- "${script}")"
agent_render="$(cd -- "$(dirname -- "${agent_render}")" && pwd -P)/$(basename -- "${agent_render}")"

# script は clone の場所を実体のパスにそろえるので、TMPDIR が symlink でも比べられるよう実体のパスにする
work=$(cd -- "$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-agent-skills-test.XXXXXX")" && pwd -P)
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

export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.com GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.com
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null GIT_CONFIG_COUNT=0

# ghq root は HOME の下を返す偽物 (本物の ghq root へ clone しない)
fakebin="${work}/fake-bin"
mkdir -p "${fakebin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
if [[ ${1-} == root ]]; then
  printf '%s\n' "${HOME}/ghq-root"
  exit 0
fi
exit 1
EOF
} >"${fakebin}/ghq"
chmod +x "${fakebin}/ghq"

bare="${work}/remote.git"
author="${work}/author"
git init --quiet --bare "${bare}"
git -C "${bare}" symbolic-ref HEAD refs/heads/main
git clone --quiet "${bare}" "${author}" 2>/dev/null

# skill <名前> [<frontmatter に足す行>]: author に skill を足す (commit はしない)
skill() {
  mkdir -p "${author}/skills/$1"
  {
    printf -- '---\nname: %s\ndescription: %s\n' "$1" "$1"
    if [[ -n ${2-} ]]; then
      printf '%s\n' "$2"
    fi
    printf -- '---\n\n'
    printf 'path: @SKILL_DIR@/scripts/run.sh\n'
    printf '<!-- @agent: agy -->\nagy-body\n<!-- @else -->\nother-body\n<!-- @end -->\n'
  } >"${author}/skills/$1/SKILL.md"
}
push() {
  git -C "${author}" add -A
  git -C "${author}" commit --quiet -m "$1"
  git -C "${author}" push --quiet origin HEAD:main
}

skill pjp-alpha
mkdir -p "${author}/skills/pjp-alpha/references" "${author}/skills/pjp-alpha/scripts"
printf 'see @SKILL_DIR@/scripts/run.sh\n' >"${author}/skills/pjp-alpha/references/guide.md"
printf '#!/bin/sh\n' >"${author}/skills/pjp-alpha/scripts/run.sh"
skill pjp-claude-only $'metadata:\n  pjp-targets: claude'
skill pjp-clash-dot
skill pjp-clash-priv
skill pjp-dual
skill pjp-mod
mkdir -p "${author}/skills/pjp-mod/.claude-plugin"
printf '{"name":"pjp-mod"}\n' >"${author}/skills/pjp-mod/.claude-plugin/plugin.json"
skill pjp-disabled
printf 'readme\n' >"${author}/skills/README.md"
push first

# dotfiles と agent-skills-private の偽物 (名前の衝突だけを見る)
dot_skills="${work}/dotfiles-skills"
mkdir -p "${dot_skills}/pjp-clash-dot"
private="${work}/agent-skills-private"
mkdir -p "${private}/skills/pjp-clash-priv" "${private}/skills/pjp-dual"
# 印 (pjp-public-export) の無い同じ名前と、印のある同じ名前 (export-public で public な写しを作る両持ち)
printf -- '---\nname: pjp-clash-priv\ndescription: p\nmetadata:\n  pjp-pack: lang\n---\n' >"${private}/skills/pjp-clash-priv/SKILL.md"
printf -- '---\nname: pjp-dual\ndescription: p\nmetadata:\n  pjp-public-export: true\n---\n' >"${private}/skills/pjp-dual/SKILL.md"

# setup_home <HOME> [<group.json の tools の中身>]: 状態ファイルを置く
setup_home() {
  local h=$1 tools=${2:-'"claude":true,"agy":true,"codex":true,"privateSkills":true'}
  mkdir -p "${h}/.local/state/dotfiles"
  printf '{"group":"all","tools":{%s}}\n' "${tools}" >"${h}/.local/state/dotfiles/group.json"
  printf '{"version":1,"disabledSkills":["pjp-t3-hub","pjp-disabled"]}\n' >"${h}/.local/state/dotfiles/agy-skills.json"
  printf '{"version":1,"disabledSkills":["pjp-t3-hub"]}\n' >"${h}/.local/state/dotfiles/codex-skills.json"
  printf '%s\n' "${private}" >"${h}/.local/state/dotfiles/agent-skills-private-dir"
}

# run <HOME> [<引数>…]: 取得元は bare (AGENT_SKILLS_URL で上書きできる)
run() {
  local h=$1
  shift
  env HOME="${h}" PATH="${RUN_PATH:-${fakebin}:${PATH}}" AGENT_RENDER_SH="${agent_render}" DOTFILES_SKILLS_DIR="${dot_skills}" \
    AGENT_SKILLS_URL="${AGENT_SKILLS_URL_TEST:-${bare}}" NIX_STORE_DIR="${work}/store" \
    DOTFILES_SETUP_WARNINGS="${h}/warnings" \
    "${BASH}" "${script}" "$@" >"${h}/out" 2>"${h}/err"
  echo $? >"${h}/rc"
}

rc() { cat "$1/rc"; }
detail() { printf 'rc=%s\nout=%s\nerr=%s' "$(cat "$1/rc")" "$(cat "$1/out")" "$(cat "$1/err")"; }
record_has() { jq -e --arg n "$3" '.skills | index($n) != null' "$1/.local/state/dotfiles/$2-agent-skills.deployed.json" >/dev/null 2>&1; }

echo "== bootstrap-agent-skills.sh: ${script}"

# 1. 初回: clone して 3 エージェントへ実体展開し、衝突・plugin・無効・対象外は出さない
h="${work}/t1"
setup_home "${h}"
run "${h}"
clone="${h}/ghq-root/github.com/pollenjp/agent-skills"
c="${h}/.claude/skills"
g="${h}/.gemini/config/skills"
x="${h}/.codex/skills"
if [[ $(rc "${h}") == 0 && -d ${clone}/.git ]] \
  && [[ $(cat "${h}/.local/state/dotfiles/agent-skills-dir") == "${clone}" ]] \
  && [[ -f ${c}/pjp-alpha/SKILL.md && ! -L ${c}/pjp-alpha ]] \
  && grep -qF "path: ${clone}/skills/pjp-alpha/scripts/run.sh" "${c}/pjp-alpha/SKILL.md" \
  && grep -qxF 'other-body' "${c}/pjp-alpha/SKILL.md" \
  && grep -qF "see ${clone}/skills/pjp-alpha/scripts/run.sh" "${c}/pjp-alpha/references/guide.md" \
  && [[ ! -e ${c}/pjp-alpha/scripts ]] \
  && grep -qxF 'agy-body' "${g}/pjp-alpha/SKILL.md" \
  && grep -qxF 'other-body' "${x}/pjp-alpha/SKILL.md" \
  && [[ -f ${c}/pjp-claude-only/SKILL.md && ! -e ${g}/pjp-claude-only && ! -e ${x}/pjp-claude-only ]] \
  && [[ ! -e ${g}/pjp-disabled && -f ${x}/pjp-disabled/SKILL.md && -f ${c}/pjp-disabled/SKILL.md ]] \
  && [[ ! -e ${c}/README.md ]] \
  && record_has "${h}" claude pjp-alpha && record_has "${h}" agy pjp-alpha && ! record_has "${h}" agy pjp-claude-only; then
  ok "clone して 3 エージェントへ実体展開する (@SKILL_DIR@・条件ブロック・references・pjp-targets・無効 skill)"
else
  ng "初回の配置" "$(detail "${h}")"
fi
if [[ ! -e ${c}/pjp-clash-dot && ! -e ${g}/pjp-clash-dot && ! -e ${x}/pjp-clash-dot ]] \
  && [[ ! -e ${c}/pjp-clash-priv && ! -e ${g}/pjp-clash-priv && ! -e ${x}/pjp-clash-priv ]] \
  && [[ ! -e ${c}/pjp-mod && ! -e ${g}/pjp-mod && ! -e ${x}/pjp-mod ]] \
  && grep -qF '!! skills/pjp-clash-dot: dotfiles にも同じ名前の skill がある' "${h}/err" \
  && grep -qF '!! skills/pjp-clash-priv: agent-skills-private にも同じ名前の skill がある' "${h}/err" \
  && grep -qF '!! skills/pjp-mod: .claude-plugin/plugin.json がある' "${h}/err" \
  && grep -qF 'skills/pjp-clash-dot: dotfiles にも同じ名前の skill がある' "${h}/warnings" \
  && grep -qF 'skills/pjp-clash-priv: agent-skills-private にも' "${h}/warnings"; then
  ok "dotfiles・private と同じ名前の skill と mod を兼ねる skill は出さず、stderr と setup のまとめで知らせる"
else
  ng "衝突と plugin" "$(detail "${h}")"
fi
if [[ ! -e ${c}/pjp-dual && ! -e ${g}/pjp-dual && ! -e ${x}/pjp-dual ]] \
  && ! grep -qF 'pjp-dual' "${h}/err" \
  && ! grep -qF 'pjp-dual' "${h}/warnings" \
  && grep -qF 'skills/pjp-dual: agent-skills-private の正本 (metadata.pjp-public-export: true) を配るので' "${h}/out"; then
  ok "private の正本に pjp-public-export: true があれば、同じ名前でも出さず、⚠ を出さずに 1 行知らせる"
else
  ng "pjp-public-export の両持ち" "$(detail "${h}")"
fi

# 2. 2 回目: fetch して進め、増えた skill を出し、消えた skill を片付ける。手で置いた skill には触らない
mkdir -p "${c}/user-custom"
printf 'mine\n' >"${c}/user-custom/SKILL.md"
printf 'scratch\n' >"${clone}/untracked.txt"
skill pjp-beta
skill pjp-gamma
git -C "${author}" rm --quiet -r skills/pjp-claude-only
push second
run "${h}"
if [[ $(rc "${h}") == 0 && $(git -C "${clone}" rev-parse HEAD) == $(git -C "${bare}" rev-parse HEAD) ]] \
  && [[ -f ${c}/pjp-beta/SKILL.md && -f ${g}/pjp-beta/SKILL.md && -f ${x}/pjp-beta/SKILL.md ]] \
  && [[ ! -e ${c}/pjp-claude-only ]] && ! record_has "${h}" claude pjp-claude-only \
  && [[ $(cat "${c}/user-custom/SKILL.md") == mine ]]; then
  ok "2 回目は fetch して進め、増えた skill を出し、消えた skill だけを片付ける"
else
  ng "2 回目" "$(detail "${h}")"
fi

# 2b. 話題ごとの skill: agy の置き場に入口がある pack の skill は、agy の一覧から外す
mkdir -p "${g}/pjp-pack-hc"
printf -- '---\nname: pjp-pack-hc\ndescription: e\n---\n' >"${g}/pjp-pack-hc/SKILL.md"
skill pjp-topic $'metadata:\n  pjp-pack: repo hc'
push topic
run "${h}"
listed="${g}/pjp-pack-hc/.agents/skills/pjp-topic"
if grep -q '^disable-model-invocation: true # ' "${g}/pjp-topic/SKILL.md" && [[ -f ${listed}/SKILL.md ]] \
  && ! grep -q '^disable-model-invocation' "${c}/pjp-topic/SKILL.md" "${x}/pjp-topic/SKILL.md"; then
  ok "入口のある pack の skill は、agy の一覧からだけ外し、入口の中に一覧に戻すための SKILL.md を置く"
else
  ng "話題ごとの skill" "$(detail "${h}")"
fi
mkdir -p "${g}/big-hand"
printf -- '---\nname: big-hand\ndescription: %s\n---\n' "$(printf 'x%.0s' {1..50000})" >"${g}/big-hand/SKILL.md"
run "${h}"
near="agy の skill の一覧が .* token で、上限 20000 に近い"
if grep -q '^  agy の skill の一覧: [0-9]* 本・[0-9]* token' "${h}/out" && grep -q "${near}.*big-hand" "${h}/err"; then
  ok "agy に配った後の一覧の大きさを出し、上限に近ければ知らせる"
else
  ng "一覧の大きさ" "$(detail "${h}")"
fi
rm -rf "${g}/big-hand" "${author}/skills/pjp-topic"
push untopic
run "${h}"
if [[ ! -e ${g}/pjp-topic && ! -e ${listed} && -f ${g}/pjp-pack-hc/SKILL.md ]]; then
  ok "clone から消えた話題ごとの skill は、入口の中のものも消す"
else
  ng "話題ごとの skill の掃除" "$(detail "${h}")"
fi

# 3. off のエージェントの置き場所は作らない
h="${work}/t3"
setup_home "${h}" '"claude":true,"agy":false,"codex":false,"privateSkills":false'
run "${h}" --dir "${clone}" --no-pull
if [[ $(rc "${h}") == 0 && -f ${h}/.claude/skills/pjp-alpha/SKILL.md ]] \
  && [[ ! -e ${h}/.gemini && ! -e ${h}/.codex ]] \
  && [[ ! -e ${h}/.local/state/dotfiles/agy-agent-skills.deployed.json ]] \
  && [[ -f ${h}/.claude/skills/pjp-clash-priv/SKILL.md ]]; then
  ok "off のエージェントの置き場所は作らない (privateSkills が off なら private との衝突は見ない)"
else
  ng "off のエージェント" "$(detail "${h}")"
fi

# 4. 置き先: 空のディレクトリは使い、中身のある実体・別の symlink・Nix 管理は飛ばす。Nix 管理は記録にあっても片付けない
h="${work}/t4"
setup_home "${h}"
c="${h}/.claude/skills"
x="${h}/.codex/skills"
mkdir -p "${c}/pjp-alpha" "${c}/pjp-beta" "${x}/pjp-alpha" "${x}/pjp-old" "${work}/store/aaaa-skill" "${work}/elsewhere"
printf 'hand\n' >"${c}/pjp-beta/SKILL.md"
ln -s "${work}/elsewhere" "${c}/pjp-gamma"
printf 'nix\n' >"${work}/store/aaaa-skill/SKILL.md"
ln -s "${work}/store/aaaa-skill/SKILL.md" "${x}/pjp-alpha/SKILL.md"
ln -s "${work}/store/aaaa-skill/SKILL.md" "${x}/pjp-old/SKILL.md"
printf '{"version":1,"skills":["pjp-old"]}\n' >"${h}/.local/state/dotfiles/codex-agent-skills.deployed.json"
ln -s "${clone}/skills/pjp-gone" "${c}/pjp-gone"
run "${h}" --dir "${clone}" --no-pull
if [[ $(rc "${h}") == 0 && -f ${c}/pjp-alpha/SKILL.md ]] && grep -qxF 'other-body' "${c}/pjp-alpha/SKILL.md" \
  && [[ ! -L ${c}/pjp-gone && ! -e ${c}/pjp-gone ]] \
  && [[ $(cat "${c}/pjp-beta/SKILL.md") == hand && $(readlink "${c}/pjp-gamma") == "${work}/elsewhere" ]] \
  && [[ -L ${x}/pjp-alpha/SKILL.md && -L ${x}/pjp-old/SKILL.md ]] \
  && grep -qF 'claude: skills/pjp-beta: 実体が既にあります' "${h}/err" \
  && grep -qF 'claude: skills/pjp-gamma: 別の symlink が既にあります' "${h}/err" \
  && grep -qF 'codex: skills/pjp-alpha: Nix 管理のものと名前が衝突しています' "${h}/err" \
  && ! record_has "${h}" claude pjp-beta && ! record_has "${h}" codex pjp-old; then
  ok "空のディレクトリは使い、手で置いた実体・別の symlink・Nix 管理は飛ばして知らせ、Nix 管理は片付けず、clone への切れた symlink は外す"
else
  ng "置き先の扱い" "$(detail "${h}")"
fi

# 5. 取れないとき
# 5a. 取得元が無い: exit 0 で知らせ、前に出したものは消さない
h="${work}/t5a"
setup_home "${h}"
mkdir -p "${h}/.claude/skills/pjp-alpha"
printf 'old\n' >"${h}/.claude/skills/pjp-alpha/SKILL.md"
printf '{"version":1,"skills":["pjp-alpha"]}\n' >"${h}/.local/state/dotfiles/claude-agent-skills.deployed.json"
AGENT_SKILLS_URL_TEST="${work}/no-such-remote.git" run "${h}"
if [[ $(rc "${h}") == 0 ]] && grep -qF 'clone に失敗しました' "${h}/err" \
  && grep -qF 'agent-skills を取得できていません' "${h}/err" \
  && [[ $(cat "${h}/.claude/skills/pjp-alpha/SKILL.md") == old ]] && record_has "${h}" claude pjp-alpha \
  && [[ ! -e ${h}/.local/state/dotfiles/agent-skills-dir ]]; then
  ok "取得元が無ければ exit 0 で知らせ、前に出したものと記録を残す"
else
  ng "取得元が無い" "$(detail "${h}")"
fi

# 5b. 未 commit の変更・分岐した履歴: 取得を飛ばして知らせ、手元の clone のまま出す
dirty="${work}/dirty"
git clone --quiet "${bare}" "${dirty}" 2>/dev/null
printf 'edited\n' >>"${dirty}/skills/pjp-alpha/SKILL.md"
h="${work}/t5b"
setup_home "${h}"
run "${h}" --dir "${dirty}"
if [[ $(rc "${h}") == 0 ]] && grep -qF '未コミットの変更があるので pull を飛ばします' "${h}/err" \
  && grep -qxF 'edited' "${h}/.claude/skills/pjp-alpha/SKILL.md"; then
  ok "未 commit の変更があれば取得を飛ばして知らせ、手元の clone のまま出す"
else
  ng "未 commit の変更" "$(detail "${h}")"
fi
git -C "${dirty}" commit --quiet -am local
skill pjp-delta
push third
run "${h}" --dir "${dirty}"
if [[ $(rc "${h}") == 0 ]] && grep -qF 'fast-forward できません' "${h}/err" \
  && [[ ! -e ${h}/.claude/skills/pjp-delta ]] && [[ -f ${h}/.claude/skills/pjp-alpha/SKILL.md ]]; then
  ok "履歴が分岐していれば fast-forward せずに知らせ、手元の clone のまま出す"
else
  ng "分岐" "$(detail "${h}")"
fi

# 5b-2. 描けない skill (条件の名前を知らない古い render で流したときと同じ誤り): 知らせて、前に配ったものと記録を残す
before=$(cat "${h}/.claude/skills/pjp-alpha/SKILL.md" "${h}/.codex/skills/pjp-alpha/SKILL.md")
printf '<!-- @host: unknownCondition -->\nx\n<!-- @end -->\n' >>"${dirty}/skills/pjp-alpha/SKILL.md"
run "${h}" --dir "${dirty}"
if [[ $(rc "${h}") == 0 && $(cat "${h}/.claude/skills/pjp-alpha/SKILL.md" "${h}/.codex/skills/pjp-alpha/SKILL.md") == "${before}" ]] \
  && grep -qF 'claude: skills/pjp-alpha: ビルド展開に失敗しました' "${h}/err" \
  && record_has "${h}" claude pjp-alpha && record_has "${h}" codex pjp-alpha; then
  ok "描けなかった skill は知らせて、前に配ったものと記録を残す"
else
  ng "描けない skill" "$(detail "${h}")"
fi

# 5c. clone に skills/ が無い: exit 0 で知らせ、前に出したものと記録を残す
noskills="${work}/noskills"
git init --quiet "${noskills}"
printf 'readme\n' >"${noskills}/README.md"
git -C "${noskills}" add -A
git -C "${noskills}" commit --quiet -m readme
h="${work}/t5c"
setup_home "${h}"
mkdir -p "${h}/.claude/skills/pjp-alpha"
printf 'old\n' >"${h}/.claude/skills/pjp-alpha/SKILL.md"
printf '{"version":1,"skills":["pjp-alpha"]}\n' >"${h}/.local/state/dotfiles/claude-agent-skills.deployed.json"
run "${h}" --dir "${noskills}" --no-pull
if [[ $(rc "${h}") == 0 ]] && grep -qF 'agent-skills の clone に skills/ がありません' "${h}/err" \
  && grep -qF 'skills/ がありません' "${h}/warnings" \
  && [[ $(cat "${h}/.claude/skills/pjp-alpha/SKILL.md") == old ]] && record_has "${h}" claude pjp-alpha; then
  ok "clone に skills/ が無ければ exit 0 で知らせ、前に出したものと記録を残す"
else
  ng "skills/ が無い clone" "$(detail "${h}")"
fi

# 6. --dry-run と --status
h="${work}/t6"
setup_home "${h}"
run "${h}" --dry-run
if [[ $(rc "${h}") == 0 ]] && grep -qF "+ git clone ${bare} ${h}/ghq-root/github.com/pollenjp/agent-skills" "${h}/out" \
  && [[ ! -e ${h}/ghq-root && ! -e ${h}/.claude ]]; then
  ok "--dry-run は clone せず、走るコマンドを見せるだけ"
else
  ng "--dry-run (clone 前)" "$(detail "${h}")"
fi
run "${h}" --dry-run --dir "${clone}"
if [[ $(rc "${h}") == 0 ]] && grep -qF "build-skill --agent claude --src ${clone}/skills/pjp-alpha" "${h}/out" \
  && grep -qF "+ git -c url.https://github.com/.insteadOf=git@github.com: -c url.https://github.com/.insteadOf=ssh://git@github.com/ -C ${clone} fetch" "${h}/out" \
  && [[ ! -e ${h}/.claude && ! -e ${h}/.local/state/dotfiles/agent-skills-dir ]] \
  && [[ ! -e ${h}/.local/state/dotfiles/claude-agent-skills.deployed.json ]]; then
  ok "--dry-run は配置も記録もせず、走るコマンド (HTTPS に読み替えた取得) を見せるだけ"
else
  ng "--dry-run (clone 後)" "$(detail "${h}")"
fi
h="${work}/t1"
run "${h}" --status
if [[ $(rc "${h}") == 0 ]] && grep -qxF '  pjp-beta' "${h}/out" && grep -qF '==> codex' "${h}/out"; then
  ok "--status は配ったものを出す"
else
  ng "--status" "$(detail "${h}")"
fi

# 7. --dir の相対パスは、控えに実体の絶対パスで書く
h="${work}/t7"
setup_home "${h}"
(cd "${work}/t1" && run "${h}" --dir "ghq-root/github.com/pollenjp/agent-skills/" --no-pull)
if [[ $(rc "${h}") == 0 && $(cat "${h}/.local/state/dotfiles/agent-skills-dir") == "$(cd "${clone}" && pwd -P)" ]]; then
  ok "--dir の相対パスは、控えに実体の絶対パスで書く"
else
  ng "--dir の相対パス" "$(detail "${h}") state=$(cat "${h}/.local/state/dotfiles/agent-skills-dir" 2>&1)"
fi

# 9. --fetch-only: clone か fetch と fast-forward だけで、配らず控えも書かない。jq の無い PATH でも動く
nojq="${work}/nojq-bin"
mkdir -p "${nojq}"
ln -s "${fakebin}/ghq" "${nojq}/ghq"
for cmd in git dirname basename mkdir ls cat head; do
  ln -s "$(command -v "${cmd}")" "${nojq}/${cmd}"
done
h="${work}/t9"
setup_home "${h}"
fclone="${h}/ghq-root/github.com/pollenjp/agent-skills"
RUN_PATH="${nojq}" run "${h}" --fetch-only
if [[ $(rc "${h}") == 0 && -d ${fclone}/.git && -f ${fclone}/skills/pjp-alpha/SKILL.md ]] \
  && [[ ! -e ${h}/.claude && ! -e ${h}/.gemini && ! -e ${h}/.codex ]] \
  && [[ ! -e ${h}/.local/state/dotfiles/agent-skills-dir ]] \
  && grep -qF 'clone を最新にしました' "${h}/out" && ! grep -qF '!!' "${h}/err"; then
  ok "--fetch-only は clone が無ければ clone するだけで、配らず控えも書かない (jq が無くても動く)"
else
  ng "--fetch-only (clone)" "$(detail "${h}")"
fi
skill pjp-epsilon
push fourth
RUN_PATH="${nojq}" run "${h}" --fetch-only
if [[ $(rc "${h}") == 0 && -f ${fclone}/skills/pjp-epsilon/SKILL.md && ! -e ${h}/.claude ]] \
  && [[ $(git -C "${fclone}" rev-parse HEAD) == $(git -C "${bare}" rev-parse main) ]]; then
  ok "--fetch-only は clone があれば fetch して fast-forward するだけで、配らない"
else
  ng "--fetch-only (fast-forward)" "$(detail "${h}")"
fi
printf 'edited\n' >>"${fclone}/skills/pjp-alpha/SKILL.md"
before=$(git -C "${fclone}" rev-parse HEAD)
skill pjp-zeta
push fifth
RUN_PATH="${nojq}" run "${h}" --fetch-only
if [[ $(rc "${h}") == 0 && $(git -C "${fclone}" rev-parse HEAD) == "${before}" ]] \
  && grep -qF '未コミットの変更があるので pull を飛ばします' "${h}/err" \
  && grep -qF '未コミットの変更があるので pull を飛ばします' "${h}/warnings" \
  && ! grep -qF 'clone を最新にしました' "${h}/out"; then
  ok "--fetch-only は未 commit の変更があれば進めずに知らせ、setup のまとめにも残す"
else
  ng "--fetch-only (未 commit の変更)" "$(detail "${h}")"
fi
h="${work}/t9b"
setup_home "${h}"
RUN_PATH="${nojq}" run "${h}" --fetch-only --dry-run
if [[ $(rc "${h}") == 0 ]] && grep -qF "+ git clone ${bare} ${h}/ghq-root/github.com/pollenjp/agent-skills" "${h}/out" \
  && [[ ! -e ${h}/ghq-root ]] && ! grep -qF 'clone を最新にしました' "${h}/out"; then
  ok "--fetch-only --dry-run は clone せず、走るコマンドを見せるだけ"
else
  ng "--fetch-only --dry-run" "$(detail "${h}")"
fi
run "${h}" --fetch-only --no-pull
if [[ $(rc "${h}") == 1 ]] && grep -qF -- '--fetch-only は --no-pull・--status と一緒に使えません' "${h}/err"; then
  ok "--fetch-only は --no-pull と組めない"
else
  ng "--fetch-only --no-pull" "$(detail "${h}")"
fi

# 8. macOS の /bin/bash (3.2) 互換チェック
if bad=$(grep -nE 'declare -A|local -A|typeset -A|mapfile|readarray|declare -n|local -n|\$\{[^}]*(,,|\^\^)\}' "${script}" \
  | grep -vE '^[0-9]+:[[:space:]]*#'); then
  ng "macOS の /bin/bash (3.2) で動かない書き方がある" "${bad}"
else
  ok "連想配列・mapfile・名前参照・大文字小文字の変換を使わない (macOS の /bin/bash 3.2 でも動く)"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
