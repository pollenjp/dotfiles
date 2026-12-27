#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/setup.sh の --self-update-only と ~/.local/state/dotfiles/applied.json 記録を、
# 使い捨ての checkout と偽のコマンド (nix・home-manager・bootstrap-*.sh) で確かめる。
#
#   bash nix/tests/setup-applied-state.test.sh [<nix/scripts のパス>]
#
# flake の checks (setup-applied-state-test) が Nix のサンドボックスで流す。
#
# ## 確かめること
#
#   - --self-update-only は本体と clone の更新だけを行って非対話でも exit 0 し、手順実行も applied.json 作成も行わない
#   - --self-update-only で本体に新しい commit があれば pull して新しい自分へ exec し直し、1 度だけ clone 更新して exit 0 する
#   - --self-update-only と --update の併用はエラーで止まる
#   - --update 完走時に ~/.local/state/dotfiles/applied.json を原子的に作成し、schema_version: 1・version・commit (40 字)・updated_at・applied_migrations を書く
#   - 既存の applied.json に applied_migrations がある状態で --update を再実行しても、jq あり / なしのどちらでも applied_migrations を保持する
#   - --new-machine 完走時にも applied.json を更新する
#   - --dry-run --update・--steps 部分実行・手順失敗時には applied.json を作成・更新しない
#   - 既存の applied.json が壊れているときは警告だけ出し、元ファイルを上書き破壊しない

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
dir=${1:-${here}/../scripts}
work=$(mktemp -d "${TMPDIR:-/tmp}/setup-applied-state-test.XXXXXX")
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

# 要るコマンドだけを並べた PATH (jq あり・なしを切り替えられるよう jq は別ディレクトリへ置く)
sys_bin="${work}/sys-bin"
jq_bin="${work}/jq-bin"
git_bin="${work}/git-bin"
fake_nix_bin="${work}/fake-nix-bin"
mkdir -p "${sys_bin}" "${jq_bin}" "${git_bin}" "${fake_nix_bin}" "${work}/githome"

for c in env awk sed grep sort head tr cat dirname basename readlink uname id mktemp mkdir rm mv chmod cksum date ls; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
done
ln -s "$(command -v jq)" "${jq_bin}/jq"
ln -s "$(command -v git)" "${git_bin}/git"

# 偽の nix と home-manager (switch の評価と実行を無害に通す)
cat >"${fake_nix_bin}/nix" <<EOF
#!${BASH}
exit 0
EOF
chmod +x "${fake_nix_bin}/nix"

cat >"${fake_nix_bin}/home-manager" <<EOF
#!${BASH}
exit 0
EOF
chmod +x "${fake_nix_bin}/home-manager"

tgit() {
  HOME="${work}/githome" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null \
    git -c user.name=tester -c user.email=tester@example.test -c init.defaultBranch=main -c commit.gpgsign=false "$@"
}

new_case() {
  local c="${work}/$1"
  mkdir -p "${c}/repo/nix/scripts" "${c}/repo/nix/hosts" "${c}/home" "${c}/tmp"
  cp "${dir}/setup.sh" "${dir}/private-host.sh" "${c}/repo/nix/scripts/"
  chmod u+w "${c}/repo/nix/scripts/setup.sh" "${c}/repo/nix/scripts/private-host.sh"
  sed -i "1s|.*|#!${BASH}|" "${c}/repo/nix/scripts/setup.sh"
  printf '1.26.0\n' >"${c}/repo/VERSION"
  printf '{ mkHome }:\n{\n  testhost = mkHome {\n    username = "test";\n  };\n}\n' >"${c}/repo/nix/hosts/default.nix"
  # 偽の preflight-unlink.sh・setup-local-flake.sh (new-machine で呼ばれる)
  printf '#!%s\necho "preflight"\n' "${BASH}" >"${c}/repo/nix/scripts/preflight-unlink.sh"
  printf '#!%s\necho "local-flake"\n' "${BASH}" >"${c}/repo/nix/scripts/setup-local-flake.sh"
  chmod +x "${c}/repo/nix/scripts/preflight-unlink.sh" "${c}/repo/nix/scripts/setup-local-flake.sh"
  echo "${c}"
}

