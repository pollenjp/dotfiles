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
# pjp-render の探し方 (上から順に):
#   1. 環境変数 PJP_RENDER (pjp-render の exe のパス)
#   2. PATH の pjp-render (home-manager が pjp-tools と一緒に入れる)
#   3. nix があれば、build して使う (結果のパスを ${XDG_CACHE_HOME:-~/.cache}/dotfiles/pjp-render/ に控え、次からは build しない):
#      - この script の隣に nix/flake.nix がある (dotfiles の checkout) なら、その flake の pjp-render (path:<nix>#pjp-render)。控えの名前は
#        nix/pkgs/pjp-tools の git の tree の hash (commit していない変更があれば控えない)
#      - nix/scripts/ だけを取り出した checkout (agent-skills の CI) なら、その commit の github の dotfiles の pjp-render
#        (github:pollenjp/dotfiles/<commit>?dir=nix#pjp-render)。控えの名前は commit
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

resolve() {
  local key rev
  if [[ -n ${PJP_RENDER:-} ]]; then
    if [[ ! -x ${PJP_RENDER} ]]; then
      printf 'ERROR: PJP_RENDER (%s) を起こせません\n' "${PJP_RENDER}" >&2
      return 2
    fi
    printf '%s\n' "${PJP_RENDER}"
    return 0
  fi
  if command -v pjp-render &>/dev/null; then
    command -v pjp-render
    return 0
  fi
  command -v nix &>/dev/null || return 1
  if [[ -f ${nix_dir}/flake.nix ]]; then
    key=""
    if command -v git &>/dev/null \
      && key=$(git -C "${nix_dir}" rev-parse HEAD:nix/pkgs/pjp-tools 2>/dev/null) \
      && [[ -z $(git -C "${nix_dir}" status --porcelain -- pkgs/pjp-tools 2>/dev/null) ]]; then
      key="tree-${key}"
      cached "${key}" && return 0
    else
      key=""
    fi
    nix_build "path:${nix_dir}#pjp-render" "${key}"
    return
  fi
  if command -v git &>/dev/null && rev=$(git -C "${script_dir}" rev-parse HEAD 2>/dev/null) && [[ ${rev} =~ ^[0-9a-f]{40}$ ]]; then
    cached "commit-${rev}" && return 0
    nix_build "github:pollenjp/dotfiles/${rev}?dir=nix#pjp-render" "commit-${rev}"
    return
  fi
  return 1
}

rc=0
bin=$(resolve) || rc=$?
if ((rc != 0)); then
  ((rc == 2)) && exit 1
  die "pjp-render が見つかりません (pjp render の exe)。dotfiles の setup で pjp-tools を入れる (エージェントを使うホストには home-manager が入れる)・PJP_RENDER に exe のパスを渡す・nix を入れる、のどれかをしてください"
fi
if [[ ${1:-} == which ]]; then
  printf '%s\n' "${bin}"
  exit 0
fi
exec "${bin}" "$@"
