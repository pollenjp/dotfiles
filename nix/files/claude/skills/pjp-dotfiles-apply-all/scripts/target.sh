#!/usr/bin/env bash
# shellcheck shell=bash
#
# 適用する先 (Linux・WSL・macOS) で動き、dotfiles の setup (`~/dotfiles/setup --self-update --update`) を回線から
# 切り離して起こす・様子を返す・ログを返す。手元の detached-apply.sh が、hc exec の標準入力に渡して流す:
#
#   hc exec --on <machine> -i -- bash -l -s -- <コマンド> [<時刻>] < target.sh
#
# 置かずに標準入力で渡すのは、先に何も入れずに済ませるため (先の dotfiles の clone の版によらない)。bash 3.2 (macOS) で動く形で書く。
#
# コマンドと、1 行目に出すもの (detached-apply.sh はこの語で読む。変えるなら両方を直す):
#
#   start [--no-self-update]
#                  setup が動いていなければ起こす。--no-self-update を渡すと --update のみ流す (既定は --self-update --update)。
#                    STARTED <時刻> <起こし方> <ログ>   起こした。起こし方は systemd-run・setsid・nohup
#                    ADOPT <時刻> <ログ>               前に切り離して起こした setup がまだ動いている。新しく起こさない
#                    BUSY                              ほかの setup (手で打ったもの・home-manager switch) が動いている。
#                                                      2 行目から、その pid と command
#                    NO_DOTFILES_SETUP                 ~/dotfiles/setup が無い
#   status         IDLE か BUSY (2 行目から pid と command)
#   status <時刻>  RC <終了コード>    終わった
#                  RUNNING            動いている。2 行目にログの最後の行
#                  GONE               終了コードを書かずに消えた (再起動・user の manager の停止などで殺された)
#   log <時刻>     ログをそのまま出す。無ければ NO_LOG で exit 1
#
# 置き場所: ~/.cache/dotfiles-apply/<時刻>.log (setup の stdout と stderr)・<時刻>.rc (終了コード)。<時刻> は YYYYMMDD-HHMMSS。
# 30 日より古いものは start が消す。
#
# 起こし方 (回線が切れても・hc の core が立て直っても、setup が道連れにならない形):
#   - systemd の linger があり、systemd-run --user が通れば、user の manager の transient unit (dotfiles-apply-<時刻>) にする。
#     linger が無いと、最後のログインが閉じたとき (線が切れたとき) に user の manager ごと止まるので使わない
#   - 次に setsid nohup (新しい session。hc exec が終わるときに送る signal が届かない)
#   - setsid の無い macOS は、job control を入れて nohup (新しい process group)
#
# 終了コード: 0 (上の語を出した)・1 (log でログが無い)・2 (引数の誤り)。

set -u -o pipefail

main() {
  dir=${HOME}/.cache/dotfiles-apply
  setup=${HOME}/dotfiles/setup
  case ${1-} in
    start)
      shift
      cmd_start "$@"
      ;;
    status)
      if [[ $# -ge 2 ]]; then
        check_ts "$2" || return 2
        cmd_status_ts "$2"
      else
        cmd_status
      fi
      ;;
    log)
      [[ $# -ge 2 ]] || {
        echo "log に時刻を渡してください" >&2
        return 2
      }
      check_ts "$2" || return 2
      cmd_log "$2"
      ;;
    *)
      echo "使い方: bash -l -s -- start | status [<時刻>] | log <時刻>" >&2
      return 2
      ;;
  esac
}

check_ts() {
  if [[ ! $1 =~ ^[0-9]{8}-[0-9]{6}$ ]]; then
    echo "時刻の形が違います (YYYYMMDD-HHMMSS): $1" >&2
    return 2
  fi
}

# 自分の process を「pid argv0 argv1 argv2 …」で 1 行ずつ出す (Linux・macOS の ps)
procs() {
  ps -A -o uid=,pid=,args= | awk -v me="$(id -u)" '$1 == me { $1 = ""; sub(/^ /, ""); print }'
}

