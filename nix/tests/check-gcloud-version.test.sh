#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/check-gcloud-version.sh のテスト (偽の curl を使う。ネットワークには出ない)。
#
# ## 確かめること
#
#   - 固定した版 (win/pins.json の tools.gcloud.version) と見送りの一覧を正しく読み、
#     GCS に新しい版が無ければ exit 0
#   - 公開から猶予 (既定 7 日) を満たす新しい版があれば exit 1 で知らせ、猶予の中の版だけなら exit 0 で ※ を出す
#   - 見送りの一覧にある版は知らせず、固定した版以下になった見送り行の掃除案内を出す
#   - --json --dates と --json --offline が期待する JSON 形式を返す (--offline は curl を呼ばない)
#   - nextPageToken によるページングで複数ページの GCS 応答を辿れる
#   - 不正な引数・壊れた見送りファイル・curl 失敗は exit 2
#   - --pinned-only は固定した版だけを確かめる: 固定した版の zip の名前だけを GCS に 1 回問い合わせ、猶予のたった新しい版があっても exit 0
#     で、新しい版のことは何も出さない。固定した版が GCS に無ければ exit 1、curl の失敗・JSON でない応答・見送りの書き損じは exit 2、
#     --json と一緒なら curl を呼ばずに exit 2

set -eu -o pipefail

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
repo_dir=$(dirname "$(dirname "${script_dir}")")
script=${1:-${repo_dir}/nix/scripts/check-gcloud-version.sh}

