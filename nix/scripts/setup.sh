#!/usr/bin/env bash
# shellcheck shell=bash
#
# README.md 「適用 > 新規マシンの手順」を対話的に実行する。
# 何をするかは --help を参照。
#
# ## 設計メモ
#
# - **Nix が入る前に実行される**ので、依存できるのは bash / coreutils / curl だけ。
#   jq も fzf も gum も使えない。メニューは ANSI エスケープで自前描画している。
# - macOS の /bin/bash は 3.2 なので bash 4 以降の機能 (連想配列 / mapfile /
#   ${var,,} / nameref) は使わない。手順表は添字配列を並べて持つ。
# - bootstrap-*.sh は glob で **自動列挙** する。スクリプトを増やしても
#   このファイルの編集は要らない (claude.nix が readDir で列挙しているのと
#   同じ方針)。説明文も各スクリプト冒頭のコメントから取るので二重管理しない。
# - 設定グループ (ADR 057・109) で off の道具の手順は飛ばす。どの道具の手順かも各スクリプト冒頭の
#   `# tool: <key> (<option>)` から取り、off かは home-manager が置く ~/.local/state/dotfiles/group.json を
#   jq なしで読む (tool_off)。実行の頭には、対象ホストのグループを 1 行出す (note_group)。switch のあとは、この PC の
#   ホストの要約 (dotfiles-private の docs/hosts/nix/<ホスト>.md と HTML 版) が今の設定と同じかを見る (check_host_summary)。
#   中で sudo を呼ぶ手順 linger (systemd の linger) は逆に、group.json の tools.linger が true のときだけ動く (tool_on)。
# - `set -e` は関数を if の条件に置くと **その中で無効になる**。手順の関数は
#   失敗しうるコマンドを必ず `|| return 1` で受けること。
# - **実行中にこのファイル自身が書き換わると挙動が混ざる**。bash はスクリプトを
#   読み進めながら実行するため、書き換え方によって次の 2 通りになる (実測):
#     同じ inode を上書き (cat > file) -> 途中から新しい内容を読む
#     unlink + 新規作成 (git checkout) -> 古い内容を読み続ける
#   git は後者なので壊れはしないが、**古いロジックで最後まで走る**。更新後の
#   bootstrap-*.sh や登録簿を古いオーケストレータが呼ぶ形になるので、
#   --self-update は pull の後 必ず exec で自分を張り替える。
# - 途中で出た警告は、最後の「結果」の後にもまとめて出す (TKT-146)。手順を止めない
#   警告は warn() で出すと、子の bootstrap-*.sh の分も DOTFILES_SETUP_WARNINGS の
#   ファイル経由で集まる。仕組みは「警告のまとめ」の節。
# - GitHub から取るところ (本体の更新の fetch と、bootstrap-*.sh の clone / 取得) は
#   git_github を通す。dotfiles.claude.gitViaGh.enable のマシンでは gh の資格情報を先に
#   試し、だめなら ssh で取り直す (TKT-221)。子の script も同じ形の git_github を持つ。
# - 実機のホストは dotfiles-private の nix/hosts/<user>@<hostname>.nix に置ける (ADR 026)。この PC の名前と
#   clone の場所は private-host.sh が決め (ここは呼ぶだけ)、ローカル flake がその clone の nix/ を読んでいれば、
#   --host が無くてもそのホストを選ぶ。clone は switch の前に取る (手順 private-fetch)。
# - 対象ホストは推測しない (ADR 027)。--host・ローカル flake のホスト・dotfiles-private のこの PC のホストのどれにも
#   当たらなければ、選べる道を出して止まる (host_undecided)。

set -eu -o pipefail

# ~/dotfiles/setup は このファイルへの symlink なので、$0 の指す先を辿って
# 実体の位置を出す。辿らないと nix_dir が ~ になる。
# macOS の readlink には -f が無いので手で辿る。
resolve_dir() {
  local src=$1 dir
  while [[ -L ${src} ]]; do
    dir=$(
      cd -P -- "$(dirname -- "${src}")" &>/dev/null
      pwd
    )
    src=$(readlink -- "${src}")
    case ${src} in
      /*) ;;
      *) src="${dir}/${src}" ;;
    esac
  done
  cd -P -- "$(dirname -- "${src}")" &>/dev/null
  pwd
}

script_dir=$(resolve_dir "$0")
nix_dir=$(dirname "${script_dir}")
repo_dir=$(dirname "${nix_dir}")
hosts_file="${nix_dir}/hosts/default.nix"

# 実行に使う flake。ローカル flake (~/dotfiles) があればそちらを優先する。
# 登録簿のホスト (型と sandbox) はどちらからでも引けるが、dotfiles-private に登録したホストと、
# ローカル flake に足したホスト (tmp など) はローカル flake にしか無い。ローカル flake が無い
# マシンでは本体の flake に落ちる。詳細は setup-local-flake.sh の冒頭を参照。
local_dir=${DOTFILES_LOCAL_DIR:-${HOME}/dotfiles}
if [[ -f ${local_dir}/flake.nix ]]; then
  flake_dir=${local_dir}
else
  flake_dir=${nix_dir}
fi

dry_run=0
host=""
# 対象ホストをどう決めたか: option (--host)・env (DOTFILES_HOST)・local (ローカル flake のホスト)・
# private (dotfiles-private に登録したこの PC のホスト)・menu (h で選んだ)。決まっていなければ空 (推測はしない。
# ADR 027)。--which-host の出力と、登録と違うホストを選んだときの警告に使う
host_source=""
mode=""
steps_arg=""
nix_installer_args=${NIX_INSTALLER_ARGS:-install}

# home-manager switch に付ける `-b <拡張子>`。空文字なら付けない。
#
# ~/.bashrc / ~/.profile などが **実ファイルとして先に在る**とき、
# home-manager は勝手に消さずに switch を中断する。`-b` はそれらを
# <名前>.<拡張子> へ退避してから置き換える。付けるかどうかは好みが分かれる
# (退避ファイルが増えるのを嫌う人もいる) ので、こちらで決め打ちにせず
# メニューの `b` / --backup / --no-backup / DOTFILES_BACKUP_EXT で選ばせる。
backup_ext=""
backup_ext_default="backup"
# 明示的に決めたか。決めていないまま switch を実行しようとしていて、かつ
# 中断しそうなファイルが見つかったときだけメニューで訊く (下の ask_backup)。
backup_chosen=0
if [[ -n ${DOTFILES_BACKUP_EXT+x} ]]; then
  backup_ext=${DOTFILES_BACKUP_EXT}
  backup_chosen=1
fi

# --self-update: 手順を実行する前に本体リポジトリを git で最新にする。
# exec で自分を張り替えたかどうかは環境変数で子に伝える (二重更新の防止)。
self_update=0
self_update_main=0
self_updated=${DOTFILES_SETUP_SELF_UPDATED:-0}

# --flake-update / メニューの f。本体の flake.lock (nixpkgs / home-manager) を
# 更新する手順を、プリセットや --steps で選んだものに **足す**。
#
# 「本体の checkout」(--self-update) とは別軸の更新なので独立させてある。
# こちらは手順表に載せてあるので、実行順 (switch の直前) と --dry-run と
# 結果一覧はそのまま効く。プリセットには入れない: nixpkgs を上げるのは重く、
# 壊れうる操作なので、`--update` が黙って行うべきではない。
#
# 上げ先は先端ではなく「公開から一定日数が経った revision」。決めているのは
# flake-lock-age.sh 側で、ここはその手順を選択へ足すかどうかだけを持つ。
flake_update=0
# upstream より何 commit 遅れているか。空なら判らない (git が無い等)。
# ヘッダの表示に使う。起動時に一度だけ数える (再描画のたびに git を呼ばない)。
repo_behind_count=""

# 途中で出た警告を溜めるディレクトリ (「警告のまとめ」の節)。main で作る。
# 外から渡された DOTFILES_SETUP_WARNINGS は使わない (どの区切りのファイルかは自分で決める)。
warn_dir=""
unset DOTFILES_SETUP_WARNINGS

# git_github (本体の更新の fetch) が取れなかったときの案内 (警告の続きの行に添える)
git_github_hint=""

usage() {
  cat <<'EOS'
README.md 「適用 > 新規マシンの手順」を対話的に実行する。

使い方 (~/dotfiles/setup は このスクリプトへの symlink):
  setup.sh                 メニューを出す (既定)
  setup.sh --new-machine   「新しいマシン適用」をそのまま実行
  setup.sh --update        「既存マシン更新」をそのまま実行 (switch + 冪等な手順)
  setup.sh --steps a,b,c   指定した手順だけ実行 (id は --list で確認)
  setup.sh --list          手順の一覧を出す
  setup.sh --self-update       本体と skill などの clone を git で最新にしてから続ける (下記)
  setup.sh --self-update-only  本体と skill などの clone の更新だけを行って終了する (下記)
  setup.sh --main              --self-update / --self-update-only の追従先を origin/dist/ready でなく origin/main 先端にする
  setup.sh --flake-update  「flake.lock を更新」を手順に足す (下記)
  setup.sh --host <名前>   対象ホスト (既定は下の順で決める。決まらなければ止まる)
  setup.sh --which-host    対象ホストと決め方 (タブ区切り) を出して終わる
  setup.sh --dry-run       実行せず、走るコマンドを表示するだけ
  setup.sh --version       dotfiles の版番号 (VERSION) を出して終わる
  setup.sh -h, --help      これ

対象ホストの決め方 (--host / DOTFILES_HOST が無いとき):
  1. ~/dotfiles/flake.nix が定義しているホスト (tmp など。登録簿を上書きする側)
  2. dotfiles-private に登録したこの PC のホスト (nix/hosts/<user>@<短い hostname>.nix。
     ローカル flake の inputs.dotfiles-private がその clone の nix/ を指すときだけ)

  1 を先に見るので、ローカル flake に足したホスト (tmp など) がそのまま既定に
  なる。複数書いてあるときは一番上のものを採る。SSH 鍵も gh のログインもまだの新しい
  WSL の PC は、setup-local-flake.sh --initial で初期用のホスト initial を 1 に書き、
  登録して merge したら setup-local-flake.sh --force で外す。2 は登録した PC の値の全部を
  持つホストで、登録した PC では --host を付けなくてよい (pjp-dotfiles-register-host
  skill)。どちらも無ければ推測せずに止まり、選べる道 (この PC を dotfiles-private に
  登録する・~/dotfiles/flake.nix に tmp を足す・--host <型> を付ける) を出す (ADR 027)。
  手順 private-fetch・local-flake のあとで決まりうるときは、その手順のあとで決め直し、
  決まらなければ switch の頭で止まる。--host / DOTFILES_HOST で登録と違うホストを
  選ぶと、そのことを警告する (止めない)。

dotfiles-private (private な repo) の取得:
  「既存マシン更新」と「新しいマシン適用」は、switch の前に clone を取得して
  fast-forward する (手順 private-fetch。登録したホストを switch に間に合わせる)。
  clone がまだ無ければ何もせず、switch のあとの bootstrap-dotfiles-private が作る。
  取れなくても止めない (手元の clone で評価する)。

既存ファイル (~/.bashrc / ~/.profile など) の扱い:
  setup.sh --backup          <名前>.backup へ退避してから置き換える (-b backup)
  setup.sh --backup=<拡張子> 退避先の拡張子を変える (既定: backup)
  setup.sh --no-backup       退避しない (既定。衝突すると switch が中断する)

  指定が無いときは、中断しそうなファイルが在ればメニューで訊く。

本体の更新 (このファイルは本体への symlink なので、更新 = 本体の git pull):
  setup.sh --self-update                 fetch -> fast-forward -> 新しい自分で続行
  setup.sh --self-update-only            本体と clone の更新だけを行って終了 (非対話でも動く)
  setup.sh --self-update --update        最新にしてから home-manager switch
  setup.sh --self-update --main --update origin/main 先端を追ってから switch

  main ブランチ (upstream が origin/main) にいるときは、全 OS でバイナリ公開済みの commit に
  揃えるため既定で origin/dist/ready を追う (--main を付けると origin/main 先端を追う。
  リモートに dist/ready が無ければ自動で origin/main へフォールバックする)。
  ローカル main が origin/dist/ready より先行しているだけなら警告にせず最新として続ける。
  未 commit の変更 / detached HEAD / upstream 無し / fast-forward できない (分岐)
  ときは警告だけ出して何もしない (本体は開発対象でもあるため)。
  flake.lock はここでは扱わない (別軸なので下の --flake-update)。
  dotfiles.claude.gitViaGh.enable のマシンでは、origin が GitHub の ssh の URL なら
  fetch を gh の資格情報 (git gh) で先に試し、だめなら ssh で取り直す
  (bootstrap の clone / 取得も同じ。https の origin は今までどおり git で取る)。

  本体に続けて (更新できたら新しい setup.sh で)、次の clone も同じ扱いで取る・進める
  (配る手順の取得の部分を呼ぶ。警告は [clone の更新] でまとめに載る):
    dotfiles-private                clone があるときだけ fetch -> fast-forward
    agent-skills-private (旧 claude-skills)
                                    clone があるときだけ (privateSkills が off なら見ない)
    agent-skills                    無ければ HTTPS で clone (claude・agy・codex がどれも off なら見ない)
  skill を配り直すのは --update (手順 bootstrap-agent-skills・bootstrap-claude-skills)。

依存の更新 (nixpkgs / home-manager):
  setup.sh --flake-update --update   flake.lock を更新してから switch
  setup.sh --steps flake-update      更新だけ

  更新するのは **本体の** nix/flake.lock (~/dotfiles 側は path: 入力を追うだけ)。
  追跡されているファイルを書き換えるので、動作を確認したら commit する。
  未 commit のままだと --self-update / u は本体を更新しなくなる。

  取るのは先端ではなく **公開から猶予の日数 (既定 7) 以上経った revision**。出たばかりの
  ものを掴まないための遅延で、npm / pnpm の minimumReleaseAge に相当する。普段の日数と
  期間付きの例外は nix/release-age.nix に書く。その場だけ変えるなら
  DOTFILES_MIN_RELEASE_AGE_DAYS (0 で遅延なし = 先端)。

メニューの操作:
  ↑/↓ (j/k) 移動   Space 選択の切替   Enter 決定/実行   q 戻る/中止
  h 対象ホストの変更   b 既存ファイルの退避   a 全選択   n 全解除
  u 本体の更新 (--self-update)   f 依存の更新 (--flake-update)

環境変数:
  DOTFILES_HOST        --host と同じ
  DOTFILES_LOCAL_DIR   ローカル flake の場所 (既定: ~/dotfiles)
  DOTFILES_PRIVATE_DIR dotfiles-private の clone の場所 (既定: $(ghq root)/github.com/pollenjp/dotfiles-private)
  DOTFILES_BACKUP_EXT  --backup=<拡張子> と同じ。空文字なら --no-backup と同じ
  DOTFILES_MIN_RELEASE_AGE_DAYS
                       flake.lock に入れる revision の下限日数 (既定は nix/release-age.nix
                       の minimumReleaseAgeDays)。0 で遅延なし = 先端を取る
  NIX_INSTALLER_ARGS   Determinate Systems インストーラへの引数 (既定: install)
                       systemd の無いコンテナでは "install linux --init none"
  NO_COLOR             色を付けない
EOS
}

##############
# 表示の道具 #
##############

if [[ -t 1 && -z ${NO_COLOR:-} ]]; then
  c_reset=$'\033[0m'
  c_bold=$'\033[1m'
  c_dim=$'\033[2m'
  c_cyan=$'\033[36m'
  c_green=$'\033[32m'
  c_yellow=$'\033[33m'
  c_red=$'\033[31m'
  c_warn=$'\033[1;33m'
else
  c_reset=""
  c_bold=""
  c_dim=""
  c_cyan=""
  c_green=""
  c_yellow=""
  c_red=""
  c_warn=""
fi

hr() {
  printf '%s────────────────────────────────────────────────────────%s\n' "${c_dim}" "${c_reset}"
}

note() {
  printf '  %s%s%s\n' "${c_dim}" "$*" "${c_reset}"
}

# 手順を止めない警告を出す。引数は 1 つが 1 行で、2 つ目からは字下げした続きの行になる。
# 最後の「警告のまとめ」にも同じ行を残す (summary_warn)。
warn() {
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  printf '%s!! %s%s\n' "${c_yellow}" "${text//${nl}/${nl}   }" "${c_reset}" >&2
  summary_warn "$@"
}

# 最後の「警告のまとめ」にだけ警告を残す (その場には出さない。引数は warn と同じ)。
# DOTFILES_SETUP_WARNINGS が指すファイルへ足す。子の bootstrap-*.sh も同じ形の
# warn() / summary_warn() を持ち、同じ変数のファイルへ足す (「警告のまとめ」の節)。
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

have() {
  command -v "$1" &>/dev/null
}

# 実行するコマンドを見せてから実行する。--dry-run では見せるだけ。
run() {
  local a shown=""
  for a in "$@"; do
    # 表示専用のクォート。sh -c に渡すパイプ入りの文字列が
    # 1 引数だと分かるようにするためだけのもの。
    case ${a} in
      *[[:space:]\|\&\;]*) shown="${shown} '${a}'" ;;
      *) shown="${shown} ${a}" ;;
    esac
  done
  printf '%s+%s%s\n' "${c_cyan}" "${shown}" "${c_reset}"
  if [[ ${dry_run} == 1 ]]; then
    return 0
  fi
  "$@"
}

# GitHub と通信する git (clone / fetch) を流す。引数は git の引数そのまま (git_github -C <dir> fetch など)。
#
# dotfiles.claude.gitViaGh.enable のマシン (~/.local/state/dotfiles/git-via-gh.json の enable が true) では、
# gh の資格情報 (git gh。HTTPS) で先に試し、gh か git-gh が無い・gh が github.com にログインしていない・
# git gh で取れないときだけ git (ssh。ssh-agent) で流す (TKT-221)。どの経路で取ったかを 1 行出し、gh で
# 取れず ssh で取れたときは警告する (gh の token が切れていると Claude の git も通らないため)。
# 取れなければ git の終了コードを返し、呼び元の警告に添える案内を git_github_hint に入れる。
#
# setup.sh と bootstrap-*.sh に同じ形で持つ (nix/tests/git-github-helpers.test.sh が本文の一致を見る)。
# setup.sh は Nix より前にも走るので、状態ファイルは jq を使わずに読む (bash 3.2 でも動く書き方)。
git_github() {
  local state="${HOME}/.local/state/dotfiles/git-via-gh.json" json="" rc=0
  git_github_hint=""
  if [[ -r ${state} ]]; then
    json=$(<"${state}") || json=""
  fi
  if ! [[ ${json} =~ \"enable\"[[:space:]]*:[[:space:]]*true ]]; then
    git "$@" || rc=$?
    if ((rc != 0)); then
      git_github_hint="SSH 鍵 (ssh-agent) で取れませんでした。疎通は ssh -T git@github.com で確かめられます。"
    fi
    return "${rc}"
  fi
  if ! command -v gh &>/dev/null || ! command -v git-gh &>/dev/null; then
    printf '  %s\n' "gh (git gh) が見つからないので、ssh (ssh-agent) で取ります。"
  elif ! gh auth token --hostname github.com &>/dev/null; then
    printf '  %s\n' "gh が github.com にログインしていないので、ssh (ssh-agent) で取ります。"
  else
    git gh "$@" || rc=$?
    if ((rc == 0)); then
      printf '  %s\n' "gh の資格情報 (HTTPS) で取りました。"
      return 0
    fi
    printf '  %s\n' "gh の資格情報では取れませんでした。ssh (ssh-agent) で取り直します。"
    rc=0
    git "$@" || rc=$?
    if ((rc == 0)); then
      warn "gh の資格情報では取れず、ssh (ssh-agent) で取りました。" \
        "gh の token が切れていると Claude の git (gitViaGh) も通りません。gh auth status で確かめてください。"
      return 0
    fi
    git_github_hint="gh の資格情報でも SSH 鍵 (ssh-agent) でも取れませんでした。gh auth status と ssh -T git@github.com で確かめてください。"
    return "${rc}"
  fi
  git "$@" || rc=$?
  if ((rc != 0)); then
    git_github_hint="gh が使えず、SSH 鍵 (ssh-agent) でも取れませんでした。gh auth login --web -h github.com -p https -s workflow でログインすれば ssh-agent なしで取れます (Authenticate Git の問いは n)。"
  fi
  return "${rc}"
}

##########
# 手順表 #
##########

step_ids=()
step_labels=()
step_notes=()
step_kinds=()  # step | group  (group は実行されない見出し行)
step_depths=() # 0 | 1
step_tools=()  # 設定グループで飛ばす道具 (bootstrap-*.sh の `# tool:` の行の残り。空ならいつも流す)

add_step() {
  step_ids+=("$1")
  step_labels+=("$2")
  step_notes+=("$3")
  step_kinds+=("$4")
  step_depths+=("$5")
  step_tools+=("${6-}")
}

# bootstrap-*.sh 冒頭のコメントから説明の 1 行目を取り出す。
# メニューの説明をスクリプト側と二重に持たないため。
script_summary() {
  awk '
    /^#!/           { next }
    /^# shellcheck/ { next }
    /^#[ \t]*$/     { next }
    /^#/            { sub(/^#[ \t]?/, ""); print; exit }
                    { exit }
  ' "$1"
}

# bootstrap-*.sh 冒頭の `# order: <数値>` を読む。書いていなければ 50。
#
# 実行順は既定では glob 順 (辞書順) だが、それでは表せない依存がある。
# bootstrap-claude-plugins は claude を要求し、その claude を入れるのは
# bootstrap-mise なので、辞書順 (mise が最後尾) では間に合わない。
#
# 順序を setup.sh 側の一覧で持つと script とで二重管理になるので、説明文
# (script_summary) と同じく **script 自身のヘッダ**から読む。書いていない
# script は 50 に落ちて従来どおり辞書順に並ぶので、増やすときに意識は要らない。
#
# NOTE: 説明の 1 行目より **後ろ** に書くこと。先頭に置くと script_summary が
#       それを説明として拾ってしまう。
script_order() {
  local n
  n=$(sed -n '1,40p' "$1" \
    | sed -n 's/^#[[:space:]]*order:[[:space:]]*\([0-9]\{1,\}\).*/\1/p' \
    | head -1)
  printf '%s' "${n:-50}"
}

