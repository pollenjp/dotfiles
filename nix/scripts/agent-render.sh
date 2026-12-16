#!/usr/bin/env bash
# shellcheck shell=bash
#
# 3 エージェント (claude / agy / codex) 向けの条件ブロックの render と skill のビルド補助。中身は pjp-render (nix/pkgs/pjp-tools/crates/pjp-render。
# `pjp render` が起こす exe) で、この script は引数をそのまま渡す薄い口 (前の呼び方 `agent-render.sh <サブコマンド> …` を保つ)。
#
# 使い方 (サブコマンドと引数は `pjp render --help`):
#   agent-render.sh render --agent <claude|agy|codex> [--skill-dir <path>] [--host <条件>] [--visibility <private|public>] <file|->
#   agent-render.sh targets <SKILL.md>
#   agent-render.sh public-export <SKILL.md>
#   agent-render.sh check <file> [<file>...]
#   agent-render.sh render-rule --agent <claude|agy> --stem <stem> [--host <条件>] [--visibility <v>] <file>
#   agent-render.sh build-skill --agent <claude|agy|codex> --src <dir> --dest <dir> [--skill-dir <path>] [--host <条件>] [--visibility <v>]
#   agent-render.sh host-features [<group.json>]
#   agent-render.sh export-public --src <dir> --dest <dir> [--force]
#   agent-render.sh which   使う pjp-render のパスを出す (下の探し方。見つからなければ 1)
#
# pjp-render の探し方 (上から順に)。出力をこの script の source の pjp-render で決め、入っている exe の版 (home-manager が入れた
# pjp-tools・ほかの dotfiles の版) で変えない (固定した dotfiles の版で配る agent-skills の出力が、dotfiles の main で勝手に変わらない):
#   1. 環境変数 PJP_RENDER (pjp-render の exe のパス)
#   2. この script の source の pjp-render。控え (${XDG_CACHE_HOME:-~/.cache}/dotfiles/pjp-render/<名前>。中身は exe のパス) があれば使い、
#      無ければ nix で作って控える:
#      - この script の隣に nix/flake.nix がある (dotfiles の checkout) なら、その flake の pjp-render (path:<nix>#pjp-render)。控えの名前は
#        nix/pkgs/pjp-tools の中身から作る (commit していない変更が無ければ tree-<git の tree の hash>、あれば work-<tree の hash と差分
#        (未追跡のファイルも) の SHA-256>)
#      - nix/scripts/ だけを取り出した checkout (agent-skills の CI) なら、その commit の github の dotfiles の pjp-render
#        (github:pollenjp/dotfiles/<commit>?dir=nix#pjp-render)。控えの名前は commit-<commit>
#      nix で作れなければ誤り (PATH の版の違う exe で黙って続けない。使うなら PJP_RENDER に渡す)
#   3. PATH の pjp-render: source が分からない (nix の store の中の写しなど)・nix が無いときだけ。source があるのに使うときは、版が違いうると
#      1 行知らせる
# どれも無ければ、入れ方を出して終了コード 1。

set -eu -o pipefail

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
nix_dir=$(dirname -- "${script_dir}")
cache_dir="${XDG_CACHE_HOME:-${HOME}/.cache}/dotfiles/pjp-render"

die() {
  printf 'ERROR: %s\n' "$*" >&2
  exit 1
}

# 控え (cache_dir/<名前>) のパスの pjp-render が、まだ store にあれば出す
cached() {
  local file="${cache_dir}/$1" bin
  [[ -f ${file} ]] || return 1
  bin=$(<"${file}")
  [[ -x ${bin} ]] || return 1
  printf '%s\n' "${bin}"
}

# nix build で pjp-render を作り、exe のパスを出す。$1: flake の参照、$2: 控えの名前 (空なら控えない)
nix_build() {
  local ref=$1 key=$2 out bin
  printf '==> pjp-render を nix で作る (%s)\n' "${ref}" >&2
  out=$(nix --extra-experimental-features 'nix-command flakes' build --no-link --print-out-paths "${ref}" </dev/null | tail -n 1) || return 1
  bin="${out}/bin/pjp-render"
  [[ -x ${bin} ]] || return 1
  if [[ -n ${key} ]]; then
    mkdir -p "${cache_dir}" && printf '%s\n' "${bin}" >"${cache_dir}/${key}.tmp.$$" \
      && mv -f "${cache_dir}/${key}.tmp.$$" "${cache_dir}/${key}" || true
  fi
  printf '%s\n' "${bin}"
}

