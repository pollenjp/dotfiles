#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-agy-skills.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-agy-skills.test.sh [<nix/scripts のパス>]
#
# ## 確かめること
#
#   - private skills のうち README.md・disabledSkills・pjp-targets に agy を含まないものを除き、
#     ~/.gemini/config/skills/<名前>/ へ実体展開される (@SKILL_DIR@・条件ブロック展開)
#   - 移行時に以前張った自管理 symlink があれば、リンク先中身を消さずにリンク自体だけ外して実体出力へ置き換える
#   - ユーザーが手動で置いた外部 skill や外部ルールファイルは消されず上書きもされない
#   - private rules/*.md を agy 向けに条件ブロック展開しつつ Antigravity 形式へ変換して配置し、上流から消えたものを掃除する
#   - 公開の土台 skill (agy-base-skills.tsv) はクローンに同名が無いときだけ実体展開され、表から外れると掃除される
#   - group.json の claudePrivateSkills == false のときは private skills/rules を掃除し、クローン未取得でも exit 0 する

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
scripts_arg=${1:-${here}/../scripts}
if [[ -d ${scripts_arg} ]]; then
  script="${scripts_arg}/bootstrap-agy-skills.sh"
  agent_render="${scripts_arg}/agent-render.sh"
else
  script="${scripts_arg}"
  agent_render="${here}/../scripts/agent-render.sh"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-agy-skills-test.XXXXXX")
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
skills_dest="${home_dir}/.gemini/config/skills"
rules_dest="${home_dir}/.gemini/config/rules"
store_dir="${work}/store"
clone_dir="${work}/agent-skills-private"

mkdir -p "${state_dir}" "${skills_dest}" "${rules_dest}" "${store_dir}" \
  "${clone_dir}/skills/pjp-sample/scripts" \
  "${clone_dir}/skills/pjp-t3-hub" \
  "${clone_dir}/skills/pjp-dev-tracker" \
  "${clone_dir}/skills/pjp-claude-only" \
  "${clone_dir}/rules"

printf '# readme\n' >"${clone_dir}/skills/README.md"
cat >"${clone_dir}/skills/pjp-sample/SKILL.md" <<'EOF'
---
name: pjp-sample
description: sample
---

<!-- @agent: agy -->
agy-body
<!-- @else -->
other-body
<!-- @end -->

path: @SKILL_DIR@/scripts/run.sh
EOF
printf 'echo ok\n' >"${clone_dir}/skills/pjp-sample/scripts/run.sh"
printf -- '---\nname: pjp-t3-hub\ndescription: x\n---\n' >"${clone_dir}/skills/pjp-t3-hub/SKILL.md"
printf -- '---\nname: pjp-dev-tracker\ndescription: x\n---\n' >"${clone_dir}/skills/pjp-dev-tracker/SKILL.md"
cat >"${clone_dir}/skills/pjp-claude-only/SKILL.md" <<'EOF'
---
name: pjp-claude-only
description: claude only
metadata:
  pjp-targets: claude
---
EOF

cat >"${clone_dir}/rules/pjp-rust.md" <<'EOF'
---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---
# Rust の作業

<!-- @agent: agy -->
- agy 向け Rust ルール。
<!-- @else -->
- 他向け Rust ルール。
<!-- @end -->
EOF

cat >"${clone_dir}/rules/pjp-inline.md" <<'EOF'
---
paths: ["*.sh", "scripts/**/*.bash"]
description: "シェル規約"
---
# シェル

- シェル本文。
EOF

cat >"${clone_dir}/rules/pjp-always.md" <<'EOF'
# 常時ルール

- 常に適用される。
EOF

printf '# ignore\n' >"${clone_dir}/rules/README.md"

# ユーザー手動の外部 skill と外部ルール
mkdir -p "${skills_dest}/user-custom-skill"
printf 'manual\n' >"${skills_dest}/user-custom-skill/SKILL.md"
printf 'user rule\n' >"${rules_dest}/user-custom.md"

