#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-mq-config.sh (pjp mq の手元設定 ~/.config/pjp/mq.toml を配る手順) を、使い捨ての HOME で確かめる。
#
#   bash nix/tests/bootstrap-mq-config.test.sh [<nix のパス>]
#
# flake の checks (bootstrap-mq-config-test) が Nix のサンドボックスで流す。
#
# ## 確かめること
#
#   - dotfiles-private に pjp/mq.toml があるホストでは ~/.config/pjp/mq.toml へ symlink で張り、2 回目も冪等に通る
#   - dotfiles-private にアクセスできない (clone または pjp/mq.toml が無い) ホストでは、同梱の user-mq.toml を通常のファイルとして置く
#   - 非 private ホストで置いた既定テンプレートは、後から dotfiles-private/pjp/mq.toml が現れたときに衝突せず自動で symlink へ昇格する
#   - 非 private ホストで未編集のまま repo 側の user-mq.toml が更新されたら新しい既定テンプレートへ追従し、手書き編集があれば警告なしで維持する
#   - private ホストで手書き変更ファイルや別先 symlink があるときは上書きせず警告と DOTFILES_SETUP_WARNINGS に残し、--force で .dotfiles-bak-* に退避して張り替える
#   - private の pjp/mq.toml を指す既存 symlink があるのに dotfiles-private が見つからないときは、消さずに警告して残す
#   - --dry-run は何も書かず、知らない引数は exit 2 で落ちる
#   - release 専用ワーカーディレクトリ (~/.local/state/pjp/mq/worker。XDG_STATE_HOME が絶対パスならその下、相対パスなら既定へフォールバック) を冪等に作成し、--dry-run では作らず、ファイル衝突・親ファイル衝突時は壊さず警告する
#   - このホストだけの値 (~/.local/state/dotfiles/mq.host.toml。home-manager が宣言のあるホストに置く) があれば ~/.config/pjp/mq.host.toml へ
#     symlink で張り、宣言が無くなれば張ったリンクだけを外す。手で書いたファイル・別先 symlink は、宣言があれば警告して残し (--force で退避して
#     張る)、宣言が無ければ --force でも触らず警告もしない
#   - setup.sh --list の手順順で bootstrap-dotfiles-private の後に来る

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
nix_dir=${1:-${here}/..}
nix_dir=$(cd -- "${nix_dir}" && pwd -P)
script="${nix_dir}/scripts/bootstrap-mq-config.sh"
template_src="${nix_dir}/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml"
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-mq-config-test.XXXXXX")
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

new_case() {
  local c="${work}/$1"
  mkdir -p "${c}/home" "${c}/private" "${c}/repo/nix/scripts" \
    "${c}/repo/nix/pkgs/pjp-tools/crates/pjp-mq/assets"
  cat -- "${script}" >"${c}/repo/nix/scripts/bootstrap-mq-config.sh"
  chmod +x "${c}/repo/nix/scripts/bootstrap-mq-config.sh"
  cat -- "${template_src}" >"${c}/repo/nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml"
  echo "${c}"
}

run_case() {
  local c=$1
  shift
  : >"${c}/warnings"
  env -u XDG_STATE_HOME -u XDG_CONFIG_HOME HOME="${c}/home" DOTFILES_PRIVATE_DIR="${c}/private" \
    DOTFILES_SETUP_WARNINGS="${c}/warnings" \
    "${BASH}" "${c}/repo/nix/scripts/bootstrap-mq-config.sh" "$@" >"${c}/out" 2>"${c}/err" \
    </dev/null
  echo $? >"${c}/rc"
}

run_case_xdg() {
  local c=$1 xdg_state=$2
  shift 2
  : >"${c}/warnings"
  env -u XDG_CONFIG_HOME HOME="${c}/home" XDG_STATE_HOME="${xdg_state}" DOTFILES_PRIVATE_DIR="${c}/private" \
    DOTFILES_SETUP_WARNINGS="${c}/warnings" \
    "${BASH}" "${c}/repo/nix/scripts/bootstrap-mq-config.sh" "$@" >"${c}/out" 2>"${c}/err" \
    </dev/null
  echo $? >"${c}/rc"
}

worker_dir_of() {
  printf '%s' "$1/home/.local/state/pjp/mq/worker"
}

dst_of() {
  printf '%s' "$1/home/.config/pjp/mq.toml"
}

# このホストだけの値: home-manager が置くファイルと、配る先
host_src_of() {
  printf '%s' "$1/home/.local/state/dotfiles/mq.host.toml"
}

host_dst_of() {
  printf '%s' "$1/home/.config/pjp/mq.host.toml"
}

declare_host() {
  mkdir -p "$1/home/.local/state/dotfiles"
  printf 'schema = 1\n[release.worker]\ncli = "claude"\n' >"$(host_src_of "$1")"
}

