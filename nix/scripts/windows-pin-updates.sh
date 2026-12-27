#!/usr/bin/env bash
# shellcheck shell=bash
#
# Windows に固定した版で入れているものの、固定した版と、固定した版より新しい版 (猶予ごとの上げ先の候補) を出す。
# Windows に触らず、repo の固定した版と GitHub だけを見る。setup の手順ではない (Windows に新しい版があるかの知らせは、
# Windows の runner の手順 pin-updates が、出てから 7 日以上たった版だけを出す。日数の数え方は下の猶予ごとの上げ先と同じ (age が猶予以上)。
# win/README.md の「固定した版より新しい版の知らせ」)。
#
# ## 何のために
#
# Windows のアプリは版を固定して入れている (win/README.md の「固定した版より新しい版の知らせ」)。新しい版が出たら、
# コーディングエージェントに「dotfiles の Windows に固定した版を上げて」と頼めば、猶予ごとの上げ先の候補を出して、上げるか
# (どの版か・上げないか) をユーザーに聞けるようにする。候補は、repo の拡張 (.claude/skills/pjp-dotfiles-deps/。設定の deps.toml の
# [[pins]] の windows) が指す JSON の口 (下の「JSON の口」) から出る。人が読むなら --candidates (下の「--candidates」)。
#
# ## 対象
#
#   名前                    固定した版                                   新しい版を出す口
#   openssh                 win/pins.json (tools.openssh)                check-winget-version.sh --json
#   google-japanese-input   win/pins.json (tools.google-japanese-input)  check-winget-version.sh --json
#   ntn                     win/pins.json (tools.ntn)                    check-winget-version.sh --json
#   claude-code             nix/pkgs/claude-code/releases.json           check-claude-code-version.sh --json
#   tailscale               win/pins.json (tools.tailscale)              check-winget-version.sh --json
#   ghq・fzf                win/pins.json (tools.ghq・tools.fzf)         check-winget-version.sh --json
#   starship                win/pins.json (tools.starship)               check-winget-version.sh --json
#   mise                    win/pins.json (tools.mise)                   check-winget-version.sh --json
#   codex                   nix/pkgs/codex/releases.json                 check-codex-version.sh --json
#   agy                     win/pins.json (tools.agy)                    check-winget-version.sh --json
#   thorium                 win/pins.json (tools.thorium)                check-winget-version.sh --json
#   orca                    win/pins.json (tools.orca)                   check-winget-version.sh --json
#   glab                    win/pins.json (tools.glab)                   check-winget-version.sh --json
#   aws-cli                 win/pins.json (tools.aws-cli)                check-winget-version.sh --json
#   gcloud                  win/pins.json (tools.gcloud)                 check-gcloud-version.sh --json
#   git・gh・pwsh・vs-buildtools・rustup
#                           win/bootstrap/Install-Bootstrap.ps1          check-winget-version.sh --json
#   herdr-app・herdr-core   nix/pkgs/herdr-core/releases.json            check-herdr-app-version.sh --json (1 回で 2 つ)
#
# type-clipboard・op-reason・ask-reason・cc-pages・link-picker (どれも自作のアプリ。公開からの猶予を置かず、Release を出す流れで上げる) と PowerToys
# (版を固定しない) は外す。
# 見送りの一覧 (各 skipped-versions.txt) にある版は上げ先にしない。
#
# ## --candidates (人が読む)
#
#   windows-pin-updates.sh --candidates [--grace 1,3,7] [<名前>…]
#
# 名前 (省けば全部) ごとに出た日つきで呼び、新しい版 (出た日・何日前・URL、見送った版は理由)、猶予ごとの上げ先 (猶予の
# 日数以上たった、見送っていない新しい版のうち、いちばん新しいもの。出た日の分からない版は選ばない)、上げ方の README の節と
# 見送りの一覧の場所を出す。確かめられない名前があれば、出せるものを出したうえで exit 2。
#
# 口は名前ごとに並べて起こし (fetch_all)、全部が返ってから名前の順に出す。どの口も GitHub を GraphQL で 1〜数回読む
# (check-winget-version.sh・check-herdr-app-version.sh・check-codex-version.sh・check-claude-code-version.sh の頭の
# 「GitHub の問い合わせ」) ので、全部の名前でも数秒で返る。
#
# ## JSON の口 (--list --json・--candidates --json)
#
# repo の拡張の設定 (.claude/skills/pjp-dotfiles-deps/deps.toml の [[pins]] の windows) が指す口。依存の更新の skill が repo の
# root で打ち、stdout の JSON 1 つを読む。形は読む側との約束 (ADR 056) で、項目を足す・変えるときは読む側と揃える。
#
#   windows-pin-updates.sh --list --json [<名前>…]                         固定した版と ID だけ (ネットワークを使わない)
#   windows-pin-updates.sh --candidates --json [--grace 1,3,7] [<名前>…]   新しい版と、猶予ごとの上げ先も
#
#   {"version": 1, "items": [
#     {"name", "title", "files": [repo の root からのパス], "pinned", "winget_id": 文字列 | null, "skip_file": 文字列 | null,
#      "candidates": [{"version", "published": "YYYY-MM-DD" | null, "age_days": 日数 | null, "url", "skipped": 理由 | null}],
#      "targets": {"<猶予の日数>": 版 | null},
#      "error": 文字列 | null}]}
#
# - candidates と targets は --candidates のときだけ。candidates は固定した版より新しい版を古い順に並べる (見送った版も理由
#   つきで入れる)。published・age_days は、出た日の分からない版 (見送った版の多く・release と突き合わせられない版) で null。
#   url はいつも文字列 (release notes などが無い版は winget-pkgs の manifest のディレクトリ)。targets は --candidates の上げ先と
#   同じ選び方で、日数ごとに版か null
# - winget_id は winget で入れないもの (claude-code・codex・herdr-app・herdr-core) で null。files は版を書くファイル (ps1 か releases.json)
# - 確かめられなかった名前は error にわけを書き、ほかの名前は出したうえで exit 2 (stdout の JSON は読める)。ps1 が読めない
#   名前は title が名前・files が []・pinned が ""・winget_id と skip_file が null。出た日を確かめられなかった名前・gh が
#   無いときは candidates が []・targets が全部 null
# - repo が固定しているもの全部を出す (どの PC が入れるかは見ない)。--list は jq だけで動き、gh もネットワークも使わない
#   (固定した版は check の口の --json --offline で読む)
#
# 引数が無ければ使い方を出して exit 2。

