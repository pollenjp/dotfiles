#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code (anthropics/claude-code) の、dotfiles が固定した版を確かめ、上げられる新しい版を知らせる。
#
#   check-claude-code-version.sh [<releases.json> [<skipped-versions.txt>]]
#   check-claude-code-version.sh --pinned-only [<releases.json> [<skipped-versions.txt>]]
#   check-claude-code-version.sh --json [--dates] [<releases.json> [<skipped-versions.txt>]]
#   check-claude-code-version.sh --json --offline [<releases.json> [<skipped-versions.txt>]]
#
# 固定した版と sha256 は nix/pkgs/claude-code/releases.json (書くのはそこ 1 か所だけ)。版 1 つと、GitHub の release (tag v<版>) の
# claude-<platform>.tar.gz (Windows は claude-<platform>.zip) の sha256 を、下の targets の 5 つの platform ごとに持つ。Windows の
# win/claude-code/Install-ClaudeCode.ps1 と Linux・macOS の home-manager (nix/pkgs/claude-code) が、その版を入れる。
#
# 手元で打つ (gh のログインと gpg・gpgv が要る)。CI (.github/workflows/claude-code-version.yml) は --pinned-only を流す。書いた版が合わなければ
# 落ち、新しい版があっても落ちない。
#
# ## 確かめること
#
# 1. releases.json の形: version が X.Y.Z で、sha256 がちょうど 5 つの platform を持ち、どれも 64 桁の小文字の hex。足りない
#    platform・余分な platform も誤り (exit 2)
# 2. 固定した版の release (v<版>) が GitHub にあり、prerelease でなく、platform ごとの asset の digest (GitHub が asset に付ける sha256) と、
#    同じ release の SHASUMS256.txt の行が、固定した値と同じか。SHASUMS256.txt は、同じ release の SHASUMS256.txt.sig を Anthropic の
#    鍵 (下の「署名」) で確かめる。公開の後で asset・SHASUMS256.txt・署名が差し替えられると、ここで気づく (違う・無い・署名が合わなければ
#    exit 1)。release か SHASUMS256.txt・SHASUMS256.txt.sig を読めない、鍵が使えなければ exit 2
# 3. 固定した版より新しい版 (tag が v<X.Y.Z> の release。後ろの付いた tag と draft は数えない。同じ版は早く出た方) のうち、公開
#    (release の publishedAt) から猶予の 7 日がたった、見送っていないもの。あれば、いちばん新しいものを、その版の 5 つの platform の
#    sha256 (その release の SHASUMS256.txt の値。署名を確かめられたときだけ出す) と release の URL を添えて知らせる (exit 1)。猶予の
#    中の版だけなら、※ の行で知らせて exit 0 (GitHub Actions の中なら ::notice の行にも)
#
# --pinned-only は 1. と 2. だけを確かめる。release の一覧は問い合わせず、3. の版は何も出さない (見送りの一覧は、書き損じと、消してよい
# 行を見るために読む)。
#
# release の一覧は、新しく作った順の 100 件 (GraphQL の 1 回ぶん) だけを読む。anthropics/claude-code はおよそ 1 日に 1 つ出すので、
# 100 件はおよそ 3 か月ぶん。それより前に作った release の版は数えない (猶予の 7 日より長いので、知らせる版はふつうこの中にある)。
#
# ## 署名
#
# Anthropic は release ごとの checksum の一覧を、Claude Code の release の鍵 (Anthropic Claude Code Release Signing
# <security@anthropic.com>。指紋は下の key_fpr) で署名している (https://code.claude.com/docs/en/setup の「Binary integrity and code signing」。
# 公開の場所は https://downloads.claude.ai/keys/claude-code.asc)。GitHub の release の SHASUMS256.txt.sig も同じ鍵の署名 (2026-12-22 に
# 2.1.354 で確かめた)。鍵は releases.json の隣の release-key.asc (repo に写したもの) を読み、指紋がちょうど key_fpr の鍵 1 つだけかを
# 確かめてから、その鍵だけの keyring で gpgv に照らさせる (gpg --verify でなく gpgv にするのは、渡した keyring の鍵だけを信じ、手元の
# 鍵束や trust db を見ないため)。gpgv の VALIDSIG の行の主鍵の指紋 (最後の欄) が key_fpr であることも見る。鍵が替わったら (指紋が
# 違う・署名が合わない)、docs で新しい指紋を確かめてから release-key.asc と key_fpr を一緒に替える (win/README.md の
# 「Claude Code の新しい版が出たとき」)。
#
# Windows の claude.exe の Authenticode は Install-ClaudeCode.ps1 が入れる前に見る。Linux・macOS の nix の package は releases.json の
# sha256 で落とす (fetchurl)。ここで署名を確かめた SHASUMS256.txt と照らした sha256 なので、どちらも Anthropic の署名に結び付く。
#
# ## 見送りの一覧
#
# releases.json の隣の skipped-versions.txt (nix/pkgs/claude-code/skipped-versions.txt)。1 行に 1 つ、「版 理由」を空白で区切って書く。
# 版は tag の v の後ろ (X.Y.Z)。# で始まる行と空行は読まない。同じ版の行が 2 つあれば初めの行の理由。BOM 付き・CRLF で
# 保存されても読む。見送った版は 3. の数えに入れず (猶予の中の ※ にも出さない)、「見送った」と 1 行出す。固定した版以下に
# なった行は、消してよいと出すだけで落とさない。書き損じの行は確かめられない (exit 2)。
#
# ## JSON の口 (--json)
#
# 固定した版より新しい版 (3. と同じ数え方。見送った版も理由つきで入れる) を、1 行の JSON で stdout に出す。形は
# check-winget-version.sh --json と同じ (name は claude-code、packageId は null、datesFrom は github、newer の url は release の
# ページ)。pinnedListed は null (固定した版の release は 2. が見る)。1. の形は確かめ、2. はしない (署名も見ないので gpg・gpgv は要らない)。
# 出た日は release の一覧から読むので、--dates の有無によらず入れる (--dates は受けるだけ)。release の一覧が読めなければ、何も出さずに
# exit 2。windows-pin-updates.sh が、猶予ごとの上げ先の候補に使う。
#
# --offline (--json と一緒に使う) は、ネットワークを使わずに releases.json と見送りの一覧だけを読み、同じ形の 1 行を出す。引かない
# ものは newer が null、datesChecked が false。どちらかが読めなければ、何も出さずに exit 2。windows-pin-updates.sh --list --json
# (固定した版の一覧) に使う。
#
# 終了コード: 0 = 知らせることは無い、1 = 知らせることがある (--pinned-only なら、固定した版が合わない)、2 = 確かめられなかった
# (releases.json が読めない・API の失敗・落とせない・鍵が使えない)。1 と 2 が両方あれば 1。GitHub Actions の中では、落ちる理由を
# ::error の行にも出す。
#
# ## GitHub の問い合わせ (GraphQL)
#
# GitHub は gh api graphql で 1 回読む。release の一覧 (別名 releases。--pinned-only では入れない) は、check-winget-version.sh の release の
# 一覧と同じ形の問い合わせ (変数 owner・name・first)。2. の固定した版の release (別名 pinned) は同じ問い合わせに入れ、asset は名前で
# 1 つずつ引く (check-codex-version.sh と同じ形)。SHASUMS256.txt と SHASUMS256.txt.sig は curl で落とす。
#
# ## 依存
#
# bash・curl・gh (GitHub の GraphQL API。CI では GH_TOKEN)・jq・gpg (鍵の指紋を読み、keyring にする)・gpgv・date・sort (-V)。
# GitHub の ubuntu のランナーにはどれも最初から入っている。--json は jq と gh だけ、--json --offline は jq だけを使う。
#
# 試験 (nix/tests/check-claude-code-version.test.sh) だけが使う環境変数: CHECK_CLAUDE_CODE_NOW (今の時刻)・CHECK_CLAUDE_CODE_GRACE_DAYS
# (猶予の日数)・CHECK_CLAUDE_CODE_KEY_FPR (鍵の指紋。試験で作った使い捨ての鍵の指紋を渡す)。

