#!/usr/bin/env bash
# shellcheck shell=bash
#
# flake.lock の pin を「出てから一定日数が経った revision」に限る。
# npm / pnpm の minimumReleaseAge に相当するものを Nix 側で作るためのもの。
#
# ## なぜ script が要るのか
#
# Nix にはパッケージ単位のバージョン解決が無い。入るものは flake.lock が指す
# nixpkgs ツリー 1 点で決まるので、「新しすぎるパッケージを避ける」は
# 「新しすぎる revision を pin しない」と同義になる。`nix flake update` は常に
# 追跡先の先端を取るため、遅延はこちらで作るしかない。
#
# ## 何を対象にするか
#
# 渡された flake の **root の直下 input すべて**。input ごとに flake.lock から
# 種別を読んで測り方を選ぶ。片方だけ遅らせても、もう片方が先端に張り付く。
#
# - **nixpkgs** (nixpkgs-unstable を追うもの): releases.nixos.org 上のチャンネル
#   公開時刻 (`Last-Modified`)。各公開は Hydra を通った commit なので、master の
#   任意の commit を日付だけで選ぶのとは違い binary cache が揃っている。ここを
#   外すとほぼ全部ソースビルドになるので、公開の一覧から選ぶ形を崩さないこと。
# - **その他の github input** (home-manager など): 追跡先の commit 時刻
#   (GitHub API の `until=`)。これらにはチャンネルが無いので commit 時刻で測る。
# - **follows / github 以外の input**: 対象外。自分の revision を持たないか、
#   持っていても公開という概念が無い (`path:` など)。
#
# `check` の判定だけは flake.lock の `lastModified` を使う。これは **commit 時刻**
# であって公開時刻ではなく、Hydra の遅れ (実測で 1〜2 日) の分だけ古い側に出る。
# つまり判定は公開日数より **緩い**。先端へ飛んだ事故を捕まえるには十分。
#
# ## 猶予の日数と例外 (release-age.nix。ADR 032・037・038)
#
# 日数と、期間付きの例外は設定のファイル release-age.nix に書く (dotfiles では nix/release-age.nix)。
# 設定は flake ごとに次の順で探し、最初に見つかった 1 つだけを読む。どれが効いたかは見出しの行
# (`==> <flake> (下限 N 日。設定 <パス> (<どこから>))`。無ければ「設定なし」) に出す。
#
#   1. `--config FILE` (渡した全部の flake に効く)
#   2. 対象の flake の隣の `release-age.nix` (`<flake>/release-age.nix`)。ほかの repo はここに書く
#      (nix run で呼んでも読む)
#   3. この script の隣の `../release-age.nix` (dotfiles のチェックアウトから叩いたときの dotfiles の
#      設定。隣に設定の無い flake (dotfiles の skill の flake など) は、これを借りる)
#   4. どれも無ければ 7 日で、例外は無い
#
# 日数は `--min-age-days` > `FLAKE_MIN_RELEASE_AGE_DAYS` > 設定 > 7。
#
# 例外の date は 2 つの書き方で、どちらも「その時までの公開を使う」と読む (ADR 038)。
#
#   "YYYY-MM-DD"                 その日 (Asia/Tokyo) の終わり (23:59:59 +09:00) まで
#   "YYYY-MM-DDTHH:MM:SS+09:00"  時差を書いた RFC 3339 の timestamp (時差は Z・+HH:MM・-HH:MM)。その時刻まで
#
# 出力の「公開」(resolve・update) と「commit」は「YYYY-MM-DD HH:MM:SS JST (HH:MM:SS UTC)」で出すので、JST の日付か、
# 時刻に +09:00 を付けたものを、そのまま date に写せる (check が出すのは lock の commit の時刻で、公開の時刻ではない)。
#
# - **全体** (`exceptions.all`): date が猶予より新しければ、nixpkgs (nixpkgs-unstable を追う input。
#   nixpkgs-exceptions を除く) を date までの公開から選ぶ。ほかの github input は猶予のまま。check は
#   date までの pin を通す
# - **一部 (nixpkgs から)** (`exceptions.fromNixpkgs`): input の nixpkgs-exceptions を、
#   項目の最も新しい date までの公開にする。それが nixpkgs (普段の pin) より新しくなければ
#   nixpkgs と同じ rev (取ってくるものを増やさない)。check は、date までの pin と、nixpkgs と
#   同じ rev を通す
# - **一部 (upstream から)** (`exceptions.fromUpstream`): flake.lock に関わらないので
#   ここでは使わない (home の overlay だけ。nix/lib/release-age.nix)
#
# ほかの repo で効くのは、日数と全体の例外。一部の例外 (2 つ) は dotfiles の home の overlay が
# input nixpkgs-exceptions と組んで当てる欄なので、その input の無い flake の設定 (1・2) に書くと
# 止める (何もしないのに、効いているつもりの記録が残るため)。3 を借りる flake では読み飛ばす。
#
# 設定の書き誤りは、どの flake を選ぶ・確かめるより前に、全部の flake の設定を確かめて、まとめて
# 出して止める: 知らない欄・欄の型・無い欄・空の reason・2 つの書き方のどちらでもない date・時差の無い
# timestamp・時刻や時差の誤り・暦に無い date・今日 (Asia/Tokyo) より先の日付と今より先の timestamp
# (打ち間違いで、その時まで猶予が外れたまま先端を取り続け、check も通ってしまうため)。package の名前が
# nixpkgs にあるかなど、home にかかわる確かめは home の評価 (nix/lib/release-age.nix) がする。
#
# 例外がもう何もしていないか (消し時) は、home の評価 (nix/lib/release-age.nix) が
# 警告に出す。ここは全体の例外の状態 (効いている・何もしない) を表示するだけ (check は何も
# しないものだけ。home の評価の無いほかの repo では、これが消し時の知らせになる)。
#
# ## 使い方
#
#   flake-lock-age.sh resolve [<flake ディレクトリ>...]  選ぶ revision を出すだけ
#   flake-lock-age.sh update  [<flake ディレクトリ>...]  flake.lock をその revision へ更新
#   flake-lock-age.sh check   [<flake ディレクトリ>...]  今の flake.lock を検査 (CI 用)
#
# `update` は lock を書いたあと、その lock で実際に入る閉包のスキャン
# (closure-scan.sh / ADR 006) を自動で差し込む。lock を作る・上げる入口はここ
# しか無いので、「新しい pin を初めて実行する前に必ず照合が挟まる」を、この
# 位置に置くことで作っている。whitelist のある flake ではゲート (新規 findings
# で失敗)、無い flake (初回の lock など) では表示だけ。--no-scan で飛ばせる。
#
# `update` は nix flake update を、flake.nix と flake.lock だけを写した一時ディレクトリで
# (path: で) 打ち、出来た flake.lock を戻す (nix flake update が読むのはこの 2 つだけ)。
# 素のパスで渡すと、git の repo の中では nix が repo 全体 (追跡しているファイル。commit
# していない変更も) を /nix/store へ写してから読み、作業ツリーが変わるたびに写しが増える。
# 相対パスの input (path:./x など) を持つ flake だけは、写した先から辿れないのでその場で打つ。
# 新しく作った lock は、git の作業ツリーの中なら git add --intent-to-add する (nix がその場で
# 作るときと同じ。追跡していない lock は素のパスで読む nix に見えず、先端で作り直される)。
#
# `resolve` / `update` は、`--input <名前>` (くり返せる) でその input だけを選ぶ。
# 例外を足したときに普段の pin を動かさずに済む。ただし lock に無い github の input は、
# --input に無くても一緒に選ぶ (nix flake update は lock に無い input を先端で足すため)。
#
# input の一覧は flake.nix の `inputs` から読み、lock にあればその locked を使う。
# lock に無い input (flake.nix に足したばかり・flake.lock がまだ無い) も先端ではなく
# 決まりどおりに選ぶ。**最初の lock も update で作ること。** 先に
# `nix flake lock` を打つと一度先端へ pin されるので、遅延が最初から外れた lock を
# commit することになる。`check` は「今 pin されているもの」を測るので lock が要る。
#
# ディレクトリを省いたときの既定は、**この script の隣** (`<script>/../flake.nix`)
# があればそこ、無ければカレントディレクトリ。前者は dotfiles のチェックアウトから
# 直接叩く場合、後者は他のリポジトリから nix run で呼ぶ場合を想定している。
#
#   nix run 'github:pollenjp/dotfiles?dir=nix#flake-lock-age' -- check
#
# 緊急で CVE 修正を先端から入れたいときは、まず例外を考える。それでも全体を先端へ
# 上げるなら --min-age-days 0 で `update` し、`check` の CI が赤くなるのは意図どおり
# として扱う (nix/README.md 「遅延を外す」)。
#
# 今の時刻は FLAKE_LOCK_AGE_NOW (UNIX 秒) で差し替えられる (テスト用)。
#
# ## 依存
#
# bash 3.2 / coreutils / curl / nix。**jq は使わない** (jq は Nix が入れるものな
# ので初回 switch 前には無い)。JSON と設定は nix 自身に読ませる。git は新しく作った
# lock を git の追跡に入れるときだけ使う (無ければ git add を促すだけ)。

set -eu -o pipefail

script_dir=$(
  cd -- "$(dirname "$0")" &>/dev/null
  pwd -P
)

