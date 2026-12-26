#!/usr/bin/env bash
# shellcheck shell=bash
#
# skill pjp-dotfiles-apply-all の script (scripts/target.sh・scripts/detached-apply.sh) を、偽の hc と偽の ~/dotfiles/setup で確かめる。
#
#   bash nix/tests/pjp-dotfiles-apply-all.test.sh [<scripts のディレクトリ>]
#
# flake の checks (pjp-dotfiles-apply-all-test) が Nix のサンドボックスで流す。使うのは bash・coreutils・jq・pgrep と ps (procps)・
# setsid (util-linux)。偽の hc は `exec --on <m> --timeout <s> -i -- bash -l -s -- <引数>` を手元の bash で流す (向こうと手元が同じ
# マシン)。偽の loginctl が Linger=no を返すので、起こし方は setsid になる (systemd-run の形は本物の SSH 先で確かめる。systemd-run の
# unit には試験の環境変数が届かない)。
#
# ## 確かめること
#
#   - detached-apply.sh: setup を切り離して起こし、終わるまで待ち、ログを <out>/<machine>-<時刻>.log へ拾い、result: rc と setup の
#     終了コード (0 も 0 以外も)・started: <時刻> setsid・remote_log・local_log・lost_line: 0 を出して exit 0。--no-self-update で --update のみ渡せる
#   - hc exec が返らない (exit 5 と、標準エラーに error の JSON) ときは、machine ls の state が connected に戻るのを待って打ち直し、終わりまで
#     待ち切る (lost_line に返らなかった回数)。target.sh が CRLF でも流れる (Windows の clone)
#   - 前に切り離して起こした setup が動いていれば、新しく起こさずにそれを待つ (started: <その時刻> adopted)
#   - ほかの setup (ログの無いもの) が動いていれば、終わるのを待ってから起こす (待ったと標準エラーに出す)
#   - ~/dotfiles/setup が無ければ result: skip で exit 0。上限を超えたら result: timeout と remote_log を出して exit 3
#   - target.sh: status <時刻> は、終了コードを書かずに消えた setup を GONE、終わったものを RC <終了コード> と出す。
#     log は無い時刻に NO_LOG で exit 1。時刻の形の誤り・知らないコマンドは exit 2
#   - detached-apply.sh の引数の誤り (machine が無い・2 つ・知らない option) は exit 2

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
src=${1:-${here}/../files/claude/skills/pjp-dotfiles-apply-all/scripts}
work=$(mktemp -d "${TMPDIR:-/tmp}/apply-all-test.XXXXXX")

cleanup() {
  pkill -KILL -f "${work}" 2>/dev/null
  rm -rf "${work}"
}
trap cleanup EXIT

pass=0
fail=0
ok() {
  pass=$((pass + 1))
  echo "  ok   $1"
}
ng() {
  fail=$((fail + 1))
  echo "  NG   $1"
  [[ -n ${2-} ]] && printf '%s\n' "$2" | sed 's/^/       /'
}

# 偽の hc。exec は手元の bash で流す。FAKE_HC_FAIL_STATUS が指すファイルの数だけ、status を返さずに落ちる (lost the line)。
# machine ls は FAKE_HC_DISCONNECTED が指すファイルの数だけ disconnected を返す
mkdir -p "${work}/bin"
# 偽のコマンドの shebang は今の bash (Nix のサンドボックスに /usr/bin/env は無い)
shebang="#!${BASH}"
{
  echo "${shebang}"
  cat <<'EOF'
take() { # $1 のファイルの数を 1 減らす。減らせたら 0
  local f=$1 n
  [[ -n ${f} && -f ${f} ]] || return 1
  n=$(cat "${f}")
  ((n > 0)) || return 1
  echo $((n - 1)) >"${f}"
}
if [[ $1 == machine && $2 == ls ]]; then
  if take "${FAKE_HC_DISCONNECTED-}"; then st=disconnected; else st=connected; fi
  printf '{"machines":[{"name":"m1","state":"%s","target":"m1"}]}\n' "${st}"
  exit 0
fi
[[ $1 == exec ]] || exit 9
shift
while [[ $1 != -- ]]; do shift; done
shift
# 残りは bash -l -s -- <引数>
if [[ ${*: -2:1} == status || ${*: -1} == status ]] && take "${FAKE_HC_FAIL_STATUS-}"; then
  cat >/dev/null
  echo '{"error":{"hint":"it may have happened there; check, then retry","kind":"unavailable","message":"lost the line to m1 during the call"}}' >&2
  exit 5
fi
exec "$@"
EOF
} >"${work}/bin/hc"
chmod +x "${work}/bin/hc"
# 偽の loginctl (Linger=no)。手元に linger があっても systemd-run を使わせない
printf '%s\necho no\n' "${shebang}" >"${work}/bin/loginctl"
chmod +x "${work}/bin/loginctl"
export PATH=${work}/bin:${PATH}