set -eu -o pipefail

# 新しい版を知らせるまでの猶予 (公開からの日数)。決めるのはここ 1 か所だけ。テストは CHECK_CLAUDE_CODE_GRACE_DAYS で変える
grace_days=${CHECK_CLAUDE_CODE_GRACE_DAYS:-7}
# 今の時刻 (UNIX 秒)。テストは CHECK_CLAUDE_CODE_NOW で決める
now=${CHECK_CLAUDE_CODE_NOW:-$(date +%s)}
# Claude Code の release の鍵の指紋 (主鍵。code.claude.com/docs/en/setup の「Binary integrity and code signing」の値)。テストは
# CHECK_CLAUDE_CODE_KEY_FPR で、試験で作った鍵の指紋に替える
key_fpr=${CHECK_CLAUDE_CODE_KEY_FPR:-31DDDE24DDFAB679F42D7BD2BAA929FF1A7ECACE}
repo_owner=anthropics
repo_name=claude-code
# release の tag の頭 (v<X.Y.Z>)
tag_prefix=v
# release の一覧を読む件数 (新しく作った順)
releases_first=100
# releases.json の sha256 の platform (claude-<platform>.tar.gz・claude-<platform>.zip の <platform>)。並びは誤りの文に並べる順
targets=(darwin-arm64 linux-arm64 linux-x64 win32-arm64 win32-x64)
sums_name=SHASUMS256.txt
sig_name=SHASUMS256.txt.sig
title='Claude Code'
readme_section='Claude Code の新しい版が出たとき'
version_re='^[0-9]+\.[0-9]+\.[0-9]+$'
version_example=2.1.360

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
repo_dir=$(dirname "$(dirname "${script_dir}")")

