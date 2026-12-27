#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/windows-pin-updates.sh の振る舞いを、使い捨ての HOME と、偽の check-winget-version.sh・
# check-herdr-app-version.sh・check-codex-version.sh・check-claude-code-version.sh・gh で確かめる。
#
#   bash nix/tests/windows-pin-updates.test.sh [<script のパス>]
#
# flake の checks (windows-pin-updates-test) が Nix のサンドボックスで流す。ネットワークには出ない
# (新しい版の JSON は、偽の check-*.sh がケースごとの fixture から返す)。使うのは bash・jq・coreutils・grep・sed だけ。
#
# ## 確かめること
#
#   - --candidates は出た日つき (--dates) で呼び、新しい版・猶予ごとの上げ先 (猶予以上たった、見送っていない版のうち
#     一番新しいもの。出た日の分からない版は選ばない)・上げ方を出す。新しい版の無い名前は最後に 1 行でまとめる。
#     herdr-app と herdr-core は 1 回の呼び出しで読む。--grace で日数を変えられる。確かめられない名前があれば、ほかを出したうえで exit 2
#   - --list --json は gh が無くても動き、check の口を --json --offline で呼ぶ (ネットワークを使わない。--dates も付けない)。
#     名前ごとの name・title・files・pinned・winget_id・skip_file・error を {"version": 1, "items": […]} で出して exit 0。
#     名前を渡せば、その名前だけを出す
#   - --list --json で固定した版を読めない名前は、error にわけを書き (title は名前・files は []・pinned は ""・winget_id と
#     skip_file は null)、ほかの名前は出したうえで exit 2
#   - --candidates --json は、--dates で読んだ新しい版を candidates に古い順に入れ (age は age_days に。url の無い版は
#     winget-pkgs の manifest のディレクトリ)、猶予ごとの上げ先を targets (日数の文字列から版か null) に入れる。見送った版も
#     理由つきで入れて上げ先にはせず、出た日の分からない版は published・age_days を null にして上げ先にしない。--grace の
#     日数は数に読み直して key にする (07 は 7)。winget で入れないもの (claude-code・codex・herdr-app・herdr-core) は winget_id が null
#   - claude-code・codex は check-<名前>-version.sh の口 (--list は --json --offline、--candidates は --json --dates) から読み、files は
#     nix/pkgs/<名前>/releases.json、skip_file は nix/pkgs/<名前>/skipped-versions.txt
#   - --candidates --json で確かめられない名前 (口が落ちる・出た日を確かめられない・gh が無い) は、error にわけを書いて
#     candidates を []・targets を全部 null にし、ほかの名前は出したうえで exit 2。gh が無ければ新しい版の口は呼ばない
#   - 引数が無い・知らない名前・--candidates か --list の無い名前・読めない --grace・知らない引数・--json の無い --list・
#     --candidates か --list の無い --json・--candidates と --list の両方は exit 2 (口は呼ばない。引数が無ければ使い方を出す)
#   - --candidates と --candidates --json は、新しい版を引く口を名前ごとに並べて起こす (どの口も、ほかの口が起きるのを待ち合わせ
#     られる)。同じ名前を 2 度渡しても口は 1 回で、出力は渡した名前ごとに出す。herdr-app と herdr-core の 1 つの口が何も出さずに
#     落ちたら、どちらの名前も口の終了コードをわけにする
#   - --candidates は、固定した版が一覧に無い名前に、確かめるコマンド (その名前の口の --pinned-only) を添える
#
# ## 本物の口と gh を見せない
#
# script は隣の check-winget-version.sh・check-herdr-app-version.sh・check-codex-version.sh・check-claude-code-version.sh を呼ぶので、
# script を使い捨てのディレクトリへ写し、その隣に偽物を置く。gh も偽物だけを並べた PATH で流す (本物の GitHub API を呼ばない)。偽物の shebang は $BASH から作る
# (サンドボックスに /usr/bin/env が無い)。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/windows-pin-updates.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/windows-pin-updates-test.XXXXXX")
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

# 要るコマンドだけを並べた PATH (gh は入れない)
sys_bin="${work}/sys-bin"
mkdir -p "${sys_bin}"
for c in env jq grep sed cat cp head tail mktemp rm dirname timeout tr sort mkdir sleep; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
done

