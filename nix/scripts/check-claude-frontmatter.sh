#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の skill・agent・command の frontmatter を確かめる。
#
#   check-claude-frontmatter.sh [<nix のパス>]
#
# frontmatter が YAML として読めなくても、Claude Code はエラーを出さない。1 行の値を引用符で包んで 1 回だけ読み直し、それでも
# 読めない形 (素の複数行の値の途中の「: 」など) では frontmatter を空として扱う (skill は読み込まれるが、description の代わり
# に本文の最初の行が一覧に出て、いつ使うものかが Claude に伝わらない)。読み直しは推測で直すものなので、ここでは YAML として
# 読めない形をどれも落とす。読めても、値の途中の --- で frontmatter が閉じる・素の値の「 #」から先がコメントとして消える・
# 重複した key の前の値が捨てられる、といった形では値が黙って変わる。どれも Claude Code は何も言わないので、ここで落とす
# (TKT-289)。
#
# 見るのは <nix>/files/claude/ の下で、nix/home/modules/claude.nix が ~/.claude/ へ配置するもの:
#
#   skills/<名前>/SKILL.md   frontmatter・name がディレクトリ名と同じ・description・metadata (下)
#   agents/**/<名前>.md      frontmatter・name がファイル名と同じ・description・別のサブディレクトリに同じファイル名が無い
#                            (Claude Code はサブディレクトリの下も読む)
#   commands/**/<名前>.md    frontmatter・description (呼び出し名はパスから決まるので、name は見ない)
#
# と、repo の root (<nix> の親) の .claude/skills/<名前>/SKILL.md (配置しない。この repo の session だけが読む skill。無ければ
# 見ない)。skills と同じく、frontmatter・name がディレクトリ名と同じ・description・pjp- で始まる名前と、metadata の拡張の印
# (下) を見る。
#
# agents・commands の symlink は辿って、リンク先の中身を見る。README.md は見ない: skills・agents・commands の直下のものは
# 配置されず、agents のサブディレクトリのものは Claude Code が文書として扱う (name の無いファイル)。commands の
# サブディレクトリの README.md は配置されて command になるので落とす。名前 (skill はディレクトリ名、agent はファイル名、
# command はパスの先頭の要素。commands/ns/foo.md の呼び出し名は /ns:foo) は pjp- で始める (nix/README.md の「命名」)。
#
# frontmatter (1 行目の --- から、次の --- の行まで) は yq (mikefarah/yq) で YAML として読む。frontmatter が無い・中に
# --- がある・YAML として読めない・key: value の並びでない・key が重複する・name と description が文字列でない・
# description が無い (空白だけも。値が key の行の # から先のコメントになって空なら、そう言う)・素の値の description の
# 「 #」から先や # で始まる行がコメントとして消える・name がディレクトリ名 (ファイル名) と違う・小文字ケバブケースでない・
# 名前が pjp- で始まらない・agent のファイル名が別のサブディレクトリのものと同じ、のどれでも落とす。description が
# 1024 文字を超えるものは、注意を出すが落とさない。観点は claude-skills (private) の scripts/lint.sh の frontmatter の
# 検査に揃えてある。片方の観点を変えたら、もう片方も見る。
#
# skill の metadata (Claude Code は中身を読まない、自分の道具のための欄) も見る。pjp-pack は pack の割り当てで (空白で区切って
# 複数の pack を書ける。先頭が主の pack)、bootstrap-claude-skill-overrides.sh が読んで、書いた pack のどれかに入口がある skill
# を一覧で名前だけにする (nix/README.md「skill の一覧を枠に収める」)。metadata が map でない・pjp-pack が文字列でない (列も)・
# 空白だけ・空白で区切った名前のどれかが pack の名前 (下の packs) でない・同じ名前が 2 度ある・bootstrap の読む形
# (「metadata:」の下に字下げした「pjp-pack: <pack> [<pack>…]」の 1 行) でない・YAML の値と、bootstrap が pjp-pack の行から
# 読む値 (下の skill_pack。bootstrap の写し) の名前の並びが違う (素の値の折り返し・引用符の中のエスケープ・tag・anchor)・
# 入口の skill (pjp-pack-<pack>。常駐) に pjp-pack がある、のどれでも落とす。入口が在るかは見ない (入口は claude-skills にある)。
#
# pjp-extends は repo の拡張の印で、repo の .claude/skills/ の skill に書く (依存の更新の skill が、その repo を流すときに
# 見つけて読む。ADR 056)。値は deps だけ。pjp-pack と同じく「metadata:」の下に字下げした「pjp-extends: <値>」の 1 行で書く
# (読む側は yq の無いマシンでも 1 行で読む)。文字列でない・deps でない・その形でない、のどれでも落とす。~/.claude/ へ配る
# skill (<nix>/files/claude/skills/) の pjp-extends と、repo の .claude/skills/ の skill の pjp-pack (pack は ~/.claude/ の
# skill の一覧を枠に収める仕組みで、repo の skill には効かない) も落とす。
#
# pjp-public-export は、private な正本から public な写しを作る skill の印 (pjp render export-public が読み、Linux と Windows の agent-skills の
# 手順は、同じ名前の skill が agent-skills-private にあっても、この印があれば警告を出さない)。値は true か false (引用符で囲まない真偽値) で、
# pjp-pack と同じく「metadata:」の下に字下げした「pjp-public-export: <値>」の 1 行で書く (読む側は yq の無いマシンでも 1 行で読む)。
# 真偽値でない・その形でない・pjp render public-export が YAML の値と違う値に読む、のどれでも落とす。repo の .claude/skills/ の skill には
# 書かない (落とす)。
#
# disable-model-invocation: true の skill を agy にも配る (pjp-targets を省く・agy を含む) なら、description に agy の枝 (<!-- @agent: … agy … -->・
# <!-- @elif-agent: … agy … -->) が要る (agy には自分では呼ばない設定が無いので、名指ししたときだけ使うと書く)。無ければ落とす。
#
# 条件ブロック (<!-- @agent: … -->・<!-- @host: … -->・<!-- @private --> など) は pjp render (nix/scripts/agent-render.sh。pjp-render を
# 起こす) で確かめる: 構文と出る枝の @include は check、展開した後の frontmatter は、対象のエージェントごとに、ホストの値の組み合わせ全部
# (pjp render host-features --all) と公開範囲 (private・public) の全部で展開して、上と同じ決まりで見る。
#
# 落とすものがあれば「<ファイル>: <理由>」を全部出して exit 1。見るものが 1 つも無くても exit 1。<nix>/files/claude が
# 無い・知らない引数・yq が無いときは exit 2。CI の lint ジョブが流す。<nix のパス> を省けば、この script の隣の nix/ を
# 見る。yq (mikefarah/yq) が PATH に無ければ、nix/ の devShell に入り直す (入り直しの nix develop 自体が落ちたときは、
# nix の終了コード (多くは 1) のまま終わる。CI は devShell の中から直に呼ぶ)。