# 追跡しているチャンネル。nixpkgs input の original.ref がこれと違えば止める
# (classify_input が実際に照合する)。
channel=nixpkgs-unstable
channel_url="https://channels.nixos.org/${channel}"
releases_url="https://releases.nixos.org/nixpkgs"
# ListObjectsV2 を直接引く。releases.nixos.org の索引は JS で描画されるので
# HTML からは公開の一覧が辿れない。
bucket_url="https://nix-releases.s3.amazonaws.com"

# 一部 (nixpkgs から) の例外の package を取る nixpkgs の input (nix/flake.nix)。
# 普段の pin は input の nixpkgs。
exceptions_input=nixpkgs-exceptions

# 遡って公開時刻を調べる最大件数。1 件ごとに HEAD が 1 本飛ぶ。
# 公開は 1〜3 日おきなので 40 件で 2〜3 か月分に届く。
max_candidates=40

c_dim=$'\033[2m'
c_red=$'\033[31m'
c_yellow=$'\033[33m'
c_cyan=$'\033[36m'
c_reset=$'\033[0m'
if [[ ! -t 1 ]]; then
  c_dim="" c_red="" c_yellow="" c_cyan="" c_reset=""
fi

note() {
  printf '  %s%s%s\n' "${c_dim}" "$*" "${c_reset}"
}

# 直前の行に対する補足。1 段深く出す。
detail() {
  printf '                %s%s%s\n' "${c_dim}" "$*" "${c_reset}"
}

# 止めない警告を出す。引数は 1 つが 1 行で、2 つ目からは (引数の中の改行の後も) 字下げした
# 続きの行になる。setup.sh の手順 (flake-update) から走るときは、最後の「警告のまとめ」にも
# 同じ行を残す (summary_warn)。
warn() {
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  printf '%s!! %s%s\n' "${c_yellow}" "${text//${nl}/${nl}   }" "${c_reset}" >&2
  summary_warn "$@"
}

# setup.sh の最後の「警告のまとめ」にだけ警告を残す (その場には出さない。引数は warn と同じ)。
# setup.sh が手順ごとに DOTFILES_SETUP_WARNINGS でファイルを渡す。単体で流したときは何もしない。
summary_warn() {
  [[ -n ${DOTFILES_SETUP_WARNINGS-} ]] || return 0
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  { printf '%s\n' "${text//${nl}/${nl}   }" >>"${DOTFILES_SETUP_WARNINGS}"; } 2>/dev/null || true
}

die() {
  printf '%sERROR: %s%s\n' "${c_red}" "$*" "${c_reset}" >&2
  exit 1
}

usage() {
  cat <<'EOS'
使い方: flake-lock-age.sh [オプション] <resolve|update|check> [<flake ディレクトリ>...]

  resolve  遅延を満たす revision を表示するだけ (flake.lock は触らない)
  update   その revision へ flake.lock を更新し、入る閉包をスキャンする
           (whitelist のある flake はゲート、無い flake は表示だけ)
  check    今の flake.lock が下限日数を満たすか検査する (CI 用)

オプション:
  --config FILE     猶予の日数と例外の設定。渡した全部の flake に効く (既定は flake ごとに、
                    その flake の隣の release-age.nix、無ければこの script の隣の
                    ../release-age.nix。どちらも無ければ 7 日で例外なし)
  --min-age-days N  下限日数 (環境変数 FLAKE_MIN_RELEASE_AGE_DAYS より、設定より先に効く)
  --input NAME      resolve / update でその input だけを選ぶ (くり返せる)
  --no-scan         update 後の閉包スキャン (closure-scan) を飛ばす
  -h, --help        この使い方を出す

ディレクトリを省くと、この script の隣 (<script>/../flake.nix) があればそこ、
無ければカレントディレクトリを対象にする。複数渡せば順に処理する (設定も flake ごとに探す)。

update は flake.nix と flake.lock だけを一時ディレクトリへ写して nix flake update し、
flake.lock を戻す (git の repo の中の flake でも、repo を /nix/store へ写さない)。
相対パスの input (path:./x など) を持つ flake だけは、その場で update する。

ほかの repo の猶予と例外は、flake.nix の隣の release-age.nix に書く (nix run で呼んでも
読む。書けるのは minimumReleaseAgeDays と exceptions.all)。

flake.lock がまだ無い flake・lock に無い input でも resolve / update は通る
(最初の lock も update で作る)。先に nix flake lock を打つと一度先端へ pin
されるので使わないこと。
EOS
}

##########
# 引数   #
##########

cmd=""
flake_dirs=()
no_scan=0
cli_config=""
cli_days=""
only_inputs=()

while [[ $# -gt 0 ]]; do
  case $1 in
    --config)
      [[ $# -ge 2 ]] || die '--config には設定のファイルが要ります。'
      cli_config=$2
      shift 2
      ;;
    --config=*)
      cli_config=${1#*=}
      shift
      ;;
    --min-age-days)
      [[ $# -ge 2 ]] || die '--min-age-days には日数が要ります。'
      cli_days=$2
      shift 2
      ;;
    --min-age-days=*)
      cli_days=${1#*=}
      shift
      ;;
    --input)
      [[ $# -ge 2 ]] || die '--input には input の名前が要ります。'
      only_inputs+=("$2")
      shift 2
      ;;
    --input=*)
      only_inputs+=("${1#*=}")
      shift
      ;;
    --no-scan)
      no_scan=1
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    resolve | update | check)
      [[ -z ${cmd} ]] || die "動作は 1 つだけ指定すること (${cmd} と $1 が指定されました)。"
      cmd=$1
      shift
      ;;
    -*)
      usage >&2
      die "不明なオプション: $1"
      ;;
    *)
      flake_dirs+=("$1")
      shift
      ;;
  esac
done

if [[ -z ${cmd} ]]; then
  usage >&2
  exit 2
fi

# 省略時の既定。チェックアウトから直接叩く形 (dotfiles) と、store から nix run で
# 呼ぶ形の両方を通すため、script の隣に flake があるかで分ける。目印は flake.nix。
# flake.lock で見ると、lock がまだ無い flake から呼んだときに判定が変わる。
# nix run 経由では script は writeShellApplication の bin/ に居るだけなので、
# 隣に flake.nix は無く、カレントディレクトリ側へ落ちる。
# 空配列への [@] 展開は bash 4.3 以前の set -u で落ちるので +x で見る。
if [[ -z ${flake_dirs[*]+x} ]]; then
  if [[ -f "${script_dir}/../flake.nix" ]]; then
    flake_dirs=("$(
      cd -- "${script_dir}/.." &>/dev/null
      pwd -P
    )")
  else
    flake_dirs=(.)
  fi
fi

##########
# 日付   #
##########

# GNU coreutils と BSD (macOS) で date の書式指定が違う。判定は GNU にしか無い
# -d を試すだけでよい。
if date -u -d @0 +%s >/dev/null 2>&1; then
  date_flavor=gnu
else
  date_flavor=bsd
fi

# epoch -> YYYY-MM-DD
epoch_to_day() {
  case ${date_flavor} in
    gnu) date -u -d "@$1" +%Y-%m-%d ;;
    bsd) date -u -r "$1" +%Y-%m-%d ;;
  esac
}

# epoch -> GitHub API の until= に渡す ISO 8601
epoch_to_iso() {
  case ${date_flavor} in
    gnu) date -u -d "@$1" +%Y-%m-%dT%H:%M:%SZ ;;
    bsd) date -u -r "$1" +%Y-%m-%dT%H:%M:%SZ ;;
  esac
}

# epoch -> 「YYYY-MM-DD HH:MM:SS」(UTC)
epoch_to_datetime() {
  case ${date_flavor} in
    gnu) date -u -d "@$1" '+%Y-%m-%d %H:%M:%S' ;;
    bsd) date -u -r "$1" '+%Y-%m-%d %H:%M:%S' ;;
  esac
}

# 出力の時刻: epoch -> 「YYYY-MM-DD HH:MM:SS JST (HH:MM:SS UTC)」。UTC の日付が JST と違えば、UTC も日付から書く。
# 例外の date には、JST の日付をそのまま (YYYY-MM-DD) か、この時刻を時差つきで (YYYY-MM-DDTHH:MM:SS+09:00) 写せる。
# JST は UTC を 9 時間進めて書く (夏時間は無い。TZ のデータベースに寄らない)。
time_label() {
  local jst utc
  jst=$(epoch_to_datetime "$(($1 + 9 * 3600))")
  utc=$(epoch_to_datetime "$1")
  if [[ ${jst%% *} == "${utc%% *}" ]]; then
    utc=${utc#* }
  fi
  printf '%s JST (%s UTC)\n' "${jst}" "${utc}"
}

# HTTP の Last-Modified ("Mon, 25 May 2026 20:47:05 GMT") -> epoch。
# 月名を英語で読ませるため LC_ALL=C を固定する。
http_date_to_epoch() {
  case ${date_flavor} in
    gnu) LC_ALL=C date -u -d "$1" +%s ;;
    bsd) LC_ALL=C date -u -j -f '%a, %d %b %Y %H:%M:%S GMT' "$1" +%s ;;
  esac
}

# ISO 8601 (GitHub API の commit 日時) -> epoch
iso_to_epoch() {
  case ${date_flavor} in
    gnu) date -u -d "$1" +%s ;;
    bsd) LC_ALL=C date -u -j -f '%Y-%m-%dT%H:%M:%SZ' "$1" +%s ;;
  esac
}

