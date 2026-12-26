#!/usr/bin/env bash
# shellcheck shell=bash
#
# .github/scripts/release-notes.sh と .github/scripts/release-publish.sh の振る舞いを、
# 一時 git リポジトリと偽の gh で確かめる。
#
#   bash nix/tests/semver-release.test.sh [<repo root のパス>]
#
# ## 確かめること
#
#   - release-notes.sh:
#     - 本物のリポジトリに対して --check と v<VERSION> / v<VERSION>-rc.1 のノート抽出が成功する
#     - VERSION と nix/lib/version.nix が不一致なら exit 1
#     - CHANGELOG.md に Unreleased しかなく該当版の節が無いなら exit 1
#     - タグ名が VERSION と不一致 (例: v9.9.9) なら exit 1
#     - migrations/ に不正なファイルがあれば exit 1、前タグ以降に追加された migration が CHANGELOG.md 現行版から参照されていなければ exit 1
#   - release-publish.sh:
#     - --collect: 公開済みの key12 Pre-release はダウンロードして再利用 (need_build=false)、未公開は need_build=true。runner の key は
#       win/runner/release-key-paths.txt のパスの git の object から .github/scripts/tree-key.sh で作る
#     - --finalize --dry-run: 全アセット検証と release-manifest.json (+ .sha256) 生成を行い gh release create を呼ばない
#     - --finalize (v1.0.0-rc.1): --prerelease を付けて gh release create を呼ぶ
#     - --finalize (v1.0.0): --latest (非 prerelease) を付けて gh release create を呼ぶ
#     - --finalize (sha256 不一致): ::error:: で exit 1 になり gh release create を呼ばない

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
repo_root=${1:-$(cd -- "${here}/../.." &>/dev/null && pwd -P)}
work=$(mktemp -d "${TMPDIR:-/tmp}/semver-release-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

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

notes_script="${repo_root}/.github/scripts/release-notes.sh"
publish_script="${repo_root}/.github/scripts/release-publish.sh"

# ---------------------------------------------------------------------------
# 1. release-notes.sh の検証
# ---------------------------------------------------------------------------
echo "== release-notes.sh =="

ver=$(tr -d '\r\n' <"${repo_root}/VERSION")

if bash "${notes_script}" --check --repo "${repo_root}" >"${work}/check.out" 2>"${work}/check.err"; then
  ok "本物の repo で --check が成功"
else
  ng "本物の repo で --check が成功" "$(cat "${work}/check.err")"
fi

if bash "${notes_script}" --repo "${repo_root}" "v${ver}" >"${work}/notes.out" 2>"${work}/notes.err" \
  && grep -qF "## Changes" "${work}/notes.out" \
  && grep -qF "release-manifest.json" "${work}/notes.out" \
  && grep -qF "dotfiles-win.exe" "${work}/notes.out" \
  && grep -qF "agent-selector-windows-x86_64.zip" "${work}/notes.out" \
  && grep -qF "pjp-ghq-pull-windows-x86_64.zip" "${work}/notes.out"; then
  ok "v${ver} のノート抽出に Changes と Assets が含まれる"
else
  ng "v${ver} のノート抽出" "$(cat "${work}/notes.err")"
fi

if bash "${notes_script}" --check --repo "${repo_root}" "v${ver}-rc.1" 2>"${work}/rc.err"; then
  ok "pre-release タグ v${ver}-rc.1 を受理する"
else
  ng "pre-release タグ v${ver}-rc.1" "$(cat "${work}/rc.err")"
fi

if ! bash "${notes_script}" --check --repo "${repo_root}" "v9.9.9" 2>"${work}/badtag.err" \
  && grep -qF "一致しません" "${work}/badtag.err"; then
  ok "タグ不一致 (v9.9.9) で exit 1"
else
  ng "タグ不一致 (v9.9.9)" "$(cat "${work}/badtag.err")"
fi

# 仮リポジトリ生成ヘルパ
make_fixture_repo() {
  local dir=$1
  mkdir -p "${dir}/.github" "${dir}/nix/lib" "${dir}/win/runner" "${dir}/nix/pkgs/pjp-tools/crates/pjp-render" "${dir}/nix/pkgs/agent-selector" "${dir}/nix/pkgs/pjp-ghq-pull"
  printf '1.0.0\n' >"${dir}/VERSION"
  printf '"1.0.0"\n' >"${dir}/nix/lib/version.nix"
  cat >"${dir}/CHANGELOG.md" <<'EOF'
# Changelog

## Unreleased

## 1.0.0 — 2026-12-01

- **初回リリースです。**
EOF
  cp "${repo_root}/.github/release-artifacts.json" "${dir}/.github/release-artifacts.json"
  printf 'runner\n' >"${dir}/win/runner/Cargo.toml"
  cp "${repo_root}/win/runner/release-key-paths.txt" "${dir}/win/runner/release-key-paths.txt"
  printf 'render\n' >"${dir}/nix/pkgs/pjp-tools/crates/pjp-render/Cargo.toml"
  printf 'tools\n' >"${dir}/nix/pkgs/pjp-tools/Cargo.toml"
  printf 'selector\n' >"${dir}/nix/pkgs/agent-selector/Cargo.toml"
  printf 'ghq-pull\n' >"${dir}/nix/pkgs/pjp-ghq-pull/Cargo.toml"
}

fix_mismatch="${work}/fix-mismatch"
make_fixture_repo "${fix_mismatch}"
printf '"1.0.1"\n' >"${fix_mismatch}/nix/lib/version.nix"
if ! bash "${notes_script}" --check --repo "${fix_mismatch}" 2>"${work}/mismatch.err" \
  && grep -qF "nix/lib/version.nix" "${work}/mismatch.err"; then
  ok "VERSION と nix/lib/version.nix の不一致で exit 1"
else
  ng "VERSION と nix/lib/version.nix の不一致" "$(cat "${work}/mismatch.err")"
fi

fix_unreleased="${work}/fix-unreleased"
make_fixture_repo "${fix_unreleased}"
cat >"${fix_unreleased}/CHANGELOG.md" <<'EOF'
# Changelog

## Unreleased

- 作業中
EOF
if ! bash "${notes_script}" --check --repo "${fix_unreleased}" 2>"${work}/unrel.err" \
  && grep -qF "の節がありません" "${work}/unrel.err"; then
  ok "CHANGELOG.md に Unreleased のみで該当版の節が無いときは exit 1"
else
  ng "Unreleased のみ" "$(cat "${work}/unrel.err")"
fi

if command -v go &>/dev/null; then
  fix_bad_mig="${work}/fix-bad-mig"
  make_fixture_repo "${fix_bad_mig}"
  mkdir -p "${fix_bad_mig}/migrations"
  cat >"${fix_bad_mig}/migrations/20261226-bad.md" <<'EOF'
---
id: 20261226-wrong-id
title: 不正 ID
os: [linux]
phase: post-apply
mode: auto
---

本文。
EOF
  if ! bash "${notes_script}" --check --repo "${fix_bad_mig}" 2>"${work}/badmig.err" \
    && grep -qF "migrations/ の検証に失敗しました" "${work}/badmig.err"; then
    ok "migrations/ に不正なファイルがあるときは exit 1"
  else
    ng "migrations/ 不正" "$(cat "${work}/badmig.err")"
  fi

  fix_rel_mig="${work}/fix-rel-mig"
  make_fixture_repo "${fix_rel_mig}"
  git -C "${fix_rel_mig}" init --quiet --initial-branch=main
  git -C "${fix_rel_mig}" -c user.name=t -c user.email=t@example.invalid add --all
  git -C "${fix_rel_mig}" -c user.name=t -c user.email=t@example.invalid commit --quiet -m "v1.0.0"
  git -C "${fix_rel_mig}" tag v1.0.0
  printf '1.1.0\n' >"${fix_rel_mig}/VERSION"
  printf '"1.1.0"\n' >"${fix_rel_mig}/nix/lib/version.nix"
  mkdir -p "${fix_rel_mig}/migrations"
  cat >"${fix_rel_mig}/migrations/20261226-sample-mig.md" <<'EOF'
---
id: 20261226-sample-mig
title: サンプル移行
os: [linux]
phase: post-apply
mode: auto
introduced_in: 1.1.0
---

実行手順。
EOF
  cat >"${fix_rel_mig}/CHANGELOG.md" <<'EOF'
# Changelog

## Unreleased

## 1.1.0 — 2026-12-26

**反映のときにすること**

- 通常反映のみ

**変わったこと**

- 変更あり

## 1.0.0 — 2026-12-01

- **初回リリースです。**
EOF
  git -C "${fix_rel_mig}" -c user.name=t -c user.email=t@example.invalid add --all
  git -C "${fix_rel_mig}" -c user.name=t -c user.email=t@example.invalid commit --quiet -m "v1.1.0"
  if ! bash "${notes_script}" --check --repo "${fix_rel_mig}" "v1.1.0" 2>"${work}/relmig-ng.err" \
    && grep -qF "20261226-sample-mig" "${work}/relmig-ng.err"; then
    ok "前タグ以降に追加された migration が CHANGELOG.md 現行版に無ければ exit 1"
  else
    ng "migration CHANGELOG 漏れ検知" "$(cat "${work}/relmig-ng.err")"
  fi

  cat >"${fix_rel_mig}/CHANGELOG.md" <<'EOF'
# Changelog

## Unreleased

## 1.1.0 — 2026-12-26

**反映のときにすること**

- 移行手順 `20261226-sample-mig` を実施

**変わったこと**

- 変更あり

## 1.0.0 — 2026-12-01

- **初回リリースです。**
EOF
  if bash "${notes_script}" --check --repo "${fix_rel_mig}" "v1.1.0" 2>"${work}/relmig-ok.err"; then
    ok "CHANGELOG.md 現行版に migration ID が記載されていれば成功"
  else
    ng "migration CHANGELOG 参照あり" "$(cat "${work}/relmig-ok.err")"
  fi
fi

# ---------------------------------------------------------------------------
# 2. release-publish.sh の検証 (偽 gh + 一時 git repo)
# ---------------------------------------------------------------------------
echo "== release-publish.sh =="

pub_repo="${work}/pub-repo"
make_fixture_repo "${pub_repo}"
git -C "${pub_repo}" init --quiet --initial-branch=main
git -C "${pub_repo}" -c user.name=t -c user.email=t@example.invalid add --all
git -C "${pub_repo}" -c user.name=t -c user.email=t@example.invalid commit --quiet -m init
head_sha=$(git -C "${pub_repo}" rev-parse HEAD)
# runner の key は win/runner/release-key-paths.txt のパスの git の object から作る (win/runner の tree の hash そのものではない)
win_key=$(bash "${repo_root}/.github/scripts/tree-key.sh" --repo "${pub_repo}" --paths-file win/runner/release-key-paths.txt)
if [[ ${win_key} =~ ^[0-9a-f]{40}$ && ${win_key} != "$(git -C "${pub_repo}" rev-parse HEAD:win/runner)" ]]; then
  ok "runner の key は win/runner と pjp-render の tree から作る 40 字"
else
  ng "runner の key" "${win_key}"
fi
pjp_key=$(git -C "${pub_repo}" rev-parse HEAD:nix/pkgs/pjp-tools)
sel_key=$(git -C "${pub_repo}" rev-parse HEAD:nix/pkgs/agent-selector)
ghq_key=$(git -C "${pub_repo}" rev-parse HEAD:nix/pkgs/pjp-ghq-pull)
win_tag="win-runner-${win_key:0:12}"
pjp_tag="pjp-tools-${pjp_key:0:12}"
sel_tag="agent-selector-${sel_key:0:12}"
ghq_tag="pjp-ghq-pull-${ghq_key:0:12}"

sys_bin="${work}/sys-bin"
mkdir -p "${sys_bin}"
for cmd in bash env git jq awk grep sed tr cat cp cut mkdir mktemp rm dirname basename sha256sum; do
  cmd_path=$(command -v "${cmd}")
  ln -s "${cmd_path}" "${sys_bin}/${cmd}"
done

fake_bin="${work}/fake-bin"
mkdir -p "${fake_bin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
set -eu -o pipefail
printf '%s\n' "$*" >>"${FAKE_GH_LOG}"
sub=${1:-}
shift || true
case ${sub} in
  release)
    act=${1:-}
    shift || true
    case ${act} in
      view)
        rel_tag=$1
        shift
        jq_expr=""
        while (($# > 0)); do
          case $1 in
            --jq) jq_expr=$2; shift 2 ;;
            --json) shift 2 ;;
            *) shift ;;
          esac
        done
        st_file="${FAKE_GH_STATE}/state_${rel_tag}"
        if [[ ! -f ${st_file} ]]; then
          echo "release not found" >&2
          exit 1
        fi
        st=$(<"${st_file}")
        if [[ ${st} == published ]]; then
          json='{"isDraft":false}'
        else
          json='{"isDraft":true}'
        fi
        if [[ -n ${jq_expr} ]]; then
          jq -r "${jq_expr}" <<<"${json}"
        else
          printf '%s\n' "${json}"
        fi
        ;;
      download)
        rel_tag=$1
        shift
        dl_dir=""
        while (($# > 0)); do
          case $1 in
            --dir) dl_dir=$2; shift 2 ;;
            --pattern) shift 2 ;;
            *) shift ;;
          esac
        done
        cp "${FAKE_GH_STATE}/assets_${rel_tag}/"* "${dl_dir}/"
        ;;
      create)
        echo "https://github.com/${GH_REPO}/releases/tag/${1}"
        ;;
      delete)
        ;;
      *)
        echo "unknown release act: ${act}" >&2
        exit 99
        ;;
    esac
    ;;
  *)
    echo "unknown sub: ${sub}" >&2
    exit 99
    ;;