# bootstrap-*.sh 冒頭 (40 行) の `# tool: <key> (<option>)` の行の残りを出す (無ければ空)。設定グループ (ADR 057) で
# その道具が off のホストでは、手順を流さずに飛ばす (下の tool_off・run_step)。order と同じく script 自身のヘッダに書く。
# key は ~/.local/state/dotfiles/group.json の tools のキー (nix/lib/groups.nix の表の key)。
#
# NOTE: order と同じく、説明の 1 行目より **後ろ** に書くこと。
script_tool() {
  awk 'NR > 40 { exit } sub(/^#[[:space:]]*tool:[[:space:]]*/, "") { print; exit }' "$1"
}

add_step nix-install \
  'Nix をインストール' \
  '手順 1。Determinate Systems 版 (flakes が最初から有効)。既にあれば飛ばす。' \
  step 0

add_step preflight-unlink \
  './nix/scripts/preflight-unlink.sh' \
  '手順 2。main.bash setup が張った symlink を外す。忘れると switch が中断する。' \
  step 0

add_step private-fetch \
  'dotfiles-private を取得 (switch の前)' \
  '手順 2.4。clone があれば取得して fast-forward し、登録したホスト (nix/hosts/) を switch に間に合わせる。clone が無ければ何もしない (switch のあとの bootstrap-dotfiles-private が作る)。取れなくても止めない。' \
  step 0

add_step local-flake \
  './nix/scripts/setup-local-flake.sh' \
  'ローカル flake (~/dotfiles) と setup の symlink を置く。以後の入口になる。' \
  step 0

add_step flake-update \
  'flake.lock を更新 (猶予の日数より前の revision へ)' \
  'nixpkgs / home-manager を上げる。先端は取らない。既定では入らない (f / --flake-update)。' \
  step 0

add_step switch \
  'home-manager switch' \
  '手順 3。初回は home-manager コマンドがまだ無いので nix run 経由で実行する。' \
  step 0

# switch の直後・bootstrap の前に置く。option の値は switch が置く group.json から読み、bootstrap-t3-code.sh (order 70) が
# 同じ実行の中で linger を確かめる前に揃える (step_linger)
add_step linger \
  'systemd の linger を有効にする (ログアウトしても user の service を止めない)' \
  '手順 3.5。dotfiles.linger.enable (既定は herdr-core と同じ) のホストで、Linger が yes でなければ sudo loginctl enable-linger を打つ。「既存マシン更新」にも入る。sudo は有効でないときだけ呼ぶ。外しはしない。NixOS では打たずに nixos-config を案内する。' \
  step 0 'linger (dotfiles.linger.enable)'

add_step bootstrap \
  'bootstrap (マシンごとの初期化)' \
  '下のスクリプトをまとめて選ぶ。いずれも冪等なので「既存マシン更新」にも入る。' \
  group 0

# 手順 4 / 6 / 6.5。増えても自動でメニューに載る。
#
# 並びは script_order() (ヘッダの `# order:`)、同値なら glob 順 (辞書順)。
# sort -s で同値の入力順を保つので、order を書いていない大多数は従来どおり。
#
# NOTE: パイプで while に流すと subshell になり add_step の書き込みが消える。
#       いったん変数へ受けて here-string で渡す (bash 3.2 に mapfile は無い)。
bootstrap_sorted=$(
  for f in "${script_dir}"/bootstrap-*.sh; do
    [[ -f ${f} ]] || continue
    printf '%s\t%s\n' "$(script_order "${f}")" "${f}"
  done | sort -n -k1,1 -s
)
while IFS=$'\t' read -r _ f; do
  [[ -n ${f} ]] || continue
  base=$(basename "${f}")
  add_step "${base%.sh}" "./nix/scripts/${base}" "$(script_summary "${f}")" step 1 "$(script_tool "${f}")"
done <<<"${bootstrap_sorted}"
unset f base bootstrap_sorted

add_step chsh \
  'ログインシェルを fish に変更' \
  '手順 7。/etc/shells への追記に sudo が要る。必要なときだけ。' \
  step 0

add_step wsl-mtu-guard \
  'WSL の eth0 の MTU を上限まで下げ続ける system の unit' \
  'dotfiles.wsl.mtuGuard の unit を /etc へ入れる / 外す。「既存マシン更新」にも入る。sudo は揃っていないときだけ呼ぶ。exe-exec-trace より前に走る。' \
  step 0

add_step exe-exec-trace \
  'WSL の .exe の起動を常時記録する system の unit' \
  'dotfiles.wsl.exeExecTrace.enable の unit を /etc へ入れる / 外す (ADR 012)。「既存マシン更新」にも入る。sudo は揃っていないときだけ呼ぶ。' \
  step 0

step_count=${#step_ids[@]}

sel=()
for ((idx = 0; idx < step_count; idx++)); do
  sel+=(0)
done
unset idx

index_of() {
  local i
  for ((i = 0; i < step_count; i++)); do
    if [[ ${step_ids[i]} == "$1" ]]; then
      printf '%d' "${i}"
      return 0
    fi
  done
  return 1
}

# group の子 (= bootstrap-*.sh) の id を並べる
child_ids() {
  local i
  for ((i = 0; i < step_count; i++)); do
    if [[ ${step_depths[i]} == 1 ]]; then
      printf '%s\n' "${step_ids[i]}"
    fi
  done
}

select_only() {
  local id i
  for ((i = 0; i < step_count; i++)); do
    sel[i]=0
  done
  for id in "$@"; do
    if ! i=$(index_of "${id}"); then
      die "そんな手順は無い: ${id}  (一覧は --list)"
    fi
    sel[i]=1
  done
}

is_selected() {
  local i
  if ! i=$(index_of "$1"); then
    return 1
  fi
  [[ ${sel[i]} == 1 ]]
}

# --flake-update / メニューの f を選択へ反映する。
#
# select_only が他を全部落とすので、プリセットや --steps を当てた **後** に呼ぶ。
# 足すだけで、外しはしない (カスタム画面で手で入れたものを消さないため)。
apply_flake_update_opt() {
  local i
  if [[ ${flake_update} != 1 ]]; then
    return 0
  fi
  i=$(index_of flake-update) || return 0
  sel[i]=1
}

apply_preset() {
  local ids=() id
  case $1 in
    new-machine)
      # 手順 1 → 2 → 2.4 → 2.5 → 3 → 4/6。
      # 手順 7 (chsh) は README でも「必要なら」なので既定では入れない。
      # private-fetch は local-flake より前に置く (clone があれば、雛形がその nix/ を指す)。
      ids=(nix-install preflight-unlink private-fetch local-flake switch)
      while IFS= read -r id; do
        ids+=("${id}")
      done < <(child_ids)
      ;;
    update)
      # README 「2 回目以降」。switch に加えて **冪等な手順を全部** 走らせる。
      #
      # bootstrap-*.sh はどれも冪等 (「既に同じなら何もしない」「既に在れば中身に
      # 触らない」) なので、毎回走らせても状態は変わらない。走らせないと、
      # スクリプトを足したときや別マシンで変えたとき (claude-skills など) に
      # そのマシンだけ取り残され、取り込むには --steps に名前を並べるしかなく、
      # 「何が増えたか」を人間が覚えている必要があった。
      #
      # exe-exec-trace も同じ理由で入れる (TKT-72。ADR 012 の追記)。入れないと、
      # トレーサを更新するたびに --steps exe-exec-trace を打ち直すことになる。wsl-mtu-guard
      # (eth0 の MTU の見張り) も同じ。どちらも中で sudo を
      # 呼ぶが、呼ぶのは unit を入れる・入れ替える・消す・止まっているのを起こすときだけで、
      # 揃っていれば (option が無効なマシンも) sudo を呼ばない。sudo がパスワードを訊けない
      # ときは飛ばし、ずれは post_notes が知らせる。手順は表の並び (wsl-mtu-guard が先) で
      # 走るので、トレーサが起動に失敗して setup が止まっても、見張りは入れ替わっている。
      #
      # linger (systemd の linger。dotfiles.linger.enable) も同じ理由で入れる。中で sudo を呼ぶが、呼ぶのは linger が有効で
      # ないときだけで、有効なら (option が off のマシンも) 呼ばない。sudo を訊けないとき・打てなかったときは飛ばし、
      # ずれは post_notes が知らせる (bootstrap の前に走るので、ここで止めない)。
      #
      # 入れていないのは、冪等でないか ここでは有害なもの:
      #
      #   nix-install       既にあれば飛ばすだけ。足しても何も起きない
      #   preflight-unlink  **home-manager 自身が張った symlink まで外す**
      #                     (対象パスの symlink を無条件に unlink する)。
      #                     旧 main.bash からの移行用で、switch 済みのマシンで
      #                     繰り返すものではない
      #   local-flake       ~/dotfiles/setup を **実行元の checkout** へ張り直す。
      #                     worktree から走らせると symlink がそちらを向いて、
      #                     worktree を消した後に dangling で残る。ghq の決める
      #                     パス外では exit 1 になり、後続まで巻き添えにする
      #   chsh              sudo が要る。README でも「必要なら」
      #
      # private-fetch (dotfiles-private の取得) は switch の前に入れる (ADR 026)。登録したホストの値を
      # 直して push したあと、--update 1 回でその値で switch させるため。clone が無ければ何もしない。
      #
      # 外したいときは「カスタム」か --steps で選び直す。
      ids=(private-fetch switch linger)
      while IFS= read -r id; do
        ids+=("${id}")
      done < <(child_ids)
      ids+=(wsl-mtu-guard exe-exec-trace)
      ;;
    *) die "unknown preset: $1" ;;
  esac
  select_only "${ids[@]}"
  # どちらのプリセットにも flake-update は入れていない。足すのはこの後。
  # メニューのプレビュー (preview_preset) もここを通るので、f を押すと
  # 「実行される手順」にそのまま現れる。
  apply_flake_update_opt
}

# 選択されている手順の添字を **手順表の並び順** で返す。
# 手順には順序の依存があるので、選んだ順ではなく定義順に実行する。
selected_indexes() {
  local i
  for ((i = 0; i < step_count; i++)); do
    if [[ ${step_kinds[i]} == group ]]; then
      continue
    fi
    if [[ ${sel[i]} == 1 ]]; then
      printf '%d\n' "${i}"
    fi
  done
}

list_steps() {
  local i
  printf '%s手順の id (--steps に渡せる)%s\n' "${c_bold}" "${c_reset}"
  for ((i = 0; i < step_count; i++)); do
    if [[ ${step_kinds[i]} == group ]]; then
      continue
    fi
    printf '  %-24s %s\n' "${step_ids[i]}" "${step_labels[i]}"
  done
}

##########
# ホスト #
##########

# `<名前> = mkHome {` / `"<名前>" = dotfiles.lib.mkHome {` の左辺を取り出す。
# 修飾子 (dotfiles.lib.) が付くのはローカル flake 側の書き方。
# 行頭が # の行は拾わないので、雛形のコメント例は出てこない。
parse_hosts() {
  [[ -f $1 ]] || return 0
  sed -n \
    -e 's/^[[:space:]]*"\([^"]*\)"[[:space:]]*=[[:space:]]*[A-Za-z0-9_.]*mkHome.*/\1/p' \
    -e 's/^[[:space:]]*\([A-Za-z_][A-Za-z0-9_-]*\)[[:space:]]*=[[:space:]]*[A-Za-z0-9_.]*mkHome.*/\1/p' \
    "$1"
}

# ローカル flake (~/dotfiles/flake.nix) が定義しているホスト。
#
# あちらは `dotfiles.homeConfigurations // privateHosts // { ... }` (前の雛形は
# `dotfiles.lib.hostsWith [ local ] // ...`) なので、ここに出る名前は
# **登録簿に無い、または登録簿を上書きしているホスト**である。
# ローカル flake が無いマシン (本体の flake を直接指している) では空。
local_flake_hosts() {
  if [[ ${flake_dir} == "${nix_dir}" ]]; then
    return 0
  fi
  parse_hosts "${flake_dir}/flake.nix" | grep -vx 'sandbox' | awk '!seen[$0]++' || true
}

##############################
# dotfiles-private のホスト   #
##############################

# 実機のホストは dotfiles-private の nix/hosts/<user>@<短い hostname>.nix に置ける (ADR 026)。ローカル flake の
# 雛形はその clone の nix/ を path: の入力 (inputs.dotfiles-private) に取り、dotfiles.lib.privateHosts で
# 登録簿のホストに重ねる。clone の無かったマシンでは、同じ入力が本体の空の stub (nix/private-stub) を指す。
#
# この PC の名前 (<user>@<短い hostname>) と clone の場所は private-host.sh が決める (登録の skill の script と
# 同じ名前になるように)。起動時に 1 回だけ呼ぶ (private_init)。private-host.sh は bash と uname だけで動くので、
# Nix を入れる前でも呼べる。無ければ (古い checkout から写したなど) 両方とも空で、dotfiles-private は見ない。
private_host_name=""
private_clone=""
private_init() {
  local tool="${script_dir}/private-host.sh"
  [[ -f ${tool} ]] || return 0
  private_host_name=$("${BASH}" "${tool}" name 2>/dev/null) || private_host_name=""
  private_clone=$("${BASH}" "${tool}" dir 2>/dev/null) || private_clone=""
}

# ローカル flake の dotfiles-private の入力 (inputs.dotfiles-private.url = "path:…") の指す先。無ければ空
local_flake_private_input() {
  local p
  [[ ${flake_dir} != "${nix_dir}" ]] || return 0
  p=$(sed -n 's|^[[:space:]]*inputs\.dotfiles-private\.url[[:space:]]*=[[:space:]]*"path:\([^"]*\)".*|\1|p' \
    "${flake_dir}/flake.nix" 2>/dev/null) || p=""
  printf '%s' "${p%%$'\n'*}"
}

# ローカル flake が dotfiles-private の clone の nix/ を読んでいるか (入力がその nix/ を指し、そこがある)。
# 本体の stub や、別の場所を指していれば読んでいない
local_flake_reads_private() {
  local p
  [[ -n ${private_clone} && -d ${private_clone}/nix ]] || return 1
  p=$(local_flake_private_input)
  [[ -n ${p} && -d ${p} ]] || return 1
  [[ $(cd -P -- "${p}" && pwd) == "$(cd -P -- "${private_clone}/nix" && pwd)" ]]
}

# ローカル flake の dotfiles-private の入力の状態 (案内に使う)
private_input_state() {
  local p
  p=$(local_flake_private_input)
  case ${p} in
    "") printf '入力が無い (前の雛形)' ;;
    */private-stub) printf '本体の空の stub を指している' ;;
    *) printf '%s を指している' "${p}" ;;
  esac
}

# clone の nix/hosts/ にあるホスト (ファイル名から .nix を除いたもの)。ローカル flake が読んでいるかは問わない
private_clone_hosts() {
  local f
  [[ -n ${private_clone} ]] || return 0
  for f in "${private_clone}"/nix/hosts/*.nix; do
    [[ -f ${f} ]] || continue
    f=${f##*/}
    printf '%s\n' "${f%.nix}"
  done
}

# 選べる dotfiles-private のホスト (ローカル flake が clone の nix/ を読んでいるときだけ)
private_hosts() {
  local_flake_reads_private || return 0
  private_clone_hosts
}

# この PC のホストのファイル (nix/hosts/<この PC の名前>.nix) が clone にあるか (ローカル flake が読んでいるかは問わない)
this_pc_in_private() {
  [[ -n ${private_host_name} && -n ${private_clone} && -f ${private_clone}/nix/hosts/${private_host_name}.nix ]]
}

# 選べる登録名を並べる。
#
# 本体の登録簿だけでなく **dotfiles-private に登録したホスト** (ローカル flake が clone の nix/ を
# 読んでいるとき) と **ローカル flake (~/dotfiles/flake.nix) の追加分も** 見る。見ないと、そこにだけ
# あるホストがメニューに出ず、--host で指定しても「登録されていません」で弾かれる。
#
# 手順 1 の前に呼ぶので nix には頼れず、sed とファイル名で拾う。
# sandbox は検証専用なので外す。
list_hosts() {
  {
    parse_hosts "${hosts_file}"
    private_hosts
    local_flake_hosts
  } | grep -vx 'sandbox' | awk '!seen[$0]++' || true
}

# いま選んでいるホストを定義している場所: local (ローカル flake)・private (dotfiles-private)・空 (登録簿)。
# 表示にだけ使う。ローカル flake は dotfiles-private と登録簿を // で上書きするので、その順に見る
host_origin() {
  local names
  [[ -n ${host} ]] || return 0
  names=$(local_flake_hosts)
  if grep -qxF -- "${host}" <<<"${names}"; then
    printf 'local'
    return 0
  fi
  names=$(private_hosts)
  if grep -qxF -- "${host}" <<<"${names}"; then
    printf 'private'
  fi
}

# --which-host に出す決め方
host_source_label() {
  case ${host_source} in
    option) printf -- '--host' ;;
    env) printf 'DOTFILES_HOST' ;;
    *) printf '%s' "${host_source}" ;;
  esac
}

# 対象ホストを決めて host と host_source に入れる。決められなければ 1 を返す (推測はしない。ADR 027)。
#
# 見る順は次の 2 つ。
#
#   1. ローカル flake (~/dotfiles/flake.nix) が定義しているホスト (tmp など)
#   2. dotfiles-private に登録したこの PC のホスト (nix/hosts/<user>@<短い hostname>.nix)。
#      ローカル flake が clone の nix/ を読んでいるときだけ (読んでいないと flake にそのホストが無い)
#
# 1 を先に見るのは、あちらが登録簿を `//` で **上書き** するための場所だから。
# そこに名前を書いた時点で「このマシンはこれで switch する」という意思表示に
# なっている。名前が登録簿と揃っていない (`tmp` など) だけで既定から外れると、
# 毎回 h か --host で選び直すことになる。
#
# 複数書いてあるときは **ファイルで一番上** のものを採る。順番で決まるので、
# 既定を変えたいときは行を入れ替えるだけで済む。
#
# 2 はその PC の値の全部を持つホスト。登録した PC では --host を付けなくてよい (付け忘れて汎用のホストで
# 当たるのを防ぐ。ADR 026)。どちらも無ければ決めない: 前は $USER と uname から推測していたが、推測で型の
# ホストになると、登録した PC でも値 (git の署名など) が黙って外れる (ADR 027)。止めるのは呼び元
# (host_may_resolve・host_undecided)。
detect_host() {
  local first_local
  # 1. ローカル flake。先頭の行だけ取る (パイプの先に head を置かない)
  first_local=$(local_flake_hosts)
  first_local=${first_local%%$'\n'*}
  if [[ -n ${first_local} ]]; then
    host=${first_local}
    host_source=local
    return 0
  fi

  # 2. dotfiles-private に登録したこの PC のホスト。
  if this_pc_in_private && local_flake_reads_private; then
    host=${private_host_name}
    host_source=private
    return 0
  fi
  return 1
}

