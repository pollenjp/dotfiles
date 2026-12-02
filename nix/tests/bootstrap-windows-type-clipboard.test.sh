#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-windows-type-clipboard.sh の振る舞いを、使い捨ての HOME と
# 偽の pwsh.exe / wslpath で確かめる。
#
#   bash nix/tests/bootstrap-windows-type-clipboard.test.sh [<script のパス>]
#
# flake の checks (bootstrap-windows-type-clipboard-test) が Nix のサンドボックスで流す。
# CI の `nix flake check` もこれを通る。使うのは bash・jq・coreutils・grep・sed だけ。
#
# ## 確かめること
#
#   - 配らないマシン・type-clipboard を入れないマシン (windows-files.json の typeClipboard が false か、
#     その欄が無い前の世代)・Install-TypeClipboard.ps1 が無いときは pwsh.exe を呼ばずに飛ばす
#   - pwsh.exe が無い・失敗する・こちらの出力を返さないときは、手で打つコマンドを出して exit 0
#   - -Check が 0 なら 1 行だけ。1 なら ⚠ で囲んだ注意・状態・揃えるコマンド (動いていたら窓を閉じる) を出す
#   - -Check が 3 (入っていない) なら -IfMissing で入れる。入れられなければ ⚠ で囲んで知らせる
#   - どれも exit 0。--apply は -Check を付けずに流し、失敗なら exit 1。端末でなければ色を付けない
#   - setup から走るとき (DOTFILES_SETUP_WARNINGS がある) は、⚠ の見出しと揃えるコマンド
#     (確かめられないときは手で打つコマンド) を setup の最後のまとめ用のファイルにも残す
#
# ## 本物の pwsh.exe を見せない
#
# WSL では PATH に本物の pwsh.exe と wslpath がある。見えると本物の Windows で exe を落として置きうるので、
# 要るコマンドだけを symlink で並べた PATH で流す (bootstrap-windows-herdr-app.test.sh と同じ作り)。
# 偽の pwsh.exe と wslpath の shebang は $BASH から作る (サンドボックスに /usr/bin/env が無い)。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-windows-type-clipboard.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-windows-type-clipboard-test.XXXXXX")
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

dir='C:\Users\u\AppData\Local\Programs\type-clipboard'
v='0.1.0'

# Install-TypeClipboard.ps1 -Check の出力 (古い版が入っているとき)
check_out="type-clipboard (GitHub の Release、${dir})
  入っている版     : 0.0.9
⚠ 固定した版       : ${v} → 入れ替える (上げる)
  スタートメニュー : あり
⚠️ 固定した版と揃っていない → Install-TypeClipboard で揃える ⚠️"

# Install-TypeClipboard.ps1 -Check の出力 (揃っているとき)
synced_out="type-clipboard (GitHub の Release、${dir})
  入っている版     : ${v}
  固定した版       : ${v} → そのまま
  スタートメニュー : あり
揃っている"

# Install-TypeClipboard.ps1 -Check の出力 (入っていないとき)
missing_out="type-clipboard (GitHub の Release、${dir})
  入っている版     : 入っていない
⚠ 固定した版       : ${v} → 入れる
⚠ スタートメニュー : 無し → 作る
⚠️ type-clipboard が入っていない → Install-TypeClipboard で入れる ⚠️"

# Install-TypeClipboard.ps1 -IfMissing が入れ終えたときの出力
installed_out="落とす: https://github.com/pollenjp/type-clipboard/releases/download/v${v}/type-clipboard.exe
置いた: ${dir}\\type-clipboard.exe
ショートカットを置いた: C:\\Users\\u\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\type-clipboard.lnk

type-clipboard (GitHub の Release、${dir})
  入っている版     : ${v}
  固定した版       : ${v} → そのまま
  スタートメニュー : あり
揃った"

# 要るコマンドだけを並べた PATH (pwsh.exe と wslpath は入れない)
sys_bin="${work}/sys-bin"
mkdir -p "${sys_bin}"
for c in env jq grep sed tr cat head tail od mkdir mktemp mv rm dirname basename chmod timeout; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
done