# 偽の setup。FAKE_SETUP_SLEEP 秒眠り、FAKE_SETUP_RC で終わる
new_home() {
  local h=${work}/home-$1
  mkdir -p "${h}/dotfiles"
  {
    echo "${shebang}"
    cat <<'EOF'
echo "setup start $*"
# 0.1 秒ずつ眠る (試験が setup を殺したときに、長い sleep を残さない)
n=$(awk -v s="${FAKE_SETUP_SLEEP:-0.3}" 'BEGIN { print int(s * 10) }')
for ((i = 0; i < n; i++)); do sleep 0.1; done
echo "!! 取得 (fetch) に失敗しました。手元のクローンのまま続けます"
exit "${FAKE_SETUP_RC:-0}"
EOF
  } >"${h}/dotfiles/setup"
  chmod +x "${h}/dotfiles/setup"
  printf '%s' "${h}"
}

export DOTFILES_APPLY_HC=${work}/bin/hc DOTFILES_APPLY_POLL=0.2 DOTFILES_APPLY_LIMIT=60
drive() { # HOME=$1 で detached-apply.sh m1 を流す。標準出力を out、標準エラーを err に、終了コードを rc に
  local h=$1
  shift
  out=$(HOME=${h} bash "${src}/detached-apply.sh" m1 --out "${work}/out" "$@" 2>"${work}/err")
  rc=$?
  err=$(cat "${work}/err")
}
field() { printf '%s\n' "${out}" | sed -n "s/^$1: //p"; }

echo "== 起こして待ってログを拾う"
h=$(new_home basic)
drive "${h}"
ts=$(field started | cut -d' ' -f1)
if [[ ${rc} == 0 && $(field result) == rc && $(field rc) == 0 && $(field started) == "${ts} setsid" && $(field lost_line) == 0
  && $(field remote_log) == "${h}/.cache/dotfiles-apply/${ts}.log" && $(field local_log) == "${work}/out/m1-${ts}.log" ]] \
  && grep -qF '取得 (fetch) に失敗' "${work}/out/m1-${ts}.log" && [[ $(cat "${h}/.cache/dotfiles-apply/${ts}.rc") == 0 ]]; then
  ok "result: rc・rc: 0・setsid・ログを拾う"
else
  ng "起こして待つ" "rc=${rc}"$'\n'"${out}"$'\n'"${err}"
fi

h=$(new_home rc3)
FAKE_SETUP_RC=3 drive "${h}"
if [[ ${rc} == 0 && $(field result) == rc && $(field rc) == 3 ]]; then
  ok "setup の終了コード 3 を rc: 3 で返す (exit 0)"
else
  ng "終了コード 3" "rc=${rc}"$'\n'"${out}"$'\n'"${err}"
fi

h=$(new_home noself)
drive "${h}" --no-self-update
noself_log=$(field local_log)
if [[ ${rc} == 0 && $(field result) == rc && $(field rc) == 0 ]] \
  && grep -qF 'setup start --update' "${noself_log}" \
  && ! grep -qF -- '--self-update' "${noself_log}"; then
  ok "--no-self-update は setup --update のみを流す"
else
  ng "--no-self-update" "rc=${rc}"$'\n'"${out}"$'\n'"$(cat "${noself_log}" 2>/dev/null)"
fi

echo "== 線が切れる"
h=$(new_home lost)
cp -R "${src}" "${work}/crlf"
chmod -R u+w "${work}/crlf"
sed -i 's/$/\r/' "${work}/crlf/target.sh"
echo 2 >"${work}/fail-status"
echo 1 >"${work}/disconnected"
out=$(HOME=${h} FAKE_SETUP_SLEEP=1 FAKE_HC_FAIL_STATUS=${work}/fail-status FAKE_HC_DISCONNECTED=${work}/disconnected \
  bash "${work}/crlf/detached-apply.sh" m1 --out "${work}/out" 2>"${work}/err")
rc=$?
err=$(cat "${work}/err")
if [[ ${rc} == 0 && $(field result) == rc && $(field rc) == 0 && $(field lost_line) == 2 ]] \
  && grep -qF 'state=disconnected' "${work}/err" && grep -qF 'lost the line' "${work}/err"; then
  ok "lost the line を 2 回受け、connected に戻るのを待って終わりまで待ち切る (CRLF の target.sh)"
else
  ng "線が切れる" "rc=${rc}"$'\n'"${out}"$'\n'"${err}"
fi