# 新しい版の JSON (check-winget-version.sh --json と同じ形)。$1: name、$2: title、$3: 固定した版、残り: 新しい版
# 「版|見送った理由|出た日|日数[|nourl]」(空の欄は null。5 つ目に nourl と書くと url を null にする)。packageId は名前ごとの
# 本物の ID (claude-code・codex・herdr-app・herdr-core は null)。claude-code・codex の固定した版と見送りの一覧は、本物と同じ
# nix/pkgs/<名前>/ のファイル
pin_json() {
  local name=$1 title=$2 pinned=$3 e v reason day age nourl items='[]' id='' file skip
  shift 3
  file="win/${name}/Install-X.ps1"
  skip="win/${name}/skipped-versions.txt"
  case ${name} in
    claude-code | codex)
      file=nix/pkgs/${name}/releases.json
      skip=nix/pkgs/${name}/skipped-versions.txt
      ;;
    openssh) id=Microsoft.OpenSSH.Preview ;;
    google-japanese-input) id=Google.JapaneseIME ;;
    ntn) id=Notion.ntn ;;
    tailscale) id=Tailscale.Tailscale ;;
    ghq) id=x-motemen.ghq ;;
    fzf) id=junegunn.fzf ;;
    starship) id=Starship.Starship ;;
    mise) id=jdx.mise ;;
    agy) id=Google.AntigravityCLI ;;
    thorium) id=EDRLab.Thorium ;;
    orca) id=StablyAI.Orca ;;
    glab) id=GLab.GLab ;;
    aws-cli) id=Amazon.AWSCLI ;;
    git) id=Git.Git ;;
    gh) id=GitHub.cli ;;
    pwsh) id=Microsoft.PowerShell ;;
    vs-buildtools) id=Microsoft.VisualStudio.2022.BuildTools ;;
    rustup) id=Rustlang.Rustup ;;
  esac
  for e in "$@"; do
    IFS='|' read -r v reason day age nourl <<<"${e}"
    items=$(jq -c --arg v "${v}" --arg reason "${reason}" --arg day "${day}" --arg age "${age}" --arg nourl "${nourl}" '. + [{
      version: $v,
      skipped: (if $reason == "" then null else $reason end),
      published: (if $day == "" then null else $day end),
      age: (if $age == "" then null else ($age | tonumber) end),
      url: (if $nourl == "nourl" then null else "https://example.invalid/" + $v end)
    }]' <<<"${items}")
  done
  jq -cn --arg name "${name}" --arg title "${title}" --arg pinned "${pinned}" --arg id "${id}" --arg file "${file}" \
    --arg skip "${skip}" --argjson newer "${items}" '{
    name: $name, title: $title, packageId: (if $id == "" then null else $id end), pinned: $pinned,
    pinnedFile: $file,
    skippedFile: $skip, pinnedListed: true, readmeSection: ($title + " の新しい版が出たとき"),
    datesFrom: "github", datesChecked: true, datesProblem: null, newer: $newer
  }'
}