esac
EOF
} >"${fake_bin}/gh"
chmod +x "${fake_bin}/gh"

state_dir="${work}/gh-state"
mkdir -p "${state_dir}/assets_${win_tag}"
printf 'published' >"${state_dir}/state_${win_tag}"
printf 'fake-win-runner-exe\n' >"${state_dir}/assets_${win_tag}/dotfiles-win.exe"
(cd "${state_dir}/assets_${win_tag}" && sha256sum dotfiles-win.exe >dotfiles-win.exe.sha256)
# pjp-tools は未公開 (state ファイルを作らない)

# 2-1. --collect
collect_out="${work}/collected"
plan_json="${work}/plan.json"
: >"${work}/gh.log"
rc=0
PATH="${fake_bin}:${sys_bin}" \
  GH_REPO="example-org/dotfiles" \
  FAKE_GH_LOG="${work}/gh.log" \
  FAKE_GH_STATE="${state_dir}" \
  bash "${publish_script}" --collect \
  --manifest "${pub_repo}/.github/release-artifacts.json" \
  --repo "${pub_repo}" \
  --out "${collect_out}" \
  --plan "${plan_json}" >"${work}/collect.out" 2>"${work}/collect.err" || rc=$?

win_need=$(jq -r '.artifacts[] | select(.id == "win-runner") | .need_build' "${plan_json}" 2>/dev/null || echo "?")
pjp_need=$(jq -r '.artifacts[] | select(.id == "pjp-tools") | .need_build' "${plan_json}" 2>/dev/null || echo "?")
sel_need=$(jq -r '.artifacts[] | select(.id == "agent-selector") | .need_build' "${plan_json}" 2>/dev/null || echo "?")
ghq_need=$(jq -r '.artifacts[] | select(.id == "pjp-ghq-pull") | .need_build' "${plan_json}" 2>/dev/null || echo "?")
if ((rc == 0)) && [[ ${win_need} == false && ${pjp_need} == true && ${sel_need} == true && ${ghq_need} == true ]] \
  && [[ -f "${collect_out}/dotfiles-win.exe" && ! -f "${collect_out}/pjp-tools-windows-x86_64.zip" && ! -f "${collect_out}/agent-selector-windows-x86_64.zip" && ! -f "${collect_out}/pjp-ghq-pull-windows-x86_64.zip" ]]; then
  ok "--collect: 公開済み win-runner (${win_tag}) を再利用し、未公開 pjp-tools (${pjp_tag})・agent-selector (${sel_tag})・pjp-ghq-pull (${ghq_tag}) を build 対象にする"
