#!/usr/bin/env bash
# shellcheck shell=bash
#
# dotfiles の公式 SemVer Release (v*) の組み立て・公開スクリプト。
# .github/workflows/release.yml から 2 段階で呼ぶ:
#
#   1) 収集 (--collect):
#      release-publish.sh --collect --manifest <.github/release-artifacts.json> \
#        --repo <dir> --out <dist_dir> --plan <plan.json>
#      各エントリの key (key_paths_file があれば、その一覧の dir の tree から .github/scripts/tree-key.sh で作る値。無ければ
#      tree hash (git rev-parse HEAD:<tree_path>)) を求め、
#      既存の <tag_prefix><key12> Release が公開済みならアセット + .sha256 をダウンロードし
#      sha256sum で検証して <dist_dir> に置く。未公開・draft・欠損のものは plan.json に
#      need_build=true として記録する。
#
#   2) 確定・公開 (--finalize):
#      release-publish.sh --finalize --manifest <.github/release-artifacts.json> \
#        --repo <dir> --dist <dist_dir> --tag <vX.Y.Z[-pre]> --commit <40字> \
#        --notes-file <notes.md> [--dry-run] [--draft]
#      <dist_dir> に全エントリのアセットと .sha256 が揃い整合することを検証し、
#      release-manifest.json と release-manifest.json.sha256 を生成して公式 Release を作る。
#      タグに '-' を含む場合 (例: v1.0.0-rc.1) は --prerelease、含まない本番タグ (v1.0.0) は
#      非 Pre-release の公式 Latest Release として公開する (--draft 指定時は下書き作成)。
#
# 環境変数: GH_REPO (owner/repo)、GH_TOKEN (gh が使う)
# 終了コード: 0 = 正常・1 = 検証失敗 / gh 失敗・2 = 引数の誤り
set -eu -o pipefail

usage() {
  cat >&2 <<'EOF'
使い方:
  release-publish.sh --collect --manifest <json> --repo <dir> --out <dir> --plan <json>
  release-publish.sh --finalize --manifest <json> --repo <dir> --dist <dir> --tag <tag> --commit <40字> --notes-file <file> [--dry-run] [--draft]
EOF
  exit 2
}

mode=""
manifest=""
repo_dir=""
out_dir=""
plan_file=""
dist_dir=""
tag=""
commit=""
notes_file=""
dry_run=0
draft=0

while (($# > 0)); do
  case $1 in
    --collect) mode=collect ;;
    --finalize) mode=finalize ;;
    --manifest)
      manifest=${2:-}
      shift
      ;;
    --repo)
      repo_dir=${2:-}
      shift
      ;;
    --out)
      out_dir=${2:-}
      shift
      ;;
    --plan)
      plan_file=${2:-}
      shift
      ;;
    --dist)
      dist_dir=${2:-}
      shift
      ;;
    --tag)
      tag=${2:-}
      shift
      ;;
    --commit)
      commit=${2:-}
      shift
      ;;
    --notes-file)
      notes_file=${2:-}
      shift
      ;;
    --dry-run) dry_run=1 ;;
    --draft) draft=1 ;;
    *) usage ;;
  esac
  shift
done

[[ -n ${mode} && -f ${manifest} && -d ${repo_dir} ]] || usage
[[ -n ${GH_REPO:-} ]] || {
  echo "環境変数 GH_REPO (owner/repo) がありません" >&2
  exit 2
}

work=$(mktemp -d)
trap 'rm -rf "${work}"' EXIT
script_dir=$(cd -- "$(dirname -- "$0")" && pwd -P)

# Release の状態: none / draft / published
release_state() {
  local rel_tag=$1
  local err=${work}/view.err
  local is_draft
  if is_draft=$(gh release view "${rel_tag}" --json isDraft --jq '.isDraft' 2>"${err}" </dev/null); then
    if [[ ${is_draft} == true ]]; then
      echo draft
    else
      echo published
    fi
    return 0
  fi
  if grep -qi 'release not found' "${err}"; then
    echo none
    return 0
  fi
  cat "${err}" >&2
  return 1
}

