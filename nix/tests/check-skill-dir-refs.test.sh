#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/check-skill-dir-refs.sh の振る舞いを、使い捨ての skill のディレクトリで確かめる。
#
#   bash nix/tests/check-skill-dir-refs.test.sh [<script のパス>]
#
# flake の checks (check-skill-dir-refs-test) が Nix のサンドボックスで流す。使うのは bash・coreutils・grep だけ。
#
# ## 確かめること
#
#   - SKILL.md と references/**/*.md (入れ子も) の、写さないディレクトリ (skill の直下の references でないディレクトリ) を
#     相対パスで指す所を、ファイルと行番号付きで全部出して exit 1。数える書き方は、`scripts/x.sh`・`./scripts/x.sh`・
#     ディレクトリを指す `assets/panel/`・glob の `scripts/*.sh`・fenced code block の中・文の終わりの . の付いたもの
#   - 数えないもの: `@SKILL_DIR@/scripts/x.sh`・repo の root からのパス (`nix/…/pjp-a/scripts/x.sh`)・`$dir/assets/x`・
#     `../scripts/x`・skill の中に無いもの (`assets/hub/x.json`・写さないディレクトリを持たない skill の `scripts/x`)・
#     ディレクトリの名前だけのもの (`scripts/ を直す`)・references の下を指すもの・SKILL.md と references の外の md。
#     数えないものだけなら、見た文書の数を出して exit 0
#   - 引数を省けば、script の隣の nix/files/claude/skills を見る (この repo の skill は通る。隣に無い所 (flake の checks) では
#     このケースを飛ばす)
#   - 無いディレクトリ・知らない引数・2 つ以上のディレクトリは exit 2。--help は使い方を出して exit 0
#   - script に実行ビットがある (CI の lint ジョブが ./nix/scripts/check-skill-dir-refs.sh で直に呼ぶ)

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/check-skill-dir-refs.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/check-skill-dir-refs-test.XXXXXX")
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

# $1: ケースの名前、残り: script の引数。<work>/<ケース>.out・.err・.rc に残す
run() {
  local name=$1
  shift
  "${BASH}" "${script}" "$@" >"${work}/${name}.out" 2>"${work}/${name}.err"
  echo $? >"${work}/${name}.rc"
}
rc_of() { cat "${work}/$1.rc"; }

# 1. 数えるもの・数えないもの
s="${work}/skills1"
mkdir -p "${s}/pjp-a/scripts" "${s}/pjp-a/assets/panel" "${s}/pjp-a/references/sub" "${s}/pjp-b"
touch "${s}/pjp-a/scripts/x.sh" "${s}/pjp-a/assets/panel/a.svg" "${s}/pjp-a/references/r.md"
cat >"${s}/pjp-a/SKILL.md" <<'EOS'
---
name: pjp-a
description: a
---
1 `scripts/x.sh` を流す
2 ./scripts/x.sh も
3 雛形 (`assets/panel/`) を写す
4 `@SKILL_DIR@/scripts/x.sh` は通る
5 nix/files/claude/skills/pjp-a/scripts/x.sh は通る
6 "$dir/assets/panel" は通る
7 ../scripts/x.sh は通る
8 `assets/hub/settings.json` は無いので通る
9 scripts/ を直したとき
10 `references/r.md` は写る
```sh
scripts/x.sh -f png
```
12 最後は scripts/x.sh.
EOS
cat >"${s}/pjp-a/references/sub/deep.md" <<'EOS'
`scripts/*.sh` はもともと
`scripts/nothing-*.zz` は当たらない
EOS
cat >"${s}/pjp-a/README.md" <<'EOS'
`scripts/x.sh` は SKILL.md でも references でもないので見ない
EOS
cat >"${s}/pjp-b/SKILL.md" <<'EOS'
---
name: pjp-b
description: b
---
`scripts/x.sh` はこの skill に無い
EOS
run c1 "${s}"
want="${s}/pjp-a/SKILL.md:5: scripts/x.sh (@SKILL_DIR@/scripts/x.sh と書く)
${s}/pjp-a/SKILL.md:6: scripts/x.sh (@SKILL_DIR@/scripts/x.sh と書く)
${s}/pjp-a/SKILL.md:7: assets/panel/ (@SKILL_DIR@/assets/panel/ と書く)
${s}/pjp-a/SKILL.md:16: scripts/x.sh (@SKILL_DIR@/scripts/x.sh と書く)
${s}/pjp-a/SKILL.md:18: scripts/x.sh (@SKILL_DIR@/scripts/x.sh と書く)
${s}/pjp-a/references/sub/deep.md:1: scripts/*.sh (@SKILL_DIR@/scripts/*.sh と書く)"
if [[ $(rc_of c1) == 1 && $(cat "${work}/c1.out") == "${want}" ]]; then
  ok "数えるものを全部、行番号付きで出して exit 1 (数えないものは出さない)"
else
  ng "数えるもの・数えないもの" "rc=$(rc_of c1)"$'\n'"$(cat "${work}/c1.out" "${work}/c1.err")"
fi
if grep -q "6 件" "${work}/c1.err"; then
  ok "件数を stderr に出す"
else
  ng "件数を stderr に出す" "$(cat "${work}/c1.err")"
fi

# 2. 数えないものだけなら exit 0
s="${work}/skills2"
mkdir -p "${s}/pjp-a/scripts"
touch "${s}/pjp-a/scripts/x.sh"
# shellcheck disable=SC2016 # ` は文字のまま書く
printf -- '---\nname: pjp-a\ndescription: a\n---\n`@SKILL_DIR@/scripts/x.sh`\n' >"${s}/pjp-a/SKILL.md"
run c2 "${s}"
if [[ $(rc_of c2) == 0 ]] && grep -q "文書 1 本" "${work}/c2.out"; then
  ok "数えないものだけなら、見た文書の数を出して exit 0"
else
  ng "exit 0" "rc=$(rc_of c2)"$'\n'"$(cat "${work}/c2.out" "${work}/c2.err")"
fi

# 3. 引数を省けば、この repo の skill を見て通る (flake の checks では script だけが store にあり、隣に skill が無いので飛ばす)
if [[ ! -d "$(dirname "${script}")/../files/claude/skills" ]]; then
  echo "  skip 引数を省いたとき (script の隣に nix/files/claude/skills が無い)"
elif run c3 && [[ $(rc_of c3) == 0 ]]; then
  ok "引数を省けば nix/files/claude/skills を見て、この repo の skill は通る"
else
  ng "この repo の skill" "rc=$(rc_of c3)"$'\n'"$(cat "${work}/c3.out" "${work}/c3.err")"
fi

# 4. 引数の誤り
run c4a "${work}/nothing"
run c4b --nope
run c4c "${work}/skills1" "${work}/skills2"
run c4d --help
if [[ $(rc_of c4a) == 2 && $(rc_of c4b) == 2 && $(rc_of c4c) == 2 ]]; then
  ok "無いディレクトリ・知らない引数・2 つのディレクトリは exit 2"
else
  ng "引数の誤り" "rc=$(rc_of c4a) $(rc_of c4b) $(rc_of c4c)"
fi
if [[ $(rc_of c4d) == 0 ]] && grep -q "使い方" "${work}/c4d.out"; then
  ok "--help は使い方を出して exit 0"
else
  ng "--help" "rc=$(rc_of c4d)"
fi

# 5. 実行ビット
if [[ -x ${script} ]]; then
  ok "script に実行ビットがある"
else
  ng "script に実行ビットがある" "${script}"
fi

echo "pass=${pass} fail=${fail}"
((fail == 0))
