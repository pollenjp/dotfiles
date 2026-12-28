#!/usr/bin/env bash
# shellcheck shell=bash
#
# .github/scripts/nix-check-shard.sh の 4 シャード動的分割・自己検証・nix build 呼び出しを確かめる。
#
#   bash nix/tests/nix-check-shard.test.sh [<repo root のパス>]
#
# flake (nix/) の外にある .github/scripts/ を読むため nix/flake.nix の checks には載せず、
# CI の .github/workflows/nix.yml (lint ジョブ) が checkout の上で流す。
#
# ## 確かめること
#
#   - 定義の整合:
#     - nix-check-shard.sh の SHARD_NAMES・nix.yml の matrix.shard と Magic Nix Cache SHA ピン留め・nix-ci-plan.sh の HEAVY_CHECK_NAMES が一致する
#   - 合成属性リストと合成 nix/tests/ に対する 4 シャード分割 (home-state / pkgs / scripts-1 / scripts-2):
#     - 全属性の 4 シャード直和が入力集合と完全一致する (漏れ 0 件・重複 0 件)
#     - home-* (@を含む属性名も)・*-state・groups-doc・nix/tests/<attr>.nix 付き属性が home-state に入る
#     - *-unittest・*-lint・テストスクリプトを持たない <pkg>-test・未知命名の新規 check が pkgs に入る
#     - nix/tests/<stem>.test.{sh,mjs} を持つ *-test が辞書順で scripts-1 / scripts-2 に交互配分され、件数差が 1 以下になる
#     - --format installables で <repo>/nix#checks.<system>.<attr> 形式が出力される
#   - 偽 nix を使った動的取得と run:
#     - nix eval --json <repo>/nix#checks.<system> --apply builtins.attrNames で属性を取得し、事前 verify の後に
#       対象シャードの全 installables を 1 回の nix build --no-link --print-build-logs --keep-going に渡す
#     - --dry-run では nix build を実行せずに終了コード 0 で返る
#   - 異常系 (fail-closed):
#     - 未知サブコマンド・--shard 未指定・未知シャード名は終了コード 2 で失敗する
#     - nix eval 失敗・属性 0 件・空シャード発生時は終了コード 1 で失敗する
#   - 実リポジトリ検証 (本物の nix がある環境):
#     - 実 ./nix#checks.x86_64-linux の全属性に対して verify が通り、全 4 シャードが非空かつ単一シャードが全体の 60% 以下である

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
repo_root=${1:-$(cd -- "${here}/../.." &>/dev/null && pwd -P)}
script="${repo_root}/.github/scripts/nix-check-shard.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/nix-check-shard-test.XXXXXX")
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

assert_eq() {
  local label=$1
  local want=$2
  local got=$3
  if [[ ${got} == "${want}" ]]; then
    ok "${label}"
  else
    ng "${label}" "want:
${want}
got:
${got}"
  fi
}

sys_bin=${work}/sys-bin
mkdir -p "${sys_bin}"
for cmd in bash env jq grep sed sort uniq wc tr cat head tail mktemp rm dirname basename cp mkdir touch comm awk; do
  if ! cmd_path=$(command -v "${cmd}"); then
    echo "見つからない: ${cmd}" >&2
    exit 1
  fi
  ln -s "${cmd_path}" "${sys_bin}/${cmd}"
done

fake_bin=${work}/fake-bin
mkdir -p "${fake_bin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
set -eu -o pipefail
if [[ -n ${FAKE_NIX_LOG:-} ]]; then
  printf '%s\n' "$*" >>"${FAKE_NIX_LOG}"
fi
sub=${1:-}
case ${sub} in
  eval)
    if [[ ${FAKE_NIX_EVAL_EXIT:-0} != "0" ]]; then
      echo "fake nix eval error" >&2
      exit "${FAKE_NIX_EVAL_EXIT}"
    fi
    cat "${FAKE_NIX_EVAL_JSON}"
    ;;
  build)
    if [[ ${FAKE_NIX_BUILD_EXIT:-0} != "0" ]]; then
      echo "fake nix build error" >&2
      exit "${FAKE_NIX_BUILD_EXIT}"
    fi
    if [[ -n ${FAKE_NIX_BUILD_ARGS:-} ]]; then
      printf '%s\n' "$@" >"${FAKE_NIX_BUILD_ARGS}"
    fi
    ;;
  *)
    echo "unexpected fake nix subcommand: ${sub}" >&2
    exit 99
    ;;