# 1 ケースぶんの HOME を作る。
#   $1: 名前、$2: windows-files.json の中身 (空なら作らない。@WIN@ は配り先に置き換える)
#   $3: 1 なら Install-TypeClipboard.ps1 を配った状態にする
# 配り先 (Windows のホームに見立てる) は <HOME>/win。
new_home() {
  local h="${work}/$1"
  mkdir -p "${h}/.local/state/dotfiles" "${h}/bin" "${h}/win"
  if [[ -n $2 ]]; then
    printf '%s\n' "${2//@WIN@/${h}/win}" >"${h}/.local/state/dotfiles/windows-files.json"
  fi
  if [[ $3 == 1 ]]; then
    mkdir -p "${h}/win/.config/powershell"
    printf '# Install-TypeClipboard.ps1\n' >"${h}/win/.config/powershell/Install-TypeClipboard.ps1"
  fi
  # 偽の pwsh.exe。引数を記録し、出力を行ごとに CRLF で出して終わる。
  # -IfMissing の呼び出しは FAKE_PWSH_OUT2 / FAKE_PWSH_RC2、ほかは FAKE_PWSH_OUT / FAKE_PWSH_RC を使う
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
printf '%s\n' "$*" >>"${HOME}/pwsh-calls"
case "$*" in
  *-IfMissing*)
    out=${FAKE_PWSH_OUT2-}
    rc=${FAKE_PWSH_RC2:-0}
    ;;
  *)
    out=${FAKE_PWSH_OUT-}
    rc=${FAKE_PWSH_RC:-0}
    ;;
esac
if [[ -n ${out} ]]; then
  while IFS= read -r l; do printf '%s\r\n' "${l}"; done <<<"${out}"
fi
exit "${rc}"
EOF
  } >"${h}/bin/pwsh.exe"
  # 偽の wslpath。-w <パス> を C:\fake\<ファイル名> にする
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
[[ $1 == -w ]] || exit 1
printf 'C:\\fake\\%s\n' "${2##*/}"
EOF
  } >"${h}/bin/wslpath"
  chmod +x "${h}/bin/pwsh.exe" "${h}/bin/wslpath"
  echo "${h}"
}

# $1: HOME、$2: 1 なら偽の pwsh.exe を PATH に置かない、残り: script の引数。
# 環境変数 (FAKE_PWSH_*) は呼び出し側で付ける。
run() {
  local h=$1 nopwsh=$2
  shift 2
  local path="${h}/bin:${sys_bin}"
  if [[ ${nopwsh} == 1 ]]; then
    path="${h}/bin-nopwsh:${sys_bin}"
    mkdir -p "${h}/bin-nopwsh"
    ln -sf "${h}/bin/wslpath" "${h}/bin-nopwsh/wslpath"
  fi
  env HOME="${h}" PATH="${path}" "${BASH}" "${script}" "$@" >"${h}/out" 2>"${h}/err"
  echo $? >"${h}/rc"
}

rc() { cat "$1/rc"; }
outerr() { cat "$1/out" "$1/err"; }
# 判定の grep -q はパイプで受けず、ファイルを直に読む (pjp-shell-traps の SIGPIPE と pipefail)。
# $1: ケースのディレクトリ、残り: grep の引数
seen() {
  local d=$1
  shift
  grep -q "$@" "${d}/out" "${d}/err"
}
pwsh_called() { [[ -s $1/pwsh-calls ]]; }
calls() { cat "$1/pwsh-calls" 2>/dev/null; }
# pwsh.exe の呼び出しの記録 (1 回 1 行) に、grep の引数で合う行があるか。記録が無ければ合わない
called() {
  local h=$1
  shift
  grep -qs "$@" "${h}/pwsh-calls"
}
# 最後の pwsh.exe の呼び出しが、grep の引数で合うか
called_last() {
  local h=$1
  shift
  grep -q "$@" <<<"$(tail -n 1 "${h}/pwsh-calls" 2>/dev/null)"
}
ncalls() { calls "$1" | grep -c ''; }
warn_lines() { outerr "$1" | grep -c '⚠️'; }

state_on='{"enable":true,"typeClipboard":true,"version":1,"windowsHome":"@WIN@"}'
state_tc_off='{"enable":true,"typeClipboard":false,"version":1,"windowsHome":"@WIN@"}'
state_tc_absent='{"enable":true,"version":1,"windowsHome":"@WIN@"}'
state_off='{"enable":false,"typeClipboard":false,"version":1,"windowsHome":null}'

echo "== bootstrap-windows-type-clipboard.sh: ${script}"

