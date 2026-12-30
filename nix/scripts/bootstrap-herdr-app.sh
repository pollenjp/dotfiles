#!/usr/bin/env bash
# shellcheck shell=bash
#
# dotfiles の herdr-app のキーと自作の mod を、Linux の herdr-app の home に配る (dotfiles.herdrApp.mods.enable・hub.enable のホストだけ)。
#
# tool: herdrApp (dotfiles.herdrApp.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。~/.local/state/dotfiles/group.json の tools でこの道具が off の
#   ホストでは、setup はこの手順を飛ばす。on でも、配るかは下の herdr-app.json の値で決まる (mods.enable・hub.enable はグループでは on に
#   ならず、ホストのファイルで明示したときだけ true)。
#
# ## 何のために
#
# herdr-app のキー (prefix の Ctrl+K・space とタブの移動など) と自作の mod (prefix の小窓・worktree を消す小窓・ConvTree・MQ サイドバー・
# 要判断トレイ・履歴ナビゲーション・サイドパネルのタブ・ハブの panel・ハブの印) を、Windows と同じ形で Linux の herdr-app でも使う。配るのは、ホストのファイルで明示したホストだけ (herdr-app
# を手で使う desktop。ヘッドレスのサーバーには配らない)。中身は Windows と同じ dotfiles の win/herdr-app/ を読む (Linux の置き場は作らない)。
#
# ## 何を読むか
#
#   ~/.local/state/dotfiles/herdr-app.json      home-manager が置く値 ({"hub":<bool>,"mods":<bool>,"version":1}。home/modules/herdr-app.nix)。
#                                               無ければ (herdr-app を入れない世代・この値を置く前の世代) 何もしない
#   <dotfiles>/win/herdr-app/keys.json          dotfiles が持つキー (herdr-app の keys.json と同じ形)
#   <dotfiles>/win/herdr-app/keys.defaults.json herdr-app の既定の値のうち、dotfiles が上書きしてよいもの
#   <dotfiles>/win/herdr-app/mods/<名前>/        自作の mod (pjp-spaces はハブの mod)
#
# herdr-app の home は HERDR_APP_HOME (空でなければ) → $XDG_CONFIG_HOME/herdr-app (絶対パスのときだけ) → ~/.config/herdr-app の順 (ハブの
# 道具 pjp の pjp_core::herdr::app_home と同じ)。
#
# ## 何をするか
#
# Windows の runner の 3 手順と同じ決まりで、この順に流す (win/README.md の「herdr-app の mod」「herdr-app の印 (pjp-spaces)」「herdr-app の
# キー」。ずれは win-runner の CI が、同じ中身でこの script と突き合わせて見る)。
#
#   mod (mods が true)   runner の herdr-app-mods。mods/ の下のディレクトリ 1 つが mod 1 つ (pjp-spaces を除く)。中のファイルを home の
#                        mods/<名前>/ の同じパスへ、記録つきのコピーで置く: 無い → コピー・同じ → 記録だけ (手で置いた同じ中身も引き取る)・
#                        記録どおり → 上書き・ほか → 衝突で飛ばす (--force で上書き)。mod.json を先に置く。herdr-app が mod のフォルダに書く
#                        gpui-kit.d.ts・jsconfig.json と、名前が . で始まるものは、どの深さでも配らず置き先のものにも触らない。置き先の mod の
#                        フォルダがリンクなら、その mod に触らない。repo から消えたファイルは、中身が記録どおりなら消す
#   ハブ (hub が true)   runner の herdr-app-pjp-spaces。pjp-spaces を同じ形で置き、同梱の layouts/main.json の spaces を指す block を
#                        pjp-spaces に替え、pjp-sidebar-tabs が置けていれば sidebar-lists をタブの stack に (pjp-convo-tree も置けていれば
#                        一番左に ConvTree のタブ、pjp-mq-sidebar も置けていればその右に MQ のタブ、pjp-attention-tray も置けていれば sidebar-lists 直下に
#                        要判断トレイ sidebar-attention を初期 hidden: true で)、さらに pjp-nav-history が置けていれば work-bottom (無ければ work 末尾に 0px) に
#                        履歴ナビゲーション nav-history を足した layouts/pjp-main.json を持つ。無ければ、表示が main のときだけ herdr-app do layout.clone
#                        で main を写し (開いている窓の表示が pjp-main に替わる)、差し替えて書く。前に作って今は無い (逃げ道のキーで退けた・
#                        手で外した) なら作り直さない。main が変わったら書き直し、手で直したものは衝突で残す (--force で上書き)
#   キー (mods が true)  runner の herdr-app-keys。home の keys.json に dotfiles のキーを書き足す (ほかのキー・section と順は残す)。同じ
#                        値は記録だけ、記録どおり・keys.defaults.json の既定の値なら書き換え、ほかは衝突で残す (--force で上書き)。repo から
#                        消したキーは、今の値が記録どおりなら外す (keys.defaults.json に値があれば、その値へ戻す)。keys.json が無ければ
#                        作らない (herdr-app を一度起こしてから)。書く前の中身を控えに写す
#
# 記録は ~/.local/state/dotfiles/ の herdr-app-mods.deployed.json・herdr-app-pjp-spaces.deployed.json・herdr-app-keys.applied.json
# (Windows の runner と同じ名前と形)。keys.json の控えは ~/.local/state/dotfiles/herdr-app-keys/backup/ (いちばん古いものと、新しい方から
# 10 個)。herdr-app は mod のフォルダ・keys.json・layouts/ を見張っていて、書くとすぐ読み直す。
#
# ## 止まるとき
#
# 配れないもの (keys.json が無い・壊れている・中身の違う mod のファイル・手で直した pjp-main など) は warn で知らせ、ほかの段は続けて
# exit 0 (setup の後ろの手順を止めない)。jq・sha256sum が無いときも warn して exit 0。知らない引数は exit 2。
#
# ## なぜ Nix でやらないのか
#
# mod のフォルダには herdr-app が gpui-kit.d.ts・jsconfig.json を書き、keys.json と layouts/ は herdr-app も書き換えるので、store 上の
# read-only のファイルにできない。mod の image() は herdr-app の home の外を読めないので、store を指す link にもしない。home.activation で
# 書く手も採らない (store 管理でないファイルを switch が作ると「Nix 管理か否か」の線が曖昧になる。bootstrap-ntn.sh と同じ理由)。
#
# Windows の herdr-app には、同じ決まりを Windows の runner の herdr-app-mods・herdr-app-pjp-spaces・herdr-app-keys
# (win/runner/src/steps/herdr_app_{mods,pjp_spaces,keys}.rs) が置く。ここを直したら、そちらも同じに直す。

set -eu -o pipefail
shopt -s nullglob

# glob と sort の並びを C ロケールの順に揃える (runner の名前の順と同じ)
export LC_ALL=C

usage() {
  cat <<'EOS'
dotfiles の herdr-app のキーと自作の mod を、Linux の herdr-app の home に配る。

使い方:
  bootstrap-herdr-app.sh             配る (~/.local/state/dotfiles/herdr-app.json の mods・hub に従う)
  bootstrap-herdr-app.sh --dry-run   することを出すだけ (書かない・herdr-app に打たない)
  bootstrap-herdr-app.sh --force     衝突 (このマシンで変わった・記録の無い違う中身) も dotfiles の中身で上書きする
  bootstrap-herdr-app.sh -h, --help  これ

配るもの (Windows の runner の herdr-app-mods・herdr-app-pjp-spaces・herdr-app-keys と同じ決まり):
  mods が true  win/herdr-app/mods/ の自作の mod (pjp-spaces を除く) と、keys.json への dotfiles のキーの書き足し
  hub が true   ハブの mod pjp-spaces と、同梱の layout main を写した layout pjp-main (初めては表示が pjp-main に替わる)
EOS
}

dry_run=0
force=0
force_json=false
for arg in "$@"; do
  case ${arg} in
    --dry-run) dry_run=1 ;;
    --force)
      force=1
      force_json=true
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      echo "不明な引数です: ${arg}" >&2
      usage >&2
      exit 2
      ;;
  esac
done

# 手順を止めない警告を出す。引数は 1 つが 1 行で、2 つ目からは字下げした続きの行になる。
# setup.sh から走るときは、最後の「警告のまとめ」にも同じ行を残す (summary_warn)。
warn() {
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  printf '!! %s\n' "${text//${nl}/${nl}   }" >&2
  summary_warn "$@"
}

# setup.sh の最後の「警告のまとめ」にだけ警告を残す (その場には出さない。引数は warn と同じ)。
summary_warn() {
  [[ -n ${DOTFILES_SETUP_WARNINGS-} ]] || return 0
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  { printf '%s\n' "${text//${nl}/${nl}   }" >>"${DOTFILES_SETUP_WARNINGS}"; } 2>/dev/null || true
}

