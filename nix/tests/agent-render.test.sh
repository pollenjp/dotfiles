#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/agent-render.sh の動作 (条件ブロック展開・fenced code block 素通し・@SKILL_DIR@ 置換・
# 構文エラー検出・metadata.pjp-targets 解析・build-skill・render-rule) を確かめる。
#
#   bash nix/tests/agent-render.test.sh [<nix/scripts/agent-render.sh のパス>]
#
# ## 確かめること
#
#   - @agent: / @elif-agent: / @else / @end が claude / agy / codex で正しく展開され、3 行以上の連続空行が 1 行の空行に正規化される
#   - fenced code block (``` と ~~~) 内のディレクティブは素通しされ、@SKILL_DIR@ はコードブロック内も含めて置換される
#   - 未知エージェント名・ネスト・対応しない分岐・@else 後の分岐・EOF 閉じ忘れがすべて非 0 で失敗する
#   - metadata.pjp-targets の省略・単一・複数・エラー (空・未知・重複) が正しく判定される
#   - build-skill が SKILL.md・references/**・pjp-env.txt だけを実体出力し、scripts/ や assets/ をコピーしない
#   - render-rule が claude では条件ブロック展開のみ、agy では条件ブロック展開後に Antigravity frontmatter 変換を行う
#   - @host: が --host の値 (onePassword か '') で出し分けられ (frontmatter の description の中・! の否定・build-skill・render-rule も)、
#     --host が無い・未知の条件・@host の構文の誤り・入れ子で落ちる。check が on と off の両方で確かめる
#   - host-features が group.json の tools.onePassword から --host の字を出す (無い・読めないときは onePassword)

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/agent-render.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/agent-render-test.XXXXXX")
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

assert_eq() {
  local label=$1 got=$2 want=$3
  if [[ ${got} == "${want}" ]]; then
    ok "${label}"
  else
    ng "${label}" "got=[${got}]"$'\n'"want=[${want}]"
  fi
}

# 1. 条件ブロック・fenced code block・@SKILL_DIR@・連続空行正規化
cat <<'EOF' >"${work}/sample.md"
<!-- @agent: claude -->
claude-only-head
<!-- @end -->

# 共通見出し

<!-- @agent: claude -->
Claude 固有
<!-- @elif-agent: agy, codex -->
agy と codex 共通
<!-- @else -->
その他
<!-- @end -->

```md
<!-- @agent: claude -->
literal: @SKILL_DIR@/scripts/run.sh
<!-- @end -->
```

~~~text
<!-- @agent: unknown -->
tilde literal
~~~

ref: `@SKILL_DIR@/scripts/tool.sh`



<!-- @agent: codex -->
Codex だけ
<!-- @end -->

end
EOF

got_claude=$(bash "${script}" render --agent claude --skill-dir '/opt/skills/pjp-x/' "${work}/sample.md")
want_claude=$'claude-only-head\n\n# 共通見出し\n\nClaude 固有\n\n```md\n<!-- @agent: claude -->\nliteral: /opt/skills/pjp-x/scripts/run.sh\n<!-- @end -->\n```\n\n~~~text\n<!-- @agent: unknown -->\ntilde literal\n~~~\n\nref: `/opt/skills/pjp-x/scripts/tool.sh`\n\nend'
assert_eq "render claude" "${got_claude}" "${want_claude}"

got_agy=$(bash "${script}" render --agent agy --skill-dir '/opt/skills/pjp-x' "${work}/sample.md")
want_agy=$'# 共通見出し\n\nagy と codex 共通\n\n```md\n<!-- @agent: claude -->\nliteral: /opt/skills/pjp-x/scripts/run.sh\n<!-- @end -->\n```\n\n~~~text\n<!-- @agent: unknown -->\ntilde literal\n~~~\n\nref: `/opt/skills/pjp-x/scripts/tool.sh`\n\nend'
assert_eq "render agy" "${got_agy}" "${want_agy}"

got_codex=$(bash "${script}" render --agent codex --skill-dir '/opt/skills/pjp-x' "${work}/sample.md")
want_codex=$'# 共通見出し\n\nagy と codex 共通\n\n```md\n<!-- @agent: claude -->\nliteral: /opt/skills/pjp-x/scripts/run.sh\n<!-- @end -->\n```\n\n~~~text\n<!-- @agent: unknown -->\ntilde literal\n~~~\n\nref: `/opt/skills/pjp-x/scripts/tool.sh`\n\nCodex だけ\n\nend'
assert_eq "render codex" "${got_codex}" "${want_codex}"