esac
EOF
} >"${fake_bin}/nix"
chmod +x "${fake_bin}/nix"

run_shard() {
  local out_file=$1
  local err_file=$2
  shift 2
  env -i PATH="${fake_bin}:${sys_bin}" \
    FAKE_NIX_LOG="${FAKE_NIX_LOG:-}" \
    FAKE_NIX_EVAL_JSON="${FAKE_NIX_EVAL_JSON:-${work}/attrs.json}" \
    FAKE_NIX_EVAL_EXIT="${FAKE_NIX_EVAL_EXIT:-0}" \
    FAKE_NIX_BUILD_EXIT="${FAKE_NIX_BUILD_EXIT:-0}" \
    FAKE_NIX_BUILD_ARGS="${FAKE_NIX_BUILD_ARGS:-}" \
    bash "${script}" "$@" >"${out_file}" 2>"${err_file}"
}

# ---------------------------------------------------------------------------
# 0. nix-check-shard.sh・nix.yml・nix-ci-plan.sh の定義整合
# ---------------------------------------------------------------------------
echo "== 定義整合 =="

nix_yml="${repo_root}/.github/workflows/nix.yml"
plan_script="${repo_root}/.github/scripts/nix-ci-plan.sh"

defs_ok=1
for s in "home-state" "pkgs" "scripts-1" "scripts-2"; do
  if ! grep -qF "\"${s}\"" "${script}"; then
    ng "nix-check-shard.sh に '${s}' がある" "見つからない"
    defs_ok=0
  fi
  if ! grep -qE "^[[:space:]]*-[[:space:]]*${s}$" "${nix_yml}"; then
    ng "nix.yml の matrix.shard に '${s}' がある" "見つからない"
    defs_ok=0
  fi
  if ! grep -qF "\"flake check (x86_64-linux / ${s})\"" "${plan_script}"; then
    ng "nix-ci-plan.sh に 'flake check (x86_64-linux / ${s})' がある" "見つからない"
    defs_ok=0
  fi
done
if ! grep -qF "DeterminateSystems/magic-nix-cache-action@84c0677f58dcedf3b91f8223ce36a9ea5b3c84b7" "${nix_yml}"; then
  ng "nix.yml に SHA ピン留めされた magic-nix-cache-action@v15 がある" "見つからない"
  defs_ok=0
fi
if ((defs_ok == 1)); then
  ok "nix-check-shard.sh・nix.yml・nix-ci-plan.sh の 4 シャード定義とキャッシュ SHA ピン留めが一致"
fi

# ---------------------------------------------------------------------------
# 1. 合成 repo・合成属性による 4 シャード分類と排他・網羅性
# ---------------------------------------------------------------------------
echo "== 合成属性での 4 シャード分割 =="

synth="${work}/synth-repo"
mkdir -p "${synth}/nix/tests"
touch \
  "${synth}/nix/tests/claude-hc-skill.nix" \
  "${synth}/nix/tests/alpha.test.sh" \
  "${synth}/nix/tests/beta.test.mjs" \
  "${synth}/nix/tests/codex-adapter.test.sh" \
  "${synth}/nix/tests/gamma.test.sh"

cat >"${work}/attrs.json" <<'EOF'
[
  "pjp-tools-test",
  "gamma-test",
  "home-pollenjp@x86_64-linux",
  "herdr-core-state",
  "alpha-test",
  "foo-unittest",
  "claude-hc-skill",
  "codex-adapter-test",
  "codex-test",
  "bar-lint",
  "groups-doc",
  "beta-test",
  "home-sandbox",
  "future-custom-check"
]
EOF