fake_step() {
  {
    printf '#!%s\n' "${BASH}"
    printf 'printf '\''%%s %%s\\n'\'' %q "$*" >>%q\n' "${2%.sh}" "$1/calls"
    printf '%s\n' "$3"
  } >"$1/repo/nix/scripts/$2"
  chmod +x "$1/repo/nix/scripts/$2"
}

init_git_repo() {
  local repo=$1
  tgit -C "${repo}" init --quiet
  tgit -C "${repo}" add --all
  tgit -C "${repo}" commit --quiet -m "init"
}

run_setup() {
  local c=$1 path_env=$2
  shift 2
  env -i HOME="${c}/home" USER=test TMPDIR="${c}/tmp" NO_COLOR=1 \
    DOTFILES_PRIVATE_DIR="${c}/private" \
    PATH="${path_env}" \
    "${BASH}" "${c}/repo/nix/scripts/setup.sh" "$@" >"${c}/out" 2>"${c}/err"
  printf '%s' "$?" >"${c}/rc"
}

# ---------------------------------------------------------------------------
# 1. --self-update-only (非対話・手順非実行・applied.json 非作成)
# ---------------------------------------------------------------------------
echo "== --self-update-only =="

c=$(new_case su-only)
fake_step "${c}" bootstrap-agent-skills.sh 'echo "agent-skills"'
fake_step "${c}" bootstrap-a.sh 'echo "step-a"'
init_git_repo "${c}/repo"
run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --self-update-only
rc=$(<"${c}/rc")
if [[ ${rc} == 0 ]] \
  && grep -qF "bootstrap-agent-skills --fetch-only" "${c}/calls" \
  && ! grep -qE '^bootstrap-a ' "${c}/calls" \
  && [[ ! -e "${c}/home/.local/state/dotfiles/applied.json" ]]; then
  ok "--self-update-only は clone 更新のみで終了し、手順実行も applied.json 作成も行わない"
else
  ng "--self-update-only" "rc=${rc} calls=$(cat "${c}/calls" 2>/dev/null) err=$(cat "${c}/err")"
fi

# 2. --self-update-only で本体更新あり → exec し直して 1 回だけ clone 更新
c=$(new_case su-reexec)
fake_step "${c}" bootstrap-agent-skills.sh 'echo "agent-skills"'
fake_step "${c}" bootstrap-a.sh 'echo "step-a"'
init_git_repo "${c}/repo"
tgit clone --quiet --bare "${c}/repo" "${c}/remote.git"
tgit -C "${c}/repo" remote add origin "${c}/remote.git"
tgit -C "${c}/repo" fetch --quiet origin
tgit -C "${c}/repo" branch --set-upstream-to=origin/main main
# リモート側へ 1 commit 積む
tgit clone --quiet "${c}/remote.git" "${c}/pusher"
printf '1.27.0\n' >"${c}/pusher/VERSION"
tgit -C "${c}/pusher" add VERSION
tgit -C "${c}/pusher" commit --quiet -m "bump 1.27.0"
tgit -C "${c}/pusher" push --quiet origin main

run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --self-update-only
rc=$(<"${c}/rc")
new_ver=$(tr -d '[:space:]' <"${c}/repo/VERSION")
fetch_count=$(grep -cF "bootstrap-agent-skills --fetch-only" "${c}/calls" || true)
if [[ ${rc} == 0 && ${new_ver} == "1.27.0" && ${fetch_count} == 1 ]] \
  && ! grep -qE '^bootstrap-a ' "${c}/calls" \
  && [[ ! -e "${c}/home/.local/state/dotfiles/applied.json" ]]; then
  ok "--self-update-only は本体更新後に re-exec し、clone 更新を 1 回だけ行って終了する"
else
  ng "--self-update-only re-exec" "rc=${rc} ver=${new_ver} fetch_count=${fetch_count} err=$(cat "${c}/err")"
fi