for tool in jq sha256sum; do
  if ! command -v "${tool}" &>/dev/null; then
    warn "${tool} が見つかりません。herdr-app のキーと mod を配れません。" \
      "先に home-manager switch を実行してください。この手順は飛ばします。"
    exit 0
  fi
done

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
repo_dir=$(dirname "$(dirname "${script_dir}")")
src_dir="${repo_dir}/win/herdr-app"
# 衝突の文に出す、上書きのコマンド
self="${script_dir}/$(basename -- "$0")"

state_dir="${HOME}/.local/state/dotfiles"
state_file="${state_dir}/herdr-app.json"

# 書くもの (mods・hub) を home-manager が置いた値で決める
# dotfiles-ref.LINT.IfChange(herdr-app-state)
if [[ ! -f ${state_file} ]]; then
  echo "${state_file} が無いので、何もしません (herdr-app を入れない世代か、この値を置く前の世代。dotfiles.herdrApp.enable のホストで home-manager switch を流すと置かれます)。"
  exit 0
fi
if ! flags=$(jq -r 'if .version == 1 and (.mods | type) == "boolean" and (.hub | type) == "boolean" then "\(.mods) \(.hub)" else error("form") end' "${state_file}" 2>/dev/null); then
  warn "${state_file} の形が違います (version 1 の mods・hub が無い)。herdr-app のキーと mod は配りません。" \
    "home-manager switch を流し直してから、この手順を流してください。"
  exit 0
fi
read -r want_mods want_hub <<<"${flags}"
# dotfiles-ref.LINT.ThenChange(nix/home/modules/herdr-app.nix:herdr-app-state)
if [[ ${want_mods} != true && ${want_hub} != true ]]; then
  echo "dotfiles の herdr-app のキーと mod は配りません (dotfiles.herdrApp.mods.enable・hub.enable が false。前に配ったものはそのまま)。"
  exit 0
fi

# herdr-app の home (HERDR_APP_HOME → $XDG_CONFIG_HOME/herdr-app → ~/.config/herdr-app) と、そう決めたわけ
if [[ -n ${HERDR_APP_HOME-} ]]; then
  app_home=${HERDR_APP_HOME}
  app_home_why="HERDR_APP_HOME"
elif [[ ${XDG_CONFIG_HOME-} == /* ]]; then
  app_home="${XDG_CONFIG_HOME}/herdr-app"
  app_home_why="XDG_CONFIG_HOME の下"
else
  app_home="${HOME}/.config/herdr-app"
  app_home_why="既定"
fi
while [[ ${app_home} == */ && ${app_home} != / ]]; do
  app_home=${app_home%/}
done
mods_dir="${app_home}/mods"

# 書く一時ファイル (終わったら消す)
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-herdr-app.XXXXXX")
trap 'rm -rf "${work}"' EXIT

echo "dotfiles: ${src_dir}"
echo "herdr-app の home: ${app_home} (${app_home_why})"
if ((dry_run)); then
  echo "[dry-run] 書かずに、することを出します"
fi

# ---- 共通 ----------------------------------------------------------------------------------------------------------------------------

# ファイル $1 の中身の sha256
sha_file() {
  local out
  out=$(sha256sum -- "$1") || return 1
  printf '%s\n' "${out%% *}"
}

# ファイル $1 を $2 へ置く (置き先と同じディレクトリの一時ファイルから mv。親が無ければ作る。置き先があればその権限を写し、無ければ 644)
put_file() {
  local src=$1 dest=$2 tmp
  mkdir -p -- "$(dirname -- "${dest}")" || return 1
  tmp=$(mktemp "${dest}.dotfiles-tmp.XXXXXX") || return 1
  if ! cat -- "${src}" >"${tmp}"; then
    rm -f -- "${tmp}"
    return 1
  fi
  if [[ -e ${dest} ]]; then
    chmod --reference="${dest}" -- "${tmp}" 2>/dev/null || chmod 644 -- "${tmp}"
  else
    chmod 644 -- "${tmp}"
  fi
  if ! mv -f -- "${tmp}" "${dest}"; then
    rm -f -- "${tmp}"
    return 1
  fi
}

# 記録 (置き先のパス → 前に置いた中身の sha256 の JSON の object) を読んで 1 行で出す。無ければ {}。object でなければ return 1
load_rec() {
  if [[ ! -e $1 ]]; then
    echo '{}'
    return 0
  fi
  jq -c 'if type == "object" then . else error("not an object") end' "$1" 2>/dev/null || return 1
}

# 記録 $1 の鍵 $2 の sha256 (無い・文字列でなければ空)
rec_get() {
  jq -r --arg k "$2" '.[$k] // empty | strings' <<<"$1"
}

# 記録 $1 の鍵 $2 を $3 にした記録
rec_set() {
  jq -c --arg k "$2" --arg v "$3" '.[$k] = $v' <<<"$1"
}

# 記録 $1 から鍵 $2 を外した記録
rec_del() {
  jq -c --arg k "$2" 'del(.[$k])' <<<"$1"
}

# 記録 $3 を $1 に書く (読んだときの $2 から変わったか、ファイルが無いのに中身があるときだけ。キーの順に並べて 2 字下げ。runner と同じ形)。
# dry-run では書かない
save_rec() {
  local path=$1 before=$2 after=$3 tmp
  ((dry_run)) && return 0
  if [[ -e ${path} ]]; then
    [[ $(jq -S -c . <<<"${before}") != "$(jq -S -c . <<<"${after}")" ]] || return 0
  else
    [[ $(jq -c 'length' <<<"${after}") != 0 ]] || return 0
  fi
  tmp="${work}/record.json"
  jq -S . <<<"${after}" >"${tmp}"
  if ! put_file "${tmp}" "${path}"; then
    warn "記録を書けない: ${path}"
    t_errors=$((t_errors + 1))
  fi
}

# mod のフォルダ $1 の mod.json の place (書いていなければ空)。読めない・JSON でなければ return 1
read_place() {
  local file="$1/mod.json"
  [[ -f ${file} ]] || return 1
  sed '1s/^\xEF\xBB\xBF//' -- "${file}" | jq -r '.place // empty | strings' 2>/dev/null
}

# 段ごとの数 (締めの行) と、飛ばした数
reset_tally() {
  t_added=0
  t_updated=0
  t_removed=0
  t_same=0
  t_skipped=0
  t_errors=0
}

# 飛ばした (人が見て直すもの)
skip() {
  t_skipped=$((t_skipped + 1))
  warn "飛ばした: $1"
}

# 書けなかった・読めなかった
fail() {
  t_errors=$((t_errors + 1))
  warn "$1"
}

# 締めの行 (追加 n / 更新 n / 削除 n / 同じ n / 飛ばした n。runner と同じ形)。$1 は頭に付ける字
finish_tally() {
  local line="追加 ${t_added} / 更新 ${t_updated} / 削除 ${t_removed} / 同じ ${t_same} / 飛ばした ${t_skipped}"
  if ((t_errors > 0)); then
    line+=" / エラー ${t_errors}"
  fi
  if ((dry_run)); then
    line="[dry-run] ${line}"
  fi
  echo "${1-}${line}"
}

# ---- mod (記録つきのコピー。runner の herdr-app-mods・linker) ---------------------------------------------------------------------------

# 置き先 $2 に、ファイル $1 の中身を記録つきで置く ($3 は出す名前)。記録は cur_rec を読み書きする
copy_one() {
  local src=$1 dest=$2 label=$3 want have recorded why todo done_
  if [[ -L ${dest} ]]; then
    skip "${label} (リンクがある)"
    return 0
  fi
  if [[ -d ${dest} ]]; then
    skip "${label} (ディレクトリがある)"
    return 0
  fi
  if ! want=$(sha_file "${src}"); then
    fail "${label} のコピー元が読めない (${src})"
    return 0
  fi
  recorded=$(rec_get "${cur_rec}" "${dest}")
  todo="コピーする"
  done_="コピーしました"
  if [[ -e ${dest} ]]; then
    if ! have=$(sha_file "${dest}"); then
      fail "${label} の置き先が読めない (${dest})"
      return 0
    fi
    if [[ ${have} == "${want}" ]]; then
      t_same=$((t_same + 1))
      if [[ ${recorded} != "${want}" ]]; then
        cur_rec=$(rec_set "${cur_rec}" "${dest}" "${want}")
      fi
      return 0
    fi
    if [[ ${have} != "${recorded}" ]] && ((! force)); then
      why="置いた記録が無い"
      if [[ -n ${recorded} ]]; then
        why="このマシンで変わった"
      fi
      skip "${label} (中身が違う。${why}。このマシンの中身を残すなら dotfiles の win/herdr-app/mods へ取り込む・上書きするなら ${self} --force)"
      return 0
    fi
    todo="上書きする"
    done_="上書きしました"
  fi
  if ((dry_run)); then
    echo "[dry-run] ${todo}: ${label}"
  elif put_file "${src}" "${dest}"; then
    cur_rec=$(rec_set "${cur_rec}" "${dest}" "${want}")
    echo "${done_}: ${label}"
  else
    fail "${label} を書けない (${dest})"
    return 0
  fi
  if [[ ${todo} == "コピーする" ]]; then
    t_added=$((t_added + 1))
  else
    t_updated=$((t_updated + 1))
  fi
}

