#!/usr/bin/env bash
# shellcheck shell=bash
#
# .github/scripts/dist-ready.sh と .github/scripts/tree-key.sh (--rev) の振る舞いを、
# 一時 git リポジトリ (bare remote あり) と偽の gh で確かめる。
#
#   bash nix/tests/dist-ready.test.sh [<repo root のパス>]
#
# ## 確かめること
#
#   - tree-key.sh --rev: HEAD 以外の過去 commit の key と key_paths_file を正しく算出できる
#   - 初回作成: remote に dist/ready が無い状態で全バイナリが published (非 draft) かつ asset + sha256 完備なら dist/ready を新規作成する
#   - 全揃い前進: バイナリを変えない commit や新バイナリの Release が全て揃った commit へ fast-forward で前進する
#   - 一部未公開・draft・アセット欠損: 最新 commit のバイナリが未公開 / draft / sha256 欠損のときは、その手前の全揃い commit で止まる
#   - 公式タグ v<VERSION> 代替: Pre-release が無くても該当 commit が公式タグ v<VERSION> と一致し、v<VERSION> Release に期待アセットがあれば準備完了と判定する
#   - .github/release-artifacts.json の動的読込: 5 つ目のバイナリ (key_paths_file あり/なし両方) を増やしてもハードコードなしで判定できる
#   - win-tofu-provider (1 層 Pre-release): win/tofu/provider/release-key-paths.txt がある commit では win-tofu-provider-<key12> の公開も要求する
#   - 巻き戻し拒否: remote の dist/ready が main の祖先でない (分岐している) ときは force push せず exit 1 で停止する
#   - --dry-run: 判定のみ行い remote の dist/ready を更新しない

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
repo_root=${1:-$(cd -- "${here}/../.." &>/dev/null && pwd -P)}
work=$(mktemp -d "${TMPDIR:-/tmp}/dist-ready-test.XXXXXX")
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

dist_ready_script="${repo_root}/.github/scripts/dist-ready.sh"
tree_key_script="${repo_root}/.github/scripts/tree-key.sh"

# テスト用 PATH (偽 gh + 必須コマンド)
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
        meta_file="${FAKE_GH_STATE}/meta_${rel_tag}.json"
        if [[ ! -f ${meta_file} ]]; then
          echo "release not found" >&2
          exit 1
        fi
        cat "${meta_file}"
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

tgit() {
  HOME="${work}/githome" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null \
    git -c user.name=tester -c user.email=tester@example.invalid -c init.defaultBranch=main -c commit.gpgsign=false "$@"
}
mkdir -p "${work}/githome"

# Release メタ JSON を偽 gh 状態ディレクトリに書き出す
set_release() {
  local state_dir=$1 tag=$2 is_draft=$3
  shift 3
  local assets_json='[]' a
  for a in "$@"; do
    assets_json=$(jq --arg n "${a}" '. + [{name: $n}]' <<<"${assets_json}")
  done
  jq -n --argjson draft "${is_draft}" --argjson assets "${assets_json}" \
    '{isDraft: $draft, assets: $assets}' >"${state_dir}/meta_${tag}.json"
}

run_dist_ready() {
  local repo=$1 state_dir=$2 log_file=$3 out_file=$4 err_file=$5
  shift 5
  PATH="${fake_bin}:${sys_bin}" \
    GH_REPO="example-org/dotfiles" \
    FAKE_GH_LOG="${log_file}" \
    FAKE_GH_STATE="${state_dir}" \
    bash "${dist_ready_script}" --repo "${repo}" "$@" >"${out_file}" 2>"${err_file}"
}

# フィクスチャ作成: bare remote + clone + 初期 commit C1 (4 バイナリ)
bare="${work}/origin.git"
repo="${work}/repo"
state="${work}/gh-state"
mkdir -p "${state}"
tgit init --quiet --bare "${bare}"
tgit init --quiet "${repo}"
mkdir -p "${repo}/.github" "${repo}/win/runner" "${repo}/nix/pkgs/pjp-tools/crates/pjp-render" \
  "${repo}/nix/pkgs/agent-selector" "${repo}/nix/pkgs/pjp-ghq-pull"