links_to() {
  [[ -L $1 && $(readlink -- "$1") == "$2" ]]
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

echo "== bootstrap-mq-config.sh: ${script}"

# 0. 既定テンプレートが存在する
if [[ -s ${template_src} ]]; then
  ok "既定テンプレート (user-mq.toml) がある"
else
  ng "既定テンプレートが無い: ${template_src}"
fi

# 1. private あり: 初回 symlink 作成と 2 回目の冪等性
c=$(new_case private-link)
mkdir -p "${c}/private/pjp"
printf 'schema = 1\n[worker]\nidle_seconds = 300\n' >"${c}/private/pjp/mq.toml"
run_case "${c}"
dst=$(dst_of "${c}")
if [[ $(cat "${c}/rc") == 0 && -L ${dst} && $(readlink -- "${dst}") == "${c}/private/pjp/mq.toml" && ! -s ${c}/err ]]; then
  ok "private に pjp/mq.toml があれば symlink を張る"
else
  ng "private 初回" "$(detail "${c}")"
fi
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && -L ${dst} && $(readlink -- "${dst}") == "${c}/private/pjp/mq.toml" ]] \
  && grep -qF '同じです' "${c}/out"; then
  ok "private 2 回目も冪等に同じ結果になる"
else
  ng "private 2 回目" "$(detail "${c}")"
fi

# 2. private なし: 既定テンプレートを通常ファイルとして置き、後に private が現れたら symlink へ自動昇格
c=$(new_case fallback-then-upgrade)
dst=$(dst_of "${c}")
wdir=$(worker_dir_of "${c}")
run_case "${c}" --dry-run
if [[ $(cat "${c}/rc") == 0 && ! -e ${dst} && ! -e ${wdir} ]] && grep -qF '[dry-run]' "${c}/out"; then
  ok "--dry-run は mq.toml も専用ワーカーディレクトリも作らない"
else
  ng "--dry-run" "$(detail "${c}")"
fi
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && -f ${dst} && ! -L ${dst} && -d ${wdir} && ! -s ${c}/err ]] \
  && cmp -s "${dst}" "${template_src}"; then
  ok "private にアクセスできないホストでは既定テンプレートと専用ワーカーディレクトリを作る"
else
  ng "private なし初回" "$(detail "${c}")"
fi

# テンプレート側だけが更新されたら追従する
printf '\n# updated comment\n' >>"${c}/repo/nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml"
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && -f ${dst} && ! -L ${dst} ]] \
  && cmp -s "${dst}" "${c}/repo/nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml"; then
  ok "未編集のまま既定テンプレートが更新されたら新しい版へ追従する"
else
  ng "テンプレート更新追従" "$(detail "${c}")"
fi

# 後から dotfiles-private/pjp/mq.toml が現れたら衝突にせず symlink へ切り替える
mkdir -p "${c}/private/pjp"
printf 'schema = 1\n[[defaults]]\nmatch = ["example-user/*"]\n' >"${c}/private/pjp/mq.toml"
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && -L ${dst} && $(readlink -- "${dst}") == "${c}/private/pjp/mq.toml" && ! -s ${c}/err ]]; then
  ok "未編集の既定テンプレートは private 取得後に自動で symlink へ昇格する"
else
  ng "private 昇格" "$(detail "${c}")"
fi

# 3. 非 private ホストでの手書き編集は警告なしで維持し、--force で退避してテンプレートへ戻せる
c=$(new_case non-private-local-edit)
dst=$(dst_of "${c}")
run_case "${c}"
custom=$'schema = 1\n[[defaults]]\nmatch = ["example-org/app"]\n[defaults.merge]\nmode = "shadow"\n'
printf '%s' "${custom}" >"${dst}"
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && ! -s ${c}/err && ! -s ${c}/warnings && $(cat "${dst}") == "${custom%$'\n'}" ]]; then
  ok "非 private ホストの手書き変更は上書きせず警告も出さない"
else
  ng "非 private 手書き維持" "$(detail "${c}")"
fi
run_case "${c}" --force
baks=("${dst}".dotfiles-bak-*)
if [[ $(cat "${c}/rc") == 0 && -f ${baks[0]} && $(cat "${baks[0]}") == "${custom%$'\n'}" ]] \
  && cmp -s "${dst}" "${template_src}"; then
  ok "非 private ホストでも --force で退避して既定テンプレートへ戻せる"
else
  ng "非 private --force" "$(detail "${c}")"
fi