# mod のフォルダ $1 の中の、find の条件 ($2…) に当たるものの mod の中のパス (名前の順。herdr-app が書くファイルと . で始まる名前は、
# ファイルもディレクトリも除く)
mod_entries() {
  local dir=$1
  shift
  (cd -- "${dir}" && find . -mindepth 1 \( -name '.*' -o -name gpui-kit.d.ts -o -name jsconfig.json \) -prune -o "$@" -print) \
    | sed 's|^\./||' | sort
}

# repo の mod $1 (フォルダ) を mods_dir/$2/ へ置き、置くファイルを keep (1 行 1 つの mods/ からのパス) に足す。置き先の mod のフォルダが
# リンクなら触らない。mod.json を先に置く (herdr-app は初めて見た mod を、mod.json の place に従って表示中の layout へ差し込む)
copy_mod() {
  local src=$1 name=$2 files odd rel
  if ! odd=$(mod_entries "${src}" ! -type f ! -type d); then
    fail "mods/${name} を読めない (${src})"
    return 0
  fi
  while IFS= read -r rel; do
    [[ -n ${rel} ]] || continue
    skip "mods/${name}/${rel} (ファイルでもディレクトリでもない)"
  done <<<"${odd}"
  if [[ -L ${mods_dir}/${name} ]]; then
    skip "mods/${name} (置き先がリンク。手でつないだ場所なので、この mod には触らない)"
    return 0
  fi
  if ! files=$(mod_entries "${src}" -type f); then
    fail "mods/${name} を読めない (${src})"
    return 0
  fi
  if grep -qx 'mod.json' <<<"${files}"; then
    files=$(printf 'mod.json\n%s\n' "$(grep -vx 'mod.json' <<<"${files}" || true)")
  fi
  while IFS= read -r rel; do
    [[ -n ${rel} ]] || continue
    keep+="${name}/${rel}"$'\n'
    copy_one "${src}/${rel}" "${mods_dir}/${name}/${rel}" "mods/${name}/${rel}"
  done <<<"${files}"
}