# 2. 構文エラー
err_cases=(
  $'<!-- @agent: foo -->\nx\n<!-- @end -->'
  $'<!-- @agent: -->\nx\n<!-- @end -->'
  $'<!-- @agent: claude -->\n<!-- @agent: agy -->\n<!-- @end -->\n<!-- @end -->'
  $'<!-- @elif-agent: agy -->\nx\n<!-- @end -->'
  $'<!-- @else -->\nx\n<!-- @end -->'
  $'<!-- @end -->'
  $'<!-- @agent: claude -->\na\n<!-- @else -->\nb\n<!-- @elif-agent: agy -->\nc\n<!-- @end -->'
  $'<!-- @agent: claude -->\na\n<!-- @else -->\nb\n<!-- @else -->\nc\n<!-- @end -->'
  $'<!-- @agent: claude -->\nunclosed'
  $'<!-- @host: foo -->\nx\n<!-- @end -->'
  $'<!-- @host: -->\nx\n<!-- @end -->'
  $'<!-- @host: onePassword onePassword -->\nx\n<!-- @end -->'
  $'<!-- @host onePassword -->\nx\n<!-- @end -->'
  $'<!-- @host: onePassword -->\na\n<!-- @elif-agent: agy -->\nb\n<!-- @end -->'
  $'<!-- @host: onePassword -->\n<!-- @agent: claude -->\nx\n<!-- @end -->\n<!-- @end -->'
  $'<!-- @agent: claude -->\n<!-- @host: onePassword -->\nx\n<!-- @end -->\n<!-- @end -->'
  $'<!-- @host: !onePassword -->\nunclosed'
)
i=0
for body in "${err_cases[@]}"; do
  i=$((i + 1))
  printf '%s\n' "${body}" >"${work}/err_${i}.md"
  if bash "${script}" render --agent claude --host onePassword "${work}/err_${i}.md" >/dev/null 2>&1; then
    ng "構文エラー case ${i} が通ってしまった" "${body}"
  else
    ok "構文エラー case ${i} を拒否"
  fi
done

# 3. metadata.pjp-targets
printf -- '---\nname: pjp-a\n---\nbody\n' >"${work}/t_default.md"
assert_eq "targets 省略時は全 3 agent" "$(bash "${script}" targets "${work}/t_default.md")" "claude agy codex"

printf -- '---\nname: pjp-pack-hc\nmetadata:\n  pjp-targets: claude\n---\n' >"${work}/t_claude.md"
assert_eq "targets 単一" "$(bash "${script}" targets "${work}/t_claude.md")" "claude"

printf -- '---\nname: pjp-b\nmetadata:\n  pjp-targets: "claude agy" # note\n---\n' >"${work}/t_two.md"
assert_eq "targets 複数+コメント" "$(bash "${script}" targets "${work}/t_two.md")" "claude agy"

printf -- '---\nname: pjp-bad\nmetadata:\n  pjp-targets: unknown\n---\n' >"${work}/t_bad.md"
if bash "${script}" targets "${work}/t_bad.md" >/dev/null 2>&1; then
  ng "targets 未知エージェント名が通ってしまった"
else
  ok "targets 未知エージェント名を拒否"
fi

# 4. build-skill
mkdir -p "${work}/src/pjp-demo/references/sub" "${work}/src/pjp-demo/scripts" "${work}/src/pjp-demo/assets"
cat <<'EOF' >"${work}/src/pjp-demo/SKILL.md"
---
name: pjp-demo
description: demo
---

<!-- @agent: claude -->
claude
<!-- @else -->
other
<!-- @end -->
@SKILL_DIR@/scripts/run.sh
EOF
printf '<!-- @agent: agy -->\nagy-ref @SKILL_DIR@\n<!-- @end -->\ncommon\n' >"${work}/src/pjp-demo/references/sub/doc.md"
printf '{"a":1}\n' >"${work}/src/pjp-demo/references/data.json"
printf 'FOO=bar\n' >"${work}/src/pjp-demo/pjp-env.txt"
printf '#!/bin/sh\n' >"${work}/src/pjp-demo/scripts/run.sh"
printf 'heavy\n' >"${work}/src/pjp-demo/assets/big.bin"

bash "${script}" build-skill --agent agy --src "${work}/src/pjp-demo" --dest "${work}/out/pjp-demo" --skill-dir "/real/pjp-demo"
if [[ -f ${work}/out/pjp-demo/SKILL.md && -f ${work}/out/pjp-demo/references/sub/doc.md && -f ${work}/out/pjp-demo/references/data.json && -f ${work}/out/pjp-demo/pjp-env.txt && ! -e ${work}/out/pjp-demo/scripts && ! -e ${work}/out/pjp-demo/assets ]]; then
  ok "build-skill が対象ファイルのみ出力し scripts/assets を除外"
else
  ng "build-skill の出力ファイル構成が想定外"
fi

got_skill=$(cat "${work}/out/pjp-demo/SKILL.md")
if [[ ${got_skill} == *"/real/pjp-demo/scripts/run.sh"* && ${got_skill} == *"other"* && ${got_skill} != *"claude"* ]]; then
  ok "build-skill の SKILL.md が agy 向けに展開された"
else
  ng "build-skill の SKILL.md 内容が不正" "${got_skill}"
fi

# 5. render-rule
cat <<'EOF' >"${work}/rule.md"
---
paths:
  - "**/*.rs"
---
# Rust 規約

<!-- @agent: claude -->
Claude 向け補足
<!-- @elif-agent: agy -->
agy 向け補足
<!-- @end -->
EOF