# 1 ケースぶんの場所を作る。$1: 名前。
# 写した script と偽の口は <case>/scripts、偽の gh は <case>/bin、fixture は <case>/json/<name>.json (無ければ新しい版なし)・
# <case>/rc/<name> (口の終了コード)・<case>/err/<name> (口の stderr)。--offline (固定した版だけ) の口は json/<name>.json から
# 引かないものを null にして返し、<case>/rc-local/<name>・<case>/err-local/<name> で落とせる
new_case() {
  local d="${work}/$1" n
  mkdir -p "${d}/home" "${d}/scripts" "${d}/bin" "${d}/json" "${d}/rc" "${d}/err" "${d}/rc-local" "${d}/err-local"
  cp "${script}" "${d}/scripts/windows-pin-updates.sh"
  for n in openssh google-japanese-input ntn tailscale ghq fzf starship mise agy thorium orca glab aws-cli git gh pwsh vs-buildtools rustup; do
    pin_json "${n}" "Windows の ${n}" 1.0.0 >"${d}/json/${n}.json"
  done
  pin_json claude-code 'Claude Code' 2.1.354 >"${d}/json/claude-code.json"
  pin_json codex 'Codex CLI' 0.177.3 >"${d}/json/codex.json"
  pin_json gcloud 'Windows の Google Cloud CLI (gcloud)' 596.0.0 >"${d}/json/gcloud.json"
  pin_json herdr-app "Windows の herdr-app" 0.1.0 >"${d}/json/herdr-app.json"
  pin_json herdr-core herdr-core 0.1.0 >"${d}/json/herdr-core.json"
  # 待ち合わせ。FAKE_BARRIER があれば、新しい版を引く口 (偽の check-*.sh の --offline でない呼び出し) は <case>/started に名前 $1 を
  # 置き、置かれた名前が FAKE_BARRIER 個になるまで 10 秒まで待つ。揃えば <case>/met に名前を足す。口が並んで起きていれば揃い、
  # 順に起きていれば (前の口が終わるまで次が起きないので) 揃わない
  cat >"${d}/barrier.sh" <<'EOF'
wait_barrier() {
  local i started
  [[ -n ${FAKE_BARRIER-} ]] || return 0
  mkdir -p "${FAKE_DIR}/started"
  : >"${FAKE_DIR}/started/$1"
  for ((i = 0; i < 200; i++)); do
    started=("${FAKE_DIR}/started/"*)
    if ((${#started[@]} >= FAKE_BARRIER)); then
      echo "$1" >>"${FAKE_DIR}/met"
      return 0
    fi
    sleep 0.05
  done
}
EOF
  # 偽の check-winget-version.sh。引数を記録し、名前 (最後の引数) の fixture を返す。--offline なら固定した版だけの形にする
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
printf 'winget %s\n' "$*" >>"${FAKE_DIR}/calls"
name=${*: -1}
if [[ " $* " != *' --offline '* ]]; then
  . "${FAKE_DIR}/barrier.sh"
  wait_barrier "${name}"
fi
if [[ " $* " == *' --offline '* ]]; then
  [[ ! -f ${FAKE_DIR}/err-local/${name} ]] || cat "${FAKE_DIR}/err-local/${name}" >&2
  rc=0
  [[ ! -f ${FAKE_DIR}/rc-local/${name} ]] || rc=$(<"${FAKE_DIR}/rc-local/${name}")
  if [[ ${rc} == 0 ]]; then
    jq -c '.newer = null | .pinnedListed = null | .datesChecked = false | .datesProblem = null' "${FAKE_DIR}/json/${name}.json"
  fi
  exit "${rc}"
fi
[[ ! -f ${FAKE_DIR}/err/${name} ]] || cat "${FAKE_DIR}/err/${name}" >&2
rc=0
[[ ! -f ${FAKE_DIR}/rc/${name} ]] || rc=$(<"${FAKE_DIR}/rc/${name}")
if [[ ${rc} == 0 ]]; then
  cat "${FAKE_DIR}/json/${name}.json"
fi
exit "${rc}"
EOF
  } >"${d}/scripts/check-winget-version.sh"
  # 偽の check-herdr-app-version.sh。引数を記録し、app と core の 2 行を返す。--offline なら固定した版だけの形にする
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
printf 'herdr-app %s\n' "$*" >>"${FAKE_DIR}/calls"
if [[ " $* " != *' --offline '* ]]; then
  . "${FAKE_DIR}/barrier.sh"
  wait_barrier herdr-app
fi
if [[ " $* " == *' --offline '* ]]; then
  [[ ! -f ${FAKE_DIR}/err-local/herdr-app ]] || cat "${FAKE_DIR}/err-local/herdr-app" >&2
  rc=0
  [[ ! -f ${FAKE_DIR}/rc-local/herdr-app ]] || rc=$(<"${FAKE_DIR}/rc-local/herdr-app")
  if [[ ${rc} == 0 ]]; then
    jq -c '.newer = null | .pinnedListed = null | .datesChecked = false | .datesProblem = null' \
      "${FAKE_DIR}/json/herdr-app.json" "${FAKE_DIR}/json/herdr-core.json"
  fi
  exit "${rc}"
fi
[[ ! -f ${FAKE_DIR}/err/herdr-app ]] || cat "${FAKE_DIR}/err/herdr-app" >&2
rc=0
[[ ! -f ${FAKE_DIR}/rc/herdr-app ]] || rc=$(<"${FAKE_DIR}/rc/herdr-app")
if [[ ${rc} == 0 ]]; then
  cat "${FAKE_DIR}/json/herdr-app.json" "${FAKE_DIR}/json/herdr-core.json"
fi
exit "${rc}"
EOF
  } >"${d}/scripts/check-herdr-app-version.sh"
  # 偽の check-claude-code-version.sh・check-codex-version.sh・check-gcloud-version.sh。引数を記録し、その名前の 1 行を返す。--offline なら固定した版だけの形にする
  for n in claude-code codex gcloud; do
    {
      printf '#!%s\n' "${BASH}"
      printf 'name=%s\n' "${n}"
      cat <<'EOF'
printf '%s %s\n' "${name}" "$*" >>"${FAKE_DIR}/calls"
if [[ " $* " != *' --offline '* ]]; then
  . "${FAKE_DIR}/barrier.sh"
  wait_barrier "${name}"
fi
if [[ " $* " == *' --offline '* ]]; then
  [[ ! -f ${FAKE_DIR}/err-local/${name} ]] || cat "${FAKE_DIR}/err-local/${name}" >&2
  rc=0
  [[ ! -f ${FAKE_DIR}/rc-local/${name} ]] || rc=$(<"${FAKE_DIR}/rc-local/${name}")
  if [[ ${rc} == 0 ]]; then
    jq -c '.newer = null | .pinnedListed = null | .datesChecked = false | .datesProblem = null' "${FAKE_DIR}/json/${name}.json"
  fi
  exit "${rc}"
fi
[[ ! -f ${FAKE_DIR}/err/${name} ]] || cat "${FAKE_DIR}/err/${name}" >&2
rc=0
[[ ! -f ${FAKE_DIR}/rc/${name} ]] || rc=$(<"${FAKE_DIR}/rc/${name}")
if [[ ${rc} == 0 ]]; then
  cat "${FAKE_DIR}/json/${name}.json"
fi
exit "${rc}"
EOF
    } >"${d}/scripts/check-${n}-version.sh"
  done
  # 偽の gh。呼ばれたことだけを記録する (script は gh が PATH にあるかだけを見て、gh 自体は偽の口の中で使う)
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF2'
printf 'gh %s\n' "$*" >>"${FAKE_DIR}/calls"
exit 99
EOF2
  } >"${d}/bin/gh"
  chmod +x "${d}/scripts/"*.sh "${d}/bin/gh"
  echo "${d}"
}

