#!/usr/bin/env bash
# shellcheck shell=bash
#
# .github/scripts/nix-ci-plan.sh の振る舞いを、一時 git リポジトリと偽の gh で確かめる。
#
#   bash nix/tests/nix-ci-plan.test.sh [<repo root のパス>]
#
# flake (nix/) の外にある .github/scripts/ と .github/workflows/nix.yml・.pjp/mq.toml を読むため
# nix/flake.nix の checks には載せず、CI の .github/workflows/nix.yml (lint ジョブ) が checkout の上で流す。
# 使うのは bash・git・jq・coreutils・grep・sed だけ。
#
# ## 確かめること
#
#   - 定義の整合:
#     - .github/workflows/nix.yml の重い 6 CheckRun (eval-all-systems・check 4 シャード・closure-scan) が nix-ci-plan.sh の HEAVY_CHECK_NAMES と一致する
#     - .pjp/mq.toml の bump_pr_patterns が nix-ci-plan.sh の BUMP_ONLY_FILES と一致する
#   - workflow_dispatch: 常に run_heavy=true
#   - pull_request:
#     - 通常 PR (ci:full ラベルなし・nix/flake.lock 未変更) は run_heavy=false
#     - ci:full ラベルあり (他ラベル混在含む) は run_heavy=true
#     - nix/flake.lock 変更ありは run_heavy=true
#     - base_ref 未指定・未解決は安全側で run_heavy=true
#   - push (main):
#     - 版上げ 3 ファイル (全部・一部) のみ変更かつ直前親の重い 6 CheckRun がすべて completed/success なら run_heavy=false
#     - 版上げ 3 ファイルに加えて他ファイル変更ありは run_heavy=true
#     - 差分が空 (empty commit) は安全側で run_heavy=true
#     - before が空・オールゼロ・存在しない・HEAD の祖先でない (force push 等) ときは安全側で run_heavy=true
#     - 直前親の重い 6 CheckRun のうち 1 つでも skipped・cancelled・failure・in_progress・欠損 (旧単一 CheckRun のみ存在含む) なら run_heavy=true
#     - 同一ジョブの CheckRun が複数あるとき最新 (id 最大) の結論で判定する (古い failure → 最新 success は false、古い success → 最新 failure は true)
#     - gh api が失敗・不正 JSON・GH_REPO 未指定でも exit 0 で安全側 run_heavy=true に倒れる
#   - 未対応イベントは安全側で run_heavy=true、--github-output で GITHUB_OUTPUT 形式に書き出される

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
repo_root=${1:-$(cd -- "${here}/../.." &>/dev/null && pwd -P)}
script="${repo_root}/.github/scripts/nix-ci-plan.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/nix-ci-plan-test.XXXXXX")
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

# 本物の gh を見せないため、要るコマンドだけを symlink で並べた PATH を作る
sys_bin=${work}/sys-bin
mkdir -p "${sys_bin}"
for cmd in bash env git jq grep sed sort tr cat head tail mktemp rm dirname basename cp mkdir; do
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
if [[ -n ${FAKE_GH_LOG:-} ]]; then
  printf '%s\n' "$*" >>"${FAKE_GH_LOG}"
fi
if [[ ${FAKE_GH_EXIT:-0} != "0" ]]; then
  echo "${FAKE_GH_STDERR:-fake gh error}" >&2
  exit "${FAKE_GH_EXIT}"
fi
cat "${FAKE_GH_RESPONSE}"
EOF
} >"${fake_bin}/gh"
chmod +x "${fake_bin}/gh"

# ---------------------------------------------------------------------------
# 1. nix.yml・.pjp/mq.toml との定義整合
# ---------------------------------------------------------------------------
echo "== 定義整合 =="

nix_yml="${repo_root}/.github/workflows/nix.yml"
mq_toml="${repo_root}/.pjp/mq.toml"

heavy_names_ok=1
for expected_yml_name in \
  "flake check (eval all-systems)" \
  "flake check (x86_64-linux / \${{ matrix.shard }})" \
  "閉包の脆弱性スキャン"; do
  if ! grep -qF "name: ${expected_yml_name}" "${nix_yml}"; then
    ng "nix.yml に 'name: ${expected_yml_name}' がある" "nix.yml で見つからない"
    heavy_names_ok=0
  fi