# 1. 状態ファイルが無い: 飛ばす
h=$(new_home t1 "" 1)
run "${h}" 0
if [[ $(rc "${h}") == 0 ]] && ! pwsh_called "${h}" && seen "${h}" '飛ばします'; then
  ok "windows-files.json が無ければ pwsh.exe を呼ばずに飛ばす"
else
  ng "状態ファイルが無い" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 2. enable = false: 飛ばす
h=$(new_home t2 "${state_off}" 1)
run "${h}" 0
if [[ $(rc "${h}") == 0 ]] && ! pwsh_called "${h}" && seen "${h}" '配りません'; then
  ok "enable = false なら pwsh.exe を呼ばずに飛ばす"
else
  ng "enable = false" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 3. typeClipboard = false: 飛ばす (option の名前を出す)
h=$(new_home t3 "${state_tc_off}" 1)
run "${h}" 0
if [[ $(rc "${h}") == 0 ]] && ! pwsh_called "${h}" && seen "${h}" -F 'dotfiles.wsl.windowsFiles.typeClipboard.enable = false'; then
  ok "typeClipboard = false なら pwsh.exe を呼ばずに飛ばす"
else
  ng "typeClipboard = false" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 4. typeClipboard の欄が無い (option を足す前の世代の windows-files.json): 入れないマシンとして飛ばす
h=$(new_home t4 "${state_tc_absent}" 1)
run "${h}" 0
if [[ $(rc "${h}") == 0 ]] && ! pwsh_called "${h}" && seen "${h}" -F 'dotfiles.wsl.windowsFiles.typeClipboard.enable = false'; then
  ok "typeClipboard の欄が無ければ (前の世代) 入れないマシンとして飛ばす"
else
  ng "typeClipboard の欄が無い" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 5. Install-TypeClipboard.ps1 が配られていない: 飛ばす
h=$(new_home t5 "${state_on}" 0)
run "${h}" 0
if [[ $(rc "${h}") == 0 ]] && ! pwsh_called "${h}" && seen "${h}" 'まだ配られていません'; then
  ok "Install-TypeClipboard.ps1 が配られていなければ飛ばす"
else
  ng "Install-TypeClipboard.ps1 が無い" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 6. pwsh.exe が無い: 手で打つコマンドを出して exit 0
h=$(new_home t6 "${state_on}" 1)
run "${h}" 1
if [[ $(rc "${h}") == 0 ]] && seen "${h}" -F 'Install-TypeClipboard -Check'; then
  ok "pwsh.exe が無ければ手で打つコマンドを出して exit 0"
else
  ng "pwsh.exe が無い" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 7. pwsh.exe が失敗する (interop が落ちている): 手で打つコマンドを出して exit 0
h=$(new_home t7 "${state_on}" 1)
FAKE_PWSH_RC=126 FAKE_PWSH_OUT='' run "${h}" 0
if [[ $(rc "${h}") == 0 ]] && seen "${h}" -F 'Install-TypeClipboard -Check' && seen "${h}" '確かめられませんでした'; then
  ok "pwsh.exe が失敗したら手で打つコマンドを出して exit 0"
else
  ng "pwsh.exe が失敗する" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 8. 揃っている (-Check が 0): 1 行だけで ⚠ は出さない。pwsh.exe は -NoProfile と -Check で、配った場所を渡す
h=$(new_home t8 "${state_on}" 1)
FAKE_PWSH_RC=0 FAKE_PWSH_OUT="${synced_out}" run "${h}" 0
if [[ $(rc "${h}") == 0 && $(warn_lines "${h}") == 0 ]] && seen "${h}" '揃っています' \
  && called "${h}" -- '-NoProfile' && called "${h}" -- '-Check' \
  && called "${h}" -F 'C:\fake\Install-TypeClipboard.ps1' && [[ $(ncalls "${h}") == 1 ]]; then
  ok "揃っていれば 1 行だけ出して exit 0 (pwsh.exe は -NoProfile -Check、配った場所を渡す)"
else
  ng "揃っている" "rc=$(rc "${h}") calls=$(calls "${h}") $(outerr "${h}")"
fi

