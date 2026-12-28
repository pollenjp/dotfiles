#!/usr/bin/env bash
# shellcheck shell=bash
#
# .github/scripts/bin-release-publish.sh (pjp-tools・agent-selector・pjp-ghq-pull)・.github/scripts/win-runner-publish.sh・
# .github/scripts/win-tofu-provider-publish.sh の振る舞いを、偽の gh と仮の dist ファイルで確かめる。
#
#   bash nix/tests/release-publish.test.sh [<repo root のパス>]
#
# flake (nix/) の外にある .github/scripts/ を読むため nix/flake.nix の checks には載せず、
# CI の .github/workflows/nix.yml (lint ジョブ) が checkout の上で流す。使うのは bash・jq・coreutils・grep だけ。
#
# ## 確かめること
#
#   bin-release-publish.sh (pjp-tools・agent-selector・pjp-ghq-pull)・win-runner-publish.sh・win-tofu-provider-publish.sh について:
#   - 引数・環境変数: 必須引数が欠ける・--key が 40 桁 16 進でない・GH_REPO が無い・未知の --id のときは gh を呼ばずに exit 2
#   - --state: Release が無いと none、draft なら draft、公開済みなら published を出して exit 0。別のエラーは exit 1
#   - --dry-run: 何も書かず (POST・create・delete を呼ばず)、none では公開時点の main の HEAD を親にする旨とビルド元 commit・asset 名を出し、
#     draft・published の案内と古い Release の削除予定を出す
#   - 通常公開 (--publish, none, main == commit): refs/heads/main の HEAD とその tree で Release 用の commit を作り、
#     commit message と Release notes にビルド元 commit を残して gh release create する
#   - main 先行時の追従 (--publish, none, main != commit): ビルド元 commit でなく公開時点の refs/heads/main の HEAD の tree と親で
#     Release 用の commit を作り、message と notes にはビルド元 commit を残す
#   - 公開直前の main 更新による 403 リトライ回復:
#     - 1 回目の gh release create が HTTP 403 で落ち、refs/heads/main が進み release_state が none のとき、新しい main HEAD で作り直して成功する
#     - 途中で draft が残ったときは gh release delete --yes で掃除してから新しい main HEAD で作り直して成功する
#     - リトライ確認時にすでに published になっていたときは、公開済み asset の sha256 が合えば作り直さず成功する
#     - 最大 3 回のリトライ (4 回目の create) で成功する
#   - リトライしない / 上限超過での失敗:
#     - 3 回リトライしても 403 が続く (4 回連続競合 403) ときは exit 1 で止まり、それ以上 create しない
#     - main が動いていない 403 (非競合) のときはリトライせず 1 回で exit 1
#     - 403 以外のエラー (HTTP 500) のときは main が動いていてもリトライせず 1 回で exit 1
#   - publish:published: 公開済み asset と .sha256 が合えば作らず exit 0、合わなければ ::error:: を出して exit 1
#   - publish:draft: 既存の draft を消してから最新の main HEAD で作り直して exit 0
#   - 古い Release の削除: 対象 prefix のうち 30 日より古く新しい方から 20 本に入らないものだけを --cleanup-tag --yes で消し、
#     20 本以内・30 日以内・今の key の tag・別 prefix の tag は残す

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
repo_root=${1:-$(cd -- "${here}/../.." &>/dev/null && pwd -P)}
work=$(mktemp -d "${TMPDIR:-/tmp}/release-publish-test.XXXXXX")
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
for cmd in bash env jq grep sed sort tr cat head tail mktemp rm dirname basename cp mkdir date sha256sum; do
  if ! cmd_path=$(command -v "${cmd}"); then
    echo "見つからない: ${cmd}" >&2
    exit 1
  fi
  ln -s "${cmd_path}" "${sys_bin}/${cmd}"
done

# 偽の gh (shebang は $BASH。サンドボックスに /usr/bin/env が無くても動く)
fake_bin=${work}/fake-bin
mkdir -p "${fake_bin}"
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
set -eu -o pipefail

printf '%s\n' "$*" >>"${FAKE_GH_LOG}"