done
for shard_name in "home-state" "pkgs" "scripts-1" "scripts-2"; do
  if ! grep -qE "^[[:space:]]*-[[:space:]]*${shard_name}$" "${nix_yml}"; then
    ng "nix.yml の matrix.shard に '${shard_name}' がある" "nix.yml で見つからない"
    heavy_names_ok=0
  fi
done
for expected_name in \
  "flake check (eval all-systems)" \
  "flake check (x86_64-linux / home-state)" \
  "flake check (x86_64-linux / pkgs)" \
  "flake check (x86_64-linux / scripts-1)" \
  "flake check (x86_64-linux / scripts-2)" \
  "閉包の脆弱性スキャン"; do
  if ! grep -qF "\"${expected_name}\"" "${script}"; then
    ng "nix-ci-plan.sh に '${expected_name}' がある" "nix-ci-plan.sh で見つからない"
    heavy_names_ok=0
  fi
done
if ((heavy_names_ok == 1)); then
  ok "nix.yml の重い 6 CheckRun 名と nix-ci-plan.sh が一致"
fi

mq_bump_line=$(grep '^bump_pr_patterns' "${mq_toml}" || true)
bump_ok=1
for f in "VERSION" "nix/lib/version.nix" "CHANGELOG.md"; do
  if ! grep -qF "\"${f}\"" <<<"${mq_bump_line}"; then
    ng ".pjp/mq.toml の bump_pr_patterns に ${f} がある" "${mq_bump_line}"
    bump_ok=0
  fi
  if ! grep -qF "\"${f}\"" "${script}"; then
    ng "nix-ci-plan.sh に ${f} がある" "見つからない"
    bump_ok=0
  fi
done
if ((bump_ok == 1)); then
  ok ".pjp/mq.toml の bump_pr_patterns と nix-ci-plan.sh が一致"
fi

# ---------------------------------------------------------------------------
# 2. テスト用一時 git リポジトリ作成
# ---------------------------------------------------------------------------
init_repo() {
  local dir=$1
  mkdir -p "${dir}/nix/lib"
  git -C "${dir}" init -b main >/dev/null 2>&1
  git -C "${dir}" config user.name "Test User"
  git -C "${dir}" config user.email "test@example.com"
  git -C "${dir}" config commit.gpgsign false
  printf '1.0.0\n' >"${dir}/VERSION"
  printf '"1.0.0"\n' >"${dir}/nix/lib/version.nix"
  printf '# Changelog\n' >"${dir}/CHANGELOG.md"
  printf '{"nodes":{}}\n' >"${dir}/nix/flake.lock"
  printf 'hello\n' >"${dir}/app.txt"
  git -C "${dir}" add .
  git -C "${dir}" commit -m "init" >/dev/null 2>&1
}

run_plan() {
  local out_file=$1
  local err_file=$2
  shift 2
  env -i PATH="${fake_bin}:${sys_bin}" \
    FAKE_GH_RESPONSE="${FAKE_GH_RESPONSE:-${work}/empty.json}" \
    FAKE_GH_EXIT="${FAKE_GH_EXIT:-0}" \
    FAKE_GH_LOG="${FAKE_GH_LOG:-}" \
    bash "${script}" "$@" >"${out_file}" 2>"${err_file}"
}

assert_run_heavy() {
  local label=$1
  local want=$2
  local out_file=$3
  local err_file=$4
  local got
  got=$(sed -n 's/^run_heavy=//p' "${out_file}" | head -n 1)
  if [[ ${got} == "${want}" ]]; then
    ok "${label}"
  else
    ng "${label}" "want run_heavy=${want}, got '${got}' (stdout=$(cat "${out_file}") stderr=$(cat "${err_file}"))"
  fi
}

printf '{"check_runs":[]}\n' >"${work}/empty.json"

# ---------------------------------------------------------------------------
# 3. workflow_dispatch / 未知イベント / --github-output
# ---------------------------------------------------------------------------
echo "== workflow_dispatch / その他 =="

r_misc="${work}/repo-misc"
init_repo "${r_misc}"

