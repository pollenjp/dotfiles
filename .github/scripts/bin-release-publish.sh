#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/pkgs/<tool> (pjp-tools・agent-selector・将来の pjp-ghq-pull 等) の Windows の exe の zip を、
# key (git rev-parse HEAD:<tree_path>) ごとの GitHub の Release (第 1 段 Pre-release) に置く共通スクリプト。
# .github/release-artifacts.json のエントリ (--id <id>) から tree_path・tag_prefix・asset・sha256 を引く。
# .github/workflows/<tool>-release.yml の公開の job (--publish) と、PR の dry-run (--dry-run) が流す
# (決まりは runner の exe の .github/scripts/win-runner-publish.sh と同じ。dotfiles-private の
# docs/adr/117_win_runner_exe_release_*・docs/adr/124_*・docs/adr/135_*)。
#
#   bin-release-publish.sh --id <id> --dry-run|--publish --key <40 字> --commit <40 字> --dist <dir> \
#     [--manifest <json>] [--summary <text>] [--entry-exe <exe>] [--readme-section <text>] [--commit-label <text>]
#   bin-release-publish.sh --id <id> --state --key <40 字> [--manifest <json>]
#
# 環境変数: GH_TOKEN (--publish は contents: write。--dry-run は読むだけでよい)・GH_REPO (owner/repo)
#
# --publish:
#   1. tag <tag_prefix><key の頭 12 字> の Release があり draft でなければ、作らない。公開してある asset が公開してある .sha256 と合うかだけを見る
#      (合わなければ 1)。今回の build とはバイトで比べない (MSVC の link は PE の頭に時刻を書き、zip にも時刻が入るので、同じ key でも build は
#      再現しない)。draft のまま残ったもの (前の job が途中で止まった) は消して作り直す
#   2. 無ければ、公開時点の既定ブランチ main の HEAD を親にして tree を同じにした Release 用の commit を git の API で作り、その commit に tag を
#      付けて Release を作る (prerelease。asset は <dist> の <asset> と <sha256>)。tag を main の外の commit に付けるのは、clone の git fetch に
#      tag を拾わせないため。親に <commit> でなく公開時点の main の HEAD を使うのは、build 中に後続 merge で .github/workflows/ が進んだとき、
#      workflows 権限を持たない GITHUB_TOKEN が HTTP 403 で弾かれるのを防ぐため (公開中にさらに main が進んで 403 になったときは、新しい main の
#      HEAD で最大 3 回まで作り直す)
#   3. <tag_prefix> の Release のうち、30 日より古いものを、新しい方から 20 本を残して消す (tag も)。今の key の Release は消さない (30 日より前の
#      中身に戻した push でも、main の HEAD に合う asset を残す)。公式 SemVer Release (v*) や別 prefix は対象外
# --dry-run: 何も書かず、すること (作る・作らない・消す) を出す
# --state: Release の様子 (none・draft・published) だけを 1 行で出す (公開の job が attestation を作るかを決める)
#
# 終了コード: 0 = 済んだ・1 = 公開してある asset が .sha256 と合わない・gh が落ちた・2 = 引数の誤り
set -eu -o pipefail

keep_newest=20
max_age_days=30
max_create_retries=3

script_dir=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)

usage() {
  cat >&2 <<EOF
使い方:
  $0 --id <id> --dry-run|--publish --key <40 字> --commit <40 字> --dist <dir> [--manifest <json>] [--summary <text>] [--entry-exe <exe>] [--readme-section <text>] [--commit-label <text>]
  $0 --id <id> --state --key <40 字> [--manifest <json>]
EOF
  exit 2
}

id=
mode=
key=
commit=
dist=
manifest=${script_dir}/../release-artifacts.json
summary=
entry_exe=
readme_section=
commit_label=

while (($# > 0)); do
  case $1 in
    --dry-run | --publish | --state) mode=${1#--} ;;
    --id)
      id=${2:-}
      shift
      ;;
    --key)
      key=${2:-}
      shift
      ;;
    --commit)
      commit=${2:-}
      shift
      ;;
    --dist)
      dist=${2:-}
      shift
      ;;
    --manifest)
      manifest=${2:-}
      shift
      ;;
    --summary)
      summary=${2:-}
      shift
      ;;
    --entry-exe)
      entry_exe=${2:-}
      shift
      ;;
    --readme-section)
      readme_section=${2:-}
      shift
      ;;
    --commit-label)
      commit_label=${2:-}
      shift
      ;;
    *) usage ;;
  esac
  shift