# 以前張られていた自管理 symlink (移行時にリンク先を壊さず実体化・掃除されるべき)
ln -s "${clone_dir}/skills/pjp-sample" "${skills_dest}/pjp-sample"
ln -s "${clone_dir}/skills/pjp-dev-tracker" "${skills_dest}/pjp-dev-tracker"

cat >"${state_dir}/agy-skills.json" <<'EOF'
{"version":1,"disabledSkills":["pjp-t3-hub","pjp-dev-tracker"]}
EOF

base_hash="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
mkdir -p "${store_dir}/${base_hash}-pjp-hc-child"
printf -- '---\nname: pjp-hc-child\ndescription: base\n---\n\nbase: @SKILL_DIR@\n' >"${store_dir}/${base_hash}-pjp-hc-child/SKILL.md"
printf 'pjp-hc-child\t%s/%s-pjp-hc-child\n' "${store_dir}" "${base_hash}" >"${state_dir}/agy-base-skills.tsv"

# 1. 初回同期
HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  bash "${script}" --dir "${clone_dir}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 ]] \
  && [[ -d ${skills_dest}/pjp-sample && ! -L ${skills_dest}/pjp-sample ]] \
  && grep -qF 'agy-body' "${skills_dest}/pjp-sample/SKILL.md" \
  && ! grep -qF 'other-body' "${skills_dest}/pjp-sample/SKILL.md" \
  && grep -qF "${clone_dir}/skills/pjp-sample/scripts/run.sh" "${skills_dest}/pjp-sample/SKILL.md" \
  && [[ ! -e ${skills_dest}/pjp-sample/scripts && -f ${clone_dir}/skills/pjp-sample/scripts/run.sh ]] \
  && [[ ! -e ${skills_dest}/README.md && ! -e ${skills_dest}/pjp-t3-hub && ! -L ${skills_dest}/pjp-dev-tracker && ! -e ${skills_dest}/pjp-claude-only ]] \
  && [[ -f ${skills_dest}/pjp-hc-child/SKILL.md && ! -L ${skills_dest}/pjp-hc-child ]] \
  && [[ -f ${skills_dest}/user-custom-skill/SKILL.md ]]; then
  ok "private skill・土台 skill の実体展開、旧 symlink 安全移行、無効/pjp-targets 除外が正しく動く"
else
  ng "初回同期 skills" "rc=${rc} ls=$(ls -la "${skills_dest}")"
fi

# 2. ルール変換の確認
rust_rule=$(cat "${rules_dest}/pjp-rust.md" 2>/dev/null || true)
inline_rule=$(cat "${rules_dest}/pjp-inline.md" 2>/dev/null || true)
always_rule=$(cat "${rules_dest}/pjp-always.md" 2>/dev/null || true)
if grep -qx 'trigger: glob' <<<"${rust_rule}" \
  && grep -qx 'globs: "\*\*/\*\.rs, \*\*/Cargo\.toml"' <<<"${rust_rule}" \
  && grep -qx 'description: "Rust の作業"' <<<"${rust_rule}" \
  && grep -qF 'agy 向け Rust ルール。' <<<"${rust_rule}" \
  && ! grep -qF '他向け Rust ルール。' <<<"${rust_rule}" \
  && grep -qx 'trigger: glob' <<<"${inline_rule}" \
  && grep -qx 'globs: "\*\.sh, scripts/\*\*/\*\.bash"' <<<"${inline_rule}" \
  && grep -qx 'description: "シェル規約"' <<<"${inline_rule}" \
  && grep -qx 'trigger: always_on' <<<"${always_rule}" \
  && grep -qx 'description: "常時ルール"' <<<"${always_rule}" \
  && [[ ! -e ${rules_dest}/README.md ]] \
  && [[ $(cat "${rules_dest}/user-custom.md") == "user rule" ]]; then
  ok "rules の条件ブロック展開 + paths -> trigger: glob / always_on 変換が正しく動く"