rule_claude=$(bash "${script}" render-rule --agent claude --stem pjp-rust "${work}/rule.md")
if [[ ${rule_claude} == *"Claude 向け補足"* && ${rule_claude} != *"agy 向け補足"* && ${rule_claude} == *"paths:"* ]]; then
  ok "render-rule claude が条件ブロック展開のみ行う"
else
  ng "render-rule claude の結果が不正" "${rule_claude}"
fi

rule_agy=$(bash "${script}" render-rule --agent agy --stem pjp-rust "${work}/rule.md")
if [[ ${rule_agy} == *"trigger: glob"* && ${rule_agy} == *'globs: "**/*.rs"'* && ${rule_agy} == *"agy 向け補足"* && ${rule_agy} != *"Claude 向け補足"* ]]; then
  ok "render-rule agy が条件ブロック展開後に Antigravity frontmatter へ変換する"
else
  ng "render-rule agy の結果が不正" "${rule_agy}"
fi

# 6. @host: (ホストの値で出し分ける)
cat <<'EOF' >"${work}/host.md"
---
name: pjp-h
description: >-
  <!-- @host: onePassword -->
  1Password で
  <!-- @else -->
  1Password なしで
  <!-- @end -->
---

<!-- @host: onePassword -->
on の本文
<!-- @else -->
off の本文
<!-- @end -->

<!-- @host: !onePassword -->
off だけ
<!-- @end -->
EOF
assert_eq "@host: on" "$(bash "${script}" render --agent claude --host onePassword "${work}/host.md")" $'---\nname: pjp-h\ndescription: >-\n  1Password で\n---\n\non の本文'
assert_eq "@host: off (--host '')" "$(bash "${script}" render --agent codex --host '' "${work}/host.md")" $'---\nname: pjp-h\ndescription: >-\n  1Password なしで\n---\n\noff の本文\n\noff だけ'
assert_eq "@host: , とタブで区切っても 1 つ" "$(printf '<!-- @host:\t!onePassword, -->\nx\n<!-- @end -->\n' | bash "${script}" render --agent agy --host ',' -)" "x"
if bash "${script}" render --agent claude "${work}/host.md" >/dev/null 2>&1; then
  ng "--host なしの @host が通ってしまった"
else
  ok "--host なしの @host を拒否"
fi
if bash "${script}" render --agent claude --host nope "${work}/host.md" >/dev/null 2>&1; then
  ng "--host の未知の条件が通ってしまった"
else
  ok "--host の未知の条件を拒否"
fi
if bash "${script}" check "${work}/host.md" 2>/dev/null; then
  ok "check が @host のある文書を通す"
else
  ng "check が @host のある文書を落とした"
fi
printf '<!-- @host: onePassword -->\nx\n<!-- @elif-agent: agy -->\ny\n<!-- @end -->\n' >"${work}/host_bad.md"
if bash "${script}" check "${work}/host_bad.md" >/dev/null 2>&1; then
  ng "check が @host の中の @elif-agent を通してしまった"
else
  ok "check が @host の中の @elif-agent を落とす"
fi
mkdir -p "${work}/src/pjp-h/references"
cp "${work}/host.md" "${work}/src/pjp-h/SKILL.md"
printf '<!-- @host: !onePassword -->\nref off\n<!-- @end -->\nref\n' >"${work}/src/pjp-h/references/r.md"
bash "${script}" build-skill --agent claude --src "${work}/src/pjp-h" --dest "${work}/out/pjp-h" --host ''
assert_eq "build-skill --host '' の references" "$(cat "${work}/out/pjp-h/references/r.md")" $'ref off\nref'
if bash "${script}" build-skill --agent claude --src "${work}/src/pjp-h" --dest "${work}/out/pjp-h2" >/dev/null 2>&1; then
  ng "build-skill が --host なしの @host を通してしまった"
else
  ok "build-skill が --host なしの @host で落ちる"
fi
printf -- '---\ndescription: r\n---\n<!-- @host: onePassword -->\nop\n<!-- @end -->\nbody\n' >"${work}/host_rule.md"
assert_eq "render-rule --host onePassword" "$(bash "${script}" render-rule --agent claude --host onePassword "${work}/host_rule.md")" $'---\ndescription: r\n---\nop\nbody'

# 7. host-features
printf '{"group":"minimum","tools":{"claude":true,"onePassword":false},"version":2}\n' >"${work}/group_off.json"
printf '{"group":"all","tools":{"claude":true,"onePassword":true},"version":2}\n' >"${work}/group_on.json"
assert_eq "host-features off" "$(bash "${script}" host-features "${work}/group_off.json")" ""
assert_eq "host-features on" "$(bash "${script}" host-features "${work}/group_on.json")" "onePassword"
assert_eq "host-features 無いファイルは on" "$(bash "${script}" host-features "${work}/nope.json")" "onePassword"

echo
echo "結果: ${pass} 件成功 / ${fail} 件失敗"
((fail == 0))