printf '1.0.0\n' >"${repo}/VERSION"
cp "${repo_root}/.github/release-artifacts.json" "${repo}/.github/release-artifacts.json"
cp "${repo_root}/win/runner/release-key-paths.txt" "${repo}/win/runner/release-key-paths.txt"
printf 'runner-v1\n' >"${repo}/win/runner/Cargo.toml"
printf 'render-v1\n' >"${repo}/nix/pkgs/pjp-tools/crates/pjp-render/Cargo.toml"
printf 'tools-v1\n' >"${repo}/nix/pkgs/pjp-tools/Cargo.toml"
printf 'selector-v1\n' >"${repo}/nix/pkgs/agent-selector/Cargo.toml"
printf 'ghq-v1\n' >"${repo}/nix/pkgs/pjp-ghq-pull/Cargo.toml"
tgit -C "${repo}" add --all
tgit -C "${repo}" commit --quiet -m "c1: initial"
tgit -C "${repo}" remote add origin "${bare}"
tgit -C "${repo}" push --quiet -u origin main
c1=$(tgit -C "${repo}" rev-parse HEAD)

win_k1=$(bash "${tree_key_script}" --repo "${repo}" --rev "${c1}" --paths-file win/runner/release-key-paths.txt)
pjp_k1=$(tgit -C "${repo}" rev-parse "${c1}:nix/pkgs/pjp-tools")
sel_k1=$(tgit -C "${repo}" rev-parse "${c1}:nix/pkgs/agent-selector")
ghq_k1=$(tgit -C "${repo}" rev-parse "${c1}:nix/pkgs/pjp-ghq-pull")

echo "== dist-ready.sh =="

# 1. --dry-run: 全揃いのとき判定するが push しない
set_release "${state}" "win-runner-${win_k1:0:12}" false "dotfiles-win.exe" "dotfiles-win.exe.sha256"
set_release "${state}" "pjp-tools-${pjp_k1:0:12}" false "pjp-tools-windows-x86_64.zip" "pjp-tools-windows-x86_64.zip.sha256"
set_release "${state}" "agent-selector-${sel_k1:0:12}" false "agent-selector-windows-x86_64.zip" "agent-selector-windows-x86_64.zip.sha256"
set_release "${state}" "pjp-ghq-pull-${ghq_k1:0:12}" false "pjp-ghq-pull-windows-x86_64.zip" "pjp-ghq-pull-windows-x86_64.zip.sha256"

: >"${work}/gh.log"
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t1.out" "${work}/t1.err" --dry-run || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ -z ${remote_ready} ]] && grep -qF "[dry-run] dist/ready を更新予定: <新規> -> ${c1}" "${work}/t1.out"; then
  ok "--dry-run: 更新候補を特定するが remote へ push しない"
else
  ng "--dry-run" "rc=${rc} ready=${remote_ready} out=$(cat "${work}/t1.out") err=$(cat "${work}/t1.err")"
fi

# 2. 初回作成: dist/ready を新規作成する
: >"${work}/gh.log"
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t2.out" "${work}/t2.err" --output-file "${work}/t2.ghout" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ ${remote_ready} == "${c1}" ]] && grep -qF "updated=true" "${work}/t2.ghout"; then
  ok "初回作成: 全バイナリ公開済みの C1 で dist/ready を新規作成する"
else
  ng "初回作成" "rc=${rc} ready=${remote_ready} c1=${c1} out=$(cat "${work}/t2.out") err=$(cat "${work}/t2.err")"
fi

# 3. 既に最新 (dist/ready == main) なら gh を呼ばずに up-to-date
: >"${work}/gh.log"
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t3.out" "${work}/t3.err" --output-file "${work}/t3.ghout" || rc=$?
if ((rc == 0)) && [[ ! -s ${work}/gh.log ]] && grep -qF "status=up-to-date" "${work}/t3.ghout"; then
  ok "既に最新: dist/ready == main なら gh を呼ばずに終了する"
else
  ng "既に最新" "rc=${rc} log=$(cat "${work}/gh.log") out=$(cat "${work}/t3.out")"
fi

# 4. C2 (バイナリ無変更) と C3 (win-runner 変更だが未公開) を積む → C2 で止まる
printf 'doc-only\n' >"${repo}/README.md"
tgit -C "${repo}" add README.md
tgit -C "${repo}" commit --quiet -m "c2: docs only"
c2=$(tgit -C "${repo}" rev-parse HEAD)

printf 'runner-v2\n' >"${repo}/win/runner/Cargo.toml"
tgit -C "${repo}" add win/runner/Cargo.toml
tgit -C "${repo}" commit --quiet -m "c3: runner v2"
c3=$(tgit -C "${repo}" rev-parse HEAD)
tgit -C "${repo}" push --quiet origin main

