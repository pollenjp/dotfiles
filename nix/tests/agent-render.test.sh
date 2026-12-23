#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/agent-render.sh (pjp-render を呼ぶ薄い口) の動作を確かめる。render の細部は pjp-render の Rust の試験
# (nix/pkgs/pjp-tools/crates/pjp-render) が見るので、ここは口の契約 (前の呼び方のまま使えること) と、pjp-render の探し方を見る。
#
#   bash nix/tests/agent-render.test.sh [<nix/scripts/agent-render.sh のパス>]
#
# PATH に pjp-render が要る (flake の checks は scriptTest が置く)。
#
# ## 確かめること
#
#   - @agent: / @elif-agent: / @else / @end が claude / agy / codex で正しく展開され、3 行以上の連続空行が 1 行の空行に正規化される
#   - fenced code block (``` と ~~~) 内のディレクティブは素通しされ、@SKILL_DIR@ はコードブロック内も含めて置換される
#   - 未知エージェント名・対応しない分岐・@else 後の分岐・EOF 閉じ忘れがすべて非 0 で失敗し、@agent・@host・@private は入れ子にできる
#   - metadata.pjp-targets の省略・単一・複数・エラー (空・未知・重複) と metadata.pjp-public-export が正しく判定される
#   - build-skill が SKILL.md・references/**・pjp-env.txt だけを実体出力し、scripts/ や assets/ をコピーしない
#   - render-rule が claude では条件ブロック展開のみ、agy では条件ブロック展開後に Antigravity frontmatter 変換を行う
#   - @host: が --host の値 (on の条件の名前を空白で) で出し分けられ (frontmatter の description の中・! の否定・
#     build-skill・render-rule も)、--host が無い・未知の条件・@host の構文の誤りで落ちる。@private は --visibility で出し分け、無ければ落ちる。
#     check が全部の組み合わせで確かめる
#   - @include を今のファイルの dir からの相対パスで読み、skill の dir の外は落とす
#   - host-features が group.json の tools と、隣の video-offer.json の autoStart から --host の字を出す (無い・読めないときは onePassword だけ)
#   - export-public が private な skill から印つきで public な写しを作る (印が無ければ落ちる)
#   - pjp-render の探し方: PJP_RENDER を先に使い (which で出す)、起こせなければ 1。PATH にも nix にも無ければ、入れ方を出して 1
#   - source の pjp-render を PATH の pjp-render より先に使う (偽の nix で確かめる): dotfiles の checkout では、変更が無ければ HEAD の
#     commit の tree だけを読む git+file (shallow=1) を作り、nix/pkgs/pjp-tools の tree の hash で控えて 2 回目は作らない。commit して
#     いない変更があれば、git が追うファイルと ignore に当たらない新しいファイルだけを一時 dir に写して (gitignore した target/ は写さない)
#     作り、その中身ごとに控えて、一時 dir を消す。
#     nix/scripts だけの checkout では github:pollenjp/dotfiles/<commit>?dir=nix#pjp-render を作って commit で控える。nix で作れなければ
#     PATH の exe を使わずに 1。nix が無ければ PATH の exe を使い、版が違いうると知らせる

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
  $'<!-- @host: !onePassword -->\nunclosed'
  $'<!-- @private -->\na\n<!-- @elif-agent: agy -->\nb\n<!-- @end -->'
  $'<!-- @private x -->\na\n<!-- @end -->'
  $'<!-- @host: devTracker privateSkills -->\na\n<!-- @end -->'
  $'<!-- @include: -->'
)
i=0
for body in "${err_cases[@]}"; do
  i=$((i + 1))
  printf '%s\n' "${body}" >"${work}/err_${i}.md"
  if bash "${script}" render --agent claude --host onePassword --visibility private "${work}/err_${i}.md" >/dev/null 2>&1; then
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
printf '{"group":"all","tools":{"claude":true,"onePassword":true,"privateSkills":true,"devTracker":true},"version":2}\n' >"${work}/group_on.json"
assert_eq "host-features off" "$(bash "${script}" host-features "${work}/group_off.json")" ""
assert_eq "host-features on (tools の 3 条件)" "$(bash "${script}" host-features "${work}/group_on.json")" "onePassword privateSkills devTracker"
mkdir -p "${work}/state"
cp "${work}/group_off.json" "${work}/state/group.json"
printf '{"autoStart":true}\n' >"${work}/state/video-offer.json"
assert_eq "host-features の videoAutoStart は隣の video-offer.json" "$(bash "${script}" host-features "${work}/state/group.json")" "videoAutoStart"
assert_eq "host-features 無いファイルは onePassword だけ" "$(bash "${script}" host-features "${work}/nope.json")" "onePassword"