echo "== 二重に起こさない"
h=$(new_home adopt)
first=$(HOME=${h} FAKE_SETUP_SLEEP=2 bash -l -s -- start <"${src}/target.sh")
first_ts=$(cut -d' ' -f2 <<<"${first}")
HOME=${h} drive "${h}"
if [[ ${first} == STARTED\ * && ${rc} == 0 && $(field started) == "${first_ts} adopted" && $(field rc) == 0 ]] \
  && [[ $(find "${h}/.cache/dotfiles-apply" -name '*.log' | wc -l) == 1 ]]; then
  ok "前に切り離して起こした setup を待つ (adopted。ログは 1 つ)"
else
  ng "adopted" "first=${first} rc=${rc}"$'\n'"${out}"$'\n'"${err}"
fi

h=$(new_home busy)
HOME=${h} FAKE_SETUP_SLEEP=1.5 bash "${h}/dotfiles/setup" --by-hand >/dev/null 2>&1 &
other=$!
sleep 0.3
drive "${h}"
wait "${other}"
if [[ ${rc} == 0 && $(field result) == rc && $(field started) == *" setsid" ]] && grep -qF 'ほかの setup が動いている' "${work}/err" \
  && grep -qF -- '--by-hand' "${work}/err"; then
  ok "ほかの setup が終わるのを待ってから起こす"
else
  ng "ほかの setup" "rc=${rc}"$'\n'"${out}"$'\n'"${err}"
fi

echo "== skip・timeout"
h=${work}/home-none
mkdir -p "${h}"
drive "${h}"
if [[ ${rc} == 0 && $(field result) == skip ]]; then
  ok "dotfiles の setup が無ければ result: skip (exit 0)"
else
  ng "skip" "rc=${rc}"$'\n'"${out}"$'\n'"${err}"
fi

h=$(new_home timeout)
FAKE_SETUP_SLEEP=30 DOTFILES_APPLY_LIMIT=2 drive "${h}"
if [[ ${rc} == 3 && $(field result) == timeout && $(field remote_log) == "${h}/.cache/dotfiles-apply/"*.log && -z $(field local_log) ]]; then
  ok "上限を超えたら result: timeout と remote_log (exit 3)"
else
  ng "timeout" "rc=${rc}"$'\n'"${out}"$'\n'"${err}"
fi
pkill -KILL -f "${h}" 2>/dev/null

echo "== target.sh"
h=$(new_home gone)
started=$(HOME=${h} FAKE_SETUP_SLEEP=30 bash -l -s -- start <"${src}/target.sh")
gts=$(cut -d' ' -f2 <<<"${started}")
sleep 0.3
pkill -KILL -f "${h}" 2>/dev/null
sleep 0.3
st=$(HOME=${h} bash -l -s -- status "${gts}" <"${src}/target.sh")
if [[ ${st} == GONE ]]; then
  ok "終了コードを書かずに消えた setup は GONE"
else
  ng "GONE" "${started}"$'\n'"${st}"
fi
st=$(HOME=${work}/home-basic bash -l -s -- status "${ts}" <"${src}/target.sh")
if [[ ${st} == "RC 0" ]]; then
  ok "終わったものは RC 0"
else
  ng "RC" "${st}"
fi
st=$(HOME=${h} bash -l -s -- log 20000101-000000 <"${src}/target.sh")
r=$?
if [[ ${r} == 1 && ${st} == NO_LOG ]]; then
  ok "無い時刻の log は NO_LOG で exit 1"
else
  ng "NO_LOG" "r=${r} ${st}"
fi
HOME=${h} bash -l -s -- status 2026-1 <"${src}/target.sh" >/dev/null 2>&1
r1=$?
HOME=${h} bash -l -s -- frob <"${src}/target.sh" >/dev/null 2>&1
r2=$?
if [[ ${r1} == 2 && ${r2} == 2 ]]; then
  ok "時刻の形の誤り・知らないコマンドは exit 2"
else
  ng "target.sh の引数" "r1=${r1} r2=${r2}"
fi

echo "== detached-apply.sh の引数"
bad=0
bash "${src}/detached-apply.sh" >/dev/null 2>&1
[[ $? == 2 ]] || bad=1
bash "${src}/detached-apply.sh" m1 m2 >/dev/null 2>&1
[[ $? == 2 ]] || bad=1
bash "${src}/detached-apply.sh" m1 --frob >/dev/null 2>&1
[[ $? == 2 ]] || bad=1
if [[ ${bad} == 0 ]]; then
  ok "machine が無い・2 つ・知らない option は exit 2"
else
  ng "引数の誤り"
fi

echo
echo "pass=${pass} fail=${fail}"
[[ ${fail} == 0 ]]