else
  ng "rules 変換" "rust=${rust_rule} inline=${inline_rule} always=${always_rule}"
fi

# 2b. 描けない skill・ルール (条件の名前を知らない古い render で流したときと同じ誤り) -> 知らせ、前に配ったものと記録を残す
deployed() { cat "${skills_dest}/pjp-sample/SKILL.md" "${skills_dest}/pjp-hc-child/SKILL.md" "${rules_dest}/pjp-inline.md"; }
before=$(deployed)
for f in "${clone_dir}/skills/pjp-sample/SKILL.md" "${store_dir}/${base_hash}-pjp-hc-child/SKILL.md" "${clone_dir}/rules/pjp-inline.md"; do
  printf '<!-- @host: unknownCondition -->\nx\n<!-- @end -->\n' >>"${f}"
done
err=$(HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  bash "${script}" --dir "${clone_dir}" 2>&1 >/dev/null)
rc=$?
if [[ ${rc} == 0 && $(deployed) == "${before}" ]] \
  && grep -qF 'skills/pjp-sample: ビルド展開に失敗しました' <<<"${err}" \
  && grep -qF 'skills/pjp-hc-child: ビルド展開に失敗しました' <<<"${err}" \
  && grep -qF 'rules/pjp-inline.md: 変換に失敗しました' <<<"${err}"; then
  ok "描けなかった skill・ルールは知らせて、前に配ったものを残す"
else
  ng "描けない skill・ルール" "rc=${rc} err=${err} skills=$(ls -la "${skills_dest}") rules=$(ls -la "${rules_dest}")"
fi

# 3. 上流から skill・ルールを消し、土台表からも外して再実行
rm -rf "${clone_dir}/skills/pjp-sample" "${clone_dir}/rules/pjp-inline.md"
: >"${state_dir}/agy-base-skills.tsv"
HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  bash "${script}" --dir "${clone_dir}" >/dev/null 2>&1
if [[ ! -e ${skills_dest}/pjp-sample ]] \
  && [[ ! -e ${rules_dest}/pjp-inline.md ]] \
  && [[ ! -e ${skills_dest}/pjp-hc-child ]] \
  && [[ -f ${rules_dest}/pjp-rust.md ]] \
  && [[ -f ${skills_dest}/user-custom-skill/SKILL.md ]] \
  && [[ $(cat "${rules_dest}/user-custom.md") == "user rule" ]]; then
  ok "上流から消えた skill・ルール・土台 skill だけが掃除され外部定義は残る"
else
  ng "削除掃除" "skills=$(ls -la "${skills_dest}") rules=$(ls -la "${rules_dest}")"
fi

# 4. claudePrivateSkills = false になったとき、管理対象ルールを掃除し外部は残す
printf '{"tools":{"claudePrivateSkills":false}}\n' >"${state_dir}/group.json"
HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  bash "${script}" >/dev/null 2>&1
if [[ ! -e ${rules_dest}/pjp-rust.md && ! -e ${rules_dest}/pjp-always.md ]] \
  && [[ $(cat "${rules_dest}/user-custom.md") == "user rule" ]]; then
  ok "claudePrivateSkills = false で管理対象ルールだけが掃除される"
else
  ng "private 無効掃除" "rules=$(ls -la "${rules_dest}")"
fi

# 5. クローンが無い状態でも exit 0 で警告を出す
printf '{"tools":{"claudePrivateSkills":true}}\n' >"${state_dir}/group.json"
err=$(HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
  CLAUDE_SKILLS_DIR="${work}/missing-clone" bash "${script}" 2>&1 >/dev/null)
rc=$?
if [[ ${rc} == 0 ]] && grep -q '!! ' <<<"${err}"; then
  ok "クローン未取得でもエラーにせず警告を出して exit 0 する"
else
  ng "クローン未取得" "rc=${rc} err=${err}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