if run_shard "${work}/verify.out" "${work}/verify.err" verify --repo "${synth}" --attrs-file "${work}/attrs.json"; then
  ok "合成 14 属性で verify が成功"
else
  ng "合成 14 属性で verify が成功" "$(cat "${work}/verify.err")"
fi

run_shard "${work}/s-home.out" "${work}/s-home.err" list --repo "${synth}" --attrs-file "${work}/attrs.json" --shard home-state
want_home=$'claude-hc-skill\ngroups-doc\nherdr-core-state\nhome-pollenjp@x86_64-linux\nhome-sandbox'
assert_eq "home-state の分類 (@入り・*-state・groups-doc・.nix 付き属性)" "${want_home}" "$(cat "${work}/s-home.out")"

run_shard "${work}/s-pkgs.out" "${work}/s-pkgs.err" list --repo "${synth}" --attrs-file "${work}/attrs.json" --shard pkgs
want_pkgs=$'bar-lint\ncodex-test\nfoo-unittest\nfuture-custom-check\npjp-tools-test'
assert_eq "pkgs の分類 (*-lint・*-unittest・テストファイル無し pkg-test・未知新規 check)" "${want_pkgs}" "$(cat "${work}/s-pkgs.out")"

run_shard "${work}/s-s1.out" "${work}/s-s1.err" list --repo "${synth}" --attrs-file "${work}/attrs.json" --shard scripts-1
want_s1=$'alpha-test\ncodex-adapter-test'
assert_eq "scripts-1 の分類 (辞書順偶数番目)" "${want_s1}" "$(cat "${work}/s-s1.out")"

run_shard "${work}/s-s2.out" "${work}/s-s2.err" list --repo "${synth}" --attrs-file "${work}/attrs.json" --shard scripts-2
want_s2=$'beta-test\ngamma-test'
assert_eq "scripts-2 の分類 (辞書順奇数番目)" "${want_s2}" "$(cat "${work}/s-s2.out")"

# 4 シャード結合の漏れゼロ・重複ゼロ確認
cat "${work}/s-home.out" "${work}/s-pkgs.out" "${work}/s-s1.out" "${work}/s-s2.out" >"${work}/union-raw.txt"
LC_ALL=C sort "${work}/union-raw.txt" >"${work}/union-sorted.txt"
LC_ALL=C sort -u "${work}/union-raw.txt" >"${work}/union-uniq.txt"
jq -r '.[]' "${work}/attrs.json" | LC_ALL=C sort -u >"${work}/expected-all.txt"

assert_eq "4 シャード間に重複が 0 件" "$(cat "${work}/union-uniq.txt")" "$(cat "${work}/union-sorted.txt")"
assert_eq "4 シャード和集合が入力全属性と完全一致 (漏れ 0 件)" "$(cat "${work}/expected-all.txt")" "$(cat "${work}/union-uniq.txt")"

# 奇数件の scripts でも差が 1 以内
touch "${synth}/nix/tests/delta.test.sh"
jq '. + ["delta-test"]' "${work}/attrs.json" >"${work}/attrs-odd.json"
run_shard "${work}/odd-s1.out" "${work}/odd-s1.err" list --repo "${synth}" --attrs-file "${work}/attrs-odd.json" --shard scripts-1
run_shard "${work}/odd-s2.out" "${work}/odd-s2.err" list --repo "${synth}" --attrs-file "${work}/attrs-odd.json" --shard scripts-2
n_s1=$(wc -l <"${work}/odd-s1.out" | tr -d ' ')
n_s2=$(wc -l <"${work}/odd-s2.out" | tr -d ' ')
diff_n=$((n_s1 > n_s2 ? n_s1 - n_s2 : n_s2 - n_s1))
if ((n_s1 == 3 && n_s2 == 2 && diff_n <= 1)); then
  ok "奇数件 scripts でも scripts-1 (${n_s1}) と scripts-2 (${n_s2}) の差が 1 以内"
else
  ng "奇数件 scripts の均等配分" "scripts-1=${n_s1}, scripts-2=${n_s2}"
fi