# 8. 入れ子・@private・@host・@include
cat <<'EOF' >"${work}/nest.md"
<!-- @agent: claude -->
<!-- @private -->
<!-- @host: devTracker -->
claude private dt
<!-- @else -->
claude private no-dt
<!-- @end -->
<!-- @else -->
claude public
<!-- @end -->
<!-- @end -->
<!-- @host: !privateSkills -->
no private skills
<!-- @end -->
EOF
assert_eq "入れ子 (private・devTracker on)" "$(bash "${script}" render --agent claude --host 'devTracker,privateSkills' --visibility private "${work}/nest.md")" "claude private dt"
assert_eq "入れ子 (public・全部 off)" "$(bash "${script}" render --agent claude --host '' --visibility public "${work}/nest.md")" $'claude public\nno private skills'
if bash "${script}" render --agent claude --host '' "${work}/nest.md" >/dev/null 2>&1; then
  ng "--visibility なしの @private が通ってしまった"
else
  ok "--visibility なしの @private を拒否"
fi
mkdir -p "${work}/src/pjp-inc/references"
printf -- '---\nname: pjp-inc\ndescription: inc\n---\n<!-- @include: references/part.md -->\n' >"${work}/src/pjp-inc/SKILL.md"
printf '<!-- @agent: codex -->\ncodex part @SKILL_DIR@\n<!-- @end -->\n' >"${work}/src/pjp-inc/references/part.md"
assert_eq "@include を今のファイルの dir から読む" "$(bash "${script}" render --agent codex --skill-dir /s "${work}/src/pjp-inc/SKILL.md")" $'---\nname: pjp-inc\ndescription: inc\n---\ncodex part /s'
printf 'outside\n' >"${work}/src/outside.md"
printf '<!-- @include: ../../outside.md -->\n' >"${work}/src/pjp-inc/references/escape.md"
if bash "${script}" render --agent codex "${work}/src/pjp-inc/references/escape.md" >/dev/null 2>&1; then
  ng "skill の dir の外の @include が通ってしまった"
else
  ok "skill の dir の外の @include を拒否"
fi
if bash "${script}" check "${work}/nest.md" "${work}/src/pjp-inc/SKILL.md" 2>/dev/null; then
  ok "check が入れ子・@private・@include のある文書を通す"
else
  ng "check が入れ子・@private・@include のある文書を落とした"
fi

# 9. public-export と export-public
mkdir -p "${work}/private/pjp-pub/scripts"
printf -- '---\nname: pjp-pub\ndescription: p\nmetadata:\n  pjp-public-export: true\n---\n<!-- @private -->\nsecret\n<!-- @end -->\n<!-- @host: onePassword -->\nop\n<!-- @end -->\n' >"${work}/private/pjp-pub/SKILL.md"
printf 'echo\n' >"${work}/private/pjp-pub/scripts/run.sh"
assert_eq "public-export true" "$(bash "${script}" public-export "${work}/private/pjp-pub/SKILL.md")" "true"
assert_eq "public-export 省略は false" "$(bash "${script}" public-export "${work}/src/pjp-inc/SKILL.md")" "false"
bash "${script}" export-public --src "${work}/private/pjp-pub" --dest "${work}/public/pjp-pub" >/dev/null
assert_eq "export-public の SKILL.md" "$(cat "${work}/public/pjp-pub/SKILL.md")" $'---\nname: pjp-pub\ndescription: p\n---\n<!-- Generated by pjp render export-public; do not edit directly. -->\n\n<!-- @host: onePassword -->\nop\n<!-- @end -->'
if [[ -f ${work}/public/pjp-pub/scripts/run.sh ]]; then
  ok "export-public が scripts/ を写す"
else
  ng "export-public が scripts/ を写さなかった"
fi
if bash "${script}" export-public --src "${work}/src/pjp-inc" --dest "${work}/public/pjp-inc" >/dev/null 2>&1; then
  ng "印の無い export-public が通ってしまった"
else
  ok "印の無い export-public を拒否"
fi

# 10. pjp-render の探し方
real=$(command -v pjp-render)
assert_eq "which は PJP_RENDER を出す" "$(PJP_RENDER="${real}" bash "${script}" which)" "${real}"
if PJP_RENDER="${work}/no-such-exe" bash "${script}" which >/dev/null 2>&1; then
  ng "起こせない PJP_RENDER が通ってしまった"
else
  ok "起こせない PJP_RENDER は 1"
