#!/usr/bin/env bash
# shellcheck shell=bash
#
# Windows の Google Cloud CLI (gcloud。GCS の google-cloud-sdk-<版>-windows-x86_64-bundled-python.zip) の、
# dotfiles が固定した版を確かめ、上げられる新しい版を知らせる。
#
#   check-gcloud-version.sh [<pins.json> [<skipped-versions.txt>]]
#   check-gcloud-version.sh --pinned-only [<pins.json> [<skipped-versions.txt>]]
#   check-gcloud-version.sh --json [--dates] [<pins.json> [<skipped-versions.txt>]]
#   check-gcloud-version.sh --json --offline [<pins.json> [<skipped-versions.txt>]]
#
# 固定した版と SHA-256 は win/pins.json の tools.gcloud に書く。
# GCS JSON API (https://storage.googleapis.com/storage/v1/b/cloud-sdk-release/o) から
# google-cloud-sdk-<X.Y.Z>-windows-x86_64-bundled-python.zip の一覧と公開日時 (timeCreated) を読む。
#
# 手元で打つ。固定した版が GCS に無いか、公開から猶予の 7 日がたった新しい版 (見送っていないもの) があれば知らせる (exit 1)。
#
# --pinned-only は、固定した版の zip が GCS にあるかだけを確かめる (その名前だけを引き、新しい版は見ない。見送りの一覧は、書き損じと、
# 消してよい行を見るために読む)。CI (.github/workflows/gcloud-version.yml) はこれを流す。無ければ落ち、新しい版があっても落ちない。
#
# ## JSON の口 (--json)
#
# 固定した版より新しい版 (見送った版も理由つきで入れる) を、1 行の JSON で stdout に出す。形は
# check-winget-version.sh --json・check-codex-version.sh --json と同じ (name は gcloud、packageId は null、
# datesFrom は gcs、newer の url はアーカイブのダウンロード URL)。
# windows-pin-updates.sh が、猶予ごとの上げ先の候補に使う。
#
# --offline (--json と一緒に使う) は、ネットワークを使わずに pins.json と見送りの一覧だけを読み、同じ形の 1 行を出す
# (newer は null、datesChecked は false)。windows-pin-updates.sh --list --json に使う。
#
# 終了コード: 0 = 知らせることは無い (--json は出せた)、1 = 知らせることがある (--pinned-only なら、固定した版が GCS に無い)、
# 2 = 確かめられなかった。

set -eu -o pipefail

grace_days=${CHECK_GCLOUD_GRACE_DAYS:-7}
now=${CHECK_GCLOUD_NOW:-$(date +%s)}
gcs_api_base=${CHECK_GCLOUD_API_BASE:-https://storage.googleapis.com/storage/v1/b/cloud-sdk-release/o}
download_base=https://storage.googleapis.com/cloud-sdk-release
object_prefix=google-cloud-sdk-
object_suffix=-windows-x86_64-bundled-python.zip
title='Windows の Google Cloud CLI (gcloud)'
readme_section='Google Cloud CLI (gcloud) の新しい版が出たとき'
version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
version_example=596.0.0
max_pages=20

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
repo_dir=$(dirname "$(dirname "${script_dir}")")

usage() {
  cat <<'EOS'
Windows の Google Cloud CLI (gcloud) の、dotfiles が固定した版を確かめ、上げられる新しい版を知らせる。

使い方:
  check-gcloud-version.sh [<pins.json> [<skipped-versions.txt>]]
  check-gcloud-version.sh --pinned-only [<pins.json> [<skipped-versions.txt>]]
  check-gcloud-version.sh --json [--dates] [<pins.json> [<skipped-versions.txt>]]
  check-gcloud-version.sh --json --offline [<pins.json> [<skipped-versions.txt>]]

  pins.json の既定は repo の win/pins.json (tools.gcloud.version)。
  見送りの一覧の既定は win/gcloud/skipped-versions.txt (1 行に「版 理由」)。
  --pinned-only: 固定した版が GCS にあるかだけを確かめる (新しい版は見ない)
  --json:     固定した版より新しい版を 1 行の JSON で出す
  --offline:  --json で、ネットワークを使わずに固定した版だけを出す (newer は null)

終了コード: 0 = 知らせることは無い (--json は出せた)、1 = 知らせることがある (--pinned-only なら、固定した版が GCS に無い)、
2 = 確かめられなかった
EOS
}

args=()
json=0
offline=0
pinned_only=0
for arg in "$@"; do
  case ${arg} in
    -h | --help)
      usage
      exit 0
      ;;
    --json) json=1 ;;
    --offline) offline=1 ;;
    --pinned-only) pinned_only=1 ;;
    # 出た日は GCS の一覧から読むので、いつも入れる (check-winget-version.sh と同じ引数で呼べるよう受けるだけ)
    --dates) ;;
    -*)
      echo "不明な引数です: ${arg}" >&2
      usage >&2
      exit 2
      ;;
    *) args+=("${arg}") ;;
  esac
