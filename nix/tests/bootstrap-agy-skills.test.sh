#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-agy-skills.sh の動作を確かめる。
#
#   bash nix/tests/bootstrap-agy-skills.test.sh [<script のパス>]
#
# ## 確かめること
#
#   - claude-skills/skills/* のうち README.md と disabledSkills を除いた skill が ~/.gemini/config/skills/ へ
#     symlink され、無効 skill や上流から消えた skill の管理リンクは掃除される
#   - ユーザーが手動で置いた外部 skill や外部ルールファイルは消されず上書きもされない
#   - claude-skills/rules/*.md の paths: (ブロック配列・インライン配列) が trigger: glob と二重引用符囲み globs:・
#     description: へ変換され、paths: 無しのルールは trigger: always_on へ変換される
#   - 上流から消えた管理対象ルールは agy-rules.deployed.json を使って掃除される
#   - 公開の土台 skill (agy-base-skills.tsv) はクローンに同名が無いときだけ張られ、表から外れると掃除される
#   - group.json の claudePrivateSkills == false のときは private skills/rules を掃除し、クローン未取得でも exit 0 する

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-agy-skills.sh}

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
clone_dir="${work}/claude-skills"

mkdir -p "${state_dir}" "${skills_dest}" "${rules_dest}" "${store_dir}" \
  "${clone_dir}/skills/pjp-sample" \
  "${clone_dir}/skills/pjp-t3-hub" \
  "${clone_dir}/skills/pjp-dev-tracker" \
  "${clone_dir}/rules"

printf '# readme\n' >"${clone_dir}/skills/README.md"
printf '# sample\n' >"${clone_dir}/skills/pjp-sample/SKILL.md"
printf '# t3\n' >"${clone_dir}/skills/pjp-t3-hub/SKILL.md"
printf '# dev-tracker\n' >"${clone_dir}/skills/pjp-dev-tracker/SKILL.md"

cat >"${clone_dir}/rules/pjp-rust.md" <<'EOF'
---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---
# Rust の作業

- Rust ルール本文。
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

# ユーザー手動の外部 skill と外部ルール (絶対に消されない・上書きされない)
mkdir -p "${skills_dest}/user-custom-skill"
printf 'manual\n' >"${skills_dest}/user-custom-skill/SKILL.md"
printf 'user rule\n' >"${rules_dest}/user-custom.md"

# 以前張られていた disabled skill の管理リンク (掃除されるべき)
ln -s "${clone_dir}/skills/pjp-dev-tracker" "${skills_dest}/pjp-dev-tracker"

# 無効 skill 定義と土台 skill 表
cat >"${state_dir}/agy-skills.json" <<'EOF'
{"version":1,"disabledSkills":["pjp-t3-hub","pjp-dev-tracker"]}
EOF

base_hash="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
mkdir -p "${store_dir}/${base_hash}-pjp-hc-child"
printf '# base child\n' >"${store_dir}/${base_hash}-pjp-hc-child/SKILL.md"
printf 'pjp-hc-child\t%s/%s-pjp-hc-child\n' "${store_dir}" "${base_hash}" >"${state_dir}/agy-base-skills.tsv"

# 1. 初回同期
HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" bash "${script}" --dir "${clone_dir}" >/dev/null 2>&1
rc=$?
if [[ ${rc} == 0 ]] \
  && [[ -L ${skills_dest}/pjp-sample && $(readlink "${skills_dest}/pjp-sample") == "${clone_dir}/skills/pjp-sample" ]] \
  && [[ ! -e ${skills_dest}/README.md && ! -L ${skills_dest}/pjp-t3-hub && ! -L ${skills_dest}/pjp-dev-tracker ]] \
  && [[ -L ${skills_dest}/pjp-hc-child && $(readlink "${skills_dest}/pjp-hc-child") == "${store_dir}/${base_hash}-pjp-hc-child" ]] \
  && [[ -f ${skills_dest}/user-custom-skill/SKILL.md ]]; then
  ok "private skill・土台 skill のリンクと無効 skill の除外・掃除が正しく動く"
