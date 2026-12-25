#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-child-rules.sh (子の運用ルールの既定を pjp child rules sync で配る手順) を、使い捨ての HOME で確かめる。
#
#   bash nix/tests/bootstrap-child-rules.test.sh [<nix のパス> [<本物の pjp のある bin> [<道具の key>]]]
#
# flake の checks (bootstrap-child-rules-test) が、scripts/ と正本 (pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md) だけを
# 取り出した nix/ と、package の pjp と、lib/groups.nix の skills で pjp-hc-child に要る道具の key を渡して流す。省いた引数の確かめは飛ばす。
#
# ## 確かめること
#
#   - この checkout の正本を --source に渡して `pjp child rules sync` を 1 回打ち、出力をそのまま出して 0 で終わる (警告しない)。--dry-run は
#     --dry-run も渡す
#   - 衝突 (終了コード 3) でも 0 で終わり、pjp が出した 2 つのコマンド (--source の付いた形も) を警告と setup の最後のまとめに写す
#   - 前の版の pjp (終了コード 2)・落ちた (1)・pjp が PATH に無い・正本が無いときは、わけを警告して 0 で終わる (setup の残りを止めない)
#   - 知らない引数は、何も打たずに落ちる
#   - 冒頭の `# tool:` が、このルールを読む skill pjp-hc-child を配る道具と同じ
#   - setup の手順の並び (setup.sh --list) で、前の shim の pjp を外す bootstrap-pjp の後に来る
#   - 本物の pjp で通すと、正本が ~/.config/pjp/child-rules.md に入り、手で直したファイルは衝突として残り、写したコマンドをそのまま打てば解ける
#
# 偽の pjp は、引数を $HOME/calls に 1 行で残し、$HOME/reply を出して FAKE_RC で終わる。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
nix_dir=${1:-${here}/..}
real_bin=${2:-}
want_tool=${3:-}
nix_dir=$(cd -- "${nix_dir}" && pwd -P)
if [[ -n ${real_bin} ]]; then
  if [[ ! -x ${real_bin}/pjp ]]; then
    echo "本物の pjp がありません: ${real_bin}/pjp" >&2
    exit 1
  fi
  real_bin=$(cd -- "${real_bin}" && pwd -P)
fi
script="${nix_dir}/scripts/bootstrap-child-rules.sh"
source_file="${nix_dir}/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md"
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-child-rules-test.XXXXXX")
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

fakes="${work}/fakes"
mkdir -p "${fakes}"
{
  printf '#!%s\n' "${BASH}"
  # shellcheck disable=SC2016 # 偽物の中で展開する
  printf 'printf "%%s\\n" "$*" >>"${HOME}/calls"\n[[ ! -f ${HOME}/reply ]] || cat "${HOME}/reply"\nexit "${FAKE_RC:-0}"\n'
} >"${fakes}/pjp"
chmod +x "${fakes}/pjp"

# 1 ケースぶんの HOME を作る。$1: 名前、$2: 偽の pjp が出す字 (省けば何も出さない)
new_home() {
  local h="${work}/$1"
  mkdir -p "${h}"
  : >"${h}/calls"
  [[ -z ${2-} ]] || printf '%s\n' "$2" >"${h}/reply"
  echo "${h}"
}

# script を流す。$1: HOME。残りは script の引数。呼ぶ側の CASE_PATH (既定は偽物の dir を頭に置いた PATH) と CASE_SCRIPT・FAKE_RC を見る。
# stdout・stderr・終了コード・まとめを <HOME>/{stdout,stderr,rc,warnings} に残す
run() {
  local h=$1
  shift
  : >"${h}/warnings"
  env -i HOME="${h}" PATH="${CASE_PATH:-${fakes}:${PATH}}" TMPDIR="${work}" FAKE_RC="${FAKE_RC:-0}" \
    DOTFILES_SETUP_WARNINGS="${h}/warnings" "${BASH}" "${CASE_SCRIPT:-${script}}" "$@" >"${h}/stdout" 2>"${h}/stderr" \
    </dev/null
  echo $? >"${h}/rc"
}

