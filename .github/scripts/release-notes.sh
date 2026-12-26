#!/usr/bin/env bash
# shellcheck shell=bash
#
# dotfiles の公式 SemVer Release (.github/workflows/release.yml) のノート抽出と整合検査。
# VERSION・nix/lib/version.nix・CHANGELOG.md・.github/release-artifacts.json・タグ名の整合を検証し、
# CHANGELOG.md の該当版の節とアセット案内を stdout へ出力する。
#
#   bash .github/scripts/release-notes.sh [--check] [--repo <dir>] [--check-release-since <tag>] [<tag>]
#
# - --check: 整合検査のみ行い、stdout には何も出さず exit 0 (CI の nix.yml lint でも常時実行)
# - --check-release-since <tag>: 前タグ以降に追加された migrations/ が CHANGELOG.md 現行版から参照されているかも検証する
# - <tag>: 渡された場合、v<VERSION> または v<VERSION>-<prerelease> であることを検査する (git 履歴に前タグがあれば連動検証も行う)
# - 終了コード: 0 = 正常・1 = 不整合・2 = 引数の誤り
set -eu -o pipefail

usage() {
  echo "使い方: $0 [--check] [--repo <dir>] [--check-release-since <tag>] [<tag>]" >&2
  exit 2
}

die() {
  echo "release-notes.sh: $*" >&2
  exit 1
}

check_only=0
script_repo=$(
  cd -- "$(dirname "$0")/../.." &>/dev/null || exit
  pwd -P
)
root=${script_repo}
since_tag=""
tag=""

while (($# > 0)); do
  case $1 in
    --check) check_only=1 ;;
    --repo)
      root=${2:-}
      [[ -n ${root} ]] || usage
      shift
      ;;
    --repo=*)
      root=${1#*=}
      [[ -n ${root} ]] || usage
      ;;
    --check-release-since)
      since_tag=${2:-}
      [[ -n ${since_tag} ]] || usage
      shift
      ;;
    --check-release-since=*)
      since_tag=${1#*=}
      [[ -n ${since_tag} ]] || usage
      ;;
    -h | --help) usage ;;
    -*) usage ;;
    *)
      [[ -z ${tag} ]] || usage
      tag=$1
      ;;
  esac
  shift
done

version_file="${root}/VERSION"
nix_version_file="${root}/nix/lib/version.nix"
changelog_file="${root}/CHANGELOG.md"
artifacts_file="${root}/.github/release-artifacts.json"

[[ -f ${version_file} ]] || die "VERSION がありません: ${version_file}"
[[ -f ${nix_version_file} ]] || die "nix/lib/version.nix がありません: ${nix_version_file}"
[[ -f ${changelog_file} ]] || die "CHANGELOG.md がありません: ${changelog_file}"
[[ -f ${artifacts_file} ]] || die ".github/release-artifacts.json がありません: ${artifacts_file}"