# 3. --self-update-only と --update の併用はエラー
c=$(new_case su-conflict)
run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --self-update-only --update
rc=$(<"${c}/rc")
if [[ ${rc} != 0 ]] && grep -qF "併用できません" "${c}/err"; then
  ok "--self-update-only と --update の併用は拒否する"
else
  ng "--self-update-only 併用拒否" "rc=${rc} err=$(cat "${c}/err")"
fi

# ---------------------------------------------------------------------------
# 4. --update 完走時の applied.json 記録と applied_migrations 保持
# ---------------------------------------------------------------------------
echo "== applied.json =="

c=$(new_case upd-jq)
fake_step "${c}" bootstrap-a.sh 'echo "ok"'
init_git_repo "${c}/repo"
sha=$(tgit -C "${c}/repo" rev-parse HEAD)
run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --update --host testhost
rc=$(<"${c}/rc")
st="${c}/home/.local/state/dotfiles/applied.json"
if [[ ${rc} == 0 && -f ${st} ]] \
  && jq -e --arg v "1.26.0" --arg s "${sha}" \
    '.schema_version == 1 and .version == $v and .commit == $s and (.updated_at | test("^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$")) and .applied_migrations == {}' \
    "${st}" >/dev/null; then
  ok "--update 完走で applied.json を新規作成する (jq あり)"
else
  ng "--update 新規作成" "rc=${rc} state=$(cat "${st}" 2>/dev/null) err=$(cat "${c}/err")"
fi

# applied_migrations を追記して再実行 (jq あり)
cat >"${st}" <<EOF
{
  "schema_version": 1,
  "version": "1.25.0",
  "commit": "${sha}",
  "updated_at": "2026-12-25T00:00:00Z",
  "applied_migrations": {
    "20261225-keep-me": {
      "status": "applied",
      "at": "2026-12-25T00:01:00Z",
      "note": "kept"
    }
  }
}
EOF
printf '1.27.0\n' >"${c}/repo/VERSION"
tgit -C "${c}/repo" add VERSION
tgit -C "${c}/repo" commit --quiet -m "bump 1.27.0"
sha2=$(tgit -C "${c}/repo" rev-parse HEAD)
run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --update --host testhost
rc=$(<"${c}/rc")
if [[ ${rc} == 0 ]] \
  && jq -e --arg v "1.27.0" --arg s "${sha2}" \
    '.version == $v and .commit == $s and .applied_migrations["20261225-keep-me"].status == "applied" and .applied_migrations["20261225-keep-me"].note == "kept"' \
    "${st}" >/dev/null; then
  ok "--update 再実行で applied_migrations を保持する (jq あり)"
else
  ng "--update 保持 (jq あり)" "rc=${rc} state=$(cat "${st}" 2>/dev/null) err=$(cat "${c}/err")"
fi

# jq なし環境での新規作成と applied_migrations 保持
c=$(new_case upd-nojq)
fake_step "${c}" bootstrap-a.sh 'echo "ok"'
init_git_repo "${c}/repo"
sha=$(tgit -C "${c}/repo" rev-parse HEAD)
run_setup "${c}" "${fake_nix_bin}:${git_bin}:${sys_bin}" --update --host testhost
rc=$(<"${c}/rc")
st="${c}/home/.local/state/dotfiles/applied.json"
if [[ ${rc} == 0 && -f ${st} ]] \
  && jq -e --arg v "1.26.0" --arg s "${sha}" \
    '.schema_version == 1 and .version == $v and .commit == $s and .applied_migrations == {}' \
    "${st}" >/dev/null; then
  ok "--update 完走で applied.json を新規作成する (jq なし)"
else
  ng "--update 新規作成 (jq なし)" "rc=${rc} state=$(cat "${st}" 2>/dev/null) err=$(cat "${c}/err")"
fi