fi
# PATH に pjp-render も nix も無い (bash と dirname だけ)
mkdir -p "${work}/bare-bin"
ln -s "$(command -v bash)" "${work}/bare-bin/bash"
ln -s "$(command -v dirname)" "${work}/bare-bin/dirname"
bare_err=$(env -u PJP_RENDER PATH="${work}/bare-bin" HOME="${work}" "${work}/bare-bin/bash" "${script}" targets "${work}/t_default.md" 2>&1 >/dev/null) && bare_rc=0 || bare_rc=$?
if ((bare_rc == 1)) && [[ ${bare_err} == *"pjp-render が見つかりません"* ]]; then
  ok "pjp-render も nix も無ければ、入れ方を出して 1"
else
  ng "pjp-render も nix も無いとき" "rc=${bare_rc} err=${bare_err}"
fi

# 11. source の pjp-render を PATH の pjp-render より先に使う (偽の nix と、偽の PATH の pjp-render)
srcbin="${work}/src-bin"
mkdir -p "${srcbin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
printf '%s\n' "$*" >>"${FAKE_NIX_LOG}"
# path: の参照なら、渡された dir のファイルの並びと Cargo.toml の中身を控える (build の後に一時 dir が消えるため)
ref=${!#}
if [[ ${ref} == path:* ]]; then
  d=${ref#path:}
  d=${d%%#*}
  (cd "${d}" && find . \( -type f -o -type l \) | LC_ALL=C sort) >"${FAKE_NIX_LOG}.files"
  cat "${d}/pkgs/pjp-tools/Cargo.toml" >"${FAKE_NIX_LOG}.cargo" 2>/dev/null || true
fi
if [[ -n ${FAKE_NIX_FAIL:-} ]]; then
  echo "error: 偽の nix の build の誤り" >&2
  exit 1
fi
n=$(wc -l <"${FAKE_NIX_LOG}")
out="${FAKE_NIX_STORE}/out-${n//[[:space:]]/}"
mkdir -p "${out}/bin"
printf '#!%s\necho from-source\n' "${BASH}" >"${out}/bin/pjp-render"
chmod +x "${out}/bin/pjp-render"
printf '%s\n' "${out}"
EOF
} >"${srcbin}/nix"
printf '#!%s\necho from-path\n' "${BASH}" >"${srcbin}/pjp-render"
chmod +x "${srcbin}/nix" "${srcbin}/pjp-render"
nix_log="${work}/nix.log"
: >"${nix_log}"
nix_calls() { wc -l <"${nix_log}" | tr -d '[:space:]'; }
run_src() {
  env -u PJP_RENDER PATH="${srcbin}:${PATH}" HOME="${work}" XDG_CACHE_HOME="${work}/cache" \
    FAKE_NIX_LOG="${nix_log}" FAKE_NIX_STORE="${work}/store" "${BASH}" "$@"
}
gitc() { git -c user.name=t -c user.email=t@example.invalid "$@"; }

# dotfiles の checkout (nix/flake.nix がある)
dot="${work}/dot"
mkdir -p "${dot}/nix/scripts" "${dot}/nix/pkgs/pjp-tools"
cp "${script}" "${dot}/nix/scripts/agent-render.sh"
printf '{ }\n' >"${dot}/nix/flake.nix"
printf '[workspace]\n' >"${dot}/nix/pkgs/pjp-tools/Cargo.toml"
# gitignore した build の残り (store に写してはいけない)
printf 'nix/pkgs/pjp-tools/target/\n' >"${dot}/.gitignore"
mkdir -p "${dot}/nix/pkgs/pjp-tools/target"
printf 'build output\n' >"${dot}/nix/pkgs/pjp-tools/target/big.bin"
gitc -C "${dot}" init --quiet
gitc -C "${dot}" add -A
gitc -C "${dot}" commit --quiet -m init
dot_top=$(cd "${dot}" && pwd -P)
dot_rev=$(git -C "${dot}" rev-parse HEAD)
first=$(run_src "${dot}/nix/scripts/agent-render.sh" which 2>/dev/null)
if [[ ${first} == "${work}/store/out-1/bin/pjp-render" && $(nix_calls) == 1 ]] \
  && grep -qxF -- "--extra-experimental-features nix-command flakes build --no-link --print-out-paths git+file://${dot_top}?dir=nix&rev=${dot_rev}&shallow=1#pjp-render" "${nix_log}"; then
  ok "dotfiles の checkout では、PATH の pjp-render より先に、HEAD の commit の tree だけを読む git+file の pjp-render を作って使う"
else
  ng "dotfiles の checkout の source" "which=${first} calls=$(nix_calls) log=$(cat "${nix_log}")"
fi
again=$(run_src "${dot}/nix/scripts/agent-render.sh" which 2>/dev/null)
assert_eq "同じ tree なら控えを使い、作り直さない" "${again} $(nix_calls)" "${first} 1"
assert_eq "source の pjp-render に引数を渡す" "$(run_src "${dot}/nix/scripts/agent-render.sh" --version 2>/dev/null)" "from-source"
printf '# edited\n' >>"${dot}/nix/pkgs/pjp-tools/Cargo.toml"
printf 'fn new() {}\n' >"${dot}/nix/pkgs/pjp-tools/new.rs"
dirty=$(run_src "${dot}/nix/scripts/agent-render.sh" which 2>/dev/null)
dirty_again=$(run_src "${dot}/nix/scripts/agent-render.sh" which 2>/dev/null)
assert_eq "commit していない変更があれば、その中身で作り直して控える" "${dirty} ${dirty_again} $(nix_calls)" "${work}/store/out-2/bin/pjp-render ${work}/store/out-2/bin/pjp-render 2"
dirty_ref=$(sed -n 2p "${nix_log}")
dirty_dir=${dirty_ref##* path:}
dirty_dir=${dirty_dir%%#*}
if [[ ${dirty_ref} == *" path:"*"/pjp-render-src."*"#pjp-render" && ! -e ${dirty_dir} ]] \
  && grep -qxF './pkgs/pjp-tools/new.rs' "${nix_log}.files" \
  && grep -qxF './flake.nix' "${nix_log}.files" \
  && ! grep -qF 'target' "${nix_log}.files" \
  && grep -qxF '# edited' "${nix_log}.cargo"; then
  ok "変更があれば、git が追うファイルと ignore に当たらない新しいファイルだけを一時 dir に写して作り (gitignore した target/ は写さない)、一時 dir を消す"
else
  ng "変更があるときの写し" "ref=${dirty_ref} dir=${dirty_dir}"$'\n'"files=$(cat "${nix_log}.files" 2>&1)"
fi
printf '# edited again\n' >>"${dot}/nix/pkgs/pjp-tools/Cargo.toml"
fail_err=$(FAKE_NIX_FAIL=1 run_src "${dot}/nix/scripts/agent-render.sh" which 2>&1 >/dev/null) && fail_rc=0 || fail_rc=$?
if ((fail_rc == 1)) && [[ ${fail_err} == *"nix で作れませんでした"* ]]; then
  ok "source から作れなければ、PATH の pjp-render を使わずに 1"
else
  ng "source から作れないとき" "rc=${fail_rc} err=${fail_err}"
fi
# nix が無ければ PATH の pjp-render を使い、版が違いうると知らせる
nonix="${work}/nonix-bin"
mkdir -p "${nonix}"
for c in bash dirname git sha256sum tail mkdir mv; do
  ln -s "$(command -v "${c}")" "${nonix}/${c}"
done
ln -s "${srcbin}/pjp-render" "${nonix}/pjp-render"
nonix_out=$(env -u PJP_RENDER PATH="${nonix}" HOME="${work}" XDG_CACHE_HOME="${work}/cache" "${nonix}/bash" "${dot}/nix/scripts/agent-render.sh" which 2>"${work}/nonix.err") || true
if [[ ${nonix_out} == "${nonix}/pjp-render" ]] && grep -qF 'nix が無いので PATH の pjp-render を使う' "${work}/nonix.err"; then
  ok "nix が無ければ PATH の pjp-render を使い、版が違いうると知らせる"
else
  ng "nix が無いとき" "out=${nonix_out} err=$(cat "${work}/nonix.err")"
fi

# nix/scripts だけの checkout (agent-skills の CI の sparse checkout)
sparse="${work}/sparse"
mkdir -p "${sparse}/nix/scripts"
cp "${script}" "${sparse}/nix/scripts/agent-render.sh"
gitc -C "${sparse}" init --quiet
gitc -C "${sparse}" add -A
gitc -C "${sparse}" commit --quiet -m init
rev=$(git -C "${sparse}" rev-parse HEAD)
before=$(nix_calls)
sp1=$(run_src "${sparse}/nix/scripts/agent-render.sh" which 2>/dev/null)
sp2=$(run_src "${sparse}/nix/scripts/agent-render.sh" which 2>/dev/null)
if [[ ${sp1} == "${sp2}" && ${sp1} == "${work}/store/"*"/bin/pjp-render" && $(nix_calls) == $((before + 1)) ]] \
  && grep -qF "github:pollenjp/dotfiles/${rev}?dir=nix#pjp-render" "${nix_log}"; then
  ok "nix/scripts だけの checkout では、その commit の github の dotfiles の pjp-render を作って commit で控える"
else
  ng "sparse checkout の source" "1=${sp1} 2=${sp2} calls=$(nix_calls) log=$(cat "${nix_log}")"
fi

echo
echo "結果: ${pass} 件成功 / ${fail} 件失敗"
((fail == 0))