# 1. VERSION は厳密な SemVer (MAJOR.MINOR.PATCH、先頭ゼロ不可) の 1 行
version_lines=$(wc -l <"${version_file}")
version=$(tr -d '\r\n' <"${version_file}")
if [[ ! ${version} =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
  die "VERSION の内容が SemVer (MAJOR.MINOR.PATCH) ではありません: '${version}'"
fi
if ((version_lines > 1)); then
  die "VERSION は 1 行だけで書いてください (${version_lines} 行あります)"
fi

# 2. nix/lib/version.nix と VERSION が完全一致
nix_version=$(awk '
  /^[ \t]*#/ { next }
  /^[ \t]*$/ { next }
  {
    line = $0
    sub(/^[ \t]+/, "", line)
    sub(/[ \t]+$/, "", line)
    if (line ~ /^"[^"]+"$/) {
      sub(/^"/, "", line)
      sub(/"$/, "", line)
      print line
      exit
    }
  }
' "${nix_version_file}")
if [[ ${nix_version} != "${version}" ]]; then
  die "nix/lib/version.nix ('${nix_version}') と VERSION ('${version}') が一致しません"
fi

# 3. タグ名が指定された場合、v<VERSION> または v<VERSION>-<prerelease> に一致
if [[ -n ${tag} ]]; then
  if [[ ${tag} == "v${version}" ]]; then
    :
  elif [[ ${tag} =~ ^v([0-9]+\.[0-9]+\.[0-9]+)-([0-9A-Za-z][0-9A-Za-z.-]*)$ ]] && [[ ${BASH_REMATCH[1]} == "${version}" ]]; then
    :
  else
    die "タグ '${tag}' が VERSION ('${version}') と一致しません (v${version} または v${version}-<prerelease> にしてください)"
  fi
fi

# 4. CHANGELOG.md に "## <VERSION> — <YYYY-MM-DD>" の見出しがあり、本文が空でないこと
heading=$(awk -v version="${version}" '
  /^## / {
    if ($2 == version) {
      print $0
      exit
    }
  }
' "${changelog_file}")
if [[ -z ${heading} ]]; then
  die "CHANGELOG.md に \"## ${version} — <YYYY-MM-DD>\" の節がありません"
fi
if [[ ! ${heading} =~ ^##\ ${version}\ —\ [0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then
  die "CHANGELOG.md の見出し形式が不正です: '${heading}' (期待: \"## ${version} — YYYY-MM-DD\")"
fi

section=$(awk -v version="${version}" '
  /^## / { if (found) exit; found = ($2 == version); next }
  found {
    line[++n] = $0
    if ($0 ~ /[^ \t]/) {
      if (!first) first = n
      last = n
    }
  }
  END {
    for (i = first; first && i <= last; i++) print line[i]
  }
' "${changelog_file}")
[[ -n ${section} ]] || die "CHANGELOG.md の \"## ${version}\" 節が空です"

# 5. .github/release-artifacts.json の形式と tree_path の実在検証
if ! jq -e '
  .schemaVersion == 1
  and (.artifacts | type == "array")
  and (.artifacts | length > 0)
  and all(.artifacts[];
    (.id | type == "string" and length > 0)
    and (.tree_path | type == "string" and length > 0)
    and (.tag_prefix | type == "string" and length > 0)
    and (.asset | type == "string" and length > 0)
    and (.sha256 | type == "string" and length > 0)
  )
' "${artifacts_file}" >/dev/null; then
  die ".github/release-artifacts.json の構造が不正です"
fi

while IFS= read -r tree_path; do
  [[ -n ${tree_path} ]] || continue
  if [[ ! -d "${root}/${tree_path}" ]]; then
    die ".github/release-artifacts.json の tree_path が存在しません: ${tree_path}"
  fi
done < <(jq -r '.artifacts[].tree_path' "${artifacts_file}")

# 6. migrations/ の構文検証と (前タグ指定・検出時は) CHANGELOG.md 参照連動検証
mig_mod=""
if [[ -f "${root}/tools/dotfiles-migrations/go.mod" ]]; then
  mig_mod="${root}/tools/dotfiles-migrations"
elif [[ -f "${script_repo}/tools/dotfiles-migrations/go.mod" ]]; then
  mig_mod="${script_repo}/tools/dotfiles-migrations"
fi
if [[ -n ${mig_mod} ]] && command -v go &>/dev/null; then
  effective_since=${since_tag}
  if [[ -z ${effective_since} && -n ${tag} ]] && command -v git &>/dev/null \
    && git -C "${root}" rev-parse --is-inside-work-tree &>/dev/null; then
    tags_out=$(git -C "${root}" tag --list 'v*' --merged HEAD --sort=-v:refname 2>/dev/null || true)
    while IFS= read -r t; do
      [[ ${t} =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || continue
      [[ ${t} == "v${version}" ]] && continue
      effective_since=${t}
      break
    done <<<"${tags_out}"
  fi
  lint_args=(lint --repo "${root}")
  if [[ -n ${effective_since} ]]; then
    lint_args+=(--check-release-since "${effective_since}")
  fi
  if ! lint_err=$(CGO_ENABLED=0 go -C "${mig_mod}" tool dotfiles-migrations "${lint_args[@]}" 2>&1 >/dev/null); then
    die "migrations/ の検証に失敗しました: ${lint_err}"
  fi
fi

if ((check_only == 1)); then
  exit 0
fi

# 配布アセット一覧を台帳から生成
asset_lines=$(jq -r '.artifacts[] | "- `\(.asset)` / `\(.sha256)` (`\(.id)`, `\(.tree_path)`)"' "${artifacts_file}")

cat <<EOF
## Changes

${section}

## Assets

${asset_lines}
- \`release-manifest.json\` / \`release-manifest.json.sha256\` (各アセットの git tree hash と SHA-256)

各バイナリは \`sha256sum --check --strict <asset>.sha256\` (Windows PowerShell は \`Get-FileHash\`) で検証できます。
EOF
