#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/flake.nix の checks.<system> 全属性を動的取得し、4 シャード (home-state / pkgs /
# scripts-1 / scripts-2) へ排他・網羅分割して検証・一覧出力・一括 nix build を行う。
#
#   nix-check-shard.sh <list|verify|run> [options]
#
# サブコマンド:
#   list    指定シャードの check 属性名 (または installable) を 1 行 1 件で出力する
#   verify  4 シャード分割の排他性・網羅性・非空・均等性を検証して件数サマリを出力する
#   run     事前 verify を行った上で、指定シャードの全 check を 1 回の nix build でビルドする
#
# オプション:
#   --shard <name>                対象シャード (home-state | pkgs | scripts-1 | scripts-2)
#   --repo <dir>                  リポジトリ root のパス (既定: .)
#   --system <sys>                対象 system (既定: x86_64-linux)
#   --attrs-file <file>           nix eval の代わりに属性一覧 (JSON 配列または 1 行 1 属性) を読む
#   --format <attrs|installables> list の出力形式 (既定: attrs)
#   --dry-run                     run で nix build を実行せず予定コマンドを出力する
#   -h, --help                    使い方を表示する

set -eu -o pipefail

# dotfiles-ref.LINT.IfChange(nix-check-shards)
SHARD_NAMES=(
  "home-state"
  "pkgs"
  "scripts-1"
  "scripts-2"
)
# dotfiles-ref.LINT.ThenChange(.github/workflows/nix.yml:nix-heavy-check-linux, .github/scripts/nix-ci-plan.sh:nix-heavy-check-linux)

usage() {
  sed -n '4,21p' "$0" | sed 's/^# \{0,1\}//'
}

subcmd=""
target_shard=""
repo_dir="."
target_system="x86_64-linux"
attrs_file=""
out_format="attrs"
dry_run=0

if (($# == 0)); then
  usage >&2
  exit 2
fi

case $1 in
  -h | --help)
    usage
    exit 0
    ;;
  list | verify | run)
    subcmd=$1
    shift
    ;;
  *)
    echo "知らないサブコマンド: $1" >&2
    usage >&2
    exit 2
    ;;
esac