done
if ((${#args[@]} > 2)); then
  usage >&2
  exit 2
fi
if ((offline && ! json)); then
  echo "--offline は --json と一緒に使います。" >&2
  usage >&2
  exit 2
fi
if ((pinned_only && json)); then
  echo "--pinned-only は --json と一緒に使えません (--json は新しい版を出す口)。" >&2
  usage >&2
  exit 2
fi

pin_file=${args[0]:-${repo_dir}/win/pins.json}
skipped_file=${args[1]:-${repo_dir}/win/gcloud/skipped-versions.txt}
pin_label=${pin_file#"${repo_dir}/"}
skipped_label=${skipped_file#"${repo_dir}/"}

annotate() {
  local level=$1 m=$2
  [[ ${GITHUB_ACTIONS-} == true ]] || return 0
  m=${m//'%'/'%25'}
  m=${m//$'\r'/'%0D'}
  m=${m//$'\n'/'%0A'}
  echo "::${level} title=Google Cloud CLI の固定した版::${m}"
}

cannot_check() {
  local first=$1
  shift
  echo "!! ${first}" >&2
  if (($#)); then
    printf '%s\n' "$@" | sed 's/^/   /' >&2
  fi
  annotate error "確かめられなかった: ${first}"
  exit 2
}

newer_than() {
  [[ $1 != "$2" && $(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1) == "$1" ]]
}

if [[ ! ${grace_days} =~ ^(0|[1-9][0-9]*)$ ]]; then
  cannot_check "猶予の日数が読めません (CHECK_GCLOUD_GRACE_DAYS=${grace_days})。0 か、0 で始まらない整数 (日数) を渡す。"
fi

needed=(jq)
if ((! offline)); then
  needed+=(curl)
fi
for c in "${needed[@]}"; do
  if ! command -v "${c}" &>/dev/null; then
    cannot_check "${c} が見つかりません。"
  fi
done

if [[ ! -r ${pin_file} ]] || ! jq -e 'type == "object"' "${pin_file}" &>/dev/null; then
  cannot_check "pins.json が読めません (無い・JSON でない): ${pin_label}"
fi
pinned=$(jq -r '.tools.gcloud.version | if type == "string" then . else "" end' "${pin_file}")
if [[ -z ${pinned} ]]; then
  cannot_check "固定した版が読めません: ${pin_label} の tools.gcloud.version がありません。"
fi
if [[ ! ${pinned} =~ ${version_re} ]]; then
  cannot_check "固定した版が読めません: ${pin_label} の tools.gcloud.version の値 '${pinned}' が ${title} の版の形ではありません (例: ${version_example})。"
fi

skipped_versions=()
skipped_reasons=()
if [[ -f ${skipped_file} ]]; then
  n=0
  while IFS= read -r line || [[ -n ${line} ]]; do
    n=$((n + 1))
    if ((n == 1)); then
      line=${line#$'\xef\xbb\xbf'}
    fi
    line=${line%$'\r'}
    if [[ ${line} =~ ^[[:space:]]*(#|$) ]]; then
      continue
    fi
    read -r v reason <<<"${line}"
    if [[ ! ${v} =~ ${version_re} || -z ${reason} ]]; then
      cannot_check "見送りの一覧の ${n} 行目が読めません (${skipped_label}): ${line}" \
        "1 行に「版 理由」を空白で区切って書く。版は ${title} の版の形 (例: ${version_example} 試したら設定が読めなかった)。"
    fi
    skipped_versions+=("${v}")
    skipped_reasons+=("${reason}")
  done <"${skipped_file}"
fi

if ((offline)); then
  jq -cn --arg name gcloud --arg title "${title}" --arg pinned "${pinned}" \
    --arg pin "${pin_label}" --arg skipped "${skipped_label}" --arg section "${readme_section}" '{
      name: $name, title: $title, packageId: null, pinned: $pinned, pinnedFile: $pin, skippedFile: $skipped,
      pinnedListed: null, readmeSection: $section, datesFrom: "gcs", datesChecked: false, datesProblem: null, newer: null
    }'
  exit 0
fi

skip_reason() {
  local i
  for i in "${!skipped_versions[@]}"; do
    if [[ ${skipped_versions[i]} == "$1" ]]; then
      printf '%s' "${skipped_reasons[i]}"
      return 0
    fi
  done
  return 1
}

tmp=$(mktemp -d "${TMPDIR:-/tmp}/check-gcloud-version.XXXXXX")
trap 'rm -rf "${tmp}"' EXIT

: >"${tmp}/items.tsv"

fetch_pages() {
  local prefix=$1 start_offset=$2 token='' page=0 url body next
  while ((page < max_pages)); do
    page=$((page + 1))
    url="${gcs_api_base}?prefix=$(jq -rn --arg s "${prefix}" '$s|@uri')&fields=nextPageToken,items(name,timeCreated)"
    if [[ -n ${start_offset} ]]; then
      url+="&startOffset=$(jq -rn --arg s "${start_offset}" '$s|@uri')"
    fi
    if [[ -n ${token} ]]; then
      url+="&pageToken=$(jq -rn --arg s "${token}" '$s|@uri')"
    fi
    if ! body=$(curl -fsSL --max-time 60 "${url}" 2>"${tmp}/curl.err"); then
      cannot_check "GCS から Google Cloud CLI の版一覧を読めませんでした" "$(<"${tmp}/curl.err")"
    fi
    if ! jq -e 'type == "object"' <<<"${body}" &>/dev/null; then
      cannot_check "GCS の応答が JSON でありません"
    fi
    jq -r --arg pre "${object_prefix}" --arg suf "${object_suffix}" '
      .items[]?
      | select((.name | type == "string") and (.timeCreated | type == "string"))
      | select(.name | startswith($pre) and endswith($suf))
      | (.name | ltrimstr($pre) | rtrimstr($suf)) as $v
      | select($v | test("^[0-9]+\\.[0-9]+\\.[0-9]+$"))
      | "\($v)\t\(.timeCreated)"' <<<"${body}" >>"${tmp}/items.tsv"
    next=$(jq -r '.nextPageToken // empty' <<<"${body}")
    if [[ -z ${next} ]]; then
      break
    fi
    token=${next}
  done
}

if ((pinned_only)); then
  fetch_pages "${object_prefix}${pinned}${object_suffix}" ""
else
  fetch_pages "${object_prefix}" "${object_prefix}${pinned}"
  if [[ ${pinned} == 9* ]]; then
    major=${pinned%%.*}
    zeros=$(printf '%0*d' "${#major}" 0)
    fetch_pages "${object_prefix}1${zeros}" ""
  fi
fi

# 版ごとに、一番早い公開日時を 1 つ残し、sort -V で古い順に並べる
declare -A pub_epoch=()
declare -A pub_date=()
pinned_listed=false
while IFS=$'\t' read -r v ts; do
  [[ -n ${v} && -n ${ts} ]] || continue
  if [[ ${v} == "${pinned}" ]]; then
    pinned_listed=true
  fi
  ep=$(date -u -d "${ts}" +%s 2>/dev/null) || continue
  d=${ts%%T*}
  if [[ -z ${pub_epoch[${v}]-} ]] || ((ep < pub_epoch[${v}])); then
    pub_epoch[${v}]=${ep}
    pub_date[${v}]=${d}
  fi
done <"${tmp}/items.tsv"

newer_versions=()
if ((${#pub_epoch[@]} > 0)); then
  while IFS= read -r v; do
    [[ -n ${v} ]] || continue
    if newer_than "${v}" "${pinned}"; then
      newer_versions+=("${v}")
    fi
  done < <(printf '%s\n' "${!pub_epoch[@]}" | sort -V)
fi

if ((json)); then
  : >"${tmp}/newer.jsonl"
  for v in "${newer_versions[@]}"; do
    reason=''
    if reason=$(skip_reason "${v}"); then
      jq -cn --arg v "${v}" --arg r "${reason}" --arg url "${download_base}/${object_prefix}${v}${object_suffix}" \
        '{version: $v, skipped: $r, published: null, age: null, url: $url}' >>"${tmp}/newer.jsonl"
    else
      ep=${pub_epoch[${v}]}
      age=$(((now - ep) / 86400))
      if ((age < 0)); then age=0; fi
      jq -cn --arg v "${v}" --arg pub "${pub_date[${v}]}" --argjson age "${age}" \
        --arg url "${download_base}/${object_prefix}${v}${object_suffix}" \
        '{version: $v, skipped: null, published: $pub, age: $age, url: $url}' >>"${tmp}/newer.jsonl"
    fi
  done
  newer_json=$(jq -s '.' "${tmp}/newer.jsonl")
  jq -cn --arg name gcloud --arg title "${title}" --arg pinned "${pinned}" \
    --arg pin "${pin_label}" --arg skipped "${skipped_label}" --arg section "${readme_section}" \
    --argjson listed "${pinned_listed}" --argjson newer "${newer_json}" '{
      name: $name, title: $title, packageId: null, pinned: $pinned, pinnedFile: $pin, skippedFile: $skipped,
      pinnedListed: $listed, readmeSection: $section, datesFrom: "gcs", datesChecked: true, datesProblem: null, newer: $newer
    }'
  exit 0
fi

# 通常出力
echo "${title}: 固定した版 ${pinned} (${pin_label})"
changed=0
if [[ ${pinned_listed} == false ]]; then
  echo "!! 固定した版 ${pinned} が GCS (cloud-sdk-release) に見つかりません"
  annotate error "固定した版 ${pinned} が GCS に見つかりません"
  changed=1
elif ((pinned_only)); then
  echo "  固定した版は GCS にある (--pinned-only: 新しい版は見ていない)"
fi

ripe=()
young=()
for v in "${newer_versions[@]}"; do
  if reason=$(skip_reason "${v}"); then
    echo "  見送った: ${v} (${reason})"
    continue
  fi
  ep=${pub_epoch[${v}]}
  age=$(((now - ep) / 86400))
  if ((age < 0)); then age=0; fi
  if ((age >= grace_days)); then
    ripe+=("${v} (${pub_date[${v}]}、${age} 日前)")
  else
    young+=("${v} (${pub_date[${v}]}、${age} 日前、あと $((grace_days - age)) 日)")
  fi
done

if ((${#ripe[@]} > 0)); then
  msg="固定した版 ${pinned} より新しく、公開から ${grace_days} 日以上たった版があります: $(printf '%s・' "${ripe[@]}" | sed 's/・$//')"
  echo "!! ${msg}"
  echo "   上げ方: win/README.md の「${readme_section}」"
  annotate error "${msg}"
  changed=1
elif ((${#young[@]} > 0)); then
  msg="猶予 (${grace_days} 日) の中の新しい版: $(printf '%s・' "${young[@]}" | sed 's/・$//')"
  echo "  ※ ${msg}"
  annotate notice "${msg}"
elif ((! pinned_only)); then
  echo "  新しい版は無い (見送った版を除く)"
fi

# 固定した版以下になった見送り行の掃除案内
for i in "${!skipped_versions[@]}"; do
  if ! newer_than "${skipped_versions[i]}" "${pinned}"; then
    echo "  ※ 見送りの一覧 (${skipped_label}) の ${skipped_versions[i]} は固定した版以下なので消してよい"
  fi
done

exit "${changed}"
