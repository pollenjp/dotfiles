#!/usr/bin/env bash
# shellcheck shell=bash
#
# 全 Windows バイナリの Release が揃った最新 commit を指すポインタブランチ (dist/ready) を前進させる。
# .github/workflows/dist-ready.yml から呼ぶ (dotfiles-private の docs/adr/188_*)。
#
#   dist-ready.sh [--repo <dir>] [--remote <name>] [--main-ref <ref>] [--ready-branch <name>] \
#     [--manifest-path <relpath>] [--max-commits <N>] [--dry-run] [--output-file <path>]
#
# 判定の決まり:
#   1. main-ref の先端から現在の dist/ready の位置まで (最大 max-commits 件。first-parent 順) を新しい commit から順にたどる。
#   2. 各 commit について、その commit の .github/release-artifacts.json を動的に読み、全エントリの key を算出する
#      (key_paths_file があれば .github/scripts/tree-key.sh --rev <sha>、無ければ git rev-parse <sha>:<tree_path>)。
#      加えて、該当 commit に win/tofu/provider/release-key-paths.txt が存在し .github/release-artifacts.json に
#      win-tofu-provider が未登録であれば、自前 Go Provider (win-tofu-provider-<key12>) も判定対象に含める。
#   3. 全エントリについて <tag_prefix><key12> Release (または該当 commit が公式タグ v<VERSION> と一致していればその v<VERSION> Release) が
#      published (非 draft) かつ期待する asset と sha256 アセットを持つ最新の commit を特定する。
#   4. 特定した commit が現在の dist/ready より厳密に進んでいるときだけ fast-forward push する (巻き戻し・force push は絶対にしない)。
#      dist/ready がまだ存在しない初回は新規作成する。
#
# 環境変数: GH_REPO (owner/repo)、GH_TOKEN (gh が使う。https://github.com/ への push にも gh auth git-credential 経由で使う)
# 終了コード: 0 = 正常 (前進した・最新・まだ準備中のいずれか)・1 = 検証失敗 / 巻き戻し検知 / gh・git 失敗・2 = 引数の誤り
set -eu -o pipefail

usage() {
  cat >&2 <<'EOF'
使い方:
  dist-ready.sh [--repo <dir>] [--remote <name>] [--main-ref <ref>] [--ready-branch <name>] \
    [--manifest-path <relpath>] [--max-commits <N>] [--dry-run] [--output-file <path>]
EOF
  exit 2
}

repo_dir=.
remote=origin
main_ref=origin/main
ready_branch=dist/ready
manifest_path=.github/release-artifacts.json
max_commits=30
dry_run=0
output_file=""

# 1 層 Pre-release 配布の自前 Go Provider (win-tofu-provider-release.yml)。
# .github/release-artifacts.json にまだ登録されていない commit でも release-key-paths.txt があれば判定に含める。
tofu_provider_tree_path=win/tofu/provider
tofu_provider_key_paths_file=win/tofu/provider/release-key-paths.txt
# dotfiles-ref.LINT.IfChange(win-tofu-provider-release-asset)
tofu_provider_tag_prefix=win-tofu-provider-
tofu_provider_asset=terraform-provider-windotfiles.exe
tofu_provider_sha256=${tofu_provider_asset}.sha256
# dotfiles-ref.LINT.ThenChange(.github/scripts/win-tofu-provider-publish.sh:win-tofu-provider-release-asset, .github/workflows/win-tofu-provider-release.yml:win-tofu-provider-release-asset, win/runner/src/steps/tofu_provider.rs:win-tofu-provider-release-asset)

while (($# > 0)); do
  case $1 in
    --repo)
      repo_dir=${2:-}
      shift
      ;;
    --remote)
      remote=${2:-}
      shift
      ;;
    --main-ref)
      main_ref=${2:-}
      shift
      ;;
    --ready-branch)
      ready_branch=${2:-}
      shift
      ;;
    --manifest-path)
      manifest_path=${2:-}
      shift
      ;;
    --max-commits)
      max_commits=${2:-}
      shift
      ;;
    --dry-run) dry_run=1 ;;
    --output-file)
      output_file=${2:-}
      shift
      ;;
    -h | --help)
      usage
      ;;
    *) usage ;;
  esac
  shift
