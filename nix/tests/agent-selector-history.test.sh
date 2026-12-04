#!/usr/bin/env bash
# shellcheck shell=bash
#
# agent-selector の呼び口 (nix/pkgs/agent-selector/shell/ の bash と fish の function agent-selector) を、偽の selector と、
# 擬似端末の上の本物の selector で確かめる。
#
#   bash nix/tests/agent-selector-history.test.sh <agent-selector.sh> <agent-selector.fish> [<agent-selector の実行ファイル>]
#
# flake の checks (agent-selector-history-test) が Nix のサンドボックスで流す。使うのは bash・fish・python3・coreutils だけ。
# 偽の selector は PATH の先頭に置く script で、受けた引数を書き留め、先頭が --emit-line <FILE> なら FILE に FAKE_LINE を書いて
# (0 で終わらないときも書く) FAKE_CODE で終わる。書く行は、試験の shell の function fake-agent (受けた引数を書き留めて 7 で返す) を
# 呼ぶ。3 つ目のパスを渡すと、本物の selector を擬似端末 (python3 の pty) の上で動かし、画面が出たら Enter だけを送って既定の行を
# 選ばせる (PATH に偽の claude を置く)。HOME・TMPDIR・XDG_* は一時ディレクトリにする。
#
# ## 確かめること
#
#   - 対話の bash・fish: selector に --emit-line <一時ファイル> と受けた引数をそのまま渡し、書かれた 1 行を history に入れてから
#     打つ。打たれたコマンドは 1 行のとおりの引数を受け、function の終了コードは打ったコマンドのもの。一時ファイルは消す
#   - 改行を含む行: fish は 1 項目のまま history に入れ、bash は入れずに打つ。CR を含む行はどちらも入れる
#   - selector が 0 でない (やめた 130・端末でない 2): ファイルに行があっても何も打たず history にも入れず、その終了コードで返す。
#     0 でもファイルが空なら何も打たない
#   - 非対話の bash・fish: --emit-line を付けずに selector を呼ぶだけ (selector が起こす)。終了コードは selector のもの
#   - fish の function は fish_indent の形
#   - 本物の selector (3 つ目のパス): 擬似端末で Enter だけ押すと、claude の既定の行 (claude --effort high --model claude-opus-5-5
#     --dangerously-skip-permissions と透過の引数) を bash・fish の history に入れ、偽の claude がその引数を受ける。function は偽の claude の終了コードで返る

set -u -o pipefail