cat >"${st}" <<EOF
{
  "schema_version": 1,
  "version": "1.26.0",
  "commit": "${sha}",
  "updated_at": "2026-12-26T00:00:00Z",
  "applied_migrations": {
    "20261226-nojq-keep": {
      "status": "skipped",
      "at": "2026-12-26T00:01:00Z",
      "note": "not applicable {brace}"
    }
  }
}
EOF
printf '1.28.0\n' >"${c}/repo/VERSION"
run_setup "${c}" "${fake_nix_bin}:${git_bin}:${sys_bin}" --update --host testhost
rc=$(<"${c}/rc")
if [[ ${rc} == 0 ]] \
  && jq -e --arg v "1.28.0" \
    '.version == $v and .applied_migrations["20261226-nojq-keep"].status == "skipped" and .applied_migrations["20261226-nojq-keep"].note == "not applicable {brace}"' \
    "${st}" >/dev/null; then
  ok "--update 再実行で applied_migrations を保持する (jq なし・文字列中ブレース含む)"
else
  ng "--update 保持 (jq なし)" "rc=${rc} state=$(cat "${st}" 2>/dev/null) err=$(cat "${c}/err")"
fi

# 5. --new-machine 完走時も記録する
c=$(new_case new-machine)
fake_step "${c}" bootstrap-a.sh 'echo "ok"'
init_git_repo "${c}/repo"
sha=$(tgit -C "${c}/repo" rev-parse HEAD)
run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --new-machine --host testhost
rc=$(<"${c}/rc")
st="${c}/home/.local/state/dotfiles/applied.json"
if [[ ${rc} == 0 && -f ${st} ]] \
  && jq -e --arg v "1.26.0" --arg s "${sha}" '.version == $v and .commit == $s' "${st}" >/dev/null; then
  ok "--new-machine 完走で applied.json を記録する"
else
  ng "--new-machine 記録" "rc=${rc} state=$(cat "${st}" 2>/dev/null) err=$(cat "${c}/err")"
fi

# 6. --dry-run / --steps / 手順失敗時は更新しない
c=$(new_case no-update)
fake_step "${c}" bootstrap-a.sh 'echo "ok"'
init_git_repo "${c}/repo"
st="${c}/home/.local/state/dotfiles/applied.json"

run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --dry-run --update --host testhost
rc_dry=$(<"${c}/rc")
if [[ ${rc_dry} == 0 && ! -e ${st} ]]; then
  ok "--dry-run --update では applied.json を書かない"
else
  ng "--dry-run 非更新" "rc=${rc_dry} exists=$([[ -e ${st} ]] && echo yes || echo no)"
fi

run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --steps bootstrap-a --host testhost
rc_steps=$(<"${c}/rc")
if [[ ${rc_steps} == 0 && ! -e ${st} ]]; then
  ok "--steps 部分実行では applied.json を書かない"
else
  ng "--steps 非更新" "rc=${rc_steps} exists=$([[ -e ${st} ]] && echo yes || echo no)"
fi

fake_step "${c}" bootstrap-a.sh 'exit 1'
run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --update --host testhost
rc_fail=$(<"${c}/rc")
if [[ ${rc_fail} != 0 && ! -e ${st} ]]; then
  ok "--update 失敗時は applied.json を書かない"
else
  ng "--update 失敗時非更新" "rc=${rc_fail} exists=$([[ -e ${st} ]] && echo yes || echo no)"
fi

# 7. 壊れた applied.json は破壊せず警告だけ出す
c=$(new_case broken)
fake_step "${c}" bootstrap-a.sh 'echo "ok"'
init_git_repo "${c}/repo"
st="${c}/home/.local/state/dotfiles/applied.json"
mkdir -p "$(dirname "${st}")"
printf '{corrupt' >"${st}"
run_setup "${c}" "${fake_nix_bin}:${jq_bin}:${git_bin}:${sys_bin}" --update --host testhost
rc=$(<"${c}/rc")
if [[ ${rc} == 0 && $(<"${st}") == '{corrupt' ]] && grep -qF "壊れているため更新しませんでした" "${c}/err"; then
  ok "壊れた applied.json は上書き破壊せず警告のみ出す"
else
  ng "壊れた applied.json" "rc=${rc} body=$(<"${st}") err=$(cat "${c}/err")"
fi

echo ""
echo "結果: pass=${pass}, fail=${fail}"
((fail == 0))
