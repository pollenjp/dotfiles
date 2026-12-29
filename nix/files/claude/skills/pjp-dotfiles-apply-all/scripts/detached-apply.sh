#!/usr/bin/env bash
# shellcheck shell=bash
#
# hc の接続先 (Linux・WSL・macOS) 1 台に、dotfiles の setup を回線から切り離して流し、終わるまで待ってログを手元へ拾う。
# 手元 (hc を打つ側。Windows なら Git Bash) で流す。向こうでは隣の target.sh を hc exec の標準入力で流す。
#
#   detached-apply.sh <machine> [--out <dir>] [--no-self-update]
#
# 1 回の hc exec を短く (60 秒ほど) して、線が切れても (手元の回線が変わった・hc の core が立て直った) 待ち直せるようにする。
# setup そのものは向こうで切り離して動くので、線が切れても止まらない。
#
#   1. start: 向こうで setup を起こす。ほかの setup が動いていれば、それが終わるのを待ってから起こす。前に切り離して起こした
#      setup がまだ動いていれば、新しく起こさずにそれを待つ (ADOPT)
#   2. status <時刻>: 終わる (.rc ができる) まで、DOTFILES_APPLY_POLL 秒ごとに見に行く
#   3. log <時刻>: ログを <dir>/<machine>-<時刻>.log へ拾う
#
# hc exec が返らない・知らない出力を返した (lost the line など) ときは、hc machine ls --json の state が connected に戻るのを
# 待って打ち直す (state を読めなければ、DOTFILES_APPLY_POLL 秒待って打ち直す)。全体は DOTFILES_APPLY_LIMIT 秒で打ち切る。
# state を読むのは jq、無ければ pwsh (Git for Windows は jq を同梱せず、Windows では runner の手順 mise-tools が入れるまで無い)。
#
# 環境変数 (試験と、待ち方を変えたいとき):
#   DOTFILES_APPLY_HC     hc のコマンド (既定 hc)
#   DOTFILES_APPLY_POLL   見に行く間隔の秒 (既定 10)
#   DOTFILES_APPLY_LIMIT  全体の上限の秒 (既定 1800)。ログを拾う間だけ 300 秒延ばす
#
# 最後に標準出力へ「名前: 値」の行を出す (途中の様子は標準エラー):
#   machine:    <machine>
#   result:     rc (終わった)・timeout (上限を超えた。向こうで動いているかもしれない)・gone (向こうで殺された)・
#               skip (~/dotfiles/setup が無い)
#   rc:         setup の終了コード (result が rc のとき)
#   started:    <時刻> <起こし方> (systemd-run・setsid・nohup・adopted (前に起こしたものを待った))
#   remote_log: 向こうのログのパス
#   local_log:  拾ったログのパス (拾えたとき)
#   lost_line:  hc exec が返らなかった回数
#
# 終了コード: 0 (result が rc か skip)・3 (timeout)・4 (gone)・2 (引数の誤り)。

set -u -o pipefail

here=$(
  cd -- "$(dirname -- "$0")" &>/dev/null || exit
  pwd -P
)
target_sh=${here}/target.sh
hc=${DOTFILES_APPLY_HC:-hc}
poll=${DOTFILES_APPLY_POLL:-10}
limit=${DOTFILES_APPLY_LIMIT:-1800}

usage() {
  echo "使い方: $(basename "$0") <machine> [--out <dir>] [--no-self-update]"
}

machine=""
out_dir=""
no_self_update=0
while [[ $# -gt 0 ]]; do
  case $1 in
    --out)
      [[ $# -ge 2 ]] || {
        usage >&2
        exit 2
      }
      out_dir=$2
      shift
      ;;
    --no-self-update)
      no_self_update=1
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    -*)
      echo "知らない引数: $1" >&2
      usage >&2
      exit 2
      ;;
    *)
      if [[ -n ${machine} ]]; then
        echo "machine は 1 つだけ渡してください: $1" >&2
        exit 2
      fi
      machine=$1
      ;;
  esac
  shift
done
if [[ -z ${machine} ]]; then
  usage >&2
  exit 2
fi
out_dir=${out_dir:-${TMPDIR:-/tmp}/dotfiles-apply}

deadline=$((SECONDS + limit))
lost=0
ts=""
how=""
remote_log=""
local_log=""
setup_rc=""
said_login=0

say() {
  printf '[%s %s] %s\n' "$(date +%H:%M:%S)" "${machine}" "$*" >&2
}

left() {
  ((SECONDS < deadline))
}

# 向こうで target.sh を流す。$1 は hc exec の --timeout、残りは target.sh の引数。Windows の clone は CRLF のことがあるので CR を落とす。
# start・status は標準エラーも受ける (線が切れたときの hc の {"error":…} は標準エラーに出る。待ち直す記録に載せる)
remote() {
  local t=$1
  shift
  tr -d '\r' <"${target_sh}" | "${hc}" exec --on "${machine}" --timeout "${t}" -i -- bash -l -s -- "$@"
}

# target.sh の出力から、語で始まる最初の行 (bash -l の profile が何か出しても読み飛ばす)
keyword_line() {
  printf '%s\n' "$1" | grep -m1 -E '^(STARTED|ADOPT|BUSY|IDLE|RUNNING|RC|GONE|NO_DOTFILES_SETUP)( |$)'
}

# keyword_line の行より後ろ
after_keyword() {
  printf '%s\n' "$1" | sed -n -E '/^(STARTED|ADOPT|BUSY|IDLE|RUNNING|RC|GONE|NO_DOTFILES_SETUP)( |$)/,$p' | sed 1d
}