# 型 (登録簿のホストから、検証専用の sandbox を除いたもの) を空白で区切って出す。止めるときの案内に使う
type_hosts() {
  local names nl=$'\n'
  names=$(parse_hosts "${hosts_file}" | grep -vx 'sandbox' | awk '!seen[$0]++' || true)
  printf '%s' "${names//${nl}/ }"
}

# 対象ホストが決まっていないとき、この実行の手順のあとの決め直し (redetect_host) で決まりうるか。
#
# 決まるのは、手順のあとに「clone にこの PC のファイルがある」と「ローカル flake がその clone の nix/ を読む」が
# そろうときだけ (ローカル flake の手で足したホストは手順では増えない: setup-local-flake.sh は既にある flake.nix を
# 書き換えず、新しく書く雛形の tmp はコメント)。
#
#   ファイル  今ある、か、private-fetch を選んでいて clone (.git) がある (取得で来うる)。ただし preflight-unlink を
#             流す実行 (--new-machine) では、取得で来うるだけのものは数えない (今あるときだけ)
#   読む      今読んでいる、か、local-flake を選んでいてローカル flake がまだ無い (この実行で clone を読む flake を置く)
#
# Nix が無い (新しいマシン) なら 1 (Nix を入れてから止めない)。clone が無ければ 1 (取得もローカル flake も登録を
# 運んでこない)。preflight-unlink は home-manager 自身が張った symlink まで外すので、そのあとで switch が止まると
# シェルの設定が消えたままになる。その実行では、決め直しで確かに決まるとき (ファイルが今ある) だけ先へ進める。
# 決まりうるなら 0 で、止めるのは switch の頭 (ensure_host_registered)
host_may_resolve() {
  local file=0 reads=0
  have nix || return 1
  [[ -n ${private_clone} && -d ${private_clone} ]] || return 1
  if this_pc_in_private; then
    file=1
  elif is_selected private-fetch && ! is_selected preflight-unlink && [[ -d ${private_clone}/.git ]]; then
    file=1
  fi
  if local_flake_reads_private || { is_selected local-flake && [[ ! -f ${local_dir}/flake.nix ]]; }; then
    reads=1
  fi
  [[ ${file} == 1 && ${reads} == 1 ]]
}

# 対象ホストが決まらないときの案内を stderr に出す (止めるのは呼び元)。ADR 027。
#   clone にこの PC のファイルがあるのにローカル flake が読んでいない   読ませ方 (今の雛形へ移す・ローカル flake を置く) と、
#                                                                    それまでの当て方 (--host <型>)
#   そうでない                                                       選べる道 3 つ (登録する・tmp を足す・--host <型>)
host_undecided() {
  local types flake_file="${flake_dir}/flake.nix"
  types=$(type_hosts)
  {
    if this_pc_in_private; then
      printf '!! 対象ホストが決まりません (dotfiles-private にこの PC のホストがありますが、ローカル flake が読んでいません)。\n'
      printf '   この PC のホスト: %s (%s/nix/hosts/%s.nix)\n' "${private_host_name}" "${private_clone}" "${private_host_name}"
      if [[ ${flake_dir} == "${nix_dir}" ]]; then
        printf '   ローカル flake がまだ無いので、置くとその clone の nix/ を読みます: --steps local-flake\n'
      else
        printf '   ローカル flake (%s) が dotfiles-private の nix/ を読んでいません (%s)。\n' "${flake_file}" "$(private_input_state)"
        printf '   読ませるには、値を引き継いで今の雛形へ移す: %s\n' "$(local_flake_migrate_cmd)"
        printf '   (コーディングエージェントなら %s の手順。値を書き足していない雛形なら %s --force で作り直してもよい)\n' \
          "$(local_flake_migrate_doc)" "${script_dir}/setup-local-flake.sh"
      fi
      printf '   それまでの間に当てるなら、--host <型> を付ける (型: %s。型には WSL・1Password の署名・Dev Tracker などの PC の値が無い)\n' \
        "${types:-登録簿にありません}"
      return 0
    fi
    printf '!! 対象ホストが決まりません (--host が無く、ローカル flake にホストが無く、dotfiles-private にこの PC のホスト %s もありません)。\n' \
      "${private_host_name:-(この PC の名前を決められない)}"
    printf '   setup はホストを推測しません (ADR 027)。次のどれかで決めてください:\n'
    printf '     1. この PC を dotfiles-private に登録する (Claude Code で pjp-dotfiles-register-host skill。登録の前の 1 回は 3 で当てる)\n'
    if [[ ${flake_dir} == "${nix_dir}" ]]; then
      printf '     2. ローカル flake を置き (--steps local-flake)、その flake.nix に tmp を足す (dotfiles-private を読めない PC。足したホストが既定の対象ホストになる)\n'
    else
      printf '     2. %s に tmp を足す (dotfiles-private を読めない PC。足したホストが既定の対象ホストになる。例は雛形のコメント)\n' "${flake_file}"
    fi
    printf '     3. --host <型> を付ける (型: %s)\n' "${types:-登録簿にありません}"
    printf '        型には WSL・1Password の署名・Dev Tracker などの PC の値が無い。それらを使う PC は 1 か 2 で値を書く\n'
    printf '     4. 新しい WSL の PC で、SSH 鍵も gh のログインもまだなら %s/setup-local-flake.sh --initial (初期用のホスト initial をローカル flake に書く)\n' \
      "${script_dir}"
  } >&2
}

ensure_host_registered() {
  local names
  if [[ -z ${host} ]]; then
    host_undecided
    return 1
  fi
  names=$(list_hosts)
  if grep -qxF -- "${host}" <<<"${names}"; then
    return 0
  fi
  warn "${host} は登録されていません (手順 0)。"
  warn "  登録簿:       ${hosts_file}"
  if [[ ${flake_dir} != "${nix_dir}" ]]; then
    warn "  ローカル追加: ${flake_dir}/flake.nix"
    # dotfiles-private の clone にはあるのに、ローカル flake がその nix/ を読んでいない
    if [[ -n ${private_clone} && -f ${private_clone}/nix/hosts/${host}.nix ]] && ! local_flake_reads_private; then
      warn "  ${host} は dotfiles-private (${private_clone}/nix/hosts/${host}.nix) にありますが、ローカル flake が dotfiles-private の nix/ を読んでいません ($(private_input_state))。" \
        "読ませるには、値を引き継いで今の雛形へ移す (dotfiles-private の入力が clone の nix/ を指す): $(local_flake_migrate_cmd)" \
        "(Claude Code なら pjp-dotfiles-register-host skill の最後の手順か、$(local_flake_migrate_doc) の手順)"
    fi
  fi
  printf '   登録済み:\n' >&2
  list_hosts | sed 's/^/     /' >&2
  return 1
}

###########################
# 既存ファイルの退避 (-b)  #
###########################

# home-manager が書くパスのうち、**先に実ファイルとして在りがち**なもの。
#
# ~/.bashrc / ~/.profile / ~/.bash_profile は programs.bash が書く。
# ディストリの初期ファイルや main.bash の追記がそのまま残っているのが普通で、
# symlink ではないので preflight-unlink.sh では外れない (外すべきものでもない。
# 中身を確認してから捨てたいファイルなので退避して残す)。
#
# この一覧は **注意書きを出すため**だけに使う。実際の判定は home-manager 自身が
# activate 時に行うので、漏れがあっても switch の挙動は変わらない。
hm_managed_paths=(
  # programs.bash
  ".bashrc"
  ".bash_profile"
  ".profile"
  # programs.fish
  ".config/fish/config.fish"
  # programs.git
  ".config/git/config"
  ".config/git/ignore"
  # programs.ssh
  ".ssh/config"
  # modules/files.nix
  ".screenrc"
  ".tmux.conf"
  ".vimrc"
  ".vim/common.vim"
  ".vim/clipboard.vim"
  ".config/starship.toml"
  ".config/nvim/init.vim"
  ".config/tmux/interactive_shell.tmux.conf"
)

