# shellcheck shell=bash
#
# agent-selector の呼び口 (bash)。home には modules/agent-selector.nix が ~/.bashrc の initExtra (対話の bash だけが読む所) に置く。
# 略語 c・cs・a・x と別名 *-selector (modules/bash.nix の alias) は agent-selector <claude|agy|codex> に広がり、この function を呼ぶ。
#
# 対話の bash で、選んだコマンド行を history に入れてから打つ (上矢印で打ち直せる):
#
#   1. selector に --emit-line <一時ファイル> を付けて呼ぶ。selector は起こさず、組み立てた 1 行 (bash と fish のどちらで読んでも
#      同じ引数になる形) を書いて 0 で終わる
#   2. 0 で 1 行があれば history -s で history に入れ、eval で打つ (終了コードは打ったコマンドのもの)。history -s は、打った行
#      (c など) を消してから足す (bash の決まり。HISTCONTROL・HISTIGNORE で入らなかった行は消さない)
#
# - やめた (130)・端末でない (2) など 0 でなければ、何も打たずにその終了コードで返す。0 でもファイルが空 (使い方を出した・1 行に
#   書き表せない引数があって selector が今どおり起こした) なら何も打たない
# - 改行を含む行は history に入れずに打つ (呼んだ行 c などが残る)。HISTTIMEFORMAT の無い bash は HISTFILE に書くときに行で割り、
#   次の bash で別の項目として読む (打ち直すと閉じていない引用符の行になる)。CR・ESC は割れないので入れる
# - 非対話の bash (script・bash -c) では、今どおり selector が起こす
#
# fish は agent-selector.fish、PowerShell は win/powershell/dotfiles.ps1 の function agent-selector (どれも同じ流れ。突き合わせは
# win/runner/tests/claude_parity.rs、振る舞いの試験は nix/tests/agent-selector-history.test.sh と win/powershell/dotfiles.Tests.ps1)。
agent-selector() {
  if [[ $- != *i* ]]; then
    command agent-selector "$@"
    return
  fi
  local file code line
  file=$(command mktemp "${TMPDIR:-/tmp}/agent-selector.XXXXXX") || return 1
  command agent-selector --emit-line "${file}" "$@"
  code=$?
  line=
  if ((code == 0)); then
    line=$(<"${file}")
  fi
  command rm -f -- "${file}"
  if ((code != 0)) || [[ -z ${line} ]]; then
    return "${code}"
  fi
  if [[ ${line} != *$'\n'* ]]; then
    history -s -- "${line}"
  fi
  eval "${line}"
}
