#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-claude-mq-trust.sh (Claude Code の既存 .claude.json への pjp mq 専用ワーカーディレクトリ事前 trust 追記)
# を、使い捨ての HOME で確かめる。
#
#   bash nix/tests/bootstrap-claude-mq-trust.test.sh [<nix/scripts のパス>]
#
# flake の checks (bootstrap-claude-mq-trust-test) が Nix のサンドボックスで流す。
#
# ## 確かめること
#
#   - 既存の通常ファイル ~/.claude.json と全アカウント (claude-accounts.json 既定 + accounts.json 登録分) の ~/.claude-<名前>/.claude.json だけに
#     .projects[$dir].hasTrustDialogAccepted = true を追記し、未存在のファイルは新規作成しない
#   - 既存のトップレベルキー・他プロジェクト・対象プロジェクト内の他フィールドと順序を保持する
#   - 既に hasTrustDialogAccepted == true なら書き換えず inode が変わらない (冪等)
#   - --dry-run は何も書かず、知らない引数は exit 2 で落ちる
#   - symlink・ディレクトリ (非ファイル)・壊れた JSON・非 object の projects / エントリは壊さずに警告 (DOTFILES_SETUP_WARNINGS) してスキップする
#   - 並行書き込みを cksum で検知してリトライでマージし、3 回連続競合時は他プロセスの中身を壊さず警告してスキップする
#   - XDG_STATE_HOME が絶対パスならそちら、相対パスなら既定 (~/.local/state/pjp/mq/worker) を使う
#   - setup.sh --list の手順順で order 60 として並び、# tool: claude が効く

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
scripts_dir=${1:-${here}/../scripts}
scripts_dir=$(cd -- "${scripts_dir}" && pwd -P)
script="${scripts_dir}/bootstrap-claude-mq-trust.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-claude-mq-trust-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT
work=$(cd -- "${work}" && pwd -P)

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

run_case() {
  local c=$1
  shift
  : >"${c}/warnings"
  env -u XDG_STATE_HOME HOME="${c}/home" DOTFILES_SETUP_WARNINGS="${c}/warnings" \
    "${BASH}" "${script}" "$@" >"${c}/out" 2>"${c}/err" </dev/null
  echo $? >"${c}/rc"
}

detail() {
  printf 'rc=%s\nout=%s\nerr=%s\nwarnings=%s' \
    "$(cat "$1/rc")" "$(cat "$1/out")" "$(cat "$1/err")" "$(cat "$1/warnings")"
}

warned() {
  local c=$1 want
  shift
  [[ $(cat "${c}/rc") == 0 ]] || return 1
  for want in "$@"; do
    grep -qF -- "${want}" "${c}/err" && grep -qF -- "${want}" "${c}/warnings" || return 1
  done
}

inode_of() {
  stat -c '%i' "$1" 2>/dev/null || stat -f '%i' "$1"
}

echo "== bootstrap-claude-mq-trust.sh: ${script}"

# 1. 未存在時は何も作らない
c="${work}/empty"
mkdir -p "${c}/home/.local/state/dotfiles" "${c}/home/.config/claude-accounts"
printf '["personal","work"]\n' >"${c}/home/.local/state/dotfiles/claude-accounts.json"
printf '{"version":1,"accounts":{"extra":{"mode":"token"}}}\n' >"${c}/home/.config/claude-accounts/accounts.json"
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 ]] \
  && [[ ! -e "${c}/home/.claude.json" ]] \
  && [[ ! -e "${c}/home/.claude-personal/.claude.json" ]] \
  && [[ ! -e "${c}/home/.claude-work/.claude.json" ]] \
  && [[ ! -e "${c}/home/.claude-extra/.claude.json" ]] \
  && [[ ! -s "${c}/err" ]]; then
  ok "未存在の .claude.json は新規作成しない"
else
  ng "未存在" "$(detail "${c}")"
fi

# 2. 既存ファイル (~/.claude.json・personal・extra) のみ更新、work は未作成のまま維持、順序・他フィールド保持、--dry-run 非書き込み
c="${work}/multi"
mkdir -p "${c}/home/.local/state/dotfiles" "${c}/home/.config/claude-accounts" \
  "${c}/home/.claude-personal" "${c}/home/.claude-extra"