# 記録にあって今は置かないもの (repo から消えたファイル・mod) を消す。中身が記録どおりでなければ残して知らせる (記録からは外す)。
# mods_dir の外の記録 (前の home・layout) と、$1… の mod (ほかの段が置くもの) の記録は、そのまま残す
prune_mods() {
  local keys key rel head recorded have
  keys=$(jq -r 'keys[]' <<<"${cur_rec}")
  while IFS= read -r key; do
    [[ -n ${key} ]] || continue
    [[ ${key} == "${mods_dir}/"* ]] || continue
    rel=${key#"${mods_dir}/"}
    head=${rel%%/*}
    if [[ " $* " == *" ${head} "* ]]; then
      continue
    fi
    if grep -Fqx -- "${rel}" <<<"${keep}"; then
      continue
    fi
    if [[ -L ${mods_dir}/${head} ]]; then
      continue
    fi
    if [[ ! -e ${key} || -L ${key} ]]; then
      cur_rec=$(rec_del "${cur_rec}" "${key}")
      continue
    fi
    recorded=$(rec_get "${cur_rec}" "${key}")
    if ! have=$(sha_file "${key}"); then
      fail "mods/${rel} が読めない"
      continue
    fi
    if [[ ${have} == "${recorded}" ]]; then
      if ((dry_run)); then
        echo "[dry-run] 消す: mods/${rel}"
      elif rm -f -- "${key}"; then
        cur_rec=$(rec_del "${cur_rec}" "${key}")
        echo "消しました: mods/${rel} (repo から消えた)"
      else
        fail "mods/${rel} を消せない"
        continue
      fi
      t_removed=$((t_removed + 1))
    else
      skip "mods/${rel} (repo から消えたが、このマシンで変わっているので消さない。要らなければ手で消す)"
      cur_rec=$(rec_del "${cur_rec}" "${key}")
    fi
  done <<<"${keys}"
}

step_mods() {
  local rec_path="${state_dir}/herdr-app-mods.deployed.json" before d name
  echo
  echo "==> mod (win/herdr-app/mods/ を ${mods_dir}/ へ)"
  if ! cur_rec=$(load_rec "${rec_path}"); then
    warn "${rec_path} が壊れています (JSON の object ではありません)。mod は置きません。" \
      "消してから流し直すと、置き先に既にあるファイルは衝突として扱われます (中身を確かめて、取り込むか --force)。"
    return 0
  fi
  before=${cur_rec}
  # repo の mod の置き場が無い (clone が壊れている) なら、置いたものを片付けない (runner は空の並びとして片付けを流すが、ここは止める)
  if [[ ! -d ${src_dir}/mods ]]; then
    warn "dotfiles の clone に mod の置き場が無い (${src_dir}/mods) → clone の branch と中身を確かめる (git status)。置いた mod には触らない"
    return 0
  fi
  reset_tally
  keep=""
  for d in "${src_dir}/mods"/*/; do
    d=${d%/}
    name=${d##*/}
    [[ -L ${d} ]] && continue
    if [[ ${name} == pjp-spaces ]]; then
      echo "mods/pjp-spaces はここでは置かない (ハブの mod。dotfiles.herdrApp.hub.enable のホストに、下のハブの段が置く)"
      continue
    fi
    copy_mod "${d}" "${name}"
  done
  prune_mods pjp-spaces
  save_rec "${rec_path}" "${before}" "${cur_rec}"
  finish_tally "mod: "
}

# ---- ハブの mod pjp-spaces と layout pjp-main (runner の herdr-app-pjp-spaces) -------------------------------------------------------

# layout の形を変える jq の関数 (runner の point_spaces・stack_lists・attach_attention・attach_nav_history・shaped・same・changed_nodes と同じ決まり)
# dotfiles-ref.LINT.IfChange(attention-node-id)
attention_node_id="sidebar-attention"
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/herdr_app_pjp_spaces.rs:attention-node-id, win/herdr-app/mods/pjp-attention-tray/attention.js:attention-node-id, win/herdr-app/mods/pjp-sidebar-tabs/attention.js:attention-node-id)
# dotfiles-ref.LINT.IfChange(nav-history-node-id)
nav_history_node_id="nav-history"
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/herdr_app_pjp_spaces.rs:nav-history-node-id)
# shellcheck disable=SC2016 # jq の $ は jq の変数
jq_layout='
def truthy: . != null and . != false and . != 0 and . != "";
# content が sheet-side の spaces の部分を指すか (props.part が spaces か、無いか null。props.menu が真ならメニューなので数えない)
def side_spaces:
  type == "object" and .mod == "sheet-side"
  and ((.props | if type == "object" then . else {} end) as $p
       | ($p.menu | truthy | not)
         and (if ($p | has("part") | not) or $p.part == null then true
              elif ($p.part | type) == "string" then $p.part == "spaces"
              else false end));
# content の props から part を外す (props が空になる・object でないなら props ごと外す)
def drop_part:
  if has("props") then
    (if (.props | type) == "object" then .props |= del(.part) else . end)
    | if (.props | type) != "object" or (.props | length) == 0 then del(.props) else . end
  else . end;
def spaces_block: type == "object" and (.content | type) == "object" and (.content.mod == "spaces" or (.content | side_spaces));
# spaces を指す block の数
def spaces_count: [.. | select(spaces_block)] | length;
# spaces を指す block を pjp-spaces に替えた木 (0.1.18 までの mod spaces と、0.1.19 からの sheet-side の spaces の部分)
def point_spaces:
  walk(if type == "object" and (.content | type) == "object" then
         if .content.mod == "spaces" then .content.mod = "pjp-spaces"
         elif (.content | side_spaces) then .content |= (.mod = "pjp-spaces" | drop_part)
         else . end
       else . end);
# children をたどって id が $id の node への path (無ければ null)
def node_path($id):
  if type != "object" then null
  elif .id == $id then []
  elif (.children | type) == "array" then
    (first(.children | to_entries[] | .key as $i | (.value | node_path($id)) | select(. != null) | ["children", $i] + .) // null)
  else null end;
# sidebar-lists (spaces と agents を子に持つ column) をタブの stack にした node (替えられなければ null)。$tree なら一番左に ConvTree の子、
# $mq ならその右 ($tree が false なら先頭) に MQ の子
def stacked($tree; $mq):
  if .type != "column" or (.children | type) != "array" then null
  else
    [.children[] | objects | .id | strings] as $ids
    | if (["spaces", "agents"] - $ids | length) > 0 then null
      elif ($tree and ($ids | index("convo")) != null) or ($mq and ($ids | index("mq")) != null) then null
      else
        (first(.children[] | objects | select(.id == "spaces"))) as $sp
        | [(if $tree then ($sp | .id = "convo" | .content = {mod: "pjp-convo-tree"}) else empty end),
           (if $mq then ($sp | .id = "mq" | .content = {mod: "pjp-mq-sidebar"}) else empty end)] as $extra
        | (to_entries | map(select(.key != "active" and .key != "header"))) as $es
        | ($es | map(.key) | index("type")) as $at
        | ($es[0:$at + 1]
           + [{key: "active", value: (if $tree then "convo" else "spaces" end)},
              {key: "header", value: {content: {mod: "pjp-sidebar-tabs", props: {stack: "sidebar-lists"}}, height: 36}}]
           + $es[$at + 1:])
        | from_entries
        | .type = "stack"
        | if ($extra | length) > 0 then .children = $extra + .children else . end
      end
  end;
def stack_lists($tree; $mq):
  node_path("sidebar-lists") as $p
  | if $p == null then {ok: false, v: .}
    else (getpath($p) | stacked($tree; $mq)) as $n
      | if $n == null then {ok: false, v: .} else {ok: true, v: setpath($p; $n)} end
    end;
# sidebar (sidebar-lists を子に持つ column) の sidebar-lists 直下に要判断トレイ (sidebar-attention) を挿入した node (替えられなければ null)
def with_attention($att_id):
  if .type != "column" or (.children | type) != "array" then null
  else
    [.children[] | objects | .id | strings] as $ids
    | if ($ids | index($att_id)) != null then null
      else
        ($ids | index("sidebar-lists")) as $pos
        | if $pos == null then null
          else
            .children = (.children[0:$pos + 1]
              + [{id: $att_id, type: "block", size: {px: 68}, hidden: true, content: {mod: "pjp-attention-tray"}}]
              + .children[$pos + 1:])
          end
      end
  end;
def attach_attention($att_id):
  node_path("sidebar") as $p
  | if $p == null then {ok: false, v: .}
    else (getpath($p) | with_attention($att_id)) as $n
      | if $n == null then {ok: false, v: .} else {ok: true, v: setpath($p; $n)} end
    end;
# work-bottom (既存 8px 空行の row/column) の子、または旧版 main の work (column) 末尾 (size: {px: 0}) に
# 履歴ナビゲーション mod (nav-history) を挿入する (既に nav-history がある・work-bottom/work が無い・型が違うなら ok: false)
def attach_nav_history($nav_id):
  if node_path($nav_id) != null then {ok: false, v: .}
  else
    node_path("work-bottom") as $wb
    | if $wb != null then
        (getpath($wb)) as $n
        | if ($n.type == "row" or $n.type == "column") and ($n.children | type) == "array" then
            {ok: true, v: setpath($wb; $n | .children += [{id: $nav_id, type: "block", content: {mod: "pjp-nav-history"}}])}
          else {ok: false, v: .} end
      else
        node_path("work") as $w
        | if $w != null then
            (getpath($w)) as $n
            | if $n.type == "column" and ($n.children | type) == "array" then
                {ok: true, v: setpath($w; $n | .children += [{id: $nav_id, type: "block", size: {px: 0}, content: {mod: "pjp-nav-history"}}])}
              else {ok: false, v: .} end
          else {ok: false, v: .} end
      end
  end;
def shaped($tabs; $tree; $mq; $att; $att_id; $nav; $nav_id):
  point_spaces
  | if $tabs then stack_lists($tree; $mq).v | if $att then attach_attention($att_id).v else . end else . end
  | if $nav then attach_nav_history($nav_id).v else . end;
# layout の node (id を持つ object) を、id → children・floating を除いた中身で集める
def nodes:
  if type == "object" then
    (if (.id | type) == "string" then {(.id): with_entries(select(.key != "children" and .key != "floating"))} else {} end)
    + ([to_entries[] | select(.key == "children" or .key == "floating") | .value | nodes] | add // {})
  elif type == "array" then ([.[] | nodes] | add // {})
  else {} end;
def changed_nodes($old; $new):
  ($old | nodes) as $a | ($new | nodes) as $b
  | [($b | keys[]) as $id | select(($a | has($id)) and $a[$id] != $b[$id]) | $id] as $changed
  | [($b | keys[]) as $id | select($a | has($id) | not) | $id] as $added
  | [($a | keys[]) as $id | select($b | has($id) | not) | $id] as $removed
  | [(if ($changed | length) > 0 then "変わった node: \($changed | join("・"))" else empty end),
     (if ($added | length) > 0 then "増えた node: \($added | join("・"))" else empty end),
     (if ($removed | length) > 0 then "消えた node: \($removed | join("・"))" else empty end)]
  | if length == 0 then "node の中身は同じ (書き方だけ)" else join(" / ") end;
# sidebar-lists の header が pjp-sidebar-tabs を指すか・子が指定 mod を指すか
def points_to_tabs: (try (nodes | .["sidebar-lists"].header.content.mod) catch null) == "pjp-sidebar-tabs";
def points_to_child_mod($m):
  node_path("sidebar-lists") as $p
  | if $p == null then false
    else [getpath($p) | (.children | if type == "array" then .[] else empty end) | objects
          | (try .content.mod catch null) | select(. == $m)] | length > 0 end;
def points_to_tree: points_to_child_mod("pjp-convo-tree");
def points_to_mq: points_to_child_mod("pjp-mq-sidebar");
def points_to_attention($att_id): (try (nodes | .[$att_id].content.mod) catch null) == "pjp-attention-tray";
def points_to_nav_history($nav_id): (try (nodes | .[$nav_id].content.mod) catch null) == "pjp-nav-history";
'

# 置いた mod $1 を layout から指してよいか (home に置けていて main.js があり、mod.json の place が none)。指せなければ、わけを出す
mod_unfit() {
  local dir="${mods_dir}/$1" place
  if [[ ! -f ${dir}/main.js ]]; then
    echo "$1 が herdr-app の home に無い (${dir})"
    return 0
  fi
  if ! place=$(read_place "${dir}"); then
    echo "$1 の mod.json が読めない (${dir}/mod.json)"
    return 0
  fi
  if [[ ${place} != none ]]; then
    echo "置いた $1 の mod.json の place が none でない (${place:-書いていない})"
  fi
}

# 表示している layout の名前 (home の shared.json の layout。ファイルかキーが無ければ既定の main)。読めなければ return 1
shown_layout() {
  local file="${app_home}/shared.json"
  if [[ ! -e ${file} ]]; then
    echo main
    return 0
  fi
  sed '1s/^\xEF\xBB\xBF//' -- "${file}" \
    | jq -r 'if .layout == null then "main" elif (.layout | type) == "string" then .layout else error("not a string") end' 2>/dev/null
}

# 差し替えの中身 (行に出す)
shape_label() {
  local base
  if [[ $1 == true && $2 == true && $3 == true ]]; then
    base="spaces → pjp-spaces・sidebar-lists → pjp-sidebar-tabs のタブ (左から pjp-convo-tree の ConvTree・pjp-mq-sidebar の MQ)"
  elif [[ $1 == true && $2 == true ]]; then
    base="spaces → pjp-spaces・sidebar-lists → pjp-sidebar-tabs のタブ (一番左に pjp-convo-tree の ConvTree)"
  elif [[ $1 == true && $3 == true ]]; then
    base="spaces → pjp-spaces・sidebar-lists → pjp-sidebar-tabs のタブ (一番左に pjp-mq-sidebar の MQ)"
  elif [[ $1 == true ]]; then
    base="spaces → pjp-spaces・sidebar-lists → pjp-sidebar-tabs のタブ"
  else
    base="spaces → pjp-spaces"
  fi
  if [[ $1 == true && ${4:-false} == true ]]; then
    base="${base}・${attention_node_id} (pjp-attention-tray)"
  fi
  if [[ ${5:-false} == true ]]; then
    base="${base}・${nav_history_node_id} (pjp-nav-history)"
  fi
  echo "${base}"
}

# herdr-app が clone で書いた layout を読む (JSON として読めるまで、10 秒まで待つ)
wait_for_layout() {
  local i
  for ((i = 0; i < 100; i++)); do
    if [[ -f $1 ]] && jq -e 'type == "object"' "$1" &>/dev/null; then
      return 0
    fi
    sleep 0.1
  done
  return 1
}

# layout が無いとき (初めて): 表示が main なら herdr-app do layout.clone で main を写して表示を pjp-main に替え、差し替えて書く
create_layout() {
  local dest=$1 wanted_file=$2 shape=$3 mod_ok=$4 shown effect out rc desired_file
  if ! shown=$(shown_layout); then
    warn "表示している layout が分からない (${app_home}/shared.json が読めない) ので、layouts/pjp-main.json は作らない"
    return 0
  fi
  if [[ ${shown} != main ]]; then
    echo "表示している layout が ${shown} (main でない) ので、layouts/pjp-main.json は作らない (pjp-main は main を写して作り、写すと表示が替わる) → 使うなら main に戻して (ctrl-shift-l か herdr-app do layout.switch --name main) から ${self}"
    return 0
  fi
  if ! command -v herdr-app &>/dev/null; then
    warn "herdr-app が PATH に無い → home-manager switch で herdr-app を入れてから、layouts/pjp-main.json を作る (${self})"
    return 0
  fi
  if ((dry_run)); then
    echo "[dry-run] 作る: layouts/pjp-main.json (herdr-app do layout.clone で main を写して表示を pjp-main に替え、差し替える: ${shape})"
    return 0
  fi
  if [[ ${mod_ok} != true || ! -f ${mods_dir}/pjp-spaces/main.js ]]; then
    warn "mod pjp-spaces を置けていないので、layouts/pjp-main.json は作らない (上の mod の行を見る)"
    return 0
  fi
  case ${shape} in
    *pjp-convo-tree*pjp-mq-sidebar*) effect="画面の sidebar の spaces が pjp-spaces になり、ConvTree・MQ・Spaces・Agents が上端のタブで切り替わる (ConvTree から始まる)" ;;
    *pjp-convo-tree*) effect="画面の sidebar の spaces が pjp-spaces になり、ConvTree・Spaces・Agents が上端のタブで切り替わる (ConvTree から始まる)" ;;
    *pjp-mq-sidebar*) effect="画面の sidebar の spaces が pjp-spaces になり、MQ・Spaces・Agents が上端のタブで切り替わる (Spaces から始まる)" ;;
    *pjp-sidebar-tabs*) effect="画面の sidebar の spaces が pjp-spaces になり、Spaces と Agents が上端のタブで切り替わる" ;;
    *) effect="画面の sidebar の spaces が pjp-spaces になる" ;;
  esac
  echo "表示する layout を main から pjp-main に替えます (herdr-app do layout.clone。${effect})"
  rc=0
  # herdr-app の CLI はホームで起こす (ハブの道具の pjp_core::herdr::command と同じ。動いていない core を起こしたとき、今のフォルダを渡さない)
  out=$(cd -- "${HOME}" && timeout 60 herdr-app 'do' layout.clone '{"name":"main","as":"pjp-main"}' </dev/null 2>&1) || rc=$?
  if [[ -n ${out} ]]; then
    printf '  %s\n' "${out//$'\n'/$'\n'  }"
  fi
  if ((rc != 0)); then
    warn "herdr-app do layout.clone が落ちた (終了コード ${rc}: ${out//$'\n'/ \/ }) → herdr-app の窓が開いているか確かめて ${self}"
    return 0
  fi
  if ! wait_for_layout "${dest}"; then
    warn "herdr-app do layout.clone の後に layouts/pjp-main.json ができない (表示は pjp-main に替わったかもしれない) → herdr-app status を見てから ${self}"
    return 0
  fi
  desired_file="${work}/pjp-main.json"
  if ! jq --slurpfile w "${wanted_file}" '. as $cur | $w[0] | if ($cur | has("cloned_from")) then .cloned_from = $cur.cloned_from else . end' "${dest}" >"${desired_file}"; then
    warn "layouts/pjp-main.json (herdr-app が clone で書いたもの) が読めない → ${self}"
    return 0
  fi
  if ! put_file "${desired_file}" "${dest}"; then
    fail "layouts/pjp-main.json を書けない。表示は spaces のままの pjp-main に替わった → ${self} で書き直す"
    return 0
  fi
  cur_rec=$(rec_set "${cur_rec}" "${dest}" "$(sha_file "${dest}")")
  echo "作りました: layouts/pjp-main.json (表示を pjp-main に替えた。戻すなら ctrl-shift-l か herdr-app do layout.switch --name main)"
}