detail() {
  printf 'rc=%s\ncalls=%s\nstdout=%s\nstderr=%s\nwarnings=%s' "$(cat "$1/rc")" "$(cat "$1/calls")" "$(cat "$1/stdout")" \
    "$(cat "$1/stderr")" "$(cat "$1/warnings")"
}

# $1 のケースが 0 で終わり、残りの引数の字を、どれも警告 (stderr) とまとめの両方に出したか
warned() {
  local h=$1 want
  shift
  [[ $(cat "${h}/rc") == 0 ]] || return 1
  for want in "$@"; do
    grep -qF -- "${want}" "${h}/stderr" && grep -qF -- "${want}" "${h}/warnings" || return 1
  done
}

echo "== bootstrap-child-rules.sh: ${script}"

# 1. 揃った
h=$(new_home ok $'child-rules.md: x\nstate=same\n既定と同じ')
run "${h}"
if [[ $(cat "${h}/rc") == 0 && $(cat "${h}/calls") == "child rules sync --source ${source_file}"
  && $(cat "${h}/stdout") == *$'state=same\n既定と同じ'* && ! -s ${h}/stderr && ! -s ${h}/warnings ]]; then
  ok "checkout の正本を渡して 1 回打ち、出力を出して 0 で終わる"
else
  ng "揃った" "$(detail "${h}")"
fi
if [[ -s ${source_file} ]]; then
  ok "script が指す正本がある"
else
  ng "script が指す正本が無い: ${source_file}"
fi

h=$(new_home dry-run)
run "${h}" --dry-run
if [[ $(cat "${h}/rc") == 0 && $(cat "${h}/calls") == "child rules sync --source ${source_file} --dry-run" ]]; then
  ok "--dry-run は pjp にも渡す"
else
  ng "--dry-run" "$(detail "${h}")"
fi

# 2. 衝突
force="pjp child rules sync --force --source '/a b/child-rules.md'"
accept="pjp child rules sync --accept-local --source '/a b/child-rules.md'"
# 差分の変わっていない行に、同じ字で始まるルールがある
quoted='   pjp child rules sync --accept-local を打つ前に聞く'
h=$(new_home conflict $'state=conflict\n衝突: …\n'"${quoted}"$'\n  +差分の行\n- repo 側を取り込む\n    '"${force}"$'\n- ローカルを残す\n    '"${accept}")
FAKE_RC=3 run "${h}"
if warned "${h}" "衝突" "${force}" "${accept}" && grep -qF '+差分の行' "${h}/stdout" \
  && ! grep -qF '打つ前に聞く' "${h}/warnings"; then
  ok "衝突でも 0 で終わり、差分を出し、pjp が出した 2 つのコマンドを警告に写す"
else
  ng "衝突" "$(detail "${h}")"
fi

# 3. 配れない
h=$(new_home old $'pjp child: 知らないサブコマンドです: rules')
FAKE_RC=2 run "${h}"
if warned "${h}" "前の版" "${script}" && grep -qF '知らないサブコマンドです' "${h}/stdout"; then
  ok "前の版の pjp は、わけを出して 0 で終わる"
else
  ng "前の版の pjp" "$(detail "${h}")"
fi

h=$(new_home failed $'pjp child: 書けません')
FAKE_RC=1 run "${h}"
if warned "${h}" "終了コード 1" "${script}" && ! grep -qF '配っていません' "${h}/warnings"; then
  ok "pjp が落ちても 0 で終わる"
else
  ng "pjp が落ちた" "$(detail "${h}")"
fi

# 手元の PATH に本物の pjp があっても見えないよう、script が使うコマンドだけを並べた dir を PATH にする
farm="${work}/farm"
mkdir -p "${farm}"
ln -s "$(command -v dirname)" "${farm}/dirname"
h=$(new_home no-pjp)
CASE_PATH="${farm}" run "${h}"
if warned "${h}" "pjp が PATH に"; then
  ok "pjp が無ければ、警告して 0 で終わる"
else
  ng "pjp が無い" "$(detail "${h}")"
fi

mkdir -p "${work}/bare/nix/scripts"
cat "${script}" >"${work}/bare/nix/scripts/bootstrap-child-rules.sh"
h=$(new_home no-source)
CASE_SCRIPT="${work}/bare/nix/scripts/bootstrap-child-rules.sh" run "${h}"
if warned "${h}" "${work}/bare/nix/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md" && [[ ! -s ${h}/calls ]]; then
  ok "正本が無ければ、打たずに警告して 0 で終わる"