done

[[ -n ${id} && -n ${mode} && ${key} =~ ^[0-9a-f]{40}$ ]] || usage
[[ ${mode} == state || (${commit} =~ ^[0-9a-f]{40}$ && -n ${dist}) ]] || usage
[[ -f ${manifest} ]] || {
  echo "release-artifacts.json がありません: ${manifest}" >&2
  exit 2
}
[[ -n ${GH_REPO:-} ]] || {
  echo "環境変数 GH_REPO (owner/repo) がありません" >&2
  exit 2
}

entry=$(jq -r --arg id "${id}" \
  '.artifacts[] | select(.id == $id) | [.tree_path, .tag_prefix, .asset, .sha256] | @tsv' \
  "${manifest}")
if [[ -z ${entry} ]]; then
  echo "release-artifacts.json に id '${id}' がありません: ${manifest}" >&2
  exit 2
fi
IFS=$'\t' read -r tree_path tag_prefix asset_name sha_name <<<"${entry}"
if [[ -z ${tree_path} || -z ${tag_prefix} || -z ${asset_name} || -z ${sha_name} ]]; then
  echo "release-artifacts.json の '${id}' の定義が欠けています: ${manifest}" >&2
  exit 2
fi
if [[ ! ${tag_prefix} =~ ^[A-Za-z0-9._-]+$ ]]; then
  echo "release-artifacts.json の tag_prefix が不正です: ${tag_prefix}" >&2
  exit 2
fi

: "${summary:=${id} (${tree_path}) の Windows の exe (${asset_name})}"
: "${entry_exe:=${id}.exe}"
: "${readme_section:=${id}}"
: "${commit_label:=${id} の exe}"

short=${key:0:12}
tag=${tag_prefix}${short}
work=$(mktemp -d)
trap 'rm -rf "${work}"' EXIT

# 既定ブランチ main の HEAD の commit SHA を引く
main_head() {
  local sha
  sha=$(gh api "repos/${GH_REPO}/git/ref/heads/main" --jq '.object.sha' </dev/null) || return 1
  if [[ ! ${sha} =~ ^[0-9a-f]{40}$ ]]; then
    echo "refs/heads/main の SHA が読めません: ${sha}" >&2
    return 1
  fi
  printf '%s\n' "${sha}"
}

# Release の様子: none (無い)・draft・published。読めなければ 1 で返す
release_state() {
  local err=${work}/view.err
  local draft
  if draft=$(gh release view "${tag}" --json isDraft --jq '.isDraft' 2>"${err}" </dev/null); then
    if [[ ${draft} == true ]]; then echo draft; else echo published; fi
    return 0
  fi
  if grep -qi 'release not found' "${err}"; then
    echo none
    return 0
  fi
  cat "${err}" >&2
  return 1
}

# 公開してある asset が、公開してある .sha256 と合うか (合わなければ 1)
verify_published() {
  local dir=${work}/published
  mkdir -p "${dir}"
  gh release download "${tag}" --pattern "${asset_name}" --pattern "${sha_name}" --dir "${dir}" </dev/null || return 1
  (cd "${dir}" && sha256sum --check --strict "${sha_name}") || return 1
}

# 消す Release の tag (30 日より古く、新しい方から 20 本に入らないもの。今の key の tag は除く)
stale_tags() {
  local cutoff
  local listed
  local i=0
  local created name
  cutoff=$(date -u -d "${max_age_days} days ago" +%Y-%m-%dT%H:%M:%SZ) || return 1
  listed=$(gh release list --limit 1000 --json tagName,createdAt \
    --jq ".[] | select(.tagName | startswith(\"${tag_prefix}\")) | [.createdAt, .tagName] | @tsv" </dev/null) || return 1
  while IFS=$'\t' read -r created name; do
    [[ -n ${name} && ${name} != "${tag}" ]] || continue
    i=$((i + 1))
    if ((i > keep_newest)) && [[ ${created} < ${cutoff} ]]; then
      printf '%s\n' "${name}"
    fi
  done < <(printf '%s\n' "${listed}" | sort -r)
}

notes() {
  cat <<EOF
${summary}。key (${tree_path} の git の tree の hash) は ${key}、この key を初めて作った commit は ${commit}。

dotfiles の Windows の runner の手順 ${id} が、clone の HEAD の ${tree_path} に合う key の zip を落とし、${sha_name} と、${entry_exe} が --version で名乗る key を確かめてから %LOCALAPPDATA%\\dotfiles\\bin\\ に置く (win/README.md の「${readme_section}」)。

来歴 (どの workflow がどの commit から作ったか) の確かめ方: gh attestation verify ${asset_name} -R ${GH_REPO}
EOF
}

