#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/setup.sh の --self-update が origin/dist/ready ポインタを追う挙動と
# --main オプション・dist/ready 不在時フォールバック・先行時の正常通過・分岐時の警告を確かめる。
#
#   bash nix/tests/setup-self-update-dist-ready.test.sh [<nix/scripts のパス>]
#
# flake の checks (setup-self-update-dist-ready-test) が Nix のサンドボックスで流す。
#
# ## 確かめること
#
#   - 既定の --self-update (main ブランチ): origin/dist/ready まで fast-forward し、未準備の origin/main 先端は踏まない
#   - --self-update --main: origin/dist/ready が遅れていても origin/main 先端まで fast-forward する
#   - --self-update-only と --main の併用: 既定は origin/dist/ready、--main 指定で origin/main 先端へ進み手順を実行せず終了する
#   - ローカル main が origin/dist/ready より先行している状態 (ahead > 0, behind == 0): 警告にせず最新 (dist/ready より N commit 先行) で正常通過する
#   - ローカル main と origin/dist/ready が本当に分岐している状態 (ahead > 0, behind > 0): 警告を出して進めない
#   - リモートに dist/ready が存在しない場合: 自動で origin/main へフォールバックし、案内を出して進める
#   - main 以外の作業ブランチ: dist/ready ではなく @{upstream} を追う

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
dir=${1:-${here}/../scripts}
work=$(mktemp -d "${TMPDIR:-/tmp}/setup-self-update-dist-ready-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

for f in setup.sh private-host.sh; do
  if [[ ! -f ${dir}/${f} ]]; then
    echo "見つからない: ${dir}/${f}" >&2
    exit 1
  fi
done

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

sys_bin="${work}/sys-bin"
mkdir -p "${sys_bin}"
for c in env awk sed grep sort head tr cat dirname basename readlink uname id mktemp mkdir rm chmod cksum date ls find git; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
done

mkdir -p "${work}/githome"
tgit() {
  HOME="${work}/githome" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null \
    git -c user.name=tester -c user.email=tester@example.invalid -c init.defaultBranch=main -c commit.gpgsign=false "$@"
}

new_case() {
  local c="${work}/$1"
  mkdir -p "${c}/repo/nix/scripts" "${c}/repo/nix/hosts" "${c}/home" "${c}/tmp"
  cp "${dir}/setup.sh" "${dir}/private-host.sh" "${c}/repo/nix/scripts/"
  chmod u+w "${c}/repo/nix/scripts/setup.sh" "${c}/repo/nix/scripts/private-host.sh"
  sed -i "1s|.*|#!${BASH}|" "${c}/repo/nix/scripts/setup.sh"
  printf '{ mkHome }:\n{\n  testhost = mkHome {\n    username = "test";\n  };\n}\n' >"${c}/repo/nix/hosts/default.nix"
  {
    printf '#!%s\n' "${BASH}"
    printf 'echo "step-a ran"\n'
  } >"${c}/repo/nix/scripts/bootstrap-a.sh"
  chmod +x "${c}/repo/nix/scripts/bootstrap-a.sh"

  tgit init -q --bare "${c}/origin.git"
  tgit -C "${c}/repo" init -q
  tgit -C "${c}/repo" add -A
  tgit -C "${c}/repo" commit -qm "c1"
  tgit -C "${c}/repo" remote add origin "${c}/origin.git"
  tgit -C "${c}/repo" push -q -u origin main 2>/dev/null
  tgit clone -q "${c}/origin.git" "${c}/seed" 2>/dev/null
  echo "${c}"
}

run_setup() {
  local c=$1
  shift
  env -i HOME="${c}/home" USER=test TMPDIR="${c}/tmp" NO_COLOR=1 \
    PATH="${sys_bin}" \
    DOTFILES_LOCAL_DIR="${c}/local" DOTFILES_PRIVATE_DIR="${c}/private" \
    GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null \
    "${BASH}" "${c}/repo/nix/scripts/setup.sh" "$@" >"${c}/out" 2>"${c}/err"
  echo $? >"${c}/rc"
}

detail() { printf 'rc=%s\nhead=%s\nout=%s\nerr=%s' "$(cat "$1/rc")" "$(tgit -C "$1/repo" rev-parse HEAD)" "$(cat "$1/out")" "$(cat "$1/err")"; }

echo "== setup.sh --self-update (dist/ready & --main) =="

# 1. 既定では origin/dist/ready まで進み、未準備の origin/main 先端は踏まない
c=$(new_case t1)
printf 'ready\n' >"${c}/seed/ready.txt"
tgit -C "${c}/seed" add ready.txt
tgit -C "${c}/seed" commit -qm "c2 ready"
c_ready=$(tgit -C "${c}/seed" rev-parse HEAD)
tgit -C "${c}/seed" push -q origin main 2>/dev/null
tgit -C "${c}/seed" push -q origin "${c_ready}:refs/heads/dist/ready" 2>/dev/null

printf 'unbuilt\n' >"${c}/seed/unbuilt.txt"
tgit -C "${c}/seed" add unbuilt.txt
tgit -C "${c}/seed" commit -qm "c3 main only"
c_main=$(tgit -C "${c}/seed" rev-parse HEAD)
tgit -C "${c}/seed" push -q origin main 2>/dev/null

run_setup "${c}" --self-update --steps bootstrap-a
got_head=$(tgit -C "${c}/repo" rev-parse HEAD)
if [[ $(cat "${c}/rc") == 0 && ${got_head} == "${c_ready}" ]] && grep -qF "step-a ran" "${c}/out"; then
  ok "既定の --self-update: origin/dist/ready まで進み、未準備の origin/main 先端は踏まない"
else
  ng "既定の --self-update" "want=${c_ready} $(detail "${c}")"
fi

# 2. --self-update --main で origin/main 先端まで進む
run_setup "${c}" --self-update --main --steps bootstrap-a
got_head=$(tgit -C "${c}/repo" rev-parse HEAD)
if [[ $(cat "${c}/rc") == 0 && ${got_head} == "${c_main}" ]]; then
  ok "--self-update --main: origin/main 先端まで進む"
else
  ng "--self-update --main" "want=${c_main} $(detail "${c}")"
fi

# 3. ローカル main が origin/dist/ready より 1 commit 先行している状態で既定の --self-update → 警告なし正常通過
run_setup "${c}" --self-update --steps bootstrap-a
got_head=$(tgit -C "${c}/repo" rev-parse HEAD)
if [[ $(cat "${c}/rc") == 0 && ${got_head} == "${c_main}" ]] \
  && grep -qF "dist/ready より 1 commit 先行" "${c}/out" \
  && ! grep -qF "⚠️  [本体の更新]" "${c}/out"; then
  ok "先行時 (ahead > 0, behind == 0): 警告にせず最新 (dist/ready より 1 commit 先行) で正常通過"
else
  ng "先行時" "$(detail "${c}")"
fi

# 4. 本当に分岐している場合 (ahead > 0, behind > 0): 警告を出して進めない
tgit -C "${c}/repo" reset --hard -q "${c_ready}"
tgit -C "${c}/repo" commit -q --allow-empty -m "local diverged"
div_head=$(tgit -C "${c}/repo" rev-parse HEAD)
tgit -C "${c}/seed" push -q origin "${c_main}:refs/heads/dist/ready" 2>/dev/null
run_setup "${c}" --self-update --steps bootstrap-a
got_head=$(tgit -C "${c}/repo" rev-parse HEAD)
if [[ $(cat "${c}/rc") == 0 && ${got_head} == "${div_head}" ]] \
  && grep -qF "fast-forward できませんでした" "${c}/err" \
  && grep -qF "⚠️  [本体の更新]" "${c}/out"; then
  ok "分岐時 (ahead > 0, behind > 0): 警告を出して進めない"
else
  ng "分岐時" "$(detail "${c}")"
fi

# 5. リモートに dist/ready が無い場合: 自動で origin/main へフォールバックする
c=$(new_case t5)
printf 'fb\n' >"${c}/seed/fb.txt"
tgit -C "${c}/seed" add fb.txt
tgit -C "${c}/seed" commit -qm "c2 fallback"
c_fb=$(tgit -C "${c}/seed" rev-parse HEAD)
tgit -C "${c}/seed" push -q origin main 2>/dev/null
run_setup "${c}" --self-update --steps bootstrap-a
got_head=$(tgit -C "${c}/repo" rev-parse HEAD)
if [[ $(cat "${c}/rc") == 0 && ${got_head} == "${c_fb}" ]] \
  && grep -qF "リモートに dist/ready が無いため origin/main へフォールバックします" "${c}/out" \
  && ! grep -qF "⚠️  [本体の更新]" "${c}/out"; then
  ok "dist/ready 不在時: 自動で origin/main へフォールバックして進める"
else
  ng "dist/ready 不在時" "want=${c_fb} $(detail "${c}")"
fi

# 6. main 以外のブランチにいるときは @{upstream} を追う
c=$(new_case t6)
c1_sha=$(tgit -C "${c}/seed" rev-parse HEAD)
tgit -C "${c}/seed" push -q origin "${c1_sha}:refs/heads/dist/ready" 2>/dev/null
tgit -C "${c}/seed" switch -q -c feat/topic
printf 'feat1\n' >"${c}/seed/feat.txt"
tgit -C "${c}/seed" add feat.txt
tgit -C "${c}/seed" commit -qm "feat 1"
tgit -C "${c}/seed" push -q -u origin feat/topic 2>/dev/null
tgit -C "${c}/repo" fetch -q origin feat/topic
tgit -C "${c}/repo" switch -q -t origin/feat/topic
printf 'feat2\n' >"${c}/seed/feat.txt"
tgit -C "${c}/seed" add feat.txt
tgit -C "${c}/seed" commit -qm "feat 2"
c_feat=$(tgit -C "${c}/seed" rev-parse HEAD)
tgit -C "${c}/seed" push -q origin feat/topic 2>/dev/null
run_setup "${c}" --self-update --steps bootstrap-a
got_head=$(tgit -C "${c}/repo" rev-parse HEAD)
if [[ $(cat "${c}/rc") == 0 && ${got_head} == "${c_feat}" ]]; then
  ok "main 以外のブランチ: dist/ready ではなく @{upstream} を追う"
else
  ng "main 以外のブランチ" "want=${c_feat} $(detail "${c}")"
fi

# 7. --self-update-only でも既定は origin/dist/ready、--main で origin/main 先端へ進み手順を実行せず終了する
c=$(new_case t7)
printf 'ready7\n' >"${c}/seed/ready7.txt"
tgit -C "${c}/seed" add ready7.txt
tgit -C "${c}/seed" commit -qm "c2 ready7"
c_ready7=$(tgit -C "${c}/seed" rev-parse HEAD)
tgit -C "${c}/seed" push -q origin main 2>/dev/null
tgit -C "${c}/seed" push -q origin "${c_ready7}:refs/heads/dist/ready" 2>/dev/null

printf 'main7\n' >"${c}/seed/main7.txt"
tgit -C "${c}/seed" add main7.txt
tgit -C "${c}/seed" commit -qm "c3 main7"
c_main7=$(tgit -C "${c}/seed" rev-parse HEAD)
tgit -C "${c}/seed" push -q origin main 2>/dev/null

run_setup "${c}" --self-update-only
got_head=$(tgit -C "${c}/repo" rev-parse HEAD)
if [[ $(cat "${c}/rc") == 0 && ${got_head} == "${c_ready7}" ]] && ! grep -qF "step-a ran" "${c}/out"; then
  ok "--self-update-only: 既定で origin/dist/ready まで進み手順を実行せず終了する"
else
  ng "--self-update-only 既定" "want=${c_ready7} $(detail "${c}")"
fi

run_setup "${c}" --self-update-only --main
got_head=$(tgit -C "${c}/repo" rev-parse HEAD)
if [[ $(cat "${c}/rc") == 0 && ${got_head} == "${c_main7}" ]] && ! grep -qF "step-a ran" "${c}/out"; then
  ok "--self-update-only --main: origin/main 先端まで進み手順を実行せず終了する"
else
  ng "--self-update-only --main" "want=${c_main7} $(detail "${c}")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