# $1: case、$2: 1 なら偽の gh を PATH に置かない、残り: script の引数
run() {
  local d=$1 nogh=$2
  shift 2
  local path="${d}/bin:${sys_bin}"
  if [[ ${nogh} == 1 ]]; then
    path=${sys_bin}
  fi
  env HOME="${d}/home" PATH="${path}" FAKE_DIR="${d}" \
    "${BASH}" "${d}/scripts/windows-pin-updates.sh" "$@" >"${d}/out" 2>"${d}/err-out"
  echo $? >"${d}/rc-out"
}

rc() { cat "$1/rc-out"; }
outerr() { cat "$1/out" "$1/err-out"; }
# 判定の grep -q はパイプで受けず、ファイルを直に読む (pjp-shell-traps の SIGPIPE と pipefail)
seen() {
  local d=$1
  shift
  grep -q "$@" "${d}/out" "${d}/err-out"
}
called() {
  local d=$1
  shift
  grep -qs "$@" "${d}/calls"
}
ncalls() { grep -c "^$2 " "$1/calls" 2>/dev/null || true; }

echo "== windows-pin-updates.sh: ${script}"

# 1. --candidates: --dates で呼び、猶予ごとの上げ先を出す。出た日の分からない版は選ばない。
#    見送った版は理由つきで並べ、上げ先にしない。新しい版の無い名前は最後に 1 行でまとめる
d=$(new_case t1)
pin_json claude-code 'Claude Code' 2.1.318 '2.1.321||2026-11-04|10' '2.1.322|速すぎた|2026-11-08|6' \
  '2.1.323||2026-11-09|5' '2.1.325||2026-11-12|2' '2.1.330|||' >"${d}/json/claude-code.json"
run "${d}" 0 --candidates
if [[ $(rc "${d}") == 0 ]] && [[ $(ncalls "${d}" winget) == 18 && $(ncalls "${d}" claude-code) == 1 && $(ncalls "${d}" codex) == 1 && $(ncalls "${d}" gcloud) == 1 ]] \
  && [[ $(ncalls "${d}" herdr-app) == 1 ]] \
  && ! called "${d}" -vF -- '--dates' \
  && seen "${d}" -xF '■ Claude Code (claude-code)' \
  && seen "${d}" -F '2.1.322 (見送った: 速すぎた)' && seen "${d}" -F '2.1.330 (出た日が分からない)' \
  && seen "${d}" -F '2.1.321 (2026-11-04 に出た、10 日前)  https://example.invalid/2.1.321' \
  && seen "${d}" -xF '  猶予 1 日 : 2.1.325' && seen "${d}" -xF '  猶予 3 日 : 2.1.323' && seen "${d}" -xF '  猶予 7 日 : 2.1.321' \
  && seen "${d}" -F '上げ方     : win/README.md の「Claude Code の新しい版が出たとき」。見送るなら nix/pkgs/claude-code/skipped-versions.txt に足す' \
  && seen "${d}" -F '新しい版は無い (見送った版を除く): Windows の openssh (1.0.0)'; then
  ok "--candidates は --dates で呼び、猶予ごとの上げ先を出す (出た日の分からない版・見送った版は選ばない)"
else
  ng "--candidates" "rc=$(rc "${d}") calls=$(cat "${d}/calls" 2>/dev/null) $(outerr "${d}")"
fi

# 2. --candidates --grace と名前: 渡した名前だけを、渡した日数で出す。どの版も満たさなければ「無い」
d=$(new_case t2)
pin_json ntn 'Windows の ntn' 0.23.28 '0.23.29||2026-11-12|2' '0.23.30||2026-11-13|1' >"${d}/json/ntn.json"
run "${d}" 0 --candidates --grace 2,5 ntn
if [[ $(rc "${d}") == 0 && $(ncalls "${d}" winget) == 1 && $(ncalls "${d}" herdr-app) == 0 ]] \
  && seen "${d}" -xF '  猶予 2 日 : 0.23.29' && seen "${d}" -xF '  猶予 5 日 : 無い (5 日たった新しい版は無い)' && ! seen "${d}" -F '猶予 7 日'; then
  ok "--candidates --grace 2,5 ntn は、ntn だけを 2 日と 5 日で出し、満たす版が無ければ「無い」"