while (($# > 0)); do
  case $1 in
    --shard)
      if (($# < 2)) || [[ -z ${2:-} ]]; then
        echo "--shard にはシャード名が要ります" >&2
        exit 2
      fi
      target_shard=$2
      shift 2
      ;;
    --repo)
      if (($# < 2)) || [[ -z ${2:-} ]]; then
        echo "--repo にはパスが要ります" >&2
        exit 2
      fi
      repo_dir=$2
      shift 2
      ;;
    --system)
      if (($# < 2)) || [[ -z ${2:-} ]]; then
        echo "--system には system 名が要ります" >&2
        exit 2
      fi
      target_system=$2
      shift 2
      ;;
    --attrs-file)
      if (($# < 2)) || [[ -z ${2:-} ]]; then
        echo "--attrs-file にはファイルパスが要ります" >&2
        exit 2
      fi
      attrs_file=$2
      shift 2
      ;;
    --format)
      if (($# < 2)) || [[ -z ${2:-} ]]; then
        echo "--format には attrs または installables が要ります" >&2
        exit 2
      fi
      out_format=$2
      shift 2
      ;;
    --dry-run)
      dry_run=1
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      echo "知らないオプション: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

is_valid_shard() {
  local candidate=$1
  local s
  for s in "${SHARD_NAMES[@]}"; do
    if [[ ${candidate} == "${s}" ]]; then
      return 0
    fi
  done
  return 1
}

case ${out_format} in
  attrs | installables) ;;
  *)
    echo "不正な --format: ${out_format} (attrs または installables)" >&2
    exit 2
    ;;
esac

if [[ ${subcmd} == "list" || ${subcmd} == "run" ]]; then
  if [[ -z ${target_shard} ]]; then
    echo "${subcmd} には --shard <home-state|pkgs|scripts-1|scripts-2> が必要です" >&2
    exit 2
  fi
  if ! is_valid_shard "${target_shard}"; then
    echo "未知のシャード名: ${target_shard} (有効値: ${SHARD_NAMES[*]})" >&2
    exit 2
  fi
elif [[ -n ${target_shard} ]] && ! is_valid_shard "${target_shard}"; then
  echo "未知のシャード名: ${target_shard} (有効値: ${SHARD_NAMES[*]})" >&2
  exit 2
fi

if [[ ! -d ${repo_dir} ]]; then
  echo "リポジトリディレクトリが見つかりません: ${repo_dir}" >&2
  exit 1
fi

ALL_ATTRS=()
SHARD_HOME_STATE=()
SHARD_PKGS=()
SHARD_SCRIPTS_1=()
SHARD_SCRIPTS_2=()

load_all_attrs() {
  local raw_json=""
  local parsed=""
  if [[ -n ${attrs_file} ]]; then
    if [[ ! -f ${attrs_file} ]]; then
      echo "属性ファイルが見つかりません: ${attrs_file}" >&2
      return 1
    fi
    local first_char=""
    first_char=$(awk 'match($0, /[^[:space:]]/) { print substr($0, RSTART, 1); exit }' "${attrs_file}") || return 1
    if [[ ${first_char} == "[" || ${first_char} == "{" ]]; then
      if ! jq -e 'type == "array" and all(.[]; type == "string")' "${attrs_file}" >/dev/null 2>&1; then
        echo "属性ファイルの JSON 配列解釈に失敗しました: ${attrs_file}" >&2
        return 1
      fi
      parsed=$(jq -r '.[]' "${attrs_file}") || return 1
    else
      parsed=$(cat "${attrs_file}") || return 1
    fi
  else
    if ! command -v nix >/dev/null 2>&1; then
      echo "nix が PATH に見つかりません" >&2
      return 1
    fi
    if ! raw_json=$(nix eval --json "${repo_dir}/nix#checks.${target_system}" --apply builtins.attrNames </dev/null); then
      echo "checks.${target_system} の属性一覧取得に失敗しました" >&2
      return 1
    fi
    if ! jq -e 'type == "array" and all(.[]; type == "string")' >/dev/null 2>&1 <<<"${raw_json}"; then
      echo "checks.${target_system} の JSON 解釈に失敗しました" >&2
      return 1
    fi
    parsed=$(jq -r '.[]' <<<"${raw_json}") || return 1
  fi

  local sorted_lines
  sorted_lines=$(LC_ALL=C sort -u <<<"${parsed}") || return 1

  ALL_ATTRS=()
  local line
  while IFS= read -r line; do
    [[ -n ${line} ]] && ALL_ATTRS+=("${line}")
  done <<<"${sorted_lines}"

  if ((${#ALL_ATTRS[@]} == 0)); then
    echo "checks.${target_system} の属性が 0 件です (安全側で失敗)" >&2
    return 1
  fi
  return 0
}

partition_attrs() {
  SHARD_HOME_STATE=()
  SHARD_PKGS=()
  SHARD_SCRIPTS_1=()
  SHARD_SCRIPTS_2=()

  local scripts_pool=()
  local attr stem
  for attr in "${ALL_ATTRS[@]}"; do
    if [[ ${attr} == home-* || ${attr} == *-state || ${attr} == "groups-doc" || -f "${repo_dir}/nix/tests/${attr}.nix" ]]; then
      SHARD_HOME_STATE+=("${attr}")
    elif [[ ${attr} == *-unittest || ${attr} == *-lint ]]; then
      SHARD_PKGS+=("${attr}")
    elif [[ ${attr} == *-test ]] && {
      stem=${attr%-test}
      [[ -f "${repo_dir}/nix/tests/${stem}.test.sh" || -f "${repo_dir}/nix/tests/${stem}.test.mjs" ]]
    }; then
      scripts_pool+=("${attr}")
    else
      SHARD_PKGS+=("${attr}")
    fi
  done

  local idx=0
  for attr in ${scripts_pool[@]+"${scripts_pool[@]}"}; do
    if ((idx % 2 == 0)); then
      SHARD_SCRIPTS_1+=("${attr}")
    else
      SHARD_SCRIPTS_2+=("${attr}")
    fi
    idx=$((idx + 1))
  done
}

verify_partition() {
  local n_all=${#ALL_ATTRS[@]}
  local n_home=${#SHARD_HOME_STATE[@]}
  local n_pkgs=${#SHARD_PKGS[@]}
  local n_s1=${#SHARD_SCRIPTS_1[@]}
  local n_s2=${#SHARD_SCRIPTS_2[@]}
  local n_sum=$((n_home + n_pkgs + n_s1 + n_s2))

  if ((n_sum != n_all)); then
    echo "シャード合計 (${n_sum}) が全属性数 (${n_all}) と一致しません" >&2
    return 1
  fi

  local combined=""
  local attr
  for attr in \
    ${SHARD_HOME_STATE[@]+"${SHARD_HOME_STATE[@]}"} \
    ${SHARD_PKGS[@]+"${SHARD_PKGS[@]}"} \
    ${SHARD_SCRIPTS_1[@]+"${SHARD_SCRIPTS_1[@]}"} \
    ${SHARD_SCRIPTS_2[@]+"${SHARD_SCRIPTS_2[@]}"}; do
    combined+="${attr}"$'\n'
  done

  local expected=""
  for attr in "${ALL_ATTRS[@]}"; do
    expected+="${attr}"$'\n'
  done

  local sorted_combined uniq_combined
  sorted_combined=$(LC_ALL=C sort <<<"${combined%$'\n'}")
  uniq_combined=$(LC_ALL=C sort -u <<<"${combined%$'\n'}")

  if [[ ${sorted_combined} != "${uniq_combined}" ]]; then
    echo "シャード間に重複した属性があります" >&2
    return 1
  fi
  if [[ "${uniq_combined}"$'\n' != "${expected}" ]]; then
    echo "4 シャードの和集合が全属性集合と一致しません (漏れあり)" >&2
    return 1
  fi

  if ((n_home == 0 || n_pkgs == 0 || n_s1 == 0 || n_s2 == 0)); then
    echo "空のシャードがあります: home-state=${n_home}, pkgs=${n_pkgs}, scripts-1=${n_s1}, scripts-2=${n_s2}" >&2
    return 1
  fi

  local diff_scripts=$((n_s1 > n_s2 ? n_s1 - n_s2 : n_s2 - n_s1))
  if ((diff_scripts > 1)); then
    echo "scripts-1 (${n_s1}) と scripts-2 (${n_s2}) の件数差が 1 を超えています" >&2
    return 1
  fi

  return 0
}

get_shard_attrs() {
  local s=$1
  SHARD_SELECTED=()
  case ${s} in
    home-state)
      SHARD_SELECTED=(${SHARD_HOME_STATE[@]+"${SHARD_HOME_STATE[@]}"})
      ;;
    pkgs)
      SHARD_SELECTED=(${SHARD_PKGS[@]+"${SHARD_PKGS[@]}"})
      ;;
    scripts-1)
      SHARD_SELECTED=(${SHARD_SCRIPTS_1[@]+"${SHARD_SCRIPTS_1[@]}"})
      ;;
    scripts-2)
      SHARD_SELECTED=(${SHARD_SCRIPTS_2[@]+"${SHARD_SCRIPTS_2[@]}"})
      ;;
  esac
}

load_all_attrs
partition_attrs

case ${subcmd} in
  verify)
    verify_partition
    printf 'total=%d home-state=%d pkgs=%d scripts-1=%d scripts-2=%d\n' \
      "${#ALL_ATTRS[@]}" \
      "${#SHARD_HOME_STATE[@]}" \
      "${#SHARD_PKGS[@]}" \
      "${#SHARD_SCRIPTS_1[@]}" \
      "${#SHARD_SCRIPTS_2[@]}"
    ;;
  list)
    get_shard_attrs "${target_shard}"
    for attr in ${SHARD_SELECTED[@]+"${SHARD_SELECTED[@]}"}; do
      if [[ ${out_format} == "installables" ]]; then
        printf '%s/nix#checks.%s.%s\n' "${repo_dir}" "${target_system}" "${attr}"
      else
        printf '%s\n' "${attr}"
      fi
    done
    ;;
  run)
    verify_partition
    get_shard_attrs "${target_shard}"
    installables=()
    for attr in "${SHARD_SELECTED[@]}"; do
      installables+=("${repo_dir}/nix#checks.${target_system}.${attr}")
    done
    printf '==> shard %s (%d/%d checks)\n' "${target_shard}" "${#installables[@]}" "${#ALL_ATTRS[@]}" >&2
    if ((dry_run == 1)); then
      printf 'nix build --no-link --print-build-logs --keep-going'
      printf ' %q' "${installables[@]}"
      printf '\n'
      exit 0
    fi
    nix build --no-link --print-build-logs --keep-going "${installables[@]}" </dev/null
    ;;
esac
