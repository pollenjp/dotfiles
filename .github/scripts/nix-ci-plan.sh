#!/usr/bin/env bash
# shellcheck shell=bash
#
# .github/workflows/nix.yml の重いチェック (eval-all-systems / check 4 シャード / closure-scan) を
# 実行すべきかを判定し、GITHUB_OUTPUT (指定時) と stdout へ run_heavy・reason を出力する。
#
#   nix-ci-plan.sh [--repo <dir>] [--event <name>] [--base-ref <ref>]
#                  [--labels-json <json>] [--before <sha>]
#                  [--gh-repo <owner/repo>] [--github-output <file>]
#
# 判定ルール (迷った場合・API 失敗時は fail-closed で run_heavy=true):
#   - workflow_dispatch: 常に run_heavy=true
#   - pull_request:
#       - ci:full ラベルが付いている → run_heavy=true
#       - nix/flake.lock に変更がある → run_heavy=true
#       - 上記以外 → run_heavy=false (PR 軽量ゲートのみ)
#   - push:
#       - before が有効な HEAD の祖先であり、before..HEAD の変更ファイルが空でなくすべて
#         版上げ 3 ファイル (VERSION・nix/lib/version.nix・CHANGELOG.md) のみ、かつ
#         before commit で重い 6 CheckRun の最新 CheckRun がすべて completed/success
#         → run_heavy=false (版上げ PR merge 後の二重実行を省略)
#       - 上記以外 → run_heavy=true
#   - その他のイベント → run_heavy=true

set -eu -o pipefail

repo="."
event="${GITHUB_EVENT_NAME:-}"
base_ref="${GITHUB_BASE_REF:-}"
labels_json="${PR_LABELS_JSON:-}"
before_sha="${GITHUB_EVENT_BEFORE:-}"
gh_repo="${GH_REPO:-}"
github_output="${GITHUB_OUTPUT:-}"

while (($# > 0)); do
  case $1 in
    --repo)
      repo=${2:-}
      shift 2
      ;;
    --event)
      event=${2:-}
      shift 2
      ;;
    --base-ref)
      base_ref=${2:-}
      shift 2
      ;;
    --labels-json)
      labels_json=${2:-}
      shift 2
      ;;
    --before)
      before_sha=${2:-}
      shift 2
      ;;
    --gh-repo)
      gh_repo=${2:-}
      shift 2
      ;;
    --github-output)
      github_output=${2:-}
      shift 2
      ;;
    -h | --help)
      sed -n '4,24p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "知らないオプション: $1" >&2
      exit 2
      ;;
  esac
done

HEAVY_CHECK_NAMES=(
  # dotfiles-ref.LINT.IfChange(nix-heavy-check-eval)
  "flake check (eval all-systems)"
  # dotfiles-ref.LINT.ThenChange(.github/workflows/nix.yml:nix-heavy-check-eval)
  # dotfiles-ref.LINT.IfChange(nix-heavy-check-linux)
  "flake check (x86_64-linux / home-state)"
  "flake check (x86_64-linux / pkgs)"
  "flake check (x86_64-linux / scripts-1)"
  "flake check (x86_64-linux / scripts-2)"
  # dotfiles-ref.LINT.ThenChange(.github/workflows/nix.yml:nix-heavy-check-linux, .github/scripts/nix-check-shard.sh:nix-check-shards)
  # dotfiles-ref.LINT.IfChange(nix-heavy-check-closure)
  "閉包の脆弱性スキャン"
  # dotfiles-ref.LINT.ThenChange(.github/workflows/nix.yml:nix-heavy-check-closure)
)

# dotfiles-ref.LINT.IfChange(bump-pr-patterns)
BUMP_ONLY_FILES=(
  "VERSION"
  "nix/lib/version.nix"
  "CHANGELOG.md"
)
# dotfiles-ref.LINT.ThenChange(.pjp/mq.toml:bump-pr-patterns)

emit_plan() {
  local run_heavy=$1
  local reason=$2
  printf 'run_heavy=%s\n' "${run_heavy}"
  printf 'reason=%s\n' "${reason}"
  if [[ -n ${github_output} ]]; then
    {
      printf 'run_heavy=%s\n' "${run_heavy}"
      printf 'reason=%s\n' "${reason}"
    } >>"${github_output}"
  fi
}

is_bump_only_file() {
  local path=$1
  local allowed
  for allowed in "${BUMP_ONLY_FILES[@]}"; do
    if [[ ${path} == "${allowed}" ]]; then
      return 0
    fi
  done
  return 1
}

has_ci_full_label() {
  local raw=$1
  [[ -n ${raw} && ${raw} != "null" ]] || return 1
  local hit
  hit=$(jq -r 'if type == "array" then (any(.[]; . == "ci:full")) else false end' <<<"${raw}" 2>/dev/null || printf 'false')
  [[ ${hit} == "true" ]]
}