# 8b. スクリプトが exit まで届かずに終わっても成功扱いにしない: 呼ぶ前に $LASTEXITCODE を 2 にしておく
# shellcheck disable=SC2016 # PowerShell の $global:… を文字のまま探す
if called "${h}" -F '$global:LASTEXITCODE = 2; &'; then
  ok "pwsh.exe には、スクリプトを呼ぶ前に \$LASTEXITCODE を 2 にするコマンドを渡す"
else
  ng "\$LASTEXITCODE を先に 2 にしていない" "calls=$(calls "${h}")"
fi

# 9. 差がある (-Check が 1): ⚠ で上下を囲み、状態と揃えるコマンドと、動いていたら閉じることを出す。setup は止めない
h=$(new_home t9 "${state_on}" 1)
FAKE_PWSH_RC=1 FAKE_PWSH_OUT="${check_out}" run "${h}" 0
if [[ $(rc "${h}") == 0 && $(warn_lines "${h}") -ge 2 ]] && seen "${h}" '揃っていません' \
  && seen "${h}" -F "⚠ 固定した版       : ${v} → 入れ替える (上げる)" \
  && seen "${h}" -F -- 'bootstrap-windows-type-clipboard.sh --apply' && seen "${h}" -F 'PowerShell: Install-TypeClipboard' \
  && seen "${h}" -F '窓を閉じる' && [[ $(ncalls "${h}") == 1 ]]; then
  ok "差があれば ⚠ で囲んだ注意と状態と揃えるコマンドを出して exit 0 (入れ替えはしない)"
else
  ng "差がある" "rc=$(rc "${h}") warn_lines=$(warn_lines "${h}") calls=$(calls "${h}") $(outerr "${h}")"
fi
if ! seen "${h}" -F '揃っていない → Install-TypeClipboard'; then
  ok "PowerShell の締めの 1 行は、枠の揃えるコマンドと重なるので出さない"
else
  ng "締めの 1 行が重なっている" "$(outerr "${h}")"
fi
if ! seen "${h}" $'\e\['; then
  ok "端末でなければ色 (エスケープ) を付けない"
else
  ng "端末でないのに色が付いている" "$(outerr "${h}" | od -c | head -5)"
fi
if ! seen "${h}" $'\r'; then
  ok "pwsh.exe の CRLF は落として出す"
else
  ng "CR が残っている" "$(outerr "${h}" | od -c | head -5)"
fi

# 10. -Check が 1 でも、こちらの出力が無い (スクリプトが壊れている等): 差とは扱わず、手で打つコマンドを出す
h=$(new_home t10 "${state_on}" 1)
FAKE_PWSH_RC=1 FAKE_PWSH_OUT='The term is not recognized as a name of a cmdlet' run "${h}" 0
if [[ $(rc "${h}") == 0 && $(warn_lines "${h}") == 0 ]] && seen "${h}" '確かめられませんでした' \
  && seen "${h}" -F 'Install-TypeClipboard -Check'; then
  ok "-Check の出力が来なければ差とは扱わず、手で打つコマンドを出して exit 0"
else
  ng "出力が来ない" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 11. 入っていない (-Check が 3): -IfMissing で入れる。入ったら ⚠ は出さない
h=$(new_home t11 "${state_on}" 1)
FAKE_PWSH_RC=3 FAKE_PWSH_OUT="${missing_out}" FAKE_PWSH_RC2=0 FAKE_PWSH_OUT2="${installed_out}" run "${h}" 0
if [[ $(rc "${h}") == 0 && $(warn_lines "${h}") == 0 && $(ncalls "${h}") == 2 ]] && seen "${h}" '入れました' \
  && called_last "${h}" -- '-IfMissing' && ! called_last "${h}" -- '-Check'; then
  ok "入っていなければ -IfMissing で入れて exit 0"
else
  ng "入っていない → 入れる" "rc=$(rc "${h}") calls=$(calls "${h}") $(outerr "${h}")"
fi

# 12. 入っていないので入れようとしたが失敗: ⚠ で囲んで知らせる。setup は止めない
h=$(new_home t12 "${state_on}" 1)
FAKE_PWSH_RC=3 FAKE_PWSH_OUT="${missing_out}" FAKE_PWSH_RC2=1 FAKE_PWSH_OUT2='SHA-256 が固定した値と合わないので置かない (何も変えていない)' run "${h}" 0
if [[ $(rc "${h}") == 0 && $(warn_lines "${h}") -ge 2 ]] && seen "${h}" '入れられませんでした' \
  && seen "${h}" -F 'SHA-256 が固定した値と合わない' && seen "${h}" -F -- 'bootstrap-windows-type-clipboard.sh --apply'; then
  ok "入れられなければ ⚠ で囲んで知らせて exit 0"