set -eu -o pipefail

script_dir=$(
  cd -- "$(dirname -- "${BASH_SOURCE[0]}")" &>/dev/null || exit
  pwd -P
)
all_names=(openssh google-japanese-input ntn claude-code tailscale ghq fzf starship mise codex agy thorium orca glab aws-cli gcloud git gh pwsh vs-buildtools rustup herdr-app herdr-core)

usage() {
  cat <<'EOS'
Windows に固定した版で入れているものの、固定した版と、猶予ごとの上げ先の候補を出す。

使い方:
  windows-pin-updates.sh --candidates [--grace 1,3,7] [<名前>…]         猶予ごとの上げ先の候補を出す
  windows-pin-updates.sh --candidates --json [--grace 1,3,7] [<名前>…]  同じものを JSON で出す
  windows-pin-updates.sh --list --json [<名前>…]                        固定した版を JSON で出す (ネットワークを使わない)

  名前: openssh・google-japanese-input・ntn・claude-code・tailscale・ghq・fzf・starship・mise・codex・agy・thorium・orca・glab・aws-cli・gcloud・git・gh・pwsh・vs-buildtools・rustup・herdr-app・herdr-core (省けば全部)
EOS
}

candidates=0
list=0
json=0
graces=1,3,7
names=()
while (($#)); do
  case $1 in
    --candidates) candidates=1 ;;
    --list) list=1 ;;
    --json) json=1 ;;
    --grace)
      if (($# < 2)); then
        echo "--grace には日数を , で区切って渡します (例: --grace 1,3,7)。" >&2
        exit 2
      fi
      graces=$2
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    -*)
      echo "不明な引数です: $1" >&2
      usage >&2
      exit 2
      ;;
    *) names+=("$1") ;;
  esac
  shift