# --format installables
run_shard "${work}/inst.out" "${work}/inst.err" list --repo "${synth}" --attrs-file "${work}/attrs.json" --shard scripts-1 --format installables
want_inst="${synth}/nix#checks.x86_64-linux.alpha-test"$'\n'"${synth}/nix#checks.x86_64-linux.codex-adapter-test"
assert_eq "--format installables の出力形式" "${want_inst}" "$(cat "${work}/inst.out")"

# ---------------------------------------------------------------------------
# 2. 偽 nix を使った動的取得と run / --dry-run
# ---------------------------------------------------------------------------
echo "== run / --dry-run =="

nix_log="${work}/nix.log"
build_args="${work}/build.args"
: >"${nix_log}"
if FAKE_NIX_LOG="${nix_log}" FAKE_NIX_BUILD_ARGS="${build_args}" \
  run_shard "${work}/run.out" "${work}/run.err" run --repo "${synth}" --shard home-state; then
  ok "偽 nix で run --shard home-state が成功"
  eval_calls=$(grep -c '^eval ' "${nix_log}" || true)
  build_calls=$(grep -c '^build ' "${nix_log}" || true)
  if ((eval_calls == 1 && build_calls == 1)); then
    ok "nix eval 1 回・nix build 1 回で一括実行される"
  else
    ng "nix 呼び出し回数" "eval=${eval_calls}, build=${build_calls} (log=$(cat "${nix_log}"))"
  fi
  want_build_args=$'build\n--no-link\n--print-build-logs\n--keep-going\n'"${synth}/nix#checks.x86_64-linux.claude-hc-skill"$'\n'"${synth}/nix#checks.x86_64-linux.groups-doc"$'\n'"${synth}/nix#checks.x86_64-linux.herdr-core-state"$'\n'"${synth}/nix#checks.x86_64-linux.home-pollenjp@x86_64-linux"$'\n'"${synth}/nix#checks.x86_64-linux.home-sandbox"
  assert_eq "nix build に渡るフラグと installables (@入り属性含む)" "${want_build_args}" "$(cat "${build_args}")"
else
  ng "偽 nix で run --shard home-state が成功" "$(cat "${work}/run.err")"
fi

: >"${nix_log}"
if FAKE_NIX_LOG="${nix_log}" run_shard "${work}/dry.out" "${work}/dry.err" run --repo "${synth}" --shard pkgs --dry-run; then
  build_calls=$(grep -c '^build ' "${nix_log}" || true)
  if ((build_calls == 0)) && grep -qF "nix build --no-link --print-build-logs --keep-going" "${work}/dry.out"; then
    ok "run --dry-run は nix build を呼ばずに予定コマンドを出力する"
  else
    ng "run --dry-run の動作" "build_calls=${build_calls}, out=$(cat "${work}/dry.out")"
  fi
else
  ng "run --dry-run 実行" "$(cat "${work}/dry.err")"
fi

# ---------------------------------------------------------------------------
# 3. 異常系 (fail-closed)
# ---------------------------------------------------------------------------
echo "== 異常系 =="

run_shard "${work}/e1.out" "${work}/e1.err" unknown-cmd
rc=$?
if ((rc == 2)); then ok "未知サブコマンドは exit 2"; else ng "未知サブコマンドは exit 2" "rc=${rc}"; fi

run_shard "${work}/e2.out" "${work}/e2.err" list --repo "${synth}"
rc=$?
if ((rc == 2)); then ok "--shard 未指定の list は exit 2"; else ng "--shard 未指定の list は exit 2" "rc=${rc}"; fi

run_shard "${work}/e3.out" "${work}/e3.err" run --repo "${synth}" --shard invalid-shard
rc=$?
if ((rc == 2)); then ok "未知シャード名は exit 2"; else ng "未知シャード名は exit 2" "rc=${rc}"; fi

FAKE_NIX_EVAL_EXIT=1 run_shard "${work}/e4.out" "${work}/e4.err" verify --repo "${synth}"
rc=$?
if ((rc == 1)); then ok "nix eval 失敗時は fail-closed で exit 1"; else ng "nix eval 失敗時は exit 1 であるべき" "rc=${rc}"; fi