gh_out="${work}/github-output.txt"
: >"${gh_out}"
if run_plan "${work}/wd.out" "${work}/wd.err" --repo "${r_misc}" --event workflow_dispatch --github-output "${gh_out}"; then
  assert_run_heavy "workflow_dispatch は常に run_heavy=true" "true" "${work}/wd.out" "${work}/wd.err"
  if grep -qF "run_heavy=true" "${gh_out}" && grep -qF "reason=" "${gh_out}"; then
    ok "--github-output へ run_heavy と reason を書き出す"
  else
    ng "--github-output 出力" "$(cat "${gh_out}")"
  fi
else
  ng "workflow_dispatch 実行" "$(cat "${work}/wd.err")"
fi

if run_plan "${work}/unk.out" "${work}/unk.err" --repo "${r_misc}" --event merge_group; then
  assert_run_heavy "未対応イベントは安全側で run_heavy=true" "true" "${work}/unk.out" "${work}/unk.err"
else
  ng "未対応イベント実行" "$(cat "${work}/unk.err")"
fi

# ---------------------------------------------------------------------------
# 4. pull_request
# ---------------------------------------------------------------------------
echo "== pull_request =="

r_pr="${work}/repo-pr"
init_repo "${r_pr}"
git -C "${r_pr}" checkout -b feat/normal >/dev/null 2>&1
printf 'world\n' >>"${r_pr}/app.txt"
git -C "${r_pr}" add app.txt
git -C "${r_pr}" commit -m "feat: update app" >/dev/null 2>&1

run_plan "${work}/pr1.out" "${work}/pr1.err" \
  --repo "${r_pr}" --event pull_request --base-ref main --labels-json '["enhancement"]'
assert_run_heavy "通常 PR (ラベルなし・flake.lock 未変更) は run_heavy=false" "false" "${work}/pr1.out" "${work}/pr1.err"

run_plan "${work}/pr2.out" "${work}/pr2.err" \
  --repo "${r_pr}" --event pull_request --base-ref main --labels-json '["documentation","ci:full"]'
assert_run_heavy "ci:full ラベルあり PR は run_heavy=true" "true" "${work}/pr2.out" "${work}/pr2.err"

run_plan "${work}/pr3.out" "${work}/pr3.err" \
  --repo "${r_pr}" --event pull_request --base-ref "" --labels-json '[]'
assert_run_heavy "base_ref 空は安全側で run_heavy=true" "true" "${work}/pr3.out" "${work}/pr3.err"

run_plan "${work}/pr4.out" "${work}/pr4.err" \
  --repo "${r_pr}" --event pull_request --base-ref nonexistent-branch --labels-json '[]'
assert_run_heavy "base_ref 未解決は安全側で run_heavy=true" "true" "${work}/pr4.out" "${work}/pr4.err"

# nix/flake.lock を変更した PR
printf '{"nodes":{"nixpkgs":{}}}\n' >"${r_pr}/nix/flake.lock"
git -C "${r_pr}" add nix/flake.lock
git -C "${r_pr}" commit -m "chore: update flake.lock" >/dev/null 2>&1

run_plan "${work}/pr5.out" "${work}/pr5.err" \
  --repo "${r_pr}" --event pull_request --base-ref main --labels-json '[]'
assert_run_heavy "nix/flake.lock 変更 PR は run_heavy=true" "true" "${work}/pr5.out" "${work}/pr5.err"

# ---------------------------------------------------------------------------
# 5. push (main)
# ---------------------------------------------------------------------------
echo "== push (main) =="

r_push="${work}/repo-push"
init_repo "${r_push}"
base_sha=$(git -C "${r_push}" rev-parse HEAD)

# 版上げ 3 ファイルのみ変更 commit
printf '1.0.1\n' >"${r_push}/VERSION"
printf '"1.0.1"\n' >"${r_push}/nix/lib/version.nix"
printf '\n## 1.0.1\n' >>"${r_push}/CHANGELOG.md"
git -C "${r_push}" add VERSION nix/lib/version.nix CHANGELOG.md
git -C "${r_push}" commit -m "chore: release v1.0.1" >/dev/null 2>&1