else
  ng "正本が無い" "$(detail "${h}")"
fi

h=$(new_home bad-arg)
run "${h}" --force
if [[ $(cat "${h}/rc") != 0 && ! -s ${h}/calls ]]; then
  ok "知らない引数は、打たずに落ちる"
else
  ng "知らない引数" "$(detail "${h}")"
fi

# 4. setup の手順の並び
o="${work}/order"
mkdir -p "${o}/repo/nix/scripts" "${o}/repo/nix/hosts" "${o}/home"
for f in setup.sh bootstrap-pjp.sh bootstrap-child-rules.sh; do
  cat "${nix_dir}/scripts/${f}" >"${o}/repo/nix/scripts/${f}"
done
printf '{ mkHome }:\n{\n  testhost = mkHome {\n    username = "test";\n  };\n}\n' >"${o}/repo/nix/hosts/default.nix"
listed=$(env HOME="${o}/home" TMPDIR="${work}" "${BASH}" "${o}/repo/nix/scripts/setup.sh" --list 2>&1 </dev/null)
ids=$(awk '$1 ~ /^bootstrap-/ { print $1 }' <<<"${listed}")
if [[ ${ids} == $'bootstrap-pjp\nbootstrap-child-rules' ]]; then
  ok "setup の手順の並びで、bootstrap-pjp の後に来る"
else
  ng "setup の手順の並び" "${listed}"
fi

if [[ -z ${want_tool} ]]; then
  echo "  skip 冒頭の # tool: (3 つめの引数に道具の key を渡すと見る)"
elif [[ $(awk '$2 == "tool:" { print $3; exit }' "${script}") == "${want_tool}" ]]; then
  ok "冒頭の # tool: が、skill pjp-hc-child を配る道具 (${want_tool}) と同じ"
else
  ng "冒頭の # tool: が ${want_tool} でない"
fi

# 5. 本物の pjp で通す
if [[ -z ${real_bin} ]]; then
  echo "  skip 本物の pjp で通す (2 つめの引数に pjp のある bin を渡すと流す)"
else
  h=$(new_home real)
  target="${h}/.config/pjp/child-rules.md"
  CASE_PATH="${real_bin}:${PATH}" run "${h}"
  if [[ $(cat "${h}/rc") == 0 && ! -s ${h}/warnings && $(cat "${target}") == "$(cat "${source_file}")" ]]; then
    ok "本物の pjp が正本を置く"
  else
    ng "本物の pjp が正本を置く" "$(detail "${h}")"
  fi

  # 記録の無い、手で書いたファイル
  h=$(new_home real-conflict)
  target="${h}/.config/pjp/child-rules.md"
  mkdir -p "$(dirname "${target}")"
  echo '- この PC のルール' >"${target}"
  CASE_PATH="${real_bin}:${PATH}" run "${h}"
  accept=$(grep -oE 'pjp child rules sync --accept-local.*' "${h}/warnings")
  if warned "${h}" "衝突" "pjp child rules sync --force" "pjp child rules sync --accept-local" \
    && [[ $(cat "${target}") == '- この PC のルール' ]]; then
    ok "本物の pjp の衝突を、ファイルを変えずに警告する"
  else
    ng "本物の pjp の衝突" "$(detail "${h}")"
  fi
  # stdin が socket だと、NixOS の bash -c は sshd から起こされたと見て /etc/bashrc を読み、PATH を作り直す
  if env -i HOME="${h}" PATH="${real_bin}:${PATH}" TMPDIR="${work}" "${BASH}" -c "${accept}" >"${h}/accept" 2>&1 </dev/null; then
    CASE_PATH="${real_bin}:${PATH}" run "${h}"
  fi
  if [[ $(cat "${h}/rc") == 0 && ! -s ${h}/warnings && $(cat "${target}") == '- この PC のルール' ]]; then
    ok "警告に写したコマンドをそのまま打つと、次から衝突しない"
  else
    ng "写したコマンドで解く" "${accept}"$'\n'"$(cat "${h}/accept")"$'\n'"$(detail "${h}")"
  fi
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