else
  ng "--grace と名前" "rc=$(rc "${d}") calls=$(cat "${d}/calls" 2>/dev/null) $(outerr "${d}")"
fi

# 3. --candidates で確かめられない名前: ほかを出したうえで exit 2
d=$(new_case t3)
echo 2 >"${d}/rc/herdr-app"
printf '!! 確かめられなかった: GitHub の herdrdev/herdr-app の tag を読めない\n' >"${d}/err/herdr-app"
pin_json google-japanese-input 'Google 日本語入力' 3.34.6260.0 '3.35.6300.0||2026-11-01|13' >"${d}/json/google-japanese-input.json"
run "${d}" 0 --candidates
if [[ $(rc "${d}") == 2 ]] && seen "${d}" -xF '  猶予 7 日 : 3.35.6300.0' \
  && seen "${d}" -F 'herdr-app は確かめられなかった: 確かめられなかった: GitHub の herdrdev/herdr-app の tag を読めない' \
  && seen "${d}" -F 'herdr-core は確かめられなかった'; then
  ok "--candidates で確かめられない名前があれば、ほかを出したうえで exit 2"
else
  ng "--candidates の失敗" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 4. 引数の誤り: 引数が無い・知らない名前・--candidates の無い名前・読めない --grace・知らない引数は exit 2 (口は呼ばない。
#    引数が無ければ使い方を出す)
d0=$(new_case t4a)
run "${d0}" 0
d=$(new_case t4)
run "${d}" 0 --candidates vscode
d2=$(new_case t4b)
run "${d2}" 0 ntn
d3=$(new_case t4c)
run "${d3}" 0 --candidates --grace 1,x
d4=$(new_case t4d)
run "${d4}" 0 --bogus
if [[ $(rc "${d0}") == 2 && $(rc "${d}") == 2 && $(rc "${d2}") == 2 && $(rc "${d3}") == 2 && $(rc "${d4}") == 2 ]] \
  && [[ ! -s ${d0}/calls && ! -s ${d}/calls && ! -s ${d2}/calls && ! -s ${d3}/calls && ! -s ${d4}/calls ]] \
  && seen "${d0}" -F '使い方:' && seen "${d}" -F '知らない名前です: vscode'; then
  ok "引数が無い (使い方を出す)・知らない名前・--candidates の無い名前・読めない --grace・知らない引数は exit 2 (口は呼ばない)"
else
  ng "引数の誤り" "rc=$(rc "${d0}")/$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}")/$(rc "${d4}") $(outerr "${d0}") / $(outerr "${d}")"
fi

# 5. --list --json: gh が無くても、check の口を --json --offline で呼んで固定した版を出す。
#    名前を渡せば、その名前だけ
d=$(new_case t5)
run "${d}" 1 --list --json
d2=$(new_case t5b)
run "${d2}" 1 --list --json ntn herdr-core
if [[ $(rc "${d}") == 0 ]] && jq -e '.version == 1 and ([.items[].name] == ["openssh", "google-japanese-input", "ntn", "claude-code", "tailscale", "ghq", "fzf", "starship", "mise", "codex", "agy", "thorium", "orca", "glab", "aws-cli", "gcloud", "git", "gh", "pwsh", "vs-buildtools", "rustup", "herdr-app", "herdr-core"])
    and (.items[] | select(.name == "ntn") | . == {name: "ntn", title: "Windows の ntn", files: ["win/ntn/Install-X.ps1"],
      pinned: "1.0.0", winget_id: "Notion.ntn", skip_file: "win/ntn/skipped-versions.txt", error: null})
    and (.items[] | select(.name == "herdr-app") | .winget_id == null and .files == ["win/herdr-app/Install-X.ps1"] and .pinned == "0.1.0")
    and (.items[] | select(.name == "codex") | . == {name: "codex", title: "Codex CLI", files: ["nix/pkgs/codex/releases.json"],
      pinned: "0.177.3", winget_id: null, skip_file: "nix/pkgs/codex/skipped-versions.txt", error: null})
    and (.items[] | select(.name == "claude-code") | . == {name: "claude-code", title: "Claude Code",
      files: ["nix/pkgs/claude-code/releases.json"], pinned: "2.1.354", winget_id: null,
      skip_file: "nix/pkgs/claude-code/skipped-versions.txt", error: null})
    and (.items[] | select(.name == "gcloud") | . == {name: "gcloud", title: "Windows の Google Cloud CLI (gcloud)",
      files: ["win/gcloud/Install-X.ps1"], pinned: "596.0.0", winget_id: null,
      skip_file: "win/gcloud/skipped-versions.txt", error: null})
    and ([.items[] | has("candidates") or has("targets")] | any | not)' "${d}/out" >/dev/null \
  && [[ $(ncalls "${d}" winget) == 18 && $(ncalls "${d}" claude-code) == 1 && $(ncalls "${d}" codex) == 1 && $(ncalls "${d}" gcloud) == 1 ]] \
  && [[ $(ncalls "${d}" herdr-app) == 1 ]] && ! called "${d}" -vF -- '--offline' \
  && ! called "${d}" -F -- '--dates' && ! called "${d}" '^gh ' \
  && [[ $(rc "${d2}") == 0 ]] && jq -e '[.items[].name] == ["ntn", "herdr-core"]' "${d2}/out" >/dev/null; then
  ok "--list --json は gh が無くても --offline の口で固定した版を出し、名前を渡せばその名前だけ"