all_pass_json="${work}/checks-all-pass.json"
cat >"${all_pass_json}" <<'EOF'
{
  "check_runs": [
    {"id": 10, "name": "flake check (eval all-systems)", "status": "completed", "conclusion": "success"},
    {"id": 11, "name": "flake check (x86_64-linux / home-state)", "status": "completed", "conclusion": "success"},
    {"id": 12, "name": "flake check (x86_64-linux / pkgs)", "status": "completed", "conclusion": "success"},
    {"id": 13, "name": "flake check (x86_64-linux / scripts-1)", "status": "completed", "conclusion": "success"},
    {"id": 14, "name": "flake check (x86_64-linux / scripts-2)", "status": "completed", "conclusion": "success"},
    {"id": 15, "name": "閉包の脆弱性スキャン", "status": "completed", "conclusion": "success"},
    {"id": 16, "name": "lint", "status": "completed", "conclusion": "success"}
  ]
}
EOF

FAKE_GH_RESPONSE="${all_pass_json}" run_plan "${work}/p1.out" "${work}/p1.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"
assert_run_heavy "版上げ 3 ファイルのみ + 親の重い 6 CheckRun 全 success は run_heavy=false" "false" "${work}/p1.out" "${work}/p1.err"

# 同じシャードが re-run で失敗→成功 (id 大が success) なら false
rerun_ok_json="${work}/checks-rerun-ok.json"
cat >"${rerun_ok_json}" <<'EOF'
{
  "check_runs": [
    {"id": 10, "name": "flake check (eval all-systems)", "status": "completed", "conclusion": "success"},
    {"id": 11, "name": "flake check (x86_64-linux / home-state)", "status": "completed", "conclusion": "success"},
    {"id": 12, "name": "flake check (x86_64-linux / pkgs)", "status": "completed", "conclusion": "failure"},
    {"id": 22, "name": "flake check (x86_64-linux / pkgs)", "status": "completed", "conclusion": "success"},
    {"id": 13, "name": "flake check (x86_64-linux / scripts-1)", "status": "completed", "conclusion": "success"},
    {"id": 14, "name": "flake check (x86_64-linux / scripts-2)", "status": "completed", "conclusion": "success"},
    {"id": 15, "name": "閉包の脆弱性スキャン", "status": "completed", "conclusion": "success"}
  ]
}
EOF
FAKE_GH_RESPONSE="${rerun_ok_json}" run_plan "${work}/p2.out" "${work}/p2.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"
assert_run_heavy "親の CheckRun が古い failure → 最新 success なら run_heavy=false" "false" "${work}/p2.out" "${work}/p2.err"

# 古い success → 最新 failure は true
rerun_ng_json="${work}/checks-rerun-ng.json"
cat >"${rerun_ng_json}" <<'EOF'
{
  "check_runs": [
    {"id": 10, "name": "flake check (eval all-systems)", "status": "completed", "conclusion": "success"},
    {"id": 11, "name": "flake check (x86_64-linux / home-state)", "status": "completed", "conclusion": "success"},
    {"id": 12, "name": "flake check (x86_64-linux / pkgs)", "status": "completed", "conclusion": "success"},
    {"id": 22, "name": "flake check (x86_64-linux / pkgs)", "status": "completed", "conclusion": "failure"},
    {"id": 13, "name": "flake check (x86_64-linux / scripts-1)", "status": "completed", "conclusion": "success"},
    {"id": 14, "name": "flake check (x86_64-linux / scripts-2)", "status": "completed", "conclusion": "success"},
    {"id": 15, "name": "閉包の脆弱性スキャン", "status": "completed", "conclusion": "success"}
  ]
}
EOF
FAKE_GH_RESPONSE="${rerun_ng_json}" run_plan "${work}/p3.out" "${work}/p3.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"
assert_run_heavy "親の CheckRun が古い success → 最新 failure なら run_heavy=true" "true" "${work}/p3.out" "${work}/p3.err"