# layout があるとき: 今の main に同じ差し替えをした形 (cloned_from は今のファイルのまま) にそろえる。書いたら 0、書かなかったら 1 を
# wrote に、今のファイルが無い mod (タブ・ConvTree・MQ・要判断トレイ・履歴ナビゲーション) を指したままかを
# stuck_tabs・stuck_tree・stuck_mq・stuck_att・stuck_nav に入れる
update_layout() {
  local dest=$1 wanted_file=$2 tabs=$3 tree=$4 mq=$5 att=$6 nav=$7 shape=$8 have want recorded decision desired_file reason why
  wrote=1
  stuck_tabs=false
  stuck_tree=false
  stuck_mq=false
  stuck_att=false
  stuck_nav=false
  if ! have=$(sha_file "${dest}"); then
    fail "layouts/pjp-main.json が読めない"
    return 0
  fi
  recorded=$(rec_get "${cur_rec}" "${dest}")
  desired_file="${work}/pjp-main.json"
  # 今のファイルが JSON として読めれば、cloned_from を写した形と、引き取れるかの見分けを 1 度に出す
  if decision=$(jq -c --argjson tabs "${tabs}" --argjson tree "${tree}" --argjson mq "${mq}" --argjson att "${att}" --arg att_id "${attention_node_id}" --argjson nav "${nav}" --arg nav_id "${nav_history_node_id}" --slurpfile w "${wanted_file}" "${jq_layout}"'
      . as $cur
      | ($w[0] | if ($cur | type) == "object" and ($cur | has("cloned_from")) then .cloned_from = $cur.cloned_from else . end) as $desired
      | {desired: $desired,
         adopt: (($cur | shaped($tabs; $tree; $mq; $att; $att_id; $nav; $nav_id)) == $desired),
         same: ($cur == $desired),
         prior: (($cur | shaped(false; false; false; false; $att_id; false; $nav_id)) == $cur),
         changed: changed_nodes($cur; $desired),
         tabs_pointed: ($cur | points_to_tabs),
         tree_pointed: ($cur | points_to_tree),
         mq_pointed: ($cur | points_to_mq),
         att_pointed: ($cur | points_to_attention($att_id)),
         nav_pointed: ($cur | points_to_nav_history($nav_id))}' "${dest}" 2>/dev/null); then
    jq '.desired' <<<"${decision}" >"${desired_file}"
  else
    decision=""
    jq . "${wanted_file}" >"${desired_file}"
  fi
  want=$(sha_file "${desired_file}")
  if [[ ${have} == "${want}" ]]; then
    if [[ ${recorded} != "${want}" ]]; then
      cur_rec=$(rec_set "${cur_rec}" "${dest}" "${want}")
    fi
    echo "layout pjp-main は今の main と同じ形 (${shape})"
    return 0
  fi
  reason=""
  if [[ -n ${decision} && ${recorded} == "${have}" ]]; then
    # この手順 (か Windows の runner と同じ決まり) が書いたまま: main か差し替え方が変わった
    reason="同梱の main から作り直す。$(jq -r '.changed' <<<"${decision}")"
  elif [[ -n ${decision} && $(jq -r '.adopt' <<<"${decision}") == true ]]; then
    # 差し替えると今の形になる: 人が clone し直した・clone の後で書けなかった・保存し直した
    if [[ $(jq -r '.same' <<<"${decision}") == true ]]; then
      reason="中身は同じで書き方だけが違う (保存し直された) ので、この手順の形に書き直す"
    elif [[ $(jq -r '.prior' <<<"${decision}") == true ]]; then
      reason="前に書いた形 (spaces → pjp-spaces) を引き取り、差し替える (${shape})"
    else
      reason="main の写し (layout.clone) を引き取り、差し替える (${shape})"
    fi
  elif ((force)); then
    reason="--force で上書き (このマシンの中身は残らない)"
  fi
  if [[ -z ${reason} ]]; then
    why="置いた記録が無い"
    if [[ -n ${recorded} ]]; then
      why="このマシンで変わった"
    fi
    warn "layouts/pjp-main.json の中身が違う (${why}) → 残すなら別の名前の layout に写して使い (herdr-app do layout.clone '{\"name\":\"pjp-main\",\"as\":\"<名前>\"}')、main から作り直すなら ${self} --force"
    if [[ -n ${decision} ]]; then
      stuck_tabs=$(jq -r '.tabs_pointed' <<<"${decision}")
      stuck_tree=$(jq -r '.tree_pointed' <<<"${decision}")
      stuck_mq=$(jq -r '.mq_pointed' <<<"${decision}")
      stuck_att=$(jq -r '.att_pointed' <<<"${decision}")
      stuck_nav=$(jq -r '.nav_pointed' <<<"${decision}")
    fi
    return 0
  fi
  if ((dry_run)); then
    echo "[dry-run] 上書きする: layouts/pjp-main.json (${reason})"
    return 0
  fi
  if ! put_file "${desired_file}" "${dest}"; then
    fail "layouts/pjp-main.json を書けない"
    return 0
  fi
  cur_rec=$(rec_set "${cur_rec}" "${dest}" "${want}")
  wrote=0
  echo "上書きしました: layouts/pjp-main.json (${reason})"
}

# layout pjp-main を揃える ($1 は mod を置けたか。置けなければ作らない)
sync_layout() {
  local mod_ok=$1 base="${app_home}/layouts/main.json" dest="${app_home}/layouts/pjp-main.json" tabs_why tree_why mq_why att_why nav_why tabs tree mq att nav
  local wanted_file="${work}/wanted.json" shaped_out count lists_ok att_ok nav_ok shape shown first_line file
  tabs_why=$(mod_unfit pjp-sidebar-tabs)
  tree_why=$(mod_unfit pjp-convo-tree)
  mq_why=$(mod_unfit pjp-mq-sidebar)
  att_why=$(mod_unfit pjp-attention-tray)
  nav_why=$(mod_unfit pjp-nav-history)
  tabs=false
  tree=false
  mq=false
  att=false
  nav=false
  if [[ -z ${tabs_why} ]]; then
    tabs=true
    if [[ -z ${tree_why} ]]; then
      tree=true
    fi
    if [[ -z ${mq_why} ]]; then
      mq=true
    fi
    if [[ -z ${att_why} ]]; then
      att=true
    fi
  fi
  if [[ -z ${nav_why} ]]; then
    nav=true
  fi
  if ! shaped_out=$(jq -c --argjson tabs "${tabs}" --argjson tree "${tree}" --argjson mq "${mq}" --argjson att "${att}" --arg att_id "${attention_node_id}" --argjson nav "${nav}" --arg nav_id "${nav_history_node_id}" "${jq_layout}"'
      spaces_count as $n | point_spaces
      | (if $tabs then
           stack_lists($tree; $mq) as $r
           | if ($r.ok | not) then {lists_ok: false, att_ok: true, v: $r.v}
             elif $att then ($r.v | attach_attention($att_id)) as $a | {lists_ok: true, att_ok: $a.ok, v: $a.v}
             else {lists_ok: true, att_ok: true, v: $r.v} end
         else {lists_ok: true, att_ok: true, v: .} end) as $s
      | if ($s.lists_ok | not) or ($s.att_ok | not) then
          {count: $n, lists_ok: $s.lists_ok, att_ok: $s.att_ok, nav_ok: true, v: $s.v}
        elif $nav then
          ($s.v | attach_nav_history($nav_id)) as $nv
          | {count: $n, lists_ok: true, att_ok: true, nav_ok: $nv.ok, v: $nv.v}
        else
          {count: $n, lists_ok: true, att_ok: true, nav_ok: true, v: $s.v}
        end' "${base}" 2>/dev/null); then
    warn "同梱の layout main が JSON として読めない (${base})"
    return 0
  fi
  count=$(jq -r '.count' <<<"${shaped_out}")
  lists_ok=$(jq -r '.lists_ok' <<<"${shaped_out}")
  att_ok=$(jq -r '.att_ok' <<<"${shaped_out}")
  nav_ok=$(jq -r '.nav_ok' <<<"${shaped_out}")
  if [[ ${count} == 0 ]]; then
    warn "同梱の layout main に spaces を指す block (content.mod が spaces か、sheet-side で props.part が spaces) が無い (herdr-app の形が変わった) → layouts/pjp-main.json は前のまま。差し替える所を決め直す"
    return 0
  fi
  if [[ ${lists_ok} != true ]]; then
    warn "同梱の layout main に sidebar-lists (spaces と agents を縦に並べる column) が無い (herdr-app の形が変わった) → layouts/pjp-main.json は前のまま。タブにする所を決め直す"
    return 0
  fi
  if [[ ${att_ok} != true ]]; then
    warn "同梱の layout main に sidebar (sidebar-lists を子に持つ column) が無い (herdr-app の形が変わった) → layouts/pjp-main.json は前のまま。要判断トレイを置く所を決め直す"
    return 0
  fi
  if [[ ${nav_ok} != true ]]; then
    warn "同梱の layout main に work-bottom (または work の column) が無い (herdr-app の形が変わった) → layouts/pjp-main.json は前のまま。履歴ナビゲーション (${nav_history_node_id}) を置く所を決め直す"
    return 0
  fi
  jq '.v' <<<"${shaped_out}" >"${wanted_file}"
  shape=$(shape_label "${tabs}" "${tree}" "${mq}" "${att}" "${nav}")
  wrote=1
  stuck_tabs=false
  stuck_tree=false
  stuck_mq=false
  stuck_att=false
  stuck_nav=false
  if [[ -e ${dest} ]]; then
    update_layout "${dest}" "${wanted_file}" "${tabs}" "${tree}" "${mq}" "${att}" "${nav}" "${shape}"
  else
    create_layout "${dest}" "${wanted_file}" "${shape}" "${mod_ok}"
    wrote=0
  fi
  if [[ -n ${tabs_why} ]]; then
    if [[ ${stuck_tabs} == true ]]; then
      warn "layouts/pjp-main.json は sidebar-lists の header に今も pjp-sidebar-tabs を指したまま (${tabs_why}。上の行のとおり書かなかった) → pjp-sidebar-tabs を置き直すか、${self} --force で column に戻す"
    else
      warn "sidebar-lists をタブにしない (${tabs_why}。layout から無い mod を header に指すと sidebar が壊れるので column にする) → dotfiles.herdrApp.mods.enable のキーと mod の段が pjp-sidebar-tabs を置けば、次の実行でタブにする"
    fi
  else
    if [[ -n ${tree_why} ]]; then
      if [[ ${stuck_tree} == true ]]; then
        warn "layouts/pjp-main.json は sidebar-lists の子 convo に今も pjp-convo-tree を指したまま (${tree_why}。上の行のとおり書かなかった) → pjp-convo-tree を置き直すか、${self} --force で ConvTree を外す"
      else
        warn "sidebar-lists に ConvTree のタブを足さない (${tree_why}。layout から無い mod を指すと sidebar が壊れる) → mod の段が pjp-convo-tree を置けば、次の実行で一番左に足す"
      fi
    fi
    if [[ -n ${mq_why} ]]; then
      if [[ ${stuck_mq} == true ]]; then
        warn "layouts/pjp-main.json は sidebar-lists の子 mq に今も pjp-mq-sidebar を指したまま (${mq_why}。上の行のとおり書かなかった) → pjp-mq-sidebar を置き直すか、${self} --force で MQ を外す"
      else
        warn "sidebar-lists に MQ のタブを足さない (${mq_why}。layout から無い mod を指すと sidebar が壊れる) → mod の段が pjp-mq-sidebar を置けば、次の実行で足す"
      fi
    fi
    if [[ -n ${att_why} ]]; then
      if [[ ${stuck_att} == true ]]; then
        warn "layouts/pjp-main.json は ${attention_node_id} に今も pjp-attention-tray を指したまま (${att_why}。上の行のとおり書かなかった) → pjp-attention-tray を置き直すか、${self} --force で要判断トレイを外す"
      else
        warn "sidebar に要判断トレイ (${attention_node_id}) を足さない (${att_why}。layout から無い mod を指すと sidebar が壊れる) → mod の段が pjp-attention-tray を置けば、次の実行で足す"
      fi
    fi
  fi
  if [[ -n ${nav_why} ]]; then
    if [[ ${stuck_nav} == true ]]; then
      warn "layouts/pjp-main.json は ${nav_history_node_id} に今も pjp-nav-history を指したまま (${nav_why}。上の行のとおり書かなかった) → pjp-nav-history を置き直すか、${self} --force で履歴ナビゲーションを外す"
    else
      warn "work-bottom に履歴ナビゲーション (${nav_history_node_id}) を足さない (${nav_why}。layout から無い mod を指すと画面が壊れる) → mod の段が pjp-nav-history を置けば、次の実行で足す"
    fi
  fi
  [[ -e ${dest} ]] || return 0
  if shown=$(shown_layout) && [[ ${shown} != pjp-main ]]; then
    echo "表示している layout は ${shown}。pjp-spaces の印を出すなら ctrl-shift-l か herdr-app do layout.switch --name pjp-main"
  fi
  # herdr-app が layout を読めなかった理由のファイル (書いた実行では前の中身のものなので見ない)
  if ((wrote != 0)); then
    for file in "${app_home}/layouts/pjp-main.error" "${app_home}/layout.error"; do
      if [[ ${file} == "${app_home}/layout.error" && ${shown-} != pjp-main ]]; then
        continue
      fi
      [[ -f ${file} ]] || continue
      first_line=$(grep -m 1 -v '^[[:space:]]*$' -- "${file}" || true)
      warn "herdr-app が layout を読めなかった (${file}: ${first_line}) → herdr-app status で見る (herdr-app は前に読めた形のまま動く)"
    done
  fi
}

step_hub() {
  local src="${src_dir}/mods/pjp-spaces" rec_path="${state_dir}/herdr-app-pjp-spaces.deployed.json"
  local dest="${app_home}/layouts/pjp-main.json" before place mod_ok
  echo
  echo "==> ハブの mod pjp-spaces と layout pjp-main (${app_home})"
  if ! cur_rec=$(load_rec "${rec_path}"); then
    warn "${rec_path} が壊れています (JSON の object ではありません)。pjp-spaces と layout pjp-main は置きません。" \
      "消してから流し直すと、置き先に既にあるファイルは衝突として扱われます (中身を確かめて、取り込むか --force)。"
    return 0
  fi
  before=${cur_rec}
  if [[ ! -d ${src} ]]; then
    if [[ ${cur_rec} != '{}' ]]; then
      warn "dotfiles の clone に pjp-spaces が無い (${src})。前に置いた mod と layout pjp-main には触らない (layout が mod を指している) → clone の branch と中身を確かめる (git status)"
    else
      warn "dotfiles の clone に pjp-spaces が無い (${src}) → clone の branch と中身を確かめる (git status)"
    fi
    return 0
  fi
  if [[ -n $(rec_get "${cur_rec}" "${dest}") && ! -e ${dest} ]]; then
    echo "layout pjp-main は前に作ったが、今は無い (逃げ道のキー ctrl-alt-shift-escape が退けた・手で外した) ので、mod も layout も置かない (外したまま。--force でも戻さない) → 戻すなら herdr-app do layout.clone '{\"name\":\"main\",\"as\":\"pjp-main\"}' (表示が pjp-main に替わる) の後で ${self}。逃げ道のキーで退けたなら、layouts/pjp-main.json.reset-<時刻> の名前を pjp-main.json に戻してもよい"
    return 0
  fi
  if [[ ! -f ${src}/main.js ]]; then
    warn "pjp-spaces に main.js が無い (${src}) → 置かない。dotfiles の win/herdr-app/mods/pjp-spaces を確かめる"
    return 0
  fi
  if ! place=$(read_place "${src}"); then
    warn "pjp-spaces の mod.json が読めない (${src}/mod.json) → 置かない"
    return 0
  fi
  if [[ ${place} != none ]]; then
    warn "pjp-spaces の mod.json の place が none でない (${place:-書いていない}) → 置かない (herdr-app は初めて見た mod を、place に従って表示中の layout へ差し込む)。dotfiles の win/herdr-app/mods/pjp-spaces を直す"
    return 0
  fi
  if [[ ! -f ${app_home}/layouts/main.json ]]; then
    warn "同梱の layout main が無い (${app_home}/layouts/main.json。herdr-app をまだ起こしていない) → herdr-app を一度起こしてから ${self} (それまで mod も置かない)"
    return 0
  fi
  reset_tally
  keep=""
  copy_mod "${src}" pjp-spaces
  prune_mods
  mod_ok=false
  if ((t_errors == 0)); then
    mod_ok=true
  fi
  finish_tally "mod pjp-spaces: "
  sync_layout "${mod_ok}"
  save_rec "${rec_path}" "${before}" "${cur_rec}"
}

# ---- キー (runner の herdr-app-keys) ------------------------------------------------------------------------------------------------

# keys.json に dotfiles のキーを入れる jq (runner の merge と同じ決まり)。入力は今の keys.json、$want は repo のキー、$defs は herdr-app の
# 既定の値のうち上書きしてよいもの、$was は記録の、この keys.json に dotfiles が書いたキー。出すのは {doc, next, changes}
# shellcheck disable=SC2016 # jq の $ は jq の変数
jq_keys='
def has_key($o; $k): ($o | type) == "object" and ($o | has($k));
def found($o; $s; $k): if has_key($o; $s) and has_key($o[$s]; $k) then {v: $o[$s][$k]} else null end;
def put($s; $k; $v): .[$s] = ((.[$s] | if type == "object" then . else {} end) | .[$k] = $v);
def take($s; $k): if (.[$s] | type) == "object" then .[$s] |= del(.[$k]) else . end;
. as $cur
| reduce ($want | keys_unsorted[] as $s | $want[$s] | keys_unsorted[] as $k | {s: $s, k: $k, w: .[$k]}) as $e (
    {doc: $cur, next: {}, changes: [], emptied: []};
    $e.s as $s | $e.k as $k | $e.w as $w
    | found(.doc; $s; $k) as $have
    | found($was; $s; $k) as $rec
    | found($defs; $s; $k) as $def
    | (if $have == null then "add"
       elif $have.v == $w then "same"
       elif $rec != null and $rec.v == $have.v then "update"
       elif $def != null and $def.v == $have.v then "replace"
       elif $force then "force"
       else "conflict" end) as $act
    | (if ($act | IN("add", "update", "replace", "force")) then .doc |= put($s; $k; $w) else . end)
    | (if $act != "conflict" then .next[$s][$k] = $w elif $rec != null then .next[$s][$k] = $rec.v else . end)
    | .changes += [{section: $s, key: $k, act: $act, want: $w, have: $have.v, written: ($rec != null), default: $def}])
| reduce ($was | keys[] as $s | $was[$s] | keys[] as $k | {s: $s, k: $k, was: .[$k]}) as $e (.;
    $e.s as $s | $e.k as $k
    | if found($want; $s; $k) != null then .
      else
        found(.doc; $s; $k) as $have
        | if $have == null then .
          elif $have.v == $e.was then
            found($defs; $s; $k) as $def
            | if $def != null then
                .doc |= put($s; $k; $def.v) | .changes += [{section: $s, key: $k, act: "restore", have: $have.v, to: $def.v}]
              else
                .doc |= take($s; $k) | .emptied += [$s] | .changes += [{section: $s, key: $k, act: "remove", have: $have.v}]
              end
          else .changes += [{section: $s, key: $k, act: "kept", have: $have.v, was: $e.was}] end
      end)
| reduce (.emptied | unique[]) as $s (.; if (.doc[$s] | type) == "object" and (.doc[$s] | length) == 0 then .doc |= del(.[$s]) else . end)
| del(.emptied)
'

# 1 行に出す値 (文字列はそのまま、ほかは JSON)
jq_shown='def shown: if type == "string" then . else tojson end;'

# keys.json の前の中身を控えに写す (いちばん古いもの (dotfiles が初めて書く前の中身) と、新しい方から 10 個を残す)。写した先を出す
backup_keys() {
  local target=$1 dir="${state_dir}/herdr-app-keys/backup" now stamp name n=0 olds count i=0 old
  mkdir -p -- "${dir}" || return 1
  now=$(date +%s%N) || return 1
  stamp="$(printf '%012d' "${now:0:${#now}-9}")-${now: -9}"
  name="keys-${stamp}.json"
  while [[ -e ${dir}/${name} ]]; do
    n=$((n + 1))
    name="keys-${stamp}-${n}.json"
  done
  cp -- "${target}" "${dir}/${name}" || return 1
  olds=$(cd -- "${dir}" && find . -maxdepth 1 -type f -name 'keys-*.json' | sed 's|^\./||' | sort) || return 1
  count=$(grep -c . <<<"${olds}" || true)
  if ((count > 11)); then
    while IFS= read -r old; do
      i=$((i + 1))
      if ((i > 1 && i <= count - 10)); then
        rm -f -- "${dir:?}/${old}"
      fi
    done <<<"${olds}"
  fi
  printf '%s\n' "${dir}/${name}"
}

step_keys() {
  local target="${app_home}/keys.json" rec_path="${state_dir}/herdr-app-keys.applied.json" repo_keys="${src_dir}/keys.json"
  local defaults="${src_dir}/keys.defaults.json" want_file="${work}/want.json" defs_file="${work}/defs.json" record files
  local unreadable="" written bad plan doc_file="${work}/keys.json" writes=0 copied first_line line s k act want have to was why
  local next record_out
  echo
  echo "==> キー (win/herdr-app/keys.json を ${target} に書き足す)"
  reset_tally
  # repo のキー (object の object で、action は文字列か object)
  if ! jq -e 'type == "object" and all(.[]; type == "object" and all(.[]; type == "string" or type == "object"))' "${repo_keys}" &>/dev/null; then
    warn "${repo_keys} が読めない・形が違う (section → { キー: action } で、action は文字列か object) → dotfiles の clone を確かめる"
    return 0
  fi
  jq -c . "${repo_keys}" >"${want_file}"
  if [[ -e ${defaults} ]]; then
    if ! jq -e 'type == "object" and all(.[]; type == "object" and all(.[]; type == "string" or type == "object"))' "${defaults}" &>/dev/null; then
      warn "${defaults} が読めない・形が違う → dotfiles の clone を確かめる"
      return 0
    fi
    jq -c . "${defaults}" >"${defs_file}"
  else
    echo '{}' >"${defs_file}"
  fi
  if [[ ! -e ${target} ]]; then
    warn "${target} が無い (herdr-app をまだ起こしていない) → herdr-app を一度起こしてから ${self} (keys.json はキーの全部で、無ければ herdr-app が既定を書く。dotfiles のキーだけのファイルは作らない)"
    return 0
  fi
  if ! jq -e 'type == "object"' "${target}" &>/dev/null; then
    if jq -e . "${target}" &>/dev/null; then
      warn "${target} が object でない (中身が {…} でない) → 手で直す"
    else
      warn "${target} が JSON として壊れている → 手で直す (herdr-app は前に読めたキーで動き、keys.error にわけを書く)"
    fi
    return 0
  fi
  # 記録 ({"version":1,"files":{<keys.json のパス>:{<section>:{<キー>:<action>}}}})。読めなければ無いものとして進め、書くときに直す
  record='{"files":{},"version":1}'
  if [[ -e ${rec_path} ]]; then
    if record=$(jq -c 'if .version == 1 and (.files | type) == "object" and all(.files[]; type == "object" and all(.[]; type == "object")) then . else error("form") end' "${rec_path}" 2>/dev/null); then
      :
    else
      record='{"files":{},"version":1}'
      unreadable="記録が読めない: ${rec_path} (形が違う)。無いものとして進める (repo から消したキーは外せない。今も書くキーはまた記録する)"
      warn "${unreadable}"
    fi
  fi
  written=$(jq -c --arg p "${target}" '.files[$p] // {}' <<<"${record}")
  # 触る section が object でない (null は無いものとして読む) なら、書かない
  bad=$(jq -r --slurpfile w "${want_file}" --argjson was "${written}" \
    '. as $doc | [($w[0] | keys[]), ($was | keys[])] | unique[] | select(. as $s | ($doc | has($s)) and $doc[$s] != null and ($doc[$s] | type) != "object")' "${target}")
  if [[ -n ${bad} ]]; then
    warn "${target} の ${bad//$'\n'/・} が object でない → 手で直す"
    return 0
  fi
  plan=$(jq -c --slurpfile wantf "${want_file}" --slurpfile defsf "${defs_file}" --argjson was "${written}" --argjson force "${force_json}" \
    "\$wantf[0] as \$want | \$defsf[0] as \$defs | ${jq_keys}" "${target}")
  # キーの順を見ずに同じなら書かない
  if [[ $(jq -S -c . "${target}") != "$(jq -S -c '.doc' <<<"${plan}")" ]] && ((! dry_run)); then
    writes=1
  fi
  if ((writes)); then
    if ! copied=$(backup_keys "${target}"); then
      fail "${target} を控えに写せないので書かない"
      return 0
    fi
    echo "前の中身を写しました: ${copied}"
    jq '.doc' <<<"${plan}" >"${doc_file}"
    # 改行の形は前の中身に合わせる (Windows の herdr-app は CRLF で書く。Linux は LF)
    if grep -q $'\r$' -- "${target}"; then
      sed -i 's/$/\r/' -- "${doc_file}"
    fi
    if ! put_file "${doc_file}" "${target}"; then
      fail "${target} を書けない"
      return 0
    fi
    echo "書きました: ${target} (herdr-app はすぐ読み直す。読めたかは、少し後に herdr-app status か ${app_home}/keys.error で見る。手を入れた keys.json は、herdr-app を上げても新しい既定のキーに替わらない。新しい既定のキーは手で足す)"
  fi
  # キーごとの扱いを出す
  while IFS=$'\x1f' read -r act s k want have to was why; do
    [[ -n ${act} ]] || continue
    line="${s} ${k}"
    case ${act} in
      add)
        t_added=$((t_added + 1))
        if ((dry_run)); then echo "[dry-run] 足す: ${line} = ${want}"; else echo "足しました: ${line} = ${want}"; fi
        ;;
      same) t_same=$((t_same + 1)) ;;
      update | replace | force)
        t_updated=$((t_updated + 1))
        case ${act} in
          update) why="前は ${have}" ;;
          replace) why="前は herdr-app の既定 ${have}" ;;
          force) why="前は ${have}" ;;
        esac
        if [[ ${act} == force ]]; then
          if ((dry_run)); then echo "[dry-run] 上書きする (--force): ${line} = ${want} (${why})"; else echo "上書きしました (--force): ${line} = ${want} (${why})"; fi
        else
          if ((dry_run)); then echo "[dry-run] 書き換える: ${line} = ${want} (${why})"; else echo "書き換えました: ${line} = ${want} (${why})"; fi
        fi
        ;;
      remove)
        t_removed=$((t_removed + 1))
        if ((dry_run)); then echo "[dry-run] 外す: ${line} = ${have} (repo から消えた)"; else echo "外しました: ${line} = ${have} (repo から消えた)"; fi
        ;;
      restore)
        t_removed=$((t_removed + 1))
        if ((dry_run)); then
          echo "[dry-run] 戻す: ${line} = ${to} (repo から消えた。herdr-app の既定に戻す。前は ${have})"
        else
          echo "戻しました: ${line} = ${to} (repo から消えた。herdr-app の既定に戻す。前は ${have})"
        fi
        ;;
      conflict)
        skip "${line} (keys.json は ${have}、dotfiles は ${want}。${why} → 残すなら dotfiles の win/herdr-app/keys.json に取り込む。dotfiles の値にするなら ${self} --force)"
        ;;
      kept)
        skip "${line} (repo から消えたが、keys.json の値 ${have} が dotfiles の書いた値 ${was} と違うので外さない。要らなければ手で消す)"
        ;;
    esac
  done < <(jq -r "${jq_shown}"'
      .changes[]
      | [.act, .section, .key, (.want | if . == null then "" else shown end), (.have | if . == null then "" else shown end),
         (.to | if . == null then "" else shown end), (.was | if . == null then "" else shown end),
         (if .act == "conflict" then
            (if .written then "herdr-app の側で書き換えた"
             elif .default != null then "dotfiles が書いた値でも、herdr-app の既定 (keys.defaults.json の \(.default.v | shown)) でもない"
             else "dotfiles が書いた値でない (herdr-app の既定・手で書いた値)" end)
          else "" end)]
      | map(gsub("[\u001f\n\r]"; " ")) | join("\u001f")' <<<"${plan}")
  # 記録: この keys.json の分を書いたキーにする (空なら外す)。読めなかった記録は、書くキーが無くても直す
  next=$(jq -c '.next' <<<"${plan}")
  record_out=$(jq -c --arg p "${target}" --argjson next "${next}" 'if ($next | length) > 0 then .files[$p] = $next else del(.files[$p]) end | .version = 1' <<<"${record}")
  if ((! dry_run)); then
    if [[ $(jq -S -c . <<<"${record}") != "$(jq -S -c . <<<"${record_out}")" || -n ${unreadable} ]] \
      && { [[ -e ${rec_path} ]] || [[ $(jq -c '.files | length' <<<"${record_out}") != 0 ]]; }; then
      jq -S . <<<"${record_out}" >"${work}/keys-record.json"
      if ! put_file "${work}/keys-record.json" "${rec_path}"; then
        fail "記録を書けない: ${rec_path}"
      fi
    fi
  fi
  # 今書いたときの keys.error は前の中身のもの (herdr-app はこれから読み直す) なので、知らせない
  if ((! writes)) && [[ -f ${app_home}/keys.error ]]; then
    first_line=$(grep -m 1 -v '^[[:space:]]*$' -- "${app_home}/keys.error" || true)
    warn "${app_home}/keys.error がある (herdr-app が keys.json を読めず、前に読めたキーで動いている): ${first_line}。herdr-app status でも確かめる"
  fi
  finish_tally "キー: "
}

# ---- 流す ----------------------------------------------------------------------------------------------------------------------------

if [[ ${want_mods} == true ]]; then
  step_mods
fi
if [[ ${want_hub} == true ]]; then
  step_hub
fi
if [[ ${want_mods} == true ]]; then
  step_keys
fi