else
  ng "--collect" "rc=${rc} win_need=${win_need} pjp_need=${pjp_need} sel_need=${sel_need} ghq_need=${ghq_need} err=$(cat "${work}/collect.err")"
fi

# 未公開の pjp-tools・agent-selector・pjp-ghq-pull をビルド済みとして dist に追加
printf 'fake-pjp-tools-zip\n' >"${collect_out}/pjp-tools-windows-x86_64.zip"
(cd "${collect_out}" && sha256sum pjp-tools-windows-x86_64.zip >pjp-tools-windows-x86_64.zip.sha256)
printf 'fake-agent-selector-zip\n' >"${collect_out}/agent-selector-windows-x86_64.zip"
(cd "${collect_out}" && sha256sum agent-selector-windows-x86_64.zip >agent-selector-windows-x86_64.zip.sha256)
printf 'fake-pjp-ghq-pull-zip\n' >"${collect_out}/pjp-ghq-pull-windows-x86_64.zip"
(cd "${collect_out}" && sha256sum pjp-ghq-pull-windows-x86_64.zip >pjp-ghq-pull-windows-x86_64.zip.sha256)
printf 'notes\n' >"${work}/notes.md"

# 2-2. --finalize --dry-run
: >"${work}/gh.log"
rc=0
PATH="${fake_bin}:${sys_bin}" \
  GH_REPO="example-org/dotfiles" \
  FAKE_GH_LOG="${work}/gh.log" \
  FAKE_GH_STATE="${state_dir}" \
  bash "${publish_script}" --finalize --dry-run \
  --manifest "${pub_repo}/.github/release-artifacts.json" \
  --repo "${pub_repo}" \
  --dist "${collect_out}" \
  --tag "v1.0.0" \
  --commit "${head_sha}" \
  --notes-file "${work}/notes.md" >"${work}/dry.out" 2>"${work}/dry.err" || rc=$?

