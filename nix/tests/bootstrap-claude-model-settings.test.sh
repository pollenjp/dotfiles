#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-claude-model-settings.sh の振る舞いを、使い捨ての HOME で確かめる。
#
#   bash nix/tests/bootstrap-claude-model-settings.test.sh [<bootstrap-claude-model-settings.sh のパス>]
#
# flake の checks (bootstrap-claude-model-settings-test) が Nix のサンドボックスで流す。
# 使うのは bash・jq・coreutils だけ。
#
# ## 確かめること
#
#   - 生成ファイルの値を settings.json の modelSettings.<モデル>.<キー> へ書き、同じモデルのほかのキー・
#     ほかのモデル・settings.json の他のキーは残す。再実行では変わらない
#   - 違う値 (Claude Code の選択で下げた窓など) は書いた値に戻し、元の値を出す
#   - repo の model-settings.json は claude-opus-5-6 (agent-selector の既定) と claude-opus-5-5 の autoCompactWindow を 1000000 にする
#   - settings.json が無ければ作る。生成ファイルが無ければ警告して飛ばし (exit 0)、settings.json が壊れている・
#     生成ファイルの形が違う・modelSettings が object でないときは書かずに落ちる (exit 1)
#   - settings.json の隣に中間ファイルを残さない
#   - setup から走るとき (DOTFILES_SETUP_WARNINGS がある) は、生成ファイルが無くて飛ばす警告を
#     続きの行ごと setup の最後のまとめ用のファイルにも残す

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-claude-model-settings.sh}
repo_json=${2:-${here}/../files/claude/model-settings.json}
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-claude-model-settings-test.XXXXXX")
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

gen='{"claude-opus-5-5":{"autoCompactWindow":1000000},"claude-sonnet-x":{"autoCompactWindow":800000}}'

# 1 ケースぶんの HOME を作る。$2: settings.json の中身 (空なら作らない)、$3: 生成ファイル (空なら作らない)
new_home() {
  local h="${work}/$1"
  mkdir -p "${h}/.claude" "${h}/.local/state/dotfiles"
  if [[ -n $2 ]]; then printf '%s\n' "$2" >"${h}/.claude/settings.json"; fi
  if [[ -n $3 ]]; then printf '%s\n' "$3" >"${h}/.local/state/dotfiles/claude-model-settings.json"; fi
  echo "${h}"
}

run() {
  local h=$1
  env HOME="${h}" "${BASH}" "${script}" >"${h}/out" 2>"${h}/err"
  echo $? >"${h}/rc"
}

rc() { cat "$1/rc"; }
settings_of() { jq -cS . "$1/.claude/settings.json"; }
same() { [[ $(jq -cS . <<<"$1") == "$(jq -cS . <<<"$2")" ]]; }
leftovers() { find "$1/.claude" -name 'settings.json.*' | wc -l | tr -d ' '; }

echo "== bootstrap-claude-model-settings.sh: ${script}"

# 1. 値を書き、同じモデルのほかのキー・ほかのモデル・他のキーは残す
h=$(new_home t1 '{"effortLevel":"high","modelSettings":{"claude-opus-5-5":{"effortLevel":"max"},"claude-opus-4-8":{"autoCompactWindow":400000}},"env":{"FOO":"bar"}}' "${gen}")
run "${h}"
want='{"effortLevel":"high","modelSettings":{"claude-opus-5-5":{"effortLevel":"max","autoCompactWindow":1000000},"claude-opus-4-8":{"autoCompactWindow":400000},"claude-sonnet-x":{"autoCompactWindow":800000}},"env":{"FOO":"bar"}}'
if [[ $(rc "${h}") == 0 ]] && same "$(settings_of "${h}")" "${want}"; then
  ok "modelSettings に値を足し、ほかのキー・モデル・他のキーは残す"
else
  ng "modelSettings に値を足し、ほかのキー・モデル・他のキーは残す" "rc=$(rc "${h}") err=$(cat "${h}/err") got=$(settings_of "${h}")"
fi
if grep -q 'claude-opus-5-5.autoCompactWindow: (無し) -> 1000000' "${h}/out"; then
  ok "足したキーを (無し) -> 値 で出す"
else
  ng "足したキーを (無し) -> 値 で出す" "$(cat "${h}/out")"
fi

# 2. 冪等: もう一度流してもファイルは変わらない
before=$(cat "${h}/.claude/settings.json")
run "${h}"
if [[ $(rc "${h}") == 0 && $(cat "${h}/.claude/settings.json") == "${before}" ]] && grep -q '登録済み' "${h}/out"; then
  ok "2 回流しても変わらない (登録済みと出る)"
else
  ng "2 回流しても変わらない" "rc=$(rc "${h}") out=$(cat "${h}/out")"
fi

# 3. 違う値 (選択で下げた窓) は書いた値に戻し、元の値を出す
h=$(new_home t3 '{"modelSettings":{"claude-opus-5-5":{"autoCompactWindow":400000},"claude-sonnet-x":{"autoCompactWindow":800000}}}' "${gen}")
run "${h}"
if [[ $(rc "${h}") == 0 && $(jq '.modelSettings["claude-opus-5-5"].autoCompactWindow' "${h}/.claude/settings.json") == 1000000 ]] \
  && grep -q 'claude-opus-5-5.autoCompactWindow: 400000 -> 1000000' "${h}/out" \
  && ! grep -q 'claude-sonnet-x' "${h}/out"; then
  ok "違う値は戻し、変えたキーだけを元の値とともに出す"
else
  ng "違う値は戻し、変えたキーだけを元の値とともに出す" "rc=$(rc "${h}") out=$(cat "${h}/out")"