parent_heavy_checks_succeeded() {
  local commit_sha=$1
  if [[ -z ${gh_repo} ]]; then
    echo "::warning::GH_REPO が空のため直前親の重いチェック通過を確認できません (安全側でフル実行)" >&2
    return 1
  fi
  if ! command -v gh >/dev/null 2>&1; then
    echo "::warning::gh が見つからないため直前親の重いチェック通過を確認できません (安全側でフル実行)" >&2
    return 1
  fi

  local api_json
  if ! api_json=$(gh api --paginate "repos/${gh_repo}/commits/${commit_sha}/check-runs?per_page=100" </dev/null 2>/dev/null); then
    echo "::warning::check-runs API の取得に失敗しました (${commit_sha}。安全側でフル実行)" >&2
    return 1
  fi

  local all_runs
  if ! all_runs=$(jq -s '[.[].check_runs // [] | .[]]' <<<"${api_json}" 2>/dev/null); then
    echo "::warning::check-runs API の JSON 解釈に失敗しました (${commit_sha}。安全側でフル実行)" >&2
    return 1
  fi

  local check_name conclusion
  for check_name in "${HEAVY_CHECK_NAMES[@]}"; do
    # 同じ name の CheckRun が複数ある場合は最新 (id 最大) の status/conclusion を見る。
    # skipped / neutral / cancelled / failure / 未完了はすべて NG (success のみ許可)。
    conclusion=$(jq -r --arg name "${check_name}" '
      [ .[] | select(.name == $name) ]
      | sort_by(.id // 0)
      | last
      | if . == null then "missing"
        elif .status != "completed" then ("status:" + (.status // "unknown"))
        else (.conclusion // "null")
        end
    ' <<<"${all_runs}" 2>/dev/null || printf 'error')
    if [[ ${conclusion} != "success" ]]; then
      echo "直前親 ${commit_sha} の '${check_name}' が success ではない (${conclusion}) ためフル実行します。" >&2
      return 1
    fi
  done
  return 0
}

decide_pull_request() {
  if has_ci_full_label "${labels_json}"; then
    emit_plan "true" "PR に ci:full ラベルが付いているためフル実行"
    return 0
  fi

  if [[ -z ${base_ref} ]]; then
    emit_plan "true" "GITHUB_BASE_REF が空のため安全側でフル実行"
    return 0
  fi

  local compare_ref=""
  if git -C "${repo}" rev-parse --verify --quiet "origin/${base_ref}^{commit}" >/dev/null; then
    compare_ref="origin/${base_ref}"
  elif git -C "${repo}" rev-parse --verify --quiet "${base_ref}^{commit}" >/dev/null; then
    compare_ref="${base_ref}"
  else
    emit_plan "true" "base ref (${base_ref}) を解決できないため安全側でフル実行"
    return 0
  fi

  local rc=0
  git -C "${repo}" diff --quiet "${compare_ref}...HEAD" -- nix/flake.lock || rc=$?
  if ((rc == 1)); then
    emit_plan "true" "PR で nix/flake.lock が変更されているためフル実行"
    return 0
  elif ((rc != 0)); then
    emit_plan "true" "nix/flake.lock の差分確認に失敗したため安全側でフル実行"
    return 0
  fi

  emit_plan "false" "通常 PR のため軽量ゲートのみ実行 (重いチェックは main 事後チェック)"
}

decide_push() {
  if [[ -z ${before_sha} || ${before_sha} == "0000000000000000000000000000000000000000" ]]; then
    emit_plan "true" "before commit が無いためフル実行"
    return 0
  fi

  if ! git -C "${repo}" rev-parse --verify --quiet "${before_sha}^{commit}" >/dev/null; then
    emit_plan "true" "before commit (${before_sha}) が履歴に無いため安全側でフル実行"
    return 0
  fi

  if ! git -C "${repo}" merge-base --is-ancestor "${before_sha}" HEAD; then
    emit_plan "true" "before commit (${before_sha}) が HEAD の祖先でないため安全側でフル実行"
    return 0
  fi

  local changed_output
  if ! changed_output=$(git -C "${repo}" diff --name-only "${before_sha}" HEAD); then
    emit_plan "true" "before..HEAD の差分取得に失敗したため安全側でフル実行"
    return 0
  fi

  local files=()
  local line
  while IFS= read -r line; do
    [[ -n ${line} ]] && files+=("${line}")
  done <<<"${changed_output}"

  if ((${#files[@]} == 0)); then
    emit_plan "true" "before..HEAD に変更ファイルが無いため安全側でフル実行"
    return 0
  fi

  local f
  for f in "${files[@]}"; do
    if ! is_bump_only_file "${f}"; then
      emit_plan "true" "版上げ 3 ファイル以外の変更 (${f}) があるためフル実行"
      return 0
    fi
  done

  if parent_heavy_checks_succeeded "${before_sha}"; then
    emit_plan "false" "版上げ 3 ファイルのみの変更かつ直前親 (${before_sha:0:7}) の重いチェック通過済みのため省略"
    return 0
  fi

  emit_plan "true" "版上げ 3 ファイルのみだが直前親 (${before_sha:0:7}) の重いチェック通過を確認できないためフル実行"
}

case ${event} in
  workflow_dispatch)
    emit_plan "true" "workflow_dispatch のためフル実行"
    ;;
  pull_request)
    decide_pull_request
    ;;
  push)
    decide_push
    ;;
  *)
    emit_plan "true" "未対応イベント (${event:-empty}) のため安全側でフル実行"
    ;;
esac