# 4 シャードのうち 1 つでも skipped / cancelled / failure / in_progress / 欠損 なら true
for bad_case in "skipped" "cancelled" "failure"; do
  bad_json="${work}/checks-${bad_case}.json"
  cat >"${bad_json}" <<EOF
{
  "check_runs": [
    {"id": 10, "name": "flake check (eval all-systems)", "status": "completed", "conclusion": "success"},
    {"id": 11, "name": "flake check (x86_64-linux / home-state)", "status": "completed", "conclusion": "success"},
    {"id": 12, "name": "flake check (x86_64-linux / pkgs)", "status": "completed", "conclusion": "success"},
    {"id": 13, "name": "flake check (x86_64-linux / scripts-1)", "status": "completed", "conclusion": "${bad_case}"},
    {"id": 14, "name": "flake check (x86_64-linux / scripts-2)", "status": "completed", "conclusion": "success"},
    {"id": 15, "name": "閉包の脆弱性スキャン", "status": "completed", "conclusion": "success"}
  ]
}
EOF
  FAKE_GH_RESPONSE="${bad_json}" run_plan "${work}/p-bad-${bad_case}.out" "${work}/p-bad-${bad_case}.err" \
    --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"
  assert_run_heavy "親の 1 シャードが ${bad_case} なら run_heavy=true" "true" "${work}/p-bad-${bad_case}.out" "${work}/p-bad-${bad_case}.err"
done

inprog_json="${work}/checks-inprog.json"
cat >"${inprog_json}" <<'EOF'
{
  "check_runs": [
    {"id": 10, "name": "flake check (eval all-systems)", "status": "completed", "conclusion": "success"},
    {"id": 11, "name": "flake check (x86_64-linux / home-state)", "status": "completed", "conclusion": "success"},
    {"id": 12, "name": "flake check (x86_64-linux / pkgs)", "status": "completed", "conclusion": "success"},
    {"id": 13, "name": "flake check (x86_64-linux / scripts-1)", "status": "completed", "conclusion": "success"},
    {"id": 14, "name": "flake check (x86_64-linux / scripts-2)", "status": "in_progress", "conclusion": null},
    {"id": 15, "name": "閉包の脆弱性スキャン", "status": "completed", "conclusion": "success"}
  ]
}
EOF
FAKE_GH_RESPONSE="${inprog_json}" run_plan "${work}/p-inprog.out" "${work}/p-inprog.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"
assert_run_heavy "親の 1 シャードが in_progress なら run_heavy=true" "true" "${work}/p-inprog.out" "${work}/p-inprog.err"

missing_json="${work}/checks-missing.json"
cat >"${missing_json}" <<'EOF'
{
  "check_runs": [
    {"id": 10, "name": "flake check (eval all-systems)", "status": "completed", "conclusion": "success"},
    {"id": 11, "name": "flake check (x86_64-linux / home-state)", "status": "completed", "conclusion": "success"},
    {"id": 12, "name": "flake check (x86_64-linux / pkgs)", "status": "completed", "conclusion": "success"},
    {"id": 13, "name": "flake check (x86_64-linux / scripts-1)", "status": "completed", "conclusion": "success"},
    {"id": 15, "name": "閉包の脆弱性スキャン", "status": "completed", "conclusion": "success"}
  ]
}
EOF
FAKE_GH_RESPONSE="${missing_json}" run_plan "${work}/p-miss.out" "${work}/p-miss.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"
assert_run_heavy "親の 4 シャードのうち 1 つ欠損なら run_heavy=true" "true" "${work}/p-miss.out" "${work}/p-miss.err"

legacy_only_json="${work}/checks-legacy-only.json"
cat >"${legacy_only_json}" <<'EOF'
{
  "check_runs": [
    {"id": 10, "name": "flake check (eval all-systems)", "status": "completed", "conclusion": "success"},
    {"id": 11, "name": "flake check (x86_64-linux)", "status": "completed", "conclusion": "success"},
    {"id": 12, "name": "閉包の脆弱性スキャン", "status": "completed", "conclusion": "success"}
  ]
}
EOF
FAKE_GH_RESPONSE="${legacy_only_json}" run_plan "${work}/p-legacy.out" "${work}/p-legacy.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"
assert_run_heavy "親が旧単一 CheckRun 名のみの場合は安全側で run_heavy=true" "true" "${work}/p-legacy.out" "${work}/p-legacy.err"

# gh api 失敗 / 不正 JSON / GH_REPO 空 でも exit 0 で安全側 true
if FAKE_GH_EXIT=1 run_plan "${work}/p-apierr.out" "${work}/p-apierr.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"; then
  assert_run_heavy "gh api 失敗時は exit 0 で安全側 run_heavy=true" "true" "${work}/p-apierr.out" "${work}/p-apierr.err"