if [[ $# -lt 2 ]]; then
  echo "使い方: $0 <agent-selector.sh> <agent-selector.fish> [<agent-selector の実行ファイル>]" >&2
  exit 2
fi
bash_fn=$(realpath -- "$1")
fish_fn=$(realpath -- "$2")
real_selector=''
if [[ -n ${3:-} ]]; then
  real_selector=$(realpath -- "$3")
fi
for tool in fish fish_indent python3; do
  if ! command -v "${tool}" >/dev/null; then
    echo "見つからない: ${tool}" >&2
    exit 1
  fi
done

work=$(mktemp -d "${TMPDIR:-/tmp}/agent-selector-history-test.XXXXXX")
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
# 期待と実際を比べる。違えば両方を見える形 (printf %q) で出す
same() {
  local name=$1 want=$2 got=$3
  if [[ ${got} == "${want}" ]]; then
    ok "${name}"
  else
    ng "${name}" "want: $(printf '%q' "${want}")"$'\n'"got:  $(printf '%q' "${got}")"
  fi
}

# NUL 区切りのファイルを、| でつないだ字にする (無ければ「(無い)」)
joined() {
  if [[ ! -e $1 ]]; then
    printf '(無い)'
    return
  fi
  local -a items=()
  mapfile -d '' -t items <"$1"
  local IFS='|'
  printf '%s' "${items[*]}"
}

home="${work}/home"
tmpd="${work}/tmp"
logs="${work}/logs"
fake_bin="${work}/fake-bin"
mkdir -p "${home}" "${tmpd}" "${logs}" "${fake_bin}"
export HOME="${home}" TMPDIR="${tmpd}"
export XDG_CONFIG_HOME="${home}/.config" XDG_DATA_HOME="${home}/.local/share" XDG_CACHE_HOME="${home}/.cache"
export FAKE_LOG="${logs}"

# 偽の selector (shebang は $BASH から作る。サンドボックスに /usr/bin/env が無い)
{
  printf '#!%s\n' "${BASH}"
  cat <<'EOF'
printf '%s\0' "$@" >"${FAKE_LOG}/selector-args"
if [[ ${1:-} == --emit-line ]]; then
  printf '%s' "${FAKE_LINE}" >"$2"
fi
exit "${FAKE_CODE}"
EOF
} >"${fake_bin}/agent-selector"
chmod +x "${fake_bin}/agent-selector"

# 試験の中で流す script。bash と fish の function を読み、agent-selector claude -c 'a b' を打って、終了コードと、試験の間に history に
# 入った項目を書き留める。対話の bash (-i) は script の行も 1 行ずつ history に入れる (端末で打った行と同じ)。history -c で空にしてから
# 打つので、history には打った行 agent-selector claude -c 'a b' が入り、function の history -s がそれを選んだ行に置き換える。
# 書き留める行 (最後の行) は history -d -1 で外してから書き出し、run_shell が 1 行 1 項目を NUL 区切りにする (bash は改行を含む項目を
# 入れないので行で割ってよい)。fish は script の行を history に入れず、新しい XDG_DATA_HOME で空から始まり、--null で NUL 区切りに出す
cat >"${work}/inner.bash" <<'EOF'
set -o history
unset HISTFILE
source "${BASH_FN}"
fake-agent() {
  printf '%s\0' "$@" >"${FAKE_LOG}/agent-args"
  return 7
}
history -c
agent-selector claude -c 'a b'
echo "$?" >"${FAKE_LOG}/code"; history -d -1; history -w "${FAKE_LOG}/history.lines"
EOF
cat >"${work}/inner.fish" <<'EOF'
source $FISH_FN
function fake-agent
    printf '%s\0' $argv >$FAKE_LOG/agent-args
    return 7
end
agent-selector claude -c 'a b'
echo $status >$FAKE_LOG/code
builtin history search --null >$FAKE_LOG/history
EOF

# $1 = bash か fish、$2 = interactive か batch。FAKE_LINE・FAKE_CODE は呼ぶ前に決める
run_shell() {
  rm -rf "${logs:?}"/* "${XDG_DATA_HOME}"
  mkdir -p "${XDG_DATA_HOME}"
  local -a flags=()
  if [[ $2 == interactive ]]; then
    flags=(-i)
  fi
  case $1 in
    bash)
      PATH="${fake_bin}:${PATH}" BASH_FN="${bash_fn}" \
        bash --norc --noprofile "${flags[@]}" "${work}/inner.bash" </dev/null >"${logs}/out" 2>"${logs}/err"
      lines_to_nul
      ;;
    fish)
      PATH="${fake_bin}:${PATH}" FISH_FN="${fish_fn}" \
        fish --no-config "${flags[@]}" "${work}/inner.fish" </dev/null >"${logs}/out" 2>"${logs}/err"
      ;;
  esac
}

# bash の HISTFILE (1 行 1 項目) を NUL 区切りの history にする (無ければ作らない)
lines_to_nul() {
  if [[ -e ${logs}/history.lines ]]; then
    tr '\n' '\0' <"${logs}/history.lines" >"${logs}/history"
  fi
}

# history に入れなかったときの history (bash は打った行が残る。fish は空)。$1 = bash か fish
not_added() {
  if [[ $1 == bash ]]; then
    printf '%s' "agent-selector claude -c 'a b'"
  fi
}

# 一時ファイル (TMPDIR の agent-selector.*) が残っていないか
leftovers() {
  local -a found=("${tmpd}"/agent-selector.*)
  if [[ -e ${found[0]} ]]; then
    printf '%s ' "${found[@]}"
  fi
}

for shell in bash fish; do
  echo "${shell}:"

  export FAKE_LINE="fake-agent --effort max 'a b'" FAKE_CODE=0
  run_shell "${shell}" interactive
  args=$(joined "${logs}/selector-args")
  same "${shell}: selector に --emit-line <一時ファイル> と受けた引数を渡す" \
    "--emit-line|${tmpd}/agent-selector.X|claude|-c|a b" "${args/${tmpd}\/agent-selector.??????/${tmpd}/agent-selector.X}"
  same "${shell}: 書かれた 1 行を打ち、打ったコマンドは 1 行のとおりの引数を受ける" "--effort|max|a b" "$(joined "${logs}/agent-args")"
  same "${shell}: 終了コードは打ったコマンドのもの" "7" "$(<"${logs}/code")"
  same "${shell}: 1 行を history に入れる (bash は打った行と置き換える)" "fake-agent --effort max 'a b'" "$(joined "${logs}/history")"
  same "${shell}: 一時ファイルを消す" "" "$(leftovers)"

  export FAKE_LINE=$'fake-agent \'a\nb\' c' FAKE_CODE=0
  run_shell "${shell}" interactive
  same "${shell}: 改行を含む行も打つ" $'a\nb|c' "$(joined "${logs}/agent-args")"
  if [[ ${shell} == fish ]]; then
    same "fish: 改行を含む行は 1 項目のまま history に入れる" $'fake-agent \'a\nb\' c' "$(joined "${logs}/history")"
  else
    same "bash: 改行を含む行は history に入れない (HISTFILE で割れる。打った行が残る)" "$(not_added bash)" "$(joined "${logs}/history")"
  fi

  export FAKE_LINE=$'fake-agent \'a\rb\'' FAKE_CODE=0
  run_shell "${shell}" interactive
  same "${shell}: CR を含む行は history に入れて打つ" $'fake-agent \'a\rb\'' "$(joined "${logs}/history")"
  same "${shell}: CR を含む引数をそのまま受ける" $'a\rb' "$(joined "${logs}/agent-args")"

  for code in 130 2; do
    export FAKE_LINE="fake-agent x" FAKE_CODE=${code}
    run_shell "${shell}" interactive
    same "${shell}: selector が ${code} なら何も打たない" "(無い)" "$(joined "${logs}/agent-args")"
    same "${shell}: selector が ${code} なら history に入れない" "$(not_added "${shell}")" "$(joined "${logs}/history")"
    same "${shell}: selector が ${code} なら終了コードは ${code}" "${code}" "$(<"${logs}/code")"
    same "${shell}: selector が ${code} でも一時ファイルを消す" "" "$(leftovers)"
  done

  export FAKE_LINE="" FAKE_CODE=0
  run_shell "${shell}" interactive
  same "${shell}: 0 でも 1 行が空なら何も打たない" "(無い)" "$(joined "${logs}/agent-args")"
  same "${shell}: 0 で 1 行が空なら終了コードは 0" "0" "$(<"${logs}/code")"
  same "${shell}: 0 で 1 行が空なら history に入れない" "$(not_added "${shell}")" "$(joined "${logs}/history")"

  export FAKE_LINE="fake-agent x" FAKE_CODE=5
  run_shell "${shell}" batch
  same "${shell}: 非対話なら --emit-line を付けずに selector を呼ぶ" "claude|-c|a b" "$(joined "${logs}/selector-args")"
  same "${shell}: 非対話なら終了コードは selector のもの" "5" "$(<"${logs}/code")"
  same "${shell}: 非対話なら何も打たない" "(無い)" "$(joined "${logs}/agent-args")"
done

echo "fish_indent:"
if fish_indent --check "${fish_fn}"; then
  ok "agent-selector.fish は fish_indent の形"
else
  ng "agent-selector.fish は fish_indent の形 (fish_indent -w で直す)"
fi

if [[ -n ${real_selector} ]]; then
  echo "本物の selector (擬似端末):"
  real_bin="${work}/real-bin"
  mkdir -p "${real_bin}"
  ln -s "${real_selector}" "${real_bin}/agent-selector"
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
printf '%s\0' "$@" >"${FAKE_LOG}/claude-args"
exit 3
EOF
  } >"${real_bin}/claude"
  chmod +x "${real_bin}/claude"

  # 擬似端末で shell を起こし、selector の見出しが出たら Enter を送る。終わるまで待って、その終了コードで終わる
  cat >"${work}/drive.py" <<'EOF'
import fcntl, os, pty, select, struct, sys, termios, time

pid, fd = pty.fork()
if pid == 0:
    os.execvp(sys.argv[1], sys.argv[1:])
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 100, 0, 0))
seen = b""
sent = False
deadline = time.monotonic() + 60
while True:
    if time.monotonic() > deadline:
        os.kill(pid, 9)
        sys.stderr.write("時間切れ。画面: %r\n" % seen[-2000:])
        sys.exit(124)
    ready, _, _ = select.select([fd], [], [], 0.2)
    if ready:
        try:
            data = os.read(fd, 4096)
        except OSError:
            break
        if not data:
            break
        seen += data
    if not sent and b"agent-selector claude" in seen:
        os.write(fd, b"\r")
        sent = True
_, status = os.waitpid(pid, 0)
with open(os.environ["FAKE_LOG"] + "/screen", "wb") as f:
    f.write(seen)
sys.exit(os.waitstatus_to_exitcode(status))
EOF

  for shell in bash fish; do
    rm -rf "${logs:?}"/* "${XDG_DATA_HOME}"
    mkdir -p "${XDG_DATA_HOME}"
    case ${shell} in
      bash) cmd=(bash --norc --noprofile -i "${work}/inner.bash") ;;
      fish) cmd=(fish --no-config -i "${work}/inner.fish") ;;
    esac
    # 偽の selector を外し、本物と偽の claude を PATH に置く
    PATH="${real_bin}:${PATH}" BASH_FN="${bash_fn}" FISH_FN="${fish_fn}" \
      python3 "${work}/drive.py" "${cmd[@]}" </dev/null >"${logs}/drive-out" 2>"${logs}/drive-err"
    drive=$?
    lines_to_nul
    same "${shell}: 擬似端末の shell が終わる" "0" "${drive}"
    same "${shell}: Enter だけで、偽の claude が既定の引数と透過の引数を受ける" \
      "--effort|high|--model|claude-opus-5-5|--dangerously-skip-permissions|-c|a b" "$(joined "${logs}/claude-args")"
    same "${shell}: function は偽の claude の終了コードで返る" "3" "$(cat "${logs}/code" 2>/dev/null)"
    same "${shell}: history に、選んだ行 (bash と fish で同じ字) が入る" \
      "claude --effort high --model claude-opus-5-5 --dangerously-skip-permissions -c 'a b'" "$(joined "${logs}/history")"
    if [[ ${drive} -ne 0 ]]; then
      echo "       stderr: $(cat "${logs}/drive-err")"
    fi
  done
fi

echo
echo "pass=${pass} fail=${fail}"
if [[ ${fail} -gt 0 ]]; then
  exit 1
fi