# エントリの key。key_paths_file (- は無し) があれば、その一覧のパス (dir とファイル) の git の object から tree-key.sh で作る。無ければ tree_key
entry_key() {
  local tree_path=$1 paths_file=$2
  if [[ ${paths_file} != - ]]; then
    bash "${script_dir}/tree-key.sh" --repo "${repo_dir}" --paths-file "${paths_file}"
  else
    tree_key "${tree_path}"
  fi
}

# git rev-parse HEAD:<tree_path> を返す (40 桁 hex)
tree_key() {
  local tree_path=$1
  local k
  k=$(git -C "${repo_dir}" rev-parse "HEAD:${tree_path}") || return 1
  if [[ ! ${k} =~ ^[0-9a-f]{40}$ ]]; then
    echo "tree hash が読めません (HEAD:${tree_path}): ${k}" >&2
    return 1
  fi
  printf '%s\n' "${k}"
}

if [[ ${mode} == collect ]]; then
  [[ -n ${out_dir} && -n ${plan_file} ]] || usage
  mkdir -p "${out_dir}"
  plan_items='[]'

  while IFS=$'\t' read -r id tree_path key_paths_file tag_prefix asset sha_file; do
    key=$(entry_key "${tree_path}" "${key_paths_file}")
    short=${key:0:12}
    source_tag="${tag_prefix}${short}"
    st=$(release_state "${source_tag}")
    reused=false
    need_build=true

    if [[ ${st} == published ]]; then
      dl_dir="${work}/dl-${id}"
      mkdir -p "${dl_dir}"
      if gh release download "${source_tag}" --pattern "${asset}" --pattern "${sha_file}" --dir "${dl_dir}" </dev/null \
        && [[ -f "${dl_dir}/${asset}" && -f "${dl_dir}/${sha_file}" ]] \
        && (cd "${dl_dir}" && sha256sum --check --strict "${sha_file}" >/dev/null); then
        cp "${dl_dir}/${asset}" "${dl_dir}/${sha_file}" "${out_dir}/"
        reused=true
        need_build=false
        echo "再利用: ${id} (${source_tag} → ${asset})"
      else
        echo "警告: ${source_tag} のアセット取得または sha256 検証に失敗したためビルドに回します (${id})" >&2
      fi
    else
      echo "未公開のためビルド予定: ${id} (${source_tag}: ${st})"
    fi

    plan_items=$(jq \
      --arg id "${id}" \
      --arg tree_path "${tree_path}" \
      --arg key "${key}" \
      --arg source_tag "${source_tag}" \
      --arg asset "${asset}" \
      --arg sha256 "${sha_file}" \
      --argjson reused "${reused}" \
      --argjson need_build "${need_build}" \
      '. + [{
        id: $id,
        tree_path: $tree_path,
        key: $key,
        source_tag: $source_tag,
        asset: $asset,
        sha256: $sha256,
        reused: $reused,
        need_build: $need_build
      }]' <<<"${plan_items}")
  done < <(jq -r '.artifacts[] | [.id, .tree_path, (.key_paths_file // "-"), .tag_prefix, .asset, .sha256] | @tsv' "${manifest}")

  mkdir -p "$(dirname "${plan_file}")"
  jq -n --argjson artifacts "${plan_items}" '{schemaVersion: 1, artifacts: $artifacts}' >"${plan_file}"
  exit 0
fi

# --finalize
[[ -d ${dist_dir} && -n ${tag} && ${commit} =~ ^[0-9a-f]{40}$ && -f ${notes_file} ]] || usage

version_file="${repo_dir}/VERSION"
[[ -f ${version_file} ]] || {
  echo "::error::VERSION がありません: ${version_file}"
  exit 1
}
version=$(tr -d '\r\n' <"${version_file}")