work=$(mktemp -d "${TMPDIR:-/tmp}/check-gcloud-version.test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

pass=0
fail=0
ok() {
  echo "ok   $1"
  pass=$((pass + 1))
}
ng() {
  echo "FAIL $1: $2"
  fail=$((fail + 1))
}

# 固定の「現在時刻」: 2026-12-23T12:00:00Z
NOW=$(date -u -d '2026-12-23T12:00:00Z' +%s)

new_case() {
  local d="${work}/$1"
  mkdir -p "${d}/bin"
  cat >"${d}/pins.json" <<EOF
{
  "schema_version": 1,
  "tools": {
    "gcloud": {
      "kind": "release",
      "version": "$2",
      "releases": {}
    }
  }
}
EOF
  if [[ $3 != - ]]; then
    printf '%s\n' "$3" >"${d}/skipped-versions.txt"
  fi
  # 偽の curl の shebang は $BASH から作る (Nix サンドボックスに /usr/bin/env が無い)
  {
    printf '#!%s\n' "${BASH}"
    cat <<'EOF'
printf '%s\n' "$*" >>"${FAKE_DIR}/calls"
if [[ -f ${FAKE_DIR}/curl.rc ]]; then
  cat "${FAKE_DIR}/curl.err" >&2 2>/dev/null || true
  exit "$(<"${FAKE_DIR}/curl.rc")"
fi
url=${*: -1}
if [[ ${url} == *'pageToken=page2'* ]]; then
  cat "${FAKE_DIR}/page2.json"
elif [[ -f ${FAKE_DIR}/pinned.json && ${url} == *'prefix=google-cloud-sdk-'*'-windows-x86_64-bundled-python.zip&'* ]]; then
  # zip の名前を丸ごと渡した問い合わせ (本物の GCS と同じく、その名前で始まるものだけを返す)
  cat "${FAKE_DIR}/pinned.json"
else
  cat "${FAKE_DIR}/page1.json"
fi
EOF
  } >"${d}/bin/curl"
  chmod +x "${d}/bin/curl"
  echo "${d}"
}

run_script() {
  local d=$1 rc=0
  shift
  FAKE_DIR="${d}" CHECK_GCLOUD_NOW="${NOW}" PATH="${d}/bin:${PATH}" \
    "${BASH}" "${script}" "$@" >"${d}/out" 2>"${d}/err" || rc=$?
  echo "${rc}" >"${d}/rc"
}

# 1. 最新なら exit 0
d=$(new_case t1 596.0.0 -)
cat >"${d}/page1.json" <<'EOF'
{"items":[{"name":"google-cloud-sdk-596.0.0-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-15T13:16:53Z"}]}
EOF
run_script "${d}" "${d}/pins.json" "${d}/skipped-versions.txt"
if [[ $(<"${d}/rc") == 0 ]] && grep -F '新しい版は無い' "${d}/out" >/dev/null; then
  ok "固定した版が最新なら exit 0"
else
  ng "最新" "rc=$(<"${d}/rc") out=$(cat "${d}/out") err=$(cat "${d}/err")"
fi

# 2. 猶予 (7 日) 内だけなら exit 0 で ※ を出す
d=$(new_case t2 596.0.0 -)
cat >"${d}/page1.json" <<'EOF'
{"items":[
  {"name":"google-cloud-sdk-596.0.0-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-15T13:16:53Z"},
  {"name":"google-cloud-sdk-596.0.1-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-18T03:02:00Z"}
]}
EOF
run_script "${d}" "${d}/pins.json" "${d}/skipped-versions.txt"
if [[ $(<"${d}/rc") == 0 ]] && grep -F '猶予 (7 日) の中の新しい版' "${d}/out" >/dev/null && grep -F '596.0.1' "${d}/out" >/dev/null; then
  ok "猶予内の新しい版だけなら exit 0 で ※ を出す"
else
  ng "猶予内" "rc=$(<"${d}/rc") out=$(cat "${d}/out") err=$(cat "${d}/err")"
fi

# 3. 猶予経過の新しい版があれば exit 1、見送った版は知らせない + ページング対応
d=$(new_case t3 595.0.0 $'594.0.0 古い見送り\n596.0.0 一時見送り')
cat >"${d}/page1.json" <<'EOF'
{"nextPageToken":"page2","items":[
  {"name":"google-cloud-sdk-595.0.0-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-08T14:33:12Z"},
  {"name":"google-cloud-sdk-596.0.0-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-14T10:00:00Z"}
]}
EOF
cat >"${d}/page2.json" <<'EOF'
{"items":[
  {"name":"google-cloud-sdk-596.0.1-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-15T10:00:00Z"},
  {"name":"google-cloud-sdk-596.0.1-linux-x86_64.tar.gz","timeCreated":"2026-12-15T10:00:00Z"}
]}
EOF
run_script "${d}" "${d}/pins.json" "${d}/skipped-versions.txt"
if [[ $(<"${d}/rc") == 1 ]] \
  && grep -F '見送った: 596.0.0 (一時見送り)' "${d}/out" >/dev/null \
  && grep -F '596.0.1' "${d}/out" >/dev/null \
  && grep -F '594.0.0 は固定した版以下なので消してよい' "${d}/out" >/dev/null; then
  ok "ページング・猶予経過 (exit 1)・見送り・掃除案内が効く"
else
  ng "猶予経過と見送り" "rc=$(<"${d}/rc") out=$(cat "${d}/out") err=$(cat "${d}/err")"
fi

# 4. --json --dates と --json --offline
run_script "${d}" --json --dates "${d}/pins.json" "${d}/skipped-versions.txt"
if [[ $(<"${d}/rc") == 0 ]] && jq -e '
    .name == "gcloud"
    and .packageId == null
    and .pinned == "595.0.0"
    and .pinnedListed == true
    and .datesFrom == "gcs"
    and .datesChecked == true
    and (.newer | length == 2)
    and (.newer[0] | .version == "596.0.0" and .skipped == "一時見送り" and .age == null)
    and (.newer[1] | .version == "596.0.1" and .skipped == null and .published == "2026-12-15" and .age == 8)' "${d}/out" >/dev/null; then
  ok "--json --dates が仕様どおりの JSON を返す"
else
  ng "--json --dates" "rc=$(<"${d}/rc") out=$(cat "${d}/out") err=$(cat "${d}/err")"
fi

d_off=$(new_case t4 596.0.0 -)
run_script "${d_off}" --json --offline "${d_off}/pins.json" "${d_off}/skipped-versions.txt"
if [[ $(<"${d_off}/rc") == 0 ]] && [[ ! -s ${d_off}/calls ]] && jq -e '
    .name == "gcloud" and .pinned == "596.0.0" and .packageId == null and .datesChecked == false and .newer == null' "${d_off}/out" >/dev/null; then
  ok "--json --offline は curl を呼ばずに固定した版を返す"
else
  ng "--json --offline" "rc=$(<"${d_off}/rc") out=$(cat "${d_off}/out") err=$(cat "${d_off}/err")"
fi

# 5. curl 失敗と壊れた見送りファイルは exit 2
d_err=$(new_case t5 596.0.0 -)
echo 22 >"${d_err}/curl.rc"
echo 'HTTP 503' >"${d_err}/curl.err"
run_script "${d_err}" "${d_err}/pins.json" "${d_err}/skipped-versions.txt"
d_bad=$(new_case t5b 596.0.0 'bad-version 理由')
run_script "${d_bad}" --json --offline "${d_bad}/pins.json" "${d_bad}/skipped-versions.txt"
if [[ $(<"${d_err}/rc") == 2 && $(<"${d_bad}/rc") == 2 ]]; then
  ok "curl 失敗と壊れた見送りファイルは exit 2"
else
  ng "異常系" "rc_err=$(<"${d_err}/rc") rc_bad=$(<"${d_bad}/rc")"
fi

# 6. checkout 上 (win/ が見えるとき) は本物の win/pins.json を --json --offline で読める
if [[ -f ${repo_dir}/win/pins.json ]]; then
  d_real="${work}/t6"
  mkdir -p "${d_real}"
  run_script "${d_real}" --json --offline "${repo_dir}/win/pins.json" "${repo_dir}/win/gcloud/skipped-versions.txt"
  if [[ $(<"${d_real}/rc") == 0 ]] && jq -e '.name == "gcloud" and .pinned == "596.0.1" and .pinnedFile == "win/pins.json"' "${d_real}/out" >/dev/null; then
    ok "本物の repo の win/pins.json を読める"
  else
    ng "本物の repo" "rc=$(<"${d_real}/rc") out=$(cat "${d_real}/out") err=$(cat "${d_real}/err")"
  fi
fi

# 7. --pinned-only: 猶予のたった新しい版があっても exit 0。固定した版の zip の名前だけを 1 回問い合わせ、新しい版のことは何も出さない
d=$(new_case t7 595.0.0 $'594.0.0 古い見送り\n596.0.0 一時見送り')
cat >"${d}/page1.json" <<'EOF'
{"nextPageToken":"page2","items":[
  {"name":"google-cloud-sdk-595.0.0-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-08T14:33:12Z"},
  {"name":"google-cloud-sdk-596.0.1-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-10T10:00:00Z"}
]}
EOF
cat >"${d}/pinned.json" <<'EOF'
{"items":[{"name":"google-cloud-sdk-595.0.0-windows-x86_64-bundled-python.zip","timeCreated":"2026-12-08T14:33:12Z"}]}
EOF
GITHUB_ACTIONS=true run_script "${d}" "${d}/pins.json" "${d}/skipped-versions.txt" --pinned-only
if [[ $(<"${d}/rc") == 0 ]] && [[ $(grep -c '' "${d}/calls") == 1 ]] \
  && grep -F 'prefix=google-cloud-sdk-595.0.0-windows-x86_64-bundled-python.zip&' "${d}/calls" >/dev/null \
  && grep -F '固定した版は GCS にある (--pinned-only: 新しい版は見ていない)' "${d}/out" >/dev/null \
  && grep -F '594.0.0 は固定した版以下なので消してよい' "${d}/out" >/dev/null \
  && ! grep -F '596.0' "${d}/out" >/dev/null && ! grep '^::' "${d}/out" >/dev/null; then
  ok "--pinned-only は、猶予のたった新しい版があっても exit 0 (固定した版の zip だけを問い合わせる)"
else
  ng "--pinned-only" "rc=$(<"${d}/rc") calls=$(cat "${d}/calls") out=$(cat "${d}/out") err=$(cat "${d}/err")"
fi

# 8. --pinned-only で固定した版が GCS に無ければ exit 1 (::error の行も)。curl の失敗・JSON でない応答・見送りの書き損じは exit 2。
#    --json と一緒なら curl を呼ばずに exit 2
d=$(new_case t8 595.0.0 -)
echo '{}' >"${d}/pinned.json"
GITHUB_ACTIONS=true run_script "${d}" --pinned-only "${d}/pins.json" "${d}/skipped-versions.txt"
d2=$(new_case t8b 595.0.0 -)
echo 22 >"${d2}/curl.rc"
echo 'HTTP 503' >"${d2}/curl.err"
run_script "${d2}" --pinned-only "${d2}/pins.json" "${d2}/skipped-versions.txt"
d3=$(new_case t8c 595.0.0 -)
echo 'not json' >"${d3}/pinned.json"
run_script "${d3}" --pinned-only "${d3}/pins.json" "${d3}/skipped-versions.txt"
d4=$(new_case t8d 595.0.0 'bad-version 理由')
run_script "${d4}" --pinned-only "${d4}/pins.json" "${d4}/skipped-versions.txt"
d5=$(new_case t8e 595.0.0 -)
run_script "${d5}" --pinned-only --json "${d5}/pins.json" "${d5}/skipped-versions.txt"
if [[ $(<"${d}/rc") == 1 ]] && grep -F '!! 固定した版 595.0.0 が GCS (cloud-sdk-release) に見つかりません' "${d}/out" >/dev/null \
  && grep -F '::error title=Google Cloud CLI の固定した版::固定した版 595.0.0 が GCS に見つかりません' "${d}/out" >/dev/null \
  && ! grep -F '固定した版は GCS にある' "${d}/out" >/dev/null \
  && [[ $(<"${d2}/rc") == 2 && $(<"${d3}/rc") == 2 ]] && grep -F 'HTTP 503' "${d2}/err" >/dev/null && grep -F 'JSON でありません' "${d3}/err" >/dev/null \
  && [[ $(<"${d4}/rc") == 2 && ! -e ${d4}/calls ]] \
  && [[ $(<"${d5}/rc") == 2 && ! -e ${d5}/calls && ! -s ${d5}/out ]] && grep -F -- '--pinned-only は --json と一緒に使えません' "${d5}/err" >/dev/null; then
  ok "--pinned-only で固定した版が GCS に無ければ exit 1、curl の失敗・JSON でない応答・見送りの書き損じ・--json と一緒は exit 2"
else
  ng "--pinned-only の異常系" "rc=$(<"${d}/rc")/$(<"${d2}/rc")/$(<"${d3}/rc")/$(<"${d4}/rc")/$(<"${d5}/rc") out=$(cat "${d}/out") err=$(cat "${d2}/err" "${d3}/err" "${d5}/err")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
