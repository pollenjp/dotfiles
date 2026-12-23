#!/usr/bin/env bash
# shellcheck shell=bash
#
# 子の運用ルールの既定 (child-rules.md) を、手元の変更を残して ~/.config/pjp/ へ配る (pjp child rules sync)。
#
# order: 60
# tool: herdrCore (dotfiles.herdrCore.enable)
#
# ^ setup.sh が読む実行順と道具の名前。前の shim (~/.cargo/bin/pjp) が残っていると home-manager の pjp を覆うので、それを外す
#   bootstrap-pjp.sh (55) の後に流す。道具は、このルールを読む skill pjp-hc-child を配るもの (nix/lib/groups.nix の skills) と同じ。
#
# ## 何をするか
#
# この checkout の正本 (nix/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md) を渡して `pjp child rules sync` を打つ。判定・退避・
# 記録は pjp が持つ: 手で直していなければ既定で書き換え、手元だけが変わっていれば残し、両方が変わっていれば書かずに差分を出す。
# Windows は、runner の手順 child-rules が同じ道具と正本で配る。
#
# ## 止まらない
#
# 衝突・pjp が無い・前の版・落ちたときも、警告して 0 で終わる (setup.sh は手順が 1 つ落ちると残りを走らせない)。

set -eu -o pipefail

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
source_file="${script_dir%/*}/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md"

# dotfiles-ref.LINT.IfChange(child-rules-sync)
# pjp child rules sync の衝突の終了コードと、取り込み方のコマンドの行の頭
conflict_rc=3
take_repo='pjp child rules sync --force'
take_local='pjp child rules sync --accept-local'
# dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-child/src/child/sync.rs:child-rules-sync, win/runner/src/steps/child_rules.rs:child-rules-sync)

usage() {
  cat <<'EOS'
子の運用ルールの既定 (child-rules.md) を、手元の変更を残して ~/.config/pjp/ へ配る (pjp child rules sync)。

使い方:
  bootstrap-child-rules.sh              配る (repo の既定とローカルの両方が変わっていれば、書かずに差分と取り込み方を出す)
  bootstrap-child-rules.sh --dry-run    書かずに、することを出すだけ
  bootstrap-child-rules.sh -h, --help   これ

衝突を解くときは、この script でなく、警告に出る pjp のコマンドを打つ。
EOS
}

# 手順を止めない警告を出す。引数は 1 つが 1 行で、2 つ目からは字下げした続きの行になる。
# setup.sh から走るときは、最後の「警告のまとめ」にも同じ行を残す (summary_warn)。
warn() {
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  printf '!! %s\n' "${text//${nl}/${nl}   }" >&2
  summary_warn "$@"
}

# setup.sh の最後の「警告のまとめ」にだけ警告を残す (その場には出さない。引数は warn と同じ)。
# setup.sh が手順ごとに DOTFILES_SETUP_WARNINGS でファイルを渡す。単体で流したときは何もしない。
summary_warn() {
  [[ -n ${DOTFILES_SETUP_WARNINGS-} ]] || return 0
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  { printf '%s\n' "${text//${nl}/${nl}   }" >>"${DOTFILES_SETUP_WARNINGS}"; } 2>/dev/null || true
}

sync_args=(child rules sync --source "${source_file}")
while [[ $# -gt 0 ]]; do
  case $1 in
    --dry-run) sync_args+=(--dry-run) ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      printf 'ERROR: 知らないオプション: %s  (--help)\n' "$1" >&2
      exit 1
      ;;
  esac
  shift
done

if ! command -v pjp &>/dev/null; then
  warn "pjp が PATH に見つからないので、子の運用ルール (child-rules.md) を配っていません。" \
    "home-manager の switch で入ります。入ってから流し直す: $0"
  exit 0
fi
if [[ ! -r ${source_file} ]]; then
  warn "子の運用ルールの正本が読めないので、配っていません: ${source_file}" \
    "dotfiles の checkout を直してから流し直す: $0"
  exit 0
fi

rc=0
report=$(pjp "${sync_args[@]}" 2>&1 </dev/null) || rc=$?
printf '%s\n' "${report}"

# pjp の出力から、頭が $1 の行を出す (exe に埋めた既定とこの checkout の正本が違うと、--source が付いている)。無ければ $1。案内は差分の
# 後に出るので、最後の行を取る (差分の中に、同じ字で始まるルールがあっても拾わない)
command_line() {
  local line found=$1
  while IFS= read -r line; do
    line="${line#"${line%%[![:space:]]*}"}"
    if [[ ${line} == "$1"* ]]; then
      found=${line}
    fi
  done <<<"${report}"
  printf '%s\n' "${found}"
}

case ${rc} in
  0) ;;
  "${conflict_rc}")
    warn "子の運用ルール (child-rules.md) が衝突しています。repo の既定とローカルの両方が変わっているので、書き換えていません (差分は上の出力)。" \
      "repo 側を取り込む (ローカルは退避する):" \
      "  $(command_line "${take_repo}")" \
      "ローカルを残す・手で両方をマージした後:" \
      "  $(command_line "${take_local}")"
    ;;
  2)
    warn "この pjp は child rules sync を知らない前の版のようなので、子の運用ルール (child-rules.md) を配っていません (わけは上の出力)。" \
      "home-manager の switch で新しくしてから流し直す: $0"
    ;;
  *)
    warn "子の運用ルール (child-rules.md) を配る pjp child rules sync が落ちました (終了コード ${rc}。わけは上の出力)。" \
      "直してから流し直す: $0"
    ;;
esac