is_prerelease=0
if [[ ${tag} == *-* ]]; then
  is_prerelease=1
fi

manifest_entries='[]'
upload_files=()

while IFS=$'\t' read -r id tree_path key_paths_file tag_prefix asset sha_file; do
  key=$(entry_key "${tree_path}" "${key_paths_file}")
  short=${key:0:12}
  source_tag="${tag_prefix}${short}"

  for f in "${asset}" "${sha_file}"; do
    if [[ ! -f "${dist_dir}/${f}" ]]; then
      echo "::error::${dist_dir}/${f} がありません (${id})"
      exit 1
    fi
  done

  if ! (cd "${dist_dir}" && sha256sum --check --strict "${sha_file}"); then
    echo "::error::${dist_dir}/${asset} の sha256 が ${sha_file} と一致しません (${id})"
    exit 1
  fi

  actual_sha=$(awk '{print tolower($1); exit}' "${dist_dir}/${sha_file}")
  manifest_entries=$(jq \
    --arg id "${id}" \
    --arg tree_path "${tree_path}" \
    --arg key "${key}" \
    --arg source_tag "${source_tag}" \
    --arg asset "${asset}" \
    --arg sha256 "${actual_sha}" \
    '. + [{
      id: $id,
      tree_path: $tree_path,
      key: $key,
      source_tag: $source_tag,
      asset: $asset,
      sha256: $sha256
    }]' <<<"${manifest_entries}")

  upload_files+=("${dist_dir}/${asset}" "${dist_dir}/${sha_file}")
done < <(jq -r '.artifacts[] | [.id, .tree_path, (.key_paths_file // "-"), .tag_prefix, .asset, .sha256] | @tsv' "${manifest}")

manifest_out="${dist_dir}/release-manifest.json"
manifest_sha="${dist_dir}/release-manifest.json.sha256"
jq -n \
  --arg tag "${tag}" \
  --arg version "${version}" \
  --arg commit "${commit}" \
  --argjson artifacts "${manifest_entries}" \
  '{
    schemaVersion: 1,
    tag: $tag,
    version: $version,
    commit: $commit,
    artifacts: $artifacts
  }' >"${manifest_out}"
(cd "${dist_dir}" && sha256sum "release-manifest.json" >"release-manifest.json.sha256")
(cd "${dist_dir}" && sha256sum --check --strict "release-manifest.json.sha256")

upload_files+=("${manifest_out}" "${manifest_sha}")

if ((dry_run == 1)); then
  echo "DRY-RUN: 公式 Release を作成予定"
  echo "  tag: ${tag}"
  echo "  version: ${version}"
  echo "  commit: ${commit}"
  if ((is_prerelease == 1)); then
    echo "  channel: prerelease"
  else
    echo "  channel: latest"
  fi
  if ((draft == 1)); then
    echo "  draft: true"
  else
    echo "  draft: false"
  fi
  echo "  assets:"
  for f in "${upload_files[@]}"; do
    echo "    - $(basename "${f}")"
  done
  cat "${manifest_out}"
  exit 0
fi

st=$(release_state "${tag}")
case ${st} in
  published)
    echo "::error::Release ${tag} は既に公開済みです (上書きしません)"
    exit 1
    ;;
  draft)
    echo "既存の draft Release を削除して作り直します: ${tag}"
    gh release delete "${tag}" --yes </dev/null
    ;;
  none) ;;
esac

create_args=(
  "${tag}"
  "${upload_files[@]}"
  --verify-tag
  --title "dotfiles ${tag}"
  --notes-file "${notes_file}"
)
if ((is_prerelease == 1)); then
  create_args+=(--prerelease)
else
  create_args+=(--latest)
fi
if ((draft == 1)); then
  create_args+=(--draft)
fi

gh release create "${create_args[@]}" </dev/null
echo "公開しました: ${tag}"