# 標準入力の SHA-256 (小文字の 16 進)。道具が無ければ 1
sha256_of_stdin() {
  local sum
  if command -v sha256sum &>/dev/null; then
    sum=$(sha256sum) || return 1
  elif command -v shasum &>/dev/null; then
    sum=$(shasum -a 256) || return 1
  else
    return 1
  fi
  printf '%s\n' "${sum%% *}"
}

# dotfiles の checkout の nix/pkgs/pjp-tools の中身の控えの名前 (上の 2. の形)。git で読めなければ 1
work_key() {
  local tree sum f
  command -v git &>/dev/null || return 1
  tree=$(git -C "${nix_dir}" rev-parse HEAD:nix/pkgs/pjp-tools 2>/dev/null) || return 1
  [[ ${tree} =~ ^[0-9a-f]{40}$ ]] || return 1
  if [[ -z $(git -C "${nix_dir}" status --porcelain --untracked-files=all -- pkgs/pjp-tools 2>/dev/null) ]]; then
    printf 'tree-%s\n' "${tree}"
    return 0
  fi
  sum=$(
    {
      printf '%s\n' "${tree}"
      git -C "${nix_dir}" diff --binary HEAD -- pkgs/pjp-tools
      git -C "${nix_dir}" ls-files -z --others --exclude-standard -- pkgs/pjp-tools | while IFS= read -r -d '' f; do
        printf '%s %s\n' "${f}" "$(git -C "${nix_dir}" hash-object -- "${f}")"
      done
    } | sha256_of_stdin
  ) || return 1
  [[ -n ${sum} ]] || return 1
  printf 'work-%s\n' "${sum}"
}

# この script の source の pjp-render (上の 2.)。0 = 出した・1 = source が分からない・3 = nix が無い・4 = nix で作れない
from_source() {
  local key rev
  if [[ -f ${nix_dir}/flake.nix ]]; then
    key=$(work_key) || key=""
    if [[ -n ${key} ]] && cached "${key}"; then
      return 0
    fi
    command -v nix &>/dev/null || return 3
    nix_build "path:${nix_dir}#pjp-render" "${key}" || return 4
    return 0
  fi
  if command -v git &>/dev/null && rev=$(git -C "${script_dir}" rev-parse HEAD 2>/dev/null) && [[ ${rev} =~ ^[0-9a-f]{40}$ ]]; then
    cached "commit-${rev}" && return 0
    command -v nix &>/dev/null || return 3
    nix_build "github:pollenjp/dotfiles/${rev}?dir=nix#pjp-render" "commit-${rev}" || return 4
    return 0
  fi
  return 1
}

# 使う pjp-render のパスを出す。0 = 出した・1 = 見つからない・2 = PJP_RENDER を起こせない・4 = source から作れない
resolve() {
  local rc=0
  if [[ -n ${PJP_RENDER:-} ]]; then
    if [[ ! -x ${PJP_RENDER} ]]; then
      printf 'ERROR: PJP_RENDER (%s) を起こせません\n' "${PJP_RENDER}" >&2
      return 2
    fi
    printf '%s\n' "${PJP_RENDER}"
    return 0
  fi
  from_source || rc=$?
  case ${rc} in
    0) return 0 ;;
    4) return 4 ;;
  esac
  if command -v pjp-render &>/dev/null; then
    if ((rc == 3)); then
      printf '==> nix が無いので PATH の pjp-render を使う (この script の source の pjp-render と版が違うことがある)\n' >&2
    fi
    command -v pjp-render
    return 0
  fi
  return 1
}

rc=0
bin=$(resolve) || rc=$?
case ${rc} in
  0) ;;
  2) exit 1 ;;
  4) die "この script の source (${nix_dir}) の pjp-render を nix で作れませんでした (上の nix の出力)。直すか、使う exe を PJP_RENDER に渡してください" ;;
  *) die "pjp-render が見つかりません (pjp render の exe)。dotfiles の setup で pjp-tools を入れる (エージェントを使うホストには home-manager が入れる)・PJP_RENDER に exe のパスを渡す・nix を入れる、のどれかをしてください" ;;
esac
if [[ ${1:-} == which ]]; then
  printf '%s\n' "${bin}"
  exit 0
fi
exec "${bin}" "$@"
