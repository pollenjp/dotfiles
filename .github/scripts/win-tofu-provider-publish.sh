#!/usr/bin/env bash
# shellcheck shell=bash
#
# Windows の自前 Go Provider (win/tofu/provider の terraform-provider-windotfiles.exe) を、
# key (win/tofu/provider/release-key-paths.txt のパスの git の object から作る値) ごとの GitHub の Release (Pre-release) に置く。
# .github/workflows/win-tofu-provider-release.yml の公開の job (--publish) と、PR の dry-run (--dry-run) が流す
# (win/README.md の「OpenTofu」。決まりは .github/scripts/win-runner-publish.sh と同じ)。
#
#   win-tofu-provider-publish.sh --dry-run|--publish --key <40 字> --commit <40 字> --dist <dir>
#   win-tofu-provider-publish.sh --state --key <40 字>
#
# 環境変数: GH_TOKEN (--publish は contents: write。--dry-run は読むだけでよい)・GH_REPO (owner/repo)
#
# --publish:
#   1. tag win-tofu-provider-<key の頭 12 字> の Release があり draft でなければ、作らない。公開してある exe が公開してある .sha256 と合うかだけを見る
#      (合わなければ 1)。今回の build とはバイトで比べない (Go の版やランナー環境が変わると同じ key でもバイト列が変わりうるため)。
#      draft のまま残ったもの (前の job が途中で止まった) は消して作り直す
#   2. 無ければ、公開時点の既定ブランチ main の HEAD を親にして tree を同じにした Release 用の commit を git の API で作り、その commit に tag を
#      付けて Release を作る (prerelease。asset は <dist> の terraform-provider-windotfiles.exe と terraform-provider-windotfiles.exe.sha256)。
#      tag を main の外の commit に付けるのは、clone の git fetch に tag を拾わせないため。親に <commit> でなく公開時点の main の HEAD を使うのは、
#      build 中に後続 merge で .github/workflows/ が進んだとき、workflows 権限を持たない GITHUB_TOKEN が HTTP 403 で弾かれるのを防ぐため
#      (公開中にさらに main が進んで 403 になったときは、新しい main の HEAD で最大 3 回まで作り直す)
#   3. win-tofu-provider- の Release のうち、30 日より古いものを、新しい方から 20 本を残して消す (tag も)。今の key の Release は消さない
#      (30 日より前の中身に戻した push でも、main の HEAD に合う exe を残す)。公式 SemVer Release (v*) や別 prefix は対象外
# --dry-run: 何も書かず、すること (作る・作らない・消す) を出す
# --state: Release の様子 (none・draft・published) だけを 1 行で出す (公開の job が attestation を作るかを決める)
#
# 終了コード: 0 = 済んだ・1 = 公開してある exe が .sha256 と合わない・gh が落ちた・2 = 引数の誤り
set -eu -o pipefail

keep_newest=20
max_age_days=30
max_create_retries=3
# dotfiles-ref.LINT.IfChange(win-tofu-provider-release-asset)
tag_prefix=win-tofu-provider-
exe_name=terraform-provider-windotfiles.exe
sha_name=${exe_name}.sha256
# dotfiles-ref.LINT.ThenChange(.github/workflows/win-tofu-provider-release.yml:win-tofu-provider-release-asset, win/runner/src/steps/tofu_provider.rs:win-tofu-provider-release-asset, .github/scripts/dist-ready.sh:win-tofu-provider-release-asset)

usage() {
  echo "使い方: $0 --dry-run|--publish --key <40 字> --commit <40 字> --dist <dir> / $0 --state --key <40 字>" >&2
  exit 2
}

mode=
key=
commit=
dist=
while (($# > 0)); do
  case $1 in
    --dry-run | --publish | --state) mode=${1#--} ;;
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
    *) usage ;;
  esac
  shift
done
[[ -n ${mode} && ${key} =~ ^[0-9a-f]{40}$ ]] || usage
[[ ${mode} == state || (${commit} =~ ^[0-9a-f]{40}$ && -n ${dist}) ]] || usage
[[ -n ${GH_REPO:-} ]] || {
  echo "環境変数 GH_REPO (owner/repo) がありません" >&2
  exit 2
}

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

# 公開してある exe が、公開してある .sha256 と合うか (合わなければ 1)
verify_published() {
  local dir=${work}/published
  mkdir -p "${dir}"
  gh release download "${tag}" --pattern "${exe_name}" --pattern "${sha_name}" --dir "${dir}" </dev/null || return 1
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
Windows の自前 Go Provider (win/tofu/provider の ${exe_name})。key (win/tofu/provider/release-key-paths.txt のパスの git の object から作る値) は ${key}、この key を初めて作った commit は ${commit}。

dotfiles の Windows の runner の手順 tofu-provider (win/runner/src/steps/tofu_provider.rs) が、clone の HEAD に合う key の exe を落とし、${sha_name} で SHA-256 を確かめてからローカル filesystem mirror (%LOCALAPPDATA%\\dotfiles\\tofu\\mirror\\) に置く (win/README.md の「OpenTofu」)。

来歴 (どの workflow がどの commit から作ったか) の確かめ方: gh attestation verify ${exe_name} -R ${GH_REPO}
EOF
}

state=$(release_state)
if [[ ${mode} == state ]]; then
  echo "${state}"
  exit 0
fi
echo "Release ${tag}: ${state}"

case ${mode}:${state} in
  dry-run:published) echo "作らない (同じ key の Release がある。公開してある exe と .sha256 が合うかだけを見る)" ;;
  dry-run:draft) echo "draft を消して作り直す: ${tag}" ;;
  dry-run:none) echo "作る: ${tag} (公開時点の main の HEAD を親にした Release 用の commit に tag を付ける。ビルド元は ${commit}、asset は ${dist} の ${exe_name} と ${sha_name})" ;;
  publish:published)
    if ! verify_published; then
      echo "::error::公開してある ${tag} の ${exe_name} が、公開してある ${sha_name} と合わない (Release が壊れているか、差し替えられている)"
      exit 1
    fi
    echo "作らない (同じ key の Release があり、公開してある exe は .sha256 と合う)"
    ;;
  publish:draft | publish:none)
    if [[ ${state} == draft ]]; then
      echo "draft を消して作り直す: ${tag}"
      gh release delete "${tag}" --yes </dev/null
    fi
    for f in "${exe_name}" "${sha_name}"; do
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
        -f message="win-tofu-provider ${short} (${commit:0:12} から作った Go Provider の exe の Release の印)" \
        -f tree="${tree}" -f "parents[]=${head_commit}" --jq '.sha' </dev/null)
      if gh release create "${tag}" "${dist}/${exe_name}" "${dist}/${sha_name}" \
        --target "${release_commit}" --prerelease --title "win-tofu-provider ${short}" --notes-file "${work}/notes.md" \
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
            echo "::error::公開してある ${tag} の ${exe_name} が、公開してある ${sha_name} と合わない (Release が壊れているか、差し替えられている)"
            exit 1
          fi
          echo "作らない (同じ key の Release がすでに公開され、公開してある exe は .sha256 と合う)"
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
