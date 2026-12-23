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
#   - 入口 (pjp-pack-<pack>) を配る pack の skill は、印 (disable-model-invocation: true) を足して一覧から外し、入口の中に一覧に戻すための
#     SKILL.md を置く (土台 skill も。入口が base の表・home-manager の置いたものでも)。入口が無くなれば一覧に戻り、skill が消えれば入口の
#     中の写しも消える。一覧の大きさを出し、上限に近ければ知らせる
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

# 3b. 話題ごとの skill: 入口を配る pack の skill を一覧から外す
hidden() { grep -q '^disable-model-invocation: true # ' "${skills_dest}/$1/SKILL.md"; }
listed_copy() { [[ -f ${skills_dest}/pjp-pack-$1/.agents/skills/$2/SKILL.md ]]; }
topic() { # <dir> <名前> <metadata の行>
  mkdir -p "$1"
  printf -- '---\nname: %s\ndescription: %s\nmetadata:\n  %s\n---\n' "$2" "$2" "$3" >"$1/SKILL.md"
}
sync_topics() {
  HOME="${home_dir}" NIX_STORE_DIR="${store_dir}" AGENT_RENDER_SH="${agent_render}" \
    bash "${script}" --dir "${clone_dir}" 2>&1
}
topic "${clone_dir}/skills/pjp-pack-notion" pjp-pack-notion 'pjp-targets: claude agy'
topic "${clone_dir}/skills/pjp-pack-video" pjp-pack-video 'pjp-targets: claude'
topic "${clone_dir}/skills/pjp-docs" pjp-docs 'pjp-pack: notion hc'
topic "${clone_dir}/skills/pjp-go" pjp-go 'pjp-pack: video'
topic "${store_dir}/${base_hash}-pjp-host" pjp-host 'pjp-pack: notion'
topic "${store_dir}/${base_hash}-pjp-pack-hc" pjp-pack-hc 'pjp-targets: claude agy'
printf '%s\t%s\n' pjp-host "${store_dir}/${base_hash}-pjp-host" pjp-pack-hc "${store_dir}/${base_hash}-pjp-pack-hc" >"${state_dir}/agy-base-skills.tsv"
out=$(sync_topics)
if hidden pjp-docs && listed_copy notion pjp-docs && listed_copy hc pjp-docs \
  && hidden pjp-host && listed_copy notion pjp-host \
  && ! hidden pjp-go && [[ ! -e ${skills_dest}/pjp-pack-video ]] && ! hidden pjp-pack-notion \
  && grep -qF 'agy の skill の一覧: 4 本' <<<"${out}" && ! grep -qF 'に近い' <<<"${out}"; then
  ok "入口を配る pack の skill だけを一覧から外し、入口の中に一覧に戻すための SKILL.md を置く"
else
  ng "話題ごとの skill" "${out} $(find "${skills_dest}" -name SKILL.md -exec grep -H disable {} +)"
fi

# 入口の 1 つが無くなり、skill の 1 つが消え、ほかの説明が上限に近い
rm -rf "${clone_dir}/skills/pjp-docs"
printf 'pjp-host\t%s\n' "${store_dir}/${base_hash}-pjp-host" >"${state_dir}/agy-base-skills.tsv"
topic "${clone_dir}/skills/pjp-go" "$(printf '字%.0s' {1..16000})" 'pjp-pack: video'
out=$(sync_topics)
if [[ ! -e ${skills_dest}/pjp-docs && ! -e ${skills_dest}/pjp-pack-hc ]] && ! listed_copy notion pjp-docs \
  && hidden pjp-host && grep -qF '!! agy の skill の一覧が 16' <<<"${out}"; then
  ok "消えた skill と入口は、入口の中の写しごと消え、一覧が上限に近ければ知らせる"
else
  ng "話題ごとの skill の掃除" "${out} $(ls -R "${skills_dest}")"
fi
rm -rf "${clone_dir}"/skills/pjp-pack-* "${clone_dir}/skills/pjp-go"
out=$(sync_topics)
if ! hidden pjp-host && [[ ! -e ${skills_dest}/pjp-pack-notion ]]; then
  ok "入口が無くなれば、話題ごとの skill は一覧に戻る"
else
  ng "入口の無い pack" "${out}"
fi
: >"${state_dir}/agy-base-skills.tsv"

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