else
  ng "gh api 失敗時は exit 0 であるべき" "$(cat "${work}/p-apierr.err")"
fi

printf 'not-json\n' >"${work}/bad.json"
if FAKE_GH_RESPONSE="${work}/bad.json" run_plan "${work}/p-badjson.out" "${work}/p-badjson.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo "owner/demo"; then
  assert_run_heavy "不正 JSON 時は exit 0 で安全側 run_heavy=true" "true" "${work}/p-badjson.out" "${work}/p-badjson.err"
else
  ng "不正 JSON 時は exit 0 であるべき" "$(cat "${work}/p-badjson.err")"
fi

FAKE_GH_RESPONSE="${all_pass_json}" run_plan "${work}/p-norepo.out" "${work}/p-norepo.err" \
  --repo "${r_push}" --event push --before "${base_sha}" --gh-repo ""
assert_run_heavy "GH_REPO 空は安全側で run_heavy=true" "true" "${work}/p-norepo.out" "${work}/p-norepo.err"

# before がオールゼロ / 未指定 / 存在しない SHA
FAKE_GH_RESPONSE="${all_pass_json}" run_plan "${work}/p-zero.out" "${work}/p-zero.err" \
  --repo "${r_push}" --event push --before "0000000000000000000000000000000000000000" --gh-repo "owner/demo"
assert_run_heavy "before オールゼロは run_heavy=true" "true" "${work}/p-zero.out" "${work}/p-zero.err"

FAKE_GH_RESPONSE="${all_pass_json}" run_plan "${work}/p-nosha.out" "${work}/p-nosha.err" \
  --repo "${r_push}" --event push --before "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef" --gh-repo "owner/demo"
assert_run_heavy "before が履歴に無い SHA は run_heavy=true" "true" "${work}/p-nosha.out" "${work}/p-nosha.err"

# before が HEAD の祖先でない (別ブランチの commit)
git -C "${r_push}" checkout -b side "${base_sha}" >/dev/null 2>&1
printf 'side\n' >"${r_push}/side.txt"
git -C "${r_push}" add side.txt
git -C "${r_push}" commit -m "side" >/dev/null 2>&1
side_sha=$(git -C "${r_push}" rev-parse HEAD)
git -C "${r_push}" checkout main >/dev/null 2>&1

FAKE_GH_RESPONSE="${all_pass_json}" run_plan "${work}/p-nonanc.out" "${work}/p-nonanc.err" \
  --repo "${r_push}" --event push --before "${side_sha}" --gh-repo "owner/demo"
assert_run_heavy "before が HEAD の祖先でないときは run_heavy=true" "true" "${work}/p-nonanc.out" "${work}/p-nonanc.err"

# empty commit (変更ファイル 0 件) は安全側で true
head_before_empty=$(git -C "${r_push}" rev-parse HEAD)
git -C "${r_push}" commit --allow-empty -m "empty" >/dev/null 2>&1
FAKE_GH_RESPONSE="${all_pass_json}" run_plan "${work}/p-empty.out" "${work}/p-empty.err" \
  --repo "${r_push}" --event push --before "${head_before_empty}" --gh-repo "owner/demo"
assert_run_heavy "差分が空 (empty commit) は安全側で run_heavy=true" "true" "${work}/p-empty.out" "${work}/p-empty.err"

# 版上げ 3 ファイルに加えて通常ファイル変更があると true
head_before_mix=$(git -C "${r_push}" rev-parse HEAD)
printf '1.0.2\n' >"${r_push}/VERSION"
printf 'code\n' >>"${r_push}/app.txt"
git -C "${r_push}" add VERSION app.txt
git -C "${r_push}" commit -m "mixed" >/dev/null 2>&1
FAKE_GH_RESPONSE="${all_pass_json}" run_plan "${work}/p-mix.out" "${work}/p-mix.err" \
  --repo "${r_push}" --event push --before "${head_before_mix}" --gh-repo "owner/demo"
assert_run_heavy "版上げ 3 ファイル以外の変更が混在すると run_heavy=true" "true" "${work}/p-mix.out" "${work}/p-mix.err"

echo
printf '結果: %d passed, %d failed\n' "${pass}" "${fail}"
((fail == 0))