else
  ng "入れられない" "rc=$(rc "${h}") warn_lines=$(warn_lines "${h}") $(outerr "${h}")"
fi

# 13. -Check が 3 でも、こちらの出力が無い: 入れには行かず、手で打つコマンドを出す
h=$(new_home t13 "${state_on}" 1)
FAKE_PWSH_RC=3 FAKE_PWSH_OUT='Exec format error' run "${h}" 0
if [[ $(rc "${h}") == 0 && $(ncalls "${h}") == 1 ]] && seen "${h}" '確かめられませんでした' \
  && seen "${h}" -F 'Install-TypeClipboard -Check'; then
  ok "-Check が 3 でも出力が来なければ、入れずに手で打つコマンドを出す"
else
  ng "3 だが出力が来ない" "rc=$(rc "${h}") calls=$(calls "${h}") $(outerr "${h}")"
fi

# 14. --apply: -Check も -IfMissing も付けずに流す。成功なら exit 0
h=$(new_home t14 "${state_on}" 1)
FAKE_PWSH_RC=0 FAKE_PWSH_OUT="揃った" run "${h}" 0 --apply
if [[ $(rc "${h}") == 0 ]] && pwsh_called "${h}" && ! called "${h}" -- '-Check' \
  && ! called "${h}" -- '-IfMissing' && called "${h}" -F 'C:\fake\Install-TypeClipboard.ps1' \
  && seen "${h}" '揃いました'; then
  ok "--apply は -Check を付けずに流し、成功なら exit 0"
else
  ng "--apply 成功" "rc=$(rc "${h}") calls=$(calls "${h}") $(outerr "${h}")"
fi

# 15. --apply が失敗: exit 1 (手で流すものなので失敗を返す)
h=$(new_home t15 "${state_on}" 1)
FAKE_PWSH_RC=1 FAKE_PWSH_OUT="type-clipboard.exe が動いていて置き換えられない" run "${h}" 0 --apply
if [[ $(rc "${h}") == 1 ]] && seen "${h}" '揃いませんでした'; then
  ok "--apply が失敗したら exit 1"
else
  ng "--apply 失敗" "rc=$(rc "${h}") $(outerr "${h}")"
fi

# 16. --apply でも、type-clipboard を入れないマシンなら pwsh.exe を呼ばずに飛ばす
h=$(new_home t16 "${state_tc_off}" 1)
run "${h}" 0 --apply
if [[ $(rc "${h}") == 0 ]] && ! pwsh_called "${h}"; then
  ok "--apply でも、入れないマシンなら pwsh.exe を呼ばずに飛ばす"
else
  ng "--apply で入れないマシン" "rc=$(rc "${h}") calls=$(calls "${h}") $(outerr "${h}")"
fi

# 17. pwsh.exe の出力に色のエスケープが混ざっていても、取り除いてから枠に入れる
h=$(new_home t17 "${state_on}" 1)
FAKE_PWSH_RC=1 FAKE_PWSH_OUT="type-clipboard (GitHub の Release、${dir})"$'\n\e[33m⚠ スタートメニュー : 無し → 作る\e[0m' run "${h}" 0
if [[ $(rc "${h}") == 0 ]] && ! seen "${h}" $'\e' && seen "${h}" -F '⚠ スタートメニュー : 無し → 作る'; then
  ok "pwsh.exe の色のエスケープは取り除いて出す"
else
  ng "エスケープが残る" "rc=$(rc "${h}") $(outerr "${h}" | od -c | head -8)"
fi

# 18. setup から走るとき (DOTFILES_SETUP_WARNINGS がある): 差があれば、⚠ の見出しと揃えるコマンドを
#     まとめ用に残す (状態の表は残さない。その場の ⚠ の枠には出ている)
h=$(new_home t18 "${state_on}" 1)
DOTFILES_SETUP_WARNINGS="${h}/warnings" FAKE_PWSH_RC=1 FAKE_PWSH_OUT="${check_out}" run "${h}" 0
if [[ $(rc "${h}") == 0 && $(head -n 1 "${h}/warnings" 2>/dev/null) == 'Windows の type-clipboard が、dotfiles で固定した版と揃っていません' ]] \
  && grep -qE '^[[:space:]]+揃えるには.*窓を閉じる' "${h}/warnings" \
  && grep -qE '^[[:space:]]+WSL: .*/bootstrap-windows-type-clipboard\.sh --apply$' "${h}/warnings" \
  && grep -qE '^[[:space:]]+PowerShell: Install-TypeClipboard$' "${h}/warnings" \
  && ! grep -q '入っている版' "${h}/warnings"; then
  ok "setup から走るとき、差があれば ⚠ の見出しと揃えるコマンドをまとめ用に残す"