printf '["personal","work"]\n' >"${c}/home/.local/state/dotfiles/claude-accounts.json"
printf '{"version":1,"accounts":{"extra":{"mode":"token"}}}\n' >"${c}/home/.config/claude-accounts/accounts.json"
want_dir="${c}/home/.local/state/pjp/mq/worker"

cat >"${c}/home/.claude.json" <<EOF
{
  "zTop": 1,
  "projects": {
    "/home/example/other": {
      "hasTrustDialogAccepted": true
    },
    "${want_dir}": {
      "allowedTools": ["Read"],
      "hasTrustDialogAccepted": false,
      "lastCost": 0.5
    }
  },
  "aTop": "keep"
}
EOF
printf '{"hasCompletedOnboarding":true}\n' >"${c}/home/.claude-personal/.claude.json"
printf '{"projects":{"%s":{"hasTrustDialogAccepted":true}}}\n' "${want_dir}" >"${c}/home/.claude-extra/.claude.json"

before_bare=$(cat "${c}/home/.claude.json")
ino_extra=$(inode_of "${c}/home/.claude-extra/.claude.json")

run_case "${c}" --dry-run
if [[ $(cat "${c}/rc") == 0 && $(cat "${c}/home/.claude.json") == "${before_bare}" ]] \
  && grep -qF '[dry-run]' "${c}/out"; then
  ok "--dry-run は何も書かない"
else
  ng "--dry-run" "$(detail "${c}")"
fi

run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && ! -s "${c}/err" ]] \
  && [[ ! -e "${c}/home/.claude-work/.claude.json" ]] \
  && [[ $(jq -r 'keys_unsorted | join(",")' "${c}/home/.claude.json") == "zTop,projects,aTop" ]] \
  && [[ $(jq -r --arg d "${want_dir}" '.projects[$d] | keys_unsorted | join(",")' "${c}/home/.claude.json") == "allowedTools,hasTrustDialogAccepted,lastCost" ]] \
  && [[ $(jq -r --arg d "${want_dir}" '.projects[$d].hasTrustDialogAccepted' "${c}/home/.claude.json") == "true" ]] \
  && [[ $(jq -r '.projects["/home/example/other"].hasTrustDialogAccepted' "${c}/home/.claude.json") == "true" ]] \
  && [[ $(jq -r '.hasCompletedOnboarding' "${c}/home/.claude-personal/.claude.json") == "true" ]] \
  && [[ $(jq -r --arg d "${want_dir}" '.projects[$d].hasTrustDialogAccepted' "${c}/home/.claude-personal/.claude.json") == "true" ]] \
  && [[ $(inode_of "${c}/home/.claude-extra/.claude.json") == "${ino_extra}" ]]; then
  ok "既存の通常ファイルだけ順序・他フィールド保持で更新し、既に true のファイルは書き換えない (inode 不変)"
else
  ng "複数アカウント更新" "$(detail "${c}")"$'\n'"bare=$(cat "${c}/home/.claude.json")"$'\n'"personal=$(cat "${c}/home/.claude-personal/.claude.json")"
fi

# 2 回目で ~/.claude.json の inode が変わらない (冪等)
ino_bare=$(inode_of "${c}/home/.claude.json")
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && $(inode_of "${c}/home/.claude.json") == "${ino_bare}" ]] \
  && grep -qF '登録済みです' "${c}/out"; then
  ok "2 回目は冪等でファイルを書き換えない (inode 不変)"
else
  ng "冪等性" "$(detail "${c}")"
fi

# 3. symlink・ディレクトリ・壊れた JSON・非 object projects/entry は壊さず警告スキップ
c="${work}/safe"
mkdir -p "${c}/home/.local/state/dotfiles" "${c}/home/.config/claude-accounts" \
  "${c}/home/.claude-personal" "${c}/home/.claude-work" "${c}/home/.claude-bad" "${c}/home/.claude-schema"
printf '["personal","work"]\n' >"${c}/home/.local/state/dotfiles/claude-accounts.json"
printf '{"version":1,"accounts":{"bad":{"mode":"token"},"schema":{"mode":"token"}}}\n' >"${c}/home/.config/claude-accounts/accounts.json"