# tree-key.sh --rev で過去の C1 と最新の C3 の key が異なることを検証
win_k1_again=$(bash "${tree_key_script}" --repo "${repo}" --rev "${c1}" --paths-file win/runner/release-key-paths.txt)
win_k3=$(bash "${tree_key_script}" --repo "${repo}" --rev "${c3}" --paths-file win/runner/release-key-paths.txt)
if [[ ${win_k1_again} == "${win_k1}" && ${win_k3} != "${win_k1}" ]]; then
  ok "tree-key.sh --rev: 過去 commit (C1) と新 commit (C3) の key を正しく区別できる"
else
  ng "tree-key.sh --rev" "k1=${win_k1} k1_again=${win_k1_again} k3=${win_k3}"
fi

# C3 の win-runner は draft のみ → C3 はスキップし C2 へ前進する
set_release "${state}" "win-runner-${win_k3:0:12}" true "dotfiles-win.exe" "dotfiles-win.exe.sha256"
: >"${work}/gh.log"
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t4.out" "${work}/t4.err" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ ${remote_ready} == "${c2}" ]]; then
  ok "一部未公開 (draft): C3 をスキップし、全揃いの手前 commit (C2) まで前進する"
else
  ng "一部未公開 (draft)" "rc=${rc} ready=${remote_ready} c2=${c2} out=$(cat "${work}/t4.out") err=$(cat "${work}/t4.err")"
fi

# 5. C3 の win-runner が published だが .sha256 欠損 → まだ C2 のまま待機
set_release "${state}" "win-runner-${win_k3:0:12}" false "dotfiles-win.exe"
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t5.out" "${work}/t5.err" --output-file "${work}/t5.ghout" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ ${remote_ready} == "${c2}" ]] && grep -qF "status=waiting" "${work}/t5.ghout"; then
  ok "アセット欠損: .sha256 が欠けている C3 へは前進せず待機する"
else
  ng "アセット欠損" "rc=${rc} ready=${remote_ready} out=$(cat "${work}/t5.out")"
fi

# 6. C3 の win-runner に .sha256 が揃う → C3 へ前進する
set_release "${state}" "win-runner-${win_k3:0:12}" false "dotfiles-win.exe" "dotfiles-win.exe.sha256"
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t6.out" "${work}/t6.err" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ ${remote_ready} == "${c3}" ]]; then
  ok "全揃い前進: C3 のアセットが揃うと dist/ready が C3 へ前進する"
else
  ng "全揃い前進" "rc=${rc} ready=${remote_ready} c3=${c3} out=$(cat "${work}/t6.out")"
fi

# 7. 5 つ目のバイナリ (動的読込) + 公式タグ v1.1.0 での代替充足を検証
mkdir -p "${repo}/win/custom-tool"
printf 'custom-v1\n' >"${repo}/win/custom-tool/main.go"
printf '1.1.0\n' >"${repo}/VERSION"
jq '.artifacts += [{
  id: "custom-tool",
  tree_path: "win/custom-tool",
  tag_prefix: "custom-tool-",
  asset: "custom-tool.zip",
  sha256: "custom-tool.zip.sha256"
}]' "${repo}/.github/release-artifacts.json" >"${work}/artifacts5.json"
cp "${work}/artifacts5.json" "${repo}/.github/release-artifacts.json"
tgit -C "${repo}" add --all
tgit -C "${repo}" commit --quiet -m "c4: add 5th artifact and v1.1.0"
c4=$(tgit -C "${repo}" rev-parse HEAD)
tgit -C "${repo}" tag "v1.1.0" "${c4}"
tgit -C "${repo}" push --quiet origin main
tgit -C "${repo}" push --quiet origin "v1.1.0"

# 5 つ目の Pre-release は無いが、公式タグ v1.1.0 が無ければまだ前進しない
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t7a.out" "${work}/t7a.err" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ ${remote_ready} == "${c3}" ]]; then
  ok "動的読込: 5 つ目のバイナリが未公開の間は C4 へ前進しない"
else
  ng "動的読込 (未公開)" "rc=${rc} ready=${remote_ready} out=$(cat "${work}/t7a.out")"
fi

