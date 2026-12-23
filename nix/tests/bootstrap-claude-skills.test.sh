#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-claude-skills.sh の取得・3 agent 向け実体展開・plugin 例外 symlink・rules 展開・土台 skill・
# 新旧 state ファイル 2 本書きを、使い捨ての HOME と手元の bare repo で確かめる。
#
#   bash nix/tests/bootstrap-claude-skills.test.sh [<nix/scripts のパス>]
#
# ## 確かめること
#
#   - gitViaGh のマシンでない (状態ファイルが無い) なら、gh があっても使わずに git (ssh) で取得して進め、
#     増えた skill を ~/.claude/skills/ へ実体展開する (@SKILL_DIR@ 展開)。agent-skills-private-dir と claude-skills-dir の両方を書く
#   - .claude-plugin/plugin.json を持つ skill だけは Claude Code plugin 例外としてディレクトリ symlink を張る
#   - gitViaGh のマシン (~/.local/state/dotfiles/git-via-gh.json の enable が true) では、gh の資格情報 (git gh) で取得して進める
#   - git gh で取れなければ ssh (git) で取り直し、setup の最後のまとめにも警告を残す
#   - 履歴が分岐していたら fast-forward できない警告を出し、ssh で取り直さない。手元の clone のまま配置する
#   - --dry-run では取得も merge もせず、走るコマンド (git_github -C <dir> fetch) を見せるだけ
#   - rules/ の rule を展開して ~/.claude/rules/ へ実体出力し (README.md は出さない)、repo から消えたら削除する
#   - 公開の土台の skill (claude-base-skills.tsv): clone に同名があればそちらを実体展開 (旧土台 symlink も安全に置換)、
#     無ければ土台を実体展開。表から外れた管理対象は掃除し、未管理の実体・別 symlink は保護して警告する
#   - clone を取れないときは、clone へのリンクを土台へ張り替えない
#   - --fetch-only (setup の --self-update が使う) は、clone があれば取得して fast-forward するだけで、配らず控えも書かない。
#     clone が無ければ clone せずに 0 で終わる (private な skill を使わないホスト)。未 commit の変更があれば進めずに知らせる
#   - macOS の /bin/bash (3.2) でも動く書き方 (連想配列・mapfile・名前参照・大文字小文字変換を使わない)

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
scripts_arg=${1:-${here}/../scripts}
if [[ -d ${scripts_arg} ]]; then
  script="${scripts_arg}/bootstrap-claude-skills.sh"
  agent_render="${scripts_arg}/agent-render.sh"
else
  script="${scripts_arg}"
  agent_render="${here}/../scripts/agent-render.sh"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-claude-skills-test.XXXXXX")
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

fakebin="${work}/fake-bin"
mkdir -p "${fakebin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
if [[ ${1-} == auth && ${2-} == token ]]; then
  exit "${FAKE_GH_AUTH_RC:-0}"
fi
exit 0
EOF
} >"${fakebin}/gh"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
printf '%s\n' "$*" >>"${GITGH_LOG}"
if [[ ${FAKE_GITGH_FAIL-} == 1 ]]; then
  echo "git-gh (偽物): gh の資格情報で通れませんでした" >&2
  exit 128
fi
exec git "$@"
EOF
} >"${fakebin}/git-gh"
chmod +x "${fakebin}/gh" "${fakebin}/git-gh"

bare="${work}/remote.git"
clone="${work}/claude-skills"
git init --quiet --bare "${bare}"
git -C "${bare}" symbolic-ref HEAD refs/heads/main
git clone --quiet "${bare}" "${work}/author" 2>/dev/null
mkdir -p "${work}/author/skills/a" "${work}/author/skills/pjp-plugin/.claude-plugin"
printf -- '---\nname: a\ndescription: a\n---\n\npath: @SKILL_DIR@/scripts/a.sh\n' >"${work}/author/skills/a/SKILL.md"
printf -- '---\nname: pjp-plugin\ndescription: plugin\n---\n' >"${work}/author/skills/pjp-plugin/SKILL.md"
printf '{"name":"pjp-plugin"}\n' >"${work}/author/skills/pjp-plugin/.claude-plugin/plugin.json"
git -C "${work}/author" add -A
git -C "${work}/author" commit --quiet -m a
git -C "${work}/author" push --quiet origin HEAD:main
git clone --quiet "${bare}" "${clone}"