# 動いている setup (と、その下の home-manager switch) の pid と command を 1 行ずつ出す。無ければ 1。
# command の字の一部 (pgrep -f) では見ない。setup のパスを引数の文に含む process (プロンプトにその字を書いた claude・
# vim ~/dotfiles/setup など) まで数えてしまう。shell の argv1 が setup (スクリプトとして起こした形) か、argv0 が setup のものだけ。
# この script は bash -l -s で動くので数えない
busy() {
  local list
  list=$(procs | awk '
    function is_setup(a) { return a ~ /(^|\/)dotfiles\/setup$/ || a ~ /\/nix\/scripts\/setup\.sh$/ }
    function is_hm(a) { return a ~ /(^|\/)home-manager$/ }
    function is_sh(a) { return a ~ /(^|\/)(ba|z|da|k)?sh$/ }
    is_setup($2) || (is_sh($2) && is_setup($3)) { print; next }
    (is_hm($2) && $3 == "switch") || (is_sh($2) && is_hm($3) && $4 == "switch") { print }
  ')
  [[ -n ${list} ]] || return 1
  printf '%s\n' "${list}"
}

# 時刻 $1 の切り離した setup がまだ動いているか。start が起こした包みの shell (bash -lc "<setup> … ><ログ> …") を argv で見る
job_alive() {
  procs | awk -v want="dotfiles-apply/$1.log" '
    $2 ~ /(^|\/)bash$/ && $3 == "-lc" && index($0, want) { found = 1 }
    END { exit !found }
  '
}

# 前に切り離して起こし、まだ終わっていない setup の時刻 (いくつもあれば最も新しいもの。名前の順が時刻の順)
own_running() {
  local f ts found=""
  for f in "${dir}"/*.log; do
    [[ -e ${f} ]] || continue
    ts=$(basename "${f}" .log)
    [[ -e ${dir}/${ts}.rc ]] && continue
    job_alive "${ts}" && found=${ts}
  done
  [[ -n ${found} ]] || return 1
  echo "${found}"
}

cmd_start() {
  local list ts log rc job how setup_args="--self-update --update"
  if [[ $# -gt 0 ]]; then
    case $1 in
      --no-self-update)
        setup_args="--update"
        shift
        ;;
      *)
        echo "start の知らない引数です: $1" >&2
        return 2
        ;;
    esac
  fi
  if [[ $# -gt 0 ]]; then
    echo "start の余分な引数です: $*" >&2
    return 2
  fi
  if [[ ! -x ${setup} ]]; then
    echo NO_DOTFILES_SETUP
    return 0
  fi
  mkdir -p "${dir}"
  find "${dir}" -type f -mtime +30 -exec rm -f {} + 2>/dev/null
  if list=$(busy); then
    if ts=$(own_running); then
      echo "ADOPT ${ts} ${dir}/${ts}.log"
    else
      echo BUSY
      printf '%s\n' "${list}"
    fi
    return 0
  fi
  ts=$(date +%Y%m%d-%H%M%S)
  log=${dir}/${ts}.log
  rc=${dir}/${ts}.rc
  # 終了コードは .rc.tmp に書いてから名前を変える (status が書きかけを読まない)
  job="NO_COLOR=1 $(printf '%q' "${setup}") ${setup_args} >$(printf '%q' "${log}") 2>&1 </dev/null; echo \$? >$(printf '%q' "${rc}.tmp"); mv $(printf '%q' "${rc}.tmp") $(printf '%q' "${rc}")"
  if [[ $(loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null) == yes ]] \
    && command -v systemd-run >/dev/null 2>&1 \
    && systemd-run --user --collect --quiet --unit "dotfiles-apply-${ts}" \
      --description "dotfiles setup ${setup_args} (${ts})" bash -lc "${job}" </dev/null >/dev/null 2>&1; then
    how=systemd-run
  elif command -v setsid >/dev/null 2>&1; then
    setsid nohup bash -lc "${job}" </dev/null >/dev/null 2>&1 &
    how=setsid
  else
    set -m
    nohup bash -lc "${job}" </dev/null >/dev/null 2>&1 &
    set +m
    how="nohup"
  fi
  echo "STARTED ${ts} ${how} ${log}"
}

cmd_status() {
  local list
  if list=$(busy); then
    echo BUSY
    printf '%s\n' "${list}"
  else
    echo IDLE
  fi
}

cmd_status_ts() {
  local ts=$1
  if [[ -e ${dir}/${ts}.rc ]]; then
    echo "RC $(cat "${dir}/${ts}.rc")"
  elif job_alive "${ts}"; then
    echo RUNNING
    tail -n 1 "${dir}/${ts}.log" 2>/dev/null
  elif [[ -e ${dir}/${ts}.rc ]]; then
    # job_alive を見ている間に終わった
    echo "RC $(cat "${dir}/${ts}.rc")"
  else
    echo GONE
  fi
}

cmd_log() {
  if [[ -e ${dir}/$1.log ]]; then
    cat "${dir}/$1.log"
  else
    echo NO_LOG
    return 1
  fi
}

# 標準入力から読まれるので、関数を全部読み終えてから最後の行で main を呼ぶ (中のコマンドが残りの script を読まないように)。
# 終了コードは main のもの
main "$@"