machine_state() {
  local js st=""
  js=$("${hc}" machine ls --json 2>/dev/null) || {
    echo unknown
    return
  }
  if command -v jq >/dev/null 2>&1; then
    # Windows の jq は CRLF で書くが、Git Bash の $(…) が末尾の CRLF を落とす
    st=$(printf '%s' "${js}" | jq -r --arg m "${machine}" '[.machines[]? | select(.name == $m) | .state][0] // empty' 2>/dev/null)
  elif command -v pwsh >/dev/null 2>&1; then
    # shellcheck disable=SC2016  # $input・$_・$env:M は pwsh が読む
    st=$(printf '%s' "${js}" | M=${machine} pwsh -NoProfile -NonInteractive -Command \
      '$j = ($input | Out-String) | ConvertFrom-Json; ($j.machines | Where-Object { $_.name -eq $env:M } | Select-Object -First 1).state' 2>/dev/null | tr -d '\r')
  fi
  echo "${st:-unknown}"
}

# hc exec が返らなかった後に、線が戻るのを待つ。上限を超えたら 1
wait_line() {
  local st
  lost=$((lost + 1))
  while :; do
    left || return 1
    sleep "${poll}"
    st=$(machine_state)
    case ${st} in
      connected | unknown) return 0 ;;
      needs_login)
        if [[ ${said_login} == 0 ]]; then
          say "SSH のログインが要る (needs_login)。人が手元の端末で: hc machine login ${machine}"
          said_login=1
        fi
        ;;
    esac
    say "線が戻るのを待つ (state=${st})"
  done
}

# dotfiles-ref.LINT.IfChange(apply-output)
finish() {
  local result=$1 code=0
  {
    echo "machine: ${machine}"
    echo "result: ${result}"
    [[ ${result} == rc ]] && echo "rc: ${setup_rc}"
    [[ -n ${ts} ]] && echo "started: ${ts} ${how}"
    [[ -n ${remote_log} ]] && echo "remote_log: ${remote_log}"
    [[ -n ${local_log} ]] && echo "local_log: ${local_log}"
    echo "lost_line: ${lost}"
  }
  case ${result} in
    timeout) code=3 ;;
    gone) code=4 ;;
  esac
  exit "${code}"
}
# dotfiles-ref.LINT.ThenChange(nix/files/claude/skills/pjp-dotfiles-apply-all/references/run-one.md:apply-output)

# ほかの setup が終わるまで待つ。上限を超えたら 1
wait_idle() {
  local o line
  while :; do
    left || return 1
    sleep "${poll}"
    o=$(remote 60 status 2>&1)
    line=$(keyword_line "${o}")
    case ${line} in
      IDLE) return 0 ;;
      BUSY) ;;
      *)
        say "status が返らない: $(printf '%s' "${o}" | head -n 3)"
        wait_line || return 1
        ;;
    esac
  done
}

# 1. 起こす
start_args=(start)
if [[ ${no_self_update} == 1 ]]; then
  start_args+=(--no-self-update)
fi
while :; do
  left || finish timeout
  o=$(remote 120 "${start_args[@]}" 2>&1)
  line=$(keyword_line "${o}")
  case ${line} in
    NO_DOTFILES_SETUP)
      say "向こうに dotfiles の setup (\$HOME/dotfiles/setup) が無い"
      finish skip
      ;;
    STARTED\ *)
      read -r _ ts how remote_log <<<"${line}"
      say "起こした (${how}): ${remote_log}"
      break
      ;;
    ADOPT\ *)
      read -r _ ts remote_log <<<"${line}"
      how=adopted
      say "前に起こした setup (${ts}) がまだ動いているので、それを待つ"
      break
      ;;
    BUSY)
      say "ほかの setup が動いているので、終わるのを待つ:"
      after_keyword "${o}" >&2
      wait_idle || finish timeout
      ;;
    *)
      say "start が返らない: $(printf '%s' "${o}" | head -n 3)"
      wait_line || finish timeout
      ;;
  esac
done

# 2. 終わるのを待つ
last=""
while :; do
  left || finish timeout
  sleep "${poll}"
  o=$(remote 60 status "${ts}" 2>&1)
  line=$(keyword_line "${o}")
  case ${line} in
    RC\ *)
      setup_rc=${line#RC }
      say "終わった (終了コード ${setup_rc})"
      break
      ;;
    RUNNING)
      cur=$(after_keyword "${o}" | head -n 1)
      if [[ -n ${cur} && ${cur} != "${last}" ]]; then
        say "動いている: ${cur}"
        last=${cur}
      fi
      ;;
    GONE)
      say "終了コードを書かずに消えた (向こうで殺された)"
      finish gone
      ;;
    *)
      say "status が返らない: $(printf '%s' "${o}" | head -n 3)"
      wait_line || finish timeout
      ;;
  esac
done

# 3. ログを拾う (終わった後なので、上限を 300 秒延ばす)
((deadline < SECONDS + 300)) && deadline=$((SECONDS + 300))
mkdir -p "${out_dir}"
dest=${out_dir}/${machine}-${ts}.log
while left; do
  remote 300 log "${ts}" >"${dest}"
  case $? in
    0)
      local_log=${dest}
      break
      ;;
    1)
      say "向こうにログが無い"
      break
      ;;
    *)
      say "log が返らない"
      wait_line || break
      ;;
  esac
done
finish rc