remote_skill() {
  mkdir -p "${work}/author/skills/$1"
  printf -- '---\nname: %s\ndescription: %s\n---\n\n@SKILL_DIR@\n' "$1" "$1" >"${work}/author/skills/$1/SKILL.md"
  git -C "${work}/author" add -A
  git -C "${work}/author" commit --quiet -m "$1"
  git -C "${work}/author" push --quiet origin HEAD:main
}

run() {
  local h=$1
  shift
  mkdir -p "${h}"
  if [[ -n ${VIA_GH-} ]]; then
    mkdir -p "${h}/.local/state/dotfiles"
    printf '%s\n' "${VIA_GH}" >"${h}/.local/state/dotfiles/git-via-gh.json"
  fi
  env HOME="${h}" PATH="${fakebin}:${PATH}" GITGH_LOG="${h}/gitgh.log" AGENT_RENDER_SH="${agent_render}" \
    "${BASH}" "${script}" --dir "${clone}" "$@" >"${h}/out" 2>"${h}/err"
  echo $? >"${h}/rc"
}

rc() { cat "$1/rc"; }
detail() { printf 'rc=%s\nout=%s\nerr=%s' "$(cat "$1/rc")" "$(cat "$1/out")" "$(cat "$1/err")"; }
head_of() { git -C "$1" rev-parse HEAD; }

echo "== bootstrap-claude-skills.sh: ${script}"

# 1. gitViaGh でない: git (ssh) で取得して進め、通常 skill は実体展開・plugin は symlink・state は agent-skills-private-dir のみ
remote_skill b
h="${work}/t1"
mkdir -p "${h}/.local/state/dotfiles"
printf '/old/claude-skills\n' >"${h}/.local/state/dotfiles/claude-skills-dir"
printf '/old/agy-skills\n' >"${h}/.local/state/dotfiles/agy-skills-dir"
printf '/old/codex-skills\n' >"${h}/.local/state/dotfiles/codex-skills-dir"
run "${h}"
if [[ $(rc "${h}") == 0 && $(head_of "${clone}") == $(head_of "${bare}") ]] \
  && [[ -f ${h}/.claude/skills/b/SKILL.md && ! -L ${h}/.claude/skills/b ]] \
  && grep -qF "${clone}/skills/b" "${h}/.claude/skills/b/SKILL.md" \
  && [[ $(readlink "${h}/.claude/skills/pjp-plugin" 2>/dev/null) == "${clone}/skills/pjp-plugin" ]] \
  && [[ $(cat "${h}/.local/state/dotfiles/agent-skills-private-dir") == "${clone}" ]] \
  && [[ ! -e ${h}/.local/state/dotfiles/claude-skills-dir ]] \
  && [[ ! -e ${h}/.local/state/dotfiles/agy-skills-dir ]] \
  && [[ ! -e ${h}/.local/state/dotfiles/codex-skills-dir ]] \
  && [[ ! -e ${h}/gitgh.log ]]; then
  ok "gitViaGh でなければ ssh で取得し、通常 skill は実体展開・plugin は symlink・state は agent-skills-private-dir のみ (旧 3 ファイル削除)"
else
  ng "gitViaGh でない" "$(detail "${h}")"
fi

# 1b. privateSkills = true かつ claude = false のホスト: clone 取得と agent-skills-private-dir 書き出しは行い、~/.claude/ は作らない
h="${work}/t1b"
mkdir -p "${h}/.local/state/dotfiles"
printf '{"group":"minimum","tools":{"agy":true,"claude":false,"privateSkills":true},"version":2}\n' \
  >"${h}/.local/state/dotfiles/group.json"
printf '/old/claude-skills\n' >"${h}/.local/state/dotfiles/claude-skills-dir"
run "${h}"
if [[ $(rc "${h}") == 0 && $(cat "${h}/.local/state/dotfiles/agent-skills-private-dir") == "${clone}" ]] \
  && [[ ! -e ${h}/.local/state/dotfiles/claude-skills-dir ]] \
  && [[ ! -e ${h}/.claude ]]; then
  ok "claude = false のホストでも clone 取得・agent-skills-private-dir 書き出し・旧 state 削除を行い、~/.claude/ への展開はスキップする"
else
  ng "claude = false のホスト" "$(detail "${h}")"
fi

# 2. gitViaGh のマシン: gh の資格情報 (git gh) で取得して進める
remote_skill c
h="${work}/t2"
VIA_GH='{"enable":true}' run "${h}"
if [[ $(rc "${h}") == 0 && $(head_of "${clone}") == $(head_of "${bare}") ]] \
  && grep -q 'gh の資格情報 (HTTPS) で取りました。' "${h}/out" && grep -q 'fetch' "${h}/gitgh.log" 2>/dev/null \
  && [[ -f ${h}/.claude/skills/c/SKILL.md && ! -L ${h}/.claude/skills/c ]]; then
  ok "gitViaGh のマシンでは gh の資格情報 (git gh) で取得して進める"