done
if ((candidates && list)); then
  echo "--candidates と --list は一緒に使えません。" >&2
  usage >&2
  exit 2
fi
if ((list && ! json)); then
  echo "--list は --json と一緒に使います。" >&2
  usage >&2
  exit 2
fi
if ((json && ! candidates && ! list)); then
  echo "--json は --candidates か --list と一緒に使います。" >&2
  usage >&2
  exit 2
fi
if ((! candidates && ! list && (${#names[@]} > 0))); then
  echo "名前は --candidates か --list と一緒に渡します。" >&2
  usage >&2
  exit 2
fi
if ((! candidates && ! list)); then
  usage >&2
  exit 2
fi
if [[ ! ${graces} =~ ^[0-9]+(,[0-9]+)*$ ]]; then
  echo "--grace の日数が読めません: ${graces} (例: 1,3,7)" >&2
  exit 2
fi
for n in "${names[@]}"; do
  if [[ " ${all_names[*]} " != *" ${n} "* ]]; then
    echo "知らない名前です: ${n} (${all_names[*]} のどれか)" >&2
    exit 2
  fi
done

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

tmp=$(mktemp -d "${TMPDIR:-/tmp}/windows-pin-updates.XXXXXX")
trap 'rm -rf "${tmp}"' EXIT

# 新しい版を引く口を打ち切る秒数 (名前ごと。並べて起こすので、全体でもほぼこの秒数まで)
fetch_limit=180

# 名前 $1 の新しい版を引く口を流し、出力を ${tmp}/<名前>.json に、エラーの出力を ${tmp}/<名前>.err に、終了コードを
# ${tmp}/<名前>.rc に書く。$2: 1 なら出た日も引く。herdr-app と herdr-core は 1 回の呼び出しで 2 つを書く
fetch_run() {
  local name=$1 dates=$2 rc=0 flag=()
  if ((dates)); then
    flag=(--dates)
  fi
  case ${name} in
    herdr-app | herdr-core)
      timeout "${fetch_limit}" "${BASH}" "${script_dir}/check-herdr-app-version.sh" --json "${flag[@]}" \
        >"${tmp}/herdr-app.lines" 2>"${tmp}/herdr-app.err" </dev/null || rc=$?
      if ((rc == 0)); then
        jq -c 'select(.name == "herdr-app")' "${tmp}/herdr-app.lines" >"${tmp}/herdr-app.json" 2>/dev/null || true
        jq -c 'select(.name == "herdr-core")' "${tmp}/herdr-app.lines" >"${tmp}/herdr-core.json" 2>/dev/null || true
      fi
      cp "${tmp}/herdr-app.err" "${tmp}/herdr-core.err"
      echo "${rc}" >"${tmp}/herdr-app.rc"
      echo "${rc}" >"${tmp}/herdr-core.rc"
      ;;
    # GitHub の release / GCS から入れるもの。口は check-<名前>-version.sh
    claude-code | codex | gcloud)
      timeout "${fetch_limit}" "${BASH}" "${script_dir}/check-${name}-version.sh" --json "${flag[@]}" \
        >"${tmp}/${name}.json" 2>"${tmp}/${name}.err" </dev/null || rc=$?
      echo "${rc}" >"${tmp}/${name}.rc"
      ;;
    *)
      timeout "${fetch_limit}" "${BASH}" "${script_dir}/check-winget-version.sh" --json "${flag[@]}" "${name}" \
        >"${tmp}/${name}.json" 2>"${tmp}/${name}.err" </dev/null || rc=$?
      echo "${rc}" >"${tmp}/${name}.rc"
      ;;
  esac
}

# 名前 (残りの引数) ごとの fetch_run を裏で並べて起こし、全部を待つ (GitHub の問い合わせは名前ごとに 1〜数回で、順に打つと待ちが
# 名前の数だけ重なる)。同じ名前と、herdr-app と herdr-core は 1 つ (同じファイルに書くので)。$1: 1 なら出た日も引く
fetch_all() {
  local dates=$1 name key p
  local -a pids=()
  local -A started=()
  shift
  for name in "$@"; do
    key=${name}
    if [[ ${name} == herdr-core ]]; then
      key=herdr-app
    fi
    if [[ -n ${started[${key}]-} ]]; then
      continue
    fi
    started[${key}]=1
    fetch_run "${name}" "${dates}" &
    pids+=("$!")
  done
  for p in "${pids[@]}"; do
    wait "${p}" || true
  done
}

# fetch_all の後に、名前 $1 の出力が JSON の 1 つかを見る。でなければ (打ち切られた・壊れた)、わけが無ければ ${tmp}/<名前>.err に
# 書いて 1 を返す
fetched() {
  local name=$1 rc
  rc=$(cat "${tmp}/${name}.rc" 2>/dev/null) || rc='?'
  if [[ ! -s ${tmp}/${name}.json ]] || ! jq -e 'type == "object" and has("newer")' "${tmp}/${name}.json" &>/dev/null; then
    if [[ ! -s ${tmp}/${name}.err ]]; then
      if [[ ${rc} == 124 ]]; then
        echo "${fetch_limit} 秒で返らなかった" >"${tmp}/${name}.err"
      else
        echo "終了コード ${rc}" >"${tmp}/${name}.err"
      fi
    fi
    return 1
  fi
  return 0
}

# 名前 $1 の固定した版の JSON (check の口の --json --offline。ネットワークを使わない) を ${tmp}/<名前>.local.json に、エラーの
# 出力を ${tmp}/<名前>.local.err に書く。読めなければ 1 を返す。herdr-app と herdr-core は 1 回の呼び出しで 2 つを書く
fetch_local() {
  local name=$1 rc=0
  case ${name} in
    herdr-app | herdr-core)
      if [[ ! -e ${tmp}/herdr-app.local.done ]]; then
        : >"${tmp}/herdr-app.local.done"
        "${BASH}" "${script_dir}/check-herdr-app-version.sh" --json --offline \
          >"${tmp}/herdr-app.local.lines" 2>"${tmp}/herdr-app.local.err" </dev/null || rc=$?
        if ((rc == 0)); then
          jq -c 'select(.name == "herdr-app")' "${tmp}/herdr-app.local.lines" >"${tmp}/herdr-app.local.json" 2>/dev/null || true
          jq -c 'select(.name == "herdr-core")' "${tmp}/herdr-app.local.lines" >"${tmp}/herdr-core.local.json" 2>/dev/null || true
        elif [[ ! -s ${tmp}/herdr-app.local.err ]]; then
          echo "終了コード ${rc}" >"${tmp}/herdr-app.local.err"
        fi
        cp "${tmp}/herdr-app.local.err" "${tmp}/herdr-core.local.err"
      fi
      ;;
    claude-code | codex | gcloud)
      "${BASH}" "${script_dir}/check-${name}-version.sh" --json --offline \
        >"${tmp}/${name}.local.json" 2>"${tmp}/${name}.local.err" </dev/null || rc=$?
      ;;
    *)
      "${BASH}" "${script_dir}/check-winget-version.sh" --json --offline "${name}" \
        >"${tmp}/${name}.local.json" 2>"${tmp}/${name}.local.err" </dev/null || rc=$?
      ;;
  esac
  if [[ ! -s ${tmp}/${name}.local.json ]] || ! jq -e 'type == "object" and has("pinned")' "${tmp}/${name}.local.json" &>/dev/null; then
    if [[ ! -s ${tmp}/${name}.local.err ]]; then
      echo "終了コード ${rc}" >"${tmp}/${name}.local.err"
    fi
    return 1
  fi
  return 0
}