set -eu -o pipefail

usage() {
  cat <<'EOS'
Claude Code の skill・agent・command の frontmatter を確かめる。

使い方:
  check-claude-frontmatter.sh [<nix のパス>]   確かめる (省けば、この script の隣の nix/)
  check-claude-frontmatter.sh -h, --help       これ
EOS
}

nix_dir=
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
      if [[ -n ${nix_dir} ]]; then
        echo "<nix のパス> は 1 つだけです: ${arg}" >&2
        usage >&2
        exit 2
      fi
      nix_dir=${arg}
      ;;
  esac
done

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
flake_dir=$(dirname "${script_dir}")

have() { command -v "$1" &>/dev/null; }

# 同じ yq という名前の python の yq (kislyuk/yq。jq の wrapper) は書き方が違うので、版の出力で見分ける
have_yq_go() {
  local version
  have yq || return 1
  version=$(yq --version 2>&1) || return 1
  [[ ${version} == *mikefarah/yq* ]]
}

if ! have_yq_go; then
  if [[ -z ${CHECK_CLAUDE_FRONTMATTER_REEXEC:-} ]] && have nix; then
    export CHECK_CLAUDE_FRONTMATTER_REEXEC=1
    exec nix develop "${flake_dir}" --command "$0" "$@"
  fi
  echo "!! yq (mikefarah/yq) が要ります。nix があれば nix/ の devShell へ自動で入り直します。" >&2
  exit 2
fi

nix_dir=${nix_dir:-${flake_dir}}
claude_dir=${nix_dir}/files/claude
if [[ ! -d ${claude_dir} ]]; then
  echo "!! 見つかりません: ${claude_dir}" >&2
  exit 2
fi
agent_render=${AGENT_RENDER_SH:-${script_dir}/agent-render.sh}
if [[ ! -f ${agent_render} && -f ${nix_dir}/scripts/agent-render.sh ]]; then
  agent_render=${nix_dir}/scripts/agent-render.sh
fi
if [[ ! -f ${agent_render} ]]; then
  echo "!! 見つかりません: ${agent_render}" >&2
  exit 2
fi
# 条件ブロックを展開する pjp-render (pjp render の exe)。agent-render.sh の探し方で 1 回だけ探し、後は直に起こす (skill ごと・組み合わせ
# ごとに agent-render.sh を通さない)
if ! render_bin=$(bash "${agent_render}" which); then
  echo "!! pjp-render (pjp render) が見つかりません (${agent_render} which)" >&2
  exit 2