else
  ng "gh で取得" "$(detail "${h}")"
fi

# 3. git gh で取れなければ ssh で取り直し、まとめにも警告を残す
remote_skill d
h="${work}/t3"
VIA_GH='{"enable":true}' FAKE_GITGH_FAIL=1 DOTFILES_SETUP_WARNINGS="${work}/t3-warnings" run "${h}"
if [[ $(rc "${h}") == 0 && $(head_of "${clone}") == $(head_of "${bare}") ]] && grep -q '取り直します' "${h}/out" \
  && [[ $(head -n 1 "${work}/t3-warnings" 2>/dev/null) == 'gh の資格情報では取れず、ssh (ssh-agent) で取りました。' ]]; then
  ok "git gh で取れなければ ssh で取り直し、まとめにも警告を残す"
else
  ng "gh で落ちて ssh で取る" "$(detail "${h}")"$'\n'"warnings=$(cat "${work}/t3-warnings" 2>/dev/null)"
fi

# 4. 履歴の分岐: fast-forward できない警告を出し、手元の clone のまま配置する
mkdir -p "${clone}/skills/local"
printf -- '---\nname: local\ndescription: local\n---\n' >"${clone}/skills/local/SKILL.md"
git -C "${clone}" add -A
git -C "${clone}" commit --quiet -m local
local_head=$(head_of "${clone}")
remote_skill e
h="${work}/t4"
VIA_GH='{"enable":true}' run "${h}"
if [[ $(rc "${h}") == 0 && $(head_of "${clone}") == "${local_head}" ]] \
  && grep -q 'fast-forward できません' "${h}/err" && grep -q '更新できていません' "${h}/err" \
  && ! grep -q '取り直します' "${h}/out" && [[ -f ${h}/.claude/skills/local/SKILL.md ]]; then
  ok "履歴が分岐していたら fast-forward できない警告を出し、ssh で取り直さず、手元の clone で配置する"
else
  ng "履歴の分岐" "$(detail "${h}")"
fi

# 5. --dry-run
h="${work}/t5"
VIA_GH='{"enable":true}' run "${h}" --dry-run
if [[ $(rc "${h}") == 0 && $(head_of "${clone}") == "${local_head}" && ! -e ${h}/gitgh.log ]] \
  && grep -qF "+ git_github -C ${clone} fetch" "${h}/out"; then
  ok "--dry-run では取得も merge もせず、git_github -C <dir> fetch を見せるだけ"
else
  ng "--dry-run" "$(detail "${h}")"
fi

# 6. rules/ の展開実体出力と掃除
rbare="${work}/rules-remote.git"
rclone="${work}/rules-skills"
git init --quiet --bare "${rbare}"
git -C "${rbare}" symbolic-ref HEAD refs/heads/main
git clone --quiet "${rbare}" "${work}/rules-author" 2>/dev/null
mkdir -p "${work}/rules-author/rules"
cat >"${work}/rules-author/rules/pjp-rust.md" <<'EOF'
---
paths:
  - "**/*.rs"
---
# rust
<!-- @agent: claude -->
claude-only-rule
<!-- @else -->
other-rule
<!-- @end -->
EOF
printf '# rules\n' >"${work}/rules-author/rules/README.md"
git -C "${work}/rules-author" add -A
git -C "${work}/rules-author" commit --quiet -m rules
git -C "${work}/rules-author" push --quiet origin HEAD:main
git clone --quiet "${rbare}" "${rclone}"
h="${work}/t6"
mkdir -p "${h}"
env HOME="${h}" PATH="${fakebin}:${PATH}" GITGH_LOG="${h}/gitgh.log" AGENT_RENDER_SH="${agent_render}" \
  "${BASH}" "${script}" --dir "${rclone}" >"${h}/out" 2>"${h}/err"
echo $? >"${h}/rc"
if [[ $(rc "${h}") == 0 && -f ${h}/.claude/rules/pjp-rust.md && ! -L ${h}/.claude/rules/pjp-rust.md ]] \
  && grep -qF 'claude-only-rule' "${h}/.claude/rules/pjp-rust.md" \
  && ! grep -qF 'other-rule' "${h}/.claude/rules/pjp-rust.md" \
  && [[ ! -e ${h}/.claude/rules/README.md ]]; then
  ok "rules/ の rule を展開して ~/.claude/rules/ へ実体出力し、README.md は出さない"