# 確かめられなかったわけを 1 行にする ($1: ${tmp} の中のエラーの出力の名前。<名前> か <名前>.local)。!! と字下げを落とし、
# 空でない最初の 2 行を「 / 」でつなぐ
reason_of() {
  local line out='' n=0
  while IFS= read -r line || [[ -n ${line} ]]; do
    line=${line#'!! '}
    line=${line#"${line%%[![:space:]]*}"}
    [[ -n ${line} ]] || continue
    out+="${out:+ / }${line}"
    n=$((n + 1))
    if ((n == 2)); then
      break
    fi
  done <"${tmp}/$1.err"
  printf '%s' "${out}"
}

# ---------------------------------------------------------------------------
# JSON の口: --list --json と --candidates --json
# ---------------------------------------------------------------------------
if ((json)); then
  if ((${#names[@]} == 0)); then
    names=("${all_names[@]}")
  fi
  have_gh=1
  if ((candidates)) && ! command -v gh &>/dev/null; then
    have_gh=0
  fi
  failed=0
  : >"${tmp}/items.jsonl"
  # 名前ごとに固定した版 (ネットワークを使わない) を読み、--candidates なら、読めた名前の新しい版を引く口を並べて起こす
  declare -A base_ok=()
  to_fetch=()
  for name in "${names[@]}"; do
    base_ok[${name}]=1
    if ! fetch_local "${name}"; then
      base_ok[${name}]=0
    elif ((candidates && have_gh)); then
      to_fetch+=("${name}")
    fi
  done
  if ((${#to_fetch[@]})); then
    fetch_all 1 "${to_fetch[@]}"
  fi
  for name in "${names[@]}"; do
    # 確かめられなかったときの項目の頭 (固定した版を読めれば、その値で埋める)
    error=''
    if [[ ${base_ok[${name}]} == 0 ]]; then
      error=$(reason_of "${name}.local")
    elif ((candidates && ! have_gh)); then
      error='gh が見つからない (新しい版と出た日は GitHub API で読む。home-manager switch の後に流し直す)'
    elif ((candidates)); then
      if ! fetched "${name}"; then
        error=$(reason_of "${name}")
      elif problem=$(jq -er '.datesProblem // empty' "${tmp}/${name}.json"); then
        error="出た日を確かめられなかった: ${problem}"
      fi
    fi
    if [[ -n ${error} ]]; then
      failed=1
      if [[ ${base_ok[${name}]} == 1 ]]; then
        base="${tmp}/${name}.local.json"
      else
        base="${tmp}/${name}.none.json"
        jq -cn --arg name "${name}" '{name: $name, title: $name, pinnedFile: null, pinned: "", packageId: null, skippedFile: null}' >"${base}"
      fi
      jq -c --arg name "${name}" --arg error "${error}" --arg graces "${graces}" --argjson candidates "${candidates}" '
        { name: $name, title, files: ([.pinnedFile] | map(select(. != null))), pinned, winget_id: .packageId,
          skip_file: .skippedFile }
        + (if $candidates == 1 then
             { candidates: [],
               targets: (reduce ($graces | split(",")[] | tonumber) as $g ({}; .[$g | tostring] = null)) }
           else {} end)
        + { error: $error }' "${base}" >>"${tmp}/items.jsonl"
      continue
    fi
    if ((list)); then
      jq -c --arg name "${name}" '{
        name: $name, title, files: [.pinnedFile], pinned, winget_id: .packageId, skip_file: .skippedFile, error: null
      }' "${tmp}/${name}.local.json" >>"${tmp}/items.jsonl"
      continue
    fi
    # --candidates --json: 新しい版と、猶予ごとの上げ先 (--candidates と同じ選び方)
    jq -c --arg name "${name}" --arg graces "${graces}" '
      def manifest_dir: "https://github.com/microsoft/winget-pkgs/tree/master/manifests/"
        + (.packageId[0:1] | ascii_downcase) + "/" + (.packageId | gsub("\\."; "/"));
      . as $p
      | [.newer[] | select(.skipped == null)] as $u
      | { name: $name, title, files: [.pinnedFile], pinned, winget_id: .packageId, skip_file: .skippedFile,
          candidates: [ .newer[]
            | { version, published, age_days: .age,
                url: (.url // (if $p.packageId != null then ($p | manifest_dir) + "/" + .version else "" end)),
                skipped } ],
          targets: (reduce ($graces | split(",")[] | tonumber) as $g ({};
            .[$g | tostring] = ([$u[] | select(.age != null and .age >= $g)] | last | .version? // null))),
          error: null }' "${tmp}/${name}.json" >>"${tmp}/items.jsonl"
  done
  jq -s '{version: 1, items: .}' "${tmp}/items.jsonl"
  if ((failed)); then
    exit 2
  fi
  exit 0
fi

# ---------------------------------------------------------------------------
# --candidates: 猶予ごとの上げ先の候補
# ---------------------------------------------------------------------------
if ((candidates)); then
  if ((${#names[@]} == 0)); then
    names=("${all_names[@]}")
  fi
  if ! command -v gh &>/dev/null; then
    echo "gh が見つかりません (新しい版と出た日は GitHub API で読む)。home-manager switch を実行してください。" >&2
    exit 2
  fi
  failed=()
  quiet=()
  fetch_all 1 "${names[@]}"
  for name in "${names[@]}"; do
    if ! fetched "${name}"; then
      failed+=("${name}")
      continue
    fi
    # 見送っていない新しい版が無い名前は、最後に 1 行でまとめる
    if jq -e '[.newer[] | select(.skipped == null)] | length == 0' "${tmp}/${name}.json" >/dev/null; then
      quiet+=("$(jq -r '"\(.title) (\(.pinned))"' "${tmp}/${name}.json")")
      continue
    fi
    jq -r --arg name "${name}" --arg graces "${graces}" '
      def when: if .published == null then "出た日が分からない" else "\(.published) に出た、\(.age) 日前" end;
      . as $p
      | [.newer[] | select(.skipped == null)] as $u
      | "■ \(.title) (\($name))",
        "  固定した版 : \(.pinned) (\(.pinnedFile))",
        ( .newer | to_entries[]
          | (if .key == 0 then "  新しい版   : " else "               " end)
            + .value.version + " ("
            + (if .value.skipped != null then "見送った: " + .value.skipped else (.value | when) end) + ")"
            + (if .value.url != null and .value.skipped == null then "  " + .value.url else "" end) ),
        ( $graces | split(",") | map(tonumber)[] as $g
          | ([$u[] | select(.age != null and .age >= $g)] | last) as $c
          | "  猶予 \($g) 日 : "
            + (if $c == null then "無い (\($g) 日たった新しい版は無い)" else $c.version end) ),
        ( if $p.datesProblem != null then "  ※ 出た日を確かめられなかった: \($p.datesProblem)" else empty end ),
        ( if $p.pinnedListed == false then
            "  ※ 固定した版が一覧に無い (新しいマシンに入れられないかもしれない)。確かめる: nix/scripts/"
            + (if $p.packageId != null then "check-winget-version.sh --pinned-only \($name)"
               elif ($name | startswith("herdr-")) then "check-herdr-app-version.sh --pinned-only"
               else "check-\($name)-version.sh --pinned-only" end)
          else empty end ),
        "  上げ方     : win/README.md の「\(.readmeSection)」。見送るなら \(.skippedFile) に足す (書き方はそのファイルの頭)",
        ""' "${tmp}/${name}.json"
  done
  if ((${#quiet[@]})); then
    printf '新しい版は無い (見送った版を除く): %s\n' "$(printf '%s・' "${quiet[@]}" | sed 's/・$//')"
  fi
  if ((${#failed[@]})); then
    for name in "${failed[@]}"; do
      echo "!! ${name} は確かめられなかった: $(reason_of "${name}")" >&2
    done
    exit 2
  fi
  exit 0
fi