printf '{"keep":1}\n' >"${c}/target.json"
ln -s "${c}/target.json" "${c}/home/.claude.json"
mkdir -p "${c}/home/.claude-personal/.claude.json"
printf 'not json\n' >"${c}/home/.claude-work/.claude.json"
printf '{"projects":[]}\n' >"${c}/home/.claude-bad/.claude.json"
printf '{"projects":{"%s":"bad"}}\n' "${c}/home/.local/state/pjp/mq/worker" >"${c}/home/.claude-schema/.claude.json"

run_case "${c}"
if warned "${c}" "が symlink なので触りません" "が通常のファイルではないので触りません" \
  "が JSON の object として読めないので触りません" "の projects が object ではないので触りません" "が object ではないので触りません" \
  && [[ -L "${c}/home/.claude.json" && $(cat "${c}/target.json") == '{"keep":1}' ]] \
  && [[ -d "${c}/home/.claude-personal/.claude.json" ]] \
  && [[ $(cat "${c}/home/.claude-work/.claude.json") == 'not json' ]] \
  && [[ $(cat "${c}/home/.claude-bad/.claude.json") == '{"projects":[]}' ]]; then
  ok "symlink・非ファイル・破損 JSON・スキーマ異常は壊さず警告してスキップする"
else
  ng "安全スキップ" "$(detail "${c}")"
fi

# 4. 並行書き込みリトライ (1 回競合→再読込マージ成功 / 3 回連続競合→壊さず警告スキップ)
real_jq=$(type -P jq)
c="${work}/race-recover"
mkdir -p "${c}/home" "${c}/bin"
printf '{"userID":"u1"}\n' >"${c}/home/.claude.json"
printf '0\n' >"${c}/count"
cat >"${c}/bin/jq" <<EOF
#!${BASH}
"${real_jq}" "\$@"
rc=\$?
for a in "\$@"; do
  if [[ \${a} == *'hasTrustDialogAccepted: true'* ]]; then
    n=\$(cat "${c}/count")
    n=\$((n + 1))
    printf '%s\n' "\${n}" >"${c}/count"
    if [[ \${n} -eq 1 ]]; then
      printf '{"userID":"u1","numStartups":3}\n' >"${c}/home/.claude.json"
    fi
  fi
done
exit "\${rc}"
EOF
chmod +x "${c}/bin/jq"
: >"${c}/warnings"
env -u XDG_STATE_HOME HOME="${c}/home" PATH="${c}/bin:${PATH}" DOTFILES_SETUP_WARNINGS="${c}/warnings" \
  "${BASH}" "${script}" >"${c}/out" 2>"${c}/err" </dev/null
echo $? >"${c}/rc"
want_dir_r="${c}/home/.local/state/pjp/mq/worker"
if [[ $(cat "${c}/rc") == 0 && $(cat "${c}/count") == 2 && ! -s "${c}/err" ]] \
  && [[ $(jq -r '.numStartups' "${c}/home/.claude.json") == "3" ]] \
  && [[ $(jq -r --arg d "${want_dir_r}" '.projects[$d].hasTrustDialogAccepted' "${c}/home/.claude.json") == "true" ]]; then
  ok "入れ替え直前の並行書き込みを検知して再読込し両方マージできる"
else
  ng "並行リトライ成功" "$(detail "${c}")"$'\n'"count=$(cat "${c}/count") body=$(cat "${c}/home/.claude.json")"
fi

c="${work}/race-busy"
mkdir -p "${c}/home" "${c}/bin"
printf '{"n":0}\n' >"${c}/home/.claude.json"
printf '0\n' >"${c}/count"
cat >"${c}/bin/jq" <<EOF
#!${BASH}
"${real_jq}" "\$@"
rc=\$?
for a in "\$@"; do
  if [[ \${a} == *'hasTrustDialogAccepted: true'* ]]; then
    n=\$(cat "${c}/count")
    n=\$((n + 1))
    printf '%s\n' "\${n}" >"${c}/count"
    printf '{"n":%s}\n' "\${n}" >"${c}/home/.claude.json"
  fi
done
exit "\${rc}"
EOF
chmod +x "${c}/bin/jq"
: >"${c}/warnings"
env -u XDG_STATE_HOME HOME="${c}/home" PATH="${c}/bin:${PATH}" DOTFILES_SETUP_WARNINGS="${c}/warnings" \
  "${BASH}" "${script}" >"${c}/out" 2>"${c}/err" </dev/null
