#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-codex-skills.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-codex-skills.test.sh [<nix/scripts のパス>]
#
# ## 確かめること
#
#   - private skills のうち README.md・disabledSkills・pjp-targets に codex を含まないものを除き、
#     ~/.codex/skills/<名前>/ へ実体出力される (@SKILL_DIR@ 展開・条件ブロック展開)
#   - 移行時に以前張った自管理 symlink があれば、リンク先中身を消さずにリンク自体だけ外して実体出力へ置き換える
#   - ユーザー手動の外部 skill は消されず上書きもされない
#   - 公開の土台 skill (codex-base-skills.tsv) はクローンに同名が無いときだけ実体出力され、表から外れると掃除される
#   - group.json の claudePrivateSkills == false のときは管理対象 private skills を掃除し、クローン未取得でも exit 0 する
#   - rules/ は ~/.codex/ へ配置しない

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
scripts_arg=${1:-${here}/../scripts}
if [[ -d ${scripts_arg} ]]; then
  script="${scripts_arg}/bootstrap-codex-skills.sh"
  agent_render="${scripts_arg}/agent-render.sh"
else
  script="${scripts_arg}"
  agent_render="${here}/../scripts/agent-render.sh"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-codex-skills-test.XXXXXX")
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

home_dir="${work}/home"
state_dir="${home_dir}/.local/state/dotfiles"
skills_dest="${home_dir}/.codex/skills"
store_dir="${work}/store"
clone_dir="${work}/agent-skills-private"

mkdir -p "${state_dir}" "${skills_dest}" "${store_dir}" \
  "${clone_dir}/skills/pjp-sample/scripts" \
  "${clone_dir}/skills/pjp-t3-hub" \
  "${clone_dir}/skills/pjp-dev-tracker" \
  "${clone_dir}/skills/pjp-claude-only" \
  "${clone_dir}/rules"

printf '# readme\n' >"${clone_dir}/skills/README.md"
cat >"${clone_dir}/skills/pjp-sample/SKILL.md" <<'EOF'
---
name: pjp-sample
description: サンプル
---

<!-- @agent: codex -->
codex-body
<!-- @else -->
other-body
<!-- @end -->

script: @SKILL_DIR@/scripts/run.sh
EOF
printf 'echo ok\n' >"${clone_dir}/skills/pjp-sample/scripts/run.sh"
printf -- '---\nname: pjp-t3-hub\ndescription: x\n---\n' >"${clone_dir}/skills/pjp-t3-hub/SKILL.md"
printf -- '---\nname: pjp-dev-tracker\ndescription: x\n---\n' >"${clone_dir}/skills/pjp-dev-tracker/SKILL.md"
cat >"${clone_dir}/skills/pjp-claude-only/SKILL.md" <<'EOF'
---
name: pjp-claude-only
description: claude 専用
metadata:
  pjp-targets: claude
---
EOF
printf '# rule\n' >"${clone_dir}/rules/pjp-rust.md"

# ユーザー手動の外部 skill
mkdir -p "${skills_dest}/user-custom-skill"
printf 'manual\n' >"${skills_dest}/user-custom-skill/SKILL.md"

# 旧自管理 symlink (移行時にリンク先の中身を消さずリンクだけ外して実体化されるべき)
ln -s "${clone_dir}/skills/pjp-sample" "${skills_dest}/pjp-sample"
ln -s "${clone_dir}/skills/pjp-dev-tracker" "${skills_dest}/pjp-dev-tracker"

cat >"${state_dir}/codex-skills.json" <<'EOF'
{"version":1,"disabledSkills":["pjp-t3-hub","pjp-dev-tracker"]}
EOF

base_hash="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
mkdir -p "${store_dir}/${base_hash}-pjp-hc-child"
printf -- '---\nname: pjp-hc-child\ndescription: base\n---\n\nbase: @SKILL_DIR@\n' >"${store_dir}/${base_hash}-pjp-hc-child/SKILL.md"
printf 'pjp-hc-child\t%s/%s-pjp-hc-child\n' "${store_dir}" "${base_hash}" >"${state_dir}/codex-base-skills.tsv"