if ((rc == 0)) && [[ ! -s ${work}/gh.log ]] \
  && [[ -f "${collect_out}/release-manifest.json" && -f "${collect_out}/release-manifest.json.sha256" ]] \
  && jq -e --arg wk "${win_key}" --arg pk "${pjp_key}" --arg ak "${sel_key}" --arg gk "${ghq_key}" \
    '.tag == "v1.0.0" and .version == "1.0.0" and (.artifacts | length == 4) and (.artifacts[0].key == $wk) and (.artifacts[1].key == $pk) and (.artifacts[2].key == $ak) and (.artifacts[3].key == $gk)' \
    "${collect_out}/release-manifest.json" >/dev/null; then
  ok "--finalize --dry-run: release-manifest.json を生成し gh を呼ばない"
else
  ng "--finalize --dry-run" "rc=${rc} log=$(cat "${work}/gh.log") err=$(cat "${work}/dry.err")"
fi

# 2-3. --finalize (v1.0.0-rc.1 → --prerelease)
: >"${work}/gh.log"
rc=0
PATH="${fake_bin}:${sys_bin}" \
  GH_REPO="example-org/dotfiles" \
  FAKE_GH_LOG="${work}/gh.log" \
  FAKE_GH_STATE="${state_dir}" \
  bash "${publish_script}" --finalize \
  --manifest "${pub_repo}/.github/release-artifacts.json" \
  --repo "${pub_repo}" \
  --dist "${collect_out}" \
  --tag "v1.0.0-rc.1" \
  --commit "${head_sha}" \
  --notes-file "${work}/notes.md" >"${work}/rcpub.out" 2>"${work}/rcpub.err" || rc=$?