fi

# 4. settings.json が無ければ作る
h=$(new_home t4 "" "${gen}")
run "${h}"
if [[ $(rc "${h}") == 0 ]] && same "$(settings_of "${h}")" "{\"modelSettings\":${gen}}"; then
  ok "settings.json が無ければ modelSettings だけの形で作る"
else
  ng "settings.json が無ければ作る" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 5. repo の model-settings.json: claude-opus-5-6 (agent-selector の既定) と claude-opus-5-5 の窓を 1M にする (Claude Code 2.1.354 は
#    5.5 に保存した窓を 5.6 に引き継がない)
h=$(new_home t5 '{}' "$(cat "${repo_json}")")
run "${h}"
if [[ $(rc "${h}") == 0 && $(jq '.modelSettings["claude-opus-5-6"].autoCompactWindow' "${h}/.claude/settings.json") == 1000000 ]] \
  && [[ $(jq '.modelSettings["claude-opus-5-5"].autoCompactWindow' "${h}/.claude/settings.json") == 1000000 ]]; then
  ok "repo の model-settings.json は claude-opus-5-6 と claude-opus-5-5 の autoCompactWindow を 1000000 にする"
else
  ng "repo の model-settings.json" "rc=$(rc "${h}") err=$(cat "${h}/err") got=$(settings_of "${h}")"
fi

# 6. 生成ファイルが無い: 警告して exit 0、settings.json は変えない
h=$(new_home t6 '{"model":"opus"}' "")
before=$(cat "${h}/.claude/settings.json")
run "${h}"
if [[ $(rc "${h}") == 0 && $(cat "${h}/.claude/settings.json") == "${before}" ]] && grep -q 'claude-model-settings.json' "${h}/err"; then
  ok "生成ファイルが無ければ警告して飛ばす (exit 0、変更なし)"
else
  ng "生成ファイルが無ければ警告して飛ばす" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 7. 生成ファイルの形が違う: exit 1、settings.json は変えない
i=0
for bad in '[]' '{"claude-opus-5-5":1000000}' '"x"'; do
  i=$((i + 1))
  h=$(new_home "t7-${i}" '{"model":"opus"}' "${bad}")
  before=$(cat "${h}/.claude/settings.json")
  run "${h}"
  if [[ $(rc "${h}") == 1 && $(cat "${h}/.claude/settings.json") == "${before}" ]]; then
    ok "形の違う生成ファイルは書かずに落ちる: ${bad}"
  else
    ng "形の違う生成ファイルは書かずに落ちる: ${bad}" "rc=$(rc "${h}") out=$(cat "${h}/out")"
  fi
done

# 8. modelSettings (か、その中のモデルの値) が object でない: exit 1、触らない
i=0
for bad in '{"modelSettings":[]}' '{"modelSettings":{"claude-opus-5-5":"x"}}'; do
  i=$((i + 1))
  h=$(new_home "t8-${i}" "${bad}" "${gen}")
  run "${h}"
  if [[ $(rc "${h}") == 1 ]] && same "$(settings_of "${h}")" "${bad}" && grep -q 'map (JSON object)' "${h}/err"; then
    ok "object でない modelSettings には触らずに落ちる: ${bad}"
  else
    ng "object でない modelSettings には触らずに落ちる: ${bad}" "rc=$(rc "${h}") err=$(cat "${h}/err")"
  fi
done

# 9. settings.json が壊れている: exit 1、触らない
h=$(new_home t9 '{"model":' "${gen}")
run "${h}"
if [[ $(rc "${h}") == 1 && $(cat "${h}/.claude/settings.json") == '{"model":' ]] && grep -q '壊れています' "${h}/err"; then
  ok "壊れた settings.json には触らずに落ちる"
else
  ng "壊れた settings.json には触らずに落ちる" "rc=$(rc "${h}") err=$(cat "${h}/err")"
fi

# 10. 中間ファイル (settings.json.XXXXXX) を残さない
if [[ $(leftovers "${work}/t1") == 0 && $(leftovers "${work}/t3") == 0 && $(leftovers "${work}/t9") == 0 ]]; then
  ok "settings.json の隣に中間ファイルを残さない"
else
  ng "settings.json の隣に中間ファイルを残さない" "$(find "${work}" -name 'settings.json.*')"
fi

# 11. setup から走るとき (DOTFILES_SETUP_WARNINGS がある): 生成ファイルが無くて飛ばす警告を、続きの行
#     (先に switch する世代) ごとまとめ用に残す。書けたときは何も残さない
h=$(new_home t11 '{"model":"opus"}' "")
DOTFILES_SETUP_WARNINGS="${h}/warnings" run "${h}"
h2=$(new_home t11b '{"model":"opus"}' "${gen}")
DOTFILES_SETUP_WARNINGS="${h2}/warnings" run "${h2}"
if [[ $(rc "${h}") == 0 && $(head -n 1 "${h}/warnings" 2>/dev/null) == '生成ファイルがありません: '* ]] \
  && grep -qE '^[[:space:]]+model-settings\.json を置く世代へ先に home-manager switch してください' "${h}/warnings" \
  && [[ $(rc "${h2}") == 0 && ! -s ${h2}/warnings ]]; then
  ok "setup から走るとき、生成ファイルが無い警告を続きの行ごとまとめ用に残す (書けたときは残さない)"
else
  ng "生成ファイルが無いときのまとめ" "rc=$(rc "${h}") $(cat "${h}/warnings" 2>/dev/null) / $(cat "${h2}/warnings" 2>/dev/null)"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