fi
# 展開を確かめるホストの値の組み合わせ (--host の字。全部 off の空の字から)
mapfile -t host_combos < <("${render_bin}" host-features --all)
if ((${#host_combos[@]} == 0)); then
  echo "!! pjp render host-features --all が組み合わせを出しませんでした (${render_bin})" >&2
  exit 2
fi
base=$(basename "${nix_dir}")
# repo の root (<nix> の親) と、この repo の session だけが読む skill の置き場所
repo_dir=$(dirname "${nix_dir}")
repo_skills=${repo_dir}/.claude/skills
agents_dir=${nix_dir}/files/agents

render_tmp=$(mktemp -d "${TMPDIR:-/tmp}/check-claude-frontmatter.XXXXXX")
trap 'rm -rf -- "${render_tmp}"' EXIT

problems=()
notes=()

# skill の metadata の pjp-pack に書ける pack の名前。入口の skill (pjp-pack-<pack>) は agent-skills-private (旧 claude-skills) にある (hc の入口 pjp-pack-hc
# だけは、入る skill が全部公開なので、この repo の nix/files/claude/skills/ にある)。pack を足すなら、ここと入口・
# scripts/lint.sh を一緒に直す。名前は入口より先に足してよい (入口の無い pack だけを書いた skill は、bootstrap-claude-skill-overrides.sh が
# 警告して説明つきのまま残す)
packs=(diagram video notion machine repo browser lang docs hc)
# repo の skill の metadata の pjp-extends (拡張の印) に書ける値。読む側と一緒に足す (ADR 056)
extends=(deps)
# skill の metadata の pjp-targets に書けるエージェント名 (省略時は全対象)
valid_targets=(claude agy codex)

# $1: ファイルかディレクトリ。<nix> の下は nix/ から、repo の .claude/ の下は repo の root から書いた名前を出す (CI の出力を
# 短くする)
label_of() {
  case $1 in
    "${nix_dir}"/*) printf '%s\n' "${base}/${1#"${nix_dir}/"}" ;;
    *) printf '%s\n' "${1#"${repo_dir}/"}" ;;
  esac
}

# $1 の 1 行目の --- から次の --- の行までの中身を出す。frontmatter が無ければ (1 行目が --- でない・閉じていない) 1 を返す
frontmatter() {
  awk '
    NR == 1 { if ($0 != "---") { exit 1 }; next }
    /^---[[:space:]]*$/ { found = 1; exit 0 }
    { print }
    END { if (!found) { exit 1 } }
  ' "$1"
}

# $1 から frontmatter を取り出せなかったわけを出す。見た目では 1 行目が --- なのに取り出せない形 (Claude Code は BOM を外し、
# 1 行目の --- の後ろの空白と CRLF も受けて読む) は、そう言う (言わないと、どこを直すのか分からない)。1 行目のわけが重なれば
# 全部言う (Windows のエディタは BOM と CRLF を一緒に付けることがある)。--- の後ろが空白でなく文字なら、空白のせいにしない。
# 閉じる --- の行が無いことは、1 行目のわけが無いときだけ言う
why_no_frontmatter() {
  local first='' joined='' reason
  local reasons=()
  IFS= read -r first <"$1" || true
  if [[ ${first} == $'\xef\xbb\xbf'* ]]; then
    reasons+=("先頭に BOM があります。外してください")
    first=${first#$'\xef\xbb\xbf'}
  fi
  if [[ ${first} == *$'\r' ]]; then
    reasons+=("改行が CRLF です。LF にしてください")
    first=${first%$'\r'}
  fi
  if [[ ${first} =~ ^---[[:space:]]+$ ]]; then
    reasons+=("1 行目の --- の後ろに空白があります。外してください")
  elif [[ ${first} != --- ]]; then
    reasons+=("1 行目を --- にし、次の --- の行で閉じてください")
  elif ((${#reasons[@]} == 0)); then
    reasons+=("1 行目の --- を閉じる --- の行がありません")
  fi
  for reason in "${reasons[@]}"; do
    joined+=${joined:+。}${reason}
  done
  printf '%s\n' "${joined}"
}

# frontmatter ($2) に yq の式 ($1) を当てる。
#
# 先頭に --- の 1 行を足し、--header-preprocess を切って渡す。yq は既定で先頭の --- とコメントを読み飛ばすので、そのまま
# ではエラーの行番号がファイルの行とずれる。これで scanner のエラー (mapping values are not allowed など) も parser の
# エラー (did not find expected key など) も、ファイルの行を指す (yq-go 4.54.1 は「at L4.C23」の形で出す。4.53.3 は
# 「line 4, column 23」の形で、parser のエラーは行を 0 から数えて 1 行前を指した)。yq のエラーの文は、そのまま出す。
# alias は explode で解いてから式を当てる (Claude Code は alias を値に解くが、yq は解かないと alias の type を空で返す)。
fm_yq() {
  yq --header-preprocess=false "explode(.) | $1" - <<<$'---\n'"$2"
}

# $1: 名前、$2: その名前を持つファイルかディレクトリ
check_prefix() {
  if [[ $1 != pjp-* ]]; then
    problems+=("$(label_of "$2"): 名前 '$1' は 'pjp-' で始めてください (自作のものと配信物を見分けるため。nix/README.md の「命名」)")
  fi
}

# $1: ファイル、$2: name に期待する値 (空なら name を見ない)、$3: その値の呼び名 (ディレクトリ名・ファイル名)、
# $4: frontmatter が無いときに添える文 (省いてよい)、$5: ラベル上書き (省けば label_of $1)
check_md() {
  local file=$1 want_name=$2 want_what=$3 no_fm_hint=${4:-} label=${5:-}
  local fm dash_line yaml_err root_type dup_keys desc_type desc key_comment dropped desc_range desc_from desc_to
  local hash_line desc_chars name_type fm_name
  if [[ -z ${label} ]]; then
    label=$(label_of "${file}")
  fi

  if ! fm=$(frontmatter "${file}"); then
    problems+=("${label}: YAML frontmatter がありません ($(why_no_frontmatter "${file}"))${no_fm_hint:+。${no_fm_hint}}")
    return 0
  fi

  # Claude Code は frontmatter を /^---\s*\n([\s\S]*?)---\s*\n?/ で取り出す (2.1.304 の本体で確かめた)。値の途中の ---
  # でもそこで閉じ、その先を本文として読む
  dash_line=$(awk 'index($0, "---") { print NR + 1; exit }' <<<"${fm}")
  if [[ -n ${dash_line} ]]; then
    problems+=("${label}: frontmatter の中に --- があります (${dash_line} 行目)。Claude Code はそこで frontmatter が終わったと読みます")
    return 0
  fi

  if ! yaml_err=$(fm_yq '.' "${fm}" 2>&1 >/dev/null); then
    yaml_err=${yaml_err#"Error: bad file '-': "}
    problems+=("${label}: frontmatter を YAML として読めません (${yaml_err//$'\n'/ })。値に「: 」や「 #」を含むなら、>- の block scalar にするか引用符で囲んでください")
    return 0
  fi

  root_type=$(fm_yq 'type' "${fm}")
  case ${root_type} in
    '!!map')
      # yq も Claude Code も、重複した key は黙って後の値を使う
      dup_keys=$(fm_yq 'keys | group_by(.) | map(select(length > 1) | .[0]) | join(", ")' "${fm}")
      if [[ -n ${dup_keys} ]]; then
        problems+=("${label}: frontmatter の key が重複しています (${dup_keys})。後の値だけが使われます")
      fi
      ;;
    '!!null') ;; # 空かコメントだけ。下の description の検査で落ちる
    *)
      problems+=("${label}: frontmatter が key: value の並びになっていません (${root_type})")
      return 0
      ;;
  esac

  desc_type=$(fm_yq '.description | type' "${fm}")
  if [[ ${desc_type} != '!!str' && ${desc_type} != '!!null' ]]; then
    problems+=("${label}: description が文字列ではありません (${desc_type})")
  else
    desc=$(fm_yq '.description // ""' "${fm}")
    # 空白だけも無いのと同じ (Claude Code も trim して読む)
    if [[ -z ${desc//[[:space:]]/} ]]; then
      # 値を # から書くと (description: #dev …)、key の行の # から先がコメントになり、値は空になる。yq はこのコメントを
      # key の line_comment に付けるので、それがあれば「無い」ではなく、そう言う (書いたはずの値が無いと言われても、
      # どこを直すのか分からない)
      key_comment=$(fm_yq '.description | key | line_comment' "${fm}")
      if [[ -n ${key_comment} ]]; then
        problems+=("${label}: description の値が空です。key の行の # から先はコメントとして読まれます。値を書くなら # で始めず (または引用符で囲み)、コメントなら 0 桁目の行に書いてください")
      else
        problems+=("${label}: description がありません。Claude はここを読んで、いつ使うかを決めます")
      fi
    else
      # 素の値 (引用符も block scalar も無い) の「 #」から先は YAML のコメントで、値から黙って消える。1 行の値と、複数行の
      # 最後の行 (yq は値の line_comment に付ける) と、値を key の次の行から書くときの key の行 (key の line_comment に
      # 付ける) で起きる (途中の行なら YAML として読めずに上で落ちる)
      dropped=$(fm_yq '.description | select(style == "") | [(key | line_comment), line_comment] | map(select(. != "")) | join(" ")' "${fm}")
      if [[ -n ${dropped} ]]; then
        problems+=("${label}: description の「 #」から先 (${dropped}) がコメントとして捨てられています。値に含めるなら >- の block scalar にするか引用符で囲んでください")
      fi
      # 行の頭の # (字下げの後) もコメントの始まりで、その行が値から黙って消える。yq はこのコメントを、位置で変わる node
      # (最後の key なら description の key の foot_comment、次の key の手前なら次の key の head_comment、値を key の次の
      # 行から書いたときの値の前なら値の head_comment) に字下げを落として付け、0 桁目のコメントと見分けられない
      # (yq-go 4.53.3)。そこで description の key の行の次から、次の key の行の手前 (最後の key なら frontmatter の
      # 終わり) までを本文で見る (値を key の次の行から書くときの、値の前の行も入る)。0 桁目の # の行は値の外のコメント
      # なので見ない。値の途中の # の行 (後ろにまだ続きの行がある) は、YAML として読めずに上で落ちる (値の前の # の行は、
      # 後ろに値が続いても読める)。
      # 字下げは [ \t] で見る。YAML の空白は半角スペースとタブだけで、[[:space:]] は UTF-8 の locale では全角スペースにも
      # 当たる (全角スペースの後ろの # は値に入る)
      # shellcheck disable=SC2016 # yq の $l はシェルの展開ではない
      desc_range=$(fm_yq '(.description | select(style == "") | key | line) as $l | [$l, ([.[] | key | line | select(. > $l)] | min)] | join(" ")' "${fm}")
      if [[ -n ${desc_range} ]]; then
        read -r desc_from desc_to <<<"${desc_range}"
        # fm の n 行目はファイルの n + 1 行目 (yq の行は、先頭に足した --- の分でファイルの行と同じ)
        hash_line=$(awk -v from="${desc_from}" -v to="${desc_to:-0}" '
          NR + 1 > from && (to == 0 || NR + 1 < to) && /^[ \t]+#/ {
            sub(/^[ \t]+/, ""); print NR + 1 " " $0; exit
          }' <<<"${fm}")
        if [[ -n ${hash_line} ]]; then
          problems+=("${label}: description の # で始まる行 (${hash_line%% *} 行目: ${hash_line#* }) がコメントとして捨てられています。値に含めるなら >- の block scalar にするか引用符で囲み、コメントなら 0 桁目から書いてください")
        fi
      fi
      # 文字で数える (yq の length はバイトを数え、bash の ${#…} も C ロケールではバイトを数える)
      desc_chars=$(fm_yq '.description | split("") | length' "${fm}")
      if ((desc_chars > 1024)); then
        notes+=("${label}: description が長すぎます (${desc_chars} 文字)。起動の判断のノイズになるので、1024 文字までに絞ってください")
      fi
    fi
  fi

  [[ -n ${want_name} ]] || return 0
  name_type=$(fm_yq '.name | type' "${fm}")
  if [[ ${name_type} != '!!str' && ${name_type} != '!!null' ]]; then
    problems+=("${label}: name が文字列ではありません (${name_type})")
    return 0
  fi
  fm_name=$(fm_yq '.name // ""' "${fm}")
  if [[ -z ${fm_name} ]]; then
    problems+=("${label}: name がありません")
  elif [[ ${fm_name} != "${want_name}" ]]; then
    problems+=("${label}: name が '${fm_name}' ですが、${want_what} '${want_name}' と同じにしてください")
  # 範囲 [a-z] はロケールで当たり方が変わりうるので、yq (Go の正規表現) で見る
  elif [[ $(fm_yq '.name | test("^[a-z0-9]+(-[a-z0-9]+)*$")' "${fm}") != true ]]; then
    problems+=("${label}: name '${fm_name}' は小文字ケバブケースにしてください")
  fi
}

# frontmatter ($1) の metadata の $2 (pjp-pack・pjp-extends) が、「metadata:」の下に字下げした「<key>: <値>」の 1 行の形か。
# flow の形 (metadata: {…}) と block scalar (<key>: |) は違う (読む側は yq の無いマシンでも動くよう、この形だけを awk で読む)
one_line_form() {
  [[ $(fm_yq '.metadata | style' "$1") != flow ]] \
    && [[ ! $(fm_yq ".metadata[\"$2\"] | style" "$1") =~ ^(literal|folded)$ ]]
}

# skill_pack <SKILL.md>: bootstrap-claude-skill-overrides.sh の skill_pack の写し (1 字も変えない。bootstrap の test が
# 2 つを比べる)。bootstrap が pjp-pack の行から読む値を 1 行で出す。YAML の値と照らし、bootstrap が違う値に読む書き方
# (素の値の折り返し・引用符の中のエスケープ・tag・anchor など) を落とすのに使う
skill_pack() {
  awk -v q="'" '
    { sub(/\r$/, "") }
    NR == 1 { if ($0 !~ /^---[ \t]*$/) exit; next }
    /^---[ \t]*$/ { exit }
    /^[^ \t#]/ { in_meta = ($0 ~ /^metadata:[ \t]*(#.*)?$/); depth = -1; next }
    !in_meta || /^[ \t]*(#.*)?$/ { next }
    {
      match($0, /^[ \t]*/)
      if (depth < 0) depth = RLENGTH
      if (RLENGTH != depth) next
      v = substr($0, RLENGTH + 1)
      if (v !~ /^pjp-pack:/) next
      sub(/^pjp-pack:[ \t]*/, "", v)
      sub(/[ \t]+#.*$/, "", v)
      sub(/[ \t]+$/, "", v)
      if (v ~ /^".*"$/ || v ~ ("^" q ".*" q "$")) v = substr(v, 2, length(v) - 2)
      print v
      exit
    }
  ' "$1"
}

# repo の .claude/skills/ の skill の metadata の pjp-extends (拡張の印) を見る。$1: ラベル、$2: frontmatter
check_extends() {
  local label=$1 fm=$2 ext_type ext known
  ext_type=$(fm_yq '.metadata["pjp-extends"] | type' "${fm}")
  [[ ${ext_type} != '!!null' ]] || return 0
  if [[ ${ext_type} != '!!str' ]]; then
    problems+=("${label}: metadata の pjp-extends が文字列ではありません (${ext_type})")
    return 0
  fi
  if ! one_line_form "${fm}" pjp-extends; then
    problems+=("${label}: metadata の pjp-extends は「metadata:」の下に字下げして「pjp-extends: <値>」の 1 行で書いてください (読む側はこの形だけを読みます)")
    return 0
  fi
  ext=$(fm_yq '.metadata["pjp-extends"]' "${fm}")
  for known in "${extends[@]}"; do
    if [[ ${ext} == "${known}" ]]; then
      return 0
    fi
  done
  problems+=("${label}: metadata の pjp-extends '${ext}' は知らない値です (${extends[*]} のどれか。依存の更新の拡張なら deps)")
}

# skill の metadata の pjp-targets (対象エージェント) を見る。$1: ファイル、$2: ラベル、$3: frontmatter
check_skill_targets() {
  local file=$1 label=$2 fm=$3 targets_type tval name known found_name
  local names=() read_names=() seen=' ' dups=' ' unknown=''
  targets_type=$(fm_yq '.metadata["pjp-targets"] | type' "${fm}")
  [[ ${targets_type} != '!!null' ]] || return 0
  if [[ ${targets_type} == '!!seq' ]]; then
    problems+=("${label}: metadata の pjp-targets が文字列ではありません (${targets_type})。複数のターゲットは列にせず、空白で区切って 1 行に書いてください (pjp-targets: claude agy)")
    return 0
  fi
  if [[ ${targets_type} != '!!str' ]]; then
    problems+=("${label}: metadata の pjp-targets が文字列ではありません (${targets_type})")
    return 0
  fi
  if ! one_line_form "${fm}" pjp-targets; then
    problems+=("${label}: metadata の pjp-targets は「metadata:」の下に字下げして「pjp-targets: <target> [<target>…]」の 1 行で書いてください (読む側はこの形だけを読みます)")
    return 0
  fi
  tval=$(fm_yq '.metadata["pjp-targets"]' "${fm}")
  read -r -d '' -a names <<<"${tval}" || true
  if ((${#names[@]} == 0)); then
    problems+=("${label}: metadata の pjp-targets が空です。エージェント名 (${valid_targets[*]} のどれか。複数なら空白で区切る) を書くか、pjp-targets の行を消してください")
    return 0
  fi
  for name in "${names[@]}"; do
    if [[ ${seen} == *" ${name} "* ]]; then
      [[ ${dups} == *" ${name} "* ]] || dups+="${name} "
      continue
    fi
    seen+="${name} "
    found_name=0
    for known in "${valid_targets[@]}"; do
      if [[ ${name} == "${known}" ]]; then
        found_name=1
        break
      fi
    done
    if ((found_name == 0)); then
      unknown+=${unknown:+, }"'${name}'"
    fi
  done
  if [[ -n ${unknown} ]]; then
    problems+=("${label}: metadata の pjp-targets に未知のエージェント名があります (${unknown}。${valid_targets[*]} のどれか)")
    return 0
  fi
  dups=${dups# }
  if [[ -n ${dups} ]]; then
    problems+=("${label}: metadata の pjp-targets に同じエージェント名が 2 度あります (${dups% })。1 度だけ書いてください")
    return 0
  fi
  if ! read -r -a read_names <<<"$("${render_bin}" targets "${file}" 2>/dev/null)"; then
    problems+=("${label}: metadata の pjp-targets を pjp render が読めませんでした。「pjp-targets:」の行に、折り返し・エスケープ・tag・anchor を使わずに書いてください")
    return 0
  fi
  if [[ "${names[*]}" != "${read_names[*]}" ]]; then
    problems+=("${label}: metadata の pjp-targets を、pjp render は '${read_names[*]}' と読みます (YAML の値は '${names[*]}')。「pjp-targets:」の行に、折り返し・エスケープ・tag・anchor を使わずに書いてください")
    return 0
  fi
}

# disable-model-invocation: true の skill を agy にも配る (pjp-targets を省く・agy を含む) なら、frontmatter (description) に agy の枝
# (<!-- @agent: … agy … -->・<!-- @elif-agent: … agy … -->) があるかを見る。agy には自分では呼ばない設定が無いので、ユーザーが名指し
# したときだけ使うと description に書いて代わりにする (Codex は pjp-render が agents/openai.yaml を作る)。agent-skills-private の
# scripts/lint.sh の check_dmi_agy と同じ観点。条件ブロックを展開する前の正本を行で読む。$1: ラベル、$2: frontmatter
check_dmi_agy() {
  local label=$1 fm=$2 targets
  grep -qiE '^disable-model-invocation[[:space:]]*:[[:space:]]*["'"'"']?true["'"'"']?[[:space:]]*(#.*)?$' <<<"${fm}" || return 0
  targets=$(fm_yq '.metadata["pjp-targets"] // ""' "${fm}" 2>/dev/null) || targets=""
  if [[ -n ${targets} && " ${targets} " != *" agy "* ]]; then
    return 0
  fi
  if grep -qE '<!--[[:space:]]*@(elif-)?agent:[^>]*[^a-z]agy([^a-z]|$)' <<<"${fm}"; then
    return 0
  fi
  problems+=("${label}: disable-model-invocation: true の skill を agy にも配るなら、description に <!-- @agent: agy --> の枝を置き、ユーザーが名指ししたときだけ使うと書いてください (agy には自分では呼ばない設定が無い)。agy に要らなければ metadata の pjp-targets から agy を外す")
}

# skill の metadata の pjp-public-export (public な写しを作る印) を見る。$1: ファイル、$2: ラベル、$3: frontmatter
check_public_export() {
  local file=$1 label=$2 fm=$3 export_type want got
  export_type=$(fm_yq '.metadata["pjp-public-export"] | type' "${fm}")
  [[ ${export_type} != '!!null' ]] || return 0
  if [[ ${export_type} != '!!bool' ]]; then
    problems+=("${label}: metadata の pjp-public-export は true か false (引用符で囲まない真偽値) で書いてください (${export_type})")
    return 0
  fi
  if ! one_line_form "${fm}" pjp-public-export; then
    problems+=("${label}: metadata の pjp-public-export は「metadata:」の下に字下げして「pjp-public-export: true」の 1 行で書いてください (読む側はこの形だけを読みます)")
    return 0
  fi
  want=$(fm_yq '.metadata["pjp-public-export"]' "${fm}")
  if ! got=$("${render_bin}" public-export "${file}" 2>/dev/null); then
    problems+=("${label}: metadata の pjp-public-export を pjp render が読めませんでした。「pjp-public-export:」の行に true か false だけを書いてください")
    return 0
  fi
  if [[ ${got} != "${want}" ]]; then
    problems+=("${label}: metadata の pjp-public-export を、pjp render は '${got}' と読みます (YAML の値は '${want}')。「pjp-public-export:」の行に true か false だけを書いてください")
  fi
}

# $1: ファイル。条件ブロック (<!-- @agent: ... -->・<!-- @host: ... -->・<!-- @private --> 等) の構文・出る枝の @include・展開した後の
# frontmatter を pjp render check (全部の組み合わせ) で確かめる。問題が無ければ 0
check_directives() {
  local file=$1 err_out
  if ! err_out=$("${render_bin}" check "${file}" 2>&1 >/dev/null); then
    problems+=("$(label_of "${file}"): 条件ブロック構文エラー (${err_out//$'\n'/ })")
    return 1
  fi
  return 0
}

# $1: SKILL.md、$2: skill 名。3 agent のうち対象のすべてに、ホストの値の組み合わせ全部 (host_combos) と公開範囲 (private・public) の全部で
# 展開したあと frontmatter が有効か確かめる (<!-- @host: … -->・<!-- @private --> で description を出し分けられる)。同じ frontmatter は
# 1 回だけ見る
check_rendered_skill() {
  local file=$1 skill_name=$2 targets_str ag h vis rendered orig_fm rend_fm n=0
  local target_arr=() seen_fm=()
  targets_str=$("${render_bin}" targets "${file}" 2>/dev/null) || return 0
  read -r -a target_arr <<<"${targets_str}"
  orig_fm=$(frontmatter "${file}" 2>/dev/null || true)
  for ag in "${target_arr[@]}"; do
    for h in "${host_combos[@]}"; do
      for vis in private public; do
        n=$((n + 1))
        rendered="${render_tmp}/${skill_name}.${n}.SKILL.md"
        if ! "${render_bin}" render --agent "${ag}" --skill-dir "/skill/${skill_name}" --host "${h}" --visibility "${vis}" "${file}" >"${rendered}" 2>/dev/null; then
          problems+=("$(label_of "${file}"): ${ag} 向け (host: ${h:-なし}, visibility: ${vis}) の展開に失敗しました")
          continue
        fi
        rend_fm=$(frontmatter "${rendered}" 2>/dev/null || true)
        [[ ${rend_fm} != "${orig_fm}" ]] || continue
        in_list "${rend_fm}" ${seen_fm[@]+"${seen_fm[@]}"} && continue
        seen_fm+=("${rend_fm}")
        check_md "${rendered}" "${skill_name}" "ディレクトリ名" "" "$(label_of "${file}") [${ag}, host: ${h:-なし}, visibility: ${vis}]"
      done
    done
  done
}

# $1 が $2… のどれかと同じか
in_list() {
  local want=$1 x
  shift
  for x in "$@"; do
    [[ ${x} == "${want}" ]] && return 0
  done
  return 1
}

# $1: skill の SKILL.md、$2: skill の名前 (ディレクトリ名)、$3: 置き場所 (home: ~/.claude/ へ配る skill・repo: repo の
# .claude/skills/ の skill)。frontmatter の metadata を見る (先頭の「skill の metadata」)。
# frontmatter が無い・中に --- がある・YAML の map として読めないときは、check_md が落とすので何も言わない
check_skill_metadata() {
  local file=$1 skill_name=$2 where=$3 label fm meta_type pack_type pack known name found_name
  # names・read_names: pjp-pack の名前の並び (YAML の値・bootstrap の読み)、seen・dups: 見た名前・2 度目の名前 (空白で挟んで
  # 並べる)、unknown: pack の名前でないもの
  local names=() read_names=() seen=' ' dups=' ' unknown=''
  label=$(label_of "${file}")
  fm=$(frontmatter "${file}") || return 0
  [[ -z $(awk 'index($0, "---") { print; exit }' <<<"${fm}") ]] || return 0
  [[ $(fm_yq 'type' "${fm}" 2>/dev/null) == '!!map' ]] || return 0

  [[ ${where} == repo ]] || check_dmi_agy "${label}" "${fm}"
  meta_type=$(fm_yq '.metadata | type' "${fm}")
  case ${meta_type} in
    '!!null') return 0 ;; # 無い (空の metadata: も)
    '!!map') ;;
    *)
      problems+=("${label}: metadata は key: value の map にしてください (${meta_type})")
      return 0
      ;;
  esac
  if [[ ${where} == repo ]]; then
    if [[ $(fm_yq '.metadata["pjp-pack"] | type' "${fm}") != '!!null' ]]; then
      problems+=("${label}: repo の .claude/skills/ の skill には metadata の pjp-pack を書かないでください (pack は ~/.claude/ へ配る skill の一覧を枠に収める仕組みです)")
    fi
    if [[ $(fm_yq '.metadata["pjp-targets"] | type' "${fm}") != '!!null' ]]; then
      problems+=("${label}: repo の .claude/skills/ の skill には metadata の pjp-targets を書かないでください")
    fi
    if [[ $(fm_yq '.metadata["pjp-public-export"] | type' "${fm}") != '!!null' ]]; then
      problems+=("${label}: repo の .claude/skills/ の skill には metadata の pjp-public-export を書かないでください (public な写しを作るのは ~/.claude/ へ配る skill です)")
    fi
    check_extends "${label}" "${fm}"
    return 0
  fi
  if [[ $(fm_yq '.metadata["pjp-extends"] | type' "${fm}") != '!!null' ]]; then
    problems+=("${label}: metadata の pjp-extends は repo の拡張の印です。~/.claude/ へ配る skill には書かず、repo の .claude/skills/ の skill に書いてください")
  fi
  check_skill_targets "${file}" "${label}" "${fm}"
  check_public_export "${file}" "${label}" "${fm}"
  pack_type=$(fm_yq '.metadata["pjp-pack"] | type' "${fm}")
  [[ ${pack_type} != '!!null' ]] || return 0
  if [[ ${skill_name} == pjp-pack-* ]]; then
    problems+=("${label}: 入口の skill は常駐なので、metadata の pjp-pack を書かないでください")
    return 0
  fi
  if [[ ${pack_type} == '!!seq' ]]; then
    problems+=("${label}: metadata の pjp-pack が文字列ではありません (${pack_type})。複数の pack は列にせず、空白で区切って 1 行に書いてください (pjp-pack: notion docs)")
    return 0
  fi
  if [[ ${pack_type} != '!!str' ]]; then
    problems+=("${label}: metadata の pjp-pack が文字列ではありません (${pack_type})")
    return 0
  fi
  # bootstrap-claude-skill-overrides.sh は yq の無いマシンでも動くよう、決まった形だけを awk で読む (読めない形の skill は
  # 黙って説明つきのまま残る)。flow の形 (metadata: {pjp-pack: …}) と block scalar (pjp-pack: |) はここで落とす
  if ! one_line_form "${fm}" pjp-pack; then
    problems+=("${label}: metadata の pjp-pack は「metadata:」の下に字下げして「pjp-pack: <pack> [<pack>…]」の 1 行で書いてください (bootstrap-claude-skill-overrides.sh はこの形だけを読みます)")
    return 0
  fi
  pack=$(fm_yq '.metadata["pjp-pack"]' "${fm}")
  # 空白 (改行も) で区切った pack の名前 (先頭が主の pack)
  read -r -d '' -a names <<<"${pack}" || true
  # bootstrap は pjp-pack の行だけを読む (skill_pack)。YAML の値と名前の並びが違えば、検査を通っても bootstrap は別の値に
  # 読む (素の値の折り返しは 1 行目だけ・引用符の中のエスケープや tag・anchor は字のまま)
  read -r -a read_names <<<"$(skill_pack "${file}")"
  if [[ "${names[*]}" != "${read_names[*]}" ]]; then
    problems+=("${label}: metadata の pjp-pack を、bootstrap-claude-skill-overrides.sh は '${read_names[*]}' と読みます (YAML の値は '${names[*]}')。「pjp-pack:」の行に、折り返し・エスケープ・tag・anchor を使わずに書いてください")
    return 0
  fi
  if ((${#names[@]} == 0)); then
    problems+=("${label}: metadata の pjp-pack が空です。pack の名前 (${packs[*]} のどれか。複数なら空白で区切る) を書くか、pjp-pack の行を消してください")
    return 0
  fi
  for name in "${names[@]}"; do
    if [[ ${seen} == *" ${name} "* ]]; then
      [[ ${dups} == *" ${name} "* ]] || dups+="${name} "
      continue
    fi
    seen+="${name} "
    found_name=0
    for known in "${packs[@]}"; do
      if [[ ${name} == "${known}" ]]; then
        found_name=1
        break
      fi
    done
    if ((found_name == 0)); then
      unknown+=${unknown:+, }"'${name}'"
    fi
  done
  if [[ -n ${unknown} ]]; then
    if ((${#names[@]} == 1)); then
      unknown="metadata の pjp-pack ${unknown}"
    else
      unknown="metadata の pjp-pack '${pack}' のうち ${unknown}"
    fi
    problems+=("${label}: ${unknown} は pack の名前ではありません (${packs[*]} のどれか。複数の pack は空白で区切って並べる)。pack を足すなら、この script の packs と claude-skills の入口 (pjp-pack-<pack>) を一緒に足してください")
  fi
  dups=${dups# }
  if [[ -n ${dups} ]]; then
    problems+=("${label}: metadata の pjp-pack に同じ pack が 2 度あります (${dups% })。1 度だけ書いてください")
  fi
}

found=0

# skills: <名前>/SKILL.md。直下には skill のディレクトリ (と README.md) だけを置く
for entry in "${claude_dir}"/skills/*; do
  [[ -e ${entry} ]] || continue
  entry_name=$(basename "${entry}")
  [[ ${entry_name} != README.md ]] || continue
  found=$((found + 1))
  if [[ ! -d ${entry} ]]; then
    problems+=("$(label_of "${entry}"): skills の直下にはディレクトリだけを置いてください")
    continue
  fi
  check_prefix "${entry_name}" "${entry}"
  if [[ ! -f ${entry}/SKILL.md ]]; then
    problems+=("$(label_of "${entry}"): SKILL.md がありません")
    continue
  fi
  before_problems=${#problems[@]}
  check_md "${entry}/SKILL.md" "${entry_name}" "ディレクトリ名"
  check_skill_metadata "${entry}/SKILL.md" "${entry_name}" home
  # 条件ブロックの検査 (pjp render check) は展開した後の frontmatter も見るので、元の frontmatter に直すところがあれば流さない (同じ所を
  # 2 度言わない)。直した後の setup・lint で見る
  if ((${#problems[@]} == before_problems)) && check_directives "${entry}/SKILL.md" \
    && ((${#problems[@]} == before_problems)); then
    check_rendered_skill "${entry}/SKILL.md" "${entry_name}"
  fi
  if [[ -d ${entry}/references ]]; then
    while IFS= read -r ref_md; do
      [[ -n ${ref_md} ]] || continue
      check_directives "${ref_md}" || true
    done < <(find "${entry}/references" -type f -name '*.md' | sort)
  fi
done

# 共通指示コア (nix/files/agents/**/*.md) の条件ブロック構文を確かめる (個数には数えない)
if [[ -d ${agents_dir} ]]; then
  while IFS= read -r ag_md; do
    [[ -n ${ag_md} ]] || continue
    check_directives "${ag_md}" || true
  done < <(find "${agents_dir}" -type f -name '*.md' | sort)
fi

# repo の .claude/skills: <名前>/SKILL.md。配置せず、この repo の session だけが読む skill (repo の拡張など)。無ければ見ない
if [[ -d ${repo_skills} ]]; then
  for entry in "${repo_skills}"/*; do
    [[ -e ${entry} ]] || continue
    entry_name=$(basename "${entry}")
    [[ ${entry_name} != README.md ]] || continue
    found=$((found + 1))
    if [[ ! -d ${entry} ]]; then
      problems+=("$(label_of "${entry}"): .claude/skills の直下にはディレクトリだけを置いてください")
      continue
    fi
    check_prefix "${entry_name}" "${entry}"
    if [[ ! -f ${entry}/SKILL.md ]]; then
      problems+=("$(label_of "${entry}"): SKILL.md がありません")
      continue
    fi
    check_md "${entry}/SKILL.md" "${entry_name}" "ディレクトリ名"
    check_skill_metadata "${entry}/SKILL.md" "${entry_name}" repo
  done
fi

# $1 (agents・commands) の下の *.md を、サブディレクトリの下も含めて 1 行に 1 つずつ出す。symlink は辿って、リンク先の
# 中身を見る (出すのはリンクのパス)
md_files_under() {
  [[ -d $1 ]] || return 0
  find -L "$1" -type f -name '*.md' | sort
}

# agents: **/<名前>.md。Claude Code はサブディレクトリの下も読み、name の無いファイル (frontmatter の無いファイルも) は
# agent の横に置いた文書として扱うので、README.md はどの深さでも見ない。frontmatter の無い agent には、frontmatter を
# 足す前に README.md という名前を勧める。name はファイル名と同じにするので、別のサブディレクトリに同じファイル名を置くと
# name が重なる。Claude Code はどちらか一方しか読まない (どちらを読むかはファイルシステムの読む順で決まる。docs の
# sub-agents) ので、2 つ目で落とす
declare -A agent_paths=()
mapfile -t agent_files < <(md_files_under "${claude_dir}/agents")
for entry in "${agent_files[@]}"; do
  entry_name=$(basename "${entry}" .md)
  [[ ${entry_name} != README ]] || continue
  found=$((found + 1))
  if [[ -n ${agent_paths[${entry_name}]:-} ]]; then
    problems+=("$(label_of "${entry}"): $(label_of "${agent_paths[${entry_name}]}") と同じ名前です。Claude Code はどちらか一方しか読みません")
  else
    agent_paths[${entry_name}]=${entry}
  fi
  check_prefix "${entry_name}" "${entry}"
  check_md "${entry}" "${entry_name}" "ファイル名" "説明の文書なら README.md という名前にしてください"
done

# commands: **/<名前>.md。name は見ず、呼び出し名の頭になるパスの先頭の要素を見る。直下の README.md は配置されないが、
# サブディレクトリの README.md は配置されて command になる
mapfile -t command_files < <(md_files_under "${claude_dir}/commands")
for entry in "${command_files[@]}"; do
  cmd_path=${entry#"${claude_dir}/commands/"}
  [[ ${cmd_path} != README.md ]] || continue
  found=$((found + 1))
  if [[ $(basename "${cmd_path}") == README.md ]]; then
    cmd_path=${cmd_path%.md}
    problems+=("$(label_of "${entry}"): 配置されて command /${cmd_path//\//:} になります。説明なら commands の直下の README.md に書いてください")
    continue
  fi
  cmd_head=${cmd_path%%/*}
  check_prefix "${cmd_head%.md}" "${entry}"
  check_md "${entry}" "" ""
done

if ((found == 0)); then
  echo "!! skill・agent・command が 1 つも見つかりません (${claude_dir} の skills・agents・commands)。" >&2
  exit 1
fi
if ((${#notes[@]} > 0)); then
  echo "!! 落としませんが、見直してください:" >&2
  printf '   %s\n' "${notes[@]}" >&2
fi
if ((${#problems[@]} > 0)); then
  echo "!! frontmatter に直すところがあります:" >&2
  printf '   %s\n' "${problems[@]}" >&2
  echo "   書き方は nix/files/claude/ の skills・agents・commands の README.md にあります。複数行の description は >- の" >&2
  echo "   block scalar で書くと、値に「: 」や「 #」が入っても崩れません。" >&2
  exit 1
fi
echo "skill・agent・command の frontmatter: ${found} 個とも通る"