if ((rc == 0)) \
  && grep -qF "release create v1.0.0-rc.1 " "${work}/gh.log" \
  && grep -qF -- "--prerelease" "${work}/gh.log" \
  && ! grep -qF -- "--latest" "${work}/gh.log"; then
  ok "--finalize (v1.0.0-rc.1): --prerelease 付きで公式 Release を作成"
else
  ng "--finalize (v1.0.0-rc.1)" "rc=${rc} log=$(cat "${work}/gh.log") err=$(cat "${work}/rcpub.err")"
fi

# 2-4. --finalize (v1.0.0 → --latest 非 prerelease)
: >"${work}/gh.log"
rc=0
PATH="${fake_bin}:${sys_bin}" \
  GH_REPO="example-org/dotfiles" \
  FAKE_GH_LOG="${work}/gh.log" \
  FAKE_GH_STATE="${state_dir}" \
  bash "${publish_script}" --finalize \
  --manifest "${pub_repo}/.github/release-artifacts.json" \
  --repo "${pub_repo}" \
  --dist "${collect_out}" \
  --tag "v1.0.0" \
  --commit "${head_sha}" \
  --notes-file "${work}/notes.md" >"${work}/relpub.out" 2>"${work}/relpub.err" || rc=$?

if ((rc == 0)) \
  && grep -qF "release create v1.0.0 " "${work}/gh.log" \
  && grep -qF -- "--latest" "${work}/gh.log" \
  && ! grep -qF -- "--prerelease" "${work}/gh.log"; then
  ok "--finalize (v1.0.0): 非 Pre-release の公式 Latest Release (--latest) として作成"