# 公式タグ v1.1.0 Release に 5 つ目のバイナリが published → C4 へ前進する
set_release "${state}" "v1.1.0" false "custom-tool.zip" "custom-tool.zip.sha256"
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t7b.out" "${work}/t7b.err" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ ${remote_ready} == "${c4}" ]]; then
  ok "公式タグ v<VERSION> 代替: C4 が v1.1.0 タグと一致し v1.1.0 Release が揃っていれば前進する"
else
  ng "公式タグ v<VERSION> 代替" "rc=${rc} ready=${remote_ready} c4=${c4} out=$(cat "${work}/t7b.out")"
fi

# 7c. win/tofu/provider/release-key-paths.txt を持つ commit (release-artifacts.json 未登録の 1 層 Pre-release)
# (C4 の custom-tool も Pre-release 公開済みの状態にして win-tofu-provider 単体の挙動を検証する)
custom_k4=$(tgit -C "${repo}" rev-parse "${c4}:win/custom-tool")
set_release "${state}" "custom-tool-${custom_k4:0:12}" false "custom-tool.zip" "custom-tool.zip.sha256"
mkdir -p "${repo}/win/tofu/provider"
printf 'win/tofu/provider\n' >"${repo}/win/tofu/provider/release-key-paths.txt"
printf 'package main\n' >"${repo}/win/tofu/provider/main.go"
tgit -C "${repo}" add win/tofu/provider
tgit -C "${repo}" commit --quiet -m "c5: add win-tofu-provider"
c5=$(tgit -C "${repo}" rev-parse HEAD)
tgit -C "${repo}" push --quiet origin main
tofu_k5=$(bash "${tree_key_script}" --repo "${repo}" --rev "${c5}" --paths-file win/tofu/provider/release-key-paths.txt)

# win-tofu-provider-<key12> が未公開の間は C4 のまま待機
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t7c.out" "${work}/t7c.err" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ ${remote_ready} == "${c4}" ]] && grep -qF "未公開 (win-tofu-provider: win-tofu-provider-${tofu_k5:0:12})" "${work}/t7c.out"; then
  ok "win-tofu-provider 未公開: release-key-paths.txt がある C5 は win-tofu-provider-<key12> 公開まで待機する"
else
  ng "win-tofu-provider 未公開" "rc=${rc} ready=${remote_ready} c4=${c4} out=$(cat "${work}/t7c.out") err=$(cat "${work}/t7c.err")"
fi

# win-tofu-provider-<key12> が published + 両アセット完備 → C5 へ前進する
set_release "${state}" "win-tofu-provider-${tofu_k5:0:12}" false "terraform-provider-windotfiles.exe" "terraform-provider-windotfiles.exe.sha256"
rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t7d.out" "${work}/t7d.err" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 0)) && [[ ${remote_ready} == "${c5}" ]]; then
  ok "win-tofu-provider 公開済み: win-tofu-provider-<key12> が揃うと C5 へ前進する"
else
  ng "win-tofu-provider 公開済み" "rc=${rc} ready=${remote_ready} c5=${c5} out=$(cat "${work}/t7d.out") err=$(cat "${work}/t7d.err")"
fi

# 8. 巻き戻し拒否: remote の dist/ready が main から分岐している場合は force push せず exit 1
div="${work}/div"
tgit clone --quiet "${bare}" "${div}"
tgit -C "${div}" checkout --quiet -b dist/ready "${c2}"
printf 'diverged\n' >"${div}/DIVERGED.txt"
tgit -C "${div}" add DIVERGED.txt
tgit -C "${div}" commit --quiet -m "diverged ready"
tgit -C "${div}" push --quiet --force origin dist/ready
div_sha=$(tgit -C "${div}" rev-parse HEAD)

rc=0
run_dist_ready "${repo}" "${state}" "${work}/gh.log" "${work}/t8.out" "${work}/t8.err" || rc=$?
remote_ready=$(tgit --git-dir="${bare}" rev-parse --verify --quiet refs/heads/dist/ready || true)
if ((rc == 1)) && [[ ${remote_ready} == "${div_sha}" ]] && grep -qF "祖先ではありません" "${work}/t8.err"; then
  ok "巻き戻し拒否: dist/ready が main の祖先でなければ force push せず exit 1 で停止する"
else
  ng "巻き戻し拒否" "rc=${rc} ready=${remote_ready} div=${div_sha} err=$(cat "${work}/t8.err")"
fi

echo ""
echo "結果: pass=${pass}, fail=${fail}"
((fail == 0))