state=$(release_state)
if [[ ${mode} == state ]]; then
  echo "${state}"
  exit 0
fi
echo "Release ${tag}: ${state}"

case ${mode}:${state} in
  dry-run:published) echo "作らない (同じ key の Release がある。公開してある zip と .sha256 が合うかだけを見る)" ;;
  dry-run:draft) echo "draft を消して作り直す: ${tag}" ;;
  dry-run:none) echo "作る: ${tag} (公開時点の main の HEAD を親にした Release 用の commit に tag を付ける。ビルド元は ${commit}、asset は ${dist} の ${asset_name} と ${sha_name})" ;;
  publish:published)
    if ! verify_published; then
      echo "::error::公開してある ${tag} の ${asset_name} が、公開してある ${sha_name} と合わない (Release が壊れているか、差し替えられている)"
      exit 1
    fi
    echo "作らない (同じ key の Release があり、公開してある zip は .sha256 と合う)"
    ;;
  publish:draft | publish:none)
    if [[ ${state} == draft ]]; then
      echo "draft を消して作り直す: ${tag}"
      gh release delete "${tag}" --yes </dev/null
    fi
    for f in "${asset_name}" "${sha_name}"; do
      [[ -f ${dist}/${f} ]] || {
        echo "::error::${dist}/${f} がありません"
        exit 1
      }
    done
    (cd "${dist}" && sha256sum --check --strict "${sha_name}")
    notes >"${work}/notes.md"
    head_commit=$(main_head)
    attempt=0
    create_err=${work}/create.err
    while true; do
      tree=$(gh api "repos/${GH_REPO}/git/commits/${head_commit}" --jq '.tree.sha' </dev/null)
      release_commit=$(gh api --method POST "repos/${GH_REPO}/git/commits" \
        -f message="${id} ${short} (${commit:0:12} から作った${commit_label} の Release の印)" \
        -f tree="${tree}" -f "parents[]=${head_commit}" --jq '.sha' </dev/null)
      if gh release create "${tag}" "${dist}/${asset_name}" "${dist}/${sha_name}" \
        --target "${release_commit}" --prerelease --title "${id} ${short}" --notes-file "${work}/notes.md" \
        2>"${create_err}" </dev/null; then
        echo "作った: ${tag} (tag は ${release_commit}、親は ${head_commit})"
        break
      fi
      cat "${create_err}" >&2
      if ! grep -qE 'HTTP 403\b' "${create_err}"; then
        exit 1
      fi
      if ((attempt >= max_create_retries)); then
        echo "::error::${tag} の作成が HTTP 403 で失敗し、リトライ上限 (${max_create_retries} 回) に達した"
        exit 1
      fi
      next_head=$(main_head)
      if [[ ${next_head} == "${head_commit}" ]]; then
        exit 1
      fi
      attempt=$((attempt + 1))
      echo "公開中に main が ${next_head} に進んだため作り直す (${attempt}/${max_create_retries}): ${tag}"
      retry_state=$(release_state)
      case ${retry_state} in
        published)
          if ! verify_published; then
            echo "::error::公開してある ${tag} の ${asset_name} が、公開してある ${sha_name} と合わない (Release が壊れているか、差し替えられている)"
            exit 1
          fi
          echo "作らない (同じ key の Release がすでに公開され、公開してある zip は .sha256 と合う)"
          break
          ;;
        draft)
          echo "draft を消して作り直す: ${tag}"
          gh release delete "${tag}" --yes </dev/null
          ;;
        none) ;;
      esac
      head_commit=${next_head}
    done
    ;;
esac

# 代入で受ける (落ちたら set -e で止まる。< <(…) で受けると、落ちても先へ進む)
stale_list=$(stale_tags)
if [[ -z ${stale_list} ]]; then
  echo "消す Release は無い (${max_age_days} 日より古く、新しい方から ${keep_newest} 本に入らないもの)"
  exit 0
fi
mapfile -t stale <<<"${stale_list}"
for t in "${stale[@]}"; do
  if [[ ${mode} == dry-run ]]; then
    echo "消す: ${t}"
  else
    gh release delete "${t}" --cleanup-tag --yes </dev/null
    echo "消した: ${t}"
  fi
done
