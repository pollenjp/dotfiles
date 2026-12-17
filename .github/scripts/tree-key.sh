#!/usr/bin/env bash
# shellcheck shell=bash
#
# git の object (dir は tree・ファイルは blob) の hash から Release の key を出す。
#
#   tree-key.sh [--repo <dir>] --paths-file <file>
#   tree-key.sh [--repo <dir>] <パス>...
#
# パス (repo の root からの相対。dir でもファイルでもよい) が 1 つなら、HEAD のその object の hash (git rev-parse HEAD:<パス>。40 字)。
# 2 つ以上なら「<パス> <hash>」の行 (LF で終える) を並びのままつないだ字の SHA-256 の頭 40 字 (小文字の 16 進)。--paths-file は 1 行 1 パス
# (# で始まる行と空行は読まない。win/runner/release-key-paths.txt の形。<file> は --repo からの相対でもよい)。
#
# runner の Release の key は、runner の exe と PowerShell の dotfiles 関数も同じ式で作る (同じ値になるかは、それぞれの試験がこの script と
# 突き合わせる)。
#
# 終了コード: 0 = 出した・1 = hash を読めない・2 = 引数の誤り
set -eu -o pipefail

repo=.
paths_file=""
paths=()
while (($# > 0)); do
  case $1 in
    --repo)
      repo=${2:-}
      shift
      ;;
    --paths-file)
      paths_file=${2:-}
      shift
      ;;
    -h | --help)
      sed -n '4,11p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    -*)
      echo "知らないオプション: $1" >&2
      exit 2
      ;;
    *) paths+=("$1") ;;
  esac
  shift
done

if [[ -n ${paths_file} ]]; then
  if [[ ! -f ${paths_file} && -f ${repo}/${paths_file} ]]; then
    paths_file=${repo}/${paths_file}
  fi
  [[ -f ${paths_file} ]] || {
    echo "パスの一覧がありません: ${paths_file}" >&2
    exit 2
  }
  while IFS= read -r line || [[ -n ${line} ]]; do
    line=${line%$'\r'}
    line=${line#"${line%%[![:space:]]*}"}
    line=${line%"${line##*[![:space:]]}"}
    [[ -z ${line} || ${line} == \#* ]] && continue
    paths+=("${line}")
  done <"${paths_file}"
fi
((${#paths[@]} > 0)) || {
  echo "パスがありません (--paths-file か <パス>)" >&2
  exit 2
}

material=""
for p in "${paths[@]}"; do
  if ! t=$(git -C "${repo}" rev-parse "HEAD:${p}" 2>/dev/null) || [[ ! ${t} =~ ^[0-9a-f]{40}$ ]]; then
    echo "hash が読めません (HEAD:${p})" >&2
    exit 1
  fi
  if ((${#paths[@]} == 1)); then
    printf '%s\n' "${t}"
    exit 0
  fi
  material+="${p} ${t}"$'\n'
done
printf '%s' "${material}" | sha256sum | cut -c1-40