else
  ng "rules/ の rule 展開" "$(detail "${h}")"$'\n'"rules=$(ls -la "${h}/.claude/rules" 2>&1)"
fi
git -C "${work}/rules-author" rm --quiet rules/pjp-rust.md
git -C "${work}/rules-author" commit --quiet -m 'drop rust'
git -C "${work}/rules-author" push --quiet origin HEAD:main
env HOME="${h}" PATH="${fakebin}:${PATH}" GITGH_LOG="${h}/gitgh.log" AGENT_RENDER_SH="${agent_render}" \
  "${BASH}" "${script}" --dir "${rclone}" >"${h}/out" 2>"${h}/err"
echo $? >"${h}/rc"
if [[ $(rc "${h}") == 0 && ! -L ${h}/.claude/rules/pjp-rust.md && ! -e ${h}/.claude/rules/pjp-rust.md ]]; then
  ok "repo から消えた rule は削除する"
else
  ng "消えた rule を削除" "$(detail "${h}")"$'\n'"rules=$(ls -la "${h}/.claude/rules" 2>&1)"
fi

# 7. 公開の土台の skill (claude-base-skills.tsv) と移行時の旧 symlink 安全置換
bbare="${work}/base-remote.git"
bclone="${work}/base-skills"
git init --quiet --bare "${bbare}"
git -C "${bbare}" symbolic-ref HEAD refs/heads/main
git clone --quiet "${bbare}" "${work}/base-author" 2>/dev/null
mkdir -p "${work}/base-author/skills/pjp-hub"
printf -- '---\nname: pjp-hub\ndescription: hub\n---\n\nclone: @SKILL_DIR@\n<!-- @private -->\nCLONE-PRIVATE\n<!-- @end -->\n' >"${work}/base-author/skills/pjp-hub/SKILL.md"
git -C "${work}/base-author" add -A
git -C "${work}/base-author" commit --quiet -m hub
git -C "${work}/base-author" push --quiet origin HEAD:main
git clone --quiet "${bbare}" "${bclone}"
store="${work}/store"
hash1=0123456789abcdefghijklmnopqrstuv
hash2=vutsrqponmlkjihgfedcba9876543210
for b in "${hash1}-pjp-hub" "${hash1}-pjp-child" "${hash2}-pjp-child" "${hash1}-pjp-own" "${hash1}-pjp-real"; do
  mkdir -p "${store}/${b}"
  printf -- '---\nname: %s\ndescription: base\n---\n\nstore: @SKILL_DIR@\n<!-- @private -->\nBASE-PRIVATE-ONLY\n<!-- @end -->\n' "${b#*-}" >"${store}/${b}/SKILL.md"
done
h="${work}/t7"
mkdir -p "${h}/.local/state/dotfiles" "${h}/.claude/skills"
base_tsv="${h}/.local/state/dotfiles/claude-base-skills.tsv"
write_base() { printf '%s\n' "$@" >"${base_tsv}"; }
run_base() {
  env HOME="${h}" NIX_STORE_DIR="${store}" PATH="${fakebin}:${PATH}" GITGH_LOG="${h}/gitgh.log" AGENT_RENDER_SH="${agent_render}" \
    "${BASH}" "${script}" --dir "$1" >"${h}/out" 2>"${h}/err"
  echo $? >"${h}/rc"
}
# 旧土台 symlink があればリンクだけ外して実体へ置換 (リンク先 store は傷つけない)
ln -s "${store}/${hash1}-pjp-hub" "${h}/.claude/skills/pjp-hub"
write_base "pjp-hub"$'\t'"${store}/${hash1}-pjp-hub" "pjp-child"$'\t'"${store}/${hash1}-pjp-child"
run_base "${bclone}"
if [[ $(rc "${h}") == 0 && ! -L ${h}/.claude/skills/pjp-hub && ! -L ${h}/.claude/skills/pjp-child ]] \
  && grep -qF "${bclone}/skills/pjp-hub" "${h}/.claude/skills/pjp-hub/SKILL.md" \
  && grep -qF "${store}/${hash1}-pjp-child" "${h}/.claude/skills/pjp-child/SKILL.md" \
  && [[ -f ${store}/${hash1}-pjp-hub/SKILL.md ]] && ! grep -q '飛ばし' "${h}/err"; then
  ok "clone に同名があればそちらを実体展開 (旧土台 symlink も安全に置換)、無ければ土台を実体展開する"