else
  ng "初回同期 skills" "rc=${rc} ls=$(ls -la "${skills_dest}")"
fi

# 2. ルール変換の確認 (ブロック配列・インライン配列・always_on・README 除外・外部ルール保護)
rust_rule=$(cat "${rules_dest}/pjp-rust.md" 2>/dev/null || true)
inline_rule=$(cat "${rules_dest}/pjp-inline.md" 2>/dev/null || true)
always_rule=$(cat "${rules_dest}/pjp-always.md" 2>/dev/null || true)
if grep -qx 'trigger: glob' <<<"${rust_rule}" \
  && grep -qx 'globs: "\*\*/\*\.rs, \*\*/Cargo\.toml"' <<<"${rust_rule}" \
  && grep -qx 'description: "Rust の作業"' <<<"${rust_rule}" \
  && grep -qx 'trigger: glob' <<<"${inline_rule}" \
  && grep -qx 'globs: "\*\.sh, scripts/\*\*/\*\.bash"' <<<"${inline_rule}" \
  && grep -qx 'description: "シェル規約"' <<<"${inline_rule}" \
  && grep -qx 'trigger: always_on' <<<"${always_rule}" \
  && grep -qx 'description: "常時ルール"' <<<"${always_rule}" \
  && [[ ! -e ${rules_dest}/README.md ]] \
  && [[ $(cat "${rules_dest}/user-custom.md") == "user rule" ]]; then
  ok "rules の paths -> trigger: glob + クォート globs と always_on 変換が正しく動く"
else
  ng "rules 変換" "rust=${rust_rule} inline=${inline_rule} always=${always_rule}"
fi

# 3. 上流から skill・ルールを消し、土台表からも外して再実行 -> 掃除される (外部は残る)
rm -rf "${clone_dir}/skills/pjp-sample" "${clone_dir}/rules/pjp-inline.md"
: >"${state_dir}/agy-base-skills.tsv"
HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" bash "${script}" --dir "${clone_dir}" >/dev/null 2>&1
if [[ ! -L ${skills_dest}/pjp-sample ]] \
  && [[ ! -e ${rules_dest}/pjp-inline.md ]] \
  && [[ ! -L ${skills_dest}/pjp-hc-child ]] \
  && [[ -f ${rules_dest}/pjp-rust.md ]] \
  && [[ -f ${skills_dest}/user-custom-skill/SKILL.md ]] \
  && [[ $(cat "${rules_dest}/user-custom.md") == "user rule" ]]; then
  ok "上流から消えた skill・ルール・土台 skill だけが掃除され外部定義は残る"
else
  ng "削除掃除" "skills=$(ls -la "${skills_dest}") rules=$(ls -la "${rules_dest}")"
fi

# 4. claudePrivateSkills = false になったとき、管理対象ルールを掃除し外部は残す
printf '{"tools":{"claudePrivateSkills":false}}\n' >"${state_dir}/group.json"
HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" bash "${script}" >/dev/null 2>&1
if [[ ! -e ${rules_dest}/pjp-rust.md && ! -e ${rules_dest}/pjp-always.md ]] \
  && [[ $(cat "${rules_dest}/user-custom.md") == "user rule" ]]; then
  ok "claudePrivateSkills = false で管理対象ルールだけが掃除される"
else
  ng "private 無効掃除" "rules=$(ls -la "${rules_dest}")"
fi

# 5. クローンが無い状態でも exit 0 で警告を出す
printf '{"tools":{"claudePrivateSkills":true}}\n' >"${state_dir}/group.json"
err=$(HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" CLAUDE_SKILLS_DIR="${work}/missing-clone" bash "${script}" 2>&1 >/dev/null)
rc=$?
if [[ ${rc} == 0 ]] && grep -q '!! ' <<<"${err}"; then
  ok "クローン未取得でもエラーにせず警告を出して exit 0 する"
else
  ng "クローン未取得" "rc=${rc} err=${err}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