else
  ng "差をまとめ用に残す" "rc=$(rc "${h}") warnings=$(cat "${h}/warnings" 2>/dev/null)"
fi

# 19. 入れられなかったときも、⚠ の見出し (終了コードつき) と揃えるコマンドを残す
h=$(new_home t19 "${state_on}" 1)
DOTFILES_SETUP_WARNINGS="${h}/warnings" FAKE_PWSH_RC=3 FAKE_PWSH_OUT="${missing_out}" FAKE_PWSH_RC2=1 \
  FAKE_PWSH_OUT2='落とせなかった: The remote name could not be resolved' run "${h}" 0
if [[ $(rc "${h}") == 0 && $(head -n 1 "${h}/warnings" 2>/dev/null) == 'Windows に type-clipboard を入れられませんでした (終了コード 1)' ]] \
  && grep -qE '^[[:space:]]+WSL: .*/bootstrap-windows-type-clipboard\.sh --apply$' "${h}/warnings"; then
  ok "入れられなければ、⚠ の見出しと揃えるコマンドをまとめ用に残す"
else
  ng "入れられないときのまとめ" "rc=$(rc "${h}") warnings=$(cat "${h}/warnings" 2>/dev/null)"
fi

# 20. 揃っている・入れられた・入れないマシンのときは、まとめ用には何も残さない
h=$(new_home t20 "${state_on}" 1)
DOTFILES_SETUP_WARNINGS="${h}/warnings" FAKE_PWSH_RC=3 FAKE_PWSH_OUT="${missing_out}" FAKE_PWSH_RC2=0 \
  FAKE_PWSH_OUT2="${installed_out}" run "${h}" 0
h2=$(new_home t20b "${state_on}" 1)
DOTFILES_SETUP_WARNINGS="${h2}/warnings" FAKE_PWSH_RC=0 FAKE_PWSH_OUT="${synced_out}" run "${h2}" 0
h3=$(new_home t20c "${state_tc_off}" 1)
DOTFILES_SETUP_WARNINGS="${h3}/warnings" run "${h3}" 0
if [[ $(rc "${h}") == 0 && ! -s ${h}/warnings && $(rc "${h2}") == 0 && ! -s ${h2}/warnings ]] \
  && [[ $(rc "${h3}") == 0 && ! -s ${h3}/warnings ]]; then
  ok "揃っている・入れられた・入れないマシンのときは、まとめ用には何も残さない"
else
  ng "警告が無いのにまとめ用に残した" "$(cat "${h}/warnings" "${h2}/warnings" "${h3}/warnings" 2>/dev/null)"
fi

# 21. pwsh.exe が無いときも、見出しと手で打つコマンドをまとめ用に残す
h=$(new_home t21 "${state_on}" 1)
DOTFILES_SETUP_WARNINGS="${h}/warnings" run "${h}" 1
if [[ $(rc "${h}") == 0 && $(head -n 1 "${h}/warnings" 2>/dev/null) == 'pwsh.exe が見つかりません'* ]] \
  && grep -qE '^[[:space:]]+Install-TypeClipboard -Check$' "${h}/warnings"; then
  ok "pwsh.exe が無ければ、見出しと手で打つコマンドをまとめ用に残す"
else
  ng "pwsh.exe が無いときのまとめ" "rc=$(rc "${h}") warnings=$(cat "${h}/warnings" 2>/dev/null)"
fi

# 22. 知らない引数: exit 2
h=$(new_home t22 "${state_on}" 1)
run "${h}" 0 --bogus
if [[ $(rc "${h}") == 2 ]] && ! pwsh_called "${h}"; then
  ok "知らない引数は exit 2"
else
  ng "知らない引数" "rc=$(rc "${h}") $(outerr "${h}")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