else
  ng "--list --json" "rc=$(rc "${d}")/$(rc "${d2}") calls=$(cat "${d}/calls" 2>/dev/null) $(outerr "${d}") / $(outerr "${d2}")"
fi

# 6. --list --json で固定した版を読めない名前: error にわけを書き、ほかの名前は出して exit 2
d=$(new_case t6)
echo 2 >"${d}/rc-local/ntn"
printf "!! 固定した版が読めません: win/ntn/Install-Ntn.ps1 に [string]\$Version = '<版>' の行がありません。\n" >"${d}/err-local/ntn"
echo 2 >"${d}/rc-local/herdr-app"
run "${d}" 1 --list --json
if [[ $(rc "${d}") == 2 ]] && jq -e '
    (.items[] | select(.name == "ntn") | . == {name: "ntn", title: "ntn", files: [], pinned: "", winget_id: null, skip_file: null,
      error: "固定した版が読めません: win/ntn/Install-Ntn.ps1 に [string]$Version = '"'"'<版>'"'"' の行がありません。"})
    and (.items[] | select(.name == "herdr-core") | .error == "終了コード 2" and .pinned == "")
    and (.items[] | select(.name == "google-japanese-input") | .error == null and .pinned == "1.0.0")' "${d}/out" >/dev/null; then
  ok "--list --json で固定した版を読めない名前は error にわけを書き (ほかの欄は空に)、ほかの名前は出して exit 2"
else
  ng "--list --json の読めない名前" "rc=$(rc "${d}") $(outerr "${d}")"
fi

# 7. --candidates --json: 新しい版を candidates に、猶予ごとの上げ先を targets に入れる。見送った版・出た日の分からない版は
#    上げ先にしない。url の無い版は winget-pkgs の manifest のディレクトリ。--grace の 07 は 7 の key になる
d=$(new_case t7)
pin_json claude-code 'Claude Code' 2.1.318 '2.1.321||2026-11-04|10' '2.1.322|速すぎた|2026-11-08|6' \
  '2.1.323||2026-11-09|5' '2.1.325||2026-11-12|2' '2.1.330|||' >"${d}/json/claude-code.json"
pin_json tailscale 'Windows の Tailscale' 1.104.5 '1.104.6||||nourl' >"${d}/json/tailscale.json"
pin_json herdr-core herdr-core 0.1.18 '0.1.19||2026-11-08|6' >"${d}/json/herdr-core.json"
pin_json codex 'Codex CLI' 0.177.3 '0.177.4||2026-11-05|9' '0.178.0|速すぎた|2026-11-07|7' '0.179.0||2026-11-10|4' >"${d}/json/codex.json"
run "${d}" 0 --candidates --json --grace 1,3,07
if [[ $(rc "${d}") == 0 ]] && jq -e '
    (.items[] | select(.name == "codex")
      | .winget_id == null and .files == ["nix/pkgs/codex/releases.json"] and .skip_file == "nix/pkgs/codex/skipped-versions.txt"
        and ([.candidates[].version] == ["0.177.4", "0.178.0", "0.179.0"]) and .candidates[1].skipped == "速すぎた"
        and .targets == {"1": "0.179.0", "3": "0.179.0", "7": "0.177.4"} and .error == null) and
    (.items[] | select(.name == "claude-code")
      | .winget_id == null and .files == ["nix/pkgs/claude-code/releases.json"]
        and .skip_file == "nix/pkgs/claude-code/skipped-versions.txt" and .pinned == "2.1.318" and .error == null
        and ([.candidates[].version] == ["2.1.321", "2.1.322", "2.1.323", "2.1.325", "2.1.330"])
        and .candidates[0] == {version: "2.1.321", published: "2026-11-04", age_days: 10, url: "https://example.invalid/2.1.321", skipped: null}
        and .candidates[1].skipped == "速すぎた"
        and .candidates[4] == {version: "2.1.330", published: null, age_days: null, url: "https://example.invalid/2.1.330", skipped: null}
        and .targets == {"1": "2.1.325", "3": "2.1.323", "7": "2.1.321"})
    and (.items[] | select(.name == "tailscale")
      | .winget_id == "Tailscale.Tailscale"
        and .candidates == [{version: "1.104.6", published: null, age_days: null,
          url: "https://github.com/microsoft/winget-pkgs/tree/master/manifests/t/Tailscale/Tailscale/1.104.6", skipped: null}]
        and .targets == {"1": null, "3": null, "7": null})
    and (.items[] | select(.name == "herdr-core") | .winget_id == null and .targets == {"1": "0.1.19", "3": "0.1.19", "7": null})
    and (.items[] | select(.name == "ntn") | .candidates == [] and .targets == {"1": null, "3": null, "7": null})' "${d}/out" >/dev/null \
  && [[ $(grep -c -- '--dates' "${d}/calls") == 22 ]]; then
  ok "--candidates --json は candidates (age_days・url の埋め) と targets を出し、見送った版・出た日の分からない版を上げ先にしない"