next_seq() {
  local seq_file=$1 idx_file=$2 idx=0 total line
  mapfile -t lines <"${seq_file}"
  total=${#lines[@]}
  if [[ -f ${idx_file} ]]; then
    idx=$(<"${idx_file}")
  fi
  if ((idx >= total)); then
    line=${lines[$((total - 1))]}
  else
    line=${lines[${idx}]}
  fi
  printf '%s\n' "$((idx + 1))" >"${idx_file}"
  printf '%s\n' "${line}"
}

sub=${1:-}
shift || true

case ${sub} in
  api)
    method=GET
    endpoint=
    jq_expr=
    fields=()
    while (($# > 0)); do
      case $1 in
        --method | -X)
          method=$2
          shift 2
          ;;
        --jq | -q)
          jq_expr=$2
          shift 2
          ;;
        -f | -F)
          fields+=("$2")
          shift 2
          ;;
        *)
          if [[ -z ${endpoint} ]]; then
            endpoint=$1
          fi
          shift
          ;;
      esac
    done

    case ${method}:${endpoint} in
      GET:repos/*/git/ref/heads/main)
        sha=$(next_seq "${FAKE_GH_STATE}/ref_seq" "${FAKE_GH_STATE}/ref_idx")
        if [[ ${sha} == ERROR ]]; then
          echo "HTTP 500: ref lookup failed" >&2
          exit 1
        fi
        json=$(jq -n --arg sha "${sha}" '{ref: "refs/heads/main", object: {type: "commit", sha: $sha}}')
        if [[ -n ${jq_expr} ]]; then
          jq -r "${jq_expr}" <<<"${json}"
        else
          printf '%s\n' "${json}"
        fi
        ;;
      GET:repos/*/git/commits/*)
        req_sha=${endpoint##*/}
        tree_sha=
        while read -r c_sha t_sha; do
          if [[ ${c_sha} == "${req_sha}" ]]; then
            tree_sha=${t_sha}
            break
          fi
        done <"${FAKE_GH_STATE}/trees"
        if [[ -z ${tree_sha} ]]; then
          echo "HTTP 404: commit not found: ${req_sha}" >&2
          exit 1
        fi
        json=$(jq -n --arg sha "${req_sha}" --arg tree "${tree_sha}" '{sha: $sha, tree: {sha: $tree}}')
        if [[ -n ${jq_expr} ]]; then
          jq -r "${jq_expr}" <<<"${json}"
        else
          printf '%s\n' "${json}"
        fi
        ;;
      POST:repos/*/git/commits)
        post_idx=0
        if [[ -f ${FAKE_GH_STATE}/post_idx ]]; then
          post_idx=$(<"${FAKE_GH_STATE}/post_idx")
        fi
        post_idx=$((post_idx + 1))
        printf '%s\n' "${post_idx}" >"${FAKE_GH_STATE}/post_idx"
        {
          printf 'call=%d' "${post_idx}"
          for fld in "${fields[@]}"; do
            printf '\t%s' "${fld}"
          done
          printf '\n'
        } >>"${FAKE_GH_STATE}/post_commits.log"
        new_sha=$(printf '%039d%d' 0 "${post_idx}")
        new_sha="9${new_sha:1}"
        json=$(jq -n --arg sha "${new_sha}" '{sha: $sha}')
        if [[ -n ${jq_expr} ]]; then
          jq -r "${jq_expr}" <<<"${json}"
        else
          printf '%s\n' "${json}"
        fi
        ;;
      *)
        echo "偽の gh: 知らない api: ${method} ${endpoint}" >&2
        exit 99
        ;;
    esac
    ;;
  release)
    action=${1:-}
    shift || true
    case ${action} in
      view)
        jq_expr=
        while (($# > 0)); do
          case $1 in
            --jq | -q)
              jq_expr=$2
              shift 2
              ;;
            --json)
              shift 2
              ;;
            *) shift ;;
          esac
        done
        st=$(next_seq "${FAKE_GH_STATE}/view_seq" "${FAKE_GH_STATE}/view_idx")
        case ${st} in
          none)
            echo "release not found" >&2
            exit 1
            ;;
          draft)
            json='{"isDraft":true}'
            if [[ -n ${jq_expr} ]]; then jq -r "${jq_expr}" <<<"${json}"; else printf '%s\n' "${json}"; fi
            ;;
          published)
            json='{"isDraft":false}'
            if [[ -n ${jq_expr} ]]; then jq -r "${jq_expr}" <<<"${json}"; else printf '%s\n' "${json}"; fi
            ;;
          error)
            echo "HTTP 502: Bad Gateway" >&2
            exit 1
            ;;
          *)
            echo "偽の gh: 知らない view 状態: ${st}" >&2
            exit 99
            ;;
        esac
        ;;
      create)
        create_idx=0
        if [[ -f ${FAKE_GH_STATE}/create_idx ]]; then
          create_idx=$(<"${FAKE_GH_STATE}/create_idx")
        fi
        create_idx=$((create_idx + 1))
        printf '%s\n' "${create_idx}" >"${FAKE_GH_STATE}/create_idx"
        args=("$@")
        i=0
        while ((i < ${#args[@]})); do
          if [[ ${args[${i}]} == --notes-file ]] && ((i + 1 < ${#args[@]})); then
            cp "${args[$((i + 1))]}" "${FAKE_GH_STATE}/notes.${create_idx}.md"
            i=$((i + 2))
            continue
          fi
          i=$((i + 1))
        done
        res=$(next_seq "${FAKE_GH_STATE}/create_seq" "${FAKE_GH_STATE}/create_seq_idx")
        case ${res} in
          ok)
            echo "https://github.com/${GH_REPO}/releases/tag/${1}"
            ;;
          403)
            echo "HTTP 403: Resource not accessible by integration (https://api.github.com/repos/${GH_REPO}/releases)" >&2
            exit 1
            ;;
          500)
            echo "HTTP 500: Internal Server Error (https://api.github.com/repos/${GH_REPO}/releases)" >&2
            exit 1
            ;;
          *)
            echo "偽の gh: 知らない create 結果: ${res}" >&2
            exit 99
            ;;
        esac
        ;;
      delete)
        printf '%s\n' "$*" >>"${FAKE_GH_STATE}/deletes.log"
        ;;
      download)
        dl_dir=
        while (($# > 0)); do
          case $1 in
            --dir | -D)
              dl_dir=$2
              shift 2
              ;;
            --pattern | -p)
              shift 2
              ;;
            *) shift ;;
          esac
        done
        cp "${FAKE_GH_STATE}/published_assets/"* "${dl_dir}/"
        ;;
      list)
        jq_expr=
        while (($# > 0)); do
          case $1 in
            --jq | -q)
              jq_expr=$2
              shift 2
              ;;
            --limit | -L | --json)
              shift 2
              ;;
            *) shift ;;
          esac
        done
        if [[ -n ${jq_expr} ]]; then
          jq -r "${jq_expr}" "${FAKE_GH_STATE}/list.json"
        else
          cat "${FAKE_GH_STATE}/list.json"
        fi
        ;;
      *)
        echo "偽の gh: 知らない release action: ${action}" >&2
        exit 99
        ;;
    esac
    ;;
  *)
    echo "偽の gh: 知らない subcommand: ${sub}" >&2
    exit 99
    ;;
esac
EOF
} >"${fake_bin}/gh"
chmod +x "${fake_bin}/gh"

# テスト用固定 SHA
key_hex=1111111111112222222222223333333333334444
short_key=${key_hex:0:12}
build_commit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
head1=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
head2=cccccccccccccccccccccccccccccccccccccccc
head3=dddddddddddddddddddddddddddddddddddddddd
head4=eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee
head5=ffffffffffffffffffffffffffffffffffffffff
tree_build=1000000000000000000000000000000000000000
tree1=2000000000000000000000000000000000000000
tree2=3000000000000000000000000000000000000000
tree3=4000000000000000000000000000000000000000
tree4=5000000000000000000000000000000000000000
tree5=6000000000000000000000000000000000000000

case_seq=0
new_case() {
  local asset_file=$1
  case_seq=$((case_seq + 1))
  cdir=${work}/case-${case_seq}
  mkdir -p "${cdir}/state/published_assets" "${cdir}/dist"
  : >"${cdir}/gh.log"
  : >"${cdir}/state/post_commits.log"
  : >"${cdir}/state/deletes.log"
  cat >"${cdir}/state/trees" <<EOF
${build_commit} ${tree_build}
${head1} ${tree1}
${head2} ${tree2}
${head3} ${tree3}
${head4} ${tree4}
${head5} ${tree5}
EOF
  printf 'none\n' >"${cdir}/state/view_seq"
  printf '%s\n' "${build_commit}" >"${cdir}/state/ref_seq"
  printf 'ok\n' >"${cdir}/state/create_seq"
  printf '[]\n' >"${cdir}/state/list.json"

  # 整合する dist と published_assets を用意
  printf 'dummy-binary-%s\n' "${asset_file}" >"${cdir}/dist/${asset_file}"
  (cd "${cdir}/dist" && sha256sum "${asset_file}" >"${asset_file}.sha256")
  cp "${cdir}/dist/${asset_file}" "${cdir}/dist/${asset_file}.sha256" "${cdir}/state/published_assets/"
}

run_script() {
  local script_path=$1
  shift
  last_rc=0
  PATH="${fake_bin}:${sys_bin}" \
    GH_REPO="example-org/dotfiles" \
    FAKE_GH_LOG="${cdir}/gh.log" \
    FAKE_GH_STATE="${cdir}/state" \
    bash "${script_path}" "$@" >"${cdir}/stdout.txt" 2>"${cdir}/stderr.txt" || last_rc=$?
}

run_suite() {
  local label=$1 script_path=$2 tag_prefix=$3 asset_file=$4 other_prefix=$5
  shift 5
  local -a extra_args=("$@")
  local tag="${tag_prefix}${short_key}"
  local sha_file="${asset_file}.sha256"
  echo "== ${label} =="

  # 1. 引数・環境変数チェック
  new_case "${asset_file}"
  last_rc=0
  PATH="${fake_bin}:${sys_bin}" \
    FAKE_GH_LOG="${cdir}/gh.log" \
    FAKE_GH_STATE="${cdir}/state" \
    bash "${script_path}" "${extra_args[@]}" --state --key "${key_hex}" >"${cdir}/stdout.txt" 2>"${cdir}/stderr.txt" || last_rc=$?
  if ((last_rc == 2)) && [[ ! -s ${cdir}/gh.log ]]; then
    ok "${label}: GH_REPO 欠如は gh を呼ばずに exit 2"
  else
    ng "${label}: GH_REPO 欠如" "rc=${last_rc}, log=$(cat "${cdir}/gh.log")"
  fi

  new_case "${asset_file}"
  run_script "${script_path}" "${extra_args[@]}" --state --key "not-a-40-char-hex"
  if ((last_rc == 2)) && [[ ! -s ${cdir}/gh.log ]]; then
    ok "${label}: 不正な --key は gh を呼ばずに exit 2"
  else
    ng "${label}: 不正な --key" "rc=${last_rc}, log=$(cat "${cdir}/gh.log")"
  fi

  # 2. --state (none / draft / published / error)
  for st in none draft published; do
    new_case "${asset_file}"
    printf '%s\n' "${st}" >"${cdir}/state/view_seq"
    run_script "${script_path}" "${extra_args[@]}" --state --key "${key_hex}"
    got=$(<"${cdir}/stdout.txt")
    if ((last_rc == 0)) && [[ ${got} == "${st}" ]]; then
      ok "${label}: --state (${st})"
    else
      ng "${label}: --state (${st})" "rc=${last_rc}, stdout=${got}"
    fi
  done

  new_case "${asset_file}"
  printf 'error\n' >"${cdir}/state/view_seq"
  run_script "${script_path}" "${extra_args[@]}" --state --key "${key_hex}"
  if ((last_rc == 1)); then
    ok "${label}: --state (API エラーで exit 1)"
  else
    ng "${label}: --state (API エラー)" "rc=${last_rc}"
  fi

  # 3. --dry-run (none / draft / published)
  new_case "${asset_file}"
  printf 'none\n' >"${cdir}/state/view_seq"
  run_script "${script_path}" "${extra_args[@]}" --dry-run --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) \
    && grep -qF "公開時点の main の HEAD を親にした Release 用の commit に tag を付ける" "${cdir}/stdout.txt" \
    && grep -qF "ビルド元は ${build_commit}" "${cdir}/stdout.txt" \
    && grep -qF "${asset_file}" "${cdir}/stdout.txt" \
    && ! grep -qE '^(api --method POST|release (create|delete))' "${cdir}/gh.log"; then
    ok "${label}: --dry-run (none は書かずに計画を出す)"
  else
    ng "${label}: --dry-run (none)" "rc=${last_rc}, stdout=$(cat "${cdir}/stdout.txt"), log=$(cat "${cdir}/gh.log")"
  fi

  new_case "${asset_file}"
  printf 'draft\n' >"${cdir}/state/view_seq"
  run_script "${script_path}" "${extra_args[@]}" --dry-run --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) \
    && grep -qF "draft を消して作り直す: ${tag}" "${cdir}/stdout.txt" \
    && ! grep -qE '^release (create|delete)' "${cdir}/gh.log"; then
    ok "${label}: --dry-run (draft)"
  else
    ng "${label}: --dry-run (draft)" "rc=${last_rc}, stdout=$(cat "${cdir}/stdout.txt")"
  fi

  new_case "${asset_file}"
  printf 'published\n' >"${cdir}/state/view_seq"
  run_script "${script_path}" "${extra_args[@]}" --dry-run --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) \
    && grep -qF "作らない" "${cdir}/stdout.txt" \
    && ! grep -qE '^release (create|delete)' "${cdir}/gh.log"; then
    ok "${label}: --dry-run (published)"
  else
    ng "${label}: --dry-run (published)" "rc=${last_rc}, stdout=$(cat "${cdir}/stdout.txt")"
  fi

  # 4. 通常公開 (main == commit)
  new_case "${asset_file}"
  printf '%s\n' "${build_commit}" >"${cdir}/state/ref_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) \
    && grep -qF "tree=${tree_build}" "${cdir}/state/post_commits.log" \
    && grep -qF "parents[]=${build_commit}" "${cdir}/state/post_commits.log" \
    && grep -qF "(${build_commit:0:12} から作った" "${cdir}/state/post_commits.log" \
    && grep -qF "この key を初めて作った commit は ${build_commit}" "${cdir}/state/notes.1.md" \
    && grep -qF "作った: ${tag} (tag は 9000000000000000000000000000000000000001、親は ${build_commit})" "${cdir}/stdout.txt"; then
    ok "${label}: 通常公開 (main == commit)"
  else
    ng "${label}: 通常公開" "rc=${last_rc}, stdout=$(cat "${cdir}/stdout.txt"), posts=$(cat "${cdir}/state/post_commits.log")"
  fi

  # 5. main 先行時の refs/heads/main 追従 (main != commit)
  new_case "${asset_file}"
  printf '%s\n' "${head1}" >"${cdir}/state/ref_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) \
    && grep -qF "api repos/example-org/dotfiles/git/commits/${head1}" "${cdir}/gh.log" \
    && ! grep -qF "api repos/example-org/dotfiles/git/commits/${build_commit}" "${cdir}/gh.log" \
    && grep -qF "tree=${tree1}" "${cdir}/state/post_commits.log" \
    && grep -qF "parents[]=${head1}" "${cdir}/state/post_commits.log" \
    && grep -qF "(${build_commit:0:12} から作った" "${cdir}/state/post_commits.log" \
    && grep -qF "この key を初めて作った commit は ${build_commit}" "${cdir}/state/notes.1.md" \
    && grep -qF "作った: ${tag} (tag は 9000000000000000000000000000000000000001、親は ${head1})" "${cdir}/stdout.txt"; then
    ok "${label}: main 先行時に refs/heads/main の HEAD に追従しビルド元 commit を message/notes に残す"
  else
    ng "${label}: main 先行時の追従" "rc=${last_rc}, stdout=$(cat "${cdir}/stdout.txt"), posts=$(cat "${cdir}/state/post_commits.log"), log=$(cat "${cdir}/gh.log")"
  fi

  # 6. 公開直前の main 更新による 403 リトライ回復 (none のまま再作成して成功)
  new_case "${asset_file}"
  printf '%s\n%s\n' "${head1}" "${head2}" >"${cdir}/state/ref_seq"
  printf 'none\nnone\n' >"${cdir}/state/view_seq"
  printf '403\nok\n' >"${cdir}/state/create_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  post_count=$(wc -l <"${cdir}/state/post_commits.log")
  if ((last_rc == 0)) && ((post_count == 2)) \
    && grep -qF "parents[]=${head1}" "${cdir}/state/post_commits.log" \
    && grep -qF "parents[]=${head2}" "${cdir}/state/post_commits.log" \
    && grep -qF "tree=${tree2}" "${cdir}/state/post_commits.log" \
    && grep -qF "公開中に main が ${head2} に進んだため作り直す (1/3): ${tag}" "${cdir}/stdout.txt" \
    && grep -qF "作った: ${tag} (tag は 9000000000000000000000000000000000000002、親は ${head2})" "${cdir}/stdout.txt"; then
    ok "${label}: 公開直前の main 更新による 403 からリトライで回復 (none)"
  else
    ng "${label}: 403 リトライ回復 (none)" "rc=${last_rc}, posts=${post_count}, stdout=$(cat "${cdir}/stdout.txt")"
  fi

  # 7. 公開直前の main 更新による 403 リトライ回復 (途中で draft ができたので掃除して成功)
  new_case "${asset_file}"
  printf '%s\n%s\n' "${head1}" "${head2}" >"${cdir}/state/ref_seq"
  printf 'none\ndraft\n' >"${cdir}/state/view_seq"
  printf '403\nok\n' >"${cdir}/state/create_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) \
    && grep -qF "${tag} --yes" "${cdir}/state/deletes.log" \
    && grep -qF "draft を消して作り直す: ${tag}" "${cdir}/stdout.txt" \
    && grep -qF "作った: ${tag} (tag は 9000000000000000000000000000000000000002、親は ${head2})" "${cdir}/stdout.txt"; then
    ok "${label}: 403 リトライ時に途中生成の draft を掃除して回復"
  else
    ng "${label}: 403 リトライ (draft 掃除)" "rc=${last_rc}, deletes=$(cat "${cdir}/state/deletes.log"), stdout=$(cat "${cdir}/stdout.txt")"
  fi

  # 8. 403 リトライ確認時にすでに published になっていた場合 (verify_published で成功)
  new_case "${asset_file}"
  printf '%s\n%s\n' "${head1}" "${head2}" >"${cdir}/state/ref_seq"
  printf 'none\npublished\n' >"${cdir}/state/view_seq"
  printf '403\n' >"${cdir}/state/create_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  post_count=$(wc -l <"${cdir}/state/post_commits.log")
  if ((last_rc == 0)) && ((post_count == 1)) \
    && grep -qF "作らない (同じ key の Release がすでに公開され" "${cdir}/stdout.txt"; then
    ok "${label}: 403 リトライ確認時に published 済みなら検証して成功"
  else
    ng "${label}: 403 リトライ (published 済み)" "rc=${last_rc}, posts=${post_count}, stdout=$(cat "${cdir}/stdout.txt")"
  fi

  # 9. リトライ上限ちょうど (3 回リトライ = 4 回目の create で成功)
  new_case "${asset_file}"
  printf '%s\n%s\n%s\n%s\n' "${head1}" "${head2}" "${head3}" "${head4}" >"${cdir}/state/ref_seq"
  printf 'none\n' >"${cdir}/state/view_seq"
  printf '403\n403\n403\nok\n' >"${cdir}/state/create_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  create_calls=$(<"${cdir}/state/create_idx")
  if ((last_rc == 0)) && ((create_calls == 4)) \
    && grep -qF "(3/3): ${tag}" "${cdir}/stdout.txt" \
    && grep -qF "親は ${head4}" "${cdir}/stdout.txt"; then
    ok "${label}: リトライ上限 (3 回目リトライ = 4 回目 create) で成功"
  else
    ng "${label}: リトライ上限ちょうど" "rc=${last_rc}, calls=${create_calls}, stdout=$(cat "${cdir}/stdout.txt")"
  fi

  # 10. リトライ上限超過 (4 回連続競合 403 で exit 1)
  new_case "${asset_file}"
  printf '%s\n%s\n%s\n%s\n%s\n' "${head1}" "${head2}" "${head3}" "${head4}" "${head5}" >"${cdir}/state/ref_seq"
  printf 'none\n' >"${cdir}/state/view_seq"
  printf '403\n403\n403\n403\n' >"${cdir}/state/create_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  create_calls=$(<"${cdir}/state/create_idx")
  if ((last_rc == 1)) && ((create_calls == 4)) \
    && grep -qF "リトライ上限 (3 回) に達した" "${cdir}/stdout.txt"; then
    ok "${label}: 4 回連続競合 403 でリトライ上限超過として exit 1"
  else
    ng "${label}: リトライ上限超過" "rc=${last_rc}, calls=${create_calls}, stdout=$(cat "${cdir}/stdout.txt")"
  fi

  # 11. 非競合 403 (main が動いていない 403) ではリトライせず即失敗
  new_case "${asset_file}"
  printf '%s\n%s\n' "${head1}" "${head1}" >"${cdir}/state/ref_seq"
  printf 'none\n' >"${cdir}/state/view_seq"
  printf '403\n' >"${cdir}/state/create_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  create_calls=$(<"${cdir}/state/create_idx")
  if ((last_rc == 1)) && ((create_calls == 1)) \
    && grep -qF "HTTP 403" "${cdir}/stderr.txt" \
    && ! grep -qF "作り直す" "${cdir}/stdout.txt"; then
    ok "${label}: main が動いていない 403 はリトライせず即 exit 1"
  else
    ng "${label}: 非競合 403" "rc=${last_rc}, calls=${create_calls}, stdout=$(cat "${cdir}/stdout.txt"), stderr=$(cat "${cdir}/stderr.txt")"
  fi

  # 12. 403 以外のエラー (HTTP 500) では main が動いていてもリトライせず即失敗
  new_case "${asset_file}"
  printf '%s\n%s\n' "${head1}" "${head2}" >"${cdir}/state/ref_seq"
  printf 'none\n' >"${cdir}/state/view_seq"
  printf '500\n' >"${cdir}/state/create_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  create_calls=$(<"${cdir}/state/create_idx")
  if ((last_rc == 1)) && ((create_calls == 1)) \
    && grep -qF "HTTP 500" "${cdir}/stderr.txt" \
    && ! grep -qF "作り直す" "${cdir}/stdout.txt"; then
    ok "${label}: HTTP 500 はリトライせず即 exit 1"
  else
    ng "${label}: HTTP 500" "rc=${last_rc}, calls=${create_calls}, stderr=$(cat "${cdir}/stderr.txt")"
  fi

  # 13. publish:published (sha256 一致 → exit 0、不一致 → exit 1)
  new_case "${asset_file}"
  printf 'published\n' >"${cdir}/state/view_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) \
    && grep -qF "作らない" "${cdir}/stdout.txt" \
    && ! grep -qE '^release create' "${cdir}/gh.log"; then
    ok "${label}: publish:published (sha256 一致で新規作成せず exit 0)"
  else
    ng "${label}: publish:published (一致)" "rc=${last_rc}, stdout=$(cat "${cdir}/stdout.txt")"
  fi

  new_case "${asset_file}"
  printf 'published\n' >"${cdir}/state/view_seq"
  printf 'tampered-bytes\n' >"${cdir}/state/published_assets/${asset_file}"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 1)) && grep -qF "::error::公開してある ${tag} の ${asset_file}" "${cdir}/stdout.txt"; then
    ok "${label}: publish:published (sha256 不一致で ::error:: かつ exit 1)"
  else
    ng "${label}: publish:published (不一致)" "rc=${last_rc}, stdout=$(cat "${cdir}/stdout.txt")"
  fi

  # 14. publish:draft (既存 draft を削除してから main HEAD で作り直す)
  new_case "${asset_file}"
  printf 'draft\n' >"${cdir}/state/view_seq"
  printf '%s\n' "${head1}" >"${cdir}/state/ref_seq"
  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) \
    && grep -qF "${tag} --yes" "${cdir}/state/deletes.log" \
    && grep -qF "parents[]=${head1}" "${cdir}/state/post_commits.log" \
    && grep -qF "作った: ${tag} (tag は 9000000000000000000000000000000000000001、親は ${head1})" "${cdir}/stdout.txt"; then
    ok "${label}: publish:draft (draft を消して最新 main HEAD で作り直し)"
  else
    ng "${label}: publish:draft" "rc=${last_rc}, deletes=$(cat "${cdir}/state/deletes.log"), stdout=$(cat "${cdir}/stdout.txt")"
  fi

  # 15. 古い Release 削除 (20 本超過かつ 30 日より古い対象 prefix のみ削除)
  new_case "${asset_file}"
  printf 'published\n' >"${cdir}/state/view_seq"
  recent_ts=$(date -u -d '5 days ago' +%Y-%m-%dT%H:%M:%SZ)
  old_ts_keep=$(date -u -d '40 days ago' +%Y-%m-%dT%H:%M:%SZ)
  old_ts_drop=$(date -u -d '45 days ago' +%Y-%m-%dT%H:%M:%SZ)
  old_ts_current=$(date -u -d '60 days ago' +%Y-%m-%dT%H:%M:%SZ)
  {
    printf '['
    # 1..15: 5 日前 (新しい)
    for idx in $(seq 1 15); do
      printf '{"tagName":"%srecent%06d","createdAt":"%s"},' "${tag_prefix}" "${idx}" "${recent_ts}"
    done
    # 16..20: 40 日前だが新しい方から 20 本以内 → 残す
    for idx in $(seq 16 20); do
      printf '{"tagName":"%soldkeep%04d","createdAt":"%s"},' "${tag_prefix}" "${idx}" "${old_ts_keep}"
    done
    # 21..22: 45 日前かつ 20 本の外 → 消す
    printf '{"tagName":"%solddrop0001","createdAt":"%s"},' "${tag_prefix}" "${old_ts_drop}"
    printf '{"tagName":"%solddrop0002","createdAt":"%s"},' "${tag_prefix}" "${old_ts_drop}"
    # 今の key の tag: 60 日前でも消さない
    printf '{"tagName":"%s","createdAt":"%s"},' "${tag}" "${old_ts_current}"
    # 別 prefix の tag と公式 SemVer Release (v*): 60 日前でも絶対に触らない
    printf '{"tagName":"%sother000001","createdAt":"%s"},' "${other_prefix}" "${old_ts_current}"
    printf '{"tagName":"v1.0.0","createdAt":"%s"},' "${old_ts_current}"
    printf '{"tagName":"v1.0.0-rc.1","createdAt":"%s"}' "${old_ts_current}"
    printf ']\n'
  } >"${cdir}/state/list.json"

  run_script "${script_path}" "${extra_args[@]}" --publish --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  del_count=$(wc -l <"${cdir}/state/deletes.log")
  if ((last_rc == 0)) && ((del_count == 2)) \
    && grep -qF "${tag_prefix}olddrop0001 --cleanup-tag --yes" "${cdir}/state/deletes.log" \
    && grep -qF "${tag_prefix}olddrop0002 --cleanup-tag --yes" "${cdir}/state/deletes.log" \
    && ! grep -qF "oldkeep" "${cdir}/state/deletes.log" \
    && ! grep -qF "${tag} " "${cdir}/state/deletes.log" \
    && ! grep -qF "${other_prefix}other000001" "${cdir}/state/deletes.log" \
    && ! grep -qF "v1.0.0" "${cdir}/state/deletes.log"; then
    ok "${label}: 古い Release 削除 (20 本超過かつ 30 日超のみ削除し、現 key・別 prefix・v* 公式 Release は保護)"
  else
    ng "${label}: 古い Release 削除" "rc=${last_rc}, del_count=${del_count}, deletes=$(cat "${cdir}/state/deletes.log")"
  fi

  # 16. --dry-run でも古い Release の削除予定だけ出し、実際には消さない
  new_case "${asset_file}"
  printf 'published\n' >"${cdir}/state/view_seq"
  cp "${work}/case-$((case_seq - 1))/state/list.json" "${cdir}/state/list.json"
  run_script "${script_path}" "${extra_args[@]}" --dry-run --key "${key_hex}" --commit "${build_commit}" --dist "${cdir}/dist"
  if ((last_rc == 0)) && [[ ! -s ${cdir}/state/deletes.log ]] \
    && grep -qF "消す: ${tag_prefix}olddrop0001" "${cdir}/stdout.txt" \
    && grep -qF "消す: ${tag_prefix}olddrop0002" "${cdir}/stdout.txt"; then
    ok "${label}: --dry-run で古い Release の削除予定のみ表示"
  else
    ng "${label}: --dry-run (古い Release)" "rc=${last_rc}, stdout=$(cat "${cdir}/stdout.txt"), deletes=$(cat "${cdir}/state/deletes.log")"
  fi

  # 念のため sha_file 変数が参照されることを明示 (shellcheck 対策)
  [[ -n ${sha_file} ]]
}

bin_publish="${repo_root}/.github/scripts/bin-release-publish.sh"

run_suite "bin-release-publish.sh (pjp-tools)" \
  "${bin_publish}" \
  "pjp-tools-" \
  "pjp-tools-windows-x86_64.zip" \
  "agent-selector-" \
  --id pjp-tools \
  --summary "ハブと子の道具 (nix/pkgs/pjp-tools) の Windows の exe (pjp.exe・pjp-hub.exe・pjp-child.exe・pjp-mark.exe・pjp-pack.exe・pjp-render.exe・pjp-mq.exe・pjp-agent.exe を root に入れた zip)" \
  --entry-exe "pjp.exe" \
  --readme-section "ハブと子の道具 (pjp-tools)" \
  --commit-label "ハブと子の道具の exe"

run_suite "bin-release-publish.sh (agent-selector)" \
  "${bin_publish}" \
  "agent-selector-" \
  "agent-selector-windows-x86_64.zip" \
  "pjp-tools-" \
  --id agent-selector \
  --summary "agent-selector (nix/pkgs/agent-selector) の Windows の exe (agent-selector.exe を root に入れた zip)" \
  --entry-exe "agent-selector.exe" \
  --readme-section "agent-selector (c / cs / a / x)" \
  --commit-label "agent-selector の exe"

run_suite "bin-release-publish.sh (pjp-ghq-pull)" \
  "${bin_publish}" \
  "pjp-ghq-pull-" \
  "pjp-ghq-pull-windows-x86_64.zip" \
  "agent-selector-" \
  --id pjp-ghq-pull \
  --summary "pjp-ghq-pull (nix/pkgs/pjp-ghq-pull) の Windows の exe (pjp-ghq-pull.exe を root に入れた zip)" \
  --entry-exe "pjp-ghq-pull.exe" \
  --readme-section "pjp-ghq-pull (ghq の repo をまとめて最新にする)" \
  --commit-label "pjp-ghq-pull の exe"

echo "== bin-release-publish.sh (id 検証) =="
new_case "agent-selector-windows-x86_64.zip"
run_script "${bin_publish}" --id unknown-tool --state --key "${key_hex}"
if ((last_rc == 2)) && [[ ! -s ${cdir}/gh.log ]] && grep -qF "unknown-tool" "${cdir}/stderr.txt"; then
  ok "bin-release-publish.sh: 未知の --id は gh を呼ばずに exit 2"
else
  ng "bin-release-publish.sh: 未知の --id" "rc=${last_rc}, log=$(cat "${cdir}/gh.log"), stderr=$(cat "${cdir}/stderr.txt")"
fi

run_suite "win-runner-publish.sh" \
  "${repo_root}/.github/scripts/win-runner-publish.sh" \
  "win-runner-" \
  "dotfiles-win.exe" \
  "pjp-tools-"

run_suite "win-tofu-provider-publish.sh" \
  "${repo_root}/.github/scripts/win-tofu-provider-publish.sh" \
  "win-tofu-provider-" \
  "terraform-provider-windotfiles.exe" \
  "win-runner-"

echo ""
echo "結果: pass=${pass}, fail=${fail}"
((fail == 0))