# 4. private ホストでの手書きファイル衝突は警告して保護し、--force で退避して張り替える
c=$(new_case private-conflict)
dst=$(dst_of "${c}")
mkdir -p "${c}/private/pjp" "$(dirname "${dst}")"
printf 'schema = 1\n[worker]\nidle_seconds = 120\n' >"${c}/private/pjp/mq.toml"
printf 'schema = 1\n[merge]\nmode = "delegate"\n' >"${dst}"
run_case "${c}"
if warned "${c}" "手元で変更されたファイルがあるので張りません" "--force" \
  && [[ -f ${dst} && ! -L ${dst} ]]; then
  ok "private ホストの手書きファイルは上書きせず警告とまとめに残す"
else
  ng "private 衝突保護" "$(detail "${c}")"
fi
run_case "${c}" --force
baks=("${dst}".dotfiles-bak-*)
if [[ $(cat "${c}/rc") == 0 && -L ${dst} && $(readlink -- "${dst}") == "${c}/private/pjp/mq.toml" && -f ${baks[0]} ]]; then
  ok "private ホストの衝突は --force で退避して symlink に張り替える"
else
  ng "private --force" "$(detail "${c}")"
fi

# 5. private の symlink が張られた後に dotfiles-private が見えないときは消さずに警告して残す
c=$(new_case missing-private-keeps-link)
dst=$(dst_of "${c}")
mkdir -p "${c}/private/pjp"
printf 'schema = 1\n' >"${c}/private/pjp/mq.toml"
run_case "${c}"
rm -rf "${c}/private/pjp"
run_case "${c}"
if warned "${c}" "dotfiles-private の pjp/mq.toml が見つかりません" \
  && [[ -L ${dst} && $(readlink -- "${dst}") == "${c}/private/pjp/mq.toml" ]]; then
  ok "private 取り損ね時は既存 symlink を消さずに警告して残す"
else
  ng "private 取り損ね" "$(detail "${c}")"
fi

# 6. 知らない引数は exit 2
c=$(new_case bad-arg)
run_case "${c}" --unknown
if [[ $(cat "${c}/rc") == 2 ]]; then
  ok "知らない引数は exit 2 で落ちる"
else
  ng "知らない引数" "$(detail "${c}")"
fi

# 6b. 専用ワーカーディレクトリ: XDG_STATE_HOME 絶対パス・相対パスフォールバック・ファイル衝突・親パス衝突
c=$(new_case worker-xdg)
custom_state="${c}/custom-state"
run_case_xdg "${c}" "${custom_state}"
if [[ $(cat "${c}/rc") == 0 && -d "${custom_state}/pjp/mq/worker" && ! -e $(worker_dir_of "${c}") && ! -s ${c}/err ]]; then
  ok "XDG_STATE_HOME が絶対パスのときは <XDG_STATE_HOME>/pjp/mq/worker を作る"
else
  ng "XDG_STATE_HOME 絶対パス" "$(detail "${c}")"
fi
run_case_xdg "${c}" "relative/state"
if [[ $(cat "${c}/rc") == 0 && -d $(worker_dir_of "${c}") && ! -s ${c}/err ]]; then
  ok "XDG_STATE_HOME が相対パスのときは既定 ~/.local/state/pjp/mq/worker へフォールバックする"
else
  ng "XDG_STATE_HOME 相対パス" "$(detail "${c}")"
fi

c=$(new_case worker-file-conflict)
wdir=$(worker_dir_of "${c}")
mkdir -p "$(dirname "${wdir}")"
printf 'keep-file\n' >"${wdir}"
run_case "${c}"
if warned "${c}" "通常のファイル等があるため、pjp mq 専用ワーカーディレクトリを作れません" \
  && [[ -f ${wdir} && $(cat "${wdir}") == "keep-file" ]]; then
  ok "専用ワーカーディレクトリの置き先が通常ファイルのときは壊さず警告する"
else
  ng "専用ワーカーディレクトリ衝突" "$(detail "${c}")"
fi

c=$(new_case worker-parent-conflict)
wdir=$(worker_dir_of "${c}")
mq_parent=$(dirname "${wdir}")
mkdir -p "$(dirname "${mq_parent}")"
printf 'keep-parent\n' >"${mq_parent}"
run_case "${c}"
if warned "${c}" "親パスにディレクトリでないものがあるため、pjp mq 専用ワーカーディレクトリを作れません" \
  && [[ -f ${mq_parent} && $(cat "${mq_parent}") == "keep-parent" ]]; then
  ok "専用ワーカーディレクトリの親パスが通常ファイルのときは壊さず警告する"
else
  ng "親パス衝突" "$(detail "${c}")"
fi

# 6c. このホストだけの値 (mq.host.toml)
c=$(new_case host-declared)
src=$(host_src_of "${c}")
dst=$(host_dst_of "${c}")
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && ! -e ${dst} && ! -L ${dst} && ! -s ${c}/err ]] && ! grep -qF 'mq.host.toml' "${c}/out"; then
  ok "宣言の無いホストには mq.host.toml を置かず、何も言わない"