else
  ng "土台の skill を配置" "$(detail "${h}")"$'\n'"skills=$(ls -la "${h}/.claude/skills" 2>&1)"
fi
# 公開範囲: clone の skill は private (@private の文も出す)、公開の土台の skill は public (@private を畳む)
if grep -qxF 'CLONE-PRIVATE' "${h}/.claude/skills/pjp-hub/SKILL.md" \
  && ! grep -qF 'BASE-PRIVATE-ONLY' "${h}/.claude/skills/pjp-child/SKILL.md"; then
  ok "clone の skill は private、公開の土台の skill は public で展開する"
else
  ng "土台の skill の公開範囲" "hub=$(cat "${h}/.claude/skills/pjp-hub/SKILL.md" 2>&1)"$'\n'"child=$(cat "${h}/.claude/skills/pjp-child/SKILL.md" 2>&1)"
fi
# store のパスが替われば展開し直す
write_base "pjp-hub"$'\t'"${store}/${hash1}-pjp-hub" "pjp-child"$'\t'"${store}/${hash2}-pjp-child"
run_base "${bclone}"
if [[ $(rc "${h}") == 0 ]] && grep -qF "${store}/${hash2}-pjp-child" "${h}/.claude/skills/pjp-child/SKILL.md"; then
  ok "土台の store のパスが替われば展開し直す"
else
  ng "土台の更新" "$(detail "${h}")"
fi
# private から消えたら土台へ切り替え
git -C "${work}/base-author" rm --quiet -r skills/pjp-hub
git -C "${work}/base-author" commit --quiet -m 'drop hub'
git -C "${work}/base-author" push --quiet origin HEAD:main
run_base "${bclone}"
if [[ $(rc "${h}") == 0 ]] && grep -qF "${store}/${hash1}-pjp-hub" "${h}/.claude/skills/pjp-hub/SKILL.md"; then
  ok "private から消えた名前は土台へ切り替える"
else
  ng "片付け後の土台" "$(detail "${h}")"
fi
# 表から外れた名前の管理対象は掃除、別 symlink と未管理実体は保護して警告
write_base "pjp-hub"$'\t'"${store}/${hash1}-pjp-hub" "pjp-own"$'\t'"${store}/${hash1}-pjp-own" "pjp-real"$'\t'"${store}/${hash1}-pjp-real"
ln -s "${work}/somewhere" "${h}/.claude/skills/pjp-own"
mkdir -p "${h}/.claude/skills/pjp-real"
run_base "${bclone}"
if [[ $(rc "${h}") == 0 && ! -e ${h}/.claude/skills/pjp-child && ! -L ${h}/.claude/skills/pjp-child ]] \
  && [[ $(readlink "${h}/.claude/skills/pjp-own") == "${work}/somewhere" && -d ${h}/.claude/skills/pjp-real && ! -L ${h}/.claude/skills/pjp-real ]] \
  && grep -q 'skills/pjp-own: 別の symlink' "${h}/err" && grep -q 'skills/pjp-real: 実体' "${h}/err"; then
  ok "表から外れた名前の土台は掃除し、別 symlink と未管理実体は保護して警告する"
else
  ng "土台の掃除と衝突" "$(detail "${h}")"$'\n'"skills=$(ls -la "${h}/.claude/skills" 2>&1)"
fi
# clone を取れないときも土台は配置
h="${work}/t7b"
mkdir -p "${h}/.local/state/dotfiles" "${work}/not-a-clone"
base_tsv="${h}/.local/state/dotfiles/claude-base-skills.tsv"
write_base "pjp-child"$'\t'"${store}/${hash2}-pjp-child"
run_base "${work}/not-a-clone"
if [[ $(rc "${h}") == 0 && -f ${h}/.claude/skills/pjp-child/SKILL.md && ! -L ${h}/.claude/skills/pjp-child ]] \
  && grep -qF "${store}/${hash2}-pjp-child" "${h}/.claude/skills/pjp-child/SKILL.md"; then
  ok "clone が無くても土台の skill は実体展開する"
else
  ng "clone 無しの土台" "$(detail "${h}")"