# home-manager は <名前>.<拡張子> を作るので、拡張子に . や / は入れない。
# 空文字は「退避しない」の意味なので、ここには渡さない。
validate_backup_ext() {
  case ${1:?} in
    .*) die "拡張子の先頭に . は要りません (~/.bashrc.$1 になります)" ;;
    */* | *[[:space:]]*) die "退避先の拡張子に / と空白は使えません: $1" ;;
  esac
}

# 退避しないと switch が中断するパスを並べる。
#
# 数えるのは **実ファイル/実ディレクトリ**だけ。旧経路が張った symlink も
# 同じく switch を止めるが、そちらは preflight-unlink.sh が外す担当で
# 直し方が違うため、-b の判断材料には混ぜない。
clobber_paths() {
  local p full
  for p in "${hm_managed_paths[@]}"; do
    full="${HOME}/${p}"
    if [[ -e ${full} && ! -L ${full} ]]; then
      printf '%s\n' "${full}"
    fi
  done
}

# -b を付けても失敗するパス (退避先が既に在るもの) を並べる。
# home-manager は退避先を上書きしないので、残骸があると switch が止まる。
# 拡張子は引数で受ける (まだ確定していない候補についても見たいため)。
backup_collision_paths() {
  local ext=${1:?} p full
  for p in "${hm_managed_paths[@]}"; do
    full="${HOME}/${p}.${ext}"
    if [[ -e ${full} || -L ${full} ]]; then
      printf '%s\n' "${full}"
    fi
  done
}

backup_summary() {
  if [[ -n ${backup_ext} ]]; then
    printf -- '-b %s で退避する' "${backup_ext}"
  else
    printf '退避しない'
  fi
}

##############################
# 本体の更新 (--self-update) #
##############################

# ~/dotfiles/setup は本体の setup.sh への **symlink** なので、それ自体が古くなる
# ことはない。古くなるのは symlink の先、つまり本体の checkout。
# よって「setup を最新にする」= 「本体を git pull する」。
#
# ただし pull は **実行中の自分**を置き換える。git は unlink + 新規作成なので
# こちらのプロセスは古い inode を掴んだまま (= 古いロジックで最後まで走る) になり、
# 更新後の bootstrap-*.sh や登録簿を古いオーケストレータが呼ぶ形になってしまう。
# そこで pull できたら exec で自分を張り替え、続きは新しい setup.sh に任せる。
#
# 本体は開発対象でもある (path: を選んだのは commit せずに試せるから) ので、
# 勝手に動かさない条件を厳しめにしてある。いずれも警告だけ出して手順の実行は
# 続ける (オフラインでも setup は使えるべき)。
#
#   未 commit の変更がある     -> 触らない
#   detached HEAD / upstream 無し -> 触らない
#   fast-forward できない       -> 触らない (rebase か merge かの判断はしない)
#
# origin が GitHub の ssh の URL なら、fetch は git_github を通す。gitViaGh のマシンでは
# gh の資格情報で先に試すので、ssh を張り直したあとの長く続く端末の中のように SSH_AUTH_SOCK が
# 切れていても取れる (TKT-221)。https などの origin は ssh-agent に頼らないので、今までどおり
# git で取る。本体を更新して exec し直すときは、ここで出た警告 ([本体の更新]) を env で
# 新しい setup.sh へ渡す (self_update_and_reexec。「警告のまとめ」の節)。
#
# flake.lock (nixpkgs / home-manager) の更新はここでは扱わない。本体を書き換えて
# commit が要るものなので pull と衝突しやすい。README の手順どおり手で行う。

git_repo_ok() {
  have git && git -C "${repo_dir}" rev-parse --is-inside-work-tree &>/dev/null
}

# upstream より何 commit 遅れているか。判らなければ何も出さない。
#
# **fetch はしない** (起動のたびにネットワークへ出たくない) ので、最後に fetch
# した時点の話になる。ヘッダにもそう書いてある。
repo_behind() {
  local branch merge target="@{u}"
  if ! git_repo_ok; then
    return 0
  fi
  branch=$(git -C "${repo_dir}" symbolic-ref --short -q HEAD 2>/dev/null || true)
  if [[ ${self_update_main} == 0 && ${branch} == main ]]; then
    merge=$(git -C "${repo_dir}" config "branch.${branch}.merge" 2>/dev/null || true)
    if [[ ${merge} == refs/heads/main ]] \
      && git -C "${repo_dir}" rev-parse --verify --quiet "refs/remotes/origin/dist/ready^{commit}" &>/dev/null; then
      target="refs/remotes/origin/dist/ready"
    fi
  fi
  git -C "${repo_dir}" rev-list --count "HEAD..${target}" 2>/dev/null || true
}

# pull_repo 内部ヘルパ: remote から refspec を fetch する (GitHub ssh URL は git_github 経由)
fetch_repo_ref() {
  local remote=$1 refspec=$2 url=$3
  case ${url} in
    git@github.com:* | ssh://git@github.com/*)
      run git_github -C "${repo_dir}" fetch "${remote}" "${refspec}"
      ;;
    *)
      run git -C "${repo_dir}" fetch "${remote}" "${refspec}"
      ;;
  esac
}

# fetch して fast-forward できるなら進める。進めたら 0、何もしなければ 1。
pull_repo() {
  local branch remote merge behind ahead url use_ready=0 target_ref target_label
  if ! git_repo_ok; then
    warn "git の作業ツリーではないので更新できません: ${repo_dir}"
    return 1
  fi
  if ! git -C "${repo_dir}" diff --quiet \
    || ! git -C "${repo_dir}" diff --cached --quiet; then
    warn "未 commit の変更があるので本体は更新しません。自分で pull してください:" \
      "  git -C ${repo_dir} status"
    return 1
  fi
  if ! branch=$(git -C "${repo_dir}" symbolic-ref --short -q HEAD); then
    warn "detached HEAD なので本体は更新しません。"
    return 1
  fi
  if ! remote=$(git -C "${repo_dir}" config "branch.${branch}.remote"); then
    warn "${branch} に upstream が無いので本体は更新しません。"
    return 1
  fi
  merge=$(git -C "${repo_dir}" config "branch.${branch}.merge" || true)
  if [[ ${self_update_main} == 0 && ${branch} == main && ${merge} == refs/heads/main ]]; then
    use_ready=1
  fi
  # origin が GitHub の ssh の URL なら git_github を通す (gitViaGh のマシンでは gh の資格情報で先に試す。
  # bootstrap の取得と同じ)。https などの origin は ssh-agent に頼らないので、今までどおり git で取り、
  # ssh や gh の案内も付けない。URL は insteadOf で読み替える前の、設定に書いてある値で見る
  url=$(git -C "${repo_dir}" config --get "remote.${remote}.url" || true)
  if [[ ${use_ready} == 1 ]]; then
    if ! fetch_repo_ref "${remote}" "+refs/heads/dist/ready:refs/remotes/${remote}/dist/ready" "${url}"; then
      # リモートに dist/ready が無い場合 (初回移行前・テスト環境など) は origin/main へフォールバックする
      if fetch_repo_ref "${remote}" "${branch}" "${url}"; then
        note "リモートに dist/ready が無いため ${remote}/${branch} へフォールバックします。"
        use_ready=0
      else
        if [[ -n ${git_github_hint} ]]; then
          warn "fetch に失敗しました。オフラインなら無視して続けます。" "${git_github_hint}"
        else
          warn "fetch に失敗しました。オフラインなら無視して続けます。"
        fi
        return 1
      fi
    fi
  else
    if ! fetch_repo_ref "${remote}" "${branch}" "${url}"; then
      if [[ -n ${git_github_hint} ]]; then
        warn "fetch に失敗しました。オフラインなら無視して続けます。" "${git_github_hint}"
      else
        warn "fetch に失敗しました。オフラインなら無視して続けます。"
      fi
      return 1
    fi
  fi
  if [[ ${dry_run} == 1 ]]; then
    note '(--dry-run なので更新はしません)'
    return 1
  fi
  if [[ ${use_ready} == 1 ]]; then
    target_ref="refs/remotes/${remote}/dist/ready"
    target_label="dist/ready"
  else
    target_ref="@{u}"
    target_label="${branch}"
  fi
  behind=$(git -C "${repo_dir}" rev-list --count "HEAD..${target_ref}" 2>/dev/null || printf '0')
  ahead=$(git -C "${repo_dir}" rev-list --count "${target_ref}..HEAD" 2>/dev/null || printf '0')
  if [[ ${behind} == 0 ]]; then
    if [[ ${use_ready} == 1 && ${ahead} -gt 0 ]]; then
      note "本体は最新です (${branch}。dist/ready より ${ahead} commit 先行)。"
    else
      note "本体は既に最新です (${branch})。"
    fi
    return 1
  fi
  if [[ ${ahead} -gt 0 ]]; then
    warn "fast-forward できませんでした (ローカルに ${ahead} commit・${target_label} に ${behind} commit の分岐)。手で確認してください。"
    return 1
  fi
  note "${behind} commit 遅れています (${target_label})。fast-forward します。"
  if ! run git -C "${repo_dir}" merge --ff-only "${target_ref}"; then
    warn "fast-forward できませんでした (ローカルに commit がある?)。手で確認してください。"
    return 1
  fi
}

# exec で自分を張り替えるときの引数。**いま持っている状態**から組み立てる。
# メニューで選んだ対象ホストや退避の設定を引き継ぐため、元の argv は使わない。
# --self-update は渡さない (更新は済んでいる)。
rebuild_args=()
build_rebuild_args() {
  rebuild_args=()
  # 自動で決めたホスト (ローカル flake・dotfiles-private) は渡さず、新しい setup.sh の判定に任せる。
  # 渡すと --host で明示したことになり、登録と違うホストの警告の出し方が変わる。DOTFILES_HOST は env で届く
  if [[ -n ${host} && (${host_source} == option || ${host_source} == menu) ]]; then
    rebuild_args+=(--host "${host}")
  fi
  if [[ ${backup_chosen} == 1 ]]; then
    if [[ -n ${backup_ext} ]]; then
      rebuild_args+=("--backup=${backup_ext}")
    else
      rebuild_args+=(--no-backup)
    fi
  fi
  if [[ ${self_update_main} == 1 ]]; then
    rebuild_args+=(--main)
  fi
  if [[ ${flake_update} == 1 ]]; then
    rebuild_args+=(--flake-update)
  fi
  if [[ ${dry_run} == 1 ]]; then
    rebuild_args+=(--dry-run)
  fi
  case ${mode} in
    new-machine) rebuild_args+=(--new-machine) ;;
    update) rebuild_args+=(--update) ;;
    self-update-only) rebuild_args+=(--self-update-only) ;;
    steps) rebuild_args+=("--steps=${steps_arg}") ;;
    list) rebuild_args+=(--list) ;;
    which-host) rebuild_args+=(--which-host) ;;
  esac
}

# 本体を更新し、更新できたら新しい自分へ exec する (戻ってこない)。
# 更新しなかった / できなかったときだけ 1 を返して呼び元に戻る。
self_update_and_reexec() {
  if [[ ${self_updated} == 1 ]]; then
    note 'この実行では既に本体を更新しています。'
    return 1
  fi
  printf '\n%s==> 本体を更新 (%s)%s\n' "${c_bold}" "${repo_dir}" "${c_reset}"
  # 更新しなかった理由 (未 commit の変更など) は、まとめでは [本体の更新] として出す。
  # 手順より前に出るので、いちばん流れやすい。
  warn_context self-update
  if ! pull_repo; then
    warn_context ""
    # fetch だけ通っていることがあるので数え直す
    repo_behind_count=$(repo_behind)
    return 1
  fi
  warn_context ""
  # 更新で自分が移動・改名されていると exec できない ($0 が ~/dotfiles/setup の
  # ような symlink なら宙に浮く)。ここで古いまま続けると「新しい checkout を
  # 古いオーケストレータが回す」形になるので、続行せず止める。
  if [[ ! -x $0 ]]; then
    die "本体は更新しましたが $0 が実行できなくなりました。${repo_dir} から実行し直してください。"
  fi
  build_rebuild_args
  note '新しい setup.sh で続けます。'
  # 更新の途中で出た警告 (fetch を gh の資格情報で取れず ssh で取ったときなど。TKT-221) は、
  # 新しい setup.sh のまとめでも [本体の更新] に載るよう、中身ごと env で渡す。受け取った側は
  # 警告を溜める場所を作った直後に書き戻し、手順には渡さない。
  if [[ -n ${warn_dir} && -s ${warn_dir}/self-update ]]; then
    DOTFILES_SETUP_SELF_UPDATE_WARNINGS=$(<"${warn_dir}/self-update")
    export DOTFILES_SETUP_SELF_UPDATE_WARNINGS
  fi
  # exec では EXIT の trap が走らないので、警告を溜める場所はここで片付ける。
  # 新しい setup.sh は自分で作り直す。
  cleanup_warnings
  export DOTFILES_SETUP_SELF_UPDATED=1
  # bash 3.2 では set -u と空配列の展開が両立しないので ${arr[@]+...} で受ける
  exec "$0" ${rebuild_args[@]+"${rebuild_args[@]}"}
}

# --self-update で、本体に続けて skill などの clone を取る・進める (Windows の dotfiles --self-update と揃える)。
#
# 本体を更新して exec し直した新しい setup.sh (DOTFILES_SETUP_SELF_UPDATED=1) か、更新しなかった (既に最新・未 commit の
# 変更など) ときはそのままの setup.sh が流す。古い setup.sh から exec された新しい setup.sh も流すので、この処理を足す前の
# 本体からでも 1 回目の --self-update から効く。取る・進めるのは、配る手順が取るのと同じ clone で、取り方も同じ
# (各 bootstrap の取得の部分をそのまま呼ぶ):
#
#   dotfiles-private      clone があるときだけ bootstrap-dotfiles-private.sh (無ければ何もしない。--update の手順
#                         bootstrap-dotfiles-private が clone する)。gitViaGh のマシンでは gh の資格情報で先に試す
#   agent-skills-private  clone があるときだけ bootstrap-claude-skills.sh --fetch-only (旧 claude-skills も。無ければ
#   (claude-skills)       private な skill を使わないホストとして何もしない)。privateSkills が off のホストでは見ない
#   agent-skills          bootstrap-agent-skills.sh --fetch-only (public なので、無ければ資格情報なしの HTTPS で clone する)。
#                         claude・agy・codex がどれも off のホストでは見ない
#
# どれも、未 commit の変更・detached・upstream 無し・fast-forward できない clone は触らずに警告し、取れなくても
# (オフライン) 止めない (本体の pull_repo と同じ扱い)。警告は [clone の更新] でまとめに載る。配るのは今までどおり
# --update の bootstrap-* (SKILL.md は写しで、scripts/・assets/ は clone を指すので、配り直すまでは古い SKILL.md と
# 新しい script が組になる)。そのため、この実行で配る手順を流さないときは、残りの手作業で --update を知らせる
# (post_notes)。--dry-run では、流すコマンドを出すだけ。1 回の実行で 1 度だけ流す (メニューの u を押し直しても)。
clones_updated=0
self_update_clones() {
  if [[ ${clones_updated} == 1 ]]; then
    return 0
  fi
  clones_updated=1
  printf '\n%s==> clone を更新 (dotfiles-private・agent-skills-private・agent-skills)%s\n' "${c_bold}" "${c_reset}"
  warn_context self-update-clones
  if [[ -z ${private_clone} || ! -d ${private_clone}/.git ]]; then
    note "dotfiles-private: clone が無い (${private_clone:-場所を決められない}) ので取らない。"
  else
    self_update_clone_script dotfiles-private bootstrap-dotfiles-private.sh
  fi
  if tool_off privateSkills; then
    note "agent-skills-private: このホストでは off (privateSkills) なので取らない。"
  else
    self_update_clone_script agent-skills-private bootstrap-claude-skills.sh --fetch-only
  fi
  if tool_off claude && tool_off agy && tool_off codex; then
    note "agent-skills: このホストでは claude・agy・codex がどれも off なので取らない。"
  else
    self_update_clone_script agent-skills bootstrap-agent-skills.sh --fetch-only
  fi
  warn_context ""
  note "skill を配り直すのは --update (手順 bootstrap-agent-skills・bootstrap-claude-skills)。"
}

# self_update_clones の 1 つ。$1: 見出しの名前、$2: script、残り: script の引数。script が無い (古い checkout から写したなど) なら
# 飛ばす。script は取れなくても 0 で終わる作りだが、落ちても止めずに警告する
self_update_clone_script() {
  local label=$1 path="${script_dir}/$2"
  shift 2
  if [[ ! -f ${path} ]]; then
    note "${label}: ${path} が無いので取らない。"
    return 0
  fi
  printf '%s-- %s%s\n' "${c_dim}" "${label}" "${c_reset}"
  if ! run "${BASH}" "${path}" "$@"; then
    warn "${label} の clone の更新が失敗しました (続けます): ${path} $*"
  fi
}

##########
# TUI    #
##########

tui_active=0

tui_begin() {
  tui_active=1
  # 代替スクリーンへ退避してカーソルを隠す。抜けると元の画面がそのまま戻る。
  printf '\033[?1049h\033[?25l'
}

tui_end() {
  if [[ ${tui_active} == 1 ]]; then
    tui_active=0
    printf '\033[?25h\033[?1049l'
  fi
}

on_exit() {
  tui_end
  cleanup_warnings
}

trap on_exit EXIT

clear_screen() {
  printf '\033[H\033[2J'
}

# read -t の小数指定は bash 4 以降。3.2 では 1 秒待ちに落とす
# (ESC 単独は使わないので実害は無い)。
esc_wait=1
if ((BASH_VERSINFO[0] >= 4)); then
  esc_wait=0.05
fi

key=""

# 押されたキーを $key に入れる。矢印キーは 3 バイトのエスケープシーケンス。
read_key() {
  local k rest
  key=""
  IFS= read -rsn1 k || return 1
  if [[ ${k} == $'\033' ]]; then
    read -rsn2 -t "${esc_wait}" rest || rest=""
    case ${rest} in
      '[A') key=up ;;
      '[B') key=down ;;
      *) key=esc ;;
    esac
    return 0
  fi
  case ${k} in
    # Enter は tty が CR を LF に変換し、それが read の区切りとして
    # 食われるので空文字になる。$'\r' は ICRNL が無い環境向けの保険。
    '' | $'\r') key=enter ;;
    ' ') key=space ;;
    *) key=${k} ;;
  esac
}

header() {
  local origin
  printf '%sdotfiles / nix セットアップ%s\n' "${c_bold}" "${c_reset}"
  note 'README.md 「適用 > 新規マシンの手順」を実行する'
  printf '\n'
  if [[ -n ${host} ]]; then
    # ローカル flake・dotfiles-private 由来なら明示する。登録簿に無い名前が既定になっていても
    # 「~/dotfiles/flake.nix に書いたから」「dotfiles-private に登録したから」と辿れるようにするため。
    case $(host_origin) in
      local) origin='ローカル flake / ' ;;
      private) origin='dotfiles-private / ' ;;
      *) origin='' ;;
    esac
    printf '  対象ホスト: %s%s%s  %s(%sh で変更)%s\n' \
      "${c_green}" "${host}" "${c_reset}" "${c_dim}" "${origin}" "${c_reset}"
  else
    printf '  対象ホスト: %s決まっていません%s  %s(h で型を選ぶか、dotfiles-private に登録する・~/dotfiles/flake.nix に tmp を足す)%s\n' \
      "${c_red}" "${c_reset}" "${c_dim}" "${c_reset}"
  fi
  if [[ -n ${backup_ext} ]]; then
    printf '  既存ファイル: %s%s%s  %s(b で変更)%s\n' \
      "${c_green}" "$(backup_summary)" "${c_reset}" "${c_dim}" "${c_reset}"
  else
    printf '  既存ファイル: %s  %s(b で変更)%s\n' \
      "$(backup_summary)" "${c_dim}" "${c_reset}"
  fi
  note "flake:      ${flake_dir}"
  if [[ ${flake_dir} != "${nix_dir}" ]]; then
    note "本体:       ${repo_dir}"
  fi
  # 遅れていないとき (と判らないとき) は出さない。u / --self-update が要るときだけ
  # 目に入れば十分なので。
  if [[ -n ${repo_behind_count} && ${repo_behind_count} != 0 ]]; then
    printf '  %s本体が %s commit 遅れ%s  %s(最後の fetch 時点。--self-update で更新)%s\n' \
      "${c_yellow}" "${repo_behind_count}" "${c_reset}" "${c_dim}" "${c_reset}"
  fi
  if [[ ${dry_run} == 1 ]]; then
    printf '  %s--dry-run: 実際には実行しません%s\n' "${c_yellow}" "${c_reset}"
  fi
  printf '\n'
}

# プリセットで実行される手順を並べる (メニュー下部のプレビュー用)
preview_preset() {
  local saved=() i n=0
  for ((i = 0; i < step_count; i++)); do
    saved+=("${sel[i]}")
  done
  apply_preset "$1"
  while IFS= read -r i; do
    n=$((n + 1))
    printf '    %d. %s\n' "${n}" "${step_labels[i]}"
  done < <(selected_indexes)
  for ((i = 0; i < step_count; i++)); do
    sel[i]=${saved[i]}
  done
}

menu_main() {
  local cursor=0 count=4 i labels=()
  labels=(
    '新しいマシン適用'
    '既存マシン更新'
    'カスタム'
    '終了'
  )
  while :; do
    clear_screen
    header
    note '↑/↓ 移動   Enter 決定   h ホスト変更   b 退避   q 中止'
    # f が ON かどうかは下のプレビューにも出るが、カスタム / 終了に
    # カーソルがあるときはプレビューが出ないので、ここでも状態を見せる。
    if [[ ${flake_update} == 1 ]]; then
      printf '  %su 本体を更新   %sf 依存を更新 [x]%s %s(flake.lock)%s\n' \
        "${c_dim}" "${c_green}" "${c_reset}" "${c_dim}" "${c_reset}"
    else
      note 'u 本体を更新   f 依存を更新 [ ] (flake.lock)'
    fi
    printf '\n'
    for ((i = 0; i < count; i++)); do
      if [[ ${i} == "${cursor}" ]]; then
        printf '  %s❯ %s%s\n' "${c_green}" "${labels[i]}" "${c_reset}"
      else
        printf '    %s\n' "${labels[i]}"
      fi
    done
    printf '\n'
    hr
    case ${cursor} in
      0)
        printf '  %s実行される手順:%s\n' "${c_dim}" "${c_reset}"
        preview_preset new-machine
        ;;
      1)
        printf '  %s実行される手順:%s\n' "${c_dim}" "${c_reset}"
        preview_preset update
        note '(bootstrap は冪等なので毎回走る。外すときは「カスタム」で)'
        ;;
      2) note '次の画面で手順を 1 つずつ選ぶ。' ;;
      3) note '何もせずに終了する。' ;;
    esac

    read_key || return 1
    case ${key} in
      up | k) cursor=$(((cursor + count - 1) % count)) ;;
      down | j) cursor=$(((cursor + 1) % count)) ;;
      h) menu_host ;;
      b) menu_backup ;;
      f)
        # u と違い、ここでは実行しない。手順表に載っているので switch の直前で
        # 走らせられる。選択への反映は apply_preset / menu_steps が行う。
        if [[ ${flake_update} == 1 ]]; then
          flake_update=0
        else
          flake_update=1
        fi
        ;;
      u)
        # 更新できれば exec して戻ってこない。できなければ元の画面へ戻す。
        # 手順の選択を持っている menu_steps では受けない (exec で消えるため)。
        tui_end
        if ! self_update_and_reexec; then
          # 本体を更新しなかったときも、clone は取る・進める (更新できたら exec した先が取る)
          self_update_clones
          # 更新しなかった理由 (dirty など) は代替スクリーンへ戻ると流れてしまう。
          # 読ませてから戻る。
          printf '\n%s何かキーを押すと戻ります。%s\n' "${c_dim}" "${c_reset}"
          read_key || true
        fi
        tui_begin
        ;;
      q) return 1 ;;
      enter)
        case ${cursor} in
          0)
            apply_preset new-machine
            ask_backup
            return 0
            ;;
          1)
            apply_preset update
            ask_backup
            return 0
            ;;
          2)
            if menu_steps; then
              ask_backup
              return 0
            fi
            ;;
          3) return 1 ;;
        esac
        ;;
    esac
  done
}

# チェックボックスの表示。group は子の状態から [x] / [-] / [ ] を決める。
checkbox_of() {
  local i=$1 on=0 off=0 j
  if [[ ${step_kinds[i]} != group ]]; then
    if [[ ${sel[i]} == 1 ]]; then
      printf '[x]'
    else
      printf '[ ]'
    fi
    return 0
  fi
  for ((j = 0; j < step_count; j++)); do
    if [[ ${step_depths[j]} != 1 ]]; then
      continue
    fi
    if [[ ${sel[j]} == 1 ]]; then
      on=$((on + 1))
    else
      off=$((off + 1))
    fi
  done
  if [[ ${on} -gt 0 && ${off} -eq 0 ]]; then
    printf '[x]'
  elif [[ ${on} -gt 0 ]]; then
    printf '[-]'
  else
    printf '[ ]'
  fi
}

toggle_at() {
  local i=$1 j all_on=1
  if [[ ${step_kinds[i]} != group ]]; then
    if [[ ${sel[i]} == 1 ]]; then
      sel[i]=0
    else
      sel[i]=1
    fi
    return 0
  fi
  # group は子をまとめて切り替える
  for ((j = 0; j < step_count; j++)); do
    if [[ ${step_depths[j]} == 1 && ${sel[j]} == 0 ]]; then
      all_on=0
    fi
  done
  for ((j = 0; j < step_count; j++)); do
    if [[ ${step_depths[j]} == 1 ]]; then
      if [[ ${all_on} == 1 ]]; then
        sel[j]=0
      else
        sel[j]=1
      fi
    fi
  done
}

set_all() {
  local i
  for ((i = 0; i < step_count; i++)); do
    sel[i]=$1
  done
}

# 手順によっては実行時に決まる値 (ホストなど) を説明に足す
note_of() {
  local i=$1 extra=""
  case ${step_ids[i]} in
    flake-update)
      # 更新するのは本体側。flake_dir (~/dotfiles) ではないことを見せる。
      printf '%s (--flake %s)' "${step_notes[i]}" "${nix_dir}"
      ;;
    private-fetch)
      printf '%s (%s)' "${step_notes[i]}" "${private_clone:-clone の場所を決められない}"
      ;;
    switch)
      if [[ -n ${backup_ext} ]]; then
        extra=" -b ${backup_ext}"
      fi
      printf '%s (--flake %s#%s%s)' \
        "${step_notes[i]}" "${flake_dir}" "${host:-<ホスト未定>}" "${extra}"
      ;;
    *) printf '%s' "${step_notes[i]}" ;;
  esac
}

menu_steps() {
  local cursor=0 i indent
  # 主メニューで f を押してから来たときに、チェックが入っていないと辻褄が合わない。
  # ここから先は sel[] が唯一の状態で、f キーは受けない (Space で切り替える)。
  apply_flake_update_opt
  while :; do
    clear_screen
    header
    note '↑/↓ 移動   Space 選択   a 全選択   n 全解除   b 退避   Enter 実行   q 戻る'
    printf '\n'
    for ((i = 0; i < step_count; i++)); do
      indent=""
      if [[ ${step_depths[i]} == 1 ]]; then
        indent="  "
      fi
      if [[ ${i} == "${cursor}" ]]; then
        printf '  %s❯ %s %s%s%s\n' \
          "${c_green}" "$(checkbox_of "${i}")" "${indent}" "${step_labels[i]}" "${c_reset}"
      else
        printf '    %s %s%s\n' "$(checkbox_of "${i}")" "${indent}" "${step_labels[i]}"
      fi
    done
    printf '\n'
    hr
    printf '  %s%s%s\n' "${c_dim}" "$(note_of "${cursor}")" "${c_reset}"

    read_key || return 1
    case ${key} in
      up | k) cursor=$(((cursor + step_count - 1) % step_count)) ;;
      down | j) cursor=$(((cursor + 1) % step_count)) ;;
      space) toggle_at "${cursor}" ;;
      a) set_all 1 ;;
      n) set_all 0 ;;
      h) menu_host ;;
      b) menu_backup ;;
      q | esc) return 1 ;;
      enter)
        if [[ -z $(selected_indexes) ]]; then
          continue
        fi
        return 0
        ;;
    esac
  done
}

menu_host() {
  local hosts=() cursor=0 i h
  while IFS= read -r h; do
    hosts+=("${h}")
  done < <(list_hosts)
  if [[ ${#hosts[@]} -eq 0 ]]; then
    return 1
  fi
  for ((i = 0; i < ${#hosts[@]}; i++)); do
    if [[ ${hosts[i]} == "${host}" ]]; then
      cursor=${i}
    fi
  done
  while :; do
    clear_screen
    header
    note '対象ホストを選ぶ   ↑/↓ 移動   Enter 決定   q 戻る'
    printf '\n'
    for ((i = 0; i < ${#hosts[@]}; i++)); do
      if [[ ${i} == "${cursor}" ]]; then
        printf '  %s❯ %s%s\n' "${c_green}" "${hosts[i]}" "${c_reset}"
      else
        printf '    %s\n' "${hosts[i]}"
      fi
    done
    printf '\n'
    hr
    note "登録簿: ${hosts_file}"
    if local_flake_reads_private; then
      note "dotfiles-private: ${private_clone}/nix/hosts/ (登録した PC のホスト)"
    fi
    if [[ ${flake_dir} != "${nix_dir}" ]]; then
      note "ローカル: ${flake_dir}/flake.nix (このマシンだけのホスト)"
    fi
    note '無いマシンは dotfiles-private に登録する (pjp-dotfiles-register-host skill) か、~/dotfiles/flake.nix に足す'

    read_key || return 1
    case ${key} in
      up | k) cursor=$(((cursor + ${#hosts[@]} - 1) % ${#hosts[@]})) ;;
      down | j) cursor=$(((cursor + 1) % ${#hosts[@]})) ;;
      q | esc) return 1 ;;
      enter)
        host=${hosts[cursor]}
        host_source=menu
        return 0
        ;;
    esac
  done
}

# 既存ファイルを退避するか (`-b <拡張子>`) を選ぶ。
#
# ~/.bashrc / ~/.profile はディストリの初期ファイルがまず在るので、新しい
# マシンではほぼ必ずここに当たる。switch が中断してから調べ直すのは手戻りなので、
# 当たりそうなときは実行前にこの画面を出す (ask_backup)。
menu_backup() {
  local cursor=0 ext i n labels=() conflicts=() collisions line
  ext=${backup_ext:-${backup_ext_default}}
  labels=(
    '退避しない'
    "-b ${ext} で退避してから置き換える"
  )
  while IFS= read -r line; do
    conflicts+=("${line}")
  done < <(clobber_paths)
  if [[ -n ${backup_ext} ]]; then
    cursor=1
  elif [[ ${backup_chosen} == 0 && ${#conflicts[@]} -gt 0 ]]; then
    # まだ決めていなくて中断しそうなら、退避する側から見せる
    cursor=1
  fi

  while :; do
    clear_screen
    header
    note '既存ファイルの扱いを選ぶ   ↑/↓ 移動   Enter 決定   q 戻る'
    printf '\n'
    for ((i = 0; i < 2; i++)); do
      if [[ ${i} == "${cursor}" ]]; then
        printf '  %s❯ %s%s\n' "${c_green}" "${labels[i]}" "${c_reset}"
      else
        printf '    %s\n' "${labels[i]}"
      fi
    done
    printf '\n'
    hr
    case ${cursor} in
      0)
        note 'home-manager は自分が作ったのではないファイルを消さないので、'
        note '下のファイルが残っていると switch はそこで中断する。'
        note '中身を確認して手で退けたい場合はこちら。'
        ;;
      1)
        note "下のファイルを <名前>.${ext} へ改名してから置き換える。"
        note '中身 (main.bash の追記など) は残るので後から見比べられる。'
        collisions=$(backup_collision_paths "${ext}")
        if [[ -n ${collisions} ]]; then
          printf '  %s!! 退避先が既にあります。上書きされないので switch は失敗します:%s\n' \
            "${c_yellow}" "${c_reset}"
          printf '%s\n' "${collisions}" | sed 's/^/       /'
          note '  先に消すか、--backup=<別の拡張子> を使う。'
        fi
        ;;
    esac
    printf '\n'
    n=${#conflicts[@]}
    if [[ ${n} -gt 0 ]]; then
      printf '  %s中断させる実ファイル (%d 件):%s\n' "${c_yellow}" "${n}" "${c_reset}"
      for ((i = 0; i < n && i < 8; i++)); do
        note "  ${conflicts[i]}"
      done
      if [[ ${n} -gt 8 ]]; then
        note "  ... 他 $((n - 8)) 件"
      fi
    else
      note '中断させる実ファイルは見つかりません (どちらでも同じ結果になる)。'
    fi

    read_key || return 1
    case ${key} in
      up | k | down | j) cursor=$(((cursor + 1) % 2)) ;;
      q | esc) return 1 ;;
      enter)
        if [[ ${cursor} == 1 ]]; then
          backup_ext=${ext}
        else
          backup_ext=""
        fi
        backup_chosen=1
        return 0
        ;;
    esac
  done
}

# switch を実行する前に、まだ決めていなければ退避の有無を訊く。
# 中断しそうなファイルが無いときは訊かない (選んでも結果が変わらない)。
ask_backup() {
  if [[ ${backup_chosen} == 1 ]] || ! is_selected switch; then
    return 0
  fi
  if [[ -z $(clobber_paths) ]]; then
    return 0
  fi
  menu_backup || true
}

##############
# 手順の中身 #
##############

# Nix インストーラは **これから起動するシェル** に PATH を通す。
# 続きの手順を同じプロセスで走らせるため profile をここで読み込む。
load_nix_profile() {
  local f
  for f in \
    /nix/var/nix/profiles/default/etc/profile.d/nix-daemon.sh \
    /nix/var/nix/profiles/default/etc/profile.d/nix.sh \
    "${HOME}/.nix-profile/etc/profile.d/nix.sh"; do
    if [[ -r ${f} ]]; then
      note ". ${f}"
      # profile スクリプトは set -eu を前提に書かれていない
      set +eu
      # shellcheck source=/dev/null
      . "${f}"
      set -eu
      return 0
    fi
  done
  return 1
}

step_nix_install() {
  if have nix; then
    note "nix は既にあります ($(command -v nix))。飛ばします。"
    return 0
  fi
  if ! have curl; then
    warn "curl がありません。先に curl を入れてください。"
    return 1
  fi
  # README 「Nix のインストール」と同じ Determinate Systems 版。
  # flakes が最初から有効なので nix.conf を自分で書かなくてよい。
  run sh -c "curl -fsSL https://install.determinate.systems/nix | sh -s -- ${nix_installer_args}" || return 1
  if [[ ${dry_run} == 1 ]]; then
    return 0
  fi
  if ! load_nix_profile; then
    warn "nix の profile スクリプトが見つかりませんでした。"
  fi
  if ! have nix; then
    warn "nix がまだ PATH にありません。ログインし直してから続きを実行してください。"
    return 1
  fi
}

step_script() {
  local path="${script_dir}/$1"
  if [[ ! -x ${path} ]]; then
    warn "実行できません: ${path}"
    return 1
  fi
  run "${path}" || return 1
}

# dotfiles-private を switch の前に取る (手順 private-fetch。ADR 026)。登録したホストの値を直して push したあと、
# --update 1 回でその値で switch させるため。
#
# clone があるときだけ bootstrap-dotfiles-private.sh を流す (取得して fast-forward する。取れなくても警告して 0 で
# 終わる)。同じ実行の後ろの手順 bootstrap-dotfiles-private は飛ばす (同じ取得を 2 回せず、取れないときの警告も
# 2 回出さない)。clone が無ければ何もせず、clone は後ろの手順に任せる (新しい PC では switch のあとに gh や鍵が
# 揃う。clone を取れない会社の PC でも、警告は今までどおり 1 回)。
private_prefetched=0
step_private_fetch() {
  if [[ -z ${private_clone} || ! -d ${private_clone}/.git ]]; then
    note "dotfiles-private の clone がまだ無い (${private_clone:-場所を決められない}) ので、ここでは取らない。clone は switch のあとの bootstrap-dotfiles-private が作る。"
    return 0
  fi
  step_script bootstrap-dotfiles-private.sh || return 1
  private_prefetched=1
}

step_local_flake() {
  step_script setup-local-flake.sh || return 1
  # 今この実行で作られたばかりのこともあるので選び直す。
  if [[ -f ${local_dir}/flake.nix ]]; then
    flake_dir=${local_dir}
  fi
}

# untracked ファイルが評価に入るかは flake の指し方で変わる。
#
#   --flake <repo>/nix   git リポジトリ内のパス -> git 解決。追跡済みしか見えない。
#   --flake ~/dotfiles   path: でのディレクトリ複製 -> untracked も入る。
#
# 前者では追加したモジュールが untracked のままだと評価に入らず、
# 「そんなオプションは無い」という分かりにくいエラーになる。
# 後者では手元で通ってしまうので、逆に commit 忘れが CI で出る。
warn_untracked() {
  local untracked
  if ! have git; then
    return 0
  fi
  if ! git -C "${nix_dir}" rev-parse --is-inside-work-tree &>/dev/null; then
    return 0
  fi
  untracked=$(git -C "${nix_dir}" ls-files --others --exclude-standard -- "${nix_dir}")
  if [[ -z ${untracked} ]]; then
    return 0
  fi
  # ファイルの一覧は続きの行にする (まとめにも並ぶ)
  untracked=$(printf '%s\n' "${untracked}" | sed 's/^/  /')
  if [[ ${flake_dir} == "${nix_dir}" ]]; then
    warn "git 未追跡のファイルがあります。flake からは見えません:" \
      "${untracked}" \
      "必要なら git add してから実行してください。"
  else
    warn "git 未追跡のファイルがあります (path: 経由なので今回の switch には入ります):" \
      "${untracked}" \
      "CI は git 管理下しか見ないので、残すなら git add してください。"
  fi
}

# 退避の有無が実際に効くファイルを実行直前に出す。
# --new-machine のようにメニューを通らない経路では、ここが唯一の知らせになる。
warn_clobber() {
  local paths
  if [[ -n ${backup_ext} ]]; then
    note "既存ファイルは <名前>.${backup_ext} へ退避してから置き換えます (-b ${backup_ext})。"
    paths=$(backup_collision_paths "${backup_ext}")
    if [[ -n ${paths} ]]; then
      warn "退避先が既にあります。上書きされないので switch は失敗します:" \
        "$(printf '%s\n' "${paths}" | sed 's/^/  /')" \
        "先に消すか、--backup=<別の拡張子> を使ってください。"
    fi
    return 0
  fi
  paths=$(clobber_paths)
  if [[ -n ${paths} ]]; then
    warn "home-manager 管理下ではない実ファイルがあります:" \
      "$(printf '%s\n' "${paths}" | sed 's/^/  /')" \
      "退避しない設定なので、switch はこれらで中断します。" \
      "退避するなら --backup を付けて実行してください (メニューでは b)。"
  fi
}

# ローカル flake が pin している本体の narHash を実物に合わせる。
#
# ~/dotfiles/flake.lock は本体 (nix/) を path: 入力として **narHash で** pin する。
# いまの nix (Determinate 3.21.9 / 2.34 で実測) は path: 入力を厳密に lock するので、
# nix/ の中身が 1 文字でも変わると評価がこう落ちる:
#
#   error: NAR hash mismatch in input 'path:.../nix?narHash=sha256-…'
#          expected 'sha256-…' but got 'sha256-…'
#
# 落ちる条件は「本体を編集した」「flake.lock を更新した」「git pull した」の全部。
# path: を選んだ理由が「commit せずに試せる」ことなので、編集のたびに落ちては
# 意味がない。switch の前と flake-update の後に張り直す。
#
# `nix flake lock` では直らない (同じエラーになる)。update だけが張り直す。
# 張り直すと本体の新しい pin も推移的に伝わる (Updated input 'dotfiles/nixpkgs')。
#
# **合っているときは何もしない。** 毎 switch で lock を書き換えると、変わっていない
# のに触ったのか判らなくなる。判定は実物の narHash が lock の中に在るかどうかだけ
# (該当ノードを取り出す必要はない。この文字列が入っていれば同期している)。
# jq は使えないので、これで済むのは都合がよい。
#
# 比べる相手は **ローカル flake が実際に指しているパス**で、nix_dir ではない。
# 両者は git worktree から実行したときにずれる (~/dotfiles は元の checkout を
# 指したまま)。nix_dir で比べると毎回ずれて張り直し続けることになる。
#
# path: の入力は本体 (dotfiles) と dotfiles-private の nix/ (ADR 026) の 2 つ。どちらも見て、実物の narHash が
# lock に無い入力だけをまとめて 1 回で張り直す (dotfiles-private の nix/ も、private-fetch で取ったり手で
# 直したりすると変わる)。dotfiles-private の入力の指す先が無い (clone を消した・動かした) なら、評価が
# 分かりにくいエラーで落ちる前に警告する。
sync_local_flake_lock() {
  local decls name path current stale=() stale_paths=()
  # ローカル flake が無い (本体を直接指している) なら path: 入力は無い。
  if [[ ${flake_dir} == "${nix_dir}" ]]; then
    return 0
  fi
  # 手順 1 より前。nix が要る手順は自分で nix の有無を見て止める。
  if ! have nix; then
    return 0
  fi
  # lock がまだ無ければ評価のときに作られる。
  if [[ ! -f ${flake_dir}/flake.lock ]]; then
    return 0
  fi
  # inputs.<名前>.url = "path:<パス>" を拾う (setup-local-flake.sh が書く形)。
  decls=$(sed -n \
    's|^[[:space:]]*inputs\.\([A-Za-z0-9_-]*\)\.url[[:space:]]*=[[:space:]]*"path:\([^"]*\)".*|\1 \2|p' \
    "${flake_dir}/flake.nix" 2>/dev/null) || decls=""
  while read -r name path; do
    [[ -n ${name} ]] || continue # path: 入力が無い。narHash で pin される入力もない
    if [[ ! -d ${path} ]]; then
      # 指す先が無い。ここで直せる話ではないので nix のエラーに任せる (dotfiles-private なら直し方を添える)
      if [[ ${name} == dotfiles-private ]]; then
        warn "ローカル flake の dotfiles-private の入力が指す先がありません: ${path}" \
          "clone し直す (--steps bootstrap-dotfiles-private) か、今の雛形へ移して指し直す: $(local_flake_migrate_cmd)"
      fi
      continue
    fi
    current=$(nix hash path --sri --type sha256 "${path}") || continue
    if ! grep -qF -- "${current}" "${flake_dir}/flake.lock"; then
      stale+=("${name}")
      stale_paths+=("${path}")
    fi
  done <<<"${decls}"
  if ((${#stale[@]} == 0)); then
    return 0
  fi
  note "ローカル flake の lock が ${stale_paths[*]} と合っていません (path: は narHash で pin される)。"
  run nix flake update "${stale[@]}" --flake "${flake_dir}" || return 1
}

# nixpkgs / home-manager を最新にする。
#
# 更新するのは **本体の nix/flake.lock**。~/dotfiles 側を指しても何も上がらない
# (あちらは path: 入力を張り直すだけで、pin は dotfiles ノード経由で本体の lock
# から来る)。その張り直しは sync_local_flake_lock が続けて行う。
#
# 追跡されている flake.lock を書き換えるので、リポジトリは dirty になる。
# 以後 u / --self-update は本体を更新しなくなるので、確認したら commit する
# (post_notes で促す)。
step_flake_update() {
  if ! have nix; then
    if [[ ${dry_run} == 0 ]]; then
      warn "nix がありません。手順「Nix をインストール」を先に実行してください。"
      return 1
    fi
    note '(nix はまだ無い。--dry-run なのでコマンドを見せるだけ)'
  fi
  # 素の `nix flake update` ではなく flake-lock-age.sh を通す。あちらは
  # 「公開から一定日数が経った revision」だけを選ぶ (日数と例外は nix/release-age.nix。既定 7 日)。
  # ゼロデイ対策として、出たばかりのものを掴まないための遅延を入れている。
  # 遅延を外したいときは DOTFILES_MIN_RELEASE_AGE_DAYS=0 を付ける。
  # 詳細は nix/scripts/flake-lock-age.sh の冒頭と README を参照。
  #
  # あちらは任意の flake を取れる汎用の道具になったので、対象は明示して渡す。
  # 日数の環境変数もあちらの名前へ橋渡しする (DOTFILES_ は setup.sh の一族、
  # FLAKE_ は単体で使える道具としての名前)。
  if [[ -n ${DOTFILES_MIN_RELEASE_AGE_DAYS:-} ]]; then
    export FLAKE_MIN_RELEASE_AGE_DAYS="${DOTFILES_MIN_RELEASE_AGE_DAYS}"
  fi
  run "${script_dir}/flake-lock-age.sh" update "${nix_dir}" || return 1
  # --dry-run では本体の lock を実際には書き換えないので、ここは同期したままに
  # 見えて何も出ない。実行時は必ず張り直しが走る。
  sync_local_flake_lock || return 1
}

step_switch() {
  local hm_args=()
  # --dry-run では dotfiles-private の取得・ローカル flake の手順が流れないので、それのあとで決め直すはずのホストは決まらない
  # (execute の前の判定 host_may_resolve は、実行すれば決まりうると見ている)。ここで ✖ にせず、そう出して進む
  if [[ -z ${host} && ${dry_run} == 1 ]]; then
    note '(--dry-run なので dotfiles-private の取得・ローカル flake の手順は流れず、対象ホストを決め直せない。'
    note ' 実行のときはそのあとで決め直し、決まらなければここで止まる)'
    return 0
  fi
  ensure_host_registered || return 1
  warn_untracked
  warn_clobber
  sync_local_flake_lock || return 1
  # 実行の頭で出せなかった (lock が合っていなかった) か、取得・決め直しで変わったときだけ、ここでグループを出す
  note_group
  hm_args=(switch --flake "${flake_dir}#${host}")
  if [[ -n ${backup_ext} ]]; then
    hm_args+=(-b "${backup_ext}")
  fi
  if have home-manager; then
    # 2 回目以降。profile に入った CLI をそのまま使う。
    run home-manager "${hm_args[@]}" || return 1
  else
    # 初回。programs.home-manager.enable が CLI を profile へ入れるのは
    # activate が成功した後なので、まだ home-manager コマンドが無い。
    # レジストリ経由の `nix run home-manager` は flake.lock で固定したものと
    # 別バージョンになるため使わない (README の警告)。
    if ! have nix && [[ ${dry_run} == 0 ]]; then
      warn "nix がありません。手順「Nix をインストール」を先に実行してください。"
      return 1
    fi
    run nix run "${flake_dir}#home-manager" -- "${hm_args[@]}" || return 1
  fi
  hm_warnings_to_summary
  check_host_summary
}

# この PC のホストの要約 (dotfiles-private の docs/hosts/nix/<ホスト>.md と HTML 版 docs/hosts/nix/html/<ホスト>.html。ADR 057・093)
# が今の設定と同じかを見て、違えば・無ければ警告する (止めない)。dotfiles-private の CI は PR の分しか出し直さず、本体の変更 (グループの
# 表・既定・図の作り) でもページは古くなるので、switch のたびに setup が見る。行に skill の名前を書き、
# Claude Code が拾って出し直せるようにする (固定した版より新しい版の知らせと同じ形)。
#
# 見るのは、対象ホストが dotfiles-private に登録したホストで、ローカル flake が clone の nix/ を読むときだけ。比べるファイルは、
# switch したのと同じローカル flake の hostSummary.pages (private-host.sh summaries が書くのと同じ関数) を nix eval --write-to で
# 書き出したもの。md は、Notion に写す道具が 3 行目に書く「📝 [Notion で開く](…)」の行を外して比べる (strip_notion_line)。
# 評価できない (本体がページより前など) なら黙る。--dry-run では見ない。lock は書き換えない
check_host_summary() {
  local want rel file how missing=0 differ=0 total=0
  if [[ ${dry_run} == 1 || -z ${host} ]] || ! have nix; then
    return 0
  fi
  if [[ $(host_origin) != private ]] || ! local_flake_reads_private; then
    return 0
  fi
  want=$(mktemp -d "${TMPDIR:-/tmp}/dotfiles-host-summary.XXXXXX" 2>/dev/null) || return 0
  if ! nix eval --write-to "${want}/pages" --no-write-lock-file "${flake_dir}#homeConfigurations.\"${host}\".hostSummary" \
    --apply "s: s.pages \"${host}\"" >/dev/null 2>&1 </dev/null || [[ ! -d ${want}/pages ]]; then
    rm -rf "${want}"
    return 0
  fi
  while IFS= read -r rel; do
    [[ -n ${rel} ]] || continue
    total=$((total + 1))
    file="${private_clone}/docs/hosts/${rel}"
    if [[ ! -f ${file} ]]; then
      missing=$((missing + 1))
    elif [[ ${rel} == *.md ]]; then
      strip_notion_line "${file}" | cmp -s - "${want}/pages/${rel}" || differ=$((differ + 1))
    else
      cmp -s "${file}" "${want}/pages/${rel}" || differ=$((differ + 1))
    fi
  done < <(cd "${want}/pages" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)
  rm -rf "${want}"
  if ((total == 0 || missing + differ == 0)); then
    return 0
  fi
  how='が今の設定と違います'
  ((missing < total)) || how='がありません'
  # 本体 (この checkout) が upstream より遅れていると、新しい本体で出し直したページと違って見える。出し直すと古い形に戻すので、
  # 先に本体を進めるよう出す (遅れの数は実行の頭に数えたもの。--self-update を付ければ本体の更新のあとに数え直している)
  if [[ -n ${repo_behind_count} && ${repo_behind_count} != 0 ]]; then
    warn "dotfiles-private のこの PC のホストの要約 (docs/hosts/nix/${host}.md と HTML 版) ${how}。ただし本体 (${repo_dir}) が upstream より ${repo_behind_count} commit 遅れているので、まだ出し直さない" \
      "先に本体を進めて流し直す: ~/dotfiles/setup --self-update --update (それでも出たら、Claude Code の pjp-dotfiles-register-host skill で出し直す)"
    return 0
  fi
  warn "dotfiles-private のこの PC のホストの要約 (docs/hosts/nix/${host}.md と HTML 版) ${how} → Claude Code の pjp-dotfiles-register-host skill で、docs/hosts/ を出し直す PR を作る" \
    "出し直すコマンド: ${script_dir}/private-host.sh summaries --private <dotfiles-private の作業ツリー> --nix-dir <dotfiles の origin/main の nix/> (ホストの値・本体のグループの表が変わると古くなる)"
}

# md を、3 行目 (h1 と空行の後ろ) の「📝 [Notion で開く](https://app.notion.com/p/…)」の行と、その後ろの空行を外して出す
# (dotfiles-private の docs/ を Notion に写す道具がページを作ると書く行。生成したページには無い)。private-host.sh の notion_line と
# 同じ行を見る
strip_notion_line() {
  awk 'NR == 3 && index($0, "📝 [Notion で開く](https://app.notion.com/p/") == 1 && substr($0, length($0)) == ")" { skip = 1; next }
       NR == 4 && skip == 1 && $0 == "" { next }
       { print }' "$1"
}

# switch した設定のモジュールの warnings (config.warnings) を、警告のまとめに足す。
#
# home-manager はこれを switch の出力に (nix の evaluation warning として) 1 度出すだけで、
# switch は ✔ のまま進むので埋もれる (dotfiles.claude.notion.profile が未設定、など)。
# nix の出力を写すと進捗表示が消えるので、同じ設定の config.warnings を評価し直して取る
# (eval cache が効けば 1 秒ほど)。1 件を 1 つの見出しにし、warning の 2 行目からは字下げして
# 続きの行にする (まとめのファイルの形)。読めなければ黙って飛ばす。lock は書き換えない。
hm_warnings_to_summary() {
  local out
  if [[ ${dry_run} == 1 || -z ${DOTFILES_SETUP_WARNINGS-} ]] || ! have nix; then
    return 0
  fi
  if ! out=$(nix eval --raw --no-write-lock-file \
    "${flake_dir}#homeConfigurations.\"${host}\".config.warnings" \
    --apply 'ws: builtins.concatStringsSep "\n" (map (w: builtins.replaceStrings ["\n"] ["\n   "] w) ws)' \
    2>/dev/null); then
    return 0
  fi
  if [[ -n ${out} ]]; then
    { printf '%s\n' "${out}" >>"${DOTFILES_SETUP_WARNINGS}"; } 2>/dev/null || true
  fi
}

step_chsh() {
  local fish_path
  fish_path=$(command -v fish 2>/dev/null || true)
  if [[ -z ${fish_path} ]]; then
    if [[ ${dry_run} == 1 ]]; then
      # まだ switch していないので fish が無いのは当たり前。
      # --dry-run では実行予定を見せるだけにする。
      note '(fish は switch 後に入る。パスは実行時に解決する)'
      fish_path='<fish のパス>'
    else
      warn "fish が見つかりません。先に home-manager switch を実行してください。"
      return 1
    fi
  fi
  if [[ ${SHELL:-} == "${fish_path}" ]]; then
    note "既にログインシェルは ${fish_path} です。飛ばします。"
    return 0
  fi
  # /etc/shells に無いシェルは chsh が受け付けない
  if ! grep -qxF "${fish_path}" /etc/shells 2>/dev/null; then
    run sh -c "printf '%s\n' '${fish_path}' | sudo tee -a /etc/shells >/dev/null" || return 1
  fi
  run chsh -s "${fish_path}" || return 1
}

# 手順 wsl-mtu-guard と exe-exec-trace が扱う system の unit。名前は home/modules/wsl-mtu-guard.nix・
# home/modules/exe-exec-trace.nix と揃える。
wsl_mtu_guard_unit=dotfiles-wsl-mtu-guard.service
exe_exec_trace_unit=dotfiles-exe-exec-trace.service

# /etc・/nix/var・/run の前に付ける。テスト (nix/tests/setup-system-units.test.sh) が使い捨ての場所を指すための
# もので、ふだんは空。
system_root=${DOTFILES_SYSTEM_ROOT:-}

# home-manager が生成した unit (option が false なら無い) と、入れ先と、GC root。$1: unit
system_unit_src() { printf '%s' "${HOME}/.local/share/dotfiles/systemd/$1"; }
system_unit_dst() { printf '%s' "${system_root}/etc/systemd/system/$1"; }
system_unit_gcroot() { printf '%s' "${system_root}/nix/var/nix/gcroots/${1%.service}"; }

# systemd が PID 1 として動いているか。WSL は systemd を有効にしていなくても systemctl
# コマンド自体はあるので、コマンドの有無では判らない (sd_booted と同じ見方)。
systemd_running() { [[ -d ${system_root}/run/systemd/system ]]; }

# sudo がパスワード無しで通るか、パスワードを訊ける (端末がある) か。どちらでもないのに
# sudo を呼ぶとその場で失敗し、setup はそこで止まって残りの手作業も出さなくなる
# (Claude の Bash ツールから --update を打ったときなど)。訊けなければ飛ばすと言って偽を
# 返す。揃っていないことは post_notes が知らせる。--dry-run では打つコマンドを見せたいので
# 確かめない。手順 linger も使う。$1: 手順の id、$2: 揃えるもの (unit・systemd の linger)
system_unit_can_sudo() {
  if [[ ${dry_run} == 1 ]] || sudo -n true 2>/dev/null || [[ -t 0 ]]; then
    return 0
  fi
  note "sudo がパスワードを訊けない (パスワード無しで通らず、端末も無い) ので、$2 を揃えずに飛ばします。端末から --steps $1 を打つ。"
  return 1
}

# home-manager が生成した system の unit を /etc/systemd/system へ入れて、生成したものに揃える
# (手順 wsl-mtu-guard・exe-exec-trace。ADR 012)。
#
# home-manager は system の unit を置けないので、生成された unit ファイルを sudo で
# /etc/systemd/system へ複製する。ExecStart は store の固定パスなので、unit の store パスへ
# GC root を張り、nix-collect-garbage で消えないようにする。option が false (unit が
# 生成されていない) なら、入っている unit を止めて消す。
#
# 「既存マシン更新」で毎回走るので、sudo は揃っていないときだけ呼ぶ。
# $1: 手順の id、$2: unit、残り: 起こしたあとに出す行 (1 つが 1 行。--dry-run では出さない)
step_system_unit() {
  local id=$1 unit=$2 src dst gcroot real line
  shift 2
  src=$(system_unit_src "${unit}")
  dst=$(system_unit_dst "${unit}")
  gcroot=$(system_unit_gcroot "${unit}")
  # sudo を付けて打つと HOME が root のものになり、生成された unit を見失って
  # 「option が無効」と取り違え、入っている unit を消してしまう
  if [[ ${EUID} -eq 0 ]]; then
    warn 'root (sudo) では打たないでください。この手順は中で sudo を呼びます。'
    return 1
  fi
  # systemd より先に見る。option が無効なマシン (macOS を含む) に、更新のたびに
  # systemd の案内を出さないため
  if [[ ! -e ${src} && ! -e ${dst} && ! -L ${gcroot} ]]; then
    note '生成された unit が無く (option が無効か、まだ switch していない)、入ってもいないので何もしない。'
    return 0
  fi
  if ! systemd_running; then
    note 'systemd が動いていないので飛ばします (WSL なら /etc/wsl.conf の [boot] に systemd=true)。'
    return 0
  fi
  if [[ ! -e ${src} ]]; then
    note "生成された unit が無い (option が無効か、まだ switch していない) ので、${unit} を止めて消します。"
    system_unit_can_sudo "${id}" "${unit}" || return 0
    if [[ -e ${dst} ]]; then
      run sudo systemctl disable --now "${unit}" || return 1
    fi
    run sudo rm -f "${dst}" "${gcroot}" || return 1
    run sudo systemctl daemon-reload || return 1
    return 0
  fi
  # home-manager が置いた symlink を store の実体まで辿る (GC root はこれに張る)
  real=$(readlink -f "${src}") || return 1
  if cmp -s "${real}" "${dst}" && [[ $(readlink "${gcroot}" 2>/dev/null || true) == "${real}" ]]; then
    if systemctl is-enabled --quiet "${unit}" && systemctl is-active --quiet "${unit}"; then
      note "${unit} は最新で、動いています。"
      return 0
    fi
    note "${unit} は最新ですが、止まっているので起こします。"
    system_unit_can_sudo "${id}" "${unit}" || return 0
  else
    system_unit_can_sudo "${id}" "${unit}" || return 0
    run sudo install -m 0644 "${real}" "${dst}" || return 1
    run sudo ln -sfn "${real}" "${gcroot}" || return 1
    run sudo systemctl daemon-reload || return 1
  fi
  run sudo systemctl enable "${unit}" || return 1
  if ! run sudo systemctl restart "${unit}"; then
    warn "${unit} を起動できませんでした: sudo journalctl -u ${unit} -n 30"
    return 1
  fi
  [[ ${dry_run} == 1 ]] && return 0
  for line in "$@"; do
    note "${line}"
  done
}

# dotfiles.wsl.mtuGuard の見張りの unit を揃える。unit は Type=exec なので、restart は見張りを
# exec できたところで返る (store の見張りが無ければ restart が失敗する)
step_wsl_mtu_guard() {
  step_system_unit wsl-mtu-guard "${wsl_mtu_guard_unit}" \
    "${wsl_mtu_guard_unit} が eth0 の MTU を見張り始めた。下げた記録: journalctl -u ${wsl_mtu_guard_unit%.service}"
}

# dotfiles.wsl.exeExecTrace のトレーサの unit を揃える。unit は Type=notify なので、restart は
# トレーサが BPF を読み込み終えるまで待ち (数秒かかる)、読み込みに失敗すれば restart が失敗する
step_exe_exec_trace() {
  step_system_unit exe-exec-trace "${exe_exec_trace_unit}" \
    "${exe_exec_trace_unit} が記録を始めた。読むとき:" \
    "  journalctl -u ${exe_exec_trace_unit%.service} -o cat | pjp-exe-exec-trace --pretty"
}

# 生成された unit と入っている unit のずれ。揃っていれば何も出さない。
# post_notes の案内にだけ使う (手順を選ばなかったときと、sudo を訊けずに飛ばしたとき)。
# $1: unit、$2: 入っている unit が古くなるわけ、$3: GC root が無いと消されうるもの
system_unit_drift() {
  local unit=$1 src dst gcroot
  src=$(system_unit_src "${unit}")
  dst=$(system_unit_dst "${unit}")
  gcroot=$(system_unit_gcroot "${unit}")
  systemd_running || return 0
  if [[ -e ${src} ]]; then
    if [[ ! -e ${dst} ]]; then
      echo 'unit がまだ入っていない'
    elif ! cmp -s "${src}" "${dst}"; then
      echo "入っている unit が古い ($2)"
    elif [[ ! -L ${gcroot} ]]; then
      echo "GC root が無い (nix-collect-garbage で$3が消されうる)"
    elif ! systemctl is-active --quiet "${unit}"; then
      echo "入っているが動いていない (理由は sudo journalctl -u ${unit} -n 30)"
    fi
  elif [[ -e ${dst} || -L ${gcroot} ]]; then
    echo 'option を false にしたが unit か GC root が残っている'
  fi
}

# 手順 linger (dotfiles.linger.enable。dotfiles-private の docs/adr/101_linger_with_herdr_core_*) が見る systemd の linger。
#
# herdr-core の server は user の service として user manager (user@<uid>.service) の中で動く。linger が無いと、最後の login
# session が消えてから logind の UserStopDelaySec (既定 10 秒) で user manager ごと止まり、server と agent も止まる。option が
# true のホストで Linger が yes でなければ sudo loginctl enable-linger を打つ。「既存マシン更新」で毎回走るので、sudo は yes で
# ないときだけ呼ぶ。option が false でも外さない (手で有効にしたものを消さない)。

# loginctl に渡すユーザーの名前 (bootstrap-t3-code.sh と同じく id で引く)
linger_user() { id -un; }

# 今の Linger (yes・no)。logind がそのユーザーを知らない (ログインしておらず linger もしていない) などで読めなければ空
linger_state() { loginctl show-user "$(linger_user)" --property=Linger --value 2>/dev/null || true; }

# NixOS か。NixOS では linger は system の設定 (nixos-config の users.users.<名前>.linger) が正で、loginctl で手で変えても
# activation が戻しうる (nixpkgs 25.05 より前の既定・古い system.stateVersion のホスト)
is_nixos() { [[ -e ${system_root}/etc/NIXOS ]]; }

# 手順 linger。switch の直後・bootstrap の前に走る (手順表の add_step のコメント)。option が off のホストは、run_step が
# skip_off_tool で先に飛ばす。sudo loginctl enable-linger が落ちても警告だけにして 0 を返す: bootstrap の前なので、止めると
# bootstrap が全部走らない。linger が無くても今と同じに動く (ログアウトで止まるだけ) ので、警告のまとめと post_notes で知らせる
step_linger() {
  local user state
  # sudo を付けて打つと HOME が root のものになり、group.json を見失う (step_system_unit と同じ)
  if [[ ${EUID} -eq 0 ]]; then
    warn 'root (sudo) では打たないでください。この手順は中で sudo を呼びます。'
    return 1
  fi
  if ! tool_on linger; then
    note "${group_state_file} に tools.linger が無い (この手順を持つ世代へまだ switch していない・読めない) ので何もしない。"
    return 0
  fi
  if ! systemd_running; then
    note 'systemd が動いていないので飛ばします (WSL なら /etc/wsl.conf の [boot] に systemd=true)。'
    return 0
  fi
  if ! have loginctl; then
    note 'loginctl が見つからないので飛ばします。'
    return 0
  fi
  user=$(linger_user) || return 1
  state=$(linger_state)
  if [[ ${state} == yes ]]; then
    note "${user} の linger は有効です (Linger=yes)。"
    return 0
  fi
  if is_nixos; then
    note "${user} の linger が有効でない (Linger=${state:-読めない}) が、NixOS では loginctl を打たない。nixos-config に書く (残りの手作業)。"
    return 0
  fi
  system_unit_can_sudo linger 'systemd の linger' || return 0
  if ! run sudo loginctl enable-linger "${user}"; then
    warn "${user} の linger を有効にできませんでした (sudo loginctl enable-linger ${user})。" \
      "ログアウトすると herdr-core の server と user の service が止まります。端末から ~/dotfiles/setup --steps linger を打ち直してください。" \
      "sudo を使えないホストでは、そのホストの modules で dotfiles.linger.enable = false にしてください (この手順を飛ばすようになる)。"
    return 0
  fi
  [[ ${dry_run} == 1 ]] && return 0
  note "${user} の linger を有効にした。ログアウトしても herdr-core の server と user の service は止まらない。"
}

# dotfiles.linger.enable が true なのに Linger が yes でないときの今の値 (読めなければ「読めない」)。揃っていれば (option が
# off・systemd が動いていない・loginctl が無いホストも) 何も出さない。post_notes の案内にだけ使う (手順を選ばなかった・sudo を
# 訊けずに飛ばした・打てなかった・NixOS)
linger_drift() {
  local state
  tool_on linger || return 0
  systemd_running || return 0
  have loginctl || return 0
  state=$(linger_state)
  if [[ ${state} != yes ]]; then
    printf '%s' "${state:-読めない}"
  fi
}

# 設定グループ (ADR 057) で off の道具か。~/.local/state/dotfiles/group.json (home/modules/group.nix) の tools で <key> が
# false なら 0。ファイルが無い (この仕組みの前の世代へ switch したまま)・読めない・key が無い・true なら 1 (流す)。
# setup.sh は Nix より前にも走るので jq は使わない。group.json は builtins.toJSON の出力で空白を持たないので、
# "<key>":false の文字で見る (key は tools の中にしか無い名前。"claude" は "claudePrivateSkills" に当たらない)
group_state_file="${HOME}/.local/state/dotfiles/group.json"
tool_off() {
  local text
  [[ -r ${group_state_file} ]] || return 1
  text=$(<"${group_state_file}") || return 1
  [[ ${text} == *"\"$1\":false"* ]]
}

# tool_off の逆向き: group.json の tools で <key> が true なら 0。ファイルが無い・読めない・key が無い・false なら 1 (何もしない)。
# 中で sudo を呼ぶ手順 (linger) が使う。この手順を持つ世代へまだ switch していないホストで、option を読まずに sudo を呼ばないため
tool_on() {
  local text
  [[ -r ${group_state_file} ]] || return 1
  text=$(<"${group_state_file}") || return 1
  [[ ${text} == *"\"$1\":true"* ]]
}

# 手順 $1 の道具 (bootstrap-*.sh の `# tool:`) がこのホストで off なら、そう出して 0 を返し、step_skipped を 1 にする
# (結果に ↷ で出す)。道具が無い・on なら 1 (流す)。--dry-run でも同じに出す。
# key が `|` 区切りの場合 (例: `claude|agy|codex|privateSkills`) は、並べた道具がすべて off のときだけ飛ばす (OR 条件)。
step_skipped=0
skip_off_tool() {
  local i tool key opt all_off k
  local -a keys=()
  i=$(index_of "$1") || return 1
  tool=${step_tools[i]}
  key=${tool%% *}
  if [[ -z ${key} ]]; then
    return 1
  fi
  IFS='|' read -r -a keys <<<"${key}"
  all_off=1
  for k in "${keys[@]}"; do
    if [[ -z ${k} ]] || ! tool_off "${k}"; then
      all_off=0
      break
    fi
  done
  if ((all_off == 0)); then
    return 1
  fi
  # 見出しの (…) の中の option の名前。書いていなければ key
  opt=${key}
  case ${tool} in
    *\(*\)*)
      opt=${tool#*\(}
      opt=${opt%%\)*}
      ;;
  esac
  note "このホストでは ${opt} が off なので飛ばします (設定グループ。${group_state_file} の tools.${key})。"
  step_skipped=1
}

run_step() {
  step_skipped=0
  case $1 in
    nix-install) step_nix_install ;;
    preflight-unlink) step_script preflight-unlink.sh ;;
    private-fetch) step_private_fetch ;;
    local-flake) step_local_flake ;;
    flake-update) step_flake_update ;;
    switch) step_switch ;;
    linger)
      if skip_off_tool linger; then
        return 0
      fi
      step_linger
      ;;
    chsh) step_chsh ;;
    wsl-mtu-guard) step_wsl_mtu_guard ;;
    exe-exec-trace) step_exe_exec_trace ;;
    bootstrap-dotfiles-private)
      if [[ ${private_prefetched} == 1 ]]; then
        note 'この実行では switch の前に取得した (手順 private-fetch) ので飛ばします。'
        return 0
      fi
      step_script "$1.sh"
      ;;
    bootstrap-*)
      if skip_off_tool "$1"; then
        return 0
      fi
      step_script "$1.sh"
      ;;
    *)
      warn "未実装の手順: $1"
      return 1
      ;;
  esac
}

##########
# 実行   #
##########

# bootstrap-mise.sh が mise use -g で ~/.config/mise/config.toml の [tools] に書く名前 (版は除く)。
# 空白 1 つで区切って 1 行に出す (ヘッダの空白の続き・行末の空白は詰める)。
#
# order と同じく、script 自身のヘッダ (冒頭 40 行の `# mise-tools: <名前> …`) から読む。setup.sh 側に一覧を
# 持つと、bootstrap-mise.sh が書くものを変えたときに直し漏れ、setup が自分で書いた名前を手順 5 で「手で消す」と
# 出してしまう。ヘッダと mise use -g の行が合っているかは nix/tests/bootstrap-mise.test.sh が見る。
mise_own_tools() {
  local f="${script_dir}/bootstrap-mise.sh"
  [[ -f ${f} ]] || return 0
  awk 'NR > 40 { exit } sub(/^#[[:space:]]*mise-tools:/, "") { $1 = $1; print; exit }' "${f}"
}

# ~/.config/mise/config.toml の [tools] に残っている名前のうち、setup が書かないもの (mise_own_tools 以外)。
#
# 手順 5 (旧経路や前の setup が書いた分を手で整理する) の案内を出すかどうかにだけ使う。
# bootstrap-mise は「既存マシン更新」で毎回走るようになったので、無条件に案内すると
# 片付いた後も毎回出ることになる。setup が書く名前は、消しても次の --update で書き戻すので数えない。
#
# 見るのは [tools] だけで、次の見出し ([settings] など) で抜ける。`[tools.<名前>]`
# 形式は見ない (案内が出なくなるだけで、判定を誤って余計なことは言わない)。
mise_extra_tools() {
  local f="${XDG_CONFIG_HOME:-${HOME}/.config}/mise/config.toml"
  [[ -f ${f} ]] || return 0
  awk -v own="$(mise_own_tools)" '
    BEGIN {
      n = split(own, names, /[[:space:]]+/)
      for (i = 1; i <= n; i++) { keep[names[i]] = 1 }
    }
    /^[[:space:]]*\[/ { in_tools = ($0 ~ /^[[:space:]]*\[tools\][[:space:]]*$/); next }
    !in_tools         { next }
    /^[[:space:]]*#/  { next }
    /^[[:space:]]*$/  { next }
    {
      key = $0
      sub(/[[:space:]]*=.*$/, "", key)
      gsub(/[[:space:]"]/, "", key)
      if (!(key in keep)) { print key }
    }
  ' "${f}"
}

# 自動化できない手順 (0 / 5 / 7) と、次にやることを出す。
#
# 手順が出した警告の出し直しはここに書かない。警告のまとめ (print_warning_summary) が
# 結果の直後に出すので、ここでも出すと二重になる (bootstrap-claude-env.sh の gh の警告を
# 以前ここで判定し直していたのも、まとめに寄せた。TKT-146)。
post_notes() {
  local extra own drift initial_selected=0
  printf '\n%s==> 残りの手作業%s\n' "${c_bold}" "${c_reset}"
  # 手順 linger (3.5) を選んでいても、sudo を訊けずに飛ばした・打てなかった・NixOS なら、linger は有効になっていない
  drift=$(linger_drift || true)
  if [[ -n ${drift} ]]; then
    note "systemd の linger が有効でない (Linger=${drift})。ログアウトすると herdr-core の server と user の service が止まる。"
    if is_nixos; then
      note "        NixOS では nixos-config に users.users.$(linger_user).linger = true; を書いて nixos-rebuild switch する。"
    else
      note '        --steps linger で有効にする (中で sudo を呼ぶ)。'
    fi
    note '        要らないホスト (sudo を使えないホストも) は、そのホストの modules で dotfiles.linger.enable = false にする。'
  fi
  if is_selected bootstrap-mise; then
    extra=$(mise_extra_tools || true)
    if [[ -n ${extra} ]]; then
      own=$(mise_own_tools || true)
      note '手順 5: ~/.config/mise/config.toml の [tools] に、setup が書かない名前が残っている:'
      note "          $(printf '%s' "${extra}" | tr '\n' ' ')"
      note "        手で消す (setup が書くのは ${own// /・} だけ)。"
      note '        残っていると mise の shim が PATH の先頭に居座り、'
      note '        Nix 側にもある道具は Nix 側が使われない。'
    fi
  fi
  if ! is_selected chsh; then
    note '手順 7: ログインシェルを変えるなら --steps chsh (sudo が要る)。'
  fi
  # --self-update で clone を進めたが、この実行では配っていない (self_update_clones)。配った写しの SKILL.md は古いまま、
  # scripts/・assets/ は clone を指すので、配り直すまで組がずれる
  if [[ ${clones_updated} == 1 ]] && ! is_selected bootstrap-agent-skills && ! is_selected bootstrap-claude-skills; then
    note 'skill の clone を進めた (--self-update) が、この実行では配っていない。配り直す: ~/dotfiles/setup --update'
    note '        (配った SKILL.md は古いまま、scripts/・assets/ は進めた clone を指す)'
  fi
  # 手順を選んでいても、sudo がパスワードを訊けずに飛ばしていればずれが残っている
  drift=$(system_unit_drift "${wsl_mtu_guard_unit}" '上限の値か見張りが変わった' '見張り' || true)
  if [[ -n ${drift} ]]; then
    note "eth0 の MTU を見張る system の unit: ${drift}。"
    note '        --steps wsl-mtu-guard で揃える (中で sudo を呼ぶ)。'
  fi
  drift=$(system_unit_drift "${exe_exec_trace_unit}" 'トレーサを更新した' 'トレーサ' || true)
  if [[ -n ${drift} ]]; then
    note ".exe の起動を記録する system の unit: ${drift}。"
    note '        --steps exe-exec-trace で揃える (中で sudo を呼ぶ。ADR 012)。'
  fi
  if is_selected flake-update; then
    note 'flake.lock を更新した。動作を確認したら commit する:'
    note "  git -C ${repo_dir} add nix/flake.lock"
    note '  未 commit のままだと u / --self-update は本体を更新しない。'
  fi
  if is_selected switch && [[ -n ${backup_ext} ]]; then
    note "退避したファイルは <名前>.${backup_ext} に残っている。中身 (main.bash の"
    note "        追記など) を確認して、要らなければ消す。次に -b ${backup_ext} で"
    note '        switch するとき、残っていると失敗する。'
  fi
  if is_selected switch && ! have home-manager; then
    note 'home-manager コマンドは新しいシェルから使える。今のシェルで使うなら:'
    note '  . ~/.nix-profile/etc/profile.d/nix.sh'
  fi
  # 前の雛形かどうかは「# 雛形の版:」の印で見る (下)。前は hostsWith・notion.profile の語を grep していたが、今の
  # 雛形はどちらも持たない (local を外した。ADR 027)。Notion の宛先が未設定なら、home-manager の warnings がまとめに載る
  if [[ ${flake_dir} == "${nix_dir}" ]]; then
    note 'ローカル flake が未設置です。一度だけ --steps local-flake を実行すると'
    note '        以後 ~/dotfiles/setup と ~/dotfiles#<ホスト> から扱えます。'
  fi
  # 雛形の版の印が今の雛形と違えば、値を引き継いで移す道具を知らせる。local-flake を流したときは
  # setup-local-flake.sh の同じ警告がまとめに載るので出さない。
  if ! is_selected local-flake && local_flake_stale; then
    note "${flake_dir}/flake.nix は前の雛形から作られています (雛形の版 ${local_flake_state})。"
    note "        値を引き継いで今の雛形へ移す: $(local_flake_migrate_cmd)"
    note "        (コーディングエージェントなら $(local_flake_migrate_doc) の手順)"
  fi
  # 初期用のホスト initial (setup-local-flake.sh --initial がローカル flake に書く) で当てている。登録までの踏み台なので、
  # 次の段を出す。clone にこの PC のファイルが来ていれば、initial を外す (ローカル flake のホストは登録したホストより先に
  # 選ばれるので、外すまで登録したホストを選ばない)。initial のほかに手で足した値の無い雛形なので、--force で作り直せば
  # clone の nix/ を読む形になる (下の「読んでいない」の案内の代わり)
  if [[ ${host} == initial && $(host_origin) == local ]]; then
    initial_selected=1
    if this_pc_in_private; then
      note "dotfiles-private にこの PC のホスト ${private_host_name} があるのに、ローカル flake の初期用のホスト initial を選んでいます。"
      note "        initial を外し、clone の nix/ を読む雛形に作り直す: ${script_dir}/setup-local-flake.sh --force"
      note '        (initial のほかに手で足した値があれば、先に登録へ移す。--force は退避を取らない)'
    else
      # 前の版の --initial が書いた initial はグループを書いていないので、本体を新しくすると minimum に縮む (ADR 109)。
      # Claude Code と dotfiles の skill が外れ、下の 3. が回らないので、先に今の initial に作り直させる
      if [[ ${group_noted} == *"(選んでいない。既定)"* ]]; then
        note 'この initial はグループを書いていない前の版なので、minimum に縮んでいます (Claude Code と dotfiles の skill が入らない)。'
        note "        先に今の initial に作り直す: ${script_dir}/setup-local-flake.sh --force --initial のあと ~/dotfiles/setup --update"
      fi
      note '初期用のホスト initial で当てています (SSH 鍵も gh のログインもまだの段)。次は:'
      note '        1. 1Password を入れて SSH agent を有効にし、gh にログインする (Authenticate Git の問いは n): gh auth login --web -h github.com -p https -s workflow'
      note "        2. dotfiles-private を取る: ${script_dir}/bootstrap-dotfiles-private.sh"
      note '        3. この PC を dotfiles-private に登録する (Claude Code で pjp-dotfiles-register-host。元にするホストは initial)'
      note "        4. merge したら --steps private-fetch のあと ${script_dir}/setup-local-flake.sh --force で initial を外す"
    fi
  fi
  # dotfiles-private にこの PC のホストがあるのに、ローカル flake がその clone の nix/ を読んでいない (入力が無い・
  # 本体の stub を指す)。そのホストは選べない (--host なしでは決まらず、switch を選べば止まる。ADR 026・027)
  if [[ ${initial_selected} == 0 && ${flake_dir} != "${nix_dir}" ]] && this_pc_in_private && ! local_flake_reads_private; then
    note "dotfiles-private に、この PC のホスト ${private_host_name} があります (${private_clone}/nix/hosts/${private_host_name}.nix)。"
    note "        ローカル flake (${flake_dir}/flake.nix) が dotfiles-private の nix/ を読んでいない ($(private_input_state)) ので、使っていません。"
    note '        読ませるには、値を引き継いで今の雛形へ移す (dotfiles-private の入力が clone の nix/ を指す):'
    note "          $(local_flake_migrate_cmd)"
    note '        (Claude Code なら pjp-dotfiles-register-host skill の最後の手順)'
    note "        値を書き足していない雛形なら ${script_dir}/setup-local-flake.sh --force で作り直してもよい (退避は取らない)。"
  fi
  note "設定の検証: ${script_dir}/verify.sh"
}

##################
# 警告のまとめ   #
##################

# 途中で出た警告を、最後の「結果」の直後に ⚠ の枠でまとめて出し直す (TKT-146)。
#
# 手順を止めない警告は exit 0 のまま手順を ✔ にするので、長い出力の途中に 1 度出るだけで
# 流れてしまう。そこで setup.sh と子の bootstrap-*.sh などは、手順を止めない警告を
# warn() で出す。warn() はその場に出すのに加えて、DOTFILES_SETUP_WARNINGS が指す
# ファイルへ同じ行を足す (⚠ の枠のように出し方を自分で決めるものは summary_warn() で
# 足すだけ)。子の script の warn() / summary_warn() も同じ形にしてある。
#
#   ファイル  区切り (本体の更新・手順) ごとに 1 つ。setup.sh が区切りに入るたびに
#             DOTFILES_SETUP_WARNINGS を差し替えるので、子は自分がどの手順かを知らなくてよい
#   形        字下げの無い行が 1 件の見出しで、続く字下げした行 (直し方など) がその続き
#
# まとめに載せるのは、✔ で終わった手順と本体の更新 (--self-update) の分だけ (載せるのは手順を
# 止めなかった警告で、✖ は結果の ✖ と最後の赤い案内が知らせる)。✖ の手順の警告は、
# execute() が最初の ✖ で止まるので、最後の手順の出力 (「[N/M] …」の見出しから「結果」まで)
# の中にあり、失敗を調べるときに読む。exit 1 で止まる前のエラーを warn() で出さないのも同じ理由。
#
# 本体を更新して exec し直すときは、exec の前に一時ファイルを消すので、本体の更新の分
# (fetch を gh の資格情報で取れず ssh で取ったときの警告など) は中身ごと
# DOTFILES_SETUP_SELF_UPDATE_WARNINGS で渡し、新しい setup.sh が自分の区切りへ書き戻す
# (TKT-221)。受け取るのは exec されたとき (DOTFILES_SETUP_SELF_UPDATED=1) だけで、手順には渡さない。
#
# setup.sh の stderr を写して「!! 」の行を拾う形にしなかったのは、子の stderr が端末で
# なくなり、⚠ の枠の色 ([[ -t 2 ]]) や nix の進捗表示が消えるため。home-manager switch の
# 中で nix が出す evaluation warning (モジュールの warnings) も同じ理由で写さず、switch の後に
# config.warnings を評価し直して取る (hm_warnings_to_summary)。

# 警告を足す先 (区切り) を切り替える。$1 は区切りの名前で、空なら足さない。
# 区切りに入るたびに空にする (メニューで u を押し直したときに、前の分を残さない)。
warn_context() {
  unset DOTFILES_SETUP_WARNINGS
  if [[ -z $1 || -z ${warn_dir} ]]; then
    return 0
  fi
  export DOTFILES_SETUP_WARNINGS="${warn_dir}/$1"
  { : >"${DOTFILES_SETUP_WARNINGS}"; } 2>/dev/null || true
}

cleanup_warnings() {
  unset DOTFILES_SETUP_WARNINGS
  if [[ -n ${warn_dir} ]]; then
    rm -rf "${warn_dir}" || true
    warn_dir=""
  fi
}

# 区切りごとに溜まった警告を、⚠ の枠でまとめて出す。引数は「まとめに出す名前 区切り」の組の
# 並び (区切りは warn_context に渡した名前)。どこにも溜まっていなければ何も出さない。
#
# 数えるのも出すのも、いったん読み込んだ行から行う (外のコマンドに頼らない)。空白だけの行は
# 捨てる。続きの行が長い警告 (pwsh.exe の出力ごと残したものなど) は、頭と末尾 (直し方は末尾に
# 来る) を残して間を省く。全部はその場の出力にある。
print_warning_summary() {
  local args=("$@") tags=() lines=() count=0 i k file line head start end body
  local rule="⚠️ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ⚠️"
  local max_body=10 keep_head=6 keep_tail=3
  [[ -n ${warn_dir} ]] || return 0
  # tags[n] は lines[n] が見出しならまとめに出す名前、続きの行なら空
  for ((i = 0; i + 1 < ${#args[@]}; i += 2)); do
    file="${warn_dir}/${args[i + 1]}"
    [[ -s ${file} ]] || continue
    head=0
    while IFS= read -r line || [[ -n ${line} ]]; do
      case ${line} in
        *[![:space:]]*) ;;
        *) continue ;;
      esac
      # 字下げの無い行が見出し。見出しより前に続きの行があれば、それを見出しにする
      if [[ ${line} == [[:space:]]* && ${head} == 1 ]]; then
        tags+=("")
      else
        line=${line#"${line%%[![:space:]]*}"}
        tags+=("${args[i]}")
        count=$((count + 1))
        head=1
      fi
      lines+=("${line}")
    done <"${file}"
  done
  if ((count == 0)); then
    return 0
  fi
  printf '\n%s%s%s\n' "${c_warn}" "${rule}" "${c_reset}"
  printf '%s⚠️  途中で出た警告が %d 件あります (どれも手順を止めていないので、上の出力に流れています)%s\n' \
    "${c_warn}" "${count}" "${c_reset}"
  printf '%s%s%s\n' "${c_warn}" "${rule}" "${c_reset}"
  i=0
  while ((i < ${#lines[@]})); do
    printf '%s⚠️  [%s] %s%s\n' "${c_warn}" "${tags[i]}" "${lines[i]}" "${c_reset}"
    # 見出しの後ろの、次の見出しまでが続きの行
    start=$((i + 1))
    end=${start}
    while ((end < ${#lines[@]})) && [[ -z ${tags[end]} ]]; do
      end=$((end + 1))
    done
    body=$((end - start))
    for ((k = start; k < end; k++)); do
      if ((body > max_body && k == start + keep_head)); then
        printf '    %s   … (%d 行を省いた。全部はその場の出力にある)%s\n' \
          "${c_dim}" "$((body - keep_head - keep_tail))" "${c_reset}"
        k=$((end - keep_tail - 1))
        continue
      fi
      printf '    %s\n' "${lines[k]}"
    done
    i=${end}
  done
  printf '%s%s%s\n' "${c_warn}" "${rule}" "${c_reset}"
}

# ローカル flake の雛形が、今の雛形より前の版か (local-flake-migrate.sh check が 1)。そうなら 0 を返し、
# local_flake_state に「旧い印 → 今の印」を入れる。ローカル flake が無い・道具が無い・調べられない (check が 2)
# ときは 1 (黙る)。check は git も nix も jq も使わないので、Nix を入れる前でも呼べる。
local_flake_state=""
local_flake_stale() {
  local rc=0
  [[ ${flake_dir} != "${nix_dir}" && -f ${script_dir}/local-flake-migrate.sh ]] || return 1
  local_flake_state=$("${BASH}" "${script_dir}/local-flake-migrate.sh" check --flake "${flake_dir}" 2>/dev/null) || rc=$?
  [[ ${rc} == 1 ]]
}

# 値を引き継いで今の雛形へ移すコマンド (案内に使う)
local_flake_migrate_cmd() {
  local cmd="${script_dir}/local-flake-migrate.sh prepare"
  if [[ ${flake_dir} != "${HOME}/dotfiles" ]]; then
    cmd+=" --flake ${flake_dir}"
  fi
  printf '%s' "${cmd}"
}

# 移す手順と判断 (書き換える前に差分を見せて確認を取る、など) を書いた文書。apply 系の skill の references にあり、Claude Code からは
# Skill tool で呼べない (明示呼び出し専用の skill) ので、案内はファイルのパスで指す (repo のファイルなので、switch が落ちて世代から
# 外れていても読める)
local_flake_migrate_doc() {
  printf '%s' "${nix_dir}/files/claude/skills/pjp-dotfiles-apply-all/references/local-flake-migrate.md"
}

# 対象ホストの設定グループ (ADR 057・109) を 1 行で出す。グループを選び忘れた PC (ローカル flake の tmp など。選ばなければ
# minimum になり、足していない道具は入らない) で、switch の前に気づけるようにする。選んでいなければ「選んでいない。既定」と添え、
# 前の既定 (personal。ADR 057) の道具を保つ書き方の場所をもう 1 行出す (既定が personal から minimum に替わったので、グループを
# 書いていない tmp は黙って縮む。ADR 109)。
#
# 実行の頭 (execute。対象ホストが決まっていて Nix があるとき) と、switch の手順の頭 (ホストが決まり、lock を張り直した後) で
# 呼ぶ。switch の頭では評価し直し、実行の頭に出した行と同じなら出さない (dotfiles-private の取得 (private-fetch) でホストの
# ファイルのグループが変わった・ホストを決め直したときだけ、もう一度出す)。ローカル flake の lock が本体と合っていない
# (本体を pull した直後) と実行の頭では評価できず、switch の手順の頭で出る。評価できない (本体が設定グループより前・
# ホストが無い) ときは黙る。lock は書き換えない
group_noted=""
# shellcheck disable=SC2016 # Nix の式をそのまま書く
group_line_expr='hc: let d = hc.config.dotfiles; o = hc.options.dotfiles; in
  d.group + (if o.group.highestPrio < 1500 then " (ホストで選んだ)" else " (選んでいない。既定)")'
note_group() {
  local line
  if [[ -z ${host} ]] || ! have nix; then
    return 0
  fi
  if ! line=$(nix eval --raw --no-write-lock-file "${flake_dir}#homeConfigurations.\"${host}\"" \
    --apply "${group_line_expr}" 2>/dev/null </dev/null) || [[ -z ${line} ]]; then
    return 0
  fi
  # 前に出した行 (ホストと中身) と同じなら出さない
  if [[ ${group_noted} == "${host}"$'\t'"${line}" ]]; then
    return 0
  fi
  if [[ -n ${group_noted} ]]; then
    note "グループ (前に出したものから変わった): ${line}  (nix/README.md「設定グループ」)"
  else
    note "グループ: ${line}  (nix/README.md「設定グループ」)"
  fi
  case ${line} in
    *"(選んでいない。既定)"*)
      note "        グループを書かないホストは minimum (足した道具だけが入る)。前の既定 personal の道具を保つ書き方は、nix/README.md「設定グループ」の「前のグループから移す」"
      ;;
  esac
  group_noted=${host}$'\t'${line}
}

# 自動で決めた対象ホスト (ローカル flake・dotfiles-private。決まっていないときも) を決め直す。$1: 直前の手順の名前。
# private-fetch は clone にこの PC の登録を運んでくる (消す) ことがあり、local-flake はこの実行で clone を読むローカル flake を
# 置くことがあるので、同じ実行の switch がそれを使うように (ADR 026)。--host・DOTFILES_HOST・メニューの h で選んだホストは
# 変えない。変われば、そう出す (実行の前に出した「対象ホスト」と違うため)
redetect_host() {
  local before=${host} origin
  case ${host_source} in
    local | private | "") ;;
    *) return 0 ;;
  esac
  host=""
  host_source=""
  detect_host || true
  [[ ${host} != "${before}" ]] || return 0
  case $(host_origin) in
    local) origin="${flake_dir}/flake.nix で定義" ;;
    private) origin="dotfiles-private の ${private_clone}/nix/hosts/${host}.nix で定義" ;;
    *) origin=$(host_source_label) ;;
  esac
  note "対象ホストを選び直した: ${before:-<未定>} → ${host:-<未定>}  (${1} のあと。${origin:-決まらなければ switch で止まる})"
}

# --host・DOTFILES_HOST・メニューの h で、この PC を dotfiles-private に登録した名前と違うホストを選んだら警告する
# (止めない。明示した方で当てる。ADR 026)。登録した PC で、nixos-config の README などに残る --host の手順で
# 汎用のホストを当てると、値が登録したファイルではなく、そのホストの定義 (型なら本体の既定) に戻るので、
# 気づけるようにする。警告のまとめでは [対象ホスト] に載る。
warn_registered_host_differs() {
  local how
  case ${host_source} in
    option) how='--host' ;;
    env) how='DOTFILES_HOST' ;;
    menu) how='メニューの h' ;;
    *) return 0 ;;
  esac
  if [[ -z ${host} || ${host} == "${private_host_name}" ]] || ! this_pc_in_private; then
    return 0
  fi
  warn_context host
  if local_flake_reads_private; then
    warn "この PC は dotfiles-private に ${private_host_name} として登録されていますが、${how} で選んだ ${host} を当てます。" \
      "値は ${private_host_name} のファイル (${private_clone}/nix/hosts/${private_host_name}.nix) ではなく、${host} の定義 (前の雛形なら ~/dotfiles/flake.nix の local も) から来ます。" \
      "登録したホストで当てるなら ${how} を外す。"
  else
    # 読んでいないうちは、--host を外しても登録したホストにはならない (決まらずに止まる)
    warn "この PC は dotfiles-private に ${private_host_name} として登録されていますが、${how} で選んだ ${host} を当てます。" \
      "値は ${private_host_name} のファイル (${private_clone}/nix/hosts/${private_host_name}.nix) ではなく、${host} の定義 (前の雛形なら ~/dotfiles/flake.nix の local も) から来ます。" \
      "ローカル flake が dotfiles-private の nix/ を読んでいない ($(private_input_state)) ので、登録したホストで当てるには今の雛形へ移す: $(local_flake_migrate_cmd)"
  fi
  warn_context ""
}

execute() {
  local idxs=() states=() summary=() i n total failed=0 failed_id=""

  while IFS= read -r i; do
    idxs+=("${i}")
  done < <(selected_indexes)
  total=${#idxs[@]}
  if [[ ${total} -eq 0 ]]; then
    warn "手順が選ばれていません。"
    return 1
  fi

  printf '\n%s==> 実行する手順%s\n' "${c_bold}" "${c_reset}"
  for ((n = 0; n < total; n++)); do
    i=${idxs[n]}
    printf '  %d. %s\n' "$((n + 1))" "${step_labels[i]}"
    states+=("pending")
  done
  # --new-machine / --update ではメニューを通らないので、ここが対象ホストを
  # 見せる唯一の場所になる。ローカル flake・dotfiles-private 由来なら出所も添える。
  case $(host_origin) in
    local) note "対象ホスト: ${host}  (${flake_dir}/flake.nix で定義)" ;;
    private) note "対象ホスト: ${host}  (dotfiles-private の ${private_clone}/nix/hosts/${host}.nix で定義)" ;;
    *)
      if [[ -n ${host} ]]; then
        note "対象ホスト: ${host}"
      elif is_selected switch; then
        note "対象ホスト: <未定>  (dotfiles-private の取得・ローカル flake の手順のあとで決め直す。決まらなければ switch で止まる)"
      else
        note "対象ホスト: <未定>"
      fi
      ;;
  esac
  warn_registered_host_differs
  note_group
  if is_selected switch; then
    note "既存ファイル: $(backup_summary)"
  fi

  for ((n = 0; n < total; n++)); do
    i=${idxs[n]}
    printf '\n'
    hr
    printf '%s[%d/%d] %s%s\n' "${c_bold}" "$((n + 1))" "${total}" "${step_labels[i]}" "${c_reset}"
    hr
    # この手順 (と子の bootstrap-*.sh) の警告は、手順ごとの区切りに溜める
    warn_context "step-${n}"
    if run_step "${step_ids[i]}"; then
      states[n]="ok"
      if [[ ${step_skipped} == 1 ]]; then
        states[n]="skip"
      fi
      # 対象ホストの判定を変える手順 (dotfiles-private の取得・ローカル flake を置く) のあとは、自動で決めたホストを決め直す
      case ${step_ids[i]} in
        private-fetch | local-flake) redetect_host "${step_labels[i]}" ;;
      esac
    else
      states[n]="fail"
      failed=1
      failed_id=${step_ids[i]}
      # 手順には順序の依存がある。途中で失敗したら残りは走らせない。
      break
    fi
  done
  warn_context ""

  printf '\n%s==> 結果%s\n' "${c_bold}" "${c_reset}"
  # まとめに載せるのは本体の更新と対象ホストの選び方と、✔ で終わった手順の分 (「警告のまとめ」の節)
  summary=("本体の更新" self-update "clone の更新" self-update-clones "対象ホスト" host)
  for ((n = 0; n < total; n++)); do
    i=${idxs[n]}
    case ${states[n]} in
      ok)
        printf '  %s✔%s %s\n' "${c_green}" "${c_reset}" "${step_labels[i]}"
        summary+=("${step_ids[i]}" "step-${n}")
        ;;
      fail) printf '  %s✖%s %s\n' "${c_red}" "${c_reset}" "${step_labels[i]}" ;;
      # 設定グループでこのホストでは off の道具の手順 (skip_off_tool)。警告は出していないので、まとめには載せない
      skip) printf '  %s↷ %s (このホストでは off)%s\n' "${c_dim}" "${step_labels[i]}" "${c_reset}" ;;
      *) printf '  %s· %s (未実行)%s\n' "${c_dim}" "${step_labels[i]}" "${c_reset}" ;;
    esac
  done
  print_warning_summary "${summary[@]}"

  if [[ ${failed} == 1 ]]; then
    printf '\n%s失敗した手順があります。直してから同じ手順を選び直してください。%s\n' \
      "${c_red}" "${c_reset}" >&2
    # 失敗すると残りの手作業 (post_notes) は出ないので、switch が旧い local の評価で落ちた見込みがあれば
    # ここで移し方を知らせる (本体で option が削除・改名されると、旧い local のままでは評価が止まる)。
    # 対象ホストが決まらずに止まったとき (host が空) は、評価までいっていないので出さない (そちらの案内が出ている)
    if [[ ${failed_id} == switch && -n ${host} ]] && local_flake_stale; then
      # 手順の文書は repo のパスで出す (switch が落ちていると新しい skill はまだ配られていない)
      {
        printf '  ローカル flake (%s/flake.nix) は前の雛形から作られています (雛形の版 %s)。\n' "${flake_dir}" "${local_flake_state}"
        printf '  本体で option が削除・改名されていると、旧い local のままでは評価が止まります。\n'
        printf '  値を引き継いで今の雛形へ移す: %s\n' "$(local_flake_migrate_cmd)"
        printf '  (コーディングエージェントなら %s の手順)\n' "$(local_flake_migrate_doc)"
      } >&2
    fi
    return 1
  fi

  post_notes
  return 0
}

# --update / --new-machine の全手順完走時 (--dry-run を除く) に、適用済みの版番号・commit・日時を
# ~/.local/state/dotfiles/applied.json へ原子的に記録する (既存の applied_migrations は保持する)。
# 既存ファイルが壊れている場合は破壊を避けて警告だけ出す。macOS の bash 3.2 でも動く。
applied_state_file="${HOME}/.local/state/dotfiles/applied.json"
record_applied_state() {
  local version_file="${repo_dir}/VERSION" ver="" commit="" updated_at="" jq_bin="" state_dir="" tmp=""
  local preserved=""
  if [[ ! -f ${version_file} ]]; then
    warn "${version_file} が無いため ${applied_state_file} を更新しませんでした。"
    return 0
  fi
  ver=$(tr -d '[:space:]' <"${version_file}")
  if [[ ! ${ver} =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
    warn "${version_file} が SemVer 形式ではないため ${applied_state_file} を更新しませんでした: ${ver}"
    return 0
  fi
  if have git && git -C "${repo_dir}" rev-parse --is-inside-work-tree &>/dev/null; then
    commit=$(git -C "${repo_dir}" rev-parse HEAD 2>/dev/null || true)
    if [[ ! ${commit} =~ ^[0-9a-f]{40}$ ]]; then
      commit=""
    fi
  fi
  updated_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)
  if have jq; then
    jq_bin="jq"
  elif [[ -x ${HOME}/.nix-profile/bin/jq ]]; then
    jq_bin="${HOME}/.nix-profile/bin/jq"
  fi
  state_dir=$(dirname "${applied_state_file}")
  mkdir -p "${state_dir}" || {
    warn "${state_dir} を作れないため ${applied_state_file} を更新しませんでした。"
    return 0
  }
  tmp=$(mktemp "${applied_state_file}.tmp.XXXXXX") || {
    warn "${applied_state_file} の一時ファイルを作れませんでした。"
    return 0
  }
  if [[ -n ${jq_bin} ]]; then
    if [[ -f ${applied_state_file} ]]; then
      if ! "${jq_bin}" -e 'type == "object" and ((.applied_migrations // {}) | type == "object")' "${applied_state_file}" >/dev/null 2>&1; then
        rm -f "${tmp}"
        warn "${applied_state_file} が壊れているため更新しませんでした。中身を確認してください。"
        return 0
      fi
      # dotfiles-ref.LINT.IfChange(applied-state-schema)
      # shellcheck disable=SC2016 # jq 変数 ($ver・$commit・$at) は jq が展開する
      if ! "${jq_bin}" --arg ver "${ver}" --arg commit "${commit}" --arg at "${updated_at}" '
        {
          schema_version: 1,
          version: $ver,
          commit: $commit,
          updated_at: $at,
          applied_migrations: (.applied_migrations // {})
        }
      ' "${applied_state_file}" >"${tmp}"; then
        # dotfiles-ref.LINT.ThenChange(win/runner/src/applied_state.rs:applied-state-schema, tools/dotfiles-migrations/internal/migrations/state.go:applied-state-schema)
        rm -f "${tmp}"
        warn "${applied_state_file} の生成に失敗しました。"
        return 0
      fi
    else
      # shellcheck disable=SC2016 # jq 変数 ($ver・$commit・$at) は jq が展開する
      if ! "${jq_bin}" -n --arg ver "${ver}" --arg commit "${commit}" --arg at "${updated_at}" '
        {
          schema_version: 1,
          version: $ver,
          commit: $commit,
          updated_at: $at,
          applied_migrations: {}
        }
      ' >"${tmp}"; then
        rm -f "${tmp}"
        warn "${applied_state_file} の生成に失敗しました。"
        return 0
      fi
    fi
  else
    if [[ ! -f ${applied_state_file} ]]; then
      printf '{\n  "schema_version": 1,\n  "version": "%s",\n  "commit": "%s",\n  "updated_at": "%s",\n  "applied_migrations": {}\n}\n' \
        "${ver}" "${commit}" "${updated_at}" >"${tmp}"
    else
      # jq が無い環境でも、既存 applied.json から applied_migrations の JSON オブジェクト部分を抽出して保持する
      if ! preserved=$(awk '
        { text = text (NR > 1 ? "\n" : "") $0 }
        END {
          idx = index(text, "\"applied_migrations\"")
          if (idx == 0) {
            if (text ~ /^[[:space:]]*\{[[:space:]]*.*[\}][[:space:]]*$/) {
              print "{}"
              exit 0
            }
            exit 1
          }
          rest = substr(text, idx + length("\"applied_migrations\""))
          colon = index(rest, ":")
          if (colon == 0) exit 1
          rest = substr(rest, colon + 1)
          sub(/^[[:space:]]+/, "", rest)
          if (substr(rest, 1, 1) != "{") exit 1
          depth = 0
          in_str = 0
          esc = 0
          out = ""
          n = length(rest)
          for (i = 1; i <= n; i++) {
            c = substr(rest, i, 1)
            out = out c
            if (in_str) {
              if (esc) { esc = 0 }
              else if (c == "\\") { esc = 1 }
              else if (c == "\"") { in_str = 0 }
            } else {
              if (c == "\"") { in_str = 1 }
              else if (c == "{") { depth++ }
              else if (c == "}") {
                depth--
                if (depth == 0) {
                  print out
                  exit 0
                }
              }
            }
          }
          exit 1
        }
      ' "${applied_state_file}"); then
        rm -f "${tmp}"
        warn "${applied_state_file} が壊れているか jq が無いため更新しませんでした。中身を確認してください。"
        return 0
      fi
      printf '{\n  "schema_version": 1,\n  "version": "%s",\n  "commit": "%s",\n  "updated_at": "%s",\n  "applied_migrations": %s\n}\n' \
        "${ver}" "${commit}" "${updated_at}" "${preserved}" >"${tmp}"
    fi
  fi
  if ! mv -f "${tmp}" "${applied_state_file}"; then
    rm -f "${tmp}"
    warn "${applied_state_file} の置き換えに失敗しました。"
    return 0
  fi
}

##########
# main   #
##########

while [[ $# -gt 0 ]]; do
  case $1 in
    --new-machine)
      if [[ ${mode} == self-update-only ]]; then
        die "--self-update-only は --new-machine と併用できません"
      fi
      mode=new-machine
      ;;
    --update)
      if [[ ${mode} == self-update-only ]]; then
        die "--self-update-only は --update と併用できません"
      fi
      mode=update
      ;;
    --self-update-only)
      if [[ -n ${mode} && ${mode} != self-update-only ]]; then
        die "--self-update-only は --${mode} と併用できません"
      fi
      self_update=1
      mode=self-update-only
      ;;
    --steps)
      if [[ ${mode} == self-update-only ]]; then
        die "--self-update-only は --steps と併用できません"
      fi
      shift
      [[ $# -gt 0 ]] || die "--steps に手順 id を渡してください (一覧は --list)"
      steps_arg=$1
      mode=steps
      ;;
    --steps=*)
      if [[ ${mode} == self-update-only ]]; then
        die "--self-update-only は --steps と併用できません"
      fi
      steps_arg=${1#*=}
      mode=steps
      ;;
    --host)
      shift
      [[ $# -gt 0 ]] || die "--host にホスト名を渡してください"
      host=$1
      host_source=option
      ;;
    --host=*)
      host=${1#*=}
      host_source=option
      ;;
    --backup)
      backup_ext=${backup_ext_default}
      backup_chosen=1
      ;;
    --backup=*)
      backup_ext=${1#*=}
      # `--backup=` は意図が読めないので弾く (退避しないなら --no-backup)
      [[ -n ${backup_ext} ]] || die "--backup=<拡張子> が空です (退避しないなら --no-backup)"
      backup_chosen=1
      ;;
    --no-backup)
      backup_ext=""
      backup_chosen=1
      ;;
    --self-update) self_update=1 ;;
    --main) self_update_main=1 ;;
    --flake-update) flake_update=1 ;;
    --dry-run) dry_run=1 ;;
    --list)
      if [[ ${mode} == self-update-only ]]; then
        die "--self-update-only は --list と併用できません"
      fi
      mode=list
      ;;
    --which-host)
      if [[ ${mode} == self-update-only ]]; then
        die "--self-update-only は --which-host と併用できません"
      fi
      mode=which-host
      ;;
    --version)
      version_file="${repo_dir}/VERSION"
      if [[ ! -f ${version_file} ]]; then
        die "${version_file} がありません。"
      fi
      dotfiles_version=$(tr -d '[:space:]' <"${version_file}")
      if [[ ! ${dotfiles_version} =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        die "${version_file} の版番号が SemVer 形式ではありません: ${dotfiles_version}"
      fi
      printf 'dotfiles v%s\n' "${dotfiles_version}"
      exit 0
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *) die "知らないオプション: $1  (--help)" ;;
  esac
  shift
done

if [[ ! -f ${hosts_file} ]]; then
  die "${hosts_file} がありません。リポジトリの中から実行してください。"
fi

# --backup / DOTFILES_BACKUP_EXT のどちらから来た値もここで検査する。
# 空文字は「退避しない」なのでそのまま通す。
if [[ -n ${backup_ext} ]]; then
  validate_backup_ext "${backup_ext}"
fi

# 途中で出た警告を溜める場所 (「警告のまとめ」の節)。本体の更新の警告も載せるので、
# その前に作る。作れなければ、まとめを出さないだけで続ける。
warn_dir=$(mktemp -d "${TMPDIR:-/tmp}/dotfiles-setup.XXXXXX" 2>/dev/null) || warn_dir=""

# 本体を更新して exec し直す前の setup.sh が、本体の更新で出た警告を env で渡してくる
# (self_update_and_reexec)。この実行の [本体の更新] へ書き戻す。受け取るのは exec されたとき
# (DOTFILES_SETUP_SELF_UPDATED=1) だけで、値の有無によらず消す (手順に渡さない)。
if [[ ${self_updated} == 1 && -n ${DOTFILES_SETUP_SELF_UPDATE_WARNINGS-} && -n ${warn_dir} ]]; then
  { printf '%s\n' "${DOTFILES_SETUP_SELF_UPDATE_WARNINGS}" >"${warn_dir}/self-update"; } 2>/dev/null || true
fi
unset DOTFILES_SETUP_SELF_UPDATE_WARNINGS

# 何かを実行する前に本体を最新にする。ホストの自動判定より前に置くのは、
# 更新後の (新しい) 判定ロジックに任せるため。更新できれば戻ってこない。
if [[ ${self_update} == 1 && ${self_updated} == 0 ]]; then
  self_update_and_reexec || true
fi

# この PC を dotfiles-private に登録したときの名前と、clone の場所 (ホストの判定より前に)
private_init

# --self-update: 本体に続けて skill などの clone を取る・進める (self_update_clones)。本体を更新して exec し直した先
# (DOTFILES_SETUP_SELF_UPDATED=1。--self-update は渡らない) と、更新しなかったときのこの実行が流す。ホストの判定より前に
# 置くのは、取ってきた dotfiles-private の登録で判定させるため
if [[ ${self_update} == 1 || ${self_updated} == 1 ]]; then
  self_update_clones
fi

if [[ ${mode} == self-update-only ]]; then
  print_warning_summary "本体の更新" self-update "clone の更新" self-update-clones
  exit 0
fi

if [[ -z ${host} && -n ${DOTFILES_HOST:-} ]]; then
  host=${DOTFILES_HOST}
  host_source='env'
fi
if [[ -z ${host} ]]; then
  detect_host || true
fi

case ${mode} in
  list)
    list_steps
    exit 0
    ;;
  which-host)
    # 対象ホストと決め方 (--host・DOTFILES_HOST・local・private) をタブ区切りで出す。登録の skill の
    # script とテストが、setup の判定をそのまま引くため。決まらなければ選べる道を出して 1 (推測はしない)
    if [[ -z ${host} ]]; then
      host_undecided
      exit 1
    fi
    printf '%s\t%s\n' "${host}" "$(host_source_label)"
    exit 0
    ;;
esac

repo_behind_count=$(repo_behind)

case ${mode} in
  list)
    list_steps
    exit 0
    ;;
  new-machine | update)
    apply_preset "${mode}"
    ;;
  steps)
    step_list=()
    IFS=', ' read -r -a step_list <<<"${steps_arg}"
    [[ ${#step_list[@]} -gt 0 ]] || die "--steps が空です"
    select_only "${step_list[@]}"
    apply_flake_update_opt
    ;;
  *)
    if [[ ! -t 0 || ! -t 1 ]]; then
      die "端末ではないのでメニューを出せません。--new-machine / --update / --steps を使ってください。"
    fi
    tui_begin
    if ! menu_main; then
      tui_end
      printf '中止しました。\n'
      exit 0
    fi
    tui_end
    ;;
esac

# switch を含むなら、何かを実行する前にホストを確かめる。
# Nix を入れ終わってから「そんなホストは無い」と言われるのは無駄が大きい。
# 決まっていないときは、この実行の手順 (dotfiles-private の取得・ローカル flake) のあとの決め直しで決まりうる
# ときだけ先へ進み、switch の頭 (ensure_host_registered) で止める。決まりようがなければここで止める (ADR 027)
if is_selected switch; then
  if [[ -n ${host} ]]; then
    ensure_host_registered || exit 1
  elif ! host_may_resolve; then
    host_undecided
    exit 1
  fi
fi

if ! execute; then
  exit 1
fi

if [[ ${dry_run} == 0 && (${mode} == update || ${mode} == new-machine) ]]; then
  record_applied_state
fi