usage() {
  cat <<'EOS'
Claude Code の、dotfiles が固定した版を確かめ、上げられる新しい版を知らせる。

使い方:
  check-claude-code-version.sh [<releases.json> [<skipped-versions.txt>]]
  check-claude-code-version.sh --pinned-only [<releases.json> [<skipped-versions.txt>]]
  check-claude-code-version.sh --json [--dates] [<releases.json> [<skipped-versions.txt>]]
  check-claude-code-version.sh --json --offline [<releases.json> [<skipped-versions.txt>]]

  releases.json の既定は repo の nix/pkgs/claude-code/releases.json (固定した版と sha256 の 1 か所)。
  見送りの一覧の既定は releases.json の隣の skipped-versions.txt (1 行に「版 理由」)。
  SHASUMS256.txt の署名は releases.json の隣の release-key.asc (Anthropic の release の鍵) で確かめる。
  --pinned-only: 固定した版が GitHub の release と合うか (署名も) だけを確かめる (新しい版は見ない)
  --json:     固定した版より新しい版を 1 行の JSON で出す (固定した版の release の照らし直しと署名の確かめはしない)
  --offline:  --json で、ネットワークを使わずに固定した版だけを出す (newer は null)

終了コード: 0 = 知らせることは無い、1 = 知らせることがある (--pinned-only なら、固定した版が合わない)、2 = 確かめられなかった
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
    # 出た日は release の一覧から読むので、いつも入れる (check-winget-version.sh と同じ引数で呼べるよう受けるだけ)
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
releases_file=${args[0]:-${repo_dir}/nix/pkgs/claude-code/releases.json}
skipped_file=${args[1]:-$(dirname "${releases_file}")/skipped-versions.txt}
key_file=$(dirname "${releases_file}")/release-key.asc
# 出力では、repo の中のファイルを repo からのパスで見せる (CI ではランナーの長いパスになるため)
releases_label=${releases_file#"${repo_dir}/"}
skipped_label=${skipped_file#"${repo_dir}/"}
key_label=${key_file#"${repo_dir}/"}

# GitHub Actions の中なら、実行の画面の先頭に出る ::<$1> の行 (error か notice) を出す (% と改行は決まりどおりに書き換える)
annotate() {
  local level=$1 m=$2
  [[ ${GITHUB_ACTIONS-} == true ]] || return 0
  m=${m//'%'/'%25'}
  m=${m//$'\r'/'%0D'}
  m=${m//$'\n'/'%0A'}
  echo "::${level} title=Claude Code の固定した版::${m}"
}

changed=0
broken=0
# 知らせること (exit 1)
report() {
  echo "!! $1"
  annotate error "$1"
  changed=1
}
# 確かめられなかったこと (exit 2)
trouble() {
  echo "!! 確かめられなかった: $1" >&2
  annotate error "確かめられなかった: $1"
  broken=1
}
# 確かめられず、ここで終わる。$1: 1 行目 (!! を付ける)、残り: 続きの行 (3 つの空白で字下げ)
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

# $1 が $2 より新しいか (sort -V で数として比べる)
newer_than() {
  [[ $1 != "$2" && $(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1) == "$1" ]]
}

# 030 のような 0 始まりは、bash の算術で 8 進数として読まれるので受けない
if [[ ! ${grace_days} =~ ^(0|[1-9][0-9]*)$ ]]; then
  cannot_check "猶予の日数が読めません (CHECK_CLAUDE_CODE_GRACE_DAYS=${grace_days})。0 か、0 で始まらない整数 (日数) を渡す。"
fi

# --offline はネットワークに出ないので gh は要らず、--json は SHASUMS256.txt を落とさず署名も見ないので curl・gpg・gpgv は要らない
needed=(jq)
if ((! offline)); then
  needed+=(gh)
fi
if ((! json)); then
  needed+=(curl gpg gpgv)
fi
for c in "${needed[@]}"; do
  if ! command -v "${c}" &>/dev/null; then
    hint='home-manager switch'
    # gnupg は home-manager が入れないので、nixpkgs から借りて流す
    if [[ ${c} == gpg* ]]; then
      hint='repo の root で nix shell --inputs-from ./nix nixpkgs#gnupg --command nix/scripts/check-claude-code-version.sh'
    fi
    cannot_check "${c} が見つかりません (CI なら GitHub の ubuntu のランナーに入っている。手元なら ${hint})。"
  fi
done

# releases.json の値を読む。$1: jq の式。無ければ空
pin() {
  jq -r "$1 // \"\" | tostring" "${releases_file}" 2>/dev/null || true
}

if [[ ! -r ${releases_file} ]] || ! jq -e 'type == "object"' "${releases_file}" &>/dev/null; then
  echo "!! releases.json が読めません (無い・JSON でない): ${releases_file}" >&2
  annotate error "releases.json が読めません: ${releases_file}"
  exit 2
fi
version=$(pin .version)
declare -A pinned_sha=()
bad=''
[[ ${version} =~ ${version_re} ]] || bad+=" version=${version}"
for target in "${targets[@]}"; do
  pinned_sha[${target}]=$(pin ".sha256[\"${target}\"]")
  [[ ${pinned_sha[${target}]} =~ ^[0-9a-f]{64}$ ]] || bad+=" sha256.${target}=${pinned_sha[${target}]}"
done
# 5 つのほかの platform (jq の keys の並び)。releases.json の sha256 の鍵は targets とちょうど同じでないと誤り
extra=$(jq -r --arg known "${targets[*]}" '
  ($known | split(" ")) as $k
  | (.sha256 // {}) | if type == "object" then keys[] | select(. as $t | $k | index($t) | not) else empty end' \
  "${releases_file}" 2>/dev/null) || extra=''
while IFS= read -r target; do
  [[ -z ${target} ]] || bad+=" sha256.${target}=(知らない target)"
done <<<"${extra}"
if [[ -n ${bad} ]]; then
  echo "!! releases.json から固定した版と sha256 を読めません (${bad# }): ${releases_file}" >&2
  annotate error "releases.json から固定した版と sha256 を読めません: ${releases_file}"
  exit 2
fi

# 見送りの一覧 (無ければ空)。win/ の ps1 の隣の一覧と同じく、BOM 付き・CRLF で保存されても読む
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

# 版 $1 を見送っていれば、理由 (同じ版の初めの行) を出して 0 を返す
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

# --json の 1 行 (ネットワークで引かないものだけを埋めた形。newer は null、datesChecked は false)
json_head() {
  jq -cn --arg pinned "${version}" --arg file "${releases_label}" --arg skipped "${skipped_label}" \
    --arg title "${title}" --arg section "${readme_section}" '{
      name: "claude-code", title: $title, packageId: null, pinned: $pinned, pinnedFile: $file, skippedFile: $skipped,
      pinnedListed: null, readmeSection: $section, datesFrom: "github", datesChecked: false, datesProblem: null, newer: null
    }'
}

# --json --offline: releases.json と見送りの一覧から読めたものだけを 1 行で出して終わる (ネットワークに出ない)
if ((offline)); then
  json_head
  exit 0
fi

pins=''
for target in "${targets[@]}"; do
  pins+="${pins:+・}${target} ${pinned_sha[${target}]:0:12}…"
done
if ((! json)); then
  echo "固定した版: ${version} (sha256 ${pins})"
fi

tmp=$(mktemp -d "${TMPDIR:-/tmp}/check-claude-code-version.XXXXXX")
trap 'rm -rf "${tmp}"' EXIT

# platform $1 の asset の名前 (Windows は zip、ほかは tar.gz)
asset_name() {
  case $1 in
    win32-*) echo "claude-$1.zip" ;;
    *) echo "claude-$1.tar.gz" ;;
  esac
}

# release のページの URL。$1: 版
release_url() {
  echo "https://github.com/${repo_owner}/${repo_name}/releases/tag/${tag_prefix}$1"
}

# URL $1 を $2 に落とす。落とせなければ 1 (stdin は渡さない)
fetch() {
  curl -fsSL --max-time 60 -o "$2" "$1" </dev/null
}

# GitHub の GraphQL を 1 回打つ。$1: 応答の本文の書き先 (gh の stderr は $1.err)、残り: gh api graphql の引数 (-f query=<文> と変数)。
# stdin は渡さない
graphql() {
  local out=$1
  shift
  gh api graphql "$@" >"${out}" 2>"${out}.err" </dev/null || true
}

# 応答 $1 の、path の頭が $2 (JSON の配列。省けば全部) の誤りの文 (1 行に 1 つ)
errors_at() {
  jq -r --argjson p "${2:-[]}" \
    '.errors[]? | select((.path // [])[0:($p | length)] == $p) | .message // "(文の無い誤り)"' "$1" 2>/dev/null || true
}

# 応答 $1 の、path の頭が $2 の所を読めなかったわけ (errors の文。無ければ gh の stderr、それも無ければ応答の頭)
why_failed() {
  local why
  why=$(errors_at "$1" "${2:-[]}")
  if [[ -z ${why} && -s $1.err ]]; then
    why=$(<"$1.err")
  fi
  if [[ -z ${why} ]]; then
    why=$(head -c 300 "$1")
  fi
  printf '%s' "${why}"
}

# 問い合わせを打ち、応答を $1 に書く。release の一覧が releases (--pinned-only の無いときだけ)、固定した版の release が pinned (--json の
# 無いときだけ)。値は変数で渡す (文に埋め込まない)。asset は名前で 1 つずつ引く (a<platform の番号> と、SHASUMS256.txt の sums・
# SHASUMS256.txt.sig の sig)
# shellcheck disable=SC2016 # 一重引用符の中の $ は GraphQL の変数の名前 (bash では展開しない)
ask_github() {
  local decls='$owner: String!, $name: String!' fields='' i
  local -a vars=(-f "owner=${repo_owner}" -f "name=${repo_name}")
  if ((! pinned_only)); then
    decls+=', $first: Int!'
    vars+=(-F "first=${releases_first}")
  fi
  if ((! json)); then
    decls+=', $tag: String!, $sums: String!, $sig: String!'
    vars+=(-f "tag=${tag_prefix}${version}" -f "sums=${sums_name}" -f "sig=${sig_name}")
    fields+=' pinned: repository(owner: $owner, name: $name) { release(tagName: $tag) { tagName isDraft isPrerelease url'
    for i in "${!targets[@]}"; do
      decls+=", \$a${i}: String!"
      vars+=(-f "a${i}=$(asset_name "${targets[i]}")")
      fields+=" a${i}: releaseAssets(first: 1, name: \$a${i}) { nodes { name digest } }"
    done
    fields+=' sums: releaseAssets(first: 1, name: $sums) { nodes { name downloadUrl } }'
    fields+=' sig: releaseAssets(first: 1, name: $sig) { nodes { name downloadUrl } } } }'
  fi
  if ((! pinned_only)); then
    fields+=' releases: repository(owner: $owner, name: $name) { releases(first: $first, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { tagName publishedAt isDraft isPrerelease url } } }'
  fi
  graphql "$1" -f "query=query(${decls}) {${fields} }" "${vars[@]}"
}

reply="${tmp}/ask.json"
ask_github "${reply}"
# data の無い応答 (HTTP の失敗・問い合わせの誤り・JSON でない) は、何も確かめられない
if ! jq -e '.data | type == "object"' "${reply}" &>/dev/null; then
  cannot_check "GitHub を読めませんでした (gh api graphql):" "$(why_failed "${reply}")"
fi

# release の一覧 (応答の releases) から、tag が v<X.Y.Z> で draft でなく出た時刻のある release の、版・出た時刻 (UNIX 秒)・
# 出た日を、出た順 (古い順) に 1 行に 1 つ (区切りは \x1f) 出す。同じ版は早く出た方だけ。読めなければ 1
release_rows() {
  jq -r --arg prefix "${tag_prefix}" '
    .data.releases.releases.nodes
    | if type == "array" then . else error("release の一覧ではない") end
    | [ .[] | select((.isDraft | not) and .publishedAt != null)
        | { v: ((.tagName // "" | capture("^" + $prefix + "(?<v>[0-9]+[.][0-9]+[.][0-9]+)$").v) // ""),
            at: (.publishedAt | fromdateiso8601), day: .publishedAt[0:10] }
        | select(.v != "") ]
    | sort_by(.at)
    | reduce .[] as $r ([]; if any(.[]; .v == $r.v) then . else . + [$r] end)
    | .[] | [.v, (.at | tostring), .day] | join("\u001f")' "${reply}" 2>/dev/null
}

# 固定した版より新しい版を、古い順 (sort -V) に newer に、出た時刻と出た日を at・day に入れる。release の一覧を読めなければ 1 を返し、
# わけを list_why に入れる
newer=()
declare -A at=() day=()
list_why=''
read_newer() {
  local rows v t d
  if jq -e '.data.releases == null' "${reply}" &>/dev/null || ! rows=$(release_rows); then
    list_why=$(why_failed "${reply}" '["releases"]')
    if jq -e '.data.releases != null' "${reply}" &>/dev/null; then
      list_why='release の一覧ではない'
    fi
    return 1
  fi
  while IFS=$'\x1f' read -r v t d; do
    [[ -n ${v} ]] || continue
    at[${v}]=${t}
    day[${v}]=${d}
  done <<<"${rows}"
  if ((${#at[@]})); then
    while IFS= read -r v; do
      if newer_than "${v}" "${version}"; then
        newer+=("${v}")
      fi
    done < <(printf '%s\n' "${!at[@]}" | sort -V)
  fi
  return 0
}

# ---------------------------------------------------------------------------
# --json: 固定した版より新しい版を 1 行で出す
# ---------------------------------------------------------------------------
if ((json)); then
  if ! read_newer; then
    cannot_check "GitHub の ${repo_owner}/${repo_name} の release の一覧を読めませんでした (gh api graphql):" "${list_why}"
  fi
  items="${tmp}/newer.jsonl"
  : >"${items}"
  for v in "${newer[@]}"; do
    reason=''
    if reason=$(skip_reason "${v}"); then
      :
    else
      reason=''
    fi
    jq -cn --arg v "${v}" --arg reason "${reason}" --arg day "${day[${v}]}" --argjson age "$(((now - ${at[${v}]}) / 86400))" \
      --arg url "$(release_url "${v}")" '{
        version: $v,
        skipped: (if $reason == "" then null else $reason end),
        published: $day,
        age: $age,
        url: $url
      }' >>"${items}"
  done
  json_head | jq -c --slurpfile newer "${items}" '.datesChecked = true | .newer = $newer'
  exit 0
fi

# ---------------------------------------------------------------------------
# 1 回の確かめ (引数なしと --pinned-only)
# ---------------------------------------------------------------------------

# 署名の鍵: release-key.asc が、指紋がちょうど key_fpr の主鍵 1 つだけを持つかを見て、その鍵だけの keyring (gpgv が読む形) を作る。
# 使えれば keyring にそのパスを、使えなければ key_problem にわけを入れる (署名は確かめられない。exit 2)。gpg には空の GNUPGHOME を渡す
# (手元の鍵束を見ない・書かない)
gnupg_home="${tmp}/gnupg"
mkdir -m 700 "${gnupg_home}"
keyring=''
key_problem=''
# release-key.asc の主鍵の指紋を 1 行に 1 つ出す (gpg の --with-colons の pub の後ろの fpr)。読めなければ 1
key_fprs() {
  local colons
  colons=$(GNUPGHOME="${gnupg_home}" gpg --batch --quiet --with-colons --show-keys "${key_file}" 2>/dev/null </dev/null) || return 1
  awk -F: '$1 == "pub" { want = 1; next } $1 == "fpr" && want { print $10 } { want = 0 }' <<<"${colons}"
}
if [[ ! -r ${key_file} ]]; then
  key_problem="署名の鍵 ${key_label} が無い"
elif ! fprs=$(key_fprs) || [[ -z ${fprs} ]]; then
  key_problem="署名の鍵 ${key_label} を読めない (OpenPGP の公開鍵でない)"
elif [[ ${fprs} != "${key_fpr}" ]]; then
  key_problem="署名の鍵 ${key_label} の主鍵の指紋が ${key_fpr} だけでない ($(tr '\n' ' ' <<<"${fprs}" | sed 's/ $//'))"
elif ! GNUPGHOME="${gnupg_home}" gpg --batch --quiet --yes --dearmor --output "${tmp}/release-key.gpg" "${key_file}" \
  2>"${tmp}/dearmor.err" </dev/null; then
  key_problem="署名の鍵 ${key_label} を keyring にできない (gpg --dearmor: $(head -n 1 "${tmp}/dearmor.err"))"
else
  keyring="${tmp}/release-key.gpg"
fi
if [[ -n ${key_problem} ]]; then
  trouble "${key_problem}。SHASUMS256.txt の署名を確かめられない (鍵は https://downloads.claude.ai/keys/claude-code.asc。指紋は https://code.claude.com/docs/en/setup の「Binary integrity and code signing」で確かめる)"
fi

# SHASUMS256.txt ($1) の署名 ($2) を、鍵の keyring で確かめる。合えば 0、署名が合わなければ 1、鍵が使えなければ 2。わけを sig_why に
# 入れる。gpgv の VALIDSIG の行の最後の欄 (主鍵の指紋) が key_fpr であることも見る
sig_why=''
verify_sig() {
  local status rc=0 signer
  sig_why=''
  if [[ -z ${keyring} ]]; then
    sig_why=${key_problem}
    return 2
  fi
  status=$(GNUPGHOME="${gnupg_home}" gpgv --keyring "${keyring}" --status-fd 1 "$2" "$1" 2>"${tmp}/gpgv.err" </dev/null) || rc=$?
  signer=$(awk '$1 == "[GNUPG:]" && $2 == "VALIDSIG" { print $NF }' <<<"${status}")
  if ((rc == 0)) && [[ ${signer} == "${key_fpr}" ]]; then
    return 0
  fi
  if [[ ${status} == *'[GNUPG:] BADSIG '* ]]; then
    sig_why='署名が合わない (BADSIG)'
  elif [[ ${status} == *'[GNUPG:] NO_PUBKEY '* ]]; then
    sig_why="Anthropic の鍵の署名でない (NO_PUBKEY $(awk '$1 == "[GNUPG:]" && $2 == "NO_PUBKEY" { print $3; exit }' <<<"${status}"))"
  elif ((rc == 0)); then
    sig_why="署名した鍵の指紋が ${key_fpr} でない (${signer:-VALIDSIG の行が無い})"
  else
    sig_why="gpgv の終了コード ${rc}: $(head -n 1 "${tmp}/gpgv.err")"
  fi
  return 1
}

# 2. 固定した版の release の asset の digest と SHASUMS256.txt (とその署名)
pinned_state=$(jq -r '.data.pinned | if . == null then "failed" elif .release == null then "absent" else "release" end' "${reply}")
# GitHub の一部だけの失敗は、release が null で、errors が付く (無い tag には付かない)。--pinned-only では、無いと言わずに確かめられないとする
if ((pinned_only)) && [[ ${pinned_state} == absent && -n $(errors_at "${reply}" '["pinned"]') ]]; then
  pinned_state=failed
fi
case ${pinned_state} in
  failed)
    why=$(why_failed "${reply}" '["pinned"]')
    trouble "GitHub の ${repo_owner}/${repo_name} の release ${tag_prefix}${version} を読めない (gh api graphql: ${why%%$'\n'*})"
    ;;
  absent)
    report "固定した版の release ${tag_prefix}${version} が GitHub に無い (https://github.com/${repo_owner}/${repo_name}/releases)。releases.json の版を確かめる"
    ;;
  release)
    if jq -e '.data.pinned.release.isPrerelease == true' "${reply}" &>/dev/null; then
      report "固定した版の release ${tag_prefix}${version} が prerelease になっている ($(release_url "${version}"))"
    fi
    for i in "${!targets[@]}"; do
      target=${targets[i]}
      sha=${pinned_sha[${target}]}
      digest=$(jq -r --arg a "a${i}" '.data.pinned.release[$a].nodes[0].digest // ""' "${reply}")
      if [[ -z ${digest} ]]; then
        report "固定した版の release ${tag_prefix}${version} に $(asset_name "${target}") が無いか、digest が無い ($(release_url "${version}"))"
      elif [[ ${digest} == "sha256:${sha}" ]]; then
        echo "同じ: ${version} の $(asset_name "${target}") の digest (${sha:0:12}…)"
      else
        report "${version} の $(asset_name "${target}") の digest (${digest}) が、固定した値 ${sha} と違う。公開の後で asset が差し替えられたかもしれない"
      fi
    done
    sums_url=$(jq -r '.data.pinned.release.sums.nodes[0].downloadUrl // ""' "${reply}")
    sig_url=$(jq -r '.data.pinned.release.sig.nodes[0].downloadUrl // ""' "${reply}")
    if [[ -z ${sums_url} ]]; then
      report "固定した版の release ${tag_prefix}${version} に ${sums_name} が無い ($(release_url "${version}"))"
    elif fetch "${sums_url}" "${tmp}/pinned-sums"; then
      # 署名 (SHASUMS256.txt.sig)
      if [[ -z ${sig_url} ]]; then
        report "固定した版の release ${tag_prefix}${version} に ${sig_name} が無い (${sums_name} の署名を確かめられない。$(release_url "${version}"))"
      elif ! fetch "${sig_url}" "${tmp}/pinned-sums.sig"; then
        trouble "${version} の ${sig_name} を落とせない: ${sig_url}"
      else
        sig_rc=0
        verify_sig "${tmp}/pinned-sums" "${tmp}/pinned-sums.sig" || sig_rc=$?
        case ${sig_rc} in
          0) echo "署名: ${version} の ${sums_name} は Anthropic の鍵 (${key_fpr}) の署名で確かめた" ;;
          1) report "${version} の ${sums_name} を Anthropic の鍵 (${key_fpr}) の署名で確かめられない: ${sig_why}。公開の後で ${sums_name} か ${sig_name} が差し替えられたかもしれない" ;;
          # 鍵が使えないことは、上で 1 回だけ知らせた
          *) ;;
        esac
      fi
      for target in "${targets[@]}"; do
        sha=${pinned_sha[${target}]}
        listed=''
        while read -r s f; do
          if [[ ${f} == "$(asset_name "${target}")" ]]; then
            listed=${s}
            break
          fi
        done <"${tmp}/pinned-sums"
        if [[ ${listed} != "${sha}" ]]; then
          report "${version} の ${sums_name} の $(asset_name "${target}") の行 (${listed:-無い}) が、固定した値 ${sha} と違う"
        fi
      done
    else
      trouble "${version} の ${sums_name} を落とせない: ${sums_url}"
    fi
    ;;
esac

# 3. 固定した版より新しい版のうち、猶予がたったもの (--pinned-only では引いていない)
if ((pinned_only)); then
  :
elif ! read_newer; then
  trouble "GitHub の ${repo_owner}/${repo_name} の release の一覧を読めない (gh api graphql: ${list_why%%$'\n'*})"
else
  ripe=''
  ripe_age=''
  waiting=''
  for v in "${newer[@]}"; do
    # 見送った版は数えない
    if reason=$(skip_reason "${v}"); then
      echo "  ${v} は見送った (${reason})"
      continue
    fi
    age=$(((now - ${at[${v}]}) / 86400))
    if ((age >= grace_days)); then
      ripe=${v}
      ripe_age=${age}
    else
      waiting+="${v} (公開 ${day[${v}]}, ${age} 日前。あと $((grace_days - age)) 日)、"
    fi
  done
  if [[ -n ${ripe} ]]; then
    # その版の SHASUMS256.txt を落とし、署名を確かめられたときだけ sha256 を出す (確かめていない値を releases.json に写させない)
    ripe_dl="https://github.com/${repo_owner}/${repo_name}/releases/download/${tag_prefix}${ripe}"
    if fetch "${ripe_dl}/${sums_name}" "${tmp}/ripe-sums" && fetch "${ripe_dl}/${sig_name}" "${tmp}/ripe-sums.sig"; then
      sig_rc=0
      verify_sig "${tmp}/ripe-sums" "${tmp}/ripe-sums.sig" || sig_rc=$?
      if ((sig_rc == 0)); then
        ripe_sums=''
        for target in "${targets[@]}"; do
          listed=''
          while read -r s f; do
            if [[ ${f} == "$(asset_name "${target}")" ]]; then
              listed=${s}
              break
            fi
          done <"${tmp}/ripe-sums"
          ripe_sums+="${ripe_sums:+・}${target} ${listed:-無い (この版には上げられない)}"
        done
        ripe_sums+=" (${sums_name} の署名を Anthropic の鍵で確かめた)"
      elif ((sig_rc == 1)); then
        ripe_sums="は出さない (${sums_name} を Anthropic の鍵の署名で確かめられない: ${sig_why})"
      else
        ripe_sums="は出さない (${sums_name} の署名を確かめられない: ${sig_why})"
      fi
    else
      ripe_sums="不明 (${sums_name} か ${sig_name} を落とせない)"
    fi
    report "新しい版 ${ripe} が公開から ${ripe_age} 日たった (公開 ${day[${ripe}]}・猶予 ${grace_days} 日)。sha256 ${ripe_sums}。release: $(release_url "${ripe}")。上げ方は win/README.md の「${readme_section}」"
  fi
  if [[ -n ${waiting} ]]; then
    note="新しい版 ${waiting%、} は猶予の中 (固定した版 ${version})"
    echo "  ※ ${note}"
    annotate notice "${note}"
  fi
  if [[ -z ${ripe} && -z ${waiting} ]]; then
    echo "新しい版は無い: ${version} が最新 (新しく作った順の ${releases_first} 件の release の中で。見送った版を除く)"
  fi
fi

# 固定した版以下になった見送りの行は、消してよいと出す (落とさない)
for i in "${!skipped_versions[@]}"; do
  if ! newer_than "${skipped_versions[i]}" "${version}"; then
    echo "  ※ 見送りの一覧 (${skipped_label}) の ${skipped_versions[i]} は固定した版 (${version}) 以下なので、消してよい"
  fi
done

if ((changed)); then
  exit 1
fi
if ((broken)); then
  exit 2
fi
if ((pinned_only)); then
  echo "固定した版の asset と SHASUMS256.txt (署名) は変わっていない (--pinned-only: 新しい版は見ていない)。"
  exit 0
fi
echo "固定した版の asset と SHASUMS256.txt (署名) は変わっておらず、猶予のたった新しい版も無い。"