# 1. 初回同期
HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  bash "${script}" --dir "${clone_dir}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 ]] \
  && [[ -d ${skills_dest}/pjp-sample && ! -L ${skills_dest}/pjp-sample ]] \
  && grep -q -F 'codex-body' "${skills_dest}/pjp-sample/SKILL.md" \
  && ! grep -q -F 'other-body' "${skills_dest}/pjp-sample/SKILL.md" \
  && grep -q -F "${clone_dir}/skills/pjp-sample/scripts/run.sh" "${skills_dest}/pjp-sample/SKILL.md" \
  && [[ ! -e ${skills_dest}/pjp-sample/scripts ]] \
  && [[ -f ${clone_dir}/skills/pjp-sample/scripts/run.sh ]] \
  && [[ ! -e ${skills_dest}/README.md && ! -e ${skills_dest}/pjp-t3-hub && ! -L ${skills_dest}/pjp-dev-tracker && ! -e ${skills_dest}/pjp-claude-only ]] \
  && [[ -f ${skills_dest}/pjp-hc-child/SKILL.md && ! -L ${skills_dest}/pjp-hc-child ]] \
  && [[ ! -e ${home_dir}/.codex/rules ]] \
  && [[ -f ${skills_dest}/user-custom-skill/SKILL.md ]]; then
  ok "codex 向け実体展開・旧 symlink 安全移行・pjp-targets 除外・土台 skill・rules 非配置が正しく動く"
else
  ng "初回同期" "rc=${rc} ls=$(ls -la "${skills_dest}")"
fi

# 1b. 描けない skill (条件の名前を知らない古い render で流したときと同じ誤り) -> 知らせ、前に配ったものと記録を残す
before=$(cat "${skills_dest}/pjp-sample/SKILL.md" "${skills_dest}/pjp-hc-child/SKILL.md")
for f in "${clone_dir}/skills/pjp-sample/SKILL.md" "${store_dir}/${base_hash}-pjp-hc-child/SKILL.md"; do
  printf '<!-- @host: unknownCondition -->\nx\n<!-- @end -->\n' >>"${f}"
done
err=$(HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  bash "${script}" --dir "${clone_dir}" 2>&1 >/dev/null)
rc=$?
if [[ ${rc} == 0 && $(cat "${skills_dest}/pjp-sample/SKILL.md" "${skills_dest}/pjp-hc-child/SKILL.md") == "${before}" ]] \
  && grep -q -F 'skills/pjp-sample: ビルド展開に失敗しました' <<<"${err}" \
  && grep -q -F 'skills/pjp-hc-child: ビルド展開に失敗しました' <<<"${err}"; then
  ok "描けなかった skill は知らせて、前に配ったものを残す"
else
  ng "描けない skill" "rc=${rc} err=${err} ls=$(ls -la "${skills_dest}")"
fi

# 2. 上流削除・土台削除 -> 掃除され外部 skill は残る
rm -rf "${clone_dir}/skills/pjp-sample"
: >"${state_dir}/codex-base-skills.tsv"
HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  bash "${script}" --dir "${clone_dir}" >/dev/null 2>&1
if [[ ! -e ${skills_dest}/pjp-sample && ! -e ${skills_dest}/pjp-hc-child && -f ${skills_dest}/user-custom-skill/SKILL.md ]]; then
  ok "上流から消えた管理対象 skill と土台 skill だけが掃除され外部 skill は残る"
else
  ng "掃除" "ls=$(ls -la "${skills_dest}")"
fi

# 3. クローン未取得でも exit 0 で警告を出す
err=$(HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  AGENT_SKILLS_PRIVATE_DIR="${work}/missing-clone" bash "${script}" 2>&1 >/dev/null)
rc=$?
if [[ ${rc} == 0 ]] && grep -q '!! ' <<<"${err}"; then
  ok "クローン未取得でもエラーにせず警告を出して exit 0 する"
else
  ng "クローン未取得" "rc=${rc} err=${err}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
