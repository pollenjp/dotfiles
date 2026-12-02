#!/usr/bin/env bash
# shellcheck shell=bash
#
# 公開の skill の文書が、配り先に写さないディレクトリを相対パスで指していないかを確かめる。
#
#   check-skill-dir-refs.sh [<skills のディレクトリ>]
#
# skill を配るとき (Linux は nix/lib/agent-render.nix・nix/scripts/agent-render.sh、Windows は win/runner の skill_deploy.rs)、
# 配り先に実体で書くのは SKILL.md・references/**・pjp-env.txt だけで、scripts/・assets/・tests/ などは写さない。それらは
# SKILL.md と references/**/*.md の中で `@SKILL_DIR@/…` と書けば、ビルドのときに正本の絶対パスへ置き換わる
# (nix/files/claude/skills/README.md の「skill の追加」)。`assets/panel/` のように相対パスで書くと、配り先には無いので、
# Claude が開こうとして「パスが存在しない」で落ちる。
#
# 見るのは <skills> の直下の skill のディレクトリごとの SKILL.md と references/**/*.md。写さないディレクトリは、その skill の
# 直下のディレクトリのうち references でないもの (pjp-d3js なら scripts と tests)。そのディレクトリの名前で始まる相対パス
# (`scripts/x.sh`・`./scripts/x.sh`) のうち、その skill の中に在るもの (名前の次の 1 段が在る。`*` を含めば glob で当たる)
# を見つけたら落とす。次のものは数えない:
#
#   - 前に / や英数字・@ などが付くもの (repo の root からのパス `nix/files/claude/skills/pjp-d3js/tests/run.sh`・
#     `@SKILL_DIR@/scripts/x.sh`・`$dir/assets`・`../scripts/x`)
#   - その skill の中に無いもの (利用者のプロジェクトの `assets/d3.min.js`・ほかの skill の `assets/hub/…`)
#   - ディレクトリの名前だけのもの (`scripts/ を直したとき`)
#   - skill の直下のファイル (flake.nix・package.json など)。repo で直す手順の中で書くことが多く、形では分けられない
#
# fenced code block の中も見る (@SKILL_DIR@ は fenced code block の中でも置き換わる)。repo の root の .claude/skills/ は
# 配らずに checkout のまま読むので見ない。
#
# 見つけたら「<ファイル>:<行>: <パス> (@SKILL_DIR@/<パス> と書く)」を全部出して exit 1。無ければ見たファイルの数を出して
# exit 0。<skills> が無い・知らない引数は exit 2。<skills> を省けば、この script の隣の nix/files/claude/skills を見る。
# bash と grep だけで動く。CI の lint ジョブが流す。

set -eu -o pipefail

usage() {
  cat <<'EOS'
公開の skill の文書が、配り先に写さないディレクトリを相対パスで指していないかを確かめる。

使い方:
  check-skill-dir-refs.sh [<skills のディレクトリ>]   確かめる (省けば、この script の隣の nix/files/claude/skills)
  check-skill-dir-refs.sh -h, --help                  これ
EOS
}

skills_dir=
for arg in "$@"; do
  case ${arg} in
    -h | --help)
      usage
      exit 0
      ;;
    -*)
      echo "不明な引数です: ${arg}" >&2
      usage >&2
      exit 2
      ;;
    *)
      if [[ -n ${skills_dir} ]]; then
        echo "skills のディレクトリは 1 つだけ渡す: ${arg}" >&2
        exit 2
      fi
      skills_dir=${arg}
      ;;
  esac
done

if [[ -z ${skills_dir} ]]; then
  script_dir=$(
    cd -- "$(dirname -- "$0")" &>/dev/null
    pwd -P
  )
  skills_dir="$(dirname "${script_dir}")/files/claude/skills"
fi
if [[ ! -d ${skills_dir} ]]; then
  echo "skills のディレクトリが無い: ${skills_dir}" >&2
  exit 2
fi

export LC_ALL=C
shopt -s nullglob globstar

found=0
seen=0

# $1: skill のディレクトリ、$2: 相対パス (先頭の ./ は除いたもの)。その skill の中に在れば 0
in_skill() {
  local skill=$1 rel=$2 top first rest
  top=${rel%%/*}
  rest=${rel#*/}
  first=${rest%%/*}
  if [[ -z ${first} ]]; then
    return 1
  fi
  if [[ ${first} == *'*'* ]]; then
    # glob で広げるので ${first} は引用符で囲まない (パスに空白は入らない。上の re の文字の並び)
    # shellcheck disable=SC2206
    local matches=("${skill}/${top}/"${first})
    ((${#matches[@]} > 0))
    return
  fi
  [[ -e "${skill}/${top}/${first}" ]]
}

for skill in "${skills_dir}"/*/; do
  skill=${skill%/}
  [[ -f ${skill}/SKILL.md ]] || continue
  dirs=()
  for d in "${skill}"/*/ "${skill}"/.[!.]*/; do
    d=${d%/}
    d=${d##*/}
    [[ ${d} == references ]] && continue
    dirs+=("${d//./\\.}")
  done
  docs=("${skill}/SKILL.md" "${skill}"/references/**/*.md)
  seen=$((seen + ${#docs[@]}))
  ((${#dirs[@]} > 0)) || continue
  alt=$(
    IFS='|'
    echo "${dirs[*]}"
  )
  re="(^|[^A-Za-z0-9_@./~\$-])(\./)?(${alt})/[A-Za-z0-9_.*/-]*"
  for doc in "${docs[@]}"; do
    while IFS= read -r hit; do
      lineno=${hit%%:*}
      ref=${hit#*:}
      # 頭に付いた区切りの 1 字と ./ を落とし、末尾の . (文の終わり) を落とす
      ref=${ref#"${ref%%[A-Za-z0-9_.]*}"}
      ref=${ref#./}
      while [[ ${ref} == *. ]]; do ref=${ref%.}; done
      if in_skill "${skill}" "${ref}"; then
        echo "${doc}:${lineno}: ${ref} (@SKILL_DIR@/${ref} と書く)"
        found=$((found + 1))
      fi
    done < <(grep -noE "${re}" "${doc}" || true)
  done
done

if ((found > 0)); then
  echo "写さないディレクトリを相対パスで指す所が ${found} 件ある。@SKILL_DIR@/… と書く (nix/files/claude/skills/README.md の「skill の追加」)" >&2
  exit 1
fi
echo "skill の文書 ${seen} 本に、写さないディレクトリを相対パスで指す所は無い"