else
  ng "--candidates --json" "rc=$(rc "${d}") calls=$(cat "${d}/calls" 2>/dev/null) $(outerr "${d}")"
fi

# 8. --candidates --json で確かめられない名前: 口が落ちる・出た日を確かめられない・gh が無い。error にわけを書き、candidates を
#    []・targets を全部 null にして、ほかの名前は出したうえで exit 2
d=$(new_case t8)
echo 2 >"${d}/rc/openssh"
printf '!! winget-pkgs の manifests/m/Microsoft/OpenSSH/Preview を読めませんでした (gh api …):\n   HTTP 403: API rate limit exceeded\n' >"${d}/err/openssh"
pin_json ntn 'Windows の ntn' 0.23.28 '0.23.29|||' | jq -c '.datesChecked = false | .datesProblem = "winget-pkgs の commit の一覧が取れない (HTTP 502)"' >"${d}/json/ntn.json"
pin_json google-japanese-input 'Google 日本語入力' 3.34.6260.0 '3.35.6300.0||2026-11-01|13' >"${d}/json/google-japanese-input.json"
run "${d}" 0 --candidates --json
d2=$(new_case t8b)
run "${d2}" 1 --candidates --json google-japanese-input herdr-app
if [[ $(rc "${d}") == 2 ]] && jq -e '
    (.items[] | select(.name == "openssh") | .error == "winget-pkgs の manifests/m/Microsoft/OpenSSH/Preview を読めませんでした (gh api …): / HTTP 403: API rate limit exceeded"
      and .candidates == [] and .targets == {"1": null, "3": null, "7": null} and .pinned == "1.0.0" and .winget_id == "Microsoft.OpenSSH.Preview")
    and (.items[] | select(.name == "ntn") | .error == "出た日を確かめられなかった: winget-pkgs の commit の一覧が取れない (HTTP 502)" and .candidates == [])
    and (.items[] | select(.name == "google-japanese-input") | .error == null and .targets["7"] == "3.35.6300.0")' "${d}/out" >/dev/null \
  && [[ $(rc "${d2}") == 2 ]] && jq -e '[.items[] | .error | startswith("gh が見つからない")] == [true, true]
    and ([.items[].name] == ["google-japanese-input", "herdr-app"]) and (.items[0].pinned == "1.0.0")' "${d2}/out" >/dev/null \
  && ! called "${d2}" -- '--dates'; then
  ok "--candidates --json で確かめられない名前は error にわけを書き (candidates は []・targets は null)、ほかを出して exit 2"
else
  ng "--candidates --json の失敗" "rc=$(rc "${d}")/$(rc "${d2}") $(outerr "${d}") / $(outerr "${d2}") calls=$(cat "${d2}/calls" 2>/dev/null)"
fi

# 9. JSON の口の引数の誤り: --json の無い --list・--candidates か --list の無い --json・--candidates と --list の両方は exit 2
d=$(new_case t9)
run "${d}" 0 --list
d2=$(new_case t9b)
run "${d2}" 0 --json
d3=$(new_case t9c)
run "${d3}" 0 --candidates --list --json
if [[ $(rc "${d}") == 2 && $(rc "${d2}") == 2 && $(rc "${d3}") == 2 ]] \
  && [[ ! -s ${d}/calls && ! -s ${d2}/calls && ! -s ${d3}/calls ]] && seen "${d}" -F -- '--list は --json と一緒に'; then
  ok "--json の無い --list・--candidates か --list の無い --json・--candidates と --list の両方は exit 2 (口は呼ばない)"
else
  ng "JSON の口の引数の誤り" "rc=$(rc "${d}")/$(rc "${d2}")/$(rc "${d3}") $(outerr "${d}")"
fi