done

[[ -d ${repo_dir} && -n ${remote} && -n ${main_ref} && -n ${ready_branch} && -n ${manifest_path} ]] || usage
[[ ${max_commits} =~ ^[1-9][0-9]*$ ]] || {
  echo "--max-commits は 1 以上の整数で指定してください: ${max_commits}" >&2
  exit 2
}
[[ -n ${GH_REPO:-} ]] || {
  echo "環境変数 GH_REPO (owner/repo) がありません" >&2
  exit 2
}

script_dir=$(cd -- "$(dirname -- "$0")" && pwd -P)
work=$(mktemp -d)
trap 'rm -rf "${work}"' EXIT

write_outputs() {
  local status=$1 current=$2 target=$3 updated=$4
  [[ -n ${output_file} ]] || return 0
  {
    printf 'status=%s\n' "${status}"
    printf 'current_sha=%s\n' "${current}"
    printf 'target_sha=%s\n' "${target}"
    printf 'updated=%s\n' "${updated}"
  } >>"${output_file}"
}

# GitHub HTTPS remote かつ GH_TOKEN があるときは gh auth git-credential を一時指定して push / fetch する
git_remote_cmd() {
  local url
  url=$(git -C "${repo_dir}" config --get "remote.${remote}.url" 2>/dev/null || true)
  if [[ -n ${GH_TOKEN:-} && ${url} == https://github.com/* ]]; then
    git -c credential.https://github.com.helper= \
      -c 'credential.https://github.com.helper=!gh auth git-credential' \
      -C "${repo_dir}" "$@"
  else
    git -C "${repo_dir}" "$@"
  fi
}

# tag の Release 情報 (isDraft, assets) を 1 回だけ gh で引いて cache に保存する
# 返り値: 0 = 取得済み (ファイルに JSON または NONE を保存), 1 = API 失敗
fetch_release_meta() {
  local rel_tag=$1
  local cache_key cache_file err_file json
  cache_key=$(printf '%s' "${rel_tag}" | tr -c 'A-Za-z0-9._-' '_')
  cache_file="${work}/tag_${cache_key}"
  if [[ -f ${cache_file} ]]; then
    return 0
  fi
  err_file="${work}/gh.err"
  if json=$(gh release view "${rel_tag}" --json isDraft,assets 2>"${err_file}" </dev/null); then
    printf '%s\n' "${json}" >"${cache_file}"
    return 0
  fi
  if grep -qi 'release not found' "${err_file}"; then
    printf 'NONE\n' >"${cache_file}"
    return 0
  fi
  cat "${err_file}" >&2
  return 1
}

# 指定 tag の Release が published (非 draft) かつ asset と sha_file を両方持つか
# 返り値: 0 = 揃っている, 1 = 未公開 / draft / アセット欠損, 2 = API 失敗
release_has_assets() {
  local rel_tag=$1 asset=$2 sha_file=$3
  local cache_key cache_file
  if ! fetch_release_meta "${rel_tag}"; then
    return 2
  fi
  cache_key=$(printf '%s' "${rel_tag}" | tr -c 'A-Za-z0-9._-' '_')
  cache_file="${work}/tag_${cache_key}"
  if [[ $(<"${cache_file}") == NONE ]]; then
    return 1
  fi
  if jq -e --arg a "${asset}" --arg s "${sha_file}" \
    '(.isDraft == false) and (([.assets[].name] | index($a)) != null) and (([.assets[].name] | index($s)) != null)' \
    "${cache_file}" >/dev/null; then
    return 0
  fi
  return 1
}

# commit sha に対するエントリの key (40 字 hex)
entry_key_at() {
  local sha=$1 tree_path=$2 paths_file=$3
  local k
  if [[ ${paths_file} != - ]]; then
    k=$(bash "${script_dir}/tree-key.sh" --repo "${repo_dir}" --rev "${sha}" --paths-file "${paths_file}") || return 1
  else
    k=$(git -C "${repo_dir}" rev-parse "${sha}:${tree_path}" 2>/dev/null) || return 1
  fi
  if [[ ! ${k} =~ ^[0-9a-f]{40}$ ]]; then
    echo "key が読めません (${sha}:${tree_path}): ${k}" >&2
    return 1
  fi
  printf '%s\n' "${k}"
}

# commit sha が公式タグ v<VERSION> と一致していればそのタグ名を返す (一致しなければ空)
official_tag_for_commit() {
  local sha=$1
  local ver tag_sha
  ver=$(git -C "${repo_dir}" show "${sha}:VERSION" 2>/dev/null | tr -d '\r\n' || true)
  if [[ ! ${ver} =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
    return 0
  fi
  tag_sha=$(git -C "${repo_dir}" rev-parse --verify --quiet "refs/tags/v${ver}^{commit}" 2>/dev/null || true)
  if [[ ${tag_sha} == "${sha}" ]]; then
    printf 'v%s\n' "${ver}"
  fi
}

# commit sha の全エントリが published かつ必要アセット完備か判定する
# 返り値: 0 = 全揃い, 1 = 未揃い, 2 = API 失敗
commit_is_ready() {
  local sha=$1
  local manifest_json official_tag id tree_path key_paths_file tag_prefix asset sha_file
  local key short primary_tag rc count=0 has_tofu_provider=0

  if ! manifest_json=$(git -C "${repo_dir}" show "${sha}:${manifest_path}" 2>/dev/null); then
    echo "  ${sha:0:12}: ${manifest_path} が無いためスキップ"
    return 1
  fi

  official_tag=$(official_tag_for_commit "${sha}")
  local entries
  if ! entries=$(jq -r '.artifacts[] | [.id, .tree_path, (.key_paths_file // "-"), .tag_prefix, .asset, .sha256] | @tsv' <<<"${manifest_json}"); then
    echo "  ${sha:0:12}: ${manifest_path} の解析に失敗したためスキップ" >&2
    return 1
  fi

  while IFS=$'\t' read -r id tree_path key_paths_file tag_prefix asset sha_file; do
    [[ -n ${id} ]] || continue
    if [[ ${id} == win-tofu-provider ]]; then
      has_tofu_provider=1
    fi
    count=$((count + 1))
    if ! key=$(entry_key_at "${sha}" "${tree_path}" "${key_paths_file}"); then
      echo "  ${sha:0:12}: ${id} の key を算出できないため未準備"
      return 1
    fi
    short=${key:0:12}
    primary_tag="${tag_prefix}${short}"
    rc=0
    release_has_assets "${primary_tag}" "${asset}" "${sha_file}" || rc=$?
    if ((rc == 2)); then
      return 2
    fi
    if ((rc == 0)); then
      continue
    fi
    if [[ -n ${official_tag} ]]; then
      rc=0
      release_has_assets "${official_tag}" "${asset}" "${sha_file}" || rc=$?
      if ((rc == 2)); then
        return 2
      fi
      if ((rc == 0)); then
        continue
      fi
    fi
    echo "  ${sha:0:12}: 未公開 (${id}: ${primary_tag}${official_tag:+ / ${official_tag}})"
    return 1
  done <<<"${entries}"

  if ((count == 0)); then
    echo "  ${sha:0:12}: ${manifest_path} の artifacts が空のためスキップ"
    return 1
  fi

  # .github/release-artifacts.json に未登録でも win/tofu/provider/release-key-paths.txt がある commit では
  # win-tofu-provider-<key12> の Pre-release 公開も必須とする (win-tofu-provider-release.yml)
  if ((has_tofu_provider == 0)) \
    && git -C "${repo_dir}" cat-file -e "${sha}:${tofu_provider_key_paths_file}" 2>/dev/null; then
    if ! key=$(entry_key_at "${sha}" "${tofu_provider_tree_path}" "${tofu_provider_key_paths_file}"); then
      echo "  ${sha:0:12}: win-tofu-provider の key を算出できないため未準備"
      return 1
    fi
    short=${key:0:12}
    primary_tag="${tofu_provider_tag_prefix}${short}"
    rc=0
    release_has_assets "${primary_tag}" "${tofu_provider_asset}" "${tofu_provider_sha256}" || rc=$?
    if ((rc == 2)); then
      return 2
    fi
    if ((rc != 0)); then
      if [[ -n ${official_tag} ]]; then
        rc=0
        release_has_assets "${official_tag}" "${tofu_provider_asset}" "${tofu_provider_sha256}" || rc=$?
        if ((rc == 2)); then
          return 2
        fi
        if ((rc == 0)); then
          return 0
        fi
      fi
      echo "  ${sha:0:12}: 未公開 (win-tofu-provider: ${primary_tag})"
      return 1
    fi
  fi

  return 0
}

main_sha=$(git -C "${repo_dir}" rev-parse --verify "${main_ref}^{commit}")

ready_sha=""
ls_out=$(git_remote_cmd ls-remote --heads "${remote}" "refs/heads/${ready_branch}")
if [[ -n ${ls_out} ]]; then
  git_remote_cmd fetch --quiet "${remote}" "+refs/heads/${ready_branch}:refs/remotes/${remote}/${ready_branch}"
  ready_sha=$(git -C "${repo_dir}" rev-parse --verify "refs/remotes/${remote}/${ready_branch}^{commit}")
fi

if [[ -n ${ready_sha} ]]; then
  echo "現在の ${ready_branch}: ${ready_sha}"
  if [[ ${ready_sha} == "${main_sha}" ]]; then
    echo "既に最新です (${ready_branch} == ${main_ref}: ${main_sha:0:12})"
    write_outputs "up-to-date" "${ready_sha}" "${ready_sha}" "false"
    exit 0
  fi
  if ! git -C "${repo_dir}" merge-base --is-ancestor "${ready_sha}" "${main_sha}"; then
    echo "::error::${ready_branch} (${ready_sha}) が ${main_ref} (${main_sha}) の祖先ではありません (巻き戻し・force push は行いません)" >&2
    exit 1
  fi
  rev_range="${ready_sha}..${main_sha}"
else
  echo "現在の ${ready_branch}: なし (初回作成)"
  rev_range="${main_sha}"
fi

candidates=$(git -C "${repo_dir}" rev-list --first-parent --max-count="${max_commits}" "${rev_range}")
if [[ -z ${candidates} ]]; then
  echo "検査対象の commit がありません (${rev_range})"
  write_outputs "no-candidates" "${ready_sha}" "${ready_sha}" "false"
  exit 0
fi

target_sha=""
while IFS= read -r sha; do
  [[ -n ${sha} ]] || continue
  rc=0
  commit_is_ready "${sha}" || rc=$?
  if ((rc == 2)); then
    echo "::error::GitHub Release の照会に失敗しました (${sha})" >&2
    exit 1
  fi
  if ((rc == 0)); then
    target_sha=${sha}
    echo "準備完了 commit を特定: ${target_sha}"
    break
  fi
done <<<"${candidates}"

if [[ -z ${target_sha} ]]; then
  echo "前進できる commit がまだありません (最大 ${max_commits} 件を確認。現在: ${ready_sha:-なし})"
  write_outputs "waiting" "${ready_sha}" "${ready_sha}" "false"
  exit 0
fi

if [[ -n ${ready_sha} ]]; then
  if [[ ${target_sha} == "${ready_sha}" ]] \
    || ! git -C "${repo_dir}" merge-base --is-ancestor "${ready_sha}" "${target_sha}"; then
    echo "::error::前進のみ許可されています (${ready_sha} -> ${target_sha})" >&2
    exit 1
  fi
fi

if ((dry_run == 1)); then
  echo "[dry-run] ${ready_branch} を更新予定: ${ready_sha:-<新規>} -> ${target_sha}"
  write_outputs "dry-run" "${ready_sha}" "${target_sha}" "false"
  exit 0
fi

git_remote_cmd push "${remote}" "${target_sha}:refs/heads/${ready_branch}"
echo "${ready_branch} を前進させました: ${ready_sha:-<新規>} -> ${target_sha}"
write_outputs "updated" "${ready_sha}" "${target_sha}" "true"