printf '[]\n' >"${work}/empty.json"
run_shard "${work}/e5.out" "${work}/e5.err" verify --repo "${synth}" --attrs-file "${work}/empty.json"
rc=$?
if ((rc == 1)) && grep -qF "属性が 0 件" "${work}/e5.err"; then
  ok "属性 0 件 (--attrs-file []) 時は 0 件エラーで exit 1"
else
  ng "属性 0 件 (--attrs-file []) 時は 0 件エラーで exit 1" "rc=${rc} err=$(cat "${work}/e5.err")"
fi

run_shard "${work}/e5b.out" "${work}/e5b.err" list --repo "${synth}" --attrs-file "${work}/empty.json" --shard pkgs
rc=$?
if ((rc == 1)) && [[ -z $(cat "${work}/e5b.out") ]] && grep -qF "属性が 0 件" "${work}/e5b.err"; then
  ok "list --attrs-file [] でもフォールバック誤出力せず exit 1"
else
  ng "list --attrs-file [] でもフォールバック誤出力せず exit 1" "rc=${rc} out=$(cat "${work}/e5b.out") err=$(cat "${work}/e5b.err")"
fi

FAKE_NIX_EVAL_JSON="${work}/empty.json" run_shard "${work}/e5c.out" "${work}/e5c.err" verify --repo "${synth}"
rc=$?
if ((rc == 1)) && grep -qF "属性が 0 件" "${work}/e5c.err"; then
  ok "nix eval が [] を返したときも 0 件エラーで exit 1"
else
  ng "nix eval が [] を返したときも 0 件エラーで exit 1" "rc=${rc} err=$(cat "${work}/e5c.err")"
fi

printf '["home-a","home-b","home-c","home-d"]\n' >"${work}/skewed.json"
run_shard "${work}/e6.out" "${work}/e6.err" verify --repo "${synth}" --attrs-file "${work}/skewed.json"
rc=$?
if ((rc == 1)); then ok "空シャードが発生する偏った構成では verify が exit 1"; else ng "空シャード検知は exit 1 であるべき" "rc=${rc}"; fi

# ---------------------------------------------------------------------------
# 4. 実リポジトリの checks.x86_64-linux 検証
# ---------------------------------------------------------------------------
echo "== 実リポジトリ検証 =="

if command -v nix >/dev/null 2>&1; then
  if bash "${script}" verify --repo "${repo_root}" >"${work}/real-verify.out" 2>"${work}/real-verify.err"; then
    ok "実 ./nix#checks.x86_64-linux で verify が通過"
    total_real=$(nix eval --json "${repo_root}/nix#checks.x86_64-linux" --apply builtins.attrNames | jq 'length')
    max_allowed=$((total_real * 60 / 100))
    balance_ok=1
    sum_real=0
    for s in home-state pkgs scripts-1 scripts-2; do
      cnt=$(bash "${script}" list --repo "${repo_root}" --shard "${s}" | wc -l | tr -d ' ')
      sum_real=$((sum_real + cnt))
      if ((cnt == 0 || cnt > max_allowed)); then
        ng "シャード ${s} の件数バランス (${cnt}/${total_real})" "上限 60% (${max_allowed}) 超過または 0 件"
        balance_ok=0
      fi
    done
    if ((balance_ok == 1 && sum_real == total_real)); then
      ok "実 ${total_real} 属性で全 4 シャード非空・合計一致・最大シャード 60% 以下 ($(tr '\n' ' ' <"${work}/real-verify.out"))"
    elif ((sum_real != total_real)); then
      ng "実属性の 4 シャード合計" "want ${total_real}, got ${sum_real}"
    fi
  else
    ng "実 ./nix#checks.x86_64-linux で verify が通過" "$(cat "${work}/real-verify.err")"
  fi
else
  echo "  (nix が PATH に無いため実リポジトリ検証をスキップ)"
fi

echo
printf '結果: %d passed, %d failed\n' "${pass}" "${fail}"
((fail == 0))