echo $? >"${c}/rc"
if warned "${c}" "が書き換わり続けている" \
  && [[ $(cat "${c}/count") == 3 && $(cat "${c}/home/.claude.json") == '{"n":3}' ]]; then
  ok "3 回連続競合時は他プロセスの中身を壊さず警告してスキップする"
else
  ng "3 回競合スキップ" "$(detail "${c}")"$'\n'"count=$(cat "${c}/count") body=$(cat "${c}/home/.claude.json")"
fi

# 5. XDG_STATE_HOME (絶対パス / 相対パスフォールバック)
c="${work}/xdg"
mkdir -p "${c}/home"
printf '{}\n' >"${c}/home/.claude.json"
custom_state="${c}/custom-state"
: >"${c}/warnings"
env HOME="${c}/home" XDG_STATE_HOME="${custom_state}" DOTFILES_SETUP_WARNINGS="${c}/warnings" \
  "${BASH}" "${script}" >"${c}/out" 2>"${c}/err" </dev/null
echo $? >"${c}/rc"
if [[ $(cat "${c}/rc") == 0 ]] \
  && [[ $(jq -r --arg d "${custom_state}/pjp/mq/worker" '.projects[$d].hasTrustDialogAccepted' "${c}/home/.claude.json") == "true" ]]; then
  ok "XDG_STATE_HOME が絶対パスのときは <XDG_STATE_HOME>/pjp/mq/worker を使う"
else
  ng "XDG_STATE_HOME 絶対パス" "$(detail "${c}") body=$(cat "${c}/home/.claude.json")"
fi
env HOME="${c}/home" XDG_STATE_HOME="relative/state" DOTFILES_SETUP_WARNINGS="${c}/warnings" \
  "${BASH}" "${script}" >"${c}/out" 2>"${c}/err" </dev/null
echo $? >"${c}/rc"
if [[ $(cat "${c}/rc") == 0 ]] \
  && [[ $(jq -r --arg d "${c}/home/.local/state/pjp/mq/worker" '.projects[$d].hasTrustDialogAccepted' "${c}/home/.claude.json") == "true" ]] \
  && [[ $(jq -r --arg d "${custom_state}/pjp/mq/worker" '.projects[$d].hasTrustDialogAccepted' "${c}/home/.claude.json") == "true" ]]; then
  ok "XDG_STATE_HOME が相対パスのときは既定 ~/.local/state/pjp/mq/worker へフォールバックする"
else
  ng "XDG_STATE_HOME 相対パス" "$(detail "${c}") body=$(cat "${c}/home/.claude.json")"
fi

# 6. 知らない引数は exit 2
c="${work}/bad-arg"
mkdir -p "${c}/home"
run_case "${c}" --unknown
if [[ $(cat "${c}/rc") == 2 ]]; then
  ok "知らない引数は exit 2 で落ちる"
else
  ng "知らない引数" "$(detail "${c}")"
fi

# 7. setup.sh の手順順で order 60 として並び、# tool: claude を持つ
o="${work}/order"
mkdir -p "${o}/repo/nix/scripts" "${o}/repo/nix/hosts" "${o}/home"
for f in setup.sh bootstrap-claude-accounts.sh bootstrap-claude-mq-trust.sh bootstrap-mq-config.sh; do
  cp -- "${scripts_dir}/${f}" "${o}/repo/nix/scripts/${f}"
done
printf '{ mkHome }:\n{\n  testhost = mkHome {\n    username = "test";\n  };\n}\n' >"${o}/repo/nix/hosts/default.nix"
listed=$(env HOME="${o}/home" TMPDIR="${work}" "${BASH}" "${o}/repo/nix/scripts/setup.sh" --list 2>&1 </dev/null)
ids=$(awk '$1 ~ /^bootstrap-/ { print $1 }' <<<"${listed}")
if [[ ${ids} == $'bootstrap-claude-accounts\nbootstrap-claude-mq-trust\nbootstrap-mq-config' ]] \
  && grep -q '^# tool: claude ' "${script}"; then
  ok "setup の手順の並びで order 60 の辞書順に入り、# tool: claude を持つ"
else
  ng "setup の手順の並び" "${listed}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