else
  ng "host 宣言なし" "$(detail "${c}")"
fi
declare_host "${c}"
run_case "${c}" --dry-run
if [[ $(cat "${c}/rc") == 0 && ! -L ${dst} ]] && grep -qF "[dry-run] 張ります: ${dst}" "${c}/out"; then
  ok "--dry-run は mq.host.toml を張らない"
else
  ng "host --dry-run" "$(detail "${c}")"
fi
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && ! -s ${c}/err ]] && links_to "${dst}" "${src}"; then
  ok "宣言のあるホストでは mq.host.toml を symlink で張る"
else
  ng "host 初回" "$(detail "${c}")"
fi
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && ! -s ${c}/err ]] && links_to "${dst}" "${src}" && grep -qF "同じです: ${dst}" "${c}/out"; then
  ok "mq.host.toml の 2 回目も冪等"
else
  ng "host 2 回目" "$(detail "${c}")"
fi
rm -f -- "${src}"
run_case "${c}" --dry-run
if [[ $(cat "${c}/rc") == 0 ]] && links_to "${dst}" "${src}"; then
  ok "宣言が無くなっても --dry-run はリンクを外さない"
else
  ng "host 宣言なしへ --dry-run" "$(detail "${c}")"
fi
run_case "${c}"
if [[ $(cat "${c}/rc") == 0 && ! -L ${dst} && ! -e ${dst} && ! -s ${c}/err ]] && grep -qF "外します" "${c}/out"; then
  ok "宣言が無くなったら、張ったリンクを外す"
else
  ng "host 宣言なしへ" "$(detail "${c}")"
fi

c=$(new_case host-hand-written)
src=$(host_src_of "${c}")
dst=$(host_dst_of "${c}")
custom=$'schema = 1\n[release.worker]\ncli = "agy"\n'
mkdir -p "$(dirname "${dst}")"
printf '%s' "${custom}" >"${dst}"
run_case "${c}" --force
if [[ $(cat "${c}/rc") == 0 && ! -s ${c}/err && $(cat "${dst}") == "${custom%$'\n'}" ]]; then
  ok "宣言の無いホストの手書きの mq.host.toml は、--force でも触らず警告もしない"
else
  ng "host 手書き・宣言なし" "$(detail "${c}")"
fi
declare_host "${c}"
run_case "${c}"
if warned "${c}" "${dst}" "--force" && [[ ! -L ${dst} && $(cat "${dst}") == "${custom%$'\n'}" ]]; then
  ok "宣言のあるホストの手書きの mq.host.toml は、上書きせず警告する"
else
  ng "host 手書き・宣言あり" "$(detail "${c}")"
fi
run_case "${c}" --force
baks=("${dst}".dotfiles-bak-*)
if [[ $(cat "${c}/rc") == 0 && $(cat "${baks[0]}") == "${custom%$'\n'}" ]] && links_to "${dst}" "${src}"; then
  ok "手書きの mq.host.toml は --force で退避して張る"
else
  ng "host --force" "$(detail "${c}")"
fi

c=$(new_case host-other-link)
dst=$(host_dst_of "${c}")
declare_host "${c}"
mkdir -p "$(dirname "${dst}")"
ln -s "${c}/elsewhere.toml" "${dst}"
run_case "${c}"
if warned "${c}" "${dst}" "--force" && links_to "${dst}" "${c}/elsewhere.toml"; then
  ok "ほかを指す mq.host.toml の symlink (切れていても) は、上書きせず警告する"
else
  ng "host 別先 symlink" "$(detail "${c}")"
fi

# 7. setup.sh の手順順で bootstrap-dotfiles-private の後に来る
o="${work}/order"
mkdir -p "${o}/repo/nix/scripts" "${o}/repo/nix/hosts" "${o}/home"
for f in setup.sh bootstrap-dotfiles-private.sh; do
  cp -- "${nix_dir}/scripts/${f}" "${o}/repo/nix/scripts/${f}"
done
cat -- "${script}" >"${o}/repo/nix/scripts/bootstrap-mq-config.sh"
chmod +x "${o}/repo/nix/scripts/bootstrap-mq-config.sh"
printf '{ mkHome }:\n{\n  testhost = mkHome {\n    username = "test";\n  };\n}\n' >"${o}/repo/nix/hosts/default.nix"
listed=$(env HOME="${o}/home" TMPDIR="${work}" "${BASH}" "${o}/repo/nix/scripts/setup.sh" --list 2>&1 </dev/null)
ids=$(awk '$1 ~ /^bootstrap-/ { print $1 }' <<<"${listed}")
if [[ ${ids} == $'bootstrap-dotfiles-private\nbootstrap-mq-config' ]]; then
  ok "setup の手順の並びで、bootstrap-dotfiles-private の後に来る"
else
  ng "setup の手順の並び" "${listed}"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