fi
# clone を取れないときは clone へのリンクを土台へ張り替えない
h="${work}/t7c"
mkdir -p "${h}/.local/state/dotfiles" "${h}/.claude/skills" "${work}/not-a-clone-2/skills/pjp-child"
base_tsv="${h}/.local/state/dotfiles/claude-base-skills.tsv"
write_base "pjp-child"$'\t'"${store}/${hash2}-pjp-child"
ln -s "${work}/not-a-clone-2/skills/pjp-child" "${h}/.claude/skills/pjp-child"
run_base "${work}/not-a-clone-2"
if [[ $(rc "${h}") == 0 && $(readlink "${h}/.claude/skills/pjp-child") == "${work}/not-a-clone-2/skills/pjp-child" ]] \
  && grep -q 'git リポジトリではありません' "${h}/err"; then
  ok "clone を取れないときは、clone へのリンクを土台へ張り替えない"
else
  ng "clone 不可時のリンク保護" "$(detail "${h}")"
fi

# 9. --fetch-only: clone があれば取得して進めるだけ。無ければ clone しない
fclone="${work}/fetch-only-clone"
git clone --quiet "${bare}" "${fclone}"
remote_skill f
h="${work}/t9"
run "${h}" --fetch-only --dir "${fclone}"
if [[ $(rc "${h}") == 0 && $(head_of "${fclone}") == $(head_of "${bare}") ]] \
  && [[ ! -e ${h}/.claude && ! -e ${h}/.local/state/dotfiles/agent-skills-private-dir ]] \
  && grep -qF 'clone を最新にしました' "${h}/out" && ! grep -qF '!!' "${h}/err"; then
  ok "--fetch-only は clone を取得して fast-forward するだけで、配らず控えも書かない"
else
  ng "--fetch-only (fast-forward)" "$(detail "${h}")"
fi
h="${work}/t9b"
run "${h}" --fetch-only --dir "${work}/無い-clone"
if [[ $(rc "${h}") == 0 && ! -e ${work}/無い-clone && ! -e ${h}/.claude ]] \
  && grep -qF 'clone が無いので何もしません' "${h}/out" && ! grep -qF '!!' "${h}/err"; then
  ok "--fetch-only は clone が無ければ clone せずに 0 で終わる"
else
  ng "--fetch-only (clone が無い)" "$(detail "${h}")"
fi
printf 'edited\n' >>"${fclone}/skills/a/SKILL.md"
before=$(head_of "${fclone}")
remote_skill g
h="${work}/t9c"
DOTFILES_SETUP_WARNINGS="${work}/t9c-warnings" run "${h}" --fetch-only --dir "${fclone}"
if [[ $(rc "${h}") == 0 && $(head_of "${fclone}") == "${before}" ]] \
  && grep -qF '未コミットの変更があるので pull を飛ばします' "${h}/err" \
  && grep -qF '未コミットの変更があるので pull を飛ばします' "${work}/t9c-warnings" \
  && ! grep -qF 'clone を最新にしました' "${h}/out"; then
  ok "--fetch-only は未 commit の変更があれば進めずに知らせ、setup のまとめにも残す"
else
  ng "--fetch-only (未 commit の変更)" "$(detail "${h}")"
fi

# 10. 描けない skill・ルール (条件の名前を知らない古い render で流したときと同じ誤り): 知らせて、前に配ったものを残す。clone から消えれば片付ける
h="${work}/t10"
mkdir -p "${fclone}/rules"
printf '# r\n' >"${fclone}/rules/r.md"
run "${h}" --dir "${fclone}"
deployed() { cat "${h}/.claude/skills/a/SKILL.md" "${h}/.claude/rules/r.md"; }
before=$(deployed)
for f in "${fclone}/skills/a/SKILL.md" "${fclone}/rules/r.md"; do
  printf '<!-- @host: unknownCondition -->\nx\n<!-- @end -->\n' >>"${f}"
done
run "${h}" --dir "${fclone}"
if [[ $(rc "${h}") == 0 && -n ${before} && $(deployed) == "${before}" ]] \
  && grep -qF 'skills/a: ビルド展開に失敗しました' "${h}/err" \
  && grep -qF 'rules/r.md: 展開に失敗しました' "${h}/err"; then
  rm -r "${fclone}/skills/a" "${fclone}/rules/r.md"
  run "${h}" --dir "${fclone}"
  if [[ ! -e ${h}/.claude/skills/a && ! -e ${h}/.claude/rules/r.md ]]; then
    ok "描けなかった skill・ルールは知らせて前に配ったものを残し、clone から消えれば片付ける"
  else
    ng "描けない skill・ルールの片付け" "$(detail "${h}")"
  fi
else
  ng "描けない skill・ルール" "before=${before} $(detail "${h}")"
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