else
  ng "--finalize (v1.0.0)" "rc=${rc} log=$(cat "${work}/gh.log") err=$(cat "${work}/relpub.err")"
fi

# 2-5. --finalize (sha256 不一致は拒否)
bad_dist="${work}/bad-dist"
cp -r "${collect_out}" "${bad_dist}"
printf 'tampered\n' >"${bad_dist}/dotfiles-win.exe"
: >"${work}/gh.log"
rc=0
PATH="${fake_bin}:${sys_bin}" \
  GH_REPO="example-org/dotfiles" \
  FAKE_GH_LOG="${work}/gh.log" \
  FAKE_GH_STATE="${state_dir}" \
  bash "${publish_script}" --finalize \
  --manifest "${pub_repo}/.github/release-artifacts.json" \
  --repo "${pub_repo}" \
  --dist "${bad_dist}" \
  --tag "v1.0.0" \
  --commit "${head_sha}" \
  --notes-file "${work}/notes.md" >"${work}/bad.out" 2>"${work}/bad.err" || rc=$?

if ((rc == 1)) && [[ ! -s ${work}/gh.log ]] && grep -qF "::error::" "${work}/bad.out"; then
  ok "--finalize: sha256 不一致なら gh を呼ばずに exit 1"
else
  ng "--finalize (sha256 不一致)" "rc=${rc} log=$(cat "${work}/gh.log") out=$(cat "${work}/bad.out")"
fi

echo ""
echo "結果: pass=${pass}, fail=${fail}"
((fail == 0))