# 10. 新しい版を引く口は、名前ごとに並べて起こす (herdr-app と herdr-core は 1 つ)。18 の winget の名前と claude-code・codex・gcloud と herdr の口が、どれも
#     ほかの口が起きるのを待ち合わせられる (順に起こすと、初めの口が待ちきれずに終わる)。--candidates も --candidates --json も
d=$(new_case t10)
FAKE_BARRIER=22 run "${d}" 0 --candidates
d2=$(new_case t10b)
FAKE_BARRIER=22 run "${d2}" 0 --candidates --json
if [[ $(rc "${d}") == 0 && $(grep -c '' "${d}/met" 2>/dev/null) == 22 ]] \
  && [[ $(rc "${d2}") == 0 && $(grep -c '' "${d2}/met" 2>/dev/null) == 22 ]] \
  && jq -e '[.items[].name] | length == 23' "${d2}/out" >/dev/null; then
  ok "新しい版を引く口は、名前ごとに並べて起こす (--candidates も --candidates --json も)"
else
  ng "並べて起こす" "rc=$(rc "${d}")/$(rc "${d2}") met=$(cat "${d}/met" 2>/dev/null | tr '\n' ' ') / $(cat "${d2}/met" 2>/dev/null | tr '\n' ' ') $(outerr "${d}")"
fi

# 11. 同じ名前を 2 度渡しても、新しい版を引く口は 1 回 (並べて起こす口が同じファイルに書かない)。出力は渡した名前ごとに出す
d=$(new_case t11)
pin_json ntn 'Windows の ntn' 0.23.28 '0.23.29||2026-11-12|2' >"${d}/json/ntn.json"
run "${d}" 0 --candidates --json ntn ntn
if [[ $(rc "${d}") == 0 && $(grep -c -- '--dates' "${d}/calls") == 1 ]] \
  && jq -e '[.items[].name] == ["ntn", "ntn"] and ([.items[].targets["1"]] == ["0.23.29", "0.23.29"])' "${d}/out" >/dev/null; then
  ok "同じ名前を 2 度渡しても新しい版を引く口は 1 回で、出力は渡した名前ごとに出す"
else
  ng "同じ名前を 2 度" "rc=$(rc "${d}") calls=$(cat "${d}/calls" 2>/dev/null) $(outerr "${d}")"
fi

# 12. herdr-app と herdr-core の 1 つの口が何も出さずに落ちた: どちらの名前も、口の終了コードをわけにする
d=$(new_case t12)
echo 2 >"${d}/rc/herdr-app"
run "${d}" 0 --candidates --json herdr-app herdr-core ntn
if [[ $(rc "${d}") == 2 ]] && jq -e '[.items[] | {name, error}] == [{name: "herdr-app", error: "終了コード 2"},
    {name: "herdr-core", error: "終了コード 2"}, {name: "ntn", error: null}]' "${d}/out" >/dev/null \
  && [[ $(ncalls "${d}" herdr-app) == 2 ]]; then
  ok "herdr-app と herdr-core の口が何も出さずに落ちたら、どちらの名前も口の終了コードをわけにする"
else
  ng "herdr の口が黙って落ちた" "rc=$(rc "${d}") calls=$(cat "${d}/calls" 2>/dev/null) $(outerr "${d}")"
fi

# 13. --candidates: 固定した版が一覧に無い名前には、確かめるコマンドを名前に合わせて出す (一覧にある名前には出さない)
d=$(new_case c13)
for spec in 'ntn|Windows の ntn|0.23.28' 'gcloud|Windows の Google Cloud CLI (gcloud)|596.0.0' 'herdr-app|Windows の herdr-app|0.1.0'; do
  IFS='|' read -r n t v <<<"${spec}"
  pin_json "${n}" "${t}" "${v}" '999.0.0||2026-11-01|9' | jq -c '.pinnedListed = false' >"${d}/json/${n}.json"
done
pin_json fzf 'Windows の fzf' 0.75.0 '0.76.0||2026-11-01|9' >"${d}/json/fzf.json"
run "${d}" 0 --candidates ntn gcloud herdr-app fzf
if [[ $(rc "${d}") == 0 ]] && [[ $(grep -c '※ 固定した版が一覧に無い' "${d}/out") == 3 ]] \
  && seen "${d}" -xF '  ※ 固定した版が一覧に無い (新しいマシンに入れられないかもしれない)。確かめる: nix/scripts/check-winget-version.sh --pinned-only ntn' \
  && seen "${d}" -xF '  ※ 固定した版が一覧に無い (新しいマシンに入れられないかもしれない)。確かめる: nix/scripts/check-gcloud-version.sh --pinned-only' \
  && seen "${d}" -xF '  ※ 固定した版が一覧に無い (新しいマシンに入れられないかもしれない)。確かめる: nix/scripts/check-herdr-app-version.sh --pinned-only'; then
  ok "--candidates: 固定した版が一覧に無い名前には、確かめるコマンドを名前に合わせて出す"
else
  ng "固定した版が一覧に無い" "rc=$(rc "${d}") $(outerr "${d}")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