age_days() {
  printf '%s\n' "$((($1 - $2) / 86400))"
}

# 今 (UNIX 秒)。テストは FLAKE_LOCK_AGE_NOW で差し替える。
now_epoch() {
  if [[ -n ${FLAKE_LOCK_AGE_NOW:-} ]]; then
    printf '%s\n' "${FLAKE_LOCK_AGE_NOW}"
  else
    date -u +%s
  fi
}

# 設定の date の境目の UNIX 秒を bound へ、出力での言い方を bound_text へ入れる。書き方は 2 つ:
#
#   YYYY-MM-DD                 その日 (Asia/Tokyo) の終わり (23:59:59 +09:00。夏時間は無い)。「YYYY-MM-DD の終わり (Asia/Tokyo)」
#   YYYY-MM-DDTHH:MM:SS+09:00  時差を書いた RFC 3339 の timestamp (時差は Z・+HH:MM・-HH:MM)。その時刻。time_label の形
#
# 暦の計算は bash の算術でする (GNU と BSD の date の違いに寄らない)。形が違う・時差が無い・時刻か時差が正しくない・
# 暦に無い・今 (日付なら今日 (Asia/Tokyo)) より先なら、わけ (「は …」「に …」) を date_error へ入れて 1 を返す。
# 返り値ではなくグローバルへ置くのは、$(...) で呼ぶと subshell になって配列などへ足せないため。書き方と時刻は
# nix/lib/release-age-date.nix (dotfiles の home の評価) と同じに保つ。
#
# 先の日付・時刻を誤りにするのは、date が「その時までの公開を使う」下限で、打ち間違いの先の値だと、その時まで猶予が
# 外れたまま先端を取り続け、check も通り、消し時の警告も出ないため。今日の日の終わりは今から 24 時間より先には
# ならないので、日付はそれを越えれば先の日付。
bound=""
bound_text=""
date_error=""
bound_of() {
  local y m d hh="" mi=0 ss=0 sign="" oh=0 om=0 dim era yoe mp doy doe days now
  local timestamp='^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(Z|([+-])([0-9]{2}):([0-9]{2}))$'
  if [[ $1 =~ ^([0-9]{4})-([0-9]{2})-([0-9]{2})$ ]]; then
    :
  elif [[ $1 =~ ${timestamp} ]]; then
    hh=$((10#${BASH_REMATCH[4]}))
    mi=$((10#${BASH_REMATCH[5]}))
    ss=$((10#${BASH_REMATCH[6]}))
    sign=${BASH_REMATCH[8]}
    oh=$((10#${BASH_REMATCH[9]:-0}))
    om=$((10#${BASH_REMATCH[10]:-0}))
  elif [[ $1 =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}(:[0-9]{2})?$ ]]; then
    date_error="に時差が無い (末尾に +09:00 か Z を付ける。どちらの時間か決まらないため)"
    return 1
  else
    date_error="は YYYY-MM-DD か、時差つきの YYYY-MM-DDTHH:MM:SS+09:00 (…Z) ではない"
    return 1
  fi
  y=$((10#${BASH_REMATCH[1]}))
  m=$((10#${BASH_REMATCH[2]}))
  d=$((10#${BASH_REMATCH[3]}))
  case ${m} in
    1 | 3 | 5 | 7 | 8 | 10 | 12) dim=31 ;;
    4 | 6 | 9 | 11) dim=30 ;;
    2)
      if ((y % 4 == 0 && (y % 100 != 0 || y % 400 == 0))); then
        dim=29
      else
        dim=28
      fi
      ;;
    *) dim=0 ;;
  esac
  if ((d < 1 || d > dim)); then
    date_error="は暦に無い日付"
    return 1
  fi
  if ((hh > 23 || mi > 59 || ss > 59 || oh > 23 || om > 59)); then
    date_error="は時刻か時差が正しくない"
    return 1
  fi
  # 1970-01-01 からの日数 (days from civil。3 月始まりの年で数える)
  if ((m <= 2)); then
    y=$((y - 1))
  fi
  era=$((y / 400))
  yoe=$((y - era * 400))
  mp=$(((m + 9) % 12))
  doy=$(((153 * mp + 2) / 5 + d - 1))
  doe=$((yoe * 365 + yoe / 4 - yoe / 100 + doy))
  days=$((era * 146097 + doe - 719468))
  now=$(now_epoch)
  if [[ -z ${hh} ]]; then
    bound=$((days * 86400 + 86400 - 1 - 9 * 3600))
    bound_text="$1 の終わり (Asia/Tokyo)"
    if [[ ${bound} -gt $((now + 86400)) ]]; then
      date_error="は今日 ($(epoch_to_day "$((now + 9 * 3600))") Asia/Tokyo) より先 (先の日付だと、その日まで猶予が外れたままになる)"
      return 1
    fi
    return 0
  fi
  bound=$((days * 86400 + hh * 3600 + mi * 60 + ss))
  if [[ ${sign} == + ]]; then
    bound=$((bound - oh * 3600 - om * 60))
  else
    bound=$((bound + oh * 3600 + om * 60))
  fi
  bound_text=$(time_label "${bound}")
  if [[ ${bound} -gt ${now} ]]; then
    date_error="は今 ($(time_label "${now}")) より先 (先の時刻だと、その時刻まで猶予が外れたままになる)"
    return 1
  fi
}

##########
# 設定   #
##########

# 設定を確かめて 1 行 1 件の表にする nix の式。設定のパスは環境変数 FLAKE_LOCK_AGE_CONFIG で渡す (式を '…' で
# 書けるようにするため。nix eval --expr は --argstr で式を呼ばない)。区切りはタブで、空の欄は - にする (read の
# 区切りのタブは空の欄を飛ばして詰めるため)。
#
#   error    <書き誤りの文>
#   days     <日数>
#   all      <何件目> <date> <reason>
#   nixpkgs  <何件目> <date> <packages (空白区切り)> <reason>
#   upstream <何件目> <package> <version> <reason>
#
# 欄の形はここで確かめる (どの repo の設定にも効く。nixpkgs の lib は無いので builtins だけで)。形の正しくない項目は
# error の行だけにする (値を読むと throw しうるため)。date の形・暦・今日との比べは parse_settings がする。欄と型は
# nix/lib/release-age.nix (dotfiles の home の評価) と同じに保つ。あちらは package の名前が nixpkgs にあるかなど、
# home にかかわることも確かめる。
# shellcheck disable=SC2016 # Nix の式をそのまま書く (${…} は Nix の差し込み)
settings_expr='
let
  s = import (builtins.getEnv "FLAKE_LOCK_AGE_CONFIG");
  join = builtins.concatStringsSep;
  cell = v:
    let t = builtins.replaceStrings [ "\t" "\n" ] [ " " " " ] (toString v);
    in if t == "" then "-" else t;
  row = cols: join "\t" (map cell cols);
  err = msg: row [ "error" msg ];
  unknown = names: set: builtins.filter (n: !(builtins.elem n names)) (builtins.attrNames set);
  str = v: builtins.isString v && v != "";
  # 項目の欄: 正しいか (ok) と、誤りのときに「<欄> は」に続ける文 (want)
  fields = {
    date = { ok = str; want = "\"YYYY-MM-DD\" か、時差つきの \"YYYY-MM-DDTHH:MM:SS+09:00\" の文字列にする"; };
    reason = { ok = str; want = "空でない文字列にする (なぜ要るかを書く)"; };
    packages = { ok = v: builtins.isList v && v != [ ] && builtins.all str v; want = "空でない文字列の、空でない list にする"; };
    package = { ok = str; want = "空でない文字列にする"; };
    version = { ok = str; want = "空でない文字列にする"; };
  };
  # 例外の種類: 項目の欄 (どれも要る) と、表の行
  kinds = {
    all = { names = [ "date" "reason" ]; out = n: i: [ "all" n i.date i.reason ]; };
    fromNixpkgs = { names = [ "packages" "date" "reason" ]; out = n: i: [ "nixpkgs" n i.date (join " " i.packages) i.reason ]; };
    fromUpstream = { names = [ "package" "version" "reason" ]; out = n: i: [ "upstream" n i.package i.version i.reason ]; };
  };
  itemErrors = where: names: i:
    if !builtins.isAttrs i then [ "${where}は attrset にする" ]
    else
      map (n: "${where}に知らない欄 ${n} がある (書けるのは ${join "・" names})") (unknown names i)
      ++ map (n: "${where}に ${n} が無い") (builtins.filter (n: !(builtins.hasAttr n i)) names)
      ++ map (n: "${where}の ${n} は${fields.${n}.want}") (
        builtins.filter (n: builtins.hasAttr n i && !(fields.${n}.ok (builtins.getAttr n i))) names
      );
  e = s.exceptions or { };
  listRows = k:
    let
      v = e.${k} or [ ];
      kind = kinds.${k};
      item = n:
        let
          i = builtins.elemAt v n;
          errors = itemErrors "exceptions.${k} の ${toString (n + 1)} 件目" kind.names i;
        in
        if errors == [ ] then [ (row (kind.out (n + 1) i)) ] else map err errors;
    in
    if !builtins.isList v then [ (err "exceptions.${k} は list にする") ]
    else builtins.concatLists (builtins.genList item (builtins.length v));
  top = [ "minimumReleaseAgeDays" "exceptions" ];
  days = s.minimumReleaseAgeDays or null;
in
join "\n" (
  if !builtins.isAttrs s then [ (err "設定は attrset ({ … }) にする") ]
  else
    map (n: err "知らない欄 ${n} がある (書けるのは ${join "・" top})") (unknown top s)
    ++ (
      if days == null then [ ]
      else if builtins.isInt days && days >= 0 then [ (row [ "days" days ]) ]
      else [ (err "minimumReleaseAgeDays は 0 以上の整数にする") ]
    )
    ++ (
      if !builtins.isAttrs e then [ (err "exceptions は attrset にする") ]
      else
        map (n: err "exceptions に知らない欄 ${n} がある (書けるのは ${join "・" (builtins.attrNames kinds)})") (
          unknown (builtins.attrNames kinds) e
        )
        ++ builtins.concatMap listRows (builtins.attrNames kinds)
    )
)
'

# 読んだ設定の表を、設定のパスごとに貯める (同じ設定を借りる flake が続いても評価し直さない)。
cached_configs=()
cached_texts=()

# 今の flake の設定。use_settings が flake ごとに置き直す。
config=""       # 設定のファイル (絶対パス)。無ければ空
config_label="" # 見出しの行に出す「設定 <パス> (<どこから>)」か「設定なし」
config_own=0    # 1 なら、その flake の設定 (--config・flake の隣)。0 は script の隣の設定を借りるか、設定なし
settings_text=""
settings_days=""
# 全体の例外 (date・その境目の UNIX 秒・出力での言い方 (bound_text)・reason) と、一部 (nixpkgs から) の例外 (同じく + packages)
all_dates=()
all_ends=()
all_reasons=()
all_uptos=()
part_dates=()
part_ends=()
part_packages=()
part_reasons=()
part_uptos=()
min_age_days=""
setting_desc="" # 見出しの行の括弧の中 (下限の日数の後ろ)

# 絶対パスにする (import は絶対パスしか受けない)。$1 は在るファイル
abs_file() {
  printf '%s/%s\n' "$(
    cd -- "$(dirname -- "$1")" &>/dev/null
    pwd -P
  )" "$(basename -- "$1")"
}

# --config の設定 (渡した全部の flake に効く) と、この script の隣の設定 (dotfiles のチェックアウトから叩いたときの
# nix/release-age.nix。nix run で呼んだときは無い)
cli_config_abs=""
if [[ -n ${cli_config} ]]; then
  [[ -f ${cli_config} ]] || die "設定のファイルがありません: ${cli_config}"
  cli_config_abs=$(abs_file "${cli_config}")
fi
script_config=""
if [[ -f "${script_dir}/../release-age.nix" ]]; then
  script_config=$(abs_file "${script_dir}/../release-age.nix")
fi

# 対象の flake の設定を決める: --config > flake の隣の release-age.nix > script の隣 > 無し。
config_for() {
  local dir=$1
  config_own=1
  if [[ -n ${cli_config_abs} ]]; then
    config=${cli_config_abs}
    config_label="設定 ${cli_config} (--config)"
  elif [[ -f ${dir}/release-age.nix ]]; then
    config=$(abs_file "${dir}/release-age.nix")
    config_label="設定 release-age.nix (flake の隣)"
  else
    config_own=0
    config=${script_config}
    if [[ -n ${config} ]]; then
      config_label="設定 ${config} (script の隣)"
    else
      config_label=設定なし
    fi
  fi
}

# config の表を settings_text へ入れる (設定が無ければ空)。
load_settings_text() {
  local i
  settings_text=""
  [[ -n ${config} ]] || return 0
  for ((i = 0; i < ${#cached_configs[@]}; i++)); do
    if [[ ${cached_configs[i]} == "${config}" ]]; then
      settings_text=${cached_texts[i]}
      return 0
    fi
  done
  settings_text=$(FLAKE_LOCK_AGE_CONFIG=${config} nix eval --raw --impure --expr "${settings_expr}") \
    || die "設定を読めませんでした: ${config}"
  cached_configs+=("${config}")
  cached_texts+=("${settings_text}")
}

# flake.nix の inputs に nixpkgs-exceptions があるか。$1: flake のディレクトリ
has_exceptions_input() {
  local abs found
  abs=$(abs_file "$1/flake.nix")
  found=$(nix eval --raw --impure --expr "
    if (import \"${abs}\").inputs or { } ? ${exceptions_input} then \"1\" else \"0\"
  ") || die "flake の input を読めませんでした: $1"
  [[ ${found} == 1 ]]
}

# settings_text を読んで日数と例外を置く。書き誤りは、まとめて出して止まる: 表の error の行、date の形・暦・今日との
# 比べ、その flake では何もしない一部の例外。$1: 対象の flake
#
# 一部の例外 (fromNixpkgs・fromUpstream) は、dotfiles の home の overlay が input nixpkgs-exceptions と組んで package を
# 差し替える欄。その input の無い flake の設定 (--config・flake の隣) に書いても何もしないので止める (効いているつもりの
# 例外が記録に残らないように)。script の隣の設定 (dotfiles) を借りる flake (dotfiles の skill の flake など) では読み飛ばす。
parse_settings() {
  local dir=$1 kind a b c d i partial_hint=""
  local problems=() partial=()
  settings_days=""
  all_dates=()
  all_ends=()
  all_reasons=()
  all_uptos=()
  part_dates=()
  part_ends=()
  part_packages=()
  part_reasons=()
  part_uptos=()
  while IFS=$'\t' read -r kind a b c d; do
    case ${kind} in
      error) problems+=("${a}") ;;
      days) settings_days=${a} ;;
      all)
        if bound_of "${b}"; then
          all_dates+=("${b}")
          all_ends+=("${bound}")
          all_reasons+=("${c}")
          all_uptos+=("${bound_text}")
        else
          problems+=("exceptions.all の ${a} 件目の date ${b} ${date_error}")
        fi
        ;;
      nixpkgs)
        if bound_of "${b}"; then
          part_dates+=("${b}")
          part_ends+=("${bound}")
          part_packages+=("${c}")
          part_reasons+=("${d}")
          part_uptos+=("${bound_text}")
        else
          problems+=("exceptions.fromNixpkgs の ${a} 件目の date ${b} ${date_error}")
        fi
        partial+=("exceptions.fromNixpkgs の ${a} 件目 (${c} ${b})")
        ;;
      upstream)
        partial+=("exceptions.fromUpstream の ${a} 件目 (${b} ${c})")
        ;;
    esac
  done <<<"${settings_text}"
  if [[ ${config_own} -eq 1 && -n ${partial[*]+x} && -f ${dir}/flake.nix ]] && ! has_exceptions_input "${dir}"; then
    for ((i = 0; i < ${#partial[@]}; i++)); do
      problems+=("${partial[i]}: input ${exceptions_input} の無いこの flake では何もしない")
    done
    partial_hint="
一部の例外 (fromNixpkgs・fromUpstream) は、dotfiles の home の overlay が input ${exceptions_input} と組んで
package を差し替える欄。ほかの repo では、nixpkgs ごと新しくする exceptions.all を使う。"
  fi
  if [[ -n ${problems[*]+x} ]]; then
    die "設定 ${config} の書き誤り:
$(printf '  - %s\n' "${problems[@]}")${partial_hint}
直すまで、どの flake の pin も選ばない・確かめない。"
  fi
}

# 効く日数 (min_age_days) と、見出しの行の括弧の中 (setting_desc) を決める。日数の出どころ: --min-age-days >
# FLAKE_MIN_RELEASE_AGE_DAYS (空は無いのと同じ。CI は workflow_dispatch 以外で空を渡してくる) > 設定 > 7。
apply_days() {
  local from
  if [[ -n ${cli_days} ]]; then
    min_age_days=${cli_days}
    from=--min-age-days
  elif [[ -n ${FLAKE_MIN_RELEASE_AGE_DAYS:-} ]]; then
    min_age_days=${FLAKE_MIN_RELEASE_AGE_DAYS}
    from=FLAKE_MIN_RELEASE_AGE_DAYS
  elif [[ -n ${settings_days} ]]; then
    min_age_days=${settings_days}
    from=""
  else
    min_age_days=7
    from=既定
  fi
  case ${min_age_days} in
    '' | *[!0-9]*)
      die "下限日数は 0 以上の整数で指定すること (${from:-${config}} の値: ${min_age_days})"
      ;;
  esac
  # 先頭 0 を 8 進数と解釈させない (10# を付けられない箇所で算術に使うため)。
  min_age_days=$((10#${min_age_days}))
  # 日数が設定から来たときは、設定の名前だけで足りる
  setting_desc=${from:+${from}。}${config_label}
}

# 対象の flake の設定を決め、読んで確かめ、日数を決める。$1: 対象の flake
use_settings() {
  config_for "$1"
  load_settings_text
  parse_settings "$1"
  apply_days
}

# 何かを選ぶ・書く前に、全部の flake の設定を確かめる (書き誤りがあれば、どの flake も更新しない)。flake.nix の無い
# ディレクトリは飛ばす (選ぶ・確かめるところで今までどおり止まる)。
for flake_dir in "${flake_dirs[@]}"; do
  [[ -f ${flake_dir}/flake.nix ]] || continue
  use_settings "${flake_dir}"
done

################
# input の一覧 #
################

# root の直下 input を 1 行 1 件で出す。区切りはタブで、空の欄は - (settings_rows と同じわけ)。
#
#   <名前> <type> <owner> <repo> <lastModified> <rev> <original.ref>
#
# $2 が 1 なら、名前は flake.nix の inputs から取り、lock にあればその locked を、無ければ
# flake.nix の url を使う (resolve / update。lock に無い input も先端を掴ませない)。0 なら
# lock だけを読む (check。今 pin されているものを測る)。lastModified は lock に無ければ 0。
#
# follows で他の input を指しているものは自分の locked ノードを持たない
# (root.inputs の値が文字列ではなく配列になる) ので落とす。flake.nix にしか無い
# follows だけの input は、type を follows にして下の classify_input で対象外へ落とす。
#
# url の文字列は builtins.parseFlakeRef に解かせる。github:owner/repo/ref?dir=...
# の細部を自前で切ると必ずずれるし、nix が実際に解くのと同じ結果が要る。
# flake の評価ではなく flake.nix の import なので、input の取得は起きず、
# flake.nix が git に追加されていなくても読める (追加は update の nix 側で要る)。
# `outputs` は関数だが遅延評価なので触らなければ問題にならない。
input_rows() {
  local dir=$1 with_nix=$2 nix_bool=false
  if [[ ${with_nix} == 1 ]]; then
    nix_bool=true
  fi
  nix eval --raw --impure --expr "
    let
      lockPath = \"${dir}/flake.lock\";
      lock = if builtins.pathExists lockPath then builtins.fromJSON (builtins.readFile lockPath) else null;
      root = if lock == null then { } else lock.nodes.\${lock.root}.inputs or { };
      specs = if ${nix_bool} then (import \"${dir}/flake.nix\").inputs or { } else root;
      cell = v: if v == \"\" then \"-\" else v;
      row = cols: builtins.concatStringsSep \"\t\" (map cell cols);
      fromLock = n:
        let
          node = lock.nodes.\${root.\${n}};
          l = node.locked or { };
          o = node.original or { };
        in
        row [ n (l.type or \"\") (l.owner or \"\") (l.repo or \"\") (toString (l.lastModified or 0)) (l.rev or \"\") (o.ref or \"\") ];
      fromNix = n:
        let
          spec = specs.\${n};
          # 文字列と url は flake ref として解く。どちらでもなければ type などを
          # 直に書いた形と見る。
          r =
            if builtins.isString spec then builtins.parseFlakeRef spec
            else if spec ? url then builtins.parseFlakeRef spec.url
            else if spec ? type then spec
            else { type = if spec ? follows then \"follows\" else \"\"; };
        in
        row [ n (r.type or \"\") (r.owner or \"\") (r.repo or \"\") \"0\" \"\" (r.ref or \"\") ];
      line = n:
        if root ? \${n} then (if builtins.isString root.\${n} then fromLock n else null)
        else fromNix n;
    in
    builtins.concatStringsSep \"\n\" (builtins.filter (x: x != null) (map line (builtins.attrNames specs)))
  "
}

# 読んだ行の - を空へ戻す (変数の名前を渡す)。
undash() {
  local v
  for v in "$@"; do
    if [[ ${!v} == - ]]; then
      printf -v "${v}" '%s' ''
    fi
  done
}

# flake ディレクトリを検算して **絶対パス** を出す。絶対にするのは
# builtins.readFile / import が相対パスの文字列を受け付けないため
# ("string './nix/flake.lock' doesn't represent an absolute path")。
abs_flake_dir() {
  local dir=$1
  [[ -d ${dir} ]] || die "flake ディレクトリがありません: ${dir}"
  [[ -f ${dir}/flake.nix ]] || die "flake.nix がありません: ${dir}/flake.nix"
  (
    cd -- "${dir}" &>/dev/null
    pwd -P
  )
}

# input_rows を呼んで、読めなかったときにその場で止める。
# `< <(...)` で while へ流すと nix 側の失敗を取りこぼす (while は 0 で終わる)
# ので、一度変数へ受けてから流す。
read_inputs() {
  local abs rows
  abs=$(abs_flake_dir "$1") || return 1
  rows=$(input_rows "${abs}" "$2") || die "flake の input を読めませんでした: $1"
  printf '%s\n' "${rows}"
}

# input 1 件の測り方を決めて input_kind へ入れる (channel / commit / skip)。
# 返り値ではなくグローバルへ置くのは、追跡先が想定外のときに die でここから
# 抜けたいため。$(...) で呼ぶと subshell になって exit が効かない。
input_kind=""
classify_input() {
  local name=$1 type=$2 owner=$3 repo=$4 ref=$5 slug
  if [[ ${type} != github ]]; then
    input_kind=skip
    return 0
  fi
  # GitHub の owner は大文字小文字を区別しない。lock には書かれたとおり入る。
  slug=$(printf '%s/%s' "${owner}" "${repo}" | tr '[:upper:]' '[:lower:]')
  if [[ ${slug} == nixos/nixpkgs ]]; then
    # この script の遅延の作り方はチャンネル前提。追跡先が変わっていたら止める。
    if [[ ${ref} != "${channel}" ]]; then
      die "input '${name}' の nixpkgs が ${channel} を追っていません (ref=${ref:-なし})。
公開の一覧から選ぶ形が崩れると binary cache の揃わない revision を掴むので、
追跡先を変えたならこの script も直すこと。"
    fi
    input_kind=channel
    return 0
  fi
  input_kind=commit
}

################
# nixpkgs 側   #
################

# 追跡中チャンネルの現在の公開名 (例 nixpkgs-26.11pre1052792.044bfe75bfe4)。
# channels.nixos.org は releases.nixos.org の該当ディレクトリへ 302 する。
current_release() {
  curl -fsSI "${channel_url}" \
    | tr -d '\r' \
    | sed -n 's|^[Ll]ocation:.*/nixpkgs/\(nixpkgs-[^/[:space:]]*\).*|\1|p' \
    | head -n 1
}

# nixpkgs-26.11pre1052792.044bfe... -> nixpkgs-26.11pre
series_of() {
  printf '%s\n' "${1%%pre*}pre"
}

# unstable の系列は半年ごとに変わる (…26.05pre -> 26.11pre -> 27.05pre)。
# 分岐直後は新しい系列に「十分古い公開」が 1 件も無いので 1 つ前も見る。
previous_series() {
  local ver=${1#nixpkgs-} yy mm
  ver=${ver%pre}
  yy=${ver%%.*}
  mm=${ver##*.}
  case ${mm} in
    11) printf 'nixpkgs-%s.05pre\n' "${yy}" ;;
    05) printf 'nixpkgs-%02d.11pre\n' "$((10#${yy} - 1))" ;;
    *) return 1 ;;
  esac
}

# 系列に属する公開を古い順に並べる。名前の連番は単調増加なので辞書順で足りる。
list_series() {
  local xml
  xml=$(curl -fsS "${bucket_url}/?list-type=2&prefix=nixpkgs/$1&delimiter=/&max-keys=1000") \
    || return 1
  case ${xml} in
    *'<IsTruncated>true</IsTruncated>'*)
      warn "$1 の一覧が 1000 件で切れました。古い側だけを見ています。"
      ;;
  esac
  printf '%s\n' "${xml}" \
    | tr '<' '\n' \
    | sed -n "s|^Prefix>nixpkgs/\($1[^/]*\)/\$|\1|p"
}

# 公開時刻。git-revision の Last-Modified がチャンネルが出た時刻そのもの。
release_published_epoch() {
  local lm
  lm=$(curl -fsSI "${releases_url}/$1/git-revision" \
    | tr -d '\r' \
    | sed -n 's|^[Ll]ast-[Mm]odified:[[:space:]]*||p' \
    | head -n 1)
  [[ -n ${lm} ]] || return 1
  http_date_to_epoch "${lm}"
}

# 公開の一覧 (古い順) と、調べた公開時刻・rev (同じ添字。まだ調べていなければ空、
# 公開時刻が取れなかったものは -)。1 回の実行で 1 度だけ読み、選ぶたびに使い回す
# (nixpkgs と nixpkgs-exceptions、複数の flake を続けて選んでも同じ HEAD を投げない)。
# 公開の新旧は添字で比べる。
releases=()
release_epochs=()
release_revs=()
releases_loaded=0

load_series() {
  local list rel
  list=$(list_series "$1") || die "チャンネル公開の一覧を取れませんでした ($1)。"
  while IFS= read -r rel; do
    [[ -n ${rel} ]] || continue
    releases+=("${rel}")
    release_epochs+=("")
    release_revs+=("")
  done <<<"${list}"
}

# 系列が分岐した直後は新しい系列に十分古い公開が無いので、1 つ前の系列も先に読む。
load_releases() {
  local series prev
  [[ ${releases_loaded} -eq 0 ]] || return 0
  series=$(series_of "$(current_release)")
  [[ ${series} != pre ]] || die "チャンネル ${channel} の現在の公開名が取れませんでした。"
  if prev=$(previous_series "${series}"); then
    load_series "${prev}"
  fi
  load_series "${series}"
  [[ ${#releases[@]} -gt 0 ]] || die "チャンネル公開の一覧が空でした (${series})。"
  releases_loaded=1
}

# cutoff 以前に公開された最新の公開の添字を picked へ入れる。見つからなければ 1 を返す。
picked=""
# 走査上限に当たって打ち切ったか。見つからなかった理由を分けて報告するため。
hit_candidate_cap=0
pick_release() {
  local cutoff=$1 i seen=0
  load_releases
  hit_candidate_cap=0
  # 新しい側から順に見て、最初に cutoff を満たしたものを採る。
  for ((i = ${#releases[@]} - 1; i >= 0; i--)); do
    seen=$((seen + 1))
    if [[ ${seen} -gt ${max_candidates} ]]; then
      hit_candidate_cap=1
      break
    fi
    if [[ -z ${release_epochs[i]} ]]; then
      release_epochs[i]=$(release_published_epoch "${releases[i]}") || release_epochs[i]=-
    fi
    [[ ${release_epochs[i]} != - ]] || continue
    if [[ ${release_epochs[i]} -le ${cutoff} ]]; then
      picked=${i}
      return 0
    fi
  done
  return 1
}

die_not_found() {
  if [[ ${hit_candidate_cap} -eq 1 ]]; then
    die "$1 以前のチャンネル公開に、新しい側から ${max_candidates} 件
遡っても届きませんでした。日数の設定が大きすぎます (公開は 1〜3 日おき)。"
  fi
  die "$1 以前のチャンネル公開が見つかりませんでした。"
}

# 添字の公開の rev を found_rev へ入れる (git-revision の本文。release_revs に貯める)。
found_rev=""
release_rev_at() {
  local i=$1
  if [[ -z ${release_revs[i]} ]]; then
    release_revs[i]=$(curl -fsS "${releases_url}/${releases[i]}/git-revision" | tr -d '\r\n') \
      || die "${releases[i]} の git-revision を取れませんでした。"
  fi
  found_rev=${release_revs[i]}
}

# rev の公開を名前 (末尾は rev の頭 12 桁) で探し、添字を found_index へ入れる。無ければ空。
found_index=""
release_index_of_rev() {
  local short=${1:0:12} i
  load_releases
  found_index=""
  for ((i = ${#releases[@]} - 1; i >= 0; i--)); do
    if [[ ${releases[i]} == *".${short}" ]]; then
      found_index=${i}
      return 0
    fi
  done
}

# 表示用: 添字の公開の「名前 / 公開 YYYY-MM-DD HH:MM:SS JST (HH:MM:SS UTC) / n 日前」
release_label() {
  printf '%s / 公開 %s / %s 日前' "${releases[$1]}" \
    "$(time_label "${release_epochs[$1]}")" "$(age_days "$2" "${release_epochs[$1]}")"
}

#####################
# github の commit  #
#####################

gh_rev=""
gh_epoch=""
# cutoff 以前で最新の commit を GitHub に直接引かせる。ref を指定していない
# input は既定ブランチが対象になる。
pick_github_commit() {
  local name=$1 owner=$2 repo=$3 ref=$4 cutoff=$5 url json date_str
  url="https://api.github.com/repos/${owner}/${repo}/commits?per_page=1&until=$(epoch_to_iso "${cutoff}")"
  if [[ -n ${ref} ]]; then
    url="${url}&sha=${ref}"
  fi
  # 未認証は 60 req/hour。input 1 件につき 1 本しか投げないので通常は足りるが、
  # CI では GITHUB_TOKEN があれば使う。GraphQL (history(until:)) にまとめないのは、GraphQL が
  # 匿名で打てず、gh のログインの無い初めての setup やほかの repo からの nix run でも動かすため
  # (打つのは input ごとに 1 本で、gh を起こさない curl なので遅くもない)。
  #
  # -L が要る。改名・移管された repo は 301 を JSON の本体付きで返し、-f は 3xx で
  # 落ちないので、追わないと「sha が無い応答」として下の空振り判定に化ける
  # (「commit が見つかりません」に見えるが実際は repo が動いている)。転送先は同じ
  # api.github.com なので Authorization ヘッダは維持される。
  if [[ -n ${GITHUB_TOKEN:-} ]]; then
    json=$(curl -fsSL -H 'Accept: application/vnd.github+json' \
      -H "Authorization: Bearer ${GITHUB_TOKEN}" "${url}")
  else
    json=$(curl -fsSL -H 'Accept: application/vnd.github+json' "${url}")
  fi
  # 応答の最初の "sha" が commit 自身の sha (以降は tree / parents のもの)。
  # 空振りは下で判定するので、pipefail に殺されないよう握る。
  gh_rev=$(printf '%s\n' "${json}" \
    | grep -oE '"sha"[[:space:]]*:[[:space:]]*"[0-9a-f]{40}"' \
    | head -n 1 \
    | grep -oE '[0-9a-f]{40}' || true)
  if [[ -z ${gh_rev} ]]; then
    die "input '${name}' (${owner}/${repo}) に $(epoch_to_day "${cutoff}") 以前の commit が
見つかりませんでした。"
  fi
  # 表示用。committer の日付が commit そのものの時刻。
  date_str=$(printf '%s\n' "${json}" \
    | grep -oE '"date"[[:space:]]*:[[:space:]]*"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]{8}Z"' \
    | tail -n 1 \
    | grep -oE '[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]{8}Z' || true)
  gh_epoch=""
  if [[ -n ${date_str} ]]; then
    gh_epoch=$(iso_to_epoch "${date_str}")
  fi
}

##########
# 各動作 #
##########

# check 専用。check は「今 pin されているもの」を測るので lock が要る。
# ここで `nix flake lock` を勧めてはいけない (一度先端へ pin されるので、
# その lock は check を通らない)。最初の lock は update が作る。
lock_path_of() {
  local dir=$1 abs
  abs=$(abs_flake_dir "${dir}")
  [[ -f ${abs}/flake.lock ]] || die "flake.lock がありません: ${dir}/flake.lock
(まだ lock が無いなら flake-lock-age.sh update で作ること。素の nix flake lock は
先端へ pin するので、遅延が最初から外れた lock になる。)"
  printf '%s/flake.lock\n' "${abs}"
}

# --input で選んだか (指定が無ければ全部)。
selected() {
  local n
  [[ -n ${only_inputs[*]+x} ]] || return 0
  for n in "${only_inputs[@]}"; do
    if [[ ${n} == "$1" ]]; then
      return 0
    fi
  done
  return 1
}

# resolve_dir が埋める。update はこれをそのまま --override-input へ渡す。
# URL の owner/repo は読んだ側 (flake.lock の locked、無ければ flake.nix の inputs)
# から取る。追跡先を勝手に変えないため。
resolved_names=()
resolved_urls=()

# 選んだ input を resolved_* へ足す。
resolved() {
  resolved_names+=("$1")
  resolved_urls+=("github:$2/$3/$4")
}

# 全体の例外の状態の行を出す。$1: 猶予の上限 (今 − 日数)、$2: 1 なら何もしない例外 (消し時) の行だけ
note_all_exceptions() {
  local base=$1 idle_only=$2 i
  for ((i = 0; i < ${#all_dates[@]}; i++)); do
    if [[ ${all_ends[i]} -le ${base} ]]; then
      note "例外 (全体) ${all_dates[i]}: 何もしない (猶予 ${min_age_days} 日の方が新しい。消してよい) (理由: ${all_reasons[i]})"
    elif [[ ${idle_only} -eq 0 ]]; then
      note "例外 (全体) ${all_dates[i]}: 効いている。nixpkgs を ${all_uptos[i]} までの公開から選ぶ (理由: ${all_reasons[i]})"
    fi
  done
}

# nixpkgs-exceptions を選ぶ。$1: 比べる相手 (普段の pin) の公開の添字 (分からなければ空)、
# $2: その rev、$3: 今、残り: input の owner と repo。
resolve_exceptions_input() {
  local ref_index=$1 ref_rev=$2 now=$3 owner=$4 repo=$5 i end x_index="" x_upto=""
  local states=()
  # 項目ごとに、date (日付ならその日の終わり) までの最新の公開が普段の pin より新しいか
  for ((i = 0; i < ${#part_dates[@]}; i++)); do
    end=${part_ends[i]}
    if [[ ${end} -gt ${now} ]]; then
      end=${now}
    fi
    if pick_release "${end}" && [[ -z ${ref_index} || ${picked} -gt ${ref_index} ]]; then
      states+=("効いている")
      if [[ -z ${x_index} || ${picked} -gt ${x_index} ]]; then
        x_index=${picked}
        x_upto=${part_uptos[i]}
      fi
    else
      states+=("何もしない (${part_uptos[i]} までの公開が普段の pin より新しくない。消してよい)")
    fi
  done
  if [[ -n ${x_index} ]]; then
    release_rev_at "${x_index}"
    resolved "${exceptions_input}" "${owner}" "${repo}" "${found_rev}"
    printf '  %-14s %s\n' "${exceptions_input}" "${found_rev}"
    detail "$(release_label "${x_index}" "${now}") / 一部の例外の ${x_upto} まで"
  else
    resolved "${exceptions_input}" "${owner}" "${repo}" "${ref_rev}"
    printf '  %-14s %s\n' "${exceptions_input}" "${ref_rev}"
    detail "nixpkgs と同じ rev (効いている一部の例外が無い)"
  fi
  for ((i = 0; i < ${#part_dates[@]}; i++)); do
    note "例外 (一部・nixpkgs から) ${part_packages[i]} ${part_dates[i]}: ${states[i]} (理由: ${part_reasons[i]})"
  done
}

resolve_dir() {
  local dir=$1 now base cutoff rows i n found
  local name type owner repo lastmod rev ref
  local main_index="" main_rev="" lock_main_rev="" exc_owner="" exc_repo="" any_channel=0
  # die は $(...) の中では subshell を抜けるだけなので、呼び側で失敗を見る。
  rows=$(read_inputs "${dir}" 1) || return 1
  now=$(now_epoch)
  base=$((now - min_age_days * 86400))

  # 全体の例外: date の日の終わりが猶予より新しければ、nixpkgs の上限をそこまで上げる
  # (今より先へは上げない)。
  cutoff=${base}
  for ((i = 0; i < ${#all_dates[@]}; i++)); do
    if [[ ${all_ends[i]} -gt ${cutoff} ]]; then
      cutoff=${all_ends[i]}
    fi
  done
  if [[ ${cutoff} -gt ${now} ]]; then
    cutoff=${now}
  fi

  resolved_names=()
  resolved_urls=()

  printf '%s==> %s (下限 %s 日。%s)%s\n' "${c_cyan}" "${dir}" "${min_age_days}" "${setting_desc}" "${c_reset}"
  if [[ ! -f ${dir}/flake.lock ]]; then
    note 'flake.lock がまだ無いので flake.nix の inputs から決めます。'
  fi

  # --input に渡した名前が、この flake にあるか
  if [[ -n ${only_inputs[*]+x} ]]; then
    for n in "${only_inputs[@]}"; do
      found=0
      while IFS=$'\t' read -r name _; do
        if [[ ${name} == "${n}" ]]; then
          found=1
        fi
      done <<<"${rows}"
      [[ ${found} -eq 1 ]] || die "input '${n}' が ${dir} の flake にありません (--input)。"
    done
  fi

  while IFS=$'\t' read -r name type owner repo lastmod rev ref; do
    [[ -n ${name} ]] || continue
    undash type owner repo rev ref
    if [[ ${name} == nixpkgs ]]; then
      lock_main_rev=${rev}
    fi
    if ! selected "${name}"; then
      # lock に無い input は、--input に無くても nix flake update が lock に足す (先端で)。決まりどおりに選んでおく
      [[ ${lastmod} == 0 && ${type} == github ]] || continue
      note "${name} は lock に無いので、--input に無くても一緒に選びます。"
    fi
    classify_input "${name}" "${type}" "${owner}" "${repo}" "${ref}"
    case ${input_kind} in
      channel)
        if [[ ${name} == "${exceptions_input}" ]]; then
          # 普段の pin が決まってから選ぶ (下)
          exc_owner=${owner}
          exc_repo=${repo}
          continue
        fi
        any_channel=1
        pick_release "${cutoff}" || die_not_found "$(epoch_to_day "${cutoff}")"
        release_rev_at "${picked}"
        resolved "${name}" "${owner}" "${repo}" "${found_rev}"
        if [[ ${name} == nixpkgs ]]; then
          main_index=${picked}
          main_rev=${found_rev}
        fi
        printf '  %-14s %s\n' "${name}" "${found_rev}"
        detail "$(release_label "${picked}" "${now}")"
        ;;
      commit)
        pick_github_commit "${name}" "${owner}" "${repo}" "${ref}" "${base}"
        resolved "${name}" "${owner}" "${repo}" "${gh_rev}"
        printf '  %-14s %s\n' "${name}" "${gh_rev}"
        if [[ -n ${gh_epoch} ]]; then
          detail "${owner}/${repo}${ref:+ (${ref})} / commit $(time_label "${gh_epoch}") / $(age_days "${now}" "${gh_epoch}") 日前"
        fi
        ;;
      skip)
        # type は lock なら locked.type、flake.nix なら flake ref の type
        # (follows だけの input には follows が入る)。どちらでも読めなければ「不明」。
        printf '  %-14s %s(%s なので対象外)%s\n' \
          "${name}" "${c_dim}" "${type:-不明}" "${c_reset}"
        ;;
    esac
  done <<<"${rows}"

  if [[ ${any_channel} -eq 1 ]]; then
    note_all_exceptions "${base}" 0
  fi

  # 一部 (nixpkgs から) の例外の pin。比べる相手は、今選んだ nixpkgs か、選んでいなければ lock の nixpkgs
  if [[ -n ${exc_owner} ]]; then
    if [[ -z ${main_rev} ]]; then
      [[ -n ${lock_main_rev} ]] || die "${exceptions_input} を選ぶには nixpkgs の pin が要ります。nixpkgs も一緒に選ぶこと。"
      main_rev=${lock_main_rev}
      release_index_of_rev "${main_rev}"
      main_index=${found_index}
      if [[ -z ${main_index} ]]; then
        note "lock の nixpkgs (${main_rev}) がチャンネルの公開に見つからないので、一部の例外の公開と比べずに選びます。"
      fi
    fi
    resolve_exceptions_input "${main_index}" "${main_rev}" "${now}" "${exc_owner}" "${exc_repo}"
  fi

  if [[ -z ${resolved_names[*]+x} ]]; then
    warn "${dir}: 遅延の対象になる input がありませんでした。"
    return 1
  fi
}

cmd_resolve() {
  local dir failed=0
  for dir in "${flake_dirs[@]}"; do
    use_settings "${dir}"
    resolve_dir "${dir}" || failed=1
  done
  return "${failed}"
}

# update が書いた lock で実際に入る閉包を、ツールを実行する前にスキャンする
# (closure-scan.sh / ADR 006)。lock を作る・上げる入口はここしか無いので、この
# 位置に差し込むことで「新しい pin を初めて実行する前に必ず照合が挟まる」を作る。
#
# whitelist (<flake>/vulnxscan-whitelist.csv) がある flake ではゲートとして呼ぶ
# (新規 findings があれば失敗)。無い flake では表示だけ (report)。初回の lock は
# まだ基準線が無いのが普通で、そこで止めるより全 findings を目に入れる方が
# 「実行する前に見る」という目的に合う。
#
# scanner の探し方は 2 段。チェックアウトから叩いたときは隣の closure-scan.sh、
# nix run (store の app) のときは flake-lock-age と同じパッケージが PATH へ入れる
# closure-scan。どちらも無ければ案内だけ出して通す (scan の強制は CI 側の仕事)。
auto_scan() {
  local dir=$1 scanner
  if [[ ${no_scan} -eq 1 ]]; then
    note "--no-scan なので更新後のスキャンを飛ばします。"
    return 0
  fi
  if [[ -x "${script_dir}/closure-scan.sh" ]]; then
    scanner="${script_dir}/closure-scan.sh"
  elif command -v closure-scan &>/dev/null; then
    scanner=closure-scan
  else
    warn "closure-scan が見つからないので更新後のスキャンを飛ばします。
入るものを実行する前に手で照合すること:
  nix run 'github:pollenjp/dotfiles?dir=nix#closure-scan' -- report ${dir}"
    return 0
  fi
  if [[ -f "${dir}/vulnxscan-whitelist.csv" ]]; then
    "${scanner}" scan "${dir}" || {
      warn "lock は更新済み。上の findings に対応してから使うこと
(pin を動かして直るか見るか、理由を書いて whitelist へ足すか)。"
      return 1
    }
  else
    "${scanner}" report "${dir}"
  fi
}

# update が nix flake update を打つ一時ディレクトリ (flake.nix と flake.lock の写しを置く)。途中で落ちても
# (die・nix の失敗・Ctrl+C) 消す。
lock_copies=()
remove_lock_copies() {
  local d
  for d in ${lock_copies[@]+"${lock_copies[@]}"}; do
    rm -rf -- "${d}"
  done
}
trap remove_lock_copies EXIT

# flake.nix の inputs のうち、相対パスを指すもの (path:./sub・path:../x・git+file:./x など) の名前を 1 行 1 件で
# 出す。一時ディレクトリへ写した flake からは相対パスの先を辿れないので、そういう flake はその場で update する。
# url の文字列は input_rows と同じく builtins.parseFlakeRef に解かせる (path:./x は { path = "./x"; type = "path"; }、
# git+file:./x は { type = "git"; url = "file:./x"; })。$1: flake のディレクトリ (絶対パス)
relative_inputs() {
  nix eval --raw --impure --expr "
    let
      specs = (import \"$1/flake.nix\").inputs or { };
      rel = s: builtins.isString s && s != \"\" && builtins.substring 0 1 s != \"/\";
      relFile = u: builtins.isString u && builtins.substring 0 5 u == \"file:\" && rel (builtins.substring 5 (-1) u);
      isRel = n:
        let
          spec = specs.\${n};
          r =
            if builtins.isString spec then builtins.parseFlakeRef spec
            else if spec ? url then builtins.parseFlakeRef spec.url
            else spec;
        in
        rel (r.path or \"\") || relFile (r.url or \"\");
    in
    builtins.concatStringsSep \"\n\" (builtins.filter isRel (builtins.attrNames specs))
  "
}

# nix flake update を打つ。$1: --flake に渡す flake ref。input の名前と --override-input は update_names と
# update_overrides に置いて渡す。
#
# --override-input は flake.nix を書き換えずに lock の pin だけを差し替える。`nix flake update` 経由なら lock へ
# 書き込まれる (nix 2.34 で実測)。lock がまだ無ければここで作られる (対象外の input は nix が普通に解決する)。
# flake.nix 側は追跡先を指したままなので、素で `nix flake update` を叩くと先端へ飛ぶ。そのための保険が check
# (CI で回している)。
update_names=()
update_overrides=()
run_flake_update() {
  local args
  args=(${update_names[@]+"${update_names[@]}"} --flake "$1" ${update_overrides[@]+"${update_overrides[@]}"})
  printf '%s+ nix flake update %s%s\n' "${c_cyan}" "${args[*]}" "${c_reset}"
  nix flake update "${args[@]}"
}

# 新しく作った flake.lock を、git の作業ツリーの中なら git の追跡に入れる (git add --intent-to-add)。素のパスで
# 読む nix は追跡していない flake.lock を見ず、先端で lock を作り直す (遅延が黙って外れる)。その場で update して
# いたときは nix 自身が同じことをしていた。git が無ければ促すだけ。$1: flake のディレクトリ (絶対パス)
track_new_lock() {
  local dir=$1
  if ! command -v git &>/dev/null; then
    note "flake.lock を新しく作りました。git の repo の中なら git add すること (git が PATH に無いので足していません)。"
    return 0
  fi
  git -C "${dir}" rev-parse --is-inside-work-tree &>/dev/null || return 0
  if git -C "${dir}" add --intent-to-add -- flake.lock; then
    note "新しい flake.lock を git の追跡に入れました (git add --intent-to-add。commit は自分で)。"
  else
    warn "新しい flake.lock を git の追跡に入れられませんでした。git add ${dir}/flake.lock すること。"
  fi
}

# nix flake update を、flake.nix と flake.lock だけを写した一時ディレクトリで (path: で) 打ち、出来た flake.lock を
# 戻す。nix flake update が読むのはこの 2 つだけ。flake のディレクトリを素のパスで渡すと、git の repo の中では nix が
# repo 全体 (追跡しているファイル。commit していない変更も) を /nix/store へ写してから読み、作業ツリーが変わるたびに
# 写しが増える。path: でその場のディレクトリを渡すと、git を見ずにディレクトリの中身を全部写す (repo の root なら
# .git や書き出しも)。写しのディレクトリの名前は flake のディレクトリと同じにする (打ったコマンドの行で、どの flake
# かが分かる)。$1: flake のディレクトリ (絶対パス)
update_in_copy() {
  local abs=$1 root copy name fresh=0
  name=${abs##*/}
  root=$(mktemp -d "${TMPDIR:-/tmp}/flake-lock-age.XXXXXX")
  lock_copies+=("${root}")
  copy="${root}/${name:-flake}"
  mkdir -- "${copy}"
  cp -- "${abs}/flake.nix" "${copy}/flake.nix"
  if [[ -f ${abs}/flake.lock ]]; then
    cp -- "${abs}/flake.lock" "${copy}/flake.lock"
  else
    fresh=1
  fi
  note "flake.nix と flake.lock だけを一時ディレクトリへ写して update し、flake.lock を戻します (repo を /nix/store へ写さないため)。"
  run_flake_update "path:${copy}"
  [[ -f ${copy}/flake.lock ]] || die "nix flake update が flake.lock を書きませんでした: ${copy}/flake.lock"
  # 中身が同じなら書き戻さない (nix もその場では書かない)。$(<…) は末尾の改行を落とすが、lock の差はそこに出ない
  if [[ ${fresh} -eq 1 || $(<"${copy}/flake.lock") != "$(<"${abs}/flake.lock")" ]]; then
    cp -- "${copy}/flake.lock" "${abs}/flake.lock"
    note "flake.lock を戻しました: ${abs}/flake.lock"
  fi
  rm -rf -- "${root}"
  if [[ ${fresh} -eq 1 ]]; then
    track_new_lock "${abs}"
  fi
}

cmd_update() {
  local dir abs i rel failed=0
  for dir in "${flake_dirs[@]}"; do
    use_settings "${dir}"
    # 1 つ落ちても残りは更新する (複数の flake をまとめて上げる用)。
    resolve_dir "${dir}" || {
      failed=1
      continue
    }
    update_names=()
    update_overrides=()
    for ((i = 0; i < ${#resolved_names[@]}; i++)); do
      update_names+=("${resolved_names[i]}")
      update_overrides+=(--override-input "${resolved_names[i]}" "${resolved_urls[i]}")
    done
    abs=$(abs_flake_dir "${dir}")
    rel=$(relative_inputs "${abs}") || die "flake の input を読めませんでした: ${dir}"
    if [[ -n ${rel} ]]; then
      # その場で打つ。git の repo の中なら flake.nix が git に追加されていないと nix 側が止まる (git add を促す形で
      # nix が出すのでここでは見ない)
      note "相対パスの input (${rel//$'\n'/, }) があるので、写さずにその場で update します (git の repo の中なら repo 全体が /nix/store へ写ります)。"
      run_flake_update "${abs}"
    else
      update_in_copy "${abs}"
    fi
    auto_scan "${dir}" || failed=1
  done
  return "${failed}"
}

# 猶予を満たさない pin を、例外が通すか。通すなら、そのわけを allowed_by へ入れる。
# $1: input の名前、$2: lastModified、$3: rev、$4: nixpkgs の rev。
allowed_by=""
allowed() {
  local name=$1 lastmod=$2 rev=$3 main_rev=$4 i
  allowed_by=""
  if [[ ${name} == "${exceptions_input}" ]]; then
    if [[ -n ${rev} && ${rev} == "${main_rev}" ]]; then
      allowed_by="nixpkgs と同じ rev"
      return 0
    fi
    for ((i = 0; i < ${#part_dates[@]}; i++)); do
      if [[ ${lastmod} -le ${part_ends[i]} ]]; then
        allowed_by="例外 (一部・nixpkgs から) ${part_dates[i]}"
        return 0
      fi
    done
    return 1
  fi
  for ((i = 0; i < ${#all_dates[@]}; i++)); do
    if [[ ${lastmod} -le ${all_ends[i]} ]]; then
      allowed_by="例外 (全体) ${all_dates[i]}"
      return 0
    fi
  done
  return 1
}

cmd_check() {
  local dir rows now name type owner repo lastmod rev ref age failed=0 checked main_rev any_channel
  now=$(now_epoch)
  for dir in "${flake_dirs[@]}"; do
    use_settings "${dir}"
    lock_path_of "${dir}" >/dev/null
    rows=$(read_inputs "${dir}" 0)
    checked=0
    any_channel=0
    main_rev=""
    while IFS=$'\t' read -r name _ _ _ _ rev _; do
      if [[ ${name} == nixpkgs ]]; then
        main_rev=${rev}
      fi
    done <<<"${rows}"
    printf '%s==> %s の pin の古さ (下限 %s 日。%s)%s\n' \
      "${c_cyan}" "${dir}" "${min_age_days}" "${setting_desc}" "${c_reset}"
    if [[ ${min_age_days} -eq 0 ]]; then
      note '下限 0 なので常に通ります。'
    fi
    while IFS=$'\t' read -r name type owner repo lastmod rev ref; do
      [[ -n ${name} ]] || continue
      undash type owner repo rev ref
      classify_input "${name}" "${type}" "${owner}" "${repo}" "${ref}"
      [[ ${input_kind} != skip ]] || continue
      checked=$((checked + 1))
      if [[ ${input_kind} == channel ]]; then
        any_channel=1
      fi
      if [[ -z ${lastmod} || ${lastmod} == 0 ]]; then
        die "${dir}/flake.lock から ${name} の lastModified が読めませんでした。"
      fi
      age=$(age_days "${now}" "${lastmod}")
      if [[ ${age} -ge ${min_age_days} ]]; then
        printf '  %-14s commit %s / %s 日前  OK\n' \
          "${name}" "$(time_label "${lastmod}")" "${age}"
      elif [[ ${input_kind} == channel ]] && allowed "${name}" "${lastmod}" "${rev}" "${main_rev}"; then
        printf '  %-14s commit %s / %s 日前  OK (%s)\n' \
          "${name}" "$(time_label "${lastmod}")" "${age}" "${allowed_by}"
      else
        printf '  %-14s commit %s / %s 日前  %sNG%s\n' \
          "${name}" "$(time_label "${lastmod}")" "${age}" "${c_red}" "${c_reset}"
        failed=1
      fi
    done <<<"${rows}"
    if [[ ${checked} -eq 0 ]]; then
      warn "${dir}: 判定できる input がありませんでした (github 以外か follows だけ)。"
    fi
    # 消し時は、ほかの repo では CI の出力にしか出せない (dotfiles は home の評価も警告する) ので、ここでも出す
    if [[ ${any_channel} -eq 1 ]]; then
      note_all_exceptions "$((now - min_age_days * 86400))" 1
    fi
  done
  if [[ ${failed} -eq 1 ]]; then
    die "先端に近すぎる pin があります。
flake-lock-age.sh update で、下限日数 (見出しの行) 以上前の revision へ下げ直すこと。
セキュリティパッチのために新しい pin が要るなら、flake の隣の release-age.nix に期間付きの例外を足す
(dotfiles の nix/README.md「猶予の日数と例外」)。意図して先端を入れた (緊急の CVE 修正など) 場合は、
この失敗は意図どおりなので、そのまま記録として残すか下限を下げて再実行する。"
  fi
}

case ${cmd} in
  resolve) cmd_resolve ;;
  update) cmd_update ;;
  check) cmd_check ;;
esac
